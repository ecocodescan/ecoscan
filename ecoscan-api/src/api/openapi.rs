//! OpenAPI 3.1.0 specification builder derived directly from live Rust DTOs and Axum handlers.
//!
//! Ensures zero specification drift between implementation, Pact Bi-Directional Contract
//! Testing, and Schemathesis OpenAPI 3.1 fuzz verification.

use crate::api::handlers::{
    audit, auth, gcp, health, leaderboard, overview, repositories, scans, teams,
};
use crate::domain::gcp_carbon::{GcpRegionProfile, GcpRegionsResponse};
use crate::domain::models::{
    ApiKeyCreateRequest, ApiKeyCreatedResponse, ApiKeySummary, ApiKeysResponse, AuditEventRecord,
    AuditEventsResponse, AuthCredentials, BatchScanRequest, BatchScanResponse, CarbonModel,
    DirectoryTotals, EcoGrade, GateConditionF64, GateConditionI64, GcpPubSubMessage,
    GcpPubSubPushRequest, HealthResponse, IngestFindingInput, IngestScanRequest, LogoutResponse,
    MetricTimeSeries, MultiMetricTrends, OffendingFile, OffendingRule, OverviewSummary,
    PubSubAckResponse, QualityGatePolicy, QualityGateStatus, RealWorldImpact, RefreshTokenRequest,
    RegisterPayload, RepoReference, RepoType, RepositoriesResponse, RepositoryRecord,
    ScanComparison, ScanRecordSummary, ScansListResponse, SessionRecord, SessionsResponse,
    SeverityBreakdown, SeverityLevel, SustainabilityFinding, TeamDetailResponse, TeamMember,
    TeamMutationPayload, TeamSummary, TeamsResponse, UserSession,
};
use crate::error::ErrorResponse;
use axum::http::{header, StatusCode};
use axum::response::IntoResponse;
use serde_json::Value;
use utoipa::openapi::security::{ApiKey, ApiKeyValue, HttpAuthScheme, HttpBuilder, SecurityScheme};
use utoipa::{Modify, OpenApi};

struct SecurityAddon;

impl Modify for SecurityAddon {
    fn modify(&self, openapi: &mut utoipa::openapi::OpenApi) {
        let components = openapi
            .components
            .get_or_insert_with(utoipa::openapi::Components::new);
        components.add_security_scheme(
            "BearerAuth",
            SecurityScheme::Http(
                HttpBuilder::new()
                    .scheme(HttpAuthScheme::Bearer)
                    .bearer_format("JWT")
                    .description(Some(
                        "Enterprise HS256 Bearer JWT with active DB session tracking (`sid`, `jti`)",
                    ))
                    .build(),
            ),
        );
        components.add_security_scheme(
            "ApiKeyAuth",
            SecurityScheme::ApiKey(ApiKey::Header(ApiKeyValue::with_description(
                "X-Ecoscan-Api-Key",
                "Scoped SHA-256 CI/CD service-account API key for automated scan ingestion",
            ))),
        );
    }
}

