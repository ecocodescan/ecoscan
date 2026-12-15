WITH eligible AS (
  SELECT id, name, score, sci_g_per_1k_req
  FROM teams WHERE org_id=$1 AND gate <> 'PENDING' AND grade <> 'N/A'
), fleet AS (
  SELECT team_id,
    100.0 * count(*) FILTER (WHERE latest_observed_at >= now()-interval '7 days') / count(*) AS coverage,
    bool_and(carbon_model IS NOT NULL) AS modeled
  FROM repositories WHERE org_id=$1 GROUP BY team_id
), resolved AS (
  SELECT r.team_id, count(*) AS fixes
  FROM finding_state f JOIN repositories r ON r.id=f.repo_id AND r.org_id=f.org_id
  WHERE $3='remediation' AND f.org_id=$1 AND f.resolved_at >= now()-make_interval(days=>$2)
  GROUP BY r.team_id
), scores AS (
  SELECT t.id,t.name,first_day.day AS start_day,last_day.day AS end_day,
    CASE $3
      WHEN 'coverage' THEN fleet.coverage
      WHEN 'remediation' THEN coalesce(resolved.fixes,0)
      WHEN 'sci' THEN CASE WHEN fleet.modeled THEN t.sci_g_per_1k_req END
      WHEN 'improvement' THEN CASE WHEN last_day.day>first_day.day THEN last_day.score-first_day.score END
      WHEN 'energy' THEN CASE WHEN last_day.day>first_day.day AND first_day.energy>0
        THEN 100*(first_day.energy-last_day.energy)/first_day.energy END
      WHEN 'carbon' THEN CASE WHEN last_day.day>first_day.day AND first_day.co2>0 AND fleet.modeled
        THEN 100*(first_day.co2-last_day.co2)/first_day.co2 END
      ELSE t.score
    END AS value
  FROM eligible t JOIN fleet ON fleet.team_id=t.id LEFT JOIN resolved ON resolved.team_id=t.id
  LEFT JOIN LATERAL (
    SELECT day,score,energy,co2 FROM daily_metrics
    WHERE scope='team' AND entity_id=t.id AND day>(now() AT TIME ZONE 'UTC')::date-$2::int
    ORDER BY day LIMIT 1
  ) first_day ON true
  LEFT JOIN LATERAL (
    SELECT day,score,energy,co2 FROM daily_metrics
    WHERE scope='team' AND entity_id=t.id AND day>(now() AT TIME ZONE 'UTC')::date-$2::int
    ORDER BY day DESC LIMIT 1
  ) last_day ON true
), ranked AS (
  SELECT *,rank() OVER(ORDER BY CASE WHEN $3='sci' THEN -value ELSE value END DESC) AS place
  FROM scores WHERE value IS NOT NULL
)
SELECT jsonb_build_object('id',id,'name',name,'value',value,'place',place,'start',start_day,'end',end_day)
FROM ranked ORDER BY place,id LIMIT 25
