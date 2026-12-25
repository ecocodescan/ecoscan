//! Custom Axum extractors guaranteeing JSON [`ErrorResponse`] bodies on every validation,
//! deserialization, query-parse, path-parse, or authentication failure (critical for Schemathesis)
//! plus DB-backed JWT session and scoped API key verification.

use crate::api::AppState;
use crate::application::ports::{CallerContext, RbacRole};
use crate::config::AuthMode;
use crate::domain::validation::validate_clean_text;
use crate::error::{AppError, ErrorResponse};
use axum::body::Bytes;
use axum::extract::rejection::{JsonRejection, PathRejection, QueryRejection};
use axum::extract::{FromRef, FromRequest, FromRequestParts, Path, Query, Request};
use axum::http::request::Parts;
use axum::http::{header, StatusCode};
use axum::response::{IntoResponse, Response};
use axum::Json;
use serde::de::DeserializeOwned;
use uuid::Uuid;

/// JSON extractor returning structured JSON [`ErrorResponse`] on malformed payloads or wrong Content-Type.
#[derive(Debug, Clone)]
pub struct AppJson<T>(pub T);

impl<S, T> FromRequest<S> for AppJson<T>
where
    T: DeserializeOwned,
    S: Send + Sync,
{
    type Rejection = Response;

    async fn from_request(req: Request, state: &S) -> Result<Self, Self::Rejection> {
        match Json::<T>::from_request(req, state).await {
            Ok(Json(value)) => Ok(Self(value)),
            Err(rejection) => {
                let (status, code, msg) = match rejection {
                    JsonRejection::MissingJsonContentType(e) => (
                        StatusCode::UNSUPPORTED_MEDIA_TYPE,
                        "UNSUPPORTED_MEDIA_TYPE",
                        e.body_text(),
                    ),
                    JsonRejection::JsonDataError(e) => (
                        StatusCode::UNPROCESSABLE_ENTITY,
                        "VALIDATION_ERROR",
                        e.body_text(),
                    ),
                    JsonRejection::JsonSyntaxError(e) => {
                        (StatusCode::BAD_REQUEST, "BAD_JSON", e.body_text())
                    }
                    other if other.status() == StatusCode::PAYLOAD_TOO_LARGE => (
                        StatusCode::PAYLOAD_TOO_LARGE,
                        "PAYLOAD_TOO_LARGE",
                        "Body limit exceeded".into(),
                    ),
                    other => (StatusCode::BAD_REQUEST, "BAD_REQUEST", other.body_text()),
                };
                Err(json_error_response(status, code, msg))
            }
        }
    }
}

/// Optional JSON extractor: returns `T::default()` when request body is empty, or validates JSON.
#[derive(Debug, Clone)]
pub struct OptionalJson<T>(pub T);

impl<S, T> FromRequest<S> for OptionalJson<T>
where
    T: DeserializeOwned + Default,
    S: Send + Sync,
{
    type Rejection = Response;

    async fn from_request(req: Request, state: &S) -> Result<Self, Self::Rejection> {
        let bytes = Bytes::from_request(req, state).await.map_err(|e| {
            json_error_response(StatusCode::BAD_REQUEST, "BAD_REQUEST", e.body_text())
        })?;
        if bytes.iter().all(|b| b.is_ascii_whitespace()) {
            return Ok(Self(T::default()));
        }
        let val: serde_json::Value = serde_json::from_slice(&bytes)
            .map_err(|e| json_error_response(StatusCode::BAD_REQUEST, "BAD_JSON", e.to_string()))?;
        if val.is_null() {
            return Ok(Self(T::default()));
        }
        serde_json::from_value::<T>(val).map(Self).map_err(|e| {
            json_error_response(
                StatusCode::UNPROCESSABLE_ENTITY,
                "VALIDATION_ERROR",
                e.to_string(),
            )
        })
    }
}

/// Query parameter extractor returning JSON [`ErrorResponse`] instead of plain text on parse error.
#[derive(Debug, Clone)]
pub struct AppQuery<T>(pub T);

