//! The cuts of a batch under Metal (`docs/specs/P2-fenetre-carte-graphique-et-affichage/010-carte-graphique/005-gpu-files-compteurs-coupures-de-sync.md` §3.9, "Les coupures sous Metal"; F16j,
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
//!   alone (the validation of Metal refuses any other stage in the barrier of an encoder). Neither
//!   orders the commands of that pass for the passes after it: the barrier of the queue waits for
//!   the passes before its encoder, that of the encoder holds back its own encoder alone. So the
//!   pass writes, as it ends, one producer barrier of the stages of its cuts
//!   (`barrierAfterStages:beforeQueueStages:visibilityOptions:`), which holds back the encoders
//!   after it, in this batch and the next ones of the queue, until its commands are done (header
//!   `MTL4CommandEncoder.h`, read on 2026-12-26).
//! - **Metal 3**: one fence per native queue, owned by the device; every pass updates it as it
//!   ends, at its widest stage; a cut ends the open pass of copy or render pass (a pass of copy of
//!   Metal 3 has no barrier inside) and makes the next pass of each work it holds back wait for
//!   it, whether in the same batch or at the start of the next batch of the queue. A pass of
//!   compute stays open: its next dispatch waits for the fence, then for a barrier of memory
//!   (`docs/specs/P2-fenetre-carte-graphique-et-affichage/010-carte-graphique/005-gpu-files-compteurs-coupures-de-sync.md`
//!   §3.9). **Every pass waits for the fence at its opening**, a cut or not, then updates it at its
//!   end: the passes of a queue form a chain
//!   (`docs/specs/P2-fenetre-carte-graphique-et-affichage/010-carte-graphique/027-gpu-suite-p90-f22-etiquette-et-capture-c.md`).
//!   Apple writes that a wait waits for "all update commands you encode for the same fence in the
//!   other relevant, producing passes", without saying which are relevant, and that a fence is
//!   reused "after encoding a wait command": an update made after another one with no wait between
//!   may be the only one a later wait sees (*Synchronizing passes with a fence*, page `MTLFence`,
//!   read on 2026-12-14). In the chain, each update follows a wait for the one before, so a wait at
//!   a cut waits for every pass before it, the order the check of the declared accesses approves.
//!   The cost: the passes of a queue of Metal 3 no longer overlap; Metal 4, whose barriers of the
//!   queue wait for every pass before them, keeps its overlap.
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
    MTL4CommandEncoder, MTL4ComputeCommandEncoder, MTL4VisibilityOptions, MTLBarrierScope,
    MTLBlitCommandEncoder, MTLComputeCommandEncoder, MTLFence, MTLRenderCommandEncoder,
    MTLRenderStages, MTLStages,
};

pub use t3dd_gpu_words::PassKinds;

use crate::BridgeError;

/// The stages of Metal 4 of a set of sorts of passes, the side of a cut.
fn metal4_stages(kinds: PassKinds) -> MTLStages {
    let mut native = MTLStages::empty();
    if kinds.contains(PassKinds::COPY) {
        native |= MTLStages::Blit;
    }
    if kinds.contains(PassKinds::RENDER) {
        native |= METAL4_RENDER_STAGES;
    }
    if kinds.contains(PassKinds::COMPUTE) {
        native |= MTLStages::Dispatch;
    }
    native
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
    pub before: PassKinds,
    /// The work that waits.
    pub after: PassKinds,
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
    pub(crate) fn left_after(self, taken: PassKinds) -> Option<Self> {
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
        metal4_stages(cut.before),
        metal4_stages(cut.after),
        MTL4VisibilityOptions::Device,
    );
    1
}

/// Metal 4: `cut` between two commands of the open pass `encoder`, whose work is `kind`, a pass of
/// copy or of compute (P139;
/// `docs/specs/P2-fenetre-carte-graphique-et-affichage/010-carte-graphique/005-gpu-files-compteurs-coupures-de-sync.md`
/// §3.9): the barrier of the queue, which waits for the passes before; then, when the cut waits for
/// the work of `kind` and the next command is of it, the barrier of the encoder, which waits for
/// the commands of this pass before the cut, with the stages of `kind` alone (the validation of
/// Metal refuses any other stage in the barrier of an encoder). The pass stays open. One or two
/// messages: how many.
pub(crate) fn metal4_barriers_in_pass(
    encoder: &ProtocolObject<dyn MTL4CommandEncoder>,
    cut: Cut,
    kind: PassKinds,
) -> u32 {
    let queue = metal4_barrier(encoder, cut);
    if !cut.before.contains(kind) || !cut.after.contains(kind) {
        return queue;
    }
    encoder.barrierAfterEncoderStages_beforeEncoderStages_visibilityOptions(
        metal4_stages(kind),
        metal4_stages(kind),
        MTL4VisibilityOptions::Device,
    );
    queue + 1
}

