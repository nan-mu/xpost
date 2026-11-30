-- Pass runs=<comma-separated UUIDs>. Include failed attempts to retain their evidence.
BEGIN TRANSACTION READ ONLY;

WITH attempt AS (
  SELECT r.*, c.parameters
  FROM release.bench_run r JOIN release.bench_condition c USING(condition_id)
  WHERE r.experiment='exec_bench' AND r.run_id=ANY(string_to_array(:'runs', ',')::uuid[])
), batch AS (
  SELECT * FROM release.hal_exec_batch WHERE run_id IN (SELECT run_id FROM attempt)
  UNION ALL SELECT * FROM release.aot_exec_batch WHERE run_id IN (SELECT run_id FROM attempt)
  UNION ALL SELECT * FROM release.jit_exec_batch WHERE run_id IN (SELECT run_id FROM attempt)
  UNION ALL SELECT * FROM release.rbpf_exec_batch WHERE run_id IN (SELECT run_id FROM attempt)
), artifacts AS (
  SELECT l.run_id, jsonb_object_agg(l.role, jsonb_build_object(
    'id',l.artifact_id,'sha256',a.sha256,'size',a.size_bytes,
    'value', CASE WHEN l.role IN ('exb2_transport_timing','exb2_unrecorded_replies')
      THEN convert_from(a.original_bytes,'UTF8')::jsonb END)) AS data
  FROM release.bench_run_artifact l JOIN release.bench_artifact a USING(artifact_id)
  WHERE l.run_id IN (SELECT run_id FROM attempt)
  GROUP BY l.run_id
)
SELECT jsonb_build_object(
  'run_id',r.run_id,'revision',r.xpost_commit,'release',r.libbpf_commit,
  'workload',r.parameters->>'workload','n',r.parameters->'n',
  'sampling',r.parameters->>'sampling','retry_of',r.parameters->>'retry_of',
  'mode',r.mode,'repeat',r.repeat_no,'boot_id',r.boot_id,'status',r.status,'issues',r.issues,
  'artifacts',a.data,'batches',coalesce((SELECT jsonb_agg(jsonb_build_object(
    'sample_index',b.sample_index,'clock_hz',k.tick_hz,'tick_bits',k.tick_bits,
    'begin_tick',b.begin_tick,'end_tick',b.end_tick,'completed_rounds',b.completed_iterations,
    'return',b.execution_return,'status',b.status,'qualified',b.qualified,
    'input_sha256',encode(sha256(b.input_bytes),'hex'),
    'expected_sha256',encode(sha256(b.expected_bytes),'hex'),
    'actual_sha256',encode(sha256(b.actual_bytes),'hex')
  ) ORDER BY b.sample_index) FROM batch b JOIN release.bench_clock k USING(run_id,clock_id)
    WHERE b.run_id=r.run_id), '[]'::jsonb)
)
FROM attempt r LEFT JOIN artifacts a USING(run_id)
ORDER BY r.plan_order,r.run_id;

ROLLBACK;
