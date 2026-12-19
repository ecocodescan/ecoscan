//! PostgreSQL 19 implementation of [`TelemetryRepository`] optimized for 1,000+ teams,
//! 10,000+ repositories, 100,000+ users, and high-frequency CI scan ingestion.

use crate::application::ports::{
    BoxFuture, CallerContext, NewSessionInput, NewUserInput, RbacRole, RepoListQuery,
    ScanListQuery, StoredApiKeyCaller, StoredSessionUser, StoredUser, TeamListQuery,
    TelemetryRepository,
};
use crate::domain::models::{
    ApiKeyCreatedResponse, ApiKeySummary, ApiKeysResponse, AuditEventRecord, AuditEventsResponse,
    BatchScanResponse, DirectoryTotals, EcoGrade, IngestFindingInput, IngestScanRequest,
    MultiMetricTrends, OffendingFile, OffendingRule, OverviewSummary, QualityGatePolicy,
    QualityGateStatus, RealWorldImpact, RepoType, RepositoriesResponse, RepositoryRecord,
    ScanComparison, ScanRecordSummary, ScansListResponse, SessionRecord, SeverityBreakdown,
    SeverityLevel, SustainabilityFinding, TeamDetailResponse, TeamMember, TeamMutationPayload,
    TeamSummary, TeamsResponse,
};
use crate::domain::pagination::KeysetCursor;
use crate::domain::scoring::{
    calculate_real_world_impact, calculate_waste_cost_usd, compute_eco_grade,
    compute_eco_score_and_edr, count_severities, derive_gate_status, evaluate_quality_gate, round1,
    round2,
};
use crate::domain::validation::sanitize_slug;
use crate::error::{AppError, AppResult};
use crate::infrastructure::db::DatabasePools;
use serde_json::Value;
use sha2::{Digest, Sha256};
use sqlx::{Postgres, Row, Transaction};
use std::collections::{BTreeMap, HashMap};
use time::OffsetDateTime;
use uuid::Uuid;

/// Concrete PostgreSQL repository backed by primary + read-replica pools.
#[derive(Clone)]
pub struct PostgresTelemetryRepo {
    pools: DatabasePools,
}

impl PostgresTelemetryRepo {
    /// Creates a new repository handle over the configured [`DatabasePools`].
    pub fn new(pools: DatabasePools) -> Self {
        Self { pools }
    }

    pub async fn oldest_job_seconds(pools: &DatabasePools) -> AppResult<i64> {
        Ok(sqlx::query_scalar(
            "SELECT COALESCE(extract(epoch FROM now()-min(queued_at))::bigint,0) FROM rollup_jobs",
        )
        .fetch_one(&pools.primary)
        .await?)
    }

    /// Process a bounded transactional outbox. A crash releases the lock and retains jobs.
    pub async fn process_pending(pools: &DatabasePools) -> AppResult<usize> {
        let mut tx = pools.primary.begin().await?;
        let candidates: Vec<i64> = sqlx::query_scalar(
            "SELECT org_id FROM rollup_jobs GROUP BY org_id ORDER BY min(id) LIMIT 32",
        )
        .fetch_all(&mut *tx)
        .await?;
        let mut selected = None;
        for id in candidates {
            if sqlx::query_scalar::<_, bool>(
                "SELECT pg_try_advisory_xact_lock(7302005::int,hashint8($1))",
            )
            .bind(id)
            .fetch_one(&mut *tx)
            .await?
            {
                selected = Some(id);
                break;
            }
        }
        let Some(org) = selected else {
            tx.commit().await?;
            return Ok(0);
        };
        let jobs:Vec<(i64,i64,i64)>=sqlx::query_as("SELECT id,org_id,team_id FROM rollup_jobs WHERE org_id=$1 ORDER BY id LIMIT 10000 FOR UPDATE SKIP LOCKED")
            .bind(org).fetch_all(&mut *tx).await?;
        use std::collections::BTreeSet;
        for team in jobs.iter().map(|j| j.2).collect::<BTreeSet<_>>() {
            Self::refresh_team_rollups_tx(&mut tx, team).await?;
        }
        for org in jobs.iter().map(|j| j.1).collect::<BTreeSet<_>>() {
            Self::refresh_org_overview_tx(&mut tx, org).await?;
        }
        if !jobs.is_empty() {
            sqlx::query("DELETE FROM rollup_jobs WHERE id=ANY($1)")
                .bind(jobs.iter().map(|j| j.0).collect::<Vec<_>>())
                .execute(&mut *tx)
                .await?;
        }
        tx.commit().await?;
        Ok(jobs.len())
    }

