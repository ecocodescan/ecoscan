//! Project topology classifier: identifies languages, frameworks, build systems,
//! and Single Repo vs Polyglot Multi-Module vs Monorepo workspace layout.

use crate::model::{Language, ProjectProfile, RepoTopology, WorkspacePackage};
use ignore::WalkBuilder;
use std::collections::{BTreeMap, BTreeSet};
use std::fs;
use std::path::Path;

const MAX_MANIFEST_BYTES: u64 = 256 * 1024;

const SKIP_DIRS: &[&str] = &[
    "node_modules",
    "target",
    ".git",
    ".svn",
    ".venv",
    "venv",
    "__pycache__",
    "dist",
    "build",
    ".gradle",
    "vendor",
];

/// Inspects `root` to identify all languages, build systems, frameworks, and monorepo/single-repo topology.
pub fn detect_project_profile(root: &Path) -> ProjectProfile {
    if !root.exists() {
        return ProjectProfile::default();
    }

    let inspect_root = if root.is_file() {
        root.parent().unwrap_or(root)
    } else {
        root
    };

    let mut lang_counts: BTreeMap<&'static str, usize> = BTreeMap::new();
    let mut build_systems: BTreeSet<String> = BTreeSet::new();
    let mut frameworks: BTreeSet<String> = BTreeSet::new();
    let mut packages: Vec<WorkspacePackage> = Vec::new();
    let mut has_explicit_monorepo_config = false;

    let mut walker = WalkBuilder::new(inspect_root);
    walker
        .hidden(false)
        .git_ignore(true)
        .git_exclude(true)
        .filter_entry(|entry| {
            if entry.file_type().map(|ft| ft.is_dir()).unwrap_or(false) {
                if let Some(name) = entry.file_name().to_str() {
                    return !SKIP_DIRS.contains(&name);
                }
            }
            true
        });

    for entry in walker.build().flatten() {
        if !entry.file_type().map(|ft| ft.is_file()).unwrap_or(false) {
            continue;
        }
        let path = entry.path();
        if let Some(lang) = Language::from_path(path) {
            *lang_counts.entry(lang.display_name()).or_insert(0) += 1;
        }

        let Some(fname_raw) = path.file_name().and_then(|n| n.to_str()) else {
            continue;
        };
        let fname = fname_raw.to_ascii_lowercase();
        let rel_dir = path
            .parent()
            .and_then(|p| p.strip_prefix(inspect_root).ok())
            .map(|p| {
                let s = p.to_string_lossy().replace('\\', "/");
                if s.is_empty() {
                    ".".to_string()
                } else {
                    s
                }
            })
            .unwrap_or_else(|| ".".to_string());

        match fname.as_str() {
            "turbo.json" | "nx.json" | "pnpm-workspace.yaml" | "lerna.json" | "go.work" => {
                has_explicit_monorepo_config = true;
                if fname == "pnpm-workspace.yaml" {
                    build_systems.insert("pnpm".to_string());
                } else if fname == "go.work" {
                    build_systems.insert("Go Workspaces".to_string());
                }
            }
            "pnpm-lock.yaml" => {
                build_systems.insert("pnpm".to_string());
            }
            "yarn.lock" => {
                build_systems.insert("yarn".to_string());
            }
            "package-lock.json" => {
                build_systems.insert("npm".to_string());
            }
            "bun.lockb" | "bun.lock" => {
                build_systems.insert("bun".to_string());
            }
            "poetry.lock" => {
                build_systems.insert("Poetry".to_string());
            }
            "uv.lock" => {
                build_systems.insert("uv".to_string());
            }
            "pipfile" => {
                build_systems.insert("Pipenv".to_string());
            }
            "containerfile" => {
                build_systems.insert("Podman".to_string());
            }
            "dockerfile" => {
                build_systems.insert("Docker".to_string());
            }
            "chart.yaml" => {
                build_systems.insert("Helm".to_string());
            }
            "pubspec.yaml" => {
                *lang_counts.entry("Dart / Flutter").or_insert(0) += 1;
                build_systems.insert("Dart Pub".to_string());
                if let Some(content) = read_small_manifest(path) {
                    let pkg_fw = if content.contains("flutter:") {
                        frameworks.insert("Flutter".to_string());
                        vec!["Flutter".to_string()]
                    } else {
                        Vec::new()
                    };
                    let name = content
                        .lines()
                        .find_map(|l| l.trim().strip_prefix("name:"))
                        .unwrap_or(&rel_dir)
                        .trim()
                        .to_string();
                    packages.push(WorkspacePackage {
                        name,
                        path: rel_dir,
                        build_system: "Dart Pub".to_string(),
                        frameworks: pkg_fw,
                    });
                }
            }
            "go.mod" => {
                *lang_counts.entry("Go").or_insert(0) += 1;
                build_systems.insert("Go Modules".to_string());
                if let Some(content) = read_small_manifest(path) {
                    let pkg_fw = detect_go_frameworks(&content);
                    for fw in &pkg_fw {
                        frameworks.insert(fw.clone());
                    }
                    let name = content
                        .lines()
                        .find_map(|l| l.trim().strip_prefix("module "))
                        .unwrap_or(&rel_dir)
                        .trim()
                        .to_string();
                    packages.push(WorkspacePackage {
                        name,
                        path: rel_dir,
                        build_system: "Go Modules".to_string(),
                        frameworks: pkg_fw,
                    });
                }
            }
            "package.json" => {
                build_systems.insert("npm/Node".to_string());
                if let Some(content) = read_small_manifest(path) {
                    if let Ok(json) = serde_json::from_str::<serde_json::Value>(&content) {
                        if json.get("workspaces").is_some() {
                            has_explicit_monorepo_config = true;
                        }
                        let pkg_fw = detect_js_frameworks(&json);
                        for fw in &pkg_fw {
                            frameworks.insert(fw.clone());
                        }
                        let name = json
                            .get("name")
                            .and_then(|v| v.as_str())
                            .unwrap_or(&rel_dir)
                            .to_string();
                        packages.push(WorkspacePackage {
                            name,
                            path: rel_dir,
                            build_system: "npm/Node".to_string(),
                            frameworks: pkg_fw,
                        });
                    }
                }
            }
            "cargo.toml" => {
                build_systems.insert("Cargo".to_string());
                if let Some(content) = read_small_manifest(path) {
                    if content.contains("[workspace]") {
                        has_explicit_monorepo_config = true;
                    }
                    let pkg_fw = detect_rust_frameworks(&content);
                    for fw in &pkg_fw {
                        frameworks.insert(fw.clone());
                    }
                    let pkg_name =
                        parse_toml_package_name(&content).unwrap_or_else(|| rel_dir.clone());
                    if content.contains("[package]") {
                        packages.push(WorkspacePackage {
                            name: pkg_name,
                            path: rel_dir,
                            build_system: "Cargo".to_string(),
                            frameworks: pkg_fw,
                        });
                    }
                }
            }
            "pom.xml" => {
                build_systems.insert("Maven".to_string());
                if let Some(content) = read_small_manifest(path) {
                    if content.contains("<modules>") {
                        has_explicit_monorepo_config = true;
                    }
                    let pkg_fw = detect_jvm_frameworks(&content);
                    for fw in &pkg_fw {
                        frameworks.insert(fw.clone());
                    }
                    packages.push(WorkspacePackage {
                        name: rel_dir.clone(),
                        path: rel_dir,
                        build_system: "Maven".to_string(),
                        frameworks: pkg_fw,
                    });
                }
            }
            "build.gradle" | "build.gradle.kts" => {
                build_systems.insert("Gradle".to_string());
                if let Some(content) = read_small_manifest(path) {
                    let pkg_fw = detect_jvm_frameworks(&content);
                    for fw in &pkg_fw {
                        frameworks.insert(fw.clone());
                    }
                    packages.push(WorkspacePackage {
                        name: rel_dir.clone(),
                        path: rel_dir,
                        build_system: "Gradle".to_string(),
                        frameworks: pkg_fw,
                    });
                }
            }
            "settings.gradle" | "settings.gradle.kts" => {
                build_systems.insert("Gradle".to_string());
                if let Some(content) = read_small_manifest(path) {
                    if content.matches("include").count() >= 2 {
                        has_explicit_monorepo_config = true;
                    }
                }
            }
            "pyproject.toml" | "requirements.txt" => {
                let sys_name = if fname == "pyproject.toml" {
                    "Poetry/PEP621"
                } else {
                    "pip"
                };
                build_systems.insert(sys_name.to_string());
                if let Some(content) = read_small_manifest(path) {
                    let pkg_fw = detect_python_frameworks(&content);
                    for fw in &pkg_fw {
                        frameworks.insert(fw.clone());
                    }
                    if fname == "pyproject.toml" && content.contains("[tool.poetry]") {
                        build_systems.insert("Poetry".to_string());
                    }
                    packages.push(WorkspacePackage {
                        name: parse_toml_package_name(&content).unwrap_or_else(|| rel_dir.clone()),
                        path: rel_dir,
                        build_system: sys_name.to_string(),
                        frameworks: pkg_fw,
                    });
                }
            }
            "composer.json" => {
                build_systems.insert("Composer".to_string());
                if let Some(content) = read_small_manifest(path) {
                    let pkg_fw = detect_php_frameworks(&content);
                    for fw in &pkg_fw {
                        frameworks.insert(fw.clone());
                    }
                    packages.push(WorkspacePackage {
                        name: rel_dir.clone(),
                        path: rel_dir,
                        build_system: "Composer".to_string(),
                        frameworks: pkg_fw,
                    });
                }
            }
            "package.swift" => {
                build_systems.insert("SwiftPM".to_string());
            }
            _ => {
                if fname.starts_with("docker-compose")
                    && (fname.ends_with(".yml") || fname.ends_with(".yaml"))
                {
                    build_systems.insert("Docker Compose".to_string());
                } else if fname.ends_with(".csproj") || fname.ends_with(".sln") {
                    build_systems.insert(".NET/MSBuild".to_string());
                    if let Some(content) = read_small_manifest(path) {
                        for fw in detect_dotnet_frameworks(&content) {
                            frameworks.insert(fw);
                        }
                    }
                } else if fname.ends_with(".tf") {
                    build_systems.insert("Terraform".to_string());
                }
            }
        }
    }

    let languages: Vec<String> = lang_counts.keys().map(|s| (*s).to_string()).collect();
    let build_vec: Vec<String> = build_systems.into_iter().collect();
    let fw_vec: Vec<String> = frameworks.into_iter().collect();

    let distinct_pkg_paths: BTreeSet<&str> = packages.iter().map(|p| p.path.as_str()).collect();
    let app_langs = lang_counts
        .keys()
        .filter(|&&l| {
            !matches!(
                l,
                "SQL" | "Dockerfile" | "Kubernetes YAML" | "Shell" | "XML / SVG"
            )
        })
        .count();

    let topology = if has_explicit_monorepo_config || distinct_pkg_paths.len() >= 2 {
        RepoTopology::Monorepo
    } else if build_vec.len() >= 2 || app_langs >= 2 {
        RepoTopology::PolyglotMultiModule
    } else {
        RepoTopology::SingleRepo
    };

    let project_type =
        format_project_type(topology, &languages, &build_vec, &fw_vec, packages.len());
    let detected_files_count: usize = lang_counts.values().sum();
    let canonical = crate::storage::resolve_canonical_root(root);
    let git_ctx = crate::storage::collect_git_context(&canonical);
    let project_name = crate::storage::derive_project_name(&canonical, git_ctx.remote.as_deref());
    let repo_name = Some(crate::storage::derive_repo_display_name(
        &canonical,
        git_ctx.remote.as_deref(),
    ));

    ProjectProfile {
        project_name,
        repo_name,
        git_branch: git_ctx.branch,
        git_commit: git_ctx.commit,
        git_dirty: git_ctx.dirty,
        detected_files_count,
        topology,
        project_type,
        languages,
        build_systems: build_vec,
        frameworks: fw_vec,
        workspace_packages: packages,
    }
}

