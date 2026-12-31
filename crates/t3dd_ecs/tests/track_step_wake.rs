//! The step of a world is the step of its track (docs/specs/P1-coeur-du-moteur/004-monde-entites-et-composants/004-detection-de-changement-et-requetes.md §3.6): a deadline counts
//! the steps of the track, those it skipped while it slept included, and a duration of
//! simulated time falls on the first step that starts at or after its instant, the same instant
//! at every rate and under a variable step, across a change of rate or of step mode. The track
//! is played by hand (`track::track_step`): each of its steps is opened with its time and
//! closed, then the systems run alone at that step, kept from one step to the next as a graph
//! keeps them (`TestWorld`).

#[path = "common/machine.rs"]
#[expect(
    dead_code,
    reason = "the machine of the tests is shared by every program of tests; these read its rules only"
)]
mod machine;

#[path = "common/track.rs"]
#[expect(
    dead_code,
    reason = "the track of the tests is shared by every program of tests; these play its steps by hand"
)]
mod track;

use core::sync::atomic::{AtomicU64, Ordering};
use std::sync::Mutex;

use t3dd_base::sync::MutexThroughPoison;
use t3dd_base::{NS_PER_MS, NS_PER_SECOND, Rate, RateAnchor, SimInstant, TickIndex, tick_start};
use t3dd_ecs::{EcsError, GraphSlot, StepTime, TestWorld, WakeAt, World, system};

use crate::track::{RATE, at, on, open_only, track_step};

use t3dd_base::test_support::Outcome;

/// A world of no type of its own, its systems kept from one run to the next.
fn test_world() -> Result<TestWorld, EcsError> {
    TestWorld::new(&[], &[], &machine::rules())
}

/// The last step the track plays before it sleeps.
const SLEPT_FROM: u64 = 5;

/// The step the track wakes at: the steps between are never opened.
const WOKEN_AT: u64 = 40;

/// How many steps past the waking a system asks to be called back.
const PAST_WAKE: u64 = 3;

/// A step among those the track skips, which a system asks to be called back at.
const SKIPPED: u64 = SLEPT_FROM + 2;

/// The runs of `called_back`, and the step of its last.
static CALLED_RUNS: AtomicU64 = AtomicU64::new(0);
static CALLED_LAST: AtomicU64 = AtomicU64::new(0);

/// At its first run, at step 0, asks to be called back `PAST_WAKE` steps after the waking.
#[system(module = "track_step")]
fn called_back(mut wake: WakeAt<'_>) {
    let now = wake.now();
    CALLED_RUNS.fetch_add(1, Ordering::Relaxed);
    CALLED_LAST.store(now.0, Ordering::Relaxed);
    if now == TickIndex(0) {
        wake.at(TickIndex(WOKEN_AT + PAST_WAKE));
    }
}

/// The runs of `skipped_over`, and the step of its last.
static SKIPPED_RUNS: AtomicU64 = AtomicU64::new(0);
static SKIPPED_LAST: AtomicU64 = AtomicU64::new(0);

/// At its first run, at step 0, asks to be called back at a step the track sleeps over.
#[system(module = "track_step")]
fn skipped_over(mut wake: WakeAt<'_>) {
    let now = wake.now();
    SKIPPED_RUNS.fetch_add(1, Ordering::Relaxed);
    SKIPPED_LAST.store(now.0, Ordering::Relaxed);
    if now == TickIndex(0) {
        wake.after(t3dd_base::saturated_u32_of(SKIPPED));
    }
}

/// A track that sleeps from step k to step d: a system called back at d + m runs at d + m, one
/// called back at a step between k and d runs at d, and neither runs at another step.
#[test]
fn wake_at_counts_track_ticks() -> Outcome {
    let mut world = test_world()?;
    let ticks = (0..=SLEPT_FROM).chain(WOKEN_AT..=WOKEN_AT + PAST_WAKE + 1);
    for tick in ticks {
        track_step(&mut world, at(tick))?;
        world.run(&CALLED_BACK)?;
        world.run(&SKIPPED_OVER)?;
        // Each runs at step 0, then only at its deadline.
        let called = 1 + u64::from(tick >= WOKEN_AT + PAST_WAKE);
        let skipped = 1 + u64::from(tick >= WOKEN_AT);
        assert_eq!(CALLED_RUNS.load(Ordering::Relaxed), called, "at {tick}");
        assert_eq!(SKIPPED_RUNS.load(Ordering::Relaxed), skipped, "at {tick}");
    }
    assert_eq!(CALLED_LAST.load(Ordering::Relaxed), WOKEN_AT + PAST_WAKE);
    assert_eq!(SKIPPED_LAST.load(Ordering::Relaxed), WOKEN_AT);
    Ok(())
}

