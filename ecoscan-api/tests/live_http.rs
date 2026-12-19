//! Exercise only a local, disposable Podman profile over verified hybrid TLS.
//! Run with "cargo test --locked --test live_http -- --ignored --test-threads=2".
use anyhow::{ensure, Context, Result};
use ecoscan_api::{
    api::openapi::openapi_3_1_value,
    domain::models::{HealthResponse, ScanRecordSummary, UserSession},
    error::ErrorResponse,
};
use reqwest::{header, Client, Method, RequestBuilder, Response};
use rustls::pki_types::{pem::PemObject, CertificateDer};
use serde_json::{json, Value};
use std::{collections::HashMap, env, path::PathBuf, time::Duration};
use uuid::Uuid;

struct Stack {
    client: Client,
    base: String,
    org: String,
    origin: String,
}

impl Stack {
    fn local() -> Result<Self> {
        let root = env::var_os("ECOSCAN_TEST_ROOT")
            .map(PathBuf::from)
            .unwrap_or_else(|| PathBuf::from(env!("CARGO_MANIFEST_DIR")).join(".."));
        let settings = dotenvy::from_path_iter(root.join(".env"))
            .context("Set ECOSCAN_TEST_ROOT to the disposable stack directory")?
            .collect::<Result<HashMap<_, _>, _>>()?;
        let setting = |name: &str, default: &str| {
            env::var(name)
                .ok()
                .or_else(|| settings.get(name).cloned())
                .unwrap_or_else(|| default.to_owned())
        };
        let port: u16 = setting("API_HTTPS_PORT", "8444").parse()?;
        let ca = root.join(".ecoscan-certs/ca/ecoscan-root-ca.crt");
        let mut roots = rustls::RootCertStore::empty();
        for cert in CertificateDer::pem_file_iter(ca)? {
            roots.add(cert?)?;
        }
        ensure!(!roots.is_empty(), "No trusted test certificate");
        let mut provider = rustls::crypto::aws_lc_rs::default_provider();
        provider.kx_groups = vec![rustls::crypto::aws_lc_rs::kx_group::X25519MLKEM768];
        let tls = rustls::ClientConfig::builder_with_provider(provider.into())
            .with_protocol_versions(&[&rustls::version::TLS13])?
            .with_root_certificates(roots)
            .with_no_client_auth();
        let client = Client::builder()
            .no_proxy()
            .https_only(true)
            .redirect(reqwest::redirect::Policy::none())
            .tls_backend_preconfigured(tls)
            .timeout(Duration::from_secs(15))
            .build()?;
        let origins = setting("CORS_ALLOWED_ORIGINS", "https://localhost:8443");
        Ok(Self {
            client,
            base: format!("https://127.0.0.1:{port}"),
            org: setting("ECOSCAN_ORG", "acme"),
            origin: origins
                .split(',')
                .next()
                .unwrap_or_default()
                .trim()
                .to_owned(),
        })
    }

    fn request(&self, method: Method, path: &str) -> RequestBuilder {
        self.client.request(method, format!("{}{path}", self.base))
    }

    async fn register(&self) -> Result<(String, String)> {
        let credentials = json!({
            "fullName": "Rust Test",
            "role": "Developer",
            "organization": self.org,
            "email": format!("{}@example.org", Uuid::new_v4()),
            "password": format!("{}Ax5!", Uuid::new_v4())
        });
        let response = self
            .request(Method::POST, "/api/v1/auth/register")
            .json(&credentials)
            .send()
            .await?;
        assert_eq!(response.status(), 201);
        let cookie = refresh_cookie(&response)?;
        let session = response.json::<UserSession>().await?;
        assert!(session.authenticated && session.refresh_token.is_none());
        assert_eq!(session.organization, self.org);
        Ok((
            session.access_token.context("missing access token")?,
            cookie,
        ))
    }

