use crate::engine::common::{
    analyze_common_c_style_extensions, find_substring_col, is_select_star_sql,
    is_unbounded_select_sql, AnalysisContext, CLexed,
};
use regex::Regex;
use std::sync::LazyLock;

static GO_DEFAULT_HTTP_RE: LazyLock<Regex> =
    LazyLock::new(|| Regex::new(r"\bhttp\.(Get|Post|PostForm|Head)\s*\(").unwrap());
static GO_ANY_HTTP_RE: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(r"\b(?:http\.(?:Get|Post|NewRequest|Do)|client\.Do)\s*\(").unwrap()
});
static GO_SQL_EXEC_RE: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(
        r"\b(?:db|tx|conn|stmt)\.(?:Query|QueryRow|QueryContext|Exec|ExecContext|Prepare)\s*\(",
    )
    .unwrap()
});
static GO_SUBSEC_SLEEP_RE: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(r"\btime\.Sleep\s*\(\s*\d*\s*\*?\s*time\.(?:Millisecond|Microsecond|Nanosecond)\b")
        .unwrap()
});
static GO_FILE_OPEN_RE: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(r"\bos\.(?:Open|OpenFile|Create|ReadFile|WriteFile)\s*\(").unwrap()
});
static GO_REGEX_COMPILE_RE: LazyLock<Regex> =
    LazyLock::new(|| Regex::new(r"\bregexp\.(?:Compile|MustCompile)\s*\(").unwrap());
static GO_SPRINTF_RE: LazyLock<Regex> =
    LazyLock::new(|| Regex::new(r"\bfmt\.Sprintf\s*\(").unwrap());
static GO_APPEND_RE: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(r"\b([a-zA-Z_][a-zA-Z0-9_]*)\s*=\s*append\s*\(\s*([a-zA-Z_][a-zA-Z0-9_]*)").unwrap()
});

