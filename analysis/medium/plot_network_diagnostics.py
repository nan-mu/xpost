"""Compare paired AOT Just TX runs and export the raw lookup histogram values."""

import argparse
from collections import defaultdict
import json
from pathlib import Path
from struct import unpack_from

from plot import network_fields, plt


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


if __name__ == "__main__":
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("readback", type=Path)
    parser.add_argument("figure", type=Path)
    parser.add_argument("decoded", type=Path)
    args = parser.parse_args()
    rows = [json.loads(line) for line in args.readback.read_text().splitlines()]
    for row in rows:
        if row["report"] is not None:
            row["decoded"] = decode_report(row.pop("report"))
        if row["condition"].get("clock_probe") is not None:
            row["clock_calibration"] = clock_probe(row["condition"]["clock_probe"])
    args.decoded.write_text(json.dumps(rows, indent=2) + "\n")
    paired_tx(rows, args.figure)
