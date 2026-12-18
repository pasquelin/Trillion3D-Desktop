//! What the programs of tests of a window of the crate share, on the systems of Apple: the device
//! of Metal they present with, the name of what they make, and their outputs.

use std::sync::Arc;

use t3dd_collections::NameId;
use t3dd_gpu::conformance::open_auto_device;
use t3dd_gpu::test_support::watched_device;
use t3dd_gpu::{DeviceOptions, GpuDevice, TextureDesc, TextureFormat, TextureId, TextureUsage};
use t3dd_tasks::{Scheduler, SchedulerConfig};
use t3dd_topology::test_support::one_level_machine;

/// Fixed (test): the name of the account and of the objects the programs make.
const TEST_NAME: &str = "present.test";

/// A device of Metal at the floor, its watcher started on a scheduler of the tests; `None` when
/// the machine has no such adapter; the refusal said, when the scheduler or the device refuses.
pub fn watched_metal_device() -> Result<Option<(Scheduler, Arc<GpuDevice>)>, String> {
    watched_device(
        &SchedulerConfig::for_tests(1, 1),
        &one_level_machine(t3dd_topology::test_support::TEST_CORES),
        &|| open_auto_device(&t3dd_gpu_metal::REALIZATION, &DeviceOptions::default()),
    )
    .map_err(|error| error.to_string())
}

/// The name of the objects the programs make.
pub fn test_name() -> Result<NameId, String> {
    t3dd_collections::intern(TEST_NAME).map_err(|error| format!("{error:?}"))
}

/// An output of `extent` in `format` on `device`, as the thread of presentation makes it.
pub fn output_texture(
    device: &GpuDevice,
    extent: [u32; 2],
    format: TextureFormat,
) -> Result<TextureId, String> {
    device
        .create_texture(
            &TextureDesc::one_level(
                extent,
                format,
                TextureUsage::COPY_SOURCE.with(TextureUsage::COPY_DESTINATION),
                t3dd_alloc::declare_account(TEST_NAME).map_err(|error| format!("{error}"))?,
                test_name()?,
            ),
            None,
        )
        .map_err(|error| format!("the output: {error:?}"))
}
