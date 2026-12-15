//! Telemetry query & team management service with RBAC enforcement and input validation.

use crate::application::ports::{CallerContext, RepoListQuery, TeamListQuery, TelemetryRepository};
use crate::domain::models::{
    AuditEventsResponse, OverviewSummary, RepositoriesResponse, RepositoryRecord,
    TeamDetailResponse, TeamMutationPayload, TeamSummary, TeamsResponse,
};
use crate::domain::validation::{validate_clean_text, validate_team_payload};
use crate::error::{AppError, AppResult};
use std::sync::Arc;

/// Coordinates organization overview, team CRUD, repository inspection, leaderboard, and audit queries.
#[derive(Clone)]
pub struct TelemetryService {
    repo: Arc<dyn TelemetryRepository>,
}

impl TelemetryService {
    /// Creates a new [`TelemetryService`].
    pub fn new(repo: Arc<dyn TelemetryRepository>) -> Self {
        Self { repo }
    }

    pub async fn health_check(&self) -> AppResult<()> {
        self.repo.health_check().await
    }

    pub async fn get_overview(&self, org_slug: &str) -> AppResult<OverviewSummary> {
        self.repo.get_overview(org_slug).await
    }

    pub async fn list_teams(
        &self,
        org_slug: &str,
        query: TeamListQuery,
    ) -> AppResult<TeamsResponse> {
        if let Some(ref s) = query.search {
            validate_clean_text("search", s, 0, 120)?;
        }
        self.repo.list_teams(org_slug, query).await
    }

    pub async fn get_team_detail(
        &self,
        org_slug: &str,
        team_id_or_slug: &str,
    ) -> AppResult<TeamDetailResponse> {
        validate_clean_text("teamId", team_id_or_slug, 1, 160)?;
        self.repo.get_team_detail(org_slug, team_id_or_slug).await
    }

    pub async fn create_team(
        &self,
        caller: &CallerContext,
        payload: TeamMutationPayload,
    ) -> AppResult<TeamSummary> {
        if caller.authenticated && !caller.role.can_mutate_teams() {
            return Err(AppError::Forbidden(
                "Only TeamLead, OrgAdmin, or PlatformAdmin may register teams".to_string(),
            ));
        }
        validate_team_payload(&payload)?;
        self.repo.create_team(caller, payload).await
    }

    pub async fn update_team(
        &self,
        caller: &CallerContext,
        team_id_or_slug: &str,
        payload: TeamMutationPayload,
    ) -> AppResult<TeamSummary> {
        if caller.authenticated && !caller.role.can_mutate_teams() {
            return Err(AppError::Forbidden(
                "Only TeamLead, OrgAdmin, or PlatformAdmin may update teams".to_string(),
            ));
        }
        validate_clean_text("teamId", team_id_or_slug, 1, 160)?;
        validate_team_payload(&payload)?;
        self.repo
            .update_team(caller, team_id_or_slug, payload)
            .await
    }

    pub async fn list_repositories(
        &self,
        org_slug: &str,
        query: RepoListQuery,
    ) -> AppResult<RepositoriesResponse> {
        if let Some(ref s) = query.search {
            validate_clean_text("search", s, 0, 120)?;
        }
        if let Some(ref lang) = query.language {
            validate_clean_text("language", lang, 0, 64)?;
        }
        self.repo.list_repositories(org_slug, query).await
    }

    pub async fn lookup_repository(
        &self,
        org_slug: &str,
        repo_name: &str,
    ) -> AppResult<RepositoryRecord> {
        validate_clean_text("repo", repo_name, 1, 200)?;
        self.repo.lookup_repository(org_slug, repo_name).await
    }

    pub async fn list_leaderboard(
        &self,
        org_slug: &str,
        query: TeamListQuery,
    ) -> AppResult<TeamsResponse> {
        if let Some(ref s) = query.search {
            validate_clean_text("search", s, 0, 120)?;
        }
        self.repo.list_leaderboard(org_slug, query).await
    }

    pub async fn list_audit_events(
        &self,
        caller: &CallerContext,
        limit: i64,
        offset: i64,
    ) -> AppResult<AuditEventsResponse> {
        if caller.authenticated && !caller.role.can_read_audit() {
            return Err(AppError::Forbidden(
                "Compliance audit logs require SecurityAuditor, OrgAdmin, or PlatformAdmin"
                    .to_string(),
            ));
        }
        self.repo
            .list_audit_events(&caller.org_slug, limit, offset)
            .await
    }
}
