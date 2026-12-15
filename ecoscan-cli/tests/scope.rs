use serde_json::{json, Value};
use std::{fs, process::Command};
#[test]
fn previews_isolate_modules_filters_and_rule_packs() {
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path();
    assert!(Command::new("git")
        .arg("init")
        .current_dir(root)
        .output()
        .unwrap()
        .status
        .success());
    fs::create_dir(root.join("sub")).unwrap();
    fs::write(root.join("sub/main.py"), "print(123)\n").unwrap();
    let run = |args: &[&str]| {
        Command::new(env!("CARGO_BIN_EXE_ecoscan"))
            .current_dir(root)
            .env_remove("ECOSCAN_API_URL")
            .args(["scan", "--metadata-preview"])
            .args(args)
            .output()
            .unwrap()
    };
    let read = |args: &[&str]| {
        let out = run(args);
        assert!(
            out.status.success(),
            "{}",
            String::from_utf8_lossy(&out.stderr)
        );
        serde_json::from_slice::<Value>(&out.stdout).unwrap()
    };
    let full = read(&["."]);
    assert_eq!(full["scanScope"], "repository");
    assert_eq!(read(&["sub"])["scanScope"], "component:sub");
    assert_ne!(
        read(&["sub", "--redact-paths"])["scanScope"],
        "component:sub"
    );
    let one = read(&[".", "--rule", "ES-PY-21"]);
    let two = read(&[".", "--rule", "ES-PY-22"]);
    assert_eq!(one["scanScope"], "filtered");
    assert_ne!(one["rulesetVersion"], two["rulesetVersion"]);
    let args = [".", "--rule-pack", "pack.json"];
    for ids in [
        json!(["GCI519"]),
        json!(["NOPE"]),
        json!(["ES-PY-21", "es-py-21"]),
    ] {
        fs::write(
            root.join("pack.json"),
            json!({"version":"one","ruleIds":ids}).to_string(),
        )
        .unwrap();
        assert!(!run(&args).status.success());
    }
    fs::write(
        root.join("pack.json"),
        json!({"version":"one","ruleIds":["ES-PY-22","ES-PY-21"],"enforce":true}).to_string(),
    )
    .unwrap();
    let pack = read(&args);
    assert_eq!(pack["ruleIds"], json!(["ES-PY-21", "ES-PY-22"]));
    assert_eq!(pack["rulePackVersion"], "one");
    assert_ne!(full["rulesetVersion"], pack["rulesetVersion"]);
}
