//! The performance hint to the system (§3.23 point 3, T-CPU-18): a session for the frame
//! family, the period aimed at, the real duration of each lot, so that the system raises the
//! frequency in time. Empty by default everywhere (`NoPerfHint`): then nothing is posted, one
//! test per lot. The session has one owner, the keeper of time (amendment 6, point 4): a
//! worker of service at its rest, or the attached participant at its pump or its wait when
//! there is no worker of service. Reports reach it through a bounded queue of its own
//! setting (`task.perf_hint.queue_slots`, amendment 7 point 1); a new sink waits in a place
//! of its own, and closes the old one; `task.perf_hint` turned off closes the session, turned
//! on reopens it (amendment 7 point 3). Nobody but the owner ever serves the session. A
//! report that finds the queue full is dropped: the next one will do.

use core::sync::atomic::Ordering;

use super::{Occupant, Shared};

/// The id of a thread given to the system's session: under Linux and Android the id of the
/// system; elsewhere the engine's number of the thread.
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
pub struct OsThreadId(pub u64);

/// Fixed (structure): what the system said of the session, by the byte the scheduler stores
/// it in: its rank.
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
pub enum PerfHintState {
    /// No session: the empty sink, or `task.perf_hint` off.
    Absent,
    /// A session runs.
    Active,
    /// The system refused it.
    Refused,
}

t3dd_base::define_choice_table!(pub(crate) PerfHintState { Absent, Active, Refused } read byte);

impl PerfHintState {
    /// From its stored value; `Absent` for a byte no state has.
    pub(crate) const fn from_u8(value: u8) -> Self {
        match Self::from_byte(value) {
            Some(state) => state,
            None => Self::Absent,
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

/// What reaches the owner of the session through its queue.
pub(crate) enum PerfHintMessage {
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
    /// The threads a session opens for, refilled at each opening: reserved at the start for
    /// every worker place, so that an opening served by the attached participant at its wait,
    /// during an image, allocates nothing.
    threads: Vec<OsThreadId>,
}

impl PerfHintSession {
    /// The empty session, with room for the threads of `worker_places` places.
    pub(crate) fn empty(worker_places: usize) -> Self {
        Self {
            sink: Box::new(NoPerfHint),
            threads: Vec::with_capacity(worker_places),
        }
    }
}

/// Whether something waits for the owner of the session: a report, a target, a new sink, or
/// `task.perf_hint` changed. One read each.
#[inline]
pub(crate) fn perf_hint_pending(shared: &Shared) -> bool {
    !shared.perf_hint_inbox.is_empty()
        || !shared.perf_hint_sink.is_empty()
        || shared.perf_hint_switch.load(Ordering::Acquire)
}

/// The owner of the session serves what reached it: off the frame, at its rest. The reports
/// go to the sink they were made for; then a new sink closes the old one and opens; then
/// the setting is followed — off closes the session, on reopens it.
pub(crate) fn serve_perf_hint(shared: &Shared) {
    if !perf_hint_pending(shared) {
        return;
    }
    // Another owner serves it now: what is left waits for the next rest.
    let Some(session) = shared.perf_hint.pop() else {
        return;
    };
    // Back in its place as its guard falls, a panic of the sink included: the next rest
    // serves it again (§3.24 « 1 bis »).
    let mut held = SessionHeld {
        shared,
        session: Some(session),
    };
    if let Some(session) = held.session.as_mut() {
        // Unwound by a panic of the sink, the thread is marked with its number, a panic of the
        // application.
        let call = crate::diagnostics::ApplicationCall::begin();
        serve_session(shared, session);
        call.returned();
    }
}

/// The session taken out of its place by its owner, put back as it falls.
struct SessionHeld<'a> {
    shared: &'a Shared,
    session: Option<PerfHintSession>,
}

impl Drop for SessionHeld<'_> {
    fn drop(&mut self) {
        if let Some(session) = self.session.take() {
            // The queue of one place was emptied by the take: there is room.
            let _ = self.shared.perf_hint.push(session);
        }
    }
}

/// The owner serves `session`: the reports, then a new sink, then the setting.
fn serve_session(shared: &Shared, session: &mut PerfHintSession) {
    let mut state = PerfHintState::from_u8(shared.perf_hint_state.load(Ordering::Acquire));
    while let Some(message) = shared.perf_hint_inbox.pop() {
        let active = state == PerfHintState::Active;
        match message {
            PerfHintMessage::Target(target) if active => session.sink.set_target(target),
            PerfHintMessage::Actual(work) if active => session.sink.report_actual(work),
            PerfHintMessage::Target(_) | PerfHintMessage::Actual(_) => {}
        }
    }
    let new_sink = shared.perf_hint_sink.pop();
    let switched = shared.perf_hint_switch.swap(false, Ordering::AcqRel);
    if new_sink.is_some() || switched {
        if let Some(sink) = new_sink {
            // The new sink in its place, and the session said absent, before the old sink is
            // called: a panic of its `close` loses neither, and a panic of the `open` below
            // leaves the session said absent, never active.
            let mut old = core::mem::replace(&mut session.sink, sink);
            shared
                .perf_hint_state
                .store(PerfHintState::Absent.byte(), Ordering::Release);
            // Raised while the old sink closes and falls: should either panic, the next rest
            // follows the setting and opens the new one. Gone, this rest does it, and lowers it.
            shared.perf_hint_switch.store(true, Ordering::Release);
            if state == PerfHintState::Active {
                old.close();
            }
            drop(old);
            shared.perf_hint_switch.swap(false, Ordering::AcqRel);
            state = PerfHintState::Absent;
        }
        let wanted = shared.tunables.perf_hint.load(Ordering::Acquire);
        let period = shared.tunables.frame_period_ns.load(Ordering::Relaxed);
        if wanted && state != PerfHintState::Active {
            // A session opens with its target: while the period is unknown (amendment 26
            // point 16 (h)), none; the first `set_target_frame_period` asks again.
            if period != 0 {
                session.threads.clear();
                session.threads.extend(
                    shared.slots[..shared.worker_places]
                        .iter()
                        .filter(|slot| slot.occupant() == Occupant::FrameWorker)
                        .map(|slot| OsThreadId(slot.state.os_id.load(Ordering::Acquire))),
                );
                state = session.sink.open(&session.threads, period);
            }
        } else if !wanted && state == PerfHintState::Active {
            // Said absent before the sink is called, as the setting asks: a panic of its
            // `close` never leaves the session said active.
            state = PerfHintState::Absent;
            shared
                .perf_hint_state
                .store(state.byte(), Ordering::Release);
            // Out of its place while it closes: should its `close` panic, it falls, as an old
            // sink replaced does, and the setting turned on again never opens a sink left in a
            // state nobody knows. The empty sink holds no memory: nothing is allocated.
            let mut closing = core::mem::replace(&mut session.sink, Box::new(NoPerfHint));
            closing.close();
            session.sink = closing;
        }
        shared
            .perf_hint_state
            .store(state.byte(), Ordering::Release);
    }
}
