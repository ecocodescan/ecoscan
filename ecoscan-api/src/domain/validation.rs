//! Strict domain & API boundary validation helpers.
//!
//! Rejects NUL bytes (`\0` which PostgreSQL UTF-8 rejects), invalid emails, control characters,
//! non-finite floats, and malformed URLs before hitting persistence layers — ensuring
//! Schemathesis fuzz inputs always yield clean `400`/`422` JSON responses rather than `500`.

use crate::domain::models::{
    AuthCredentials, BatchScanRequest, IngestScanRequest, RegisterPayload, TeamMutationPayload,
};
use crate::error::{AppError, AppResult};
use url::Url;

/// Checks a string for embedded NUL bytes (`\0`) or non-whitespace ASCII control chars.
pub fn validate_clean_text(
    field: &str,
    value: &str,
    min_len: usize,
    max_len: usize,
) -> AppResult<()> {
    if value.contains('\0') {
        return Err(AppError::Validation(format!(
            "Field `{field}` must not contain NUL bytes"
        )));
    }
    if value
        .chars()
        .any(|c| c.is_control() && !matches!(c, '\n' | '\r' | '\t'))
    {
        return Err(AppError::Validation(format!(
            "Field `{field}` contains disallowed control characters"
        )));
    }
    let trimmed_len = value.trim().chars().count();
    if trimmed_len < min_len || trimmed_len > max_len {
        return Err(AppError::Validation(format!(
            "Field `{field}` length must be between {min_len} and {max_len} characters"
        )));
    }
    Ok(())
}

/// Normalizes optional string filters (`""` -> `None`), still rejecting control bytes if present.
pub fn clean_optional_filter(
    field: &str,
    raw: Option<String>,
    max_len: usize,
) -> AppResult<Option<String>> {
    let Some(s) = raw else {
        return Ok(None);
    };
    validate_clean_text(field, &s, 0, max_len)?;
    let trimmed = s.trim();
    if trimmed.is_empty() {
        Ok(None)
    } else {
        Ok(Some(trimmed.to_string()))
    }
}

/// Validates optional HTTP/HTTPS URL fields.
pub fn validate_optional_http_url(field: &str, raw: &str) -> AppResult<()> {
    let trimmed = raw.trim();
    if trimmed.is_empty() {
        return Ok(());
    }
    validate_clean_text(field, trimmed, 8, 512)?;
    let parsed = Url::parse(trimmed).map_err(|_| {
        AppError::Validation(format!("Field `{field}` must be a valid http/https URL"))
    })?;
    if !matches!(parsed.scheme(), "http" | "https") {
        return Err(AppError::Validation(format!(
            "Field `{field}` URL scheme must be http or https"
        )));
    }
    Ok(())
}

/// Validates work email format cleanly without catastrophic regex backtracking.
pub fn validate_email(field: &str, raw: &str) -> AppResult<String> {
    validate_clean_text(field, raw, 3, 254)?;
    let trimmed = raw.trim();
    let Some((local, domain)) = trimmed.split_once('@') else {
        return Err(AppError::Validation(format!(
            "Field `{field}` must be a valid email address"
        )));
    };
    if local.is_empty()
        || domain.is_empty()
        || domain.contains('@')
        || !domain.contains('.')
        || domain.starts_with('.')
        || domain.ends_with('.')
        || trimmed.chars().any(char::is_whitespace)
    {
        return Err(AppError::Validation(format!(
            "Field `{field}` must be a valid email address"
        )));
    }
    Ok(trimmed.to_ascii_lowercase())
}

/// Validates optional finite non-negative floats.
pub fn validate_optional_non_negative_f64(
    field: &str,
    val: Option<f64>,
    max: f64,
) -> AppResult<()> {
    if let Some(v) = val {
        if !v.is_finite() || v < 0.0 || v > max {
            return Err(AppError::Validation(format!(
                "Field `{field}` must be a finite number in [0, {max}]"
            )));
        }
    }
    Ok(())
}

