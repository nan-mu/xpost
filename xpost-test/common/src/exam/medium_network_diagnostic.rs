//! Paired AOT controls collected with the Protocol V1 network runner.

use anyhow::{Context, Result, ensure};
use base64::Engine;
use serde::Serialize;

use super::*;
use crate::db::Database;

#[derive(Clone, Copy, Serialize)]
pub(super) struct Setting {
    lookup_timing: bool,
    tx_copy: Option<bool>,
}

impl Setting {
    pub(super) async fn prepare(self, agent: &AgentClient, out: &mut Observation) -> Result<()> {
        agent.disable_xdp().await?;
        if let Some(copy) = self.tx_copy {
            agent
                .update_map_batch(
                    "tx_ownership",
                    &[("0".to_owned(), u8::from(copy).to_string())],
                )
                .await?;
            out.tx_ownership_before = Some(read_array(agent, "tx_ownership").await?);
        } else {
            agent
                .update_map_batch(
                    "lookup_timing",
                    &[("0".to_owned(), u8::from(self.lookup_timing).to_string())],
                )
                .await?;
        }
        agent.clear_perf().await?;
        Ok(())
    }

    pub(super) async fn observe_after(
        self,
        agent: &AgentClient,
        out: &mut Observation,
    ) -> Result<()> {
        // On a failed setup, keep the evidence already captured by the normal collector.
        if out.arm.is_none() || out.unsafe_to_continue {
            return Ok(());
        }
        let message = agent.get_perf().await?;
        let (_, encoded) = message
            .split_once(" b64=")
            .context("missing diagnostic report")?;
        let bytes = base64::engine::general_purpose::STANDARD.decode(encoded)?;
        let checks = check_lookup(&bytes, self.lookup_timing, self.tx_copy.is_none());
        out.diagnostic_report = Some(bytes);
        if let Some(copy) = self.tx_copy {
            let after = read_array(agent, "tx_ownership").await?;
            out.tx_ownership_after = Some(after);
            let before = out
                .tx_ownership_before
                .context("missing initial TX ownership")?;
            ensure!(
                before[0] == u64::from(copy) && after[0] == before[0] && after[7] == before[7],
                "observed TX path or in-flight limit changed"
            );
            let delta = |index: usize| (after[index] as u32).wrapping_sub(before[index] as u32);
            let (early, retired, freed, alloc_failed) = (delta(1), delta(2), delta(3), delta(4));
            if copy {
                ensure!(
                    early > 0 && retired == alloc_failed && freed <= early,
                    "copy path ownership was inconsistent"
                );
            } else {
                ensure!(
                    retired > 0 && early == 0 && freed == 0 && alloc_failed == 0,
                    "zero-copy path ownership was inconsistent"
                );
            }
        }
        checks
    }
}

async fn read_array<const N: usize>(agent: &AgentClient, name: &str) -> Result<[u64; N]> {
    let mut counts = [None; N];
    for entry in agent.get_map(name).await?.entries {
        let slot = entry
            .key
            .parse::<usize>()
            .with_context(|| format!("{name} slot number"))?;
        let cell = counts
            .get_mut(slot)
            .with_context(|| format!("unknown {name} slot {slot}"))?;
        ensure!(
            cell.replace(entry.value.parse()?).is_none(),
            "duplicate {name} slot {slot}"
        );
    }
    let mut result = [0; N];
    for (i, count) in counts.into_iter().enumerate() {
        result[i] = count.with_context(|| format!("missing {name} slot {i}"))?;
    }
    Ok(result)
}

