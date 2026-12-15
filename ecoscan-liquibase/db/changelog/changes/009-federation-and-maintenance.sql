--liquibase formatted sql
--changeset ecoscan:009-federation-and-maintenance splitStatements:false
CREATE TABLE federated_subjects (
    issuer text NOT NULL, subject text NOT NULL,
    user_id uuid NOT NULL REFERENCES users ON DELETE CASCADE,
    PRIMARY KEY(issuer,subject)
);
ALTER TABLE repositories ADD COLUMN latest_observed_at timestamptz;
UPDATE repositories r SET latest_observed_at=coalesce(s.observed_at,s.recorded_at)
 FROM scans s WHERE s.org_id=r.org_id AND s.repo_id=r.id AND s.id=r.latest_scan_id;
CREATE INDEX repo_freshness ON repositories(org_id,latest_observed_at,id);
CREATE INDEX jobs_completed ON scan_jobs(finished_at) WHERE finished_at IS NOT NULL;
CREATE INDEX daily_age ON daily_metrics(day);
CREATE INDEX scans_identity ON scans(org_id,id);

-- Backfill only current default-branch findings. Historical states cannot be inferred.
INSERT INTO finding_state(org_id,repo_id,fingerprint,rule_id,severity,location,first_seen,last_seen)
SELECT DISTINCT ON (r.id,f.fingerprint) r.org_id,r.id,f.fingerprint,f.rule_id,f.severity,f.location,r.latest_observed_at,r.latest_observed_at
FROM repositories r JOIN scans s ON s.org_id=r.org_id AND s.repo_id=r.id AND s.id=r.latest_scan_id
JOIN scan_findings f ON f.org_id=r.org_id AND f.scan_uuid=s.scan_uuid
ORDER BY r.id,f.fingerprint,f.id ON CONFLICT DO NOTHING;

CREATE FUNCTION prune_operational_data(batch_size integer DEFAULT 10000)
RETURNS integer LANGUAGE plpgsql SET timezone='UTC' AS $$
DECLARE n integer; total integer := 0;
BEGIN
 IF batch_size IS NULL OR batch_size NOT BETWEEN 1 AND 50000 THEN RAISE EXCEPTION 'Invalid batch size'; END IF;
 DELETE FROM scan_jobs WHERE id IN (SELECT id FROM scan_jobs WHERE finished_at<now()-interval '30 days' ORDER BY finished_at LIMIT batch_size FOR UPDATE SKIP LOCKED);
 GET DIAGNOSTICS n=ROW_COUNT; total:=n;
 DELETE FROM daily_metrics WHERE (scope,entity_id,day) IN
 (SELECT scope,entity_id,day FROM daily_metrics WHERE day < current_date-400 ORDER BY day LIMIT batch_size FOR UPDATE SKIP LOCKED);
 GET DIAGNOSTICS n=ROW_COUNT;
 RETURN total+n;
END $$;
--rollback DROP FUNCTION prune_operational_data(integer); DROP INDEX scans_identity,daily_age,jobs_completed,repo_freshness; ALTER TABLE repositories DROP COLUMN latest_observed_at; DROP TABLE federated_subjects;
