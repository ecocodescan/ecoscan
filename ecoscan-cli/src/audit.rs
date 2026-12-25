//! Dependency SBOM, duplicate version detector, and SWDM v4 JS bundle carbon auditor (`ecoscan audit`).

use crate::carbon::SWDM4_TOTAL_KWH_PER_GB;
use anyhow::Result;
use serde::{Deserialize, Serialize};
use serde_json::Value;
use std::collections::{BTreeMap, BTreeSet};
use std::fs;
use std::path::Path;
use walkdir_like::collect_manifest_paths;

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct HeavyDependencyFinding {
    pub package: String,
    pub ecosystem: String,
    pub manifest: String,
    pub estimated_bundle_kb: f64,
    pub greener_alternative: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct DuplicatePackageFinding {
    pub package: String,
    pub ecosystem: String,
    pub versions: Vec<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct DependencyAuditReport {
    pub root: String,
    pub manifests_inspected: Vec<String>,
    pub total_direct_deps: usize,
    pub total_lockfile_packages: usize,
    pub duplicate_packages: Vec<DuplicatePackageFinding>,
    pub heavy_dependencies: Vec<HeavyDependencyFinding>,
    pub estimated_js_bundle_kb: f64,
    /// SWDM v4 operational+embodied gCO2eq per 1,000 cold page loads at given grid intensity.
    pub estimated_g_co2_per_1k_loads: Option<f64>,
    pub grid_carbon_intensity_g_kwh: Option<f64>,
}

mod walkdir_like {
    use ignore::WalkBuilder;
    use std::path::{Path, PathBuf};

    pub fn collect_manifest_paths(root: &Path) -> Vec<PathBuf> {
        let mut out = Vec::new();
        for entry in WalkBuilder::new(root)
            .standard_filters(true)
            .filter_entry(|e| {
                let name = e.file_name().to_string_lossy();
                name != "node_modules" && name != "target" && name != ".git"
            })
            .build()
            .flatten()
        {
            if !entry.file_type().is_some_and(|ft| ft.is_file()) {
                continue;
            }
            let Some(name) = entry.path().file_name().and_then(|n| n.to_str()) else {
                continue;
            };
            if matches!(
                name,
                "package.json"
                    | "package-lock.json"
                    | "pnpm-lock.yaml"
                    | "yarn.lock"
                    | "Cargo.toml"
                    | "Cargo.lock"
                    | "requirements.txt"
                    | "poetry.lock"
                    | "uv.lock"
                    | "go.mod"
                    | "go.sum"
                    | "pubspec.yaml"
                    | "pubspec.lock"
            ) {
                out.push(entry.path().to_path_buf());
            }
        }
        out.sort();
        out
    }
}

fn known_heavy_js_package(name: &str) -> Option<(f64, &'static str)> {
    match name {
        "moment" | "moment-timezone" => Some((
            290.0,
            "Use `Intl.DateTimeFormat`, `Temporal`, or `date-fns` (`<15 kB` tree-shaken).",
        )),
        "lodash" => Some((
            72.0,
            "Use native ES array/object helpers or per-function `lodash-es`.",
        )),
        "jquery" => Some((88.0, "Replace with native DOM APIs (`querySelector`, `fetch`).")),
        "aws-sdk" => Some((
            320.0,
            "Migrate to modular `@aws-sdk/client-*` v3 packages to avoid bundling all AWS services.",
        )),
        "core-js" => Some((
            110.0,
            "Tighten Browserslist targets so modern browsers do not ship legacy ES5 polyfills.",
        )),
        "chart.js" | "recharts" => Some((180.0, "Use lightweight inline SVG charts or uPlot.")),
        "@mui/icons-material" | "lucide-react" => {
            Some((65.0, "Import only used icon subpaths or inline SVG sprites."))
        }
        "rxjs" => Some((52.0, "Prefer native AbortController, async iterators, or single operators.")),
        "axios" => Some((32.0, "Use native built-in `fetch` + `AbortSignal.timeout()` (`0 kB`).")),
        "underscore" => Some((18.0, "Replace with native ES6 Array/Object methods.")),
        "ramda" => Some((45.0, "Import individual pure utility helpers rather than full Ramda.")),
        "numeral" => Some((17.0, "Replace with native zero-bundle `Intl.NumberFormat`.")),
        _ => None,
    }
}

fn read_text_file(path: &Path) -> Option<String> {
    fs::read_to_string(path).ok()
}

pub fn audit_project_dependencies(
    root: &Path,
    carbon_intensity_g_kwh: impl Into<Option<f64>>,
) -> Result<DependencyAuditReport> {
    if !root.exists() {
        anyhow::bail!("Audit target does not exist: {}", root.display());
    }
    let manifests = collect_manifest_paths(root);
    let mut manifests_inspected = Vec::new();
    let mut total_direct_deps = 0usize;
    let mut total_lockfile_packages = 0usize;
    let mut heavy_dependencies = Vec::new();
    let mut npm_versions: BTreeMap<String, BTreeSet<String>> = BTreeMap::new();
    let mut cargo_versions: BTreeMap<String, BTreeSet<String>> = BTreeMap::new();
    let mut python_versions: BTreeMap<String, BTreeSet<String>> = BTreeMap::new();
    let mut pub_versions: BTreeMap<String, BTreeSet<String>> = BTreeMap::new();
    let mut go_versions: BTreeMap<String, BTreeSet<String>> = BTreeMap::new();
    let mut estimated_js_bundle_kb = 0.0_f64;

    for path in manifests {
        let rel = path
            .strip_prefix(root)
            .unwrap_or(&path)
            .to_string_lossy()
            .replace('\\', "/");
        let Some(name) = path.file_name().and_then(|n| n.to_str()) else {
            continue;
        };
        let Some(raw) = read_text_file(&path) else {
            continue;
        };
        manifests_inspected.push(rel.clone());

        match name {
            "package.json" => {
                if let Ok(json) = serde_json::from_str::<Value>(&raw) {
                    if let Some(deps) = json.get("dependencies").and_then(|v| v.as_object()) {
                        total_direct_deps += deps.len();
                        estimated_js_bundle_kb += (deps.len() as f64) * 18.0;
                        for pkg in deps.keys() {
                            if let Some((kb, advice)) = known_heavy_js_package(pkg) {
                                estimated_js_bundle_kb += kb;
                                heavy_dependencies.push(HeavyDependencyFinding {
                                    package: pkg.clone(),
                                    ecosystem: "npm".to_string(),
                                    manifest: rel.clone(),
                                    estimated_bundle_kb: kb,
                                    greener_alternative: advice.to_string(),
                                });
                            }
                        }
                    }
                    if let Some(dev_deps) = json.get("devDependencies").and_then(|v| v.as_object())
                    {
                        total_direct_deps += dev_deps.len();
                    }
                }
            }
            "package-lock.json" => {
                if let Ok(json) = serde_json::from_str::<Value>(&raw) {
                    if let Some(packages) = json.get("packages").and_then(|v| v.as_object()) {
                        total_lockfile_packages += packages.len();
                        for (pkg_path, entry) in packages {
                            if pkg_path.is_empty() {
                                continue;
                            }
                            let clean_name = pkg_path
                                .rsplit("node_modules/")
                                .next()
                                .unwrap_or(pkg_path)
                                .to_string();
                            if let Some(ver) = entry.get("version").and_then(|v| v.as_str()) {
                                npm_versions
                                    .entry(clean_name)
                                    .or_default()
                                    .insert(ver.to_string());
                            }
                        }
                    }
                    if let Some(deps) = json.get("dependencies").and_then(|v| v.as_object()) {
                        total_lockfile_packages += collect_npm_v1_deps(deps, &mut npm_versions);
                    }
                }
            }
            "pnpm-lock.yaml" => {
                for line in raw.lines() {
                    let trimmed = line.trim();
                    if let Some(key) = trimmed.strip_prefix('/').and_then(|s| s.strip_suffix(':')) {
                        if let Some((pkg, ver)) = split_pkg_at_version(key) {
                            total_lockfile_packages += 1;
                            npm_versions.entry(pkg).or_default().insert(ver);
                        }
                    } else if trimmed.starts_with('\'') && trimmed.ends_with("':") {
                        let inner = trimmed.trim_start_matches('\'').trim_end_matches("':");
                        if let Some((pkg, ver)) = split_pkg_at_version(inner) {
                            total_lockfile_packages += 1;
                            npm_versions.entry(pkg).or_default().insert(ver);
                        }
                    }
                }
            }
            "yarn.lock" => {
                total_lockfile_packages += parse_yarn_lock(&raw, &mut npm_versions);
            }
            "poetry.lock" | "uv.lock" => {
                let mut cur_name: Option<String> = None;
                for line in raw.lines() {
                    let t = line.trim();
                    if let Some(n) = t.strip_prefix("name = ") {
                        cur_name = Some(n.trim_matches('"').to_ascii_lowercase());
                        total_lockfile_packages += 1;
                    } else if let Some(v) = t.strip_prefix("version = ") {
                        if let Some(pkg) = cur_name.take() {
                            python_versions
                                .entry(pkg)
                                .or_default()
                                .insert(v.trim_matches('"').to_string());
                        }
                    }
                }
            }
            "go.mod" => {
                for line in raw.lines() {
                    let t = line.trim();
                    if !t.is_empty()
                        && !t.starts_with("//")
                        && !t.starts_with("module ")
                        && !t.starts_with("go ")
                        && !t.starts_with("require")
                        && !t.starts_with(')')
                        && t.contains('/')
                    {
                        total_direct_deps += 1;
                    }
                }
            }
            "go.sum" => {
                for line in raw.lines() {
                    let mut parts = line.split_whitespace();
                    if let (Some(mod_path), Some(ver)) = (parts.next(), parts.next()) {
                        let clean_ver = ver.trim_end_matches("/go.mod").to_string();
                        go_versions
                            .entry(mod_path.to_string())
                            .or_default()
                            .insert(clean_ver);
                    }
                }
            }
            "pubspec.yaml" => {
                let mut in_deps = false;
                for line in raw.lines() {
                    let t = line.trim();
                    if t == "dependencies:" || t == "dev_dependencies:" {
                        in_deps = true;
                        continue;
                    }
                    if !line.starts_with(' ') && t.ends_with(':') {
                        in_deps = false;
                    }
                    if in_deps && !t.is_empty() && !t.starts_with('#') && t.contains(':') {
                        total_direct_deps += 1;
                    }
                }
            }
            "pubspec.lock" => {
                let mut cur_pkg: Option<String> = None;
                for line in raw.lines() {
                    if line.starts_with("  ")
                        && !line.starts_with("    ")
                        && line.trim_end().ends_with(':')
                    {
                        cur_pkg = Some(line.trim().trim_end_matches(':').to_string());
                        total_lockfile_packages += 1;
                    } else if let Some(v) = line.trim().strip_prefix("version: ") {
                        if let Some(pkg) = cur_pkg.take() {
                            pub_versions
                                .entry(pkg)
                                .or_default()
                                .insert(v.trim().trim_matches('"').to_string());
                        }
                    }
                }
            }
            "Cargo.toml" => {
                if let Ok(val) = toml::from_str::<toml::Value>(&raw) {
                    if let Some(deps) = val.get("dependencies").and_then(|v| v.as_table()) {
                        total_direct_deps += deps.len();
                    }
                }
            }
            "Cargo.lock" => {
                let mut cur_name: Option<String> = None;
                for line in raw.lines() {
                    let t = line.trim();
                    if let Some(n) = t.strip_prefix("name = ") {
                        cur_name = Some(n.trim_matches('"').to_string());
                        total_lockfile_packages += 1;
                    } else if let Some(v) = t.strip_prefix("version = ") {
                        if let Some(pkg) = cur_name.take() {
                            cargo_versions
                                .entry(pkg)
                                .or_default()
                                .insert(v.trim_matches('"').to_string());
                        }
                    }
                }
            }
            "requirements.txt" => {
                for line in raw.lines() {
                    let t = line.trim();
                    if t.is_empty() || t.starts_with('#') {
                        continue;
                    }
                    total_direct_deps += 1;
                    let pkg = t
                        .split(['=', '>', '<', '~', '[', ';'])
                        .next()
                        .unwrap_or(t)
                        .trim()
                        .to_ascii_lowercase();
                    if pkg == "pandas" && raw.to_ascii_lowercase().contains("openpyxl") {
                        heavy_dependencies.push(HeavyDependencyFinding {
                            package: "pandas + openpyxl".to_string(),
                            ecosystem: "pip".to_string(),
                            manifest: rel.clone(),
                            estimated_bundle_kb: 0.0,
                            greener_alternative:
                                "Consider Polars/DuckDB + Parquet instead of pandas + row-by-row Excel."
                                    .to_string(),
                        });
                    } else if pkg == "tensorflow" {
                        heavy_dependencies.push(HeavyDependencyFinding {
                            package: "tensorflow".to_string(),
                            ecosystem: "pip".to_string(),
                            manifest: rel.clone(),
                            estimated_bundle_kb: 0.0,
                            greener_alternative:
                                "For inference workloads, consider onnxruntime or TFLite/quantized weights."
                                    .to_string(),
                        });
                    }
                }
            }
            _ => {}
        }
    }

    let mut duplicate_packages = Vec::new();
    for (ecosystem, map) in [
        ("npm", npm_versions),
        ("cargo", cargo_versions),
        ("python", python_versions),
        ("pub", pub_versions),
        ("go", go_versions),
    ] {
        for (pkg, vers) in map {
            if vers.len() > 1 {
                duplicate_packages.push(DuplicatePackageFinding {
                    package: pkg,
                    ecosystem: ecosystem.to_string(),
                    versions: vers.into_iter().collect(),
                });
            }
        }
    }

    // SWDM v4 transfer energy: (bundle KB -> GB) * 1000 loads * 0.300 kWh/GB * grid_intensity g/kWh
    let gb_per_1k_loads = (estimated_js_bundle_kb / (1024.0 * 1024.0)) * 1000.0;
    let carbon_intensity_g_kwh = carbon_intensity_g_kwh.into();
    anyhow::ensure!(
        carbon_intensity_g_kwh.is_none_or(|v| v.is_finite() && v >= 0.),
        "Invalid grid intensity"
    );
    let g_co2_per_1k = carbon_intensity_g_kwh
        .map(|i| (gb_per_1k_loads * SWDM4_TOTAL_KWH_PER_GB * i * 100.).round() / 100.);

    Ok(DependencyAuditReport {
        root: root.display().to_string(),
        manifests_inspected,
        total_direct_deps,
        total_lockfile_packages,
        duplicate_packages,
        heavy_dependencies,
        estimated_js_bundle_kb: (estimated_js_bundle_kb * 10.0).round() / 10.0,
        estimated_g_co2_per_1k_loads: g_co2_per_1k,
        grid_carbon_intensity_g_kwh: carbon_intensity_g_kwh,
    })
}

fn parse_yarn_lock(raw: &str, npm_versions: &mut BTreeMap<String, BTreeSet<String>>) -> usize {
    let mut packages_counted = 0usize;
    let mut current_pkgs: Vec<String> = Vec::new();
    for line in raw.lines() {
        if !line.starts_with(' ') && line.trim_end().ends_with(':') {
            current_pkgs.clear();
            let header = line.trim_end().trim_end_matches(':');
            current_pkgs.extend(
                header
                    .split(',')
                    .filter_map(|spec| split_pkg_at_version(spec.trim().trim_matches('"')))
                    .map(|(pkg, _)| pkg),
            );
        } else if let Some(ver) = line.trim().strip_prefix("version ") {
            let clean_ver = ver.trim().trim_matches('"').to_string();
            if !clean_ver.is_empty() && !current_pkgs.is_empty() {
                packages_counted += 1;
                for p in current_pkgs.drain(..) {
                    npm_versions.entry(p).or_default().insert(clean_ver.clone());
                }
            }
        }
    }
    packages_counted
}

fn collect_npm_v1_deps(
    deps: &serde_json::Map<String, Value>,
    versions: &mut BTreeMap<String, BTreeSet<String>>,
) -> usize {
    let mut count = 0usize;
    for (name, obj) in deps {
        count += 1;
        if let Some(ver) = obj.get("version").and_then(|v| v.as_str()) {
            versions
                .entry(name.clone())
                .or_default()
                .insert(ver.to_string());
        }
        if let Some(nested) = obj.get("dependencies").and_then(|v| v.as_object()) {
            count += collect_npm_v1_deps(nested, versions);
        }
    }
    count
}

fn split_pkg_at_version(spec: &str) -> Option<(String, String)> {
    let trimmed = spec.trim();
    if trimmed.is_empty() {
        return None;
    }
    if let Some(rest) = trimmed.strip_prefix('@') {
        let (scope_name, ver) = rest.rsplit_once('@')?;
        Some((format!("@{scope_name}"), ver.to_string()))
    } else {
        let (name, ver) = trimmed.rsplit_once('@')?;
        Some((name.to_string(), ver.to_string()))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use tempfile::TempDir;

    #[test]
    fn detects_heavy_npm_packages_and_lockfile_duplicates() {
        let tmp = TempDir::new().unwrap();
        std::fs::write(
            tmp.path().join("package.json"),
            r#"{"name":"web","dependencies":{"moment":"2.29.4","lodash":"4.17.21","axios":"1.6.0"}}"#,
        )
        .unwrap();
        std::fs::write(
            tmp.path().join("package-lock.json"),
            r#"{
              "packages": {
                "": {"name":"web"},
                "node_modules/chalk": {"version":"4.1.2"},
                "node_modules/sub/node_modules/chalk": {"version":"5.3.0"}
              }
            }"#,
        )
        .unwrap();

        let rep = audit_project_dependencies(tmp.path(), 494.0).unwrap();
        assert_eq!(rep.total_direct_deps, 3);
        assert_eq!(rep.heavy_dependencies.len(), 3);
        assert_eq!(rep.duplicate_packages.len(), 1);
        assert_eq!(rep.duplicate_packages[0].package, "chalk");
        assert!(rep.estimated_js_bundle_kb > 400.0);
        assert!(rep.estimated_g_co2_per_1k_loads.unwrap() > 0.0);
    }

    #[test]
    fn audits_pnpm_poetry_and_pubspec_lockfiles() {
        let tmp = TempDir::new().unwrap();
        std::fs::write(
            tmp.path().join("pnpm-lock.yaml"),
            "packages:\n  /left-pad@1.2.0:\n  /left-pad@1.3.0:\n",
        )
        .unwrap();
        std::fs::write(
            tmp.path().join("uv.lock"),
            "[[package]]\nname = \"urllib3\"\nversion = \"1.26.0\"\n[[package]]\nname = \"urllib3\"\nversion = \"2.2.0\"\n",
        )
        .unwrap();
        std::fs::write(
            tmp.path().join("pubspec.lock"),
            "packages:\n  http:\n    version: \"1.2.0\"\n",
        )
        .unwrap();

        let rep = audit_project_dependencies(tmp.path(), 494.0).unwrap();
        assert_eq!(rep.duplicate_packages.len(), 2);
        assert!(rep.manifests_inspected.iter().any(|m| m == "pubspec.lock"));
    }
}
