//! Enterprise compliance audit log endpoint (`GET /api/v1/audit-events`).

use crate::api::extractors::{AppQuery, AuthUser};
use crate::api::AppState;
use crate::domain::models::AuditEventsResponse;
use crate::domain::pagination::{clamp_limit, clamp_offset, validate_query_bounds};
use crate::error::AppResult;
use axum::extract::State;
use axum::Json;
use serde::Deserialize;
use utoipa::IntoParams;

#[derive(Debug, Deserialize, IntoParams)]
#[into_params(parameter_in = Query)]
pub struct AuditQueryParams {
    #[param(minimum = 1, maximum = 1000)]
    pub limit: Option<i64>,
    #[param(minimum = 0, maximum = 1000000)]
    pub offset: Option<i64>,
}

/// Retrieve immutable compliance audit events for the caller's organization (`GET /api/v1/audit-events`).
#[utoipa::path(
    get,
    path = "/api/v1/audit-events",
    operation_id = "listAuditEvents",
    tag = "Audit",
    security(("BearerAuth" = [])),
    params(AuditQueryParams),
    responses(
        (status = 422, description = "Invalid page bounds", body = crate::error::ErrorResponse),
        (status = 200, description = "Paginated compliance audit events", body = AuditEventsResponse),
        (status = 400, description = "Invalid query parameter", body = crate::error::ErrorResponse),
        (status = 401, description = "Authentication required", body = crate::error::ErrorResponse),
        (status = 403, description = "Insufficient RBAC privileges", body = crate::error::ErrorResponse),
        (status = 404, description = "Organization not found", body = crate::error::ErrorResponse)
    )
)]
pub async fn list_audit_events(
    State(state): State<AppState>,
    AuthUser(caller): AuthUser,
    AppQuery(params): AppQuery<AuditQueryParams>,
) -> AppResult<Json<AuditEventsResponse>> {
    validate_query_bounds(
        params.limit,
        params.offset,
        None,
        state.config.max_page_size,
    )?;
    let limit = clamp_limit(
        params.limit,
        state.config.default_page_size,
        state.config.max_page_size,
    );
    let offset = clamp_offset(params.offset);
    let res = state
        .telemetry
        .list_audit_events(&caller, limit, offset)
        .await?;
    Ok(Json(res))
}
