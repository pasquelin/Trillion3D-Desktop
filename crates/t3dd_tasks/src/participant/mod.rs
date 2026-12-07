//! The participants (§3.3, §3.6, §3.9 to §3.11, §3.15 to §3.17): the workers of the two
//! families and the attached threads that run tasks, the state they share, the order in
//! which they take work, how they run a task, and the scheduler that owns them.

mod arena_words;
mod attached;
mod caller;
mod check;
mod config;
mod context;
mod error;
mod perf_hint;
mod post;
mod rest;
pub(crate) use rest::gone_at_rest;
mod scheduler;
mod take;
mod throttle;
mod worker;

use core::sync::atomic::{AtomicBool, AtomicU8, AtomicU32, AtomicU64, Ordering};
use std::sync::{Mutex, MutexGuard, PoisonError};
use std::thread::Thread;

use atomic_refcell::AtomicRefCell;
use t3dd_alloc::settings::ArenaPolicy;
use t3dd_alloc::{CacheAligned, MemoryAccount};
use t3dd_base::{MonotonicClock, NanoDuration};
use t3dd_collections::BoundedQueue;
use t3dd_topology::{
    ClassRefusal, ClassReport, CpuTopology, Placement, ReadBack, ThreadClass, TopologyError,
    WorkerPlan, WorkerRules, apply_class_to_current_thread, current_thread_class,
};

pub use attached::{AttachedId, AttachedRole, AttachedThread, PumpReport, RunWait, WaitReport};
pub use caller::{CallingThread, calling_thread, on_conductor_thread};
pub use config::{
    Choice, Count, FrameHelpsBackground, ProbeValue, ReserveRule, SchedulerConfig, ThrottleConfig,
    WakePolicy, probe_age_rule_ms,
};
pub use context::{NodeRank, TaskContext};
pub use error::{SettingNumber, TaskError, codes};
pub use perf_hint::{NoPerfHint, OsThreadId, PerfHintSink, PerfHintState};
pub use scheduler::{
    ApplyReport, CalibrationReport, LevelMeasureReport, Scheduler, SchedulerControl,
    SchedulerStatus, SpinCalibration, StopReport, TaskHandle, WorkerCounts,
};
pub use throttle::{Hysteresis, ThrottleReading};

pub(crate) use attached::attach_timekeeper;
pub(crate) use caller::refuse_wait;
pub(crate) use perf_hint::{PerfHintMessage, PerfHintSession};
pub(crate) use post::{Inboxed, Poster, Route, notify_shelf, post, post_ref, push_to_inbox};
pub(crate) use scheduler::{close_frame_run, timekeeper_ended};
pub(crate) use take::Seeker;
pub(crate) use take::{SleeperWork, sleeper_work};
pub(crate) use throttle::Throttle;
#[cfg(test)]
pub(crate) use throttle::{NO_MEASURE, epoch_to_close};
#[cfg(test)]
pub(crate) use worker::tests::{hold_at_point, until};
pub(crate) use worker::unpark_participant;
pub(crate) use worker::{in_task_zone, run_pooled};

use crate::atomics::{AtomicWord, Atomics, Backoff, Hardware};
use crate::counters::Counters;
use crate::fixed::TaskPool;
use crate::queue::{Band, GlobalQueues, ParticipantMask, StealQueue};
use crate::sleep::Sleep;
use crate::threads::{DedicatedRole, ThreadProvider, ThreadRegistry, ThreadState};

/// A family of workers (§3.3).
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
pub enum Family {
    /// The bands of a frame, and background steps between two runs.
    Frame,
    /// The service bands, the timers, the blocking tasks; it helps the frame where its
    /// cores are fast.
    Service,
}

impl Family {
    /// Fixed (structure): both families, in the order of their places.
    pub const ALL: [Family; 2] = [Self::Frame, Self::Service];

    /// The families: the length of every table kept per family.
    pub const COUNT: usize = Self::ALL.len();

    /// Its place.
    #[inline]
    pub(crate) const fn index(self) -> usize {
        match self {
            Self::Frame => 0,
            Self::Service => 1,
        }
    }

    /// Its name.
    pub const fn name(self) -> &'static str {
        match self {
            Self::Frame => "frame",
            Self::Service => "service",
        }
    }
}

/// The place of a participant: workers first, then the attached threads that run tasks.
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug, PartialOrd, Ord)]
pub struct ParticipantIndex(pub usize);

/// Fixed (structure): what occupies a place of participant, by the byte its place stores.
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
#[repr(u8)]
pub(crate) enum Occupant {
    /// Nobody.
    Free = 0,
    /// A worker of the frame family.
    FrameWorker = 1,
    /// A worker of the service family.
    ServiceWorker = 2,
    /// An attached thread that participates.
    AttachedParticipant = 3,
    /// The attached main thread: its inbox only.
    AttachedMain = 4,
}

impl Occupant {
    /// From its stored value.
    #[inline]
    pub(crate) fn from_u8(value: u8) -> Self {
        match value {
            1 => Self::FrameWorker,
            2 => Self::ServiceWorker,
            3 => Self::AttachedParticipant,
            4 => Self::AttachedMain,
            _ => Self::Free,
        }
    }

