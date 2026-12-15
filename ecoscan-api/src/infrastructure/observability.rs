//! Google Cloud Logging structured tracing & Prometheus metrics instrumentation.

use crate::config::{AppConfig, LogFormat};
use prometheus_client::encoding::text::encode;
use prometheus_client::metrics::counter::Counter;
use prometheus_client::metrics::family::Family;
use prometheus_client::metrics::gauge::Gauge;
use prometheus_client::metrics::histogram::{exponential_buckets, Histogram};
use prometheus_client::registry::Registry;
use std::sync::Arc;
use tracing_subscriber::EnvFilter;

/// Label set for HTTP request counters.
#[derive(Clone, Debug, Hash, PartialEq, Eq, prometheus_client::encoding::EncodeLabelSet)]
pub struct HttpLabels {
    pub method: String,
    pub path: String,
    pub status: u16,
}

/// Application metrics registry exported at `GET /metrics` in OpenMetrics text format.
#[derive(Clone)]
pub struct AppMetrics {
    registry: Arc<Registry>,
    pub latency: Family<HttpLabels, Histogram>,
    pub http_requests_total: Family<HttpLabels, Counter>,
    pub scans_ingested_total: Counter,
    pub auth_logins_total: Counter,
    pub rollup_age: Gauge,
    pub rollup_errors: Counter,
    pub pending_jobs: Gauge,
    pub failed_jobs: Gauge,
}

impl AppMetrics {
    /// Initializes a new Prometheus metrics registry.
    pub fn new() -> Self {
        let mut registry = Registry::default();
        let latency = Family::<HttpLabels, Histogram>::new_with_constructor(|| {
            Histogram::new(exponential_buckets(0.001, 2.0, 16))
        });
        registry.register(
            "ecoscan_http_duration_seconds",
            "Server time through response headers",
            latency.clone(),
        );
        let http_requests_total = Family::<HttpLabels, Counter>::default();
        let scans_ingested_total = Counter::default();
        let auth_logins_total = Counter::default();

        registry.register(
            "ecoscan_http_requests",
            "Total HTTP requests served by ecoscan-api",
            http_requests_total.clone(),
        );
        registry.register(
            "ecoscan_scans_ingested",
            "Total repository sustainability scans persisted",
            scans_ingested_total.clone(),
        );
        registry.register(
            "ecoscan_auth_logins",
            "Total user login/registration events",
            auth_logins_total.clone(),
        );

        let pending_jobs = Gauge::default();
        let failed_jobs = Gauge::default();
        registry.register(
            "ecoscan_scan_jobs_pending",
            "Queued scan jobs",
            pending_jobs.clone(),
        );
        registry.register(
            "ecoscan_scan_jobs_failed",
            "Retained failed jobs",
            failed_jobs.clone(),
        );
        let rollup_age = Gauge::default();
        let rollup_errors = Counter::default();
        registry.register(
            "ecoscan_oldest_rollup_seconds",
            "Age of the oldest unprocessed rollup",
            rollup_age.clone(),
        );
        registry.register(
            "ecoscan_rollup_failures",
            "Failed rollup batches retained for retry",
            rollup_errors.clone(),
        );
        Self {
            pending_jobs,
            failed_jobs,
            rollup_age,
            rollup_errors,
            registry: Arc::new(registry),
            latency,
            http_requests_total,
            scans_ingested_total,
            auth_logins_total,
        }
    }

    /// Encodes metrics as OpenMetrics / Prometheus exposition text.
    pub fn render_prometheus(&self) -> String {
        let mut out = String::new();
        let _ = encode(&mut out, &self.registry);
        out
    }
}

impl Default for AppMetrics {
    fn default() -> Self {
        Self::new()
    }
}

/// Initializes structured tracing (`GCP` JSON or `Pretty` local dev format).
pub fn init_tracing(cfg: &AppConfig) {
    let filter = EnvFilter::try_from_default_env()
        .unwrap_or_else(|_| EnvFilter::new("ecoscan_api=info,tower_http=info,sqlx=warn"));

    match cfg.log_format {
        LogFormat::Gcp => {
            let _ = tracing_subscriber::fmt()
                .with_env_filter(filter)
                .json()
                .with_current_span(true)
                .with_span_list(false)
                .flatten_event(true)
                .try_init();
        }
        LogFormat::Pretty => {
            let _ = tracing_subscriber::fmt()
                .with_env_filter(filter)
                .compact()
                .try_init();
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn renders_prometheus_metrics() {
        let metrics = AppMetrics::new();
        metrics.scans_ingested_total.inc();
        let txt = metrics.render_prometheus();
        assert!(txt.contains("ecoscan_scans_ingested"));
    }
}
