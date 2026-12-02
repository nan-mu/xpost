-- Pass artifact=<UUID>. Decode the result with xxd -r -p and verify the digest.
BEGIN TRANSACTION READ ONLY;
SELECT encode(original_bytes,'hex') FROM release.bench_artifact
WHERE artifact_id=:'artifact'::uuid;
ROLLBACK;
