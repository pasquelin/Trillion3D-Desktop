//! The rules behind the memory settings whose default depends on the machine: pure
//! functions of the facts read at start or given, and of the settings that are their
//! factors. The facade declares each setting with its rule (`derived(rule, reads = [facts,
//! settings])`); a value written in any source replaces the rule. No factor is written in a
//! rule: each is a setting, passed in, whose default is a constant below.

use t3dd_base::{GIB, MIB};

use crate::budget::DeviceClass;
use crate::settings::{DirectMinBytes, Prefault};

/// Setting default (memory.arena.initial_pages): the first chunk of a task arena is four
/// pages; the arena grows by itself afterwards, the start only spares its first growths
/// (factor of `memory.arena.initial_bytes`).
pub const DEFAULT_ARENA_INITIAL_PAGES: u32 = 4;

/// Setting default (memory.pool.default_block_pages): a pool block is four pages by default
/// (factor of `memory.pool.default_block_bytes`).
pub const DEFAULT_POOL_DEFAULT_BLOCK_PAGES: u32 = 4;

/// Setting default (memory.block.direct_min_pages): a direct block is at least 128 pages, for
/// machines with large pages (factor of `memory.block.direct_min_bytes`).
pub const DEFAULT_DIRECT_MIN_PAGES: u32 = 128;

/// Setting default (memory.block.direct_min_floor_bytes): 2 MiB, the smallest size from which
/// a buffer of plain values is taken straight from the system; under it, one call to the
/// system per buffer would cost more than what it gives back (floor of
/// `memory.block.direct_min_bytes`).
pub const DEFAULT_DIRECT_MIN_FLOOR_BYTES: u64 = 2 * MIB;

/// Setting default (memory.release.nudge_delay_margin_ms): 100 ms, what the delay of the
/// release nudge adds to the purge delay of the allocator, whose purge leaves only once its
/// delay has passed (margin of `memory.release.nudge_delay_ms`).
pub const DEFAULT_NUDGE_DELAY_MARGIN_MS: u32 = 100;

/// Setting default (memory.pressure.available_warning_fraction): on a small machine, the
/// warning threshold on available memory is an eighth of the allowed memory (share of
/// `memory.pressure.available_warning_bytes`).
pub const DEFAULT_PRESSURE_AVAILABLE_WARNING_FRACTION: f64 = 1.0 / 8.0;

/// Setting default (memory.pressure.available_warning_cap_bytes): 1000 MiB, taken as the
/// warning level of a browser's watcher of memory pressure on a large machine under Windows,
/// without a system signal, a source still to be checked (ceiling of
/// `memory.pressure.available_warning_bytes`).
pub const DEFAULT_PRESSURE_AVAILABLE_WARNING_CAP_BYTES: u64 = 1000 * MIB;

/// Setting default (memory.pressure.available_critical_fraction): on a small machine, the
/// critical threshold on available memory is a twentieth of the allowed memory (share of
/// `memory.pressure.available_critical_bytes`).
pub const DEFAULT_PRESSURE_AVAILABLE_CRITICAL_FRACTION: f64 = 1.0 / 20.0;

/// Setting default (memory.pressure.available_critical_cap_bytes): 400 MiB, from the same
/// source (ceiling of `memory.pressure.available_critical_bytes`).
pub const DEFAULT_PRESSURE_AVAILABLE_CRITICAL_CAP_BYTES: u64 = 400 * MIB;

/// Setting bound (memory.budget_bytes): 64 MiB, the lowest memory budget; also the lowest cap
/// of a device class (`memory.budget.class_cap_bytes`), so that no cap can stand under the
/// budget it sets.
pub const BUDGET_BYTES_LOWEST: u64 = 64 * MIB;

