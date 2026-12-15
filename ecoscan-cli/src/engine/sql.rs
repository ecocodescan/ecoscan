use crate::engine::common::{
    detect_cast_sql_issues, find_substring_col, is_select_star_sql, is_unbounded_select_sql,
    AnalysisContext,
};
use regex::Regex;
use std::sync::LazyLock;

static CREATE_TABLE_RE: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(r"(?is)\bcreate\s+(?:temporary\s+|temp\s+)?table\s+(?:if\s+not\s+exists\s+)?([a-zA-Z_`][a-zA-Z0-9_.]*)\s*\(").unwrap()
});
static CURSOR_DECL_RE: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(r"(?is)\bdeclare\s+[a-zA-Z_][a-zA-Z0-9_]*\s+cursor\b|\bcursor\s+[a-zA-Z_][a-zA-Z0-9_]*\s+(?:is|for)\b").unwrap()
});
static PRIMARY_KEY_RE: LazyLock<Regex> =
    LazyLock::new(|| Regex::new(r"(?is)\bprimary\s+key\b").unwrap());

struct SqlStatement {
    start_line: usize,
    start_col: usize,
    text: String,
}

/// Analyzes standalone `.sql` files for Creedengo (`GCI24`, `GCI74`) and CAST Highlight (`CAST-06`..`CAST-12`) rules.
pub fn analyze(ctx: &mut AnalysisContext) {
    let cleaned = strip_sql_comments(ctx.source);
    let statements = split_sql_statements(&cleaned);

    for stmt in statements {
        let trimmed = stmt.text.trim();
        if trimmed.is_empty() {
            continue;
        }
        let end_col = stmt.start_col + 20;

        if ctx.has_rule("GCI74") && is_select_star_sql(trimmed) {
            ctx.report(
                "GCI74",
                stmt.start_line,
                stmt.start_col,
                end_col,
                "Avoid SELECT * FROM; list only required columns to reduce I/O and network serialization",
            );
        } else if ctx.has_rule("GCI24") && is_unbounded_select_sql(trimmed) {
            ctx.report(
                "GCI24",
                stmt.start_line,
                stmt.start_col,
                end_col,
                "SQL SELECT query has no LIMIT/FETCH/TOP/WHERE id clause; add bounded pagination",
            );
        }

        detect_cast_sql_issues(ctx, trimmed, stmt.start_line, stmt.start_col, end_col);

        if ctx.has_rule("CAST-11") {
            if let Some(cap) = CREATE_TABLE_RE.captures(trimmed) {
                if !PRIMARY_KEY_RE.is_match(trimmed) {
                    let table = cap.get(1).map(|m| m.as_str()).unwrap_or("table");
                    let (col, e_col) = ctx
                        .lines
                        .get(stmt.start_line.saturating_sub(1))
                        .map(|l| find_substring_col(l, table))
                        .unwrap_or((stmt.start_col, end_col));
                    ctx.report(
                        "CAST-11",
                        stmt.start_line,
                        col,
                        e_col,
                        format!("CREATE TABLE `{table}` does not define a PRIMARY KEY"),
                    );
                }
            }
        }

        if ctx.has_rule("CAST-12") && CURSOR_DECL_RE.is_match(trimmed) {
            ctx.report(
                "CAST-12",
                stmt.start_line,
                stmt.start_col,
                end_col,
                "SQL declares an iterative CURSOR; prefer set-based SQL operations",
            );
        }
    }
}

/// Replaces `--` and `/* ... */` SQL comments with spaces while keeping newlines intact.
fn strip_sql_comments(source: &str) -> String {
    let bytes = source.as_bytes();
    let len = bytes.len();
    let mut out = vec![b' '; len];
    let mut i = 0usize;

    while i < len {
        let b = bytes[i];
        if b == b'\n' {
            out[i] = b'\n';
            i += 1;
            continue;
        }
        if b == b'-' && i + 1 < len && bytes[i + 1] == b'-' {
            i += 2;
            while i < len && bytes[i] != b'\n' {
                i += 1;
            }
            continue;
        }
        if b == b'/' && i + 1 < len && bytes[i + 1] == b'*' {
            i += 2;
            while i + 1 < len && !(bytes[i] == b'*' && bytes[i + 1] == b'/') {
                if bytes[i] == b'\n' {
                    out[i] = b'\n';
                }
                i += 1;
            }
            i = (i + 2).min(len);
            continue;
        }
        if b == b'\'' {
            out[i] = b;
            i += 1;
            while i < len {
                out[i] = bytes[i];
                if bytes[i] == b'\'' {
                    i += 1;
                    if i < len && bytes[i] == b'\'' {
                        out[i] = b'\'';
                        i += 1;
                        continue;
                    }
                    break;
                }
                i += 1;
            }
            continue;
        }
        out[i] = b;
        i += 1;
    }
    String::from_utf8_lossy(&out).into_owned()
}

