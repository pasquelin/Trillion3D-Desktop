//! The reading of the pressure of memory in a host with a conductor (`docs/specs/P1-coeur-du-moteur/002-boucle-d-image/008-api-publique.md`
//! amendment 7 point 11, `docs/specs/P1-coeur-du-moteur/001-socle-du-moteur-et-reglages/001-core-sommaire-et-validation.md` amendment 28 point 5): not the conductor's, a timer
//! of the scheduler the facade arms, whose task backs off by itself while the loop rests. It knows
//! the loop rests by `t3dd_frame::idle::rest_turns()`, the count of the passages of the process to
//! and from its rest (every conductor of it at rest): odd at rest. A reading backs off only when
//! the count was odd and unchanged since the reading before — the loop rested the whole interval
//! —, the rule of the loop without a track. What a reading changed, the facts `memory.pressure`
//! and `memory.allowed_bytes`, is carried to node S3 of the main track, the conductor woken for
//! it.
//!
//! The task runs on the keeper of time, in the band of service, never on a worker of the frame;
//! its watcher is held in a cell of the process — one conductor per process (`docs/specs/P1-coeur-du-moteur/001-socle-du-moteur-et-reglages/001-core-sommaire-et-validation.md`
//! amendment 25 point 205) — which only the task and the stop of the host take, never a thread of
//! the frame. The values of `memory.*` node S3 puts in force come to it through a passage of one
//! place; the conductor's thread arms and disarms its timer on a change only, lock-free.

use std::num::NonZeroUsize;
use std::sync::atomic::{AtomicBool, AtomicU8, AtomicU64, Ordering};
use std::sync::{Arc, Mutex, Weak};

use t3dd_alloc::{MemorySettingsValues, pressure, pressure_parts};
use t3dd_base::NanoDuration;
use t3dd_base::sync::MutexThroughPoison;
use t3dd_collections::BoundedQueue;
use t3dd_frame::conductor::WakeHandle;
use t3dd_settings::fact_names::{MEMORY_ALLOWED_BYTES, MEMORY_PRESSURE};
use t3dd_settings::{FactSet, FactValue};
use t3dd_tasks::{
    Band, PreparationWindow, Scheduler, TaskContext, TaskKind, TaskPayload, TimerHandle, TimerSpec,
    WindowKind,
};

use crate::boot::limits::MemoryWatcher;
use crate::settings::FACADE_MODULE;
use crate::settings::memory::PRESSURE_READING_OFF;

/// The task of the timer of the reading.
static PRESSURE_READING: TaskKind = TaskKind {
    name: "engine.pressure_reading",
    run: read_pressure,
};

/// The task that brings the window of preparation to what node S3 asked (`ask_preparation`).
static SYNC_PREPARATION: TaskKind = TaskKind {
    name: "engine.preparation_window",
    run: sync_preparation_task,
};

/// Fixed (structure): no window of preparation asked, in the word of node S3.
const CLOSED: u8 = 0;

/// Fixed (structure): no reading of the resident memory yet — the memory given all used, so the
/// bound admits one creation at once until a first reading (amendment 76, round 5 point 15).
const NEVER_READ: u64 = u64::MAX;