    /// The family of a worker.
    #[inline]
    pub(crate) fn family(self) -> Option<Family> {
        match self {
            Self::FrameWorker => Some(Family::Frame),
            Self::ServiceWorker => Some(Family::Service),
            _ => None,
        }
    }
}

/// The state of a participant others read: on its own line.
pub(crate) struct SlotState {
    /// What occupies the place (`Occupant`).
    pub(crate) occupant: AtomicU8,
    /// Whether it leaves (§3.15), in its two low bits: `STAYING`, `ASKED_TO_LEAVE` — it
    /// finishes its task and leaves at its next rest, unless a growth keeps it first — or
    /// `LEAVING`, decided; and, in `PRIMING_ASKED`, whether a priming task waits for it
    /// (`crate::priming`). The loop of a worker reads it once per turn, whole.
    pub(crate) departure: AtomicU32,
    /// The number of the last priming task it played, all those before it played or gone:
    /// written by its own thread only, set back to zero before a new occupant takes the place.
    pub(crate) played: AtomicU64,
    /// The band of the task it runs, plus one; 0 when it runs none.
    pub(crate) running: AtomicU8,
    /// Whether its worker of service is at rest — not begun, outside its loop, looking for
    /// work, asleep, woken and not at work yet: it runs no task before it takes this mark off
    /// and reads the stop again, so the stop does not wait for it (amendment 26 point 17).
    /// Posed at its birth and each time it goes to rest, taken off when it goes back to work;
    /// a worker of frame never writes it.
    pub(crate) resting: AtomicBool,
    /// Its domain of cache, when it knows it.
    pub(crate) domain: AtomicU32,
    /// The id given to the performance hint (`OsThreadId`).
    pub(crate) os_id: AtomicU64,
    /// The sequence of the policy of the arenas its arena took last (`arena_words`): kept for
    /// the tests only.
    #[cfg(test)]
    pub(crate) arena_sequence: AtomicU64,
    /// Tests only: its worker of service is held at its rest while this is set, woken and not
    /// at work yet, as a loaded machine keeps it off the cores there.
    #[cfg(test)]
    pub(crate) hold_at_rest: AtomicBool,
    /// Tests only: its worker is held at its rest now.
    #[cfg(test)]
    pub(crate) held_at_rest: AtomicBool,
    /// Tests only: its worker of service is held as it wakes from a sleep where it kept time,
    /// before it takes what was due, while this is set.
    #[cfg(test)]
    pub(crate) hold_after_sleep: AtomicBool,
    /// Tests only: its worker is held as it wakes now.
    #[cfg(test)]
    pub(crate) held_after_sleep: AtomicBool,
    /// Its place in the list of threads, plus one; 0 when none.
    pub(crate) thread_place: AtomicU64,
    /// Its rank in its family: which units `task.pin_workers` gives it.
    pub(crate) rank: AtomicU32,
}

/// Fixed (structure): a worker that stays, in the word of its departure.
pub(crate) const STAYING: u32 = 0;
/// Fixed (structure): a worker asked to leave, which has not decided yet: a growth may keep it.
pub(crate) const ASKED_TO_LEAVE: u32 = 1;
/// Fixed (structure): a worker that decided to leave: its place is freed when it has.
pub(crate) const LEAVING: u32 = 2;
/// Fixed (structure): the bits of the departure in the word of its departure.
pub(crate) const DEPARTURE_BITS: u32 = 0b11;
/// Fixed (structure): the bit of the word of its departure that asks it to play the priming
/// tasks published since it last played.
pub(crate) const PRIMING_ASKED: u32 = 0b100;

/// The departure the word `word` holds, the request of priming left out.
#[inline]
pub(crate) const fn departure_of(word: u32) -> u32 {
    word & DEPARTURE_BITS
}

/// Whether the word `word` holds a request of priming.
#[inline]
pub(crate) const fn priming_asked(word: u32) -> bool {
    word & PRIMING_ASKED != 0
}

/// Changes the word of a departure by `change` of what it holds, by compare-and-swap, until it
/// is written or `change` declines: what it held when written, or when declined. Each access
/// to the word goes through it but the plain reads, so that a change of the departure never
/// writes over the request of priming, nor the request over the departure (§3.11). Written
/// once over the atomics, for the engine and for its model.
#[inline]
fn change_word<A: Atomics>(
    word: &A::U32,
    order: Ordering,
    change: impl Fn(u32) -> Option<u32>,
) -> Result<u32, u32> {
    let mut now = word.load(Ordering::Acquire);
    loop {
        let Some(next) = change(now) else {
            return Err(now);
        };
        match word.compare_exchange_weak(now, next, order, Ordering::Acquire) {
            Ok(held) => return Ok(held),
            Err(seen) => now = seen,
        }
    }
}

/// Asks the worker of `word` to leave: whether it was staying.
pub(crate) fn ask_to_leave_in<A: Atomics>(word: &A::U32) -> bool {
    change_word::<A>(word, Ordering::AcqRel, |now| {
        (departure_of(now) == STAYING).then_some((now & !DEPARTURE_BITS) | ASKED_TO_LEAVE)
    })
    .is_ok()
}

