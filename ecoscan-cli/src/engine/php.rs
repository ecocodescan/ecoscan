use crate::engine::common::{
    analyze_common_c_style_extensions, check_unoptimized_svg, contains_heavy_image_ext,
    detect_multiple_if_else_chains, find_substring_col, is_select_star_sql,
    is_unbounded_select_sql, AnalysisContext, CLexed,
};
use regex::Regex;
use std::sync::LazyLock;

static FOR_COND_RE: LazyLock<Regex> =
    LazyLock::new(|| Regex::new(r"\bfor\s*\([^;]*;([^;]+);").unwrap());
static WHILE_COND_RE: LazyLock<Regex> =
    LazyLock::new(|| Regex::new(r"\bwhile\s*\(([^)]+)\)").unwrap());
static PHP_SIZE_RE: LazyLock<Regex> =
    LazyLock::new(|| Regex::new(r"\b(count|sizeof|iterator_count)\s*\(").unwrap());
static ANY_CALL_RE: LazyLock<Regex> =
    LazyLock::new(|| Regex::new(r"\b([a-zA-Z_][a-zA-Z0-9_]*)\s*\(").unwrap());
static PHP_GLOBAL_RE: LazyLock<Regex> =
    LazyLock::new(|| Regex::new(r"\bglobal\s+\$[a-zA-Z_][a-zA-Z0-9_]*|\$GLOBALS\s*\[").unwrap());
static PHP_POST_INC_RE: LazyLock<Regex> =
    LazyLock::new(|| Regex::new(r"(\$[a-zA-Z_][a-zA-Z0-9_]*)\+\+").unwrap());
