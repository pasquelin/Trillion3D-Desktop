//! The words of the GPU layer, written once for the layer (`t3dd_gpu`) and for the boundaries
//! under it (`t3dd_metal_bridge`) (`docs/specs/P2-fenetre-carte-graphique-et-affichage/010-carte-graphique/001-gpu-sommaire-et-validation.md`): the kinds of memory, the
//! uses of a buffer and of a texture, the formats of a texture, the room a resource takes in a
//! heap, what opening a region of the upload ring gave, what a batch is for and the axes of a count of groups, the logical queues,
//! the stages, the accesses and the sorts of passes of a cut, the names of the paths, the colour
//! space of a surface, the metadata of a high dynamic range, what a time of presentation is, what
//! a display link is made with, the bound of the settings a boundary holds as its structure, the
//! primitives, the blendings and the comparisons of the fixed state of a pipeline, the description
//! of a sampler, the form of the signed table of a package of shaders and the key of the build it
//! is verified under, and the codes of the refusals of the domain `gpu`.
//!
//! Data and their rules only: no state, no `unsafe`, no call to a system or to an API, no
//! allocation (the signed table is read and written through its caller, which keeps the bytes).
//! The layer re-exports every word under its own path; a boundary takes them as they are and
//! turns each into its native value where it calls its API, so that the realization between the
//! two converts none.

pub mod codes;

mod batch;
mod bounds;
mod memory;
mod path;
mod pipeline;
mod queue;
mod sampler;
mod seal;
mod surface;
mod sync;

pub use batch::{BatchKind, GROUP_AXES};
pub use bounds::{PUSH_DATA_HIGHEST, PUSH_DATA_HIGHEST_U32};
pub use memory::{BufferUsage, Footprint, MemoryKind, RegionOutcome, TextureFormat, TextureUsage};
pub use path::{PathId, PathSet, SEALED_NEEDS};
pub use pipeline::{
    BlendFactor, BlendOp, BlendState, BlendTerm, CompareOp, PrimitiveKind, StencilOp, WRITE_ALL,
    WRITE_ALPHA, WRITE_BLUE, WRITE_GREEN, WRITE_RED,
};
pub use queue::QueueRole;
pub use sampler::{SamplerAddress, SamplerDesc, SamplerFilter};
pub use seal::{
    SIGNATURE_BYTES, SealEntry, SealTable, TRUST_KEY_BYTES, TRUST_KEY_VARIABLE, trust_key_of,
    trust_key_text,
};
#[cfg(any(test, feature = "write"))]
pub use seal::{SealWritten, write_seal_table};
pub use surface::{
    DisplayLinkDesc, DisplayLinkSink, FrameRateRange, HdrMetadata, PresentedKind, SurfaceColorSpace,
};
pub use sync::{AccessMask, LastAccess, PassKinds, StageMask};
