-- Pass runs=<comma-separated UUIDs>. Include every failed attempt and retry.
BEGIN TRANSACTION READ ONLY;

SELECT jsonb_build_object(
  'run',to_jsonb(r),'condition',to_jsonb(c),
  'clocks',coalesce((
    SELECT jsonb_agg(to_jsonb(k) ORDER BY k.clock_id)
    FROM release.bench_clock k WHERE k.run_id=r.run_id
  ),'[]'::jsonb),
  'artifacts',coalesce((
    SELECT jsonb_agg(jsonb_build_object(
      'role',link.role,'id',a.artifact_id,'sha256',a.sha256,'size_bytes',a.size_bytes,
      'media_type',a.media_type,'metadata',a.metadata
    ) ORDER BY link.role,a.artifact_id)
    FROM release.bench_run_artifact link JOIN release.bench_artifact a USING(artifact_id)
    WHERE link.run_id=r.run_id
  ),'[]'::jsonb)
)
FROM release.bench_run r JOIN release.bench_condition c USING(condition_id)
WHERE r.run_id=ANY(string_to_array(:'runs', ',')::uuid[])
ORDER BY r.run_id;

ROLLBACK;
