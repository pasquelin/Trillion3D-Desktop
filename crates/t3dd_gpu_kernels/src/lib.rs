//! The shared compute kernels of the engine (`gpu.md` §3.15; spec
//! `333-carte-graphique-noyaux-somme-prefixe-et-tri`): written once in Slang
//! (`shaders/kernels.slang`), shared by every system that needs them.
//!
//! - the **exclusive prefix sum**, plain or segmented by the starts of its segments
//!   ([`record_scan`]);
//! - the **stable radix sort** of keys of 1 to 32 bits, with or without their values, equal keys
//!   in their order: the order of birth of the effects stays the order of the sort
//!   ([`record_sort`]);
//! - the **compaction of indirect draw arguments**: the records that draw something with a
//!   pipeline of the list, in their order, their count for an indirect count, and zeros past them
//!   for a path that draws the whole capacity ([`record_compaction`]).
//!
//! **No kernel waits for another group.** Every sum is reduce-then-scan: a dispatch reduces each
//! tile, one group scans the sums of the tiles, a last dispatch scans each tile from its prefix,
//! a cut between each. A single pass with a look-back at the tiles before it waits on a flag
//! another group sets, which needs a guarantee of forward progress between groups that Metal,
//! Mali, Adreno and the web do not give: here no group ever waits, on any device.
//!
//! **Nothing is read back.** A count written by the GPU is read by the kernels themselves
//! ([`ItemCount::Written`]); the dispatches cover the capacity. A plan ([`ScanPlan`],
//! [`SortPlan`], [`CompactPlan`]) is made once with the buffers; the recording allocates nothing.
//!
//! **The artifact** comes from the package of the engine, sealed as every artifact: the caller
//! makes the pipeline of each kernel from [`pipeline_desc`] and gives them as a
//! [`KernelPipelines`].

pub mod codes;
mod error;
pub mod format;
mod kernel;
mod plan;
mod record;
#[cfg(test)]
mod reference;
#[cfg(all(
    test,
    any(
        target_os = "macos",
        target_os = "ios",
        target_os = "tvos",
        target_os = "visionos"
    )
))]
mod sealed_tests;

pub use error::KernelError;
pub use kernel::{Kernel, KernelPipelines, check_limits, pipeline_desc};
pub use plan::{CompactPlan, Grid, ScanPlan, SortPlan};
pub use record::{
    CompactBuffers, CompactRule, ItemCount, SORT_PAIR, ScanBuffers, SortBuffers, Sorted,
    record_compaction, record_scan, record_sort,
};
