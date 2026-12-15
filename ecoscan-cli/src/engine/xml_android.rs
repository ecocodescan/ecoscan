use crate::engine::common::{check_unoptimized_svg, find_substring_col, AnalysisContext};
use regex::Regex;
use roxmltree::Document;
use std::sync::LazyLock;

static HEX_COLOR_RE: LazyLock<Regex> =
    LazyLock::new(|| Regex::new(r"^#(?:[0-9a-fA-F]{6}|[0-9a-fA-F]{8}|[0-9a-fA-F]{3})$").unwrap());
static LIGHT_THEME_RE: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(r"Theme\.(?:Holo|Material|AppCompat|MaterialComponents)\.Light\b").unwrap()
});

pub fn analyze(ctx: &mut AnalysisContext<'_>) {
    let is_svg = ctx
        .file
        .extension()
        .and_then(|e| e.to_str())
        .map(|s| s.eq_ignore_ascii_case("svg"))
        .unwrap_or(false)
        || ctx.source.to_ascii_lowercase().contains("<svg");

    if is_svg {
        if let Some(reason) = check_unoptimized_svg(ctx.source) {
            let line = ctx
                .lines
                .iter()
                .position(|l| l.to_ascii_lowercase().contains("<svg"))
                .map(|i| i + 1)
                .unwrap_or(1);
            ctx.report("GCI10", line, 1, 10, reason);
        }
        return;
    }

    let Ok(doc) = Document::parse(ctx.source) else {
        // Fallback line-based checks if XML is partial/malformed
        fallback_android_xml(ctx);
        return;
    };

    let root = doc.root_element();
    let is_manifest = root.tag_name().name() == "manifest";

    let mut has_charge_receiver = false;
    let mut has_save_mode_receiver = false;
    let mut app_line: Option<usize> = None;

    for node in doc.descendants() {
        if !node.is_element() {
            continue;
        }
        let tag = node.tag_name().name();
        let pos = doc.text_pos_at(node.range().start);
        let line = pos.row as usize;
        let col = pos.col as usize;

        if tag == "application" && app_line.is_none() {
            app_line = Some(line);
        }

        // GCI540: BOOT_COMPLETED receiver
        if tag == "action" {
            for attr in node.attributes() {
                let val = attr.value();
                if val == "android.intent.action.BOOT_COMPLETED" {
                    ctx.report(
                        "GCI540",
                        line,
                        col,
                        col + 15,
                        "BroadcastReceiver listens for `BOOT_COMPLETED`, triggering silent startup services",
                    );
                }
                if val.contains("ACTION_POWER_CONNECTED")
                    || val.contains("ACTION_POWER_DISCONNECTED")
                    || val.contains("BATTERY_LOW")
                    || val.contains("BATTERY_OKAY")
                {
                    has_charge_receiver = true;
                }
                if val.contains("BATTERY_CHANGED") || val.contains("POWER_SAVE_MODE") {
                    has_save_mode_receiver = true;
                }
            }
        }

        // GCI542 / GCI507, GCI543, GCI544: Manifest permissions
        if tag == "uses-permission" {
            for attr in node.attributes() {
                let val = attr.value();
                if val == "android.permission.WAKE_LOCK" {
                    ctx.report(
                        "GCI542",
                        line,
                        col,
                        col + 20,
                        "Manifest requests `WAKE_LOCK` permission allowing CPU to stay awake during idle",
                    );
                    ctx.report(
                        "GCI507",
                        line,
                        col,
                        col + 20,
                        "Android `WAKE_LOCK` permission detected; prefer WorkManager/JobScheduler",
                    );
                } else if val == "android.permission.REQUEST_COMPANION_RUN_IN_BACKGROUND" {
                    ctx.report(
                        "GCI543",
                        line,
                        col,
                        col + 20,
                        "Manifest requests `REQUEST_COMPANION_RUN_IN_BACKGROUND` bypassing battery restrictions",
                    );
                } else if val == "android.permission.REQUEST_IGNORE_BATTERY_OPTIMIZATIONS" {
                    ctx.report(
                        "GCI544",
                        line,
                        col,
                        col + 20,
                        "Manifest requests `REQUEST_IGNORE_BATTERY_OPTIMIZATIONS` bypassing Android Doze",
                    );
                }
            }
        }

        // Element attributes: keepScreenOn, hardwareAccelerated, light theme, bright hex colors
        for attr in node.attributes() {
            let name = attr.name();
            let val = attr.value();
            if name == "keepScreenOn" && val == "true" {
                ctx.report(
                    "GCI541",
                    line,
                    col,
                    col + 20,
                    "`android:keepScreenOn=\"true\"` prevents screen sleep and drains battery",
                );
                ctx.report(
                    "GCI505",
                    line,
                    col,
                    col + 20,
                    "XML layout keeps screen on (`android:keepScreenOn=\"true\"`)",
                );
            }
            if name == "hardwareAccelerated" && val == "true" {
                ctx.report(
                    "GCI549",
                    line,
                    col,
                    col + 20,
                    "`android:hardwareAccelerated=\"true\"` increases RAM and GPU memory footprint",
                );
            }
            if (name == "theme" || name == "parent") && LIGHT_THEME_RE.is_match(val) {
                ctx.report(
                    "GCI548",
                    line,
                    col,
                    col + 20,
                    format!("Light Android theme `{val}` increases OLED display energy consumption; prefer Dark/DayNight theme"),
                );
            }
            if HEX_COLOR_RE.is_match(val) && is_bright_hex(val) {
                ctx.report(
                    "GCI547",
                    line,
                    col,
                    col + 10,
                    format!("High-luminance color `{val}` in Android XML increases OLED screen power draw"),
                );
            }
        }

        // <color name="..."> #FFFFFF </color>
        if tag == "color" {
            if let Some(txt) = node.text().map(|t| t.trim()) {
                if HEX_COLOR_RE.is_match(txt) && is_bright_hex(txt) {
                    ctx.report(
                        "GCI547",
                        line,
                        col,
                        col + 10,
                        format!("High-luminance color resource `{txt}` increases OLED display energy usage"),
                    );
                }
            }
        }
    }

    if is_manifest {
        if let Some(line) = app_line {
            if !has_charge_receiver {
                ctx.report(
                    "GCI545",
                    line,
                    1,
                    12,
                    "AndroidManifest does not declare charging/battery-level broadcast receivers (`ACTION_POWER_CONNECTED`/`BATTERY_LOW`)",
                );
            }
            if !has_save_mode_receiver {
                ctx.report(
                    "GCI546",
                    line,
                    1,
                    12,
                    "AndroidManifest does not declare `BATTERY_CHANGED` / power-save awareness receiver",
                );
            }
        }
    }
}

