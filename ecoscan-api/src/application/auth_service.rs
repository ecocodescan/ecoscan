//! Enterprise authentication, persistent DB session management, refresh token rotation,
//! and scoped CI API key provisioning.

use crate::application::ports::{
    CallerContext, NewSessionInput, NewUserInput, RbacRole, StoredApiKeyCaller, StoredSessionUser,
    StoredUser, TelemetryRepository,
};
use crate::domain::models::{
    ApiKeyCreateRequest, ApiKeyCreatedResponse, ApiKeysResponse, AuthCredentials, LogoutResponse,
    RegisterPayload, SessionsResponse, UserSession,
};
use crate::domain::scoring::extract_initials;
use crate::domain::validation::{
    validate_auth_credentials, validate_clean_text, validate_register_payload,
};
use crate::error::{AppError, AppResult};
use crate::infrastructure::auth::PasswordAndJwtManager;
use std::sync::Arc;
use time::{Duration, OffsetDateTime};
use uuid::Uuid;

/// HTTP client context metadata attached to persisted refresh sessions.
#[derive(Debug, Clone, Default)]
pub struct SessionMetadata {
    pub user_agent: String,
    pub ip_address: String,
}

/// Coordinates password hashing/verification, user provisioning, JWT issuance, and persistent sessions.
#[derive(Clone)]
pub struct AuthService {
    repo: Arc<dyn TelemetryRepository>,
    crypto: Arc<PasswordAndJwtManager>,
    password_workers: Arc<tokio::sync::Semaphore>,
}

impl AuthService {
    /// Creates a new [`AuthService`].
    pub fn new(repo: Arc<dyn TelemetryRepository>, crypto: Arc<PasswordAndJwtManager>) -> Self {
        Self {
            repo,
            crypto,
            password_workers: Arc::new(tokio::sync::Semaphore::new(4)),
        }
    }

