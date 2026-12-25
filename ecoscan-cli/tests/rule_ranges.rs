use ecoscan::{ranges::report, registry};
use serde_json::json;
use std::process::Command;

#[test]
fn local_cpu_measurements_stay_with_the_correct_variant() {
    let path = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("benchmarks/m2-python.json");
    let result = report(None, Some(&path)).unwrap();
    let rules = result["rules"].as_array().unwrap();
    assert_eq!(rules.len(), registry::all_rules().len());
    let mut measured = 0;
    for r in rules {
        assert!(!r["proposed_inputs"].as_str().unwrap().is_empty());
        for variant in r["variants"].as_array().unwrap() {
            assert!(variant["energy_j"].is_null());
            if !variant["cpu_ns"].is_null() {
                assert_eq!(variant["language"], "python");
                measured += 1;
            }
        }
    }
    assert_eq!(measured, 22);
    assert!(report(Some("absent-rule"), None).is_err());
}

#[test]
fn energy_deltas_are_paired_signed_and_require_evidence() {
    let dir = tempfile::tempdir().unwrap();
    let p = dir.path().join("study.json");
    let mut study = json!({
        "hardware":"test", "runtime":"test", "protocol":"fixture only", "unit":"request",
        "samples":[{"id":"GCI105","language":"python","input":"short","batch":1,
            "energy_j":[[1,3],[6,5],[5,5]]}]
    });
    let run = |v: &serde_json::Value| {
        std::fs::write(&p, v.to_string()).unwrap();
        report(Some("gci105"), Some(&p))
    };
    assert!(run(&study).is_err());
    study["energy_source"] = json!("synthetic rack fixture");
    let result = run(&study).unwrap();
    let row = &result["rules"][0]["variants"][0];
    assert!(row["cpu_ns"].is_null());
    assert_eq!(
        row["energy_j"]["cases"][0]["delta"],
        json!({"min":-2.0,"median":0.0,"max":1.0})
    );
    for invalid in [json!([[1, 2]]), json!([[-1, 1], [2, 3]]), json!([])] {
        study["samples"][0]["energy_j"] = invalid;
        assert!(run(&study).is_err());
    }
}

#[test]
fn cpu_sensitivity_preserves_ram_network_and_frequency() {
    let dir = tempfile::tempdir().unwrap();
    let run = |load: &str| {
        let out = Command::new(env!("CARGO_BIN_EXE_ecoscan"))
            .current_dir(dir.path())
            .args([
                "estimate",
                ".",
                "--no-history",
                "--profile",
                "gcp-europe-north1",
                "--freq-ratio",
                "0.8",
                "--cpu-util",
                load,
                "-f",
                "json",
            ])
            .output()
            .unwrap();
        assert!(
            out.status.success(),
            "{}",
            String::from_utf8_lossy(&out.stderr)
        );
        serde_json::from_slice::<serde_json::Value>(&out.stdout).unwrap()
    };
    std::fs::write(dir.path().join("example.py"), "print(1)").unwrap();
    let middle = run("40");
    let endpoints = &middle["cpu_load_range_kwh_year"];
    assert_eq!(endpoints[0], run("0")["baseline_total_kwh_year"]);
    assert_eq!(endpoints[1], run("100")["baseline_total_kwh_year"]);
    assert!(endpoints[0].as_f64().unwrap() < middle["baseline_total_kwh_year"].as_f64().unwrap());
}
