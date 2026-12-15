use crate::engine::common::{
    analyze_common_c_style_extensions, contains_heavy_image_ext, find_substring_col,
    is_unbounded_select_sql, AnalysisContext, CLexed,
};
use regex::Regex;
use std::sync::LazyLock;

static BUILD_METHOD_RE: LazyLock<Regex> =
    LazyLock::new(|| Regex::new(r"\bWidget\s+build\s*\(\s*BuildContext\b").unwrap());
static BUILD_ALLOC_RE: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(r"\b(?:TextEditingController|ScrollController|AnimationController|PageController|TabController)\s*\(|\bsetState\s*\(")
        .unwrap()
});
static EAGER_LIST_RE: LazyLock<Regex> =
    LazyLock::new(|| Regex::new(r"\b(?:ListView|GridView)\s*\(\s*(?:[^b]|$)").unwrap());
static PERIODIC_TIMER_RE: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(r"\bTimer\.periodic\s*\(\s*(?:const\s+)?Duration\s*\(\s*milliseconds\s*:\s*(\d+)")
        .unwrap()
});
static ANIM_REPEAT_RE: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"\.\s*repeat\s*\(").unwrap());
static DART_RAW_HTTP_RE: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(r"\b(?:http\.(?:get|post|put|delete)|dio\.(?:get|post)|client\.(?:get|post))\s*\(")
        .unwrap()
});
static DART_SQL_LOOP_RE: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(r"\b(?:db|database|txn)\.(?:rawQuery|query|execute|rawInsert)\s*\(").unwrap()
});
static DART_CONTROLLER_RE: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(
        r"\b(?:CameraController|StreamSubscription|AnimationController|TextEditingController)\b",
    )
    .unwrap()
});
static DART_FOR_LEN_RE: LazyLock<Regex> =
    LazyLock::new(|| Regex::new(r"\b(?:for|while)\s*\([^)]*\.length\b").unwrap());
static DART_LOCATION_HIGH_RE: LazyLock<Regex> =
    LazyLock::new(|| Regex::new(r"\bLocationAccuracy\.(?:best|bestForNavigation|high)\b").unwrap());
static DART_WAKELOCK_RE: LazyLock<Regex> =
    LazyLock::new(|| Regex::new(r"\bWakelock(?:Plus)?\.enable\s*\(").unwrap());
static DART_TORCH_RE: LazyLock<Regex> =
    LazyLock::new(|| Regex::new(r"\bFlashMode\.torch\b|\bTorchLight\.enableTorch\b").unwrap());
static DART_BRIGHTNESS_RE: LazyLock<Regex> =
    LazyLock::new(|| Regex::new(r"\bsetScreenBrightness\b|\bScreenBrightness\(").unwrap());

