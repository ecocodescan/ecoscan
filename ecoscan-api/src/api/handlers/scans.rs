//! Scan ingestion, batch CI upload, Pub/Sub push receiver, and partitioned history queries.

use crate::api::extractors::{
    resolve_org_from_caller_and_query, AppJson, AppPath, AppQuery, AuthUser,
};
use crate::api::AppState;
use crate::application::ports::ScanListQuery;
use crate::domain::models::{
    BatchScanRequest, BatchScanResponse, GcpPubSubPushRequest, IngestScanRequest,
    PubSubAckResponse, ScanRecordSummary, ScansListResponse,
};
use crate::domain::pagination::{clamp_limit, validate_query_bounds};
use crate::domain::validation::clean_optional_filter;
use crate::error::AppResult;
use axum::extract::State;
use axum::http::{HeaderMap, StatusCode};
use axum::Json;
use serde::Deserialize;
use utoipa::IntoParams;
use uuid::Uuid;

#[derive(Debug, Deserialize, IntoParams)]
#[into_params(parameter_in = Query)]
pub struct ScansQueryParams {
    #[param(max_length = 200, pattern = r"^[A-Za-z0-9 ._%:/@+\-]*$")]
    pub repo: Option<String>,
    #[param(minimum = 1)]
    pub team_id: Option<i64>,
    #[param(max_length = 128, pattern = r"^[A-Za-z0-9 ._%:/@+\-]*$")]
    pub branch: Option<String>,
    #[param(max_length = 100, pattern = r"^[A-Za-z0-9._:@+\- ]*$")]
    pub org: Option<String>,
    #[param(minimum = 1, maximum = 1000)]
    pub limit: Option<i64>,
    #[param(max_length = 256, pattern = r"^[A-Za-z0-9_\- ]*$")]
    pub cursor: Option<String>,
}

/// Ingest a single CI/CD repository sustainability scan (`POST /api/v1/scans`).
#[utoipa::path(
    post,
    path = "/api/v1/scans",
    operation_id = "ingestScan",
    tag = "Scans",
    security(("BearerAuth" = []), ("ApiKeyAuth" = [])),
    params(
        ("Idempotency-Key" = Option<String>, Header, description = "Optional client idempotency key preventing duplicate writes on CI retries", max_length = 128, pattern = r"^[A-Za-z0-9._:/\-]*$")
    ),
    request_body = IngestScanRequest,
    responses(
        (status = 429, description = "Ingestion capacity exhausted", body = crate::error::ErrorResponse),
        (status = 409, description = "Idempotency key reused", body = crate::error::ErrorResponse),
        (status = 201, description = "Scan persisted and rollups queued", body = ScanRecordSummary),
        (status = 400, description = "Malformed JSON or header", body = crate::error::ErrorResponse),
        (status = 401, description = "Authentication required", body = crate::error::ErrorResponse),
        (status = 403, description = "Insufficient RBAC privileges", body = crate::error::ErrorResponse),
        (status = 415, description = "Unsupported Media Type", body = crate::error::ErrorResponse),
        (status = 422, description = "Validation error", body = crate::error::ErrorResponse)
    )
)]
pub async fn ingest_scan(
    State(state): State<AppState>,
    AuthUser(caller): AuthUser,
    headers: HeaderMap,
    AppJson(payload): AppJson<IngestScanRequest>,
) -> AppResult<(StatusCode, Json<ScanRecordSummary>)> {
    let idempotency_key = headers
        .get("idempotency-key")
        .and_then(|v| v.to_str().ok())
        .map(|s| s.trim().to_string())
        .filter(|s| !s.is_empty());

    let summary = state
        .scans
        .ingest_scan(&caller, idempotency_key, payload)
        .await?;
    state.metrics.scans_ingested_total.inc();
    Ok((StatusCode::CREATED, Json(summary)))
}

/// Bulk-ingest up to 100 repository scans in a single request (`POST /api/v1/scans/batch`).
#[utoipa::path(
    post,
    path = "/api/v1/scans/batch",
    operation_id = "ingestScanBatch",
    tag = "Scans",
    security(("BearerAuth" = []), ("ApiKeyAuth" = [])),
    request_body = BatchScanRequest,
    responses(
        (status = 429, description = "Ingestion capacity exhausted", body = crate::error::ErrorResponse),
        (status = 409, description = "Idempotency key reused", body = crate::error::ErrorResponse),
        (status = 201, description = "Batch scans persisted", body = BatchScanResponse),
        (status = 400, description = "Malformed JSON", body = crate::error::ErrorResponse),
        (status = 401, description = "Authentication required", body = crate::error::ErrorResponse),
        (status = 403, description = "Insufficient RBAC privileges", body = crate::error::ErrorResponse),
        (status = 415, description = "Unsupported Media Type", body = crate::error::ErrorResponse),
        (status = 422, description = "Validation error", body = crate::error::ErrorResponse)
    )
)]
pub async fn ingest_scan_batch(
    State(state): State<AppState>,
    AuthUser(caller): AuthUser,
    AppJson(batch): AppJson<BatchScanRequest>,
) -> AppResult<(StatusCode, Json<BatchScanResponse>)> {
    let res = state.scans.ingest_batch(&caller, batch).await?;
    state
        .metrics
        .scans_ingested_total
        .inc_by(res.accepted as u64);
    Ok((StatusCode::CREATED, Json(res)))
}

