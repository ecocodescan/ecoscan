//! Argon2id password hashing, hardened HS256 JWT issuance/verification (`jti`, `sid`, `nbf`),
//! cryptographically random persistent refresh tokens, SHA-256 CI API keys,
//! and Google Cloud IAP / OIDC header parsing.

use crate::application::ports::{CallerContext, RbacRole};
use crate::config::AppConfig;
use crate::error::{AppError, AppResult};
use argon2::password_hash::{PasswordHash, PasswordHasher, PasswordVerifier, SaltString};
use argon2::Argon2;
use base64::engine::general_purpose::URL_SAFE_NO_PAD;
use base64::Engine;
use jsonwebtoken::{decode, encode, Algorithm, DecodingKey, EncodingKey, Header, Validation};
use rand_core::{OsRng, RngCore};
use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};
use time::OffsetDateTime;
use uuid::Uuid;
use zeroize::Zeroizing;

/// Hardened JWT claims embedded in Ecoscan enterprise access tokens.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct JwtClaims {
    pub sub: String,
    pub sid: String,
    pub jti: String,
    pub email: String,
    pub org: String,
    pub role: String,
    pub iss: String,
    pub aud: String,
    pub iat: usize,
    pub nbf: usize,
    pub exp: usize,
}

/// Manages password hashing (Argon2id), JWT signing/validation, refresh tokens, and CI API keys.
#[derive(Clone)]
pub struct PasswordAndJwtManager {
    previous: Option<Zeroizing<String>>,
    jwt_secret: Zeroizing<String>,
    issuer: String,
    audience: String,
    ttl_seconds: u64,
    refresh_ttl_days: u64,
    ingest_api_key_sha256: Option<[u8; 32]>,
}

impl PasswordAndJwtManager {
    /// Creates a new manager from [`AppConfig`].
    pub fn from_config(cfg: &AppConfig) -> Self {
        let ingest_api_key_sha256 = cfg
            .ingest_api_key
            .as_ref()
            .map(|k| sha256_bytes(k.as_bytes()));
        Self {
            previous: cfg.previous_jwt_secret.clone(),
            jwt_secret: cfg.jwt_secret.clone(),
            issuer: cfg.jwt_issuer.clone(),
            audience: cfg.jwt_audience.clone(),
            ttl_seconds: cfg.jwt_ttl_seconds,
            refresh_ttl_days: cfg.refresh_ttl_days,
            ingest_api_key_sha256,
        }
    }

    pub const fn ttl_seconds(&self) -> u64 {
        self.ttl_seconds
    }

    pub const fn refresh_ttl_seconds(&self) -> u64 {
        self.refresh_ttl_days.saturating_mul(86_400)
    }

    pub const fn refresh_ttl_days(&self) -> i64 {
        self.refresh_ttl_days as i64
    }

    /// Hashes a plaintext password using Argon2id with a random cryptographic salt.
    pub fn hash_password(&self, password: &str) -> AppResult<String> {
        let salt = SaltString::generate(&mut OsRng);
        let argon2 = Argon2::default();
        argon2
            .hash_password(password.as_bytes(), &salt)
            .map(|h| h.to_string())
            .map_err(|e| AppError::Internal(format!("Password hashing error: {e}")))
    }

    /// Verifies a plaintext password against a stored PHC Argon2id hash.
    pub fn verify_password(&self, password: &str, stored_phc: &str) -> AppResult<bool> {
        let parsed = PasswordHash::new(stored_phc)
            .map_err(|_| AppError::Unauthorized("Invalid stored credential format".to_string()))?;
        Ok(Argon2::default()
            .verify_password(password.as_bytes(), &parsed)
            .is_ok())
    }