pub fn analyze(ctx: &mut AnalysisContext<'_>) {
    let lex = CLexed::parse(ctx.source, false, false);
    let has_dispose = ctx.source.contains(".dispose(") || ctx.source.contains(".cancel(");
    let has_shared_client =
        ctx.source.contains("http.Client(") || ctx.source.contains("CachedNetworkImage");

    let mut in_build_method = false;
    let mut build_brace_depth = 0usize;
    let mut brace_depth = 0usize;

    for (idx, code_line) in lex.code_lines.iter().enumerate() {
        let line_num = idx + 1;
        let trimmed = code_line.trim();
        let opens = code_line.chars().filter(|&c| c == '{').count();
        let closes = code_line.chars().filter(|&c| c == '}').count();

        if BUILD_METHOD_RE.is_match(code_line) {
            in_build_method = true;
            build_brace_depth = brace_depth + opens.max(1);
        } else if in_build_method && ctx.has_rule("GCI201") {
            if let Some(m) = BUILD_ALLOC_RE.find(code_line) {
                ctx.report(
                    "GCI201",
                    line_num,
                    m.start() + 1,
                    m.end() + 1,
                    "Allocating controller or calling `setState()` inside Flutter `build()` triggers unnecessary widget rebuilds",
                );
            }
        }

        // GCI202: Eager ListView/GridView instead of .builder
        if ctx.has_rule("GCI202")
            && !trimmed.contains(".builder")
            && EAGER_LIST_RE.is_match(code_line)
        {
            if let Some(next_ctx) = lex.code_lines[idx..(idx + 4).min(lex.code_lines.len())]
                .iter()
                .find(|l| l.contains("children:") || l.contains(".map("))
            {
                let _ = next_ctx;
                let (c, e) = find_substring_col(code_line, "View");
                ctx.report(
                    "GCI202",
                    line_num,
                    c,
                    e,
                    "Prefer `ListView.builder` / `GridView.builder` over eager `children:` lists to virtualize viewport items",
                );
            }
        }

        // GCI203-DART: High-frequency Timer.periodic (< 1000ms)
        if ctx.has_rule("GCI203-DART") {
            if let Some(cap) = PERIODIC_TIMER_RE.captures(code_line) {
                let ms: u64 = cap
                    .get(1)
                    .and_then(|m| m.as_str().parse().ok())
                    .unwrap_or(0);
                if ms < 1000 {
                    let m = cap.get(0).unwrap();
                    ctx.report(
                        "GCI203-DART",
                        line_num,
                        m.start() + 1,
                        m.end() + 1,
                        format!("High-frequency `Timer.periodic` ({ms}ms) drains mobile battery; use streams or >= 1000ms"),
                    );
                }
            }
        }

        // GCI531-DART: Unbounded repeating AnimationController
        if ctx.has_rule("GCI531-DART")
            && ANIM_REPEAT_RE.is_match(code_line)
            && code_line.contains("controller")
        {
            let (c, e) = find_substring_col(code_line, "repeat");
            ctx.report(
                "GCI531-DART",
                line_num,
                c,
                e,
                "Continuous `.repeat()` animation keeps GPU active; gate behind `disableAnimationsOf(context)`",
            );
        }

        // GCI532-DART: Un-cached Image.network / top-level http calls
        if ctx.has_rule("GCI532-DART")
            && (code_line.contains("Image.network(")
                || (DART_RAW_HTTP_RE.is_match(code_line) && !has_shared_client))
        {
            let (c, e) = find_substring_col(
                code_line,
                if code_line.contains("Image.network") {
                    "Image.network"
                } else {
                    "http"
                },
            );
            ctx.report(
                "GCI532-DART",
                line_num,
                c,
                e,
                "Reuse a persistent `http.Client()` or use `CachedNetworkImage` to avoid repeated TLS/network transfers",
            );
        }

        // GCI534-DART & GCI79: Controller/Camera resource leaks
        if (ctx.has_rule("GCI534-DART") || ctx.has_rule("GCI79")) && !has_dispose {
            if let Some(m) = DART_CONTROLLER_RE.find(code_line) {
                let target_rule =
                    if m.as_str() == "CameraController" || m.as_str() == "StreamSubscription" {
                        if ctx.has_rule("GCI534-DART") {
                            "GCI534-DART"
                        } else {
                            "GCI79"
                        }
                    } else {
                        "GCI79"
                    };
                ctx.report(
                    target_rule,
                    line_num,
                    m.start() + 1,
                    m.end() + 1,
                    format!("`{}` initialized without matching `.dispose()` / `.cancel()` in widget lifecycle", m.as_str()),
                );
            }
        }

        // GCI536-DART, GCI522, GCI523, GCI530
        if ctx.has_rule("GCI536-DART") {
            if let Some(m) = DART_WAKELOCK_RE.find(code_line) {
                ctx.report(
                    "GCI536-DART",
                    line_num,
                    m.start() + 1,
                    m.end() + 1,
                    "Persistent `Wakelock` keeps mobile screen/CPU awake continuously",
                );
            }
        }
        if ctx.has_rule("GCI523") {
            if let Some(m) = DART_LOCATION_HIGH_RE.find(code_line) {
                ctx.report(
                    "GCI523",
                    line_num,
                    m.start() + 1,
                    m.end() + 1,
                    "Avoid `LocationAccuracy.best`/`high` when coarse network location suffices",
                );
            }
        }
        if ctx.has_rule("GCI530") {
            if let Some(m) = DART_TORCH_RE.find(code_line) {
                ctx.report(
                    "GCI530",
                    line_num,
                    m.start() + 1,
                    m.end() + 1,
                    "Flashlight/torch mode consumes extreme mobile battery power",
                );
            }
        }
        if ctx.has_rule("GCI522") {
            if let Some(m) = DART_BRIGHTNESS_RE.find(code_line) {
                ctx.report(
                    "GCI522",
                    line_num,
                    m.start() + 1,
                    m.end() + 1,
                    "Avoid forcing screen brightness overrides; respect OS adaptive brightness",
                );
            }
        }

        // GCI3: loop `.length` check
        if ctx.has_rule("GCI3") {
            if let Some(m) = DART_FOR_LEN_RE.find(code_line) {
                ctx.report(
                    "GCI3",
                    line_num,
                    m.start() + 1,
                    m.end() + 1,
                    "Cache collection `.length` before loop or iterate with `for (final x in items)`",
                );
            }
        }

        // Loop rules (GCI72 & GCI535-DART)
        if lex.in_loop(line_num) {
            if ctx.has_rule("GCI535-DART") {
                if let Some(m) = DART_RAW_HTTP_RE.find(code_line) {
                    ctx.report(
                        "GCI535-DART",
                        line_num,
                        m.start() + 1,
                        m.end() + 1,
                        "HTTP network request inside Dart loop drains mobile cellular/Wi-Fi radio energy",
                    );
                }
            }
            if ctx.has_rule("GCI72") {
                if let Some(m) = DART_SQL_LOOP_RE.find(code_line) {
                    ctx.report(
                        "GCI72",
                        line_num,
                        m.start() + 1,
                        m.end() + 1,
                        "SQLite database query executed inside Dart loop; batch into single transaction",
                    );
                }
            }
        }

        brace_depth = (brace_depth + opens).saturating_sub(closes);
        if in_build_method && brace_depth < build_brace_depth && closes > 0 {
            in_build_method = false;
        }
    }

    // String checks (GCI31 heavy bitmap assets & embedded SQL)
    for lit in &lex.strings {
        if ctx.has_rule("GCI31") && contains_heavy_image_ext(&lit.text).is_some() {
            ctx.report(
                "GCI31",
                lit.line,
                lit.col,
                lit.end_col,
                "Heavy bitmap image asset referenced; prefer compressed WebP/AVIF or vector SVG",
            );
        }
        if is_unbounded_select_sql(&lit.text) {
            ctx.report(
                "GCI72",
                lit.line,
                lit.col,
                lit.end_col,
                "Embedded SQL query in Dart without LIMIT",
            );
        }
    }

    analyze_common_c_style_extensions(ctx, &lex);
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::model::Language;
    use crate::registry;
    use std::path::Path;

    #[test]
    fn flags_flutter_creedengo_rules() {
        let src = r#"
import 'dart:async';
class Dashboard extends StatefulWidget {
  late CameraController cam;
  Widget build(BuildContext context) {
    final c = TextEditingController();
    Timer.periodic(const Duration(milliseconds: 200), (_) {});
    for (final id in ids) {
      http.get(Uri.parse('https://api.example.com/' + id));
    }
    return ListView(children: items.map((i) => Text(i)).toList());
  }
}
"#;
        let rules: Vec<_> = registry::all_rules()
            .iter()
            .filter(|r| r.languages.contains(&Language::Dart))
            .collect();
        let mut ctx = AnalysisContext::new(Path::new("dashboard.dart"), Language::Dart, src, rules);
        analyze(&mut ctx);
        let ids: Vec<&str> = ctx.issues.iter().map(|i| i.rule_id.as_str()).collect();
        for expected in [
            "GCI201",
            "GCI202",
            "GCI203-DART",
            "GCI534-DART",
            "GCI535-DART",
            "GCI79",
        ] {
            assert!(ids.contains(&expected), "Missing {expected} in {ids:?}");
        }
    }
}
