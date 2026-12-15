-- Retention preview only. Count old receipts including those still visible as current.
BEGIN READ ONLY;
SET LOCAL TIME ZONE 'UTC';
SELECT count(*) AS scans_over_400_days,
       count(*) FILTER (WHERE r.latest_scan_id=s.id) AS still_current
FROM scans s JOIN repositories r ON r.id=s.repo_id AND r.org_id=s.org_id
WHERE s.recorded_at < now()-interval '400 days';
SELECT count(*) AS audit_events_over_400_days FROM audit_events WHERE created_at < now()-interval '400 days';
SELECT count(*) AS jobs_over_30_days FROM scan_jobs WHERE finished_at < now()-interval '30 days';
SELECT count(*) AS expired_codes FROM password_recovery WHERE expires_at <= now();
DO $$
DECLARE parent text; m integer; child text;
BEGIN
 FOREACH parent IN ARRAY ARRAY['scans','scan_findings','telemetry_samples','audit_events'] LOOP
  FOR m IN 0..6 LOOP
    child:=parent||'_'||to_char(now()+make_interval(months=>m),'YYYY_MM');
    IF NOT EXISTS (SELECT FROM pg_inherits WHERE inhparent=parent::regclass AND inhrelid=to_regclass(child)) THEN
      RAISE EXCEPTION 'Missing monthly partition %',child;
    END IF;
  END LOOP;
 END LOOP;
END $$;
COMMIT;