/// The count of steps `by_steps` asks for.
static ASKED_STEPS: AtomicU64 = AtomicU64::new(0);

/// The duration `by_duration` asks for, in nanoseconds of simulated time.
static ASKED_NS: AtomicU64 = AtomicU64::new(0);

/// At each run, asks to be called back `ASKED_STEPS` steps on.
#[system(module = "track_step", always)]
fn by_steps(mut wake: WakeAt<'_>) {
    let steps = ASKED_STEPS.load(Ordering::Relaxed);
    wake.after(t3dd_base::saturated_u32_of(steps));
}

/// At each run, asks to be called back `ASKED_NS` nanoseconds of simulated time on.
#[system(module = "track_step", always)]
fn by_duration(mut wake: WakeAt<'_>) {
    wake.after_duration(ASKED_NS.load(Ordering::Relaxed));
}

/// The step the anchor of the test of the durations is moved to, so that its own step and
/// instant are not 0.
const MOVED_TO: u64 = 7;

/// The steps on from the anchor the durations are asked at.
const FROM_ANCHOR: [u64; 3] = [0, 1, 777];

/// The most steps a duration covers: more than a second at each rate tried.
const MOST_STEPS: u64 = 150;

/// At a fixed rate, a duration of n steps from a step (the time between its start and the start
/// of the step n on) calls back at the same step as `after(n)`, whole rates and a rational one,
/// the anchor moved off the birth of its track.
#[test]
fn after_duration_of_n_steps_equals_after_n() -> Outcome {
    let rates = [
        Rate::whole(60),
        Rate::whole(120),
        Rate::whole(144),
        Rate::new_const(24_000, 1_001),
    ];
    let mut steps_world = test_world()?;
    let mut duration_world = test_world()?;
    for rate in rates {
        let anchor = RateAnchor::at_birth(RATE).moved_to(TickIndex(MOVED_TO), rate);
        for from in FROM_ANCHOR {
            let tick = anchor.tick.0 + from;
            let start = tick_start(anchor, TickIndex(tick)).0;
            for n in 1..=MOST_STEPS {
                let span = tick_start(anchor, TickIndex(tick + n)).0 - start;
                ASKED_STEPS.store(n, Ordering::Relaxed);
                ASKED_NS.store(span, Ordering::Relaxed);
                track_step(&mut steps_world, on(anchor, tick))?;
                steps_world.run(&BY_STEPS)?;
                track_step(&mut duration_world, on(anchor, tick))?;
                duration_world.run(&BY_DURATION)?;
                let expected = Some(TickIndex(tick + n));
                assert_eq!(steps_world.next_deadline(GraphSlot::TESTS), expected);
                assert_eq!(
                    duration_world.next_deadline(GraphSlot::TESTS),
                    expected,
                    "{span} ns at {rate:?} from step {tick}"
                );
            }
        }
    }
    Ok(())
}

/// The instant `reads_its_start` read last.
static START_READ: AtomicU64 = AtomicU64::new(0);

/// Notes the instant its step starts at.
#[system(module = "track_step", always)]
fn reads_its_start(wake: WakeAt<'_>) {
    START_READ.store(wake.start().0, Ordering::Relaxed);
}

/// The instant a system called back reads is the start of its step, at a fixed step, the anchor
/// moved off the birth of its track, and at a variable one; 0 before any step. Fault to see
/// failing: the instant found by the anchor alone (at a variable step, none is left).
#[test]
fn a_system_called_back_reads_the_start_of_its_step() -> Outcome {
    let mut world = test_world()?;
    START_READ.store(u64::MAX, Ordering::Relaxed);
    world.run(&READS_ITS_START)?;
    assert_eq!(START_READ.load(Ordering::Relaxed), 0);
    let anchor = RateAnchor::at_birth(RATE).moved_to(TickIndex(MOVED_TO), Rate::whole(60));
    for variable_step in [false, true] {
        let time = StepTime {
            variable_step,
            ..on(anchor, MOVED_TO + PAST_WAKE)
        };
        track_step(&mut world, time)?;
        world.run(&READS_ITS_START)?;
        let start = tick_start(anchor, time.tick).0;
        assert!(start > 0);
        assert_eq!(START_READ.load(Ordering::Relaxed), start);
    }
    Ok(())
}

