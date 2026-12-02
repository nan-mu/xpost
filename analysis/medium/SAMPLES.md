# Rebuild experiment results from samples

Use the compressed exports listed in the result directory's checksum manifest.
Check them with `shasum -a 256 -c SHA256SUMS`.
Each JSON Lines record represents one run.
Keep failed attempts and their retry links in the exports.
Use the accepted keys to select plotted runs.

## EXB2

`exec-batches.sql` exports the complete batch sequence for each listed run.
Each run identifies its configuration, deployment or HAL build, and boot.
The batch fields include begin and end ticks, clock frequency, and completed rounds.
Check the actual and expected response digests for each accepted batch.
Divide the tick difference by the clock frequency and completed rounds.
Convert the result to microseconds.
Compute a mean per run before computing the group mean and sample standard deviation.
Retain batch zero and slow batches.
The HAL interval spans native execute entry through response publication.
The XPOST interval spans engine call entry through its return.

```sh
python3 analysis/medium/plot_full_exec.py full-keys.jsonl.gz fixed.png \
  --batches full-exb2-batches.jsonl.gz --table fixed-values.json
python3 analysis/medium/plot_exec_scale.py scale-batches.jsonl.gz scale.png \
  --table scale-values.json
python3 analysis/medium/standalone_sample_statistics.py xpost-full \
  standalone-xpost-full-keys.jsonl.gz standalone-xpost-full-batches.jsonl.gz > standalone-xpost-full-values.json
```

Repeat the standalone command with the matching data for `medium` and `hal-full`.
Use the standalone readback with the original plan UUID for `xpost-full`.
For a resumed plan, also supply its original revision and the recovery runner's `resume_revision`.

## Network

Export the selected run IDs with `network-samples.sql`.
Split large exports by suite, experiment, mode, and rate range.
Compress each shard with `gzip -n`.
List all shard names and digests in the result directory.
The row's `sends` array contains these fields in order.

| Position | Value |
| --- | --- |
| 0–2 | Sequence, host monotonic nanoseconds, and host wall-clock nanoseconds |
| 3–5 | Submitted flag, traffic class, and send error code |

The `packets` array contains these fields in order.

| Position | Value |
| --- | --- |
| 0–2 | Direction, pcap record index, and pcap file offset |
| 3–6 | Sequence, timestamp seconds, fractional ticks, and tick frequency |
| 7–9 | Captured length, original length, and same-run UUID flag |
| 10–12 | Identity check, payload check, and parse status |

The observation contains the Firewall token set and blacklist snapshots.
The DROP rates use DUT counter deltas and the DUT window.
The Just TX counts use valid replies within the host capture deadline.
The Just TX RTT uses the first valid reply and its matching send timestamp.
The RTT table reports the run median, 95th percentile, and sample count.
JSON null marks a value with no valid denominator or observation.
Capture counts include unrelated records beyond the attributed packet facts.

```sh
python3 analysis/medium/network_sample_statistics.py all full-keys.jsonl.gz network-full-*.jsonl.gz \
  --plots network-plot-input.json --table network-values.json
python3 analysis/medium/plot.py network-plot-input.json .
python3 analysis/medium/plot_network_diagnostics.py diagnostics.jsonl.gz diagnostics.png diagnostics-decoded.json \
  --samples network-diagnostic-*.jsonl.gz --pairs diagnostic-values.json
python3 analysis/medium/plot_case.py case.json . --table case-values.json
```

The diagnostic differences use treatment minus control within each matched pair.
The timing report gives counts and means for observed helper or empty-probe events.
An empty timing histogram has no mean.
Read the Case device timeline and packet window on their respective clocks.

## Retrieve original evidence

`run-evidence.sql` lists the condition, clocks, and artifact digests for each run.
Use `read-artifact.sql` to retrieve one artifact by UUID.
Use `read-exec-response.sql` to retrieve an EXB2 response by run and batch index.
Check each retrieved file against the corresponding SHA-256 in the export.

```sh
set -o pipefail
psql -XqAt -v ON_ERROR_STOP=1 -v artifact="$artifact_id" \
  -f analysis/medium/read-artifact.sql | xxd -r -p > artifact.bin
psql -XqAt -v ON_ERROR_STOP=1 -v run="$run_id" -v sample="$batch_index" \
  -f analysis/medium/read-exec-response.sql | xxd -r -p > response.bin
shasum -a 256 artifact.bin response.bin
```
