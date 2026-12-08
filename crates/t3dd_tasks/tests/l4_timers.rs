//! The timers (docs/design/ordonnanceur.md §3.12, §3.23 point 5; amendment 21 points 12 and
//! 13; lot L4): no wake without a timer; timers whose windows overlap leave together, so fewer
//! rounds than with no tolerance, each in its order and never before its due; a periodic
//! timer keeps its phase and costs one wake per period, whatever the number of workers of
//! service (amendment 22 point 1); a disarmed timer no longer leaves; `wake_service_at` goes
//! through the table; a full table refuses.

mod bound;
mod l4_common;
mod poll;

use core::sync::atomic::{AtomicU64, Ordering};
use core::time::Duration;
use std::sync::{Mutex, PoisonError};

use l4_common::{one_level, until, within};
use t3dd_base::{ModuleName, MonotonicClock, NanoDuration, Nanos};
use t3dd_tasks::test_support::DOES_NOTHING;
use t3dd_tasks::{
    Counter, Scheduler, SchedulerConfig, TaskContext, TaskError, TaskKind, TaskPayload, TimerSpec,
};

/// Milliseconds in nanoseconds.
const MS: u64 = 1_000_000;

/// Waits until the workers sleep and stay asleep: the sleeps and wakes counted do not move
/// for 50 ms.
fn settled(scheduler: &Scheduler) -> bool {
    let read = || {
        let status = scheduler.status();
        (
            status.counter(Counter::Sleeps),
            status.counter(Counter::WakesReceived),
        )
    };
    let mut seen = read();
    until(|| {
        std::thread::sleep(Duration::from_millis(50));
        let now = read();
        core::mem::replace(&mut seen, now) == now
    })
}

#[test]
fn no_timer_costs_no_wake() {
    within(|| {
        let scheduler = Scheduler::start(&SchedulerConfig::for_tests(2, 2), &one_level(4))?;
        assert!(settled(&scheduler));
        let before = scheduler.status().counter(Counter::WakesReceived);
        let sleeps = scheduler.status().counter(Counter::Sleeps);
        std::thread::sleep(Duration::from_millis(300));
        assert_eq!(scheduler.status().counter(Counter::WakesReceived), before);
        // A worker that woke by itself counts no wake received, but a sleep more.
        assert_eq!(
            scheduler.status().counter(Counter::Sleeps),
            sleeps,
            "a worker woke"
        );
        assert_eq!(scheduler.status().timers.armed, 0);
        assert!(scheduler.timer_list().is_empty());
        Ok::<(), TaskError>(())
    })
    .unwrap_or_else(|error| panic!("{error}"));
}

/// The clock of the scheduler of each test (each clock has its origin), by test.
static CLOCKS: [Mutex<Option<MonotonicClock>>; 3] = [const { Mutex::new(None) }; 3];

/// The clock of test `at`, now.
fn now_of(at: usize) -> u64 {
    CLOCKS[at]
        .lock()
        .unwrap_or_else(PoisonError::into_inner)
        .map_or(0, |clock| clock.now().0)
}

/// Keeps the clock of `scheduler` for test `at`.
fn keep_clock(at: usize, scheduler: &Scheduler) -> MonotonicClock {
    let clock = scheduler.clock();
    *CLOCKS[at].lock().unwrap_or_else(PoisonError::into_inner) = Some(clock);
    clock
}

/// What a timer saw when it left: its number and the instant.
static LEFT: Mutex<Vec<(u64, u64)>> = Mutex::new(Vec::new());

fn note_left(_ctx: &TaskContext<'_>, payload: TaskPayload) {
    let now = now_of(0);
    LEFT.lock()
        .unwrap_or_else(PoisonError::into_inner)
        .push((payload.0[0], now));
}

static NOTE_LEFT: TaskKind = TaskKind {
    name: "test.note_left",
    run: note_left,
};

/// Six timers of near periods.
const PERIODS_MS: [u64; 6] = [40, 41, 42, 43, 44, 45];
/// How long they run.
const RUN_FOR: Duration = Duration::from_millis(1_200);
/// A margin for a wake late on a loaded machine: the system's lateness, not the table's.
const LATE: u64 = 250 * MS;