/// Half a second of simulated time.
const HALF_SECOND: u64 = NS_PER_SECOND / 2;

/// The steps `in_half_a_second` ran at, in the order of its runs.
static HALF_RUNS: Mutex<Vec<u64>> = Mutex::new(Vec::new());

/// At each run, notes its step and asks to be called back half a second on.
#[system(module = "track_step")]
fn in_half_a_second(mut wake: WakeAt<'_>) {
    HALF_RUNS.locked().push(wake.now().0);
    wake.after_duration(HALF_SECOND);
}

/// The rates of the tracks of the test of the instants: 60, 120 and 144 steps a second.
const RATES_HZ: [u32; 3] = [60, 120, 144];

/// A system that asks to be called back half a second on runs at the same instants of
/// simulated time at 60, 120 and 144 steps a second: from the step at 1 s, at 1.5 s and at
/// 2 s, at no step between, whatever the count of steps that makes.
#[test]
fn after_duration_is_the_same_instant_at_every_rate() -> Outcome {
    let mut instants = Vec::new();
    for hz in RATES_HZ {
        let anchor = RateAnchor::at_birth(Rate::whole(hz));
        let mut world = test_world()?;
        HALF_RUNS.locked().clear();
        // From the step that starts at 1 s, for one second of steps.
        let first = u64::from(hz);
        for tick in first..=2 * first {
            track_step(&mut world, on(anchor, tick))?;
            world.run(&IN_HALF_A_SECOND)?;
        }
        let ran: Vec<u64> = HALF_RUNS
            .locked()
            .iter()
            .map(|&tick| tick_start(anchor, TickIndex(tick)).0)
            .collect();
        instants.push(ran);
    }
    let expected = vec![
        NS_PER_SECOND,
        NS_PER_SECOND + HALF_SECOND,
        2 * NS_PER_SECOND,
    ];
    for ran in instants {
        assert_eq!(ran, expected);
    }
    Ok(())
}

/// The nominal rate of the track of the test of the variable step.
const NOMINAL_RATE: Rate = Rate::whole(60);

/// The variable step `tick` of a track of `NOMINAL_RATE`, which starts at `start_ns`: the
/// anchor of a variable step follows the end of each step.
fn variable_at(tick: u64, start_ns: u64) -> StepTime {
    StepTime {
        tick: TickIndex(tick),
        anchor: RateAnchor {
            tick: TickIndex(tick),
            instant: SimInstant(start_ns),
            rate: NOMINAL_RATE,
        },
        variable_step: true,
    }
}

/// The durations of the steps of a track of variable step, in milliseconds: shorter and longer
/// than the nominal step (16.7 ms at 60 a second).
const VARIABLE_STEPS_MS: [u64; 15] = [4, 30, 5, 40, 2, 3, 3, 3, 3, 3, 40, 50, 40, 40, 40];

/// The duration `variable_wait` asks for at each run: 50 ms of simulated time.
const VARIABLE_WAIT_NS: u64 = 50 * NS_PER_MS;

/// The steps `variable_wait` is expected to run at: its first, then the first step whose start
/// reaches the start of the step it asked at plus 50 ms (79 ms for 50, 136 ms for 129, 186 ms
/// for 186 exactly, 266 ms for 236), neither the one before nor a later one.
const VARIABLE_RUNS: [u64; 5] = [0, 4, 11, 12, 14];

/// The steps `variable_wait` ran at, in the order of its runs.
static VARIABLE_RUN_TICKS: Mutex<Vec<u64>> = Mutex::new(Vec::new());

/// At each run, notes its step and asks to be called back 50 ms of simulated time on.
#[system(module = "track_step")]
fn variable_wait(mut wake: WakeAt<'_>) {
    VARIABLE_RUN_TICKS.locked().push(wake.now().0);
    wake.after_duration(VARIABLE_WAIT_NS);
}