fn split_sql_statements(cleaned: &str) -> Vec<SqlStatement> {
    let mut statements = Vec::new();
    let mut current = String::new();
    let mut start_line = 0usize;
    let mut start_col = 1usize;
    let mut line = 1usize;
    let mut col = 1usize;
    let mut in_single_quote = false;

    let chars: Vec<char> = cleaned.chars().collect();
    let char_len = chars.len();
    let mut i = 0usize;
    while i < char_len {
        let ch = chars[i];
        if ch == '\'' {
            if !ch.is_whitespace() && start_line == 0 {
                start_line = line;
                start_col = col;
            }
            in_single_quote = !in_single_quote;
            current.push(ch);
            col += 1;
            i += 1;
            continue;
        }
        if ch == ';' && !in_single_quote {
            if !current.trim().is_empty() {
                statements.push(SqlStatement {
                    start_line: start_line.max(1),
                    start_col,
                    text: std::mem::take(&mut current),
                });
            } else {
                current.clear();
            }
            start_line = 0;
            col += 1;
            i += 1;
            continue;
        }
        if !ch.is_whitespace() && start_line == 0 {
            start_line = line;
            start_col = col;
        }
        current.push(ch);
        if ch == '\n' {
            line += 1;
            col = 1;
        } else {
            col += 1;
        }
        i += 1;
    }
    if !current.trim().is_empty() {
        statements.push(SqlStatement {
            start_line: start_line.max(1),
            start_col,
            text: current,
        });
    }
    statements
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::model::{Language, RuleMetadata};
    use crate::registry::all_rules;
    use std::path::Path;

    fn run_sql(src: &str) -> Vec<String> {
        let rules: Vec<&'static RuleMetadata> = all_rules()
            .iter()
            .filter(|r| r.languages.contains(&Language::Sql))
            .collect();
        let mut ctx = AnalysisContext::new(Path::new("schema.sql"), Language::Sql, src, rules);
        analyze(&mut ctx);
        ctx.issues.into_iter().map(|i| i.rule_id).collect()
    }

    #[test]
    fn detects_sql_sustainability_anti_patterns() {
        let src = [
            "SELECT * ",
            "FROM accounts;\n",
            "UPDATE orders SET status = 'archived';\n",
            "SELECT DISTINCT email ",
            "FROM users WHERE LOWER(email) LIKE '%@example.com' AND active != 0;\n",
            "CREATE TABLE audit_logs (event_name VARCHAR(120));\n",
            "DECLARE row_cur CURSOR FOR SELECT id ",
            "FROM users WHERE id = 1;\n",
        ]
        .concat();
        let ids = run_sql(&src);
        assert!(ids.contains(&"GCI74".to_string()));
        assert!(ids.contains(&"CAST-06".to_string()));
        assert!(ids.contains(&"CAST-07".to_string()));
        assert!(ids.contains(&"CAST-08".to_string()));
        assert!(ids.contains(&"CAST-09".to_string()));
        assert!(ids.contains(&"CAST-10".to_string()));
        assert!(ids.contains(&"CAST-11".to_string()));
        assert!(ids.contains(&"CAST-12".to_string()));
    }

    #[test]
    fn respects_clean_sql_with_pk_and_indexes() {
        let src = [
            "-- SELECT * ",
            "FROM ignored_comment;\n",
            "CREATE TABLE users (id BIGINT PRIMARY KEY, email VARCHAR(255));\n",
            "SELECT id, email ",
            "FROM users WHERE id = 42 LIMIT 1;\n",
        ]
        .concat();
        let ids = run_sql(&src);
        assert!(ids.is_empty(), "expected clean SQL, found: {:?}", ids);
    }
}
