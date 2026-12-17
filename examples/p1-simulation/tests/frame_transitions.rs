//! Criterion C-2 through the transitions of the loop (docs/design/frame.md §12): once warmed up,
//! the example allocates nothing of the global heap while its main track is paused and plays
//! boundaries alone, resumes, and catches up after a hitch. The counting allocator of `t3dd_alloc`
//! is the global allocator of this program. The hand of the test, a thread of its own, plays the
//! transitions one after the other: each call is made out of every window (a call of a surface
//! reads its JSON and writes its answer, the cost of the surface, not of the loop), then a window
//! opens and spans what the loop does with it for `PHASE`. The whole sequence is played once to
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
use std::sync::Mutex;
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::Duration;

use t3dd_alloc::counting::AllocationWindow;
use t3dd_base::sync::MutexThroughPoison;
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

/// A transition the hand plays: its name, then the command it calls and its arguments, if any.
type Transition = (&'static str, Option<(&'static str, &'static str)>);

/// Fixed (test): the transitions, in their order; `None` lets the loop run as the one before
/// left it. The hitch is asked by `HITCH_NAME`.
const TRANSITIONS: [Transition; 7] = [
    ("steady", None),
    ("pause", Some(("frame.pause", "{}"))),
    ("boundaries alone", None),
    ("resume", Some(("frame.resume", "{}"))),
    (HITCH_NAME, None),
    ("catching up", None),
    ("steady again", None),
];

/// Fixed (test): the name of the transition that holds the service once, so that the steps fall
/// behind and are caught up.
const HITCH_NAME: &str = "hitch";

/// Whether the next lot of service of the main track holds for `HITCH`.
static HITCH_ASKED: AtomicBool = AtomicBool::new(false);

/// What each measured transition allocated, in bytes, in the order of `TRANSITIONS`: reserved
/// before the run.
static ALLOCATED: Mutex<[usize; TRANSITIONS.len()]> = Mutex::new([0; TRANSITIONS.len()]);

/// At each service: the hitch, once, when asked.
fn serve(_commands: &Registry) {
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

/// Plays every transition once; with `measured`, each in a window whose bytes are noted.
fn play(commands: &Registry, measured: bool) {
    for (rank, (name, call)) in TRANSITIONS.iter().enumerate() {
        if *name == HITCH_NAME {
            HITCH_ASKED.store(true, Ordering::Release);
        }
        if let Some((command, args)) = call {
            // Its answer, ready or queued, is the surface's: out of the window.
            let _answered = answer(commands, command, args);
        }
        let window = measured.then(|| AllocationWindow::open(&COUNTING_ALLOCATOR));
        std::thread::sleep(PHASE);
        if let Some(window) = window {
            let bytes = window.allocated_bytes();
            if let Some(place) = ALLOCATED.locked().get_mut(rank) {
                *place = bytes;
            }
        }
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
            play(&commands, false);
            play(&commands, true);
            ask_stop(&commands);
        })
    };
    drop(commands);
    run_to_its_stop(engine);
    if hand.join().is_err() {
        panic!("the hand of the test failed");
    }
    let allocated = *ALLOCATED.locked();
    let allocating: Vec<String> = TRANSITIONS
        .iter()
        .zip(allocated)
        .filter(|(_, bytes)| *bytes > 0)
        .map(|((name, _), bytes)| format!("{name}: {bytes} bytes"))
        .collect();
    assert!(
        allocating.is_empty(),
        "transitions that allocated: {allocating:?}"
    );
}
