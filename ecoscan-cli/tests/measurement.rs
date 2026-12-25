//! Window accounting exercises the executable, including stdin, file formats and history.
use serde_json::{json, Value};
use std::fs;
use std::io::Write;
use std::path::Path;
use std::process::{Command, Output, Stdio};
use tempfile::tempdir;

fn cli(dir: &Path) -> Command {
    let mut cmd = Command::new(env!("CARGO_BIN_EXE_ecoscan"));
    cmd.current_dir(dir)
        .env_clear()
        .env("HOME", dir)
        .env("PATH", std::env::var_os("PATH").unwrap());
    cmd
}
fn success(output: Output) -> Value {
    assert!(
        output.status.success(),
        "{}",
        String::from_utf8_lossy(&output.stderr)
    );
    serde_json::from_slice(&output.stdout).unwrap()
}
fn example() -> Value {
    serde_json::from_str(include_str!("../examples/solar-grid.json")).unwrap()
}
fn run(dir: &Path, input: &Value) -> Output {
    fs::write(dir.join("inventory.json"), input.to_string()).unwrap();
    cli(dir)
        .args(["measure", "--input", "inventory.json"])
        .output()
        .unwrap()
}
fn method(energy: Value) -> Value {
    let mut inv = example();
    for slot in inv["components"][0]["intervals"].as_array_mut().unwrap() {
        slot["energy"] = energy.clone();
    }
    inv
}

