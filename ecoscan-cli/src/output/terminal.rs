use crate::audit::DependencyAuditReport;
use crate::bench::BenchReport;
use crate::carbon::{CarbonEstimateReport, ScenarioComparison};
use crate::fixer::{count_fixable_issues, FileFixSummary};
use crate::model::{
    Issue, Language, OrgMetadata, ProjectProfile, QualityGateResult, RuleMetadata, RuleSource,
    RuleStatus, ScanReport, Severity, ECO_DENSITY_DECAY_K, ECO_SCORE_DEBT_WEIGHT,
    ECO_SCORE_DENSITY_WEIGHT,
};
use crate::registry;
use crate::storage::{
    CachePruneReport, CacheStatsReport, HistoryPruneReport, HistoryStats, RecordedScanOutcome,
    ScanDiff, ScanSummaryRow,
};
use crate::suppress::SuppressOutcome;
use crate::telemetry::{EnrichedScanEnvelope, TelemetryCalibrationReport, TelemetrySample};
use crate::upgrade::UpgradeReport;
use colored::control::SHOULD_COLORIZE;
use colored::{ColoredString, Colorize};
use std::collections::{BTreeMap, HashMap};
use std::path::Path;

const PANEL_W: usize = 94;

/// Prints a concise overview when bare `ecoscan` is invoked with no arguments.
pub fn print_tool_overview() {
    println!();
    println!(
        "{} {} {}",
        "Ecoscan".bright_green().bold(),
        "|".dimmed(),
        format!("ecoCode Rules Engine v{}", env!("CARGO_PKG_VERSION"))
            .cyan()
            .bold()
    );
    println!("{}", "=".repeat(78).dimmed());
    println!("What it is:");
    println!("  Multi-language Rust CLI static analyzer that detects software sustainability,");
    println!("  energy-efficiency, carbon, memory, SQL, AI-compute, web, and container issues.");
    println!();
    println!(
        "Built-in Rulebooks ({} rules across {} languages):",
        registry::all_rules().len(),
        Language::ALL.len()
    );
    println!("  • Creedengo / ecoCode (Approved, In-Progress, Open-PR, Flutter/Dart & Rust)");
    println!("  • CAST Highlight Green Impact Patterns & Cross-File N+1 Call-Graph");
    println!("  • Green Software Foundation Patterns, Cloud IaC & Green AI (GSF/AI/TF/CI)");
    println!("  • RGESN 2024 French Digital Eco-Design Standard");
    println!("  • Green Web Foundation / W3C WSG / INR GR491 & CNUMR Best Practices");
    println!("  • Green Metrics Tool Container, Compose & Idle Polling Rules");
    println!("  • AWS Well-Architected Sustainability Pillar & Checkov (AWS-SUS / CKV_AWS)");
    println!("  • User-defined Custom Rules (TOML, JSON, or inline CLI rule spec)");
    println!();
    println!("How to use:");
    println!("  ecoscan scan                        Scan current directory and subdirectories");
    println!("  ecoscan scan <path>                 Scan a target folder or file");
    println!("  ecoscan scan --staged | --changed   Scan only git staged or working-tree changes");
    println!(
        "  ecoscan scan --watch [<path>]       Watch files and re-scan interactively on change"
    );
    println!("  ecoscan scan --html [report.html]   Generate HTML report with SVG history trends");
    println!("  ecoscan scan -i <pat>               Ignore by rule ID, rule name, file, or folder");
    println!("  ecoscan scan -r <rule|file|spec>    Filter rule ID or load/define custom rule");
    println!(
        "  ecoscan scan --top <N>              Show top N findings in table (full summary kept)"
    );
    println!("  ecoscan scan --no-cache             Bypass incremental SHA-256 file cache");
    println!("  ecoscan scan --otlp <URL>           Push OpenTelemetry OTLP metrics after scan");
    println!(
        "  ecoscan fix [--dry-run] [<path>]    Auto-remediate supported sustainability issues"
    );
    println!("  ecoscan lsp                         Start IDE Language Server (JSON-RPC stdio)");
    println!(
        "  ecoscan serve [--port 8787]         Launch interactive local web dashboard over SQLite"
    );
    println!(
        "  ecoscan audit [<path>]              Audit SBOM lockfile duplicates & SWDM bundle cost"
    );
    println!(
        "  ecoscan correlate --source <s>      Ingest Kepler/Scaphandre/CodeCarbon measurements"
    );
    println!("  ecoscan completions <shell>         Generate bash/zsh/fish/powershell completions");
    println!("  ecoscan rules [--source <fw>]       List rules by language, status, or framework");
    println!("  ecoscan explain <RULE_ID>           Inspect impact & suggested fix for a rule");
    println!("  ecoscan languages                   Show supported languages & extensions");
    println!("  ecoscan init                        Generate starter .ecoscan.toml config");
    println!(
        "  ecoscan suppress <file> -l N -r ID  Insert inline `ecoscan-ignore` or edit .ecoscan.toml"
    );
    println!(
        "  ecoscan history [--show <id>]       View, prune (--prune), or clear SQLite history"
    );
    println!(
        "  ecoscan cache stats|prune|clear     Inspect or prune incremental SHA-256 file cache"
    );
    println!("  ecoscan bench --profile NAME -- CMD  Benchmark wall time and model energy");
    println!("  ecoscan compare FROM TO             Compare deployment scenarios");
    println!(
        "  ecoscan upgrade [--check]           Self-upgrade binary from GitHub Releases or archive"
    );
    println!("  ecoscan stats [--project <p>]       View Eco-Score trends & recurring hotspots");
    println!("  ecoscan diff [<idA> <idB>]          Compare findings between two scans");
    println!(
        "  ecoscan export [--otlp <URL>]       Export company/team dashboard JSON or OTLP metrics"
    );
    println!("  ecoscan estimate --profile NAME     Model an annual deployment scenario");
    println!("  ecoscan measure [--input FILE]      Account for energy, electricity sources and SCI by interval");
    println!("  ecoscan -v | --version              Print Ecoscan & ecoCode version");
    println!("  ecoscan -h | --help                 Show full CLI reference");
    println!();
    println!("SQLite History:");
    println!("  Each `ecoscan scan` records stats & findings to ~/.ecoscan/history.db");
    println!("  Override location with --db <path> or skip via --no-history.");
    println!();
}

/// Full modern CLI report combining project metadata, Eco-Score methodology, KPIs,
/// findings table, severity distributions, previous-scan delta, and developer guidance.
pub fn print_enriched_terminal_report(
    env: &EnrichedScanEnvelope,
    detailed: bool,
    show_full_carbon: bool,
) {
    print_enriched_terminal_report_with_top(env, detailed, show_full_carbon, None);
}

pub fn print_enriched_terminal_report_with_top(
    env: &EnrichedScanEnvelope,
    detailed: bool,
    show_full_carbon: bool,
    top_limit: Option<usize>,
) {
    let report = &env.report;
    println!();
    print_project_header_panel(report, &env.project, &env.organization);
    print_ecoscore_and_footprint_panel(report, env.carbon.as_ref(), &env.quality_gate);

    let display_limit = top_limit.unwrap_or(usize::MAX);
    let shown_count = report.issues.len().min(display_limit);

    if report.issues.is_empty() {
        let msg = format!(
            "  {} No sustainability issues detected across {} file(s) ({} lines).",
            "PASS".bright_green().bold(),
            report.files_scanned,
            report.lines_scanned
        );
        println!(
            "{}\n{}\n{}\n",
            render_panel_top("Findings", "CLEAN", PANEL_W),
            render_panel_row(&msg, PANEL_W),
            render_panel_bottom(PANEL_W)
        );
    } else if detailed {
        println!(
            "{}",
            format!(
                "Detailed Findings (showing {shown_count} of {} issue(s))",
                report.issues.len()
            )
            .bright_green()
            .bold()
        );
        println!("{}", "─".repeat(PANEL_W + 4).dimmed());
        for issue in report.issues.iter().take(display_limit) {
            print_issue_block(issue);
        }
    } else {
        let use_color = SHOULD_COLORIZE.should_colorize();
        print!(
            "{}",
            render_findings_table_limited(report, use_color, top_limit)
        );
        if shown_count < report.issues.len() {
            println!(
                "  {} Showing top {} of {} finding(s) (omit `--top` to display all).",
                "Note:".cyan().bold(),
                shown_count,
                report.issues.len()
            );
        }
        println!();
    }

    print_severity_and_breakdown_panel(report);

    if show_full_carbon {
        if let Some(ref est) = env.carbon {
            print_carbon_estimate_report(est);
        }
    }

    print_previous_scan_comparison_panel(report, env.carbon.as_ref(), env.history.as_ref());
    print_developer_guidance_panel(report, env.carbon.as_ref(), &env.quality_gate);
}

/// Default CLI report: prints `ecoCode` header + version, formatted issue table, and summary.
pub fn print_terminal_report(report: &ScanReport) {
    let env = EnrichedScanEnvelope {
        measurement: None,
        report: report.clone(),
        organization: OrgMetadata::default(),
        project: ProjectProfile {
            project_name: report
                .root
                .file_name()
                .and_then(|n| n.to_str())
                .filter(|s| !s.is_empty() && *s != ".")
                .unwrap_or("workspace")
                .to_string(),
            detected_files_count: report.files_scanned,
            project_type: "Workspace Scan".to_string(),
            ..Default::default()
        },
        quality_gate: QualityGateResult::default(),
        carbon: None,
        history: None,
    };
    print_enriched_terminal_report(&env, false, false);
}

/// Renders a rounded bordered findings table with Severity, Rule ID, Rule Name,
/// Issue Type, Issues, Suggested Fix, File Name, Row, and Col.
pub fn render_findings_table(report: &ScanReport, use_color: bool) -> String {
    render_findings_table_limited(report, use_color, None)
}

pub fn render_findings_table_limited(
    report: &ScanReport,
    use_color: bool,
    top_limit: Option<usize>,
) -> String {
    let cols_env = std::env::var("COLUMNS")
        .ok()
        .and_then(|v| v.parse::<usize>().ok());
    let (w_sev, w_id, w_name, w_type, w_issues, w_fix, w_file, w_row, w_col) =
        if cols_env.is_some_and(|c| c >= 180) {
            (8, 14, 24, 17, 28, 30, 24, 4, 3)
        } else {
            (8, 14, 20, 15, 22, 24, 18, 4, 3)
        };

    let widths = [
        w_sev, w_id, w_name, w_type, w_issues, w_fix, w_file, w_row, w_col,
    ];
    let top = table_border(&widths, '╭', '┬', '╮', '─');
    let sep = table_border(&widths, '├', '┼', '┤', '─');
    let bot = table_border(&widths, '╰', '┴', '╯', '─');

    let mut out = String::new();
    out.push_str(&top);
    out.push('\n');

    let header_cells = [
        pad_right("Severity", w_sev),
        pad_right("Rule ID", w_id),
        pad_right("Rule Name", w_name),
        pad_right("Issue Type", w_type),
        pad_right("Issues", w_issues),
        pad_right("Suggested Fix", w_fix),
        pad_right("File Name", w_file),
        pad_left("Row", w_row),
        pad_left("Col", w_col),
    ];
    out.push_str(&format_table_row(&header_cells, true, None, use_color));
    out.push('\n');
    out.push_str(&sep);
    out.push('\n');

    let take_n = top_limit.unwrap_or(report.issues.len());
    let visible_issues: Vec<&Issue> = report.issues.iter().take(take_n).collect();
    for (idx, issue) in visible_issues.iter().enumerate() {
        let sev_lines = wrap_text(issue.severity.enterprise_label(), w_sev);
        let id_lines = wrap_text(&issue.rule_id, w_id);
        let name_lines = wrap_text(&issue.title, w_name);
        let type_str = format!(
            "{} · {}",
            issue.category.label(),
            issue.source.short_label()
        );
        let type_lines = wrap_text(&type_str, w_type);
        let issue_detail = format!("{} [{}]", issue.message, issue.remediation_cost);
        let issue_lines = wrap_text(&issue_detail, w_issues);
        let fix_lines = wrap_text(&issue.recommendation, w_fix);
        let file_str = display_relative_file(&report.root, &issue.file);
        let file_lines = wrap_text(&file_str, w_file);
        let row_str = issue.line.to_string();
        let col_str = issue.column.to_string();

        let height = sev_lines
            .len()
            .max(id_lines.len())
            .max(name_lines.len())
            .max(type_lines.len())
            .max(issue_lines.len())
            .max(fix_lines.len())
            .max(file_lines.len());

        for r in 0..height {
            let cells = [
                pad_right(sev_lines.get(r).map(String::as_str).unwrap_or(""), w_sev),
                pad_right(id_lines.get(r).map(String::as_str).unwrap_or(""), w_id),
                pad_right(name_lines.get(r).map(String::as_str).unwrap_or(""), w_name),
                pad_right(type_lines.get(r).map(String::as_str).unwrap_or(""), w_type),
                pad_right(
                    issue_lines.get(r).map(String::as_str).unwrap_or(""),
                    w_issues,
                ),
                pad_right(fix_lines.get(r).map(String::as_str).unwrap_or(""), w_fix),
                pad_right(file_lines.get(r).map(String::as_str).unwrap_or(""), w_file),
                pad_left(if r == 0 { &row_str } else { "" }, w_row),
                pad_left(if r == 0 { &col_str } else { "" }, w_col),
            ];
            out.push_str(&format_table_row(
                &cells,
                false,
                Some(issue.severity),
                use_color,
            ));
            out.push('\n');
        }

        if idx + 1 < visible_issues.len() {
            out.push_str(&sep);
            out.push('\n');
        }
    }

    out.push_str(&bot);
    out.push('\n');
    out
}

