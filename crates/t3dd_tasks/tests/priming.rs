//! The priming tasks (docs/specs/P1-coeur-du-moteur/005-ordonnanceur-de-taches/005-ordonnanceur-le-monde-pendant-une-etape-une-s.md §3.11): enlisted once, played once and only
//! once on each thread that runs tasks, never between two tasks of an image; reported played
//! everywhere, failed, or withdrawn; read by `task.priming.list`, told by their topics. Every
//! test ends within a bound of time, or fails; none depends on a delay: each waits for a fact,
//! and a task that holds a worker holds it until the test lets go.

mod applied;
mod l5_common;
mod l5_events;
mod poll;
mod wait;

use core::sync::atomic::{AtomicBool, AtomicU32, AtomicU64, Ordering};
use std::sync::{Arc, Mutex};
use std::thread::ThreadId;
use t3dd_base::test_support::{Lift, TEST_INNER_WAIT_LIMIT, held_until};

use t3dd_base::sync::MutexThroughPoison;
use t3dd_base::{ErrorCode, ModuleName, NanoDuration};
use t3dd_command::test_support::{TEST_LISTENER, listen};
use t3dd_command::{Registry, TopicId};
use t3dd_tasks::{
    AttachedRole, Band, Choice, CoreOccupancy, Count, DedicatedSpec, NoThreads, Priming,
    PrimingKind, PrimingList, PrimingSpec, PrimingState, Scheduler, SchedulerConfig, StatusReport,
    TaskContext, TaskError, TaskEvents, TaskKind, TaskPayload, TaskTraits, WorkerList, codes,
};

use applied::applied;
use l5_common::bound::within;
use l5_common::{one_level, registry, start};
use l5_events::payloads;
use t3dd_collections::name_head;
use t3dd_command::test_support::result_at_once;
use t3dd_tasks::test_support::{WithoutTimekeeper, growing, test_config};
use t3dd_tasks::{TaskPrimingListCommand, TaskStatusCommand, TaskWorkerListCommand};
use t3dd_topology::CpuTopology;
use wait::until;

t3dd_base::error_code!(
    /// The fault the failing priming task of the tests gives.
    TEST_FAULT = "test.priming_fault"
);

/// [`start`] without the thread of the timekeeper, for a test that counts the plays: that thread,
/// an attached participant, plays an enlistment too, at its attach or at a wait, at an instant the
/// machine chooses, while the workers alone are awaited. Without it, the threads that play are the
/// workers and those the test attaches.
fn start_counted(config: &SchedulerConfig, topology: &CpuTopology) -> Arc<Scheduler> {
    match Scheduler::start_with(config, topology, Box::new(WithoutTimekeeper)) {
        Ok(scheduler) => Arc::new(scheduler),
        Err(error) => panic!("the scheduler starts: {error}"),
    }
}

/// The module of the enlistments of the tests.
const MODULE: ModuleName = ModuleName("test.priming");

/// Every play of the priming tasks of the tests: the thread, and the tag of the enlistment.
static PLAYS: Mutex<Vec<(ThreadId, u64)>> = Mutex::new(Vec::new());

/// A tag no other enlistment of this program has.
fn tag() -> u64 {
    static NEXT: AtomicU64 = AtomicU64::new(1);
    NEXT.fetch_add(1, Ordering::Relaxed)
}

/// The threads that played the enlistment `tag`, in the order of their plays.
fn plays(tag: u64) -> Vec<ThreadId> {
    PLAYS
        .locked()
        .iter()
        .filter(|(_, played)| *played == tag)
        .map(|(thread, _)| *thread)
        .collect()
}

/// Whether the calling thread played the enlistment `tag`.
fn played_here(tag: u64) -> bool {
    PLAYS.locked().contains(&(std::thread::current().id(), tag))
}

/// Records a play of the calling thread, by the tag of `payload`.
fn note_play(payload: TaskPayload) {
    PLAYS
        .locked()
        .push((std::thread::current().id(), payload.0[0]));
}

/// Each thread in `threads` once, and how many there are; a thread twice fails.
fn once_each(threads: &[ThreadId]) -> usize {
    for (at, thread) in threads.iter().enumerate() {
        assert!(
            !threads[at + 1..].contains(thread),
            "a thread played an enlistment twice"
        );
    }
    threads.len()
}

fn record(payload: TaskPayload) -> Result<(), ErrorCode> {
    note_play(payload);
    Ok(())
}

/// Records its play, by its tag.
static RECORD: PrimingKind = PrimingKind {
    name: "test.record",
    run: record,
};

/// The same, under another name: two enlistments told apart in `task.priming.list`.
static RECORD_OTHER: PrimingKind = PrimingKind {
    name: "test.record_other",
    run: record,
};

fn fail(payload: TaskPayload) -> Result<(), ErrorCode> {
    note_play(payload);
    Err(TEST_FAULT)
}

/// Records its play, then gives a fault.
static FAILING: PrimingKind = PrimingKind {
    name: "test.failing",
    run: fail,
};

fn panic_once_recorded(payload: TaskPayload) -> Result<(), ErrorCode> {
    note_play(payload);
    panic!("the priming task of the test panics");
}

/// Records its play, then panics.
static PANICKING: PrimingKind = PrimingKind {
    name: "test.panicking",
    run: panic_once_recorded,
};

/// The enlistment of `kind` tagged `tag`.
fn spec(kind: &'static PrimingKind, tag: u64) -> PrimingSpec {
    PrimingSpec {
        kind,
        payload: TaskPayload([tag, 0, 0, 0]),
        module: MODULE,
    }
}

