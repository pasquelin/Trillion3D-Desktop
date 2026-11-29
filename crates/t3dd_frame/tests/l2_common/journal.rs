//! The search of a text in the journal, which the tests of the conductor, of the sleep and of
//! the boundary share.

use std::time::Instant;

use super::INNER_LIMIT;

/// The drains a search waits for, each one not overlapping another drain: the second starts
/// after the first has ended, past the instant of any record written before the search, which
/// the cut of the first could equal.
const DRAINS_BEFORE_SEARCH: u32 = 2;

/// The count of the messages of the journal that hold a text.
struct TextSearch<'a> {
    text: &'a str,
    found: usize,
}

impl t3dd_journal::JournalSink for TextSearch<'_> {
    fn record(&mut self, entry: &t3dd_journal::JournalEntry<'_>) {
        let mut message = String::new();
        if entry.write_message(&mut message).is_ok() && message.contains(self.text) {
            self.found += 1;
        }
    }

    fn gap(&mut self, _: &t3dd_journal::JournalGap) {}
}

/// The records of the channel `channel` of the journal numbered past `after` that hold `text`,
/// once every record written before this call is in its history: drains that each found no
/// other at work moved them there. Waits for those drains, never for a time.
pub fn journal_lines_after(after: u64, channel: &str, text: &str) -> usize {
    let started = Instant::now();
    let mut drained = 0;
    while drained < DRAINS_BEFORE_SEARCH {
        assert!(
            started.elapsed() < INNER_LIMIT,
            "the journal was never drained"
        );
        if t3dd_journal::drain().busy {
            std::thread::yield_now();
        } else {
            drained += 1;
        }
    }
    let filter = t3dd_journal::JournalFilter {
        channel: Some(channel),
        ..t3dd_journal::JournalFilter::ALL
    };
    let mut search = TextSearch { text, found: 0 };
    let _ = t3dd_journal::read_after(after, &filter, &mut search);
    search.found
}

/// Whether the channel `frame` of the journal holds `text` in a record numbered past `after`,
/// as `journal_lines_after` finds it.
pub fn journal_holds_after(after: u64, text: &str) -> bool {
    journal_lines_after(after, "frame", text) > 0
}

/// Whether the channel `frame` of the journal holds `text`, as `journal_holds_after` finds it.
pub fn journal_holds(text: &str) -> bool {
    journal_holds_after(0, text)
}
