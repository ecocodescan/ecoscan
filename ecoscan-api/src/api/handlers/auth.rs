//! Enterprise authentication, persistent DB session lifecycle, refresh token rotation,
//! and scoped CI/CD API key handlers.

use crate::api::extractors::{AppJson, AppPath, AuthUser, OptionalJson};
use crate::api::AppState;
use crate::application::auth_service::SessionMetadata;
use crate::config::AppConfig;
use crate::domain::models::{
    ApiKeyCreateRequest, ApiKeyCreatedResponse, ApiKeysResponse, AuthCredentials, LogoutResponse,
    RefreshTokenRequest, RegisterPayload, SessionsResponse, UserSession,
};
use crate::error::{AppError, AppResult};
use axum::extract::State;
use axum::http::header::{COOKIE, SET_COOKIE, USER_AGENT};
use axum::http::{HeaderMap, HeaderValue, StatusCode};
use axum::Json;
use uuid::Uuid;

/// Authenticate an EcoScan workspace user and create a persistent session (`POST /api/v1/auth/login`).
#[utoipa::path(
    post,
    path = "/api/v1/auth/login",
    operation_id = "login",
    tag = "Auth",
    request_body = AuthCredentials,
    responses(
        (status = 403, description = "Origin or membership denied", body = crate::error::ErrorResponse),
        (status = 200, description = "Authenticated session with JWT and persistent refresh token", body = UserSession),
        (status = 400, description = "Malformed JSON", body = crate::error::ErrorResponse),
        (status = 401, description = "Invalid credentials", body = crate::error::ErrorResponse),
        (status = 415, description = "Unsupported Media Type", body = crate::error::ErrorResponse),
        (status = 422, description = "Validation error", body = crate::error::ErrorResponse)
    )
)]
pub async fn login(
    State(state): State<AppState>,
    headers: HeaderMap,
    AppJson(creds): AppJson<AuthCredentials>,
) -> AppResult<(HeaderMap, Json<UserSession>)> {
    check_origin(&state.config, &headers)?;
    state.metrics.auth_logins_total.inc();
    let meta = extract_session_meta(&headers);
    let mut session = state.auth.login(creds, meta).await?;
    let mut resp_headers = HeaderMap::new();
    if let Some(rt) = session.refresh_token.take() {
        append_refresh_cookie(&mut resp_headers, &state.config, &rt);
    }
    Ok((resp_headers, Json(session)))
}

/// Register a new EcoScan enterprise user account (`POST /api/v1/auth/register`).
#[utoipa::path(
    post,
    path = "/api/v1/auth/register",
    operation_id = "register",
    tag = "Auth",
    request_body = RegisterPayload,
    responses(
        (status = 403, description = "Origin or membership denied", body = crate::error::ErrorResponse),
        (status = 201, description = "Registered session with JWT and persistent refresh token", body = UserSession),
        (status = 400, description = "Malformed JSON", body = crate::error::ErrorResponse),
        (status = 409, description = "Email already registered", body = crate::error::ErrorResponse),
        (status = 415, description = "Unsupported Media Type", body = crate::error::ErrorResponse),
        (status = 422, description = "Validation error", body = crate::error::ErrorResponse)
    )
)]
pub async fn register(
    State(state): State<AppState>,
    headers: HeaderMap,
    AppJson(payload): AppJson<RegisterPayload>,
) -> AppResult<(StatusCode, HeaderMap, Json<UserSession>)> {
    check_origin(&state.config, &headers)?;
    state.metrics.auth_logins_total.inc();
    let meta = extract_session_meta(&headers);
    let local = matches!(
        state.config.app_env.as_str(),
        "local" | "test" | "development"
    );
    if payload.invitation_code.is_none()
        && (!local
            || !payload
                .organization
                .trim()
                .eq_ignore_ascii_case(&state.config.default_org_slug))
    {
        return Err(AppError::Forbidden(
            "An invitation is required for this organization".into(),
        ));
    }
    let mut session = state.auth.register(payload, meta).await?;
    let mut resp_headers = HeaderMap::new();
    if let Some(rt) = session.refresh_token.take() {
        append_refresh_cookie(&mut resp_headers, &state.config, &rt);
    }
    Ok((StatusCode::CREATED, resp_headers, Json(session)))
}

