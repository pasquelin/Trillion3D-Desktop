//! The client of an instrumented program under Apple's systems is made once, by the first call of
//! the crate, whatever the thread. In a program of tests of its own: the start happens once in
//! the life of a process.

#![cfg(all(feature = "instrumentation", target_vendor = "apple"))]

use std::sync::Barrier;
use std::thread;

use t3dd_profiling::cpu_zone;
use tracy_client::Client;

/// Fixed (test): the threads that open their first zone at the same time.
const THREADS: usize = 16;

/// Nothing starts the client before the crate asks it, neither the load of the program nor a
/// thread of the client itself: the two makers the client library lets meet, a second client
/// stopping the process. Then the first zones of `THREADS` threads, opened together, all find the
/// one client.
#[test]
fn the_first_zones_of_many_threads_start_one_client() {
    assert!(
        !Client::is_running(),
        "the client started before the first call of the crate"
    );
    let together = Barrier::new(THREADS);
    thread::scope(|scope| {
        for _ in 0..THREADS {
            scope.spawn(|| {
                together.wait();
                let _zone = cpu_zone!("test first zone");
                assert!(Client::is_running(), "a zone opened without its client");
            });
        }
    });
}