fn check_lookup(bytes: &[u8], enabled: bool, firewall: bool) -> Result<()> {
    // C(184) + A(11 x 176) + G(32). Lookup histograms are the last three A slots.
    ensure!(
        bytes.len() == 2152,
        "unexpected diagnostic report length {}",
        bytes.len()
    );
    let count = |index: usize| {
        let start = 184 + index * 176;
        u64::from_le_bytes(
            bytes[start..start + 8]
                .try_into()
                .expect("checked report length"),
        )
    };
    let (hit, miss, timer) = (count(8), count(9), count(10));
    if enabled {
        ensure!(
            timer > 0 && hit.checked_add(miss) == Some(timer),
            "invalid lookup timer count"
        );
        ensure!(
            !firewall || (hit > 0 && miss > 0),
            "missing Firewall lookup class"
        );
    } else {
        ensure!((hit, miss, timer) == (0, 0, 0), "lookup timing was active");
    }
    Ok(())
}

fn pairs(experiment: Workload) -> Vec<(i32, Setting, Setting)> {
    let lookup_off = Setting {
        lookup_timing: false,
        tx_copy: (experiment == Workload::Tx).then_some(false),
    };
    let lookup_on = Setting {
        lookup_timing: true,
        ..lookup_off
    };
    match experiment {
        Workload::Firewall => [400, 1400, 4000]
            .map(|rate| (rate, lookup_off, lookup_on))
            .to_vec(),
        Workload::Tx => {
            let copy = Setting {
                tx_copy: Some(true),
                ..lookup_off
            };
            [1400, 1600, 2000, 2400]
                .map(|rate| (rate, lookup_off, copy))
                .to_vec()
        }
        Workload::Drop => unreachable!("DROP has no lookup or TX path"),
    }
}

fn check_clock_probe(sample: [u64; 9]) -> Result<[u64; 9]> {
    ensure!(
        sample[8] == 2
            && sample[0] > 0
            && sample[4] > 0
            && sample[5] > 0
            && sample[6] > sample[4]
            && sample[7] > sample[5],
        "incomplete clock probe {sample:?}"
    );
    Ok(sample)
}