/// Keeps the worker of `word`, asked to leave and not decided yet: whether it stays.
pub(crate) fn keep_in<A: Atomics>(word: &A::U32) -> bool {
    change_word::<A>(word, Ordering::AcqRel, |now| {
        (departure_of(now) == ASKED_TO_LEAVE).then_some((now & !DEPARTURE_BITS) | STAYING)
    })
    .is_ok()
}

/// The worker of `word` decides to leave, if it is still asked to: whether it leaves.
pub(crate) fn decide_to_leave_in<A: Atomics>(word: &A::U32) -> bool {
    match change_word::<A>(word, Ordering::AcqRel, |now| {
        (departure_of(now) == ASKED_TO_LEAVE).then_some((now & !DEPARTURE_BITS) | LEAVING)
    }) {
        Ok(_) => true,
        Err(held) => departure_of(held) == LEAVING,
    }
}

/// Asks the participant of `word` to play the priming tasks published since it last played: a
/// sequentially consistent write, made even when the bit is posed already, so that the
/// participant that takes the request off reads the number published before it.
pub(crate) fn ask_priming_in<A: Atomics>(word: &A::U32) {
    let _held = change_word::<A>(word, Ordering::SeqCst, |now| Some(now | PRIMING_ASKED));
}

/// The participant of `word` takes the request of priming off, before it reads the number
/// published: a request posed after stays for its next look. Whether one was posed.
pub(crate) fn take_priming_request_in<A: Atomics>(word: &A::U32) -> bool {
    change_word::<A>(word, Ordering::AcqRel, |now| {
        priming_asked(now).then_some(now & !PRIMING_ASKED)
    })
    .is_ok()
}

impl SlotState {
    /// Asks the worker to leave: whether it was staying.
    pub(crate) fn ask_to_leave(&self) -> bool {
        ask_to_leave_in::<Hardware>(&self.departure)
    }

    /// Keeps a worker asked to leave that has not decided yet: whether it stays.
    pub(crate) fn keep(&self) -> bool {
        keep_in::<Hardware>(&self.departure)
    }

    /// Whether it was asked to leave, or leaves: the bits of the departure alone.
    #[inline]
    pub(crate) fn departure_asked(&self) -> bool {
        departure_of(self.departure.load(Ordering::Acquire)) != STAYING
    }

    /// The worker decides to leave, if it is still asked to: whether it leaves.
    pub(crate) fn decide_to_leave(&self) -> bool {
        decide_to_leave_in::<Hardware>(&self.departure)
    }

    /// The band of the task it runs, its mark `running` read with `order`: none when it runs
    /// none.
    #[inline]
    pub(crate) fn running_band(&self, order: Ordering) -> Option<Band> {
        usize::from(self.running.load(order))
            .checked_sub(1)
            .and_then(|band| Band::ALL.get(band).copied())
    }
}

/// A domain that is not known.
pub(crate) const NO_DOMAIN: u32 = u32::MAX;

/// The place of one participant.
pub(crate) struct ParticipantSlot {
    /// Its queues, one per band.
    pub(crate) queues: [StealQueue<Hardware>; Band::COUNT],
    /// The inbox of an attached thread, one queue per band.
    pub(crate) inbox: AtomicRefCell<Option<Box<[BoundedQueue<u64>]>>>,
    /// What others read of it.
    pub(crate) state: CacheAligned<SlotState>,
    /// Its thread, to wake it.
    pub(crate) thread: AtomicRefCell<Option<Thread>>,
    /// Its counters.
    pub(crate) counters: Counters,
}

impl ParticipantSlot {
    fn new(local_slots: u32) -> Self {
        Self {
            queues: core::array::from_fn(|_| StealQueue::new(local_slots)),
            inbox: AtomicRefCell::new(None),
            state: CacheAligned(SlotState {
                occupant: AtomicU8::new(Occupant::Free as u8),
                departure: AtomicU32::new(STAYING),
                played: AtomicU64::new(0),
                running: AtomicU8::new(0),
                resting: AtomicBool::new(false),
                domain: AtomicU32::new(NO_DOMAIN),
                os_id: AtomicU64::new(0),
                #[cfg(test)]
                arena_sequence: AtomicU64::new(0),
                #[cfg(test)]
                hold_at_rest: AtomicBool::new(false),
                #[cfg(test)]
                held_at_rest: AtomicBool::new(false),
                #[cfg(test)]
                hold_after_sleep: AtomicBool::new(false),
                #[cfg(test)]
                held_after_sleep: AtomicBool::new(false),
                thread_place: AtomicU64::new(0),
                rank: AtomicU32::new(0),
            }),
            thread: AtomicRefCell::new(None),
            counters: Counters::new(),
        }
    }

    /// What occupies it.
    #[inline]
    pub(crate) fn occupant(&self) -> Occupant {
        Occupant::from_u8(self.state.occupant.load(Ordering::Acquire))
    }

    /// Whether its queues are empty: a place is reused only then.
    pub(crate) fn queues_empty(&self) -> bool {
        self.queues.iter().all(|queue| queue.len() == 0)
    }
}

