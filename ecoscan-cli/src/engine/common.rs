use crate::config::CompiledCustomRule;
use crate::model::{Issue, Language, RuleMetadata, RuleSource};
use regex::Regex;
use std::collections::HashSet;
use std::path::Path;
use std::sync::LazyLock;

#[derive(Debug, Clone)]
pub struct StringLit {
    pub line: usize,
    pub col: usize,
    pub end_col: usize,
    pub text: String,
    pub raw: String,
}

pub struct AnalysisContext<'a> {
    pub file: &'a Path,
    pub language: Language,
    pub source: &'a str,
    pub lines: Vec<&'a str>,
    active_ids: HashSet<&'static str>,
    active_map: Vec<&'static RuleMetadata>,
    pub issues: Vec<Issue>,
}

impl<'a> AnalysisContext<'a> {
    pub fn new(
        file: &'a Path,
        language: Language,
        source: &'a str,
        active_rules: Vec<&'static RuleMetadata>,
    ) -> Self {
        let lines: Vec<&'a str> = source.lines().collect();
        let active_ids = active_rules.iter().map(|r| r.id).collect();
        Self {
            file,
            language,
            source,
            lines,
            active_ids,
            active_map: active_rules,
            issues: Vec::new(),
        }
    }

    pub fn has_rule(&self, rule_id: &str) -> bool {
        self.active_ids.contains(rule_id)
    }

    pub fn report(
        &mut self,
        rule_id: &str,
        line: usize,
        col: usize,
        end_col: usize,
        message: impl Into<String>,
    ) {
        let Some(meta) = self.active_map.iter().copied().find(|r| r.id == rule_id) else {
            return;
        };
        let line_idx = line.saturating_sub(1);
        if self.is_suppressed(rule_id, line_idx) {
            return;
        }
        let snippet = self
            .lines
            .get(line_idx)
            .map(|l| l.to_string())
            .unwrap_or_default();
        let col = col.max(1);
        let end_col = end_col.max(col + 1);
        self.issues.push(Issue {
            rule_id: meta.id.to_string(),
            creedengo_id: meta.creedengo_id.to_string(),
            title: meta.title.to_string(),
            source: meta.source,
            category: meta.category,
            status: meta.status,
            severity: meta.severity,
            language: self.language,
            file: self.file.to_path_buf(),
            line: line.max(1),
            column: col,
            end_column: end_col,
            snippet,
            message: message.into(),
            impact: meta.impact.to_string(),
            recommendation: meta.recommendation.to_string(),
            remediation_cost: meta.remediation_cost.to_string(),
            remediation_minutes: meta.remediation_minutes,
            tags: meta.tags.iter().map(|t| (*t).to_string()).collect(),
            pr_number: meta.pr_number,
            source_ref: meta.source_ref.to_string(),
        });
    }

    pub fn report_custom(
        &mut self,
        rule: &CompiledCustomRule,
        line: usize,
        col: usize,
        end_col: usize,
        message: impl Into<String>,
    ) {
        let line_idx = line.saturating_sub(1);
        if self.is_suppressed(&rule.spec.id, line_idx) {
            return;
        }
        let snippet = self
            .lines
            .get(line_idx)
            .map(|l| l.to_string())
            .unwrap_or_default();
        let col = col.max(1);
        let end_col = end_col.max(col + 1);
        self.issues.push(Issue {
            rule_id: rule.spec.id.clone(),
            creedengo_id: rule.spec.id.clone(),
            title: rule.spec.title.clone(),
            source: RuleSource::Custom,
            category: rule.spec.category,
            status: crate::model::RuleStatus::Approved,
            severity: rule.spec.severity,
            language: self.language,
            file: self.file.to_path_buf(),
            line: line.max(1),
            column: col,
            end_column: end_col,
            snippet,
            message: message.into(),
            impact: if rule.spec.impact.is_empty() {
                "Custom sustainability rule match".to_string()
            } else {
                rule.spec.impact.clone()
            },
            recommendation: if rule.spec.recommendation.is_empty() {
                "Refactor according to the custom sustainability guideline.".to_string()
            } else {
                rule.spec.recommendation.clone()
            },
            remediation_cost: "10min".to_string(),
            remediation_minutes: 10,
            tags: rule.spec.tags.clone(),
            pr_number: None,
            source_ref: "custom-rule".to_string(),
        });
    }

    fn is_suppressed(&self, rule_id: &str, line_idx: usize) -> bool {
        has_inline_suppression(&self.lines, line_idx + 1, rule_id)
    }
}

/// Checks whether line `line_num` (1-based) or its preceding line has `ecoscan-ignore [RULE_ID]`.
pub fn has_inline_suppression(lines: &[&str], line_num: usize, rule_id: &str) -> bool {
    let line_idx = line_num.saturating_sub(1);
    let check_line = |idx: usize| -> bool {
        let Some(line) = lines.get(idx) else {
            return false;
        };
        let lower = line.to_ascii_lowercase();
        if let Some(pos) = lower.find("ecoscan-ignore") {
            if !["//", "#", "<!--", "/*", "--", "*"]
                .iter()
                .any(|token| lower[..pos].trim_end().ends_with(token))
            {
                return false;
            }
            let tail = lower[pos + "ecoscan-ignore".len()..].trim();
            if tail.is_empty()
                || tail.starts_with("-->")
                || tail.starts_with("*/")
                || tail.starts_with('#')
            {
                return true;
            }
            let rule_lower = rule_id.to_ascii_lowercase();
            return tail
                .split(|c: char| !c.is_ascii_alphanumeric() && c != '-' && c != '_')
                .any(|tok| tok == rule_lower);
        }
        false
    };
    check_line(line_idx) || (line_idx > 0 && check_line(line_idx - 1))
}