pub async fn run(cfg: &FileConfig) -> Result<()> {
    const REPEATS: i32 = 3;
    let revision = super::super::medium::revision().context("build with xpost-test.fish")?;
    let endpoint = cfg
        .agent
        .resolved_endpoint()
        .context("network diagnostics need [agent].endpoint")?;
    let agent = AgentClient::new(endpoint);
    let mut deployments = Vec::new();
    for experiment in [Workload::Firewall, Workload::Tx] {
        let profile = if experiment == Workload::Tx {
            "just_tx_copy"
        } else {
            "firewall_lookup"
        };
        let image = agent.preflight_image(profile).await?;
        if experiment == Workload::Tx {
            require_map_free_tx(image.tx_map_count)?;
        }
        ensure!(
            image.program == experiment.name()
                && image.profile == profile
                && image.mode == "aot"
                && image.release == super::super::medium::RELEASE
                && image.release_commit == super::super::medium::RELEASE_COMMIT
                && image.slot == 0,
            "diagnostic binding is incompatible"
        );
        deployments.push((experiment, image, pairs(experiment)));
    }
    let planned = deployments
        .iter()
        .map(|(_, _, conditions)| conditions.len() as i32 * REPEATS * 2)
        .sum::<i32>();
    let settings = Database::load()?;
    let collection = settings.prepare_append_only().await?;
    collection.protect(async {
        let mut db = collection.connect().await?;
        let diagnostic_id = Uuid::new_v4();
        collection.lock_campaign(diagnostic_id).await?;
        println!("XPOST_NETWORK_DIAGNOSTIC_START {}", json!({"id": diagnostic_id, "revision": revision, "planned": planned}));
        let link = Link::from_config(cfg)?;
        let mut order = 0;
        let mut completed = 0;
        for (experiment, image, conditions) in deployments {
            agent.install_bound_image(&image, true).await?;
            agent.get_init().await?;
            qualify_group(cfg, &agent, experiment.name(), "aot").await?;
            let clock_probe = if experiment == Workload::Tx {
                let measurement = read_array::<9>(&agent, "clock_probe").await?;
                println!("XPOST_NETWORK_CLOCK {}", json!({"id": diagnostic_id, "sample": measurement}));
                Some(check_clock_probe(measurement)?)
            } else {
                None
            };
            let cell = Cell {
                experiment, mode: "aot", variant: "metrics",
                firmware: &image.firmware.firmware_profile,
                firmware_sha256: &image.firmware.firmware_sha256,
                timing: NetworkPlan::MEDIUM,
            };
            let rules = if experiment == Workload::Firewall {
                link.rules(cfg.firewall.blacklist_size, cfg.target.vip_ip)?
            } else {
                Vec::new()
            };
            for (rate, control, treatment) in conditions {
                let comparison = if control.lookup_timing == treatment.lookup_timing {
                    "tx_copy"
                } else {
                    "lookup_timing"
                };
                for repeat in 1..=REPEATS {
                    // Alternate order to balance drift during the experiment.
                    let pair = if repeat % 2 == 1 { [control, treatment] } else { [treatment, control] };
                    for setting in pair {
                        let profile: [u8; 32] = Sha256::digest(serde_json::to_vec(&(
                            "network-diagnostic-v1", &cell, setting, cell.timing.window, cell.timing.observation,
                        ))?).into();
                        let config = json!({
                            "diagnostic_id": diagnostic_id, "comparison": comparison, "pps": rate,
                            "lookup_timing": setting.lookup_timing, "tx_copy": setting.tx_copy,
                            "deployment": image, "firmware": cell.firmware, "firmware_sha256": cell.firmware_sha256,
                            "clock_probe": clock_probe,
                            "window_ns": cell.timing.window.as_nanos() as u64,
                            "drain_ns": cell.timing.observation.as_nanos() as u64,
                            "port": link.port, "stimulus_source_port": link.sport,
                            "interface": link.iface, "source_ip": link.src, "dut_ip": link.dut,
                            "blacklist": rules,
                        });
                        let ok = run_attempt(
                            &agent, &collection, &mut db, &cell, &link, &rules, Uuid::new_v4(), order, repeat,
                            Stimulus::Rate(rate), &profile, &config, Some(setting)
                        ).await?;
                        order += 1;
                        completed += i32::from(ok);
                    }
                }
            }
        }
        println!("XPOST_NETWORK_DIAGNOSTIC_SUMMARY {}", json!({
            "id": diagnostic_id, "planned": planned, "run_count": order, "complete": completed
        }));
        ensure!(order == planned && completed == planned, "network diagnostic {diagnostic_id} is incomplete");
        Ok(())
    }).await
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn tx_diagnostics_only_change_copy_policy() {
        let controls = pairs(Workload::Tx);
        assert_eq!(controls.len(), 4);
        for (_, off, on) in controls {
            assert!(!off.lookup_timing && !on.lookup_timing);
            assert_eq!((off.tx_copy, on.tx_copy), (Some(false), Some(true)));
        }
        assert_eq!(pairs(Workload::Firewall).len(), 3);
    }

    #[test]
    fn clock_probe_requires_both_completed_intervals() {
        let complete = [16_000_000, 12, 26, 1, 101, 1616, 2001, 32016, 2];
        assert_eq!(check_clock_probe(complete).unwrap(), complete);
        let mut failed = complete;
        failed[8] = 1;
        assert!(check_clock_probe(failed).is_err());
        failed[8] = 2;
        failed[0] = 0;
        assert!(check_clock_probe(failed).is_err());
    }

    #[test]
    fn lookup_report_requires_both_firewall_classes_and_a_timer_sample_per_lookup() {
        let mut bytes = vec![0u8; 2152];
        assert!(check_lookup(&bytes, false, true).is_ok());
        for (slot, count) in [(8, 11u64), (10, 11)] {
            let offset = 184 + slot * 176;
            bytes[offset..offset + 8].copy_from_slice(&count.to_le_bytes());
        }
        assert!(check_lookup(&bytes, true, false).is_ok());
        assert!(check_lookup(&bytes, true, true).is_err());
        assert!(check_lookup(&bytes, false, false).is_err());
        assert!(check_lookup(&bytes[..2151], true, false).is_err());
    }
}
