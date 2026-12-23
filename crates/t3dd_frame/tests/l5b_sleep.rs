//! A track sleeps until the deadlines of its systems, in every mode of its clock
//! (`docs/specs/P1-coeur-du-moteur/002-boucle-d-image/005-scene-immobile-et-latence.md` §3.10, §12; amendment 13 points 92 and 94): a system called back
//! (`WakeAt`) no longer keeps its track awake, the track sleeps until the earliest deadline and
//! plays that step on time; two deadlines at one step run in the order of the graph, whatever
//! the order they were asked in; a deadline in simulated time is the same instant at every
//! rate; sleeping changes nothing a track that never sleeps would not have, which
//! `frame.idle.verify` confirms over ten thousand steps, and names the system that wrote when a
//! step it would have skipped wrote. The jump in `lockstep`, under an external source and at a
//! variable step keeps the game of an asleep track the same as an awake one's. Real systems,
//! cycles led by hand at instants given.

#[expect(
    dead_code,
    reason = "the helpers of the tests of the conductor, shared whole: this program uses the scheduler, the conductor, the worlds and the stages of their tests"
)]
mod l2_common;

#[path = "l3_cases/commands.rs"]
#[expect(
    dead_code,
    reason = "the commands of the tests of the step, shared whole for the settings the tracks of the step are given"
)]
mod commands;

#[path = "l3_cases/trial.rs"]
#[expect(
    dead_code,
    reason = "the tracks and the settings of the tests of the step, shared whole: this program uses its own systems"
)]
mod trial;

use core::sync::atomic::{AtomicBool, Ordering};
use std::sync::Arc;

use t3dd_base::{NanoDuration, Nanos, Rate, TickIndex, TrackId};
use t3dd_ecs::{
    EcsError, Resource, ResourceRead, ResourceSet, ResourceWrite, TypeRegistry, WakeAt, World,
    system,
};
use t3dd_frame::clock::{ClockMode, SimClock, StepMode, TrackClock};
use t3dd_frame::conductor::{
    FrameSettings, LotChoice, MAIN_OUTPUT, OutputRedraw, TrackClockSettings, TrackGraphs, TrackHook,
};
use t3dd_frame::settings::FrameIdleSettings;
use t3dd_frame::step::{STEP_RESOURCES, StepSystem, StepTemplate, StepVariant};
use t3dd_frame::track::TrackState;
use t3dd_reflect::Reflect;
use t3dd_settings::SettingValue;
use t3dd_tasks::{GraphSlot, ModulePresence};

use l2_common::facts::test_rules;
use l2_common::journal::{journal_holds, journal_holds_after};
use l2_common::source::lockstep;
use l2_common::{ImageProbe, Rig, spec, wait_for, within, world_of};
use trial::{TestSettings, add_track_in, bound_step, idle};

/// The record of the systems called back: the step of the last call, and the calls.
#[derive(Clone, Copy, PartialEq, Eq, Debug, Default, Reflect, Resource)]
#[reflect(name = "sleep_b.called")]
struct Called {
    at: u64,
    runs: u64,
}

/// The order two systems called back at one step ran in, one digit each.
#[derive(Clone, Copy, PartialEq, Eq, Debug, Default, Reflect, Resource)]
#[reflect(name = "sleep_b.order")]
struct Order {
    digits: u64,
}

/// Which of the two systems asks for its deadline later, through a step between: 1 or 2.
#[derive(Clone, Copy, PartialEq, Eq, Debug, Default, Reflect, Resource)]
#[reflect(name = "sleep_b.late")]
struct Late {
    system: u64,
}

/// A value changed from outside the systems, which a system copies.
#[derive(Clone, Copy, PartialEq, Eq, Debug, Default, Reflect, Resource)]
#[reflect(name = "sleep_b.source")]
struct Source {
    value: u64,
}

/// The copy of `Source`.
#[derive(Clone, Copy, PartialEq, Eq, Debug, Default, Reflect, Resource)]
#[reflect(name = "sleep_b.mirrored")]
struct Mirrored {
    value: u64,
}

/// The resources of the tests.
static SLEEP_B_RESOURCES: ResourceSet = ResourceSet {
    module: "sleep_b",
    resources: &[
        Called::DECL,
        Order::DECL,
        Late::DECL,
        Source::DECL,
        Mirrored::DECL,
    ],
    events: &[],
};

/// The step a system asks to be called back at, in `wake_at_wakes_on_tick`.
const CALLED_AT: u64 = 37;

/// The step the late system asks again from, in `equal_wake_at_order_is_fixed`.
const ASKED_AGAIN_AT: u64 = 9;

/// The step both systems are called back at, in `equal_wake_at_order_is_fixed`.
const BOTH_AT: u64 = 25;

/// The simulated time after which a system asks to be called back: not a whole number of steps
/// at any of the rates of the test.
const CALLED_AFTER_NS: u64 = 510_000_000;

/// The rates of `wake_after_duration_is_cadence_independent`, and the step each calls back at:
/// the first whose start is at or after `CALLED_AFTER_NS`.
const RATES: [(u32, u64); 3] = [(60, 31), (120, 62), (144, 74)];

/// The steps between two calls of the pulse, in `skipped_ticks_change_nothing`.
const PULSE_PERIOD: u64 = 97;

/// The pulses counted in `deadline_sleep_allocates_nothing`.
const COUNTED_PULSES: u64 = 20;

/// The steps played before the pause, in `a_resume_ends_the_skip_verify_watches`.
const RESUME_STEPS: u64 = 6;

/// The value changed during the pause, in `a_resume_ends_the_skip_verify_watches`.
const RESUMED_VALUE: u64 = 11;

/// The steps of `skipped_ticks_change_nothing`.
const PULSE_STEPS: u64 = 10_000;

/// The steps per image in lockstep.
const SUBSTEPS: u32 = 2;

/// The images per second of the output a track in lockstep follows.
const IMAGES_HZ: u32 = 60;

/// The turns of images played before an asleep track in lockstep is woken.
const TURNS_ASLEEP: usize = 12;

/// The turns played after it is woken.
const TURNS_AWAKE: usize = 4;

/// The beats of a source, one per cycle, before an asleep track under it is woken.
const BEATS_ASLEEP: u64 = 40;

/// The nanoseconds of an image of the output, at `IMAGES_HZ`.
const IMAGE_NS: u64 = 1_000_000_000 / IMAGES_HZ as u64;

/// The cycles of a variable step.
const VARIABLE_CYCLES: u64 = 20;

/// The texts `frame.idle.verify` says of a step of `skipped_ticks_change_nothing` that wrote:
/// the pulse named, or no system. The test of the naming, in the same program, names another
/// system.
const VERIFY_SAID: [&str; 2] = ["the system sleep_b.pulse wrote", "no system wrote there"];