/// Arms the six timers with `fraction` of tolerance for `RUN_FOR`: the rounds they cost, and
/// whether each left in its window — never before its due, never after its window but by a
/// lateness of the system — in the order of its dues.
fn six_timers(fraction: f64) -> Result<(u64, bool), TaskError> {
    let mut config = SchedulerConfig::for_tests(1, 2);
    config.timers.tolerance_fraction = fraction;
    let scheduler = Scheduler::start(&config, &one_level(4))?;
    let clock = keep_clock(0, &scheduler);
    LEFT.lock().unwrap_or_else(PoisonError::into_inner).clear();
    let start = clock.now().0 + 20 * MS;
    let mut handles = Vec::new();
    for (at, period) in PERIODS_MS.iter().enumerate() {
        handles.push(scheduler.arm_timer(TimerSpec {
            name: "test.six",
            module: ModuleName("test"),
            kind: &NOTE_LEFT,
            payload: TaskPayload([u64::try_from(at).unwrap_or(0), 0, 0, 0]),
            first_due: Nanos(start + period * MS),
            period: Some(NanoDuration(period * MS)),
            tolerance_ns: None,
        })?);
    }
    assert_eq!(scheduler.timer_list().len(), PERIODS_MS.len());
    std::thread::sleep(RUN_FOR);
    for handle in handles {
        assert!(scheduler.disarm_timer(handle));
    }
    let status = scheduler.status().timers;
    let left = LEFT.lock().unwrap_or_else(PoisonError::into_inner).clone();
    let mut fired = [0_u64; PERIODS_MS.len()];
    // A machine so loaded that a round came a whole period late skipped periods: the due of
    // each departure is then not its count of departures, and only the lower bound holds.
    let exact = status.skipped_periods == 0;
    let mut in_window = true;
    // The departures leave in the order of their dues, then of their arming (§12): the
    // couples (due, number) never go down.
    let mut last = (0, 0);
    for (timer, now) in left {
        let at = usize::try_from(timer).unwrap_or(0);
        let period = PERIODS_MS[at] * MS;
        fired[at] += 1;
        let due = start + period * fired[at];
        let tolerance = (t3dd_base::noise::real(period) * fraction) as u64;
        in_window &= now >= due && (!exact || now <= due + tolerance + LATE);
        if exact {
            assert!(
                (due, timer) >= last,
                "timer {timer} due at {due} left after ({}, {})",
                last.0,
                last.1
            );
            last = (due, timer);
        }
    }
    assert!(
        fired.iter().all(|count| *count > 0),
        "a timer never left: {fired:?}"
    );
    Ok((status.rounds, in_window))
}

#[test]
fn timers_coalesce_within_tolerance() {
    within(|| {
        let (alone, alone_in_window) = six_timers(0.0)?;
        let (together, together_in_window) = six_timers(1.0 / 8.0)?;
        assert!(
            alone_in_window && together_in_window,
            "a timer left out of its window"
        );
        assert!(
            together < alone,
            "{together} rounds with a tolerance of 1/8, {alone} without: nothing coalesced"
        );
        Ok::<(), TaskError>(())
    })
    .unwrap_or_else(|error| panic!("{error}"));
}

/// The instants a one-shot timer left at.
static ONE_SHOT: Mutex<Vec<u64>> = Mutex::new(Vec::new());

fn one_shot(_ctx: &TaskContext<'_>, _payload: TaskPayload) {
    let now = now_of(1);
    ONE_SHOT
        .lock()
        .unwrap_or_else(PoisonError::into_inner)
        .push(now);
}

static ONE_SHOT_KIND: TaskKind = TaskKind {
    name: "test.one_shot",
    run: one_shot,
};

