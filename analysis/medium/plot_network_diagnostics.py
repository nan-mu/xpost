"""Compare paired AOT Just TX runs and export the raw lookup histogram values."""

import argparse
from collections import defaultdict
import json
from pathlib import Path
from struct import unpack_from

from plot import network_fields, plt
from network_sample_statistics import check_summary, derive
from sample_data import json_lines


def decode_report(hex_report):
    data = bytes.fromhex(hex_report)
    if len(data) != 2152:
        raise ValueError("Unexpected Counter + Aggregate + Gauge report length")
    counters = {name: unpack_from("<I", data, four_byte_word * 4)[0] for name, four_byte_word in {
        "ingress": 0, "enqueued": 16, "claim_failures": 17, "ring_failures": 18,
        "driver_no_mem": 22, "pending_peak": 42, "in_flight_peak": 43,
    }.items()}
    lookup = {}
    for slot, name in ((8, "hit"), (9, "miss"), (10, "timer_empty")):
        count, total, first, last, low, width, *buckets = unpack_from("<22Q", data, 184 + 176 * slot)
        if sum(buckets) != count:
            raise ValueError(f"Invalid {name} histogram count")
        lookup[name] = {
            "count": count, "total_us": total, "min_us": first, "max_us": last,
            "low": low, "width": width, "buckets": buckets,
        }
    return {"counters": counters, "lookup": lookup}


def clock_probe(sample):
    hz, fastest, slowest, largest_us_read_delta, us100, ticks100, us2000, ticks2000, completed = sample
    if hz <= 0 or completed != 2 or not 0 < us100 < us2000 or not 0 < ticks100 < ticks2000:
        raise ValueError("Incomplete hardware clock probe")
    return {
        "raw_hz": hz,
        "raw_tick_ns": 1e9 / hz,
        "exported_tick_ns": 1000,
        "read_pair_raw_ticks": [fastest, slowest],
        "largest_us_read_delta": largest_us_read_delta,
        "intervals": [
            {"timer_group_nominal_us": period, "raw_elapsed_us": ticks * 1e6 / hz,
             "exported_elapsed_us": observed}
            for period, ticks, observed in ((100, ticks100, us100), (2000, ticks2000, us2000))
        ],
    }


def paired_tx(rows, output):
    cases = defaultdict(dict)
    for row in rows:
        c = row["condition"]
        if row["status"] != "complete" or c["comparison"] != "tx_copy":
            continue
        key = (c["pps"], row["repeat"], row["mode"])
        arm = cases[key]
        if c["tx_copy"] in arm:
            raise ValueError(f"Duplicate diagnostic condition {key}")
        arm[c["tx_copy"]] = row
    fig, axes = plt.subplots(4, 1, figsize=(8, 8), sharex=True, layout="constrained")
    fields = {
        "loss": "Qualified loss (%)", "reply_rate": "Unique replies per send second",
        "median_ms": "Median RTT (ms)", "p95_ms": "95th-percentile RTT (ms)",
    }
    counts = defaultdict(int)
    for (rate, repeat, mode), pair in sorted(cases.items()):
        if pair.keys() != {False, True}:
            continue
        control, copy = pair[False], pair[True]
        def identity(row):
            return {k: v for k, v in row["condition"].items() if k != "tx_copy"}
        if identity(control) != identity(copy) or control["boot_id"] != copy["boot_id"] or mode != "aot":
            raise ValueError(f"Paired identity mismatch at {rate} PPS, repeat {repeat}")
        counts[rate] += 1
        left, right = [network_fields({"result": x["observation"]["result"]}) for x in (control, copy)]
        for ax, (field, label) in zip(axes, fields.items()):
            if left[field] is not None and right[field] is not None:
                factor = 100 if field == "loss" else 1
                xs = [rate - 38 + 8 * repeat, rate + 14 + 8 * repeat]
                ys = [factor * left[field], factor * right[field]]
                ax.plot(xs, ys, color="#777777", linewidth=.7)
                ax.scatter(xs[0], ys[0], color="#22577a", marker="o")
                ax.scatter(xs[1], ys[1], color="#a13318", marker="^")
            ax.set_ylabel(label)
            ax.yaxis.grid(True, alpha=.18)
    rates = [1400, 1600, 2000, 2400]
    axes[-1].set_xticks(rates, [f"{rate}\n{counts[rate]}/3 pairs" for rate in rates])
    axes[-1].set_xlabel("Target offered rate (packets/s)")
    axes[0].scatter([], [], label="Zero-copy", color="#22577a", marker="o")
    axes[0].scatter([], [], label="Copy", color="#a13318", marker="^")
    axes[0].legend(frameon=False)
    fig.suptitle("AOT Just TX paired diagnostic")
    fig.savefig(output, dpi=180)
    plt.close(fig)


