//! `start_client` starts the client under Apple's systems, so that no event after it pays for the
//! start. In a program of tests of its own: the start happens once in the life of a process.

#![cfg(all(feature = "instrumentation", target_vendor = "apple"))]

use t3dd_profiling::start_client;
use tracy_client::Client;

/// Not running before the call, running at its return; a second call changes nothing. Fault seen
/// failing: `start_client` empty.
#[test]
fn start_client_leaves_nothing_to_start() {
    assert!(!Client::is_running(), "started before it is asked");
    start_client();
    assert!(Client::is_running(), "left to the first event");
    start_client();
    assert!(Client::is_running());
}
