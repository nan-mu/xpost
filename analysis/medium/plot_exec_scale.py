"""Plot scale means and sample standard deviations from EXB2 batch evidence."""

import argparse
from collections import defaultdict
import json
from pathlib import Path
from statistics import mean, stdev

from plot import STYLES, plt

GRID = {
    "noop": (0,),
    "prime": (19, 64, 127),
    "log2": (4, 16, 64),
    "copy": (4, 64, 256),
    "fletcher32": (3, 31, 127),
    "bsort": (4, 12, 24),
    "strcmp": (4, 32, 128),
    "matmul": (2, 4, 8),
}


def read_runs(path):
    slots = defaultdict(list)
    inputs = defaultdict(set)
    for line in path.read_text().splitlines():
        row = json.loads(line)
        if row["sampling"] != "scale" or row["status"] != "complete":
            continue
        mode, workload, size, repeat = (row[key] for key in ("mode", "workload", "n", "repeat"))
        if size not in GRID[workload] or mode not in STYLES or repeat not in (1, 2, 3):
            raise ValueError(f"Extra scale condition in {row['run_id']}")
        batches = row["batches"]
        if len(batches) != 5 or not all(
            b["sample_index"] == i and b["qualified"] and b["status"] == 0
            and b["completed_rounds"] == 3 and b["actual_sha256"] == b["expected_sha256"]
            and b["return"] == (0 if mode == "hal" else 2)
            for i, b in enumerate(batches)
        ):
            raise ValueError(f"Incomplete successful scale run {row['run_id']}")
        for b in batches:
            inputs[workload, size].add((b["input_sha256"], b["expected_sha256"]))
        slots[mode, workload, size, repeat].append(mean(
            (b["end_tick"] - b["begin_tick"]) * 1e6 / (b["clock_hz"] * b["completed_rounds"])
            for b in batches
        ))
    if any(len(identities) != 1 for identities in inputs.values()):
        raise ValueError("Scale inputs or expected outputs differ across repeats or modes")
    if any(len(runs) != 1 for runs in slots.values()):
        raise ValueError("Scale readback contains duplicate qualified repeats")
    return slots


def plot_scale(slots, output):
    fig, axes = plt.subplots(2, 4, figsize=(13, 6.5), layout="constrained")
    size_unit = {
        "noop": "ABI n", "prime": "Upper bound n", "log2": "Words",
        "copy": "Bytes", "fletcher32": "Bytes", "bsort": "Words",
        "strcmp": "Compared bytes", "matmul": "Matrix order",
    }
    for ax, (workload, sizes) in zip(axes.flat, GRID.items()):
        intervals = []
        for mode_index, (mode, (color, marker)) in enumerate(STYLES.items()):
            runs = [
                [slots[mode, workload, size, repeat][0] for repeat in (1, 2, 3)
                 if (mode, workload, size, repeat) in slots]
                for size in sizes
            ]
            values = [mean(samples) if samples else float("nan") for samples in runs]
            spread = [stdev(samples) if len(samples) >= 2 else float("nan") for samples in runs]
            intervals.extend(
                (value - sd, value + sd)
                for samples, value, sd in zip(runs, values, spread)
                if len(samples) >= 2
            )
            positions = [mode_index] if workload == "noop" else sizes
            ax.errorbar(positions, values, yerr=spread, color=color, marker=marker, capsize=3,
                        linewidth=1.1, label=mode.upper())
            if any(len(samples) != 3 for samples in runs):
                scope = ", ".join(f"{size}:{len(samples)}/3" for size, samples in zip(sizes, runs))
                print(f"Missing {mode} {workload} ({scope})")
        counts = [sum((m, workload, n, r) in slots for m in STYLES for r in (1, 2, 3)) for n in sizes]
        title = f"{workload} · runs " + "/".join(map(str, counts))
        lowest = min((low for low, _ in intervals), default=0)
        highest = max((high for _, high in intervals), default=0)
        if lowest > 0 and highest / lowest > 20:
            ax.set_yscale("log")
            title += " · log y"
        else:
            ax.set_ylim(bottom=0)
        ax.set_title(title)
        if workload == "noop":
            ax.set_xticks(range(len(STYLES)), [mode.upper() for mode in STYLES])
            ax.set_xlabel("ABI n = 0")
        else:
            ax.set(xlabel=size_unit[workload], xticks=sizes)
        ax.yaxis.grid(True, alpha=.2)
    for ax in axes[:, 0]:
        ax.set_ylabel("DUT time per completed round (µs)")
    handles, labels = axes[0, 0].get_legend_handles_labels()
    fig.legend(handles, labels, loc="outside lower center", ncols=len(STYLES), frameon=False)
    fig.suptitle("EXB2 input size · run mean ± sample SD · 12 runs per size planned")
    fig.savefig(output, dpi=200)
    plt.close(fig)


if __name__ == "__main__":
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("readback", type=Path)
    parser.add_argument("output", type=Path)
    args = parser.parse_args()
    plot_scale(read_runs(args.readback), args.output)