/// Lexes C-style source code (Java, JS/TS, PHP, C#, Swift, Kotlin, Rust):
/// - Strips comments (`//`, `/* */`, and `#` in PHP) into spaces in `code_only`
/// - Blanks string literal contents in `code_only` while capturing all string literals in `strings`
/// - Computes loop nesting (`loop_lines`) across `{ ... }` blocks and stream callbacks
pub struct CLexed {
    pub code_only: String,
    pub code_lines: Vec<String>,
    pub strings: Vec<StringLit>,
    pub loop_lines: Vec<bool>,
    pub loop_depths: Vec<usize>,
    pub brace_depths: Vec<usize>,
}

impl CLexed {
    pub fn parse(source: &str, hash_comments: bool, triple_quotes: bool) -> Self {
        let bytes = source.as_bytes();
        let len = bytes.len();
        let mut out = vec![b' '; len];
        let mut strings = Vec::new();

        let mut i = 0usize;
        let mut line = 1usize;
        let mut line_start = 0usize;

        while i < len {
            let b = bytes[i];
            if b == b'\n' {
                out[i] = b'\n';
                line += 1;
                i += 1;
                line_start = i;
                continue;
            }

            // Line comment //
            if b == b'/' && i + 1 < len && bytes[i + 1] == b'/' {
                while i < len && bytes[i] != b'\n' {
                    i += 1;
                }
                continue;
            }
            // PHP # comment
            if hash_comments && b == b'#' {
                while i < len && bytes[i] != b'\n' {
                    i += 1;
                }
                continue;
            }
            // Block comment /* ... */
            if b == b'/' && i + 1 < len && bytes[i + 1] == b'*' {
                i += 2;
                while i < len {
                    if bytes[i] == b'\n' {
                        out[i] = b'\n';
                        line += 1;
                        i += 1;
                        line_start = i;
                    } else if bytes[i] == b'*' && i + 1 < len && bytes[i + 1] == b'/' {
                        i += 2;
                        break;
                    } else {
                        i += 1;
                    }
                }
                continue;
            }

            // Triple-quoted text blocks (Java/Kotlin """...""")
            if triple_quotes
                && b == b'"'
                && i + 2 < len
                && bytes[i + 1] == b'"'
                && bytes[i + 2] == b'"'
            {
                let start_line = line;
                let col = i - line_start + 1;
                out[i] = b'"';
                i += 3;
                let content_start = i;
                while i < len {
                    if bytes[i] == b'\n' {
                        out[i] = b'\n';
                        line += 1;
                        i += 1;
                        line_start = i;
                    } else if bytes[i] == b'"'
                        && i + 2 < len
                        && bytes[i + 1] == b'"'
                        && bytes[i + 2] == b'"'
                    {
                        let raw = source[content_start..i].to_string();
                        strings.push(StringLit {
                            line: start_line,
                            col,
                            end_col: col + 3,
                            text: raw.clone(),
                            raw,
                        });
                        out[i] = b'"';
                        i += 3;
                        break;
                    } else {
                        i += 1;
                    }
                }
                continue;
            }

            // Normal quoted strings: ", ', `
            if b == b'"' || b == b'\'' || b == b'`' {
                let quote = b;
                let start_line = line;
                let col = i - line_start + 1;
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
                            line_start = i;
                            continue;
                        } else {
                            // Unterminated single-line quote
                            break;
                        }
                    }
                    if c == quote {
                        let raw = source[content_start..i].to_string();
                        let end_col = (i - line_start + 2).max(col + 1);
                        strings.push(StringLit {
                            line: start_line,
                            col,
                            end_col: if start_line == line {
                                end_col
                            } else {
                                col + 20
                            },
                            text: raw.clone(),
                            raw,
                        });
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

        let code_only = String::from_utf8_lossy(&out).into_owned();
        let code_lines: Vec<String> = code_only.lines().map(|l| l.to_string()).collect();
        let (loop_lines, loop_depths, brace_depths) = compute_c_loop_info(&code_lines);

        Self {
            code_only,
            code_lines,
            strings,
            loop_lines,
            loop_depths,
            brace_depths,
        }
    }

    /// Scope-aware reassignment check bounded strictly to the enclosing block brace depth.
    pub fn is_var_reassigned_in_same_scope(&self, decl_line: usize, var_name: &str) -> bool {
        let start_idx = decl_line.saturating_sub(1);
        let entry_depth = self.brace_depths.get(start_idx).copied().unwrap_or(0);
        let assign_pat = format!("{var_name} =");
        let assign_pat2 = format!("{var_name}=");
        let assign_eq = format!("{var_name} ==");
        let assign_eq2 = format!("{var_name}==");
        let plus_eq = format!("{var_name} +=");
        let minus_eq = format!("{var_name} -=");
        let inc = format!("{var_name}++");
        let dec = format!("{var_name}--");
        let pre_inc = format!("++{var_name}");
        let pre_dec = format!("--{var_name}");
        let amp_mut = format!("&mut {var_name}");

        for idx in (start_idx + 1)..self.code_lines.len() {
            let d = self.brace_depths.get(idx).copied().unwrap_or(0);
            if d < entry_depth {
                break;
            }
            let line = &self.code_lines[idx];
            let compound = line.split(var_name).skip(1).any(|tail| {
                ["|=", "&=", "^=", "<<=", ">>=", "*=", "/=", "%=", "+=", "-="]
                    .iter()
                    .any(|op| tail.trim_start().starts_with(op))
            });
            let has_assign = compound
                || (line.contains(&assign_pat) && !line.contains(&assign_eq))
                || (line.contains(&assign_pat2) && !line.contains(&assign_eq2));
            if has_assign
                || line.contains(&plus_eq)
                || line.contains(&minus_eq)
                || line.contains(&inc)
                || line.contains(&dec)
                || line.contains(&pre_inc)
                || line.contains(&pre_dec)
                || line.contains(&amp_mut)
            {
                return true;
            }
        }
        false
    }

    pub fn in_loop(&self, line: usize) -> bool {
        self.loop_lines
            .get(line.saturating_sub(1))
            .copied()
            .unwrap_or(false)
    }

    pub fn loop_depth(&self, line: usize) -> usize {
        self.loop_depths
            .get(line.saturating_sub(1))
            .copied()
            .unwrap_or(0)
    }
}

static LOOP_HEADER_RE: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(r"(?:^|[^a-zA-Z0-9_])(for|while|foreach|do|loop)\b|\.(forEach|forEachOrdered|map|flatMap|peek)\s*\(").unwrap()
});