/// Under a variable step, a deadline in simulated time is kept as its instant: the system runs
/// at the first step whose start reaches it, though the steps are shorter, then longer, than
/// the nominal step, so that a count of nominal steps would call it back too early, then too
/// late. While it waits, the next deadline of its graph is the next step.
#[test]
fn after_duration_is_exact_in_variable_step() -> Outcome {
    let mut world = test_world()?;
    let mut start = 0_u64;
    for (tick, duration_ms) in (0_u64..).zip(VARIABLE_STEPS_MS) {
        track_step(&mut world, variable_at(tick, start))?;
        world.run(&VARIABLE_WAIT)?;
        assert_eq!(
            world.next_deadline(GraphSlot::TESTS),
            Some(TickIndex(tick + 1)),
            "at {tick}"
        );
        start += duration_ms * NS_PER_MS;
    }
    assert_eq!(*VARIABLE_RUN_TICKS.locked(), VARIABLE_RUNS);
    Ok(())
}

/// The duration of each step of the track of variable step of the test of the first of two
/// deadlines: 10 ms, under the nominal step.
const EVEN_STEP_MS: u64 = 10;

/// The steps that track plays.
const EVEN_STEPS: u64 = 10;

/// The steps a system asks for beside a duration that comes first: far past the track.
const FAR_STEPS: u32 = 600;

/// The duration that comes before the far step: the step that starts at 50 ms, step 5.
const NEAR_WAIT_NS: u64 = 50 * NS_PER_MS;

/// The steps a system asks for beside a duration that comes after them.
const NEAR_STEPS: u32 = 2;

/// The duration that comes after the near step: past the track.
const FAR_WAIT_NS: u64 = NS_PER_SECOND;

/// The steps `duration_first` and `step_first` ran at.
static DURATION_FIRST_RUNS: Mutex<Vec<u64>> = Mutex::new(Vec::new());
static STEP_FIRST_RUNS: Mutex<Vec<u64>> = Mutex::new(Vec::new());

/// At its first run, asks a far step, then a near duration.
#[system(module = "track_step")]
fn duration_first(mut wake: WakeAt<'_>) {
    DURATION_FIRST_RUNS.locked().push(wake.now().0);
    if wake.now() == TickIndex(0) {
        wake.after(FAR_STEPS);
        wake.after_duration(NEAR_WAIT_NS);
    }
}

/// At its first run, asks a far duration, then a near step.
#[system(module = "track_step")]
fn step_first(mut wake: WakeAt<'_>) {
    STEP_FIRST_RUNS.locked().push(wake.now().0);
    if wake.now() == TickIndex(0) {
        wake.after_duration(FAR_WAIT_NS);
        wake.after(NEAR_STEPS);
    }
}

/// Under a variable step, a system that asks a step and a duration in one run runs at the first
/// of the two that comes, whichever it asked first: the duration before the step, the step
/// before the duration.
#[test]
fn a_step_and_a_duration_wake_at_the_first_of_the_two() -> Outcome {
    let mut world = test_world()?;
    for tick in 0..=EVEN_STEPS {
        track_step(
            &mut world,
            variable_at(tick, tick * EVEN_STEP_MS * NS_PER_MS),
        )?;
        world.run(&DURATION_FIRST)?;
        world.run(&STEP_FIRST)?;
    }
    assert_eq!(*DURATION_FIRST_RUNS.locked(), [0, 5]);
    assert_eq!(*STEP_FIRST_RUNS.locked(), [0, u64::from(NEAR_STEPS)]);
    Ok(())
}

/// The variable steps the track plays before it turns to a fixed step.
const VARIABLE_BEFORE_FIXED: u64 = 3;

/// The fixed rate the track turns to: a step of 10 ms.
const FIXED_RATE: Rate = Rate::whole(100);

/// The duration `turned_wait` asks for: 100 ms, the start of step 10 of the fixed steps.
const TURNED_WAIT_NS: u64 = 100 * NS_PER_MS;

/// The step the duration falls on, once the step is fixed.
const TURNED_AT: u64 = 10;

/// The steps `turned_wait` ran at.
static TURNED_RUNS: Mutex<Vec<u64>> = Mutex::new(Vec::new());

/// Notes the step `wake` runs at in `runs`; at the first step, asks to wait `nanos` from it.
fn runs_then_waits(wake: &mut WakeAt<'_>, runs: &Mutex<Vec<u64>>, nanos: u64) {
    runs.locked().push(wake.now().0);
    if wake.now() == TickIndex(0) {
        wake.after_duration(nanos);
    }
}