/// Verbose multi-line block report (`-f detailed`) with highlighted code snippets.
pub fn print_detailed_report(report: &ScanReport) {
    let env = EnrichedScanEnvelope {
        measurement: None,
        report: report.clone(),
        organization: OrgMetadata::default(),
        project: ProjectProfile {
            project_name: report
                .root
                .file_name()
                .and_then(|n| n.to_str())
                .filter(|s| !s.is_empty() && *s != ".")
                .unwrap_or("workspace")
                .to_string(),
            detected_files_count: report.files_scanned,
            project_type: "Workspace Scan".to_string(),
            ..Default::default()
        },
        quality_gate: QualityGateResult::default(),
        carbon: None,
        history: None,
    };
    print_enriched_terminal_report(&env, true, false);
}

pub fn print_compact_report(report: &ScanReport) {
    println!("# ecoCode v{}", report.version);
    for issue in &report.issues {
        let status_tag = format_status_plain(issue.status, issue.pr_number);
        println!(
            "{}:{}:{}: [{}] [{}] [{}|{}] {}",
            issue.file.display(),
            issue.line,
            issue.column,
            issue.severity.label(),
            issue.rule_id,
            issue.source.short_label(),
            status_tag,
            issue.message
        );
    }
    eprintln!(
        "Ecoscan (ecoCode v{}): {} issue(s) across {} file(s) ({} lines) in {}ms | Eco-Score: {:.1}/100 ({})",
        report.version,
        report.issues.len(),
        report.files_scanned,
        report.lines_scanned,
        report.duration_ms,
        report.eco_score,
        report.eco_grade
    );
}

fn print_issue_block(issue: &Issue) {
    let sev = format_severity(issue.severity);
    let status_badge = format_status_badge(issue.status, issue.pr_number);
    let rule_id = format!("[{}]", issue.rule_id).bright_white().bold();
    let title = issue.title.bold();

    println!(
        "{sev} {rule_id} {} {status_badge} {title}",
        format!("[{}]", issue.source.short_label()).cyan()
    );
    println!(
        "  {} {}:{}:{} ({})",
        "-->".bright_blue().bold(),
        issue.file.display(),
        issue.line,
        issue.column,
        issue.language.display_name().cyan()
    );

    let line_str = issue.line.to_string();
    let gutter_pad = " ".repeat(line_str.len());
    println!("  {} {}", gutter_pad, "|".bright_blue());

    let display_snippet = truncate_line(&issue.snippet, 120);
    println!(
        "  {} {} {}",
        line_str.bright_blue().bold(),
        "|".bright_blue(),
        display_snippet
    );

    let caret_offset = issue.column.saturating_sub(1).min(display_snippet.len());
    let caret_len = issue
        .end_column
        .saturating_sub(issue.column)
        .clamp(1, 40)
        .min(display_snippet.len().saturating_sub(caret_offset).max(1));
    println!(
        "  {} {} {}{}",
        gutter_pad,
        "|".bright_blue(),
        " ".repeat(caret_offset),
        "^".repeat(caret_len).bright_yellow().bold()
    );
    println!("  {} {} {}", gutter_pad, "= issue:".dimmed(), issue.message);
    println!("  {} {} {}", gutter_pad, "= impact:".green(), issue.impact);
    println!(
        "  {} {} {}",
        gutter_pad,
        "= fix:".cyan(),
        issue.recommendation
    );
    println!(
        "  {} {} type={} | ref={} | cost={} | tags={}",
        gutter_pad,
        "= meta:".dimmed(),
        issue.category.label().dimmed(),
        issue.creedengo_id.dimmed(),
        issue.remediation_cost.dimmed(),
        issue.tags.join(",").dimmed()
    );
    println!();
}

fn print_project_header_panel(report: &ScanReport, project: &ProjectProfile, org: &OrgMetadata) {
    let right_badge = format!(
        "ecoCode v{} · Ecoscan v{}",
        report.version,
        env!("CARGO_PKG_VERSION")
    );
    println!(
        "{}",
        render_panel_top("Ecoscan Sustainability Analyzer", &right_badge, PANEL_W)
    );

    let proj_name = if project.project_name.is_empty() {
        report
            .root
            .file_name()
            .and_then(|n| n.to_str())
            .filter(|s| !s.is_empty() && *s != ".")
            .unwrap_or("workspace")
    } else {
        project.project_name.as_str()
    };
    let repo_str = project.repo_name.as_deref().unwrap_or(proj_name);
    let git_rev = match (&project.git_branch, &project.git_commit) {
        (Some(b), Some(c)) if project.git_dirty => format!("{b} @ {c}*"),
        (Some(b), Some(c)) => format!("{b} @ {c}"),
        (Some(b), None) => b.clone(),
        (None, Some(c)) => c.clone(),
        (None, None) => "local (no git)".to_string(),
    };

    let team_label = org.team.as_deref().unwrap_or("unassigned (--team)");
    let org_label = org.org.as_deref().unwrap_or("-");
    let svc_label = org.service.as_deref().unwrap_or("-");
    let env_label = org.environment.as_deref().unwrap_or("-");

    println!(
        "{}",
        render_panel_cols(
            &format!("Project  : {}", proj_name.bright_white().bold()),
            &format!("Repo     : {}", repo_str.cyan()),
            PANEL_W
        )
    );
    println!(
        "{}",
        render_panel_cols(
            &format!("Team     : {} (Org: {})", team_label.bold(), org_label),
            &format!("Git Rev  : {git_rev}"),
            PANEL_W
        )
    );
    println!(
        "{}",
        render_panel_cols(
            &format!("Service  : {svc_label} (Env: {env_label})"),
            &format!("Topology : {}", project.topology.label().bold()),
            PANEL_W
        )
    );
    println!(
        "{}",
        render_panel_cols(
            &format!(
                "Files    : {} scanned ({} lines) in {}ms",
                report.files_scanned.to_string().bold(),
                report.lines_scanned,
                report.duration_ms
            ),
            &format!(
                "Target   : {}",
                truncate_line(&report.root.display().to_string(), 32)
            ),
            PANEL_W
        )
    );

    let langs_display = if !project.languages.is_empty() {
        project.languages.join(", ")
    } else if !report.issues.is_empty() {
        let mut uniq: Vec<&str> = report
            .issues
            .iter()
            .map(|i| i.language.display_name())
            .collect();
        uniq.sort_unstable();
        uniq.dedup();
        uniq.join(", ")
    } else {
        "auto-detected".to_string()
    };
    println!(
        "{}",
        render_panel_row(
            &format!("Languages: {}", truncate_line(&langs_display, PANEL_W - 12)),
            PANEL_W
        )
    );
    if !project.build_systems.is_empty() || !project.frameworks.is_empty() {
        let builds = if project.build_systems.is_empty() {
            "-".to_string()
        } else {
            project.build_systems.join(", ")
        };
        let fws = if project.frameworks.is_empty() {
            "-".to_string()
        } else {
            project.frameworks.join(", ")
        };
        println!(
            "{}",
            render_panel_cols(
                &format!("Builds   : {}", truncate_line(&builds, 34)),
                &format!("Frameworks: {}", truncate_line(&fws, 33)),
                PANEL_W
            )
        );
    }
    println!("{}", render_panel_bottom(PANEL_W));
    println!();
}

