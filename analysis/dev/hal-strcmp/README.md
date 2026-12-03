# HAL strcmp timing and experiment reliability

## DEV measurement

EXB2 invokes one workload with an 8,258-byte request and returns the complete modified buffer.
The HAL mode runs native Rust on the ESP32-C3.
The AOT mode runs a published RV32 machine-code image through XPOST.
The TR3000 runner sends each request through the Agent's USB serial connection.

The DEV profile selects HAL `strcmp` only.
It checks the Firmware ELF digest before and after flash.
It checks the boot, epoch, clock, invocation count, and complete response.
Each batch runs three internal rounds.
The response must match all 8,258 bytes of the independent runner golden vector.
The record stores the output digest for every batch and the bytes of any mismatch.
The fixed request and response SHA-256 values are:

- Request: `4165f0d96cb46f9a2309714298eb45c2f99069cfd7f18a8ba1aff938e27e23e0`
- Golden: `efda8be4c67f195977a44fec55aadb9c78a26e70c52a12b66fc5846e2b80114a`

[Raw DEV records](runs.jsonl.gz) retain the device ticks, boot, sample index, transport times, and Metrics snapshots.
[Timing values](timing.json) identify every run and include the first batch and the maximum batch.
For each run, divide the mean batch tick difference by three.
The clock provides one tick per microsecond.
The per-round quantization step is 1/3 µs.
Calculate sample standard deviation across run means.
Divide that deviation by the mean of the run means for the coefficient of variation (CV).
Parity uses one-based batch numbers and excludes batch 1 from the odd group.
The main statistics include every batch.

Use the script from the repository root to build, upload, and run the compiler-selected profile:

```sh
./xpost-test/scripts/xpost-test.fish
```

The Agent ran in the foreground on the bench Mac.
The following commands build the HAL Firmware ELF and run the Agent:

```sh
cd examples/exec_bench_hal
cargo build-hal --locked --features strcmp --bin exec_bench_hal_strcmp --target-dir target
```

```sh
cd xpost-agent
cargo run --release --locked -- serve --bind 192.168.110.96:9240
```

The HAL build used nightly `8eb778d04094d3af4b26580cab327e0413eb1e02` and the locked dependencies.
It targets `riscv32imc-unknown-none-elf` with release `opt-level=s` and fat LTO.
The ESP32-C3 reports revision 0.4 and a 40 MHz crystal.
Firmware requests the maximum configured CPU clock.
The pilot used runner revision `6afd485188fa41a592ae81f37e9657b9bbf31d05` and binary SHA-256 `34ea3bf1deb82d00becf270e19e9cbbcc387fd90da76d62d0e1021760b67f70b`.
The matched control runs all used revision `de7b247a52300237a9446682c97f07ab08de7ac1` and binary SHA-256 `25ed734a95e2f8eaf714e309120525d47dc45df20edb7beedd59fd1e9f5127da`.
The collector re-uploaded that binary and ran bare `./xpost-test` on TR3000 for each condition.
The Agent rebuilt the requested firmware profile and checked its digest before writing.
No DEV sample used PostgreSQL.

The final pilot used runner revision `62716c57a4072986317e53bab51042d723231840`.
Its binary SHA-256 was `86b7095b2e06c6104371b665cc3091a038a4159aad1dee8fcc2292926a4ea3e4`.
The first invocation exited 1 before the Agent wrote firmware.
Preflight found the old flash-control digest `227f8d22…`, and the Agent rebuilt `33871f6f…` from the restored RAM source.
The Agent reported ``Firmware ELF for `exec-bench-hal-strcmp` changed after preflight``.
This setup attempt had zero batches and no run ID.
Rebuild the Firmware ELF before starting the runner after a firmware change.
The same runner then exited 0 with retry run `707222f8-3746-4b47-837b-d2db6b836e1e` on boot `3300837965`.
The retry used the restored RAM Firmware ELF and returned the complete golden response.

## Timing boundaries

HAL reads the SystemTimer-derived microsecond clock before and after synchronous `execute`.
The interval includes length and header checks, input validation, three rounds, digest calculation, and all response field writes.
Serial traffic, Metrics counter increments, and logging sit outside the interval.
The serial loop yields or sleeps between polls. The synchronous callback contains no await.
With maskable interrupts active, the RTOS can preempt it through hardware and software interrupts.