    /// Store the last observation per UTC day and return only observed dates.
    async fn observe(
        tx: &mut Transaction<'_, Postgres>,
        scope: &str,
        id: i64,
        values: [f64; 4],
        observed: Option<OffsetDateTime>,
    ) -> AppResult<MultiMetricTrends> {
        sqlx::query("INSERT INTO daily_metrics (scope,entity_id,score,energy,co2,sci,day)
            VALUES ($1,$2,$3,$4,$5,$6,(coalesce($7,now()) AT TIME ZONE 'UTC')::date) ON CONFLICT(scope,entity_id,day)
            DO UPDATE SET score=excluded.score, energy=excluded.energy, co2=excluded.co2,sci=excluded.sci")
            .bind(scope).bind(id).bind(values[0]).bind(values[1]).bind(values[2]).bind(values[3]).bind(observed).execute(&mut **tx).await?;
        let rows=sqlx::query("SELECT day::text AS label, (now() AT TIME ZONE 'UTC')::date-day AS age,score,energy,co2,sci FROM daily_metrics
            WHERE scope=$1 AND entity_id=$2 AND day>(now() AT TIME ZONE 'UTC')::date-365 ORDER BY day")
            .bind(scope).bind(id).fetch_all(&mut **tx).await?;
        let mut result = MultiMetricTrends::default();
        for row in rows {
            let age: i32 = row.try_get("age")?;
            result.dates.push(row.try_get("label")?);
            for (key, series) in [
                ("score", &mut result.score),
                ("energy", &mut result.energy),
                ("co2", &mut result.co2),
                ("sci", &mut result.sci),
            ] {
                let v: f64 = row.try_get(key)?;
                if age < 7 {
                    series.wow.push(v);
                }
                if age < 90 {
                    series.qtr.push(v);
                }
                series.year.push(v);
            }
        }
        Ok(result)
    }

    /// Recomputes `org_overview_rollups` atomically inside an open transaction.
    pub(crate) async fn refresh_org_overview_tx(
        tx: &mut Transaction<'_, Postgres>,
        org_id: i64,
    ) -> AppResult<()> {
        let org_slug: String = sqlx::query_scalar("SELECT slug FROM organizations WHERE id = $1")
            .bind(org_id)
            .fetch_one(&mut **tx)
            .await?;

        let team_count: i64 = sqlx::query_scalar("SELECT COUNT(*) FROM teams WHERE org_id = $1")
            .bind(org_id)
            .fetch_one(&mut **tx)
            .await?;

        let agg = sqlx::query(
            "SELECT
                COUNT(*) AS repos_count, COUNT(latest_scan_id) AS observed,
                COUNT(*) FILTER (WHERE gate = 'PASSED') AS passed_gates_count,
                COALESCE(AVG(score) FILTER (WHERE latest_scan_id IS NOT NULL),0.0) AS avg_score,
                COALESCE(SUM(avoidable_waste_kwh), 0)::BIGINT AS total_waste_kwh,
                COALESCE(SUM(co2_kg_yr), 0.0) AS total_co2_kg,
                COALESCE(SUM(co2_kg_yr) FILTER (WHERE carbon_model IS NOT NULL)*1000000.0
                  / NULLIF(SUM((carbon_model->>'annualRequests')::float8),0),0.0) AS avg_sci,
                COALESCE(SUM((real_world_impact_json->>'energySavedKwh')::bigint),0)::bigint AS saved_energy,
                SUM((real_world_impact_json->>'co2SavedKgYr')::float8) AS saved_co2,
                COUNT(carbon_model) AS modeled,
                COALESCE(SUM(critical_count), 0)::INT AS critical_sum,
                COALESCE(SUM(high_count), 0)::INT AS high_sum,
                COALESCE(SUM(medium_count), 0)::INT AS medium_sum,
                COALESCE(SUM(low_count), 0)::INT AS low_sum,
                COALESCE(SUM(open_issues), 0)::INT AS total_issues
             FROM repositories
             WHERE org_id = $1",
        )
        .bind(org_id)
        .fetch_one(&mut **tx)
        .await?;

        let repos_count: i64 = agg.try_get("repos_count")?;
        let passed_gates_count: i64 = agg.try_get("passed_gates_count")?;
        let avg_score_raw: f64 = agg.try_get("avg_score")?;
        let observed: i64 = agg.try_get("observed")?;
        let eco_score = round1(avg_score_raw);
        let grade = if observed == 0 {
            EcoGrade::Unscanned
        } else {
            compute_eco_grade(eco_score)
        };
        let avoidable_waste_kwh: i64 = agg.try_get("total_waste_kwh")?;
        let waste_cost_usd = calculate_waste_cost_usd(avoidable_waste_kwh);
        let total_co2_f64: f64 = agg.try_get("total_co2_kg")?;
        let co2_emissions_kg_yr = total_co2_f64.round() as i64;
        let sci_g_per_1k_req = round2(agg.try_get::<f64, _>("avg_sci")?);
        let quality_gate_pass_rate = if observed > 0 {
            round1(passed_gates_count as f64 * 100.0 / observed as f64)
        } else {
            0.0
        };
        let impact = calculate_real_world_impact(
            agg.try_get("saved_energy")?,
            agg.try_get("saved_co2")?,
            (agg.try_get::<i64, _>("modeled")? > 0).then_some(total_co2_f64),
            "",
        );
        let trends = if observed == 0 {
            MultiMetricTrends::default()
        } else {
            Self::observe(
                tx,
                "org",
                org_id,
                [
                    eco_score,
                    avoidable_waste_kwh as f64,
                    total_co2_f64,
                    sci_g_per_1k_req,
                ],
                None,
            )
            .await?
        };
        let critical_count: i32 = agg.try_get("critical_sum")?;
        let high_count: i32 = agg.try_get("high_sum")?;
        let medium_count: i32 = agg.try_get("medium_sum")?;
        let low_count: i32 = agg.try_get("low_sum")?;
        let total_issues: i32 = agg.try_get("total_issues")?;

        let impact_json = serde_json::to_value(&impact).unwrap_or(Value::Null);
        let trends_json = serde_json::to_value(&trends).unwrap_or(Value::Null);

        sqlx::query(
            "INSERT INTO org_overview_rollups (
                org_id, organization_name, eco_score, grade, avoidable_waste_kwh, waste_cost_usd,
                co2_emissions_kg_yr, sci_g_per_1k_req, teams_count, repos_count, passed_gates_count,
                quality_gate_pass_rate, critical_count, high_count, medium_count, low_count, total_issues,
                real_world_impact_json, trends_json, updated_at
             ) VALUES (
                $1, $2, $3, $4, $5, $6,
                $7, $8, $9, $10, $11,
                $12, $13, $14, $15, $16, $17,
                $18, $19, NOW()
             )
             ON CONFLICT (org_id) DO UPDATE SET
                organization_name = EXCLUDED.organization_name,
                eco_score = EXCLUDED.eco_score,
                grade = EXCLUDED.grade,
                avoidable_waste_kwh = EXCLUDED.avoidable_waste_kwh,
                waste_cost_usd = EXCLUDED.waste_cost_usd,
                co2_emissions_kg_yr = EXCLUDED.co2_emissions_kg_yr,
                sci_g_per_1k_req = EXCLUDED.sci_g_per_1k_req,
                teams_count = EXCLUDED.teams_count,
                repos_count = EXCLUDED.repos_count,
                passed_gates_count = EXCLUDED.passed_gates_count,
                quality_gate_pass_rate = EXCLUDED.quality_gate_pass_rate,
                critical_count = EXCLUDED.critical_count,
                high_count = EXCLUDED.high_count,
                medium_count = EXCLUDED.medium_count,
                low_count = EXCLUDED.low_count,
                total_issues = EXCLUDED.total_issues,
                real_world_impact_json = EXCLUDED.real_world_impact_json,
                trends_json = EXCLUDED.trends_json,
                updated_at = NOW()",
        )
        .bind(org_id)
        .bind(org_slug)
        .bind(eco_score)
        .bind(grade.as_str())
        .bind(avoidable_waste_kwh)
        .bind(waste_cost_usd)
        .bind(co2_emissions_kg_yr)
        .bind(sci_g_per_1k_req)
        .bind(team_count as i32)
        .bind(repos_count as i32)
        .bind(passed_gates_count as i32)
        .bind(quality_gate_pass_rate)
        .bind(critical_count)
        .bind(high_count)
        .bind(medium_count)
        .bind(low_count)
        .bind(total_issues)
        .bind(impact_json)
        .bind(trends_json)
        .execute(&mut **tx)
        .await?;

        Ok(())
    }

    async fn resolve_org_id_optional(&self, org_slug: &str) -> AppResult<Option<i64>> {
        let normalized = org_slug.trim().to_ascii_lowercase();
        let row = sqlx::query_scalar::<_, i64>(
            "SELECT id FROM organizations WHERE lower(slug) = $1 LIMIT 1",
        )
        .bind(&normalized)
        .fetch_optional(&self.pools.read)
        .await?;
        Ok(row)
    }

    async fn resolve_org_id(&self, org_slug: &str) -> AppResult<i64> {
        self.resolve_org_id_optional(org_slug)
            .await?
            .ok_or_else(|| AppError::NotFound(format!("Organization '{org_slug}' not found")))
    }

    async fn ensure_org_id_tx(
        tx: &mut Transaction<'_, Postgres>,
        org_slug: &str,
    ) -> AppResult<i64> {
        let normalized = org_slug.trim().to_ascii_lowercase();
        if let Some(id) = sqlx::query_scalar("SELECT id FROM organizations WHERE slug=$1")
            .bind(&normalized)
            .fetch_optional(&mut **tx)
            .await?
        {
            return Ok(id);
        }
        let id: i64 = sqlx::query_scalar(
            "INSERT INTO organizations (slug, name)
             VALUES ($1, $2)
             ON CONFLICT (slug) DO UPDATE SET updated_at = NOW()
             RETURNING id",
        )
        .bind(&normalized)
        .bind(org_slug.trim())
        .fetch_one(&mut **tx)
        .await?;
        Ok(id)
    }

    pub(crate) async fn refresh_team_rollups_tx(
        tx: &mut Transaction<'_, Postgres>,
        team_id: i64,
    ) -> AppResult<()> {
        let members_count: i64 =
            sqlx::query_scalar("SELECT COUNT(*) FROM team_members WHERE team_id = $1")
                .bind(team_id)
                .fetch_one(&mut **tx)
                .await?;

        let agg = sqlx::query(
            "SELECT
                COUNT(*) AS repos_count, COUNT(latest_scan_id) AS observed,
                COALESCE(AVG(score) FILTER (WHERE latest_scan_id IS NOT NULL),0.0) AS avg_score,
                COALESCE(SUM(avoidable_waste_kwh), 0)::BIGINT AS waste_kwh,
                COALESCE(SUM(co2_kg_yr), 0.0) AS co2_sum,
                COALESCE(SUM(co2_kg_yr) FILTER (WHERE carbon_model IS NOT NULL)*1000000.0
                  / NULLIF(SUM((carbon_model->>'annualRequests')::float8),0),0.0) AS avg_sci,
                COALESCE(AVG(sqale_edr_pct) FILTER (WHERE latest_scan_id IS NOT NULL), 0.0) AS avg_edr,
                COALESCE(SUM((real_world_impact_json->>'energySavedKwh')::bigint),0)::bigint AS saved_energy,
                SUM((real_world_impact_json->>'co2SavedKgYr')::float8) AS saved_co2,
                COUNT(carbon_model) AS modeled,
                COALESCE(SUM(critical_count), 0)::INT AS crit_sum,
                COALESCE(SUM(high_count), 0)::INT AS high_sum,
                COALESCE(SUM(medium_count), 0)::INT AS med_sum,
                COALESCE(SUM(low_count), 0)::INT AS low_sum,
                COALESCE(SUM(open_issues), 0)::INT AS open_sum,
                BOOL_AND(gate = 'PASSED') AS all_passed, BOOL_OR(gate='PENDING') AS any_pending
             FROM repositories
             WHERE team_id = $1",
        )
        .bind(team_id)
        .fetch_one(&mut **tx)
        .await?;

        let repos_count: i64 = agg.try_get("repos_count")?;
        let score = round1(agg.try_get::<f64, _>("avg_score")?);
        let observed: i64 = agg.try_get("observed")?;
        let grade = if observed == 0 {
            EcoGrade::Unscanned
        } else {
            compute_eco_grade(score)
        };
        let all_passed: Option<bool> = agg.try_get("all_passed")?;
        let gate = if observed < repos_count
            || observed == 0
            || agg
                .try_get::<Option<bool>, _>("any_pending")?
                .unwrap_or(false)
        {
            QualityGateStatus::Pending
        } else if all_passed.unwrap_or(false) {
            QualityGateStatus::Passed
        } else {
            QualityGateStatus::Failed
        };
        let waste_kwh: i64 = agg.try_get("waste_kwh")?;
        let waste_cost_usd = calculate_waste_cost_usd(waste_kwh);
        let co2_emissions = round1(agg.try_get::<f64, _>("co2_sum")?);
        let sci = round2(agg.try_get::<f64, _>("avg_sci")?);
        let edr = round1(agg.try_get::<f64, _>("avg_edr")?);
        let impact = calculate_real_world_impact(
            agg.try_get("saved_energy")?,
            agg.try_get("saved_co2")?,
            (agg.try_get::<i64, _>("modeled")? > 0).then_some(co2_emissions),
            "",
        );
        let trends = if observed == 0 {
            MultiMetricTrends::default()
        } else {
            Self::observe(
                tx,
                "team",
                team_id,
                [score, waste_kwh as f64, co2_emissions, sci],
                None,
            )
            .await?
        };

        sqlx::query(
            "UPDATE teams SET
                members_count = $2,
                repos_count = $3,
                score = $4,
                grade = $5,
                gate = $6,
                avoidable_waste_kwh = $7,
                waste_cost_usd = $8,
                co2_saved_kg_yr = $9,
                co2_emissions_kg_yr = $10,
                sci_g_per_1k_req = $11,
                sqale_edr_pct = $12,
                critical_count = $13,
                high_count = $14,
                medium_count = $15,
                low_count = $16,
                total_issues = $17,
                trends_json = $18,
                real_world_impact_json = $19,
                updated_at = NOW()
             WHERE id = $1",
        )
        .bind(team_id)
        .bind(members_count as i32)
        .bind(repos_count as i32)
        .bind(score)
        .bind(grade.as_str())
        .bind(gate.as_str())
        .bind(waste_kwh)
        .bind(waste_cost_usd)
        .bind(impact.co2_saved_kg_yr.unwrap_or_default().round() as i32)
        .bind(co2_emissions)
        .bind(sci)
        .bind(edr)
        .bind(agg.try_get::<i32, _>("crit_sum")?)
        .bind(agg.try_get::<i32, _>("high_sum")?)
        .bind(agg.try_get::<i32, _>("med_sum")?)
        .bind(agg.try_get::<i32, _>("low_sum")?)
        .bind(agg.try_get::<i32, _>("open_sum")?)
        .bind(serde_json::to_value(&trends).unwrap_or(Value::Null))
        .bind(serde_json::to_value(&impact).unwrap_or(Value::Null))
        .execute(&mut **tx)
        .await?;

        Ok(())
    }

    async fn fetch_members_for_teams(
        &self,
        team_ids: &[i64],
    ) -> AppResult<HashMap<i64, Vec<TeamMember>>> {
        if team_ids.is_empty() {
            return Ok(HashMap::new());
        }
        let rows = sqlx::query(
            "SELECT team_id, member_key, name, email, role
             FROM team_members
             WHERE team_id = ANY($1)
             ORDER BY id ASC",
        )
        .bind(team_ids)
        .fetch_all(&self.pools.read)
        .await?;

        let mut map: HashMap<i64, Vec<TeamMember>> = HashMap::with_capacity(team_ids.len());
        for row in rows {
            let tid: i64 = row.try_get("team_id")?;
            map.entry(tid).or_default().push(TeamMember {
                id: row.try_get("member_key")?,
                name: row.try_get("name")?,
                email: row.try_get("email")?,
                role: row.try_get("role")?,
            });
        }
        Ok(map)
    }

    async fn fetch_team_by_id_tx(
        tx: &mut Transaction<'_, Postgres>,
        team_id: i64,
    ) -> AppResult<TeamSummary> {
        let member_rows = sqlx::query(
            "SELECT member_key, name, email, role
             FROM team_members
             WHERE team_id = $1
             ORDER BY id ASC",
        )
        .bind(team_id)
        .fetch_all(&mut **tx)
        .await?;

        let members: Vec<TeamMember> = member_rows
            .into_iter()
            .map(|r| {
                Ok(TeamMember {
                    id: r.try_get("member_key")?,
                    name: r.try_get("name")?,
                    email: r.try_get("email")?,
                    role: r.try_get("role")?,
                })
            })
            .collect::<AppResult<Vec<_>>>()?;

        let row = sqlx::query(
            "SELECT id, slug, name, lead_name, confluence_url, languages_json,
                    members_count, repos_count, score, grade, gate,
                    avoidable_waste_kwh, waste_cost_usd, co2_saved_kg_yr,
                    co2_emissions_kg_yr, sci_g_per_1k_req, sqale_edr_pct,
                    critical_count, high_count, medium_count, low_count, total_issues,
                    trends_json, real_world_impact_json
             FROM teams WHERE id = $1",
        )
        .bind(team_id)
        .fetch_one(&mut **tx)
        .await?;

        row_to_team_summary(&row, members)
    }

    pub(crate) async fn record_audit_tx(
        tx: &mut Transaction<'_, Postgres>,
        org_id: i64,
        caller: &CallerContext,
        action: &str,
        resource_type: &str,
        resource_id: &str,
        metadata: Value,
    ) -> AppResult<()> {
        sqlx::query(
            "INSERT INTO audit_events (org_id, actor_user_id, actor_email, action, resource_type, resource_id, request_id, metadata_json)
             VALUES ($1, $2, $3, $4, $5, $6, $7, $8)",
        )
        .bind(org_id)
        .bind(caller.user_id)
        .bind(&caller.email)
        .bind(action)
        .bind(resource_type)
        .bind(resource_id)
        .bind(&caller.request_id)
        .bind(metadata)
        .execute(&mut **tx)
        .await?;
        Ok(())
    }

    pub(crate) async fn check_scope(
        tx: &mut Transaction<'_, Postgres>,
        org: i64,
        caller: &CallerContext,
        scan: &IngestScanRequest,
    ) -> AppResult<()> {
        if let Some(key) = caller.key_id {
            let scopes:Vec<String>=sqlx::query_scalar("SELECT scopes FROM api_keys WHERE id=$1 AND org_id=$2 AND is_active AND (expires_at IS NULL OR expires_at>now()) FOR SHARE")
            .bind(key).bind(org).fetch_optional(&mut **tx).await?.ok_or_else(||AppError::Forbidden("Inactive credential".into()))?;
            if !scopes.iter().any(|s| s == "scans:write")
                || scopes.iter().any(|s| {
                    s.strip_prefix("team:")
                        .is_some_and(|v| !v.eq_ignore_ascii_case(scan.team.trim()))
                        || s.strip_prefix("repository:")
                            .is_some_and(|v| !v.eq_ignore_ascii_case(scan.repository.trim()))
                })
            {
                return Err(AppError::Forbidden("Scan outside credential scope".into()));
            }
        }
        Ok(())
    }
    pub(crate) async fn ingest_single_scan_tx(
        tx: &mut Transaction<'_, Postgres>,
        org_id: i64,
        caller: &CallerContext,
        idempotency_key: Option<&str>,
        payload: IngestScanRequest,
    ) -> AppResult<ScanRecordSummary> {
        Self::check_scope(tx, org_id, caller, &payload).await?;
        let scan_key = payload.scan_id.map(|id| id.to_string());
        let idempotency_key = idempotency_key.or(scan_key.as_deref());
        let mut hash = None;
        if let Some(key) = idempotency_key {
            let bytes =
                serde_json::to_vec(&payload).map_err(|e| AppError::Internal(e.to_string()))?;
            hash = Some(format!("{:x}", Sha256::digest(bytes)));
            sqlx::query("SELECT pg_advisory_xact_lock(hashtextextended($1,$2))")
                .bind(key)
                .bind(org_id)
                .execute(&mut **tx)
                .await?;
            if let Some(row)=sqlx::query("SELECT response_json,request_hash FROM scan_idempotency WHERE org_id=$1 AND idempotency_key=$2")
                .bind(org_id).bind(key).fetch_optional(&mut **tx).await?{
                if row.try_get::<Option<String>,_>("request_hash")?!=hash{
                    return Err(AppError::Conflict("Idempotency key reused for different scan".into()));
                }
                return serde_json::from_value(row.try_get("response_json")?).map_err(|e|AppError::Internal(e.to_string()));
            }
        }
        sqlx::query("SELECT pg_advisory_xact_lock(hashtextextended(lower($1),-$2::bigint))")
            .bind(payload.repository.trim())
            .bind(org_id)
            .execute(&mut **tx)
            .await?;

        let config:Option<Value>=sqlx::query_scalar("SELECT config FROM sustainability_settings WHERE org_id=$1 AND kind='rules' AND scope='*' FOR SHARE").bind(org_id).fetch_optional(&mut **tx).await?;
        let config = config.unwrap_or(Value::Null);
        let expected = config["version"].as_str();
        let enforced = config["enforce"] == true;
        let scope = payload.scan_scope.as_deref().unwrap_or("repository");
        if enforced
            && (expected.is_none()
                || payload.rule_pack_version.as_deref() != expected
                || payload.rule_ids.is_none()
                || serde_json::json!(payload.rule_ids) != config["ruleIds"])
        {
            return Err(AppError::Conflict(
                "Scan does not match the enforced organization rule pack".into(),
            ));
        }
        // Upsert team if not yet registered
        let team_name = payload.team.trim().to_string();
        let team_slug = sanitize_slug(&team_name);
        let team_id: i64 = if let Some(id) =
            sqlx::query_scalar("SELECT id FROM teams WHERE org_id=$1 AND name_lower=lower($2)")
                .bind(org_id)
                .bind(&team_name)
                .fetch_optional(&mut **tx)
                .await?
        {
            id
        } else {
            sqlx::query_scalar(
                "INSERT INTO teams (org_id, slug, name, lead_name, languages_json)
             VALUES ($1, $2, $3, $4, $5)
             ON CONFLICT (org_id, name_lower) DO UPDATE SET updated_at = NOW()
             RETURNING id",
            )
            .bind(org_id)
            .bind(&team_slug)
            .bind(&team_name)
            .bind("")
            .bind(serde_json::json!([payload.language]))
            .fetch_one(&mut **tx)
            .await?
        };

        let severities = count_severities(&payload.findings);
        let (computed_score, edr_pct) = compute_eco_score_and_edr(
            payload.files_scanned,
            payload.lines_scanned,
            &payload.findings,
        );
        let eco_score = round1(
            payload
                .eco_score
                .unwrap_or(computed_score)
                .clamp(0.0, 100.0),
        );
        let grade = compute_eco_grade(eco_score);

        let model = payload.carbon_model.as_ref();
        let pue = model.map_or(1.0, |m| m.pue);
        let total_energy_kwh = model
            .map(|m| m.energy_kwh.round() as i64)
            .or(payload.total_energy_kwh)
            .unwrap_or_default();
        let avoidable_waste_kwh = model
            .map(|m| m.avoidable_kwh.round() as i64)
            .or(payload.avoidable_waste_kwh)
            .unwrap_or_default();
        let waste_cost_usd = calculate_waste_cost_usd(avoidable_waste_kwh);
        let co2_kg_yr = model
            .map(|m| m.emissions_kg())
            .or(payload.co2_kg_yr)
            .unwrap_or_default();
        let sci_g_per_1k_req = model
            .map(|m| m.sci())
            .or(payload.sci_g_per_1k_req)
            .unwrap_or_default();

        let policy:Option<Value>=sqlx::query_scalar("SELECT config FROM sustainability_settings WHERE org_id=$1 AND kind='policy' AND scope IN ('*',$2) ORDER BY scope='*' LIMIT 1")
           .bind(org_id).bind(payload.repository.trim().to_ascii_lowercase()).fetch_optional(&mut **tx).await?;
        let qg_policy = match policy {
            Some(p) => crate::domain::scoring::evaluate_thresholds(
                eco_score,
                sci_g_per_1k_req,
                severities.critical,
                edr_pct,
                p["minScore"].as_f64().unwrap_or(80.),
                p["maxSci"].as_f64().unwrap_or(1.5),
                p["maxEdr"].as_f64().unwrap_or(5.),
            ),
            None => {
                evaluate_quality_gate(eco_score, sci_g_per_1k_req, severities.critical, edr_pct)
            }
        };
        let gate = if model.is_none() && payload.sci_g_per_1k_req.is_none() {
            QualityGateStatus::Pending
        } else {
            derive_gate_status(&qg_policy)
        };

        let now = OffsetDateTime::now_utc();
        let observed = payload
            .observed_at
            .as_deref()
            .map(crate::domain::validation::observation_time)
            .transpose()?
            .unwrap_or(now);
        let branch = payload.git_branch.trim();
        let repo:Option<(i64,String,i64)>=sqlx::query_as("SELECT id,default_branch,team_id FROM repositories WHERE org_id=$1 AND name_lower=lower($2)")
            .bind(org_id).bind(payload.repository.trim()).fetch_optional(&mut **tx).await?;
        let default_branch = repo
            .as_ref()
            .map(|r| r.1.as_str())
            .or(payload.default_branch.as_deref())
            .unwrap_or(branch)
            .trim();
        let mut promote = branch == default_branch
            && scope == "repository"
            && (enforced || payload.rule_ids.is_none());
        let mut prev_row = None;
        if let Some((id, _, _)) = &repo {
            if caller.key_id.is_some() && repo.as_ref().is_some_and(|r| r.2 != team_id) {
                return Err(AppError::Forbidden(
                    "CI keys cannot transfer repository ownership".into(),
                ));
            }
            if promote {
                promote=sqlx::query_scalar("SELECT latest_observed_at IS NULL OR latest_observed_at <= $2 FROM repositories WHERE id=$1").bind(id).bind(observed).fetch_one(&mut **tx).await?;
            }
            prev_row = sqlx::query(
                "SELECT scan_uuid,eco_score,avoidable_waste_kwh,co2_kg_yr,carbon_model
                FROM scans WHERE org_id=$1 AND repo_id=$2 AND git_branch=$3
                  AND coalesce(observed_at,recorded_at)<=$4
                  AND coalesce(provenance->>'scanScope','repository')=$5
                  AND (provenance->>'rulesetVersion') IS NOT DISTINCT FROM $6
                  AND methodology_version IS NOT DISTINCT FROM $7
                ORDER BY coalesce(observed_at,recorded_at) DESC,id DESC LIMIT 1",
            )
            .bind(org_id)
            .bind(id)
            .bind(branch)
            .bind(observed)
            .bind(scope)
            .bind(&payload.ruleset_version)
            .bind(&payload.methodology_version)
            .fetch_optional(&mut **tx)
            .await?;
        }
        let prev_score = prev_row.as_ref().map_or(eco_score, |r| r.get("eco_score"));
        let prior: Vec<String> = if let Some(r) = &prev_row {
            sqlx::query_scalar(
                "SELECT fingerprint FROM scan_findings WHERE org_id=$1 AND scan_uuid=$2",
            )
            .bind(org_id)
            .bind(r.get::<Uuid, _>("scan_uuid"))
            .fetch_all(&mut **tx)
            .await?
        } else {
            vec![]
        };
        let fingerprints: Vec<_> = payload.findings.iter().map(finding_identity).collect();
        let (newly_added, resolved_issues) = diff_counts(prior, &fingerprints);
        let issues_delta = newly_added - resolved_issues;
        let comparison = ScanComparison {
            has_previous_scan: prev_row.is_some(),
            has_cache_data: payload.cache_hit_pct.is_some(),
            cache_hit_pct: round1(payload.cache_hit_pct.unwrap_or_default()),
            total_issues: severities.total,
            issues_delta,
            resolved_issues,
            newly_added,
            files_changed: 0,
            files_reanalyzed: i64::from(payload.files_scanned),
            energy_impact_kwh: prev_row.as_ref().map_or(0.0, |r| {
                avoidable_waste_kwh as f64 - f64::from(r.get::<i32, _>("avoidable_waste_kwh"))
            }),
            co2_impact_kg: prev_row
                .as_ref()
                .map_or(0.0, |r| co2_kg_yr - r.get::<f64, _>("co2_kg_yr")),
            prev_score,
            curr_score: eco_score,
            sqale_edr_pct: edr_pct,
            sqale_grade: compute_eco_grade((100.0 - edr_pct * 6.0).clamp(0.0, 100.0)),
        };

        let (top_files, top_rules, findings_dtos) = summarize_findings(
            &payload.findings,
            avoidable_waste_kwh,
            model.map_or(0.0, |m| m.grid_g_per_kwh / 1000.0),
        );
        // Emissions are not savings. Compare like-for-like annual workloads only.
        let prior_model = prev_row
            .as_ref()
            .map(|row| {
                row.try_get::<Option<sqlx::types::Json<crate::domain::models::CarbonModel>>, _>(
                    "carbon_model",
                )
            })
            .transpose()?
            .flatten();
        let comparable = model.zip(prior_model.as_deref()).filter(|(now, old)| {
            now.profile == old.profile && now.annual_requests == old.annual_requests
        });
        let impact = calculate_real_world_impact(
            comparable.map_or(0, |(now, old)| {
                (old.energy_kwh - now.energy_kwh).round() as i64
            }),
            comparable.map(|(now, old)| old.emissions_kg() - now.emissions_kg()),
            model.map(|m| m.emissions_kg()).or(payload.co2_kg_yr),
            model.map_or("", |m| m.profile.as_str()),
        );
        let trends = MultiMetricTrends::default();

        let repo_name = payload.repository.trim().to_string();
        let repo_url = payload
            .repository_url
            .clone()
            .filter(|s| !s.trim().is_empty())
            .unwrap_or_default();
        let sec_lang = payload.secondary_language.clone().unwrap_or_default();
        let repo_type_str = match payload.repo_type.unwrap_or(RepoType::SingleRepo) {
            RepoType::SingleRepo => "Single Repo",
            RepoType::Monorepo => "Monorepo",
        };

        let provider = payload.cloud_provider.as_deref().unwrap_or("unspecified");
        let repo_id: i64 = if !promote {
            if let Some((id, _, _)) = &repo {
                *id
            } else {
                sqlx::query_scalar("INSERT INTO repositories(org_id,team_id,public_id,name,url,language,default_branch,cloud_provider,cloud_region,pue) VALUES($1,$2,$3,$3,$4,$5,$6,$7,$8,$9) RETURNING id")
               .bind(org_id).bind(team_id).bind(&repo_name).bind(&repo_url).bind(payload.language.trim()).bind(default_branch).bind(provider).bind(payload.gcp_region.trim()).bind(pue).fetch_one(&mut **tx).await?
            }
        } else {
            sqlx::query_scalar(
                "INSERT INTO repositories (
                org_id, team_id, public_id, name, url, language, secondary_language,
                repo_type, default_branch, cloud_provider, cloud_region, pue,
                score, grade, gate, total_energy_kwh, avoidable_waste_kwh, waste_cost_usd,
                co2_kg_yr, sci_g_per_1k_req, sqale_edr_pct, open_issues,
                critical_count, high_count, medium_count, low_count,
                trends_json, real_world_impact_json, quality_gate_policy_json,
                scan_comparison_json, top_offending_files_json, top_offending_rules_json,
                latest_findings_json, updated_at
             ) VALUES (
                $1, $2, $3, $4, $5, $6, $7,
                $8, $9, $33, $10, $11,
                $12, $13, $14, $15, $16, $17,
                $18, $19, $20, $21,
                $22, $23, $24, $25,
                $26, $27, $28,
                $29, $30, $31,
                $32, NOW()
             )
             ON CONFLICT (org_id, name_lower) DO UPDATE SET
                team_id = EXCLUDED.team_id,
                url = EXCLUDED.url,
                language = EXCLUDED.language,
                secondary_language = EXCLUDED.secondary_language,
                repo_type = EXCLUDED.repo_type,
                default_branch = EXCLUDED.default_branch,
                cloud_provider = EXCLUDED.cloud_provider,
                cloud_region = EXCLUDED.cloud_region,
                pue = EXCLUDED.pue,
                score = EXCLUDED.score,
                grade = EXCLUDED.grade,
                gate = EXCLUDED.gate,
                total_energy_kwh = EXCLUDED.total_energy_kwh,
                avoidable_waste_kwh = EXCLUDED.avoidable_waste_kwh,
                waste_cost_usd = EXCLUDED.waste_cost_usd,
                co2_kg_yr = EXCLUDED.co2_kg_yr,
                sci_g_per_1k_req = EXCLUDED.sci_g_per_1k_req,
                sqale_edr_pct = EXCLUDED.sqale_edr_pct,
                open_issues = EXCLUDED.open_issues,
                critical_count = EXCLUDED.critical_count,
                high_count = EXCLUDED.high_count,
                medium_count = EXCLUDED.medium_count,
                low_count = EXCLUDED.low_count,
                trends_json = EXCLUDED.trends_json,
                real_world_impact_json = EXCLUDED.real_world_impact_json,
                quality_gate_policy_json = EXCLUDED.quality_gate_policy_json,
                scan_comparison_json = EXCLUDED.scan_comparison_json,
                top_offending_files_json = EXCLUDED.top_offending_files_json,
                top_offending_rules_json = EXCLUDED.top_offending_rules_json,
                latest_findings_json = EXCLUDED.latest_findings_json,
                updated_at = NOW()
             RETURNING id",
            )
            .bind(org_id)
            .bind(team_id)
            .bind(&repo_name)
            .bind(&repo_name)
            .bind(&repo_url)
            .bind(payload.language.trim())
            .bind(sec_lang)
            .bind(repo_type_str)
            .bind(payload.git_branch.trim())
            .bind(payload.gcp_region.trim())
            .bind(pue)
            .bind(eco_score)
            .bind(grade.as_str())
            .bind(gate.as_str())
            .bind(total_energy_kwh as i32)
            .bind(avoidable_waste_kwh as i32)
            .bind(waste_cost_usd as i32)
            .bind(co2_kg_yr)
            .bind(sci_g_per_1k_req)
            .bind(edr_pct)
            .bind(severities.total as i32)
            .bind(severities.critical as i32)
            .bind(severities.high as i32)
            .bind(severities.medium as i32)
            .bind(severities.low as i32)
            .bind(serde_json::to_value(&trends).unwrap_or(Value::Null))
            .bind(serde_json::to_value(&impact).unwrap_or(Value::Null))
            .bind(serde_json::to_value(&qg_policy).unwrap_or(Value::Null))
            .bind(serde_json::to_value(&comparison).unwrap_or(Value::Null))
            .bind(serde_json::to_value(&top_files).unwrap_or(Value::Null))
            .bind(serde_json::to_value(&top_rules).unwrap_or(Value::Null))
            .bind(serde_json::to_value(&findings_dtos).unwrap_or(Value::Null))
            .bind(provider)
            .fetch_one(&mut **tx)
            .await?
        };
        let scan_uuid = Uuid::now_v7();
        let provenance = serde_json::json!({"scanScope":scope,"expectedPackVersion":expected,"rulePackVersion":payload.rule_pack_version,"ruleIds":payload.rule_ids,"rulesetVersion":payload.ruleset_version,"coveragePercentage":payload.coverage_percentage,
          "cloudProvider":provider,"boundary":payload.boundary,"intensitySource":payload.intensity_source,
          "measurementType":if model.is_some(){"modeled"}else{"reported"},"functionalUnit":"1000 requests",
          "previousScanUuid":prev_row.as_ref().map(|r|r.get::<Uuid,_>("scan_uuid")),"promotedOnReceipt":promote});
        let scan_id: i64 = sqlx::query_scalar(
            "INSERT INTO scans (
                scan_uuid, org_id, team_id, repo_id, idempotency_key, ecoscan_version,
                git_branch, git_commit, gcp_region, gcp_machine_type, pue, duration_ms,
                files_scanned, lines_scanned, eco_score, eco_grade, gate, sqale_edr_pct,
                total_energy_kwh, avoidable_waste_kwh, waste_cost_usd, co2_kg_yr,
                sci_g_per_1k_req, critical_count, high_count, medium_count, low_count,
                total_issues, quality_gate_policy, scan_comparison, recorded_at,carbon_model,methodology_version,observed_at,provenance
             ) VALUES (
                $1, $2, $3, $4, $5, $6,
                $7, $8, $9, $10, $11, $12,
                $13, $14, $15, $16, $17, $18,
                $19, $20, $21, $22,
                $23, $24, $25, $26, $27,
                $28, $29, $30, $31,$32,$33,$34,$35
             )
             RETURNING id",
        )
        .bind(scan_uuid)
        .bind(org_id)
        .bind(team_id)
        .bind(repo_id)
        .bind(idempotency_key)
        .bind(payload.ecoscan_version.trim())
        .bind(payload.git_branch.trim())
        .bind(payload.git_commit.as_deref())
        .bind(payload.gcp_region.trim())
        .bind(payload.gcp_machine_type.as_deref())
        .bind(pue)
        .bind(payload.duration_ms)
        .bind(payload.files_scanned)
        .bind(payload.lines_scanned)
        .bind(eco_score)
        .bind(grade.as_str())
        .bind(gate.as_str())
        .bind(edr_pct)
        .bind(total_energy_kwh as i32)
        .bind(avoidable_waste_kwh as i32)
        .bind(waste_cost_usd as i32)
        .bind(co2_kg_yr)
        .bind(sci_g_per_1k_req)
        .bind(severities.critical as i32)
        .bind(severities.high as i32)
        .bind(severities.medium as i32)
        .bind(severities.low as i32)
        .bind(severities.total as i32)
        .bind(serde_json::to_value(&qg_policy).unwrap_or(Value::Null))
        .bind(serde_json::to_value(&comparison).unwrap_or(Value::Null))
        .bind(now).bind(model.map(sqlx::types::Json)).bind(&payload.methodology_version).bind(observed).bind(provenance)
        .fetch_one(&mut **tx)
        .await?;