    /// Signs a short-lived HS256 JWT bound to a persisted DB `session_id` (`sid`) and unique `jti`.
    pub fn issue_jwt(
        &self,
        user_id: Uuid,
        session_id: Uuid,
        email: &str,
        org_slug: &str,
        role: RbacRole,
    ) -> AppResult<String> {
        let now = OffsetDateTime::now_utc().unix_timestamp().max(0) as usize;
        let exp = now.saturating_add(self.ttl_seconds as usize);
        let claims = JwtClaims {
            sub: user_id.to_string(),
            sid: session_id.to_string(),
            jti: Uuid::new_v4().to_string(),
            email: email.to_string(),
            org: org_slug.to_string(),
            role: role.as_str().to_string(),
            iss: self.issuer.clone(),
            aud: self.audience.clone(),
            iat: now,
            nbf: now,
            exp,
        };
        let mut header = Header::new(Algorithm::HS256);
        header.kid = Some(sha256_hex(&self.jwt_secret)[..16].to_string());
        encode(
            &header,
            &claims,
            &EncodingKey::from_secret(self.jwt_secret.as_bytes())
                .map_err(|_| AppError::Internal("Invalid JWT key".into()))?,
        )
        .map_err(|e| AppError::Internal(format!("JWT signing failure: {e}")))
    }

    /// Validates an incoming HS256 Bearer JWT with strict required claims (`exp`, `iss`, `aud`, `sub`, `sid`, `jti`).
    pub fn verify_jwt(&self, token: &str) -> AppResult<JwtClaims> {
        let mut validation = Validation::new(Algorithm::HS256);
        validation.set_required_spec_claims(&["exp", "iss", "aud", "sub", "sid", "jti"]);
        validation.set_issuer(&[&self.issuer]);
        validation.set_audience(&[&self.audience]);
        validation.validate_exp = true;
        validation.validate_nbf = true;
        validation.leeway = 30;

        let invalid = || AppError::Unauthorized("Invalid or expired Bearer token".into());
        let header = jsonwebtoken::decode_header(token).map_err(|_| invalid())?;
        if header.alg != Algorithm::HS256 {
            return Err(invalid());
        }
        for key in std::iter::once(&self.jwt_secret).chain(self.previous.iter()) {
            if header
                .kid
                .as_ref()
                .is_some_and(|kid| kid != &sha256_hex(key)[..16])
            {
                continue;
            }
            let decoder = DecodingKey::from_secret(key.as_bytes()).map_err(|_| invalid())?;
            if let Ok(data) = decode::<JwtClaims>(token, &decoder, &validation) {
                return Ok(data.claims);
            }
        }
        Err(invalid())
    }

    /// Generates a cryptographically random 256-bit refresh token and its SHA-256 hex digest.
    pub fn generate_refresh_token(&self) -> (String, String) {
        let mut bytes = [0_u8; 32];
        OsRng.fill_bytes(&mut bytes);
        let raw = format!("eco_rt_{}", URL_SAFE_NO_PAD.encode(bytes));
        let digest = sha256_hex(&raw);
        (raw, digest)
    }

    /// Generates an enterprise CI ingestion API key (`ecoscan_<prefix>_<secret>`), prefix, and SHA-256 digest.
    pub fn generate_api_key(&self) -> (String, String, String) {
        let mut prefix_bytes = [0_u8; 4];
        let mut secret_bytes = [0_u8; 24];
        OsRng.fill_bytes(&mut prefix_bytes);
        OsRng.fill_bytes(&mut secret_bytes);
        let prefix = format!("eco_{}", hex::encode(prefix_bytes));
        let secret = format!("{}_{}", prefix, URL_SAFE_NO_PAD.encode(secret_bytes));
        let digest = sha256_hex(&secret);
        (secret, prefix, digest)
    }

    /// Computes lowercase hex SHA-256 digest for API keys and refresh tokens.
    pub fn hash_token_hex(&self, raw: &str) -> String {
        sha256_hex(raw.trim())
    }

    /// Constant-time verification of the static bootstrap CI ingestion API key (`X-Ecoscan-Api-Key`).
    pub fn verify_ingest_api_key(&self, candidate: &str) -> bool {
        let Some(expected) = self.ingest_api_key_sha256 else {
            return false;
        };
        let actual = sha256_bytes(candidate.trim().as_bytes());
        constant_time_eq(&expected, &actual)
    }