#[test]
fn timer_never_fires_before_due_nor_after_window() {
    within(|| {
        let scheduler = Scheduler::start(&SchedulerConfig::for_tests(1, 2), &one_level(4))?;
        let clock = keep_clock(1, &scheduler);
        // A wide window and a narrow one that overlaps it: both leave together, at the end
        // of the narrow one, after both dues.
        let wide_due = clock.now().0 + 30 * MS;
        let narrow_due = wide_due + 10 * MS;
        let wide = scheduler.arm_timer(TimerSpec {
            name: "test.wide",
            module: ModuleName("test"),
            kind: &ONE_SHOT_KIND,
            payload: TaskPayload::default(),
            first_due: Nanos(wide_due),
            period: None,
            tolerance_ns: Some(200 * MS),
        })?;
        scheduler.arm_timer(TimerSpec {
            name: "test.narrow",
            module: ModuleName("test"),
            kind: &ONE_SHOT_KIND,
            payload: TaskPayload::default(),
            first_due: Nanos(narrow_due),
            period: None,
            tolerance_ns: Some(5 * MS),
        })?;
        assert!(until(|| ONE_SHOT
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .len()
            == 2));
        let left = ONE_SHOT
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .clone();
        assert!(
            left.iter().all(|now| *now >= narrow_due),
            "a timer left before its due"
        );
        assert!(
            left.iter().all(|now| *now <= narrow_due + 5 * MS + LATE),
            "a timer left after its window: {left:?}"
        );
        assert_eq!(
            scheduler.status().timers.rounds,
            1,
            "the two windows did not leave together"
        );
        // A one-shot timer leaves once and frees its case.
        assert!(!scheduler.disarm_timer(wide));
        assert!(until(|| scheduler.status().timers.armed == 0));
        Ok::<(), TaskError>(())
    })
    .unwrap_or_else(|error| panic!("{error}"));
}

static PERIODIC: AtomicU64 = AtomicU64::new(0);

fn periodic(_ctx: &TaskContext<'_>, _payload: TaskPayload) {
    PERIODIC.fetch_add(1, Ordering::AcqRel);
}

static PERIODIC_KIND: TaskKind = TaskKind {
    name: "test.periodic",
    run: periodic,
};

#[test]
fn a_disarmed_timer_no_longer_leaves_and_a_retimed_one_follows() {
    within(|| {
        let scheduler = Scheduler::start(&SchedulerConfig::for_tests(1, 1), &one_level(4))?;
        let now = scheduler.clock().now().0;
        let handle = scheduler.arm_timer(TimerSpec {
            name: "test.periodic",
            module: ModuleName("test"),
            kind: &PERIODIC_KIND,
            payload: TaskPayload::default(),
            first_due: Nanos(now + 10 * MS),
            period: Some(NanoDuration(10 * MS)),
            tolerance_ns: None,
        })?;
        assert!(until(|| PERIODIC.load(Ordering::Acquire) >= 3));
        // Retimed to a long period: from its next due on, it leaves rarely.
        assert!(scheduler.retime_timer(handle, NanoDuration(10_000 * MS)));
        std::thread::sleep(Duration::from_millis(50));
        let after_retime = PERIODIC.load(Ordering::Acquire);
        std::thread::sleep(Duration::from_millis(200));
        assert!(PERIODIC.load(Ordering::Acquire) <= after_retime + 1);
        assert!(scheduler.disarm_timer(handle));
        let disarmed = PERIODIC.load(Ordering::Acquire);
        std::thread::sleep(Duration::from_millis(100));
        assert_eq!(
            PERIODIC.load(Ordering::Acquire),
            disarmed,
            "a disarmed timer left"
        );
        assert!(!scheduler.disarm_timer(handle));
        assert!(!scheduler.retime_timer(handle, NanoDuration(MS)));
        assert_eq!(scheduler.status().timers.armed, 0);
        Ok::<(), TaskError>(())
    })
    .unwrap_or_else(|error| panic!("{error}"));
}

/// The period of the timer that counts the wakes, and how long it runs.
const COUNTED_PERIOD: u64 = 20 * MS;
const COUNTED_FOR: Duration = Duration::from_millis(1_000);

/// A periodic timer of 20 ms runs for a second on `service` workers of service: the sleeps
/// begun over that second — each ends in one wake — and the wakes one participant gave
/// another, against the rounds of the table.
fn wakes_of_a_timer(service: u32) -> Result<(u64, u64, u64), TaskError> {
    let scheduler = Scheduler::start(&SchedulerConfig::for_tests(1, service), &one_level(6))?;
    // The workers settled asleep first.
    std::thread::sleep(Duration::from_millis(100));
    let sleeps = scheduler.status().counter(Counter::Sleeps);
    let wakes = scheduler.status().counter(Counter::WakesReceived);
    let rounds = scheduler.status().timers.rounds;
    let now = scheduler.clock().now().0;
    let handle = scheduler.arm_timer(TimerSpec {
        name: "test.counted",
        module: ModuleName("test"),
        kind: &DOES_NOTHING,
        payload: TaskPayload::default(),
        first_due: Nanos(now + COUNTED_PERIOD),
        period: Some(NanoDuration(COUNTED_PERIOD)),
        tolerance_ns: None,
    })?;
    std::thread::sleep(COUNTED_FOR);
    let counted = (
        scheduler.status().counter(Counter::Sleeps) - sleeps,
        scheduler.status().counter(Counter::WakesReceived) - wakes,
        scheduler.status().timers.rounds - rounds,
    );
    assert!(scheduler.disarm_timer(handle));
    Ok(counted)
}