/// The value written by hand in `verify_at_a_variable_step_says_nothing_false`.
const VARIABLE_VALUE: u64 = 13;

/// The value of the source `stumbling_counter` panics at.
const PANIC_VALUE: u64 = 17;

/// Reads a value nothing changes and writes nothing: it runs once, then on a change.
#[system(module = "sleep_b")]
fn quiet_reader(mirrored: ResourceRead<'_, Mirrored>) {
    let _ = mirrored.value;
}

/// Declared to run at each step, and counts its runs: it keeps its track awake, and its steps
/// change something, which the output shows.
#[system(module = "sleep_b", always)]
fn counter(mut called: ResourceWrite<'_, Called>) {
    called.runs += 1;
}

/// Asks at its first run to be called back at `CALLED_AT`; notes its first call.
#[system(module = "sleep_b")]
fn called_at_a_step(mut called: ResourceWrite<'_, Called>, mut wake: WakeAt<'_>) {
    let now = wake.now().0;
    if now == 0 {
        wake.at(TickIndex(CALLED_AT));
    } else if called.runs == 0 {
        called.at = now;
        called.runs = 1;
    }
}

/// Asks at its first run to be called back `CALLED_AFTER_NS` of simulated time later; notes its
/// first call.
#[system(module = "sleep_b")]
fn called_after_a_time(mut called: ResourceWrite<'_, Called>, mut wake: WakeAt<'_>) {
    let now = wake.now().0;
    if now == 0 {
        wake.after_duration(CALLED_AFTER_NS);
    } else if called.runs == 0 {
        called.at = now;
        called.runs = 1;
    }
}

/// Called back every `PULSE_PERIOD` steps, and counts its calls.
#[system(module = "sleep_b")]
fn pulse(mut called: ResourceWrite<'_, Called>, mut wake: WakeAt<'_>) {
    let now = wake.now().0;
    if now % PULSE_PERIOD == 0 && (now == 0 || called.at != now) {
        if now > 0 {
            called.at = now;
            called.runs += 1;
        }
        wake.at(TickIndex(now + PULSE_PERIOD));
    }
}

/// What the system `system` of `equal_wake_at_order_is_fixed` does: it asks for `BOTH_AT`, at
/// once or through `ASKED_AGAIN_AT` when it is the late one, and writes its digit at `BOTH_AT`.
fn ask_both(system: u64, late: &Late, order: &mut ResourceWrite<'_, Order>, wake: &mut WakeAt<'_>) {
    let now = wake.now().0;
    match now {
        0 if late.system == system => wake.at(TickIndex(ASKED_AGAIN_AT)),
        0 => wake.at(TickIndex(BOTH_AT)),
        ASKED_AGAIN_AT if late.system == system => wake.at(TickIndex(BOTH_AT)),
        BOTH_AT => order.digits = order.digits * 10 + system,
        _ => {}
    }
}

/// The first of the two systems called back at one step, without a constraint of order.
#[system(module = "sleep_b")]
fn asker_one(
    late: ResourceRead<'_, Late>,
    mut order: ResourceWrite<'_, Order>,
    mut wake: WakeAt<'_>,
) {
    ask_both(1, &late, &mut order, &mut wake);
}

/// The second of the two systems called back at one step.
#[system(module = "sleep_b")]
fn asker_two(
    late: ResourceRead<'_, Late>,
    mut order: ResourceWrite<'_, Order>,
    mut wake: WakeAt<'_>,
) {
    ask_both(2, &late, &mut order, &mut wake);
}

/// Copies the source when it differs: it writes only when something outside the systems changed
/// the source.
#[system(module = "sleep_b")]
fn mirror(source: ResourceRead<'_, Source>, mut mirrored: ResourceWrite<'_, Mirrored>) {
    if mirrored.value != source.value {
        mirrored.value = source.value;
    }
}

/// Copies the source as `mirror` does, under its own name: the test of the resume looks for its
/// name in the journal, which the test of the naming, in the same program, never writes.
#[system(module = "sleep_b")]
fn resumed_mirror(source: ResourceRead<'_, Source>, mut mirrored: ResourceWrite<'_, Mirrored>) {
    if mirrored.value != source.value {
        mirrored.value = source.value;
    }
}

/// Counts its runs: the one of its first step, then one per change of a value nothing changes.
#[system(module = "sleep_late")]
fn late_reader(mirrored: ResourceRead<'_, Mirrored>, mut called: ResourceWrite<'_, Called>) {
    called.at = mirrored.value;
    called.runs += 1;
}

/// Declared to run at each step, counts its runs, and panics while the source is `PANIC_VALUE`.
#[system(module = "sleep_b", always)]
fn stumbling_counter(source: ResourceRead<'_, Source>, mut called: ResourceWrite<'_, Called>) {
    assert!(source.value != PANIC_VALUE, "the panic of the test");
    called.runs += 1;
}

/// Copies the source as `mirror` does, under its own name, at a variable step.
#[system(module = "sleep_b")]
fn variable_mirror(source: ResourceRead<'_, Source>, mut mirrored: ResourceWrite<'_, Mirrored>) {
    if mirrored.value != source.value {
        mirrored.value = source.value;
    }
}

/// A world of the tests: the resources of the step and those of the tests, `late` naming the
/// system that asks late.
fn sleep_world(late: u64) -> World {
    let mut types = TypeRegistry::new();
    types.declare_resources(&STEP_RESOURCES);
    types.declare_resources(&SLEEP_B_RESOURCES);
    let mut world = world_of(&types, &test_rules());
    for placed in [
        world.insert_resource(Called::default()),
        world.insert_resource(Order::default()),
        world.insert_resource(Late { system: late }),
        world.insert_resource(Source::default()),
        world.insert_resource(Mirrored::default()),
    ] {
        if let Err(error) = placed {
            panic!("a resource of the tests: {error}");
        }
    }
    world
}

/// Adds a track `name`, awake, whose steps are the template's with `systems`, in a world of the
/// tests where `late` asks late.
fn add_track(rig: &mut Rig, name: &str, systems: &[StepSystem], late: u64) -> TrackId {
    let service = idle(rig);
    let (track, _) = add_track_in(
        rig,
        name,
        StepTemplate::ordinary(),
        systems,
        false,
        service,
        sleep_world(late),
    );
    track
}

/// The steps `track` played, and those it skipped asleep.
fn played_and_slept(rig: &Rig, track: TrackId) -> (u64, u64) {
    (
        rig.conductor.track_steps(track).unwrap_or(0),
        rig.conductor.steps_slept(track).unwrap_or(0),
    )
}