    pub(crate) async fn password_work<T: Send + 'static>(
        &self,
        job: impl FnOnce(&PasswordAndJwtManager) -> AppResult<T> + Send + 'static,
    ) -> AppResult<T> {
        let permit = self
            .password_workers
            .clone()
            .try_acquire_owned()
            .map_err(|_| AppError::RateLimited)?;
        let crypto = self.crypto.clone();
        tokio::task::spawn_blocking(move || {
            let _permit = permit;
            job(&crypto)
        })
        .await
        .map_err(|_| AppError::Internal("Password worker unavailable".into()))?
    }

    /// Authenticates an enterprise user, persists a refresh session row, and issues JWT + refresh tokens.
    ///
    /// # Errors
    /// Returns [`AppError::Unauthorized`] for invalid credentials or inactive accounts.
    pub async fn login(
        &self,
        creds: AuthCredentials,
        meta: SessionMetadata,
    ) -> AppResult<UserSession> {
        let email = validate_auth_credentials(&creds)?;
        let Some(user) = self.repo.find_user_by_email(&email).await? else {
            return Err(AppError::Unauthorized(
                "Invalid email or password".to_string(),
            ));
        };
        let hash = user.password_hash.clone();
        if !self
            .password_work(move |crypto| crypto.verify_password(&creds.password, &hash))
            .await?
        {
            return Err(AppError::Unauthorized(
                "Invalid email or password".to_string(),
            ));
        }

        self.issue_persistent_session(user, meta).await
    }

    /// Registers a new user account with Argon2id hashing and persists an initial authenticated session.
    ///
    /// # Errors
    /// Returns [`AppError::Conflict`] if an account already exists for that work email.
    pub async fn register(
        &self,
        payload: RegisterPayload,
        meta: SessionMetadata,
    ) -> AppResult<UserSession> {
        let email = validate_register_payload(&payload)?;
        let password = payload.password;
        let password_hash = self
            .password_work(move |crypto| crypto.hash_password(&password))
            .await?;
        let invitation = payload
            .invitation_code
            .map(|s| self.crypto.hash_token_hex(s.trim()));
        let full_name = payload.full_name.trim().to_string();
        let initials = extract_initials(&full_name);
        let org_slug = payload.organization.trim().to_ascii_lowercase();

        let created = self
            .repo
            .create_user(NewUserInput {
                org_slug: &org_slug,
                full_name: &full_name,
                initials: &initials,
                email: &email,
                invitation_hash: invitation.as_deref(),
                password_hash: &password_hash,
            })
            .await
            .map_err(|err| match err {
                AppError::Conflict(_) => {
                    AppError::Conflict(format!("Account already registered for {email}"))
                }
                other => other,
            })?;

        self.issue_persistent_session(created, meta).await
    }

    /// Rotates a persisted refresh token and mints a fresh short-lived JWT access token.
    ///
    /// # Errors
    /// Returns [`AppError::Unauthorized`] when the refresh token is missing, expired, or revoked.
    pub async fn refresh(&self, raw_refresh_token: &str) -> AppResult<UserSession> {
        let trimmed = raw_refresh_token.trim();
        if trimmed.len() < 16 {
            return Err(AppError::Unauthorized(
                "Missing or invalid refresh token".to_string(),
            ));
        }
        let old_hash = self.crypto.hash_token_hex(trimmed);
        let (new_refresh, new_hash) = self.crypto.generate_refresh_token();
        let new_expires_at =
            OffsetDateTime::now_utc() + Duration::days(self.crypto.refresh_ttl_days());

        let Some(rotated) = self
            .repo
            .rotate_refresh_session(&old_hash, &new_hash, new_expires_at)
            .await?
        else {
            return Err(AppError::Unauthorized(
                "Refresh session expired or revoked; sign in again".to_string(),
            ));
        };

        let access_token = self.crypto.issue_jwt(
            rotated.user.id,
            rotated.session_id,
            &rotated.user.email,
            &rotated.user.org_slug,
            rotated.user.rbac_role,
        )?;

        Ok(self.build_user_session(rotated.user, rotated.session_id, access_token, new_refresh))
    }

    /// Returns live session profile for an authenticated caller (`GET /api/v1/auth/me`).
    pub async fn current_session(&self, caller: &CallerContext) -> AppResult<UserSession> {
        if !caller.authenticated {
            return Err(AppError::Unauthorized(
                "Authentication required".to_string(),
            ));
        }
        let Some(sid) = caller.session_id else {
            return Err(AppError::Unauthorized(
                "Active persistent session required".to_string(),
            ));
        };
        let Some(stored) = self.repo.find_active_session_by_id(sid).await? else {
            return Err(AppError::Unauthorized(
                "Session expired or revoked".to_string(),
            ));
        };

        Ok(UserSession {
            name: stored.user.full_name,
            initials: stored.user.initials,
            email: stored.user.email,
            role: stored.user.display_role,
            organization: stored.user.org_slug,
            authenticated: true,
            session_id: Some(stored.session_id),
            access_token: None,
            refresh_token: None,
            token_type: Some("Bearer".to_string()),
            expires_in: Some(self.crypto.ttl_seconds()),
            refresh_expires_in: Some(self.crypto.refresh_ttl_seconds()),
        })
    }

    /// Verifies that a JWT's persistent session `sid` is still active in PostgreSQL.
    pub async fn validate_active_session(
        &self,
        session_id: Uuid,
    ) -> AppResult<Option<StoredSessionUser>> {
        self.repo.find_active_session_by_id(session_id).await
    }

    /// Resolves a database-stored CI/CD ingestion API key via its SHA-256 digest.
    pub async fn authenticate_db_api_key(
        &self,
        raw_api_key: &str,
    ) -> AppResult<Option<StoredApiKeyCaller>> {
        let digest = self.crypto.hash_token_hex(raw_api_key);
        self.repo.authenticate_api_key_sha256(&digest).await
    }

    /// Revokes the caller's session or cookie refresh session (`POST /api/v1/auth/logout`).
    pub async fn logout(
        &self,
        caller_user_id: Option<Uuid>,
        caller_session_id: Option<Uuid>,
        raw_refresh_token: Option<&str>,
    ) -> AppResult<LogoutResponse> {
        if let (Some(uid), Some(sid)) = (caller_user_id, caller_session_id) {
            let _ = self.repo.revoke_session(uid, sid).await?;
            return Ok(LogoutResponse {
                logged_out: true,
                session_id: Some(sid),
            });
        }
        if let Some(raw_rt) = raw_refresh_token.map(str::trim).filter(|s| !s.is_empty()) {
            let hash = self.crypto.hash_token_hex(raw_rt);
            let revoked_sid = self.repo.revoke_session_by_refresh_hash(&hash).await?;
            return Ok(LogoutResponse {
                logged_out: true,
                session_id: revoked_sid,
            });
        }
        Ok(LogoutResponse {
            logged_out: true,
            session_id: None,
        })
    }

    /// Lists active persistent sessions owned by the authenticated user.
    pub async fn list_sessions(&self, caller: &CallerContext) -> AppResult<SessionsResponse> {
        let Some(uid) = caller.user_id else {
            return Err(AppError::Unauthorized(
                "User authentication required".to_string(),
            ));
        };
        let items = self.repo.list_user_sessions(uid, caller.session_id).await?;
        Ok(SessionsResponse { items })
    }

    /// Revokes a specific persistent session owned by the authenticated user.
    pub async fn revoke_session_by_id(
        &self,
        caller: &CallerContext,
        target_session_id: Uuid,
    ) -> AppResult<LogoutResponse> {
        let Some(uid) = caller.user_id else {
            return Err(AppError::Unauthorized(
                "User authentication required".to_string(),
            ));
        };
        let revoked = self.repo.revoke_session(uid, target_session_id).await?;
        if !revoked {
            return Err(AppError::NotFound(format!(
                "Active session '{target_session_id}' not found"
            )));
        }
        Ok(LogoutResponse {
            logged_out: true,
            session_id: Some(target_session_id),
        })
    }

    /// Issues a scoped CI/CD API key for the caller's organization.
    pub async fn create_api_key(
        &self,
        caller: &CallerContext,
        req: ApiKeyCreateRequest,
    ) -> AppResult<ApiKeyCreatedResponse> {
        if !caller.authenticated
            || !matches!(caller.role, RbacRole::OrgAdmin | RbacRole::PlatformAdmin)
        {
            return Err(AppError::Forbidden(
                "OrgAdmin or PlatformAdmin privileges required to issue API keys".to_string(),
            ));
        }
        validate_clean_text("name", &req.name, 1, 120)?;
        if let Some(days) = req.expires_in_days {
            if !(1..=365).contains(&days) {
                return Err(AppError::Validation(
                    "Field `expiresInDays` must be between 1 and 365 days".to_string(),
                ));
            }
        }
        let expires_at = req
            .expires_in_days
            .map(|days| OffsetDateTime::now_utc() + Duration::days(days));
        let (raw_secret, prefix, digest) = self.crypto.generate_api_key();

        let mut scopes = vec!["scans:write".to_string()];
        for (name, value, max) in [("team", req.team, 160), ("repository", req.repository, 200)] {
            if let Some(v) = value {
                validate_clean_text(name, &v, 1, max)?;
                scopes.push(format!("{name}:{}", v.trim()));
            }
        }
        let mut created = self
            .repo
            .create_api_key(
                caller,
                req.name.trim(),
                &prefix,
                &digest,
                scopes,
                expires_at,
            )
            .await?;
        created.api_key = raw_secret;
        Ok(created)
    }

    /// Lists organization CI/CD API key metadata without secrets.
    pub async fn list_api_keys(&self, caller: &CallerContext) -> AppResult<ApiKeysResponse> {
        if !caller.authenticated
            || !matches!(caller.role, RbacRole::OrgAdmin | RbacRole::PlatformAdmin)
        {
            return Err(AppError::Forbidden(
                "OrgAdmin or PlatformAdmin privileges required".to_string(),
            ));
        }
        self.repo.list_api_keys(&caller.org_slug).await
    }

    async fn issue_persistent_session(
        &self,
        user: StoredUser,
        meta: SessionMetadata,
    ) -> AppResult<UserSession> {
        let session_id = Uuid::now_v7();
        let family_id = Uuid::now_v7();
        let (refresh_token, refresh_hash) = self.crypto.generate_refresh_token();
        let expires_at = OffsetDateTime::now_utc() + Duration::days(self.crypto.refresh_ttl_days());

        self.repo
            .create_user_session(NewSessionInput {
                session_id,
                user_id: user.id,
                org_id: user.org_id,
                family_id,
                refresh_token_hash: refresh_hash,
                user_agent: truncate_meta(&meta.user_agent, 256),
                ip_address: truncate_meta(&meta.ip_address, 64),
                expires_at,
            })
            .await?;

        let access_token = self.crypto.issue_jwt(
            user.id,
            session_id,
            &user.email,
            &user.org_slug,
            user.rbac_role,
        )?;

        Ok(self.build_user_session(user, session_id, access_token, refresh_token))
    }

    fn build_user_session(
        &self,
        user: StoredUser,
        session_id: Uuid,
        access_token: String,
        refresh_token: String,
    ) -> UserSession {
        UserSession {
            name: user.full_name,
            initials: user.initials,
            email: user.email,
            role: user.display_role,
            organization: user.org_slug,
            authenticated: true,
            session_id: Some(session_id),
            access_token: Some(access_token),
            refresh_token: Some(refresh_token),
            token_type: Some("Bearer".to_string()),
            expires_in: Some(self.crypto.ttl_seconds()),
            refresh_expires_in: Some(self.crypto.refresh_ttl_seconds()),
        }
    }
}

fn truncate_meta(raw: &str, max_chars: usize) -> String {
    raw.trim().chars().take(max_chars).collect()
}
