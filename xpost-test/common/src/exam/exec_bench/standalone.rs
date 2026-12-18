//! Standalone EXB2 deployment and plan-scoped recovery.

use std::collections::BTreeSet;

use crate::config::ExecBenchPlanResume;

use super::*;

type Slot = (String, String, i32, Option<&'static str>);

pub(super) fn check_binding(
    mode: Mode,
    firmware: &str,
    program: &str,
    profile: &str,
    image: &PreparedDeployment,
) -> Result<()> {
    ensure!(
        image.release == crate::exam::medium::RELEASE
            && image.release_commit == RELEASE_COMMIT
            && image.program == program
            && image.mode == mode.as_str()
            && image.firmware.firmware_profile == firmware
            && image.profile == profile
            && image.slot == 0
            && image.target_address != 0
            && image.slot_capacity != 0
            && image.cold_capacity != 0,
        "Agent preflight returned the wrong EXB2 identity for {}/{program}",
        mode.as_str()
    );
    for digest in [
        &image.firmware.firmware_sha256,
        &image.container_sha256,
        &image.asset_sha256,
        &image.release_sha256,
        &image.payload_sha256,
    ] {
        parse_sha256(digest).with_context(|| format!("preflight EXB2 {profile}"))?;
    }
    Ok(())
}

pub(super) async fn run(
    agent: &AgentClient,
    database: &Collection<'_>,
    bindings: Vec<PreparedDeployment>,
    sampling: Sampling,
    retry_ids: &[Uuid],
    resume: Option<&ExecBenchPlanResume>,
) -> Result<()> {
    let mut db = database.connect().await?;
    let mut plan = if sampling == Sampling::FULL {
        Some(Plan::open(database, &bindings, retry_ids, resume).await?)
    } else {
        None
    };
    let mut device = Device::default();
    let mut order = plan.as_ref().map_or(0, |plan| plan.order);
    let mut failed = Vec::new();
    for image in &bindings {
        let mode = Mode::parse(&image.mode)?;
        let program = exb2::PROGRAMS
            .iter()
            .chain(&exb2::MAP_PROGRAMS)
            .copied()
            .find(|program| *program == image.program)
            .context("EXB2 plan names an unknown workload")?;
        for (n, input, expected) in exb2::requests(program, sampling) {
            let sample = Sample {
                mode,
                program,
                n,
                input,
                expected,
                profile: parse_sha256(&image.firmware.firmware_sha256)?,
                medium_id: None,
                sampling,
            };
            for repeat in 1..=sampling.runs {
                let key = slot(image, repeat, sample.operation());
                if plan
                    .as_ref()
                    .and_then(|plan| plan.resume_slots.as_ref())
                    .is_some_and(|slots| !slots.contains(&key))
                {
                    continue;
                }
                let retry_of = plan
                    .as_ref()
                    .and_then(|plan| plan.retries.get(&key).copied());
                if !retry_ids.is_empty() && retry_of.is_none() {
                    continue;
                }
                let boot = device
                    .prepare(agent, image, None)
                    .await
                    .with_context(|| format!("prepare {}/{program} repeat {repeat}", image.mode))?;
                let attempt = Attempt {
                    id: Uuid::new_v4(),
                    order,
                    repeat,
                    config: Uuid::new_v4(),
                    retry_of,
                    medium_identity: None,
                    deployment: Some(ImageAttempt {
                        plan: plan.as_ref().map(|plan| plan.id),
                        resumed_from_revision: resume
                            .map(|resume| resume.original_revision.as_str()),
                        image,
                        boot,
                    }),
                };
                order += 1;
                let outcome = run_attempt(agent, &mut db, database, &sample, &attempt).await?;
                if !outcome.clean {
                    device.recover = true;
                }
                if !outcome.qualified {
                    failed.push((key, n, attempt.id));
                }
            }
        }
    }
    if let Some(plan) = &mut plan {
        let state = plan.read(&db, &bindings).await?;
        state.require_complete(plan.id)?;
    }
    ensure!(failed.is_empty(), "failed EXB2 attempts: {failed:?}");
    Ok(())
}

#[derive(Default)]
pub(in crate::exam) struct Device {
    firmware: Option<String>,
    cold: Option<String>,
    boot: Option<u64>,
    pub(in crate::exam) recover: bool,
}

impl Device {
    pub(in crate::exam) async fn prepare(
        &mut self,
        agent: &AgentClient,
        image: &PreparedDeployment,
        actions: Option<&mut Actions>,
    ) -> Result<u64> {
        let firmware = &image.firmware.firmware_sha256;
        let container = &image.container_sha256;
        if !self.recover
            && self.firmware.as_ref() == Some(firmware)
            && self.cold.as_ref() == Some(container)
        {
            // Boot is also checked against the Metrics prepare reply before arm.
            return self.boot.context("EXB2 deployment lacks a confirmed boot");
        }
        let previous_boot = self.boot;
        let preparation = std::time::Instant::now();
        if self.boot.is_none() || self.recover {
            let installed = agent
                .attest_deployment(&image.firmware.firmware_profile, firmware)
                .await?;
            self.firmware = installed.firmware_matches.then(|| firmware.clone());
            self.cold = installed.container_sha256;
        }
        let write_firmware = self.firmware.as_ref() != Some(firmware);
        if write_firmware || self.cold.as_ref() != Some(container) {
            let install_started = std::time::Instant::now();
            agent.install_bound_image(image, write_firmware).await?;
            if let Some(actions) = actions {
                actions.cold_install_confirmed += 1;
                if write_firmware {
                    actions.firmware_flash_confirmed += 1;
                    actions.firmware_flash_s += install_started.elapsed().as_secs_f64();
                } else {
                    actions.cold_install_s += install_started.elapsed().as_secs_f64();
                }
            }
        }
        agent
            .get_init()
            .await
            .context("wait for EXB2 boot after download")?;
        let boot = agent.exec_resident_boot(image.slot).await?;
        ensure!(
            Some(boot) != previous_boot,
            "EXB2 download did not establish a new boot"
        );
        self.firmware = Some(firmware.clone());
        self.cold = Some(container.clone());
        self.boot = Some(boot);
        self.recover = false;
        println!(
            "XPOST_EXB2_DEPLOYMENT {}",
            json!({"boot": boot, "image": image, "preparation_us": preparation.elapsed().as_micros()})
        );
        Ok(boot)
    }
}

fn slot(image: &PreparedDeployment, repeat: i32, operation: Option<&'static str>) -> Slot {
    (image.mode.clone(), image.program.clone(), repeat, operation)
}

struct Plan<'a> {
    id: Uuid,
    revision: Option<&'a str>,
    resume_runner_revision: Option<&'static str>,
    resume_slots: Option<BTreeSet<Slot>>,
    retries: BTreeMap<Slot, Uuid>,
    order: i32,
}

