//! EXB2 batches with DUT Metrics snapshots.
//!
//! Flash each carrier once. Install one XDP ELF per program and mode.
//! Send 8258 bytes and invoke once for each batch. The workload runs its own rounds.
//! Check the firmware's return code and the complete output against host vectors.
//! Arm Metrics before the first batch. Freeze after the last batch.
//! Save the raw buffers, counter boundaries, and invocation ticks under one run ID.

use std::{collections::BTreeMap, time::Instant};

use anyhow::{Context, Result, bail, ensure};
use serde_json::{Value, json};
use tokio_postgres::Client;
use uuid::Uuid;

use crate::agent::{AgentClient, ExecBatch, PreparedDeployment};
use crate::config::{ExecBenchConfig, ExecBenchSampling, FileConfig};
use crate::db::{Collection, Database, metrics, protocol};

use super::exb2::{self, BUF, ROUNDS, SEED, Sampling};
use super::medium::{Actions, RELEASE_COMMIT, Resume};

mod dev;
mod standalone;

pub(crate) use dev::run_dev_exb2;

pub(super) use standalone::Device as ExecDevice;

#[derive(Clone, Copy, PartialEq, Eq)]
pub(super) enum Mode {
    Hal,
    Aot,
    Jit,
    Rbpf,
}

impl Mode {
    pub(super) fn parse(name: &str) -> Result<Self> {
        match name {
            "hal" => Ok(Self::Hal),
            "aot" | "ebpf" | "xdp" => Ok(Self::Aot),
            "jit" => Ok(Self::Jit),
            "rbpf" => Ok(Self::Rbpf),
            _ => bail!("unknown EXB2 mode `{name}`"),
        }
    }

    fn as_str(self) -> &'static str {
        match self {
            Self::Hal => "hal",
            Self::Aot => "aot",
            Self::Jit => "jit",
            Self::Rbpf => "rbpf",
        }
    }

    pub(super) fn firmware(self, program: &str) -> String {
        match self {
            Self::Hal => format!("exec-bench-hal-{program}"),
            Self::Aot | Self::Jit => "exec-bench-aot".into(),
            Self::Rbpf => "exec-bench-rbpf".into(),
        }
    }

    pub(super) fn programs(self) -> &'static [&'static str] {
        &exb2::PROGRAMS
    }

    fn deployment(self, program: &str) -> Option<String> {
        match self {
            Self::Hal => None,
            Self::Aot => Some(program.to_owned()),
            _ => Some(format!("{program}_{}", self.as_str())),
        }
    }
}

struct Target {
    mode: Mode,
    firmware: String,
    programs: Vec<&'static str>,
    expected_hash: Option<String>,
}

type RetrySlots = BTreeMap<(&'static str, i32, Option<&'static str>), Uuid>;

pub(super) enum TrialPlan<'a> {
    Standalone,
    Retry(&'a RetrySlots),
    Campaign(&'a Resume, &'a mut ExecDevice, &'a mut Actions),
}

impl TrialPlan<'_> {
    fn should_run(&self, mode: Mode, program: &'static str, repeat: i32) -> bool {
        match self {
            Self::Standalone => true,
            Self::Retry(slots) => slots.keys().any(|&(p, r, _)| (p, r) == (program, repeat)),
            Self::Campaign(resume, _, _) => {
                resume.should_run("exec_bench", mode.as_str(), "metrics", program, repeat)
            }
        }
    }

    fn retry_of(
        &self,
        mode: Mode,
        program: &'static str,
        repeat: i32,
        operation: Option<&'static str>,
    ) -> Option<Uuid> {
        match self {
            Self::Standalone => None,
            Self::Retry(slots) => slots.get(&(program, repeat, operation)).copied(),
            Self::Campaign(resume, _, _) => {
                resume.retry_of("exec_bench", mode.as_str(), "metrics", program, repeat)
            }
        }
    }

    fn medium_identity(&self, mode: Mode, program: &'static str, repeat: i32) -> Option<&Value> {
        match self {
            Self::Campaign(resume, _, _) => {
                resume.identity("exec_bench", mode.as_str(), "metrics", program, repeat)
            }
            Self::Standalone | Self::Retry(_) => None,
        }
    }
}

fn standalone_targets(config: &ExecBenchConfig) -> Result<Vec<Target>> {
    let mut selected = Vec::new();
    for mode in &config.modes {
        let mode = Mode::parse(mode)?;
        if !selected.contains(&mode) {
            selected.push(mode);
        }
    }
    ensure!(!selected.is_empty(), "select at least one EXB2 mode");
    for program in &config.workloads {
        ensure!(
            exb2::PROGRAMS.contains(&program.as_str())
                || exb2::MAP_PROGRAMS.contains(&program.as_str()),
            "no selected EXB2 mode supports workload `{program}`"
        );
    }
    let mut targets = Vec::new();
    for mode in selected {
        let programs: Vec<_> = mode
            .programs()
            .iter()
            .chain(&exb2::MAP_PROGRAMS)
            .copied()
            .filter(|name| {
                (config.workloads.is_empty() && exb2::PROGRAMS.contains(name))
                    || config.workloads.iter().any(|selected| selected == name)
            })
            .collect();
        if mode == Mode::Hal {
            for program in programs {
                targets.push(Target {
                    mode,
                    firmware: mode.firmware(program),
                    programs: vec![program],
                    expected_hash: None,
                });
            }
        } else if let Some(first) = programs.first() {
            targets.push(Target {
                mode,
                firmware: mode.firmware(first),
                programs,
                expected_hash: None,
            });
        }
    }
    // AOT and JIT share one carrier. Keep them adjacent.
    targets.sort_by(|a, b| a.firmware.cmp(&b.firmware));
    Ok(targets)
}

fn standalone_sampling(config: &ExecBenchConfig) -> Result<Sampling> {
    if let Some(resume) = &config.resume_plan {
        ensure!(
            matches!(config.sampling, ExecBenchSampling::Full)
                && config.retry_run_ids.is_empty()
                && !config.modes.iter().any(|mode| mode == "hal"),
            "resume_plan requires XPOST Full without explicit retry IDs"
        );
        ensure!(
            resume.original_revision.len() == 40
                && resume
                    .original_revision
                    .bytes()
                    .all(|byte| byte.is_ascii_hexdigit()),
            "resume_plan needs the original 40-digit revision"
        );
    }
    match config.sampling {
        ExecBenchSampling::Medium => {
            ensure!(
                config.retry_run_ids.is_empty(),
                "EXB2 retries require Full sampling"
            );
            Ok(Sampling::MEDIUM)
        }
        ExecBenchSampling::Full => {
            let modes = config
                .modes
                .iter()
                .map(|mode| Mode::parse(mode))
                .collect::<Result<Vec<_>>>()?;
            ensure!(!modes.is_empty(), "select at least one EXB2 mode");
            ensure!(
                !modes.contains(&Mode::Hal) || modes.iter().all(|mode| *mode == Mode::Hal),
                "select HAL and XPOST for separate EXB2 Full plans"
            );
            ensure!(
                config.workloads.is_empty()
                    || config
                        .workloads
                        .iter()
                        .all(|p| exb2::MAP_PROGRAMS.contains(&p.as_str())),
                "standalone EXB2 Full requires the default compute suite or explicit map workloads"
            );
            Ok(Sampling::FULL)
        }
        ExecBenchSampling::Scale => {
            ensure!(
                config.retry_run_ids.is_empty(),
                "EXB2 retries require Full sampling"
            );
            Ok(Sampling::SCALE)
        }
    }
}

pub async fn run_exec_bench(cfg: &FileConfig) -> Result<()> {
    let sampling = standalone_sampling(&cfg.exec_bench)?;
    if sampling == Sampling::FULL {
        super::medium::revision().context("build the Full runner with XPOST_MEDIUM_REVISION")?;
    }
    let mut targets = standalone_targets(&cfg.exec_bench)?;
    let endpoint = cfg
        .agent
        .resolved_endpoint()
        .context("exec_bench needs [agent].endpoint")?;
    let agent = AgentClient::new(endpoint);
    agent.health().await?;
    let mut bindings = Vec::new();
    let mut carriers = BTreeMap::new();
    for target in &mut targets {
        if target.mode == Mode::Hal {
            let hash = agent.preflight_hal_exec(&target.firmware).await?;
            parse_sha256(&hash)?;
            target.expected_hash = Some(hash);
        } else {
            for program in &target.programs {
                if let Some(profile) = target.mode.deployment(program) {
                    let image = agent.preflight_image(&profile).await?;
                    standalone::check_binding(
                        target.mode,
                        &target.firmware,
                        program,
                        &profile,
                        &image,
                    )?;
                    let hash = carriers
                        .entry(target.firmware.clone())
                        .or_insert_with(|| image.firmware.firmware_sha256.clone());
                    ensure!(
                        *hash == image.firmware.firmware_sha256,
                        "EXB2 carrier {} changed during preflight",
                        target.firmware
                    );
                    bindings.push(image);
                }
            }
        }
    }
    let settings = Database::load()?;
    let retries = &cfg.exec_bench.retry_run_ids;
    let resume = cfg.exec_bench.resume_plan.as_ref();
    let database = if retries.is_empty() && resume.is_none() {
        settings.prepare_append_only().await?
    } else {
        settings.resume().await?
    };
    targets.retain(|target| target.mode == Mode::Hal);
    let mut errors = Vec::new();
    if !targets.is_empty()
        && let Err(error) = database
            .protect(run_selected(&agent, &database, targets, sampling, retries))
            .await
    {
        errors.push(format!("HAL: {error:#}"));
    }
    if !bindings.is_empty()
        && let Err(error) = database
            .protect(standalone::run(
                &agent, &database, bindings, sampling, retries, resume,
            ))
            .await
    {
        errors.push(format!("XPOST: {error:#}"));
    }
    ensure!(
        errors.is_empty(),
        "EXB2 collection failed: {}",
        errors.join("; ")
    );
    Ok(())
}

