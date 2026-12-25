//! Inference on independent run pairs. A request count is never a sample size.
use anyhow::{ensure, Result};
use serde::{Deserialize, Serialize};
use serde_json::{json, Value};
use statrs::distribution::{ContinuousCDF, StudentsT};

#[derive(Clone, Copy, Deserialize, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum Basis {
    Metered,
    Allocated,
    Modeled,
    Synthetic,
}

#[derive(Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
pub struct Evidence {
    pub basis: Basis,
    pub independent_pairs: bool,
    pub equivalent_work: bool,
    /// Run IDs or protocol record documenting assignment and independence.
    pub design: String,
}

impl Evidence {
    fn limitation(&self) -> Option<&'static str> {
        match self.basis {
            Basis::Modeled => Some("modeled_energy"),
            Basis::Synthetic => Some("synthetic_data"),
            _ if !self.independent_pairs => Some("dependent_pairs"),
            _ if !self.equivalent_work => Some("unequal_work"),
            _ => None,
        }
    }
}

/// Values are signed baseline minus candidate in the declared unit.
/// error is an optional absolute bound on the mean difference, in the same unit.
pub fn summarize(
    differences: &[f64],
    evidence: Option<&Evidence>,
    error: Option<f64>,
    blocked: Option<&str>,
) -> Result<Value> {
    ensure!(
        differences.iter().all(|x| x.is_finite()),
        "Nonfinite energy difference"
    );
    ensure!(
        error.is_none_or(|x| x.is_finite() && x >= 0.),
        "Invalid energy error bound"
    );
    if let Some(e) = evidence {
        ensure!(
            !e.design.trim().is_empty(),
            "Document the comparison design"
        );
    }
    let n = differences.len();
    let mut report = json!({
        "pairs": n, "evidence": evidence, "mean": null,
        "best_observed": null, "worst_observed": null,
        "mean_ci95": null, "ci_unavailable_reason": null,
        "method":"two-sided paired Student t, baseline minus candidate, sampling uncertainty only",
        "absolute_error_bound": error, "sensitivity_bounds": null,
        "result": "insufficient_evidence"
    });
    if n == 0 {
        report["ci_unavailable_reason"] = json!(blocked.unwrap_or("no_eligible_pairs"));
        return Ok(report);
    }
    // Scale before computing variance to avoid squaring large joule readings.
    let scale = differences
        .iter()
        .map(|x| x.abs())
        .fold(0., f64::max)
        .max(f64::MIN_POSITIVE);
    let avg = differences.iter().map(|x| x / scale).sum::<f64>() / n as f64;
    let mean = avg * scale;
    report["mean"] = json!(mean);
    if n >= 2 {
        report["best_observed"] = json!(differences.iter().copied().reduce(f64::max));
        report["worst_observed"] = json!(differences.iter().copied().reduce(f64::min));
    }
    let scatter = differences
        .iter()
        .map(|x| (x / scale - avg).powi(2))
        .sum::<f64>();
    let reason = blocked
        .or_else(|| match evidence {
            _ if n < 2 => Some("need_repeated_pairs"),
            None => Some("missing_study_design"),
            Some(e) => e.limitation(),
        })
        .or_else(|| {
            (scatter <= (n as f64) * f64::EPSILON.powi(2)).then_some("no_resolvable_variation")
        });
    if let Some(reason) = reason {
        report["ci_unavailable_reason"] = json!(reason);
        return Ok(report);
    }
    let df = (n - 1) as f64;
    let t = StudentsT::new(0., 1., df)
        .expect("positive degrees of freedom")
        .inverse_cdf(0.975);
    let half_width = (t * (scatter / df / n as f64).sqrt()) * scale;
    let (low, high) = (mean - half_width, mean + half_width);
    ensure!(
        low.is_finite() && high.is_finite() && low < high,
        "Unrepresentable energy interval"
    );
    report["mean_ci95"] = json!([low, high]);
    if let Some(err) = error {
        ensure!(
            (low - err).is_finite() && (high + err).is_finite(),
            "Energy uncertainty overflow"
        );
        report["sensitivity_bounds"] = json!([low - err, high + err]);
    }
    report["result"] = json!(match error {
        _ if low <= 0. && high >= 0. => "inconclusive",
        None => "systematic_error_unknown",
        Some(e) if low > e => "savings",
        Some(e) if high < -e => "regression",
        _ => "inconclusive",
    });
    Ok(report)
}