    fn scan(&self) -> Value {
        let id = Uuid::new_v4();
        json!({
            "organization": self.org,
            "team": format!("Rust {id}"),
            "repository": format!("rust/{id}"),
            "scanId": id,
            "language": "Rust",
            "durationMs": 150,
            "filesScanned": 5,
            "linesScanned": 100,
            "ecoScore": 95,
            "methodologyVersion": "ecoscan-1",
            "carbonModel": {
                "profile": "test", "pue": 1.2, "annualRequests": 5_000_000,
                "energyKwh": 20, "operationalKwh": 20, "operationalKg": 4,
                "embodiedKg": 1, "gridGPerKwh": 200, "avoidableKwh": 2
            }
        })
    }
}

fn refresh_cookie(response: &Response) -> Result<String> {
    let value = response
        .headers()
        .get(header::SET_COOKIE)
        .context("no Set-Cookie")?
        .to_str()?;
    let flags = value.to_ascii_lowercase();
    ensure!(
        flags.contains("httponly") && flags.contains("secure") && flags.contains("samesite="),
        "missing refresh cookie protections"
    );
    Ok(value
        .split_once(';')
        .context("malformed cookie")?
        .0
        .to_owned())
}

async fn error(request: RequestBuilder, status: u16, code: &str) -> Result<()> {
    let response = request.send().await?;
    assert_eq!(response.status(), status);
    assert!(response.headers()[header::CONTENT_TYPE]
        .to_str()?
        .starts_with("application/json"));
    let id = response.headers()["x-request-id"].to_str()?.to_owned();
    let body = response.json::<ErrorResponse>().await?;
    assert_eq!(body.request_id.as_deref(), Some(id.as_str()));
    assert_eq!(body.status, status);
    assert_eq!(body.code, code);
    assert!(!body.message.is_empty());
    Ok(())
}

#[tokio::test]
#[ignore = "requires the disposable Podman stack"]
async fn readiness_and_transport_headers() -> Result<()> {
    let stack = Stack::local()?;
    for (path, expected) in [("/health", "ok"), ("/healthz", "ok"), ("/readyz", "ready")] {
        let id = Uuid::new_v4().to_string();
        let response = stack
            .request(Method::GET, path)
            .header("x-request-id", &id)
            .send()
            .await?;
        assert_eq!(response.status(), 200);
        let headers = response.headers();
        assert_eq!(headers["x-request-id"], id);
        assert_eq!(headers["cache-control"], "no-store");
        assert_eq!(headers["x-content-type-options"], "nosniff");
        assert_eq!(headers["x-frame-options"], "DENY");
        assert!(headers.contains_key("strict-transport-security"));
        let health = response.json::<HealthResponse>().await?;
        assert_eq!(health.status, expected);
        assert_eq!(health.tls_mode, "TLSv1.3-strict");
        assert_eq!(health.pqc_kem, "X25519MLKEM768");
        assert_eq!(health.db_ssl_mode, "verify-full");
    }
    Ok(())
}

#[tokio::test]
#[ignore = "requires the disposable Podman stack"]
async fn deployed_json_and_yaml_match_checked_in_contract() -> Result<()> {
    let stack = Stack::local()?;
    let spec = openapi_3_1_value();
    let doc = stack
        .request(Method::GET, "/api/v1/openapi.json")
        .send()
        .await?
        .error_for_status()?
        .json::<Value>()
        .await?;
    ensure!(
        doc == spec,
        "live JSON contract differs from generated provider contract"
    );
    let yaml = stack
        .request(Method::GET, "/api/v1/openapi.yaml")
        .send()
        .await?
        .error_for_status()?
        .text()
        .await?;
    ensure!(
        yaml.trim() == include_str!("../openapi/ecoscan-api.yaml").trim(),
        "live YAML differs from contract"
    );
    Ok(())
}

