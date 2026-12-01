//! The names of the model: adapters, and the generational handles of the objects a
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

/// The one written form of an identifier, `id:<x>` in lowercase hexadecimal: the text
/// `gpu.adapter.choice` reads, so that a refusal that names an adapter can be copied there.
impl fmt::Display for AdapterId {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "{ASKED_ID}{:x}", self.0)
    }
}

/// Fixed (format): the prefix of a rank in the text of an adapter asked for.
pub(crate) const ASKED_RANK: &str = "rank:";
/// Fixed (format): the prefix of an identifier in the text of an adapter asked for.
pub(crate) const ASKED_ID: &str = "id:";

/// An adapter asked for by rank or by identifier: what `gpu.adapter_not_found` names. Written
/// `rank:<n>` in decimal or `id:<x>` in lowercase hexadecimal.
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
pub enum AdapterAsked {
    /// The rank in the list.
    Rank(u32),
    /// The identifier.
    Id(AdapterId),
}

impl fmt::Display for AdapterAsked {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Rank(rank) => write!(f, "{ASKED_RANK}{rank}"),
            Self::Id(id) => id.fmt(f),
        }
    }
}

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