        if promote {
            let trends = Self::observe(
                tx,
                "repo",
                repo_id,
                [
                    eco_score,
                    avoidable_waste_kwh as f64,
                    co2_kg_yr,
                    sci_g_per_1k_req,
                ],
                Some(observed),
            )
            .await?;
            sqlx::query("UPDATE repositories SET latest_scan_id=$2,carbon_model=$3,methodology_version=$4,trends_json=$5,latest_observed_at=$6 WHERE id=$1")
            .bind(repo_id).bind(scan_id).bind(model.map(sqlx::types::Json)).bind(&payload.methodology_version).bind(sqlx::types::Json(trends)).bind(observed)
            .execute(&mut **tx)
            .await?;
        }
        // Bulk UNNEST insert for partitioned `scan_findings` (zero N+1 inserts!)
        if !payload.findings.is_empty() {
            let n = payload.findings.len();

            let mut severities_vec = Vec::with_capacity(n);
            let mut rule_ids = Vec::with_capacity(n);
            let mut rule_names = Vec::with_capacity(n);
            let mut file_paths = Vec::with_capacity(n);
            let mut lines = Vec::with_capacity(n);
            let mut cols = Vec::with_capacity(n);
            let mut locations = Vec::with_capacity(n);
            let mut fixes = Vec::with_capacity(n);
            let mut kwhs = Vec::with_capacity(n);

            for f in &payload.findings {
                severities_vec.push(f.severity.as_str().to_string());
                rule_ids.push(f.rule_id.clone());
                rule_names.push(f.rule_name.clone());
                file_paths.push(f.file_path.clone());
                lines.push(f.line);
                cols.push(f.column);
                locations.push(format!("{}:{}:{}", f.file_path, f.line, f.column));
                fixes.push(f.suggested_fix.clone());
                kwhs.push(f.energy_impact_kwh.unwrap_or_default());
            }

            sqlx::query(
                "INSERT INTO scan_findings (
                    scan_uuid, org_id, repo_id, fingerprint, severity, rule_id, rule_name,
                    file_path, line_number, column_number, location, suggested_fix,
                    energy_impact_kwh, recorded_at
                 )
                 SELECT $1, $2, $3, u.fp, u.sev, u.rid, u.rname, u.fpath, u.ln, u.cn, u.loc, u.fix, u.kwh, $4
                 FROM UNNEST(
                    $5::text[], $6::text[], $7::text[], $8::text[],
                    $9::text[], $10::int4[], $11::int4[], $12::text[], $13::text[], $14::float8[]
                 ) AS u(fp, sev, rid, rname, fpath, ln, cn, loc, fix, kwh)",
            )
            .bind(scan_uuid)
            .bind(org_id)
            .bind(repo_id)
            .bind(now)
            .bind(&fingerprints)
            .bind(&severities_vec)
            .bind(&rule_ids)
            .bind(&rule_names)
            .bind(&file_paths)
            .bind(&lines)
            .bind(&cols)
            .bind(&locations)
            .bind(&fixes)
            .bind(&kwhs)
            .execute(&mut **tx)
            .await?;
        }

        if promote {
            sqlx::query("WITH changed AS (
             INSERT INTO finding_state(org_id,repo_id,fingerprint,rule_id,severity,location,first_seen,last_seen)
             SELECT DISTINCT ON(fingerprint) org_id,repo_id,fingerprint,rule_id,severity,location,$3,$3 FROM scan_findings
             WHERE scan_uuid=$1 AND org_id=$2 ORDER BY fingerprint,id
             ON CONFLICT(repo_id,fingerprint) DO UPDATE SET last_seen=$3,location=excluded.location,severity=excluded.severity,
             disposition=CASE WHEN finding_state.resolved_at IS NULL THEN finding_state.disposition ELSE 'open' END,
             revision=finding_state.revision+1,resolved_at=NULL
             RETURNING id,OLD.id AS previous_id,OLD.resolved_at AS previous_resolution)
             INSERT INTO finding_events(finding_id,event) SELECT id,CASE WHEN previous_resolution IS NULL THEN 'detected' ELSE 'reopened' END FROM changed WHERE previous_id IS NULL OR previous_resolution IS NOT NULL")
            .bind(scan_uuid).bind(org_id).bind(observed).execute(&mut **tx).await?;
            sqlx::query("WITH changed AS (UPDATE finding_state SET resolved_at=$2,revision=revision+1 WHERE repo_id=$1 AND resolved_at IS NULL AND ($4::text[] IS NULL OR rule_id=ANY($4)) AND NOT EXISTS (SELECT 1 FROM unnest($3::text[]) x WHERE x=finding_state.fingerprint) RETURNING id)
             INSERT INTO finding_events(finding_id,event) SELECT id,'resolved' FROM changed")
              .bind(repo_id).bind(observed).bind(&fingerprints).bind(&payload.rule_ids).execute(&mut **tx).await?;
        }
        if promote || repo.is_none() {
            let previous = repo.as_ref().map(|r| r.2);
            sqlx::query("INSERT INTO rollup_jobs (org_id,team_id) SELECT DISTINCT $1::bigint,t FROM unnest($2::bigint[]) t")
           .bind(org_id).bind(vec![team_id,previous.unwrap_or(team_id)]).execute(&mut **tx).await?;
        }
        let summary = ScanRecordSummary {
            scan_scope: payload.scan_scope,
            rule_pack_version: payload.rule_pack_version,
            expected_pack_version: expected.map(str::to_string),
            ruleset_version: payload.ruleset_version,
            methodology_version: payload.methodology_version,
            promoted: Some(promote),
            observed_at: Some(format_timestamp(observed)?),
            scan_uuid,
            organization: payload.organization.trim().to_string(),
            team: team_name,
            repository: repo_name,
            git_branch: payload.git_branch,
            git_commit: payload.git_commit,
            gcp_region: payload.gcp_region.clone(),
            eco_score,
            grade,
            gate,
            total_issues: severities.total,
            avoidable_waste_kwh,
            co2_kg_yr,
            sci_g_per_1k_req,
            recorded_at: format_timestamp(now)?,
        };

        if let Some(key) = idempotency_key {
            let resp_val = serde_json::to_value(&summary).unwrap_or(Value::Null);
            sqlx::query(
                "INSERT INTO scan_idempotency (org_id, idempotency_key, scan_uuid, response_json,request_hash)
                 VALUES ($1, $2, $3, $4,$5)
                 ON CONFLICT (org_id, idempotency_key) DO NOTHING",
            )
            .bind(org_id)
            .bind(key)
            .bind(scan_uuid)
            .bind(resp_val).bind(hash)
            .execute(&mut **tx)
            .await?;
        }

        Self::record_audit_tx(
            tx,
            org_id,
            caller,
            "scan.ingested",
            "scan",
            &scan_uuid.to_string(),
            serde_json::json!({
                "repository": summary.repository,
                "ecoScore": summary.eco_score,
                "gate": summary.gate,
            }),
        )
        .await?;

        Ok(summary)
    }
}

