//! The journal of a host without a track (docs/design/core.md amendment 25 point 16 (b)): its
//! drain is a task of the service, posted by a lot, and the loop asleep is woken by the first
//! record written. One host in this process: the journal takes the waker of the first host
//! of a process. The host runs on a project of its own, its three folders of the user given as
//! facts (`common::Project`): nothing of the person running the test is read or written.

mod common;

use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};

use self::common::{Project, text, wait_for};

#[test]
fn a_record_wakes_the_loop_asleep_and_is_drained_off_its_lots() {
    let project = Project::new(None);
    let file = project.root.join("journal.log");
    let journal = format!("journal.file={}", text(&file));
    let host = project.launch(
        &[
            "--set",
            &journal,
            "--set",
            "memory.pressure.poll_interval_ms=0",
        ],
        &[],
    );
    let state = Arc::clone(host.state());
    let waker = Arc::clone(host.service_loop_waker());
    let done = Arc::new(AtomicBool::new(false));
    let stop = Arc::clone(&done);
    let serving = std::thread::spawn(move || {
        let mut host = host;
        host.service_loop()
            .run_until(&|_| stop.load(Ordering::Acquire));
    });
    // Asleep, the records of its start drained: nothing is due, no wake waits.
    wait_for("the sleep of the loop", || {
        state.sleeps() >= 1 && !t3dd_journal::any_ring_pending()
    });
    let lots = state.lots();
    let text = "a record written while the loop sleeps";
    t3dd_journal::journal!(warn, "engine", "a record written while the loop sleeps");
    wait_for("the lot the record woke", || state.lots() > lots);
    wait_for("the record in the file of the journal", || {
        std::fs::read_to_string(&file).is_ok_and(|written| written.contains(text))
    });
    done.store(true, Ordering::Release);
    waker.wake();
    if serving.join().is_err() {
        panic!("the loop ends");
    }
}