// Team members are persisted as JSON and returned by both teams and leaderboard.
// Reject input outside the shared TeamMember schema before it reaches either view.
fn validate_member(m: &crate::domain::models::TeamMember) -> AppResult<()> {
    for (field, text, max, allowed) in [
        ("id", &m.id, 128, "._:@/+ -"),
        ("name", &m.name, 160, " ._,:&/@#()+~'!-"),
        ("role", &m.role, 120, " ._,:&/@#()+~'!-"),
    ] {
        if text.len() > max
            || !text.starts_with(|c: char| c.is_ascii_alphanumeric())
            || !text
                .chars()
                .all(|c| c.is_ascii_alphanumeric() || allowed.contains(c))
        {
            return Err(AppError::Validation(format!("Invalid members[].{field}")));
        }
    }
    let email = validate_email("members[].email", &m.email)?;
    let (local, domain) = email.split_once('@').unwrap_or_default();
    let (_, suffix) = domain.rsplit_once('.').unwrap_or_default();
    if email != m.email
        || email.len() > 254
        || suffix.len() < 2
        || !suffix.bytes().all(|c| c.is_ascii_lowercase())
        || !local
            .chars()
            .all(|c| c.is_ascii_alphanumeric() || "._%+-".contains(c))
        || !domain
            .chars()
            .all(|c| c.is_ascii_alphanumeric() || ".-".contains(c))
    {
        return Err(AppError::Validation("Invalid members[].email".into()));
    }
    Ok(())
}

/// Validate a team before persisting it.
pub fn validate_team_payload(payload: &TeamMutationPayload) -> AppResult<()> {
    validate_clean_text("name", &payload.name, 1, 160)?;
    validate_clean_text("lead", &payload.lead, 1, 160)?;
    validate_optional_http_url("confluenceUrl", &payload.confluence_url)?;
    if let Some(ref bu) = payload.business_unit {
        if !bu.trim().is_empty() {
            validate_clean_text("businessUnit", bu, 1, 120)?;
        } else {
            validate_clean_text("businessUnit", bu, 0, 120)?;
        }
    }
    if payload.languages.len() > 32 {
        return Err(AppError::Validation(
            "languages cannot exceed 32 entries".to_string(),
        ));
    }
    for lang in &payload.languages {
        validate_clean_text("languages[]", lang, 1, 64)?;
    }
    if payload.members.len() > 500 {
        return Err(AppError::Validation(
            "members cannot exceed 500 entries".to_string(),
        ));
    }
    let mut keys = std::collections::HashSet::new();
    for m in &payload.members {
        validate_member(m)?;
        if !keys.insert(m.id.trim()) {
            return Err(AppError::Validation(
                "Team member IDs must be unique".into(),
            ));
        }
    }
    if payload.repos.len() > 500 {
        return Err(AppError::Validation(
            "repos cannot exceed 500 entries".to_string(),
        ));
    }
    for r in &payload.repos {
        validate_clean_text("repos[].name", &r.name, 1, 200)?;
        validate_optional_http_url("repos[].url", &r.url)?;
        validate_clean_text("repos[].language", &r.language, 1, 64)?;
    }
    Ok(())
}

/// Validates login credentials.
pub fn validate_auth_credentials(creds: &AuthCredentials) -> AppResult<String> {
    let email = validate_email("email", &creds.email)?;
    validate_clean_text("password", &creds.password, 8, 256)?;
    Ok(email)
}

/// Validates registration payload.
pub fn validate_register_payload(payload: &RegisterPayload) -> AppResult<String> {
    validate_clean_text("fullName", &payload.full_name, 1, 160)?;
    let email = validate_email("email", &payload.email)?;
    validate_clean_text("organization", &payload.organization, 1, 100)?;
    validate_clean_text("role", &payload.role, 1, 80)?;
    validate_clean_text("password", &payload.password, 8, 256)?;
    Ok(email)
}

