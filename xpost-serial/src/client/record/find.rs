//! Live wait for a matching reply after a command timestamp.

use std::time::SystemTime;

use crate::client::error::{ParseError, RequestError};
use crate::client::record::{Entry, ReplyAfter, SharedRecordInner};
use crate::client::reply;
use crate::r#type::command::Command;
use crate::r#type::reply::{MapError, OkReply, PerfError, ServerError, SyntaxError};

/// Indices into the append-only record (no borrows).
pub(crate) enum Found {
    Ping,
    EnableXdp,
    EnableXdpStamped {
        mcu_us: u32,
    },
    DisableXdp,
    EnableExec,
    DisableExec,
    ExecBatchReset,
    ExecBatchWrite,
    ExecBatchInvoke {
        boot_id: u32,
        begin_tick: u64,
        end_tick: u64,
        action: u32,
    },
    ExecBatchRead {
        blob_idx: usize,
    },
    ClearMap,
    ClearPerf,
    UpdateMap,
    GetMap {
        blob_idx: usize,
    },
    GetPerf {
        blob_idx: usize,
    },
    PerfPrepare {
        epoch: u32,
        boot_id: u64,
    },
    PerfArm {
        tick: u64,
    },
    PerfFreeze {
        tick: u64,
        flags: u32,
        len: u32,
        digest: u32,
    },
    PerfRead {
        total: u32,
        digest: u32,
        blob_idx: usize,
    },
    PerfRelease,
    Init,
    Finish,
    XdpFlash {
        slot: u8,
        generation: u32,
        mcu_us: u32,
    },
    XdpSwitch {
        ok: u8,
        rollback: u8,
        severe: u8,
        from_slot: u8,
        to_slot: u8,
        generation: u32,
        quiesce_drop: u32,
        quiesce_pass: u32,
        mcu_us: u32,
    },
    GetXdpStatus {
        boot_id: u32,
        active_slot: u8,
        staged_slot: u8,
        generation: u32,
        updating: u8,
        severe: u8,
        quiesce_drop: u32,
        quiesce_pass: u32,
        last_error: u8,
    },
}

/// Wait until a matching reply appears after `after` (no internal deadline —
/// caller races this against timeout / interrupt).
///
/// Returns the reply index and the time the reader thread read that line.
pub(crate) async fn wait_reply<E>(
    record: &SharedRecordInner,
    cmd: &Command<'_>,
    after: ReplyAfter,
) -> core::result::Result<(Found, SystemTime), E>
where
    E: RequestError,
{
    loop {
        // Capture the notification before scanning so an append cannot miss the waiter.
        let changed = record.notified();
        if let Some(found) = scan_once::<E>(record, cmd, after)? {
            return Ok(found);
        }
        changed.await;
    }
}

fn scan_once<E>(
    record: &SharedRecordInner,
    cmd: &Command<'_>,
    after: ReplyAfter,
) -> core::result::Result<Option<(Found, SystemTime)>, E>
where
    E: RequestError,
{
    let guard = record.lock();
    match cmd {
        Command::GetMap { .. } => {
            scan_blob_framed::<E>(&guard, cmd, after, reply::parse_get_map_len, |idx| {
                Found::GetMap { blob_idx: idx }
            })
        }
        Command::GetPerf => {
            scan_blob_framed::<E>(&guard, cmd, after, reply::parse_get_perf_len, |idx| {
                Found::GetPerf { blob_idx: idx }
            })
        }
        Command::PerfRead { .. } => scan_perf_read::<E>(&guard, cmd, after),
        Command::ExecBatchRead { .. } => scan_blob_framed::<E>(
            &guard,
            cmd,
            after,
            reply::parse_exec_batch_read_len,
            |blob_idx| Found::ExecBatchRead { blob_idx },
        ),
        other => scan_simple::<E>(&guard, other, after),
    }
}