/// Rotate persistent refresh token and obtain a new short-lived Bearer JWT (`POST /api/v1/auth/refresh`).
#[utoipa::path(
    post,
    path = "/api/v1/auth/refresh",
    operation_id = "refreshSession",
    tag = "Auth",
    request_body = Option<RefreshTokenRequest>,
    responses(
        (status = 415, description = "Expected JSON", body = crate::error::ErrorResponse),
        (status = 403, description = "Origin or membership denied", body = crate::error::ErrorResponse),
        (status = 200, description = "Rotated persistent session with fresh Bearer JWT", body = UserSession),
        (status = 400, description = "Malformed payload", body = crate::error::ErrorResponse),
        (status = 401, description = "Refresh token expired, revoked, or missing", body = crate::error::ErrorResponse),
        (status = 422, description = "Validation error", body = crate::error::ErrorResponse)
    )
)]
pub async fn refresh(
    State(state): State<AppState>,
    headers: HeaderMap,
    OptionalJson(payload): OptionalJson<RefreshTokenRequest>,
) -> AppResult<(HeaderMap, Json<UserSession>)> {
    check_origin(&state.config, &headers)?;
    let raw_token = payload
        .refresh_token
        .filter(|s| !s.trim().is_empty())
        .or_else(|| read_cookie(&headers, &state.config.cookie_name))
        .unwrap_or_default();

    let mut session = state.auth.refresh(&raw_token).await?;
    let mut resp_headers = HeaderMap::new();
    if let Some(rt) = session.refresh_token.take() {
        append_refresh_cookie(&mut resp_headers, &state.config, &rt);
    }
    Ok((resp_headers, Json(session)))
}

/// Retrieve active authenticated user profile and persistent session metadata (`GET /api/v1/auth/me`).
#[utoipa::path(
    get,
    path = "/api/v1/auth/me",
    operation_id = "getCurrentUser",
    tag = "Auth",
    security(("BearerAuth" = [])),
    responses(
        (status = 403, description = "Insufficient scope, invalid invitation or untrusted origin", body = crate::error::ErrorResponse),
        (status = 200, description = "Active authenticated session", body = UserSession),
        (status = 401, description = "Missing, expired, or revoked session", body = crate::error::ErrorResponse)
    )
)]
pub async fn me(
    State(state): State<AppState>,
    AuthUser(caller): AuthUser,
) -> AppResult<Json<UserSession>> {
    let session = state.auth.current_session(&caller).await?;
    Ok(Json(session))
}

/// Revoke current persistent session and clear refresh cookie (`POST /api/v1/auth/logout`).
#[utoipa::path(
    post,
    path = "/api/v1/auth/logout",
    operation_id = "logout",
    tag = "Auth",
    request_body = Option<RefreshTokenRequest>,
    responses(
        (status = 415, description = "Expected JSON", body = crate::error::ErrorResponse),
        (status = 403, description = "Origin or membership denied", body = crate::error::ErrorResponse),
        (status = 200, description = "Session revoked cleanly", body = LogoutResponse),
        (status = 400, description = "Malformed payload", body = crate::error::ErrorResponse),
        (status = 401, description = "Invalid token", body = crate::error::ErrorResponse),
        (status = 422, description = "Validation error", body = crate::error::ErrorResponse)
    )
)]
pub async fn logout(
    State(state): State<AppState>,
    headers: HeaderMap,
    OptionalJson(payload): OptionalJson<RefreshTokenRequest>,
) -> AppResult<(HeaderMap, Json<LogoutResponse>)> {
    check_origin(&state.config, &headers)?;
    let (uid, sid) = extract_optional_bearer_ids(&state, &headers);
    let cookie_rt = read_cookie(&headers, &state.config.cookie_name);
    let raw_rt = payload.refresh_token.or(cookie_rt);

    let res = state.auth.logout(uid, sid, raw_rt.as_deref()).await?;
    let mut resp_headers = HeaderMap::new();
    append_clear_cookie(&mut resp_headers, &state.config);
    Ok((resp_headers, Json(res)))
}

