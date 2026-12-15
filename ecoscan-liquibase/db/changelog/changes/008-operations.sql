--liquibase formatted sql
--changeset ecoscan:008-operations splitStatements:false
ALTER TABLE scans ADD COLUMN observed_at timestamptz, ADD COLUMN provenance jsonb;
CREATE INDEX scans_branch_time ON scans(org_id,repo_id,git_branch,coalesce(observed_at,recorded_at) DESC,id DESC);
CREATE INDEX rollup_org_queue ON rollup_jobs(org_id,id);
ALTER TABLE api_keys ALTER COLUMN scopes SET DEFAULT ARRAY['scans:write'];
ALTER TABLE registration_invites DROP CONSTRAINT registration_invites_role_check,
 ADD CONSTRAINT registration_invites_role_check CHECK(role IN ('org_admin','developer','team_lead','security_auditor','viewer','sustainability_manager'));
CREATE TABLE scan_jobs (
 id uuid PRIMARY KEY, org_id bigint NOT NULL REFERENCES organizations ON DELETE CASCADE,
 owner_id uuid NOT NULL, key_id uuid, scan_id uuid NOT NULL, digest text NOT NULL,
 state text NOT NULL DEFAULT 'queued' CHECK(state IN ('queued','completed','failed')),
 payload jsonb, result jsonb, attempts int NOT NULL DEFAULT 0,
 queued_at timestamptz NOT NULL DEFAULT now(), available_at timestamptz NOT NULL DEFAULT now(), finished_at timestamptz,
 UNIQUE(org_id,owner_id,scan_id)
);
CREATE INDEX scan_jobs_waiting ON scan_jobs(available_at,id) WHERE state='queued';
CREATE TABLE finding_state (
 id bigint GENERATED ALWAYS AS IDENTITY PRIMARY KEY, org_id bigint NOT NULL REFERENCES organizations ON DELETE CASCADE,
 repo_id bigint NOT NULL REFERENCES repositories ON DELETE CASCADE, fingerprint text NOT NULL,
 rule_id text NOT NULL, severity text NOT NULL, location text NOT NULL,
 first_seen timestamptz NOT NULL, last_seen timestamptz NOT NULL, resolved_at timestamptz,
 disposition text NOT NULL DEFAULT 'open' CHECK(disposition IN ('open','in_progress','accepted','false_positive')),
 assignee text, expires_at timestamptz, revision bigint NOT NULL DEFAULT 1,
 UNIQUE(repo_id,fingerprint)
);
CREATE INDEX finding_org_page ON finding_state(org_id,id);
CREATE INDEX finding_open ON finding_state(repo_id,id) WHERE resolved_at IS NULL;
CREATE TABLE finding_events (
 id bigint GENERATED ALWAYS AS IDENTITY PRIMARY KEY, finding_id bigint NOT NULL REFERENCES finding_state ON DELETE CASCADE,
 actor uuid, event text NOT NULL, comment text, created_at timestamptz NOT NULL DEFAULT now()
);
CREATE INDEX finding_event_page ON finding_events(finding_id,id);
CREATE TABLE sustainability_settings (
 org_id bigint NOT NULL REFERENCES organizations ON DELETE CASCADE, kind text NOT NULL,
 scope text NOT NULL, config jsonb NOT NULL, updated_at timestamptz NOT NULL DEFAULT now(),
 PRIMARY KEY(org_id,kind,scope)
);
CREATE TABLE measurements (
 id bigint GENERATED ALWAYS AS IDENTITY PRIMARY KEY, org_id bigint NOT NULL REFERENCES organizations ON DELETE CASCADE,
 repo_id bigint NOT NULL REFERENCES repositories ON DELETE CASCADE, source_id uuid NOT NULL,
 measured_at timestamptz NOT NULL, sample jsonb NOT NULL, UNIQUE(org_id,source_id)
);
CREATE INDEX measurement_page ON measurements(org_id,repo_id,id);
--rollback DROP TABLE measurements,sustainability_settings,finding_events,finding_state,scan_jobs; ALTER TABLE registration_invites DROP CONSTRAINT registration_invites_role_check, ADD CONSTRAINT registration_invites_role_check CHECK(role IN ('org_admin','developer','team_lead','security_auditor')) NOT VALID; ALTER TABLE api_keys ALTER COLUMN scopes SET DEFAULT ARRAY['scans:write','telemetry:read']; DROP INDEX rollup_org_queue,scans_branch_time; ALTER TABLE scans DROP COLUMN observed_at,DROP COLUMN provenance;