/// Metal 4: what the cuts written inside the pass `encoder` ordered of its own commands, `cut`, for
/// the passes after it: the producer barrier of the queue, written before the pass ends. It waits
/// for every command of the pass, the ones after the last cut too: wider than the cut, never less.
/// One message.
pub(crate) fn metal4_produces(
    encoder: &ProtocolObject<dyn MTL4ComputeCommandEncoder>,
    cut: Cut,
) -> u32 {
    encoder.barrierAfterStages_beforeQueueStages_visibilityOptions(
        metal4_stages(cut.before),
        metal4_stages(cut.after),
        MTL4VisibilityOptions::Device,
    );
    1
}

/// The messages written at the opening of a pass to order it: those of a cut it takes, counted as
/// the messages of the cuts, and, under Metal 3, the wait of the chain of the passes of its queue
/// (`docs/specs/P2-fenetre-carte-graphique-et-affichage/010-carte-graphique/027-gpu-suite-p90-f22-etiquette-et-capture-c.md`),
/// which the tests count apart.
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
/// `cut` holds it back or not (the chain of the passes of a queue, `docs/specs/P2-fenetre-carte-graphique-et-affichage/010-carte-graphique/001-gpu-sommaire-et-validation.md`).
/// One message; counted as a message of a cut when a cut holds it back.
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

