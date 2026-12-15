-- EcoScan Enterprise Sustainability Backend — PostgreSQL 17 Schema
-- Designed for 1,000+ teams, 10,000+ repositories/services, 100,000+ users,
-- and 100,000+ scans/day on Google Cloud SQL for PostgreSQL 17.

CREATE EXTENSION IF NOT EXISTS pgcrypto;

-- ============================================================================
-- 1. Multi-Tenant Organizations & Pre-Aggregated Overview Rollups
-- ============================================================================

CREATE TABLE IF NOT EXISTS organizations (
    id                  BIGSERIAL PRIMARY KEY,
    slug                TEXT NOT NULL UNIQUE,
    name                TEXT NOT NULL,
    industry            TEXT NOT NULL DEFAULT 'Financial Services',
    default_gcp_region  TEXT NOT NULL DEFAULT 'europe-west2',
    tier                TEXT NOT NULL DEFAULT 'enterprise',
    created_at          TIMESTAMPTZ NOT NULL DEFAULT NOW(),
    updated_at          TIMESTAMPTZ NOT NULL DEFAULT NOW()
);

CREATE TABLE IF NOT EXISTS org_overview_rollups (
    org_id                  BIGINT PRIMARY KEY REFERENCES organizations(id) ON DELETE CASCADE,
    organization_name       TEXT NOT NULL,
    eco_score               DOUBLE PRECISION NOT NULL DEFAULT 100.0,
    grade                   TEXT NOT NULL DEFAULT 'A',
    avoidable_waste_kwh     BIGINT NOT NULL DEFAULT 0,
    waste_cost_usd          BIGINT NOT NULL DEFAULT 0,
    co2_emissions_kg_yr     BIGINT NOT NULL DEFAULT 0,
    sci_g_per_1k_req        DOUBLE PRECISION NOT NULL DEFAULT 0.0,
    teams_count             INTEGER NOT NULL DEFAULT 0,
    repos_count             INTEGER NOT NULL DEFAULT 0,
    passed_gates_count      INTEGER NOT NULL DEFAULT 0,
    quality_gate_pass_rate  DOUBLE PRECISION NOT NULL DEFAULT 100.0,
    critical_count          INTEGER NOT NULL DEFAULT 0,
    high_count              INTEGER NOT NULL DEFAULT 0,
    medium_count            INTEGER NOT NULL DEFAULT 0,
    low_count               INTEGER NOT NULL DEFAULT 0,
    total_issues            INTEGER NOT NULL DEFAULT 0,
    real_world_impact_json  JSONB NOT NULL DEFAULT '{}'::jsonb,
    trends_json             JSONB NOT NULL DEFAULT '{}'::jsonb,
    updated_at              TIMESTAMPTZ NOT NULL DEFAULT NOW()
);

-- ============================================================================
-- 2. Enterprise Users & RBAC Identity (100,000+ Banking Users + GCP IAP/OIDC)
-- ============================================================================

CREATE TABLE IF NOT EXISTS users (
    id                  UUID PRIMARY KEY DEFAULT gen_random_uuid(),
    org_id              BIGINT NOT NULL REFERENCES organizations(id) ON DELETE CASCADE,
    email               TEXT NOT NULL,
    email_lower         TEXT GENERATED ALWAYS AS (lower(email)) STORED,
    full_name           TEXT NOT NULL,
    initials            TEXT NOT NULL,
    role                TEXT NOT NULL DEFAULT 'Developer',
    rbac_role           TEXT NOT NULL DEFAULT 'developer',
    password_hash       TEXT NOT NULL,
    gcp_iap_subject     TEXT,
    is_active           BOOLEAN NOT NULL DEFAULT TRUE,
    last_login_at       TIMESTAMPTZ,
    created_at          TIMESTAMPTZ NOT NULL DEFAULT NOW(),
    updated_at          TIMESTAMPTZ NOT NULL DEFAULT NOW(),
    CONSTRAINT uq_users_email_lower UNIQUE (email_lower)
);

CREATE INDEX IF NOT EXISTS idx_users_org_role ON users (org_id, rbac_role);
CREATE INDEX IF NOT EXISTS idx_users_iap_subject ON users (gcp_iap_subject) WHERE gcp_iap_subject IS NOT NULL;

CREATE TABLE IF NOT EXISTS api_keys (
    id                  UUID PRIMARY KEY DEFAULT gen_random_uuid(),
    org_id              BIGINT NOT NULL REFERENCES organizations(id) ON DELETE CASCADE,
    name                TEXT NOT NULL,
    key_prefix          TEXT NOT NULL,
    key_sha256          TEXT NOT NULL UNIQUE,
    scopes              TEXT[] NOT NULL DEFAULT ARRAY['scans:write', 'telemetry:read'],
    is_active           BOOLEAN NOT NULL DEFAULT TRUE,
    expires_at          TIMESTAMPTZ,
    created_at          TIMESTAMPTZ NOT NULL DEFAULT NOW()
);

