//! The one count of the lines of the journal of the test programs of the crate. Its own module,
//! so that only the programs that read the journal include it.

/// The messages of the journal that hold `text`, on the channel `channel` or on every channel,
/// once the records written so far are in its history (`settle`).
pub fn journal_lines(channel: Option<&'static str>, text: &str) -> usize {
    t3dd_journal::test_support::settle();
    t3dd_journal::test_support::count_after(0, channel, text).0
}