#[tokio::test]
#[ignore = "requires the disposable Podman stack"]
async fn preflight_allows_only_configured_origin() -> Result<()> {
    let stack = Stack::local()?;
    for origin in [stack.origin.as_str(), "https://other.invalid"] {
        let response = stack
            .request(Method::OPTIONS, "/api/v1/scans")
            .header("origin", origin)
            .header("access-control-request-method", "POST")
            .header(
                "access-control-request-headers",
                "authorization,content-type,idempotency-key",
            )
            .send()
            .await?;
        assert!(response.status().is_success());
        let headers = response.headers();
        if origin == stack.origin {
            assert_eq!(headers["access-control-allow-origin"], origin);
            assert_eq!(headers["access-control-allow-credentials"], "true");
            assert!(headers["access-control-allow-headers"]
                .to_str()?
                .contains("idempotency-key"));
        } else {
            assert!(!headers.contains_key("access-control-allow-origin"));
        }
    }
    Ok(())
}

#[tokio::test]
#[ignore = "requires the disposable Podman stack"]
async fn routing_and_json_errors_keep_the_error_contract() -> Result<()> {
    let stack = Stack::local()?;
    error(
        stack.request(Method::GET, "/api/v1/unknown"),
        404,
        "NOT_FOUND",
    )
    .await?;
    error(
        stack.request(Method::POST, "/api/v1/overview"),
        405,
        "METHOD_NOT_ALLOWED",
    )
    .await?;
    let login = || stack.request(Method::POST, "/api/v1/auth/login");
    error(login().body("{}"), 415, "UNSUPPORTED_MEDIA_TYPE").await?;
    error(
        login().header("content-type", "application/json").body("{"),
        400,
        "BAD_JSON",
    )
    .await?;
    error(login().json(&json!({})), 422, "VALIDATION_ERROR").await
}

#[tokio::test]
#[ignore = "requires the disposable Podman stack"]
async fn scoped_reads_require_a_session() -> Result<()> {
    let stack = Stack::local()?;
    for resource in [
        "overview",
        "teams",
        "repositories",
        "leaderboard",
        "scans",
        "audit-events",
        "auth/me",
        "auth/sessions",
    ] {
        error(
            stack.request(Method::GET, &format!("/api/v1/{resource}")),
            401,
            "UNAUTHORIZED",
        )
        .await?;
    }
    Ok(())
}

#[tokio::test]
#[ignore = "creates a local user and rotates a session"]
async fn cookie_rotation_rejects_reuse_and_logout_revokes_access() -> Result<()> {
    let stack = Stack::local()?;
    let (_, cookie) = stack.register().await?;
    let refresh = || {
        stack
            .request(Method::POST, "/api/v1/auth/refresh")
            .header(header::COOKIE, &cookie)
            .json(&json!({}))
    };
    let rotated = refresh().send().await?.error_for_status()?;
    let next = refresh_cookie(&rotated)?;
    ensure!(next != cookie, "refresh cookie did not rotate");
    let token = rotated
        .json::<UserSession>()
        .await?
        .access_token
        .context("missing JWT")?;
    error(refresh(), 401, "UNAUTHORIZED").await?;
    let me = || {
        stack
            .request(Method::GET, "/api/v1/auth/me")
            .bearer_auth(&token)
    };
    assert_eq!(me().send().await?.status(), 200);
    let response = stack
        .request(Method::POST, "/api/v1/auth/logout")
        .bearer_auth(&token)
        .header(header::COOKIE, next)
        .json(&json!({}))
        .send()
        .await?;
    assert_eq!(response.status(), 200);
    error(me(), 401, "UNAUTHORIZED").await
}

#[tokio::test]
#[ignore = "creates a local user and persists a scan"]
async fn parallel_replay_produces_one_receipt_and_recomputed_sci() -> Result<()> {
    let stack = Stack::local()?;
    let (token, _) = stack.register().await?;
    let mut scan = stack.scan();
    scan["sciGPer1kReq"] = json!(999);
    let submit = |body: &Value| {
        stack
            .request(Method::POST, "/api/v1/scans")
            .bearer_auth(&token)
            .json(body)
    };
    let (first, second) = tokio::try_join!(submit(&scan).send(), submit(&scan).send())?;
    assert_eq!(first.status(), 201);
    assert_eq!(second.status(), 201);
    let receipt = first.json::<ScanRecordSummary>().await?;
    let replay = second.json::<ScanRecordSummary>().await?;
    assert_eq!(receipt.scan_uuid, replay.scan_uuid);
    assert_eq!(receipt.sci_g_per_1k_req, 1.0);
    assert_eq!(receipt.co2_kg_yr, 5.0);
    let path = format!("/api/v1/scans/{}", receipt.scan_uuid);
    let saved = stack
        .request(Method::GET, &path)
        .bearer_auth(&token)
        .send()
        .await?
        .error_for_status()?
        .json::<ScanRecordSummary>()
        .await?;
    assert_eq!(saved.repository, receipt.repository);
    assert_eq!(saved.sci_g_per_1k_req, receipt.sci_g_per_1k_req);
    scan["filesScanned"] = json!(6);
    error(submit(&scan), 409, "CONFLICT").await
}

