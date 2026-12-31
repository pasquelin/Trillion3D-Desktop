//! Criterion C-2 through the transitions of the loop (design
//! `docs/specs/P1-coeur-du-moteur/002-boucle-d-image/`, §12; spec 092): once warmed up,
//! the example allocates nothing of the global heap while its main track is paused and plays
//! boundaries alone, resumes, and catches up after a hitch. The counting allocator of `t3dd_alloc`
//! is the global allocator of this program. The hand of the test, a thread of its own, plays the
//! transitions one after the other, each in a window opened before its call and closed `PHASE`
//! after it: a window allocates no more than the cost of the surface of its call — its arguments
//! read, the envelope of its answer made — measured without the loop, in short windows around
//! the call alone where it changes nothing (a pause of a paused track, a resume of a running
//! one); a window without a call, nothing. The whole sequence is played
//! a few times to warm up (`WARM_UP_PLAYS`) — each transition meets its first use there — then
//! again, measured. The
//! services of the background are turned off by setting, as the guards of C-2 turn them off.
//!
//! The transitions also step the paused track (`frame.step`), halve the time scale and bring it
//! back, and move the cadence of the output stage of trial from 60 to 240 then back to 60 images
//! a second; the module of the game runs throughout, its movers born and ended at each step and
//! shown by the stage. The window of `frame.step` holds the surface of its call and no more: the
//! boundary holds its answer in a spare envelope of the track, made before. The next call the
//! gate admits, `frame.resume` here, makes that spare again on the thread of its caller, never in
//! the loop: its window may hold, besides its surface, the bytes of one spare envelope (spec 343,
//! point 5). The hand gives no envelope back; a source that does pays nothing.

mod common;

use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::Duration;

use p1_simulation::world_demo;
use t3dd_alloc::counting::AllocationWindow;
use t3dd_base::{HostKind, HostSet};
use t3dd_command::Registry;
use t3dd_command::test_support::spare_envelope_bytes;
use t3dd_module::PresentModule;

use self::common::{
    Folder, Served, answer, ask_stop, nothing_at_stop, present, run_to_its_stop, started,
};

t3dd_alloc::install_counting_allocator!();

/// Fixed (test): how long the loop runs with what a transition left before the window closes:
/// a few dozen steps at the rate of the track, many boundaries alone in a pause.
const PHASE: Duration = Duration::from_millis(250);

/// Fixed (test): the arguments of the launch. The services of the background off (the watch of
/// the memory pressure, the probe of the throttle), as the guards of C-2 turn them off; and the
/// cadence the output starts at and comes back to, so that the warm-up and the measured play draw
/// the same images and no lane of the slots meets its first steps of a slower output in the
/// measured play.
const LAUNCH: [&str; 3] = [
    "--set=frame.output.rate_hz=60",
    "--set=memory.pressure.poll_interval_ms=0",
    "--set=task.throttle.probe=off",
];

/// Fixed (test): how long the hitch holds the lot of service of the main track: more than a few
/// steps, less than the delay the loop catches up without dropping time (design
/// `002-boucle-d-image`, §3.6).
const HITCH: Duration = Duration::from_millis(50);

/// Fixed (test): the windows around a call alone, without the loop that follows it, that measure
/// the cost of the surface of a call: the least of them is that cost, an allocation of the loop
/// that falls by chance in one of them never in all.
const SURFACE_SAMPLES: usize = 5;

/// What a transition calls, if anything: the command and its arguments.
type Call = Option<(&'static str, &'static str)>;

/// A transition the hand plays: its name, what it calls, and, for a call that changes the loop,
/// the name of the transition that calls the same command where it changes nothing, which
/// measures the cost of its surface.
type Transition = (&'static str, Call, Option<&'static str>);

