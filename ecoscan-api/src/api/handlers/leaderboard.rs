//! Green Engineering Leaderboard handler (`GET /api/v1/leaderboard`).

use crate::api::extractors::{resolve_org_from_caller_and_query, AppQuery, AuthUser};
use crate::api::AppState;
use crate::application::ports::TeamListQuery;
use crate::domain::models::TeamsResponse;
use crate::domain::pagination::{clamp_limit, clamp_offset, validate_query_bounds};
use crate::domain::validation::clean_optional_filter;
use crate::error::AppResult;
use axum::extract::State;
use axum::Json;
use serde::Deserialize;
use utoipa::IntoParams;

#[derive(Debug, Deserialize, IntoParams)]
#[into_params(parameter_in = Query)]
pub struct LeaderboardQueryParams {
    #[param(max_length = 120, pattern = r"^[A-Za-z0-9 ._,:&/@#()+~'!\-]*$")]
    pub search: Option<String>,
    #[param(max_length = 16, pattern = "^[a-z]+$")]
    pub sort: Option<String>,
    #[param(max_length = 16, pattern = r"^[A-Za-z0-9_.\- ]*$")]
    pub gate: Option<String>,
    #[param(max_length = 8, pattern = r"^[A-Za-z0-9_.\- ]*$")]
    pub grade: Option<String>,
    #[param(max_length = 100, pattern = r"^[A-Za-z0-9._:@+\- ]*$")]
    pub org: Option<String>,
    #[param(minimum = 1, maximum = 1000)]
    pub limit: Option<i64>,
    #[param(minimum = 0, maximum = 1000000)]
    pub offset: Option<i64>,
}

/// Ranked team leaderboard (`GET /api/v1/leaderboard`).
#[utoipa::path(
    get,
    path = "/api/v1/leaderboard",
    operation_id = "getLeaderboard",
    tag = "Leaderboard",
    security(("BearerAuth" = [])),
    params(LeaderboardQueryParams),
    responses(
        (status = 403, description = "Insufficient scope, invalid invitation or untrusted origin", body = crate::error::ErrorResponse),
        (status = 200, description = "Ranked teams", body = TeamsResponse),
        (status = 400, description = "Invalid query parameter", body = crate::error::ErrorResponse),
        (status = 401, description = "Authentication required", body = crate::error::ErrorResponse),
        (status = 404, description = "Organization not found", body = crate::error::ErrorResponse),
        (status = 422, description = "Validation error", body = crate::error::ErrorResponse)
    )
)]
pub async fn get_leaderboard(
    State(state): State<AppState>,
    AuthUser(caller): AuthUser,
    AppQuery(params): AppQuery<LeaderboardQueryParams>,
) -> AppResult<Json<TeamsResponse>> {
    validate_query_bounds(
        params.limit,
        params.offset,
        None,
        state.config.max_page_size,
    )?;
    let org_override = clean_optional_filter("org", params.org, 100)?;
    let gate = clean_optional_filter("gate", params.gate, 16)?;
    let grade = clean_optional_filter("grade", params.grade, 8)?;
    let search = clean_optional_filter("search", params.search, 120)?;
    let org = resolve_org_from_caller_and_query(&caller, org_override.as_deref());
    let q = TeamListQuery {
        search,
        gate,
        grade,
        sort_by: params.sort,
        sort_dir: Some("ranked".to_string()),
        limit: clamp_limit(
            params.limit,
            state.config.default_page_size,
            state.config.max_page_size,
        ),
        offset: clamp_offset(params.offset),
        cursor: None,
    };
    let res = state.telemetry.list_leaderboard(org, q).await?;
    Ok(Json(res))
}