async fn retry_slots(
    database: &Collection<'_>,
    targets: &[Target],
    ids: &[Uuid],
) -> Result<RetrySlots> {
    let mut slots = RetrySlots::new();
    for id in ids {
        database.lock_campaign(*id).await?;
        let row = database
            .client()
            .query_opt(
                "SELECT c.workload, r.repeat_no, c.profile_hash, cond.parameters->>'map_operation'
             FROM release.bench_run r
             JOIN release.bench_condition cond USING (condition_id)
             JOIN release.hal_exec_bench_config c USING (config_id)
             JOIN release.hal_exec_bench_metrics_data d USING (run_id, config_id)
             WHERE r.run_id=$1 AND r.mode='hal' AND r.experiment='exec_bench'
               AND r.variant='metrics' AND r.phase='formal' AND r.status='failed'
               AND cond.parameters->>'medium_id' IS NULL AND cond.parameters->>'retry_of' IS NULL
               AND c.samples_per_run=$2 AND r.repeat_no BETWEEN 1 AND $3
               AND c.batch_count=$4 AND d.batches_expected=$2 AND NOT d.qualified
               AND NOT EXISTS (
                   SELECT 1 FROM release.bench_condition prior_retry
                   WHERE prior_retry.parameters->>'retry_of'=r.run_id::text
               )",
                &[
                    id,
                    &Sampling::FULL.samples,
                    &Sampling::FULL.runs,
                    &i64::from(ROUNDS),
                ],
            )
            .await?
            .with_context(|| {
                format!("expected an eligible failed standalone HAL Full run: {id}")
            })?;
        let name: &str = row.get(0);
        let repeat: i32 = row.get(1);
        let hash: &str = row.get(2);
        let program = targets
            .iter()
            .find_map(|target| {
                target.programs.iter().copied().find(|program| {
                    *program == name && target.expected_hash.as_deref() == Some(hash)
                })
            })
            .with_context(|| format!("HAL Full retry {id} requires its original Firmware ELF"))?;
        let op = row.get::<_, Option<&str>>(3);
        let operation = exb2::requests(program, Sampling::FULL)
            .iter()
            .map(|(_, input, _)| exb2::operation(program, input))
            .find(|&expected| expected == op)
            .context("incompatible retry operation")?;
        ensure!(
            slots.insert((program, repeat, operation), *id).is_none(),
            "duplicate HAL Full retry slot for {program} repeat {repeat}"
        );
    }
    Ok(slots)
}

async fn run_selected(
    agent: &AgentClient,
    database: &Collection<'_>,
    targets: Vec<Target>,
    sampling: Sampling,
    retry_ids: &[Uuid],
) -> Result<()> {
    let retries = retry_slots(database, &targets, retry_ids).await?;
    let mut db = database.connect().await?;
    let mut loaded = String::new();
    let mut image = String::new();
    let mut order = 0;
    for target in targets {
        if !retry_ids.is_empty()
            && !retries
                .keys()
                .any(|(program, _, _)| target.programs.contains(program))
        {
            continue;
        }
        if image != target.firmware {
            let flash = agent
                .flash_fw_evidence(&target.firmware, target.expected_hash.as_deref())
                .await?;
            ensure!(
                flash["firmware_profile"] == target.firmware,
                "Agent flashed an unexpected firmware profile"
            );
            loaded = flash["firmware_sha256"]
                .as_str()
                .context("missing Firmware ELF digest")?
                .to_owned();
            ensure!(
                target
                    .expected_hash
                    .as_ref()
                    .is_none_or(|hash| hash == &loaded),
                "Agent flashed an unexpected Firmware ELF digest"
            );
            agent.get_init().await?;
            image = target.firmware;
        }
        run_mode(
            agent,
            &mut db,
            database,
            target.mode,
            &target.programs,
            &loaded,
            None,
            &mut order,
            sampling,
            if retry_ids.is_empty() {
                TrialPlan::Standalone
            } else {
                TrialPlan::Retry(&retries)
            },
        )
        .await?;
    }
    Ok(())
}

pub(super) async fn run_mode(
    agent: &AgentClient,
    db: &mut Client,
    database: &Collection<'_>,
    mode: Mode,
    programs: &[&'static str],
    firmware_hash: &str,
    medium_id: Option<Uuid>,
    order: &mut i32,
    sampling: exb2::Sampling,
    mut plan: TrialPlan<'_>,
) -> Result<()> {
    let profile = parse_sha256(firmware_hash)?;
    let mut failed = Vec::new();
    for &program in programs {
        let repeats = (1..=sampling.runs)
            .filter(|&repeat| plan.should_run(mode, program, repeat))
            .collect::<Vec<_>>();
        if repeats.is_empty() {
            continue;
        }
        let image: Option<PreparedDeployment> = match mode.deployment(program) {
            Some(name) => {
                let identity = plan
                    .medium_identity(mode, program, repeats[0])
                    .context("missing campaign EXB2 identity")?;
                let image = serde_json::from_value(identity["deployment"].clone())?;
                standalone::check_binding(mode, &mode.firmware(program), program, &name, &image)?;
                Some(image)
            }
            None => None,
        };
        for (n, input, expected) in exb2::requests(program, sampling) {
            let sample = Sample {
                mode,
                program,
                n,
                input,
                expected,
                profile,
                medium_id,
                sampling,
            };
            for repeat in repeats.iter().copied() {
                let retry_of = plan.retry_of(mode, program, repeat, sample.operation());
                if matches!(plan, TrialPlan::Retry(_)) && retry_of.is_none() {
                    continue;
                }
                let deployment = match (&image, &mut plan) {
                    (Some(image), TrialPlan::Campaign(_, device, actions)) => {
                        let boot = device.prepare(agent, image, Some(actions)).await?;
                        Some(ImageAttempt {
                            plan: None,
                            resumed_from_revision: None,
                            image,
                            boot,
                        })
                    }
                    _ => None,
                };
                let attempt = Attempt {
                    id: Uuid::new_v4(),
                    order: *order,
                    repeat,
                    config: Uuid::new_v4(),
                    retry_of,
                    medium_identity: plan.medium_identity(mode, program, repeat),
                    deployment,
                };
                *order += 1;
                let outcome = run_attempt(agent, db, database, &sample, &attempt).await?;
                let run_id = attempt.id;
                if !outcome.qualified {
                    failed.push(run_id);
                }
                if !outcome.clean {
                    match (&image, &mut plan) {
                        (Some(_), TrialPlan::Campaign(_, device, _)) => device.recover = true,
                        _ => bail!("EXB2 run_id={run_id} perf session needs recovery"),
                    }
                }
            }
        }
    }
    ensure!(failed.is_empty(), "failed EXB2 attempts: {failed:?}");
    Ok(())
}

fn parse_sha256(hex: &str) -> Result<[u8; 32]> {
    ensure!(
        hex.len() == 64 && hex.as_bytes().iter().all(u8::is_ascii_hexdigit),
        "invalid Firmware ELF digest"
    );
    let mut digest = [0; 32];
    for (index, byte) in digest.iter_mut().enumerate() {
        *byte = u8::from_str_radix(&hex[2 * index..][..2], 16)?;
    }
    Ok(digest)
}

struct Sample {
    mode: Mode,
    program: &'static str,
    n: u32,
    input: Vec<u8>,
    expected: Vec<u8>,
    profile: [u8; 32],
    medium_id: Option<Uuid>,
    sampling: Sampling,
}

impl Sample {
    fn operation(&self) -> Option<&'static str> {
        exb2::operation(self.program, &self.input)
    }

    fn phase(&self) -> &'static str {
        if self.medium_id.is_some() || self.sampling == Sampling::FULL {
            "formal"
        } else {
            "pilot"
        }
    }

    fn hal_build(&self) -> Option<Value> {
        (self.mode == Mode::Hal).then(|| {
            json!({
                "implementation": "native_rust",
                "firmware_profile": self.mode.firmware(self.program),
                "cargo_feature": self.program,
                "cargo_profile": "release",
                "opt_level": "s",
                "lto": "fat",
                "codegen_units": 1,
                "timing_boundary": "EXB2 execute entry through response publication",
            })
        })
    }
}

struct Attempt<'a> {
    id: Uuid,
    order: i32,
    repeat: i32,
    config: Uuid,
    retry_of: Option<Uuid>,
    medium_identity: Option<&'a Value>,
    deployment: Option<ImageAttempt<'a>>,
}

struct ImageAttempt<'a> {
    plan: Option<Uuid>,
    resumed_from_revision: Option<&'a str>,
    image: &'a PreparedDeployment,
    boot: u64,
}

struct AttemptOutcome {
    clean: bool,
    qualified: bool,
}

async fn run_attempt(
    agent: &AgentClient,
    db: &mut Client,
    database: &Collection<'_>,
    sample: &Sample,
    attempt: &Attempt<'_>,
) -> Result<AttemptOutcome> {
    if let Err(error) = start(db, attempt, sample).await {
        let state = protocol::run_status(database, attempt.id).await;
        println!(
            "XPOST_RESULT {}",
            result_event(
                attempt,
                sample,
                "blocked",
                &state,
                None,
                &json!([format!("{error:#}")])
            )
        );
        return Err(error);
    }
    let acquired = collect(
        agent,
        attempt.id,
        sample,
        attempt.deployment.as_ref().map(|item| item.boot),
    )
    .await;
    let evidence = validate(attempt.id, sample, &acquired);
    let status = evidence.status(sample.sampling);
    let mut terminal = finish(db, attempt, sample, &evidence).await;
    let mut event = result_event(
        attempt,
        sample,
        status,
        status,
        Some(&evidence),
        &evidence.issues,
    );
    if let Err(error) = &terminal {
        let initial_error = format!("{error:#}");
        let mut state = protocol::run_status(database, attempt.id).await;
        if state == "running"
            && let Ok(mut recovered) = database.connect().await
        {
            terminal = finish(&mut recovered, attempt, sample, &evidence).await;
            state = protocol::run_status(database, attempt.id).await;
            if state == status {
                *db = recovered;
            }
        }
        event["database_status"] = json!(state);
        event["write_error"] = json!(initial_error);
        if state != status {
            event["status"] = json!("write_failed");
            event["qualified"] = json!(false);
            let saved = preserve(attempt.id, sample, &evidence, &event);
            event["evidence"] = match saved {
                Ok(path) => json!(path),
                Err(save) => json!(format!("local export failed: {save:#}")),
            };
            println!("XPOST_RESULT {event}");
            terminal.with_context(|| format!("persist EXB2 run_id={}", attempt.id))?;
            bail!("unconfirmed EXB2 database status for {}", attempt.id);
        }
    }
    println!("XPOST_RESULT {event}");
    Ok(AttemptOutcome {
        clean: acquired.session_released,
        qualified: status == "complete",
    })
}

