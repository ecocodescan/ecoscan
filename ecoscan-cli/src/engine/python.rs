use crate::engine::common::{
    check_unoptimized_svg, contains_heavy_image_ext, detect_cast_sql_issues,
    detect_multiple_if_else_chains, find_substring_col, is_select_star_sql,
    is_unbounded_select_sql, AnalysisContext, StringLit,
};
use regex::Regex;
use std::collections::{HashMap, HashSet};
use std::sync::LazyLock;

struct PyLexed {
    code_lines: Vec<String>,
    strings: Vec<PyStringLit>,
    loop_lines: Vec<bool>,
    loop_depths: Vec<usize>,
    in_no_grad_lines: Vec<bool>,
}

struct PyStringLit {
    lit: StringLit,
    is_fstring: bool,
}

impl PyLexed {
    fn parse(source: &str) -> Self {
        let bytes = source.as_bytes();
        let len = bytes.len();
        let mut out = vec![b' '; len];
        let mut strings = Vec::new();
        let mut i = 0usize;
        let mut line = 1usize;
        let mut line_start = 0usize;

        while i < len {
            let b = bytes[i];
            if b == b'\n' {
                out[i] = b'\n';
                line += 1;
                i += 1;
                line_start = i;
                continue;
            }
            if b == b'#' {
                while i < len && bytes[i] != b'\n' {
                    i += 1;
                }
                continue;
            }
            if b == b'"' || b == b'\'' {
                let prev = if i > 0 { bytes[i - 1] } else { b' ' };
                let is_fstring = prev == b'f' || prev == b'F';
                let quote = b;
                let is_triple = i + 2 < len && bytes[i + 1] == quote && bytes[i + 2] == quote;
                let start_line = line;
                let col = i - line_start + 1;

                if is_triple {
                    out[i] = quote;
                    i += 3;
                    let content_start = i;
                    while i < len {
                        if bytes[i] == b'\n' {
                            out[i] = b'\n';
                            line += 1;
                            i += 1;
                            line_start = i;
                        } else if i + 2 < len
                            && bytes[i] == quote
                            && bytes[i + 1] == quote
                            && bytes[i + 2] == quote
                        {
                            let raw = source[content_start..i].to_string();
                            strings.push(PyStringLit {
                                lit: StringLit {
                                    line: start_line,
                                    col,
                                    end_col: col + 4,
                                    text: raw.clone(),
                                    raw,
                                },
                                is_fstring,
                            });
                            out[i] = quote;
                            i += 3;
                            break;
                        } else {
                            i += 1;
                        }
                    }
                } else {
                    out[i] = quote;
                    i += 1;
                    let content_start = i;
                    while i < len {
                        let c = bytes[i];
                        if c == b'\\' && i + 1 < len {
                            i += 2;
                            continue;
                        }
                        if c == b'\n' {
                            out[i] = b'\n';
                            break;
                        }
                        if c == quote {
                            let raw = source[content_start..i].to_string();
                            let end_col = (i - line_start + 2).max(col + 1);
                            strings.push(PyStringLit {
                                lit: StringLit {
                                    line: start_line,
                                    col,
                                    end_col,
                                    text: raw.clone(),
                                    raw,
                                },
                                is_fstring,
                            });
                            out[i] = quote;
                            i += 1;
                            break;
                        }
                        i += 1;
                    }
                }
                continue;
            }
            out[i] = b;
            i += 1;
        }

        let code_only = String::from_utf8_lossy(&out).into_owned();
        let code_lines: Vec<String> = code_only.lines().map(|l| l.to_string()).collect();
        let (loop_lines, loop_depths) = compute_py_block_depths(&code_lines, |t| {
            t.starts_with("for ") || t.starts_with("async for ") || t.starts_with("while ")
        });
        let (in_no_grad_lines, _) = compute_py_block_depths(&code_lines, |t| {
            t.starts_with("with ")
                && (t.contains("torch.no_grad") || t.contains("torch.inference_mode"))
        });

        Self {
            code_lines,
            strings,
            loop_lines,
            loop_depths,
            in_no_grad_lines,
        }
    }

    fn in_loop(&self, line: usize) -> bool {
        self.loop_lines
            .get(line.saturating_sub(1))
            .copied()
            .unwrap_or(false)
    }

    fn loop_depth(&self, line: usize) -> usize {
        self.loop_depths
            .get(line.saturating_sub(1))
            .copied()
            .unwrap_or(0)
    }

    fn in_no_grad(&self, line: usize) -> bool {
        self.in_no_grad_lines
            .get(line.saturating_sub(1))
            .copied()
            .unwrap_or(false)
    }
}

fn indent_of(line: &str) -> usize {
    line.chars().take_while(|c| *c == ' ' || *c == '\t').count()
}

fn compute_py_block_depths<F: Fn(&str) -> bool>(
    code_lines: &[String],
    matcher: F,
) -> (Vec<bool>, Vec<usize>) {
    let mut res = vec![false; code_lines.len()];
    let mut depths = vec![0usize; code_lines.len()];
    let mut active_indents: Vec<usize> = Vec::new();

    for (idx, line) in code_lines.iter().enumerate() {
        let trimmed = line.trim();
        if trimmed.is_empty() {
            res[idx] = !active_indents.is_empty();
            depths[idx] = active_indents.len();
            continue;
        }
        let indent = indent_of(line);
        while let Some(&top) = active_indents.last() {
            if indent <= top {
                active_indents.pop();
            } else {
                break;
            }
        }
        if matcher(trimmed) && trimmed.ends_with(':') {
            active_indents.push(indent);
        }
        res[idx] = !active_indents.is_empty();
        depths[idx] = active_indents.len();
    }
    (res, depths)
}

