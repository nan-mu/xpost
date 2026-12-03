# PR50 revision acceptance

The [next review round](ccba72ce20f4802909c00cb46e2f7ffac7e86c33.md) verifies DEV identity and additional EXB2 length constraints.

This round uses [Gitea taskbook a7ba3cc](https://gitea.nas.nan-mu.cc/mcp/xpost/src/commit/a7ba3ccfd0cebef72aac1ea76d452ab90808eb53/taskbook.md).
It restores the network and historical timing goals from [f808e3de](https://gitea.nas.nan-mu.cc/mcp/xpost/src/commit/f808e3ded0054ae59a13df2a71e8cd515dc677fc/taskbook.md).
The earlier delivery used [c1f680ac](c1f680ac2c992deef143ae6a6a3a8ab9b06fd9e3.md).
The revised intake is `a5dd1587958a73c507b8e89c6ec227ef7164d004`.
The original PR head was `7f456fed62edc4eea0e58b9410e8dc5067ef780b`.
The verified code and replay snapshots are `cd07de2` and `2bf7625`.

The revised brief directs reuse of the board results.
This round made zero board measurements and zero formal database writes.
The existing formal matrix, keys, and schedule remain in place.
The maintainer controls the merge.

## Original goals carried forward

| Goal | Status | Evidence |
| --- | --- | --- |
| Isolated DEV and formal scope | Reused and checked | The DEV dispatch, comparison firmware, formal matrix, and schedule have zero functional delta. Host tests still enforce the one DEV entry and the 645 Full keys. |
| HAL strcmp fix and complete response | Reused | The normal Firmware ELF path and the 482 complete 8,258-byte DEV goldens come from the first round. The replay checks the stored response digests, clocks, and timings. |
| Recovery continuity | Reused and checked | Keep the Full HAL strcmp zero-batch attempt `f3263beb-55c9-48a7-a04c-576ac2ca20b3` and retry `169c5414-0e25-4c0c-bf07-7c49bb137f85`. Keep the standalone JIT matmul interruption `007eec5b-b735-48f8-96e6-3e7a10e98540` and retry `470ebd7a-3ea6-487f-b591-ea276386565a`. The 322-key readback reconciled the receipt loss after storage. The isolated same-contract standalone fixture passed. |
| Ordering, reliability, and limits | Completed within the supplied evidence | The [reports](../../../../analysis/medium/pr50/README.md) distinguish per-run timing, packet counts, clocks, and observed actions. Historical equal-boundary component timing, between-boot variation, and per-packet loss location remain open. |

## New validation

### Database predicate

The red fixture built the canonical schema and wrote a qualified EXB2 row.
It replaced only the HAL actual-response comparator, from equality to `<= 8258`.
Both definitions accept the retained 8,258-byte row.
On `7f456fed` code with the test added, all three entries accepted the altered constraint.
The test exited 101 and printed `accepted shortened responses through ["new collection", "preflight", "resume"]`.

The fix reads the expected octet-length equality predicates from the canonical DDL.
It compares enforced CHECKs with catalog validation for the same columns.
It accepts PostgreSQL's added parentheses and detects a different operator or operand.
The check includes the artifact length relation and all 12 EXB2 length predicates.
Other CHECK families keep their existing validators.

The green matrix replaced one comparator at a time for each EXB2 field and mode.
All 36 entry checks rejected the weakened contract and reported the table, predicate, and fresh-measurement guidance.
Each case preserved the original run ID, all three byte fields, qualification, and the altered constraint.
The fixture restored the canonical comparator after each case.
Canonical new preparation, preflight, and resume then passed.
The roundtrip and standalone plan tests exercised persistent writes and recovery in that canonical fixture.
The known seven-workload CHECK fixture retained preflight recognition, resume rejection before preparation, and the in-place upgrade.

The test entry points are the production `Database` collection preparation, preflight, and resume methods.
The database-only preflight command calls the same Protocol V1 preflight validator.
The normal campaign and standalone entries keep their database selection behavior.
The task did not use any of them to start formal collection.

### Network replay

The replay selects 468 load runs from the PR48 Full key archive and settlement.
It checks each successful submission count, actual host window, and preserved receiver or DUT observations.
The 4,000 packet/s comparison uses three independent load runs per mode and condition.
The ledger has 156 Just DROP load runs with equal tagged ingress and normal DROP counts.
The replay checks all 16 Trace payloads against their archive summaries and stored SHA-256 values.
Each trace preserves its run ID, artifact ID, boot, epoch, probe, event order, and clock.
The original bytes came from a read-only SELECT on `release.bench_run_artifact` and `release.bench_artifact`.

The old offline Firewall replay counted a foreign observed token as legal delivery.
The new fixture failed on the old replay because it accepted the token.
The fixture passed after the replay began matching submitted legal tokens.
The replay selects the token encoding from the archived network plan.
The 72 Medium loads and 48 paired diagnostics also match their archived summaries.
All archived per-run values remain equal.
The 224 group SD differences are final-bit floating-point differences, with maximum relative difference about 2.2 × 10⁻¹⁶.

### Historical timing

The EXB2 replay preserves all first batches in the main result.
It records first, maximum, later parity medians, and all-batch and later-only run means.
Full HAL has 36 uniquely slowest first batches out of 40 runs.
Removing first batches increases the run-level SD for fixed HAL strcmp and matmul.
The 2 × 2 scale HAL minus AOT gap falls from 6.844 to 2.139 µs per round.
The remaining gap, the larger-order reversal, and the DEV boot and timing limits appear in the report.
The DEV replay checks each run's expected batch count.
A fixture with the last batch removed passed before that check and fails with it.
The intact records reproduce the committed timing table.

## Commands and outcomes

- `cargo test --release --locked -p common --bin xpost-test` in `xpost-test` passed 51 tests. The default suite excluded 11 database tests.
- Run `exb2_length_contract_rejects_short_responses_before_collection --ignored --nocapture` on the Linux runner test binary. Set `XPOST_CASE_TEST_DB_FILE` to a disposable database beginning with `exb2_length_fixture`. The complete matrix passed.
- Run `exb2_attempt_roundtrips_in_all_four_protocol_schemas` and `full_readback_retries_each_mode_and_ignores_existing_cohorts` with `--ignored --nocapture` on a canonical disposable schema. Both passed.
- The disposable `upgrades_the_three_seven_workload_checks_without_losing_history` and `full_collection_creates_empty_schema_and_preserves_incompatible_tables` checks passed.
- `PYTHONPATH=analysis/medium python3 -m unittest discover -s analysis/medium/tests -p test_network_sample_statistics.py` passed the Firewall regression.
- The replay command in the [analysis](../../../../analysis/medium/pr50/README.md) generated the committed ledgers and tables.
- Rust formatting, STE lint for amended procedure and analysis prose, and Git whitespace checks passed.

## Conclusions

The revised round completes the database, network, and historical timing checks.
The full PR also retains the original DEV implementation and board verification.
The report records the measurements required to resolve the remaining causal questions.
The English PR body records the independent review at the delivery SHA.