/// Enlists `kind` tagged `tag`, or fails.
fn enlist(scheduler: &Scheduler, kind: &'static PrimingKind, tag: u64) -> Priming {
    scheduler
        .enlist_priming(spec(kind, tag))
        .unwrap_or_else(|error| panic!("enlisted: {error}"))
}

/// Waits until every worker of `scheduler` sleeps.
fn all_asleep(scheduler: &Scheduler) -> bool {
    until(|| {
        let status = scheduler.status();
        status.asleep.iter().sum::<u32>() == status.live_workers
    })
}

/// Waits until `priming` is played everywhere.
fn played(priming: &Priming) -> bool {
    until(|| priming.state() == PrimingState::Played)
}

/// The workers started of `scheduler`.
fn live(scheduler: &Scheduler) -> usize {
    usize::try_from(scheduler.status().live_workers).unwrap_or(usize::MAX)
}

/// Every check of a task of the tests: its tag, and whether its thread had played it.
static CHECKS: Mutex<Vec<(u64, bool)>> = Mutex::new(Vec::new());

/// The checks of the tag `tag`: how many, and how many ran on a thread that had not played.
fn checks(tag: u64) -> (usize, usize) {
    CHECKS
        .locked()
        .iter()
        .filter(|(at, _)| *at == tag)
        .fold((0, 0), |(all, unplayed), (_, played)| {
            (all + 1, unplayed + usize::from(!played))
        })
}

fn check(_ctx: &TaskContext<'_>, payload: TaskPayload) {
    let tag = payload.0[0];
    let played = played_here(tag);
    CHECKS.locked().push((tag, played));
}

/// Checks that its thread played the enlistment of its tag.
static CHECK: TaskKind = TaskKind {
    name: "test.check",
    run: check,
};

/// The tasks a burst posts in each band.
const BURST: u64 = 200;

/// The workers of frame of `scheduler`, one of service beside, grown to three: once the four
/// live, a burst of checks of a tag of its own posted in the band of a frame ran, and every
/// worker sleeps again.
fn three_frame_workers_checked(
    scheduler: &Scheduler,
    config: &mut SchedulerConfig,
    topology: &CpuTopology,
) {
    config.frame_workers = Count::Set(3);
    applied(scheduler, config, topology);
    assert!(until(|| live(scheduler) == 4));
    let checked = tag();
    for _ in 0..BURST {
        let _ = scheduler.spawn_fixed(&CHECK, TaskPayload([checked, 0, 0, 0]), Band::Frame);
    }
    assert!(until(|| checks(checked).0 == BURST as usize));
    assert!(all_asleep(scheduler));
}

#[test]
fn each_worker_plays_a_priming_once_and_only_once() {
    within(|| {
        let scheduler = start_counted(&SchedulerConfig::for_tests(2, 2), &one_level(8));
        assert!(
            all_asleep(&scheduler),
            "every worker asleep before the enlistment"
        );
        let (first, second) = (tag(), tag());
        let one = enlist(&scheduler, &RECORD, first);
        let two = enlist(&scheduler, &RECORD, second);
        assert!(played(&one) && played(&two));
        // Work and rests after: still one play by thread.
        for _ in 0..BURST {
            let _ = scheduler.spawn_fixed(&CHECK, TaskPayload([first, 0, 0, 0]), Band::Frame);
            let _ = scheduler.spawn_fixed(&CHECK, TaskPayload([first, 0, 0, 0]), Band::Service);
        }
        assert!(until(|| checks(first).0 == 2 * BURST as usize));
        assert!(all_asleep(&scheduler));
        let workers = live(&scheduler);
        assert_eq!(once_each(&plays(first)), workers, "every worker, once");
        assert_eq!(once_each(&plays(second)), workers, "every worker, once");
        // In the order of the enlistments, on every thread.
        let order = PLAYS.locked().clone();
        for thread in plays(first) {
            let at = |tag| order.iter().position(|played| *played == (thread, tag));
            assert!(at(first) < at(second), "played out of order");
        }
        assert_eq!(
            checks(first).1,
            0,
            "a task ran on a thread that had not played"
        );
    });
}

#[test]
fn a_worker_added_at_run_time_is_primed_before_its_first_task() {
    within(|| {
        let topology = one_level(8);
        let mut config = growing((1, 1), (3, 2));
        let scheduler = start_counted(&config, &topology);
        let at = tag();
        let priming = enlist(&scheduler, &RECORD, at);
        assert!(played(&priming));
        with_holds(|| {
            // The two workers there held, one after the other: the new ones take the checks. The
            // worker of service first, by a task of service only it takes — it may help the frame
            // too —, then the worker of frame.
            let other = tag();
            for (band, holding) in [(Band::Service, 1), (Band::Frame, 2)] {
                post_hold(|| {
                    scheduler.spawn_fixed(&HOLD_THEN_CHECK, TaskPayload([other, 0, 0, 0]), band)
                });
                assert!(until(|| HOLDING.load(Ordering::Acquire) == holding));
            }
            config.frame_workers = Count::Set(3);
            config.service_workers = Count::Set(2);
            applied(&scheduler, &config, &topology);
            for _ in 0..BURST {
                for band in [Band::Frame, Band::Service, Band::Deferred] {
                    let _ = scheduler.spawn_fixed(&CHECK, TaskPayload([at, 0, 0, 0]), band);
                }
            }
            assert!(until(|| checks(at).0 == 3 * BURST as usize));
        });
        assert_eq!(checks(at).1, 0, "a task ran on a worker not primed");
        assert!(until(|| live(&scheduler) == 5));
        assert!(played(&priming));
        assert_eq!(once_each(&plays(at)), 5, "every worker, the new ones too");
    });
}