/// A periodic timer costs one wake per period, whatever the number of workers of service
/// (amendment 22 point 1): the keeper of time wakes at the due, runs it, poses the next due
/// without waking anyone and sleeps again until it.
#[test]
fn a_periodic_timer_wakes_once_per_period() {
    for service in [1, 2, 4] {
        let (sleeps, wakes, rounds) =
            within(move || wakes_of_a_timer(service)).unwrap_or_else(|error| panic!("{error}"));
        assert!(rounds > 0, "the timer never left on {service} workers");
        // A margin for a sleep cut short by the system, and for the edges of the second.
        let margin = rounds / 10 + 2;
        assert!(
            sleeps <= rounds + margin,
            "{sleeps} sleeps for {rounds} periods on {service} workers of service"
        );
        assert!(
            wakes <= margin,
            "{wakes} workers woken by another for {rounds} periods on {service} workers of service"
        );
    }
}

static DEADLINE_RAN: AtomicU64 = AtomicU64::new(0);

fn deadline_ran(_ctx: &TaskContext<'_>, payload: TaskPayload) {
    DEADLINE_RAN.fetch_add(payload.0[0], Ordering::AcqRel);
}

static DEADLINE_KIND: TaskKind = TaskKind {
    name: "test.deadline",
    run: deadline_ran,
};

#[test]
fn wake_service_at_goes_through_the_table() {
    within(|| {
        let scheduler = Scheduler::start(&SchedulerConfig::for_tests(1, 2), &one_level(4))?;
        let now = scheduler.clock().now().0;
        scheduler.wake_service_at(
            Nanos(now + 10_000 * MS),
            &DEADLINE_KIND,
            TaskPayload([1, 0, 0, 0]),
        );
        // Its case is not a timer armed: neither listed nor counted (amendment 24 point 7).
        assert!(scheduler.timer_list().is_empty());
        assert_eq!(scheduler.status().timers.armed, 0);
        // A newer setting replaces it: only the last one runs.
        scheduler.wake_service_at(
            Nanos(now + 20 * MS),
            &DEADLINE_KIND,
            TaskPayload([10, 0, 0, 0]),
        );
        assert!(until(|| DEADLINE_RAN.load(Ordering::Acquire) == 10));
        std::thread::sleep(Duration::from_millis(50));
        assert_eq!(
            DEADLINE_RAN.load(Ordering::Acquire),
            10,
            "a replaced deadline ran"
        );
        // Cleared, it never runs.
        scheduler.wake_service_at(
            scheduler
                .clock()
                .now()
                .saturating_add(NanoDuration(300 * MS)),
            &DEADLINE_KIND,
            TaskPayload([100, 0, 0, 0]),
        );
        scheduler.clear_service_deadline();
        std::thread::sleep(Duration::from_millis(400));
        assert_eq!(
            DEADLINE_RAN.load(Ordering::Acquire),
            10,
            "a cleared deadline ran"
        );
        assert_eq!(scheduler.status().timers.fired, 1);
        Ok::<(), TaskError>(())
    })
    .unwrap_or_else(|error| panic!("{error}"));
}

#[test]
fn the_table_of_the_timers_refuses_when_full() {
    within(|| {
        let mut config = SchedulerConfig::for_tests(1, 1);
        config.timers.max_timers = 2;
        let scheduler = Scheduler::start(&config, &one_level(4))?;
        let far = scheduler
            .clock()
            .now()
            .saturating_add(NanoDuration(60_000 * MS));
        let spec = TimerSpec {
            name: "test.full",
            module: ModuleName("test"),
            kind: &PERIODIC_KIND,
            payload: TaskPayload::default(),
            first_due: far,
            period: None,
            tolerance_ns: None,
        };
        let first = scheduler.arm_timer(spec)?;
        scheduler.arm_timer(spec)?;
        assert_eq!(
            scheduler.arm_timer(spec).map(drop),
            Err(TaskError::TimerTableFull)
        );
        // The case of `wake_service_at` is its own: still free, and never listed.
        scheduler.wake_service_at(far, &PERIODIC_KIND, TaskPayload::default());
        assert_eq!(scheduler.timer_list().len(), 2);
        assert_eq!(scheduler.status().timers.armed, 2);
        assert!(scheduler.disarm_timer(first));
        scheduler.arm_timer(spec)?;
        Ok::<(), TaskError>(())
    })
    .unwrap_or_else(|error| panic!("{error}"));
}

