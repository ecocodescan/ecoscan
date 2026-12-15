//! High-throughput scan ingestion service supporting idempotent single uploads,
//! 100-scan batches, Google Cloud Pub/Sub push envelopes, and bounded async buffering.

use crate::application::ports::{CallerContext, ScanListQuery, TelemetryRepository};
use crate::domain::models::{
    BatchScanRequest, BatchScanResponse, GcpPubSubPushRequest, IngestScanRequest,
    PubSubAckResponse, ScanRecordSummary, ScansListResponse,
};
use crate::domain::validation::{validate_batch_scans, validate_clean_text, validate_ingest_scan};
use crate::error::{AppError, AppResult};
use base64::engine::general_purpose::STANDARD;
use base64::Engine;
use std::sync::Arc;
use tokio::sync::Semaphore;
use uuid::Uuid;

/// Coordinates scan validation, concurrency-bounded persistence, and GCP Pub/Sub decoding.
#[derive(Clone)]
pub struct ScanService {
    repo: Arc<dyn TelemetryRepository>,
    ingest_permits: Arc<Semaphore>,
}

impl ScanService {
    /// Creates a [`ScanService`] with bounded ingestion concurrency to protect Cloud SQL pools.
    pub fn new(repo: Arc<dyn TelemetryRepository>, max_concurrent_ingests: usize) -> Self {
        Self {
            repo,
            ingest_permits: Arc::new(Semaphore::new(max_concurrent_ingests.max(1))),
        }
    }

    /// Validates and persists a single repository scan (idempotent when `Idempotency-Key` is provided).
    pub async fn ingest_scan(
        &self,
        caller: &CallerContext,
        idempotency_key: Option<String>,
        payload: IngestScanRequest,
    ) -> AppResult<ScanRecordSummary> {
        if caller.authenticated && !caller.role.can_ingest_scans() {
            return Err(AppError::Forbidden(
                "Auditors are read-only and cannot upload scans".to_string(),
            ));
        }
        if let Some(ref key) = idempotency_key {
            validate_clean_text("Idempotency-Key", key, 1, 128)?;
        }
        authorize_org(caller, &payload.organization)?;
        validate_ingest_scan(&payload)?;

        let _permit = self
            .ingest_permits
            .try_acquire()
            .map_err(|_| AppError::RateLimited)?;

        self.repo
            .ingest_scan(caller, idempotency_key, payload)
            .await
    }

    /// Validates and persists up to 100 repository scans in an atomic/batched workflow.
    pub async fn ingest_batch(
        &self,
        caller: &CallerContext,
        batch: BatchScanRequest,
    ) -> AppResult<BatchScanResponse> {
        if caller.authenticated && !caller.role.can_ingest_scans() {
            return Err(AppError::Forbidden(
                "Auditors are read-only and cannot upload scans".to_string(),
            ));
        }
        validate_batch_scans(&batch)?;
        for scan in &batch.scans {
            authorize_org(caller, &scan.organization)?;
        }

        let _permit = self
            .ingest_permits
            .try_acquire()
            .map_err(|_| AppError::RateLimited)?;

        self.repo.ingest_scan_batch(caller, batch.scans).await
    }

    /// Decodes a Google Cloud Pub/Sub base64 push payload and ingests the scan idempotently
    /// keyed by `message.messageId`.
    pub async fn handle_gcp_pubsub_push(
        &self,
        caller: &CallerContext,
        envelope: GcpPubSubPushRequest,
    ) -> AppResult<PubSubAckResponse> {
        validate_clean_text("subscription", &envelope.subscription, 1, 512)?;
        validate_clean_text("message.messageId", &envelope.message.message_id, 1, 128)?;

        let raw_bytes = STANDARD.decode(envelope.message.data.trim()).map_err(|_| {
            AppError::BadRequest("Pub/Sub message.data must be valid base64".to_string())
        })?;

        let scan: IngestScanRequest = serde_json::from_slice(&raw_bytes).map_err(|e| {
            AppError::Validation(format!(
                "Pub/Sub message.data is not valid IngestScanRequest JSON: {e}"
            ))
        })?;

        let summary = self
            .ingest_scan(
                caller,
                Some(format!("pubsub:{}", envelope.message.message_id)),
                scan,
            )
            .await?;

        Ok(PubSubAckResponse {
            acked: true,
            scan_uuid: summary.scan_uuid,
        })
    }

    /// Lists historical scans from the time-partitioned `scans` table using keyset cursors.
    pub async fn list_scans(
        &self,
        org_slug: &str,
        query: ScanListQuery,
    ) -> AppResult<ScansListResponse> {
        if let Some(ref r) = query.repo {
            validate_clean_text("repo", r, 0, 200)?;
        }
        if let Some(ref b) = query.branch {
            validate_clean_text("branch", b, 0, 128)?;
        }
        self.repo.list_scans(org_slug, query).await
    }

    /// Retrieves a single scan summary by UUID.
    pub async fn get_scan_by_uuid(
        &self,
        org_slug: &str,
        scan_uuid: Uuid,
    ) -> AppResult<ScanRecordSummary> {
        self.repo.get_scan_by_uuid(org_slug, scan_uuid).await
    }
}

pub(crate) fn authorize_org(caller: &CallerContext, org: &str) -> AppResult<()> {
    if !caller.org_slug.eq_ignore_ascii_case(org.trim()) {
        return Err(AppError::Forbidden(
            "Scan organization does not match credential".into(),
        ));
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn cannot_ingest_across_tenants() {
        let caller = CallerContext {
            key_id: None,
            user_id: None,
            session_id: None,
            email: String::new(),
            org_slug: "acme".into(),
            role: crate::application::ports::RbacRole::CiScanner,
            authenticated: true,
            request_id: String::new(),
        };
        assert!(authorize_org(&caller, "ACME").is_ok());
        assert!(matches!(
            authorize_org(&caller, "other"),
            Err(AppError::Forbidden(_))
        ));
    }

    #[test]
    fn base64_pubsub_payload_roundtrip_parses_cleanly() {
        let json = r#"{
            "organization": "hsbc",
            "team": "Payments Core",
            "repository": "hsbc/swift-gateway",
            "language": "Rust",
            "durationMs": 420,
            "filesScanned": 85,
            "linesScanned": 9400,
            "findings": []
        }"#;
        let encoded = STANDARD.encode(json.as_bytes());
        let decoded = STANDARD.decode(&encoded).unwrap();
        let req: IngestScanRequest = serde_json::from_slice(&decoded).unwrap();
        assert_eq!(req.organization, "hsbc");
        assert_eq!(req.gcp_region, "europe-west2");
        assert!(validate_ingest_scan(&req).is_ok());
    }
}
