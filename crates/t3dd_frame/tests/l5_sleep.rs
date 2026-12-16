//! The sleep of a track and its wake (`docs/design/frame.md` §3.10, §12): a
//! step that changes nothing ends the play of its track, unless a system
//! keeps it awake or `frame.idle.sleep` is off; a track does not fall asleep before its last
//! write; `frame.idle.verify` says a step the sleep would have skipped that wrote, and only
//! such a step; a track asleep until a step plays that step at its instant. The cycles of the
//! conductor are led by hand, at instants given: no test waits for a delay, and none depends
//! on the machine.

#[expect(
    dead_code,
    reason = "the helpers of the tests of the conductor, shared whole: this program uses the scheduler, the conductor, the worlds and the probe of their test tracks, not their stages nor their scripts"
)]
mod l2_common;

#[path = "l2_common/asleep.rs"]
mod asleep;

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

use core::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use core::time::Duration;
use std::sync::{Arc, Mutex};
use t3dd_base::test_support::allocations_of;

use t3dd_base::sync::MutexThroughPoison;
use t3dd_base::{NanoDuration, Nanos, Rate, TickIndex, TrackId};
use t3dd_ecs::{
    Resource, ResourceRead, ResourceSet, ResourceWrite, TypeRegistry, WakeAt, World, system,
};
use t3dd_frame::clock::{ClockMode, SimClock, StepMode, TrackClock};
use t3dd_frame::conductor::{FrameSettings, MAIN_OUTPUT, TrackGraphs};
use t3dd_frame::settings::FrameIdleSettings;
use t3dd_frame::step::{STEP_RESOURCES, StepSystem, StepTarget, StepTemplate};
use t3dd_frame::track::TrackState;
use t3dd_reflect::Reflect;
use t3dd_settings::SettingValue;
use t3dd_tasks::TaskFault;

use asleep::put_to_sleep;
use l2_common::facts::test_rules;
use l2_common::journal::journal_holds;
use l2_common::source::{TestSource, cycle_until, external, lockstep};
use l2_common::{
    ImageProbe, Probe, Rig, STEP_120, TestStage, graph_of, idle_service, image_graph, main_graph,
    spec, wait_for, within, world_of,
};
use trial::{TestSettings, add_track_in, idle};

/// A level the systems of the tests raise.
#[derive(Clone, Copy, PartialEq, Eq, Debug, Default, Reflect, Resource)]
#[reflect(name = "idle_test.level")]
struct Level {
    value: u64,
}

/// The echo of the level, which the raise of the level follows.
#[derive(Clone, Copy, PartialEq, Eq, Debug, Default, Reflect, Resource)]
#[reflect(name = "idle_test.echo")]
struct Echo {
    value: u64,
}

/// The resources of the tests.
static IDLE_RESOURCES: ResourceSet = ResourceSet {
    module: "idle_test",
    resources: &[Level::DECL, Echo::DECL],
    events: &[],
};

/// The level the raise stops at: a few steps that write, then none.
const LEVEL_TOP: u64 = 40;

/// The steps a track kept awake plays in `sleep_waits_for_the_last_write`.
const PLAYED_STEPS: u64 = 10_000;

/// The steps the raise of the level writes for, with a few more: past them, nothing writes.
const RAISE_STEPS: u64 = 2 * LEVEL_TOP + 4;

/// The step a system asks to be called back at, in the steps of its track.
const CALLED_BACK_AT: u64 = 6;

/// The step a track is put to sleep until in `an_early_wake_plays_the_last_step_due`.
const EARLY_UNTIL: u64 = 50;

/// The step due when that track is woken sooner, by its mailbox.
const EARLY_WAKE: u64 = 17;

/// The steps a track whose steps write nothing plays, held awake, in a mode of its clock that
/// does not jump over the steps slept.
const HELD_STEPS: u64 = 4;

/// The images per second of the output a track follows in lockstep, two steps each.
const LOCKSTEP_IMAGES_HZ: u32 = 60;

/// The beats a source gives before it falls silent, in `a_mode_change_wakes_the_track_first`.
const BEATS_HEARD: u64 = 4;

/// The real time between two beats of the sources of the tests.
const BEAT_PERIOD: Duration = Duration::from_millis(1);

/// The steps a track sleeps through without a deadline in
/// `a_sleep_without_deadline_keeps_game_time`: ten seconds at 120 steps a second.
const SLEPT_STEPS: u64 = 1_200;

/// A sleep of 2⁴⁰ steps, some 290 years at 120 steps a second: its instants still fit the
/// nanoseconds of a `u64`, and walking through its steps would never end.
const LONG_UNTIL: u64 = 1 << 40;

/// The steps ahead an entry of the mailbox is dated at, in
/// `verify_says_a_skipped_step_that_wrote`.
const DATED_AHEAD: u64 = 5;

/// The text of a step said by `frame.idle.verify`.
const VERIFY_SAID: &str = "frame.idle.verify: the step";

