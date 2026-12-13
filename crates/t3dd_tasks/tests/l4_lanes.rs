//! The lanes (docs/design/ordonnanceur.md §3.14; amendment 21 points 10 and 11; lot L4): a
//! sequencer never runs two elements at once and keeps the order of deposit; a limiter runs
//! at most its places; a head whose prerequisite has not ended stops the lane, which no
//! element overtakes, and the close of that run starts it again without a wake meanwhile; a
//! full lane refuses; a closed lane drops what waits; an element that panics is counted lost,
//! and the lane gives back its place, its flag and its case (amendment 48).

mod bound;
mod image_period;
mod l4_common;
mod l4_runs;
mod poll;

use core::num::NonZeroU32;
use core::sync::atomic::{AtomicBool, AtomicU32, AtomicU64, Ordering};
use core::time::Duration;
use std::sync::{Arc, Mutex, PoisonError};

use l4_common::{one_level, until, within};
use l4_runs::{held_run, held_run_config};
use t3dd_base::NanoDuration;
use t3dd_base::test_support::{Lift, TEST_INNER_WAIT_LIMIT, held_until};
use t3dd_tasks::{
    AttachedRole, Band, CoreOccupancy, Counter, LaneReading, LaneSpec, NoThreads, Scheduler,
    SchedulerConfig, TaskContext, TaskError, TaskKind, TaskPayload, TaskTraits,
};

/// A lane `name` of `max` places at once and `capacity` waiting, on `band`; a count of zero
/// is one.
fn spec(name: &'static str, max: u32, capacity: u32, band: Band) -> LaneSpec {
    let places = |count| NonZeroU32::new(count).unwrap_or(NonZeroU32::MIN);
    LaneSpec {
        name,
        max_concurrent: places(max),
        capacity: places(capacity),
        band,
    }
}

/// The elements of the sequencer: the next expected, the ones running, the faults seen.
static SEQ_NEXT: AtomicU64 = AtomicU64::new(0);
static SEQ_RUNNING: AtomicU32 = AtomicU32::new(0);
static SEQ_FAULTS: AtomicU64 = AtomicU64::new(0);

fn in_sequence(_ctx: &TaskContext<'_>, payload: TaskPayload) {
    if SEQ_RUNNING.fetch_add(1, Ordering::AcqRel) != 0 {
        SEQ_FAULTS.fetch_add(1, Ordering::AcqRel);
    }
    if SEQ_NEXT.load(Ordering::Acquire) != payload.0[0] {
        SEQ_FAULTS.fetch_add(1, Ordering::AcqRel);
    }
    std::thread::yield_now();
    SEQ_NEXT.fetch_add(1, Ordering::AcqRel);
    SEQ_RUNNING.fetch_sub(1, Ordering::AcqRel);
}

static IN_SEQUENCE: TaskKind = TaskKind {
    name: "test.in_sequence",
    run: in_sequence,
};

/// Elements deposited in the sequencer.
const SEQUENCE: u64 = 500;

#[test]
fn a_sequencer_never_runs_two_at_once_and_keeps_the_order() {
    within(|| {
        let scheduler = Scheduler::start(&SchedulerConfig::for_tests(3, 3), &one_level(8))?;
        let lane = scheduler.open_lane(spec("test.sequencer", 1, 1_024, Band::Deferred))?;
        for at in 0..SEQUENCE {
            lane.push(&IN_SEQUENCE, TaskPayload([at, 0, 0, 0]), None)?;
        }
        assert!(until(|| SEQ_NEXT.load(Ordering::Acquire) == SEQUENCE));
        assert_eq!(
            SEQ_FAULTS.load(Ordering::Acquire),
            0,
            "two at once, or out of order"
        );
        let listed = scheduler.lane_list();
        assert_eq!(listed.len(), 1);
        assert_eq!(listed[0].name, "test.sequencer");
        assert_eq!(listed[0].activity.waiting, 0);
        assert_eq!(lane.close().dropped, 0);
        assert!(until(|| scheduler.lane_list().is_empty()));
        Ok::<(), TaskError>(())
    })
    .unwrap_or_else(|error| panic!("{error}"));
}