impl TelemetryRepository for PostgresTelemetryRepo {
    fn health_check(&self) -> BoxFuture<'_, AppResult<()>> {
        Box::pin(async move {
            // Check the current schema and runtime grants without reading tenant data
            // or giving the service access to the migration ledger.
            sqlx::query_scalar::<_, i32>(
                "SELECT 1
                 WHERE has_table_privilege('rollup_jobs', 'DELETE')
                   AND has_table_privilege('scan_jobs', 'UPDATE')
                   AND has_table_privilege('federated_subjects', 'SELECT')
                   AND has_table_privilege('password_recovery', 'DELETE')
                   AND has_table_privilege('registration_invites', 'INSERT')
                   AND has_table_privilege('scans', 'INSERT')
                   AND EXISTS (SELECT FROM information_schema.columns
                               WHERE table_schema=current_schema() AND table_name='teams'
                                 AND column_name='waste_cost_usd' AND data_type='bigint')
                   AND EXISTS (SELECT FROM information_schema.columns
                               WHERE table_schema=current_schema() AND table_name='repositories'
                                 AND column_name='latest_observed_at')",
            )
            .fetch_one(&self.pools.primary)
            .await
            .map_err(|_| {
                AppError::ServiceUnavailable("Database or application schema is not ready".into())
            })?;
            Ok(())
        })
    }

    fn get_overview(&self, org_slug: &str) -> BoxFuture<'_, AppResult<OverviewSummary>> {
        let slug = org_slug.to_string();
        Box::pin(async move {
            let Some(org_id) = self.resolve_org_id_optional(&slug).await? else {
                return Ok(empty_overview(&slug));
            };
            let row = sqlx::query(
                "SELECT organization_name, eco_score, grade, avoidable_waste_kwh, waste_cost_usd,
                        co2_emissions_kg_yr, sci_g_per_1k_req, teams_count, repos_count,
                        passed_gates_count, quality_gate_pass_rate,
                        critical_count, high_count, medium_count, low_count, total_issues,
                        real_world_impact_json, trends_json
                 FROM org_overview_rollups
                 WHERE org_id = $1
                 LIMIT 1",
            )
            .bind(org_id)
            .fetch_optional(&self.pools.read)
            .await?;

            let Some(row) = row else {
                return Ok(empty_overview(&slug));
            };

            let grade_str: String = row.try_get("grade")?;
            let impact: RealWorldImpact =
                serde_json::from_value(row.try_get("real_world_impact_json")?).unwrap_or_default();
            let trends: MultiMetricTrends =
                serde_json::from_value(row.try_get("trends_json")?).unwrap_or_default();

            Ok(OverviewSummary {
                organization_name: row.try_get("organization_name")?,
                eco_score: round1(row.try_get("eco_score")?),
                grade: parse_eco_grade(&grade_str),
                avoidable_waste_kwh: row.try_get("avoidable_waste_kwh")?,
                waste_cost_usd: row.try_get("waste_cost_usd")?,
                co2_emissions_kg_yr: row.try_get("co2_emissions_kg_yr")?,
                sci_g_per_1k_req: round2(row.try_get("sci_g_per_1k_req")?),
                teams_count: i64::from(row.try_get::<i32, _>("teams_count")?),
                repos_count: i64::from(row.try_get::<i32, _>("repos_count")?),
                passed_gates_count: i64::from(row.try_get::<i32, _>("passed_gates_count")?),
                quality_gate_pass_rate: round1(row.try_get("quality_gate_pass_rate")?),
                real_world_impact: impact,
                severity: SeverityBreakdown {
                    critical: i64::from(row.try_get::<i32, _>("critical_count")?),
                    high: i64::from(row.try_get::<i32, _>("high_count")?),
                    medium: i64::from(row.try_get::<i32, _>("medium_count")?),
                    low: i64::from(row.try_get::<i32, _>("low_count")?),
                    total: i64::from(row.try_get::<i32, _>("total_issues")?),
                },
                trends,
            })
        })
    }

    fn list_teams(
        &self,
        org_slug: &str,
        query: TeamListQuery,
    ) -> BoxFuture<'_, AppResult<TeamsResponse>> {
        let slug = org_slug.to_string();
        Box::pin(async move {
            let Some(org_id) = self.resolve_org_id_optional(&slug).await? else {
                return Ok(TeamsResponse {
                    totals: DirectoryTotals::default(),
                    items: vec![],
                    total: 0,
                    next_cursor: None,
                });
            };
            let search_pat = query
                .search
                .as_deref()
                .map(str::trim)
                .filter(|s| !s.is_empty())
                .map(|s| format!("%{}%", s.to_ascii_lowercase()));

            let gate_filter = query
                .gate
                .as_deref()
                .map(str::trim)
                .filter(|s| !s.is_empty() && !s.eq_ignore_ascii_case("ALL"))
                .map(|s| s.to_ascii_uppercase());

            let grade_filter = query
                .grade
                .as_deref()
                .map(str::trim)
                .filter(|s| !s.is_empty() && !s.eq_ignore_ascii_case("ALL"))
                .map(|s| s.to_ascii_uppercase());

            let ranked = query.sort_dir.as_deref() == Some("ranked");
            let sort = query.sort_by.as_deref().unwrap_or("score");
            if query.cursor.is_some() && sort != "score" {
                return Err(crate::error::AppError::Validation(
                    "Use offset for alternate ordering".into(),
                ));
            }
            let cursor = query
                .cursor
                .as_deref()
                .map(KeysetCursor::parse)
                .transpose()?;
            let cursor_score = cursor.as_ref().map(|c| c.score);
            let cursor_id = cursor.as_ref().map(|c| c.id);

            let summary = sqlx::query(
                "SELECT COUNT(*) AS total,
                        COUNT(*) FILTER (WHERE gate = 'PASSED') AS passed,
                        COALESCE(AVG(score) FILTER (WHERE grade <> 'N/A'),0) AS avg_score,
                        COALESCE(SUM(members_count),0)::bigint AS members,
                        COALESCE(SUM(repos_count),0)::bigint AS repositories,
                        COALESCE(SUM(total_issues),0)::bigint AS issues,
                        COALESCE(SUM(avoidable_waste_kwh),0)::bigint AS waste,
                        SUM((real_world_impact_json->>'co2SavedKgYr')::float8) AS saved
                 FROM teams
                 WHERE org_id = $1
                   AND ($2::text IS NULL OR lower(name) LIKE $2 OR lower(lead_name) LIKE $2)
                   AND ($3::text IS NULL OR gate = $3)
                   AND ($4::text IS NULL OR ($4 = 'CD' AND score < 75) OR ($4 = 'A' AND score >= 85) OR grade = $4)
                   AND (NOT $5 OR (gate <> 'PENDING' AND grade <> 'N/A'))",
            )
            .bind(org_id)
            .bind(search_pat.as_deref())
            .bind(gate_filter.as_deref())
            .bind(grade_filter.as_deref())
            .bind(ranked)
            .fetch_one(&self.pools.read)
            .await?;

            let total = summary.try_get("total")?;
            let totals = DirectoryTotals {
                passed: summary.try_get("passed")?,
                avg_score: round1(summary.try_get("avg_score")?),
                members: summary.try_get("members")?,
                repositories: summary.try_get("repositories")?,
                issues: summary.try_get("issues")?,
                waste_kwh: summary.try_get("waste")?,
                co2_saved_kg_yr: summary.try_get("saved")?,
            };
            let rows = sqlx::query(
                "SELECT id, slug, name, lead_name, confluence_url, languages_json,
                        members_count, repos_count, score, grade, gate,
                        avoidable_waste_kwh, waste_cost_usd, co2_saved_kg_yr,
                        co2_emissions_kg_yr, sci_g_per_1k_req, sqale_edr_pct,
                        critical_count, high_count, medium_count, low_count, total_issues,
                        '{}'::jsonb AS trends_json, real_world_impact_json
                 FROM teams
                 WHERE org_id = $1
                   AND ($2::text IS NULL OR lower(name) LIKE $2 OR lower(lead_name) LIKE $2)
                   AND ($3::text IS NULL OR gate = $3)
                   AND ($4::text IS NULL OR ($4 = 'CD' AND score < 75) OR ($4 = 'A' AND score >= 85) OR grade = $4)
                   AND (NOT $9 OR (gate <> 'PENDING' AND grade <> 'N/A'))
                   AND ($5::float8 IS NULL OR (score < $5 OR (score = $5 AND id > $6)))
                 ORDER BY CASE WHEN $10='name' THEN lower(name) END,
                          CASE WHEN $10='waste' THEN avoidable_waste_kwh END,
                          CASE WHEN $10='issues' THEN total_issues END DESC,
                          CASE WHEN $10='membersasc' THEN members_count END ASC,
                          CASE WHEN $10='membersdesc' THEN members_count END DESC,
                          CASE WHEN $10='reposasc' THEN repos_count END ASC,
                          CASE WHEN $10='reposdesc' THEN repos_count END DESC,
                          CASE WHEN $10='carbonasc' THEN co2_emissions_kg_yr END ASC,
                          CASE WHEN $10='carbondesc' THEN co2_emissions_kg_yr END DESC,
                          CASE WHEN $10='savedasc' THEN co2_saved_kg_yr END ASC,
                          CASE WHEN $10='saveddesc' THEN co2_saved_kg_yr END DESC,
                          CASE WHEN $10='scoreasc' THEN score END ASC,
                          CASE WHEN $10='wastedesc' THEN avoidable_waste_kwh END DESC,
                          CASE WHEN $10='issuesasc' THEN total_issues END ASC,
                          CASE WHEN $10='score' THEN score END DESC,
                          id ASC
                 LIMIT $7 OFFSET $8",
            )
            .bind(org_id)
            .bind(search_pat.as_deref())
            .bind(gate_filter.as_deref())
            .bind(grade_filter.as_deref())
            .bind(cursor_score)
            .bind(cursor_id)
            .bind(query.limit + 1)
            .bind(if cursor.is_some() { 0 } else { query.offset })
            .bind(ranked)
            .bind(sort)
            .fetch_all(&self.pools.read)
            .await?;

            let has_more = (rows.len() as i64) > query.limit;
            let trimmed_rows: Vec<_> = rows.into_iter().take(query.limit as usize).collect();
            let team_ids: Vec<i64> = trimmed_rows
                .iter()
                .filter_map(|r| r.try_get::<i64, _>("id").ok())
                .collect();

            let mut members_map = self.fetch_members_for_teams(&team_ids).await?;
            let mut items = Vec::with_capacity(trimmed_rows.len());
            for row in &trimmed_rows {
                let tid: i64 = row.try_get("id")?;
                let members = members_map.remove(&tid).unwrap_or_default();
                items.push(row_to_team_summary(row, members)?);
            }

            let next_cursor = if has_more && sort == "score" {
                items.last().and_then(|t| {
                    KeysetCursor {
                        score: t.score,
                        id: t.id,
                    }
                    .encode()
                })
            } else {
                None
            };

            Ok(TeamsResponse {
                totals,
                items,
                total,
                next_cursor,
            })
        })
    }

    fn get_team_detail(
        &self,
        org_slug: &str,
        team_id_or_slug: &str,
    ) -> BoxFuture<'_, AppResult<TeamDetailResponse>> {
        let slug = org_slug.to_string();
        let needle = team_id_or_slug.to_string();
        Box::pin(async move {
            let org_id = self.resolve_org_id(&slug).await?;
            let parsed_id = needle.trim().parse::<i64>().ok();
            let normalized = needle.trim().to_ascii_lowercase();

            let team_row = sqlx::query(
                "SELECT id, slug, name, lead_name, confluence_url, languages_json,
                        members_count, repos_count, score, grade, gate,
                        avoidable_waste_kwh, waste_cost_usd, co2_saved_kg_yr,
                        co2_emissions_kg_yr, sci_g_per_1k_req, sqale_edr_pct,
                        critical_count, high_count, medium_count, low_count, total_issues,
                        trends_json, real_world_impact_json,
                        CASE WHEN gate <> 'PENDING' AND grade <> 'N/A' THEN
                          (SELECT count(*) + 1 FROM teams other
                           WHERE other.org_id = $1 AND other.gate <> 'PENDING' AND other.grade <> 'N/A'
                             AND (other.score > teams.score OR (other.score = teams.score AND other.id < teams.id)))
                        END AS team_rank
                 FROM teams
                 WHERE org_id = $1
                   AND (($2::bigint IS NOT NULL AND id = $2)
                        OR lower(slug) = $3
                        OR lower(name) = $3)
                 LIMIT 1",
            )
            .bind(org_id)
            .bind(parsed_id)
            .bind(&normalized)
            .fetch_optional(&self.pools.read)
            .await?;

            let Some(team_row) = team_row else {
                return Err(AppError::NotFound(format!("Team '{needle}' not found")));
            };

            let team_id: i64 = team_row.try_get("id")?;
            let mut members_map = self.fetch_members_for_teams(&[team_id]).await?;
            let mut team =
                row_to_team_summary(&team_row, members_map.remove(&team_id).unwrap_or_default())?;
            team.rank = team_row.try_get("team_rank")?;

            let mut repo_rows = sqlx::query(
                "SELECT r.id,r.public_id, r.name, r.team_id, t.name AS team_name, r.url,
                        r.language, r.secondary_language, r.repo_type, r.default_branch,
                        r.cloud_region, r.pue, r.score, r.grade, r.gate,
                        r.total_energy_kwh, r.avoidable_waste_kwh, r.waste_cost_usd,
                        r.co2_kg_yr, r.sci_g_per_1k_req, r.sqale_edr_pct, r.open_issues,
                        r.critical_count, r.high_count, r.medium_count, r.low_count,
                        '{}'::jsonb AS trends_json, r.real_world_impact_json, r.quality_gate_policy_json,
                        r.scan_comparison_json, '[]'::jsonb AS top_offending_files_json,
                        '[]'::jsonb AS top_offending_rules_json, '[]'::jsonb AS latest_findings_json
                 FROM repositories r
                 JOIN teams t ON t.id = r.team_id
                 WHERE r.org_id = $1 AND r.team_id = $2
                 ORDER BY r.score DESC, r.id ASC
                 LIMIT 1001",
            )
            .bind(org_id)
            .bind(team_id)
            .fetch_all(&self.pools.read)
            .await?;

            let repositories_next_cursor = if repo_rows.len() > 1000 {
                repo_rows.pop();
                KeysetCursor {
                    score: repo_rows[999].try_get("score")?,
                    id: repo_rows[999].try_get("id")?,
                }
                .encode()
            } else {
                None
            };
            let repositories = repo_rows
                .iter()
                .map(row_to_repository_record)
                .collect::<AppResult<Vec<_>>>()?;

            Ok(TeamDetailResponse {
                team,
                repositories,
                repositories_next_cursor,
            })
        })
    }

    fn create_team(
        &self,
        caller: &CallerContext,
        payload: TeamMutationPayload,
    ) -> BoxFuture<'_, AppResult<TeamSummary>> {
        let caller = caller.clone();
        Box::pin(async move {
            let mut tx = self.pools.primary.begin().await?;
            let org_id = Self::ensure_org_id_tx(&mut tx, &caller.org_slug).await?;
            let name = payload.name.trim().to_string();
            let slug = sanitize_slug(&name);
            let lead = payload.lead.trim().to_string();
            let bu = payload
                .business_unit
                .as_deref()
                .unwrap_or("Core Engineering")
                .trim()
                .to_string();

            let exists: Option<i64> = sqlx::query_scalar(
                "SELECT id FROM teams WHERE org_id = $1 AND name_lower = lower($2) LIMIT 1",
            )
            .bind(org_id)
            .bind(&name)
            .fetch_optional(&mut *tx)
            .await?;
            if exists.is_some() {
                return Err(AppError::Conflict(format!("Team '{name}' already exists")));
            }

            let team_id: i64 = sqlx::query_scalar(
                "INSERT INTO teams (org_id, slug, name, lead_name, business_unit, confluence_url, languages_json)
                 VALUES ($1, $2, $3, $4, $5, $6, $7)
                 RETURNING id",
            )
            .bind(org_id)
            .bind(&slug)
            .bind(&name)
            .bind(&lead)
            .bind(&bu)
            .bind(payload.confluence_url.trim())
            .bind(serde_json::to_value(&payload.languages).unwrap_or(Value::Array(vec![])))
            .fetch_one(&mut *tx)
            .await?;

            sync_team_members_tx(&mut tx, org_id, team_id, &payload.members).await?;
            attach_team_repos_tx(&mut tx, org_id, team_id, &payload.repos).await?;
            Self::refresh_team_rollups_tx(&mut tx, team_id).await?;
            Self::refresh_org_overview_tx(&mut tx, org_id).await?;
            Self::record_audit_tx(
                &mut tx,
                org_id,
                &caller,
                "team.created",
                "team",
                &team_id.to_string(),
                serde_json::json!({ "name": name }),
            )
            .await?;

            let summary = Self::fetch_team_by_id_tx(&mut tx, team_id).await?;
            tx.commit().await?;
            Ok(summary)
        })
    }

    fn update_team(
        &self,
        caller: &CallerContext,
        team_id_or_slug: &str,
        payload: TeamMutationPayload,
    ) -> BoxFuture<'_, AppResult<TeamSummary>> {
        let caller = caller.clone();
        let needle = team_id_or_slug.to_string();
        Box::pin(async move {
            let mut tx = self.pools.primary.begin().await?;
            let org_id = Self::ensure_org_id_tx(&mut tx, &caller.org_slug).await?;
            let parsed_id = needle.trim().parse::<i64>().ok();
            let normalized = needle.trim().to_ascii_lowercase();

            let team_id: Option<i64> = sqlx::query_scalar(
                "SELECT id FROM teams
                 WHERE org_id = $1
                   AND (($2::bigint IS NOT NULL AND id = $2)
                        OR lower(slug) = $3
                        OR lower(name) = $3)
                 LIMIT 1",
            )
            .bind(org_id)
            .bind(parsed_id)
            .bind(&normalized)
            .fetch_optional(&mut *tx)
            .await?;

            let Some(team_id) = team_id else {
                return Err(AppError::NotFound(format!("Team '{needle}' not found")));
            };

            let name = payload.name.trim().to_string();
            let slug = sanitize_slug(&name);
            let lead = payload.lead.trim().to_string();
            let bu = payload
                .business_unit
                .as_deref()
                .unwrap_or("Core Engineering")
                .trim()
                .to_string();

            sqlx::query(
                "UPDATE teams SET
                    slug = $2,
                    name = $3,
                    lead_name = $4,
                    business_unit = $5,
                    confluence_url = $6,
                    languages_json = $7,
                    updated_at = NOW()
                 WHERE id = $1",
            )
            .bind(team_id)
            .bind(&slug)
            .bind(&name)
            .bind(&lead)
            .bind(&bu)
            .bind(payload.confluence_url.trim())
            .bind(serde_json::to_value(&payload.languages).unwrap_or(Value::Array(vec![])))
            .execute(&mut *tx)
            .await?;

            sync_team_members_tx(&mut tx, org_id, team_id, &payload.members).await?;
            attach_team_repos_tx(&mut tx, org_id, team_id, &payload.repos).await?;
            Self::refresh_team_rollups_tx(&mut tx, team_id).await?;
            Self::refresh_org_overview_tx(&mut tx, org_id).await?;
            Self::record_audit_tx(
                &mut tx,
                org_id,
                &caller,
                "team.updated",
                "team",
                &team_id.to_string(),
                serde_json::json!({ "name": name }),
            )
            .await?;

            let summary = Self::fetch_team_by_id_tx(&mut tx, team_id).await?;
            tx.commit().await?;
            Ok(summary)
        })
    }

    fn list_repositories(
        &self,
        org_slug: &str,
        query: RepoListQuery,
    ) -> BoxFuture<'_, AppResult<RepositoriesResponse>> {
        let slug = org_slug.to_string();
        Box::pin(async move {
            let Some(org_id) = self.resolve_org_id_optional(&slug).await? else {
                return Ok(RepositoriesResponse {
                    totals: DirectoryTotals::default(),
                    items: vec![],
                    total: 0,
                    next_cursor: None,
                });
            };
            let search_pat = query
                .search
                .as_deref()
                .map(str::trim)
                .filter(|s| !s.is_empty())
                .map(|s| format!("%{}%", s.to_ascii_lowercase()));

            let lang_filter = query
                .language
                .as_deref()
                .map(str::trim)
                .filter(|s| !s.is_empty() && !s.eq_ignore_ascii_case("ALL"))
                .map(|s| s.to_ascii_lowercase());

            let gate_filter = query
                .gate
                .as_deref()
                .map(str::trim)
                .filter(|s| !s.is_empty() && !s.eq_ignore_ascii_case("ALL"))
                .map(|s| s.to_ascii_uppercase());

            let sort = query.sort_by.as_deref().unwrap_or("score");
            if query.cursor.is_some() && sort != "score" {
                return Err(crate::error::AppError::Validation(
                    "Use offset for alternate ordering".into(),
                ));
            }
            let cursor = query
                .cursor
                .as_deref()
                .map(KeysetCursor::parse)
                .transpose()?;
            let cursor_score = cursor.as_ref().map(|c| c.score);
            let cursor_id = cursor.as_ref().map(|c| c.id);

            let summary = sqlx::query(
                "SELECT COUNT(*) AS total,
                        COUNT(*) FILTER (WHERE r.gate = 'PASSED') AS passed,
                        COALESCE(AVG(r.score) FILTER (WHERE r.grade <> 'N/A'),0) AS avg_score,
                        COALESCE(SUM(r.open_issues),0)::bigint AS issues,
                        COALESCE(SUM(r.avoidable_waste_kwh),0)::bigint AS waste,
                        SUM((r.real_world_impact_json->>'co2SavedKgYr')::float8) AS saved
                 FROM repositories r
                 JOIN teams t ON t.id = r.team_id
                 WHERE r.org_id = $1
                   AND ($2::text IS NULL OR lower(r.name) LIKE $2 OR lower(t.name) LIKE $2 OR lower(r.language) LIKE $2)
                   AND ($3::text IS NULL OR lower(r.language) = $3)
                   AND ($4::text IS NULL OR r.gate = $4)
                   AND ($5::bigint IS NULL OR r.team_id = $5)",
            )
            .bind(org_id)
            .bind(search_pat.as_deref())
            .bind(lang_filter.as_deref())
            .bind(gate_filter.as_deref())
            .bind(query.team_id)
            .fetch_one(&self.pools.read)
            .await?;

            let total = summary.try_get("total")?;
            let totals = DirectoryTotals {
                passed: summary.try_get("passed")?,
                avg_score: round1(summary.try_get("avg_score")?),
                members: 0,
                repositories: total,
                issues: summary.try_get("issues")?,
                waste_kwh: summary.try_get("waste")?,
                co2_saved_kg_yr: summary.try_get("saved")?,
            };
            let rows = sqlx::query(
                "SELECT r.id AS row_id, r.public_id, r.name, r.team_id, t.name AS team_name, r.url,
                        r.language, r.secondary_language, r.repo_type, r.default_branch,
                        r.cloud_region, r.pue, r.score, r.grade, r.gate,
                        r.total_energy_kwh, r.avoidable_waste_kwh, r.waste_cost_usd,
                        r.co2_kg_yr, r.sci_g_per_1k_req, r.sqale_edr_pct, r.open_issues,
                        r.critical_count, r.high_count, r.medium_count, r.low_count,
                        '{}'::jsonb AS trends_json, r.real_world_impact_json, r.quality_gate_policy_json,
                        r.scan_comparison_json, '[]'::jsonb AS top_offending_files_json,
                        '[]'::jsonb AS top_offending_rules_json, '[]'::jsonb AS latest_findings_json
                 FROM repositories r
                 JOIN teams t ON t.id = r.team_id
                 WHERE r.org_id = $1
                   AND ($2::text IS NULL OR lower(r.name) LIKE $2 OR lower(t.name) LIKE $2 OR lower(r.language) LIKE $2)
                   AND ($3::text IS NULL OR lower(r.language) = $3)
                   AND ($4::text IS NULL OR r.gate = $4)
                   AND ($5::bigint IS NULL OR r.team_id = $5)
                   AND ($6::float8 IS NULL OR (r.score < $6 OR (r.score = $6 AND r.id > $7)))
                 ORDER BY CASE WHEN $10='name' THEN lower(r.name) END,
                          CASE WHEN $10='waste' THEN r.avoidable_waste_kwh END,
                          CASE WHEN $10='issues' THEN r.open_issues END DESC,
                          CASE WHEN $10='carbonasc' THEN r.co2_kg_yr END ASC,
                          CASE WHEN $10='carbondesc' THEN r.co2_kg_yr END DESC,
                          CASE WHEN $10='scoreasc' THEN r.score END ASC,
                          CASE WHEN $10='wastedesc' THEN r.avoidable_waste_kwh END DESC,
                          CASE WHEN $10='issuesasc' THEN r.open_issues END ASC,
                          CASE WHEN $10='score' THEN r.score END DESC,
                          r.id ASC
                 LIMIT $8 OFFSET $9",
            )
            .bind(org_id)
            .bind(search_pat.as_deref())
            .bind(lang_filter.as_deref())
            .bind(gate_filter.as_deref())
            .bind(query.team_id)
            .bind(cursor_score)
            .bind(cursor_id)
            .bind(query.limit + 1)
            .bind(if cursor.is_some() { 0 } else { query.offset })
            .bind(sort)
            .fetch_all(&self.pools.read)
            .await?;

            let has_more = (rows.len() as i64) > query.limit;
            let trimmed: Vec<_> = rows.into_iter().take(query.limit as usize).collect();

            let mut items = Vec::with_capacity(trimmed.len());
            let mut last_row_id = 0_i64;
            for r in &trimmed {
                last_row_id = r.try_get("row_id")?;
                items.push(row_to_repository_record(r)?);
            }

            let next_cursor = if has_more && sort == "score" {
                items.last().and_then(|repo| {
                    KeysetCursor {
                        score: repo.score,
                        id: last_row_id,
                    }
                    .encode()
                })
            } else {
                None
            };

            Ok(RepositoriesResponse {
                totals,
                items,
                total,
                next_cursor,
            })
        })
    }

    fn lookup_repository(
        &self,
        org_slug: &str,
        repo_name: &str,
    ) -> BoxFuture<'_, AppResult<RepositoryRecord>> {
        let slug = org_slug.to_string();
        let needle = repo_name.trim().to_string();
        Box::pin(async move {
            let org_id = self.resolve_org_id(&slug).await?;
            let row = sqlx::query(
                "SELECT r.public_id, r.name, r.team_id, t.name AS team_name, r.url,
                        r.language, r.secondary_language, r.repo_type, r.default_branch,
                        r.cloud_region, r.pue, r.score, r.grade, r.gate,
                        r.total_energy_kwh, r.avoidable_waste_kwh, r.waste_cost_usd,
                        r.co2_kg_yr, r.sci_g_per_1k_req, r.sqale_edr_pct, r.open_issues,
                        r.critical_count, r.high_count, r.medium_count, r.low_count,
                        r.trends_json, r.real_world_impact_json, r.quality_gate_policy_json,
                        r.scan_comparison_json, r.top_offending_files_json,
                        r.top_offending_rules_json, r.latest_findings_json
                 FROM repositories r
                 JOIN teams t ON t.id = r.team_id
                 WHERE r.org_id = $1 AND (lower(r.name) = lower($2) OR lower(r.public_id) = lower($2))
                 LIMIT 1",
            )
            .bind(org_id)
            .bind(&needle)
            .fetch_optional(&self.pools.read)
            .await?;

            let Some(row) = row else {
                return Err(AppError::NotFound(format!(
                    "Repository '{needle}' not found"
                )));
            };
            row_to_repository_record(&row)
        })
    }

    fn list_leaderboard(
        &self,
        org_slug: &str,
        query: TeamListQuery,
    ) -> BoxFuture<'_, AppResult<TeamsResponse>> {
        self.list_teams(org_slug, query)
    }

    fn ingest_scan(
        &self,
        caller: &CallerContext,
        idempotency_key: Option<String>,
        payload: IngestScanRequest,
    ) -> BoxFuture<'_, AppResult<ScanRecordSummary>> {
        let caller = caller.clone();
        Box::pin(async move {
            let mut tx = self.pools.primary.begin().await?;
            let org_id = Self::ensure_org_id_tx(&mut tx, &caller.org_slug).await?;
            let summary = Self::ingest_single_scan_tx(
                &mut tx,
                org_id,
                &caller,
                idempotency_key.as_deref(),
                payload,
            )
            .await?;
            tx.commit().await?;
            Ok(summary)
        })
    }

    fn ingest_scan_batch(
        &self,
        caller: &CallerContext,
        scans: Vec<IngestScanRequest>,
    ) -> BoxFuture<'_, AppResult<BatchScanResponse>> {
        let caller = caller.clone();
        Box::pin(async move {
            let mut tx = self.pools.primary.begin().await?;
            let org_id = Self::ensure_org_id_tx(&mut tx, &caller.org_slug).await?;
            // Acquire shared repo locks in a stable order and restore the caller's receipt order.
            let mut ordered: Vec<_> = scans.into_iter().enumerate().collect();
            ordered.sort_by_cached_key(|(_, scan)| scan.repository.trim().to_ascii_lowercase());
            let mut results = Vec::with_capacity(ordered.len());
            for (position, scan) in ordered {
                let summary =
                    Self::ingest_single_scan_tx(&mut tx, org_id, &caller, None, scan).await?;
                results.push((position, summary));
            }
            tx.commit().await?;
            results.sort_unstable_by_key(|r| r.0);
            let results: Vec<_> = results.into_iter().map(|r| r.1).collect();
            Ok(BatchScanResponse {
                accepted: results.len(),
                results,
            })
        })
    }

    fn list_scans(
        &self,
        org_slug: &str,
        query: ScanListQuery,
    ) -> BoxFuture<'_, AppResult<ScansListResponse>> {
        let slug = org_slug.to_string();
        Box::pin(async move {
            let Some(org_id) = self.resolve_org_id_optional(&slug).await? else {
                return Ok(ScansListResponse {
                    items: vec![],
                    next_cursor: None,
                });
            };
            let repo_filter = query
                .repo
                .as_deref()
                .map(str::trim)
                .filter(|s| !s.is_empty())
                .map(str::to_string);
            let branch_filter = query
                .branch
                .as_deref()
                .map(str::trim)
                .filter(|s| !s.is_empty())
                .map(str::to_string);

            let cursor = query
                .cursor
                .as_deref()
                .map(KeysetCursor::parse)
                .transpose()?;
            // UTC microseconds are exact in binary64 through year 2255.
            let cursor_time = cursor
                .as_ref()
                .map(|c| {
                    if !(1.0..=9_007_199_254_740_991.0).contains(&c.score) || c.score.fract() != 0.0
                    {
                        return Err(AppError::Validation("Invalid scan cursor".into()));
                    }
                    OffsetDateTime::from_unix_timestamp_nanos(c.score as i128 * 1000)
                        .map_err(|_| AppError::Validation("Invalid scan cursor".into()))
                })
                .transpose()?;
            let rows = sqlx::query(
                "SELECT s.id, s.scan_uuid, o.slug AS org_slug, t.name AS team_name,
                        r.name AS repo_name, s.git_branch, s.git_commit, s.gcp_region,
                        s.eco_score, s.eco_grade, s.gate, s.total_issues,
                        s.avoidable_waste_kwh, s.co2_kg_yr, s.sci_g_per_1k_req, s.recorded_at,s.observed_at,s.provenance,s.methodology_version
                 FROM scans s
                 JOIN organizations o ON o.id = s.org_id
                 JOIN teams t ON t.id = s.team_id
                 JOIN repositories r ON r.id = s.repo_id
                 WHERE s.org_id = $1
                   AND ($2::text IS NULL OR lower(r.name) = lower($2))
                   AND ($3::bigint IS NULL OR s.team_id = $3)
                   AND ($4::text IS NULL OR s.git_branch = $4)
                   AND ($5::timestamptz IS NULL OR (s.recorded_at,s.id)<($5,$7::bigint))
                 ORDER BY s.recorded_at DESC, s.id DESC
                 LIMIT $6",
            )
            .bind(org_id)
            .bind(repo_filter.as_deref())
            .bind(query.team_id)
            .bind(branch_filter.as_deref())
            .bind(cursor_time)
            .bind(query.limit + 1).bind(cursor.map(|c|c.id))
            .fetch_all(&self.pools.read)
            .await?;

            let has_more = (rows.len() as i64) > query.limit;
            let trimmed: Vec<_> = rows.into_iter().take(query.limit as usize).collect();

            let mut items = Vec::with_capacity(trimmed.len());
            for r in &trimmed {
                items.push(row_to_scan_summary(r)?);
            }
            let next_cursor = if let Some(last) = trimmed.last().filter(|_| has_more) {
                KeysetCursor {
                    score: (last
                        .try_get::<OffsetDateTime, _>("recorded_at")?
                        .unix_timestamp_nanos()
                        / 1000) as f64,
                    id: last.try_get("id")?,
                }
                .encode()
            } else {
                None
            };
            Ok(ScansListResponse { items, next_cursor })
        })
    }

    fn get_scan_by_uuid(
        &self,
        org_slug: &str,
        scan_uuid: Uuid,
    ) -> BoxFuture<'_, AppResult<ScanRecordSummary>> {
        let slug = org_slug.to_string();
        Box::pin(async move {
            let org_id = self.resolve_org_id(&slug).await?;
            let row = sqlx::query(
                "SELECT s.scan_uuid, o.slug AS org_slug, t.name AS team_name,
                        r.name AS repo_name, s.git_branch, s.git_commit, s.gcp_region,
                        s.eco_score, s.eco_grade, s.gate, s.total_issues,
                        s.avoidable_waste_kwh, s.co2_kg_yr, s.sci_g_per_1k_req, s.recorded_at,s.observed_at,s.provenance,s.methodology_version
                 FROM scans s
                 JOIN organizations o ON o.id = s.org_id
                 JOIN teams t ON t.id = s.team_id
                 JOIN repositories r ON r.id = s.repo_id
                 WHERE s.org_id = $1 AND s.scan_uuid = $2
                 LIMIT 1",
            )
            .bind(org_id)
            .bind(scan_uuid)
            .fetch_optional(&self.pools.read)
            .await?;

            let Some(row) = row else {
                return Err(AppError::NotFound(format!("Scan '{scan_uuid}' not found")));
            };
            row_to_scan_summary(&row)
        })
    }

    fn find_user_by_email(
        &self,
        email_lower: &str,
    ) -> BoxFuture<'_, AppResult<Option<StoredUser>>> {
        let needle = email_lower.trim().to_ascii_lowercase();
        Box::pin(async move {
            let row = sqlx::query(
                "SELECT u.id, u.org_id, o.slug AS org_slug, u.email, u.full_name,
                        u.initials, u.role, u.rbac_role, u.password_hash
                 FROM users u
                 JOIN organizations o ON o.id = u.org_id
                 WHERE u.email_lower = $1 AND u.is_active = TRUE
                 LIMIT 1",
            )
            .bind(needle)
            .fetch_optional(&self.pools.primary)
            .await?;

            match row {
                Some(r) => {
                    let rbac_raw: String = r.try_get("rbac_role")?;
                    Ok(Some(StoredUser {
                        id: r.try_get("id")?,
                        org_id: r.try_get("org_id")?,
                        org_slug: r.try_get("org_slug")?,
                        email: r.try_get("email")?,
                        full_name: r.try_get("full_name")?,
                        initials: r.try_get("initials")?,
                        display_role: r.try_get("role")?,
                        rbac_role: RbacRole::from_label(&rbac_raw),
                        password_hash: r.try_get("password_hash")?,
                    }))
                }
                None => Ok(None),
            }
        })
    }

    fn create_user<'a>(&'a self, input: NewUserInput<'a>) -> BoxFuture<'a, AppResult<StoredUser>> {
        let org_slug = input.org_slug.to_string();
        let full_name = input.full_name.to_string();
        let initials = input.initials.to_string();
        let email = input.email.to_string();
        let invitation_hash = input.invitation_hash.map(str::to_owned);
        let password_hash = input.password_hash.to_string();

        Box::pin(async move {
            let mut tx = self.pools.primary.begin().await?;
            let org_id = Self::ensure_org_id_tx(&mut tx, &org_slug).await?;

            let existing: Option<Uuid> =
                sqlx::query_scalar("SELECT id FROM users WHERE email_lower = lower($1) LIMIT 1")
                    .bind(&email)
                    .fetch_optional(&mut *tx)
                    .await?;

            if existing.is_some() {
                return Err(AppError::Conflict(format!("Email {email} already exists")));
            }

            // Serialize local bootstrap. Managed registration consumes an invitation atomically.
            sqlx::query("SELECT id FROM organizations WHERE id=$1 FOR UPDATE")
                .bind(org_id)
                .execute(&mut *tx)
                .await?;
            let effective_role = if let Some(digest) = invitation_hash {
                let role: Option<String> = sqlx::query_scalar("DELETE FROM registration_invites WHERE org_slug=$1 AND email_lower=lower($2) AND token_hash=$3 AND expires_at>NOW() RETURNING role")
                    .bind(&org_slug).bind(&email).bind(digest).fetch_optional(&mut *tx).await?;
                RbacRole::from_label(
                    &role.ok_or_else(|| {
                        AppError::Forbidden("Invalid or expired invitation".into())
                    })?,
                )
            } else {
                let first: bool =
                    sqlx::query_scalar("SELECT NOT EXISTS (SELECT 1 FROM users WHERE org_id=$1)")
                        .bind(org_id)
                        .fetch_one(&mut *tx)
                        .await?;
                if first {
                    RbacRole::OrgAdmin
                } else {
                    RbacRole::Developer
                }
            };
            let display_role = effective_role.as_str().to_owned();

            let user_id: Uuid = sqlx::query_scalar(
                "INSERT INTO users (org_id, email, full_name, initials, role, rbac_role, password_hash)
                 VALUES ($1, $2, $3, $4, $5, $6, $7)
                 RETURNING id",
            )
            .bind(org_id)
            .bind(&email)
            .bind(&full_name)
            .bind(&initials)
            .bind(&display_role)
            .bind(effective_role.as_str())
            .bind(&password_hash)
            .fetch_one(&mut *tx)
            .await?;

            tx.commit().await?;

            Ok(StoredUser {
                id: user_id,
                org_id,
                org_slug,
                email,
                full_name,
                initials,
                display_role,
                rbac_role: effective_role,
                password_hash,
            })
        })
    }

    fn create_user_session(&self, input: NewSessionInput) -> BoxFuture<'_, AppResult<()>> {
        Box::pin(async move {
            let mut tx = self.pools.primary.begin().await?;
            sqlx::query(
                "INSERT INTO user_sessions (
                    id, user_id, org_id, family_id, refresh_token_hash, user_agent, ip_address, expires_at
                 ) VALUES ($1, $2, $3, $4, $5, $6, $7, $8)",
            )
            .bind(input.session_id)
            .bind(input.user_id)
            .bind(input.org_id)
            .bind(input.family_id)
            .bind(input.refresh_token_hash)
            .bind(input.user_agent)
            .bind(input.ip_address)
            .bind(input.expires_at)
            .execute(&mut *tx)
            .await?;

            sqlx::query("UPDATE users SET last_login_at = NOW(), updated_at = NOW() WHERE id = $1")
                .bind(input.user_id)
                .execute(&mut *tx)
                .await?;

            tx.commit().await?;
            Ok(())
        })
    }

    fn find_active_session_by_id(
        &self,
        session_id: Uuid,
    ) -> BoxFuture<'_, AppResult<Option<StoredSessionUser>>> {
        Box::pin(async move {
            let row = sqlx::query(
                "SELECT s.id AS session_id, s.family_id, s.expires_at,
                        u.id, u.org_id, o.slug AS org_slug, u.email, u.full_name,
                        u.initials, u.role, u.rbac_role, u.password_hash
                 FROM user_sessions s
                 JOIN users u ON u.id = s.user_id
                 JOIN organizations o ON o.id = u.org_id
                 WHERE s.id = $1
                   AND s.revoked_at IS NULL
                   AND s.expires_at > NOW()
                   AND u.is_active = TRUE
                 LIMIT 1",
            )
            .bind(session_id)
            .fetch_optional(&self.pools.primary)
            .await?;

            if let Some(ref r) = row {
                let sid: Uuid = r.try_get("session_id")?;
                let _ = sqlx::query(
                    "UPDATE user_sessions SET last_seen_at = NOW()
                     WHERE id = $1 AND last_seen_at < NOW() - INTERVAL '60 seconds'",
                )
                .bind(sid)
                .execute(&self.pools.primary)
                .await;
                return Ok(Some(row_to_session_user(r)?));
            }
            Ok(None)
        })
    }

    fn rotate_refresh_session(
        &self,
        old_hash: &str,
        new_hash: &str,
        new_expires_at: OffsetDateTime,
    ) -> BoxFuture<'_, AppResult<Option<StoredSessionUser>>> {
        let old_h = old_hash.to_string();
        let new_h = new_hash.to_string();
        Box::pin(async move {
            let mut tx = self.pools.primary.begin().await?;
            let rotated = sqlx::query(
                "UPDATE user_sessions s
                 SET refresh_token_hash = $2,
                     expires_at = $3,
                     last_seen_at = NOW()
                 FROM users u
                 JOIN organizations o ON o.id = u.org_id
                 WHERE s.user_id = u.id
                   AND s.refresh_token_hash = $1
                   AND s.revoked_at IS NULL
                   AND s.expires_at > NOW()
                   AND u.is_active = TRUE
                 RETURNING s.id AS session_id, s.family_id, s.expires_at,
                           u.id, u.org_id, o.slug AS org_slug, u.email, u.full_name,
                           u.initials, u.role, u.rbac_role, u.password_hash",
            )
            .bind(&old_h)
            .bind(&new_h)
            .bind(new_expires_at)
            .fetch_optional(&mut *tx)
            .await?;

            let Some(row) = rotated else {
                tx.rollback().await?;
                return Ok(None);
            };
            let parsed = row_to_session_user(&row)?;
            tx.commit().await?;
            Ok(Some(parsed))
        })
    }

    fn revoke_session(&self, user_id: Uuid, session_id: Uuid) -> BoxFuture<'_, AppResult<bool>> {
        Box::pin(async move {
            let res = sqlx::query(
                "UPDATE user_sessions SET revoked_at = NOW()
                 WHERE id = $1 AND user_id = $2 AND revoked_at IS NULL",
            )
            .bind(session_id)
            .bind(user_id)
            .execute(&self.pools.primary)
            .await?;
            Ok(res.rows_affected() > 0)
        })
    }

    fn revoke_session_by_refresh_hash(
        &self,
        refresh_hash: &str,
    ) -> BoxFuture<'_, AppResult<Option<Uuid>>> {
        let hash = refresh_hash.to_string();
        Box::pin(async move {
            let sid: Option<Uuid> = sqlx::query_scalar(
                "UPDATE user_sessions SET revoked_at = NOW()
                 WHERE refresh_token_hash = $1 AND revoked_at IS NULL
                 RETURNING id",
            )
            .bind(hash)
            .fetch_optional(&self.pools.primary)
            .await?;
            Ok(sid)
        })
    }

    fn list_user_sessions(
        &self,
        user_id: Uuid,
        current_session_id: Option<Uuid>,
    ) -> BoxFuture<'_, AppResult<Vec<SessionRecord>>> {
        Box::pin(async move {
            let rows = sqlx::query(
                "SELECT id, user_agent, ip_address, expires_at, last_seen_at, created_at
                 FROM user_sessions
                 WHERE user_id = $1 AND revoked_at IS NULL AND expires_at > NOW()
                 ORDER BY last_seen_at DESC, created_at DESC
                 LIMIT 50",
            )
            .bind(user_id)
            .fetch_all(&self.pools.read)
            .await?;

            let mut out = Vec::with_capacity(rows.len());
            for r in rows {
                let sid: Uuid = r.try_get("id")?;
                let expires_at: OffsetDateTime = r.try_get("expires_at")?;
                let last_seen_at: OffsetDateTime = r.try_get("last_seen_at")?;
                let created_at: OffsetDateTime = r.try_get("created_at")?;
                out.push(SessionRecord {
                    session_id: sid,
                    user_agent: r.try_get("user_agent")?,
                    ip_address: r.try_get("ip_address")?,
                    expires_at: format_timestamp(expires_at)?,
                    last_seen_at: format_timestamp(last_seen_at)?,
                    created_at: format_timestamp(created_at)?,
                    current: current_session_id == Some(sid),
                });
            }
            Ok(out)
        })
    }

    fn authenticate_api_key_sha256(
        &self,
        key_sha256: &str,
    ) -> BoxFuture<'_, AppResult<Option<StoredApiKeyCaller>>> {
        let digest = key_sha256.to_string();
        Box::pin(async move {
            let row = sqlx::query(
                "WITH active AS (SELECT k.id,k.name,o.slug AS org_slug FROM api_keys k,organizations o
                 WHERE k.org_id = o.id
                   AND k.key_sha256 = $1
                   AND k.is_active = TRUE
                   AND (k.expires_at IS NULL OR k.expires_at > NOW())
                   AND 'scans:write'=ANY(k.scopes)),
                 touched AS (UPDATE api_keys SET last_used_at=now() WHERE id IN (SELECT id FROM active)
                   AND (last_used_at IS NULL OR last_used_at < now()-interval '1 minute'))
                 SELECT * FROM active",
            )
            .bind(digest)
            .fetch_optional(&self.pools.primary)
            .await?;

            match row {
                Some(r) => Ok(Some(StoredApiKeyCaller {
                    key_id: r.try_get("id")?,
                    org_slug: r.try_get("org_slug")?,
                    key_name: r.try_get("name")?,
                })),
                None => Ok(None),
            }
        })
    }

    fn create_api_key(
        &self,
        caller: &CallerContext,
        name: &str,
        key_prefix: &str,
        key_sha256: &str,
        scopes: Vec<String>,
        expires_at: Option<OffsetDateTime>,
    ) -> BoxFuture<'_, AppResult<ApiKeyCreatedResponse>> {
        let org_slug = caller.org_slug.clone();
        let created_by = caller.user_id;
        let name = name.to_string();
        let prefix = key_prefix.to_string();
        let digest = key_sha256.to_string();
        let caller = caller.clone();

        Box::pin(async move {
            let mut tx = self.pools.primary.begin().await?;
            let org_id = Self::ensure_org_id_tx(&mut tx, &org_slug).await?;
            let key_id: Uuid = sqlx::query_scalar(
                "INSERT INTO api_keys (org_id, created_by_user_id, name, key_prefix, key_sha256, expires_at, scopes)
                 VALUES ($1, $2, $3, $4, $5, $6,$7)
                 RETURNING id",
            )
            .bind(org_id)
            .bind(created_by)
            .bind(&name)
            .bind(&prefix)
            .bind(&digest)
            .bind(expires_at).bind(scopes)
            .fetch_one(&mut *tx)
            .await?;

            Self::record_audit_tx(
                &mut tx,
                org_id,
                &caller,
                "api_key.created",
                "api_key",
                &key_id.to_string(),
                serde_json::json!({ "name": name, "prefix": prefix }),
            )
            .await?;
            tx.commit().await?;

            Ok(ApiKeyCreatedResponse {
                id: key_id,
                name,
                key_prefix: prefix,
                api_key: String::new(),
                expires_at: expires_at.map(format_timestamp).transpose()?,
            })
        })
    }

    fn list_api_keys(&self, org_slug: &str) -> BoxFuture<'_, AppResult<ApiKeysResponse>> {
        let slug = org_slug.to_string();
        Box::pin(async move {
            let Some(org_id) = self.resolve_org_id_optional(&slug).await? else {
                return Ok(ApiKeysResponse { items: vec![] });
            };
            let rows = sqlx::query(
                "SELECT id, name, key_prefix, scopes, is_active, last_used_at, expires_at, created_at
                 FROM api_keys
                 WHERE org_id = $1
                 ORDER BY created_at DESC
                 LIMIT 100",
            )
            .bind(org_id)
            .fetch_all(&self.pools.read)
            .await?;

            let mut items = Vec::with_capacity(rows.len());
            for r in rows {
                let last_used: Option<OffsetDateTime> = r.try_get("last_used_at")?;
                let expires_at: Option<OffsetDateTime> = r.try_get("expires_at")?;
                let created_at: OffsetDateTime = r.try_get("created_at")?;
                items.push(ApiKeySummary {
                    id: r.try_get("id")?,
                    name: r.try_get("name")?,
                    key_prefix: r.try_get("key_prefix")?,
                    scopes: r.try_get("scopes")?,
                    is_active: r.try_get("is_active")?,
                    last_used_at: last_used.map(format_timestamp).transpose()?,
                    expires_at: expires_at.map(format_timestamp).transpose()?,
                    created_at: format_timestamp(created_at)?,
                });
            }
            Ok(ApiKeysResponse { items })
        })
    }

    fn list_audit_events(
        &self,
        org_slug: &str,
        limit: i64,
        offset: i64,
    ) -> BoxFuture<'_, AppResult<AuditEventsResponse>> {
        let slug = org_slug.to_string();
        Box::pin(async move {
            let Some(org_id) = self.resolve_org_id_optional(&slug).await? else {
                return Ok(AuditEventsResponse {
                    items: vec![],
                    next_cursor: None,
                });
            };
            let rows = sqlx::query(
                "SELECT id, actor_email, action, resource_type, resource_id, request_id, created_at
                 FROM audit_events
                 WHERE org_id = $1
                 ORDER BY created_at DESC, id DESC
                 LIMIT $2 OFFSET $3",
            )
            .bind(org_id)
            .bind(limit + 1)
            .bind(offset)
            .fetch_all(&self.pools.read)
            .await?;

            let has_more = (rows.len() as i64) > limit;
            let trimmed: Vec<_> = rows.into_iter().take(limit as usize).collect();

            let mut items = Vec::with_capacity(trimmed.len());
            let mut last_id = 0_i64;
            for r in &trimmed {
                last_id = r.try_get("id")?;
                let ts: OffsetDateTime = r.try_get("created_at")?;
                items.push(AuditEventRecord {
                    id: last_id,
                    actor_email: r.try_get("actor_email")?,
                    action: r.try_get("action")?,
                    resource_type: r.try_get("resource_type")?,
                    resource_id: r.try_get("resource_id")?,
                    request_id: r.try_get("request_id")?,
                    created_at: format_timestamp(ts)?,
                });
            }

            let next_cursor = if has_more {
                KeysetCursor {
                    score: 0.0,
                    id: last_id,
                }
                .encode()
            } else {
                None
            };

            Ok(AuditEventsResponse { items, next_cursor })
        })
    }
}