fn compute_c_loop_info(code_lines: &[String]) -> (Vec<bool>, Vec<usize>, Vec<usize>) {
    let mut result = vec![false; code_lines.len()];
    let mut depths = vec![0usize; code_lines.len()];
    let mut b_depths = vec![0usize; code_lines.len()];
    let mut brace_depth: usize = 0;
    let mut loop_depths: Vec<usize> = Vec::new();
    let mut paren_depth: usize = 0;
    let mut stream_depths: Vec<usize> = Vec::new();
    let mut pending_loop_brace = false;
    let mut pending_single_stmt_loop = false;

    for (idx, line) in code_lines.iter().enumerate() {
        let trimmed = line.trim();
        let mut line_depth = loop_depths.len() + stream_depths.len();
        let starts_loop = !trimmed.starts_with("impl ")
            && !trimmed.starts_with("impl<")
            && !trimmed.contains(" for<")
            && LOOP_HEADER_RE.is_match(line);
        if starts_loop {
            if line.contains('{') {
                pending_loop_brace = true;
            } else if line.contains(".forEach")
                || line.contains(".forEachOrdered")
                || line.contains(".map(")
                || line.contains(".flatMap(")
                || line.contains(".peek(")
            {
                if line.contains("->") || line.contains("=>") {
                    line_depth = line_depth.max(loop_depths.len() + stream_depths.len() + 1);
                }
                stream_depths.push(paren_depth + 1);
            } else {
                pending_loop_brace = true;
                pending_single_stmt_loop = true;
                line_depth = line_depth.max(loop_depths.len() + stream_depths.len() + 1);
            }
        } else if pending_single_stmt_loop {
            line_depth = line_depth.max(loop_depths.len() + stream_depths.len() + 1);
            if trimmed.ends_with(';') || trimmed.contains('{') {
                pending_single_stmt_loop = false;
            }
        }

        for ch in line.chars() {
            match ch {
                '{' => {
                    brace_depth += 1;
                    if pending_loop_brace {
                        loop_depths.push(brace_depth);
                        pending_loop_brace = false;
                        pending_single_stmt_loop = false;
                        line_depth = line_depth.max(loop_depths.len() + stream_depths.len());
                    }
                }
                '}' => {
                    pop_matching_depths(&mut loop_depths, brace_depth);
                    brace_depth = brace_depth.saturating_sub(1);
                }
                '(' => {
                    paren_depth += 1;
                }
                ')' => {
                    pop_matching_depths(&mut stream_depths, paren_depth);
                    paren_depth = paren_depth.saturating_sub(1);
                }
                _ => {}
            }
        }
        depths[idx] = line_depth;
        result[idx] = line_depth > 0;
        b_depths[idx] = brace_depth;
        // Clear pending brace if loop header ended with ';' (e.g. do { ... } while (...);)
        if trimmed.ends_with(';') && !trimmed.starts_with("for") && !trimmed.starts_with("while") {
            pending_loop_brace = false;
        }
    }
    (result, depths, b_depths)
}

fn pop_matching_depths(stack: &mut Vec<usize>, target: usize) {
    while let Some(&d) = stack.last() {
        if d == target {
            stack.pop();
        } else {
            break;
        }
    }
}

// ==================== SHARED SQL / IMAGE / SVG / REGEX HELPERS ====================

