//! The reading of the pressure of memory in a host with a conductor (`docs/design/frame.md`
//! amendment 7 point 11, `docs/design/core.md` amendment 28 point 5): not the conductor's, a timer
//! of the scheduler the facade arms, whose task backs off by itself while the loop rests. It knows
//! the loop rests by `t3dd_frame::idle::rest_turns()`, the count of the passages of the loop to
//! and from its rest: odd at rest. A reading backs off only when the count was odd and unchanged
//! since the reading before — the loop rested the whole interval —, the rule of the loop without a
//! track. What a reading changed, the facts `memory.pressure` and `memory.allowed_bytes`, is
//! carried to node S3 of the main track, the conductor woken for it.
//!
//! The task runs on the keeper of time, in the band of service, never on a worker of the frame;
//! its watcher is held in a cell of the process — one conductor per process (`core.md`
//! amendment 25 point 205) — which only the task and the stop of the host take, never a thread of
//! the frame. The values of `memory.*` node S3 puts in force come to it through a passage of one
//! place; the conductor's thread arms and disarms its timer on a change only, lock-free.

use std::num::NonZeroUsize;
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::sync::{Arc, Mutex, PoisonError};

use t3dd_alloc::{MemorySettingsValues, PressureWatcher, pressure};
use t3dd_base::NanoDuration;
use t3dd_collections::BoundedQueue;
use t3dd_frame::conductor::WakeHandle;
use t3dd_settings::fact_names::{MEMORY_ALLOWED_BYTES, MEMORY_PRESSURE};
use t3dd_settings::{FactSet, FactValue};
use t3dd_tasks::{
    PreparationWindow, Scheduler, TaskContext, TaskKind, TaskPayload, TimerHandle, TimerSpec,
};

use crate::settings::FACADE_MODULE;
use crate::settings::memory::PRESSURE_READING_OFF;

/// The task of the timer of the reading.
static PRESSURE_READING: TaskKind = TaskKind {
    name: "engine.pressure_reading",
    run: read_pressure,
};

/// The reader of the pressure of the host that runs a conductor, while it runs: taken by the task
/// of its timer and by the stop of the host only.
static READER: Mutex<Option<PressureReader>> = Mutex::new(None);

/// Whether the loop rested during the whole interval between two readings.
#[derive(Clone, Copy, Debug)]
pub(crate) struct WholeRest {
    /// The count of the passages read at the reading before.
    seen: u64,
}

impl WholeRest {
    /// From the count read at the start of the reading.
    pub(crate) fn new(turns: u64) -> Self {
        Self { seen: turns }
    }

    /// Whether the loop rested since the reading before, `turns` the count read now: odd — at
    /// rest — and unchanged — it did not play in between. The count read is kept for the next.
    pub(crate) fn whole(&mut self, turns: u64) -> bool {
        let whole = t3dd_frame::idle::at_rest(turns) && turns == self.seen;
        self.seen = turns;
        whole
    }
}

/// What the task of the reading owns.
struct PressureReader {
    watcher: PressureWatcher,
    rest: WholeRest,
    /// Its timer, and the period it was armed or retimed with, in milliseconds.
    timer: Option<(TimerHandle, u32)>,
    out: Arc<PressureOut>,
}

/// What passes between the reading and the rest of the host, lock-free.
pub(crate) struct PressureOut {
    /// The values of `memory.*` node S3 put in force last, for the watcher.
    values: BoundedQueue<MemorySettingsValues>,
    /// The timer the conductor's thread armed last, for the task, which retimes it.
    armed: BoundedQueue<(TimerHandle, u32)>,
    /// New values were deposited: the conductor's thread arms the timer again.
    values_new: AtomicBool,
    /// The interval of the last values, in milliseconds.
    interval_ms: AtomicU64,
    /// A fact changed since node S3 took the last ones.
    facts_waiting: AtomicBool,
    /// The pressure in force changed.
    level_changed: AtomicBool,
    /// The allowed memory changed.
    allowed_changed: AtomicBool,
    /// The allowed memory last read.
    allowed_bytes: AtomicU64,
    /// Wakes the conductor when a fact changed.
    wake: WakeHandle,
    /// The window of preparation of the scheduler while a window of loading is open: given the
    /// memory at its opening and at each reading (`ordonnanceur.md` amendment 72 point 2). Taken
    /// by the relay of the window of loading and by the task of the reading, never by a thread of
    /// the frame.
    preparation: Mutex<Option<PreparationWindow>>,
}

