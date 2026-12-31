//! The speed probe against a bridled process and the measure of the ratio of the levels of
//! cores (docs/specs/P1-coeur-du-moteur/005-ordonnanceur-de-taches/008-ordonnanceur-ce-que-les-mesures-de-prep-ordonn.md §3.25 point 3), on clocks and speeds of a test: the
//! loop's length follows the resolution of the clock, a run stops at its cut, an injected
//! slowdown is seen, a launch already bridled is seen by the class of the main thread; the
//! ratio is measured with the probe's own loop, the interrupted loops left out first, cut in
//! as many groups as levels, one participant per core; absent, the probe is blocked, and a
//! ratio posed by the project unblocks it.

/// The values of the probe of the tests, the one table of the crate.
#[path = "../src/fixture/values/probe.rs"]
mod probe_values;

use core::cell::Cell;
use t3dd_base::test_support::allocations_of;

use t3dd_base::noise::{NOISE_IQRS, NoiseRule, ONE_STEP_FACTOR};
use t3dd_base::{MonotonicClock, NanoDuration, Nanos};
use t3dd_topology::{
    CpuTopology, HARDWARE_THREADS_NOT_TOLD, LevelDescription, LevelRatioAbsence, LevelRatioRule,
    ProbeBlocked, ProbeClock, ProbeLength, ProbeLengthRule, ProbeReference, ReadBack, ThreadClass,
    TopologyDescription, calibrate_probe_length, current_thread_class, level_ratio_participants,
    level_ratio_room, level_ratio_rule, main_thread_says_throttled, probe_threshold,
    read_level_ratio, release_factor_rule, run_probe_loop, throttle_factor_rule,
};

/// The rule of the length the scheduler declares, from the one table (`probe_values`): the
/// steps of the clock a run lasts, the bounds of the length, the runs a length.
const LENGTH_RULE: ProbeLengthRule = ProbeLengthRule {
    min_resolution_multiple: probe_values::MIN_RESOLUTION_MULTIPLE,
    least_iterations: probe_values::LEAST_ITERATIONS,
    most_iterations: probe_values::MOST_ITERATIONS,
    calibration_runs: probe_values::CALIBRATION_RUNS,
};

/// The rule of the noise at the defaults of its settings (DEC-103), which live in the
/// foundation.
const NOISE: NoiseRule = NoiseRule {
    iqrs: NOISE_IQRS,
    clock_steps: ONE_STEP_FACTOR,
};

/// The rule of the interrupted loops the scheduler declares, from the one table
/// (`probe_values`): the factor past the duration expected, the fewest durations kept.
const INTERRUPT_RULE: LevelRatioRule = LevelRatioRule {
    interrupt_factor: probe_values::LEVEL_INTERRUPT_FACTOR,
    least_durations: probe_values::LEVEL_LEAST_DURATIONS,
    noise: NOISE,
};

/// The margin of the factor the scheduler declares (`probe_values`).
const MARGIN: f64 = probe_values::FACTOR_MARGIN;

/// The step of the monotonic clock of the measuring machine, in nanoseconds: a clock of a
/// test reads in its steps.
const APPLE_TICK_NS: u64 = 41;

/// Picoseconds in a nanosecond.
const PS_PER_NS: u64 = 1_000;

/// A clock of a test: each iteration of the loop lasts `picos` picoseconds; readings fall
/// on steps of `resolution` nanoseconds, from a phase that moves at each run (two runs of
/// one length read one step apart, as on a real clock); one run in `interrupt_every` loses
/// its core for `interruption` nanoseconds.
#[derive(Clone)]
struct TestClock {
    picos: Cell<u64>,
    resolution: u64,
    phase: Cell<u64>,
    runs: Cell<u64>,
    interrupt_every: u64,
    interruption: u64,
}

impl TestClock {
    fn new(picos: u64, resolution: u64) -> Self {
        Self {
            picos: Cell::new(picos),
            resolution: resolution.max(1),
            phase: Cell::new(0),
            runs: Cell::new(0),
            interrupt_every: 0,
            interruption: 0,
        }
    }

    fn interrupted(mut self, every: u64, nanoseconds: u64) -> Self {
        self.interrupt_every = every;
        self.interruption = nanoseconds;
        self
    }
}