impl<'a> Plan<'a> {
    async fn open(
        database: &Collection<'_>,
        bindings: &[PreparedDeployment],
        requested: &[Uuid],
        resume: Option<&'a ExecBenchPlanResume>,
    ) -> Result<Self> {
        let runner_revision = crate::exam::medium::revision();
        let revision = resume
            .map(|resume| resume.original_revision.as_str())
            .or(runner_revision);
        let manifest = json!({
            "version": 2,
            "revision": revision,
            "images": bindings,
            "runs": Sampling::FULL.runs,
            "batches": Sampling::FULL.samples,
            "rounds": ROUNDS,
            "seed": SEED,
        });
        let db = database.client();
        let id = if let Some(resume) = resume {
            resume.id
        } else if let Some(first) = requested.first() {
            let row = db
                .query_opt(
                    "SELECT c.parameters->>'exb2_plan_id'
                 FROM release.bench_run r JOIN release.bench_condition c USING (condition_id)
                 WHERE r.run_id=$1 AND r.experiment='exec_bench' AND r.phase='formal'",
                    &[first],
                )
                .await?
                .with_context(|| format!("unknown EXB2 Full run {first}"))?;
            let id: Option<&str> = row.get(0);
            Uuid::parse_str(id.context("retry must name a run from a standalone XPOST plan")?)?
        } else {
            Uuid::new_v4()
        };
        database.lock_campaign(id).await?;
        let mut plan = Self {
            id,
            revision,
            resume_runner_revision: resume.and(runner_revision),
            resume_slots: None,
            retries: BTreeMap::new(),
            order: 0,
        };
        if requested.is_empty() && resume.is_none() {
            let modes: Vec<_> = bindings
                .iter()
                .map(|image| image.mode.as_str())
                .collect::<std::collections::BTreeSet<_>>()
                .into_iter()
                .collect();
            db.execute(
                "INSERT INTO release.bench_condition
                    (condition_id, experiment, protocol_version, parameters, planned_modes)
                 VALUES ($1, 'exec_bench', '1', $2, $3)",
                &[&id, &json!({"exb2_full_plan": manifest}), &modes],
            )
            .await?;
        } else {
            let row = db
                .query_one(
                    "SELECT parameters->'exb2_full_plan' FROM release.bench_condition
                 WHERE condition_id=$1 AND experiment='exec_bench'",
                    &[&id],
                )
                .await?;
            let saved: Option<Value> = row.get(0);
            ensure!(
                saved.as_ref() == Some(&manifest),
                "EXB2 plan {id} has a different revision, binding, or sampling"
            );
            let state = plan.read(db, bindings).await?;
            plan.order = state.order;
            if resume.is_some() {
                ensure!(
                    state.conflicts.is_empty(),
                    "EXB2 plan {id} has conflicting attempts: {:?}",
                    state.conflicts
                );
                ensure!(
                    state.qualified.values().all(|runs| runs.len() <= 1),
                    "EXB2 plan {id} has duplicate qualified keys"
                );
                let slots: BTreeSet<_> = state
                    .qualified
                    .into_iter()
                    .filter_map(|(key, runs)| runs.is_empty().then_some(key))
                    .collect();
                plan.retries = state
                    .retryable
                    .into_iter()
                    .filter(|(key, _)| slots.contains(key))
                    .collect();
                plan.resume_slots = Some(slots);
            } else {
                for run in requested {
                    let (key, current) = state
                        .retryable
                        .iter()
                        .find(|(_, failure)| *failure == run)
                        .with_context(|| {
                            format!("{run} is not the latest failure of a slot in plan {id}")
                        })?;
                    ensure!(
                        state.qualified[key].is_empty(),
                        "EXB2 plan slot {key:?} already qualified"
                    );
                    ensure!(
                        plan.retries.insert(key.clone(), *current).is_none(),
                        "duplicate EXB2 retry slot {key:?}"
                    );
                }
            }
        }
        println!(
            "XPOST_EXB2_PLAN {}",
            json!({
                "plan_id": id, "manifest": manifest, "retry_run_ids": requested,
                "runner_revision": runner_revision,
                "resume_missing_keys": plan.resume_slots.as_ref().map(BTreeSet::len),
                "resume_retry_links": resume.map(|_| plan.retries.len()),
            })
        );
        Ok(plan)
    }

