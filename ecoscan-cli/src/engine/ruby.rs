use crate::engine::common::{
    find_substring_col, is_select_star_sql, is_unbounded_select_sql, AnalysisContext,
};
use regex::Regex;
use std::sync::LazyLock;

static RB_LOOP_START_RE: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(r"(?:\.(?:each|each_with_index|map|collect|times)\b\s*(?:do\b|\{)|\b(?:while|until|for)\b|\bloop\s+(?:do\b|\{))")
        .unwrap()
});
static RB_BLOCK_OPEN_RE: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(r"\b(?:def|class|module|if|unless|case|begin|while|until|for)\b|\bdo\s*(?:\|[^|]*\|)?\s*(?:#.*)?$")
        .unwrap()
});
static RB_N1_QUERY_RE: LazyLock<Regex> =
    LazyLock::new(|| Regex::new(r"\.(?:find|find_by|where|pluck|count|execute)\s*\(").unwrap());
static RB_HTTP_RE: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(r"\b(?:Net::HTTP\.(?:get|post|start)|HTTParty\.(?:get|post)|Faraday\.(?:get|post)|URI\.open)\b")
        .unwrap()
});
static RB_ALL_MATERIALIZE_RE: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(r"\b[A-Z][A-Za-z0-9_]*\.all\s*\.\s*(?:each|map|select|to_a|length|count)\b").unwrap()
});
static RB_FILE_OPEN_RE: LazyLock<Regex> =
    LazyLock::new(|| Regex::new(r"\bFile\.open\s*\(").unwrap());
static RB_FILE_IO_RE: LazyLock<Regex> =
    LazyLock::new(|| Regex::new(r"\b(?:File|CSV)\.(?:open|read|foreach)\s*\(").unwrap());
