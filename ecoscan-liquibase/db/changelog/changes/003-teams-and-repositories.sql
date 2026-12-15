--liquibase formatted sql

--changeset ecoscan:003-teams-and-repositories labels:schema,telemetry
--comment: Engineering teams (1,000+ scale) and tracked service repositories (10,000+ scale)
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
--rollback DROP TABLE IF EXISTS repositories; DROP TABLE IF EXISTS team_members; DROP TABLE IF EXISTS teams;
