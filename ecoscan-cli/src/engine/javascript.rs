use crate::engine::common::{
    analyze_common_c_style_extensions, check_unoptimized_svg, contains_heavy_image_ext,
    detect_multiple_if_else_chains, find_substring_col, is_select_star_sql,
    is_unbounded_select_sql, AnalysisContext, CLexed,
};
use regex::Regex;
use std::collections::HashMap;
use std::sync::LazyLock;

static IMPORT_WHOLE_LIB_RE: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(r#"(?:import\s+[^;]+\s+from\s+|require\s*\(\s*)["'](lodash|underscore|moment)["']"#)
        .unwrap()
});
static IMPORT_NUM_FMT_RE: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(r#"(?:import\s+[^;]+\s+from\s+|require\s*\(\s*)["'](numbro|numerable|numeral|javascript-number-formatter)["']"#)
        .unwrap()
});
static DOM_QUERY_RE: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(r#"\bdocument\s*\.\s*(getElementById|querySelector|querySelectorAll|getElementsByClassName|getElementsByTagName)\s*\(\s*["']([^"']+)["']\s*\)"#)
        .unwrap()
});
static STYLE_ASSIGN_RE: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(r"\b([a-zA-Z_$][a-zA-Z0-9_$.]*)\s*\.\s*style\s*\.\s*([a-zA-Z0-9_]+)\s*=").unwrap()
});
static NEST_GET_RE: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"@Get\s*\(").unwrap());
static ARRAY_RET_RE: LazyLock<Regex> =
    LazyLock::new(|| Regex::new(r":\s*(?:Promise\s*<)?\s*[A-Za-z0-9_]+\s*\[\s*\]").unwrap());
static JSX_IMG_RE: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"<img\b([^>]*)>").unwrap());
static JSX_MEDIA_RE: LazyLock<Regex> =
    LazyLock::new(|| Regex::new(r"<(video|audio)\b([^>]*)>").unwrap());
static JSX_STYLE_OBJ_RE: LazyLock<Regex> =
    LazyLock::new(|| Regex::new(r"style\s*=\s*\{\s*\{([^}]*)\}\s*\}").unwrap());
static FOR_COND_RE: LazyLock<Regex> =
    LazyLock::new(|| Regex::new(r"\bfor\s*\([^;]*;([^;]+);").unwrap());
static WHILE_COND_RE: LazyLock<Regex> =
    LazyLock::new(|| Regex::new(r"\bwhile\s*\(([^)]+)\)").unwrap());
static LEN_PROP_RE: LazyLock<Regex> =
    LazyLock::new(|| Regex::new(r"\.\s*(length|size)\b").unwrap());
static ANY_CALL_RE: LazyLock<Regex> =
    LazyLock::new(|| Regex::new(r"\b([a-zA-Z_$][a-zA-Z0-9_$]*)\s*\(").unwrap());
static POST_INC_RE: LazyLock<Regex> =
    LazyLock::new(|| Regex::new(r"\b([a-zA-Z_$][a-zA-Z0-9_$]*)\s*\+\+(?:\s*[;)])").unwrap());
static DB_LOOP_CALL_RE: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(r"\b(?:db|pool|conn|connection|client|prisma|sequelize|knex|repository)\s*\.\s*(?:query|execute|findMany|findFirst|findUnique|findOne|save)\s*\(").unwrap()
});
static LET_CONST_RE: LazyLock<Regex> =
    LazyLock::new(|| Regex::new(r"^\s*let\s+([a-zA-Z_$][a-zA-Z0-9_$]*)\s*=\s*(.+);").unwrap());
static ANGULAR_CMP_RE: LazyLock<Regex> =
    LazyLock::new(|| Regex::new(r"@Component\s*\(\s*\{").unwrap());
