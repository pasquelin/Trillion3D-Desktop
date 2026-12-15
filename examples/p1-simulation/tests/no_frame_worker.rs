//! A game set to run on the calling thread alone (`task.frame_workers` at 0, `ordonnanceur.md`
//! §3.24 point 6): the conductor plays its images itself, so the loop goes on and stops on
//! `engine.stop` (`frame.md` §3.5, amendment 34). Bounded in time: a loop that never
//! plays its image fails the test, it never holds it.

mod common;

use std::sync::atomic::{AtomicU32, Ordering};
use std::sync::mpsc;
use std::time::Duration;

use t3dd_command::Registry;
use t3dd_module::PresentModule;

use self::common::{Folder, Served, ask_stop, nothing_at_stop, present, run_to_its_stop, started};

/// Fixed (test): the services of the main track played before the stop is asked, one per image.
const SERVICES: u32 = 8;

/// Fixed (test): the longest the run may take, far above what eight images take on a loaded
/// machine; past it, the loop is held and the test fails.
const BOUND: Duration = t3dd_base::test_support::TEST_WAIT_LIMIT;

/// The services the module of the test was given.
static SERVED_COUNT: AtomicU32 = AtomicU32::new(0);

/// Counts the service, and asks the stop once the services wanted are played.
fn count_then_stop(commands: &Registry) {
    if SERVED_COUNT.fetch_add(1, Ordering::Relaxed) + 1 == SERVICES {
        ask_stop(commands);
    }
}

/// The module of the test.
static SERVED: Served = Served(count_then_stop, nothing_at_stop);

/// Its entry.
static ENTRY: PresentModule = present(&SERVED);

/// The modules of the engine of the test.
static PRESENT: [&PresentModule; 1] = [&ENTRY];

#[test]
fn the_calling_thread_alone_plays_the_images_and_stops() {
    let (done, ended) = mpsc::channel();
    // The engine runs on a thread of its own, so that a loop held never holds the test: past
    // the bound, the test fails, and the process ends with it.
    let run = std::thread::spawn(move || {
        let folder = Folder::new();
        let (engine, _commands) = started(&folder, &PRESENT, &["--set=task.frame_workers=0"]);
        run_to_its_stop(engine);
        let _sent = done.send(());
    });
    // Ended or gone (a panic, said by the join): only the bound past fails here.
    if ended.recv_timeout(BOUND) == Err(mpsc::RecvTimeoutError::Timeout) {
        panic!(
            "the loop on the calling thread alone did not stop within {BOUND:?}: {} services played",
            SERVED_COUNT.load(Ordering::Relaxed)
        );
    }
    if run.join().is_err() {
        panic!("the run of the engine panicked");
    }
    assert!(SERVED_COUNT.load(Ordering::Relaxed) >= SERVICES);
}