pub fn observation_time(raw: &str) -> AppResult<time::OffsetDateTime> {
    let ts = time::OffsetDateTime::parse(raw, &time::format_description::well_known::Rfc3339)
        .map_err(|_| AppError::Validation("Expected RFC3339 timestamp with timezone".into()))?;
    if ts.year() < 1970 || ts > time::OffsetDateTime::now_utc() + time::Duration::minutes(5) {
        return Err(AppError::Validation(
            "Observation outside supported time range".into(),
        ));
    }
    Ok(ts)
}
/// Validates single scan ingestion payload.
pub fn validate_ingest_scan(scan: &IngestScanRequest) -> AppResult<()> {
    if let Some(scope) = scan.scan_scope.as_deref() {
        validate_clean_text("scanScope", scope, 1, 200)?;
        if !(matches!(scope, "repository" | "filtered" | "incomplete")
            || scope
                .strip_prefix("component:")
                .is_some_and(|p| !p.trim().is_empty()))
            || scan.ruleset_version.is_none()
        {
            return Err(AppError::Validation(
                "Invalid scan scope or missing rulesetVersion".into(),
            ));
        }
    }
    if scan.rule_ids.is_some() != scan.rule_pack_version.is_some()
        || (scan.rule_ids.is_some() && scan.scan_scope.is_none())
    {
        return Err(AppError::Validation(
            "A rule pack requires scope, version and IDs".into(),
        ));
    }
    if let Some(ids) = &scan.rule_ids {
        let mut unique = std::collections::HashSet::new();
        for id in ids {
            validate_clean_text("ruleId", id, 1, 64)?;
            unique.insert(id);
        }
        if !(1..=5000).contains(&ids.len())
            || ids.len() != unique.len()
            || scan.findings.iter().any(|f| !unique.contains(&f.rule_id))
        {
            return Err(AppError::Validation(
                "Invalid or inconsistent rule manifest".into(),
            ));
        }
    }
    if let Some(raw) = &scan.observed_at {
        observation_time(raw)?;
    }
    if scan
        .coverage_percentage
        .is_some_and(|v| !(0.0..=100.0).contains(&v))
    {
        return Err(AppError::Validation("Invalid coveragePercentage".into()));
    }
    for (name, value, max) in [
        ("defaultBranch", &scan.default_branch, 160),
        ("rulePackVersion", &scan.rule_pack_version, 128),
        ("rulesetVersion", &scan.ruleset_version, 128),
        ("cloudProvider", &scan.cloud_provider, 64),
        ("boundary", &scan.boundary, 240),
        ("intensitySource", &scan.intensity_source, 160),
    ] {
        if let Some(v) = value {
            validate_clean_text(name, v, 1, max)?;
        }
    }
    validate_clean_text("organization", &scan.organization, 1, 100)?;
    validate_clean_text("team", &scan.team, 1, 160)?;
    validate_clean_text("repository", &scan.repository, 1, 200)?;
    if let Some(ref u) = scan.repository_url {
        validate_optional_http_url("repositoryUrl", u)?;
    }
    validate_clean_text("language", &scan.language, 1, 64)?;
    if let Some(ref sec) = scan.secondary_language {
        if !sec.trim().is_empty() {
            validate_clean_text("secondaryLanguage", sec, 1, 64)?;
        } else {
            validate_clean_text("secondaryLanguage", sec, 0, 64)?;
        }
    }
    validate_clean_text("gitBranch", &scan.git_branch, 1, 128)?;
    if let Some(ref c) = scan.git_commit {
        if !c.trim().is_empty() {
            validate_clean_text("gitCommit", c, 1, 64)?;
        } else {
            validate_clean_text("gitCommit", c, 0, 64)?;
        }
    }
    validate_clean_text("gcpRegion", &scan.gcp_region, 1, 64)?;
    if let Some(ref mt) = scan.gcp_machine_type {
        if !mt.trim().is_empty() {
            validate_clean_text("gcpMachineType", mt, 1, 64)?;
        } else {
            validate_clean_text("gcpMachineType", mt, 0, 64)?;
        }
    }
    validate_clean_text("ecoscanVersion", &scan.ecoscan_version, 1, 32)?;

    if scan.duration_ms < 0 || scan.duration_ms > 86_400_000 {
        return Err(AppError::Validation(
            "durationMs out of range [0, 86400000]".into(),
        ));
    }
    if scan.files_scanned < 0 || scan.lines_scanned < 0 {
        return Err(AppError::Validation(
            "filesScanned and linesScanned must be >= 0".into(),
        ));
    }
    validate_optional_non_negative_f64("ecoScore", scan.eco_score, 100.0)?;
    validate_optional_non_negative_f64("co2KgYr", scan.co2_kg_yr, 1e9)?;
    validate_optional_non_negative_f64("sciGPer1kReq", scan.sci_g_per_1k_req, 1e15)?;
    validate_optional_non_negative_f64("cacheHitPct", scan.cache_hit_pct, 100.0)?;
    if scan
        .methodology_version
        .as_ref()
        .is_some_and(|v| v != "ecoscan-1")
    {
        return Err(AppError::Validation("Unknown methodology version".into()));
    }
    if let Some(model) = &scan.carbon_model {
        validate_clean_text("carbonModel.profile", &model.profile, 1, 128)?;
        let op = model.operational_kwh * model.grid_g_per_kwh / 1000.0;
        if scan.methodology_version.as_deref() != Some("ecoscan-1")
            || model.profile.trim().is_empty()
            || model.profile.len() > 128
            || !(1.0..=10.0).contains(&model.pue)
            || !(1.0..=1e18).contains(&model.annual_requests)
            || !(0.0..=1e9).contains(&model.energy_kwh)
            || !(0.0..=model.energy_kwh).contains(&model.avoidable_kwh)
            || !(0.0..=model.energy_kwh + 0.01).contains(&model.operational_kwh)
            || !(0.0..=1e4).contains(&model.grid_g_per_kwh)
            || !(0.0..=1e9).contains(&model.embodied_kg)
            || !(0.0..=1e9).contains(&model.emissions_kg())
            || (op - model.operational_kg).abs() > 0.00501
        {
            return Err(AppError::Validation(
                "Inconsistent annual carbon model or unsupported methodology".into(),
            ));
        }
    }
    if let Some(kwh) = scan.total_energy_kwh {
        if !(0..=1_000_000_000).contains(&kwh) {
            return Err(AppError::Validation("totalEnergyKwh must be >= 0".into()));
        }
    }
    if let Some(kwh) = scan.avoidable_waste_kwh {
        if !(0..=1_000_000_000).contains(&kwh) {
            return Err(AppError::Validation(
                "avoidableWasteKwh must be >= 0".into(),
            ));
        }
    }
    if scan.findings.len() > 10_000 {
        return Err(AppError::Validation(
            "findings cannot exceed 10000 items per request".into(),
        ));
    }
    for f in &scan.findings {
        validate_clean_text("findings[].ruleId", &f.rule_id, 1, 64)?;
        validate_clean_text("findings[].ruleName", &f.rule_name, 1, 240)?;
        validate_clean_text("findings[].filePath", &f.file_path, 1, 512)?;
        validate_clean_text("findings[].suggestedFix", &f.suggested_fix, 1, 512)?;
        if let Some(ref fp) = f.fingerprint {
            validate_clean_text("findings[].fingerprint", fp, 1, 128)?;
        }
        if f.line < 1 || f.column < 1 || f.remediation_minutes < 0 {
            return Err(AppError::Validation(
                "finding line/column must be >= 1 and remediationMinutes >= 0".into(),
            ));
        }
        validate_optional_non_negative_f64("findings[].energyImpactKwh", f.energy_impact_kwh, 1e7)?;
    }
    Ok(())
}

