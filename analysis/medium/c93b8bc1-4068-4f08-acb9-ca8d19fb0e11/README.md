# libbpf-mcu v0.1.3 experiment readback

The ESP32-C3 executes the workloads. TR3000 sends probes, runs the experiment scheduler, and records Protocol V1 evidence in PostgreSQL.
The fixed-input cohort uses xpost source `d46c8b6e0a4c0d7d76242736d04ccd06289fabe9` and libbpf-mcu release source `917cceb77ec0016820a0b0092916873111004022`.

## Identities

| Suite | Selection |
| --- | --- |
| Two-stage Medium | `ff28f885-7771-4d18-939f-c6945d63e4f5` at `56757711d43f0fa4d1361d01d943b3616725cdac` |
| Formal Full | `c93b8bc1-4068-4f08-acb9-ca8d19fb0e11` at `d46c8b6e0a4c0d7d76242736d04ccd06289fabe9` |
| Superseded Full sample | `8863905b-d61c-4103-a1ee-8eb16f643fa1` at `a45bb371ad37e768a7cbb419a4d41e353cb2f17c` |

The superseded cohort retains 28 original attempts, including the timed-out HAL Fletcher32 run `f0bc658b-1da3-4e24-840d-0d74015e778d`.
Select replacement Full by its campaign ID. Use superseded data for the transport comparison.


## Full results

Each Full stage exited 0. The readback qualified 322 HAL/AOT keys and 323 JIT/rBPF and Case keys.
The campaign contains 468 network Metrics runs, 16 network Traces, 160 EXB2 runs, and one AOT Case.
Each EXB2 run contains 100 qualified batches of three rounds.
[Full key readback](full-keys.jsonl) · [Audit](../../../.audit/taskbook/mcp/xpost/35e54bf083d6f4382d50ecd8ffcafa0ae8dcccee.md)

- The [EXB2 bars](exb2-full.png) use all 100 batches in each of five runs per mode and workload. The aligned lower panel shows HAL, AOT, and JIT detail. [Run means](exb2-bar-values.json)
- The network curves show three runs per mode and rate. Points show individual runs. Lines show means. Error bars show sample standard deviation. [Firewall](firewall.png) · [Just DROP](just_drop.png) · [Just TX](just_tx.png) · [Plot data](network-metrics.json)
- The single AOT Case run shows the A-to-B change on three distinct clocks. The capture contains 265 attributable emissions. All received a valid reply. The first 29 probes had no wire observation. [Replies](case-packet-window.png) · [Timeline](case-switch-timeline.png) · [Counts and digests](case-summary.json)

At 1,400 PPS, AOT Just TX had zero observed qualified loss across all three runs.
At 1,600 PPS, its mean loss was 0.13% with 0.02 percentage points sample SD. The mean of run median RTTs rose from 6.223 to 14.307 ms.
At 2,000 PPS, the mean loss reached 17.63% and the mean median RTT reached 25.72 ms.
The paired diagnostic tests the buffer ownership hypothesis in separate AOT windows.
The plotted Full curve alone establishes the change in performance.

The independent release check reconstructed every stored container from its original release member and Firmware ELF layout. [Release members and Firmware ELFs](release-audit.json) · [Bindings](release-bindings.json)

## Paired AOT diagnostics

Three pairs at each rate compared copy against zero-copy. Every copy arm returned the queued RX buffers early.
Mean paired loss increased by 1.46, 3.02, 2.12, and 1.61 percentage points at 1,400, 1,600, 2,000, and 2,400 PPS.
TX claim failures increased in every copy arm. The pending queue peaked at 32 in both paths.
The diagnostic used a five-second send window with a 250 ms drain.
The copy arm changes receive-buffer ownership and adds allocation and copying work.
The experiment leaves the role of buffer ownership in the 30-second Full runs unresolved.
[Paired TX figure](paired-tx.png) · [Run IDs, pairs, lookup histograms, and clock readback](paired-network.json)

The timing-on controls captured Firewall hit and miss at 400, 1,400, and 4,000 PPS and Just TX at 1,400 PPS.
The data show measurable probe overhead at the highest Firewall rate and the tested Just TX rate.
The SYSTIMER probe records both raw ticks and the rounded microsecond view.

## Input-size sweep

The scale runner qualified 264 runs and 1,320 batches. All 3,960 iterations completed.
Each mode ran the same 22 inputs. Each size has three independent runs of five batches.
Each batch uses three rounds, seed 1, and EXB2 variant 0.
The full 8,258-byte output matched the independently generated producer golden, including the asymmetric 2-, 4-, and 8-order matrices.
The scale figure labels panels with a logarithmic y-axis.
[Scale figure](exb2-scale.png) · [Inputs, accepted IDs, and curves](scale-accepted.json) · [DUT batches and digests](scale-batches.jsonl)

## Read-only reproduction

Configure the PostgreSQL connection for the lab's `experiments` database.
Run the SQL from the repository root.
Use the accepted mappings as the run selection. Use the fixed Case UUID below.
The shell example uses Bash and Python 3. The figures used Matplotlib 3.9.4.
Each SQL file starts a read-only transaction.

