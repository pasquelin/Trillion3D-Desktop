//! The adapter the tests of the crate without allocation run on, written once: each test program
//! takes this file by its path.

use t3dd_gpu::reference::{ALL_LINKS, simulated_adapter, simulated_profile};
use t3dd_gpu::{AdapterId, AdapterKind, ApiFamily, FloorVerdict, GpuAdapterInfo};

/// A simulated discrete adapter `1` at the floor, of the column of Vulkan carrying every link: its
/// name interned, or the test fails.
pub fn vulkan_adapter() -> GpuAdapterInfo {
    simulated_adapter(
        AdapterId(1),
        AdapterKind::Discrete,
        FloorVerdict::Meets,
        simulated_profile(ApiFamily::Vulkan, ALL_LINKS),
    )
    .unwrap_or_else(|error| panic!("the name of an adapter is interned: {error:?}"))
}
