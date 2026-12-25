//! Core domain entities and OpenAPI DTO contracts matching Ecoscan Web Pact contracts
//! and enterprise banking telemetry schemas.

use serde::{Deserialize, Serialize};
use utoipa::openapi::schema::{ArrayBuilder, ObjectBuilder, Schema, SchemaType, Type};
use utoipa::openapi::RefOr;
use utoipa::ToSchema;
use uuid::Uuid;

fn languages_array_schema() -> RefOr<Schema> {
    let item = ObjectBuilder::new()
        .schema_type(SchemaType::Type(Type::String))
        .min_length(Some(1))
        .max_length(Some(64))
        .pattern(Some(r"^[A-Za-z0-9+#._/\-]+$"))
        .build();
    ArrayBuilder::new().items(item).max_items(Some(32)).into()
}

/// Sustainability Eco-Health letter grade (`A`, `B`, `C`, `D`).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, ToSchema)]
pub enum EcoGrade {
    #[serde(rename = "A+")]
    APlus,
    F,
    #[serde(rename = "N/A")]
    Unscanned,
    A,
    B,
    C,
    D,
}

impl EcoGrade {
    /// Returns single-letter uppercase grade string.
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::APlus => "A+",
            Self::Unscanned => "N/A",
            Self::F => "F",
            Self::A => "A",
            Self::B => "B",
            Self::C => "C",
            Self::D => "D",
        }
    }
}

/// Quality Gate evaluation status (`PASSED` or `FAILED`).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, ToSchema)]
#[serde(rename_all = "UPPERCASE")]
pub enum QualityGateStatus {
    Pending,
    Passed,
    Failed,
}

impl QualityGateStatus {
    /// Returns uppercase status token.
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::Pending => "PENDING",
            Self::Passed => "PASSED",
            Self::Failed => "FAILED",
        }
    }
}

/// Enterprise sustainability severity tier.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize, ToSchema)]
#[serde(rename_all = "UPPERCASE")]
pub enum SeverityLevel {
    Low,
    Medium,
    High,
    Critical,
}

impl SeverityLevel {
    /// Parses case-insensitive CLI/API severity labels (`CRITICAL`, `HIGH`/`MAJOR`, `MEDIUM`/`MINOR`, `LOW`/`INFO`).
    pub fn parse_lossy(raw: &str) -> Option<Self> {
        match raw.trim().to_ascii_uppercase().as_str() {
            "CRITICAL" | "BLOCKER" => Some(Self::Critical),
            "HIGH" | "MAJOR" => Some(Self::High),
            "MEDIUM" | "MINOR" => Some(Self::Medium),
            "LOW" | "INFO" => Some(Self::Low),
            _ => None,
        }
    }

    /// Returns canonical uppercase tier label.
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::Critical => "CRITICAL",
            Self::High => "HIGH",
            Self::Medium => "MEDIUM",
            Self::Low => "LOW",
        }
    }
}

/// Repository layout classification.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, ToSchema)]
pub enum RepoType {
    #[serde(rename = "Single Repo")]
    SingleRepo,
    #[serde(rename = "Monorepo")]
    Monorepo,
}

/// Severity count distribution across a repository, team, or organization.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize, ToSchema)]
#[serde(rename_all = "camelCase")]
pub struct SeverityBreakdown {
    #[schema(minimum = 0)]
    pub critical: i64,
    #[schema(minimum = 0)]
    pub high: i64,
    #[schema(minimum = 0)]
    pub medium: i64,
    #[schema(minimum = 0)]
    pub low: i64,
    #[schema(minimum = 0)]
    pub total: i64,
}

/// Historical time-series buckets (`wow`, `qtr`, `year`).
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize, ToSchema)]
#[serde(rename_all = "camelCase")]
pub struct MetricTimeSeries {
    pub wow: Vec<f64>,
    pub qtr: Vec<f64>,
    pub year: Vec<f64>,
}

/// Multi-metric historical trends tracked by dashboard stock charts.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize, ToSchema)]
#[serde(rename_all = "camelCase")]
pub struct MultiMetricTrends {
    #[serde(default)]
    pub dates: Vec<String>,
    pub score: MetricTimeSeries,
    pub energy: MetricTimeSeries,
    pub co2: MetricTimeSeries,
    pub sci: MetricTimeSeries,
}

