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

/// Authenticate an Ecoscan workspace user and create a persistent session (`POST /api/v1/auth/login`).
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

/// Register a new Ecoscan enterprise user account (`POST /api/v1/auth/register`).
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

#[derive(serde::Deserialize, utoipa::ToSchema, Clone, Copy)]
#[serde(rename_all = "snake_case")]
pub enum AccountAction {
    Invite,
    Revoke,
    Recover,
    Role,
}
#[derive(serde::Deserialize, utoipa::ToSchema)]
#[serde(deny_unknown_fields)]
pub struct AccountChange {
    pub action: AccountAction,
    #[schema(format=Email)]
    pub email: String,
    pub role: Option<String>,
}
#[derive(serde::Serialize, utoipa::ToSchema)]
pub struct AccountReceipt {
    pub updated: bool,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub code: Option<String>,
}
#[derive(serde::Deserialize, utoipa::ToSchema)]
#[serde(deny_unknown_fields)]
pub struct Recovery {
    #[schema(format=Email)]
    pub email: String,
    pub code: String,
    #[schema(min_length = 8, max_length = 256)]
    pub password: String,
}

#[utoipa::path(post,path="/api/v1/auth/accounts",operation_id="manageAccount",tag="Auth",
 security(("BearerAuth"=[])),request_body=AccountChange,responses(
 (status=200,description="Account action completed, optional code displayed once",body=AccountReceipt),
 (status=400,description="Malformed request",body=crate::error::ErrorResponse),
 (status=401,description="Authentication required",body=crate::error::ErrorResponse),
 (status=403,description="Forbidden",body=crate::error::ErrorResponse),
 (status=415,description="Unsupported media type",body=crate::error::ErrorResponse),
 (status=422,description="Invalid fields",body=crate::error::ErrorResponse)))]
pub async fn manage_account(
    State(s): State<AppState>,
    AuthUser(c): AuthUser,
    headers: HeaderMap,
    AppJson(p): AppJson<AccountChange>,
) -> AppResult<Json<AccountReceipt>> {
    use crate::application::ports::RbacRole;
    use AccountAction::*;
    check_origin(&s.config, &headers)?;
    let denied = || AppError::Forbidden("Account action unavailable".into());
    if !c.authenticated
        || c.session_id.is_none()
        || !matches!(c.role, RbacRole::OrgAdmin | RbacRole::PlatformAdmin)
    {
        return Err(denied());
    }
    let email = crate::domain::validation::validate_email("email", &p.email)?;
    let role = p.role.as_deref().unwrap_or("developer");
    if !matches!(
        role,
        "developer" | "viewer" | "security_auditor" | "team_lead" | "sustainability_manager"
    ) || (matches!(p.action, Role) && p.role.is_none())
    {
        return Err(AppError::Validation(
            "Choose a non-administrator user role".into(),
        ));
    }
    let mut tx = s.pools.primary.begin().await?;
    let org: i64 = sqlx::query_scalar("SELECT id FROM organizations WHERE slug=$1 FOR UPDATE")
        .bind(&c.org_slug)
        .fetch_one(&mut *tx)
        .await?;
    let (random, _) = s.jwt.generate_refresh_token();
    let raw = format!("eco_code_{}", random.trim_start_matches("eco_rt_"));
    let hash = s.jwt.hash_token_hex(&raw);
    let mut code = None;
    let action = match p.action {
        Invite | Revoke => {
            sqlx::query("DELETE FROM registration_invites WHERE org_slug=$1 AND email_lower=$2")
                .bind(&c.org_slug)
                .bind(&email)
                .execute(&mut *tx)
                .await?;
            if matches!(p.action, Invite) {
                sqlx::query("INSERT INTO registration_invites(token_hash,org_slug,email_lower,role,expires_at) VALUES($1,$2,$3,$4,now()+interval '24 hours')").bind(hash).bind(&c.org_slug).bind(&email).bind(role).execute(&mut *tx).await?;
                code = Some(raw);
                "invitation.issued"
            } else {
                sqlx::query("DELETE FROM password_recovery WHERE user_id IN (SELECT id FROM users WHERE org_id=$1 AND email_lower=$2)").bind(org).bind(&email).execute(&mut *tx).await?;
                "codes.revoked"
            }
        }
        Recover | Role => {
            let id:Uuid=sqlx::query_scalar("SELECT id FROM users WHERE org_id=$1 AND email_lower=$2 AND is_active AND rbac_role IN ('developer','team_lead','viewer','sustainability_manager','security_auditor') FOR UPDATE").bind(org).bind(&email).fetch_optional(&mut *tx).await?.ok_or_else(denied)?;
            sqlx::query("DELETE FROM password_recovery WHERE user_id=$1")
                .bind(id)
                .execute(&mut *tx)
                .await?;
            if matches!(p.action, Recover) {
                sqlx::query(
                    "INSERT INTO password_recovery VALUES($1,$2,now()+interval '15 minutes')",
                )
                .bind(id)
                .bind(hash)
                .execute(&mut *tx)
                .await?;
                code = Some(raw);
                "recovery.issued"
            } else {
                sqlx::query("UPDATE users SET role=$2,rbac_role=$2,updated_at=now() WHERE id=$1")
                    .bind(id)
                    .bind(role)
                    .execute(&mut *tx)
                    .await?;
                revoke_sessions(&mut tx, id).await?;
                "role.updated"
            }
        }
    };
    sqlx::query("INSERT INTO audit_events(org_id,actor_user_id,actor_email,action,resource_type,resource_id,request_id,metadata_json) VALUES($1,$2,$3,$4,'account',$5,$6,$7)")
      .bind(org).bind(c.user_id).bind(c.email).bind(action).bind(email).bind(c.request_id).bind(serde_json::json!({"role":p.role})).execute(&mut *tx).await?;
    tx.commit().await?;
    Ok(Json(AccountReceipt {
        updated: true,
        code,
    }))
}

