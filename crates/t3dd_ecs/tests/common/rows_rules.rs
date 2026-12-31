//! The rules of the worlds whose chunks aim at a size from 64 rows, written once, on the
//! machine of the tests (`machine.rs`, which every includer of this file declares beside it).

use t3dd_ecs::EcsRules;

/// The default rules on a machine of a cache of 128 KiB, its chunks aiming at `target_bytes`
/// (a page at least: 4 KiB, 16 KiB) from 64 rows.
pub fn rules(target_bytes: u32) -> EcsRules {
    super::machine::rules_with_chunk(target_bytes, 64)
}