def arm_values(row):
    values = {
        **network_fields({"result": row["observation"]["result"]}),
        **row["decoded"]["counters"],
    }
    for label, hist in row["decoded"]["lookup"].items():
        count = hist["count"]
        values[f"{label}_count"] = count
        values[f"{label}_mean_us"] = hist["total_us"] / count if count else None
    obs = row["observation"]
    before, after = obs.get("tx_ownership_before"), obs.get("tx_ownership_after")
    if before is not None and after is not None:
        for index, name in enumerate(("rx_released_early", "rx_released_on_retire",
                                      "copy_buffers_freed", "copy_alloc_failed"), start=1):
            values[name] = (after[index] - before[index]) % 2**32
    return values


def paired_differences(rows):
    slots = defaultdict(dict)
    for row in rows:
        if row["status"] != "complete":
            continue
        c = row["condition"]
        field = c["comparison"]
        key = row["mode"], row["experiment"], field, c["pps"], row["repeat"]
        if c[field] in slots[key]:
            raise ValueError(f"Duplicate diagnostic arm {key}")
        slots[key][c[field]] = row
    expected = {
        ("aot", experiment, comparison, rate, repeat)
        for experiment, comparison, rates in (
            ("firewall", "lookup_timing", (400, 1400, 4000)),
            ("just_tx", "tx_copy", (1400, 1600, 2000, 2400)),
        )
        for rate in rates for repeat in range(1, 4)
    }
    # Retain complete historical plans that timed the Just TX counter.
    legacy = {("aot", "just_tx", "lookup_timing", 1400, repeat) for repeat in range(1, 4)}
    if slots.keys() != expected and slots.keys() != expected | legacy:
        raise ValueError("Diagnostic pairs do not cover the planned conditions")
    output = []
    for (mode, experiment, field, rate, repeat), runs in sorted(slots.items()):
        if runs.keys() != {False, True}:
            raise ValueError(f"Missing paired arm for {experiment}/{field}/{rate}/{repeat}")
        control, treatment = runs[False], runs[True]
        same_condition = all(
            {k: v for k, v in row["condition"].items() if k != field}
            == {k: v for k, v in control["condition"].items() if k != field}
            for row in (control, treatment)
        )
        if not same_condition or control["boot_id"] != treatment["boot_id"]:
            raise ValueError(f"Paired identity differs for {experiment}/{field}/{rate}/{repeat}")
        lval, rval = [arm_values(row) for row in (control, treatment)]
        delta = {
            name: rval[name] - lval[name] if lval[name] is not None and rval[name] is not None else None
            for name in lval.keys() & rval.keys()
        }
        output.append({
            "mode": mode, "experiment": experiment, "comparison": field, "pps": rate, "repeat": repeat,
            "control": {"run_id": control["run_id"], "values": lval},
            "treatment": {"run_id": treatment["run_id"], "values": rval},
            "treatment_minus_control": delta,
        })
    return output


if __name__ == "__main__":
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("readback", type=Path)
    parser.add_argument("figure", type=Path)
    parser.add_argument("decoded", type=Path)
    parser.add_argument("--samples", type=Path, nargs="+", help="Recompute rates from packet samples")
    parser.add_argument("--pairs", type=Path, help="Write the paired differences by condition")
    args = parser.parse_args()
    rows = list(json_lines(args.readback))
    if args.samples:
        arms = {row["run_id"]: row for row in rows if row["status"] == "complete"}
        for path in args.samples:
            for sample in json_lines(path):
                if sample["status"] != "complete":
                    continue
                arm = arms.pop(sample["run_id"])
                if (arm["condition"], arm["mode"], arm["boot_id"]) != (
                    sample["condition"], sample["mode"], sample["boot_id"]
                ):
                    raise ValueError(f"Diagnostic sample identity differs for {sample['run_id']}")
                derived = derive(sample)
                check_summary(sample, derived)
                arm["observation"]["result"] = derived
        if arms:
            raise ValueError(f"Missing samples for diagnostic arms {list(arms)}")
    for row in rows:
        if row["report"] is not None:
            row["decoded"] = decode_report(row.pop("report"))
        if row["condition"].get("clock_probe") is not None:
            row["clock_calibration"] = clock_probe(row["condition"]["clock_probe"])
    args.decoded.write_text(json.dumps(rows, indent=2) + "\n")
    if args.pairs:
        args.pairs.write_text(json.dumps(paired_differences(rows), indent=2, sort_keys=True) + "\n")
    paired_tx(rows, args.figure)