/// A resource of the world of `track`, at home.
fn resource_of<R: Resource + Copy>(rig: &mut Rig, track: TrackId) -> R {
    match rig.home_lot(track).world.resource::<R>() {
        Ok(value) => *value,
        Err(error) => panic!("a resource of the tests: {error}"),
    }
}

/// Writes `value` in the source of the world of `track`, at home, from outside the systems.
fn set_source(rig: &mut Rig, track: TrackId, value: u64) {
    match rig.home_lot(track).world.resource_mut::<Source>() {
        Ok(mut source) => source.value = value,
        Err(error) => panic!("the source: {error}"),
    }
}

/// The clock of the step the world of `track`, at home, played last.
fn step_played(rig: &mut Rig, track: TrackId) -> SimClock {
    resource_of::<SimClock>(rig, track)
}

/// Cycles at the start of each step of `clock` up to `last`, included.
fn play_through(rig: &mut Rig, clock: &TrackClock, last: u64) {
    for step in 0..=last {
        rig.settle(clock.due_at(TickIndex(step)));
    }
}

#[test]
fn wake_at_wakes_on_tick() {
    within(|| {
        let mut rig = Rig::new(2, &FrameSettings::default());
        let track = add_track(
            &mut rig,
            "l5b.at",
            &[StepSystem::core(&CALLED_AT_A_STEP)],
            0,
        );
        let clock = rig.track_clock(track);
        rig.settle(clock.due_at(TickIndex(0)));
        // Its first step asked for a call back and wrote nothing: asleep until that step.
        assert_eq!(
            rig.track_state(track),
            TrackState::Asleep {
                since: TickIndex(1),
                until: Some(TickIndex(CALLED_AT))
            }
        );
        // Up to the instant of that step nothing plays; at it, the system runs, on that step.
        rig.settle(Nanos(clock.due_at(TickIndex(CALLED_AT)).0 - 1));
        assert_eq!(played_and_slept(&rig, track), (1, 0));
        rig.settle(clock.due_at(TickIndex(CALLED_AT)));
        assert_eq!(
            resource_of::<Called>(&mut rig, track),
            Called {
                at: CALLED_AT,
                runs: 1
            }
        );
        assert_eq!(step_played(&mut rig, track).tick, TickIndex(CALLED_AT));
        assert_eq!(played_and_slept(&rig, track), (2, CALLED_AT - 1));
    });
}

#[test]
fn equal_wake_at_order_is_fixed() {
    // Each system in turn asks late, through a step between: the order of the poses changes,
    // the order of the runs at the common step does not.
    let orders: Vec<u64> = [1, 2]
        .into_iter()
        .map(|late| {
            within(move || {
                let mut rig = Rig::new(2, &FrameSettings::default());
                let track = add_track(
                    &mut rig,
                    "l5b.both",
                    &[StepSystem::core(&ASKER_ONE), StepSystem::core(&ASKER_TWO)],
                    late,
                );
                let clock = rig.track_clock(track);
                play_through(&mut rig, &clock, BOTH_AT + 2);
                let (played, slept) = played_and_slept(&rig, track);
                // Steps 0, the step between, the common step and the one after its writes; the
                // others up to that one slept.
                assert_eq!(played, 4, "late {late}");
                assert_eq!(slept, BOTH_AT + 2 - played, "late {late}");
                resource_of::<Order>(&mut rig, track).digits
            })
        })
        .collect();
    assert!(orders[0] == 12 || orders[0] == 21, "{orders:?}");
    assert_eq!(
        orders[0], orders[1],
        "the order of the poses changed the order of the runs"
    );
}

#[test]
fn wake_after_duration_is_cadence_independent() {
    // At three rates, then the first again: a replay gives the same step.
    let plays: Vec<(u32, u64)> = RATES
        .into_iter()
        .chain(RATES.into_iter().take(1))
        .map(|(hz, expected)| {
            within(move || {
                let mut rig = Rig::new(2, &FrameSettings::default());
                let track = add_track(
                    &mut rig,
                    "l5b.after",
                    &[StepSystem::core(&CALLED_AFTER_A_TIME)],
                    0,
                );
                let start = rig.conductor.time();
                let _ = rig.sim_mut(track).clock.reload_rate(Rate::whole(hz), start);
                let clock = rig.track_clock(track);
                play_through(&mut rig, &clock, expected + 1);
                let called = resource_of::<Called>(&mut rig, track);
                assert_eq!(called.runs, 1, "{hz} steps a second");
                // The first step that starts at or after the time asked, the steps between
                // slept.
                let anchor = clock.anchor();
                let at = SimClock::of_tick(anchor, TickIndex(called.at)).start.0;
                let before = SimClock::of_tick(anchor, TickIndex(called.at - 1)).start.0;
                assert!(
                    before < CALLED_AFTER_NS && CALLED_AFTER_NS <= at,
                    "{hz}: {called:?}"
                );
                assert_eq!(played_and_slept(&rig, track).1, called.at - 1, "{hz}");
                (hz, called.at)
            })
        })
        .collect();
    let expected: Vec<(u32, u64)> = RATES.into_iter().chain(RATES.into_iter().take(1)).collect();
    assert_eq!(plays, expected);
}

#[test]
fn skipped_ticks_change_nothing() {
    within(|| {
        let mut rig = Rig::new(2, &FrameSettings::default());
        let start = rig.conductor.time();
        let sleeps = add_track(&mut rig, "l5b.pulse_sleeps", &[StepSystem::core(&PULSE)], 0);
        let verified = add_track(
            &mut rig,
            "l5b.pulse_verified",
            &[StepSystem::core(&PULSE)],
            0,
        );
        let awake = add_track(&mut rig, "l5b.pulse_awake", &[StepSystem::core(&PULSE)], 0);
        let mut settings = TestSettings::new(&[("frame", FrameIdleSettings::DECL)]);
        settings.born(&mut rig, sleeps, "pulse_sleeps");
        settings.born(&mut rig, verified, "pulse_verified");
        settings.born(&mut rig, awake, "pulse_awake");
        let name = FrameIdleSettings::VERIFY_NAME;
        settings.write(&mut rig, verified, name, SettingValue::Bool(true));
        let name = FrameIdleSettings::SLEEP_NAME;
        settings.write(&mut rig, awake, name, SettingValue::Bool(false));
        rig.play_steps(start, 0, PULSE_STEPS);
        // The same world, asleep between the pulses or awake at every step.
        let pulses = resource_of::<Called>(&mut rig, awake);
        assert_eq!(pulses.runs, (PULSE_STEPS - 1) / PULSE_PERIOD);
        assert_eq!(resource_of::<Called>(&mut rig, sleeps), pulses);
        assert_eq!(resource_of::<Called>(&mut rig, verified), pulses);
        assert_eq!(played_and_slept(&rig, awake), (PULSE_STEPS, 0));
        let (played, slept) = played_and_slept(&rig, sleeps);
        assert!(played < PULSE_STEPS / 10, "{played}");
        // Asleep since the step after the last pulse, which wrote nothing: every step up to it
        // played or slept.
        let last = pulses.runs * PULSE_PERIOD;
        assert_eq!(played + slept, last + 2, "the steps up to the last pulse");
        // Each step the sleep would have skipped, played under `frame.idle.verify`, wrote
        // nothing.
        assert_eq!(played_and_slept(&rig, verified), (PULSE_STEPS, 0));
        for said in VERIFY_SAID {
            assert!(
                !journal_holds(said),
                "a step the sleep would have skipped wrote: {said}"
            );
        }
    });
}

