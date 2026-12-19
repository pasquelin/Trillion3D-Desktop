//! The clock the journal shares is the clock given: `shared_clock` reads its origin, and a
//! record is dated on it (`001-socle-du-moteur-et-reglages/amendements/034-les-cinq-arrets-de-core-l7b-defaut-et-precision.md` point 8 (d)).
//!
//! One test in its own process: the clock of the journal is the process's.

use std::time::Duration;

use t3dd_base::MonotonicClock;
use t3dd_journal::{journal, set_clock, shared_clock};

/// Fixed (test): how long the clock given runs before it is given.
const GIVEN_AHEAD: Duration = Duration::from_millis(20);

#[test]
fn shared_clock_is_the_clock_given() {
    let given = MonotonicClock::start();
    std::thread::sleep(GIVEN_AHEAD);
    assert_eq!(set_clock(given), Ok(()));
    let shared = shared_clock();
    // The same origin: read after the other, never before it, and both past the time it ran.
    let first = given.now();
    let second = shared.now();
    assert!(second >= first, "{second:?} after {first:?}");
    let ahead = t3dd_base::NanoDuration::from_duration(GIVEN_AHEAD).0;
    assert!(second.0 >= ahead, "the shared clock reads the origin given");
    let before = shared.now();
    journal!(info, "test.shared", "dated on the shared clock");
    let after = shared.now();
    t3dd_journal::test_support::drain_until_idle();
    let seen = t3dd_journal::test_support::instants_after(0, Some("test.shared"));
    assert_eq!(seen.len(), 1);
    assert!(before <= seen[0] && seen[0] <= after, "{:?}", seen);
}