/// The iterations of a piece of a run of `iterations`, cut in the pieces of the build
/// (`task.throttle.probe_pieces`), rounded up as the loop rounds them.
fn piece_of(iterations: u32) -> u64 {
    u64::from(iterations)
        .div_ceil(u64::from(t3dd_topology::PROBE_PIECES))
        .max(1)
}

/// Whether the next run of `iterations` on `clock`, cut at `cut`, stops before its end: its
/// last reading before the end, after its last piece but one, is past the cut. The time a
/// clock reads only grows, so an earlier reading past the cut makes this one past it too.
/// Cut in one piece, a run reads the clock at its end only: it never stops before.
fn stops_before_its_end(clock: &TestClock, iterations: u32, cut: NanoDuration) -> bool {
    let piece = piece_of(iterations);
    let last = u64::from(iterations).saturating_sub(1) / piece * piece;
    let ahead = clock.clone();
    let started = ahead.read(0);
    last > 0 && ahead.read(last).saturating_since(started) > cut
}

/// Whether the build cuts a run in the pieces of the default or more: the runs of these
/// tests are slow enough to stop before their end then, so that the stop is tried there (the
/// unit test of the crate tries it in every build).
fn pieces_of_the_default_or_more() -> bool {
    u64::from(t3dd_topology::PROBE_PIECES) >= t3dd_topology::PROBE_PIECES_DEFAULT
}

impl ProbeClock for TestClock {
    fn read(&self, iterations_done: u64) -> Nanos {
        if iterations_done == 0 {
            self.runs.set(self.runs.get() + 1);
            // The phase moves by a third of a step at each run.
            self.phase
                .set((self.phase.get() + self.resolution / 3 + 1) % self.resolution);
        }
        let interrupted = self.interrupt_every > 0
            && self.runs.get().is_multiple_of(self.interrupt_every)
            && iterations_done > 0;
        let time = self.phase.get()
            + iterations_done * self.picos.get() / PS_PER_NS
            + if interrupted { self.interruption } else { 0 };
        Nanos(time - time % self.resolution)
    }
}

/// The calibrated length on `clock`.
fn calibrated(clock: &TestClock, resolution: u64) -> ProbeLength {
    match calibrate_probe_length(clock, NanoDuration(resolution), &LENGTH_RULE) {
        Ok(length) => length,
        Err(blocked) => panic!("blocked: {}", blocked.name()),
    }
}

#[test]
fn probe_length_follows_clock_resolution() {
    // One nanosecond an iteration; the clock steps 1 ns, then 100 ns (Windows), then
    // 100 µs (a browser).
    let fine = calibrated(&TestClock::new(PS_PER_NS, 1), 1);
    assert_eq!(fine.iterations, LENGTH_RULE.least_iterations);
    let windows = calibrated(&TestClock::new(PS_PER_NS, 100), 100);
    assert_eq!(windows.iterations, 16_384);
    assert!(
        windows.reference.0 >= 10_000 - 100,
        "{:?}",
        windows.reference
    );
    let browser = calibrate_probe_length(
        &TestClock::new(PS_PER_NS, 100_000),
        NanoDuration(100_000),
        &LENGTH_RULE,
    );
    assert_eq!(browser, Err(ProbeBlocked::ClockTooCoarse));
    assert_eq!(ProbeBlocked::ClockTooCoarse.name(), "clock_too_coarse");
    // A slower core needs fewer iterations for the same steps of the clock.
    let slow = calibrated(&TestClock::new(10 * PS_PER_NS, 100), 100);
    assert!(slow.iterations < windows.iterations);
}

/// A clock that steps by 100 ns and is said to step by 1 ns (a scheduler made by hand under
/// Windows): the length grows until its best run is read as something. Fault seen failing: the
/// length kept as soon as its median is long enough, its best run read as nothing — a reference
/// of 1 ns, from which the room of a measure of the levels came to gigabytes.
#[test]
fn a_length_whose_best_run_reads_as_nothing_is_not_kept() {
    const CLOCK_STEP_NS: u64 = 100;
    // The least length lasts less than a step of the clock: most runs read one, some none.
    let clock = TestClock::new(PS_PER_NS * 3 / 10, CLOCK_STEP_NS);
    let length = calibrated(&clock, 1);
    assert!(length.iterations > LENGTH_RULE.least_iterations);
    assert!(
        length.reference.0 >= CLOCK_STEP_NS,
        "{:?}",
        length.reference
    );
}

