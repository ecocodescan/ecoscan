//! Native TLS 1.3 client uploading scan telemetry
//! from `ecoscan-cli` directly to `ecoscan-api` (`POST /api/v1/scans`).

use crate::model::{RepoTopology, Severity};
use crate::telemetry::EnrichedScanEnvelope;
use anyhow::{Context, Result};
use rustls::pki_types::pem::PemObject;
use serde::{Deserialize, Serialize};
use std::path::Path;
use std::time::Duration;

/// Finding DTO matching `ecoscan-api` `IngestFindingInput` OpenAPI 3.1.0 schema.
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct ApiFindingInput {
    #[serde(skip_serializing_if = "Option::is_none")]
    pub fingerprint: Option<String>,
    pub rule_id: String,
    pub rule_name: String,
    pub severity: String,
    pub file_path: String,
    pub line: usize,
    pub column: usize,
    pub suggested_fix: String,
    pub remediation_minutes: u32,
}

/// Scan upload payload matching `ecoscan-api` `IngestScanRequest` OpenAPI 3.1.0 schema.
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct ApiIngestScanPayload {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub scan_scope: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub rule_pack_version: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub rule_ids: Option<Vec<String>>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub cloud_provider: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub boundary: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub intensity_source: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub observed_at: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub coverage_percentage: Option<f64>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub ruleset_version: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub default_branch: Option<String>,
    pub scan_id: String,
    pub methodology_version: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub carbon_model: Option<serde_json::Value>,
    pub organization: String,
    pub team: String,
    pub repository: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub repository_url: Option<String>,
    pub language: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub secondary_language: Option<String>,
    pub repo_type: String,
    pub git_branch: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub git_commit: Option<String>,
    pub gcp_region: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub gcp_machine_type: Option<String>,
    pub ecoscan_version: String,
    pub duration_ms: u64,
    pub files_scanned: usize,
    pub lines_scanned: usize,
    pub eco_score: f64,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub total_energy_kwh: Option<i64>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub avoidable_waste_kwh: Option<i64>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub co2_kg_yr: Option<f64>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub sci_g_per_1k_req: Option<f64>,
    pub findings: Vec<ApiFindingInput>,
}

/// Resolves `--api-url` flag or `ECOSCAN_API_URL` environment variable.
pub fn resolve_api_url(cli_url: Option<&str>) -> Option<String> {
    cli_url
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .map(ToString::to_string)
        .or_else(|| {
            std::env::var("ECOSCAN_API_URL")
                .ok()
                .map(|s| s.trim().to_string())
                .filter(|s| !s.is_empty())
        })
        .map(|u| u.trim_end_matches('/').to_string())
}

/// Resolves `--api-token` flag or `ECOSCAN_API_TOKEN` / `ECOSCAN_INGEST_API_KEY` env vars.
pub fn resolve_api_token(cli_token: Option<&str>) -> Option<String> {
    cli_token
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .map(ToString::to_string)
        .or_else(|| {
            std::env::var("ECOSCAN_API_TOKEN")
                .ok()
                .map(|s| s.trim().to_string())
                .filter(|s| !s.is_empty())
        })
        .or_else(|| {
            std::env::var("ECOSCAN_INGEST_API_KEY")
                .ok()
                .map(|s| s.trim().to_string())
                .filter(|s| !s.is_empty())
        })
}

/// Sanitizes and bounds a single-line API text field so CLI payloads never violate OpenAPI lengths.
fn bound_api_text(raw: &str, max_chars: usize, fallback: &str) -> String {
    let cleaned: String = raw
        .chars()
        .filter(|c| !c.is_control() || matches!(c, '\n' | '\r' | '\t'))
        .collect();
    let trimmed = cleaned.trim();
    let src = if trimmed.is_empty() {
        fallback
    } else {
        trimmed
    };
    src.chars().take(max_chars).collect()
}