static POLLING_RE: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"\bsetInterval\s*\(").unwrap());
static DOM_MUTATE_RE: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(
        r"\.\s*(?:appendChild|removeChild|insertBefore|append|prepend)\s*\(|\.\s*innerHTML\s*=",
    )
    .unwrap()
});
static DOM_HIDE_RE: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(
        r#"\.\s*style\s*\.\s*(?:display\s*=\s*['"]none['"]|visibility\s*=\s*['"]hidden['"])"#,
    )
    .unwrap()
});
static KEEP_AWAKE_RE: LazyLock<Regex> =
    LazyLock::new(|| Regex::new(r"\b(?:useKeepAwake|activateKeepAwake)\s*\(").unwrap());
static BRIGHTNESS_RN_RE: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(r"\bBrightness\s*\.\s*(?:setSystemBrightnessAsyn(?:c)?|setBrightnessAsync)\s*\(")
        .unwrap()
});
static HIGH_ACC_GEO_RE: LazyLock<Regex> =
    LazyLock::new(|| Regex::new(r"\benableHighAccuracy\s*:\s*true\b").unwrap());
static TORCH_RN_RE: LazyLock<Regex> =
    LazyLock::new(|| Regex::new(r#"react-native-torch|torch\s*:\s*true"#).unwrap());
static MATH_MINMAX_RE: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(r"\bMath\s*\.\s*(?:min|max)\s*\(\s*[a-zA-Z0-9_]+\s*,\s*[a-zA-Z0-9_]+\s*\)").unwrap()
});
static FS_OPEN_RE: LazyLock<Regex> =
    LazyLock::new(|| Regex::new(r"\bfs\s*\.\s*(?:readFileSync|openSync|readFile)\s*\(").unwrap());

