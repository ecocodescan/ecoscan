use crate::engine::common::AnalysisContext;
use regex::Regex;
use std::sync::LazyLock;

static SUBSECOND_SLEEP_RE: LazyLock<Regex> =
    LazyLock::new(|| Regex::new(r"\b(?:sleep\s+(?:0?\.\d+)|usleep\s+\d+)\b").unwrap());
static LOOP_START_RE: LazyLock<Regex> =
    LazyLock::new(|| Regex::new(r"(?:^|[;\s])(?:while|until|for)\b").unwrap());
static LOOP_END_RE: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"(?:^|[;\s])done\b").unwrap());

/// Analyzes shell scripts (`.sh`, `.bash`, `.zsh`) for tight idle polling loops (`GMT-03`).
pub fn analyze(ctx: &mut AnalysisContext) {
    if !ctx.has_rule("GMT-03") {
        return;
    }
    let mut loop_depth = 0usize;

    for idx in 0..ctx.lines.len() {
        let code = strip_shell_comment(ctx.lines[idx]);
        let trimmed = code.trim();
        if trimmed.is_empty() {
            continue;
        }
        if LOOP_START_RE.is_match(trimmed) {
            loop_depth += 1;
        }
        if loop_depth > 0 {
            if let Some(m) = SUBSECOND_SLEEP_RE.find(&code) {
                ctx.report(
                    "GMT-03",
                    idx + 1,
                    m.start() + 1,
                    m.end() + 1,
                    "Tight sub-second sleep inside shell loop causes excessive CPU wakeups",
                );
            }
        }
        if LOOP_END_RE.is_match(trimmed) {
            loop_depth = loop_depth.saturating_sub(1);
        }
    }
}

fn strip_shell_comment(line: &str) -> String {
    let mut in_single = false;
    let mut in_double = false;
    let mut escaped = false;
    for (idx, ch) in line.char_indices() {
        if escaped {
            escaped = false;
            continue;
        }
        match ch {
            '\\' if !in_single => escaped = true,
            '\'' if !in_double => in_single = !in_single,
            '"' if !in_single => in_double = !in_double,
            '#' if !in_single && !in_double => return line[..idx].to_string(),
            _ => {}
        }
    }
    line.to_string()
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::model::{Language, RuleMetadata};
    use crate::registry::all_rules;
    use std::path::Path;

    #[test]
    fn flags_subsecond_sleep_in_shell_loop() {
        let src = "\
#!/usr/bin/env bash
while true; do
  sleep 0.1
done
sleep 0.2 # outside loop
";
        let rules: Vec<&'static RuleMetadata> = all_rules()
            .iter()
            .filter(|r| r.languages.contains(&Language::Shell))
            .collect();
        let mut ctx = AnalysisContext::new(Path::new("poll.sh"), Language::Shell, src, rules);
        analyze(&mut ctx);
        assert_eq!(ctx.issues.len(), 1);
        assert_eq!(ctx.issues[0].rule_id, "GMT-03");
        assert_eq!(ctx.issues[0].line, 3);
    }
}
