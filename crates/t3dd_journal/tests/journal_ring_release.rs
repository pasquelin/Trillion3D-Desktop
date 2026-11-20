//! A thread that registers and ends without writing a record gives its ring back: its end
//! marks the ring for the next drain, which finds it empty and abandoned. A request for the
//! file of the journal asks for a drain too.
//!
//! One test in its own process: it counts the rings given back.

use std::time::{Duration, Instant};

use t3dd_journal::{any_ring_pending, drain, register_current_thread, set_journal_file};

/// The longest the test waits for the ring to be given back.
const DEADLINE: Duration = Duration::from_secs(60);

#[test]
fn a_thread_that_never_wrote_gives_its_ring_back() {
    // Nothing yet: no ring, nothing to drain.
    assert!(!any_ring_pending());
    std::thread::scope(|scope| {
        scope.spawn(|| assert!(register_current_thread().is_ok()));
    });
    // The thread ended: its ring asks for the drain that gives it back.
    assert!(any_ring_pending());
    let started = Instant::now();
    let mut released = 0;
    while released == 0 {
        assert!(
            started.elapsed() < DEADLINE,
            "the ring was never given back"
        );
        released += drain().rings_released;
        std::thread::yield_now();
    }
    assert_eq!(released, 1);
    assert!(!any_ring_pending());
    assert_eq!(drain().rings_released, 0);

    // A request for the file asks for a drain at once, which applies it.
    set_journal_file(None);
    assert!(any_ring_pending());
    drain();
    assert!(!any_ring_pending());
}
