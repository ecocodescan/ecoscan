//! EcoScan Enterprise API binary entrypoint.
//!
//! Supports:
//! - Default server run (`Strict TLS 1.3 + Post-Quantum X25519MLKEM768` + optional HTTP->HTTPS 301 redirector)
//! - `--export-oas [PATH]` to emit authoritative OpenAPI 3.1.0 YAML directly from Rust schemas
//! - `--migrate-only` to apply PostgreSQL migrations and optional demo seed cleanly in CI/Cloud Run jobs

use anyhow::{Context, Result};
use axum::http::{header, HeaderMap, StatusCode, Uri};
use axum::response::Redirect;
use axum::routing::any;
use axum::Router;
use clap::Parser;
use ecoscan_api::api::openapi::openapi_3_1_yaml;
use ecoscan_api::api::router::build_router;
use ecoscan_api::api::AppState;
use ecoscan_api::application::auth_service::AuthService;
use ecoscan_api::application::ports::TelemetryRepository;
use ecoscan_api::application::scan_service::ScanService;
use ecoscan_api::application::telemetry_service::TelemetryService;
use ecoscan_api::config::AppConfig;
use ecoscan_api::infrastructure::auth::PasswordAndJwtManager;
use ecoscan_api::infrastructure::db::DatabasePools;
use ecoscan_api::infrastructure::observability::{init_tracing, AppMetrics};
use ecoscan_api::infrastructure::postgres_repo::PostgresTelemetryRepo;
use ecoscan_api::infrastructure::seed::seed_demo_data_if_empty;
use ecoscan_api::infrastructure::tls::{build_strict_pqc_tls_config, PQC_KEM_LABEL};
use std::fs;
use std::net::SocketAddr;
use std::path::PathBuf;
use std::sync::Arc;
use tokio::signal;
use tracing::{info, warn};

#[derive(Debug, Parser)]
#[command(
    name = "ecoscan-api",
    version,
    about = "EcoScan Enterprise Sustainability API (GCP / Postgres 17 / Strict PQC TLS 1.3)"
)]
struct CliFlags {
    /// Export the OpenAPI 3.1.0 YAML specification to stdout or file and exit
    #[arg(long = "export-oas", value_name = "FILE")]
    export_oas: Option<Option<PathBuf>>,

    /// Apply PostgreSQL migrations (and demo seed if enabled) then exit without starting HTTP server
    #[arg(long = "migrate-only")]
    migrate_only: bool,
}