static RANGE_CHECKS: LazyLock<Vec<(&str, Regex, &str)>> = LazyLock::new(|| {
    vec![
        (
            "ES-PY-01",
            Regex::new(r"\blen\s*\(\s*list\s*\(\s*range\s*\([^()]*\)\s*\)\s*\)").unwrap(),
            "Get the length of a range directly",
        ),
        (
            "ES-PY-02",
            Regex::new(r"\bsum\s*\(\s*list\s*\(\s*range\s*\([^()]*\)\s*\)\s*\)").unwrap(),
            "Sum a range without building a list",
        ),
        (
            "ES-PY-03",
            Regex::new(r"\bfor\s+\w+\s+in\s+list\s*\(\s*range\s*\([^()]*\)\s*\)\s*:").unwrap(),
            "Iterate over a range directly",
        ),
        (
            "ES-PY-04",
            Regex::new(r"\btuple\s*\(\s*list\s*\(\s*range\s*\([^()]*\)\s*\)\s*\)").unwrap(),
            "Build a tuple directly from a range",
        ),
        (
            "ES-PY-05",
            Regex::new(r"\bmin\s*\(\s*list\s*\(\s*range\s*\([^()]*\)\s*\)\s*\)").unwrap(),
            "Find the minimum directly on a range",
        ),
        (
            "ES-PY-06",
            Regex::new(r"\bmax\s*\(\s*list\s*\(\s*range\s*\([^()]*\)\s*\)\s*\)").unwrap(),
            "Find the maximum directly on a range",
        ),
        (
            "ES-PY-07",
            Regex::new(r"\bset\s*\(\s*list\s*\(\s*range\s*\([^()]*\)\s*\)\s*\)").unwrap(),
            "Build a set directly from a range",
        ),
    ]
});
static PY_GLOBAL_ASSIGN_RE: LazyLock<Regex> =
    LazyLock::new(|| Regex::new(r"^([a-zA-Z_][a-zA-Z0-9_]*)\s*=").unwrap());
static PY_GLOBAL_KW_RE: LazyLock<Regex> =
    LazyLock::new(|| Regex::new(r"^\s*global\s+([a-zA-Z_][a-zA-Z0-9_]*)").unwrap());
static PY_DEF_GET_SET_RE: LazyLock<Regex> =
    LazyLock::new(|| Regex::new(r"^\s+def\s+(get|set)_([a-zA-Z0-9_]+)\s*\(\s*self").unwrap());
static PY_FILE_OPEN_RE: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"\bopen\s*\(").unwrap());
static PY_SQL_EXEC_RE: LazyLock<Regex> =
    LazyLock::new(|| Regex::new(r"\.\s*(execute|executemany)\s*\(").unwrap());
static PY_CACHE_UNBOUNDED_RE: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(r"@(?:functools\.)?(?:cache\b|lru_cache\s*\(\s*maxsize\s*=\s*None\s*\))").unwrap()
});
static PY_FILTER_AFTER_SORT_RE: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(r"\bfilter\s*\([^,]+,\s*sorted\s*\(|\bfor\s+\w+\s+in\s+sorted\s*\([^)]+\)\s+if\b")
        .unwrap()
});
static PY_READ_CSV_RE: LazyLock<Regex> =
    LazyLock::new(|| Regex::new(r"\b(?:pd|pandas)\s*\.\s*read_csv\s*\(").unwrap());
static PY_CSV_USAGE_RE: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(r"\b(?:read_csv|to_csv|csv\.reader|csv\.writer|DictReader|DictWriter)\b").unwrap()
});
static PY_POW_SQ_RE: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(r"\*\*\s*2\b|\bmath\s*\.\s*pow\s*\([^,]+,\s*2(?:\.0)?\s*\)").unwrap()
});
static PY_CONV_LAYER_RE: LazyLock<Regex> =
    LazyLock::new(|| Regex::new(r"\bnn\s*\.\s*Conv(1d|2d|3d)\s*\(([^)]*)\)").unwrap());
static PY_BATCHNORM_RE: LazyLock<Regex> =
    LazyLock::new(|| Regex::new(r"\bnn\s*\.\s*BatchNorm(1d|2d|3d)\b").unwrap());
static PY_DATALOADER_RE: LazyLock<Regex> =
    LazyLock::new(|| Regex::new(r"\bDataLoader\s*\(([^)]*)\)").unwrap());
static PY_DICT_ITEMS_RE: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(r"^\s*for\s+([a-zA-Z_][a-zA-Z0-9_]*)\s*,\s*([a-zA-Z_][a-zA-Z0-9_]*)\s+in\s+.+\.\s*items\s*\(\s*\)\s*:").unwrap()
});
static PY_TORCH_FROM_NP_RE: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(r"\btorch\s*\.\s*(?:tensor|Tensor|from_numpy)\s*\(\s*(?:np|numpy)\s*\.").unwrap()
});
static PY_STR_CONCAT_LOOP_RE: LazyLock<Regex> =
    LazyLock::new(|| Regex::new(r#"^\s*[a-zA-Z_][a-zA-Z0-9_]*\s*\+=\s*(?:"|'|f"|f')"#).unwrap());
static PY_SQRT_RE: LazyLock<Regex> =
    LazyLock::new(|| Regex::new(r"\b(?:math|np|numpy)\s*\.\s*sqrt\s*\(").unwrap());
static PY_MATRIX_ACCUM_RE: LazyLock<Regex> =
    LazyLock::new(|| Regex::new(r"\[\s*[a-zA-Z_]\w*\s*\]\s*\[\s*[a-zA-Z_]\w*\s*\]\s*\+=").unwrap());
static PY_INSERT_ZERO_RE: LazyLock<Regex> =
    LazyLock::new(|| Regex::new(r"\.\s*insert\s*\(\s*0\s*,").unwrap());
static PY_CTRL_FLOW_EXCEPT_RE: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(r"^\s*except\s+(?:\([^)]*)?(KeyError|IndexError|AttributeError|StopIteration)\b")
        .unwrap()
});
static PY_WILDCARD_IMPORT_RE: LazyLock<Regex> =
    LazyLock::new(|| Regex::new(r"^\s*from\s+[a-zA-Z0-9_.]+\s+import\s+\*").unwrap());
