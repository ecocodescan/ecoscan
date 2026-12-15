//! Hexagonal architecture port traits decoupling business services from PostgreSQL,
//! GCP IAP/JWT auth providers, and audit/artifact sinks.

use crate::domain::models::{
    ApiKeyCreatedResponse, ApiKeysResponse, AuditEventsResponse, AuthCredentials,
    BatchScanResponse, GcpPubSubPushRequest, IngestScanRequest, OverviewSummary, RegisterPayload,
    RepositoriesResponse, RepositoryRecord, ScanRecordSummary, ScansListResponse, SessionRecord,
    TeamDetailResponse, TeamMutationPayload, TeamSummary, TeamsResponse, UserSession,
};
use crate::error::AppResult;
use std::future::Future;
use std::pin::Pin;
use time::OffsetDateTime;
use uuid::Uuid;

/// Boxed future type alias for clean trait object safety.
pub type BoxFuture<'a, T> = Pin<Box<dyn Future<Output = T> + Send + 'a>>;

/// Enterprise RBAC roles matching banking governance tiers.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub enum RbacRole {
    Viewer,
    SustainabilityManager,
    Developer,
    CiScanner,
    TeamLead,
    SecurityAuditor,
    OrgAdmin,
    PlatformAdmin,
}

impl RbacRole {
    /// Parses user role strings into strongly typed RBAC privilege tiers.
    pub fn from_label(raw: &str) -> Self {
        match raw.trim().to_ascii_lowercase().as_str() {
            "viewer" => Self::Viewer,
            "sustainability_manager" => Self::SustainabilityManager,
            "platform_admin" | "platformadmin" | "root" => Self::PlatformAdmin,
            "org_admin" | "orgadmin" | "vp engineering" | "leadership" | "admin" => Self::OrgAdmin,
            "security_auditor" | "auditor" | "compliance" => Self::SecurityAuditor,
            "team_lead" | "team lead" | "engineering manager" | "staff engineer" | "lead" => {
                Self::TeamLead
            }
            "ci_scanner" | "service_account" | "ci" => Self::CiScanner,
            _ => Self::Developer,
        }
    }

    /// Canonical snake_case role stored in PostgreSQL and JWT claims.
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::Viewer => "viewer",
            Self::SustainabilityManager => "sustainability_manager",
            Self::Developer => "developer",
            Self::CiScanner => "ci_scanner",
            Self::TeamLead => "team_lead",
            Self::SecurityAuditor => "security_auditor",
            Self::OrgAdmin => "org_admin",
            Self::PlatformAdmin => "platform_admin",
        }
    }

    /// Returns true if role is permitted to mutate team/repository topology.
    pub const fn can_mutate_teams(self) -> bool {
        matches!(self, Self::TeamLead | Self::OrgAdmin | Self::PlatformAdmin)
    }

    /// Returns true if role is permitted to ingest CI scans.
    pub const fn can_ingest_scans(self) -> bool {
        !matches!(self, Self::SecurityAuditor | Self::Viewer)
    }

    /// Returns true if role is permitted to read compliance audit trails.
    pub const fn can_read_audit(self) -> bool {
        matches!(
            self,
            Self::SecurityAuditor | Self::OrgAdmin | Self::PlatformAdmin
        )
    }
}

/// Authenticated caller context injected into handlers by auth middleware/extractors.
#[derive(Debug, Clone)]
pub struct CallerContext {
    pub key_id: Option<Uuid>,
    pub user_id: Option<Uuid>,
    pub session_id: Option<Uuid>,
    pub email: String,
    pub org_slug: String,
    pub role: RbacRole,
    pub authenticated: bool,
    pub request_id: String,
}

/// Query filters for listing teams and leaderboard entries.
#[derive(Debug, Clone, Default)]
pub struct TeamListQuery {
    pub search: Option<String>,
    pub gate: Option<String>,
    pub grade: Option<String>,
    pub sort_by: Option<String>,
    pub sort_dir: Option<String>,
    pub limit: i64,
    pub offset: i64,
    pub cursor: Option<String>,
}

