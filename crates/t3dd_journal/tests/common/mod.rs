//! What the tests that load the journal hard share: a budget of the rings fixed before any ring
//! exists. Each of their waits is bound by `t3dd_base::test_support::TEST_RUN_LIMIT`, the journal
//! loaded hard.

use t3dd_base::HostProfile;
use t3dd_journal::{JournalSettingsValues, apply_journal_settings};

/// The budget of the rings, fixed for the test: every ring whole on any machine.
pub const RINGS_BUDGET_BYTES: u64 = 256 << 20;

/// Fixes the budget of the rings before any ring exists.
pub fn fix_the_budget() {
    let values = JournalSettingsValues {
        rings_max_bytes: RINGS_BUDGET_BYTES,
        ..JournalSettingsValues::with_rules(0, HostProfile::Development)
    };
    apply_journal_settings(&values);
}
