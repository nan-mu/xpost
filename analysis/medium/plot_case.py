"""Plot one verified A-to-B Case run from its packet and Trace facts."""

import argparse
from hashlib import sha256
import json
from pathlib import Path
from statistics import median
import struct
from uuid import UUID

import matplotlib
matplotlib.use("Agg")
import matplotlib.pyplot as plt


def packet_ns(packet):
    return packet["ts_sec"] * 10**9 + packet["ts_subsec"] * (10**9 // packet["timestamp_hz"])


def captured_emissions(data, submitted):
    pcap = bytes.fromhex(data["pcap"])
    expected = data.get("pcap_sha256")
    if expected is not None and sha256(pcap).hexdigest() != expected:
        raise ValueError("Case capture digest does not match the original artifact")
    formats = {bytes.fromhex(a): order for a, order in (
        ("d4c3b2a1", "<"), ("a1b2c3d4", ">"), ("4d3cb2a1", "<"), ("a1b23c4d", ">"),
    )}
    order = formats.get(pcap[:4])
    if order is None or len(pcap) < 24 or struct.unpack_from(order + "I", pcap, 20)[0] & 0xffff != 1:
        raise ValueError("Expected a complete Ethernet pcap")
    tag = UUID(data["run_id"]).bytes
    first_reply = data["packets"][0]["file_offset"] + 16
    dut = pcap[first_reply + 6:first_reply + 12]
    offset = 24
    seen = set()
    while offset + 16 <= len(pcap):
        _, _, size, original = struct.unpack_from(order + "4I", pcap, offset)
        end = offset + 16 + size
        if end > len(pcap):
            raise ValueError("Truncated pcap record")
        frame = pcap[offset + 16:end]
        if frame[:6] == dut and frame[50:66] == tag:
            seq = int.from_bytes(frame[66:74], "big")
            payload = b"JTX1\x01\0\0\x20" + tag + seq.to_bytes(8, "big") + bytes(8)
            if size != original or frame[42:] != payload or seq not in submitted:
                raise ValueError("Captured emission does not match a submitted probe")
            seen.add(seq)
        offset = end
    if offset != len(pcap) or not seen:
        raise ValueError("No complete, attributable pcap emissions")
    return seen


def plot_case(data, output, table=None):
    run = data["run_id"]
    switch = data["switch"]
    packets = data["packets"]
    events = data["events"]
    if not switch["qualified"] or switch["switch_index"] != 1 or not packets or not events:
        raise ValueError("Case needs one qualified measured switch and both evidence streams")
    if any(packet["observed_uuid"] != run for packet in packets):
        raise ValueError("Capture contains packet facts from another run")
    sends = {item["seq"]: item["mono_ns"] for item in data["sends"] if item["submitted"]}
    replies = {packet["seq"] for packet in packets}
    if not sends or not replies <= sends.keys():
        raise ValueError("Case replies do not match submitted probes")
    send_times = sorted(sends.values())
    probe_interval_us = [(b - a) / 1000 for a, b in zip(send_times, send_times[1:])]
    by_index = {p["record_index"]: p for p in packets}
    last_a = by_index[switch["last_old_record_index"]]
    first_b = by_index[switch["first_new_record_index"]]
    if (last_a["version_marker"], first_b["version_marker"]) != (2, 1):
        raise ValueError("Case evidence does not show the A-to-B transition")
    first_b_ns = packet_ns(first_b)
    reply_gap_ns = first_b_ns - packet_ns(last_a)
    max_probe_gap_us = max(probe_interval_us)
    coverage = {}
    if data.get("pcap"):
        emissions = captured_emissions(data, sends)
        coverage = {
            "captured_emissions": len(emissions),
            "captured_emissions_without_reply": len(emissions - replies),
            "loss_fraction_among_captured_emissions": len(emissions - replies) / len(emissions),
            "reply_without_captured_emission": len(replies - emissions),
            "submitted_without_wire_observation": len(sends.keys() - emissions - replies),
        }
    measurements = {
        "run_id": run,
        "submitted": len(sends),
        "unique_replies": len(replies),
        "submitted_without_observed_reply": len(sends.keys() - replies),
        **coverage,
        "duplicates": len(packets) - len(replies),
        "out_of_order": sum(b["seq"] < a["seq"] for a, b in zip(packets, packets[1:])),
        "old_replies_after_first_new": sum(
            p["version_marker"] == 2 and p["record_index"] > first_b["record_index"]
            for p in packets
        ),
        "nominal_probe_interval_us": 2000,
        "median_observed_probe_gap_us": median(probe_interval_us),
        "max_observed_probe_gap_us": max_probe_gap_us,
        "pcap_reply_gap_ns": reply_gap_ns,
        "last_valid_a": {"seq": last_a["seq"], "record_index": last_a["record_index"],
                         "pcap_ns": packet_ns(last_a)},
        "first_valid_b": {"seq": first_b["seq"], "record_index": first_b["record_index"],
                          "pcap_ns": first_b_ns},
        "reply_gap_minus_one_probe_gap_ns": max(0, reply_gap_ns - round(1000 * max_probe_gap_us)),
        "uncertainty": "The reply gap includes probe spacing, Wi-Fi delay, and any unrelated losses.",
        "dut_publish_ticks": switch["publish_ticks"],
        "dut_control_ticks": switch["dut_end_tick"] - switch["dut_begin_tick"],
    }
    print(json.dumps(measurements))
    if table:
        table.write_text(json.dumps({
            **measurements,
            "missing_sequences": sorted(sends.keys() - replies),
            "probe_intervals_us": probe_interval_us,
            "dut_events": events,
        }, indent=2) + "\n")

    def packet_ms(packet):
        return (packet_ns(packet) - first_b_ns) / 10**6

    fig, ax = plt.subplots(figsize=(10, 4.6), layout="constrained")
    for version, label, color, marker in [(2, "A · version 2", "#22577a", "o"),
                                          (1, "B · version 1", "#a13318", "^")]:
        group = [p for p in packets if p["version_marker"] == version]
        ax.scatter([packet_ms(p) for p in group], [p["seq"] for p in group],
                   color=color, marker=marker, label=label, s=16)
    ax.axvline(0, linewidth=1, color="#505050", linestyle="--")
    ax.set_xlabel("TR3000 packet capture time relative to first B reply (ms)")
    ax.set_ylabel("Probe sequence")
    ax.set_title(f"Tagged Case replies · run {run}")
    ax.legend(frameon=False)
    fig.savefig(output / "case-packet-window.png", dpi=170)
    plt.close(fig)

    fig, axes = plt.subplots(3, 1, figsize=(10, 6.0), layout="constrained")
    t0 = min(int(e["timestamp_raw"]) for e in events)
    labels = [(1, "Control"), (2, "Quiesce"), (3, "Rebind"), (4, "Publish")]
    for i, (event_id, _) in enumerate(labels):
        ticks = [int(e["timestamp_raw"]) - t0 for e in events if e["event_id"] == event_id]
        axes[0].scatter(ticks, [i] * len(ticks), marker="|", s=80, color="#22577a")
    axes[0].set_yticks(range(len(labels)), [label for _, label in labels])
    axes[0].invert_yaxis()
    axes[0].set_xlabel("DUT Trace time relative to first control event (µs)")
    host_ms = (int(switch["host_reply_ns"]) - int(switch["host_command_begin_ns"])) / 10**6
    axes[1].plot([0, host_ms], [0, 0], color="#5c2a69", marker="|", markersize=12)
    axes[1].set_title("Command send to acknowledgement", loc="left")
    axes[1].set_xlabel("TR3000 monotonic time relative to command send (ms)")
    axes[2].plot([packet_ms(last_a), 0], [0, 0], color="#505050", marker="|", markersize=12)
    axes[2].set_title(f"Last A probe {last_a['seq']} to first B probe {first_b['seq']}", loc="left")
    axes[2].set_xlabel("TR3000 packet capture time relative to first B reply (ms)")
    for ax in axes[1:]:
        ax.set_yticks([])
    fig.suptitle(f"Case switch · run {run}\nEach panel uses its own clock and origin")
    fig.savefig(output / "case-switch-timeline.png", dpi=170)
    plt.close(fig)


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("input", type=Path)
    parser.add_argument("output", type=Path)
    parser.add_argument("--table", type=Path, help="Write the Case observations and events")
    args = parser.parse_args()
    args.output.mkdir(parents=True, exist_ok=True)
    plot_case(json.loads(args.input.read_text()), args.output, args.table)


if __name__ == "__main__":
    main()
