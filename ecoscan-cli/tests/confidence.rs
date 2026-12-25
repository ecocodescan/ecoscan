//! Deterministic arithmetic fixtures. No production measurements or network.
use ecoscan::{evidence, measure, ranges};
use serde_json::{json, Value};
use std::{fs, path::Path};
use tempfile::tempdir;

fn write(path: &Path, v: &Value) {
    fs::write(path, v.to_string()).unwrap();
}
fn close(value: &Value, expected: f64) {
    assert!(
        (value.as_f64().unwrap() - expected).abs() < 1e-7,
        "{value} vs {expected}"
    );
}

#[test]
fn paired_interval_regressions_and_missing_evidence() {
    let d = tempdir().unwrap();
    let path = d.path().join("samples.json");
    let mut s = json!({"hardware":"fixture","runtime":"test","unit":"request","protocol":"paired test","energy_source":"meter arithmetic fixture",
        "samples":[{"id":"GCI105","language":"python","batch":1,"input":"same input","energy_error_j":0.1,
        "evidence":{"basis":"metered","independent_pairs":true,"equivalent_work":true,"design":"test independent run pairs"},
        "energy_j":[[6,5],[7,5],[8,5],[9,5],[10,5]]}]});
    let report = |v: &Value| {
        write(&path, v);
        ranges::report(Some("GCI105"), Some(&path)).unwrap()["rules"][0]["variants"][0]["energy_j"]
            ["cases"][0]["savings_j_per_unit"]
            .clone()
    };
    let result = report(&s);
    assert_eq!(result["result"], "savings");
    close(&result["best_observed"], 5.);
    close(&result["worst_observed"], 1.);
    // df=4, t(0.975)=2.776445105, standard error=sqrt(0.5).
    close(&result["mean_ci95"][0], 1.03675684);
    close(&result["mean_ci95"][1], 4.96324316);
    s["samples"][0]["energy_error_j"] = json!(1.);
    assert_eq!(report(&s)["result"], "inconclusive");
    s["samples"][0]["energy_error_j"] = json!(0.1);
    s["samples"][0]["energy_j"] = json!([[5, 6], [5, 7], [5, 8], [5, 9], [5, 10]]);
    assert_eq!(report(&s)["result"], "regression");
    s["samples"][0]["evidence"]["independent_pairs"] = json!(false);
    assert!(report(&s)["mean_ci95"].is_null());
    s["samples"][0]["evidence"]["independent_pairs"] = json!(true);
    s["samples"][0]["energy_j"] = json!([[5, 6], [6, 7]]);
    assert!(report(&s)["mean_ci95"].is_null());
    s["samples"][0].as_object_mut().unwrap().remove("evidence");
    assert_eq!(report(&s)["ci_unavailable_reason"], "missing_study_design");
}

#[test]
fn validation_separates_precision_and_meter_accuracy() {
    let d = tempdir().unwrap();
    let file = d.path().join("reviews.json");
    let mut v: Value = serde_json::from_str(include_str!("../examples/validation.json")).unwrap();
    v["independent"] = json!(true);
    write(&file, &v);
    let report = evidence::evaluate(&file).unwrap();
    close(&report["rules"][0]["precision"]["rate"], 0.5);
    close(
        &report["rules"][0]["precision"]["wilson_ci95"][0],
        0.09453121,
    );
    close(&report["energy"]["within_tolerance"]["rate"], 2. / 3.);
    close(&report["energy"]["mae_kwh"], 0.55 / 3.);
    v["reviews"][1]["case_id"] = json!("a");
    write(&file, &v);
    assert!(evidence::evaluate(&file).is_err());
}

#[test]
fn meter_supply_bounds_and_matched_workload() {
    let d = tempdir().unwrap();
    let p = d.path();
    let mut inv: Value = serde_json::from_str(include_str!("../examples/meter.json")).unwrap();
    let path = p.join("study.json");
    let mut study = json!({"protocol":"same trace","target_rps":1,"baseline":"a","max_failure_percent":0,"max_p99_ms":10,"runs":[],
        "comparisons":[{"name":"implementation","pairs":[["a","b"],["c","d"],["e","f"]],
        "evidence":{"design":"fixture for repeated blocks","independent_pairs":true,"equivalent_work":true,"basis":"metered"}}]});
    for (i, name) in ["a", "b", "c", "d", "e", "f"].into_iter().enumerate() {
        let file = format!("{name}.json");
        inv["start"] = json!(format!("2026-01-01T{}:00:00Z", 10 + i));
        let end = json!(format!("2026-01-01T{}:00:00Z", 11 + i));
        inv["end"] = end.clone();
        let slot = &mut inv["components"][0]["intervals"][0];
        slot["end"] = end;
        slot["energy"]["end_kwh"] = json!([70.5, 70.2, 70.5, 70.19, 70.5, 70.21][i]);
        write(&p.join(&file), &inv);
        study["runs"].as_array_mut().unwrap().push(json!({"name":name,"offered":3600,"inventory":file,"evidence":"fixture","p99_ms":5,"equivalent_results":true,
        "counters":{"scope":"fleet","source":"test","activity":{"cache_misses":7200}}}));
    }
    let compare = |study: &Value| {
        write(&path, study);
        measure::workload::compare(Some(&path)).unwrap()
    };
    let report = compare(&study);
    let elec = &report["runs"][0]["electricity"];
    close(&elec["mean_watts"], 500.);
    close(&elec["by_source_kwh"]["solar"], 0.2);
    close(&elec["operational_bounds_g"][0], 147.);
    close(&elec["operational_bounds_g"][1], 173.4);
    close(
        &report["runs"][0]["counters"]["activity_per_success"]["cache_misses"],
        2.,
    );
    let delta = &report["comparisons"][0]["savings_j_per_success"];
    close(&delta["mean"], 300.);
    close(&delta["absolute_error_bound"], 20.);
    assert_eq!(delta["result"], "savings");
    study["runs"][1]["p99_ms"] = json!(15);
    assert!(compare(&study)["comparisons"][0]["savings_j_per_success"]["mean_ci95"].is_null());
    study["comparisons"][0]["pairs"][0][1] = json!("c");
    write(&path, &study);
    assert!(measure::workload::compare(Some(&path)).is_err());
}