/// List historical repository scans from partitioned storage (`GET /api/v1/scans`).
#[utoipa::path(
    get,
    path = "/api/v1/scans",
    operation_id = "listScans",
    tag = "Scans",
    security(("BearerAuth" = [])),
    params(ScansQueryParams),
    responses(
        (status = 403, description = "Insufficient scope, invalid invitation or untrusted origin", body = crate::error::ErrorResponse),
        (status = 200, description = "Paginated historical scans", body = ScansListResponse),
        (status = 400, description = "Invalid query parameter", body = crate::error::ErrorResponse),
        (status = 401, description = "Authentication required", body = crate::error::ErrorResponse),
        (status = 404, description = "Organization not found", body = crate::error::ErrorResponse),
        (status = 422, description = "Validation error", body = crate::error::ErrorResponse)
    )
)]
pub async fn list_scans(
    State(state): State<AppState>,
    AuthUser(caller): AuthUser,
    AppQuery(params): AppQuery<ScansQueryParams>,
) -> AppResult<Json<ScansListResponse>> {
    validate_query_bounds(
        params.limit,
        None,
        params.team_id,
        state.config.max_page_size,
    )?;
    let org_override = clean_optional_filter("org", params.org, 100)?;
    let cursor = clean_optional_filter("cursor", params.cursor, 256)?;
    let repo = clean_optional_filter("repo", params.repo, 200)?;
    let branch = clean_optional_filter("branch", params.branch, 128)?;
    let org = resolve_org_from_caller_and_query(&caller, org_override.as_deref());
    let q = ScanListQuery {
        repo,
        team_id: params.team_id,
        branch,
        limit: clamp_limit(
            params.limit,
            state.config.default_page_size,
            state.config.max_page_size,
        ),
        cursor,
    };
    let res = state.scans.list_scans(org, q).await?;
    Ok(Json(res))
}

/// Fetch a single persisted scan summary by UUID (`GET /api/v1/scans/{scanUuid}`).
#[utoipa::path(
    get,
    path = "/api/v1/scans/{scanUuid}",
    operation_id = "getScanByUuid",
    tag = "Scans",
    security(("BearerAuth" = [])),
    params(
        ("scanUuid" = Uuid, Path, description = "Scan UUIDv7 identifier")
    ),
    responses(
        (status = 403, description = "Insufficient scope, invalid invitation or untrusted origin", body = crate::error::ErrorResponse),
        (status = 200, description = "Scan summary record", body = ScanRecordSummary),
        (status = 400, description = "Invalid UUID path parameter", body = crate::error::ErrorResponse),
        (status = 401, description = "Authentication required", body = crate::error::ErrorResponse),
        (status = 404, description = "Scan not found", body = crate::error::ErrorResponse)
    )
)]
pub async fn get_scan_by_uuid(
    State(state): State<AppState>,
    AuthUser(caller): AuthUser,
    AppPath(scan_uuid): AppPath<Uuid>,
) -> AppResult<Json<ScanRecordSummary>> {
    let summary = state
        .scans
        .get_scan_by_uuid(&caller.org_slug, scan_uuid)
        .await?;
    Ok(Json(summary))
}

/// Google Cloud Pub/Sub push subscriber receiver (`POST /api/v1/integrations/gcp/pubsub`).
#[utoipa::path(
    post,
    path = "/api/v1/integrations/gcp/pubsub",
    operation_id = "receiveGcpPubSubPush",
    tag = "GCP",
    security(("BearerAuth" = []), ("ApiKeyAuth" = [])),
    request_body = GcpPubSubPushRequest,
    responses(
        (status = 429, description = "Ingestion capacity exhausted", body = crate::error::ErrorResponse),
        (status = 409, description = "Idempotency key reused", body = crate::error::ErrorResponse),
        (status = 200, description = "Pub/Sub message acknowledged and persisted", body = PubSubAckResponse),
        (status = 400, description = "Malformed JSON or base64 payload", body = crate::error::ErrorResponse),
        (status = 401, description = "Authentication required", body = crate::error::ErrorResponse),
        (status = 403, description = "Insufficient RBAC privileges", body = crate::error::ErrorResponse),
        (status = 415, description = "Unsupported Media Type", body = crate::error::ErrorResponse),
        (status = 422, description = "Validation error", body = crate::error::ErrorResponse)
    )
)]
pub async fn receive_gcp_pubsub(
    State(state): State<AppState>,
    AuthUser(caller): AuthUser,
    AppJson(envelope): AppJson<GcpPubSubPushRequest>,
) -> AppResult<Json<PubSubAckResponse>> {
    let ack = state
        .scans
        .handle_gcp_pubsub_push(&caller, envelope)
        .await?;
    state.metrics.scans_ingested_total.inc();
    Ok(Json(ack))
}
