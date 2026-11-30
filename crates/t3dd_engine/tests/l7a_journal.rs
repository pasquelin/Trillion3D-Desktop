//! The journal of a host without a track: its drain is a task of the service, posted by a lot or
//! by the loop on its way to sleep, and the loop asleep is woken by the first record written,
//! which runs no lot. One host in this process: the journal
//! wakes the loop of the host that runs. The host runs on a project of its own, its three
//! folders of the user given as facts (`common::Project`): nothing of the person running the test
//! is read or written.

mod common;

use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};

use self::common::{Project, text, wait_for, wait_for_line};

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
        state.asleep() && !t3dd_journal::any_ring_pending()
    });
    let (lots, wakes) = (state.lots(), state.journal_wakes());
    let text = "a record written while the loop sleeps";
    t3dd_journal::journal!(warn, "engine", "a record written while the loop sleeps");
    wait_for("the wake of the journal", || state.journal_wakes() > wakes);
    wait_for_line(&file, text, || {});
    // Drained off the lots: the loop posted the drain on its way back to sleep.
    assert_eq!(state.lots(), lots, "a wake of the journal runs no lot");
    done.store(true, Ordering::Release);
    waker.wake();
    if serving.join().is_err() {
        panic!("the loop ends");
    }
}
