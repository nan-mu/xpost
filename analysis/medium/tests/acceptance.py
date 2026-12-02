"""Check the acceptance queries in a disposable PostgreSQL fixture.

Apply xpost-test/sql/protocol_v1.sql to an empty release schema first.
Set PGDATABASE=revision_evidence_fixture and the connection parameters for it.
"""
import hashlib
import json
import os
from pathlib import Path
import struct
import subprocess
import sys
from uuid import uuid4


ROOT = Path(__file__).resolve().parents[3]
ANALYSIS = ROOT / "analysis/medium"
RELEASE = "917cceb77ec0016820a0b0092916873111004022"
REVISION = "a" * 40
FIRMWARE = "b" * 64
WORKLOADS = ("noop", "prime", "log2", "copy", "fletcher32", "bsort", "strcmp", "matmul")


def psql(sql=None, path=None, **variables):
    command = ["psql", "-XqAt", "-v", "ON_ERROR_STOP=1"]
    for name, value in variables.items():
        command.extend(("-v", f"{name}={value}"))
    if path is not None:
        command.extend(("-f", str(path)))
    result = subprocess.run(command, input=sql, text=True, stdout=subprocess.PIPE, check=True)
    return result.stdout.splitlines()


def literal(value):
    if value is None:
        return "NULL"
    if isinstance(value, bool):
        return "TRUE" if value else "FALSE"
    if isinstance(value, int):
        return str(value)
    if isinstance(value, bytes):
        return f"decode('{value.hex()}','hex')"
    if isinstance(value, (dict, list)):
        value = json.dumps(value)
    return "'" + str(value).replace("'", "''") + "'"


class Fixture:
    def __init__(self):
        self.statements = []

    def insert(self, table, **columns):
        values = ", ".join(map(literal, columns.values()))
        self.statements.append(f"INSERT INTO release.{table} ({', '.join(columns)}) VALUES ({values});")

    def load(self):
        psql("BEGIN;\n" + "\n".join(self.statements) + "\nCOMMIT;")

    def artifact(self, role, data):
        artifact_id = uuid4()
        self.insert("bench_artifact", artifact_id=artifact_id, role=role,
                    sha256=hashlib.sha256(data).hexdigest(), size_bytes=len(data),
                    original_bytes=data, media_type="application/octet-stream")
        return artifact_id

    def link(self, run, role, artifact):
        self.insert("bench_run_artifact", run_id=run, role=role, artifact_id=artifact)

    def condition(self, experiment, parameters):
        condition_id = uuid4()
        self.insert("bench_condition", condition_id=condition_id, experiment=experiment,
                    protocol_version="1", parameters=parameters)
        return condition_id

    def analysis(self, run, notes=None):
        analysis = uuid4()
        self.insert("bench_analysis", analysis_id=analysis, run_id=run,
                    algorithm_version="fixture", source_digest="2" * 64,
                    qualified=True, issues=notes or [])
        return analysis


def matmul():
    """Encode EXB2 for [[1,2],[3,4]] × [[5,6],[7,8]] and verify the published SHA."""
    request = bytearray(b"\xcc" * 8258)
    request[:64] = bytes(64)
    struct.pack_into("<4sHH8I", request, 0, b"EXB2", 2, 64, 7, 2, 3, 0, 1, 32, 16, 0xffffffff)
    struct.pack_into("<8I", request, 64, *range(1, 9))
    request[96:112] = b"\xa5" * 16
    golden = bytearray(request)
    struct.pack_into("<5I", golden, 36, 0, 3, 19, 50, 0x91eee432)
    struct.pack_into("<4I", golden, 96, 19, 22, 43, 50)
    assert hashlib.sha256(golden).hexdigest() == (
        "d120e10dd238fb672275debbc681d5fa145d2d188411ca1b219af2b19c002e60"
    )
    return bytes(request), bytes(golden)


