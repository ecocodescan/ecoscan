//! Tracked repositories directory and lookup handlers.

use crate::api::extractors::{resolve_org_from_caller_and_query, AppQuery, AuthUser};
use crate::api::AppState;
use crate::application::ports::RepoListQuery;
use crate::domain::models::{RepositoriesResponse, RepositoryRecord};
use crate::domain::pagination::{clamp_limit, clamp_offset, validate_query_bounds};
use crate::domain::validation::clean_optional_filter;
use crate::error::AppResult;
use axum::extract::State;
use axum::Json;
use serde::Deserialize;
use utoipa::IntoParams;

#[derive(Debug, Deserialize, IntoParams)]
#[into_params(parameter_in = Query)]
pub struct RepositoriesQueryParams {
    #[param(max_length = 120, pattern = r"^[A-Za-z0-9 ._,:&/@#()+~'!\-]*$")]
    pub search: Option<String>,
    #[param(max_length = 16, pattern = "^[a-z]+$")]
    pub sort: Option<String>,
    #[param(max_length = 64, pattern = r"^[A-Za-z0-9 ._+/#\-]*$")]
    pub language: Option<String>,
    #[param(max_length = 16, pattern = r"^[A-Za-z0-9_.\- ]*$")]
    pub gate: Option<String>,
    #[param(minimum = 1)]
    pub team_id: Option<i64>,
    #[param(max_length = 100, pattern = r"^[A-Za-z0-9._:@+\- ]*$")]
    pub org: Option<String>,
    #[param(minimum = 1, maximum = 1000)]
    pub limit: Option<i64>,
    #[param(minimum = 0, maximum = 1000000)]
    pub offset: Option<i64>,
    #[param(max_length = 256, pattern = r"^[A-Za-z0-9_\- ]*$")]
    pub cursor: Option<String>,
}

#[derive(Debug, Deserialize, IntoParams)]
#[into_params(parameter_in = Query)]
pub struct RepositoryLookupParams {
    /// Repository full name (e.g. `acme/carbon-telemetry-ingest`).
    #[param(
        min_length = 1,
        max_length = 200,
        pattern = r"^[A-Za-z0-9][A-Za-z0-9 ._%:/@+\-]{0,199}$"
    )]
    pub repo: String,
    #[param(max_length = 100, pattern = r"^[A-Za-z0-9._:@+\- ]*$")]
    pub org: Option<String>,
}

/// List tracked service repositories (`GET /api/v1/repositories`).
#[utoipa::path(
    get,
    path = "/api/v1/repositories",
    operation_id = "listRepositories",
    tag = "Repositories",
    security(("BearerAuth" = [])),
    params(RepositoriesQueryParams),
    responses(
        (status = 403, description = "Insufficient scope, invalid invitation or untrusted origin", body = crate::error::ErrorResponse),
        (status = 200, description = "Repositories list", body = RepositoriesResponse),
        (status = 400, description = "Invalid query parameter", body = crate::error::ErrorResponse),
        (status = 401, description = "Authentication required", body = crate::error::ErrorResponse),
        (status = 404, description = "Organization not found", body = crate::error::ErrorResponse),
        (status = 422, description = "Validation error", body = crate::error::ErrorResponse)
    )
)]
pub async fn list_repositories(
    State(state): State<AppState>,
    AuthUser(caller): AuthUser,
    AppQuery(params): AppQuery<RepositoriesQueryParams>,
) -> AppResult<Json<RepositoriesResponse>> {
    validate_query_bounds(
        params.limit,
        params.offset,
        params.team_id,
        state.config.max_page_size,
    )?;
    let org_override = clean_optional_filter("org", params.org, 100)?;
    let gate = clean_optional_filter("gate", params.gate, 16)?;
    let cursor = clean_optional_filter("cursor", params.cursor, 256)?;
    let search = clean_optional_filter("search", params.search, 120)?;
    let language = clean_optional_filter("language", params.language, 64)?;
    let org = resolve_org_from_caller_and_query(&caller, org_override.as_deref());
    let q = RepoListQuery {
        sort_by: params.sort,
        search,
        language,
        gate,
        team_id: params.team_id,
        limit: clamp_limit(
            params.limit,
            state.config.default_page_size,
            state.config.max_page_size,
        ),
        offset: clamp_offset(params.offset),
        cursor,
    };
    let res = state.telemetry.list_repositories(org, q).await?;
    Ok(Json(res))
}

/// Retrieve full telemetry, Quality Gate conditions, and findings for a repository (`GET /api/v1/repositories/lookup`).
#[utoipa::path(
    get,
    path = "/api/v1/repositories/lookup",
    operation_id = "getRepositoryDetail",
    tag = "Repositories",
    security(("BearerAuth" = [])),
    params(RepositoryLookupParams),
    responses(
        (status = 403, description = "Insufficient scope, invalid invitation or untrusted origin", body = crate::error::ErrorResponse),
        (status = 200, description = "Repository telemetry detail", body = RepositoryRecord),
        (status = 400, description = "Invalid query parameter", body = crate::error::ErrorResponse),
        (status = 401, description = "Authentication required", body = crate::error::ErrorResponse),
        (status = 404, description = "Repository not found", body = crate::error::ErrorResponse),
        (status = 422, description = "Validation error", body = crate::error::ErrorResponse)
    )
)]
pub async fn lookup_repository(
    State(state): State<AppState>,
    AuthUser(caller): AuthUser,
    AppQuery(params): AppQuery<RepositoryLookupParams>,
) -> AppResult<Json<RepositoryRecord>> {
    let org_override = clean_optional_filter("org", params.org, 100)?;
    let org = resolve_org_from_caller_and_query(&caller, org_override.as_deref());
    let record = state.telemetry.lookup_repository(org, &params.repo).await?;
    Ok(Json(record))
}