/// `task.throttle.calibration_runs`: the runs of each length tried. One run in three loses
/// its core: five runs a length never let an interruption be the median, one run does, and
/// the length then stops short.
#[test]
fn the_runs_of_a_length_keep_an_interruption_from_deciding() {
    let interrupted = || TestClock::new(PS_PER_NS, 100).interrupted(3, 100_000);
    let five = calibrated(&interrupted(), 100);
    assert_eq!(five.iterations, 16_384);
    let one = ProbeLengthRule {
        calibration_runs: 1,
        ..LENGTH_RULE
    };
    let Ok(short) = calibrate_probe_length(&interrupted(), NanoDuration(100), &one) else {
        panic!("one run a length is calibrated");
    };
    assert_eq!(short.iterations, 1_024);
    // No run asked: nothing is measured, the probe is blocked.
    let none = ProbeLengthRule {
        calibration_runs: 0,
        ..LENGTH_RULE
    };
    assert_eq!(
        calibrate_probe_length(&interrupted(), NanoDuration(100), &none),
        Err(ProbeBlocked::ClockTooCoarse)
    );
}

#[test]
fn probe_loop_stops_at_threshold() {
    let fast = TestClock::new(PS_PER_NS, 1);
    let rule = ProbeLengthRule {
        least_iterations: 16_384,
        ..LENGTH_RULE
    };
    let length = match calibrate_probe_length(&fast, NanoDuration(1), &rule) {
        Ok(length) => length,
        Err(blocked) => panic!("{}", blocked.name()),
    };
    let reference = ProbeReference::new(length);
    let factor = 1.7;
    let cut = reference.cut(factor);
    // Three times slower: the run stops at its cut, within one piece of it, before its end
    // when a reading between two pieces is past the cut.
    let slow = TestClock::new(3 * PS_PER_NS, 1);
    let stops = stops_before_its_end(&slow, length.iterations, cut);
    assert!(stops || !pieces_of_the_default_or_more());
    let run = run_probe_loop(length.iterations, &slow, Some(cut));
    assert_eq!(run.is_whole(), !stops, "{run:?}");
    assert!(run.duration > cut);
    let piece = piece_of(length.iterations) * 3;
    assert!(
        run.duration.0 <= cut.0 + piece,
        "{run:?} past {cut:?} by more than a piece"
    );
    // Without a cut, or under it, the run is whole.
    assert!(run_probe_loop(length.iterations, &slow, None).is_whole());
    assert!(run_probe_loop(length.iterations, &fast, Some(cut)).is_whole());
}

#[test]
fn throttle_probe_detects_injected_slowdown() {
    let clock = TestClock::new(PS_PER_NS, APPLE_TICK_NS);
    let length = calibrated(&clock, APPLE_TICK_NS);
    let mut reference = ProbeReference::new(length);
    // The ratio of the levels, as measured or posed: a sound thread on the slowest core
    // runs at it, never past the factor.
    let ratio = 1.36;
    let factor = match probe_threshold(throttle_factor_rule(Some(ratio), MARGIN)) {
        Ok(factor) => factor,
        Err(blocked) => panic!("{}", blocked.name()),
    };
    assert!(factor > ratio);
    let cut = reference.cut(factor);
    for picos in [PS_PER_NS, PS_PER_NS * 136 / 100] {
        clock.picos.set(picos);
        let run = run_probe_loop(length.iterations, &clock, Some(cut));
        let verdict = reference.judge(&run, factor);
        assert!(
            !verdict.slower_than_factor,
            "a sound core taken for a bridled one: {verdict:?}"
        );
    }
    // A slowdown of two, injected: seen, and the run stopped at its cut, before its end when
    // a reading between two pieces is past it.
    clock.picos.set(2 * PS_PER_NS);
    let best = reference.best();
    let stops = stops_before_its_end(&clock, length.iterations, cut);
    assert!(stops || !pieces_of_the_default_or_more());
    let run = run_probe_loop(length.iterations, &clock, Some(cut));
    assert_eq!(run.is_whole(), !stops, "{run:?}");
    assert!(run.duration > cut);
    let verdict = reference.judge(&run, factor);
    assert!(
        verdict.slower_than_factor && verdict.ratio > factor,
        "{verdict:?}"
    );
    // The reference never goes back up; a faster whole run lowers it.
    assert_eq!(reference.best(), best);
    clock.picos.set(PS_PER_NS / 2);
    let faster = run_probe_loop(length.iterations, &clock, None);
    let _ = reference.judge(&faster, factor);
    assert!(reference.best() < best);
    // The threshold of return lies between 1 and the factor.
    let release = release_factor_rule(Some(factor)).unwrap_or(f64::INFINITY);
    assert!(release > 1.0 && release < factor);
}

