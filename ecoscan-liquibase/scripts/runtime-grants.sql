-- Run after Liquibase as the owning role in a dedicated Ecoscan database.
-- Create the non-owner ecoscan_runtime role with SQL before the first migration.
BEGIN;
SET LOCAL search_path = public, pg_catalog;
-- The project administrator handles schema privileges during bootstrap.
REVOKE EXECUTE ON FUNCTION ensure_monthly_partitions(integer), prune_operational_data(integer) FROM PUBLIC;
GRANT SELECT, INSERT, UPDATE ON organizations, org_overview_rollups, users, user_sessions,
    api_keys, teams, repositories, daily_metrics, scan_jobs, finding_state,
    sustainability_settings, measurements TO ecoscan_runtime;
GRANT SELECT, INSERT, DELETE ON team_members TO ecoscan_runtime;
GRANT SELECT, INSERT, UPDATE, DELETE ON rollup_jobs TO ecoscan_runtime;
GRANT SELECT, INSERT ON scans, scan_idempotency, scan_findings, telemetry_samples, audit_events,
    finding_events TO ecoscan_runtime;
GRANT SELECT ON federated_subjects TO ecoscan_runtime;
GRANT SELECT, INSERT, DELETE ON registration_invites, password_recovery TO ecoscan_runtime;
GRANT USAGE ON SEQUENCE organizations_id_seq, teams_id_seq, team_members_id_seq,
    repositories_id_seq TO ecoscan_runtime;
COMMIT;
