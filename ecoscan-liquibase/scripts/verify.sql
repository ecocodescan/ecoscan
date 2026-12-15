\set ON_ERROR_STOP on
-- Exercise partition creation without retaining any test changes.
BEGIN;
SET LOCAL TIME ZONE 'Asia/Kolkata';
SET LOCAL lock_timeout = '5s';
SET LOCAL client_min_messages = warning;
SELECT ensure_monthly_partitions(7);
SELECT ensure_monthly_partitions(7);
SELECT prune_operational_data(1);
DO $$
DECLARE
    parent text;
    child regclass;
    expected timestamptz := date_trunc('month', now() AT TIME ZONE 'UTC') AT TIME ZONE 'UTC';
    bounds text;
BEGIN
    SET LOCAL TIME ZONE 'UTC';
    IF NOT EXISTS (SELECT FROM databasechangelog WHERE id = '009-federation-and-maintenance') THEN
        RAISE EXCEPTION 'Missing partition migration';
    END IF;
    FOREACH parent IN ARRAY ARRAY['scans','scan_findings','telemetry_samples','audit_events'] LOOP
        FOR m IN 0..7 LOOP
            child := to_regclass(parent || '_' || to_char(expected + make_interval(months => m), 'YYYY_MM'));
            SELECT pg_get_expr(c.relpartbound,c.oid) INTO bounds FROM pg_class c
            JOIN pg_inherits i ON c.oid=i.inhrelid
            WHERE c.oid=child AND i.inhparent=parent::regclass;
            IF bounds IS DISTINCT FROM format('FOR VALUES FROM (%L) TO (%L)',
                expected + make_interval(months => m), expected + make_interval(months => m+1)) THEN
                RAISE EXCEPTION 'Incorrect partition for % at month %, bounds %', parent, m, bounds;
            END IF;
        END LOOP;
    END LOOP;
END $$;
ROLLBACK;