impl<S, T> FromRequestParts<S> for AppQuery<T>
where
    T: DeserializeOwned,
    S: Send + Sync,
{
    type Rejection = Response;

    async fn from_request_parts(parts: &mut Parts, state: &S) -> Result<Self, Self::Rejection> {
        match Query::<T>::from_request_parts(parts, state).await {
            Ok(Query(value)) => Ok(Self(value)),
            Err(rejection) => {
                let msg = match rejection {
                    QueryRejection::FailedToDeserializeQueryString(e) => e.body_text(),
                    other => other.body_text(),
                };
                Err(json_error_response(
                    StatusCode::BAD_REQUEST,
                    "INVALID_QUERY",
                    msg,
                ))
            }
        }
    }
}

/// Path parameter extractor returning JSON [`ErrorResponse`] on malformed path parameters.
#[derive(Debug, Clone)]
pub struct AppPath<T>(pub T);

impl<S, T> FromRequestParts<S> for AppPath<T>
where
    T: DeserializeOwned + Send,
    S: Send + Sync,
{
    type Rejection = Response;

    async fn from_request_parts(parts: &mut Parts, state: &S) -> Result<Self, Self::Rejection> {
        match Path::<T>::from_request_parts(parts, state).await {
            Ok(Path(value)) => Ok(Self(value)),
            Err(rejection) => {
                let msg = match rejection {
                    PathRejection::FailedToDeserializePathParams(e) => e.body_text(),
                    other => other.body_text(),
                };
                Err(json_error_response(
                    StatusCode::BAD_REQUEST,
                    "INVALID_PATH",
                    msg,
                ))
            }
        }
    }
}

/// Resolves caller identity from Bearer JWT (with active DB session validation),
/// scoped CI API key (`X-Ecoscan-Api-Key`), or sandbox-only local fallback.
#[derive(Debug, Clone)]
pub struct AuthUser(pub CallerContext);

