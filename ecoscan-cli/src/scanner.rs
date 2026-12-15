use crate::cache::{
    sha256_hex, system_time_to_nanos, CachedFileEntry, ScanCacheBackend, ScanCacheMetrics,
};
use crate::config::ScanFilter;
use crate::engine;
use crate::engine::call_graph::{resolve_cross_file_issues, summarize_file, FileCallSummary};
use crate::engine::dead_code::{
    resolve_project_dead_code_issues, scan_workspace_assets_and_doc_refs, summarize_dead_code_file,
    DeadCodeFileSummary,
};
use crate::model::{BaselineFile, Issue, Language, ScanReport};
use crate::storage::{finding_fingerprint, resolve_canonical_root};
use anyhow::{Context, Result};
use ignore::overrides::OverrideBuilder;
use ignore::WalkBuilder;
use rayon::prelude::*;
use std::collections::{HashMap, HashSet};
use std::fs;
use std::path::{Path, PathBuf};
use std::process::Command;
use std::sync::atomic::{AtomicUsize, Ordering};
use std::time::Instant;

const MAX_FILE_BYTES: u64 = 4 * 1024 * 1024;

const DEFAULT_SKIP_DIRS: &[&str] = &[
    "node_modules",
    "target",
    ".git",
    ".svn",
    ".hg",
    ".venv",
    "venv",
    "__pycache__",
    "dist",
    "build",
    ".gradle",
    "vendor",
    ".idea",
    ".vscode",
];

#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub enum ScanScope {
    #[default]
    Full,
    GitStaged,
    GitChanged,
    GitSince(String),
}

pub struct ScanOptions {
    pub root: PathBuf,
    pub filter: ScanFilter,
    pub exclude_globs: Vec<String>,
    pub respect_ignore: bool,
    pub threads: Option<usize>,
}

pub fn run_scan(opts: &ScanOptions) -> Result<ScanReport> {
    run_scan_with_scope(opts, &ScanScope::Full)
}

pub fn run_scan_with_scope(opts: &ScanOptions, scope: &ScanScope) -> Result<ScanReport> {
    let (report, _) = run_scan_with_cache(opts, scope, None)?;
    Ok(report)
}

#[derive(Default)]
struct FileScanOutcome {
    counted: Option<usize>,
    issues: Vec<Issue>,
    call_summary: Option<FileCallSummary>,
    dead_summary: Option<DeadCodeFileSummary>,
    cache_entry: Option<CachedFileEntry>,
}

