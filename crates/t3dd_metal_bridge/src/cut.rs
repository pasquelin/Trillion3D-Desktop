//! The cuts of a batch under Metal (`docs/design/gpu.md` §3.9, "Les coupures sous Metal"; F16j,
//! P139 of the audit).
//!
//! No resource is tracked by the driver (every one is made untracked): two commands that touch
//! the same resource are ordered only by a cut the caller gives between them
//! ([`crate::NativeBatch::cut`]). The boundary writes both sides of each cut itself, from the one
//! cut it is given, and a cut orders everything encoded before it on its queue: in its batch, and
//! in the batches submitted before on the same queue.
//!
//! - **Metal 4**: between passes, one consumer barrier of the queue at the start of the pass that
//!   consumes, with the stages waited for and the stages that wait in the same call (Apple: a
//!   barrier orders work, not other barriers, so one dependency is one barrier, never two
//!   chained). Inside a pass of copy (a cut between two of its commands), the queue barrier, then
//!   the barrier of the encoder, the pass kept open: the first waits for the passes before, the
//!   second for the copies of the pass before the cut, named by the stages of a pass of copy
//!   alone (the validation of Metal refuses any other stage in the barrier of an encoder).
//! - **Metal 3**: one fence per native queue, owned by the device; every pass updates it as it
//!   ends, at its widest stage; a cut ends the open pass of copy or render pass (a pass of copy of
//!   Metal 3 has no barrier inside) and makes the next pass of each work it holds back wait for
//!   it, whether in the same batch or at the start of the next batch of the queue. A pass of
//!   compute stays open: its next dispatch waits for the fence, then for a barrier of memory
//!   (amendment 5 line 1). **Every pass waits for the fence at its opening**, a cut or not, then
//!   updates it at its end: the passes of a queue form a chain (`docs/design/gpu.md` amendment 65
//!   line 14). Apple writes that a wait waits for "all update commands you encode for the same
//!   fence in the other relevant, producing passes", without saying which are relevant, and that a
//!   fence is reused "after encoding a wait command": an update made after another one with no wait
//!   between may be the only one a later wait sees (*Synchronizing passes with a fence*, page
//!   `MTLFence`, read on 2026-12-14). In the chain, each update follows a wait for the one before,
//!   so a wait at a cut waits for every pass before it, the order the check of the declared
//!   accesses approves. The cost: the passes of a queue of Metal 3 no longer overlap; Metal 4,
//!   whose barriers of the queue wait for every pass before them, keeps its overlap.
//!
//! A cut is written at the next command of the work it holds back; a command of other work
//! passes it, and it keeps waiting.
//!
//! Two cuts in a row are joined into one, their stages put together (a wider wait, never a
//! missing one).
//!
//! **Not verified** (P139): the stage at which the writes of the attachments of a render pass
//! (its load and its store) count, for a barrier or a fence that follows; no page read says it.
//! The boundary takes every stage of a render pass on both sides: vertex, fragment, tile, object
//! and mesh, the widest.

use objc2::runtime::ProtocolObject;
use objc2_metal::{
    MTL4CommandEncoder, MTL4VisibilityOptions, MTLBarrierScope, MTLBlitCommandEncoder,
    MTLComputeCommandEncoder, MTLFence, MTLRenderCommandEncoder, MTLRenderStages, MTLStages,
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
    /// The dispatches of a pass of compute (`docs/design/gpu.md` amendment 62 line 3 (e)).
    pub const COMPUTE: Self = Self(1 << 2);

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

    /// The stages of this set that are not in `other`.
    #[inline]
    const fn without(self, other: Self) -> Self {
        Self(self.0 & !other.0)
    }

    /// The stages of Metal 4 of this set.
    fn metal4(self) -> MTLStages {
        let mut native = MTLStages::empty();
        if self.contains(Self::COPY) {
            native |= MTLStages::Blit;
        }
        if self.contains(Self::RENDER) {
            native |= METAL4_RENDER_STAGES;
        }
        if self.contains(Self::COMPUTE) {
            native |= MTLStages::Dispatch;
        }
        native
    }
}

/// Fixed (structure): the stages of a render pass of Metal 4 a barrier names: every stage a render
/// pass has (P139, the stage of the attachments not verified: the widest).
const METAL4_RENDER_STAGES: MTLStages = MTLStages::Vertex
    .union(MTLStages::Fragment)
    .union(MTLStages::Tile)
    .union(MTLStages::Object)
    .union(MTLStages::Mesh);