/// The elements of the limiter running now, and the most seen at once.
static LIMIT_RUNNING: AtomicU32 = AtomicU32::new(0);
static LIMIT_MOST: AtomicU32 = AtomicU32::new(0);
static LIMIT_DONE: AtomicU64 = AtomicU64::new(0);

fn limited(_ctx: &TaskContext<'_>, _payload: TaskPayload) {
    let now = LIMIT_RUNNING.fetch_add(1, Ordering::AcqRel) + 1;
    LIMIT_MOST.fetch_max(now, Ordering::AcqRel);
    // Long enough for two to meet on a loaded machine.
    std::thread::sleep(Duration::from_millis(5));
    LIMIT_RUNNING.fetch_sub(1, Ordering::AcqRel);
    LIMIT_DONE.fetch_add(1, Ordering::AcqRel);
}

static LIMITED: TaskKind = TaskKind {
    name: "test.limited",
    run: limited,
};

#[test]
fn a_limiter_runs_at_most_its_places() {
    within(|| {
        let scheduler = Scheduler::start(&SchedulerConfig::for_tests(4, 4), &one_level(8))?;
        let lane = scheduler.open_lane(spec("test.limiter", 2, 256, Band::Service))?;
        for _ in 0..100 {
            lane.push(&LIMITED, TaskPayload::default(), None)?;
        }
        assert!(until(|| LIMIT_DONE.load(Ordering::Acquire) == 100));
        assert!(
            LIMIT_MOST.load(Ordering::Acquire) == 2,
            "not its two places at once"
        );
        drop(lane);
        Ok::<(), TaskError>(())
    })
    .unwrap_or_else(|error| panic!("{error}"));
}

/// The order in which the elements of the stopped lanes began, by their first word, per test.
static STARTS: [AtomicU64; 2] = [const { AtomicU64::new(0) }; 2];
/// The rank at which element 0 began, per test.
static HEAD_RANK: [AtomicU64; 2] = [const { AtomicU64::new(u64::MAX) }; 2];
static STOPPED_DONE: [AtomicU64; 2] = [const { AtomicU64::new(0) }; 2];

fn record_start(_ctx: &TaskContext<'_>, payload: TaskPayload) {
    let test = usize::try_from(payload.0[1]).unwrap_or(0);
    let rank = STARTS[test].fetch_add(1, Ordering::AcqRel);
    if payload.0[0] == 0 {
        HEAD_RANK[test].store(rank, Ordering::Release);
    }
    std::thread::yield_now();
    STOPPED_DONE[test].fetch_add(1, Ordering::AcqRel);
}

static RECORD_START: TaskKind = TaskKind {
    name: "test.record_start",
    run: record_start,
};

/// Elements behind the head stopped.
const BEHIND: u64 = 20;

/// A lane of `max` places whose head waits for a run held open: nothing runs, the head first
/// once the run closes, then every element.
fn stopped_head(max: u32, test: usize) -> Result<(), TaskError> {
    let scheduler = Scheduler::start(&held_run_config(2, 2), &one_level(6))?;
    let mut me = scheduler
        .attach_current_thread(AttachedRole::Participant("test"), CoreOccupancy::Sleeping)?;
    let release = Arc::new(AtomicBool::new(false));
    let released = Lift::releasing(&release);
    let ticket = held_run(&scheduler, &mut me, &release);
    let lane = scheduler.open_lane(spec("test.stopped", max, 64, Band::Deferred))?;
    let test_word = u64::try_from(test).unwrap_or(0);
    lane.push(
        &RECORD_START,
        TaskPayload([0, test_word, 0, 0]),
        Some(ticket),
    )?;
    for at in 1..=BEHIND {
        lane.push(&RECORD_START, TaskPayload([at, test_word, 0, 0]), None)?;
    }
    assert!(until(|| scheduler
        .lane_list()
        .iter()
        .any(|lane| lane.activity.stopped)));
    // Nothing started, the head included: an element that overtook it and still runs counts.
    assert_eq!(
        STARTS[test].load(Ordering::Acquire),
        0,
        "an element overtook a head stopped"
    );
    drop(released);
    assert!(until(|| me.is_done(ticket).is_some()));
    assert!(until(
        || STOPPED_DONE[test].load(Ordering::Acquire) == BEHIND + 1
    ));
    // A sequencer starts its elements in their order; with more places, the lane keeps the
    // order in which they are taken, not the one in which they start.
    if max == 1 {
        assert_eq!(
            HEAD_RANK[test].load(Ordering::Acquire),
            0,
            "the head did not run first"
        );
    }
    drop(lane);
    Ok(())
}

