--liquibase formatted sql
--changeset ecoscan:010-account-recovery-and-scope splitStatements:false
CREATE TABLE password_recovery (
    user_id uuid PRIMARY KEY REFERENCES users(id) ON DELETE CASCADE,
    token_hash text NOT NULL UNIQUE CHECK (length(token_hash)=64),
    expires_at timestamptz NOT NULL
);
CREATE INDEX scans_scope_history ON scans
 (org_id,repo_id,git_branch,(coalesce(provenance->>'scanScope','repository')),
  (provenance->>'rulesetVersion'),(coalesce(observed_at,recorded_at)) DESC,id DESC);
--rollback DROP INDEX scans_scope_history; DROP TABLE password_recovery;