fn format_project_type(
    topology: RepoTopology,
    langs: &[String],
    builds: &[String],
    frameworks: &[String],
    pkg_count: usize,
) -> String {
    let mut parts = Vec::new();
    if !langs.is_empty() {
        parts.push(langs.iter().take(4).cloned().collect::<Vec<_>>().join("/"));
    }
    if !frameworks.is_empty() {
        parts.push(
            frameworks
                .iter()
                .take(4)
                .cloned()
                .collect::<Vec<_>>()
                .join(", "),
        );
    }
    if !builds.is_empty() {
        parts.push(format!(
            "via {}",
            builds.iter().take(3).cloned().collect::<Vec<_>>().join("+")
        ));
    }
    if topology == RepoTopology::Monorepo && pkg_count > 1 {
        parts.push(format!("{pkg_count} packages"));
    }
    if parts.is_empty() {
        topology.label().to_string()
    } else {
        format!("{} ({})", topology.label(), parts.join(" · "))
    }
}

pub(crate) fn read_small_manifest(path: &Path) -> Option<String> {
    let meta = fs::metadata(path).ok()?;
    if meta.len() > MAX_MANIFEST_BYTES {
        return None;
    }
    fs::read_to_string(path).ok()
}

fn parse_toml_package_name(content: &str) -> Option<String> {
    let val: toml::Value = toml::from_str(content).ok()?;
    val.get("package")
        .or_else(|| val.get("project"))
        .and_then(|p| p.get("name"))
        .and_then(|n| n.as_str())
        .map(ToString::to_string)
}

