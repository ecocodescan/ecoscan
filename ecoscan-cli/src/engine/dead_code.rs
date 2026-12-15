//! Project-wide Dead Code (`GSF-09`), Orphan Module (`GMT-04`), and Unreferenced Asset (`WSG-3.9`) analyzer.
//!
//! Designed to pair with the incremental SHA-256 cache (`DeadCodeFileSummary` per file)
//! while performing whole-project cross-reference resolution on `ScanScope::Full` directory scans.

use crate::config::ScanFilter;
use crate::engine::common::has_inline_suppression;
use crate::model::{Issue, Language};
use crate::registry;
use ignore::WalkBuilder;
use rayon::prelude::*;
use regex::Regex;
use serde::{Deserialize, Serialize};
use std::collections::{HashMap, HashSet};
use std::fs;
use std::path::{Path, PathBuf};
use std::sync::LazyLock;

const ASSET_MIN_BYTES: u64 = 512;

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct PrivateFnDef {
    pub name: String,
    pub file: PathBuf,
    pub language: Language,
    pub line: usize,
    pub col: usize,
    pub end_col: usize,
    pub snippet: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct DeadCodeFileSummary {
    pub file: PathBuf,
    pub language: Language,
    pub private_fn_defs: Vec<PrivateFnDef>,
    /// Whole-word identifier counts seen across non-comment regions of this file.
    pub token_counts: HashMap<String, usize>,
    /// Basenames/stems extracted from imports, string literals, URLs, HTML attrs, etc.
    pub referenced_stems: HashSet<String>,
    pub referenced_filenames: HashSet<String>,
}

#[derive(Debug, Clone)]
pub struct StaticAssetCandidate {
    pub path: PathBuf,
    pub file_name_lower: String,
    pub stem_lower: String,
    pub size_bytes: u64,
    pub language: Language,
}

static IDENT_RE: LazyLock<Regex> =
    LazyLock::new(|| Regex::new(r"\b([a-zA-Z_][a-zA-Z0-9_]{2,})\b").unwrap());
static RUST_PRIV_FN_RE: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(r"^\s*(?:async\s+)?fn\s+([a-zA-Z_][a-zA-Z0-9_]{3,})\s*(?:<[^>]*>)?\s*\(").unwrap()
});
static PY_PRIV_DEF_RE: LazyLock<Regex> =
    LazyLock::new(|| Regex::new(r"^\s*(?:async\s+)?def\s+(_[a-zA-Z0-9_]{3,})\s*\(").unwrap());
static JS_UNEXPORTED_FN_RE: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(r"^(?:async\s+)?function\s+([a-zA-Z_][a-zA-Z0-9_]{3,})\s*\(").unwrap()
});
static OOP_PRIV_METHOD_RE: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(r"^\s*private\s+(?:static\s+|final\s+|async\s+|synchronized\s+)*(?:[A-Za-z0-9_<>\[\],\?\s]+\s+)?([a-zA-Z_][a-zA-Z0-9_]{3,})\s*\(").unwrap()
});
static GO_UNEXPORTED_FN_RE: LazyLock<Regex> =
    LazyLock::new(|| Regex::new(r"^func\s+([a-z][a-zA-Z0-9_]{3,})\s*\(").unwrap());
static RUBY_DEF_RE: LazyLock<Regex> =
    LazyLock::new(|| Regex::new(r"^\s*def\s+([a-z_][a-zA-Z0-9_]{3,})(?:\(|$)").unwrap());
static ASSET_TOKEN_RE: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(r#"[A-Za-z0-9_.\-/]+\.(?:png|jpe?g|gif|webp|avif|bmp|ico|svg|mp4|mov|webm|mkv|avi|mp3|wav|woff2?|ttf|otf|eot|wasm|pdf|js|jsx|ts|tsx|py|rb|php|css|scss)\b"#).unwrap()
});
static MODULE_PATH_RE: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(
        r#"(?:['"]([^'"\s]+)['"]|\bmod\s+([a-zA-Z0-9_]+)\b|\b(?:import|from)\s+([a-zA-Z0-9_.]+))"#,
    )
    .unwrap()
});