static SQL_SELECT_STAR_RE: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(r"(?is)\bselect\s+\*\s+from\s+[a-zA-Z_\[`][a-zA-Z0-9_.\[\]`]*").unwrap()
});

static SQL_SELECT_RE: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(r"(?is)^\s*(?:with\b.*)?\bselect\s+(?:distinct\s+)?(?:\*|[a-zA-Z0-9_.*,`\s()+-]+?)\s+from\s+[a-zA-Z_\[`][a-zA-Z0-9_.\[\]`]*").unwrap()
});

static SQL_LIMIT_RE: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(r"(?is)\b(limit\s+\d+|limit\s+\?|limit\s+:|limit\s+\$\d+|fetch\s+first\s+\d+|top\s+\d+|rownum\s*<=|where\s+.*\bid\s*=|exists\s*\()").unwrap()
});

static IMAGE_HEAVY_RE: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(r"(?i)(?:^|[^a-zA-Z0-9_.])[a-zA-Z0-9_-]+\.(jpe?g|png|bmp|gif|tiff?)\b").unwrap()
});

pub fn is_select_star_sql(s: &str) -> bool {
    let lower = s.to_ascii_lowercase();
    if lower.contains("`select") || lower.contains("from table") {
        return false;
    }
    SQL_SELECT_STAR_RE.is_match(s)
}

pub fn is_unbounded_select_sql(s: &str) -> bool {
    let lower = s.to_ascii_lowercase();
    if lower.contains("never ") || lower.contains("should ") || lower.contains("instead ") {
        return false;
    }
    static SCALAR: LazyLock<Regex> = LazyLock::new(|| {
        Regex::new(
            r"(?is)^\s*select\s+(?:[^;]*?\b)?(?:count|sum|avg|min|max|bool_and|bool_or)\s*\(",
        )
        .unwrap()
    });
    static MULTI: LazyLock<Regex> = LazyLock::new(|| {
        Regex::new(r"(?i)\b(?:group\s+by|over\s*\(|union|intersect|except)").unwrap()
    });
    SQL_SELECT_RE.is_match(s)
        && !SQL_LIMIT_RE.is_match(s)
        && (!SCALAR.is_match(s) || MULTI.is_match(s))
}

pub fn contains_heavy_image_ext(s: &str) -> Option<String> {
    IMAGE_HEAVY_RE.find(s).map(|m| {
        m.as_str()
            .trim_start_matches(|c: char| !c.is_ascii_alphanumeric() && c != '_' && c != '-')
            .to_string()
    })
}

static SVG_SUPERFLUOUS_ATTR_RE: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(r#"(?i)\b(xmlns:(dc|cc|rdf|rdv|sodipodi|inkscape)|inkscape:[a-z0-9_-]+|sodipodi:[a-z0-9_-]+|version=)"#).unwrap()
});

static SVG_SUPERFLUOUS_TAG_RE: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(r"(?i)<\s*(metadata|sodipodi:[a-z0-9_-]+|inkscape:[a-z0-9_-]+)\b").unwrap()
});

static SVG_DECIMAL_RE: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"\d+\.\d{4,}").unwrap());