#[test]
fn time_weighting_autoscaling_embodied_and_gate_replay() {
    let d = tempdir().unwrap();
    let p = d.path();
    let report = success(run(p, &example()));
    assert_eq!(report["energy_kwh"], 0.75);
    assert_eq!(report["intervals"][0]["operational_g"], 50.);
    assert_eq!(report["energy_weighted_g_per_kwh"], 600.);
    assert_eq!(report["operational_g"], 450.);
    assert_eq!(report["embodied_g"], 30.);
    assert_eq!(report["sci_g_per_1k_requests"], 48.);
    fs::write(p.join("app.py"), "print('demo')").unwrap();
    let scan = cli(p)
        .args([
            "scan",
            ".",
            "--measurement",
            "inventory.json",
            "--max-sci",
            "47",
            "--db",
            "history.db",
            "-f",
            "json",
        ])
        .output()
        .unwrap();
    assert_eq!(
        scan.status.code(),
        Some(1),
        "{}",
        String::from_utf8_lossy(&scan.stderr)
    );
    let value: Value = serde_json::from_slice(&scan.stdout).unwrap();
    assert_eq!(value["measurement"], report);
    assert!(value["carbon"].is_null());
    fs::write(p.join("inventory.json"), "{}").unwrap();
    let replay = success(
        cli(p)
            .args(["history", "--db", "history.db", "--show", "1", "-f", "json"])
            .output()
            .unwrap(),
    );
    assert_eq!(replay["measurement"], report);
}
#[test]
fn interactive_inventory_round_trip() {
    let d = tempdir().unwrap();
    let p = d.path();
    let mut child = cli(p)
        .args(["measure", "--save", "answers.json"])
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .unwrap();
    let answers = [
        "demo",
        "none",
        "2026-01-01T00:00:00Z",
        "2026-01-02T00:00:00Z",
        "orders",
        "20",
        "ledger",
        "api",
        "cloud",
        "Docker",
        "zone",
        "AMD",
        "Linux",
        "Python",
        "fixed",
        "all",
        "2026-01-02T00:00:00Z",
        "1",
        "meter",
        "facility",
        "2",
        "grid",
        "zone hourly",
        "100",
        "300",
        "no",
        "manufacturer",
        "no",
        "40",
        "no",
    ]
    .join("\n");
    child
        .stdin
        .take()
        .unwrap()
        .write_all(answers.as_bytes())
        .unwrap();
    let report = success(child.wait_with_output().unwrap());
    assert_eq!(report["sci_g_per_unit"], 32.);
    assert!(report["sci_g_per_1k_requests"].is_null());
    assert_eq!(
        report,
        success(
            cli(p)
                .args(["measure", "--input", "answers.json"])
                .output()
                .unwrap()
        )
    );
}
#[test]
fn rejects_incomplete_or_invalid_inputs() {
    let d = tempdir().unwrap();
    for (pointer, bad) in [
        ("/completed", json!(0)),
        ("/boundary", json!(" ")),
        (
            "/components/0/intervals/1/end",
            json!("2026-06-01T03:00:00Z"),
        ),
        ("/components/0/intervals/0/supplies/0/percent", json!(10)),
        ("/components/0/intervals/1/energy/pue", json!(0.9)),
        (
            "/components/0/intervals/0/embodied/share_per_replica",
            json!(1.1),
        ),
        ("/components/0/intervals/1/replicas", json!(0)),
    ] {
        let mut input = example();
        *input.pointer_mut(pointer).unwrap() = bad;
        assert!(!run(d.path(), &input).status.success(), "{pointer}");
    }
    for energy in [
        json!({"kind":"facility"}),
        json!({"kind":"facility","kwh":2,"pue":2}),
        json!({"kind":"power","watts":-1,"pue":1}),
    ] {
        assert!(!run(d.path(), &method(energy)).status.success());
    }
}
#[test]
fn distinct_it_network_and_shared_energy() {
    let d = tempdir().unwrap();
    let mut inv = method(
        json!({"kind":"shared","host_it_kwh":1.0,"idle_it_kwh":0.5,"reserved_share":0.25,"usage_share":0.75,"pue":1.2}),
    );
    let mut net = method(json!({"kind":"network","ingress_gb":1,"egress_gb":8,"kwh_per_gb":0.1}))
        ["components"][0]
        .clone();
    net["name"] = json!("transport");
    net["intervals"][1]["energy"] = json!({"kind":"bandwidth","mean_mbps":20,"kwh_per_gb":0.1});
    inv["components"].as_array_mut().unwrap().push(net);
    let result = success(run(d.path(), &inv));
    assert_eq!(result["energy_kwh"], 3.);
    let curve = method(json!({"kind":"linear","idle_w":100,"peak_w":300,"load_pct":50,"pue":1.25}));
    assert_eq!(success(run(d.path(), &curve))["energy_kwh"], 0.75);
}
#[test]
fn codecarbon_deltas_already_include_pue() {
    let d = tempdir().unwrap();
    let p = d.path();
    fs::write(p.join("cc.csv"),"project_name,run_id,duration,energy_consumed,pue\n\"test, job\",A,3600,0.25,1.25\ntest,B,7200,9,1.25\ntest,A,7200,0.75,1.25\n").unwrap();
    let mut inv = method(
        json!({"kind":"codecarbon","file":"cc.csv","run_id":"A","run_start":"2026-06-01T02:30:00Z","applied_pue":1.25}),
    );
    assert_eq!(success(run(p, &inv))["operational_g"], 450.);
    inv["components"][0]["intervals"][0]["energy"]["applied_pue"] = json!(1.);
    assert!(!run(p, &inv).status.success());
    let csv = success(
        cli(p)
            .args([
                "correlate",
                "--source",
                "codecarbon",
                "--file",
                "cc.csv",
                "-f",
                "json",
            ])
            .output()
            .unwrap(),
    );
    assert_eq!(csv.as_array().unwrap().len(), 2);
    assert_eq!(csv[0]["total_kwh"], 0.75);
}
#[test]
fn kepler_counters_gauges_gaps_and_disjoint_series() {
    let d = tempdir().unwrap();
    let p = d.path();
    let mut input = method(
        json!({"kind":"kepler","file":"power.json","max_gap_seconds":3600,"pue":1.25,"distinct_by":"node"}),
    );
    let t = "2026-06-01T02:30:00Z"
        .parse::<chrono::DateTime<chrono::Utc>>()
        .unwrap()
        .timestamp();
    let metric = |node: &str| json!({"metric":{"__name__":"kepler_node_cpu_joules_total","zone":"package","node":node},"values":[[t,"5"],[t+3600,"360005"],[t+7200,"1080005"]]});
    let export = |rows: Value| {
        fs::write(
            p.join("power.json"),
            json!({"status":"success","data":{"resultType":"matrix","result":rows}}).to_string(),
        )
        .unwrap()
    };
    export(json!([metric("a"), metric("b")]));
    assert_eq!(success(run(p, &input))["operational_g"], 450.);
    export(json!([metric("a"), metric("a")]));
    assert!(!run(p, &input).status.success());
    let mut row = metric("a");
    row["values"][2][1] = json!("1");
    export(json!([row]));
    assert!(!run(p, &input).status.success());
    row["metric"]["__name__"] = json!("kepler_node_cpu_watts");
    row["values"] = json!([[t, "100"], [t + 3600, "300"], [t + 7200, "500"]]);
    export(json!([row]));
    assert_eq!(success(run(p, &input))["operational_g"], 450.);
    input["components"][0]["intervals"][1]["energy"]["max_gap_seconds"] = json!(300);
    assert!(!run(p, &input).status.success());
    fs::write(
        p.join("snapshot.prom"),
        "kepler_node_cpu_joules_total 3600\n",
    )
    .unwrap();
    assert!(!cli(p)
        .args(["correlate", "--file", "snapshot.prom", "--source", "kepler"])
        .output()
        .unwrap()
        .status
        .success());
}
#[test]
fn no_implicit_profile_and_no_language_only_savings() {
    let d = tempdir().unwrap();
    let p = d.path();
    fs::write(
        p.join("server.js"),
        "const app = express();\napp.listen(8080);\n// compression is disabled",
    )
    .unwrap();
    let scan = success(
        cli(p)
            .args([
                "scan",
                ".",
                "--no-history",
                "--rule",
                "WSG-4.3",
                "-f",
                "json",
            ])
            .output()
            .unwrap(),
    );
    assert!(scan["carbon"].is_null());
    assert_eq!(scan["issues"][0]["rule_id"], "WSG-4.3");
    for profile in ["azure-uk", "typo"] {
        assert!(!cli(p)
            .args(["estimate", ".", "--profile", profile])
            .output()
            .unwrap()
            .status
            .success());
    }
    assert!(!cli(p)
        .args([
            "estimate",
            ".",
            "--profile",
            "gcp",
            "--instance",
            "m6i.xlarge"
        ])
        .output()
        .unwrap()
        .status
        .success());
    let comparison = success(
        cli(p)
            .args([
                "compare",
                "aws",
                "aws",
                "--from-lang",
                "python",
                "--to-lang",
                "rust",
                "-f",
                "json",
            ])
            .output()
            .unwrap(),
    );
    assert_eq!(comparison["co2_saved_kg_year"], 0.);
    let scan = success(
        cli(p)
            .args([
                "scan",
                ".",
                "--db",
                "history.db",
                "--profile",
                "aws",
                "--grid-intensity",
                "80",
                "--requests",
                "5000",
                "-f",
                "json",
            ])
            .output()
            .unwrap(),
    );
    let replay = success(
        cli(p)
            .args(["history", "--db", "history.db", "--show", "1", "-f", "json"])
            .output()
            .unwrap(),
    );
    assert_eq!(scan["carbon"], replay["carbon"]);
    assert_eq!(scan["carbon"]["baseline_network_kwh_year"], 35.4);
}