fn print_ecoscore_and_footprint_panel(
    report: &ScanReport,
    carbon: Option<&CarbonEstimateReport>,
    gate: &QualityGateResult,
) {
    let breakdown = report.eco_score_breakdown();
    let use_color = SHOULD_COLORIZE.should_colorize();
    let grade_colored = format_grade_badge(&report.eco_grade, use_color);
    let score_bar = render_progress_bar(report.eco_score, 22, use_color, true);
    let badge = format!("Grade {} · {:.1}/100", report.eco_grade, report.eco_score);

    println!(
        "{}",
        render_panel_top("Eco-Score & Sustainability Footprint", &badge, PANEL_W)
    );

    println!(
        "{}",
        render_panel_row(
            &format!(
                "ECO-SCORE  {}  {:>5.1}/100   Grade {}   SQALE: {} ({:.2}% EDR)",
                score_bar,
                report.eco_score,
                grade_colored,
                breakdown.sqale_rating.bold(),
                breakdown.debt_ratio_pct
            ),
            PANEL_W
        )
    );
    let gate_line = if !gate.configured {
        format!(
            "Gate     : {}  {}",
            "Open".dimmed(),
            "(enforce in CI via --max-critical 0 --min-score 80)".dimmed()
        )
    } else if gate.passed {
        format!(
            "Gate     : {}",
            "PASSED (all SLO checks green)".bright_green().bold()
        )
    } else {
        format!(
            "Gate     : {}",
            "FAILED (blocking violations)".bright_red().bold()
        )
    };
    println!("{}", render_panel_row(&gate_line, PANEL_W));
    if gate.configured && !gate.checks.is_empty() {
        let checks_summary: Vec<String> = gate
            .checks
            .iter()
            .map(|c| {
                let st = if c.passed { "PASS" } else { "FAIL" };
                format!("[{st}] {} ({} vs {})", c.rule, c.actual, c.threshold)
            })
            .collect();
        for wrapped in wrap_text(
            &format!("Checks   : {}", checks_summary.join(" · ")),
            PANEL_W,
        ) {
            println!("{}", render_panel_row(&wrapped, PANEL_W));
        }
    }

    println!("{}", render_panel_sep(None, PANEL_W));
    println!(
        "{}",
        render_panel_cols(
            &format!(
                "Files Scanned  : {} ({} lines)",
                report.files_scanned.to_string().bold(),
                report.lines_scanned
            ),
            &format!(
                "Total Issues   : {} ({} effort)",
                report.issues.len().to_string().bold(),
                format_compact_minutes(report.total_remediation_minutes)
            ),
            PANEL_W
        )
    );

    if let Some(est) = carbon {
        println!(
            "{}",
            render_panel_row("Annual preset scenario. Savings are hypothetical.", PANEL_W)
        );
        println!(
            "{}",
            render_panel_cols(
                &format!(
                    "Total Energy   : {:.1} kWh/yr ({:.1}W avg)",
                    est.baseline_total_kwh_year, est.active_facility_watts
                ),
                &format!(
                    "CO2 Emissions  : {:.2} kgCO2eq/yr",
                    est.baseline_total_co2_kg_year
                ),
                PANEL_W
            )
        );
        if let Some([low, high]) = est.cpu_load_range_kwh_year {
            println!(
                "{}",
                render_panel_row(
                    &format!("CPU 0–100%, other inputs fixed | {low:.1}–{high:.1} kWh/yr"),
                    PANEL_W
                )
            );
        }
        let waste_pct = if est.baseline_total_kwh_year > 0.0 {
            (est.kwh_saved_year / est.baseline_total_kwh_year) * 100.0
        } else {
            0.0
        };
        let waste_val = if est.kwh_saved_year > 0.0 {
            format!("{:.1} kWh/yr (-{:.1}%)", est.kwh_saved_year, waste_pct)
                .yellow()
                .bold()
                .to_string()
        } else {
            "0.0 kWh/yr (0.0% modeled)".bright_green().to_string()
        };
        println!(
            "{}",
            render_panel_cols(
                &format!("Scenario saving: {waste_val}"),
                &format!(
                    "Scenario CO2   : {:.2} kgCO2eq/yr saved",
                    est.co2_saved_kg_year
                ),
                PANEL_W
            )
        );
        println!(
            "{}",
            render_panel_cols(
                &format!(
                    "ISO 21031 SCI  : {:.3} gCO2eq / 1k req",
                    est.baseline_sci_g_per_1k_req
                ),
                &format!(
                    "Profile        : {} ({:.0}g/kWh, PUE {:.2})",
                    est.profile.profile_name, est.profile.carbon_intensity_g_kwh, est.profile.pue
                ),
                PANEL_W
            )
        );
        println!(
            "{}",
            render_panel_row(
                &format!(
                    "Idle Floor : {:.1}W burned @ 0% CPU ({:.1}% peak) | Op {:.2}kg + Embodied {:.2}kg/yr",
                    est.idle_facility_watts,
                    est.idle_overhead_pct_of_peak,
                    est.baseline_operational_co2_kg_year,
                    est.baseline_embodied_co2_kg_year
                ),
                PANEL_W
            )
        );
    }

    println!(
        "{}",
        render_panel_sep(
            Some("Eco-Score Methodology (ISO/IEC 25010 SQALE + Weighted Density)"),
            PANEL_W
        )
    );
    println!(
        "{}",
        render_panel_row(
            &format!(
                "Formula : EcoScore = {:.2} * S_density ({:.1}) + {:.2} * S_debt ({:.1}) = {:.1}/100",
                ECO_SCORE_DENSITY_WEIGHT,
                breakdown.density_subscore,
                ECO_SCORE_DEBT_WEIGHT,
                breakdown.debt_subscore,
                breakdown.score
            ),
            PANEL_W
        )
    );
    println!(
        "{}",
        render_panel_row(
            &format!(
                "Density : {:.1} pts / {:.2} units = {:.2} density  |  S_density = 100 * e^(-{:.3}*D)",
                breakdown.penalty_points,
                breakdown.surface_units,
                breakdown.penalty_density,
                ECO_DENSITY_DECAY_K
            ),
            PANEL_W
        )
    );
    println!(
        "{}",
        render_panel_row(
            &format!(
                "SQALE   : {}m effort / {:.0}m dev = {:.2}% EDR [Rating {}]  |  S_debt = 100 * e^(-4*EDR)",
                report.total_remediation_minutes,
                breakdown.dev_baseline_minutes,
                breakdown.debt_ratio_pct,
                breakdown.sqale_rating
            ),
            PANEL_W
        )
    );
    println!(
        "{}",
        render_panel_row(
            "Weights : CRIT=10 · HIGH=5 · MED=2 · LOW=0.5  |  Surface = 0.6*Files + 0.4*(LoC/100)",
            PANEL_W
        )
    );

    if breakdown.pillars.len() == 4 {
        let p_fmt = |p: &crate::model::EcoPillarScore| -> String {
            let bar = render_progress_bar(p.score, 8, use_color, true);
            format!(
                "{:<14} {} {:>5.1} ({} iss)",
                p.name, bar, p.score, p.issues_count
            )
        };
        println!(
            "{}",
            render_panel_cols(
                &p_fmt(&breakdown.pillars[0]),
                &p_fmt(&breakdown.pillars[1]),
                PANEL_W
            )
        );
        println!(
            "{}",
            render_panel_cols(
                &p_fmt(&breakdown.pillars[2]),
                &p_fmt(&breakdown.pillars[3]),
                PANEL_W
            )
        );
    }

    println!("{}", render_panel_bottom(PANEL_W));
    println!();
}

fn print_severity_and_breakdown_panel(report: &ScanReport) {
    let mut by_sev: BTreeMap<Severity, (usize, u32)> = BTreeMap::new();
    let mut by_source: BTreeMap<RuleSource, usize> = BTreeMap::new();
    let mut by_status: BTreeMap<RuleStatus, usize> = BTreeMap::new();
    let mut by_lang: HashMap<Language, usize> = HashMap::new();
    let mut by_rule: HashMap<String, (usize, String)> = HashMap::new();
    let mut by_file: HashMap<String, usize> = HashMap::new();

    for issue in &report.issues {
        let sev_entry = by_sev.entry(issue.severity).or_insert((0, 0));
        sev_entry.0 += 1;
        sev_entry.1 = sev_entry.1.saturating_add(issue.remediation_minutes);
        *by_source.entry(issue.source).or_insert(0) += 1;
        *by_status.entry(issue.status).or_insert(0) += 1;
        *by_lang.entry(issue.language).or_insert(0) += 1;
        let entry = by_rule
            .entry(issue.rule_id.clone())
            .or_insert_with(|| (0, issue.title.clone()));
        entry.0 += 1;
        let rel = display_relative_file(&report.root, &issue.file);
        *by_file.entry(rel).or_insert(0) += 1;
    }

    let total = report.issues.len();
    let use_color = SHOULD_COLORIZE.should_colorize();
    let badge = format!("{total} total finding(s)");
    println!(
        "{}",
        render_panel_top("Severity Distribution & Breakdown", &badge, PANEL_W)
    );

    let ordered_sevs = [
        (Severity::Critical, "CRITICAL     "),
        (Severity::Major, "HIGH (Major) "),
        (Severity::Minor, "MEDIUM(Minor)"),
        (Severity::Info, "LOW (Info)   "),
    ];
    for (sev, label) in ordered_sevs {
        let (cnt, mins) = by_sev.get(&sev).copied().unwrap_or((0, 0));
        let pct = if total > 0 {
            (cnt as f64 / total as f64) * 100.0
        } else {
            0.0
        };
        let pts = (cnt as f64) * sev.penalty_weight();
        let bar = render_severity_bar(sev, pct, 20, use_color);
        let styled_label = if use_color {
            match sev {
                Severity::Critical => label.bright_red().bold().to_string(),
                Severity::Major => label.yellow().bold().to_string(),
                Severity::Minor => label.cyan().bold().to_string(),
                Severity::Info => label.blue().bold().to_string(),
            }
        } else {
            label.to_string()
        };
        println!(
            "{}",
            render_panel_row(
                &format!(
                    "{} {} {:>4} ({:>5.1}%) │ {:>6.1} penalty pts │ {:>4} min",
                    styled_label, bar, cnt, pct, pts, mins
                ),
                PANEL_W
            )
        );
    }

    if !report.issues.is_empty() {
        println!("{}", render_panel_sep(None, PANEL_W));
        let src_parts: Vec<String> = by_source
            .iter()
            .map(|(s, c)| format!("{}: {}", s.short_label(), c))
            .collect();
        print_wrapped_labeled_panel_row("Frameworks", &src_parts.join(" · "), PANEL_W);
        print_wrapped_labeled_panel_row(
            "Maturity",
            &format!(
                "Approved={} · In-Progress={} · Open-PR={}",
                by_status.get(&RuleStatus::Approved).copied().unwrap_or(0),
                by_status.get(&RuleStatus::InProgress).copied().unwrap_or(0),
                by_status.get(&RuleStatus::OpenPr).copied().unwrap_or(0)
            ),
            PANEL_W,
        );

        let mut langs: Vec<(Language, usize)> = by_lang.into_iter().collect();
        langs.sort_by_key(|a| std::cmp::Reverse(a.1));
        let lang_str: Vec<String> = langs
            .into_iter()
            .map(|(l, c)| format!("{}: {}", l.display_name(), c))
            .collect();
        print_wrapped_labeled_panel_row("Languages", &lang_str.join(" · "), PANEL_W);

        let mut top_rules: Vec<(String, usize, String)> = by_rule
            .into_iter()
            .map(|(id, (cnt, title))| (id, cnt, title))
            .collect();
        top_rules.sort_by(|a, b| b.1.cmp(&a.1).then_with(|| a.0.cmp(&b.0)));
        let top_rule_line: Vec<String> = top_rules
            .into_iter()
            .take(5)
            .map(|(id, cnt, _)| format!("{id} ({cnt}x)"))
            .collect();
        print_wrapped_labeled_panel_row("Top Rules", &top_rule_line.join(" · "), PANEL_W);

        let mut hotspots: Vec<(String, usize)> = by_file.into_iter().collect();
        hotspots.sort_by(|a, b| b.1.cmp(&a.1).then_with(|| a.0.cmp(&b.0)));
        let hot_line: Vec<String> = hotspots
            .into_iter()
            .take(4)
            .map(|(f, cnt)| format!("{f} ({cnt})"))
            .collect();
        print_wrapped_labeled_panel_row("Hotspots", &hot_line.join(" · "), PANEL_W);
    }

    println!("{}", render_panel_bottom(PANEL_W));
    println!();
}

