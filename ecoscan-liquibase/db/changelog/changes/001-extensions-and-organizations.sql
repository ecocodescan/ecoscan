--liquibase formatted sql

--changeset ecoscan:001-extensions-and-organizations labels:schema,core
--comment: Enable pgcrypto extension and multi-tenant organizations + O(1) overview rollup tables (zero dummy rows)
CREATE EXTENSION IF NOT EXISTS pgcrypto;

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
--rollback DROP TABLE IF EXISTS org_overview_rollups; DROP TABLE IF EXISTS organizations;