/// Query filters for listing repositories.
#[derive(Debug, Clone, Default)]
pub struct RepoListQuery {
    pub sort_by: Option<String>,
    pub search: Option<String>,
    pub language: Option<String>,
    pub gate: Option<String>,
    pub team_id: Option<i64>,
    pub limit: i64,
    pub offset: i64,
    pub cursor: Option<String>,
}

/// Query filters for historical scan timeline queries.
#[derive(Debug, Clone, Default)]
pub struct ScanListQuery {
    pub repo: Option<String>,
    pub team_id: Option<i64>,
    pub branch: Option<String>,
    pub limit: i64,
    pub cursor: Option<String>,
}

/// Persisted session + joined user record for active JWT/refresh validation.
#[derive(Debug, Clone)]
pub struct StoredSessionUser {
    pub session_id: Uuid,
    pub family_id: Uuid,
    pub expires_at: OffsetDateTime,
    pub user: StoredUser,
}

/// Parameters for persisting a new persistent login/registration session.
#[derive(Debug, Clone)]
pub struct NewSessionInput {
    pub session_id: Uuid,
    pub user_id: Uuid,
    pub org_id: i64,
    pub family_id: Uuid,
    pub refresh_token_hash: String,
    pub user_agent: String,
    pub ip_address: String,
    pub expires_at: OffsetDateTime,
}

/// API key record resolved for `X-EcoScan-Api-Key`.
#[derive(Debug, Clone)]
pub struct StoredApiKeyCaller {
    pub key_id: Uuid,
    pub org_slug: String,
    pub key_name: String,
}
/// Persisted user record returned during login/registration flows.
#[derive(Debug, Clone)]
pub struct StoredUser {
    pub id: Uuid,
    pub org_id: i64,
    pub org_slug: String,
    pub email: String,
    pub full_name: String,
    pub initials: String,
    pub display_role: String,
    pub rbac_role: RbacRole,
    pub password_hash: String,
}

/// Parameters for provisioning a new enterprise user account.
#[derive(Debug, Clone, Copy)]
pub struct NewUserInput<'a> {
    pub org_slug: &'a str,
    pub full_name: &'a str,
    pub initials: &'a str,
    pub email: &'a str,
    pub invitation_hash: Option<&'a str>,
    pub password_hash: &'a str,
}