#[tokio::test]
#[ignore = "creates a local user and tests atomic scan ingestion"]
async fn failed_batch_does_not_commit_earlier_scans() -> Result<()> {
    let stack = Stack::local()?;
    let (token, _) = stack.register().await?;
    let scan = stack.scan();
    let mut existing = stack.scan();
    let first = stack
        .request(Method::POST, "/api/v1/scans")
        .bearer_auth(&token)
        .json(&existing)
        .send()
        .await?;
    assert_eq!(first.status(), 201);
    existing["ecoScore"] = json!(85);
    let batch = json!({"scans":[scan,existing]});
    error(
        stack
            .request(Method::POST, "/api/v1/scans/batch")
            .bearer_auth(&token)
            .json(&batch),
        409,
        "CONFLICT",
    )
    .await?;
    let repo = scan["repository"].as_str().context("missing repository")?;
    let list = stack
        .request(Method::GET, "/api/v1/scans")
        .bearer_auth(&token)
        .query(&[("repo", repo)])
        .send()
        .await?
        .error_for_status()?
        .json::<Value>()
        .await?;
    assert_eq!(list["items"], json!([]));
    Ok(())
}

async fn success(req: RequestBuilder, status: u16) -> Result<Value> {
    let response = req.send().await?;
    let code = response.status();
    let body = response.json::<Value>().await?;
    ensure!(
        code == status,
        "expected {status}, got {code} ({})",
        body["code"]
    );
    Ok(body)
}