/// What a thread is made with (§9: these settings take effect at the creation of the
/// thread): read when a thread is made, off the frame.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(crate) struct CreationRules {
    /// `task.dedicated_class.<role>`, a class per role, by the place of the role
    /// (`DedicatedRole::index`, amendment 26 point 10).
    pub(crate) dedicated_classes: [ThreadClass; DedicatedRole::COUNT],
    /// `task.realtime_audio_fallback_class` (amendment 25 point 4).
    pub(crate) audio_fallback: ThreadClass,
    /// `task.stack_bytes.dedicated.<role>`, a stack per role, by the place of the role.
    pub(crate) dedicated_stacks: [usize; DedicatedRole::COUNT],
    /// `task.stack_bytes.frame` and `.service`.
    pub(crate) stack_bytes: [usize; Family::COUNT],
    /// `task.attached_inbox_slots`.
    pub(crate) inbox_slots: u32,
    /// `task.service.timer_slack_us` (lot L4, amendment 21 point 14).
    pub(crate) service_timer_slack_us: u32,
    /// `task.timekeeper_class`: the class the thread of the timekeeper is made with, the one in
    /// force when it is made; it takes a later one at its next wake.
    pub(crate) timekeeper_class: ThreadClass,
}

/// The rules the start reads.
#[derive(Clone, Copy, PartialEq, Debug)]
pub(crate) struct StartRules {
    /// `task.spin_calibration.round_trips`.
    pub(crate) round_trips: u32,
    /// `task.spin_calibration.max_dispersion`.
    pub(crate) max_dispersion: f64,
    /// `task.spin_calibration.fallback_percentile`.
    pub(crate) fallback_percentile: u32,
    /// `task.spin_calibration.max_ms`: the longest the calibration lasts.
    pub(crate) max_duration: NanoDuration,
}

/// The values a change of setting moves while the scheduler runs (§3.15, REG-7): atomics,
/// read by the participants without a lock.
pub(crate) struct Tunables {
    /// The spinning before sleep, per family, in nanoseconds.
    pub(crate) spin_ns: [AtomicU64; Family::COUNT],
    /// `task.spin_before_sleep_ratio.*`, per family, as the bits of an `f64`.
    pub(crate) spin_ratio: [AtomicU64; Family::COUNT],
    /// `task.spin_before_sleep_max_fraction`, as bits.
    pub(crate) spin_max_fraction: AtomicU64,
    /// `task.steal_retries`.
    pub(crate) steal_retries: AtomicU32,
    /// The most searchers of each family (`task.max_searching_ratio`).
    pub(crate) max_searching: [AtomicU32; Family::COUNT],
    /// Whether the service family steals in the bands of a frame.
    pub(crate) service_helps: AtomicBool,
    /// Whether the last batches of a band of a frame are left to the frame family.
    pub(crate) tail_fast_only: AtomicBool,
    /// Whether a thief steals in its domain first.
    pub(crate) domain_first: AtomicBool,
    /// Whether the frame workers take background work between two runs.
    pub(crate) frame_helps_background: AtomicBool,
    /// The sleepers a post wakes: 1 for `chain`, more for `burst`.
    pub(crate) wake_count: AtomicU32,
    /// `task.batch_budget_fraction`, as bits.
    pub(crate) batch_fraction: AtomicU64,
    /// `task.background_step_budget_fraction`, as bits.
    pub(crate) step_fraction: AtomicU64,
    /// The budget of a batch, in nanoseconds.
    pub(crate) batch_budget_ns: AtomicU64,
    /// The budget of a background step, in nanoseconds.
    pub(crate) step_budget_ns: AtomicU64,
    /// The period of the image aimed at, in nanoseconds.
    pub(crate) frame_period_ns: AtomicU64,
    /// `task.counters`.
    pub(crate) counters: AtomicBool,
    /// `task.perf_hint`.
    pub(crate) perf_hint: AtomicBool,
    /// The blocking tasks allowed at once.
    pub(crate) max_blocking: AtomicU32,
    /// `task.max_dedicated_threads`.
    pub(crate) max_dedicated: AtomicU32,
    /// The class of each family, by its place in `ThreadClass::ALL`.
    pub(crate) class: [AtomicU8; Family::COUNT],
    /// `task.conductor_class`, by its place in `ThreadClass::ALL`: the conductor and the
    /// attached threads that participate.
    pub(crate) attached_class: AtomicU8,
    /// `task.timekeeper_class`, by its place in `ThreadClass::ALL`: the thread of the
    /// timekeeper compares it with its own at each wake (`ordonnanceur.md` amendment 38 point 6
    /// (a)).
    pub(crate) timekeeper_class: AtomicU8,
    /// Moved by each change of class: a worker poses its class again at its next rest, an
    /// attached thread at its next call.
    pub(crate) class_epoch: AtomicU64,
    /// `task.pin_workers`, by `placement_code`.
    pub(crate) placement: AtomicU8,
    /// Moved when the placement or the topology changes: each worker places itself again
    /// at its next rest.
    pub(crate) placement_epoch: AtomicU64,
    /// The workers wanted in each family.
    pub(crate) wanted: [AtomicU32; Family::COUNT],
    /// `task.spins_before_yield`: each worker takes it at its rest, for the waits of its
    /// thread on another (`atomics::Backoff`).
    pub(crate) spins_before_yield: AtomicU32,
    /// `task.topology.same_level_ratio`, as bits: what the dry run of `task.topology.reread`
    /// reads the machine with.
    pub(crate) same_level_ratio: AtomicU64,
}

