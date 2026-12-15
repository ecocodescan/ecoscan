use crate::engine::common::{
    check_unoptimized_svg, contains_heavy_image_ext, find_substring_col, AnalysisContext,
};
use crate::model::Language;
use regex::Regex;
use std::collections::HashMap;
use std::sync::LazyLock;

static HTML_IMG_TAG_RE: LazyLock<Regex> =
    LazyLock::new(|| Regex::new(r"(?i)<img\b([^>]*)>").unwrap());
static HTML_MEDIA_TAG_RE: LazyLock<Regex> =
    LazyLock::new(|| Regex::new(r"(?i)<(video|audio)\b([^>]*)>").unwrap());
static HTML_INLINE_BLOCK_RE: LazyLock<Regex> =
    LazyLock::new(|| Regex::new(r"(?is)<(script|style)\b([^>]*)>(.*?)</(script|style)>").unwrap());
static HTML_SCRIPT_SRC_RE: LazyLock<Regex> =
    LazyLock::new(|| Regex::new(r"(?i)<script\b([^>]*)>").unwrap());
static HTML_IFRAME_RE: LazyLock<Regex> =
    LazyLock::new(|| Regex::new(r"(?i)<iframe\b([^>]*)>").unwrap());
static HTML_TAG_TOKEN_RE: LazyLock<Regex> =
    LazyLock::new(|| Regex::new(r"(?i)<(/?)([a-z][a-z0-9-]*)\b[^>]*>").unwrap());
static HTML_TRACKER_RE: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(r"(?i)(?:googletagmanager\.com|google-analytics\.com/analytics\.js|connect\.facebook\.net|static\.hotjar\.com|cdn\.segment\.com|mixpanel\.com)").unwrap()
});
static CSS_RULE_BLOCK_RE: LazyLock<Regex> =
    LazyLock::new(|| Regex::new(r"(?s)([^{}]+)\{([^{}]+)\}").unwrap());
static CSS_IMPORT_RE: LazyLock<Regex> =
    LazyLock::new(|| Regex::new(r"(?i)@import\s+(?:url\s*\()?[^;]+;").unwrap());
static CSS_ANIM_RE: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(r"(?i)(?:@keyframes\b|\b(?:animation|animation-name|transition)\s*:)").unwrap()
});

pub fn analyze(ctx: &mut AnalysisContext<'_>) {
    match ctx.language {
        Language::Html => analyze_html(ctx),
        Language::Css => analyze_css(ctx),
        _ => {}
    }
}