/// Repository port abstracting PostgreSQL persistence operations.
pub trait TelemetryRepository: Send + Sync {
    fn health_check(&self) -> BoxFuture<'_, AppResult<()>>;
    fn get_overview(&self, org_slug: &str) -> BoxFuture<'_, AppResult<OverviewSummary>>;
    fn list_teams(
        &self,
        org_slug: &str,
        query: TeamListQuery,
    ) -> BoxFuture<'_, AppResult<TeamsResponse>>;
    fn get_team_detail(
        &self,
        org_slug: &str,
        team_id_or_slug: &str,
    ) -> BoxFuture<'_, AppResult<TeamDetailResponse>>;
    fn create_team(
        &self,
        caller: &CallerContext,
        payload: TeamMutationPayload,
    ) -> BoxFuture<'_, AppResult<TeamSummary>>;
    fn update_team(
        &self,
        caller: &CallerContext,
        team_id_or_slug: &str,
        payload: TeamMutationPayload,
    ) -> BoxFuture<'_, AppResult<TeamSummary>>;
    fn list_repositories(
        &self,
        org_slug: &str,
        query: RepoListQuery,
    ) -> BoxFuture<'_, AppResult<RepositoriesResponse>>;
    fn lookup_repository(
        &self,
        org_slug: &str,
        repo_name: &str,
    ) -> BoxFuture<'_, AppResult<RepositoryRecord>>;
    fn list_leaderboard(
        &self,
        org_slug: &str,
        query: TeamListQuery,
    ) -> BoxFuture<'_, AppResult<TeamsResponse>>;
    fn ingest_scan(
        &self,
        caller: &CallerContext,
        idempotency_key: Option<String>,
        payload: IngestScanRequest,
    ) -> BoxFuture<'_, AppResult<ScanRecordSummary>>;
    fn ingest_scan_batch(
        &self,
        caller: &CallerContext,
        scans: Vec<IngestScanRequest>,
    ) -> BoxFuture<'_, AppResult<BatchScanResponse>>;
    fn list_scans(
        &self,
        org_slug: &str,
        query: ScanListQuery,
    ) -> BoxFuture<'_, AppResult<ScansListResponse>>;
    fn get_scan_by_uuid(
        &self,
        org_slug: &str,
        scan_uuid: Uuid,
    ) -> BoxFuture<'_, AppResult<ScanRecordSummary>>;
    fn find_user_by_email(&self, email_lower: &str)
        -> BoxFuture<'_, AppResult<Option<StoredUser>>>;
    fn create_user<'a>(&'a self, input: NewUserInput<'a>) -> BoxFuture<'a, AppResult<StoredUser>>;
    fn create_user_session(&self, input: NewSessionInput) -> BoxFuture<'_, AppResult<()>>;
    fn find_active_session_by_id(
        &self,
        session_id: Uuid,
    ) -> BoxFuture<'_, AppResult<Option<StoredSessionUser>>>;
    fn rotate_refresh_session(
        &self,
        old_hash: &str,
        new_hash: &str,
        new_expires_at: OffsetDateTime,
    ) -> BoxFuture<'_, AppResult<Option<StoredSessionUser>>>;
    fn revoke_session(&self, user_id: Uuid, session_id: Uuid) -> BoxFuture<'_, AppResult<bool>>;
    fn revoke_session_by_refresh_hash(
        &self,
        refresh_hash: &str,
    ) -> BoxFuture<'_, AppResult<Option<Uuid>>>;
    fn list_user_sessions(
        &self,
        user_id: Uuid,
        current_session_id: Option<Uuid>,
    ) -> BoxFuture<'_, AppResult<Vec<SessionRecord>>>;
    fn authenticate_api_key_sha256(
        &self,
        key_sha256: &str,
    ) -> BoxFuture<'_, AppResult<Option<StoredApiKeyCaller>>>;
    fn create_api_key(
        &self,
        caller: &CallerContext,
        name: &str,
        key_prefix: &str,
        key_sha256: &str,
        scopes: Vec<String>,
        expires_at: Option<OffsetDateTime>,
    ) -> BoxFuture<'_, AppResult<ApiKeyCreatedResponse>>;
    fn list_api_keys(&self, org_slug: &str) -> BoxFuture<'_, AppResult<ApiKeysResponse>>;
    fn list_audit_events(
        &self,
        org_slug: &str,
        limit: i64,
        offset: i64,
    ) -> BoxFuture<'_, AppResult<AuditEventsResponse>>;
}

/// Auth token & password hashing port.
pub trait AuthServicePort: Send + Sync {
    fn login(&self, creds: AuthCredentials) -> BoxFuture<'_, AppResult<UserSession>>;
    fn register(&self, payload: RegisterPayload) -> BoxFuture<'_, AppResult<UserSession>>;
}

/// Pub/Sub ingestion port.
pub trait PubSubIngestPort: Send + Sync {
    fn handle_push(
        &self,
        caller: &CallerContext,
        envelope: GcpPubSubPushRequest,
    ) -> BoxFuture<'_, AppResult<Uuid>>;
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn rbac_role_permissions_matrix_enforces_banking_governance() {
        assert!(!RbacRole::Viewer.can_ingest_scans());
        assert!(!RbacRole::Viewer.can_mutate_teams());
        assert!(!RbacRole::SustainabilityManager.can_read_audit());
        for role in [
            RbacRole::Viewer,
            RbacRole::SustainabilityManager,
            RbacRole::CiScanner,
        ] {
            assert_eq!(RbacRole::from_label(role.as_str()), role);
        }
        assert!(!RbacRole::Developer.can_mutate_teams());
        assert!(RbacRole::Developer.can_ingest_scans());
        assert!(!RbacRole::Developer.can_read_audit());

        assert!(RbacRole::TeamLead.can_mutate_teams());
        assert!(!RbacRole::SecurityAuditor.can_mutate_teams());
        assert!(!RbacRole::SecurityAuditor.can_ingest_scans());
        assert!(RbacRole::SecurityAuditor.can_read_audit());

        assert!(RbacRole::OrgAdmin.can_mutate_teams());
        assert!(RbacRole::OrgAdmin.can_read_audit());
        assert!(RbacRole::PlatformAdmin.can_read_audit());
    }
}