#[derive(Default)]
struct Acquired {
    batches: Vec<Result<ExecBatch>>,
    batch_request_ns: Vec<u64>,
    session_request_ns: BTreeMap<&'static str, u64>,
    counters: Option<Vec<u8>>,
    boundaries: Option<(u32, u64, u64, u64)>,
    session_released: bool,
    issues: Vec<String>,
}

async fn collect(
    agent: &AgentClient,
    run: Uuid,
    sample: &Sample,
    expected_boot: Option<u64>,
) -> Acquired {
    let mut acquired = Acquired::default();
    let result: Result<()> = async {
        let mut session_time = Instant::now();
        let (epoch, boot) = agent
            .perf_prepare(run, &protocol::hex(&sample.profile), "metrics")
            .await
            .context("Metrics prepare")?;
        acquired
            .session_request_ns
            .insert("prepare", session_time.elapsed().as_nanos() as u64);
        ensure!(
            expected_boot.is_none_or(|expected| boot == expected),
            "Metrics prepare boot {boot} differs from the confirmed EXB2 deployment"
        );
        session_time = Instant::now();
        let arm = agent.perf_arm(epoch).await.context("Metrics arm")?;
        acquired
            .session_request_ns
            .insert("arm", session_time.elapsed().as_nanos() as u64);
        let input = protocol::hex(&sample.input);
        for _ in 0..sample.sampling.samples {
            let request_time = Instant::now();
            let result = agent.exb2(&input).await;
            acquired
                .batch_request_ns
                .push(request_time.elapsed().as_nanos() as u64);
            let interrupted = result.is_err();
            acquired.batches.push(result);
            if interrupted {
                // A reply without a request ID can arrive after its deadline.
                // A reset must restore the stream before another command.
                return Ok(());
            }
        }
        session_time = Instant::now();
        let frozen = agent.perf_freeze(epoch).await.context("Metrics freeze")?;
        acquired
            .session_request_ns
            .insert("freeze", session_time.elapsed().as_nanos() as u64);
        acquired.boundaries = Some((epoch, boot, arm, frozen.tick));
        if frozen.flags != 0 {
            acquired
                .issues
                .push(format!("Metrics firmware flags: {}", frozen.flags));
        }
        session_time = Instant::now();
        acquired.counters = Some(
            agent
                .perf_read(epoch, frozen)
                .await
                .context("Metrics read")?,
        );
        acquired
            .session_request_ns
            .insert("read", session_time.elapsed().as_nanos() as u64);
        session_time = Instant::now();
        let release = agent.perf_release(epoch).await;
        acquired
            .session_request_ns
            .insert("release", session_time.elapsed().as_nanos() as u64);
        release.context("Metrics release")?;
        acquired.session_released = true;
        Ok(())
    }
    .await;
    if let Err(error) = result {
        acquired.issues.push(format!("Metrics session: {error:#}"));
    }
    acquired
}

fn validate<'a>(run: Uuid, sample: &Sample, acquired: &'a Acquired) -> Completed<'a> {
    let mut issues = acquired.issues.clone();
    let counters = acquired.counters.as_deref();
    let pair = counters.and_then(|bytes| {
        let validated = metrics::decode(bytes).and_then(|pair| {
            let (epoch, boot, arm, freeze) = acquired
                .boundaries
                .context("Metrics has no session boundaries")?;
            pair.require(run, epoch, boot, &sample.profile, arm)?;
            ensure!(
                pair.final_.tick == freeze,
                "Metrics freeze tick differs from export"
            );
            ensure!(
                pair.baseline.hz == 1_000_000 && pair.baseline.bits == 64,
                "invalid EXB2 Metrics clock"
            );
            Ok(pair)
        });
        match validated {
            Ok(pair) => Some(pair),
            Err(error) => {
                issues.push(format!("{error:#}"));
                None
            }
        }
    });
    if let Some(pair) = &pair
        && !all_pass(pair, sample.sampling.samples as u64)
    {
        issues.push(format!(
            "EXB2 Metrics does not show exactly {} successful invocation(s)",
            sample.sampling.samples
        ));
    }
    // The run-wide totals must account for all sequential requests with zero faults.
    // If they disagree, a reply alone cannot establish counter attribution.
    let metrics_ok = pair.is_some() && issues.is_empty();
    let boot = pair.as_ref().map(|pair| pair.baseline.boot).or_else(|| {
        acquired
            .batches
            .iter()
            .filter_map(|result| result.as_ref().ok())
            .map(|reply| u64::from(reply.boot_id))
            .find(|boot| *boot != 0)
    });
    let mut previous_end = None;
    let mut batches = Vec::with_capacity(acquired.batches.len());
    for (index, result) in acquired.batches.iter().enumerate() {
        let mut batch = Batch::default();
        match result {
            Ok(reply) => {
                batch.reply = Some(reply);
                batch.result_ok = verified(sample, reply);
                batch.recordable = boot == Some(u64::from(reply.boot_id))
                    && reply.output.len() == BUF
                    && reply.begin_tick <= reply.end_tick
                    && field(reply, 40) <= ROUNDS;
                if !batch.result_ok {
                    issues.push(format!(
                        "EXB2 batch {index}: return, clock, or complete output mismatched"
                    ));
                }
                if let Some(pair) = &pair {
                    let in_window = u64::from(reply.boot_id) == pair.baseline.boot
                        && pair.baseline.tick <= reply.begin_tick
                        && reply.begin_tick <= reply.end_tick
                        && reply.end_tick <= pair.final_.tick
                        && previous_end.is_none_or(|end| end <= reply.begin_tick);
                    if in_window {
                        previous_end = Some(reply.end_tick);
                    } else {
                        issues.push(format!("EXB2 batch {index}: invocation is outside its ordered Metrics clock window"));
                    }
                    batch.qualified = metrics_ok && in_window && batch.result_ok;
                }
            }
            Err(error) => issues.push(format!("EXB2 batch {index}: {error:#}")),
        }
        batches.push(batch);
    }
    Completed {
        batches,
        batch_request_ns: &acquired.batch_request_ns,
        session_request_ns: &acquired.session_request_ns,
        boot,
        counters,
        pair,
        issues: json!(issues),
    }
}

fn result_event(
    attempt: &Attempt<'_>,
    sample: &Sample,
    status: &str,
    database_status: &str,
    evidence: Option<&Completed<'_>>,
    issues: &Value,
) -> Value {
    let (completed, valid) = evidence.map_or((0, 0), Completed::counts);
    let batches = evidence.map_or(&[][..], |evidence| &evidence.batches);
    let single = if sample.sampling.samples == 1 {
        batches.first().and_then(|batch| batch.reply)
    } else {
        None
    };
    let batch_us = if sample.sampling.samples == 1 {
        json!(single.and_then(|reply| reply.end_tick.checked_sub(reply.begin_tick)))
    } else if valid > 0 {
        let total: u128 = batches
            .iter()
            .filter(|batch| batch.qualified)
            .filter_map(|batch| batch.reply)
            .map(|reply| u128::from(reply.end_tick - reply.begin_tick))
            .sum();
        json!(total as f64 / f64::from(valid))
    } else {
        Value::Null
    };
    let us_per_round = if status == "complete" {
        batch_us.as_f64().map(|us| us / f64::from(ROUNDS))
    } else {
        None
    };
    let mut event = json!({ "run_id": attempt.id.to_string(), "experiment": "exec_bench", "mode": sample.mode.as_str(),
        "variant": "metrics", "phase": sample.phase(), "medium_id": sample.medium_id, "stage": sample.medium_id.map(|_| crate::config::MediumStage::for_mode(sample.mode.as_str())), "retry_of": attempt.retry_of, "input": { "program": sample.program, "n": sample.n, "batch_count": ROUNDS, "seed": SEED },
        "repeat": attempt.repeat, "status": status, "database_status": database_status, "issues": issues,
        "sampling": sample.sampling.name(),
        "firmware_sha256": protocol::hex(&sample.profile), "hal_build": sample.hal_build(),
        "batch_us": batch_us, "us_per_round": us_per_round, "execution_return": single.map(|reply| reply.execution_return),
        "batches_expected": sample.sampling.samples, "batches_completed": completed,
        "valid_batches": valid, "qualified": status == "complete",
    });
    if let Some(op) = sample.operation() {
        event["input"]["map_operation"] = json!(op);
    }
    if let Some(item) = &attempt.deployment {
        event["exb2_plan_id"] = json!(item.plan);
        if let Some(revision) = item.resumed_from_revision {
            event["exb2_resume_from_revision"] = json!(revision);
        }
        event["deployment"] = json!(item.image);
        event["deployment_boot"] = json!(item.boot);
    }
    event
}