#[test]
fn the_threadless_host_primes_on_the_caller() {
    within(|| {
        let scheduler =
            match Scheduler::start_with(&test_config(), &one_level(4), Box::new(NoThreads)) {
                Ok(scheduler) => scheduler,
                Err(error) => panic!("{error}"),
            };
        let mut me = scheduler
            .attach_current_thread(AttachedRole::Participant("caller"), CoreOccupancy::Sleeping)
            .unwrap_or_else(|error| panic!("{error}"));
        let at = tag();
        let priming = enlist(&scheduler, &RECORD, at);
        assert_eq!(
            priming.state(),
            PrimingState::Pending {
                played: 0,
                awaited: 1
            },
            "the caller, counted, has not played yet"
        );
        // The pump never blocks: the caller may not.
        let report = me.pump(NanoDuration(u64::MAX));
        assert!(report.is_ok_and(|report| report.idle));
        assert_eq!(priming.state(), PrimingState::Played);
        assert_eq!(plays(at), vec![std::thread::current().id()]);
        drop(me);
    });
}

/// The holds of the tests: released by the test, counted as they begin, and the holds posted and
/// not yet left (`post_hold`).
static RELEASE: AtomicBool = AtomicBool::new(false);
static HOLDING: AtomicU32 = AtomicU32::new(0);
static IN_HOLD: AtomicU32 = AtomicU32::new(0);

/// A task that posts a task of check of its tag in its own queue, then holds its worker until
/// the test lets go: the worker takes that check right after it.
fn hold_then_check(ctx: &TaskContext<'_>, payload: TaskPayload) {
    if ctx.spawn_fixed(&CHECK, payload, Band::Frame).is_err() {
        CHECKS.locked().push((payload.0[0], false));
    }
    HOLDING.fetch_add(1, Ordering::AcqRel);
    hold_until_released();
}

/// Holds the calling thread until the test lets go (`RELEASE`, set by the guard (`Lift`) of
/// `with_holds` as it falls, whatever way the test ends), counted from its post (`post_hold`)
/// until it leaves. A hold spans several waits of the test, so its bound of last resort is the
/// bound of a whole test, above each of them (`held_until`): it never lets go by itself before
/// the test saw what it must.
fn hold_until_released() {
    held_until(&RELEASE);
    IN_HOLD.fetch_sub(1, Ordering::AcqRel);
}

/// Posts a task or a thread that holds (`post`), counted in `IN_HOLD` from its post, so that
/// `HoldsLeft` waits for it even before it starts; a post refused is not counted, and fails the
/// test.
fn post_hold<T, E: core::fmt::Display>(post: impl FnOnce() -> Result<T, E>) -> T {
    IN_HOLD.fetch_add(1, Ordering::AcqRel);
    post().unwrap_or_else(|error| {
        IN_HOLD.fetch_sub(1, Ordering::AcqRel);
        panic!("{error}")
    })
}

static HOLD_THEN_CHECK: TaskKind = TaskKind {
    name: "test.hold_then_check",
    run: hold_then_check,
};

/// The holds of one test at a time: the tests that hold share `RELEASE` and `HOLDING`.
static HOLDS: Mutex<()> = Mutex::new(());

/// Runs `body` with the holds of this program to itself, released and counted from zero, and lets
/// them go as it ends; it returns once every thread held has left its hold, so that the next
/// test, which lowers `RELEASE` again, never holds a thread of this one. A body that starts its
/// own scheduler raises its own guard right after it, so that the guard falls before the
/// scheduler, whose stop waits for its workers.
fn with_holds(body: impl FnOnce()) {
    let _holds = HOLDS.locked();
    RELEASE.store(false, Ordering::Release);
    HOLDING.store(0, Ordering::Release);
    // Falls after the guard below, once `RELEASE` is raised, whatever way the test ends.
    let _left = HoldsLeft;
    let _released = Lift::releasing(&RELEASE);
    body();
}

/// Waits, as it falls, until no hold posted is still to leave (`IN_HOLD`), at most the bound of a wait
/// of the test; it fails the test past it, unless the test already fails.
struct HoldsLeft;

impl Drop for HoldsLeft {
    fn drop(&mut self) {
        let left = until(|| IN_HOLD.load(Ordering::Acquire) == 0);
        assert!(
            left || std::thread::panicking(),
            "a thread held never left its hold"
        );
    }
}

#[test]
fn a_frame_worker_never_plays_a_priming_inside_a_run() {
    within(|| {
        with_holds(|| {
            // One worker of frame alone: the run is its, and nobody else takes its work.
            let scheduler = start(&SchedulerConfig::for_tests(1, 0), &one_level(4));
            let released = Lift::releasing(&RELEASE);
            let at = tag();
            scheduler.open_frame_run();
            post_hold(|| {
                scheduler.spawn_fixed(&HOLD_THEN_CHECK, TaskPayload([at, 0, 0, 0]), Band::Frame)
            });
            assert!(until(|| HOLDING.load(Ordering::Acquire) == 1));
            let priming = enlist(&scheduler, &RECORD, at);
            drop(released);
            // The task of check, right after the hold, finds its thread not primed; then the
            // worker rests, the run still open, and plays.
            assert!(played(&priming));
            assert_eq!(checks(at), (1, 1), "played between two tasks of an image");
            scheduler.close_frame_run();
        });
    });
}

