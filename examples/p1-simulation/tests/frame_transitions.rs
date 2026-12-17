//! Criterion C-2 through the transitions of the loop (docs/design/frame.md §12): once warmed up,
//! the example allocates nothing of the global heap while its main track is paused and plays
//! boundaries alone, resumes, and catches up after a hitch. The counting allocator of `t3dd_alloc`
//! is the global allocator of this program. The hand of the test, a thread of its own, plays the
//! transitions one after the other, each in a window opened before its call and closed `PHASE`
//! after it: a call that changes the loop allocates no more than the same call where it changes
//! nothing (a pause of a paused track, a resume of a running one), which measures the cost of
//! the surface — its arguments read, its answer written — beside it. The whole sequence is played once to
//! warm up — each transition meets its first use there — then again, measured. The services of
//! the background are turned off by setting, as the guards of C-2 turn them off.
//!
//! Not here yet, each named in frame.md amendment 70 with the lot that adds it back: the change of
//! the rate of the output (60, 240, then 60 images a second), which waits for the declaration of
//! `frame.output.rate_hz` and the stage of trial; `frame.step` and the change of the time scale,
//! which allocate now (the probe of the scheduler names `frame.step.boundary`, 640 bytes for the
//! end of the steps of the call, and `frame.service.settings_publication`, about 2 000 bytes for
//! each change of a setting); the module of the game, whose births and ends make
//! `frame.step.close` and `frame.step.publish` allocate now and then (ecs.md amendment 83 point 4).

mod common;

use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::Duration;

use t3dd_alloc::counting::AllocationWindow;
use t3dd_command::Registry;
use t3dd_module::PresentModule;

use self::common::{
    Folder, Served, answer, ask_stop, nothing_at_stop, present, run_to_its_stop, started,
};

t3dd_alloc::install_counting_allocator!();

/// Fixed (test): how long the loop runs with what a transition left before the window closes:
/// a few dozen steps at the rate of the track, many boundaries alone in a pause.
const PHASE: Duration = Duration::from_millis(250);

/// Fixed (test): how long the hitch holds the lot of service of the main track: more than a few
/// steps, less than the delay the loop catches up without dropping time (frame.md §3.6).
const HITCH: Duration = Duration::from_millis(50);

/// What a transition calls, if anything: the command and its arguments.
type Call = Option<(&'static str, &'static str)>;

/// A transition the hand plays: its name, what it calls, and, for a call that changes the loop,
/// the name of the transition that calls the same command where it changes nothing (its
/// measure of the surface).
type Transition = (&'static str, Call, Option<&'static str>);

/// Fixed (test): the transitions, in their order; `None` lets the loop run as the one before
/// left it. The hitch is asked by `HITCH_NAME`. Each window opens before the call of its
/// transition, so that nothing the loop does with the call can come before it: the window of a
/// call that changes the loop holds the cost of the surface (the arguments read, the answer
/// written), which the same call that changes nothing measures beside it, and no more.
const TRANSITIONS: [Transition; 9] = [
    ("steady", None, None),
    (
        "pause",
        Some(("frame.pause", "{}")),
        Some("pause, paused already"),
    ),
    ("pause, paused already", Some(("frame.pause", "{}")), None),
    ("boundaries alone", None, None),
    (
        "resume",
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
];

/// Fixed (test): the name of the transition that holds the service once, so that the steps fall
/// behind and are caught up.
const HITCH_NAME: &str = "hitch";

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

/// The modules of the engine of the test.
static PRESENT: [&PresentModule; 1] = [&ENTRY];

/// Plays every transition once; with `measured`, each in a window opened before its call: what
/// each allocated, in bytes, in the order of `TRANSITIONS` (nothing counted without
/// `measured`).
fn play(commands: &Registry, measured: bool) -> [usize; TRANSITIONS.len()] {
    let mut allocated = [0; TRANSITIONS.len()];
    for ((name, call, _), place) in TRANSITIONS.iter().zip(&mut allocated) {
        if *name == HITCH_NAME {
            HITCH_ASKED.store(true, Ordering::Release);
        }
        let window = measured.then(|| AllocationWindow::open(&COUNTING_ALLOCATOR));
        if let Some((command, args)) = call {
            let _answered = answer(commands, command, args);
        }
        std::thread::sleep(PHASE);
        if let Some(window) = window {
            *place = window.allocated_bytes();
        }
    }
    allocated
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
    let (engine, commands) = started(
        &folder,
        &PRESENT,
        &[
            "--set=memory.pressure.poll_interval_ms=0",
            "--set=task.throttle.probe=off",
        ],
    );
    let hand = {
        let commands = Arc::clone(&commands);
        std::thread::spawn(move || {
            let stop = StopAtEnd(commands);
            let _warm_up = play(&stop.0, false);
            play(&stop.0, true)
        })
    };
    drop(commands);
    run_to_its_stop(engine);
    let Ok(allocated) = hand.join() else {
        panic!("the hand of the test failed");
    };
    // A window without a call allocates nothing; a window whose call changes the loop allocates
    // no more than the same call that changes nothing, the cost of the surface.
    let bytes_of = |name: &str| {
        TRANSITIONS
            .iter()
            .zip(allocated)
            .find(|((named, _, _), _)| *named == name)
            .map_or(0, |(_, bytes)| bytes)
    };
    let allocating: Vec<String> = TRANSITIONS
        .iter()
        .zip(allocated)
        .filter_map(|((name, call, surface), bytes)| {
            let allowed = match (call, surface) {
                (None, _) => 0,
                (Some(_), Some(surface)) => bytes_of(surface),
                (Some(_), None) => return None,
            };
            (bytes > allowed).then(|| format!("{name}: {bytes} bytes, {allowed} for its surface"))
        })
        .collect();
    assert!(
        allocating.is_empty(),
        "transitions that allocated: {allocating:?}; every window: {allocated:?}"
    );
}