fn detect_js_frameworks(json: &serde_json::Value) -> Vec<String> {
    let mut found = Vec::new();
    let checks = [
        ("next", "Next.js"),
        ("react", "React"),
        ("@angular/core", "Angular"),
        ("vue", "Vue"),
        ("nuxt", "Nuxt"),
        ("@nestjs/core", "NestJS"),
        ("express", "Express"),
        ("fastify", "Fastify"),
        ("vite", "Vite"),
    ];
    let has_dep = |pkg: &str| {
        ["dependencies", "devDependencies", "peerDependencies"]
            .iter()
            .any(|sec| {
                json.get(*sec)
                    .and_then(|o| o.as_object())
                    .map(|m| m.contains_key(pkg))
                    .unwrap_or(false)
            })
    };
    for (dep, label) in checks {
        if has_dep(dep) {
            found.push(label.to_string());
        }
    }
    found
}

fn detect_python_frameworks(content: &str) -> Vec<String> {
    let lower = content.to_ascii_lowercase();
    let checks = [
        ("fastapi", "FastAPI"),
        ("django", "Django"),
        ("flask", "Flask"),
        ("torch", "PyTorch"),
        ("tensorflow", "TensorFlow"),
        ("transformers", "HuggingFace Transformers"),
        ("langchain", "LangChain"),
        ("openai", "OpenAI SDK"),
        ("pandas", "Pandas"),
    ];
    collect_keyword_matches(&lower, &checks)
}