fn preserve(run: Uuid, sample: &Sample, evidence: &Completed<'_>, event: &Value) -> Result<String> {
    use std::fs;
    let path = std::env::temp_dir().join(format!("xpost-exb2-{run}"));
    fs::create_dir(&path)?;
    fs::write(path.join("input.bin"), &sample.input)?;
    fs::write(path.join("expected.bin"), &sample.expected)?;
    fs::write(
        path.join("transport.json"),
        serde_json::to_vec(&transport_timing(evidence))?,
    )?;
    let mut manifest = Vec::new();
    for (index, batch) in evidence.batches.iter().enumerate() {
        if let Some(reply) = batch.reply {
            let name = if sample.sampling.samples == 1 {
                "actual.bin".into()
            } else {
                format!("actual-{index}.bin")
            };
            fs::write(path.join(&name), &reply.output)?;
            let mut entry = reply_facts(index, reply);
            entry["actual_path"] = json!(name);
            entry["qualified"] = json!(batch.qualified);
            manifest.push(entry);
        }
    }
    fs::write(
        path.join("batches.json"),
        serde_json::to_vec_pretty(&manifest)?,
    )?;
    if let Some(counters) = evidence.counters {
        fs::write(path.join("metrics.bin"), counters)?;
    }
    fs::write(path.join("attempt.json"), serde_json::to_vec_pretty(event)?)?;
    Ok(path.display().to_string())
}

fn all_pass(pair: &metrics::Pair<'_>, count: u64) -> bool {
    [
        ("exec_batch_invocations", count),
        ("exec_batch_action_pass", count),
        ("exec_batch_action_aborted", 0),
        ("exec_batch_action_drop", 0),
        ("exec_batch_action_tx", 0),
    ]
    .into_iter()
    .all(|(name, expected)| pair.delta(name) == Some(expected))
}

fn verified(sample: &Sample, reply: &ExecBatch) -> bool {
    let expected_action = if sample.mode == Mode::Hal { 0 } else { 2 };
    reply.boot_id != 0
        && reply.begin_tick <= reply.end_tick
        && reply.execution_return == expected_action
        && reply.output == sample.expected
}

async fn start(db: &mut Client, attempt: &Attempt<'_>, sample: &Sample) -> Result<()> {
    let mode = sample.mode.as_str();
    let condition = Uuid::new_v4();
    let config = attempt.config;
    let tx = db.transaction().await?;
    let mut parameters = json!({ "workload": sample.program, "n": sample.n, "batch_count": ROUNDS, "seed": SEED, "medium_id": sample.medium_id, "stage": sample.medium_id.map(|_| crate::config::MediumStage::for_mode(mode)), "medium_identity": attempt.medium_identity, "retry_of": attempt.retry_of });
    if let Some(op) = sample.operation() {
        parameters["map_operation"] = json!(op);
    }
    parameters["sampling"] = json!(sample.sampling.name());
    if let Some(build) = sample.hal_build() {
        parameters["hal_build"] = build;
    }
    if let Some(item) = &attempt.deployment {
        parameters["exb2_plan_id"] = json!(item.plan);
        if let Some(revision) = item.resumed_from_revision {
            parameters["exb2_resume_from_revision"] = json!(revision);
        }
        parameters["deployment"] = json!(item.image);
        parameters["deployment_boot"] = json!(item.boot);
        parameters["timing_boundary"] = json!("engine call entry through engine return");
    }
    tx.execute("INSERT INTO release.bench_condition(condition_id,experiment,protocol_version,parameters,planned_modes) VALUES($1,'exec_bench','1',$2,ARRAY[$3]::text[])", &[&condition,&parameters,&mode]).await?;
    let request = protocol::create_artifact(
        &tx,
        "exb2_input",
        &sample.input,
        "application/octet-stream",
        None,
    )
    .await?;
    let expected = protocol::create_artifact(
        &tx,
        "exb2_expected",
        &sample.expected,
        "application/octet-stream",
        None,
    )
    .await?;
    let digest = protocol::hex(&sample.profile);
    tx.execute(&format!("INSERT INTO release.{mode}_exec_bench_config(config_id,condition_id,instrumentation,profile_hash,workload,work_param,batch_count,samples_per_run,input_bytes,input_protocol,wifi_enabled,fixture_artifact_id) VALUES($1,$2,'counter_only',$3,$4,$5,$6,$7,8258,'EXB2',false,$8)"), &[&config,&condition,&digest,&sample.program,&(sample.n as i32),&i64::from(ROUNDS),&sample.sampling.samples,&request]).await?;
    let libbpf_commit = (sample.mode != Mode::Hal).then_some(RELEASE_COMMIT);
    tx.execute("INSERT INTO release.bench_run(run_id,condition_id,config_id,mode,experiment,variant,phase,repeat_no,seed,plan_order,status,run_uuid,libbpf_commit,xpost_commit) VALUES($1,$2,$3,$4,'exec_bench','metrics',$5,$6,$7::text::release.bench_u64,$8,'running',$1,$9,$10)", &[&attempt.id,&condition,&config,&mode,&sample.phase(),&attempt.repeat,&SEED.to_string(),&attempt.order,&libbpf_commit,&super::medium::revision()]).await?;
    protocol::link_artifact(&tx, attempt.id, "exb2_input", request).await?;
    protocol::link_artifact(&tx, attempt.id, "exb2_expected", expected).await?;
    tx.commit().await?;
    Ok(())
}

#[derive(Default)]
struct Batch<'a> {
    reply: Option<&'a ExecBatch>,
    recordable: bool,
    result_ok: bool,
    qualified: bool,
}

struct Completed<'a> {
    batches: Vec<Batch<'a>>,
    batch_request_ns: &'a [u64],
    session_request_ns: &'a BTreeMap<&'static str, u64>,
    boot: Option<u64>,
    counters: Option<&'a [u8]>,
    pair: Option<metrics::Pair<'a>>,
    issues: Value,
}

impl Completed<'_> {
    fn counts(&self) -> (i32, i32) {
        let completed = self.batches.iter().filter(|batch| batch.recordable).count();
        let valid = self.batches.iter().filter(|batch| batch.qualified).count();
        (completed as i32, valid as i32)
    }

    fn status(&self, sampling: Sampling) -> &'static str {
        if self.counts().1 == sampling.samples {
            "complete"
        } else {
            "failed"
        }
    }
}

fn field(reply: &ExecBatch, offset: usize) -> u32 {
    u32::from_le_bytes(reply.output[offset..offset + 4].try_into().unwrap())
}

fn transport_timing(evidence: &Completed<'_>) -> Value {
    json!({
        "clock": "TR3000 monotonic",
        "batch_request_ns": evidence.batch_request_ns,
        "session_request_ns": evidence.session_request_ns,
    })
}

fn reply_facts(index: usize, reply: &ExecBatch) -> Value {
    json!({ "sample_index": index, "boot_id": reply.boot_id, "begin_tick": reply.begin_tick,
        "end_tick": reply.end_tick, "execution_return": reply.execution_return })
}

