use super::*;
use crate::domain::models::CarbonModel;
use time::OffsetDateTime;

#[derive(Deserialize, ToSchema)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct Review {
    #[schema(minimum = 1)]
    revision: i64,
    #[schema(pattern = "^(open|in_progress|accepted|false_positive)$")]
    status: Option<String>,
    #[schema(max_length = 160)]
    assignee: Option<String>,
    #[schema(max_length = 2000)]
    comment: Option<String>,
    #[schema(format=DateTime)]
    expires_at: Option<String>,
}
pub(super) async fn update(
    State(s): State<AppState>,
    AuthUser(c): AuthUser,
    AppPath(id): AppPath<i64>,
    AppJson(p): AppJson<Review>,
) -> Output {
    if !c.authenticated || !c.role.can_ingest_scans() {
        return Err(denied());
    }
    let org = tenant(&s, &c).await?;
    if p.status.is_none() && p.assignee.is_none() && p.comment.is_none() {
        return Err(invalid());
    }
    if let Some(v) = &p.assignee {
        validate_clean_text("assignee", v, 0, 160)?
    }
    if let Some(v) = &p.comment {
        validate_clean_text("comment", v, 1, 2000)?
    }
    let expiry = match p.status.as_deref() {
        Some("accepted" | "false_positive") => {
            if !admin(&c) && !matches!(c.role, RbacRole::TeamLead | RbacRole::SustainabilityManager)
            {
                return Err(denied());
            }
            let until = OffsetDateTime::parse(
                p.expires_at.as_deref().ok_or_else(invalid)?,
                &time::format_description::well_known::Rfc3339,
            )
            .map_err(|_| invalid())?;
            let now = OffsetDateTime::now_utc();
            if until <= now || until > now + time::Duration::days(365) || p.comment.is_none() {
                return Err(invalid());
            }
            Some(until)
        }
        None | Some("open" | "in_progress") if p.expires_at.is_none() => None,
        _ => return Err(invalid()),
    };
    let mut tx = s.pools.primary.begin().await?;
    let revision:Option<i64>=sqlx::query_scalar("UPDATE finding_state SET disposition=coalesce($3,disposition),
   assignee=CASE WHEN $4::text IS NULL THEN assignee ELSE nullif($4,'') END,expires_at=CASE WHEN $3 IS NULL THEN expires_at ELSE $5 END,
   revision=revision+1 WHERE org_id=$1 AND id=$2 AND revision=$6 AND resolved_at IS NULL RETURNING revision")
 .bind(org).bind(id).bind(&p.status).bind(p.assignee).bind(expiry).bind(p.revision).fetch_optional(&mut *tx).await?;
    let rev = revision
        .ok_or_else(|| AppError::Conflict("No matching open finding at this revision".into()))?;
    sqlx::query("INSERT INTO finding_events(finding_id,actor,event,comment) VALUES($1,$2,$3,$4)")
        .bind(id)
        .bind(c.user_id)
        .bind(p.status.as_deref().unwrap_or("updated"))
        .bind(p.comment)
        .execute(&mut *tx)
        .await?;
    Repo::record_audit_tx(
        &mut tx,
        org,
        &c,
        "finding.reviewed",
        "finding",
        &id.to_string(),
        json!({"revision":rev,"status":p.status}),
    )
    .await?;
    tx.commit().await?;
    Ok(Json(json!({"id":id,"revision":rev})))
}

#[derive(Deserialize, Serialize, ToSchema)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct Sample {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[schema(format=DateTime)]
    window_start: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    energy_source: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    energy_error_kwh: Option<f64>,
    source_id: Uuid,
    repository: String,
    #[schema(format=DateTime)]
    measured_at: String,
    boundary: String,
    intensity_source: String,
    #[schema(minimum = 0, maximum = 1000000000)]
    energy_kwh: f64,
    #[schema(minimum = 0, maximum = 10000)]
    grid_g_per_kwh: f64,
    #[schema(minimum = 0, maximum = 1000000000)]
    embodied_g: f64,
    #[schema(minimum = 1, maximum = 1e18)]
    requests: f64,
}
impl Sample {
    fn result(&self) -> AppResult<Value> {
        for (field, v, max) in [
            ("repository", &self.repository, 200),
            ("boundary", &self.boundary, 240),
            ("intensitySource", &self.intensity_source, 160),
        ] {
            validate_clean_text(field, v, 1, max)?;
        }
        let end = observation_time(&self.measured_at)?;
        if let Some(start) = &self.window_start {
            if observation_time(start)? >= end {
                return Err(invalid());
            }
        }
        if let Some(source) = &self.energy_source {
            validate_clean_text("energySource", source, 1, 160)?;
        }
        if self
            .energy_error_kwh
            .is_some_and(|e| !(0.0..=1e9).contains(&e))
        {
            return Err(invalid());
        }
        if !(1.0..=1e18).contains(&self.requests)
            || !(0.0..=1e9).contains(&self.energy_kwh)
            || !(0.0..=1e4).contains(&self.grid_g_per_kwh)
            || !(0.0..=1e9).contains(&self.embodied_g)
        {
            return Err(invalid());
        }
        let operational = self.energy_kwh * self.grid_g_per_kwh;
        Ok(
            json!({"operationalG":operational,"embodiedG":self.embodied_g,"sciGPer1kReq":(operational+self.embodied_g)*1000.0/self.requests,"functionalUnit":"1000 requests"}),
        )
    }
}
pub(super) async fn estimate(AuthUser(_): AuthUser, AppJson(p): AppJson<Sample>) -> Output {
    Ok(Json(p.result()?))
}
#[derive(Deserialize, ToSchema)]
pub struct Scenario {
    baseline: Sample,
    candidate: Sample,
}
pub(super) async fn compare(AuthUser(_): AuthUser, AppJson(p): AppJson<Scenario>) -> Output {
    if p.baseline.boundary != p.candidate.boundary {
        return Err(AppError::Validation("Boundary must match".into()));
    }
    let base = p.baseline.result()?;
    let candidate = p.candidate.result()?;
    Ok(Json(
        json!({"baseline":base,"candidate":candidate,"deltaGPer1kReq":candidate["sciGPer1kReq"].as_f64().ok_or_else(invalid)?-base["sciGPer1kReq"].as_f64().ok_or_else(invalid)?}),
    ))
}
pub(super) async fn measure(
    State(s): State<AppState>,
    AuthUser(c): AuthUser,
    AppJson(p): AppJson<Sample>,
) -> Output {
    if !c.authenticated || !c.role.can_ingest_scans() {
        return Err(denied());
    }
    let org = tenant(&s, &c).await?;
    let mut sample = json!(p);
    sample["breakdown"] = p.result()?;
    sample["measurementType"] = json!("measured");
    let repo: i64 =
        sqlx::query_scalar("SELECT id FROM repositories WHERE org_id=$1 AND name_lower=lower($2)")
            .bind(org)
            .bind(&p.repository)
            .fetch_optional(&s.pools.primary)
            .await?
            .ok_or_else(missing)?;
    let id:i64=sqlx::query_scalar("INSERT INTO measurements(org_id,repo_id,source_id,measured_at,sample) VALUES($1,$2,$3,$4,$5) ON CONFLICT(org_id,source_id) DO UPDATE SET sample=excluded.sample WHERE measurements.sample=excluded.sample RETURNING id")
 .bind(org).bind(repo).bind(p.source_id).bind(observation_time(&p.measured_at)?).bind(&sample).fetch_optional(&s.pools.primary).await?.ok_or_else(||AppError::Conflict("sourceId reused for different measurement".into()))?;
    sample["id"] = json!(id);
    Ok(Json(sample))
}
pub(super) async fn breakdown(
    State(s): State<AppState>,
    AuthUser(c): AuthUser,
    AppPath(id): AppPath<Uuid>,
) -> Output {
    let org = tenant(&s, &c).await?;
    let row=sqlx::query("SELECT carbon_model,methodology_version,provenance,sci_g_per_1k_req,gate,ecoscan_version FROM scans WHERE org_id=$1 AND scan_uuid=$2")
 .bind(org).bind(id).fetch_optional(&s.pools.read).await?.ok_or_else(missing)?;
    let model = row.try_get::<Option<sqlx::types::Json<CarbonModel>>, _>("carbon_model")?;
    let reported = if row.get::<String, _>("gate") == "PENDING" {
        None
    } else {
        Some(row.get::<f64, _>("sci_g_per_1k_req"))
    };
    Ok(Json(
        json!({"model":model,"scannerVersion":row.get::<String,_>("ecoscan_version"),"provenance":row.get::<Option<Value>,_>("provenance"),"methodologyVersion":row.get::<Option<String>,_>("methodology_version"),
   "operationalG":model.as_ref().map(|m|m.operational_kwh*m.grid_g_per_kwh),"embodiedG":model.as_ref().map(|m|m.embodied_kg*1000.0),
   "sciGPer1kReq":model.as_ref().map(|m|m.sci()).or(reported)}),
    ))
}

