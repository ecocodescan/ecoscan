use crate::engine::common::{
    analyze_common_c_style_extensions, detect_multiple_if_else_chains, find_substring_col,
    is_select_star_sql, is_unbounded_select_sql, AnalysisContext, CLexed,
};
use regex::Regex;
use std::sync::LazyLock;

static REPO_CALL_RE: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(r"\b([a-zA-Z_][a-zA-Z0-9_]*[Rr]epository)\s*\.\s*([a-zA-Z_][a-zA-Z0-9_]*)\s*\(")
        .unwrap()
});
static WHILE_COND_RE: LazyLock<Regex> =
    LazyLock::new(|| Regex::new(r"\bwhile\s*\(([^)]+)\)").unwrap());
static ANY_CALL_RE: LazyLock<Regex> =
    LazyLock::new(|| Regex::new(r"\b([a-zA-Z_][a-zA-Z0-9_]*)\s*\(").unwrap());
static SQL_EXEC_RE: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(r"\.\s*(executeQuery|executeUpdate|execute|createQuery|createNativeQuery|queryForObject|queryForList)\s*\(").unwrap()
});
static HTTP_LOOP_RE: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(r"\b(restTemplate|webClient|httpClient|okHttpClient|ktorClient|client)\s*\.\s*(getForObject|get|post|put|delete|newCall|execute)\s*\(").unwrap()
});
static FETCH_EAGER_RE: LazyLock<Regex> =
    LazyLock::new(|| Regex::new(r"@(OneToMany|ManyToMany)\b[^;\n]*FetchType\.EAGER").unwrap());
static KEEP_SCREEN_ADD_RE: LazyLock<Regex> =
    LazyLock::new(|| Regex::new(r"\.\s*addFlags\s*\([^)]*FLAG_KEEP_SCREEN_ON").unwrap());
static WAKE_LOCK_NEW_RE: LazyLock<Regex> =
    LazyLock::new(|| Regex::new(r"\.\s*newWakeLock\s*\([^)]*PARTIAL_WAKE_LOCK").unwrap());
static WAKE_ACQUIRE_EMPTY_RE: LazyLock<Regex> =
    LazyLock::new(|| Regex::new(r"\.\s*acquire\s*\(\s*\)").unwrap());
static TORCH_ON_RE: LazyLock<Regex> =
    LazyLock::new(|| Regex::new(r"\.\s*setTorchMode\s*\([^,]+,\s*true\s*\)").unwrap());
static FRAME_RATE_HIGH_RE: LazyLock<Regex> =
    LazyLock::new(|| Regex::new(r"\.\s*setFrameRate\s*\(\s*(90|120|144)(?:\.0+)?f?\b").unwrap());
static VIBRATE_RE: LazyLock<Regex> =
    LazyLock::new(|| Regex::new(r"\bVIBRATOR(?:_MANAGER)?_SERVICE\b|\.\s*vibrate\s*\(").unwrap());
static OPEN_CONN_RE: LazyLock<Regex> =
    LazyLock::new(|| Regex::new(r"\.\s*openConnection\s*\(").unwrap());

