//! Fixed-input HAL EXB2 diagnostics through the Agent.

use std::fs::File;

use anyhow::{Context, Result, ensure};
use serde_json::json;
use uuid::Uuid;

use crate::agent::AgentClient;
use crate::config::{DevConfig, DevWorkload, FileConfig};
use crate::db::protocol;

use super::{
    BUF, Mode, ROUNDS, Sample, Sampling, collect, exb2, parse_sha256, reply_facts,
    transport_timing, validate,
};

pub(crate) async fn run_dev_exb2(cfg: &FileConfig, dev: DevConfig) -> Result<()> {
    let program = match dev.workload {
        DevWorkload::HalStrcmp => "strcmp",
    };
    let endpoint = cfg
        .agent
        .resolved_endpoint()
        .context("DEV EXB2 requires [agent].endpoint")?;
    let agent = AgentClient::new(endpoint);
    let mode = Mode::Hal;
    let firmware = mode.firmware(program);
    let (n, input, expected) = exb2::request(exb2::task(program));
    let firmware_sha256 = agent.preflight_hal_exec(&firmware).await?;
    let sample = Sample {
        mode,
        program,
        n,
        input,
        expected,
        profile: parse_sha256(&firmware_sha256)?,
        medium_id: None,
        sampling: Sampling {
            runs: dev.runs,
            samples: dev.batches,
        },
    };
    println!(
        "XPOST_DEV_EXB2_START {}",
        json!({
            "mode": mode.as_str(), "workload": program, "firmware_profile": firmware,
            "firmware_sha256": firmware_sha256, "runs": dev.runs, "batches_per_run": dev.batches,
            "revision": crate::exam::medium::revision(),
        })
    );
    let flash = agent
        .flash_fw_evidence(&firmware, Some(&firmware_sha256))
        .await?;
    ensure!(
        flash["firmware_profile"] == firmware && flash["firmware_sha256"] == firmware_sha256,
        "Agent flashed an unexpected DEV Firmware ELF"
    );
    agent.get_init().await.context("wait for DEV EXB2 boot")?;

    let request_sha256 = protocol::digest(&sample.input);
    let response_sha256 = protocol::digest(&sample.expected);
    let mut boot = None;
    for repeat in 0..sample.sampling.runs {
        let run_id = Uuid::new_v4();
        let path = format!("xpost-dev-exb2-{run_id}.json");
        let file = File::create_new(&path).context("create DEV evidence file")?;
        let acquired = collect(&agent, run_id, &sample, boot).await;
        let evidence = validate(run_id, &sample, &acquired);
        boot = evidence.boot;
        let batches = evidence
            .batches
            .iter()
            .enumerate()
            .filter_map(|(index, batch)| {
                let reply = batch.reply?;
                let mut row = reply_facts(index, reply);
                row["output_bytes"] = json!(reply.output.len());
                row["output_sha256"] = json!(protocol::digest(&reply.output));
                row["golden_match"] = json!(reply.output == sample.expected);
                if reply.output != sample.expected {
                    row["output_hex"] = json!(protocol::hex(&reply.output));
                }
                Some(row)
            })
            .collect::<Vec<_>>();
        let clock_advanced = evidence.batches.iter().any(|batch| {
            batch
                .reply
                .is_some_and(|reply| reply.end_tick > reply.begin_tick)
        });
        let complete = evidence.counts().1 == dev.batches && clock_advanced;
        let record = json!({
            "run_id": run_id, "repeat": repeat, "selection": "dev",
            "mode": mode.as_str(), "workload": program, "boot": boot,
            "firmware_profile": firmware, "firmware_sha256": firmware_sha256,
            "revision": crate::exam::medium::revision(),
            "n": n, "rounds": ROUNDS, "buffer_bytes": BUF,
            "request_sha256": request_sha256, "golden_sha256": response_sha256,
            "expected_batches": dev.batches, "complete": complete, "clock_advanced": clock_advanced,
            "tick_hz": evidence.pair.as_ref().map(|pair| pair.baseline.hz),
            "tick_bits": evidence.pair.as_ref().map(|pair| pair.baseline.bits),
            "issues": evidence.issues, "batches": batches,
            "metrics_hex": evidence.counters.map(protocol::hex),
            "transport": transport_timing(&evidence),
        });
        serde_json::to_writer(file, &record).context("write DEV evidence")?;
        println!(
            "XPOST_DEV_EXB2_RUN run_id={run_id} boot={boot:?} complete={complete} path={path}"
        );
        ensure!(complete, "DEV EXB2 validation failed; see {path}");
    }
    Ok(())
}
