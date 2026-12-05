//! The settings put in force for the arenas and the direct buffers created afterwards: a
//! process of its own, since what is in force is the process's.

use t3dd_alloc::settings::{arena_policy_in_force, direct_buffer_policy_in_force};
use t3dd_alloc::{
    ArenaPolicy, ArenaRetention, DeviceClass, DirectBufferPolicy, DirectMinBytes, HugePages,
    MemoryRuleFacts, MemorySettingsValues, Prefault, apply_memory_settings,
};
use t3dd_base::{GIB, MIB, NanoDuration};

fn values(page_bytes: u32) -> MemorySettingsValues {
    MemorySettingsValues::with_rules(&MemoryRuleFacts {
        page_bytes,
        allowed_bytes: 16 * GIB,
        device_class: DeviceClass::Desktop,
        os: std::env::consts::OS,
    })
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
