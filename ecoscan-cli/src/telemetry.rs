//! Future-ready telemetry integration contracts and dashboard snapshot schemas.
//! Allows later plugging in live runtime power metrics (Kepler, Scaphandre, CodeCarbon,
//! PowerJoular, Electricity Maps) while keeping static SQLite scans dashboard-ready today.

use crate::carbon::CarbonEstimateReport;
use crate::model::{OrgMetadata, ProjectProfile, QualityGateResult, ScanReport, Severity};
use crate::storage::{RecordedScanOutcome, ScanSummaryRow};
use anyhow::{Context, Result};
use serde::{Deserialize, Serialize};
use serde_json::{json, Value};
use std::io::{Read, Write};
use std::net::{TcpStream, ToSocketAddrs};
use std::time::{Duration, SystemTime, UNIX_EPOCH};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum TelemetrySourceKind {
    Kepler,
    Scaphandre,
    CodeCarbon,
    PowerJoular,
    ElectricityMaps,
    Custom,
}

impl TelemetrySourceKind {
    pub fn as_str(self) -> &'static str {
        match self {
            TelemetrySourceKind::Kepler => "kepler",
            TelemetrySourceKind::Scaphandre => "scaphandre",
            TelemetrySourceKind::CodeCarbon => "codecarbon",
            TelemetrySourceKind::PowerJoular => "powerjoular",
            TelemetrySourceKind::ElectricityMaps => "electricity-maps",
            TelemetrySourceKind::Custom => "custom",
        }
    }
}

/// Normalized runtime energy & carbon sample persisted alongside static scans in SQLite (`telemetry_samples`).
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct TelemetrySample {
    pub scan_id: Option<i64>,
    pub project_id: Option<i64>,
    pub provider: TelemetrySourceKind,
    pub recorded_at: String,
    pub node_or_host: String,
    pub workload_name: Option<String>,
    pub cpu_watts: Option<f64>,
    pub ram_watts: Option<f64>,
    pub gpu_watts: Option<f64>,
    pub total_kwh: Option<f64>,
    pub carbon_intensity_g_kwh: Option<f64>,
    pub measured_co2_g: Option<f64>,
    pub metadata_json: String,
}

/// Extension trait for plugging external live hardware/cloud telemetry collectors into EcoScan later.
pub trait TelemetryIngestor: Send + Sync {
    fn kind(&self) -> TelemetrySourceKind;
    fn parse_payload(&self, raw_payload: &str) -> Result<Vec<TelemetrySample>>;
}

/// Unified dashboard payload designed for team/company web UIs & BI pipelines.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct DashboardExportPayload {
    pub schema_version: String,
    pub exported_at: String,
    pub organizations: Vec<String>,
    pub teams: Vec<String>,
    pub total_scans: usize,
    pub scans: Vec<ScanSummaryRow>,
    pub telemetry_ready: bool,
}

/// Full enriched scan output tying static findings, project topology, quality gates, and carbon estimates.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct EnrichedScanEnvelope {
    #[serde(flatten)]
    pub report: ScanReport,
    pub organization: OrgMetadata,
    pub project: ProjectProfile,
    pub quality_gate: QualityGateResult,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub carbon: Option<CarbonEstimateReport>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub history: Option<RecordedScanOutcome>,
}

/// Helper that extracts Kepler/Scaphandre gauge lines (`metric{labels} value`) for future live ingestion.
pub fn parse_prometheus_watt_lines(
    raw: &str,
    provider: TelemetrySourceKind,
    recorded_at: &str,
) -> Vec<TelemetrySample> {
    let mut samples = Vec::new();
    for line in raw.lines() {
        let trimmed = line.trim();
        if trimmed.is_empty() || trimmed.starts_with('#') {
            continue;
        }
        if !trimmed.contains("watts") && !trimmed.contains("joules") {
            continue;
        }
        let mut parts = trimmed.split_whitespace();
        let metric_part = parts.next().unwrap_or("");
        let value_part = parts.next().and_then(|v| v.parse::<f64>().ok());
        let Some(val) = value_part else {
            continue;
        };
        samples.push(TelemetrySample {
            scan_id: None,
            project_id: None,
            provider,
            recorded_at: recorded_at.to_string(),
            node_or_host: "prometheus-target".to_string(),
            workload_name: Some(
                metric_part
                    .split('{')
                    .next()
                    .unwrap_or("metric")
                    .to_string(),
            ),
            cpu_watts: Some(val),
            ram_watts: None,
            gpu_watts: None,
            total_kwh: None,
            carbon_intensity_g_kwh: None,
            measured_co2_g: None,
            metadata_json: format!("{{\"raw_metric\":\"{}\"}}", metric_part.replace('"', "'")),
        });
    }
    samples
}