#[tokio::test]
#[ignore = "requires a disposable Podman stack"]
async fn branch_watermarks_replacements_and_review_conflicts() -> Result<()> {
    let stack = Stack::local()?;
    let (token, _) = stack.register().await?;
    let mut scan = stack.scan();
    let req = |method, path: &str| {
        stack
            .request(method, &format!("/api/v1/{path}"))
            .bearer_auth(&token)
    };
    let post = |p: &Value| req(Method::POST, "scans").json(p);
    let repo = scan["repository"].as_str().context("repo")?.to_owned();
    scan["observedAt"] = json!("2025-05-01T10:00:00Z");
    scan["defaultBranch"] = json!("main");
    scan["gitBranch"] = json!("preview");
    scan["findings"] = json!([{"ruleId":"EC1","ruleName":"Efficient loop","line":4,"column":2,"filePath":"main.rs","suggestedFix":"Avoid copies","severity":"LOW","fingerprint":"old"}]);
    success(post(&scan), 201).await?;
    let health = || req(Method::GET, "repositories/health").query(&[("repo", &repo)]);
    assert_eq!(
        success(health(), 200).await?["items"][0]["status"],
        "unscanned"
    );
    scan["scanId"] = json!(Uuid::new_v4());
    scan["gitBranch"] = json!("main");
    let first = success(post(&scan), 201).await?;
    scan["scanId"] = json!(Uuid::new_v4());
    scan["observedAt"] = json!("2025-05-02T12:00:00+02:00");
    scan["findings"][0]["fingerprint"] = json!("new");
    let second = success(post(&scan), 201).await?;
    let id = second["scanUuid"].as_str().context("receipt")?;
    let diff = success(req(Method::GET, &format!("scans/{id}/comparison")), 200).await?;
    assert_eq!(diff["previousScanUuid"], first["scanUuid"]);
    assert_eq!(diff["issuesDelta"], 0);
    assert_eq!(diff["newlyAdded"], 1);
    assert_eq!(diff["resolvedIssues"], 1);
    let sci = success(req(Method::GET, &format!("scans/{id}/sci")), 200).await?;
    assert_eq!(sci["sciGPer1kReq"], 1.0);
    let page = success(
        req(Method::GET, "scans").query(&[("repo", repo.as_str()), ("limit", "1")]),
        200,
    )
    .await?;
    let cursor = page["nextCursor"].as_str().context("scan cursor")?;
    let next = success(
        req(Method::GET, "scans").query(&[
            ("repo", repo.as_str()),
            ("limit", "1"),
            ("cursor", cursor),
        ]),
        200,
    )
    .await?;
    assert_eq!(next["items"][0]["scanUuid"], first["scanUuid"]);
    for (branch, date) in [
        ("main", "2025-05-01T12:00:00Z"),
        ("preview", "2025-05-03T12:00:00Z"),
    ] {
        scan["scanId"] = json!(Uuid::new_v4());
        scan["gitBranch"] = json!(branch);
        scan["observedAt"] = json!(date);
        scan["findings"] = json!([]);
        scan["ecoScore"] = json!(14);
        success(post(&scan), 201).await?;
    }
    for scope in ["component:cli", "filtered", "incomplete"] {
        scan["scanId"] = json!(Uuid::new_v4());
        scan["gitBranch"] = json!("main");
        scan["scanScope"] = json!(scope);
        scan["rulesetVersion"] = json!("fixture-2");
        let receipt = success(post(&scan), 201).await?;
        assert_eq!(receipt["promoted"], false);
        assert_eq!(receipt["scanScope"], scope);
    }
    let latest = success(
        req(Method::GET, "repositories/lookup").query(&[("repo", &repo)]),
        200,
    )
    .await?;
    assert_eq!(latest["score"].as_f64(), Some(95.0));
    let list = success(req(Method::GET, "findings").query(&[("repo", &repo)]), 200).await?;
    assert_eq!(list["items"][0]["status"], "resolved");
    let finding = &list["items"][1];
    assert_eq!(finding["fingerprint"], "new");
    let path = format!("findings/{}", finding["id"]);
    let review = || {
        req(Method::PATCH,&path).json(&json!({"assignee":"Dev","status":"in_progress","revision":finding["revision"],"comment":"Investigating"}))
    };
    success(review(), 200).await?;
    error(review(), 409, "CONFLICT").await?;
    let filtered = success(
        req(Method::GET, "findings").query(&[
            ("repo", repo.as_str()),
            ("severity", "LOW"),
            ("search", "main.rs"),
            ("assignee", "Dev"),
            ("status", "active"),
        ]),
        200,
    )
    .await?;
    assert_eq!(filtered["items"][0]["id"], finding["id"]);
    let jobs = success(req(Method::GET, "scan-jobs"), 200).await?;
    assert!(jobs["jobs"].as_array().is_some_and(|rows| rows.len() <= 25));
    let ranking = success(
        req(Method::GET, "leaderboard/challenge").query(&[("days", "30"), ("category", "score")]),
        200,
    )
    .await?;
    assert!(ranking["items"]
        .as_array()
        .is_some_and(|rows| rows.len() <= 25));
    let events = success(req(Method::GET, &format!("{path}/history")), 200).await?;
    assert_eq!(events["items"][1]["comment"], "Investigating");
    Ok(())
}

