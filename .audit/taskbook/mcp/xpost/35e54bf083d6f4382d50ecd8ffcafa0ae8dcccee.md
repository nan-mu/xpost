# Full release rerun verification

The taskbook source is `mcp/xpost:pr48` at `35e54bf083d6f4382d50ecd8ffcafa0ae8dcccee`.
The intake commit is `7e9232d7cec638ba0948e93d4dcf26a506a77d8d`.
The base is `31614b24135e15b64bb9318ab63e69c58964fa67`, which contains GitHub PR #47.
[Pinned taskbook](https://gitea.nas.nan-mu.cc/mcp/xpost/src/commit/35e54bf083d6f4382d50ecd8ffcafa0ae8dcccee/taskbook.md)

## Release and build checks

GitHub Release ID `463202430` resolves to tag `v0.1.3` and producer commit `917cceb77ec0016820a0b0092916873111004022`.
The main agent downloaded 13 archives. All lengths and SHA-256 digests matched the pinned asset list.
Agent inventory checked 39 members with zero issues.
Full host preflight prepared 44 XDP bindings and checked 11 HAL Firmware ELFs.
The JIT matrix payload fits its 12,288-byte SRAM slot at 11,808 bytes.
The Case slot B alias uses `case_mark.7z` at `0x40381000`.
[Release](https://github.com/nan-mu/libbpf-mcu/releases/tag/v0.1.3)

| Check | Observed result |
| --- | --- |
| Agent host suite, Apple Silicon | 24 passed. The separate ignored release test passed against the actual downloaded archives. |
| Serial host suite, Apple Silicon, `dev,client,server` | 89 passed. The ignored doctest illustrates an ESP firmware callback and uses dependencies supplied by the carrier. The carrier builds exercised that path. |
| ELF, types, perf, macros, Apple Silicon | 42 passed across nine suites. |
| xpost-build host workspace, Apple Silicon | Three passed across six suites. |
| ESP32-C3 runtime check | RV32IMC check passed with `perf-counter,perf-trace,perf-report,interp,esp-println/auto,esp-println/log-04`. |
| Firmware profile builds | Eight HAL EXB2 profiles, two EXB2 carriers, and all 15 network build commands passed. |
| HAL EXB2 host tests | Each of the eight workload features passed its own library test invocation. |
| Linux runner suite | 50 passed on the Medium code, including three typed HTTP integration checks. The diagnostic and readback snapshot passed 51 checks before the Case capture update. |
| Agent CLI and HTTP fixture | The foreground loopback service exercised exclusive DUT locks, a mocked Board Info failure, signal drain, timeout and EXB2 uncertain outcome. The CLI fixture checked 36 typed HTTP request cases and nonzero exits. |
| Isolated PostgreSQL 18 workload upgrade | The rollback test, repeat upgrade, table OIDs, seven historical rows per XPOST mode, new matrix inserts, and unknown workload checks passed. |
| Docker dispatcher | The repository setup and resolver passed. The production runner built and ran on TR3000. |
| Apple Silicon rBPF default workspace | 177 tests passed before `jit_sizing` executed x86-64 code and returned SIGBUS. This test needs an x86-64 execution target. |

## Physical qualification

The Agent Board Info check identified the ESP32-C3 on the bench.
The `dev` HAL smoke ran at 100 packets per second for two seconds per workload.
It completed all three tests. Just TX reported 199 valid replies and a counter delta of 199.
The firewall smoke matched 32 of 32 legal replies and counted 30 hits for the blocked fixture address.
The smoke uses no experiment database connection.

The first mixed matrix pilot stored two qualified HAL runs.
The Agent blocked the AOT install before writing, because rebuilding the carrier produced a different Firmware ELF digest.
Both XPOST carriers were rebuilt before a new pilot sweep.
The eight subsequent pilot runs use source `3113068c64c8f2dfa0ee4782584a4e0e007c3b7c` and runner binary SHA-256 `c1e084f76f91804795f9be5baaf8aa541a45469b47dcafbf900ac75f21be497f`.

Readback selected the eight exact run IDs with a read-only PostgreSQL transaction on TR3000.
Each run stores one qualified batch with three completed rounds.
Each response has 8,258 bytes and the full golden SHA-256 `d120e10dd238fb672275debbc681d5fa145d2d188411ca1b219af2b19c002e60`.
The scratch words are 19, 22, 43, and 50 in row order.
The readback retains each boot ID and the begin and end ticks.
[Pilot readback](35e54bf083d6f4382d50ecd8ffcafa0ae8dcccee-pilot-readback.json)

## Formal setup

Bare `./xpost-test` on TR3000 passed `db-preflight` against `experiments.release`.
The `all-plan` preview returned 322 first-phase and 323 second-phase keys.
The `all-preflight` selection passed without device writes.
The Medium preflight passed on `56757711d43f0fa4d1361d01d943b3616725cdac`.

## Medium campaign

The two stages use campaign `ff28f885-7771-4d18-939f-c6945d63e4f5` on the actual TR3000 and ESP32-C3.
The first stage exited 0. Its database readback independently found 76 qualified keys and zero duplicate, extra, incompatible, or missing keys.
The first stage ran for 1,229.63 seconds after preflight. It confirmed 18 firmware flashes and 14 cold installs.
The independent read query was `psql -qAtX -v ON_ERROR_STOP=1 -v volume=medium -v campaign=ff28f885-7771-4d18-939f-c6945d63e4f5 -f analysis/medium/full-keys.sql`.
[First-stage accepted runs and runner digests](35e54bf083d6f4382d50ecd8ffcafa0ae8dcccee-medium-hal-aot.json)

The same campaign manifest passed the second-stage preflight on `56757711d43f0fa4d1361d01d943b3616725cdac`.
The compiled stage-two profile SHA-256 is `694ec6a765f6ff78ee6d172b88fa790ffce9c9b614fcaeac498028dca636ba58`.
The stage-two executable SHA-256 is `a483e118a6092e8b6c12c43869f634444732f0e979a714970de4179378fde2f5`.
The second stage exited 0 after 1,923.18 seconds of collection. It confirmed 14 firmware flashes and 28 cold installs.
The post-run SQL reconciled 152 planned and 152 eligible keys, with zero duplicate, extra, incompatible, or missing keys.
The JIT and rBPF Firewall hit and miss Trace runs each record one paired helper ID 1 call.
The hit probes each incremented the target key once. The miss probes each delivered one legal token.
[Second-stage accepted runs and runner digests](35e54bf083d6f4382d50ecd8ffcafa0ae8dcccee-medium-jit-rbpf.json)

Historical runs from GitHub PRs #23 and #47 informed diagnosis.
Their measurements do not count toward any new campaign.

## First Full attempt and serial clock recovery

The initial Full campaign was `8863905b-d61c-4103-a1ee-8eb16f643fa1` at source `a45bb371ad37e768a7cbb419a4d41e353cb2f17c`.
The runner stored 26 complete attempts, one failed attempt, and one interrupted attempt still marked running.
TR3000 had no runner process after interruption. The database still retains all 28 original rows.
Use later Full campaign results for formal acceptance.

HAL `fletcher32` repeat 3, run `f0bc658b-1da3-4e24-840d-0d74015e778d`, stored seven batches before an upload timeout at offset 256.
The transcript appended these lines in order. The write payload is omitted.

~~~text
2026-11-30T14:02:03.151Z [cmd] → exec batch write 256
2026-11-30T14:02:03.121Z [uart] OK exec batch write
2026-11-30T14:02:08.305Z FLASH begin fw
~~~

The wall timestamp regressed 30 ms across the observed command and reply lines.
The old reply search skipped newly appended lines whose wall timestamp predated the command.
The deterministic test also showed that an older transcript line can match after the clock rewinds.
With the fix, the search starts at the transcript position taken immediately before the terminating newline.
The flash boot wait uses a transcript position when it has an explicit flash mark.
The UART receipt still retains its wall timestamp for audit and external reports.

The injected clock-rewind test failed on the old matcher and passed after the change.
The Apple Silicon serial suite passed 90 checks. Its one ignored doctest uses firmware-only dependencies.
[Original attempts and failed-run readback](35e54bf083d6f4382d50ecd8ffcafa0ae8dcccee-wall-clock-attempts.json)

## Independent code review follow-up

Codex Magpie Qwen4-Max reviewed the Case and network diagnostics prepared for `7d51370`.
The review verified the raw Case pcap offsets and traced the TX copy and zero-copy ownership paths.
The stronger campaign SQL stayed in the implementation tree.
The follow-up checks both hardware clock sample intervals and reports the raw and rounded ticks.
It batches Case send inserts and reports probe spacing alongside the observed reply gap.
The 52 host runner checks and the isolated Case write test passed with these changes.
[Review Case capture and paired network diagnostics](t3-thread://v2/2477af41-ee90-48dd-9feb-6be0eaeab3bb/thread:delegated-task:command%3Amcp%3Adb3bfa58-a123-4f7e-8097-26535eb3f8ac%3Adelegate-task%3A96d6a045-c23a-4fe8-a779-138ef12e4cf3)

The x86-64 Docker rBPF suite passed 563 checks with 10 ignored after the MCU example repair.
The repaired MCU example also passed when selected under `--no-default-features --features mcu`.
All 22 scale requests matched all 8,258 response bytes from the pinned archive C entry points in a host test.
The timing and input-size results require separate board runs.

## Host and firmware validation

| Entry or package | Target and features | Observed result |
| --- | --- | --- |
| `cargo test --manifest-path xpost-agent/Cargo.toml --target aarch64-apple-darwin` | Apple Silicon, default Agent features | 24 passed. The default run ignored the archive test. An explicit ignored invocation passed with the pinned release archives. |
| `cargo test --manifest-path xpost-serial/Cargo.toml --target aarch64-apple-darwin --features dev,client,server` | Apple Silicon, serial host and server fixtures | 90 passed after the reply-cursor fix. One firmware callback doctest requires its ESP32-C3 carrier. Firmware builds exercise that callback. |
| `cargo test -p xpost-elf -p xpost-type -p xpost-perf -p xpost-macros --target aarch64-apple-darwin` | Apple Silicon, default host features | 42 passed across nine suites. |
| `cargo test --manifest-path xpost-build/Cargo.toml --target aarch64-apple-darwin` | Apple Silicon, build helpers and fixture integration | Three passed across six suites. |
| rBPF host workspace tests | Default host features on an Apple Silicon target and on Linux x86-64 | macOS hit SIGBUS in its legacy x86-64 JIT sizing case. The pinned x86-64 Rust Docker toolchain passed 563 checks. The harness ignored ten README doctest examples. The targeted MCU doctest also passed with `--no-default-features --features mcu`. |
| Runtime check | `riscv32imc-unknown-none-elf`, `perf-counter,perf-trace,perf-report,interp,esp-println/auto,esp-println/log-04` | Passed. |
| `cargo build-hal-all` in `examples/exec_bench_hal` | `riscv32imc-unknown-none-elf`, one workload feature per build | Eight native EXB2 Firmware ELFs built. Each workload's separate Apple Silicon library test also passed. |
| Current Firmware ELF build recipes in `profiles.toml` | `riscv32imc-unknown-none-elf`, recorded profile features | All 17 other distinct profile recipes passed. |
| `bash xpost-test/.cargo/docker-toolchain/install.sh` and `bash xpost-test/docker-toolchain-resolve.sh` | Existing docker toolchain | Dispatcher installation and resolution passed. The production runner builds `test_bpf` and `xpost-test` through the documented path. |
| `cargo test --locked -p common --tests` in `xpost-test` | Linux aarch64 musl through the dispatcher | 52 passed, nine database-backed cases ignored by default. |
| `cargo test --locked -p xpost-manifest` in `xpost-test` | Linux aarch64 musl through the dispatcher | Eight passed across two suites. |
| Agent loopback HTTP and CLI fixtures | Apple Silicon | The saved fixture exercised exclusive DUT locks, Board Info failure, signal drain, EXB2 timeout and uncertain reply. The separate CLI fixture checked 36 typed HTTP cases and expected failure exits. |

### Database-backed tests

The runner tests use the repository's disposable PostgreSQL fixture setting.
They ran on PostgreSQL 18 outside the formal database.
The explicit selections covered the four EXB2 schemas, latest analysis selection, standalone retry, and Case storage.
They also tested empty-schema bootstrap, constraints, write triggers, and the three historical workload CHECK upgrades.
The upgrade retained the table OIDs and old workload rows. It accepted `matmul`, rejected an unknown workload, and rolled back an injected failure.
The legacy general-reconciliation test and its separate interrupted-network-write test can trigger `DROP TABLE`. The operator skipped them under the repository limit on table deletion.
The executed production preflight and campaign paths used scoped data-preserving preparation.

Run the archive check by selecting `inventory_checks_all_released_deployment_members -- --ignored --exact` with its module-qualified name.
Set `XPOST_TEST_RELEASE_ARCHIVES` to the verified extraction directory.
The explicit isolated PostgreSQL invocation used the relevant `XPOST_CASE_TEST_DB_FILE` fixture setting with `cargo test --locked -p common --bin xpost-test <filter> -- --ignored`.

| PostgreSQL test filter | Observed result |
| --- | --- |
| `exb2_attempt_roundtrips_in_all_four_protocol_schemas` | Passed. |
| `upgrades_the_three_seven_workload_checks_without_losing_history` | Passed. |
| `full_collection_creates_empty_schema_and_preserves_incompatible_tables` | Passed. |
| `explicit_analysis_replacements_control_campaign_qualification` | Passed. |
| `full_readback_retries_each_mode_and_ignores_existing_cohorts` | Passed. |
| `stores_a_case_switch_and_both_raw_artifacts_under_its_run_id` | Passed. |
| `checks_required_constraints_and_write_triggers_before_collection` | Passed. |
| `reconciles_tables_and_protects_active_collection` | Skipped. The general reconciliation fixture can drop and rebuild a table. |
| `recovers_an_interrupted_network_write_and_keeps_its_artifacts` | Skipped. Its setup can invoke the same general reconciliation path. |

## Formal Full settlement

The replacement campaign is `c93b8bc1-4068-4f08-acb9-ca8d19fb0e11`.
Both stages used xpost `d46c8b6e0a4c0d7d76242736d04ccd06289fabe9` and the same v0.1.3 manifest.
The Agent served the ESP32-C3 from the Apple Silicon host. TR3000 ran the uploaded binary with bare `./xpost-test`.
The order was `db-preflight`, `all-plan`, `all-preflight`, and `all` for HAL/AOT.
Phase two used the original campaign ID, `medium_stage = "jit-rbpf"`, `all-preflight`, and `all`.
The operator ran `./xpost-test/scripts/xpost-test.fish` after each compiled-profile change.
The operator published the stage-one accepted key map before stage two began. [PR #48 discussion](https://github.com/nan-mu/xpost/pull/48)

| Observation | HAL/AOT | JIT/rBPF and AOT Case |
| --- | ---: | ---: |
| Runner exit code | 0 | 0 |
| Independently qualified keys | 322 | 323 |
| Network Metrics keys | 234 | 234 |
| Network Trace keys | 8 | 8 |
| Fixed-input EXB2 keys | 80 | 80 |
| AOT Case keys | 0 | 1 |
| Qualified EXB2 batches | 8,000 | 8,000 |
| Completed EXB2 rounds | 24,000 | 24,000 |
| Measured collection time in seconds | 22,746.060 | 23,157.349 |
| Firmware flashes | 18 | 15 |
| Cold XDP installations | 14 | 30 |
| SRAM preloads | 0 | 2 |
| Preparation publishes | 0 | 2 |
| Measured publishes | 0 | 1 |

Phase-one compiled profile SHA-256 is `4377350299986d323eb7f46370042d3fbcbcb98738c924f62fd75d18dbde2cef`.
Phase-one executable SHA-256 is `d04a8233f95dc9fbfff1f9e1cf5736a4554928bb69f16b2ec912dee3f167215a`.
Phase-two compiled profile SHA-256 is `987dad1915292ac6808951b3d06fb25346ae6b9fd20f4811b76f95dc0d9b1f28`.
Phase-two executable SHA-256 is `c0dea427d41029164d5e6a4658bbc4ba5843c9660513e06b74d1b0ca18005549`.

The independent SQL recovered exactly **645 qualified keys** and **16,000 batches with 48,000 completed rounds**.
There were zero missing, duplicate, unexpected, or incompatible keys in the replacement and no retained rejected attempts in this cohort.
The accepted stage-one mapping after stage two matched the published map byte for byte.
Thirteen pinned archives, 39 image and layout pairs, and 44 reconstructed container and payload digests matched the persisted campaign plan.
Four cached historical deployment preflights also passed. The linked v0.1.1 checks covered Just TX and Case slot B. The v0.1.2 checks covered map-free JIT copy and rBPF Fletcher32.
Historical plan `e8cc9c17-ce89-4f99-99c1-20471a5d958e` remains readable with 21 v0.1.2 image bindings and 107 linked attempts. A v1 retry uses its pinned runner version.

The operator independently decoded one original 4,000-PPS Just TX capture for each mode. The decoded packets reproduced the returned counts and same-clock RTT quantiles.
All four network Trace paths retained attribution to the single submitted probe.
JIT and rBPF Firewall hit and miss each produced one helper ID 1 pair. The JIT durations were 126 and 103 µs. The rBPF durations were 153 and 133 µs.
The native HAL Trace accounts for application-layer DROP. The XPOST Trace includes the policy return and normal driver DROP event.

### AOT Case

AOT Case run `dc7c356b-5fce-46dc-8374-3c0f959a59fc` attested both installed images.
Boot `1128295988` stayed constant in epoch 1.
The persisted intent, publish reply, board state and eight DUT Trace events agree on source generation 1 and target generation 2.
The publish segment lasted 16 µs. The entire DUT control call lasted 382 µs.
The pcap clock measured a 3.017 ms gap from A reply 191 to B reply 192.
The sender targeted 2 ms intervals. The largest observed sender interval was 2.799761 ms. The reply gap includes this spacing and network delay.
All 265 captured emissions received one unique valid response. The capture recorded zero duplicates, reordering, or A replies after the first B reply.
The first 29 application-submitted probes preceded any wire observation. The outcome of those probes is unknown.
The pcap SHA-256 is `93c50f3d53c789f6acc6a54f71ab0c52a38a1a849856d32a29e260dba2ee02bb`.
The raw DUT Trace SHA-256 is `875f9b22cd01da6eb0b9e08559f04ebc895045e6d1e74a0c8b4256cc8cf9f9ab`.

### Fixed-input EXB2 timing

All 160 fixed-input runs passed the per-batch full buffer and invocation count checks.
The 2,000 matrix batches matched all 8,258 bytes of the producer golden. Every successful run preserves the first batch.
The first batch was the unique maximum in 36 of 40 HAL runs and all 40 rBPF runs. In AOT and JIT it was the unique maximum in eight of 40 runs per mode.
On rBPF its difference from the later median ranged from 195 to 378 µs per batch. The median difference was 285 µs.
The later rBPF even-minus-odd batch medians stayed positive across all five repeats on the same boot. They ranged from 34 to 39 µs for matrix and 35 to 40 µs for strcmp.
The HAL parity shifted across repeats on the same boot. The AOT and JIT median parity differences were zero for both workloads.
The 1 µs export quantum is smaller than the measured rBPF parity difference.
The rBPF strcmp run with the opposite host-request parity still had positive DUT parity. The measured timing difference persists under the available serial request cadence.
The fixed-input run does not isolate instruction-cache effects, interrupts, or the scheduling origin of this difference.

The recovered serial reply path completed all 16,000 formal requests with a qualified DUT result.
The original cohort retains the upload timeout and incomplete attempt separately.
Every original accepted Medium EXB2 row was also checked against its own raw DUT Metrics UUID, boot, epoch and invocation window.
Each Medium run had exactly one completed invocation and one successful result. This checks its result attribution across the host reply-matcher change.

### Read-only counterexamples

A projected collection had 645 terminal and apparently qualified rows.
Only three were compatible real AOT matrix rows. The other 642 carried historical xpost or release identities.
The independent acceptance rejected every projected historical row.
The same real run qualified with 100 batches. The projection that omitted batch 100 failed.
The wrong release, changed bound container, and incomplete matrix scratch projections each failed qualification.
An observed complete Just TX capture qualified while its JTX1 payload matched the submitted UUID. Replacing the raw captured UUID in the read-only projection rejected it.
The actual Case qualified with both pcap and DUT Trace. Projections retaining the successful command reply and hiding either required artifact rejected the key.
The queries made no changes to the original rows or artifacts.

### Re-examination of the timing reports

The readback matched all 16,000 invocations to their boot and Metrics epoch.
All invocations fell within their own DUT arm and freeze ticks.
The 160 runs yielded 128 consecutive same-boot comparisons for the same workload.
The rBPF freeze-to-next-arm gaps ranged from 393 to 473 ms.
The first batch started 956 to 966 ms after arming.
The shorter and longer idle halves each contain 16 rBPF runs.
Their median first-batch excesses over the later median were 280.5 and 284.5 µs.
The excess persists across these observed gaps. The formal runner did not vary idle duration randomly.
The rBPF parity differences persisted across same-boot epochs. A host cadence reversal also preserved the DUT parity direction.
The fixed-input evidence leaves cache, interrupt and scheduling contributions unresolved.

### Independent review of the formal campaign

The Qwen4 Max high-effort Reviewer compared `31614b2` to collection commit `d46c8b6`.
The Reviewer used read-only PostgreSQL queries through Magpie dbhub.
The manual diff used `git --no-optional-locks diff --no-ext-diff --no-textconv 31614b24135e15b64bb9318ab63e69c58964fa67 d46c8b6e0a4c0d7d76242736d04ccd06289fabe9 --`.
The live checks recovered 645 distinct qualified keys and all 16,000 EXB2 batches.
The Reviewer reproduced the historical-row and corner-only matrix rejections on live rows.
Independent decoders reproduced the Case stream and four 4,000-PPS Just TX samples.
The Reviewer also checked 19 representative Firewall and DROP exports and 24 live Just TX capture attributions.
The review used targeted queries under the MCP statement limit. The operator's read-only query checked the full key set.
The review identified a runner acceptance gap for incompatible attempts and incomplete Just TX attribution.
It also identified the committed Case loss denominator and the missing final evidence in the then-current tree.
[Independent formal review](t3-thread://v2/2477af41-ee90-48dd-9feb-6be0eaeab3bb/thread:delegated-task:command%3Amcp%3Adb3bfa58-a123-4f7e-8097-26535eb3f8ac%3Adelegate-task%3Afe10f9b8-5e97-4254-b79b-96532f841bdd)

The earlier DeepSeek Flash high-effort Reviewer independently traced Full EXB2 and network acceptance.
Its phase-one tally covers 80 EXB2 runs across eight workloads. The matrix subset is ten runs and 1,000 batches.
[Intermediate EXB2 and network review](t3-thread://v2/2477af41-ee90-48dd-9feb-6be0eaeab3bb/thread:delegated-task:command%3Amcp%3Adb3bfa58-a123-4f7e-8097-26535eb3f8ac%3Adelegate-task%3Acc0dbda0-dcb3-4054-97ab-f425f5e79f7d)

## Standalone EXB2 settlement

The operator selected `run = ["exec_bench"]` at collection commit `d46c8b6`.
Each build used `./xpost-test/scripts/xpost-test.fish` from the repository root.
The standalone entries used an empty workload list.
Medium used all four modes and `sampling = "medium"`.
HAL Full selected only HAL. XPOST Full selected AOT, JIT and rBPF. Both used `sampling = "full"`.

| Sweep | Exit | Qualified keys | Batches | Rounds |
| --- | ---: | ---: | ---: | ---: |
| Standalone Medium | 0 | 64/64 | 64 | 192 |
| Standalone HAL Full | 0 | 40/40 | 4,000 | 12,000 |
| Original XPOST Full | 1 | 119/120 | 11,900 | 35,700 |
| XPOST Full after targeted retry | 0 | 120/120 | 12,000 | 36,000 |

The standalone Medium sweep had 16 qualified keys per mode. All 64 batch windows matched the observed boot and stored epoch.
The independent HAL Full run covered 40 runs and 4,000 requests with no transport failure.
Batch zero was the unique maximum in 36 runs, including all non-noop runs.
Its median difference from later batches was 31.5 µs.
On one HAL matmul boot, the even-minus-odd median was 8 µs in epoch 1 and zero in epochs 2–5.
On the HAL strcmp boot, the differences were 7, 2, −0.5, 2, and 1 µs across its five epochs.

The XPOST Full plan `cee92fb7-b8be-4bc0-a613-5b99a1aa79e7` lists 24 released bindings.
The operator checked every plan record against the independently rebuilt archive member and Firmware ELF binding.
The plan uses version 2 and pins the revision, three rounds, 100 batches, seed 1, and five repeats.

JIT bsort repeat 4 originally ended with `ERR unknown` during batch index 36.
Its run ID is `6e045913-44ae-4eb8-9a70-ae4f115078f2` and its boot is `2705185512`.
The UART log contains the final upload reply at 07:07:41.787Z on 1 December 2026.
The host wrote the invoke at 07:07:41.791Z. The UART reader recorded the error at 07:07:41.797Z.
The failure was a prompt command error. The UART transcript records the host write and device reply. The bytes read by firmware and the invocation outcome remain unknown.
This run has 37 host requests and 36 byte-exact returned buffers. The Metrics window never froze, so it qualified zero batches.
The original sweep continued on an attested boot and exited 1 with only this key missing.

The operator selected the original run in `retry_run_ids` and ran the same official entry again.
The retry was `043e55d2-2d45-4b2f-9337-692cb52b9210` on boot `4232109109`.
It completed all 100 batches and qualified the original logical key.
Read-only verification covered all 121 attempts, including the failed row and explicit `retry_of` lineage.
The other 119 accepted IDs match the original sweep.
[Standalone identities, binary digests, and accepted IDs](35e54bf083d6f4382d50ecd8ffcafa0ae8dcccee-standalone-results.json)

The serial transcript identifies two separate observations in this round.
The first Full attempt exposed an acknowledgement filtered out after a clock step.
The standalone JIT attempt returned an immediate parser error. Its byte-level cause remains unresolved.
The runner restored a fresh boot before opening the next acquisition epoch.

The replacement formal campaign and the two standalone Full paths attempted 32,037 EXB2 batch requests.
One invoke returned the recorded parser error. The 36 earlier buffers in its failed run lack a final Metrics window.
The three Full settlements cover 32,000 qualified batches.
The retained first-campaign upload timeout precedes this cohort.

## Paired AOT network diagnostics

Select `run = ["network-diagnostics"]` and run the official fish entry from the repository root.
Diagnostic `6b1fea51-1bfd-4e3a-845b-2be542b1777b` exited 0 on collection source `d46c8b6`.
It produced 48 qualified arms and 24 pairs, with three pairs per condition.
Each arm sent for five seconds and drained for 250 ms.
The readback checked matching pair conditions and boot IDs, 48 original report digests, and 30 complete same-clock Just TX captures.

The lookup timing comparison covered Firewall at 400, 1,400, and 4,000 PPS and Just TX at 1,400 PPS.
Each enabled Firewall run recorded both hit and miss timings.
The paired empty-timer sample count equals the lookup sample count. Timing-off runs contained zero lookup timer samples.
The three enabled Firewall runs at 400 PPS recorded mean hit times of 20.97–21.35 µs and miss times of 9.51–10.53 µs.
Their empty-timer means were 0.51 µs.
At 4,000 PPS, enabling timing changed legal delivery by −5.47 ± 0.94 percentage points across the three pairs.
Target-key hit fractions stayed at 1.0. Legal delivery stayed unchanged at the lower rates.
At 1,400 PPS, Just TX timing-on added 11.41 ± 0.72 percentage points of loss and 8.00 ± 0.16 ms to median RTT.
These deltas include instrumenting the diagnostic path and the variation across these windows.

| Target PPS | Copy minus zero-copy loss (percentage points) | Unique reply rate change (packets/s) | Median RTT change (ms) |
| ---: | ---: | ---: | ---: |
| 1,400 | +1.46 ± 0.45 | −18.53 ± 8.54 | +2.69 ± 0.53 |
| 1,600 | +3.02 ± 1.20 | −47.60 ± 18.40 | +1.60 ± 0.34 |
| 2,000 | +2.12 ± 0.74 | −48.73 ± 8.40 | −0.48 ± 2.20 |
| 2,400 | +1.61 ± 0.28 | −38.07 ± 5.69 | +0.55 ± 0.51 |

Each value is the mean and sample SD across three paired differences.
Every copy arm returned each successfully queued RX buffer early. Each zero-copy arm returned its corresponding RX buffers at retirement.
Every copy arm had more TX claim failures than its paired control. The pending queue reached 32 in all these arms.
The driver NO_MEM and copy allocation failure counters stayed at zero.
Median RTT moved in both directions across the three pairs at 2,000 PPS.
Early RX buffer return alone was insufficient to improve loss or throughput in these AOT diagnostic windows.
The copy path also adds allocation and copying work. The measurements leave the contribution of RX retention to the formal 30-second workload unresolved.
[Paired figure and source data](../../../../analysis/medium/c93b8bc1-4068-4f08-acb9-ca8d19fb0e11/README.md)

### DUT clock probe

The diagnostic parsed both completed Timer Group checks.
The reported SYSTIMER frequency was 16 MHz, with nominal 62.5 ns raw ticks.
The EXB2 export uses integer microseconds.
Across 32 read brackets the raw span ranged from 24 to 602 ticks, or 1.50 to 37.625 µs.
The largest interval between the two adjacent exported reads was 20 µs.
The nominal 100 µs Timer Group interval yielded 2,323 raw ticks and 122 exported µs.
The nominal 2,000 µs interval yielded 32,072 raw ticks and 2,004 exported µs.
The raw bracket spans extra timer reads and the polling interval. The short interval shows their cost and scheduling variation.
The new probe supports the resolution analysis for the 1 µs EXB2 clock. The recorded EXB2 batches retain integer-microsecond precision.

## Four-mode scale settlement

Select `run = ["exec_bench"]`, all four modes, and `sampling = "scale"`.
Leave `workloads` and `retry_run_ids` empty.
The official runner on TR3000 exited 0 at `d46c8b6`.
The independent readback qualified 264 of 264 keys, 1,320 complete batches, and 3,960 rounds.
All 66 run IDs per mode match the terminal results. The readback found zero missing, duplicate, unexpected, or failed attempts.

| Workload | Scanned input sizes |
| --- | --- |
| Noop | 0 |
| Prime | 19, 64, 127 |
| Log2 | 4, 16, 64 |
| Copy | 4, 64, 256 bytes |
| Fletcher32 | 3, 31, 127 bytes |
| Bsort | 4, 12, 24 words |
| Strcmp | 4, 32, 128 compared bytes |
| Matmul | matrix orders 2, 4, 8 |

Each point uses three runs of five complete batches. Each batch completed three internal rounds.
All inputs use seed 1 and EXB2 variant 0. Matrices use the two deterministic modular word sequences in `scale_request`.
The readback checked matched release bindings, Firmware ELFs, boot and epoch windows, and complete 8,258-byte output digests.
It compared all batches against the independent producer C output for their input.
The 8-order rBPF case completed all 45 rounds across its three runs without budget exhaustion.
The host check counted 77,272 interpreted steps for the three internal rounds at that size under a 200,000-step budget.
[Scale measurements and reproduction](../../../../analysis/medium/c93b8bc1-4068-4f08-acb9-ca8d19fb0e11/README.md)

## Post-Full bench operations

The timed rows below use operator-clock config boundaries. They include the runner build, upload and local operator gaps.
The action log counts successful Firmware ELF writes and XDP cold writes.
The standalone Medium interval runs from the first deployment action to the next config change.

| Sweep | Operator interval (s) | Firmware writes | XDP cold writes |
| --- | ---: | ---: | ---: |
| Standalone Medium | 838.664 | 11 | 24 |
| Standalone HAL Full | 4,600.312 | 8 | 0 |
| Original standalone XPOST Full | 14,418.123 | 2 | 24 |
| Standalone XPOST retry | 221.408 | 1 | 1 |
| Paired AOT diagnostics | 757.930 | 2 | 2 |
| Scale | 2,323.958 | 10 | 24 |

The operator restored the baseline config and stopped the foreground Agent after the final scale result.
The runner and Agent sessions exited 0.

[Full accepted-key map](35e54bf083d6f4382d50ecd8ffcafa0ae8dcccee-full-accepted.json)
[Read-only negative projections](35e54bf083d6f4382d50ecd8ffcafa0ae8dcccee-negative-readback.json)
[Figures and source data](../../../../analysis/medium/c93b8bc1-4068-4f08-acb9-ca8d19fb0e11/README.md)

## Post-collection qualification review changes

The final acceptance change rejects an incompatible attempt even when another attempt qualifies its logical slot.
The runner checks both Just TX capture directions, their shared clock, and an original submitted payload in the stored pcap.
The original collection commit supplies the workload, firmware, clock, transport and sampling code.
The new gate applies during reconciliation and resume readback.

The operator ran the introduced regression against the old gate first.
`cargo test --locked -p common --bin xpost-test incompatible_attempt_blocks_stage_even_with_a_qualified_replacement` exited 101 as expected.
The old gate returned success despite the extra incompatible attempt.
After the fix `cargo test --locked -p common --tests` passed 53 tests with nine database-backed cases ignored by default.
The affected `explicit_analysis_replacements_control_campaign_qualification` case passed separately against disposable PostgreSQL 18.
The Linux eBPF sub-build reported an LLVM shared-library load warning and exited 0.

The strengthened runner query recovered the exact original accepted run map for both campaigns.
Full returned 322 and 323 accepted keys. Medium returned 76 in each stage.
All 188 campaign Just TX and 30 diagnostic Just TX rows passed the original-byte attribution check.
The intact capture passed the negative test's control. A projected foreign captured UUID and a missing receive direction both failed.
The recheck used read-only SQL on the original records.
Rustfmt and the whitespace diff check passed.
The operator regenerated all eight figures byte for byte from the recorded inputs.

## Final independent Astra review

The Spec and Standards reviewers ran independently on GPT-6.2 Astra.
They reviewed delivery commit `11f992331d6aa319f036578ebbae4f30a9b70afd` against base `31614b24135e15b64bb9318ab63e69c58964fa67`.
They used the pinned taskbook and the committed diff.

The Spec reviewer independently enumerated the Full and Medium grids.
Both grids matched the checked-in SQL readback and the final runner projection.
The reviewer checked the producer and collector revisions on the selected formal rows.
Standalone readbacks qualified 64 Medium keys, 40 HAL Full keys and 120 XPOST Full keys.
The reviewer traced the JIT bsort retry to its original failure at batch index 36.
The paired export contained 24 comparisons. The scale export contained 264 runs and 1,320 batches.

The reviewer counted 531 tagged Case records and 266 distinct reply sequences.
There were 265 captured emissions. The first 29 submissions had unknown outcomes.
The reviewer also compared 60 retained raw matrix responses against the producer oracle byte for byte.
Those samples covered all four modes and all three matrix orders.
The reviewer inspected the recorded negative projections, including the historical-plus-three fixture.
The fixture accepted three of 645 apparent successes.
This review used saved database exports. The operator executed the delivery SQL queries against the database.

The Standards reviewer checked the exact six-file intake and cleanup.
The reviewer verified that the final tree contains no imported blob or per-member release override.
They inspected test outcomes and found only text evidence in the audit.
They reported one instruction that combined two actions. The procedure now gives each action its own line.
The edited procedure passed the English lint check.

### Delivery readback

On delivery commit `11f992331d6aa319f036578ebbae4f30a9b70afd`, the checked-in `full-keys.sql` reproduced the exact original campaign mappings.
Full qualified 645 keys, 16,000 batches and 48,000 rounds.
Medium qualified 152 keys, 64 batches and 192 rounds.
Both maps had zero missing, duplicate, unexpected or incompatible keys.

The operator also read all five matrix batches from the first scale repeat for each mode and order.
All 60 full input and response buffers matched the producer vectors byte for byte.
The selection covers orders 2, 4 and 8 in HAL, AOT, JIT and rBPF.
The earlier digest and epoch readback covers all 1,320 scale batches.