/// Setting default (memory.budget.class_cap_bytes): the cap of each class, in the order of
/// `DeviceClass::ALL`. No cap on a desktop, a laptop or a console (the allowed memory);
/// 2 GiB on a handheld, 1 GiB on a tablet, 768 MiB on a phone, 512 MiB in a browser, where
/// only a few hundred megabytes are reliable and the largest process is the first one
/// stopped.
pub const DEFAULT_BUDGET_CLASS_CAP_BYTES: [(DeviceClass, Option<u64>); DeviceClass::ALL.len()] = [
    (DeviceClass::Desktop, None),
    (DeviceClass::Laptop, None),
    (DeviceClass::Console, None),
    (DeviceClass::Handheld, Some(2 * GIB)),
    (DeviceClass::Tablet, Some(GIB)),
    (DeviceClass::Phone, Some(768 * MIB)),
    (DeviceClass::Browser, Some(512 * MIB)),
];

/// Setting default (memory.prefault): the part of its rule that a measure fills, the
/// systems (values of the fact `os`) where `memory.prefault` starts `off` because measure B2
/// showed prefaulting gains nothing there beyond the noise. Empty until B2 fills it, system
/// by system: until then the setting starts `arenas_and_pools` everywhere.
pub const PREFAULT_OFF_ON: &[&str] = &[];

/// `memory.arena.initial_bytes`: `initial_pages` (`memory.arena.initial_pages`) pages read.
pub const fn arena_initial_rule(page_bytes: u32, initial_pages: u32) -> u64 {
    initial_pages as u64 * page_bytes as u64
}

/// `memory.pool.default_block_bytes`: `block_pages` (`memory.pool.default_block_pages`)
/// pages read.
pub const fn pool_block_rule(page_bytes: u32, block_pages: u32) -> u64 {
    block_pages as u64 * page_bytes as u64
}

/// `memory.pool.max_bytes`: the memory budget, so that no pool has a ceiling written by
/// hand, and every pool stays within what the device may hold.
pub const fn pool_max_rule(budget_bytes: u64) -> u64 {
    budget_bytes
}

/// `memory.release.nudge_delay_ms`: the purge delay of the allocator, plus `margin_ms`
/// (`memory.release.nudge_delay_margin_ms`).
pub const fn nudge_delay_rule(purge_delay_ms: u32, margin_ms: u32) -> u32 {
    purge_delay_ms.saturating_add(margin_ms)
}

/// `memory.block.direct_min_bytes`: the larger of `floor_bytes`
/// (`memory.block.direct_min_floor_bytes`) and `min_pages` (`memory.block.direct_min_pages`)
/// pages read.
pub const fn direct_block_rule(
    page_bytes: u32,
    min_pages: u32,
    floor_bytes: u64,
) -> DirectMinBytes {
    let in_pages = min_pages as u64 * page_bytes as u64;
    DirectMinBytes::Bytes(if in_pages > floor_bytes {
        in_pages
    } else {
        floor_bytes
    })
}

/// `memory.prefault`: on, arenas and pools, on every platform B2 has not shown to gain
/// nothing beyond the noise.
pub fn prefault_rule(os: &str) -> Prefault {
    if PREFAULT_OFF_ON.contains(&os) {
        Prefault::Off
    } else {
        Prefault::ArenasAndPools
    }
}

/// The smaller of `cap_bytes` and the share `fraction` of `allowed_bytes`, the fraction of a
/// byte dropped.
const fn share_under_cap(allowed_bytes: u64, fraction: f64, cap_bytes: u64) -> u64 {
    // Two losses, neither felt under a cap. As a real, `allowed_bytes` keeps every byte up to
    // 2^53 and loses its last digits past it; the conversion back drops the fraction of a
    // byte, and saturates past `u64`. At the defaults the share equals the integer division:
    // 1/8 is exact in binary, and up to 2^53 the product is exact; past 2^53 the share is over
    // 2^50 bytes, far above the highest cap (64 GiB). 1/20 is stored a little above itself:
    // for `allowed = 20k + r` the exact product is at least `k`, which is a real exactly, so
    // rounding never gives `k - 1`; reaching `k + 1` would take an error of 1/40 of a byte,
    // only possible from 2^48 bytes, where the share is again far above any cap.
    let share = (allowed_bytes as f64 * fraction) as u64;
    if share < cap_bytes { share } else { cap_bytes }
}

