//! With no clock given, the clock the journal shares is the one its first record started:
//! `shared_clock` reads the origin of that record, and a clock given afterwards is refused
//! (`core.md` amendment 35 point 8 (d)).
//!
//! One test in its own process: the clock of the journal is the process's.

use t3dd_base::{MonotonicClock, Nanos};
use t3dd_journal::{
    JournalEntry, JournalError, JournalFilter, JournalGap, JournalSink, drain, journal, read_after,
    set_clock, shared_clock,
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

#[test]
fn shared_clock_is_the_clock_of_the_first_record() {
    journal!(info, "test.shared", "the first record starts the clock");
    let shared = shared_clock();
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
    // The record was dated on the shared clock: not after a read of it that came later.
    assert!(seen.0[0] <= after, "{:?} after {after:?}", seen.0);
    assert_eq!(
        set_clock(MonotonicClock::start()),
        Err(JournalError::ClockAlreadySet)
    );
}
