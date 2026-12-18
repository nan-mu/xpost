-- Supply suite=medium|hal-full|xpost-full, revision=<runner SHA>, and runs=<comma-separated UUIDs>.
-- For xpost-full, also supply plan_id=<campaign plan UUID>.
-- For a resumed plan, supply revision=<original SHA> and resume_revision=<resume runner SHA>.
-- Use the terminal run IDs from this sweep. Include retained failed attempts in runs.
\if :{?plan_id}
\else
  \set plan_id ''
\endif
\if :{?resume_revision}
\else
  \set resume_revision ''
\endif
-- Set map_workloads=map_array,map_hash (or one name) for standalone map plans.
\if :{?map_workloads}
\else
  \set map_workloads ''
\endif
BEGIN TRANSACTION READ ONLY;

WITH
selection AS (
  SELECT :'suite' AS suite, :'revision' AS revision, NULLIF(:'resume_revision','') AS resume_revision,
    string_to_array(:'runs', ',')::uuid[] AS ids,
    (CASE WHEN :'suite'='xpost-full' THEN :'plan_id' END)::uuid AS plan_id,
    CASE WHEN :'suite'='medium' THEN 2 ELSE 5 END AS repeats,
    CASE WHEN :'suite'='medium' THEN 1 ELSE 100 END AS batches
),
mode(name) AS (
  SELECT name FROM (VALUES ('hal'),('aot'),('jit'),('rbpf')) t(name), selection s
  WHERE s.suite='medium' OR (s.suite='hal-full' AND name='hal')
    OR (s.suite='xpost-full' AND name<>'hal')
),
program(name) AS (
  SELECT unnest(CASE WHEN :'map_workloads'='' THEN
    ARRAY['noop','prime','log2','copy','fletcher32','bsort','strcmp','matmul']
    ELSE string_to_array(:'map_workloads', ',') END)
),
expected AS (
  SELECT concat_ws('/', m.name, p.name, op.name, repeat) AS key
  FROM mode m CROSS JOIN program p CROSS JOIN selection s
  CROSS JOIN LATERAL unnest(CASE WHEN p.name IN ('map_array','map_hash')
    THEN ARRAY['read','write'] ELSE ARRAY[NULL::text] END) op(name)
  CROSS JOIN LATERAL generate_series(1,s.repeats) repeat
),
config AS (
  SELECT config_id, 'hal' AS mode, workload, work_param, profile_hash, samples_per_run
  FROM release.hal_exec_bench_config
  UNION ALL SELECT config_id, 'aot', workload, work_param, profile_hash, samples_per_run
  FROM release.aot_exec_bench_config
  UNION ALL SELECT config_id, 'jit', workload, work_param, profile_hash, samples_per_run
  FROM release.jit_exec_bench_config
  UNION ALL SELECT config_id, 'rbpf', workload, work_param, profile_hash, samples_per_run
  FROM release.rbpf_exec_bench_config
),
attempt AS (
  SELECT r.*, c.parameters, cfg.workload, cfg.work_param, cfg.profile_hash, cfg.samples_per_run,
    concat_ws('/', r.mode, c.parameters->>'workload', c.parameters->>'map_operation', r.repeat_no) AS key
  FROM release.bench_run r JOIN release.bench_condition c USING(condition_id)
  LEFT JOIN config cfg ON cfg.config_id=r.config_id AND cfg.mode=r.mode
  CROSS JOIN selection s
  WHERE r.run_id=ANY(s.ids)
),
batch AS (
  SELECT * FROM release.hal_exec_batch WHERE run_id IN (SELECT run_id FROM attempt)
  UNION ALL SELECT * FROM release.aot_exec_batch WHERE run_id IN (SELECT run_id FROM attempt)
  UNION ALL SELECT * FROM release.jit_exec_batch WHERE run_id IN (SELECT run_id FROM attempt)
  UNION ALL SELECT * FROM release.rbpf_exec_batch WHERE run_id IN (SELECT run_id FROM attempt)
),
facts AS (
  SELECT a.run_id, count(*) AS batches, sum(b.completed_iterations) AS rounds,
    avg((b.end_tick-b.begin_tick)*1000000 / (clk.tick_hz*b.completed_iterations))
      FILTER (WHERE b.completed_iterations>0) AS us_per_round,
    bool_and(b.qualified AND b.status=0 AND b.batch_count=3 AND b.completed_iterations=3
      AND b.sample_index<s.batches AND b.execution_return=CASE a.mode WHEN 'hal' THEN 0 ELSE 2 END
      AND b.input_bytes=i.original_bytes AND b.expected_bytes=g.original_bytes
      AND b.actual_bytes=g.original_bytes AND clk.boot_id=a.boot_id AND clk.tick_hz=1000000
      AND (a.parameters->>'workload'<>'matmul' OR
        encode(sha256(b.actual_bytes),'hex')='d120e10dd238fb672275debbc681d5fa145d2d188411ca1b219af2b19c002e60')
    ) AS qualified
  FROM attempt a JOIN batch b USING(run_id)
  JOIN release.bench_clock clk ON clk.run_id=b.run_id AND clk.clock_id=b.clock_id
  JOIN release.bench_run_artifact li ON li.run_id=a.run_id AND li.role='exb2_input'
  JOIN release.bench_artifact i ON i.artifact_id=li.artifact_id
  JOIN release.bench_run_artifact lg ON lg.run_id=a.run_id AND lg.role='exb2_expected'
  JOIN release.bench_artifact g ON g.artifact_id=lg.artifact_id
  CROSS JOIN selection s
  GROUP BY a.run_id
),
checked AS (
  SELECT a.key, a.mode, a.status, a.run_id, a.parameters->>'retry_of' AS retry_of,
    a.xpost_commit, a.libbpf_commit, a.boot_id, a.issues, a.profile_hash AS firmware_sha256,
    a.parameters->>'exb2_resume_from_revision' AS resume_from_revision,
    s.resume_revision AS expected_resume_revision,
    a.parameters->>'exb2_plan_id' AS plan_id,
    s.plan_id AS expected_plan_id,
    a.parameters#>>'{deployment,container_sha256}' AS container_sha256,
    f.batches, f.rounds, f.us_per_round,
    CASE WHEN s.suite='xpost-full' AND a.parameters->>'exb2_plan_id' IS DISTINCT FROM s.plan_id::text
      THEN 'foreign plan' END AS evidence_error,
    (((a.xpost_commit=s.revision AND a.parameters->>'exb2_resume_from_revision' IS NULL)
      OR (s.suite='xpost-full' AND a.xpost_commit=s.resume_revision
        AND a.parameters->>'exb2_resume_from_revision'=s.revision))
      AND a.experiment='exec_bench' AND a.variant='metrics'
      AND a.workload=a.parameters->>'workload' AND a.work_param=(a.parameters->>'n')::int
      AND a.samples_per_run=s.batches AND a.profile_hash IS NOT NULL
      AND a.phase=CASE WHEN s.suite='medium' THEN 'pilot' ELSE 'formal' END
      AND a.parameters->>'sampling'=CASE WHEN s.suite='medium' THEN 'medium' ELSE 'full' END
      AND a.parameters->>'medium_id' IS NULL
      AND CASE WHEN a.mode='hal' THEN a.libbpf_commit IS NULL
        AND a.parameters#>>'{hal_build,cargo_feature}'=a.parameters->>'workload'
      ELSE (a.libbpf_commit='eb443f310c5dfe058c13d35833d39af2633e7a7b'
        OR (a.libbpf_commit='917cceb77ec0016820a0b0092916873111004022' AND :'map_workloads'=''))
        AND a.libbpf_commit=a.parameters#>>'{deployment,release_commit}'
        AND (a.boot_id::text=a.parameters->>'deployment_boot'
          OR (s.suite='xpost-full' AND s.resume_revision IS NOT NULL
            AND a.status='running' AND a.boot_id IS NULL
            AND a.parameters->>'deployment_boot' IS NOT NULL
            AND NOT EXISTS(SELECT 1 FROM batch q WHERE q.run_id=a.run_id)))
        AND a.parameters#>>'{deployment,program}'=a.parameters->>'workload'
        AND a.parameters#>>'{deployment,firmware_sha256}'=a.profile_hash
        AND (s.suite='medium' OR (a.parameters->>'exb2_plan_id'=s.plan_id::text AND EXISTS(
            SELECT 1 FROM release.bench_condition plan
            CROSS JOIN LATERAL jsonb_array_elements(plan.parameters#>'{exb2_full_plan,images}') image
            WHERE plan.condition_id=s.plan_id AND plan.experiment='exec_bench'
              AND plan.parameters#>>'{exb2_full_plan,version}'='2'
              AND plan.parameters#>>'{exb2_full_plan,revision}'=s.revision
              AND plan.parameters#>>'{exb2_full_plan,batches}'='100'
              AND plan.parameters#>>'{exb2_full_plan,runs}'='5'
              AND plan.parameters#>>'{exb2_full_plan,rounds}'='3'
              AND image=a.parameters->'deployment')))
      END) AS compatible,
    (a.status='complete' AND f.batches=s.batches AND f.rounds=s.batches*3 AND f.qualified) AS qualified
  FROM attempt a CROSS JOIN selection s LEFT JOIN facts f USING(run_id)
)
SELECT jsonb_build_object(
  'key',coalesce(e.key,c.key), 'planned',e.key IS NOT NULL,
  'qualified_count',count(c.run_id) FILTER (WHERE c.compatible AND c.qualified),
  'attempts',coalesce(jsonb_agg(to_jsonb(c) ORDER BY c.run_id)
    FILTER (WHERE c.run_id IS NOT NULL),'[]'::jsonb)
)
FROM expected e FULL JOIN checked c USING(key) GROUP BY e.key,c.key
ORDER BY coalesce(e.key,c.key);

ROLLBACK;