fn detect_jvm_frameworks(content: &str) -> Vec<String> {
    let lower = content.to_ascii_lowercase();
    let checks = [
        ("spring-boot", "Spring Boot"),
        ("quarkus", "Quarkus"),
        ("micronaut", "Micronaut"),
        ("com.android", "Android SDK"),
        ("hibernate", "Hibernate/JPA"),
    ];
    collect_keyword_matches(&lower, &checks)
}

fn detect_rust_frameworks(content: &str) -> Vec<String> {
    let lower = content.to_ascii_lowercase();
    let checks = [
        ("axum", "Axum"),
        ("actix-web", "Actix-Web"),
        ("tokio", "Tokio"),
        ("rocket", "Rocket"),
        ("rusqlite", "SQLite"),
    ];
    collect_keyword_matches(&lower, &checks)
}

fn detect_php_frameworks(content: &str) -> Vec<String> {
    let lower = content.to_ascii_lowercase();
    let checks = [("laravel/framework", "Laravel"), ("symfony/", "Symfony")];
    collect_keyword_matches(&lower, &checks)
}

fn detect_dotnet_frameworks(content: &str) -> Vec<String> {
    let lower = content.to_ascii_lowercase();
    let checks = [
        ("microsoft.aspnetcore", "ASP.NET Core"),
        ("entityframework", "Entity Framework"),
    ];
    collect_keyword_matches(&lower, &checks)
}