static SVG_LONG_ID_RE: LazyLock<Regex> =
    LazyLock::new(|| Regex::new(r#"(?i)\bid\s*=\s*["'][a-zA-Z0-9_-]{5,}["']"#).unwrap());

pub fn check_unoptimized_svg(s: &str) -> Option<&'static str> {
    if !s.to_ascii_lowercase().contains("<svg") {
        return None;
    }
    if SVG_SUPERFLUOUS_TAG_RE.is_match(s) {
        return Some("SVG contains superfluous editor tags (<metadata>, <sodipodi:*>, etc.)");
    }
    if SVG_SUPERFLUOUS_ATTR_RE.is_match(s) {
        return Some(
            "SVG contains superfluous editor namespaces or attributes (inkscape/sodipodi/dc)",
        );
    }
    if s.contains("<!--") {
        return Some("SVG contains unnecessary XML comments");
    }
    if SVG_DECIMAL_RE.is_match(s) {
        return Some("SVG contains unapproximated numeric coordinates (>3 decimal places)");
    }
    if SVG_LONG_ID_RE.is_match(s) {
        return Some("SVG contains verbose id attribute values that can be minified");
    }
    None
}

/// Counts chained `if / else if / else` occurrences of the same variable across a block.
pub fn detect_multiple_if_else_chains(
    code_lines: &[String],
    elseif_kw: &str,
) -> Vec<(usize, usize, String, usize)> {
    // Returns (line_1based, col_1based, var_name, branch_count)
    static IF_COND_RE: LazyLock<Regex> =
        LazyLock::new(|| Regex::new(r"\bif\s*\(([^)]+)\)").unwrap());
    static PY_IF_COND_RE: LazyLock<Regex> =
        LazyLock::new(|| Regex::new(r"^\s*(?:elif|if)\s+([^:]+):").unwrap());
    static VAR_CMP_RE: LazyLock<Regex> = LazyLock::new(|| {
        Regex::new(r"(\$?[a-zA-Z_][a-zA-Z0-9_]*)\s*(?:==|!=|===|!==|\.equals\()").unwrap()
    });

    let mut findings = Vec::new();
    let lines_len = code_lines.len();
    let mut i = 0usize;
    while i < lines_len {
        let trimmed = code_lines[i].trim();
        let is_if_start = (trimmed.starts_with("if ") || trimmed.starts_with("if("))
            && !trimmed.starts_with("else if")
            && !trimmed.starts_with("elseif");

        if is_if_start {
            let cond_text = IF_COND_RE
                .captures(trimmed)
                .and_then(|c| c.get(1))
                .map(|m| m.as_str().to_string())
                .or_else(|| {
                    PY_IF_COND_RE
                        .captures(trimmed)
                        .and_then(|c| c.get(1))
                        .map(|m| m.as_str().to_string())
                });

            if let Some(cond) = cond_text {
                if let Some(var_cap) = VAR_CMP_RE.captures(&cond) {
                    let var = var_cap.get(1).unwrap().as_str().to_string();
                    let mut explicit_count = 1usize;
                    let mut has_final_else = false;
                    let start_line = i + 1;
                    let start_col = code_lines[i].find("if").unwrap_or(0) + 1;

                    let mut j = i + 1;
                    let mut brace_bal: isize = 0;
                    for ch in code_lines[i].chars() {
                        if ch == '{' {
                            brace_bal += 1;
                        } else if ch == '}' {
                            brace_bal -= 1;
                        }
                    }

                    let max_j = (i + 80).min(lines_len);
                    while j < max_j {
                        let lj = code_lines[j].trim();
                        if brace_bal <= 0
                            && !lj.starts_with("else")
                            && !lj.starts_with("} else")
                            && !lj.starts_with(elseif_kw)
                            && !lj.starts_with(&format!("}} {elseif_kw}"))
                        {
                            break;
                        }
                        if lj.contains(elseif_kw) || lj.contains("else if") {
                            if let Some(c2) = IF_COND_RE
                                .captures(lj)
                                .or_else(|| PY_IF_COND_RE.captures(lj))
                                .and_then(|c| c.get(1))
                            {
                                if VAR_CMP_RE
                                    .captures(c2.as_str())
                                    .and_then(|v| v.get(1))
                                    .map(|m| m.as_str() == var)
                                    .unwrap_or(false)
                                {
                                    explicit_count += 1;
                                }
                            }
                        } else if (lj.starts_with("else") || lj.starts_with("} else"))
                            && !lj.contains("if")
                        {
                            has_final_else = true;
                        }
                        brace_bal += brace_delta(&code_lines[j]);
                        j += 1;
                    }

                    let effective = explicit_count + usize::from(has_final_else);
                    if explicit_count >= 3
                        || (explicit_count >= 2 && has_final_else && effective >= 3)
                    {
                        findings.push((start_line, start_col, var, effective));
                        i = j;
                        continue;
                    }
                }
            }
        }
        i += 1;
    }
    findings
}

fn brace_delta(line: &str) -> isize {
    let mut delta: isize = 0;
    for ch in line.chars() {
        if ch == '{' {
            delta += 1;
        } else if ch == '}' {
            delta -= 1;
        }
    }
    delta
}

pub fn find_substring_col(line: &str, needle: &str) -> (usize, usize) {
    if let Some(idx) = line.find(needle) {
        (idx + 1, idx + needle.len() + 1)
    } else {
        (1, line.len().max(1) + 1)
    }
}

// ==================== SHARED CAST / GSF / GMT HELPERS ====================

static SQL_DML_NO_WHERE_RE: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(r"(?is)^\s*(update\s+[a-zA-Z_`][a-zA-Z0-9_.]*\s+set\b|delete\s+from\s+[a-zA-Z_`][a-zA-Z0-9_.]*)").unwrap()
});
static SQL_HAS_WHERE_RE: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"(?is)\bwhere\b").unwrap());
static SQL_NEG_CMP_RE: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(r"(?is)\bwhere\b.*\b(not\s+in|not\s+like)\b|\bwhere\b.*(?:<>|!=)").unwrap()
});
static SQL_FN_WHERE_RE: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(r"(?is)\bwhere\b.*\b(lower|upper|trim|ltrim|rtrim|substring|substr|year|month|day|date|coalesce)\s*\(").unwrap()
});
static SQL_DISTINCT_RE: LazyLock<Regex> =
    LazyLock::new(|| Regex::new(r"(?is)^\s*select\s+distinct\b").unwrap());
static SQL_LIKE_WILDCARD_RE: LazyLock<Regex> =
    LazyLock::new(|| Regex::new(r"(?is)\bi?like\s+['\x22]?%").unwrap());
static SQL_WRITE_OR_SELECT_PREFIX_RE: LazyLock<Regex> =
    LazyLock::new(|| Regex::new(r"(?is)^\s*(?:select|update|delete|with)\b").unwrap());

