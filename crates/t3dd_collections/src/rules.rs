//! The rules behind the name settings whose default depends on the machine: pure functions
//! of the facts read at start or given. The facade declares each setting with its rule
//! (`derived(rule, reads = [facts])`); a value written in any source replaces the rule.

/// The fewest shards the interning table takes (`name.intern_shards`): the lower bound of
/// the setting, one table for every name.
pub const INTERN_SHARDS_MIN: u32 = 1;

/// The most shards the interning table takes (`name.intern_shards`): the upper bound of the
/// setting. Past it, two loaders already meet rarely; more shards would only cost memory.
pub const INTERN_SHARDS_MAX: u32 = 256;

/// `name.intern_shards`: the power of two at or above the processing units the process may
/// use (16 for 12 units, 2 for 2), between `INTERN_SHARDS_MIN` and `INTERN_SHARDS_MAX`. The
/// loaders run on the workers: a shard per worker makes them meet rarely.
pub const fn intern_shards_rule(available_processing_units: u32) -> u32 {
    // Zero units, unknown, rounds up to one shard as one unit does.
    let shards = match available_processing_units.checked_next_power_of_two() {
        Some(shards) if shards <= INTERN_SHARDS_MAX => shards,
        _ => INTERN_SHARDS_MAX,
    };
    if shards < INTERN_SHARDS_MIN {
        INTERN_SHARDS_MIN
    } else {
        shards
    }
}

#[cfg(test)]
mod tests {
    use super::{INTERN_SHARDS_MAX, INTERN_SHARDS_MIN, intern_shards_rule};

    #[test]
    fn shards_follow_the_processing_units() {
        assert_eq!(intern_shards_rule(0), INTERN_SHARDS_MIN);
        assert_eq!(intern_shards_rule(1), INTERN_SHARDS_MIN);
        assert_eq!(intern_shards_rule(2), 2);
        assert_eq!(intern_shards_rule(12), 16);
        assert_eq!(intern_shards_rule(16), 16);
        assert_eq!(intern_shards_rule(256), INTERN_SHARDS_MAX);
        assert_eq!(intern_shards_rule(300), INTERN_SHARDS_MAX);
        assert_eq!(intern_shards_rule(u32::MAX), INTERN_SHARDS_MAX);
    }
}
