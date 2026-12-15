use crate::engine::common::{
    analyze_common_c_style_extensions, check_unoptimized_svg, contains_heavy_image_ext,
    detect_multiple_if_else_chains, find_substring_col, is_select_star_sql,
    is_unbounded_select_sql, AnalysisContext, CLexed,
};
use regex::Regex;
use std::sync::LazyLock;

static SLICE_COPIES: LazyLock<Vec<(&str, Regex)>> = LazyLock::new(|| {
    vec![
        (
            "ES-RS-01",
            Regex::new(r"\.\s*to_vec\s*\(\s*\)\s*\.\s*len\s*\(\s*\)").unwrap(),
        ),
        (
            "ES-RS-02",
            Regex::new(r"\.\s*to_vec\s*\(\s*\)\s*\.\s*is_empty\s*\(\s*\)").unwrap(),
        ),
        (
            "ES-RS-03",
            Regex::new(r"\.\s*to_vec\s*\(\s*\)\s*\.\s*as_slice\s*\(\s*\)").unwrap(),
        ),
    ]
});

fn check_slice_copies(ctx: &mut AnalysisContext<'_>, line: &str, number: usize) {
    if !line.contains("to_vec") {
        return;
    }
    for (id, pattern) in SLICE_COPIES.iter() {
        for hit in pattern.find_iter(line) {
            ctx.report(
                id,
                number,
                hit.start() + 1,
                hit.end() + 1,
                "Borrow the slice directly to avoid a temporary Vec",
            );
        }
    }
}

static COLLECTION_BINDING: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(r"\blet\s+(?:mut\s+)?(\w+)\s*[^;\n]*\b(?:BTreeSet|HashSet|Vec|VecDeque)\b").unwrap()
});
static WHILE_COND_RE: LazyLock<Regex> =
    LazyLock::new(|| Regex::new(r"\bwhile\s+([^{]+)\{").unwrap());
static LEN_CALL_RE: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"\.\s*len\s*\(\s*\)").unwrap());
static ANY_CALL_RE: LazyLock<Regex> =
    LazyLock::new(|| Regex::new(r"\b([a-zA-Z_][a-zA-Z0-9_]*)\s*\(").unwrap());
static STATIC_MUT_RE: LazyLock<Regex> =
    LazyLock::new(|| Regex::new(r"\bstatic\s+mut\s+([a-zA-Z_][a-zA-Z0-9_]*)").unwrap());
static LET_MUT_CONST_RE: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(r"^\s*let\s+mut\s+([a-zA-Z_][a-zA-Z0-9_]*)\s*(?::[^=]+)?=\s*([^;]+);").unwrap()
});
static SQL_EXEC_RE: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(r"\b(?:sqlx|conn|client|pool|db|tx|stmt)\s*(?:::|\.)\s*(?:query|query_as|execute|fetch_all|fetch_one|prepare)\b").unwrap()
});
static SINGLE_CHAR_STR_METHOD_RE: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(r#"\.\s*(contains|split|starts_with|ends_with|rfind|find|matches|trim_matches)\s*\(\s*"(.)"\s*\)"#).unwrap()
});
static FORMAT_LITERAL_ONLY_RE: LazyLock<Regex> =
    LazyLock::new(|| Regex::new(r#"format!\s*\(\s*"([^{}]*)"\s*\)"#).unwrap());
static FORMAT_SIMPLE_TO_STR_RE: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(r#"format!\s*\(\s*"\{\}"\s*,\s*([a-zA-Z_][a-zA-Z0-9_]*)\s*\)"#).unwrap()
});
static CSV_READER_RE: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(r"\bcsv\s*::\s*(?:Reader|Writer|ReaderBuilder|WriterBuilder)\b").unwrap()
});
static CLONING_GETTER_RE: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(r"^\s*(?:pub\s+)?fn\s+get_([a-zA-Z0-9_]+)\s*\(\s*&self\s*\)\s*->\s*String\b")
        .unwrap()
});
static NEEDLESS_COLLECT_RE: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(r"\.\s*collect\s*::\s*<\s*Vec\s*<[^>]+>\s*>\s*\(\s*\)\s*\.\s*(?:len|is_empty)\s*\(")
        .unwrap()
});
static TRIVIAL_TO_STR_RE: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(r"\.\s*(?:to_string|to_owned)\s*\(\s*\)\s*\.\s*as_str\s*\(").unwrap()
});
static ASYNC_FN_RE: LazyLock<Regex> =
    LazyLock::new(|| Regex::new(r"\basync\s+fn\s+[a-zA-Z0-9_]+").unwrap());
