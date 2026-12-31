//! Sleep, wake, spin (§3.9): a worker with nothing to do costs nothing. The primitive is
//! `park` and `unpark` of the standard library, without a lock or an allocation, known only
//! here and by the loop that calls it (TM-5). Falling asleep in two steps loses no wake: the
//! sleeper sets its bit, checks the queues again, then parks; the poster pushes, then reads
//! the bits — a fence that orders everything between the two, so that one of them always
//! sees the other. A post wakes one sleeper, and only when nobody of the family searches
//! already; the one that finds work, if it was the last searching, wakes the next.
//!
//! The spinning before sleep is bounded in time: a multiple of the cost of a wake
//! calibrated at start on the machine where it runs, capped by a fraction of the period of
//! the image. The keeper of time: the service worker that sleeps last, when a deadline is
//! set, parks until it. Woken at the deadline, it runs what is due and poses the next deadline
//! without waking anyone: it sees it when it sleeps again, or hands the role over if it takes
//! work instead — a periodic timer costs one wake per period.
//!
//! The waited workers sleep apart, in a mask of their own, without a deadline:
//! they never keep time and never spin; what wakes them is written in `participant::take`.

use core::num::NonZeroUsize;
use core::sync::atomic::{AtomicU32, AtomicU64, Ordering, fence};

use atomic_refcell::AtomicRefCell;
use t3dd_alloc::CacheAligned;
use t3dd_base::sync::MutexThroughPoison;
use t3dd_base::{BuildSetting, NanoDuration, Nanos, build_setting};
use t3dd_collections::BoundedQueue;

use crate::fixed::{TaskKind, TaskPayload};
use crate::participant::{
    Family, Shared, SleeperWork, SpinCalibration, StartRules, fraction_of, real_of, sleeper_work,
    unpark_participant,
};
use crate::queue::{ParticipantMask, Within};

/// Setting default (task.spin.clock_read_every): the turns of spinning between two reads of
/// the clock when the build gives none.
pub const SPIN_CLOCK_READ_EVERY_DEFAULT: u64 = 64;

/// Setting bound (task.spin.clock_read_every): at least one turn between two reads.
pub const SPIN_CLOCK_READ_EVERY_LEAST: u64 = 1;

/// Setting bound (task.spin.clock_read_every): the most turns between two reads.
pub const SPIN_CLOCK_READ_EVERY_MOST: u64 = 65_536;

/// The build setting `task.spin.clock_read_every`, read once, at compile time.
const SPIN_CLOCK_READ_EVERY_SETTING: BuildSetting = build_setting!(
    "task.spin.clock_read_every",
    "T3DD_TASK_SPIN_CLOCK_READ_EVERY",
    SPIN_CLOCK_READ_EVERY_DEFAULT,
    SPIN_CLOCK_READ_EVERY_LEAST,
    SPIN_CLOCK_READ_EVERY_MOST
);

/// The turns of spinning between two reads of the clock this build was compiled with: the
/// build setting `task.spin.clock_read_every`, a constant of the loop
/// of the spinning, read in 32 bits; the duration of the spinning is a setting at run time.
pub const SPIN_CLOCK_READ_EVERY: u32 = SPIN_CLOCK_READ_EVERY_SETTING.value_u32();

/// No deadline.
const NO_DEADLINE: u64 = u64::MAX;

/// A deadline of the keeper of time and what runs then.
#[derive(Clone, Copy)]
struct Deadline {
    at: Nanos,
    kind: &'static TaskKind,
    payload: TaskPayload,
}

/// Fixed (structure): what the ball of the calibration says: nothing thrown, the state it
/// starts in.
const BALL_IDLE: u32 = 0;
/// Fixed (structure): the pinger threw it.
const BALL_PING: u32 = 1;
/// Fixed (structure): the ponger sent it back.
const BALL_PONG: u32 = 2;
/// Fixed (structure): the pinger is done.
const BALL_DONE: u32 = 3;

/// Fixed (math): a percentile is a part of a hundred.
const PERCENT: u64 = 100;

/// Fixed (math): the median, the fiftieth percentile.
const MEDIAN_PERCENTILE: u64 = 50;

/// Fixed (math): the ninetieth percentile, which `task.spin_calibration.max_dispersion`
/// divides by the median: part of the definition of that setting (§9).
const DISPERSION_PERCENTILE: u64 = 90;

/// Sleep and wake of the participants.
pub(crate) struct Sleep {
    /// Per family, the workers asleep.
    pub(crate) sleepers: [ParticipantMask; Family::COUNT],
    /// Per family, the workers searching for work.
    searching: [CacheAligned<AtomicU32>; Family::COUNT],
    /// The waited workers asleep: counted free in
    /// `Shared::waited_free`, never among the searchers of a family.
    pub(crate) waited_sleepers: ParticipantMask,
    /// The keeper of time, plus one; 0 when none.
    keeper: CacheAligned<AtomicU64>,
    /// The worker of service running what was due as the keeper of time, plus one; 0 when
    /// none: its own pose of the deadline from there wakes nobody.
    /// Written once per due, around what runs then; a second worker running what was due
    /// meanwhile replaces it, which only costs the first its quiet pose — a wake, never a
    /// deadline lost.
    returning_keeper: AtomicU64,
    /// The deadline the keeper sleeps until, in `Nanos`: a copy read in one load.
    deadline: CacheAligned<AtomicU64>,
    /// The deadline and what runs then, together, in a queue of one place, without a lock:
    /// taken out whole, put back when not reached; a newer deposit
    /// wins. A task is never taken with another's deadline.
    deadline_task: BoundedQueue<Deadline>,
    /// The cost of a wake calibrated at start, in nanoseconds; 0 before.
    wake_cost_ns: AtomicU64,
    /// What the calibration read.
    pub(crate) calibration: AtomicRefCell<Option<SpinCalibration>>,
    /// The ball the two workers of the calibration throw.
    ball: CacheAligned<AtomicU32>,
    /// When the ponger saw the ball last thrown to it: the end of a wake after a rest.
    ball_seen_ns: AtomicU64,
    /// The thread of the timekeeper: it sleeps until the deadline at the class
    /// `task.timekeeper_class`, and fires what is due then, on the place kept for it. None
    /// before it runs, and where the provider gives no thread: the keeper sleeps until its
    /// deadline itself.
    timekeeper: std::sync::OnceLock<std::thread::Thread>,
    /// The place of participant of the timekeeper, plus one; 0 while it does not run: the
    /// deadlines posed tell it, and its own pose of the next deadline wakes nobody.
    timekeeper_place: AtomicU64,
    /// Whether the thread of the timekeeper was asked of the provider: once per scheduler.
    timekeeper_asked: core::sync::atomic::AtomicBool,
    /// Whether the thread of the timekeeper was given and has not ended: the stop that waits
    /// waits for it too, until its last act (`TimekeeperEnd`).
    timekeeper_alive: core::sync::atomic::AtomicBool,
    /// Tests only: the calls to `hand_over_time`, whether they woke anybody or not.
    #[cfg(test)]
    pub(crate) hand_overs: AtomicU64,
}

impl Sleep {
    /// The state of `participants` participants.
    pub(crate) fn new(participants: usize) -> Self {
        Self {
            sleepers: core::array::from_fn(|_| ParticipantMask::new(participants)),
            searching: core::array::from_fn(|_| CacheAligned(AtomicU32::new(0))),
            waited_sleepers: ParticipantMask::new(participants),
            keeper: CacheAligned(AtomicU64::new(0)),
            returning_keeper: AtomicU64::new(0),
            deadline: CacheAligned(AtomicU64::new(NO_DEADLINE)),
            deadline_task: BoundedQueue::new(NonZeroUsize::MIN),
            wake_cost_ns: AtomicU64::new(0),
            calibration: AtomicRefCell::new(None),
            ball: CacheAligned(AtomicU32::new(BALL_IDLE)),
            ball_seen_ns: AtomicU64::new(0),
            timekeeper: std::sync::OnceLock::new(),
            timekeeper_place: AtomicU64::new(0),
            timekeeper_asked: core::sync::atomic::AtomicBool::new(false),
            timekeeper_alive: core::sync::atomic::AtomicBool::new(false),
            #[cfg(test)]
            hand_overs: AtomicU64::new(0),
        }
    }

    /// The workers of `family` searching now.
    #[inline]
    pub(crate) fn searching(&self, family: Family) -> u32 {
        self.searching[family.rank()].load(Ordering::SeqCst)
    }

    /// One more searches.
    #[inline]
    pub(crate) fn begin_search(&self, family: Family) {
        self.searching[family.rank()].fetch_add(1, Ordering::SeqCst);
    }

    /// One searcher stops; whether it was the last.
    #[inline]
    pub(crate) fn end_search(&self, family: Family) -> bool {
        let before =
            self.searching[family.rank()].try_update(Ordering::SeqCst, Ordering::SeqCst, |count| {
                Some(count.saturating_sub(1))
            });
        debug_assert!(
            before != Ok(0),
            "a search ended that nobody counted: every end of a search follows its start, and a \
             count that went wrong would leave a poster believing a searcher is out there, a \
             wake lost"
        );
        before.is_ok_and(|before| before == 1)
    }

    /// The cost of a wake calibrated at start.
    pub(crate) fn wake_cost(&self) -> NanoDuration {
        NanoDuration(self.wake_cost_ns.load(Ordering::Relaxed))
    }

    /// Poses the cost of a wake, as a calibration would: for a test without workers, or one whose
    /// verdict must not follow the machine it runs on.
    #[cfg(any(test, all(feature = "test-support", debug_assertions)))]
    pub(crate) fn pose_wake_cost(&self, cost: NanoDuration) {
        self.wake_cost_ns.store(cost.0, Ordering::Relaxed);
    }

    /// The deadline set, if any.
    #[inline]
    pub(crate) fn deadline(&self) -> Option<Nanos> {
        let at = self.deadline.load(Ordering::Acquire);
        (at != NO_DEADLINE).then_some(Nanos(at))
    }

    /// The deadline set, unless the thread of the timekeeper runs, which keeps it alone.
    pub(crate) fn deadline_of_sleepers(&self) -> Option<Nanos> {
        if self.timekeeper().is_some() {
            return None;
        }
        self.deadline()
    }
}

