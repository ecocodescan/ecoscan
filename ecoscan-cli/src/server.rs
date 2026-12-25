//! Built-in zero-dependency HTTP/1.1 dashboard server (`ecoscan serve`) backed by SQLite history.

use crate::storage::{HistoryStore, ScanSummaryRow};
use anyhow::{Context, Result};
use serde::Serialize;
use serde_json::json;
use std::io::{BufRead, BufReader, Write};
use std::net::{TcpListener, TcpStream};
use std::path::Path;
use std::time::Duration;

#[derive(Debug, Serialize)]
struct DashboardApiBundle {
    version: &'static str,
    fleet_avg_score: f64,
    fleet_total_kwh_year: f64,
    fleet_total_co2_kg_year: f64,
    fleet_savable_co2_kg_year: f64,
    gate_pass_rate_pct: f64,
    scans: Vec<ScanSummaryRow>,
    organizations: Vec<String>,
    teams: Vec<String>,
    top_rules: Vec<crate::storage::RuleAggregateStat>,
    top_hotspots: Vec<crate::storage::FileHotspotStat>,
}

/// Starts a synchronous local HTTP server serving the interactive team/company web UI & JSON API.
pub fn serve_dashboard(
    db_path: &Path,
    host: &str,
    port: u16,
    default_org: Option<&str>,
    default_team: Option<&str>,
    default_project: Option<&str>,
) -> Result<()> {
    let host = match host {
        "localhost" | "127.0.0.1" => "127.0.0.1",
        "::1" | "[::1]" => "[::1]",
        _ => anyhow::bail!("The local history viewer is restricted to loopback"),
    };
    let addr = format!("{host}:{port}");
    let listener = TcpListener::bind(&addr)
        .with_context(|| format!("Failed to bind web dashboard server on {addr}"))?;
    let store = HistoryStore::open(db_path)?;

    println!("Ecoscan Team Sustainability Dashboard listening at http://{addr}/");
    println!("Reading SQLite store: {}", db_path.display());
    println!("Press Ctrl+C to stop.");

    for stream in listener.incoming().flatten() {
        // ecoscan-ignore CALLGRAPH-N1: TCP listener accept loop dispatches independent HTTP requests
        let _ = handle_connection(stream, &store, default_org, default_team, default_project);
    }
    Ok(())
}

fn handle_connection(
    mut stream: TcpStream,
    store: &HistoryStore,
    default_org: Option<&str>,
    default_team: Option<&str>,
    default_project: Option<&str>,
) -> Result<()> {
    let _ = stream.set_read_timeout(Some(Duration::from_secs(5)));
    let reader_clone = stream.try_clone()?;
    let mut reader = BufReader::new(reader_clone);
    let mut req_line = String::new();
    if reader.read_line(&mut req_line)? == 0 {
        return Ok(());
    }

    let (status, content_type, body) =
        handle_http_request(store, &req_line, default_org, default_team, default_project);

    let status_text = match status {
        200 => "OK",
        404 => "Not Found",
        405 => "Method Not Allowed",
        _ => "Internal Server Error",
    };
    let header = format!(
        "HTTP/1.1 {status} {status_text}\r\nContent-Type: {content_type}\r\nContent-Length: {}\r\nX-Content-Type-Options: nosniff\r\nCache-Control: no-store\r\nConnection: close\r\n\r\n",
        body.len()
    );
    stream.write_all(header.as_bytes())?;
    stream.write_all(&body)?;
    stream.flush()?;
    Ok(())
}

