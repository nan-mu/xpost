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