/// Detects CAST Highlight SQL green patterns (`CAST-06`..`CAST-10`) inside SQL text or embedded SQL strings.
pub fn detect_cast_sql_issues(
    ctx: &mut AnalysisContext,
    sql_text: &str,
    line: usize,
    col: usize,
    end_col: usize,
) {
    let trimmed = sql_text.trim();
    if trimmed.is_empty() || !SQL_WRITE_OR_SELECT_PREFIX_RE.is_match(trimmed) {
        return;
    }
    let lower = trimmed.to_ascii_lowercase();
    if lower.contains("never ") || lower.contains("should ") || lower.contains("instead ") {
        return;
    }

    if ctx.has_rule("CAST-06") {
        let missing_where = (SQL_DML_NO_WHERE_RE.is_match(trimmed)
            && !SQL_HAS_WHERE_RE.is_match(trimmed))
            || (SQL_SELECT_RE.is_match(trimmed)
                && !SQL_HAS_WHERE_RE.is_match(trimmed)
                && !SQL_LIMIT_RE.is_match(trimmed)
                && !lower.contains(" join ")
                && !lower.contains(" group by "));
        if missing_where {
            ctx.report(
                "CAST-06",
                line,
                col,
                end_col,
                "SQL query lacks a WHERE clause (or LIMIT), causing a full table scan",
            );
        }
    }

    if ctx.has_rule("CAST-07") && SQL_NEG_CMP_RE.is_match(trimmed) {
        ctx.report(
            "CAST-07",
            line,
            col,
            end_col,
            "SQL WHERE clause uses negative comparison (<>, !=, NOT IN, NOT LIKE) which bypasses B-tree indexes",
        );
    }

    if ctx.has_rule("CAST-08") && SQL_FN_WHERE_RE.is_match(trimmed) {
        ctx.report(
            "CAST-08",
            line,
            col,
            end_col,
            "SQL WHERE clause wraps column in a scalar function, preventing index usage",
        );
    }

    if ctx.has_rule("CAST-09") && SQL_DISTINCT_RE.is_match(trimmed) {
        ctx.report(
            "CAST-09",
            line,
            col,
            end_col,
            "SELECT DISTINCT triggers an expensive sort/hash pass; ensure duplicates are not masked by missing JOIN keys",
        );
    }

    if ctx.has_rule("CAST-10") && SQL_LIKE_WILDCARD_RE.is_match(trimmed) {
        ctx.report(
            "CAST-10",
            line,
            col,
            end_col,
            "SQL LIKE pattern begins with a leading '%' wildcard, forcing a full table scan",
        );
    }
}

static CATCH_HEADER_RE: LazyLock<Regex> =
    LazyLock::new(|| Regex::new(r"\bcatch\s*(?:\([^)]*\))?\s*\{").unwrap());

/// Detects empty `catch (...) {}` blocks across C-style languages (`CAST-01`).
pub fn detect_empty_c_catch_blocks(code_lines: &[String]) -> Vec<(usize, usize)> {
    let mut findings = Vec::new();
    let len = code_lines.len();
    let mut i = 0usize;
    while i < len {
        let line = &code_lines[i];
        if let Some(m) = CATCH_HEADER_RE.find(line) {
            let after_open = &line[m.end()..];
            if let Some(close_pos) = after_open.find('}') {
                if after_open[..close_pos].trim().is_empty() {
                    findings.push((i + 1, m.start() + 1));
                }
            } else if after_open.trim().is_empty() {
                let mut j = i + 1;
                let max_j = (i + 6).min(len);
                let mut empty = true;
                let mut closed = false;
                while j < max_j {
                    let lj = code_lines[j].trim();
                    if lj.starts_with('}') {
                        closed = true;
                        break;
                    }
                    if !lj.is_empty() {
                        empty = false;
                        break;
                    }
                    j += 1;
                }
                if empty && closed {
                    findings.push((i + 1, m.start() + 1));
                }
            }
        }
        i += 1;
    }
    findings
}

/// Detects C-style nested loops reaching `min_depth` or deeper (`CAST-05`).
pub fn detect_deep_nested_loops(lexed: &CLexed, min_depth: usize) -> Vec<(usize, usize, usize)> {
    let mut findings = Vec::new();
    for (idx, line) in lexed.code_lines.iter().enumerate() {
        let depth = lexed.loop_depths.get(idx).copied().unwrap_or(0);
        if depth >= min_depth && LOOP_HEADER_RE.is_match(line) {
            let col = line.find(|c: char| !c.is_whitespace()).unwrap_or(0) + 1;
            findings.push((idx + 1, col, depth));
        }
    }
    findings
}

static SINGLE_LINE_OPEN_CLOSE_RE: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(r"\b(FileInputStream|FileOutputStream|FileReader|FileWriter|openFileInput|fopen|read_to_string|fs\.readFileSync|File\.ReadAllText)\b").unwrap()
});

/// Detects repeated file open/read operations inside loops (`CAST-03`) in C-style languages.
pub fn detect_file_io_in_loops(lexed: &CLexed) -> Vec<(usize, usize, String)> {
    let mut findings = Vec::new();
    for (idx, line) in lexed.code_lines.iter().enumerate() {
        let line_no = idx + 1;
        if !lexed.in_loop(line_no) {
            continue;
        }
        if let Some(m) = SINGLE_LINE_OPEN_CLOSE_RE.find(line) {
            findings.push((line_no, m.start() + 1, m.as_str().to_string()));
        }
    }
    findings
}