/// At its first run, asks to be called back 100 ms of simulated time on.
#[system(module = "track_step")]
fn turned_wait(mut wake: WakeAt<'_>) {
    runs_then_waits(&mut wake, &TURNED_RUNS, TURNED_WAIT_NS);
}

/// A duration asked under a variable step is kept as its instant, and the next deadline of its
/// graph is the next step while the step is variable; at the first fixed step it turns into
/// the step it falls on, which the next deadline then gives exactly, and the system runs there.
#[test]
fn a_duration_set_under_a_variable_step_turns_into_a_step_when_the_step_is_fixed() -> Outcome {
    let mut world = test_world()?;
    // Steps of 10 ms either way; the fixed steps from an anchor at the first of them.
    let fixed = RateAnchor {
        tick: TickIndex(VARIABLE_BEFORE_FIXED),
        instant: SimInstant(VARIABLE_BEFORE_FIXED * EVEN_STEP_MS * NS_PER_MS),
        rate: FIXED_RATE,
    };
    for tick in 0..=TURNED_AT {
        let variable_step = tick < VARIABLE_BEFORE_FIXED;
        let time = if variable_step {
            variable_at(tick, tick * EVEN_STEP_MS * NS_PER_MS)
        } else {
            on(fixed, tick)
        };
        track_step(&mut world, time)?;
        let expected = if variable_step { tick + 1 } else { TURNED_AT };
        assert_eq!(
            world.next_deadline(GraphSlot::TESTS),
            (tick > 0).then_some(TickIndex(expected)),
            "at {tick}"
        );
        world.run(&TURNED_WAIT)?;
    }
    assert_eq!(*TURNED_RUNS.locked(), [0, TURNED_AT]);
    Ok(())
}

/// The fixed rate of the track of the test of a duration that crosses into a variable step: a
/// step of 10 ms.
const BEFORE_VARIABLE_RATE: Rate = Rate::whole(100);

/// The duration `crossing_wait` asks for at step 0: 500 ms.
const CROSSING_WAIT_NS: u64 = 500 * NS_PER_MS;

/// The step 500 ms falls on at the fixed rate.
const CROSSING_FIXED_STEP: u64 = 50;

/// The duration of each variable step from step 1, which starts at 10 ms: 40 ms, longer than
/// the fixed step.
const CROSSING_STEP_MS: u64 = 40;

/// The first variable step that starts at or after 500 ms: step 14, at 530 ms (step 13 starts
/// at 490 ms).
const CROSSING_AT: u64 = 14;

/// The steps `crossing_wait` ran at.
static CROSSING_RUNS: Mutex<Vec<u64>> = Mutex::new(Vec::new());

/// At its first run, asks to be called back 500 ms of simulated time on.
#[system(module = "track_step")]
fn crossing_wait(mut wake: WakeAt<'_>) {
    runs_then_waits(&mut wake, &CROSSING_RUNS, CROSSING_WAIT_NS);
}

/// A duration asked at a fixed step keeps its instant: when the step turns variable, with steps
/// longer than the fixed ones, the system runs at the first variable step that starts at or
/// after that instant, not at the step the instant fell on at the fixed rate, which comes much
/// later; while it waits, the next deadline of its graph is the next step.
#[test]
fn a_duration_set_under_a_fixed_step_is_kept_by_its_instant_when_the_step_turns_variable() -> Outcome
{
    let mut world = test_world()?;
    let fixed = RateAnchor::at_birth(BEFORE_VARIABLE_RATE);
    track_step(&mut world, on(fixed, 0))?;
    world.run(&CROSSING_WAIT)?;
    assert_eq!(
        world.next_deadline(GraphSlot::TESTS),
        Some(TickIndex(CROSSING_FIXED_STEP))
    );
    let mut start = tick_start(fixed, TickIndex(1)).0;
    for tick in 1..=CROSSING_AT + 1 {
        track_step(&mut world, variable_at(tick, start))?;
        // None once the system ran at its deadline and asked no other.
        assert_eq!(
            world.next_deadline(GraphSlot::TESTS),
            (tick <= CROSSING_AT).then_some(TickIndex(tick + 1)),
            "at {tick}"
        );
        world.run(&CROSSING_WAIT)?;
        start += CROSSING_STEP_MS * NS_PER_MS;
    }
    assert_eq!(*CROSSING_RUNS.locked(), [0, CROSSING_AT]);
    Ok(())
}