/// Tangible real-world environmental equivalents (EPA / Cloud Carbon Footprint).
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize, ToSchema)]
#[serde(rename_all = "camelCase")]
pub struct RealWorldImpact {
    /// Absent until two scans with comparable carbon models are available.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub co2_saved_kg_yr: Option<f64>,
    #[serde(default)]
    pub has_emissions: bool,
    #[schema(minimum = 0)]
    pub homes_powered_yr: f64,
    #[schema(minimum = 0)]
    pub energy_saved_kwh: i64,
    #[schema(minimum = 0)]
    pub passenger_miles_offset: i64,
    #[schema(minimum = 0)]
    pub mature_trees_needed: i64,
    #[schema(minimum = 0)]
    pub vcpu_hours_saved: i64,
    pub cloud_region_note: String,
}

/// Organization-wide sustainability command center summary (`GET /api/v1/overview`).
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, ToSchema)]
#[serde(rename_all = "camelCase")]
pub struct OverviewSummary {
    pub organization_name: String,
    #[schema(minimum = 0, maximum = 100)]
    pub eco_score: f64,
    pub grade: EcoGrade,
    #[schema(minimum = 0)]
    pub avoidable_waste_kwh: i64,
    #[schema(minimum = 0)]
    pub waste_cost_usd: i64,
    #[schema(minimum = 0)]
    pub co2_emissions_kg_yr: i64,
    #[schema(minimum = 0)]
    pub sci_g_per_1k_req: f64,
    #[schema(minimum = 0)]
    pub teams_count: i64,
    #[schema(minimum = 0)]
    pub repos_count: i64,
    #[schema(minimum = 0)]
    pub passed_gates_count: i64,
    #[schema(minimum = 0, maximum = 100)]
    pub quality_gate_pass_rate: f64,
    pub real_world_impact: RealWorldImpact,
    pub severity: SeverityBreakdown,
    pub trends: MultiMetricTrends,
}

/// Engineering team member entry.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, ToSchema)]
#[serde(rename_all = "camelCase")]
pub struct TeamMember {
    #[schema(
        min_length = 1,
        max_length = 128,
        pattern = r"^[A-Za-z0-9][A-Za-z0-9._:@/+\- ]*$"
    )]
    pub id: String,
    #[schema(
        min_length = 1,
        max_length = 160,
        pattern = r"^[A-Za-z0-9][A-Za-z0-9 ._,:&/@#()+~'!-]*$"
    )]
    pub name: String,
    #[schema(min_length = 5, max_length = 254, format = Email, pattern = r"^[a-z0-9._%+\-]+@[a-z0-9.\-]+\.[a-z]{2,}$")]
    pub email: String,
    #[schema(
        min_length = 1,
        max_length = 120,
        pattern = r"^[A-Za-z0-9][A-Za-z0-9 ._,:&/@#()+~'!-]*$"
    )]
    pub role: String,
}

/// Minimal repository reference attached when registering or updating a team.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, ToSchema)]
#[serde(rename_all = "camelCase")]
pub struct RepoReference {
    #[schema(min_length = 1, max_length = 200, pattern = r"^[A-Za-z0-9._/@+\-]+$")]
    pub name: String,
    #[schema(
        max_length = 512,
        pattern = r"^(|https://([a-z0-9]{1,12}\.)+[a-z]{2,6}(/[A-Za-z0-9._~:/@-]*)?)$"
    )]
    pub url: String,
    #[schema(min_length = 1, max_length = 64, pattern = r"^[A-Za-z0-9+#._/\-]+$")]
    pub language: String,
}

