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
mod loop_player;
mod perf_hint;
mod post;
mod rest;
pub(crate) use rest::gone_at_rest;
mod scheduler;
mod take;
#[cfg(any(test, all(feature = "test-support", debug_assertions)))]
mod test_waits;
mod throttle;
mod worker;

use core::sync::atomic::{AtomicBool, AtomicI64, AtomicU8, AtomicU32, AtomicU64, Ordering};
use std::sync::Mutex;
use std::task::Waker;
use std::thread::Thread;

use atomic_refcell::AtomicRefCell;
use t3dd_alloc::settings::ArenaPolicy;
use t3dd_alloc::{CacheAligned, MemoryAccount, WorkerArena};
use t3dd_base::sync::MutexThroughPoison;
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
pub(crate) use loop_player::PlayingLoop;
use loop_player::wake_loops;
pub use loop_player::{LoopPlayer, LoopSleep};
pub use perf_hint::{NoPerfHint, OsThreadId, PerfHintSink, PerfHintState};
pub use scheduler::{
    ApplyReport, CalibrationReport, LevelMeasureReport, Scheduler, SchedulerControl,
    SchedulerStatus, SpinCalibration, StopReport, TaskHandle, WorkerArenaCounts, WorkerCounts,
};
pub use throttle::{Hysteresis, ThrottleReading};

pub(crate) use attached::{attach_main, attach_timekeeper};
pub(crate) use caller::refuse_wait;
pub(crate) use perf_hint::{PerfHintMessage, PerfHintSession};
pub(crate) use post::{
    Inboxed, Poster, Route, notify_shelf, post_fixed_outside, post_ref, push_to_inbox,
    waited_posted, waited_shelf,
};
pub(crate) use scheduler::{CALIBRATION_WORKERS_LEAST, close_frame_run, timekeeper_ended};
pub(crate) use take::Seeker;
// The rule of who takes an indivisible step, read by the model of the wakes too.
#[cfg(test)]
pub(crate) use take::indivisible_takeable_by;
pub(crate) use take::{SleeperWork, release_blocking_place, sleeper_work};
#[cfg(any(test, all(feature = "test-support", debug_assertions)))]
pub(crate) use test_waits::wait_let_go;
#[cfg(test)]
pub(crate) use test_waits::{service_asleep, until};
pub(crate) use throttle::Throttle;
#[cfg(test)]
pub(crate) use throttle::{NO_MEASURE, epoch_to_close};
#[cfg(test)]
pub(crate) use worker::tests::hold_at_point;
pub(crate) use worker::{WAITED_ROLE, unpark_participant};
// Read only by the aids of the tests, which name a worker by its thread.
#[cfg(any(test, all(feature = "test-support", debug_assertions)))]
pub(crate) use worker::WORKER_THREAD_PREFIX;
// Given only by the aids of the tests (`start_with_service_held_before_its_class`).
#[cfg(any(test, all(feature = "test-support", debug_assertions)))]
pub(crate) use scheduler::SERVICE_HELD_BEFORE_CLASS_AT_BIRTH;
pub(crate) use worker::{in_task_zone, run_pooled};
// What a helper of preparation runs and how it leaves, as a worker (`docs/specs/P1-coeur-du-moteur/005-ordonnanceur-de-taches/001-ordonnanceur-sommaire-et-validation.md` amendment
// 72 point 4).
pub(crate) use caller::WorkerThread;
pub(crate) use scheduler::wake_waiter;
pub(crate) use take::{Found, indivisible_takeable};
pub(crate) use worker::{
    Frontier, Life, Stage, give_back_place, leave, name_for_profiler, run_found,
};

use crate::atomics::{AtomicWord, Atomics, Backoff, Hardware};
use crate::counters::Counters;
use crate::fixed::TaskPool;
use crate::queue::{Band, GlobalQueues, ParticipantMask, Shelf, StealQueue};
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

t3dd_base::define_choice_table!(Family { Frame, Service });

impl Family {
    /// The families: the length of every table kept per family.
    pub const COUNT: usize = Self::ALL.len();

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

/// Fixed (structure): what occupies a place of participant, by the byte its place stores: its
/// rank (`byte`).
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
pub(crate) enum Occupant {
    /// Nobody.
    Free,
    /// A worker of the frame family.
    FrameWorker,
    /// A worker of the service family.
    ServiceWorker,
    /// An attached thread that participates.
    AttachedParticipant,
    /// The attached main thread: its inbox only.
    AttachedMain,
    /// A waited worker (`docs/specs/P1-coeur-du-moteur/005-ordonnanceur-de-taches/001-ordonnanceur-sommaire-et-validation.md`): a member of the service family, at
    /// `task.waited_class`, that takes the shelf of the waited steps alone.
    WaitedWorker,
    /// A helper of preparation (`docs/specs/P1-coeur-du-moteur/005-ordonnanceur-de-taches/001-ordonnanceur-sommaire-et-validation.md`): no family; it takes the shelf
    /// of preparation alone, in a place reserved for it after the places of the families.
    PreparationHelper,
}

t3dd_base::define_choice_table!(pub(crate) Occupant {
    Free,
    FrameWorker,
    ServiceWorker,
    AttachedParticipant,
    AttachedMain,
    WaitedWorker,
    PreparationHelper
} read byte);

impl Occupant {
    /// From its stored value (`byte`); nobody for a byte no occupant has.
    #[inline]
    pub(crate) fn from_u8(value: u8) -> Self {
        Self::from_byte(value).unwrap_or(Self::Free)
    }

    /// The family of a worker: a waited worker is one of the service family (`docs/specs/P1-coeur-du-moteur/005-ordonnanceur-de-taches/001-ordonnanceur-sommaire-et-validation.md`
    /// point 5 (b)), though the rule of the numbers counts it apart (`Occupant::of_family`).
    #[inline]
    pub(crate) fn family(self) -> Option<Family> {
        match self {
            Self::FrameWorker => Some(Family::Frame),
            Self::ServiceWorker | Self::WaitedWorker => Some(Family::Service),
            _ => None,
        }
    }

    /// Whether it lives as a worker: one of a family, or a helper of preparation, which the
    /// stop waits for and the inscription of a priming wakes as a worker (`docs/specs/P1-coeur-du-moteur/005-ordonnanceur-de-taches/001-ordonnanceur-sommaire-et-validation.md`
    /// `docs/specs/P1-coeur-du-moteur/005-ordonnanceur-de-taches/001-ordonnanceur-sommaire-et-validation.md` point 4 (a)).
    #[inline]
    pub(crate) fn lives_as_worker(self) -> bool {
        self.family().is_some() || self == Self::PreparationHelper
    }

    /// The worker the rule of the numbers counts in `family` (§3.3): never a waited worker,
    /// which `task.waited_workers` counts apart.
    #[inline]
    pub(crate) const fn of_family(family: Family) -> Self {
        match family {
            Family::Frame => Self::FrameWorker,
            Family::Service => Self::ServiceWorker,
        }
    }

    /// Whether the stop leaves it at its rest without waiting for it (`docs/specs/P1-coeur-du-moteur/005-ordonnanceur-de-taches/001-ordonnanceur-sommaire-et-validation.md` point 17):
    /// a worker of service, or a waited worker.
    #[inline]
    pub(crate) const fn rests_in_service(self) -> bool {
        matches!(self, Self::ServiceWorker | Self::WaitedWorker)
    }
}

/// Why no waited worker runs (`docs/specs/P1-coeur-du-moteur/005-ordonnanceur-de-taches/001-ordonnanceur-sommaire-et-validation.md` point 5 (f)), as `task.worker.list` says it; stored
/// by its place in `WaitedAbsence::ALL`, the order of the declaration.
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
pub(crate) enum WaitedAbsence {
    /// At least one runs, or is being made.
    None,
    /// `task.service_workers = 0`: no family of service.
    NoServiceWorker,
    /// `task.waited_workers = 0`.
    NoneAsked,
    /// The class of the workers of service is not under `task.waited_class`, nor at
    /// `prompt` (`waited_worker_gains`): a thread more would gain nothing.
    ServiceNotBelow,
    /// The provider gave no thread, or every place of participant is taken.
    NoThread,
    /// The class read back of the waited worker gains nothing beside that of the workers of
    /// service (`waited_worker_gains`).
    ClassRefused,
    /// The growth came from a thread under `task.waited_class`: the thread waits for an
    /// application from a thread high enough.
    WaitingForAHigherCreator,
}

t3dd_base::define_choice_table!(pub(crate) WaitedAbsence {
    None,
    NoServiceWorker,
    NoneAsked,
    ServiceNotBelow,
    NoThread,
    ClassRefused,
    WaitingForAHigherCreator
} read byte);

impl WaitedAbsence {
    /// The reason of a stored value.
    pub(crate) fn of(code: u8) -> Self {
        Self::from_byte(code).unwrap_or(Self::None)
    }