/// Reads the clock and writes nothing: it runs at each step.
#[system(module = "idle_test")]
fn clock_reader(clock: ResourceRead<'_, SimClock>) {
    let _ = clock.tick;
}

/// Reads the level and writes nothing: it runs when the level changed.
#[system(module = "idle_test")]
fn level_reader(level: ResourceRead<'_, Level>) {
    let _ = level.value;
}

/// Writes the level into its echo when they differ.
#[system(module = "idle_test")]
fn echo_level(level: ResourceRead<'_, Level>, mut echo: ResourceWrite<'_, Echo>) {
    if echo.value != level.value {
        echo.value = level.value;
    }
}

/// Raises the level one above its echo, up to `LEVEL_TOP`: a step raises it, the next echoes
/// it, and so on, then nothing is written.
#[system(module = "idle_test", after = "idle_test.echo_level")]
fn raise_level(echo: ResourceRead<'_, Echo>, mut level: ResourceWrite<'_, Level>) {
    if echo.value == level.value && level.value < LEVEL_TOP {
        level.value += 1;
    }
}

/// Declared to run at each step: it keeps its track awake.
#[system(module = "idle_test", always)]
fn keeper() {}

/// The steps of its track the system called back ran at, after its first.
static CALLED: Mutex<Vec<u64>> = Mutex::new(Vec::new());

/// Asks once, at its first run, to be called back at `CALLED_BACK_AT`; then notes each run.
#[system(module = "idle_test")]
fn called_back(mut wake: WakeAt<'_>) {
    if wake.now() == TickIndex(0) {
        wake.at(TickIndex(CALLED_BACK_AT));
    } else {
        CALLED.locked().push(wake.now().0);
    }
}

/// A world of the tests: the resources of the step and those of the tests, at their start.
fn idle_world() -> World {
    let mut types = TypeRegistry::new();
    types.declare_resources(&STEP_RESOURCES);
    types.declare_resources(&IDLE_RESOURCES);
    let mut world = world_of(&types, &test_rules());
    for placed in [
        world.insert_resource(Level::default()),
        world.insert_resource(Echo::default()),
    ] {
        if let Err(error) = placed {
            panic!("a resource of the tests: {error}");
        }
    }
    world
}

/// Adds a track `name`, awake, whose steps are the template's with `systems`, in a world of
/// the tests.
fn add_track(rig: &mut Rig, name: &str, systems: &[StepSystem]) -> TrackId {
    let service = idle(rig);
    let (track, _) = add_track_in(
        rig,
        name,
        StepTemplate::ordinary(),
        systems,
        false,
        service,
        idle_world(),
    );
    track
}

/// The track `track` of the conductor: the test fails here when it is missing.
fn track_of(rig: &Rig, track: TrackId) -> &t3dd_frame::track::SimTrack {
    match rig.conductor.tracks().get(track) {
        Some(found) => found,
        None => panic!("no track {track}"),
    }
}

/// The state of `track`.
fn state_of(rig: &Rig, track: TrackId) -> TrackState {
    track_of(rig, track).state
}

/// The steps `track` played.
fn steps_of(rig: &Rig, track: TrackId) -> u64 {
    rig.conductor.track_steps(track).unwrap_or(0)
}

/// The level and its echo in the world of `track`, at home.
fn levels_of(rig: &mut Rig, track: TrackId) -> (u64, u64) {
    let world = &rig.home_lot(track).world;
    let level = world.resource::<Level>().map(|level| level.value);
    let echo = world.resource::<Echo>().map(|echo| echo.value);
    match (level, echo) {
        (Ok(level), Ok(echo)) => (level, echo),
        _ => panic!("the resources of the tests"),
    }
}

/// Changes the echo in the world of `track`, at home, from outside its systems: a change that
/// nothing declared, which the steps after it see.
fn poke_echo(rig: &mut Rig, track: TrackId) {
    match rig.home_lot(track).world.resource_mut::<Echo>() {
        Ok(mut echo) => echo.value = 0,
        Err(error) => panic!("the echo: {error}"),
    }
}

/// The clock of `track`.
fn clock_of(rig: &Rig, track: TrackId) -> TrackClock {
    track_of(rig, track).clock
}

/// The step the world of `track`, at home, played last.
fn tick_played(rig: &mut Rig, track: TrackId) -> u64 {
    match rig.home_lot(track).world.resource::<SimClock>() {
        Ok(clock) => clock.tick.0,
        Err(error) => panic!("the clock of the world: {error}"),
    }
}

/// The instant halfway through the step `tick` of `clock`: that step is the last due then.
fn within_step(clock: &TrackClock, tick: u64) -> Nanos {
    clock
        .due_at(TickIndex(tick))
        .saturating_add(NanoDuration(STEP_120 / 2))
}

