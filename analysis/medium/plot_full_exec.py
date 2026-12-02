"""Plot Full EXB2 run means from the independent full-keys.sql readback."""

import argparse
import json
import statistics
from collections import defaultdict
from pathlib import Path

from plot import STYLES, plt
from sample_data import json_lines, one_exb2_run


WORKLOADS = ("noop", "prime", "log2", "copy", "fletcher32", "bsort", "strcmp", "matmul")
HATCHES = ("", "//", "\\", "..")


def accepted_runs(source, samples=None):
    groups = defaultdict(list)
    seen = set()
    recorded = None
    if samples:
        recorded = {}
        for row in json_lines(samples):
            if row["run_id"] in recorded:
                raise ValueError(f"Repeated Full sample run {row['run_id']}")
            recorded[row["run_id"]] = row
    for row in json_lines(source):
        experiment, mode, variant, program, repeat = row["key"].split("/")
        if not row["planned"] or experiment != "exec_bench" or variant != "metrics":
            continue
        if (mode not in STYLES or program not in WORKLOADS
                or not 1 <= int(repeat) <= 5 or row["key"] in seen):
            raise ValueError(f"Invalid Full key {row['key']}")
        seen.add(row["key"])
        if row["qualified_count"] != 1:
            continue
        qualified = [run for run in row["attempts"] if run["compatible"] and run["qualified"]]
        if len(qualified) != 1:
            raise ValueError(f"Inconsistent accepted run for {row['key']}")
        attempt = qualified[0]
        if recorded is None:
            runs = {"run_id": attempt["run_id"], "repeat": int(repeat),
                    "us_per_round": float(attempt["us_per_round"])}
        else:
            record = recorded.pop(attempt["run_id"])
            if (record["mode"], record["workload"], record["repeat"]) != (mode, program, int(repeat)):
                raise ValueError(f"EXB2 sample identity differs for {row['key']}")
            runs = one_exb2_run(record, 100)
            if abs(runs["us_per_round"] - float(attempt["us_per_round"])) > 1e-9:
                raise ValueError(f"EXB2 sample timing differs for {row['key']}")
        groups[mode, program].append(runs)
    if samples and (
        sum(map(len, groups.values())) != 160 or
        any(row["status"] == "complete" for row in recorded.values())
    ):
        raise ValueError("Full EXB2 samples and the 160 qualified keys differ")
    return groups


def group_means(groups):
    return {group: [run["us_per_round"] for run in runs] for group, runs in groups.items()}


def run_means(source):
    return defaultdict(list, group_means(accepted_runs(source)))


def value_table(groups):
    table = []
    for (mode, workload), runs in sorted(groups.items()):
        values = [run["us_per_round"] for run in runs]
        table.append({"mode": mode, "workload": workload, "runs": runs,
                      "mean_us_per_round": statistics.mean(values),
                      "sample_sd_us_per_round": statistics.stdev(values) if len(values) > 1 else None})
    return table


def plot_exec(groups, output):
    fig, (overview, detail) = plt.subplots(
        2, 1, figsize=(10.4, 6.4), sharex=True,
        gridspec_kw={"height_ratios": (1.3, 1)}, layout="constrained",
    )
    width = .19
    incomplete = False
    for index, ((mode, (color, _)), hatch) in enumerate(zip(STYLES.items(), HATCHES)):
        positions = []
        means = []
        errors = []
        for workload_index, workload in enumerate(WORKLOADS):
            runs = groups[mode, workload]
            position = workload_index + (index - 1.5) * width
            if len(runs) != 5:
                incomplete = True
                overview.annotate(
                    f"{len(runs)}/5", (position, 0), xytext=(0, 5),
                    textcoords="offset points", ha="center", fontsize=7, rotation=90,
                )
                continue
            positions.append(position)
            means.append(statistics.mean(runs))
            errors.append(statistics.stdev(runs))
        for ax in (overview,) if mode == "rbpf" else (overview, detail):
            ax.bar(positions, means, width=width, yerr=errors, capsize=2,
                   color=color, hatch=hatch, edgecolor="white", label=mode.upper())
    for ax, title in ((overview, "All modes"), (detail, "HAL, AOT, and JIT detail")):
        ax.set_title(title, loc="left", fontsize=10)
        ax.set_ylim(bottom=0)
        ax.yaxis.grid(True, alpha=.22)
        ax.set_axisbelow(True)
    detail.set_xticks(range(len(WORKLOADS)), WORKLOADS)
    detail.set_xlabel("Workload")
    fig.supylabel("DUT time per completed round (µs)")
    samples = "Counts mark incomplete groups." if incomplete else "Five runs per workload and mode."
    fig.suptitle(f"Full EXB2 · run mean ± sample SD\n100 batches per run. {samples}", fontsize=12)
    overview.legend(frameon=False, ncols=4)
    fig.savefig(output, dpi=200, facecolor="white")
    plt.close(fig)


if __name__ == "__main__":
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("readback", type=Path)
    parser.add_argument("output", type=Path)
    parser.add_argument("--batches", type=Path, help="Use the untrimmed Full EXB2 batch export")
    parser.add_argument("--table", type=Path, help="Write the exact run and group values")
    args = parser.parse_args()
    runs = accepted_runs(args.readback, args.batches)
    plot_exec(defaultdict(list, group_means(runs)), args.output)
    if args.table:
        args.table.write_text(json.dumps(value_table(runs), indent=2) + "\n")