#[test]
fn lane_never_overtakes_a_stopped_head() {
    within(|| {
        stopped_head(1, 0)?;
        stopped_head(4, 1)
    })
    .unwrap_or_else(|error| panic!("{error}"));
}

static RESUMED: AtomicU64 = AtomicU64::new(0);

fn resumed(_ctx: &TaskContext<'_>, _payload: TaskPayload) {
    RESUMED.fetch_add(1, Ordering::AcqRel);
}

static RESUMED_KIND: TaskKind = TaskKind {
    name: "test.resumed",
    run: resumed,
};

#[test]
fn lane_resumes_when_its_run_closes() {
    within(|| {
        let scheduler = Scheduler::start(&held_run_config(2, 2), &one_level(6))?;
        let mut me = scheduler
            .attach_current_thread(AttachedRole::Participant("test"), CoreOccupancy::Sleeping)?;
        let release = Arc::new(AtomicBool::new(false));
        let released = Lift::releasing(&release);
        let ticket = held_run(&scheduler, &mut me, &release);
        let lane = scheduler.open_lane(spec("test.resumes", 1, 8, Band::Service))?;
        lane.push(&RESUMED_KIND, TaskPayload::default(), Some(ticket))?;
        // Every worker but the one that holds the run goes back to sleep: then nothing wakes
        // while the lane waits — no polling, no timer.
        assert!(until(|| scheduler
            .lane_list()
            .iter()
            .any(|lane| lane.activity.stopped)));
        let read = || {
            let status = scheduler.status();
            (
                status.counter(Counter::WakesReceived),
                status.counter(Counter::Sleeps),
                status.timers.rounds,
            )
        };
        let mut seen = read();
        assert!(until(|| {
            std::thread::sleep(Duration::from_millis(50));
            let now = read();
            core::mem::replace(&mut seen, now) == now
        }));
        let before = read();
        std::thread::sleep(Duration::from_millis(200));
        assert_eq!(RESUMED.load(Ordering::Acquire), 0);
        assert_eq!(
            read(),
            before,
            "a wake, a sleep or a timer while the lane waited"
        );
        drop(released);
        assert!(
            until(|| RESUMED.load(Ordering::Acquire) == 1),
            "the lane never resumed"
        );
        assert!(
            scheduler
                .lane_list()
                .iter()
                .all(|lane| !lane.activity.stopped)
        );
        drop(lane);
        Ok::<(), TaskError>(())
    })
    .unwrap_or_else(|error| panic!("{error}"));
}

static NEVER: AtomicU64 = AtomicU64::new(0);

fn never(_ctx: &TaskContext<'_>, _payload: TaskPayload) {
    NEVER.fetch_add(1, Ordering::AcqRel);
}

static NEVER_KIND: TaskKind = TaskKind {
    name: "test.never",
    run: never,
};

