//! Organization sustainability KPI overview handler (`GET /api/v1/overview`).

use crate::api::extractors::{resolve_org_from_caller_and_query, AppQuery, AuthUser};
use crate::api::AppState;
use crate::domain::models::OverviewSummary;
use crate::domain::validation::clean_optional_filter;
use crate::error::AppResult;
use axum::extract::State;
use axum::Json;
use serde::Deserialize;
use utoipa::IntoParams;

#[derive(Debug, Deserialize, IntoParams)]
#[into_params(parameter_in = Query)]
pub struct OverviewQueryParams {
    /// Optional organization slug override (used when unauthenticated in permissive mode).
    #[param(max_length = 100, pattern = r"^[A-Za-z0-9._:@+\- ]*$")]
    pub org: Option<String>,
}

/// Organization sustainability KPI summary and trend trajectories (`GET /api/v1/overview`).
#[utoipa::path(
    get,
    path = "/api/v1/overview",
    operation_id = "getOverview",
    tag = "Telemetry",
    security(("BearerAuth" = [])),
    params(OverviewQueryParams),
    responses(
        (status = 403, description = "Insufficient scope, invalid invitation or untrusted origin", body = crate::error::ErrorResponse),
        (status = 200, description = "Organization overview telemetry", body = OverviewSummary),
        (status = 400, description = "Invalid query parameter", body = crate::error::ErrorResponse),
        (status = 401, description = "Authentication required", body = crate::error::ErrorResponse),
        (status = 404, description = "Organization not found", body = crate::error::ErrorResponse),
        (status = 422, description = "Validation error", body = crate::error::ErrorResponse)
    )
)]
pub async fn get_overview(
    State(state): State<AppState>,
    AuthUser(caller): AuthUser,
    AppQuery(params): AppQuery<OverviewQueryParams>,
) -> AppResult<Json<OverviewSummary>> {
    let org_override = clean_optional_filter("org", params.org, 100)?;
    let org = resolve_org_from_caller_and_query(&caller, org_override.as_deref());
    let summary = state.telemetry.get_overview(org).await?;
    Ok(Json(summary))
}