fn scan_simple<E>(
    guard: &std::sync::MutexGuard<'_, crate::client::record::Record>,
    cmd: &Command<'_>,
    after: ReplyAfter,
) -> core::result::Result<Option<(Found, SystemTime)>, E>
where
    E: RequestError,
{
    // `get finish` is the one command whose reply the device prints before the
    // host asks for it, so the newest matching line is the one that belongs to
    // this run. Every other command takes the first match after `after`, because
    // its reply cannot exist yet.
    let newest_only = matches!(cmd, Command::GetFinish);
    let mut last: Option<(Found, SystemTime)> = None;
    let mut scanned = 0usize;
    for idx in guard.indices_after(after) {
        let Some(entry) = guard.entry(idx) else {
            continue;
        };
        let Entry::Uart { payload, .. } = entry else {
            continue;
        };
        let at = entry.at();
        let Some(line) = guard.payload(*payload) else {
            continue;
        };
        scanned += 1;
        if let Some(err) = wire_err_line(line, cmd) {
            return Err(err);
        }
        if let Some(found) = match_simple(cmd, line) {
            if !newest_only {
                return Ok(Some((found, at)));
            }
            last = Some((found, at));
        } else if newest_only && scanned <= 40 {
            // Only reachable while diagnosing a finish wait that finds nothing:
            // printing the tail makes it obvious whether the line is present
            // with an unexpected shape or absent entirely.
            eprintln!(
                "[find] skip line {:?}",
                String::from_utf8_lossy(&line[..line.len().min(60)])
            );
        }
    }
    Ok(last)
}

/// Header line then a following [`Entry::Blob`].
fn scan_blob_framed<E>(
    guard: &std::sync::MutexGuard<'_, crate::client::record::Record>,
    cmd: &Command<'_>,
    after: ReplyAfter,
    header_len: impl Fn(&[u8]) -> Option<usize>,
    found: impl Fn(usize) -> Found,
) -> core::result::Result<Option<(Found, SystemTime)>, E>
where
    E: RequestError,
{
    let mut header_at = None;
    for idx in guard.indices_after(after) {
        match guard.entry(idx) {
            Some(entry @ Entry::Uart { payload, .. }) => {
                let at = entry.at();
                let Some(line) = guard.payload(*payload) else {
                    continue;
                };
                if let Some(err) = wire_err_line(line, cmd) {
                    return Err(err);
                }
                if header_len(line).is_some() {
                    header_at = Some(at);
                }
            }
            Some(Entry::Blob { .. }) => {
                if let Some(at) = header_at {
                    return Ok(Some((found(idx), at)));
                }
            }
            None => {}
        }
    }
    Ok(None)
}

fn scan_perf_read<E>(
    guard: &std::sync::MutexGuard<'_, crate::client::record::Record>,
    cmd: &Command<'_>,
    after: ReplyAfter,
) -> core::result::Result<Option<(Found, SystemTime)>, E>
where
    E: RequestError,
{
    let mut header: Option<(SystemTime, u32, u32)> = None;
    for idx in guard.indices_after(after) {
        match guard.entry(idx) {
            Some(entry @ Entry::Uart { payload, .. }) => {
                let at = entry.at();
                let Some(line) = guard.payload(*payload) else {
                    continue;
                };
                if let Some(err) = wire_err_line(line, cmd) {
                    return Err(err);
                }
                if let Ok((total, digest, _)) = reply::parse_perf_read_header(line) {
                    header = Some((at, total, digest));
                }
            }
            Some(Entry::Blob { .. }) => {
                if let Some((at, total, digest)) = header {
                    return Ok(Some((
                        Found::PerfRead {
                            total,
                            digest,
                            blob_idx: idx,
                        },
                        at,
                    )));
                }
            }
            None => {}
        }
    }
    Ok(None)
}

