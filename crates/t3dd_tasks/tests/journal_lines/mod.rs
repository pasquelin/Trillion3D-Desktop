//! The one count of the lines of the journal of the test programs of the crate. Its own module,
//! so that only the programs that read the journal include it.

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
    let mut search = t3dd_journal::test_support::TextSearch::new(text);
    let _ = t3dd_journal::read_after(0, &filter, &mut search);
    search.found
}