pub fn analyze(ctx: &mut AnalysisContext<'_>) {
    if ctx
        .file
        .file_name()
        .and_then(|n| n.to_str())
        .map(|s| s.eq_ignore_ascii_case("package.json"))
        .unwrap_or(false)
    {
        analyze_package_json(ctx);
        return;
    }

    let lex = CLexed::parse(ctx.source, false, false);
    let full_code = &lex.code_only;

    // GCI2: Multiple if-else chains
    if ctx.has_rule("GCI2") {
        for (line, col, var, count) in detect_multiple_if_else_chains(&lex.code_lines, "else if") {
            ctx.report(
                "GCI2",
                line,
                col,
                col + 2,
                format!("Variable `{var}` checked across {count} if/else-if branches; use switch or lookup map"),
            );
        }
    }

    // Track repeated DOM lookups (GCI11)
    let mut dom_counts: HashMap<String, Vec<(usize, usize, usize)>> = HashMap::new();
    for (idx, line) in ctx.lines.iter().enumerate() {
        let trimmed = line.trim_start();
        if trimmed.starts_with("//") || trimmed.starts_with("/*") || trimmed.starts_with('*') {
            continue;
        }
        for cap in DOM_QUERY_RE.captures_iter(line) {
            let key = format!(
                "{}({})",
                cap.get(1).unwrap().as_str(),
                cap.get(2).unwrap().as_str()
            );
            let m = cap.get(0).unwrap();
            dom_counts
                .entry(key)
                .or_default()
                .push((idx + 1, m.start() + 1, m.end() + 1));
        }
    }
    for (key, locs) in dom_counts {
        if locs.len() >= 2 {
            for &(line, col, end_col) in &locs[1..] {
                ctx.report(
                    "GCI11",
                    line,
                    col,
                    end_col,
                    format!(
                        "Repeated DOM traversal `document.{key}`; cache the element in a variable"
                    ),
                );
            }
        }
    }

    // Track consecutive style mutations on same target (GCI12)
    let mut style_streak_target: Option<String> = None;
    let mut style_streak_count = 0usize;

    // GCI30: Check if HTML-in-JSX <head> links stylesheet without print media
    if ctx.source.contains("<link")
        && ctx.source.contains("stylesheet")
        && !ctx.source.contains("media=\"print\"")
        && !ctx.source.contains("media='print'")
        && !ctx.source.contains("@media print")
    {
        for (idx, line) in ctx.lines.iter().enumerate() {
            if line.contains("<link") && line.contains("stylesheet") {
                let (col, end_col) = find_substring_col(line, "<link");
                ctx.report(
                    "GCI30",
                    idx + 1,
                    col,
                    end_col,
                    "Stylesheet linked without a print stylesheet (`media=\"print\"` or `@media print`)",
                );
                break;
            }
        }
    }

    let has_visibility_guard = ctx.source.contains("visibilitychange")
        || ctx.source.contains("visibilityState")
        || ctx.source.contains("document.hidden");
    let has_fs_exists = full_code.contains("existsSync");

    let mut in_try = false;
    let mut try_depth = 0isize;

    for (idx, code_line) in lex.code_lines.iter().enumerate() {
        let line_num = idx + 1;
        let orig_line = ctx.lines.get(idx).copied().unwrap_or("");
        let trimmed = orig_line.trim_start();
        let in_loop = lex.in_loop(line_num);

        // Track try { ... } for GCI35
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
        if in_try && FS_OPEN_RE.is_match(code_line) && !has_fs_exists {
            let (col, end_col) = find_substring_col(code_line, "fs.");
            ctx.report(
                "GCI35",
                line_num,
                col,
                end_col,
                "File read/open wrapped in `try/catch`; check `fs.existsSync()` first",
            );
        }

        // GCI9: Whole heavy library import
        if let Some(cap) = IMPORT_WHOLE_LIB_RE.captures(orig_line) {
            let lib = cap.get(1).unwrap().as_str();
            let m = cap.get(0).unwrap();
            ctx.report(
                "GCI9",
                line_num,
                m.start() + 1,
                m.end() + 1,
                format!("Importing entire `{lib}` library inflates bundle size; use subpath imports (e.g. `{lib}/isEmpty`)"),
            );
        }

        // GCI535: External number formatting libraries
        if let Some(cap) = IMPORT_NUM_FMT_RE.captures(orig_line) {
            let lib = cap.get(1).unwrap().as_str();
            let m = cap.get(0).unwrap();
            ctx.report(
                "GCI535",
                line_num,
                m.start() + 1,
                m.end() + 1,
                format!("External number formatting library `{lib}`; prefer built-in `Intl.NumberFormat`"),
            );
        }

        // GCI12: Multiple style mutations on same element
        if let Some(cap) = STYLE_ASSIGN_RE.captures(code_line) {
            let target = cap.get(1).unwrap().as_str().to_string();
            if style_streak_target.as_deref() == Some(&target) {
                style_streak_count += 1;
                if style_streak_count >= 2 {
                    let m = cap.get(0).unwrap();
                    ctx.report(
                        "GCI12",
                        line_num,
                        m.start() + 1,
                        m.end() + 1,
                        format!("Multiple `.style` assignments on `{target}`; batch via CSS class or `cssText`"),
                    );
                }
            } else {
                style_streak_target = Some(target);
                style_streak_count = 1;
            }
        } else if !code_line.trim().is_empty() {
            style_streak_target = None;
            style_streak_count = 0;
        }

        // GCI13: NestJS @Get() returning unpaginated array
        if NEST_GET_RE.is_match(code_line) {
            let sig_window = lex.code_lines[idx..(idx + 4).min(lex.code_lines.len())].join(" ");
            if ARRAY_RET_RE.is_match(&sig_window)
                && !sig_window.to_ascii_lowercase().contains("page")
                && !sig_window.to_ascii_lowercase().contains("limit")
            {
                let (col, end_col) = find_substring_col(code_line, "@Get");
                ctx.report(
                    "GCI13",
                    line_num,
                    col,
                    end_col,
                    "@Get() endpoint returns an unpaginated array; return paginated results",
                );
            }
        }

        // GCI3 & GCI69: Collection length / function call in loop condition
        if let Some(cond_cap) = FOR_COND_RE
            .captures(code_line)
            .or_else(|| WHILE_COND_RE.captures(code_line))
        {
            let cond = cond_cap.get(1).unwrap();
            let cond_str = cond.as_str();
            if let Some(lm) = LEN_PROP_RE.find(cond_str) {
                let col = cond.start() + lm.start() + 1;
                ctx.report(
                    "GCI3",
                    line_num,
                    col,
                    col + lm.len(),
                    "Collection `.length`/`.size` evaluated on every loop iteration; cache before the loop",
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
                    format!("Function `{fn_name}()` called in loop condition on every iteration"),
                );
            }
        }

        // GCI22: Math.min/max on two simple identifiers/numbers
        if let Some(m) = MATH_MINMAX_RE.find(code_line) {
            ctx.report(
                "GCI22",
                line_num,
                m.start() + 1,
                m.end() + 1,
                "Simple two-operand Math.min/max call; direct ternary comparison avoids function call overhead",
            );
        }

        // GCI67: Standalone i++
        if let Some(cap) = POST_INC_RE.captures(code_line) {
            let var = cap.get(1).unwrap().as_str();
            if !code_line.contains('=') {
                let m = cap.get(0).unwrap();
                ctx.report(
                    "GCI67",
                    line_num,
                    m.start() + 1,
                    m.end() + 1,
                    format!("Prefer `++{var}` over `{var}++` when previous value is unused"),
                );
            }
        }

        // GCI72: DB query inside loop
        if in_loop {
            if let Some(m) = DB_LOOP_CALL_RE.find(code_line) {
                ctx.report(
                    "GCI72",
                    line_num,
                    m.start() + 1,
                    m.end() + 1,
                    "Database query executed inside a loop; batch queries outside loop",
                );
            }
            if DOM_MUTATE_RE.is_match(code_line) {
                let (col, end_col) = find_substring_col(code_line, ".");
                ctx.report(
                    "GCI-WEB-DOM-LOOP",
                    line_num,
                    col,
                    end_col,
                    "DOM modified inside a loop; batch updates with DocumentFragment or outside the loop",
                );
            }
        }

        // GCI82: `let x = <literal>;` never reassigned -> `const`
        if let Some(cap) = LET_CONST_RE.captures(code_line) {
            let var_name = cap.get(1).unwrap().as_str();
            let rhs = orig_line.split('=').nth(1).unwrap_or("").trim();
            let is_lit = rhs.starts_with('"')
                || rhs.starts_with('\'')
                || rhs.starts_with('`')
                || rhs.starts_with("true")
                || rhs.starts_with("false")
                || rhs
                    .chars()
                    .next()
                    .map(|c| c.is_ascii_digit())
                    .unwrap_or(false);
            if is_lit && !lex.is_var_reassigned_in_same_scope(line_num, var_name) {
                let (col, end_col) = find_substring_col(code_line, var_name);
                ctx.report(
                    "GCI82",
                    line_num,
                    col,
                    end_col,
                    format!("Variable `{var_name}` is never reassigned; declare with `const`"),
                );
            }
        }

        // GCI536: Polling without checking page visibility
        if let Some(m) = POLLING_RE.find(code_line) {
            if !has_visibility_guard {
                ctx.report(
                    "GCI536",
                    line_num,
                    m.start() + 1,
                    m.end() + 1,
                    "`setInterval()` polling runs even when browser tab is hidden; guard with `visibilitychange`",
                );
            }
        }

        // GCI536-ANGULAR (PR #406): Angular @Component without OnPush
        if let Some(m) = ANGULAR_CMP_RE.find(code_line) {
            let block = lex.code_lines[idx..(idx + 12).min(lex.code_lines.len())].join("\n");
            if !block.contains("ChangeDetectionStrategy.OnPush") {
                ctx.report(
                    "GCI536-ANGULAR",
                    line_num,
                    m.start() + 1,
                    m.end() + 1,
                    "Angular @Component uses Default change detection; configure `changeDetection: ChangeDetectionStrategy.OnPush`",
                );
            }
        }

        // GCI505 / GCI522 / GCI523 / GCI530 (React Native & Web APIs)
        if let Some(m) = KEEP_AWAKE_RE.find(code_line) {
            ctx.report(
                "GCI505",
                line_num,
                m.start() + 1,
                m.end() + 1,
                "Keeping screen awake programmatically drains device battery",
            );
        }
        if let Some(m) = BRIGHTNESS_RN_RE.find(code_line) {
            ctx.report(
                "GCI522",
                line_num,
                m.start() + 1,
                m.end() + 1,
                "Overriding device screen brightness disables adaptive power savings",
            );
        }
        if let Some(m) = HIGH_ACC_GEO_RE.find(code_line) {
            ctx.report(
                "GCI523",
                line_num,
                m.start() + 1,
                m.end() + 1,
                "`enableHighAccuracy: true` forces continuous GPS hardware power draw",
            );
        }
        if !trimmed.starts_with("//") && TORCH_RN_RE.is_match(orig_line) {
            let (col, end_col) = find_substring_col(orig_line, "torch");
            ctx.report(
                "GCI530",
                line_num,
                col,
                end_col,
                "Programmatic flashlight/torch usage rapidly drains mobile batteries",
            );
        }

        // GCI-WEB-DOM-HIDE
        if let Some(m) = DOM_HIDE_RE.find(orig_line) {
            if !trimmed.starts_with("//") {
                ctx.report(
                    "GCI-WEB-DOM-HIDE",
                    line_num,
                    m.start() + 1,
                    m.end() + 1,
                    "Hiding DOM element via JS `.style` property triggers reflow; avoid rendering or toggle CSS class",
                );
            }
        }

        // JSX / TSX checks on original lines (skip comments)
        if !trimmed.starts_with("//") && !trimmed.starts_with("/*") {
            // GCI25 & GCI-WEB-IMG-RESIZE
            for cap in JSX_IMG_RE.captures_iter(orig_line) {
                let attrs = cap.get(1).unwrap().as_str();
                let m = cap.get(0).unwrap();
                let lower = attrs.to_ascii_lowercase();
                if !lower.contains("src=")
                    || lower.contains("src=\"\"")
                    || lower.contains("src=''")
                    || lower.contains("src={\"\"}")
                    || lower.contains("src={''}")
                {
                    ctx.report(
                        "GCI25",
                        line_num,
                        m.start() + 1,
                        m.end() + 1,
                        "<img> element has missing or empty `src` attribute",
                    );
                }
                if (lower.contains("width=") && lower.contains("height="))
                    && !lower.contains("srcset")
                    && contains_heavy_image_ext(attrs).is_some()
                {
                    ctx.report(
                        "GCI-WEB-IMG-RESIZE",
                        line_num,
                        m.start() + 1,
                        m.end() + 1,
                        "<img> resizes a raster image browser-side via width/height without responsive srcset",
                    );
                }
            }

            // GCI36 & WSG-2.9: <video> / <audio> autoplay or preload="auto"
            for cap in JSX_MEDIA_RE.captures_iter(orig_line) {
                let tag = cap.get(1).unwrap().as_str();
                let attrs = cap.get(2).unwrap().as_str().to_ascii_lowercase();
                let m = cap.get(0).unwrap();
                if attrs.contains("autoplay")
                    || attrs.contains("preload=\"auto\"")
                    || attrs.contains("preload='auto'")
                {
                    ctx.report(
                        "GCI36",
                        line_num,
                        m.start() + 1,
                        m.end() + 1,
                        format!("<{tag}> uses `autoplay` or `preload=\"auto\"`; remove autoplay and set `preload=\"none\"`"),
                    );
                    if ctx.has_rule("WSG-2.9") {
                        ctx.report(
                            "WSG-2.9",
                            line_num,
                            m.start() + 1,
                            m.end() + 1,
                            format!("W3C WSG 2.9: Disable `autoplay` and eager media preloading on <{tag}>"),
                        );
                    }
                }
            }

            // GCI26 & GCI29 in JSX inline style objects
            for cap in JSX_STYLE_OBJ_RE.captures_iter(orig_line) {
                let body = cap.get(1).unwrap().as_str();
                let m = cap.get(0).unwrap();
                let margin_sides = ["marginTop", "marginRight", "marginBottom", "marginLeft"]
                    .iter()
                    .filter(|k| body.contains(*k))
                    .count();
                let pad_sides = ["paddingTop", "paddingRight", "paddingBottom", "paddingLeft"]
                    .iter()
                    .filter(|k| body.contains(*k))
                    .count();
                if margin_sides >= 3 || pad_sides >= 3 {
                    ctx.report(
                        "GCI26",
                        line_num,
                        m.start() + 1,
                        m.end() + 1,
                        "Use shorthand `margin` or `padding` CSS property instead of separate directional properties",
                    );
                }
                if (body.contains("transition:") || body.contains("animation:"))
                    && !body.contains("transform")
                    && !body.contains("opacity")
                {
                    ctx.report(
                        "GCI29",
                        line_num,
                        m.start() + 1,
                        m.end() + 1,
                        "Inline CSS transition/animation triggers browser repaints; avoid or restrict to transform/opacity",
                    );
                }
            }

            // GCI-WEB-SOCIAL
            if orig_line.contains("platform.twitter.com/widgets")
                || orig_line.contains("connect.facebook.net")
                || orig_line.contains("addthis.com")
                || orig_line.contains("sharethis.com")
            {
                let (col, end_col) = find_substring_col(orig_line, "http");
                ctx.report(
                    "GCI-WEB-SOCIAL",
                    line_num,
                    col,
                    end_col,
                    "Heavy third-party social widget script detected; prefer direct static share links",
                );
            }
            // WSG-3.2, WSG-4.3, GR491-API, AI-03
            if ctx.has_rule("WSG-3.2") && orig_line.contains("document.write(") {
                let (col, end_col) = find_substring_col(orig_line, "document.write");
                ctx.report(
                    "WSG-3.2",
                    line_num,
                    col,
                    end_col,
                    "`document.write()` blocks HTML parsing; use incremental DOM updates",
                );
            }
            if ctx.has_rule("WSG-3.2")
                && in_loop
                && (code_line.contains("console.log(") || code_line.contains("console.debug("))
            {
                let (col, end_col) = find_substring_col(code_line, "console.");
                ctx.report(
                    "WSG-3.2",
                    line_num,
                    col,
                    end_col,
                    "`console.log`/`debug` inside hot loop allocates serialized strings and retains object refs",
                );
            }
        }
    }

    // File-level Web API & Green AI rules (WSG-4.3, GR491-API, AI-03)
    if ctx.has_rule("WSG-4.3")
        && (full_code.contains("express(") || full_code.contains("fastify("))
        && full_code.contains(".listen(")
        && !full_code.contains("compression(")
        && !full_code.contains("compress(")
        && !lex.strings.iter().any(|s| s.text == "@fastify/compress")
    {
        ctx.report(
            "WSG-4.3",
            1,
            1,
            10,
            "Check response compression at the server or proxy. No local middleware detected",
        );
    }

    if ctx.has_rule("GR491-API")
        && (full_code.contains("new ApolloServer(") || full_code.contains("createYoga("))
        && !ctx.source.contains("depthLimit")
        && !ctx.source.contains("validationRules")
        && !ctx.source.contains("complexity")
    {
        ctx.report(
            "GR491-API",
            1,
            1,
            14,
            "GraphQL server omits query `depthLimit` / `validationRules` complexity cap",
        );
    }

    if ctx.has_rule("AI-03")
        && (full_code.contains("chat.completions.create(")
            || full_code.contains("messages.create("))
    {
        for idx in 0..lex.code_lines.len() {
            let line = &lex.code_lines[idx];
            if line.contains("chat.completions.create(") || line.contains("messages.create(") {
                let win = lex.code_lines[idx..(idx + 5).min(lex.code_lines.len())].join(" ");
                if !win.contains("max_tokens") {
                    ctx.report(
                        "AI-03",
                        idx + 1,
                        1,
                        line.len().max(2),
                        "LLM inference call omits explicit `max_tokens` ceiling",
                    );
                }
            }
        }
    }

    // String-literal checks (SQL, Images, SVG, CSV)
    for lit in &lex.strings {
        if is_select_star_sql(&lit.text) {
            ctx.report(
                "GCI74",
                lit.line,
                lit.col,
                lit.end_col,
                "Avoid `SELECT * FROM` queries; list required columns explicitly",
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

        if let Some(img) = contains_heavy_image_ext(&lit.text) {
            ctx.report(
                "GCI31",
                lit.line,
                lit.col,
                lit.end_col,
                format!("Heavy image format `{img}`; prefer WebP, AVIF, or SVG"),
            );
        }
        if let Some(reason) = check_unoptimized_svg(&lit.text) {
            ctx.report("GCI10", lit.line, lit.col, lit.end_col, reason);
        }
        if lit.text.to_ascii_lowercase().ends_with(".csv") {
            ctx.report(
                "GCI99",
                lit.line,
                lit.col,
                lit.end_col,
                "CSV data reference; prefer compressed binary formats like Parquet/Arrow for large datasets",
            );
        }
        if ctx.has_rule("GSF-03") && lit.text.to_ascii_lowercase().contains(".gif") {
            ctx.report(
                "GSF-03",
                lit.line,
                lit.col,
                lit.end_col,
                "GIF asset referenced; replace with compressed video or animated WebP/AVIF",
            );
        }
        if ctx.has_rule("GSF-08") && JS_TRACKER_RE.is_match(&lit.text) {
            ctx.report(
                "GSF-08",
                lit.line,
                lit.col,
                lit.end_col,
                "Heavy third-party analytics/tracking script detected; minimize telemetry payloads",
            );
        }
    }

    analyze_common_c_style_extensions(ctx, &lex);
    analyze_js_sustainability_extensions(ctx);
}

static JS_TRACKER_RE: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(r"(?i)(?:googletagmanager\.com|google-analytics\.com/analytics\.js|connect\.facebook\.net|static\.hotjar\.com|cdn\.segment\.com|mixpanel\.com)").unwrap()
});
static RGESN_INFINITE_SCROLL_RE: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(r"\b(?:useInfiniteQuery|InfiniteScroll|react-infinite-scroll)\b").unwrap()
});
static RGESN_UNDEBOUNCED_RE: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(r#"(?:addEventListener\s*\(\s*['"](?:input|keyup|keydown|scroll|mousemove)['"][^\n]*\bfetch\s*\(|onChange\s*=\s*\{[^\n]*\bfetch\s*\()"#).unwrap()
});