#[test]
fn verify_names_the_system_that_wrote() {
    within(|| {
        let mut rig = Rig::new(2, &FrameSettings::default());
        let start = rig.conductor.time();
        let track = add_track(&mut rig, "l5b.named", &[StepSystem::core(&MIRROR)], 0);
        let mut settings = TestSettings::new(&[("frame", FrameIdleSettings::DECL)]);
        settings.born(&mut rig, track, "named");
        let name = FrameIdleSettings::VERIFY_NAME;
        settings.write(&mut rig, track, name, SettingValue::Bool(true));
        rig.play_steps(start, 0, 4);
        let after = t3dd_journal::newest_sequence();
        // A change no system declared, which a system copies: the step wrote, the sleep would
        // have skipped it, and the system that wrote is named.
        set_source(&mut rig, track, 7);
        rig.play_steps(start, 4, 1);
        assert_eq!(resource_of::<Mirrored>(&mut rig, track).value, 7);
        assert!(
            journal_holds_after(after, "the system sleep_b.mirror wrote there"),
            "the system that wrote was not named"
        );
    });
}

#[test]
fn a_resume_ends_the_skip_verify_watches() {
    within(|| {
        let mut rig = Rig::new(2, &FrameSettings::default());
        let track = add_track(
            &mut rig,
            "l5b.resumed",
            &[StepSystem::core(&RESUMED_MIRROR)],
            0,
        );
        let mut settings = TestSettings::new(&[("frame", FrameIdleSettings::DECL)]);
        settings.born(&mut rig, track, "resumed");
        let name = FrameIdleSettings::VERIFY_NAME;
        settings.write(&mut rig, track, name, SettingValue::Bool(true));
        let clock = rig.track_clock(track);
        play_through(&mut rig, &clock, RESUME_STEPS);
        // Paused while the sleep would skip its steps; changed from outside the systems during
        // the pause; resumed: the sleep plays the step after a resume, which copies the change.
        let paused = clock.due_at(TickIndex(RESUME_STEPS + 1));
        let _ = rig.sim_mut(track).pause(paused);
        set_source(&mut rig, track, RESUMED_VALUE);
        let after = t3dd_journal::newest_sequence();
        let resumed = clock.due_at(TickIndex(2 * RESUME_STEPS));
        rig.sim_mut(track).resume(resumed);
        rig.settle(resumed);
        assert_eq!(
            resource_of::<Mirrored>(&mut rig, track).value,
            RESUMED_VALUE
        );
        assert!(
            !journal_holds_after(after, "the system sleep_b.resumed_mirror wrote there"),
            "the step after a resume was said skipped"
        );
    });
}

#[test]
fn deadline_sleep_allocates_nothing() {
    within(|| {
        let mut rig = Rig::new(2, &FrameSettings::default());
        let start = rig.conductor.time();
        let track = add_track(
            &mut rig,
            "l5b.pulse_counted",
            &[StepSystem::core(&PULSE)],
            0,
        );
        rig.play_steps(start, 0, 2 * PULSE_PERIOD);
        let before = resource_of::<Called>(&mut rig, track).runs;
        let counted = allocation_counter::measure(|| {
            rig.play_steps(start, 2 * PULSE_PERIOD, COUNTED_PULSES * PULSE_PERIOD);
        });
        assert_eq!(counted.count_total, 0, "{counted:?}");
        let runs = resource_of::<Called>(&mut rig, track).runs - before;
        assert_eq!(
            runs, COUNTED_PULSES,
            "asleep between the pulses, woken at each"
        );
        assert!(rig.conductor.steps_slept(track).unwrap_or(0) > 0);
    });
}

/// Puts each of `tracks` of `rig` at a variable step from `start`.
fn variable_steps(rig: &mut Rig, tracks: &[TrackId], start: Nanos) {
    for &track in tracks {
        rig.sim_mut(track)
            .clock
            .set_step_mode(StepMode::Variable, start);
    }
}

/// Adds to `rig` the main stage at `IMAGES_HZ` images a second from `start`, which draws by
/// `rule`: what its images record.
fn drawn_by(rig: &mut Rig, start: Nanos, rule: OutputRedraw) -> Arc<ImageProbe> {
    let (images, mut stage) = rig.image_stage(IMAGES_HZ, start);
    stage.rule = rule;
    rig.add_stage(MAIN_OUTPUT, stage);
    images
}

/// Cycles `rig` at `now` until the lots of `tracks` are all at home, the images going on.
fn home(rig: &mut Rig, now: Nanos, tracks: &[TrackId]) {
    wait_for("the tracks at home", || {
        if tracks
            .iter()
            .all(|&track| !rig.conductor.in_flight_of(track))
        {
            return true;
        }
        rig.cycle(now);
        false
    });
}