/// Cycles `rig` at `now` until `track` played `HELD_STEPS`, `beat` run before each cycle:
/// its steps write nothing, it never falls asleep in `mode`, and the sleeps it asked are
/// counted.
fn held_awake(rig: &mut Rig, track: TrackId, now: Nanos, mode: &str, beat: impl Fn(&mut Rig)) {
    wait_for(mode, || {
        beat(rig);
        rig.cycle(now);
        assert!(
            !matches!(state_of(rig, track), TrackState::Asleep { .. }),
            "asleep in {mode}"
        );
        steps_of(rig, track) >= HELD_STEPS
    });
    assert!(
        rig.conductor.sleeps_held(track) > Some(0),
        "{mode}: {:?}",
        rig.conductor.sleeps_held(track)
    );
}

/// Gives the conductor of `rig` a source of the tests that beats while `beating`.
fn drive_by(rig: &mut Rig, beating: &Arc<AtomicBool>) {
    let source = TestSource {
        clock: rig.scheduler.clock(),
        beating: Arc::clone(beating),
        given: Arc::new(AtomicU64::new(0)),
        limit: Arc::new(AtomicU64::new(u64::MAX)),
        period: BEAT_PERIOD,
    };
    if let Err(error) = rig
        .conductor
        .set_clock_source(&rig.scheduler, Box::new(source))
    {
        panic!("{error}");
    }
}

/// The source of `rig` beats, then falls silent until it is lost: `track`, back to real time,
/// falls asleep there.
fn asleep_once_lost(rig: &mut Rig, track: TrackId, beating: &AtomicBool) {
    beating.store(true, Ordering::Release);
    cycle_until(rig, |rig| {
        rig.conductor
            .clock_source()
            .is_some_and(|state| state.beats >= BEATS_HEARD)
    });
    beating.store(false, Ordering::Release);
    cycle_until(rig, |rig| {
        rig.conductor
            .clock_source()
            .is_some_and(|state| state.standing.lost)
            && matches!(state_of(rig, track), TrackState::Asleep { .. })
    });
}

/// `track` is awake and driven by the source again.
fn awake_in_external(rig: &Rig, track: TrackId, change: &str) {
    assert!(
        !matches!(state_of(rig, track), TrackState::Asleep { .. }),
        "{change}: asleep under the source"
    );
    assert_eq!(clock_of(rig, track).mode(), ClockMode::External, "{change}");
}

/// Cycles at the instant of each step from `from`, `steps` of them: each step due is played
/// and taken back before the next.
fn play_steps(rig: &mut Rig, start: Nanos, from: u64, steps: u64) {
    for step in from..from + steps {
        rig.settle(start.saturating_add(NanoDuration(step * STEP_120)));
    }
}

/// Writes `value` to `name` for `track`, at home, as `TestSettings::write` does, its buffer
/// dated `ahead` steps past the next step of the track.
fn write_dated(
    settings: &mut TestSettings,
    rig: &mut Rig,
    track: TrackId,
    name: &str,
    value: SettingValue,
    ahead: u64,
) {
    settings.write(rig, track, name, value);
    let mailbox = &mut rig.home_lot(track).mailbox;
    let Some((delta, at)) = mailbox.pop() else {
        panic!("the buffer written");
    };
    assert!(mailbox.push(delta, TickIndex(at.0 + ahead)).is_ok());
}

#[test]
fn clock_reader_keeps_awake() {
    within(|| {
        let mut rig = Rig::new(2, &FrameSettings::default());
        let start = rig.conductor.time();
        let reads_the_clock = add_track(&mut rig, "l5.clock", &[StepSystem::core(&CLOCK_READER)]);
        let reads_a_level = add_track(&mut rig, "l5.level", &[StepSystem::core(&LEVEL_READER)]);
        let kept = add_track(
            &mut rig,
            "l5.kept",
            &[StepSystem::core(&LEVEL_READER), StepSystem::core(&KEEPER)],
        );
        // Named for the status: the systems that run at each step, those that read the clock
        // or are declared `always`, not one that runs on a change.
        let systems = [
            StepSystem::core(&CLOCK_READER),
            StepSystem::core(&LEVEL_READER),
            StepSystem::core(&KEEPER),
        ];
        let world = idle_world();
        match StepTemplate::ordinary().assemble(&StepTarget::of(&world), &systems) {
            Ok(graph) => assert_eq!(
                graph.systems_keeping_awake(),
                ["idle_test.clock_reader", "idle_test.keeper"]
            ),
            Err(error) => panic!("the graph of the steps: {error}"),
        }
        play_steps(&mut rig, start, 0, 12);
        // The reader of the clock, and the system declared `always`, play every step.
        assert_eq!(state_of(&rig, reads_the_clock), TrackState::Awake);
        assert_eq!(steps_of(&rig, reads_the_clock), 12);
        assert_eq!(state_of(&rig, kept), TrackState::Awake);
        assert_eq!(steps_of(&rig, kept), 12);
        // The reader of a level that never changes runs once, writes nothing, and its track
        // sleeps after its first step, until something wakes it.
        assert_eq!(steps_of(&rig, reads_a_level), 1);
        assert_eq!(
            state_of(&rig, reads_a_level),
            TrackState::Asleep {
                since: TickIndex(1),
                until: None
            }
        );
    });
}

