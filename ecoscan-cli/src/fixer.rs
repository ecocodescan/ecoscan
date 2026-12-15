//! Safe deterministic auto-remediation engine shared by `ecoscan fix` and `ecoscan lsp`.

use crate::config::ScanFilter;
use crate::engine;
use crate::model::{Issue, Language};
use anyhow::Result;
use regex::Regex;
use std::collections::BTreeMap;
use std::fs;
use std::path::{Path, PathBuf};
use std::sync::LazyLock;

static GCI66_SINGLE_CHAR_RE: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(r#"\.(contains|starts_with|ends_with|split|find|rfind)\(\s*"([^"\\])"\s*\)"#)
        .unwrap()
});
static GFONTS_LINK_RE: LazyLock<Regex> =
    LazyLock::new(|| Regex::new(r#"(https?://fonts\.googleapis\.com/css2?\?[^"'\s>]+)"#).unwrap());
static PRELOAD_AUTO_RE: LazyLock<Regex> =
    LazyLock::new(|| Regex::new(r#"(?i)\bpreload\s*=\s*["']auto["']"#).unwrap());
static AUTOPLAY_ATTR_RE: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(r#"(?i)\s+\bautoplay(?:\s*=\s*(?:"[^"]*"|'[^']*'|[^\s>]+))?"#).unwrap()
});
static ZERO_GRAD_EMPTY_RE: LazyLock<Regex> =
    LazyLock::new(|| Regex::new(r"\.zero_grad\s*\(\s*\)").unwrap());
static MAXSIZE_NONE_RE: LazyLock<Regex> =
    LazyLock::new(|| Regex::new(r"\bmaxsize\s*=\s*None\b").unwrap());

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct FixEdit {
    /// 1-based line number replaced.
    pub line: usize,
    pub rule_id: String,
    pub title: String,
    pub old_line: String,
    pub new_line: String,
}

#[derive(Debug, Clone)]
pub struct FileFixSummary {
    pub file: PathBuf,
    pub applied: bool,
    pub edits: Vec<FixEdit>,
}

/// Returns `true` if a deterministic safe line-level auto-fix exists for `(rule_id, language)`.
pub fn is_rule_auto_fixable(rule_id: &str, language: Language) -> bool {
    match rule_id {
        "GSF-02" => matches!(
            language,
            Language::Html | Language::JavaScript | Language::TypeScript
        ),
        "GWF-02" | "GSF-05" | "WSG-3.5" | "GCI36" | "WSG-2.9" | "RGESN-4.8" => {
            language == Language::Html
        }
        "GMT-01" => language == Language::Dockerfile,
        "GCI66" => language == Language::Rust,
        "AI-02" | "GCI89" => language == Language::Python,
        "AWS-SUS03-ARM" | "AWS-SUS04-LOGS" => language == Language::Terraform,
        "GCI541" => language == Language::Xml,
        _ => false,
    }
}

/// Counts findings eligible for deterministic auto-remediation via `ecoscan fix`.
pub fn count_fixable_issues(issues: &[Issue]) -> usize {
    issues
        .iter()
        .filter(|i| is_rule_auto_fixable(&i.rule_id, i.language))
        .count()
}

/// Computes a safe line-level remediation edit for supported deterministic rules.
pub fn suggest_fix_for_issue(issue: &Issue, current_line: &str) -> Option<FixEdit> {
    match issue.rule_id.as_str() {
        "GSF-02"
            if matches!(
                issue.language,
                Language::Html | Language::JavaScript | Language::TypeScript
            ) =>
        {
            inject_html_attr(current_line, "<img", "loading=\"lazy\"").map(|new_line| FixEdit {
                line: issue.line,
                rule_id: issue.rule_id.clone(),
                title: "Add loading=\"lazy\" to defer offscreen image".to_string(),
                old_line: current_line.to_string(),
                new_line,
            })
        }
        "GWF-02" if issue.language == Language::Html => {
            inject_html_attr(current_line, "<iframe", "loading=\"lazy\"").map(|new_line| FixEdit {
                line: issue.line,
                rule_id: issue.rule_id.clone(),
                title: "Add loading=\"lazy\" to embedded iframe".to_string(),
                old_line: current_line.to_string(),
                new_line,
            })
        }
        "GSF-05" | "WSG-3.5" if issue.language == Language::Html => {
            inject_html_attr(current_line, "<script", "defer").map(|new_line| FixEdit {
                line: issue.line,
                rule_id: issue.rule_id.clone(),
                title: "Add `defer` attribute to script".to_string(),
                old_line: current_line.to_string(),
                new_line,
            })
        }
        "GCI36" | "WSG-2.9" if issue.language == Language::Html => {
            fix_html_media_autoplay(current_line).map(|new_line| FixEdit {
                line: issue.line,
                rule_id: issue.rule_id.clone(),
                title: "Remove autoplay and set preload=\"none\"".to_string(),
                old_line: current_line.to_string(),
                new_line,
            })
        }
        "RGESN-4.8" if issue.language == Language::Html => {
            fix_google_font_display_swap(current_line).map(|new_line| FixEdit {
                line: issue.line,
                rule_id: issue.rule_id.clone(),
                title: "Append display=swap to Google Fonts URL".to_string(),
                old_line: current_line.to_string(),
                new_line,
            })
        }
        "GMT-01" if issue.language == Language::Dockerfile => fix_dockerfile_cache(current_line)
            .map(|new_line| FixEdit {
                line: issue.line,
                rule_id: issue.rule_id.clone(),
                title: "Clean/skip package manager cache in Dockerfile RUN".to_string(),
                old_line: current_line.to_string(),
                new_line,
            }),
        "GCI66" if issue.language == Language::Rust => fix_rust_single_char_pattern(current_line)
            .map(|new_line| FixEdit {
                line: issue.line,
                rule_id: issue.rule_id.clone(),
                title: "Use char literal instead of 1-char string slice".to_string(),
                old_line: current_line.to_string(),
                new_line,
            }),
        "AI-02" if issue.language == Language::Python => {
            if ZERO_GRAD_EMPTY_RE.is_match(current_line) {
                let new_line = ZERO_GRAD_EMPTY_RE
                    .replace(current_line, ".zero_grad(set_to_none=True)")
                    .to_string();
                if new_line != current_line {
                    Some(FixEdit {
                        line: issue.line,
                        rule_id: issue.rule_id.clone(),
                        title: "Pass set_to_none=True to zero_grad()".to_string(),
                        old_line: current_line.to_string(),
                        new_line,
                    })
                } else {
                    None
                }
            } else {
                None
            }
        }
        "GCI89" if issue.language == Language::Python => {
            if MAXSIZE_NONE_RE.is_match(current_line) {
                let new_line = MAXSIZE_NONE_RE
                    .replace_all(current_line, "maxsize=128")
                    .to_string();
                if new_line != current_line {
                    Some(FixEdit {
                        line: issue.line,
                        rule_id: issue.rule_id.clone(),
                        title: "Bound @lru_cache maxsize=128".to_string(),
                        old_line: current_line.to_string(),
                        new_line,
                    })
                } else {
                    None
                }
            } else {
                None
            }
        }
        "AWS-SUS03-ARM" if issue.language == Language::Terraform => {
            if current_line.contains("architectures") && current_line.contains("\"x86_64\"") {
                let new_line = current_line.replace("\"x86_64\"", "\"arm64\"");
                Some(FixEdit {
                    line: issue.line,
                    rule_id: issue.rule_id.clone(),
                    title: "Switch Lambda architectures to arm64 Graviton".to_string(),
                    old_line: current_line.to_string(),
                    new_line,
                })
            } else {
                None
            }
        }
        "AWS-SUS04-LOGS" if issue.language == Language::Terraform => {
            if current_line.contains("retention_in_days") && current_line.contains("= 0") {
                let new_line = current_line.replacen("= 0", "= 30", 1);
                Some(FixEdit {
                    line: issue.line,
                    rule_id: issue.rule_id.clone(),
                    title: "Set finite CloudWatch retention_in_days = 30".to_string(),
                    old_line: current_line.to_string(),
                    new_line,
                })
            } else {
                None
            }
        }
        "GCI541" if issue.language == Language::Xml => {
            if current_line.contains("android:keepScreenOn=\"true\"") {
                let new_line = current_line.replace(
                    "android:keepScreenOn=\"true\"",
                    "android:keepScreenOn=\"false\"",
                );
                Some(FixEdit {
                    line: issue.line,
                    rule_id: issue.rule_id.clone(),
                    title: "Disable android:keepScreenOn=\"true\"".to_string(),
                    old_line: current_line.to_string(),
                    new_line,
                })
            } else {
                None
            }
        }
        _ => None,
    }
}

/// Scans `file`, computes non-conflicting line edits, and writes back unless `dry_run` is true.
pub fn fix_file(
    file: &Path,
    language: Language,
    filter: &ScanFilter,
    dry_run: bool,
) -> Result<Option<FileFixSummary>> {
    let source = fs::read_to_string(file)?;
    let line_ending = if source.contains("\r\n") {
        "\r\n"
    } else {
        "\n"
    };
    let trailing_nl = source.ends_with('\n');

    let issues = engine::analyze_source(file, language, &source, filter);
    if issues.is_empty() {
        return Ok(None);
    }

    let mut lines: Vec<String> = source.lines().map(ToString::to_string).collect();
    let mut per_line_issues: BTreeMap<usize, Vec<&Issue>> = BTreeMap::new();
    for issue in &issues {
        per_line_issues.entry(issue.line).or_default().push(issue);
    }

    let mut recorded_edits = Vec::new();
    for (line_no, line_issues) in per_line_issues {
        let idx = line_no.saturating_sub(1);
        let Some(orig) = lines.get(idx).cloned() else {
            continue;
        };
        let mut working = orig.clone();
        let mut applied_rules = Vec::new();
        for issue in line_issues {
            if let Some(edit) = suggest_fix_for_issue(issue, &working) {
                if edit.new_line != working {
                    working = edit.new_line;
                    applied_rules.push(edit.rule_id);
                }
            }
        }
        if working != orig {
            lines[idx] = working.clone();
            recorded_edits.push(FixEdit {
                line: line_no,
                rule_id: applied_rules.join(","),
                title: format!("Auto-fixed {}", applied_rules.join(", ")),
                old_line: orig,
                new_line: working,
            });
        }
    }

    if recorded_edits.is_empty() {
        return Ok(None);
    }

    if !dry_run {
        let mut rebuilt = lines.join(line_ending);
        if trailing_nl {
            rebuilt.push_str(line_ending);
        }
        fs::write(file, rebuilt)?;
    }

    Ok(Some(FileFixSummary {
        file: file.to_path_buf(),
        applied: !dry_run,
        edits: recorded_edits,
    }))
}

fn inject_html_attr(line: &str, tag_prefix: &str, attr: &str) -> Option<String> {
    let lower = line.to_ascii_lowercase();
    let start = lower.find(tag_prefix)?;
    let attr_key = attr.split('=').next().unwrap_or(attr).to_ascii_lowercase();
    let rest = &line[start..];
    let close_offset = rest.find('>')?;
    let tag_slice = &rest[..close_offset];
    if tag_slice.to_ascii_lowercase().contains(&attr_key) {
        return None;
    }

    let is_self_closing = tag_slice.trim_end().ends_with('/');
    let insert_rel = if is_self_closing {
        rest[..close_offset].rfind('/')?
    } else {
        close_offset
    };
    let insert_abs = start + insert_rel;
    let needs_space = insert_abs > 0 && !line.as_bytes()[insert_abs - 1].is_ascii_whitespace();
    let prefix = if needs_space { " " } else { "" };
    Some(format!(
        "{}{prefix}{attr}{}",
        &line[..insert_abs],
        &line[insert_abs..]
    ))
}

fn fix_html_media_autoplay(line: &str) -> Option<String> {
    let mut updated = AUTOPLAY_ATTR_RE.replace_all(line, "").to_string();
    if PRELOAD_AUTO_RE.is_match(&updated) {
        updated = PRELOAD_AUTO_RE
            .replace_all(&updated, r#"preload="none""#)
            .to_string();
    } else {
        let lower = updated.to_ascii_lowercase();
        let tag = if lower.contains("<video") {
            "<video"
        } else {
            "<audio"
        };
        if !lower.contains("preload=") {
            if let Some(with_attr) = inject_html_attr(&updated, tag, r#"preload="none""#) {
                updated = with_attr;
            }
        }
    }
    if updated != line {
        Some(updated)
    } else {
        None
    }
}

fn fix_google_font_display_swap(line: &str) -> Option<String> {
    let m = GFONTS_LINK_RE.find(line)?;
    let url = m.as_str();
    if url.to_ascii_lowercase().contains("display=") {
        return None;
    }
    let sep = if url.contains('?') { '&' } else { '?' };
    let new_url = format!("{url}{sep}display=swap");
    Some(format!(
        "{}{}{}",
        &line[..m.start()],
        new_url,
        &line[m.end()..]
    ))
}

fn fix_dockerfile_cache(line: &str) -> Option<String> {
    let trimmed = line.trim();
    if !trimmed.to_ascii_uppercase().starts_with("RUN ") || trimmed.ends_with('\\') {
        return None;
    }
    let lower = line.to_ascii_lowercase();
    if lower.contains("apk add") && !lower.contains("--no-cache") {
        let pos = lower.find("apk add")?;
        let end = pos + "apk add".len();
        return Some(format!("{} --no-cache{}", &line[..end], &line[end..]));
    }
    if lower.contains("pip3 install") && !lower.contains("--no-cache-dir") {
        let pos = lower.find("pip3 install")?;
        let end = pos + "pip3 install".len();
        return Some(format!("{} --no-cache-dir{}", &line[..end], &line[end..]));
    }
    if lower.contains("pip install") && !lower.contains("--no-cache-dir") {
        let pos = lower.find("pip install")?;
        let end = pos + "pip install".len();
        return Some(format!("{} --no-cache-dir{}", &line[..end], &line[end..]));
    }
    if lower.contains("apt-get install") && !lower.contains("/var/lib/apt/lists") {
        return Some(format!("{line} && rm -rf /var/lib/apt/lists/*"));
    }
    None
}

fn fix_rust_single_char_pattern(line: &str) -> Option<String> {
    let cap = GCI66_SINGLE_CHAR_RE.captures(line)?;
    let whole = cap.get(0)?;
    let method = cap.get(1)?.as_str();
    let ch = cap.get(2)?.as_str().chars().next()?;
    let char_lit = if ch == '\'' {
        r"'\''".to_string()
    } else {
        format!("'{ch}'")
    };
    let repl = format!(".{method}({char_lit})");
    Some(format!(
        "{}{repl}{}",
        &line[..whole.start()],
        &line[whole.end()..]
    ))
}

#[cfg(test)]
mod tests {
    use super::*;
    use tempfile::TempDir;

    #[test]
    fn fixes_html_and_dockerfile_issues_safely() {
        let dir = TempDir::new().unwrap();
        let html_path = dir.path().join("page.html");
        fs::write(
            &html_path,
            "<head><script src=\"/a.js\"></script><link href=\"https://fonts.googleapis.com/css2?family=Inter\" rel=\"stylesheet\"></head>\n<body><img src=\"hero.webp\"><iframe src=\"https://x.test\"></iframe><video src=\"v.mp4\" autoplay></video></body>\n",
        )
        .unwrap();

        let summary = fix_file(&html_path, Language::Html, &ScanFilter::default(), false)
            .unwrap()
            .unwrap();
        assert_eq!(summary.edits.len(), 2);
        let after = fs::read_to_string(&html_path).unwrap();
        assert!(after.contains(r#"<script src="/a.js" defer></script>"#));
        assert!(after.contains("display=swap"));
        assert!(after.contains(r#"loading="lazy""#));
        assert!(after.contains(r#"preload="none""#));
        assert!(!after.contains("autoplay"));
    }

    #[test]
    fn fixes_python_terraform_xml_and_wsg_third_party() {
        let dir = TempDir::new().unwrap();
        let py = dir.path().join("train.py");
        fs::write(
            &py,
            "@lru_cache(maxsize=None)\ndef f(): pass\noptimizer.zero_grad()\n",
        )
        .unwrap();
        let py_sum = fix_file(&py, Language::Python, &ScanFilter::default(), false)
            .unwrap()
            .unwrap();
        assert_eq!(py_sum.edits.len(), 2);
        let py_after = fs::read_to_string(&py).unwrap();
        assert!(py_after.contains("maxsize=128"));
        assert!(py_after.contains("set_to_none=True"));

        let tf = dir.path().join("main.tf");
        fs::write(
            &tf,
            "resource \"aws_lambda_function\" \"fn\" {\n  architectures = [\"x86_64\"]\n}\nresource \"aws_cloudwatch_log_group\" \"lg\" {\n  retention_in_days = 0\n}\n",
        )
        .unwrap();
        let tf_sum = fix_file(&tf, Language::Terraform, &ScanFilter::default(), false)
            .unwrap()
            .unwrap();
        assert_eq!(tf_sum.edits.len(), 2);
        let tf_after = fs::read_to_string(&tf).unwrap();
        assert!(tf_after.contains("\"arm64\""));
        assert!(tf_after.contains("retention_in_days = 30"));
    }
}