/// Comparison & CPU utilization calibration metrics computed from measured wattage vs static model.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct TelemetryCalibrationReport {
    pub sample_count: usize,
    pub mean_measured_watts: f64,
    pub extrapolated_kwh_year: f64,
    pub predicted_kwh_year: Option<f64>,
    pub variance_ratio: Option<f64>,
    pub implied_cpu_util_pct: f64,
    pub recommendation: String,
}

/// Back-calculates implied host utilization and prediction variance against measured telemetry.
pub fn compute_calibration_report(
    samples: &[TelemetrySample],
    latest_predicted_kwh_yr: Option<f64>,
) -> Option<TelemetryCalibrationReport> {
    let powers: Vec<f64> = samples
        .iter()
        .filter_map(|s| {
            let sum = s.cpu_watts.unwrap_or(0.0)
                + s.ram_watts.unwrap_or(0.0)
                + s.gpu_watts.unwrap_or(0.0);
            if sum > 0.0 {
                Some(sum)
            } else {
                None
            }
        })
        .collect();
    if powers.is_empty() {
        return None;
    }

    let mean_measured_watts =
        ((powers.iter().sum::<f64>() / (powers.len() as f64)) * 100.0).round() / 100.0;
    let extrapolated_kwh_year = ((mean_measured_watts * 8760.0 / 1000.0) * 10.0).round() / 10.0;
    let variance_ratio = latest_predicted_kwh_yr
        .filter(|&p| p > 0.0)
        .map(|p| ((extrapolated_kwh_year / p) * 100.0).round() / 100.0);

    // Reference nominal 1U host baseline: P_min=95W, P_max=220W, RAM ~12.5W (32GB*0.392) -> ~107.5..232.5W
    let implied_util = (((mean_measured_watts - 107.5) / 125.0) * 100.0).clamp(1.0, 100.0);
    let implied_cpu_util_pct = (implied_util * 10.0).round() / 10.0;

    let recommendation = match variance_ratio {
        Some(vr) if vr > 1.25 => format!(
            "Measured draw is {:.2}x higher than static forecast — raise `cpu_util` (~{:.0}%) or rightsize heavy workloads.",
            vr, implied_cpu_util_pct
        ),
        Some(vr) if vr < 0.75 => format!(
            "Measured draw is {:.2}x lower than static forecast — actual host utilization aligns around {:.0}%.",
            vr, implied_cpu_util_pct
        ),
        _ => format!(
            "Measured wattage tracks nominal load (~{:.0}% CPU util implied); continue monitoring in Kepler/CodeCarbon.",
            implied_cpu_util_pct
        ),
    };

    Some(TelemetryCalibrationReport {
        sample_count: powers.len(),
        mean_measured_watts,
        extrapolated_kwh_year,
        predicted_kwh_year: latest_predicted_kwh_yr,
        variance_ratio,
        implied_cpu_util_pct,
        recommendation,
    })
}