/// Fixed (test): the transitions, in their order; `None` lets the loop run as the one before
/// left it. The hitch is asked by `HITCH_NAME`. Each window opens before the call of its
/// transition, so that nothing the loop does with the call can come before it. Its call adds the
/// cost of the surface (the arguments read, the envelope of the answer made), measured by the
/// same call where it changes nothing, in short windows around that call alone, without the loop
/// (`SURFACE_SAMPLES`): a window may hold that cost, and no more, whether its call changes the
/// loop or not.
const TRANSITIONS: [Transition; 18] = [
    ("steady", None, None),
    (
        "pause",
        Some(("frame.pause", "{}")),
        Some("pause, paused already"),
    ),
    ("pause, paused already", Some(("frame.pause", "{}")), None),
    ("boundaries alone", None, None),
    (STEP_NAME, Some(STEP_CALL), None),
    ("step, then boundaries alone", None, None),
    (
        SPARE_MADE_AGAIN_AT,
        Some(("frame.resume", "{}")),
        Some("resume, running already"),
    ),
    (
        "resume, running already",
        Some(("frame.resume", "{}")),
        None,
    ),
    (HITCH_NAME, None, None),
    ("catching up", None, None),
    ("steady again", None, None),
    (
        "time scale halved",
        Some((
            "setting.set",
            r#"{"name": "frame.time_scale", "value": 0.5}"#,
        )),
        Some("time scale halved already"),
    ),
    (
        "time scale halved already",
        Some((
            "setting.set",
            r#"{"name": "frame.time_scale", "value": 0.5}"#,
        )),
        None,
    ),
    (
        "time scale back",
        Some((
            "setting.set",
            r#"{"name": "frame.time_scale", "value": 1.0}"#,
        )),
        Some("time scale halved already"),
    ),
    (
        "output at 60 already",
        Some((
            "setting.set",
            r#"{"name": "frame.output.rate_hz", "value": 60}"#,
        )),
        None,
    ),
    (
        "output at 240",
        Some((
            "setting.set",
            r#"{"name": "frame.output.rate_hz", "value": 240}"#,
        )),
        Some("output at 60 already"),
    ),
    (
        "output back at 60",
        Some((
            "setting.set",
            r#"{"name": "frame.output.rate_hz", "value": 60}"#,
        )),
        Some("output at 60 already"),
    ),
    ("output steady", None, None),
];

/// Fixed (test): the plays of the whole sequence before the one measured. The lanes of the slots
/// grow to the most a step of the swarm writes, and the spares to the most a lot holds in flight:
/// the steps of a `frame.step` and of a catch-up fall in lots whose sizes follow the timing of the
/// machine, so a few plays reach those marks where one may miss them.
const WARM_UP_PLAYS: usize = 3;

/// Fixed (test): the name of the transition that holds the service once, so that the steps fall
/// behind and are caught up.
const HITCH_NAME: &str = "hitch";

/// Fixed (test): the name of the transition that plays steps of the paused track.
const STEP_NAME: &str = "step";

/// Fixed (test): the name of the transition whose call is the first the gate admits after the one
/// whose answer the boundary held (`STEP_CALL`): the gate makes again, for it, the spare envelope
/// that boundary took.
const SPARE_MADE_AGAIN_AT: &str = "resume";