impl PressureOut {
    /// The allowed memory last read: the one the memory rules are evaluated on.
    pub(crate) fn allowed_bytes(&self) -> u64 {
        self.allowed_bytes.load(Ordering::Acquire)
    }

    /// Node S3 put `values` in force: given to the watcher at its next reading, the timer armed
    /// again with their interval.
    pub(crate) fn deposit(&self, values: MemorySettingsValues) {
        self.interval_ms.store(
            u64::from(values.pressure_poll_interval_ms),
            Ordering::Release,
        );
        super::put_last(&self.values, values);
        self.values_new.store(true, Ordering::Release);
    }

    /// Keeps `window`, opened with a window of loading, and gives it the memory read now.
    pub(crate) fn open_preparation(&self, window: PreparationWindow) {
        self.give_memory(&window);
        *self
            .preparation
            .lock()
            .unwrap_or_else(PoisonError::into_inner) = Some(window);
    }

    /// Closes the window of preparation kept, with its window of loading.
    pub(crate) fn close_preparation(&self) {
        let window = self
            .preparation
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .take();
        if let Some(window) = window {
            window.close();
        }
    }

    /// Gives `window` the pressure in force, the allowed memory last read and the resident memory
    /// read now.
    fn give_memory(&self, window: &PreparationWindow) {
        window.set_memory(
            pressure(),
            self.allowed_bytes(),
            t3dd_alloc::resident_bytes().unwrap_or(0),
        );
    }

    /// Whether a fact waits for node S3: one atomic word.
    pub(crate) fn facts_waiting(&self) -> bool {
        self.facts_waiting.load(Ordering::Acquire)
    }

    /// Adds to `facts` what changed since the last take.
    pub(crate) fn take_facts(&self, facts: &mut FactSet) {
        if !self.facts_waiting.swap(false, Ordering::AcqRel) {
            return;
        }
        if self.level_changed.swap(false, Ordering::AcqRel) {
            facts.set(
                MEMORY_PRESSURE,
                FactValue::Text(Box::from(pressure().as_str())),
            );
        }
        if self.allowed_changed.swap(false, Ordering::AcqRel) {
            facts.set(
                MEMORY_ALLOWED_BYTES,
                FactValue::Unsigned(self.allowed_bytes()),
            );
        }
    }
}

/// The conductor's side of the reading: its timer, armed on a change of values only.
pub(crate) struct PressureTimer {
    out: Arc<PressureOut>,
    /// The scheduler of the timer, whose clock the first due is read on.
    scheduler: Arc<Scheduler>,
    armed: Option<TimerHandle>,
}

impl PressureTimer {
    /// Puts the reader in its cell, with the values in force at the start and the allowed memory
    /// read then; its timer is armed by the first `follow`. Dropped, it stops the reading.
    pub(crate) fn start(
        watcher: PressureWatcher,
        values: MemorySettingsValues,
        allowed_bytes: u64,
        wake: WakeHandle,
        scheduler: Arc<Scheduler>,
    ) -> Self {
        let out = Arc::new(PressureOut {
            values: BoundedQueue::new(NonZeroUsize::MIN),
            armed: BoundedQueue::new(NonZeroUsize::MIN),
            values_new: AtomicBool::new(false),
            interval_ms: AtomicU64::new(u64::from(values.pressure_poll_interval_ms)),
            facts_waiting: AtomicBool::new(false),
            level_changed: AtomicBool::new(false),
            allowed_changed: AtomicBool::new(false),
            allowed_bytes: AtomicU64::new(allowed_bytes),
            wake,
            preparation: Mutex::new(None),
        });
        *READER.lock().unwrap_or_else(PoisonError::into_inner) = Some(PressureReader {
            watcher,
            rest: WholeRest::new(t3dd_frame::idle::rest_turns()),
            timer: None,
            out: Arc::clone(&out),
        });
        Self {
            out,
            scheduler,
            armed: None,
        }
    }

    /// What the reading shares with the sink and the source.
    pub(crate) fn out(&self) -> &Arc<PressureOut> {
        &self.out
    }