def exec_run(fixture, mode, repeat, *, parameters, samples=100, firmware=FIRMWARE,
             status="complete", phase="formal"):
    request, golden = matmul()
    run, config = uuid4(), uuid4()
    parameters = {"workload": "matmul", "n": 2, "sampling": "full", **parameters}
    condition = fixture.condition("exec_bench", parameters)
    input_id = fixture.artifact("exb2_input", request)
    expected_id = fixture.artifact("exb2_expected", golden)
    fixture.insert(
        f"{mode}_exec_bench_config", config_id=config, condition_id=condition,
        instrumentation="counter_only", profile_hash=firmware, workload="matmul",
        work_param=2, batch_count=3, samples_per_run=samples, input_bytes=8258,
        input_protocol="EXB2", wifi_enabled=False, fixture_artifact_id=input_id,
    )
    fixture.insert(
        "bench_run", run_id=run, condition_id=condition, config_id=config, mode=mode,
        experiment="exec_bench", variant="metrics", phase=phase, repeat_no=repeat,
        seed=1, plan_order=repeat, status=status, run_uuid=run, boot_id=100,
        xpost_commit=REVISION, libbpf_commit=None if mode == "hal" else RELEASE,
    )
    fixture.link(run, "exb2_input", input_id)
    fixture.link(run, "exb2_expected", expected_id)
    fixture.insert("bench_clock", run_id=run, clock_id="dut", domain="dut",
                   tick_hz=1000000, tick_bits=64, boot_id=100, precision_description="fixture")
    if status == "complete":
        code = 0 if mode == "hal" else 2
        fixture.statements.append(f"""
            INSERT INTO release.{mode}_exec_batch (
              run_id, sample_index, clock_id, begin_tick, end_tick, batch_count,
              completed_iterations, seed, input_bytes, expected_bytes, actual_bytes,
              execution_return, status, result, digest, result_ok, qualified
            )
            SELECT '{run}', n, 'dut', 100 + n * 100, 135 + n * 100, 3, 3, 1,
              i.original_bytes, g.original_bytes, g.original_bytes, {code},
              0, 19, 2448352306, true, true
            FROM generate_series(0, {samples - 1}) n, release.bench_artifact i,
              release.bench_artifact g
            WHERE i.artifact_id='{input_id}' AND g.artifact_id='{expected_id}';
        """)
    return run, config


def campaign(fixture, stage, key, identity):
    manifest = {"volume": "all", "release_commit": RELEASE, "protocol": "1",
                "revision": REVISION, "stages": {stage: {key: identity}}}
    return fixture.condition(key.split("/")[0], {"campaign_manifest": manifest})


def full_row(campaign_id, key):
    rows = psql(path=ANALYSIS / "full-keys.sql", campaign=campaign_id)
    return next(row for row in map(json.loads, rows) if row["key"] == key)


def firmware_cases(fixture):
    cases = []
    request, golden = matmul()
    for mode in ("hal", "aot", "jit", "rbpf"):
        stage = "hal-aot" if mode in ("hal", "aot") else "jit-rbpf"
        deployment = None if mode == "hal" else {
            "release_commit": RELEASE, "asset_sha256": "c" * 64, "member": "matmul",
        }
        identity = {
            "stage": stage, "protocol": "1", "revision": REVISION, "volume": "all",
            "firmware_sha256": FIRMWARE, "deployment": deployment,
            "input": {"request_sha256": hashlib.sha256(request).hexdigest(),
                      "response_sha256": hashlib.sha256(golden).hexdigest()},
        }
        key = f"exec_bench/{mode}/metrics/matmul/1"
        for valid in (False, True):
            observed = FIRMWARE if valid else "e" * 64
            campaign_id = campaign(fixture, stage, key, identity)
            params = {"medium_id": str(campaign_id), "medium_identity": identity,
                      "stage": stage, "deployment": deployment, "deployment_boot": "100"}
            run, config = exec_run(fixture, mode, 1, parameters=params, firmware=observed)
            analysis = fixture.analysis(run)
            report = fixture.artifact("fixture", b"synthetic counter snapshots")
            snapshots = []
            for phase, tick in (("baseline", 1), ("final", 11000)):
                snapshot = uuid4()
                fixture.insert(f"{mode}_metric_snapshot", snapshot_id=snapshot, run_id=run,
                               phase=phase, epoch=1, boot_id=100, clock_id="dut", at_tick=tick,
                               profile_hash=observed, raw_artifact_id=report)
                snapshots.append(snapshot)
            fixture.insert(
                f"{mode}_exec_bench_metrics_data", run_id=run, config_id=config,
                baseline_snapshot_id=snapshots[0], final_snapshot_id=snapshots[1],
                analysis_id=analysis, qualified=True, issues=[],
                batches_expected=100, batches_completed=100, valid_batches=100,
            )
            cases.append(dict(campaign=str(campaign_id), key=key, identity=identity,
                              run_id=str(run), config_id=str(config), accepted=valid,
                              evidence_error=None if valid else "firmware hash mismatch",
                              configured_firmware_sha256=observed))
    return cases