fn print_previous_scan_comparison_panel(
    report: &ScanReport,
    carbon: Option<&CarbonEstimateReport>,
    outcome: Option<&RecordedScanOutcome>,
) {
    let Some(out) = outcome else {
        println!(
            "{}",
            render_panel_top("Previous Scan Comparison", "HISTORY SKIPPED", PANEL_W)
        );
        println!(
            "{}",
            render_panel_row(
                "No SQLite comparison available (--no-history or replayed snapshot).",
                PANEL_W
            )
        );
        println!(
            "{}",
            render_panel_row(
                "Run `ecoscan scan` with history enabled to track score, issue & energy deltas.",
                PANEL_W
            )
        );
        println!("{}", render_panel_bottom(PANEL_W));
        println!();
        return;
    };

    let Some(ref d) = out.delta else {
        println!(
            "{}",
            render_panel_top("Previous Scan Comparison", "BASELINE RECORDED", PANEL_W)
        );
        println!(
            "{}",
            render_panel_row(
                &format!(
                    "Scan #{} saved to SQLite ({})",
                    out.scan_id,
                    truncate_line(&out.db_path.display().to_string(), 48)
                ),
                PANEL_W
            )
        );
        println!(
            "{}",
            render_panel_row(
                &format!(
                    "Baseline : Date {} | Score {:.1}/100 ({}) | Issues {}",
                    out.current_started_at,
                    report.eco_score,
                    report.eco_grade,
                    report.issues.len()
                ),
                PANEL_W
            )
        );
        if let Some(c) = carbon {
            println!(
                "{}",
                render_panel_row(
                    &format!(
                        "Energy   : {:.1} kWh/yr consumed | {:.2} kgCO2eq/yr | {:.1} kWh/yr waste",
                        c.baseline_total_kwh_year, c.baseline_total_co2_kg_year, c.kwh_saved_year
                    ),
                    PANEL_W
                )
            );
        }
        println!(
            "{}",
            render_panel_row(
                "Next scan on this repository will display score, issue, and energy consumption deltas.",
                PANEL_W
            )
        );
        println!("{}", render_panel_bottom(PANEL_W));
        println!();
        return;
    };

    let badge = format!("vs Scan #{}", d.previous_scan_id);
    println!(
        "{}",
        render_panel_top("Comparison vs Previous Scan", &badge, PANEL_W)
    );
    let prev_commit = d.previous_git_commit.as_deref().unwrap_or("-");
    println!(
        "{}",
        render_panel_row(
            &format!(
                "Previous : Scan #{} on {}  (commit {})",
                d.previous_scan_id, d.previous_started_at, prev_commit
            ),
            PANEL_W
        )
    );
    println!(
        "{}",
        render_panel_row(
            &format!(
                "Current  : Scan #{} saved to SQLite ({})  |  Date {}",
                out.scan_id,
                truncate_line(&out.db_path.display().to_string(), 30),
                out.current_started_at
            ),
            PANEL_W
        )
    );
    println!("{}", render_panel_sep(None, PANEL_W));

    let score_arrow = if d.score_delta > 0.05 {
        format!("▲ +{:.1} pts (Improved)", d.score_delta)
            .bright_green()
            .bold()
            .to_string()
    } else if d.score_delta < -0.05 {
        format!("▼ {:.1} pts (Regressed)", d.score_delta)
            .bright_red()
            .bold()
            .to_string()
    } else {
        "─▶ 0.0 pts (Unchanged)".dimmed().to_string()
    };
    println!(
        "{}",
        render_panel_row(
            &format!(
                "Eco-Score   : {:>5.1} ({})  ──▶  {:>5.1} ({})   {}",
                d.previous_eco_score,
                d.previous_eco_grade,
                report.eco_score,
                report.eco_grade,
                score_arrow
            ),
            PANEL_W
        )
    );

    let issue_sign = if d.issues_delta > 0 { "+" } else { "" };
    println!(
        "{}",
        render_panel_row(
            &format!(
                "Issues      : {:>5}       ──▶  {:>5}       ({}{} net | +{} new · -{} fixed · {} kept)",
                d.previous_total_issues,
                report.issues.len(),
                issue_sign,
                d.issues_delta,
                d.new_findings,
                d.resolved_findings,
                d.persistent_findings
            ),
            PANEL_W
        )
    );

    if let (Some(curr), Some(prev_kwh)) = (carbon, d.previous_est_kwh_year) {
        let dk = d.kwh_delta.unwrap_or(0.0);
        let kwh_sign = if dk > 0.0 { "+" } else { "" };
        println!(
            "{}",
            render_panel_row(
                &format!(
                    "Energy Used : {:>7.1}   ──▶  {:>7.1} kWh/yr   ({}{:.1} kWh/yr vs previous)",
                    prev_kwh, curr.baseline_total_kwh_year, kwh_sign, dk
                ),
                PANEL_W
            )
        );
    }
    if let (Some(curr), Some(prev_waste)) = (carbon, d.previous_est_savings_kwh_year) {
        let dw = d.savings_kwh_delta.unwrap_or(0.0);
        let w_label = if dw < -0.05 {
            format!("▼ {:.1} kWh/yr less hypothetical waste", dw.abs())
                .bright_green()
                .bold()
                .to_string()
        } else if dw > 0.05 {
            format!("▲ +{:.1} kWh/yr added waste", dw)
                .bright_red()
                .bold()
                .to_string()
        } else {
            "─▶ 0.0 kWh/yr waste change".dimmed().to_string()
        };
        println!(
            "{}",
            render_panel_row(
                &format!(
                    "Energy Waste: {:>7.1}   ──▶  {:>7.1} kWh/yr   {}",
                    prev_waste, curr.kwh_saved_year, w_label
                ),
                PANEL_W
            )
        );
    }
    if let (Some(curr), Some(prev_co2)) = (carbon, d.previous_est_co2_kg_year) {
        let dc = d.co2_delta.unwrap_or(0.0);
        let co2_sign = if dc > 0.0 { "+" } else { "" };
        println!(
            "{}",
            render_panel_row(
                &format!(
                    "CO2 Impact  : {:>7.2}   ──▶  {:>7.2} kgCO2/yr ({}{:.2} kgCO2eq/yr)",
                    prev_co2, curr.baseline_total_co2_kg_year, co2_sign, dc
                ),
                PANEL_W
            )
        );
    }

    println!("{}", render_panel_bottom(PANEL_W));
    println!();
}

fn print_developer_guidance_panel(
    report: &ScanReport,
    carbon: Option<&CarbonEstimateReport>,
    gate: &QualityGateResult,
) {
    let critical_cnt = report
        .issues
        .iter()
        .filter(|i| i.severity == Severity::Critical)
        .count();
    let high_cnt = report
        .issues
        .iter()
        .filter(|i| i.severity == Severity::Major)
        .count();
    let fixable_cnt = count_fixable_issues(&report.issues);

    let top_rule = {
        let mut counts: HashMap<&str, usize> = HashMap::new();
        for i in &report.issues {
            *counts.entry(i.rule_id.as_str()).or_insert(0) += 1;
        }
        counts
            .into_iter()
            .max_by(|a, b| a.1.cmp(&b.1).then_with(|| b.0.cmp(a.0)))
            .map(|(id, _)| id.to_string())
    };

    let (status_badge, headline, tip_1, tip_2, tip_3) = if gate.configured && !gate.passed {
        (
            "ACTION REQUIRED",
            "Quality Gate FAILED — resolve blocking sustainability findings before merge."
                .bright_red()
                .bold()
                .to_string(),
            format!(
                "Blockers : {critical_cnt} Critical and {high_cnt} High issues detected (total {} min effort).",
                report.total_remediation_minutes
            ),
            if fixable_cnt > 0 {
                format!("Quick Fix: Run `ecoscan fix --dry-run` to preview {fixable_cnt} safe auto-fix(es).")
            } else if let Some(ref r) = top_rule {
                format!("Inspect  : Run `ecoscan explain {r}` for root cause & refactoring pattern.")
            } else {
                "Inspect  : Run `ecoscan scan -f detailed` for source-line context.".to_string()
            },
            "Report   : Generate PR evidence via `ecoscan scan -f markdown` or `--html report.html`."
                .to_string(),
        )
    } else if report.issues.is_empty() && report.eco_score >= 99.9 {
        (
            "EXCELLENT",
            "Spotless Sustainability Baseline — 100.0/100 Eco-Score with zero static waste!"
                .bright_green()
                .bold()
                .to_string(),
            "CI Lock  : Protect this score with `ecoscan scan --min-score 100 --max-critical 0 --fail-on-regression`."
                .to_string(),
            "Telemetry: Run `ecoscan measure` to account for timed Kepler or CodeCarbon readings."
                .to_string(),
            "Cloud/HW : Compare ARM64 Graviton & clean grid savings via `ecoscan estimate --profile aws-us-east-1 --instance m6i.xlarge`."
                .to_string(),
        )
    } else if report.eco_score >= 85.0 && critical_cnt == 0 {
        let save_hint = carbon
            .map(|c| {
                format!(
                    "Hypothetical savings for {} issue(s) | {:.1} kWh/yr ({:.2} kgCO2eq/yr).",
                    report.issues.len(),
                    c.kwh_saved_year,
                    c.co2_saved_kg_year
                )
            })
            .unwrap_or_else(|| {
                format!(
                    "Only {} issue(s) (~{}) remain before a spotless 100.0.",
                    report.issues.len(),
                    format_minutes(report.total_remediation_minutes)
                )
            });
        (
            "STRONG HEALTH",
            "Good Sustainability Posture — codebase is green with minor optimization wins."
                .bright_green()
                .bold()
                .to_string(),
            format!("Potential: {save_hint}"),
            if fixable_cnt > 0 {
                format!("Auto-Fix : {fixable_cnt} finding(s) can be fixed automatically with `ecoscan fix --dry-run`.")
            } else if let Some(ref r) = top_rule {
                format!("Next Rule: Run `ecoscan explain {r}` to tackle the most frequent rule.")
            } else {
                "Next Step: Check dependency bloat with `ecoscan audit`.".to_string()
            },
            "Workflow : Enforce SLOs on future PRs via `ecoscan scan --changed --fail-on-regression`."
                .to_string(),
        )
    } else if report.eco_score >= 60.0 && critical_cnt == 0 {
        let save_hint = carbon
            .map(|c| {
                format!(
                    "Hypothetical savings | {:.1} kWh/yr & {:.2} kgCO2eq/yr (-{:.1}%).",
                    c.kwh_saved_year, c.co2_saved_kg_year, c.optimization_potential_pct
                )
            })
            .unwrap_or_else(|| {
                format!(
                    "Target HIGH issues first; total cleanup effort is {}.",
                    format_minutes(report.total_remediation_minutes)
                )
            });
        (
            "OPTIMIZE",
            "Moderate Energy & Carbon Waste — refactor hotspot loops, queries, and payloads."
                .yellow()
                .bold()
                .to_string(),
            format!("Impact   : {save_hint}"),
            if fixable_cnt > 0 {
                format!("Quick Win: Apply {fixable_cnt} deterministic fixes immediately with `ecoscan fix`.")
            } else if let Some(ref r) = top_rule {
                format!("Top Focus: Start with `{r}` (`ecoscan explain {r}` for fix guide).")
            } else {
                "Top Focus: Inspect `--format detailed` for exact source lines.".to_string()
            },
            "Modeling : Compare cloud regions & instance sizing via `ecoscan scan --carbon --profile aws-eu-north-1`."
                .to_string(),
        )
    } else {
        let save_hint = carbon
            .map(|c| {
                format!(
                    "Hypothetical savings | {:.1} kWh/yr and {:.2} kgCO2eq/yr.",
                    c.kwh_saved_year, c.co2_saved_kg_year
                )
            })
            .unwrap_or_else(|| {
                format!(
                    "Total remediation effort estimated at {}.",
                    format_minutes(report.total_remediation_minutes)
                )
            });
        (
            "HIGH WASTE",
            "Elevated Sustainability Risk — prioritize Critical/High findings right away."
                .bright_red()
                .bold()
                .to_string(),
            format!(
                "Urgent   : {critical_cnt} Critical + {high_cnt} High issues. {save_hint}"
            ),
            if fixable_cnt > 0 {
                format!("Auto-Fix : Preview {fixable_cnt} instant fixes with `ecoscan fix --dry-run` before manual refactoring.")
            } else if let Some(ref r) = top_rule {
                format!("Priority : Run `ecoscan explain {r}` and inspect top hotspot files above.")
            } else {
                "Priority : Run `ecoscan scan -f detailed` for source snippets.".to_string()
            },
            "Dashboard: Export an interactive report with `ecoscan scan --html report.html` and track progress via `ecoscan stats`."
                .to_string(),
        )
    };

    println!(
        "{}",
        render_panel_top("Developer Guidance & Next Steps", status_badge, PANEL_W)
    );
    println!("{}", render_panel_row(&headline, PANEL_W));
    for line in [tip_1, tip_2, tip_3] {
        for wrapped in wrap_text(&line, PANEL_W) {
            println!("{}", render_panel_row(&wrapped, PANEL_W));
        }
    }
    println!("{}", render_panel_bottom(PANEL_W));
    println!();
}

#[allow(dead_code)]
fn print_summary(report: &ScanReport) {
    print_severity_and_breakdown_panel(report);
}

pub fn print_rules_table(rules: &[&RuleMetadata]) {
    println!(
        "{:<13} {:<10} {:<13} {:<9} {:<7} {:<24} {}",
        "RULE ID".bold(),
        "SOURCE".bold(),
        "STATUS".bold(),
        "SEVERITY".bold(),
        "COST".bold(),
        "LANGUAGES".bold(),
        "TITLE".bold()
    );
    println!("{}", "-".repeat(120).dimmed());

    for r in rules {
        let status = match (r.status, r.pr_number) {
            (RuleStatus::Approved, _) => "APPROVED".green(),
            (RuleStatus::InProgress, _) => "IN-PROGRESS".yellow(),
            (RuleStatus::OpenPr, Some(pr)) => format!("OPEN-PR #{pr}").magenta(),
            (RuleStatus::OpenPr, None) => "OPEN-PR".magenta(),
            (RuleStatus::Deprecated, _) => "DEPRECATED".dimmed(),
        };
        let langs: Vec<&str> = r.languages.iter().map(|l| l.slug()).collect();
        let langs_str = truncate_line(&langs.join(","), 22);
        println!(
            "{:<13} {:<10} {:<13} {:<9} {:<7} {:<24} {}",
            r.id.bold(),
            r.source.short_label().bright_blue(),
            status,
            format_severity(r.severity),
            r.remediation_cost,
            langs_str.cyan(),
            r.title
        );
    }
    println!("\nTotal rules listed: {}", rules.len().to_string().bold());
}