static PY_LOG_CALL_RE: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(
        r"\b(?:logging|logger|log)\s*\.\s*(debug|info|warning|warn|error|critical)\s*\((.+)\)",
    )
    .unwrap()
});
static PY_DATACLASS_RE: LazyLock<Regex> =
    LazyLock::new(|| Regex::new(r"^\s*@dataclass(?:\(([^)]*)\))?").unwrap());
static PY_RF_RE: LazyLock<Regex> =
    LazyLock::new(|| Regex::new(r"\bRandomForest(?:Classifier|Regressor)\b").unwrap());
static PY_RANGE_LEN_RE: LazyLock<Regex> =
    LazyLock::new(|| Regex::new(r"\brange\s*\(\s*len\s*\(").unwrap());
static PY_EMPTY_LIST_RE: LazyLock<Regex> =
    LazyLock::new(|| Regex::new(r"^\s*([a-zA-Z_][a-zA-Z0-9_]*)\s*=\s*\[\s*\]").unwrap());
static PY_LIST_COMP_FOR_RE: LazyLock<Regex> =
    LazyLock::new(|| Regex::new(r"^\s*for\s+.+\s+in\s+\[[^\]]+\bfor\b[^\]]+\]\s*:").unwrap());
static PY_LOOP_INVARIANT_CALL_RE: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(
        r"\b(len|sum|sorted|list|tuple|set|dict|max|min)\s*\(\s*([a-zA-Z_][a-zA-Z0-9_]*)\s*\)",
    )
    .unwrap()
});
static PY_IDENT_RE: LazyLock<Regex> =
    LazyLock::new(|| Regex::new(r"\b([a-zA-Z_][a-zA-Z0-9_]*)\b").unwrap());

