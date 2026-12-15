//! Identify the files and detectors that a receipt actually represents.
use crate::{cache::sha256_hex, config::ScanFilter, registry, scanner::ScanOptions};
use anyhow::{ensure, Context, Result};
use serde::Deserialize;
use std::{collections::HashSet, path::Path};

#[derive(Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct Pack {
    pub version: String,
    pub rule_ids: Vec<String>,
    #[serde(default)]
    pub enforce: bool,
}

pub fn select(path: &Path, filter: &mut ScanFilter) -> Result<Pack> {
    let mut pack: Pack =
        serde_json::from_slice(&std::fs::read(path)?).context("Invalid organization rule pack")?;
    ensure!(
        !pack.version.trim().is_empty()
            && pack.version.len() <= 128
            && (1..=5000).contains(&pack.rule_ids.len()),
        "Invalid version or rule count"
    );
    ensure!(
        filter.include_rules.is_none(),
        "Do not combine --rule-pack with --rule or include_rules"
    );
    let mut ids = HashSet::new();
    for id in &mut pack.rule_ids {
        *id = id.trim().to_ascii_uppercase();
        ensure!(
            ids.insert(id.clone())
                && !registry::CATALOG_ONLY.contains(&id.as_str())
                && (registry::find_rules_by_id(id).iter().any(|r| r
                    .languages
                    .iter()
                    .any(|&l| filter.matches_language(l) && filter.matches_rule(r, l)))
                    || filter.custom_rules.iter().any(|r| r.spec.id == *id
                        && r.spec.severity >= filter.min_severity
                        && !filter.exclude_rules.contains(id))),
            "Unknown, duplicate, reference-only or disabled rule {id}"
        );
    }
    pack.rule_ids.sort();
    filter.include_rules = Some(ids);
    Ok(pack)
}

fn relative_root(path: &Path) -> Result<String> {
    let canonical = path.canonicalize()?;
    let dir = if canonical.is_dir() {
        canonical.as_path()
    } else {
        canonical.parent().context("Missing parent")?
    };
    let git = std::process::Command::new("git")
        .current_dir(dir)
        .args(["rev-parse", "--show-toplevel"])
        .output();
    if let Ok(git) = git {
        if git.status.success() {
            let root = Path::new(std::str::from_utf8(&git.stdout)?.trim_end()).canonicalize()?;
            let rel = canonical
                .strip_prefix(root)?
                .to_string_lossy()
                .replace('\\', "/");
            return Ok(rel);
        }
    }
    ensure!(
        !dir.ancestors().any(|p| p.join(".git").exists()),
        "Cannot establish Git scan scope"
    );
    Ok(if path.is_file() {
        "single-file".into()
    } else {
        String::new()
    })
}

pub fn identity(opts: &ScanOptions, pack: Option<&Pack>, redact: bool) -> Result<(String, String)> {
    let root = relative_root(&opts.root)?;
    let mut selection = opts.filter.clone();
    if pack.is_some() {
        selection.include_rules = None;
        // Only the explicit manifest is active, including any validated local definitions.
        selection.custom_rules.clear();
    }
    let label = if !root.is_empty() {
        if redact || root.len() > 180 || root.chars().any(char::is_control) {
            format!("component:{}", sha256_hex(root.as_bytes()))
        } else {
            format!("component:{root}")
        }
    } else if selection.signature() != ScanFilter::default().signature()
        || !opts.exclude_globs.is_empty()
        || !opts.respect_ignore
    {
        "filtered".into()
    } else {
        "repository".into()
    };
    let active: Vec<_> = registry::all_rules()
        .iter()
        .filter(|r| {
            r.languages.iter().any(|&lang| {
                opts.filter.matches_language(lang) && opts.filter.matches_rule(r, lang)
            })
        })
        .map(|r| (r.id, r.title))
        .collect();
    let bytes = serde_json::to_vec(&(
        env!("CARGO_PKG_VERSION"),
        active,
        redact,
        opts.filter.signature(),
        &opts.exclude_globs,
        opts.respect_ignore,
        &root,
        pack.map(|p| &p.version),
        opts.filter.policy.require_suppression_reason,
        opts.filter.policy.suppression_expiry_days,
    ))?;
    Ok((label, sha256_hex(&bytes)))
}
