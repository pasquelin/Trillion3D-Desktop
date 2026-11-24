//! A record written before any clock is given starts the journal's own clock: a clock given
//! afterwards is refused, and the records keep the origin of the first.
//!
//! One test in its own process: the clock of the journal is the process's.

use std::time::Duration;

use t3dd_base::{MonotonicClock, Nanos};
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

/// The pause between the first record and the clock given later, in nanoseconds.
const PAUSE_NS: u64 = 5_000_000;

#[test]
fn a_clock_given_after_a_first_record_is_refused() {
    // Started before the journal's own clock: it reads more than the journal at any time.
    let earlier = MonotonicClock::start();
    journal!(info, "test.clock_after", "starts the journal's clock");
    std::thread::sleep(Duration::from_nanos(PAUSE_NS));
    let later = MonotonicClock::start();
    assert_eq!(set_clock(later), Err(JournalError::ClockAlreadySet));
    journal!(info, "test.clock_after", "after the refusal");
    let ceiling = earlier.now();

    for _ in 0..2 {
        while drain().busy {
            std::thread::yield_now();
        }
        std::thread::sleep(Duration::from_millis(1));
    }
    let mut seen = Instants::default();
    let filter = JournalFilter {
        channel: Some("test.clock_after"),
        ..JournalFilter::ALL
    };
    read_after(0, &filter, &mut seen);
    let seen = seen.0;
    assert_eq!(seen.len(), 2);
    assert!(seen[0] <= seen[1], "{seen:?}");
    // The second record is 5 ms past the journal's origin: not on the later clock's origin.
    assert!(seen[1].0 >= PAUSE_NS, "{seen:?}");
    assert!(seen[1] <= ceiling, "{seen:?}");
}