impl<S> FromRequestParts<S> for AuthUser
where
    AppState: FromRef<S>,
    S: Send + Sync,
{
    type Rejection = Response;

    async fn from_request_parts(parts: &mut Parts, state: &S) -> Result<Self, Self::Rejection> {
        let app_state = AppState::from_ref(state);
        let checked = |caller: CallerContext| {
            app_state
                .admission
                .authenticated(&caller)
                .map_err(IntoResponse::into_response)?;
            Ok(Self(caller))
        };
        let request_id = parts
            .headers
            .get("x-request-id")
            .and_then(|v| v.to_str().ok())
            .unwrap_or("req-unknown")
            .to_string();

        let requested_org = parts
            .headers
            .get("x-ecoscan-org")
            .and_then(|v| v.to_str().ok())
            .map(str::trim)
            .filter(|s| !s.is_empty() && validate_clean_text("X-Ecoscan-Org", s, 1, 100).is_ok())
            .map(|s| s.to_ascii_lowercase())
            .unwrap_or_else(|| app_state.config.default_org_slug.clone());

        // 1. Check Bearer JWT if provided + verify persisted session is not revoked
        if let Some(auth_hdr) = parts.headers.get(header::AUTHORIZATION) {
            let raw = auth_hdr.to_str().map_err(|_| {
                AppError::Unauthorized("Malformed Authorization header".into()).into_response()
            })?;
            if let Some(token) = raw
                .strip_prefix("Bearer ")
                .or_else(|| raw.strip_prefix("bearer "))
            {
                if let Some(provider) = app_state.federation.as_ref().filter(|_| {
                    jsonwebtoken::decode_header(token.trim())
                        .is_ok_and(|h| h.alg == jsonwebtoken::Algorithm::RS256)
                }) {
                    return checked(
                        provider
                            .verify(&app_state.pools.primary, token.trim(), request_id)
                            .await
                            .map_err(IntoResponse::into_response)?,
                    );
                }
                let claims = app_state
                    .jwt
                    .verify_jwt(token.trim())
                    .map_err(IntoResponse::into_response)?;
                let sid = Uuid::parse_str(&claims.sid).map_err(|_| {
                    AppError::Unauthorized("JWT missing valid session identifier".into())
                        .into_response()
                })?;
                let active_session = app_state
                    .auth
                    .validate_active_session(sid)
                    .await
                    .map_err(IntoResponse::into_response)?;
                if !active_session.as_ref().is_some_and(|session| {
                    session.user.id.to_string() == claims.sub
                        && session.user.org_slug == claims.org
                        && session.user.rbac_role.as_str() == claims.role
                }) {
                    return Err(AppError::Unauthorized(
                        "Session has been revoked or expired; sign in again".into(),
                    )
                    .into_response());
                }
                return checked(app_state.jwt.caller_from_claims(claims, request_id));
            }
            return Err(AppError::Unauthorized(
                "Authorization header must use Bearer scheme".into(),
            )
            .into_response());
        }

        // 2. Check static bootstrap or DB-backed CI ingestion API key (`X-Ecoscan-Api-Key`)
        if let Some(api_key_hdr) = parts.headers.get("x-ecoscan-api-key") {
            if parts.method != axum::http::Method::POST
                || !matches!(
                    parts.uri.path(),
                    "/api/v1/scan-jobs"
                        | "/api/v1/scans"
                        | "/api/v1/scans/batch"
                        | "/api/v1/integrations/gcp/pubsub"
                )
            {
                return Err(
                    AppError::Forbidden("Ingestion keys are write-only".into()).into_response()
                );
            }
            let raw = api_key_hdr.to_str().map_err(|_| {
                AppError::Unauthorized("Malformed X-Ecoscan-Api-Key header".into()).into_response()
            })?;
            if app_state.jwt.verify_ingest_api_key(raw) {
                return checked(CallerContext {
                    key_id: None,
                    user_id: None,
                    session_id: None,
                    email: "ci-scanner@ecoscan.internal".to_string(),
                    org_slug: app_state.config.default_org_slug.clone(),
                    role: RbacRole::CiScanner,
                    authenticated: true,
                    request_id,
                });
            }
            if let Some(db_key) = app_state
                .auth
                .authenticate_db_api_key(raw)
                .await
                .map_err(IntoResponse::into_response)?
            {
                return checked(CallerContext {
                    key_id: Some(db_key.key_id),
                    user_id: None,
                    session_id: None,
                    email: format!("api-key:{}", db_key.key_id),
                    org_slug: db_key.org_slug,
                    role: RbacRole::CiScanner,
                    authenticated: true,
                    request_id,
                });
            }
            return Err(AppError::Unauthorized("Invalid X-Ecoscan-Api-Key".into()).into_response());
        }

        // 4. Enforce or permit unauthenticated access depending on `AUTH_MODE`
        match app_state.config.auth_mode {
            AuthMode::Enforced => Err(AppError::Unauthorized(
                "Missing Bearer JWT or scoped ingestion credential".to_string(),
            )
            .into_response()),
            AuthMode::Permissive => Ok(Self(CallerContext {
                key_id: None,
                user_id: None,
                session_id: None,
                email: "anonymous-permissive@ecoscan.local".to_string(),
                org_slug: requested_org,
                role: RbacRole::OrgAdmin,
                authenticated: false,
                request_id,
            })),
        }
    }
}

/// Optional org header extraction for unauthenticated public/permissive contexts.
pub fn resolve_org_from_caller_and_query<'a>(
    caller: &'a CallerContext,
    query_org: Option<&'a str>,
) -> &'a str {
    if caller.authenticated {
        return &caller.org_slug;
    }
    query_org
        .map(str::trim)
        .filter(|s| !s.is_empty() && !s.contains('\0'))
        .unwrap_or(&caller.org_slug)
}

pub fn json_error_response(status: StatusCode, code: &str, message: String) -> Response {
    let payload = ErrorResponse {
        code: code.to_string(),
        message,
        status: status.as_u16(),
        request_id: crate::error::REQUEST_ID.try_with(Clone::clone).ok(),
    };
    (status, Json(payload)).into_response()
}