/// Resolves an OpenTelemetry OTLP/HTTP metrics endpoint URL from CLI arg or standard OTEL env vars.
pub fn resolve_otlp_endpoint(cli_endpoint: Option<&str>) -> Option<String> {
    let raw = cli_endpoint
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .map(ToString::to_string)
        .or_else(|| {
            std::env::var("OTEL_EXPORTER_OTLP_METRICS_ENDPOINT")
                .ok()
                .filter(|s| !s.trim().is_empty())
        })
        .or_else(|| {
            std::env::var("OTEL_EXPORTER_OTLP_ENDPOINT")
                .ok()
                .filter(|s| !s.trim().is_empty())
        })?;
    let trimmed = raw.trim().trim_end_matches('/');
    if trimmed.ends_with("/v1/metrics") {
        Some(trimmed.to_string())
    } else {
        Some(format!("{trimmed}/v1/metrics"))
    }
}

/// Parses `KEY=VALUE` headers from CLI flags and `OTEL_EXPORTER_OTLP_HEADERS`.
pub fn parse_otlp_headers(cli_headers: &[String]) -> Vec<(String, String)> {
    let mut out = Vec::new();
    if let Ok(env_hdrs) = std::env::var("OTEL_EXPORTER_OTLP_HEADERS") {
        for pair in env_hdrs.split(',') {
            if let Some((k, v)) = pair.split_once('=') {
                push_sanitized_header(&mut out, k, v);
            }
        }
    }
    for pair in cli_headers {
        if let Some((k, v)) = pair.split_once('=') {
            push_sanitized_header(&mut out, k, v);
        }
    }
    out
}

fn push_sanitized_header(out: &mut Vec<(String, String)>, k: &str, v: &str) {
    let key: String = k
        .trim()
        .chars()
        .filter(|c| !c.is_control() && *c != ':')
        .collect();
    let val: String = v.trim().chars().filter(|c| !c.is_control()).collect();
    if !key.is_empty() {
        out.push((key, val));
    }
}

fn now_unix_nanos_str() -> String {
    let nanos = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_nanos())
        .unwrap_or(0);
    nanos.to_string()
}

fn otlp_attr(key: &str, value: &str) -> Value {
    json!({
        "key": key,
        "value": { "stringValue": value }
    })
}

fn otlp_gauge(name: &str, unit: &str, data_points: Vec<Value>) -> Value {
    json!({
        "name": name,
        "unit": unit,
        "gauge": {
            "dataPoints": data_points
        }
    })
}

fn otlp_double_point(ts: &str, val: f64, attrs: Vec<Value>) -> Value {
    json!({
        "timeUnixNano": ts,
        "asDouble": val,
        "attributes": attrs
    })
}

