//! Health, Cloud Run/GKE/Docker readiness probes, and Prometheus metrics endpoints.

use crate::api::AppState;
use crate::domain::models::HealthResponse;
use crate::error::AppResult;
use crate::infrastructure::tls::PQC_KEM_LABEL;
use axum::extract::State;
use axum::http::header;
use axum::response::IntoResponse;
use axum::Json;

/// Liveness probe (`GET /health`).
#[utoipa::path(
    get,
    path = "/health",
    operation_id = "getHealth",
    tag = "Operations",
    responses(
        (status = 200, description = "Service is alive", body = HealthResponse)
    )
)]
pub async fn health(State(state): State<AppState>) -> Json<HealthResponse> {
    Json(build_health_payload(&state, "ok"))
}

/// Container / Cloud Run / Kubernetes liveness probe (`GET /healthz`).
#[utoipa::path(
    get,
    path = "/healthz",
    operation_id = "getHealthz",
    tag = "Operations",
    responses(
        (status = 200, description = "Service liveness OK", body = HealthResponse)
    )
)]
pub async fn healthz(State(state): State<AppState>) -> Json<HealthResponse> {
    Json(build_health_payload(&state, "ok"))
}

/// Deep readiness probe verifying encrypted PostgreSQL SSL connectivity (`GET /readyz`).
#[utoipa::path(
    get,
    path = "/readyz",
    operation_id = "getReadyz",
    tag = "Operations",
    responses(
        (status = 200, description = "Encrypted database pool and API ready for traffic", body = HealthResponse),
        (status = 503, description = "PostgreSQL database unreachable", body = crate::error::ErrorResponse)
    )
)]
pub async fn readyz(State(state): State<AppState>) -> AppResult<Json<HealthResponse>> {
    state.telemetry.health_check().await?;
    Ok(Json(build_health_payload(&state, "ready")))
}

/// OpenMetrics / Prometheus scrape endpoint (`GET /metrics`).
pub async fn metrics(State(state): State<AppState>) -> impl IntoResponse {
    let body = state.metrics.render_prometheus();
    (
        [(
            header::CONTENT_TYPE,
            "text/plain; version=0.0.4; charset=utf-8",
        )],
        body,
    )
}

fn build_health_payload(state: &AppState, status: &str) -> HealthResponse {
    HealthResponse {
        status: status.to_string(),
        service: state.config.service_name.clone(),
        version: env!("CARGO_PKG_VERSION").to_string(),
        openapi_version: "3.1.0".to_string(),
        tls_mode: if state.config.https_enabled {
            "TLSv1.3-strict".to_string()
        } else {
            "edge-ingress-terminated".to_string()
        },
        pqc_kem: if state.config.https_enabled {
            PQC_KEM_LABEL
        } else {
            "edge-managed"
        }
        .to_string(),
        db_ssl_mode: state.config.db_ssl_mode.as_str().to_string(),
        gcp_region: state.config.gcp_default_region.clone(),
    }
}