/// The body of `SYNC_PREPARATION`: the window of preparation brought to what node S3 asked.
fn sync_preparation_task(_ctx: &TaskContext<'_>, _payload: TaskPayload) {
    let (out, scheduler) = {
        let cell = READER.locked();
        let Some(reader) = cell.as_ref() else {
            return;
        };
        (Arc::clone(&reader.out), reader.scheduler.upgrade())
    };
    if let Some(scheduler) = scheduler {
        out.sync_preparation(&scheduler);
    }
}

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
    watcher: MemoryWatcher,
    rest: WholeRest,
    /// Its timer, and the period it was armed or retimed with, in milliseconds.
    timer: Option<(TimerHandle, u32)>,
    out: Arc<PressureOut>,
    /// The scheduler whose window of preparation the reading opens and closes.
    scheduler: Weak<Scheduler>,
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
    /// memory at its opening and at each reading (`docs/specs/P1-coeur-du-moteur/005-ordonnanceur-de-taches/001-ordonnanceur-sommaire-et-validation.md` amendment 72 point 2). Taken
    /// only by the tasks of service of the reading and of the window (`SYNC_PREPARATION`): never
    /// on node S3, never by a thread of the frame (amendment 76 point 3).
    preparation: Mutex<Option<PreparationWindow>>,
    /// The window of preparation node S3 asks: `CLOSED`, or the byte of its kind plus one. One
    /// atomic word, the one thing node S3 writes; the task of service follows it.
    preparation_wanted: AtomicU8,
    /// A synchronisation of the window of preparation is due: set by each ask, lowered when its
    /// task is posted.
    sync_due: AtomicBool,
    /// The resident memory read last for the window of preparation: what a reading missing gives;
    /// `NEVER_READ` before the first.
    last_resident: AtomicU64,
    /// Tests only: every reading of the resident memory missing.
    #[cfg(test)]
    resident_missing: AtomicBool,
    /// Tests only: every post of the synchronisation refused, as by a full reserve.
    #[cfg(test)]
    refuse_posts: AtomicBool,
    /// Tests only: a synchronisation holds before the lock while this is set, `held_before_lock`
    /// saying it holds.
    #[cfg(test)]
    hold_before_lock: AtomicBool,
    /// Tests only: a post of the synchronisation holds after the post, before what it writes,
    /// while this is set, `held_after_post` saying it holds.
    #[cfg(test)]
    hold_after_post: AtomicBool,
    #[cfg(test)]
    held_after_post: AtomicBool,
    #[cfg(test)]
    held_before_lock: AtomicBool,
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

    /// Node S3 asks the window of preparation `kind` open, or closed (`None`): one atomic word,
    /// then a task of service posted, which opens or closes it (`sync_preparation`); refused — the
    /// reserve full —, the synchronisation stays due, posted again by the next ask or the next
    /// `PressureTimer::follow` (`post_sync`), and the next reading of the pressure does it too.
    /// Nothing waits here: no lock, no reading of the system, no thread made (amendment 76
    /// point 3).
    pub(crate) fn ask_preparation(&self, kind: Option<WindowKind>, scheduler: &Scheduler) {
        let wanted = kind.map_or(CLOSED, |kind| kind.byte() + 1);
        self.preparation_wanted.store(wanted, Ordering::Release);
        self.sync_due.store(true, Ordering::Release);
        self.post_sync(scheduler);
    }

    /// Posts the task of service that synchronises the window of preparation, while one is due:
    /// refused — the reserve full —, the synchronisation stays due, posted again at the next ask
    /// or the next `PressureTimer::follow`, whatever the reading of the pressure does (amendment
    /// 76, round 2 point 2). Lock-free.
    fn post_sync(&self, scheduler: &Scheduler) {
        // Taken by one exchange before the post: an ask of node S3 meanwhile raises it again and
        // posts on its own, never erased by this one (amendment 76, round 3 point 1).
        // A plain read first: nothing due — the usual turn of `follow` — writes nothing.
        if !self.sync_due.load(Ordering::Acquire) || !self.sync_due.swap(false, Ordering::AcqRel) {
            return;
        }
        #[cfg(test)]
        let refused = self.refuse_posts.load(Ordering::Acquire);
        #[cfg(not(test))]
        let refused = false;
        let posted = !refused
            && scheduler
                .spawn_fixed(&SYNC_PREPARATION, TaskPayload::default(), Band::Service)
                .is_ok();
        #[cfg(test)]
        while posted && self.hold_after_post.load(Ordering::Acquire) {
            self.held_after_post.store(true, Ordering::Release);
            std::thread::yield_now();
        }
        if !posted {
            self.sync_due.store(true, Ordering::Release);
        }
    }

    /// Brings the window of preparation to what node S3 asked last, on `scheduler`, and gives it
    /// the memory. What node S3 asked is read under the lock of the window, so that two
    /// synchronisations apply in the order they take it and none opens after the stop (amendment
    /// 76, round 2 point 1); the resident memory is read before it, out of the lock, and only
    /// while a window is asked (DEC-080, round 3 point 2). A task of service.
    fn sync_preparation(&self, scheduler: &Scheduler) {
        // A first look: no window asked, no reading of the system.
        let resident = (self.preparation_wanted.load(Ordering::Acquire) != CLOSED)
            .then(|| self.read_resident())
            .flatten();
        #[cfg(test)]
        while self.hold_before_lock.load(Ordering::Acquire) {
            self.held_before_lock.store(true, Ordering::Release);
            std::thread::yield_now();
        }
        let mut held = self.preparation.locked();
        let kind = self
            .preparation_wanted
            .load(Ordering::Acquire)
            .checked_sub(1)
            .and_then(WindowKind::from_byte);
        if held.as_ref().map(PreparationWindow::kind) != kind {
            if let Some(window) = held.take() {
                window.close();
            }
            *held = kind.map(|kind| scheduler.open_preparation_window(kind));
        }
        // The pressure and the memory allowed always given; a reading of the resident memory
        // missing gives the last one read (amendment 76, round 4 M3). Before any reading, the
        // memory is given all used: no margin, one creation at once — a prudent `M` of 1 — until
        // a first reading succeeds (round 5 point 15).
        if let Some(window) = held.as_ref() {
            if let Some(resident) = resident {
                self.last_resident.store(resident, Ordering::Release);
            }
            let resident = self.last_resident.load(Ordering::Acquire);
            window.set_memory(pressure(), self.allowed_bytes(), resident);
        }
    }

    /// The resident memory of the process, read now.
    fn read_resident(&self) -> Option<u64> {
        #[cfg(test)]
        if self.resident_missing.load(Ordering::Acquire) {
            return None;
        }
        t3dd_alloc::resident_bytes()
    }

    /// The window of preparation closed: the stop of the reading.
    fn close_preparation(&self) {
        self.preparation_wanted.store(CLOSED, Ordering::Release);
        let window = self.preparation.locked().take();
        if let Some(window) = window {
            window.close();
        }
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
            // The level read: the settings service keeps a simulated one in its place itself.
            let (read, _simulated) = pressure_parts();
            facts.set(MEMORY_PRESSURE, FactValue::Text(Box::from(read.as_str())));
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
        watcher: MemoryWatcher,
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
            preparation_wanted: AtomicU8::new(CLOSED),
            sync_due: AtomicBool::new(false),
            last_resident: AtomicU64::new(NEVER_READ),
            #[cfg(test)]
            resident_missing: AtomicBool::new(false),
            #[cfg(test)]
            refuse_posts: AtomicBool::new(false),
            #[cfg(test)]
            hold_before_lock: AtomicBool::new(false),
            #[cfg(test)]
            hold_after_post: AtomicBool::new(false),
            #[cfg(test)]
            held_after_post: AtomicBool::new(false),
            #[cfg(test)]
            held_before_lock: AtomicBool::new(false),
        });
        *READER.locked() = Some(PressureReader {
            watcher,
            rest: WholeRest::new(t3dd_frame::idle::rest_turns()),
            timer: None,
            out: Arc::clone(&out),
            scheduler: Arc::downgrade(&scheduler),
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
        // A synchronisation of the window of preparation refused before: posted again here,
        // lock-free, whatever the reading of the pressure does (amendment 76, round 2 point 2).
        self.out.post_sync(&self.scheduler);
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
                crate::CHANNEL,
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
        let _reader = READER.locked().take();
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
    let mut cell = READER.locked();
    let Some(reader) = cell.as_mut() else {
        return;
    };
    if let Some(armed) = reader.out.armed.pop() {
        reader.timer = Some(armed);
    }
    if let Some(values) = reader.out.values.pop()
        && let Err(refused) = reader.watcher.watcher.apply_settings(&values)
    {
        t3dd_journal::journal!(
            warn,
            crate::CHANNEL,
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
    if let (Some(next), Some((timer, period))) = (poll.next_poll_ms, reader.timer.as_mut())
        && next != *period
        && ctx.retime_timer(*timer, NanoDuration::from_millis(u64::from(next)))
    {
        *period = next;
    }
    // The window of preparation follows the window of loading, and reads the memory at each
    // reading: the resident memory moves with the creations, whatever the pressure does. Out of
    // the cell of the reader, which an opening that makes threads never holds (amendment 76,
    // round 2).
    let (out, scheduler) = (Arc::clone(&reader.out), reader.scheduler.upgrade());
    drop(cell);
    if let Some(scheduler) = scheduler {
        out.sync_preparation(&scheduler);
    }
}

#[cfg(test)]
mod tests {
    use super::WholeRest;

    use std::sync::atomic::{AtomicBool, AtomicU8, AtomicU64, Ordering};
    use std::sync::{Arc, Mutex};

    use t3dd_base::sync::MutexThroughPoison;
    use t3dd_collections::BoundedQueue;
    use t3dd_frame::conductor::WakeHandle;
    use t3dd_tasks::WindowKind;
    use t3dd_topology::{CpuTopology, LevelDescription, TopologyDescription};

    /// A scheduler of the tests on four cores, one worker of frame and one of service.
    fn scheduler() -> Arc<t3dd_tasks::Scheduler> {
        let topology = CpuTopology::from_description(&TopologyDescription::of_levels(
            vec![LevelDescription::cores("test", 4)],
            0,
            0,
        ))
        .unwrap_or_else(|error| panic!("{error:?}"));
        Arc::new(
            t3dd_tasks::Scheduler::start(&t3dd_tasks::SchedulerConfig::for_tests(1, 1), &topology)
                .unwrap_or_else(|error| panic!("{error}")),
        )
    }

    /// What the reading shares, alone: its window of preparation asked and synchronised by hand,
    /// never through the reader of the process, which the hosts of the other tests hold.
    fn out() -> super::PressureOut {
        super::PressureOut {
            values: BoundedQueue::new(std::num::NonZeroUsize::MIN),
            armed: BoundedQueue::new(std::num::NonZeroUsize::MIN),
            values_new: AtomicBool::new(false),
            interval_ms: AtomicU64::new(0),
            facts_waiting: AtomicBool::new(false),
            level_changed: AtomicBool::new(false),
            allowed_changed: AtomicBool::new(false),
            // 64 GiB allowed: room for every helper, whatever the process holds.
            allowed_bytes: AtomicU64::new(64 << 30),
            wake: WakeHandle::of_current_thread(),
            preparation: Mutex::new(None),
            preparation_wanted: AtomicU8::new(super::CLOSED),
            sync_due: AtomicBool::new(false),
            last_resident: AtomicU64::new(super::NEVER_READ),
            resident_missing: AtomicBool::new(false),
            refuse_posts: AtomicBool::new(false),
            hold_before_lock: AtomicBool::new(false),
            held_before_lock: AtomicBool::new(false),
            hold_after_post: AtomicBool::new(false),
            held_after_post: AtomicBool::new(false),
        }
    }

    /// Before a first reading of the resident memory, the bound admits one creation at once,
    /// whatever the memory allowed (amendment 76, round 5 point 15). Fault planted: 0 given as the
    /// resident memory, the whole memory allowed taken for a margin.
    #[test]
    fn no_resident_reading_yet_admits_one_creation() {
        let scheduler = scheduler();
        let out = out();
        out.resident_missing.store(true, Ordering::Release);
        out.allowed_bytes.store(64 << 30, Ordering::Release);
        out.ask_preparation(Some(WindowKind::LoadingScreen), &scheduler);
        out.sync_preparation(&scheduler);
        assert_eq!(
            scheduler.preparation_width(),
            1,
            "a margin before any reading"
        );
        // A first reading: the margin it leaves.
        out.resident_missing.store(false, Ordering::Release);
        out.sync_preparation(&scheduler);
        assert!(
            scheduler.preparation_width() > 1,
            "the first reading not taken"
        );
        out.ask_preparation(None, &scheduler);
        out.sync_preparation(&scheduler);
    }

    /// A reading of the resident memory missing leaves the pressure and the memory allowed given
    /// all the same (amendment 76, round 4 M3). Fault planted before it: nothing given, the bound
    /// of memory left at the values of before.
    #[test]
    fn the_memory_allowed_goes_on_without_a_resident_reading() {
        let scheduler = scheduler();
        let out = out();
        out.ask_preparation(Some(WindowKind::LoadingScreen), &scheduler);
        out.sync_preparation(&scheduler);
        assert_eq!(scheduler.preparation_width(), 4);
        // 1 GiB allowed: one creation at once, whatever the resident memory.
        out.allowed_bytes.store(1 << 30, Ordering::Release);
        out.resident_missing.store(true, Ordering::Release);
        out.sync_preparation(&scheduler);
        assert_eq!(
            scheduler.preparation_width(),
            1,
            "the memory allowed was not given"
        );
        out.ask_preparation(None, &scheduler);
        out.sync_preparation(&scheduler);
    }

    /// An ask of node S3 refused while a post of `follow` holds between its post and what it
    /// writes: the ask stays due, never erased by that post (amendment 76, round 3 point 1). Fault
    /// planted before it: the post read the flag, posted, then wrote `false` over the ask.
    #[test]
    fn an_ask_refused_during_a_post_stays_due() {
        let scheduler = scheduler();
        let out = Arc::new(out());
        out.sync_due.store(true, Ordering::Release);
        out.hold_after_post.store(true, Ordering::Release);
        let follow = {
            let (out, scheduler) = (Arc::clone(&out), Arc::clone(&scheduler));
            std::thread::spawn(move || out.post_sync(&scheduler))
        };
        while !out.held_after_post.load(Ordering::Acquire) {
            std::thread::yield_now();
        }
        out.refuse_posts.store(true, Ordering::Release);
        out.ask_preparation(Some(WindowKind::LoadingScreen), &scheduler);
        out.hold_after_post.store(false, Ordering::Release);
        assert!(follow.join().is_ok());
        assert!(
            out.sync_due.load(Ordering::Acquire),
            "the post of `follow` erased the ask refused meanwhile"
        );
    }

    /// Node S3 asks the window of preparation and waits for nothing: with the lock of the window
    /// held elsewhere, its ask returns; the task of service then opens and closes it (amendment 76
    /// point 3). Fault planted before it: the relay opened the window under that lock, on node S3.
    #[test]
    fn node_s3_asks_the_window_of_preparation_without_waiting() {
        let scheduler = scheduler();
        let out = out();
        let held = out.preparation.locked();
        out.ask_preparation(Some(WindowKind::LoadingScreen), &scheduler);
        drop(held);
        out.sync_preparation(&scheduler);
        assert_eq!(
            scheduler.preparation_width(),
            4,
            "`s + H` once the task ran"
        );
        out.ask_preparation(None, &scheduler);
        out.sync_preparation(&scheduler);
        assert_eq!(scheduler.preparation_width(), 1, "closed");
    }

    /// A synchronisation that started before the stop, held before the lock, finds the stop's
    /// close there and opens nothing after it (amendment 76, round 2 point 1). Fault planted
    /// before it: what node S3 asked was read before the lock, and the window opened after the
    /// stop.
    #[test]
    fn a_synchronisation_never_opens_after_the_stop() {
        let scheduler = scheduler();
        let out = Arc::new(out());
        out.preparation_wanted
            .store(WindowKind::LoadingScreen.byte() + 1, Ordering::Release);
        out.hold_before_lock.store(true, Ordering::Release);
        let late = {
            let (out, scheduler) = (Arc::clone(&out), Arc::clone(&scheduler));
            std::thread::spawn(move || out.sync_preparation(&scheduler))
        };
        while !out.held_before_lock.load(Ordering::Acquire) {
            std::thread::yield_now();
        }
        out.close_preparation();
        out.hold_before_lock.store(false, Ordering::Release);
        assert!(late.join().is_ok());
        assert_eq!(
            scheduler.preparation_width(),
            1,
            "a window opened after the stop"
        );
    }

    /// A post of the synchronisation refused — the reserve full — stays due, and is posted again
    /// at the next turn of `follow` (amendment 76, round 2 point 2). Fault planted before it: the
    /// refusal was forgotten, left to a reading of the pressure that may be off.
    #[test]
    fn a_refused_synchronisation_stays_due() {
        let scheduler = scheduler();
        let out = out();
        out.refuse_posts.store(true, Ordering::Release);
        out.ask_preparation(Some(WindowKind::LoadingScreen), &scheduler);
        assert!(
            out.sync_due.load(Ordering::Acquire),
            "the refusal was forgotten"
        );
        out.refuse_posts.store(false, Ordering::Release);
        out.post_sync(&scheduler);
        assert!(!out.sync_due.load(Ordering::Acquire));
    }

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