async fn sync_team_members_tx(
    tx: &mut Transaction<'_, Postgres>,
    org_id: i64,
    team_id: i64,
    members: &[TeamMember],
) -> AppResult<()> {
    sqlx::query("DELETE FROM team_members WHERE team_id = $1")
        .bind(team_id)
        .execute(&mut **tx)
        .await?;

    if members.is_empty() {
        return Ok(());
    }

    let keys: Vec<String> = members.iter().map(|m| m.id.trim().to_string()).collect();
    let names: Vec<String> = members.iter().map(|m| m.name.trim().to_string()).collect();
    let emails: Vec<String> = members.iter().map(|m| m.email.trim().to_string()).collect();
    let roles: Vec<String> = members.iter().map(|m| m.role.trim().to_string()).collect();

    sqlx::query(
        "INSERT INTO team_members (org_id, team_id, member_key, name, email, role)
         SELECT $1, $2, u.k, u.n, u.e, u.r
         FROM UNNEST($3::text[], $4::text[], $5::text[], $6::text[]) AS u(k, n, e, r)",
    )
    .bind(org_id)
    .bind(team_id)
    .bind(&keys)
    .bind(&names)
    .bind(&emails)
    .bind(&roles)
    .execute(&mut **tx)
    .await?;

    Ok(())
}