#[test]
fn a_service_worker_helping_the_frame_never_plays_between_image_tasks() {
    within(|| {
        with_holds(|| {
            // The worker of service takes the bands of a frame, even their last tasks.
            let config = SchedulerConfig {
                service_helps_frame: Choice::On,
                tail_fast_only: Choice::Off,
                ..SchedulerConfig::for_tests(1, 1)
            };
            let scheduler = start(&config, &one_level(4));
            let released = Lift::releasing(&RELEASE);
            let at = tag();
            scheduler.open_frame_run();
            for _ in 0..2 {
                post_hold(|| {
                    scheduler.spawn_fixed(&HOLD_THEN_CHECK, TaskPayload([at, 0, 0, 0]), Band::Frame)
                });
            }
            // Each worker holds one: the worker of service runs a task of an image.
            assert!(until(|| HOLDING.load(Ordering::Acquire) == 2));
            let priming = enlist(&scheduler, &RECORD, at);
            drop(released);
            assert!(played(&priming));
            assert!(until(|| checks(at).0 == 2));
            assert_eq!(checks(at).1, 2, "played between two tasks of an image");
            scheduler.close_frame_run();
        });
    });
}

#[test]
fn a_failed_priming_is_reported_and_retired() {
    within(|| {
        let topology = one_level(8);
        let mut config = growing((1, 1), (3, 1));
        let scheduler = start_counted(&config, &topology);
        let mut ends = Ends::new(&scheduler);
        let at = tag();
        let priming = enlist(&scheduler, &FAILING, at);
        assert!(until(|| matches!(
            priming.state(),
            PrimingState::Failed { .. }
        )));
        let PrimingState::Failed {
            code,
            participant,
            panicked,
        } = priming.state()
        else {
            panic!("failed");
        };
        assert_eq!((code, panicked), (TEST_FAULT, false));
        assert_eq!(ends.observe(&scheduler), 1, "told once");
        assert_eq!(ends.observe(&scheduler), 0, "told once");
        assert_eq!(
            ends.told(ends.failed),
            vec![[
                name_head(MODULE.0),
                name_head(FAILING.name),
                ends.number_of(FAILING.name),
                name_head(TEST_FAULT.as_str()),
                u64::try_from(participant.0).unwrap_or(u64::MAX),
                0
            ]]
        );
        assert!(ends.told(ends.played).is_empty(), "never played everywhere");
        // Withdrawn: no thread plays it, not even one born after; the workers go on. A play
        // begun before the fault may end after it: every worker asleep first.
        assert!(all_asleep(&scheduler));
        let before = plays(at).len();
        three_frame_workers_checked(&scheduler, &mut config, &topology);
        assert_eq!(plays(at).len(), before, "played after its fault");
        assert!(
            (1..=2).contains(&before),
            "played by the workers there only"
        );
    });
}

fn fail_late(payload: TaskPayload) -> Result<(), ErrorCode> {
    note_play(payload);
    let made = u64::try_from(plays(payload.0[0]).len()).unwrap_or(u64::MAX);
    if made > payload.0[1] {
        Err(TEST_FAULT)
    } else {
        Ok(())
    }
}

/// Records its play, then gives a fault once its tag was played more times than the second
/// word of its payload allows.
static FAILING_LATE: PrimingKind = PrimingKind {
    name: "test.failing_late",
    run: fail_late,
};

/// Enlists `FAILING_LATE` tagged `tag`, played `allowed` times before it fails.
fn enlist_failing_late(scheduler: &Scheduler, tag: u64, allowed: u64) -> Priming {
    scheduler
        .enlist_priming(PrimingSpec {
            payload: TaskPayload([tag, allowed, 0, 0]),
            ..spec(&FAILING_LATE, tag)
        })
        .unwrap_or_else(|error| panic!("enlisted: {error}"))
}

/// The ends of priming a test reads: a registry subscribed to `task.priming.played` and
/// `task.priming.failed`, and their pump.
struct Ends {
    registry: Registry,
    played: TopicId,
    failed: TopicId,
    sorter: t3dd_command::EventSorter,
    events: TaskEvents,
}

impl Ends {
    fn new(scheduler: &Arc<Scheduler>) -> Self {
        let registry = registry(Some(scheduler));
        let (told, sorter) = listen(
            &registry,
            &["task.priming.played", "task.priming.failed"],
            TEST_LISTENER,
        )
        .unwrap_or_else(|error| panic!("the topics of priming heard: {error}"));
        let events = TaskEvents::new(&registry, scheduler);
        Self {
            played: told[0],
            failed: told[1],
            sorter,
            events,
            registry,
        }
    }

    /// Pumps the topics once: the ends told.
    fn observe(&mut self, scheduler: &Scheduler) -> u32 {
        self.events.observe(&self.registry, scheduler)
    }

    /// The words of every end of `topic` told so far.
    fn told(&mut self, topic: TopicId) -> Vec<t3dd_command::EventPayload> {
        payloads(&self.registry, &mut self.sorter, topic)
    }

    /// The number `task.priming.list` gives the enlistment of the task `name`.
    fn number_of(&self, name: &str) -> u64 {
        let list: PrimingList = result_at_once(&self.registry, TaskPrimingListCommand::NAME, "{}");
        list.primings
            .iter()
            .find(|entry| entry.task == name)
            .map_or(0, |entry| entry.number)
    }

