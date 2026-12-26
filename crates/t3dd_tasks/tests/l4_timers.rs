//! The timers (docs/specs/P1-coeur-du-moteur/005-ordonnanceur-de-taches/005-ordonnanceur-le-monde-pendant-une-etape-une-s.md §3.12, §3.23 point 5; amendment 21 points 12 and
//! 13; lot L4): no wake without a timer; two timers whose windows overlap leave together, never
//! before their due (the count of the rounds against the tolerance is played on a given time, in
//! `src/timer.rs`: `timers_coalesce_within_tolerance`,
//! `timer_never_fires_before_due_nor_after_window`); a periodic
//! timer keeps its phase and costs one wake per period, whatever the number of workers of
//! service (amendment 22 point 1); a disarmed timer no longer leaves; `wake_service_at` goes
//! through the table; a full table refuses.

mod bound;
mod l4_common;
mod poll;

use core::sync::atomic::{AtomicU64, Ordering};
use core::time::Duration;
use std::sync::Mutex;

use l4_common::{one_level, until, within};
use t3dd_base::sync::MutexThroughPoison;
use t3dd_base::{MonotonicClock, NanoDuration, Nanos};
use t3dd_tasks::test_support::DOES_NOTHING;
use t3dd_tasks::{
    Counter, Scheduler, SchedulerConfig, TaskContext, TaskError, TaskKind, TaskPayload,
    TimerHandle, TimerSpec,
};

/// Milliseconds in nanoseconds.
const MS: u64 = 1_000_000;

/// A timer of the test module named `name` that runs `kind`, with an empty payload: first due
/// at `first_due`, of period `period_ns` (`None`: one due only) and tolerance `tolerance_ns`.
fn timer_spec(
    name: &'static str,
    kind: &'static TaskKind,
    first_due: Nanos,
    period_ns: Option<u64>,
    tolerance_ns: Option<u64>,
) -> TimerSpec {
    TimerSpec {
        name,
        module: t3dd_base::test_support::TEST_MODULE,
        kind,
        payload: TaskPayload::default(),
        first_due,
        period: period_ns.map(NanoDuration),
        tolerance_ns,
    }
}

/// A wait no test outlasts: a minute.
const FAR: NanoDuration = NanoDuration(60_000 * MS);

/// A due no test reaches: a minute from now on the clock of `scheduler`.
fn far_due(scheduler: &Scheduler) -> Nanos {
    scheduler.clock().now().saturating_add(FAR)
}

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
static CLOCKS: [Mutex<Option<MonotonicClock>>; 2] = [const { Mutex::new(None) }; 2];

/// The clock of test `at`, now.
fn now_of(at: usize) -> u64 {
    CLOCKS[at].locked().map_or(0, |clock| clock.now().0)
}

/// Keeps the clock of `scheduler` for test `at`.
fn keep_clock(at: usize, scheduler: &Scheduler) -> MonotonicClock {
    let clock = scheduler.clock();
    *CLOCKS[at].locked() = Some(clock);
    clock
}

/// The instants a one-shot timer left at.
static ONE_SHOT: Mutex<Vec<u64>> = Mutex::new(Vec::new());

fn one_shot(_ctx: &TaskContext<'_>, _payload: TaskPayload) {
    let now = now_of(0);
    ONE_SHOT.locked().push(now);
}

static ONE_SHOT_KIND: TaskKind = TaskKind {
    name: "test.one_shot",
    run: one_shot,
};

/// The time between the two dues: far above the lateness of a wake, so that a wide timer that left
/// at its own due is seen before the narrow one's.
const BETWEEN_DUES: u64 = 500 * MS;

/// The due of the narrow window, and the handle of the wide one, once armed.
static TWO_WINDOWS: Mutex<Option<(u64, Result<TimerHandle, TaskError>)>> = Mutex::new(None);

/// Arms a wide window and a narrow one that overlaps it, from the round of a timer: the thread
/// that fires the timers is this one, so no round comes between the two armings, however long the
/// machine keeps it off the cores.
fn arm_two_windows(ctx: &TaskContext<'_>, _payload: TaskPayload) {
    let wide_due = now_of(0) + 30 * MS;
    let narrow_due = wide_due + BETWEEN_DUES;
    let one_shot = |name, due, tolerance| {
        ctx.arm_timer(timer_spec(
            name,
            &ONE_SHOT_KIND,
            Nanos(due),
            None,
            Some(tolerance),
        ))
    };
    let wide = one_shot("test.wide", wide_due, 4 * BETWEEN_DUES);
    let narrow = one_shot("test.narrow", narrow_due, 5 * MS);
    *TWO_WINDOWS.locked() = Some((narrow_due, narrow.and(wide)));
}

static ARM_TWO_WINDOWS: TaskKind = TaskKind {
    name: "test.arm_two_windows",
    run: arm_two_windows,
};