fn analyze_js_sustainability_extensions(ctx: &mut AnalysisContext<'_>) {
    let line_count = ctx.lines.len();
    for idx in 0..line_count {
        let line = ctx.lines[idx];
        let line_no = idx + 1;
        let trimmed = line.trim_start();
        if trimmed.starts_with("//") || trimmed.starts_with("/*") {
            continue;
        }

        if ctx.has_rule("GSF-02") {
            for cap in JSX_IMG_RE.captures_iter(line) {
                let attrs = cap.get(1).map(|m| m.as_str()).unwrap_or("");
                let lower = attrs.to_ascii_lowercase();
                if lower.contains("src=")
                    && !lower.contains("loading=")
                    && !lower.contains("fetchpriority=\"high\"")
                {
                    let m = cap.get(0).unwrap();
                    ctx.report(
                        "GSF-02",
                        line_no,
                        m.start() + 1,
                        m.end() + 1,
                        "JSX `<img>` lacks `loading=\"lazy\"` to defer offscreen decoding",
                    );
                }
            }
        }

        if ctx.has_rule("RGESN-4.2") {
            if let Some(m) = RGESN_INFINITE_SCROLL_RE.find(line) {
                ctx.report(
                    "RGESN-4.2",
                    line_no,
                    m.start() + 1,
                    m.end() + 1,
                    "Infinite scroll pattern detected; prefer bounded explicit pagination",
                );
            }
        }

        if ctx.has_rule("RGESN-4.9") {
            if let Some(m) = RGESN_UNDEBOUNCED_RE.find(line) {
                ctx.report(
                    "RGESN-4.9",
                    line_no,
                    m.start() + 1,
                    m.end() + 1,
                    "High-frequency input/scroll handler triggers network fetch without debouncing",
                );
            }
        }
    }
}