#[tokio::test]
#[ignore = "requires a disposable Podman stack"]
async fn queued_scan_deduplicates_and_commits_once() -> Result<()> {
    let stack = Stack::local()?;
    let (token, _) = stack.register().await?;
    let mut body = stack.scan();
    let enqueue = |p: &Value| {
        stack
            .request(Method::POST, "/api/v1/scan-jobs")
            .bearer_auth(&token)
            .json(p)
    };
    let (a, b) = tokio::try_join!(success(enqueue(&body), 202), success(enqueue(&body), 202))?;
    assert_eq!(a["jobId"], b["jobId"]);
    body["filesScanned"] = json!(8);
    error(enqueue(&body), 409, "CONFLICT").await?;
    let path = format!("/api/v1/scan-jobs/{}", a["jobId"].as_str().context("job")?);
    for _ in 0..60 {
        let status = success(stack.request(Method::GET, &path).bearer_auth(&token), 200).await?;
        if status["state"] != "queued" {
            assert_eq!(status["state"], "completed");
            assert_eq!(status["attempts"], 1);
            assert_eq!(status["result"]["repository"], body["repository"]);
            return Ok(());
        }
        tokio::time::sleep(Duration::from_millis(150)).await;
    }
    anyhow::bail!("worker did not finish")
}

#[tokio::test]
#[ignore = "requires a disposable Podman stack"]
async fn measured_sci_replay_boundary_and_cache() -> Result<()> {
    let s = Stack::local()?;
    let (token, _) = s.register().await?;
    let req = |path: &str| {
        s.request(Method::POST, &format!("/api/v1/{path}"))
            .bearer_auth(&token)
    };
    let scan = s.scan();
    success(req("scans").json(&scan), 201).await?;
    let mut p = json!({"sourceId":Uuid::new_v4(),"repository":scan["repository"],"measuredAt":"2025-01-01T00:00:00Z","energyKwh":1.5,"gridGPerKwh":200,"embodiedG":50,"requests":2000,"boundary":"api","intensitySource":"meter"});
    let first = success(req("measurements").json(&p), 200).await?;
    assert_eq!(first["breakdown"]["sciGPer1kReq"], 175.);
    assert_eq!(
        success(req("measurements").json(&p), 200).await?["id"],
        first["id"]
    );
    p["boundary"] = json!("ui");
    error(req("measurements").json(&p), 409, "CONFLICT").await?;
    let candidate = p.clone();
    p["boundary"] = json!("api");
    error(
        req("carbon/compare").json(&json!({"baseline":p,"candidate":candidate})),
        422,
        "VALIDATION_ERROR",
    )
    .await?;
    let regions = || {
        s.request(Method::GET, "/api/v1/carbon/regions")
            .bearer_auth(&token)
    };
    let first = regions().send().await?.error_for_status()?;
    let etag = first.headers().get(header::ETAG).context("region etag")?;
    assert_eq!(
        regions()
            .header(header::IF_NONE_MATCH, etag)
            .send()
            .await?
            .status(),
        304
    );
    Ok(())
}

#[tokio::test]
#[ignore = "requires a disposable admin invitation for the accounts-test tenant"]
async fn account_lifecycle_and_enforced_scans() -> Result<()> {
    let Ok(code) = env::var("ECOSCAN_TEST_INVITE") else {
        return Ok(());
    };
    let stack = Stack::local()?;
    let post = |path: &str| stack.request(Method::POST, &format!("/api/v1/{path}"));
    let password = format!("{}Aa9!", Uuid::new_v4());
    let mut member = json!({"email":"owner@example.org","organization":"accounts-test","role":"Developer","invitationCode":code,"fullName":"Test Owner","password":password});
    let owner = success(post("auth/register").json(&member), 201).await?;
    let bearer = owner["accessToken"].as_str().context("owner")?;
    let action = |verb: &str| {
        post("auth/accounts")
            .bearer_auth(bearer)
            .json(&json!({"action":verb,"email":"member@example.org","role":"developer"}))
    };
    member["email"] = json!("member@example.org");
    member["invitationCode"] = success(action("invite"), 200).await?["code"].clone();
    let user = success(post("auth/register").json(&member), 201).await?;
    let session = user["accessToken"].as_str().context("member")?;
    let check = || {
        stack
            .request(Method::GET, "/api/v1/auth/me")
            .bearer_auth(session)
    };
    success(check(), 200).await?;
    let grant = success(action("recover"), 200).await?;
    let password = format!("{}Aa9!", Uuid::new_v4());
    let reset = || {
        post("auth/recover")
            .json(&json!({"email":member["email"],"code":grant["code"],"password":password}))
    };
    success(reset(), 200).await?;
    assert_eq!(reset().send().await?.status(), 403);
    assert_eq!(check().send().await?.status(), 401);
    success(
        post("auth/login").json(&json!({"email":member["email"],"password":password})),
        200,
    )
    .await?;
    success(action("role"), 200).await?;
    success(
        stack
            .request(Method::PUT, "/api/v1/rules")
            .bearer_auth(bearer)
            .json(&json!({"version":"v2","ruleIds":["ES-PY-21"],"enforce":true})),
        200,
    )
    .await?;
    let mut scan = stack.scan();
    scan["organization"] = json!("accounts-test");
    scan["findings"] = json!([]);
    let publish = |body: &Value| post("scans").bearer_auth(bearer).json(body);
    assert_eq!(publish(&scan).send().await?.status(), 409);
    scan["scanScope"] = json!("repository");
    scan["rulesetVersion"] = json!("test");
    scan["rulePackVersion"] = json!("v2");
    scan["ruleIds"] = json!(["ES-PY-21"]);
    let receipt = success(publish(&scan), 201).await?;
    assert_eq!(receipt["expectedPackVersion"], "v2");
    assert_eq!(receipt["promoted"], true);
    Ok(())
}