/// Wakes one sleeper of `family`; whether one was woken. Nobody asleep, it leaves at once:
/// no shared write when every worker works. The one woken counts as
/// searching: counted before its bit is taken, so that it never ends a search not yet
/// begun; given back when no bit was taken. While counted, a post may have left its wake to
/// it: when it gives back the last count and a sleeper came meanwhile, it tries again, so
/// that no wake is lost.
pub(crate) fn wake_one(shared: &Shared, family: Family, start: usize) -> bool {
    let sleepers = &shared.sleep.sleepers[family.rank()];
    if sleepers.is_empty(Ordering::SeqCst) {
        return false;
    }
    loop {
        shared.sleep.begin_search(family);
        if let Some(sleeper) = sleepers.take_one(start) {
            unpark_participant(shared, sleeper);
            return true;
        }
        if !shared.sleep.end_search(family) || sleepers.is_empty(Ordering::SeqCst) {
            return false;
        }
    }
}

/// Wakes one sleeper of `family` after the caller wrote what the sleeper reads (a deadline,
/// a message to the owner of the performance hint, a measure). Two sides, each a write then
/// a read of what the other wrote: the waker writes its datum, then reads the bits of the
/// sleepers; the sleeper writes its bit, then reads the datum in its last check. Without a
/// barrier between the write and the read on each side, both reads may be served before
/// both writes are seen — a store buffer does it on x86-64 as on ARM, the release and
/// acquire orders do not forbid it — and the waker sees no sleeper while the sleeper sees
/// no datum: a lost wake. With a full barrier (`fence(SeqCst)`) on both sides, the two are
/// in one total order: whichever comes second sees the first. The sleeper's barrier is in
/// its sleep; this is the waker's. `notify` has passed its own already. A `SeqCst` read of
/// the sleepers that follows a `SeqCst` operation on the count of the searchers needs no
/// barrier of its own; a read with `Acquire` — the walk of the bits —
/// does.
pub(crate) fn wake_one_after_write(shared: &Shared, family: Family, start: usize) -> bool {
    fence(Ordering::SeqCst);
    wake_one(shared, family, start)
}

/// Wakes one worker of `family` asleep — never an attached thread: for work only workers
/// take (the shelf of the frame workers). Counted as searching before its bit is taken, as
/// in `wake_one`; whether one was woken.
pub(crate) fn wake_worker(shared: &Shared, family: Family, start: usize) -> bool {
    let sleepers = &shared.sleep.sleepers[family.rank()];
    let worker_asleep = || {
        let mut asleep = false;
        sleepers.each_from(0, usize::MAX, Within::All, |place| {
            asleep = place < shared.worker_places;
            false
        });
        asleep
    };
    if sleepers.is_empty(Ordering::SeqCst) {
        return false;
    }
    loop {
        shared.sleep.begin_search(family);
        let mut woken = None;
        sleepers.each_from(start, usize::MAX, Within::All, |place| {
            if place < shared.worker_places && sleepers.remove(place, Ordering::SeqCst) {
                woken = Some(place);
                return false;
            }
            true
        });
        if let Some(place) = woken {
            unpark_participant(shared, place);
            return true;
        }
        // As in `wake_one`: giving back the last count while a worker fell asleep meanwhile,
        // it tries again, so that no wake is lost.
        if !shared.sleep.end_search(family) {
            return false;
        }
        // The barrier before the looks at the sleepers and at the work that decide what
        // follows.
        fence(Ordering::SeqCst);
        if worker_asleep() {
            continue;
        }
        // No worker asleep: work any sleeper takes, posted while its wake was left to this
        // count, goes to one of them.
        if sleeper_work(shared, family) == SleeperWork::Anyone
            && shared.sleep.searching(family) == 0
        {
            return wake_one(shared, family, start);
        }
        return false;
    }
}

/// Why a participant stops counting as searching.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(crate) enum StopSearch {
    /// It found work and runs it.
    Found,
    /// It found none and goes to sleep. `attached`: it does not take the shelf of the frame
    /// workers.
    Sleeping { attached: bool },
    /// It leaves: its task ended, a wait refused, a departure, the stop.
    Leaving,
}

/// The one rule to stop counting as searching (§3.9), for a worker as for an attached
/// participant, on every path: the count is given back; the last searcher of the family wakes
/// another one that can take the work — when it found work (more may follow), or when work it
/// does not take waits in the family (the shelf of the frame workers for an attached thread
/// that sleeps; everything for one that leaves). Never the one that stops: its bit is not
/// set. A participant that declines to sleep because it sees work counts again as searching,
/// so that it comes back here if it leaves. Explored by the model checker in `wake_model`.
pub(crate) fn stop_searching(shared: &Shared, family: Family, place: usize, why: StopSearch) {
    if !shared.sleep.end_search(family) {
        return;
    }
    match why {
        StopSearch::Found => {
            notify(shared, family, place);
            return;
        }
        // A worker going to sleep takes every kind of work of its family itself: nothing to
        // pass on, no barrier to pay.
        StopSearch::Sleeping { attached: false } => return,
        StopSearch::Sleeping { attached: true } | StopSearch::Leaving => {}
    }
    // The barrier orders the count given back before the looks at the work and at the
    // sleepers, as a sleeper orders its bit before its last look.
    fence(Ordering::SeqCst);
    // What a sleeper takes, read once: every arm below decides on the same reading.
    match (why, sleeper_work(shared, family)) {
        // Work only the workers take: to a worker asleep — from an attached participant
        // going to sleep (it does not take it), or from one that leaves.
        (
            StopSearch::Sleeping { attached: true } | StopSearch::Leaving,
            SleeperWork::WorkersOnly,
        ) => {
            wake_worker(shared, family, place);
        }
        // Work any sleeper takes, left by one that leaves: to a sleeper, unless another
        // searches already and will find it.
        (StopSearch::Leaving, SleeperWork::Anyone) if shared.sleep.searching(family) == 0 => {
            wake_one(shared, family, place);
        }
        // No work left, but a deadline nobody keeps: the last searcher of service that
        // leaves — or an attached participant that sleeps without keeping time — wakes a
        // worker of service asleep, which keeps it.
        // A keeper in place keeps it already: no wake.
        (StopSearch::Leaving | StopSearch::Sleeping { attached: true }, SleeperWork::Nothing)
            if family == Family::Service
                && shared.sleep.deadline().is_some()
                && !shared.sleep.has_keeper()
                && shared.sleep.searching(family) == 0 =>
        {
            wake_worker(shared, family, place);
        }
        // Going to sleep, a participant takes every other kind of work itself.
        _ => {}
    }
}

/// A keeper of time that leaves its family (a reduction), counted as searching or not:
/// it gave the role back when it woke; a deadline left, nobody
/// keeping it and nobody searching, a worker of service asleep is woken to keep it. Counted,
/// it passed through `stop_searching` first, whose wake is then searching: no second one.
pub(crate) fn keeper_leaves(shared: &Shared, place: usize) {
    // The role given back, then the looks at the deadline, the keeper and the sleepers; a
    // worker going to sleep orders its bit before its look at the keeper the same way.
    fence(Ordering::SeqCst);
    if shared.sleep.deadline().is_some()
        && !shared.sleep.has_keeper()
        && shared.sleep.searching(Family::Service) == 0
    {
        wake_worker(shared, Family::Service, place);
    }
}

/// A keeper of time that gave the role back when it woke, and takes work or joins a measure
/// instead of sleeping again, hands the role over:
/// the role given back, and the deadline it may have posed without a wake, then a barrier,
/// then the looks at the deadline, at the keeper and at the searchers; a deadline left that
/// nobody keeps, and that no other worker of service searching will see when it sleeps or
/// pass on by the rule, goes to a worker of service asleep. A worker going to sleep orders its
/// bit before its look at the deadline the same way: one of the two sees the other. `counted`:
/// the caller counts among the searchers itself. While the timekeeper runs, nobody is woken:
/// it keeps the deadline; one that leaves meanwhile looks at the keeper after its mark taken off
/// (`timekeeper_leaves`), and wakes a sleeper of service for a deadline nobody keeps.
pub(crate) fn hand_over_time(shared: &Shared, place: usize, counted: bool) {
    #[cfg(test)]
    shared.sleep.hand_overs.fetch_add(1, Ordering::Relaxed);
    fence(Ordering::SeqCst);
    if shared.sleep.deadline().is_some()
        && shared.sleep.timekeeper().is_none()
        && !shared.sleep.has_keeper()
        && shared.sleep.searching(Family::Service) <= u32::from(counted)
    {
        // The last worker, its departure on its way: any sleeper, as `pass_time_on`.
        if shared.family_size(Family::Service) == 0 {
            wake_one(shared, Family::Service, place);
        } else {
            wake_worker(shared, Family::Service, place);
        }
    }
}

/// Hands the time over while the service has no worker: an attached participant that kept it as it
/// waited, or that a poser of a deadline woke, and now runs a task or ends its wait instead of
/// sleeping again, or the last worker of the service that leaves. The role given back when it woke,
/// a barrier, then the looks at the workers, at the deadline and at the keeper: a loop reads that
/// the service has no worker before its own barrier, so whoever is told of a deadline in its place
/// reads it here too. A deadline nobody keeps goes to a sleeper of the service — another
/// participant that waits, or the loop that plays its work, which reads the deadline again: posed
/// nearer meanwhile, it was told to this one alone. While the timekeeper runs, nobody is woken.
pub(crate) fn pass_time_on(shared: &Shared) {
    fence(Ordering::SeqCst);
    if shared.family_size(Family::Service) == 0
        && shared.sleep.deadline_of_sleepers().is_some()
        && !shared.sleep.has_keeper()
    {
        wake_one(shared, Family::Service, 0);
    }
}

/// After a post for `family`: wakes sleepers when nobody of the family searches already
/// (one for `chain`, more for `burst`).
#[inline]
pub(crate) fn notify(shared: &Shared, family: Family, start: usize) {
    fence(Ordering::SeqCst);
    if shared.sleep.searching(family) > 0 {
        return;
    }
    // One at least by its rule: 1 for a chain, `searchers_of` (one at least) for a burst.
    let count = shared.tunables.wake_count.load(Ordering::Relaxed);
    for _ in 0..count {
        if !wake_one(shared, family, start) {
            break;
        }
    }
}