fn analyze_html(ctx: &mut AnalysisContext<'_>) {
    let lower_full = ctx.source.to_ascii_lowercase();

    // GCI30: Stylesheet link without print media
    if lower_full.contains("<link")
        && lower_full.contains("stylesheet")
        && !lower_full.contains("media=\"print\"")
        && !lower_full.contains("media='print'")
        && !lower_full.contains("@media print")
    {
        for (idx, line) in ctx.lines.iter().enumerate() {
            let ll = line.to_ascii_lowercase();
            if ll.contains("<link") && ll.contains("stylesheet") {
                let (col, end_col) = find_substring_col(line, "<link");
                ctx.report(
                    "GCI30",
                    idx + 1,
                    col,
                    end_col,
                    "HTML links stylesheet without a print stylesheet (`media=\"print\"` or `@media print`)",
                );
                break;
            }
        }
    }

    // Inline <svg> in HTML
    if lower_full.contains("<svg") {
        if let Some(reason) = check_unoptimized_svg(ctx.source) {
            for (idx, line) in ctx.lines.iter().enumerate() {
                if line.to_ascii_lowercase().contains("<svg") {
                    let (col, end_col) = find_substring_col(line, "<svg");
                    ctx.report("GCI10", idx + 1, col, end_col, reason);
                    break;
                }
            }
        }
    }

    // Large inline <script> or <style> (GCI-WEB-INLINE)
    for cap in HTML_INLINE_BLOCK_RE.captures_iter(ctx.source) {
        let tag = cap.get(1).unwrap().as_str().to_ascii_lowercase();
        let attrs = cap.get(2).unwrap().as_str().to_ascii_lowercase();
        let body = cap.get(3).unwrap().as_str();
        if tag == "script" && attrs.contains("src=") {
            continue;
        }
        let body_lines = body.lines().filter(|l| !l.trim().is_empty()).count();
        if body_lines >= 12 || body.len() > 600 {
            let offset = cap.get(0).unwrap().start();
            let line = ctx.source[..offset].bytes().filter(|&b| b == b'\n').count() + 1;
            ctx.report(
                "GCI-WEB-INLINE",
                line,
                1,
                10,
                format!("Large inline `<{tag}>` block ({body_lines} lines) prevents browser caching; outsource to external file"),
            );
        }
    }

    let mut in_comment = false;
    let mut in_head = false;
    let mut open_depth = 0usize;
    let mut max_depth = 0usize;
    let mut total_tags = 0usize;
    let mut reported_dom_bloat = false;

    for idx in 0..ctx.lines.len() {
        let line = ctx.lines[idx];
        let line_num = idx + 1;
        let trimmed = line.trim();
        if trimmed.starts_with("<!--") && !trimmed.contains("-->") {
            in_comment = true;
            continue;
        }
        if in_comment {
            if trimmed.contains("-->") {
                in_comment = false;
            }
            continue;
        }
        if trimmed.starts_with("<!--") && trimmed.ends_with("-->") {
            continue;
        }

        let lower_line = line.to_ascii_lowercase();
        let line_starts_head = lower_line.contains("<head");
        let line_ends_head = lower_line.contains("</head>");
        if line_starts_head {
            in_head = true;
        }
        let line_in_head = in_head;
        if line_ends_head {
            in_head = false;
        }

        // GSF-04: Excessive DOM depth or element count
        for cap in HTML_TAG_TOKEN_RE.captures_iter(line) {
            let full_tok = cap.get(0).map(|m| m.as_str()).unwrap_or("");
            let is_close = !cap.get(1).map(|m| m.as_str()).unwrap_or("").is_empty();
            let tag_name = cap
                .get(2)
                .map(|m| m.as_str())
                .unwrap_or("")
                .to_ascii_lowercase();
            let is_void = full_tok.ends_with("/>")
                || matches!(
                    tag_name.as_str(),
                    "meta"
                        | "link"
                        | "img"
                        | "br"
                        | "hr"
                        | "input"
                        | "source"
                        | "area"
                        | "base"
                        | "col"
                        | "embed"
                        | "param"
                        | "track"
                        | "wbr"
                );
            if is_close {
                open_depth = open_depth.saturating_sub(1);
            } else {
                total_tags += 1;
                if !is_void {
                    open_depth += 1;
                    max_depth = max_depth.max(open_depth);
                }
            }
        }
        if !reported_dom_bloat && ctx.has_rule("GSF-04") && (max_depth > 20 || total_tags > 800) {
            reported_dom_bloat = true;
            ctx.report(
                "GSF-04",
                line_num,
                1,
                10,
                format!("Excessive DOM complexity (depth {max_depth}, elements {total_tags}); flatten layout"),
            );
        }

        // GCI25, GCI31, GCI-WEB-IMG-RESIZE, GSF-02, GSF-03
        for cap in HTML_IMG_TAG_RE.captures_iter(line) {
            let attrs = cap.get(1).unwrap().as_str();
            let lower = attrs.to_ascii_lowercase();
            let m = cap.get(0).unwrap();
            if !lower.contains("src=") || lower.contains("src=\"\"") || lower.contains("src=''") {
                ctx.report(
                    "GCI25",
                    line_num,
                    m.start() + 1,
                    m.end() + 1,
                    "HTML <img> element has empty or missing `src` attribute",
                );
            }
            if let Some(img) = contains_heavy_image_ext(attrs) {
                if img.to_ascii_lowercase().ends_with(".gif") && ctx.has_rule("GSF-03") {
                    ctx.report(
                        "GSF-03",
                        line_num,
                        m.start() + 1,
                        m.end() + 1,
                        "GIF image `<img>` detected; replace animated GIFs with `<video>` or WebP/AVIF",
                    );
                }
                ctx.report(
                    "GCI31",
                    line_num,
                    m.start() + 1,
                    m.end() + 1,
                    format!("Heavy image format `{img}` in <img>; prefer WebP, AVIF, or SVG"),
                );
            }
            if ctx.has_rule("GSF-02")
                && lower.contains("src=")
                && !lower.contains("loading=")
                && !lower.contains("fetchpriority=\"high\"")
            {
                ctx.report(
                    "GSF-02",
                    line_no_or(line_num),
                    m.start() + 1,
                    m.end() + 1,
                    "Offscreen `<img>` should declare `loading=\"lazy\"`",
                );
            }
            if lower.contains("width=")
                && lower.contains("height=")
                && !lower.contains("srcset")
                && contains_heavy_image_ext(attrs).is_some()
            {
                ctx.report(
                    "GCI-WEB-IMG-RESIZE",
                    line_num,
                    m.start() + 1,
                    m.end() + 1,
                    "<img> uses width/height attributes on raster image without responsive srcset",
                );
            }
        }

        // GSF-05 & WSG-3.5: Render-blocking or third-party <script src=...>
        if ctx.has_rule("GSF-05") || ctx.has_rule("WSG-3.5") {
            for cap in HTML_SCRIPT_SRC_RE.captures_iter(line) {
                let attrs = cap
                    .get(1)
                    .map(|m| m.as_str())
                    .unwrap_or("")
                    .to_ascii_lowercase();
                if attrs.contains("src=")
                    && !attrs.contains("defer")
                    && !attrs.contains("async")
                    && !attrs.contains("type=\"module\"")
                    && !attrs.contains("type='module'")
                {
                    let m = cap.get(0).unwrap();
                    if line_in_head && ctx.has_rule("GSF-05") {
                        ctx.report(
                            "GSF-05",
                            line_num,
                            m.start() + 1,
                            m.end() + 1,
                            "Render-blocking `<script>` inside `<head>`; add `defer` or `async`",
                        );
                    }
                    if ctx.has_rule("WSG-3.5")
                        && (attrs.contains("http://") || attrs.contains("https://"))
                    {
                        ctx.report(
                            "WSG-3.5",
                            line_num,
                            m.start() + 1,
                            m.end() + 1,
                            "External third-party `<script>` lacks `async`/`defer` and adds external CDN handshakes",
                        );
                    }
                }
            }
        }

        // GWF-02: Lazy-load <iframe>
        if ctx.has_rule("GWF-02") {
            for cap in HTML_IFRAME_RE.captures_iter(line) {
                let attrs = cap
                    .get(1)
                    .map(|m| m.as_str())
                    .unwrap_or("")
                    .to_ascii_lowercase();
                if !attrs.contains("loading=") {
                    let m = cap.get(0).unwrap();
                    ctx.report(
                        "GWF-02",
                        line_num,
                        m.start() + 1,
                        m.end() + 1,
                        "Embedded `<iframe>` missing `loading=\"lazy\"`",
                    );
                }
            }
        }

        // RGESN-4.8: Google Fonts stylesheet link missing display=swap
        if ctx.has_rule("RGESN-4.8")
            && lower_line.contains("fonts.googleapis.com")
            && !lower_line.contains("display=swap")
            && !lower_line.contains("display=optional")
        {
            let (col, end_col) = find_substring_col(line, "fonts.googleapis.com");
            ctx.report(
                "RGESN-4.8",
                line_num,
                col,
                end_col,
                "Web font request missing `display=swap` (or `optional`); restrict weights and use system fallback",
            );
        }

        // GCI36 & WSG-2.9: <video> / <audio> autoplay or preload="auto"
        for cap in HTML_MEDIA_TAG_RE.captures_iter(line) {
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
                    format!("<{tag}> uses `autoplay` or `preload=\"auto\"`; remove autoplay and use `preload=\"none\"`"),
                );
                if ctx.has_rule("WSG-2.9") {
                    ctx.report(
                        "WSG-2.9",
                        line_num,
                        m.start() + 1,
                        m.end() + 1,
                        format!(
                            "W3C WSG 2.9: Disable `autoplay` and eager media preloading on <{tag}>"
                        ),
                    );
                }
            }
        }

        // GSF-08: Analytics/tracking bloat
        if ctx.has_rule("GSF-08") {
            if let Some(m) = HTML_TRACKER_RE.find(line) {
                ctx.report(
                    "GSF-08",
                    line_num,
                    m.start() + 1,
                    m.end() + 1,
                    "Heavy analytics/tracking script adds ongoing network/CPU overhead; limit or self-host minimal telemetry",
                );
            }
        }

        // RGESN-4.2: Infinite scroll attributes
        if ctx.has_rule("RGESN-4.2")
            && (lower_line.contains("infinite-scroll") || lower_line.contains("data-infinite"))
        {
            let (col, end_col) = find_substring_col(&lower_line, "infinite");
            ctx.report(
                "RGESN-4.2",
                line_num,
                col,
                end_col,
                "Infinite scroll detected in HTML; prefer explicit pagination controls",
            );
        }

        // GCI-WEB-SOCIAL
        if line.contains("platform.twitter.com/widgets")
            || line.contains("connect.facebook.net")
            || line.contains("apis.google.com/js/platform.js")
            || line.contains("addthis.com")
            || line.contains("sharethis.com")
        {
            let (col, end_col) = find_substring_col(line, "http");
            ctx.report(
                "GCI-WEB-SOCIAL",
                line_num,
                col,
                end_col,
                "Official social sharing widget script detected; prefer lightweight direct share links",
            );
        }
    }
}