/// Payload for registering or updating an engineering team (`POST/PUT /api/v1/teams`).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, ToSchema)]
#[serde(rename_all = "camelCase")]
pub struct TeamMutationPayload {
    #[schema(
        min_length = 1,
        max_length = 160,
        pattern = r"^[A-Za-z0-9][A-Za-z0-9 ._,:&/@#()+~'!-]*$"
    )]
    pub name: String,
    #[schema(
        min_length = 1,
        max_length = 160,
        pattern = r"^[A-Za-z0-9][A-Za-z0-9 ._,:&/@#()+~'!-]*$"
    )]
    pub lead: String,
    #[schema(
        max_length = 512,
        pattern = r"^(|https://([a-z0-9]{1,12}\.)+[a-z]{2,6}(/[A-Za-z0-9._~:/@-]*)?)$"
    )]
    pub confluence_url: String,
    #[schema(schema_with = languages_array_schema)]
    pub languages: Vec<String>,
    #[schema(max_items = 500)]
    pub members: Vec<TeamMember>,
    #[schema(max_items = 500)]
    pub repos: Vec<RepoReference>,
    /// Optional bank business unit / division label (defaults to `Core Engineering`).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[schema(
        min_length = 1,
        max_length = 120,
        pattern = r"^[A-Za-z0-9][A-Za-z0-9 ._,:&/@#()+~'!-]*$"
    )]
    pub business_unit: Option<String>,
}

/// Engineering team sustainability summary.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, ToSchema)]
#[serde(rename_all = "camelCase")]
pub struct TeamSummary {
    /// Organization position for an eligible team on its detail page.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub rank: Option<i64>,
    pub id: i64,
    pub slug: String,
    pub name: String,
    pub lead: String,
    pub confluence_url: String,
    pub languages: Vec<String>,
    pub members: Vec<TeamMember>,
    #[schema(minimum = 0)]
    pub members_count: i64,
    #[schema(minimum = 0)]
    pub repos_count: i64,
    #[schema(minimum = 0, maximum = 100)]
    pub score: f64,
    pub grade: EcoGrade,
    pub gate: QualityGateStatus,
    #[schema(minimum = 0)]
    pub avoidable_waste_kwh: i64,
    #[schema(minimum = 0)]
    pub waste_cost_usd: i64,
    #[schema(minimum = 0)]
    pub co2_saved_kg_yr: i64,
    #[schema(minimum = 0)]
    pub co2_emissions_kg_yr: f64,
    #[schema(minimum = 0)]
    pub sci_g_per_1k_req: f64,
    #[schema(minimum = 0)]
    pub sqale_edr_pct: f64,
    pub severity: SeverityBreakdown,
    pub trends: MultiMetricTrends,
    pub real_world_impact: RealWorldImpact,
}

/// Aggregates over the full filtered directory, before pagination.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize, ToSchema)]
#[serde(rename_all = "camelCase")]
pub struct DirectoryTotals {
    pub passed: i64,
    pub avg_score: f64,
    pub members: i64,
    pub repositories: i64,
    pub issues: i64,
    pub waste_kwh: i64,
    pub co2_saved_kg_yr: Option<f64>,
}

/// Paginated teams response (`GET /api/v1/teams`, `GET /api/v1/leaderboard`).
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, ToSchema)]
#[serde(rename_all = "camelCase")]
pub struct TeamsResponse {
    #[serde(default)]
    pub totals: DirectoryTotals,
    pub items: Vec<TeamSummary>,
    #[schema(minimum = 0)]
    pub total: i64,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub next_cursor: Option<String>,
}

/// Individual Quality Gate numeric threshold condition.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, ToSchema)]
#[serde(rename_all = "camelCase")]
pub struct GateConditionF64 {
    pub actual: f64,
    pub threshold: f64,
    pub passed: bool,
}

/// Individual Quality Gate integer threshold condition.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, ToSchema)]
#[serde(rename_all = "camelCase")]
pub struct GateConditionI64 {
    pub actual: i64,
    pub threshold: i64,
    pub passed: bool,
}

/// Four-condition repository sustainability Quality Gate evaluation.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, ToSchema)]
#[serde(rename_all = "camelCase")]
pub struct QualityGatePolicy {
    pub passed: bool,
    pub passed_conditions: i64,
    pub total_conditions: i64,
    pub min_score: GateConditionF64,
    pub max_sci: GateConditionF64,
    pub critical_issues: GateConditionI64,
    pub max_sqale_edr: GateConditionF64,
}

