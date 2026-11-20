//! No cap on the writers: 300 threads write within a budget of rings cut down to its least;
//! each gets a ring, cut down ones are said, and every record lost is said by a gap.
//!
//! One test in its own process: it sets the sizes of the rings before any ring exists, and no
//! other drain runs while its rings fill.

use std::sync::Barrier;
use std::time::Duration;

use t3dd_base::{ArgValue, HostProfile};
use t3dd_journal::{
    JOURNAL_CHANNEL, JournalEntry, JournalFilter, JournalGap, JournalLevel, JournalSettingsValues,
    JournalSink, RECORD_BYTES, apply_journal_settings, drain, journal, read_after,
    register_current_thread,
};

/// The writers, all alive together.
const THREADS: usize = 300;

/// What the test reads back.
#[derive(Default)]
struct Collected {
    written: Vec<u64>,
    cut_down: Vec<(u64, u64)>,
    gaps: Vec<JournalGap>,
}

impl JournalSink for Collected {
    fn record(&mut self, entry: &JournalEntry<'_>) {
        let values: Vec<u64> = entry
            .message_args()
            .view()
            .values()
            .filter_map(|value| match value {
                ArgValue::Unsigned(value) => Some(value),
                _ => None,
            })
            .collect();
        match entry.channel() {
            Some("test.writers") => self.written.push(values[0]),
            Some(JOURNAL_CHANNEL) => {
                assert_eq!(entry.level(), JournalLevel::Warning);
                self.cut_down.push((values[1], values[2]));
            }
            _ => {}
        }
    }

    fn gap(&mut self, gap: &JournalGap) {
        self.gaps.push(*gap);
    }
}

fn settle() {
    for _ in 0..2 {
        while drain().busy {
            std::thread::yield_now();
        }
        std::thread::sleep(Duration::from_millis(1));
    }
}

#[test]
fn journal_without_a_cap_on_writers() {
    let wanted = 64_u32;
    let least = 16_u32;
    let budget = 256_u64 << 10;
    let mut values = JournalSettingsValues::with_rules(1 << 30, HostProfile::Development);
    values.thread_ring_records = wanted;
    values.other_thread_ring_records = wanted;
    values.min_ring_records = least;
    values.rings_max_bytes = budget;
    let in_force = apply_journal_settings(&values);
    assert_eq!(in_force, values);

    let ready = Barrier::new(THREADS);
    let written = Barrier::new(THREADS);
    std::thread::scope(|scope| {
        for writer in 0..THREADS {
            let (ready, written) = (&ready, &written);
            scope.spawn(move || {
                // Half are registered by the scheduler, half receive a ring at their first
                // record: both kinds are cut down past the budget.
                if writer % 2 == 0 {
                    assert!(register_current_thread().is_ok());
                }
                ready.wait();
                journal!(info, "test.writers", "writer {}", writer as u64);
                // The last writer overflows its ring, which no drain empties meanwhile.
                if writer == THREADS - 1 {
                    for extra in 0..u64::from(wanted) {
                        journal!(info, "test.writers", "writer {}", 1_000_000 + extra);
                    }
                }
                written.wait();
            });
        }
    });
    settle();
    let mut seen = Collected::default();
    read_after(0, &JournalFilter::ALL, &mut seen);

    // Every writer kept its first record: a ring each, none without one.
    let mut firsts: Vec<u64> = seen
        .written
        .iter()
        .copied()
        .filter(|&value| value < 1_000_000)
        .collect();
    firsts.sort_unstable();
    assert_eq!(firsts, (0..THREADS as u64).collect::<Vec<_>>());

    // The budget held a few rings whole; every later one was cut down to the least, and said.
    let whole = budget / (u64::from(wanted) * RECORD_BYTES as u64);
    assert_eq!(seen.cut_down.len() as u64, THREADS as u64 - whole);
    assert!(
        seen.cut_down
            .iter()
            .all(|&(records, asked)| records == u64::from(least) && asked == u64::from(wanted))
    );

    // The overflowing writer: what its ring held came through, the rest is one gap.
    let extras = seen.written.len() - THREADS;
    let lost: u64 = seen.gaps.iter().map(JournalGap::total).sum();
    assert_eq!(extras as u64 + lost, u64::from(wanted));
    assert!(lost > 0);
    assert!(
        seen.gaps
            .iter()
            .all(|gap| gap.thread() != 0 && gap.lost(JournalLevel::Info) == gap.total())
    );
}
