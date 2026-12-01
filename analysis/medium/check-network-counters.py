"""Independently decode raw Firewall and Just DROP performance records."""
import argparse
import json
from pathlib import Path
import struct
from uuid import UUID


def require(condition, message):
    if not condition:
        raise ValueError(message)


def counters(report):
    require(report[:6] == b"PFR1\x02\0", "Wrong PFR1 version")
    fields = {}
    count, = struct.unpack_from("<H", report, 8)
    require(count > 0, "Empty counter report")
    pos = 10
    for _ in range(count):
        length = report[pos]
        name, kind = report[pos+1:pos+1+length].decode("ascii"), report[pos+length+1]
        require(0 < length <= 31 and name not in fields and kind == 1, "Invalid counter record")
        fields[name], = struct.unpack_from("<Q", report, pos+length+2)
        pos += length + 10
    require(pos == len(report), "Counter report has trailing bytes")
    return fields


def snapshots(raw, run, obs):
    ticks, profiles, records = [], [], []
    pos = 0
    for phase in (1, 2):
        hdr = raw[pos:pos+84]
        require(hdr[:8] == b"NMS1\x01\0" + bytes((phase, 64)), "Wrong NMS1 header")
        require(UUID(bytes=hdr[12:28]) == UUID(run["run_id"]), "Wrong NMS1 UUID")
        epoch, boot = struct.unpack_from("<IQ", hdr, 28)
        tick, hz = struct.unpack_from("<QI", hdr, 72)
        require((epoch, boot, hz) == (obs["epoch"], run["boot_id"], 1_000_000),
                "Wrong NMS1 collection identity")
        length, = struct.unpack_from("<I", hdr, 8)
        pos += 84 + length
        records.append(counters(raw[pos-length:pos]))
        ticks.append(tick)
        profiles.append(hdr[40:72])
    require(pos == len(raw) and profiles[0] == profiles[1], "NMS1 extent or condition changed")
    require(ticks == [obs["arm_tick"], obs["freeze_tick"]] and ticks[1] > ticks[0],
            "NMS1 boundary disagreement")
    require(set(records[0]) == set(records[1]), "NMS1 counters changed")
    delta = {name: value - records[0][name] for name, value in records[1].items()}
    require(min(delta.values()) >= 0, "A cumulative counter decreased")
    return ticks[1] - ticks[0], delta


def trace(raw, run, obs):
    require(raw[:4] == b"\x01\0\x04\0" and UUID(bytes=raw[4:20]) == UUID(run["run_id"]),
            "Wrong Trace protocol or run")
    epoch, boot, hz, bits, capacity, written, dropped, flags = struct.unpack_from("<IQQBIIII", raw, 20)
    require(epoch == obs["epoch"] and boot == run["boot_id"] and hz == 1_000_000 and bits == 64
            and not (dropped or flags) and 0 < written <= capacity and len(raw) == 57 + 40 * written,
            "Trace identity, width or truncation")
    events, previous_tick = [], obs["arm_tick"]
    for i in range(written):
        sequence, eid, kind, context, tick, probe, span, parent, arg0, arg1 = struct.unpack_from(
            "<IHBBQQIIII", raw, 57 + 40 * i)
        require((sequence, kind, context, probe, span, parent) ==
                (i, 3, 2 if run["mode"] == "hal" else 1, 1, 0, 0)
                and previous_tick <= tick <= obs["freeze_tick"], "Trace event mismatch")
        events.append((eid, tick, arg0, arg1))
        previous_tick = tick
    ids = [event[0] for event in events]
    if run["mode"] == "hal":
        require(ids == [15, 17 if run["probe"] == "miss" else 16], "Wrong HAL outcome")
        calls = []
    else:
        if run["experiment"] == "just_drop":
            require(ids == [1, 2, 4, 28, 8, 25, 23], "Missing tagged normal DROP outcome")
            calls = []
        else:
            outcome = [3, 28, 7, 23] if run["probe"] == "miss" else [4, 28, 8, 25, 23]
            require(ids == [1, 2, 36, 37, *outcome], "Missing tagged Firewall outcome")
            enter, exit_ = events[2:4]
            require(enter[2:] == exit_[2:] == (1, 0), "Incorrect helper identifier")
            calls = [{"id": 1, "begin_tick": enter[1], "end_tick": exit_[1],
                      "us": (exit_[1] - enter[1]) * 1e6 / hz}]
    return {"trace_events": len(events), "helper_calls": calls}