def tagged_trace(run, hal):
    path = (15, 21, 18) if hal else (1, 2, 36, 37, 5, 28, 27, 23)
    data = struct.pack("<HH16sIQQB4I", 1, 4, run.bytes, 1, 100, 1000000, 64,
                       128, len(path), 0, 0)
    context = 2 if hal else 1
    for ordinal, event in enumerate(path):
        data += struct.pack("<IHBBQQ4I", ordinal, event, 3, context, 10 + ordinal,
                            1, 0, 0, int(event in (36, 37)), 0)
    return data


def jtx_frame(payload, *, reply, hal):
    src, dst = bytes.fromhex("020000000001"), bytes.fromhex("020000000002")
    source, destination = bytes([192, 0, 2, 1]), bytes([192, 0, 2, 2])
    sport, dport = 37000, 37001
    if reply:
        src, dst = dst, src
        if hal:
            source, destination = destination, source
            sport, dport = dport, sport
    ip_header = bytearray(bytes.fromhex("450000440000000040110000") + source + destination)
    total = sum(struct.unpack(">10H", ip_header))
    checksum = 0xffff ^ ((total - 1) % 0xffff + 1)
    struct.pack_into(">H", ip_header, 10, checksum)
    udp = struct.pack(">4H", sport, dport, 8 + len(payload), 0)
    return dst + src + b"\x08\x00" + ip_header + udp + payload