/// Pure testable router handling `GET /`, `GET /api/health`, and `GET /api/dashboard`.
pub fn handle_http_request(
    store: &HistoryStore,
    request_line: &str,
    default_org: Option<&str>,
    default_team: Option<&str>,
    default_project: Option<&str>,
) -> (u16, &'static str, Vec<u8>) {
    let mut parts = request_line.split_whitespace();
    let method = parts.next().unwrap_or("");
    let target = parts.next().unwrap_or("/");

    if method != "GET" {
        return (
            405,
            "application/json; charset=utf-8",
            b"{\"error\":\"method not allowed\"}".to_vec(),
        );
    }

    let (path, query) = match target.split_once('?') {
        Some((p, q)) => (p, Some(q)),
        None => (target, None),
    };

    match path {
        "/" | "/index.html" => (
            200,
            "text/html; charset=utf-8",
            render_dashboard_html().into_bytes(),
        ),
        "/api/health" => (
            200,
            "application/json; charset=utf-8",
            json!({"status": "ok", "version": env!("CARGO_PKG_VERSION")})
                .to_string()
                .into_bytes(),
        ),
        "/api/dashboard" => {
            let org_q =
                extract_query_param(query, "org").or_else(|| default_org.map(str::to_string));
            let team_q =
                extract_query_param(query, "team").or_else(|| default_team.map(str::to_string));
            let proj_q = extract_query_param(query, "project")
                .or_else(|| default_project.map(str::to_string));

            let export = store
                .export_dashboard_payload(
                    proj_q.as_deref(),
                    org_q.as_deref(),
                    team_q.as_deref(),
                    200,
                )
                .ok();
            let stats = store
                .compute_stats_filtered(
                    proj_q.as_deref(),
                    org_q.as_deref(),
                    team_q.as_deref(),
                    Some(200),
                )
                .ok();

            let (scans, organizations, teams) = export
                .map(|e| (e.scans, e.organizations, e.teams))
                .unwrap_or_default();
            let (top_rules, top_hotspots) = stats
                .map(|s| (s.top_rules, s.top_files))
                .unwrap_or_default();

            let count = scans.len();
            let fleet_avg_score = if count > 0 {
                ((scans.iter().map(|s| s.eco_score).sum::<f64>() / (count as f64)) * 10.0).round()
                    / 10.0
            } else {
                100.0
            };
            let fleet_total_kwh_year: f64 = scans.iter().filter_map(|s| s.est_kwh_year).sum();
            let fleet_total_co2_kg_year: f64 = scans.iter().filter_map(|s| s.est_co2_kg_year).sum();
            let fleet_savable_co2_kg_year: f64 =
                scans.iter().filter_map(|s| s.est_savings_kg_year).sum();
            let gated: Vec<bool> = scans.iter().filter_map(|s| s.quality_gate_passed).collect();
            let gate_pass_rate_pct = if gated.is_empty() {
                100.0
            } else {
                let passed = gated.iter().filter(|&&p| p).count();
                ((passed as f64 / gated.len() as f64) * 1000.0).round() / 10.0
            };

            let bundle = DashboardApiBundle {
                version: env!("CARGO_PKG_VERSION"),
                fleet_avg_score,
                fleet_total_kwh_year: (fleet_total_kwh_year * 10.0).round() / 10.0,
                fleet_total_co2_kg_year: (fleet_total_co2_kg_year * 100.0).round() / 100.0,
                fleet_savable_co2_kg_year: (fleet_savable_co2_kg_year * 100.0).round() / 100.0,
                gate_pass_rate_pct,
                scans,
                organizations,
                teams,
                top_rules,
                top_hotspots,
            };
            let body = serde_json::to_string_pretty(&bundle)
                .unwrap_or_else(|_| "{}".to_string())
                .into_bytes();
            (200, "application/json; charset=utf-8", body)
        }
        _ => (
            404,
            "application/json; charset=utf-8",
            b"{\"error\":\"not found\"}".to_vec(),
        ),
    }
}

fn extract_query_param(query: Option<&str>, key: &str) -> Option<String> {
    let q = query?;
    for pair in q.split('&') {
        if let Some((k, v)) = pair.split_once('=') {
            if k == key && !v.trim().is_empty() {
                return Some(v.replace('+', " ").replace("%20", " "));
            }
        }
    }
    None
}

