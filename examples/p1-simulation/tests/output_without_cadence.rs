//! No cadence, no output (spec 343, point 2): with `frame.output.rate_hz` empty, the module of the
//! game adds no stage of trial, so nothing holds the main track. It plays past
//! `frame.pipeline.max_pending_ticks` steps, and a command served at the boundary of a step
//! (`setting.coverage.check`) gets its answer.

mod common;

use std::sync::Mutex;
use std::sync::atomic::{AtomicU32, Ordering};

use p1_simulation::{output_stage, world_demo};
use t3dd_base::sync::MutexThroughPoison;
use t3dd_base::{HostKind, HostSet};
use t3dd_command::test_support::KeptAnswers;
use t3dd_command::{CallRequest, CallTicket, InvocationId, Registry, Status};
use t3dd_module::PresentModule;

use self::common::{
    Folder, Served, answer, ask_stop, nothing_at_stop, person, present, run_to_its_stop, started,
};

/// Fixed (test): the services after which the test gives up.
const GIVE_UP_AFTER: u32 = 3_600;

/// Fixed (test): the cadence of the output left empty, over the project of the example.
const NO_CADENCE: &str = "--set=frame.output.rate_hz=null";

/// What the test saw of the main track once the call was made: the steps played, the bound of
/// the steps pending, and the stages of output.
static SEEN: Mutex<Option<(u64, u64, usize)>> = Mutex::new(None);

/// The call of `setting.coverage.check`, once made, and the answers taken on the way.
static CALLED: Mutex<Option<(InvocationId, KeptAnswers)>> = Mutex::new(None);

/// The status of its answer.
static ANSWERED: Mutex<Option<Status>> = Mutex::new(None);

/// The services of the module of the tests so far.
static SERVICES: AtomicU32 = AtomicU32::new(0);

/// The steps played by the main track, the bound of its steps pending, and the stages of output,
/// as `frame.status` says them.
fn main_track(commands: &Registry) -> Option<(u64, u64, usize)> {
    let status = answer(commands, "frame.status", "{}")?;
    let track = &status["result"]["tracks"][0];
    let played = track["steps_played"].as_str()?.parse().ok()?;
    let bound = track["max_pending_ticks"].as_u64()?;
    let outputs = status["result"]["outputs"].as_array()?.len();
    Some((played, bound, outputs))
}

/// At each service: once the main track played past its bound of steps pending, calls the
/// command of the boundary; then takes its answer and asks the stop.
fn play(commands: &Registry) {
    if SERVICES.fetch_add(1, Ordering::Relaxed) >= GIVE_UP_AFTER {
        return ask_stop(commands);
    }
    let mut called = CALLED.locked();
    if let Some((invocation, kept)) = called.as_mut() {
        if let Some(envelope) = kept.take(commands, *invocation) {
            *ANSWERED.locked() = Some(envelope.status);
            ask_stop(commands);
        }
        return;
    }
    let Some((played, bound, outputs)) = main_track(commands) else {
        return;
    };
    if played <= bound {
        return;
    }
    *SEEN.locked() = Some((played, bound, outputs));
    match commands.call(
        &mut person(),
        CallRequest::json("setting.coverage.check", "{}"),
    ) {
        CallTicket::Queued(invocation) => *called = Some((invocation, KeptAnswers::default())),
        CallTicket::Ready(envelope) => {
            *ANSWERED.locked() = Some(envelope.status);
            ask_stop(commands);
        }
    }
}

static SERVED: Served = Served(play, nothing_at_stop);

static ENTRY: PresentModule = present(&SERVED);

static GAME: PresentModule = PresentModule::new(
    world_demo::MODULE_NAME,
    &[],
    HostSet::of(&[HostKind::Game]),
    &world_demo::MODULE,
);

static PRESENT: [&PresentModule; 2] = [&GAME, &ENTRY];

#[test]
fn without_a_cadence_no_stage_holds_the_main_track() {
    let folder = Folder::new();
    let (engine, commands) = started(&folder, &PRESENT, &[NO_CADENCE]);
    drop(commands);
    run_to_its_stop(engine);
    let (played, bound, outputs) =
        (*SEEN.locked()).unwrap_or_else(|| panic!("the main track played past its bound"));
    assert!(played > bound, "{played} steps played, bound {bound}");
    assert_eq!(outputs, 0, "no cadence, no output");
    assert!(
        output_stage::last_served().is_none(),
        "no stage of trial was deposited"
    );
    let status =
        (*ANSWERED.locked()).unwrap_or_else(|| panic!("setting.coverage.check got its answer"));
    assert_ne!(
        status,
        Status::Failed,
        "the command of the boundary answered"
    );
}