impl Tunables {
    /// The dedicated threads allowed (`task.max_dedicated_threads`).
    pub(crate) fn max_dedicated(&self) -> u32 {
        self.max_dedicated.load(Ordering::Relaxed)
    }

    /// The class of `family`.
    pub(crate) fn class_of(&self, family: Family) -> ThreadClass {
        class_at(self.class[family.index()].load(Ordering::Relaxed))
    }

    /// The class of the conductor and of the attached threads that participate.
    pub(crate) fn attached_class(&self) -> ThreadClass {
        class_at(self.attached_class.load(Ordering::Relaxed))
    }

    /// The class of the thread of the timekeeper.
    pub(crate) fn timekeeper_class(&self) -> ThreadClass {
        class_at(self.timekeeper_class.load(Ordering::Relaxed))
    }

    /// The placement of the workers.
    pub(crate) fn placement(&self) -> Placement {
        placement_of(self.placement.load(Ordering::Relaxed))
    }

    /// Whether the counters count.
    #[inline]
    pub(crate) fn counting(&self) -> bool {
        self.counters.load(Ordering::Relaxed)
    }
}

/// The class at place `at` of `ThreadClass::ALL`.
fn class_at(at: u8) -> ThreadClass {
    ThreadClass::ALL
        .get(usize::from(at))
        .copied()
        .unwrap_or(ThreadClass::Standard)
}

/// Fixed (structure): the placements, by their stored value.
const PLACEMENTS: [Placement; 4] = [
    Placement::Off,
    Placement::Level,
    Placement::LevelSoft,
    Placement::Core,
];

/// The stored value of `placement`.
pub(crate) fn placement_code(placement: Placement) -> u8 {
    let at = PLACEMENTS
        .iter()
        .position(|known| *known == placement)
        .unwrap_or(0);
    u8::try_from(at).unwrap_or(0)
}

/// The placement of a stored value.
fn placement_of(code: u8) -> Placement {
    PLACEMENTS
        .get(usize::from(code))
        .copied()
        .unwrap_or(Placement::Off)
}

/// Takes `mutex`, which guards nothing a panic could leave half written: a poisoned guard
/// is taken as it is.
pub(crate) fn lock<T>(mutex: &Mutex<T>) -> MutexGuard<'_, T> {
    mutex.lock().unwrap_or_else(PoisonError::into_inner)
}

/// Writes `value` into `cell` and gives back what it held, waiting out the borrow of a
/// reader: readers hold it for one call (an `unpark`, a push) or one copy, so the write never
/// fails and is never skipped.
pub(crate) fn put_cell<T>(cell: &AtomicRefCell<Option<T>>, value: Option<T>) -> Option<T> {
    let mut wait = Backoff::default();
    loop {
        if let Ok(mut place) = cell.try_borrow_mut() {
            return core::mem::replace(&mut *place, value);
        }
        wait.snooze();
    }
}

/// A copy of what `cell` holds, waiting out a writer: writers hold it for one write.
pub(crate) fn copy_cell<T: Copy>(cell: &AtomicRefCell<T>) -> T {
    read_cell(cell, |held| *held)
}

/// `read` of what `cell` holds, under a read borrow kept until it returns, waiting out a
/// writer: writers hold it for one write.
pub(crate) fn read_cell<T, R>(cell: &AtomicRefCell<T>, read: impl FnOnce(&T) -> R) -> R {
    let mut wait = Backoff::default();
    loop {
        if let Ok(held) = cell.try_borrow() {
            return read(&*held);
        }
        wait.snooze();
    }
}

/// The place of `class` in `ThreadClass::ALL`.
pub(crate) fn class_index(class: ThreadClass) -> u8 {
    let at = ThreadClass::ALL
        .iter()
        .position(|known| *known == class)
        .unwrap_or(0);
    u8::try_from(at).unwrap_or(0)
}

/// An `f64` kept as the bits of an atomic word.
#[inline]
pub(crate) fn real_of(word: &AtomicU64) -> f64 {
    f64::from_bits(word.load(Ordering::Relaxed))
}

/// `fraction` of `period`, in nanoseconds, rounded down after the tolerance of `whole_of`:
/// a part of a duration is rounded down on purpose, a nanosecond at most from the nearest
/// (amendment 26 point 19 (e)).
pub(crate) fn fraction_of(period: NanoDuration, fraction: f64) -> u64 {
    t3dd_base::noise::whole_of(t3dd_base::noise::real(period.0) * fraction)
}

#[cfg(test)]
thread_local! {
    /// The calls of `clear_frame_bits` on this thread, each a read of its own queues and of
    /// the masks: what the tests of the flag of a bit left count.
    pub(crate) static FRAME_BITS_READS: core::cell::Cell<u32> =
        const { core::cell::Cell::new(0) };
}