static BLOCKING_IO_RE: LazyLock<Regex> =
    LazyLock::new(|| Regex::new(r"\b(?:std::fs::|std::thread::sleep\s*\()").unwrap());
static UNBUF_FILE_RE: LazyLock<Regex> =
    LazyLock::new(|| Regex::new(r"\b(?:File::open|File::create)\s*\(").unwrap());

pub fn analyze(ctx: &mut AnalysisContext<'_>) {
    let lex = CLexed::parse(ctx.source, false, false);
    let collection_names: std::collections::HashSet<_> = COLLECTION_BINDING
        .captures_iter(ctx.source)
        .filter_map(|cap| cap.get(1).map(|m| m.as_str()))
        .collect();
    let has_buf_io = ctx.source.contains("BufReader") || ctx.source.contains("BufWriter");
    let has_gql_guard =
        ctx.source.contains("limit_depth") || ctx.source.contains("limit_complexity");

    // GCI2: Multiple if / else if chains
    if ctx.has_rule("GCI2") {
        for (line, col, var, count) in detect_multiple_if_else_chains(&lex.code_lines, "else if") {
            ctx.report(
                "GCI2",
                line,
                col,
                col + 2,
                format!("Variable `{var}` tested in {count} if/else-if branches; prefer `match`"),
            );
        }
    }

    for (idx, code_line) in lex.code_lines.iter().enumerate() {
        let line_num = idx + 1;
        let orig_line = ctx.lines.get(idx).copied().unwrap_or("");
        let in_loop = lex.in_loop(line_num);

        check_slice_copies(ctx, code_line, line_num);

        // GCI3 & GCI69: while loop condition calls
        if let Some(cond_cap) = WHILE_COND_RE.captures(code_line) {
            let cond = cond_cap.get(1).unwrap();
            let cond_str = cond.as_str();
            if let Some(lm) = LEN_CALL_RE.find(cond_str) {
                let col = cond.start() + lm.start() + 1;
                ctx.report(
                    "GCI3",
                    line_num,
                    col,
                    col + lm.len(),
                    "`.len()` evaluated in `while` condition; cache length or iterate via slice/iterator",
                );
            } else if !cond_str.contains("let ") {
                if let Some(fm) = ANY_CALL_RE.captures(cond_str) {
                    let fn_name = fm.get(1).unwrap().as_str();
                    if !matches!(fn_name, "Some" | "Ok" | "is_empty" | "next") {
                        let m = fm.get(0).unwrap();
                        let col = cond.start() + m.start() + 1;
                        ctx.report(
                            "GCI69",
                            line_num,
                            col,
                            col + m.len(),
                            format!("Function `{fn_name}()` invoked in loop condition on every iteration"),
                        );
                    }
                }
            }
        }

        // GCI4: static mut global mutable state
        if let Some(cap) = STATIC_MUT_RE.captures(code_line) {
            let name = cap.get(1).unwrap().as_str();
            let m = cap.get(0).unwrap();
            ctx.report(
                "GCI4",
                line_num,
                m.start() + 1,
                m.end() + 1,
                format!(
                    "Mutable global `static mut {name}`; pass scoped mutable references instead"
                ),
            );
        }

        // GCI7: Trivial getter cloning a String instead of returning &str
        if let Some(cap) = CLONING_GETTER_RE.captures(code_line) {
            let next_window =
                lex.code_lines[idx + 1..(idx + 3).min(lex.code_lines.len())].join(" ");
            if next_window.contains(".clone()") {
                let field = cap.get(1).unwrap().as_str();
                let m = cap.get(0).unwrap();
                ctx.report(
                    "GCI7",
                    line_num,
                    m.start() + 1,
                    m.end() + 1,
                    format!("Getter `get_{field}()` allocates a cloned `String`; return `&str` borrow instead"),
                );
            }
        }

        // GCI22: format!("{}", x) for simple Display -> x.to_string()
        if !orig_line.trim_start().starts_with("//") {
            if let Some(cap) = FORMAT_SIMPLE_TO_STR_RE.captures(orig_line) {
                let var = cap.get(1).unwrap().as_str();
                let m = cap.get(0).unwrap();
                ctx.report(
                    "GCI22",
                    line_num,
                    m.start() + 1,
                    m.end() + 1,
                    format!("`format!(\"{{}}\", {var})` allocates formatter machinery; prefer `{var}.to_string()`"),
                );
            }
        }

        // GCI35: File open inside loop without Path::exists() guard
        if in_loop
            && (code_line.contains("File::open(") || code_line.contains("fs::read_to_string("))
            && code_line.contains("NotFound")
        {
            let (c, e) = find_substring_col(code_line, "open");
            ctx.report(
                "GCI35",
                line_num,
                c,
                e,
                "Check `Path::exists()` before repeatedly attempting `File::open` in a loop",
            );
        }

        // GCI66: Single-char string pattern in str methods or format!("literal")
        if !orig_line.trim_start().starts_with("//") {
            if let Some(cap) = SINGLE_CHAR_STR_METHOD_RE.captures(orig_line) {
                let method = cap.get(1).unwrap().as_str();
                let ch = cap.get(2).unwrap().as_str();
                let receiver = orig_line[..cap.get(0).unwrap().start()]
                    .trim_end()
                    .rsplit(|c: char| !c.is_alphanumeric() && c != '_')
                    .next()
                    .unwrap_or_default();
                if !collection_names.contains(receiver) && ch != "\\" && ch != "\"" {
                    let m = cap.get(0).unwrap();
                    ctx.report(
                        "GCI66",
                        line_num,
                        m.start() + 1,
                        m.end() + 1,
                        format!("Use char pattern `'.{method}('{ch}')` instead of 1-char string `\"{ch}\"`"),
                    );
                }
            }
            if let Some(cap) = FORMAT_LITERAL_ONLY_RE.captures(orig_line) {
                let lit = cap.get(1).unwrap().as_str();
                let m = cap.get(0).unwrap();
                ctx.report(
                    "GCI66",
                    line_num,
                    m.start() + 1,
                    m.end() + 1,
                    format!("`format!(\"{lit}\")` has no interpolation; use `&'static str` literal directly"),
                );
            }
        }

        // GCI72: SQL query inside loop
        if in_loop {
            if let Some(m) = SQL_EXEC_RE.find(code_line) {
                ctx.report(
                    "GCI72",
                    line_num,
                    m.start() + 1,
                    m.end() + 1,
                    "SQL query executed inside Rust loop; batch into a single query",
                );
            }
        }

        // GCI82: Unused `let mut x = <literal>;`
        if let Some(cap) = LET_MUT_CONST_RE.captures(code_line) {
            let var = cap.get(1).unwrap().as_str();
            let rhs = cap.get(2).unwrap().as_str().trim();
            let is_const_lit = rhs.starts_with("true")
                || rhs.starts_with("false")
                || rhs.starts_with('"')
                || rhs.starts_with('\'')
                || rhs
                    .chars()
                    .next()
                    .map(|c| c.is_ascii_digit())
                    .unwrap_or(false);
            if is_const_lit && !lex.is_var_reassigned_in_same_scope(line_num, var) {
                let (c, e) = find_substring_col(code_line, var);
                ctx.report(
                    "GCI82",
                    line_num,
                    c,
                    e,
                    format!("Mutable binding `let mut {var}` is never mutated; use immutable `let` or `const`"),
                );
            }
        }

        // GCI99: CSV crate reader/writer
        if let Some(m) = CSV_READER_RE.find(code_line) {
            ctx.report(
                "GCI99",
                line_num,
                m.start() + 1,
                m.end() + 1,
                "CSV streaming detected; consider compressed Parquet/Arrow (`parquet` crate) for large datasets",
            );
        }

        // RS-01: .collect::<Vec<_>>().len() / is_empty()
        if ctx.has_rule("RS-01") {
            if let Some(m) = NEEDLESS_COLLECT_RE.find(code_line) {
                ctx.report(
                    "RS-01",
                    line_num,
                    m.start() + 1,
                    m.end() + 1,
                    "Collecting iterator into `Vec` just to call `.len()`/`.is_empty()`; use `.count()` or `.next().is_none()`",
                );
            }
        }

        // RS-03: .to_string().as_str() redundant allocation
        if ctx.has_rule("RS-03") {
            if let Some(m) = TRIVIAL_TO_STR_RE.find(code_line) {
                ctx.report(
                    "RS-03",
                    line_num,
                    m.start() + 1,
                    m.end() + 1,
                    "Redundant `.to_string().as_str()` / `.to_owned().as_str()` allocates onto heap unnecessarily",
                );
            }
        }

        // RS-04: Unbuffered File::open/create inside loop
        if ctx.has_rule("RS-04") && in_loop && !has_buf_io {
            if let Some(m) = UNBUF_FILE_RE.find(code_line) {
                ctx.report(
                    "RS-04",
                    line_num,
                    m.start() + 1,
                    m.end() + 1,
                    "Direct `File` access inside loop without `BufReader`/`BufWriter` causes extra syscalls",
                );
            }
        }

        // RS-02: Blocking std::fs or std::thread::sleep inside async fn
        if ctx.has_rule("RS-02") && ASYNC_FN_RE.is_match(code_line) {
            let end_win = (idx + 8).min(lex.code_lines.len());
            for (sub_idx, sub) in lex.code_lines.iter().enumerate().take(end_win).skip(idx) {
                if let Some(m) = BLOCKING_IO_RE.find(sub) {
                    ctx.report(
                        "RS-02",
                        sub_idx + 1,
                        m.start() + 1,
                        m.end() + 1,
                        "Blocking std::fs / std::thread::sleep inside `async fn`; use `tokio::fs`/`tokio::time` or `spawn_blocking`",
                    );
                }
                if sub_idx > idx && sub.trim() == "}" {
                    break;
                }
            }
        }

        // GR491-API: async-graphql Schema::build without limit_depth/limit_complexity
        if ctx.has_rule("GR491-API") && code_line.contains("Schema::build(") && !has_gql_guard {
            let (c, e) = find_substring_col(code_line, "Schema::build");
            ctx.report(
                "GR491-API",
                line_num,
                c,
                e,
                "GraphQL `Schema::build` without `.limit_depth(...)` / `.limit_complexity(...)` permits unbounded query amplification",
            );
        }
    }

    // String checks (GCI74 AvoidFullSQLRequest, GCI24, GCI10, GCI203)
    for lit in &lex.strings {
        // Avoid flagging regex patterns themselves
        if lit.text.contains("\\s") || lit.text.contains("(?") {
            continue;
        }
        if is_select_star_sql(&lit.text) {
            ctx.report(
                "GCI74",
                lit.line,
                lit.col,
                lit.end_col,
                "Avoid `SELECT * FROM` queries; list explicit columns (Creedengo AvoidFullSQLRequest)",
            );
        } else if is_unbounded_select_sql(&lit.text) {
            ctx.report(
                "GCI24",
                lit.line,
                lit.col,
                lit.end_col,
                "Unbounded SQL SELECT query; add LIMIT / pagination",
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
                format!("Unoptimized image format `{img}`; prefer .svg or .webp"),
            );
        }
    }

    analyze_common_c_style_extensions(ctx, &lex);
}
