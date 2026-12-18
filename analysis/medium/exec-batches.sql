-- Pass runs=<comma-separated UUIDs>. Include failed attempts to retain their evidence.
BEGIN TRANSACTION READ ONLY;

WITH attempt AS (
  SELECT r.*, c.parameters, c.protocol_version
  FROM release.bench_run r JOIN release.bench_condition c USING(condition_id)
  WHERE r.experiment='exec_bench' AND r.run_id=ANY(string_to_array(:'runs', ',')::uuid[])
), config AS (
  SELECT config_id, 'hal' AS mode, workload, profile_hash, work_param, samples_per_run
  FROM release.hal_exec_bench_config WHERE config_id IN (SELECT config_id FROM attempt)
  UNION ALL SELECT config_id, 'aot', workload, profile_hash, work_param, samples_per_run
  FROM release.aot_exec_bench_config WHERE config_id IN (SELECT config_id FROM attempt)
  UNION ALL SELECT config_id, 'jit', workload, profile_hash, work_param, samples_per_run
  FROM release.jit_exec_bench_config WHERE config_id IN (SELECT config_id FROM attempt)
  UNION ALL SELECT config_id, 'rbpf', workload, profile_hash, work_param, samples_per_run
  FROM release.rbpf_exec_bench_config WHERE config_id IN (SELECT config_id FROM attempt)
), batch AS (
  SELECT * FROM release.hal_exec_batch WHERE run_id IN (SELECT run_id FROM attempt)
  UNION ALL SELECT * FROM release.aot_exec_batch WHERE run_id IN (SELECT run_id FROM attempt)
  UNION ALL SELECT * FROM release.jit_exec_batch WHERE run_id IN (SELECT run_id FROM attempt)
  UNION ALL SELECT * FROM release.rbpf_exec_batch WHERE run_id IN (SELECT run_id FROM attempt)
), snapshot AS (
  SELECT * FROM release.hal_metric_snapshot WHERE run_id IN (SELECT run_id FROM attempt)
  UNION ALL SELECT * FROM release.aot_metric_snapshot WHERE run_id IN (SELECT run_id FROM attempt)
  UNION ALL SELECT * FROM release.jit_metric_snapshot WHERE run_id IN (SELECT run_id FROM attempt)
  UNION ALL SELECT * FROM release.rbpf_metric_snapshot WHERE run_id IN (SELECT run_id FROM attempt)
), window_bounds AS (
  SELECT b.run_id, jsonb_agg(jsonb_build_object(
    'epoch',b.epoch,'boot_id',b.boot_id,'clock_id',b.clock_id,
    'arm_tick',b.at_tick,'freeze_tick',f.at_tick
  ) ORDER BY b.epoch) AS windows
  FROM snapshot b JOIN snapshot f USING (run_id, epoch, boot_id, clock_id)
  WHERE b.phase='baseline' AND f.phase='final'
  GROUP BY b.run_id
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
  'protocol',r.protocol_version,'phase',r.phase,'variant',r.variant,'seed',r.seed,
  'config_id',r.config_id,'condition_id',r.condition_id,'config',to_jsonb(cfg)-'config_id',
  'hal_build',r.parameters->'hal_build',
  'deployment',r.parameters->'deployment','deployment_boot',r.parameters->'deployment_boot','plan_id',r.parameters->'exb2_plan_id','campaign_id',r.parameters->'medium_id',
  'resume_from_revision',r.parameters->>'exb2_resume_from_revision',
  'workload',r.parameters->>'workload','n',r.parameters->'n',
  'map_operation',r.parameters->>'map_operation',
  'sampling',r.parameters->>'sampling','retry_of',r.parameters->>'retry_of',
  'mode',r.mode,'repeat',r.repeat_no,'boot_id',r.boot_id,'status',r.status,'issues',r.issues,
  'dut_windows',coalesce(w.windows,'[]'::jsonb),
  'artifacts',a.data,'batches',coalesce((SELECT jsonb_agg(jsonb_build_object(
    'sample_index',b.sample_index,'clock_id',b.clock_id,'clock_hz',k.tick_hz,
    'tick_bits',k.tick_bits,'clock_boot',k.boot_id,
    'begin_tick',b.begin_tick,'end_tick',b.end_tick,'completed_rounds',b.completed_iterations,
    'return',b.execution_return,'status',b.status,'result',b.result,'digest',b.digest,
    'result_ok',b.result_ok,'qualified',b.qualified,
    'input_sha256',encode(sha256(b.input_bytes),'hex'),
    'expected_sha256',encode(sha256(b.expected_bytes),'hex'),
    'actual_sha256',encode(sha256(b.actual_bytes),'hex')
  ) ORDER BY b.sample_index) FROM batch b JOIN release.bench_clock k USING(run_id,clock_id)
    WHERE b.run_id=r.run_id), '[]'::jsonb)
)
FROM attempt r
LEFT JOIN artifacts a USING(run_id)
LEFT JOIN window_bounds w USING(run_id)
LEFT JOIN config cfg ON cfg.config_id=r.config_id AND cfg.mode=r.mode
ORDER BY r.plan_order,r.run_id;

ROLLBACK;