async fn attach_team_repos_tx(
    tx: &mut Transaction<'_, Postgres>,
    org_id: i64,
    team_id: i64,
    repos: &[crate::domain::models::RepoReference],
) -> AppResult<()> {
    for r in repos {
        let name = r.name.trim();
        if name.is_empty() {
            continue;
        }
        let url = if r.url.trim().is_empty() {
            format!("https://github.com/{name}")
        } else {
            r.url.trim().to_string()
        };
        let lang = if r.language.trim().is_empty() {
            "Go".to_string()
        } else {
            r.language.trim().to_string()
        };

        let policy = evaluate_quality_gate(0.0, 0.0, 0, 0.0);
        let impact = RealWorldImpact::default();
        let trends = MultiMetricTrends::default();
        let comparison = ScanComparison {
            has_previous_scan: false,
            has_cache_data: false,
            cache_hit_pct: 0.0,
            total_issues: 0,
            issues_delta: 0,
            resolved_issues: 0,
            newly_added: 0,
            files_changed: 0,
            files_reanalyzed: 0,
            energy_impact_kwh: 0.0,
            co2_impact_kg: 0.0,
            prev_score: 0.0,
            curr_score: 0.0,
            sqale_edr_pct: 0.0,
            sqale_grade: EcoGrade::Unscanned,
        };

        sqlx::query(
            "INSERT INTO repositories (
                org_id, team_id, public_id, name, url, language, secondary_language,
                repo_type, default_branch, cloud_provider, cloud_region, pue,
                score, grade, gate, total_energy_kwh, avoidable_waste_kwh, waste_cost_usd,
                co2_kg_yr, sci_g_per_1k_req, sqale_edr_pct, open_issues,
                critical_count, high_count, medium_count, low_count,
                trends_json, real_world_impact_json, quality_gate_policy_json, scan_comparison_json
             ) VALUES (
                $1, $2, $3, $4, $5, $6, '',
                'Single Repo', 'main', 'unspecified', 'unspecified', 1.0,
                0, 'N/A', 'PENDING', 0, 0, 0,
                0,0,0,0,
                0, 0, 0, 0,
                $7, $8, $9, $10
             )
             ON CONFLICT (org_id, name_lower) DO UPDATE SET
                team_id = EXCLUDED.team_id,
                url = EXCLUDED.url,
                language = EXCLUDED.language,
                updated_at = NOW()",
        )
        .bind(org_id)
        .bind(team_id)
        .bind(name)
        .bind(name)
        .bind(url)
        .bind(lang)
        .bind(serde_json::to_value(&trends).unwrap_or(Value::Null))
        .bind(serde_json::to_value(&impact).unwrap_or(Value::Null))
        .bind(serde_json::to_value(&policy).unwrap_or(Value::Null))
        .bind(serde_json::to_value(&comparison).unwrap_or(Value::Null))
        .execute(&mut **tx)
        .await?;
    }
    Ok(())
}

