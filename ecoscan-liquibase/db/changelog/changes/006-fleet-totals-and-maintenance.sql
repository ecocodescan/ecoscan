--liquibase formatted sql
--changeset ecoscan:006-fleet-totals splitStatements:false
ALTER TABLE teams ALTER COLUMN avoidable_waste_kwh TYPE BIGINT,
                  ALTER COLUMN waste_cost_usd TYPE BIGINT;
CREATE INDEX idempotency_age ON scan_idempotency (created_at);
CREATE INDEX rollup_age ON rollup_jobs (queued_at);
--rollback DROP INDEX rollup_age; DROP INDEX idempotency_age; ALTER TABLE teams ALTER COLUMN avoidable_waste_kwh TYPE INTEGER, ALTER COLUMN waste_cost_usd TYPE INTEGER;