fn detect_go_frameworks(content: &str) -> Vec<String> {
    let lower = content.to_ascii_lowercase();
    let checks = [
        ("gin-gonic/gin", "Gin"),
        ("labstack/echo", "Echo"),
        ("gofiber/fiber", "Fiber"),
    ];
    collect_keyword_matches(&lower, &checks)
}

fn collect_keyword_matches(lower: &str, checks: &[(&str, &str)]) -> Vec<String> {
    checks
        .iter()
        .filter(|(needle, _)| lower.contains(*needle))
        .map(|(_, label)| (*label).to_string())
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;
    use tempfile::TempDir;

    #[test]
    fn detects_monorepo_with_multiple_languages_builds_and_frameworks() {
        let dir = TempDir::new().unwrap();
        let web = dir.path().join("apps/web");
        let api = dir.path().join("services/api");
        fs::create_dir_all(&web).unwrap();
        fs::create_dir_all(&api).unwrap();

        fs::write(
            dir.path().join("pnpm-workspace.yaml"),
            "packages:\n  - 'apps/*'\n",
        )
        .unwrap();
        fs::write(
            web.join("package.json"),
            r#"{"name":"web","dependencies":{"react":"18.0.0","next":"14.0.0"}}"#,
        )
        .unwrap();
        fs::write(web.join("index.tsx"), "export default function App(){}").unwrap();
        fs::write(
            api.join("requirements.txt"),
            "fastapi==0.111.0\ntorch==2.3.0\n",
        )
        .unwrap();
        fs::write(api.join("main.py"), "from fastapi import FastAPI\n").unwrap();

        let profile = detect_project_profile(dir.path());
        assert_eq!(profile.topology, RepoTopology::Monorepo);
        assert!(profile.languages.contains(&"Python".to_string()));
        assert!(profile.languages.contains(&"TypeScript".to_string()));
        assert!(profile.build_systems.contains(&"pnpm".to_string()));
        assert!(profile.build_systems.contains(&"pip".to_string()));
        assert!(profile.frameworks.contains(&"React".to_string()));
        assert!(profile.frameworks.contains(&"Next.js".to_string()));
        assert!(profile.frameworks.contains(&"FastAPI".to_string()));
        assert!(profile.frameworks.contains(&"PyTorch".to_string()));
        assert_eq!(profile.workspace_packages.len(), 2);
    }

    #[test]
    fn detects_single_repo_correctly() {
        let dir = TempDir::new().unwrap();
        fs::write(dir.path().join("app.py"), "x = 1\n").unwrap();
        let profile = detect_project_profile(dir.path());
        assert_eq!(profile.topology, RepoTopology::SingleRepo);
        assert_eq!(profile.languages, vec!["Python".to_string()]);
    }
}