fn row_to_team_summary(
    row: &sqlx::postgres::PgRow,
    members: Vec<TeamMember>,
) -> AppResult<TeamSummary> {
    let grade_str: String = row.try_get("grade")?;
    let gate_str: String = row.try_get("gate")?;
    let languages: Vec<String> =
        serde_json::from_value(row.try_get("languages_json")?).unwrap_or_default();
    let trends: MultiMetricTrends =
        serde_json::from_value(row.try_get("trends_json")?).unwrap_or_default();
    let real_world_impact: RealWorldImpact =
        serde_json::from_value(row.try_get("real_world_impact_json")?).unwrap_or_default();

    Ok(TeamSummary {
        rank: None,
        id: row.try_get("id")?,
        slug: row.try_get("slug")?,
        name: row.try_get("name")?,
        lead: row.try_get("lead_name")?,
        confluence_url: row.try_get("confluence_url")?,
        languages,
        members,
        members_count: i64::from(row.try_get::<i32, _>("members_count")?),
        repos_count: i64::from(row.try_get::<i32, _>("repos_count")?),
        score: round1(row.try_get("score")?),
        grade: parse_eco_grade(&grade_str),
        gate: parse_gate(&gate_str),
        avoidable_waste_kwh: row.try_get("avoidable_waste_kwh")?,
        waste_cost_usd: row.try_get("waste_cost_usd")?,
        co2_saved_kg_yr: i64::from(row.try_get::<i32, _>("co2_saved_kg_yr")?),
        co2_emissions_kg_yr: round1(row.try_get("co2_emissions_kg_yr")?),
        sci_g_per_1k_req: round2(row.try_get("sci_g_per_1k_req")?),
        sqale_edr_pct: round1(row.try_get("sqale_edr_pct")?),
        severity: SeverityBreakdown {
            critical: i64::from(row.try_get::<i32, _>("critical_count")?),
            high: i64::from(row.try_get::<i32, _>("high_count")?),
            medium: i64::from(row.try_get::<i32, _>("medium_count")?),
            low: i64::from(row.try_get::<i32, _>("low_count")?),
            total: i64::from(row.try_get::<i32, _>("total_issues")?),
        },
        trends,
        real_world_impact,
    })
}