static CAST_INSTANTIATION_RE: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(r"\bnew\s+(SimpleDateFormat|DateTimeFormatter|DecimalFormat|ObjectMapper|Gson|XmlMapper|Scanner|Random|RegExp|HttpClient|TextDecoder)\s*\(").unwrap()
});
static CAST_WRAPPER_RE: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(
        r"\bnew\s+(Integer|Long|Double|Float|Short|Byte|Boolean|Character|String|Number)\s*\(",
    )
    .unwrap()
});
static GSF_SYNC_JS_RE: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(r"\b(?:fs\s*\.\s*(?:readFileSync|writeFileSync|appendFileSync|readdirSync|statSync|lstatSync)|(?:execSync|spawnSync))\s*\(").unwrap()
});
static GSF_SYNC_JAVA_RE: LazyLock<Regex> =
    LazyLock::new(|| Regex::new(r"\bCompletableFuture\b.*\.get\s*\(\s*\)").unwrap());
static GSF_LLM_CALL_RE: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(r"(?:\.\s*(?:chat\s*\.\s*completions|completions|responses|messages)\s*\.\s*create|\b(?:generate_content|generateContent))\s*\(").unwrap()
});
static RGESN_NO_STORE_RE: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(
        r"(?i)cache[-_]control[^\n]*no-store|setHeader\s*\([^\n]*cache-control[^\n]*no-store",
    )
    .unwrap()
});
static RGESN_STORAGE_NO_TTL_RE: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(
        r"\b(?:localStorage|sessionStorage)\s*\.\s*setItem\s*\(|\bredis(?:Client)?\s*\.\s*set\s*\(",
    )
    .unwrap()
});
static GMT_JVM_SLEEP_RE: LazyLock<Regex> =
    LazyLock::new(|| Regex::new(r"\bThread\s*\.\s*sleep\s*\(\s*(?:0|[1-9]\d{0,2})\s*\)").unwrap());
static GMT_RUST_SLEEP_RE: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(r"\b(?:std\s*::\s*)?thread\s*::\s*sleep\s*\(\s*(?:std\s*::\s*time\s*::\s*)?Duration\s*::\s*from_(?:millis\s*\(\s*(?:0|[1-9]\d{0,2})\s*\)|micros\s*\(|nanos\s*\()").unwrap()
});
static GMT_JS_POLL_RE: LazyLock<Regex> =
    LazyLock::new(|| Regex::new(r"\bsetInterval\s*\([^,]+,\s*(?:0|[1-9]\d?)\s*\)").unwrap());

