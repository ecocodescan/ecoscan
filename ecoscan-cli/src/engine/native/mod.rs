//! Native rules carry an executable example and counterexample alongside metadata.
//! Structural selectors restrict matching to the relevant syntax nodes.
use super::common::AnalysisContext;
use crate::model::{IssueCategory, Language, RuleMetadata, RuleSource, RuleStatus, Severity};
use regex::Regex;
use std::sync::LazyLock;
use tree_sitter::{Node, Parser};

mod predicates;

pub struct Case {
    pub meta: RuleMetadata,
    pub positive: &'static str,
    pub negative: &'static str,
    pub confidence: &'static str,
    kind: &'static str,
    pattern: &'static str,
    except: &'static str,
    predicate: Option<fn(Node, &str) -> bool>,
}
macro_rules! targets {
    (TypeScript) => {
        &[Language::TypeScript, Language::JavaScript]
    };
    ($lang:ident) => {
        &[Language::$lang]
    };
}
macro_rules! check {
    ($id:literal,$lang:ident,$category:ident,$confidence:literal,$title:literal,$fix:literal,$kind:literal,$pattern:literal,$except:literal,$bad:literal,$good:literal) => {
        check!($id,$lang,$category,$confidence,$title,$fix,$kind,$pattern,$except,$bad,$good,
            source: concat!("RULEBOOK.md#", $id), predicate: None)
    };
    ($id:literal,$lang:ident,$category:ident,$confidence:literal,$title:literal,$fix:literal,$kind:literal,$pattern:literal,$except:literal,$bad:literal,$good:literal,
        source: $source:expr, predicate: $predicate:expr) => {
        Case {
            meta: RuleMetadata {
                id: $id,
                creedengo_id: $id,
                title: $title,
                source: RuleSource::Custom,
                category: IssueCategory::$category,
                status: RuleStatus::InProgress,
                severity: Severity::Minor,
                languages: targets!($lang),
                remediation_cost: "10min",
                remediation_minutes: 10,
                tags: &["native", stringify!($lang), $confidence],
                impact: $title,
                recommendation: $fix,
                source_ref: $source,
                pr_number: None,
            },
            positive: $bad,
            negative: $good,
            confidence: $confidence,
            kind: $kind,
            pattern: $pattern,
            except: $except,
            predicate: $predicate,
        }
    };
}
pub static CASES: &[Case] = include!("../../../rules/native.inc");
struct Matcher {
    case: &'static Case,
    pattern: Regex,
    except: Option<Regex>,
}
static MATCHERS: LazyLock<Vec<Matcher>> = LazyLock::new(|| {
    CASES
        .iter()
        .map(|case| Matcher {
            case,
            pattern: Regex::new(case.pattern).expect(case.meta.id),
            except: (!case.except.is_empty()).then(|| Regex::new(case.except).expect(case.meta.id)),
        })
        .collect()
});

fn active(ctx: &AnalysisContext) -> Vec<&'static Matcher> {
    MATCHERS
        .iter()
        .filter(|m| m.case.meta.languages.contains(&ctx.language) && ctx.has_rule(m.case.meta.id))
        .collect()
}

fn emit(ctx: &mut AnalysisContext, rule: &Matcher, row: usize, col: usize, width: usize) {
    ctx.report(
        rule.case.meta.id,
        row + 1,
        col + 1,
        col + width.max(1) + 1,
        rule.case.meta.title,
    );
}

fn in_loop(mut node: Node) -> bool {
    while let Some(parent) = node.parent() {
        match parent.kind() {
            "for_expression" | "while_expression" | "loop_expression" | "for_statement"
            | "while_statement" | "for_in_statement" => return true,
            "function_item" | "function_definition" | "lambda" | "closure_expression" => {
                return false
            }
            _ => node = parent,
        }
    }
    false
}

pub(super) fn vue_script(ctx: &mut AnalysisContext, source: &str, row: usize, col: usize) {
    let rules = active(ctx);
    walk(
        ctx,
        source,
        (row, col),
        tree_sitter_typescript::LANGUAGE_TYPESCRIPT.into(),
        &rules,
    );
}

fn walk(
    ctx: &mut AnalysisContext,
    source: &str,
    offset: (usize, usize),
    grammar: tree_sitter::Language,
    rules: &[&Matcher],
) {
    let mut parser = Parser::new();
    parser.set_language(&grammar).expect("bundled grammar");
    let Some(tree) = parser.parse(source, None) else {
        return;
    };
    let mut cursor = tree.walk();
    loop {
        let node = cursor.node();
        if node.is_named() && node.byte_range().len() <= 65536 {
            for rule in rules {
                let kind = rule.case.kind;
                if node.kind() != kind.trim_start_matches("loop:") {
                    continue;
                }
                if kind.starts_with("loop:") && !in_loop(node) {
                    continue;
                }
                let text = &source[node.byte_range()];
                let Some(hit) = rule.pattern.find(text) else {
                    continue;
                };
                if let Some(matches) = rule.case.predicate {
                    if node.has_error() || !matches(node, source) {
                        continue;
                    }
                }
                let guard = if ctx.language == Language::Vue {
                    source
                } else {
                    text
                };
                if rule.except.as_ref().is_some_and(|r| r.is_match(guard)) {
                    continue;
                }
                let pos = node.start_position();
                let col = pos.column + if pos.row == 0 { offset.1 } else { 0 };
                emit(
                    ctx,
                    rule,
                    pos.row + offset.0,
                    col,
                    hit.as_str().lines().next().map_or(1, str::len),
                );
            }
        }
        if cursor.goto_first_child() {
            continue;
        }
        loop {
            if cursor.goto_next_sibling() {
                break;
            }
            if !cursor.goto_parent() {
                return;
            }
        }
    }
}

pub fn analyze(ctx: &mut AnalysisContext) {
    let rules = active(ctx);
    if rules.is_empty() {
        return;
    }
    let grammar = match ctx.language {
        Language::Rust => tree_sitter_rust::LANGUAGE,
        Language::Sql => tree_sitter_sequel::LANGUAGE,
        Language::Vue | Language::Html => tree_sitter_html::LANGUAGE,
        Language::Python => tree_sitter_python::LANGUAGE,
        Language::Shell => tree_sitter_bash::LANGUAGE,
        Language::TypeScript | Language::JavaScript => tree_sitter_typescript::LANGUAGE_TSX,
        _ => {
            for rule in rules {
                if rule.case.meta.id.starts_with("ES-CI-")
                    && !(ctx.source.contains("jobs:") || ctx.source.contains("actions/"))
                {
                    continue;
                }
                if rule.case.meta.id.starts_with("ES-K8S-") && !ctx.source.contains("kind:") {
                    continue;
                }
                if rule.except.as_ref().is_some_and(|r| r.is_match(ctx.source)) {
                    continue;
                }
                let mut line = 0;
                let mut previous = 0;
                for hit in rule.pattern.find_iter(ctx.source) {
                    line += ctx.source[previous..hit.start()]
                        .bytes()
                        .filter(|b| *b == b'\n')
                        .count();
                    previous = hit.start();
                    let col = ctx.source[..hit.start()]
                        .rsplit('\n')
                        .next()
                        .unwrap_or("")
                        .len();
                    emit(
                        ctx,
                        rule,
                        line,
                        col,
                        hit.as_str().lines().next().map_or(1, str::len),
                    );
                }
            }
            return;
        }
    };
    walk(ctx, ctx.source, (0, 0), grammar.into(), &rules)
}