#[tokio::main]
async fn main() -> Result<()> {
    let flags = CliFlags::parse();

    if let Some(target_opt) = flags.export_oas {
        let yaml = openapi_3_1_yaml().context("Failed to serialize OpenAPI 3.1.0 YAML")?;
        if let Some(path) = target_opt {
            if let Some(parent) = path.parent() {
                if !parent.as_os_str().is_empty() {
                    fs::create_dir_all(parent)?;
                }
            }
            fs::write(&path, &yaml)
                .with_context(|| format!("Failed to write OpenAPI YAML to {}", path.display()))?;
            println!("Exported OpenAPI 3.1.0 YAML to {}", path.display());
        } else {
            print!("{yaml}");
        }
        return Ok(());
    }

    let cfg = Arc::new(AppConfig::from_env().context("Invalid EcoScan API configuration")?);
    init_tracing(&cfg);

    info!(
        service = %cfg.service_name,
        env = %cfg.app_env,
        gcp_project = %cfg.gcp_project_id,
        gcp_region = %cfg.gcp_default_region,
        https = cfg.https_enabled,
        pqc = if cfg.https_enabled { PQC_KEM_LABEL } else { "edge-managed" },
        "Starting EcoScan Enterprise API"
    );

    if cfg.https_enabled {
        ecoscan_api::infrastructure::tls::install_pqc_crypto_provider();
    }
    let pools = DatabasePools::connect(&cfg).await?;
    let jwt_mgr = Arc::new(PasswordAndJwtManager::from_config(&cfg));

    if cfg.seed_demo_data {
        seed_demo_data_if_empty(&pools, &jwt_mgr)
            .await
            .context("Failed to seed initial enterprise demo telemetry")?;
    }

    if flags.migrate_only {
        info!("Migration/seed completed (--migrate-only); shutting down cleanly");
        pools.close().await;
        return Ok(());
    }

    let metrics = AppMetrics::new();
    let background = metrics.clone();
    let db = pools.clone();
    let (stop, shutdown) = tokio::sync::watch::channel(false);
    // Limit idle database traffic while a free Render instance is awake.
    // Committed jobs remain in Postgres through suspension and resume on startup.
    let pilot = cfg.origin_token.is_some();
    let jobs_db = pools.clone();
    let job_stop = shutdown.clone();
    let jobs = tokio::spawn(async move {
        while !*job_stop.borrow() {
            match ecoscan_api::infrastructure::jobs::run_one(&jobs_db).await {
                Ok(true) => continue,
                Ok(false) => {}
                Err(err) => tracing::error!(%err,"Scan job deferred"),
            }
            tokio::time::sleep(std::time::Duration::from_millis(if pilot {
                5000
            } else {
                250
            }))
            .await;
        }
    });
    let worker = tokio::spawn(async move {
        while !*shutdown.borrow() {
            if let Ok(age) = PostgresTelemetryRepo::oldest_job_seconds(&db).await {
                background.rollup_age.set(age.max(0));
            }
            if let Ok((pending, failed)) = sqlx::query_as::<_, (i64, i64)>(
                "SELECT count(*) FILTER (WHERE state='queued'), count(*) FILTER (WHERE state='failed')
                 FROM scan_jobs WHERE state IN ('queued','failed')",
            )
            .fetch_one(&db.primary)
            .await
            {
                background.pending_jobs.set(pending);
                background.failed_jobs.set(failed);
            }
            let result = PostgresTelemetryRepo::process_pending(&db).await;
            if let Err(err) = &result {
                background.rollup_errors.inc();
                tracing::error!(%err,"Rollup deferred");
            }
            if !matches!(result, Ok(10000)) {
                let idle = pilot && matches!(result, Ok(0));
                tokio::time::sleep(std::time::Duration::from_secs(if idle { 5 } else { 1 })).await;
            }
        }
    });
    let repo_impl: Arc<dyn TelemetryRepository> =
        Arc::new(PostgresTelemetryRepo::new(pools.clone()));
    let state = AppState {
        federation: ecoscan_api::infrastructure::federation::Federation::load()?.map(Arc::new),
        pools: pools.clone(),
        admission: ecoscan_api::api::admission::Admission::new(
            cfg.rate_limit_rps,
            cfg.ingest_queue_capacity,
        ),
        config: Arc::clone(&cfg),
        telemetry: TelemetryService::new(Arc::clone(&repo_impl)),
        scans: ScanService::new(
            Arc::clone(&repo_impl),
            cfg.ingest_queue_capacity
                .min((cfg.db_max_connections as usize / 2).max(1)),
        ),
        auth: AuthService::new(Arc::clone(&repo_impl), Arc::clone(&jwt_mgr)),
        jwt: jwt_mgr,
        metrics,
    };

    let router = build_router(state, &cfg);
    let addr: SocketAddr = format!("{}:{}", cfg.host, cfg.port)
        .parse()
        .context("Invalid HOST:PORT bind socket address")?;

    let handle = axum_server::Handle::new();
    let shutdown_handle = handle.clone();
    tokio::spawn(async move {
        shutdown_signal().await;
        info!("Shutdown signal received; draining active connections gracefully");
        shutdown_handle.graceful_shutdown(Some(std::time::Duration::from_secs(10)));
    });

    if cfg.https_enabled {
        let tls_cfg = build_strict_pqc_tls_config(&cfg)?;

        if let Some(redirect_port) = cfg.http_redirect_port {
            if redirect_port != cfg.port {
                spawn_http_to_https_redirector(cfg.host.clone(), redirect_port, cfg.port);
            }
        }

        info!(%addr, "Listening with STRICT TLS 1.3 + Post-Quantum X25519MLKEM768");
        axum_server::bind_rustls(addr, tls_cfg)
            .handle(handle)
            .serve(router.into_make_service_with_connect_info::<SocketAddr>())
            .await
            .context("HTTPS server terminated with error")?;
    } else {
        info!(%addr, "Listening over HTTP (TLS terminated by managed ingress)");
        axum_server::bind(addr)
            .handle(handle)
            .serve(router.into_make_service_with_connect_info::<SocketAddr>())
            .await
            .context("HTTP server terminated with error")?;
    }

    let _ = stop.send(true);
    worker.await?;
    jobs.await?;
    pools.close().await;
    Ok(())
}

fn spawn_http_to_https_redirector(host: String, http_port: u16, https_port: u16) {
    let redirect_app =
        Router::new().fallback(any(move |headers: HeaderMap, uri: Uri| async move {
            let raw_host = headers
                .get(header::HOST)
                .and_then(|v| v.to_str().ok())
                .unwrap_or("localhost");
            let host_only = raw_host
                .split(':')
                .next()
                .filter(|h| {
                    !h.is_empty()
                        && h.chars()
                            .all(|c| c.is_ascii_alphanumeric() || c == '.' || c == '-')
                })
                .unwrap_or("localhost");
            let path_q = uri.path_and_query().map(|pq| pq.as_str()).unwrap_or("/");
            let target = format!("https://{host_only}:{https_port}{path_q}");
            (StatusCode::MOVED_PERMANENTLY, Redirect::permanent(&target))
        }));

    tokio::spawn(async move {
        let bind_addr: SocketAddr = match format!("{host}:{http_port}").parse() {
            Ok(a) => a,
            Err(err) => {
                warn!(error = %err, "Invalid HTTP_REDIRECT_PORT address; skipping redirect server");
                return;
            }
        };
        match tokio::net::TcpListener::bind(bind_addr).await {
            Ok(listener) => {
                info!(%bind_addr, https_port, "HTTP -> HTTPS 301 redirector active");
                if let Err(err) = axum::serve(listener, redirect_app).await {
                    warn!(error = %err, "HTTP redirector exited");
                }
            }
            Err(err) => {
                warn!(%bind_addr, error = %err, "Could not bind HTTP->HTTPS redirect port");
            }
        }
    });
}

async fn shutdown_signal() {
    let ctrl_c = async {
        let _ = signal::ctrl_c().await;
    };

    #[cfg(unix)]
    let terminate = async {
        if let Ok(mut sig) = signal::unix::signal(signal::unix::SignalKind::terminate()) {
            sig.recv().await;
        }
    };

    #[cfg(not(unix))]
    let terminate = std::future::pending::<()>();

    tokio::select! {
        () = ctrl_c => {},
        () = terminate => {},
    }
}