static SHORT: AtomicU64 = AtomicU64::new(0);

fn short(_ctx: &TaskContext<'_>, _payload: TaskPayload) {
    SHORT.fetch_add(1, Ordering::AcqRel);
}

static SHORT_KIND: TaskKind = TaskKind {
    name: "test.short",
    run: short,
};

/// A timer of 10 ms disarmed after it left a few times leaves no more; the last timer
/// disarmed, no worker wakes again (amendment 24 point 3).
#[test]
fn a_disarmed_timer_of_10_ms_leaves_no_more_and_costs_no_wake() {
    within(|| {
        let scheduler = Scheduler::start(&SchedulerConfig::for_tests(1, 2), &one_level(4))?;
        let now = scheduler.clock().now().0;
        let handle = scheduler.arm_timer(TimerSpec {
            name: "test.short",
            module: ModuleName("test"),
            kind: &SHORT_KIND,
            payload: TaskPayload::default(),
            first_due: Nanos(now + 10 * MS),
            period: Some(NanoDuration(10 * MS)),
            tolerance_ns: Some(0),
        })?;
        assert!(until(|| SHORT.load(Ordering::Acquire) >= 3));
        assert!(scheduler.disarm_timer(handle));
        let disarmed = SHORT.load(Ordering::Acquire);
        assert!(settled(&scheduler));
        let sleeps = scheduler.status().counter(Counter::Sleeps);
        // Ten periods.
        std::thread::sleep(Duration::from_millis(100));
        assert!(
            SHORT.load(Ordering::Acquire) <= disarmed + 1,
            "a disarmed timer left"
        );
        std::thread::sleep(Duration::from_millis(200));
        assert_eq!(
            scheduler.status().counter(Counter::Sleeps),
            sleeps,
            "a worker woke with no timer armed"
        );
        Ok::<(), TaskError>(())
    })
    .unwrap_or_else(|error| panic!("{error}"));
}

/// The rounds of the timer that arms itself again, and its armings refused.
static AGAIN: AtomicU64 = AtomicU64::new(0);
static AGAIN_REFUSED: AtomicU64 = AtomicU64::new(0);

/// A timer of one due that arms itself again from its task, 20 ms later, by its context.
fn again(ctx: &TaskContext<'_>, _payload: TaskPayload) {
    AGAIN.fetch_add(1, Ordering::AcqRel);
    let armed = ctx.arm_timer(TimerSpec {
        name: "test.again",
        module: ModuleName("test"),
        kind: &AGAIN_KIND,
        payload: TaskPayload::default(),
        first_due: Nanos(now_of(2) + COUNTED_PERIOD),
        period: None,
        tolerance_ns: Some(0),
    });
    if armed.is_err() {
        AGAIN_REFUSED.fetch_add(1, Ordering::AcqRel);
    }
}

static AGAIN_KIND: TaskKind = TaskKind {
    name: "test.again",
    run: again,
};