The historical AOT carrier reads the same type of clock before and after `invoke`.
Ingress checks the active image, claims its flight, and forms the buffer context.
It calls the native image and checks the returned window.
The AOT workload checks the header and payload, runs three rounds, and publishes the response inside that call.
The firmware acquires and releases the lease outside these clock reads.
Both report batch-level times for complete tasks, with different wrappers, code placements, and paths.
Use those intervals to describe observed ordering. A kernel-only comparison needs a common inner boundary.

The IRQ probe temporarily wrapped the original clock/execute/clock sequence in `critical_section::with`.
It saves and restores the prior interrupt state.
The device still advanced its 64-bit 1 MHz clock during the masked interval.
The first masked batch took 95 µs, compared with 92 µs on the matched baseline.
Later masked batches still alternated between slower and faster groups.
The masked run mean decreased from 4.731 to 4.056 µs per round.
The CV decreased from 15.38% to 9.03%.
The probe changed both code layout and boot. It does not isolate the cause of those two changes.
Persistence of slow startup and parity under masking rules out maskable ISR activity as their sole cause.

The change puts the normal HAL `strcmp` callback in instruction RAM.
It inlines validation and the comparison loop into that function.
It uses the original clock and leaves the measured window interruptible.
Other HAL workload profiles still compile their original path.
The [machine-code notes](machine-code.md) identify the measured instructions and the placement control.

| HAL DEV condition | Runs × batches | Mean µs/round | Sample SD µs/round | CV | First batches, µs |
| --- | ---: | ---: | ---: | ---: | --- |
| Original flash | 5 × 24 | 4.731 | 0.728 | 15.38% | 92, 26, 29, 26, 30 |
| Masked flash | 5 × 24 | 4.056 | 0.366 | 9.03% | 95, 33, 33, 33, 33 |
| Inlined flash | 5 × 24 | 2.203 | 0.176 | 7.98% | 96, 66, 70, 65, 70 |
| Inlined RAM | 5 × 24 | 1.294 | 0.018 | 1.40% | 4, 3, 4, 4, 4 |

The rebuilt final one-batch pilot also took 4 µs.
The original and final pilots use separate boots and do not enter the table.
The inlined flash control uses the same instruction sequence as the RAM build apart from address operands.
Its later odd and even means differ by 0.009 µs per batch.
The original flash means differ by 2.147 µs per batch.
The inlined flash and RAM builds both reduce that parity gap.
The RAM build reduces first-batch cost and across-run variation versus the inlined flash control.
The later batches themselves average slightly more in RAM, within one clock tick per batch.
The data support inlining and placement as two contributors.
Each matched condition uses one boot. Estimating between-boot dispersion requires repeated boots.

PR48's fixed-input AOT mean was 1.903 µs per round.
The sampled RAM HAL mean is lower than that historical AOT mean.
This observed ordering uses different wrappers and sample sizes.
A kernel speedup estimate requires matching inner boundaries.

## Why strcmp and matmul change order

The fixed `strcmp` input consists of `abcz\0` and `abdz\0`.
Each string has four content bytes and one NUL terminator.
Both implementations check the two final NUL bytes once.
Each comparison round reads three pairs, or six bytes, ending at zero-based index 2.
The result is `0xffffffff` with examined-pair count 3 and digest `0x664ce84e`.
The Rust loop checks equality and NUL after splitting and zipping the two slices.
The release AOT loop reloads the runtime size, limits each byte access, and branches on mismatch or NUL.
The old Rust firmware calls two separate flash-resident functions between clock reads.
The measured RAM build performs the same work and writes the same canonical response.

For historical scale inputs, the first differing byte is the last content byte.
The two modes therefore compare exactly `n` pairs per round at each size.
Each mode used three runs of five batches per scale point.
The fixed sample uses a different four-byte vector and five runs of 100 batches.
The two sets answer different questions about startup and comparison work.

| Workload and scale size | HAL µs/round | AOT µs/round |
| --- | ---: | ---: |
| strcmp 4 | 7.244 | 2.111 |
| strcmp 32 | 8.222 | 5.267 |
| strcmp 128 | 15.422 | 16.200 |
| matmul 2 | 11.844 | 5.000 |
| matmul 4 | 18.200 | 22.333 |
| matmul 8 | 63.489 | 148.667 |