/// Executes a static scan optionally backed by an incremental SHA-256 content cache.
pub fn run_scan_with_cache(
    opts: &ScanOptions,
    scope: &ScanScope,
    cache_backend: Option<&mut dyn ScanCacheBackend>,
) -> Result<(ScanReport, ScanCacheMetrics)> {
    let start = Instant::now();
    let root = &opts.root;
    if !root.exists() {
        anyhow::bail!("Target path does not exist: {}", root.display());
    }

    let mut coverage = crate::model::Coverage {
        scope: match scope {
            ScanScope::Full => "full",
            ScanScope::GitChanged => "changed",
            ScanScope::GitSince(_) => "since",
            ScanScope::GitStaged => "staged",
        }
        .into(),
        ..Default::default()
    };
    let candidate_files = discover(root, opts, scope, &mut coverage)?;
    coverage.discovered = candidate_files.len() + coverage.unsupported + coverage.unreadable;
    let oversized = AtomicUsize::new(0);
    let binary = AtomicUsize::new(0);
    let unreadable = AtomicUsize::new(0);
    let canonical_root = resolve_canonical_root(root);
    let canonical_root_str = canonical_root.display().to_string();
    let filter_hash = format!(
        "engine-v5:{}:{:?}:{}",
        opts.filter.signature(),
        opts.filter.policy,
        if opts.filter.policy.suppression_expiry_days.is_some() {
            chrono::Utc::now().date_naive().to_string()
        } else {
            String::new()
        }
    );
    let cached_map: HashMap<String, CachedFileEntry> = match cache_backend.as_deref() {
        Some(backend) => backend
            .load_project_cache(&canonical_root_str, &filter_hash)
            .unwrap_or_default(),
        None => HashMap::new(),
    };
    let use_cache = cache_backend.is_some();

    let files_scanned = AtomicUsize::new(0);
    let lines_scanned = AtomicUsize::new(0);
    let cache_hits = AtomicUsize::new(0);
    let cache_misses = AtomicUsize::new(0);

    let process_file = |(path, lang): &(PathBuf, Language)| -> FileScanOutcome {
        let skip = |counter: &AtomicUsize| {
            counter.fetch_add(1, Ordering::Relaxed);
            FileScanOutcome::default()
        };
        let (bytes, modified) = if *scope == ScanScope::GitStaged {
            let dir = if root.is_dir() {
                root.as_path()
            } else {
                root.parent().unwrap_or(root)
            };
            let base = fs::canonicalize(dir).unwrap_or_else(|_| dir.to_owned());
            let Ok(relative) = path.strip_prefix(base) else {
                return skip(&unreadable);
            };
            let object = format!(":./{}", relative.to_string_lossy().replace('\\', "/"));
            let git = |action: &str| {
                Command::new("git")
                    .arg("-C")
                    .arg(dir)
                    .args(["cat-file", action, &object])
                    .output()
                    .ok()
                    .filter(|o| o.status.success())
                    .map(|o| o.stdout)
            };
            let Some(size) =
                git("-s").and_then(|b| String::from_utf8(b).ok()?.trim().parse::<u64>().ok())
            else {
                return skip(&unreadable);
            };
            if size > MAX_FILE_BYTES {
                return skip(&oversized);
            }
            let Some(data) = git("blob") else {
                return skip(&unreadable);
            };
            (data, None)
        } else {
            let Ok(meta) = fs::metadata(path) else {
                return skip(&unreadable);
            };
            if meta.len() > MAX_FILE_BYTES {
                return skip(&oversized);
            }
            let Ok(data) = fs::read(path) else {
                return skip(&unreadable);
            };
            (data, meta.modified().ok())
        };
        let Ok(content) = String::from_utf8(bytes) else {
            return skip(&binary);
        };
        if content.contains('\0') {
            return skip(&binary);
        }
        let content = opts.filter.policy.enforce_suppressions(content);
        let file_lines = content.lines().count();
        files_scanned.fetch_add(1, Ordering::Relaxed);
        lines_scanned.fetch_add(file_lines, Ordering::Relaxed);

        let rel_path = path
            .strip_prefix(root)
            .or_else(|_| path.strip_prefix(&canonical_root))
            .ok()
            .map(|p| p.to_string_lossy().replace('\\', "/"))
            .filter(|s| !s.is_empty())
            .unwrap_or_else(|| path.to_string_lossy().replace('\\', "/"));

        let sha = if use_cache {
            sha256_hex(content.as_bytes())
        } else {
            String::new()
        };

        if use_cache {
            if let Some(hit) = cached_map.get(&rel_path) {
                if hit.file_size == content.len() as u64 && hit.content_sha256 == sha {
                    if let (Ok(issues), Ok(cs), Ok(ds)) = (
                        serde_json::from_str::<Vec<Issue>>(&hit.issues_json),
                        serde_json::from_str::<FileCallSummary>(&hit.call_summary_json),
                        serde_json::from_str::<DeadCodeFileSummary>(&hit.dead_code_summary_json),
                    ) {
                        cache_hits.fetch_add(1, Ordering::Relaxed);
                        return FileScanOutcome {
                            counted: Some(file_lines),
                            issues,
                            call_summary: Some(cs),
                            dead_summary: Some(ds),
                            cache_entry: None,
                        };
                    }
                }
            }
            cache_misses.fetch_add(1, Ordering::Relaxed);
        }

        let issues = engine::analyze_source(path, *lang, &content, &opts.filter);
        let call_summary = summarize_file(path, *lang, &content);
        let dead_summary = summarize_dead_code_file(path, *lang, &content);

        let new_cache_entry = if use_cache {
            let mtime_nanos = system_time_to_nanos(modified);
            Some(CachedFileEntry {
                rel_path,
                file_size: content.len() as u64,
                mtime_nanos,
                content_sha256: sha,
                lines_scanned: file_lines,
                issues_json: serde_json::to_string(&issues).unwrap_or_else(|_| "[]".to_string()),
                call_summary_json: serde_json::to_string(&call_summary)
                    .unwrap_or_else(|_| "{}".to_string()),
                dead_code_summary_json: serde_json::to_string(&dead_summary)
                    .unwrap_or_else(|_| "{}".to_string()),
            })
        } else {
            None
        };

        FileScanOutcome {
            counted: Some(file_lines),
            issues,
            call_summary: Some(call_summary),
            dead_summary: Some(dead_summary),
            cache_entry: new_cache_entry,
        }
    };

    let per_file: Vec<FileScanOutcome> = if let Some(n) = opts.threads {
        let pool = rayon::ThreadPoolBuilder::new()
            .num_threads(n.max(1))
            .build()
            .context("Failed to configure rayon thread pool")?;
        pool.install(|| candidate_files.par_iter().map(process_file).collect())
    } else {
        candidate_files.par_iter().map(process_file).collect()
    };

    let mut all_issues = Vec::new();
    let mut call_summaries = Vec::new();
    let mut dead_summaries = Vec::new();
    let mut to_upsert = Vec::new();
    let mut counts = std::collections::BTreeMap::new();
    for (item, (path, _)) in per_file.into_iter().zip(&candidate_files) {
        if !opts.filter.components.is_empty() {
            if let Some(n) = item.counted {
                let relative = path
                    .strip_prefix(root)
                    .or_else(|_| path.strip_prefix(&canonical_root))
                    .unwrap_or(path);
                let component = crate::components::owner(&opts.filter.components, relative);
                let count = counts.entry(component.to_string()).or_insert((0, 0));
                count.0 += 1;
                count.1 += n;
            }
        }
        all_issues.extend(item.issues);
        if let Some(s) = item.call_summary {
            call_summaries.push(s);
        }
        if let Some(d) = item.dead_summary {
            dead_summaries.push(d);
        }
        if let Some(entry) = item.cache_entry {
            to_upsert.push(entry);
        }
    }

    let entries_written = to_upsert.len();
    if let Some(backend) = cache_backend {
        if !to_upsert.is_empty() {
            let _ = backend.upsert_project_cache(&canonical_root_str, &filter_hash, &to_upsert);
        }
    }

    if call_summaries.len() > 1 {
        all_issues.extend(resolve_cross_file_issues(&call_summaries, &opts.filter));
    }

    // Project-wide dead functions, orphan modules, and unreferenced asset pruning (full scans)
    if *scope == ScanScope::Full && root.is_dir() {
        let (assets, doc_stems, doc_fnames) =
            scan_workspace_assets_and_doc_refs(root, opts.respect_ignore, &opts.filter);
        all_issues.extend(resolve_project_dead_code_issues(
            &dead_summaries,
            &assets,
            &doc_stems,
            &doc_fnames,
            &opts.filter,
        ));
    }

    all_issues.sort_by(|a, b| {
        a.file
            .cmp(&b.file)
            .then_with(|| a.line.cmp(&b.line))
            .then_with(|| a.column.cmp(&b.column))
            .then_with(|| a.rule_id.cmp(&b.rule_id))
    });

    coverage.components = crate::components::summarize(
        &opts.filter.components,
        counts,
        &all_issues,
        root,
        &canonical_root,
    );
    let files_count = files_scanned.load(Ordering::Relaxed);
    coverage.unreadable += unreadable.load(Ordering::Relaxed);
    coverage.oversized = oversized.load(Ordering::Relaxed);
    coverage.binary = binary.load(Ordering::Relaxed);
    coverage.percent = 100.0 * files_count as f64 / coverage.discovered.max(1) as f64;
    let lines_count = lines_scanned.load(Ordering::Relaxed);
    let score_breakdown =
        ScanReport::compute_eco_score_with_lines(files_count, lines_count, &all_issues);
    let eco_score = score_breakdown.score;
    let eco_grade = score_breakdown.grade;
    let total_remediation_minutes = all_issues.iter().map(|i| i.remediation_minutes).sum();

    let metrics = ScanCacheMetrics {
        cache_hits: cache_hits.load(Ordering::Relaxed),
        cache_misses: cache_misses.load(Ordering::Relaxed),
        cache_entries_written: entries_written,
    };

    Ok((
        ScanReport {
            coverage,
            version: env!("CARGO_PKG_VERSION").to_string(),
            root: root.clone(),
            files_scanned: files_count,
            lines_scanned: lines_count,
            duration_ms: start.elapsed().as_millis().min(u64::MAX as u128) as u64,
            eco_score,
            eco_grade,
            total_remediation_minutes,
            issues: all_issues,
        },
        metrics,
    ))
}

