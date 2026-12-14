//! The words of the GPU layer, written once for the layer (`t3dd_gpu`) and for the boundaries
//! under it (`t3dd_metal_bridge`) (`docs/design/gpu.md` amendment 68): the kinds of memory, the
//! uses of a buffer and of a texture, the formats of a texture, the room a resource takes in a
//! heap, what opening a region of the upload ring gave, what a batch is for, the logical queues,
//! the stages, the accesses and the sorts of passes of a cut, the names of the paths, the colour
//! space of a surface, the metadata of a high dynamic range, what a time of presentation is, what
//! a display link is made with, the two bounds of the settings a boundary holds as its structure,
//! the codes of the refusals of the domain `gpu`, and the word of a closed choice in a tape of
//! commands ([`tape_word!`]).
//!
//! Data and their rules only: no state, no `unsafe`, no call to a system or to an API, no
//! allocation. The layer re-exports every word under its own path; a boundary takes them as they
//! are and turns each into its native value where it calls its API, so that the realization
//! between the two converts none.

pub mod codes;

mod batch;
mod bounds;
mod memory;
mod path;
mod queue;
mod surface;
mod sync;
mod tape;

pub use batch::BatchKind;
pub use bounds::{PUSH_DATA_HIGHEST, SAMPLER_SLOTS_LOWEST};
pub use memory::{BufferUsage, Footprint, MemoryKind, RegionOutcome, TextureFormat, TextureUsage};
pub use path::PathId;
pub use queue::QueueRole;
pub use surface::{
    DisplayLinkDesc, DisplayLinkSink, FrameRateRange, HdrMetadata, PresentedKind, SurfaceColorSpace,
};
pub use sync::{AccessMask, PassKinds, StageMask};