/// Builds a spec-compliant OpenTelemetry `ExportMetricsServiceRequest` JSON payload from a scan envelope.
pub fn build_otlp_metrics_from_envelope(env: &EnrichedScanEnvelope) -> Value {
    let ts = now_unix_nanos_str();
    let svc_name = env
        .organization
        .service
        .as_deref()
        .or({
            if env.project.project_name.is_empty() {
                None
            } else {
                Some(env.project.project_name.as_str())
            }
        })
        .unwrap_or("ecoscan-project");

    let mut res_attrs = vec![
        otlp_attr("service.name", svc_name),
        otlp_attr("service.version", &env.report.version),
        otlp_attr("telemetry.sdk.name", "ecoscan"),
        otlp_attr("ecoscan.topology", env.project.topology.slug()),
    ];
    if let Some(ref org) = env.organization.org {
        res_attrs.push(otlp_attr("ecoscan.org", org));
    }
    if let Some(ref team) = env.organization.team {
        res_attrs.push(otlp_attr("ecoscan.team", team));
    }
    if let Some(ref env_name) = env.organization.environment {
        res_attrs.push(otlp_attr("deployment.environment", env_name));
    }

    let breakdown = env.report.eco_score_breakdown();
    let (mut crit, mut high, mut med, mut low) = (0usize, 0usize, 0usize, 0usize);
    for i in &env.report.issues {
        match i.severity {
            Severity::Critical => crit += 1,
            Severity::Major => high += 1,
            Severity::Minor => med += 1,
            Severity::Info => low += 1,
        }
    }

    let mut metrics = vec![
        otlp_gauge(
            "ecoscan.eco_score",
            "1",
            vec![otlp_double_point(
                &ts,
                env.report.eco_score,
                vec![otlp_attr("grade", &env.report.eco_grade)],
            )],
        ),
        otlp_gauge(
            "ecoscan.sqale.debt_ratio",
            "%",
            vec![otlp_double_point(
                &ts,
                breakdown.debt_ratio_pct,
                vec![otlp_attr("sqale_rating", &breakdown.sqale_rating)],
            )],
        ),
        otlp_gauge(
            "ecoscan.issues.count",
            "{issue}",
            vec![
                otlp_double_point(&ts, crit as f64, vec![otlp_attr("severity", "critical")]),
                otlp_double_point(&ts, high as f64, vec![otlp_attr("severity", "high")]),
                otlp_double_point(&ts, med as f64, vec![otlp_attr("severity", "medium")]),
                otlp_double_point(&ts, low as f64, vec![otlp_attr("severity", "low")]),
                otlp_double_point(
                    &ts,
                    env.report.issues.len() as f64,
                    vec![otlp_attr("severity", "total")],
                ),
            ],
        ),
        otlp_gauge(
            "ecoscan.remediation.effort",
            "min",
            vec![otlp_double_point(
                &ts,
                f64::from(env.report.total_remediation_minutes),
                vec![],
            )],
        ),
        otlp_gauge(
            "ecoscan.quality_gate.passed",
            "1",
            vec![otlp_double_point(
                &ts,
                if !env.quality_gate.configured || env.quality_gate.passed {
                    1.0
                } else {
                    0.0
                },
                vec![otlp_attr(
                    "configured",
                    if env.quality_gate.configured {
                        "true"
                    } else {
                        "false"
                    },
                )],
            )],
        ),
    ];

    if let Some(ref c) = env.carbon {
        let prof = [otlp_attr("profile", &c.profile.profile_name)];
        metrics.push(otlp_gauge(
            "ecoscan.energy.annual",
            "kWh/a",
            vec![otlp_double_point(
                &ts,
                c.baseline_total_kwh_year,
                prof.to_vec(),
            )],
        ));
        metrics.push(otlp_gauge(
            "ecoscan.energy.waste_annual",
            "kWh/a",
            vec![otlp_double_point(&ts, c.kwh_saved_year, prof.to_vec())],
        ));
        metrics.push(otlp_gauge(
            "ecoscan.carbon.co2_annual",
            "kg/a",
            vec![otlp_double_point(
                &ts,
                c.baseline_total_co2_kg_year,
                prof.to_vec(),
            )],
        ));
        metrics.push(otlp_gauge(
            "ecoscan.carbon.co2_savings_annual",
            "kg/a",
            vec![otlp_double_point(&ts, c.co2_saved_kg_year, prof.to_vec())],
        ));
        metrics.push(otlp_gauge(
            "ecoscan.carbon.sci",
            "g/1k_req",
            vec![otlp_double_point(
                &ts,
                c.baseline_sci_g_per_1k_req,
                prof.to_vec(),
            )],
        ));
    }

    json!({
        "resourceMetrics": [{
            "resource": { "attributes": res_attrs },
            "scopeMetrics": [{
                "scope": { "name": "ecoscan.sustainability", "version": env!("CARGO_PKG_VERSION") },
                "metrics": metrics
            }]
        }]
    })
}