/// Fixed (structure): the stages of a render pass of Metal 3 that a fence waits before and is
/// updated after: every stage a render pass has (P139, the stage of the attachments not verified:
/// the widest).
const RENDER_PASS_STAGES: MTLRenderStages = MTLRenderStages::Vertex
    .union(MTLRenderStages::Fragment)
    .union(MTLRenderStages::Tile)
    .union(MTLRenderStages::Object)
    .union(MTLRenderStages::Mesh);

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

    /// The cut that still holds back the work of `after` other than `taken`, once a pass of
    /// `taken` waited for it: none if `taken` was all of it.
    pub(crate) fn left_after(self, taken: PassStages) -> Option<Self> {
        let after = self.after.without(taken);
        (!after.is_empty()).then_some(Self {
            before: self.before,
            after,
        })
    }
}

/// Metal 4: the consumer barrier of the queue for `cut`, in the pass `encoder` that consumes,
/// before its next command (P139): the stages of the passes before waited for and the stages that
/// wait in one call, the caches flushed to the memory of the device. One message.
pub(crate) fn metal4_barrier(encoder: &ProtocolObject<dyn MTL4CommandEncoder>, cut: Cut) -> u32 {
    encoder.barrierAfterQueueStages_beforeStages_visibilityOptions(
        cut.before.metal4(),
        cut.after.metal4(),
        MTL4VisibilityOptions::Device,
    );
    1
}

/// Metal 4: `cut` between two commands of the open pass `encoder`, whose work is `kind`, a pass of
/// copy or of compute (P139; amendment 5 line 1): the barrier of the queue, which waits for the
/// passes before; then, when the cut waits for the work of `kind` and the next command is of it,
/// the barrier of the encoder, which waits for the commands of this pass before the cut, with the
/// stages of `kind` alone (the validation of Metal refuses any other stage in the barrier of an
/// encoder). The pass stays open. One or two messages: how many.
pub(crate) fn metal4_barriers_in_pass(
    encoder: &ProtocolObject<dyn MTL4CommandEncoder>,
    cut: Cut,
    kind: PassStages,
) -> u32 {
    let queue = metal4_barrier(encoder, cut);
    if !cut.before.contains(kind) || !cut.after.contains(kind) {
        return queue;
    }
    encoder.barrierAfterEncoderStages_beforeEncoderStages_visibilityOptions(
        kind.metal4(),
        kind.metal4(),
        MTL4VisibilityOptions::Device,
    );
    queue + 1
}

/// The messages written at the opening of a pass to order it: those of a cut it takes, counted as
/// the messages of the cuts, and, under Metal 3, the wait of the chain of the passes of its queue
/// (amendment 65 line 14), which the tests count apart.
#[derive(Debug, Clone, Copy, Default)]
pub(crate) struct Written {
    /// The messages of the cut taken.
    pub(crate) cut: u32,
    /// The waits of the chain: one under Metal 3, none under Metal 4.
    pub(crate) chain: u32,
}

impl Written {
    /// Metal 4: the barrier of `cut`, if any, written at the opening of the pass of `encoder`
    /// ([`metal4_barrier`]); no wait of the chain.
    pub(crate) fn metal4(
        encoder: &ProtocolObject<dyn MTL4CommandEncoder>,
        cut: Option<Cut>,
    ) -> Self {
        Self {
            cut: cut.map_or(0, |cut| metal4_barrier(encoder, cut)),
            chain: 0,
        }
    }

    /// Metal 3: the wait of the chain, and the cut, if `cut`, that wait orders.
    fn chained(cut: bool) -> Self {
        Self {
            cut: u32::from(cut),
            chain: 1,
        }
    }
}

/// Metal 3: the pass of copy `encoder` updates `fence` at its end (the producing side, P139). One
/// message.
pub(crate) fn metal3_copy_produces(
    encoder: &ProtocolObject<dyn MTLBlitCommandEncoder>,
    fence: &ProtocolObject<dyn MTLFence>,
) -> u32 {
    encoder.updateFence(fence);
    1
}

/// Metal 3: the pass of copy `encoder` waits for `fence` before its first command, whether a
/// `cut` holds it back or not (the chain of the passes of a queue, `docs/design/gpu.md` amendment
/// 65 line 14). One message; counted as a message of a cut when a cut holds it back.
pub(crate) fn metal3_copy_opens(
    encoder: &ProtocolObject<dyn MTLBlitCommandEncoder>,
    fence: &ProtocolObject<dyn MTLFence>,
    cut: bool,
) -> Written {
    encoder.waitForFence(fence);
    Written::chained(cut)
}