/// Runs shared CAST Highlight, Green Software Foundation, RGESN 2024, and GMT checks across C-style languages.
pub fn analyze_common_c_style_extensions(ctx: &mut AnalysisContext<'_>, lexed: &CLexed) {
    if ctx.has_rule("CAST-01") {
        for (line, col) in detect_empty_c_catch_blocks(&lexed.code_lines) {
            ctx.report(
                "CAST-01",
                line,
                col,
                col + 5,
                "Empty catch block silently swallows exceptions; log/propagate or fail fast",
            );
        }
    }

    if ctx.has_rule("CAST-03") {
        for (line, col, api) in detect_file_io_in_loops(lexed) {
            ctx.report(
                "CAST-03",
                line,
                col,
                col + api.len(),
                format!("File I/O call `{api}` inside loop; open/cache outside the loop"),
            );
        }
    }

    if ctx.has_rule("CAST-05") {
        for (line, col, depth) in detect_deep_nested_loops(lexed, 3) {
            ctx.report(
                "CAST-05",
                line,
                col,
                col + 4,
                format!("Deeply nested loop (depth {depth}); flatten or index lookup data"),
            );
        }
    }

    let is_js = matches!(ctx.language, Language::JavaScript | Language::TypeScript);
    let is_java = ctx.language == Language::Java;
    let is_rust = ctx.language == Language::Rust;

    for (idx, code_line) in lexed.code_lines.iter().enumerate() {
        let line_no = idx + 1;
        let orig_line = ctx.lines.get(idx).copied().unwrap_or("");
        let in_loop = lexed.in_loop(line_no);

        if in_loop && ctx.has_rule("CAST-02") {
            if let Some(m) = CAST_INSTANTIATION_RE.find(code_line) {
                ctx.report(
                    "CAST-02",
                    line_no,
                    m.start() + 1,
                    m.end() + 1,
                    format!(
                        "Heavy object instantiation `{}` inside loop; hoist or reuse instance",
                        m.as_str()
                    ),
                );
            }
        }

        if ctx.has_rule("CAST-04") {
            if let Some(m) = CAST_WRAPPER_RE.find(code_line) {
                ctx.report(
                    "CAST-04",
                    line_no,
                    m.start() + 1,
                    m.end() + 1,
                    "Avoid primitive wrapper constructor (`new Integer`/`new String`); use primitive literal or `valueOf`",
                );
            }
        }

        if ctx.has_rule("GSF-01") {
            if is_js {
                if let Some(m) = GSF_SYNC_JS_RE.find(code_line) {
                    ctx.report(
                        "GSF-01",
                        line_no,
                        m.start() + 1,
                        m.end() + 1,
                        "Blocking `*Sync` Node API stalls the event loop; use async `fs/promises` or non-blocking I/O",
                    );
                }
            } else if is_java {
                if let Some(m) = GSF_SYNC_JAVA_RE.find(code_line) {
                    ctx.report(
                        "GSF-01",
                        line_no,
                        m.start() + 1,
                        m.end() + 1,
                        "Blocking `.get()` without timeout stalls carrier threads; compose asynchronously",
                    );
                }
            }
        }

        if in_loop && ctx.has_rule("GSF-07") {
            if let Some(m) = GSF_LLM_CALL_RE.find(code_line) {
                ctx.report(
                    "GSF-07",
                    line_no,
                    m.start() + 1,
                    m.end() + 1,
                    "AI/LLM inference call executed inside a loop; batch prompts or deduplicate requests",
                );
            }
        }

        if ctx.has_rule("RGESN-6.2")
            && !orig_line.trim_start().starts_with("//")
            && RGESN_NO_STORE_RE.is_match(orig_line)
        {
            let (col, end_col) = find_substring_col(orig_line, "no-store");
            ctx.report(
                "RGESN-6.2",
                line_no,
                col,
                end_col,
                "Cache-Control sets `no-store`, preventing reusable HTTP caching",
            );
        }

        if ctx.has_rule("RGESN-7.2") {
            if let Some(m) = RGESN_STORAGE_NO_TTL_RE.find(code_line) {
                let lower = code_line.to_ascii_lowercase();
                if lower.contains("localstorage")
                    || lower.contains("sessionstorage")
                    || (!lower.contains("ex") && !lower.contains("px") && !lower.contains("ttl"))
                {
                    ctx.report(
                        "RGESN-7.2",
                        line_no,
                        m.start() + 1,
                        m.end() + 1,
                        "Persistent cache/storage write lacks explicit TTL expiration",
                    );
                }
            }
        }

        if in_loop && ctx.has_rule("GMT-03") {
            if is_rust {
                if let Some(m) = GMT_RUST_SLEEP_RE.find(code_line) {
                    ctx.report(
                        "GMT-03",
                        line_no,
                        m.start() + 1,
                        m.end() + 1,
                        "Tight sub-second `thread::sleep` inside loop causes unnecessary CPU wakeups",
                    );
                }
            } else if is_js {
                if let Some(m) = GMT_JS_POLL_RE.find(code_line) {
                    ctx.report(
                        "GMT-03",
                        line_no,
                        m.start() + 1,
                        m.end() + 1,
                        "Sub-100ms `setInterval` busy polling wastes CPU and energy",
                    );
                }
            } else if let Some(m) = GMT_JVM_SLEEP_RE.find(code_line) {
                ctx.report(
                    "GMT-03",
                    line_no,
                    m.start() + 1,
                    m.end() + 1,
                    "Sub-second `Thread.sleep` inside loop causes busy-wait polling overhead",
                );
            }
        }
    }

    let check_cast_sql = ctx.has_rule("CAST-06")
        || ctx.has_rule("CAST-07")
        || ctx.has_rule("CAST-08")
        || ctx.has_rule("CAST-09")
        || ctx.has_rule("CAST-10");
    if check_cast_sql {
        for lit in &lexed.strings {
            if lit.text.contains("\\s") || lit.text.contains("(?") {
                continue;
            }
            detect_cast_sql_issues(ctx, &lit.text, lit.line, lit.col, lit.end_col);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::registry::all_rules;

    #[test]
    fn lexed_computes_nested_loop_depths() {
        let src = "\
for (int i = 0; i < n; i++) {
    for (int j = 0; j < n; j++) {
        for (int k = 0; k < n; k++) {
            sum += k;
        }
    }
}";
        let lexed = CLexed::parse(src, false, false);
        assert_eq!(lexed.loop_depth(1), 1);
        assert_eq!(lexed.loop_depth(2), 2);
        assert_eq!(lexed.loop_depth(3), 3);
        let deep = detect_deep_nested_loops(&lexed, 3);
        assert_eq!(deep.len(), 1);
        assert_eq!(deep[0].0, 3);
    }

    #[test]
    fn empty_catch_detector_catches_single_and_multiline_blocks() {
        let src = "try { a(); } catch (Exception e) {}\ntry { b(); } catch (Exception e) {\n\n}\ntry { c(); } catch (Exception e) { log(e); }";
        let lexed = CLexed::parse(src, false, false);
        let catches = detect_empty_c_catch_blocks(&lexed.code_lines);
        assert_eq!(catches.len(), 2);
        assert_eq!(catches[0].0, 1);
        assert_eq!(catches[1].0, 2);
    }

    #[test]
    fn cast_sql_detector_flags_anti_patterns() {
        let rules: Vec<&'static RuleMetadata> = all_rules().iter().collect();
        let path = Path::new("Query.java");
        let sql = [
            "SELECT DISTINCT id ",
            "FROM users WHERE LOWER(name) LIKE '%alice' AND status != 'x'",
        ]
        .concat();
        let mut ctx = AnalysisContext::new(path, Language::Java, &sql, rules);
        detect_cast_sql_issues(&mut ctx, &sql, 1, 1, 20);
        let ids: Vec<&str> = ctx.issues.iter().map(|i| i.rule_id.as_str()).collect();
        assert!(ids.contains(&"CAST-07"));
        assert!(ids.contains(&"CAST-08"));
        assert!(ids.contains(&"CAST-09"));
        assert!(ids.contains(&"CAST-10"));
    }
}