pub fn collect_candidate_files(
    root: &Path,
    opts: &ScanOptions,
    scope: &ScanScope,
) -> Result<Vec<(PathBuf, Language)>> {
    discover(root, opts, scope, &mut Default::default())
}

fn discover(
    root: &Path,
    opts: &ScanOptions,
    scope: &ScanScope,
    coverage: &mut crate::model::Coverage,
) -> Result<Vec<(PathBuf, Language)>> {
    match scope {
        ScanScope::Full => collect_files(root, opts, coverage, None),
        ScanScope::GitStaged | ScanScope::GitChanged | ScanScope::GitSince(_) => {
            collect_git_diff_files(root, opts, scope, coverage)
        }
    }
}

fn build_exclude_overrides(
    root: &Path,
    exclude_globs: &[String],
) -> Result<ignore::overrides::Override> {
    let mut override_builder = OverrideBuilder::new(root);
    for pat in exclude_globs {
        let neg = if pat.starts_with('!') {
            pat.clone()
        } else {
            format!("!{pat}")
        };
        override_builder
            .add(&neg)
            .with_context(|| format!("Invalid exclude glob: {pat}"))?;
    }
    override_builder
        .build()
        .context("Failed to compile exclude globs")
}

fn has_skipped_dir_component(rel_path: &Path) -> bool {
    rel_path.components().any(|comp| {
        matches!(
            comp,
            std::path::Component::Normal(s)
                if s.to_str().is_some_and(|name| DEFAULT_SKIP_DIRS.contains(&name))
        )
    })
}