pub fn print_explain(rule_id: &str) -> bool {
    let matches = registry::find_rules_by_id(rule_id);
    if matches.is_empty() {
        return false;
    }
    for (idx, r) in matches.iter().enumerate() {
        if idx > 0 {
            println!("{}", "-".repeat(72).dimmed());
        }
        println!(
            "{} [{}] {} {}",
            r.id.bright_white().bold(),
            r.source.label().bright_blue(),
            format_status_badge(r.status, r.pr_number),
            r.title.bold()
        );
        println!("  Reference ID  : {}", r.creedengo_id);
        println!("  Issue Type    : {}", r.category.label());
        println!("  Severity      : {}", format_severity(r.severity));
        println!("  Remediation   : {}", r.remediation_cost);
        let langs: Vec<&str> = r.languages.iter().map(|l| l.display_name()).collect();
        println!("  Languages     : {}", langs.join(", ").cyan());
        println!("  Tags          : {}", r.tags.join(", ").dimmed());
        println!("  Impact        : {}", r.impact.green());
        println!("  Suggested Fix : {}", r.recommendation.cyan());
        println!("  Specification : {}", r.source_ref.underline());
    }
    true
}

pub fn print_languages() {
    println!(
        "{:<18} {:<28} {:<10} {:<12} {:<10} {:<8}",
        "LANGUAGE".bold(),
        "EXTENSIONS".bold(),
        "APPROVED".bold(),
        "IN-PROGRESS".bold(),
        "OPEN-PR".bold(),
        "TOTAL".bold()
    );
    println!("{}", "-".repeat(92).dimmed());
    for &lang in Language::ALL {
        let rules: Vec<&RuleMetadata> = registry::all_rules()
            .iter()
            .filter(|r| r.languages.contains(&lang))
            .collect();
        let approved = rules
            .iter()
            .filter(|r| r.status == RuleStatus::Approved)
            .count();
        let in_prog = rules
            .iter()
            .filter(|r| r.status == RuleStatus::InProgress)
            .count();
        let open_pr = rules
            .iter()
            .filter(|r| r.status == RuleStatus::OpenPr)
            .count();
        println!(
            "{:<18} {:<28} {:<10} {:<12} {:<10} {:<8}",
            lang.display_name().cyan().bold(),
            lang.extensions().join(", "),
            approved.to_string().green(),
            in_prog.to_string().yellow(),
            open_pr.to_string().magenta(),
            rules.len().to_string().bold()
        );
    }
}

fn table_border(widths: &[usize], left: char, mid: char, right: char, fill: char) -> String {
    let mut s = String::new();
    s.push(left);
    for (idx, &w) in widths.iter().enumerate() {
        for _ in 0..(w + 2) {
            s.push(fill);
        }
        if idx + 1 < widths.len() {
            s.push(mid);
        }
    }
    s.push(right);
    s
}

fn format_table_row(
    cells: &[String],
    is_header: bool,
    sev: Option<Severity>,
    use_color: bool,
) -> String {
    if !use_color {
        return format!("│ {} │", cells.join(" │ "));
    }
    if is_header {
        let colored_cells: Vec<String> = cells
            .iter()
            .map(|c| c.bright_green().bold().to_string())
            .collect();
        return format!("│ {} │", colored_cells.join(" │ "));
    }
    let sev_cell = match sev {
        Some(Severity::Critical) => cells[0].bright_red().bold().to_string(),
        Some(Severity::Major) => cells[0].yellow().bold().to_string(),
        Some(Severity::Minor) => cells[0].cyan().bold().to_string(),
        _ => cells[0].blue().bold().to_string(),
    };
    let id_cell = cells[1].bright_white().bold().to_string();
    let type_cell = match sev {
        Some(Severity::Critical) => cells[3].red().to_string(),
        Some(Severity::Major) => cells[3].yellow().to_string(),
        Some(Severity::Minor) => cells[3].cyan().to_string(),
        _ => cells[3].blue().to_string(),
    };
    format!(
        "│ {} │ {} │ {} │ {} │ {} │ {} │ {} │ {} │ {} │",
        sev_cell,
        id_cell,
        cells[2].bold(),
        type_cell,
        cells[4],
        cells[5].green(),
        cells[6].dimmed(),
        cells[7],
        cells[8]
    )
}

fn visible_char_len(s: &str) -> usize {
    let mut len = 0usize;
    let mut chars = s.chars();
    while let Some(c) = chars.next() {
        if c == '\x1b' && chars.as_str().starts_with('[') {
            chars.next();
            for nc in chars.by_ref() {
                if nc.is_ascii_alphabetic() {
                    break;
                }
            }
        } else {
            len += 1;
        }
    }
    len
}

fn strip_ansi_truncate(s: &str, max_chars: usize) -> String {
    let mut plain = String::new();
    let mut chars = s.chars();
    while let Some(c) = chars.next() {
        if c == '\x1b' && chars.as_str().starts_with('[') {
            chars.next();
            for nc in chars.by_ref() {
                if nc.is_ascii_alphabetic() {
                    break;
                }
            }
        } else {
            plain.push(c);
        }
    }
    truncate_line(&plain, max_chars)
}

fn pad_visible_right(s: &str, width: usize) -> String {
    let vis = visible_char_len(s);
    if vis > width {
        let clipped = strip_ansi_truncate(s, width);
        let c_len = clipped.chars().count();
        return format!("{clipped}{}", " ".repeat(width.saturating_sub(c_len)));
    }
    format!("{s}{}", " ".repeat(width - vis))
}

fn render_panel_top(title: &str, badge: &str, width: usize) -> String {
    let t_len = title.chars().count();
    let b_len = badge.chars().count();
    if b_len > 0 {
        let dashes = width.saturating_sub(4 + t_len + b_len);
        format!(
            "╭─ {} {} {} ─╮",
            title.bright_green().bold(),
            "─".repeat(dashes).dimmed(),
            badge.cyan().bold()
        )
    } else {
        let dashes = width.saturating_sub(1 + t_len);
        format!(
            "╭─ {} {}╮",
            title.bright_green().bold(),
            "─".repeat(dashes).dimmed()
        )
    }
}

fn render_panel_sep(label: Option<&str>, width: usize) -> String {
    match label {
        Some(lbl) => {
            let l_len = lbl.chars().count();
            let dashes = (width + 2).saturating_sub(3 + l_len);
            format!(
                "├─ {} {}┤",
                lbl.bright_white().bold(),
                "─".repeat(dashes).dimmed()
            )
        }
        None => format!("├{}┤", "─".repeat(width + 2).dimmed()),
    }
}

fn render_panel_row(content: &str, width: usize) -> String {
    format!("│ {} │", pad_visible_right(content, width))
}

fn print_wrapped_labeled_panel_row(label: &str, value: &str, width: usize) {
    let prefix = format!("{label:<11}: ");
    let prefix_w = prefix.chars().count();
    let wrapped = wrap_text(value, width.saturating_sub(prefix_w));
    for (idx, line) in wrapped.iter().enumerate() {
        let row = if idx == 0 {
            format!("{prefix}{line}")
        } else {
            format!("{}{line}", " ".repeat(prefix_w))
        };
        println!("{}", render_panel_row(&row, width));
    }
}

fn render_panel_cols(left: &str, right: &str, width: usize) -> String {
    let half = width / 2;
    let right_w = width.saturating_sub(half + 2);
    let combined = format!(
        "{}  {}",
        pad_visible_right(left, half),
        pad_visible_right(right, right_w)
    );
    render_panel_row(&combined, width)
}

fn render_panel_bottom(width: usize) -> String {
    format!("╰{}╯", "─".repeat(width + 2).dimmed())
}

fn render_progress_bar(pct: f64, width: usize, use_color: bool, good_high: bool) -> String {
    let clamped = pct.clamp(0.0, 100.0);
    let filled = ((clamped / 100.0) * (width as f64)).round() as usize;
    let empty = width.saturating_sub(filled);
    let fill_str = "█".repeat(filled);
    let empty_str = "░".repeat(empty);
    if !use_color {
        return format!("[{fill_str}{empty_str}]");
    }
    let colored_fill = if good_high {
        if clamped >= 85.0 {
            fill_str.bright_green().to_string()
        } else if clamped >= 70.0 {
            fill_str.yellow().to_string()
        } else {
            fill_str.bright_red().to_string()
        }
    } else if clamped >= 40.0 {
        fill_str.bright_red().to_string()
    } else if clamped >= 15.0 {
        fill_str.yellow().to_string()
    } else {
        fill_str.cyan().to_string()
    };
    format!("[{colored_fill}{}]", empty_str.dimmed())
}

fn render_severity_bar(sev: Severity, pct: f64, width: usize, use_color: bool) -> String {
    let clamped = pct.clamp(0.0, 100.0);
    let filled = ((clamped / 100.0) * (width as f64)).round() as usize;
    let empty = width.saturating_sub(filled);
    let fill_str = "█".repeat(filled);
    let empty_str = "░".repeat(empty);
    if !use_color {
        return format!("[{fill_str}{empty_str}]");
    }
    let colored_fill = match sev {
        Severity::Critical => fill_str.bright_red().to_string(),
        Severity::Major => fill_str.yellow().to_string(),
        Severity::Minor => fill_str.cyan().to_string(),
        Severity::Info => fill_str.blue().to_string(),
    };
    format!("[{colored_fill}{}]", empty_str.dimmed())
}

fn format_grade_badge(grade: &str, use_color: bool) -> String {
    if !use_color {
        return grade.to_string();
    }
    match grade {
        "A+" | "A" => grade.bright_green().bold().to_string(),
        "B" => grade.green().bold().to_string(),
        "C" => grade.yellow().bold().to_string(),
        _ => grade.bright_red().bold().to_string(),
    }
}

fn pad_right(s: &str, width: usize) -> String {
    let char_len = s.chars().count();
    if char_len >= width {
        s.chars().take(width).collect()
    } else {
        format!("{s}{}", " ".repeat(width - char_len))
    }
}

fn pad_left(s: &str, width: usize) -> String {
    let char_len = s.chars().count();
    if char_len >= width {
        s.chars().take(width).collect()
    } else {
        format!("{}{s}", " ".repeat(width - char_len))
    }
}

fn wrap_text(s: &str, width: usize) -> Vec<String> {
    if width == 0 {
        return vec![String::new()];
    }
    let clean = s.split_whitespace().collect::<Vec<_>>().join(" ");
    if clean.is_empty() {
        return vec![String::new()];
    }
    let mut lines = Vec::new();
    let mut current = String::new();

    for word in clean.split(' ') {
        let w_len = word.chars().count();
        let c_len = current.chars().count();
        if c_len == 0 {
            if w_len <= width {
                current.push_str(word);
            } else {
                let mut chunk = String::new();
                for ch in word.chars() {
                    if chunk.chars().count() == width {
                        lines.push(std::mem::take(&mut chunk));
                    }
                    chunk.push(ch);
                }
                if !chunk.is_empty() {
                    current = chunk;
                }
            }
        } else if c_len + 1 + w_len <= width {
            current.push(' ');
            current.push_str(word);
        } else {
            lines.push(std::mem::take(&mut current));
            if w_len <= width {
                current.push_str(word);
            } else {
                let mut chunk = String::new();
                for ch in word.chars() {
                    if chunk.chars().count() == width {
                        lines.push(std::mem::take(&mut chunk));
                    }
                    chunk.push(ch);
                }
                if !chunk.is_empty() {
                    current = chunk;
                }
            }
        }
    }
    if !current.is_empty() {
        lines.push(current);
    }
    lines
}

fn display_relative_file(root: &Path, file: &Path) -> String {
    if let Ok(rel) = file.strip_prefix(root) {
        let s = rel.display().to_string();
        if !s.is_empty() {
            return s;
        }
    }
    file.display().to_string()
}

fn format_severity(sev: Severity) -> ColoredString {
    match sev {
        Severity::Critical => "CRITICAL".bright_red().bold(),
        Severity::Major => "MAJOR".yellow().bold(),
        Severity::Minor => "MINOR".cyan().bold(),
        Severity::Info => "INFO".blue().bold(),
    }
}

fn format_status_badge(status: RuleStatus, pr: Option<u32>) -> ColoredString {
    match (status, pr) {
        (RuleStatus::Approved, _) => "[APPROVED]".green().bold(),
        (RuleStatus::InProgress, _) => "[IN-PROGRESS]".yellow().bold(),
        (RuleStatus::OpenPr, Some(n)) => format!("[OPEN-PR #{n}]").magenta().bold(),
        (RuleStatus::OpenPr, None) => "[OPEN-PR]".magenta().bold(),
        (RuleStatus::Deprecated, _) => "[DEPRECATED]".dimmed(),
    }
}

