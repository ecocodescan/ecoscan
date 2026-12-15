//! GCP regional carbon intensity catalog endpoint (`GET /api/v1/gcp/regions`).

use crate::api::extractors::AuthUser;
use crate::domain::gcp_carbon::{GcpRegionsResponse, GCP_FLEET_PUE, GCP_REGIONS};
use axum::{
    http::{header, HeaderMap, StatusCode},
    response::{IntoResponse, Response},
    Json,
};

/// List supported Google Cloud regions with grid carbon intensity and fleet PUE (`GET /api/v1/gcp/regions`).
#[utoipa::path(
    get,
    path = "/api/v1/gcp/regions",
    operation_id = "listGcpRegions",
    tag = "GCP",
    security(("BearerAuth" = [])),
    responses(
        (status = 403, description = "Insufficient scope, invalid invitation or untrusted origin", body = crate::error::ErrorResponse),
        (status = 200, description = "GCP regional carbon profiles", body = GcpRegionsResponse),
        (status = 401, description = "Authentication required", body = crate::error::ErrorResponse)
    )
)]
pub async fn list_gcp_regions(AuthUser(_caller): AuthUser, headers: HeaderMap) -> Response {
    let etag = format!(
        "W/\"{}\"",
        crate::infrastructure::auth::sha256_hex(
            &serde_json::to_string(GCP_REGIONS).unwrap_or_default()
        )
    );
    let cache = [
        (header::ETAG, etag.as_str()),
        (header::CACHE_CONTROL, "private, max-age=0, must-revalidate"),
    ];
    if headers
        .get(header::IF_NONE_MATCH)
        .is_some_and(|v| v == etag.as_str())
    {
        return (StatusCode::NOT_MODIFIED, cache).into_response();
    }
    (
        cache,
        Json(GcpRegionsResponse {
            provider: "gcp".to_string(),
            fleet_pue: GCP_FLEET_PUE,
            regions: GCP_REGIONS.to_vec(),
        }),
    )
        .into_response()
}
