//! The rule behind the journal setting whose default depends on the machine: a pure
//! function of the facts read at start or given, and of the settings that are its factors.
//! The facade declares the setting with its rule (`derived(journal_budget_rule, reads =
//! [memory.allowed_bytes, journal.rings_memory_fraction, journal.rings_derived_floor_bytes,
//! journal.rings_derived_cap_bytes])`); a value written in any source replaces the rule. No
//! factor is written in the rule: each is a setting, passed in, whose default and bounds are
//! the constants below. The floor and the ceiling take the bounds of
//! `journal.rings_max_bytes` (`settings::RINGS_MAX_BYTES_LOWEST`,
//! `settings::RINGS_MAX_BYTES_HIGHEST`): the rule never leaves the bounds of what it gives.

use t3dd_base::MIB;

/// Setting default (journal.rings_memory_fraction): the share of the memory the process may
/// use that the rings of the journal may take, one part in 1 024, about 0.1 %, so that the
/// journal never weighs on the memory of the game (`docs/specs/P1-coeur-du-moteur/001-socle-du-moteur-et-reglages/001-core-sommaire-et-validation.md` §9: 96 MiB of 96 GiB, 4 MiB of
/// 4 GiB); share of `journal.rings_max_bytes`.
pub const DEFAULT_RINGS_MEMORY_FRACTION: f64 = 1.0 / 1024.0;
/// Setting bound (journal.rings_memory_fraction): one part in 65 536, the least share.
pub const RINGS_MEMORY_FRACTION_LOWEST: f64 = 1.0 / 65536.0;
/// Setting bound (journal.rings_memory_fraction): one part in 16, the most share.
pub const RINGS_MEMORY_FRACTION_HIGHEST: f64 = 1.0 / 16.0;

/// Setting default (journal.rings_derived_floor_bytes): 1 MiB, the least the rule gives: a
/// tight container still holds the rings of a few threads (floor of
/// `journal.rings_max_bytes`, within its bounds).
pub const DEFAULT_RINGS_DERIVED_FLOOR_BYTES: u64 = MIB;

/// Setting default (journal.rings_derived_cap_bytes): 256 MiB, the most the rule gives: past
/// it, a ring per thread of a large machine fits already (ceiling of
/// `journal.rings_max_bytes`, within its bounds). Refused under the floor, by the
/// declaration.
pub const DEFAULT_RINGS_DERIVED_CAP_BYTES: u64 = 256 * MIB;

/// `journal.rings_max_bytes`: the share `fraction` (`journal.rings_memory_fraction`) of the
/// memory the process may use, the fraction of a byte dropped, between `floor_bytes`
/// (`journal.rings_derived_floor_bytes`) and `cap_bytes` (`journal.rings_derived_cap_bytes`).
pub const fn journal_budget_rule(
    allowed_bytes: u64,
    fraction: f64,
    floor_bytes: u64,
    cap_bytes: u64,
) -> u64 {
    // As a real, `allowed_bytes` keeps every byte up to 2^53, and the conversion back drops
    // the fraction of a byte. At the default share, a power of two, the product is exact up
    // to 2^53 bytes, so the share is the integer division; past it, the share is over 2^43
    // bytes, far above the highest ceiling (4 GiB).
    let share = (allowed_bytes as f64 * fraction) as u64;
    if share < floor_bytes {
        floor_bytes
    } else if share > cap_bytes {
        cap_bytes
    } else {
        share
    }
}

#[cfg(test)]
mod tests {
    use t3dd_base::{GIB, KIB, MIB};

    use super::{
        DEFAULT_RINGS_DERIVED_CAP_BYTES, DEFAULT_RINGS_DERIVED_FLOOR_BYTES,
        DEFAULT_RINGS_MEMORY_FRACTION, RINGS_MEMORY_FRACTION_HIGHEST, RINGS_MEMORY_FRACTION_LOWEST,
        journal_budget_rule,
    };
    use crate::settings::{RINGS_MAX_BYTES_HIGHEST, RINGS_MAX_BYTES_LOWEST};

    /// The rule with the defaults of its factors.
    fn by_default(allowed_bytes: u64) -> u64 {
        journal_budget_rule(
            allowed_bytes,
            DEFAULT_RINGS_MEMORY_FRACTION,
            DEFAULT_RINGS_DERIVED_FLOOR_BYTES,
            DEFAULT_RINGS_DERIVED_CAP_BYTES,
        )
    }