/// `memory.pressure.available_warning_bytes`: the smaller of `cap_bytes`
/// (`memory.pressure.available_warning_cap_bytes`) and the share `fraction`
/// (`memory.pressure.available_warning_fraction`) of the allowed memory.
pub const fn pressure_warning_rule(allowed_bytes: u64, fraction: f64, cap_bytes: u64) -> u64 {
    share_under_cap(allowed_bytes, fraction, cap_bytes)
}

/// `memory.pressure.available_critical_bytes`: the smaller of `cap_bytes`
/// (`memory.pressure.available_critical_cap_bytes`) and the share `fraction`
/// (`memory.pressure.available_critical_fraction`) of the allowed memory.
pub const fn pressure_critical_rule(allowed_bytes: u64, fraction: f64, cap_bytes: u64) -> u64 {
    share_under_cap(allowed_bytes, fraction, cap_bytes)
}

/// `memory.budget.class_cap_bytes`, its default for `class`: its line of
/// [`DEFAULT_BUDGET_CLASS_CAP_BYTES`].
pub const fn class_cap_rule(class: DeviceClass) -> Option<u64> {
    // The table is in the order of `DeviceClass::ALL`, the order of the variants: a test
    // holds it.
    DEFAULT_BUDGET_CLASS_CAP_BYTES[class as usize].1
}

/// `memory.budget_bytes`: the smaller of the allowed memory and the cap of the device's
/// class. Nothing is lifted: a cap is never under the lowest budget, which the declaration
/// of `memory.budget.class_cap_bytes` holds with [`BUDGET_BYTES_LOWEST`].
pub const fn memory_budget_rule(allowed_bytes: u64, class_cap_bytes: Option<u64>) -> u64 {
    match class_cap_bytes {
        Some(cap) if cap < allowed_bytes => cap,
        _ => allowed_bytes,
    }
}

/// Rounds `bytes` up to a whole number of pages; a page of zero bytes leaves it as it is.
pub const fn round_to_pages(bytes: u64, page_bytes: u32) -> u64 {
    let page = page_bytes as u64;
    if page == 0 {
        return bytes;
    }
    bytes.div_ceil(page).saturating_mul(page)
}

/// The page as a size in bytes: at least one byte, so that a step or a division by it is
/// always defined.
pub(crate) fn page_size_of(page_bytes: u32) -> usize {
    usize::try_from(page_bytes).unwrap_or(usize::MAX).max(1)
}

/// `round_to_pages`, on a size in memory.
pub(crate) fn round_size_to_pages(bytes: usize, page_bytes: u32) -> usize {
    let rounded = round_to_pages(u64::try_from(bytes).unwrap_or(u64::MAX), page_bytes);
    usize::try_from(rounded).unwrap_or(usize::MAX)
}

/// The slots of a pool block: the smallest power of two, at least
/// `min_slots_per_block`, whose slots fill `block_bytes`. A power of two, so that a handle
/// finds its block by a shift and its slot by a mask; the allocation of the block is
/// rounded to whole pages by the allocator that serves it, never by adding slots to land
/// on a multiple of the page (that took blocks of 16 MiB for a slot of 4 100 bytes).
/// `slot_bytes` is the size of one slot of the pool.
pub const fn pool_slots_per_block(
    slot_bytes: usize,
    block_bytes: u64,
    min_slots_per_block: u32,
) -> u32 {
    let slot = if slot_bytes == 0 {
        1
    } else {
        slot_bytes as u64
    };
    let wanted = block_bytes.div_ceil(slot);
    let floor = if wanted > min_slots_per_block as u64 {
        wanted
    } else {
        min_slots_per_block as u64
    };
    // At most `MAX_SLOTS_PER_BLOCK`, 2^31: the conversion to 32 bits keeps every value.
    if floor > MAX_SLOTS_PER_BLOCK {
        MAX_SLOTS_PER_BLOCK as u32
    } else {
        floor.next_power_of_two() as u32
    }
}

/// Fixed (structure): the most slots a block may hold, the largest power of two a 32-bit
/// index names.
const MAX_SLOTS_PER_BLOCK: u64 = 1 << 31;

#[cfg(test)]
mod tests {
    use t3dd_base::KIB;

    use super::*;
    use crate::settings::{MemoryRuleFacts, MemorySettingsValues};