/// Validates batch scan ingestion payload.
pub fn validate_batch_scans(batch: &BatchScanRequest) -> AppResult<()> {
    if batch.scans.is_empty() || batch.scans.len() > 100 {
        return Err(AppError::Validation(
            "Batch `scans` array must contain between 1 and 100 items".to_string(),
        ));
    }
    let mut ids = std::collections::HashSet::new();
    for s in &batch.scans {
        validate_ingest_scan(s)?;
        if s.scan_id.is_some_and(|id| !ids.insert(id)) {
            return Err(AppError::Validation(
                "Each batch scanId must be unique".into(),
            ));
        }
    }
    Ok(())
}

/// Sanitizes slugs cleanly for team URL segments while preserving Pact compatibility.
pub fn sanitize_slug(raw: &str) -> String {
    raw.trim().replace(' ', "%20").replace(['/', '\\'], "-")
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::domain::models::{RepoReference, TeamMember};

    #[test]
    fn rejects_nul_bytes_and_invalid_urls() {
        assert!(validate_clean_text("name", "bad\0name", 1, 50).is_err());
        assert!(validate_optional_http_url("url", "javascript:alert(1)").is_err());
        assert!(validate_optional_http_url("url", "https://github.com/acme/repo").is_ok());
        assert!(validate_optional_http_url("url", "").is_ok());
    }

    #[test]
    fn validates_email_and_team_payload() {
        assert_eq!(
            validate_email("email", " User@Bank.CO.UK ").unwrap(),
            "user@bank.co.uk"
        );
        assert!(validate_email("email", "not-an-email").is_err());
        assert!(validate_email("email", "a@b").is_err());

        let valid = TeamMutationPayload {
            name: "Payments Core".into(),
            lead: "Alice".into(),
            confluence_url: "https://wiki.bank.internal/payments".into(),
            languages: vec!["Rust".into()],
            members: vec![TeamMember {
                id: "m1".into(),
                name: "Alice".into(),
                email: "alice@bank.com".into(),
                role: "Lead".into(),
            }],
            repos: vec![RepoReference {
                name: "bank/payments".into(),
                url: "https://github.com/bank/payments".into(),
                language: "Rust".into(),
            }],
            business_unit: Some("Retail Banking".into()),
        };
        assert!(validate_team_payload(&valid).is_ok());
        let mut duplicate = valid.clone();
        let mut second = duplicate.members[0].clone();
        second.id.push(' ');
        duplicate.members.push(second);
        assert!(validate_team_payload(&duplicate).is_err());
    }

    #[test]
    fn member_fields_round_trip_through_the_response_schema() {
        let member = crate::domain::models::TeamMember {
            id: "m-1".into(),
            name: "O'Connor".into(),
            email: "dev+qa@example.org".into(),
            role: "QA Lead".into(),
        };
        assert!(validate_member(&member).is_ok());
        for role in ["Piu3A*", " Leading", "QA\nLead", ""] {
            assert!(validate_member(&crate::domain::models::TeamMember {
                role: role.into(),
                ..member.clone()
            })
            .is_err());
        }
        for email in ["one@example.x", "a@team.dev ", "a@example.123"] {
            assert!(validate_member(&crate::domain::models::TeamMember {
                email: email.into(),
                ..member.clone()
            })
            .is_err());
        }
    }

    #[test]
    fn validates_scan_ingest_bounds_and_batch_limits() {
        use crate::domain::models::{IngestFindingInput, IngestScanRequest, SeverityLevel};

        let base = IngestScanRequest {
            observed_at: None,
            default_branch: None,
            scan_scope: None,
            rule_ids: None,
            rule_pack_version: None,
            ruleset_version: None,
            coverage_percentage: None,
            cloud_provider: None,
            boundary: None,
            intensity_source: None,
            carbon_model: None,
            methodology_version: None,
            scan_id: None,
            organization: "hsbc".into(),
            team: "Payments".into(),
            repository: "hsbc/payments".into(),
            repository_url: Some("https://github.com/hsbc/payments".into()),
            language: "Rust".into(),
            secondary_language: None,
            repo_type: None,
            git_branch: "main".into(),
            git_commit: Some("abc1234".into()),
            gcp_region: "europe-west2".into(),
            gcp_machine_type: Some("c4a-standard-4".into()),
            ecoscan_version: "0.1.0".into(),
            duration_ms: 150,
            files_scanned: 10,
            lines_scanned: 500,
            eco_score: Some(92.0),
            total_energy_kwh: Some(900),
            avoidable_waste_kwh: Some(25),
            co2_kg_yr: Some(60.0),
            sci_g_per_1k_req: Some(0.55),
            cache_hit_pct: Some(90.0),
            findings: vec![IngestFindingInput {
                rule_id: "RS-02".into(),
                rule_name: "Redundant Clone".into(),
                severity: SeverityLevel::Medium,
                file_path: "src/lib.rs".into(),
                line: 12,
                column: 4,
                suggested_fix: "Borrow slice".into(),
                remediation_minutes: 5,
                energy_impact_kwh: Some(2.1),
                fingerprint: None,
            }],
        };
        assert!(validate_ingest_scan(&base).is_ok());
        let mut modeled = base.clone();
        modeled.methodology_version = Some("ecoscan-1".into());
        modeled.carbon_model = Some(crate::domain::models::CarbonModel {
            profile: "local".into(),
            pue: 1.3,
            annual_requests: 500.0,
            energy_kwh: 2.0,
            avoidable_kwh: 0.1,
            operational_kwh: 2.0,
            operational_kg: 0.4,
            embodied_kg: 0.1,
            grid_g_per_kwh: 200.0,
        });
        assert!(validate_ingest_scan(&modeled).is_ok());
        let m = modeled.carbon_model.as_mut().unwrap();
        assert_eq!(m.sci(), 1000.0);
        m.operational_kg = 3.0;
        assert!(validate_ingest_scan(&modeled).is_err());
        modeled.carbon_model.as_mut().unwrap().annual_requests = 0.0;
        assert!(validate_ingest_scan(&modeled).is_err());

        let mut bad_score = base.clone();
        bad_score.eco_score = Some(f64::NAN);
        assert!(validate_ingest_scan(&bad_score).is_err());

        let mut bad_line = base.clone();
        bad_line.findings[0].line = 0;
        assert!(validate_ingest_scan(&bad_line).is_err());

        let empty_batch = BatchScanRequest { scans: vec![] };
        assert!(validate_batch_scans(&empty_batch).is_err());
    }

    fn fixture_scan() -> IngestScanRequest {
        serde_json::from_value(serde_json::json!({
            "organization":"local","team":"platform","repository":"example/api","language":"Rust",
            "durationMs":10,"linesScanned":200,"filesScanned":2
        }))
        .unwrap()
    }

    #[test]
    fn batch_bounds_and_scan_identifiers_are_independent() {
        let mut batch = BatchScanRequest {
            scans: vec![fixture_scan(); 100],
        };
        assert!(validate_batch_scans(&batch).is_ok());
        batch.scans.push(fixture_scan());
        assert!(validate_batch_scans(&batch).is_err());
        batch.scans.truncate(2);
        let id = uuid::Uuid::new_v4();
        batch.scans[0].scan_id = Some(id);
        batch.scans[1].scan_id = Some(id);
        assert!(validate_batch_scans(&batch).is_err());
        batch.scans[1].scan_id = Some(uuid::Uuid::new_v4());
        assert!(validate_batch_scans(&batch).is_ok());
    }

    #[test]
    fn sci_includes_embodied_carbon_for_fractional_thousands() {
        let mut scan = fixture_scan();
        scan.methodology_version = Some("ecoscan-1".into());
        scan.carbon_model = Some(crate::domain::models::CarbonModel {
            profile: "ci".into(),
            pue: 1.2,
            annual_requests: 500.0,
            energy_kwh: 3.0,
            operational_kwh: 2.0,
            avoidable_kwh: 1.0,
            operational_kg: 0.4,
            embodied_kg: 0.1,
            grid_g_per_kwh: 200.0,
        });
        assert!(validate_ingest_scan(&scan).is_ok());
        let model = scan.carbon_model.as_ref().unwrap();
        assert_eq!(model.emissions_kg(), 0.5);
        assert_eq!(model.sci(), 1000.0);
        scan.methodology_version = None;
        assert!(validate_ingest_scan(&scan).is_err());
    }

    #[test]
    fn invalid_carbon_fields_fail_independently() {
        let mut scan = fixture_scan();
        scan.methodology_version = Some("ecoscan-1".into());
        let good = crate::domain::models::CarbonModel {
            profile: "ci".into(),
            pue: 1.0,
            annual_requests: 1000.0,
            energy_kwh: 1.0,
            operational_kwh: 1.0,
            avoidable_kwh: 0.0,
            operational_kg: 0.2,
            embodied_kg: 0.0,
            grid_g_per_kwh: 200.0,
        };
        for invalid in [
            crate::domain::models::CarbonModel {
                annual_requests: 0.0,
                ..good.clone()
            },
            crate::domain::models::CarbonModel {
                pue: 0.999,
                ..good.clone()
            },
            crate::domain::models::CarbonModel {
                avoidable_kwh: 1.001,
                ..good.clone()
            },
            crate::domain::models::CarbonModel {
                operational_kg: 0.21,
                ..good.clone()
            },
            crate::domain::models::CarbonModel {
                embodied_kg: -0.1,
                ..good.clone()
            },
            crate::domain::models::CarbonModel {
                grid_g_per_kwh: f64::NAN,
                ..good
            },
        ] {
            scan.carbon_model = Some(invalid);
            assert!(validate_ingest_scan(&scan).is_err());
        }
    }
}