async fn finish(
    db: &mut Client,
    attempt: &Attempt<'_>,
    sample: &Sample,
    evidence: &Completed<'_>,
) -> Result<()> {
    let mode = sample.mode.as_str();
    let tx = db.transaction().await?;
    let (completed, valid) = evidence.counts();
    let status = evidence.status(sample.sampling);
    let qualified = status == "complete";
    let boot = evidence.boot.map(|boot| boot.to_string());
    let n = tx.execute("UPDATE release.bench_run SET status=$2,boot_id=$3::text::release.bench_u64,issues=$4 WHERE run_id=$1 AND status='running'",
        &[&attempt.id,&status,&boot,&evidence.issues]).await?;
    ensure!(n == 1, "EXB2 attempt has no running row");
    if !evidence.batch_request_ns.is_empty() || !evidence.session_request_ns.is_empty() {
        let bytes = serde_json::to_vec(&transport_timing(evidence))?;
        protocol::artifact(&tx, attempt.id, "exb2_transport_timing", &bytes).await?;
    }
    let snapshots = match &evidence.pair {
        Some(pair) => Some(pair.write(&tx, mode).await?),
        None => None,
    };
    if let Some(raw) = evidence.counters {
        protocol::artifact(&tx, attempt.id, "metrics_wire", raw).await?;
    }
    if snapshots.is_none() && completed > 0 {
        tx.execute("INSERT INTO release.bench_clock(run_id,clock_id,domain,tick_hz,tick_bits,boot_id,precision_description) VALUES($1,'dut','dut',1000000,64,$2::text::release.bench_u64,'ESP HAL microseconds since boot')", &[&attempt.id,&boot]).await?;
    }
    let insert_batch = tx.prepare(&format!("INSERT INTO release.{mode}_exec_batch(run_id,sample_index,clock_id,begin_tick,end_tick,batch_count,completed_iterations,seed,input_bytes,expected_bytes,actual_bytes,execution_return,status,result,digest,result_ok,qualified) VALUES($1,$2,'dut',$3::text::release.bench_u64,$4::text::release.bench_u64,$5,$6,$7::text::release.bench_u64,$8,$9,$10,$11,$12,$13::text::release.bench_u64,$14,$15,$16)")).await?;
    let mut unrecorded = Vec::new();
    for (index, batch) in evidence.batches.iter().enumerate() {
        let Some(reply) = batch.reply else { continue };
        if sample.sampling.samples == 1 || !batch.recordable {
            let role = if sample.sampling.samples == 1 {
                "exb2_actual".into()
            } else {
                format!("exb2_actual_{index}")
            };
            protocol::artifact(&tx, attempt.id, &role, &reply.output).await?;
            if !batch.recordable {
                let mut facts = reply_facts(index, reply);
                facts["actual_role"] = json!(role);
                unrecorded.push(facts);
            }
        }
        if batch.recordable {
            let result = (u64::from(field(reply, 48)) << 32) | u64::from(field(reply, 44));
            tx.execute(
                &insert_batch,
                &[
                    &attempt.id,
                    &(index as i32),
                    &reply.begin_tick.to_string(),
                    &reply.end_tick.to_string(),
                    &i64::from(ROUNDS),
                    &i64::from(field(reply, 40)),
                    &SEED.to_string(),
                    &sample.input,
                    &sample.expected,
                    &reply.output,
                    &i64::from(reply.execution_return),
                    &i64::from(field(reply, 36)),
                    &result.to_string(),
                    &i64::from(field(reply, 52)),
                    &batch.result_ok,
                    &batch.qualified,
                ],
            )
            .await?;
        }
    }
    if !unrecorded.is_empty() {
        let bytes = serde_json::to_vec(&unrecorded)?;
        protocol::artifact(&tx, attempt.id, "exb2_unrecorded_replies", &bytes).await?;
    }

    let analysis = Uuid::new_v4();
    let source_digest = protocol::digest(
        evidence
            .counters
            .or_else(|| {
                evidence
                    .batches
                    .iter()
                    .find_map(|batch| batch.reply.map(|reply| reply.output.as_slice()))
            })
            .unwrap_or(&sample.input),
    );
    tx.execute("INSERT INTO release.bench_analysis(analysis_id,run_id,algorithm_version,source_digest,qualified,issues) VALUES($1,$2,$6,$3,$4,$5)",
        &[&analysis,&attempt.id,&source_digest,&qualified,&evidence.issues,&exb2::ANALYSIS_VERSION]).await?;
    let baseline = snapshots.map(|(start, _)| start);
    let final_ = snapshots.map(|(_, end)| end);
    tx.execute(&format!("INSERT INTO release.{mode}_exec_bench_metrics_data(run_id,config_id,baseline_snapshot_id,final_snapshot_id,analysis_id,qualified,issues,batches_expected,batches_completed,valid_batches) VALUES($1,$2,$3,$4,$5,$6,$7,$8,$9,$10)"),
        &[&attempt.id,&attempt.config,&baseline,&final_,&analysis,&qualified,&evidence.issues,&sample.sampling.samples,&completed,&valid]).await?;
    tx.commit().await?;
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn standalone_full_accepts_separate_hal_and_xpost_plans() -> Result<()> {
        let medium: ExecBenchConfig = toml::from_str("modes = ['hal', 'aot']")?;
        let full: ExecBenchConfig = toml::from_str("modes = ['hal']\nsampling = 'full'")?;
        assert!(standalone_sampling(&medium)? == Sampling::MEDIUM);
        assert!(standalone_sampling(&full)? == Sampling::FULL);
        assert_eq!(standalone_targets(&full)?.len(), 8);
        let portable: ExecBenchConfig =
            toml::from_str("modes = ['aot', 'jit', 'rbpf']\nsampling = 'full'")?;
        assert_eq!(standalone_sampling(&portable)?.samples, 100);
        let portable = standalone_targets(&portable)?;
        assert_eq!(
            portable
                .iter()
                .map(|target| target.programs.len())
                .sum::<usize>(),
            24
        );
        assert_eq!(
            fixture_sample(Mode::Hal, standalone_sampling(&medium)?).phase(),
            "pilot"
        );
        assert_eq!(
            fixture_sample(Mode::Hal, standalone_sampling(&full)?).phase(),
            "formal"
        );
        let mixed: ExecBenchConfig = toml::from_str("modes = ['hal', 'aot']\nsampling = 'full'")?;
        assert!(standalone_sampling(&mixed).is_err());
        let subset: ExecBenchConfig =
            toml::from_str("modes = ['hal']\nsampling = 'full'\nworkloads = ['copy']")?;
        assert!(standalone_sampling(&subset).is_err());
        Ok(())
    }

    #[test]
    fn standalone_retry_selects_only_the_failed_slot_and_keeps_its_parent() {
        let failed = Uuid::new_v4();
        let slots = RetrySlots::from([(("copy", 3, None), failed)]);
        let plan = TrialPlan::Retry(&slots);
        assert_eq!(
            (1..=Sampling::FULL.runs)
                .filter(|&repeat| plan.should_run(Mode::Hal, "copy", repeat))
                .collect::<Vec<_>>(),
            [3]
        );
        assert!(!plan.should_run(Mode::Hal, "noop", 3));
        assert_eq!(plan.retry_of(Mode::Hal, "copy", 3, None), Some(failed));
    }

    #[test]
    fn retries_distinguish_the_same_map_and_repeat() {
        let id = Uuid::new_v4();
        let retries = RetrySlots::from([(("map_array", 1, Some("write")), id)]);
        let plan = TrialPlan::Retry(&retries);
        assert_eq!(plan.retry_of(Mode::Hal, "map_array", 1, Some("read")), None);
        assert_eq!(
            plan.retry_of(Mode::Hal, "map_array", 1, Some("write")),
            Some(id)
        );
    }

    #[test]
    fn map_plans_are_explicit_and_keep_separate_hal_binaries() -> Result<()> {
        let mut config: ExecBenchConfig = toml::from_str(
            "modes = ['hal']\nsampling = 'full'\nworkloads = ['map_array', 'map_hash']",
        )?;
        assert!(standalone_sampling(&config)? == Sampling::FULL);
        let hal = standalone_targets(&config)?;
        assert_eq!(hal.len(), 2);
        assert_eq!(hal[0].firmware, "exec-bench-hal-map_array");
        assert_eq!(hal[1].programs, ["map_hash"]);
        config.modes = vec!["aot".into(), "jit".into(), "rbpf".into()];
        let targets = standalone_targets(&config)?;
        assert_eq!(targets.len(), 3);
        assert!(targets.iter().all(|t| t.programs == exb2::MAP_PROGRAMS));
        Ok(())
    }

    #[test]
    fn standalone_selects_matmul_for_every_mode() -> Result<()> {
        let mut config = ExecBenchConfig {
            workloads: vec!["matmul".into()],
            ..ExecBenchConfig::default()
        };
        let targets = standalone_targets(&config)?;
        assert_eq!(targets.len(), 4);
        assert!(
            targets
                .iter()
                .any(|target| target.firmware == "exec-bench-hal-matmul")
        );
        assert!(targets.iter().all(|target| target.programs == ["matmul"]));
        config.modes.remove(0);
        assert_eq!(standalone_targets(&config)?.len(), 3);
        Ok(())
    }

    #[test]
    fn full_run_qualifies_batches_individually_under_exact_perf_totals() {
        let sample = fixture_sample(Mode::Hal, Sampling::FULL);
        let run = Uuid::new_v4();
        let mut acquired = fixture_acquisition(run, &sample, 100);
        acquired.batches[51].as_mut().unwrap().output[BUF - 1] ^= 1;
        acquired.batches[70].as_mut().unwrap().output.pop();
        let evidence = validate(run, &sample, &acquired);
        assert_eq!(evidence.counts(), (99, 98));
        assert_eq!(evidence.status(sample.sampling), "failed");
        assert!(!evidence.batches[51].qualified);
        assert!(evidence.batches[81].qualified);

        let acquired = fixture_acquisition(run, &sample, 101);
        assert_eq!(validate(run, &sample, &acquired).counts(), (100, 0));
    }

    #[tokio::test]
    async fn an_unknown_invoke_or_readback_stops_the_run_at_that_batch() {
        for issue in [
            "EXB2 invocation outcome unknown: timeout",
            "read EXB2 result at offset 527 after invoke: timeout",
        ] {
            let sample = fixture_sample(Mode::Aot, Sampling::FULL);
            let run = Uuid::new_v4();
            let (agent, server) = scripted_agent(vec![
                (
                    "/v1/perf/prepare",
                    json!({"ok":true,"message":"OK perf prepare epoch=3 boot_id=11"}),
                ),
                (
                    "/v1/perf/arm",
                    json!({"ok":true,"message":"OK perf arm tick=100"}),
                ),
                ("/v1/exec/batch", json!({"ok":false,"message":issue})),
            ])
            .await;
            let acquired = collect(&agent, run, &sample, Some(11)).await;
            assert_eq!(acquired.batches.len(), 1);
            assert!(!acquired.session_released && acquired.counters.is_none());
            let result = validate(run, &sample, &acquired);
            assert_eq!(result.status(sample.sampling), "failed");
            assert!(result.issues[0].as_str().unwrap().contains(issue));
            server.await.unwrap();
        }
    }

    #[tokio::test]
    async fn a_lost_release_ack_keeps_frozen_evidence_and_requires_recovery() {
        use base64::{Engine, engine::general_purpose::STANDARD};
        let sample = fixture_sample(Mode::Jit, Sampling::MEDIUM);
        let run = Uuid::new_v4();
        let counters = fixture_acquisition(run, &sample, 1).counters.unwrap();
        let digest = counters.iter().fold(0x811c9dc5_u32, |hash, byte| {
            (hash ^ u32::from(*byte)).wrapping_mul(0x01000193)
        });
        let (agent, server) = scripted_agent(vec![
            (
                "/v1/perf/prepare",
                json!({"ok":true,"message":"OK perf prepare epoch=3 boot_id=11"}),
            ),
            (
                "/v1/perf/arm",
                json!({"ok":true,"message":"OK perf arm tick=100"}),
            ),
            (
                "/v1/exec/batch",
                json!({"ok":true,"result":{
                    "boot_id":11,"begin_tick":110,"end_tick":125,"execution_return":2,
                    "output":STANDARD.encode(&sample.expected)
                }}),
            ),
            (
                "/v1/perf/freeze",
                json!({"ok":true,"message":format!(
                    "OK perf freeze tick=130 flags=0 len={} digest={digest}",counters.len()
                )}),
            ),
            (
                "/v1/perf/read",
                json!({"ok":true,"message":format!(
                    "OK perf read total={} digest={digest} n={} b64={}",
                    counters.len(),counters.len(),STANDARD.encode(&counters)
                )}),
            ),
            (
                "/v1/perf/release",
                json!({"ok":false,"message":"release ACK timed out"}),
            ),
        ])
        .await;
        let acquired = collect(&agent, run, &sample, Some(11)).await;
        assert!(!acquired.session_released);
        assert_eq!(acquired.counters.as_deref(), Some(counters.as_slice()));
        let result = validate(run, &sample, &acquired);
        assert_eq!(result.counts(), (1, 0));
        assert!(
            result.issues[0]
                .as_str()
                .unwrap()
                .contains("release ACK timed out")
        );
        server.await.unwrap();
    }

    pub(super) async fn scripted_agent(
        responses: Vec<(&'static str, Value)>,
    ) -> (AgentClient, tokio::task::JoinHandle<()>) {
        use tokio::io::{AsyncBufReadExt, AsyncReadExt, AsyncWriteExt, BufReader};
        use tokio::net::TcpListener;
        let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
        let agent = AgentClient::new(listener.local_addr().unwrap().to_string());
        let server = tokio::spawn(async move {
            for (path, reply) in responses {
                let (socket, _) = listener.accept().await.unwrap();
                let mut socket = BufReader::new(socket);
                let mut line = String::new();
                socket.read_line(&mut line).await.unwrap();
                let request = if path.starts_with("GET ") {
                    path.to_owned()
                } else {
                    format!("POST {path}")
                };
                assert_eq!(line, format!("{request} HTTP/1.1\r\n"));
                let mut len = 0;
                loop {
                    line.clear();
                    assert!(socket.read_line(&mut line).await.unwrap() > 0);
                    if line == "\r\n" {
                        break;
                    }
                    if let Some(value) = line.strip_prefix("content-length: ") {
                        len = value.trim().parse().unwrap();
                    }
                }
                socket.read_exact(&mut vec![0; len]).await.unwrap();
                let reply = reply.to_string();
                let header = format!(
                    "HTTP/1.1 200 OK\r\nContent-Type: application/json\r\nContent-Length: {}\r\nConnection: close\r\n\r\n",
                    reply.len()
                );
                socket.get_mut().write_all(header.as_bytes()).await.unwrap();
                socket.get_mut().write_all(reply.as_bytes()).await.unwrap();
            }
        });
        (agent, server)
    }

    #[tokio::test]
    #[ignore = "requires a disposable protocol database XPOST_CASE_TEST_DB_FILE"]
    async fn exb2_attempt_roundtrips_in_all_four_protocol_schemas() -> Result<()> {
        let settings = Database::load_fixture()?;
        let database = settings.resume().await?;
        let mut client = database.connect().await?;
        for mode in [Mode::Hal, Mode::Aot, Mode::Jit, Mode::Rbpf] {
            for sampling in [Sampling::MEDIUM, Sampling::FULL] {
                roundtrip(
                    &database,
                    &mut client,
                    fixture_sample(mode, sampling),
                    false,
                )
                .await?;
            }
        }
        let sample = fixture_sample(Mode::Hal, Sampling::FULL);
        roundtrip(&database, &mut client, sample, true).await?;
        for mode in [Mode::Hal, Mode::Aot, Mode::Jit, Mode::Rbpf] {
            let mut matmul = fixture_sample(mode, Sampling::MEDIUM);
            matmul.program = "matmul";
            (matmul.n, matmul.input, matmul.expected) = exb2::request(exb2::task(matmul.program));
            roundtrip(&database, &mut client, matmul, false).await?;
        }
        finish_rolls_back_on_constraint_failure(&database, &mut client).await?;
        Ok(())
    }

    #[tokio::test]
    #[ignore = "requires an empty release schema in the disposable exb2_upgrade_fixture database"]
    async fn upgrades_the_three_seven_workload_checks_without_losing_history() -> Result<()> {
        let settings = Database::load_fixture()?;
        let mut client = settings.connect().await?;
        let name: String = client
            .query_one("SELECT current_database()::text", &[])
            .await?
            .get(0);
        ensure!(
            name.starts_with("exb2_upgrade_fixture"),
            "use the disposable EXB2 upgrade fixture"
        );
        let initialized = settings.prepare_append_only().await?;
        drop(initialized);

        let mut originals = Vec::new();
        for mode in [Mode::Aot, Mode::Jit, Mode::Rbpf] {
            let table = format!("release.{}_exec_bench_config", mode.as_str());
            let constraint = format!("{}_exec_bench_config_workload_check", mode.as_str());
            client
                .batch_execute(&format!(
                    "ALTER TABLE {table} DROP CONSTRAINT {constraint},
                 ADD CONSTRAINT {constraint} CHECK (workload IN
                    ('noop','prime','log2','copy','fletcher32','bsort','strcmp'))"
                ))
                .await?;
            let oid: u32 = client
                .query_one("SELECT to_regclass($1)::oid", &[&table])
                .await?
                .get(0);
            let mut ids = Vec::new();
            for program in &exb2::PROGRAMS[..7] {
                let mut sample = fixture_sample(mode, Sampling::MEDIUM);
                sample.program = program;
                (sample.n, sample.input, sample.expected) = exb2::request(exb2::task(program));
                let attempt = Attempt {
                    id: Uuid::new_v4(),
                    order: 0,
                    repeat: 1,
                    config: Uuid::new_v4(),
                    retry_of: None,
                    medium_identity: None,
                    deployment: None,
                };
                start(&mut client, &attempt, &sample).await?;
                ids.push(attempt.config);
            }
            originals.push((mode, table, oid, ids));
        }

        // Read-only preflight must recognize the old allowlist without changing it.
        drop(settings.preflight().await?);
        assert!(settings.resume().await.is_err());
        client
            .batch_execute(
                "CREATE FUNCTION release.fixture_reject_jit_alter() RETURNS event_trigger
             LANGUAGE plpgsql AS $$
             BEGIN
                IF EXISTS (SELECT FROM pg_event_trigger_ddl_commands()
                           WHERE command_tag='ALTER TABLE'
                             AND object_identity='release.jit_exec_bench_config') THEN
                    RAISE EXCEPTION 'fixture rejects JIT constraint change';
                END IF;
             END $$;
             CREATE EVENT TRIGGER fixture_reject_jit_alter ON ddl_command_end
               EXECUTE FUNCTION release.fixture_reject_jit_alter()",
            )
            .await?;
        assert!(settings.prepare_append_only().await.is_err());
        let definition: String = client
            .query_one(
                "SELECT pg_get_constraintdef(oid) FROM pg_constraint
             WHERE conrelid='release.aot_exec_bench_config'::regclass
               AND conname='aot_exec_bench_config_workload_check'",
                &[],
            )
            .await?
            .get(0);
        assert!(!definition.contains("matmul"), "failed upgrade changed AOT");
        client
            .batch_execute("ALTER EVENT TRIGGER fixture_reject_jit_alter DISABLE")
            .await?;
        for _ in 0..2 {
            drop(settings.prepare_append_only().await?);
        }
        let database = settings.resume().await?;
        for (mode, table, oid, ids) in originals {
            let row = client
                .query_one(
                    &format!(
                        "SELECT to_regclass($1)::oid, count(*) FROM {table} WHERE config_id=ANY($2)"
                    ),
                    &[&table, &ids],
                )
                .await?;
            assert_eq!(row.get::<_, u32>(0), oid);
            assert_eq!(row.get::<_, i64>(1), 7);
            let mut sample = fixture_sample(mode, Sampling::MEDIUM);
            sample.program = "matmul";
            (sample.n, sample.input, sample.expected) = exb2::request(exb2::task(sample.program));
            roundtrip(&database, &mut client, sample, false).await?;
            let mut unknown = fixture_sample(mode, Sampling::MEDIUM);
            unknown.program = "unknown";
            let attempt = Attempt {
                id: Uuid::new_v4(),
                order: 0,
                repeat: 1,
                config: Uuid::new_v4(),
                retry_of: None,
                medium_identity: None,
                deployment: None,
            };
            let error = start(&mut client, &attempt, &unknown).await.unwrap_err();
            let database_error = error
                .downcast_ref::<tokio_postgres::Error>()
                .and_then(tokio_postgres::Error::as_db_error)
                .unwrap();
            assert_eq!(
                database_error.code(),
                &tokio_postgres::error::SqlState::CHECK_VIOLATION
            );
            assert!(
                database_error
                    .constraint()
                    .is_some_and(|name| name.ends_with("_workload_check"))
            );
        }
        Ok(())
    }

    #[tokio::test]
    #[ignore = "requires a fresh disposable release schema in XPOST_CASE_TEST_DB_FILE"]
    async fn full_collection_creates_empty_schema_and_preserves_incompatible_tables() -> Result<()>
    {
        let settings = Database::load_fixture()?;
        let client = settings.connect().await?;
        let name: String = client
            .query_one("SELECT current_database()::text", &[])
            .await?
            .get(0);
        anyhow::ensure!(
            name.starts_with("exb2_full_fixture"),
            "use a disposable database named exb2_full_fixture"
        );
        let fresh = settings.prepare_append_only().await?;
        let mut writer = fresh.connect().await?;
        let original = Attempt {
            id: Uuid::new_v4(),
            order: 0,
            repeat: 1,
            config: Uuid::new_v4(),
            retry_of: None,
            medium_identity: None,
            deployment: None,
        };
        start(
            &mut writer,
            &original,
            &fixture_sample(Mode::Hal, Sampling::FULL),
        )
        .await?;
        drop(writer);
        drop(fresh);
        let compatible = settings.prepare_append_only().await?;
        drop(compatible);

        // Keep the old noop row valid while introducing an incompatible allowlist.
        client
            .batch_execute(
                "ALTER TABLE release.hal_exec_bench_config
               ADD CONSTRAINT fixture_workload CHECK (workload IN ('noop'));
             ALTER TABLE release.bench_condition ADD COLUMN full_fixture_marker int",
            )
            .await?;
        for (entry, attempt) in [
            ("new collection", settings.prepare_append_only().await),
            ("preflight", settings.preflight().await),
            ("resume", settings.resume().await),
        ] {
            let error = match attempt {
                Ok(_) => anyhow::bail!("{entry} accepted incompatible columns"),
                Err(error) => format!("{error:#}"),
            };
            for problem in [
                "release.bench_condition: incompatible columns",
                "release.hal_exec_bench_config: incompatible workload CHECK `fixture_workload`",
            ] {
                assert!(
                    error.lines().any(|line| line.contains(problem)
                        && line.contains("Collect fresh measurements for affected experiments")),
                    "{entry}: {error}"
                );
            }
        }
        client
            .query_one(
                "SELECT condition.full_fixture_marker
                 FROM release.bench_condition condition
                 JOIN release.bench_run run USING (condition_id)
                 JOIN release.hal_exec_bench_config config USING (config_id)
                 WHERE run.run_id = $1 AND config.workload = 'noop' AND run.status = 'running'",
                &[&original.id],
            )
            .await?;
        Ok(())
    }

    #[tokio::test]
    #[ignore = "requires an empty release schema in a disposable exb2_length_fixture database"]
    async fn exb2_length_contract_rejects_short_responses_before_collection() -> Result<()> {
        let settings = Database::load_fixture()?;
        let mut raw = settings.connect().await?;
        let name: String = raw
            .query_one("SELECT current_database()::text", &[])
            .await?
            .get(0);
        ensure!(
            name.starts_with("exb2_length_fixture"),
            "use a disposable EXB2 length fixture"
        );
        let prepared = settings.prepare_append_only().await?;
        let modes = [Mode::Hal, Mode::Aot, Mode::Jit, Mode::Rbpf];
        for mode in modes {
            roundtrip(
                &prepared,
                &mut raw,
                fixture_sample(mode, Sampling::MEDIUM),
                false,
            )
            .await?;
        }
        drop(prepared);
        drop(settings.preflight().await?);
        drop(settings.resume().await?);

        for mode in modes {
            let table = format!("{}_exec_batch", mode.as_str());
            let query = format!(
                "SELECT run_id, input_bytes, expected_bytes, actual_bytes, qualified FROM release.{table}"
            );
            let original = raw.query_one(&query, &[]).await?;
            let run: Uuid = original.get(0);
            let fields: Vec<Vec<u8>> = (1..=3).map(|index| original.get(index)).collect();
            for column in ["actual_bytes", "input_bytes", "expected_bytes"] {
                let name = format!("{table}_{column}_check");
                // Change one comparator. The qualified row satisfies both definitions.
                raw.batch_execute(&format!(
                    "ALTER TABLE release.{table}
                     DROP CONSTRAINT {name},
                     ADD CONSTRAINT {name} CHECK (octet_length({column}) <= 8258)"
                ))
                .await?;
                assert_rejects_length_check(&settings, &table, column).await;
                let row = raw.query_one(&query, &[]).await?;
                assert_eq!(row.get::<_, Uuid>(0), run);
                for (index, bytes) in fields.iter().enumerate() {
                    assert_eq!(&row.get::<_, Vec<u8>>(index + 1), bytes);
                }
                assert!(row.get::<_, bool>(4));
                let definition: String = raw
                    .query_one(
                        "SELECT pg_get_constraintdef(oid) FROM pg_constraint
                     WHERE conrelid=$1::text::regclass AND conname=$2",
                        &[&format!("release.{table}"), &name],
                    )
                    .await?
                    .get(0);
                assert!(definition.contains(&format!("octet_length({column}) <= 8258")));
                raw.batch_execute(&format!(
                    "ALTER TABLE release.{table}
                     DROP CONSTRAINT {name},
                     ADD CONSTRAINT {name} CHECK (octet_length({column}) = 8258)"
                ))
                .await?;
            }
        }
        drop(settings.prepare_append_only().await?);
        drop(settings.preflight().await?);
        drop(settings.resume().await?);
        Ok(())
    }

    #[tokio::test]
    #[ignore = "requires an empty release schema in a disposable exb2_length_fixture database"]
    async fn exb2_additional_length_checks_follow_the_write_contract() -> Result<()> {
        let settings = Database::load_fixture()?;
        let mut raw = settings.connect().await?;
        let database: String = raw
            .query_one("SELECT current_database()::text", &[])
            .await?
            .get(0);
        ensure!(
            database.starts_with("exb2_length_fixture"),
            "use a disposable EXB2 length fixture"
        );
        let prepared = settings.prepare_append_only().await?;
        let modes = [Mode::Hal, Mode::Aot, Mode::Jit, Mode::Rbpf];
        for mode in modes {
            roundtrip(
                &prepared,
                &mut raw,
                fixture_sample(mode, Sampling::MEDIUM),
                false,
            )
            .await?;
        }
        drop(prepared);

        for mode in modes {
            let table = format!("{}_exec_batch", mode.as_str());
            let original: Uuid = raw
                .query_one(&format!("SELECT run_id FROM release.{table}"), &[])
                .await?
                .get(0);
            let columns = ["actual_bytes", "input_bytes", "expected_bytes"];
            for column in columns {
                let length = format!("octet_length({column})");
                let canonical = format!("{table}_{column}_check");
                let additional = format!("fixture_{column}_bounds");
                let mut predicates = vec![(format!("{length} < 8258"), false)];
                if mode == Mode::Hal && column == "actual_bytes" {
                    predicates.extend([
                        (format!("{length} <= 8258"), true),
                        (format!("8259 > {length}"), true),
                        (format!("8257 >= {length}"), false),
                        (format!("{length} > 9223372036854775808"), false),
                        (
                            format!("340282366920938463463374607431768211456 >= {length}"),
                            true,
                        ),
                        (
                            format!("340282366920938463463374607431768211456 < {length}"),
                            false,
                        ),
                    ]);
                }
                let read_checks = "SELECT conname::text, pg_get_constraintdef(oid), convalidated
                                   FROM pg_constraint WHERE conrelid=$1::text::regclass
                                   AND conname::text IN ($2, $3) ORDER BY conname";
                let relation = format!("release.{table}");
                for (predicate, compatible) in predicates {
                    raw.batch_execute(&format!(
                        "ALTER TABLE {relation} ADD CONSTRAINT {additional} CHECK ({predicate}) NOT VALID"
                    )).await?;
                    let args: &[&(dyn tokio_postgres::types::ToSql + Sync)] =
                        &[&relation, &canonical, &additional];
                    let before = raw.query(read_checks, args).await?;
                    assert_eq!(before.len(), 2);
                    assert!(
                        before
                            .iter()
                            .any(|row| row.get::<_, &str>(0) == canonical && row.get::<_, bool>(2))
                    );
                    assert!(
                        before.iter().any(
                            |row| row.get::<_, &str>(0) == additional && !row.get::<_, bool>(2)
                        )
                    );

                    let verdicts = [
                        ("new collection", settings.prepare_append_only().await.err()),
                        ("preflight", settings.preflight().await.err()),
                        ("resume", settings.resume().await.err()),
                    ];
                    for (entry, error) in &verdicts {
                        eprintln!(
                            "{table}.{column} CHECK ({predicate}) {entry}: {}",
                            if error.is_some() {
                                "rejected"
                            } else {
                                "accepted"
                            }
                        );
                    }
                    if compatible {
                        for (entry, error) in verdicts {
                            assert!(error.is_none(), "{entry} rejected {predicate}: {error:#?}");
                        }
                        let resumed = settings.resume().await?;
                        roundtrip(
                            &resumed,
                            &mut raw,
                            fixture_sample(mode, Sampling::MEDIUM),
                            false,
                        )
                        .await?;
                    } else {
                        if verdicts.iter().all(|(_, error)| error.is_none()) {
                            // Reproduce the later write failure on the old validator.
                            let resumed = settings.resume().await?;
                            let error = roundtrip(
                                &resumed,
                                &mut raw,
                                fixture_sample(mode, Sampling::MEDIUM),
                                false,
                            )
                            .await
                            .expect_err("PostgreSQL must enforce the conflicting CHECK");
                            let postgres = error
                                .downcast_ref::<tokio_postgres::Error>()
                                .and_then(tokio_postgres::Error::as_db_error)
                                .context("expected PostgreSQL write error")?;
                            assert_eq!(postgres.code().code(), "23514");
                            assert_eq!(postgres.constraint(), Some(additional.as_str()));
                            eprintln!("EXB2 finish rejected by {additional}, SQLSTATE 23514");
                        }
                        for (entry, error) in verdicts {
                            let error = error.unwrap_or_else(|| {
                                panic!("{entry} accepted {relation}.{additional}")
                            });
                            let diagnostic = format!("{error:#}");
                            assert!(
                                diagnostic.contains(&relation)
                                    && diagnostic.contains(&additional)
                                    && diagnostic.contains(
                                        "Collect fresh measurements for affected experiments"
                                    ),
                                "{entry}: {diagnostic}"
                            );
                        }
                    }
                    let after = raw.query(read_checks, args).await?;
                    let definitions = |rows: Vec<tokio_postgres::Row>| {
                        rows.into_iter()
                            .map(|row| {
                                (
                                    row.get::<_, String>(0),
                                    row.get::<_, String>(1),
                                    row.get::<_, bool>(2),
                                )
                            })
                            .collect::<Vec<_>>()
                    };
                    assert_eq!(definitions(after), definitions(before));
                    let sample = fixture_sample(mode, Sampling::MEDIUM);
                    let old = raw.query_one(&format!(
                        "SELECT input_bytes, expected_bytes, actual_bytes, qualified FROM {relation} WHERE run_id=$1"
                    ), &[&original]).await?;
                    assert_eq!(old.get::<_, Vec<u8>>(0), sample.input);
                    assert_eq!(old.get::<_, Vec<u8>>(1), sample.expected);
                    assert_eq!(old.get::<_, Vec<u8>>(2), sample.expected);
                    assert!(old.get::<_, bool>(3));
                    raw.batch_execute(&format!(
                        "ALTER TABLE {relation} DROP CONSTRAINT {additional}"
                    ))
                    .await?;
                }
            }
        }
        Ok(())
    }

    async fn assert_rejects_length_check(settings: &Database, table: &str, column: &str) {
        for (entry, result) in [
            ("new collection", settings.prepare_append_only().await),
            ("preflight", settings.preflight().await),
            ("resume", settings.resume().await),
        ] {
            let error = result
                .err()
                .unwrap_or_else(|| panic!("{entry} accepted {table}.{column}"));
            let message = format!("{error:#}");
            assert!(
                message.contains(&format!("release.{table}: missing or incompatible validated CHECK (octet_length({column}) = 8258)")),
                "{entry}: {message}"
            );
            assert!(
                message.contains("Collect fresh measurements for affected experiments"),
                "{entry}: {message}"
            );
        }
    }

    async fn roundtrip(
        database: &Collection<'_>,
        client: &mut Client,
        sample: Sample,
        corrupt: bool,
    ) -> Result<()> {
        let sampling = sample.sampling;
        let mode = sample.mode;
        let attempt = Attempt {
            id: Uuid::new_v4(),
            order: 0,
            repeat: 1,
            config: Uuid::new_v4(),
            retry_of: None,
            medium_identity: None,
            deployment: None,
        };
        start(client, &attempt, &sample).await?;
        let mut acquired = fixture_acquisition(attempt.id, &sample, sampling.samples as u64);
        if corrupt {
            acquired.batches[51].as_mut().unwrap().output[BUF - 1] ^= 1;
            acquired.batches[70].as_mut().unwrap().output.pop();
        }
        let evidence = validate(attempt.id, &sample, &acquired);
        finish(client, &attempt, &sample, &evidence).await?;
        let mode = mode.as_str();
        let row = client.query_one(&format!("SELECT r.status, c.samples_per_run, d.batches_expected, d.batches_completed, d.valid_batches, d.qualified FROM release.bench_run r JOIN release.{mode}_exec_bench_metrics_data d USING (run_id,config_id) JOIN release.{mode}_exec_bench_config c USING (config_id) WHERE r.run_id=$1"), &[&attempt.id]).await?;
        let status = if corrupt { "failed" } else { "complete" };
        assert_eq!(row.get::<_, String>(0), status);
        assert_eq!(protocol::run_status(database, attempt.id).await, status);
        assert_eq!(row.get::<_, i32>(1), sampling.samples);
        assert_eq!(row.get::<_, i32>(2), sampling.samples);
        assert_eq!(row.get::<_, i32>(3), sampling.samples - i32::from(corrupt));
        assert_eq!(
            row.get::<_, i32>(4),
            sampling.samples - 2 * i32::from(corrupt)
        );
        assert_eq!(row.get::<_, bool>(5), !corrupt);
        let rows = client.query(&format!("SELECT sample_index, actual_bytes, result_ok, qualified FROM release.{mode}_exec_batch WHERE run_id=$1 ORDER BY sample_index"), &[&attempt.id]).await?;
        let expected_indices = (0..sampling.samples).filter(|&index| !corrupt || index != 70);
        assert_eq!(
            rows.iter()
                .map(|row| row.get::<_, i32>(0))
                .collect::<Vec<_>>(),
            expected_indices.collect::<Vec<_>>()
        );
        for row in rows {
            let good = !corrupt || row.get::<_, i32>(0) != 51;
            assert_eq!(row.get::<_, Vec<u8>>(1) == sample.expected, good);
            assert_eq!(row.get::<_, bool>(2), good);
            assert_eq!(row.get::<_, bool>(3), good);
        }
        if mode == "hal" && sampling == Sampling::FULL {
            let config = ExecBenchConfig {
                modes: vec!["hal".into()],
                ..ExecBenchConfig::default()
            };
            let mut targets = standalone_targets(&config)?;
            for target in &mut targets {
                target.expected_hash = Some(protocol::hex(&sample.profile));
            }
            let retry = retry_slots(database, &targets, &[attempt.id]).await;
            // A failed slot can be selected with the exact artifact. A qualified slot cannot.
            if corrupt {
                assert_eq!(
                    retry?,
                    RetrySlots::from([(
                        (sample.program, attempt.repeat, sample.operation()),
                        attempt.id
                    )])
                );
                for target in &mut targets {
                    target.expected_hash = None;
                }
                assert!(
                    retry_slots(database, &targets, &[attempt.id])
                        .await
                        .is_err()
                );
            } else {
                assert!(retry.is_err());
            }
        }
        if sample.program == "matmul" {
            let stored = client
                .query_one(
                    &format!("SELECT c.workload,c.work_param,c.profile_hash,i.original_bytes,b.actual_bytes,
                 clk.tick_hz::text,b.begin_tick::text,b.end_tick::text,
                 bc.parameters->'hal_build'->>'cargo_feature',r.libbpf_commit
                 FROM release.{mode}_exec_bench_config c
                 JOIN release.bench_condition bc USING (condition_id)
                 JOIN release.bench_run r USING (config_id)
                 JOIN release.bench_artifact i ON i.artifact_id=c.fixture_artifact_id
                 JOIN release.{mode}_exec_batch b USING (run_id)
                 JOIN release.bench_clock clk USING (run_id)
                 WHERE r.run_id=$1 AND clk.clock_id='dut'"),
                    &[&attempt.id],
                )
                .await?;
            assert_eq!(stored.get::<_, String>(0), "matmul");
            assert_eq!(stored.get::<_, i32>(1), 2);
            assert_eq!(stored.get::<_, String>(2), protocol::hex(&sample.profile));
            assert_eq!(stored.get::<_, Vec<u8>>(3), sample.input);
            assert_eq!(stored.get::<_, Vec<u8>>(4), sample.expected);
            assert_eq!(stored.get::<_, String>(5), "1000000");
            assert_eq!(stored.get::<_, String>(6), "110");
            assert_eq!(stored.get::<_, String>(7), "125");
            assert_eq!(
                stored.get::<_, Option<&str>>(8),
                (mode == "hal").then_some("matmul")
            );
            assert_eq!(
                stored.get::<_, Option<&str>>(9),
                (mode != "hal").then_some(RELEASE_COMMIT)
            );
        }
        let metrics = client
            .query_one(
                &format!("SELECT count(*) FROM release.{mode}_metric_snapshot WHERE run_id=$1"),
                &[&attempt.id],
            )
            .await?;
        assert_eq!(metrics.get::<_, i64>(0), 2);
        let event = result_event(
            &attempt,
            &sample,
            status,
            status,
            Some(&evidence),
            &evidence.issues,
        );
        assert_eq!(event["batch_us"].as_f64(), Some(15.0));
        assert_eq!(
            event["valid_batches"],
            sampling.samples - 2 * i32::from(corrupt)
        );
        assert_eq!(event["us_per_round"].as_f64(), (!corrupt).then_some(5.0));
        Ok(())
    }

    async fn finish_rolls_back_on_constraint_failure(
        database: &Collection<'_>,
        client: &mut Client,
    ) -> Result<()> {
        let sample = fixture_sample(Mode::Hal, Sampling::MEDIUM);
        let attempt = Attempt {
            id: Uuid::new_v4(),
            order: 0,
            repeat: 1,
            config: Uuid::new_v4(),
            retry_of: None,
            medium_identity: None,
            deployment: None,
        };
        start(client, &attempt, &sample).await?;
        client.execute(
            "INSERT INTO release.bench_clock(run_id,clock_id,domain,tick_hz,tick_bits,precision_description)
             VALUES ($1,'dut','dut',1000000,64,'fixture conflict')",
            &[&attempt.id],
        ).await?;
        let acquired = fixture_acquisition(attempt.id, &sample, sample.sampling.samples as u64);
        let evidence = validate(attempt.id, &sample, &acquired);
        let error = finish(client, &attempt, &sample, &evidence)
            .await
            .unwrap_err();
        let error = error.downcast_ref::<tokio_postgres::Error>().unwrap();
        assert_eq!(
            error.code(),
            Some(&tokio_postgres::error::SqlState::UNIQUE_VIOLATION)
        );
        assert_eq!(protocol::run_status(database, attempt.id).await, "running");
        let rows = client
            .query_one(
                "SELECT count(*) FROM release.hal_exec_batch WHERE run_id=$1",
                &[&attempt.id],
            )
            .await?;
        assert_eq!(rows.get::<_, i64>(0), 0);
        Ok(())
    }

    pub(super) fn fixture_sample(mode: Mode, sampling: Sampling) -> Sample {
        let (n, input, expected) = exb2::request(0);
        Sample {
            mode,
            program: "noop",
            n,
            input,
            expected,
            profile: [0x2a; 32],
            medium_id: None,
            sampling,
        }
    }

    pub(super) fn fixture_acquisition(run: Uuid, sample: &Sample, invocations: u64) -> Acquired {
        let freeze = 110 + 20 * sample.sampling.samples as u64;
        Acquired {
            batches: (0..sample.sampling.samples as u64)
                .map(|index| {
                    Ok(ExecBatch {
                        boot_id: 11,
                        begin_tick: 110 + 20 * index,
                        end_tick: 125 + 20 * index,
                        execution_return: if sample.mode == Mode::Hal { 0 } else { 2 },
                        output: sample.expected.clone(),
                    })
                })
                .collect(),
            counters: Some(
                [
                    synthetic(run, sample, 1, 100, 7),
                    synthetic(run, sample, 2, freeze, 7 + invocations),
                ]
                .concat(),
            ),
            boundaries: Some((3, 11, 100, freeze)),
            session_released: true,
            ..Acquired::default()
        }
    }

    fn synthetic(run: Uuid, sample: &Sample, phase: u8, tick: u64, count: u64) -> Vec<u8> {
        let mut pfr = b"PFR1\x02\0\0\0\x05\0".to_vec();
        for (name, count) in [
            ("exec_batch_invocations", count),
            ("exec_batch_action_pass", count),
            ("exec_batch_action_aborted", 0),
            ("exec_batch_action_drop", 0),
            ("exec_batch_action_tx", 0),
        ] {
            pfr.push(name.len() as u8);
            pfr.extend_from_slice(name.as_bytes());
            pfr.push(1);
            pfr.extend_from_slice(&count.to_le_bytes());
        }
        let mut frame = b"NMS1\x01\0".to_vec();
        frame.extend([phase, 64]);
        frame.extend((pfr.len() as u32).to_le_bytes());
        frame.extend(run.as_bytes());
        frame.extend(3_u32.to_le_bytes());
        frame.extend(11_u64.to_le_bytes());
        frame.extend(sample.profile);
        frame.extend(tick.to_le_bytes());
        frame.extend(1_000_000_u32.to_le_bytes());
        frame.extend(pfr);
        frame
    }
}
