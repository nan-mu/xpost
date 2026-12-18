# EXB2 map reads and overwrites on ESP32-C3

On 2026-12-19, one TR3000 sent EXB2 requests to one ESP32-C3 through the Agent.
The [procedure](../../../xpost-test/procedures/medium.md#standalone-exb2-map-workloads) specifies the two variants and the final checks.
Each round initializes eight keys. It runs either reads or overwrites, then checks the weighted sum of all eight values.
Reads include the lookup and value load. Writes use the update helper on existing keys.
Both loops include index generation and accumulation. HAL uses a native array or fixed-capacity hash table.

The runner used 8, 32 and 128 operations per round.
Each size had three runs of five batches, with three rounds per batch.
All 144 runs completed. All 720 batches passed the full response check.
The database readback preserved every run ID and batch, including first batches.

## Time per additional operation

HAL measures native entry through response publication. XPOST measures engine invocation through return.
Both exclude serial transfer. These different boundaries preclude a direct HAL speedup calculation.
Each estimate divides the difference in mean round time between 128 and 8 operations by 120.
The result includes loop overhead. It estimates marginal cost on this board with this key sequence.

| Mode | Array read (µs) | Array overwrite (µs) | Hash read (µs) | Hash overwrite (µs) |
| --- | ---: | ---: | ---: | ---: |
| HAL | 0.072 | 0.081 | 0.759 | 0.761 |
| AOT | 0.930 | 1.906 | 4.048 | 7.845 |
| JIT | 1.521 | 2.656 | 4.633 | 8.594 |
| rBPF | 16.411 | 22.281 | 19.543 | 28.364 |

The [summary](summary.csv) gives means, sample standard deviations across runs and both adjacent intervals.
The clock reports whole microseconds per batch. Fractional estimates come from differences and averages.
The HAL Array read estimate changes from 0.031 µs over 8–32 operations to 0.082 µs over 32–128 operations.
The first short run includes startup variation. Small HAL read and write differences are inconclusive.

## Collection and replay

- HAL used runner [65ff5bf](https://github.com/nan-mu/xpost/commit/65ff5bf73dbc205ebe2b110613dcb9010e2ce5f9).
- The first AOT installation reported `MapsRequired` before any XPOST sample. The normal firmware omitted the map bindings during cold selection.
- Runner [a1b2a9e](https://github.com/nan-mu/xpost/commit/a1b2a9e41cb6b42f3dba5ec4f5061c31e43db0ec) used firmware with map bindings for AOT, JIT and rBPF.
- The producer was [libbpf-mcu v0.1.4](https://github.com/nan-mu/libbpf-mcu/releases/tag/v0.1.4) at `eb443f310c5dfe058c13d35833d39af2633e7a7b`.

The Agent session lasted about 20 minutes, including the initial installation failure and recovery.
The session recorded 28 download entries, 18 application resets, five firmware writes and seven cold XDP writes.
The [database export](batches.jsonl.gz) contains clock boundaries, artifact digests, build identities and batch outcomes.
Run these commands in this directory. The script reconstructs each request and expected response independently.

```sh
shasum -a 256 -c SHA256SUMS
python3 -B ../map_scale.py batches.jsonl.gz
```