#[test]
fn lockstep_skips_the_turns_slept() {
    within(|| {
        let mut rig = Rig::new(2, &lockstep(SUBSTEPS));
        let sleeps = add_track(
            &mut rig,
            "l5b.turns_sleep",
            &[StepSystem::core(&QUIET_READER)],
            0,
        );
        let awake = add_track(
            &mut rig,
            "l5b.turns_awake",
            &[StepSystem::core(&QUIET_READER), StepSystem::core(&COUNTER)],
            0,
        );
        let mut settings = TestSettings::new(&[("frame", FrameIdleSettings::DECL)]);
        settings.born(&mut rig, sleeps, "turns_sleep");
        let start = rig.conductor.time();
        let (images, _) = rig.add_image_stage(MAIN_OUTPUT, IMAGES_HZ, start);
        let mut seen_asleep = false;
        wait_for("the turns played asleep", || {
            rig.cycle_then_back(start);
            seen_asleep |= matches!(rig.track_state(sleeps), TrackState::Asleep { .. });
            images.images_count() >= TURNS_ASLEEP
        });
        assert!(seen_asleep, "the track in lockstep never slept");
        // Asleep, it kept the step of the images: never behind the awake track by more than
        // the turn it plays.
        let (asleep, playing) = (
            rig.track_clock(sleeps).next_tick().0,
            rig.track_clock(awake).next_tick().0,
        );
        assert!(
            asleep <= playing && playing <= asleep + u64::from(SUBSTEPS),
            "asleep at {asleep}, awake at {playing}"
        );
        assert!(played_and_slept(&rig, sleeps).1 > 0, "no turn skipped");
        // Woken by a setting: it plays its next turn whole, the step of the awake track.
        home(&mut rig, start, &[sleeps, awake]);
        let name = FrameIdleSettings::SLEEP_NAME;
        settings.write(&mut rig, sleeps, name, SettingValue::Bool(false));
        let woken_at = images.images_count();
        wait_for("the turns played awake", || {
            rig.cycle_then_back(start);
            images.images_count() >= woken_at + TURNS_AWAKE
        });
        wait_for("both turns back", || {
            rig.cycle_then_back(start);
            home(&mut rig, start, &[sleeps, awake]);
            rig.track_clock(sleeps).next_tick() == rig.track_clock(awake).next_tick()
        });
        let (a, b) = (step_played(&mut rig, sleeps), step_played(&mut rig, awake));
        assert_eq!(a, b, "the woken track plays the step of the awake one");
    });
}

#[test]
fn external_follows_the_beats_asleep() {
    within(|| {
        let mut rig = Rig::new(2, &FrameSettings::default());
        let start = rig.conductor.time();
        let sleeps = add_track(
            &mut rig,
            "l5b.beats_sleep",
            &[StepSystem::core(&QUIET_READER)],
            0,
        );
        let awake = add_track(
            &mut rig,
            "l5b.beats_awake",
            &[StepSystem::core(&QUIET_READER), StepSystem::core(&COUNTER)],
            0,
        );
        let mut settings = TestSettings::new(&[("frame", FrameIdleSettings::DECL)]);
        settings.born(&mut rig, sleeps, "beats_sleep");
        for track in [sleeps, awake] {
            let clock = &mut rig.sim_mut(track).clock;
            clock.set_external_source(Rate::whole(120));
            clock.set_mode(ClockMode::External, start);
        }
        let beat = |rig: &mut Rig| {
            for track in [sleeps, awake] {
                rig.sim_mut(track).clock.external_beat(None);
            }
        };
        for _ in 0..BEATS_ASLEEP {
            beat(&mut rig);
            rig.settle(start);
        }
        assert!(
            matches!(rig.track_state(sleeps), TrackState::Asleep { .. }),
            "{:?}",
            rig.track_state(sleeps)
        );
        // Woken by a setting after the beats: it plays the step due at the last beat, the one
        // the awake track played, the steps between skipped.
        let name = FrameIdleSettings::SLEEP_NAME;
        settings.write(&mut rig, sleeps, name, SettingValue::Bool(false));
        rig.settle(start);
        let (a, b) = (step_played(&mut rig, sleeps), step_played(&mut rig, awake));
        assert_eq!(a, b, "the woken track plays the step of the last beat");
        assert_eq!(a.tick, TickIndex(BEATS_ASLEEP - 1));
        assert_eq!(played_and_slept(&rig, sleeps), (2, BEATS_ASLEEP - 2));
    });
}

#[test]
fn a_variable_step_sleeps_to_the_next_image() {
    within(|| {
        let mut rig = Rig::new(2, &FrameSettings::default());
        let start = rig.conductor.time();
        let sleeps = add_track(
            &mut rig,
            "l5b.variable_sleep",
            &[StepSystem::core(&QUIET_READER)],
            0,
        );
        let awake = add_track(
            &mut rig,
            "l5b.variable_awake",
            &[StepSystem::core(&QUIET_READER), StepSystem::core(&COUNTER)],
            0,
        );
        variable_steps(&mut rig, &[sleeps, awake], start);
        let _ = rig.add_image_stage(MAIN_OUTPUT, IMAGES_HZ, start);
        // A cycle every half image: one step per image of the phase master, for the awake
        // track and for the asleep one, which sleeps between two images.
        let half = NanoDuration(IMAGE_NS / 2);
        let mut now = start;
        let mut seen_asleep = false;
        for _ in 0..VARIABLE_CYCLES {
            now = now.saturating_add(half);
            rig.cycle_then_back(now);
            seen_asleep |= matches!(rig.track_state(sleeps), TrackState::Asleep { .. });
        }
        assert!(seen_asleep, "never asleep between two images");
        home(&mut rig, now, &[sleeps, awake]);
        let (played, _) = played_and_slept(&rig, awake);
        assert!(played > 1, "{played} steps");
        let (a, b) = (step_played(&mut rig, sleeps), step_played(&mut rig, awake));
        assert_eq!(a, b, "the same steps, of the same durations");
        assert_eq!(played_and_slept(&rig, sleeps), (played, 0));
    });
}

/// Plays `rig` until its track `track`, alone and asleep in lockstep or at a variable step,
/// has been called back, cycles a half image apart from `start` on: the master's images, which
/// alone wake it, go on for it.
fn called_back_alone(rig: &mut Rig, start: Nanos, track: TrackId) -> Called {
    let mut now = start;
    let mut seen_asleep = false;
    wait_for("the track called back", || {
        now = now.saturating_add(NanoDuration(IMAGE_NS / 2));
        rig.cycle_then_back(now);
        seen_asleep |= matches!(rig.track_state(track), TrackState::Asleep { .. });
        rig.track_clock(track).next_tick().0 > CALLED_AT
    });
    assert!(seen_asleep, "it never slept");
    wait_for("the track at home", || {
        if !rig.conductor.in_flight_of(track) {
            return true;
        }
        now = now.saturating_add(NanoDuration(IMAGE_NS / 2));
        rig.cycle(now);
        false
    });
    resource_of::<Called>(rig, track)
}