/// Metal 3: a cut inside the pass of compute `encoder`, before its next dispatch (§3.9;
/// `docs/specs/P2-fenetre-carte-graphique-et-affichage/010-carte-graphique/005-gpu-files-compteurs-coupures-de-sync.md`
/// §3.9): the wait for `fence`, which orders the passes before (Metal evaluates it at the start of
/// the pass, which orders no less); then the barrier of memory, which orders the dispatches of this
/// pass before the cut, the dispatches before it keeping their overlap. Two messages.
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
    use super::{Cut, PassKinds};
    use crate::common::paths;
    use crate::encode::tests::Stage;
    use crate::encode::{BufferFill, ReadSource};
    use crate::memory::{MemoryKind, TextureDesc, TextureFormat, TextureUsage};
    use crate::queue::ApiPath;
    use crate::test_support::Must;

    /// `every_pass_of_metal3_waits_for_its_fence` (§3.9;
    /// `docs/specs/P2-fenetre-carte-graphique-et-affichage/010-carte-graphique/027-gpu-suite-p90-f22-etiquette-et-capture-c.md`,
    /// B16): under Metal 3, a pass of copy, a render pass and a pass of copy again, with no cut
    /// between them, each wait for the fence of the queue at their opening, so that a wait at a
    /// later cut follows every update before it; under Metal 4, whose barriers wait for every pass
    /// before them, none does. Fault seen failing: the wait written only for a cut, no pass of
    /// Metal 3 waits.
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

    /// `a_cut_after_a_short_pass_waits_for_the_long_one_before` (§3.9;
    /// `docs/specs/P2-fenetre-carte-graphique-et-affichage/010-carte-graphique/027-gpu-suite-p90-f22-etiquette-et-capture-c.md`,
    /// M1 of the conformity), on the card, under Metal 3: a long render pass A clears a target of a
    /// hundredth of the budget of the memory the device reads (at most 16,384 texels a side), a
    /// short pass of copy B fills a small buffer without a cut, then a cut from the render passes
    /// to the copies, then a pass of copy C reads the last texel A cleared: C reads it cleared,
    /// every time. The risk it watches: the chain removed (a pass waits for the fence only at a
    /// cut), B updates the fence without waiting for A, and C, waiting for B's update alone, could
    /// read the texel before A cleared it. Not seen failing on the machine of measure (M2 Max,
    /// Metal 3 path): without the chain, 64 runs, and a long pass of copy before a short render
    /// pass, read what A wrote too, the driver holding the order; the test stays, the order being
    /// the one the check approves on every Metal 3 device
    /// (`docs/specs/P2-fenetre-carte-graphique-et-affichage/010-carte-graphique/027-gpu-suite-p90-f22-etiquette-et-capture-c.md`).
    #[test]
    fn a_cut_after_a_short_pass_waits_for_the_long_one_before() {
        /// The thousandths of the budget of the memory of the device, read at the start, the
        /// target A clears takes: enough for the clearing to last well past the short pass, on
        /// any device, never a size written.
        const TARGET_PERMILLE: u64 = 10;
        /// The thousandths of a whole.
        const PERMILLE: u64 = 1000;
        /// The widest side of a 2D texture on every device of the floor (Apple3 and later:
        /// 16,384 texels, *Metal Feature Set Tables*, read on 2026-12-14).
        const WIDEST_SIDE: u64 = 16_384;
        /// The bytes B fills.
        const SHORT_BYTES: u64 = 64;
        /// The bytes of one texel of the target.
        const TEXEL_BYTES: u64 = 16;
        /// The batches run: one late C is enough to fail.
        const RUNS: u16 = 8;
        /// A cut from the render passes to the copies.
        const RENDER_TO_COPY: Cut = Cut {
            before: PassKinds::RENDER,
            after: PassKinds::COPY,
        };
        for (_, api) in paths() {
            if api != ApiPath::Metal3 {
                continue;
            }
            let mut stage = Stage::new(api);
            let budget = stage.device().memory_budget().budget_bytes;
            let side = (budget / PERMILLE * TARGET_PERMILLE / TEXEL_BYTES)
                .isqrt()
                .min(WIDEST_SIDE);
            let long_side = u32::try_from(side).must();
            let short = stage.buffer(SHORT_BYTES);
            let target = stage
                .device()
                .create_texture(&TextureDesc {
                    width: long_side,
                    height: long_side,
                    format: TextureFormat::Rgba32Float,
                    usage: TextureUsage::RENDER_TARGET.with(TextureUsage::COPY_SOURCE),
                    kind: MemoryKind::Device,
                })
                .must();
            stage.ready();
            let slot = stage.device().readback_slot(0).must();
            for run in 1..=RUNS {
                let value = f32::from(run);
                let mut batch = stage.batch();
                batch
                    .clear(stage.device(), target, [f64::from(value); 4])
                    .must();
                let fill = BufferFill {
                    buffer: short,
                    offset: 0,
                    bytes: SHORT_BYTES,
                    byte: 0,
                };
                batch.fill_buffer(stage.device(), &fill).must();
                batch.cut(stage.device(), &RENDER_TO_COPY).must();
                let last = ReadSource::Texture {
                    texture: target,
                    origin: [long_side - 1, long_side - 1],
                    extent: [1, 1],
                    bytes_per_row: TEXEL_BYTES,
                };
                batch.read_back(stage.device(), last, slot).must();
                stage.run(batch);
                let expected: Vec<u8> = [value; 4].iter().flat_map(|v| v.to_le_bytes()).collect();
                assert_eq!(
                    stage.read(slot),
                    expected,
                    "run {run}: C read before A was done"
                );
            }
        }
    }

    /// `a_cut_taken_inside_a_pass_holds_back_the_passes_after_it` (§3.9): under Metal 4, a copy A, a
    /// cut from the copies to the copies and the drawings, a copy B that takes the cut inside the
    /// pass, then a clear: nothing else holds the clear back behind A, the barrier of an encoder
    /// holding back that encoder alone, so the pass writes one more barrier as it ends, for the
    /// passes after it, those of the next batch of the queue included. A pass without a cut inside
    /// writes none. Metal 3 ends the pass of copy at the cut: skipped by its name. Fault seen
    /// failing: the pass ended without its barrier, two messages and not three.
    #[test]
    fn a_cut_taken_inside_a_pass_holds_back_the_passes_after_it() {
        /// The bytes of the buffer the copies fill.
        const BYTES: u64 = 64;
        for (_, api) in paths() {
            if api == ApiPath::Metal3 {
                eprintln!("skipped on Metal3: a cut ends the pass of copy");
                continue;
            }
            let mut stage = Stage::new(api);
            let buffer = stage.buffer(BYTES);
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
                bytes: BYTES,
                byte: 0,
            };
            let cut = Cut {
                before: PassKinds::COPY,
                after: PassKinds::COPY.with(PassKinds::RENDER),
            };
            let mut batch = stage.batch();
            batch.fill_buffer(stage.device(), &fill).must();
            batch.cut(stage.device(), &cut).must();
            batch.fill_buffer(stage.device(), &fill).must();
            assert_eq!(batch.cut_messages(), 2, "the cut inside the pass");
            batch.clear(stage.device(), target, [0.0; 4]).must();
            assert_eq!(batch.cut_messages(), 3, "the pass ended holds the clear");
            batch.fill_buffer(stage.device(), &fill).must();
            batch.clear(stage.device(), target, [0.0; 4]).must();
            assert_eq!(batch.cut_messages(), 3, "a pass without a cut inside");
            stage.run(batch);
        }
    }
}
