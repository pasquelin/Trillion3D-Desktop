//! The settings put in force for the arenas and the direct buffers created afterwards: a
//! process of its own, since what is in force is the process's.

use t3dd_alloc::settings::{arena_policy_in_force, direct_buffer_policy_in_force};
use t3dd_alloc::test_support::desktop_values;
use t3dd_alloc::{
    ArenaPolicy, ArenaRetention, DirectBufferPolicy, DirectMinBytes, HugePages,
    MemorySettingsValues, Prefault, TrimOnPressure, TrimScope, apply_memory_settings,
    pressure_trim_in_force,
};
use t3dd_base::{GIB, MIB, NanoDuration};

fn values(page_bytes: u32) -> MemorySettingsValues {
    desktop_values(page_bytes, 16 * GIB)
}

#[test]
fn every_value_applied_is_the_one_in_force() {
    // Every value away from its default, then each choice of the prefault.
    for (prefault, arenas, direct) in [
        (Prefault::Off, false, false),
        (Prefault::Arenas, true, false),
        (Prefault::ArenasAndPools, true, true),
    ] {
        let mut given = values(65_536);
        given.arena_retention = ArenaRetention::HighWater;
        given.arena_high_water_window = NanoDuration(1_234_567);
        given.prefault = prefault;
        given.direct_min_bytes = DirectMinBytes::Bytes(3 * MIB);
        given.huge_pages = HugePages::On;
        apply_memory_settings(&given);
        assert_eq!(
            arena_policy_in_force(),
            ArenaPolicy {
                retention: ArenaRetention::HighWater,
                high_water_window: NanoDuration(1_234_567),
                prefault: arenas,
                page_bytes: 65_536,
            },
            "{prefault:?}"
        );
        assert_eq!(
            direct_buffer_policy_in_force(),
            DirectBufferPolicy {
                min_bytes: DirectMinBytes::Bytes(3 * MIB),
                huge_pages: HugePages::On,
                prefault: direct,
                page_bytes: 65_536,
            },
            "{prefault:?}"
        );
    }
    // The trim on pressure, each choice of its level under each level.
    use t3dd_alloc::MemoryPressure::{Critical, Normal, Warning};
    for (on, warned, critical) in [
        (TrimOnPressure::Never, false, false),
        (TrimOnPressure::Warning, true, true),
        (TrimOnPressure::Critical, false, true),
    ] {
        let mut given = values(4096);
        given.trim_on_pressure = on;
        given.trim_scope_on_pressure = TrimScope::Pools;
        apply_memory_settings(&given);
        for (level, asked) in [(Normal, false), (Warning, warned), (Critical, critical)] {
            let scope = pressure_trim_in_force(level);
            assert_eq!(scope, asked.then_some(TrimScope::Pools), "{on:?} {level:?}");
            assert_eq!(scope, given.trim_for_pressure(level));
        }
    }
    // And back.
    let mut given = values(4096);
    given.arena_retention = ArenaRetention::Keep;
    given.direct_min_bytes = DirectMinBytes::Never;
    given.huge_pages = HugePages::Off;
    apply_memory_settings(&given);
    let arena = arena_policy_in_force();
    assert_eq!(
        (arena.retention, arena.page_bytes),
        (ArenaRetention::Keep, 4096)
    );
    let direct = direct_buffer_policy_in_force();
    assert_eq!(
        (direct.min_bytes, direct.huge_pages),
        (DirectMinBytes::Never, HugePages::Off)
    );
    // The largest number of bytes stays a number of bytes, never `never`.
    given.direct_min_bytes = DirectMinBytes::Bytes(u64::MAX);
    apply_memory_settings(&given);
    let largest = direct_buffer_policy_in_force().min_bytes;
    assert_ne!(largest, DirectMinBytes::Never);
    assert!(largest.takes_from_system(u64::MAX));
}