    /// Arms the timer when the values in force say to read, first due now, or follows new values:
    /// the timer of the old ones disarmed, a new one armed with their interval. Nothing when no
    /// value changed: one atomic word.
    pub(crate) fn follow(&mut self, first: bool) {
        if !first && !self.out.values_new.swap(false, Ordering::AcqRel) {
            return;
        }
        if let Some(timer) = self.armed.take() {
            let _ = self.scheduler.disarm_timer(timer);
        }
        let interval = self.out.interval_ms.load(Ordering::Acquire);
        if interval == u64::from(PRESSURE_READING_OFF) {
            return;
        }
        let Ok(ms) = u32::try_from(interval) else {
            return;
        };
        let armed = self.scheduler.arm_timer(TimerSpec {
            name: "engine.pressure",
            module: FACADE_MODULE,
            kind: &PRESSURE_READING,
            payload: TaskPayload::default(),
            first_due: self.scheduler.clock().now(),
            period: Some(NanoDuration::from_millis(u64::from(ms))),
            tolerance_ns: None,
        });
        match armed {
            Ok(timer) => {
                self.armed = Some(timer);
                super::put_last(&self.out.armed, (timer, ms));
            }
            Err(refused) => t3dd_journal::journal!(
                warn,
                "engine",
                "the reading of the memory pressure was not armed: {}",
                refused.to_string()
            ),
        }
    }

    /// The stop: the timer disarmed, the window of preparation closed, then the reader taken from
    /// its cell and dropped. Once.
    pub(crate) fn stop(&mut self) {
        self.out.close_preparation();
        if let Some(timer) = self.armed.take() {
            let _ = self.scheduler.disarm_timer(timer);
        }
        let _reader = READER.lock().unwrap_or_else(PoisonError::into_inner).take();
    }
}

impl Drop for PressureTimer {
    fn drop(&mut self) {
        self.stop();
    }
}

/// The body of `PRESSURE_READING`: the values deposited taken, the pressure and the allowed
/// memory read, what changed carried to node S3, the timer retimed to the interval the watcher
/// says.
fn read_pressure(ctx: &TaskContext<'_>, _payload: TaskPayload) {
    let mut cell = READER.lock().unwrap_or_else(PoisonError::into_inner);
    let Some(reader) = cell.as_mut() else {
        return;
    };
    if let Some(armed) = reader.out.armed.pop() {
        reader.timer = Some(armed);
    }
    if let Some(values) = reader.out.values.pop()
        && let Err(refused) = reader.watcher.apply_settings(&values)
    {
        t3dd_journal::journal!(
            warn,
            "engine",
            "the reading of the memory pressure kept its values: {}",
            refused.to_string()
        );
    }
    let at_rest = reader.rest.whole(t3dd_frame::idle::rest_turns());
    let poll = reader.watcher.poll(at_rest);
    let out = &reader.out;
    if poll.allowed_changed {
        out.allowed_bytes
            .store(poll.allowed_bytes, Ordering::Release);
        out.allowed_changed.store(true, Ordering::Release);
    }
    if poll.changed {
        out.level_changed.store(true, Ordering::Release);
    }
    if poll.changed || poll.allowed_changed {
        out.facts_waiting.store(true, Ordering::Release);
        out.wake.wake();
    }
    // While a window of loading is open, its window of preparation reads the memory at each
    // reading: the resident memory moves with the creations, whatever the pressure does.
    if let Some(window) = out
        .preparation
        .lock()
        .unwrap_or_else(PoisonError::into_inner)
        .as_ref()
    {
        out.give_memory(window);
    }
    if let (Some(next), Some((timer, period))) = (poll.next_poll_ms, reader.timer.as_mut())
        && next != *period
        && ctx.retime_timer(*timer, NanoDuration::from_millis(u64::from(next)))
    {
        *period = next;
    }
}

#[cfg(test)]
mod tests {
    use super::WholeRest;

    /// The reading backs off only after a whole rest: an odd count unchanged since the reading
    /// before. A loop that played between two readings — the count moved, odd again — does not
    /// back off; a loop in play never does.
    #[test]
    fn the_pressure_backs_off_only_after_a_whole_rest() {
        let mut rest = WholeRest::new(0);
        assert!(!rest.whole(0), "in play");
        assert!(!rest.whole(1), "came to rest during the interval");
        assert!(rest.whole(1), "rested the whole interval");
        assert!(rest.whole(1), "still at rest");
        assert!(
            !rest.whole(3),
            "played and came back to rest between two readings: odd, but moved"
        );
        assert!(rest.whole(3), "then rested the whole interval");
        assert!(!rest.whole(4), "in play");
    }
}
