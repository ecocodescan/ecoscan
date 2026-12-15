pub mod c_cpp;
pub mod call_graph;
pub mod common;
pub mod csharp;
pub mod dart;
pub mod dead_code;
pub mod dockerfile;
pub mod go_lang;
pub mod html_css;
pub mod java;
pub mod javascript;
pub mod kotlin;
pub mod kubernetes;
pub mod native;
pub mod php;
pub mod python;
pub mod ruby;
pub mod rust_lang;
pub mod shell;
pub mod sql;
pub mod swift;
pub mod terraform;
mod vue;
pub mod xml_android;

use crate::config::ScanFilter;
use crate::model::{Issue, Language, RuleSource};
use crate::registry;
use std::path::Path;

pub fn analyze_source(
    file: &Path,
    language: Language,
    source: &str,
    filter: &ScanFilter,
) -> Vec<Issue> {
    let active_rules = registry::active_rules_for(language, filter);
    let custom_rules: Vec<_> = filter
        .custom_rules
        .iter()
        .filter(|rule| {
            let source_ok = filter
                .sources
                .as_ref()
                .is_none_or(|set| set.contains(&RuleSource::Custom));
            let lang_ok = rule.spec.languages.is_empty() || rule.spec.languages.contains(&language);
            let include_ok = filter
                .include_rules
                .as_ref()
                .is_none_or(|inc| inc.is_empty() || inc.contains(&rule.spec.id));
            let exclude_ok = !filter.exclude_rules.contains(&rule.spec.id)
                && !filter
                    .ignore
                    .is_rule_ignored(&rule.spec.id, &rule.spec.title);
            let sev_ok = rule.spec.severity >= filter.min_severity;
            source_ok && lang_ok && include_ok && exclude_ok && sev_ok
        })
        .collect();

    if language != Language::Vue && active_rules.is_empty() && custom_rules.is_empty() {
        return Vec::new();
    }

    let mut ctx = common::AnalysisContext::new(file, language, source, active_rules);
    match language {
        Language::Vue => vue::analyze(&mut ctx, filter),
        Language::Java => java::analyze(&mut ctx),
        Language::Python => python::analyze(&mut ctx),
        Language::JavaScript | Language::TypeScript => javascript::analyze(&mut ctx),
        Language::Php => php::analyze(&mut ctx),
        Language::CSharp => csharp::analyze(&mut ctx),
        Language::Go => go_lang::analyze(&mut ctx),
        Language::C | Language::Cpp => c_cpp::analyze(&mut ctx),
        Language::Ruby => ruby::analyze(&mut ctx),
        Language::Html | Language::Css => html_css::analyze(&mut ctx),
        Language::Swift => swift::analyze(&mut ctx),
        Language::Xml => xml_android::analyze(&mut ctx),
        Language::Kotlin => kotlin::analyze(&mut ctx),
        Language::Dart => dart::analyze(&mut ctx),
        Language::Kubernetes => kubernetes::analyze(&mut ctx),
        Language::Terraform => terraform::analyze(&mut ctx),
        Language::Rust => rust_lang::analyze(&mut ctx),
        Language::Sql => sql::analyze(&mut ctx),
        Language::Dockerfile => dockerfile::analyze(&mut ctx),
        Language::Shell => shell::analyze(&mut ctx),
    }

    native::analyze(&mut ctx);
    for rule in custom_rules {
        let line_count = ctx.lines.len();
        for idx in 0..line_count {
            let line = ctx.lines[idx];
            if let Some(m) = rule.regex.find(line) {
                ctx.report_custom(
                    rule,
                    idx + 1,
                    m.start() + 1,
                    m.end() + 1,
                    format!("Matched custom rule {}: {}", rule.spec.id, rule.spec.title),
                );
            }
        }
    }

    ctx.issues
        .retain(|issue| !filter.ignore.is_rule_ignored(&issue.rule_id, &issue.title));

    ctx.issues.sort_by(|a, b| {
        a.line
            .cmp(&b.line)
            .then_with(|| a.column.cmp(&b.column))
            .then_with(|| a.rule_id.cmp(&b.rule_id))
    });
    ctx.issues
        .dedup_by(|a, b| a.line == b.line && a.column == b.column && a.rule_id == b.rule_id);
    ctx.issues
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::config::{CompiledCustomRule, IgnoreMatcher};

    #[test]
    fn custom_rule_and_ignore_filter_work_end_to_end() {
        let custom = CompiledCustomRule::from_inline_spec(
            "CUSTOM-01|Avoid sleep polling|python,rust|major|\\bsleep\\s*\\(|Use async timer",
        )
        .unwrap();
        let mut filter = ScanFilter::default();
        filter.custom_rules.push(custom);
        let issues = analyze_source(
            Path::new("worker.py"),
            Language::Python,
            "import time\ntime.sleep(0.2)\n",
            &filter,
        );
        assert!(issues.iter().any(|i| i.rule_id == "CUSTOM-01"));

        filter.ignore = IgnoreMatcher::new(vec!["custom-01".to_string()]);
        let ignored_issues = analyze_source(
            Path::new("worker.py"),
            Language::Python,
            "import time\ntime.sleep(0.2)\n",
            &filter,
        );
        assert!(ignored_issues.iter().all(|i| i.rule_id != "CUSTOM-01"));
    }
}