#[test]
fn a_full_lane_refuses_and_a_closed_one_drops_what_waits() {
    within(|| {
        // One case of lanes: opening again proves the case came back.
        let mut config = held_run_config(1, 1);
        config.lanes.max_lanes = 1;
        let scheduler = Scheduler::start(&config, &one_level(4))?;
        let mut me = scheduler
            .attach_current_thread(AttachedRole::Participant("test"), CoreOccupancy::Sleeping)?;
        let release = Arc::new(AtomicBool::new(false));
        let released = Lift::releasing(&release);
        let ticket = held_run(&scheduler, &mut me, &release);
        let lane = scheduler.open_lane(spec("test.full", 1, 4, Band::Deferred))?;
        lane.push(&NEVER_KIND, TaskPayload::default(), Some(ticket))?;
        assert!(until(|| scheduler
            .lane_list()
            .iter()
            .any(|lane| lane.activity.stopped)));
        for _ in 0..4 {
            lane.push(&NEVER_KIND, TaskPayload::default(), None)?;
        }
        assert_eq!(
            lane.push(&NEVER_KIND, TaskPayload::default(), None),
            Err(TaskError::LaneFull)
        );
        let closed = lane.close();
        assert_eq!(closed.dropped, 5);
        drop(released);
        assert!(until(|| me.is_done(ticket).is_some()));
        assert_eq!(NEVER.load(Ordering::Acquire), 0, "a dropped element ran");
        // The only case is free again: a lane opens in it, and reads what was dropped.
        let mut again = None;
        assert!(until(|| {
            again = scheduler
                .open_lane(spec("test.again", 1, 4, Band::Deferred))
                .ok();
            again.is_some()
        }));
        assert_eq!(
            scheduler
                .lane_list()
                .first()
                .map(|lane| lane.activity.dropped),
            Some(5)
        );
        drop(again);
        Ok::<(), TaskError>(())
    })
    .unwrap_or_else(|error| panic!("{error}"));
}

#[test]
fn the_table_of_the_lanes_refuses_when_full() {
    within(|| {
        let mut config = SchedulerConfig::for_tests(1, 1);
        config.lanes.max_lanes = 2;
        let scheduler = Scheduler::start(&config, &one_level(4))?;
        let table = spec("test.table", 1, 4, Band::Deferred);
        let first = scheduler.open_lane(table)?;
        let second = scheduler.open_lane(table)?;
        assert_eq!(
            scheduler.open_lane(table).map(drop),
            Err(TaskError::LaneTableFull)
        );
        drop(first);
        let third = scheduler.open_lane(table)?;
        drop((second, third));
        Ok::<(), TaskError>(())
    })
    .unwrap_or_else(|error| panic!("{error}"));
}

/// A lane past its most capacity is refused before it takes a case: the only case of the
/// table opens next for a lane within the bound; a bound raised while the scheduler runs
/// takes effect for the lanes opened after.
#[test]
fn a_lane_past_its_most_capacity_is_refused_and_keeps_its_case() {
    within(|| {
        let mut config = SchedulerConfig::for_tests(1, 1);
        config.lanes.max_lanes = 1;
        config.lanes.max_lane_capacity = 8;
        let topology = one_level(4);
        let scheduler = Scheduler::start(&config, &topology)?;
        assert_eq!(
            scheduler
                .open_lane(spec("test.too_large", 1, 9, Band::Deferred))
                .map(drop),
            Err(TaskError::LaneTooLarge {
                capacity: 9,
                most: 8
            })
        );
        // A lane closed with nothing waiting nor running frees its case at once.
        assert_eq!(
            scheduler
                .open_lane(spec("test.within", 1, 8, Band::Deferred))
                .map(drop),
            Ok(())
        );
        config.lanes.max_lane_capacity = 9;
        scheduler.apply(&config, &topology)?;
        assert_eq!(
            scheduler
                .open_lane(spec("test.raised", 1, 9, Band::Deferred))
                .map(drop),
            Ok(())
        );
        Ok::<(), TaskError>(())
    })
    .unwrap_or_else(|error| panic!("{error}"));
}

/// The elements run by the drain that gives the hand back, in their order, and what the
/// element of the other task saw.
static YIELDED: Mutex<Vec<u64>> = Mutex::new(Vec::new());
static OTHER_SAW: AtomicU64 = AtomicU64::new(u64::MAX);
/// The first element runs, and may go on.
static FIRST_IN: AtomicBool = AtomicBool::new(false);
static FIRST_GO: AtomicBool = AtomicBool::new(false);

/// An element of the band `Service` longer than the budget of a step.
fn long_element(_ctx: &TaskContext<'_>, payload: TaskPayload) {
    // The first holds until the other task is posted: the test never races the lane.
    if payload.0[0] == 0 {
        FIRST_IN.store(true, Ordering::Release);
        // Let go by the guard of the test (`Lift`), whatever way it ends; at most the bound
        // of a whole test, as a last resort: never by itself before the test saw what it must.
        held_until(&FIRST_GO);
    }
    std::thread::sleep(Duration::from_millis(4));
    YIELDED
        .lock()
        .unwrap_or_else(PoisonError::into_inner)
        .push(payload.0[0]);
}

