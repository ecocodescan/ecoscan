BEGIN;
CREATE TEMP TABLE incoming(name text, language text, branch text) ON COMMIT DROP;
\copy incoming FROM STDIN WITH CSV
-- CSV
\.
CREATE TEMP TABLE destination ON COMMIT DROP AS
 SELECT o.id org_id,t.id team_id FROM organizations o JOIN teams t ON t.org_id=o.id
 WHERE o.slug=:'tenant' AND t.id=:'team'::bigint;
DO $$ BEGIN IF NOT EXISTS (SELECT FROM destination) THEN RAISE EXCEPTION 'Unknown team in tenant'; END IF; END $$;
WITH added AS (
 INSERT INTO repositories(org_id,team_id,public_id,name,url,language,secondary_language,default_branch,cloud_provider,cloud_region,pue)
 SELECT d.org_id,d.team_id,i.name,i.name,'https://github.com/'||i.name,i.language,'',i.branch,'unspecified','unspecified',1
 FROM incoming i CROSS JOIN destination d ON CONFLICT DO NOTHING RETURNING org_id,team_id,name
), queued AS (
 INSERT INTO rollup_jobs(org_id,team_id) SELECT DISTINCT org_id,team_id FROM added
)
INSERT INTO audit_events(org_id,actor_email,action,resource_type,resource_id,request_id,metadata_json)
 SELECT org_id,current_user,'github.discovered','repository',name,gen_random_uuid()::text,jsonb_build_object('teamId',team_id) FROM added;
COMMIT;
