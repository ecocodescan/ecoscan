//! Team CRUD and drill-down endpoints (`/api/v1/teams`, `/api/v1/teams/{teamId}`).

use crate::api::extractors::{
    resolve_org_from_caller_and_query, AppJson, AppPath, AppQuery, AuthUser,
};
use crate::api::AppState;
use crate::application::ports::TeamListQuery;
use crate::domain::models::{TeamDetailResponse, TeamMutationPayload, TeamSummary, TeamsResponse};
use crate::domain::pagination::{clamp_limit, clamp_offset, validate_query_bounds};
use crate::domain::validation::clean_optional_filter;
use crate::error::AppResult;
use axum::extract::State;
use axum::http::StatusCode;
use axum::Json;
use serde::Deserialize;
use utoipa::IntoParams;

#[derive(Debug, Deserialize, IntoParams)]
#[into_params(parameter_in = Query)]
pub struct TeamsQueryParams {
    #[param(max_length = 120, pattern = r"^[A-Za-z0-9 ._,:&/@#()+~'!\-]*$")]
    pub search: Option<String>,
    #[param(max_length = 16, pattern = "^[a-z]+$")]
    pub sort: Option<String>,
    #[param(max_length = 16, pattern = "^[A-Z]+$")]
    pub gate: Option<String>,
    #[param(max_length = 100, pattern = r"^[A-Za-z0-9._:@+\- ]*$")]
    pub org: Option<String>,
    #[param(minimum = 1, maximum = 1000)]
    pub limit: Option<i64>,
    #[param(minimum = 0, maximum = 1000000)]
    pub offset: Option<i64>,
    #[param(max_length = 256, pattern = r"^[A-Za-z0-9_\- ]*$")]
    pub cursor: Option<String>,
}

/// List engineering teams and sustainability metrics (`GET /api/v1/teams`).
#[utoipa::path(
    get,
    path = "/api/v1/teams",
    operation_id = "listTeams",
    tag = "Teams",
    security(("BearerAuth" = [])),
    params(TeamsQueryParams),
    responses(
        (status = 403, description = "Insufficient scope, invalid invitation or untrusted origin", body = crate::error::ErrorResponse),
        (status = 200, description = "Teams list", body = TeamsResponse),
        (status = 400, description = "Invalid query parameter", body = crate::error::ErrorResponse),
        (status = 401, description = "Authentication required", body = crate::error::ErrorResponse),
        (status = 404, description = "Organization not found", body = crate::error::ErrorResponse),
        (status = 422, description = "Validation error", body = crate::error::ErrorResponse)
    )
)]
pub async fn list_teams(
    State(state): State<AppState>,
    AuthUser(caller): AuthUser,
    AppQuery(params): AppQuery<TeamsQueryParams>,
) -> AppResult<Json<TeamsResponse>> {
    validate_query_bounds(
        params.limit,
        params.offset,
        None,
        state.config.max_page_size,
    )?;
    let org_override = clean_optional_filter("org", params.org, 100)?;
    let cursor = clean_optional_filter("cursor", params.cursor, 256)?;
    let search = clean_optional_filter("search", params.search, 120)?;
    let org = resolve_org_from_caller_and_query(&caller, org_override.as_deref());
    let q = TeamListQuery {
        search,
        gate: clean_optional_filter("gate", params.gate, 16)?,
        grade: None,
        sort_by: params.sort,
        sort_dir: None,
        limit: clamp_limit(
            params.limit,
            state.config.default_page_size,
            state.config.max_page_size,
        ),
        offset: clamp_offset(params.offset),
        cursor,
    };
    let res = state.telemetry.list_teams(org, q).await?;
    Ok(Json(res))
}