/// List active persistent login sessions for the signed-in user (`GET /api/v1/auth/sessions`).
#[utoipa::path(
    get,
    path = "/api/v1/auth/sessions",
    operation_id = "listSessions",
    tag = "Auth",
    security(("BearerAuth" = [])),
    responses(
        (status = 403, description = "Insufficient scope, invalid invitation or untrusted origin", body = crate::error::ErrorResponse),
        (status = 200, description = "Active persistent sessions", body = SessionsResponse),
        (status = 401, description = "Authentication required", body = crate::error::ErrorResponse)
    )
)]
pub async fn list_sessions(
    State(state): State<AppState>,
    AuthUser(caller): AuthUser,
) -> AppResult<Json<SessionsResponse>> {
    let res = state.auth.list_sessions(&caller).await?;
    Ok(Json(res))
}

/// Revoke a specific persistent user session (`DELETE /api/v1/auth/sessions/{sessionId}`).
#[utoipa::path(
    delete,
    path = "/api/v1/auth/sessions/{sessionId}",
    operation_id = "revokeSession",
    tag = "Auth",
    security(("BearerAuth" = [])),
    params(
        ("sessionId" = Uuid, Path, description = "Session UUID to revoke")
    ),
    responses(
        (status = 403, description = "Insufficient scope, invalid invitation or untrusted origin", body = crate::error::ErrorResponse),
        (status = 200, description = "Session revoked", body = LogoutResponse),
        (status = 400, description = "Invalid UUID", body = crate::error::ErrorResponse),
        (status = 401, description = "Authentication required", body = crate::error::ErrorResponse),
        (status = 404, description = "Session not found", body = crate::error::ErrorResponse)
    )
)]
pub async fn revoke_session(
    State(state): State<AppState>,
    AuthUser(caller): AuthUser,
    AppPath(session_id): AppPath<Uuid>,
) -> AppResult<Json<LogoutResponse>> {
    let res = state.auth.revoke_session_by_id(&caller, session_id).await?;
    Ok(Json(res))
}

/// Issue a scoped CI/CD API key (`POST /api/v1/auth/api-keys`).
#[utoipa::path(
    post,
    path = "/api/v1/auth/api-keys",
    operation_id = "createApiKey",
    tag = "Auth",
    security(("BearerAuth" = [])),
    request_body = ApiKeyCreateRequest,
    responses(
        (status = 201, description = "Scoped API key provisioned (secret shown once)", body = ApiKeyCreatedResponse),
        (status = 400, description = "Malformed JSON", body = crate::error::ErrorResponse),
        (status = 401, description = "Authentication required", body = crate::error::ErrorResponse),
        (status = 403, description = "Insufficient RBAC privileges", body = crate::error::ErrorResponse),
        (status = 415, description = "Unsupported Media Type", body = crate::error::ErrorResponse),
        (status = 422, description = "Validation error", body = crate::error::ErrorResponse)
    )
)]
pub async fn create_api_key(
    State(state): State<AppState>,
    AuthUser(caller): AuthUser,
    AppJson(req): AppJson<ApiKeyCreateRequest>,
) -> AppResult<(StatusCode, Json<ApiKeyCreatedResponse>)> {
    let res = state.auth.create_api_key(&caller, req).await?;
    Ok((StatusCode::CREATED, Json(res)))
}