#[test]
fn sleep_waits_for_the_last_write() {
    within(|| {
        let mut rig = Rig::new(2, &FrameSettings::default());
        let start = rig.conductor.time();
        let raising = [
            StepSystem::core(&ECHO_LEVEL),
            StepSystem::core(&RAISE_LEVEL),
        ];
        let sleeps = add_track(&mut rig, "l5.sleeps", &raising);
        let kept = add_track(
            &mut rig,
            "l5.played",
            &[
                StepSystem::core(&ECHO_LEVEL),
                StepSystem::core(&RAISE_LEVEL),
                StepSystem::core(&KEEPER),
            ],
        );
        play_steps(&mut rig, start, 0, PLAYED_STEPS);
        // The track kept awake played every step; the other slept once its steps wrote nothing.
        assert_eq!(steps_of(&rig, kept), PLAYED_STEPS);
        let slept = steps_of(&rig, sleeps);
        assert!(slept < PLAYED_STEPS, "{slept}");
        assert!(matches!(state_of(&rig, sleeps), TrackState::Asleep { .. }));
        // It fell asleep only after its last write: both worlds are at the top.
        assert_eq!(levels_of(&mut rig, sleeps), (LEVEL_TOP, LEVEL_TOP));
        assert_eq!(levels_of(&mut rig, kept), (LEVEL_TOP, LEVEL_TOP));
    });
}

#[test]
fn sleep_off_keeps_awake() {
    within(|| {
        let mut rig = Rig::new(2, &FrameSettings::default());
        let start = rig.conductor.time();
        let track = add_track(&mut rig, "l5.sleep_off", &[StepSystem::core(&LEVEL_READER)]);
        let mut settings = TestSettings::new(&[("frame", FrameIdleSettings::DECL)]);
        settings.born(&mut rig, track, "sleep_off");
        settings.write(
            &mut rig,
            track,
            FrameIdleSettings::SLEEP_NAME,
            SettingValue::Bool(false),
        );
        play_steps(&mut rig, start, 0, 12);
        // Its steps write nothing, and it plays them all.
        assert_eq!(state_of(&rig, track), TrackState::Awake);
        assert_eq!(steps_of(&rig, track), 12);
    });
}

#[test]
fn verify_says_a_skipped_step_that_wrote() {
    within(|| {
        let mut rig = Rig::new(2, &FrameSettings::default());
        let start = rig.conductor.time();
        let track = add_track(
            &mut rig,
            "l5.verify",
            &[
                StepSystem::core(&ECHO_LEVEL),
                StepSystem::core(&RAISE_LEVEL),
            ],
        );
        let mut settings = TestSettings::new(&[("frame", FrameIdleSettings::DECL)]);
        settings.born(&mut rig, track, "verify");
        settings.write(
            &mut rig,
            track,
            FrameIdleSettings::VERIFY_NAME,
            SettingValue::Bool(true),
        );
        // Its steps stop writing, and it plays on: the steps the sleep would skip.
        play_steps(&mut rig, start, 0, RAISE_STEPS);
        assert_eq!(state_of(&rig, track), TrackState::Awake);
        let mut at = RAISE_STEPS;
        // A step that wrote, but where a version of its settings arrived: the sleep would have
        // woken the track for it, nothing is said.
        poke_echo(&mut rig, track);
        settings.write(
            &mut rig,
            track,
            FrameIdleSettings::SLEEP_NAME,
            SettingValue::Bool(false),
        );
        play_steps(&mut rig, start, at, 1);
        at += 1;
        settings.write(
            &mut rig,
            track,
            FrameIdleSettings::SLEEP_NAME,
            SettingValue::Bool(true),
        );
        play_steps(&mut rig, start, at, LEVEL_TOP);
        at += LEVEL_TOP;
        // A step that wrote, where its mailbox received an entry dated further on, which
        // applies nothing yet: the sleep would have woken the track for it, nothing is said.
        write_dated(
            &mut settings,
            &mut rig,
            track,
            FrameIdleSettings::SLEEP_NAME,
            SettingValue::Bool(false),
            DATED_AHEAD,
        );
        poke_echo(&mut rig, track);
        play_steps(&mut rig, start, at, 1);
        at += 1;
        // The entry applies at its step; then the sleep is on again.
        play_steps(&mut rig, start, at, DATED_AHEAD);
        at += DATED_AHEAD;
        settings.write(
            &mut rig,
            track,
            FrameIdleSettings::SLEEP_NAME,
            SettingValue::Bool(true),
        );
        play_steps(&mut rig, start, at, LEVEL_TOP);
        at += LEVEL_TOP;
        assert!(
            !journal_holds(VERIFY_SAID),
            "a step the sleep would have played was said"
        );
        // A step that wrote, from a change no system declared: the sleep would have skipped
        // it, and it is said.
        poke_echo(&mut rig, track);
        play_steps(&mut rig, start, at, 1);
        assert!(
            journal_holds(VERIFY_SAID),
            "a step the sleep would have skipped wrote, unsaid"
        );
    });
}