    /// The pages of the systems the engine meets: 4 KiB (x86, most ARM Linux and Android),
    /// 16 KiB (Apple, recent Android), 64 KiB (some ARM Linux servers).
    const PAGES: [u32; 3] = [4096, 16_384, 65_536];

    #[test]
    fn rules_hold_on_4_16_64_kib_pages() {
        for page in PAGES {
            let facts = MemoryRuleFacts {
                page_bytes: page,
                allowed_bytes: 16 * GIB,
                device_class: DeviceClass::Desktop,
                os: "linux",
            };
            let values = MemorySettingsValues::with_rules(&facts);
            let page_u64 = u64::from(page);
            assert_eq!(values.arena_initial_bytes, 4 * page_u64, "{page}");
            assert_eq!(values.pool_default_block_bytes, 4 * page_u64, "{page}");
            assert_eq!(values.arena_initial_bytes % page_u64, 0);
            let expected_direct = (128 * page_u64).max(2 * MIB);
            assert_eq!(
                values.direct_min_bytes,
                DirectMinBytes::Bytes(expected_direct)
            );
            assert_eq!(expected_direct % page_u64, 0);
            for slot_bytes in [1_usize, 8, 12, 24, 72, 80, 264, 4100] {
                let slots = pool_slots_per_block(
                    slot_bytes,
                    values.pool_default_block_bytes,
                    values.pool_min_slots_per_block,
                );
                let block = u64::from(slots) * slot_bytes as u64;
                assert!(slots.is_power_of_two(), "{page} {slot_bytes}");
                assert!(
                    slots >= values.pool_min_slots_per_block,
                    "{page} {slot_bytes}"
                );
                assert!(
                    block >= values.pool_default_block_bytes,
                    "{page} {slot_bytes}"
                );
                // The slots that fill the block (or the minimum), to the next power of
                // two: never twice as many, and never a page multiple sought on top.
                let filling = values
                    .pool_default_block_bytes
                    .div_ceil(slot_bytes as u64)
                    .max(u64::from(values.pool_min_slots_per_block));
                assert!(u64::from(slots) < 2 * filling, "{page} {slot_bytes}");
            }
            assert_eq!(round_to_pages(1, page), page_u64);
            assert_eq!(round_to_pages(page_u64, page), page_u64);
            assert_eq!(round_to_pages(page_u64 + 1, page), 2 * page_u64);
        }
    }

    #[test]
    fn a_large_slot_takes_a_block_of_its_size_not_megabytes() {
        // 4 100-byte slots, blocks of 4 pages of 16 KiB: 16 slots, about 64 KiB.
        let slots = pool_slots_per_block(4100, 4 * 16_384, 16);
        assert_eq!(slots, 16);
        assert_eq!(u64::from(slots) * 4100, 65_600);
        // A block that does not divide by the slot takes one slot more, never one less:
        // 65 536 bytes of 4 000-byte slots are 17 slots, so 32.
        assert_eq!(pool_slots_per_block(4000, 64 * KIB, 16), 32);
        // A slot larger than the block: the minimum count.
        assert_eq!(pool_slots_per_block(1 << 20, 64 * KIB, 16), 16);
        // Never past what a 32-bit index names.
        assert_eq!(pool_slots_per_block(1, u64::MAX, 16), 1 << 31);
    }

