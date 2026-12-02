-- Pass runs=<comma-separated UUIDs> from the campaign or diagnostic audit.
-- The output has one JSON row per run. Use small shards for full network runs.
BEGIN TRANSACTION READ ONLY;
SET LOCAL enable_seqscan = off;

SELECT jsonb_build_object(
  'run_id',r.run_id,'mode',r.mode,'experiment',r.experiment,'variant',r.variant,
  'repeat',r.repeat_no,'status',r.status,'issues',r.issues,'boot_id',r.boot_id,
  'send_elapsed_ns',r.send_elapsed_ns,'condition',c.parameters,
  'observation',convert_from(obs.original_bytes,'UTF8')::jsonb,
  'network_metrics',encode(metrics.original_bytes,'hex'),
  'captures',coalesce((
    SELECT jsonb_agg(to_jsonb(cap) ORDER BY cap.direction)
    FROM release.bench_capture cap WHERE cap.run_id=r.run_id
  ),'[]'::jsonb),
  'sends',coalesce((
    SELECT jsonb_agg(jsonb_build_array(q.seq,q.mono_ns,q.wall_ns,q.submitted,
                                     q.traffic_class,q.error_code) ORDER BY q.seq)
    FROM release.bench_send_attempt q WHERE q.run_id=r.run_id
  ),'[]'::jsonb),
  'packets',coalesce((
    SELECT jsonb_agg(jsonb_build_array(cap.direction,p.record_index,p.file_offset,
      p.seq,p.ts_sec,p.ts_subsec,p.timestamp_hz,p.captured_len,p.original_len,
      p.observed_uuid=r.run_id,p.identity_ok,p.payload_ok,p.parse_status) ORDER BY p.record_index)
    FROM release.bench_capture cap JOIN release.bench_packet_fact p USING(capture_id)
    WHERE cap.run_id=r.run_id
  ),'[]'::jsonb)
)
FROM release.bench_run r JOIN release.bench_condition c USING(condition_id)
LEFT JOIN release.bench_run_artifact ol ON ol.run_id=r.run_id AND ol.role='network_observation'
LEFT JOIN release.bench_artifact obs ON obs.artifact_id=ol.artifact_id
LEFT JOIN release.bench_run_artifact ml ON ml.run_id=r.run_id AND ml.role='network_metrics'
LEFT JOIN release.bench_artifact metrics ON metrics.artifact_id=ml.artifact_id
WHERE r.run_id=ANY(string_to_array(:'runs', ',')::uuid[])
  AND r.experiment IN ('firewall','just_drop','just_tx')
ORDER BY r.run_id;

ROLLBACK;