pub fn analyze(ctx: &mut AnalysisContext<'_>) {
    let lex = CLexed::parse(ctx.source, false, true);
    let full = &lex.code_only;

    if ctx.has_rule("GCI2") {
        for (line, col, var, count) in detect_multiple_if_else_chains(&lex.code_lines, "else if") {
            ctx.report(
                "GCI2",
                line,
                col,
                col + 2,
                format!("Variable `{var}` tested across {count} if/else-if branches; prefer Kotlin `when`"),
            );
        }
    }

    for (idx, code_line) in lex.code_lines.iter().enumerate() {
        let line_num = idx + 1;
        let in_loop = lex.in_loop(line_num);

        if in_loop {
            if let Some(cap) = REPO_CALL_RE.captures(code_line) {
                let method = cap.get(2).unwrap().as_str();
                if !matches!(method, "findAllById" | "saveAll" | "deleteAll") {
                    let m = cap.get(0).unwrap();
                    ctx.report(
                        "GCI1",
                        line_num,
                        m.start() + 1,
                        m.end() + 1,
                        format!("Spring repository `.{method}()` called in loop; batch via `findAllById`"),
                    );
                }
            }
            if let Some(m) = SQL_EXEC_RE.find(code_line) {
                ctx.report(
                    "GCI72",
                    line_num,
                    m.start() + 1,
                    m.end() + 1,
                    "SQL query executed inside Kotlin loop; consolidate into a batch query",
                );
            }
            if let Some(m) = OPEN_CONN_RE.find(code_line) {
                ctx.report(
                    "GCI502",
                    line_num,
                    m.start() + 1,
                    m.end() + 1,
                    "`URL.openConnection()` inside loop drains mobile battery",
                );
            }
            if let Some(m) = HTTP_LOOP_RE.find(code_line) {
                ctx.report(
                    "GCI606",
                    line_num,
                    m.start() + 1,
                    m.end() + 1,
                    "HTTP request inside loop; prefer batch endpoints or caching",
                );
            }
        }

        if let Some(cond_cap) = WHILE_COND_RE.captures(code_line) {
            let cond = cond_cap.get(1).unwrap();
            if let Some(fm) = ANY_CALL_RE.captures(cond.as_str()) {
                let fn_name = fm.get(1).unwrap().as_str();
                if !matches!(fn_name, "hasNext" | "next") {
                    let m = fm.get(0).unwrap();
                    let col = cond.start() + m.start() + 1;
                    ctx.report(
                        "GCI69",
                        line_num,
                        col,
                        col + m.len(),
                        format!("Function `{fn_name}()` evaluated in while-loop condition"),
                    );
                }
            }
        }

        if let Some(m) = FETCH_EAGER_RE.find(code_line) {
            ctx.report(
                "S6904",
                line_num,
                m.start() + 1,
                m.end() + 1,
                "JPA association uses `FetchType.EAGER`; prefer `FetchType.LAZY`",
            );
        }
        if let Some(m) = KEEP_SCREEN_ADD_RE.find(code_line) {
            ctx.report(
                "GCI505",
                line_num,
                m.start() + 1,
                m.end() + 1,
                "FLAG_KEEP_SCREEN_ON prevents screen sleep",
            );
        }
        if let Some(m) = WAKE_LOCK_NEW_RE.find(code_line) {
            ctx.report(
                "GCI507",
                line_num,
                m.start() + 1,
                m.end() + 1,
                "PARTIAL_WAKE_LOCK keeps CPU awake unnecessarily",
            );
        }
        if let Some(m) = WAKE_ACQUIRE_EMPTY_RE.find(code_line) {
            if full.contains("WakeLock") || full.contains("newWakeLock") {
                ctx.report(
                    "GCI508",
                    line_num,
                    m.start() + 1,
                    m.end() + 1,
                    "WakeLock.acquire() missing safety timeout",
                );
            }
        }
        if let Some(m) = VIBRATE_RE.find(code_line) {
            ctx.report(
                "GCI528",
                line_num,
                m.start() + 1,
                m.end() + 1,
                "Programmatic vibration consumes extra motor power",
            );
        }
        if let Some(m) = TORCH_ON_RE.find(code_line) {
            ctx.report(
                "GCI530",
                line_num,
                m.start() + 1,
                m.end() + 1,
                "Programmatic flashlight activation drains battery",
            );
        }
        if let Some(m) = FRAME_RATE_HIGH_RE.find(code_line) {
            ctx.report(
                "GCI531",
                line_num,
                m.start() + 1,
                m.end() + 1,
                "Surface.setFrameRate > 60Hz increases GPU/display draw",
            );
        }
        if code_line.trim_start().starts_with("import ")
            && code_line.contains("android.location.")
            && !full.contains("com.google.android.gms.location")
        {
            let (c, e) = find_substring_col(code_line, "android.location");
            ctx.report(
                "GCI517",
                line_num,
                c,
                e,
                "Prefer FusedLocationProviderClient over raw android.location",
            );
        }
    }

    for lit in &lex.strings {
        if is_select_star_sql(&lit.text) {
            ctx.report(
                "GCI74",
                lit.line,
                lit.col,
                lit.end_col,
                "Avoid `SELECT * FROM` queries in Kotlin; explicitly select required columns",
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
    }

    analyze_common_c_style_extensions(ctx, &lex);
}
