//! Empirical detection precision and held-out energy prediction accuracy.
//! Each file describes a single validation population and one method version.
use crate::{model::Language, registry};
use anyhow::{ensure, Context, Result};
use serde::Deserialize;
use serde_json::{json, Value};
use std::{
    collections::{BTreeMap, HashSet},
    path::Path,
};

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Validation {
    scope: String,
    source: String,
    independent: bool,
    #[serde(default)]
    reviews: Vec<Review>,
    energy: Option<EnergyCheck>,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Review {
    case_id: String,
    rule: String,
    language: Language,
    detected: bool,
    confirmed: bool,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct EnergyCheck {
    meter: String,
    tolerance_percent: f64,
    held_out: bool,
    windows: Vec<Window>,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Window {
    id: String,
    predicted_kwh: f64,
    reference_kwh: f64,
}

fn rate(hits: usize, total: usize, independent: bool) -> Value {
    if total == 0 {
        return Value::Null;
    }
    let n = total as f64;
    let p = hits as f64 / n;
    let z = 1.959963984540054;
    let a = z * z / n;
    let center = (p + a / 2.) / (1. + a);
    let half = z * (p * (1. - p) / n + a / (4. * n)).sqrt() / (1. + a);
    let bounds = independent.then_some([
        if hits == 0 { 0. } else { center - half },
        if hits == total { 1. } else { center + half },
    ]);
    json!({"hits":hits,"total":total,"rate":p,"wilson_ci95":bounds})
}

impl EnergyCheck {
    fn evaluate(&self, independent: bool) -> Result<Value> {
        ensure!(
            self.held_out && !self.meter.trim().is_empty() && !self.windows.is_empty(),
            "Provide held-out windows and a reference meter"
        );
        ensure!(
            self.tolerance_percent.is_finite() && self.tolerance_percent >= 0.,
            "Invalid tolerance"
        );
        let mut ids = HashSet::new();
        let (mut abs, mut reference, mut bias, mut norm) = (0., 0., 0., 0_f64);
        let mut hits = 0;
        let mut positive = 0;
        for w in &self.windows {
            ensure!(
                !w.id.trim().is_empty() && ids.insert(w.id.trim()),
                "Repeated or missing validation window"
            );
            ensure!(
                [w.predicted_kwh, w.reference_kwh]
                    .iter()
                    .all(|v| v.is_finite() && *v >= 0.),
                "Invalid validation kWh"
            );
            let diff = w.predicted_kwh - w.reference_kwh;
            abs += diff.abs();
            bias += diff;
            norm = norm.hypot(diff);
            reference += w.reference_kwh;
            if w.reference_kwh > 0. {
                positive += 1;
                let tolerance = self.tolerance_percent / 100.;
                let relative = diff.abs() / w.reference_kwh;
                // Allow floating-point cancellation at the inclusive tolerance boundary.
                hits += usize::from(
                    relative <= tolerance
                        || (tolerance > 0.
                            && relative - tolerance <= 4. * f64::EPSILON * tolerance.max(1.)),
                );
            }
        }
        let n = self.windows.len() as f64;
        let wape = (reference > 0.).then(|| abs / reference * 100.);
        ensure!(
            abs.is_finite()
                && reference.is_finite()
                && norm.is_finite()
                && wape.is_none_or(f64::is_finite),
            "Validation overflow"
        );
        Ok(
            json!({"reference_meter":self.meter,"windows":self.windows.len(),
            "bias_kwh":bias/n,"mae_kwh":abs/n,"rmse_kwh":norm/n.sqrt(),"wape_percent":wape,
            "tolerance_percent":self.tolerance_percent,"within_tolerance":rate(hits,positive,independent),
            "zero_reference_windows":self.windows.len()-positive}),
        )
    }
}

pub fn evaluate(path: &Path) -> Result<Value> {
    let file = std::fs::File::open(path).with_context(|| path.display().to_string())?;
    let v: Validation = serde_json::from_reader(std::io::BufReader::new(file))?;
    ensure!(
        !v.scope.trim().is_empty()
            && !v.source.trim().is_empty()
            && (!v.reviews.is_empty() || v.energy.is_some()),
        "Document validation scope and source and provide reviews or energy windows"
    );
    let mut cases = HashSet::new();
    let mut counts = BTreeMap::new();
    for r in &v.reviews {
        ensure!(
            registry::all_rules()
                .iter()
                .any(|rule| rule.id == r.rule && rule.languages.contains(&r.language))
                && !registry::CATALOG_ONLY.contains(&r.rule.as_str()),
            "Unknown detector variant {} / {}",
            r.rule,
            r.language.slug()
        );
        ensure!(
            !r.case_id.trim().is_empty() && cases.insert((&r.rule, r.language, r.case_id.trim())),
            "Duplicate or missing review identifier"
        );
        let [tp, fp, miss, tn] = counts.entry((&r.rule, r.language)).or_insert([0usize; 4]);
        match (r.detected, r.confirmed) {
            (true, true) => *tp += 1,
            (true, false) => *fp += 1,
            (false, true) => *miss += 1,
            (false, false) => *tn += 1,
        }
    }
    let rules:Vec<_>=counts.into_iter().map(|((id,lang),[tp,fp,miss,tn])|json!({
        "rule":id,"language":lang,"true_positive":tp,"false_positive":fp,"false_negative":miss,"true_negative":tn,
        "precision":rate(tp,tp+fp,v.independent),
        "recall":if miss+tn>0 {rate(tp,tp+miss,v.independent)} else {Value::Null}
    })).collect();
    let energy = v.energy.map(|e| e.evaluate(v.independent)).transpose()?;
    Ok(
        json!({"scope":v.scope,"source":v.source,"independent":v.independent,"rules":rules,"energy":energy,
        "basis":"Supplied validation observations. Rates are fractions. Wilson intervals require independent cases. No score is transferable to a new population."}),
    )
}