/// Metal 3: the pass of compute `encoder` updates `fence` at its end (the producing side, P139).
/// One message.
pub(crate) fn metal3_compute_produces(
    encoder: &ProtocolObject<dyn MTLComputeCommandEncoder>,
    fence: &ProtocolObject<dyn MTLFence>,
) -> u32 {
    encoder.updateFence(fence);
    1
}

/// Metal 3: the pass of compute `encoder` waits for `fence` before its first dispatch, whether a
/// `cut` holds it back or not (the chain of the passes of a queue). One message; counted as a
/// message of a cut when a cut holds it back.
pub(crate) fn metal3_compute_opens(
    encoder: &ProtocolObject<dyn MTLComputeCommandEncoder>,
    fence: &ProtocolObject<dyn MTLFence>,
    cut: bool,
) -> Written {
    encoder.waitForFence(fence);
    Written::chained(cut)
}

/// Metal 3: a cut inside the pass of compute `encoder`, before its next dispatch (§3.9; amendment 5
/// line 1): the wait for `fence`, which orders the passes before (Metal evaluates it at the start
/// of the pass, which orders no less); then the barrier of memory, which orders the dispatches of
/// this pass before the cut, the dispatches before it keeping their overlap. Two messages.
pub(crate) fn metal3_compute_cut_in_pass(
    encoder: &ProtocolObject<dyn MTLComputeCommandEncoder>,
    fence: &ProtocolObject<dyn MTLFence>,
) -> u32 {
    encoder.waitForFence(fence);
    encoder.memoryBarrierWithScope(MTLBarrierScope::Buffers | MTLBarrierScope::Textures);
    WAIT_AND_BARRIER
}

/// Fixed (structure): the messages of a cut inside a pass of compute of Metal 3: the wait, then
/// the barrier of memory.
const WAIT_AND_BARRIER: u32 = 2;

/// Metal 3: the render pass `encoder` updates `fence` after its stages (the producing side). One
/// message.
pub(crate) fn metal3_render_produces(
    encoder: &ProtocolObject<dyn MTLRenderCommandEncoder>,
    fence: &ProtocolObject<dyn MTLFence>,
) -> u32 {
    encoder.updateFence_afterStages(fence, RENDER_PASS_STAGES);
    1
}

/// Metal 3: the render pass `encoder` waits for `fence` before its stages, whether a `cut` holds it
/// back or not (the chain of the passes of a queue). One message; counted as a message of a cut
/// when a cut holds it back.
pub(crate) fn metal3_render_opens(
    encoder: &ProtocolObject<dyn MTLRenderCommandEncoder>,
    fence: &ProtocolObject<dyn MTLFence>,
    cut: bool,
) -> Written {
    encoder.waitForFence_beforeStages(fence, RENDER_PASS_STAGES);
    Written::chained(cut)
}

#[cfg(test)]
mod tests {
    use crate::common::paths;
    use crate::encode::BufferFill;
    use crate::encode::tests::Stage;
    use crate::memory::{MemoryKind, TextureDesc, TextureFormat, TextureUsage};
    use crate::queue::ApiPath;
    use crate::test_support::Must;

    /// `every_pass_of_metal3_waits_for_its_fence` (§3.9; amendment 65 line 14, B16): under Metal 3,
    /// a pass of copy, a render pass and a pass of copy again, with no cut between them, each wait
    /// for the fence of the queue at their opening, so that a wait at a later cut follows every
    /// update before it; under Metal 4, whose barriers wait for every pass before them, none does.
    /// Fault seen failing: the wait written only for a cut, no pass of Metal 3 waits.
    #[test]
    fn every_pass_of_metal3_waits_for_its_fence() {
        /// The passes the batch opens.
        const PASSES: u64 = 3;
        for (_, api) in paths() {
            let mut stage = Stage::new(api);
            let buffer = stage.buffer(64);
            let target = stage
                .device()
                .create_texture(&TextureDesc {
                    width: 1,
                    height: 1,
                    format: TextureFormat::Rgba8Unorm,
                    usage: TextureUsage::RENDER_TARGET,
                    kind: MemoryKind::Device,
                })
                .must();
            stage.ready();
            let fill = BufferFill {
                buffer,
                offset: 0,
                bytes: 64,
                byte: 0,
            };
            let mut batch = stage.batch();
            batch.fill_buffer(stage.device(), &fill).must();
            batch.clear(stage.device(), target, [0.0; 4]).must();
            batch.fill_buffer(stage.device(), &fill).must();
            let expected = match api {
                ApiPath::Metal3 => PASSES,
                ApiPath::Metal4 => 0,
            };
            assert_eq!(u64::from(batch.chain_waits()), expected, "{api:?}");
            stage.run(batch);
        }
    }
}
