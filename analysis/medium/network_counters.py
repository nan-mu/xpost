"""Decode and validate network Metrics counter snapshots."""

from dataclasses import dataclass
import struct
from uuid import UUID


NMS1_HEADER = struct.Struct("<4sHBBI16sIQ32sQI")


@dataclass(frozen=True)
class MetricsSnapshot:
    run: UUID
    epoch: int
    boot: int
    profile: bytes
    tick: int
    hz: int
    bits: int
    counters: dict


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


def read_snapshot(raw, offset, phase):
    magic, version, actual_phase, bits, length, run, epoch, boot, profile, tick, hz = (
        NMS1_HEADER.unpack_from(raw, offset)
    )
    require((magic, version, actual_phase, bits) == (b"NMS1", 1, phase, 64),
            "Wrong NMS1 header")
    start = offset + NMS1_HEADER.size
    end = start + length
    require(end <= len(raw), "Short NMS1 report")
    return MetricsSnapshot(UUID(bytes=run), epoch, boot, profile, tick, hz, bits,
                           counters(raw[start:end])), end


def snapshots(raw, run, obs):
    baseline, offset = read_snapshot(raw, 0, 1)
    final, end = read_snapshot(raw, offset, 2)
    run_id = UUID(run["run_id"])
    for snapshot in (baseline, final):
        require(snapshot.run == run_id, "Wrong NMS1 UUID")
        require((snapshot.epoch, snapshot.boot, snapshot.hz) == (obs["epoch"], run["boot_id"], 1_000_000),
                "Wrong NMS1 collection identity")
    require(end == len(raw) and baseline.profile == final.profile, "NMS1 extent or condition changed")
    require((baseline.tick, final.tick) == (obs["arm_tick"], obs["freeze_tick"])
            and final.tick > baseline.tick,
            "NMS1 boundary disagreement")
    require(baseline.counters.keys() == final.counters.keys(), "NMS1 counters changed")
    delta = {name: value - baseline.counters[name] for name, value in final.counters.items()}
    require(min(delta.values()) >= 0, "A cumulative counter decreased")
    return final.tick - baseline.tick, delta