fn is_ignored_dead_fn_name(name: &str) -> bool {
    if name.starts_with("__") && name.ends_with("__") {
        return true;
    }
    matches!(
        name,
        "main"
            | "init"
            | "test"
            | "setup"
            | "teardown"
            | "new"
            | "default"
            | "from"
            | "into"
            | "clone"
            | "drop"
            | "fmt"
            | "eq"
            | "ne"
            | "cmp"
            | "partial_cmp"
            | "hash"
            | "deref"
            | "index"
            | "serialize"
            | "deserialize"
            | "render"
            | "constructor"
            | "ngOnInit"
            | "ngOnDestroy"
            | "componentDidMount"
            | "componentWillUnmount"
            | "readObject"
            | "writeObject"
            | "readResolve"
            | "build"
    ) || name.starts_with("test_")
}

fn is_test_or_entrypoint_path(path: &Path) -> bool {
    let lower = path
        .to_string_lossy()
        .replace('\\', "/")
        .to_ascii_lowercase();
    if lower.contains("/tests/")
        || lower.contains("/test/")
        || lower.contains("/__tests__/")
        || lower.contains("/fixtures/")
        || lower.contains("/examples/")
        || lower.contains("/benches/")
        || lower.contains("/migrations/")
        || lower.contains("/pages/")
        || lower.contains("/routes/")
        || lower.contains("/bin/")
        || lower.contains("/scripts/")
    {
        return true;
    }
    let name = path
        .file_name()
        .and_then(|n| n.to_str())
        .map(str::to_ascii_lowercase)
        .unwrap_or_default();
    let stem = path
        .file_stem()
        .and_then(|n| n.to_str())
        .map(str::to_ascii_lowercase)
        .unwrap_or_default();

    name.ends_with("_test.go")
        || name.ends_with(".test.js")
        || name.ends_with(".test.ts")
        || name.ends_with(".spec.js")
        || name.ends_with(".spec.ts")
        || name.ends_with(".d.ts")
        || name.contains(".config.")
        || matches!(
            stem.as_str(),
            "main"
                | "lib"
                | "mod"
                | "build"
                | "index"
                | "app"
                | "server"
                | "cli"
                | "wsgi"
                | "asgi"
                | "manage"
                | "setup"
                | "__init__"
                | "__main__"
                | "extension"
                | "program"
        )
}

struct FnParseFlags {
    in_rust_impl_trait: bool,
    ruby_in_private: bool,
    js_has_module_exports: bool,
}

fn extract_private_fn_def(
    lines: &[&str],
    idx: usize,
    raw_line: &str,
    lang: Language,
    flags: FnParseFlags,
) -> Option<(String, usize, usize)> {
    let trimmed = raw_line.trim();
    // Respect decorator/attribute markers directly above definition
    if idx > 0 {
        let prev = lines[idx - 1].trim();
        if prev.starts_with("#[") || prev.starts_with('@') || prev.starts_with('[') {
            return None;
        }
    }

    let name_opt = match lang {
        Language::Rust if !flags.in_rust_impl_trait && !trimmed.ends_with(';') => {
            RUST_PRIV_FN_RE.captures(raw_line).and_then(|c| {
                c.get(1)
                    .map(|m| (m.as_str().to_string(), m.start(), m.end()))
            })
        }
        Language::Python => PY_PRIV_DEF_RE.captures(raw_line).and_then(|c| {
            c.get(1)
                .map(|m| (m.as_str().to_string(), m.start(), m.end()))
        }),
        Language::JavaScript | Language::TypeScript if flags.js_has_module_exports => {
            if trimmed.starts_with("export ") {
                None
            } else {
                JS_UNEXPORTED_FN_RE.captures(raw_line).and_then(|c| {
                    c.get(1)
                        .map(|m| (m.as_str().to_string(), m.start(), m.end()))
                })
            }
        }
        Language::Java | Language::CSharp | Language::Php | Language::Kotlin | Language::Swift => {
            if trimmed.contains(" override ") || trimmed.starts_with("override ") {
                None
            } else {
                OOP_PRIV_METHOD_RE.captures(raw_line).and_then(|c| {
                    c.get(1)
                        .map(|m| (m.as_str().to_string(), m.start(), m.end()))
                })
            }
        }
        Language::Go => GO_UNEXPORTED_FN_RE.captures(raw_line).and_then(|c| {
            c.get(1)
                .map(|m| (m.as_str().to_string(), m.start(), m.end()))
        }),
        Language::Ruby if flags.ruby_in_private => RUBY_DEF_RE.captures(raw_line).and_then(|c| {
            c.get(1)
                .map(|m| (m.as_str().to_string(), m.start(), m.end()))
        }),
        _ => None,
    };

    let (name, start, end) = name_opt?;
    if is_ignored_dead_fn_name(&name) {
        return None;
    }
    Some((name, start + 1, end + 1))
}