CREATE INDEX IF NOT EXISTS idx_api_keys_org_active ON api_keys (org_id, is_active);

-- ============================================================================
-- 3. Engineering Teams & Team Members (1,000+ Teams)
-- ============================================================================

CREATE TABLE IF NOT EXISTS teams (
    id                      BIGSERIAL PRIMARY KEY,
    org_id                  BIGINT NOT NULL REFERENCES organizations(id) ON DELETE CASCADE,
    slug                    TEXT NOT NULL,
    name                    TEXT NOT NULL,
    name_lower              TEXT GENERATED ALWAYS AS (lower(name)) STORED,
    lead_name               TEXT NOT NULL,
    business_unit           TEXT NOT NULL DEFAULT 'Core Engineering',
    confluence_url          TEXT NOT NULL DEFAULT '',
    languages_json          JSONB NOT NULL DEFAULT '[]'::jsonb,
    members_count           INTEGER NOT NULL DEFAULT 0,
    repos_count             INTEGER NOT NULL DEFAULT 0,
    score                   DOUBLE PRECISION NOT NULL DEFAULT 86.4,
    grade                   TEXT NOT NULL DEFAULT 'A',
    gate                    TEXT NOT NULL DEFAULT 'PASSED',
    avoidable_waste_kwh     INTEGER NOT NULL DEFAULT 0,
    waste_cost_usd          INTEGER NOT NULL DEFAULT 0,
    co2_saved_kg_yr         INTEGER NOT NULL DEFAULT 0,
    co2_emissions_kg_yr     DOUBLE PRECISION NOT NULL DEFAULT 0.0,
    sci_g_per_1k_req        DOUBLE PRECISION NOT NULL DEFAULT 0.0,
    sqale_edr_pct           DOUBLE PRECISION NOT NULL DEFAULT 0.0,
    critical_count          INTEGER NOT NULL DEFAULT 0,
    high_count              INTEGER NOT NULL DEFAULT 0,
    medium_count            INTEGER NOT NULL DEFAULT 0,
    low_count               INTEGER NOT NULL DEFAULT 0,
    total_issues            INTEGER NOT NULL DEFAULT 0,
    trends_json             JSONB NOT NULL DEFAULT '{}'::jsonb,
    real_world_impact_json  JSONB NOT NULL DEFAULT '{}'::jsonb,
    created_at              TIMESTAMPTZ NOT NULL DEFAULT NOW(),
    updated_at              TIMESTAMPTZ NOT NULL DEFAULT NOW(),
    CONSTRAINT uq_teams_org_slug UNIQUE (org_id, slug),
    CONSTRAINT uq_teams_org_name_lower UNIQUE (org_id, name_lower)
);

CREATE INDEX IF NOT EXISTS idx_teams_org_score_desc ON teams (org_id, score DESC, id ASC);
CREATE INDEX IF NOT EXISTS idx_teams_org_waste_asc ON teams (org_id, avoidable_waste_kwh ASC, id ASC);
CREATE INDEX IF NOT EXISTS idx_teams_org_gate_score ON teams (org_id, gate, score DESC);

CREATE TABLE IF NOT EXISTS team_members (
    id              BIGSERIAL PRIMARY KEY,
    org_id          BIGINT NOT NULL REFERENCES organizations(id) ON DELETE CASCADE,
    team_id         BIGINT NOT NULL REFERENCES teams(id) ON DELETE CASCADE,
    user_id         UUID REFERENCES users(id) ON DELETE SET NULL,
    member_key      TEXT NOT NULL,
    name            TEXT NOT NULL,
    email           TEXT NOT NULL,
    role            TEXT NOT NULL,
    created_at      TIMESTAMPTZ NOT NULL DEFAULT NOW(),
    CONSTRAINT uq_team_member_key UNIQUE (team_id, member_key)
);

CREATE INDEX IF NOT EXISTS idx_team_members_team ON team_members (team_id);

-- ============================================================================
-- 4. Tracked Service Repositories (10,000+ Repos / Microservices)
-- ============================================================================

