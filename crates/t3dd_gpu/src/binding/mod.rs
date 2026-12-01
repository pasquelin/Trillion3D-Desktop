//! The one model of binding: two tables per device, the resource table (views of textures and
//! of buffers) and the sampler table. A shader reads `table[index]`; the engine sees only
//! `BindIndex` and `SamplerIndex`, given by making a view or a sampler. A case is taken from a
//! queue of free cases without a lock, its descriptor written straight into the table the GPU
//! sees by the realization, and the case comes back to the queue only after its retirement
//! passed the counters: the GPU never reads a case while it is written, and no copy of a table
//! is ever made.

pub(crate) mod table;

use crate::model::handles::{BindIndex, BufferId, SamplerIndex, TextureId};

t3dd_base::define_handle! {
    /// A view, held by its owner: its case and its generation, so that a second destruction
    /// never reaches the next view of its case.
    pub struct ViewId;
}

impl ViewId {
    /// Its case in the resource table: what shaders index, and what the data of the GPU
    /// keeps.
    pub const fn index(self) -> BindIndex {
        BindIndex(self.raw().index())
    }
}

t3dd_base::define_handle! {
    /// A sampler, held by its owner: its case and its generation.
    pub struct SamplerId;
}

impl SamplerId {
    /// Its case in the sampler table: what shaders index.
    pub const fn index(self) -> SamplerIndex {
        SamplerIndex(self.raw().index())
    }
}

/// The resource a view names.
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
pub enum ViewResource {
    /// A buffer, whole.
    Buffer(BufferId),
    /// A texture, every level and layer.
    Texture(TextureId),
}

/// The description of a view.
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
pub struct ViewDesc {
    /// The resource it names; the view keeps it alive.
    pub resource: ViewResource,
    /// Whether a shader writes through the view: the resource must carry the use.
    pub writable: bool,
}

/// How a sampler filters.
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug, Default)]
pub enum SamplerFilter {
    /// The nearest texel.
    #[default]
    Nearest,
    /// Linear between texels.
    Linear,
}

/// What a sampler does past the edge of its texture.
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug, Default)]
pub enum SamplerAddress {
    /// The edge repeated.
    #[default]
    Clamp,
    /// The texture repeated.
    Repeat,
    /// The texture repeated, mirrored.
    Mirror,
}

/// The description of a sampler.
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug, Default)]
pub struct SamplerDesc {
    /// The filter when the texture is magnified.
    pub magnify: SamplerFilter,
    /// The filter when the texture is minified.
    pub minify: SamplerFilter,
    /// The filter between levels of detail.
    pub between_levels: SamplerFilter,
    /// Past the edge, across.
    pub address_u: SamplerAddress,
    /// Past the edge, down.
    pub address_v: SamplerAddress,
    /// Past the edge, in depth.
    pub address_w: SamplerAddress,
}