    /// Builds a [`CallerContext`] from validated JWT claims.
    pub fn caller_from_claims(&self, claims: JwtClaims, request_id: String) -> CallerContext {
        CallerContext {
            key_id: None,
            user_id: Uuid::parse_str(&claims.sub).ok(),
            session_id: Uuid::parse_str(&claims.sid).ok(),
            email: claims.email,
            org_slug: claims.org,
            role: RbacRole::from_label(&claims.role),
            authenticated: true,
            request_id,
        }
    }
}

/// Parses Google Cloud IAP `X-Goog-Authenticated-User-Email` (`accounts.google.com:alice@bank.com`).
pub fn extract_gcp_iap_email(raw_header: &str) -> Option<String> {
    let trimmed = raw_header.trim();
    let email = trimmed
        .strip_prefix("accounts.google.com:")
        .unwrap_or(trimmed);
    if email.contains('@') && !email.contains('\0') && email.len() <= 254 {
        Some(email.to_ascii_lowercase())
    } else {
        None
    }
}

pub fn sha256_hex(input: &str) -> String {
    hex::encode(sha256_bytes(input.as_bytes()))
}

fn sha256_bytes(data: &[u8]) -> [u8; 32] {
    let mut hasher = Sha256::new();
    hasher.update(data);
    hasher.finalize().into()
}

fn constant_time_eq(a: &[u8; 32], b: &[u8; 32]) -> bool {
    let mut diff = 0_u8;
    for (x, y) in a.iter().zip(b.iter()) {
        diff |= x ^ y;
    }
    diff == 0
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn argon2_and_jwt_roundtrip_succeeds_with_session_and_jti() {
        let cfg = AppConfig::test_default();
        let mgr = PasswordAndJwtManager::from_config(&cfg);

        let hash = mgr.hash_password("EcoscanSecure2026").unwrap();
        assert!(mgr.verify_password("EcoscanSecure2026", &hash).unwrap());
        assert!(!mgr.verify_password("wrong-password", &hash).unwrap());

        let uid = Uuid::new_v4();
        let sid = Uuid::new_v4();
        let jwt = mgr
            .issue_jwt(uid, sid, "lead@hsbc.com", "hsbc", RbacRole::TeamLead)
            .unwrap();
        let claims = mgr.verify_jwt(&jwt).unwrap();
        assert_eq!(claims.sub, uid.to_string());
        assert_eq!(claims.sid, sid.to_string());
        assert!(Uuid::parse_str(&claims.jti).is_ok());
        assert_eq!(claims.org, "hsbc");
        assert_eq!(claims.role, "team_lead");

        // Reject tampered tokens
        let mut rotated = AppConfig::test_default();
        rotated.previous_jwt_secret = Some(rotated.jwt_secret.clone());
        rotated.jwt_secret = Zeroizing::new("updated-signing-secret-for-rotation-window".into());
        let next = PasswordAndJwtManager::from_config(&rotated);
        assert!(next.verify_jwt(&jwt).is_ok());
        rotated.previous_jwt_secret = None;
        assert!(PasswordAndJwtManager::from_config(&rotated)
            .verify_jwt(&jwt)
            .is_err());
        let tampered = format!("{jwt}x");
        assert!(mgr.verify_jwt(&tampered).is_err());

        // Refresh tokens & API keys are high-entropy and hashed cleanly
        let (rt, rt_hash) = mgr.generate_refresh_token();
        assert!(rt.starts_with("eco_rt_"));
        assert_eq!(rt_hash, mgr.hash_token_hex(&rt));
        assert_eq!(rt_hash.len(), 64);

        let (key, prefix, key_hash) = mgr.generate_api_key();
        assert!(key.starts_with(&prefix));
        assert_eq!(key_hash.len(), 64);

        assert!(mgr.verify_ingest_api_key("test-ingest-key"));
        assert!(!mgr.verify_ingest_api_key("wrong-key"));
        assert_eq!(
            extract_gcp_iap_email("accounts.google.com:VP@Bank.com").as_deref(),
            Some("vp@bank.com")
        );
    }
}