async fn revoke_sessions(
    tx: &mut sqlx::Transaction<'_, sqlx::Postgres>,
    id: Uuid,
) -> AppResult<()> {
    sqlx::query(
        "UPDATE user_sessions SET revoked_at=now() WHERE user_id=$1 AND revoked_at IS NULL",
    )
    .bind(id)
    .execute(&mut **tx)
    .await?;
    Ok(())
}

#[utoipa::path(post,path="/api/v1/auth/recover",operation_id="recoverPassword",tag="Auth",request_body=Recovery,responses(
 (status=200,description="Password changed and sessions revoked",body=AccountReceipt),
 (status=400,description="Malformed request",body=crate::error::ErrorResponse),
 (status=403,description="Invalid or expired code",body=crate::error::ErrorResponse),
 (status=415,description="Unsupported media type",body=crate::error::ErrorResponse),
 (status=422,description="Invalid fields",body=crate::error::ErrorResponse)))]
pub async fn recover_password(
    State(s): State<AppState>,
    headers: HeaderMap,
    AppJson(p): AppJson<Recovery>,
) -> AppResult<Json<AccountReceipt>> {
    use crate::domain::validation::{validate_clean_text, validate_email};
    check_origin(&s.config, &headers)?;
    let email = validate_email("email", &p.email)?;
    validate_clean_text("password", &p.password, 8, 256)?;
    validate_clean_text("code", &p.code, 1, 128)?;
    let digest = s.jwt.hash_token_hex(p.code.trim());
    let invalid = || AppError::Forbidden("Invalid or expired recovery code".into());
    let mut tx = s.pools.primary.begin().await?;
    let (id,org):(Uuid,i64)=sqlx::query_as("SELECT u.id,u.org_id FROM users u JOIN password_recovery r ON r.user_id=u.id WHERE u.email_lower=$1 AND r.token_hash=$2 AND r.expires_at>now() AND u.is_active AND u.rbac_role IN ('developer','team_lead','viewer','sustainability_manager','security_auditor') FOR UPDATE OF u")
      .bind(&email).bind(&digest).fetch_optional(&mut *tx).await?.ok_or_else(invalid)?;
    let deleted=sqlx::query("DELETE FROM password_recovery WHERE user_id=$1 AND token_hash=$2 AND expires_at>clock_timestamp()").bind(id).bind(digest).execute(&mut *tx).await?;
    if deleted.rows_affected() != 1 {
        return Err(invalid());
    }
    let hash = s
        .auth
        .password_work(move |crypto| crypto.hash_password(&p.password))
        .await?;
    sqlx::query("UPDATE users SET password_hash=$2,updated_at=now() WHERE id=$1")
        .bind(id)
        .bind(hash)
        .execute(&mut *tx)
        .await?;
    revoke_sessions(&mut tx, id).await?;
    sqlx::query("INSERT INTO audit_events(org_id,actor_user_id,actor_email,action,resource_type,resource_id,request_id) VALUES($1,$2,$3,'recovery.completed','account',$3,$4)").bind(org).bind(id).bind(email).bind(Uuid::new_v4().to_string()).execute(&mut *tx).await?;
    tx.commit().await?;
    Ok(Json(AccountReceipt {
        updated: true,
        code: None,
    }))
}