static RB_STR_PLUS_RE: LazyLock<Regex> =
    LazyLock::new(|| Regex::new(r#"[a-zA-Z_][a-zA-Z0-9_]*\s*\+=\s*(?:["']|#)"#).unwrap());
static RB_SUBSEC_SLEEP_RE: LazyLock<Regex> =
    LazyLock::new(|| Regex::new(r"\bsleep\s*\(?\s*0\.\d+").unwrap());
static RB_REGEX_NEW_RE: LazyLock<Regex> =
    LazyLock::new(|| Regex::new(r"\bRegexp\.new\s*\(").unwrap());
static SQL_STRING_RE: LazyLock<Regex> =
    LazyLock::new(|| Regex::new(r#"["']((?:SELECT|UPDATE|DELETE)\s+[^"']+)["']"#).unwrap());

pub fn analyze(ctx: &mut AnalysisContext<'_>) {
    let mut block_stack: Vec<bool> = Vec::new();
    let mut loop_depth = 0usize;
    let line_count = ctx.lines.len();

    for idx in 0..line_count {
        let raw_line = ctx.lines[idx];
        let line_num = idx + 1;
        let trimmed = raw_line.trim();
        if trimmed.is_empty() || trimmed.starts_with('#') {
            continue;
        }
        let code = match trimmed.split('#').next() {
            Some(c) => c.trim(),
            None => trimmed,
        };

        if code == "end" || code.starts_with("end ") || code == "}" {
            if let Some(was_loop) = block_stack.pop() {
                if was_loop && loop_depth > 0 {
                    loop_depth -= 1;
                }
            }
            continue;
        }

        let is_loop_line = RB_LOOP_START_RE.is_match(code);
        let opens_block = is_loop_line || RB_BLOCK_OPEN_RE.is_match(code);
        if opens_block && !code.ends_with(" end") && !code.ends_with('}') {
            block_stack.push(is_loop_line);
            if is_loop_line {
                loop_depth += 1;
                if ctx.has_rule("CAST-05") && loop_depth >= 3 {
                    let (c, e) = find_substring_col(raw_line, "each");
                    ctx.report(
                        "CAST-05",
                        line_num,
                        c,
                        e,
                        format!(
                            "Ruby loop nesting depth {loop_depth} (>= 3) causes O(N^3) CPU cost"
                        ),
                    );
                }
            }
        }

        // CAST-01: Empty `rescue` block immediately followed by `end`
        if ctx.has_rule("CAST-01") && (code == "rescue" || code.starts_with("rescue ")) {
            if let Some(next_non_empty) = ctx.lines[idx + 1..].iter().find(|l| !l.trim().is_empty())
            {
                if next_non_empty.trim() == "end" {
                    let (c, e) = find_substring_col(raw_line, "rescue");
                    ctx.report(
                        "CAST-01",
                        line_num,
                        c,
                        e,
                        "Empty `rescue` block silently swallows Ruby exception",
                    );
                }
            }
        }

        // RB-02: Unbounded Model.all iteration
        if ctx.has_rule("RB-02") {
            if let Some(m) = RB_ALL_MATERIALIZE_RE.find(raw_line) {
                ctx.report(
                    "RB-02",
                    line_num,
                    m.start() + 1,
                    m.end() + 1,
                    "`.all` materializes the full table into memory; use `.find_each(batch_size: 500)`",
                );
            }
        }

        // RB-03: Unscoped File.open without block
        if ctx.has_rule("RB-03") {
            if let Some(m) = RB_FILE_OPEN_RE.find(code) {
                if !code.contains(" do") && !code.contains('{') {
                    ctx.report(
                        "RB-03",
                        line_num,
                        m.start() + 1,
                        m.end() + 1,
                        "`File.open` without block risks leaving OS descriptor open; pass `do |f| ... end`",
                    );
                }
            }
        }

        // Loop body rules
        if loop_depth > 0 && !is_loop_line {
            if ctx.has_rule("RB-01") {
                if let Some(m) = RB_N1_QUERY_RE.find(code) {
                    ctx.report(
                        "RB-01",
                        line_num,
                        m.start() + 1,
                        m.end() + 1,
                        "ActiveRecord/ORM query invoked inside Ruby loop (N+1); eager-load with `.includes(...)`",
                    );
                }
            }
            if ctx.has_rule("GCI72")
                && (code.contains(".execute(") || code.contains(".exec_query("))
            {
                let (c, e) = find_substring_col(raw_line, "exec");
                ctx.report(
                    "GCI72",
                    line_num,
                    c,
                    e,
                    "Raw SQL query executed inside Ruby loop",
                );
            }
            if ctx.has_rule("GCI606") {
                if let Some(m) = RB_HTTP_RE.find(code) {
                    ctx.report(
                        "GCI606",
                        line_num,
                        m.start() + 1,
                        m.end() + 1,
                        "HTTP request invoked inside Ruby loop multiplies latency and remote CPU energy",
                    );
                }
            }
            if ctx.has_rule("RB-04") {
                if let Some(m) = RB_STR_PLUS_RE.find(code) {
                    ctx.report(
                        "RB-04",
                        line_num,
                        m.start() + 1,
                        m.end() + 1,
                        "`+=` string concatenation inside Ruby loop reallocates Strings; use `<<` or `Array#join`",
                    );
                }
            }
            if ctx.has_rule("CAST-02") {
                if let Some(m) = RB_REGEX_NEW_RE.find(code) {
                    ctx.report(
                        "CAST-02",
                        line_num,
                        m.start() + 1,
                        m.end() + 1,
                        "`Regexp.new` allocated inside loop; define frozen regex constant outside loop",
                    );
                }
            }
            if ctx.has_rule("CAST-03") {
                if let Some(m) = RB_FILE_IO_RE.find(code) {
                    ctx.report(
                        "CAST-03",
                        line_num,
                        m.start() + 1,
                        m.end() + 1,
                        "File I/O inside Ruby loop performs repeated syscalls",
                    );
                }
            }
            if ctx.has_rule("GMT-03") {
                if let Some(m) = RB_SUBSEC_SLEEP_RE.find(code) {
                    ctx.report(
                        "GMT-03",
                        line_num,
                        m.start() + 1,
                        m.end() + 1,
                        "Tight sub-second `sleep` polling wastes CPU cycles",
                    );
                }
            }
        }

        // Embedded SQL checks
        for cap in SQL_STRING_RE.captures_iter(raw_line) {
            let sql_text = cap.get(1).unwrap();
            if ctx.has_rule("GCI74") && is_select_star_sql(sql_text.as_str()) {
                ctx.report(
                    "GCI74",
                    line_num,
                    sql_text.start() + 1,
                    sql_text.end() + 1,
                    "Avoid `SELECT *` in embedded SQL",
                );
            }
            if ctx.has_rule("CAST-06") && is_unbounded_select_sql(sql_text.as_str()) {
                ctx.report(
                    "CAST-06",
                    line_num,
                    sql_text.start() + 1,
                    sql_text.end() + 1,
                    "Embedded SQL query omits WHERE/LIMIT filter",
                );
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::model::Language;
    use crate::registry;
    use std::path::Path;

    #[test]
    fn flags_ruby_n1_all_file_and_string_concat() {
        let src = r##"
def export_users
  buf = String.new
  f = File.open("out.txt")
  User.all.each do |u|
    orders = Order.where(user_id: u.id)
    res = Net::HTTP.get(URI("https://api.example.com"))
    buf += "#{u.id}\n"
    sleep 0.05
  end
rescue StandardError
end
"##;
        let rules: Vec<_> = registry::all_rules()
            .iter()
            .filter(|r| r.languages.contains(&Language::Ruby))
            .collect();
        let mut ctx = AnalysisContext::new(Path::new("export.rb"), Language::Ruby, src, rules);
        analyze(&mut ctx);
        let ids: Vec<&str> = ctx.issues.iter().map(|i| i.rule_id.as_str()).collect();
        for expected in [
            "RB-01", "RB-02", "RB-03", "RB-04", "GCI606", "GMT-03", "CAST-01",
        ] {
            assert!(ids.contains(&expected), "Missing {expected} in {ids:?}");
        }
    }
}
