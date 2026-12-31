//! The one model of binding: two tables per device, the resource table (views of textures and
//! of buffers) and the sampler table. A shader reads `table[index]`; the engine sees only
//! `BindIndex` and `SamplerIndex`, given by making a view or a sampler. A case is taken from a
//! queue of free cases without a lock, its descriptor written straight into the table the GPU
//! sees by the realization, and the case comes back to the queue only after its retirement
//! passed the counters: the GPU never reads a case while it is written, and no copy of a table
//! is ever made.

pub(crate) mod table;

pub use t3dd_gpu_words::{SamplerAddress, SamplerDesc, SamplerFilter};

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
    /// A sampler, its case and its generation: the same for each use of an equal description, so
    /// that each owner destroys it once and never reads it after.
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