/// A run the clock reads as nothing is never the reference: the best seen stays, and a run as
/// long as it is not judged slow. Fault seen failing: the run kept as a best of 1 ns, against
/// which every later run is slower than any factor.
#[test]
fn a_run_read_as_nothing_is_never_the_reference() {
    const CLOCK_STEP_NS: u64 = 100;
    let clock = TestClock::new(PS_PER_NS, CLOCK_STEP_NS);
    let length = calibrated(&clock, CLOCK_STEP_NS);
    let mut reference = ProbeReference::new(length);
    let factor = 1.7;
    // The clock does not move during the run.
    clock.picos.set(0);
    let nothing = run_probe_loop(length.iterations, &clock, None);
    assert_eq!(nothing.duration, NanoDuration(0));
    assert!(!reference.judge(&nothing, factor).slower_than_factor);
    assert_eq!(reference.best(), length.reference);
    clock.picos.set(PS_PER_NS);
    let sound = run_probe_loop(length.iterations, &clock, None);
    let verdict = reference.judge(&sound, factor);
    assert!(!verdict.slower_than_factor, "{verdict:?}");
}

#[test]
fn throttled_from_start_seen_by_main_thread_class() {
    // Launched under a cap of class, the main thread reads `utility`: bridled from start. Read on
    // the Apple systems only
    // (`docs/specs/P1-coeur-du-moteur/005-ordonnanceur-de-taches/008-ordonnanceur-ce-que-les-mesures-de-prep-ordonn.md`
    // §3.25): elsewhere no sign.
    if !cfg!(target_vendor = "apple") {
        assert_eq!(
            main_thread_says_throttled(ReadBack::Exact(ThreadClass::Economy)),
            None
        );
        // Read back under Android (niceness), not readable elsewhere.
        assert_eq!(
            current_thread_class() == ReadBack::NotReadable,
            !cfg!(target_os = "android")
        );
        return;
    }
    assert_eq!(
        main_thread_says_throttled(ReadBack::Exact(ThreadClass::Economy)),
        Some(true)
    );
    assert_eq!(
        main_thread_says_throttled(ReadBack::Exact(ThreadClass::Idle)),
        Some(true)
    );
    assert_eq!(
        main_thread_says_throttled(ReadBack::Differs(ThreadClass::Standard)),
        Some(true)
    );
    // Read as the system gives it, interactive: nothing to see.
    assert_eq!(
        main_thread_says_throttled(ReadBack::Exact(ThreadClass::Critical)),
        Some(false)
    );
    assert_eq!(
        main_thread_says_throttled(ReadBack::Exact(ThreadClass::FixedRealtime)),
        Some(false)
    );
    // Where no class is read back, the sign is missing: a limit, said.
    assert_eq!(main_thread_says_throttled(ReadBack::NotReadable), None);
    // Read back under the Apple systems (quality of service) and Android (niceness).
    if cfg!(any(target_vendor = "apple", target_os = "android")) {
        assert_ne!(current_thread_class(), ReadBack::NotReadable);
    } else {
        assert_eq!(current_thread_class(), ReadBack::NotReadable);
    }
}

/// The duration of the saturated measure (`task.throttle.level_calibration_ms`, from the one
/// table).
const CALIBRATION: NanoDuration =
    NanoDuration(probe_values::LEVEL_CALIBRATION_MS as u64 * t3dd_base::NS_PER_MS);

/// Every participant plays the probe's loop on its own clock until the deadline of the
/// measure, keeping its durations in a room reserved before the start.
fn saturated(clocks: &[TestClock], length: ProbeLength) -> Vec<Vec<NanoDuration>> {
    let room = level_ratio_room(
        INTERRUPT_RULE.least_durations,
        CALIBRATION,
        length.reference,
    );
    clocks
        .iter()
        .map(|clock| {
            let mut kept = Vec::with_capacity(usize::try_from(room).unwrap_or(0));
            let mut elapsed = 0;
            while elapsed < CALIBRATION.0 {
                let run = run_probe_loop(length.iterations, clock, None);
                elapsed += run.duration.0.max(1);
                if u64::try_from(kept.len()).unwrap_or(u64::MAX) < room {
                    kept.push(run.duration);
                }
            }
            kept
        })
        .collect()
}

