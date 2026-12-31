//! The values of the settings are put in force as they are given, and the history takes its
//! size from them when it is made.
//!
//! One test in its own process: it sets the size of the history before the first drain.

use t3dd_base::HostProfile;
use t3dd_journal::settings::HISTORY_RECORDS_LOWEST;
use t3dd_journal::test_support::settle;
use t3dd_journal::{
    JournalFilter, JournalLevel, JournalSettingsValues, apply_journal_settings, journal,
    register_current_thread,
};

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
    settle();
    let (counted, report) = t3dd_journal::test_support::count_matching(0, &JournalFilter::ALL);
    assert_eq!(Some(counted), usize::try_from(history_records).ok());
    assert_eq!(report.missed, u64::from(written - history_records));
    assert_eq!(report.last, u64::from(written));

    // The level of a channel the journal does not know is put in force too: at `error`, a
    // warning of such a channel is left out, an error kept.
    apply_journal_settings(&JournalSettingsValues {
        unlisted_level: JournalLevel::Error,
        ..values
    });
    journal!(warn, "test.settings.unlisted", "left out");
    journal!(error, "test.settings.unlisted", "kept");
    settle();
    let (unlisted, _) =
        t3dd_journal::test_support::count_after(report.last, Some("test.settings.unlisted"), "");
    assert_eq!(unlisted, 1);
}
