//! The rules behind the memory settings whose default depends on the machine: pure
//! functions of the facts read at start or given. The facade declares each setting with
//! its rule (`derived(rule, reads = [facts])`); a value written in any source replaces the
//! rule. Each factor below is the rule's own, written once.

use crate::budget::DeviceClass;
use crate::settings::{DirectMinBytes, Prefault};

/// A kibibyte, in bytes.
pub const KIB: u64 = 1 << 10;
/// A mebibyte, in bytes.
pub const MIB: u64 = 1 << 20;
/// A gibibyte, in bytes.
pub const GIB: u64 = 1 << 30;

/// Pages of the first chunk of a task arena: the arena grows by itself afterwards, the
/// start only spares its first growths (`memory.arena.initial_bytes`).
pub const ARENA_INITIAL_PAGES: u64 = 4;

/// Pages of a pool block by default (`memory.pool.default_block_bytes`).
pub const POOL_BLOCK_PAGES: u64 = 4;

/// The smallest size from which a buffer of plain values is taken straight from the system
/// (`memory.block.direct_min_bytes`): under it, one call to the system per buffer would
/// cost more than what it gives back.
pub const DIRECT_MIN_FLOOR_BYTES: u64 = 2 * MIB;

/// The same threshold counted in pages, for machines with large pages: a direct block is
/// at least this many pages.
pub const DIRECT_MIN_PAGES: u64 = 128;

/// What the delay of the release nudge adds to the purge delay of the allocator: the purge
/// leaves only once its delay has passed (`memory.release.nudge_delay_ms`).
pub const NUDGE_DELAY_MARGIN_MS: u32 = 100;

/// The ceiling of the warning threshold on available memory (`memory.pressure.
/// available_warning_bytes`): 1000 MiB, the warning level of a browser's watcher of memory
/// pressure on a large machine, without a system signal.
pub const PRESSURE_WARNING_CEILING_BYTES: u64 = 1000 * MIB;

/// On a small machine the warning threshold is this share of the allowed memory: one
/// eighth.
pub const PRESSURE_WARNING_DIVISOR: u64 = 8;

/// The ceiling of the critical threshold on available memory (`memory.pressure.
/// available_critical_bytes`): 400 MiB, from the same source.
pub const PRESSURE_CRITICAL_CEILING_BYTES: u64 = 400 * MIB;

/// On a small machine the critical threshold is this share of the allowed memory: one
/// twentieth.
pub const PRESSURE_CRITICAL_DIVISOR: u64 = 20;

/// The floor of the memory budget (`memory.budget_bytes`), unless the allowed memory is
/// smaller still.
pub const BUDGET_FLOOR_BYTES: u64 = 64 * MIB;

/// The platforms where measure B2 showed prefaulting gains nothing beyond the noise, so
/// that `memory.prefault` defaults to `off` there (values of the fact `os`). None yet:
/// prefaulting stays on everywhere until its measure, platform by platform.
pub const PREFAULT_OFF_ON: &[&str] = &[];

/// `memory.arena.initial_bytes`: four pages read.
pub const fn arena_initial_rule(page_bytes: u32) -> u64 {
    ARENA_INITIAL_PAGES * page_bytes as u64
}

/// `memory.pool.default_block_bytes`: four pages read.
pub const fn pool_block_rule(page_bytes: u32) -> u64 {
    POOL_BLOCK_PAGES * page_bytes as u64
}

/// `memory.pool.max_bytes`: the memory budget, so that no pool has a ceiling written by
/// hand, and every pool stays within what the device may hold.
pub const fn pool_max_rule(budget_bytes: u64) -> u64 {
    budget_bytes
}

/// `memory.release.nudge_delay_ms`: the purge delay of the allocator, plus a margin.
pub const fn nudge_delay_rule(purge_delay_ms: u32) -> u32 {
    purge_delay_ms.saturating_add(NUDGE_DELAY_MARGIN_MS)
}