/// What the participants share: owned by the scheduler and by each worker, through one
/// shared ownership of infrastructure, made at start (§3.8, D1).
pub(crate) struct Shared {
    /// The monotonic clock.
    pub(crate) clock: MonotonicClock,
    /// Where threads come from.
    pub(crate) provider: Box<dyn ThreadProvider>,
    /// The places of participants: `worker_places` workers, then the attached threads.
    pub(crate) slots: Box<[ParticipantSlot]>,
    /// The places of workers (`task.max_participants`).
    pub(crate) worker_places: usize,
    /// Per band, the participants whose queue may hold work.
    pub(crate) band_masks: [ParticipantMask; Band::COUNT],
    /// Per domain of cache, its participants (stealing in one's domain first).
    pub(crate) domain_masks: Box<[ParticipantMask]>,
    /// The global shelves.
    pub(crate) globals: GlobalQueues,
    /// The reserve of tasks.
    pub(crate) pool: TaskPool,
    /// Sleep, wake, spin, the keeper of time.
    pub(crate) sleep: Sleep,
    /// The values that move while it runs.
    pub(crate) tunables: Tunables,
    /// The threads of the scheduler.
    pub(crate) threads: ThreadRegistry,
    /// The speed probe and the measure of the ratio of the levels.
    pub(crate) throttle: Throttle,
    /// The session of the performance hint, held by its one owner, the keeper of time
    /// (§3.23 point 3, amendment 6 point 4), between two of its rests.
    pub(crate) perf_hint: BoundedQueue<PerfHintSession>,
    /// What reaches the owner of the session: a target, a duration
    /// (`task.perf_hint.queue_slots`).
    pub(crate) perf_hint_inbox: BoundedQueue<PerfHintMessage>,
    /// The reports in `perf_hint_inbox` that wake its owner: its places times
    /// `task.perf_hint.wake_fill_fraction`, rounded up, made at start.
    pub(crate) perf_hint_wake_at: usize,
    /// A new sink, until the owner takes it: one place; a newer one replaces it.
    pub(crate) perf_hint_sink: BoundedQueue<Box<dyn PerfHintSink>>,
    /// `task.perf_hint` changed: the owner closes or reopens the session.
    pub(crate) perf_hint_switch: AtomicBool,
    /// What the session said (`PerfHintState`, by its place): a report is posted only while
    /// it is active, one test per report.
    pub(crate) perf_hint_state: AtomicU8,
    /// The number of the stage: each participant reads it once per task (§3.16).
    pub(crate) stage_epoch: CacheAligned<AtomicU64>,
    /// The runs of a frame band open now (lot L3 opens and closes them).
    pub(crate) runs_open: CacheAligned<AtomicU32>,
    /// The blocking tasks running now.
    pub(crate) running_blocking: CacheAligned<AtomicU32>,
    /// The scheduler stops: workers leave.
    pub(crate) stopping: AtomicBool,
    /// The workers started and not yet left.
    pub(crate) live_workers: AtomicU32,
    /// The gate the workers wait at before their loop, opened by the start.
    pub(crate) gate_open: AtomicBool,
    /// The thread that waits for the workers (the start, the stop): off the frame, under an
    /// ordinary lock, so that the one who stops is always the one woken.
    pub(crate) waiter: Mutex<Option<Thread>>,
    /// Whether a thread waits for the workers now (the start, the stop): read before the
    /// lock of `waiter`, which is taken only then — never on the path of a frame.
    pub(crate) waiter_waits: AtomicBool,
    /// The attached main thread, plus one; 0 when none.
    pub(crate) main_participant: AtomicU64,
    /// The tag of the arenas.
    pub(crate) account: MemoryAccount,
    /// `memory.arena.initial_bytes`.
    pub(crate) arena_initial_bytes: usize,
    /// The lock of the writers of the policy of the arenas, and the policy they wrote last:
    /// `Scheduler::apply` only, off the frame. A worker never takes it: it reads
    /// `arena_words`.
    pub(crate) arena_policy: Mutex<ArenaPolicy>,
    /// The policy each arena of a worker takes at its next rest once its sequence moved
    /// (`memory.arena.retention`, `memory.arena.high_water_window_s`): read without a lock.
    pub(crate) arena_words: arena_words::ArenaPolicyWords,
    /// `task.rule.*`, read at start: the rule of the numbers of workers played again on each
    /// new topology with them.
    pub(crate) worker_rules: WorkerRules,
    /// What threads are made with, read at their creation.
    pub(crate) creation: Mutex<CreationRules>,
    /// The topology the families follow: off the frame (start, apply, the probe at rest).
    pub(crate) topology: Mutex<CpuTopology>,
    /// What the rule of §3.3 gave on it: the domains and the units of each worker.
    pub(crate) plan: Mutex<WorkerPlan>,
    /// The workers of frame that took their place and wait at the gate: what the start waits
    /// for — never a worker of a low class, which a loaded machine may keep off the cores for
    /// long (amendment 17 point 1).
    pub(crate) ready: AtomicU32,
    /// The two workers of the calibration of the spinning: pinger plus one in the high
    /// half, ponger plus one in the low half; 0 when none.
    pub(crate) calibration_roles: AtomicU64,
    /// A calibration of the wake is wanted in play — the workers of the frame came to two, or
    /// one asked in play measured nothing —: a worker of the frame at its rest asks it again
    /// while no cost is known.
    pub(crate) calibration_wanted: AtomicBool,
    /// The calibration of the roles was asked in play (`ask_wake_calibration`), not by the
    /// start: its pinger throws only while no work of a frame is in flight, its ponger answers
    /// only once the pinger threw.
    pub(crate) calibration_in_play: AtomicBool,
    /// That a calibration asked in play measured nothing was said: once.
    pub(crate) calibration_failure_said: AtomicBool,
    /// The rules of the start: the calibration, the classes of the attached threads.
    pub(crate) rules: StartRules,
    /// The fact `clock.resolution_ns`.
    pub(crate) clock_resolution: NanoDuration,
    /// The graphs and the ports of end (lot L3, amendment 12 point 1).
    pub(crate) graphs: crate::graph::GraphRuntime,
    /// The lanes (lot L4, amendment 21 point 1).
    pub(crate) lanes: crate::lane::LaneTable,
    /// The timers (lot L4).
    pub(crate) timers: crate::timer::TimerTable,
    /// The background jobs (lot L4).
    pub(crate) jobs: crate::job::JobTable,
    /// The changes the topics tell, and the request of a rereading (lot L5, amendment 25
    /// points 2 and 5).
    pub(crate) signals: crate::diagnostics::TaskSignals,
    /// The priming tasks, played once on each thread that runs tasks (§3.11).
    pub(crate) priming: crate::priming::PrimingTable,
}

