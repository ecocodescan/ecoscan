use ecoscan::{
    config::ScanFilter,
    engine::{analyze_source, native::CASES},
    model::Language,
};
use serde_json::Value;
use std::{
    fs,
    path::Path,
    process::{Command, Output},
};

fn cli(root: &Path, args: &[&str]) -> Output {
    Command::new(env!("CARGO_BIN_EXE_ecoscan"))
        .current_dir(root)
        .env_clear()
        .env("PATH", std::env::var_os("PATH").unwrap())
        .env("HOME", root)
        .args(args)
        .output()
        .unwrap()
}
fn json(out: Output) -> Value {
    assert!(
        out.status.success(),
        "{}",
        String::from_utf8_lossy(&out.stderr)
    );
    serde_json::from_slice(&out.stdout).unwrap()
}
fn git(root: &Path, args: &[&str]) {
    let status = Command::new("git")
        .args(args)
        .current_dir(root)
        .output()
        .unwrap();
    assert!(
        status.status.success(),
        "{}",
        String::from_utf8_lossy(&status.stderr)
    );
}
fn write(root: &Path, path: &str, data: &str) {
    let file = root.join(path);
    fs::create_dir_all(file.parent().unwrap()).unwrap();
    fs::write(file, data).unwrap()
}
#[test]
fn native_registry_and_paired_examples() {
    ecoscan::review::verify().unwrap();
    let coverage = ecoscan::review::coverage();
    assert_eq!(coverage["entries"], 334);
    assert_eq!(coverage["distinct"], 307);
    assert_eq!(coverage["paired_examples"], 78);
}
#[test]
fn native_rules_respect_selection_exclusions_comments_and_suppression() {
    for case in CASES {
        let id = case.meta.id;
        for &lang in case.meta.languages {
            let comment = match lang {
                Language::Vue | Language::Html => "<!--",
                Language::Sql => "--",
                Language::Python
                | Language::Shell
                | Language::Dockerfile
                | Language::Terraform
                | Language::Kubernetes => "#",
                _ => "//",
            };
            let filter = ScanFilter {
                include_rules: Some([id.to_owned()].into()),
                ..Default::default()
            };
            let check = |s: &str, f: &ScanFilter| analyze_source(Path::new("example"), lang, s, f);
            let issues = check(case.positive, &filter);
            assert_eq!(issues.len(), 1, "{id} {lang:?}");
            assert_eq!(issues[0].rule_id, id);
            assert!(check(case.negative, &filter).is_empty(), "{id}");
            let mut excluded = filter.clone();
            excluded.exclude_rules.insert(id.into());
            assert!(check(case.positive, &excluded).is_empty(), "{id}");
            let text = case
                .positive
                .lines()
                .map(|line| {
                    format!(
                        "{comment} {line} {}",
                        if matches!(lang, Language::Vue | Language::Html) {
                            "-->"
                        } else {
                            ""
                        }
                    )
                })
                .collect::<Vec<_>>()
                .join("\n");
            assert!(check(&text, &filter).is_empty(), "comment {id}");
            let mut lines: Vec<_> = case.positive.lines().map(str::to_owned).collect();
            let line = issues[0].line - 1;
            lines.insert(
                line,
                format!(
                    "{comment} ecoscan-ignore {id} -- fixture {}",
                    if matches!(lang, Language::Vue | Language::Html) {
                        "-->"
                    } else {
                        ""
                    }
                ),
            );
            assert!(
                check(&lines.join("\n"), &filter).is_empty(),
                "suppression {id}"
            );
        }
    }
}
#[test]
fn staged_uses_index_even_after_deleting_worktree_copy() {
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path();
    git(root, &["init", "-q"]);
    write(
        root,
        "my file.rs",
        "fn f(){for x in xs {reqwest::Client::new();}}",
    );
    git(root, &["add", "my file.rs"]);
    write(root, "my file.rs", "fn f(){}");
    let staged = || {
        json(cli(
            root,
            &["scan", ".", "--staged", "--no-history", "-f", "json"],
        ))
    };
    let result = staged();
    assert!(result["issues"]
        .as_array()
        .unwrap()
        .iter()
        .any(|i| i["rule_id"] == "ES-RS-05"));
    fs::remove_file(root.join("my file.rs")).unwrap();
    assert_eq!(staged()["files_scanned"], 1);
    let out = cli(
        root,
        &[
            "scan",
            ".",
            "--staged",
            "--metadata-out",
            "partial.json",
            "--no-history",
        ],
    );
    assert!(!out.status.success());
    assert!(!root.join("partial.json").exists());
}
#[test]
fn no_grade_on_unsupported_and_coverage_gate_counts_skip_reasons() {
    let d = tempfile::tempdir().unwrap();
    let p = d.path();
    write(p, "unknown.abc", "x");
    let zero = json(cli(p, &["scan", ".", "-f", "json", "--no-history"]));
    assert_eq!(zero["eco_grade"], "Not analyzed");
    assert!(zero["carbon"].is_null());
    write(p, "a.rs", "fn main(){}");
    write(p, "b.py", "a\0b");
    fs::File::create(p.join("big.ts"))
        .unwrap()
        .set_len(4194305)
        .unwrap();
    let out = cli(
        p,
        &[
            "scan",
            ".",
            "--min-coverage",
            "26",
            "--no-history",
            "-f",
            "json",
        ],
    );
    assert_eq!(out.status.code(), Some(1));
    let v: Value = serde_json::from_slice(&out.stdout).unwrap();
    let c = &v["coverage"];
    assert_eq!(c["percent"], 25.0);
    for key in ["oversized", "binary", "unsupported"] {
        assert_eq!(c[key], 1);
    }
    assert!(!cli(p, &["scan", "--min-coverage", "NaN"]).status.success());
}
#[test]
fn vue_nested_blocks_preserve_locations_and_container_aliases() {
    let s="<template>\n<template v-if=\"ok\">\n <p v-for=\"a in as.filter(ok)\"></p>\n</template>\n</template>\n<script setup lang=\"ts\">\nconst f = items.filter(valid)[0]\n</script>\n<style>\n@import 'style.css';\n</style>";
    let issues = analyze_source(Path::new("X.vue"), Language::Vue, s, &Default::default());
    for (id, row) in [("ES-VUE-01", 3), ("ES-JS-02", 7), ("GWF-02", 10)] {
        assert!(
            issues.iter().any(|i| i.rule_id == id
                && i.line == row
                && i.snippet == s.lines().nth(row - 1).unwrap()),
            "{id} {issues:#?}"
        );
    }
    for name in [
        "Containerfile",
        "Containerfile.dev",
        "test.Containerfile",
        "Dockerfile",
        "api.dockerfile",
    ] {
        assert_eq!(
            Language::from_path(Path::new(name)),
            Some(Language::Dockerfile)
        );
    }
    assert_eq!(
        Language::from_path(Path::new("Containerfile.rs")),
        Some(Language::Rust)
    );
}
#[test]
fn policy_packs_invalid_config_and_expired_suppressions() {
    let d = tempfile::tempdir().unwrap();
    let p = d.path();
    write(p,".ecoscan.toml","[policy]\nversion='1.0'\npack='backend'\nrequire_suppression_reason=true\nsuppression_expiry_days=30");
    let scan = || {
        json(cli(
            p,
            &["scan", ".", "--no-history", "-r", "ES-RS-05", "-f", "json"],
        ))
    };
    for (reason, n) in [
        (" -- old expires=2000-01-01".to_owned(), 1),
        ("".into(), 1),
        (
            format!(" -- ticket expires={}", chrono::Utc::now().date_naive()),
            0,
        ),
    ] {
        write(p,"x.rs",&format!("// ecoscan-ignore ES-RS-05{reason}\nfn f(){{for i in xs {{reqwest::Client::new();}}}}"));
        assert_eq!(scan()["issues"].as_array().unwrap().len(), n);
    }
    write(p, ".ecoscan.toml", "[policy]\nversion='2.0'");
    assert!(!cli(p, &["scan", "."]).status.success());
}
#[test]
fn preview_has_no_network_or_local_history_and_matches_export() {
    let d = tempfile::tempdir().unwrap();
    let p = d.path();
    write(p, "private-file.py", "all([x>0 for x in xs])");
    let value = json(cli(
        p,
        &[
            "scan",
            ".",
            "--metadata-preview",
            "--api-url",
            "http://bad",
            "--redact-paths",
            "--redact-git",
            "--metadata-out",
            "preview.json",
            "--db",
            "history.db",
        ],
    ));
    assert!(!p.join("history.db").exists());
    assert_eq!(
        value,
        serde_json::from_slice::<Value>(&fs::read(p.join("preview.json")).unwrap()).unwrap()
    );
    assert!(!value.to_string().contains("private-file"));
    assert!(!value.to_string().contains("all(["));
    assert!(value["gitCommit"].is_null());
    assert_eq!(value["gitBranch"], "redacted");
    assert!(value["findings"][0]["filePath"]
        .as_str()
        .unwrap()
        .starts_with("file-"));
    assert_eq!(value["methodologyVersion"], "ecoscan-1");
    let _: ecoscan::api_client::ApiIngestScanPayload = serde_json::from_value(value).unwrap();
}
#[test]
fn component_scores_gates_history_and_transitive_changes() {
    let d = tempfile::tempdir().unwrap();
    let p = d.path();
    git(p, &["init", "-q"]);
    write(p,".ecoscan.toml","[components.lib]\nowner='Core'\nminimum_score=100\n[components.api]\ndepends_on=['lib']\n[components.web]\ndepends_on=['api']\n[components.other]");
    for name in ["lib", "api", "web", "other"] {
        write(p, &format!("{name}/main.rs"), "fn main(){}");
    }
    git(p, &["add", "."]);
    git(
        p,
        &[
            "-c",
            "user.name=Test",
            "-c",
            "user.email=test@example.org",
            "commit",
            "-qm",
            "base",
        ],
    );
    let db = tempfile::tempdir().unwrap();
    let db = db.path().join("history.db");
    let run = || {
        cli(
            p,
            &["scan", ".", "--db", db.to_str().unwrap(), "-f", "json"],
        )
    };
    let first = json(run());
    assert_eq!(first["coverage"]["components"].as_array().unwrap().len(), 4);
    write(
        p,
        "lib/main.rs",
        "fn f(){for x in xs {reqwest::Client::new();}}",
    );
    let out = run();
    assert_eq!(out.status.code(), Some(1));
    let val: Value = serde_json::from_slice(&out.stdout).unwrap();
    let lib = val["coverage"]["components"]
        .as_array()
        .unwrap()
        .iter()
        .find(|s| s["path"] == "lib")
        .unwrap();
    assert_eq!(lib["previous_score"], 100.0);
    assert_eq!(lib["owner"], "Core");
    let out = cli(
        p,
        &[
            "scan",
            ".",
            "--no-history",
            "--changed",
            "--affected",
            "-f",
            "json",
        ],
    );
    let val: Value = serde_json::from_slice(&out.stdout).unwrap();
    assert_eq!(val["files_scanned"], 3);
    assert_eq!(val["coverage"]["scope"], "affected");
}
#[test]
fn scan_separates_static_score_from_modeled_intensity() {
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path();
    let scan = |requests: &str, grid: &str| {
        let args = [
            "scan",
            ".",
            "--no-history",
            "-f",
            "json",
            "--rule",
            "ES-PY-21",
            "--profile",
            "aws-us-east-1",
            "--requests",
            requests,
            "--grid-intensity",
            grid,
        ];
        let result: ecoscan::telemetry::EnrichedScanEnvelope =
            serde_json::from_value(json(cli(root, &args))).unwrap();
        (result.report, result.carbon.unwrap())
    };
    write(root, "app.py", "total = len(Order.objects.all())\n");
    let (report, base) = scan("1000000", "400");
    let (busier, more_requests) = scan("2000000", "400");
    let (relocated, cleaner_grid) = scan("1000000", "100");
    write(root, "app.py", "total = Order.objects.all().count()\n");
    let (fixed, after_fix) = scan("1000000", "400");

    assert_eq!(report.issues[0].rule_id, "ES-PY-21");
    assert_eq!(report.eco_score, busier.eco_score);
    assert_eq!(report.eco_score, relocated.eco_score);
    assert!(fixed.eco_score > report.eco_score);
    assert_eq!(base.provenance["basis"], "modeled");
    for variant in [&more_requests, &cleaner_grid, &after_fix] {
        assert_eq!(
            base.baseline_operational_kwh_year,
            variant.baseline_operational_kwh_year
        );
    }
    let kg = base.baseline_total_co2_kg_year;
    assert_eq!(kg, more_requests.baseline_total_co2_kg_year);
    assert_eq!(kg, after_fix.baseline_total_co2_kg_year);
    assert!(cleaner_grid.baseline_total_co2_kg_year < kg);
    for (model, monthly) in [(&base, 1_000_000.), (&more_requests, 2_000_000.)] {
        let expected = kg * 1_000. / (monthly * 12. / 1_000.);
        assert!((model.baseline_sci_g_per_1k_req - expected).abs() <= 0.005);
    }
}

