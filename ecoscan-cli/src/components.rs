//! Assign each file to its nearest package ancestor. Edges use workspace paths,
//! avoiding ambiguous package names across different build systems.
use crate::model::{GateCheck, Issue, ProjectProfile, QualityGateResult, ScanReport};
use serde::{Deserialize, Serialize};
use std::{
    collections::{BTreeMap, BTreeSet},
    path::Path,
};

#[derive(Clone, Debug, Default, Serialize, Deserialize)]
#[serde(default, deny_unknown_fields)]
pub struct Component {
    pub owner: Option<String>,
    pub minimum_score: Option<f64>,
    pub depends_on: Vec<String>,
}
pub type Map = BTreeMap<String, Component>;

#[derive(Debug, Default, Clone, Serialize, Deserialize)]
pub struct Summary {
    pub path: String,
    pub owner: Option<String>,
    pub files: usize,
    pub lines: usize,
    pub findings: usize,
    pub score: f64,
    pub previous_score: Option<f64>,
}

pub fn resolve(profile: &ProjectProfile, mut map: Map) -> anyhow::Result<Map> {
    for pkg in &profile.workspace_packages {
        map.entry(pkg.path.clone()).or_default();
    }
    if map.is_empty() {
        return Ok(map);
    }
    map.entry(".".into()).or_default();
    for (name, c) in &map {
        anyhow::ensure!(
            name == "." || name.split('/').all(|p| !matches!(p, "" | "." | "..")),
            "Invalid component path {name}"
        );
        anyhow::ensure!(
            c.minimum_score.is_none_or(|v| (0.0..=100.0).contains(&v)),
            "Invalid component score for {name}"
        );
        for dep in &c.depends_on {
            anyhow::ensure!(map.contains_key(dep), "Unknown component dependency {dep}");
        }
    }
    Ok(map)
}

pub fn owner<'a>(map: &'a Map, path: &Path) -> &'a str {
    for dir in path.ancestors() {
        if let Some((key, _)) = map.get_key_value(&dir.to_string_lossy().replace('\\', "/")) {
            return key;
        }
    }
    "."
}

pub fn affected<'a>(map: &'a Map, paths: impl Iterator<Item = &'a Path>) -> BTreeSet<&'a str> {
    let mut selected: BTreeSet<_> = paths.map(|p| owner(map, p)).collect();
    if selected.contains(".") {
        return map.keys().map(String::as_str).collect();
    }
    loop {
        let before = selected.len();
        for (name, c) in map {
            if c.depends_on
                .iter()
                .any(|dep| selected.contains(dep.as_str()))
            {
                selected.insert(name);
            }
        }
        if before == selected.len() {
            return selected;
        }
    }
}

pub fn summarize(
    map: &Map,
    counts: BTreeMap<String, (usize, usize)>,
    issues: &[Issue],
    root: &Path,
    canonical: &Path,
) -> Vec<Summary> {
    let mut groups: BTreeMap<&str, Vec<Issue>> = BTreeMap::new();
    if counts.is_empty() {
        return vec![];
    }
    for issue in issues {
        let relative = issue
            .file
            .strip_prefix(root)
            .or_else(|_| issue.file.strip_prefix(canonical))
            .unwrap_or(&issue.file);
        groups
            .entry(owner(map, relative))
            .or_default()
            .push(issue.clone());
    }
    counts
        .into_iter()
        .map(|(path, (files, lines))| {
            let local = groups.remove(path.as_str()).unwrap_or_default();
            let score = ScanReport::compute_eco_score_with_lines(files, lines, &local).score;
            Summary {
                owner: map.get(&path).and_then(|c| c.owner.clone()),
                path,
                files,
                lines,
                score,
                findings: local.len(),
                previous_score: None,
            }
        })
        .collect()
}

pub fn gates(map: &Map, items: &[Summary], gate: &mut QualityGateResult) {
    for component in items {
        if let Some(min) = map.get(&component.path).and_then(|c| c.minimum_score) {
            let passed = component.score >= min;
            gate.configured = true;
            gate.passed &= passed;
            gate.checks.push(GateCheck {
                rule: format!("Minimum score for {}", component.path),
                threshold: format!(">= {min}"),
                actual: component.score.to_string(),
                passed,
            });
        }
    }
}

/// Expand declared edges with uniquely named local packages. Never resolve a
/// path supplied by a dependency or fetch packages. Ambiguity is left to config.
pub fn manifest_edges(root: &Path, profile: &ProjectProfile, map: &mut Map) {
    let mut names = BTreeMap::new();
    for pkg in &profile.workspace_packages {
        names
            .entry(pkg.name.as_str())
            .and_modify(|path| *path = None)
            .or_insert(Some(pkg.path.as_str()));
    }
    for pkg in &profile.workspace_packages {
        let dir = root.join(&pkg.path);
        let Some(entry) = map.get_mut(&pkg.path) else {
            continue;
        };
        let link = |name: &str| {
            if let Some(Some(path)) = names.get(name) {
                if *path != pkg.path && !entry.depends_on.iter().any(|dep| dep == path) {
                    entry.depends_on.push((*path).into());
                }
            }
        };
        for_each_dependency(&dir, link);
    }
}

fn for_each_dependency(dir: &Path, mut link: impl FnMut(&str)) {
    let read = |name: &str| {
        let p = dir.join(name);
        if p.is_symlink() {
            None
        } else {
            crate::project::read_small_manifest(&p)
        }
    };
    if let Some(manifest) =
        read("package.json").and_then(|s| serde_json::from_str::<serde_json::Value>(&s).ok())
    {
        for key in [
            "dependencies",
            "devDependencies",
            "peerDependencies",
            "optionalDependencies",
        ] {
            if let Some(deps) = manifest[key].as_object() {
                for name in deps.keys() {
                    link(name)
                }
            }
        }
    }
    if let Some(manifest) = read("Cargo.toml").and_then(|s| toml::from_str::<toml::Table>(&s).ok())
    {
        for key in ["dependencies", "dev-dependencies", "build-dependencies"] {
            if let Some(deps) = manifest.get(key).and_then(toml::Value::as_table) {
                for (name, spec) in deps {
                    link(
                        spec.get("package")
                            .and_then(toml::Value::as_str)
                            .unwrap_or(name),
                    );
                }
            }
        }
    }
}