#[derive(OpenApi)]
#[openapi(
    info(
        title = "Ecoscan Enterprise Sustainability Telemetry API",
        version = "1.0.0",
        description = "Ecoscan metadata, observed daily history and modeled SCI. Bearer JWT for users and write-only keys for CI. TLS 1.3 with hybrid X25519MLKEM768 and PostgreSQL 19.",
        license(name = "GPL-3.0-or-later")
    ),
    servers(
        (url = "https://localhost:8444", description = "Unified Compose Strict TLS 1.3 + PQC API server"),
        (url = "https://localhost:8443", description = "Standalone Strict TLS 1.3 + Post-Quantum (X25519MLKEM768) API server"),
        (url = "https://ecoscan-api:8443", description = "Container internal HTTPS network")
    ),
    paths(
        health::health,
        health::healthz,
        health::readyz,
        overview::get_overview,
        teams::list_teams,
        teams::create_team,
        teams::get_team_detail,
        teams::update_team,
        repositories::list_repositories,
        repositories::lookup_repository,
        leaderboard::get_leaderboard,
        auth::manage_account, auth::recover_password,auth::login,
        auth::register,
        auth::refresh,
        auth::logout,
        auth::me,
        auth::list_sessions,
        auth::revoke_session,
        auth::create_api_key,
        auth::list_api_keys,
        scans::ingest_scan,
        scans::ingest_scan_batch,
        scans::list_scans,
        scans::get_scan_by_uuid,
        scans::receive_gcp_pubsub,
        gcp::list_gcp_regions,
        audit::list_audit_events,
    ),
    components(
        schemas(
            EcoGrade,
            QualityGateStatus,
            SeverityLevel,
            RepoType,
            SeverityBreakdown,
            MetricTimeSeries,
            MultiMetricTrends,
            RealWorldImpact,
            OverviewSummary,
            TeamMember,
            RepoReference,
            TeamMutationPayload,
            TeamSummary,
            TeamsResponse,
            DirectoryTotals,
            GateConditionF64,
            GateConditionI64,
            QualityGatePolicy,
            ScanComparison,
            OffendingFile,
            OffendingRule,
            SustainabilityFinding,
            RepositoryRecord,
            RepositoriesResponse,
            TeamDetailResponse,
            UserSession,
            auth::AccountAction,auth::AccountChange,auth::AccountReceipt,auth::Recovery, AuthCredentials,
            RegisterPayload,
            RefreshTokenRequest,
            LogoutResponse,
            SessionRecord,
            SessionsResponse,
            ApiKeyCreateRequest,
            ApiKeyCreatedResponse,
            ApiKeySummary,
            ApiKeysResponse,
            IngestFindingInput,
            CarbonModel,
            IngestScanRequest,
            ScanRecordSummary,
            BatchScanRequest,
            BatchScanResponse,
            ScansListResponse,
            GcpPubSubMessage,
            GcpPubSubPushRequest,
            PubSubAckResponse,
            GcpRegionProfile,
            GcpRegionsResponse,
            AuditEventRecord,
            AuditEventsResponse,
            HealthResponse,
            ErrorResponse,
        )
    ),
    modifiers(&SecurityAddon),
    tags(
        (name = "Operations", description = "Health checks, DB SSL readiness, and Prometheus telemetry"),
        (name = "Telemetry", description = "Organization-wide sustainability command center KPIs"),
        (name = "Teams", description = "Engineering team registration, configuration, and drill-downs"),
        (name = "Repositories", description = "Tracked microservice repository directory & Quality Gates"),
        (name = "Leaderboard", description = "Sustainability podium and ranked team efficiency"),
        (name = "Auth", description = "Enterprise JWT authentication, persistent refresh sessions, and API keys"),
        (name = "Scans", description = "Idempotent CI/CD scan ingestion and partitioned history"),
        (name = "GCP", description = "Google Cloud regional carbon profiles and Pub/Sub push webhook"),
        (name = "Audit", description = "Immutable banking compliance audit trail")
    )
)]
pub struct ApiDoc;

/// Builds the live **OpenAPI 3.1.0** JSON document with explicit 64-bit integer formats.
pub fn openapi_3_1_value() -> Value {
    let mut root = serde_json::to_value(ApiDoc::openapi()).unwrap_or(Value::Null);
    if let Some(obj) = root.as_object_mut() {
        obj.insert("openapi".to_string(), Value::String("3.1.0".to_string()));
    }
    super::fleet::contract::extend(&mut root);
    ensure_integer_formats(&mut root);
    root
}

/// Renders the OpenAPI 3.1.0 specification as deterministic pretty YAML with canonical section order.
pub fn openapi_3_1_yaml() -> Result<String, yaml_serde::Error> {
    let val = openapi_3_1_value();
    let Some(obj) = val.as_object() else {
        return yaml_serde::to_string(&val);
    };

    let mut out = String::from("openapi: 3.1.0\n");
    for section in ["info", "servers", "tags", "paths", "components"] {
        if let Some(section_val) = obj.get(section) {
            let mut single = serde_json::Map::new();
            single.insert(section.to_string(), section_val.clone());
            let chunk = yaml_serde::to_string(&Value::Object(single))?;
            out.push_str(&chunk);
        }
    }
    Ok(out)
}

/// Serves `/api/v1/openapi.json` (OpenAPI 3.1.0 JSON).
pub async fn serve_openapi_json() -> impl IntoResponse {
    (
        StatusCode::OK,
        [(header::CONTENT_TYPE, "application/json; charset=utf-8")],
        serde_json::to_string_pretty(&openapi_3_1_value()).unwrap_or_else(|_| "{}".to_string()),
    )
}

