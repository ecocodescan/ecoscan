//! GitHub / GitLab Pull Request Markdown reporter for CI/CD bots (`-f markdown`).

use crate::telemetry::EnrichedScanEnvelope;

/// Renders a collapsible, emoji-clean Markdown PR comment with Quality Gate, severity breakdown,
/// project topology, findings summary, and Carbon/SCI estimates.
pub fn render_pr_markdown(env: &EnrichedScanEnvelope) -> String {
    let report = &env.report;
    let mut crit = 0usize;
    let mut high = 0usize;
    let mut med = 0usize;
    let mut low = 0usize;
    for i in &report.issues {
        match i.severity {
            crate::model::Severity::Critical => crit += 1,
            crate::model::Severity::Major => high += 1,
            crate::model::Severity::Minor => med += 1,
            crate::model::Severity::Info => low += 1,
        }
    }

    let gate_badge = if !env.quality_gate.configured {
        "NOT CONFIGURED"
    } else if env.quality_gate.passed {
        "PASSED"
    } else {
        "FAILED"
    };

    let mut out = String::new();
    out.push_str(&format!(
        "## Ecoscan Sustainability Report (`ecoCode v{}`)\n\n",
        report.version
    ));
    out.push_str(&format!(
        "| Metric | Value |\n|---|---|\n| **Quality Gate** | **{gate_badge}** |\n| **Eco-Health Score** | **{:.1}/100 (Grade {})** |\n| **Project Profile** | {} |\n| **Files / Lines Scanned** | {} files / {} lines ({} ms) |\n| **Severity Breakdown** | CRITICAL: `{crit}` · HIGH (Major): `{high}` · MEDIUM (Minor): `{med}` · LOW (Info): `{low}` |\n| **Est. Remediation Effort** | {} min |\n",
        report.eco_score,
        report.eco_grade,
        env.project.project_type,
        report.files_scanned,
        report.lines_scanned,
        report.duration_ms,
        report.total_remediation_minutes
    ));

    if let Some(ref org) = env.organization.org {
        let team = env.organization.team.as_deref().unwrap_or("-");
        out.push_str(&format!(
            "| **Organization / Team** | `{org}` / `{team}` |\n"
        ));
    }

    if let Some(ref hist) = env.history {
        if let Some(ref d) = hist.delta {
            let sign = if d.score_delta >= 0.0 { "+" } else { "" };
            out.push_str(&format!(
                "| **Delta vs Prior Scan (#{})** | Score `{sign}{:.1}` · `+{} new` · `-{} resolved` |\n",
                d.previous_scan_id, d.score_delta, d.new_findings, d.resolved_findings
            ));
        }
    }

    if let Some(ref c) = env.carbon {
        out.push_str(&format!(
            "| **Est. Energy & CO2 (`{}`)** | `{:.1} kWh/yr` · `{:.2} kgCO2eq/yr` · SCI `{:.2} g/1k req` (hypothetical savings: `-{:.2} kgCO2eq/yr`) |\n",
            c.profile.profile_name,
            c.baseline_total_kwh_year,
            c.baseline_total_co2_kg_year,
            c.baseline_sci_g_per_1k_req,
            c.co2_saved_kg_year
        ));
        if let Some([low, high]) = c.cpu_load_range_kwh_year {
            out.push_str(&format!(
                "| **CPU 0–100%, other inputs fixed** | {low:.1}–{high:.1} kWh/yr |\n"
            ));
        }
        if let Some(ref arm) = c.arm_comparison {
            out.push_str(&format!(
                "| **ARM64 Graviton Advice** | `{}` -> `{}` (`-{:.2} kgCO2eq/yr`, `-{:.1}%`) |\n",
                arm.current_instance,
                arm.recommended_instance,
                arm.co2_saved_kg_year,
                arm.reduction_pct
            ));
        }
    }

    if env.quality_gate.configured && !env.quality_gate.checks.is_empty() {
        out.push_str("\n### Quality Gate Checks\n\n| Check | Threshold | Actual | Status |\n|---|---|---|---|\n");
        for chk in &env.quality_gate.checks {
            let st = if chk.passed { "PASS" } else { "FAIL" };
            out.push_str(&format!(
                "| {} | `{}` | `{}` | **{}** |\n",
                chk.rule, chk.threshold, chk.actual, st
            ));
        }
    }

    if !report.issues.is_empty() {
        out.push_str("\n<details>\n<summary>Top Findings (showing up to 25 of ");
        out.push_str(&report.issues.len().to_string());
        out.push_str(")</summary>\n\n| Severity | Rule ID | Issue Type | File | Row:Col | Suggested Fix |\n|---|---|---|---|---|---|\n");
        for issue in report.issues.iter().take(25) {
            out.push_str(&format!(
                "| `{}` | `{}` | {} | `{}` | `{}:{}` | {} |\n",
                issue.severity.enterprise_label(),
                issue.rule_id,
                issue.category.label(),
                issue.file.display(),
                issue.line,
                issue.column,
                issue.recommendation.replace('|', "\\|")
            ));
        }
        out.push_str("\n</details>\n");
    }

    out
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::model::{OrgMetadata, ProjectProfile, QualityGateResult, ScanReport};
    use std::path::PathBuf;

    #[test]
    fn renders_pr_markdown_with_quality_gate_and_severity() {
        let env = EnrichedScanEnvelope {
            measurement: None,
            report: ScanReport {
                coverage: Default::default(),
                version: "0.0.1".to_string(),
                root: PathBuf::from("."),
                files_scanned: 4,
                lines_scanned: 100,
                duration_ms: 3,
                eco_score: 96.0,
                eco_grade: "A+".to_string(),
                total_remediation_minutes: 0,
                issues: Vec::new(),
            },
            organization: OrgMetadata {
                org: Some("acme".to_string()),
                team: Some("core".to_string()),
                service: None,
                environment: None,
            },
            project: ProjectProfile {
                project_type: "Single Repo (Rust via Cargo)".to_string(),
                ..Default::default()
            },
            quality_gate: QualityGateResult {
                configured: true,
                passed: true,
                checks: vec![],
            },
            carbon: None,
            history: None,
        };
        let md = render_pr_markdown(&env);
        assert!(md.contains("Ecoscan Sustainability Report"));
        assert!(md.contains("PASSED"));
        assert!(md.contains("acme"));
    }
}
