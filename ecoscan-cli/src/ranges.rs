//! Proposed inputs and measured pairs are separate. Never infer watts from a rule.
use crate::registry;
use anyhow::{ensure, Context, Result};
use serde::Deserialize;
use serde_json::{json, Value};
use std::collections::{HashMap, HashSet};
use std::path::Path;

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Catalog {
    plan: Vec<Plan>,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Plan {
    ids: Vec<String>,
    inputs: String,
    track: String,
    reference: Option<String>,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Study {
    hardware: String,
    runtime: String,
    protocol: String,
    unit: String,
    energy_source: Option<String>,
    samples: Vec<Sample>,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Sample {
    id: String,
    language: String,
    input: String,
    batch: u64,
    cpu_ns: Option<Vec<[f64; 2]>>,
    energy_j: Option<Vec<[f64; 2]>>,
    evidence: Option<crate::savings::Evidence>,
    /// Absolute error for each side, already normalized to one unit.
    energy_error_j: Option<f64>,
}

fn catalog() -> Result<Catalog> {
    let c: Catalog = toml::from_str(include_str!("rule_inputs.toml"))?;
    let mut seen = HashSet::new();
    for p in &c.plan {
        ensure!(
            !p.inputs.trim().is_empty() && !p.track.trim().is_empty() && !p.ids.is_empty(),
            "Empty rule test plan"
        );
        for id in &p.ids {
            ensure!(seen.insert(id.as_str()), "Duplicate test plan for {id}");
        }
    }
    let expected: HashSet<_> = registry::all_rules().iter().map(|r| r.id).collect();
    ensure!(
        seen == expected,
        "Rule input coverage mismatch. Missing {:?}, unknown {:?}",
        expected.difference(&seen),
        seen.difference(&expected)
    );
    Ok(c)
}

pub fn verify() -> Result<()> {
    catalog().map(|_| ())
}

fn validate(study: &Study) -> Result<()> {
    ensure!(
        !study.samples.is_empty()
            && [
                &study.hardware,
                &study.runtime,
                &study.unit,
                &study.protocol
            ]
            .iter()
            .all(|s| !s.trim().is_empty()),
        "Provide hardware, runtime, protocol, unit and paired samples"
    );
    let mut keys = HashSet::new();
    for s in &study.samples {
        let matches = registry::all_rules()
            .iter()
            .filter(|r| r.id == s.id && r.languages.iter().any(|l| l.slug() == s.language))
            .count();
        ensure!(
            matches == 1,
            "Unknown or ambiguous rule variant {} / {}",
            s.id,
            s.language
        );
        ensure!(
            !s.input.trim().is_empty()
                && s.batch > 0
                && keys.insert((&s.id, &s.language, s.input.trim())),
            "Missing or duplicate case for {}",
            s.id
        );
        ensure!(
            s.cpu_ns.is_some() || s.energy_j.is_some(),
            "Supply CPU time or energy pairs"
        );
        if let (Some(cpu), Some(energy)) = (&s.cpu_ns, &s.energy_j) {
            ensure!(
                cpu.len() == energy.len(),
                "Unmatched CPU and energy repetitions"
            );
        }
        ensure!(
            s.energy_j.is_some() || (s.energy_error_j.is_none() && s.evidence.is_none()),
            "Energy evidence needs energy pairs"
        );
        if s.energy_j.is_some() {
            ensure!(
                study
                    .energy_source
                    .as_ref()
                    .is_some_and(|s| !s.trim().is_empty()),
                "Provide energy_source with meter and boundary"
            );
        }
        for pairs in [&s.cpu_ns, &s.energy_j].into_iter().flatten() {
            ensure!(
                pairs.len() >= 2 && pairs.iter().flatten().all(|n| n.is_finite() && *n >= 0.),
                "Require at least two nonnegative finite pairs per metric for {}",
                s.id
            );
        }
    }
    Ok(())
}

fn stats(mut values: Vec<f64>) -> Value {
    values.sort_by(f64::total_cmp);
    let k = values.len() / 2;
    let median = if values.len().is_multiple_of(2) {
        values[k - 1].midpoint(values[k])
    } else {
        values[k]
    };
    json!({"min":values[0],"median":median,"max":values.last()})
}

fn metric(cases: &[&Sample], energy: bool) -> Result<Value> {
    let mut deltas = vec![];
    let mut summaries = vec![];
    for case in cases {
        let Some(pairs) = (if energy { &case.energy_j } else { &case.cpu_ns }) else {
            continue;
        };
        let differences: Vec<_> = pairs.iter().map(|[a, b]| a - b).collect();
        let delta = stats(differences.clone());
        deltas.push(delta["median"].as_f64().unwrap());
        let mut summary = json!({"input":case.input,"batch":case.batch,"pairs":pairs.len(),
            "baseline":stats(pairs.iter().map(|v|v[0]).collect()),
            "candidate":stats(pairs.iter().map(|v|v[1]).collect()),"delta":delta});
        if energy {
            ensure!(
                case.energy_error_j.is_none_or(|e| e.is_finite() && e >= 0.),
                "Invalid energy error"
            );
            summary["savings_j_per_unit"] = crate::savings::summarize(
                &differences,
                case.evidence.as_ref(),
                case.energy_error_j.map(|e| 2. * e),
                None,
            )?;
        }
        summaries.push(summary);
    }
    if deltas.is_empty() {
        return Ok(Value::Null);
    }
    Ok(
        json!({"case_medians_delta":stats(deltas),"cases":summaries,"missing_cases":cases.len()-summaries.len()}),
    )
}

pub fn report(id: Option<&str>, path: Option<&Path>) -> Result<Value> {
    let study: Option<Study> = path
        .map(|p| -> Result<_> {
            let file = std::fs::File::open(p).with_context(|| p.display().to_string())?;
            Ok(serde_json::from_reader(std::io::BufReader::new(file))?)
        })
        .transpose()?;
    let mut data: HashMap<(&str, &str), Vec<&Sample>> = HashMap::new();
    let provenance = if let Some(s) = &study {
        validate(s)?;
        for sample in &s.samples {
            data.entry((&sample.id, &sample.language))
                .or_default()
                .push(sample);
        }
        json!({"hardware":s.hardware,"runtime":s.runtime,"protocol":s.protocol,"unit":s.unit,"energy_source":s.energy_source})
    } else {
        Value::Null
    };
    let catalog = catalog()?;
    let mut rows = vec![];
    for r in registry::all_rules()
        .iter()
        .filter(|r| id.is_none_or(|name| name.eq_ignore_ascii_case(r.id)))
    {
        let plan = catalog
            .plan
            .iter()
            .find(|p| p.ids.iter().any(|key| key == r.id))
            .context("Missing rule test plan")?;
        let mut variants = Vec::new();
        for l in r.languages {
            let cases = data
                .get(&(r.id, l.slug()))
                .map(Vec::as_slice)
                .unwrap_or_default();
            variants.push(json!({"language":l.slug(),"cpu_ns":metric(cases,false)?,"energy_j":metric(cases,true)?}));
        }
        rows.push(json!({"id":r.id,"status":r.status,"title":r.title,"candidate":r.recommendation,
            "proposed_inputs":plan.inputs,"track":plan.track,"reference":plan.reference,"variants":variants}));
    }
    ensure!(!rows.is_empty(), "Unknown rule ID");
    Ok(
        json!({"scope":"Proposed test inputs. Observed ranges only for supplied pairs per unit. Delta = baseline minus candidate. Negative means regression. Null means unavailable. No guaranteed bounds or fleet extrapolation.","study":provenance,"rules":rows}),
    )
}
