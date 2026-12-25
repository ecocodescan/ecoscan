//! Ecoscan sustainability scoring, SQALE Effort Debt Ratio, Quality Gate evaluation,
//! and EPA/CCF real-world equivalencies aligned 1:1 with `ecoscan-cli` and `dashboard`.

use crate::domain::models::{
    EcoGrade, GateConditionF64, GateConditionI64, IngestFindingInput, QualityGatePolicy,
    QualityGateStatus, RealWorldImpact, SeverityBreakdown, SeverityLevel,
};

pub const ELECTRICITY_RATE_USD_PER_KWH: f64 = 0.13;
pub const RESIDENTIAL_KWH_PER_HOME_YR: f64 = 1_095.0;
pub const EPA_G_CO2_PER_MILE: f64 = 404.0;
pub const MATURE_TREE_KG_CO2_YR: f64 = 21.8;

const ECO_SCORE_DENSITY_WEIGHT: f64 = 0.70;
const ECO_SCORE_DEBT_WEIGHT: f64 = 0.30;
const ECO_DENSITY_DECAY_K: f64 = 0.115;
const ECO_DEBT_DECAY_K: f64 = 4.0;
const SQALE_DEV_MINUTES_PER_LOC: f64 = 30.0;

/// Maps numeric 0..100 Eco-Score to letter grade `A`, `B`, `C`, or `D`.
pub fn compute_eco_grade(score: f64) -> EcoGrade {
    if score >= 95.0 {
        EcoGrade::APlus
    } else if score >= 85.0 {
        EcoGrade::A
    } else if score >= 75.0 {
        EcoGrade::B
    } else if score >= 60.0 {
        EcoGrade::C
    } else if score >= 40.0 {
        EcoGrade::D
    } else {
        EcoGrade::F
    }
}

/// Returns severity penalty weight consistent with `ecoscan-cli`.
pub const fn severity_weight(sev: SeverityLevel) -> f64 {
    match sev {
        SeverityLevel::Critical => 10.0,
        SeverityLevel::High => 5.0,
        SeverityLevel::Medium => 2.0,
        SeverityLevel::Low => 0.5,
    }
}

/// Computes normalized `(eco_score, sqale_edr_pct)` from scanned surface and findings.
pub fn compute_eco_score_and_edr(
    files_scanned: i32,
    lines_scanned: i32,
    findings: &[IngestFindingInput],
) -> (f64, f64) {
    let files = i32::max(files_scanned, 0) as f64;
    let effective_lines = if lines_scanned <= 0 {
        files * 50.0
    } else {
        lines_scanned as f64
    };

    if files <= 0.0 || findings.is_empty() {
        return (100.0, 0.0);
    }

    let surface_units = (0.6 * files + 0.4 * (effective_lines / 100.0)).max(1.0);
    let dev_baseline_minutes = (effective_lines * SQALE_DEV_MINUTES_PER_LOC)
        .max(files * 120.0)
        .max(300.0);

    let mut total_penalty = 0.0_f64;
    let mut total_rem_mins = 0_i64;
    for f in findings {
        total_penalty += severity_weight(f.severity);
        let mins = if f.remediation_minutes <= 0 {
            10
        } else {
            f.remediation_minutes
        };
        total_rem_mins = total_rem_mins.saturating_add(i64::from(mins));
    }

    let penalty_density = total_penalty / surface_units;
    let density_subscore =
        (100.0 * (-ECO_DENSITY_DECAY_K * penalty_density).exp()).clamp(0.0, 100.0);

    let debt_ratio = (total_rem_mins as f64) / dev_baseline_minutes;
    let edr_pct = ((debt_ratio * 100.0) * 10.0).round() / 10.0;
    let debt_subscore = (100.0 * (-ECO_DEBT_DECAY_K * debt_ratio).exp()).clamp(0.0, 100.0);

    let score = (ECO_SCORE_DENSITY_WEIGHT * density_subscore
        + ECO_SCORE_DEBT_WEIGHT * debt_subscore)
        .clamp(0.0, 100.0);
    (((score * 10.0).round()) / 10.0, edr_pct)
}