/// Comparison metrics between latest and preceding scans.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, ToSchema)]
#[serde(rename_all = "camelCase")]
pub struct ScanComparison {
    #[serde(default)]
    pub has_previous_scan: bool,
    #[serde(default)]
    pub has_cache_data: bool,
    pub cache_hit_pct: f64,
    pub total_issues: i64,
    pub issues_delta: i64,
    pub resolved_issues: i64,
    pub newly_added: i64,
    pub files_changed: i64,
    pub files_reanalyzed: i64,
    pub energy_impact_kwh: f64,
    pub co2_impact_kg: f64,
    pub prev_score: f64,
    pub curr_score: f64,
    pub sqale_edr_pct: f64,
    pub sqale_grade: EcoGrade,
}

/// Top offending file hotspot summary.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, ToSchema)]
#[serde(rename_all = "camelCase")]
pub struct OffendingFile {
    pub file_path: String,
    pub issues: i64,
    pub energy_waste_kwh: f64,
    pub co2_impact_kg: f64,
    pub top_severity: SeverityLevel,
}

/// Top offending sustainability rule summary.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, ToSchema)]
#[serde(rename_all = "camelCase")]
pub struct OffendingRule {
    pub rule_id: String,
    pub rule_name: String,
    pub count: i64,
    pub energy_impact_kwh: f64,
    pub severity: SeverityLevel,
}

/// Concrete static sustainability finding inside a repository.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, ToSchema)]
#[serde(rename_all = "camelCase")]
pub struct SustainabilityFinding {
    pub id: String,
    pub severity: SeverityLevel,
    pub rule_id: String,
    pub rule_name: String,
    pub location: String,
    pub suggested_fix: String,
}

/// Full repository sustainability telemetry record.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, ToSchema)]
#[serde(rename_all = "camelCase")]
pub struct RepositoryRecord {
    pub id: String,
    pub name: String,
    pub team_id: i64,
    pub team_name: String,
    pub url: String,
    pub language: String,
    pub secondary_language: String,
    pub repo_type: RepoType,
    pub default_branch: String,
    pub cloud_region: String,
    pub pue: f64,
    #[schema(minimum = 0, maximum = 100)]
    pub score: f64,
    pub grade: EcoGrade,
    pub gate: QualityGateStatus,
    #[schema(minimum = 0)]
    pub total_energy_kwh: i64,
    #[schema(minimum = 0)]
    pub avoidable_waste_kwh: i64,
    #[schema(minimum = 0)]
    pub waste_cost_usd: i64,
    #[schema(minimum = 0)]
    pub co2_kg_yr: f64,
    #[schema(minimum = 0)]
    pub sci_g_per_1k_req: f64,
    #[schema(minimum = 0)]
    pub sqale_edr_pct: f64,
    #[schema(minimum = 0)]
    pub open_issues: i64,
    pub severity: SeverityBreakdown,
    pub trends: MultiMetricTrends,
    pub real_world_impact: RealWorldImpact,
    pub quality_gate_policy: QualityGatePolicy,
    pub scan_comparison: ScanComparison,
    pub top_offending_files: Vec<OffendingFile>,
    pub top_offending_rules: Vec<OffendingRule>,
    pub findings: Vec<SustainabilityFinding>,
}

/// Paginated repositories response (`GET /api/v1/repositories`).
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, ToSchema)]
#[serde(rename_all = "camelCase")]
pub struct RepositoriesResponse {
    #[serde(default)]
    pub totals: DirectoryTotals,
    pub items: Vec<RepositoryRecord>,
    #[schema(minimum = 0)]
    pub total: i64,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub next_cursor: Option<String>,
}

/// Team profile + owned repositories (`GET /api/v1/teams/{teamId}`).
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, ToSchema)]
#[serde(rename_all = "camelCase")]
pub struct TeamDetailResponse {
    /// Continue with GET /repositories?team_id=...&cursor=...
    pub repositories_next_cursor: Option<String>,
    pub team: TeamSummary,
    pub repositories: Vec<RepositoryRecord>,
}

/// Authenticated user session response (`POST /api/v1/auth/login`, `POST /api/v1/auth/register`,
/// `POST /api/v1/auth/refresh`, `GET /api/v1/auth/me`).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, ToSchema)]
#[serde(rename_all = "camelCase")]
pub struct UserSession {
    pub name: String,
    pub initials: String,
    pub email: String,
    pub role: String,
    pub organization: String,
    pub authenticated: bool,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub session_id: Option<Uuid>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub access_token: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub refresh_token: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub token_type: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub expires_in: Option<u64>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub refresh_expires_in: Option<u64>,
}