fn fallback_android_xml(ctx: &mut AnalysisContext<'_>) {
    for idx in 0..ctx.lines.len() {
        let line = ctx.lines[idx];
        let ln = idx + 1;
        if line.contains("android:keepScreenOn=\"true\"") {
            let (c, e) = find_substring_col(line, "keepScreenOn");
            ctx.report(
                "GCI541",
                ln,
                c,
                e,
                "`android:keepScreenOn=\"true\"` prevents screen sleep",
            );
        }
        if line.contains("android.permission.WAKE_LOCK") {
            let (c, e) = find_substring_col(line, "WAKE_LOCK");
            ctx.report(
                "GCI542",
                ln,
                c,
                e,
                "Manifest requests `WAKE_LOCK` permission",
            );
        }
        if line.contains("REQUEST_IGNORE_BATTERY_OPTIMIZATIONS") {
            let (c, e) = find_substring_col(line, "REQUEST_IGNORE_BATTERY_OPTIMIZATIONS");
            ctx.report(
                "GCI544",
                ln,
                c,
                e,
                "Manifest requests `REQUEST_IGNORE_BATTERY_OPTIMIZATIONS`",
            );
        }
        if LIGHT_THEME_RE.is_match(line) {
            let (c, e) = find_substring_col(line, "Light");
            ctx.report(
                "GCI548",
                ln,
                c,
                e,
                "Light Android theme increases OLED energy draw",
            );
        }
    }
}

fn is_bright_hex(hex: &str) -> bool {
    let digits = hex.trim_start_matches('#');
    let (r, g, b) = match digits.len() {
        3 => {
            let chars: Vec<u8> = digits
                .chars()
                .filter_map(|c| c.to_digit(16).map(|d| (d * 17) as u8))
                .collect();
            if chars.len() != 3 {
                return false;
            }
            (chars[0], chars[1], chars[2])
        }
        6 => {
            let r = u8::from_str_radix(&digits[0..2], 16).unwrap_or(0);
            let g = u8::from_str_radix(&digits[2..4], 16).unwrap_or(0);
            let b = u8::from_str_radix(&digits[4..6], 16).unwrap_or(0);
            (r, g, b)
        }
        8 => {
            // AARRGGBB in Android XML
            let a = u8::from_str_radix(&digits[0..2], 16).unwrap_or(255);
            if a < 128 {
                return false;
            }
            let r = u8::from_str_radix(&digits[2..4], 16).unwrap_or(0);
            let g = u8::from_str_radix(&digits[4..6], 16).unwrap_or(0);
            let b = u8::from_str_radix(&digits[6..8], 16).unwrap_or(0);
            (r, g, b)
        }
        _ => return false,
    };

    let lum = (0.2126 * (r as f64) + 0.7152 * (g as f64) + 0.0722 * (b as f64)) / 255.0;
    lum >= 0.78
}