CREATE TABLE IF NOT EXISTS repositories (
    id                          BIGSERIAL PRIMARY KEY,
    org_id                      BIGINT NOT NULL REFERENCES organizations(id) ON DELETE CASCADE,
    team_id                     BIGINT NOT NULL REFERENCES teams(id) ON DELETE CASCADE,
    public_id                   TEXT NOT NULL,
    name                        TEXT NOT NULL,
    name_lower                  TEXT GENERATED ALWAYS AS (lower(name)) STORED,
    url                         TEXT NOT NULL,
    language                    TEXT NOT NULL,
    secondary_language          TEXT NOT NULL DEFAULT 'SQL',
    repo_type                   TEXT NOT NULL DEFAULT 'Single Repo',
    default_branch              TEXT NOT NULL DEFAULT 'main',
    cloud_provider              TEXT NOT NULL DEFAULT 'gcp',
    cloud_region                TEXT NOT NULL DEFAULT 'europe-west2 (London)',
    pue                         DOUBLE PRECISION NOT NULL DEFAULT 1.09,
    latest_scan_id              BIGINT,
    score                       DOUBLE PRECISION NOT NULL DEFAULT 85.4,
    grade                       TEXT NOT NULL DEFAULT 'A',
    gate                        TEXT NOT NULL DEFAULT 'PASSED',
    total_energy_kwh            INTEGER NOT NULL DEFAULT 1320,
    avoidable_waste_kwh         INTEGER NOT NULL DEFAULT 44,
    waste_cost_usd              INTEGER NOT NULL DEFAULT 6,
    co2_kg_yr                   DOUBLE PRECISION NOT NULL DEFAULT 88.4,
    sci_g_per_1k_req            DOUBLE PRECISION NOT NULL DEFAULT 0.96,
    sqale_edr_pct               DOUBLE PRECISION NOT NULL DEFAULT 2.2,
    open_issues                 INTEGER NOT NULL DEFAULT 0,
    critical_count              INTEGER NOT NULL DEFAULT 0,
    high_count                  INTEGER NOT NULL DEFAULT 0,
    medium_count                INTEGER NOT NULL DEFAULT 0,
    low_count                   INTEGER NOT NULL DEFAULT 0,
    trends_json                 JSONB NOT NULL DEFAULT '{}'::jsonb,
    real_world_impact_json      JSONB NOT NULL DEFAULT '{}'::jsonb,
    quality_gate_policy_json    JSONB NOT NULL DEFAULT '{}'::jsonb,
    scan_comparison_json        JSONB NOT NULL DEFAULT '{}'::jsonb,
    top_offending_files_json    JSONB NOT NULL DEFAULT '[]'::jsonb,
    top_offending_rules_json    JSONB NOT NULL DEFAULT '[]'::jsonb,
    latest_findings_json        JSONB NOT NULL DEFAULT '[]'::jsonb,
    created_at                  TIMESTAMPTZ NOT NULL DEFAULT NOW(),
    updated_at                  TIMESTAMPTZ NOT NULL DEFAULT NOW(),
    CONSTRAINT uq_repositories_org_name_lower UNIQUE (org_id, name_lower)
);

CREATE INDEX IF NOT EXISTS idx_repos_org_score_desc ON repositories (org_id, score DESC, id ASC);
CREATE INDEX IF NOT EXISTS idx_repos_org_team ON repositories (org_id, team_id, score DESC);
CREATE INDEX IF NOT EXISTS idx_repos_org_lang_score ON repositories (org_id, language, score DESC);
CREATE INDEX IF NOT EXISTS idx_repos_org_gate ON repositories (org_id, gate);

-- ============================================================================
-- 5. Time-Partitioned Scan History, Findings, Telemetry & Audit Tables
-- ============================================================================

CREATE TABLE IF NOT EXISTS scans (
    id                      BIGINT GENERATED ALWAYS AS IDENTITY,
    scan_uuid               UUID NOT NULL,
    org_id                  BIGINT NOT NULL,
    team_id                 BIGINT NOT NULL,
    repo_id                 BIGINT NOT NULL,
    idempotency_key         TEXT,
    ecoscan_version         TEXT NOT NULL DEFAULT '0.1.0',
    git_branch              TEXT NOT NULL DEFAULT 'main',
    git_commit              TEXT,
    gcp_region              TEXT NOT NULL DEFAULT 'europe-west2',
    gcp_machine_type        TEXT,
    pue                     DOUBLE PRECISION NOT NULL DEFAULT 1.09,
    duration_ms             BIGINT NOT NULL DEFAULT 0,
    files_scanned           INTEGER NOT NULL DEFAULT 0,
    lines_scanned           INTEGER NOT NULL DEFAULT 0,
    eco_score               DOUBLE PRECISION NOT NULL,
    eco_grade               TEXT NOT NULL,
    gate                    TEXT NOT NULL,
    sqale_edr_pct           DOUBLE PRECISION NOT NULL DEFAULT 0.0,
    total_energy_kwh        INTEGER NOT NULL DEFAULT 0,
    avoidable_waste_kwh     INTEGER NOT NULL DEFAULT 0,
    waste_cost_usd          INTEGER NOT NULL DEFAULT 0,
    co2_kg_yr               DOUBLE PRECISION NOT NULL DEFAULT 0.0,
    sci_g_per_1k_req        DOUBLE PRECISION NOT NULL DEFAULT 0.0,
    critical_count          INTEGER NOT NULL DEFAULT 0,
    high_count              INTEGER NOT NULL DEFAULT 0,
    medium_count            INTEGER NOT NULL DEFAULT 0,
    low_count               INTEGER NOT NULL DEFAULT 0,
    total_issues            INTEGER NOT NULL DEFAULT 0,
    quality_gate_policy     JSONB NOT NULL DEFAULT '{}'::jsonb,
    scan_comparison         JSONB NOT NULL DEFAULT '{}'::jsonb,
    recorded_at             TIMESTAMPTZ NOT NULL DEFAULT NOW(),
    PRIMARY KEY (id, recorded_at)
) PARTITION BY RANGE (recorded_at);