/// Optional refresh token request payload (`POST /api/v1/auth/refresh`); also reads `ecoscan_refresh` cookie.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize, ToSchema)]
#[serde(rename_all = "camelCase")]
pub struct RefreshTokenRequest {
    #[serde(default)]
    #[schema(
        min_length = 16,
        max_length = 512,
        pattern = r"^[A-Za-z0-9._\-]{16,512}$"
    )]
    pub refresh_token: Option<String>,
}

/// Logout / session revocation acknowledgment (`POST /api/v1/auth/logout`, `DELETE /api/v1/auth/sessions/{sessionId}`).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, ToSchema)]
#[serde(rename_all = "camelCase")]
pub struct LogoutResponse {
    pub logged_out: bool,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub session_id: Option<Uuid>,
}

/// Active persistent user session summary (`GET /api/v1/auth/sessions`).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, ToSchema)]
#[serde(rename_all = "camelCase")]
pub struct SessionRecord {
    pub session_id: Uuid,
    pub user_agent: String,
    pub ip_address: String,
    pub expires_at: String,
    pub last_seen_at: String,
    pub created_at: String,
    pub current: bool,
}

/// Persistent user sessions list (`GET /api/v1/auth/sessions`).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, ToSchema)]
#[serde(rename_all = "camelCase")]
pub struct SessionsResponse {
    pub items: Vec<SessionRecord>,
}

/// Request payload to issue a scoped CI/CD API key (`POST /api/v1/auth/api-keys`).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, ToSchema)]
#[serde(rename_all = "camelCase")]
pub struct ApiKeyCreateRequest {
    pub team: Option<String>,
    pub repository: Option<String>,
    #[schema(
        min_length = 1,
        max_length = 120,
        pattern = r"^[A-Za-z0-9][A-Za-z0-9 ._:/\-]*$"
    )]
    pub name: String,
    #[serde(default)]
    #[schema(minimum = 1, maximum = 365)]
    pub expires_in_days: Option<i64>,
}

/// Newly created API key response (raw secret displayed once).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, ToSchema)]
#[serde(rename_all = "camelCase")]
pub struct ApiKeyCreatedResponse {
    pub id: Uuid,
    pub name: String,
    pub key_prefix: String,
    pub api_key: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub expires_at: Option<String>,
}

/// API key metadata item (never exposes raw secret or SHA-256 digest).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, ToSchema)]
#[serde(rename_all = "camelCase")]
pub struct ApiKeySummary {
    pub id: Uuid,
    pub name: String,
    pub key_prefix: String,
    pub scopes: Vec<String>,
    pub is_active: bool,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub last_used_at: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub expires_at: Option<String>,
    pub created_at: String,
}

/// Organization CI API keys list (`GET /api/v1/auth/api-keys`).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, ToSchema)]
#[serde(rename_all = "camelCase")]
pub struct ApiKeysResponse {
    pub items: Vec<ApiKeySummary>,
}

/// Login payload (`POST /api/v1/auth/login`).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, ToSchema)]
#[serde(rename_all = "camelCase")]
pub struct AuthCredentials {
    #[schema(format = Email, min_length = 5, max_length = 254, pattern = r"^[a-z0-9._%+\-]+@[a-z0-9.\-]+\.[a-z]{2,}$")]
    pub email: String,
    #[schema(min_length = 8, max_length = 256, pattern = r"^[\x21-\x7e]{8,256}$")]
    pub password: String,
}

