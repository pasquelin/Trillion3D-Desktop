//! The performance hint to the system (§3.23 point 3, T-CPU-18): a session for the frame
//! family, the period aimed at, the real duration of each lot, so that the system raises the
//! frequency in time. Empty by default everywhere (`NoPerfHint`): then nothing is posted, one
//! test per lot. The session has one owner, the keeper of time (amendment 6, point 4): a
//! worker of service at its rest, or the attached participant at its pump when there is no
//! worker of service. Everything else reaches it through a bounded queue; a new sink closes
//! the old one. A report that finds the queue full is dropped: the next one will do.

use core::sync::atomic::Ordering;

use super::{Occupant, Shared};

/// The id of a thread given to the system's session: under Linux and Android the id of the
/// system; elsewhere the engine's number of the thread.
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
pub struct OsThreadId(pub u64);

/// What the system said of the session.
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
pub enum PerfHintState {
    /// No session: the empty sink, or `task.perf_hint` off.
    Absent,
    /// A session runs.
    Active,
    /// The system refused it.
    Refused,
}

impl PerfHintState {
    /// Its stored value.
    pub(crate) const fn to_u8(self) -> u8 {
        match self {
            Self::Absent => 0,
            Self::Active => 1,
            Self::Refused => 2,
        }
    }

    /// From its stored value.
    pub(crate) const fn from_u8(value: u8) -> Self {
        match value {
            1 => Self::Active,
            2 => Self::Refused,
            _ => Self::Absent,
        }
    }

    /// Its name, as `task.status` gives it.
    pub const fn name(self) -> &'static str {
        match self {
            Self::Absent => "absent",
            Self::Active => "active",
            Self::Refused => "refused",
        }
    }
}

/// Where the scheduler sends the performance hint.
pub trait PerfHintSink: Send {
    /// Opens a session for `threads`, with the duration aimed at.
    fn open(&mut self, threads: &[OsThreadId], target_ns: u64) -> PerfHintState;
    /// The real duration of one lot.
    fn report_actual(&mut self, work_ns: u64);
    /// A new duration aimed at.
    fn set_target(&mut self, target_ns: u64);
    /// Closes the session.
    fn close(&mut self);
}

/// The empty sink: no session.
#[derive(Clone, Copy, Debug, Default)]
pub struct NoPerfHint;

impl PerfHintSink for NoPerfHint {
    fn open(&mut self, _threads: &[OsThreadId], _target_ns: u64) -> PerfHintState {
        PerfHintState::Absent
    }

    fn report_actual(&mut self, _work_ns: u64) {}

    fn set_target(&mut self, _target_ns: u64) {}

    fn close(&mut self) {}
}

/// What reaches the owner of the session.
pub(crate) enum PerfHintMessage {
    /// A new sink: the old one is closed, the new one opened.
    Sink(Box<dyn PerfHintSink>),
    /// A new duration aimed at.
    Target(u64),
    /// The real duration of one lot.
    Actual(u64),
}

/// The session in force: kept in a queue of one place, taken out by its owner and put back
/// (a sink is `Send`, not `Sync`: it is never shared).
pub(crate) struct PerfHintSession {
    /// The sink.
    pub(crate) sink: Box<dyn PerfHintSink>,
}

impl PerfHintSession {
    /// The empty session.
    pub(crate) fn empty() -> Self {
        Self {
            sink: Box::new(NoPerfHint),
        }
    }
}

/// The owner of the session serves what reached it: off the frame, at its rest.
pub(crate) fn serve_perf_hint(shared: &Shared) {
    if shared.perf_hint_inbox.is_empty() {
        return;
    }
    // Another owner serves it now: what is left waits for the next rest.
    let Some(mut session) = shared.perf_hint.pop() else {
        return;
    };
    while let Some(message) = shared.perf_hint_inbox.pop() {
        let active = PerfHintState::from_u8(shared.perf_hint_state.load(Ordering::Acquire))
            == PerfHintState::Active;
        match message {
            PerfHintMessage::Sink(sink) => {
                if active {
                    session.sink.close();
                }
                session.sink = sink;
                let state = if shared.tunables.perf_hint.load(Ordering::Relaxed) {
                    let threads: Vec<OsThreadId> = shared.slots[..shared.worker_places]
                        .iter()
                        .filter(|slot| slot.occupant() == Occupant::FrameWorker)
                        .map(|slot| OsThreadId(slot.state.os_id.load(Ordering::Acquire)))
                        .collect();
                    let period = shared.tunables.frame_period_ns.load(Ordering::Relaxed);
                    session.sink.open(&threads, period)
                } else {
                    PerfHintState::Absent
                };
                shared
                    .perf_hint_state
                    .store(state.to_u8(), Ordering::Release);
            }
            PerfHintMessage::Target(target) if active => session.sink.set_target(target),
            PerfHintMessage::Actual(work) if active => session.sink.report_actual(work),
            PerfHintMessage::Target(_) | PerfHintMessage::Actual(_) => {}
        }
    }
    // The queue of one place was emptied by the pop above: there is room.
    let _ = shared.perf_hint.push(session);
}
