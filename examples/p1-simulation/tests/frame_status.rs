//! `frame.status` answers through the registry of the host of the example (`docs/specs/P1-coeur-du-moteur/001-socle-du-moteur-et-reglages/001-core-sommaire-et-validation.md`
//! amendment 25 point 289, amendment 30 point 6 (c)): the set of the loop inscribed, the reader
//! of the board published, the board given to the conductor, which writes the main track there.

mod common;

use t3dd_command::Registry;
use t3dd_module::PresentModule;

use self::common::{
    Folder, Served, answer, ask_stop, nothing_at_stop, present, run_to_its_stop, started,
};

/// Nothing at a service: the test reads the board once the run ended.
fn nothing(_commands: &Registry) {}

/// The module of the tests, served without doing anything.
static SERVED: Served = Served(nothing, nothing_at_stop);

/// Its entry.
static ENTRY: PresentModule = present(&SERVED);

/// The modules of the engine of the test.
static PRESENT: [&PresentModule; 1] = [&ENTRY];

#[test]
fn frame_status_answers_through_the_host_registry() {
    let folder = Folder::new();
    let (engine, commands) = started(&folder, &PRESENT, &[]);
    ask_stop(&commands);
    run_to_its_stop(engine);
    let status = answer(&commands, "frame.status", "{}")
        .unwrap_or_else(|| panic!("frame.status answers at once"));
    assert!(
        status["result"]["tracks"]
            .as_array()
            .is_some_and(|tracks| !tracks.is_empty()),
        "{status}"
    );
}