fn render_dashboard_html() -> String {
    r#"<!DOCTYPE html>
<html lang="en">
<head>
<meta charset="utf-8">
<meta name="viewport" content="width=device-width, initial-scale=1">
<title>Ecoscan Team &amp; Company Sustainability Dashboard</title>
<style>
  :root { color-scheme: light dark; --bg:#f5faf7; --card:#ffffff; --text:#12211a; --muted:#51685c; --border:#d4e4da; --accent:#147a4b; }
  @media (prefers-color-scheme: dark) {
    :root { --bg:#0b130f; --card:#121e18; --text:#e5f2eb; --muted:#90ae9e; --border:#21362b; --accent:#34d399; }
  }
  * { box-sizing: border-box; }
  body { margin:0; font-family: system-ui,-apple-system,sans-serif; background:var(--bg); color:var(--text); }
  .wrap { max-width:1320px; margin:0 auto; padding:24px; }
  header { display:flex; justify-content:space-between; flex-wrap:wrap; gap:14px; align-items:center; margin-bottom:20px; border-bottom:1px solid var(--border); padding-bottom:14px; }
  h1 { margin:0; color:var(--accent); font-size:1.5rem; }
  .controls { display:flex; gap:10px; flex-wrap:wrap; }
  select, button { padding:8px 12px; border:1px solid var(--border); border-radius:8px; background:var(--card); color:var(--text); font-size:0.9rem; }
  button { cursor:pointer; border-color:var(--accent); color:var(--accent); font-weight:600; }
  .grid { display:grid; grid-template-columns:repeat(auto-fit,minmax(210px,1fr)); gap:14px; margin-bottom:18px; }
  .card { background:var(--card); border:1px solid var(--border); border-radius:10px; padding:14px 16px; }
  .lbl { font-size:0.78rem; text-transform:uppercase; letter-spacing:.04em; color:var(--muted); }
  .val { font-size:1.6rem; font-weight:700; margin-top:4px; }
  .two { display:grid; grid-template-columns:repeat(auto-fit,minmax(360px,1fr)); gap:14px; margin-bottom:18px; }
  table { width:100%; border-collapse:collapse; font-size:0.87rem; }
  th, td { text-align:left; padding:9px 10px; border-bottom:1px solid var(--border); }
  th { font-size:0.75rem; text-transform:uppercase; color:var(--muted); }
  .num { text-align:right; font-variant-numeric:tabular-nums; }
</style>
</head>
<body>
<div class="wrap">
  <header>
    <div>
      <h1>Ecoscan Sustainability Hub</h1>
      <div class="lbl">Team, Repository, Eco-Score &amp; Carbon Telemetry Overview</div>
    </div>
    <div class="controls">
      <select id="orgSel"><option value="">All Orgs</option></select>
      <select id="teamSel"><option value="">All Teams</option></select>
      <button id="refreshBtn">Refresh</button>
    </div>
  </header>

  <div class="grid">
    <div class="card"><div class="lbl">Fleet Avg Eco-Score</div><div id="kpiScore" class="val">-</div></div>
    <div class="card"><div class="lbl">Tracked Scans</div><div id="kpiScans" class="val">-</div></div>
    <div class="card"><div class="lbl">Total Energy Model</div><div id="kpiKwh" class="val">-</div></div>
    <div class="card"><div class="lbl">Savable CO2eq/yr</div><div id="kpiCo2Save" class="val">-</div></div>
    <div class="card"><div class="lbl">Quality Gate Pass Rate</div><div id="kpiGate" class="val">-</div></div>
  </div>

  <div class="card" style="margin-bottom:18px;">
    <div class="lbl" style="margin-bottom:8px;">Recent Score Progression</div>
    <svg id="trendSvg" viewBox="0 0 800 130" width="100%" height="130"></svg>
  </div>

  <div class="card" style="margin-bottom:18px;">
    <div class="lbl" style="margin-bottom:8px;">Recent Repository Scans</div>
    <table>
      <thead><tr><th>ID</th><th>Timestamp</th><th>Project</th><th>Org / Team</th><th class="num">Score</th><th class="num">Issues</th><th class="num">kWh/yr</th><th class="num">CO2 kg/yr</th></tr></thead>
      <tbody id="scansBody"></tbody>
    </table>
  </div>

  <div class="two">
    <div class="card">
      <div class="lbl" style="margin-bottom:8px;">Top Offending Rules</div>
      <table><thead><tr><th>Rule ID</th><th>Source</th><th class="num">Hits</th></tr></thead><tbody id="rulesBody"></tbody></table>
    </div>
    <div class="card">
      <div class="lbl" style="margin-bottom:8px;">Hotspot Files</div>
      <table><thead><tr><th>File</th><th>Language</th><th class="num">Hits</th></tr></thead><tbody id="hotspotsBody"></tbody></table>
    </div>
  </div>
</div>
<script>
const esc = s => String(s ?? '-').replace(/[&<>"]/g, c => ({'&':'&amp;','<':'&lt;','>':'&gt;','"':'&quot;'}[c]));
async function load() {
  const org = document.getElementById('orgSel').value;
  const team = document.getElementById('teamSel').value;
  const qs = new URLSearchParams();
  if (org) qs.set('org', org);
  if (team) qs.set('team', team);
  const res = await fetch('/api/dashboard' + (qs.toString() ? '?' + qs.toString() : ''));
  const d = await res.json();

  document.getElementById('kpiScore').textContent = d.fleet_avg_score.toFixed(1) + ' / 100';
  document.getElementById('kpiScans').textContent = d.scans.length;
  document.getElementById('kpiKwh').textContent = d.fleet_total_kwh_year.toFixed(1) + ' kWh/yr';
  document.getElementById('kpiCo2Save').textContent = d.fleet_savable_co2_kg_year.toFixed(2) + ' kg/yr';
  document.getElementById('kpiGate').textContent = d.gate_pass_rate_pct.toFixed(1) + '%';

  const syncSel = (id, vals, cur) => {
    const sel = document.getElementById(id);
    const keep = sel.options[0].outerHTML;
    sel.innerHTML = keep + vals.map(v => `<option value="${esc(v)}" ${v===cur?'selected':''}>${esc(v)}</option>`).join('');
  };
  syncSel('orgSel', d.organizations || [], org);
  syncSel('teamSel', d.teams || [], team);

  const ordered = (d.scans || []).slice().reverse().slice(-24);
  const svg = document.getElementById('trendSvg');
  if (ordered.length > 0) {
    const pts = ordered.map((s, i) => {
      const x = ordered.length === 1 ? 400 : 20 + (i / (ordered.length - 1)) * 760;
      const y = 15 + (1 - Math.min(100, Math.max(0, s.eco_score)) / 100) * 100;
      return `${x.toFixed(1)},${y.toFixed(1)}`;
    });
    svg.innerHTML = `<polyline fill="none" stroke="currentColor" stroke-width="2.5" points="${pts.join(' ')}"/>`;
  } else { svg.innerHTML = ''; }

  document.getElementById('scansBody').innerHTML = (d.scans || []).slice(0, 25).map(s =>
    `<tr><td>#${s.id}</td><td>${esc(s.started_at)}</td><td>${esc(s.project_name)}</td><td>${esc(s.org_name||'-')} / ${esc(s.team_name||'-')}</td><td class="num">${s.eco_score.toFixed(1)} (${esc(s.eco_grade)})</td><td class="num">${s.total_issues}</td><td class="num">${s.est_kwh_year!=null?s.est_kwh_year.toFixed(1):'-'}</td><td class="num">${s.est_co2_kg_year!=null?s.est_co2_kg_year.toFixed(2):'-'}</td></tr>`
  ).join('');
  document.getElementById('rulesBody').innerHTML = (d.top_rules || []).slice(0, 10).map(r =>
    `<tr><td><code>${esc(r.rule_id)}</code></td><td>${esc(r.source_framework)}</td><td class="num">${r.total_hits}</td></tr>`
  ).join('');
  document.getElementById('hotspotsBody').innerHTML = (d.top_hotspots || []).slice(0, 10).map(h =>
    `<tr><td><code>${esc(h.file_path)}</code></td><td>${esc(h.language)}</td><td class="num">${h.total_hits}</td></tr>`
  ).join('');
}
document.getElementById('orgSel').addEventListener('change', load);
document.getElementById('teamSel').addEventListener('change', load);
document.getElementById('refreshBtn').addEventListener('click', load);
load();
</script>
</body>
</html>"#
        .to_string()
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::model::{IssueCategory, Language, RuleSource, RuleStatus, ScanReport, Severity};
    use crate::storage::FilterSnapshot;
    use std::path::PathBuf;

    #[test]
    fn http_router_serves_dashboard_html_and_json_bundle() {
        let mut store = HistoryStore::open_in_memory().unwrap();
        let report = ScanReport {
            coverage: Default::default(),
            version: "0.0.1".to_string(),
            root: PathBuf::from("."),
            files_scanned: 2,
            lines_scanned: 40,
            duration_ms: 3,
            eco_score: 88.0,
            eco_grade: "A".to_string(),
            total_remediation_minutes: 10,
            issues: vec![crate::model::Issue {
                rule_id: "GCI74".to_string(),
                creedengo_id: "GCI74".to_string(),
                title: "Avoid SELECT *".to_string(),
                source: RuleSource::Creedengo,
                category: IssueCategory::DatabaseSql,
                status: RuleStatus::Approved,
                severity: Severity::Minor,
                language: Language::Python,
                file: PathBuf::from("app.py"),
                line: 1,
                column: 1,
                end_column: 15,
                snippet: "SELECT id FROM scans LIMIT 10".to_string(),
                message: "Avoid SELECT *".to_string(),
                impact: "Extra I/O".to_string(),
                recommendation: "List columns".to_string(),
                remediation_cost: "10m".to_string(),
                remediation_minutes: 10,
                tags: vec![],
                pr_number: None,
                source_ref: String::new(),
            }],
        };
        store
            .record_scan(&report, &FilterSnapshot::default())
            .unwrap();

        let (st_html, ct_html, body_html) =
            handle_http_request(&store, "GET / HTTP/1.1", None, None, None);
        assert_eq!(st_html, 200);
        assert!(ct_html.contains("text/html"));
        assert!(String::from_utf8_lossy(&body_html).contains("Ecoscan Sustainability Hub"));

        let (st_api, _, body_api) =
            handle_http_request(&store, "GET /api/dashboard HTTP/1.1", None, None, None);
        assert_eq!(st_api, 200);
        let json_val: serde_json::Value = serde_json::from_slice(&body_api).unwrap();
        assert_eq!(json_val["scans"].as_array().unwrap().len(), 1);
    }
}
