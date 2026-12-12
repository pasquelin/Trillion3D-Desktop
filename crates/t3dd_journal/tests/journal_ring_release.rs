//! The ring of a thread that ended is given back: its end marks the ring for the next drain,
//! which gives it back once it reads that the thread ended. The end's mark never falls on an
//! entry given back already, so no ring is left asking for a drain. A request for the file of
//! the journal asks for a drain too.
//!
//! One test in its own process: it counts the rings given back.

use core::sync::atomic::{AtomicBool, Ordering};
use std::time::{Duration, Instant};

use t3dd_journal::{any_ring_pending, drain, journal, register_current_thread, set_journal_file};

/// The longest the test waits for a ring to be given back.
const DEADLINE: Duration = t3dd_base::test_support::TEST_WAIT_LIMIT;

/// The threads born and ended while a drain runs beside them.
const LIVES: u32 = 200;

/// Drains, as the loop does, only when a ring asks for it, until `rings` more rings were given
/// back: they come back by the mark of their thread's end alone. Fails past the deadline.
fn drain_until_released(rings: u32) {
    let started = Instant::now();
    let mut released = 0;
    while released < rings {
        assert!(
            started.elapsed() < DEADLINE,
            "{released} of {rings} rings given back; a ring asks for a drain: {}",
            any_ring_pending()
        );
        if any_ring_pending() {
            released += drain().rings_released;
        }
        std::thread::yield_now();
    }
    assert_eq!(released, rings);
}

#[test]
fn the_ring_of_an_ended_thread_is_given_back() {
    // Nothing yet: no ring, nothing to drain.
    assert!(!any_ring_pending());
    // A thread that never wrote: joined, its local storage is gone, and its ring asks for
    // the drain that gives it back.
    let ended = std::thread::spawn(|| assert!(register_current_thread().is_ok())).join();
    assert!(ended.is_ok());
    assert!(any_ring_pending());
    drain_until_released(1);
    assert!(!any_ring_pending());
    assert_eq!(drain().rings_released, 0);

    // Threads born, writing and ending while a drain runs beside them: every ring comes
    // back, and none is left asking for a drain once all are back.
    let draining = AtomicBool::new(true);
    let released = std::thread::scope(|scope| {
        let drainer = scope.spawn(|| {
            let mut released = 0;
            while draining.load(Ordering::Acquire) {
                released += drain().rings_released;
            }
            released
        });
        let lived = (0..LIVES).all(|life| {
            std::thread::spawn(move || {
                journal!(info, "test.release", "life {}", life);
            })
            .join()
            .is_ok()
        });
        // The drain stops before any check: a failed thread fails the test, never hangs it.
        draining.store(false, Ordering::Release);
        let drained = drainer.join();
        assert!(lived, "a thread failed");
        let Ok(released) = drained else {
            panic!("the drain thread failed");
        };
        released
    });
    drain_until_released(LIVES - released);
    for _ in 0..2 {
        drain();
        std::thread::sleep(Duration::from_millis(1));
    }
    assert!(
        !any_ring_pending(),
        "a ring asks for a drain with nothing to give"
    );

    // A request for the file asks for a drain at once, which applies it.
    set_journal_file(None);
    assert!(any_ring_pending());
    drain();
    assert!(!any_ring_pending());
}
