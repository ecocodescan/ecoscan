//! Parse only direct children of the SFC root. A nested template is part of
//! its outer block. Preserve source coordinates even for single-line blocks.
use super::{analyze_source, common::AnalysisContext};
use crate::{config::ScanFilter, model::Language};
use tree_sitter::Parser;

pub fn analyze(ctx: &mut AnalysisContext, filter: &ScanFilter) {
    let mut parser = Parser::new();
    parser
        .set_language(&tree_sitter_html::LANGUAGE.into())
        .expect("bundled HTML grammar");
    let Some(tree) = parser.parse(ctx.source, None) else {
        return;
    };
    let root = tree.root_node();
    for block in root.named_children(&mut root.walk()) {
        let (Some(open), Some(close)) = (
            block.named_child(0),
            block.named_child(block.named_child_count().saturating_sub(1) as u32),
        ) else {
            continue;
        };
        if open.kind() != "start_tag" || close.kind() != "end_tag" {
            continue;
        }
        let tag = ctx.source[open.byte_range()].to_ascii_lowercase();
        let lang = match block.kind() {
            "element" if tag.starts_with("<template") => Language::Html,
            "script_element" if tag.contains("\"ts") || tag.contains("'ts") => Language::TypeScript,
            "script_element" => Language::JavaScript,
            "style_element" => Language::Css,
            _ => continue,
        };
        let body = &ctx.source[open.end_byte()..close.start_byte()];
        let start = open.end_position();
        let text = format!("{}{body}", " ".repeat(start.column));
        let mut findings = analyze_source(ctx.file, lang, &text, filter);
        for issue in &mut findings {
            issue.line += start.row;
            issue.snippet = ctx.lines.get(issue.line - 1).unwrap_or(&"").to_string();
        }
        if matches!(lang, Language::JavaScript | Language::TypeScript) {
            super::native::vue_script(ctx, body, start.row, start.column);
        }
        ctx.issues.extend(findings);
    }
}
