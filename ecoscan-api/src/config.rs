//! Validated runtime configuration loaded from environment variables and CLI flags.
//!
//! Designed for both GCP Cloud Run / GKE Autopilot (Cloud SQL Unix sockets, IAP,
//! Cloud Logging JSON) and local Podman PostgreSQL 19 development with strict TLS 1.3 + PQC.

use std::env;
use std::path::PathBuf;
use thiserror::Error;
use zeroize::Zeroizing;

/// Authentication enforcement strategy.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum AuthMode {
    /// Production enterprise banking mode: requires Bearer JWT, GCP IAP JWT, or API key.
    Enforced,
    /// Local / Pact BDCT / E2E dashboard compatibility mode: validates credentials when sent,
    /// while permitting unauthenticated read/demo mutations for existing dashboard Pact contracts.
    Permissive,
}

impl AuthMode {
    fn parse(raw: &str) -> Result<Self, ConfigError> {
        match raw.trim().to_ascii_lowercase().as_str() {
            "enforced" | "strict" | "prod" | "production" => Ok(Self::Enforced),
            "permissive" | "dev" | "pact" | "local" => Ok(Self::Permissive),
            other => Err(ConfigError::InvalidValue {
                key: "AUTH_MODE",
                reason: format!("expected 'enforced' or 'permissive', got '{other}'"),
            }),
        }
    }
}

/// Structured logging output format.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum LogFormat {
    /// Google Cloud Logging structured JSON (`severity`, `logging.googleapis.com/trace`, `httpRequest`).
    Gcp,
    /// Human-readable local development console output.
    Pretty,
}

impl LogFormat {
    fn parse(raw: &str) -> Result<Self, ConfigError> {
        match raw.trim().to_ascii_lowercase().as_str() {
            "gcp" | "json" | "cloud" => Ok(Self::Gcp),
            "pretty" | "text" | "local" => Ok(Self::Pretty),
            other => Err(ConfigError::InvalidValue {
                key: "LOG_FORMAT",
                reason: format!("expected 'gcp' or 'pretty', got '{other}'"),
            }),
        }
    }
}

/// PostgreSQL TLS / SSL channel enforcement mode (supports Podman Postgres 17, Supabase, and Cloud SQL).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum DbSslMode {
    Disable,
    Allow,
    Prefer,
    Require,
    VerifyCa,
    VerifyFull,
}

impl DbSslMode {
    fn parse(raw: &str) -> Result<Self, ConfigError> {
        match raw.trim().to_ascii_lowercase().as_str() {
            "disable" | "disabled" | "off" => Ok(Self::Disable),
            "allow" => Ok(Self::Allow),
            "prefer" => Ok(Self::Prefer),
            "require" | "required" => Ok(Self::Require),
            "verify-ca" | "verify_ca" => Ok(Self::VerifyCa),
            "verify-full" | "verify_full" => Ok(Self::VerifyFull),
            other => Err(ConfigError::InvalidValue {
                key: "DB_SSL_MODE",
                reason: format!(
                    "expected disable|allow|prefer|require|verify-ca|verify-full, got '{other}'"
                ),
            }),
        }
    }

    /// Canonical string identifier exposed on health/diagnostic endpoints.
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::Disable => "disable",
            Self::Allow => "allow",
            Self::Prefer => "prefer",
            Self::Require => "require",
            Self::VerifyCa => "verify-ca",
            Self::VerifyFull => "verify-full",
        }
    }
}

/// SameSite attribute for persistent HttpOnly refresh session cookies.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum CookieSameSite {
    Lax,
    Strict,
    None,
}

impl CookieSameSite {
    fn parse(raw: &str) -> Result<Self, ConfigError> {
        match raw.trim().to_ascii_lowercase().as_str() {
            "lax" => Ok(Self::Lax),
            "strict" => Ok(Self::Strict),
            "none" => Ok(Self::None),
            other => Err(ConfigError::InvalidValue {
                key: "COOKIE_SAMESITE",
                reason: format!("expected lax|strict|none, got '{other}'"),
            }),
        }
    }

    /// Canonical HTTP `Set-Cookie` SameSite token.
    pub const fn as_header_value(self) -> &'static str {
        match self {
            Self::Lax => "Lax",
            Self::Strict => "Strict",
            Self::None => "None",
        }
    }
}

