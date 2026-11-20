//! What the tests that load the journal hard share: a deadline on every wait, and a budget
//! of the rings fixed before any ring exists.

use std::time::Duration;

use t3dd_base::HostProfile;
use t3dd_journal::{JournalSettingsValues, apply_journal_settings};

/// The longest any wait of a test lasts: past it the test fails instead of hanging.
pub const DEADLINE: Duration = Duration::from_secs(120);

/// The budget of the rings, fixed for the test: every ring whole on any machine.
pub const RINGS_BUDGET_BYTES: u64 = 256 << 20;

/// Fixes the budget of the rings before any ring exists.
pub fn fix_the_budget() {
    let values = JournalSettingsValues {
        rings_max_bytes: RINGS_BUDGET_BYTES,
        ..JournalSettingsValues::with_rules(0, HostProfile::Development)
    };
    assert_eq!(
        apply_journal_settings(&values).rings_max_bytes,
        RINGS_BUDGET_BYTES
    );
}
