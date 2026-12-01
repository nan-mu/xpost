-- Pass the accepted Case UUID from full-keys.sql as run=<UUID>.
BEGIN TRANSACTION READ ONLY;

SELECT jsonb_build_object(
  'run_id', s.run_id, 'switch', to_jsonb(s),
  'pcap', encode(raw.original_bytes,'hex'), 'pcap_sha256', raw.sha256,
  'sends', (SELECT jsonb_agg(jsonb_build_object(
    'seq', q.seq, 'mono_ns', q.mono_ns, 'submitted', q.submitted) ORDER BY q.seq)
    FROM release.bench_send_attempt q WHERE q.run_id=s.run_id),
  'packets', (SELECT jsonb_agg(to_jsonb(p) ORDER BY record_index)
    FROM release.bench_packet_fact p
    WHERE p.capture_id=s.first_new_capture_id AND p.observed_uuid=s.run_id
      AND p.identity_ok AND p.payload_ok AND p.version_marker IS NOT NULL),
  'events', (SELECT jsonb_agg(to_jsonb(e) ORDER BY event_sequence)
    FROM release.aot_case_event e WHERE e.run_id=s.run_id AND e.source='dut')
)
FROM release.aot_case_switch s JOIN release.aot_case_trace_data t USING(run_id)
JOIN release.bench_capture cap ON cap.capture_id=s.first_new_capture_id AND cap.run_id=s.run_id
JOIN release.bench_artifact raw ON raw.artifact_id=cap.artifact_id
WHERE s.run_id=:'run'::uuid AND s.switch_index=1 AND s.qualified AND t.qualified;

ROLLBACK;