/// Wakes up to `count` sleepers of `family` ahead of a frame (`prewake`): they spin, ready
/// when the roots arrive.
pub(crate) fn prewake(shared: &Shared, family: Family, count: u32) {
    for at in 0..count {
        if !wake_one(shared, family, at as usize) {
            break;
        }
    }
}

/// Wakes one waited worker asleep, from `start`: its bit taken, then
/// its thread unparked; whether one was. Nobody asleep, one read of the mask and no write. A
/// waited worker asleep counts free as one awake does: nothing is counted here.
pub(crate) fn wake_waited(shared: &Shared, start: usize) -> bool {
    let sleepers = &shared.sleep.waited_sleepers;
    if sleepers.is_empty(Ordering::SeqCst) {
        return false;
    }
    match sleepers.take_one(start) {
        Some(sleeper) => {
            wake_this_waited(shared, sleeper);
            true
        }
        None => false,
    }
}

/// Unparks the waited worker `sleeper`, its bit just taken.
fn wake_this_waited(shared: &Shared, sleeper: usize) {
    unpark_participant(shared, sleeper);
    #[cfg(test)]
    crate::participant::WaitedTestHooks::wait_asleep_again(
        &shared.waited_test.asleep_again_waits,
        &shared.sleep.waited_sleepers,
    );
}

/// Wakes every waited worker asleep, each once: a class changed, which each poses again at its
/// wake. One already asleep again, its class posed, is left there: a walk that took bits until none
/// is left would wake it anew as long as it falls asleep faster than this thread looks.
pub(crate) fn wake_every_waited(shared: &Shared) {
    // The class written, then the mask read: a waited worker that falls asleep meanwhile reads
    // the epoch of the class after its own barrier (`participant::take`, the sleep (S)).
    fence(Ordering::SeqCst);
    let sleepers = &shared.sleep.waited_sleepers;
    sleepers.each_from(0, usize::MAX, Within::All, |sleeper| {
        if sleepers.remove(sleeper, Ordering::SeqCst) {
            wake_this_waited(shared, sleeper);
        }
        true
    });
}

/// Wakes every sleeper of both families, each once (a stop, a measure of every core, a class or a
/// placement changed): one walk of the bits, as `wake_every_waited`. One that falls asleep behind
/// the walk reads what was written in the last look of its sleep, after its own barrier. Each counts
/// as searching before its bit is taken, as in `wake_one`; a bit another took first, the count is
/// given back by the rule of a participant that leaves: a post that left its wake to it is passed on.
pub(crate) fn wake_all(shared: &Shared) {
    // After a write the sleepers read (a measure launched): ordered before the masks.
    fence(Ordering::SeqCst);
    for family in Family::ALL {
        let sleepers = &shared.sleep.sleepers[family.rank()];
        sleepers.each_from(0, usize::MAX, Within::All, |sleeper| {
            shared.sleep.begin_search(family);
            if sleepers.remove(sleeper, Ordering::SeqCst) {
                unpark_participant(shared, sleeper);
                #[cfg(test)]
                crate::participant::WaitedTestHooks::wait_asleep_again(
                    &shared.waited_test.families_asleep_again_waits,
                    sleepers,
                );
            } else {
                stop_searching(shared, family, sleeper, StopSearch::Leaving);
            }
            true
        });
    }
}

/// Parks participant `place`, the calling thread: when `may_keep_time` and it becomes the
/// keeper of time, until its deadline at most; otherwise until woken. Whether it kept time.
pub(crate) fn park(shared: &Shared, place: usize, may_keep_time: bool) -> bool {
    let deadline = if may_keep_time {
        shared.sleep.become_keeper(place)
    } else {
        None
    };
    let Some(deadline) = deadline else {
        std::thread::park();
        return false;
    };
    if shared.sleep.timekeeper().is_some() {
        // The timekeeper keeps the deadline and fires what is due itself: the
        // deadlines posed tell it directly. A worker of service of a low class never sleeps on
        // a timer of its own; it keeps the role only to be woken when the timekeeper leaves.
        std::thread::park();
    } else {
        let now = shared.clock.now();
        if deadline > now {
            std::thread::park_timeout(core::time::Duration::from_nanos(
                deadline.saturating_since(now).0,
            ));
        }
    }
    shared.sleep.leave_keeper(place);
    true
}

/// Fixed (structure): the name of the thread of the timekeeper, as `task.thread.list` says it.
pub const TIMEKEEPER_THREAD: &str = "t3dd-timekeeper";

/// Starts the thread of the timekeeper, where the provider gives threads: listed with its role
/// and its class, `task.timekeeper_class`, asked and read back, then attached on the place of
/// participant kept for it, so that it fires what is due itself. Refused,
/// nothing is lost: each keeper of time sleeps until its deadline itself, as where no thread
/// exists. The growth that asks it waits until it took its place or knew it has none, where
/// its caller may wait; elsewhere (inside a task, a thread that never blocks), it takes its
/// place on its own thread, later. A stop read once its flag is posed makes no thread.
pub(crate) fn spawn_timekeeper(shared: &std::sync::Arc<Shared>) {
    use crate::threads::{CoreOccupancy, PinState, ThreadKind, ThreadRecord, ThreadState};
    use t3dd_topology::ReadBack;
    if shared.provider.max_threads() == 0
        || shared.sleep.timekeeper_asked.swap(true, Ordering::AcqRel)
    {
        return;
    }
    let (stack, class) = {
        let creation = shared.creation.locked();
        (
            creation.stack_bytes[Family::Service.rank()],
            creation.timekeeper_class,
        )
    };
    let Ok(enlisted) = shared.threads.enlist(ThreadRecord {
        name: TIMEKEEPER_THREAD.to_owned(),
        kind: ThreadKind::Timekeeper,
        requested: class,
        read_back: ReadBack::NotReadable,
        state: ThreadState::Ok,
        stack_bytes: Some(stack),
        occupancy: CoreOccupancy::Sleeping,
        participant: None,
        pinned: PinState::NotAsked,
        slack_refused: false,
        refusal: None,
        fallback: None,
    }) else {
        return;
    };
    let at = enlisted.at;
    // The stop waits for the thread from now on, until its last act (`TimekeeperEnd`). The
    // flag posed, a barrier, then the stop read again: the stop writes the stop, a barrier
    // (`write_stop`), then reads the flag. The two barriers are in one total order: if this one
    // comes first, the stop reads the flag up and waits for the thread; if the stop's comes
    // first, the stop is read here. A stop written after the growth read it — and before the
    // flag — thus never leaves a thread it does not wait for.
    shared.sleep.timekeeper_alive.store(true, Ordering::SeqCst);
    fence(Ordering::SeqCst);
    if shared.stopping.load(Ordering::Acquire) {
        // No thread: its listing given back, the flag taken down, the stop that read it up woken.
        shared.threads.release(at);
        crate::participant::timekeeper_ended(shared);
        return;
    }
    let waits = shared.provider.caller_may_block() && crate::participant::refuse_wait(None).is_ok();
    let (told, settled) = std::sync::mpsc::sync_channel::<()>(1);
    let end = TimekeeperEnd {
        shared: std::sync::Arc::clone(shared),
        at,
    };
    let spawned = shared.provider.spawn(
        TIMEKEEPER_THREAD,
        stack,
        Box::new(move || {
            // Dropped last, a panic that unwinds included: after the attachment below.
            let end = end;
            let shared = &end.shared;
            // Posed by the way of every thread of the scheduler: read back, listed, a refusal
            // told, the class it has noted for a growth from it.
            let (posed, read_back) = crate::participant::PosedClass::take(shared, at, class);
            // Its place of participant, to fire what is due on: refused (the stop came), the
            // thread leaves and every keeper of time sleeps until its deadline itself.
            // Its class read back given: the attaching neither reads it again nor lists it again.
            let attached = crate::participant::attach_timekeeper(shared, at, read_back);
            let _ = told.send(());
            if let Ok(mut attached) = attached {
                attached.keep_the_time(posed);
            }
        }),
    );
    match spawned {
        // A thread that ended before it told leaves the channel closed: no wait.
        Ok(()) if waits => {
            let _ = settled.recv();
        }
        Ok(()) => {}
        // The body never runs: its end, dropped with it, gave the listing back.
        Err(_) => {}
    }
}

/// The end of the thread of the timekeeper, dropped as its body ends, by the stop or by a panic
/// it did not take up, after its attachment: its mark taken off, its listing given back, then
/// the stop that waits for it woken — its last act.
struct TimekeeperEnd {
    shared: std::sync::Arc<Shared>,
    /// Its place in the list of threads.
    at: usize,
}

impl Drop for TimekeeperEnd {
    fn drop(&mut self) {
        let shared = &*self.shared;
        timekeeper_leaves(shared);
        shared.threads.release(self.at);
        crate::participant::timekeeper_ended(shared);
    }
}

/// The thread of the timekeeper leaves: from now on every keeper of time sleeps until its
/// deadline itself; the keeper in place is woken to do so or, with none, a sleeper of service
/// when a deadline is set. A thread that never took its role (refused, or the stop came first)
/// changes nothing.
fn timekeeper_leaves(shared: &Shared) {
    if shared.sleep.timekeeper_place.swap(0, Ordering::AcqRel) == 0 {
        return;
    }
    // The mark taken off, then the look at the keeper and at the deadline: a poser writes its
    // deadline, then reads the mark (`Sleep::set_deadline`), so one of the two sees the other.
    fence(Ordering::SeqCst);
    match shared.sleep.keeper.load(Ordering::Acquire) {
        0 => {
            if shared.sleep.deadline().is_some() {
                wake_one(shared, Family::Service, 0);
            }
        }
        keeper => unpark_participant(shared, usize::try_from(keeper - 1).unwrap_or(0)),
    }
}

/// Wakes the thread of the timekeeper, if it was made: the stop, which it then sees.
pub(crate) fn wake_timekeeper(shared: &Shared) {
    if let Some(timekeeper) = shared.sleep.timekeeper.get() {
        timekeeper.unpark();
    }
}

