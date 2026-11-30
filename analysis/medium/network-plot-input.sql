-- Pass campaign=<UUID> and runs=<comma-separated accepted UUIDs> from full-keys.sql.
-- Use the complete list for both phases, or just the accepted IDs for one phase.
BEGIN TRANSACTION READ ONLY;

WITH manifest AS (
  SELECT parameters->'campaign_manifest' AS data
  FROM release.bench_condition WHERE condition_id=:'campaign'::uuid
), runs AS (
  SELECT r.*, c.parameters
  FROM release.bench_run r JOIN release.bench_condition c USING(condition_id)
  WHERE r.run_id=ANY(string_to_array(:'runs', ',')::uuid[])
    AND c.parameters->>'medium_id'=:'campaign'
    AND r.variant='metrics' AND r.experiment IN ('firewall','just_drop','just_tx')
), evidence AS (
  SELECT r.experiment, r.mode, r.variant, r.run_id, r.repeat_no,
    jsonb_build_object('pps', (r.parameters->>'pps')::int) AS condition,
    convert_from(a.original_bytes,'UTF8')::jsonb->'result' AS result
  FROM runs r
  JOIN release.bench_run_artifact l ON l.run_id=r.run_id AND l.role='network_observation'
  JOIN release.bench_artifact a ON a.artifact_id=l.artifact_id
)
SELECT jsonb_build_object(
  'volume', m.data->>'volume', 'stage', 'campaign', 'campaign', :'campaign',
  'modes', jsonb_build_array('hal','aot','jit','rbpf'),
  'rates', CASE WHEN m.data->>'volume'='all'
    THEN '[400,600,800,1000,1200,1400,1600,2000,2400,2800,3200,3600,4000]'::jsonb
    ELSE '[400,1400,4000]'::jsonb END,
  'send_s', CASE WHEN m.data->>'volume'='all' THEN 30 ELSE 5 END,
  'observe_s', CASE WHEN m.data->>'volume'='all' THEN 1 ELSE 0.25 END,
  'accepted_run_ids', (SELECT jsonb_object_agg(concat_ws('/',experiment,mode,condition->>'pps',repeat_no),run_id)
    FROM evidence),
  'attempts', (SELECT jsonb_agg(to_jsonb(e) ORDER BY experiment,mode,condition,repeat_no) FROM evidence e)
)
FROM manifest m;

ROLLBACK;