fn line_no_or(n: usize) -> usize {
    n.max(1)
}

fn analyze_css(ctx: &mut AnalysisContext<'_>) {
    // Strip CSS /* ... */ comments while preserving newlines
    let stripped = strip_css_comments(ctx.source);
    let lower_stripped = stripped.to_ascii_lowercase();
    let has_reduced_motion = lower_stripped.contains("prefers-reduced-motion");
    let has_color_scheme = lower_stripped.contains("prefers-color-scheme");
    let mut defines_colors = false;

    if ctx.has_rule("GWF-02") {
        for m in CSS_IMPORT_RE.find_iter(&stripped) {
            let line = stripped[..m.start()]
                .bytes()
                .filter(|&b| b == b'\n')
                .count()
                + 1;
            ctx.report(
                "GWF-02",
                line,
                1,
                20,
                "CSS `@import` serializes stylesheet fetches; bundle or `<link>` stylesheets instead",
            );
        }
    }

    // Track duplicate declaration bodies for GCI-WEB-CSS-GROUP
    let mut decl_blocks: HashMap<String, Vec<usize>> = HashMap::new();

    for cap in CSS_RULE_BLOCK_RE.captures_iter(&stripped) {
        let selector = cap.get(1).unwrap().as_str().trim();
        let body = cap.get(2).unwrap().as_str();
        let offset = cap.get(0).unwrap().start();
        let line = stripped[..offset].bytes().filter(|&b| b == b'\n').count() + 1;

        if selector.starts_with("@media") || selector.starts_with("@supports") {
            continue;
        }

        let lower_body = body.to_ascii_lowercase();
        let lower_selector = selector.to_ascii_lowercase();
        if lower_body.contains("background") || lower_body.contains("color:") {
            defines_colors = true;
        }

        if ctx.has_rule("RGESN-4.8")
            && lower_selector.contains("@font-face")
            && !lower_body.contains("font-display")
        {
            ctx.report(
                "RGESN-4.8",
                line,
                1,
                15,
                "`@font-face` declaration omits `font-display: swap` (or `optional`)",
            );
        }

        if ctx.has_rule("GWF-01") && lower_body.contains("font-family:") {
            let has_fallback = lower_body.contains("system-ui")
                || lower_body.contains("-apple-system")
                || lower_body.contains("sans-serif")
                || lower_body.contains("serif")
                || lower_body.contains("monospace");
            if !has_fallback {
                ctx.report(
                    "GWF-01",
                    line,
                    1,
                    15,
                    "`font-family` should include a system/generic font fallback (`system-ui`, `sans-serif`)",
                );
            }
        }

        // GCI26: Expanded directional properties
        let margin_sides = ["margin-top", "margin-right", "margin-bottom", "margin-left"]
            .iter()
            .filter(|k| lower_body.contains(*k))
            .count();
        let pad_sides = [
            "padding-top",
            "padding-right",
            "padding-bottom",
            "padding-left",
        ]
        .iter()
        .filter(|k| lower_body.contains(*k))
        .count();
        if margin_sides >= 3 || pad_sides >= 3 {
            ctx.report(
                "GCI26",
                line,
                1,
                15,
                format!("CSS rule `{selector}` uses expanded margin/padding properties; use shorthand notation"),
            );
        }

        // GCI29: CSS animations / transitions
        if !has_reduced_motion && CSS_ANIM_RE.is_match(body) {
            ctx.report(
                "GCI29",
                line,
                1,
                15,
                format!("CSS rule `{selector}` defines animation/transition without `@media (prefers-reduced-motion)`"),
            );
        }

        // GCI31 & GSF-03: Heavy image / GIF url(...)
        if let Some(img) = contains_heavy_image_ext(body) {
            if img.to_ascii_lowercase().ends_with(".gif") && ctx.has_rule("GSF-03") {
                ctx.report(
                    "GSF-03",
                    line,
                    1,
                    15,
                    "CSS references `.gif` asset; prefer WebP/AVIF or lightweight vector/video",
                );
            }
            ctx.report(
                "GCI31",
                line,
                1,
                15,
                format!("CSS references heavy image `{img}`; prefer .webp, .avif, or .svg"),
            );
        }

        // GCI-WEB-CSS-GROUP: Normalize declarations
        let mut props: Vec<String> = body
            .split(';')
            .map(|p| {
                p.split_whitespace()
                    .collect::<Vec<_>>()
                    .join(" ")
                    .to_ascii_lowercase()
            })
            .filter(|p| !p.is_empty())
            .collect();
        if props.len() >= 2 {
            props.sort();
            let sig = props.join(";");
            decl_blocks.entry(sig).or_default().push(line);
        }
    }

    for (_sig, lines) in decl_blocks {
        if lines.len() >= 2 {
            for &l in &lines[1..] {
                ctx.report(
                    "GCI-WEB-CSS-GROUP",
                    l,
                    1,
                    15,
                    "Duplicate CSS declaration block found; group matching selectors together",
                );
            }
        }
    }

    if ctx.has_rule("GWF-01") && defines_colors && !has_color_scheme {
        ctx.report(
            "GWF-01",
            1,
            1,
            10,
            "Stylesheet sets theme colors without `@media (prefers-color-scheme: dark)` to support low-power dark displays",
        );
    }
}