pub fn analyze(ctx: &mut AnalysisContext<'_>) {
    let lex = PyLexed::parse(ctx.source);
    let full_code = lex.code_lines.join("\n");

    // GCI2 (deprecated in Python, only runs if --include-deprecated)
    if ctx.has_rule("GCI2") {
        for (line, col, var, count) in detect_multiple_if_else_chains(&lex.code_lines, "elif") {
            ctx.report(
                "GCI2",
                line,
                col,
                col + 2,
                format!("Variable `{var}` tested in {count} if/elif/else branches"),
            );
        }
    }

    // Collect top-level global variable names for GCI4
    let mut module_globals = HashSet::new();
    for line in &lex.code_lines {
        if indent_of(line) == 0 {
            if let Some(cap) = PY_GLOBAL_ASSIGN_RE.captures(line) {
                let name = cap.get(1).unwrap().as_str();
                if !name.chars().all(|c| c.is_ascii_uppercase() || c == '_') {
                    module_globals.insert(name.to_string());
                }
            }
        }
    }

    let has_exists_guard = full_code.contains("os.path.isfile")
        || full_code.contains("os.path.exists")
        || full_code.contains(".exists()")
        || full_code.contains(".is_file()");
    let has_torch_eval = full_code.contains(".eval()");
    let uses_cuda = full_code.contains("cuda") || full_code.contains(".to(device");

    // Track empty list variables for GCI115
    let mut empty_list_vars: HashMap<String, usize> = HashMap::new();
    let mut in_def = false;
    let mut def_indent = 0usize;
    let mut def_params: HashSet<String> = HashSet::new();
    let mut def_locals: HashSet<String> = HashSet::new();
    let mut in_try_block = false;
    let mut try_indent = 0usize;

    for (idx, code_line) in lex.code_lines.iter().enumerate() {
        let line_num = idx + 1;
        let orig_line = ctx.lines.get(idx).copied().unwrap_or("");
        let trimmed = code_line.trim();
        let ind = indent_of(code_line);
        let in_loop = lex.in_loop(line_num);

        check_range_allocations(ctx, code_line, line_num);

        // Track function scope for GCI4
        if !trimmed.is_empty() && in_def && ind <= def_indent && !trimmed.starts_with("def ") {
            in_def = false;
            def_params.clear();
            def_locals.clear();
        }
        if trimmed.starts_with("def ") || trimmed.starts_with("async def ") {
            in_def = true;
            def_indent = ind;
            def_params.clear();
            def_locals.clear();
            if let (Some(p1), Some(p2)) = (trimmed.find('('), trimmed.rfind(')')) {
                for p in trimmed[p1 + 1..p2].split(',') {
                    let pname = p
                        .split(':')
                        .next()
                        .unwrap_or("")
                        .split('=')
                        .next()
                        .unwrap_or("")
                        .trim()
                        .trim_start_matches('*');
                    if !pname.is_empty() {
                        def_params.insert(pname.to_string());
                    }
                }
            }
        } else if in_def {
            if let Some(eq) = trimmed.find('=') {
                if !trimmed[..eq].contains('(') && !trimmed[eq..].starts_with("==") {
                    let lhs = trimmed[..eq]
                        .trim()
                        .trim_end_matches(&['+', '-', '*', '/'][..])
                        .trim();
                    if lhs.chars().all(|c| c.is_ascii_alphanumeric() || c == '_') {
                        def_locals.insert(lhs.to_string());
                    }
                }
            }
        }

        // GCI4: Global variable access inside functions
        if in_def {
            if let Some(cap) = PY_GLOBAL_KW_RE.captures(code_line) {
                let g = cap.get(1).unwrap().as_str();
                let m = cap.get(0).unwrap();
                ctx.report(
                    "GCI4",
                    line_num,
                    m.start() + 1,
                    m.end() + 1,
                    format!("`global {g}` used inside function; pass state as a parameter"),
                );
            } else if !trimmed.starts_with("def ")
                && !trimmed.starts_with("return ")
                && !module_globals.is_empty()
            {
                let mut reported_gci4 = false;
                for cap in PY_IDENT_RE.captures_iter(code_line) {
                    let id = cap.get(1).unwrap().as_str();
                    if module_globals.contains(id)
                        && !def_params.contains(id)
                        && !def_locals.contains(id)
                    {
                        let m = cap.get(1).unwrap();
                        ctx.report(
                            "GCI4",
                            line_num,
                            m.start() + 1,
                            m.end() + 1,
                            format!("Global variable `{id}` read inside function; pass it as a local argument"),
                        );
                        reported_gci4 = true;
                        break;
                    }
                }
                if !reported_gci4 {
                    if let Some((id, lit_col, lit_end)) = first_fstring_global(
                        &lex.strings,
                        line_num,
                        &module_globals,
                        &def_params,
                        &def_locals,
                    ) {
                        ctx.report(
                            "GCI4",
                            line_num,
                            lit_col,
                            lit_end,
                            format!("Global variable `{id}` read inside f-string in function; pass as parameter"),
                        );
                    }
                }
            }
        }

        // GCI7: Trivial get_/set_ methods in classes
        if let Some(cap) = PY_DEF_GET_SET_RE.captures(code_line) {
            if idx + 1 < lex.code_lines.len() {
                let next_trim = lex.code_lines[idx + 1].trim();
                let kind = cap.get(1).unwrap().as_str();
                let attr = cap.get(2).unwrap().as_str();
                let is_trivial = (kind == "get" && next_trim == format!("return self.{attr}"))
                    || (kind == "set" && next_trim.starts_with(&format!("self.{attr} =")));
                if is_trivial {
                    let m = cap.get(0).unwrap();
                    ctx.report(
                        "GCI7",
                        line_num,
                        m.start() + 1,
                        m.end() + 1,
                        format!("Trivial `{kind}_{attr}` accessor method; access `self.{attr}` directly"),
                    );
                }
            }
        }

        // Track try block for GCI35
        if !trimmed.is_empty()
            && in_try_block
            && ind <= try_indent
            && !trimmed.starts_with("except")
            && !trimmed.starts_with("finally")
        {
            in_try_block = false;
        }
        if trimmed == "try:" {
            in_try_block = true;
            try_indent = ind;
        }
        if in_try_block && PY_FILE_OPEN_RE.is_match(code_line) && !has_exists_guard {
            let (col, end_col) = find_substring_col(code_line, "open(");
            ctx.report(
                "GCI35",
                line_num,
                col,
                end_col,
                "File `open()` wrapped in `try/except`; check `os.path.isfile()` or `Path.is_file()` upfront",
            );
        }

        // GCI72: SQL query inside loop
        if in_loop {
            if let Some(m) = PY_SQL_EXEC_RE.find(code_line) {
                ctx.report(
                    "GCI72",
                    line_num,
                    m.start() + 1,
                    m.end() + 1,
                    "SQL query executed inside Python loop; batch queries outside loop",
                );
            }
        }

        // GCI89: Unlimited cache decorator
        if let Some(m) = PY_CACHE_UNBOUNDED_RE.find(code_line) {
            ctx.report(
                "GCI89",
                line_num,
                m.start() + 1,
                m.end() + 1,
                "Unlimited cache decorator (`@cache` / `maxsize=None`) can leak memory; specify bounded `maxsize`",
            );
        }

        // GCI91: Filter after sorted
        if let Some(m) = PY_FILTER_AFTER_SORT_RE.find(code_line) {
            ctx.report(
                "GCI91",
                line_num,
                m.start() + 1,
                m.end() + 1,
                "Filtering happens after `sorted()`; filter data before sorting",
            );
        }

        // GCI96: pd.read_csv without usecols
        if let Some(m) = PY_READ_CSV_RE.find(code_line) {
            let window = lex.code_lines[idx..(idx + 4).min(lex.code_lines.len())].join(" ");
            if !window.contains("usecols") {
                ctx.report(
                    "GCI96",
                    line_num,
                    m.start() + 1,
                    m.end() + 1,
                    "`pd.read_csv()` called without `usecols=` loads all CSV columns unnecessarily",
                );
            }
        }

        // GCI97: x**2 or math.pow(x, 2)
        if let Some(m) = PY_POW_SQ_RE.find(code_line) {
            ctx.report(
                "GCI97",
                line_num,
                m.start() + 1,
                m.end() + 1,
                "Squaring via `** 2` or `math.pow(x, 2)` is slower than direct multiplication `x * x`",
            );
        }

        // GCI99: CSV I/O instead of Parquet
        if let Some(m) = PY_CSV_USAGE_RE.find(code_line) {
            ctx.report(
                "GCI99",
                line_num,
                m.start() + 1,
                m.end() + 1,
                "Plain-text CSV I/O is heavier than binary columnar Parquet (`read_parquet` / `to_parquet`)",
            );
        }

        // GCI100: PyTorch model inference outside torch.no_grad()
        if has_torch_eval
            && !lex.in_no_grad(line_num)
            && !trimmed.starts_with("def ")
            && (code_line.contains("= model(") || code_line.contains("= net("))
        {
            let (col, end_col) = find_substring_col(code_line, "=");
            ctx.report(
                "GCI100",
                line_num,
                col,
                end_col,
                "PyTorch model inference after `.eval()` should be wrapped in `with torch.no_grad():`",
            );
        }

        // GCI101: Conv layer with bias before BatchNorm
        if let Some(cap) = PY_CONV_LAYER_RE.captures(code_line) {
            let args = cap.get(2).unwrap().as_str();
            let next_window = lex.code_lines[idx..(idx + 3).min(lex.code_lines.len())].join("\n");
            if PY_BATCHNORM_RE.is_match(&next_window)
                && !args.contains("bias=False")
                && !args.contains("bias = False")
            {
                let m = cap.get(0).unwrap();
                ctx.report(
                    "GCI101",
                    line_num,
                    m.start() + 1,
                    m.end() + 1,
                    "Conv layer followed by BatchNorm should specify `bias=False`",
                );
            }
        }

        // GCI102: DataLoader without pin_memory=True on GPU
        if let Some(cap) = PY_DATALOADER_RE.captures(code_line) {
            let window = lex.code_lines[idx..(idx + 6).min(lex.code_lines.len())].join(" ");
            if window.contains("pin_memory=False")
                || window.contains("pin_memory = False")
                || (uses_cuda && !window.contains("pin_memory"))
            {
                let m = cap.get(0).unwrap();
                ctx.report(
                    "GCI102",
                    line_num,
                    m.start() + 1,
                    m.end() + 1,
                    "PyTorch DataLoader with GPU should enable `pin_memory=True`",
                );
            }
        }

        // GCI103: dict.items() when only key or value is used in loop body
        if let Some(cap) = PY_DICT_ITEMS_RE.captures(code_line) {
            let k = cap.get(1).unwrap().as_str();
            let v = cap.get(2).unwrap().as_str();
            let mut body_lines = Vec::new();
            for next_line in &lex.code_lines[idx + 1..] {
                if !next_line.trim().is_empty() && indent_of(next_line) <= ind {
                    break;
                }
                body_lines.push(next_line.as_str());
            }
            let body = body_lines.join("\n");
            let used_k = ident_used(&body, k);
            let used_v = ident_used(&body, v);
            if (used_k && !used_v) || (used_v && !used_k) {
                let m = cap.get(0).unwrap();
                let missing = if !used_v { v } else { k };
                ctx.report(
                    "GCI103",
                    line_num,
                    m.start() + 1,
                    m.end() + 1,
                    format!("`.items()` unpacks unused variable `{missing}`; iterate `.keys()` or `.values()` instead"),
                );
            }
        }

        // GCI104: Creating PyTorch tensor from NumPy
        if let Some(m) = PY_TORCH_FROM_NP_RE.find(code_line) {
            ctx.report(
                "GCI104",
                line_num,
                m.start() + 1,
                m.end() + 1,
                "Converting NumPy array to PyTorch tensor; create tensor directly with `torch.rand`/`torch.zeros`/etc.",
            );
        }

        // GCI105: String concatenation += in loop
        if in_loop && PY_STR_CONCAT_LOOP_RE.is_match(orig_line) {
            let (col, end_col) = find_substring_col(orig_line, "+=");
            ctx.report(
                "GCI105",
                line_num,
                col,
                end_col,
                "String concatenation with `+=` inside loop; prefer `''.join(...)` or f-strings",
            );
        }

        // GCI106: Scalar sqrt in loop
        if in_loop {
            if let Some(m) = PY_SQRT_RE.find(code_line) {
                ctx.report(
                    "GCI106",
                    line_num,
                    m.start() + 1,
                    m.end() + 1,
                    "Scalar `sqrt()` called inside loop; vectorize with `numpy.sqrt(array)`",
                );
            }
        }

        // GCI107: Iterative matrix operations in nested loops
        if in_loop {
            if let Some(m) = PY_MATRIX_ACCUM_RE.find(code_line) {
                ctx.report(
                    "GCI107",
                    line_num,
                    m.start() + 1,
                    m.end() + 1,
                    "Iterative nested-loop matrix computation detected; vectorize with `np.dot` or `@`",
                );
            }
        }

        // GCI108: list.insert(0, val)
        if let Some(m) = PY_INSERT_ZERO_RE.find(code_line) {
            ctx.report(
                "GCI108",
                line_num,
                m.start() + 1,
                m.end() + 1,
                "Calling `.insert(0, ...)` shifts the list in O(N); use `collections.deque.appendleft()`",
            );
        }

        // GCI109: Exceptions used for control flow
        if let Some(cap) = PY_CTRL_FLOW_EXCEPT_RE.captures(code_line) {
            let ex = cap.get(1).unwrap().as_str();
            let mut body_re_raises = false;
            for next_line in &lex.code_lines[idx + 1..(idx + 5).min(lex.code_lines.len())] {
                if next_line.trim() == "raise" {
                    body_re_raises = true;
                }
            }
            if !body_re_raises {
                let m = cap.get(0).unwrap();
                ctx.report(
                    "GCI109",
                    line_num,
                    m.start() + 1,
                    m.end() + 1,
                    format!("Catching `{ex}` for control flow; prefer `.get()`, `in`, `getattr(..., default)`, or `next(it, default)`"),
                );
            }
        }

        // GCI110: Wildcard imports
        if let Some(m) = PY_WILDCARD_IMPORT_RE.find(code_line) {
            ctx.report(
                "GCI110",
                line_num,
                m.start() + 1,
                m.end() + 1,
                "Wildcard import `from ... import *` increases import time and namespace memory",
            );
        }

        // GCI111: Eager logging format interpolation
        if let Some(cap) = PY_LOG_CALL_RE.captures(orig_line) {
            let args = cap.get(2).unwrap().as_str();
            if args.contains("f\"")
                || args.contains("f'")
                || args.contains(".format(")
                || args.contains(" % ")
            {
                let m = cap.get(0).unwrap();
                ctx.report(
                    "GCI111",
                    line_num,
                    m.start() + 1,
                    m.end() + 1,
                    "Immediate string formatting in logging call; pass `%s` template and args lazily",
                );
            }
        }

        // GCI112: @dataclass without slots=True
        if let Some(cap) = PY_DATACLASS_RE.captures(code_line) {
            let args = cap.get(1).map(|m| m.as_str()).unwrap_or("");
            if !args.contains("slots=True") && !args.contains("slots = True") {
                let m = cap.get(0).unwrap();
                ctx.report(
                    "GCI112",
                    line_num,
                    m.start() + 1,
                    m.end() + 1,
                    "`@dataclass` defined without `slots=True` allocates per-instance `__dict__`",
                );
            }
        }

        // GCI113: RandomForest -> XGBoost
        if let Some(m) = PY_RF_RE.find(code_line) {
            ctx.report(
                "GCI113",
                line_num,
                m.start() + 1,
                m.end() + 1,
                "Consider `XGBClassifier`/`XGBRegressor` as a faster, lower-emission alternative to RandomForest",
            );
        }

        // GCI114: range(len(...))
        if let Some(m) = PY_RANGE_LEN_RE.find(code_line) {
            ctx.report(
                "GCI114",
                line_num,
                m.start() + 1,
                m.end() + 1,
                "Avoid `range(len(...))` pattern; iterate directly or use `enumerate()`",
            );
        }

        // GCI115: Simple empty list + for-loop append
        if let Some(cap) = PY_EMPTY_LIST_RE.captures(code_line) {
            empty_list_vars.insert(cap.get(1).unwrap().as_str().to_string(), line_num);
        }
        if in_loop {
            for (var, decl_line) in &empty_list_vars {
                if line_num > *decl_line
                    && line_num <= *decl_line + 4
                    && trimmed.starts_with(&format!("{var}.append("))
                {
                    let (col, end_col) = find_substring_col(code_line, ".append(");
                    ctx.report(
                        "GCI115",
                        line_num,
                        col,
                        end_col,
                        format!("Building `{var}` with `.append()` in simple loop; use a list comprehension"),
                    );
                    break;
                }
            }
        }

        // GCI404: List comprehension inside for-loop header
        if let Some(m) = PY_LIST_COMP_FOR_RE.find(code_line) {
            ctx.report(
                "GCI404",
                line_num,
                m.start() + 1,
                m.end() + 1,
                "List comprehension `[...]` in `for` loop header materializes full list; use generator `(...)`",
            );
        }

        // GCI620 (PR #402): Loop-invariant pure function call inside loop
        if in_loop {
            for cap in PY_LOOP_INVARIANT_CALL_RE.captures_iter(code_line) {
                let fn_name = cap.get(1).unwrap().as_str();
                let arg = cap.get(2).unwrap().as_str();
                if !is_arg_mutated_in_loop(&lex, idx, arg) {
                    let m = cap.get(0).unwrap();
                    ctx.report(
                        "GCI620",
                        line_num,
                        m.start() + 1,
                        m.end() + 1,
                        format!("Loop-invariant call `{fn_name}({arg})` inside loop; hoist outside the loop"),
                    );
                    break;
                }
            }
        }
    }

    // String-literal checks (SQL, SVG, Images)
    for py_lit in &lex.strings {
        let lit = &py_lit.lit;
        if is_select_star_sql(&lit.text) {
            ctx.report(
                "GCI74",
                lit.line,
                lit.col,
                lit.end_col,
                "Avoid `SELECT * FROM` queries; specify explicit columns",
            );
        } else if is_unbounded_select_sql(&lit.text) {
            ctx.report(
                "GCI24",
                lit.line,
                lit.col,
                lit.end_col,
                "SQL SELECT query lacks LIMIT / pagination",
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
        let _ = py_lit.is_fstring;
    }

    analyze_python_extensions(ctx, &lex);
}

static PY_ASYNC_BLOCKING_RE: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(
        r"\b(?:requests\.(?:get|post|put|delete|head)|urllib\.request\.urlopen|time\.sleep)\s*\(",
    )
    .unwrap()
});
static PY_LLM_CALL_RE: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(r"(?:\.(?:chat\.completions|completions|messages)\.create|\bgenerate_content)\s*\(")
        .unwrap()
});
static PY_SUBSECOND_SLEEP_RE: LazyLock<Regex> =
    LazyLock::new(|| Regex::new(r"\btime\.sleep\s*\(\s*0?\.\d+\s*\)").unwrap());
