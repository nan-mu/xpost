"""Estimate the marginal cost of an EXB2 map read or overwrite."""

import argparse
from hashlib import sha256
import struct
import json
from pathlib import Path
from statistics import mean, stdev

from sample_data import json_lines, one_exb2_run

SIZES = (8, 32, 128)


def reference(name, operation, n):
    """Reconstruct the full EXB2 buffer independently of the firmware and runner."""
    task = {"map_array": 8, "map_hash": 9}[name]
    variant = {"read": 0, "write": 1}[operation]
    buf = bytearray([0xcc] * 8258)
    struct.pack_into("<4sHH14I", buf, 0, b"EXB2", 2, 64, task, n, 3, variant, 1, 0, 0,
                     0xffffffff, 0, 0, 0, 0, 0, 0)
    request = sha256(buf).hexdigest()
    digest = 1 ^ 0x811c9dc5
    for r in range(3):
        values = list(range(1, 9))
        total = 0
        for i in range(n):
            if variant:
                values[i % 8] = i + 11
            total += values[i % 8]
        weighted = sum((k + 1) * v for k, v in enumerate(values))
        digest = ((((digest << 5) | (digest >> 27)) ^ total) + (weighted ^ r ^ 0x9e3779b9)) & 0xffffffff
    struct.pack_into("<5I", buf, 36, 0, 3, total, weighted, digest)
    return request, sha256(buf).hexdigest()


def summarize(rows):
    groups = {}
    identities = {}
    seen = set()
    for row in rows:
        mode, name, n = row["mode"], row["workload"], row["n"]
        operation = row["map_operation"]
        if (operation not in ("read", "write") or mode not in ("hal", "aot", "jit", "rbpf") or name not in ("map_array", "map_hash")
                or row["sampling"] != "scale" or n not in SIZES or row["repeat"] not in (1, 2, 3)):
            raise ValueError(f"Unexpected map condition for {row['run_id']}")
        run = one_exb2_run(row, 5)
        config = row["config"]
        if (config["mode"], config["workload"], config["work_param"], config["samples_per_run"]) != (mode, name, n, 5):
            raise ValueError(f"Config mismatch for {row['run_id']}")
        windows = row["dut_windows"]
        if len(windows) != 1 or windows[0]["boot_id"] != row["boot_id"]:
            raise ValueError(f"Missing or inconsistent DUT window for {row['run_id']}")
        previous = windows[0]["arm_tick"]
        for batch in row["batches"]:
            if not (batch["clock_id"] == windows[0]["clock_id"] == "dut"
                    and previous <= batch["begin_tick"] <= batch["end_tick"] <= windows[0]["freeze_tick"]):
                raise ValueError(f"Invalid batch window for {row['run_id']}")
            previous = batch["end_tick"]
        fw = config["profile_hash"]
        if mode == "hal":
            if row["release"] is not None or row["hal_build"]["cargo_feature"] != name:
                raise ValueError(f"Incorrect HAL workload for {row['run_id']}")
            container = None
        else:
            image = row["deployment"]
            if (image["mode"], image["program"], image["release_commit"], image["firmware_sha256"],
                    row["deployment_boot"]) != (mode, name, row["release"], fw, row["boot_id"]):
                raise ValueError(f"Incorrect XDP binding for {row['run_id']}")
            container = image["container_sha256"]
        identity = (row["revision"], row["release"], fw, container)
        if identities.setdefault((mode, name), identity) != identity:
            raise ValueError(f"Changed build for {mode}/{name}")
        hashes = (run["input_sha256"], run["expected_sha256"])
        if hashes != reference(name, operation, n):
            raise ValueError(f"Changed input or expected response for {name}/{n}")
        slots = groups.setdefault((mode, name, operation), {})
        key = n, row["repeat"]
        if key in slots or run["run_id"] in seen:
            raise ValueError(f"Duplicate map sample for {mode}/{name}/{key}")
        slots[key] = run
        seen.add(run["run_id"])
    if not groups:
        raise ValueError("No map runs")
    for mode, name in identities:
        if not all((mode, name, op) in groups for op in ("read", "write")):
            raise ValueError(f"Missing operation for {mode}/{name}")
    result = []
    for (mode, name, operation), slots in sorted(groups.items()):
        if len(slots) != 9:
            raise ValueError(f"Missing scale repeats for {mode}/{name}")
        points = []
        for n in SIZES:
            runs = [slots[n, repeat] for repeat in (1, 2, 3)]
            times = [run["us_per_round"] for run in runs]
            points.append(dict(n=n, runs=runs, mean_us=mean(times), sample_sd_us=stdev(times)))
        # Reset, final reads and EXB2 framing are constant within a series.
        slopes = [{"from_n": a["n"], "to_n": b["n"],
                   "us_per_extra_operation": (b["mean_us"] - a["mean_us"]) / (b["n"] - a["n"])}
                  for a, b in zip(points, points[1:])]
        result.append(dict(mode=mode, workload=name, operation=operation, points=points, differences=slopes,
                           us_per_operation_8_to_128=(points[-1]["mean_us"] - points[0]["mean_us"]) / 120))
    return result


if __name__ == "__main__":
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("readback", type=Path)
    print(json.dumps(summarize(json_lines(parser.parse_args().readback)), indent=2))