fn format_status_plain(status: RuleStatus, pr: Option<u32>) -> String {
    match (status, pr) {
        (RuleStatus::Approved, _) => "APPROVED".to_string(),
        (RuleStatus::InProgress, _) => "IN-PROGRESS".to_string(),
        (RuleStatus::OpenPr, Some(n)) => format!("OPEN-PR #{n}"),
        (RuleStatus::OpenPr, None) => "OPEN-PR".to_string(),
        (RuleStatus::Deprecated, _) => "DEPRECATED".to_string(),
    }
}

fn format_minutes(mins: u32) -> String {
    if mins >= 60 {
        format!("{}h {}m ({} min)", mins / 60, mins % 60, mins)
    } else {
        format!("{mins} min")
    }
}

fn format_compact_minutes(mins: u32) -> String {
    if mins >= 60 {
        format!("{}h {}m", mins / 60, mins % 60)
    } else {
        format!("{mins}m")
    }
}

fn truncate_line(s: &str, max_chars: usize) -> String {
    let trimmed = s.trim_end();
    if trimmed.chars().count() <= max_chars {
        return trimmed.to_string();
    }
    let truncated: String = trimmed.chars().take(max_chars.saturating_sub(3)).collect();
    format!("{truncated}...")
}

pub fn print_history_saved_notice(outcome: &RecordedScanOutcome) {
    let delta_text = match &outcome.delta {
        Some(d) => {
            let sign = if d.score_delta >= 0.0 { "+" } else { "" };
            format!(
                " | vs scan #{}: Eco-Score {sign}{:.1}, +{} new, -{} resolved",
                d.previous_scan_id, d.score_delta, d.new_findings, d.resolved_findings
            )
        }
        None => " | baseline scan recorded".to_string(),
    };
    println!(
        "{} Scan #{} saved to SQLite ({}){delta_text}",
        "History:".cyan().bold(),
        outcome.scan_id,
        outcome.db_path.display()
    );
}

pub fn print_history_table(scans: &[ScanSummaryRow], db_path: &Path) {
    println!();
    println!(
        "{} {} {}",
        "Ecoscan History".bright_green().bold(),
        "|".dimmed(),
        db_path.display().to_string().dimmed()
    );
    println!("{}", "=".repeat(104).dimmed());

    if scans.is_empty() {
        println!("No scan history recorded yet. Run `ecoscan scan` to record your first scan.");
        println!();
        return;
    }

    println!(
        "{:<6} {:<20} {:<18} {:<12} {:>6} {:>7} {:>14} {:>6} {:>8}",
        "ID".bold(),
        "TIMESTAMP (UTC)".bold(),
        "PROJECT".bold(),
        "COMMIT".bold(),
        "FILES".bold(),
        "ISSUES".bold(),
        "ECO-SCORE (Δ)".bold(),
        "GRADE".bold(),
        "EFFORT".bold()
    );
    println!("{}", "-".repeat(104).dimmed());

    for row in scans {
        let delta_str = match row.score_delta {
            Some(d) if d.abs() >= 0.05 => {
                let sign = if d > 0.0 { "+" } else { "" };
                format!("{:.1} ({sign}{d:.1})", row.eco_score)
            }
            _ => format!("{:.1}", row.eco_score),
        };
        let commit_str = match (&row.git_commit, row.git_dirty) {
            (Some(sha), true) => format!("{sha}*"),
            (Some(sha), false) => sha.clone(),
            (None, _) => "-".to_string(),
        };
        println!(
            "{:<6} {:<20} {:<18} {:<12} {:>6} {:>7} {:>14} {:>6} {:>8}",
            format!("#{}", row.id).cyan().bold(),
            row.started_at,
            truncate_line(&row.project_name, 18),
            truncate_line(&commit_str, 12).dimmed(),
            row.files_scanned,
            row.total_issues,
            delta_str,
            row.eco_grade.bold(),
            format!("{}m", row.remediation_minutes)
        );
    }
    println!();
}

/// Prints runtime-vs-static telemetry calibration comparison (`--calibrate`).
pub fn print_telemetry_calibration_report(cal: &TelemetryCalibrationReport) {
    println!(
        "{}",
        render_panel_top(
            "Telemetry Energy Calibration",
            &format!("{} sample(s)", cal.sample_count),
            PANEL_W
        )
    );
    if let Some(w) = cal.measured_watts {
        println!(
            "{}",
            render_panel_row(&format!("Reported power {w:.2} W"), PANEL_W)
        );
    }
    if let Some(pred) = cal.predicted_kwh_year {
        println!(
            "{}",
            render_panel_row(
                &format!("Static Model {pred:.1} kWh/yr (selected scan)"),
                PANEL_W
            )
        );
    } else {
        println!(
            "{}",
            render_panel_row(
                "Static Model unavailable. Select a modeled --scan-id",
                PANEL_W
            )
        );
    }
    for wrapped in wrap_text(&format!("Advice        : {}", cal.recommendation), PANEL_W) {
        println!("{}", render_panel_row(&wrapped, PANEL_W));
    }
    println!("{}", render_panel_bottom(PANEL_W));
    println!();
}

pub fn print_stats_dashboard(stats: &HistoryStats, db_path: &Path) {
    println!();
    println!(
        "{} {} {}",
        "Ecoscan Historical Analytics".bright_green().bold(),
        "|".dimmed(),
        db_path.display().to_string().dimmed()
    );
    println!("{}", "=".repeat(78).dimmed());

    if stats.total_scans == 0 {
        println!("No scan history recorded yet. Run `ecoscan scan` to accumulate stats.");
        println!();
        return;
    }

    let earliest = stats.earliest_score.unwrap_or(100.0);
    let latest = stats.latest_score.unwrap_or(100.0);
    let best = stats.best_score.unwrap_or(100.0);
    let worst = stats.worst_score.unwrap_or(100.0);
    let avg = stats.average_score.unwrap_or(100.0);
    let trend_delta = latest - earliest;
    let delta_sign = if trend_delta >= 0.0 { "+" } else { "" };

    println!(
        "  Scans Analyzed      : {} ({} project(s))",
        stats.total_scans, stats.projects_tracked
    );
    println!(
        "  Eco-Score Range     : Latest {:.1} | Earliest {:.1} ({delta_sign}{:.1}) | Avg {:.1} | Best {:.1} / Low {:.1}",
        latest, earliest, trend_delta, avg, best, worst
    );
    println!(
        "  Score Sparkline     : {}",
        render_sparkline(&stats.score_trend).bright_green()
    );
    println!(
        "  Latest Backlog      : {} issues (net {}{} since earliest) | Effort: {}",
        stats.total_issues_latest,
        if stats.issues_delta_since_first > 0 {
            "+"
        } else {
            ""
        },
        stats.issues_delta_since_first,
        format_minutes(stats.total_remediation_minutes_latest)
    );

    if !stats.by_framework.is_empty() {
        println!("\n  Latest Issues by Framework:");
        for item in &stats.by_framework {
            println!(
                "    - {:16} {:>4} issues ({}m)",
                item.name, item.count, item.remediation_minutes
            );
        }
    }

    if !stats.by_category.is_empty() {
        println!("\n  Latest Issues by Issue Type:");
        for item in &stats.by_category {
            println!(
                "    - {:22} {:>4} issues ({}m)",
                item.name, item.count, item.remediation_minutes
            );
        }
    }

    if !stats.top_rules.is_empty() {
        println!("\n  Top Recurring Rules Across History:");
        for rule in stats.top_rules.iter().take(7) {
            println!(
                "    - {:12} {:>4}x across {:>2} scan(s)  [{}] {}",
                rule.rule_id.bold(),
                rule.total_hits,
                rule.scans_affected,
                rule.source_framework.cyan(),
                truncate_line(&rule.rule_name, 48).dimmed()
            );
        }
    }

    if !stats.top_files.is_empty() {
        println!("\n  Top Hotspot Files:");
        for f in stats.top_files.iter().take(7) {
            println!(
                "    - {:32} latest={:>2}, historical={:>3} ({}m, {})",
                truncate_line(&f.file_path, 32),
                f.latest_hits,
                f.total_hits,
                f.remediation_minutes,
                f.language.dimmed()
            );
        }
    }
    println!();
}

pub fn print_diff_report(diff: &ScanDiff) {
    let score_sign = if diff.score_delta >= 0.0 { "+" } else { "" };
    println!();
    println!(
        "{} #{} ({}) -> #{} ({})",
        "Ecoscan Scan Diff:".bright_green().bold(),
        diff.base_scan.id,
        diff.base_scan.started_at,
        diff.head_scan.id,
        diff.head_scan.started_at
    );
    println!("{}", "=".repeat(78).dimmed());
    println!(
        "  Eco-Score : {:.1} ({}) -> {:.1} ({})  [{}{:.1}]",
        diff.base_scan.eco_score,
        diff.base_scan.eco_grade,
        diff.head_scan.eco_score,
        diff.head_scan.eco_grade,
        score_sign,
        diff.score_delta
    );
    println!(
        "  Findings  : {} resolved | {} newly introduced | {} persistent",
        diff.resolved_findings
            .len()
            .to_string()
            .bright_green()
            .bold(),
        diff.new_findings.len().to_string().red().bold(),
        diff.persistent_count
    );

    if !diff.new_findings.is_empty() {
        println!("\n  Newly Introduced Issues:");
        for f in &diff.new_findings {
            println!(
                "    + [{}] {} ({}) at {}:{}:{} — {}",
                f.rule_id.red().bold(),
                f.rule_name,
                f.severity,
                f.file_path,
                f.row_num,
                f.col_num,
                f.suggested_fix.dimmed()
            );
        }
    }

    if !diff.resolved_findings.is_empty() {
        println!("\n  Resolved Issues:");
        for f in &diff.resolved_findings {
            println!(
                "    - [{}] {} at {}:{}:{}",
                f.rule_id.green().bold(),
                f.rule_name,
                f.file_path,
                f.row_num,
                f.col_num
            );
        }
    }
    println!();
}

/// Renders scores (0..=100) into an 8-level Unicode bar sparkline.
pub fn render_sparkline(values: &[f64]) -> String {
    const BARS: [char; 8] = ['▁', '▂', '▃', '▄', '▅', '▆', '▇', '█'];
    if values.is_empty() {
        return String::new();
    }
    let min = values.iter().copied().fold(f64::INFINITY, f64::min);
    let max = values.iter().copied().fold(f64::NEG_INFINITY, f64::max);
    let span = (max - min).max(1e-6);

    values
        .iter()
        .map(|&v| {
            let norm = if (max - min).abs() < 1e-6 {
                0.75
            } else {
                (v - min) / span
            };
            let idx = (norm * 7.0).round().clamp(0.0, 7.0) as usize;
            BARS[idx]
        })
        .collect()
}