#[test]
fn a_lone_track_asleep_until_a_deadline_is_woken_by_the_images() {
    // In lockstep and at a variable step, alone, under each rule of the drawing that waits for
    // news: the images of the master go on for its deadline, and wake it there.
    for rule in [OutputRedraw::WhileAwake, OutputRedraw::OnDemand] {
        for variable in [false, true] {
            within(move || {
                let settings = if variable {
                    FrameSettings::default()
                } else {
                    lockstep(SUBSTEPS)
                };
                let mut rig = Rig::new(2, &settings);
                let start = rig.conductor.time();
                let track = add_track(
                    &mut rig,
                    "l5b.alone",
                    &[StepSystem::core(&CALLED_AT_A_STEP)],
                    0,
                );
                if variable {
                    variable_steps(&mut rig, &[track], start);
                    // Its first step before the stage, one per cycle without one: it asks
                    // for its deadline there, so that a master on demand need not draw an
                    // awake track's first image.
                    rig.cycle_then_back(start);
                }
                drawn_by(&mut rig, start, rule);
                let called = called_back_alone(&mut rig, start, track);
                // The step it asked, as a track that never sleeps plays it.
                assert_eq!(
                    called,
                    Called {
                        at: CALLED_AT,
                        runs: 1
                    },
                    "{rule:?}, variable {variable}"
                );
            });
        }
    }
}

/// The cycles, a half image apart, of `a_deadline_at_a_variable_step_gets_its_images`: past the
/// step asked and past the time asked, with room.
const DEADLINE_CYCLES: u64 = 96;

/// A system suspended after a panic, on a track kept awake at a variable step under a master that
/// draws on demand: no image is made for it; resumed, it runs again with nothing else to ask for
/// an image. Faults caught: only an asleep track that looks for the resume, and the resume found
/// too late in its cycle, which then ends without an image nor a deadline: the loop sleeps.
#[test]
fn a_resume_at_a_variable_step_asks_for_its_image() {
    within(|| {
        let mut rig = Rig::new(2, &FrameSettings::default());
        let start = rig.conductor.time();
        let track = add_track(
            &mut rig,
            "l5b.variable_resumed",
            &[StepSystem::core(&STUMBLING_COUNTER)],
            0,
        );
        let mut settings = TestSettings::new(&[("frame", FrameIdleSettings::DECL)]);
        settings.born(&mut rig, track, "variable_resumed");
        let name = FrameIdleSettings::SLEEP_NAME;
        settings.write(&mut rig, track, name, SettingValue::Bool(false));
        variable_steps(&mut rig, &[track], start);
        set_source(&mut rig, track, PANIC_VALUE);
        rig.cycle_then_back(start);
        let images = drawn_by(&mut rig, start, OutputRedraw::OnDemand);
        let mut now = start;
        let mut play = |rig: &mut Rig| {
            for _ in 0..VARIABLE_CYCLES {
                now = now.saturating_add(NanoDuration(IMAGE_NS / 2));
                rig.cycle_then_back(now);
            }
            home(rig, now, &[track]);
            now
        };
        play(&mut rig);
        let suspended = rig.scheduler.suspended_systems();
        let [system] = suspended.as_slice() else {
            panic!("one system is suspended: {suspended:?}");
        };
        // Awake all along, and at rest: no image is made any more.
        let at_rest = images.images_count();
        play(&mut rig);
        assert_eq!(images.images_count(), at_rest, "an image for nothing");
        assert_eq!(rig.track_state(track), TrackState::Awake);
        set_source(&mut rig, track, 0);
        let resumed_at = play(&mut rig);
        let runs = resource_of::<Called>(&mut rig, track).runs;
        if let Err(error) = rig.scheduler.resume_system(system.slot, system.node) {
            panic!("the system is resumed: {error}");
        }
        let before = images.images_count();
        let report = rig.cycle_then_back(resumed_at);
        assert!(
            report.deadline.is_some() || images.images_count() > before,
            "the cycle of the resume says no deadline"
        );
        play(&mut rig);
        assert!(
            resource_of::<Called>(&mut rig, track).runs > runs,
            "the system resumed never ran"
        );
        // Suspended again: the images stop again.
        set_source(&mut rig, track, PANIC_VALUE);
        play(&mut rig);
        let at_rest = images.images_count();
        play(&mut rig);
        assert_eq!(images.images_count(), at_rest, "images without end");
    });
}

/// A module of a system woken by a change alone comes in while its track sleeps, as a lot of
/// service installs it: the system runs once, at a fixed step as at a variable one under a master
/// that draws on demand, and the track sleeps again. A lot of service that brings nothing plays no
/// step. Faults caught: a track woken only by a module that keeps it awake, a track woken with no
/// image asked for its variable step, and a track woken by every lot of service.
#[test]
fn a_module_that_comes_in_has_its_first_step() {
    within(|| {
        for variable in [false, true] {
            let mut rig = Rig::new(2, &FrameSettings::default());
            let start = rig.conductor.time();
            let presence = ModulePresence::new_absent();
            let mut system = StepSystem::core(&LATE_READER);
            system.presence = Some(presence.clone());
            let track = add_track(&mut rig, "l5b.module_in", &[system], 0);
            if variable {
                variable_steps(&mut rig, &[track], start);
                // Its first step before the stage: a master on demand need not draw an awake
                // track's first image.
                rig.cycle_then_back(start);
                drawn_by(&mut rig, start, OutputRedraw::OnDemand);
            }
            let mut now = start;
            let mut seen = |rig: &mut Rig| {
                for _ in 0..VARIABLE_CYCLES {
                    now = now.saturating_add(NanoDuration(IMAGE_NS / 2));
                    rig.cycle_then_back(now);
                }
                home(rig, now, &[track]);
                let runs = resource_of::<Called>(rig, track).runs;
                let state = rig.track_state(track);
                // After a step that wrote, a master on demand draws no image: the track at a
                // variable step stays awake, at rest.
                assert!(
                    matches!(state, TrackState::Asleep { .. }) || (variable && runs > 0),
                    "variable {variable}, {runs} runs: {state:?}"
                );
                (step_played(rig, track).tick, runs)
            };
            let asleep = seen(&mut rig);
            assert_eq!(asleep.1, 0, "variable {variable}: absent, it never runs");
            rig.ask_service(track);
            assert_eq!(seen(&mut rig), asleep, "variable {variable}: a step played");
            presence.set_present();
            rig.ask_service(track);
            let (step, runs) = seen(&mut rig);
            assert!(step > asleep.0, "variable {variable}: no step was played");
            assert_eq!(runs, 1, "variable {variable}: its first run");
            rig.ask_service(track);
            assert_eq!(
                seen(&mut rig),
                (step, 1),
                "variable {variable}: woken again"
            );
        }
    });
}

/// The longest variable step of `a_deadline_at_a_variable_step_gets_its_images`, in nominal steps
/// (`frame.sim.variable.max_step_ticks`, its highest value): longer than the wait asked.
const LONGEST_STEP_TICKS: u32 = 64;

/// The most images a master on demand makes for a deadline in simulated time alone, a step
/// long enough to cover the wait: the image at its time, and the one whose step starts at or
/// after it.
const IMAGES_FOR_AN_INSTANT: usize = 3;