    /// `priming`, played everywhere and told so, fails after on a thread `fail` makes play it:
    /// its fault is told once, on `task.priming.failed`, with its number.
    fn fault_after_played_is_told(
        &mut self,
        scheduler: &Scheduler,
        priming: &Priming,
        fail: impl FnOnce(),
    ) {
        assert!(played(priming));
        let number = self.number_of(FAILING_LATE.name);
        assert_eq!(self.observe(scheduler), 1, "played, told");
        fail();
        assert!(until(|| matches!(
            priming.state(),
            PrimingState::Failed { .. }
        )));
        assert_eq!(self.observe(scheduler), 1, "the fault after played, told");
        assert_eq!(self.observe(scheduler), 0, "told once");
        let failed = self.told(self.failed);
        let [words] = &failed[..] else {
            panic!("one fault told: {failed:?}");
        };
        assert_eq!(
            words[..3],
            [name_head(MODULE.0), name_head(FAILING_LATE.name), number]
        );
        assert_eq!(self.told(self.played).len(), 1);
    }
}

#[test]
fn a_fault_on_the_main_thread_after_played_is_told() {
    within(|| {
        let scheduler = start_counted(&SchedulerConfig::for_tests(1, 1), &one_level(8));
        let mut ends = Ends::new(&scheduler);
        let mut main = scheduler
            .attach_current_thread(AttachedRole::Main, CoreOccupancy::Sleeping)
            .unwrap_or_else(|error| panic!("{error}"));
        // The two workers play it; the main thread, not counted while workers exist, third.
        let priming = enlist_failing_late(&scheduler, tag(), 2);
        ends.fault_after_played_is_told(&scheduler, &priming, || {
            let _ = main.pump(NanoDuration(u64::MAX));
        });
        drop(main);
    });
}

#[test]
fn a_fault_on_a_worker_added_after_played_is_told() {
    within(|| {
        let topology = one_level(8);
        let mut config = growing((1, 1), (2, 1));
        let scheduler = start_counted(&config, &topology);
        let mut ends = Ends::new(&scheduler);
        let priming = enlist_failing_late(&scheduler, tag(), 2);
        ends.fault_after_played_is_told(&scheduler, &priming, || {
            config.frame_workers = Count::Set(2);
            applied(&scheduler, &config, &topology);
        });
    });
}

#[test]
fn a_fault_on_the_first_thread_attached_to_a_threadless_host_is_told() {
    within(|| {
        let scheduler =
            match Scheduler::start_with(&test_config(), &one_level(4), Box::new(NoThreads)) {
                Ok(scheduler) => Arc::new(scheduler),
                Err(error) => panic!("{error}"),
            };
        let mut ends = Ends::new(&scheduler);
        // No thread counted: played at once, by none.
        let priming = enlist_failing_late(&scheduler, tag(), 0);
        assert_eq!(priming.state(), PrimingState::Played);
        ends.fault_after_played_is_told(&scheduler, &priming, || {
            let me = scheduler
                .attach_current_thread(AttachedRole::Participant("caller"), CoreOccupancy::Sleeping)
                .unwrap_or_else(|error| panic!("{error}"));
            drop(me);
        });
    });
}

#[test]
fn a_panicking_priming_is_caught() {
    within(|| {
        let scheduler = start(&SchedulerConfig::for_tests(2, 1), &one_level(8));
        let at = tag();
        let priming = enlist(&scheduler, &PANICKING, at);
        assert!(until(|| matches!(
            priming.state(),
            PrimingState::Failed { .. }
        )));
        let PrimingState::Failed { code, panicked, .. } = priming.state() else {
            panic!("failed");
        };
        assert_eq!((code, panicked), (codes::PRIMING_PANICKED, true));
        // The workers go on.
        let checked = tag();
        for band in [Band::Frame, Band::Service] {
            for _ in 0..BURST {
                let _ = scheduler.spawn_fixed(&CHECK, TaskPayload([checked, 0, 0, 0]), band);
            }
        }
        assert!(until(|| checks(checked).0 == 2 * BURST as usize));
        assert_eq!(live(&scheduler), 3);
    });
}

#[test]
fn a_dropped_priming_is_never_played_again() {
    within(|| {
        let topology = one_level(8);
        let mut config = growing((1, 1), (3, 1));
        let scheduler = start_counted(&config, &topology);
        let at = tag();
        let priming = enlist(&scheduler, &RECORD, at);
        assert!(played(&priming));
        drop(priming);
        // Every worker born after past its birth, the table read.
        three_frame_workers_checked(&scheduler, &mut config, &topology);
        assert_eq!(once_each(&plays(at)), 2, "played by a worker born after");
    });
}

#[test]
fn priming_table_full_is_refused() {
    within(|| {
        let topology = one_level(4);
        let two = start(
            &SchedulerConfig {
                priming_max_entries: 2,
                ..SchedulerConfig::for_tests(1, 1)
            },
            &topology,
        );
        let kept = [enlist(&two, &RECORD, tag()), enlist(&two, &RECORD, tag())];
        assert_eq!(
            two.enlist_priming(spec(&RECORD, tag())).err(),
            Some(TaskError::PrimingTableFull)
        );
        // A case withdrawn is free again.
        let [first, _second] = kept;
        drop(first);
        assert!(two.enlist_priming(spec(&RECORD, tag())).is_ok());
        let none = start(
            &SchedulerConfig {
                priming_max_entries: 0,
                ..SchedulerConfig::for_tests(1, 1)
            },
            &topology,
        );
        assert_eq!(
            none.enlist_priming(spec(&RECORD, tag())).err(),
            Some(TaskError::PrimingTableFull)
        );
        // Outside its range: refused at start, by its name.
        let past = SchedulerConfig {
            priming_max_entries: 257,
            ..SchedulerConfig::for_tests(1, 1)
        };
        assert!(matches!(
            Scheduler::start(&past, &topology),
            Err(TaskError::SettingOutOfRange {
                setting: t3dd_tasks::TaskPrimingSettings::MAX_ENTRIES_NAME,
                ..
            })
        ));
    });
}