/// A machine of two levels whose capacity the system does not give, as macOS.
fn names_only() -> CpuTopology {
    match CpuTopology::given_levels(&[("performance", 8), ("efficiency", 4)]) {
        Ok(topology) => topology,
        Err(error) => panic!("{error}"),
    }
}

#[test]
fn level_ratio_measured_with_probe_loop() {
    // Ten nanoseconds an iteration on the fast cores, 13.6 on the slow ones; the clock of
    // the measuring machine; one loop in 97 interrupted for 2 ms.
    let fast = || TestClock::new(10 * PS_PER_NS, APPLE_TICK_NS).interrupted(97, 2_000_000);
    let slow = || TestClock::new(13_600, APPLE_TICK_NS).interrupted(97, 2_000_000);
    let length = calibrated(&fast(), APPLE_TICK_NS);
    let topology = names_only();
    let participants = level_ratio_participants(&topology);
    assert_eq!((participants.count, participants.per_core), (12, true));
    let clocks: Vec<TestClock> = (0..12)
        .map(|at| if at < 8 { fast() } else { slow() })
        .collect();
    let mut durations = saturated(&clocks, length);
    let levels = topology.levels_in_use();
    let reading = read_level_ratio(
        &mut durations,
        levels,
        NanoDuration(APPLE_TICK_NS),
        &INTERRUPT_RULE,
    );
    let Some(ratio) = reading.ratio else {
        panic!("not measured: {:?}", reading.absent);
    };
    assert!((ratio - 1.36).abs() < 0.02, "{ratio}");
    assert!(reading.loops_interrupted > 0);
    assert_eq!(reading.groups, 2);
    // The fact measured gives the factor: the probe runs.
    let level_ratio = level_ratio_rule(&topology, Some(ratio));
    assert_eq!(level_ratio, Some(ratio));
    let factor = probe_threshold(throttle_factor_rule(level_ratio, MARGIN));
    assert!(factor.is_ok_and(|factor| factor > ratio));
}

#[test]
fn probe_blocked_when_level_ratio_unmeasured() {
    // Every participant on cores of one speed: the groups do not part, the fact is absent.
    let clock = || TestClock::new(10 * PS_PER_NS, APPLE_TICK_NS);
    let length = calibrated(&clock(), APPLE_TICK_NS);
    let clocks: Vec<TestClock> = (0..12).map(|_| clock()).collect();
    let mut durations = saturated(&clocks, length);
    let reading = read_level_ratio(
        &mut durations,
        2,
        NanoDuration(APPLE_TICK_NS),
        &INTERRUPT_RULE,
    );
    assert_eq!(reading.ratio, None);
    assert!(
        reading.absent.contains(&LevelRatioAbsence::GroupsNotParted),
        "{:?}",
        reading.absent
    );
    // No fact, no ratio, no factor: the probe is blocked, and says why.
    let topology = names_only();
    let level_ratio = level_ratio_rule(&topology, reading.ratio);
    assert_eq!(level_ratio, None);
    let blocked = probe_threshold(throttle_factor_rule(level_ratio, MARGIN));
    assert_eq!(blocked, Err(ProbeBlocked::LevelRatioUnmeasured));
    assert_eq!(
        ProbeBlocked::LevelRatioUnmeasured.name(),
        "level_ratio_unmeasured"
    );
    // A ratio posed by the project unblocks it.
    let posed = Some(1.36);
    assert!(probe_threshold(throttle_factor_rule(posed, MARGIN)).is_ok());
    // Where the system gives the capacities, or on one level, nothing is measured.
    let mut given = TopologyDescription::of_levels(
        vec![
            LevelDescription::cores("big", 4).with_capacity(1024.0),
            LevelDescription::cores("little", 4).with_capacity(512.0),
        ],
        64,
        4096,
    );
    let Ok(capacities) = CpuTopology::from_description(&given) else {
        panic!("a machine");
    };
    assert_eq!(level_ratio_rule(&capacities, None), Some(2.0));
    given.levels.truncate(1);
    let Ok(one) = CpuTopology::from_description(&given) else {
        panic!("a machine");
    };
    assert_eq!(level_ratio_rule(&one, None), Some(1.0));
}