fn wire_err_line<E>(line: &[u8], cmd: &Command<'_>) -> Option<E>
where
    E: From<ParseError> + From<ServerError> + From<MapError> + From<PerfError> + From<SyntaxError>,
{
    if !trim_ascii(line).starts_with(b"ERR ") {
        return None;
    }
    if let Ok(e) = ServerError::try_from((line, cmd)) {
        return Some(e.into());
    }
    if let Ok(e) = MapError::try_from((line, cmd)) {
        return Some(e.into());
    }
    if let Ok(e) = PerfError::try_from((line, cmd)) {
        return Some(e.into());
    }
    if let Ok(e) = SyntaxError::try_from((line, cmd)) {
        return Some(e.into());
    }
    Some(ParseError::InvalidSyntax.into())
}

fn trim_ascii(line: &[u8]) -> &[u8] {
    let mut s = 0;
    let mut e = line.len();
    while s < e && matches!(line[s], b' ' | b'\t' | b'\n' | b'\r') {
        s += 1;
    }
    while e > s && matches!(line[e - 1], b' ' | b'\t' | b'\n' | b'\r') {
        e -= 1;
    }
    &line[s..e]
}

fn match_simple(cmd: &Command<'_>, line: &[u8]) -> Option<Found> {
    match OkReply::try_from((line, cmd)).ok()? {
        OkReply::Ping => Some(Found::Ping),
        OkReply::EnableXdp => Some(Found::EnableXdp),
        OkReply::EnableXdpStamped { mcu_us } => Some(Found::EnableXdpStamped { mcu_us }),
        OkReply::DisableXdp => Some(Found::DisableXdp),
        OkReply::EnableExec => Some(Found::EnableExec),
        OkReply::DisableExec => Some(Found::DisableExec),
        OkReply::ExecBatchReset => Some(Found::ExecBatchReset),
        OkReply::ExecBatchWrite => Some(Found::ExecBatchWrite),
        OkReply::ExecBatchInvoke {
            boot_id,
            begin_tick,
            end_tick,
            action,
        } => Some(Found::ExecBatchInvoke {
            boot_id,
            begin_tick,
            end_tick,
            action,
        }),
        OkReply::ClearMap => Some(Found::ClearMap),
        OkReply::ClearPerf => Some(Found::ClearPerf),
        OkReply::UpdateMap => Some(Found::UpdateMap),
        OkReply::Init => Some(Found::Init),
        OkReply::Finish => Some(Found::Finish),
        OkReply::XdpFlash {
            slot,
            generation,
            mcu_us,
        } => Some(Found::XdpFlash {
            slot,
            generation,
            mcu_us,
        }),
        OkReply::XdpSwitch {
            ok,
            rollback,
            severe,
            from_slot,
            to_slot,
            generation,
            quiesce_drop,
            quiesce_pass,
            mcu_us,
        } => Some(Found::XdpSwitch {
            ok,
            rollback,
            severe,
            from_slot,
            to_slot,
            generation,
            quiesce_drop,
            quiesce_pass,
            mcu_us,
        }),
        OkReply::GetXdpStatus {
            boot_id,
            active_slot,
            staged_slot,
            generation,
            updating,
            severe,
            quiesce_drop,
            quiesce_pass,
            last_error,
        } => Some(Found::GetXdpStatus {
            boot_id,
            active_slot,
            staged_slot,
            generation,
            updating,
            severe,
            quiesce_drop,
            quiesce_pass,
            last_error,
        }),
        OkReply::PerfPrepare { epoch, boot_id } => Some(Found::PerfPrepare { epoch, boot_id }),
        OkReply::PerfArm { tick } => Some(Found::PerfArm { tick }),
        OkReply::PerfFreeze {
            tick,
            flags,
            len,
            digest,
        } => Some(Found::PerfFreeze {
            tick,
            flags,
            len,
            digest,
        }),
        OkReply::PerfRelease => Some(Found::PerfRelease),
        OkReply::GetMap { .. }
        | OkReply::GetPerf { .. }
        | OkReply::PerfRead { .. }
        | OkReply::ExecBatchRead { .. } => None,
    }
}
