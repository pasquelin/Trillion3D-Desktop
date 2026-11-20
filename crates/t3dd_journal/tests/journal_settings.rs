//! The values of the settings are brought within their bounds, and the history takes its size
//! from them when it is made.
//!
//! One test in its own process: it sets the size of the history before the first drain.

use std::time::Duration;

use t3dd_base::HostProfile;
use t3dd_journal::settings::{
    HISTORY_RECORDS_HIGHEST, HISTORY_RECORDS_LOWEST, MIN_RING_RECORDS_LOWEST,
    OTHER_THREAD_RING_RECORDS_HIGHEST, RINGS_MAX_BYTES_HIGHEST, RINGS_MAX_BYTES_LOWEST,
    THREAD_RING_RECORDS_LOWEST,
};
use t3dd_journal::{
    JournalEntry, JournalFilter, JournalGap, JournalLevel, JournalSettingsValues, JournalSink,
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
fn settings_are_bounded_and_the_history_takes_its_size() {
    let low = JournalSettingsValues {
        thread_ring_records: 0,
        other_thread_ring_records: u32::MAX,
        min_ring_records: 0,
        rings_max_bytes: 0,
        history_records: 0,
        unlisted_level: JournalLevel::Debug,
    };
    let in_force = apply_journal_settings(&low);
    assert_eq!(in_force.thread_ring_records, THREAD_RING_RECORDS_LOWEST);
    assert_eq!(
        in_force.other_thread_ring_records,
        OTHER_THREAD_RING_RECORDS_HIGHEST
    );
    assert_eq!(in_force.min_ring_records, MIN_RING_RECORDS_LOWEST);
    assert_eq!(in_force.rings_max_bytes, RINGS_MAX_BYTES_LOWEST);
    assert_eq!(in_force.history_records, HISTORY_RECORDS_LOWEST);
    assert_eq!(in_force.unlisted_level, JournalLevel::Debug);
    // The least ring is never larger than the ring of a worker.
    let tight = JournalSettingsValues {
        thread_ring_records: 100,
        min_ring_records: 500,
        rings_max_bytes: u64::MAX,
        history_records: u32::MAX,
        ..in_force
    };
    let in_force = apply_journal_settings(&tight);
    assert_eq!(in_force.min_ring_records, 100);
    assert_eq!(in_force.rings_max_bytes, RINGS_MAX_BYTES_HIGHEST);
    assert_eq!(in_force.history_records, HISTORY_RECORDS_HIGHEST);

    // The history is made at the first drain, with the size in force then.
    let mut values = JournalSettingsValues::with_rules(8 << 30, HostProfile::Development);
    values.history_records = HISTORY_RECORDS_LOWEST;
    values.thread_ring_records = 4 * HISTORY_RECORDS_LOWEST;
    apply_journal_settings(&values);
    assert!(register_current_thread().is_ok());
    let written = 2 * HISTORY_RECORDS_LOWEST;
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
    assert_eq!(counted.records, u64::from(HISTORY_RECORDS_LOWEST));
    assert_eq!(report.missed, u64::from(written - HISTORY_RECORDS_LOWEST));
    assert_eq!(report.last, u64::from(written));
}