fn analyze_package_json(ctx: &mut AnalysisContext<'_>) {
    let Ok(val) = serde_json::from_str::<serde_json::Value>(ctx.source) else {
        return;
    };
    if let Some(bl) = val.get("browserslist") {
        let is_noncompliant = match bl {
            serde_json::Value::Array(_) | serde_json::Value::String(_) => true,
            serde_json::Value::Object(map) => !map.contains_key("production"),
            _ => false,
        };
        if is_noncompliant {
            for (idx, line) in ctx.lines.iter().enumerate() {
                if line.contains("\"browserslist\"") {
                    let (col, end_col) = find_substring_col(line, "\"browserslist\"");
                    ctx.report(
                        "GCI2536",
                        idx + 1,
                        col,
                        end_col,
                        "`browserslist` in package.json should define an explicit `\"production\"` target object to avoid shipping unnecessary polyfills",
                    );
                    break;
                }
            }
        }
    }

    if ctx.has_rule("GWF-03") {
        let bloated = [
            ("moment", "date-fns or Temporal/Intl.DateTimeFormat"),
            ("lodash", "native Array/Object methods or focused lodash-es"),
            ("underscore", "native ES2022 methods"),
            ("request", "native fetch or undici"),
        ];
        for section in ["dependencies", "devDependencies"] {
            let Some(deps) = val.get(section).and_then(|d| d.as_object()) else {
                continue;
            };
            for (pkg, alt) in bloated {
                if deps.contains_key(pkg) {
                    report_bloated_pkg_line(ctx, pkg, section, alt);
                }
            }
        }
    }
}