fn collect_line_refs(
    line: &str,
    token_counts: &mut HashMap<String, usize>,
    referenced_stems: &mut HashSet<String>,
    referenced_filenames: &mut HashSet<String>,
) {
    for cap in IDENT_RE.captures_iter(line) {
        if let Some(m) = cap.get(1) {
            *token_counts.entry(m.as_str().to_string()).or_insert(0) += 1;
        }
    }
    for m in ASSET_TOKEN_RE.find_iter(line) {
        let raw = m.as_str().replace('\\', "/").to_ascii_lowercase();
        if let Some(fname) = raw.rsplit('/').next() {
            referenced_filenames.insert(fname.to_string());
            if let Some((stem, _)) = fname.rsplit_once('.') {
                if stem.len() >= 2 {
                    referenced_stems.insert(stem.to_string());
                }
            }
        }
    }
    for cap in MODULE_PATH_RE.captures_iter(line) {
        if let Some(s) = cap.get(1).or_else(|| cap.get(2)).or_else(|| cap.get(3)) {
            let clean = s.as_str().trim().replace('\\', "/").to_ascii_lowercase();
            let last_seg = clean.rsplit(['/', '.']).next().unwrap_or(&clean);
            if !last_seg.is_empty() {
                referenced_filenames.insert(last_seg.to_string());
                let stem = last_seg
                    .rsplit_once('.')
                    .map(|(st, _)| st)
                    .unwrap_or(last_seg);
                if stem.len() >= 2 {
                    referenced_stems.insert(stem.to_string());
                }
            }
        }
    }
}

/// Summarizes a single source file into cacheable symbol counts, module refs, and private function defs.
pub fn summarize_dead_code_file(
    path: &Path,
    language: Language,
    source: &str,
) -> DeadCodeFileSummary {
    let lines: Vec<&str> = source.lines().collect();
    let skip_defs = is_test_or_entrypoint_path(path);
    let mut private_fn_defs = Vec::new();
    let mut token_counts: HashMap<String, usize> = HashMap::new();
    let mut referenced_stems = HashSet::new();
    let mut referenced_filenames = HashSet::new();

    let js_has_module_exports = matches!(language, Language::JavaScript | Language::TypeScript)
        && (source.contains("export ") || source.contains("module.exports"));

    let mut in_rust_cfg_test = false;
    let mut rust_impl_trait_depth: Option<usize> = None;
    let mut brace_depth: usize = 0;
    let mut ruby_in_private = false;
    let mut py_class_depth = false;

    for (idx, &raw_line) in lines.iter().enumerate() {
        let trimmed = raw_line.trim();
        let line_num = idx + 1;

        if trimmed == "#[cfg(test)]" {
            in_rust_cfg_test = true;
        }
        collect_line_refs(
            raw_line,
            &mut token_counts,
            &mut referenced_stems,
            &mut referenced_filenames,
        );

        if trimmed.is_empty()
            || trimmed.starts_with("//")
            || (matches!(language, Language::Python | Language::Ruby | Language::Php)
                && trimmed.starts_with('#'))
        {
            continue;
        }

        if language == Language::Ruby {
            if trimmed == "private" {
                ruby_in_private = true;
                continue;
            } else if trimmed == "public" || trimmed == "protected" {
                ruby_in_private = false;
                continue;
            }
        }

        if language == Language::Python {
            if trimmed.starts_with("class ") {
                py_class_depth = true;
            } else if !raw_line.starts_with(' ') && !raw_line.starts_with('\t') {
                py_class_depth = false;
            }
        }

        if language == Language::Rust
            && rust_impl_trait_depth.is_none()
            && ((trimmed.starts_with("impl") && trimmed.contains(" for "))
                || trimmed.starts_with("pub trait ")
                || trimmed.starts_with("trait "))
        {
            let opens = trimmed.chars().filter(|&c| c == '{').count();
            if opens > 0 {
                rust_impl_trait_depth = Some(brace_depth + opens);
            }
        }

        let allow_def_here = !skip_defs
            && !in_rust_cfg_test
            && !(language == Language::Python && py_class_depth)
            && !has_inline_suppression(&lines, line_num, "GSF-09");

        if allow_def_here {
            let flags = FnParseFlags {
                in_rust_impl_trait: rust_impl_trait_depth.is_some(),
                ruby_in_private,
                js_has_module_exports,
            };
            if let Some((fn_name, col, end_col)) =
                extract_private_fn_def(&lines, idx, raw_line, language, flags)
            {
                if !private_fn_defs
                    .iter()
                    .any(|d: &PrivateFnDef| d.name == fn_name)
                {
                    private_fn_defs.push(PrivateFnDef {
                        name: fn_name,
                        file: path.to_path_buf(),
                        language,
                        line: line_num,
                        col,
                        end_col,
                        snippet: trimmed.to_string(),
                    });
                }
            }
        }

        if language == Language::Rust {
            let opens = trimmed.chars().filter(|&c| c == '{').count();
            let closes = trimmed.chars().filter(|&c| c == '}').count();
            brace_depth = (brace_depth + opens).saturating_sub(closes);
            if let Some(d) = rust_impl_trait_depth {
                if brace_depth < d {
                    rust_impl_trait_depth = None;
                }
            }
        }
    }

    DeadCodeFileSummary {
        file: path.to_path_buf(),
        language,
        private_fn_defs,
        token_counts,
        referenced_stems,
        referenced_filenames,
    }
}

