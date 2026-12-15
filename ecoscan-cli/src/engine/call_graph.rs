//! Cross-file Call-Graph N+1 & external I/O sink detector (`CALLGRAPH-N1`).
//! Tracks: `(File A loop -> helper_fn())` -> `(File B defines helper_fn() -> DB / HTTP / AI I/O)`.

use crate::config::ScanFilter;
use crate::engine::common::{has_inline_suppression, AnalysisContext};
use crate::model::{Issue, Language};
use crate::registry;
use regex::Regex;
use serde::{Deserialize, Serialize};
use std::collections::{HashMap, HashSet};
use std::path::{Path, PathBuf};
use std::sync::LazyLock;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum IoSinkKind {
    Database,
    Http,
    AiModel,
}

impl IoSinkKind {
    pub fn label(self) -> &'static str {
        match self {
            IoSinkKind::Database => "Database / SQL query",
            IoSinkKind::Http => "HTTP network request",
            IoSinkKind::AiModel => "AI / LLM API call",
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct FunctionSinkDef {
    pub fn_name: String,
    pub file: PathBuf,
    pub language: Language,
    pub line: usize,
    pub sink_kind: IoSinkKind,
    pub hops: usize,
    pub via_chain: Vec<String>,
    pub root_file: PathBuf,
    pub root_line: usize,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct FnCallEdge {
    pub caller_fn: String,
    pub callee_fn: String,
    pub file: PathBuf,
    pub language: Language,
    pub line: usize,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct LoopCallSite {
    pub fn_name: String,
    pub file: PathBuf,
    pub language: Language,
    pub line: usize,
    pub column: usize,
    pub end_column: usize,
    pub snippet: String,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct FileCallSummary {
    pub defs: Vec<FunctionSinkDef>,
    pub edges: Vec<FnCallEdge>,
    pub loop_calls: Vec<LoopCallSite>,
}

static FN_DEF_RE: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(r"(?m)^\s*(?:(?:async|pub|public|private|protected|internal|export|static)\s+)*(?:def|fn|function|func)\s+([a-zA-Z_][a-zA-Z0-9_]{3,})\s*\(")
        .unwrap()
});
static METHOD_DEF_JAVA_CS_RE: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(r"^\s*(?:public|private|protected|internal|static|async|virtual|override)\s+[A-Za-z0-9_<>\[\],\s]+\s+([a-zA-Z_][a-zA-Z0-9_]{3,})\s*\([^;]*$")
        .unwrap()
});
static JS_CONST_FN_RE: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(r"^\s*(?:export\s+)?const\s+([a-zA-Z_][a-zA-Z0-9_]{3,})\s*=\s*(?:async\s*)?(?:\([^)]*\)|[a-zA-Z_][a-zA-Z0-9_]*)\s*=>")
        .unwrap()
});
static CALL_SITE_RE: LazyLock<Regex> =
    LazyLock::new(|| Regex::new(r"(?:\.|::|\b)([a-zA-Z_][a-zA-Z0-9_]{3,})\s*\(").unwrap());
static LOOP_HEADER_RE: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(
        r"\b(?:for|while|loop)\b|\.(?:forEach|each|map|flatMap|each_with_index)\s*(?:\(|do\b|\{)",
    )
    .unwrap()
});

static DB_SINK_RE: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(r"(?i)(?:\b(?:executeQuery|executeUpdate|createQuery|findById|findAllBy|exec_query)\b|\.(?:query|query_map|query_row|execute|fetchall|fetchone|fetch_all|fetch_one|find_by|where)\s*\(|SELECT\s+.+\s+FROM\b)")
        .unwrap()
});
static SQL_LITERAL_SINK_RE: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(r#"(?i)^\s*(?:SELECT\s+.+\s+FROM|DELETE\s+FROM|UPDATE\s+[a-zA-Z0-9_.`"]+\s+SET|INSERT\s+INTO)\b"#)
        .unwrap()
});
static HTTP_SINK_RE: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(r"\b(?:requests\.(?:get|post|put|delete|request)|httpx\.(?:get|post|put)|urllib\.request|restTemplate\.|webClient\.|httpClient\.|HttpClient\.|http\.(?:Get|Post|Do)|Net::HTTP\.|HTTParty\.|Faraday\.|fetch\s*\(|axios\.(?:get|post|put))")
        .unwrap()
});
static AI_SINK_RE: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(r"\b(?:openai\.(?:chat|completions|responses)|chat\.completions\.create|anthropic\.messages|genai\.|GenerativeModel|llm\.invoke)\b")
        .unwrap()
});