    async fn read(&self, db: &Client, bindings: &[PreparedDeployment]) -> Result<Readback> {
        let mut state = Readback::default();
        let mut seen = BTreeSet::new();
        for image in bindings {
            for (n, input, golden) in exb2::requests(&image.program, Sampling::FULL) {
                let operation = exb2::operation(&image.program, &input);
                for repeat in 1..=Sampling::FULL.runs {
                    state
                        .qualified
                        .insert(slot(image, repeat, operation), Vec::new());
                }
                let mode = Mode::parse(&image.mode)?.as_str();

                let rows = db
                .query(
                    &format!(
                        "
                SELECT r.run_id, r.repeat_no, r.plan_order, r.status, c.parameters->'deployment',
                       r.libbpf_commit, d.qualified, d.batches_expected, d.batches_completed,
                       d.valid_batches, cfg.profile_hash,
                       (SELECT count(*) FROM release.{mode}_exec_batch b
                        WHERE b.run_id=r.run_id AND b.qualified
                          AND b.sample_index < cfg.samples_per_run
                          AND b.status=0 AND b.batch_count=3 AND b.completed_iterations=3
                          AND b.execution_return=2 AND b.clock_id='dut'
                          AND b.actual_bytes=b.expected_bytes
                          AND b.actual_bytes=g.original_bytes AND b.input_bytes=i.original_bytes),
                       EXISTS (SELECT FROM release.bench_clock clk
                               WHERE clk.run_id=r.run_id AND clk.clock_id='dut'
                                 AND clk.boot_id=r.boot_id AND clk.tick_hz=1000000 AND clk.tick_bits=64),
                       r.xpost_commit, r.boot_id::text, c.parameters->>'deployment_boot',
                       c.parameters->>'exb2_resume_from_revision',
                       EXISTS (SELECT FROM release.{mode}_exec_batch b WHERE b.run_id=r.run_id),
                       cfg.work_param, cfg.samples_per_run,
                       i.original_bytes=$4 AND g.original_bytes=$5
                FROM release.bench_run r
                JOIN release.bench_condition c USING (condition_id)
                JOIN release.{mode}_exec_bench_config cfg USING (config_id)
                LEFT JOIN release.{mode}_exec_bench_metrics_data d USING (run_id, config_id)
                LEFT JOIN release.bench_run_artifact lg ON lg.run_id=r.run_id AND lg.role='exb2_expected'
                LEFT JOIN release.bench_artifact g ON g.artifact_id=lg.artifact_id
                LEFT JOIN release.bench_run_artifact li ON li.run_id=r.run_id AND li.role='exb2_input'
                LEFT JOIN release.bench_artifact i ON i.artifact_id=li.artifact_id
                WHERE r.experiment='exec_bench' AND r.mode=$2 AND r.variant='metrics'
                    AND r.phase='formal' AND c.parameters->>'exb2_plan_id'=$1
                    AND cfg.workload=$3 AND (c.parameters->>'map_operation') IS NOT DISTINCT FROM $6::text
                ORDER BY r.plan_order"
                    ),
                    &[&self.id.to_string(), &mode, &image.program, &input, &golden,&operation],
                )
                .await?;
                let expected = json!(image);
                for row in rows {
                    let id: Uuid = row.get(0);
                    if self.resume_runner_revision.is_some() && !seen.insert(id) {
                        state
                            .conflicts
                            .push(format!("{id}: repeated plan evidence"));
                        continue;
                    }
                    let key = slot(image, row.get(1), operation);
                    let order: i32 = row.get(2);
                    let status: &str = row.get(3);
                    let identity: Option<Value> = row.get(4);
                    let revision: Option<&str> = row.get(13);
                    let resumed_from: Option<&str> = row.get(16);
                    let same_revision = match resumed_from {
                        None => revision == self.revision,
                        Some(original) => {
                            Some(original) == self.revision
                                && self.resume_runner_revision.is_some()
                                && revision == self.resume_runner_revision
                        }
                    };
                    let matches = identity.as_ref() == Some(&expected)
                        && row.get::<_, Option<&str>>(5) == Some(image.release_commit.as_str())
                        && row.get::<_, &str>(10) == image.firmware.firmware_sha256
                        && same_revision
                        && (self.resume_runner_revision.is_none()
                            || (row.get::<_, i32>(18) == n as i32
                                && row.get::<_, i32>(19) == Sampling::FULL.samples
                                && row.get::<_, Option<bool>>(20) == Some(true)));
                    let counts_match = (7..=9).all(|column| {
                        row.get::<_, Option<i32>>(column) == Some(Sampling::FULL.samples)
                    }) && row.get::<_, i64>(11)
                        == i64::from(Sampling::FULL.samples)
                        && row.get::<_, bool>(12)
                        && row.get::<_, Option<&str>>(14).is_some()
                        && row.get::<_, Option<&str>>(14) == row.get::<_, Option<&str>>(15);
                    state.order = state.order.max(order + 1);
                    let Some(runs) = state.qualified.get_mut(&key) else {
                        state.conflicts.push(format!("{key:?} {id}: outside plan"));
                        continue;
                    };
                    let qualified: Option<bool> = row.get(6);
                    if matches && status == "complete" && counts_match && qualified == Some(true) {
                        runs.push(id);
                    } else if matches
                        && ((status == "failed" && qualified == Some(false))
                            || (self.resume_runner_revision.is_some()
                                && status == "running"
                                && qualified.is_none()
                                && row.get::<_, Option<&str>>(14).is_none()
                                && row.get::<_, Option<&str>>(15).is_some()
                                && !row.get::<_, bool>(17)))
                    {
                        state.retryable.insert(key, id);
                    } else {
                        state.conflicts.push(format!(
                            "{key:?} {id}: {status}, identity matches {matches}"
                        ));
                    }
                }
            }
        }
        if self.resume_runner_revision.is_some() {
            let count: i64 = db
                .query_one(
                    "SELECT count(*) FROM release.bench_run r
                     JOIN release.bench_condition c USING(condition_id)
                     WHERE c.parameters->>'exb2_plan_id'=$1",
                    &[&self.id.to_string()],
                )
                .await?
                .get(0);
            if count != seen.len() as i64 {
                state.conflicts.push(format!(
                    "plan has {count} attempts and {} with matching workload and mode",
                    seen.len()
                ));
            }
        }
        Ok(state)
    }
}