/// Durations of `count` loops around `nanoseconds`, spread over a few steps.
fn around(nanoseconds: u64, count: u64) -> Vec<NanoDuration> {
    (0..count)
        .map(|at| NanoDuration(nanoseconds + (at % 5) * 3))
        .collect()
}

#[test]
fn the_ratio_reads_only_the_levels_in_use() {
    // A hybrid machine of capacities given, the game kept to its large cores (`taskset`):
    // the slow level is never met, the ratio is 1 and a slowdown of two is seen.
    let mut description = TopologyDescription::of_levels(
        vec![
            LevelDescription::cores("performance", 8)
                .with_threads(2)
                .with_capacity(1.0),
            LevelDescription::cores("efficiency", 16).with_capacity(0.4),
        ],
        64,
        4096,
    );
    description.allowed = Some(t3dd_topology::UnitSet::range(0, 16));
    let Ok(large_only) = CpuTopology::from_description(&description) else {
        panic!("a machine");
    };
    assert_eq!(large_only.levels_in_use(), 1);
    assert_eq!(level_ratio_rule(&large_only, None), Some(1.0));
    let factor = throttle_factor_rule(level_ratio_rule(&large_only, None), MARGIN);
    assert!(factor.is_some_and(|factor| factor < 2.0), "{factor:?}");
    // Three levels, the slowest closed: the ratio of the two in use.
    let mut three = TopologyDescription::of_levels(
        vec![
            LevelDescription::cores("prime", 1).with_capacity(1.0),
            LevelDescription::cores("mid", 3).with_capacity(0.8),
            LevelDescription::cores("little", 4).with_capacity(0.4),
        ],
        64,
        4096,
    );
    three.allowed = Some(t3dd_topology::UnitSet::range(0, 4));
    let Ok(two_in_use) = CpuTopology::from_description(&three) else {
        panic!("a machine");
    };
    let ratio = level_ratio_rule(&two_in_use, None).unwrap_or(0.0);
    assert!((ratio - 1.25).abs() < 1e-6, "{ratio}");
}

#[test]
fn level_ratio_drops_interrupted_loops() {
    // Eight fast participants at 1 000 ns, four slow at 1 360; a tenth of every list
    // interrupted at 2 ms.
    let interrupted_each = 20;
    let mut by_participant: Vec<Vec<NanoDuration>> = (0..12)
        .map(|at| {
            let mut durations = around(if at < 8 { 1_000 } else { 1_360 }, 200);
            durations.extend(around(2_000_000, interrupted_each));
            durations
        })
        .collect();
    let mut kept_all = by_participant.clone();
    let mut blind_to = by_participant.clone();
    // `task.noise.iqrs`: a rule of the noise wide enough tells no group from the other.
    let blind = LevelRatioRule {
        noise: NoiseRule { iqrs: 1e6, ..NOISE },
        ..INTERRUPT_RULE
    };
    let unparted = read_level_ratio(&mut blind_to, 2, NanoDuration(1), &blind);
    assert_eq!(unparted.ratio, None);
    assert_eq!(unparted.absent, [LevelRatioAbsence::GroupsNotParted]);
    let reading = read_level_ratio(&mut by_participant, 2, NanoDuration(1), &INTERRUPT_RULE);
    assert_eq!(reading.loops_interrupted, 12 * interrupted_each);
    let Some(ratio) = reading.ratio else {
        panic!("{:?}", reading.absent);
    };
    assert!((ratio - 1.36).abs() < 0.01, "{ratio}");
    // Without the removal, the interruptions would take the slow group.
    let keep_everything = LevelRatioRule {
        interrupt_factor: 1e6,
        ..INTERRUPT_RULE
    };
    let trapped = read_level_ratio(&mut kept_all, 2, NanoDuration(1), &keep_everything);
    assert_eq!(trapped.loops_interrupted, 0);
    assert!(
        trapped.ratio.is_some_and(|wrong| wrong > 100.0),
        "{trapped:?}"
    );
}