#[test]
fn a_deadline_at_a_variable_step_gets_its_images() {
    // A track alone at a variable step under a master that draws on demand, whose steps change
    // nothing: its deadline, in steps or in simulated time, is reached at its step or its time,
    // the sleep on or off; in simulated time with one image, not one per period.
    for sleep in [true, false] {
        for in_time in [false, true] {
            within(move || {
                // A variable step may cover the whole wait: one step reaches the time asked.
                let settings = FrameSettings {
                    track_clock: TrackClockSettings {
                        max_step_ticks: Some(LONGEST_STEP_TICKS),
                        ..FrameSettings::default().track_clock
                    },
                    ..FrameSettings::default()
                };
                let mut rig = Rig::new(2, &settings);
                let start = rig.conductor.time();
                let system = if in_time {
                    &CALLED_AFTER_A_TIME
                } else {
                    &CALLED_AT_A_STEP
                };
                let track = add_track(
                    &mut rig,
                    "l5b.variable_deadline",
                    &[StepSystem::core(system)],
                    0,
                );
                let mut settings = TestSettings::new(&[("frame", FrameIdleSettings::DECL)]);
                settings.born(&mut rig, track, "variable_deadline");
                if !sleep {
                    let name = FrameIdleSettings::SLEEP_NAME;
                    settings.write(&mut rig, track, name, SettingValue::Bool(false));
                }
                variable_steps(&mut rig, &[track], start);
                // Its first step before the stage, one per cycle without one: it asks for its
                // deadline there.
                rig.cycle_then_back(start);
                let images = drawn_by(&mut rig, start, OutputRedraw::OnDemand);
                let mut now = start;
                for _ in 0..DEADLINE_CYCLES {
                    now = now.saturating_add(NanoDuration(IMAGE_NS / 2));
                    rig.cycle_then_back(now);
                }
                home(&mut rig, now, &[track]);
                let called = resource_of::<Called>(&mut rig, track);
                let case = format!("sleep {sleep}, in time {in_time}");
                assert_eq!(called.runs, 1, "{case}: never called back");
                if in_time {
                    assert!(called.at > 0, "{case}");
                    assert!(
                        images.images_count() <= IMAGES_FOR_AN_INSTANT,
                        "{case}: {} images",
                        images.images_count()
                    );
                } else {
                    assert_eq!(called.at, CALLED_AT, "{case}");
                }
            });
        }
    }
}

#[test]
fn a_wake_between_two_images_waits_for_the_next() {
    within(|| {
        let mut rig = Rig::new(2, &FrameSettings::default());
        let start = rig.conductor.time();
        let sleeps = add_track(
            &mut rig,
            "l5b.half_sleep",
            &[StepSystem::core(&QUIET_READER)],
            0,
        );
        let awake = add_track(
            &mut rig,
            "l5b.half_awake",
            &[StepSystem::core(&QUIET_READER), StepSystem::core(&COUNTER)],
            0,
        );
        let mut settings = TestSettings::new(&[("frame", FrameIdleSettings::DECL)]);
        settings.born(&mut rig, sleeps, "half_sleep");
        variable_steps(&mut rig, &[sleeps, awake], start);
        let _ = rig.add_image_stage(MAIN_OUTPUT, IMAGES_HZ, start);
        let half = NanoDuration(IMAGE_NS / 2);
        let mut now = start;
        for cycle in 0..VARIABLE_CYCLES {
            now = now.saturating_add(half);
            rig.cycle_then_back(now);
            if cycle == VARIABLE_CYCLES / 2 {
                // A setting comes between two images: it wakes the asleep track, whose next
                // step still waits for the next image.
                home(&mut rig, now, &[sleeps, awake]);
                assert!(
                    matches!(rig.track_state(sleeps), TrackState::Asleep { .. }),
                    "{:?}",
                    rig.track_state(sleeps)
                );
                let name = FrameIdleSettings::VERIFY_NAME;
                settings.write(&mut rig, sleeps, name, SettingValue::Bool(true));
                rig.cycle_then_back(now);
            }
        }
        home(&mut rig, now, &[sleeps, awake]);
        let (played, _) = played_and_slept(&rig, awake);
        assert_eq!(played_and_slept(&rig, sleeps), (played, 0));
        let (a, b) = (step_played(&mut rig, sleeps), step_played(&mut rig, awake));
        assert_eq!(a, b, "the same steps, of the same durations");
    });
}

#[test]
fn verify_at_a_variable_step_says_nothing_false() {
    within(|| {
        let mut rig = Rig::new(2, &FrameSettings::default());
        let start = rig.conductor.time();
        let watched = add_track(
            &mut rig,
            "l5b.variable_verify",
            &[StepSystem::core(&VARIABLE_MIRROR)],
            0,
        );
        let awake = add_track(
            &mut rig,
            "l5b.variable_pace",
            &[StepSystem::core(&COUNTER)],
            0,
        );
        let mut settings = TestSettings::new(&[("frame", FrameIdleSettings::DECL)]);
        settings.born(&mut rig, watched, "variable_verify");
        let name = FrameIdleSettings::VERIFY_NAME;
        settings.write(&mut rig, watched, name, SettingValue::Bool(true));
        variable_steps(&mut rig, &[watched, awake], start);
        let _ = rig.add_image_stage(MAIN_OUTPUT, IMAGES_HZ, start);
        let half = NanoDuration(IMAGE_NS / 2);
        let mut now = start;
        for _ in 0..VARIABLE_CYCLES {
            now = now.saturating_add(half);
            rig.cycle_then_back(now);
        }
        // A change from outside the systems, which the step at the next image copies: asleep,
        // the track would have played that step too, woken by the image.
        home(&mut rig, now, &[watched, awake]);
        let after = t3dd_journal::newest_sequence();
        set_source(&mut rig, watched, VARIABLE_VALUE);
        for _ in 0..VARIABLE_CYCLES {
            now = now.saturating_add(half);
            rig.cycle_then_back(now);
        }
        home(&mut rig, now, &[watched, awake]);
        assert_eq!(
            resource_of::<Mirrored>(&mut rig, watched).value,
            VARIABLE_VALUE
        );
        assert!(
            !journal_holds_after(after, "the system sleep_b.variable_mirror wrote there"),
            "a step the sleep plays was said skipped"
        );
    });
}

/// The steps of time a track under an external source plays, one per image of the master, before
/// the system called back after `CALLED_AFTER_NS` is reached, with a margin: two cycles per image.
const SOURCE_CYCLES: u64 = 2 * 80;

/// The step a track at 120 steps a second, each of the nominal step, reaches `CALLED_AFTER_NS`
/// at: the first that starts at or after it.
const CALLED_AFTER_STEP: u64 = 62;