/// `memory.block.direct_min_bytes`: the larger of 2 MiB and 128 pages.
pub const fn direct_block_rule(page_bytes: u32) -> DirectMinBytes {
    let in_pages = DIRECT_MIN_PAGES * page_bytes as u64;
    DirectMinBytes::Bytes(if in_pages > DIRECT_MIN_FLOOR_BYTES {
        in_pages
    } else {
        DIRECT_MIN_FLOOR_BYTES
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

/// `memory.pressure.available_warning_bytes`: the smaller of 1000 MiB and an eighth of the
/// allowed memory.
pub const fn pressure_warning_rule(allowed_bytes: u64) -> u64 {
    let share = allowed_bytes / PRESSURE_WARNING_DIVISOR;
    if share < PRESSURE_WARNING_CEILING_BYTES {
        share
    } else {
        PRESSURE_WARNING_CEILING_BYTES
    }
}

/// `memory.pressure.available_critical_bytes`: the smaller of 400 MiB and a twentieth of
/// the allowed memory.
pub const fn pressure_critical_rule(allowed_bytes: u64) -> u64 {
    let share = allowed_bytes / PRESSURE_CRITICAL_DIVISOR;
    if share < PRESSURE_CRITICAL_CEILING_BYTES {
        share
    } else {
        PRESSURE_CRITICAL_CEILING_BYTES
    }
}

/// `memory.budget.class_cap_bytes`, its default for each class: no cap on a desktop, a
/// laptop or a console (the allowed memory); 2 GiB on a handheld, 1 GiB on a tablet,
/// 768 MiB on a phone, 512 MiB in a browser, where only a few hundred megabytes are
/// reliable and the largest process is the first one stopped.
pub const fn class_cap_rule(class: DeviceClass) -> Option<u64> {
    match class {
        DeviceClass::Desktop | DeviceClass::Laptop | DeviceClass::Console => None,
        DeviceClass::Handheld => Some(2 * GIB),
        DeviceClass::Tablet => Some(GIB),
        DeviceClass::Phone => Some(768 * MIB),
        DeviceClass::Browser => Some(512 * MIB),
    }
}

/// `memory.budget_bytes`: the smaller of the allowed memory and the cap of the device's
/// class, kept between 64 MiB (or the allowed memory, when smaller) and the allowed
/// memory.
pub const fn memory_budget_rule(allowed_bytes: u64, class_cap_bytes: Option<u64>) -> u64 {
    let capped = match class_cap_bytes {
        Some(cap) if cap < allowed_bytes => cap,
        _ => allowed_bytes,
    };
    let floor = if BUDGET_FLOOR_BYTES < allowed_bytes {
        BUDGET_FLOOR_BYTES
    } else {
        allowed_bytes
    };
    if capped < floor { floor } else { capped }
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

/// The most slots a block may hold: the largest power of two a 32-bit index names.
const MAX_SLOTS_PER_BLOCK: u64 = 1 << 31;

#[cfg(test)]
mod tests {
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
        // A slot larger than the block: the minimum count.
        assert_eq!(pool_slots_per_block(1 << 20, 64 << 10, 16), 16);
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
        // The floor never lifts the budget above the allowed memory.
        assert_eq!(memory_budget_rule(32 * MIB, Some(16 * MIB)), 32 * MIB);
        assert_eq!(memory_budget_rule(GIB, Some(16 * MIB)), 64 * MIB);
    }

    #[test]
    fn nudge_delay_follows_the_purge_delay() {
        assert_eq!(nudge_delay_rule(1000), 1100);
        assert_eq!(nudge_delay_rule(0), 100);
        assert_eq!(nudge_delay_rule(u32::MAX), u32::MAX);
    }

    #[test]
    fn prefault_stays_on_until_measured() {
        for os in ["macos", "linux", "windows", "ios", "android"] {
            assert_eq!(prefault_rule(os), Prefault::ArenasAndPools);
        }
    }
}