/// Evaluates the 4-condition enterprise Quality Gate matching `dashboard/src/utils/calculations.ts`.
pub fn evaluate_quality_gate(
    score: f64,
    sci_g_per_1k_req: f64,
    critical_issues: i64,
    sqale_edr_pct: f64,
) -> QualityGatePolicy {
    evaluate_thresholds(
        score,
        sci_g_per_1k_req,
        critical_issues,
        sqale_edr_pct,
        80.0,
        1.5,
        5.0,
    )
}
pub fn evaluate_thresholds(
    score: f64,
    sci_g_per_1k_req: f64,
    critical_issues: i64,
    sqale_edr_pct: f64,
    min_score: f64,
    max_sci: f64,
    max_edr: f64,
) -> QualityGatePolicy {
    let min_score_passed = score >= min_score;
    let max_sci_passed = sci_g_per_1k_req <= max_sci;
    let critical_passed = critical_issues == 0;
    let sqale_passed = sqale_edr_pct <= max_edr;

    let passed_conditions = [
        min_score_passed,
        max_sci_passed,
        critical_passed,
        sqale_passed,
    ]
    .into_iter()
    .filter(|&b| b)
    .count() as i64;

    QualityGatePolicy {
        passed: passed_conditions == 4,
        passed_conditions,
        total_conditions: 4,
        min_score: GateConditionF64 {
            actual: round1(score),
            threshold: min_score,
            passed: min_score_passed,
        },
        max_sci: GateConditionF64 {
            actual: round2(sci_g_per_1k_req),
            threshold: max_sci,
            passed: max_sci_passed,
        },
        critical_issues: GateConditionI64 {
            actual: critical_issues.max(0),
            threshold: 0,
            passed: critical_passed,
        },
        max_sqale_edr: GateConditionF64 {
            actual: round1(sqale_edr_pct),
            threshold: max_edr,
            passed: sqale_passed,
        },
    }
}

/// Derives `PASSED` or `FAILED` from a [`QualityGatePolicy`].
pub const fn derive_gate_status(policy: &QualityGatePolicy) -> QualityGateStatus {
    if policy.passed {
        QualityGateStatus::Passed
    } else {
        QualityGateStatus::Failed
    }
}

/// Calculates annual wasted electricity spend in USD.
pub fn calculate_waste_cost_usd(kwh: i64) -> i64 {
    ((kwh.max(0) as f64) * ELECTRICITY_RATE_USD_PER_KWH).round() as i64
}

/// Computes EPA / CCF real-world impact metrics matching `dashboard`.
pub fn calculate_real_world_impact(
    energy_saved_kwh: i64,
    co2_saved_kg_yr: Option<f64>,
    emissions_kg_yr: Option<f64>,
    cloud_region_note: &str,
) -> RealWorldImpact {
    let energy = energy_saved_kwh.max(0);
    let saved = co2_saved_kg_yr.map(|kg| kg.max(0.0));
    let emissions = emissions_kg_yr.unwrap_or_default().max(0.0);
    RealWorldImpact {
        has_emissions: emissions_kg_yr.is_some(),
        co2_saved_kg_yr: saved,
        homes_powered_yr: round1(energy as f64 / RESIDENTIAL_KWH_PER_HOME_YR),
        energy_saved_kwh: energy,
        passenger_miles_offset: (saved.unwrap_or_default() * 1000.0 / EPA_G_CO2_PER_MILE).round()
            as i64,
        mature_trees_needed: (emissions / MATURE_TREE_KG_CO2_YR).round() as i64,
        // Scan inputs currently contain no vCPU utilization measurements.
        vcpu_hours_saved: 0,
        cloud_region_note: cloud_region_note.to_string(),
    }
}

/// Counts findings by severity tier.
pub fn count_severities(findings: &[IngestFindingInput]) -> SeverityBreakdown {
    let mut bd = SeverityBreakdown::default();
    for f in findings {
        match f.severity {
            SeverityLevel::Critical => bd.critical += 1,
            SeverityLevel::High => bd.high += 1,
            SeverityLevel::Medium => bd.medium += 1,
            SeverityLevel::Low => bd.low += 1,
        }
    }
    bd.total = bd.critical + bd.high + bd.medium + bd.low;
    bd
}

/// Extracts uppercase 2-letter avatar initials from a user's full name.
pub fn extract_initials(name: &str) -> String {
    let parts: Vec<&str> = name.split_whitespace().filter(|p| !p.is_empty()).collect();
    match parts.as_slice() {
        [] => "ES".to_string(),
        [single] => single
            .chars()
            .take(2)
            .collect::<String>()
            .to_ascii_uppercase(),
        [first, .., last] => {
            let a = first.chars().next().unwrap_or('E');
            let b = last.chars().next().unwrap_or('S');
            format!("{a}{b}").to_ascii_uppercase()
        }
    }
}

#[inline]
pub fn round1(v: f64) -> f64 {
    if v.is_finite() {
        (v * 10.0).round() / 10.0
    } else {
        0.0
    }
}

