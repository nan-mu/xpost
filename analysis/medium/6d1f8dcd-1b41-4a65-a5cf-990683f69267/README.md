# Fresh v0.1.3 release measurements

The bench used one ESP32-C3 and one TR3000.
The original collection revision is `ee3a72f5691595ed754d4942b2c6869d0e294dc9`.
The pinned libbpf-mcu revision is `917cceb77ec0016820a0b0092916873111004022`.

HAL runs native Rust in the board application.
AOT runs a precompiled XDP program.
JIT runs the published native output for the JIT mode.
rBPF interprets the XDP bytecode.
DUT means the device under test.

## Campaigns

| Campaign | Accepted keys | EXB2 batches | EXB2 rounds | Network Metrics | Network Trace | AOT Case |
| --- | ---: | ---: | ---: | ---: | ---: | ---: |
| `6d1f8dcd-1b41-4a65-a5cf-990683f69267` Full | 645 | 16,000 | 48,000 | 468 | 16 | 1 |
| `5200e7ab-60c4-419f-a2fe-cd9ad6ad31ed` Medium | 152 | 64 | 192 | 72 | 16 | 0 |

Full used 322 HAL/AOT keys and 323 JIT/rBPF and Case keys.
Medium used 76 keys in each phase.
The runner and read-only SQL selected the same run for each key.
Their accepted ID sets are disjoint across campaigns.

An interruption left HAL `strcmp` attempt `f3263beb-55c9-48a7-a04c-576ac2ca20b3` in `running` with zero batches.
Qualified retry `169c5414-0e25-4c0c-bf07-7c49bb137f85` links to the original attempt.
The recovery build first reused the stale `all-preflight` selection and wrote no measurements.
The operator cleared the Release build artifacts for the `common` package before building each subsequent profile.
Another T3 restart lost the final HAL/AOT terminal summary.
SQL recovered 322 already qualified keys, and the runner replayed the reconciliation with zero new measurements.

Full HAL/AOT logged 18 Firmware ELF writes and 14 cold XDP writes across its two collection sessions.
The first recorded firmware write was at 13:04:37 UTC on December 1.
The last stored Just DROP drain timestamp was 19:43:33 UTC.
The recorded reconciliation time covers the receipt replay.
Full phase two took 23,908.506 seconds after runner preflight.
It logged 15 Firmware ELF writes and 30 cold XDP writes.
Medium collected for 1,271.037 seconds in phase one and 1,915.323 seconds in phase two.
The Medium phase summaries record 32 Firmware ELF writes and 42 cold XDP writes in total.

## Fixed input EXB2

EXB2 records one device clock interval for a batch of three workload rounds.
HAL measures native execute entry through response publication.
XPOST measures engine call entry through return.
The EXB2 figure uses device time per completed round.
For each batch, divide the elapsed ticks by the clock frequency and completed rounds.
Convert the duration to microseconds.
Average every batch in one run.
Each bar uses the mean of five runs.
The error bar shows their sample standard deviation.
The calculation includes the first batch and all slow batches.

A batch qualifies only when the complete response matches the independent producer response.
The sample exports identify each batch, boot, clock, and tick interval.
Original matmul responses from all four modes matched the 8,258-byte C reference.
See the per-mode artifact and recovery records for the exact run IDs.

The first batch was the unique slowest batch in 36 HAL, 8 AOT, 8 JIT, and 40 rBPF runs.
Each mode contributed 40 runs.
After batch zero, all 40 rBPF runs had a larger median for even batch indices than for odd indices.
The per-run difference ranged from 26 to 40 device ticks.
The tick rate was 1 MHz.
The median of run-level median host batch-request times was about 1.124 to 1.126 seconds across modes.
The host request and the workload timing use different clocks and boundaries.

[Fixed input figure](exb2-full.png) · [Exact values](exb2-bar-values.json) · [Timing by boot and epoch](exb2-timing-by-epoch.json)

## Full network

The offered rate counts submitted probes per sender second.
Each Full network point uses three independent runs at the requested rate.
Each run sends for 30 seconds and observes for one additional second.
Each Medium run sends for five seconds and observes for 250 ms.
Medium uses two independent runs at each rate.

Firewall counts matched legal probes and the changes in counters for the target blacklist key.
Just DROP compares tagged ingress and normal DROP actions over the DUT window.
Just TX counts the earliest valid reply for each submitted run UUID and sequence.
It computes round-trip time from the attributed emission and reply in the same pcap clock.
The figure shows the run median and run 95th percentile of those intervals.
Each aggregate shows the mean and sample standard deviation of observed run values.
The tables give the contributing sample counts and preserve missing values.

