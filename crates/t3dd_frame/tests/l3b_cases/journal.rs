//! What the journal holds: the lines of a channel that hold a text, counted once every record
//! written before the count is in the history.

use t3dd_journal::{JournalEntry, JournalFilter, JournalGap, JournalSink};

use crate::l2_common::wait_for;

/// The lines a read keeps that hold a text.
struct Holding<'a> {
    text: &'a str,
    found: usize,
}

impl JournalSink for Holding<'_> {
    fn record(&mut self, entry: &JournalEntry<'_>) {
        let mut message = String::new();
        if entry.write_message(&mut message).is_ok() && message.contains(self.text) {
            self.found += 1;
        }
    }

    fn gap(&mut self, _: &JournalGap) {}
}

/// The lines of the channel `channel` that hold `text`: first a drain of the rings into the
/// history, asked again while another drain is at work, so that every record written before
/// the call is counted.
pub(crate) fn lines_with(channel: &str, text: &str) -> usize {
    wait_for("a drain of the journal", || !t3dd_journal::drain().busy);
    let filter = JournalFilter {
        channel: Some(channel),
        ..JournalFilter::ALL
    };
    let mut holding = Holding { text, found: 0 };
    let _ = t3dd_journal::read_after(0, &filter, &mut holding);
    holding.found
}
