"""Replay PR50 against the PR48 archives and the retained DEV board records."""

import argparse
from collections import defaultdict
import hashlib
import json
from pathlib import Path
from statistics import mean, median, stdev
import struct
from uuid import UUID

from network_counters import require
from network_sample_statistics import campaign_samples
from sample_data import json_lines, one_exb2_run


NETWORK = {"firewall", "just_drop", "just_tx"}
MODES = ("hal", "aot", "jit", "rbpf")
TRACE_HEADER = struct.Struct("<HH16sIQQB4I")
TRACE_EVENT = struct.Struct("<IHBBQQ4I")
EVENT_NAMES = dict(zip((*range(1, 29), 36, 37), (
    "driver_rx", "xdp_run_enter", "xdp_action_pass", "xdp_action_drop",
    "xdp_action_tx", "xdp_action_aborted", "driver_rx_enqueued",
    "driver_rx_discarded", "driver_rx_overflow", "driver_tx_submitted",
    "driver_tx_submit_failed", "driver_tx_completed", "driver_tx_completion_failed",
    "xdp_runtime_fault", "socket_rx", "socket_discarded", "socket_delivered",
    "socket_send_queued", "socket_send_failed", "socket_address_rejected",
    "socket_send_begin", "driver_tx_enqueue_failed", "driver_rx_end",
    "driver_tx_submit_begin", "driver_normal_drop", "driver_packet_fault",
    "driver_tx_enqueued", "xdp_policy_returned", "helper_enter", "helper_leave",
)))
TRACE_PATHS = {
    ("firewall", "hit"): ((15, 16), (1, 2, 36, 37, 4, 28, 8, 25, 23)),
    ("firewall", "miss"): ((15, 17), (1, 2, 36, 37, 3, 28, 7, 23)),
    ("just_drop", "tagged"): ((15, 16), (1, 2, 4, 28, 8, 25, 23)),
    ("just_tx", "tagged"): ((15, 21, 18), (1, 2, 36, 37, 5, 28, 27, 23)),
}


def read_json(path):
    return json.loads(path.read_text())


def write_json(path, data, *, indent=2):
    path.write_text(json.dumps(data, indent=indent) + "\n")


def replay_loads(archive, shards):
    replay = campaign_samples(archive / "full-keys.jsonl.gz", shards, "all")
    loads, at_4000 = [], {}
    for row in replay["attempts"]:
        result = row["result"]
        target = row["condition"]["pps"]
        kind = row["experiment"]
        run = {
            "run_id": row["run_id"], "experiment": kind, "mode": row["mode"],
            "repeat": row["repeat_no"], "target_pps": target,
            "host_send_ns": result["host_send_ns"], "submitted": result["submitted"],
            "offered_pps": result["offered_pps"],
            "offered_minus_target_pps": result["offered_pps"] - target,
            "offered_minus_target_percent": (result["offered_pps"] / target - 1) * 100,
        }
        if kind == "firewall":
            for field in ("sent_legal", "sent_illegal", "matched_legal", "blocked_hit_delta",
                          "off_target_blacklist_hits", "legal_delivery_ratio", "illegal_hit_ratio"):
                run[field] = result[field]
        elif kind == "just_drop":
            for field in ("dut_window_ticks", "tagged_ingress", "normal_drop", "tagged_faults"):
                run[field] = result[field]
            require(run["tagged_ingress"] == run["normal_drop"], f"DROP mismatch in {run['run_id']}")
        else:
            for field in ("emitted", "rxcnt_delta", "drain_wall_ns", "lost", "loss_denominator",
                          "qualified_loss", "reply_per_send_second"):
                run[field] = result[field]
            run.update({field: result["tx"][field] for field in
                        ("returned", "duplicate", "late", "capture_qualified")})
            require(run["capture_qualified"], f"Unqualified Just TX capture in {run['run_id']}")
        loads.append(run)
    for kind, fields in (
        ("firewall", ("legal_delivery_ratio", "illegal_hit_ratio")),
        ("just_tx", ("reply_per_send_second", "qualified_loss")),
    ):
        for mode in MODES:
            cohort = [run for run in loads if (run["experiment"], run["mode"], run["target_pps"])
                      == (kind, mode, 4000)]
            require(len(cohort) == 3, f"Expected three {kind}/{mode} windows at 4000 pps")
            at_4000[f"{kind}/{mode}"] = {
                "run_ids": [run["run_id"] for run in cohort],
                **{field: mean(run[field] for run in cohort)
                   for field in ("offered_pps", "offered_minus_target_percent", *fields)},
            }
    return {"at_4000": at_4000, "runs": loads}