/// The duration `rate_wait` asks for at step 0: one second.
const RATE_WAIT_NS: u64 = NS_PER_SECOND;

/// The steps `rate_wait` ran at, in the order of its runs.
static RATE_RUNS: Mutex<Vec<u64>> = Mutex::new(Vec::new());

/// At its first run, asks to be called back one second of simulated time on.
#[system(module = "track_step")]
fn rate_wait(mut wake: WakeAt<'_>) {
    runs_then_waits(&mut wake, &RATE_RUNS, RATE_WAIT_NS);
}

/// A change of rate after a duration was asked: the rate before, the step the change takes
/// effect at (half a second in), the rate after, and the first step that starts at or after
/// one second under the new rate. A rate that rises (step 60, where one second fell at 60 a
/// second, comes too early at 120), one that falls (step 120, where it fell at 120 a second,
/// comes too late at 60), and one that does not divide the second (steps of 41.7 ms: step 42
/// starts at 1.0005 s, step 41 at 0.959 s).
const RATE_CHANGES: [(Rate, u64, Rate, u64); 3] = [
    (Rate::whole(60), 30, Rate::whole(120), 90),
    (Rate::whole(120), 60, Rate::whole(60), 90),
    (Rate::whole(60), 30, Rate::new_const(24_000, 1_001), 42),
];

/// A duration asked before a change of rate keeps its instant: the system runs at the first step
/// that starts at or after it under the new rate, whether the rate rose, fell, or does not
/// divide the second, and from the change on the next deadline of its graph is that step.
#[test]
fn a_duration_follows_a_change_of_rate() -> Outcome {
    for (before, change_at, after, expected) in RATE_CHANGES {
        let mut world = test_world()?;
        RATE_RUNS.locked().clear();
        let first = RateAnchor::at_birth(before);
        let moved = first.moved_to(TickIndex(change_at), after);
        for tick in 0..=expected + 1 {
            let anchor = if tick < change_at { first } else { moved };
            track_step(&mut world, on(anchor, tick))?;
            if (change_at..=expected).contains(&tick) {
                assert_eq!(
                    world.next_deadline(GraphSlot::TESTS),
                    Some(TickIndex(expected)),
                    "{before:?} to {after:?} at {tick}"
                );
            }
            world.run(&RATE_WAIT)?;
        }
        assert_eq!(
            *RATE_RUNS.locked(),
            [0, expected],
            "{before:?} to {after:?}"
        );
    }
    Ok(())
}

/// The first step that starts at or after 100 ms once the step is fixed at the nominal rate
/// from step 3, which starts at 30 ms: step 8, at 113.3 ms (step 7 starts at 96.7 ms).
const AFTER_FAILED_AT: u64 = 8;

/// The steps `failed_wait` ran at.
static FAILED_RUNS: Mutex<Vec<u64>> = Mutex::new(Vec::new());

/// The duration `failed_wait` asks for: 100 ms.
const FAILED_WAIT_NS: u64 = 100 * NS_PER_MS;

/// At its first run, asks to be called back 100 ms of simulated time on.
#[system(module = "track_step")]
fn failed_wait(mut wake: WakeAt<'_>) {
    runs_then_waits(&mut wake, &FAILED_RUNS, FAILED_WAIT_NS);
}

/// The first step that starts at or after 100 ms at the nominal rate from step 0, when the
/// track is fixed again at the anchor it had: step 6, at 100 ms exactly.
const FIXED_AGAIN_AT: u64 = 6;

/// Opens the step `time` of the track of `world`, then abandons it: a step whose run failed.
fn fail_step(world: &mut World, time: StepTime) -> Result<(), EcsError> {
    open_only(world, time)?;
    world.abandon_step();
    Ok(())
}