pub fn print_carbon_estimate_report(est: &CarbonEstimateReport) {
    println!();
    println!(
        "{} {} {}",
        "Ecoscan Energy, CO2 & SCI Model".bright_green().bold(),
        "|".dimmed(),
        "Annual scenario with hypothetical savings".dimmed()
    );
    println!("{}", "=".repeat(88).dimmed());
    println!(
        "  Profile          : {} ({})",
        est.profile.profile_name.cyan().bold(),
        est.profile.environment_kind
    );
    println!(
        "  Grid Region      : {} ({:.2} gCO2eq/kWh) | Facility PUE: {:.2}",
        est.profile.grid_region, est.profile.carbon_intensity_g_kwh, est.profile.pue
    );
    println!(
        "  Hardware Config  : minWatts={:.1}W | maxWatts={:.1}W | RAM={:.1}GB ({:.2}W) | Share={:.2}%",
        est.profile.min_watts,
        est.profile.max_watts,
        est.profile.ram_gb,
        est.ram_watts,
        est.profile.resource_share * 100.0
    );
    println!(
        "  Active Power Draw: CPU {:.2}W (@ {:.0}% util, {:.2}x clock) | Facility Total {:.2}W",
        est.active_cpu_watts,
        est.profile.cpu_util_pct,
        est.profile.freq_ratio,
        est.active_facility_watts
    );
    println!(
        "  Idle Floor Trap  : {:.2}W idle IT+Cooling ({:.1}% of peak power burned even at 0% CPU!)",
        est.idle_facility_watts, est.idle_overhead_pct_of_peak
    );

    println!("\n  Power Under Idle / Active Load & DVFS Scaling (P_dyn ~ C * V^2 * f):");
    println!(
        "    {:<16} {:>12} {:>14} {:>12} {:>14}",
        "UTILIZATION".bold(),
        "NOMINAL 1.0x".bold(),
        "DVFS ECO 0.75x".bold(),
        "IT TOTAL".bold(),
        "W/ PUE FACIL.".bold()
    );
    println!("    {}", "-".repeat(72).dimmed());
    for pt in &est.utilization_curve {
        println!(
            "    {:<16} {:>10.1} W {:>12.1} W {:>10.1} W {:>12.1} W",
            pt.label,
            pt.cpu_watts_nominal,
            pt.cpu_watts_dvfs_eco,
            pt.total_it_watts_nominal,
            pt.facility_watts_nominal
        );
    }

    if !est.language_mix.is_empty() {
        let languages = est
            .language_mix
            .iter()
            .map(|item| item.language.as_str())
            .collect::<Vec<_>>();
        println!("\n  Languages in findings | {}", languages.join(", "));
        println!("  Use ecoscan workload to compare energy at equal offered load.");
    }

    println!("\n  Annual Footprint & Optimization Savings Projection:");
    println!("  Savings are hypothetical. A preset provides no measured savings interval.");
    println!(
        "    Baseline Energy   : {:.1} kWh/yr (Compute {:.1} kWh + SWDM4 Network {:.1} kWh)",
        est.baseline_total_kwh_year, est.baseline_compute_kwh_year, est.baseline_network_kwh_year
    );
    if let Some([low, high]) = est.cpu_load_range_kwh_year {
        println!("    CPU 0–100%, other inputs fixed | {low:.1}–{high:.1} kWh/yr");
    }
    println!(
        "    Baseline CO2eq    : {:.2} kgCO2eq/yr (Operational {:.2} kg + Embodied {:.2} kg)",
        est.baseline_total_co2_kg_year,
        est.baseline_operational_co2_kg_year,
        est.baseline_embodied_co2_kg_year
    );
    println!(
        "    Baseline SCI      : {:.3} gCO2eq per 1,000 requests (ISO/IEC 21031)",
        est.baseline_sci_g_per_1k_req
    );
    println!(
        "    After Optimizing  : {:.1} kWh/yr | {:.2} kgCO2eq/yr | SCI {:.3} g/1k req",
        est.optimized_total_kwh_year,
        est.optimized_total_co2_kg_year,
        est.optimized_sci_g_per_1k_req
    );
    println!(
        "    Projected Savings : {} kWh/yr | {} kgCO2eq/yr (-{:.1}%)",
        format!("{:.1}", est.kwh_saved_year).bright_green().bold(),
        format!("{:.2}", est.co2_saved_kg_year)
            .bright_green()
            .bold(),
        est.optimization_potential_pct
    );

    if !est.category_savings.is_empty() {
        println!("\n  Hypothetical severity weights by category:");
        for cs in &est.category_savings {
            println!(
                "    - {:<22} {:>2} issues | weight {:.1}% | {}",
                cs.category.bold(),
                cs.issues_count,
                cs.est_waste_reduction_pct,
                cs.notes.dimmed()
            );
        }
    }

    if let Some(ref arm) = est.arm_comparison {
        println!("\n  ARM64 / Graviton Migration Comparison:");
        println!(
            "    • {} ({}) -> {} ({}) : {} kgCO2eq/yr saved ({:.1}%)",
            arm.current_instance.bold(),
            arm.current_arch,
            arm.recommended_instance.bright_green().bold(),
            arm.recommended_arch,
            format!("{:.2}", arm.co2_saved_kg_year)
                .bright_green()
                .bold(),
            arm.reduction_pct
        );
    }

    if !est.region_comparison.is_empty() {
        println!("\n  Carbon-Aware Cloud Region Comparison (Same Workload):");
        for reg in &est.region_comparison {
            println!(
                "    - {:<18} {:>6.1} g/kWh | PUE {:.2} | {:>7.2} kgCO2eq/yr ({:+.1}%)",
                reg.profile_name,
                reg.carbon_intensity_g_kwh,
                reg.pue,
                reg.annual_total_co2_kg,
                reg.delta_pct_vs_current
            );
        }
    }

    println!("\n  Measure Actual Hardware Telemetry With Open-Source Tools:");
    println!("    • Bare-metal/VM RAPL : Scaphandre (Rust) / PowerJoular");
    println!("    • Kubernetes Pods    : CNCF Kepler (eBPF + RAPL + NVIDIA NVML)");
    println!(
        "    • Python/ML GPU Jobs : CodeCarbon | Pipelines: GSF Impact Framework | LCA: BoaviztAPI"
    );
    println!();
}

/// Prints classified repository topology, languages, build systems, frameworks, and org context.
pub fn print_project_profile(profile: &ProjectProfile, org: &OrgMetadata) {
    println!("Project Topology & Stack");
    println!("{}", "-".repeat(60).dimmed());
    println!(
        "  Topology        : {} ({})",
        profile.topology.label().bold(),
        profile.project_type.cyan()
    );
    if !profile.languages.is_empty() {
        println!("  Languages       : {}", profile.languages.join(", "));
    }
    if !profile.build_systems.is_empty() {
        println!("  Build Systems   : {}", profile.build_systems.join(", "));
    }
    if !profile.frameworks.is_empty() {
        println!("  Frameworks      : {}", profile.frameworks.join(", "));
    }
    if !profile.workspace_packages.is_empty() {
        println!(
            "  Workspace Units : {} detected",
            profile.workspace_packages.len()
        );
    }
    let has_org = org.org.is_some()
        || org.team.is_some()
        || org.service.is_some()
        || org.environment.is_some();
    if has_org {
        println!(
            "  Attribution     : org={} | team={} | service={} | env={}",
            org.org.as_deref().unwrap_or("-"),
            org.team.as_deref().unwrap_or("-"),
            org.service.as_deref().unwrap_or("-"),
            org.environment.as_deref().unwrap_or("-"),
        );
    }
    println!();
}

/// Prints enterprise quality gate & sustainability SLO pass/fail breakdown.
pub fn print_quality_gate_result(gate: &QualityGateResult) {
    if !gate.configured {
        return;
    }
    let status = if gate.passed {
        "PASSED".bright_green().bold()
    } else {
        "FAILED".bright_red().bold()
    };
    println!("Quality Gate & Sustainability SLOs: {}", status);
    println!("{}", "-".repeat(60).dimmed());
    for check in &gate.checks {
        let icon = if check.passed {
            "PASS".bright_green().bold()
        } else {
            "FAIL".bright_red().bold()
        };
        println!(
            "  [{}] {:<28} actual={:<10} limit={}",
            icon, check.rule, check.actual, check.threshold
        );
    }
    println!();
}

/// Prints deterministic auto-remediation edits applied or previewed via `ecoscan fix`.
pub fn print_fix_summary(fixes: &[FileFixSummary], dry_run: bool) {
    let total_edits: usize = fixes.iter().map(|f| f.edits.len()).sum();
    let mode_label = if dry_run { "DRY RUN" } else { "APPLIED" };
    println!();
    println!(
        "{} Auto-Remediation ({}) — {} fix(es) across {} file(s)",
        "ecoCode".bright_green().bold(),
        mode_label.cyan().bold(),
        total_edits,
        fixes.len()
    );
    if fixes.is_empty() {
        println!(
            "  {}",
            "No automatically fixable sustainability findings detected.".green()
        );
        println!();
        return;
    }
    for summary in fixes {
        println!(
            "  {} ({} edits{})",
            summary.file.display().to_string().bold(),
            summary.edits.len(),
            if summary.applied { ", saved" } else { "" }
        );
        for edit in &summary.edits {
            println!(
                "    L{:<4} [{}] {}",
                edit.line,
                edit.rule_id.yellow().bold(),
                edit.title
            );
            println!("      {} {}", "-".red(), edit.old_line.trim());
            println!("      {} {}", "+".green(), edit.new_line.trim());
        }
    }
    println!();
}

/// Prints dependency SBOM, duplicate lockfile packages, and SWDM v4 JS bundle footprint.
pub fn print_audit_report(audit: &DependencyAuditReport) {
    println!();
    println!(
        "{} Dependency SBOM & Bundle Carbon Audit",
        "ecoCode".bright_green().bold()
    );
    println!("{}", "-".repeat(72).dimmed());
    println!("  Target              : {}", audit.root);
    println!(
        "  Manifests Scanned   : {}",
        if audit.manifests_inspected.is_empty() {
            "none".to_string()
        } else {
            audit.manifests_inspected.join(", ")
        }
    );
    println!("  Direct Dependencies : {}", audit.total_direct_deps);
    println!("  Lockfile Packages   : {}", audit.total_lockfile_packages);
    println!("  Duplicate Packages  : {}", audit.duplicate_packages.len());
    println!(
        "  Est. JS Bundle Size : {:.1} kB",
        audit.estimated_js_bundle_kb
    );
    if let (Some(g), Some(i)) = (
        audit.estimated_g_co2_per_1k_loads,
        audit.grid_carbon_intensity_g_kwh,
    ) {
        println!("  SWDM v4 scenario    : {g:.2} gCO2eq / 1k loads @ {i:.1} g/kWh");
    }

    if !audit.heavy_dependencies.is_empty() {
        println!("\n  Heavy Dependencies Detected:");
        for h in &audit.heavy_dependencies {
            println!(
                "    • {} ({}) [~{:.0} kB] -> {}",
                h.package.yellow().bold(),
                h.manifest,
                h.estimated_bundle_kb,
                h.greener_alternative
            );
        }
    }
    if !audit.duplicate_packages.is_empty() {
        println!("\n  Duplicate Lockfile Package Versions:");
        for d in audit.duplicate_packages.iter().take(20) {
            println!(
                "    • {} ({}) -> versions: {}",
                d.package.cyan(),
                d.ecosystem,
                d.versions.join(", ")
            );
        }
    }
    println!();
}

/// Prints ingested runtime telemetry correlation summary saved to SQLite `telemetry_samples`.
pub fn print_correlate_summary(samples: &[TelemetrySample], latest_est_kwh_yr: Option<f64>) {
    println!();
    println!(
        "{} Hardware Telemetry Correlation ({} sample(s) saved to SQLite)",
        "ecoCode".bright_green().bold(),
        samples.len()
    );
    println!("{}", "-".repeat(72).dimmed());
    if samples.is_empty() {
        println!("  No parseable power/energy telemetry rows found.");
        println!();
        return;
    }
    if let Some(pred) = latest_est_kwh_yr {
        println!("  Selected annual scenario {pred:.1} kWh/yr");
    }
    for s in samples.iter().take(10) {
        println!(
            "    • [{}] host={} workload={} cpu={} W kwh={} co2={}g",
            s.provider.as_str(),
            s.node_or_host,
            s.workload_name.as_deref().unwrap_or("-"),
            s.cpu_watts
                .map(|v| format!("{v:.2}"))
                .unwrap_or_else(|| "-".into()),
            s.total_kwh
                .map(|v| format!("{v:.4}"))
                .unwrap_or_else(|| "-".into()),
            s.measured_co2_g
                .map(|v| format!("{v:.2}"))
                .unwrap_or_else(|| "-".into()),
        );
    }
    println!();
}

