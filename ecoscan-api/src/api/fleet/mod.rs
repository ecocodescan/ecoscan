//! Organization-scoped operational queries and controls.
use super::{
    extractors::{AppJson, AppPath, AppQuery, AuthUser},
    AppState,
};
use crate::{
    application::ports::{CallerContext, RbacRole},
    domain::{
        models::IngestScanRequest,
        validation::{observation_time, validate_clean_text},
    },
    error::{AppError, AppResult},
    infrastructure::postgres_repo::PostgresTelemetryRepo as Repo,
};
use axum::{
    extract::{MatchedPath, State},
    http::StatusCode,
    routing::{delete, get, post},
    Json, Router,
};
use serde::{Deserialize, Serialize};
use serde_json::{json, Value};
use sqlx::Row;
use utoipa::ToSchema;
use uuid::Uuid;
pub mod contract;
mod controls;
use controls::*;
type Output = AppResult<Json<Value>>;
fn missing() -> AppError {
    AppError::NotFound("Resource not found".into())
}
fn invalid() -> AppError {
    AppError::Validation("Invalid parameters".into())
}
fn denied() -> AppError {
    AppError::Forbidden("Insufficient privileges".into())
}
fn admin(c: &CallerContext) -> bool {
    c.authenticated && matches!(c.role, RbacRole::OrgAdmin | RbacRole::PlatformAdmin)
}
async fn tenant(s: &AppState, c: &CallerContext) -> AppResult<i64> {
    sqlx::query_scalar("SELECT id FROM organizations WHERE slug=$1")
        .bind(&c.org_slug)
        .fetch_optional(&s.pools.primary)
        .await?
        .ok_or_else(missing)
}
pub fn routes() -> Router<AppState> {
    Router::new()
        .route("/api/v1/leaderboard/challenge", get(challenge))
        .route("/api/v1/scan-jobs/{jobId}", get(status))
        .route("/api/v1/auth/api-keys/{keyId}", delete(key))
        .route("/api/v1/auth/api-keys/{keyId}/rotate", post(key))
        .route("/api/v1/findings", get(list))
        .route("/api/v1/findings/summary", get(summary))
        .route("/api/v1/findings/{findingId}", get(detail).patch(update))
        .route("/api/v1/findings/{findingId}/history", get(history))
        .route("/api/v1/repositories/health", get(list))
        .route("/api/v1/repositories/unscanned", get(list))
        .route("/api/v1/repositories/stale", get(list))
        .route("/api/v1/repositories/coverage", get(summary))
        .route("/api/v1/repositories/branches", get(branches))
        .route("/api/v1/scans/{scanUuid}/findings", get(scan_findings))
        .route("/api/v1/scans/{scanUuid}/comparison", get(comparison))
        .route("/api/v1/scans/{scanUuid}/sci", get(breakdown))
        .route("/api/v1/measurements", get(list).post(measure))
        .route("/api/v1/carbon/estimate", post(estimate))
        .route("/api/v1/carbon/compare", post(compare))
        .route(
            "/api/v1/carbon/regions",
            get(super::handlers::gcp::list_gcp_regions),
        )
        .route("/api/v1/policies", get(settings).put(policy))
        .route("/api/v1/targets", get(settings).put(target))
        .route("/api/v1/rules", get(settings).put(rules))
        .route("/api/v1/targets/progress", get(progress))
}
pub async fn enqueue(
    State(s): State<AppState>,
    AuthUser(c): AuthUser,
    AppJson(payload): AppJson<IngestScanRequest>,
) -> AppResult<(StatusCode, Json<Value>)> {
    Ok((
        StatusCode::ACCEPTED,
        Json(crate::infrastructure::jobs::enqueue(&s.pools, &c, payload).await?),
    ))
}
pub async fn recent_jobs(
    State(s): State<AppState>,
    AuthUser(c): AuthUser,
) -> AppResult<Json<Value>> {
    let org = tenant(&s, &c).await?;
    let jobs = sqlx::query_scalar::<_, Value>(
        "SELECT jsonb_build_object('jobId',id,'state',state,'attempts',attempts,
                                   'queuedAt',queued_at,'finishedAt',finished_at)
           FROM scan_jobs WHERE org_id=$1 AND ($2 OR owner_id=$3)
          ORDER BY queued_at DESC,id DESC LIMIT 25",
    )
    .bind(org)
    .bind(admin(&c))
    .bind(c.user_id)
    .fetch_all(&s.pools.primary)
    .await?;
    Ok(Json(json!({"jobs":jobs})))
}

