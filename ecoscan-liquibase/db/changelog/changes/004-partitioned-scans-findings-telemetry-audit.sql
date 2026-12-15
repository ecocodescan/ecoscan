--liquibase formatted sql

--changeset ecoscan:004-partitioned-tables labels:schema,partitions splitStatements:false
--comment: Monthly range-partitioned tables for scans, findings, telemetry samples, and audit events plus automatic partition provisioning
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

CREATE OR REPLACE FUNCTION ensure_monthly_partitions(months_ahead INTEGER DEFAULT 6)
RETURNS VOID AS $$
DECLARE
    m INTEGER;
    start_ts TIMESTAMPTZ;
    end_ts TIMESTAMPTZ;
    suffix TEXT;
BEGIN
    FOR m IN -1..GREATEST(months_ahead, 1) LOOP
        start_ts := date_trunc('month', NOW()) + make_interval(months => m);
        end_ts := start_ts + INTERVAL '1 month';
        suffix := to_char(start_ts AT TIME ZONE 'UTC', 'YYYY_MM');

        EXECUTE format(
            'CREATE TABLE IF NOT EXISTS scans_%s PARTITION OF scans FOR VALUES FROM (%L) TO (%L)',
            suffix, start_ts, end_ts
        );
        EXECUTE format(
            'CREATE TABLE IF NOT EXISTS scan_findings_%s PARTITION OF scan_findings FOR VALUES FROM (%L) TO (%L)',
            suffix, start_ts, end_ts
        );
        EXECUTE format(
            'CREATE TABLE IF NOT EXISTS telemetry_samples_%s PARTITION OF telemetry_samples FOR VALUES FROM (%L) TO (%L)',
            suffix, start_ts, end_ts
        );
        EXECUTE format(
            'CREATE TABLE IF NOT EXISTS audit_events_%s PARTITION OF audit_events FOR VALUES FROM (%L) TO (%L)',
            suffix, start_ts, end_ts
        );
    END LOOP;
END;
$$ LANGUAGE plpgsql;

SELECT ensure_monthly_partitions(6);

CREATE TABLE IF NOT EXISTS scans_default PARTITION OF scans DEFAULT;
CREATE TABLE IF NOT EXISTS scan_findings_default PARTITION OF scan_findings DEFAULT;
CREATE TABLE IF NOT EXISTS telemetry_samples_default PARTITION OF telemetry_samples DEFAULT;
CREATE TABLE IF NOT EXISTS audit_events_default PARTITION OF audit_events DEFAULT;
--rollback DROP TABLE IF EXISTS audit_events; DROP TABLE IF EXISTS telemetry_samples; DROP TABLE IF EXISTS scan_findings; DROP TABLE IF EXISTS scan_idempotency; DROP TABLE IF EXISTS scans; DROP FUNCTION IF EXISTS ensure_monthly_partitions;