#[test]
fn task_priming_list_reports_each_entry() {
    within(|| {
        let scheduler = start(&SchedulerConfig::for_tests(1, 1), &one_level(4));
        let mut ends = Ends::new(&scheduler);
        let registry = &ends.registry;
        let (good, bad) = (tag(), tag());
        let played_one = enlist(&scheduler, &RECORD, good);
        let failed_one = enlist(&scheduler, &FAILING, bad);
        assert!(played(&played_one));
        assert!(until(|| matches!(
            failed_one.state(),
            PrimingState::Failed { .. }
        )));
        let list: PrimingList = result_at_once(registry, TaskPrimingListCommand::NAME, "{}");
        let [first, second] = &list.primings[..] else {
            panic!("two entries: {list:?}");
        };
        assert!(first.number < second.number, "by their numbers");
        assert_eq!(
            (
                first.module.as_str(),
                first.task.as_str(),
                first.state.as_str()
            ),
            (MODULE.0, RECORD.name, "played")
        );
        assert_eq!((first.played, first.awaited), (2, 2));
        assert!(first.fault.is_empty() && first.fault_participant.is_none());
        assert!(first.longest_ns.is_some() && first.longest_participant.is_some());
        assert_eq!(
            (
                second.task.as_str(),
                second.state.as_str(),
                second.fault.as_str()
            ),
            (FAILING.name, "failed", TEST_FAULT.as_str())
        );
        assert!(second.fault_participant.is_some() && !second.panicked);
        // The workers show the last number they played — the second enlistment may ask a
        // worker again after its first play: waited for —; the status counts the live ones. The
        // place of the thread of the timekeeper, an attached participant, is listed apart.
        assert!(until(|| {
            let workers: WorkerList = result_at_once(registry, TaskWorkerListCommand::NAME, "{}");
            let mut workers = workers
                .workers
                .iter()
                .filter(|worker| worker.role != "attached");
            workers.clone().count() == 2
                && workers
                    .all(|worker| worker.last_priming >= second.number && !worker.priming_asked)
        }));
        let status: StatusReport = result_at_once(registry, TaskStatusCommand::NAME, "{}");
        assert_eq!((status.primings_live, status.primings_pending), (1, 0));
        // Each end told once: played by the two workers, failed.
        assert_eq!(ends.observe(&scheduler), 2);
        assert_eq!(ends.observe(&scheduler), 0, "told once");
        assert_eq!(
            ends.told(ends.played),
            vec![[
                name_head(MODULE.0),
                name_head(RECORD.name),
                first.number,
                2,
                0,
                0
            ]]
        );
        assert_eq!(ends.told(ends.failed).len(), 1);
    });
}

#[test]
fn a_dedicated_thread_is_not_primed() {
    within(|| {
        with_holds(|| {
            static DEDICATED: Mutex<Option<ThreadId>> = Mutex::new(None);
            let scheduler = start(&SchedulerConfig::for_tests(1, 1), &one_level(4));
            let released = Lift::releasing(&RELEASE);
            // One enlistment before the thread is made, one while it runs.
            let before = tag();
            let first = enlist(&scheduler, &RECORD, before);
            let spec = DedicatedSpec::sleeping_service("test-dedicated");
            let thread = post_hold(|| {
                scheduler.spawn_dedicated(
                    spec,
                    Box::new(|_| {
                        *DEDICATED.locked() = Some(std::thread::current().id());
                        hold_until_released();
                    }),
                )
            });
            assert!(until(|| DEDICATED.locked().is_some()));
            let at = tag();
            let priming = enlist(&scheduler, &RECORD, at);
            assert!(played(&first) && played(&priming));
            let dedicated = DEDICATED.locked().unwrap_or_else(|| panic!("its thread"));
            for tag in [before, at] {
                assert!(
                    !plays(tag).contains(&dedicated),
                    "a dedicated thread played"
                );
            }
            drop(released);
            assert!(until(|| thread.is_finished()));
        });
    });
}

#[test]
fn played_comes_when_a_pending_worker_leaves() {
    within(|| {
        with_holds(|| {
            let topology = one_level(4);
            let mut config = SchedulerConfig::for_tests(2, 0);
            let scheduler = start_counted(&config, &topology);
            let released = Lift::releasing(&RELEASE);
            let at = tag();
            for _ in 0..2 {
                post_hold(|| {
                    scheduler.spawn_fixed(&HOLD_THEN_CHECK, TaskPayload([at, 0, 0, 0]), Band::Frame)
                });
            }
            assert!(until(|| HOLDING.load(Ordering::Acquire) == 2));
            let priming = enlist(&scheduler, &RECORD, at);
            assert_eq!(
                priming.state(),
                PrimingState::Pending {
                    played: 0,
                    awaited: 2
                }
            );
            // One of the two is asked to leave while it holds: it leaves at its next look,
            // without playing; the other plays at its rest.
            config.frame_workers = Count::Set(1);
            applied(&scheduler, &config, &topology);
            drop(released);
            assert!(played(&priming));
            assert!(until(|| live(&scheduler) == 1));
            assert_eq!(once_each(&plays(at)), 1, "the worker gone never played");
        });
    });
}

