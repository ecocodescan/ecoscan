use crate::carbon::CarbonEstimateReport;
use crate::model::{
    Issue, OrgMetadata, ProjectProfile, QualityGateResult, RuleSource, ScanReport, Severity,
};
use crate::storage::{RecordedScanOutcome, ScanSummaryRow};
use anyhow::{Context, Result};
use std::collections::BTreeMap;
use std::fs;
use std::path::Path;

/// Writes a standalone interactive HTML sustainability report to `output_path`.
pub fn write_html_report(report: &ScanReport, output_path: &Path) -> Result<()> {
    write_html_report_full(report, output_path, None, None, None, None)
}

/// Writes an enriched standalone HTML5 sustainability report with project profile,
/// quality gate results, and longitudinal SQLite SVG trend charts.
pub fn write_html_report_full(
    report: &ScanReport,
    output_path: &Path,
    project: Option<&ProjectProfile>,
    org: Option<&OrgMetadata>,
    gate: Option<&QualityGateResult>,
    history_rows: Option<&[ScanSummaryRow]>,
) -> Result<()> {
    write_html_report_enriched(
        report,
        output_path,
        project,
        org,
        gate,
        history_rows,
        None,
        None,
    )
}

#[allow(clippy::too_many_arguments)]
pub fn write_html_report_enriched(
    report: &ScanReport,
    output_path: &Path,
    project: Option<&ProjectProfile>,
    org: Option<&OrgMetadata>,
    gate: Option<&QualityGateResult>,
    history_rows: Option<&[ScanSummaryRow]>,
    carbon: Option<&CarbonEstimateReport>,
    history_outcome: Option<&RecordedScanOutcome>,
) -> Result<()> {
    if let Some(parent) = output_path.parent() {
        if !parent.as_os_str().is_empty() {
            fs::create_dir_all(parent)
                .with_context(|| format!("Failed to create directory {}", parent.display()))?;
        }
    }
    if report.files_scanned == 0 {
        fs::write(
            output_path,
            "<!doctype html><title>Ecoscan</title><h1>Not analyzed</h1><p>No eligible files</p>",
        )?;
        return Ok(());
    }
    let html = render_html_report_enriched(
        report,
        project,
        org,
        gate,
        history_rows,
        carbon,
        history_outcome,
    );
    fs::write(output_path, html)
        .with_context(|| format!("Failed to write HTML report to {}", output_path.display()))?;
    Ok(())
}

/// Renders a standalone interactive HTML5 sustainability report string.
pub fn render_html_report(report: &ScanReport) -> String {
    render_html_report_full(report, None, None, None, None)
}

pub fn render_html_report_full(
    report: &ScanReport,
    project: Option<&ProjectProfile>,
    org: Option<&OrgMetadata>,
    gate: Option<&QualityGateResult>,
    history_rows: Option<&[ScanSummaryRow]>,
) -> String {
    render_html_report_enriched(report, project, org, gate, history_rows, None, None)
}

