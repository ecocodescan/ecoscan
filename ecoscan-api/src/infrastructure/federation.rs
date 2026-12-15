//! Optional OIDC provider JWT access tokens. Subjects are linked out of band.
use crate::application::ports::{CallerContext, RbacRole};
use crate::error::{AppError, AppResult};
use jsonwebtoken::{decode, Algorithm, DecodingKey, Validation};
use serde::Deserialize;
use sqlx::{PgPool, Row};
use std::env;
#[derive(Deserialize)]
struct Access {
    iss: String,
    sub: String,
    scope: String,
}
pub struct Federation {
    key: DecodingKey,
    validation: Validation,
}
impl Federation {
    pub fn load() -> anyhow::Result<Option<Self>> {
        let get = |key| env::var(key).ok().filter(|s| !s.is_empty());
        match (
            get("OIDC_ISSUER"),
            get("OIDC_AUDIENCE"),
            get("OIDC_PUBLIC_KEY_FILE"),
        ) {
            (None, None, None) => Ok(None),
            (Some(iss), Some(aud), Some(path)) => {
                anyhow::ensure!(iss.starts_with("https://"), "OIDC requires HTTPS issuer");
                let mut validation = Validation::new(Algorithm::RS256);
                validation.set_issuer(&[iss]);
                validation.set_audience(&[aud]);
                validation.set_required_spec_claims(&["exp", "iss", "aud", "sub"]);
                validation.validate_nbf = true;
                let jwk: serde_json::Value = serde_json::from_slice(&std::fs::read(path)?)?;
                anyhow::ensure!(
                    jwk["kty"] == "RSA"
                        && jwk.get("alg").is_none_or(|a| a == "RS256")
                        && jwk.get("use").is_none_or(|u| u == "sig"),
                    "Expected an RSA signing key"
                );
                let key = DecodingKey::from_rsa_components(
                    jwk["n"]
                        .as_str()
                        .ok_or_else(|| anyhow::anyhow!("Missing RSA modulus"))?,
                    jwk["e"]
                        .as_str()
                        .ok_or_else(|| anyhow::anyhow!("Missing RSA exponent"))?,
                )?;
                Ok(Some(Self { key, validation }))
            }
            _ => anyhow::bail!(
                "Provide OIDC_ISSUER, OIDC_AUDIENCE and OIDC_PUBLIC_KEY_FILE together"
            ),
        }
    }
    pub async fn verify(
        &self,
        db: &PgPool,
        raw: &str,
        request_id: String,
    ) -> AppResult<CallerContext> {
        let invalid = || AppError::Unauthorized("Invalid external access token".into());
        let claims = decode::<Access>(raw, &self.key, &self.validation)
            .map_err(|_| invalid())?
            .claims;
        if !claims
            .scope
            .split_ascii_whitespace()
            .any(|s| s == "ecoscan:api")
            || claims.sub.contains('\0')
            || claims.sub.is_empty()
        {
            return Err(invalid());
        }
        let row=sqlx::query("SELECT u.id,u.email,u.rbac_role,o.slug FROM federated_subjects f JOIN users u ON u.id=f.user_id JOIN organizations o ON o.id=u.org_id WHERE f.issuer=$1 AND f.subject=$2 AND u.is_active")
     .bind(claims.iss).bind(claims.sub).fetch_optional(db).await?.ok_or_else(invalid)?;
        Ok(CallerContext {
            user_id: Some(row.try_get("id")?),
            email: row.try_get("email")?,
            key_id: None,
            session_id: None,
            org_slug: row.try_get("slug")?,
            role: RbacRole::from_label(row.try_get("rbac_role")?),
            authenticated: true,
            request_id,
        })
    }
}
