-- Pass id=<XPOST_NETWORK_DIAGNOSTIC_START id>.
BEGIN TRANSACTION READ ONLY;

SELECT jsonb_build_object(
  'run_id', r.run_id, 'order', r.plan_order, 'repeat', r.repeat_no,
  'experiment', r.experiment, 'mode', r.mode, 'boot_id', r.boot_id,
  'status', r.status, 'issues', r.issues, 'condition', c.parameters,
  'revision', r.xpost_commit, 'release', r.libbpf_commit,
  'captures', (SELECT jsonb_agg(jsonb_build_object(
    'direction',cap.direction, 'clock_id',cap.clock_id, 'artifact_id',cap.artifact_id,
    'precision',cap.precision, 'complete',cap.complete, 'listening',cap.listening,
    'kernel_dropped',cap.kernel_dropped, 'exit_code',cap.exit_code,
    'exited_by_controller',cap.exited_by_controller, 'sha256',raw.sha256
  ) ORDER BY cap.direction)
  FROM release.bench_capture cap JOIN release.bench_artifact raw USING(artifact_id)
  WHERE cap.run_id=r.run_id),
  'observation', convert_from(o.original_bytes,'UTF8')::jsonb,
  'report', encode(p.original_bytes,'hex'), 'report_sha256',p.sha256
)
FROM release.bench_run r JOIN release.bench_condition c USING(condition_id)
LEFT JOIN release.bench_run_artifact lo ON lo.run_id=r.run_id AND lo.role='network_observation'
LEFT JOIN release.bench_artifact o ON o.artifact_id=lo.artifact_id
LEFT JOIN release.bench_run_artifact lp ON lp.run_id=r.run_id AND lp.role='network_diagnostic_report'
LEFT JOIN release.bench_artifact p ON p.artifact_id=lp.artifact_id
WHERE r.phase='pilot' AND c.parameters->>'diagnostic_id'=:'id'
ORDER BY r.plan_order;

ROLLBACK;
