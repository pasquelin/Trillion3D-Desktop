//! With no clock given, the clock the journal shares is the one its first record started:
//! `shared_clock` reads the origin of that record, and a clock given afterwards is refused
//! (`001-socle-du-moteur-et-reglages/amendements/034-les-cinq-arrets-de-core-l7b-defaut-et-precision.md` point 8 (d)).
//!
//! One test in its own process: the clock of the journal is the process's.

use t3dd_base::MonotonicClock;
use t3dd_journal::{JournalError, journal, set_clock, shared_clock};

#[test]
fn shared_clock_is_the_clock_of_the_first_record() {
    journal!(info, "test.shared", "the first record starts the clock");
    let shared = shared_clock();
    let after = shared.now();
    t3dd_journal::test_support::drain_until_idle();
    let seen = t3dd_journal::test_support::instants_after(0, Some("test.shared"));
    assert_eq!(seen.len(), 1);
    // The record was dated on the shared clock: not after a read of it that came later.
    assert!(seen[0] <= after, "{:?} after {after:?}", seen);
    assert_eq!(
        set_clock(MonotonicClock::start()),
        Err(JournalError::ClockAlreadySet)
    );
}