fn row_to_repository_record(row: &sqlx::postgres::PgRow) -> AppResult<RepositoryRecord> {
    let grade_str: String = row.try_get("grade")?;
    let gate_str: String = row.try_get("gate")?;
    let repo_type_str: String = row.try_get("repo_type")?;
    let repo_type = if repo_type_str.eq_ignore_ascii_case("Monorepo") {
        RepoType::Monorepo
    } else {
        RepoType::SingleRepo
    };
    let score = round1(row.try_get("score")?);
    let sci = round2(row.try_get("sci_g_per_1k_req")?);
    let edr = round1(row.try_get("sqale_edr_pct")?);
    let critical = i64::from(row.try_get::<i32, _>("critical_count")?);

    let trends: MultiMetricTrends =
        serde_json::from_value(row.try_get("trends_json")?).unwrap_or_default();
    let real_world_impact: RealWorldImpact =
        serde_json::from_value(row.try_get("real_world_impact_json")?).unwrap_or_default();
    let quality_gate_policy: QualityGatePolicy =
        serde_json::from_value(row.try_get("quality_gate_policy_json")?)
            .unwrap_or_else(|_| evaluate_quality_gate(score, sci, critical, edr));
    let scan_comparison: ScanComparison =
        serde_json::from_value(row.try_get("scan_comparison_json")?).unwrap_or(ScanComparison {
            has_previous_scan: false,
            has_cache_data: false,
            cache_hit_pct: 0.0,
            total_issues: 0,
            issues_delta: 0,
            resolved_issues: 0,
            newly_added: 0,
            files_changed: 0,
            files_reanalyzed: 0,
            energy_impact_kwh: 0.0,
            co2_impact_kg: 0.0,
            prev_score: score,
            curr_score: score,
            sqale_edr_pct: edr,
            sqale_grade: EcoGrade::Unscanned,
        });

    let top_offending_files: Vec<OffendingFile> =
        serde_json::from_value(row.try_get("top_offending_files_json")?).unwrap_or_default();
    let top_offending_rules: Vec<OffendingRule> =
        serde_json::from_value(row.try_get("top_offending_rules_json")?).unwrap_or_default();
    let findings: Vec<SustainabilityFinding> =
        serde_json::from_value(row.try_get("latest_findings_json")?).unwrap_or_default();

    Ok(RepositoryRecord {
        id: row.try_get("public_id")?,
        name: row.try_get("name")?,
        team_id: row.try_get("team_id")?,
        team_name: row.try_get("team_name")?,
        url: row.try_get("url")?,
        language: row.try_get("language")?,
        secondary_language: row.try_get("secondary_language")?,
        repo_type,
        default_branch: row.try_get("default_branch")?,
        cloud_region: row.try_get("cloud_region")?,
        pue: round2(row.try_get("pue")?),
        score,
        grade: parse_eco_grade(&grade_str),
        gate: parse_gate(&gate_str),
        total_energy_kwh: i64::from(row.try_get::<i32, _>("total_energy_kwh")?),
        avoidable_waste_kwh: i64::from(row.try_get::<i32, _>("avoidable_waste_kwh")?),
        waste_cost_usd: i64::from(row.try_get::<i32, _>("waste_cost_usd")?),
        co2_kg_yr: round1(row.try_get("co2_kg_yr")?),
        sci_g_per_1k_req: sci,
        sqale_edr_pct: edr,
        open_issues: i64::from(row.try_get::<i32, _>("open_issues")?),
        severity: SeverityBreakdown {
            critical,
            high: i64::from(row.try_get::<i32, _>("high_count")?),
            medium: i64::from(row.try_get::<i32, _>("medium_count")?),
            low: i64::from(row.try_get::<i32, _>("low_count")?),
            total: i64::from(row.try_get::<i32, _>("open_issues")?),
        },
        trends,
        real_world_impact,
        quality_gate_policy,
        scan_comparison,
        top_offending_files,
        top_offending_rules,
        findings,
    })
}

fn row_to_scan_summary(row: &sqlx::postgres::PgRow) -> AppResult<ScanRecordSummary> {
    let ts: OffsetDateTime = row.try_get("recorded_at")?;
    let grade_str: String = row.try_get("eco_grade")?;
    let gate_str: String = row.try_get("gate")?;
    let provenance: Value = row
        .try_get::<Option<Value>, _>("provenance")?
        .unwrap_or(Value::Null);
    let field = |name: &str| provenance[name].as_str().map(str::to_owned);
    Ok(ScanRecordSummary {
        scan_scope: field("scanScope"),
        rule_pack_version: field("rulePackVersion"),
        expected_pack_version: field("expectedPackVersion"),
        ruleset_version: field("rulesetVersion"),
        methodology_version: row.try_get("methodology_version")?,
        promoted: provenance["promotedOnReceipt"].as_bool(),
        observed_at: Some(format_timestamp(
            row.try_get::<Option<OffsetDateTime>, _>("observed_at")?
                .unwrap_or(ts),
        )?),
        scan_uuid: row.try_get("scan_uuid")?,
        organization: row.try_get("org_slug")?,
        team: row.try_get("team_name")?,
        repository: row.try_get("repo_name")?,
        git_branch: row.try_get("git_branch")?,
        git_commit: row.try_get("git_commit")?,
        gcp_region: row.try_get("gcp_region")?,
        eco_score: round1(row.try_get("eco_score")?),
        grade: parse_eco_grade(&grade_str),
        gate: parse_gate(&gate_str),
        total_issues: i64::from(row.try_get::<i32, _>("total_issues")?),
        avoidable_waste_kwh: i64::from(row.try_get::<i32, _>("avoidable_waste_kwh")?),
        co2_kg_yr: round1(row.try_get("co2_kg_yr")?),
        sci_g_per_1k_req: round2(row.try_get("sci_g_per_1k_req")?),
        recorded_at: format_timestamp(ts)?,
    })
}

fn row_to_session_user(r: &sqlx::postgres::PgRow) -> AppResult<StoredSessionUser> {
    let rbac_raw: String = r.try_get("rbac_role")?;
    Ok(StoredSessionUser {
        session_id: r.try_get("session_id")?,
        family_id: r.try_get("family_id")?,
        expires_at: r.try_get("expires_at")?,
        user: StoredUser {
            id: r.try_get("id")?,
            org_id: r.try_get("org_id")?,
            org_slug: r.try_get("org_slug")?,
            email: r.try_get("email")?,
            full_name: r.try_get("full_name")?,
            initials: r.try_get("initials")?,
            display_role: r.try_get("role")?,
            rbac_role: RbacRole::from_label(&rbac_raw),
            password_hash: r.try_get("password_hash")?,
        },
    })
}

fn format_timestamp(value: OffsetDateTime) -> AppResult<String> {
    value
        .format(&time::format_description::well_known::Rfc3339)
        .map_err(|e| AppError::Internal(e.to_string()))
}

fn empty_overview(slug: &str) -> OverviewSummary {
    OverviewSummary {
        organization_name: slug.to_string(),
        eco_score: 0.0,
        grade: EcoGrade::Unscanned,
        avoidable_waste_kwh: 0,
        waste_cost_usd: 0,
        co2_emissions_kg_yr: 0,
        sci_g_per_1k_req: 0.0,
        teams_count: 0,
        repos_count: 0,
        passed_gates_count: 0,
        quality_gate_pass_rate: 0.0,
        real_world_impact: RealWorldImpact::default(),
        severity: SeverityBreakdown::default(),
        trends: MultiMetricTrends::default(),
    }
}

fn parse_eco_grade(raw: &str) -> EcoGrade {
    match raw.trim().to_ascii_uppercase().as_str() {
        "A+" => EcoGrade::APlus,
        "F" => EcoGrade::F,
        "N/A" => EcoGrade::Unscanned,
        "A" => EcoGrade::A,
        "B" => EcoGrade::B,
        "C" => EcoGrade::C,
        _ => EcoGrade::D,
    }
}

fn parse_gate(raw: &str) -> QualityGateStatus {
    if raw == "PENDING" {
        QualityGateStatus::Pending
    } else if raw.trim().eq_ignore_ascii_case("PASSED") {
        QualityGateStatus::Passed
    } else {
        QualityGateStatus::Failed
    }
}

fn summarize_findings(
    findings: &[IngestFindingInput],
    avoidable_waste_kwh: i64,
    co2_ratio: f64,
) -> (
    Vec<OffendingFile>,
    Vec<OffendingRule>,
    Vec<SustainabilityFinding>,
) {
    let mut file_map: BTreeMap<String, (i64, f64, SeverityLevel)> = BTreeMap::new();
    let mut rule_map: BTreeMap<String, (String, i64, f64, SeverityLevel)> = BTreeMap::new();
    let mut dto_findings = Vec::with_capacity(findings.len().min(200));

    let total_f = findings.len().max(1) as f64;
    for (idx, f) in findings.iter().enumerate() {
        let kwh = f
            .energy_impact_kwh
            .unwrap_or((avoidable_waste_kwh as f64) / total_f);
        let fe = file_map
            .entry(f.file_path.clone())
            .or_insert((0, 0.0, f.severity));
        fe.0 += 1;
        fe.1 += kwh;
        if f.severity > fe.2 {
            fe.2 = f.severity;
        }

        let re = rule_map
            .entry(f.rule_id.clone())
            .or_insert_with(|| (f.rule_name.clone(), 0, 0.0, f.severity));
        re.1 += 1;
        re.2 += kwh;
        if f.severity > re.3 {
            re.3 = f.severity;
        }

        if idx < 200 {
            dto_findings.push(SustainabilityFinding {
                id: finding_identity(f),
                severity: f.severity,
                rule_id: f.rule_id.clone(),
                rule_name: f.rule_name.clone(),
                location: format!("{}:{}:{}", f.file_path, f.line, f.column),
                suggested_fix: f.suggested_fix.clone(),
            });
        }
    }

    let mut top_files: Vec<OffendingFile> = file_map
        .into_iter()
        .map(|(file_path, (issues, kwh, top_severity))| OffendingFile {
            file_path,
            issues,
            energy_waste_kwh: round1(kwh),
            co2_impact_kg: round1(kwh * co2_ratio),
            top_severity,
        })
        .collect();
    top_files.sort_by(|a, b| {
        b.energy_waste_kwh
            .partial_cmp(&a.energy_waste_kwh)
            .unwrap_or(std::cmp::Ordering::Equal)
    });
    top_files.truncate(20);

    let mut top_rules: Vec<OffendingRule> = rule_map
        .into_iter()
        .map(
            |(rule_id, (rule_name, count, kwh, severity))| OffendingRule {
                rule_id,
                rule_name,
                count,
                energy_impact_kwh: round1(kwh),
                severity,
            },
        )
        .collect();
    top_rules.sort_by(|a, b| {
        b.count
            .cmp(&a.count)
            .then_with(|| b.energy_impact_kwh.total_cmp(&a.energy_impact_kwh))
    });
    top_rules.truncate(20);

    (top_files, top_rules, dto_findings)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn findings_summarizer_aggregates_deterministically() {
        let findings = vec![
            IngestFindingInput {
                rule_id: "R1".into(),
                rule_name: "Hotspot".into(),
                severity: SeverityLevel::High,
                file_path: "src/hot.rs".into(),
                line: 10,
                column: 1,
                suggested_fix: "Optimize".into(),
                remediation_minutes: 10,
                energy_impact_kwh: Some(25.0),
                fingerprint: None,
            },
            IngestFindingInput {
                rule_id: "R2".into(),
                rule_name: "Minor".into(),
                severity: SeverityLevel::Low,
                file_path: "src/cold.rs".into(),
                line: 5,
                column: 1,
                suggested_fix: "Clean".into(),
                remediation_minutes: 5,
                energy_impact_kwh: Some(3.0),
                fingerprint: None,
            },
        ];

        let (files, rules, dtos) = summarize_findings(&findings, 28, 0.2);
        assert_eq!(files.len(), 2);
        assert_eq!(files[0].file_path, "src/hot.rs");
        assert_eq!(files[0].co2_impact_kg, 5.0);
        assert_eq!(rules[0].rule_id, "R1");
        assert_eq!(dtos.len(), 2);
        assert_eq!(dtos[0].location, "src/hot.rs:10:1");
    }
}

fn finding_identity(f: &IngestFindingInput) -> String {
    f.fingerprint.clone().unwrap_or_else(|| {
        format!(
            "{:x}",
            Sha256::digest(format!(
                "{}\\0{}\\0{}:{}",
                f.rule_id, f.file_path, f.line, f.column
            ))
        )
    })
}
fn diff_counts(previous: Vec<String>, current: &[String]) -> (i64, i64) {
    let mut counts = HashMap::new();
    for fp in previous {
        *counts.entry(fp).or_insert(0_i64) += 1;
    }
    let mut added = 0;
    for fp in current {
        if let Some(n) = counts.get_mut(fp).filter(|n| **n > 0) {
            *n -= 1;
        } else {
            added += 1;
        }
    }
    (added, counts.values().sum())
}
#[test]
fn changes_track_replacements_and_duplicate_locations() {
    assert_eq!(
        diff_counts(
            vec!["a".into(), "a".into(), "b".into()],
            &["a".into(), "b".into(), "c".into()]
        ),
        (1, 1)
    );
}