fn is_static_asset_path(path: &Path) -> Option<Language> {
    let ext = path.extension()?.to_str()?.to_ascii_lowercase();
    match ext.as_str() {
        "png" | "jpg" | "jpeg" | "gif" | "webp" | "avif" | "bmp" | "ico" | "mp4" | "mov"
        | "webm" | "mkv" | "avi" | "mp3" | "wav" | "woff" | "woff2" | "ttf" | "otf" | "eot"
        | "wasm" | "pdf" => Some(Language::Html),
        "svg" => {
            let lower = path
                .to_string_lossy()
                .replace('\\', "/")
                .to_ascii_lowercase();
            if lower.contains("/assets/")
                || lower.contains("/public/")
                || lower.contains("/static/")
                || lower.contains("/media/")
                || lower.contains("/images/")
                || lower.contains("/img/")
                || lower.contains("/icons/")
            {
                Some(Language::Xml)
            } else {
                None
            }
        }
        _ => None,
    }
}

/// Walks workspace non-code manifests/docs and static media files to support `WSG-3.9` asset pruning.
pub fn scan_workspace_assets_and_doc_refs(
    root: &Path,
    respect_ignore: bool,
    filter: &ScanFilter,
) -> (Vec<StaticAssetCandidate>, HashSet<String>, HashSet<String>) {
    if !root.is_dir() {
        return (Vec::new(), HashSet::new(), HashSet::new());
    }

    let mut assets = Vec::new();
    let mut doc_files = Vec::new();
    let ignore_paths = filter.ignore.clone();
    let mut builder = WalkBuilder::new(root);
    builder
        .standard_filters(respect_ignore)
        .filter_entry(move |entry| {
            let name = entry.file_name().to_string_lossy();
            if entry.file_type().is_some_and(|ft| ft.is_dir())
                && matches!(
                    name.as_ref(),
                    "node_modules"
                        | "target"
                        | ".git"
                        | ".svn"
                        | ".hg"
                        | ".venv"
                        | "venv"
                        | "__pycache__"
                        | "dist"
                        | "build"
                        | ".gradle"
                        | "vendor"
                        | ".idea"
                        | ".vscode"
                )
            {
                return false;
            }
            !ignore_paths.is_path_ignored(entry.path())
        });

    for entry in builder.build().flatten() {
        if !entry.file_type().is_some_and(|ft| ft.is_file()) {
            continue;
        }
        let path = entry.path().to_path_buf();
        if let Some(asset_lang) = is_static_asset_path(&path) {
            if !filter.matches_language(asset_lang) {
                continue;
            }
            let size = entry.metadata().map(|m| m.len()).unwrap_or(0);
            if size < ASSET_MIN_BYTES {
                continue;
            }
            let fname = path
                .file_name()
                .and_then(|n| n.to_str())
                .unwrap_or("")
                .to_ascii_lowercase();
            let stem = path
                .file_stem()
                .and_then(|n| n.to_str())
                .unwrap_or("")
                .to_ascii_lowercase();
            if !fname.is_empty() {
                assets.push(StaticAssetCandidate {
                    path,
                    file_name_lower: fname,
                    stem_lower: stem,
                    size_bytes: size,
                    language: asset_lang,
                });
            }
            continue;
        }

        if Language::from_path(&path).is_none() {
            let ext = path
                .extension()
                .and_then(|e| e.to_str())
                .unwrap_or("")
                .to_ascii_lowercase();
            let fname = path
                .file_name()
                .and_then(|n| n.to_str())
                .unwrap_or("")
                .to_ascii_lowercase();
            if matches!(
                ext.as_str(),
                "md" | "markdown" | "json" | "toml" | "txt" | "vue" | "svelte" | "astro" | "mdx"
            ) || matches!(fname.as_str(), "makefile" | "gemfile" | "rakefile")
            {
                let size = entry.metadata().map(|m| m.len()).unwrap_or(0);
                if size <= 512 * 1024 {
                    doc_files.push(path);
                }
            }
        }
    }

    let mut extra_stems = HashSet::new();
    let mut extra_fnames = HashSet::new();
    let per_doc_refs: Vec<(HashSet<String>, HashSet<String>)> = doc_files
        .par_iter()
        .filter_map(|doc| {
            let raw = fs::read_to_string(doc).ok()?;
            let mut stems = HashSet::new();
            let mut fnames = HashSet::new();
            let mut tokens = HashMap::new();
            for line in raw.lines() {
                collect_line_refs(line, &mut tokens, &mut stems, &mut fnames);
            }
            for (tok, _) in tokens {
                stems.insert(tok.to_ascii_lowercase());
            }
            Some((stems, fnames))
        })
        .collect();
    for (stems, fnames) in per_doc_refs {
        extra_stems.extend(stems);
        extra_fnames.extend(fnames);
    }

    (assets, extra_stems, extra_fnames)
}