/// Tells the thread of the timekeeper, when it runs, that the deadline moved: it reads it again.
/// After the deadline written and a barrier. Whether it runs.
fn tell_timekeeper(shared: &Shared) -> bool {
    match shared.sleep.timekeeper() {
        Some(timekeeper) => {
            timekeeper.unpark();
            true
        }
        None => false,
    }
}

/// Spins until `has_work` says so or `spin` is spent, reading the clock every
/// `SPIN_CLOCK_READ_EVERY` iterations; whether work came, and the time spun.
#[inline]
pub(crate) fn spin(
    shared: &Shared,
    spin: NanoDuration,
    mut has_work: impl FnMut() -> bool,
) -> (bool, NanoDuration) {
    if spin.0 == 0 {
        return (false, NanoDuration(0));
    }
    let started = shared.clock.now();
    let mut iterations: u32 = 0;
    loop {
        if has_work() {
            return (true, shared.clock.now().saturating_since(started));
        }
        core::hint::spin_loop();
        iterations = iterations.wrapping_add(1);
        if iterations.is_multiple_of(SPIN_CLOCK_READ_EVERY) {
            let spent = shared.clock.now().saturating_since(started);
            if spent >= spin {
                return (false, spent);
            }
        }
    }
}

/// Recomputes the spinning of each family from the cost of a wake and the period:
/// `ratio × cost`, capped by `max_fraction × period`.
pub(crate) fn refresh_spin(shared: &Shared) {
    let cost = shared.sleep.wake_cost();
    let period = NanoDuration(shared.tunables.frame_period_ns.load(Ordering::Relaxed));
    let cap = fraction_of(period, real_of(&shared.tunables.spin_max_fraction));
    for family in Family::ALL {
        let ratio = real_of(&shared.tunables.spin_ratio[family.rank()]);
        let wanted = fraction_of(cost, ratio);
        shared.tunables.spin_ns[family.rank()].store(wanted.min(cap), Ordering::Relaxed);
    }
}