fn report_bloated_pkg_line(ctx: &mut AnalysisContext<'_>, pkg: &str, section: &str, alt: &str) {
    let needle = format!("\"{pkg}\"");
    for (idx, line) in ctx.lines.iter().enumerate() {
        if line.contains(&needle) {
            let (col, end_col) = find_substring_col(line, &needle);
            ctx.report(
                "GWF-03",
                idx + 1,
                col,
                end_col,
                format!("Heavy legacy dependency `{pkg}` in `{section}`; replace with {alt}"),
            );
            break;
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::model::{Language, RuleMetadata};
    use crate::registry::all_rules;
    use std::path::Path;

    fn run_js(path: &str, lang: Language, src: &str) -> Vec<String> {
        let rules: Vec<&'static RuleMetadata> = all_rules()
            .iter()
            .filter(|r| r.languages.contains(&lang))
            .collect();
        let mut ctx = AnalysisContext::new(Path::new(path), lang, src, rules);
        analyze(&mut ctx);
        ctx.issues.into_iter().map(|i| i.rule_id).collect()
    }

    #[test]
    fn flags_js_sustainability_rules_and_package_json() {
        let js_src = [
            "const fs = require('fs');",
            "const data = fs.readFileSync('big.json');",
            ["localStorage.", "setItem('cache', data);"]
                .concat()
                .as_str(),
            "input.addEventListener('input', (e) => fetch('/search?q=' + e.target.value));",
        ]
        .join("\n");
        let ids = run_js("app.js", Language::JavaScript, &js_src);
        assert!(ids.contains(&"GSF-01".to_string()));
        assert!(ids.contains(&"RGESN-7.2".to_string()));
        assert!(ids.contains(&"RGESN-4.9".to_string()));

        let pkg = r#"{ "name": "web", "dependencies": { "moment": "^2.30.1" } }"#;
        let pkg_ids = run_js("package.json", Language::JavaScript, pkg);
        assert!(pkg_ids.contains(&"GWF-03".to_string()));
    }
}