fn make_issue(
    rule_id: &str,
    lang: Language,
    file: PathBuf,
    span: (usize, usize, usize),
    snippet: String,
    message: String,
) -> Option<Issue> {
    let (line, col, end_col) = span;
    let meta = registry::find_rule_for_lang(rule_id, lang)?;
    Some(Issue {
        rule_id: meta.id.to_string(),
        creedengo_id: meta.creedengo_id.to_string(),
        title: meta.title.to_string(),
        source: meta.source,
        category: meta.category,
        status: meta.status,
        severity: meta.severity,
        language: lang,
        file,
        line: line.max(1),
        column: col.max(1),
        end_column: end_col.max(col + 1),
        snippet,
        message,
        impact: meta.impact.to_string(),
        recommendation: meta.recommendation.to_string(),
        remediation_cost: meta.remediation_cost.to_string(),
        remediation_minutes: meta.remediation_minutes,
        tags: meta.tags.iter().map(|t| (*t).to_string()).collect(),
        pr_number: meta.pr_number,
        source_ref: meta.source_ref.to_string(),
    })
}

/// Resolves project-wide dead functions (`GSF-09`), orphan modules (`GMT-04`), and unreferenced assets (`WSG-3.9`).
pub fn resolve_project_dead_code_issues(
    summaries: &[DeadCodeFileSummary],
    assets: &[StaticAssetCandidate],
    doc_stems: &HashSet<String>,
    doc_fnames: &HashSet<String>,
    filter: &ScanFilter,
) -> Vec<Issue> {
    if summaries.is_empty() && assets.is_empty() {
        return Vec::new();
    }

    let mut global_tokens: HashMap<String, usize> = HashMap::new();
    let mut global_stems: HashSet<String> = doc_stems.clone();
    let mut global_fnames: HashSet<String> = doc_fnames.clone();
    let mut lang_file_counts: HashMap<Language, usize> = HashMap::new();

    for s in summaries {
        *lang_file_counts.entry(s.language).or_insert(0) += 1;
        for (tok, cnt) in &s.token_counts {
            *global_tokens.entry(tok.clone()).or_insert(0) += *cnt;
            global_stems.insert(tok.to_ascii_lowercase());
        }
        for st in &s.referenced_stems {
            global_stems.insert(st.clone());
        }
        for fnm in &s.referenced_filenames {
            global_fnames.insert(fnm.clone());
        }
    }

    let mut issues = Vec::new();

    // 1. GSF-09: Private/internal helper functions with zero project-wide callers/references
    for s in summaries {
        let Some(meta) = registry::find_rule_for_lang("GSF-09", s.language) else {
            continue;
        };
        if !filter.matches_rule(meta, s.language)
            || filter.ignore.is_rule_ignored(meta.id, meta.title)
        {
            continue;
        }
        for def in &s.private_fn_defs {
            let refs = global_tokens.get(&def.name).copied().unwrap_or(0);
            if refs <= 1 {
                if let Some(issue) = make_issue(
                    "GSF-09",
                    def.language,
                    def.file.clone(),
                    (def.line, def.col, def.end_col),
                    def.snippet.clone(),
                    format!(
                        "Unused private/internal function `{}` has zero references across scanned codebase",
                        def.name
                    ),
                ) {
                    issues.push(issue);
                }
            }
        }
    }

    // 2. GMT-04: Orphan source modules (only when a multi-file repo >= 3 source files exists)
    if summaries.len() >= 3 {
        let mut import_stems_only: HashSet<String> = doc_stems.clone();
        let mut import_fnames_only: HashSet<String> = doc_fnames.clone();
        // Exclude a module's own tokens by counting imports vs total: check stems referenced by *any* other file
        // One owner or multiple owners is sufficient. Avoid allocating a set
        // per token and retaining every file index for common identifiers.
        let mut stem_referencing_files: HashMap<String, Option<usize>> = HashMap::new();
        let mut remember = |stem: String, idx: usize| {
            stem_referencing_files
                .entry(stem)
                .and_modify(|first| {
                    if *first != Some(idx) {
                        *first = None
                    }
                })
                .or_insert(Some(idx));
        };
        for (idx, s) in summaries.iter().enumerate() {
            for st in &s.referenced_stems {
                import_stems_only.insert(st.clone());
                remember(st.clone(), idx);
            }
            for fnm in &s.referenced_filenames {
                import_fnames_only.insert(fnm.clone());
            }
            for tok in s.token_counts.keys() {
                remember(tok.to_ascii_lowercase(), idx);
            }
        }

        for (idx, s) in summaries.iter().enumerate() {
            if !matches!(
                s.language,
                Language::JavaScript
                    | Language::TypeScript
                    | Language::Python
                    | Language::Rust
                    | Language::Go
                    | Language::Ruby
                    | Language::Php
            ) {
                continue;
            }
            if lang_file_counts.get(&s.language).copied().unwrap_or(0) < 3 {
                continue;
            }
            if is_test_or_entrypoint_path(&s.file) {
                continue;
            }
            let Some(meta) = registry::find_rule_for_lang("GMT-04", s.language) else {
                continue;
            };
            if !filter.matches_rule(meta, s.language)
                || filter.ignore.is_rule_ignored(meta.id, meta.title)
            {
                continue;
            }
            let stem = s
                .file
                .file_stem()
                .and_then(|n| n.to_str())
                .unwrap_or("")
                .to_ascii_lowercase();
            let fname = s
                .file
                .file_name()
                .and_then(|n| n.to_str())
                .unwrap_or("")
                .to_ascii_lowercase();
            if stem.is_empty() {
                continue;
            }
            let referenced_by_other = stem_referencing_files
                .get(&stem)
                .is_some_and(|first| *first != Some(idx))
                || doc_stems.contains(&stem)
                || import_fnames_only.contains(&fname);

            if !referenced_by_other && !import_stems_only.contains(&stem) {
                if let Some(issue) = make_issue(
                    "GMT-04",
                    s.language,
                    s.file.clone(),
                    (1, 1, 2),
                    String::new(),
                    format!(
                        "Orphan source module `{}` is never imported or referenced by another module",
                        fname
                    ),
                ) {
                    issues.push(issue);
                }
            }
        }
    }

    // 3. WSG-3.9: Unreferenced static media / font / binary assets
    for asset in assets {
        let Some(meta) = registry::find_rule_for_lang("WSG-3.9", asset.language) else {
            continue;
        };
        if !filter.matches_rule(meta, asset.language)
            || filter.ignore.is_rule_ignored(meta.id, meta.title)
        {
            continue;
        }
        let is_used = global_fnames.contains(&asset.file_name_lower)
            || global_stems.contains(&asset.file_name_lower)
            || (!asset.stem_lower.is_empty()
                && asset.stem_lower.len() >= 4
                && global_fnames
                    .iter()
                    .any(|f| f == &asset.stem_lower || f == &asset.file_name_lower));
        if !is_used {
            let kb = (asset.size_bytes as f64) / 1024.0;
            if let Some(issue) = make_issue(
                "WSG-3.9",
                asset.language,
                asset.path.clone(),
                (1, 1, 2),
                String::new(),
                format!(
                    "Unreferenced static asset `{}` ({kb:.1} KB) has no references across source, HTML, CSS, or manifests",
                    asset.file_name_lower
                ),
            ) {
                issues.push(issue);
            }
        }
    }

    issues
}

