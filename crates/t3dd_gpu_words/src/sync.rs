//! The words of a cut of synchronization (§3.9): the stages of the pipelines, the accesses to
//! memory, and the sorts of the native passes a cut owes to the work that follows. The layer
//! records them, the boundaries take them as they are; each turns them into its native stages
//! where it encodes a barrier or a fence.

use crate::queue::QueueRole;

t3dd_base::define_flags! {
    /// Stages of the pipelines, as a set of bits.
    #[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
    pub struct StageMask(pub u32) {
        /// The reading of the arguments of indirect commands.
        INDIRECT,
        /// The vertex and mesh shaders.
        VERTEX,
        /// The fragment shaders.
        FRAGMENT,
        /// The writes of the colour attachments.
        COLOR_OUTPUT,
        /// The tests and writes of the depth attachment.
        DEPTH,
        /// The compute shaders.
        COMPUTE,
        /// The copies, fills and clears.
        COPY,
        /// The builds of acceleration structures.
        ACCEL,
    }
}

t3dd_base::define_flags! {
    /// The sorts of the native passes the commands of a batch are encoded in, as a set of three
    /// bits (`docs/specs/P2-fenetre-carte-graphique-et-affichage/010-carte-graphique/005-gpu-files-compteurs-coupures-de-sync.md` §3.9, amendment 29 line 1): what a command serves, what a cut
    /// owes to the work that follows it on its native queue, and what each side of a cut of a
    /// boundary names: the work of the batch it waits for, or the work that waits.
    #[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
    pub struct PassKinds(u8) {
        /// The render passes.
        RENDER,
        /// The compute passes, the builds of acceleration structures included.
        COMPUTE,
        /// The passes of copies.
        COPY,
    }
}

impl PassKinds {
    /// The bits of a set, three: the width of `ALL`, what a tape packs a set in.
    pub const BITS: u32 = u8::BITS - Self::ALL.0.leading_zeros();

    /// The sorts still owed once work that serves `serves` and owes `owes` follows: those it
    /// serves paid, those it owes added.
    #[must_use]
    #[inline]
    pub const fn followed_by(self, serves: Self, owes: Self) -> Self {
        self.without(serves).with(owes)
    }

    /// The sorts that execute the stages of `stages`: the stages of a render pass, the render
    /// passes; compute and the builds, the compute passes; the copies, the passes of copies; the
    /// reading of indirect arguments, the render and the compute passes. The table of the stages,
    /// the one of the layer, which the realizations read too.
    #[inline]
    pub const fn of_stages(stages: StageMask) -> Self {
        let render = StageMask::VERTEX
            .with(StageMask::FRAGMENT)
            .with(StageMask::COLOR_OUTPUT)
            .with(StageMask::DEPTH)
            .with(StageMask::INDIRECT);
        let compute = StageMask::COMPUTE
            .with(StageMask::ACCEL)
            .with(StageMask::INDIRECT);
        let mut kinds = Self::NONE;
        if stages.intersects(render) {
            kinds = kinds.with(Self::RENDER);
        }
        if stages.intersects(compute) {
            kinds = kinds.with(Self::COMPUTE);
        }
        if stages.intersects(StageMask::COPY) {
            kinds = kinds.with(Self::COPY);
        }
        kinds
    }
}

t3dd_base::define_flags! {
    /// Accesses to memory, as a set of bits.
    #[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
    pub struct AccessMask(pub u32) {
        /// The reading of indirect arguments.
        INDIRECT_READ,
        /// A read by a shader.
        SHADER_READ,
        /// A write by a shader.
        SHADER_WRITE,
        /// A write of a colour attachment.
        COLOR_WRITE,
        /// A read of the depth attachment.
        DEPTH_READ,
        /// A write of the depth attachment.
        DEPTH_WRITE,
        /// The source of a copy.
        COPY_READ,
        /// The destination of a copy, a fill or a clear.
        COPY_WRITE,
    }
}

/// The last access of a resource a declared access was not ordered after: what
/// `gpu.cut_missing` names beside the access declared (`docs/specs/P2-fenetre-carte-graphique-et-affichage/010-carte-graphique/005-gpu-files-compteurs-coupures-de-sync.md` §3.9), the same for
/// the layer and its boundaries.
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
pub struct LastAccess {
    /// The logical queue of its pass.
    pub queue: QueueRole,
    /// The value its submission signaled; [`LastAccess::PENDING`] for an access of the very
    /// submission being judged, whose value is not known yet (no wait reaches it).
    pub value: u64,
    /// Its stages: of the writer, or the stages read on that queue since it.
    pub stages: StageMask,
    /// Its accesses (none for reads, kept by their stages).
    pub access: AccessMask,
    /// Whether it wrote.
    pub write: bool,
}

impl LastAccess {
    /// Fixed (format): the value of an access of the submission being judged, not signaled yet.
    pub const PENDING: u64 = u64::MAX;
}
