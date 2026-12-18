# Medium experiment

Select `medium` or `all` in `xpost-test/profile.toml`.
Both selections start with read-only readiness checks.
The maintainer authorizes the start after implementation and preflight pass.
The selected phase includes the device acceptance checks.
TR3000 runs `./xpost-test` without arguments.
The script for a formal run is `./xpost-test/scripts/xpost-test.fish`.
The runner stops before device writes if a readiness check fails.
Network attribution must qualify each planned Trace and DROP Metrics cell.

## Deployment preflight

The new Just TX workload requires a map-free XDP ELF.
The runner checks the map count before any device write.
The previous release still counted packets in a map.
Keep the previous measurements under their original release identity.

The Agent uses [libbpf-mcu v0.1.4](https://github.com/nan-mu/libbpf-mcu/releases/tag/v0.1.4) at `eb443f310c5dfe058c13d35833d39af2633e7a7b`.
The inventory checks 45 deployments across 15 archives.
Full preflight checks 35 program and mode pairs and 44 target bindings.
The bindings include separate Metrics and Trace Firmware ELFs for network programs.
Medium preflight omits Case.
The [v0.1.0 ledger](libbpf-mcu-v0.1.0.sha256) records the earlier release with zero deployments.

Run `cargo build-hal-all` from `examples/exec_bench_hal` before preflight.
The HAL EXB2 cell uses eight firmware groups. Each workload has its own Firmware ELF.
See the [HAL EXB2 build instructions](../../examples/exec_bench_hal/README.md).

Provide the Wi-Fi build inputs for each network example before building its Firmware ELF.
Use the local `.env` paths described in the [README](../../README.md).
The phased preflight checks the linked Wi-Fi input marker before any device write.
Run these checks from the repository root on the Mac.

```bash
cargo run --manifest-path xpost-agent/Cargo.toml --target aarch64-apple-darwin -- preflight --stage full
cargo run --manifest-path xpost-agent/Cargo.toml --target aarch64-apple-darwin -- preflight --inventory
cargo run --manifest-path xpost-agent/Cargo.toml --target aarch64-apple-darwin -- preflight --xdp just_tx
cargo run --manifest-path xpost-agent/Cargo.toml --target aarch64-apple-darwin -- preflight --xdp case_mark_idle
```

Preflight can fetch archives. It uses the Agent release cache.
The command checks existing board builds and opens no device session.
It lists each target that lacks a matching linked firmware or deployment.
The output separates the release SHA-256, prepared XDP ELF SHA-256, and image payload SHA-256.

The network and case carriers declare 3584-byte slots.
Exec has a 12288-byte SRAM slot and a 16384-byte cold storage capacity.
The v0.1.4 JIT payload for `matmul` is 11808 bytes.
The Agent binds each image to the linked Firmware ELF.
It uses the published fixup sites for native images.
The rBPF payload retains its bytecode and map indexes.
Case uses `case_swap` in slot A and the `case_mark_idle` alias in slot B.
The alias uses the payload from `case_mark.7z`.

## Agent session

Start the service from `xpost-agent/` on the Mac.

```sh
cargo run --release --locked -- serve --bind 0.0.0.0:9240
```

Keep the execution session open through the experiment.
Press Ctrl+C after the runner finishes.
See [Agent operation](../../xpost-agent/README.md) for the HTTP endpoint and startup check.

## Planned matrix and time budget

Choose the campaign size in `profile.toml`. Rebuild after each profile change.
Use `all-plan` to print both full phases and their attempt counts.
Use `all-preflight` to check full deployment and collector readiness from TR3000.

| Full phase | Modes | Cells | Planned attempts |
| --- | --- | ---: | ---: |
| One | HAL, AOT | 14 | 322 |
| Two | JIT, rBPF, one separate AOT Case | 15 | 323 |
| Total | Four modes | 29 | 645 |

Each mode runs 13 target rates from 400 to 4000 pps for each network Metrics experiment.
Each rate uses three repeats. Send for 30 seconds and observe for one second.
Keep the tcpdump export wait after the reply deadline.
Set `[probe].capture_rx_iface` to the DUT-facing bridge member.
Disable `rx-gro-list` on that member during the campaign.
On the bench TR3000, the DUT-facing member is `phy0-ap0`.
For systems with ethtool, use `ethtool -K phy0-ap0 rx-gro-list off` and restore the prior setting after capture.
The runner checks the feature before writes and around each Just TX capture.
EXB2 uses five runs per workload and 100 qualified batches per run.
Prepare both Case images before measuring the one A-to-B switch.
Traffic and observation alone take 14,508 seconds. The full campaign has no one-hour limit.

Set `medium_stage = "hal-aot"` for phase one.
Set `run = ["medium-plan"]` to print the selected plan.
Set `run = ["medium-preflight"]` to check readiness on TR3000.
The check uses the matching Agent HTTP endpoint and verifies the protocol database.
Set `run = ["medium"]` for formal execution.

| Phase | Modes | Metrics | Trace | Attempts |
| --- | --- | ---: | ---: | ---: |
| One | HAL, AOT | 8 | 6 | 76 |
| Two | JIT, rBPF | 8 | 6 | 76 |
| Total | Four modes | 16 | 12 | 152 |

Run `exec_bench`, `firewall`, `just_tx`, and `just_drop` in that order.
Group Firmware ELFs by digest within each experiment.
Keep rates and repeats within each firmware group.
Each phase uses 36 five-second network Metrics windows.
Each phase uses one tagged Just TX and Just DROP Trace probe per mode.
Firewall Trace uses one hit and one miss per mode.
EXB2 measures two batches per workload.
Each mode runs eight workloads.
Resume checks the Firmware ELF digest for each HAL workload.
Keep earlier C HAL attempts under their original campaign ID.
Start a new campaign ID for the native Rust HAL baseline when the previous campaign used C HAL.

Publish phase one reconciliation, figures, and unqualified conditions before phase two.
Set `medium_stage = "jit-rbpf"` for phase two.
Set `medium_resume_id` to the same campaign UUID.
Set `medium_resume_experiment` to retry one experiment in that phase.
Preflight and reconciliation still cover all cells in the phase.
The runner requires a compatible, qualified run for every phase one key.
It checks the original campaign manifest before it resumes.
The runner resumes with compatible qualified attempts from the selected phase.
An explicit replacement analysis identifies its predecessor in `supersedes_analysis_id`.
Both analyses must use the same raw evidence digest.
The terminal audit identifies the accepted run IDs for plotting.

Use `dev` for standalone HAL smoke. Medium omits Case.
Count firmware flashes and cold installations across both phases and resumes.
Record diagnostics, pauses, and retries separately.
The combined medium execution target is 60 minutes.

## Procedure and result criteria

```text
before any device write:
  check all released deployments, firmware bindings, and slot capacities
  check the dedicated PostgreSQL database and the Protocol V1 tables in `release`
  check target identity and support for required callbacks
for each firmware group:
  check the installed identity when resuming
  reuse an attested matching Firmware ELF and XDP ELF
  verify the network dataplane before the first acquisition window
  run all modes and collection variants served by the firmware
  keep installs outside the sample loop except when the sample measures them
  prepare: reserve a collection epoch
  arm: obtain baseline S0 and open the observation window
  run the stimulus, then drain
  freeze: wait for observations in flight and obtain S1
  read: export the selected variant
  release: release the session
  save the attempt and query its run_id
```

Use the same boot, epoch, profile, and series for Counter and Histogram deltas.
Read Gauge snapshots directly.
Keep one board-specific frozen histogram calibration per comparison boundary.
Record the tick rate and clock domain for each clock.
The case Trace firmware implements the five session callbacks.
The network and EXB2 carriers use embeprom 0.3.0 counters.
Network Trace records probe identity when the firmware can read the tag.
The runner checks the scope of DUT counts before it attributes them to a stimulus.

- **Firewall.** Bind once per mode. Before each window, reset known hit and miss keys.
  Pace mixed traffic for Metrics. Send one tagged hit or miss per Trace window.
  After drain, compare unique legal tokens and blacklist deltas.
  Legal delivery divides matched legal tokens by successful legal sends.
  Divide the targeted blacklist-key delta by successful illegal sends.
  Record hits on other keys separately. Reject changed keys or decreasing counters.
  Keep ratios above one for investigation. Return NULL for a zero denominator.
  Mark a window inconclusive when the DUT observes neither traffic class.
- **Just drop.** Bind the minimal DROP policy once. Check connectivity and pin the neighbor before enabling DROP.
  Send tagged probes. Freeze after drain. Separate normal DROP from runtime faults.
  Divide successful sends by the monotonic host send interval for offered pps.
  Divide attributed ingress and completed-drop counts by the DUT window.
  Use socket discard on HAL and completed XDP DROP on XPOST.
  Mark unattributable device counts inconclusive.
- **Just TX.** Start TX/RX capture before arming the window.
  Check tagged ingress against submitted packets and unique replies.
  Use socket ingress for HAL and driver ingress for XPOST.
  Require one complete tagged Trace path and one matching reply for the Trace probe.
  Send JTX1 with run UUID and sequence. Wait for bounded drain and freeze.
  Compare the full returned frame. Count unique valid replies, duplicates, late replies, and corrupt replies.
  Use successful sends for the loss denominator. Qualify loss only with valid capture and clock evidence.
  Mark zero replies without tagged DUT ingress as inconclusive.
  Use unique TX and first valid RX timestamps on the same clock for RTT.
- **EXB2.** Select the static HAL entry or install the required XDP ELF once per program and mode.
  Prepare one 8258-byte buffer per sample. Call the program once with the full buffer.
  The program executes every round internally. Observe the batch outside the call.
  Record XDP action or direct-entry status separately from the buffer status.
  Check completed rounds, result, digest, input, and padding.
  Check every scratch byte for copy, bsort, and HAL matmul.
  Report ticks per round only for a correct batch measured on the DUT clock.
- **Case.** Prepare A with `case_swap` and B with `case_mark_idle`.
  Send 40-byte UDP probes with JTX1 tags and an eight-byte zero tail.
  Check version 2 for A and version 1 for B. Check the complete reply frame.
  Restore A as active and B as staged. Arm one Trace epoch and publish B once.
  Keep the tcpdump capture tail after the first valid B reply.
  Store the original pcap, Trace events, switch reply, and preparation under one run ID.
  Plot packet capture times and device Trace ticks in their own clock domains.
- **Lookup.** Use the Firewall diagnostics.
  For firewall, capture separate hash hit and miss buckets at 400, 1400, and 4000 pps.
  Keep zero samples distinct from zero duration. Just TX and Just DROP use no maps.
- **Dev.** Run HAL smoke with short, known inputs. Check the dataplane result.
  Leave the formal database untouched.

## EXB2 qualification vectors

All rows use three rounds, seed 1, variant 0, a 64-byte little-endian header, and a total capacity of 8258 bytes.
Initialize scratch with `a5` and remaining padding with `cc`.
Set request status to `0xffffffff`.
In the historical host check, the published C direct entry returned 0 for the original seven tasks.
The HAL matmul vector comes from its [workload design](../../examples/exec_bench_hal/exb2/matmul.md).
Every response preserved the input and padding and reported status 0 and completed 3.
An XDP execution should return `XDP_PASS` (2) on success or `XDP_ABORTED` (0) on error.

| Task | n | Input | Result low | Result high | Digest | Scratch output |
| --- | ---: | --- | --- | --- | --- | --- |
| noop | 0 | empty | 0 | 0 | `91efd7d5` | — |
| prime | 19 | empty | 8 | 19 | `91efb91a` | — |
| log2 | 4 | u32 values 0, 1, 4, 255 | 9 | `0000048a` hex | `91fe55a4` | — |
| copy | 4 | hex `44 20 82 3c` | 4 | 0 | `91efe859` | hex `44 20 82 3c` |
| fletcher32 | 3 | hex `01 02 03` | `04050204` hex | 0 | `199d264a` | — |
| bsort | 4 | u32 values 8, 2, 1, 8 | 1 | 8 | `91efbaee` | u32 values 1, 2, 8, 8 |
| strcmp | 4 | `abcz\0abdz\0` | `ffffffff` hex | 3 | `664ce84e` | — |
| matmul (HAL) | 2 | u32 matrices A = [[1, 2], [3, 4]] and B = [[5, 6], [7, 8]] | 19 | 50 | `91eee432` | u32 matrix [[19, 22], [43, 50]] |

The 88-byte `workload_v2` design had no runtime caller at the review head.
The published ABI replaces that design.
The standalone `exec_bench` selection uses EXB2.

## Database and review

Configure and check the [experiment database](database.md) before collection.
The runner checks Protocol V1 readiness before the first firmware write.
When a Case write fails, read the temporary evidence directory printed for that run.
Read the run with [medium_run.sql](../sql/medium_run.sql) and its `run_id` parameter.

The read query selects the mode table for the run and returns the condition, config, result, and artifact identities.
It also returns the Metrics snapshots or Trace events and available experiment-specific observations.
Read the original bytes from `release.bench_artifact.original_bytes` with the returned artifact ID.
The SQL fixture check wrote EXB2 rows for all four modes and read each run with this query.
The check also exercised the network and case query paths with blocked fixture rows.
A second DDL apply rejected the existing objects.
These checks used a disposable PostgreSQL instance.

Read each `XPOST_RESULT` line as an attempt ends.
Query its run ID and update the English PR while independent attempts continue.
On a database write failure, query the original run ID before attempting recovery.
Preserve failed attempts. Give each retry its own run ID.
Include the analysis, fixture scope, and retry evidence in the current PR.
Use actual runs for the PR figures. Report missing and unqualified samples explicitly.
Report total wall time, extra time for diagnosis and retries, and the four device action counts.

## Standalone EXB2 map workloads

Select `run = ["exec_bench"]` in `profile.toml`.
Use these settings in `config/exec_bench.toml` for the native baseline.

```toml
modes = ["hal"]
workloads = ["map_array", "map_hash"]
sampling = "scale"
```

The XPOST modes require a pinned release with both programs.
Select `modes = ["aot", "jit", "rbpf"]` for that collection.
An empty workload list keeps the eight compute workloads.
The Medium and Full campaign matrices keep their original compute selection.

Task 8 uses an Array Map. Task 9 uses a Hash Map.
Both use eight 32-bit keys and 32-bit values.
HAL uses a Rust array or a fixed-capacity hash table.
Each invocation runs three rounds.

Each batch selects one operation. The runner records it as `map_operation`.

1. Set each key k to k + 1.
2. Run n operations on key i modulo 8. The iteration index i starts at zero.
   - For `read` (variant 0), call `bpf_map_lookup_elem`. Add the returned value to the sum.
   - For `write` (variant 1), call `bpf_map_update_elem` with i + 11. Add the submitted value to the sum.
3. Read all eight values. Weight each value by its key plus one.

At n = 32, the two sums are 144 and 204 for reads. They are 848 and 1428 for writes.
The runner checks all 8258 bytes, including the digest over three rounds.
Each round includes initialization and final reads. The first Hash round can insert new keys.
HAL constructs its local table each round. XPOST reuses the map.

Medium and Full use 32 operations per round.
Scale uses 8, 32 and 128 operations. Each size and operation has three runs of five batches.
Export the selected runs with [exec-batches.sql](../../analysis/medium/exec-batches.sql).
Run `python3 analysis/medium/map_scale.py READBACK.jsonl` from the repository root for Scale.
The report checks the input and response digests against an independent reference.
The primary estimate uses 8 and 128 operations. The two adjacent intervals show how the estimate changes with n.
For a standalone Full export, set `map_workloads=map_array,map_hash` in psql for `standalone-exb2.sql`.
The readback key includes the operation.
Within each series it divides the change in mean round time by the change in operation count.
The estimate includes loop overhead and the sum. Timer resolution can obscure small differences.
HAL times the native entry through response publication. XPOST times the engine call.
Keep these intervals separate.

## Paired controls and EXB2 input size

Build the `firewall-metrics-lookup` and `just-tx-metrics-copy` Firmware ELFs from their profiles.
Set `run = ["network-diagnostics"]` in `profile.toml`.
Run the formal upload script again.
Record the diagnostics UUID printed by the runner.
The runner pairs AOT lookup timing off and on at 400, 1400, and 4000 PPS for Firewall.
Each Firewall run records the hit and miss histograms separately.
Just TX compares copy and zero-copy at 1400, 1600, 2000, and 2400 PPS.
Each pair uses the same firmware, container, and queue configuration.
The runner uses three pairs per condition and reverses the order in the second pair.
Read diagnostic batches with [network-diagnostics.sql](../../analysis/medium/network-diagnostics.sql).
The Just TX rows record the early and late RX releases, allocation failures, and queue depths.
They also retain a clock probe from timer group 1 at nominal intervals of 100 and 2,000 microseconds.
Compare the raw SYSTIMER ticks and the rounded ticks at each interval.

After formal EXB2 collection, set `run = ["exec_bench"]` in `profile.toml`.
Set `sampling = "scale"` in `config/exec_bench.toml`.
Select all four modes.
Leave the workload list empty.
Run the upload script again.
Record the new run IDs.
Each size uses three independent runs, five batches per run, and three rounds per batch.
The runner uses seed 1 and variant 0.
The scale grid uses the ABI unit for each workload.
The matrix grid uses orders 2, 4, and 8. The no-op grid uses n=0.
Read the grid and the deterministic input generator in [exb2.rs](../common/src/exam/exb2.rs).

Read the accepted campaign mapping with [full-keys.sql](../../analysis/medium/full-keys.sql).
Read each standalone EXB2 suite with [standalone-exb2.sql](../../analysis/medium/standalone-exb2.sql).
For XPOST Full, supply the sweep's UUID with `psql -v plan_id=<uuid>`.
Read untrimmed EXB2 evidence with [exec-batches.sql](../../analysis/medium/exec-batches.sql).
Retain failed run IDs for transport analysis.

To resume an interrupted standalone XPOST Full plan, keep the original modes and select Full sampling.
Set `resume_plan.id` and `resume_plan.original_revision` in `config/exec_bench.toml`.
Keep `retry_run_ids` empty for this entry.
Check that the previous runner stopped.
Run the formal script with the `exec_bench` profile.
The runner checks the saved manifest under the plan lock.
It skips qualified keys and collects missing keys.
An interrupted attempt with zero stored batches retains its original row and gains a linked retry.
The resume rows preserve the original plan revision and the new runner revision.
Check the recovery revision against the source before accepting a mixed-revision plan.
Pass the original `revision` and the explicit `resume_revision` to `standalone-exb2.sql`.
