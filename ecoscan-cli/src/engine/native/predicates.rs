//! Context checks for patterns where matching text alone is ambiguous.
use tree_sitter::Node;

fn field<'a>(node: Node, name: &str, source: &'a str) -> Option<&'a str> {
    Some(&source[node.child_by_field_name(name)?.byte_range()])
}

pub(super) fn font_preload(name: Node, source: &str) -> bool {
    let Some(tag) = name.parent() else {
        return false;
    };
    if !matches!(tag.kind(), "start_tag" | "self_closing_tag") || tag.has_error() {
        return false;
    }
    let (mut preload, mut font, mut href) = (false, false, false);
    for attr in tag
        .named_children(&mut tag.walk())
        .filter(|n| n.kind() == "attribute")
    {
        let Some(key) = attr.named_child(0) else {
            continue;
        };
        let key = &source[key.byte_range()];
        if key.eq_ignore_ascii_case("crossorigin")
            || key.starts_with(':')
            || key.starts_with("v-bind")
        {
            return false;
        }
        let Some(value) = attr.named_child(1) else {
            continue;
        };
        let value = source[value.byte_range()].trim_matches(['\'', '"']);
        if key.eq_ignore_ascii_case("rel") {
            preload = value
                .split_ascii_whitespace()
                .any(|token| token.eq_ignore_ascii_case("preload"));
        } else if key.eq_ignore_ascii_case("as") {
            font = value.eq_ignore_ascii_case("font");
        } else if key.eq_ignore_ascii_case("href") {
            href = !value.trim().is_empty()
                && !value.trim_start().to_ascii_lowercase().starts_with("data:");
        }
    }
    preload && font && href
}

// Only an explicit Window constructor establishes the browser context. A bare
// XMLHttpRequest may be in a worker, where synchronous requests are allowed.
pub(super) fn sync_window_xhr(call: Node, source: &str) -> bool {
    let (Some(method), Some(args), Some(stmt)) = (
        call.child_by_field_name("function"),
        call.child_by_field_name("arguments"),
        call.parent(),
    ) else {
        return false;
    };
    if stmt.kind() != "expression_statement" || field(method, "property", source) != Some("open") {
        return false;
    }
    let mut cursor = args.walk();
    let mut args = args.named_children(&mut cursor).filter(|n| !n.is_extra());
    if !args.by_ref().take(2).all(|n| n.kind() != "spread_element")
        || args.next().is_none_or(|n| n.kind() != "false")
    {
        return false;
    }
    // Only trust an adjacent single declaration, with no intervening assignment.
    let mut prev = stmt.prev_named_sibling();
    while let Some(comment) = prev.filter(|n| n.is_extra()) {
        prev = comment.prev_named_sibling();
    }
    let Some(decl) = prev else { return false };
    if !matches!(decl.kind(), "lexical_declaration" | "variable_declaration")
        || decl.named_child_count() != 1
    {
        return false;
    }
    let Some(binding) = decl.named_child(0) else {
        return false;
    };
    let Some(value) = binding.child_by_field_name("value") else {
        return false;
    };
    value.kind() == "new_expression"
        && field(value, "constructor", source) == Some("window.XMLHttpRequest")
        && field(binding, "name", source) == field(method, "object", source)
}

// Require the fresh query itself, never a variable whose evaluated rows may be reused.
fn fresh_query(call: Node, source: &str) -> bool {
    let Some(function) = call.child_by_field_name("function") else {
        return false;
    };
    let Some(manager) = function.child_by_field_name("object") else {
        return false;
    };
    matches!(
        field(function, "attribute", source),
        Some("all" | "filter" | "exclude")
    ) && field(manager, "attribute", source) == Some("objects")
        && manager
            .child_by_field_name("object")
            .is_some_and(|n| n.kind() == "identifier")
}

pub(super) fn query_length(call: Node, source: &str) -> bool {
    let Some(args) = call.child_by_field_name("arguments") else {
        return false;
    };
    args.named_child_count() == 1
        && args
            .named_child(0)
            .is_some_and(|n| n.kind() == "call" && fresh_query(n, source))
}

pub(super) fn query_truth(call: Node, source: &str) -> bool {
    if !fresh_query(call, source) {
        return false;
    }
    let Some(parent) = call.parent() else {
        return false;
    };
    match parent.kind() {
        "if_statement" | "elif_clause" | "while_statement" => {
            parent.child_by_field_name("condition") == Some(call)
        }
        "not_operator" => true,
        "argument_list" => {
            parent.named_child_count() == 1
                && parent
                    .parent()
                    .is_some_and(|p| field(p, "function", source) == Some("bool"))
        }
        _ => false,
    }
}

pub(super) fn uncompressed_parquet(call: Node, source: &str) -> bool {
    let Some(args) = call.child_by_field_name("arguments") else {
        return false;
    };
    args.named_children(&mut args.walk()).any(|n| {
        n.kind() == "keyword_argument"
            && field(n, "name", source) == Some("compression")
            && field(n, "value", source) == Some("None")
    })
}