def decode_trace(row, artifact, summary):
    run = row["run_id"]
    obs = row["observation"]
    raw = bytes.fromhex(artifact["bytes_hex"])
    digest = hashlib.sha256(raw).hexdigest()
    # The Just TX archive stores its raw artifact ID and digest under trace.
    tx_summary = summary.get("trace")
    expected_digest = tx_summary["sha256"] if tx_summary else summary["firmware_export_sha256"]
    expected_count = len(summary["events"]) if tx_summary else summary["trace_events"]
    require(digest == artifact["sha256"] == expected_digest
            and len(raw) == int(artifact["size_bytes"]), f"Trace byte identity differs for {run}")
    if tx_summary:
        require(artifact["artifact_id"] == tx_summary["artifact_id"],
                f"Trace artifact ID differs for {run}")
    version, dictionary, source_run, epoch, boot, hz, bits, capacity, count, dropped, flags = (
        TRACE_HEADER.unpack_from(raw)
    )
    require((version, dictionary, UUID(bytes=source_run), epoch, boot, hz, bits)
            == (1, 4, UUID(run), obs["epoch"], row["boot_id"], 1_000_000, 64)
            and boot == obs["boot_id"] == summary["boot_id"], f"Trace header differs for {run}")
    require(0 < count <= capacity and count == expected_count
            and len(raw) == TRACE_HEADER.size + count * TRACE_EVENT.size
            and (dropped, flags, obs["freeze_flags"]) == (0, 0, 0),
            f"Trace completeness differs for {run}")

    mode, kind, probe = row["mode"], row["experiment"], row["condition"]["probe"]
    require((mode, kind, probe) == (summary["mode"], summary.get("experiment", "just_tx"),
                                   summary.get("probe", "tagged")),
            f"Trace condition differs for {run}")
    context = 2 if mode == "hal" else 1
    expected = TRACE_PATHS[kind, probe][0 if mode == "hal" else 1]
    require(len(expected) == count and [send[0] for send in row["sends"] if send[3]] == [1]
            and obs["result"]["outcome_proved"], f"Trace probe outcome differs for {run}")
    events = []
    prior = obs["arm_tick"]
    for ordinal, (seq, event, kind_id, ctx, tick, probe_id, span, parent, arg0, arg1) in enumerate(
        TRACE_EVENT.iter_unpack(raw[TRACE_HEADER.size:])
    ):
        require((seq, event, kind_id, ctx, probe_id, span, parent)
                == (ordinal, expected[ordinal], 3, context, 1, 0, 0)
                and prior <= tick <= obs["freeze_tick"], f"Trace event differs for {run}/{ordinal}")
        if event in (36, 37):
            require((arg0, arg1) == (1, 0), f"Unexpected Trace helper for {run}/{ordinal}")
        if tx_summary:
            require(summary["events"][ordinal] == {"id": event, "tick": tick,
                                                   "arg0": arg0, "arg1": arg1},
                    f"Trace archive event differs for {run}/{ordinal}")
        events.append({"event_id": event, "name": EVENT_NAMES[event], "tick": tick,
                       "since_first_us": tick - (events[0]["tick"] if events else tick),
                       "arg0": arg0, "arg1": arg1})
        prior = tick
    return {"run_id": run, "artifact_id": artifact["artifact_id"], "sha256": digest,
            "mode": mode, "experiment": kind, "probe": probe, "probe_seq": 1,
            "boot": boot, "epoch": epoch, "clock_hz": hz, "clock_bits": bits,
            "dictionary": dictionary, "arm_tick": obs["arm_tick"], "freeze_tick": obs["freeze_tick"],
            "start": events[0]["name"], "end": events[-1]["name"],
            "interval_us": events[-1]["since_first_us"], "events": events}


def replay_traces(archive, shards, artifacts, admitted):
    trace_ids = {run for key, run in admitted.items()
                 if key.split("/")[0] in NETWORK and "/trace/" in key}
    originals = {a["run_id"]: a for a in artifacts}
    summaries = {s["run_id"]: s
                 for filename in ("hal-aot-verified-traces.json", "jit-rbpf-verified-traces.json")
                 for s in read_json(archive / filename)}
    require(trace_ids == originals.keys() == summaries.keys() and len(trace_ids) == 16,
            "Trace IDs disagree with the Full settlement")
    traces = []
    for shard in shards:
        for row in json_lines(shard):
            run = row["run_id"]
            if run in trace_ids:
                traces.append(decode_trace(row, originals[run], summaries[run]))
    require(len(traces) == len({row["run_id"] for row in traces}) == len(trace_ids),
            "Expected every accepted Trace exactly once")
    return sorted(traces, key=lambda t: (t["experiment"], t["probe"], MODES.index(t["mode"])))