    /// Its name, as `task.worker.list` writes it; empty while a waited worker runs.
    pub(crate) const fn name(self) -> &'static str {
        match self {
            Self::None => "",
            Self::NoServiceWorker => "no_service_worker",
            Self::NoneAsked => "none_asked",
            Self::ServiceNotBelow => "service_class_not_below",
            Self::NoThread => "no_thread",
            Self::ClassRefused => "class_refused",
            Self::WaitingForAHigherCreator => "waiting_for_a_higher_creator",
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
    /// and reads the stop again, so the stop does not wait for it (`docs/specs/P1-coeur-du-moteur/005-ordonnanceur-de-taches/001-ordonnanceur-sommaire-et-validation.md` point 17).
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
    /// When its worker made what it keeps, its arena and its cache (`docs/specs/P1-coeur-du-moteur/005-ordonnanceur-de-taches/001-ordonnanceur-sommaire-et-validation.md`) — `0` not
    /// yet, `1` before the engine posed a class on its thread, `2` after (a worker born under
    /// its own class): what `task.worker.list` says, and the tests read. A helper of preparation
    /// writes `1` there, which the tests alone read.
    pub(crate) provisioned: AtomicU8,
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
    /// Tests only: its worker is held once it counts as searching, before the first look of its
    /// spinning, while this is set: what is posted meanwhile finds it counted, however long the
    /// machine keeps either thread off the cores.
    #[cfg(test)]
    pub(crate) hold_in_search: AtomicBool,
    /// Tests only: its worker is held in its search now.
    #[cfg(test)]
    pub(crate) held_in_search: AtomicBool,
    /// Tests only: its worker is held once its sleep is announced — its bit in the mask of the
    /// sleepers —, before its last look, while this is set: as a loaded machine keeps it off
    /// the cores there.
    #[cfg(test)]
    pub(crate) hold_before_last_look: AtomicBool,
    /// Tests only: its worker is held before its last look now.
    #[cfg(test)]
    pub(crate) held_before_last_look: AtomicBool,
    /// Tests only: its worker is parked — past the last look of its sleep, its sleep counted,
    /// about to park or parked —, set just before it parks and taken off as it wakes: a bit in
    /// the mask of the sleepers alone is posed before that last look, which may still find
    /// work. Set, it may still not sleep an instant: a wake left from a sleep it gave up, or a
    /// deadline of a keeper of time already past, returns its park at once; only its sleeps and
    /// wakes counted unchanged over a while say it sleeps.
    #[cfg(test)]
    pub(crate) parked: AtomicBool,
    /// Tests only: its worker is held once it gave its place back, before its thread ends,
    /// while this is set.
    #[cfg(test)]
    pub(crate) hold_after_leave: AtomicBool,
    /// Tests only: its worker is held after it left now.
    #[cfg(test)]
    pub(crate) held_after_leave: AtomicBool,
    /// Tests only: its worker is held as it leaves, its queues handed over, just before it
    /// gives its place back, while this is set.
    #[cfg(test)]
    pub(crate) hold_giving_back: AtomicBool,
    /// Tests only: its worker is held before it gives its place back now.
    #[cfg(test)]
    pub(crate) held_giving_back: AtomicBool,
    /// Its place in the list of threads, plus one; 0 when none.
    pub(crate) thread_place: AtomicU64,
    /// Its rank in its family: which units `task.pin_workers` gives it.
    pub(crate) rank: AtomicU32,
    /// The bytes of the chunks of its arena, as its thread published them at the end of its last
    /// stage (`SlotState::publish_arena`).
    pub(crate) arena_capacity: AtomicU64,
    /// The most a recent stage of its arena used, published with it.
    pub(crate) arena_high_water: AtomicU64,
    /// The resets of its arena since its creation, published with it.
    pub(crate) arena_resets: AtomicU64,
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

/// The worker of `word` leaves at once, staying or asked to leave: one exchange to `LEAVING`,
/// which a growth that keeps the workers asked to leave (`keep_in`) can no longer undo. The
/// departure it held before: `STAYING`, `ASKED_TO_LEAVE`, or `LEAVING` when it was decided
/// already.
pub(crate) fn leave_at_once_in<A: Atomics>(word: &A::U32) -> u32 {
    match change_word::<A>(word, Ordering::AcqRel, |now| {
        (departure_of(now) != LEAVING).then_some((now & !DEPARTURE_BITS) | LEAVING)
    }) {
        Ok(held) | Err(held) => departure_of(held),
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

    /// The worker leaves at once (`leave_at_once_in`): the departure it held before.
    pub(crate) fn leave_at_once(&self) -> u32 {
        leave_at_once_in::<Hardware>(&self.departure)
    }

    /// Publishes what `arena`, the one of the thread of this place, counts: at its creation and
    /// at the end of a stage, by its own thread, never per task. Each count is written only when
    /// it changed, so that a stage that used nothing dirties no line.
    pub(crate) fn publish_arena(&self, arena: &WorkerArena) {
        let stats = arena.stats();
        let counts = [
            (
                &self.arena_capacity,
                t3dd_base::saturated_u64(stats.capacity_bytes),
            ),
            (
                &self.arena_high_water,
                t3dd_base::saturated_u64(stats.high_water_bytes),
            ),
            (&self.arena_resets, stats.resets),
        ];
        for (published, count) in counts {
            if published.load(Ordering::Relaxed) != count {
                published.store(count, Ordering::Relaxed);
            }
        }
    }

    /// The band of the task it runs, its mark `running` read with `order`: none when it runs
    /// none.
    #[inline]
    pub(crate) fn running_band(&self, order: Ordering) -> Option<Band> {
        usize::from(self.running.load(order))
            .checked_sub(1)
            .and_then(Band::from_rank)
    }
}

/// The thread of a place, and what wakes it.
pub(crate) struct PlacedThread {
    thread: Thread,
    /// What ends the sleep of a loop whose player holds the place: a loop may sleep otherwise than
    /// on the park of its thread. None for any other participant.
    of_loop: Option<Waker>,
}

impl PlacedThread {
    /// The calling thread, which sleeps on its park alone.
    pub(crate) fn current() -> Self {
        Self {
            thread: std::thread::current(),
            of_loop: None,
        }
    }

    /// The calling thread, whose loop `waker` wakes.
    pub(crate) fn of_loop(waker: Waker) -> Self {
        Self {
            of_loop: Some(waker),
            ..Self::current()
        }
    }

    /// Wakes it: its park, and the sleep of its loop. Allocates nothing.
    #[inline]
    pub(crate) fn wake(&self) {
        self.thread.unpark();
        if let Some(waker) = &self.of_loop {
            waker.wake_by_ref();
        }
    }

    /// The thread, as the tests tell two apart.
    #[cfg(test)]
    pub(crate) fn id(&self) -> std::thread::ThreadId {
        self.thread.id()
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
    /// The number of the attachment whose inbox the place holds (`Shared::attachments`): written
    /// before the inbox is put, read under a borrow of the inbox, so that a task bound to a
    /// thread that left never reaches the thread attached to the place after it.
    pub(crate) attachment: AtomicU64,
    /// What others read of it.
    pub(crate) state: CacheAligned<SlotState>,
    /// Its thread, to wake it.
    pub(crate) thread: AtomicRefCell<Option<PlacedThread>>,
    /// Its counters.
    pub(crate) counters: Counters,
    /// Held by the worker of the place while a stop may wait for it: from the first act of its
    /// thread until it counts as gone — its mark of rest posed once the stop is written, its cache
    /// clean of every installation, or just after it gives its place back —, never longer, so that
    /// neither a stop nor a worker born again on the place waits on a thread that only ends. Never
    /// taken by anyone else on the way of a task or of an image. A stop that waits for the worker
    /// waits on it: under macOS, the standard library locks it by the lock of the system threads
    /// (`_pthread_mutex_lock`, read with Rust 1.100.0), whose waiter lends its class to the holder,
    /// so that the worker runs at the class of the stop — a worker of the service at `idle` is
    /// never kept off the cores by its class, under a load of other programs, while the stop waits
    /// for it. That lending comes from the lock the library picks, not from this code: a library
    /// that moved to a lock without an owner would lose it. Under the other systems, no class is
    /// lent: the wait is the same as a park, woken as the worker counts gone.
    pub(crate) life: Mutex<()>,
}

impl ParticipantSlot {
    fn new(local_slots: u32) -> Self {
        let life = Mutex::new(());
        // The lock of the system behind it is made at its first lock — under macOS a box of the
        // standard library, read with Rust 1.100.0 —: taken once here, at the start, off the
        // frame, so that a worker born late, into a stop or into a process that runs on,
        // allocates nothing for it (`docs/specs/P1-coeur-du-moteur/005-ordonnanceur-de-taches/001-ordonnanceur-sommaire-et-validation.md` point 13).
        drop(life.locked());
        Self {
            queues: core::array::from_fn(|_| StealQueue::new(local_slots)),
            inbox: AtomicRefCell::new(None),
            attachment: AtomicU64::new(0),
            state: CacheAligned(SlotState {
                occupant: AtomicU8::new(Occupant::Free.byte()),
                departure: AtomicU32::new(STAYING),
                played: AtomicU64::new(0),
                running: AtomicU8::new(0),
                resting: AtomicBool::new(false),
                domain: AtomicU32::new(NO_DOMAIN),
                os_id: AtomicU64::new(0),
                #[cfg(test)]
                arena_sequence: AtomicU64::new(0),
                provisioned: AtomicU8::new(0),
                #[cfg(test)]
                hold_at_rest: AtomicBool::new(false),
                #[cfg(test)]
                held_at_rest: AtomicBool::new(false),
                #[cfg(test)]
                hold_after_sleep: AtomicBool::new(false),
                #[cfg(test)]
                held_after_sleep: AtomicBool::new(false),
                #[cfg(test)]
                hold_in_search: AtomicBool::new(false),
                #[cfg(test)]
                held_in_search: AtomicBool::new(false),
                #[cfg(test)]
                hold_before_last_look: AtomicBool::new(false),
                #[cfg(test)]
                held_before_last_look: AtomicBool::new(false),
                #[cfg(test)]
                parked: AtomicBool::new(false),
                #[cfg(test)]
                hold_after_leave: AtomicBool::new(false),
                #[cfg(test)]
                held_after_leave: AtomicBool::new(false),
                #[cfg(test)]
                hold_giving_back: AtomicBool::new(false),
                #[cfg(test)]
                held_giving_back: AtomicBool::new(false),
                thread_place: AtomicU64::new(0),
                rank: AtomicU32::new(0),
                arena_capacity: AtomicU64::new(0),
                arena_high_water: AtomicU64::new(0),
                arena_resets: AtomicU64::new(0),
            }),
            thread: AtomicRefCell::new(None),
            counters: Counters::new(),
            life,
        }
    }

    /// Whether its hold of life (`life`) is held by its worker now: a try, never a wait.
    pub(crate) fn life_held(&self) -> bool {
        self.life.try_locked().is_none()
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
    /// (`DedicatedRole::index`, `docs/specs/P1-coeur-du-moteur/005-ordonnanceur-de-taches/001-ordonnanceur-sommaire-et-validation.md` point 10).
    pub(crate) dedicated_classes: [ThreadClass; DedicatedRole::COUNT],
    /// `task.realtime_audio_fallback_class` (`docs/specs/P1-coeur-du-moteur/005-ordonnanceur-de-taches/001-ordonnanceur-sommaire-et-validation.md` point 4).
    pub(crate) audio_fallback: ThreadClass,
    /// `task.stack_bytes.dedicated.<role>`, a stack per role, by the place of the role.
    pub(crate) dedicated_stacks: [usize; DedicatedRole::COUNT],
    /// `task.stack_bytes.frame` and `.service`.
    pub(crate) stack_bytes: [usize; Family::COUNT],
    /// `task.attached_inbox_slots`.
    pub(crate) inbox_slots: u32,
    /// `task.service.timer_slack_us` (lot L4, `docs/specs/P1-coeur-du-moteur/005-ordonnanceur-de-taches/001-ordonnanceur-sommaire-et-validation.md` point 14).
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
    /// `task.service.start_wait_ms`: the longest the start waits for its workers of service.
    pub(crate) service_wait: NanoDuration,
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
    /// The class of each family, by its rank (`ThreadClass::rank`).
    pub(crate) class: [AtomicU8; Family::COUNT],
    /// `task.conductor_class`, by its rank (`ThreadClass::rank`): the conductor and the
    /// attached threads that participate.
    pub(crate) attached_class: AtomicU8,
    /// `task.timekeeper_class`, by its rank (`ThreadClass::rank`): the thread of the
    /// timekeeper compares it with its own at each wake (`docs/specs/P1-coeur-du-moteur/005-ordonnanceur-de-taches/001-ordonnanceur-sommaire-et-validation.md` point 6
    /// (a)).
    pub(crate) timekeeper_class: AtomicU8,
    /// `task.waited_class`, the class of the workers of service and the application that wrote
    /// them, in one word (`WaitedClasses`): each waited worker poses the first again at its next
    /// wake once `class_epoch` moved (`docs/specs/P1-coeur-du-moteur/005-ordonnanceur-de-taches/001-ordonnanceur-sommaire-et-validation.md` point 5 (b)), judges it against the second,
    /// and names the third when it refuses it (`docs/specs/P1-coeur-du-moteur/005-ordonnanceur-de-taches/001-ordonnanceur-sommaire-et-validation.md`).
    pub(crate) waited_classes: AtomicU64,
    /// The waited workers applied (`task.waited_workers`, `docs/specs/P1-coeur-du-moteur/005-ordonnanceur-de-taches/001-ordonnanceur-sommaire-et-validation.md`): what `WorkerCounts`
    /// and `task.workers.changed` give.
    pub(crate) wanted_waited: AtomicU32,
    /// `task.waited_job_budget_ms`, in nanoseconds: read at each step a waited worker plays
    /// (`docs/specs/P1-coeur-du-moteur/005-ordonnanceur-de-taches/001-ordonnanceur-sommaire-et-validation.md` point 5 (e)).
    pub(crate) waited_budget_ns: AtomicU64,
    /// Moved by each change of class: a worker poses its class again at its next rest, an
    /// attached thread at its next call.
    pub(crate) class_epoch: AtomicU64,
    /// `task.pin_workers`, by its rank (`Placement::rank`).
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
        class_at(self.class[family.rank()].load(Ordering::Relaxed))
    }

    /// The class of the conductor and of the attached threads that participate.
    pub(crate) fn attached_class(&self) -> ThreadClass {
        class_at(self.attached_class.load(Ordering::Relaxed))
    }

    /// The class of the thread of the timekeeper.
    pub(crate) fn timekeeper_class(&self) -> ThreadClass {
        class_at(self.timekeeper_class.load(Ordering::Relaxed))
    }

    /// The class of the waited workers.
    pub(crate) fn waited_class(&self) -> ThreadClass {
        self.waited_classes().waited
    }

    /// What a waited worker reads of the settings, in one load: the classes and the application
    /// that wrote them, never two applications mixed. Relaxed: one word holds the three, and
    /// the epoch of the class read before it with `Acquire` gives a word as recent as its own.
    pub(crate) fn waited_classes(&self) -> WaitedClasses {
        WaitedClasses::of(self.waited_classes.load(Ordering::Relaxed))
    }

    /// The placement of the workers.
    pub(crate) fn placement(&self) -> Placement {
        Placement::from_byte(self.placement.load(Ordering::Relaxed)).unwrap_or(Placement::Off)
    }

    /// Whether the counters count.
    #[inline]
    pub(crate) fn counting(&self) -> bool {
        self.counters.load(Ordering::Relaxed)
    }
}

/// The class of rank `rank` (`ThreadClass::byte`, what an atomic of a class stores).
fn class_at(rank: u8) -> ThreadClass {
    ThreadClass::from_byte(rank).unwrap_or(ThreadClass::Standard)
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

/// Fixed (structure): the bits of a class in the word of the classes of the waited workers.
const CLASS_BITS: u32 = 8;

/// Fixed (structure): the bits of the number of an application in the same word, those the two
/// classes leave: 48, numbers up to 2^48 - 1, about 2.8 * 10^14. An application of the settings
/// resolves the rules, takes locks and writes every tunable — tens of microseconds at least —:
/// one each microsecond without a pause would take about nine years to pass that number, so it
/// is never reached, and the number never wraps over the classes beside it.
const APPLICATION_BITS: u32 = u64::BITS - APPLICATION_AT;

/// Fixed (structure): where the number of an application begins in the word of the classes of
/// the waited workers, past the two classes.
const APPLICATION_AT: u32 = 2 * CLASS_BITS;

/// What a waited worker reads of the settings (`docs/specs/P1-coeur-du-moteur/005-ordonnanceur-de-taches/001-ordonnanceur-sommaire-et-validation.md`), written whole by an application
/// (`tune`) in one word: the class it poses, the class of the workers of service it must stand
/// above, and the number of the application that wrote the two (`Shared::begin_application`).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct WaitedClasses {
    /// `task.waited_class`.
    pub(crate) waited: ThreadClass,
    /// The class of the workers of service.
    pub(crate) service: ThreadClass,
    /// The application that wrote them.
    pub(crate) application: u64,
}

impl WaitedClasses {
    /// The word that holds them: the waited class in the low bits, then the class of the
    /// service, then the number of the application, on its `APPLICATION_BITS`.
    pub(crate) fn word(self) -> u64 {
        u64::from(self.waited.byte())
            | (u64::from(self.service.byte()) << CLASS_BITS)
            | ((self.application & ((1 << APPLICATION_BITS) - 1)) << APPLICATION_AT)
    }

    /// What `word` holds.
    pub(crate) fn of(word: u64) -> Self {
        let mask = (1 << CLASS_BITS) - 1;
        let class = |at: u32| class_at(u8::try_from((word >> at) & mask).unwrap_or(0));
        Self {
            waited: class(0),
            service: class(CLASS_BITS),
            application: word >> APPLICATION_AT,
        }
    }
}

/// An `f64` kept as the bits of an atomic word.
#[inline]
pub(crate) fn real_of(word: &AtomicU64) -> f64 {
    f64::from_bits(word.load(Ordering::Relaxed))
}

/// `fraction` of `period`, in nanoseconds, rounded down after the tolerance of `whole_of`:
/// a part of a duration is rounded down on purpose, a nanosecond at most from the nearest
/// (`docs/specs/P1-coeur-du-moteur/005-ordonnanceur-de-taches/001-ordonnanceur-sommaire-et-validation.md` point 19 (e)).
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
    /// The places of participants: `worker_places` workers — the families and the waited workers,
    /// then the helpers of preparation —, then the attached threads.
    pub(crate) slots: Box<[ParticipantSlot]>,
    /// The places of workers: those of `task.max_participants`, then those of the waited
    /// workers asked at start (`waited_places`).
    pub(crate) worker_places: usize,
    /// The places of the two families and of the waited workers, the first of `worker_places`:
    /// the places of the helpers of preparation follow them, never taken by a worker.
    pub(crate) family_places: usize,
    /// The window of preparation and its helpers (`docs/specs/P1-coeur-du-moteur/005-ordonnanceur-de-taches/001-ordonnanceur-sommaire-et-validation.md`).
    pub(crate) preparation: crate::preparation::PreparationState,
    /// The places reserved at start for the waited workers (`task.waited_workers` then,
    /// `docs/specs/P1-coeur-du-moteur/005-ordonnanceur-de-taches/001-ordonnanceur-sommaire-et-validation.md` point 1): never more waited workers at once, so that
    /// they never take a place of the two families.
    pub(crate) waited_places: usize,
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
    /// (§3.23 point 3, `docs/specs/P1-coeur-du-moteur/005-ordonnanceur-de-taches/001-ordonnanceur-sommaire-et-validation.md` point 4), between two of its rests.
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
    /// The blocking tasks running now, the steps the waited workers play among them (amendment
    /// 42 point 5 (d)).
    pub(crate) running_blocking: CacheAligned<AtomicU32>,
    /// The waited workers free — asleep, or searching —: while it is above zero, the other
    /// workers of service leave the shelf of the waited steps to them (`docs/specs/P1-coeur-du-moteur/005-ordonnanceur-de-taches/001-ordonnanceur-sommaire-et-validation.md` point 5
    /// (c), (h)).
    pub(crate) waited_free: CacheAligned<AtomicU32>,
    /// The tokens of the shelf of the blocking waited steps posted and not taken yet, those of
    /// its list of resumes among them (`docs/specs/P1-coeur-du-moteur/005-ordonnanceur-de-taches/001-ordonnanceur-sommaire-et-validation.md` point 5 (d)). Signed: a take may come
    /// between the push of a token and its count (P1 before P2) and leave it a moment at -1;
    /// every reader takes a count at or under zero for none (`Shared::waited_pending`).
    pub(crate) waited_pending: CacheAligned<AtomicI64>,
    /// The same count for the shelf of the waited steps that do not block, which hold no place
    /// of the cap.
    pub(crate) waited_uncapped_pending: CacheAligned<AtomicI64>,
    /// The blocking shelf of the waited steps is looked at first by the next take: raised by a
    /// take of the shelf that does not block, lowered by a take of the blocking one, so a flow
    /// of work that does not block never keeps a blocking waited step from a free place of the
    /// cap past a take per taker (`take_waited_token`). Relaxed: an order of looks, which no
    /// wake reads; written only when it changes.
    pub(crate) waited_blocking_first: CacheAligned<AtomicBool>,
    /// The waited workers alive and not leaving: the work a person waits for (the steps of the
    /// jobs of priority `Interactive`, the tasks posted `TaskTraits::waited`) goes to the shelf
    /// of the waited steps only while one is (`docs/specs/P1-coeur-du-moteur/005-ordonnanceur-de-taches/001-ordonnanceur-sommaire-et-validation.md` point 5 (f), `docs/specs/P1-coeur-du-moteur/005-ordonnanceur-de-taches/001-ordonnanceur-sommaire-et-validation.md`).
    pub(crate) waited_live: AtomicU32,
    /// The waited workers running a step now: while fewer than those alive, one is free or
    /// searching — it takes a step a person waits for of preparation, and the helpers leave it
    /// to it (ordonnanceur `docs/specs/P1-coeur-du-moteur/005-ordonnanceur-de-taches/001-ordonnanceur-sommaire-et-validation.md`, round 5 point 1). Written by the waited workers only.
    pub(crate) waited_running: CacheAligned<AtomicU32>,
    /// The waited workers that came into their turns, counted once each when their first take
    /// ended — counted free again when it found nothing — and never taken back: what the start
    /// waits for (`docs/specs/P1-coeur-du-moteur/005-ordonnanceur-de-taches/001-ordonnanceur-sommaire-et-validation.md` and `docs/specs/P1-coeur-du-moteur/005-ordonnanceur-de-taches/001-ordonnanceur-sommaire-et-validation.md`), a count that only grows, whatever they take after.
    pub(crate) waited_entered: AtomicU32,
    /// The waited workers counted in `waited_entered` that left since, counted before they leave
    /// the living (`waited_leaves`): those that came and still live are the difference.
    pub(crate) waited_entered_gone: AtomicU32,
    /// Why no waited worker runs (`WaitedAbsence`, by its stored value).
    pub(crate) waited_absence: AtomicU8,
    /// The applications of the settings begun, the start the first (`begin_application`): each
    /// takes its number before it changes a class.
    pub(crate) applications: AtomicU64,
    /// Held by an application of the settings from its first reading to its last write: two
    /// applications led at once, from two clones of `SchedulerControl`, run one after the other
    /// and never leave the settings of one with the workers of the other. Off the frame.
    pub(crate) applying: Mutex<()>,
    /// The loops that play the work of a family without a worker, each woken when a family loses
    /// its last worker by a change of the settings (`loop_player`). Taken when a player is made or
    /// falls and by an application of the settings, never on the way of a task or of an image.
    pub(crate) loops: Mutex<Vec<PlayingLoop>>,
    /// The attachments of threads made, each numbered by it (`ParticipantSlot::attachment`).
    pub(crate) attachments: AtomicU64,
    /// The latest application whose classes a waited worker refused (`waited_class_refused`,
    /// `WaitedClasses::application`); 0: none. That application grows no waited worker: the one
    /// that refused still holds its place, and a new one is born at the next application; a
    /// refusal of the classes of an earlier one leaves its growth alone (`docs/specs/P1-coeur-du-moteur/005-ordonnanceur-de-taches/001-ordonnanceur-sommaire-et-validation.md`).
    pub(crate) waited_refused_in: AtomicU64,
    /// A growth of the waited workers waits for an application from a thread at
    /// `task.waited_class` or above: fewer run than asked, said by `task.worker.list` even while
    /// one runs (`docs/specs/P1-coeur-du-moteur/005-ordonnanceur-de-taches/001-ordonnanceur-sommaire-et-validation.md` point 9).
    pub(crate) waited_growth_waits: AtomicBool,
    /// The journal said the growth that waits for a higher creator: said once per growth left
    /// waiting, lowered when no growth waits. Apart from `waited_growth_waits`, which an
    /// application whose classes a waited worker refused raises without that line — it says the
    /// refusal instead —: the next one from a thread too low then still says it (`docs/specs/P1-coeur-du-moteur/005-ordonnanceur-de-taches/001-ordonnanceur-sommaire-et-validation.md`
    /// point 9, `docs/specs/P1-coeur-du-moteur/005-ordonnanceur-de-taches/001-ordonnanceur-sommaire-et-validation.md`).
    pub(crate) waited_growth_said: AtomicBool,
    /// Tests only: the latches and the counts of the waited workers.
    #[cfg(test)]
    pub(crate) waited_test: WaitedTestHooks,
    /// Tests only, of this crate and of the crates that start a scheduler: the hold a test gives
    /// the thread that starts its scheduler, which that scheduler's workers of service, waited
    /// ones aside, and its helpers of preparation wait on once they made what they keep, before
    /// they pose their class — never out of their birth, they search nothing while it is set (`docs/specs/P1-coeur-du-moteur/005-ordonnanceur-de-taches/001-ordonnanceur-sommaire-et-validation.md`).
    #[cfg(any(test, all(feature = "test-support", debug_assertions)))]
    pub(crate) service_held_before_class: Option<std::sync::Arc<AtomicBool>>,
    /// Tests only: the refusal of a class by the system, forced (`docs/specs/P1-coeur-du-moteur/005-ordonnanceur-de-taches/001-ordonnanceur-sommaire-et-validation.md`).
    #[cfg(test)]
    pub(crate) class_test: ClassTestHooks,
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
    /// for (`docs/specs/P1-coeur-du-moteur/005-ordonnanceur-de-taches/001-ordonnanceur-sommaire-et-validation.md` point 1).
    pub(crate) ready: AtomicU32,
    /// The workers of service, waited ones included, that made what they keep — the ring of
    /// the journal, the arena, the cache of the graphs — before they posed their class: what
    /// the start waits for, `task.service.start_wait_ms` at most (`docs/specs/P1-coeur-du-moteur/005-ordonnanceur-de-taches/001-ordonnanceur-sommaire-et-validation.md`).
    pub(crate) service_provisioned: AtomicU32,
    /// The two workers of the calibration of the spinning: pinger plus one in the high
    /// half, ponger plus one in the low half; 0 when none.
    pub(crate) calibration_roles: AtomicU64,
    /// The rules of the start: the calibration, the classes of the attached threads.
    pub(crate) rules: StartRules,
    /// The fact `clock.resolution_ns`.
    pub(crate) clock_resolution: NanoDuration,
    /// The graphs and the ports of end (lot L3, `docs/specs/P1-coeur-du-moteur/005-ordonnanceur-de-taches/001-ordonnanceur-sommaire-et-validation.md` point 1).
    pub(crate) graphs: crate::graph::GraphRuntime,
    /// The lanes (lot L4, `docs/specs/P1-coeur-du-moteur/005-ordonnanceur-de-taches/001-ordonnanceur-sommaire-et-validation.md` point 1).
    pub(crate) lanes: crate::lane::LaneTable,
    /// The timers (lot L4).
    pub(crate) timers: crate::timer::TimerTable,
    /// The background jobs (lot L4).
    pub(crate) jobs: crate::job::JobTable,
    /// The changes the topics tell, and the request of a rereading (lot L5, `docs/specs/P1-coeur-du-moteur/005-ordonnanceur-de-taches/001-ordonnanceur-sommaire-et-validation.md`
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
    /// count of `task.attached_participants_max` (`docs/specs/P1-coeur-du-moteur/005-ordonnanceur-de-taches/001-ordonnanceur-sommaire-et-validation.md`).
    #[inline]
    pub(crate) fn timekeeper_slot(&self) -> usize {
        self.slots
            .len()
            .saturating_sub(crate::commands::TIMEKEEPER_PLACES as usize)
    }

    /// The place of participant kept for the conductor's player: just before the place of the
    /// timekeeper, out of the count of `task.attached_participants_max` (`docs/specs/P1-coeur-du-moteur/002-boucle-d-image/001-frame-sommaire-et-validation.md` amendment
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
    /// of the background that ask at every element (`docs/specs/P1-coeur-du-moteur/005-ordonnanceur-de-taches/001-ordonnanceur-sommaire-et-validation.md` point 18). The masks first:
    /// while a run is open, a bit posed is taken for work at once — the two masks and
    /// `runs_open`, never the queue of a frame worker, whose lines it writes during the image,
    /// nor a global shelf. Otherwise the global shelves, by whether they are empty. Between
    /// runs, no run writes the participants' queues: the queue behind each bit posed is read,
    /// so that a bit left on an empty queue (a frame worker that took back its last task and
    /// found no work since, a worker of service that no longer helps the frame) says nothing.
    /// Only the bands whose mask was seen marked, or not read (`Frame` when `Urgent` is
    /// marked), are walked, and no mask is asked again whether it is empty (`docs/specs/P1-coeur-du-moteur/005-ordonnanceur-de-taches/001-ordonnanceur-sommaire-et-validation.md` point
    /// 19).
    #[inline]
    pub(crate) fn frame_queued(&self) -> bool {
        let urgent = !self.band_masks[Band::Urgent.rank()].is_empty(Ordering::Acquire);
        // The mask of `Frame` is read only when that of `Urgent` is empty; unread, it counts
        // as marked, and is walked between runs.
        let marked = urgent || !self.band_masks[Band::Frame.rank()].is_empty(Ordering::Acquire);
        if marked && self.runs_open.load(Ordering::Acquire) > 0 {
            return true;
        }
        let shelves = [Band::Urgent, Band::Frame]
            .iter()
            .any(|band| !self.globals.is_empty(Shelf::Band(*band)));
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
            if slot.queues[band.rank()].len() == 0 {
                self.band_masks[band.rank()].remove_owned(place);
            } else {
                left = true;
            }
        }
        left
    }

    /// The workers wanted in `family`: one relaxed read.
    #[inline]
    pub(crate) fn family_size(&self, family: Family) -> u32 {
        self.tunables.wanted[family.rank()].load(Ordering::Relaxed)
    }

    /// The workers of `family` started now, as the rule of the numbers counts them: never a
    /// waited worker.
    pub(crate) fn workers_of(&self, family: Family) -> u32 {
        self.occupants_staying(Occupant::of_family(family))
    }

    /// The workers `occupant` occupies started now, and not asked to leave.
    pub(crate) fn occupants_staying(&self, occupant: Occupant) -> u32 {
        let count = self.slots[..self.worker_places]
            .iter()
            .filter(|slot| slot.occupant() == occupant && !slot.state.departure_asked())
            .count();
        t3dd_base::saturated_u32(count)
    }

    /// Why no waited worker runs now.
    pub(crate) fn waited_absence(&self) -> WaitedAbsence {
        WaitedAbsence::of(self.waited_absence.load(Ordering::Acquire))
    }

    /// Writes why no waited worker runs.
    pub(crate) fn set_waited_absence(&self, absence: WaitedAbsence) {
        self.waited_absence.store(absence.byte(), Ordering::Release);
    }

    /// Begins an application of the settings, before it changes any class: its number, the
    /// first 1.
    pub(crate) fn begin_application(&self) -> u64 {
        self.applications.fetch_add(1, Ordering::AcqRel) + 1
    }

    /// The count of the tokens of `shelf`, one of the two shelves of the waited steps:
    /// `waited_pending` for the blocking one, `waited_uncapped_pending` for the other.
    #[inline]
    pub(crate) fn waited_count(&self, shelf: Shelf) -> &AtomicI64 {
        if shelf == Shelf::WaitedUncapped {
            &self.waited_uncapped_pending
        } else {
            &self.waited_pending
        }
    }

    /// The tokens of `shelf`, one of the two shelves of the waited steps, that wait, read with
    /// `order`: a count at or under zero reads as none (`waited_count`).
    #[inline]
    pub(crate) fn waited_pending(&self, shelf: Shelf, order: Ordering) -> u32 {
        u32::try_from(self.waited_count(shelf).load(order)).unwrap_or(0)
    }
}

/// Tests only: what the tests of the waited workers hold or count (`docs/specs/P1-coeur-du-moteur/005-ordonnanceur-de-taches/001-ordonnanceur-sommaire-et-validation.md` point 13), and
/// the holds of the tests of a refusal of the classes of an application (`docs/specs/P1-coeur-du-moteur/005-ordonnanceur-de-taches/001-ordonnanceur-sommaire-et-validation.md`).
#[cfg(test)]
#[derive(Default)]
pub(crate) struct WaitedTestHooks {
    /// A waited worker is held between its count given back (T1) and its take (T3) while this
    /// is set (test (q)).
    pub(crate) hold_in_take: AtomicBool,
    /// A waited worker is held there now.
    pub(crate) held_in_take: AtomicBool,
    /// The takes the waited workers tried (test (r)).
    pub(crate) turns: AtomicU64,
    /// The class a waited worker reads back in place of the system's, by its rank in
    /// `ThreadClass::ALL` plus one; 0: the system's (test (p)).
    pub(crate) read_back: AtomicU8,
    /// An application of the waited workers is held between its count of those staying and its
    /// change of the count applied while this is set (the test of a refusal in that window).
    pub(crate) hold_in_apply: AtomicBool,
    /// An application is held there now.
    pub(crate) held_in_apply: AtomicBool,
    /// An application of the waited workers is held before its count of those staying while
    /// this is set (the test of a refusal before that count).
    pub(crate) hold_before_count: AtomicBool,
    /// An application is held there now.
    pub(crate) held_before_count: AtomicBool,
    /// A waited worker that refused its classes is held before it says which application wrote
    /// them while this is set (the test of a refusal of the classes of an earlier application).
    pub(crate) hold_before_refusal: AtomicBool,
    /// A waited worker is held there now.
    pub(crate) held_before_refusal: AtomicBool,
    /// The number of the application held between its number taken and its write of the
    /// classes, while `hold_before_tune` is set; 0: none (the test of two applications whose
    /// words are written out of their order: the other one passes).
    pub(crate) tune_held_for: AtomicU64,
    /// That application is held there while this is set.
    pub(crate) hold_before_tune: AtomicBool,
    /// An application is held there now.
    pub(crate) held_before_tune: AtomicBool,
    /// A waited worker is held before its first count among the free ones while this is set,
    /// given by the thread that starts the scheduler (`WAITED_HELD_AT_BIRTH`, test (y)).
    pub(crate) hold_before_turns: Option<std::sync::Arc<AtomicBool>>,
    /// A waited worker is held between its count given back (T1) and its take (T3), in each of
    /// its takes while this is set, given by the thread that starts the scheduler
    /// (`WAITED_HELD_IN_TAKE_AT_BIRTH`, test (z), which lets it go after its first take).
    pub(crate) hold_in_take_given: Option<std::sync::Arc<AtomicBool>>,
    /// How many wakes of a waited worker still wait, on the thread that wakes it, until one is
    /// asleep again: that thread as slow as a loaded machine makes it.
    pub(crate) asleep_again_waits: AtomicU32,
    /// The same for the wakes of every worker asleep of the two families (`sleep::wake_all`).
    pub(crate) families_asleep_again_waits: AtomicU32,
}

#[cfg(test)]
impl WaitedTestHooks {
    /// Waits until a worker of `sleepers` is asleep, while `waits` asks it.
    pub(crate) fn wait_asleep_again(waits: &AtomicU32, sleepers: &ParticipantMask) {
        let asked = waits.try_update(Ordering::AcqRel, Ordering::Acquire, |left| {
            left.checked_sub(1)
        });
        if asked.is_ok() {
            let _asleep = test_waits::until(|| !sleepers.is_empty(Ordering::SeqCst));
        }
    }
}

/// Tests only: the system's answer to a pose of a class, forced (`docs/specs/P1-coeur-du-moteur/005-ordonnanceur-de-taches/001-ordonnanceur-sommaire-et-validation.md`), as Linux gives
/// it to a thread without the right to raise its niceness: a pose of a class above the ceiling
/// given is answered `Ok`, the class read back `Differs` — the ceiling, the class the thread
/// keeps —, which is a refusal `taken_lower`; a pose at or under the ceiling is taken, read back
/// `Exact`. While a ceiling is given, the poses of `take_class_said` never ask the system — the
/// fallback of the class of sound included: no thread of a test is moved to a low class of the
/// system, which a loaded machine may keep off the cores for minutes (macOS: the quality of
/// service `background`), so that what a test waits for never waits for a core. A pose the hook
/// takes changes nothing on the thread: the engine notes the class asked, and the record of the
/// thread says `ok` for a class the system never posed.
#[cfg(test)]
#[derive(Default)]
pub(crate) struct ClassTestHooks {
    /// The priority of the highest class a pose takes, plus one (`ThreadClass::priority`), from
    /// 1 to the number of classes (every class taken); 0: the system answers.
    pub(crate) refuse_above: AtomicU8,
    /// The poses it refused, counted once each was recorded and said, at the end of the pose.
    pub(crate) refusals: AtomicU64,
}

#[cfg(test)]
impl ClassTestHooks {
    /// Every pose of a class above `class` refused, `class` and below taken as asked.
    pub(crate) fn refuse_above_class(&self, class: ThreadClass) {
        self.refuse_above
            .store(class.priority() + 1, Ordering::Release);
    }

    /// Every class taken as asked, none posed on a thread.
    pub(crate) fn take_every_class(&self) {
        self.refuse_above.store(
            t3dd_base::saturated_u8(ThreadClass::ALL.len()),
            Ordering::Release,
        );
    }

    /// The hook lifted: the system answers the poses again.
    pub(crate) fn let_the_system_answer(&self) {
        self.refuse_above.store(0, Ordering::Release);
    }

    /// The answer forced for a pose of `class`, if any.
    fn answer(&self, class: ThreadClass) -> Option<ClassReport> {
        let given = self.refuse_above.load(Ordering::Acquire);
        if given == 0 {
            return None;
        }
        let read_back = if class.priority() < given {
            ReadBack::Exact(class)
        } else {
            ReadBack::Differs(
                ThreadClass::ALL
                    .into_iter()
                    .find(|each| each.priority() + 1 == given)?,
            )
        };
        Some(ClassReport {
            requested: class,
            read_back,
            mechanism: t3dd_topology::ClassMechanism::Other,
        })
    }
}

std::thread_local! {
    /// The class the calling thread has: the one the engine posed on it, or, after a refusal,
    /// the one the system reads back (`take_class`, `docs/specs/P1-coeur-du-moteur/005-ordonnanceur-de-taches/001-ordonnanceur-sommaire-et-validation.md`): what a growth reads to know
    /// whether the thread is high enough to make a waited worker (`docs/specs/P1-coeur-du-moteur/005-ordonnanceur-de-taches/001-ordonnanceur-sommaire-et-validation.md` point 5 (g)).
    /// `None`: never posed, the class of the process, which counts as high enough.
    static POSED_CLASS: core::cell::Cell<Option<ThreadClass>> =
        const { core::cell::Cell::new(None) };
}

/// Notes `class` as the class the calling thread has: the one the engine posed on it, or, after
/// a refusal, the one the system reads back (`docs/specs/P1-coeur-du-moteur/005-ordonnanceur-de-taches/001-ordonnanceur-sommaire-et-validation.md`).
pub(crate) fn note_posed_class(class: ThreadClass) {
    POSED_CLASS.with(|posed| posed.set(Some(class)));
}

/// The class the calling thread has: the one the engine posed on it, or, after a refusal, the
/// one the system reads back (`docs/specs/P1-coeur-du-moteur/005-ordonnanceur-de-taches/001-ordonnanceur-sommaire-et-validation.md`); `None`: never posed, the class of the process.
pub(crate) fn posed_class_here() -> Option<ThreadClass> {
    POSED_CLASS.with(core::cell::Cell::get)
}

/// Whether the calling thread may make a thread of `class`: the class the thread has — the one
/// posed, or, after a refusal, the one the system reads back (`docs/specs/P1-coeur-du-moteur/005-ordonnanceur-de-taches/001-ordonnanceur-sommaire-et-validation.md`) — is not under it
/// (`docs/specs/P1-coeur-du-moteur/005-ordonnanceur-de-taches/001-ordonnanceur-sommaire-et-validation.md` point 5 (g)); a thread the engine never posed may.
pub(crate) fn creator_reaches(class: ThreadClass) -> bool {
    posed_class_here().is_none_or(|posed| posed.priority() >= class.priority())
}

/// Poses `class` on the calling thread, then reads it back (§3.4), and records what
/// the system took in place `place` of the list of threads; a class refused or taken lower
/// marks the thread `refused` and is said, never silently: once per thread and per class asked,
/// by the topic `task.thread.class_refused` and the journal; `task.status` counts the threads
/// refused (`docs/specs/P1-coeur-du-moteur/005-ordonnanceur-de-taches/001-ordonnanceur-sommaire-et-validation.md`). A refused raise leaves the thread at the class it has, noted as its
/// class, never the one asked. The read back.
/// A thread the scheduler makes calls it first; a worker, at the class it was born with, once it
/// made what it keeps (`docs/specs/P1-coeur-du-moteur/005-ordonnanceur-de-taches/001-ordonnanceur-sommaire-et-validation.md`), the first read of its class included (`docs/specs/P1-coeur-du-moteur/005-ordonnanceur-de-taches/001-ordonnanceur-sommaire-et-validation.md`).
/// Elsewhere, the first pose on a thread reads its class before it changes.
pub(crate) fn take_class(shared: &Shared, place: usize, class: ThreadClass) -> ReadBack {
    take_class_said(shared, place, class).0
}

/// `take_class`, and whether the system refused the class (`refused` in the record of the
/// thread): what a waited worker reads, for which a refusal it cannot read back is a refusal
/// (`docs/specs/P1-coeur-du-moteur/005-ordonnanceur-de-taches/001-ordonnanceur-sommaire-et-validation.md` point 5 (f)).
pub(crate) fn take_class_said(
    shared: &Shared,
    place: usize,
    class: ThreadClass,
) -> (ReadBack, bool) {
    #[cfg(test)]
    let forced = shared.class_test.answer(class);
    #[cfg(not(test))]
    let forced = None;
    #[cfg(test)]
    let answered_here = forced.is_some();
    let posed = match forced {
        Some(answer) => Ok(answer),
        None => apply_class_to_current_thread(class),
    };
    let (read_back, refused, refusal) = class_outcome(posed, current_thread_class);
    // A real-time class of sound refused takes its fallback (`docs/specs/P1-coeur-du-moteur/005-ordonnanceur-de-taches/001-ordonnanceur-sommaire-et-validation.md` point 4): the
    // highest class that stays among the classes of the system, unless the author chose
    // otherwise; posed and read back, and both kept in the record of the thread.
    let fallback = (class == ThreadClass::RealtimeAudio && refused)
        .then(|| shared.creation.locked().audio_fallback);
    let (read_back, fallback_taken) = match fallback {
        Some(fallback) => {
            // The fallback asks the system as the class asked does: not in a test that forces it.
            #[cfg(test)]
            let forced = shared.class_test.answer(fallback);
            #[cfg(not(test))]
            let forced = None;
            match forced.map_or_else(|| apply_class_to_current_thread(fallback), Ok) {
                Ok(ClassReport { read_back, .. }) => (read_back, Some(fallback)),
                Err(_) => (current_thread_class(), None),
            }
        }
        None => (read_back, None),
    };
    // Noted once the system answered: the class asked when it was taken; after a refusal, what
    // the thread has — the class the system reads back when it reads one, the class of sound's
    // fallback taken, otherwise the class noted before (a refused call leaves the thread as it
    // was).
    if refused {
        let left = match read_back {
            ReadBack::Exact(class) | ReadBack::Differs(class) => Some(class),
            ReadBack::NotReadable => fallback_taken.or_else(posed_class_here),
        };
        POSED_CLASS.with(|posed| posed.set(left));
    } else {
        note_posed_class(class);
    }
    // Said already: the thread was refused this class at a pose before, whatever the reason and
    // whatever was asked between — a class changed elsewhere poses every class again. One bit
    // per class in the record of the thread, under the lock taken here anyway.
    let bit = 1_u8.checked_shl(u32::from(class.byte())).unwrap_or(0);
    let mut said_already = false;
    shared.threads.update_said(place, |record, said| {
        if refused {
            said_already = *said & bit != 0;
            *said |= bit;
        }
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
    if refused && !said_already {
        shared.signals.raise(
            crate::diagnostics::Signal::ClassRefused,
            t3dd_base::word_of_pair([t3dd_base::saturated_u32(place), u32::from(class.byte())]),
        );
        t3dd_journal::journal!(
            warn,
            crate::CHANNEL,
            t3dd_base::joined_text!(
                "the class {} asked for a thread of the scheduler was not taken ({}), the thread in place {} of `",
                crate::TaskThreadListCommand::NAME,
                "`: it goes on with what the system took; said once for this class, `",
                crate::TaskStatusCommand::NAME,
                "` counts the threads refused"
            ),
            class.name(),
            refusal.map_or("", ClassRefusal::name),
            place
        );
    }
    #[cfg(test)]
    if answered_here && refused {
        shared.class_test.refusals.fetch_add(1, Ordering::AcqRel);
    }
    (read_back, refused)
}

/// A class a thread of the scheduler posed on itself, whether the system refused it, and the
/// epoch of the classes read before the pose (`docs/specs/P1-coeur-du-moteur/005-ordonnanceur-de-taches/001-ordonnanceur-sommaire-et-validation.md`): refused, it is posed again once the
/// epoch moved — at a change of the frame, service or waited class (`class_epoch`) —, so that a
/// right given to the process meanwhile is taken; refused or taken, a change of its own class
/// poses it again. What the attached threads and the thread of the timekeeper keep; the workers
/// keep the epoch in their turns.
pub(crate) struct PosedClass {
    /// The class asked.
    class: ThreadClass,
    /// The system refused it.
    refused: bool,
    /// `Tunables::class_epoch`, read before the pose.
    epoch: u64,
}

impl PosedClass {
    /// Poses `class` on the calling thread, listed at `thread_place` (`take_class_said`); and
    /// the class read back.
    pub(crate) fn take(
        shared: &Shared,
        thread_place: usize,
        class: ThreadClass,
    ) -> (Self, ReadBack) {
        let epoch = shared.tunables.class_epoch.load(Ordering::Acquire);
        let (read_back, refused) = take_class_said(shared, thread_place, class);
        let posed = Self {
            class,
            refused,
            epoch,
        };
        (posed, read_back)
    }

    /// Poses `wanted` when it is not the class posed, or the class posed again when the system
    /// refused it and the epoch moved. A class taken costs one comparison, nothing more.
    pub(crate) fn refresh(&mut self, shared: &Shared, thread_place: usize, wanted: ThreadClass) {
        if wanted != self.class
            || (self.refused && shared.tunables.class_epoch.load(Ordering::Acquire) != self.epoch)
        {
            *self = Self::take(shared, thread_place, wanted).0;
        }
    }

    /// Poses its own class again when the system refused it and the epoch moved: a thread whose
    /// class no setting changes (the main thread). A class taken costs one test, nothing more.
    pub(crate) fn retry(&mut self, shared: &Shared, thread_place: usize) {
        let own = self.class;
        self.refresh(shared, thread_place, own);
    }
}

/// What posing a class gave, as the record of the thread keeps it: the class read back,
/// whether it was refused, and why. A class taken lower than asked is a refusal, said
/// (`docs/specs/P1-coeur-du-moteur/005-ordonnanceur-de-taches/001-ordonnanceur-sommaire-et-validation.md` point 15); `now` reads the class of the thread when the call failed.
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

#[cfg(test)]
mod class_tests {
    use t3dd_topology::ClassMechanism;
    use t3dd_topology::test_support::TEST_CORES;

    use super::*;

    /// Every reason of the absence of a waited worker comes back from its stored value, and
    /// only `None` has no name.
    #[test]
    fn every_waited_absence_comes_back_from_its_value() {
        for absence in WaitedAbsence::ALL {
            assert_eq!(WaitedAbsence::of(absence.byte()), absence);
            assert_eq!(absence.name().is_empty(), absence == WaitedAbsence::None);
        }
    }

    /// The byte of each occupant of a place, written out, and read back; a byte no occupant
    /// has reads as nobody.
    #[test]
    fn every_occupant_keeps_its_byte() {
        let occupants = [
            (Occupant::Free, 0),
            (Occupant::FrameWorker, 1),
            (Occupant::ServiceWorker, 2),
            (Occupant::AttachedParticipant, 3),
            (Occupant::AttachedMain, 4),
            (Occupant::WaitedWorker, 5),
            (Occupant::PreparationHelper, 6),
        ];
        for (occupant, byte) in occupants {
            assert_eq!(occupant.byte(), byte);
            assert_eq!(Occupant::from_u8(byte), occupant);
        }
        assert_eq!(Occupant::from_u8(7), Occupant::Free);
    }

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

    /// A raise the system refuses leaves the thread at the class it had, and the engine notes
    /// that class, never the one asked (`docs/specs/P1-coeur-du-moteur/005-ordonnanceur-de-taches/001-ordonnanceur-sommaire-et-validation.md`): a growth from that thread reads it, so
    /// that a thread it would make under its class waits for a higher creator. Seen red when the
    /// class asked was noted before the pose. The class lowered is posed by the system, before
    /// the hook is given; the raise is refused by the hook.
    #[test]
    fn a_refused_raise_keeps_the_class_the_thread_has() -> Result<(), TaskError> {
        let topology = CpuTopology::given_one_level(2)?;
        let scheduler = Scheduler::start(&SchedulerConfig::for_tests(1, 0), &topology)?;
        let shared = &scheduler.shared;
        std::thread::spawn({
            let shared = std::sync::Arc::clone(shared);
            move || {
                let (_, lowered) = take_class_said(&shared, usize::MAX, ThreadClass::Economy);
                assert!(!lowered, "the class lowered was taken");
                shared.class_test.refuse_above_class(ThreadClass::Economy);
                let (_, refused) = take_class_said(&shared, usize::MAX, ThreadClass::Critical);
                assert!(refused, "the raise was refused");
                assert_ne!(
                    posed_class_here(),
                    Some(ThreadClass::Critical),
                    "the class refused was noted as posed"
                );
                assert!(!creator_reaches(ThreadClass::Prompt));
            }
        })
        .join()
        .unwrap_or_else(|_| panic!("the thread of the case failed"));
        Ok(())
    }

    /// The places of the threads listed refused now.
    fn refused_places(shared: &Shared) -> Vec<usize> {
        shared
            .threads
            .list_with_places()
            .into_iter()
            .filter(|(_, record, _)| record.state == ThreadState::Refused)
            .map(|(place, _, _)| place)
            .collect()
    }

    /// The refusals of a class told by the topic of `shared`: its generation.
    fn told(shared: &Shared) -> u64 {
        shared
            .signals
            .read(crate::diagnostics::Signal::ClassRefused)
            .0
    }

    /// The poses `shared`'s hook refused, each recorded and said.
    fn refusals(shared: &Shared) -> u64 {
        shared.class_test.refusals.load(Ordering::Acquire)
    }

    /// The system lets every class again, the hook lifted, and `config` changes a class — that
    /// of the frame, which moves the epoch of the classes —, applied to `scheduler`.
    fn lift_and_change_a_class(
        scheduler: &Scheduler,
        config: &mut SchedulerConfig,
        topology: &CpuTopology,
    ) -> Result<(), TaskError> {
        scheduler.shared.class_test.let_the_system_answer();
        config.frame_class = ThreadClass::Prompt;
        scheduler.apply(config, topology).map(drop)
    }

    /// The state of the thread listed under `name`, if it is listed.
    fn state_of(shared: &Shared, name: &str) -> Option<ThreadState> {
        shared
            .threads
            .list()
            .into_iter()
            .find(|record| record.name == name)
            .map(|record| record.state)
    }

    /// The record of the thread listed in place `place`.
    fn record_at(shared: &Shared, place: usize) -> Option<crate::threads::ThreadRecord> {
        shared
            .threads
            .list_with_places()
            .into_iter()
            .find(|(at, _, _)| *at == place)
            .map(|(_, record, _)| record)
    }

    /// A worker of frame grown from a task of service is born under its class and raises it
    /// first (`docs/specs/P1-coeur-du-moteur/005-ordonnanceur-de-taches/001-ordonnanceur-sommaire-et-validation.md`); the system refuses the raise, as Linux does without the right — the
    /// niceness kept, read back lower, `taken_lower` (`docs/specs/P1-coeur-du-moteur/005-ordonnanceur-de-taches/001-ordonnanceur-sommaire-et-validation.md`): the worker goes on at the
    /// class it has, its thread is listed refused, `task.status` counts it, and the refusal is
    /// said once per thread and per class — by the topic and the journal —, never again for a
    /// class already said, whatever was asked between. The same on every system: the hook
    /// answers as Linux does, and a refusal the system gave at the start is the same refusal.
    /// Seen red when a class asked again after another was said again. The class of the service
    /// lowered to `idle` is the engine's alone: the hook takes it without the system, and every
    /// thread of the case keeps a class the system runs at once, loaded or not.
    #[test]
    fn a_refused_raise_is_said_once_and_counted() -> Result<(), TaskError> {
        let topology = CpuTopology::given_one_level(TEST_CORES)?;
        let mut config = SchedulerConfig::for_tests(1, 1);
        config.frame_class = ThreadClass::Critical;
        config.service_class = Some(ThreadClass::Standard);
        config.timekeeper_class = ThreadClass::Economy;
        let scheduler = Scheduler::start(&config, &topology)?;
        let shared = &scheduler.shared;
        shared.class_test.refuse_above_class(ThreadClass::Economy);
        // A class changed — that of the service, lowered —: the worker of frame poses its class
        // again, refused as Linux refuses it at the start.
        config.service_class = Some(ThreadClass::Idle);
        scheduler.apply(&config, &topology)?;
        assert!(until(|| refusals(shared) >= 1));
        // The worker of service took `idle` as the engine notes it — by the hook, not the system
        // —, before the task of the growth reaches it: the class the worker grown is born under.
        assert!(
            until(|| shared.threads.list().into_iter().any(|record| {
                record.kind == crate::threads::ThreadKind::Worker(Family::Service)
                    && record.requested == ThreadClass::Idle
                    && record.state == ThreadState::Ok
            })),
            "the worker of service took the class `idle`"
        );
        let before = told(shared);
        let refused_before = refused_places(shared);
        // Only the records written from here: the history is a ring that overwrites its oldest.
        t3dd_journal::test_support::settle();
        let journal_after = t3dd_journal::newest_sequence();
        // The growth, applied from a task of service: its thread is at `idle`.
        config.frame_workers = Count::Set(2);
        let control = scheduler.control();
        let grown = config;
        let given = topology.clone();
        // The class the creator of the worker grown has noted; `None` inside: none noted.
        let creator = std::sync::Arc::new(std::sync::OnceLock::new());
        let noted = std::sync::Arc::clone(&creator);
        let _task = scheduler.spawn_boxed(
            crate::queue::Band::Service,
            crate::fixed::TaskTraits::default(),
            Box::new(move |_| {
                let _first = noted.set(posed_class_here());
                let _applied = control.apply(&grown, &given);
            }),
        )?;
        assert!(
            until(|| {
                refused_places(shared).len() == refused_before.len() + 1
                    && told(shared) == before + 1
            }),
            "the raise of the worker grown was refused, listed and told"
        );
        assert_eq!(
            creator.get(),
            Some(&Some(ThreadClass::Idle)),
            "the worker grown was not born under the class `idle` noted on its creator"
        );
        assert!(until(|| refusals(shared) >= 2));
        assert_eq!(told(shared), before + 1, "the refusal was told once");
        let refused = refused_places(shared);
        let grown = refused
            .iter()
            .copied()
            .find(|place| !refused_before.contains(place))
            .unwrap_or(usize::MAX);
        assert_eq!(
            record_at(shared, grown).and_then(|record| record.refusal),
            Some(ClassRefusal::TakenLower)
        );
        let line = format!(
            "the class critical asked for a thread of the scheduler was not taken (taken_lower), the thread in place {grown}"
        );
        assert!(
            until(|| {
                t3dd_journal::test_support::settle();
                t3dd_journal::test_support::count_after(journal_after, Some(crate::CHANNEL), &line)
                    .0
                    > 0
            }),
            "the journal said the raise refused, with its reason and its thread"
        );
        assert_eq!(
            crate::diagnostics::status_of(&scheduler).threads_class_refused,
            t3dd_base::saturated_u32(refused.len()),
            "`{}` counts the threads refused",
            crate::TaskStatusCommand::NAME
        );
        // Another class asked, refused to both workers of frame: told for each.
        config.frame_class = ThreadClass::Prompt;
        scheduler.apply(&config, &topology)?;
        assert!(
            until(|| told(shared) == before + 3),
            "a class asked anew and refused was told for each thread"
        );
        assert!(until(|| refusals(shared) >= 4));
        // The first class asked again, refused again: told already for both.
        config.frame_class = ThreadClass::Critical;
        scheduler.apply(&config, &topology)?;
        assert!(
            until(|| refusals(shared) >= 6),
            "both workers of frame posed their class again"
        );
        assert_eq!(
            told(shared),
            before + 3,
            "a refusal already told for that class was told again"
        );
        Ok(())
    }

    /// The thread of the timekeeper born in play poses its class by the way of every thread
    /// (`docs/specs/P1-coeur-du-moteur/005-ordonnanceur-de-taches/001-ordonnanceur-sommaire-et-validation.md`): refused, it is listed `refused` and told; once the system lets it, a
    /// class changed elsewhere makes it pose its class again, taken. Seen red when its first
    /// pose recorded the class read back only.
    #[test]
    fn the_timekeeper_tells_its_class_refused_and_tries_again() -> Result<(), TaskError> {
        let topology = CpuTopology::given_one_level(TEST_CORES)?;
        let mut config = SchedulerConfig::for_tests(0, 1);
        config.service_workers = Count::Set(0);
        config.timekeeper_class = ThreadClass::Standard;
        let scheduler = Scheduler::start(&config, &topology)?;
        let shared = &scheduler.shared;
        shared.class_test.refuse_above_class(ThreadClass::Economy);
        let before = told(shared);
        let timekeeper = || {
            shared
                .threads
                .list()
                .into_iter()
                .find(|record| record.kind == crate::threads::ThreadKind::Timekeeper)
        };
        config.service_workers = Count::Set(1);
        config.service_class = Some(ThreadClass::Economy);
        scheduler.apply(&config, &topology)?;
        assert!(
            until(
                || timekeeper().is_some_and(|record| record.state == ThreadState::Refused)
                    && told(shared) > before
            ),
            "the class refused to the timekeeper was listed and told"
        );
        // The system lets it now, the hook lifted; a class changed elsewhere — that of the frame,
        // which moves the epoch with no worker of frame, never that of the service, whose worker
        // the system would pose `idle` —: it poses its class again, taken by the system.
        lift_and_change_a_class(&scheduler, &mut config, &topology)?;
        assert!(
            until(|| timekeeper().is_some_and(|record| record.state == ThreadState::Ok)),
            "the timekeeper posed its class refused again"
        );
        Ok(())
    }

    /// An attached thread whose class was refused poses it again once a class changed
    /// (`docs/specs/P1-coeur-du-moteur/005-ordonnanceur-de-taches/001-ordonnanceur-sommaire-et-validation.md`), at its next call. Seen red when it posed its class only when
    /// `task.conductor_class` changed.
    #[test]
    fn an_attached_thread_tries_its_class_refused_again() -> Result<(), TaskError> {
        let topology = CpuTopology::given_one_level(TEST_CORES)?;
        let mut config = SchedulerConfig::for_tests(1, 0);
        // The class of the process (niceness 0 under Linux): the system takes it on every
        // system once the hook lets it, Linux without the right included.
        config.conductor_class = ThreadClass::Prompt;
        let scheduler = Scheduler::start(&config, &topology)?;
        let shared = &scheduler.shared;
        shared.class_test.refuse_above_class(ThreadClass::Economy);
        let mine = || state_of(shared, "test.attached");
        let scheduler = &scheduler;
        let topology = &topology;
        let mine = &mine;
        std::thread::scope(|scope| {
            scope
                .spawn(move || -> Result<(), TaskError> {
                    let mut me = scheduler.attach_current_thread(
                        AttachedRole::Participant("test.attached"),
                        crate::threads::CoreOccupancy::Sleeping,
                    )?;
                    assert_eq!(mine(), Some(ThreadState::Refused));
                    lift_and_change_a_class(scheduler, &mut config, topology)?;
                    let _pumped = me.pump(NanoDuration::from_millis(1))?;
                    assert_eq!(
                        mine(),
                        Some(ThreadState::Ok),
                        "posed again once a class changed"
                    );
                    Ok(())
                })
                .join()
                .unwrap_or_else(|_| panic!("the thread of the case failed"))
        })
    }

    /// The main thread, whose class no setting changes, poses its class refused again once a
    /// class changed, at its next call, as the other attached threads (`docs/specs/P1-coeur-du-moteur/005-ordonnanceur-de-taches/001-ordonnanceur-sommaire-et-validation.md`). Seen red
    /// when its class was forgotten at its first call.
    #[test]
    fn the_main_thread_tries_its_class_refused_again() -> Result<(), TaskError> {
        let topology = CpuTopology::given_one_level(TEST_CORES)?;
        let mut config = SchedulerConfig::for_tests(1, 0);
        let scheduler = Scheduler::start(&config, &topology)?;
        let shared = &scheduler.shared;
        shared.class_test.refuse_above_class(ThreadClass::Economy);
        let mine = || state_of(shared, "main");
        let scheduler = &scheduler;
        let topology = &topology;
        let mine = &mine;
        std::thread::scope(|scope| {
            scope
                .spawn(move || -> Result<(), TaskError> {
                    // The class of the process (niceness 0 under Linux): taken on every system
                    // once the hook lets it.
                    let mut me = attach_main(
                        shared,
                        ThreadClass::Prompt,
                        crate::threads::CoreOccupancy::Sleeping,
                    )?;
                    assert_eq!(mine(), Some(ThreadState::Refused));
                    let _pumped = me.pump(NanoDuration::from_millis(1))?;
                    lift_and_change_a_class(scheduler, &mut config, topology)?;
                    let _pumped = me.pump(NanoDuration::from_millis(1))?;
                    assert_eq!(
                        mine(),
                        Some(ThreadState::Ok),
                        "posed again once a class changed"
                    );
                    Ok(())
                })
                .join()
                .unwrap_or_else(|_| panic!("the thread of the case failed"))
        })
    }
}
