"""Check stored Just TX capture bytes against submitted probes and run identity."""
import argparse
from collections import defaultdict
from hashlib import sha256
from ipaddress import IPv4Address
import json
from pathlib import Path
import re
import struct
from uuid import UUID


def require(condition, message):
    if not condition:
        raise ValueError(message)


def pcap_records(data):
    char, hz = {
        "d4c3b2a1": ("<", 1_000_000),
        "a1b2c3d4": (">", 1_000_000),
        "4d3cb2a1": ("<", 1_000_000_000),
        "a1b23c4d": (">", 1_000_000_000),
    }[data[:4].hex()]
    require(len(data) >= 24 and struct.unpack_from(char+"I", data, 20)[0] & 0xffff == 1,
            "Expected an Ethernet capture header")
    offset = 24
    index = 0
    while offset < len(data):
        sec, subsec, cap, original = struct.unpack_from(char+"4I", data, offset)
        end = offset + 16 + cap
        require(cap == original and end <= len(data) and subsec < hz,
                f"Invalid capture record {index}")
        yield index, sec * 1_000_000_000 + subsec * (1_000_000_000 // hz), data[offset+16:end]
        offset = end
        index += 1


def require_frame(frame, sent, tx, hal, condition):
    payload = bytes.fromhex(sent["payload"])
    require(frame[42:] == payload and frame[12:15] == b"\x08\x00\x45",
            "Damaged UDP header or changed probe payload")
    require(frame[23] == 17 and struct.unpack_from(">H", frame, 16)[0] == len(frame) - 14
            and not (struct.unpack_from(">H", frame, 20)[0] & 0x3fff),
            "Incorrect IPv4 protocol, length or fragmentation")
    host_ip, dut_ip = IPv4Address(sent["source_ip"]).packed, IPv4Address(condition["dut_ip"]).packed
    sport, dport = condition["stimulus_source_port"], condition["port"]
    if hal and not tx:
        host_ip, dut_ip = dut_ip, host_ip
        sport, dport = dport, sport
    require(frame[26:34] == host_ip + dut_ip and
            struct.unpack_from(">3H", frame, 34) == (sport, dport, len(frame)-34),
            "Unexpected IP addresses, UDP ports or length")
    if tx or not hal:
        require(frame[15] == 0 and frame[18:22] == bytes(4)
                and frame[22] == 64 and frame[40:42] == bytes(2),
                "Unexpected static IPv4 or UDP fields")
        wordsum = sum(struct.unpack(">10H", frame[14:34]))
        while wordsum > 0xffff:
            wordsum = (wordsum & 0xffff) + (wordsum >> 16)
        require(wordsum == 0xffff, "Invalid IPv4 checksum")


def analyze(data):
    run = data["run"]
    condition = run["identity"]["input"]
    run_bytes = UUID(run["run_id"]).bytes
    sent = {row["seq"]: row for row in data["submitted"]}
    require(len(sent) == len(data["submitted"]) > 0, "Missing or duplicate submitted probes")
    require(data["observation_matches_digest"], "Observation digest mismatch")
    require({p["direction"] for p in data["captures"]} == {"tx", "rx"} and len(data["captures"]) == 2,
            "Expected TX and RX evidence")
    require(len({(p["artifact_id"],p["clock_id"],p["precision"]) for p in data["captures"]}) == 1,
            "Capture directions use different artifacts or clocks")
    require(all(p["complete"] and p["kernel_dropped"] == 0 for p in data["captures"]),
            "Loss or truncation in capture")
    pcap = bytes.fromhex(data["pcap"]["bytes"])
    require(sha256(pcap).hexdigest() == data["pcap"]["sha256"], "Capture artifact digest mismatch")
    host, dut = bytes(condition["source_mac"]), bytes(condition["dut_mac"])
    cutoff = data["observation"]["drain_wall_ns"]
    quantum = 1_000_000_000 // data["captures"][0]["precision"]
    tx_times, rx_times = defaultdict(list), defaultdict(list)
    seen_packets = 0
    for index, stamp, frame in pcap_records(pcap):
        seen_packets = index + 1
        if frame[50:66] != run_bytes:
            continue
        require(len(frame) == 82 and frame[42:50] == b"JTX1\x01\x00\x00\x20",
                "Wrong probe framing")
        seq = int.from_bytes(frame[66:74], "big")
        if seq not in sent:
            continue
        tx = frame[:12] == dut + host
        require(tx or frame[:12] == host + dut, "Wrong Ethernet addresses")
        require_frame(frame, sent[seq], tx, run["mode"] == "hal", condition)
        (tx_times if tx else rx_times)[seq].append(stamp)
    require(re.search(rf"(?m)^{seen_packets} packets? captured$", data["captures"][0]["stderr"]),
            "Count does not match tcpdump completion output")
    rtts = []
    duplicates, late = 0, 0
    for seq, q in sent.items():
        emitted = tx_times[seq]
        require(len(emitted) == 1, f"Missing or duplicate emitted frame {seq}")
        (tx,) = emitted
        require(q["time"] <= tx + quantum and tx <= cutoff, f"Time shifted on emit {seq}")
        timely = [rx for rx in rx_times[seq] if rx <= cutoff]
        late += len(rx_times[seq]) - len(timely)
        if timely:
            rtt = min(timely) - tx
            require(rtt >= 0, f"Negative same-clock RTT {seq}")
            rtts.append(rtt)
            duplicates += len(timely) - 1
    ordered = sorted(rtts)
    rtt50, rtt95 = None, None
    if ordered:
        lower, upper = (len(ordered) - 1) // 2, len(ordered) // 2
        rtt50 = (ordered[lower] + ordered[upper]) // 2
        rtt95 = ordered[(95 * len(ordered) + 99) // 100 - 1]
    answer = {
        "run_id": run["run_id"], "mode": run["mode"], "boot_id": run["boot_id"],
        "revision": run["xpost_commit"], "pcap_sha256": data["pcap"]["sha256"],
        "submitted": len(sent), "records": seen_packets, "returned": len(ordered),
        "duplicates": duplicates, "late": late, "p50_ns": rtt50, "p95_ns": rtt95,
        "loss": 1 - len(ordered) / len(sent),
    }
    observed = data["observation"]["result"]["tx"]
    for expected_key, actual_key in (("returned", "returned"), ("duplicate", "duplicates"),
                                     ("late", "late"), ("median_ns", "p50_ns"), ("p95_ns", "p95_ns")):
        require(observed[expected_key] == answer[actual_key], f"Summary differs on {expected_key}")
    observation = data["observation"]
    if "rxcnt_before" in observation or "rxcnt_after" in observation:
        rx_delta = observation["rxcnt_after"] - observation["rxcnt_before"]
        require(len(ordered) <= rx_delta <= len(sent), "DUT count disagrees with wire evidence")
    elif observed.get("tagged_ingress") is not None:
        require(0 < observed["tagged_ingress"] <= len(sent)
                and len(ordered) <= observed["tagged_ingress"], "Tagged ingress disagrees with wire evidence")
    else:
        require(condition["condition"] == "tagged" and len(ordered) == len(sent) == 1,
                "Missing ingress evidence or Trace reply")
    return answer


if __name__ == "__main__":
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("readback", type=Path)
    args = parser.parse_args()
    print(json.dumps(analyze(json.loads(args.readback.read_text())), sort_keys=True))
