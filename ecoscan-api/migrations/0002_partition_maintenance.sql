-- Monthly range partitions + automatic partition provisioning helper for
-- high-volume banking scan ingestion (100k+ scans/day, millions of findings).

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

-- Default safety partitions prevent out-of-range inserts during clock skew or backfill imports
CREATE TABLE IF NOT EXISTS scans_default PARTITION OF scans DEFAULT;
CREATE TABLE IF NOT EXISTS scan_findings_default PARTITION OF scan_findings DEFAULT;
CREATE TABLE IF NOT EXISTS telemetry_samples_default PARTITION OF telemetry_samples DEFAULT;
CREATE TABLE IF NOT EXISTS audit_events_default PARTITION OF audit_events DEFAULT;