/// Account registration payload (`POST /api/v1/auth/register`).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, ToSchema)]
#[serde(rename_all = "camelCase")]
pub struct RegisterPayload {
    /// One-use invitation bound to the email and organization in managed deployments.
    #[serde(default)]
    #[schema(max_length = 128)]
    pub invitation_code: Option<String>,
    #[schema(
        min_length = 1,
        max_length = 160,
        pattern = r"^[A-Za-z0-9][A-Za-z0-9 ._,:&/@#()+~'!-]*$"
    )]
    pub full_name: String,
    #[schema(format = Email, min_length = 5, max_length = 254, pattern = r"^[a-z0-9._%+\-]+@[a-z0-9.\-]+\.[a-z]{2,}$")]
    pub email: String,
    #[schema(
        min_length = 1,
        max_length = 100,
        pattern = r"^[a-z0-9][a-z0-9._-]{0,99}$"
    )]
    pub organization: String,
    #[schema(
        min_length = 1,
        max_length = 80,
        pattern = r"^[A-Za-z0-9][A-Za-z0-9 ._-]*$"
    )]
    pub role: String,
    #[schema(min_length = 8, max_length = 256, pattern = r"^[\x21-\x7e]{8,256}$")]
    pub password: String,
}

/// Scan finding uploaded by `ecoscan-cli` during CI/CD ingestion.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, ToSchema)]
#[serde(rename_all = "camelCase")]
pub struct IngestFindingInput {
    #[schema(min_length = 1, max_length = 64, pattern = r"^[A-Za-z0-9._\-:]+$")]
    pub rule_id: String,
    #[schema(
        min_length = 1,
        max_length = 240,
        pattern = r"^[A-Za-z0-9][A-Za-z0-9 ._,:&/@#()+~'!-]*$"
    )]
    pub rule_name: String,
    pub severity: SeverityLevel,
    #[schema(min_length = 1, max_length = 512, pattern = r"^[A-Za-z0-9._/@+\-]+$")]
    pub file_path: String,
    #[schema(minimum = 1, maximum = 10_000_000)]
    pub line: i32,
    #[schema(minimum = 1, maximum = 100_000)]
    pub column: i32,
    #[schema(
        min_length = 1,
        max_length = 512,
        pattern = r"^[A-Za-z0-9][A-Za-z0-9 ._,:&/@#()+~'!-]*$"
    )]
    pub suggested_fix: String,
    #[serde(default)]
    #[schema(minimum = 0, maximum = 1_000_000)]
    pub remediation_minutes: i32,
    #[serde(default)]
    #[schema(minimum = 0, maximum = 10_000_000)]
    pub energy_impact_kwh: Option<f64>,
    #[serde(default)]
    #[schema(min_length = 1, max_length = 128, pattern = r"^[A-Za-z0-9._:\-]+$")]
    pub fingerprint: Option<String>,
}

/// Annual modeled quantities inside the application's declared boundary.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, ToSchema)]
#[serde(rename_all = "camelCase")]
pub struct CarbonModel {
    #[schema(
        min_length = 1,
        max_length = 128,
        pattern = r"^[A-Za-z0-9][A-Za-z0-9 ._/-]*$"
    )]
    pub profile: String,
    #[schema(minimum = 1, maximum = 10)]
    pub pue: f64,
    #[schema(minimum = 1, maximum = 1.0e18)]
    pub annual_requests: f64,
    #[schema(minimum = 0, maximum = 1_000_000_000)]
    pub energy_kwh: f64,
    #[schema(minimum = 0, maximum = 1_000_000_000)]
    pub avoidable_kwh: f64,
    #[schema(minimum = 0, maximum = 1_000_000_000)]
    pub operational_kwh: f64,
    #[schema(minimum = 0, maximum = 1_000_000_000)]
    pub operational_kg: f64,
    #[schema(minimum = 0, maximum = 1_000_000_000)]
    pub embodied_kg: f64,
    #[schema(minimum = 0, maximum = 10000)]
    pub grid_g_per_kwh: f64,
}

impl CarbonModel {
    pub fn emissions_kg(&self) -> f64 {
        self.operational_kwh * self.grid_g_per_kwh / 1000.0 + self.embodied_kg
    }
    pub fn sci(&self) -> f64 {
        self.emissions_kg() * 1_000_000.0 / self.annual_requests
    }
}

