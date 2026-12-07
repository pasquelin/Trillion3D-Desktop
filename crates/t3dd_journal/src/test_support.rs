//! What the tests of this crate and of the crates that read the journal share, and nothing the
//! crate ships (docs/regles/07-conventions-rust.md, the section on the test aids shared between
//! crates): two sinks of a read, and the wait for the drains that settle the history.

use core::time::Duration;

use crate::{JournalEntry, JournalGap, JournalSink, drain};

/// Fixed (structure): the drains a settling waits for, each one not overlapping another: the
/// second starts after the first has ended, past any record written before the call.
const SETTLING_DRAINS: u32 = 2;

/// Fixed (structure): the pause after each drain of a settling, so that a drain of another
/// thread of the process ends too.
const SETTLING_PAUSE: Duration = Duration::from_millis(1);

/// What a read of the journal keeps: the text of each message, in the order of the history.
#[derive(Default)]
pub struct Messages(pub Vec<String>);

impl JournalSink for Messages {
    fn record(&mut self, entry: &JournalEntry<'_>) {
        let mut message = String::new();
        if entry.write_message(&mut message).is_ok() {
            self.0.push(message);
        }
    }

    fn gap(&mut self, _gap: &JournalGap) {}
}

/// What a read of the journal counts: the messages that hold `text`.
pub struct TextSearch<'a> {
    /// The text a message must hold.
    pub text: &'a str,
    /// The messages read that hold it.
    pub found: usize,
}

impl<'a> TextSearch<'a> {
    /// A search of `text`, nothing found yet.
    pub fn new(text: &'a str) -> Self {
        Self { text, found: 0 }
    }
}

impl JournalSink for TextSearch<'_> {
    fn record(&mut self, entry: &JournalEntry<'_>) {
        let mut message = String::new();
        if entry.write_message(&mut message).is_ok() && message.contains(self.text) {
            self.found += 1;
        }
    }

    fn gap(&mut self, _gap: &JournalGap) {}
}

/// Drains the journal until two drains of this thread ended one after the other: every record
/// written before the call is then in the history.
pub fn settle() {
    for _ in 0..SETTLING_DRAINS {
        while drain().busy {
            std::thread::yield_now();
        }
        std::thread::sleep(SETTLING_PAUSE);
    }
}