/// Serves `/api/v1/openapi.yaml` (OpenAPI 3.1.0 YAML).
pub async fn serve_openapi_yaml() -> impl IntoResponse {
    let yaml = openapi_3_1_yaml().unwrap_or_else(|_| "openapi: 3.1.0\n".to_string());
    (
        StatusCode::OK,
        [(header::CONTENT_TYPE, "application/yaml; charset=utf-8")],
        yaml,
    )
}

fn ensure_integer_formats(val: &mut Value) {
    match val {
        Value::Object(map) => {
            if map.get("type").and_then(|v| v.as_str()) == Some("integer")
                && !map.contains_key("format")
            {
                map.insert("format".to_string(), Value::String("int64".to_string()));
            }
            let keys: Vec<String> = map.keys().cloned().collect();
            for k in keys {
                if let Some(child) = map.get_mut(&k) {
                    ensure_integer_formats(child);
                }
            }
        }
        Value::Array(arr) => {
            for item in arr.iter_mut() {
                ensure_integer_formats(item);
            }
        }
        _ => {}
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn generates_valid_openapi_3_1_matching_health_auth_and_pact_contracts() {
        let doc = openapi_3_1_value();
        assert_eq!(doc["openapi"], "3.1.0");

        let paths = doc["paths"].as_object().unwrap();
        for required_path in [
            "/health",
            "/healthz",
            "/readyz",
            "/api/v1/overview",
            "/api/v1/teams",
            "/api/v1/teams/{teamId}",
            "/api/v1/repositories",
            "/api/v1/repositories/lookup",
            "/api/v1/leaderboard",
            "/api/v1/auth/login",
            "/api/v1/auth/register",
            "/api/v1/auth/refresh",
            "/api/v1/auth/logout",
            "/api/v1/auth/me",
            "/api/v1/auth/sessions",
            "/api/v1/auth/sessions/{sessionId}",
            "/api/v1/auth/api-keys",
            "/api/v1/scans",
            "/api/v1/scans/batch",
            "/api/v1/integrations/gcp/pubsub",
            "/api/v1/gcp/regions",
            "/api/v1/audit-events",
        ] {
            assert!(
                paths.contains_key(required_path),
                "Missing OAS 3.1.0 path {required_path}"
            );
        }

        let team_props = doc["components"]["schemas"]["TeamSummary"]["properties"]
            .as_object()
            .unwrap();
        assert_eq!(team_props["avoidableWasteKwh"]["type"], "integer");
        assert_eq!(team_props["wasteCostUsd"]["type"], "integer");
        assert_eq!(team_props["co2SavedKgYr"]["type"], "integer");

        let overview_props = doc["components"]["schemas"]["OverviewSummary"]["properties"]
            .as_object()
            .unwrap();
        assert_eq!(overview_props["co2EmissionsKgYr"]["type"], "integer");
        assert_eq!(overview_props["avoidableWasteKwh"]["type"], "integer");

        let yaml = openapi_3_1_yaml().unwrap();
        assert!(yaml.contains("openapi: 3.1.0"));
        assert!(yaml.contains("/api/v1/overview:"));
        assert!(yaml.contains("/api/v1/auth/refresh:"));
    }

    #[test]
    fn checked_in_openapi_yaml_has_zero_drift() {
        let generated = openapi_3_1_yaml().unwrap();
        let checked_in = include_str!("../../openapi/ecoscan-api.yaml");
        assert_eq!(
            generated.trim(),
            checked_in.trim(),
            "Run ./scripts/export-oas.sh to refresh openapi/ecoscan-api.yaml"
        );
    }

    #[test]
    fn openapi_spec_contains_all_required_schemas_and_security_schemes() {
        let doc = openapi_3_1_value();
        let schemas = doc["components"]["schemas"].as_object().unwrap();

        for required_schema in [
            "OverviewSummary",
            "TeamSummary",
            "TeamsResponse",
            "TeamDetailResponse",
            "TeamMutationPayload",
            "RepositoryRecord",
            "RepositoriesResponse",
            "UserSession",
            "RefreshTokenRequest",
            "LogoutResponse",
            "SessionsResponse",
            "ApiKeyCreateRequest",
            "ApiKeyCreatedResponse",
            "ApiKeysResponse",
            "HealthResponse",
            "ErrorResponse",
        ] {
            assert!(
                schemas.contains_key(required_schema),
                "Missing OAS schema {required_schema}"
            );
        }

        let sec = doc["components"]["securitySchemes"].as_object().unwrap();
        assert!(sec.contains_key("BearerAuth"));
        assert!(sec.contains_key("ApiKeyAuth"));
    }
}