static LONG_ELEMENT: TaskKind = TaskKind {
    name: "test.long_element",
    run: long_element,
};

/// Elements longer than the budget of a step: the drain gives the hand back between two of
/// them and posts itself again at the end of its shelf (amendment 21 point 10), so that a task
/// of the same band posted meanwhile runs before the lane ends; the elements keep their order.
#[test]
fn a_drain_gives_the_hand_back_and_keeps_its_place() {
    within(|| {
        // The budget of a step is a fraction of the period of the image: without one, a drain
        // never gives the hand back (amendment 26 point 9). The period the conductor gives at
        // 120 Hz.
        let mut config = SchedulerConfig::for_tests(1, 1);
        config.initial_frame_period = Some(image_period::IMAGE_PERIOD);
        let scheduler = Scheduler::start(&config, &one_level(4))?;
        const LONG: u64 = 20;
        let lane = scheduler.open_lane(spec("test.yields", 1, 64, Band::Service))?;
        let first_goes = Lift::releasing(&FIRST_GO);
        for at in 0..LONG {
            lane.push(&LONG_ELEMENT, TaskPayload([at, 0, 0, 0]), None)?;
        }
        assert!(until(|| FIRST_IN.load(Ordering::Acquire)));
        let other = scheduler.spawn_boxed(
            Band::Service,
            TaskTraits::default(),
            Box::new(|_| {
                let seen = YIELDED.lock().unwrap_or_else(PoisonError::into_inner).len();
                OTHER_SAW.store(u64::try_from(seen).unwrap_or(0), Ordering::Release);
            }),
        )?;
        drop(first_goes);
        assert!(until(|| scheduler.is_finished(other)));
        let order = || {
            YIELDED
                .lock()
                .unwrap_or_else(PoisonError::into_inner)
                .clone()
        };
        assert!(until(|| order().len() == LONG as usize));
        assert!(
            OTHER_SAW.load(Ordering::Acquire) < LONG,
            "the drain never gave the hand back"
        );
        assert_eq!(
            order(),
            (0..LONG).collect::<Vec<_>>(),
            "an element left its order"
        );
        drop(lane);
        Ok::<(), TaskError>(())
    })
    .unwrap_or_else(|error| panic!("{error}"));
}

/// The tests of the elements that panic (amendment 48 point 11), by their place in the arrays
/// below.
const V1: usize = 0;
const V2: usize = 1;
const V3: usize = 2;
const V4: usize = 3;
const V5: usize = 4;
/// The tests of the elements that panic.
const PANIC_TESTS: usize = 5;

/// Per test: an element panicked; the elements run after it, in the order they ran.
static PANICKED: [AtomicBool; PANIC_TESTS] = [const { AtomicBool::new(false) }; PANIC_TESTS];
static AFTER_PANIC: [Mutex<Vec<u64>>; PANIC_TESTS] =
    [const { Mutex::new(Vec::new()) }; PANIC_TESTS];

/// The element `at` of the test `test`.
fn element(test: usize, at: u64) -> TaskPayload {
    TaskPayload([at, u64::try_from(test).unwrap_or(0), 0, 0])
}

/// The test of an element.
fn test_of(payload: TaskPayload) -> usize {
    usize::try_from(payload.0[1]).unwrap_or(0) % PANIC_TESTS
}

fn panics(_ctx: &TaskContext<'_>, payload: TaskPayload) {
    PANICKED[test_of(payload)].store(true, Ordering::Release);
    panic!("an element of a lane of the test panics");
}

static PANICS: TaskKind = TaskKind {
    name: "test.panics",
    run: panics,
};

fn noted(_ctx: &TaskContext<'_>, payload: TaskPayload) {
    AFTER_PANIC[test_of(payload)]
        .lock()
        .unwrap_or_else(PoisonError::into_inner)
        .push(payload.0[0]);
}

static NOTED: TaskKind = TaskKind {
    name: "test.noted",
    run: noted,
};

/// The elements run after the one that panicked in `test`.
fn run_after_panic(test: usize) -> Vec<u64> {
    AFTER_PANIC[test]
        .lock()
        .unwrap_or_else(PoisonError::into_inner)
        .clone()
}