#[cfg(test)]
mod tests {
    use super::*;
    use tempfile::TempDir;

    #[test]
    fn detects_unused_private_fn_orphan_module_and_unused_asset_without_false_positives() {
        let tmp = TempDir::new().unwrap();
        let root = tmp.path();
        fs::create_dir_all(root.join("assets")).unwrap();

        let used_ts = root.join("helpers.ts");
        let index_ts = root.join("index.ts");
        let orphan_ts = root.join("legacy_dead_module.ts");

        // `usedInternal` is called; `deadInternalHelper` has zero references; `publicHelper` is exported
        fs::write(
            &used_ts,
            "export function publicHelper(x: number) { return usedInternal(x); }\n\
             function usedInternal(n: number) { return n + 1; }\n\
             function deadInternalHelper(z: number) { return z * 99; }\n",
        )
        .unwrap();
        fs::write(
            &index_ts,
            "import { publicHelper } from './helpers';\nconsole.log(publicHelper(1));\n",
        )
        .unwrap();
        fs::write(
            &orphan_ts,
            "export function forgottenLegacyFn() { return 42; }\n",
        )
        .unwrap();
        // Used HTML pointing to used-logo.webp, while unused-font.woff2 is unreferenced
        fs::write(
            root.join("index.html"),
            "<html><body><img src=\"assets/used-logo.webp\" loading=\"lazy\"></body></html>\n",
        )
        .unwrap();
        fs::write(root.join("assets/used-logo.webp"), vec![1u8; 1024]).unwrap();
        fs::write(root.join("assets/unused-font.woff2"), vec![2u8; 4096]).unwrap();

        let summaries = vec![
            summarize_dead_code_file(
                &used_ts,
                Language::TypeScript,
                &fs::read_to_string(&used_ts).unwrap(),
            ),
            summarize_dead_code_file(
                &index_ts,
                Language::TypeScript,
                &fs::read_to_string(&index_ts).unwrap(),
            ),
            summarize_dead_code_file(
                &orphan_ts,
                Language::TypeScript,
                &fs::read_to_string(&orphan_ts).unwrap(),
            ),
            summarize_dead_code_file(
                &root.join("index.html"),
                Language::Html,
                &fs::read_to_string(root.join("index.html")).unwrap(),
            ),
        ];

        let (assets, doc_stems, doc_fnames) =
            scan_workspace_assets_and_doc_refs(root, true, &ScanFilter::default());
        assert_eq!(assets.len(), 2);

        let issues = resolve_project_dead_code_issues(
            &summaries,
            &assets,
            &doc_stems,
            &doc_fnames,
            &ScanFilter::default(),
        );
        let ids: Vec<(&str, &str)> = issues
            .iter()
            .map(|i| (i.rule_id.as_str(), i.message.as_str()))
            .collect();
        assert!(
            ids.iter()
                .any(|(r, m)| *r == "GSF-09" && m.contains("deadInternalHelper")),
            "Missing GSF-09 dead fn in {ids:#?}"
        );
        assert!(
            !ids.iter()
                .any(|(_, m)| m.contains("usedInternal") || m.contains("publicHelper")),
            "False positive on live/exported function in {ids:#?}"
        );
        assert!(
            ids.iter()
                .any(|(r, m)| *r == "GMT-04" && m.contains("legacy_dead_module.ts")),
            "Missing GMT-04 orphan module in {ids:#?}"
        );
        assert!(
            !ids.iter()
                .any(|(r, m)| *r == "GMT-04" && m.contains("helpers.ts")),
            "False positive GMT-04 on imported helpers.ts in {ids:#?}"
        );
        assert!(
            ids.iter()
                .any(|(r, m)| *r == "WSG-3.9" && m.contains("unused-font.woff2")),
            "Missing WSG-3.9 unreferenced asset in {ids:#?}"
        );
        assert!(
            !ids.iter().any(|(_, m)| m.contains("used-logo.webp")),
            "False positive WSG-3.9 on used asset in {ids:#?}"
        );
    }
}