#[inline]
pub fn round2(v: f64) -> f64 {
    if v.is_finite() {
        (v * 100.0).round() / 100.0
    } else {
        0.0
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn grade_boundaries_match_frontend_rubric() {
        assert_eq!(compute_eco_grade(95.0), EcoGrade::APlus);
        assert_eq!(compute_eco_grade(85.0), EcoGrade::A);
        assert_eq!(compute_eco_grade(84.9), EcoGrade::B);
        assert_eq!(compute_eco_grade(75.0), EcoGrade::B);
        assert_eq!(compute_eco_grade(65.0), EcoGrade::C);
        assert_eq!(compute_eco_grade(59.9), EcoGrade::D);
    }

    #[test]
    fn quality_gate_and_real_world_impact_calculations_match_contracts() {
        let passed = evaluate_quality_gate(92.2, 0.62, 0, 1.5);
        assert!(passed.passed);
        assert_eq!(passed.passed_conditions, 4);
        assert_eq!(derive_gate_status(&passed), QualityGateStatus::Passed);

        let failed = evaluate_quality_gate(79.0, 1.8, 1, 6.2);
        assert!(!failed.passed);
        assert_eq!(failed.passed_conditions, 0);
        assert_eq!(derive_gate_status(&failed), QualityGateStatus::Failed);

        let impact = calculate_real_world_impact(635, Some(40.4), Some(1317.0), "GCP PUE 1.09");
        assert_eq!(impact.homes_powered_yr, 0.6);
        assert_eq!(impact.energy_saved_kwh, 635);
        assert_eq!(impact.mature_trees_needed, 60);
        assert_eq!(impact.passenger_miles_offset, 100);
        let first = calculate_real_world_impact(0, None, Some(0.0), "");
        assert_eq!(first.co2_saved_kg_yr, None);
        assert_eq!(first.mature_trees_needed, 0);
        assert_eq!(first.passenger_miles_offset, 0);
        assert_eq!(extract_initials("Marcus Chen"), "MC");
        assert_eq!(extract_initials("Liam O'Connor"), "LO");
    }

    #[test]
    fn eco_score_and_edr_scale_with_findings_and_stay_bounded() {
        assert_eq!(compute_eco_score_and_edr(0, 0, &[]), (100.0, 0.0));
        assert_eq!(compute_eco_score_and_edr(10, 500, &[]), (100.0, 0.0));

        let findings = vec![
            IngestFindingInput {
                rule_id: "GSF-02".into(),
                rule_name: "Carbon-Blind Batch".into(),
                severity: SeverityLevel::Critical,
                file_path: "src/batch.rs".into(),
                line: 10,
                column: 2,
                suggested_fix: "Use KEDA".into(),
                remediation_minutes: 30,
                energy_impact_kwh: Some(24.0),
                fingerprint: None,
            },
            IngestFindingInput {
                rule_id: "CALLGRAPH-N1".into(),
                rule_name: "N+1 Query".into(),
                severity: SeverityLevel::High,
                file_path: "src/repo.rs".into(),
                line: 42,
                column: 5,
                suggested_fix: "Batch query".into(),
                remediation_minutes: 20,
                energy_impact_kwh: Some(14.0),
                fingerprint: None,
            },
        ];
        let (score, edr) = compute_eco_score_and_edr(12, 1200, &findings);
        assert!((0.0..100.0).contains(&score));
        assert!(edr >= 0.0);
        assert_eq!(calculate_waste_cost_usd(-50), 0);
        assert_eq!(calculate_waste_cost_usd(100), 13);
    }

    #[test]
    fn quality_gate_is_inclusive_but_does_not_round_before_comparing() {
        assert!(evaluate_quality_gate(80.0, 1.5, 0, 5.0).passed);
        for (score, sci, critical, debt) in [
            (79.999, 1.5, 0, 5.0),
            (80.0, 1.5001, 0, 5.0),
            (80.0, 1.5, 1, 5.0),
            (80.0, 1.5, 0, 5.001),
        ] {
            let policy = evaluate_quality_gate(score, sci, critical, debt);
            assert_eq!(policy.passed_conditions, 3);
            assert_eq!(derive_gate_status(&policy), QualityGateStatus::Failed);
        }
    }

    #[test]
    fn grade_labels_are_stable_across_every_threshold() {
        for (score, label) in [
            (0.0, "F"),
            (39.99, "F"),
            (40.0, "D"),
            (60.0, "C"),
            (75.0, "B"),
            (85.0, "A"),
            (95.0, "A+"),
            (100.0, "A+"),
        ] {
            let grade = compute_eco_grade(score);
            assert_eq!(grade.as_str(), label);
            assert_eq!(serde_json::to_value(grade).unwrap(), label);
        }
    }
}
