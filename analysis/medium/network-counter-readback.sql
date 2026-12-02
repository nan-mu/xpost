-- Select audited accepted Firewall or Just DROP keys from full-keys.sql.
BEGIN READ ONLY;
WITH selected AS (
  SELECT r.run_id,r.mode,r.experiment,r.variant,r.boot_id,r.xpost_commit,
    c.parameters->'medium_identity' AS identity,c.parameters->>'probe' AS probe
  FROM release.bench_run r JOIN release.bench_condition c USING(condition_id)
  WHERE r.run_id=ANY(string_to_array(:'runs', ',')::uuid[])
    AND r.experiment IN ('firewall','just_drop')
)
SELECT jsonb_build_object(
  'run',to_jsonb(r),
  'obs',convert_from(o.original_bytes,'UTF8')::jsonb,
  'observation_sha256',o.sha256,
  'obs_digest_ok',encode(sha256(o.original_bytes),'hex')=o.sha256,
  'raw',encode(f.original_bytes,'hex'),'firmware_export_sha256',f.sha256,
  'artifact_digest_ok',encode(sha256(f.original_bytes),'hex')=f.sha256,
  'submitted',(SELECT jsonb_agg(jsonb_build_object(
    'seq',q.seq,'class',q.traffic_class,'payload',encode(q.payload,'hex'),
    'source_ip',host(q.source_ip)) ORDER BY q.seq)
    FROM release.bench_send_attempt q WHERE q.run_id=r.run_id AND q.submitted)
)
FROM selected r
JOIN release.bench_run_artifact ol ON ol.run_id=r.run_id AND ol.role='network_observation'
JOIN release.bench_artifact o ON o.artifact_id=ol.artifact_id
JOIN release.bench_run_artifact fl ON fl.run_id=r.run_id
  AND fl.role=CASE r.variant WHEN 'trace' THEN 'network_trace' ELSE 'network_metrics' END
JOIN release.bench_artifact f ON f.artifact_id=fl.artifact_id
ORDER BY r.run_id;
ROLLBACK;