/// Maps an [`EnrichedScanEnvelope`] into the camelCase `IngestScanRequest` DTO for `ecoscan-api`.
pub fn build_ingest_scan_payload(env: &EnrichedScanEnvelope) -> ApiIngestScanPayload {
    let organization = env
        .organization
        .org
        .as_deref()
        .filter(|s| !s.trim().is_empty())
        .unwrap_or("acme")
        .to_string();
    let team = env
        .organization
        .team
        .as_deref()
        .filter(|s| !s.trim().is_empty())
        .unwrap_or("Platform Engineering")
        .to_string();

    let repo_base = env
        .project
        .repo_name
        .as_deref()
        .or(env.organization.service.as_deref())
        .filter(|s| !s.trim().is_empty())
        .unwrap_or(env.project.project_name.as_str());
    let repository = if repo_base.contains('/') {
        repo_base.to_string()
    } else {
        format!("{organization}/{repo_base}")
    };

    let primary_lang = env
        .project
        .languages
        .first()
        .map(String::as_str)
        .unwrap_or("Unknown")
        .to_string();
    let secondary_language = env.project.languages.get(1).cloned();

    let repo_type = match env.project.topology {
        RepoTopology::Monorepo | RepoTopology::PolyglotMultiModule => "Monorepo",
        RepoTopology::SingleRepo => "Single Repo",
    }
    .to_string();

    let gcp_region = env
        .carbon
        .as_ref()
        .map(|c| {
            c.profile
                .profile_name
                .strip_prefix("gcp-")
                .unwrap_or(&c.profile.profile_name)
                .to_string()
        })
        .unwrap_or_else(|| "unspecified".to_string());

    let findings = env
        .report
        .issues
        .iter()
        .map(|issue| {
            let sev = match issue.severity {
                Severity::Critical => "CRITICAL",
                Severity::Major => "HIGH",
                Severity::Minor => "MEDIUM",
                Severity::Info => "LOW",
            };
            ApiFindingInput {
                fingerprint: Some(crate::cache::sha256_hex(
                    format!(
                        "{}\0{}\0{}",
                        issue.rule_id,
                        relative_path(&issue.file, &env.report.root),
                        issue.snippet.trim()
                    )
                    .as_bytes(),
                )),
                rule_id: bound_api_text(&issue.rule_id, 64, "ECOSCAN-RULE"),
                rule_name: bound_api_text(&issue.title, 240, "Sustainability Finding"),
                severity: sev.to_string(),
                file_path: bound_api_text(
                    &relative_path(&issue.file, &env.report.root),
                    512,
                    "unknown",
                ),
                line: issue.line.max(1),
                column: issue.column.max(1),
                suggested_fix: bound_api_text(
                    &issue.recommendation,
                    512,
                    "Review and refactor per Ecoscan green coding guideline",
                ),
                remediation_minutes: issue.remediation_minutes,
            }
        })
        .collect();

    ApiIngestScanPayload {
        scan_scope: None,
        rule_pack_version: None,
        rule_ids: None,
        cloud_provider: env
            .carbon
            .as_ref()
            .and_then(|c| c.profile.profile_name.split('-').next())
            .filter(|p| matches!(*p, "gcp" | "aws" | "azure"))
            .map(str::to_owned),
        boundary: env.carbon.as_ref().map(|_| {
            "ecoscan-annual-2: compute, allocated hardware and network electricity".to_string()
        }),
        intensity_source: env.carbon.as_ref().map(|c| {
            bound_api_text(
                c.profile
                    .grid_source
                    .as_deref()
                    .unwrap_or("deployment profile"),
                160,
                "deployment profile",
            )
        }),
        observed_at: Some(
            env.history
                .as_ref()
                .map(|h| h.current_started_at.clone())
                .unwrap_or_else(|| chrono::Utc::now().to_rfc3339()),
        ),
        coverage_percentage: Some(env.report.coverage.percent),
        ruleset_version: Some(env.report.version.clone()),
        default_branch: std::env::var("ECOSCAN_DEFAULT_BRANCH")
            .ok()
            .filter(|b| !b.trim().is_empty()),
        scan_id: env
            .history
            .as_ref()
            .and_then(|h| uuid::Uuid::parse_str(&h.scan_uuid).ok())
            .unwrap_or_else(uuid::Uuid::new_v4)
            .to_string(),
        methodology_version: "ecoscan-1".to_owned(),
        carbon_model: env.carbon.as_ref().map(|c| {
            serde_json::json!({
                "profile": c.profile.profile_name, "pue": c.profile.pue,
                "annualRequests": c.profile.monthly_requests*12.0,
                "energyKwh": c.baseline_total_kwh_year,
                "avoidableKwh": c.kwh_saved_year,
                "operationalKwh": c.baseline_operational_kwh_year,
                "operationalKg": c.baseline_operational_co2_kg_year,
                "embodiedKg": c.baseline_embodied_co2_kg_year,
                "gridGPerKwh": c.profile.carbon_intensity_g_kwh
            })
        }),
        organization,
        team,
        repository,
        repository_url: None,
        language: primary_lang,
        secondary_language,
        repo_type,
        git_branch: env
            .project
            .git_branch
            .clone()
            .unwrap_or_else(|| "main".to_string()),
        git_commit: env.project.git_commit.clone(),
        gcp_region,
        gcp_machine_type: env
            .carbon
            .as_ref()
            .and_then(|c| c.profile.instance_type.clone()),
        ecoscan_version: env.report.version.clone(),
        duration_ms: env.report.duration_ms,
        files_scanned: env.report.files_scanned,
        lines_scanned: env.report.lines_scanned,
        eco_score: env.report.eco_score.clamp(0.0, 100.0),
        total_energy_kwh: env
            .carbon
            .as_ref()
            .map(|c| c.baseline_total_kwh_year.round().max(0.0) as i64),
        avoidable_waste_kwh: env
            .carbon
            .as_ref()
            .map(|c| c.kwh_saved_year.round().max(0.0) as i64),
        co2_kg_yr: env.carbon.as_ref().map(|c| c.baseline_total_co2_kg_year),
        sci_g_per_1k_req: env.carbon.as_ref().map(|c| c.baseline_sci_g_per_1k_req),
        findings,
    }
}