impl Sleep {
    /// Sets the deadline the keeper sleeps until, and what runs then; wakes the keeper so
    /// that it counts again, or a sleeper of service that becomes one.
    pub(crate) fn set_deadline(
        shared: &Shared,
        at: Option<(Nanos, &'static TaskKind, TaskPayload)>,
    ) {
        let cleared = at.is_none();
        shared.sleep.store_deadline(at);
        // The deadline written, then the look at the keeper: facing a
        // keeper that leaves — the role given back, a barrier, the look at the deadline —
        // one of the two sees the other, so a deadline armed as the keeper leaves is never
        // left to nobody. The barrier also orders the write before the look at the sleepers.
        fence(Ordering::SeqCst);
        // The timekeeper, when it runs, keeps every deadline: told directly, whatever the
        // workers of service do; one that leaves meanwhile reads the deadline
        // after its mark taken off (`timekeeper_leaves`).
        if tell_timekeeper(shared) {
            return;
        }
        match shared.sleep.keeper.load(Ordering::Acquire) {
            // A deadline cleared has nobody to keep it: the keeper alone is told.
            0 if cleared => {}
            0 => {
                wake_one(shared, Family::Service, 0);
            }
            keeper => unpark_participant(shared, usize::try_from(keeper - 1).unwrap_or(0)),
        }
    }

    /// Sets the deadline as `set_deadline` does, posed by participant `poser`: when it is the
    /// worker of service running what was due as the keeper of time, no sleeper is woken —
    /// that worker sees it when it sleeps again, or hands the role over if it takes work
    /// instead. Only the wake of a sleeper is skipped:
    /// after a barrier, a keeper in place, another worker, is woken when the
    /// deadline posed comes before the one in place, which it sleeps until.
    pub(crate) fn set_deadline_from(
        shared: &Shared,
        at: Option<(Nanos, &'static TaskKind, TaskPayload)>,
        poser: usize,
    ) {
        let mark = u64::try_from(poser).map_or(0, |place| place + 1);
        if mark != 0 && shared.sleep.timekeeper_place.load(Ordering::Acquire) == mark {
            // The timekeeper posing from what it fired: it reads the deadline at its next turn.
            shared.sleep.store_deadline(at);
            return;
        }
        if mark == 0 || shared.sleep.returning_keeper.load(Ordering::Relaxed) != mark {
            Self::set_deadline(shared, at);
            return;
        }
        let before = shared.sleep.deadline.load(Ordering::Acquire);
        let nearer = at.is_some_and(|(at, _, _)| at.0 < before);
        shared.sleep.store_deadline(at);
        if !nearer {
            return;
        }
        // The deadline written, then the look at the timekeeper and at the keeper, as
        // `set_deadline` does.
        fence(Ordering::SeqCst);
        if tell_timekeeper(shared) {
            return;
        }
        let keeper = shared.sleep.keeper.load(Ordering::Acquire);
        if keeper != 0 && keeper != mark {
            unpark_participant(shared, usize::try_from(keeper - 1).unwrap_or(0));
        }
    }

    /// Participant `place`, a worker of service woken as the keeper of time, runs what was due
    /// (`Some`), or has run it (`None`).
    pub(crate) fn mark_returning_keeper(&self, place: Option<usize>) {
        let mark = place.map_or(0, |place| u64::try_from(place).map_or(0, |place| place + 1));
        self.returning_keeper.store(mark, Ordering::Relaxed);
    }

    /// The place of participant of the thread of the timekeeper, once it runs. For the tests.
    #[cfg(test)]
    pub(crate) fn timekeeper_place(&self) -> Option<usize> {
        let mark = self.timekeeper_place.load(Ordering::Acquire);
        usize::try_from(mark).ok()?.checked_sub(1)
    }

    /// The thread of the timekeeper, while it runs: none before, and none once it left.
    fn timekeeper(&self) -> Option<&std::thread::Thread> {
        if self.timekeeper_place.load(Ordering::Acquire) == 0 {
            return None;
        }
        self.timekeeper.get()
    }

    /// The thread of the timekeeper, attached at participant `place`, takes its role: the
    /// keepers of time tell it from now on, and its own poses of the deadline wake nobody.
    pub(crate) fn set_timekeeper(&self, thread: std::thread::Thread, place: usize) {
        // The thread first: whoever reads the mark finds the thread to tell.
        let _ = self.timekeeper.set(thread);
        self.timekeeper_place.store(
            u64::try_from(place).map_or(0, |place| place + 1),
            Ordering::Release,
        );
    }

    /// Whether the thread of the timekeeper was given and has not ended: the stop waits for it.
    pub(crate) fn timekeeper_alive(&self) -> bool {
        self.timekeeper_alive.load(Ordering::SeqCst)
    }

    /// The thread of the timekeeper made its last act: the stop no longer waits for it.
    pub(crate) fn timekeeper_gone(&self) {
        self.timekeeper_alive.store(false, Ordering::SeqCst);
    }

    /// Becomes the keeper of time if a deadline is set and there is none: the deadline to
    /// park until. The role taken, a barrier, then the deadline read again:
    /// facing a poser — its deadline written, a barrier, the look at the keeper — one of
    /// the two sees the other, so a nearer deadline posed as it takes the role is either read
    /// here or told to it.
    pub(crate) fn become_keeper(&self, me: usize) -> Option<Nanos> {
        self.deadline()?;
        let mark = u64::try_from(me).ok()? + 1;
        self.keeper
            .compare_exchange(0, mark, Ordering::SeqCst, Ordering::Acquire)
            .ok()?;
        fence(Ordering::SeqCst);
        // Cleared meanwhile: the keeper parks until told, at the latest a deadline far away.
        Some(self.deadline().unwrap_or(Nanos(NO_DEADLINE)))
    }

    /// Whether a participant keeps time.
    #[inline]
    pub(crate) fn has_keeper(&self) -> bool {
        self.keeper.load(Ordering::Acquire) != 0
    }

    /// The place of the keeper of time, if one keeps it. For the tests.
    #[cfg(test)]
    pub(crate) fn keeper_place(&self) -> Option<usize> {
        let mark = self.keeper.load(Ordering::Acquire);
        usize::try_from(mark).ok()?.checked_sub(1)
    }

    /// Leaves the role of keeper.
    pub(crate) fn leave_keeper(&self, me: usize) {
        if let Ok(mark) = u64::try_from(me) {
            let _ = self
                .keeper
                .compare_exchange(mark + 1, 0, Ordering::AcqRel, Ordering::Acquire);
        }
    }

    /// Stores the deadline and what runs then, together: a newer deposit replaces the one
    /// in place; `None` clears it. Then the copy of the deadline is brought in accord.
    fn store_deadline(&self, at: Option<(Nanos, &'static TaskKind, TaskPayload)>) {
        match at {
            None => while self.deadline_task.pop().is_some() {},
            Some((at, kind, payload)) => {
                let mut deadline = Deadline { at, kind, payload };
                while let Err(back) = self.deadline_task.push(deadline) {
                    deadline = back;
                    // The older one gives way.
                    while self.deadline_task.pop().is_some() {}
                }
            }
        }
        self.settle();
    }

    /// Takes what runs at the deadline, if it is past at `now`: once, with its own deadline.
    /// One load when nothing is due; otherwise the copy is brought in accord with the queue,
    /// so that the keeper never turns on a stale copy.
    pub(crate) fn take_due(&self, now: Nanos) -> Option<(&'static TaskKind, TaskPayload)> {
        let at = self.deadline.load(Ordering::Acquire);
        if at == NO_DEADLINE || now.0 < at {
            return None;
        }
        let Some(due) = self.deadline_task.pop() else {
            self.settle();
            return None;
        };
        if now < due.at {
            // Not reached: put back — a newer deposit that took the place wins — and the
            // copy says when.
            if self.deadline_task.push(due).is_ok() {
                self.settle();
            }
            return None;
        }
        self.settle();
        Some((due.kind, due.payload))
    }

    /// What a keeper of time woken takes due at `now`: nothing while the thread of the
    /// timekeeper runs, which fires it itself, so that what is due never waits for a worker of a
    /// low class; `take_due` otherwise.
    pub(crate) fn take_due_as_keeper(
        &self,
        now: Nanos,
    ) -> Option<(&'static TaskKind, TaskPayload)> {
        if self.timekeeper().is_some() {
            return None;
        }
        self.take_due(now)
    }

    /// Brings the copy of the deadline in accord with the queue: the deadline in the queue,
    /// or none. Each look at the queue ends on a fresh read of the copy, never on a value read
    /// before, so that a copy cleared meanwhile by another — even one of the same instant —
    /// is seen and written back; whoever writes the copy looks at the queue again after. A
    /// deadline deposited meanwhile is never lost, and the copy never stays set over an
    /// empty queue.
    fn settle(&self) {
        loop {
            let wanted = match self.deadline_task.pop() {
                None => NO_DEADLINE,
                Some(found) => {
                    let at = found.at.0;
                    if self.deadline_task.push(found).is_err() {
                        // A newer deposit took the place: its depositor settles.
                        return;
                    }
                    at
                }
            };
            let fresh = self.deadline.load(Ordering::Acquire);
            if wanted == fresh {
                return;
            }
            // Written only over the copy just read; refused, another wrote it: look again.
            let _written = self
                .deadline
                .compare_exchange(fresh, wanted, Ordering::AcqRel, Ordering::Acquire)
                .is_ok();
        }
    }

    /// Whether the copy of the deadline and the queue agree: a deadline in the queue and its
    /// copy set, or neither. For the tests, at rest.
    #[cfg(test)]
    fn in_accord(&self) -> bool {
        match self.deadline_task.pop() {
            Some(found) => {
                let set = self.deadline.load(Ordering::Acquire) == found.at.0;
                self.deadline_task.push(found).is_ok() && set
            }
            None => self.deadline.load(Ordering::Acquire) == NO_DEADLINE,
        }
    }
}

/// What the wakes timed by the calibration say, in nanoseconds.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
struct WakeCost {
    median: u64,
    p90: u64,
    /// The cost of a wake kept.
    chosen: u64,
    dispersed: bool,
}

/// The cost of a wake that `samples` give: their median, or the percentile of the setting when
/// they are too dispersed. They are on either side of the median: a machine paused by others for
/// most of a calibration moves the median itself, and its slowest wakes stay near it.
fn wake_cost_of(samples: &mut [u64], rules: &StartRules) -> WakeCost {
    use t3dd_base::noise::real;
    samples.sort_unstable();
    let at = |percent: u64| -> u64 {
        let last = samples.len().saturating_sub(1);
        let index =
            usize::try_from(u64::try_from(last).unwrap_or(0) * percent / PERCENT).unwrap_or(0);
        samples.get(index).copied().unwrap_or(0)
    };
    let (median, p90) = (at(MEDIAN_PERCENTILE), at(DISPERSION_PERCENTILE));
    let undisturbed = at(u64::from(rules.fallback_percentile));
    let most = rules.max_dispersion;
    let dispersed = real(p90) > most * real(median) || real(median) > most * real(undisturbed);
    WakeCost {
        median,
        p90,
        chosen: if dispersed { undisturbed } else { median },
        dispersed,
    }
}

/// The pinger of the calibration (§3.9): `rules.round_trips` wakes thrown to the ponger — woken by
/// `wake_ponger` — and back, each timed; the median (or, too dispersed, the percentile of the
/// setting) is the cost of a wake on this machine. Before each throw the ponger rests
/// `rules.rest`, asleep: its wake alone is timed then, from the throw to the instant it saw the
/// ball, which is what a worker that just went to sleep costs. Without a rest, the whole trip is
/// timed, between two threads that barely sleep: some systems answer that far sooner than a real
/// wake (100 to 400 ns under Windows, against microseconds). Off the frame, at start; bounded by
/// `rules.max_duration` (`task.spin_calibration.max_ms`).
pub(crate) fn calibrate_as_pinger(shared: &Shared, wake_ponger: &dyn Fn(), rules: &StartRules) {
    let ball = &shared.sleep.ball;
    let started = shared.clock.now();
    let max_duration = rules.max_duration;
    let mut samples: Vec<u64> = Vec::with_capacity(rules.round_trips as usize);
    'trips: for _ in 0..rules.round_trips {
        let resting = shared.clock.now();
        // The core given up between two reads: a ponger that shares it goes to sleep too.
        while shared.clock.now().saturating_since(resting) < rules.rest {
            std::thread::yield_now();
        }
        let thrown = shared.clock.now();
        if thrown.saturating_since(started) > max_duration {
            break;
        }
        ball.store(BALL_PING, Ordering::Release);
        wake_ponger();
        while ball.load(Ordering::Acquire) != BALL_PONG {
            let spent = shared.clock.now().saturating_since(started);
            let Some(left) = max_duration.0.checked_sub(spent.0) else {
                break 'trips;
            };
            std::thread::park_timeout(core::time::Duration::from_nanos(left));
        }
        let end = if rules.rest.0 == 0 {
            shared.clock.now()
        } else {
            Nanos(shared.sleep.ball_seen_ns.load(Ordering::Relaxed))
        };
        samples.push(end.saturating_since(thrown).0);
        let _ = ball.compare_exchange(BALL_PONG, BALL_IDLE, Ordering::AcqRel, Ordering::Acquire);
    }
    ball.store(BALL_DONE, Ordering::Release);
    wake_ponger();
    let ended = shared.clock.now();
    let WakeCost {
        median,
        p90,
        chosen,
        dispersed,
    } = wake_cost_of(&mut samples, rules);
    shared.sleep.wake_cost_ns.store(chosen, Ordering::Relaxed);
    if let Ok(mut report) = shared.sleep.calibration.try_borrow_mut() {
        *report = Some(SpinCalibration {
            round_trips: t3dd_base::saturated_u32(samples.len()),
            median: NanoDuration(median),
            p90: NanoDuration(p90),
            chosen: NanoDuration(chosen),
            fallback_used: dispersed,
            started,
            ended,
        });
    }
    refresh_spin(shared);
}

/// Fixed (format): the names of the two threads a start without two workers of the frame
/// calibrates the wake on, ended and joined before the start returns: what a provider of threads
/// that counts the threads of the scheduler tells apart.
#[cfg(any(test, all(feature = "test-support", debug_assertions)))]
pub const WAKE_CALIBRATION_THREADS: [&str; 2] = [WAKE_PINGER_THREAD, WAKE_PONGER_THREAD];
/// Fixed (format): see `WAKE_CALIBRATION_THREADS`.
const WAKE_PINGER_THREAD: &str = "t3dd-wake-pinger";
/// Fixed (format): see `WAKE_CALIBRATION_THREADS`.
const WAKE_PONGER_THREAD: &str = "t3dd-wake-ponger";

/// The calibration of the wake of a start without two workers of the frame (§3.9): the cost of
/// a wake is a property of the machine, measured once, at the start, between two threads made
/// for it, at the class of the workers of the frame, with their stack, then ended and joined by
/// the start, which waits for them, off every image. Each body holds a sender of `ended`: the
/// start waits until every body ran to its end or was dropped unrun, never on a count of the
/// threads made. Where the provider gives fewer than two threads, or one is refused: nothing
/// measured, which the start says.
pub(crate) fn calibrate_on_threads_of_its_own(shared: &std::sync::Arc<Shared>) {
    if shared.provider.max_threads() < crate::participant::CALIBRATION_WORKERS_LEAST {
        return;
    }
    let class = shared.tunables.class_of(Family::Frame);
    let stack = shared.creation.locked().stack_bytes[Family::Frame.rank()];
    let (ended, joined) = std::sync::mpsc::channel::<()>();
    let pinger_thread = std::sync::Arc::new(std::sync::OnceLock::<std::thread::Thread>::new());
    let (given, ponger_thread) = std::sync::mpsc::channel::<std::thread::Thread>();
    let ponger = {
        let shared = std::sync::Arc::clone(shared);
        let pinger_thread = std::sync::Arc::clone(&pinger_thread);
        let end = ended.clone();
        Box::new(move || {
            let _end = end;
            let _class = t3dd_topology::apply_class_to_current_thread(class);
            let _ = given.send(std::thread::current());
            calibrate_as_ponger(&shared, &|| {
                if let Some(pinger) = pinger_thread.get() {
                    pinger.unpark();
                }
            });
        })
    };
    if shared
        .provider
        .spawn(WAKE_PONGER_THREAD, stack, ponger)
        .is_err()
    {
        return;
    }
    if let Ok(ponger) = ponger_thread.recv() {
        let pinger = {
            let end = ended.clone();
            // Falls with the body, run to its end, unwound by a panic, or dropped unrun by the
            // provider: the ponger is told the calibration is done, and ends.
            let release = PongerRelease {
                shared: std::sync::Arc::clone(shared),
                ponger,
            };
            Box::new(move || {
                let _end = end;
                // Taken whole into the body: it falls there, before `_end`.
                let release = release;
                let _class = t3dd_topology::apply_class_to_current_thread(class);
                let _set = pinger_thread.set(std::thread::current());
                let shared = &release.shared;
                calibrate_as_pinger(shared, &|| release.ponger.unpark(), &shared.rules);
            })
        };
        // No pinger: its body fell with its release, which told the ponger to end.
        let _ = shared.provider.spawn(WAKE_PINGER_THREAD, stack, pinger);
    }
    drop(ended);
    // Every sender gone: each body ended, or was dropped without running.
    while joined.recv().is_ok() {}
}

/// Tells the ponger of the calibration it is done as it falls, with the body of the pinger that
/// holds it: whatever becomes of that body, the ponger ends, and the start that waits for both
/// returns.
struct PongerRelease {
    shared: std::sync::Arc<Shared>,
    ponger: std::thread::Thread,
}

impl Drop for PongerRelease {
    fn drop(&mut self) {
        self.shared.sleep.ball.store(BALL_DONE, Ordering::Release);
        self.ponger.unpark();
    }
}

/// The ponger of the calibration: sends the ball back until the pinger says it is done.
pub(crate) fn calibrate_as_ponger(shared: &Shared, wake_pinger: &dyn Fn()) {
    let ball = &shared.sleep.ball;
    loop {
        match ball.load(Ordering::Acquire) {
            // Only a ping is answered: a "done" the pinger wrote meanwhile is never
            // overwritten.
            BALL_PING => {
                // Read by the pinger once it sees the ball back: the exchange orders it.
                let seen = shared.clock.now().0;
                shared.sleep.ball_seen_ns.store(seen, Ordering::Relaxed);
                if ball
                    .compare_exchange(BALL_PING, BALL_PONG, Ordering::AcqRel, Ordering::Acquire)
                    .is_ok()
                {
                    wake_pinger();
                }
            }
            BALL_DONE => return,
            _ if shared.stopping.load(Ordering::Acquire) => return,
            _ => std::thread::park(),
        }
    }
}

/// A deadline far after any test: the last instant but one.
#[cfg(test)]
const FAR_AHEAD: t3dd_base::Nanos = t3dd_base::Nanos(u64::MAX - 1);

#[cfg(test)]
mod tests {
    use core::sync::atomic::{AtomicBool, Ordering};
    use std::sync::Arc;

    use t3dd_base::Nanos;

    use super::{Deadline, FAR_AHEAD, Sleep};
    use crate::fixed::TaskPayload;

    /// Deadlines set on one thread, taken on another: a task is only ever taken with its
    /// own deadline — the even payloads are due, the odd ones never.
    #[test]
    fn a_due_task_comes_with_its_own_deadline() {
        const ROUNDS: u64 = 100_000;
        let sleep = Arc::new(Sleep::new(1));
        let setter = {
            let sleep = Arc::clone(&sleep);
            std::thread::spawn(move || {
                for round in 0..ROUNDS {
                    let at = if round % 2 == 0 { Nanos(0) } else { FAR_AHEAD };
                    sleep.store_deadline(Some((
                        at,
                        &crate::test_support::DOES_NOTHING,
                        TaskPayload([round, 0, 0, 0]),
                    )));
                }
            })
        };
        let (sender, receiver) = std::sync::mpsc::channel();
        let taker = {
            let sleep = Arc::clone(&sleep);
            std::thread::spawn(move || {
                let mut taken = 0_u64;
                for _ in 0..ROUNDS {
                    if let Some((_, payload)) = sleep.take_due(Nanos(1)) {
                        assert_eq!(payload.0[0] % 2, 0, "a task taken with another's deadline");
                        taken += 1;
                    }
                }
                let _ = sender.send(taken);
            })
        };
        let Ok(taken) = receiver.recv_timeout(t3dd_base::test_support::TEST_WAIT_LIMIT) else {
            panic!("the taker did not end in time");
        };
        assert!(setter.join().is_ok() && taker.join().is_ok());
        assert!(taken <= ROUNDS);
    }

    /// A search ended and begun in turn counts down to the last
    /// searcher; an end that nobody began is said in a build of development.
    #[test]
    #[cfg(debug_assertions)]
    fn an_end_of_a_search_nobody_began_is_said() {
        use crate::participant::Family;

        let sleep = Sleep::new(1);
        sleep.begin_search(Family::Frame);
        sleep.begin_search(Family::Frame);
        assert!(!sleep.end_search(Family::Frame));
        assert!(sleep.end_search(Family::Frame));
        let ended =
            std::thread::scope(|scope| scope.spawn(|| sleep.end_search(Family::Frame)).join());
        assert!(ended.is_err(), "the count already at zero went unsaid");
    }

    /// The race that lost a deadline, played step by step: a deadline due is taken while a
    /// new one of the same instant is deposited, and the depositor holds it out of the queue
    /// (between the pop and the push of its look) when the taker clears the copy. The
    /// depositor then ends its look: it must see the copy gone — not trust the one it read
    /// before, of the same instant — and write it back, or the deadline would never fire.
    #[test]
    fn a_deadline_of_the_same_instant_is_never_lost() {
        let sleep = Sleep::new(1);
        let deadline = |round| Deadline {
            at: Nanos(5),
            kind: &crate::test_support::DOES_NOTHING,
            payload: TaskPayload([round, 0, 0, 0]),
        };
        sleep.store_deadline(Some((
            Nanos(5),
            &crate::test_support::DOES_NOTHING,
            TaskPayload([0, 0, 0, 0]),
        )));
        // The taker takes the deadline due.
        assert!(sleep.deadline_task.pop().is_some());
        // The depositor puts the new one in, reads the copy (the same instant), and holds
        // it out of the queue for its look.
        assert!(sleep.deadline_task.push(deadline(1)).is_ok());
        let held = sleep.deadline_task.pop();
        // The taker brings the copy in accord: it finds the queue empty and clears it.
        sleep.settle();
        // The depositor puts its deadline back and ends its look.
        assert!(held.is_some_and(|held| sleep.deadline_task.push(held).is_ok()));
        sleep.settle();
        assert!(
            sleep.in_accord(),
            "a deadline in the queue with its copy cleared: lost"
        );
        assert_eq!(sleep.deadline(), Some(Nanos(5)));
    }

    /// Deadlines already past, and some to come, armed on one thread while another takes
    /// them: at rest the copy and the queue agree, and once all is taken the copy is clear —
    /// no keeper ever turns on a deadline that is not there.
    #[test]
    fn the_copy_of_the_deadline_follows_its_queue() {
        const ROUNDS: u64 = 200_000;
        let sleep = Arc::new(Sleep::new(1));
        let stop = Arc::new(AtomicBool::new(false));
        let armer = {
            let sleep = Arc::clone(&sleep);
            std::thread::spawn(move || {
                for round in 0..ROUNDS {
                    // Past ones, of the same instant often; a far one from time to time.
                    let at = if round % 7 == 0 {
                        FAR_AHEAD
                    } else {
                        Nanos(round % 3)
                    };
                    sleep.store_deadline(Some((
                        at,
                        &crate::test_support::DOES_NOTHING,
                        TaskPayload([round, 0, 0, 0]),
                    )));
                }
            })
        };
        // The taker stops as the guard falls, whatever way the test ends.
        let stopped = t3dd_base::test_support::Lift::releasing(&stop);
        let taker = {
            let (sleep, stop) = (Arc::clone(&sleep), Arc::clone(&stop));
            std::thread::spawn(move || {
                while !stop.load(Ordering::Acquire) {
                    let _ = sleep.take_due(Nanos(10));
                }
            })
        };
        let armed = armer.join().is_ok();
        drop(stopped);
        assert!(armed && taker.join().is_ok());
        assert!(sleep.in_accord(), "copy {:?}", sleep.deadline());
        // What is due is taken, then nothing is left set.
        while sleep.take_due(FAR_AHEAD).is_some() {}
        assert!(sleep.in_accord());
        assert_eq!(sleep.deadline(), None);
    }
}

#[cfg(test)]
mod calibration_tests {
    use core::sync::atomic::Ordering;
    use core::time::Duration;
    use std::sync::mpsc;
    use t3dd_base::test_support::TEST_WAIT_LIMIT;

    use super::{
        BALL_DONE, BALL_IDLE, calibrate_as_pinger, calibrate_as_ponger, unpark_participant,
        wake_cost_of,
    };
    use crate::participant::{AttachedRole, SchedulerConfig, StartRules, TaskError};
    use crate::test_support::threadless_on;
    use crate::threads::CoreOccupancy;
    use t3dd_base::NanoDuration;
    use t3dd_topology::test_support::one_level_machine;

    /// Rounds of the test: each lasts the longest a calibration may, 20 ms.
    const ROUNDS: usize = 25;
    /// Round trips asked: more than fit in the bound, so that the pinger stops at it,
    /// often in the middle of a trip.
    const ROUND_TRIPS: u32 = 1_000_000;

    /// The rules of a calibration of the tests, which lasts `max_duration`, its ponger resting
    /// `rest` before each wake.
    fn rules(max_duration: NanoDuration, rest: NanoDuration) -> StartRules {
        StartRules {
            round_trips: ROUND_TRIPS,
            max_dispersion: 1.5,
            fallback_percentile: 90,
            max_duration,
            rest,
            service_wait: NanoDuration(0),
        }
    }

    /// Wakes paused by the other programs for most of the calibration give the wake nothing
    /// disturbed, as those paused for a tenth of it do. Fault seen failing: the dispersion read
    /// above the median only (900 microseconds kept, one start in twenty on a loaded machine).
    #[test]
    fn a_calibration_mostly_paused_keeps_the_wake_nothing_disturbs() {
        let rules = StartRules {
            max_dispersion: 4.0,
            fallback_percentile: 10,
            ..rules(NanoDuration(0), NanoDuration(0))
        };
        let of = |quiet: usize, paused: usize| {
            let mut samples = vec![900_000; paused];
            samples.extend(vec![6_000; quiet]);
            let cost = wake_cost_of(&mut samples, &rules);
            (cost.chosen, cost.dispersed)
        };
        assert_eq!(of(100, 0), (6_000, false));
        assert_eq!(of(80, 20), (6_000, true));
        assert_eq!(of(30, 70), (6_000, true));
        // Paused throughout, it is what a wake costs there.
        assert_eq!(of(0, 100), (900_000, false));
    }

    /// `task.spin_calibration.rest_us`: the ponger rests before each wake, so that a calibration
    /// lasts at least one rest for each of its trips, whatever the load of the machine. Without the
    /// rest, two threads that never sleep would answer each other in far less than a wake. Fault
    /// seen failing: the rest left out (twenty trips in far less than twenty rests).
    #[test]
    fn the_ponger_rests_before_each_wake() {
        let config = SchedulerConfig::for_tests(0, 0);
        let scheduler = threadless_on(&config, &one_level_machine(2));
        let shared = &scheduler.shared;
        let rest = NanoDuration::from_millis(1);
        // The bound only ends a calibration nobody answers: a loaded machine stays far below it.
        let rules = StartRules {
            round_trips: 20,
            ..rules(NanoDuration::from_millis(10_000), rest)
        };
        std::thread::scope(|scope| {
            let pinger = std::thread::current();
            let ponger = scope.spawn(move || calibrate_as_ponger(shared, &|| pinger.unpark()));
            let ponger = ponger.thread().clone();
            calibrate_as_pinger(shared, &|| ponger.unpark(), &rules);
        });
        let report = *shared.sleep.calibration.borrow();
        let report = report.unwrap_or_else(|| panic!("a calibration ended"));
        let lasted = report.ended.saturating_since(report.started);
        assert_eq!(report.round_trips, rules.round_trips);
        let rests = NanoDuration(rest.0 * u64::from(rules.round_trips));
        assert!(lasted >= rests, "{lasted:?} for {rests:?} of rest");
    }

    /// `task.spin_calibration.max_ms`: a pinger that no ponger
    /// answers calibrates as long as its bound, and no shorter: the shortest bound the setting
    /// admits ends it sooner than the default, which the shortest of its measures shows
    /// whatever the load.
    #[test]
    fn the_calibration_lasts_its_bound() {
        use crate::commands::TaskSpinCalibrationSettings;

        let config = SchedulerConfig::for_tests(0, 0);
        let scheduler = threadless_on(&config, &one_level_machine(2));
        let shared = &scheduler.shared;
        let ms = |ms: u32| t3dd_base::NanoDuration(u64::from(ms) * t3dd_base::NS_PER_MS);
        let shortest = ms(*TaskSpinCalibrationSettings::MAX_MS_RANGE.start());
        let default = ms(TaskSpinCalibrationSettings::MAX_MS_DEFAULT);
        let lasted = |bound: t3dd_base::NanoDuration| {
            let started = std::time::Instant::now();
            // A place nobody holds: no ponger ever answers.
            calibrate_as_pinger(shared, &|| {}, &rules(bound, NanoDuration(0)));
            shared.sleep.ball.store(BALL_IDLE, Ordering::Release);
            started.elapsed()
        };
        let long = lasted(default);
        assert!(long >= Duration::from_nanos(default.0), "{long:?}");
        // The shortest bound ends the calibration sooner than the default: the setting
        // changes what it bounds. A suspension of the thread only lengthens a measure, so the
        // shortest of the measures is kept, measured again until one ends under the default,
        // under a bound: the fact is waited for, on a loaded machine too.
        let started = std::time::Instant::now();
        let mut shortest_seen = Duration::MAX;
        while shortest_seen >= Duration::from_nanos(default.0)
            && started.elapsed() < TEST_WAIT_LIMIT
        {
            let short = lasted(shortest);
            assert!(short >= Duration::from_nanos(shortest.0), "{short:?}");
            shortest_seen = shortest_seen.min(short);
        }
        assert!(
            shortest_seen < Duration::from_nanos(default.0),
            "{shortest_seen:?}"
        );
    }

    /// The pinger that stops at its bound of time writes "done" while the ponger may be
    /// answering: the answer never overwrites it, and the ponger always ends.
    #[test]
    fn the_ponger_always_ends_when_the_pinger_stops_at_its_bound() -> Result<(), TaskError> {
        let config = SchedulerConfig::for_tests(0, 0);
        let scheduler = threadless_on(&config, &one_level_machine(2));
        let pinger = scheduler
            .attach_current_thread(AttachedRole::Participant("pinger"), CoreOccupancy::Sleeping)?;
        let pinger_place = pinger.id().map_or(usize::MAX, |id| id.place);
        let (scheduler, shared) = (&scheduler, &scheduler.shared);
        std::thread::scope(|scope| {
            for _ in 0..ROUNDS {
                shared.sleep.ball.store(BALL_IDLE, Ordering::Release);
                let (place_sender, place_receiver) = mpsc::channel();
                let (end_sender, end_receiver) = mpsc::channel();
                let ponging = scope.spawn(move || {
                    let ponger = scheduler.attach_current_thread(
                        AttachedRole::Participant("ponger"),
                        CoreOccupancy::Sleeping,
                    );
                    let place = ponger
                        .as_ref()
                        .ok()
                        .and_then(|ponger| ponger.id())
                        .map(|id| id.place);
                    let _ = place_sender.send(place);
                    // Not attached, it does not play: the test fails, it does not hang.
                    if place.is_some() {
                        calibrate_as_ponger(shared, &|| {
                            unpark_participant(shared, pinger_place);
                        });
                        let _ = end_sender.send(());
                    }
                    drop(ponger);
                });
                let Ok(Some(ponger_place)) = place_receiver.recv_timeout(TEST_WAIT_LIMIT) else {
                    panic!("the ponger did not attach");
                };
                calibrate_as_pinger(
                    shared,
                    &|| unpark_participant(shared, ponger_place),
                    &rules(shared.rules.max_duration, NanoDuration(0)),
                );
                assert_eq!(shared.sleep.ball.load(Ordering::Acquire), BALL_DONE);
                let ended = end_receiver.recv_timeout(TEST_WAIT_LIMIT).is_ok();
                if !ended {
                    // Let it go, so that the test fails instead of hanging.
                    shared.stopping.store(true, Ordering::Release);
                    ponging.thread().unpark();
                }
                assert!(ended, "the ponger never saw the end");
                assert!(ponging.join().is_ok());
            }
        });
        drop(pinger);
        Ok(())
    }
}

#[cfg(test)]
mod rule_tests {
    use core::sync::atomic::{AtomicBool, Ordering};
    use std::sync::Arc;

    use super::{FAR_AHEAD, Sleep, StopSearch, hand_over_time, stop_searching, wake_worker};
    use crate::fixed::{PooledTask, TaskKind, TaskPayload};
    use crate::participant::until;
    use crate::participant::{AttachedRole, Family, Scheduler, SchedulerConfig, Shared, TaskError};
    use crate::queue::{Band, Shelf, TaskRef};
    use crate::threads::CoreOccupancy;
    use t3dd_base::test_support::{Lift, held_until};
    use t3dd_topology::test_support::one_level_machine;

    /// A scheduler without threads whose places are played by hand: four places of
    /// workers (0 to 3), then the attached ones; the frame family said to have workers.
    fn by_hand() -> Scheduler {
        let mut config = SchedulerConfig::default();
        config.throttle.probe = false;
        let scheduler = crate::test_support::threadless_on(
            &config,
            &one_level_machine(t3dd_topology::test_support::TEST_CORES),
        );
        scheduler.shared.tunables.wanted[Family::Frame.rank()].store(2, Ordering::Relaxed);
        scheduler
    }

    /// A deadline at `FAR_AHEAD`, whose due task does nothing.
    fn far_deadline() -> Option<(t3dd_base::Nanos, &'static TaskKind, TaskPayload)> {
        Some((
            FAR_AHEAD,
            &crate::test_support::DOES_NOTHING,
            TaskPayload::default(),
        ))
    }

    /// The scheduler of `by_hand`, with a deadline set far ahead.
    fn by_hand_with_far_deadline() -> Scheduler {
        let scheduler = by_hand();
        scheduler.shared.sleep.store_deadline(far_deadline());
        scheduler
    }

    /// Plays the end of a search by hand: `sleeper` asleep in `family`, the participant of place
    /// `me`, the last searcher, stops for `why`. Whether `sleeper` was woken: its bit taken.
    fn last_searcher_wakes(
        shared: &Shared,
        family: Family,
        sleeper: usize,
        me: usize,
        why: StopSearch,
    ) -> bool {
        let sleepers = &shared.sleep.sleepers[family.rank()];
        sleepers.insert(sleeper, Ordering::SeqCst);
        shared.sleep.begin_search(family);
        stop_searching(shared, family, me, why);
        !sleepers.remove(sleeper, Ordering::SeqCst)
    }

    /// Puts a task on `shelf`, nobody told.
    fn waiting_on(shared: &Shared, shelf: Shelf) -> Result<(), TaskError> {
        let posted = shared
            .pool
            .put(PooledTask::Fixed {
                kind: &crate::test_support::DOES_NOTHING,
                payload: TaskPayload::default(),
            })
            .map_err(|_| TaskError::PoolFull)?;
        shared
            .globals
            .push(shelf, TaskRef::pooled(posted.slot))
            .map_err(|_| TaskError::QueueFull)
    }

    /// The one that leaves, the last searcher, with `shelf` and `bands` work waiting, and a
    /// frame worker (place 1) and an attached participant (place 5) asleep: who is woken.
    fn leaving_wakes(shelf: bool, bands: bool) -> Result<(bool, bool), TaskError> {
        let scheduler = by_hand();
        let shared = &scheduler.shared;
        if shelf {
            waiting_on(shared, Shelf::DeferredForFrame)?;
        }
        if bands {
            waiting_on(shared, Shelf::Band(Band::Frame))?;
        }
        let sleepers = &shared.sleep.sleepers[Family::Frame.rank()];
        sleepers.insert(1, Ordering::SeqCst);
        sleepers.insert(5, Ordering::SeqCst);
        shared.sleep.begin_search(Family::Frame);
        stop_searching(shared, Family::Frame, 4, StopSearch::Leaving);
        let woken = |place| !sleepers.remove(place, Ordering::SeqCst);
        Ok((woken(1), woken(5)))
    }

    /// Leaving, the last searcher wakes for every kind of work left: the shelf of the frame
    /// workers to a frame worker, the bands to anyone who takes them; nothing left, nobody.
    #[test]
    fn leaving_passes_the_wake_for_the_shelf_and_for_the_bands() -> Result<(), TaskError> {
        // The shelf alone: the worker, never the attached participant.
        assert_eq!(leaving_wakes(true, false)?, (true, false));
        // The bands alone: one sleeper that takes them.
        let (worker, attached) = leaving_wakes(false, true)?;
        assert!(worker ^ attached, "one sleeper woken for the bands");
        // Both: one sleeper for the bands, which any sleeper takes; the one woken, finding
        // work as the last searcher, wakes the next, and the shelf follows the chain.
        let (worker, attached) = leaving_wakes(true, true)?;
        assert!(worker ^ attached, "one sleeper woken");
        // Nothing left: nobody.
        assert_eq!(leaving_wakes(false, false)?, (false, false));
        Ok(())
    }

    /// An attached participant going to sleep wakes a frame worker for the shelf only, and
    /// only as the last searcher; it never wakes another attached participant.
    #[test]
    fn sleeping_passes_the_wake_for_the_shelf_only() -> Result<(), TaskError> {
        let scheduler = by_hand();
        let shared = &scheduler.shared;
        waiting_on(shared, Shelf::Band(Band::Frame))?;
        // Bands only: work it takes itself; nobody woken.
        assert!(
            !last_searcher_wakes(
                shared,
                Family::Frame,
                5,
                4,
                StopSearch::Sleeping { attached: true },
            ),
            "nobody woken"
        );
        let sleepers = &shared.sleep.sleepers[Family::Frame.rank()];
        // The shelf alone (the band task taken): a frame worker, not the attached participant.
        assert!(shared.globals.pop(Shelf::Band(Band::Frame)).is_some());
        waiting_on(shared, Shelf::DeferredForFrame)?;
        sleepers.insert(2, Ordering::SeqCst);
        sleepers.insert(5, Ordering::SeqCst);
        shared.sleep.begin_search(Family::Frame);
        stop_searching(
            shared,
            Family::Frame,
            4,
            StopSearch::Sleeping { attached: true },
        );
        assert!(
            !sleepers.remove(2, Ordering::SeqCst),
            "the frame worker woken"
        );
        assert!(
            sleepers.remove(5, Ordering::SeqCst),
            "the attached participant left asleep"
        );
        Ok(())
    }

    /// `wake_worker` starts from the place given, takes only places of workers, and counts
    /// the one woken as searching; nobody asleep, it gives its count back.
    #[test]
    fn wake_worker_starts_where_told_and_wakes_workers_only() {
        let scheduler = by_hand();
        let shared = &scheduler.shared;
        let sleepers = &shared.sleep.sleepers[Family::Frame.rank()];
        for place in [0, 2, 5] {
            sleepers.insert(place, Ordering::SeqCst);
        }
        assert!(wake_worker(shared, Family::Frame, 1));
        assert!(
            !sleepers.remove(2, Ordering::SeqCst),
            "the first worker from place 1"
        );
        assert!(sleepers.remove(0, Ordering::SeqCst));
        assert_eq!(shared.sleep.searching(Family::Frame), 1);
        // Only the attached participant asleep: nobody woken, the count given back.
        assert!(!wake_worker(shared, Family::Frame, 0));
        assert!(sleepers.remove(5, Ordering::SeqCst));
        assert_eq!(shared.sleep.searching(Family::Frame), 1);
    }

    /// Without workers of service the attached participants take the shelf of steps:
    /// one that leaves, the last searcher, wakes another asleep.
    #[test]
    fn leaving_wakes_an_attached_for_the_shelf_without_service_workers() -> Result<(), TaskError> {
        let scheduler = by_hand();
        let shared = &scheduler.shared;
        shared.tunables.wanted[Family::Service.rank()].store(0, Ordering::Relaxed);
        waiting_on(shared, Shelf::DeferredForFrame)?;
        assert!(
            last_searcher_wakes(shared, Family::Service, 5, 4, StopSearch::Leaving),
            "the attached participant woken"
        );
        Ok(())
    }

    /// The frame never helping, the service serves the shelf of steps, as it always does:
    /// a worker of service that leaves, the last searcher, wakes
    /// another asleep.
    #[test]
    fn leaving_wakes_the_service_for_the_shelf_of_steps() -> Result<(), TaskError> {
        let scheduler = by_hand();
        let shared = &scheduler.shared;
        shared
            .tunables
            .frame_helps_background
            .store(false, Ordering::Relaxed);
        waiting_on(shared, Shelf::DeferredForFrame)?;
        assert!(
            last_searcher_wakes(shared, Family::Service, 1, 0, StopSearch::Leaving),
            "the worker of service woken"
        );
        Ok(())
    }

    /// The chain, played by hand: the last searcher that found work wakes a sleeper.
    #[test]
    fn found_by_the_last_searcher_wakes_a_sleeper() {
        let scheduler = by_hand();
        let shared = &scheduler.shared;
        assert!(
            last_searcher_wakes(shared, Family::Frame, 1, 0, StopSearch::Found),
            "the sleeper woken"
        );
        assert_eq!(
            shared.sleep.searching(Family::Frame),
            1,
            "counted as searching"
        );
    }

    /// The last searcher of service that leaves without work while a deadline is set wakes
    /// a worker of service asleep, to keep it.
    #[test]
    fn leaving_with_a_deadline_wakes_a_keeper() {
        let scheduler = by_hand_with_far_deadline();
        let shared = &scheduler.shared;
        assert!(
            last_searcher_wakes(shared, Family::Service, 1, 0, StopSearch::Leaving),
            "a worker of service woken"
        );
    }

    /// With a keeper of time in place, the last searcher of service that leaves without
    /// work wakes nobody: the deadline is kept already.
    #[test]
    fn leaving_with_a_keeper_in_place_wakes_nobody() {
        let scheduler = by_hand_with_far_deadline();
        let shared = &scheduler.shared;
        assert!(shared.sleep.become_keeper(2).is_some());
        assert!(
            !last_searcher_wakes(shared, Family::Service, 1, 0, StopSearch::Leaving),
            "nobody woken"
        );
    }

    /// The last worker of service, its departure on its way, takes work after it kept time: it hands
    /// the deadline over to an attached sleeper, the loop that plays the work of the service from
    /// then on. While the service has workers, that sleeper is left asleep. Fault caught: a worker
    /// alone looked for → the loop told only once that work ended.
    #[test]
    fn the_last_worker_that_takes_work_hands_the_time_to_an_attached_sleeper() {
        let scheduler = by_hand_with_far_deadline();
        let shared = &scheduler.shared;
        let sleepers = &shared.sleep.sleepers[Family::Service.rank()];
        for (workers, woken) in [(1, false), (0, true)] {
            shared.tunables.wanted[Family::Service.rank()].store(workers, Ordering::Relaxed);
            sleepers.insert(5, Ordering::SeqCst);
            hand_over_time(shared, 0, false);
            assert_eq!(
                !sleepers.remove(5, Ordering::SeqCst),
                woken,
                "with {workers} workers"
            );
        }
    }

    /// A participant that waits is woken for a deadline, as its poser wakes one sleeper of the
    /// service, and its wait ends at that moment: it leaves, and passes the deadline to the other
    /// sleeper, the loop. Fault caught: only a keeper of time passes it on → the deadline left to
    /// nobody.
    #[test]
    fn a_wait_that_ends_as_a_deadline_wakes_it_passes_the_deadline_on() -> Result<(), TaskError> {
        let mut config = SchedulerConfig::for_tests(0, 0);
        config.attached_participants_max = 2;
        // The threads of the system, so that a wait may park.
        let scheduler = Scheduler::start(
            &config,
            &one_level_machine(t3dd_topology::test_support::TEST_CORES),
        )?;
        let shared = &*scheduler.shared;
        let sleepers = &shared.sleep.sleepers[Family::Service.rank()];
        // The bit of the loop, posed by hand at the last place, which nobody takes here.
        let of_loop = shared.slots.len() - 1;
        let (begun, ends) = (
            Arc::new(AtomicBool::new(false)),
            Arc::new(AtomicBool::new(false)),
        );
        let awaited = {
            let (begun, ends) = (Arc::clone(&begun), Arc::clone(&ends));
            scheduler.spawn_boxed(
                Band::Service,
                crate::TaskTraits::default(),
                Box::new(move |_| {
                    begun.store(true, Ordering::Release);
                    held_until(&ends);
                }),
            )?
        };
        std::thread::scope(|threads| {
            let _ends = Lift::releasing(&ends);
            let plays = threads.spawn(|| {
                scheduler
                    .attach_current_thread(
                        AttachedRole::Participant("plays"),
                        CoreOccupancy::Sleeping,
                    )?
                    .pump(t3dd_base::NanoDuration(0))
            });
            assert!(until(|| begun.load(Ordering::Acquire)), "the task began");
            let waits = threads.spawn(|| {
                scheduler
                    .attach_current_thread(
                        AttachedRole::Participant("waits"),
                        CoreOccupancy::Sleeping,
                    )?
                    .wait_task(awaited)
            });
            assert!(
                until(|| !sleepers.is_empty(Ordering::SeqCst)),
                "the wait sleeps"
            );
            // What `wake_one` does for the poser of a deadline, its unpark left to the end of the
            // task: the wait finds both at once.
            shared.sleep.store_deadline(far_deadline());
            shared.sleep.begin_search(Family::Service);
            assert!(sleepers.take_one(0).is_some(), "the wait woken");
            sleepers.insert(of_loop, Ordering::SeqCst);
            ends.store(true, Ordering::Release);
            assert!(matches!(plays.join(), Ok(Ok(_))), "the task played");
            assert!(matches!(waits.join(), Ok(Ok(_))), "the wait ended");
        });
        assert!(
            !sleepers.remove(of_loop, Ordering::SeqCst),
            "the deadline left to nobody"
        );
        Ok(())
    }

    /// The keeper running what was due poses the next deadline without a wake; another poser
    /// with no keeper in place wakes a worker of service asleep.
    #[test]
    fn only_the_returning_keeper_poses_a_deadline_quietly() {
        let scheduler = by_hand();
        let shared = &scheduler.shared;
        let at = far_deadline();
        let sleepers = &shared.sleep.sleepers[Family::Service.rank()];
        sleepers.insert(1, Ordering::SeqCst);
        shared.sleep.mark_returning_keeper(Some(0));
        Sleep::set_deadline_from(shared, at, 0);
        shared.sleep.mark_returning_keeper(None);
        assert_eq!(shared.sleep.deadline(), Some(FAR_AHEAD));
        assert!(
            sleepers.remove(1, Ordering::SeqCst),
            "a worker woken by the keeper's own pose"
        );
        sleepers.insert(1, Ordering::SeqCst);
        // Another poser, or the same once its due ran: the worker asleep is woken.
        Sleep::set_deadline_from(shared, at, 0);
        assert!(
            !sleepers.remove(1, Ordering::SeqCst),
            "the worker asleep woken"
        );
    }

    /// The service helps the frame: two tasks of a frame wait (a slow helper takes one under
    /// the tail rule). A worker of service that leaves, the last searcher — the post left its
    /// wake to it — wakes another asleep.
    #[test]
    fn leaving_wakes_the_service_for_frame_work_it_helps_with() -> Result<(), TaskError> {
        let scheduler = by_hand();
        let shared = &scheduler.shared;
        shared.tunables.service_helps.store(true, Ordering::Relaxed);
        shared
            .tunables
            .tail_fast_only
            .store(true, Ordering::Relaxed);
        waiting_on(shared, Shelf::Band(Band::Frame))?;
        waiting_on(shared, Shelf::Band(Band::Frame))?;
        assert!(
            last_searcher_wakes(shared, Family::Service, 1, 0, StopSearch::Leaving),
            "the worker of service woken"
        );
        Ok(())
    }
}
