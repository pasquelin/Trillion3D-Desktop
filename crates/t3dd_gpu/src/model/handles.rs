//! The names of the model: adapters, displays, and the generational handles of the objects a
//! device makes.
//!
//! A handle carries an index and a generation (`t3dd_base::RawHandle`): once its slot is
//! reused, an old handle never names the new occupant. The objects themselves (buffers,
//! textures, pipelines, acceleration structures, heaps) are made by the device; this file only
//! names them, so that every part of the crate and every realization speaks of them alike.

use core::fmt;

/// An adapter, stable across a session: what the system calls it (the registry identifier
/// under Metal, the locally unique identifier under Direct3D 12, vendor, device and index under
/// Vulkan). Chosen by `gpu.adapter.choice`, by this number or by rank.
#[derive(Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord, Debug)]
pub struct AdapterId(pub u64);

impl fmt::Display for AdapterId {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "{}", self.0)
    }
}

/// A display an adapter drives, as the system names it. The common display key of the
/// engine replaces it once the foundation offers one.
#[derive(Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord, Debug)]
pub struct DisplayId(pub u64);

t3dd_base::define_handle! {
    /// A buffer of a device.
    pub struct BufferId;
}
t3dd_base::define_handle! {
    /// A texture of a device.
    pub struct TextureId;
}
t3dd_base::define_handle! {
    /// A pipeline of a device: pending, ready or failed.
    pub struct PipelineId;
}
t3dd_base::define_handle! {
    /// An acceleration structure of a device.
    pub struct AccelId;
}
t3dd_base::define_handle! {
    /// A heap of a device, where resources are placed.
    pub struct HeapId;
}

/// The case of a view in the resource table: what a shader reads by index.
#[derive(Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord, Debug)]
pub struct BindIndex(pub u32);

/// The case of a sampler in the sampler table: what a shader reads by index.
#[derive(Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord, Debug)]
pub struct SamplerIndex(pub u32);
