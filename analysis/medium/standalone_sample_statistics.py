"""Recompute a standalone EXB2 suite from its accepted keys and batch data."""

import argparse
from collections import defaultdict
import json
from pathlib import Path
from statistics import mean, stdev

from sample_data import json_lines, one_exb2_run


def read_standalone(suite, keys, samples):
    expected, batches = {
        "medium": (64, 1), "hal-full": (40, 100), "xpost-full": (120, 100),
    }[suite]
    attempts, accepted, plans = set(), {}, set()
    for key in json_lines(keys):
        if not key["planned"] or key["qualified_count"] != 1:
            raise ValueError(f"Standalone key missing or duplicated: {key['key']}")
        for row in key["attempts"]:
            run = row["run_id"]
            if run in attempts or not row["compatible"]:
                raise ValueError(f"Unexpected standalone attempt: {run}")
            attempts.add(run)
            if row["qualified"]:
                accepted[run] = key["key"]
            if row["expected_plan_id"]:
                plans.add(row["expected_plan_id"])
    if len(accepted) != expected or len(plans) != int(suite == "xpost-full"):
        raise ValueError(f"Incorrect standalone coverage for {suite}")
    groups = defaultdict(list)
    failed = []
    for row in json_lines(samples):
        run = row["run_id"]
        if run not in attempts:
            raise ValueError(f"Unexpected or repeated standalone sample run: {run}")
        attempts.remove(run)
        if run not in accepted:
            failed.append({"run_id": run, "status": row["status"], "retry_of": row["retry_of"]})
            continue
        mode, workload, repeat = row["mode"], row["workload"], row["repeat"]
        if accepted[run] != f"{mode}/{workload}/{repeat}":
            raise ValueError(f"Standalone key disagrees with samples: {run}")
        if plans and row["plan_id"] not in plans:
            raise ValueError(f"Standalone sample has the wrong Full plan: {run}")
        sample = one_exb2_run(row, batches)
        sample["retry_of"] = row["retry_of"]
        groups[mode, workload].append(sample)
    if attempts:
        raise ValueError(f"No standalone sample rows for {sorted(attempts)}")
    table = []
    for (mode, workload), runs in sorted(groups.items()):
        runs.sort(key=lambda run: run["repeat"])
        values = [item["us_per_round"] for item in runs]
        table.append({"mode": mode, "workload": workload, "runs": runs,
                      "mean_us_per_round": mean(values), "sample_sd_us_per_round": stdev(values)})
    return {"suite": suite, "plan_id": next(iter(plans), None), "runs": expected,
            "batches": expected * batches, "rounds": expected * batches * 3,
            "failures": failed, "points": table}


if __name__ == "__main__":
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("suite", choices=("medium", "hal-full", "xpost-full"))
    parser.add_argument("keys", type=Path)
    parser.add_argument("samples", type=Path)
    args = parser.parse_args()
    print(json.dumps(read_standalone(args.suite, args.keys, args.samples), indent=2))
