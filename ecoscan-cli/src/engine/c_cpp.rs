use crate::engine::common::{
    analyze_common_c_style_extensions, detect_empty_c_catch_blocks, is_select_star_sql,
    AnalysisContext, CLexed,
};
use crate::model::Language;
use regex::Regex;
use std::sync::LazyLock;

static CPP_ENDL_RE: LazyLock<Regex> =
    LazyLock::new(|| Regex::new(r"<<\s*(?:std::)?endl\b").unwrap());
static CPP_VALUE_CONTAINER_RE: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(r"\((?:[^)]*,\s*)?(std::(?:string|vector|map|unordered_map|set)(?:<[^>]+>)?)\s+[a-zA-Z_][a-zA-Z0-9_]*\b")
        .unwrap()
});
static RAW_ALLOC_RE: LazyLock<Regex> =
    LazyLock::new(|| Regex::new(r"\b(?:new\s+[A-Za-z_]|(?:malloc|calloc|realloc)\s*\()").unwrap());
static LOOP_POW2_RE: LazyLock<Regex> =
    LazyLock::new(|| Regex::new(r"\b(?:std::)?pow\s*\([^,]+,\s*2(?:\.0+)?\s*\)").unwrap());
static CPP_REGEX_RE: LazyLock<Regex> =
    LazyLock::new(|| Regex::new(r"\b(?:std::)?regex\s+[a-zA-Z_]").unwrap());
static C_FILE_OPEN_RE: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(r"\b(?:fopen|open)\s*\(|\bstd::(?:ifstream|ofstream|fstream)\b").unwrap()
});
static C_SLEEP_RE: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(r"\b(?:usleep\s*\(|std::this_thread::sleep_for\s*\(\s*std::chrono::(?:milliseconds|microseconds))")
        .unwrap()
});

pub fn analyze(ctx: &mut AnalysisContext<'_>) {
    let lex = CLexed::parse(ctx.source, false, false);
    let has_free_or_delete = ctx.source.contains("free(")
        || ctx.source.contains("delete ")
        || ctx.source.contains("delete[");

    if ctx.language == Language::Cpp && ctx.has_rule("CAST-01") {
        for (line, col) in detect_empty_c_catch_blocks(&lex.code_lines) {
            ctx.report(
                "CAST-01",
                line,
                col,
                col + 5,
                "Empty `catch` block silently swallows C++ exception",
            );
        }
    }

    for (idx, code_line) in lex.code_lines.iter().enumerate() {
        let line_num = idx + 1;
        let in_loop = lex.in_loop(line_num);

        // CPP-01: std::endl flushes stream on every iteration
        if ctx.language == Language::Cpp && ctx.has_rule("CPP-01") {
            if let Some(m) = CPP_ENDL_RE.find(code_line) {
                ctx.report(
                    "CPP-01",
                    line_num,
                    m.start() + 1,
                    m.end() + 1,
                    "`std::endl` flushes stream buffer eagerly; replace with `'\\n'`",
                );
            }
        }

        // CPP-02: Large STL containers passed by value
        if ctx.language == Language::Cpp && ctx.has_rule("CPP-02") {
            if let Some(cap) = CPP_VALUE_CONTAINER_RE.captures(code_line) {
                let container_ty = cap.get(1).unwrap();
                if !code_line[..container_ty.start()].ends_with("const ") {
                    ctx.report(
                        "CPP-02",
                        line_num,
                        container_ty.start() + 1,
                        container_ty.end() + 1,
                        format!(
                            "Container `{}` passed by value; pass by `const &` or view to avoid heap copy",
                            container_ty.as_str()
                        ),
                    );
                }
            }
        }

        // CPP-03: Raw malloc / new without RAII or matching free/delete
        if ctx.has_rule("CPP-03") {
            if let Some(m) = RAW_ALLOC_RE.find(code_line) {
                if !code_line.contains("unique_ptr")
                    && !code_line.contains("shared_ptr")
                    && (in_loop || !has_free_or_delete)
                {
                    ctx.report(
                        "CPP-03",
                        line_num,
                        m.start() + 1,
                        m.end() + 1,
                        "Raw manual heap allocation (`new`/`malloc`); prefer RAII (`std::unique_ptr`/`std::vector`) or ensure matching `free`/`delete`",
                    );
                }
            }
        }

        if in_loop {
            if ctx.has_rule("CPP-04") {
                if let Some(m) = LOOP_POW2_RE.find(code_line) {
                    ctx.report(
                        "CPP-04",
                        line_num,
                        m.start() + 1,
                        m.end() + 1,
                        "`pow(x, 2)` inside loop; compute `x * x` directly",
                    );
                }
                if let Some(m) = CPP_REGEX_RE.find(code_line) {
                    ctx.report(
                        "CPP-04",
                        line_num,
                        m.start() + 1,
                        m.end() + 1,
                        "`std::regex` constructed inside loop; hoist `static const std::regex` outside loop",
                    );
                }
            }

            if ctx.language == Language::Cpp && ctx.has_rule("CAST-02") {
                if let Some(m) = CPP_REGEX_RE.find(code_line) {
                    ctx.report(
                        "CAST-02",
                        line_num,
                        m.start() + 1,
                        m.end() + 1,
                        "Re-instantiating `std::regex` inside loop",
                    );
                }
            }

            if ctx.has_rule("CAST-03") {
                if let Some(m) = C_FILE_OPEN_RE.find(code_line) {
                    ctx.report(
                        "CAST-03",
                        line_num,
                        m.start() + 1,
                        m.end() + 1,
                        "Opening/closing file streams inside C/C++ loop causes repeated OS syscalls",
                    );
                }
            }

            if ctx.has_rule("GMT-03") {
                if let Some(m) = C_SLEEP_RE.find(code_line) {
                    ctx.report(
                        "GMT-03",
                        line_num,
                        m.start() + 1,
                        m.end() + 1,
                        "Sub-second sleep polling loop prevents CPU low-power C-states",
                    );
                }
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
                "Avoid `SELECT *` in SQL string literal",
            );
        }
    }

    analyze_common_c_style_extensions(ctx, &lex);
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::registry;
    use std::path::Path;

    #[test]
    fn flags_cpp_and_c_energy_issues() {
        let cpp_src = r#"
#include <iostream>
#include <vector>
#include <regex>
#include <cmath>
void render(std::vector<int> data) {
    for (int x : data) {
        std::regex r("^[0-9]+$");
        double sq = std::pow(x, 2);
        std::cout << sq << std::endl;
        int* buf = new int[10];
    }
    try { } catch (...) {}
}
"#;
        let rules: Vec<_> = registry::all_rules()
            .iter()
            .filter(|r| r.languages.contains(&Language::Cpp))
            .collect();
        let mut ctx = AnalysisContext::new(Path::new("render.cpp"), Language::Cpp, cpp_src, rules);
        analyze(&mut ctx);
        let ids: Vec<&str> = ctx.issues.iter().map(|i| i.rule_id.as_str()).collect();
        for expected in ["CPP-01", "CPP-02", "CPP-03", "CPP-04", "CAST-01", "CAST-02"] {
            assert!(ids.contains(&expected), "Missing {expected} in {ids:?}");
        }
    }
}
