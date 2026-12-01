"""Decode and validate network Metrics counter snapshots."""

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