~~~sh
case_id=dc7c356b-5fce-46dc-8374-3c0f959a59fc
paired_diagnostic_id=6b1fea51-1bfd-4e3a-845b-2be542b1777b
full_readback=analysis/medium/c93b8bc1-4068-4f08-acb9-ca8d19fb0e11/full-keys.jsonl
full_network_ids=$(python3 -c '
import json, sys
rows = (json.loads(line) for line in open(sys.argv[1]))
print(",".join(
    attempt["run_id"]
    for row in rows
    if row["key"].split("/")[0] in ("firewall", "just_drop", "just_tx")
    for attempt in row["attempts"]
    if attempt["qualified"] and attempt["compatible"]
))
' "$full_readback")
exb2_attempt_ids=$(python3 -c '
import json, sys
rows = (json.loads(line) for line in open(sys.argv[1]))
print(",".join(
    attempt["run_id"]
    for row in rows
    if row["key"].startswith("exec_bench/")
    for attempt in row["attempts"]
))
' "$full_readback")
scale_attempt_ids=$(python3 -c '
import json, sys
s = json.load(open(sys.argv[1]))
print(",".join(list(s["accepted_run_ids"].values()) + [
    attempt for rows in s["unaccepted_attempts"].values() for attempt in rows
]))
' analysis/medium/c93b8bc1-4068-4f08-acb9-ca8d19fb0e11/scale-accepted.json)
mkdir -p figures
psql -qAtX -v ON_ERROR_STOP=1 -v campaign=c93b8bc1-4068-4f08-acb9-ca8d19fb0e11 \
  -f analysis/medium/full-keys.sql > full-keys.jsonl
psql -qAtX -v ON_ERROR_STOP=1 -v volume=medium -v campaign=ff28f885-7771-4d18-939f-c6945d63e4f5 \
  -f analysis/medium/full-keys.sql > medium-keys.jsonl
python3 analysis/medium/plot_full_exec.py full-keys.jsonl full-exb2.png
psql -qAtX -v ON_ERROR_STOP=1 -v campaign=c93b8bc1-4068-4f08-acb9-ca8d19fb0e11 -v runs="$full_network_ids" \
  -f analysis/medium/network-plot-input.sql > full-network.json
python3 analysis/medium/plot.py full-network.json figures/
psql -qAtX -v ON_ERROR_STOP=1 -v run="$case_id" \
  -f analysis/medium/case-plot-input.sql > case.json
python3 analysis/medium/plot_case.py case.json figures/
psql -qAtX -v ON_ERROR_STOP=1 -v runs="$exb2_attempt_ids" \
  -f analysis/medium/exec-batches.sql > exec-batches.jsonl
python3 analysis/medium/exb2-timing-report.py exec-batches.jsonl exb2-timing.json
psql -qAtX -v ON_ERROR_STOP=1 -v runs="$scale_attempt_ids" \
  -f analysis/medium/exec-batches.sql > scale.jsonl
python3 analysis/medium/plot_exec_scale.py scale.jsonl figures/exb2-scale.png
psql -qAtX -v ON_ERROR_STOP=1 -v id="$paired_diagnostic_id" \
  -f analysis/medium/network-diagnostics.sql > paired.jsonl
python3 analysis/medium/plot_network_diagnostics.py paired.jsonl figures/paired-tx.png diagnostic-readback.json
~~~

For standalone EXB2, run `standalone-exb2.sql` with the runner revision, selected attempt IDs, and the suite name.
Use `medium`, `hal-full`, or `xpost-full`. Supply the actual attempt IDs, including failed attempts.
Use the plan UUID stored by `xpost-full` to check provenance and request a targeted retry.

## Raw network recomputation

Select a Just TX run from the Full key readback.
Read its original capture and compare qualified replies and RTT to its stored analysis.
The example selects the AOT 4,000-PPS first repeat.

~~~sh
psql -qAtX -v ON_ERROR_STOP=1 -v run=4674f5a6-1370-47f5-b913-d32f205f2b6e \
  -f analysis/medium/tx-wire-readback.sql > just-tx-raw.json
python3 analysis/medium/check-tx-wire.py just-tx-raw.json
~~~

For Firewall and Just DROP, select their run IDs from the same readback.
Read the tagged probe attribution and raw DUT Metrics or Trace.
The decoder recomputes the counts and checks the original artifact digests.

~~~sh
psql -qAtX -v ON_ERROR_STOP=1 -v runs="$counter_run_ids" \
  -f analysis/medium/network-counter-readback.sql > network-counter-raw.jsonl
python3 analysis/medium/check-network-counters.py network-counter-raw.jsonl
~~~

## Timing and denominators

Full EXB2 measures each DUT batch from the native workload or XPOST invocation entry through the response. Divide elapsed DUT ticks by tick frequency and completed rounds.
Each bar averages five run means. Each mean includes all 100 batches, including index 0.
Error bars show sample standard deviation across the five means.

The network sender targets a selected packets-per-second rate. Full sends for 30 seconds and observes replies for one second.
Firewall uses submitted legal tokens and submitted illegal probes as its denominators.
Just DROP counts tagged ingress, normal drops, and faults on the DUT.
Just TX computes loss from unique qualified returns and submitted probes. Its round-trip time uses both records in one pcap clock domain.

The Case figure shows separate DUT, TR3000 monotonic, and pcap time axes.
The last A to first B reply gap includes probe spacing and network delay.
The nominal probe cadence is 2 ms. The observed median and maximum sender intervals are 2.136 and 2.800 ms.
Case control and publish durations come directly from DUT Trace ticks.
Use the pcap clock only for packet intervals.

The [timing readback](exb2-timing-by-epoch.json) retains batch zero and reports its difference from later batches.
It records the DUT boot, epoch, arm-to-first-batch time, and previous same-workload idle period.
The data expose the repeat-dependent HAL parity pattern and persistent rBPF matrix and strcmp pattern.
The reported DUT parity persists across the observed host cadence.
The captured timings leave cache, interrupts, and scheduling effects unresolved.
[First batch](https://github.com/nan-mu/xpost/issues/43) · [Parity](https://github.com/nan-mu/xpost/issues/44) · [Clock](https://github.com/nan-mu/xpost/issues/45) · [Transport](https://github.com/nan-mu/xpost/issues/46)