pub fn render_html_report_enriched(
    report: &ScanReport,
    project: Option<&ProjectProfile>,
    org: Option<&OrgMetadata>,
    gate: Option<&QualityGateResult>,
    history_rows: Option<&[ScanSummaryRow]>,
    carbon: Option<&CarbonEstimateReport>,
    history_outcome: Option<&RecordedScanOutcome>,
) -> String {
    let mut sev_counts: BTreeMap<Severity, usize> = BTreeMap::new();
    let mut source_counts: BTreeMap<RuleSource, usize> = BTreeMap::new();
    let mut lang_counts: BTreeMap<String, usize> = BTreeMap::new();

    for issue in &report.issues {
        *sev_counts.entry(issue.severity).or_insert(0) += 1;
        *source_counts.entry(issue.source).or_insert(0) += 1;
        *lang_counts
            .entry(issue.language.display_name().to_string())
            .or_insert(0) += 1;
    }

    let critical = sev_counts.get(&Severity::Critical).copied().unwrap_or(0);
    let major = sev_counts.get(&Severity::Major).copied().unwrap_or(0);
    let minor = sev_counts.get(&Severity::Minor).copied().unwrap_or(0);
    let info = sev_counts.get(&Severity::Info).copied().unwrap_or(0);

    let mut source_options = String::new();
    for src in source_counts.keys() {
        let label = escape_html(src.short_label());
        source_options.push_str(&format!(r#"<option value="{label}">{label}</option>"#));
    }

    let mut lang_options = String::new();
    for lang in lang_counts.keys() {
        let label = escape_html(lang);
        lang_options.push_str(&format!(r#"<option value="{label}">{label}</option>"#));
    }

    let mut source_badges = String::new();
    for (src, count) in &source_counts {
        source_badges.push_str(&format!(
            r#"<span class="chip"><strong>{}</strong>: {}</span>"#,
            escape_html(src.short_label()),
            count
        ));
    }
    if source_badges.is_empty() {
        source_badges.push_str(r#"<span class="chip">Zero sustainability findings</span>"#);
    }

    let mut rows_html = String::new();
    for issue in &report.issues {
        rows_html.push_str(&render_issue_row(issue));
    }

    let empty_banner = if report.issues.is_empty() {
        r#"<div class="pass-banner">No sustainability issues detected across scanned files. Great green software hygiene!</div>"#
    } else {
        ""
    };

    let project_section = render_project_section(project, org);
    let gate_section = render_gate_section(gate);
    let methodology_section = render_methodology_section(report);
    let carbon_section = render_carbon_section(carbon);
    let comparison_section = render_comparison_section(report, carbon, history_outcome);
    let trend_section = render_svg_trend_section(history_rows);

    let grade_class = match report.eco_grade.as_str() {
        "A+" | "A" => "grade-a",
        "B" => "grade-b",
        "C" => "grade-c",
        _ => "grade-d",
    };

    format!(
        r#"<!DOCTYPE html>
<html lang="en">
<head>
<meta charset="utf-8">
<meta name="viewport" content="width=device-width, initial-scale=1">
<title>Ecoscan Sustainability Report — ecoCode v{version}</title>
<style>
  :root {{
    color-scheme: light dark;
    --bg: #f6faf7;
    --card: #ffffff;
    --text: #14221b;
    --muted: #4b6357;
    --border: #d7e5dc;
    --accent: #147a4b;
    --accent-soft: #e3f5eb;
    --crit: #b91c1c;
    --maj: #b45309;
    --min: #0369a1;
    --info: #475569;
    --code-bg: #eef4f0;
  }}
  @media (prefers-color-scheme: dark) {{
    :root {{
      --bg: #0c1410;
      --card: #131f19;
      --text: #e6f2eb;
      --muted: #93b0a0;
      --border: #24382d;
      --accent: #34d399;
      --accent-soft: #143326;
      --crit: #f87171;
      --maj: #fbbf24;
      --min: #38bdf8;
      --info: #94a3b8;
      --code-bg: #0b110e;
    }}
  }}
  * {{ box-sizing: border-box; }}
  body {{ margin: 0; font-family: system-ui, -apple-system, Segoe UI, Roboto, sans-serif; background: var(--bg); color: var(--text); line-height: 1.45; }}
  .container {{ max-width: 1360px; margin: 0 auto; padding: 24px; }}
  header {{ display: flex; flex-wrap: wrap; justify-content: space-between; align-items: center; gap: 16px; border-bottom: 1px solid var(--border); padding-bottom: 16px; margin-bottom: 20px; }}
  h1 {{ margin: 0; font-size: 1.55rem; color: var(--accent); }}
  h2 {{ margin: 0 0 10px 0; font-size: 1.05rem; color: var(--accent); }}
  .subtitle {{ color: var(--muted); font-size: 0.92rem; margin-top: 4px; }}
  .grid {{ display: grid; grid-template-columns: repeat(auto-fit, minmax(210px, 1fr)); gap: 14px; margin-bottom: 18px; }}
  .two-col {{ display: grid; grid-template-columns: repeat(auto-fit, minmax(340px, 1fr)); gap: 14px; margin-bottom: 18px; }}
  .card {{ background: var(--card); border: 1px solid var(--border); border-radius: 10px; padding: 14px 16px; }}
  .card-label {{ font-size: 0.78rem; text-transform: uppercase; letter-spacing: .04em; color: var(--muted); }}
  .card-val {{ font-size: 1.65rem; font-weight: 700; margin-top: 4px; }}
  .grade-a {{ color: #16a34a; }}
  .grade-b {{ color: #0d9488; }}
  .grade-c {{ color: #d97706; }}
  .grade-d {{ color: #dc2626; }}
  .chips {{ display: flex; flex-wrap: wrap; gap: 8px; margin-bottom: 18px; }}
  .chip {{ background: var(--accent-soft); border: 1px solid var(--border); padding: 4px 10px; border-radius: 999px; font-size: 0.82rem; }}
  .filters {{ display: flex; flex-wrap: wrap; gap: 10px; margin-bottom: 14px; background: var(--card); border: 1px solid var(--border); border-radius: 10px; padding: 12px; }}
  .filters input, .filters select {{ padding: 7px 10px; border: 1px solid var(--border); border-radius: 6px; background: var(--bg); color: var(--text); font-size: 0.9rem; }}
  .filters input {{ flex: 1 1 260px; }}
  .table-wrap {{ overflow-x: auto; background: var(--card); border: 1px solid var(--border); border-radius: 10px; }}
  table {{ width: 100%; border-collapse: collapse; font-size: 0.88rem; }}
  th, td {{ text-align: left; vertical-align: top; padding: 10px 12px; border-bottom: 1px solid var(--border); }}
  th {{ background: var(--accent-soft); font-size: 0.78rem; text-transform: uppercase; letter-spacing: .04em; position: sticky; top: 0; }}
  tr:hover {{ background: rgba(20, 122, 75, 0.05); }}
  .badge {{ display: inline-block; padding: 2px 7px; border-radius: 5px; font-weight: 700; font-size: 0.75rem; }}
  .sev-CRITICAL {{ background: rgba(185,28,28,0.14); color: var(--crit); }}
  .sev-MAJOR {{ background: rgba(180,83,9,0.14); color: var(--maj); }}
  .sev-MINOR {{ background: rgba(3,105,161,0.14); color: var(--min); }}
  .sev-INFO {{ background: rgba(71,85,105,0.14); color: var(--info); }}
  .pass-pill {{ color: #16a34a; font-weight: 700; }}
  .fail-pill {{ color: #dc2626; font-weight: 700; }}
  code {{ font-family: ui-monospace, SFMono-Regular, Menlo, monospace; font-size: 0.83rem; }}
  .snippet {{ display: block; margin-top: 6px; padding: 6px 8px; border-radius: 6px; background: var(--code-bg); overflow-x: auto; white-space: pre-wrap; word-break: break-word; }}
  .muted {{ color: var(--muted); font-size: 0.82rem; }}
  .num {{ text-align: right; font-variant-numeric: tabular-nums; white-space: nowrap; }}
  .pass-banner {{ padding: 16px; border-radius: 10px; background: var(--accent-soft); border: 1px solid var(--accent); margin-bottom: 18px; font-weight: 600; }}
  .bar-track {{ height: 8px; border-radius: 999px; background: var(--code-bg); overflow: hidden; margin: 4px 0 8px 0; border: 1px solid var(--border); }}
  .bar-fill {{ height: 100%; background: var(--accent); }}
  .pillar-row {{ margin-bottom: 6px; font-size: 0.85rem; }}
</style>
</head>
<body>
<div class="container">
  <header>
    <div>
      <h1>Ecoscan · ecoCode Engine v{version}</h1>
      <div class="subtitle">Target: <code>{root}</code> · {files} files · {lines} lines · {duration} ms</div>
    </div>
    <div class="card" style="min-width:190px;text-align:center;">
      <div class="card-label">Eco-Health Score</div>
      <div class="card-val {grade_class}">{score:.1}/100 ({grade})</div>
    </div>
  </header>

  <section class="grid">
    <div class="card">
      <div class="card-label">Total Findings</div>
      <div class="card-val">{total}</div>
      <div class="muted">Crit:{critical} · High:{major} · Med:{minor} · Low:{info}</div>
    </div>
    <div class="card">
      <div class="card-label">Files Scanned</div>
      <div class="card-val">{files}</div>
      <div class="muted">{lines} lines inspected</div>
    </div>
    <div class="card">
      <div class="card-label">Est. Remediation Effort</div>
      <div class="card-val">{effort} min</div>
      <div class="muted">ecoCode v{version} estimate</div>
    </div>
    <div class="card">
      <div class="card-label">Scan Duration</div>
      <div class="card-val">{duration} ms</div>
      <div class="muted">Parallel multi-language engine</div>
    </div>
  </section>

  <div class="two-col">
    {project_section}
    {gate_section}
  </div>

  <div class="two-col">
    {methodology_section}
    {carbon_section}
  </div>

  {comparison_section}

  {trend_section}

  <div class="chips">{source_badges}</div>
  {empty_banner}

  <div class="filters">
    <input id="q" type="search" placeholder="Search Rule ID, rule name, file name, or fix...">
    <select id="sevFilter">
      <option value="">All Severities</option>
      <option value="CRITICAL">CRITICAL</option>
      <option value="MAJOR">HIGH (MAJOR)</option>
      <option value="MINOR">MEDIUM (MINOR)</option>
      <option value="INFO">LOW (INFO)</option>
    </select>
    <select id="srcFilter">
      <option value="">All Frameworks</option>
      {source_options}
    </select>
    <select id="langFilter">
      <option value="">All Languages</option>
      {lang_options}
    </select>
  </div>

  <div class="table-wrap">
    <table id="issuesTable">
      <thead>
        <tr>
          <th>Rule ID</th>
          <th>Rule Name</th>
          <th>Framework</th>
          <th>Issue Type</th>
          <th>Suggested Fix &amp; Context</th>
          <th>File Name</th>
          <th class="num">Row</th>
          <th class="num">Col</th>
        </tr>
      </thead>
      <tbody>
        {rows_html}
      </tbody>
    </table>
  </div>
</div>
<script>
(function() {{
  const q = document.getElementById('q');
  const sev = document.getElementById('sevFilter');
  const src = document.getElementById('srcFilter');
  const lang = document.getElementById('langFilter');
  const rows = Array.from(document.querySelectorAll('#issuesTable tbody tr'));
  function apply() {{
    const needle = q.value.trim().toLowerCase();
    const sv = sev.value;
    const sr = src.value;
    const lg = lang.value;
    for (const r of rows) {{
      const okSev = !sv || r.dataset.sev === sv;
      const okSrc = !sr || r.dataset.src === sr;
      const okLang = !lg || r.dataset.lang === lg;
      const okQ = !needle || r.textContent.toLowerCase().includes(needle);
      r.style.display = (okSev && okSrc && okLang && okQ) ? '' : 'none';
    }}
  }}
  q.addEventListener('input', apply);
  sev.addEventListener('change', apply);
  src.addEventListener('change', apply);
  lang.addEventListener('change', apply);
}})();
</script>
</body>
</html>
"#,
        version = escape_html(&report.version),
        root = escape_html(&report.root.display().to_string()),
        files = report.files_scanned,
        lines = report.lines_scanned,
        duration = report.duration_ms,
        effort = report.total_remediation_minutes,
        score = report.eco_score,
        grade = escape_html(&report.eco_grade),
        grade_class = grade_class,
        total = report.issues.len(),
        critical = critical,
        major = major,
        minor = minor,
        info = info,
        project_section = project_section,
        gate_section = gate_section,
        methodology_section = methodology_section,
        carbon_section = carbon_section,
        comparison_section = comparison_section,
        trend_section = trend_section,
        source_badges = source_badges,
        empty_banner = empty_banner,
        source_options = source_options,
        lang_options = lang_options,
        rows_html = rows_html,
    )
}

fn render_project_section(project: Option<&ProjectProfile>, org: Option<&OrgMetadata>) -> String {
    if project.is_none() && org.is_none() {
        return String::new();
    }
    let mut items = String::new();
    if let Some(p) = project {
        let name = if p.project_name.is_empty() {
            "-"
        } else {
            p.project_name.as_str()
        };
        items.push_str(&format!(
            "<div><strong>Project:</strong> {} · <strong>Repo:</strong> {}</div>",
            escape_html(name),
            escape_html(p.repo_name.as_deref().unwrap_or(name))
        ));
        items.push_str(&format!(
            "<div><strong>Topology:</strong> {} &mdash; {}</div>",
            escape_html(p.topology.label()),
            escape_html(&p.project_type)
        ));
        if p.git_branch.is_some() || p.git_commit.is_some() {
            items.push_str(&format!(
                "<div class=\"muted\">Git: {} @ {}{}</div>",
                escape_html(p.git_branch.as_deref().unwrap_or("-")),
                escape_html(p.git_commit.as_deref().unwrap_or("-")),
                if p.git_dirty { "*" } else { "" }
            ));
        }
        if !p.build_systems.is_empty() {
            items.push_str(&format!(
                "<div class=\"muted\">Build Systems: {}</div>",
                escape_html(&p.build_systems.join(", "))
            ));
        }
        if !p.frameworks.is_empty() {
            items.push_str(&format!(
                "<div class=\"muted\">Frameworks: {}</div>",
                escape_html(&p.frameworks.join(", "))
            ));
        }
    }
    if let Some(o) = org {
        if o.org.is_some() || o.team.is_some() || o.service.is_some() || o.environment.is_some() {
            items.push_str(&format!(
                "<div class=\"muted\">Org: {} · Team: {} · Service: {} · Env: {}</div>",
                escape_html(o.org.as_deref().unwrap_or("-")),
                escape_html(o.team.as_deref().unwrap_or("-")),
                escape_html(o.service.as_deref().unwrap_or("-")),
                escape_html(o.environment.as_deref().unwrap_or("-")),
            ));
        }
    }
    format!("<div class=\"card\"><h2>Project &amp; Ownership Profile</h2>{items}</div>")
}

fn render_methodology_section(report: &ScanReport) -> String {
    let b = report.eco_score_breakdown();
    let mut pillars_html = String::new();
    for p in &b.pillars {
        pillars_html.push_str(&format!(
            "<div class=\"pillar-row\"><div style=\"display:flex;justify-content:space-between\"><span>{}</span><span><strong>{:.1}/100</strong> ({} issues)</span></div><div class=\"bar-track\"><div class=\"bar-fill\" style=\"width:{:.1}%\"></div></div></div>",
            escape_html(&p.name),
            p.score,
            p.issues_count,
            p.score.clamp(0.0, 100.0)
        ));
    }
    format!(
        "<div class=\"card\"><h2>Eco-Score Methodology (SQALE + Weighted Density)</h2>\
         <div class=\"muted\" style=\"margin-bottom:8px;\">Formula: <code>0.70 &times; S_density ({:.1}) + 0.30 &times; S_debt ({:.1}) = {:.1}/100</code></div>\
         <div class=\"muted\" style=\"margin-bottom:10px;\">Density: {:.1} pts / {:.2} units = {:.2} · SQALE Debt: {}m / {:.0}m ({:.2}% EDR, Rating <strong>{}</strong>)</div>\
         {pillars_html}</div>",
        b.density_subscore,
        b.debt_subscore,
        b.score,
        b.penalty_points,
        b.surface_units,
        b.penalty_density,
        report.total_remediation_minutes,
        b.dev_baseline_minutes,
        b.debt_ratio_pct,
        escape_html(&b.sqale_rating)
    )
}

fn render_carbon_section(carbon: Option<&CarbonEstimateReport>) -> String {
    let Some(c) = carbon else {
        return String::new();
    };
    let range = c
        .cpu_load_range_kwh_year
        .map_or_else(String::new, |[low, high]| {
            format!("<div>CPU 0–100%, other inputs fixed · {low:.1}–{high:.1} kWh/yr</div>")
        });
    let waste_pct = if c.baseline_total_kwh_year > 0.0 {
        (c.kwh_saved_year / c.baseline_total_kwh_year) * 100.0
    } else {
        0.0
    };
    format!(
        "<div class=\"card\"><h2>Annual scenario with hypothetical savings</h2>\
         <div><strong>Total Energy:</strong> {:.1} kWh/yr ({:.1}W avg, idle {:.1}W)</div>\
         {range}<div><strong>Hypothetical reduction</strong> {:.1} kWh/yr (-{:.1}% avoidable)</div>\
         <div><strong>CO2 Emissions:</strong> {:.2} kgCO2eq/yr ({:.2} kg hypothetical reduction)</div>\
         <div><strong>Modeled SCI:</strong> {:.3} gCO2eq / 1k requests</div>\
         <div class=\"muted\" style=\"margin-top:6px;\">Profile: {} · {:.0} gCO2/kWh · PUE {:.2}</div></div>",
        c.baseline_total_kwh_year,
        c.active_facility_watts,
        c.idle_facility_watts,
        c.kwh_saved_year,
        waste_pct,
        c.baseline_total_co2_kg_year,
        c.co2_saved_kg_year,
        c.baseline_sci_g_per_1k_req,
        escape_html(&c.profile.profile_name),
        c.profile.carbon_intensity_g_kwh,
        c.profile.pue
    )
}

fn render_comparison_section(
    report: &ScanReport,
    carbon: Option<&CarbonEstimateReport>,
    outcome: Option<&RecordedScanOutcome>,
) -> String {
    let Some(out) = outcome else {
        return String::new();
    };
    let Some(ref d) = out.delta else {
        return format!(
            "<div class=\"card\" style=\"margin-bottom:18px;\"><h2>Previous Scan Comparison</h2>\
             <div>Baseline Scan #{} recorded at <code>{}</code> ({:.1}/100, {} issues). Re-run to view trend deltas.</div></div>",
            out.scan_id,
            escape_html(&out.current_started_at),
            report.eco_score,
            report.issues.len()
        );
    };
    let energy_line = match (carbon, d.previous_est_kwh_year, d.previous_est_co2_kg_year) {
        (Some(c), Some(pk), Some(pc)) => format!(
            "<div class=\"muted\">Energy: {:.1} &rarr; {:.1} kWh/yr ({:+.1} kWh) · CO2: {:.2} &rarr; {:.2} kg/yr ({:+.2} kg)</div>",
            pk,
            c.baseline_total_kwh_year,
            d.kwh_delta.unwrap_or(0.0),
            pc,
            c.baseline_total_co2_kg_year,
            d.co2_delta.unwrap_or(0.0)
        ),
        _ => String::new(),
    };
    format!(
        "<div class=\"card\" style=\"margin-bottom:18px;\"><h2>Comparison vs Previous Scan (#{} · {})</h2>\
         <div><strong>Eco-Score:</strong> {:.1} ({}) &rarr; {:.1} ({}) ({:+.1} pts) · <strong>Issues:</strong> {} &rarr; {} ({:+}, +{} new, -{} resolved)</div>\
         {energy_line}</div>",
        d.previous_scan_id,
        escape_html(&d.previous_started_at),
        d.previous_eco_score,
        escape_html(&d.previous_eco_grade),
        report.eco_score,
        escape_html(&report.eco_grade),
        d.score_delta,
        d.previous_total_issues,
        report.issues.len(),
        d.issues_delta,
        d.new_findings,
        d.resolved_findings
    )
}

fn render_gate_section(gate: Option<&QualityGateResult>) -> String {
    let Some(g) = gate.filter(|g| g.configured) else {
        return String::new();
    };
    let status_cls = if g.passed { "pass-pill" } else { "fail-pill" };
    let status_lbl = if g.passed { "PASSED" } else { "FAILED" };
    let mut list = String::new();
    for c in &g.checks {
        let cls = if c.passed { "pass-pill" } else { "fail-pill" };
        let lbl = if c.passed { "PASS" } else { "FAIL" };
        list.push_str(&format!(
            "<li>{} (<code>{}</code> vs <code>{}</code>): <span class=\"{cls}\">{lbl}</span></li>",
            escape_html(&c.rule),
            escape_html(&c.actual),
            escape_html(&c.threshold)
        ));
    }
    format!(
        "<div class=\"card\"><h2>Quality Gate &amp; SLO: <span class=\"{status_cls}\">{status_lbl}</span></h2><ul style=\"margin:6px 0 0 18px;padding:0;font-size:0.86rem;\">{list}</ul></div>"
    )
}

fn render_svg_trend_section(history_rows: Option<&[ScanSummaryRow]>) -> String {
    let Some(rows) = history_rows else {
        return String::new();
    };
    if rows.is_empty() {
        return String::new();
    }
    // Rows are newest-first from SQLite; reverse cleanly to plot oldest -> newest left-to-right
    let ordered: Vec<&ScanSummaryRow> = rows.iter().take(20).rev().collect();
    let w = 720.0_f64;
    let h = 150.0_f64;
    let pad = 18.0_f64;
    let count = ordered.len();

    let mut score_pts = Vec::with_capacity(count);
    let mut dots = String::new();
    for (idx, row) in ordered.iter().enumerate() {
        let x = if count == 1 {
            w / 2.0
        } else {
            pad + ((idx as f64) / ((count - 1) as f64)) * (w - 2.0 * pad)
        };
        let y = pad + (1.0 - (row.eco_score.clamp(0.0, 100.0) / 100.0)) * (h - 2.0 * pad);
        score_pts.push(format!("{x:.1},{y:.1}"));
        dots.push_str(&format!(
            r##"<circle cx="{x:.1}" cy="{y:.1}" r="4" fill="#147a4b"><title>Scan #{}: {:.1}/100 ({} issues, {})</title></circle>"##,
            row.id,
            row.eco_score,
            row.total_issues,
            escape_html(&row.started_at)
        ));
    }
    let polyline = score_pts.join(" ");
    format!(
        r##"<div class="card" style="margin-bottom:18px;">
  <h2>Eco-Health Score Trend (SQLite Last {count} Scan(s))</h2>
  <svg viewBox="0 0 {w} {h}" width="100%" height="150" role="img" aria-label="Eco-Score historical trend">
    <line x1="{pad}" y1="{mid}" x2="{right}" y2="{mid}" stroke="currentColor" stroke-opacity="0.12" stroke-dasharray="4 4"/>
    <polyline fill="none" stroke="#147a4b" stroke-width="2.5" points="{polyline}"/>
    {dots}
  </svg>
</div>"##,
        w = w,
        h = h,
        pad = pad,
        mid = h / 2.0,
        right = w - pad,
    )
}

fn render_issue_row(issue: &Issue) -> String {
    let sev = issue.severity.label();
    let sev_ent = issue.severity.enterprise_label();
    let src = issue.source.short_label();
    let lang = issue.language.display_name();
    let file_str = issue.file.display().to_string();
    let snippet = issue.snippet.trim();
    let snippet_block = if snippet.is_empty() {
        String::new()
    } else {
        format!(r#"<code class="snippet">{}</code>"#, escape_html(snippet))
    };
    format!(
        r#"<tr data-sev="{sev}" data-src="{src_attr}" data-lang="{lang_attr}">
  <td><code>{rule_id}</code><br><span class="badge sev-{sev}">{sev_ent} ({sev})</span></td>
  <td><strong>{title}</strong><br><span class="muted">{msg}</span></td>
  <td>{src} <span class="muted">({status})</span></td>
  <td>{issue_type}<br><span class="muted">{lang}</span></td>
  <td>{fix}{snippet_block}</td>
  <td><code>{file}</code></td>
  <td class="num">{line}</td>
  <td class="num">{col}</td>
</tr>
"#,
        sev = sev,
        sev_ent = sev_ent,
        src_attr = escape_html(src),
        lang_attr = escape_html(lang),
        rule_id = escape_html(&issue.rule_id),
        title = escape_html(&issue.title),
        msg = escape_html(&issue.message),
        src = escape_html(src),
        status = escape_html(issue.status.label()),
        issue_type = escape_html(issue.category.label()),
        lang = escape_html(lang),
        fix = escape_html(&issue.recommendation),
        snippet_block = snippet_block,
        file = escape_html(&file_str),
        line = issue.line,
        col = issue.column,
    )
}

pub fn escape_html(input: &str) -> String {
    let mut out = String::with_capacity(input.len());
    for ch in input.chars() {
        match ch {
            '&' => out.push_str("&amp;"),
            '<' => out.push_str("&lt;"),
            '>' => out.push_str("&gt;"),
            '"' => out.push_str("&quot;"),
            '\'' => out.push_str("&#39;"),
            _ => out.push(ch),
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::model::{IssueCategory, Language, RuleStatus};
    use std::path::PathBuf;

    #[test]
    fn html_report_escapes_untrusted_code_and_renders_core_columns() {
        let report = ScanReport {
            coverage: Default::default(),
            version: "0.0.1".to_string(),
            root: PathBuf::from("src"),
            files_scanned: 1,
            lines_scanned: 25,
            duration_ms: 4,
            eco_score: 92.5,
            eco_grade: "A".to_string(),
            total_remediation_minutes: 5,
            issues: vec![Issue {
                rule_id: "GCI74".to_string(),
                creedengo_id: "GCI74".to_string(),
                title: "Don't use the query SELECT * FROM".to_string(),
                source: RuleSource::Creedengo,
                category: IssueCategory::DatabaseSql,
                status: RuleStatus::Approved,
                severity: Severity::Minor,
                language: Language::Html,
                file: PathBuf::from("views/index.html"),
                line: 12,
                column: 7,
                end_column: 25,
                snippet: r#"<script>alert("xss")</script>"#.to_string(),
                message: "Avoid full scan".to_string(),
                impact: "Extra I/O".to_string(),
                recommendation: "List only needed columns".to_string(),
                remediation_cost: "5min".to_string(),
                remediation_minutes: 5,
                tags: vec!["sql".to_string()],
                pr_number: None,
                source_ref: "https://example.org".to_string(),
            }],
        };

        let html = render_html_report(&report);
        assert!(html.contains("ecoCode Engine v0.0.1"));
        assert!(html.contains("GCI74"));
        assert!(html.contains("List only needed columns"));
        assert!(html.contains("views/index.html"));
        assert!(!html.contains(r#"<script>alert("xss")</script>"#));
        assert!(html.contains("&lt;script&gt;alert(&quot;xss&quot;)&lt;/script&gt;"));
    }
}
