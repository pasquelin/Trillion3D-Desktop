//! The values of the settings are put in force as they are given, and the history takes its
//! size from them when it is made.
//!
//! One test in its own process: it sets the size of the history before the first drain.

use std::time::Duration;

use t3dd_base::HostProfile;
use t3dd_journal::settings::HISTORY_RECORDS_LOWEST;
use t3dd_journal::{
    JournalEntry, JournalFilter, JournalGap, JournalSettingsValues, JournalSink,
    apply_journal_settings, drain, journal, read_after, register_current_thread,
};

/// Counts what a read gives.
#[derive(Default)]
struct Counted {
    records: u64,
}

impl JournalSink for Counted {
    fn record(&mut self, _entry: &JournalEntry<'_>) {
        self.records += 1;
    }

    fn gap(&mut self, _gap: &JournalGap) {}
}

#[test]
fn values_are_put_in_force_as_given_and_the_history_takes_its_size() {
    // The registry checks the values: the journal brings none back within its bounds. A
    // history smaller than the lowest bound of its setting is made at the size given.
    let history_records = HISTORY_RECORDS_LOWEST / 4;
    let mut values = JournalSettingsValues::with_rules(8 << 30, HostProfile::Development);
    values.history_records = history_records;
    values.thread_ring_records = 4 * HISTORY_RECORDS_LOWEST;
    apply_journal_settings(&values);

    // The history is made at the first drain, with the size in force then.
    assert!(register_current_thread().is_ok());
    let written = 2 * history_records;
    for record in 0..written {
        journal!(info, "test.settings", "{}", record);
    }
    for _ in 0..2 {
        while drain().busy {
            std::thread::yield_now();
        }
        std::thread::sleep(Duration::from_millis(1));
    }
    let mut counted = Counted::default();
    let report = read_after(0, &JournalFilter::ALL, &mut counted);
    assert_eq!(counted.records, u64::from(history_records));
    assert_eq!(report.missed, u64::from(written - history_records));
    assert_eq!(report.last, u64::from(written));
}
