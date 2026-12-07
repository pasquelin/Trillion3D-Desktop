//! The one count of the lines of the journal of the test programs of the crate. Its own module,
//! so that only the programs that read the journal include it.

/// The messages of the journal that hold a text, counted.
struct Counting<'a> {
    text: &'a str,
    count: usize,
}

impl t3dd_journal::JournalSink for Counting<'_> {
    fn record(&mut self, entry: &t3dd_journal::JournalEntry<'_>) {
        let mut message = String::new();
        if entry.write_message(&mut message).is_ok() && message.contains(self.text) {
            self.count += 1;
        }
    }

    fn gap(&mut self, _: &t3dd_journal::JournalGap) {}
}

/// The messages of the journal that hold `text`, on the channel `channel` or on every channel,
/// once the records written so far are drained into its history. A drain that finds another at
/// work moves nothing: it is asked again until one moved them — every record written before its
/// start moves in one drain.
pub fn journal_lines(channel: Option<&'static str>, text: &str) -> usize {
    let filter = t3dd_journal::JournalFilter {
        channel,
        ..t3dd_journal::JournalFilter::ALL
    };
    while t3dd_journal::drain().busy {
        std::thread::yield_now();
    }
    let mut counting = Counting { text, count: 0 };
    let _ = t3dd_journal::read_after(0, &filter, &mut counting);
    counting.count
}
