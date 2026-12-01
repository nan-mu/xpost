-- Restrict this byte-level readback to one accepted run.
BEGIN READ ONLY;
WITH selected AS (
  SELECT r.run_id,r.mode,r.experiment,r.boot_id,r.xpost_commit,r.libbpf_commit,
         c.parameters->'medium_identity' AS identity
  FROM release.bench_run r JOIN release.bench_condition c USING(condition_id)
  WHERE r.run_id=:'run'::uuid
)
SELECT jsonb_build_object(
  'run',to_jsonb(r),
  'observation',convert_from(a.original_bytes,'UTF8')::jsonb,
  'observation_matches_digest',encode(sha256(a.original_bytes),'hex')=a.sha256,
  'captures',(SELECT jsonb_agg(jsonb_build_object(
    'direction',p.direction,'clock_id',p.clock_id,'complete',p.complete,
    'kernel_dropped',p.kernel_dropped,'precision',p.precision,'artifact_id',p.artifact_id,
    'stderr',p.stderr_text) ORDER BY p.direction)
    FROM release.bench_capture p WHERE p.run_id=r.run_id),
  'pcap',(SELECT jsonb_build_object('sha256',p.sha256,'bytes',encode(p.original_bytes,'hex'))
    FROM release.bench_capture c
    JOIN release.bench_artifact p ON p.artifact_id=c.artifact_id
    WHERE c.run_id=r.run_id LIMIT 1),
  'submitted',(SELECT jsonb_agg(jsonb_build_object(
    'seq',q.seq,'time',q.wall_ns,'payload',encode(q.payload,'hex'),'source_ip',host(q.source_ip))
    ORDER BY q.seq)
    FROM release.bench_send_attempt q WHERE q.run_id=r.run_id AND q.submitted))
FROM selected r
JOIN release.bench_run_artifact l ON l.run_id=r.run_id AND l.role='network_observation'
JOIN release.bench_artifact a ON a.artifact_id=l.artifact_id;
ROLLBACK;
