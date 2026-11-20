//! No cap on the writers: 300 threads write within a budget of rings; each gets a ring. Past
//! the budget a ring is cut down to the least, or, at the least already, goes past it: both
//! are said, and every ring not said fits in the budget. Every record lost is said by a gap.
//!
//! One test in its own process: it sets the sizes of the rings before any ring exists, and no
//! other drain runs while its rings fill.

use std::collections::HashMap;
use std::sync::Barrier;
use std::time::Duration;

use t3dd_base::{ArgValue, HostProfile};
use t3dd_journal::{
    JOURNAL_CHANNEL, JournalEntry, JournalFilter, JournalGap, JournalLevel, JournalSettingsValues,
    JournalSink, NO_THREAD, RECORD_BYTES, apply_journal_settings, drain, journal, read_after,
    register_current_thread,
};

/// The writers, all alive together.
const THREADS: usize = 300;

/// The first value of the extra records of the writer that overflows its ring.
const EXTRA: u64 = 1_000_000;

/// What a note of the journal says of a ring.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
enum Note {
    /// Cut down to `records` instead of `asked`.
    CutDown { records: u64, asked: u64 },
    /// At its least, `records`, past the budget.
    PastBudget { records: u64 },
}

/// What the test reads back.
#[derive(Default)]
struct Collected {
    /// The value of each record of the writers, and the thread that wrote it.
    written: Vec<(u64, u32)>,
    /// The notes on the rings, by thread.
    notes: HashMap<u64, Note>,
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
            Some("test.writers") => self.written.push((values[0], entry.thread())),
            Some(JOURNAL_CHANNEL) => {
                assert_eq!(entry.level(), JournalLevel::Warning);
                let note = match values[..] {
                    [_, records, asked, _] => Note::CutDown { records, asked },
                    [_, records, _] => Note::PastBudget { records },
                    _ => panic!("a note of an unknown form: {values:?}"),
                };
                assert!(self.notes.insert(values[0], note).is_none());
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
    // A worker's ring is cut down past the budget; any other thread's ring is at its least
    // already, and goes past the budget whole.
    let wanted = 64_u32;
    let least = 16_u32;
    let budget = 256_u64 << 10;
    let mut values = JournalSettingsValues::with_rules(1 << 30, HostProfile::Development);
    values.thread_ring_records = wanted;
    values.other_thread_ring_records = least;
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
                // record.
                if writer % 2 == 0 {
                    assert!(register_current_thread().is_ok());
                }
                ready.wait();
                journal!(info, "test.writers", "writer {}", writer as u64);
                // The last writer overflows its ring, which no drain empties meanwhile.
                if writer == THREADS - 1 {
                    for extra in 0..u64::from(wanted) {
                        journal!(info, "test.writers", "writer {}", EXTRA + extra);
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
    let mut threads: Vec<(u64, u32)> = seen
        .written
        .iter()
        .copied()
        .filter(|&(value, _)| value < EXTRA)
        .collect();
    threads.sort_unstable();
    let writers: Vec<u64> = threads.iter().map(|&(writer, _)| writer).collect();
    assert_eq!(writers, (0..THREADS as u64).collect::<Vec<_>>());

    // Each ring past the budget is said, by the note its kind takes; the rings not said fit
    // in the budget together.
    let record_bytes = RECORD_BYTES as u64;
    let mut unsaid_bytes = 0;
    for &(writer, thread) in &threads {
        let worker = writer % 2 == 0;
        match seen.notes.get(&u64::from(thread)) {
            None if worker => unsaid_bytes += u64::from(wanted) * record_bytes,
            None => unsaid_bytes += u64::from(least) * record_bytes,
            Some(note) if worker => assert_eq!(
                *note,
                Note::CutDown {
                    records: u64::from(least),
                    asked: u64::from(wanted)
                }
            ),
            Some(note) => assert_eq!(
                *note,
                Note::PastBudget {
                    records: u64::from(least)
                }
            ),
        }
    }
    assert!(
        unsaid_bytes <= budget,
        "{unsaid_bytes} bytes of rings not said"
    );
    let cut_down = seen
        .notes
        .values()
        .filter(|note| matches!(note, Note::CutDown { .. }))
        .count();
    assert!(cut_down > 0, "no ring cut down");
    assert!(
        seen.notes.len() > cut_down,
        "no ring past the budget at its least"
    );

    // The overflowing writer: what its ring held came through, the rest is one gap.
    let extras = seen.written.len() - THREADS;
    let lost: u64 = seen.gaps.iter().map(JournalGap::total).sum();
    assert_eq!(extras as u64 + lost, u64::from(wanted));
    assert!(lost > 0);
    assert!(
        seen.gaps
            .iter()
            .all(|gap| gap.thread() != NO_THREAD && gap.lost(JournalLevel::Info) == gap.total())
    );
}