CREATE INDEX IF NOT EXISTS idx_scans_org_repo_time ON scans (org_id, repo_id, recorded_at DESC, id DESC);
CREATE INDEX IF NOT EXISTS idx_scans_org_team_time ON scans (org_id, team_id, recorded_at DESC);
CREATE INDEX IF NOT EXISTS idx_scans_uuid ON scans (scan_uuid);

CREATE TABLE IF NOT EXISTS scan_idempotency (
    org_id          BIGINT NOT NULL,
    idempotency_key TEXT NOT NULL,
    scan_uuid       UUID NOT NULL,
    response_json   JSONB NOT NULL,
    created_at      TIMESTAMPTZ NOT NULL DEFAULT NOW(),
    PRIMARY KEY (org_id, idempotency_key)
);

CREATE TABLE IF NOT EXISTS scan_findings (
    id                  BIGINT GENERATED ALWAYS AS IDENTITY,
    scan_uuid           UUID NOT NULL,
    org_id              BIGINT NOT NULL,
    repo_id             BIGINT NOT NULL,
    fingerprint         TEXT NOT NULL,
    severity            TEXT NOT NULL,
    rule_id             TEXT NOT NULL,
    rule_name           TEXT NOT NULL,
    file_path           TEXT NOT NULL,
    line_number         INTEGER NOT NULL DEFAULT 1,
    column_number       INTEGER NOT NULL DEFAULT 1,
    location            TEXT NOT NULL,
    suggested_fix       TEXT NOT NULL,
    energy_impact_kwh   DOUBLE PRECISION NOT NULL DEFAULT 0.0,
    recorded_at         TIMESTAMPTZ NOT NULL DEFAULT NOW(),
    PRIMARY KEY (id, recorded_at)
) PARTITION BY RANGE (recorded_at);

CREATE INDEX IF NOT EXISTS idx_findings_scan_uuid ON scan_findings (scan_uuid, severity);
CREATE INDEX IF NOT EXISTS idx_findings_org_repo_rule ON scan_findings (org_id, repo_id, rule_id);

CREATE TABLE IF NOT EXISTS telemetry_samples (
    id                      BIGINT GENERATED ALWAYS AS IDENTITY,
    org_id                  BIGINT NOT NULL,
    repo_id                 BIGINT NOT NULL,
    scan_uuid               UUID,
    provider                TEXT NOT NULL,
    gcp_region              TEXT NOT NULL DEFAULT 'europe-west2',
    workload_name           TEXT,
    cpu_watts               DOUBLE PRECISION,
    ram_watts               DOUBLE PRECISION,
    gpu_watts               DOUBLE PRECISION,
    total_kwh               DOUBLE PRECISION,
    carbon_intensity_g_kwh  DOUBLE PRECISION,
    measured_co2_g          DOUBLE PRECISION,
    metadata_json           JSONB NOT NULL DEFAULT '{}'::jsonb,
    recorded_at             TIMESTAMPTZ NOT NULL DEFAULT NOW(),
    PRIMARY KEY (id, recorded_at)
) PARTITION BY RANGE (recorded_at);

CREATE INDEX IF NOT EXISTS idx_telemetry_org_repo_time ON telemetry_samples (org_id, repo_id, recorded_at DESC);

CREATE TABLE IF NOT EXISTS audit_events (
    id              BIGINT GENERATED ALWAYS AS IDENTITY,
    org_id          BIGINT NOT NULL,
    actor_user_id   UUID,
    actor_email     TEXT NOT NULL,
    action          TEXT NOT NULL,
    resource_type   TEXT NOT NULL,
    resource_id     TEXT NOT NULL,
    request_id      TEXT NOT NULL,
    metadata_json   JSONB NOT NULL DEFAULT '{}'::jsonb,
    created_at      TIMESTAMPTZ NOT NULL DEFAULT NOW(),
    PRIMARY KEY (id, created_at)
) PARTITION BY RANGE (created_at);

CREATE INDEX IF NOT EXISTS idx_audit_org_time ON audit_events (org_id, created_at DESC, id DESC);