/// Resolves `--api-ca-cert` or `ECOSCAN_API_CA_CERT` environment variable.
pub fn resolve_api_ca_cert(cli_ca: Option<&Path>) -> Option<std::path::PathBuf> {
    cli_ca.map(Path::to_path_buf).or_else(|| {
        std::env::var("ECOSCAN_API_CA_CERT")
            .ok()
            .map(|s| s.trim().to_string())
            .filter(|s| !s.is_empty())
            .map(std::path::PathBuf::from)
    })
}

/// Returns true when the token matches a 3-segment compact JWS (`header.payload.signature`).
fn is_compact_jwt(token: &str) -> bool {
    let mut parts = token.split('.');
    parts.next().is_some_and(|p| !p.is_empty())
        && parts.next().is_some_and(|p| !p.is_empty())
        && parts.next().is_some_and(|p| !p.is_empty())
        && parts.next().is_none()
}

fn relative_path(file: &Path, root: &Path) -> String {
    let relative = file.strip_prefix(root).unwrap_or(file);
    if relative.is_absolute()
        || relative
            .components()
            .any(|p| matches!(p, std::path::Component::ParentDir))
    {
        return "redacted".into();
    }
    relative.to_string_lossy().replace('\\', "/")
}

pub(crate) fn secure_client(ca: Option<&Path>) -> Result<reqwest::blocking::Client> {
    transport(ca, reqwest::redirect::Policy::none())
}

/// Only public release assets may redirect. No application credentials are attached.
pub(crate) fn release_client() -> Result<reqwest::blocking::Client> {
    transport(None, reqwest::redirect::Policy::limited(5))
}

fn transport(
    ca: Option<&Path>,
    redirects: reqwest::redirect::Policy,
) -> Result<reqwest::blocking::Client> {
    let mut provider = rustls::crypto::aws_lc_rs::default_provider();
    provider.kx_groups = vec![rustls::crypto::aws_lc_rs::kx_group::X25519MLKEM768];
    let mut roots = rustls::RootCertStore::empty();
    if let Some(path) = ca {
        for cert in rustls::pki_types::CertificateDer::pem_file_iter(path)? {
            roots.add(cert?)?;
        }
        anyhow::ensure!(!roots.is_empty(), "CA certificate file is empty");
    } else {
        roots.extend(webpki_roots::TLS_SERVER_ROOTS.iter().cloned());
    }
    let tls = rustls::ClientConfig::builder_with_provider(std::sync::Arc::new(provider))
        .with_protocol_versions(&[&rustls::version::TLS13])?
        .with_root_certificates(roots)
        .with_no_client_auth();
    Ok(reqwest::blocking::Client::builder()
        .tls_backend_preconfigured(tls)
        .https_only(true)
        .redirect(redirects)
        .connect_timeout(Duration::from_secs(5))
        .timeout(Duration::from_secs(30))
        .build()?)
}