#[test]
fn level_ratio_absent_without_participant_at_least_durations() {
    // Every participant kept fewer than the least: no duration expected, no ratio.
    let mut short: Vec<Vec<NanoDuration>> = (0..12)
        .map(|at| around(if at < 8 { 1_000 } else { 1_360 }, 10))
        .collect();
    let reading = read_level_ratio(&mut short, 2, NanoDuration(1), &INTERRUPT_RULE);
    assert_eq!(reading.ratio, None);
    assert_eq!(
        reading.absent,
        [LevelRatioAbsence::NoParticipantAtLeastDurations]
    );
    assert_eq!(
        LevelRatioAbsence::NoParticipantAtLeastDurations.name(),
        "no_participant_at_least_durations"
    );
    // A participant that lost its core and kept two long durations does not set the limit
    // for the others: theirs come back as they are.
    let mut mixed: Vec<Vec<NanoDuration>> = (0..12)
        .map(|at| around(if at < 8 { 1_000 } else { 1_360 }, 100))
        .collect();
    mixed.push(around(5_000_000, 2));
    let reading = read_level_ratio(&mut mixed, 2, NanoDuration(1), &INTERRUPT_RULE);
    assert_eq!(reading.loops_interrupted, 2);
    assert!(
        reading
            .ratio
            .is_some_and(|ratio| (ratio - 1.36).abs() < 0.01),
        "{reading:?}"
    );
    // A participant without any duration: the participants do not cover the cores.
    let mut uncovered: Vec<Vec<NanoDuration>> = (0..12)
        .map(|at| around(if at < 8 { 1_000 } else { 1_360 }, 100))
        .collect();
    uncovered.push(Vec::new());
    let reading = read_level_ratio(&mut uncovered, 2, NanoDuration(1), &INTERRUPT_RULE);
    assert_eq!(reading.ratio, None);
    assert_eq!(reading.absent, [LevelRatioAbsence::ParticipantsNotCovering]);
}

#[test]
fn level_ratio_cut_in_as_many_groups_as_levels() {
    // A phone of three levels: 1 000, 1 500 and 3 000 ns a loop.
    let three = || -> Vec<Vec<NanoDuration>> {
        (0..12)
            .map(|at| {
                let nanoseconds = match at {
                    0..4 => 1_000,
                    4..8 => 1_500,
                    _ => 3_000,
                };
                around(nanoseconds, 200)
            })
            .collect()
    };
    let reading = read_level_ratio(&mut three(), 3, NanoDuration(1), &INTERRUPT_RULE);
    assert_eq!(reading.groups, 3);
    let Some(ratio) = reading.ratio else {
        panic!("{:?}", reading.absent);
    };
    assert!((ratio - 3.0).abs() < 0.02, "{ratio}");
    // Cut in two, the middle level joins one side and the ratio is read wrong: the reason
    // the cut follows the levels read.
    let two = read_level_ratio(&mut three(), 2, NanoDuration(1), &INTERRUPT_RULE);
    assert_eq!(two.groups, 2);
    assert!(
        two.ratio.is_some_and(|wrong| (wrong - 3.0).abs() > 0.2),
        "{two:?}"
    );
}

#[test]
fn level_ratio_one_participant_per_core() {
    // Eight fast cores of two threads and sixteen slow ones of one.
    let mut description = TopologyDescription::of_levels(
        vec![
            LevelDescription::cores("performance", 8).with_threads(2),
            LevelDescription::cores("efficiency", 16),
        ],
        64,
        4096,
    );
    let Ok(topology) = CpuTopology::from_description(&description) else {
        panic!("a machine");
    };
    let participants = level_ratio_participants(&topology);
    assert_eq!((participants.count, participants.per_core), (24, true));
    // Where cores and threads are not told apart: one per logical processor, and said.
    description.hardware_threads_told = false;
    let Ok(untold) = CpuTopology::from_description(&description) else {
        panic!("a machine");
    };
    let participants = level_ratio_participants(&untold);
    assert_eq!((participants.count, participants.per_core), (32, false));
    assert_eq!(
        HARDWARE_THREADS_NOT_TOLD,
        "level_ratio_hardware_threads_not_told"
    );
}

#[test]
fn the_probe_allocates_nothing() {
    let clock = MonotonicClock::start();
    let mut reference = ProbeReference::new(ProbeLength {
        iterations: 4_096,
        reference: NanoDuration(1),
    });
    let cut = reference.cut(1.7);
    let counted = allocations_of!(|| {
        for _ in 0..100 {
            let run = run_probe_loop(4_096, &clock, Some(cut));
            let _ = reference.judge(&run, 1.7);
        }
    });
    assert_eq!(counted, 0);
}
