//! Axum HTTP router, security headers, credential-aware CORS, request ID propagation,
//! compression, bounded body limits, and clean JSON error fallbacks.

use crate::api::extractors::json_error_response;
use crate::api::handlers::{
    audit, auth, gcp, health, leaderboard, overview, repositories, scans, teams,
};
use crate::api::openapi::{serve_openapi_json, serve_openapi_yaml};
use crate::api::AppState;
use crate::config::AppConfig;
use axum::extract::DefaultBodyLimit;
use axum::http::header::{self, HeaderName, HeaderValue};
use axum::http::{Method, StatusCode};
use axum::routing::{delete, get, post};
use axum::Router;
use std::time::Duration;
use tower::limit::ConcurrencyLimitLayer;
use tower_http::compression::CompressionLayer;
use tower_http::cors::{AllowOrigin, CorsLayer};
use tower_http::request_id::{MakeRequestUuid, PropagateRequestIdLayer, SetRequestIdLayer};
use tower_http::set_header::SetResponseHeaderLayer;
use tower_http::timeout::TimeoutLayer;

/// Builds the complete production Axum router with enterprise middleware layers.
pub fn build_router(state: AppState, cfg: &AppConfig) -> Router {
    let x_request_id = HeaderName::from_static("x-request-id");

    // Large payload ingestion routes allow up to `max_scan_body_bytes` (default 16 MiB)
    let ingest_routes = Router::new()
        .route(
            "/api/v1/scans",
            post(scans::ingest_scan).get(scans::list_scans),
        )
        .route(
            "/api/v1/scan-jobs",
            post(super::fleet::enqueue).get(super::fleet::recent_jobs),
        )
        .route("/api/v1/scans/batch", post(scans::ingest_scan_batch))
        .route(
            "/api/v1/integrations/gcp/pubsub",
            post(scans::receive_gcp_pubsub),
        )
        .layer(DefaultBodyLimit::max(cfg.max_scan_body_bytes));

    // Standard JSON API routes capped at 2 MiB to prevent payload-exhaustion DoS
    let api_routes = super::fleet::routes()
        .route("/api/v1/overview", get(overview::get_overview))
        .route(
            "/api/v1/teams",
            get(teams::list_teams).post(teams::create_team),
        )
        .route(
            "/api/v1/teams/{teamId}",
            get(teams::get_team_detail).put(teams::update_team),
        )
        .route("/api/v1/repositories", get(repositories::list_repositories))
        .route(
            "/api/v1/repositories/lookup",
            get(repositories::lookup_repository),
        )
        .route("/api/v1/leaderboard", get(leaderboard::get_leaderboard))
        .route("/api/v1/auth/accounts", post(auth::manage_account))
        .route("/api/v1/auth/recover", post(auth::recover_password))
        .route("/api/v1/auth/login", post(auth::login))
        .route("/api/v1/auth/register", post(auth::register))
        .route("/api/v1/auth/refresh", post(auth::refresh))
        .route("/api/v1/auth/logout", post(auth::logout))
        .route("/api/v1/auth/me", get(auth::me))
        .route("/api/v1/auth/sessions", get(auth::list_sessions))
        .route(
            "/api/v1/auth/sessions/{sessionId}",
            delete(auth::revoke_session),
        )
        .route(
            "/api/v1/auth/api-keys",
            get(auth::list_api_keys).post(auth::create_api_key),
        )
        .route("/api/v1/scans/{scanUuid}", get(scans::get_scan_by_uuid))
        .route("/api/v1/gcp/regions", get(gcp::list_gcp_regions))
        .route("/api/v1/audit-events", get(audit::list_audit_events))
        .layer(DefaultBodyLimit::max(2 * 1024 * 1024));

    let ops_routes = Router::new()
        .route("/health", get(health::health))
        .route("/healthz", get(health::healthz))
        .route("/readyz", get(health::readyz))
        .route("/metrics", get(health::metrics))
        .route("/api/v1/openapi.json", get(serve_openapi_json))
        .route("/api/v1/openapi.yaml", get(serve_openapi_yaml));

    let cors = build_cors_layer(cfg);

    Router::new()
        .merge(ops_routes)
        .merge(api_routes)
        .merge(ingest_routes)
        .fallback(handle_not_found)
        .method_not_allowed_fallback(handle_method_not_allowed)
        .with_state(state.clone())
        .layer(SetResponseHeaderLayer::overriding(
            header::STRICT_TRANSPORT_SECURITY,
            HeaderValue::from_static("max-age=31536000; includeSubDomains"),
        ))
        .layer(SetResponseHeaderLayer::overriding(
            header::X_CONTENT_TYPE_OPTIONS,
            HeaderValue::from_static("nosniff"),
        ))
        .layer(SetResponseHeaderLayer::overriding(
            header::X_FRAME_OPTIONS,
            HeaderValue::from_static("DENY"),
        ))
        .layer(SetResponseHeaderLayer::overriding(
            header::CONTENT_SECURITY_POLICY,
            HeaderValue::from_static("default-src 'none'; frame-ancestors 'none'"),
        ))
        .layer(SetResponseHeaderLayer::if_not_present(
            header::CACHE_CONTROL,
            HeaderValue::from_static("no-store"),
        ))
        .layer(SetResponseHeaderLayer::overriding(
            HeaderName::from_static("referrer-policy"),
            HeaderValue::from_static("strict-origin-when-cross-origin"),
        ))
        .layer(CompressionLayer::new())
        .layer(axum::middleware::from_fn_with_state(
            state,
            super::admission::handle,
        ))
        .layer(TimeoutLayer::with_status_code(
            StatusCode::REQUEST_TIMEOUT,
            Duration::from_secs(30),
        ))
        .layer(ConcurrencyLimitLayer::new(
            (cfg.rate_limit_rps as usize).clamp(64, 10_000),
        ))
        .layer(cors)
        .layer(PropagateRequestIdLayer::new(x_request_id.clone()))
        .layer(SetRequestIdLayer::new(x_request_id, MakeRequestUuid))
}