#[test]
fn two_enlistments_at_once_are_both_played_in_order() {
    within(|| {
        let scheduler = start_counted(&SchedulerConfig::for_tests(2, 2), &one_level(8));
        let registry = registry(Some(&scheduler));
        let (one, other) = (tag(), tag());
        let (first, second) = std::thread::scope(|scope| {
            let one = scope.spawn(|| enlist(&scheduler, &RECORD, one));
            let other = scope.spawn(|| enlist(&scheduler, &RECORD_OTHER, other));
            (
                one.join().unwrap_or_else(|_| panic!("enlisted")),
                other.join().unwrap_or_else(|_| panic!("enlisted")),
            )
        });
        assert!(played(&first) && played(&second));
        let list: PrimingList = result_at_once(&registry, TaskPrimingListCommand::NAME, "{}");
        let number = |name: &str| {
            list.primings
                .iter()
                .find(|entry| entry.task == name)
                .map_or(0, |entry| entry.number)
        };
        let (early, late) = if number(RECORD.name) < number(RECORD_OTHER.name) {
            (one, other)
        } else {
            (other, one)
        };
        let order = PLAYS.locked().clone();
        assert_eq!(once_each(&plays(early)), 4);
        assert_eq!(once_each(&plays(late)), 4);
        for thread in plays(early) {
            let at = |tag| order.iter().position(|played| *played == (thread, tag));
            assert!(
                at(early) < at(late),
                "played out of the order of the numbers"
            );
        }
    });
}

#[test]
fn an_enlistment_from_a_service_task_is_played() {
    within(|| {
        static ENLISTED: Mutex<Option<Priming>> = Mutex::new(None);
        let scheduler = start_counted(&SchedulerConfig::for_tests(1, 2), &one_level(8));
        let at = tag();
        let from = Arc::clone(&scheduler);
        let blocking = TaskTraits {
            blocking: true,
            family: None,
            ..TaskTraits::default()
        };
        let handle = scheduler
            .spawn_boxed(
                Band::Service,
                blocking,
                Box::new(move |_| {
                    *ENLISTED.locked() = Some(enlist(&from, &RECORD, at));
                }),
            )
            .unwrap_or_else(|error| panic!("{error}"));
        assert!(until(|| scheduler.is_finished(handle)));
        let priming = ENLISTED
            .locked()
            .take()
            .unwrap_or_else(|| panic!("enlisted"));
        assert!(played(&priming));
        assert_eq!(once_each(&plays(at)), 3);
    });
}

/// The play that holds its thread, and whether it ended.
static PLAY_HOLDS: AtomicBool = AtomicBool::new(false);
static PLAY_GO: AtomicBool = AtomicBool::new(false);
static PLAY_ENDED: AtomicBool = AtomicBool::new(false);

fn held_play(payload: TaskPayload) -> Result<(), ErrorCode> {
    note_play(payload);
    PLAY_HOLDS.store(true, Ordering::Release);
    // Let go by the guard of the test (`Lift`), whatever way it ends.
    held_until(&PLAY_GO);
    PLAY_ENDED.store(true, Ordering::Release);
    Ok(())
}

static HELD_PLAY: PrimingKind = PrimingKind {
    name: "test.held_play",
    run: held_play,
};

#[test]
fn a_withdrawal_during_a_play_lets_it_end_and_plays_it_no_more() {
    within(|| {
        let topology = one_level(4);
        let mut config = growing((1, 0), (3, 0));
        let scheduler = start_counted(&config, &topology);
        let registry = registry(Some(&scheduler));
        let at = tag();
        let go = Lift::releasing(&PLAY_GO);
        let priming = enlist(&scheduler, &HELD_PLAY, at);
        assert!(until(|| PLAY_HOLDS.load(Ordering::Acquire)));
        priming.withdraw();
        drop(go);
        assert!(until(|| PLAY_ENDED.load(Ordering::Acquire)));
        config.frame_workers = Count::Set(3);
        applied(&scheduler, &config, &topology);
        assert!(until(|| live(&scheduler) == 3));
        assert!(all_asleep(&scheduler));
        assert_eq!(plays(at).len(), 1, "played again after its withdrawal");
        let list: PrimingList = result_at_once(&registry, TaskPrimingListCommand::NAME, "{}");
        assert!(list.primings.is_empty(), "its case is free");
    });
}

