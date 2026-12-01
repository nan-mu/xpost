-- Pass run=<UUID> and sample=<index>. Decode the result with xxd -r -p.
BEGIN TRANSACTION READ ONLY;
SELECT encode(actual_bytes,'hex') FROM release.hal_exec_batch
WHERE run_id=:'run'::uuid AND sample_index=:'sample'::int
UNION ALL
SELECT encode(actual_bytes,'hex') FROM release.aot_exec_batch
WHERE run_id=:'run'::uuid AND sample_index=:'sample'::int
UNION ALL
SELECT encode(actual_bytes,'hex') FROM release.jit_exec_batch
WHERE run_id=:'run'::uuid AND sample_index=:'sample'::int
UNION ALL
SELECT encode(actual_bytes,'hex') FROM release.rbpf_exec_batch
WHERE run_id=:'run'::uuid AND sample_index=:'sample'::int;
ROLLBACK;