async fn status(
    State(s): State<AppState>,
    AuthUser(c): AuthUser,
    AppPath(id): AppPath<Uuid>,
) -> Output {
    let org = tenant(&s, &c).await?;
    let value=sqlx::query_scalar("SELECT jsonb_build_object('jobId',id,'state',state,'result',result,'scanId',scan_id,'attempts',attempts,'queuedAt',queued_at,'finishedAt',finished_at) FROM scan_jobs WHERE id=$1 AND org_id=$2 AND ($3 OR owner_id=$4)")
 .bind(id).bind(org).bind(admin(&c)).bind(c.user_id).fetch_optional(&s.pools.primary).await?.ok_or_else(missing)?;
    Ok(Json(value))
}
async fn key(
    State(s): State<AppState>,
    AuthUser(c): AuthUser,
    AppPath(id): AppPath<Uuid>,
    method: axum::http::Method,
) -> Output {
    if !admin(&c) {
        return Err(denied());
    }
    let org = tenant(&s, &c).await?;
    let mut tx = s.pools.primary.begin().await?;
    let rotate = method == axum::http::Method::POST;
    let (raw, prefix, digest) = s.jwt.generate_api_key();
    let changed = if rotate {
        sqlx::query("UPDATE api_keys SET key_prefix=$3,key_sha256=$4,last_used_at=NULL WHERE id=$1 AND org_id=$2 AND is_active AND (expires_at IS NULL OR expires_at>now())")
 .bind(id).bind(org).bind(&prefix).bind(digest).execute(&mut *tx).await?
    } else {
        sqlx::query("UPDATE api_keys SET is_active=false WHERE id=$1 AND org_id=$2")
            .bind(id)
            .bind(org)
            .execute(&mut *tx)
            .await?
    };
    if changed.rows_affected() == 0 {
        return Err(missing());
    }
    Repo::record_audit_tx(
        &mut tx,
        org,
        &c,
        if rotate {
            "api_key.rotated"
        } else {
            "api_key.revoked"
        },
        "api_key",
        &id.to_string(),
        json!({}),
    )
    .await?;
    tx.commit().await?;
    Ok(Json(if rotate {
        json!({"id":id,"keyPrefix":prefix,"apiKey":raw})
    } else {
        json!({"id":id,"isActive":false})
    }))
}