/// Retry the identical envelope and delivery ID. Never retry validation or authorization errors.
pub fn push_scan_to_api(
    base_url: &str,
    token: Option<&str>,
    ca_cert: Option<&Path>,
    env: &EnrichedScanEnvelope,
) -> Result<u16> {
    anyhow::ensure!(
        env.report.files_scanned > 0 && env.report.coverage.scope == "full",
        "Only full scans can publish"
    );
    publish_payload(base_url, token, ca_cert, &build_ingest_scan_payload(env))
}

pub fn publish_payload(
    base_url: &str,
    token: Option<&str>,
    ca_cert: Option<&Path>,
    payload: &ApiIngestScanPayload,
) -> Result<u16> {
    anyhow::ensure!(
        base_url.starts_with("https://"),
        "Scan delivery requires HTTPS"
    );
    anyhow::ensure!(
        payload.findings.len() <= 10_000,
        "More than 10,000 findings. Refusing to publish a partial scan"
    );
    let body = serde_json::to_vec(&payload)?;
    anyhow::ensure!(
        body.len() <= 16 * 1024 * 1024,
        "Scan exceeds the 16 MiB upload limit"
    );
    deliver(base_url, token, ca_cert, &payload.scan_id, body)
}

#[derive(Debug)]
pub struct TransientDelivery;
impl std::fmt::Display for TransientDelivery {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str("Transient scan delivery failure")
    }
}
impl std::error::Error for TransientDelivery {}

pub(crate) fn deliver(
    base_url: &str,
    token: Option<&str>,
    ca_cert: Option<&Path>,
    id: &str,
    body: Vec<u8>,
) -> Result<u16> {
    Ok(send(base_url, token, ca_cert, id, body, "scans")?
        .status()
        .as_u16())
}

pub fn record_measurement(body: &serde_json::Value) -> Result<serde_json::Value> {
    let base = resolve_api_url(None).context("Set ECOSCAN_API_URL")?;
    let token = resolve_api_token(None).context("Set ECOSCAN_API_TOKEN")?;
    let id = body["sourceId"].as_str().context("Missing source ID")?;
    let response = send(
        &base,
        Some(&token),
        None,
        id,
        serde_json::to_vec(body)?,
        "measurements",
    )?;
    Ok(serde_json::from_slice(&response.bytes()?)?)
}

pub fn enqueue(
    base_url: &str,
    token: Option<&str>,
    ca_cert: Option<&Path>,
    payload: &ApiIngestScanPayload,
) -> Result<uuid::Uuid> {
    anyhow::ensure!(payload.findings.len() <= 10000, "Too many findings");
    let response = send(
        base_url,
        token,
        ca_cert,
        &payload.scan_id,
        serde_json::to_vec(payload)?,
        "scan-jobs",
    )?;
    let receipt: serde_json::Value = serde_json::from_slice(&response.bytes()?)?;
    Ok(uuid::Uuid::parse_str(
        receipt["jobId"].as_str().context("Missing job ID")?,
    )?)
}

