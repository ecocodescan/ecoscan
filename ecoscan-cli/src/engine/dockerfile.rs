use crate::engine::common::{find_substring_col, AnalysisContext};
use regex::Regex;
use std::collections::HashSet;
use std::sync::LazyLock;

static FROM_RE: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(r"(?i)^\s*FROM\s+(?:--platform=\S+\s+)?([^\s]+)(?:\s+AS\s+([a-zA-Z0-9_.-]+))?")
        .unwrap()
});
static PKG_INSTALL_RE: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(r"(?i)^\s*RUN\s+.*(\bapt-get\s+install\b|\bapk\s+add\b|\bpip3?\s+install\b)")
        .unwrap()
});
static DOCKER_SLEEP_RE: LazyLock<Regex> =
    LazyLock::new(|| Regex::new(r"(?i)\bsleep\s+(?:0?\.\d+)\b").unwrap());

/// Analyzes `Dockerfile` and `*.dockerfile` for Green Metrics Tool (`GMT-01`, `GMT-03`) container hygiene.
pub fn analyze(ctx: &mut AnalysisContext) {
    let logical_lines = join_continuations(ctx.source);
    let mut aliases: HashSet<String> = HashSet::new();
    let mut has_healthcheck = false;
    let mut last_non_scratch_from: Option<(usize, String)> = None;

    for &(line_no, ref line_text) in &logical_lines {
        let trimmed = line_text.trim();
        if trimmed.is_empty() || trimmed.starts_with('#') {
            continue;
        }
        let upper = trimmed.to_ascii_uppercase();

        if upper.starts_with("HEALTHCHECK ") {
            has_healthcheck = true;
            continue;
        }

        if let Some(cap) = FROM_RE.captures(trimmed) {
            let image = cap.get(1).map(|m| m.as_str()).unwrap_or("");
            if let Some(alias) = cap.get(2) {
                aliases.insert(alias.as_str().to_ascii_lowercase());
            }
            let image_lower = image.to_ascii_lowercase();
            if image_lower == "scratch" || aliases.contains(&image_lower) {
                continue;
            }
            last_non_scratch_from = Some((line_no, image.to_string()));

            if ctx.has_rule("GMT-01") {
                let is_unpinned = if image_lower.contains("@sha256:") {
                    false
                } else if let Some((_, tag)) = image_lower.rsplit_once(':') {
                    tag == "latest"
                } else {
                    !image.starts_with('$')
                };
                if is_unpinned {
                    let raw_line = ctx.lines.get(line_no - 1).copied().unwrap_or("");
                    let (col, end_col) = find_substring_col(raw_line, image);
                    ctx.report(
                        "GMT-01",
                        line_no,
                        col,
                        end_col,
                        format!(
                            "Base image `{image}` is unpinned or uses `:latest`; pin an explicit version or digest"
                        ),
                    );
                }
            }
            continue;
        }

        if ctx.has_rule("GMT-01") && PKG_INSTALL_RE.is_match(trimmed) {
            let lower = trimmed.to_ascii_lowercase();
            let lacks_apt_cleanup = lower.contains("apt-get install")
                && !lower.contains("/var/lib/apt/lists")
                && !lower.contains("--mount=type=cache");
            let lacks_apk_nocache = lower.contains("apk add") && !lower.contains("--no-cache");
            let lacks_pip_nocache = (lower.contains("pip install")
                || lower.contains("pip3 install"))
                && !lower.contains("--no-cache-dir");
            if lacks_apt_cleanup || lacks_apk_nocache || lacks_pip_nocache {
                let raw_line = ctx.lines.get(line_no - 1).copied().unwrap_or("");
                let (col, end_col) = find_substring_col(raw_line, "RUN");
                ctx.report(
                    "GMT-01",
                    line_no,
                    col,
                    end_col,
                    "Container package installation does not clean or skip package manager caches",
                );
            }
        }

        if ctx.has_rule("GMT-03") && DOCKER_SLEEP_RE.is_match(trimmed) {
            let raw_line = ctx.lines.get(line_no - 1).copied().unwrap_or("");
            let (col, end_col) = find_substring_col(raw_line, "sleep");
            ctx.report(
                "GMT-03",
                line_no,
                col,
                end_col,
                "Container command uses sub-second busy-wait sleep polling",
            );
        }
    }

    if ctx.has_rule("GMT-01") && !has_healthcheck {
        if let Some((from_line, image)) = last_non_scratch_from {
            let raw_line = ctx.lines.get(from_line - 1).copied().unwrap_or("");
            let (col, end_col) = find_substring_col(raw_line, "FROM");
            ctx.report(
                "GMT-01",
                from_line,
                col,
                end_col,
                format!(
                    "Dockerfile image `{image}` lacks a HEALTHCHECK instruction for deterministic idle/ready detection"
                ),
            );
        }
    }
}

fn join_continuations(source: &str) -> Vec<(usize, String)> {
    let mut out = Vec::new();
    let mut acc = String::new();
    let mut start_line = 0usize;

    for (idx, line) in source.lines().enumerate() {
        let line_no = idx + 1;
        let trimmed_end = line.trim_end();
        if start_line == 0 {
            start_line = line_no;
        }
        if let Some(stripped) = trimmed_end.strip_suffix('\\') {
            acc.push_str(stripped);
            acc.push(' ');
        } else {
            acc.push_str(line);
            out.push((start_line, std::mem::take(&mut acc)));
            start_line = 0;
        }
    }
    if !acc.is_empty() && start_line > 0 {
        out.push((start_line, acc));
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::model::{Language, RuleMetadata};
    use crate::registry::all_rules;
    use std::path::Path;

    fn run_dockerfile(src: &str) -> Vec<(String, String)> {
        let rules: Vec<&'static RuleMetadata> = all_rules()
            .iter()
            .filter(|r| r.languages.contains(&Language::Dockerfile))
            .collect();
        let mut ctx =
            AnalysisContext::new(Path::new("Dockerfile"), Language::Dockerfile, src, rules);
        analyze(&mut ctx);
        ctx.issues
            .into_iter()
            .map(|i| (i.rule_id, i.message))
            .collect()
    }

    #[test]
    fn flags_unpinned_tag_missing_cleanup_and_missing_healthcheck() {
        let src = "\
FROM ubuntu:latest
RUN apt-get update && apt-get install -y curl
CMD [\"curl\", \"http://localhost\"]
";
        let findings = run_dockerfile(src);
        assert_eq!(findings.len(), 3);
        assert!(findings.iter().all(|(id, _)| id == "GMT-01"));
    }

    #[test]
    fn accepts_clean_multistage_dockerfile() {
        let src = "\
FROM rust:1.82-slim AS builder
RUN apk add --no-cache musl-dev
FROM debian:12-slim
COPY --from=builder /app/bin /usr/local/bin/app
HEALTHCHECK CMD /usr/local/bin/app --version || exit 1
";
        let findings = run_dockerfile(src);
        assert!(findings.is_empty(), "unexpected findings: {:?}", findings);
    }
}
