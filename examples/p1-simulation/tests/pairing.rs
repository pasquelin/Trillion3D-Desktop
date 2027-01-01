//! The role `local_pair` from end to end in the host of the game
//! (`docs/specs/P1-coeur-du-moteur/094-boucle-d-image-retour-en-arriere/001-boucle-d-image-retour-en-arriere.md`):
//! the program starts with two worlds, the authority born beside the main track and the main track
//! its mirror; the module of the game is installed once, and each world makes the rules of the swarm
//! itself. Paused on a common step then resumed, the pair plays on: the resume compares the two
//! worlds and refuses two that differ. `frame.pairing.destroy` then leaves the main track alone.

#![cfg(feature = "multiplayer-test")]

mod common;

use std::sync::Mutex;
use std::sync::atomic::{AtomicU32, Ordering};

use p1_simulation::world_demo;
use t3dd_base::sync::MutexThroughPoison;
use t3dd_base::{HostKind, HostSet};
use t3dd_command::Registry;
use t3dd_module::PresentModule;

use self::common::{
    Folder, Served, answer, ask_stop, nothing_at_stop, present, run_to_its_stop, started,
};

/// Fixed (test): the services the test waits for, over all its phases, before it gives up.
const GIVE_UP_AFTER: u32 = 3000;

/// Fixed (test): the steps the pair plays before its pause, and again after its resume.
const PLAYED: u64 = 30;

/// Where the test is.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
enum Phase {
    /// The pair forms and plays.
    Plays,
    /// Its pause was asked: both worlds stop on one step.
    Pauses,
    /// Its resume was asked from this step: the worlds were compared.
    Resumes(u64),
    /// Its end was asked.
    Ends,
    /// The main track plays alone.
    Alone,
}

static PHASE: Mutex<Phase> = Mutex::new(Phase::Plays);

static SERVICES: AtomicU32 = AtomicU32::new(0);

/// What `frame.pairing.status` answers.
fn pairs(commands: &Registry) -> Vec<serde_json::Value> {
    let said = answer(commands, "frame.pairing.status", "{}")
        .unwrap_or_else(|| panic!("the status is read at once"));
    said["result"]["pairs"]
        .as_array()
        .unwrap_or_else(|| panic!("the pairs: {said}"))
        .clone()
}

/// Calls `name`, which must not be refused.
fn asked(commands: &Registry, name: &str, args: &str) {
    if let Some(said) = answer(commands, name, args) {
        assert_eq!(said["status"], "done", "{name}: {said}");
    }
}

/// One phase at a time, at each service.
fn play(commands: &Registry) {
    if SERVICES.fetch_add(1, Ordering::Relaxed) >= GIVE_UP_AFTER {
        return ask_stop(commands);
    }
    let pairs = pairs(commands);
    let mut phase = PHASE.locked();
    let Some(pair) = pairs.first() else {
        if *phase == Phase::Ends {
            *phase = Phase::Alone;
            ask_stop(commands);
        }
        return;
    };
    assert_eq!(pair["mirror"], 0, "the main track is the mirror: {pair}");
    assert_eq!(pair["differing"], 0, "{pair}");
    let (Some(authority), Some(mirror)) = (
        pair["authority_tick"].as_u64(),
        pair["mirror_tick"].as_u64(),
    ) else {
        panic!("the steps of the pair: {pair}");
    };
    match *phase {
        Phase::Plays if authority >= PLAYED => {
            let compared = &pair["compared"];
            assert!(compared["tick"].as_u64().is_some(), "compared: {pair}");
            assert_eq!(compared["parted"], serde_json::json!([]), "{pair}");
            asked(commands, "frame.pause", "{}");
            *phase = Phase::Pauses;
        }
        Phase::Pauses if authority == mirror => {
            asked(commands, "frame.resume", "{}");
            *phase = Phase::Resumes(authority);
        }
        Phase::Resumes(from) if authority >= from + PLAYED => {
            asked(commands, "frame.pairing.destroy", r#"{"pair": 0}"#);
            *phase = Phase::Ends;
        }
        _ => {}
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
fn local_pair_role_starts_a_pair() {
    let folder = Folder::new();
    let (engine, commands) = started(
        &folder,
        &PRESENT,
        &[
            "--set=engine.role=local_pair",
            "--set=frame.pairing.compare=true",
        ],
    );
    drop(commands);
    run_to_its_stop(engine);
    assert_eq!(
        *PHASE.locked(),
        Phase::Alone,
        "the pair formed, played, paused, played on and ended"
    );
}