fn git_has_head(repo_root: &Path) -> bool {
    Command::new("git")
        .arg("-C")
        .arg(repo_root)
        .args(["rev-parse", "--verify", "-q", "HEAD"])
        .output()
        .map(|o| o.status.success())
        .unwrap_or(false)
}

fn collect_git_diff_files(
    root: &Path,
    opts: &ScanOptions,
    scope: &ScanScope,
    coverage: &mut crate::model::Coverage,
) -> Result<Vec<(PathBuf, Language)>> {
    let git_dir = if root.is_file() {
        root.parent().unwrap_or(root)
    } else {
        root
    };
    let top_out = Command::new("git")
        .arg("-C")
        .arg(git_dir)
        .args(["rev-parse", "--show-toplevel"])
        .output()
        .context("Failed to execute git for diff-based scan")?;
    if !top_out.status.success() {
        anyhow::bail!(
            "`{}` is not inside a Git repository; cannot run git-diff scan",
            root.display()
        );
    }
    let repo_root = PathBuf::from(String::from_utf8_lossy(&top_out.stdout).trim());
    let repo_canon = fs::canonicalize(&repo_root).unwrap_or_else(|_| repo_root.clone());
    let abs_target = fs::canonicalize(root).unwrap_or_else(|_| root.to_path_buf());
    let override_root = if abs_target.is_dir() {
        abs_target.as_path()
    } else {
        abs_target.parent().unwrap_or(&repo_canon)
    };
    let overrides = build_exclude_overrides(override_root, &opts.exclude_globs)?;
    let has_head = git_has_head(&repo_root);

    let mut rel_paths: HashSet<String> = HashSet::new();
    match scope {
        ScanScope::GitStaged => {
            if has_head {
                collect_git_lines(
                    &repo_root,
                    &[
                        "diff",
                        "--cached",
                        "--name-only",
                        "--diff-filter=ACMR",
                        "-z",
                    ],
                    &mut rel_paths,
                )?;
            } else {
                collect_git_lines(&repo_root, &["ls-files", "--cached", "-z"], &mut rel_paths)?;
            }
        }
        ScanScope::GitChanged => {
            if has_head {
                collect_git_lines(
                    &repo_root,
                    &[
                        "diff",
                        "--cached",
                        "--name-only",
                        "--diff-filter=ACMR",
                        "-z",
                    ],
                    &mut rel_paths,
                )?;
            } else {
                collect_git_lines(&repo_root, &["ls-files", "--cached", "-z"], &mut rel_paths)?;
            }
            collect_git_lines(
                &repo_root,
                &["diff", "--name-only", "--diff-filter=ACMR", "-z"],
                &mut rel_paths,
            )?;
            collect_git_lines(
                &repo_root,
                &["ls-files", "--others", "--exclude-standard", "-z"],
                &mut rel_paths,
            )?;
        }
        ScanScope::GitSince(base_ref) => {
            if !has_head {
                anyhow::bail!(
                    "Cannot resolve diff range `{base_ref}...HEAD`: repository has no commits yet"
                );
            }
            let range = format!("{base_ref}...HEAD");
            collect_git_lines(
                &repo_root,
                &["diff", "--name-only", "--diff-filter=ACMR", &range, "-z"],
                &mut rel_paths,
            )?;
        }
        ScanScope::Full => {}
    }

    if opts.filter.affected && has_head {
        let range = if let ScanScope::GitSince(base) = scope {
            format!("{base}...HEAD")
        } else {
            "HEAD".into()
        };
        collect_git_lines(
            &repo_root,
            &[
                "diff",
                "--no-renames",
                "--name-only",
                "--diff-filter=D",
                "-z",
                &range,
            ],
            &mut rel_paths,
        )?;
    }
    let mut sorted_rels: Vec<String> = rel_paths.into_iter().collect();
    sorted_rels.sort();

    if opts.filter.affected {
        let map = &opts.filter.components;
        let changes: Vec<_> = sorted_rels.iter().map(|p| repo_canon.join(p)).collect();
        let impacted = crate::components::affected(
            map,
            changes
                .iter()
                .filter_map(|p| p.strip_prefix(&abs_target).ok()),
        );
        coverage.scope = "affected".into();
        return collect_files(root, opts, coverage, Some(&impacted));
    }
    let mut files = Vec::new();
    for rel in sorted_rels {
        let abs = repo_root.join(&rel);
        if *scope != ScanScope::GitStaged && !abs.is_file() {
            continue;
        }
        let abs_canon = if *scope == ScanScope::GitStaged {
            repo_canon.join(&rel)
        } else {
            fs::canonicalize(&abs).unwrap_or_else(|_| abs.clone())
        };
        if root.is_dir() && !abs_canon.starts_with(&abs_target) {
            continue;
        }
        if root.is_file() && abs_canon != abs_target {
            continue;
        }
        let rel_to_target = abs_canon
            .strip_prefix(override_root)
            .unwrap_or_else(|_| Path::new(&rel));
        if rel_to_target
            .parent()
            .is_some_and(has_skipped_dir_component)
        {
            continue;
        }
        if overrides.matched(rel_to_target, false).is_ignore() {
            continue;
        }
        if opts.filter.ignore.is_path_ignored(&abs) {
            continue;
        }
        if let Some(lang) = Language::from_path(&abs) {
            if opts.filter.matches_language(lang) {
                files.push((abs_canon, lang));
            }
        } else {
            coverage.unsupported += 1;
        }
    }
    Ok(files)
}

