//! The cuts of a batch under Metal (`docs/design/gpu.md` §3.9, "Les coupures sous Metal"; F16j,
//! P139 of the audit).
//!
//! No resource is tracked by the driver (every one is made untracked): two commands of a batch
//! that touch the same resource are ordered only by a cut the caller gives between them
//! ([`crate::NativeBatch::cut`]). The boundary writes both sides of each cut itself, from the one
//! cut it is given:
//!
//! - **Metal 4**: one consumer barrier in the pass that consumes, with the stages waited for and
//!   the stages that wait in the same call (Apple: a barrier orders work, not other barriers, so
//!   one dependency is one barrier, never two chained);
//! - **Metal 3**: a fence, updated at the end of the pass that produces, then waited for at the
//!   start of the pass that consumes; the producing pass is encoded before the consuming one, and
//!   a pass that both consumes and produces waits first, then updates.
//!
//! A cut ends the pass open in the batch: the work after it is a new pass. Two cuts in a row are
//! joined into one, their stages put together (a wider wait, never a missing one).
//!
//! **Not verified** (P139): the stage at which the writes of the attachments of a render pass
//! (its load and its store) count, for a barrier or a fence that follows; no page read says it.
//! The boundary takes every stage a render pass of this lot has, vertex and fragment, on both
//! sides: the widest of such a pass.
//!
//! **Not held under Metal 3**: a cut with no pass before it in its batch (its producer is in an
//! earlier batch): the fence of a batch is updated only by its own passes, so such a cut orders
//! nothing more than the queue does. Under Metal 4, the barrier waits for the stages of the work
//! submitted before on the queue, so it holds.

use objc2::runtime::ProtocolObject;
use objc2_metal::{
    MTL4CommandEncoder, MTL4VisibilityOptions, MTLBlitCommandEncoder, MTLFence,
    MTLRenderCommandEncoder, MTLRenderStages, MTLStages,
};

use crate::BridgeError;

/// What a side of a cut names: the work of the batch it waits for, or the work that waits.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct PassStages(u32);

impl PassStages {
    /// The copies of a pass of copy.
    pub const COPY: Self = Self(1);
    /// A render pass, its attachments included.
    pub const RENDER: Self = Self(1 << 1);

    /// Both sets of stages.
    #[must_use]
    pub const fn with(self, other: Self) -> Self {
        Self(self.0 | other.0)
    }

    /// Whether every stage of `other` is in this set.
    #[inline]
    pub const fn contains(self, other: Self) -> bool {
        self.0 & other.0 == other.0
    }

    #[inline]
    const fn is_empty(self) -> bool {
        self.0 == 0
    }

    /// The stages of Metal 4 of this set.
    fn metal4(self) -> MTLStages {
        let mut native = MTLStages::empty();
        if self.contains(Self::COPY) {
            native |= MTLStages::Blit;
        }
        if self.contains(Self::RENDER) {
            native |= MTLStages::Vertex | MTLStages::Fragment;
        }
        native
    }
}

/// Fixed (structure): the stages of a render pass of Metal 3 that a fence waits before and is
/// updated after: every stage a render pass of this lot has (P139, the stage of the attachments
/// not verified: the widest).
const RENDER_PASS_STAGES: MTLRenderStages =
    MTLRenderStages::Vertex.union(MTLRenderStages::Fragment);

/// A cut between the commands of a batch (F16j): the work of `before` encoded before it finishes,
/// and its writes are visible, before the work of `after` encoded after it begins.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Cut {
    /// The work waited for.
    pub before: PassStages,
    /// The work that waits.
    pub after: PassStages,
}

impl Cut {
    /// Refuses a cut with an empty side (`gpu.invalid_description`): it would order nothing.
    pub(crate) fn check(&self) -> Result<(), BridgeError> {
        if self.before.is_empty() || self.after.is_empty() {
            Err(BridgeError::InvalidDescription)
        } else {
            Ok(())
        }
    }

    /// One cut that holds both: their stages put together.
    pub(crate) fn joined(self, other: Option<Self>) -> Self {
        match other {
            Some(other) => Self {
                before: self.before.with(other.before),
                after: self.after.with(other.after),
            },
            None => self,
        }
    }
}

/// Metal 4: the consumer barrier of `cut`, in the pass `encoder` that consumes, before its first
/// command (P139): the stages waited for and the stages that wait in one call, the caches flushed
/// to the memory of the device.
pub(crate) fn metal4_barrier(encoder: &ProtocolObject<dyn MTL4CommandEncoder>, cut: Cut) {
    encoder.barrierAfterQueueStages_beforeStages_visibilityOptions(
        cut.before.metal4(),
        cut.after.metal4(),
        MTL4VisibilityOptions::Device,
    );
}

/// Metal 3: the pass of copy `encoder` updates `fence` at its end (the producing side, P139).
pub(crate) fn metal3_copy_produces(
    encoder: &ProtocolObject<dyn MTLBlitCommandEncoder>,
    fence: &ProtocolObject<dyn MTLFence>,
) {
    encoder.updateFence(fence);
}

/// Metal 3: the pass of copy `encoder` waits for `fence` before its first command (the consuming
/// side, P139).
pub(crate) fn metal3_copy_consumes(
    encoder: &ProtocolObject<dyn MTLBlitCommandEncoder>,
    fence: &ProtocolObject<dyn MTLFence>,
) {
    encoder.waitForFence(fence);
}

/// Metal 3: the render pass `encoder` updates `fence` after its stages (the producing side).
pub(crate) fn metal3_render_produces(
    encoder: &ProtocolObject<dyn MTLRenderCommandEncoder>,
    fence: &ProtocolObject<dyn MTLFence>,
) {
    encoder.updateFence_afterStages(fence, RENDER_PASS_STAGES);
}

/// Metal 3: the render pass `encoder` waits for `fence` before its stages (the consuming side).
pub(crate) fn metal3_render_consumes(
    encoder: &ProtocolObject<dyn MTLRenderCommandEncoder>,
    fence: &ProtocolObject<dyn MTLFence>,
) {
    encoder.waitForFence_beforeStages(fence, RENDER_PASS_STAGES);
}