/// Enterprise CI/CD scan ingestion payload (`POST /api/v1/scans`).
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, ToSchema)]
#[serde(rename_all = "camelCase")]
pub struct IngestScanRequest {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub scan_scope: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub rule_pack_version: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub rule_ids: Option<Vec<String>>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[schema(format = DateTime)]
    pub observed_at: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[schema(min_length = 1, max_length = 160)]
    pub default_branch: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[schema(min_length = 1, max_length = 128)]
    pub ruleset_version: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[schema(minimum = 0, maximum = 100)]
    pub coverage_percentage: Option<f64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[schema(min_length = 1, max_length = 64)]
    pub cloud_provider: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[schema(min_length = 1, max_length = 240)]
    pub boundary: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[schema(min_length = 1, max_length = 160)]
    pub intensity_source: Option<String>,
    #[schema(pattern = r"^ecoscan-1$")]
    pub methodology_version: Option<String>,
    pub carbon_model: Option<CarbonModel>,
    pub scan_id: Option<Uuid>,
    #[schema(
        min_length = 1,
        max_length = 100,
        pattern = r"^[a-z0-9][a-z0-9._-]{0,99}$"
    )]
    pub organization: String,
    #[schema(
        min_length = 1,
        max_length = 160,
        pattern = r"^[A-Za-z0-9][A-Za-z0-9 ._,:&/@#()+~'!-]*$"
    )]
    pub team: String,
    #[schema(min_length = 1, max_length = 200, pattern = r"^[A-Za-z0-9._/@+\-]+$")]
    pub repository: String,
    #[serde(default)]
    #[schema(
        max_length = 512,
        pattern = r"^(|https://([a-z0-9]{1,12}\.)+[a-z]{2,6}(/[A-Za-z0-9._~:/@-]*)?)$"
    )]
    pub repository_url: Option<String>,
    #[schema(min_length = 1, max_length = 64, pattern = r"^[A-Za-z0-9+#._/\-]+$")]
    pub language: String,
    #[serde(default)]
    #[schema(max_length = 64, pattern = r"^[A-Za-z0-9+#._/\-]*$")]
    pub secondary_language: Option<String>,
    #[serde(default)]
    pub repo_type: Option<RepoType>,
    #[serde(default = "default_branch_main")]
    #[schema(min_length = 1, max_length = 128, pattern = r"^[A-Za-z0-9._/\-]+$")]
    pub git_branch: String,
    #[serde(default)]
    #[schema(max_length = 64, pattern = r"^[A-Za-z0-9._\-]*$")]
    pub git_commit: Option<String>,
    #[serde(default = "default_gcp_region_london")]
    #[schema(
        min_length = 1,
        max_length = 64,
        pattern = r"^[A-Za-z0-9][A-Za-z0-9._\-() ]*$"
    )]
    pub gcp_region: String,
    #[serde(default)]
    #[schema(max_length = 64, pattern = r"^[A-Za-z0-9._\-]*$")]
    pub gcp_machine_type: Option<String>,
    #[serde(default = "default_ecoscan_version")]
    #[schema(min_length = 1, max_length = 32, pattern = r"^[0-9A-Za-z._+\-]+$")]
    pub ecoscan_version: String,
    #[schema(minimum = 0, maximum = 86_400_000)]
    pub duration_ms: i64,
    #[schema(minimum = 0, maximum = 10_000_000)]
    pub files_scanned: i32,
    #[schema(minimum = 0, maximum = 500_000_000)]
    pub lines_scanned: i32,
    #[serde(default)]
    #[schema(minimum = 0, maximum = 100)]
    pub eco_score: Option<f64>,
    #[serde(default)]
    #[schema(minimum = 0, maximum = 1_000_000_000)]
    pub total_energy_kwh: Option<i64>,
    #[serde(default)]
    #[schema(minimum = 0, maximum = 1_000_000_000)]
    pub avoidable_waste_kwh: Option<i64>,
    #[serde(default)]
    #[schema(minimum = 0, maximum = 1_000_000_000)]
    pub co2_kg_yr: Option<f64>,
    #[serde(default)]
    #[schema(minimum = 0, maximum = 1_000_000_000_000_000.0)]
    pub sci_g_per_1k_req: Option<f64>,
    #[serde(default)]
    #[schema(minimum = 0, maximum = 100)]
    pub cache_hit_pct: Option<f64>,
    #[serde(default)]
    #[schema(max_items = 10_000)]
    pub findings: Vec<IngestFindingInput>,
}

fn default_branch_main() -> String {
    "main".to_string()
}

fn default_gcp_region_london() -> String {
    "europe-west2".to_string()
}

fn default_ecoscan_version() -> String {
    "0.1.0".to_string()
}