/// Builds an OTLP/HTTP JSON metrics payload aggregating fleet scans exported from SQLite.
pub fn build_otlp_metrics_from_dashboard(payload: &DashboardExportPayload) -> Value {
    let ts = now_unix_nanos_str();
    let mut resource_metrics = Vec::new();
    for scan in payload.scans.iter().take(50) {
        let mut res_attrs = vec![
            otlp_attr(
                "service.name",
                scan.service_name.as_deref().unwrap_or(&scan.project_name),
            ),
            otlp_attr("ecoscan.project", &scan.project_name),
            otlp_attr("telemetry.sdk.name", "ecoscan"),
        ];
        if let Some(ref org) = scan.org_name {
            res_attrs.push(otlp_attr("ecoscan.org", org));
        }
        if let Some(ref team) = scan.team_name {
            res_attrs.push(otlp_attr("ecoscan.team", team));
        }
        let mut metrics = vec![
            otlp_gauge(
                "ecoscan.eco_score",
                "1",
                vec![otlp_double_point(&ts, scan.eco_score, vec![])],
            ),
            otlp_gauge(
                "ecoscan.issues.count",
                "{issue}",
                vec![otlp_double_point(&ts, scan.total_issues as f64, vec![])],
            ),
        ];
        if let Some(kwh) = scan.est_kwh_year {
            metrics.push(otlp_gauge(
                "ecoscan.energy.annual",
                "kWh/a",
                vec![otlp_double_point(&ts, kwh, vec![])],
            ));
        }
        if let Some(co2) = scan.est_co2_kg_year {
            metrics.push(otlp_gauge(
                "ecoscan.carbon.co2_annual",
                "kg/a",
                vec![otlp_double_point(&ts, co2, vec![])],
            ));
        }
        resource_metrics.push(json!({
            "resource": { "attributes": res_attrs },
            "scopeMetrics": [{
                "scope": { "name": "ecoscan.sustainability", "version": env!("CARGO_PKG_VERSION") },
                "metrics": metrics
            }]
        }));
    }
    json!({ "resourceMetrics": resource_metrics })
}

/// Executes an HTTP/1.1 `POST` OTLP metrics exchange over any bidirectional byte stream.
pub fn push_otlp_http_exchange<S: Read + Write>(
    stream: &mut S,
    endpoint: &str,
    host_port: &str,
    path: &str,
    headers: &[(String, String)],
    body: &str,
) -> Result<u16> {
    let mut req = format!(
        "POST {path} HTTP/1.1\r\nHost: {host_port}\r\nContent-Type: application/json\r\nContent-Length: {}\r\nConnection: close\r\n",
        body.len()
    );
    for (k, v) in headers {
        req.push_str(&format!("{k}: {v}\r\n"));
    }
    req.push_str("\r\n");
    stream.write_all(req.as_bytes())?;
    stream.write_all(body.as_bytes())?;
    stream.flush()?;

    let mut resp_buf = String::new();
    stream.read_to_string(&mut resp_buf)?;
    let status_line = resp_buf.lines().next().unwrap_or("");
    let status_code = status_line
        .split_whitespace()
        .nth(1)
        .and_then(|s| s.parse::<u16>().ok())
        .unwrap_or(0);
    if !(200..300).contains(&status_code) {
        anyhow::bail!("OTLP push to {endpoint} returned HTTP {status_code} ({status_line})");
    }
    Ok(status_code)
}

/// Pushes an OTLP JSON metrics payload via HTTP/1.1 (`std::net::TcpStream`) or native hybrid HTTPS.
pub fn push_otlp_metrics(
    endpoint: &str,
    headers: &[(String, String)],
    payload: &Value,
) -> Result<u16> {
    let body = serde_json::to_string(payload)?;
    if let Some(rest) = endpoint.strip_prefix("http://") {
        let (host_port, path) = match rest.split_once('/') {
            Some((hp, p)) => (hp, format!("/{p}")),
            None => (rest, "/v1/metrics".to_string()),
        };
        let connect_target = if host_port.contains(':') {
            host_port.to_string()
        } else {
            format!("{host_port}:4318")
        };
        let addr = connect_target
            .to_socket_addrs()
            .with_context(|| format!("Failed to resolve OTLP host `{connect_target}`"))?
            .next()
            .with_context(|| format!("No resolved IP for `{connect_target}`"))?;

        anyhow::ensure!(
            addr.ip().is_loopback() && headers.is_empty(),
            "Only anonymous loopback test collectors may use HTTP"
        );
        let timeout = Duration::from_secs(5);
        let mut stream = TcpStream::connect_timeout(&addr, timeout)
            .with_context(|| format!("Failed to connect to OTLP endpoint {endpoint}"))?;
        let _ = stream.set_read_timeout(Some(timeout));
        let _ = stream.set_write_timeout(Some(timeout));

        push_otlp_http_exchange(&mut stream, endpoint, host_port, &path, headers, &body)
    } else if endpoint.starts_with("https://") {
        let ca = std::env::var_os("ECOSCAN_OTLP_CA_CERT").map(std::path::PathBuf::from);
        let client = crate::api_client::secure_client(ca.as_deref())?;
        let mut request = client
            .post(endpoint)
            .header("Content-Type", "application/json");
        for (name, value) in headers {
            request = request.header(name, value);
        }
        let response = request.body(body).send()?.error_for_status()?;
        anyhow::ensure!(response.status().is_success(), "Unexpected OTLP response");
        Ok(response.status().as_u16())
    } else {
        anyhow::bail!("Unsupported OTLP URL `{endpoint}` (expected http:// or https://)");
    }
}