/// The one lane open on `scheduler`, as `task.lane.list` reads it.
fn the_lane(scheduler: &Scheduler) -> Option<LaneReading> {
    scheduler.lane_list().first().copied()
}

/// A sequencer of the band `Service` with one worker of service: its first element panics —
/// `once_caught` looks at the scheduler once the frontier of the worker caught the panic — and
/// two elements deposited after run, in their order; the lane holds no place, nothing waits,
/// one element is lost.
fn sequencer_past_a_panic(
    test: usize,
    once_caught: impl FnOnce(&Scheduler),
) -> Result<(), TaskError> {
    let scheduler = Scheduler::start(&SchedulerConfig::for_tests(0, 1), &one_level(4))?;
    let lane = scheduler.open_lane(spec("test.panics", 1, 8, Band::Service))?;
    lane.push(&PANICS, element(test, 0), None)?;
    assert!(until(|| PANICKED[test].load(Ordering::Acquire)));
    assert!(until(|| {
        let status = scheduler.status();
        status.worker_panics_application + status.worker_panics_engine == 1
    }));
    once_caught(&scheduler);
    lane.push(&NOTED, element(test, 1), None)?;
    lane.push(&NOTED, element(test, 2), None)?;
    assert!(
        until(|| run_after_panic(test).len() == 2),
        "the elements after the one that panicked never ran"
    );
    assert_eq!(run_after_panic(test), [1, 2], "an element left its order");
    assert!(until(|| the_lane(&scheduler).is_some_and(|lane| lane
        .activity
        .active
        == 0
        && lane.activity.waiting == 0)));
    assert_eq!(the_lane(&scheduler).map(|lane| lane.activity.lost), Some(1));
    drop(lane);
    Ok(())
}

/// V1: an element of a sequencer that panics gives the place of the drain back, and the lane
/// goes on at the next drain.
#[test]
fn a_lane_element_that_panics_lets_the_next_ones_run() {
    within(|| sequencer_past_a_panic(V1, |_| {})).unwrap_or_else(|error| panic!("{error}"));
}

/// V2: the panic of an element is one of the application: the worker is taken up.
#[test]
fn a_lane_element_that_panics_is_taken_up_as_the_application() {
    within(|| {
        sequencer_past_a_panic(V2, |scheduler| {
            let status = scheduler.status();
            assert_eq!(
                (
                    status.worker_panics_application,
                    status.worker_panics_engine
                ),
                (1, 0),
                "the panic of the element was not taken as one of the application"
            );
            assert_eq!(status.live_workers, 1, "the worker left");
        })
    })
    .unwrap_or_else(|error| panic!("{error}"));
}

/// The bound of the wait of an element of the limiter for the other: half the wait of the test
/// (`TEST_WAIT_LIMIT`), so that two that never meet fail with its message.
const MEETING: Duration = TEST_INNER_WAIT_LIMIT;
/// The elements of the limiter that began, those that saw the other one begun, those that ended.
static MET_BEGUN: AtomicU32 = AtomicU32::new(0);
static MET: AtomicU32 = AtomicU32::new(0);
static MEETINGS_DONE: AtomicU32 = AtomicU32::new(0);

fn meets(_ctx: &TaskContext<'_>, _payload: TaskPayload) {
    MET_BEGUN.fetch_add(1, Ordering::AcqRel);
    if poll::until_within(MEETING, || MET_BEGUN.load(Ordering::Acquire) >= 2) {
        MET.fetch_add(1, Ordering::AcqRel);
    }
    MEETINGS_DONE.fetch_add(1, Ordering::AcqRel);
}

static MEETS: TaskKind = TaskKind {
    name: "test.meets",
    run: meets,
};

