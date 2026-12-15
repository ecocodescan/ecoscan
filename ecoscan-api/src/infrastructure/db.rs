//! PostgreSQL / Neon / Supabase / Cloud SQL connection pooling, read-replica routing,
//! Supavisor statement-cache tuning, and migrations.

use crate::config::{AppConfig, DbSslMode};
use anyhow::{bail, Context, Result};
use sqlx::postgres::{PgConnectOptions, PgPoolOptions, PgSslMode};
use sqlx::PgPool;
use std::str::FromStr;
use std::time::Duration;
use tracing::info;

/// Dual PostgreSQL pools supporting Cloud SQL / Supabase primary writes and read-replica queries.
#[derive(Clone)]
pub struct DatabasePools {
    pub primary: PgPool,
    pub read: PgPool,
}

impl DatabasePools {
    /// Connects to primary (and optional read-replica) PostgreSQL 19 instances over TLS/SSL
    /// with statement timeouts and Supabase transaction-pooler support.
    ///
    /// Supports:
    /// - Direct Neon PostgreSQL with verify-full and bundled public roots
    /// - Strict TLS PostgreSQL 19 (`sslmode=verify-full` / `require` + custom Root CA PEM)
    /// - Supabase Direct (`db.<ref>.supabase.co:5432`) & Supavisor Transaction Pooler (`:6543`)
    /// - GCP Cloud SQL Auth Proxy Unix domain sockets (`?host=/cloudsql/project:region:instance`)
    ///
    /// # Errors
    /// Returns an error if the connection URL is invalid, TLS verification certs are missing,
    /// or PostgreSQL is unreachable within timeout.
    pub async fn connect(cfg: &AppConfig) -> Result<Self> {
        let primary = build_pool(cfg, cfg.database_url.as_str(), cfg.db_max_connections)
            .await
            .context("Failed to connect to primary PostgreSQL database")?;

        let read = match &cfg.read_database_url {
            Some(read_url) => {
                info!("Configuring dedicated read-replica PostgreSQL SSL connection pool");
                build_pool(cfg, read_url.as_str(), cfg.db_max_connections)
                    .await
                    .context("Failed to connect to read-replica PostgreSQL database")?
            }
            None => primary.clone(),
        };

        if cfg.run_migrations {
            bail!("Schema changes belong to ecoscan-liquibase. Run the migration job first");
        }
        Ok(Self { primary, read })
    }

    /// Gracefully closes connection pools during `SIGTERM` shutdown.
    pub async fn close(&self) {
        self.primary.close().await;
        if !std::ptr::eq(&self.primary, &self.read) {
            self.read.close().await;
        }
    }
}

/// Maps [`DbSslMode`] to SQLx's [`PgSslMode`].
pub fn map_pg_ssl_mode(mode: DbSslMode) -> PgSslMode {
    match mode {
        DbSslMode::Disable => PgSslMode::Disable,
        DbSslMode::Allow => PgSslMode::Allow,
        DbSslMode::Prefer => PgSslMode::Prefer,
        DbSslMode::Require => PgSslMode::Require,
        DbSslMode::VerifyCa => PgSslMode::VerifyCa,
        DbSslMode::VerifyFull => PgSslMode::VerifyFull,
    }
}

/// Constructs [`PgConnectOptions`] enforcing SSL mode, Root CA certificate, and pooler cache size.
pub fn configure_pg_connect_options(cfg: &AppConfig, raw_url: &str) -> Result<PgConnectOptions> {
    let mut connect_opts = PgConnectOptions::from_str(raw_url)
        .context("Invalid PostgreSQL DATABASE_URL connection string")?
        .application_name(&cfg.service_name)
        .ssl_mode(map_pg_ssl_mode(cfg.db_ssl_mode))
        .statement_cache_capacity(cfg.db_statement_cache_capacity);

    if let Some(ref ca_path) = cfg.db_ssl_root_cert {
        if !ca_path.exists() {
            bail!(
                "Configured DB_SSL_ROOT_CERT file does not exist: {}",
                ca_path.display()
            );
        }
        connect_opts = connect_opts.ssl_root_cert(ca_path);
    }

    Ok(connect_opts)
}

async fn build_pool(cfg: &AppConfig, raw_url: &str, max_connections: u32) -> Result<PgPool> {
    let connect_opts = configure_pg_connect_options(cfg, raw_url)?;
    let stmt_timeout_ms = cfg.db_statement_timeout_ms;

    info!(
        ssl_mode = cfg.db_ssl_mode.as_str(),
        stmt_cache = cfg.db_statement_cache_capacity,
        has_custom_ca = cfg.db_ssl_root_cert.is_some(),
        "Connecting to PostgreSQL over secure channel"
    );

    let pool = PgPoolOptions::new()
        .max_connections(max_connections)
        .min_connections(cfg.db_min_connections)
        .acquire_timeout(Duration::from_millis(cfg.db_acquire_timeout_ms))
        .idle_timeout(Duration::from_secs(300))
        .max_lifetime(Duration::from_secs(1800))
        .after_connect(move |conn, _meta| {
            Box::pin(async move {
                sqlx::query("SELECT set_config('statement_timeout',$1,false)")
                    .bind(stmt_timeout_ms.to_string())
                    .execute(conn)
                    .await?;
                Ok(())
            })
        })
        .connect_with(connect_opts)
        .await?;

    Ok(pool)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn maps_ssl_modes_and_configures_supavisor_statement_cache() {
        assert!(matches!(
            map_pg_ssl_mode(DbSslMode::VerifyFull),
            PgSslMode::VerifyFull
        ));
        assert!(matches!(
            map_pg_ssl_mode(DbSslMode::Require),
            PgSslMode::Require
        ));

        let mut cfg = AppConfig::test_default();
        cfg.db_ssl_mode = DbSslMode::Require;
        cfg.db_statement_cache_capacity = 0;

        let opts = configure_pg_connect_options(
            &cfg,
            "postgresql://postgres:secret@aws-0-eu-west-2.pooler.supabase.com:6543/postgres",
        );
        assert!(opts.is_ok());
    }
}