At a target of 4,000 packets/s, mean Firewall legal delivery was 49.0% in HAL.
It was 97.5% in AOT, 96.9% in JIT, and 40.8% in rBPF.
Mean target-key hit fractions were 50.3% in HAL and 100% in the three XPOST modes.
At that same target, Just DROP measured about 2,508 normal drops per DUT second in HAL.
The three XPOST means ranged from about 3,855 to 3,858 normal drops per DUT second.
In each mode, the stored tagged ingress and normal DROP counts agreed.

At a target of 1,400 packets/s, AOT Just TX had zero observed loss in all three repeats.
At a target of 4,000 packets/s, its mean loss fraction reached 72.5%.
At that higher target, rBPF offered about 3,371 packets per sender second.
The other modes offered about 3,954 to 3,958 packets per sender second.
Use the measured offered rate and loss denominator for each run.

[Firewall figure](firewall.png) · [Just DROP figure](just_drop.png) · [Just TX figure](just_tx.png) · [Exact Full values](network-values.json)
[Medium figures and values](medium/)

## Measured AOT switch

The accepted run is `1ddf7446-8f59-41f5-961b-4d799148ae19`.
The original DUT Trace contains eight events from control entry through return.
It records slot 1 with the expected target generation and a 17 µs publish interval.
The original pcap places the last A reply at probe 171 and the first B reply at probe 172.
The pcap reply interval is 3.190 ms.
The median and maximum observed intervals between submitted probes were 2.148 ms and 3.031 ms.
Probe spacing and transport delay contribute to the reply interval.
Each of the 255 captured emissions had one valid reply.
Another 20 submitted probes had no corresponding packet evidence.
The DUT Trace and packet windows have separate time origins.

[Device timeline](case-switch-timeline.png) · [Packet window](case-packet-window.png) · [Case values](case-summary.json) · [Original evidence verification](case-original-verification.json)

## Standalone EXB2

| Suite | Accepted runs | Batches | Rounds | Operator elapsed with build (s) |
| --- | ---: | ---: | ---: | ---: |
| Medium | 64 | 64 | 192 | 853.420 |
| HAL Full | 40 | 4,000 | 12,000 | 4,590.962 |
| XPOST Full | 120 | 12,000 | 36,000 | 9,263.987 and 5,182.199 |

The standalone run sets are disjoint from both campaigns and from one another.
The XPOST Full plan is `acbe3637-645e-4dd8-9887-3ddc50c96237`.
The original runner completed 77 keys before the database connection dropped.
The database restarted at 09:01:30 UTC on December 2.
It retained the JIT `matmul` third repeat in `running` with zero batches.
The recovery runner collected 43 missing keys.
The accepted retry `470ebd7a-3ea6-487f-b591-ea276386565a` links to attempt `007eec5b-b735-48f8-96e6-3e7a10e98540`.
The recovery preserved all 77 original accepted run IDs.

| XPOST Full part | Source revision | Runner SHA-256 |
| --- | --- | --- |
| Original | `ee3a72f5691595ed754d4942b2c6869d0e294dc9` | `9e0dfb4649dbf995424bf73057ef6991022903fc4d35db0d8acad44b27c48b84` |
| Recovery | `0f56973fe7aaa6a582f241973f16c684098cc149` | `2b8b7e919b06bccee6f16b3c10a6319f36dd599165ec3237c05a91b665e794a5` |

The deployment, input, transport, measurement, and batch validation source sections match across the two revisions.
Each new run records its actual runner revision and the original plan revision.
The SQL readback requires both explicit revisions for this plan.
It checks the original plan ID and preserved deployment for both parts.
The original and recovery legs used one and two Firmware ELF writes.
They used 16 and nine cold XDP writes.

[Standalone Medium](standalone/medium/medium-values.json) · [HAL Full](standalone/hal-full/hal-full-values.json) · [XPOST Full](standalone/xpost-full/xpost-full-values.json)
[Recovery reconciliation](standalone/xpost-full/settlement.json) · [Source identity](standalone/xpost-full/recovery-measurement-identity.json) · [Operation evidence](standalone/xpost-full/suite-operation-evidence.json)

## Paired network diagnostics

Diagnostic `37be2124-92b3-46c6-913e-d6276b69943e` qualified 48 arms in 24 pairs.
Each pair uses the same AOT workload, rate, and DUT boot.
Each comparison has three pairs at a given rate.
The runner alternates which arm it measures first.

The copy treatment averaged 22.5 to 47.7 fewer unique replies per sender second across the four tested rates.
Its mean loss fraction was 1.74 to 2.79 percentage points higher than the paired zero-copy control.
The mean difference between run median round-trip times was 0.417 to 2.949 ms.
The table preserves the direction and size of each paired change.
These measurements apply to the bench and configured packet windows.

