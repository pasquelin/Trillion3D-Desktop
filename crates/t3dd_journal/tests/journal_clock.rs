//! The clock of the journal is given once, before any record: accepted then, refused after,
//! and the records keep the origin they were written with.
//!
//! One test in its own process: the clock of the journal is the process's.

use std::time::Duration;

use t3dd_base::{HasErrorCode, MonotonicClock, Nanos};
use t3dd_journal::{
    JournalEntry, JournalError, JournalFilter, JournalGap, JournalSink, drain, journal, read_after,
    set_clock,
};

/// The instants of the records of the test's channel.
#[derive(Default)]
struct Instants(Vec<Nanos>);

impl JournalSink for Instants {
    fn record(&mut self, entry: &JournalEntry<'_>) {
        self.0.push(entry.instant());
    }

    fn gap(&mut self, _gap: &JournalGap) {}
}

fn instants() -> Vec<Nanos> {
    for _ in 0..2 {
        while drain().busy {
            std::thread::yield_now();
        }
        std::thread::sleep(Duration::from_millis(1));
    }
    let mut seen = Instants::default();
    let filter = JournalFilter {
        channel: Some("test.clock"),
        ..JournalFilter::ALL
    };
    read_after(0, &filter, &mut seen);
    seen.0
}

#[test]
fn journal_clock_set_once() {
    let given = MonotonicClock::start();
    std::thread::sleep(Duration::from_millis(5));
    assert_eq!(set_clock(given), Ok(()));
    let before = given.now();
    journal!(info, "test.clock", "with the clock given");
    let after = given.now();

    // A second clock, started later: refused, and the origin stays the first one's.
    std::thread::sleep(Duration::from_millis(5));
    let later = MonotonicClock::start();
    let refused = set_clock(later);
    assert_eq!(refused, Err(JournalError::ClockAlreadySet));
    assert_eq!(
        refused.map_err(|error| error.code().as_str()),
        Err("journal.clock_already_set")
    );
    let second_before = given.now();
    journal!(info, "test.clock", "after the refusal");
    // Read right after the record: on the later clock's origin, the record would be under it.
    let later_after = later.now();

    let seen = instants();
    assert_eq!(seen.len(), 2);
    assert!(before <= seen[0] && seen[0] <= after, "{seen:?}");
    // By the second clock's origin, the record would read under 5 ms; by the first, over.
    assert!(seen[1] >= second_before, "{seen:?}");
    assert!(seen[1] > later_after, "{seen:?}");
}
