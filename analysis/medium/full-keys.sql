-- Supply the formal all campaign UUID with psql -v campaign=<uuid>.
-- The result lists each expected key, all its attempts, and qualified run IDs.
BEGIN TRANSACTION READ ONLY;

WITH
mode(name) AS (VALUES ('hal'), ('aot'), ('jit'), ('rbpf')),
network(name) AS (VALUES ('firewall'), ('just_drop'), ('just_tx')),
rate(pps) AS (
  VALUES (400),(600),(800),(1000),(1200),(1400),(1600),(2000),(2400),(2800),(3200),(3600),(4000)
),
workload(name) AS (
  VALUES ('noop'),('prime'),('log2'),('copy'),('fletcher32'),('bsort'),('strcmp'),('matmul')
),
trace(experiment, probe) AS (
  VALUES ('firewall','hit'),('firewall','miss'),('just_drop','tagged'),('just_tx','tagged')
),
expected AS (
  SELECT concat_ws('/', network.name, mode.name, 'metrics', rate.pps, repeat) AS key
  FROM network CROSS JOIN mode CROSS JOIN rate CROSS JOIN generate_series(1,3) repeat
  UNION ALL
  SELECT concat_ws('/', trace.experiment, mode.name, 'trace', trace.probe, 1)
  FROM trace CROSS JOIN mode
  UNION ALL
  SELECT concat_ws('/', 'exec_bench', mode.name, 'metrics', workload.name, repeat)
  FROM mode CROSS JOIN workload CROSS JOIN generate_series(1,5) repeat
  UNION ALL
  SELECT 'case/aot/trace/A-to-B/1'
),
manifest AS (
  SELECT parameters->'campaign_manifest' AS data
  FROM release.bench_condition WHERE condition_id=:'campaign'::uuid
),
attempt AS (
  SELECT r.*, c.protocol_version, c.parameters,
    c.parameters->>'stage' AS stage, c.parameters->>'retry_of' AS retry_of,
    c.parameters->'medium_identity' AS identity,
    concat_ws('/', r.experiment, r.mode, r.variant, CASE
      WHEN r.experiment='exec_bench' THEN c.parameters->>'workload'
      WHEN r.experiment='case' THEN 'A-to-B'
      WHEN r.variant='metrics' THEN c.parameters->>'pps'
      ELSE c.parameters->>'probe' END, r.repeat_no) AS key
  FROM release.bench_run r JOIN release.bench_condition c USING(condition_id)
  WHERE r.phase='formal' AND c.parameters->>'medium_id'=:'campaign'
),
batch AS (
  SELECT * FROM release.hal_exec_batch WHERE run_id IN (SELECT run_id FROM attempt)
  UNION ALL SELECT * FROM release.aot_exec_batch WHERE run_id IN (SELECT run_id FROM attempt)
  UNION ALL SELECT * FROM release.jit_exec_batch WHERE run_id IN (SELECT run_id FROM attempt)
  UNION ALL SELECT * FROM release.rbpf_exec_batch WHERE run_id IN (SELECT run_id FROM attempt)
),
batch_fact AS (
  SELECT a.run_id, count(*) AS batches, sum(b.completed_iterations) AS rounds,
    avg((b.end_tick-b.begin_tick)*1000000 / (clk.tick_hz*b.completed_iterations))
      FILTER (WHERE b.completed_iterations>0) AS us_per_round,
    bool_and(b.qualified AND b.status=0 AND b.batch_count=3 AND b.completed_iterations=3
      AND b.sample_index<100 AND b.execution_return=CASE a.mode WHEN 'hal' THEN 0 ELSE 2 END
      AND b.actual_bytes=b.expected_bytes
      AND encode(sha256(b.input_bytes),'hex')=a.identity#>>'{input,request_sha256}'
      AND encode(sha256(b.actual_bytes),'hex')=a.identity#>>'{input,response_sha256}'
      AND clk.boot_id=a.boot_id AND clk.tick_hz=1000000) AS all_qualified
  FROM attempt a JOIN batch b USING(run_id)
  JOIN release.bench_clock clk ON clk.run_id=b.run_id AND clk.clock_id=b.clock_id
  GROUP BY a.run_id
),
evidence AS (
  SELECT a.run_id, a.key, a.status, a.retry_of, a.mode, a.xpost_commit, a.libbpf_commit,
    a.issues, a.boot_id, bf.batches, bf.rounds, bf.us_per_round,
    (m.data->>'volume'='all'
      AND m.data->>'release_commit'='917cceb77ec0016820a0b0092916873111004022'
      AND a.protocol_version=m.data->>'protocol' AND a.xpost_commit=m.data->>'revision'
      AND a.identity=m.data#>ARRAY['stages', a.stage, a.key]
      AND a.libbpf_commit IS NOT DISTINCT FROM
        CASE WHEN a.mode<>'hal' THEN m.data->>'release_commit' END) AS compatible,
    (a.status IN ('complete','inconclusive') AND (
      SELECT count(*)=1 AND bool_and(q.qualified)
      FROM release.bench_analysis q WHERE q.run_id=a.run_id AND NOT EXISTS (
        SELECT 1 FROM release.bench_analysis newer WHERE newer.run_id=q.run_id
        AND newer.source_digest=q.source_digest AND newer.created_at>=q.created_at
        AND newer.analysis_id<>q.analysis_id
        AND newer.issues @> jsonb_build_array(jsonb_build_object('supersedes_analysis_id',q.analysis_id))
      )
    ) AND CASE a.experiment
      WHEN 'exec_bench' THEN bf.batches=100 AND bf.rounds=300 AND bf.all_qualified
        AND (a.mode='hal' OR (a.parameters->>'deployment_boot'=a.boot_id::text
          AND a.parameters->'deployment'=a.identity->'deployment'))
      WHEN 'case' THEN EXISTS (
        SELECT 1 FROM release.aot_case_switch s JOIN release.aot_case_trace_data t USING(run_id)
        JOIN release.bench_capture p ON p.capture_id=s.first_new_capture_id AND p.run_id=s.run_id
        JOIN release.bench_packet_fact b ON b.capture_id=p.capture_id AND b.record_index=s.first_new_record_index
        JOIN release.bench_packet_fact o ON o.capture_id=s.last_old_capture_id AND o.record_index=s.last_old_record_index
        WHERE s.run_id=a.run_id AND s.qualified AND t.qualified AND t.complete AND p.complete
          AND s.target_generation>s.source_generation AND s.dut_end_tick>=s.dut_begin_tick
          AND b.identity_ok AND o.identity_ok AND b.payload_ok AND o.payload_ok
          AND b.version_marker=1 AND o.version_marker=2
      )
      WHEN 'just_tx' THEN EXISTS (SELECT 1 FROM release.bench_capture p WHERE p.run_id=a.run_id AND p.complete)
        AND EXISTS (SELECT 1 FROM release.bench_send_attempt p WHERE p.run_id=a.run_id AND p.submitted)
      ELSE EXISTS (SELECT 1 FROM release.bench_send_attempt p WHERE p.run_id=a.run_id AND p.submitted)
        AND EXISTS (SELECT 1 FROM release.bench_run_artifact p WHERE p.run_id=a.run_id
          AND p.role=CASE a.variant WHEN 'trace' THEN 'network_trace' ELSE 'network_metrics' END)
        AND EXISTS (SELECT 1 FROM release.bench_run_artifact p WHERE p.run_id=a.run_id
          AND p.role='network_observation')
    END) AS qualified
  FROM attempt a LEFT JOIN manifest m ON true LEFT JOIN batch_fact bf USING(run_id)
)
SELECT jsonb_build_object(
  'key', coalesce(k.key, e.key),
  'planned', k.key IS NOT NULL,
  'qualified_count', count(e.run_id) FILTER (WHERE e.compatible AND e.qualified),
  'attempts', coalesce(jsonb_agg(to_jsonb(e) ORDER BY e.run_id)
    FILTER (WHERE e.run_id IS NOT NULL), '[]'::jsonb)
)
FROM expected k FULL JOIN evidence e USING(key)
GROUP BY k.key, e.key ORDER BY coalesce(k.key, e.key);

ROLLBACK;