/// Two windows that overlap leave in one round of the keeper of time, never before a due. The end of
/// the window is the deadline the table gives the keeper, proved exactly on a given time
/// (`timer_never_fires_before_due_nor_after_window`, `src/timer.rs`): here, only the machine could
/// be late.
#[test]
fn two_windows_leave_together_through_the_keeper() {
    within(|| {
        let scheduler = Scheduler::start(&SchedulerConfig::for_tests(1, 2), &one_level(4))?;
        let clock = keep_clock(0, &scheduler);
        // Both leave together, at the end of the narrow window, after both dues.
        scheduler.arm_timer(timer_spec(
            "test.arm_two_windows",
            &ARM_TWO_WINDOWS,
            clock.now(),
            None,
            Some(0),
        ))?;
        assert!(until(|| ONE_SHOT.locked().len() == 2));
        let Some((narrow_due, wide)) = *TWO_WINDOWS.locked() else {
            panic!("two timers left that nobody armed");
        };
        let wide = wide?;
        let left = ONE_SHOT.locked().clone();
        assert!(
            left.iter().all(|now| *now >= narrow_due),
            "a timer left before its due"
        );
        assert_eq!(
            scheduler.status().timers.rounds,
            2,
            "the two windows did not leave together, one round after the one that armed them"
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
        let handle = scheduler.arm_timer(timer_spec(
            "test.periodic",
            &PERIODIC_KIND,
            Nanos(now + 10 * MS),
            Some(10 * MS),
            None,
        ))?;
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
/// The periods of `COUNTED_FOR`.
const COUNTED_PERIODS: u64 = COUNTED_FOR.as_nanos() as u64 / COUNTED_PERIOD;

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
    let handle = scheduler.arm_timer(timer_spec(
        "test.counted",
        &DOES_NOTHING,
        Nanos(now + COUNTED_PERIOD),
        Some(COUNTED_PERIOD),
        None,
    ))?;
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
        let far = far_due(&scheduler);
        let spec = timer_spec("test.full", &PERIODIC_KIND, far, None, None);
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
        let handle = scheduler.arm_timer(timer_spec(
            "test.short",
            &SHORT_KIND,
            Nanos(now + 10 * MS),
            Some(10 * MS),
            Some(0),
        ))?;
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
    let armed = ctx.arm_timer(timer_spec(
        "test.again",
        &AGAIN_KIND,
        Nanos(now_of(1) + COUNTED_PERIOD),
        None,
        Some(0),
    ));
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
        let clock = keep_clock(1, &scheduler);
        assert!(settled(&scheduler));
        let sleeps = scheduler.status().counter(Counter::Sleeps);
        let wakes = scheduler.status().counter(Counter::WakesReceived);
        scheduler.arm_timer(timer_spec(
            "test.again",
            &AGAIN_KIND,
            clock.now().saturating_add(NanoDuration(COUNTED_PERIOD)),
            None,
            Some(0),
        ))?;
        // One sleep per period, never the whole second at once: a machine that wakes late makes
        // each of them longer, as it does each round of the timer.
        for _ in 0..COUNTED_PERIODS {
            std::thread::sleep(Duration::from_nanos(COUNTED_PERIOD));
        }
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
        assert!(rounds >= COUNTED_PERIODS / 2, "{rounds} rounds only");
        assert!(
            sleeps <= rounds + margin && wakes <= margin,
            "{sleeps} sleeps and {wakes} wakes received for {rounds} periods"
        );
        Ok::<(), TaskError>(())
    })
    .unwrap_or_else(|error| panic!("{error}"));
}

static PHASED: AtomicU64 = AtomicU64::new(0);

/// The periods of 1 ms the timer of the phase passes at least: a drift of a few microseconds a
/// period shows in its next due.
const PHASED_PERIODS: u64 = 1_000;

fn phased(_ctx: &TaskContext<'_>, _payload: TaskPayload) {
    PHASED.fetch_add(1, Ordering::AcqRel);
}

static PHASED_KIND: TaskKind = TaskKind {
    name: "test.phased",
    run: phased,
};

/// A periodic timer of 1 ms keeps its phase (amendment 21 point 12): after a thousand, its next due
/// is a whole number of periods from the first, and its departures plus the periods it skipped are
/// that number — a lateness, however long, never moves the phase nor loses a period.
#[test]
fn a_periodic_timer_keeps_its_phase_over_a_second() {
    within(|| {
        let scheduler = Scheduler::start(&SchedulerConfig::for_tests(1, 2), &one_level(4))?;
        let period = MS;
        let first = scheduler.clock().now().0 + period;
        let handle = scheduler.arm_timer(timer_spec(
            "test.phased",
            &PHASED_KIND,
            Nanos(first),
            Some(period),
            Some(0),
        ))?;
        // Read between two departures: the one under way, if any, has counted what it did not yet
        // write in its due, or the reverse.
        let mut seen = (0, 0);
        let agree = until(|| {
            let due = scheduler
                .timer_list()
                .first()
                .map_or(0, |timer| timer.next_due.0);
            let left = PHASED.load(Ordering::Acquire) + scheduler.status().timers.skipped_periods;
            seen = (due.saturating_sub(first), left);
            seen.0 == left * period && left >= PHASED_PERIODS
        });
        assert!(scheduler.disarm_timer(handle));
        let (moved, left) = seen;
        assert_eq!(moved % period, 0, "the phase moved");
        assert!(
            agree,
            "{left} departures and skipped periods, the next due {moved} ns after the first"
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
        let spec = timer_spec(
            "test.zero",
            &PHASED_KIND,
            far_due(&scheduler),
            Some(0),
            None,
        );
        assert_eq!(
            scheduler.arm_timer(spec).map(drop),
            Err(TaskError::TimerPeriodInvalid)
        );
        let handle = scheduler.arm_timer(TimerSpec {
            period: Some(FAR),
            ..spec
        })?;
        assert!(!scheduler.retime_timer(handle, NanoDuration(0)));
        assert_eq!(scheduler.timer_list().len(), 1);
        Ok::<(), TaskError>(())
    })
    .unwrap_or_else(|error| panic!("{error}"));
}