#[derive(Deserialize, Serialize, ToSchema)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct Policy {
    repository: Option<String>,
    #[schema(minimum = 0, maximum = 100)]
    min_score: f64,
    #[schema(minimum = 0, maximum = 1e15)]
    max_sci: f64,
    #[schema(minimum = 0, maximum = 100)]
    max_edr: f64,
}
#[derive(Deserialize, Serialize, ToSchema)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct Target {
    #[schema(minimum = 0, maximum = 1e15)]
    annual_kg: f64,
    #[schema(minimum = 0, maximum = 1e15)]
    annual_kwh: f64,
}
#[derive(Deserialize, Serialize, ToSchema)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct Pack {
    #[serde(default)]
    enforce: bool,
    version: String,
    #[schema(min_items = 1, max_items = 5000)]
    rule_ids: Vec<String>,
}
async fn write(s: &AppState, c: &CallerContext, kind: &str, scope: &str, value: Value) -> Output {
    if !admin(c) && !(c.authenticated && c.role == RbacRole::SustainabilityManager) {
        return Err(denied());
    }
    let org = tenant(s, c).await?;
    let mut tx = s.pools.primary.begin().await?;
    sqlx::query("INSERT INTO sustainability_settings(org_id,kind,scope,config) VALUES($1,$2,$3,$4) ON CONFLICT(org_id,kind,scope) DO UPDATE SET config=excluded.config,updated_at=now()")
 .bind(org).bind(kind).bind(scope).bind(&value).execute(&mut *tx).await?;
    Repo::record_audit_tx(&mut tx, org, c, "settings.updated", kind, scope, json!({})).await?;
    tx.commit().await?;
    Ok(Json(value))
}
pub(super) async fn policy(
    State(s): State<AppState>,
    AuthUser(c): AuthUser,
    AppJson(p): AppJson<Policy>,
) -> Output {
    if !(0.0..=100.0).contains(&p.min_score)
        || !(0.0..=1e15).contains(&p.max_sci)
        || !(0.0..=100.0).contains(&p.max_edr)
    {
        return Err(invalid());
    }
    let scope = p
        .repository
        .as_deref()
        .unwrap_or("*")
        .trim()
        .to_ascii_lowercase();
    validate_clean_text("repository", &scope, 1, 200)?;
    write(&s, &c, "policy", &scope, json!(p)).await
}
pub(super) async fn target(
    State(s): State<AppState>,
    AuthUser(c): AuthUser,
    AppJson(p): AppJson<Target>,
) -> Output {
    if !(0.0..=1e15).contains(&p.annual_kg) || !(0.0..=1e15).contains(&p.annual_kwh) {
        return Err(invalid());
    }
    write(&s, &c, "target", "*", json!(p)).await
}
pub(super) async fn rules(
    State(s): State<AppState>,
    AuthUser(c): AuthUser,
    AppJson(mut p): AppJson<Pack>,
) -> Output {
    validate_clean_text("version", &p.version, 1, 128)?;
    if !(1..=5000).contains(&p.rule_ids.len()) {
        return Err(invalid());
    }
    let mut ids = std::collections::HashSet::new();
    for id in &mut p.rule_ids {
        *id = id.trim().to_ascii_uppercase();
    }
    p.rule_ids.sort();
    for id in &p.rule_ids {
        validate_clean_text("ruleId", id, 1, 64)?;
        if !ids.insert(id) {
            return Err(invalid());
        }
    }
    write(&s, &c, "rules", "*", json!(p)).await
}
pub(super) async fn settings(
    State(s): State<AppState>,
    AuthUser(c): AuthUser,
    path: MatchedPath,
    AppQuery(q): AppQuery<Page>,
) -> Output {
    q.bounds()?;
    let org = tenant(&s, &c).await?;
    let kind = if path.as_str().ends_with("policies") {
        "policy"
    } else if path.as_str().ends_with("rules") {
        "rules"
    } else {
        "target"
    };
    let config:Option<Value>=sqlx::query_scalar("SELECT config FROM sustainability_settings WHERE org_id=$1 AND kind=$2 AND scope IN ('*',$3) ORDER BY scope='*' LIMIT 1")
 .bind(org).bind(kind).bind(q.repo.as_deref().unwrap_or("*").trim().to_ascii_lowercase()).fetch_optional(&s.pools.primary).await?;
    Ok(Json(
        json!({"config":config.or_else(||(kind=="policy").then(||json!({"minScore":80,"maxSci":1.5,"maxEdr":5}))) }),
    ))
}
pub(super) async fn progress(State(s): State<AppState>, AuthUser(c): AuthUser) -> Output {
    let org = tenant(&s, &c).await?;
    let value=sqlx::query_scalar("WITH totals AS (SELECT sum(co2_kg_yr) kg,sum(total_energy_kwh) kwh,count(*) FILTER(WHERE carbon_model IS NULL) unmodeled FROM repositories WHERE org_id=$1 AND latest_scan_id IS NOT NULL),
 goal AS (SELECT config FROM sustainability_settings WHERE org_id=$1 AND kind='target' AND scope='*')
 SELECT jsonb_build_object('target',config,'annualKg',kg,'annualKwh',kwh,'unmodeled',unmodeled,
 'remainingKg',(config->>'annualKg')::float8-kg,'remainingKwh',(config->>'annualKwh')::float8-kwh) FROM totals LEFT JOIN goal ON true")
 .bind(org).fetch_one(&s.pools.read).await?;
    Ok(Json(value))
}
#[test]
fn sample_accounts_for_embodied_and_functional_unit() {
    let mut p = Sample {
        window_start: None,
        energy_source: None,
        energy_error_kwh: None,
        source_id: Uuid::nil(),
        repository: "web".into(),
        boundary: "service".into(),
        intensity_source: "meter".into(),
        measured_at: "2025-02-01T00:00:00Z".into(),
        energy_kwh: 2.,
        grid_g_per_kwh: 100.,
        embodied_g: 20.,
        requests: 2000.,
    };
    assert_eq!(p.result().unwrap()["sciGPer1kReq"], 110.);
    p.window_start = Some("2025-02-01T00:00:01Z".into());
    assert!(p.result().is_err());
    p.window_start = Some("2025-01-31T23:00:00Z".into());
    p.energy_error_kwh = Some(-0.01);
    assert!(p.result().is_err());
    p.energy_error_kwh = Some(0.1);
    assert!(p.result().is_ok());
    p.requests = 0.;
    assert!(p.result().is_err());
}