/// List CI/CD API keys for the authenticated user's organization (`GET /api/v1/auth/api-keys`).
#[utoipa::path(
    get,
    path = "/api/v1/auth/api-keys",
    operation_id = "listApiKeys",
    tag = "Auth",
    security(("BearerAuth" = [])),
    responses(
        (status = 200, description = "Organization API keys", body = ApiKeysResponse),
        (status = 401, description = "Authentication required", body = crate::error::ErrorResponse),
        (status = 403, description = "Insufficient RBAC privileges", body = crate::error::ErrorResponse)
    )
)]
pub async fn list_api_keys(
    State(state): State<AppState>,
    AuthUser(caller): AuthUser,
) -> AppResult<Json<ApiKeysResponse>> {
    let res = state.auth.list_api_keys(&caller).await?;
    Ok(Json(res))
}

fn check_origin(cfg: &AppConfig, headers: &HeaderMap) -> AppResult<()> {
    if let Some(raw) = headers.get(axum::http::header::ORIGIN) {
        if !cfg
            .cors_allowed_origins
            .iter()
            .any(|o| o.as_bytes() == raw.as_bytes() && o.starts_with("https://"))
        {
            return Err(AppError::Forbidden("Untrusted browser origin".into()));
        }
    }
    Ok(())
}

fn extract_session_meta(headers: &HeaderMap) -> SessionMetadata {
    let user_agent = headers
        .get(USER_AGENT)
        .and_then(|v| v.to_str().ok())
        .unwrap_or("ecoscan-client")
        .to_string();
    // Never trust forwarding headers supplied by the caller.
    let ip_address = String::new();
    SessionMetadata {
        user_agent,
        ip_address,
    }
}

fn extract_optional_bearer_ids(
    state: &AppState,
    headers: &HeaderMap,
) -> (Option<Uuid>, Option<Uuid>) {
    let Some(raw) = headers
        .get(axum::http::header::AUTHORIZATION)
        .and_then(|v| v.to_str().ok())
    else {
        return (None, None);
    };
    let Some(token) = raw
        .strip_prefix("Bearer ")
        .or_else(|| raw.strip_prefix("bearer "))
    else {
        return (None, None);
    };
    let Ok(claims) = state.jwt.verify_jwt(token.trim()) else {
        return (None, None);
    };
    (
        Uuid::parse_str(&claims.sub).ok(),
        Uuid::parse_str(&claims.sid).ok(),
    )
}

fn read_cookie(headers: &HeaderMap, name: &str) -> Option<String> {
    let cookie_hdr = headers.get(COOKIE)?.to_str().ok()?;
    for pair in cookie_hdr.split(';') {
        let trimmed = pair.trim();
        if let Some((k, v)) = trimmed.split_once('=') {
            if k.trim() == name {
                let val = v.trim();
                if !val.is_empty() {
                    return Some(val.to_string());
                }
            }
        }
    }
    None
}

fn append_refresh_cookie(headers: &mut HeaderMap, cfg: &AppConfig, token: &str) {
    let max_age = cfg.refresh_ttl_days.saturating_mul(86_400);
    let secure_attr = if cfg.cookie_secure { "; Secure" } else { "" };
    let val = format!(
        "{}={}; HttpOnly{}; Path=/api/v1/auth; SameSite={}; Max-Age={}",
        cfg.cookie_name,
        token,
        secure_attr,
        cfg.cookie_samesite.as_header_value(),
        max_age
    );
    if let Ok(hv) = HeaderValue::from_str(&val) {
        headers.append(SET_COOKIE, hv);
    }
}

fn append_clear_cookie(headers: &mut HeaderMap, cfg: &AppConfig) {
    let secure_attr = if cfg.cookie_secure { "; Secure" } else { "" };
    let val = format!(
        "{}=; HttpOnly{}; Path=/api/v1/auth; SameSite={}; Max-Age=0",
        cfg.cookie_name,
        secure_attr,
        cfg.cookie_samesite.as_header_value()
    );
    if let Ok(hv) = HeaderValue::from_str(&val) {
        headers.append(SET_COOKIE, hv);
    }
}