/// Fixed (test): what it calls: a second of steps at 120 a second, in a few lots.
const STEP_CALL: (&str, &str) = ("frame.step", r#"{"steps": 30}"#);

/// Fixed (test): the name of the transition before which the surface of `STEP_CALL` is measured,
/// on the running track: there the call is refused at the next boundary, after its windows, and
/// no step is played.
const STEP_SURFACE_AT: &str = "steady";

/// Whether the next lot of service of the main track holds for `HITCH`.
static HITCH_ASKED: AtomicBool = AtomicBool::new(false);

/// At each service: the answers of the calls of the hand taken out of the queue, then the
/// hitch, once, when asked.
fn serve(commands: &Registry) {
    while commands.take_outbound().is_some() {}
    if HITCH_ASKED.swap(false, Ordering::AcqRel) {
        std::thread::sleep(HITCH);
    }
}

/// The module of the tests, which holds the hitch.
static SERVED: Served = Served(serve, nothing_at_stop);

/// Its entry.
static ENTRY: PresentModule = present(&SERVED);

/// The module of the game, whose movers are born and end at each step, and which serves the
/// output stage of trial.
static GAME: PresentModule = PresentModule::new(
    world_demo::MODULE_NAME,
    &[],
    HostSet::of(&[HostKind::Game]),
    &world_demo::MODULE,
);

/// The modules of the engine of the test.
static PRESENT: [&PresentModule; 2] = [&GAME, &ENTRY];

/// What a measured play gave, in the order of `TRANSITIONS`: the bytes of each window, and, for
/// a call that changes nothing, the cost of its surface (0 for the others).
type Measures = ([usize; TRANSITIONS.len()], [usize; TRANSITIONS.len()]);

/// Plays every transition once; with `measured`, each in a window opened before its call, and,
/// before the window of a call that changes nothing, the cost of its surface (nothing counted
/// without `measured`).
fn play(commands: &Registry, measured: bool) -> Measures {
    let mut allocated = [0; TRANSITIONS.len()];
    let mut surfaces = [0; TRANSITIONS.len()];
    let mut step_surface = 0;
    for (rank, (name, call, partner)) in TRANSITIONS.iter().enumerate() {
        if *name == HITCH_NAME {
            HITCH_ASKED.store(true, Ordering::Release);
        }
        if measured && *name == STEP_SURFACE_AT {
            step_surface = surface(commands, STEP_CALL);
            // The calls of the measure refused before the window of the transition opens.
            std::thread::sleep(PHASE);
        }
        if measured
            && partner.is_none()
            && let Some(call) = call
        {
            let measure = if *name == STEP_NAME {
                // The call of the steps alone: its boundary takes a spare of the track.
                step_surface
            } else {
                surface(commands, *call)
            };
            if let Some(place) = surfaces.get_mut(rank) {
                *place = measure;
            }
            // The calls of the measure applied before the window of the transition opens.
            std::thread::sleep(PHASE);
        }
        let window = measured.then(|| AllocationWindow::open(&COUNTING_ALLOCATOR));
        if let Some((command, args)) = call {
            let _answered = answer(commands, command, args);
        }
        std::thread::sleep(PHASE);
        if let (Some(window), Some(place)) = (window, allocated.get_mut(rank)) {
            *place = window.allocated_bytes();
        }
    }
    (allocated, surfaces)
}

/// The cost of the surface of `call`: the least of the windows around the call alone, without the
/// loop.
fn surface(commands: &Registry, (command, args): (&str, &str)) -> usize {
    (0..SURFACE_SAMPLES)
        .map(|_| {
            let window = AllocationWindow::open(&COUNTING_ALLOCATOR);
            let _answered = answer(commands, command, args);
            window.allocated_bytes()
        })
        .min()
        .unwrap_or(0)
}

/// Asks the stop of the engine when dropped: the hand that panics does not leave the run waiting
/// for a stop nobody asks.
struct StopAtEnd(Arc<Registry>);

impl Drop for StopAtEnd {
    fn drop(&mut self) {
        ask_stop(&self.0);
    }
}

#[test]
fn frame_transitions_allocate_nothing() {
    let folder = Folder::new();
    let (engine, commands) = started(&folder, &PRESENT, &LAUNCH);
    let hand = {
        let commands = Arc::clone(&commands);
        std::thread::spawn(move || {
            let stop = StopAtEnd(commands);
            for _ in 0..WARM_UP_PLAYS {
                let _warm_up = play(&stop.0, false);
            }
            play(&stop.0, true)
        })
    };
    drop(commands);
    run_to_its_stop(engine);
    let Ok((allocated, surfaces)) = hand.join() else {
        panic!("the hand of the test failed");
    };
    // A window without a call allocates nothing; a window with a call, no more than the cost of
    // the surface of that call, measured without the loop by the call that changes nothing, and
    // the spare envelope the gate makes again after a call held.
    let surface_of = |name: &str| {
        TRANSITIONS
            .iter()
            .zip(surfaces)
            .find(|((named, _, _), _)| *named == name)
            .map_or(0, |(_, bytes)| bytes)
    };
    let allocating: Vec<String> = TRANSITIONS
        .iter()
        .zip(allocated.iter().zip(surfaces))
        .filter_map(|((name, call, partner), (bytes, surface))| {
            let allowed = match (call, partner) {
                (None, _) => 0,
                (Some(_), Some(partner)) => surface_of(partner),
                (Some(_), None) => surface,
            };
            let allowed = if *name == SPARE_MADE_AGAIN_AT {
                allowed + spare_envelope_bytes()
            } else {
                allowed
            };
            (*bytes > allowed).then(|| format!("{name}: {bytes} bytes, {allowed} allowed"))
        })
        .collect();
    assert!(
        allocating.is_empty(),
        "transitions that allocated: {allocating:?}; every window: {allocated:?}; surfaces: \
         {surfaces:?}"
    );
}