static PY_PRETRAINED_RE: LazyLock<Regex> =
    LazyLock::new(|| Regex::new(r"\.from_pretrained\s*\(").unwrap());
static PY_REDIS_SET_RE: LazyLock<Regex> =
    LazyLock::new(|| Regex::new(r"\b(?:redis(?:_client)?|r)\s*\.\s*set\s*\(").unwrap());
static PY_NO_STORE_RE: LazyLock<Regex> =
    LazyLock::new(|| Regex::new(r"(?i)cache[-_]control[^\n]*no-store").unwrap());

fn analyze_python_extensions(ctx: &mut AnalysisContext<'_>, lex: &PyLexed) {
    let mut in_async_def = false;
    let mut async_indent = 0usize;

    for (idx, code_line) in lex.code_lines.iter().enumerate() {
        let line_no = idx + 1;
        let orig_line = ctx.lines.get(idx).copied().unwrap_or("");
        let trimmed = code_line.trim();
        let ind = indent_of(code_line);

        if !trimmed.is_empty()
            && in_async_def
            && ind <= async_indent
            && !trimmed.starts_with("async def ")
        {
            in_async_def = false;
        }
        if trimmed.starts_with("async def ") {
            in_async_def = true;
            async_indent = ind;
        }

        // CAST-01: Empty Python except block (`except ...: pass` or body of only `pass`/`...`)
        if ctx.has_rule("CAST-01")
            && (trimmed.starts_with("except ") || trimmed.starts_with("except:"))
        {
            let after_colon = trimmed.split_once(':').map(|(_, r)| r.trim()).unwrap_or("");
            let is_empty_inline = after_colon == "pass" || after_colon == "...";
            let is_empty_next = after_colon.is_empty()
                && lex
                    .code_lines
                    .get(idx + 1)
                    .map(|next| {
                        let nt = next.trim();
                        indent_of(next) > ind && (nt == "pass" || nt == "...")
                    })
                    .unwrap_or(false);
            if is_empty_inline || is_empty_next {
                let (c, e) = find_substring_col(orig_line, "except");
                ctx.report(
                    "CAST-01",
                    line_no,
                    c,
                    e,
                    "Empty `except` block silently swallows errors with `pass`/`...`",
                );
            }
        }

        // CAST-03: File open() directly inside loop
        if ctx.has_rule("CAST-03") && lex.in_loop(line_no) {
            if let Some(m) = PY_FILE_OPEN_RE.find(code_line) {
                ctx.report(
                    "CAST-03",
                    line_no,
                    m.start() + 1,
                    m.end() + 1,
                    "`open()` executed inside a loop; load or cache file handles outside the loop",
                );
            }
        }

        // CAST-05: Deeply nested Python loops (depth >= 3)
        if ctx.has_rule("CAST-05")
            && (trimmed.starts_with("for ")
                || trimmed.starts_with("async for ")
                || trimmed.starts_with("while "))
            && lex.loop_depth(line_no) >= 3
        {
            let (c, e) = find_substring_col(
                orig_line,
                trimmed.split_whitespace().next().unwrap_or("for"),
            );
            ctx.report(
                "CAST-05",
                line_no,
                c,
                e,
                format!(
                    "Deeply nested Python loop (depth {}); flatten or index data in a dict/set",
                    lex.loop_depth(line_no)
                ),
            );
        }

        // GSF-01: Blocking synchronous HTTP/sleep inside async def
        if in_async_def && ctx.has_rule("GSF-01") {
            if let Some(m) = PY_ASYNC_BLOCKING_RE.find(code_line) {
                ctx.report(
                    "GSF-01",
                    line_no,
                    m.start() + 1,
                    m.end() + 1,
                    "Blocking synchronous call inside `async def` stalls the asyncio event loop; use httpx/aiohttp or asyncio.sleep",
                );
            }
        }

        // GSF-07: LLM API call inside loop
        if lex.in_loop(line_no) && ctx.has_rule("GSF-07") {
            if let Some(m) = PY_LLM_CALL_RE.find(code_line) {
                ctx.report(
                    "GSF-07",
                    line_no,
                    m.start() + 1,
                    m.end() + 1,
                    "LLM inference call executed inside a Python loop; batch prompts or deduplicate calls",
                );
            }
        }

        // GMT-03: tight sub-second time.sleep inside loop
        if lex.in_loop(line_no) && ctx.has_rule("GMT-03") {
            if let Some(m) = PY_SUBSECOND_SLEEP_RE.find(code_line) {
                ctx.report(
                    "GMT-03",
                    line_no,
                    m.start() + 1,
                    m.end() + 1,
                    "Tight sub-second `time.sleep` inside loop causes high wakeup power drain",
                );
            }
        }

        // RGESN-6.2: Cache-Control no-store
        if ctx.has_rule("RGESN-6.2")
            && !orig_line.trim_start().starts_with('#')
            && PY_NO_STORE_RE.is_match(orig_line)
        {
            let (c, e) = find_substring_col(orig_line, "no-store");
            ctx.report(
                "RGESN-6.2",
                line_no,
                c,
                e,
                "Response disables HTTP cache with `no-store`; enable revalidation or bounded max-age",
            );
        }

        // RGESN-7.2: Redis set without TTL
        if ctx.has_rule("RGESN-7.2") {
            if let Some(m) = PY_REDIS_SET_RE.find(code_line) {
                let lower = code_line.to_ascii_lowercase();
                if !lower.contains("ex=")
                    && !lower.contains("px=")
                    && !lower.contains("exat=")
                    && !lower.contains("ttl")
                {
                    ctx.report(
                        "RGESN-7.2",
                        line_no,
                        m.start() + 1,
                        m.end() + 1,
                        "Cache entry written without `ex=`/`px=` TTL expiration",
                    );
                }
            }
        }

        // RGESN-9.6: Large Transformers model load without quantization or reduced precision
        if ctx.has_rule("RGESN-9.6") {
            if let Some(m) = PY_PRETRAINED_RE.find(code_line) {
                let window = lex.code_lines[idx..(idx + 4).min(lex.code_lines.len())].join(" ");
                let lower = window.to_ascii_lowercase();
                if !lower.contains("load_in_8bit")
                    && !lower.contains("load_in_4bit")
                    && !lower.contains("quantization_config")
                    && !lower.contains("torch_dtype")
                {
                    ctx.report(
                        "RGESN-9.6",
                        line_no,
                        m.start() + 1,
                        m.end() + 1,
                        "Model `.from_pretrained()` loads full-precision weights; pass quantization_config or reduced torch_dtype",
                    );
                }
            }
        }
    }

    let check_cast_sql = ctx.has_rule("CAST-06")
        || ctx.has_rule("CAST-07")
        || ctx.has_rule("CAST-08")
        || ctx.has_rule("CAST-09")
        || ctx.has_rule("CAST-10");
    if check_cast_sql {
        for py_lit in &lex.strings {
            let lit = &py_lit.lit;
            if lit.text.contains("\\s") || lit.text.contains("(?") {
                continue;
            }
            detect_cast_sql_issues(ctx, &lit.text, lit.line, lit.col, lit.end_col);
        }
    }

    detect_ai_and_web_rules(ctx, lex);
}