def batch_timing(run, boot, batches):
    # sample_index is zero-based. Use physical batch numbering for the parity split.
    values = [batch["end_tick"] - batch["begin_tick"] for batch in batches]
    later = values[1:]
    return {"run_id": run, "boot": boot, "batches": len(values), "first_us": values[0],
            "first_unique_max": bool(later) and values[0] > max(later), "maximum_us": max(values),
            "later_even_median_us": median(values[1::2]) if later else None,
            "later_odd_median_us": median(values[2::2]) if len(later) > 1 else None,
            "all_mean_us_per_round": mean(values) / 3,
            "later_mean_us_per_round": mean(later) / 3 if later else None}


def timing_groups(groups):
    output = []
    for key, rows in sorted(groups.items()):
        cohort = {"cohort": key, "runs": rows}
        for field in ("all_mean_us_per_round", "later_mean_us_per_round"):
            values = [row[field] for row in rows if row[field] is not None]
            cohort[field] = {"mean": mean(values) if values else None,
                             "sample_sd": stdev(values) if len(values) > 1 else None}
        output.append(cohort)
    return output


def replay_timing(archive, admitted, dev_dir):
    sets = (
        ("full", archive / "full-exb2-batches.jsonl.gz", admitted, 100),
        ("scale", archive / "scale/scale-batches.jsonl.gz",
         read_json(archive / "scale/settlement.json")["accepted_run_ids"], 5),
    )
    output = {}
    for suite, path, keys, count in sets:
        allowed = {value for key, value in keys.items()
                   if suite == "scale" or key.startswith("exec_bench/")}
        groups = defaultdict(list)
        bindings = defaultdict(set)
        hal_first_count = 0
        seen = set()
        for row in json_lines(path):
            run = row["run_id"]
            if run not in allowed:
                continue
            require(run not in seen, f"Duplicate selected EXB2 run {run}")
            seen.add(run)
            row["batches"].sort(key=lambda batch: batch["sample_index"])
            facts = one_exb2_run(row, count)
            workload, size, mode = row["workload"], str(row["n"]), row["mode"]
            ticks = batch_timing(run, row["boot_id"], row["batches"])
            if mode == "hal":
                hal_first_count += ticks["first_unique_max"]
            if workload in ("strcmp", "matmul") and mode in ("hal", "aot"):
                bindings[workload, size].add((facts["input_sha256"], facts["expected_sha256"]))
                groups[workload, size, mode].append(ticks)
        require(seen == allowed, f"Missing selected {suite} EXB2 runs")
        require(all(len(pair) == 1 for pair in bindings.values()), f"{suite} input or golden changed")
        output[suite] = {"accepted_runs": len(seen), "hal_first_unique_max_runs": hal_first_count,
                         "comparison": timing_groups(groups)}
    dev_groups = defaultdict(list)
    condition_for = {
        row["run_id"]: value["condition"]
        for value in read_json(dev_dir / "timing.json")["conditions"] for row in value["run_values"]
    }
    for run in json_lines(dev_dir / "runs.jsonl.gz"):
        batches = sorted(run["batches"], key=lambda b: b["sample_index"])
        require(run["mode"] == "hal" and run["workload"] == "strcmp" and run["complete"]
                and len(batches) == run["expected_batches"]
                and run["tick_hz"] == 1_000_000 and run["tick_bits"] == 64 and run["rounds"] == 3
                and all(b["golden_match"] and b["output_bytes"] == 8258
                        and b["output_sha256"] == run["golden_sha256"]
                        and b["boot_id"] == run["boot"] and b["execution_return"] == 0
                        and b["end_tick"] > b["begin_tick"] and b["sample_index"] == i
                        for i, b in enumerate(batches)), f"Invalid DEV run {run['run_id']}")
        dev_groups[condition_for.pop(run["run_id"]), str(run["boot"])].append(
            batch_timing(run["run_id"], run["boot"], batches)
        )
    require(not condition_for, "Missing saved DEV runs")
    output["dev"] = {"raw_runs": sum(map(len, dev_groups.values())),
                     "comparison": timing_groups(dev_groups)}
    return output


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("archive", type=Path)
    parser.add_argument("trace_bytes", type=Path)
    parser.add_argument("dev", type=Path)
    parser.add_argument("output", type=Path)
    args = parser.parse_args()
    args.output.mkdir(parents=True, exist_ok=True)
    admitted = read_json(args.archive / "full-settlement.json")["accepted_run_ids"]
    shards = sorted(args.archive.glob("network-full-*.jsonl.gz"))
    load = replay_loads(args.archive, shards)
    write_json(args.output / "network-4000.json", load["at_4000"])
    with (args.output / "network-runs.jsonl").open("w") as stream:
        for record in load["runs"]:
            stream.write(json.dumps(record, separators=(",", ":")) + "\n")
    write_json(args.output / "network-traces.json",
               replay_traces(args.archive, [s for s in shards if "-trace." in s.name],
                             read_json(args.trace_bytes), admitted))
    write_json(args.output / "exb2-timing.json", replay_timing(args.archive, admitted, args.dev))


if __name__ == "__main__":
    main()