fn collect_git_lines(repo_root: &Path, args: &[&str], out: &mut HashSet<String>) -> Result<()> {
    let output = Command::new("git")
        .arg("-C")
        .arg(repo_root)
        .args(args)
        .output()?;
    if !output.status.success() {
        let err = String::from_utf8_lossy(&output.stderr);
        anyhow::bail!("git {} failed: {}", args.join(" "), err.trim());
    }
    for chunk in output.stdout.split(|&b| b == 0) {
        if chunk.is_empty() {
            continue;
        }
        let s = String::from_utf8_lossy(chunk).to_string();
        if !s.is_empty() {
            out.insert(s);
        }
    }
    Ok(())
}

/// Builds a serializable fingerprint baseline snapshot from a `ScanReport`.
pub fn build_baseline(report: &ScanReport) -> BaselineFile {
    let canonical = fs::canonicalize(&report.root).unwrap_or_else(|_| report.root.clone());
    let fingerprints = report
        .issues
        .iter()
        .map(|i| {
            let rel = i
                .file
                .strip_prefix(&report.root)
                .or_else(|_| i.file.strip_prefix(&canonical))
                .map(|p| p.to_string_lossy().replace('\\', "/"))
                .unwrap_or_else(|_| i.file.to_string_lossy().replace('\\', "/"));
            finding_fingerprint(&i.rule_id, &rel, &i.snippet)
        })
        .collect();
    BaselineFile {
        scope_digest: None,
        version: report.version.clone(),
        eco_score: report.eco_score,
        total_issues: report.issues.len(),
        fingerprints,
    }
}