/// Summary returned after persisting a scan (`POST /api/v1/scans`).
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, ToSchema)]
#[serde(rename_all = "camelCase")]
pub struct ScanRecordSummary {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub scan_scope: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub rule_pack_version: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub expected_pack_version: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub ruleset_version: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub methodology_version: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub promoted: Option<bool>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub observed_at: Option<String>,
    pub scan_uuid: Uuid,
    pub organization: String,
    pub team: String,
    pub repository: String,
    pub git_branch: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub git_commit: Option<String>,
    pub gcp_region: String,
    pub eco_score: f64,
    pub grade: EcoGrade,
    pub gate: QualityGateStatus,
    pub total_issues: i64,
    pub avoidable_waste_kwh: i64,
    pub co2_kg_yr: f64,
    pub sci_g_per_1k_req: f64,
    pub recorded_at: String,
}

/// Batch ingestion payload (`POST /api/v1/scans/batch`).
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, ToSchema)]
#[serde(rename_all = "camelCase")]
pub struct BatchScanRequest {
    #[schema(min_items = 1, max_items = 100)]
    pub scans: Vec<IngestScanRequest>,
}

/// Batch ingestion response.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, ToSchema)]
#[serde(rename_all = "camelCase")]
pub struct BatchScanResponse {
    pub accepted: usize,
    pub results: Vec<ScanRecordSummary>,
}

/// Paginated historical scans list (`GET /api/v1/scans`).
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, ToSchema)]
#[serde(rename_all = "camelCase")]
pub struct ScansListResponse {
    pub items: Vec<ScanRecordSummary>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub next_cursor: Option<String>,
}

/// Google Cloud Pub/Sub push webhook envelope (`POST /api/v1/integrations/gcp/pubsub`).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, ToSchema)]
#[serde(rename_all = "camelCase")]
pub struct GcpPubSubPushRequest {
    pub message: GcpPubSubMessage,
    #[schema(min_length = 1, max_length = 512, pattern = r"^[A-Za-z0-9._:/\-]+$")]
    pub subscription: String,
}

/// Pub/Sub inner message payload.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, ToSchema)]
#[serde(rename_all = "camelCase")]
pub struct GcpPubSubMessage {
    /// Base64-encoded JSON matching `IngestScanRequest`.
    #[schema(
        min_length = 16,
        max_length = 22_000_000,
        example = "eyJvcmdhbml6YXRpb24iOiJhY21lIiwidGVhbSI6IlBsYXRmb3JtIiwicmVwb3NpdG9yeSI6ImFjbWUvYXBpIiwibGFuZ3VhZ2UiOiJSdXN0IiwiZHVyYXRpb25NcyI6MTAsImZpbGVzU2Nhbm5lZCI6MSwibGluZXNTY2FubmVkIjoxMH0="
    )]
    pub data: String,
    #[schema(min_length = 1, max_length = 128, pattern = r"^[A-Za-z0-9._:\-]+$")]
    pub message_id: String,
    #[serde(default)]
    pub publish_time: Option<String>,
}

/// Pub/Sub push ack response.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, ToSchema)]
#[serde(rename_all = "camelCase")]
pub struct PubSubAckResponse {
    pub acked: bool,
    pub scan_uuid: Uuid,
}

/// Immutable enterprise compliance audit log entry (`GET /api/v1/audit-events`).
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, ToSchema)]
#[serde(rename_all = "camelCase")]
pub struct AuditEventRecord {
    pub id: i64,
    pub actor_email: String,
    pub action: String,
    pub resource_type: String,
    pub resource_id: String,
    pub request_id: String,
    pub created_at: String,
}

/// Paginated audit trail response.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, ToSchema)]
#[serde(rename_all = "camelCase")]
pub struct AuditEventsResponse {
    pub items: Vec<AuditEventRecord>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub next_cursor: Option<String>,
}

/// Health & readiness check response.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, ToSchema)]
#[serde(rename_all = "camelCase")]
pub struct HealthResponse {
    pub status: String,
    pub service: String,
    pub version: String,
    pub openapi_version: String,
    pub tls_mode: String,
    pub pqc_kem: String,
    pub db_ssl_mode: String,
    pub gcp_region: String,
}
