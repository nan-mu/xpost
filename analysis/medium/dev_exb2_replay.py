"""Validate the retained fixed-input HAL strcmp DEV runs before timing them."""

import hashlib
import json
import struct
from uuid import UUID

from network_counters import read_snapshot, require
from sample_data import json_lines


CONDITION_COUNTS = {
    "baseline_pilot": (1, 1),
    "flash_baseline": (5, 24),
    "flash_irq_masked": (5, 24),
    "flash_inlined": (5, 24),
    "iram_inlined": (5, 24),
    "final_iram_pilot": (1, 1),
}


def fixed_strcmp_digests():
    """Build the fixed EXB2 v2 vectors without reading the captured digests."""
    request = bytearray(64) + bytearray(b"\xcc" * (8258 - 64))
    request[:8] = b"EXB2\x02\0\x40\0"
    struct.pack_into("<8I", request, 8, 6, 4, 3, 0, 1, 10, 0, 0xffff_ffff)
    request[64:74] = b"abcz\0abdz\0"
    golden = request.copy()
    struct.pack_into("<5I", golden, 36, 0, 3, 0xffff_ffff, 3, 0x664c_e84e)
    return hashlib.sha256(request).hexdigest(), hashlib.sha256(golden).hexdigest()


def validate_run(run, condition, repeat, request_digest, golden_digest):
    run_id = run["run_id"]
    count = condition["batches_per_run"]
    for field, expected in (
        ("mode", "hal"), ("workload", "strcmp"), ("selection", "dev"),
        ("n", 4), ("rounds", 3), ("buffer_bytes", 8258),
        ("firmware_profile", "exec-bench-hal-strcmp"),
        ("firmware_sha256", condition["firmware_sha256"]), ("boot", condition["boot"]),
        ("repeat", repeat), ("tick_hz", 1_000_000), ("tick_bits", 64),
        ("request_sha256", request_digest), ("golden_sha256", golden_digest),
        ("complete", True), ("clock_advanced", True), ("issues", []),
    ):
        require(run.get(field) == expected, f"DEV run {run_id}: {field} mismatch")
    batches = sorted(run["batches"], key=lambda batch: batch["sample_index"])
    require(run["expected_batches"] == len(batches) == count, f"DEV run {run_id}: batch count mismatch")

    try:
        raw = bytes.fromhex(run["metrics_hex"])
        baseline, offset = read_snapshot(raw, 0, 1)
        final, end = read_snapshot(raw, offset, 2)
    except (KeyError, ValueError, TypeError, IndexError, struct.error) as error:
        raise ValueError(f"DEV run {run_id}: malformed Metrics snapshots") from error
    require(end == len(raw), f"DEV run {run_id}: trailing Metrics bytes")
    for snapshot in (baseline, final):
        require(snapshot.run == UUID(run_id), f"DEV run {run_id}: Metrics run_id mismatch")
        require(snapshot.boot == run["boot"] != 0, f"DEV run {run_id}: Metrics boot mismatch")
        require(snapshot.profile.hex() == run["firmware_sha256"],
                f"DEV run {run_id}: Metrics firmware_sha256 mismatch")
        require(snapshot.hz == run["tick_hz"] and snapshot.bits == run["tick_bits"],
                f"DEV run {run_id}: Metrics clock mismatch")
    require(baseline.epoch == final.epoch != 0, f"DEV run {run_id}: Metrics epoch mismatch")
    require(baseline.counters.keys() == final.counters.keys(),
            f"DEV run {run_id}: Metrics counter definitions changed")
    delta = {name: value - baseline.counters[name] for name, value in final.counters.items()}
    require(all(value >= 0 for value in delta.values()),
            f"DEV run {run_id}: Metrics counter decreased")
    for counter, expected in (("invocations", count), ("action_pass", count),
                              ("action_aborted", 0), ("action_drop", 0), ("action_tx", 0)):
        require(delta.get(f"exec_batch_{counter}") == expected,
                f"DEV run {run_id}: Metrics exec_batch_{counter} delta mismatch")

    previous_end = baseline.tick
    for index, batch in enumerate(batches):
        label = f"DEV run {run_id}, batch {index}"
        require(batch["sample_index"] == index, f"{label}: sample_index mismatch")
        require(batch["boot_id"] == baseline.boot, f"{label}: boot_id mismatch")
        require(previous_end <= batch["begin_tick"] <= batch["end_tick"] <= final.tick,
                f"{label}: outside the ordered Metrics clock window")
        require(batch["execution_return"] == 0, f"{label}: execution_return mismatch")
        require(batch["output_bytes"] == 8258 and batch["output_sha256"] == golden_digest
                and batch["golden_match"] is True, f"{label}: complete output does not match golden")
        previous_end = batch["end_tick"]
    require(any(batch["end_tick"] > batch["begin_tick"] for batch in batches),
            f"DEV run {run_id}: execution clock never advanced")
    return batches


def verified_dev_runs(dev_dir):
    manifest = json.loads((dev_dir / "timing.json").read_text())
    roster = {}
    seen_conditions = set()
    for condition in manifest["conditions"]:
        name = condition["condition"]
        shape = (condition["runs"], condition["batches_per_run"])
        require(name not in seen_conditions and CONDITION_COUNTS.get(name) == shape
                and len(condition["run_values"]) == shape[0] and condition["mode"] == "hal",
                f"DEV condition {name}: unexpected selection or sample counts")
        seen_conditions.add(name)
        for repeat, row in enumerate(condition["run_values"]):
            run_id = row["run_id"]
            require(run_id not in roster, f"DEV run {run_id}: duplicate in condition manifest")
            roster[run_id] = (condition, repeat, row)
    require(seen_conditions == CONDITION_COUNTS.keys()
            and manifest["runs"] == len(roster)
            and manifest["batches"] == sum(cond["batches_per_run"] for cond, _, _ in roster.values())
            and manifest["tick_hz"] == 1_000_000 and manifest["rounds_per_batch"] == 3,
            "DEV manifest totals or sampling clock changed")

    digests = fixed_strcmp_digests()
    for run in json_lines(dev_dir / "runs.jsonl.gz"):
        run_id = run["run_id"]
        require(run_id in roster, f"DEV run {run_id}: unexpected or repeated archive record")
        condition, repeat, timing = roster.pop(run_id)
        yield condition, timing, validate_run(run, condition, repeat, *digests)
    require(not roster, f"Missing DEV archive runs: {', '.join(roster)}")