#[test]
fn sci_provenance_uncertainty_validation_and_plan() {
    let d = tempfile::tempdir().unwrap();
    let p = d.path();
    let mut args = [
        "sci",
        "--energy-kwh",
        "20",
        "--grid-g-kwh",
        "200",
        "--embodied-g",
        "1000",
        "--units",
        "5000",
        "--unit",
        "1000 requests",
        "--boundary",
        "service",
        "--energy-source",
        "meter",
        "--grid-source",
        "site",
        "--observed-at",
        "2026-01-01T00:00:00Z",
        "--energy-error-kwh",
        "1",
    ];
    let value = json(cli(p, &args));
    assert_eq!(value["sci_g_per_unit"], 1.0);
    assert_eq!(value["energy_bounds_kwh"], serde_json::json!([19., 21.]));
    assert_eq!(
        value["energy_only_bounds_g_per_unit"],
        serde_json::json!([0.96, 1.04])
    );
    args[8] = "0";
    assert!(!cli(p, &args).status.success());
    write(p, "a.py", "all([x>0 for x in xs])\nall([x>0 for x in xs])");
    let plan = json(cli(p, &["plan", ".", "-r", "ES-PY-16"]));
    assert_eq!(plan["items"][0]["findings"], 2);
    let model = json(cli(
        p,
        &[
            "scan",
            ".",
            "--no-history",
            "-f",
            "json",
            "--profile",
            "onprem",
            "--grid-intensity",
            "300",
        ],
    ));
    assert_eq!(model["carbon"]["provenance"]["basis"], "modeled");
    assert_eq!(
        model["carbon"]["provenance"]["grid_source"],
        "operator-override"
    );
}
#[test]
fn json_commands_and_doctor_are_redacted() {
    let d = tempfile::tempdir().unwrap();
    let p = d.path();
    let info = json(cli(p, &["doctor"]));
    assert_eq!(info["api_checked"], false);
    assert_eq!(info["registry_verified"], true);
    assert!(cli(p, &["rules", "verify"]).status.success());
    assert!(cli(p, &["rules", "explain", "ES-RS-04"]).status.success());
    assert_eq!(json(cli(p, &["rules", "coverage"]))["paired_examples"], 78);
    assert_eq!(
        json(cli(p, &["publish", "pending", "--queue-dir", "pending"])),
        serde_json::json!([])
    );
}
#[test]
fn compound_mutations_and_scalar_queries_avoid_spurious_advice() {
    let src = "fn f(){\nlet mut diff = 0_u8;\nfor x in xs {\ndiff |= x;\n}\n}";
    assert!(
        !analyze_source(Path::new("x.rs"), Language::Rust, src, &Default::default())
            .iter()
            .any(|i| i.rule_id == "GCI82")
    );
    use ecoscan::engine::common::is_unbounded_select_sql;
    assert!(!is_unbounded_select_sql(
        "SELECT COALESCE(extract(epoch FROM now()-min(queued_at))::bigint,0) FROM rollup_jobs"
    ));
    assert!(is_unbounded_select_sql(
        "SELECT count(*) FROM data GROUP BY team"
    ));
}