fn build_cors_layer(cfg: &AppConfig) -> CorsLayer {
    // Strip wildcards so `.allow_credentials(true)` remains valid for browser cookies across origins
    let origins: Vec<HeaderValue> = cfg
        .cors_allowed_origins
        .iter()
        .map(String::as_str)
        .filter(|o| *o != "*")
        .filter_map(|o| HeaderValue::from_str(o).ok())
        .collect();

    let allow_origin = if origins.is_empty() {
        AllowOrigin::list([
            HeaderValue::from_static("https://localhost:5173"),
            HeaderValue::from_static("https://localhost:8443"),
            HeaderValue::from_static("https://127.0.0.1:8443"),
        ])
    } else {
        AllowOrigin::list(origins)
    };

    CorsLayer::new()
        .allow_origin(allow_origin)
        .allow_credentials(true)
        .allow_methods([
            Method::GET,
            Method::POST,
            Method::PUT,
            Method::PATCH,
            Method::DELETE,
            Method::OPTIONS,
        ])
        .allow_headers([
            header::ACCEPT,
            header::IF_NONE_MATCH,
            header::AUTHORIZATION,
            header::CONTENT_TYPE,
            HeaderName::from_static("idempotency-key"),
            HeaderName::from_static("x-ecoscan-api-key"),
            HeaderName::from_static("x-ecoscan-org"),
            HeaderName::from_static("x-request-id"),
        ])
        .expose_headers([
            header::ETAG,
            header::RETRY_AFTER,
            HeaderName::from_static("x-request-id"),
            header::CONTENT_TYPE,
        ])
        .max_age(Duration::from_secs(3600))
}

async fn handle_not_found() -> impl axum::response::IntoResponse {
    json_error_response(
        StatusCode::NOT_FOUND,
        "NOT_FOUND",
        "Requested API resource path does not exist".to_string(),
    )
}

async fn handle_method_not_allowed() -> impl axum::response::IntoResponse {
    json_error_response(
        StatusCode::METHOD_NOT_ALLOWED,
        "METHOD_NOT_ALLOWED",
        "HTTP method is not supported on this endpoint".to_string(),
    )
}

#[cfg(test)]
#[allow(clippy::expect_used)]
mod tests {
    use super::*;
    use axum::body::Body;
    use axum::http::Request;
    use tower::ServiceExt;

    #[tokio::test]
    async fn cors_layer_allows_configured_origin_and_blocks_unknown_origin() {
        let mut cfg = AppConfig::test_default();
        cfg.cors_allowed_origins = vec![
            "https://localhost:8443".to_string(),
            "https://127.0.0.1:8443".to_string(),
        ];

        let app = Router::new()
            .route("/healthz", get(|| async { "ok" }))
            .layer(build_cors_layer(&cfg));

        let preflight = Request::builder()
            .method(Method::OPTIONS)
            .uri("/healthz")
            .header(header::ORIGIN, "https://localhost:8443")
            .header(header::ACCESS_CONTROL_REQUEST_METHOD, "GET")
            .body(Body::empty())
            .expect("valid request");
        let resp = app
            .clone()
            .oneshot(preflight)
            .await
            .expect("cors preflight");
        assert_eq!(resp.status(), StatusCode::OK);
        assert_eq!(
            resp.headers()
                .get(header::ACCESS_CONTROL_ALLOW_ORIGIN)
                .and_then(|v| v.to_str().ok()),
            Some("https://localhost:8443")
        );
        assert_eq!(
            resp.headers()
                .get(header::ACCESS_CONTROL_ALLOW_CREDENTIALS)
                .and_then(|v| v.to_str().ok()),
            Some("true")
        );

        let disallowed = Request::builder()
            .method(Method::OPTIONS)
            .uri("/healthz")
            .header(header::ORIGIN, "https://disallowed.invalid")
            .header(header::ACCESS_CONTROL_REQUEST_METHOD, "GET")
            .body(Body::empty())
            .expect("valid request");
        let blocked = app.oneshot(disallowed).await.expect("cors response");
        assert!(blocked
            .headers()
            .get(header::ACCESS_CONTROL_ALLOW_ORIGIN)
            .is_none());
    }
}