    #[test]
    fn hardware_rules_on_given_machines() {
        // A very small machine: one core, 4 KiB pages, 2 GiB.
        let small = MemorySettingsValues::with_rules(&MemoryRuleFacts {
            page_bytes: 4096,
            allowed_bytes: 2 * GIB,
            device_class: DeviceClass::Laptop,
            os: "linux",
        });
        assert_eq!(small.arena_initial_bytes, 16 * KIB);
        assert_eq!(small.pressure_available_warning_bytes, 256 * MIB);
        assert_eq!(small.pressure_available_critical_bytes, 2 * GIB / 20);
        assert_eq!(small.pool_max_bytes, 2 * GIB);
        // A very large one: 512 GiB.
        let large = MemorySettingsValues::with_rules(&MemoryRuleFacts {
            page_bytes: 4096,
            allowed_bytes: 512 * GIB,
            device_class: DeviceClass::Desktop,
            os: "linux",
        });
        assert_eq!(large.pressure_available_warning_bytes, 1000 * MIB);
        assert_eq!(large.pressure_available_critical_bytes, 400 * MIB);
        assert_eq!(large.budget_bytes, 512 * GIB);
        // A narrow container on a 256 GiB host: every rule reads the 512 MiB allowed...
        let narrow = MemorySettingsValues::with_rules(&MemoryRuleFacts {
            page_bytes: 4096,
            allowed_bytes: 512 * MIB,
            device_class: DeviceClass::Desktop,
            os: "linux",
        });
        assert_eq!(narrow.pool_max_bytes, 512 * MIB);
        assert_eq!(narrow.pressure_available_warning_bytes, 64 * MIB);
        assert_eq!(narrow.budget_bytes, 512 * MIB);
        // ...then the 2 GiB its orchestrator gives it while it runs.
        let widened = MemorySettingsValues::with_rules(&MemoryRuleFacts {
            allowed_bytes: 2 * GIB,
            ..narrow.facts
        });
        assert_eq!(widened.pool_max_bytes, 2 * GIB);
        assert_eq!(widened.pressure_available_warning_bytes, 256 * MIB);
    }

    #[test]
    fn memory_budget_follows_device_class() {
        let mut allowed = 512 * MIB;
        while allowed <= 64 * GIB {
            for class in DeviceClass::ALL {
                let values = MemorySettingsValues::with_rules(&MemoryRuleFacts {
                    page_bytes: 16_384,
                    allowed_bytes: allowed,
                    device_class: class,
                    os: "macos",
                });
                let expected = class_cap_rule(class).map_or(allowed, |cap| cap.min(allowed));
                assert_eq!(values.budget_bytes, expected, "{class} {allowed}");
                // Pools are bounded by the budget, never by the allowed memory alone.
                assert_eq!(
                    values.pool_max_bytes, values.budget_bytes,
                    "{class} {allowed}"
                );
                assert!(values.budget_bytes <= allowed);
            }
            allowed *= 2;
        }
        // Nothing lifts the budget: a cap gives the budget it says, the allowed memory
        // stays the ceiling. A cap under the lowest budget is refused by its declaration,
        // which reads the same bound, never raised here in silence.
        assert_eq!(memory_budget_rule(32 * MIB, Some(16 * MIB)), 16 * MIB);
        assert_eq!(memory_budget_rule(GIB, Some(16 * MIB)), 16 * MIB);
        assert_eq!(memory_budget_rule(GIB, Some(2 * GIB)), GIB);
        assert_eq!(memory_budget_rule(GIB, None), GIB);
        for (_, cap) in DEFAULT_BUDGET_CLASS_CAP_BYTES {
            assert!(cap.is_none_or(|cap| cap >= BUDGET_BYTES_LOWEST), "{cap:?}");
        }
    }

    #[test]
    fn the_caps_of_the_classes_are_in_the_order_of_the_classes() {
        for (at, class) in DeviceClass::ALL.into_iter().enumerate() {
            let line = DEFAULT_BUDGET_CLASS_CAP_BYTES.get(at).copied();
            assert_eq!(line.map(|(held, _)| held), Some(class), "{class}");
            assert_eq!(
                line.and_then(|(_, cap)| cap),
                class_cap_rule(class),
                "{class}"
            );
        }
        // Each cap, written: the test does not read the table it checks.
        assert_eq!(class_cap_rule(DeviceClass::Desktop), None);
        assert_eq!(class_cap_rule(DeviceClass::Laptop), None);
        assert_eq!(class_cap_rule(DeviceClass::Console), None);
        assert_eq!(class_cap_rule(DeviceClass::Handheld), Some(2 * GIB));
        assert_eq!(class_cap_rule(DeviceClass::Tablet), Some(GIB));
        assert_eq!(class_cap_rule(DeviceClass::Phone), Some(768 * MIB));
        assert_eq!(class_cap_rule(DeviceClass::Browser), Some(512 * MIB));
    }