def just_tx_cases(fixture):
    cases = []
    variants = ("valid", "missing", "truncated", "foreign", "wrong path", "no reply", "wrong reply",
                "wrong reply protocol")
    for mode in ("hal", "aot", "jit", "rbpf"):
        hal = mode == "hal"
        stage = "hal-aot" if mode in ("hal", "aot") else "jit-rbpf"
        valid_trace = None
        for scenario in variants + (("metrics loss",) if hal else ()):
            metrics = scenario == "metrics loss"
            variant = "metrics" if metrics else "trace"
            key = f"just_tx/{mode}/{variant}/{'400' if metrics else 'tagged'}/1"
            identity = {
                "stage": stage, "protocol": "1", "revision": REVISION, "volume": "all",
                "firmware_sha256": FIRMWARE,
                "deployment": None if hal else {"release_commit": RELEASE},
            }
            campaign_id = campaign(fixture, stage, key, identity)
            run, config = uuid4(), uuid4()
            condition = fixture.condition("just_tx", {
                "medium_id": str(campaign_id), "stage": stage, "medium_identity": identity,
                "pps": 400 if metrics else None, "probe": None if metrics else "tagged",
            })
            fixture.insert(
                f"{mode}_just_tx_config", config_id=config, condition_id=condition,
                instrumentation="counter_only" if metrics else "trace",
                profile_hash=FIRMWARE, target_pps=400 if metrics else None,
                send_window_ns=30000000000 if metrics else None, drain_ns=1000000000,
                payload_bytes=40, probe_version="JTX1", capture_interface="fixture",
            )
            fixture.insert(
                "bench_run", run_id=run, condition_id=condition, config_id=config, mode=mode,
                experiment="just_tx", variant=variant, phase="formal", repeat_no=1, seed=1,
                plan_order=1, status="complete", run_uuid=run, boot_id=100,
                xpost_commit=REVISION, libbpf_commit=None if hal else RELEASE,
            )
            analysis = fixture.analysis(run)
            fixture.insert("bench_clock", run_id=run, clock_id="pcap", domain="host_pcap",
                           tick_hz=1000000, tick_bits=64, precision_description="fixture")
            fixture.insert("bench_clock", run_id=run, clock_id="dut", domain="dut",
                           tick_hz=1000000, tick_bits=64, boot_id=100,
                           precision_description="fixture")
            payload = b"JTX1\x01\x00\x00\x20" + run.bytes + struct.pack(">Q", 1) + bytes(8)
            fixture.insert("bench_send_attempt", run_id=run, seq=1, mono_ns=0,
                           wall_ns=1000000000, submitted=True, traffic_class="probe",
                           payload=payload, source_ip="192.0.2.1")
            reply = scenario not in ("no reply", "metrics loss")
            pcap = struct.pack("<IHHIIII", 0xa1b2c3d4, 2, 4, 0, 0, 65535, 1)
            records = []
            for index, direction in enumerate(("tx", "rx")):
                if index == 1 and not reply:
                    break
                body = payload
                if index == 1 and scenario == "wrong reply":
                    body = payload[:24] + struct.pack(">Q", 2) + payload[32:]
                frame = jtx_frame(body, reply=index == 1, hal=hal)
                if index == 1 and scenario == "wrong reply protocol":
                    # Keep the positive packet facts and hash the altered original bytes.
                    frame = frame[:23] + b"\x06" + frame[24:]
                records.append((direction, len(pcap), len(frame)))
                pcap += struct.pack("<4I", 1, index, len(frame), len(frame)) + frame
            raw_pcap = fixture.artifact("network_pcap", pcap)
            fixture.link(run, "network_pcap", raw_pcap)
            captures = {}
            for direction in ("tx", "rx"):
                capture = uuid4()
                captures[direction] = capture
                fixture.insert(
                    "bench_capture", capture_id=capture, run_id=run, direction=direction,
                    interface="fixture", clock_id="pcap", precision=1000000, listening=True,
                    exited_by_controller=True, exit_code=0, kernel_dropped=0, complete=True,
                    stderr_text=f"{len(records)} packets captured", artifact_id=raw_pcap,
                )
            for index, (direction, offset, length) in enumerate(records):
                fixture.insert(
                    "bench_packet_fact", capture_id=captures[direction], record_index=index,
                    file_offset=offset, captured_len=length, original_len=length, ts_sec=1,
                    ts_subsec=index, timestamp_hz=1000000, observed_uuid=run, seq=1,
                    parse_status="ok", identity_ok=True, payload_ok=True,
                )
            fixture.insert(
                f"{mode}_probe_result", analysis_id=analysis, run_id=run, seq=1, returned=reply,
                duplicate_rx=0, late_rx=0, tx_capture_id=captures["tx"], tx_record_index=0,
                rx_capture_id=captures["rx"] if reply else None,
                rx_record_index=1 if reply else None, rtt_ns=1000 if reply else None,
                qualified=True, issues=[],
            )
            if metrics:
                report = fixture.artifact("network_metrics", b"one tagged socket ingress")
                fixture.link(run, "network_metrics", report)
                snapshots = []
                for phase, tick in (("baseline", 1), ("final", 30000001)):
                    snapshot = uuid4()
                    fixture.insert("hal_metric_snapshot", snapshot_id=snapshot, run_id=run,
                                   phase=phase, epoch=1, boot_id=100, clock_id="dut", at_tick=tick,
                                   profile_hash=FIRMWARE, raw_artifact_id=report)
                    snapshots.append(snapshot)
                fixture.insert("hal_just_tx_metrics_data", run_id=run, config_id=config,
                               analysis_id=analysis, qualified=True, issues=[], sent_success=1,
                               returned=0, valid_rtt_count=0,
                               baseline_snapshot_id=snapshots[0], final_snapshot_id=snapshots[1])
            elif scenario != "missing":
                trace = tagged_trace(run, hal)
                if scenario == "truncated":
                    trace = trace[:-1]
                elif scenario == "wrong path":
                    trace = trace[:61] + b"\x00" + trace[62:]
                raw_trace = valid_trace if scenario == "foreign" else fixture.artifact("network_trace", trace)
                if scenario == "valid":
                    valid_trace = raw_trace
                fixture.link(run, "network_trace", raw_trace)
                fixture.insert(
                    f"{mode}_just_tx_trace_data", run_id=run, config_id=config, epoch=1,
                    dictionary_version=4, boot_id=100, clock_id="dut", capacity=128,
                    written=3 if hal else 8, dropped=0, flags=0, complete=True,
                    result_checked=True, result_ok=True, raw_artifact_id=raw_trace,
                    qualified=True, issues=[],
                )
            accepted = scenario in ("valid", "metrics loss")
            error = None if accepted else (
                "missing valid Just TX Trace reply"
                if scenario in ("no reply", "wrong reply", "wrong reply protocol")
                else "invalid or missing Just TX device Trace"
            )
            cases.append(dict(campaign=str(campaign_id), key=key, identity=identity,
                              run_id=str(run), accepted=accepted, evidence_error=error))
    return cases