impl Shared {
    /// Whether the counters count.
    #[inline]
    pub(crate) fn counting(&self) -> bool {
        self.tunables.counting()
    }

    /// The participants that may run tasks: workers and attached threads.
    #[inline]
    pub(crate) fn participant_count(&self) -> usize {
        self.slots.len()
    }

    /// The place of participant kept for the thread of the timekeeper: the last, out of the
    /// count of `task.attached_participants_max` (amendment 38).
    #[inline]
    pub(crate) fn timekeeper_slot(&self) -> usize {
        self.slots
            .len()
            .saturating_sub(crate::commands::TIMEKEEPER_PLACES as usize)
    }

    /// The place of participant kept for the conductor's player: just before the place of the
    /// timekeeper, out of the count of `task.attached_participants_max` (`frame.md` amendment
    /// 34).
    #[inline]
    pub(crate) fn player_slot(&self) -> usize {
        self.timekeeper_slot()
            .saturating_sub(crate::commands::CONDUCTOR_PLAYER_PLACES as usize)
    }

    /// The places of the attached threads: past the workers, before the places kept.
    #[inline]
    pub(crate) fn attached_places(&self) -> core::ops::Range<usize> {
        self.worker_places..self.player_slot()
    }

    /// Whether work of a frame is in flight (§3.25 point 3): a run of a frame band open, a
    /// task of a frame queued, or a participant that holds one.
    pub(crate) fn frame_in_flight(&self) -> bool {
        if self.runs_open.load(Ordering::Acquire) > 0 || self.frame_waiting() {
            return true;
        }
        self.slots.iter().any(|slot| {
            slot.state
                .running_band(Ordering::Acquire)
                .is_some_and(Band::is_frame)
        })
    }

    /// Whether a task of a frame waits in a queue of the two bands of a frame, for the readers
    /// of the background that ask at every element (amendment 25 point 18). The masks first:
    /// while a run is open, a bit posed is taken for work at once — the two masks and
    /// `runs_open`, never the queue of a frame worker, whose lines it writes during the image,
    /// nor a global shelf. Otherwise the global shelves, by whether they are empty. Between
    /// runs, no run writes the participants' queues: the queue behind each bit posed is read,
    /// so that a bit left on an empty queue (a frame worker that took back its last task and
    /// found no work since, a worker of service that no longer helps the frame) says nothing.
    /// Only the bands whose mask was seen marked, or not read (`Frame` when `Urgent` is
    /// marked), are walked, and no mask is asked again whether it is empty (amendment 25 point
    /// 19).
    #[inline]
    pub(crate) fn frame_queued(&self) -> bool {
        let urgent = !self.band_masks[Band::Urgent.index()].is_empty(Ordering::Acquire);
        // The mask of `Frame` is read only when that of `Urgent` is empty; unread, it counts
        // as marked, and is walked between runs.
        let marked = urgent || !self.band_masks[Band::Frame.index()].is_empty(Ordering::Acquire);
        if marked && self.runs_open.load(Ordering::Acquire) > 0 {
            return true;
        }
        let shelves = [Band::Urgent, Band::Frame]
            .iter()
            .any(|band| !self.globals.is_empty(crate::queue::Shelf::Band(*band)));
        shelves
            || (urgent && take::queues_hold(self, Band::Urgent, 1))
            || (marked && take::queues_hold(self, Band::Frame, 1))
    }

    /// Whether a task of a frame waits, the queue behind each bit of the masks read: what a
    /// participant about to sleep and the service point ask, off the image (lot L5).
    pub(crate) fn frame_waiting(&self) -> bool {
        take::band_has(self, Band::Urgent) || take::band_has(self, Band::Frame)
    }

    /// The bits of the bands of a frame of participant `place` removed where its own queue is
    /// empty: by the owner alone, which alone adds to its queue, so that a bit is never missing
    /// for a queue that has work. What an attached thread does when its wait ends on a task
    /// it took back itself from its own queue, without the empty take that removes the bit.
    /// Gives whether a queue still holds a task, its bit left posed.
    pub(crate) fn clear_frame_bits(&self, place: usize) -> bool {
        #[cfg(test)]
        FRAME_BITS_READS.with(|reads| reads.set(reads.get() + 1));
        let Some(slot) = self.slots.get(place) else {
            return false;
        };
        let mut left = false;
        for band in [Band::Urgent, Band::Frame] {
            if slot.queues[band.index()].len() == 0 {
                self.band_masks[band.index()].remove_owned(place);
            } else {
                left = true;
            }
        }
        left
    }