/// Parses CodeCarbon `emissions.csv` rows into normalized `TelemetrySample` entries.
pub fn parse_codecarbon_csv(raw: &str, recorded_at: &str) -> Vec<TelemetrySample> {
    let mut lines = raw.lines();
    let Some(header_line) = lines.next() else {
        return Vec::new();
    };
    let headers: Vec<&str> = header_line.split(',').map(|h| h.trim()).collect();
    let col_idx = |name: &str| headers.iter().position(|&h| h.eq_ignore_ascii_case(name));

    let project_col = col_idx("project_name");
    let ts_col = col_idx("timestamp");
    let energy_col = col_idx("energy_consumed");
    let co2_col = col_idx("emissions");
    let cpu_power_col = col_idx("cpu_power");
    let ram_power_col = col_idx("ram_power");
    let gpu_power_col = col_idx("gpu_power");
    let region_col = col_idx("region");

    let mut samples = Vec::new();
    for line in lines {
        let trimmed = line.trim();
        if trimmed.is_empty() {
            continue;
        }
        let cols: Vec<&str> = trimmed.split(',').map(|c| c.trim()).collect();
        let get_f64 = |idx: Option<usize>| -> Option<f64> {
            idx.and_then(|i| cols.get(i))
                .and_then(|s| s.parse::<f64>().ok())
        };
        let get_str = |idx: Option<usize>| -> Option<String> {
            idx.and_then(|i| cols.get(i))
                .map(|s| s.trim_matches('"').to_string())
                .filter(|s| !s.is_empty())
        };

        let co2_kg = get_f64(co2_col);
        samples.push(TelemetrySample {
            scan_id: None,
            project_id: None,
            provider: TelemetrySourceKind::CodeCarbon,
            recorded_at: get_str(ts_col).unwrap_or_else(|| recorded_at.to_string()),
            node_or_host: get_str(region_col).unwrap_or_else(|| "codecarbon-host".to_string()),
            workload_name: get_str(project_col),
            cpu_watts: get_f64(cpu_power_col),
            ram_watts: get_f64(ram_power_col),
            gpu_watts: get_f64(gpu_power_col),
            total_kwh: get_f64(energy_col),
            carbon_intensity_g_kwh: None,
            measured_co2_g: co2_kg.map(|kg| kg * 1000.0),
            metadata_json: "{\"source\":\"codecarbon-csv\"}".to_string(),
        });
    }
    samples
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_prometheus_and_codecarbon_telemetry_cleanly() {
        let prom = "# HELP scaph_host_power_microwatts Host power\nscaph_process_power_watts{exe=\"ecoscan\"} 14.5\n";
        let samples = parse_prometheus_watt_lines(
            prom,
            TelemetrySourceKind::Scaphandre,
            "2026-12-12T18:30:00Z",
        );
        assert_eq!(samples.len(), 1);
        assert_eq!(samples[0].cpu_watts, Some(14.5));
        assert_eq!(samples[0].provider, TelemetrySourceKind::Scaphandre);

        let csv = "timestamp,project_name,duration,emissions,cpu_power,gpu_power,ram_power,energy_consumed,region\n2026-12-12T18:40:00Z,train-llm,120.0,0.015,45.2,120.0,6.1,0.042,eu-west-3\n";
        let cc_samples = parse_codecarbon_csv(csv, "2026-12-12T18:40:00Z");
        assert_eq!(cc_samples.len(), 1);
        assert_eq!(cc_samples[0].provider, TelemetrySourceKind::CodeCarbon);
        assert_eq!(cc_samples[0].workload_name.as_deref(), Some("train-llm"));
        assert_eq!(cc_samples[0].cpu_watts, Some(45.2));
        assert_eq!(cc_samples[0].gpu_watts, Some(120.0));
        assert_eq!(cc_samples[0].measured_co2_g, Some(15.0));

        let cal = compute_calibration_report(&cc_samples, Some(2000.0)).unwrap();
        assert_eq!(cal.sample_count, 1);
        assert!(cal.mean_measured_watts > 150.0);
        assert!(cal.variance_ratio.is_some());

        let env = EnrichedScanEnvelope {
            report: ScanReport {
                coverage: Default::default(),
                version: "0.0.1".to_string(),
                root: std::path::PathBuf::from("."),
                files_scanned: 3,
                lines_scanned: 100,
                duration_ms: 4,
                eco_score: 91.5,
                eco_grade: "A".to_string(),
                total_remediation_minutes: 10,
                issues: vec![],
            },
            organization: OrgMetadata::default(),
            project: ProjectProfile::default(),
            quality_gate: QualityGateResult::default(),
            carbon: None,
            history: None,
        };
        let otlp = build_otlp_metrics_from_envelope(&env);
        assert!(otlp.get("resourceMetrics").is_some());
        assert_eq!(
            resolve_otlp_endpoint(Some("http://127.0.0.1:4318")).as_deref(),
            Some("http://127.0.0.1:4318/v1/metrics")
        );
    }

    #[test]
    fn otlp_http_exchange_formats_wire_request_and_validates_status() {
        struct MockStream {
            written: Vec<u8>,
            reply: std::io::Cursor<Vec<u8>>,
        }
        impl Read for MockStream {
            fn read(&mut self, buf: &mut [u8]) -> std::io::Result<usize> {
                self.reply.read(buf)
            }
        }
        impl Write for MockStream {
            fn write(&mut self, buf: &[u8]) -> std::io::Result<usize> {
                self.written.extend_from_slice(buf);
                Ok(buf.len())
            }
            fn flush(&mut self) -> std::io::Result<()> {
                Ok(())
            }
        }

        let headers = parse_otlp_headers(&["Authorization=Bearer t123\r\nX-Evil".to_string()]);
        assert_eq!(headers.len(), 1);
        assert_eq!(headers[0].0, "Authorization");

        let mut ok_stream = MockStream {
            written: Vec::new(),
            reply: std::io::Cursor::new(b"HTTP/1.1 200 OK\r\nContent-Length: 2\r\n\r\n{}".to_vec()),
        };
        let code = push_otlp_http_exchange(
            &mut ok_stream,
            "http://otel:4318/v1/metrics",
            "otel:4318",
            "/v1/metrics",
            &headers,
            "{\"resourceMetrics\":[]}",
        )
        .unwrap();
        assert_eq!(code, 200);
        let wire = String::from_utf8_lossy(&ok_stream.written);
        assert!(wire.starts_with("POST /v1/metrics HTTP/1.1\r\nHost: otel:4318\r\n"));
        assert!(wire.contains("Authorization: Bearer t123X-Evil\r\n"));
        assert!(wire.ends_with("\r\n\r\n{\"resourceMetrics\":[]}"));

        let mut err_stream = MockStream {
            written: Vec::new(),
            reply: std::io::Cursor::new(b"HTTP/1.1 502 Bad Gateway\r\n\r\n".to_vec()),
        };
        assert!(push_otlp_http_exchange(
            &mut err_stream,
            "http://otel:4318/v1/metrics",
            "otel:4318",
            "/v1/metrics",
            &[],
            "{}",
        )
        .is_err());
    }
}