pub fn analyze(ctx: &mut AnalysisContext<'_>) {
    let lex = CLexed::parse(ctx.source, false, false);
    let src_lower = ctx.source.to_ascii_lowercase();
    let has_body_close = ctx.source.contains("Body.Close(");
    let has_rows_close = ctx.source.contains("rows.Close(") || ctx.source.contains(".Close()");
    let has_make_cap = ctx.source.contains("make([]");

    for (idx, code_line) in lex.code_lines.iter().enumerate() {
        let line_num = idx + 1;
        let in_loop = lex.in_loop(line_num);

        // GO-01: Resource handle leak (`defer *.Close()` omitted)
        if ctx.has_rule("GO-01") {
            if let Some(m) = GO_ANY_HTTP_RE.find(code_line) {
                if !has_body_close && !code_line.contains("NewRequest") {
                    ctx.report(
                        "GO-01",
                        line_num,
                        m.start() + 1,
                        m.end() + 1,
                        "HTTP call without `defer resp.Body.Close()` risks socket and memory leaks",
                    );
                }
            }
            if let Some(m) = GO_SQL_EXEC_RE.find(code_line) {
                if code_line.contains("Query(") && !has_rows_close {
                    ctx.report(
                        "GO-01",
                        line_num,
                        m.start() + 1,
                        m.end() + 1,
                        "`sql.Rows` returned without `defer rows.Close()` risks DB connection pool exhaustion",
                    );
                }
            }
        }

        // GO-02: Default http.Get/Post lacks timeout
        if ctx.has_rule("GO-02") {
            if let Some(m) = GO_DEFAULT_HTTP_RE.find(code_line) {
                ctx.report(
                    "GO-02",
                    line_num,
                    m.start() + 1,
                    m.end() + 1,
                    "Default `http.Get`/`Post` uses `http.DefaultClient` with zero timeout; use bounded `http.Client{Timeout: ...}`",
                );
            }
        }

        if in_loop {
            // GO-03: Loop string formatting and un-preallocated slice appends
            if ctx.has_rule("GO-03") {
                if let Some(m) = GO_SPRINTF_RE.find(code_line) {
                    ctx.report(
                        "GO-03",
                        line_num,
                        m.start() + 1,
                        m.end() + 1,
                        "`fmt.Sprintf` inside loop allocates heap strings per iteration; prefer `strings.Builder` or `strconv`",
                    );
                } else if let Some(cap) = GO_APPEND_RE.captures(code_line) {
                    if !has_make_cap
                        && cap.get(1).map(|m| m.as_str()) == cap.get(2).map(|m| m.as_str())
                    {
                        let m = cap.get(0).unwrap();
                        ctx.report(
                            "GO-03",
                            line_num,
                            m.start() + 1,
                            m.end() + 1,
                            "Loop `append()` without `make([]T, 0, cap)` triggers repeated slice reallocations",
                        );
                    }
                }
            }

            if ctx.has_rule("GCI72") {
                if let Some(m) = GO_SQL_EXEC_RE.find(code_line) {
                    ctx.report(
                        "GCI72",
                        line_num,
                        m.start() + 1,
                        m.end() + 1,
                        "Database query executed inside Go loop (N+1); batch with `WHERE id IN (...)` or bulk statement",
                    );
                }
            }

            if ctx.has_rule("GCI606") {
                if let Some(m) = GO_ANY_HTTP_RE.find(code_line) {
                    ctx.report(
                        "GCI606",
                        line_num,
                        m.start() + 1,
                        m.end() + 1,
                        "HTTP call invoked inside Go loop multiplies round-trip I/O and energy",
                    );
                }
            }

            if ctx.has_rule("CAST-02") {
                if let Some(m) = GO_REGEX_COMPILE_RE.find(code_line) {
                    ctx.report(
                        "CAST-02",
                        line_num,
                        m.start() + 1,
                        m.end() + 1,
                        "Compiling `regexp.Compile` inside loop wastes CPU; hoist to package-level `var`",
                    );
                }
            }

            if ctx.has_rule("CAST-03") {
                if let Some(m) = GO_FILE_OPEN_RE.find(code_line) {
                    ctx.report(
                        "CAST-03",
                        line_num,
                        m.start() + 1,
                        m.end() + 1,
                        "File handle opened/closed repeatedly inside Go loop",
                    );
                }
            }

            if ctx.has_rule("GMT-03") {
                if let Some(m) = GO_SUBSEC_SLEEP_RE.find(code_line) {
                    ctx.report(
                        "GMT-03",
                        line_num,
                        m.start() + 1,
                        m.end() + 1,
                        "Sub-second `time.Sleep` inside Go loop busy-waits CPU; prefer `time.NewTicker` / channels",
                    );
                }
            }
        }
    }

    // String SQL checks (GCI74 / CAST-06)
    for lit in &lex.strings {
        if lit.text.len() < 10 {
            continue;
        }
        let lower = lit.text.to_ascii_lowercase();
        if (lower.contains("select ") || lower.contains("update ") || lower.contains("delete "))
            && is_select_star_sql(&lit.text)
        {
            ctx.report(
                "GCI74",
                lit.line,
                lit.col,
                lit.end_col,
                "Avoid `SELECT *` in embedded SQL; project only required columns",
            );
        }
        if is_unbounded_select_sql(&lit.text) {
            ctx.report(
                "CAST-06",
                lit.line,
                lit.col,
                lit.end_col,
                "SQL query omits WHERE/LIMIT filter and scans entire table",
            );
        }
    }

    let _ = src_lower;
    analyze_common_c_style_extensions(ctx, &lex);

    if ctx.has_rule("GR491-API")
        && (ctx.source.contains("handler.NewDefaultServer(")
            || ctx.source.contains("graphql.NewSchema("))
        && !ctx.source.contains("FixedComplexityLimit")
    {
        let (c, e) = find_substring_col(ctx.source.lines().next().unwrap_or(""), "graphql");
        ctx.report(
            "GR491-API",
            1,
            c,
            e,
            "Go GraphQL server lacks `extension.FixedComplexityLimit` query complexity bound",
        );
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::model::Language;
    use crate::registry;
    use std::path::Path;

    #[test]
    fn flags_go_sustainability_anti_patterns() {
        let src = r#"package main
import (
    "fmt"
    "net/http"
    "os"
    "regexp"
    "time"
)
func process(items []string) {
    var out []string
    for _, item := range items {
        out = append(out, fmt.Sprintf("v=%s", item))
        _ = regexp.MustCompile("^[a-z]+$")
        _, _ = os.Open(item)
        _, _ = http.Get("https://api.example.com/" + item)
        time.Sleep(50 * time.Millisecond)
    }
    _ = out
}
"#;
        let rules: Vec<_> = registry::all_rules()
            .iter()
            .filter(|r| r.languages.contains(&Language::Go))
            .collect();
        let mut ctx = AnalysisContext::new(Path::new("worker.go"), Language::Go, src, rules);
        analyze(&mut ctx);
        let ids: Vec<&str> = ctx.issues.iter().map(|i| i.rule_id.as_str()).collect();
        for expected in [
            "GO-01", "GO-02", "GO-03", "GCI606", "CAST-02", "CAST-03", "GMT-03",
        ] {
            assert!(ids.contains(&expected), "Missing {expected} in {ids:?}");
        }
    }
}