/// A timer whose task arms it again from the keeper of time costs one wake per period too
/// (amendment 24 point 3): its pose goes through the context of the task.
#[test]
fn a_timer_armed_again_by_its_task_wakes_once_per_period() {
    within(|| {
        let scheduler = Scheduler::start(&SchedulerConfig::for_tests(1, 2), &one_level(6))?;
        let clock = keep_clock(2, &scheduler);
        assert!(settled(&scheduler));
        let sleeps = scheduler.status().counter(Counter::Sleeps);
        let wakes = scheduler.status().counter(Counter::WakesReceived);
        scheduler.arm_timer(TimerSpec {
            name: "test.again",
            module: ModuleName("test"),
            kind: &AGAIN_KIND,
            payload: TaskPayload::default(),
            first_due: clock.now().saturating_add(NanoDuration(COUNTED_PERIOD)),
            period: None,
            tolerance_ns: Some(0),
        })?;
        std::thread::sleep(COUNTED_FOR);
        let rounds = AGAIN.load(Ordering::Acquire);
        let sleeps = scheduler.status().counter(Counter::Sleeps) - sleeps;
        let wakes = scheduler.status().counter(Counter::WakesReceived) - wakes;
        let margin = rounds / 10 + 2;
        // Half the periods at least: a refused arming would leave one round only.
        assert_eq!(
            AGAIN_REFUSED.load(Ordering::Acquire),
            0,
            "an arming was refused"
        );
        assert!(
            rounds >= (COUNTED_FOR.as_nanos() as u64 / COUNTED_PERIOD) / 2,
            "{rounds} rounds only"
        );
        assert!(
            sleeps <= rounds + margin && wakes <= margin,
            "{sleeps} sleeps and {wakes} wakes received for {rounds} periods"
        );
        Ok::<(), TaskError>(())
    })
    .unwrap_or_else(|error| panic!("{error}"));
}

static PHASED: AtomicU64 = AtomicU64::new(0);

/// The periods of 1 ms one late wake may hold, on a loaded machine: 20 ms of lateness. A
/// timer that drifts by 50 µs a period loses 50 over a second.
const LATE_PERIODS: u64 = 20;

fn phased(_ctx: &TaskContext<'_>, _payload: TaskPayload) {
    PHASED.fetch_add(1, Ordering::AcqRel);
}

static PHASED_KIND: TaskKind = TaskKind {
    name: "test.phased",
    run: phased,
};

/// A periodic timer of 1 ms keeps its phase (amendment 21 point 12): over a second, its departures
/// plus the periods it skipped are the periods passed, within one — a lateness never adds up
/// from one period to the next.
#[test]
fn a_periodic_timer_keeps_its_phase_over_a_second() {
    within(|| {
        let scheduler = Scheduler::start(&SchedulerConfig::for_tests(1, 2), &one_level(4))?;
        // A thousand periods: a timer that drifts by a lateness of tens of microseconds a
        // period loses tens of periods.
        let period = MS;
        let first = scheduler.clock().now().0 + period;
        let handle = scheduler.arm_timer(TimerSpec {
            name: "test.phased",
            module: ModuleName("test"),
            kind: &PHASED_KIND,
            payload: TaskPayload::default(),
            first_due: Nanos(first),
            period: Some(NanoDuration(period)),
            tolerance_ns: Some(0),
        })?;
        std::thread::sleep(Duration::from_millis(1_000));
        // Read before the disarm: no departure is cut short by it.
        let ended = scheduler.clock().now().0;
        let left = PHASED.load(Ordering::Acquire) + scheduler.status().timers.skipped_periods;
        assert!(scheduler.disarm_timer(handle));
        let passed = (ended - first) / period + 1;
        // The wake under way may be late (a loaded machine): its periods are not counted
        // skipped yet. A lateness of one wake is bounded; a drift adds up over the thousand.
        assert!(
            left + LATE_PERIODS >= passed && left <= passed + 1,
            "{left} departures and skipped periods for {passed} periods passed"
        );
        Ok::<(), TaskError>(())
    })
    .unwrap_or_else(|error| panic!("{error}"));
}

/// A period of zero is refused (amendment 24 point 6).
#[test]
fn a_period_of_zero_is_refused() {
    within(|| {
        let scheduler = Scheduler::start(&SchedulerConfig::for_tests(1, 1), &one_level(4))?;
        let spec = TimerSpec {
            name: "test.zero",
            module: ModuleName("test"),
            kind: &PHASED_KIND,
            payload: TaskPayload::default(),
            first_due: scheduler
                .clock()
                .now()
                .saturating_add(NanoDuration(60_000 * MS)),
            period: Some(NanoDuration(0)),
            tolerance_ns: None,
        };
        assert_eq!(
            scheduler.arm_timer(spec).map(drop),
            Err(TaskError::TimerPeriodInvalid)
        );
        let handle = scheduler.arm_timer(TimerSpec {
            period: Some(NanoDuration(60_000 * MS)),
            ..spec
        })?;
        assert!(!scheduler.retime_timer(handle, NanoDuration(0)));
        assert_eq!(scheduler.timer_list().len(), 1);
        Ok::<(), TaskError>(())
    })
    .unwrap_or_else(|error| panic!("{error}"));
}