The lookup timing control records the hit, miss, and empty-probe histograms.
The report preserves queue and receive ownership counters during each arm.
At 4,000 packets/s, the measured Firewall legal delivery fraction fell by 5.92 points with lookup timing enabled.
The three pairs showed zero mean change in the target-key hit fraction.
The lower tested Firewall rates had equal paired mean legal delivery fractions.

The clock probe completed both intervals.
The raw counter rate was 16 MHz, or 62.5 ns per tick.
The exported clock reports microseconds.
The largest observed back-to-back exported time difference was 19 µs.
The raw intervals were 145.125 µs and 2,004.563 µs.
The corresponding exported intervals were 122 µs and 2,004 µs.
These are observations from the recorded probe.

[Paired figure](network-diagnostics/paired-tx.png) · [Pair values](network-diagnostics/diagnostic-values.json) · [Group values](network-diagnostics/diagnostic-group-values.json)

## Input-size sweep

Scale suite `18dda4f2-76b2-4380-9748-93003e64acc5` qualified 264 runs, 1,320 batches, and 3,960 rounds.
All four modes used the same input for each workload and size.
The sweep uses seed 1 and variant 0.
Each of the 88 mode-and-size points uses three runs.
Each run contributes a mean over five batches, with three completed rounds per batch.
The curve and error bar show the mean and sample standard deviation of those three run values.

The matrix sweep used orders 2, 4, and 8.

| Mode | Order 2 (µs/round) | Order 4 (µs/round) | Order 8 (µs/round) |
| --- | ---: | ---: | ---: |
| HAL | 11.844 | 18.200 | 63.489 |
| AOT | 5.000 | 22.333 | 148.667 |
| JIT | 30.733 | 150.311 | 993.667 |
| rBPF | 845.578 | 4,061.711 | 27,171.378 |

These are scale means.
The fixed input EXB2 figure uses a separate sample set.
The scale table gives each run's value, input digest, and expected response digest.
The original batch rows identify the DUT boot and epoch.

[Scale curves](scale/exb2-scale.png) · [Exact scale values](scale/scale-values.json)

## Reproduce the figures

Run the commands from the repository root.
Set `data` to this result directory.
Set `out` to a directory for the regenerated plots and tables.
Use the source readback procedure for the original artifact UUIDs and SHA-256 digests. [Sample and artifact contract](../SAMPLES.md)

```sh
data=analysis/medium/6d1f8dcd-1b41-4a65-a5cf-990683f69267
out=$(mktemp -d)
(cd "$data" && shasum -a 256 -c SHA256SUMS)
python3 analysis/medium/plot_full_exec.py "$data/full-keys.jsonl.gz" "$out/exb2-full.png" \
  --batches "$data/full-exb2-batches.jsonl.gz" --table "$out/exb2-bar-values.json"
python3 analysis/medium/network_sample_statistics.py all "$data/full-keys.jsonl.gz" \
  "$data"/network-full-*.jsonl.gz --plots "$out/network-plot-input.json" \
  --table "$out/network-values.json"
python3 analysis/medium/plot.py "$out/network-plot-input.json" "$out"
python3 analysis/medium/plot_case.py "$data/case.json" "$out" --table "$out/case-summary.json"
```

Use volume `medium` with the files in `medium/` to replay its network plots.
Use `run-evidence` records to locate the original bytes in the experiment database.
Each record preserves its run, condition, artifact UUIDs, clock identities, and digests.
Use the source SQL in a read-only database session.
The plotting inputs and accepted-key files do not require database access.

Replay the scale and paired plots with the same result directory.

```sh
python3 analysis/medium/plot_exec_scale.py "$data/scale/scale-batches.jsonl.gz" \
  "$out/exb2-scale.png" --table "$out/scale-values.json"
python3 analysis/medium/plot_network_diagnostics.py "$data/network-diagnostics/diagnostics.jsonl.gz" \
  "$out/paired-tx.png" "$out/diagnostics-decoded.json" \
  --samples "$data"/network-diagnostics/network-diagnostic-*.jsonl.gz \
  --pairs "$out/diagnostic-values.json"
python3 analysis/medium/standalone_sample_statistics.py xpost-full \
  "$data/standalone/xpost-full/xpost-full-keys.jsonl.gz" \
  "$data/standalone/xpost-full/xpost-full-batches.jsonl.gz"
```

The membership check records 1,333 accepted runs and two original interruptions.
It checks all seven scopes against prior campaigns and the eight pilot IDs.
Each published data file has a SHA-256 entry in `SHA256SUMS`.

[Scope membership verification](suite-membership-verification.json) · [Public command replay](public-replay-verification.json)
