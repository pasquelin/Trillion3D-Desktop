//! The clock the journal shares is the clock given: `shared_clock` reads its origin, and a
//! record is dated on it (`core.md` amendment 35 point 8 (d)).
//!
//! One test in its own process: the clock of the journal is the process's.

use std::time::Duration;

use t3dd_base::{MonotonicClock, Nanos};
use t3dd_journal::{
    JournalEntry, JournalFilter, JournalGap, JournalSink, drain, journal, read_after, set_clock,
    shared_clock,
};

/// Fixed (test): how long the clock given runs before it is given.
const GIVEN_AHEAD: Duration = Duration::from_millis(20);

/// The instants of the records of the test's channel.
#[derive(Default)]
struct Instants(Vec<Nanos>);

impl JournalSink for Instants {
    fn record(&mut self, entry: &JournalEntry<'_>) {
        self.0.push(entry.instant());
    }

    fn gap(&mut self, _gap: &JournalGap) {}
}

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
    let ahead = u64::try_from(GIVEN_AHEAD.as_nanos()).unwrap_or(u64::MAX);
    assert!(second.0 >= ahead, "the shared clock reads the origin given");
    let before = shared.now();
    journal!(info, "test.shared", "dated on the shared clock");
    let after = shared.now();
    while drain().busy {
        std::thread::yield_now();
    }
    let mut seen = Instants::default();
    let filter = JournalFilter {
        channel: Some("test.shared"),
        ..JournalFilter::ALL
    };
    read_after(0, &filter, &mut seen);
    assert_eq!(seen.0.len(), 1);
    assert!(before <= seen.0[0] && seen.0[0] <= after, "{:?}", seen.0);
}