#[test]
fn an_entry_dated_at_the_next_step_keeps_awake() {
    within(|| {
        let mut rig = Rig::new(2, &FrameSettings::default());
        let start = rig.conductor.time();
        let track = add_track(
            &mut rig,
            "l5.dated_next",
            &[StepSystem::core(&LEVEL_READER)],
        );
        let mut settings = TestSettings::new(&[("frame", FrameIdleSettings::DECL)]);
        settings.born(&mut rig, track, "dated_next");
        // Its first step writes nothing, but an entry waits for the step after it: the track
        // stays awake for that step, which plays at its instant and applies it.
        write_dated(
            &mut settings,
            &mut rig,
            track,
            FrameIdleSettings::SLEEP_NAME,
            SettingValue::Bool(false),
            1,
        );
        play_steps(&mut rig, start, 0, 1);
        assert_eq!(state_of(&rig, track), TrackState::Awake);
        play_steps(&mut rig, start, 1, 1);
        assert_eq!(steps_of(&rig, track), 2);
        assert_eq!(tick_played(&mut rig, track), 1);
    });
}

#[test]
fn asleep_track_plays_its_deadline_step_on_time() {
    within(|| {
        let mut rig = Rig::new(2, &FrameSettings::default());
        let probe = Arc::new(Probe::default());
        let service = idle_service(&rig.scheduler);
        let track = rig.add_track("l5.deadline", Rate::whole(120), false, &probe, service);
        let start = rig.conductor.time();
        rig.settle(start);
        assert_eq!(probe.steps_of(track), vec![0]);
        // Asleep after its first step, until the step 9, set by hand: the closing node of the
        // probe's graph decides nothing.
        let until = TickIndex(9);
        let after = TickIndex(until.0 + 1);
        let clock = put_to_sleep(&mut rig, track, Some(until));
        let (due, due_after) = (clock.due_at(until), clock.due_at(after));
        // Up to its instant, nothing plays; at it, the step 9 plays: the steps between were
        // skipped, counted, and the simulated time moved on as if they were played.
        rig.settle(Nanos(due.0 - 1));
        assert_eq!(probe.steps_of(track), vec![0]);
        // The conductor sleeps until that instant, not past it.
        let report = rig.cycle(Nanos(due.0 - 1));
        assert_eq!(report.deadline, Some(due), "the instant it wakes");
        rig.settle(due);
        assert_eq!(probe.steps_of(track), vec![0, 9]);
        assert_eq!(state_of(&rig, track), TrackState::Awake);
        assert_eq!(rig.conductor.steps_slept(track), Some(8));
        // Its next step keeps its instant: the real anchor was kept.
        let next = rig
            .conductor
            .tracks()
            .get(track)
            .map(|sim| (sim.clock.next_tick(), sim.clock.due_at(after)));
        assert_eq!(next, Some((after, due_after)));
    });
}

#[test]
fn asleep_track_jumps_at_once_as_fast_as_possible() {
    within(|| {
        let settings = FrameSettings {
            clock_mode: ClockMode::AsFastAsPossible,
            ..FrameSettings::default()
        };
        let mut rig = Rig::new(2, &settings);
        let probe = Arc::new(Probe::default());
        let service = idle_service(&rig.scheduler);
        let track = rig.add_track("l5.fast", Rate::whole(120), false, &probe, service);
        let start = rig.conductor.time();
        // Put asleep at home, before its first lot, until the step 50.
        let until = TickIndex(50);
        let _ = put_to_sleep(&mut rig, track, Some(until));
        // At the next cycle, whatever the real time, it plays from the step 50.
        rig.cycle(start);
        wait_for("the first lot back", || probe.count_of(track) > 0);
        assert_eq!(probe.steps_of(track).first(), Some(&until.0));
        assert_eq!(rig.conductor.steps_slept(track), Some(until.0));
    });
}

#[test]
fn a_system_called_back_keeps_its_track_awake() {
    within(|| {
        CALLED.locked().clear();
        let mut rig = Rig::new(2, &FrameSettings::default());
        let start = rig.conductor.time();
        let track = add_track(&mut rig, "l5.called", &[StepSystem::core(&CALLED_BACK)]);
        play_steps(&mut rig, start, 0, CALLED_BACK_AT + 2);
        // Its steps write nothing, and it stays awake to the step it asked for, where it runs.
        assert_eq!(state_of(&rig, track), TrackState::Awake);
        assert_eq!(*CALLED.locked(), vec![CALLED_BACK_AT]);
    });
}

