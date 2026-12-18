-- Supply the campaign UUID with psql -v campaign=<uuid>.
-- Use -v volume=medium for Medium. The default is the formal all plan.
-- The result lists each expected key, all its attempts, and qualified run IDs.
\if :{?volume}
\else
  \set volume all
\endif
BEGIN TRANSACTION READ ONLY;
-- Use the run and capture primary keys for the per-run evidence joins.
SET LOCAL enable_seqscan = off;

WITH
sampling AS (
  SELECT :'volume' AS volume,
    CASE WHEN :'volume'='medium' THEN 2 ELSE 3 END AS network_repeats,
    CASE WHEN :'volume'='medium' THEN 2 ELSE 5 END AS exec_repeats,
    CASE WHEN :'volume'='medium' THEN 1 ELSE 100 END AS batches
),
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
  FROM network CROSS JOIN mode CROSS JOIN rate CROSS JOIN sampling s
  CROSS JOIN LATERAL generate_series(1,s.network_repeats) repeat
  WHERE s.volume='all' OR rate.pps IN (400,1400,4000)
  UNION ALL
  SELECT concat_ws('/', trace.experiment, mode.name, 'trace', trace.probe, 1)
  FROM trace CROSS JOIN mode
  UNION ALL
  SELECT concat_ws('/', 'exec_bench', mode.name, 'metrics', workload.name, repeat)
  FROM mode CROSS JOIN workload CROSS JOIN sampling s
  CROSS JOIN LATERAL generate_series(1,s.exec_repeats) repeat
  UNION ALL
  SELECT 'case/aot/trace/A-to-B/1' FROM sampling WHERE volume='all'
),
manifest AS (
  SELECT parameters->'campaign_manifest' AS data
  FROM release.bench_condition WHERE condition_id=:'campaign'::uuid
),
manifest_header AS MATERIALIZED (
  SELECT data->>'volume' AS volume, data->>'release_commit' AS release_commit,
    data->>'protocol' AS protocol, data->>'revision' AS revision
  FROM manifest
),
manifest_key AS MATERIALIZED (
  SELECT st.key AS stage, k.key, k.value AS identity
  FROM manifest m CROSS JOIN LATERAL jsonb_each(m.data->'stages') st
  CROSS JOIN LATERAL jsonb_each(st.value) k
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
exec_config AS (
  SELECT 'hal' AS mode, config_id, condition_id, profile_hash FROM release.hal_exec_bench_config
  UNION ALL SELECT 'aot', config_id, condition_id, profile_hash FROM release.aot_exec_bench_config
  UNION ALL SELECT 'jit', config_id, condition_id, profile_hash FROM release.jit_exec_bench_config
  UNION ALL SELECT 'rbpf', config_id, condition_id, profile_hash FROM release.rbpf_exec_bench_config
),
trace_data AS (
  SELECT * FROM release.hal_just_tx_trace_data
  UNION ALL SELECT * FROM release.aot_just_tx_trace_data
  UNION ALL SELECT * FROM release.jit_just_tx_trace_data
  UNION ALL SELECT * FROM release.rbpf_just_tx_trace_data
),
probe_result AS (
  SELECT * FROM release.hal_probe_result
  UNION ALL SELECT * FROM release.aot_probe_result
  UNION ALL SELECT * FROM release.jit_probe_result
  UNION ALL SELECT * FROM release.rbpf_probe_result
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
      AND b.sample_index<s.batches AND b.execution_return=CASE a.mode WHEN 'hal' THEN 0 ELSE 2 END
      AND b.actual_bytes=b.expected_bytes
      AND encode(sha256(b.input_bytes),'hex')=a.identity#>>'{input,request_sha256}'
      AND encode(sha256(b.actual_bytes),'hex')=a.identity#>>'{input,response_sha256}'
      AND clk.boot_id=a.boot_id AND clk.tick_hz=1000000) AS all_qualified
  FROM attempt a JOIN batch b USING(run_id)
  JOIN release.bench_clock clk ON clk.run_id=b.run_id AND clk.clock_id=b.clock_id
  CROSS JOIN sampling s
  GROUP BY a.run_id
),
evidence AS MATERIALIZED (
  SELECT a.run_id, a.key, a.status, a.retry_of, a.mode, a.xpost_commit, a.libbpf_commit,
    a.issues, a.boot_id, bf.batches, bf.rounds, bf.us_per_round,
    a.condition_id, a.config_id,
    mk.identity->>'firmware_sha256' AS firmware_sha256,
    cfg.profile_hash AS configured_firmware_sha256,
    a.parameters->'hal_build' AS hal_build,
    a.parameters->'deployment' AS deployment,
    a.parameters->>'deployment_boot' AS deployment_boot,
    CASE WHEN a.experiment='exec_bench' THEN ARRAY(
      SELECT link.artifact_id FROM release.bench_run_artifact link
      WHERE link.run_id=a.run_id AND link.role='metrics_wire'
      ORDER BY link.artifact_id
    ) END AS metrics_wire_artifact_ids,
    a.identity->>'container_sha256' AS container_sha256,
    a.identity#>>'{deployment,asset_sha256}' AS archive_sha256,
    a.identity#>>'{deployment,member}' AS release_member,
    CASE
      WHEN a.experiment='exec_bench' AND cfg.profile_hash IS DISTINCT FROM mk.identity->>'firmware_sha256'
        THEN 'firmware hash mismatch'
      WHEN a.experiment='just_tx' AND a.variant='trace' AND NOT proof.trace
        THEN 'invalid or missing Just TX device Trace'
      WHEN a.experiment='just_tx' AND a.variant='trace' AND NOT proof.reply
        THEN 'missing valid Just TX Trace reply'
    END AS evidence_error,
    (m.volume=s.volume
      AND m.release_commit IN ('917cceb77ec0016820a0b0092916873111004022','eb443f310c5dfe058c13d35833d39af2633e7a7b')
      AND a.protocol_version=m.protocol AND a.xpost_commit=m.revision
      AND a.stage=CASE WHEN a.mode IN ('jit','rbpf') OR a.experiment='case'
        THEN 'jit-rbpf' ELSE 'hal-aot' END
      AND a.identity=mk.identity
      AND a.libbpf_commit IS NOT DISTINCT FROM
        CASE WHEN a.mode<>'hal' THEN m.release_commit END) AS compatible,
    (a.status IN ('complete','inconclusive') AND (
      SELECT count(*)=1 AND bool_and(q.qualified)
      FROM release.bench_analysis q WHERE q.run_id=a.run_id AND NOT EXISTS (
        SELECT 1 FROM release.bench_analysis newer WHERE newer.run_id=q.run_id
        AND newer.source_digest=q.source_digest AND newer.created_at>=q.created_at
        AND newer.analysis_id<>q.analysis_id
        AND newer.issues @> jsonb_build_array(jsonb_build_object('supersedes_analysis_id',q.analysis_id))
      )
    ) AND CASE a.experiment
      WHEN 'exec_bench' THEN bf.batches=s.batches AND bf.rounds=s.batches*3 AND bf.all_qualified
        AND cfg.profile_hash=mk.identity->>'firmware_sha256'
        AND (a.mode='hal' OR (a.parameters->>'deployment_boot'=a.boot_id::text
          AND a.parameters->'deployment'=a.identity->'deployment'))
      WHEN 'case' THEN EXISTS (
        SELECT 1 FROM release.aot_case_switch s JOIN release.aot_case_trace_data t USING(run_id)
        JOIN release.bench_capture p ON p.capture_id=s.first_new_capture_id AND p.run_id=s.run_id
        JOIN release.bench_packet_fact b ON b.capture_id=p.capture_id AND b.record_index=s.first_new_record_index
        JOIN release.bench_packet_fact o ON o.capture_id=s.last_old_capture_id AND o.record_index=s.last_old_record_index
        JOIN release.bench_artifact raw ON raw.artifact_id=t.raw_artifact_id
        JOIN release.bench_artifact pcap ON pcap.artifact_id=p.artifact_id
        WHERE s.run_id=a.run_id AND s.switch_index=1 AND s.qualified AND t.qualified
          AND t.complete AND t.boot_id=a.boot_id AND t.written=8 AND p.complete
          AND raw.size_bytes=57+8*40 AND raw.sha256=encode(sha256(raw.original_bytes),'hex')
          AND o.capture_id=p.capture_id AND b.observed_uuid=a.run_id AND o.observed_uuid=a.run_id
          AND s.target_generation>s.source_generation AND s.dut_end_tick>=s.dut_begin_tick
          AND b.identity_ok AND o.identity_ok AND b.payload_ok AND o.payload_ok
          AND b.version_marker=1 AND o.version_marker=2 AND o.record_index<b.record_index
          AND substring(pcap.original_bytes FROM (b.file_offset+59)::int FOR 4)=decode('4a545831','hex')
          AND substring(pcap.original_bytes FROM (o.file_offset+59)::int FOR 4)=decode('4a545831','hex')
          AND substring(pcap.original_bytes FROM (b.file_offset+94)::int FOR 5)=decode('0143415332','hex')
          AND substring(pcap.original_bytes FROM (o.file_offset+94)::int FOR 5)=decode('0243415332','hex')
          AND EXISTS (SELECT 1 FROM release.bench_send_attempt q
            WHERE q.run_id=a.run_id AND q.submitted AND q.mono_ns<=s.host_command_begin_ns)
          AND EXISTS (SELECT 1 FROM release.bench_send_attempt q
            WHERE q.run_id=a.run_id AND q.submitted AND q.mono_ns>=s.host_reply_ns)
          AND ARRAY(SELECT concat_ws('/',e.event_id,e.kind) FROM release.aot_case_event e
            WHERE e.run_id=s.run_id AND e.source='dut' ORDER BY e.event_sequence)
            =ARRAY['1/begin','2/begin','2/end','3/begin','3/end','4/begin','4/end','1/end']
          AND EXISTS (SELECT 1 FROM release.aot_case_event e
            WHERE e.run_id=s.run_id AND e.event_id=4 AND e.kind='end'
              AND e.arg0=s.target_slot AND e.arg1=s.target_generation)
          AND EXISTS (SELECT 1 FROM release.bench_send_attempt q
            WHERE q.run_id=a.run_id AND q.seq=o.seq AND q.submitted
              AND octet_length(q.payload)=40 AND substring(q.payload FROM 1 FOR 4)=decode('4a545831','hex'))
          AND EXISTS (SELECT 1 FROM release.bench_send_attempt q
            WHERE q.run_id=a.run_id AND q.seq=b.seq AND q.submitted
              AND octet_length(q.payload)=40 AND substring(q.payload FROM 1 FOR 4)=decode('4a545831','hex'))
      )
      WHEN 'just_tx' THEN (
        SELECT count(*)=2 AND count(DISTINCT p.direction)=2
          AND count(DISTINCT p.artifact_id)=1 AND count(DISTINCT p.clock_id)=1
          AND bool_and(p.complete AND p.kernel_dropped=0 AND p.listening
            AND p.exited_by_controller AND p.exit_code=0)
        FROM release.bench_capture p WHERE p.run_id=a.run_id
      ) AND EXISTS (
        SELECT 1 FROM release.bench_capture p
        JOIN LATERAL (
          SELECT f.file_offset, s.payload FROM release.bench_packet_fact f
          JOIN release.bench_send_attempt s ON s.run_id=p.run_id AND s.seq=f.seq AND s.submitted
          WHERE f.capture_id=p.capture_id AND f.observed_uuid=p.run_id
            AND f.identity_ok AND f.payload_ok AND f.parse_status='ok'
            AND f.timestamp_hz=p.precision AND f.captured_len=f.original_len
          ORDER BY f.record_index LIMIT 1
        ) f ON true
        JOIN release.bench_artifact raw ON raw.artifact_id=p.artifact_id
        WHERE p.run_id=a.run_id AND p.direction='tx' AND octet_length(f.payload)=40
          AND substring(f.payload FROM 1 FOR 4)=decode('4a545831','hex')
          AND substring(f.payload FROM 9 FOR 16)=uuid_send(a.run_id)
          AND substring(raw.original_bytes FROM (f.file_offset+59)::int FOR 40)=f.payload
      ) AND (a.variant='metrics' OR (proof.trace AND proof.reply))
      ELSE EXISTS (SELECT 1 FROM release.bench_send_attempt p WHERE p.run_id=a.run_id AND p.submitted)
        AND EXISTS (SELECT 1 FROM release.bench_run_artifact p WHERE p.run_id=a.run_id
          AND p.role=CASE a.variant WHEN 'trace' THEN 'network_trace' ELSE 'network_metrics' END)
        AND EXISTS (SELECT 1 FROM release.bench_run_artifact p WHERE p.run_id=a.run_id
          AND p.role='network_observation')
    END) AS qualified
  FROM attempt a LEFT JOIN manifest_header m ON true
  LEFT JOIN manifest_key mk USING(stage,key) LEFT JOIN batch_fact bf USING(run_id)
  LEFT JOIN exec_config cfg ON a.experiment='exec_bench' AND cfg.mode=a.mode
    AND cfg.config_id=a.config_id AND cfg.condition_id=a.condition_id
  CROSS JOIN LATERAL (
    SELECT
      CASE WHEN a.experiment='just_tx' AND a.variant='trace' THEN EXISTS (
        SELECT 1 FROM trace_data t
        JOIN release.bench_clock clk USING(run_id,clock_id)
        JOIN release.bench_run_artifact link ON link.run_id=t.run_id
          AND link.role='network_trace' AND link.artifact_id=t.raw_artifact_id
        JOIN release.bench_artifact raw ON raw.artifact_id=link.artifact_id
        WHERE t.run_id=a.run_id AND t.mode=a.mode AND t.config_id=a.config_id
          AND t.boot_id=a.boot_id AND clk.boot_id=a.boot_id AND clk.domain='dut'
          AND clk.tick_hz=1000000 AND clk.tick_bits=64
          AND t.dictionary_version=4 AND t.complete AND t.qualified AND t.dropped=0 AND t.flags=0
          AND t.result_checked AND t.result_ok AND raw.role='network_trace'
          AND t.written=CASE WHEN a.mode='hal' THEN 3
            WHEN a.identity#>>'{input,analysis_version}'='just-tx-map-free-v1' THEN 6 ELSE 8 END
          AND raw.size_bytes=57+40*t.written AND raw.sha256=encode(sha256(raw.original_bytes),'hex')
          AND substring(raw.original_bytes FROM 1 FOR 4)=decode('01000400','hex')
          AND substring(raw.original_bytes FROM 5 FOR 16)=uuid_send(a.run_id)
          AND substring(raw.original_bytes FROM 33 FOR 9)=decode('40420f000000000040','hex')
          AND substring(raw.original_bytes FROM 50 FOR 8)=decode('0000000000000000','hex')
          -- Header fields use little-endian bytes.
          AND NOT EXISTS (
            SELECT 1 FROM (VALUES (21,4,t.epoch::numeric), (25,8,t.boot_id::numeric),
                                  (42,4,t.capacity::numeric), (46,4,t.written::numeric))
              AS field(start_pos, size, value)
            WHERE field.value>=256::numeric^field.size OR
              substring(raw.original_bytes FROM field.start_pos FOR field.size)<>(
                SELECT decode(string_agg(lpad(to_hex(mod(div(field.value,256::numeric^i),256)::int),2,'0'),
                                         '' ORDER BY i),'hex')
                FROM generate_series(0,field.size-1) i
              )
          )
          AND NOT EXISTS (
            SELECT 1 FROM (
              SELECT e.id, e.ordinal,
                substring(raw.original_bytes FROM (58+40*(e.ordinal-1))::int FOR 40) AS bytes,
                tick.hex < lag(tick.hex) OVER (ORDER BY e.ordinal) AS clock_regressed
              FROM unnest(CASE a.mode WHEN 'hal' THEN ARRAY[15,21,18]
                     ELSE CASE t.written WHEN 8 THEN ARRAY[1,2,36,37,5,28,27,23]
                          ELSE ARRAY[1,2,5,28,27,23] END END) WITH ORDINALITY AS e(id,ordinal)
              CROSS JOIN LATERAL (
                SELECT string_agg(encode(substring(raw.original_bytes
                    FROM (66+40*(e.ordinal-1)+i)::int FOR 1),'hex'), '' ORDER BY i DESC) AS hex
                FROM generate_series(0,7) i
              ) tick
            ) event
            WHERE encode(substring(event.bytes FROM 1 FOR 8),'hex') <>
                lpad(to_hex(event.ordinal-1),2,'0') || '000000' ||
                lpad(to_hex(event.id),2,'0') || '0003' || CASE a.mode WHEN 'hal' THEN '02' ELSE '01' END
              OR substring(event.bytes FROM 17 FOR 16)<>decode('01000000000000000000000000000000','hex')
              OR (event.id IN (36,37) AND
                substring(event.bytes FROM 33 FOR 8)<>decode('0100000000000000','hex'))
              OR event.clock_regressed
          )
      ) ELSE false END AS trace,
      CASE WHEN a.experiment='just_tx' AND a.variant='trace' THEN EXISTS (
        SELECT 1 FROM probe_result q
        JOIN release.bench_analysis qa USING(analysis_id,run_id)
        JOIN release.bench_send_attempt s USING(run_id,seq)
        JOIN release.bench_capture tx ON tx.capture_id=q.tx_capture_id AND tx.run_id=q.run_id
        JOIN release.bench_capture rx ON rx.capture_id=q.rx_capture_id AND rx.run_id=q.run_id
        JOIN release.bench_packet_fact sent ON sent.capture_id=tx.capture_id
          AND sent.record_index=q.tx_record_index
        JOIN release.bench_packet_fact got ON got.capture_id=rx.capture_id
          AND got.record_index=q.rx_record_index
        JOIN release.bench_clock clk ON clk.run_id=tx.run_id AND clk.clock_id=tx.clock_id
        JOIN release.bench_artifact pcap ON pcap.artifact_id=tx.artifact_id
        CROSS JOIN LATERAL (SELECT
          CASE WHEN sent.file_offset BETWEEN 24 AND octet_length(pcap.original_bytes)-98
            THEN substring(pcap.original_bytes FROM (sent.file_offset+17)::int FOR 82) END AS sent_frame,
          CASE WHEN got.file_offset BETWEEN 24 AND octet_length(pcap.original_bytes)-98
            THEN substring(pcap.original_bytes FROM (got.file_offset+17)::int FOR 82) END AS got_frame
        ) wire
        WHERE q.mode=a.mode AND q.run_id=a.run_id AND q.seq=1 AND q.qualified
          AND q.returned AND s.submitted AND qa.qualified
          AND NOT EXISTS (
            SELECT 1 FROM release.bench_analysis newer WHERE newer.run_id=qa.run_id
              AND newer.source_digest=qa.source_digest AND newer.created_at>=qa.created_at
              AND newer.analysis_id<>qa.analysis_id
              AND newer.issues @> jsonb_build_array(jsonb_build_object('supersedes_analysis_id',qa.analysis_id))
          )
          AND 1=(SELECT count(*) FROM release.bench_send_attempt p WHERE p.run_id=a.run_id AND p.submitted)
          AND tx.direction='tx' AND rx.direction='rx' AND tx.clock_id=rx.clock_id
          AND tx.artifact_id=rx.artifact_id AND clk.domain='host_pcap' AND clk.tick_bits=64
          AND pcap.role='network_pcap' AND pcap.sha256=encode(sha256(pcap.original_bytes),'hex')
          AND tx.precision=clk.tick_hz AND rx.precision=clk.tick_hz
          AND sent.observed_uuid=a.run_id AND got.observed_uuid=a.run_id
          AND sent.seq=q.seq AND got.seq=q.seq AND sent.file_offset<>got.file_offset
          AND sent.record_index<>got.record_index AND sent.parse_status='ok' AND got.parse_status='ok'
          AND sent.identity_ok AND sent.payload_ok AND got.identity_ok AND got.payload_ok
          AND sent.timestamp_hz=clk.tick_hz AND got.timestamp_hz=clk.tick_hz
          AND sent.captured_len=sent.original_len AND sent.captured_len=82
          AND got.captured_len=got.original_len AND got.captured_len=82
          AND q.rtt_ns=((got.ts_sec::numeric-sent.ts_sec)*clk.tick_hz
              +got.ts_subsec-sent.ts_subsec)*(1000000000/clk.tick_hz)
          AND octet_length(s.payload)=40
          AND substring(s.payload FROM 1 FOR 8)=decode('4a54583101000020','hex')
          AND substring(s.payload FROM 9 FOR 16)=uuid_send(a.run_id)
          AND substring(s.payload FROM 25 FOR 8)=int8send(q.seq)
          -- The HAL reply reverses IP addresses and UDP ports. XPOST preserves them.
          AND substring(wire.got_frame FROM 1 FOR 12)=
              substring(wire.sent_frame FROM 7 FOR 6) || substring(wire.sent_frame FROM 1 FOR 6)
          AND substring(wire.sent_frame FROM 13 FOR 12)=decode('080045000044000000004011','hex')
          AND family(s.source_ip)=4
          AND substring(wire.sent_frame FROM 27 FOR 4)=substring(inet_send(s.source_ip) FROM 5 FOR 4)
          AND substring(wire.sent_frame FROM 39 FOR 4)=decode('00300000','hex')
          AND CASE WHEN a.mode='hal' THEN
              substring(wire.got_frame FROM 13 FOR 3)=decode('080045','hex')
              AND substring(wire.got_frame FROM 17 FOR 2)=decode('0044','hex')
              AND substring(wire.got_frame FROM 21 FOR 2) IN (decode('0000','hex'),decode('4000','hex'))
              AND substring(wire.got_frame FROM 24 FOR 1)=decode('11','hex')
              AND substring(wire.got_frame FROM 27 FOR 12)=
                  substring(wire.sent_frame FROM 31 FOR 4) || substring(wire.sent_frame FROM 27 FOR 4) ||
                  substring(wire.sent_frame FROM 37 FOR 2) || substring(wire.sent_frame FROM 35 FOR 2)
              AND substring(wire.got_frame FROM 39 FOR 2)=decode('0030','hex')
            ELSE substring(wire.got_frame FROM 13 FOR 30)=substring(wire.sent_frame FROM 13 FOR 30)
            END
          AND substring(wire.sent_frame FROM 43 FOR 40)=s.payload
          AND substring(wire.got_frame FROM 43 FOR 40)=s.payload
      ) ELSE false END AS reply
  ) proof
  CROSS JOIN sampling s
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
