//! The lines of the history of the journal that say a text, as the tests of the start read
//! them: written once, for the programs that include it.

/// The lines of a read of the history that say `text`.
struct Saying<'a> {
    text: &'a str,
    lines: Vec<String>,
}

impl t3dd_journal::JournalSink for Saying<'_> {
    fn record(&mut self, entry: &t3dd_journal::JournalEntry<'_>) {
        let mut line = String::new();
        let _written = entry.write_line(&mut line);
        if line.contains(self.text) {
            self.lines.push(line);
        }
    }

    fn gap(&mut self, _gap: &t3dd_journal::JournalGap) {}
}

/// The lines of the whole history of the journal that say `text`, in order.
pub fn lines_saying(text: &str) -> Vec<String> {
    let mut saying = Saying {
        text,
        lines: Vec::new(),
    };
    t3dd_journal::read_after(0, &t3dd_journal::JournalFilter::ALL, &mut saying);
    saying.lines
}
