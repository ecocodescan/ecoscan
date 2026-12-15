//! Developer-ergonomic finding suppression for `ecoscan suppress`.
//!
//! Supports two complementary workflows:
//! 1. **Inline source comment suppression**: inserts the language-appropriate
//!    `ecoscan-ignore <RULE_ID>` comment above the target source line (matching indentation).
//! 2. **Project config suppression**: appends rule IDs or path/glob ignore patterns to
//!    `.ecoscan.toml`'s top-level `ignore = [...]` array while preserving existing comments
//!    and sections.

use crate::config::ConfigFile;
use crate::engine::common::has_inline_suppression;
use crate::model::Language;
use anyhow::{bail, Context, Result};
use serde::{Deserialize, Serialize};
use std::fs;
use std::path::{Path, PathBuf};

#[derive(Debug, Clone)]
pub struct InlineSuppressOptions {
    pub file: PathBuf,
    pub line: usize,
    pub rule_id: String,
    pub reason: Option<String>,
    pub dry_run: bool,
}

#[derive(Debug, Clone)]
pub struct ConfigSuppressOptions {
    pub target: PathBuf,
    pub entries: Vec<String>,
    pub dry_run: bool,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct SuppressOutcome {
    pub mode: String,
    pub target_file: String,
    pub entries: Vec<String>,
    pub line: Option<usize>,
    pub inserted_text: String,
    pub already_suppressed: bool,
    pub modified: bool,
    pub dry_run: bool,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct CommentStyle {
    pub prefix: &'static str,
    pub suffix: &'static str,
}

impl CommentStyle {
    pub fn for_language(lang: Language) -> Self {
        match lang {
            Language::Python
            | Language::Ruby
            | Language::Shell
            | Language::Kubernetes
            | Language::Terraform
            | Language::Dockerfile => Self {
                prefix: "# ",
                suffix: "",
            },
            Language::Sql => Self {
                prefix: "-- ",
                suffix: "",
            },
            Language::Vue | Language::Html | Language::Xml => Self {
                prefix: "<!-- ",
                suffix: " -->",
            },
            Language::Css => Self {
                prefix: "/* ",
                suffix: " */",
            },
            Language::Rust
            | Language::Java
            | Language::Kotlin
            | Language::CSharp
            | Language::Go
            | Language::Swift
            | Language::JavaScript
            | Language::TypeScript
            | Language::Php
            | Language::Dart
            | Language::C
            | Language::Cpp => Self {
                prefix: "// ",
                suffix: "",
            },
        }
    }
}

/// Inserts an idempotent language-appropriate `ecoscan-ignore` comment above `opts.line`.
pub fn apply_inline_suppression(opts: &InlineSuppressOptions) -> Result<SuppressOutcome> {
    if !opts.file.is_file() {
        bail!(
            "Target source file `{}` does not exist",
            opts.file.display()
        );
    }
    let Some(lang) = Language::from_path(&opts.file) else {
        bail!(
            "Unsupported source file extension `{}` for inline comment suppression",
            opts.file.display()
        );
    };
    let rule = opts.rule_id.trim();
    if rule.is_empty() {
        bail!("Rule ID cannot be empty when adding inline suppression");
    }

    let raw = fs::read_to_string(&opts.file)
        .with_context(|| format!("Failed to read {}", opts.file.display()))?;
    let line_ending = if raw.contains("\r\n") { "\r\n" } else { "\n" };
    let ends_with_newline = raw.ends_with('\n');
    let mut lines: Vec<String> = raw.lines().map(|l| l.to_string()).collect();

    if opts.line == 0 || opts.line > lines.len() {
        bail!(
            "Line {} is out of range for `{}` ({} lines)",
            opts.line,
            opts.file.display(),
            lines.len()
        );
    }

    let line_refs: Vec<&str> = lines.iter().map(String::as_str).collect();
    if has_inline_suppression(&line_refs, opts.line, rule) {
        return Ok(SuppressOutcome {
            mode: "inline".to_string(),
            target_file: opts.file.display().to_string(),
            entries: vec![rule.to_string()],
            line: Some(opts.line),
            inserted_text: String::new(),
            already_suppressed: true,
            modified: false,
            dry_run: opts.dry_run,
        });
    }

    let target_idx = opts.line - 1;
    let indent: String = lines[target_idx]
        .chars()
        .take_while(|c| *c == ' ' || *c == '\t')
        .collect();
    let style = CommentStyle::for_language(lang);
    let reason_part = opts
        .reason
        .as_deref()
        .map(str::trim)
        .filter(|r| !r.is_empty())
        .map(|r| format!(" -- {r}"))
        .unwrap_or_default();
    let comment_line = format!(
        "{indent}{}ecoscan-ignore {rule}{reason_part}{}",
        style.prefix, style.suffix
    );

    lines.insert(target_idx, comment_line.clone());
    let mut updated = lines.join(line_ending);
    if ends_with_newline {
        updated.push_str(line_ending);
    }

    if !opts.dry_run {
        fs::write(&opts.file, &updated)
            .with_context(|| format!("Failed to write suppression to {}", opts.file.display()))?;
    }

    Ok(SuppressOutcome {
        mode: "inline".to_string(),
        target_file: opts.file.display().to_string(),
        entries: vec![rule.to_string()],
        line: Some(opts.line),
        inserted_text: comment_line,
        already_suppressed: false,
        modified: !opts.dry_run,
        dry_run: opts.dry_run,
    })
}

/// Appends one or more rule IDs or path patterns to `.ecoscan.toml`'s top-level `ignore = [...]`.
pub fn apply_config_suppression(opts: &ConfigSuppressOptions) -> Result<SuppressOutcome> {
    let entries: Vec<String> = opts
        .entries
        .iter()
        .map(|s| s.trim().to_string())
        .filter(|s| !s.is_empty())
        .collect();
    if entries.is_empty() {
        bail!("Provide at least one --rule or --pattern to add to `.ecoscan.toml`");
    }

    let cfg_path = resolve_config_path(&opts.target);
    let existing_raw = if cfg_path.is_file() {
        fs::read_to_string(&cfg_path)
            .with_context(|| format!("Failed to read {}", cfg_path.display()))?
    } else {
        ConfigFile::starter_toml().to_string()
    };

    let parsed: ConfigFile = toml::from_str(&existing_raw)
        .with_context(|| format!("Existing config `{}` is not valid TOML", cfg_path.display()))?;

    let mut missing: Vec<String> = Vec::new();
    for entry in &entries {
        if !parsed.ignore.iter().any(|cur| cur == entry) && !missing.contains(entry) {
            missing.push(entry.clone());
        }
    }

    if missing.is_empty() {
        return Ok(SuppressOutcome {
            mode: "config".to_string(),
            target_file: cfg_path.display().to_string(),
            entries,
            line: None,
            inserted_text: String::new(),
            already_suppressed: true,
            modified: false,
            dry_run: opts.dry_run,
        });
    }

    let mut merged = parsed.ignore.clone();
    merged.extend(missing.iter().cloned());
    let new_ignore_line = format_toml_ignore_line(&merged);
    let updated_toml = upsert_top_level_ignore(&existing_raw, &new_ignore_line);

    // Guarantee resulting config still deserializes cleanly before writing
    let _: ConfigFile = toml::from_str(&updated_toml)
        .context("Internal error: updated .ecoscan.toml failed validation")?;

    if !opts.dry_run {
        if let Some(parent) = cfg_path.parent() {
            if !parent.as_os_str().is_empty() {
                fs::create_dir_all(parent)?;
            }
        }
        fs::write(&cfg_path, &updated_toml)
            .with_context(|| format!("Failed to write {}", cfg_path.display()))?;
    }

    Ok(SuppressOutcome {
        mode: "config".to_string(),
        target_file: cfg_path.display().to_string(),
        entries: missing,
        line: None,
        inserted_text: new_ignore_line,
        already_suppressed: false,
        modified: !opts.dry_run,
        dry_run: opts.dry_run,
    })
}

fn resolve_config_path(target: &Path) -> PathBuf {
    if target.is_file()
        || target
            .extension()
            .and_then(|e| e.to_str())
            .is_some_and(|e| e.eq_ignore_ascii_case("toml"))
    {
        target.to_path_buf()
    } else {
        target.join(".ecoscan.toml")
    }
}

fn format_toml_ignore_line(items: &[String]) -> String {
    let encoded: Vec<String> = items
        .iter()
        .map(|s| toml::Value::String(s.clone()).to_string())
        .collect();
    format!("ignore = [{}]", encoded.join(", "))
}

fn upsert_top_level_ignore(raw: &str, replacement_line: &str) -> String {
    let line_ending = if raw.contains("\r\n") { "\r\n" } else { "\n" };
    let ends_with_newline = raw.ends_with('\n');
    let mut lines: Vec<String> = raw.lines().map(ToString::to_string).collect();

    if let Some(span) = find_top_level_ignore_span(&lines) {
        lines.splice(
            span.0..=span.1,
            std::iter::once(replacement_line.to_string()),
        );
    } else if let Some(commented_idx) = find_commented_ignore_hint(&lines) {
        lines.insert(commented_idx + 1, replacement_line.to_string());
    } else if let Some(first_table_idx) = lines
        .iter()
        .position(|l| l.trim_start().starts_with('[') && !l.trim_start().starts_with('#'))
    {
        lines.insert(first_table_idx, String::new());
        lines.insert(first_table_idx, replacement_line.to_string());
    } else {
        lines.push(replacement_line.to_string());
    }

    let mut out = lines.join(line_ending);
    if ends_with_newline || out.is_empty() {
        out.push_str(line_ending);
    }
    out
}

fn find_top_level_ignore_span(lines: &[String]) -> Option<(usize, usize)> {
    let mut in_root = true;
    let total_lines = lines.len();
    for (idx, raw) in lines.iter().enumerate() {
        let trimmed = raw.trim();
        if trimmed.starts_with('[') && !trimmed.starts_with('#') {
            in_root = false;
        }
        if in_root && is_ignore_assignment(trimmed) {
            let start = idx;
            let mut end = idx;
            if trimmed.contains('[') && !trimmed.contains(']') {
                while end + 1 < total_lines {
                    end += 1;
                    if lines[end].contains(']') {
                        break;
                    }
                }
            }
            return Some((start, end));
        }
    }
    None
}

fn find_commented_ignore_hint(lines: &[String]) -> Option<usize> {
    let mut in_root = true;
    for (idx, line) in lines.iter().enumerate() {
        let trimmed = line.trim();
        if trimmed.starts_with('[') && !trimmed.starts_with('#') {
            in_root = false;
        }
        if in_root
            && trimmed.starts_with('#')
            && trimmed.contains("ignore")
            && trimmed.contains('=')
        {
            return Some(idx);
        }
    }
    None
}

fn is_ignore_assignment(trimmed: &str) -> bool {
    let Some(after) = trimmed.strip_prefix("ignore") else {
        return false;
    };
    after.trim_start().starts_with('=')
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::config::ScanFilter;
    use crate::engine::analyze_source;
    use crate::model::Issue;
    use tempfile::TempDir;

    fn analyze_single(path: &Path, lang: Language, src: &str) -> Vec<Issue> {
        let filter = ScanFilter::default();
        analyze_source(path, lang, src, &filter)
    }

    #[test]
    fn inline_suppression_silences_finding_and_is_idempotent() {
        let dir = TempDir::new().unwrap();
        let file = dir.path().join("query.sql");
        let original = "DECLARE user_cursor CURSOR FOR SELECT id FROM users LIMIT 10;\n";
        fs::write(&file, original).unwrap();

        let before = analyze_single(&file, Language::Sql, original);
        assert!(before.iter().any(|i| i.rule_id == "CAST-12"));

        let first = apply_inline_suppression(&InlineSuppressOptions {
            file: file.clone(),
            line: 1,
            rule_id: "CAST-12".to_string(),
            reason: Some("Legacy admin export".to_string()),
            dry_run: false,
        })
        .unwrap();
        assert!(first.modified);
        assert!(!first.already_suppressed);
        assert_eq!(
            first.inserted_text,
            "-- ecoscan-ignore CAST-12 -- Legacy admin export"
        );

        let updated = fs::read_to_string(&file).unwrap();
        let after = analyze_single(&file, Language::Sql, &updated);
        assert!(!after.iter().any(|i| i.rule_id == "CAST-12"));

        // Second call targeting shifted line 2 detects prior line 1 suppression
        let second = apply_inline_suppression(&InlineSuppressOptions {
            file,
            line: 2,
            rule_id: "CAST-12".to_string(),
            reason: None,
            dry_run: false,
        })
        .unwrap();
        assert!(second.already_suppressed);
        assert!(!second.modified);
    }

    #[test]
    fn config_suppression_adds_ignore_entry_in_root_table() {
        let dir = TempDir::new().unwrap();
        let cfg_path = dir.path().join(".ecoscan.toml");
        fs::write(&cfg_path, ConfigFile::starter_toml()).unwrap();

        let outcome = apply_config_suppression(&ConfigSuppressOptions {
            target: dir.path().to_path_buf(),
            entries: vec!["CAST-06".to_string(), "legacy/**".to_string()],
            dry_run: false,
        })
        .unwrap();
        assert!(outcome.modified);
        let parsed = ConfigFile::load_from_dir(dir.path()).unwrap();
        assert_eq!(parsed.ignore, vec!["CAST-06", "legacy/**"]);

        let again = apply_config_suppression(&ConfigSuppressOptions {
            target: dir.path().to_path_buf(),
            entries: vec!["CAST-06".to_string()],
            dry_run: false,
        })
        .unwrap();
        assert!(again.already_suppressed);
        assert!(!again.modified);
    }
}