#[tokio::test]
#[ignore = "writes comparable scans in the disposable local stack"]
async fn stitch_totals_include_other_pages_and_require_comparable_savings() -> Result<()> {
    let stack = Stack::local()?;
    let (token, _) = stack.register().await?;
    let label = Uuid::new_v4().to_string();
    let post = |body: &Value| {
        stack
            .request(Method::POST, "/api/v1/scans")
            .bearer_auth(&token)
            .json(body)
    };
    let get = |path: &str| stack.request(Method::GET, path).bearer_auth(&token);
    let mut scan = stack.scan();
    scan["team"] = json!(format!("Platform {label}"));
    scan["repository"] = json!(format!("payments/{label}"));
    let detail = format!("/api/v1/repositories/lookup?repo=payments%2F{label}");
    success(post(&scan), 201).await?;
    let first = success(get(&detail), 200).await?;
    assert!(first["realWorldImpact"]["co2SavedKgYr"].is_null());
    assert_eq!(first["scanComparison"]["hasPreviousScan"], false);

    scan["scanId"] = json!(Uuid::new_v4());
    scan["carbonModel"]["energyKwh"] = json!(10);
    scan["carbonModel"]["operationalKwh"] = json!(10);
    scan["carbonModel"]["operationalKg"] = json!(2);
    success(post(&scan), 201).await?;
    let next = success(get(&detail), 200).await?;
    assert_eq!(next["realWorldImpact"]["energySavedKwh"], 10);
    assert_eq!(next["realWorldImpact"]["co2SavedKgYr"], 2.0);
    assert_eq!(next["scanComparison"]["hasPreviousScan"], true);

    let mut other = stack.scan();
    other["repository"] = json!(format!("gateway/{label}"));
    other["ecoScore"] = json!(72);
    success(post(&other), 201).await?;
    let page = success(
        get(&format!(
            "/api/v1/repositories?search={label}&limit=1&sort=scoreasc"
        )),
        200,
    )
    .await?;
    assert_eq!(page["total"], 2);
    assert_eq!(page["items"].as_array().context("items")?.len(), 1);
    assert_eq!(page["items"][0]["score"], 72.0);
    assert_eq!(page["totals"]["avgScore"], 83.5);
    assert_eq!(page["totals"]["passed"], 1);
    assert_eq!(page["totals"]["co2SavedKgYr"], 2.0);

    scan["scanId"] = json!(Uuid::new_v4());
    scan["carbonModel"]["annualRequests"] = json!(10000000);
    success(post(&scan), 201).await?;
    let changed = success(get(&detail), 200).await?;
    assert!(changed["realWorldImpact"]["co2SavedKgYr"].is_null());
    Ok(())
}