fn ecosystem_compatible(caller: Language, callee: Language) -> bool {
    if caller == callee {
        return true;
    }
    matches!(
        (caller, callee),
        (Language::JavaScript, Language::TypeScript)
            | (Language::TypeScript, Language::JavaScript)
            | (Language::Java, Language::Kotlin)
            | (Language::Kotlin, Language::Java)
    )
}

// A Rust receiver method cannot be resolved to an unrelated free function
// by its last identifier. Retain free and module-qualified function calls.
fn unresolved_method(lang: Language, code: &str, start: usize) -> bool {
    lang == Language::Rust && code[..start].trim_end().ends_with('.')
}

fn is_ignored_helper_name(name: &str) -> bool {
    matches!(
        name,
        "main"
            | "init"
            | "test"
            | "print"
            | "println"
            | "format"
            | "parse"
            | "len"
            | "size"
            | "close"
            | "open"
            | "read"
            | "write"
            | "push"
            | "append"
            | "clone"
            | "to_string"
            | "iter"
            | "into_iter"
            | "unwrap"
            | "expect"
            | "filter"
            | "collect"
            | "contains"
            | "starts_with"
            | "ends_with"
            | "trim"
            | "split"
            | "join"
            | "replace"
            | "where"
            | "select"
            | "execute"
            | "query"
            | "fetch"
            | "find"
            | "sleep"
            | "require"
            | "import"
            | "return"
            | "while"
            | "catch"
            | "switch"
    )
}

fn detect_sink_kind(body_line: &str) -> Option<IoSinkKind> {
    if AI_SINK_RE.is_match(body_line) {
        Some(IoSinkKind::AiModel)
    } else if HTTP_SINK_RE.is_match(body_line) {
        Some(IoSinkKind::Http)
    } else if DB_SINK_RE.is_match(body_line) {
        Some(IoSinkKind::Database)
    } else {
        None
    }
}

fn extract_fn_def_name(trimmed: &str, lang: Language) -> Option<String> {
    if let Some(cap) = FN_DEF_RE.captures(trimmed) {
        return Some(cap.get(1)?.as_str().to_string());
    }
    if matches!(lang, Language::JavaScript | Language::TypeScript) {
        if let Some(cap) = JS_CONST_FN_RE.captures(trimmed) {
            return Some(cap.get(1)?.as_str().to_string());
        }
    }
    if matches!(lang, Language::Java | Language::CSharp) {
        if let Some(cap) = METHOD_DEF_JAVA_CS_RE.captures(trimmed) {
            let name = cap.get(1)?.as_str();
            if !is_ignored_helper_name(name) {
                return Some(name.to_string());
            }
        }
    }
    None
}

