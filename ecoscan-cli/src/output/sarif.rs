use crate::model::ScanReport;
use crate::registry;
use anyhow::Result;
use serde_json::json;

pub fn print_sarif_report(report: &ScanReport) -> Result<()> {
    let rules: Vec<serde_json::Value> = registry::all_rules()
        .iter()
        .map(|r| {
            json!({
                "id": r.id,
                "name": r.title,
                "shortDescription": { "text": r.title },
                "fullDescription": { "text": format!("{} Recommended fix: {}", r.impact, r.recommendation) },
                "helpUri": r.source_ref,
                "defaultConfiguration": { "level": r.severity.sarif_level() },
                "properties": {
                    "creedengoId": r.creedengo_id,
                    "source": r.source.short_label(),
                    "category": r.category.label(),
                    "status": r.status.label(),
                    "remediationCost": r.remediation_cost,
                    "tags": r.tags,
                }
            })
        })
        .collect();

    let results: Vec<serde_json::Value> = report
        .issues
        .iter()
        .map(|issue| {
            json!({
                "ruleId": issue.rule_id,
                "level": issue.severity.sarif_level(),
                "message": {
                    "text": format!(
                        "{} (Impact: {} | Fix: {})",
                        issue.message, issue.impact, issue.recommendation
                    )
                },
                "locations": [{
                    "physicalLocation": {
                        "artifactLocation": { "uri": issue.file.to_string_lossy() },
                        "region": {
                            "startLine": issue.line,
                            "startColumn": issue.column,
                            "endColumn": issue.end_column
                        }
                    }
                }],
                "properties": {
                    "source": issue.source.short_label(),
                    "category": issue.category.label(),
                    "status": issue.status.label(),
                    "language": issue.language.slug(),
                    "remediationCost": issue.remediation_cost,
                    "prNumber": issue.pr_number,
                }
            })
        })
        .collect();

    let sarif = json!({
        "$schema": "https://json.schemastore.org/sarif-2.1.0.json",
        "version": "2.1.0",
        "runs": [{
            "tool": {
                "driver": {
                    "name": "Ecoscan",
                    "version": env!("CARGO_PKG_VERSION"),
                    "informationUri": "https://github.com/green-code-initiative/creedengo-rules-specifications",
                    "rules": rules
                }
            },
            "results": results
        }]
    });

    println!("{}", serde_json::to_string_pretty(&sarif)?);
    Ok(())
}
