//! The sleep of a track and its wake (`docs/design/frame.md` §3.10, §12, amendment 8 point 12):
//! a step that changes nothing ends the play of its track, unless a system keeps it awake;
//! skipping the steps it slept through is playing them; a track asleep until a step plays
//! that step, at its instant; a deadline in simulated time is the same instant at every rate;
//! two deadlines at the same step run in the order of the graph. The cycles of the conductor
//! are led by hand, at instants given: no test waits for a delay, and none depends on the
//! machine.

#[expect(
    dead_code,
    reason = "the helpers of frame-L2's tests, shared whole: this program uses the scheduler, the conductor, the worlds and the probe of their test tracks, not their stages nor their scripts"
)]
mod l2_common;

use std::sync::{Arc, Mutex};

use t3dd_base::{NS_PER_SECOND, Nanos, Rate, TickIndex, TrackId};
use t3dd_ecs::{
    EcsRules, Resource, ResourceRead, ResourceSet, ResourceWrite, TypeRegistry, WakeAt, World,
    system,
};
use t3dd_frame::clock::{RateAnchor, SimClock, StepMode, tick_start};
use t3dd_frame::conductor::{FrameSettings, TrackGraphs};
use t3dd_frame::idle::tick_after_duration;
use t3dd_frame::step::{STEP_RESOURCES, StepSystem, StepTarget, StepTemplate};
use t3dd_frame::track::TrackState;
use t3dd_reflect::Reflect;

use l2_common::facts::{TEST_L1D_BYTES, test_facts_with_l1d};
use l2_common::{Probe, Rig, STEP_120, idle_service, locked, main_graph, spec, within, world_of};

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

/// The steps a track kept awake plays in `skipped_ticks_change_nothing`.
const PLAYED_STEPS: u64 = 10_000;

/// The step two systems ask to be called back at, in the steps of their world.
const CALLED_BACK_AT: u64 = 6;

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