/// Configuration validation failures.
#[derive(Debug, Error)]
pub enum ConfigError {
    #[error("missing required environment variable `{0}`")]
    MissingRequired(&'static str),
    #[error("invalid configuration value for `{key}`: {reason}")]
    InvalidValue { key: &'static str, reason: String },
}

/// Complete validated service configuration.
#[derive(Clone)]
pub struct AppConfig {
    pub app_env: String,
    pub service_name: String,
    pub host: String,
    pub port: u16,
    pub http_redirect_port: Option<u16>,

    // Strict SSL + Post-Quantum TLS 1.3 settings
    pub origin_token: Option<Zeroizing<String>>,
    pub https_enabled: bool,
    pub tls_strict_pqc: bool,
    pub tls_auto_generate: bool,
    pub tls_cert_path: PathBuf,
    pub tls_key_path: PathBuf,
    pub tls_ca_path: Option<PathBuf>,

    // PostgreSQL 19 / Cloud SQL / Supabase settings
    pub database_url: Zeroizing<String>,
    pub read_database_url: Option<Zeroizing<String>>,
    pub db_ssl_mode: DbSslMode,
    pub db_ssl_root_cert: Option<PathBuf>,
    pub db_statement_cache_capacity: usize,
    pub db_max_connections: u32,
    pub db_min_connections: u32,
    pub db_acquire_timeout_ms: u64,
    pub db_statement_timeout_ms: u64,
    pub run_migrations: bool,
    pub seed_demo_data: bool,

    // Auth, JWT & Persistent DB Sessions
    pub auth_mode: AuthMode,
    pub previous_jwt_secret: Option<Zeroizing<String>>,
    pub jwt_secret: Zeroizing<String>,
    pub jwt_issuer: String,
    pub jwt_audience: String,
    pub jwt_ttl_seconds: u64,
    pub refresh_ttl_days: u64,
    pub cookie_name: String,
    pub cookie_samesite: CookieSameSite,
    pub cookie_secure: bool,
    pub gcp_iap_audience: Option<String>,
    pub ingest_api_key: Option<Zeroizing<String>>,

    // Enterprise Scale & Multi-tenancy
    pub default_org_slug: String,
    pub default_page_size: usize,
    pub max_page_size: usize,
    pub max_scan_body_bytes: usize,
    pub ingest_queue_capacity: usize,
    pub rate_limit_rps: u64,

    // GCP Context & Telemetry
    pub gcp_project_id: String,
    pub gcp_default_region: String,
    pub log_format: LogFormat,
    pub cors_allowed_origins: Vec<String>,
}

impl std::fmt::Debug for AppConfig {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("AppConfig")
            .field("app_env", &self.app_env)
            .field("service_name", &self.service_name)
            .field("host", &self.host)
            .field("port", &self.port)
            .field("http_redirect_port", &self.http_redirect_port)
            .field("https_enabled", &self.https_enabled)
            .field("tls_strict_pqc", &self.tls_strict_pqc)
            .field("auth_mode", &self.auth_mode)
            .field("default_org_slug", &self.default_org_slug)
            .field("gcp_project_id", &self.gcp_project_id)
            .field("gcp_default_region", &self.gcp_default_region)
            .field("log_format", &self.log_format)
            .field("database_url", &"<redacted>")
            .field("jwt_secret", &"<redacted>")
            .finish()
    }
}

impl AppConfig {
    /// Loads and validates runtime configuration from environment variables.
    ///
    /// # Errors
    /// Returns [`ConfigError`] when numeric ranges, URLs, or production security invariants fail.
    pub fn from_env() -> Result<Self, ConfigError> {
        let app_env = env_or("APP_ENV", "local");
        let is_prod = matches!(app_env.to_ascii_lowercase().as_str(), "production" | "prod");

        let service_name = env_or("SERVICE_NAME", "ecoscan-api");
        let host = env_or("HOST", "0.0.0.0");
        let port = parse_u16("PORT", 8443)?;
        let http_redirect_port = parse_optional_u16("HTTP_REDIRECT_PORT", Some(8080))?;

        let https_enabled = parse_bool("HTTPS_ENABLED", true)?;
        let tls_strict_pqc = parse_bool("TLS_STRICT_PQC", true)?;
        let tls_auto_generate = parse_bool("TLS_AUTO_GENERATE", true)?;
        let tls_cert_path = PathBuf::from(env_or("TLS_CERT_PATH", "certs/server.crt"));
        let tls_key_path = PathBuf::from(env_or("TLS_KEY_PATH", "certs/server.key"));
        let tls_ca_path = env::var("TLS_CA_PATH")
            .ok()
            .map(|s| s.trim().to_string())
            .filter(|s| !s.is_empty())
            .map(PathBuf::from);

        let database_url = Zeroizing::new(match env::var("DATABASE_URL") {
            Ok(v) if !v.trim().is_empty() => v.trim().to_string(),
            _ => {
                if is_prod {
                    return Err(ConfigError::MissingRequired("DATABASE_URL"));
                }
                let pg_pass = env::var("POSTGRES_PASSWORD")
                    .ok()
                    .map(|s| s.trim().to_string())
                    .filter(|s| !s.is_empty())
                    .ok_or(ConfigError::MissingRequired("DATABASE_URL"))?;
                let pg_user = env_or("POSTGRES_USER", "ecoscan");
                let pg_host = env_or("POSTGRES_HOST", "127.0.0.1");
                let pg_port = env_or("POSTGRES_PORT", "5432");
                let pg_db = env_or("POSTGRES_DB", "ecoscan");
                format!("postgresql://{pg_user}:{pg_pass}@{pg_host}:{pg_port}/{pg_db}")
            }
        });

        let read_database_url = env::var("READ_DATABASE_URL")
            .ok()
            .map(|s| s.trim().to_string())
            .filter(|s| !s.is_empty())
            .map(Zeroizing::new);

        let db_ssl_root_cert = env::var("DB_SSL_ROOT_CERT")
            .ok()
            .map(|s| s.trim().to_string())
            .filter(|s| !s.is_empty())
            .map(PathBuf::from);

        let uses_cloudsql_socket = database_url.contains("/cloudsql/");
        let default_ssl_mode = if uses_cloudsql_socket {
            "prefer"
        } else if db_ssl_root_cert.is_some() || is_prod {
            "verify-full"
        } else {
            "require"
        };
        let db_ssl_mode = DbSslMode::parse(&env_or("DB_SSL_MODE", default_ssl_mode))?;

        let is_supavisor_pooler = database_url.contains(":6543")
            || database_url.contains("pooler.supabase.com")
            || parse_bool("DB_DISABLE_PREPARED_STATEMENTS", false)?;
        let default_stmt_cache = if is_supavisor_pooler { 0 } else { 100 };
        let db_statement_cache_capacity =
            parse_usize("DB_STATEMENT_CACHE_CAPACITY", default_stmt_cache)?;

        let db_max_connections = parse_u32("DB_MAX_CONNECTIONS", 40)?.clamp(2, 500);
        let db_min_connections = parse_u32("DB_MIN_CONNECTIONS", 2)?.min(db_max_connections);
        let db_acquire_timeout_ms = parse_u64("DB_ACQUIRE_TIMEOUT_MS", 5_000)?.max(250);
        let db_statement_timeout_ms = parse_u64("DB_STATEMENT_TIMEOUT_MS", 10_000)?.max(500);
        let run_migrations = parse_bool("RUN_MIGRATIONS", false)?;
        let seed_demo_data = parse_bool("SEED_DEMO_DATA", false)?;

        let auth_mode = AuthMode::parse(&env_or("AUTH_MODE", "enforced"))?;

        let jwt_secret_raw = match env::var("JWT_SECRET") {
            Ok(v) if !v.trim().is_empty() => v.trim().to_string(),
            _ if is_prod => return Err(ConfigError::MissingRequired("JWT_SECRET")),
            _ => format!(
                "{}{}",
                uuid::Uuid::new_v4().simple(),
                uuid::Uuid::new_v4().simple()
            ),
        };
        if jwt_secret_raw.len() < 32 {
            return Err(ConfigError::InvalidValue {
                key: "JWT_SECRET",
                reason: "must be at least 32 characters for HS256 banking security".to_string(),
            });
        }
        let jwt_secret = Zeroizing::new(jwt_secret_raw);

        let previous_jwt_secret = env::var("JWT_PREVIOUS_SECRET")
            .ok()
            .filter(|s| !s.trim().is_empty())
            .map(|s| Zeroizing::new(s.trim().to_owned()));
        if previous_jwt_secret
            .as_ref()
            .is_some_and(|s| s.len() < 32 || s == &jwt_secret)
        {
            return Err(ConfigError::InvalidValue {
                key: "JWT_PREVIOUS_SECRET",
                reason: "must be distinct and at least 32 bytes".into(),
            });
        }
        let jwt_issuer = env_or("JWT_ISSUER", "https://ecoscan-api.internal");
        let jwt_audience = env_or("JWT_AUDIENCE", "ecoscan-enterprise");
        let jwt_ttl_seconds = parse_u64("JWT_TTL_SECONDS", 900)?.clamp(60, 86_400);
        let refresh_ttl_days = parse_u64("REFRESH_TTL_DAYS", 30)?.clamp(1, 90);
        let cookie_name = env_or("SESSION_COOKIE_NAME", "ecoscan_refresh");
        let cookie_samesite = CookieSameSite::parse(&env_or("COOKIE_SAMESITE", "lax"))?;
        let cookie_secure = parse_bool("COOKIE_SECURE", https_enabled || is_prod)?;

        let gcp_iap_audience = env::var("GCP_IAP_AUDIENCE")
            .ok()
            .map(|s| s.trim().to_string())
            .filter(|s| !s.is_empty());

        let ingest_api_key = env::var("ECOSCAN_INGEST_API_KEY")
            .ok()
            .map(|s| s.trim().to_string())
            .filter(|s| !s.is_empty())
            .map(Zeroizing::new);

        let default_org_slug = env_or("DEFAULT_ORG_SLUG", "acme")
            .trim()
            .to_ascii_lowercase();
        if auth_mode != AuthMode::Enforced && app_env != "test" {
            return Err(ConfigError::InvalidValue {
                key: "AUTH_MODE",
                reason: "Permissive mode is limited to isolated tests".into(),
            });
        }
        // Only the Render service may opt out of the native production listener.
        let edge = parse_bool("RENDER_MANAGED_INGRESS", false)?;
        let origin_token = if edge {
            let token = Zeroizing::new(env_or("ECOSCAN_ORIGIN_TOKEN", ""));
            if !is_prod
                || env_or("RENDER", "") != "true"
                || cookie_name != "ecoscan_refresh"
                || https_enabled
                || tls_strict_pqc
                || http_redirect_port.is_some()
                || token.len() != 64
                || !token.bytes().all(|b| b.is_ascii_hexdigit())
            {
                return Err(ConfigError::InvalidValue {
                    key: "RENDER_MANAGED_INGRESS",
                    reason: "Requires Render production, edge TLS, the ecoscan_refresh cookie, no redirect and a 64-hex origin token".into(),
                });
            }
            Some(token)
        } else {
            None
        };
        if is_prod
            && ((!edge && (!https_enabled || !tls_strict_pqc))
                || tls_auto_generate
                || !cookie_secure
                || db_ssl_mode != DbSslMode::VerifyFull
                || ingest_api_key.is_some()
                || seed_demo_data
                || run_migrations)
        {
            return Err(ConfigError::InvalidValue {
                key: "APP_ENV",
                reason: concat!(
                    "Production requires native hybrid TLS or explicit Render ingress, ",
                    "Secure cookies, verify-full, Liquibase and scoped credentials"
                )
                .into(),
            });
        }
        let max_page_size = parse_usize("MAX_PAGE_SIZE", 1_000)?.clamp(10, 5_000);
        let default_page_size = parse_usize("DEFAULT_PAGE_SIZE", 100)?.clamp(1, max_page_size);
        let max_scan_body_bytes = parse_usize("MAX_SCAN_BODY_BYTES", 16 * 1024 * 1024)?
            .clamp(64 * 1024, 64 * 1024 * 1024);
        let ingest_queue_capacity = parse_usize("INGEST_QUEUE_CAPACITY", 4_096)?.clamp(32, 65_536);
        let rate_limit_rps = parse_u64("RATE_LIMIT_RPS", 2_000)?.max(10);

        let gcp_project_id = env_or("GCP_PROJECT_ID", "ecoscan-enterprise-local");
        let gcp_default_region = env_or("GCP_DEFAULT_REGION", "europe-west2");
        let default_log_format = if is_prod { "gcp" } else { "pretty" };
        let log_format = LogFormat::parse(&env_or("LOG_FORMAT", default_log_format))?;

        let cors_allowed_origins: Vec<String> = env_or(
            "CORS_ALLOWED_ORIGINS",
            "https://localhost:5173,https://localhost:4173,https://localhost:8443,https://127.0.0.1:5173,https://127.0.0.1:4173,https://127.0.0.1:8443,https://ecoscan-frontend:8443",
        )
        .split(',')
        .map(|s| s.trim().to_string())
        .filter(|s| !s.is_empty())
        .collect();

        if edge
            && (cors_allowed_origins.len() != 1
                || !valid_web_origin(&cors_allowed_origins[0])
                || cookie_samesite != CookieSameSite::Lax)
        {
            return Err(ConfigError::InvalidValue {
                key: "CORS_ALLOWED_ORIGINS",
                reason: "Render requires one canonical HTTPS public origin and SameSite=Lax".into(),
            });
        }

        Ok(Self {
            origin_token,
            app_env,
            service_name,
            host,
            port,
            http_redirect_port,
            https_enabled,
            tls_strict_pqc,
            tls_auto_generate,
            tls_cert_path,
            tls_key_path,
            tls_ca_path,
            database_url,
            read_database_url,
            db_ssl_mode,
            db_ssl_root_cert,
            db_statement_cache_capacity,
            db_max_connections,
            db_min_connections,
            db_acquire_timeout_ms,
            db_statement_timeout_ms,
            run_migrations,
            seed_demo_data,
            auth_mode,
            previous_jwt_secret,
            jwt_secret,
            jwt_issuer,
            jwt_audience,
            jwt_ttl_seconds,
            refresh_ttl_days,
            cookie_name,
            cookie_samesite,
            cookie_secure,
            gcp_iap_audience,
            ingest_api_key,
            default_org_slug,
            default_page_size,
            max_page_size,
            max_scan_body_bytes,
            ingest_queue_capacity,
            rate_limit_rps,
            gcp_project_id,
            gcp_default_region,
            log_format,
            cors_allowed_origins,
        })
    }