#[test]
fn an_instant_under_a_source_at_a_variable_step_comes_at_its_step() {
    // Under a source, each variable step lasts the nominal step: the time asked is reached by
    // as many steps, each played by an image of the master, which draws them all although it
    // draws only on demand and nothing changes.
    within(|| {
        let mut rig = Rig::new(2, &FrameSettings::default());
        let start = rig.conductor.time();
        let track = add_track(
            &mut rig,
            "l5b.source_instant",
            &[StepSystem::core(&CALLED_AFTER_A_TIME)],
            0,
        );
        let clock = &mut rig.sim_mut(track).clock;
        clock.set_external_source(Rate::whole(120));
        clock.set_mode(ClockMode::External, start);
        clock.set_step_mode(StepMode::Variable, start);
        // Its first step before the stage, where it asks for its deadline.
        rig.cycle_then_back(start);
        drawn_by(&mut rig, start, OutputRedraw::OnDemand);
        let mut now = start;
        for _ in 0..SOURCE_CYCLES {
            now = now.saturating_add(NanoDuration(IMAGE_NS / 2));
            rig.cycle_then_back(now);
        }
        home(&mut rig, now, &[track]);
        assert_eq!(
            resource_of::<Called>(&mut rig, track),
            Called {
                at: CALLED_AFTER_STEP,
                runs: 1
            }
        );
    });
}

/// The lot of the hook of `a_burst_keeps_the_images_its_track_asked`, counted from 1, that
/// plays the burst.
const BURST_AT: u32 = 3;

/// A hook that plays the ordinary step, one step a lot, but at its `BURST_AT`-th lot, a step of
/// the burst, which does not decide the sleep.
struct BurstOnce {
    step: GraphSlot,
    burst: GraphSlot,
    asked: u32,
}

impl TrackHook for BurstOnce {
    fn next_lot(&mut self, _track: TrackId) -> LotChoice {
        self.asked += 1;
        let graph = if self.asked == BURST_AT {
            self.burst
        } else {
            self.step
        };
        LotChoice::Run {
            graph,
            max_ticks: 1,
        }
    }
}

#[test]
fn a_burst_keeps_the_images_its_track_asked() {
    // A track alone at a variable step, asleep until a step under a master that draws on
    // demand, whose hook plays a burst between two of its steps: the burst, which does not
    // decide the sleep, leaves the images its deadline asked, and the track is called back at
    // its step.
    within(|| {
        let mut rig = Rig::new(2, &FrameSettings::default());
        let start = rig.conductor.time();
        let mut world = sleep_world(0);
        let systems = [StepSystem::core(&CALLED_AT_A_STEP)];
        // Every graph of the template prepares the one table of the steps of its world
        // (`STEP_GRAPH`): the burst first, so that the table read at the end of a step is that
        // of the ordinary step, whose system asks to be called back.
        let burst = StepVariant {
            sleep_decided: false,
            ..StepVariant::default()
        };
        let burst = bound_step(&rig, &mut world, StepTemplate::new(burst), &[]);
        let step = bound_step(&rig, &mut world, StepTemplate::ordinary(), &systems);
        let graphs = TrackGraphs {
            step,
            service: idle(&rig),
            more: vec![burst],
        };
        let spec = spec("l5b.burst", Rate::whole(120), StepMode::Variable, false);
        let track = match rig.conductor.add_track(&rig.scheduler, spec, world, graphs) {
            Ok(track) => track,
            Err(error) => panic!("the track was not added: {error}"),
        };
        let Some(slots) = rig.conductor.track_slots(track).cloned() else {
            panic!("the slots of the track");
        };
        let hook = BurstOnce {
            step: slots.step,
            burst: slots.more[0],
            asked: 0,
        };
        if let Err(error) = rig.conductor.set_track_hook(track, Some(Box::new(hook))) {
            panic!("{error}");
        }
        rig.cycle_then_back(start);
        drawn_by(&mut rig, start, OutputRedraw::OnDemand);
        let called = called_back_alone(&mut rig, start, track);
        assert_eq!(
            called,
            Called {
                at: CALLED_AT,
                runs: 1
            }
        );
    });
}

/// Whether `fails_once` failed its step: once in the program.
static FAILED_ONCE: AtomicBool = AtomicBool::new(false);

/// The value of the source at which `fails_once` fails its step, once.
const FAIL_VALUE: u64 = 17;

/// Fails its step the first time it reads `FAIL_VALUE` in the source; writes nothing.
#[system(module = "sleep_b")]
fn fails_once(source: ResourceRead<'_, Source>) -> Result<(), EcsError> {
    if source.value == FAIL_VALUE && !FAILED_ONCE.swap(true, Ordering::AcqRel) {
        return Err(EcsError::Full);
    }
    Ok(())
}

#[test]
fn a_failed_lot_keeps_the_images_its_wake_asked() {
    // A track alone at a variable step, asleep without a deadline under a master that draws on
    // demand: a setting wakes it between two images, and asks the image that plays its next
    // step. That step fails, and the track is paused: resumed, it still has that image, and
    // plays on.
    within(|| {
        let mut rig = Rig::new(2, &FrameSettings::default());
        let start = rig.conductor.time();
        let track = add_track(&mut rig, "l5b.fails", &[StepSystem::core(&FAILS_ONCE)], 0);
        let mut settings = TestSettings::new(&[("frame", FrameIdleSettings::DECL)]);
        settings.born(&mut rig, track, "fails");
        variable_steps(&mut rig, &[track], start);
        rig.cycle_then_back(start);
        drawn_by(&mut rig, start, OutputRedraw::OnDemand);
        let half = NanoDuration(IMAGE_NS / 2);
        let mut now = start;
        for _ in 0..VARIABLE_CYCLES {
            now = now.saturating_add(half);
            rig.cycle_then_back(now);
        }
        assert!(
            matches!(rig.track_state(track), TrackState::Asleep { .. }),
            "{:?}",
            rig.track_state(track)
        );
        set_source(&mut rig, track, FAIL_VALUE);
        let name = FrameIdleSettings::VERIFY_NAME;
        settings.write(&mut rig, track, name, SettingValue::Bool(true));
        wait_for("the track paused by its failed step", || {
            now = now.saturating_add(half);
            rig.cycle_then_back(now);
            matches!(rig.track_state(track), TrackState::Paused { .. })
        });
        let played = played_and_slept(&rig, track).0;
        rig.sim_mut(track).resume(now);
        for _ in 0..VARIABLE_CYCLES {
            now = now.saturating_add(half);
            rig.cycle_then_back(now);
        }
        assert!(
            played_and_slept(&rig, track).0 > played,
            "no step after the resume"
        );
    });
}