/// What the two systems called back saw: their name and the step of their world.
static CALLED: Mutex<Vec<(&'static str, u64)>> = Mutex::new(Vec::new());

/// Asks once, at its first run, to be called back at `CALLED_BACK_AT`; then notes each run.
fn called_back(name: &'static str, wake: &mut WakeAt<'_>) {
    if wake.now() <= 1 {
        wake.at(CALLED_BACK_AT);
    } else {
        locked(&CALLED).push((name, wake.now()));
    }
}

/// The first of the two systems called back at the same step.
#[system(module = "idle_test")]
fn early_call(mut wake: WakeAt<'_>) {
    called_back("early", &mut wake);
}

/// The second, after the first in the graph.
#[system(module = "idle_test", after = "idle_test.early_call")]
fn late_call(mut wake: WakeAt<'_>) {
    called_back("late", &mut wake);
}

/// A world of the tests: the resources of the step and those of the tests, at their start.
fn idle_world() -> World {
    let mut types = TypeRegistry::new();
    types.declare_resources(&STEP_RESOURCES);
    types.declare_resources(&IDLE_RESOURCES);
    let mut world = world_of(
        &types,
        &EcsRules::with_rules(test_facts_with_l1d(TEST_L1D_BYTES)),
    );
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

/// A system of the core: no flag of presence.
fn core(decl: &'static t3dd_ecs::SystemDecl) -> StepSystem {
    StepSystem {
        decl,
        presence: None,
    }
}

/// Adds a track `name` at 120 steps a second whose steps are the template's with `systems`.
fn add_track(rig: &mut Rig, name: &str, systems: &[StepSystem]) -> TrackId {
    let mut world = idle_world();
    let graph = match StepTemplate::ordinary().assemble(&StepTarget::of(&world), systems) {
        Ok(graph) => graph,
        Err(error) => panic!("the step is assembled: {error}"),
    };
    let compiled = match graph.compile(&rig.scheduler, None) {
        Ok(compiled) => compiled,
        Err(error) => panic!("the step compiles: {error}"),
    };
    let step = match compiled.bind(&mut world) {
        Ok(bound) => bound,
        Err(refused) => panic!("the step is bound: {}", refused.error),
    };
    let graphs = TrackGraphs {
        step,
        service: main_graph(idle_service(&rig.scheduler)),
        more: Vec::new(),
    };
    let spec = spec(name, Rate::whole(120), StepMode::Fixed, false);
    match rig.conductor.add_track(&rig.scheduler, spec, world, graphs) {
        Ok(track) => track,
        Err(error) => panic!("the track was not added: {error}"),
    }
}

/// The state of `track`.
fn state_of(rig: &Rig, track: TrackId) -> TrackState {
    match rig.conductor.tracks().get(track) {
        Some(track) => track.state,
        None => panic!("no track {track}"),
    }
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

/// Cycles at the instant of each step from the first, `steps` of them: each step due is
/// played and taken back before the next.
fn play_steps(rig: &mut Rig, start: Nanos, steps: u64) {
    for step in 0..steps {
        rig.settle(Nanos(start.0 + step * STEP_120));
    }
}

#[test]
fn clock_reader_keeps_awake() {
    within(|| {
        let mut rig = Rig::new(2, &FrameSettings::default());
        let start = rig.conductor.time();
        let reads_the_clock = add_track(&mut rig, "l5.clock", &[core(&CLOCK_READER)]);
        let reads_a_level = add_track(&mut rig, "l5.level", &[core(&LEVEL_READER)]);
        let kept = add_track(&mut rig, "l5.kept", &[core(&LEVEL_READER), core(&KEEPER)]);
        play_steps(&mut rig, start, 12);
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
fn skipped_ticks_change_nothing() {
    within(|| {
        let mut rig = Rig::new(2, &FrameSettings::default());
        let start = rig.conductor.time();
        let raising = [core(&ECHO_LEVEL), core(&RAISE_LEVEL)];
        let sleeps = add_track(&mut rig, "l5.sleeps", &raising);
        let kept = add_track(
            &mut rig,
            "l5.played",
            &[core(&ECHO_LEVEL), core(&RAISE_LEVEL), core(&KEEPER)],
        );
        play_steps(&mut rig, start, PLAYED_STEPS);
        // The track kept awake played every step; the other slept once its steps wrote nothing.
        assert_eq!(steps_of(&rig, kept), PLAYED_STEPS);
        let slept = steps_of(&rig, sleeps);
        assert!(slept < PLAYED_STEPS, "{slept}");
        assert!(matches!(state_of(&rig, sleeps), TrackState::Asleep { .. }));
        // The steps it skipped changed nothing: both worlds are the same, at the top.
        assert_eq!(levels_of(&mut rig, sleeps), (LEVEL_TOP, LEVEL_TOP));
        assert_eq!(levels_of(&mut rig, kept), (LEVEL_TOP, LEVEL_TOP));
    });
}

#[test]
fn wake_at_wakes_on_tick() {
    within(|| {
        let mut rig = Rig::new(2, &FrameSettings::default());
        let probe = Arc::new(Probe::default());
        let service = idle_service(&rig.scheduler);
        let track = rig.add_track("l5.wake_at", Rate::whole(120), false, &probe, service);
        let start = rig.conductor.time();
        rig.settle(start);
        assert_eq!(probe.steps_of(track), vec![0]);
        // Asleep after its first step, until the step 9.
        let until = TickIndex(9);
        let after = TickIndex(until.0 + 1);
        let (due, due_after) = match rig.conductor.tracks_mut().get_mut(track) {
            Some(sim) => {
                sim.state = TrackState::Asleep {
                    since: sim.clock.next_tick(),
                    until: Some(until),
                };
                (sim.clock.due_at(until), sim.clock.due_at(after))
            }
            None => panic!("no track"),
        };
        // Up to its instant, nothing plays; at it, the step 9 plays: the steps between were
        // skipped, and the simulated time moved on as if they were played.
        rig.settle(Nanos(due.0 - 1));
        assert_eq!(probe.steps_of(track), vec![0]);
        rig.settle(due);
        assert_eq!(probe.steps_of(track), vec![0, 9]);
        assert_eq!(state_of(&rig, track), TrackState::Awake);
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
fn wake_after_duration_is_cadence_independent() {
    // Half a second asked from the start of a step, at three rates: the step given starts at
    // the same instant at each, the first at or after the instant asked; the same at a replay.
    let half_second = NS_PER_SECOND / 2;
    let mut instants = Vec::new();
    for hz in [60, 120, 144] {
        let anchor = RateAnchor::at_birth(Rate::whole(hz));
        for from in [0, 1, 7, 1_000] {
            let start = tick_start(anchor, TickIndex(from));
            let tick = tick_after_duration(anchor, start, half_second);
            let at = tick_start(anchor, tick);
            assert!(at.0 >= start.0 + half_second, "{hz} {from}");
            assert!(
                tick_start(anchor, TickIndex(tick.0 - 1)).0 < start.0 + half_second,
                "{hz} {from}"
            );
            assert_eq!(
                tick,
                tick_after_duration(anchor, start, half_second),
                "a replay"
            );
            instants.push((from, at.0 - start.0));
        }
    }
    // Every rate divides half a second here: the step starts exactly half a second later.
    assert!(
        instants.iter().all(|&(_, after)| after == half_second),
        "{instants:?}"
    );
    // At a rate that does not divide it, the step is the first that starts after it.
    let anchor = RateAnchor::at_birth(Rate::whole(7));
    let tick = tick_after_duration(anchor, tick_start(anchor, TickIndex(0)), half_second);
    assert_eq!(tick, TickIndex(4));
}

#[test]
fn equal_wake_at_order_is_fixed() {
    within(|| {
        let mut runs = Vec::new();
        for systems in [
            [core(&EARLY_CALL), core(&LATE_CALL)],
            [core(&LATE_CALL), core(&EARLY_CALL)],
        ] {
            locked(&CALLED).clear();
            let mut rig = Rig::new(2, &FrameSettings::default());
            let start = rig.conductor.time();
            let track = add_track(&mut rig, "l5.called", &systems);
            play_steps(&mut rig, start, CALLED_BACK_AT + 2);
            // A system called back keeps its track awake to its step.
            assert_eq!(state_of(&rig, track), TrackState::Awake);
            runs.push(locked(&CALLED).clone());
        }
        // Both called back at their step, in the order of the graph, whatever the order of
        // their declaration.
        let expected = vec![("early", CALLED_BACK_AT), ("late", CALLED_BACK_AT)];
        assert_eq!(runs, vec![expected.clone(), expected]);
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
        let counted = allocation_counter::measure(|| {
            for _ in 0..PLAYED_STEPS / 100 {
                // Asleep until three steps on, then woken at that step's instant.
                let Some(sim) = rig.conductor.tracks_mut().get_mut(track) else {
                    return;
                };
                let until = TickIndex(sim.clock.next_tick().0 + 3);
                sim.state = TrackState::Asleep {
                    since: sim.clock.next_tick(),
                    until: Some(until),
                };
                now = sim.clock.due_at(until);
                rig.cycle(now);
                rig.settle(now);
                rounds += 1;
            }
        });
        assert_eq!(rounds, PLAYED_STEPS / 100);
        assert_eq!(counted.count_total, 0, "{counted:?}");
        assert!(now > start);
    });
}