    #[test]
    fn nudge_delay_follows_the_purge_delay_and_its_margin() {
        let margin = DEFAULT_NUDGE_DELAY_MARGIN_MS;
        assert_eq!(nudge_delay_rule(1000, margin), 1100);
        assert_eq!(nudge_delay_rule(0, margin), 100);
        assert_eq!(nudge_delay_rule(u32::MAX, margin), u32::MAX);
        // `memory.release.nudge_delay_margin_ms` moves the delay.
        assert_eq!(nudge_delay_rule(1000, 250), 1250);
        assert_eq!(nudge_delay_rule(1000, 0), 1000);
    }

    #[test]
    fn each_factor_moves_its_rule() {
        let page = 16_384;
        let page_u64 = u64::from(page);
        // `memory.arena.initial_pages` and `memory.pool.default_block_pages`.
        assert_eq!(arena_initial_rule(page, 8), 8 * page_u64);
        assert_eq!(arena_initial_rule(page, 1), page_u64);
        assert_eq!(pool_block_rule(page, 16), 16 * page_u64);
        assert_eq!(pool_block_rule(page, 2), 2 * page_u64);
        // `memory.block.direct_min_pages` and `memory.block.direct_min_floor_bytes`.
        assert_eq!(
            direct_block_rule(page, 512, 2 * MIB),
            DirectMinBytes::Bytes(512 * page_u64)
        );
        assert_eq!(
            direct_block_rule(page, 128, 4 * MIB),
            DirectMinBytes::Bytes(4 * MIB)
        );
        assert_eq!(
            direct_block_rule(4096, 1, 4 * KIB),
            DirectMinBytes::Bytes(4 * KIB)
        );
        // The share and the cap of each threshold on available memory.
        assert_eq!(
            pressure_warning_rule(2 * GIB, 1.0 / 4.0, 1000 * MIB),
            512 * MIB
        );
        assert_eq!(
            pressure_warning_rule(64 * GIB, 1.0 / 8.0, 2000 * MIB),
            2000 * MIB
        );
        assert_eq!(
            pressure_critical_rule(2 * GIB, 1.0 / 16.0, 400 * MIB),
            128 * MIB
        );
        assert_eq!(
            pressure_critical_rule(64 * GIB, 1.0 / 20.0, 100 * MIB),
            100 * MIB
        );
        // The defaults give the rules as they were: an eighth and a twentieth, floored. With
        // the places where the real could stray (around 2^53, where a real stops holding
        // every byte; 20 × 2^48, where the error of 1/20 nears a byte; the largest memory)
        // and the switch to the cap at 8000 MiB, the same for both thresholds.
        let exact_reals = 1_u64 << f64::MANTISSA_DIGITS;
        let twentieth_drift = 20 * (1_u64 << 48);
        let cap_switch = 8000 * MIB;
        for allowed in [
            0,
            1,
            19,
            20,
            21,
            2 * GIB,
            3 * GIB + 7,
            96 * GIB,
            512 * GIB,
            cap_switch - 1,
            cap_switch,
            cap_switch + 1,
            exact_reals - 1,
            exact_reals,
            exact_reals + 19,
            twentieth_drift - 1,
            twentieth_drift + 19,
            u64::MAX,
        ] {
            assert_eq!(
                pressure_warning_rule(
                    allowed,
                    DEFAULT_PRESSURE_AVAILABLE_WARNING_FRACTION,
                    DEFAULT_PRESSURE_AVAILABLE_WARNING_CAP_BYTES
                ),
                (allowed / 8).min(1000 * MIB),
                "{allowed}"
            );
            assert_eq!(
                pressure_critical_rule(
                    allowed,
                    DEFAULT_PRESSURE_AVAILABLE_CRITICAL_FRACTION,
                    DEFAULT_PRESSURE_AVAILABLE_CRITICAL_CAP_BYTES
                ),
                (allowed / 20).min(400 * MIB),
                "{allowed}"
            );
        }
    }

    #[test]
    fn prefault_stays_on_until_measured() {
        for os in ["macos", "linux", "windows", "ios", "android"] {
            assert_eq!(prefault_rule(os), Prefault::ArenasAndPools);
        }
    }
}