#[test]
fn an_early_wake_plays_the_last_step_due() {
    within(|| {
        let mut rig = Rig::new(2, &FrameSettings::default());
        let start = rig.conductor.time();
        let track = add_track(&mut rig, "l5.early", &[StepSystem::core(&LEVEL_READER)]);
        let mut settings = TestSettings::new(&[("frame", FrameIdleSettings::DECL)]);
        settings.born(&mut rig, track, "early");
        play_steps(&mut rig, start, 0, 1);
        let clock = put_to_sleep(&mut rig, track, Some(TickIndex(EARLY_UNTIL)));
        // Its mailbox wakes it halfway through a step it slept through: it plays that step,
        // the last due, the steps before it skipped, and its next step keeps its instant.
        let at = within_step(&clock, EARLY_WAKE);
        settings.write(
            &mut rig,
            track,
            FrameIdleSettings::SLEEP_NAME,
            SettingValue::Bool(false),
        );
        rig.settle(at);
        assert_eq!(tick_played(&mut rig, track), EARLY_WAKE);
        assert_eq!(steps_of(&rig, track), 2);
        assert_eq!(rig.conductor.steps_slept(track), Some(EARLY_WAKE - 1));
        let after = clock_of(&rig, track);
        assert_eq!(after.next_tick(), TickIndex(EARLY_WAKE + 1));
        assert_eq!(
            after.due_at(TickIndex(EARLY_WAKE + 1)),
            clock.due_at(TickIndex(EARLY_WAKE + 1))
        );
    });
}

#[test]
fn no_sleep_in_a_mode_without_the_jump() {
    within(|| {
        // At a variable step, one step per cycle.
        let mut rig = Rig::new(2, &FrameSettings::default());
        let start = rig.conductor.time();
        let track = add_track(&mut rig, "l5.variable", &[StepSystem::core(&LEVEL_READER)]);
        if let Some(sim) = rig.conductor.tracks_mut().get_mut(track) {
            sim.clock.set_step_mode(StepMode::Variable, start);
        }
        held_awake(&mut rig, track, start, "a variable step", |_| {});
        // Driven by the beats of a source, given here by hand, one per cycle.
        let mut rig = Rig::new(2, &FrameSettings::default());
        let start = rig.conductor.time();
        let track = add_track(&mut rig, "l5.external", &[StepSystem::core(&LEVEL_READER)]);
        if let Some(sim) = rig.conductor.tracks_mut().get_mut(track) {
            sim.clock.set_external_source(Rate::whole(120));
            sim.clock.set_mode(ClockMode::External, start);
        }
        let beat = |rig: &mut Rig| {
            if let Some(sim) = rig.conductor.tracks_mut().get_mut(track) {
                sim.clock.external_beat(None);
            }
        };
        held_awake(&mut rig, track, start, "external", beat);
        // In lockstep, two steps per image of the output.
        let mut rig = Rig::new(2, &lockstep(2));
        let track = add_track(&mut rig, "l5.lockstep", &[StepSystem::core(&LEVEL_READER)]);
        let start = rig.conductor.time();
        let images = Arc::new(ImageProbe::default());
        let graph = image_graph(&rig.scheduler, &images);
        rig.add_stage(
            MAIN_OUTPUT,
            TestStage::new(graph, LOCKSTEP_IMAGES_HZ, start),
        );
        held_awake(&mut rig, track, start, "lockstep", |_| {});
    });
}

#[test]
fn a_mode_change_wakes_the_track_first() {
    within(|| {
        let mut rig = Rig::new(2, &external());
        let track = add_track(
            &mut rig,
            "l5.mode_change",
            &[StepSystem::core(&LEVEL_READER)],
        );
        let first = Arc::new(AtomicBool::new(true));
        drive_by(&mut rig, &first);
        asleep_once_lost(&mut rig, track, &first);
        // A new source: the track, fallen back to real time and asleep there, is woken before
        // it follows the source.
        let second = Arc::new(AtomicBool::new(false));
        drive_by(&mut rig, &second);
        awake_in_external(&rig, track, "a new source");
        // The source lost, then found again: woken before it follows the source again.
        asleep_once_lost(&mut rig, track, &second);
        second.store(true, Ordering::Release);
        cycle_until(&mut rig, |rig| {
            rig.conductor
                .clock_source()
                .is_some_and(|state| state.tally.restorations >= 1)
        });
        awake_in_external(&rig, track, "a source found again");
        second.store(false, Ordering::Release);
    });
}

#[test]
fn a_pause_wakes_the_track_first() {
    // Paused halfway through a step, and right at the start of one.
    let halfway: fn(&TrackClock, u64) -> Nanos = within_step;
    let at_its_start: fn(&TrackClock, u64) -> Nanos = |clock, tick| clock.due_at(TickIndex(tick));
    for paused_at in [halfway, at_its_start] {
        within(move || pause_beside_an_awake_track(paused_at));
    }
}