fn strip_css_comments(src: &str) -> String {
    let bytes = src.as_bytes();
    let bytes_len = bytes.len();
    let mut out = Vec::with_capacity(bytes_len);
    let mut i = 0usize;
    while i < bytes_len {
        if bytes[i] == b'/' && i + 1 < bytes_len && bytes[i + 1] == b'*' {
            i += 2;
            while i < bytes_len {
                if bytes[i] == b'\n' {
                    out.push(b'\n');
                }
                if bytes[i] == b'*' && i + 1 < bytes_len && bytes[i + 1] == b'/' {
                    i += 2;
                    break;
                }
                i += 1;
            }
        } else {
            out.push(bytes[i]);
            i += 1;
        }
    }
    String::from_utf8_lossy(&out).into_owned()
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::model::{Language, RuleMetadata};
    use crate::registry::all_rules;
    use std::path::Path;

    #[test]
    fn flags_html_and_css_web_sustainability_rules() {
        let html = "\
<html>
<head><script src=\"/app.js\"></script><link href=\"https://fonts.googleapis.com/css2?family=Inter\" rel=\"stylesheet\"></head>
<body><img src=\"hero.gif\"><iframe src=\"https://example.com\"></iframe></body>
</html>";
        let html_rules: Vec<&'static RuleMetadata> = all_rules()
            .iter()
            .filter(|r| r.languages.contains(&Language::Html))
            .collect();
        let mut hctx =
            AnalysisContext::new(Path::new("index.html"), Language::Html, html, html_rules);
        analyze(&mut hctx);
        let h_ids: Vec<&str> = hctx.issues.iter().map(|i| i.rule_id.as_str()).collect();
        assert!(h_ids.contains(&"GSF-02"));
        assert!(h_ids.contains(&"GSF-03"));
        assert!(h_ids.contains(&"GSF-05"));
        assert!(h_ids.contains(&"GWF-02"));
        assert!(h_ids.contains(&"RGESN-4.8"));

        let css = "@import url('reset.css');\n@font-face { font-family: CustomFont; }\nbody { color: #222; }\n";
        let css_rules: Vec<&'static RuleMetadata> = all_rules()
            .iter()
            .filter(|r| r.languages.contains(&Language::Css))
            .collect();
        let mut cctx = AnalysisContext::new(Path::new("styles.css"), Language::Css, css, css_rules);
        analyze(&mut cctx);
        let c_ids: Vec<&str> = cctx.issues.iter().map(|i| i.rule_id.as_str()).collect();
        assert!(c_ids.contains(&"GWF-02"));
        assert!(c_ids.contains(&"RGESN-4.8"));
        assert!(c_ids.contains(&"GWF-01"));
    }
}
