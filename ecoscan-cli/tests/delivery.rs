//! Loopback-only native client contract. A throwaway CA keeps the test offline.
use rustls::{pki_types::PrivatePkcs8KeyDer, ServerConfig, ServerConnection, StreamOwned};
use serde_json::Value;
use std::{
    fs,
    io::{BufRead, BufReader, Read, Write},
    net::TcpListener,
    process::Command,
    sync::Arc,
    time::Duration,
};

#[test]
fn native_tls_retry_replay_and_permanent_failure() {
    let root = tempfile::tempdir().unwrap();
    let queue = tempfile::tempdir().unwrap();
    let path = root.path();
    fs::write(path.join("app.py"), "all([x>0 for x in xs])").unwrap();
    let pair = rcgen::generate_simple_self_signed(vec!["127.0.0.1".into()]).unwrap();
    let ca = queue.path().join("ca.pem");
    fs::write(&ca, pair.cert.pem()).unwrap();
    let mut provider = rustls::crypto::aws_lc_rs::default_provider();
    provider.kx_groups = vec![rustls::crypto::aws_lc_rs::kx_group::X25519MLKEM768];
    let cfg = Arc::new(
        ServerConfig::builder_with_provider(Arc::new(provider))
            .with_protocol_versions(&[&rustls::version::TLS13])
            .unwrap()
            .with_no_client_auth()
            .with_single_cert(
                vec![pair.cert.der().clone()],
                PrivatePkcs8KeyDer::from(pair.key_pair.serialize_der()).into(),
            )
            .unwrap(),
    );
    let socket = TcpListener::bind("127.0.0.1:0").unwrap();
    let base = format!("https://{}", socket.local_addr().unwrap());
    let worker = std::thread::spawn(move || {
        let mut payloads = Vec::new();
        for code in [503, 503, 503, 201, 403] {
            let (stream, _) = socket.accept().unwrap();
            stream
                .set_read_timeout(Some(Duration::from_secs(10)))
                .unwrap();
            let mut tls = StreamOwned::new(ServerConnection::new(cfg.clone()).unwrap(), stream);
            let mut request = BufReader::new(&mut tls);
            let mut header = String::new();
            while !header.ends_with("\r\n\r\n") {
                assert!(request.read_line(&mut header).unwrap() > 0);
                assert!(header.len() < 8192);
            }
            let header = header.to_ascii_lowercase();
            assert!(header.starts_with("post /api/v1/scans http/1.1"));
            assert!(header.contains("authorization: bearer mock.test.token"));
            let len = header
                .lines()
                .find_map(|s| s.strip_prefix("content-length: "))
                .unwrap()
                .parse::<usize>()
                .unwrap();
            let mut body = vec![0; len];
            request.read_exact(&mut body).unwrap();
            let json: Value = serde_json::from_slice(&body).unwrap();
            let id = json["scanId"].as_str().unwrap();
            assert!(header.contains(&format!("idempotency-key: {id}")));
            assert_eq!(json["findings"][0]["ruleId"], "ES-PY-16");
            assert!(json["findings"][0].get("snippet").is_none());
            payloads.push(body);
            write!(
                tls,
                "HTTP/1.1 {code} Status\r\nContent-Length: 0\r\nConnection: close\r\n\r\n"
            )
            .unwrap();
            tls.flush().unwrap();
        }
        for data in &payloads[1..4] {
            assert_eq!(data, &payloads[0]);
        }
        assert_ne!(payloads[4], payloads[0]);
    });
    let run = |args: &[&str]| {
        Command::new(env!("CARGO_BIN_EXE_ecoscan"))
            .current_dir(path)
            .env_clear()
            .env("PATH", std::env::var_os("PATH").unwrap())
            .env("ECOSCAN_API_URL", &base)
            .env("ECOSCAN_API_CA_CERT", &ca)
            .env("ECOSCAN_API_TOKEN", "mock.test.token")
            .args(args)
            .arg("--queue-dir")
            .arg(queue.path())
            .output()
            .unwrap()
    };
    let scan = [
        "scan",
        ".",
        "--publish",
        "--api-strict",
        "--queue-on-failure",
        "--no-history",
        "-f",
        "json",
    ];
    let out = run(&scan);
    assert!(!out.status.success());
    let stderr = String::from_utf8_lossy(&out.stderr);
    assert!(stderr.contains("Queued delivery"), "{stderr}");
    let database = fs::read(queue.path().join("outbox.sqlite3")).unwrap();
    assert!(!String::from_utf8_lossy(&database).contains("mock.test.token"));
    let retry = run(&["publish", "retry"]);
    assert!(
        retry.status.success(),
        "{}",
        String::from_utf8_lossy(&retry.stderr)
    );
    assert!(!run(&scan).status.success());
    let pending = run(&["publish", "pending"]);
    assert!(pending.status.success());
    assert_eq!(
        serde_json::from_slice::<Vec<String>>(&pending.stdout)
            .unwrap()
            .len(),
        0
    );
    worker.join().unwrap();
}