fn mask_code_for_call_graph(
    source: &str,
    lang: Language,
) -> (Vec<String>, HashMap<usize, Vec<String>>) {
    let bytes = source.as_bytes();
    let len = bytes.len();
    let mut out = vec![b' '; len];
    let mut line_strings: HashMap<usize, Vec<String>> = HashMap::new();
    let hash_comments = matches!(lang, Language::Python | Language::Ruby | Language::Php);
    let triple_quotes = matches!(lang, Language::Python | Language::Kotlin | Language::Dart);
    let is_rust = lang == Language::Rust;

    let mut i = 0usize;
    let mut line = 1usize;

    while i < len {
        let b = bytes[i];
        if b == b'\n' {
            out[i] = b'\n';
            line += 1;
            i += 1;
            continue;
        }
        if b == b'/' && i + 1 < len && bytes[i + 1] == b'/' {
            while i < len && bytes[i] != b'\n' {
                i += 1;
            }
            continue;
        }
        if hash_comments && b == b'#' {
            while i < len && bytes[i] != b'\n' {
                i += 1;
            }
            continue;
        }
        if b == b'/' && i + 1 < len && bytes[i + 1] == b'*' {
            i += 2;
            while i < len {
                if bytes[i] == b'\n' {
                    out[i] = b'\n';
                    line += 1;
                } else if bytes[i] == b'*' && i + 1 < len && bytes[i + 1] == b'/' {
                    i += 2;
                    break;
                }
                i += 1;
            }
            continue;
        }
        // Rust raw strings: r"..." or r#"..."#
        if is_rust
            && b == b'r'
            && (i == 0 || (!bytes[i - 1].is_ascii_alphanumeric() && bytes[i - 1] != b'_'))
        {
            let mut hashes = 0usize;
            while i + 1 + hashes < len && bytes[i + 1 + hashes] == b'#' {
                hashes += 1;
            }
            if i + 1 + hashes < len && bytes[i + 1 + hashes] == b'"' {
                i += 2 + hashes;
                while i < len {
                    if bytes[i] == b'\n' {
                        out[i] = b'\n';
                        line += 1;
                        i += 1;
                        continue;
                    }
                    if bytes[i] == b'"'
                        && i + hashes < len
                        && bytes[i + 1..=i + hashes].iter().all(|&c| c == b'#')
                    {
                        i += 1 + hashes;
                        break;
                    }
                    i += 1;
                }
                continue;
            }
        }
        // Triple-quoted strings """..."""
        if triple_quotes && b == b'"' && i + 2 < len && bytes[i + 1] == b'"' && bytes[i + 2] == b'"'
        {
            let start_line = line;
            out[i] = b'"';
            i += 3;
            let content_start = i;
            while i < len {
                if bytes[i] == b'\n' {
                    out[i] = b'\n';
                    line += 1;
                    i += 1;
                    continue;
                }
                if bytes[i] == b'"' && i + 2 < len && bytes[i + 1] == b'"' && bytes[i + 2] == b'"' {
                    let lit = &source[content_start..i];
                    if start_line == line {
                        line_strings
                            .entry(start_line)
                            .or_default()
                            .push(lit.to_string());
                    }
                    out[i] = b'"';
                    i += 3;
                    break;
                }
                i += 1;
            }
            continue;
        }
        // Rust lifetime check vs char literal ('a vs 'x' / '\n')
        if is_rust && b == b'\'' {
            let is_char_lit = (i + 2 < len && bytes[i + 1] != b'\'' && bytes[i + 2] == b'\'')
                || (i + 3 < len && bytes[i + 1] == b'\\' && bytes[i + 3] == b'\'');
            if !is_char_lit {
                out[i] = b;
                i += 1;
                continue;
            }
        }
        // Quoted strings: ", ', `
        if b == b'"' || b == b'\'' || b == b'`' {
            let quote = b;
            let start_line = line;
            out[i] = quote;
            i += 1;
            let content_start = i;
            while i < len {
                let c = bytes[i];
                if c == b'\\' && i + 1 < len {
                    i += 2;
                    continue;
                }
                if c == b'\n' {
                    out[i] = b'\n';
                    if quote == b'`' {
                        line += 1;
                        i += 1;
                        continue;
                    }
                    break;
                }
                if c == quote {
                    if start_line == line {
                        line_strings
                            .entry(start_line)
                            .or_default()
                            .push(source[content_start..i].to_string());
                    }
                    out[i] = quote;
                    i += 1;
                    break;
                }
                i += 1;
            }
            continue;
        }
        out[i] = b;
        i += 1;
    }

    let masked = String::from_utf8_lossy(&out).into_owned();
    let code_lines = masked.split('\n').map(ToString::to_string).collect();
    (code_lines, line_strings)
}

fn detect_sql_literal_sink(strings: Option<&Vec<String>>) -> Option<IoSinkKind> {
    let list = strings?;
    for lit in list {
        if lit.contains("\\s") || lit.contains("\\b") || lit.contains("(?") {
            continue;
        }
        if SQL_LITERAL_SINK_RE.is_match(lit) {
            return Some(IoSinkKind::Database);
        }
    }
    None
}

