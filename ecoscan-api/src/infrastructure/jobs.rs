//! Durable transactional jobs. Locks release on crash and receipts commit with the scan.
use crate::application::ports::{CallerContext, RbacRole};
use crate::application::scan_service::authorize_org;
use crate::domain::{models::IngestScanRequest, validation::validate_ingest_scan};
use crate::error::{AppError, AppResult};
use crate::infrastructure::{db::DatabasePools, postgres_repo::PostgresTelemetryRepo as Repo};
use serde_json::{json, Value};
use sha2::{Digest, Sha256};
use sqlx::{Acquire, Row};
use uuid::Uuid;

pub async fn enqueue(
    db: &DatabasePools,
    c: &CallerContext,
    mut payload: IngestScanRequest,
) -> AppResult<Value> {
    if !c.role.can_ingest_scans() {
        return Err(AppError::Forbidden("Read-only identity".into()));
    }
    let owner = c
        .key_id
        .or(c.user_id)
        .ok_or_else(|| AppError::Forbidden("Use a persisted account or key".into()))?;
    authorize_org(c, &payload.organization)?;
    validate_ingest_scan(&payload)?;
    let scan = *payload.scan_id.get_or_insert_with(Uuid::now_v7);
    let mut tx = db.primary.begin().await?;
    let org: i64 = sqlx::query_scalar("SELECT id FROM organizations WHERE slug=$1")
        .bind(&c.org_slug)
        .fetch_one(&mut *tx)
        .await?;
    Repo::check_scope(&mut tx, org, c, &payload).await?;
    let hash = format!(
        "{:x}",
        Sha256::digest(
            serde_json::to_vec(&payload)
                .map_err(|_| AppError::Validation("Invalid scan".into()))?
        )
    );
    let row=sqlx::query("INSERT INTO scan_jobs(id,org_id,owner_id,key_id,scan_id,digest,payload)
        VALUES($1,$2,$3,$4,$5,$6,$7) ON CONFLICT(org_id,owner_id,scan_id) DO UPDATE SET digest=scan_jobs.digest
        WHERE scan_jobs.digest=excluded.digest RETURNING id,state")
        .bind(Uuid::now_v7()).bind(org).bind(owner).bind(c.key_id).bind(scan).bind(hash).bind(sqlx::types::Json(payload))
        .fetch_optional(&mut *tx).await?.ok_or_else(||AppError::Conflict("scanId reused for different scan".into()))?;
    tx.commit().await?;
    Ok(json!({"jobId":row.get::<Uuid,_>("id"),"state":row.get::<String,_>("state"),"scanId":scan}))
}

pub async fn run_one(db: &DatabasePools) -> AppResult<bool> {
    let mut tx = db.primary.begin().await?;
    let Some(row)=sqlx::query("SELECT j.*,o.slug,u.rbac_role FROM scan_jobs j JOIN organizations o ON o.id=j.org_id
        LEFT JOIN users u ON u.id=j.owner_id AND u.org_id=j.org_id AND u.is_active
        WHERE j.state='queued' AND j.available_at<=now() ORDER BY j.available_at,j.id LIMIT 1 FOR UPDATE OF j SKIP LOCKED")
        .fetch_optional(&mut *tx).await? else {tx.commit().await?;return Ok(false)};
    let id: Uuid = row.try_get("id")?;
    let org = row.try_get("org_id")?;
    let key_id: Option<Uuid> = row.try_get("key_id")?;
    let mut save = tx.begin().await?;
    let result: AppResult<_> = async {
        let role = if key_id.is_some() {
            RbacRole::CiScanner
        } else {
            RbacRole::from_label(
                &row.try_get::<Option<String>, _>("rbac_role")?
                    .ok_or_else(|| AppError::Forbidden("Account disabled".into()))?,
            )
        };
        if !role.can_ingest_scans() {
            return Err(AppError::Forbidden("Account read-only".into()));
        }
        let caller = CallerContext {
            user_id: if key_id.is_none() {
                Some(row.try_get("owner_id")?)
            } else {
                None
            },
            key_id,
            role,
            authenticated: true,
            org_slug: row.try_get("slug")?,
            session_id: None,
            email: format!("job:{}", row.try_get::<Uuid, _>("owner_id")?),
            request_id: id.to_string(),
        };
        let payload = row
            .try_get::<sqlx::types::Json<IngestScanRequest>, _>("payload")?
            .0;
        validate_ingest_scan(&payload)?;
        Repo::ingest_single_scan_tx(&mut save, org, &caller, None, payload).await
    }
    .await;
    let (state, result) = match result {
        Ok(receipt) => {
            save.commit().await?;
            ("completed", json!(receipt))
        }
        Err(e) => {
            save.rollback().await?;
            let retry = matches!(e, AppError::Database(_) | AppError::ServiceUnavailable(_))
                && row.try_get::<i32, _>("attempts")? < 2;
            (
                if retry { "queued" } else { "failed" },
                json!({"code":e.to_http_parts().1}),
            )
        }
    };
    sqlx::query("UPDATE scan_jobs SET state=$2,result=$3,attempts=attempts+1,available_at=now()+interval '5 seconds',
        payload=CASE WHEN $2='queued' THEN payload END,finished_at=CASE WHEN $2<>'queued' THEN now() END WHERE id=$1")
        .bind(id).bind(state).bind(result).execute(&mut *tx).await?;
    tx.commit().await?;
    Ok(true)
}