fn send(
    base_url: &str,
    token: Option<&str>,
    ca_cert: Option<&Path>,
    id: &str,
    body: Vec<u8>,
    route: &str,
) -> Result<reqwest::blocking::Response> {
    let url = reqwest::Url::parse(base_url)?;
    anyhow::ensure!(
        url.scheme() == "https"
            && url.username().is_empty()
            && url.password().is_none()
            && url.query().is_none()
            && url.fragment().is_none(),
        "Use an HTTPS API base URL without credentials or query"
    );
    anyhow::ensure!(body.len() <= 16 * 1024 * 1024, "Oversized queued scan");
    let client = secure_client(resolve_api_ca_cert(ca_cert).as_deref())?;
    let endpoint = format!("{}/api/v1/{route}", base_url.trim_end_matches('/'));
    for attempt in 0..3 {
        let mut request = client
            .post(&endpoint)
            .header("Content-Type", "application/json")
            .header("Idempotency-Key", id)
            .body(body.clone());
        if let Some(value) = token {
            request = if is_compact_jwt(value) {
                request.bearer_auth(value)
            } else {
                request.header("X-Ecoscan-Api-Key", value)
            };
        }
        match request.send() {
            Ok(r) if r.status().is_success() => return Ok(r),
            Ok(r) if !matches!(r.status().as_u16(), 408 | 429 | 500 | 502..=504) => {
                anyhow::bail!("Scan upload failed with HTTP {}", r.status())
            }
            Err(e) if e.is_builder() => return Err(e.without_url()).context("Invalid request"),
            Ok(r) if attempt == 2 => {
                return Err(TransientDelivery).context(format!("HTTP {}", r.status()))
            }
            Err(e) if attempt == 2 => {
                return Err(TransientDelivery).context(e.without_url().to_string())
            }
            _ => std::thread::sleep(Duration::from_millis(
                (300 << attempt) + u64::from(uuid::Uuid::new_v4().as_bytes()[0]),
            )),
        }
    }
    anyhow::bail!("Upload retries exhausted")
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::model::{
        Issue, IssueCategory, Language, OrgMetadata, ProjectProfile, QualityGateResult, RuleSource,
        RuleStatus, ScanReport,
    };
    use std::path::PathBuf;

    #[test]
    fn keeps_machine_paths_out_of_telemetry() {
        assert_eq!(
            relative_path(Path::new("/work/a/src/a.rs"), Path::new("/work/a")),
            "src/a.rs"
        );
        assert_eq!(
            relative_path(Path::new("../other"), Path::new(".")),
            "redacted"
        );
    }

    #[test]
    fn builds_ingest_scan_payload_matching_api_oas_contract() {
        let env = EnrichedScanEnvelope {
            measurement: None,
            report: ScanReport {
                coverage: Default::default(),
                version: "0.0.1".to_string(),
                root: PathBuf::from("."),
                files_scanned: 12,
                lines_scanned: 900,
                duration_ms: 42,
                eco_score: 88.5,
                eco_grade: "A".to_string(),
                total_remediation_minutes: 15,
                issues: vec![Issue {
                    rule_id: "CALLGRAPH-N1".to_string(),
                    creedengo_id: "CALLGRAPH-N1".to_string(),
                    title: "N+1 Query Inside Request Loop".to_string(),
                    source: RuleSource::CastHighlight,
                    category: IssueCategory::DatabaseSql,
                    status: RuleStatus::Approved,
                    severity: Severity::Major,
                    language: Language::Rust,
                    file: PathBuf::from("src/repo.rs"),
                    line: 25,
                    column: 9,
                    end_column: 30,
                    snippet: "db.query(...)".to_string(),
                    message: "N+1 query".to_string(),
                    impact: "High energy".to_string(),
                    recommendation: "Batch with ANY($1)".to_string(),
                    remediation_cost: "15m".to_string(),
                    remediation_minutes: 15,
                    tags: vec![],
                    pr_number: None,
                    source_ref: String::new(),
                }],
            },
            organization: OrgMetadata {
                org: Some("hsbc".to_string()),
                team: Some("Core Payments".to_string()),
                service: Some("swift-gateway".to_string()),
                environment: Some("prod".to_string()),
            },
            project: ProjectProfile {
                project_name: "swift-gateway".to_string(),
                languages: vec!["Rust".to_string(), "SQL".to_string()],
                git_branch: Some("main".to_string()),
                git_commit: Some("a1b2c3d".to_string()),
                ..Default::default()
            },
            quality_gate: QualityGateResult::default(),
            carbon: None,
            history: None,
        };

        let payload = build_ingest_scan_payload(&env);
        assert_eq!(payload.organization, "hsbc");
        assert_eq!(payload.team, "Core Payments");
        assert_eq!(payload.repository, "hsbc/swift-gateway");
        assert_eq!(payload.findings.len(), 1);
        assert_eq!(payload.findings[0].severity, "HIGH");
        let fingerprint = payload.findings[0].fingerprint.as_deref().unwrap();
        assert_eq!(fingerprint.len(), 64);
        let mut moved = env;
        moved.report.issues[0].line += 5;
        assert_eq!(
            build_ingest_scan_payload(&moved).findings[0]
                .fingerprint
                .as_deref(),
            Some(fingerprint)
        );
        moved.report.issues[0].snippet = "different expression".into();
        assert_ne!(
            build_ingest_scan_payload(&moved).findings[0]
                .fingerprint
                .as_deref(),
            Some(fingerprint)
        );
        assert!(
            chrono::DateTime::parse_from_rfc3339(payload.observed_at.as_deref().unwrap()).is_ok()
        );
        let val = serde_json::to_value(&payload).unwrap();
        assert!(val.get("ecoScore").is_some());
        assert!(val.get("gcpRegion").is_some());
        assert!(is_compact_jwt("eyJ.abc.xyz"));
        assert!(!is_compact_jwt("ecoscan.ci.key.extra"));
        assert!(!is_compact_jwt("ecoscan-ingest-key"));
    }
}
