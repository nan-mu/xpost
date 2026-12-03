# PR50 network and timing acceptance

This report replays PR48 Full and scale exports.
It also reuses the board records from the first PR50 round.
Full and scale use different inputs and batch counts.
The replay uses only the accepted run IDs from each settlement.

## Reproduce the tables

Run from the repository root:

```sh
archive=analysis/medium/6d1f8dcd-1b41-4a65-a5cf-990683f69267
evidence=analysis/medium/pr50
out=$(mktemp -d)
PYTHONDONTWRITEBYTECODE=1 python3 analysis/medium/pr50_replay.py \
  "$archive" "$evidence/network-trace-bytes.json" analysis/dev/hal-strcmp "$out"
```

The replay calls the existing load-statistics and EXB2 validation functions.
It keeps original windows, run IDs, and timing samples.
The [network run ledger](network-runs.jsonl) contains all 468 load runs.
The [4,000 packet/s groups](network-4000.json) identify the 24 selected run IDs.
The [Trace table](network-traces.json) contains all 16 accepted network traces.
The [EXB2 table](exb2-timing.json) contains per-run facts and run-level summaries.
The DEV replay checks the condition manifest, both Metrics snapshots, and the fixed request and response digests.
It verifies the complete ordered batches before it calculates each run's timing.

## Network load results

The host submit rate divides successful submissions by the measured send window in seconds.
A negative deviation means the host submitted fewer packets per second than the target.
Firewall legal delivery divides unique matched legal tokens by successful legal submissions.
Target-key ratio divides the target blacklist key's counter increase by successful illegal submissions.
A target-key increase is an aggregate device observation.
Per-packet attribution requires the same probe identity at both observations.

Just TX throughput divides unique qualified replies by the send window.
A reply counts once per submitted sequence through the recorded drain cutoff.
The capture checks run and payload identity, packet length, clock order, and controller completion.
It also requires zero kernel capture drops.
The loss fraction divides submitted probes without a qualified reply by all successful submissions.
The drain cutoff applies to reply inclusion. The send window provides the throughput denominator.
The ledger preserves duplicate and late reply counts.

### At a target of 4,000 packets/s

Each cell gives the equal-weight mean of three load runs.
Rates use packets per second. The two deviation columns show percent of target.

| Mode | Firewall actual | Firewall deviation | Legal delivery | Target-key ratio | Just TX actual | Just TX deviation | Qualified replies/s | Loss |
| --- | ---: | ---: | ---: | ---: | ---: | ---: | ---: | ---: |
| HAL | 3,971.64 | −0.71% | 48.97% | 50.29% | 3,957.57 | −1.06% | 938.40 | 76.29% |
| AOT | 3,999.87 | −0.003% | 97.52% | 100.00% | 3,953.56 | −1.16% | 1,087.37 | 72.50% |
| JIT | 3,996.41 | −0.09% | 96.90% | 100.00% | 3,956.92 | −1.08% | 1,141.79 | 71.14% |
| rBPF | 3,902.28 | −2.44% | 40.84% | 100.00% | 3,370.51 | −15.74% | 72.17 | 97.85% |

The rBPF Just TX sender averaged 629.49 packets/s below target.
Its 97.85% loss still uses the number actually submitted.
The qualified sender capture contains an emission for each submitted sequence in these runs.
The device's UDP counter is a separate aggregate observation.
HAL counts after socket receive. XPOST counts in the Just TX program.
The counter cannot locate end-to-end loss for individual probes.
A matched device-ingress and send-completion record would narrow that boundary.

For example, AOT Just TX run `982d7ec0-73a0-4e58-9b14-edc1e01eb226` submitted 118,554 probes over 30,000,000,184 ns.
The device UDP counter increased by 117,037.
The host captured 32,452 unique qualified replies through the drain cutoff.
Four duplicate replies and zero late replies occur in that run.
The measured rates are 3,951.80 submissions/s and 1,081.73 replies/s.
The loss denominator is 118,554 and the numerator is 86,102.

AOT Firewall run `b9d08dc6-d61f-4ee8-81b8-710ad563b9be` used a 30,000,000,273 ns send window.
It submitted 119,998 probes with 12,000 legal and 107,998 illegal.
There were 11,744 matched legal tokens and 107,998 target-key increments.
Eleven off-target increments remain separate.

The replay now checks that observed Firewall tokens match submitted legal probes.
The old replay counted all unique observations.
The regression fixture supplies a foreign token and checks that the replay rejects it.
All 468 archived run values agree after the replay.
The older summary and Python 3.9 replay differ in the last bit of 224 sample standard deviations.
The largest relative difference is approximately 2.2 × 10⁻¹⁶.
The run-level results and rounded group conclusions agree.

### Just DROP and single-probe traces

The replay decodes both Metrics snapshots for every selected Just DROP load run.
Tagged ingress equals normal DROP in all 156 runs, with 39 per mode.
HAL uses tagged socket ingress and discard. XPOST uses tagged driver ingress and normal DROP.
This comparison uses the decoded device counter window.
It gives aggregate device completion after the observation point for each mode.

Each Trace contains one submitted probe and uses a 64-bit 1 MHz device clock.
The replay checks the run, boot, epoch, probe sequence, digest, and event dictionary version 4.
It checks every event against the order and the arm and freeze ticks.
Raw bytes came from a read-only query by accepted run ID.
The [byte records](network-trace-bytes.json) include the original artifact IDs and SHA-256 values.
Use the existing [artifact readback SQL](../read-artifact.sql) with those IDs to retrieve the original bytes.