/// A track asleep since its first step and a track kept awake, born together, both paused at
/// the instant `paused_at` gives in the step `SLEPT_STEPS`, the awake one having played every
/// step due by then, then resumed together: the asleep one pauses at the same step, the first
/// whose instant has not come, the steps before it counted as slept, and its game goes on at
/// the same step and the same instants.
fn pause_beside_an_awake_track(paused_at: fn(&TrackClock, u64) -> Nanos) {
    let mut rig = Rig::new(2, &FrameSettings::default());
    let asleep = add_track(&mut rig, "l5.pause", &[StepSystem::core(&LEVEL_READER)]);
    let awake = add_track(
        &mut rig,
        "l5.pause_awake",
        &[StepSystem::core(&LEVEL_READER), StepSystem::core(&KEEPER)],
    );
    let clock = clock_of(&rig, awake);
    assert_eq!(
        clock_of(&rig, asleep).due_at(TickIndex(SLEPT_STEPS)),
        clock.due_at(TickIndex(SLEPT_STEPS))
    );
    for tick in 0..=SLEPT_STEPS {
        rig.settle(clock.due_at(TickIndex(tick)));
    }
    assert!(matches!(state_of(&rig, asleep), TrackState::Asleep { .. }));
    let pause = paused_at(&clock, SLEPT_STEPS);
    for track in [asleep, awake] {
        if let Some(sim) = rig.conductor.tracks_mut().get_mut(track) {
            let _ = sim.pause(pause);
        }
    }
    let at = TickIndex(SLEPT_STEPS + 1);
    for track in [asleep, awake] {
        assert_eq!(state_of(&rig, track), TrackState::Paused { at });
    }
    assert_eq!(rig.conductor.steps_slept(asleep), Some(at.0 - 1));
    // Resumed later, together: the time of the pause is not counted, and both play on alike.
    let resumed = within_step(&clock, 2 * SLEPT_STEPS);
    for track in [asleep, awake] {
        if let Some(sim) = rig.conductor.tracks_mut().get_mut(track) {
            sim.resume(resumed);
        }
    }
    rig.settle(resumed);
    assert_eq!(tick_played(&mut rig, asleep), at.0);
    assert_eq!(tick_played(&mut rig, awake), at.0);
    let next = TickIndex(at.0 + 1);
    assert_eq!(
        clock_of(&rig, asleep).due_at(next),
        clock_of(&rig, awake).due_at(next)
    );
}

/// The fault of a lot that fails, in `a_failed_lot_pauses_an_asleep_track_at_its_step`.
fn failed(
    _: &t3dd_tasks::TaskContext<'_>,
    _: &mut dyn t3dd_tasks::RunInput,
) -> Result<t3dd_tasks::ExclusiveOutcome, TaskFault> {
    Err(TaskFault {
        code: t3dd_frame::track::codes::UNKNOWN_TRACK,
    })
}

#[test]
fn a_failed_lot_pauses_an_asleep_track_at_its_step() {
    within(|| {
        // Its lot of service fails while it sleeps: paused at the first step whose instant
        // has not come, then resumed at that step.
        let mut rig = Rig::new(2, &FrameSettings::default());
        let probe = Arc::new(Probe::default());
        let service = graph_of(&rig.scheduler, "l5.failing_service", failed);
        let track = rig.add_track(
            "l5.failed_service",
            Rate::whole(120),
            false,
            &probe,
            service,
        );
        let clock = clock_of(&rig, track);
        rig.settle(clock.due_at(TickIndex(0)));
        let _ = put_to_sleep(&mut rig, track, None);
        rig.ask_service(track);
        rig.settle(within_step(&clock, SLEPT_STEPS));
        let at = TickIndex(SLEPT_STEPS + 1);
        assert_eq!(state_of(&rig, track), TrackState::Paused { at });
        assert_eq!(rig.conductor.steps_slept(track), Some(SLEPT_STEPS));
        let resumed = within_step(&clock, 2 * SLEPT_STEPS);
        if let Some(sim) = rig.conductor.tracks_mut().get_mut(track) {
            sim.resume(resumed);
        }
        rig.settle(resumed);
        assert_eq!(probe.steps_of(track).last(), Some(&at.0));
        // Its lot of steps fails, the track put to sleep while the lot is out: paused the same
        // way when the lot comes back.
        let mut rig = Rig::new(2, &FrameSettings::default());
        let graphs = TrackGraphs {
            step: graph_of(&rig.scheduler, "l5.failing_steps", failed),
            service: main_graph(idle_service(&rig.scheduler)),
            more: Vec::new(),
        };
        let added = rig.conductor.add_track(
            &rig.scheduler,
            spec("l5.failed_steps", Rate::whole(120), StepMode::Fixed, false),
            l2_common::world(),
            graphs,
        );
        let Ok(track) = added else {
            panic!("the track was not added");
        };
        let clock = clock_of(&rig, track);
        rig.cycle(clock.due_at(TickIndex(0)));
        let _ = put_to_sleep(&mut rig, track, None);
        rig.settle(within_step(&clock, SLEPT_STEPS));
        assert_eq!(rig.conductor.status().stage_failed[0], 1);
        assert_eq!(state_of(&rig, track), TrackState::Paused { at });
        assert_eq!(rig.conductor.steps_slept(track), Some(at.0));
    });
}

