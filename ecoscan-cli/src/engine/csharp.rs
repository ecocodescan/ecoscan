use crate::engine::common::{
    analyze_common_c_style_extensions, contains_heavy_image_ext, detect_multiple_if_else_chains,
    find_substring_col, is_select_star_sql, is_unbounded_select_sql, AnalysisContext, CLexed,
};
use regex::Regex;
use std::collections::HashSet;
use std::sync::LazyLock;

static FOR_COND_RE: LazyLock<Regex> =
    LazyLock::new(|| Regex::new(r"\bfor\s*\([^;]*;([^;]+);").unwrap());
static ANY_CALL_RE: LazyLock<Regex> =
    LazyLock::new(|| Regex::new(r"\b([a-zA-Z_][a-zA-Z0-9_]*)\s*\(").unwrap());
static CS_SQL_EXEC_RE: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(r"\.\s*(ExecuteReader|ExecuteNonQuery|ExecuteScalar|ExecuteReaderAsync|ExecuteNonQueryAsync|FromSqlRaw|ExecuteSqlRaw)\s*\(").unwrap()
});
static CS_STR_CONCAT_RE: LazyLock<Regex> =
    LazyLock::new(|| Regex::new(r"\b([a-zA-Z_][a-zA-Z0-9_]*)\s*\+=").unwrap());
static CS_STRUCT_RE: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(r"\b(?:public|internal|private|protected)?\s*(?:readonly\s+|ref\s+|partial\s+)*struct\s+([A-Z][a-zA-Z0-9_]*)").unwrap()
});
static CS_CLASS_RE: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(r"^\s*(?:(public|internal|private|protected)\s+)?(static\s+|abstract\s+|sealed\s+|partial\s+)*class\s+([A-Z][a-zA-Z0-9_]*)").unwrap()
});
static CS_INHERIT_RE: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(r"\b(?:class|record)\s+\w+\s*:\s*([A-Z][a-zA-Z0-9_,\s]+)").unwrap()
});
static CS_CONST_CAND_RE: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(r"^\s*(int|long|double|float|bool|char|byte|short|decimal|string)\s+([a-zA-Z_][a-zA-Z0-9_]*)\s*=\s*(.+);").unwrap()
});
static CS_ENUM_TOSTRING_RE: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(r"\b([A-Z][a-zA-Z0-9_]*\.[A-Z][a-zA-Z0-9_]*)\s*\.\s*ToString\s*\(\s*\)").unwrap()
});
static CS_ASYNC_VOID_RE: LazyLock<Regex> =
    LazyLock::new(|| Regex::new(r"\basync\s+void\s+([a-zA-Z_][a-zA-Z0-9_]*)\s*\(").unwrap());
static CS_GC_COLLECT_RE: LazyLock<Regex> =
    LazyLock::new(|| Regex::new(r"\bGC\s*\.\s*Collect\s*\(([^)]*)\)").unwrap());
static CS_LINQ_INDEXER_RE: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(r"\.\s*(First|Last)\s*\(\s*\)|\.\s*ElementAt\s*\(\s*[^,)]+\s*\)").unwrap()
});
static CS_ASYNC_DISP_USING_RE: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(r"^\s*using\s+(?:var\s+\w+\s*=\s*new\s+|\(\s*var\s+\w+\s*=\s*new\s+)(MemoryStream|FileStream|StreamWriter|StreamReader|BinaryWriter|BinaryReader|SqlConnection|DbContext|HttpResponseMessage|GZipStream|DeflateStream)\b").unwrap()
});
static CS_SELECT_CAST_RE: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(r"\.\s*Select\s*\(\s*([a-zA-Z_]\w*)\s*=>\s*\(\s*[A-Za-z_][A-Za-z0-9_<>?]*\s*\)\s*[a-zA-Z_]\w*\s*\)").unwrap()
});
static CS_ORDER_WHERE_CHAIN_RE: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(r"(?s)\.\s*(OrderBy|OrderByDescending)\s*\([^)]*\)(?:\s*\.\s*ThenBy(?:Descending)?\s*\([^)]*\))*\s*\.\s*Where\s*\(").unwrap()
});
static CS_LINQ_QUERY_ORDER_WHERE_RE: LazyLock<Regex> =
    LazyLock::new(|| Regex::new(r"(?s)\borderby\b[^;]*\bwhere\b").unwrap());