#[test]
fn attached_threads_play_at_attach_and_at_wait_and_pump() {
    within(|| {
        let scheduler = start(&SchedulerConfig::for_tests(1, 1), &one_level(8));
        let (at_attach, at_pump, at_wait, at_main) = (tag(), tag(), tag(), tag());
        let first = enlist(&scheduler, &RECORD, at_attach);
        assert!(played(&first));
        let scheduler: &Scheduler = &scheduler;
        let mut kept = Vec::new();
        std::thread::scope(|scope| {
            let (ask, asked) = std::sync::mpsc::channel::<()>();
            let (answer, answered) = std::sync::mpsc::channel::<()>();
            let participant = scope.spawn(move || {
                let mut me = scheduler
                    .attach_current_thread(
                        AttachedRole::Participant("test"),
                        CoreOccupancy::Sleeping,
                    )
                    .unwrap_or_else(|error| panic!("{error}"));
                assert!(played_here(at_attach), "played at its attach");
                let _ = answer.send(());
                let _ = asked.recv();
                assert!(!played_here(at_pump), "played before its next entry");
                let _ = me.pump(NanoDuration(u64::MAX));
                assert!(played_here(at_pump), "played at the entry of its pump");
                let _ = answer.send(());
                let _ = asked.recv();
                let handle = scheduler
                    .spawn_boxed(Band::Service, TaskTraits::default(), Box::new(|_| {}))
                    .unwrap_or_else(|error| panic!("{error}"));
                let _ = me.wait_task(handle);
                assert!(played_here(at_wait), "played at the entry of its wait");
            });
            let _ = answered.recv();
            kept.push(enlist(scheduler, &RECORD, at_pump));
            let _ = ask.send(());
            let _ = answered.recv();
            kept.push(enlist(scheduler, &RECORD, at_wait));
            let _ = ask.send(());
            assert!(participant.join().is_ok());
            let main = scope.spawn(|| {
                let mut me = scheduler
                    .attach_current_thread(AttachedRole::Main, CoreOccupancy::Sleeping)
                    .unwrap_or_else(|error| panic!("{error}"));
                let priming = enlist(scheduler, &RECORD, at_main);
                let _ = me.pump(NanoDuration(u64::MAX));
                assert!(played_here(at_main), "the main thread played at its pump");
                priming
            });
            kept.push(main.join().unwrap_or_else(|_| panic!("the main thread")));
        });
        // The attached threads are not counted while workers exist.
        for priming in &kept {
            assert!(played(priming));
        }
    });
}

#[test]
fn a_reused_case_is_never_played_nor_failed_for_the_old_enlistment() {
    within(|| {
        let scheduler = start_counted(
            &SchedulerConfig {
                priming_max_entries: 1,
                ..SchedulerConfig::for_tests(2, 1)
            },
            &one_level(8),
        );
        let (old, new) = (tag(), tag());
        let failed = enlist(&scheduler, &FAILING, old);
        assert!(until(|| matches!(
            failed.state(),
            PrimingState::Failed { .. }
        )));
        // A play begun before the fault may end after it: every worker asleep first.
        assert!(all_asleep(&scheduler));
        let old_plays = plays(old).len();
        drop(failed);
        // The one case, taken again.
        let priming = enlist(&scheduler, &RECORD, new);
        assert!(played(&priming));
        assert!(all_asleep(&scheduler));
        assert_eq!(priming.state(), PrimingState::Played, "never failed");
        assert_eq!(once_each(&plays(new)), 3);
        assert_eq!(
            plays(old).len(),
            old_plays,
            "the old enlistment played again"
        );
    });
}

#[test]
fn an_idle_machine_reaches_played() {
    within(|| {
        let scheduler = start_counted(&SchedulerConfig::for_tests(3, 2), &one_level(8));
        assert!(all_asleep(&scheduler));
        let at = tag();
        let priming = enlist(&scheduler, &RECORD, at);
        assert!(played(&priming), "every worker woken played at its rest");
        assert_eq!(once_each(&plays(at)), 5);
        assert!(all_asleep(&scheduler), "and slept again");
    });
}

/// The plays inside the lasting task of priming now, and how many it waits for.
static INSIDE: AtomicU32 = AtomicU32::new(0);
static AWAITED_INSIDE: AtomicU32 = AtomicU32::new(u32::MAX);

fn lasting(payload: TaskPayload) -> Result<(), ErrorCode> {
    INSIDE.fetch_add(1, Ordering::AcqRel);
    // Every worker inside at once, as far as the machine gives them cores: the plays meet, at
    // most the bound of a wait inside the one of the test (`played`).
    let _ = poll::until_within(TEST_INNER_WAIT_LIMIT, || {
        INSIDE.load(Ordering::Acquire) >= AWAITED_INSIDE.load(Ordering::Acquire)
    });
    note_play(payload);
    Ok(())
}

static LASTING: PrimingKind = PrimingKind {
    name: "test.lasting",
    run: lasting,
};

#[test]
fn simultaneous_plays_of_one_case_count_once_each_and_reach_played() {
    within(|| {
        let scheduler = start_counted(&SchedulerConfig::for_tests(4, 2), &one_level(8));
        assert!(all_asleep(&scheduler));
        AWAITED_INSIDE.store(6, Ordering::Release);
        let (lasts, fails) = (tag(), tag());
        // Woken together, the workers play the same case at once; the next case fails on the
        // first of them that plays it.
        let lasting = enlist(&scheduler, &LASTING, lasts);
        let failing = enlist(&scheduler, &FAILING, fails);
        assert!(played(&lasting));
        assert!(until(|| matches!(
            failing.state(),
            PrimingState::Failed { .. }
        )));
        assert!(all_asleep(&scheduler));
        assert_eq!(once_each(&plays(lasts)), 6, "each thread one play");
        assert!(once_each(&plays(fails)) >= 1);
        assert_eq!(lasting.state(), PrimingState::Played);
    });
}

#[test]
fn after_the_stop_an_enlistment_is_awaited_nowhere() {
    within(|| {
        let scheduler = Scheduler::start(&SchedulerConfig::for_tests(1, 1), &one_level(4))
            .unwrap_or_else(|error| panic!("{error}"));
        let priming = enlist(&scheduler, &RECORD, tag());
        assert!(played(&priming));
        let _report = scheduler.stop();
        assert_eq!(
            priming.state(),
            PrimingState::Pending {
                played: 0,
                awaited: 0
            },
            "no thread plays it any more"
        );
    });
}