/// V3: a limiter of two places, an element panics, then two elements that wait for each other
/// run together: the place of the drain that panicked was given back.
#[test]
fn a_limiter_element_that_panics_gives_its_place_back() {
    within(|| {
        let scheduler = Scheduler::start(&SchedulerConfig::for_tests(0, 2), &one_level(4))?;
        let lane = scheduler.open_lane(spec("test.limiter_panics", 2, 8, Band::Service))?;
        lane.push(&PANICS, element(V3, 0), None)?;
        assert!(until(|| PANICKED[V3].load(Ordering::Acquire)));
        assert!(until(
            || the_lane(&scheduler).is_some_and(|lane| lane.activity.lost == 1)
        ));
        lane.push(&MEETS, element(V3, 1), None)?;
        lane.push(&MEETS, element(V3, 2), None)?;
        assert!(until(|| MEETINGS_DONE.load(Ordering::Acquire) == 2));
        assert_eq!(
            MET.load(Ordering::Acquire),
            2,
            "the two elements never ran together: a place of the limiter was lost"
        );
        drop(lane);
        Ok::<(), TaskError>(())
    })
    .unwrap_or_else(|error| panic!("{error}"));
}

/// The element of V4 began; the test closed its lane.
static CLOSE_BEGUN: AtomicBool = AtomicBool::new(false);
static CLOSED: AtomicBool = AtomicBool::new(false);

fn panics_once_closed(ctx: &TaskContext<'_>, payload: TaskPayload) {
    CLOSE_BEGUN.store(true, Ordering::Release);
    held_until(&CLOSED);
    panics(ctx, payload);
}

static PANICS_ONCE_CLOSED: TaskKind = TaskKind {
    name: "test.panics_once_closed",
    run: panics_once_closed,
};

/// V4: one case of lanes; its element waits until the lane is closed, then panics: the drain
/// unwound was the last, and frees the case, where a lane opens again.
#[test]
fn a_closed_lane_whose_element_panicked_frees_its_case() {
    within(|| {
        let mut config = SchedulerConfig::for_tests(0, 1);
        config.lanes.max_lanes = 1;
        let scheduler = Scheduler::start(&config, &one_level(4))?;
        let lane = scheduler.open_lane(spec("test.closed_panics", 1, 4, Band::Service))?;
        // The element let go as the guard falls, whatever way the test ends.
        let closed = Lift::releasing(&CLOSED);
        lane.push(&PANICS_ONCE_CLOSED, element(V4, 0), None)?;
        assert!(until(|| CLOSE_BEGUN.load(Ordering::Acquire)));
        assert_eq!(lane.close().dropped, 0);
        drop(closed);
        let mut again = None;
        assert!(
            until(|| {
                again = scheduler
                    .open_lane(spec("test.again", 1, 4, Band::Service))
                    .ok();
                again.is_some()
            }),
            "the case of the lane closed was never freed"
        );
        // The count of the case outlives the lane.
        assert_eq!(the_lane(&scheduler).map(|lane| lane.activity.lost), Some(1));
        drop(again);
        Ok::<(), TaskError>(())
    })
    .unwrap_or_else(|error| panic!("{error}"));
}

/// V5: no worker; the test thread, attached, pumps. The element panics out of `pump`, for the
/// caller to catch; a second `pump` runs the next element: the guard of the drain does not
/// depend on the frontier of a worker.
#[test]
fn a_lane_element_that_panics_on_an_attached_thread_reaches_its_caller() {
    within(|| {
        let scheduler =
            t3dd_tasks::test_support::start_without_workers(&one_level(4), Box::new(NoThreads))?;
        let mut me = scheduler
            .attach_current_thread(AttachedRole::Participant("test"), CoreOccupancy::Sleeping)?;
        let lane = scheduler.open_lane(spec("test.attached_panics", 1, 8, Band::Service))?;
        lane.push(&PANICS, element(V5, 0), None)?;
        lane.push(&NOTED, element(V5, 1), None)?;
        let first = std::panic::catch_unwind(core::panic::AssertUnwindSafe(|| {
            me.pump(NanoDuration(u64::MAX))
        }));
        assert!(
            first.is_err(),
            "the panic of the element never reached the caller"
        );
        assert!(run_after_panic(V5).is_empty());
        me.pump(NanoDuration(u64::MAX))?;
        assert_eq!(run_after_panic(V5), [1], "the next element never ran");
        assert_eq!(the_lane(&scheduler).map(|lane| lane.activity.lost), Some(1));
        drop(lane);
        Ok::<(), TaskError>(())
    })
    .unwrap_or_else(|error| panic!("{error}"));
}
