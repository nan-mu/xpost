//! App-mode serial protocol over [`Port`] + transcript record.
//!
//! UART reader appends into [`SharedRecord`]; [`run_op`] waits via
//! [`SharedRecord::wait_reply`] and returns a [`Found`] index set.

pub mod perf;

pub use perf::{Report, decode as decode_perf, mask_for_len};

use std::sync::Arc;
use std::time::SystemTime;

use futures::FutureExt;

use crate::client::error::{Interrupted, RequestError, RequestTimeout};
use crate::client::port::AppLink;
use crate::client::record::{Found, ReplyAfter, SharedRecord, WriteRecord};
use crate::client::{DEFAULT_REQUEST_TIMEOUT, GET_MAP_TIMEOUT};
use crate::r#type::command::{Command, GET_FINISH_TIMEOUT, GET_INIT_TIMEOUT};

/// Occupy App UART, exchange one command (or host-only wait), release fd on return.
///
/// Returns the reply index and the time the reader thread read that line.
pub(crate) async fn run_op<E>(
    link: &AppLink,
    record: &SharedRecord,
    cmd: &Command<'_>,
) -> core::result::Result<(Found, SystemTime), E>
where
    E: RequestError,
{
    let req_timeout = match cmd {
        Command::GetInit => GET_INIT_TIMEOUT,
        Command::GetFinish => GET_FINISH_TIMEOUT,
        Command::ExecBatchInvoke => GET_FINISH_TIMEOUT,
        Command::GetMap { .. } => GET_MAP_TIMEOUT,
        _ => DEFAULT_REQUEST_TIMEOUT,
    };

    let mut uart = link.open_uart(Arc::clone(record))?;
    {
        let mut rec = record.lock();
        cmd.write_to(&mut rec);
    }
    // GetInit / GetFinish: open reader only — never serialize / write a UART verb.
    // GetInit: start at the last flash mark, or use the existing boot lookback.
    // GetFinish: the device prints `OK finish` right after its `enable exec`
    // reply, which is before this request exists. A lower bound of "now minus a
    // window" therefore lands after the line being sought, and the finder skips
    // everything older. The search instead takes the newest matching line, so
    // when the line arrived does not matter.
    let after = match cmd {
        Command::GetInit => record.init_after(),
        Command::GetFinish => ReplyAfter::Wall(SystemTime::UNIX_EPOCH),
        // A wall-clock step can invert UART timestamps. Take the append position
        // before the newline, so a fast reply during flush still belongs here.
        _ => uart.write_with_cutoff(cmd.to_string().as_str(), || record.lock().reply_cursor())?,
    };

    let (found, at) = tokio::select! {
        biased;
        _ = link.interrupt().wait().fuse() => Err(Interrupted.into()),
        _ = tokio::time::sleep(req_timeout).fuse() => {
            Err(RequestTimeout(req_timeout).into())
        }
        msg = record.wait_reply::<E>(cmd, after).fuse() => msg,
    }?;

    {
        let ok = record.materialize_ok::<E>(&found)?;
        record.lock().cmd_rx(ok_label(&ok));
    }
    Ok((found, at))
}

pub(crate) fn ok_label(ok: &crate::r#type::reply::OkReply<'_>) -> &'static str {
    use crate::r#type::reply::OkReply;
    match ok {
        OkReply::Ping => "OK ping",
        OkReply::EnableXdp => "OK enable xdp",
        OkReply::EnableXdpStamped { .. } => "OK enable xdp",
        OkReply::DisableXdp => "OK disable xdp",
        OkReply::EnableExec => "OK enable exec",
        OkReply::DisableExec => "OK disable exec",
        OkReply::ExecBatchReset => "OK exec batch reset",
        OkReply::ExecBatchWrite => "OK exec batch write",
        OkReply::ExecBatchInvoke { .. } => "OK exec batch invoke",
        OkReply::ExecBatchRead { .. } => "OK exec batch read",
        OkReply::ClearMap => "OK clear map",
        OkReply::ClearPerf => "OK clear perf",
        OkReply::GetMap { .. } => "OK get map",
        OkReply::UpdateMap => "OK update map",
        OkReply::GetPerf { .. } => "OK get perf",
        OkReply::PerfPrepare { .. } => "OK perf prepare",
        OkReply::PerfArm { .. } => "OK perf arm",
        OkReply::PerfFreeze { .. } => "OK perf freeze",
        OkReply::PerfRead { .. } => "OK perf read",
        OkReply::PerfRelease => "OK perf release",
        OkReply::Init => "OK init",
        OkReply::Finish => "OK finish",
        OkReply::XdpFlash { .. } => "OK xdp flash",
        OkReply::XdpSwitch { .. } => "OK xdp switch",
        OkReply::GetXdpStatus { .. } => "OK get xdp",
    }
}
