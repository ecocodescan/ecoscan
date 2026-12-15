//! HTTP/2 + TLS 1.3 REST API layer, OpenAPI 3.1.0 schema generator, and middleware.

pub mod admission;
pub mod extractors;
pub mod fleet;
pub mod handlers;
pub mod openapi;
pub mod router;

use crate::application::auth_service::AuthService;
use crate::application::scan_service::ScanService;
use crate::application::telemetry_service::TelemetryService;
use crate::config::AppConfig;
use crate::infrastructure::auth::PasswordAndJwtManager;
use crate::infrastructure::observability::AppMetrics;
use std::sync::Arc;

/// Shared immutable application state injected into Axum handlers.
#[derive(Clone)]
pub struct AppState {
    pub federation: Option<Arc<crate::infrastructure::federation::Federation>>,
    pub pools: crate::infrastructure::db::DatabasePools,
    pub admission: admission::Admission,
    pub config: Arc<AppConfig>,
    pub telemetry: TelemetryService,
    pub scans: ScanService,
    pub auth: AuthService,
    pub jwt: Arc<PasswordAndJwtManager>,
    pub metrics: AppMetrics,
}
