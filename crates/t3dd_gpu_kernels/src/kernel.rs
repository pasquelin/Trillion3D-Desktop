//! The kernels of the artifact, the pipeline each one is made from, and the set of their
//! pipelines a caller holds. The artifact comes from the package of the engine, sealed as every
//! artifact (gpu.md §3.14): the caller verifies it and gives it; this crate embeds no bytes.

use t3dd_alloc::MemoryAccount;
use t3dd_collections::NameId;
use t3dd_gpu::{
    FixedState, GpuLimits, PieceUse, PipelineDesc, PipelineFallbacks, PipelineId, PipelineKind,
    PipelineReads, PrimitiveKind, RasterState, SealedArtifact, StageEntry, TARGET_SHAPE_COLORS,
    TargetBlend, TargetShape, WRITE_ALL,
};

use crate::error::KernelError;
use crate::format::{GROUP_THREADS, PUSH_BYTES};

/// A kernel of the artifact `kernels`, by its function.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Kernel {
    /// The pair of each tile of a scan into the spine.
    ScanReduce,
    /// The scan of the spine, one group.
    ScanSpine,
    /// The sums of each tile, from the spine.
    ScanDownsweep,
    /// The count of each digit of each tile of the sort.
    SortCount,
    /// The keys and values of each tile written in the order of their digit.
    SortScatter,
    /// The mark of each record of draw arguments kept.
    ArgsMark,
    /// The kept records written at their places, the count, the zeros past it.
    ArgsScatter,
}

impl Kernel {
    /// Every kernel, in the order of [`KernelPipelines`].
    pub const ALL: [Self; 7] = [
        Self::ScanReduce,
        Self::ScanSpine,
        Self::ScanDownsweep,
        Self::SortCount,
        Self::SortScatter,
        Self::ArgsMark,
        Self::ArgsScatter,
    ];

    /// The kernels.
    pub const COUNT: usize = Self::ALL.len();

    /// Fixed (format): the name of its function in the artifact.
    pub const fn function(self) -> &'static str {
        match self {
            Self::ScanReduce => "scan_reduce",
            Self::ScanSpine => "scan_spine",
            Self::ScanDownsweep => "scan_downsweep",
            Self::SortCount => "sort_count",
            Self::SortScatter => "sort_scatter",
            Self::ArgsMark => "args_mark",
            Self::ArgsScatter => "args_scatter",
        }
    }

    /// Its rank in [`Kernel::ALL`].
    const fn rank(self) -> usize {
        match self {
            Self::ScanReduce => 0,
            Self::ScanSpine => 1,
            Self::ScanDownsweep => 2,
            Self::SortCount => 3,
            Self::SortScatter => 4,
            Self::ArgsMark => 5,
            Self::ArgsScatter => 6,
        }
    }
}

/// Whether a device of `limits` runs the kernels: a group of [`GROUP_THREADS`] threads.
///
/// # Errors
///
/// `gpu_kernels.group_too_small` when it runs fewer.
pub const fn check_limits(limits: &GpuLimits) -> Result<(), KernelError> {
    if limits.max_group_threads < GROUP_THREADS {
        return Err(KernelError::GroupTooSmall {
            needed: GROUP_THREADS,
            most: limits.max_group_threads,
        });
    }
    Ok(())
}

/// The compute pipeline of the function `entry` of `artifact`, the function of a kernel
/// ([`Kernel::function`], interned by the caller): a group of [`GROUP_THREADS`] threads, a block
/// of pushed data of [`PUSH_BYTES`], no constant, no fallback; named `name`, counted in `account`.
pub fn pipeline_desc<'a>(
    artifact: SealedArtifact<'a>,
    entry: NameId,
    name: NameId,
    account: MemoryAccount,
) -> PipelineDesc<'a> {
    PipelineDesc {
        name,
        kind: PipelineKind::Compute {
            kernel: StageEntry { artifact, entry },
            group: [GROUP_THREADS, 1, 1],
        },
        constants: &[],
        fixed: FixedState {
            raster: RasterState::default(),
            depth: None,
            stencil: None,
            blend: [TargetBlend {
                blend: None,
                write_mask: WRITE_ALL,
            }; TARGET_SHAPE_COLORS],
            topology: PrimitiveKind::Triangles,
            samples: 1,
            alpha_to_coverage: false,
        },
        targets: TargetShape::Flexible,
        push_bytes: PUSH_BYTES,
        reads: PipelineReads::default(),
        pieces: PieceUse::Whole,
        fallbacks: PipelineFallbacks::default(),
        account,
    }
}

/// The pipelines of the kernels on one device, made by the caller from [`pipeline_desc`], one per
/// kernel in the order of [`Kernel::ALL`].
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct KernelPipelines {
    pipelines: [PipelineId; Kernel::COUNT],
}

impl KernelPipelines {
    /// The set of `pipelines`, one per kernel in the order of [`Kernel::ALL`].
    pub const fn new(pipelines: [PipelineId; Kernel::COUNT]) -> Self {
        Self { pipelines }
    }

    /// The pipeline of `kernel`.
    pub const fn of(&self, kernel: Kernel) -> PipelineId {
        self.pipelines[kernel.rank()]
    }
}

#[cfg(test)]
mod tests;
