//! The search of a text in the journal, which the tests of the conductor, of the sleep and of
//! the boundary share, on the channel `frame`.

use t3dd_base::test_support::TEST_WAIT_LIMIT;
use t3dd_journal::test_support::{count_after, settle_within};

/// The records of the channel `channel` of the journal numbered past `after` that hold `text`,
/// once every record written before this call is in its history (`t3dd_journal::test_support`,
/// the one search the tests share). Waits for drains, never for a time, but the bound.
pub fn journal_lines_after(after: u64, channel: &str, text: &str) -> usize {
    assert!(
        settle_within(TEST_WAIT_LIMIT),
        "the journal was never drained"
    );
    count_after(after, Some(channel), text).0
}

/// Whether the channel `frame` of the journal holds `text` in a record numbered past `after`,
/// as `journal_lines_after` finds it.
pub fn journal_holds_after(after: u64, text: &str) -> bool {
    journal_lines_after(after, t3dd_frame::CHANNEL, text) > 0
}

/// Whether the channel `frame` of the journal holds `text`, as `journal_holds_after` finds it.
pub fn journal_holds(text: &str) -> bool {
    journal_holds_after(0, text)
}
