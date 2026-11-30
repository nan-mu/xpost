-- Pass id=<XPOST_NETWORK_DIAGNOSTIC_START id>.
BEGIN TRANSACTION READ ONLY;

SELECT jsonb_build_object(
  'run_id', r.run_id, 'order', r.plan_order, 'repeat', r.repeat_no,
  'experiment', r.experiment, 'mode', r.mode, 'boot_id', r.boot_id,
  'status', r.status, 'issues', r.issues, 'condition', c.parameters,
  'observation', convert_from(o.original_bytes,'UTF8')::jsonb,
  'report', encode(p.original_bytes,'hex')
)
FROM release.bench_run r JOIN release.bench_condition c USING(condition_id)
LEFT JOIN release.bench_run_artifact lo ON lo.run_id=r.run_id AND lo.role='network_observation'
LEFT JOIN release.bench_artifact o ON o.artifact_id=lo.artifact_id
LEFT JOIN release.bench_run_artifact lp ON lp.run_id=r.run_id AND lp.role='network_diagnostic_report'
LEFT JOIN release.bench_artifact p ON p.artifact_id=lp.artifact_id
WHERE r.phase='pilot' AND c.parameters->>'diagnostic_id'=:'id'
ORDER BY r.plan_order;

ROLLBACK;
