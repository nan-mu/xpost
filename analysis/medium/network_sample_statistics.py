"""Recompute the network plot inputs from persisted send, capture and DUT data."""

import argparse
from collections import defaultdict
import json
from pathlib import Path
import re
from statistics import mean, stdev
from uuid import UUID

from network_counters import require, snapshots
from sample_data import json_lines, network_fields


def divide(num, den):
    return num / den if den else None


def by_second(value, ns):
    return divide(value * 1e9, ns)


def tx_result(row, sends, observation):
    captures = row["captures"]
    complete = (
        len(captures) == 2 and {p["direction"] for p in captures} == {"tx", "rx"}
        and len({(p["artifact_id"], p["clock_id"], p["precision"]) for p in captures}) == 1
        and all(p["complete"] and p["listening"] and p["exited_by_controller"]
                and p["exit_code"] == 0 and p["kernel_dropped"] == 0 for p in captures)
    )
    ledgers = {"tx": defaultdict(list), "rx": defaultdict(list)}
    damaged = unknown = out_of_order = 0
    previous = None
    precision = captures[0]["precision"] if captures else None
    for packet in row["packets"]:
        direction, _, _, seq, sec, subsec, hz, cap, original, uuid, identity, body, status = packet
        if not uuid or seq not in sends:
            unknown += 1
            continue
        if not (identity and body and status == "ok" and hz == precision and cap == original):
            damaged += 1
            continue
        if direction == "rx":
            out_of_order += previous is not None and seq < previous
            previous = seq
        ledgers[direction][seq].append(sec * 10**9 + subsec * (10**9 // hz))
    counts = [
        int(match.group(1)) for capture in captures
        if (match := re.search(r"(?m)^(\d+) packets? captured$", capture["stderr_text"]))
    ]
    unattributed = counts[0] - len(row["packets"]) + unknown if counts and len(set(counts)) == 1 else None
    if unattributed is not None:
        require(unattributed >= unknown, f"Capture count disagrees with packet facts in {row['run_id']}")
    cutoff = observation["drain_wall_ns"]
    rtts = []
    returned = duplicates = late = emitted = 0
    qualified = bool(complete and cutoff is not None and sends and not damaged and not unknown)
    for seq, send in sends.items():
        txs = ledgers["tx"][seq]
        replies = ledgers["rx"][seq]
        emitted += bool(txs)
        if cutoff is None:
            continue
        on_time = [ns for ns in replies if ns <= cutoff]
        returned += bool(on_time)
        duplicates += max(len(on_time) - 1, 0)
        late += len(replies) - len(on_time)
        valid_clock = len(txs) == 1 and send[2] <= txs[0] + 10**9 // precision and txs[0] <= cutoff
        valid_clock &= not on_time or bool(txs and txs[0] <= min(on_time))
        qualified &= valid_clock
        if valid_clock and on_time:
            rtts.append(min(on_time) - txs[0])
    rtts = sorted(rtts) if qualified else []
    count = len(rtts)
    median = (rtts[(count - 1) // 2] + rtts[count // 2]) // 2 if count else None
    p95 = rtts[(95 * count + 99) // 100 - 1] if count else None
    loss = len(sends) - returned if qualified else None
    return {
        "qualified_loss": divide(loss, len(sends)) if loss is not None else None,
        "lost": loss, "loss_denominator": len(sends) if qualified else None,
        "reply_per_send_second": by_second(returned, row["send_elapsed_ns"]) if qualified else None,
        "tx": {"returned": returned if cutoff is not None else None, "duplicate": duplicates,
               "late": late, "median_ns": median, "p95_ns": p95,
               "valid_rtt": count, "capture_qualified": qualified},
        "capture_complete": complete, "unattributed_capture_records": unattributed,
        "kernel_drops": max((p["kernel_dropped"] for p in captures
                             if p["kernel_dropped"] is not None), default=None),
        "damaged": damaged, "emitted": emitted, "out_of_order_replies": out_of_order,
    }


def derive(row):
    """Use measured time in each clock domain for that domain's rates."""
    observation = row["observation"]
    if observation is None:
        raise ValueError(f"No network observation for {row['run_id']}")
    sends = {s[0]: s for s in row["sends"] if s[3]}
    require(len(sends) == sum(s[3] for s in row["sends"]), "Duplicate send sequence")
    window = row["send_elapsed_ns"]
    result = {"submitted": len(sends), "send_failed": len(row["sends"]) - len(sends),
              "host_send_ns": window, "offered_pps": by_second(len(sends), window)}
    kind = row["experiment"]
    if kind == "firewall":
        condition = row["condition"]
        hit_ip = (condition["medium_identity"]["input"]["firewall_hit"]
                  if "medium_identity" in condition else condition["blacklist"][0])
        before, after = observation["before_blacklist"], observation["after_blacklist"]
        delta = {ip: after[ip] - value for ip, value in before.items()}
        require(before.keys() == after.keys() and min(delta.values()) >= 0, "Invalid blacklist delta")
        hit = delta.pop(hit_ip)
        legal = sum(s[4] == "legal" for s in sends.values())
        illegal = sum(s[4] == "illegal" for s in sends.values())
        # Match the generator selected by the runner's network plan. Full
        # reserves separate token ranges for legal and illegal probes.
        seed = int.from_bytes(UUID(row["run_id"]).bytes[:8], "little")
        legal_sequences = [send[0] for send in sends.values() if send[4] == "legal"]
        if condition.get("medium_identity", {}).get("volume") == "all":
            salt = seed % 32_767
            legal_tokens = {(salt + seq // 10) % 32_767 + 1 for seq in legal_sequences}
        else:
            salt = seed & 0xffff
            legal_tokens = {(salt + seq - 1) % 65_535 + 1 for seq in legal_sequences}
        observed = set(observation["firewall_tokens"])
        require(len(legal_tokens) == legal and observed <= legal_tokens,
                f"Firewall token does not match submitted legal probes in {row['run_id']}")
        matched = len(observed)
        result.update(sent_legal=legal, sent_illegal=illegal, matched_legal=matched,
                      blocked_hit_delta=hit, off_target_blacklist_hits=sum(delta.values()),
                      legal_delivery_ratio=divide(matched, legal), illegal_hit_ratio=divide(hit, illegal),
                      legal_delivery_pps=by_second(matched, window))
    elif kind == "just_drop":
        ticks, counters = snapshots(bytes.fromhex(row["network_metrics"]), row, observation)
        stem = "tagged_socket_" if row["mode"] == "hal" else "tagged_driver_"
        ingress = counters[stem + "rx"]
        normal = counters[stem + ("discarded" if row["mode"] == "hal" else "normal_drop")]
        result.update(dut_window_ticks=ticks, tagged_ingress=ingress, normal_drop=normal,
                      ingress_minus_normal_drop=ingress-normal, tagged_faults=counters[stem + "fault"],
                      tagged_ingress_pps=(ingress/ticks)*1e6, completed_drop_pps=(normal/ticks)*1e6)
    elif kind == "just_tx":
        result.update(tx_result(row, sends, observation))
        if "rxcnt_before" in observation or "rxcnt_after" in observation:
            before, after = observation["rxcnt_before"], observation["rxcnt_after"]
            result["rxcnt_delta"] = after - before if None not in (before, after) and after >= before else None
        elif row.get("network_metrics"):
            _, counters = snapshots(bytes.fromhex(row["network_metrics"]), row, observation)
            name = "tagged_socket_rx" if row["mode"] == "hal" else "tagged_driver_rx"
            result["tx"]["tagged_ingress"] = counters[name]
        result["drain_wall_ns"] = observation["drain_wall_ns"]
    return result


def check_summary(row, result):
    existing = row["observation"]["result"]
    for key in result.keys() & existing.keys():
        value, old = result[key], existing[key]
        if isinstance(value, dict):
            check_summary({"run_id": row["run_id"], "observation": {"result": old}}, value)
        else:
            require(value == old, f"Summary differs for {row['run_id']}/{key}: {value} != {old}")


def group_values(events):
    groups = defaultdict(list)
    for event in events:
        fields = network_fields(event)
        result = event["result"]
        fields.update({key: result.get(key) for key in
                       ("submitted", "send_failed", "lost", "loss_denominator", "legal_delivery_pps",
                        "sent_legal", "sent_illegal", "matched_legal", "blocked_hit_delta",
                        "tagged_ingress", "normal_drop", "ingress_minus_normal_drop", "emitted",
                        "damaged", "out_of_order_replies", "unattributed_capture_records", "kernel_drops")})
        tx = result.get("tx", {})
        fields.update(returned=tx.get("returned"), duplicate=tx.get("duplicate"),
                      late=tx.get("late"), rtt_samples=tx.get("valid_rtt"))
        groups[event["experiment"], event["mode"], event["condition"]["pps"]].append(
            {"run_id": event["run_id"], "repeat": event["repeat_no"], "values": fields}
        )
    rows = []
    for (experiment, mode, pps), runs in sorted(groups.items()):
        stats = {}
        for field in runs[0]["values"]:
            values = [run["values"][field] for run in runs if run["values"][field] is not None]
            stats[field] = {"count": len(values), "mean": mean(values) if values else None,
                            "sample_sd": stdev(values) if len(values) > 1 else None}
        rows.append({"experiment": experiment, "mode": mode, "pps": pps, "runs": runs,
                     "statistics": stats})
    return rows


def campaign_samples(keys, shards, volume):
    selected = {}
    for key in json_lines(keys):
        if not key["planned"] or key["qualified_count"] != 1 or "/metrics/" not in key["key"]:
            continue
        experiment, mode, _, rate, repeat = key["key"].split("/")
        if experiment == "exec_bench":
            continue
        run, = [item for item in key["attempts"] if item["compatible"] and item["qualified"]]
        require(run["run_id"] not in selected, f"Repeated accepted run {run['run_id']}")
        selected[run["run_id"]] = (experiment, mode, int(rate), int(repeat))
    accepted = dict(selected)
    events = []
    for shard in shards:
        for row in json_lines(shard):
            run_id = row["run_id"]
            if run_id not in selected:
                require(run_id not in accepted, f"Repeated sample run {run_id}")
                continue
            experiment, mode, rate, repeat = selected.pop(run_id)
            require((row["experiment"], row["mode"], row["condition"]["pps"], row["repeat"])
                    == (experiment, mode, rate, repeat), f"Sample identity differs for {run_id}")
            result = derive(row)
            check_summary(row, result)
            events.append({"experiment": experiment, "mode": mode, "variant": "metrics",
                           "repeat_no": repeat, "condition": {"pps": rate}, "run_id": run_id,
                           "result": result})
    require(not selected, f"Missing sample rows for {list(selected)}")
    runs_per_condition = 3 if volume == "all" else 2
    rates = [400,600,800,1000,1200,1400,1600,2000,2400,2800,3200,3600,4000] if volume == "all" else [400,1400,4000]
    modes = ["hal", "aot", "jit", "rbpf"]
    expected = {(e, m, p, r) for e in ("firewall", "just_drop", "just_tx") for m in modes
                for p in rates for r in range(1, runs_per_condition + 1)}
    require(set(accepted.values()) == expected and len(accepted) == len(expected),
            "Accepted network keys do not cover the campaign")
    return {"volume": volume, "stage": "campaign", "rates": rates, "modes": modes,
            "send_s": 30 if volume == "all" else 5, "observe_s": 1 if volume == "all" else 0.25,
            "accepted_run_ids": {"/".join(map(str, key)): run_id for run_id, key in accepted.items()},
            "attempts": sorted(events, key=lambda r: (r["experiment"], r["mode"],
                                                     r["condition"]["pps"], r["repeat_no"]))}


if __name__ == "__main__":
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("volume", choices=("all", "medium"))
    parser.add_argument("keys", type=Path)
    parser.add_argument("samples", type=Path, nargs="+")
    parser.add_argument("--plots", type=Path, required=True, help="Write input for plot.py")
    parser.add_argument("--table", type=Path, required=True, help="Write every run and group value")
    args = parser.parse_args()
    plot_input = campaign_samples(args.keys, args.samples, args.volume)
    args.plots.write_text(json.dumps(plot_input, indent=2) + "\n")
    args.table.write_text(json.dumps(group_values(plot_input["attempts"]), indent=2) + "\n")