fn detect_ai_and_web_rules(ctx: &mut AnalysisContext<'_>, lex: &PyLexed) {
    let lower_src = ctx.source.to_ascii_lowercase();
    let has_gzip = lex
        .code_lines
        .iter()
        .any(|l| l.contains("GZipMiddleware") || l.contains("Compress("));
    let has_gql_guard = lower_src.contains("depth")
        || lower_src.contains("complexity")
        || lower_src.contains("max_depth");

    for (idx, line) in lex.code_lines.iter().enumerate() {
        let line_no = idx + 1;
        let win = lex.code_lines[idx..(idx + 6).min(lex.code_lines.len())].join(" ");

        if ctx.has_rule("AI-01")
            && line.contains("DataLoader(")
            && (!win.contains("num_workers") || !win.contains("pin_memory"))
        {
            let (c, e) = find_substring_col(line, "DataLoader");
            ctx.report(
                "AI-01",
                line_no,
                c,
                e,
                "PyTorch `DataLoader` should configure `num_workers > 0` and `pin_memory=True` to avoid starving GPUs",
            );
        }

        // AI-02: optimizer.zero_grad() without set_to_none=True
        if ctx.has_rule("AI-02")
            && line.contains(".zero_grad(")
            && !win.contains("set_to_none=True")
        {
            let (c, e) = find_substring_col(line, "zero_grad");
            ctx.report(
                "AI-02",
                line_no,
                c,
                e,
                "Pass `set_to_none=True` to `.zero_grad()` to eliminate redundant tensor zeroing kernels",
            );
        }

        // AI-03: LLM inference call without max_tokens / max_new_tokens
        if ctx.has_rule("AI-03")
            && (line.contains("chat.completions.create(")
                || line.contains("messages.create(")
                || (line.contains("model.generate(") && lower_src.contains("transformers")))
            && !win.contains("max_tokens")
            && !win.contains("max_new_tokens")
        {
            let (c, e) = find_substring_col(line, "(");
            ctx.report(
                "AI-03",
                line_no,
                c,
                e,
                "LLM generation call omits explicit `max_tokens` / `max_new_tokens` cap",
            );
        }

        // WSG-4.3: FastAPI / Flask server missing GZip compression middleware
        if ctx.has_rule("WSG-4.3")
            && (line.contains("FastAPI(") || line.contains("Flask("))
            && !has_gzip
        {
            let (c, e) = find_substring_col(line, "(");
            ctx.report(
                "WSG-4.3",
                line_no,
                c,
                e,
                "Web API app omits `GZipMiddleware` / compression middleware",
            );
        }

        // GR491-API: Python GraphQL Schema missing query depth/complexity limit
        if ctx.has_rule("GR491-API")
            && (line.contains("strawberry.Schema(")
                || line.contains("graphene.Schema(")
                || line.contains("make_executable_schema("))
            && !has_gql_guard
        {
            let (c, e) = find_substring_col(line, "Schema");
            ctx.report(
                "GR491-API",
                line_no,
                c,
                e,
                "GraphQL Schema omits depth/complexity validation limits",
            );
        }
    }
}

