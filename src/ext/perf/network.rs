//! Forward synchronous receive observations to the firmware session.

use embassy_sync::once_lock::OnceLock;
use xpost_type::{RxEvent, RxTag, XdpAction};
#[cfg(feature = "perf-trace")]
use {core::cell::Cell, critical_section::Mutex};

pub use xpost_perf::network::{Point, XDP_POINTS};

type Start = fn(&[u8]) -> Option<RxTag>;
type Record = fn(Option<RxTag>, Point, u32);

struct Observer {
    start: Start,
    record: Record,
}

static OBSERVER: OnceLock<Observer> = OnceLock::new();

#[cfg(feature = "perf-trace")]
static HELPER_TAG: Mutex<Cell<Option<RxTag>>> = Mutex::new(Cell::new(None));

/// Attribute helper calls to the synchronous tagged ingress flight.
#[cfg(feature = "perf-trace")]
pub(super) fn with_helper_tag<T>(tag: Option<RxTag>, run: impl FnOnce() -> T) -> T {
    let prior = critical_section::with(|cs| HELPER_TAG.borrow(cs).replace(tag));
    let result = run();
    critical_section::with(|cs| HELPER_TAG.borrow(cs).set(prior));
    result
}

#[cfg(feature = "perf-trace")]
pub(crate) fn helper(point: Point, id: u32) {
    let tag = critical_section::with(|cs| HELPER_TAG.borrow(cs).get());
    if let Some(tag) = tag {
        record(Some(tag), point, id);
    }
}

/// Install the observer before Wi-Fi starts.
pub fn install(start: Start, record: Record) {
    assert!(OBSERVER.init(Observer { start, record }).is_ok());
}

pub(super) fn start(frame: &[u8]) -> Option<RxTag> {
    (OBSERVER.try_get()?.start)(frame)
}

pub(super) fn rx_event(tag: Option<RxTag>, event: RxEvent) {
    let (point, detail) = match event {
        RxEvent::RunEnter => (Point::XdpRunEnter, 0),
        RxEvent::Action(action) => {
            let point = match action {
                XdpAction::Pass => Point::XdpPass,
                XdpAction::Drop => Point::XdpDrop,
                XdpAction::Tx => Point::XdpTx,
                XdpAction::Aborted => Point::XdpAborted,
            };
            (point, 0)
        }
        RxEvent::PolicyReturned => (Point::XdpPolicyReturned, 0),
        RxEvent::Fault => (Point::DriverPacketFault, 0),
        RxEvent::StackQueued(depth) => (Point::DriverRxEnqueued, depth as u32),
        RxEvent::StackFull(depth) => (Point::DriverRxOverflow, depth as u32),
        RxEvent::Discarded { normal } => {
            record(tag, Point::DriverRxDiscarded, 0);
            if !normal {
                return;
            }
            (Point::DriverNormalDrop, 0)
        }
        RxEvent::TxQueued => (Point::DriverTxEnqueued, 0),
        RxEvent::TxQueueFailed => (Point::DriverTxEnqueueFailed, 0),
        RxEvent::End => (Point::DriverRxEnd, 0),
    };
    record(tag, point, detail);
}

#[inline]
pub(super) fn observe(point: Point, detail: u32) {
    record(None, point, detail);
}

#[inline]
fn record(tag: Option<RxTag>, point: Point, detail: u32) {
    if let Some(observer) = OBSERVER.try_get() {
        (observer.record)(tag, point, detail);
    }
}