/// Counts `(new_findings, persistent_findings)` against a saved `BaselineFile`.
pub fn compare_against_baseline(report: &ScanReport, baseline: &BaselineFile) -> (usize, usize) {
    let mut base_counts: HashMap<&str, usize> = HashMap::new();
    for fp in &baseline.fingerprints {
        *base_counts.entry(fp.as_str()).or_insert(0) += 1;
    }
    let current = build_baseline(report);
    let mut new_cnt = 0usize;
    let mut persistent_cnt = 0usize;
    for fp in &current.fingerprints {
        if let Some(rem) = base_counts.get_mut(fp.as_str()) {
            if *rem > 0 {
                *rem -= 1;
                persistent_cnt += 1;
                continue;
            }
        }
        new_cnt += 1;
    }
    (new_cnt, persistent_cnt)
}

fn collect_files(
    root: &Path,
    opts: &ScanOptions,
    coverage: &mut crate::model::Coverage,
    impacted: Option<&std::collections::BTreeSet<&str>>,
) -> Result<Vec<(PathBuf, Language)>> {
    if root.is_file() {
        if opts.filter.ignore.is_path_ignored(root) {
            return Ok(Vec::new());
        }
        if let Some(lang) = Language::from_path(root) {
            if opts.filter.matches_language(lang) {
                return Ok(vec![(root.to_path_buf(), lang)]);
            }
        } else {
            coverage.unsupported += 1;
        }
        return Ok(Vec::new());
    }

    let overrides = build_exclude_overrides(root, &opts.exclude_globs)?;

    let ignore_paths = opts.filter.ignore.clone();
    let mut builder = WalkBuilder::new(root);
    builder
        .hidden(false)
        .git_ignore(opts.respect_ignore)
        .git_global(opts.respect_ignore)
        .git_exclude(opts.respect_ignore)
        .ignore(opts.respect_ignore)
        .overrides(overrides)
        .filter_entry(move |entry| {
            let p = entry.path();
            if entry.file_type().map(|ft| ft.is_dir()).unwrap_or(false) {
                if let Some(name) = entry.file_name().to_str() {
                    if DEFAULT_SKIP_DIRS.contains(&name) {
                        return false;
                    }
                }
            }
            !ignore_paths.is_path_ignored(p)
        });

    let mut files = Vec::new();
    for entry in builder.build() {
        let Ok(entry) = entry else {
            coverage.unreadable += 1;
            continue;
        };
        if !entry.file_type().map(|ft| ft.is_file()).unwrap_or(false) {
            continue;
        }
        let path = entry.path();
        if impacted.is_some_and(|names| {
            !names.contains(crate::components::owner(
                &opts.filter.components,
                path.strip_prefix(root).unwrap_or(path),
            ))
        }) {
            continue;
        }
        if opts.filter.ignore.is_path_ignored(path) {
            continue;
        }
        if let Some(lang) = Language::from_path(path) {
            if opts.filter.matches_language(lang) {
                files.push((path.to_path_buf(), lang));
            }
        } else {
            coverage.unsupported += 1;
        }
    }
    Ok(files)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::config::IgnoreMatcher;
    use tempfile::TempDir;

    #[test]
    fn scanner_populates_version_and_respects_ignore_matcher() {
        let dir = TempDir::new().unwrap();
        let kept = dir.path().join("kept.py");
        let skipped_file = dir.path().join("skipme.py");
        let skipped_dir = dir.path().join("legacy");
        fs::create_dir_all(&skipped_dir).unwrap();
        let nested_skipped = skipped_dir.join("old.py");

        let bad_py = "def foo():\n    x = 1\n    y = 2\n    return y\n";
        let leak_py = "try:\n    pass\nexcept Exception:\n    pass\n";
        fs::write(&kept, bad_py).unwrap();
        fs::write(&skipped_file, leak_py).unwrap();
        fs::write(&nested_skipped, leak_py).unwrap();

        let filter = ScanFilter {
            ignore: IgnoreMatcher::new(vec!["skipme.py".to_string(), "legacy".to_string()]),
            ..Default::default()
        };
        let report = run_scan(&ScanOptions {
            root: dir.path().to_path_buf(),
            filter,
            exclude_globs: Vec::new(),
            respect_ignore: false,
            threads: Some(1),
        })
        .unwrap();

        assert_eq!(report.version, env!("CARGO_PKG_VERSION"));
        assert_eq!(report.files_scanned, 1);
    }
}