/// Register a new engineering team (`POST /api/v1/teams`).
#[utoipa::path(
    post,
    path = "/api/v1/teams",
    operation_id = "createTeam",
    tag = "Teams",
    security(("BearerAuth" = [])),
    request_body = TeamMutationPayload,
    responses(
        (status = 201, description = "Team created", body = TeamSummary),
        (status = 400, description = "Malformed JSON", body = crate::error::ErrorResponse),
        (status = 401, description = "Authentication required", body = crate::error::ErrorResponse),
        (status = 403, description = "Insufficient RBAC privileges", body = crate::error::ErrorResponse),
        (status = 409, description = "Team with identical name already exists", body = crate::error::ErrorResponse),
        (status = 415, description = "Unsupported Media Type", body = crate::error::ErrorResponse),
        (status = 422, description = "Validation error", body = crate::error::ErrorResponse)
    )
)]
pub async fn create_team(
    State(state): State<AppState>,
    AuthUser(caller): AuthUser,
    AppJson(payload): AppJson<TeamMutationPayload>,
) -> AppResult<(StatusCode, Json<TeamSummary>)> {
    let created = state.telemetry.create_team(&caller, payload).await?;
    Ok((StatusCode::CREATED, Json(created)))
}

/// Retrieve team profile and owned repositories (`GET /api/v1/teams/{teamId}`).
#[utoipa::path(
    get,
    path = "/api/v1/teams/{teamId}",
    operation_id = "getTeamDetail",
    tag = "Teams",
    security(("BearerAuth" = [])),
    params(
        ("teamId" = String, Path, description = "Numeric team ID or URL-encoded team slug/name", min_length = 1, max_length = 160, pattern = r"^[A-Za-z0-9][A-Za-z0-9._:@+\-]{0,159}$")
    ),
    responses(
        (status = 403, description = "Insufficient scope, invalid invitation or untrusted origin", body = crate::error::ErrorResponse),
        (status = 200, description = "Team detail payload", body = TeamDetailResponse),
        (status = 400, description = "Invalid path parameter", body = crate::error::ErrorResponse),
        (status = 401, description = "Authentication required", body = crate::error::ErrorResponse),
        (status = 404, description = "Team not found", body = crate::error::ErrorResponse),
        (status = 422, description = "Validation error", body = crate::error::ErrorResponse)
    )
)]
pub async fn get_team_detail(
    State(state): State<AppState>,
    AuthUser(caller): AuthUser,
    AppPath(team_id): AppPath<String>,
) -> AppResult<Json<TeamDetailResponse>> {
    let detail = state
        .telemetry
        .get_team_detail(&caller.org_slug, &team_id)
        .await?;
    Ok(Json(detail))
}

/// Update an existing team configuration (`PUT /api/v1/teams/{teamId}`).
#[utoipa::path(
    put,
    path = "/api/v1/teams/{teamId}",
    operation_id = "updateTeam",
    tag = "Teams",
    security(("BearerAuth" = [])),
    params(
        ("teamId" = String, Path, description = "Numeric team ID or team slug", min_length = 1, max_length = 160, pattern = r"^[A-Za-z0-9][A-Za-z0-9._:@+\-]{0,159}$")
    ),
    request_body = TeamMutationPayload,
    responses(
        (status = 200, description = "Updated team summary", body = TeamSummary),
        (status = 400, description = "Malformed JSON or path parameter", body = crate::error::ErrorResponse),
        (status = 401, description = "Authentication required", body = crate::error::ErrorResponse),
        (status = 403, description = "Insufficient RBAC privileges", body = crate::error::ErrorResponse),
        (status = 404, description = "Team not found", body = crate::error::ErrorResponse),
        (status = 409, description = "Team update conflict", body = crate::error::ErrorResponse),
        (status = 415, description = "Unsupported Media Type", body = crate::error::ErrorResponse),
        (status = 422, description = "Validation error", body = crate::error::ErrorResponse)
    )
)]
pub async fn update_team(
    State(state): State<AppState>,
    AuthUser(caller): AuthUser,
    AppPath(team_id): AppPath<String>,
    AppJson(payload): AppJson<TeamMutationPayload>,
) -> AppResult<Json<TeamSummary>> {
    let updated = state
        .telemetry
        .update_team(&caller, &team_id, payload)
        .await?;
    Ok(Json(updated))
}
