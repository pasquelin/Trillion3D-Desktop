//! The rule behind the journal setting whose default depends on the machine: a pure
//! function of the facts read at start or given. The facade declares the setting with its
//! rule (`derived(journal_budget_rule, reads = [memory.allowed_bytes])`); a value written in
//! any source replaces the rule.

/// The share of the memory the process may use that the rings of the journal may take: one
/// part in `2^JOURNAL_BUDGET_SHARE_SHIFT`, about 0.1 %, so that the journal never weighs on
/// the memory of the game (`core.md` §9: 96 MiB of 96 GiB, 4 MiB of 4 GiB).
pub(crate) const JOURNAL_BUDGET_SHARE_SHIFT: u32 = 10;

/// The least the rule gives: a tight container still holds the rings of a few threads.
pub(crate) const JOURNAL_BUDGET_FLOOR_BYTES: u64 = 1 << 20;

/// The most the rule gives: past it, a ring per thread of a large machine fits already.
pub(crate) const JOURNAL_BUDGET_CEILING_BYTES: u64 = 256 << 20;

/// `journal.rings_max_bytes`: about 0.1 % of the memory the process may use, between
/// `JOURNAL_BUDGET_FLOOR_BYTES` and `JOURNAL_BUDGET_CEILING_BYTES`.
pub const fn journal_budget_rule(allowed_bytes: u64) -> u64 {
    let share = allowed_bytes >> JOURNAL_BUDGET_SHARE_SHIFT;
    if share < JOURNAL_BUDGET_FLOOR_BYTES {
        JOURNAL_BUDGET_FLOOR_BYTES
    } else if share > JOURNAL_BUDGET_CEILING_BYTES {
        JOURNAL_BUDGET_CEILING_BYTES
    } else {
        share
    }
}

#[cfg(test)]
mod tests {
    use super::{JOURNAL_BUDGET_CEILING_BYTES, JOURNAL_BUDGET_FLOOR_BYTES, journal_budget_rule};

    const MIB: u64 = 1 << 20;
    const GIB: u64 = 1 << 30;

    #[test]
    fn the_budget_follows_the_memory_allowed() {
        // The examples of the design.
        assert_eq!(journal_budget_rule(96 * GIB), 96 * MIB);
        assert_eq!(journal_budget_rule(4 * GIB), 4 * MIB);
        assert_eq!(journal_budget_rule(512 * MIB), JOURNAL_BUDGET_FLOOR_BYTES);
        assert_eq!(journal_budget_rule(512 * GIB), JOURNAL_BUDGET_CEILING_BYTES);
        assert_eq!(journal_budget_rule(0), JOURNAL_BUDGET_FLOOR_BYTES);
        assert_eq!(journal_budget_rule(u64::MAX), JOURNAL_BUDGET_CEILING_BYTES);
    }
}