    /// Returns a clean non-secret test configuration suitable for unit tests.
    #[cfg(test)]
    pub fn test_default() -> Self {
        Self {
            app_env: "test".to_string(),
            service_name: "ecoscan-api".to_string(),
            host: "127.0.0.1".to_string(),
            port: 8443,
            http_redirect_port: None,
            origin_token: None,
            https_enabled: true,
            tls_strict_pqc: true,
            tls_auto_generate: true,
            tls_cert_path: PathBuf::from("certs/server.crt"),
            tls_key_path: PathBuf::from("certs/server.key"),
            tls_ca_path: None,
            database_url: Zeroizing::new(
                "postgresql://ecoscan:test@127.0.0.1:5432/ecoscan".to_string(),
            ),
            read_database_url: None,
            db_ssl_mode: DbSslMode::Require,
            db_ssl_root_cert: None,
            db_statement_cache_capacity: 100,
            db_max_connections: 10,
            db_min_connections: 1,
            db_acquire_timeout_ms: 2_000,
            db_statement_timeout_ms: 5_000,
            run_migrations: false,
            seed_demo_data: false,
            auth_mode: AuthMode::Enforced,
            previous_jwt_secret: None,
            jwt_secret: Zeroizing::new("test-secret-key-minimum-32-characters-long".to_string()),
            jwt_issuer: "https://ecoscan-api.test".to_string(),
            jwt_audience: "ecoscan-enterprise".to_string(),
            jwt_ttl_seconds: 900,
            refresh_ttl_days: 30,
            cookie_name: "ecoscan_refresh".to_string(),
            cookie_samesite: CookieSameSite::Lax,
            cookie_secure: true,
            gcp_iap_audience: None,
            ingest_api_key: Some(Zeroizing::new("test-ingest-key".to_string())),
            default_org_slug: "acme".to_string(),
            default_page_size: 100,
            max_page_size: 1_000,
            max_scan_body_bytes: 16 * 1024 * 1024,
            ingest_queue_capacity: 256,
            rate_limit_rps: 1_000,
            gcp_project_id: "ecoscan-test".to_string(),
            gcp_default_region: "europe-west2".to_string(),
            log_format: LogFormat::Pretty,
            cors_allowed_origins: vec!["https://localhost:5173".to_string()],
        }
    }
}

fn env_or(key: &str, default: &str) -> String {
    env::var(key)
        .ok()
        .map(|s| s.trim().to_string())
        .filter(|s| !s.is_empty())
        .unwrap_or_else(|| default.to_string())
}

fn parse_u16(key: &'static str, default: u16) -> Result<u16, ConfigError> {
    match env::var(key) {
        Ok(raw) if !raw.trim().is_empty() => {
            raw.trim()
                .parse::<u16>()
                .map_err(|e| ConfigError::InvalidValue {
                    key,
                    reason: e.to_string(),
                })
        }
        _ => Ok(default),
    }
}

fn valid_web_origin(value: &str) -> bool {
    url::Url::parse(value).is_ok_and(|u| {
        u.scheme() == "https"
            && u.origin().ascii_serialization() == value
            && u.domain()
                .is_some_and(|host| host.contains('.') && !host.contains('*'))
    })
}

fn parse_optional_u16(key: &'static str, default: Option<u16>) -> Result<Option<u16>, ConfigError> {
    match env::var(key) {
        Ok(raw) => {
            let trimmed = raw.trim();
            if trimmed.is_empty()
                || trimmed.eq_ignore_ascii_case("none")
                || trimmed.eq_ignore_ascii_case("off")
                || trimmed == "0"
            {
                return Ok(None);
            }
            let val = trimmed
                .parse::<u16>()
                .map_err(|e| ConfigError::InvalidValue {
                    key,
                    reason: e.to_string(),
                })?;
            Ok(Some(val))
        }
        Err(_) => Ok(default),
    }
}

fn parse_u32(key: &'static str, default: u32) -> Result<u32, ConfigError> {
    match env::var(key) {
        Ok(raw) if !raw.trim().is_empty() => {
            raw.trim()
                .parse::<u32>()
                .map_err(|e| ConfigError::InvalidValue {
                    key,
                    reason: e.to_string(),
                })
        }
        _ => Ok(default),
    }
}

fn parse_u64(key: &'static str, default: u64) -> Result<u64, ConfigError> {
    match env::var(key) {
        Ok(raw) if !raw.trim().is_empty() => {
            raw.trim()
                .parse::<u64>()
                .map_err(|e| ConfigError::InvalidValue {
                    key,
                    reason: e.to_string(),
                })
        }
        _ => Ok(default),
    }
}

fn parse_usize(key: &'static str, default: usize) -> Result<usize, ConfigError> {
    match env::var(key) {
        Ok(raw) if !raw.trim().is_empty() => {
            raw.trim()
                .parse::<usize>()
                .map_err(|e| ConfigError::InvalidValue {
                    key,
                    reason: e.to_string(),
                })
        }
        _ => Ok(default),
    }
}

fn parse_bool(key: &'static str, default: bool) -> Result<bool, ConfigError> {
    match env::var(key) {
        Ok(raw) if !raw.trim().is_empty() => match raw.trim().to_ascii_lowercase().as_str() {
            "true" | "1" | "yes" | "on" => Ok(true),
            "false" | "0" | "no" | "off" => Ok(false),
            other => Err(ConfigError::InvalidValue {
                key,
                reason: format!("expected boolean, got '{other}'"),
            }),
        },
        _ => Ok(default),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn edge_origin_is_a_single_canonical_https_site() {
        assert!(valid_web_origin("https://ecoscan.pages.dev"));
        for bad in [
            "http://example.org",
            "https://example.org/",
            "https://*.example.org",
            "https://user@example.org",
            "https://example.org/path",
            "*",
            "https://localhost",
        ] {
            assert!(!valid_web_origin(bad));
        }
    }

    #[test]
    fn parses_auth_mode_and_log_format() {
        assert_eq!(AuthMode::parse("enforced").ok(), Some(AuthMode::Enforced));
        assert_eq!(
            AuthMode::parse("permissive").ok(),
            Some(AuthMode::Permissive)
        );
        assert!(AuthMode::parse("invalid").is_err());

        assert_eq!(LogFormat::parse("gcp").ok(), Some(LogFormat::Gcp));
        assert_eq!(LogFormat::parse("pretty").ok(), Some(LogFormat::Pretty));
        assert!(LogFormat::parse("xml").is_err());
    }

    #[test]
    fn debug_redacts_secrets() {
        let cfg = AppConfig::test_default();
        let formatted = format!("{cfg:?}");
        assert!(formatted.contains("<redacted>"));
        assert!(!formatted.contains("test-secret-key"));
        assert!(!formatted.contains("postgresql://"));
    }

    #[test]
    fn parses_db_ssl_modes_and_cookie_samesite() {
        assert_eq!(
            DbSslMode::parse("verify-full").ok(),
            Some(DbSslMode::VerifyFull)
        );
        assert_eq!(DbSslMode::parse("require").ok(), Some(DbSslMode::Require));
        assert_eq!(
            DbSslMode::parse("verify_ca").ok(),
            Some(DbSslMode::VerifyCa)
        );
        assert!(DbSslMode::parse("broken").is_err());

        assert_eq!(
            CookieSameSite::parse("none").ok(),
            Some(CookieSameSite::None)
        );
        assert_eq!(
            CookieSameSite::parse("strict").ok(),
            Some(CookieSameSite::Strict)
        );
        assert!(CookieSameSite::parse("unknown").is_err());
    }
}