fn ident_used(body: &str, name: &str) -> bool {
    PY_IDENT_RE
        .captures_iter(body)
        .any(|c| c.get(1).map(|m| m.as_str() == name).unwrap_or(false))
}

fn first_fstring_global<'a>(
    strings: &'a [PyStringLit],
    line_num: usize,
    module_globals: &HashSet<String>,
    def_params: &HashSet<String>,
    def_locals: &HashSet<String>,
) -> Option<(&'a str, usize, usize)> {
    for py_lit in strings
        .iter()
        .filter(|s| s.is_fstring && s.lit.line == line_num)
    {
        for cap in PY_IDENT_RE.captures_iter(&py_lit.lit.text) {
            let id = cap.get(1).unwrap().as_str();
            if module_globals.contains(id) && !def_params.contains(id) && !def_locals.contains(id) {
                return Some((id, py_lit.lit.col, py_lit.lit.end_col));
            }
        }
    }
    None
}

fn is_arg_mutated_in_loop(lex: &PyLexed, idx: usize, arg: &str) -> bool {
    for i in idx.saturating_sub(3)..(idx + 5).min(lex.code_lines.len()) {
        if !lex.in_loop(i + 1) {
            continue;
        }
        let l = &lex.code_lines[i];
        if l.contains(&format!("{arg}.append("))
            || l.contains(&format!("{arg}.extend("))
            || l.contains(&format!("{arg}.pop("))
            || l.contains(&format!("{arg}.remove("))
            || l.contains(&format!("{arg}.add("))
            || l.contains(&format!("{arg} ="))
            || l.contains(&format!("{arg} +="))
        {
            return true;
        }
    }
    false
}

