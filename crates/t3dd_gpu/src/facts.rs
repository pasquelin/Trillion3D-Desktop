//! The facts `gpu.*` the module gives, published through its outbox: once the device is
//! open, and `gpu.adapter_count` again when a new reading of the adapters changes the count.
//! The host makes them absent when the module stops or its preparation is dropped; a host
//! that opens no device publishes none. Nothing here runs on the path of an image.

use t3dd_base::EngineError;
use t3dd_module::FactOutbox;
use t3dd_settings::FactValue;
use t3dd_settings::fact_names::{
    GPU_ADAPTER_COUNT, GPU_API, GPU_FAMILY, GPU_INDIRECT_LEVEL, GPU_MEMORY_BUDGET_BYTES,
    GPU_MEMORY_DEVICE_BYTES, GPU_MESH, GPU_QUEUE_ASYNC_NATIVE, GPU_RAYS, GPU_RENDER_PASS_TIER,
    GPU_TILE_BASED, GPU_UNIFIED_MEMORY,
};

use crate::device::GpuDevice;
use crate::model::capability::GpuCapabilities;
use crate::model::identity::{AdapterKind, FloorVerdict};
use crate::model::path::Technique;
use crate::system::GpuSystem;

/// Fixed (format): the family of the facts the module gives, as it declares them.
pub(crate) const GPU_FACTS: &str = "gpu.*";

/// The adapters `auto` may take on `system`: at the floor, and on the processor only where
/// `allow_software`.
pub(crate) fn adapter_count(system: &GpuSystem, allow_software: bool) -> u64 {
    let usable = system
        .adapters()
        .iter()
        .filter(|adapter| adapter.floor == FloorVerdict::Meets)
        .filter(|adapter| allow_software || adapter.kind != AdapterKind::Software)
        .count();
    u64::try_from(usable).unwrap_or(u64::MAX)
}

/// Publishes every fact of the device `device`, open on an adapter of `system`: the count of
/// the adapters it published as `gpu.adapter_count`.
///
/// # Errors
///
/// What the outbox refused: a life of the module that ended.
pub(crate) fn publish_device(
    facts: &FactOutbox,
    system: &GpuSystem,
    device: &GpuDevice,
    allow_software: bool,
) -> Result<u64, EngineError> {
    let count = adapter_count(system, allow_software);
    let capabilities = device.capabilities();
    let profile = capabilities.profile();
    let unified = system
        .adapters()
        .iter()
        .find(|adapter| adapter.id == device.adapter())
        .is_some_and(|adapter| adapter.unified_memory);
    let tier = profile.render_pass_tier.map_or(FactValue::Absent, |tier| {
        FactValue::Unsigned(u64::from(tier))
    });
    let published = [
        (GPU_ADAPTER_COUNT, FactValue::Unsigned(count)),
        (GPU_UNIFIED_MEMORY, FactValue::Bool(unified)),
        (
            GPU_MEMORY_DEVICE_BYTES,
            FactValue::Unsigned(profile.memory.device_bytes),
        ),
        (
            GPU_MEMORY_BUDGET_BYTES,
            FactValue::Unsigned(profile.memory.budget_bytes),
        ),
        (GPU_TILE_BASED, FactValue::Bool(profile.tile_based)),
        (GPU_RENDER_PASS_TIER, tier),
        (GPU_API, FactValue::Text(capabilities.api().as_str().into())),
        (GPU_FAMILY, FactValue::Text(profile.family.into())),
        (
            GPU_QUEUE_ASYNC_NATIVE,
            FactValue::Bool(native(capabilities, Technique::AsyncCompute)),
        ),
        (
            GPU_INDIRECT_LEVEL,
            FactValue::Unsigned(u64::from(capabilities.indirect_level())),
        ),
        (
            GPU_MESH,
            FactValue::Bool(native(capabilities, Technique::Mesh)),
        ),
        (
            GPU_RAYS,
            FactValue::Bool(native(capabilities, Technique::Rays)),
        ),
    ];
    for (name, value) in published {
        facts.publish(name, value)?;
    }
    Ok(count)
}

/// Whether `technique` takes a native path on the device: a path in use that is not the
/// fallback of its row.
fn native(capabilities: &GpuCapabilities, technique: Technique) -> bool {
    capabilities
        .path(technique)
        .path()
        .is_some_and(|path| Some(path) != technique.row().fallback)
}