#[test]
fn fleet_counter_totals_pass_an_exact_gate() {
    let dir = tempdir().unwrap();
    let root = dir.path();
    let mut input = method(
        json!({"kind":"kepler","file":"fleet.json","max_gap_seconds":3600,"pue":1.25,"distinct_by":"instance"}),
    );
    let start = input["start"]
        .as_str()
        .unwrap()
        .parse::<chrono::DateTime<chrono::Utc>>()
        .unwrap()
        .timestamp();
    input["completed"] = json!(2_000_000);
    for slot in input["components"][0]["intervals"].as_array_mut().unwrap() {
        slot["replicas"] = json!(1000);
    }
    // Each package draws 120 W for each hour. Across 1000 nodes and both
    // hours the facility uses 300 kWh. Manufacturing adds another 20 kg.
    let series:Vec<_>=(0..1000).map(|n|json!({
        "metric":{"__name__":"kepler_node_cpu_joules_total","zone":"package","instance":n.to_string()},
        "values":[[start,"1"],[start+3600,"432001"],[start+7200,"864001"]]
    })).collect();
    fs::write(
        root.join("fleet.json"),
        json!({"status":"success","data":{"resultType":"matrix","result":series}}).to_string(),
    )
    .unwrap();
    fs::write(root.join("inventory.json"), input.to_string()).unwrap();
    fs::write(root.join("app.py"), "print('demo')").unwrap();
    let scan = success(
        cli(root)
            .args([
                "scan",
                "app.py",
                "--measurement",
                "inventory.json",
                "--max-sci",
                "85",
                "--no-history",
                "-f",
                "json",
            ])
            .output()
            .unwrap(),
    );
    assert_eq!(scan["measurement"]["energy_kwh"], 300.);
    assert_eq!(scan["measurement"]["sci_g_per_1k_requests"], 85.);
    assert_eq!(scan["quality_gate"]["passed"], true);
}

#[test]
fn concat_study_uses_meter_deltas_at_equal_load() {
    let dir = tempdir().unwrap();
    let study = Path::new(env!("CARGO_MANIFEST_DIR")).join("examples/concat/study.json");
    let report = success(
        cli(dir.path())
            .args(["workload", "--input"])
            .arg(study)
            .output()
            .unwrap(),
    );
    let runs = report["runs"].as_array().unwrap();
    assert_eq!(runs.len(), 2);
    for (row, joules, cpu_ms, bytes, grams) in [
        (&runs[0], 2.16, 15., 2_500_000., 16.4),
        (&runs[1], 1.80, 10., 1_500_000., 14.0),
    ] {
        assert_eq!(row["successful_rps"], 100.);
        assert_eq!(row["meets_requirements"], true);
        assert_eq!(row["counters"]["cpu"]["busy_core_ms_per_success"], cpu_ms);
        assert_eq!(
            row["counters"]["memory"]["traffic_bytes_per_success"],
            bytes
        );
        assert!((row["joules_per_success"].as_f64().unwrap() - joules).abs() < 1e-9);
        assert!((row["sci_g_per_1k_requests"].as_f64().unwrap() - grams / 60.).abs() < 1e-9);
    }
}
