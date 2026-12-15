--liquibase formatted sql
--changeset ecoscan:007-utc-partitions
-- Give scheduled jobs the same month boundaries as the UTC daily metrics.
ALTER FUNCTION ensure_monthly_partitions(integer) SET timezone = 'UTC';
--rollback ALTER FUNCTION ensure_monthly_partitions(integer) RESET timezone;