    /// The workers wanted in `family`: one relaxed read.
    #[inline]
    pub(crate) fn family_size(&self, family: Family) -> u32 {
        self.tunables.wanted[family.index()].load(Ordering::Relaxed)
    }

    /// The workers of `family` started now.
    pub(crate) fn workers_of(&self, family: Family) -> u32 {
        let count = self.slots[..self.worker_places]
            .iter()
            .filter(|slot| {
                slot.occupant().family() == Some(family) && !slot.state.departure_asked()
            })
            .count();
        u32::try_from(count).unwrap_or(u32::MAX)
    }
}

/// Poses `class` on the calling thread, first, then reads it back (§3.4), and records what
/// the system took in place `place` of the list of threads; a class refused or taken lower
/// marks the thread `refused` and is written to the journal, never silently. The read back.
pub(crate) fn take_class(shared: &Shared, place: usize, class: ThreadClass) -> ReadBack {
    let (read_back, refused, refusal) =
        class_outcome(apply_class_to_current_thread(class), current_thread_class);
    // A real-time class of sound refused takes its fallback (amendment 25 point 4): the
    // highest class that stays among the classes of the system, unless the author chose
    // otherwise; posed and read back, and both kept in the record of the thread.
    let fallback = (class == ThreadClass::RealtimeAudio && refused)
        .then(|| lock(&shared.creation).audio_fallback);
    let read_back = match fallback {
        Some(fallback) => match apply_class_to_current_thread(fallback) {
            Ok(ClassReport { read_back, .. }) => read_back,
            Err(_) => current_thread_class(),
        },
        None => read_back,
    };
    shared.threads.update(place, |record| {
        record.requested = class;
        record.read_back = read_back;
        record.state = if refused {
            ThreadState::Refused
        } else {
            ThreadState::Ok
        };
        record.refusal = refusal;
        record.fallback = fallback;
    });
    if refused {
        shared.signals.raise(
            crate::diagnostics::Signal::ClassRefused,
            crate::diagnostics::pair_word(
                u32::try_from(place).unwrap_or(u32::MAX),
                u32::from(class_index(class)),
            ),
        );
        t3dd_journal::journal!(
            warn,
            "task",
            "the class {} asked for a thread of the scheduler was not taken: it goes on with what the system took",
            class.name()
        );
    }
    read_back
}

/// What posing a class gave, as the record of the thread keeps it: the class read back,
/// whether it was refused, and why. A class taken lower than asked is a refusal, said
/// (amendment 25 point 15); `now` reads the class of the thread when the call failed.
fn class_outcome(
    posed: Result<ClassReport, TopologyError>,
    now: impl FnOnce() -> ReadBack,
) -> (ReadBack, bool, Option<ClassRefusal>) {
    match posed {
        Ok(ClassReport {
            read_back: read_back @ ReadBack::Differs(_),
            ..
        }) => (read_back, true, Some(ClassRefusal::TakenLower)),
        Ok(ClassReport { read_back, .. }) => (read_back, false, None),
        Err(TopologyError::ClassRefused { refusal, .. }) => (now(), true, Some(refusal)),
        Err(_) => (now(), true, Some(ClassRefusal::SystemFailed)),
    }
}

/// A machine given rather than read, for the tests of the crate: one level per
/// `(label, cores)`.
#[cfg(test)]
pub(crate) fn given_machine(levels: &[(&str, u16)]) -> Result<CpuTopology, TaskError> {
    let description = t3dd_topology::TopologyDescription::of_levels(
        levels
            .iter()
            .map(|&(label, cores)| t3dd_topology::LevelDescription::cores(label, cores))
            .collect(),
        128,
        16_384,
    );
    Ok(CpuTopology::from_description(&description)?)
}

#[cfg(test)]
mod class_tests {
    use t3dd_topology::ClassMechanism;

    use super::*;

    #[test]
    fn a_class_taken_lower_is_a_refusal_said() {
        let report = |read_back| ClassReport {
            requested: ThreadClass::Critical,
            read_back,
            mechanism: ClassMechanism::Other,
        };
        let now = || ReadBack::NotReadable;
        assert_eq!(
            class_outcome(Ok(report(ReadBack::Exact(ThreadClass::Critical))), now),
            (ReadBack::Exact(ThreadClass::Critical), false, None)
        );
        assert_eq!(
            class_outcome(Ok(report(ReadBack::Differs(ThreadClass::Standard))), now),
            (
                ReadBack::Differs(ThreadClass::Standard),
                true,
                Some(ClassRefusal::TakenLower)
            )
        );
        let refused = TopologyError::ClassRefused {
            class: ThreadClass::Critical,
            refusal: ClassRefusal::NotPermitted,
        };
        assert_eq!(
            class_outcome(Err(refused), now),
            (
                ReadBack::NotReadable,
                true,
                Some(ClassRefusal::NotPermitted)
            )
        );
    }
}