def firewall(run, submitted, obs):
    fixture = run["identity"]["input"]
    before, after = obs["before_blacklist"], obs["after_blacklist"]
    require(set(before) == set(after) == set(fixture["blacklist"]), "Firewall fixture keys changed")
    target = fixture["firewall_hit"]
    hits = {key: after[key] - before[key] for key in before}
    require(min(hits.values()) >= 0 and obs["token_refused"] == 0, "Invalid hit or refused token")
    seen = set(obs["firewall_tokens"])
    legal = [probe for probe in submitted if probe["class"] == "legal"]
    illegal = [probe for probe in submitted if probe["class"] == "illegal"]
    require(len(submitted) == len(legal) + len(illegal), "Missing packet class")
    require(all(probe["source_ip"] != target for probe in legal)
            and all(probe["source_ip"] == target for probe in illegal), "Wrong tagged source address")
    tokens = {int.from_bytes(bytes.fromhex(probe["payload"])[:2], "little") for probe in legal}
    require(len(tokens) == len(legal) and seen <= tokens and hits[target] <= len(illegal),
            "Unattributed token or target-key count")
    if run["variant"] == "trace":
        require((len(seen), hits[target]) == ((1, 0) if run["probe"] == "miss" else (0, 1)),
                "Firewall hit or miss lacks corresponding packet result")
    require(len(seen) + hits[target] > 0, "No attributable observations")
    return {
        "sent_legal": len(legal), "sent_illegal": len(illegal), "matched_legal": len(seen),
        "blocked_hit_delta": hits.pop(target), "off_target_blacklist_hits": sum(hits.values()),
    }


def analyze(row):
    run, obs = row["run"], row["obs"]
    tagged = UUID(run["run_id"]).bytes
    require(row["obs_digest_ok"] and row["artifact_digest_ok"] and obs["boot_id"] == run["boot_id"],
            "Evidence digest or boot mismatch")
    probes = row["submitted"]
    firewall_run = run["experiment"] == "firewall"
    for probe in probes:
        body = bytes.fromhex(probe["payload"])[2 if firewall_run else 0:]
        require(body == b"JTX1\x01\0\0\x20" + tagged + struct.pack(">Q", probe["seq"]) + bytes(8),
                "A sent payload has wrong run or probe identity")
    expected = {"submitted": len(probes)}
    raw = bytes.fromhex(row["raw"])
    summary = obs["result"]
    if run["variant"] == "metrics":
        ticks, delta = snapshots(raw, run, obs)
        expected["dut_window_ticks"] = ticks
        if not firewall_run:
            names = ("tagged_socket_rx", "tagged_socket_discarded", "tagged_socket_fault") if run["mode"] == "hal" else (
                "tagged_driver_rx", "tagged_driver_normal_drop", "tagged_driver_fault")
            ingress, normal, faults = (delta[k] for k in names)
            policy = delta["tagged_xdp_policy_returned"] if run["mode"] != "hal" else None
            require(0 < ingress == normal <= len(probes) and faults == 0
                    and (policy is None or policy == ingress), "Invalid tagged DROP counters")
            expected.update(tagged_ingress=ingress, normal_drop=normal, tagged_faults=faults, policy_enter=policy)
    else:
        raw_trace = trace(raw, run, obs)
        require(raw_trace["trace_events"] == summary["trace_events"], "Trace summary count mismatch")
        require(len(probes) == 1 and probes[0]["seq"] == 1, "Trace has no uniquely tagged probe")
    if firewall_run:
        expected.update(firewall(run, probes, obs))
    for key, value in expected.items():
        require(value == summary[key], f"Recomputed summary differs on {key}")
    if run["variant"] == "trace":
        expected.update(raw_trace)
    return {**{key: run[key] for key in ("run_id", "experiment", "mode", "variant", "boot_id", "probe")},
            "firmware_export_sha256": row["firmware_export_sha256"], **expected}


if __name__ == "__main__":
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("readback", type=Path)
    args = parser.parse_args()
    for line in args.readback.read_text().splitlines():
        print(json.dumps(analyze(json.loads(line)), sort_keys=True))