#[test]
fn a_sleep_without_deadline_keeps_game_time() {
    within(|| {
        let mut rig = Rig::new(2, &FrameSettings::default());
        let start = rig.conductor.time();
        let track = add_track(&mut rig, "l5.game_time", &[StepSystem::core(&LEVEL_READER)]);
        let mut settings = TestSettings::new(&[("frame", FrameIdleSettings::DECL)]);
        settings.born(&mut rig, track, "game_time");
        play_steps(&mut rig, start, 0, 1);
        assert_eq!(
            state_of(&rig, track),
            TrackState::Asleep {
                since: TickIndex(1),
                until: None
            }
        );
        // Woken ten seconds on, by its mailbox: it plays the step it would play awake then, at
        // the same simulated instant, and its next step keeps its real instant.
        let clock = clock_of(&rig, track);
        settings.write(
            &mut rig,
            track,
            FrameIdleSettings::SLEEP_NAME,
            SettingValue::Bool(false),
        );
        rig.settle(within_step(&clock, SLEPT_STEPS));
        assert_eq!(tick_played(&mut rig, track), SLEPT_STEPS);
        assert_eq!(rig.conductor.steps_slept(track), Some(SLEPT_STEPS - 1));
        let next = TickIndex(SLEPT_STEPS + 1);
        assert_eq!(clock_of(&rig, track).due_at(next), clock.due_at(next));
        // Asleep again, then resumed by the host ten seconds on: the steps it skipped are
        // counted by this way out of its sleep too.
        let _ = put_to_sleep(&mut rig, track, None);
        if let Some(sim) = rig.conductor.tracks_mut().get_mut(track) {
            sim.resume(within_step(&clock, 2 * SLEPT_STEPS));
        }
        assert_eq!(
            rig.conductor.steps_slept(track),
            Some(2 * (SLEPT_STEPS - 1))
        );
    });
}

#[test]
fn a_very_long_sleep_is_skipped_at_once() {
    within(|| {
        // In real time, woken by its mailbox halfway through its sleep of 2⁴⁰ steps.
        let mut rig = Rig::new(2, &FrameSettings::default());
        let start = rig.conductor.time();
        let track = add_track(&mut rig, "l5.long", &[StepSystem::core(&LEVEL_READER)]);
        let mut settings = TestSettings::new(&[("frame", FrameIdleSettings::DECL)]);
        settings.born(&mut rig, track, "long");
        play_steps(&mut rig, start, 0, 1);
        let clock = put_to_sleep(&mut rig, track, Some(TickIndex(LONG_UNTIL)));
        let half = LONG_UNTIL / 2;
        settings.write(
            &mut rig,
            track,
            FrameIdleSettings::SLEEP_NAME,
            SettingValue::Bool(false),
        );
        rig.settle(within_step(&clock, half));
        assert_eq!(tick_played(&mut rig, track), half);
        assert_eq!(rig.conductor.steps_slept(track), Some(half - 1));
        // As fast as possible, to its deadline at once.
        let fast = FrameSettings {
            clock_mode: ClockMode::AsFastAsPossible,
            ..FrameSettings::default()
        };
        let mut rig = Rig::new(2, &fast);
        let probe = Arc::new(Probe::default());
        let service = idle_service(&rig.scheduler);
        let track = rig.add_track("l5.long_fast", Rate::whole(120), false, &probe, service);
        let start = rig.conductor.time();
        let _ = put_to_sleep(&mut rig, track, Some(TickIndex(LONG_UNTIL)));
        rig.cycle(start);
        wait_for("the first lot back", || probe.count_of(track) > 0);
        assert_eq!(probe.steps_of(track).first(), Some(&LONG_UNTIL));
        assert_eq!(rig.conductor.steps_slept(track), Some(LONG_UNTIL));
    });
}

#[test]
fn sleep_and_wake_allocate_nothing() {
    within(|| {
        let mut rig = Rig::new(2, &FrameSettings::default());
        let probe = Arc::new(Probe::default());
        let service = idle_service(&rig.scheduler);
        let track = rig.add_track("l5.allocation", Rate::whole(120), false, &probe, service);
        let start = rig.conductor.time();
        rig.settle(start);
        let mut now = start;
        let mut rounds = 0_u64;
        let counted = allocations_of!(|| {
            for _ in 0..PLAYED_STEPS / 100 {
                // Asleep until three steps on, then woken at that step's instant.
                let until = TickIndex(clock_of(&rig, track).next_tick().0 + 3);
                now = put_to_sleep(&mut rig, track, Some(until)).due_at(until);
                rig.cycle(now);
                rig.settle(now);
                rounds += 1;
            }
        });
        assert_eq!(rounds, PLAYED_STEPS / 100);
        assert_eq!(counted, 0);
        assert!(now > start);
    });
}