static CS_EMPTY_STR_CMP_RE: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(r#"([a-zA-Z_][a-zA-Z0-9_.]*)\s*(?:==|!=)\s*(?:""|string\.Empty\b)"#).unwrap()
});
static CS_ASYNC_SINGLE_AWAIT_RE: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(r"(?s)\basync\s+Task(?:<[^>]+>)?\s+([a-zA-Z_][a-zA-Z0-9_]*)\s*\([^)]*\)\s*\{\s*(?:return\s+)?await\s+[^;{}]+;\s*\}").unwrap()
});
static CS_AS_CAST_RE: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(r"\bvar\s+([a-zA-Z_]\w*)\s*=\s*([a-zA-Z_][a-zA-Z0-9_.]*)\s+as\s+([A-Za-z_][A-Za-z0-9_<>?]*)\s*;").unwrap()
});

pub fn analyze(ctx: &mut AnalysisContext<'_>) {
    let lex = CLexed::parse(ctx.source, false, false);
    let full_code = &lex.code_only;

    if ctx.has_rule("GCI2") {
        for (line, col, var, count) in detect_multiple_if_else_chains(&lex.code_lines, "else if") {
            ctx.report(
                "GCI2",
                line,
                col,
                col + 2,
                format!("Variable `{var}` tested in {count} if/else-if branches; prefer `switch`"),
            );
        }
    }

    // Collect inherited base class names for GCI85
    let mut inherited_types: HashSet<String> = HashSet::new();
    for cap in CS_INHERIT_RE.captures_iter(full_code) {
        for base in cap.get(1).unwrap().as_str().split(',') {
            let name = base.trim().split('<').next().unwrap_or("").trim();
            if !name.is_empty() {
                inherited_types.insert(name.to_string());
            }
        }
    }

    // Track string variables for GCI75
    let mut string_vars: HashSet<String> = HashSet::new();
    for line in &lex.code_lines {
        if let Some(cap) = CS_CONST_CAND_RE.captures(line) {
            if cap.get(1).unwrap().as_str() == "string" {
                string_vars.insert(cap.get(2).unwrap().as_str().to_string());
            }
        }
    }

    // Multi-line checks on full_code (GCI91, GCI93)
    for m in CS_ORDER_WHERE_CHAIN_RE.find_iter(full_code) {
        let line = full_code[..m.start()]
            .bytes()
            .filter(|&b| b == b'\n')
            .count()
            + 1;
        ctx.report(
            "GCI91",
            line,
            1,
            20,
            "LINQ `.OrderBy()` called before `.Where()`; filter elements before sorting",
        );
    }
    for m in CS_LINQ_QUERY_ORDER_WHERE_RE.find_iter(full_code) {
        let line = full_code[..m.start()]
            .bytes()
            .filter(|&b| b == b'\n')
            .count()
            + 1;
        ctx.report(
            "GCI91",
            line,
            1,
            20,
            "LINQ query syntax `orderby` placed before `where`; filter before sorting",
        );
    }
    for cap in CS_ASYNC_SINGLE_AWAIT_RE.captures_iter(full_code) {
        let m = cap.get(0).unwrap();
        let name = cap.get(1).unwrap().as_str();
        let line = full_code[..m.start()]
            .bytes()
            .filter(|&b| b == b'\n')
            .count()
            + 1;
        ctx.report(
            "GCI93",
            line,
            1,
            20,
            format!("Async method `{name}` only awaits a single expression; remove `async` and return the `Task` directly"),
        );
    }

    let mut in_async_method = false;
    let mut async_depth = 0isize;

    for (idx, code_line) in lex.code_lines.iter().enumerate() {
        let line_num = idx + 1;
        let orig_line = ctx.lines.get(idx).copied().unwrap_or("");
        let in_loop = lex.in_loop(line_num);

        if code_line.contains("async ")
            && (code_line.contains("Task") || code_line.contains(" void "))
        {
            in_async_method = true;
            async_depth = 0;
        }
        if in_async_method {
            for ch in code_line.chars() {
                if ch == '{' {
                    async_depth += 1;
                } else if ch == '}' {
                    async_depth -= 1;
                    if async_depth <= 0 {
                        in_async_method = false;
                    }
                }
            }
        }

        // GCI69: Function call in for loop condition
        if let Some(cond_cap) = FOR_COND_RE.captures(code_line) {
            let cond = cond_cap.get(1).unwrap();
            if let Some(fm) = ANY_CALL_RE.captures(cond.as_str()) {
                let fn_name = fm.get(1).unwrap().as_str();
                let m = fm.get(0).unwrap();
                let col = cond.start() + m.start() + 1;
                ctx.report(
                    "GCI69",
                    line_num,
                    col,
                    col + m.len(),
                    format!("Function `{fn_name}()` called in loop condition on every iteration"),
                );
            }
        }

        // GCI72: SQL query inside loop
        if in_loop {
            if let Some(m) = CS_SQL_EXEC_RE.find(code_line) {
                ctx.report(
                    "GCI72",
                    line_num,
                    m.start() + 1,
                    m.end() + 1,
                    "SQL query executed inside C# loop; use a single bulk query",
                );
            }
            if let Some(cap) = CS_STR_CONCAT_RE.captures(code_line) {
                let var = cap.get(1).unwrap().as_str();
                if string_vars.contains(var) || orig_line.contains('"') {
                    let m = cap.get(0).unwrap();
                    ctx.report(
                        "GCI75",
                        line_num,
                        m.start() + 1,
                        m.end() + 1,
                        format!("String `{var}` concatenated with `+=` inside loop; use `StringBuilder`"),
                    );
                }
            }
        }

        // GCI81: struct without [StructLayout]
        if let Some(cap) = CS_STRUCT_RE.captures(code_line) {
            let name = cap.get(1).unwrap().as_str();
            let prev = lex.code_lines[idx.saturating_sub(2)..=idx].join(" ");
            if !prev.contains("StructLayout") {
                let m = cap.get(0).unwrap();
                ctx.report(
                    "GCI81",
                    line_num,
                    m.start() + 1,
                    m.end() + 1,
                    format!("Struct `{name}` missing `[StructLayout(LayoutKind.Auto)]` attribute"),
                );
            }
        }

        // GCI82: Local primitive/string variable that can be made const
        if let Some(cap) = CS_CONST_CAND_RE.captures(code_line) {
            if !code_line.contains("const ")
                && !code_line.contains("readonly ")
                && !code_line.trim_start().starts_with("for")
            {
                let var = cap.get(2).unwrap().as_str();
                let rhs = orig_line.split('=').nth(1).unwrap_or("").trim();
                let is_const_lit = rhs.starts_with('"')
                    || rhs.starts_with('\'')
                    || rhs.starts_with("true")
                    || rhs.starts_with("false")
                    || rhs
                        .chars()
                        .next()
                        .map(|c| c.is_ascii_digit())
                        .unwrap_or(false);
                if is_const_lit && !lex.is_var_reassigned_in_same_scope(line_num, var) {
                    let (col, end_col) = find_substring_col(code_line, var);
                    ctx.report(
                        "GCI82",
                        line_num,
                        col,
                        end_col,
                        format!("Variable `{var}` is never reassigned and can be declared `const`"),
                    );
                }
            }
        }

        // GCI83: Enum.Value.ToString() -> nameof(...)
        if let Some(cap) = CS_ENUM_TOSTRING_RE.captures(code_line) {
            let expr = cap.get(1).unwrap().as_str();
            let m = cap.get(0).unwrap();
            ctx.report(
                "GCI83",
                line_num,
                m.start() + 1,
                m.end() + 1,
                format!("Replace `{expr}.ToString()` with compile-time `nameof({expr})`"),
            );
        }

        // GCI84: async void
        if let Some(cap) = CS_ASYNC_VOID_RE.captures(code_line) {
            let m = cap.get(0).unwrap();
            let name = cap.get(1).unwrap().as_str();
            ctx.report(
                "GCI84",
                line_num,
                m.start() + 1,
                m.end() + 1,
                format!("Method `{name}` is `async void`; return `async Task` instead"),
            );
        }

        // GCI85: Make type sealed
        if let Some(cap) = CS_CLASS_RE.captures(code_line) {
            let visibility = cap.get(1).map(|m| m.as_str()).unwrap_or("");
            let mods = cap.get(2).map(|m| m.as_str()).unwrap_or("");
            let cls_name = cap.get(3).unwrap().as_str();
            if !mods.contains("sealed")
                && !mods.contains("abstract")
                && !mods.contains("static")
                && !inherited_types.contains(cls_name)
            {
                let class_window =
                    lex.code_lines[idx..(idx + 30).min(lex.code_lines.len())].join("\n");
                let is_public_virtual =
                    visibility == "public" && class_window.contains(" virtual ");
                if !is_public_virtual {
                    let m = cap.get(0).unwrap();
                    ctx.report(
                        "GCI85",
                        line_num,
                        m.start() + 1,
                        m.end() + 1,
                        format!("Class `{cls_name}` is not inherited in file; mark `sealed` for JIT devirtualization"),
                    );
                }
            }
        }

        // GCI86: GC.Collect()
        if let Some(cap) = CS_GC_COLLECT_RE.captures(code_line) {
            let args = cap.get(1).unwrap().as_str().trim();
            let is_gen_zero = args == "0"
                || args.starts_with("0,")
                || args.starts_with("generation: 0")
                || args.starts_with("generation:0");
            if !is_gen_zero {
                let m = cap.get(0).unwrap();
                ctx.report(
                    "GCI86",
                    line_num,
                    m.start() + 1,
                    m.end() + 1,
                    "Avoid calling `GC.Collect()` which forces expensive blocking garbage collection",
                );
            }
        }

        // GCI87: Collection indexer instead of First() / Last() / ElementAt()
        if let Some(m) = CS_LINQ_INDEXER_RE.find(code_line) {
            ctx.report(
                "GCI87",
                line_num,
                m.start() + 1,
                m.end() + 1,
                "Prefer direct collection indexer (`[0]`, `[^1]`, `[idx]`) instead of LINQ First/Last/ElementAt",
            );
        }

        // GCI88: Dispose IAsyncDisposable asynchronously in async method
        if in_async_method {
            if let Some(cap) = CS_ASYNC_DISP_USING_RE.captures(code_line) {
                if !code_line.trim_start().starts_with("await ") {
                    let ty = cap.get(1).unwrap().as_str();
                    let m = cap.get(0).unwrap();
                    ctx.report(
                        "GCI88",
                        line_num,
                        m.start() + 1,
                        m.end() + 1,
                        format!("`{ty}` supports `IAsyncDisposable`; use `await using` inside async method"),
                    );
                }
            }
        }

        // GCI90: Select(x => (T)x) -> Cast<T>()
        if let Some(m) = CS_SELECT_CAST_RE.find(code_line) {
            ctx.report(
                "GCI90",
                line_num,
                m.start() + 1,
                m.end() + 1,
                "Use `.Cast<T>()` instead of `.Select(x => (T)x)`",
            );
        }

        // GCI92: s == "" or s == string.Empty
        if let Some(cap) = CS_EMPTY_STR_CMP_RE.captures(orig_line) {
            if !orig_line.trim_start().starts_with("//") {
                let var = cap.get(1).unwrap().as_str();
                let m = cap.get(0).unwrap();
                ctx.report(
                    "GCI92",
                    line_num,
                    m.start() + 1,
                    m.end() + 1,
                    format!("Use `{var}.Length == 0` instead of comparing with empty string"),
                );
            }
        }

        // GCI95-CS (PR #399): var x = obj as Type; if (x != null)
        if let Some(cap) = CS_AS_CAST_RE.captures(code_line) {
            let var = cap.get(1).unwrap().as_str();
            let src = cap.get(2).unwrap().as_str();
            let ty = cap.get(3).unwrap().as_str();
            let next_lines = lex.code_lines[idx + 1..(idx + 3).min(lex.code_lines.len())].join(" ");
            if next_lines.contains(&format!("if ({var} != null)"))
                || next_lines.contains(&format!("if({var} != null)"))
                || next_lines.contains(&format!("if ({var} is not null)"))
            {
                let m = cap.get(0).unwrap();
                ctx.report(
                    "GCI95-CS",
                    line_num,
                    m.start() + 1,
                    m.end() + 1,
                    format!("Replace `as` + null check with pattern matching: `if ({src} is {ty} {var})`"),
                );
            }
        }
    }

    for lit in &lex.strings {
        if is_select_star_sql(&lit.text) {
            ctx.report(
                "GCI74",
                lit.line,
                lit.col,
                lit.end_col,
                "Avoid `SELECT * FROM` SQL queries; select only required columns",
            );
        } else if is_unbounded_select_sql(&lit.text) {
            ctx.report(
                "GCI24",
                lit.line,
                lit.col,
                lit.end_col,
                "Unbounded SQL SELECT query; add TOP / FETCH FIRST / Take()",
            );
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
        if lit.text.to_ascii_lowercase().ends_with(".csv") {
            ctx.report(
                "GCI99",
                lit.line,
                lit.col,
                lit.end_col,
                "CSV data reference; prefer compressed Parquet for large analytical I/O",
            );
        }
    }

    analyze_common_c_style_extensions(ctx, &lex);
}