    #[test]
    fn the_budget_follows_the_memory_allowed() {
        // The examples of the design.
        assert_eq!(by_default(96 * GIB), 96 * MIB);
        assert_eq!(by_default(4 * GIB), 4 * MIB);
        assert_eq!(by_default(512 * MIB), DEFAULT_RINGS_DERIVED_FLOOR_BYTES);
        assert_eq!(by_default(512 * GIB), DEFAULT_RINGS_DERIVED_CAP_BYTES);
        assert_eq!(by_default(0), DEFAULT_RINGS_DERIVED_FLOOR_BYTES);
        assert_eq!(by_default(u64::MAX), DEFAULT_RINGS_DERIVED_CAP_BYTES);
    }

    /// At the defaults of its factors, the rule gives what the shift by ten bits gave, on
    /// every size from bytes to past 2^53, where the real loses its last digits.
    #[test]
    fn the_defaults_give_the_share_of_one_in_1024() {
        let floor = DEFAULT_RINGS_DERIVED_FLOOR_BYTES;
        let cap = DEFAULT_RINGS_DERIVED_CAP_BYTES;
        let sizes = (0..u64::BITS)
            .flat_map(|bits| [1_u64 << bits, (1_u64 << bits) - 1, (1_u64 << bits) + 1])
            .chain([96 * GIB + 12_345, 3 * GIB + 1_023, u64::MAX, (1 << 53) + 1]);
        for allowed in sizes {
            assert_eq!(
                by_default(allowed),
                (allowed >> 10).clamp(floor, cap),
                "{allowed}"
            );
        }
    }

    /// Whatever its three factors within their bounds, a ceiling never under the floor (the
    /// declaration refuses it), and whatever the memory allowed, the rule stays within the
    /// bounds of `journal.rings_max_bytes`, the setting it gives the default of.
    #[test]
    fn the_budget_stays_within_its_bounds_at_the_extremes() {
        let (least, most) = (RINGS_MAX_BYTES_LOWEST, RINGS_MAX_BYTES_HIGHEST);
        let fractions = [
            RINGS_MEMORY_FRACTION_LOWEST,
            DEFAULT_RINGS_MEMORY_FRACTION,
            RINGS_MEMORY_FRACTION_HIGHEST,
        ];
        // The floor and the ceiling take the bounds of `journal.rings_max_bytes`.
        let floors = [least, DEFAULT_RINGS_DERIVED_FLOOR_BYTES, most];
        let caps = [least, DEFAULT_RINGS_DERIVED_CAP_BYTES, most];
        let allowed_sizes = [0, 1, MIB, 128 * MIB, GIB, 8 * GIB, 512 * GIB, u64::MAX];
        for allowed in allowed_sizes {
            for fraction in fractions {
                for floor in floors {
                    for cap in caps.into_iter().filter(|&cap| cap >= floor) {
                        let budget = journal_budget_rule(allowed, fraction, floor, cap);
                        assert!(
                            (least..=most).contains(&budget),
                            "{budget} bytes for {allowed} allowed, {fraction}, {floor}, {cap}"
                        );
                    }
                }
            }
        }
    }

    /// Each factor changes what the rule gives.
    #[test]
    fn each_factor_changes_the_budget() {
        let floor = DEFAULT_RINGS_DERIVED_FLOOR_BYTES;
        let cap = DEFAULT_RINGS_DERIVED_CAP_BYTES;
        // A share of one in 16 of 1 GiB: 64 MiB, where one in 1 024 gives the floor.
        assert_eq!(journal_budget_rule(GIB, 1.0 / 16.0, floor, cap), 64 * MIB);
        assert_eq!(by_default(GIB), floor);
        // A lower floor lets the share through: half a GiB in 1 024 parts is 512 KiB, under
        // the default floor, above the least floor.
        assert_eq!(
            journal_budget_rule(
                GIB / 2,
                DEFAULT_RINGS_MEMORY_FRACTION,
                RINGS_MAX_BYTES_LOWEST,
                cap
            ),
            512 * KIB
        );
        // A lower ceiling holds a large machine under it.
        assert_eq!(
            journal_budget_rule(96 * GIB, DEFAULT_RINGS_MEMORY_FRACTION, floor, 8 * MIB),
            8 * MIB
        );
    }
}
