//! The rules of the sizes a device opens with, on the profile of a simulated adapter.

use super::*;
use crate::model::identity::ApiFamily;
use crate::reference::{ALL_LINKS, simulated_profile};

/// The profile of a simulated adapter of Vulkan's column.
fn profile() -> CapabilityProfile {
    simulated_profile(ApiFamily::Vulkan, ALL_LINKS)
}

#[test]
fn dedicated_min_follows_its_share_of_a_block() {
    let profile = profile();
    let mut options = ObjectOptions::default();
    let sizes = options.sizes(&profile);
    // Empty: the block × the share ÷ 1 000.
    let share =
        |sizes: &ObjectSizes, permille: u32| sizes.block_bytes * u64::from(permille) / PERMILLE;
    assert_eq!(
        sizes.dedicated_min_bytes,
        share(&sizes, DEDICATED_PERMILLE_DEFAULT)
    );
    // The share changed, the threshold follows.
    let permille = DEDICATED_PERMILLE_DEFAULT * 3 / 2;
    options.heap.dedicated_min_permille = permille;
    let sizes = options.sizes(&profile);
    assert_eq!(sizes.dedicated_min_bytes, share(&sizes, permille));
    assert_ne!(
        sizes.dedicated_min_bytes,
        share(&sizes, DEDICATED_PERMILLE_DEFAULT)
    );
    // A value set wins over the rule.
    let set = DEDICATED_MIN_LOWEST * 3;
    options.heap.dedicated_min_bytes = Some(set);
    assert_eq!(options.sizes(&profile).dedicated_min_bytes, set);
}
