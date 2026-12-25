//! Read-only diagnostics, native rule checks and remediation planning.
use crate::{
    api_client,
    config::{ConfigFile, ScanFilter},
    engine::{analyze_source, native::CASES},
    model::Language,
    registry,
};
use anyhow::{ensure, Result};
use std::collections::BTreeSet;
use std::path::Path;

pub fn verify() -> Result<()> {
    crate::ranges::verify()?;
    let mut ids = BTreeSet::new();
    for r in registry::all_rules() {
        ensure!(
            !r.languages.is_empty()
                && !r.title.trim().is_empty()
                && !r.recommendation.trim().is_empty(),
            "Incomplete metadata {}",
            r.id
        );
        for &l in r.languages {
            ensure!(ids.insert((r.id, l, r.status)), "Duplicate {}", r.id);
        }
    }
    let mut failures = vec![];
    for case in CASES {
        for &lang in case.meta.languages {
            let id = case.meta.id;
            let filter = ScanFilter {
                include_rules: Some([id.to_owned()].into()),
                ..Default::default()
            };
            let fires = |source: &str| {
                analyze_source(Path::new("example"), lang, source, &filter)
                    .iter()
                    .any(|i| i.rule_id == id)
            };
            if !fires(case.positive) {
                failures.push(format!("{id} missed violation"))
            }
            if fires(case.negative) {
                failures.push(format!("{id} flagged counterexample"))
            }
        }
    }
    ensure!(failures.is_empty(), "{}", failures.join("\n"));
    Ok(())
}
pub fn coverage() -> serde_json::Value {
    let ids: BTreeSet<_> = registry::all_rules().iter().map(|r| r.id).collect();
    let covered: BTreeSet<_> = CASES.iter().map(|r| r.meta.id).collect();
    serde_json::json!({"entries":registry::all_rules().len(),"distinct":ids.len(),"paired_examples":covered.len(),"without_paired_examples":ids.difference(&covered).collect::<Vec<_>>(),"catalog_only":registry::CATALOG_ONLY})
}
pub fn doctor(path: &Path, online: bool) -> Result<()> {
    ensure!(path.exists(), "Target not found");
    let cfg = ConfigFile::load_checked(path)?;
    let filter = cfg.to_scan_filter()?;
    crate::components::resolve(
        &crate::project::detect_project_profile(path),
        cfg.components.clone(),
    )?;
    let ca = api_client::resolve_api_ca_cert(None);
    let client = api_client::secure_client(ca.as_deref())?;
    let url = api_client::resolve_api_url(None);
    let git = std::process::Command::new("git")
        .arg("--version")
        .output()
        .is_ok_and(|o| o.status.success());
    let db = cfg
        .history_db
        .as_ref()
        .map(std::path::PathBuf::from)
        .unwrap_or_else(crate::storage::default_db_path);
    let storage = db
        .ancestors()
        .find_map(|p| p.metadata().ok())
        .is_some_and(|m| !m.permissions().readonly());
    let count: usize = Language::ALL
        .iter()
        .filter(|l| filter.matches_language(**l))
        .map(|l| registry::active_rules_for(*l, &filter).len())
        .sum();
    verify()?;
    if online {
        let base = url
            .as_deref()
            .ok_or_else(|| anyhow::anyhow!("Set ECOSCAN_API_URL for --online"))?;
        ensure!(base.starts_with("https://"), "HTTPS required");
        let response = client
            .get(format!("{base}/health"))
            .send()
            .map_err(|_| anyhow::anyhow!("API health check failed"))?;
        ensure!(
            response.status().is_success(),
            "Health returned {}",
            response.status()
        );
    }
    println!(
        "{}",
        serde_json::json!({"git":git,"storage_permissions_writable":storage,"rule_language_pairs":count,"registry_verified":true,"tls":"TLS 1.3 X25519MLKEM768","custom_ca":ca.is_some(),"api_configured":url.is_some(),"api_checked":online,"credential_configured":api_client::resolve_api_token(None).is_some(),"team_configured":cfg.organization.team.is_some(),"organization_configured":cfg.organization.org.is_some()})
    );
    Ok(())
}

pub fn plan(report: &crate::model::ScanReport) -> serde_json::Value {
    plan_with_evidence(report, None)
}

pub fn plan_with_evidence(
    report: &crate::model::ScanReport,
    validation: Option<&serde_json::Value>,
) -> serde_json::Value {
    use std::cmp::Reverse;
    use std::collections::BTreeMap;
    let mut by_rule = BTreeMap::new();
    for issue in &report.issues {
        let entry = by_rule
            .entry((&issue.rule_id, issue.language))
            .or_insert((issue, 0usize, 0u64));
        entry.1 += 1;
        entry.2 += u64::from(issue.remediation_minutes);
    }
    let mut plans: Vec<_> = by_rule.into_values().collect();
    plans.sort_by_key(|(i, count, mins)| (Reverse(i.severity), *mins, Reverse(*count)));
    let items:Vec<_>=plans.iter().map(|(i,count,mins)|{
        let precision=validation.and_then(|v|v["rules"].as_array())
            .and_then(|rows|rows.iter().find(|r|r["rule"]==i.rule_id && r["language"]==i.language.slug()))
            .map(|r|&r["precision"]);
        let hint=CASES.iter().find(|c|c.meta.id==i.rule_id && c.meta.languages.contains(&i.language)).map(|c|c.confidence);
        serde_json::json!({"rule":i.rule_id,"language":i.language,"title":i.title,"severity":i.severity,
            "review_hint":hint,"detection_precision":precision,"findings":count,"estimated_minutes":mins,"action":i.recommendation})
    }).collect();
    serde_json::json!({"files":report.files_scanned,"coverage":report.coverage,"items":items,
        "validation":validation.map(|v|serde_json::json!({"scope":v["scope"],"source":v["source"],"independent":v["independent"]})),
        "evidence":"Static review hints are manual. Detection precision requires reviewed labels. Energy savings require paired measurements."})
}
