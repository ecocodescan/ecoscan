--liquibase formatted sql
--changeset ecoscan:005-provenance-and-rollups splitStatements:false
CREATE TABLE registration_invites (
    token_hash TEXT PRIMARY KEY CHECK (length(token_hash) = 64),
    org_slug TEXT NOT NULL,
    email_lower TEXT NOT NULL,
    role TEXT NOT NULL CHECK (role IN ('org_admin','developer','team_lead','security_auditor')),
    expires_at TIMESTAMPTZ NOT NULL
);
ALTER TABLE scan_idempotency ADD COLUMN request_hash TEXT;
ALTER TABLE scans ADD COLUMN carbon_model JSONB, ADD COLUMN methodology_version TEXT;
CREATE INDEX scans_org_time_id ON scans (org_id, recorded_at DESC, id DESC);
ALTER TABLE repositories ADD COLUMN carbon_model JSONB, ADD COLUMN methodology_version TEXT,
    ALTER COLUMN score SET DEFAULT 0, ALTER COLUMN grade SET DEFAULT 'N/A',
    ALTER COLUMN gate SET DEFAULT 'PENDING', ALTER COLUMN total_energy_kwh SET DEFAULT 0,
    ALTER COLUMN avoidable_waste_kwh SET DEFAULT 0, ALTER COLUMN waste_cost_usd SET DEFAULT 0,
    ALTER COLUMN co2_kg_yr SET DEFAULT 0, ALTER COLUMN sci_g_per_1k_req SET DEFAULT 0,
    ALTER COLUMN sqale_edr_pct SET DEFAULT 0;
ALTER TABLE teams ALTER COLUMN score SET DEFAULT 0, ALTER COLUMN grade SET DEFAULT 'N/A',
    ALTER COLUMN gate SET DEFAULT 'PENDING';
UPDATE repositories SET score=0, grade='N/A', gate='PENDING', total_energy_kwh=0,
    avoidable_waste_kwh=0, waste_cost_usd=0, co2_kg_yr=0, sci_g_per_1k_req=0,
    sqale_edr_pct=0, real_world_impact_json='{}', quality_gate_policy_json='{}',
    scan_comparison_json='{}' WHERE latest_scan_id IS NULL;
-- Previous series were generated. Start with observed history.
UPDATE repositories SET trends_json='{}';
CREATE TABLE rollup_jobs (
    id BIGINT GENERATED ALWAYS AS IDENTITY PRIMARY KEY,
    org_id BIGINT NOT NULL REFERENCES organizations(id) ON DELETE CASCADE,
    team_id BIGINT NOT NULL REFERENCES teams(id) ON DELETE CASCADE,
    queued_at TIMESTAMPTZ NOT NULL DEFAULT clock_timestamp()
);
INSERT INTO rollup_jobs (org_id, team_id) SELECT org_id, id FROM teams;
CREATE TABLE daily_metrics (
    scope TEXT NOT NULL CHECK (scope IN ('repo','team','org')),
    entity_id BIGINT NOT NULL,
    day DATE NOT NULL DEFAULT (CURRENT_TIMESTAMP AT TIME ZONE 'UTC')::date,
    score DOUBLE PRECISION NOT NULL,
    energy DOUBLE PRECISION NOT NULL,
    co2 DOUBLE PRECISION NOT NULL,
    sci DOUBLE PRECISION NOT NULL,
    PRIMARY KEY (scope, entity_id, day)
);
--rollback DROP TABLE daily_metrics, rollup_jobs, registration_invites; DROP INDEX scans_org_time_id; ALTER TABLE scans DROP COLUMN carbon_model, DROP COLUMN methodology_version; ALTER TABLE repositories DROP COLUMN carbon_model, DROP COLUMN methodology_version; ALTER TABLE scan_idempotency DROP COLUMN request_hash;