#[test]
fn manifest_dependencies_include_transitive_consumers_without_unrelated_packages() {
    let d = tempfile::tempdir().unwrap();
    let p = d.path();
    git(p, &["init", "-q"]);
    for name in ["core", "api", "extra"] {
        let deps = if name == "api" {
            r#"{"core":"workspace:*"}"#
        } else {
            "{}"
        };
        write(
            p,
            &format!("{name}/package.json"),
            &format!(r#"{{"name":"{name}","dependencies":{deps}}}"#),
        );
        write(p, &format!("{name}/main.ts"), "const value=1;");
    }
    write(p,"web/Cargo.toml","[package]\nname='web'\nversion='0.1.0'\n[dependencies]\nservice={package='api',path='../api'}");
    write(p, "web/src/main.rs", "fn main(){}");
    write(p, "extra/other.dat", "excluded");
    git(p, &["add", "."]);
    git(
        p,
        &[
            "-c",
            "user.name=Test",
            "-c",
            "user.email=test@example.org",
            "commit",
            "-qm",
            "base",
        ],
    );
    write(p, "core/main.ts", "const value=2;");
    let report = json(cli(
        p,
        &[
            "scan",
            "--changed",
            "--affected",
            "--no-history",
            "-f",
            "json",
        ],
    ));
    let items = report["coverage"]["components"].as_array().unwrap();
    let paths: Vec<_> = items.iter().map(|v| v["path"].as_str().unwrap()).collect();
    assert_eq!(paths, ["api", "core", "web"]);
    assert_eq!(report["coverage"]["unsupported"], 1);
}
#[test]
fn rule_maturity_and_stable_thread_results() {
    let dir = tempfile::tempdir().unwrap();
    let p = dir.path();
    write(p, "x.py", "all([x>0 for x in xs])");
    write(
        p,
        ".ecoscan.toml",
        "[rules]\napproved=true\nexperimental=false",
    );
    let scan = |n: &str| {
        json(cli(
            p,
            &[
                "scan",
                ".",
                "--no-history",
                "--threads",
                n,
                "-f",
                "json",
                "-r",
                "ES-PY-16",
            ],
        ))
    };
    assert_eq!(scan("1")["issues"], serde_json::json!([]));
    write(
        p,
        ".ecoscan.toml",
        "[rules]\napproved=false\nexperimental=true",
    );
    assert_eq!(scan("1")["issues"], scan("4")["issues"]);
    assert_eq!(scan("4")["issues"].as_array().unwrap().len(), 1);
    assert!(!cli(p, &["scan", "-r", "GCI519"]).status.success());
}