#[derive(Deserialize, Default)]
struct Page {
    after: Option<i64>,
    limit: Option<i64>,
    repo: Option<String>,
    category: Option<String>,
    days: Option<i32>,
    severity: Option<String>,
    status: Option<String>,
    assignee: Option<String>,
    search: Option<String>,
}
impl Page {
    fn bounds(&self) -> AppResult<(i64, i64, i32)> {
        let p = (
            self.after.unwrap_or(0),
            self.limit.unwrap_or(50),
            self.days.unwrap_or(7),
        );
        if p.0 < 0 || !(1..=200).contains(&p.1) || !(1..=3650).contains(&p.2) {
            return Err(invalid());
        }
        if let Some(repo) = &self.repo {
            validate_clean_text("repo", repo, 1, 200)?
        }
        for (key, value, max) in [
            ("severity", &self.severity, 16),
            ("status", &self.status, 24),
            ("assignee", &self.assignee, 160),
            ("search", &self.search, 120),
        ] {
            if let Some(text) = value {
                validate_clean_text(key, text, 1, max)?;
            }
        }
        Ok(p)
    }
}
fn page(mut rows: Vec<Value>, limit: i64) -> Json<Value> {
    let next = if rows.len() > limit as usize {
        rows.pop();
        rows.last().map(|r| &r["id"])
    } else {
        None
    };
    Json(json!({"items":rows,"nextAfter":next}))
}
macro_rules! finding_query{($suffix:literal)=>{concat!("SELECT jsonb_build_object('id',f.id,'repository',r.name,'ruleId',rule_id,'severity',severity,'location',location,'fingerprint',fingerprint,
   'assignee',assignee,'revision',revision,'firstSeen',first_seen,'lastSeen',last_seen,'resolvedAt',resolved_at,'expiresAt',expires_at,
   'status',CASE WHEN resolved_at IS NOT NULL THEN 'resolved' WHEN expires_at<=now() THEN 'open' ELSE disposition END)
   FROM finding_state f JOIN repositories r ON r.id=f.repo_id WHERE f.org_id=$1",$suffix)}}
async fn list(
    State(s): State<AppState>,
    AuthUser(c): AuthUser,
    path: MatchedPath,
    AppQuery(q): AppQuery<Page>,
) -> Output {
    let org = tenant(&s, &c).await?;
    let (after, limit, days) = q.bounds()?;
    let mode = path.as_str().rsplit('/').next().unwrap_or("");
    let statement=match mode{
 "findings"=>finding_query!(" AND f.id>$2 AND ($3::text IS NULL OR r.name_lower=lower($3))
 AND ($5::text IS NULL OR f.severity=upper($5))
 AND ($6::text IS NULL OR $6=CASE WHEN resolved_at IS NOT NULL THEN 'resolved'
       WHEN expires_at<=now() THEN 'open' ELSE disposition END
       OR ($6='active' AND resolved_at IS NULL AND (disposition IN ('open','in_progress') OR expires_at<=now())))
 AND ($7::text IS NULL OR lower(assignee)=lower($7))
 AND ($8::text IS NULL OR strpos(lower(concat_ws(' ',r.name,f.rule_id,f.location)),lower($8))>0)
 ORDER BY f.id LIMIT $4"),
 "measurements"=>"SELECT m.sample||jsonb_build_object('id',m.id,'repository',r.name) FROM measurements m JOIN repositories r ON r.id=m.repo_id WHERE m.org_id=$1 AND m.id>$2 AND ($3::text IS NULL OR r.name_lower=lower($3)) ORDER BY m.id LIMIT $4",
 _=>"SELECT jsonb_build_object('id',r.id,'repository',r.name,'defaultBranch',r.default_branch,'observedAt',r.latest_observed_at,'gate',r.gate,
  'status',CASE WHEN r.latest_scan_id IS NULL THEN 'unscanned' WHEN r.latest_observed_at<now()-make_interval(days=>$5) THEN 'stale' ELSE 'current' END)
 FROM repositories r
 WHERE r.org_id=$1 AND r.id>$2 AND ($3::text IS NULL OR r.name_lower=lower($3))
 AND ($6='health' OR ($6='unscanned' AND r.latest_scan_id IS NULL) OR ($6='stale' AND r.latest_observed_at<now()-make_interval(days=>$5))) ORDER BY r.id LIMIT $4",
 };
    let mut query = sqlx::query_scalar(statement)
        .bind(org)
        .bind(after)
        .bind(q.repo)
        .bind(limit + 1);
    if mode == "findings" {
        query = query
            .bind(q.severity)
            .bind(q.status)
            .bind(q.assignee)
            .bind(q.search);
    } else if mode != "measurements" {
        query = query.bind(days).bind(mode);
    }
    Ok(page(query.fetch_all(&s.pools.read).await?, limit))
}
async fn summary(State(s): State<AppState>, AuthUser(c): AuthUser, path: MatchedPath) -> Output {
    let org = tenant(&s, &c).await?;
    let sql = if path.as_str().ends_with("coverage") {
        "SELECT jsonb_build_object('total',count(*),'scanned',count(latest_scan_id),'modeled',count(carbon_model) FILTER (WHERE latest_scan_id IS NOT NULL),'unscanned',count(*)-count(latest_scan_id),'coveragePercentage',100.0*count(latest_scan_id)/nullif(count(*),0)) FROM repositories WHERE org_id=$1"
    } else {
        "SELECT jsonb_build_object('total',count(*),'resolved',count(resolved_at),'open',count(*) FILTER(WHERE resolved_at IS NULL AND (disposition IN ('open','in_progress') OR expires_at<=now())),'excepted',count(*) FILTER(WHERE resolved_at IS NULL AND expires_at>now())) FROM finding_state WHERE org_id=$1"
    };
    Ok(Json(
        sqlx::query_scalar(sql)
            .bind(org)
            .fetch_one(&s.pools.read)
            .await?,
    ))
}
async fn challenge(
    State(s): State<AppState>,
    AuthUser(c): AuthUser,
    AppQuery(q): AppQuery<Page>,
) -> Output {
    let org = tenant(&s, &c).await?;
    let (_, _, days) = q.bounds()?;
    let category = q.category.as_deref().unwrap_or("score");
    if !matches!(
        category,
        "score" | "sci" | "coverage" | "remediation" | "energy" | "carbon" | "improvement"
    ) {
        return Err(invalid());
    }
    let items = sqlx::query_scalar::<_, Value>(include_str!("challenge.sql"))
        .bind(org)
        .bind(days)
        .bind(category)
        .fetch_all(&s.pools.read)
        .await?;
    Ok(Json(json!({"items":items})))
}

async fn branches(
    State(s): State<AppState>,
    AuthUser(c): AuthUser,
    AppQuery(q): AppQuery<Page>,
) -> Output {
    let org = tenant(&s, &c).await?;
    let (after, limit, _) = q.bounds()?;
    let repo = q.repo.ok_or_else(invalid)?;
    let rows=sqlx::query_scalar("SELECT jsonb_build_object('id',id,'branch',git_branch,'scanUuid',scan_uuid,'observedAt',ts,'gate',gate,'score',eco_score,'default',is_default) FROM
 (SELECT DISTINCT ON(git_branch) s.id,git_branch,scan_uuid,coalesce(observed_at,recorded_at) ts,s.gate,eco_score,git_branch=r.default_branch is_default
 FROM scans s JOIN repositories r ON r.id=s.repo_id WHERE s.org_id=$1 AND r.name_lower=lower($2)
 AND coalesce(s.provenance->>'scanScope','repository')='repository' AND (git_branch<>r.default_branch OR s.id=r.latest_scan_id)
 ORDER BY git_branch,coalesce(observed_at,recorded_at) DESC,s.id DESC) b WHERE id>$3 ORDER BY id LIMIT $4")
 .bind(org).bind(repo).bind(after).bind(limit+1).fetch_all(&s.pools.read).await?;
    Ok(page(rows, limit))
}
async fn scan_findings(
    State(s): State<AppState>,
    AuthUser(c): AuthUser,
    AppPath(id): AppPath<Uuid>,
    AppQuery(q): AppQuery<Page>,
) -> Output {
    let (after, limit, _) = q.bounds()?;
    let org = tenant(&s, &c).await?;
    let rows=sqlx::query_scalar("SELECT jsonb_build_object('id',id,'ruleId',rule_id,'ruleName',rule_name,'fingerprint',fingerprint,'location',location,'severity',severity,'suggestedFix',suggested_fix) FROM scan_findings WHERE org_id=$1 AND scan_uuid=$2 AND id>$3 ORDER BY id LIMIT $4")
 .bind(org).bind(id).bind(after).bind(limit+1).fetch_all(&s.pools.read).await?;
    if rows.is_empty()
        && !sqlx::query_scalar::<_, bool>(
            "SELECT EXISTS(SELECT 1 FROM scans WHERE org_id=$1 AND scan_uuid=$2)",
        )
        .bind(org)
        .bind(id)
        .fetch_one(&s.pools.read)
        .await?
    {
        return Err(missing());
    }
    Ok(page(rows, limit))
}
async fn comparison(
    State(s): State<AppState>,
    AuthUser(c): AuthUser,
    AppPath(id): AppPath<Uuid>,
) -> Output {
    let org = tenant(&s, &c).await?;
    let value=sqlx::query_scalar("SELECT scan_comparison||jsonb_build_object('previousScanUuid',provenance->'previousScanUuid','regression',(provenance->>'previousScanUuid') IS NOT NULL AND (coalesce((scan_comparison->>'newlyAdded')::int,0)>0 OR eco_score<(scan_comparison->>'prevScore')::float8)) FROM scans WHERE org_id=$1 AND scan_uuid=$2")
 .bind(org).bind(id).fetch_optional(&s.pools.read).await?.ok_or_else(missing)?;
    Ok(Json(value))
}
async fn detail(
    State(s): State<AppState>,
    AuthUser(c): AuthUser,
    AppPath(id): AppPath<i64>,
) -> Output {
    let org = tenant(&s, &c).await?;
    let mut value = sqlx::query_scalar::<_, Value>(finding_query!(" AND f.id=$2"))
        .bind(org)
        .bind(id)
        .fetch_optional(&s.pools.primary)
        .await?
        .ok_or_else(missing)?;
    let evidence = sqlx::query_scalar::<_, Value>(
        "SELECT jsonb_build_object('ruleName', sf.rule_name, 'suggestedFix', sf.suggested_fix,
                                    'scanUuid', s.scan_uuid)
           FROM finding_state f
           JOIN repositories r ON r.id=f.repo_id AND r.org_id=f.org_id
           JOIN scans s ON s.org_id=f.org_id AND s.id=r.latest_scan_id AND s.repo_id=r.id
           JOIN scan_findings sf ON sf.scan_uuid=s.scan_uuid AND sf.org_id=f.org_id
                                AND sf.repo_id=f.repo_id AND sf.fingerprint=f.fingerprint
          WHERE f.org_id=$1 AND f.id=$2 LIMIT 1",
    )
    .bind(org)
    .bind(id)
    .fetch_optional(&s.pools.primary)
    .await?;
    value["evidence"] = json!(evidence);
    Ok(Json(value))
}
async fn history(
    State(s): State<AppState>,
    AuthUser(c): AuthUser,
    AppPath(id): AppPath<i64>,
    AppQuery(q): AppQuery<Page>,
) -> Output {
    let (after, limit, _) = q.bounds()?;
    let org = tenant(&s, &c).await?;
    let rows=sqlx::query_scalar("SELECT jsonb_build_object('id',e.id,'actor',actor,'event',event,'comment',comment,'createdAt',created_at) FROM finding_events e JOIN finding_state f ON f.id=e.finding_id WHERE f.org_id=$1 AND f.id=$2 AND e.id>$3 ORDER BY e.id LIMIT $4")
 .bind(org).bind(id).bind(after).bind(limit+1).fetch_all(&s.pools.primary).await?;
    Ok(page(rows, limit))
}