fn check_range_allocations(ctx: &mut AnalysisContext<'_>, code_line: &str, line_num: usize) {
    if code_line.contains("range") && code_line.contains("list") {
        for (id, re, title) in RANGE_CHECKS.iter() {
            for hit in re.find_iter(code_line) {
                if !code_line[..hit.start()].trim_end().ends_with('.') {
                    ctx.report(
                        id,
                        line_num,
                        hit.start() + 1,
                        hit.end() + 1,
                        title.to_string(),
                    );
                }
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::model::{Language, RuleMetadata};
    use crate::registry::all_rules;
    use std::path::Path;

    #[test]
    fn detects_python_cast_gsf_rgesn_and_gmt_rules() {
        let src = "\
async def handler():
    requests.get('https://example.com')

try:
    risky()
except Exception:
    pass

model = AutoModel.from_pretrained('llama-7b')
for a in [1]:
    for b in [2]:
        for c in [3]:
            time.sleep(0.05)
";
        let rules: Vec<&'static RuleMetadata> = all_rules()
            .iter()
            .filter(|r| r.languages.contains(&Language::Python))
            .collect();
        let mut ctx = AnalysisContext::new(Path::new("svc.py"), Language::Python, src, rules);
        analyze(&mut ctx);
        let ids: Vec<&str> = ctx.issues.iter().map(|i| i.rule_id.as_str()).collect();
        assert!(ids.contains(&"GSF-01"));
        assert!(ids.contains(&"CAST-01"));
        assert!(ids.contains(&"RGESN-9.6"));
        assert!(ids.contains(&"CAST-05"));
        assert!(ids.contains(&"GMT-03"));
    }
}