static PHP_SQL_CALL_RE: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(r"\b(mysql_query|mysqli_query)\s*\(|->\s*(query|execute|prepare)\s*\(").unwrap()
});
static PHP_FILE_OPEN_RE: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(r"\b(fopen|file_get_contents|readfile|PDF_open_image_file|SplFileObject)\s*\(")
        .unwrap()
});
static PHP_DOUBLE_QUOTE_NO_VAR_RE: LazyLock<Regex> =
    LazyLock::new(|| Regex::new(r#"^[^$\\]*$"#).unwrap());

pub fn analyze(ctx: &mut AnalysisContext<'_>) {
    let lex = CLexed::parse(ctx.source, true, false);
    let full_code = &lex.code_only;

    // GCI2: Multiple if/elseif/else chains
    if ctx.has_rule("GCI2") {
        for (line, col, var, count) in detect_multiple_if_else_chains(&lex.code_lines, "elseif") {
            ctx.report(
                "GCI2",
                line,
                col,
                col + 2,
                format!(
                    "Variable `{var}` tested in {count} if/elseif/else branches; use switch/match"
                ),
            );
        }
    }

    let has_file_exists = full_code.contains("file_exists(") || full_code.contains("is_file(");
    let mut in_try = false;
    let mut try_depth = 0isize;
    let mut fn_depth = 0isize;

    for (idx, code_line) in lex.code_lines.iter().enumerate() {
        let line_num = idx + 1;
        let in_loop = lex.in_loop(line_num);

        if code_line.contains("function ") {
            fn_depth = 1;
        } else if fn_depth > 0 {
            for ch in code_line.chars() {
                if ch == '{' {
                    fn_depth += 1;
                } else if ch == '}' {
                    fn_depth -= 1;
                }
            }
        }

        // GCI3 & GCI69
        if let Some(cond_cap) = FOR_COND_RE
            .captures(code_line)
            .or_else(|| WHILE_COND_RE.captures(code_line))
        {
            let cond = cond_cap.get(1).unwrap();
            let cond_str = cond.as_str();
            if let Some(sm) = PHP_SIZE_RE.find(cond_str) {
                let col = cond.start() + sm.start() + 1;
                ctx.report(
                    "GCI3",
                    line_num,
                    col,
                    col + sm.len(),
                    "Collection size (`count`/`sizeof`) computed in loop condition on every iteration",
                );
            } else if let Some(fm) = ANY_CALL_RE.captures(cond_str) {
                let fn_name = fm.get(1).unwrap().as_str();
                let m = fm.get(0).unwrap();
                let col = cond.start() + m.start() + 1;
                ctx.report(
                    "GCI69",
                    line_num,
                    col,
                    col + m.len(),
                    format!("Function `{fn_name}()` called in loop declaration on every iteration"),
                );
            }
        }

        // GCI4: Global variables in PHP functions
        if fn_depth > 0 {
            if let Some(m) = PHP_GLOBAL_RE.find(code_line) {
                ctx.report(
                    "GCI4",
                    line_num,
                    m.start() + 1,
                    m.end() + 1,
                    "Global variable accessed in function; pass as an explicit function parameter",
                );
            }
        }

        // GCI35: try { file open } catch without file_exists
        if code_line.trim_start().starts_with("try") && code_line.contains('{') {
            in_try = true;
            try_depth = 1;
        } else if in_try {
            for ch in code_line.chars() {
                if ch == '{' {
                    try_depth += 1;
                } else if ch == '}' {
                    try_depth -= 1;
                }
            }
            if try_depth <= 0 {
                in_try = false;
            }
        }
        if in_try && PHP_FILE_OPEN_RE.is_match(code_line) && !has_file_exists {
            let (col, end_col) = find_substring_col(code_line, "(");
            ctx.report(
                "GCI35",
                line_num,
                col,
                end_col,
                "File open inside `try/catch`; check `file_exists()` before opening",
            );
        }

        // GCI67: $i++ instead of ++$i
        if let Some(cap) = PHP_POST_INC_RE.captures(code_line) {
            let var = cap.get(1).unwrap().as_str();
            if !code_line.contains('=') || code_line.contains("for ") || code_line.contains("for(")
            {
                let m = cap.get(0).unwrap();
                ctx.report(
                    "GCI67",
                    line_num,
                    m.start() + 1,
                    m.end() + 1,
                    format!("Use pre-increment `++{var}` instead of `{var}++`"),
                );
            }
        }

        // GCI72: SQL query inside loop
        if in_loop {
            if let Some(m) = PHP_SQL_CALL_RE.find(code_line) {
                ctx.report(
                    "GCI72",
                    line_num,
                    m.start() + 1,
                    m.end() + 1,
                    "SQL query executed inside PHP loop; consolidate into a single batch query",
                );
            }
        }
    }

    // String checks (GCI74, GCI24, GCI10, GCI203, GCI99, GCI66 deprecated)
    for lit in &lex.strings {
        if is_select_star_sql(&lit.text) {
            ctx.report(
                "GCI74",
                lit.line,
                lit.col,
                lit.end_col,
                "Avoid `SELECT * FROM` queries; explicitly select needed columns",
            );
        } else if is_unbounded_select_sql(&lit.text) {
            ctx.report(
                "GCI24",
                lit.line,
                lit.col,
                lit.end_col,
                "SQL SELECT query lacks LIMIT clause",
            );
        }
        if let Some(reason) = check_unoptimized_svg(&lit.text) {
            ctx.report("GCI10", lit.line, lit.col, lit.end_col, reason);
        }
        if let Some(img) = contains_heavy_image_ext(&lit.text) {
            ctx.report(
                "GCI203",
                lit.line,
                lit.col,
                lit.end_col,
                format!("Heavy image format `{img}`; prefer .svg or .webp"),
            );
        }
        if lit.text.to_ascii_lowercase().ends_with(".csv") {
            ctx.report(
                "GCI99",
                lit.line,
                lit.col,
                lit.end_col,
                "CSV data I/O; consider compressed Parquet format for large datasets",
            );
        }
        if ctx.has_rule("GCI66") {
            let orig_line = ctx
                .lines
                .get(lit.line.saturating_sub(1))
                .copied()
                .unwrap_or("");
            if orig_line.contains(&format!("\"{}\"", lit.text))
                && PHP_DOUBLE_QUOTE_NO_VAR_RE.is_match(&lit.text)
                && !lit.text.is_empty()
            {
                ctx.report(
                    "GCI66",
                    lit.line,
                    lit.col,
                    lit.end_col,
                    "Double-quoted string without variable interpolation; prefer single quotes",
                );
            }
        }
    }

    analyze_common_c_style_extensions(ctx, &lex);
}
