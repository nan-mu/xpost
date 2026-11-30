"""Describe EXB2 first-batch, parity, resolution, and transport evidence."""

import argparse
from collections import Counter, defaultdict
import json
from pathlib import Path
from statistics import median


def middle(values):
    return median(values) if values else None


def report(rows):
    runs = []
    transport = defaultdict(Counter)
    cohorts = defaultdict(list)
    for run in rows:
        batches = run["batches"]
        ordered = [(b["sample_index"], b["end_tick"] - b["begin_tick"]) for b in batches]
        first = next((ticks for index, ticks in ordered if index == 0), None)
        later = [ticks for index, ticks in ordered if index > 0]
        cohorts[run["mode"], run["workload"], run["boot_id"]].append(run["run_id"])
        artifacts = run["artifacts"] or {}
        timing = artifacts.get("exb2_transport_timing", {}).get("value") or {}
        request_ns = timing.get("batch_request_ns", [])
        stats = transport[run["mode"]]
        stats["attempted_runs"] += 1
        stats["attempted_batches_with_transport_timing"] += len(request_ns)
        stats["recorded_batches"] += len(batches)
        stats["qualified_batches"] += sum(b["qualified"] for b in batches)
        stats["runs_without_transport_timing"] += not request_ns
        stats["terminal_non_complete_runs"] += run["status"] != "complete"
        for issue in run["issues"]:
            evidence = str(issue).lower()
            if "timeout" in evidence or "timed out" in evidence or "deadline" in evidence:
                for stage in ("upload", "invoke", "read", "release"):
                    if stage in evidence:
                        stats[f"timeout_mentions_{stage}"] += 1
                stats["timeout_issue_entries"] += 1
        runs.append({
            "run_id": run["run_id"], "mode": run["mode"], "workload": run["workload"],
            "repeat": run["repeat"], "boot_id": run["boot_id"], "status": run["status"],
            "issues": run["issues"], "clock_hz": sorted({b["clock_hz"] for b in batches}),
            "first_batch_ticks": first, "later_median_ticks": middle(later),
            "first_was_unique_max": first > max(later) if first is not None and later else None,
            "even_median_ticks_after_first": middle([ticks for i, ticks in ordered if i > 0 and i % 2 == 0]),
            "odd_median_ticks": middle([ticks for i, ticks in ordered if i % 2 == 1]),
            "unique_duration_ticks": sorted({ticks for _, ticks in ordered}),
            "median_host_batch_request_ns": middle(request_ns),
            "host_session_request_ns": timing.get("session_request_ns"),
        })
    return {
        "runs": runs,
        "mode_transport": transport,
        "same_boot_runs": [
            {"mode": mode, "workload": workload, "boot_id": boot, "runs": ids}
            for (mode, workload, boot), ids in cohorts.items() if len(ids) > 1 and boot is not None
        ],
    }


if __name__ == "__main__":
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("readback", type=Path)
    parser.add_argument("output", type=Path)
    args = parser.parse_args()
    rows = [json.loads(line) for line in args.readback.read_text().splitlines()]
    args.output.write_text(json.dumps(report(rows), indent=2) + "\n")