/// A variable step that fails, then a fixed step at the very anchor the track had before it,
/// in two cases: a duration asked under variable steps, the anchor of the fixed step the one of
/// the variable step that failed (its step, its instant, the nominal rate); and a duration
/// asked at a fixed step, the fixed step after the failure at the same anchor as before it.
/// The change of step mode alone turns the instant into the step it falls on, which the next
/// deadline of the graph gives, and the system runs there.
#[test]
fn a_fixed_step_after_a_failed_variable_step_turns_the_instants_into_steps() -> Outcome {
    let mut world = test_world()?;
    for tick in 0..VARIABLE_BEFORE_FIXED {
        track_step(
            &mut world,
            variable_at(tick, tick * EVEN_STEP_MS * NS_PER_MS),
        )?;
        world.run(&FAILED_WAIT)?;
    }
    let failed = variable_at(
        VARIABLE_BEFORE_FIXED,
        VARIABLE_BEFORE_FIXED * EVEN_STEP_MS * NS_PER_MS,
    );
    fail_step(&mut world, failed)?;
    for tick in VARIABLE_BEFORE_FIXED..=AFTER_FAILED_AT {
        track_step(&mut world, on(failed.anchor, tick))?;
        assert_eq!(
            world.next_deadline(GraphSlot::TESTS),
            Some(TickIndex(AFTER_FAILED_AT)),
            "at {tick}"
        );
        world.run(&FAILED_WAIT)?;
    }
    assert_eq!(*FAILED_RUNS.locked(), [0, AFTER_FAILED_AT]);

    let mut world = test_world()?;
    FAILED_RUNS.locked().clear();
    let fixed = RateAnchor::at_birth(NOMINAL_RATE);
    track_step(&mut world, on(fixed, 0))?;
    world.run(&FAILED_WAIT)?;
    fail_step(
        &mut world,
        variable_at(1, tick_start(fixed, TickIndex(1)).0),
    )?;
    for tick in 1..=FIXED_AGAIN_AT {
        track_step(&mut world, on(fixed, tick))?;
        assert_eq!(
            world.next_deadline(GraphSlot::TESTS),
            Some(TickIndex(FIXED_AGAIN_AT)),
            "fixed again, at {tick}"
        );
        world.run(&FAILED_WAIT)?;
    }
    assert_eq!(*FAILED_RUNS.locked(), [0, FIXED_AGAIN_AT]);
    Ok(())
}

/// The rate of the track when `returning_wait` asks one second: the second falls on step 120.
const RETURN_RATE_BEFORE: Rate = Rate::whole(120);

/// The step the rate falls to 60 a second at, half a second in, while the system is out of its
/// graph.
const RETURN_CHANGE_AT: u64 = 60;

/// The rate from that step on.
const RETURN_RATE_AFTER: Rate = Rate::whole(60);

/// The first step that starts at or after one second at the new rate: step 90.
const RETURN_AT: u64 = 90;

/// The steps `returning_wait` ran at.
static RETURN_RUNS: Mutex<Vec<u64>> = Mutex::new(Vec::new());

/// At its first run, asks to be called back one second of simulated time on.
#[system(module = "track_step")]
fn returning_wait(mut wake: WakeAt<'_>) {
    runs_then_waits(&mut wake, &RETURN_RUNS, NS_PER_SECOND);
}

/// A system whose duration is asked at 120 steps a second, its graph then prepared without it
/// while the rate falls to 60, then prepared with it again: its deadline, found again at the
/// preparation, is the step one second falls on at the new rate, not the one it fell on before.
#[test]
fn a_deadline_back_in_a_prepared_graph_follows_the_change_of_rate() -> Outcome {
    let mut world = test_world()?;
    let first = RateAnchor::at_birth(RETURN_RATE_BEFORE);
    let moved = first.moved_to(TickIndex(RETURN_CHANGE_AT), RETURN_RATE_AFTER);
    track_step(&mut world, on(first, 0))?;
    world.run(&RETURNING_WAIT)?;
    world.prepare_without_systems()?;
    for tick in 1..RETURN_CHANGE_AT {
        track_step(&mut world, on(first, tick))?;
    }
    for tick in RETURN_CHANGE_AT..=RETURN_AT + 1 {
        track_step(&mut world, on(moved, tick))?;
        // The test world prepares the graph again with every system it keeps.
        world.run(&RETURNING_WAIT)?;
        if tick < RETURN_AT {
            assert_eq!(
                world.next_deadline(GraphSlot::TESTS),
                Some(TickIndex(RETURN_AT)),
                "at {tick}"
            );
        }
    }
    assert_eq!(*RETURN_RUNS.locked(), [0, RETURN_AT]);
    Ok(())
}