def check_full(case):
    row = full_row(case["campaign"], case["key"])
    assert row["qualified_count"] == int(case["accepted"]), row
    assert len(row["attempts"]) == 1, row
    attempt, = row["attempts"]
    assert attempt["run_id"] == case["run_id"], row
    for field in ("evidence_error", "configured_firmware_sha256"):
        if field in case:
            assert attempt[field] == case[field], row
    if "configured_firmware_sha256" in case:
        assert attempt["config_id"] == case["config_id"], row
        assert attempt["firmware_sha256"] == FIRMWARE, row
        assert attempt["batches"] == 100 and attempt["rounds"] == 300, row


def check_campaigns(case_group, generate):
    fixture = Fixture()
    cases = generate(fixture)
    fixture.load()
    if output := os.environ.get("XPOST_ACCEPTANCE_FIXTURES"):
        Path(output).write_text(json.dumps(cases))
    for case in cases:
        check_full(case)
    print(f"Full export checked {len(cases)} {case_group} cases")


def check_standalone():
    fixture = Fixture()
    images = [
        {"mode": mode, "program": program, "firmware_sha256": FIRMWARE,
         "container_sha256": "c" * 64, "release_commit": RELEASE}
        for mode in ("aot", "jit", "rbpf") for program in WORKLOADS
    ]
    manifest = {"version": 2, "revision": REVISION, "images": images,
                "runs": 5, "batches": 100, "rounds": 3, "seed": 1}
    local = fixture.condition("exec_bench", {"exb2_full_plan": manifest})
    foreign = fixture.condition("exec_bench", {"exb2_full_plan": manifest})

    def attempt(plan, repeat, **extra):
        parameters = {"exb2_plan_id": str(plan), "deployment": images[7],
                      "deployment_boot": "100", **extra}
        status = "failed" if "failure" in extra else "complete"
        return exec_run(fixture, "aot", repeat, parameters=parameters, status=status)[0]

    first = attempt(local, 1)
    failed = attempt(local, 2, failure="fixture")
    retry = attempt(local, 2, retry_of=str(failed))
    other = attempt(foreign, 2)
    hal_build = {"hal_build": {"cargo_feature": "matmul"}}
    hal_full, _ = exec_run(fixture, "hal", 1, parameters=hal_build)
    hal_medium, _ = exec_run(
        fixture, "hal", 1, parameters={"sampling": "medium", **hal_build}, samples=1, phase="pilot",
    )
    fixture.load()

    def read(*runs):
        rows = psql(path=ANALYSIS / "standalone-exb2.sql", suite="xpost-full", revision=REVISION,
                    runs=",".join(map(str, runs)), plan_id=local)
        return {row["key"]: row for row in map(json.loads, rows)}

    mixed = read(other, first, failed)
    assert len(mixed) == 120
    assert mixed["aot/matmul/1"]["qualified_count"] == 1
    missing = mixed["aot/matmul/2"]
    assert missing["qualified_count"] == 0, missing
    others = {item["run_id"]: item for item in missing["attempts"]}
    assert others[str(other)]["evidence_error"] == "foreign plan", missing
    assert others[str(other)]["plan_id"] == str(foreign), missing
    assert others[str(other)]["expected_plan_id"] == str(local), missing
    assert others[str(failed)]["status"] == "failed", missing
    fixed = read(other, first, failed, retry)["aot/matmul/2"]
    assert fixed["qualified_count"] == 1, fixed
    assert next(item for item in fixed["attempts"] if item["run_id"] == str(retry))[
        "retry_of"
    ] == str(failed), fixed
    for suite, run, count in (("hal-full", hal_full, 40), ("medium", hal_medium, 64)):
        rows = list(map(json.loads, psql(path=ANALYSIS / "standalone-exb2.sql",
                                       suite=suite, revision=REVISION, runs=run)))
        assert len(rows) == count
        row = next(row for row in rows if row["key"] == "hal/matmul/1")
        assert row["qualified_count"] == 1 and row["attempts"][0]["run_id"] == str(run), row
    print("Standalone XPOST Full rejects a foreign plan and accepts the in-plan retry")


if __name__ == "__main__":
    if psql("SELECT current_database();") != ["revision_evidence_fixture"]:
        sys.exit("Connect to the disposable revision_evidence_fixture database.")
    if sys.argv[1:] == ["firmware"]:
        check_campaigns("firmware", firmware_cases)
    elif sys.argv[1:] == ["just-tx"]:
        check_campaigns("Just TX", just_tx_cases)
    elif not sys.argv[1:] or sys.argv[1:] == ["standalone"]:
        check_standalone()
    else:
        sys.exit("Use standalone, firmware, or just-tx.")