| Mode | Firewall hit, µs | Firewall miss, µs | Just DROP, µs | Just TX, µs |
| --- | ---: | ---: | ---: | ---: |
| HAL | 295 | 307 | 267 | 350 |
| AOT | 315 | 325 | 211 | 244 |
| JIT | 313 | 323 | 231 | 235 |
| rBPF | 783 | 734 | 361 | 837 |

HAL intervals begin at `socket_rx`.
They end at `socket_discarded`, `socket_delivered`, `socket_discarded`, and `socket_send_queued`, respectively.
AOT, JIT, and rBPF use `driver_rx` to `driver_rx_end`.
Their traces show the policy action and driver discard, enqueue, or TX enqueue.
The Just TX endpoint records queueing. Host capture supplies the reply outcome separately.
A same-probe driver-to-socket interval is missing for HAL.
Compare the XPOST modes at their shared boundaries.
A single probe has no estimate of run-to-run variance under load.

AOT Firewall hit `ed318a57-555e-46ac-934b-d822dd95c9a0` shows DROP and normal discard.
AOT Firewall miss `06a92b3c-4b25-4ce3-a28c-6c5e30a83d95` shows PASS and driver enqueue.
Both traces contain one matched lookup helper span for the attributed probe.
The lookup spans cover the observed probe. A load-wide helper distribution needs more evidence.

## EXB2 timing

The primary mean includes the first batch of every run.
The later-only values remove batch 1 once per run.
The replay sorts by zero-based `sample_index`.
The parity columns use one-based physical batch numbers.
For example, sample index 1 is physical batch 2 and belongs to the even group.
Sample standard deviation uses the run means as observations.
The clock step is 1 µs per batch or 1/3 µs per round.

### Fixed-input Full

Each mode and workload uses five runs of 100 batches.
The table gives mean ± sample SD in µs per round.

| Workload | Mode | All batches | Later batches |
| --- | --- | ---: | ---: |
| strcmp | HAL | 4.243 ± 0.568 | 4.108 ± 0.595 |
| strcmp | AOT | 1.903 ± 0.009 | 1.901 ± 0.009 |
| matmul | HAL | 7.210 ± 0.513 | 6.989 ± 0.579 |
| matmul | AOT | 4.982 ± 0.007 | 4.980 ± 0.008 |

The first batch is uniquely slowest in 36 of 40 HAL runs.
In the first HAL matmul run, later even and odd medians are 14 and 22 µs per batch.
Those correspond to odd and even zero-based indices in the taskbook.
The other four HAL matmul runs report 22 µs in both groups on the same boot.
Dropping the first batch increases the between-run SD for both HAL workloads.
The 8 µs parity gap exceeds one clock step.

### Scale matmul

Each point uses three runs of five batches.
The replay checks matching input and golden digests within each size.
HAL and AOT write the full result within their respective measured calls.

| Order | HAL all | AOT all | HAL later | AOT later |
| --- | ---: | ---: | ---: | ---: |
| 2 × 2 | 11.844 | 5.000 | 7.083 | 4.944 |
| 4 × 4 | 18.200 | 22.333 | 14.639 | 22.333 |
| 8 × 8 | 63.489 | 148.667 | 60.028 | 148.667 |

All times use µs per round.
At 2 × 2, removing the first batch reduces the HAL minus AOT gap from 6.844 to 2.139 µs per round.
The 4.706 µs change accounts for about 69% of the original gap.
The later batches still show AOT ahead at 2 × 2 and HAL ahead at larger orders.
Both implementations perform the same number of products.
The differing validation, accumulator, bounds, store, and placement costs remain combined in these intervals.
The [machine-code notes](../../dev/hal-strcmp/machine-code.md) give both HAL ELF digests and the exact historical AOT payloads.
Exact historical HAL carrier addresses and per-component timing remain uncertain.

### Reused DEV strcmp

The four measured conditions each use one boot and five runs of 24 batches.
The first batch carries 1/24 weight in every run mean.
The 1 MHz clock measures the complete callback's batch interval.
The [first round](../../dev/hal-strcmp/README.md) records input identity, Firmware ELF digests, and the 482 full golden checks.

| HAL DEV condition | Boot | First batches, µs | All mean ± SD, µs/round | Later mean ± SD, µs/round |
| --- | ---: | --- | ---: | ---: |
| Original Flash | 447636303 | 92, 26, 29, 26, 30 | 4.731 ± 0.728 | 4.348 ± 0.763 |
| Masked Flash | 3251321505 | 95, 33, 33, 33, 33 | 4.056 ± 0.366 | 3.574 ± 0.040 |
| Inlined Flash | 3158618718 | 96, 66, 70, 65, 70 | 2.203 ± 0.176 | 1.235 ± 0.033 |
| Inlined RAM | 1808810017 | 4, 3, 4, 4, 4 | 1.294 ± 0.018 | 1.296 ± 0.013 |

Both inlined builds reduce the steady parity gap.
The RAM build removes the observed slow first batches relative to the inlined Flash control.
The later means are within one batch clock step of each other.
The observed inlined RAM mean is below PR48's AOT mean.
A kernel speedup estimate needs a shared inner boundary.
Masking still leaves slow first batches and steady parity.
The historical records lack per-batch interrupt counts.
The four build and boot combinations do not establish individual instruction costs or between-boot dispersion.
