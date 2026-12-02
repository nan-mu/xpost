"""Read untrimmed experiment samples and derive EXB2 timing values."""

import gzip
import json
from statistics import mean


def json_lines(path):
    open_file = gzip.open if path.suffix == ".gz" else open
    with open_file(path, "rt", encoding="utf-8") as stream:
        yield from map(json.loads, stream)


def one_exb2_run(row, count):
    mode = row["mode"]
    batches = row["batches"]
    if row["status"] != "complete" or len(batches) != count:
        raise ValueError(f"Incomplete EXB2 run {row['run_id']}")
    durations = []
    bindings = set()
    for index, batch in enumerate(batches):
        boot, hz = batch["clock_boot"], batch["clock_hz"]
        rounds = batch["completed_rounds"]
        if not (
            batch["sample_index"] == index and batch["qualified"]
            and batch.get("result_ok", True) and batch["status"] == 0
            and batch["return"] == (0 if mode == "hal" else 2)
            and batch["actual_sha256"] == batch["expected_sha256"]
            and boot == row["boot_id"] and hz == 1_000_000
            and batch["tick_bits"] == 64 and rounds == 3
            and batch["begin_tick"] <= batch["end_tick"]
        ):
            raise ValueError(f"Invalid EXB2 batch {row['run_id']}/{index}")
        durations.append((batch["end_tick"] - batch["begin_tick"]) * 1e6 / (hz * rounds))
        bindings.add((batch["input_sha256"], batch["expected_sha256"]))
    if len(bindings) != 1:
        raise ValueError(f"EXB2 input or expected output changed in {row['run_id']}")
    input_sha, expected_sha = bindings.pop()
    return {"run_id": row["run_id"], "repeat": row["repeat"], "boot_id": row["boot_id"],
            "input_sha256": input_sha, "expected_sha256": expected_sha,
            "batches": count, "rounds": count * 3, "us_per_round": mean(durations)}


def network_fields(event):
    result = event["result"]
    tx = result.get("tx") or {}
    window = result.get("host_send_ns")
    returned = tx.get("returned")
    return {
        "offered": result.get("offered_pps"),
        "legal": result.get("legal_delivery_ratio"),
        "hit": result.get("illegal_hit_ratio"),
        "loss": result.get("qualified_loss"),
        "median_ms": milliseconds(tx.get("median_ns")),
        "p95_ms": milliseconds(tx.get("p95_ns")),
        "reply_rate": returned * 1e9 / window if window and returned is not None else None,
        "ingress": result.get("tagged_ingress_pps"),
        "drop": result.get("completed_drop_pps"),
    }


def milliseconds(nanoseconds):
    if nanoseconds is None:
        return None
    return float(nanoseconds) / 1_000_000