#[derive(Default)]
struct Readback {
    qualified: BTreeMap<Slot, Vec<Uuid>>,
    retryable: BTreeMap<Slot, Uuid>,
    order: i32,
    conflicts: Vec<String>,
}

impl Readback {
    fn require_complete(&self, id: Uuid) -> Result<()> {
        let missing: Vec<_> = self
            .qualified
            .iter()
            .filter(|(_, runs)| runs.len() != 1)
            .map(|(slot, runs)| (slot, runs, self.retryable.get(slot)))
            .collect();
        let complete = self
            .qualified
            .values()
            .filter(|runs| runs.len() == 1)
            .count();
        println!(
            "XPOST_EXB2_READBACK {}",
            json!({
                "plan_id": id, "qualified_runs": complete,
                "expected_runs": self.qualified.len(), "missing_or_duplicate": missing,
                "conflicts": self.conflicts,
            })
        );
        ensure!(
            missing.is_empty() && self.conflicts.is_empty(),
            "EXB2 plan {id} is incomplete"
        );
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::super::tests::{fixture_acquisition, fixture_sample, scripted_agent};
    use super::*;
    use crate::agent::FirmwareIdentity;

    #[tokio::test]
    async fn preparation_reuses_the_attested_image_and_native_carrier() -> Result<()> {
        let aot = fixture_image(Mode::Aot, 1);
        let jit = fixture_image(Mode::Jit, 2);
        let attested = json!({"ok":true,"result":{
            "firmware_matches":true,"container_sha256":aot.container_sha256
        }});
        let init = json!({"ok":true,"message":"OK init"});
        let status = |boot| {
            json!({"ok":true, "message":format!(
                "OK get xdp {boot} 255 0 1 0 0 0 0 0"
            )})
        };
        let (agent, server) = scripted_agent(vec![
            ("/v1/deployment/attest", attested.clone()),
            ("GET /v1/get/init", init.clone()),
            ("GET /v1/xdp/status", status(11)),
            ("/v1/deployment/attest", attested),
            ("GET /v1/get/init", init.clone()),
            ("GET /v1/xdp/status", status(12)),
            (
                "/v1/flash/xdp",
                json!({"ok":true,"message":"overwritten","flash":{
                    "firmware_profile": jit.firmware.firmware_profile,
                    "firmware_sha256": jit.firmware.firmware_sha256,
                    "containers": [jit],
                }}),
            ),
            ("GET /v1/get/init", init),
            ("GET /v1/xdp/status", status(13)),
        ])
        .await;
        let mut device = Device::default();
        assert_eq!(device.prepare(&agent, &aot, None).await?, 11);
        // The same resident image can serve a second repeat without I/O.
        assert_eq!(device.prepare(&agent, &aot, None).await?, 11);
        device.recover = true;
        assert_eq!(device.prepare(&agent, &aot, None).await?, 12);
        // After recovery, changing only the XDP digest sends a cold install.
        assert_eq!(device.prepare(&agent, &jit, None).await?, 13);
        server.await?;
        Ok(())
    }

    #[tokio::test]
    #[ignore = "requires a disposable Protocol V1 database in XPOST_CASE_TEST_DB_FILE"]
    async fn full_readback_retries_each_mode_and_ignores_existing_cohorts() -> Result<()> {
        let settings = Database::load_fixture()?;
        let database = settings.resume().await?;
        let mut client = database.connect().await?;
        let bindings = [fixture_image(Mode::Aot, 1), fixture_image(Mode::Jit, 2)];

        // The earlier plan has a qualified result for the same workload and repeat.
        let old = Plan::open(&database, &bindings, &[], None).await?;
        store_attempt(&mut client, old.id, &bindings[0], 0, None, true).await?;

        let plan = Plan::open(&database, &bindings, &[], None).await?;
        let aot = store_attempt(&mut client, plan.id, &bindings[0], 0, None, false).await?;
        let jit = store_attempt(&mut client, plan.id, &bindings[1], 1, None, false).await?;
        let retry = Plan::open(&database, &bindings, &[aot, jit], None).await?;
        assert_eq!(retry.id, plan.id);
        assert_eq!(retry.order, 2);
        assert_eq!(retry.retries[&slot(&bindings[0], 1, None)], aot);
        assert_eq!(retry.retries[&slot(&bindings[1], 1, None)], jit);

        let aot_retry =
            store_attempt(&mut client, plan.id, &bindings[0], 2, Some(aot), false).await?;
        let jit_retry =
            store_attempt(&mut client, plan.id, &bindings[1], 3, Some(jit), true).await?;
        let result = plan.read(&client, &bindings).await?;
        assert!(result.qualified[&slot(&bindings[0], 1, None)].is_empty());
        assert_eq!(result.retryable[&slot(&bindings[0], 1, None)], aot_retry);
        assert_eq!(result.qualified[&slot(&bindings[1], 1, None)], [jit_retry]);
        assert!(result.require_complete(plan.id).is_err());
        let next = Plan::open(&database, &bindings, &[aot_retry], None).await?;
        assert_eq!(
            next.retries,
            BTreeMap::from([(slot(&bindings[0], 1, None), aot_retry)])
        );
        assert!(
            Plan::open(&database, &bindings, &[jit], None)
                .await
                .is_err()
        );

        // Duplicate qualified results are conflicts, even with matching identities.
        let duplicate =
            store_attempt(&mut client, plan.id, &bindings[1], 4, Some(jit), true).await?;
        let result = plan.read(&client, &bindings).await?;
        assert_eq!(
            result.qualified[&slot(&bindings[1], 1, None)],
            [jit_retry, duplicate]
        );
        assert!(result.require_complete(plan.id).is_err());
        Ok(())
    }

    async fn store_attempt(
        client: &mut Client,
        plan: Uuid,
        image: &PreparedDeployment,
        order: i32,
        retry_of: Option<Uuid>,
        pass: bool,
    ) -> Result<Uuid> {
        let sample = fixture_sample(Mode::parse(&image.mode)?, Sampling::FULL);
        let id = Uuid::new_v4();
        let attempt = Attempt {
            id,
            order,
            repeat: 1,
            config: Uuid::new_v4(),
            retry_of,
            medium_identity: None,
            deployment: Some(ImageAttempt {
                plan: Some(plan),
                resumed_from_revision: None,
                image,
                boot: 11,
            }),
        };
        start(client, &attempt, &sample).await?;
        let acquired = if pass {
            fixture_acquisition(id, &sample, 100)
        } else {
            Acquired {
                issues: vec!["fixture invoke timed out".into()],
                ..Acquired::default()
            }
        };
        finish(client, &attempt, &sample, &validate(id, &sample, &acquired)).await?;
        Ok(id)
    }

    #[test]
    fn full_plan_tracks_each_map_operation_independently() {
        let mut image = fixture_image(Mode::Aot, 10);
        image.program = "map_hash".into();
        let mut slots = BTreeSet::new();
        for (_, input, _) in exb2::requests(&image.program, Sampling::FULL) {
            for repeat in 1..=Sampling::FULL.runs {
                assert!(slots.insert(slot(
                    &image,
                    repeat,
                    exb2::operation(&image.program, &input)
                )));
            }
        }
        assert_eq!(slots.len(), 10);
    }

    fn fixture_image(mode: Mode, sha: u8) -> PreparedDeployment {
        PreparedDeployment {
            tx_map_count: None,
            program: "noop".into(),
            mode: mode.as_str().into(),
            profile: mode.deployment("noop").unwrap(),
            slot: 0,
            firmware: FirmwareIdentity {
                firmware_profile: mode.firmware("noop"),
                firmware_sha256: protocol::hex(&[0x2a; 32]),
            },
            container_sha256: protocol::hex(&[sha; 32]),
            release: crate::exam::medium::RELEASE.into(),
            release_commit: RELEASE_COMMIT.into(),
            member: "images/ebpf.bin".into(),
            release_sha256: "cd".repeat(32),
            asset_sha256: protocol::hex(&[4; 32]),
            payload_sha256: protocol::hex(&[sha + 8; 32]),
            target_address: 0x4038_0200,
            slot_capacity: 12288,
            cold_capacity: 16384,
        }
    }
}