The fixed `matmul` input uses rows `[1,2],[3,4]` and `[5,6],[7,8]`.
The complete output is `[19,22],[43,50]` in row-major little-endian u32 order.
The scale generator uses deterministic matrices and computes a separate complete golden.
The raw export matches the request and golden digests between HAL and AOT at each size.
Both check `2n²` input elements and write `n²` outputs per round.
HAL scans only the three high bytes of each verified byte-sized u32.
Rust initializes a 26-word temporary array and clears the active prefix for each row.
It loops in row, inner index, column order and reuses the selected left element.
The published AOT image checks full words and loops in row, column, inner index order.
Its inner loop computes bounds and accesses both operands bytewise.
It writes each accumulator straight to scratch and reloads the first and last outputs.
Both execute `n³` products.
These different constant and growing costs support the observed scale crossover.
The [machine-code notes](machine-code.md) identify the HAL `matmul` rebuild and both Firmware ELF digests.
A matched inner-boundary probe with the archived HAL Firmware ELF would separate its fixed cost from placement and timer costs.
This round ran only HAL `strcmp` on the board.

Historical source data used without new collection:

- [PR48 Full EXB2 batches](../../medium/6d1f8dcd-1b41-4a65-a5cf-990683f69267/full-exb2-batches.jsonl.gz)
- [PR48 scale batches](../../medium/6d1f8dcd-1b41-4a65-a5cf-990683f69267/scale/scale-batches.jsonl.gz)
- [PR48 collection index](../../medium/6d1f8dcd-1b41-4a65-a5cf-990683f69267/README.md)

## Recovery and follow-up

The seven PR48 suites contain 1,333 qualified keys across 1,335 attempts.
The [suite membership check](../../medium/6d1f8dcd-1b41-4a65-a5cf-990683f69267/suite-membership-verification.json) preserves their independent scopes.

| PR48 suite | Qualified / attempted | Coverage and limit |
| --- | ---: | --- |
| Formal Full | 645 / 646 | All 29 cells. One HAL strcmp interruption and linked retry. |
| Formal Medium | 152 / 152 | Both phases. No interrupted attempt in the accepted scope. |
| EXB2 standalone Medium | 64 / 64 | All four modes. One batch per run. |
| EXB2 standalone HAL Full | 40 / 40 | Eight workloads and 100 batches per run. |
| EXB2 standalone XPOST Full | 120 / 121 | Three modes. One JIT matmul interruption and linked retry. |
| Paired network diagnostics | 48 / 48 | Paired TX conditions. Causal RX queue retention remains open. |
| EXB2 scale | 264 / 264 | Four modes with three runs per workload-size point. |

The historical Full HAL `strcmp` attempt `f3263beb-55c9-48a7-a04c-576ac2ca20b3` has zero stored batches.
Its retry `169c5414-0e25-4c0c-bf07-7c49bb137f85` qualified with the same configured Firmware ELF.
The XPOST Full database interruption left JIT `matmul` attempt `007eec5b-b735-48f8-96e6-3e7a10e98540` with zero batches.
Retry `470ebd7a-3ea6-487f-b591-ea276386565a` belongs to the original plan.
It retained the other 77 committed keys and measured the 43 missing keys.
The HAL/AOT phase later lost the terminal receipt after the runner stored all 322 keys.
The PR48 operation record recovered that phase by readback with zero new measurements.
Keep the two interrupted attempt identities and their qualified retries distinct from this receipt-only recovery.

PR48 covers Issue #40's missing Firewall, Just DROP, Just TX, fixed-input EXB2, and Case combinations with fresh results.
It also includes the four-mode input-size sweep that Issue #40 deferred.
The Case run captured an AOT A-to-B switch and joined its trace and packet evidence by run ID.
The trace and packet clock measurements describe different intervals.
PR48 compared AOT copy and zero-copy TX at 1,400, 1,600, 2,000, and 2,400 packets/s with queue and ownership counters.
This covers the rates in Issue #40. The data do not establish RX-buffer retention as the cause of earlier changes.
A controlled queue-occupancy test at those rates could test the causal explanation.
PR48 measured Firewall lookup histograms and one tagged probe per Trace condition.
The [Trace replay](../../medium/pr50/README.md#just-drop-and-single-probe-traces) checks the helper events for those probes.
A load-wide helper distribution remains open.
Any formal collection under the new HAL strcmp timing implementation needs maintainer scheduling and fresh samples.