/// Extracts function/method sink definitions and loop invocation sites from one source file.
pub fn summarize_file(path: &Path, lang: Language, source: &str) -> FileCallSummary {
    if !matches!(
        lang,
        Language::Java
            | Language::Python
            | Language::JavaScript
            | Language::TypeScript
            | Language::Php
            | Language::CSharp
            | Language::Go
            | Language::Ruby
            | Language::Kotlin
            | Language::Dart
            | Language::Rust
    ) {
        return FileCallSummary::default();
    }

    let raw_lines: Vec<&str> = source.lines().collect();
    let (code_lines, line_strings) = mask_code_for_call_graph(source, lang);
    // Function-valued parameters shadow same-named helpers from other modules.
    static CALLBACK: LazyLock<Regex> = LazyLock::new(|| {
        Regex::new(r"\b(\w+)\s*:\s*(?:(?:impl|dyn)\s+)?(?:Fn(?:Mut|Once)?|fn)\s*\(").unwrap()
    });
    // A package import already has a binding. Do not infer a local helper
    // from its spelling, even through a multi-hop call chain.
    static PACKAGE_IMPORT: LazyLock<Regex> = LazyLock::new(|| {
        Regex::new(r#"(?m)^\s*import\s+(?:([\w$]+)\s*,?\s*)?(?:\{([^{}]*)\}\s*)?from\s*['"](?:node:|[a-zA-Z0-9@])"#).unwrap()
    });
    let mut bound: HashSet<_> = if lang == Language::Rust {
        CALLBACK
            .captures_iter(source)
            .map(|c| c.get(1).unwrap().as_str())
            .collect()
    } else {
        HashSet::new()
    };
    if matches!(lang, Language::JavaScript | Language::TypeScript) {
        for captures in PACKAGE_IMPORT.captures_iter(source) {
            if let Some(default) = captures.get(1) {
                bound.insert(default.as_str());
            }
            if let Some(named) = captures.get(2) {
                bound.extend(
                    named
                        .as_str()
                        .split(',')
                        .filter_map(|part| part.split_whitespace().last()),
                );
            }
        }
    }
    let mut summary = FileCallSummary::default();
    let mut active_fn: Option<(String, usize, usize, isize)> = None;
    let mut loop_brace_depth: usize = 0;
    let mut brace_depth: usize = 0;
    let mut py_loop_indent: Option<usize> = None;

    for (idx, &raw_line) in raw_lines.iter().enumerate() {
        let raw_trimmed = raw_line.trim();
        if raw_trimmed == "#[cfg(test)]" {
            break;
        }
        let code_line = code_lines.get(idx).map(String::as_str).unwrap_or("");
        let trimmed = code_line.trim();
        let line_num = idx + 1;
        let indent = raw_line.len() - raw_line.trim_start().len();

        // Maintain Python/Ruby indent loop state even on blank/comment lines
        if matches!(lang, Language::Python | Language::Ruby) && !raw_trimmed.starts_with('#') {
            if let Some(li) = py_loop_indent {
                if !trimmed.is_empty()
                    && indent <= li
                    && !trimmed.starts_with("else")
                    && !trimmed.starts_with("elif")
                {
                    py_loop_indent = None;
                }
            }
            if let Some((ref name, def_line, def_indent, _)) = active_fn {
                if !trimmed.is_empty() && indent <= def_indent && line_num > def_line {
                    let _ = name;
                    active_fn = None;
                }
            }
        }

        if trimmed.is_empty() {
            continue;
        }

        let opens = trimmed.chars().filter(|&c| c == '{').count();
        let closes = trimmed.chars().filter(|&c| c == '}').count();

        if let Some(fn_name) = extract_fn_def_name(trimmed, lang) {
            if !is_ignored_helper_name(&fn_name) {
                active_fn = Some((
                    fn_name,
                    line_num,
                    indent,
                    brace_depth as isize + opens as isize,
                ));
            }
        } else if let Some((ref fn_name, def_line, _, _)) = active_fn {
            if let Some(kind) = detect_sink_kind(trimmed)
                .or_else(|| detect_sql_literal_sink(line_strings.get(&line_num)))
            {
                if !summary
                    .defs
                    .iter()
                    .any(|d| d.fn_name == *fn_name && d.line == def_line)
                {
                    summary.defs.push(FunctionSinkDef {
                        fn_name: fn_name.clone(),
                        file: path.to_path_buf(),
                        language: lang,
                        line: def_line,
                        sink_kind: kind,
                        hops: 0,
                        via_chain: Vec::new(),
                        root_file: path.to_path_buf(),
                        root_line: def_line,
                    });
                }
            }
            for cap in CALL_SITE_RE.captures_iter(trimmed) {
                let Some(m) = cap.get(1) else {
                    continue;
                };
                let callee = m.as_str();
                if bound.contains(callee) || unresolved_method(lang, trimmed, m.start()) {
                    continue;
                }
                if callee != fn_name && !is_ignored_helper_name(callee) {
                    summary.edges.push(FnCallEdge {
                        caller_fn: fn_name.clone(),
                        callee_fn: callee.to_string(),
                        file: path.to_path_buf(),
                        language: lang,
                        line: def_line,
                    });
                }
            }
        }

        let prev_in_loop = match lang {
            Language::Python | Language::Ruby => py_loop_indent.is_some(),
            _ => loop_brace_depth > 0,
        };

        let is_loop_header = !trimmed.starts_with("impl ")
            && !trimmed.starts_with("impl<")
            && !trimmed.contains(" for<")
            // A long-lived worker is not an iteration over rows.
            && !(lang==Language::Rust && trimmed.starts_with("loop") && trimmed[4..].trim_start().starts_with('{'))
            && !(lang == Language::Rust && trimmed.starts_with("while !*") && trimmed.contains(".borrow()"))
            && LOOP_HEADER_RE.is_match(trimmed);
        if is_loop_header {
            if matches!(lang, Language::Python | Language::Ruby) {
                py_loop_indent = Some(indent);
            } else if loop_brace_depth == 0 && opens > 0 {
                loop_brace_depth = brace_depth + opens;
            }
        }

        if prev_in_loop && !is_loop_header {
            for cap in CALL_SITE_RE.captures_iter(trimmed) {
                let Some(m) = cap.get(1) else {
                    continue;
                };
                let callee = m.as_str();
                if bound.contains(callee) || unresolved_method(lang, trimmed, m.start()) {
                    continue;
                }
                if is_ignored_helper_name(callee) {
                    continue;
                }
                if has_inline_suppression(&raw_lines, line_num, "CALLGRAPH-N1") {
                    continue;
                }
                summary.loop_calls.push(LoopCallSite {
                    fn_name: callee.to_string(),
                    file: path.to_path_buf(),
                    language: lang,
                    line: line_num,
                    column: m.start() + 1,
                    end_column: m.end() + 1,
                    snippet: raw_trimmed.to_string(),
                });
            }
        }

        if !matches!(lang, Language::Python | Language::Ruby) {
            brace_depth = (brace_depth + opens).saturating_sub(closes);
            if loop_brace_depth > 0 && brace_depth < loop_brace_depth {
                loop_brace_depth = 0;
            }
            if let Some((_, _, _, fn_entry_depth)) = active_fn {
                if (brace_depth as isize) < fn_entry_depth && closes > 0 {
                    active_fn = None;
                }
            }
        }
    }

    summary
}

fn expand_summary_edges_one_hop(
    edges: &[FnCallEdge],
    hop: usize,
    sinks_by_name: &HashMap<String, Vec<FunctionSinkDef>>,
    best_depth: &mut HashMap<(String, PathBuf), usize>,
    out: &mut Vec<FunctionSinkDef>,
) {
    for edge in edges {
        let caller_key = (edge.caller_fn.clone(), edge.file.clone());
        if best_depth.contains_key(&caller_key) {
            continue;
        }
        let Some(callee_defs) = sinks_by_name.get(edge.callee_fn.as_str()) else {
            continue;
        };
        let mut candidates = callee_defs
            .iter()
            .filter(|d| d.hops == hop - 1 && ecosystem_compatible(edge.language, d.language));
        let Some(callee_target) = candidates.next() else {
            continue;
        };
        if candidates.next().is_some() {
            continue;
        }
        best_depth.insert(caller_key, hop);
        let mut chain = Vec::with_capacity(callee_target.via_chain.len() + 1);
        chain.push(callee_target.fn_name.clone());
        chain.extend(callee_target.via_chain.clone());
        out.push(FunctionSinkDef {
            fn_name: edge.caller_fn.clone(),
            file: edge.file.clone(),
            language: edge.language,
            line: edge.line,
            sink_kind: callee_target.sink_kind,
            hops: hop,
            via_chain: chain,
            root_file: callee_target.root_file.clone(),
            root_line: callee_target.root_line,
        });
    }
}

/// Resolves direct and multi-hop (up to 4 hops) cross-file loop calls into I/O-heavy helpers.
pub fn resolve_cross_file_issues(summaries: &[FileCallSummary], filter: &ScanFilter) -> Vec<Issue> {
    // Resolve each crate independently, including transitive edges.
    let mut groups: HashMap<Option<PathBuf>, Vec<&FileCallSummary>> = HashMap::new();
    for s in summaries {
        let file = s
            .defs
            .first()
            .map(|d| &d.file)
            .or_else(|| s.edges.first().map(|d| &d.file))
            .or_else(|| s.loop_calls.first().map(|d| &d.file));
        let root = file
            .filter(|p| p.extension().is_some_and(|e| e == "rs"))
            .and_then(|p| {
                p.ancestors()
                    .skip(1)
                    .find(|dir| dir.join("Cargo.toml").is_file())
            })
            .map(Path::to_path_buf);
        groups.entry(root).or_default().push(s);
    }
    groups
        .into_values()
        .flat_map(|group| resolve_group(&group, filter))
        .collect()
}
fn resolve_group(summaries: &[&FileCallSummary], filter: &ScanFilter) -> Vec<Issue> {
    let mut sinks_by_name: HashMap<String, Vec<FunctionSinkDef>> = HashMap::new();
    let mut best_depth: HashMap<(String, PathBuf), usize> = HashMap::new();

    for s in summaries {
        for d in &s.defs {
            let key = (d.fn_name.clone(), d.file.clone());
            best_depth.entry(key).or_insert(0);
            sinks_by_name
                .entry(d.fn_name.clone())
                .or_default()
                .push(d.clone());
        }
    }
    if sinks_by_name.is_empty() {
        return Vec::new();
    }

    const MAX_CALLGRAPH_HOPS: usize = 4;
    // Propagate transitive edges up to MAX_CALLGRAPH_HOPS (cycle-safe shortest hop tracking)
    for hop in 1..=MAX_CALLGRAPH_HOPS {
        let mut newly_added: Vec<FunctionSinkDef> = Vec::new();
        for s in summaries {
            expand_summary_edges_one_hop(
                &s.edges,
                hop,
                &sinks_by_name,
                &mut best_depth,
                &mut newly_added,
            );
        }
        if newly_added.is_empty() {
            break;
        }
        for d in newly_added {
            sinks_by_name.entry(d.fn_name.clone()).or_default().push(d);
        }
    }

    let mut issues = Vec::new();
    let mut emitted: HashSet<(PathBuf, usize, String)> = HashSet::new();

    for s in summaries {
        for call in &s.loop_calls {
            let Some(meta) = registry::find_rule_for_lang("CALLGRAPH-N1", call.language) else {
                continue;
            };
            if !filter.matches_rule(meta, call.language)
                || filter.ignore.is_rule_ignored(meta.id, meta.title)
            {
                continue;
            }
            let Some(candidates) = sinks_by_name.get(call.fn_name.as_str()) else {
                continue;
            };
            let mut targets = candidates.iter().filter(|d| {
                d.root_file != call.file && ecosystem_compatible(call.language, d.language)
            });
            let Some(target) = targets.next() else {
                continue;
            };
            if targets.next().is_some() {
                continue;
            }

            let dedup_key = (call.file.clone(), call.line, call.fn_name.clone());
            if !emitted.insert(dedup_key) {
                continue;
            }

            let target_file = target
                .root_file
                .file_name()
                .and_then(|n| n.to_str())
                .unwrap_or("module");

            let msg = if target.via_chain.is_empty() {
                format!(
                    "Loop invokes `{}`() which executes {} in `{}:{}` (cross-file N+1 risk)",
                    call.fn_name,
                    target.sink_kind.label(),
                    target_file,
                    target.root_line
                )
            } else {
                let via = target.via_chain.join("()` -> `");
                format!(
                    "Loop invokes `{}`() -> `{}()` which executes {} in `{}:{}` ({}-hop cross-file N+1 risk)",
                    call.fn_name,
                    via,
                    target.sink_kind.label(),
                    target_file,
                    target.root_line,
                    target.hops + 1
                )
            };

            let mut ctx =
                AnalysisContext::new(&call.file, call.language, &call.snippet, vec![meta]);
            ctx.report("CALLGRAPH-N1", call.line, call.column, call.end_column, msg);
            if let Some(mut issue) = ctx.issues.into_iter().next() {
                issue.line = call.line;
                issue.snippet = call.snippet.clone();
                issues.push(issue);
            }
        }
    }

    issues
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn respects_javascript_import_bindings() {
        let sink = summarize_file(
            Path::new("report.mjs"),
            Language::JavaScript,
            "export function request() {\n return fetch(url);\n}",
        );
        for (module, count) in [("node:https", 0), ("other-package", 0), ("./report.mjs", 1)] {
            let code=format!("import {{ request }} from '{module}';\nfunction check() {{\n for (const row of rows) {{\n request(row);\n }}\n}}");
            let caller = summarize_file(Path::new("check.mjs"), Language::JavaScript, &code);
            assert_eq!(
                resolve_cross_file_issues(&[sink.clone(), caller], &ScanFilter::default()).len(),
                count
            );
        }
    }

    #[test]
    fn separates_crates_and_skips_unresolved_methods() {
        let dir = tempfile::tempdir().unwrap();
        for name in ["cli", "api"] {
            let path = dir.path().join(name);
            std::fs::create_dir(&path).unwrap();
            std::fs::write(path.join("Cargo.toml"), "").unwrap();
        }
        let sink = summarize_file(
            &dir.path().join("api/db.rs"),
            Language::Rust,
            "fn load_records() {\n    sqlx::query(\"SELECT id FROM items\");\n}",
        );
        let caller = |path: &str, receiver: &str| {
            summarize_file(
                &dir.path().join(path),
                Language::Rust,
                &format!(
                    "fn run() {{\n for item in items {{\n  {receiver}load_records();\n }}\n}}"
                ),
            )
        };
        let count =
            |call| resolve_cross_file_issues(&[sink.clone(), call], &ScanFilter::default()).len();
        assert_eq!(count(caller("api/main.rs", "")), 1);
        assert_eq!(count(caller("api/main.rs", "r.")), 0);
        assert_eq!(count(caller("cli/main.rs", "")), 0);
    }

    #[test]
    fn detects_cross_file_loop_into_db_helper() {
        let repo_py = PathBuf::from("src/repo.py");
        let svc_py = PathBuf::from("src/service.py");

        let s1 = summarize_file(
            &repo_py,
            Language::Python,
            "def load_user_orders(user_id):\n    return cursor.execute('SELECT id FROM orders WHERE user_id = %s', (user_id,))\n",
        );
        let s2 = summarize_file(
            &svc_py,
            Language::Python,
            "def export_all(users):\n    for u in users:\n        load_user_orders(u.id)\n",
        );

        let issues = resolve_cross_file_issues(&[s1, s2], &ScanFilter::default());
        assert_eq!(issues.len(), 1);
        assert_eq!(issues[0].rule_id, "CALLGRAPH-N1");
        assert_eq!(issues[0].line, 3);
        assert!(issues[0].message.contains("repo.py:1"));
    }

    #[test]
    fn detects_multi_hop_transitive_call_chain_and_survives_cycles() {
        let repo_py = PathBuf::from("src/repo.py");
        let svc_py = PathBuf::from("src/service.py");
        let api_py = PathBuf::from("src/api.py");

        let s_repo = summarize_file(
            &repo_py,
            Language::Python,
            "def fetch_orders(uid):\n    return cursor.execute('SELECT id FROM orders WHERE uid=%s', (uid,))\n",
        );
        let s_svc = summarize_file(
            &svc_py,
            Language::Python,
            "def hydrate_account(uid):\n    if uid == 0:\n        hydrate_account(1)\n    return fetch_orders(uid)\n",
        );
        let s_api = summarize_file(
            &api_py,
            Language::Python,
            "def batch_export(users):\n    for u in users:\n        hydrate_account(u.id)\n",
        );

        let issues = resolve_cross_file_issues(&[s_repo, s_svc, s_api], &ScanFilter::default());
        assert_eq!(issues.len(), 1);
        assert_eq!(issues[0].rule_id, "CALLGRAPH-N1");
        assert!(issues[0].message.contains("2-hop"));
        assert!(issues[0].message.contains("fetch_orders"));
        assert!(issues[0].message.contains("repo.py:1"));
    }
}