/// Renders SQLite incremental file cache statistics and per-project breakdowns.
pub fn print_cache_stats(stats: &CacheStatsReport) {
    println!();
    println!(
        "{}",
        render_panel_top(
            "Ecoscan Incremental File Cache",
            &format!("{} entries", stats.total_entries),
            PANEL_W
        )
    );
    println!(
        "{}",
        render_panel_cols(
            &format!("SQLite DB   : {}", stats.db_path),
            &format!(
                "DB Size     : {:.1} KB",
                stats.db_size_bytes as f64 / 1024.0
            ),
            PANEL_W
        )
    );
    println!(
        "{}",
        render_panel_cols(
            &format!("Projects    : {}", stats.distinct_projects),
            &format!("Cached Lines: {}", stats.total_cached_lines),
            PANEL_W
        )
    );
    println!(
        "{}",
        render_panel_cols(
            &format!(
                "Payload Size: {:.1} KB",
                stats.total_payload_bytes as f64 / 1024.0
            ),
            &format!(
                "Scans / Bench: {} / {}",
                stats.total_scans_stored, stats.total_benchmark_runs
            ),
            PANEL_W
        )
    );
    println!("{}", render_panel_bottom(PANEL_W));
    if !stats.projects.is_empty() {
        println!();
        for p in &stats.projects {
            println!(
                "  • {:<48} {:>5} files  {:>7} lines  ({:.1} KB)",
                truncate_line(&p.canonical_root, 48),
                p.entries,
                p.cached_lines,
                p.payload_bytes as f64 / 1024.0
            );
        }
    }
    println!();
}

/// Renders `ecoscan cache prune` summary counts.
pub fn print_cache_prune(res: &CachePruneReport) {
    println!();
    println!(
        "Pruned {} incremental cache entry(ies) (expired: {}, missing files: {}; {} remaining).",
        res.removed_entries, res.removed_expired, res.removed_missing_files, res.remaining_entries
    );
    println!();
}

/// Renders `ecoscan history --prune` summary counts.
pub fn print_history_prune(res: &HistoryPruneReport) {
    println!();
    println!(
        "{}",
        "History & SQLite Lifecycle Prune".bright_green().bold()
    );
    println!(
        "  Deleted scans      : {}\n  Orphaned projects  : {}\n  Orphaned telemetry : {}\n  Pruned cache rows  : {}\n  VACUUM reclaimed   : {} bytes",
        res.deleted_scans,
        res.deleted_orphaned_projects,
        res.deleted_orphaned_telemetry,
        res.pruned_cache_entries,
        res.vacuum_reclaimed_bytes
    );
    println!();
}

/// Renders `ecoscan bench` timing, RSS, energy, CO2, and previous-run delta.
pub fn print_bench_report(rep: &BenchReport) {
    println!();
    let badge = if rep.exit_code == 0 {
        format!("exit 0 · {} runs", rep.iterations)
            .bright_green()
            .to_string()
    } else {
        format!("exit {} · {} runs", rep.exit_code, rep.iterations)
            .bright_red()
            .to_string()
    };
    println!(
        "{}",
        render_panel_top("Ecoscan Micro-Benchmark", &badge, PANEL_W)
    );
    println!(
        "{}",
        render_panel_cols(
            &format!("Command     : {}", truncate_line(&rep.command_line, 32)),
            &format!("Profile     : {}", rep.cloud_profile),
            PANEL_W
        )
    );
    println!(
        "{}",
        render_panel_cols(
            &format!(
                "Wall Time   : {:.2} ms (min {:.2} / max {:.2})",
                rep.wall_ms_mean, rep.wall_ms_min, rep.wall_ms_max
            ),
            &format!(
                "CPU Mean    : {:.2} ms ({:.1}%)",
                rep.cpu_time_ms_mean, rep.avg_cpu_percent
            ),
            PANEL_W
        )
    );
    println!(
        "{}",
        render_panel_cols(
            &format!(
                "Peak RSS    : {} KB ({:.2} MB)",
                rep.peak_rss_kb,
                rep.peak_rss_kb as f64 / 1024.0
            ),
            &format!("Active Power: {:.2} W", rep.active_power_watts),
            PANEL_W
        )
    );
    println!(
        "{}",
        render_panel_cols(
            &format!(
                "Est. Energy : {:.4} mWh ({:.3} J)",
                rep.est_energy_mwh, rep.est_energy_joules
            ),
            &format!(
                "Est. CO2eq  : {:.4} mg (@ {:.0} g/kWh)",
                rep.est_co2_mg, rep.grid_intensity_g_kwh
            ),
            PANEL_W
        )
    );
    println!("{}", render_panel_bottom(PANEL_W));
    if let Some(ref prev) = rep.previous {
        println!(
            "  {} Wall {:+.1}% | RSS {:+.1}% | Energy {:+.1}% | CO2 {:+.1}% (vs run #{})",
            "vs Last Run:".cyan().bold(),
            prev.wall_delta_pct,
            prev.rss_delta_pct,
            prev.energy_delta_pct,
            prev.co2_delta_pct,
            prev.previous_id
        );
    }
    println!();
}

/// Renders side-by-side deployment comparison (`ecoscan compare`).
pub fn print_compare_report(cmp: &ScenarioComparison) {
    println!();
    let delta_tag = format!("CO2 {:+.1}%", cmp.co2_delta_pct);
    println!(
        "{}",
        render_panel_top(
            "Ecoscan What-If Carbon & Energy Comparison",
            &delta_tag,
            PANEL_W
        )
    );
    println!(
        "{}",
        render_panel_cols(
            &format!("Baseline    : {}", cmp.baseline.label),
            &format!("Candidate   : {}", cmp.candidate.label),
            PANEL_W
        )
    );
    println!(
        "{}",
        render_panel_cols(
            &format!(
                "Infra / Grid: {} ({:.0} g/kWh, PUE {:.2})",
                cmp.baseline.profile_name, cmp.baseline.carbon_intensity_g_kwh, cmp.baseline.pue
            ),
            &format!(
                "Infra / Grid: {} ({:.0} g/kWh, PUE {:.2})",
                cmp.candidate.profile_name, cmp.candidate.carbon_intensity_g_kwh, cmp.candidate.pue
            ),
            PANEL_W
        )
    );
    println!(
        "{}",
        render_panel_cols(
            &format!(
                "Annual Total: {:.1} kWh | {:.1} kgCO2eq/yr",
                cmp.baseline.annual_total_kwh, cmp.baseline.annual_total_co2_kg
            ),
            &format!(
                "Annual Total: {:.1} kWh | {:.1} kgCO2eq/yr",
                cmp.candidate.annual_total_kwh, cmp.candidate.annual_total_co2_kg
            ),
            PANEL_W
        )
    );
    if let (Some([a, b]), Some([c, d])) = (
        cmp.baseline.cpu_load_range_kwh_year,
        cmp.candidate.cpu_load_range_kwh_year,
    ) {
        println!(
            "{}",
            render_panel_cols(
                &format!("CPU only 0–100%: {a:.1}–{b:.1} kWh/yr"),
                &format!("CPU only 0–100%: {c:.1}–{d:.1} kWh/yr"),
                PANEL_W
            )
        );
    }
    println!(
        "{}",
        render_panel_cols(
            &format!(
                "ISO 21031   : {:.2} gCO2eq / 1k req",
                cmp.baseline.sci_g_per_1k_req
            ),
            &format!(
                "ISO 21031   : {:.2} gCO2eq / 1k req ({:+.1}%)",
                cmp.candidate.sci_g_per_1k_req, cmp.sci_delta_pct
            ),
            PANEL_W
        )
    );
    println!(
        "{}",
        render_panel_cols(
            &format!(
                "Net Delta   : {:+.1} kWh/yr ({:+.1}%)",
                -cmp.kwh_saved_year, cmp.kwh_delta_pct
            ),
            &format!(
                "CO2 Saved   : {:.1} kg/yr (~{:.1} trees/yr)",
                cmp.co2_saved_kg_year, cmp.equivalent_trees_year
            ),
            PANEL_W
        )
    );
    println!("{}", render_panel_bottom(PANEL_W));
    println!();
}

/// Renders `ecoscan suppress` result cleanly.
pub fn print_suppress_outcome(out: &SuppressOutcome) {
    println!();
    if out.already_suppressed {
        println!(
            "Already suppressed [{}] in {} (no changes needed).",
            out.entries.join(", "),
            out.target_file
        );
    } else if out.dry_run {
        println!(
            "[dry-run] Would update {} ({} mode) with:\n  {}",
            out.target_file, out.mode, out.inserted_text
        );
    } else {
        println!(
            "Applied {} suppression in {}:\n  {}",
            out.mode, out.target_file, out.inserted_text
        );
    }
    println!();
}

/// Renders `ecoscan upgrade` status report cleanly.
pub fn print_upgrade_report(rep: &UpgradeReport) {
    println!();
    if rep.updated {
        println!(
            "{} {} -> {} ({})",
            "Upgraded Ecoscan:".bright_green().bold(),
            rep.current_version,
            rep.target_version,
            rep.install_path
        );
        if let Some(ref sha) = rep.sha256 {
            println!(
                "  SHA-256 : {} ({})",
                sha,
                if rep.checksum_verified {
                    "verified"
                } else {
                    "computed locally"
                }
            );
        }
    } else if rep.already_up_to_date {
        println!(
            "Ecoscan v{} is already up to date (target v{}, platform {}).",
            rep.current_version, rep.target_version, rep.target_triple
        );
    } else {
        println!(
            "Update available: v{} -> v{} (target {}, source: {})",
            rep.current_version, rep.target_version, rep.target_triple, rep.source
        );
    }
    println!();
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::model::IssueCategory;
    use std::path::PathBuf;

    #[test]
    fn table_renderer_formats_columns_and_wraps_cleanly() {
        let report = ScanReport {
            coverage: Default::default(),
            version: "0.0.1".to_string(),
            root: PathBuf::from("demo"),
            files_scanned: 1,
            lines_scanned: 10,
            duration_ms: 2,
            eco_score: 90.0,
            eco_grade: "A".to_string(),
            total_remediation_minutes: 5,
            issues: vec![Issue {
                rule_id: "CAST-06".to_string(),
                creedengo_id: "GreenIT_MissingWhereClause".to_string(),
                title: "Avoid unbounded SELECT without WHERE".to_string(),
                source: RuleSource::CastHighlight,
                category: IssueCategory::DatabaseSql,
                status: RuleStatus::Approved,
                severity: Severity::Major,
                language: Language::Sql,
                file: PathBuf::from("demo/queries/users.sql"),
                line: 14,
                column: 3,
                end_column: 20,
                snippet: "SELECT id FROM users WHERE id = 1".to_string(),
                message: "Missing WHERE".to_string(),
                impact: "Full table scan".to_string(),
                recommendation: "Add an indexed WHERE predicate or LIMIT".to_string(),
                remediation_cost: "10min".to_string(),
                remediation_minutes: 10,
                tags: vec!["sql".to_string()],
                pr_number: None,
                source_ref: "https://doc.casthighlight.com/greenpatterns/".to_string(),
            }],
        };

        let table = render_findings_table(&report, false);
        assert!(table.contains("Severity"));
        assert!(table.contains("Rule ID"));
        assert!(table.contains("Rule Name"));
        assert!(table.contains("Issue Type"));
        assert!(table.contains("Issues"));
        assert!(table.contains("Suggested Fix"));
        assert!(table.contains("File Name"));
        assert!(table.contains("Row"));
        assert!(table.contains("Col"));
        assert!(table.contains("CAST-06"));
        assert!(table.contains("queries/users.sql"));
        assert!(table.contains("14"));
        assert!(table.contains('3'));

        // Every table row should have identical character width
        let line_widths: Vec<usize> = table.lines().map(|l| l.chars().count()).collect();
        assert!(line_widths.windows(2).all(|w| w[0] == w[1]));

        // Check ANSI-stripped visible border alignment for panels
        let top = render_panel_top("Ecoscan Test", "A+ · 100.0/100", PANEL_W);
        let row = render_panel_cols("Project : demo", "Repo : org/demo", PANEL_W);
        let bot = render_panel_bottom(PANEL_W);
        assert_eq!(visible_char_len(&top), PANEL_W + 4);
        assert_eq!(visible_char_len(&row), PANEL_W + 4);
        assert_eq!(visible_char_len(&bot), PANEL_W + 4);
    }

    #[test]
    fn sparkline_renders_score_progression() {
        let spark = render_sparkline(&[40.0, 60.0, 80.0, 100.0]);
        assert_eq!(spark.chars().count(), 4);
        assert_eq!(spark.chars().next(), Some('▁'));
        assert_eq!(spark.chars().last(), Some('█'));
    }
}
