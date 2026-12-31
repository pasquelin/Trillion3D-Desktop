//! The synchronization cuts (§3.9): what the render graph emits at the boundaries of passes,
//! grouped, one write per group. Our stages, accesses and layouts are ours, of the finest model
//! of the three APIs; each realization keeps only what its API knows (Metal ignores the
//! layouts). A group is one `Cuts` command: its count, then each cut, its kind first.

use core::num::NonZeroU32;

use t3dd_base::RawHandle;
pub use t3dd_gpu_words::{AccessMask, PassKinds, StageMask};

use crate::binding::{SamplerId, ViewId};
use crate::memory::kinds::{DeviceObject, DeviceObjectKind};
use crate::model::handles::{BufferId, HeapId, TextureId};
use crate::queue::QueueRole;
use crate::tape::format::{
    CommandWords, CopyKind, EXTENT_AXES, GROUP_AXES, LoadAction, Opcode, READ_BACK_HEAD_WORDS,
    ReadKind, RenderCounts, WordSink,
};
use crate::tape::recorder::PassRecorder;

/// What a command of `opcode` and of words `words` serves and owes
/// (`docs/specs/P2-fenetre-carte-graphique-et-affichage/010-carte-graphique/005-gpu-files-compteurs-coupures-de-sync.md`
/// §3.9): the table of the sorts of every command, the one of the layer, read by the recorder,
/// never copied by a realization. A command serves the sort of the native pass the boundary encodes
/// it in, not the one of its tape: a reading back, a copy, a fill, the copies; a `BeginRender` that
/// clears an attachment, a draw, the render passes; a dispatch, a build, the compute passes. A
/// command that touches nothing serves nothing: a copy, a reading or a fill of no byte or of an
/// extent without texel, a `BeginRender` that clears nothing, a direct draw or dispatch of no
/// element (an indirect one always serves: its count is the card's). A `Cuts` serves nothing and
/// owes the sorts of the `after` of its cuts of stages; every other command owes nothing. Serving
/// nothing is never wrong: the cut owed passes on, at worst a cut too many.
pub(crate) fn command_kinds(opcode: Opcode, mut words: CommandWords<'_>) -> (PassKinds, PassKinds) {
    let touches = |kinds: PassKinds, touches: bool| {
        if touches { kinds } else { PassKinds::NONE }
    };
    let serves = match opcode {
        Opcode::ChunkEnd
        | Opcode::Accesses
        | Opcode::SetPipeline
        | Opcode::PushData
        | Opcode::BeginTiming
        | Opcode::EndTiming
        | Opcode::NextPhase => PassKinds::NONE,
        Opcode::Cuts => {
            let owes = read_cuts(words).fold(PassKinds::NONE, |owes, cut| match cut {
                SyncCut::Stages { after, .. } => owes.with(PassKinds::of_stages(after)),
                _ => owes,
            });
            return (PassKinds::NONE, owes);
        }
        Opcode::BeginRender => {
            let counts = RenderCounts::from_word(words.word());
            let _flags = words.word();
            let clears = (0..counts.attachments())
                .any(|_| matches!(words.attachment(), Some((_, LoadAction::Clear(_), _))));
            touches(PassKinds::RENDER, clears)
        }
        Opcode::Draw => {
            let (vertices, instances) = (words.word(), words.word());
            touches(PassKinds::RENDER, vertices != 0 && instances != 0)
        }
        Opcode::DrawMesh => touches(PassKinds::RENDER, every_word_set(&mut words, GROUP_AXES)),
        Opcode::DrawIndirect | Opcode::DrawOneIndirect | Opcode::DrawMeshIndirect => {
            PassKinds::RENDER
        }
        Opcode::Dispatch => touches(PassKinds::COMPUTE, every_word_set(&mut words, GROUP_AXES)),
        Opcode::DispatchIndirect | Opcode::BuildAccel => PassKinds::COMPUTE,
        Opcode::CopyBuffer | Opcode::FillBuffer => {
            let bytes = words.range().map_or(0, |(_, _, bytes)| bytes);
            touches(PassKinds::COPY, bytes != 0)
        }
        Opcode::CopyTexture => {
            let read = match CopyKind::from_word(words.word()) {
                Some(CopyKind::BufferToTexture) => {
                    words.texels().is_some() && words.region().is_some()
                }
                Some(CopyKind::TextureToBuffer) => {
                    words.region().is_some() && words.texels().is_some()
                }
                Some(CopyKind::TextureToTexture) => {
                    words.region().is_some() && words.region().is_some()
                }
                None => false,
            };
            touches(
                PassKinds::COPY,
                read && every_word_set(&mut words, EXTENT_AXES),
            )
        }
        Opcode::ReadBack => {
            // Its ring, its generation and its case.
            for _ in 0..READ_BACK_CASE_WORDS {
                words.word();
            }
            let reads = match ReadKind::from_word(words.word()) {
                Some(ReadKind::Buffer) => words.range().is_some_and(|(_, _, bytes)| bytes != 0),
                Some(ReadKind::Texture) => {
                    words.region().is_some() && every_word_set(&mut words, EXTENT_AXES)
                }
                None => false,
            };
            touches(PassKinds::COPY, reads)
        }
    };
    (serves, PassKinds::NONE)
}

/// The accesses that read: a resource declared with one of them may be read by a command of its
/// pass, as it may be when it is declared without a write (§3.9, "Ce que l'encodage vérifie en
/// plus"); the same on the reference and on every realization (spec
/// `331-carte-graphique-metal-dessin-et-calcul` point 11).
pub const DECLARED_READS: AccessMask = AccessMask::INDIRECT_READ
    .with(AccessMask::SHADER_READ)
    .with(AccessMask::DEPTH_READ)
    .with(AccessMask::COPY_READ);

/// Fixed (format): the words of a reading back before the kind of its source: its ring, its
/// generation and its case, the words of its head but its kind.
const READ_BACK_CASE_WORDS: u32 = READ_BACK_HEAD_WORDS - 1;

/// Whether the next `axes` words of `words`, a count of groups or an extent, are all not zero;
/// every word read.
fn every_word_set(words: &mut CommandWords<'_>, axes: usize) -> bool {
    (0..axes).fold(true, |every, _| words.word() != 0 && every)
}

/// How the texels of an image are laid out for what reads or writes it.
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
pub enum Layout {
    /// Nothing is kept: the content does not matter.
    Undefined,
    /// Any access, the slowest.
    General,
    /// A colour attachment.
    ColorTarget,
    /// A depth attachment.
    DepthTarget,
    /// Read by shaders.
    ShaderRead,
    /// The source of a copy.
    CopySource,
    /// The destination of a copy.
    CopyDestination,
    /// Presented.
    Present,
}

t3dd_base::define_choice_table!(pub(crate) Layout {
    Undefined,
    General,
    ColorTarget,
    DepthTarget,
    ShaderRead,
    CopySource,
    CopyDestination,
    Present
} read word);

/// Levels and layers of a texture.
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
pub struct SubresourceRange {
    /// The first level.
    pub first_mip: u32,
    /// The levels.
    pub mips: u32,
    /// The first layer.
    pub first_layer: u32,
    /// The layers.
    pub layers: u32,
}

impl SubresourceRange {
    /// The first level and the first layer, alone: the whole of a texture of one level and one
    /// layer, as an output, a target of the swap chain or a texture of the conformance suite.
    pub const FIRST_LEVEL: Self = Self {
        first_mip: 0,
        mips: 1,
        first_layer: 0,
        layers: 1,
    };
}

/// A synchronization cut.
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
pub enum SyncCut {
    /// The writes of the stages `before` are visible to the stages `after`.
    Stages {
        /// The stages waited for.
        before: StageMask,
        /// The stages that wait.
        after: StageMask,
        /// The accesses made visible.
        before_access: AccessMask,
        /// The accesses that see them.
        after_access: AccessMask,
    },
    /// A change of the layout of an image.
    Layout {
        /// The texture.
        texture: TextureId,
        /// Its levels and layers.
        range: SubresourceRange,
        /// Its layout now.
        from: Layout,
        /// Its layout after.
        to: Layout,
    },
    /// A range of a heap goes from one placed resource to another.
    Alias {
        /// The resource that held it, if any.
        before: Option<DeviceObject>,
        /// The resource that holds it now.
        after: DeviceObject,
    },
    /// A resource changes of queue.
    Handoff {
        /// The resource.
        object: DeviceObject,
        /// The queue it leaves.
        from: QueueRole,
        /// The queue it goes to.
        to: QueueRole,
    },
    /// The content of a texture no longer matters.
    Discard {
        /// The texture.
        texture: TextureId,
    },
}

impl SyncCut {
    /// The cut of stages that gives the order this one asks, for a card whose barriers name no
    /// resource: itself, or everything before everything after for a range of a heap that changes
    /// of resource, whose uses before are unknown. `None` for a cut that orders nothing there.
    pub const fn by_stages(self) -> Option<Self> {
        match self {
            Self::Stages { .. } => Some(self),
            Self::Alias { .. } => Some(Self::Stages {
                before: StageMask::ALL,
                after: StageMask::ALL,
                before_access: AccessMask::ALL,
                after_access: AccessMask::ALL,
            }),
            Self::Layout { .. } | Self::Handoff { .. } | Self::Discard { .. } => None,
        }
    }
}

/// The kinds of cut, as their first word, their rank.
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
enum CutKind {
    Stages,
    Layout,
    Alias,
    Handoff,
    Discard,
}

t3dd_base::define_choice_table!(pub(crate) CutKind {
    Stages,
    Layout,
    Alias,
    Handoff,
    Discard
} read word);

/// Fixed (format): where the second field of a packed word of a cut starts.
const SECOND_SHIFT: u32 = 8;
/// Fixed (format): where the third field starts.
const THIRD_SHIFT: u32 = 16;
/// Fixed (format): one packed field.
const FIELD_MASK: u32 = (1 << SECOND_SHIFT) - 1;
/// Fixed (format): the words of a cut of stages: its kind and four masks.
const STAGES_WORDS: u32 = 5;
/// Fixed (format): the words of a cut of layout: its kind, its texture, its four counts of
/// levels and layers, its two layouts packed.
const LAYOUT_WORDS: u32 = 8;
/// Fixed (format): the words of a cut of alias: its kind, the two kinds packed, two handles.
const ALIAS_WORDS: u32 = 6;
/// Fixed (format): the words of a handoff: its kind, the kind and the two queues packed, its
/// handle.
const HANDOFF_WORDS: u32 = 4;
/// Fixed (format): the words of a discard: its kind and its texture.
const DISCARD_WORDS: u32 = 3;

/// The words of a cut, its kind included.
const fn cut_words(cut: &SyncCut) -> u32 {
    match cut {
        SyncCut::Stages { .. } => STAGES_WORDS,
        SyncCut::Layout { .. } => LAYOUT_WORDS,
        SyncCut::Alias { .. } => ALIAS_WORDS,
        SyncCut::Handoff { .. } => HANDOFF_WORDS,
        SyncCut::Discard { .. } => DISCARD_WORDS,
    }
}

/// The kind of `object` as a word, and its handle.
pub(crate) const fn object_word(object: DeviceObject) -> (u32, RawHandle) {
    let (kind, raw) = object.kind_and_raw();
    (kind.word(), raw)
}

/// The object of kind `kind` and handle `raw`.
pub(crate) fn object_of(kind: u32, raw: RawHandle) -> Option<DeviceObject> {
    let kind = DeviceObjectKind::from_word(kind)?;
    Some(match kind {
        DeviceObjectKind::Buffer => DeviceObject::Buffer(BufferId::from_raw(raw)),
        DeviceObjectKind::Texture => DeviceObject::Texture(TextureId::from_raw(raw)),
        DeviceObjectKind::Heap => DeviceObject::Heap(HeapId::from_raw(raw)),
        DeviceObjectKind::View => DeviceObject::View(ViewId::from_raw(raw)),
        DeviceObjectKind::Sampler => DeviceObject::Sampler(SamplerId::from_raw(raw)),
    })
}

/// The handle of the two words `index` and `generation`; `None` for a generation of zero,
/// which no handle has.
pub(crate) fn raw_of(index: u32, generation: u32) -> Option<RawHandle> {
    Some(RawHandle::new(index, NonZeroU32::new(generation)?))
}

/// Writes the words of `cut` into `sink`.
fn write_cut(cut: &SyncCut, sink: &mut impl WordSink) {
    let mut word = |value| sink.word(value);
    match *cut {
        SyncCut::Stages {
            before,
            after,
            before_access,
            after_access,
        } => {
            for value in [
                CutKind::Stages.word(),
                before.0,
                after.0,
                before_access.0,
                after_access.0,
            ] {
                word(value);
            }
        }
        SyncCut::Layout {
            texture,
            range,
            from,
            to,
        } => {
            let raw = texture.raw();
            for value in [
                CutKind::Layout.word(),
                raw.index(),
                raw.generation().get(),
                range.first_mip,
                range.mips,
                range.first_layer,
                range.layers,
                from.word() | to.word() << SECOND_SHIFT,
            ] {
                word(value);
            }
        }
        SyncCut::Alias { before, after } => {
            let (after_kind, after_raw) = object_word(after);
            let (before_kind, before_raw) = before.map_or((FIELD_MASK, after_raw), object_word);
            for value in [
                CutKind::Alias.word(),
                before_kind | after_kind << SECOND_SHIFT,
                before_raw.index(),
                before_raw.generation().get(),
                after_raw.index(),
                after_raw.generation().get(),
            ] {
                word(value);
            }
        }
        SyncCut::Handoff { object, from, to } => {
            let (kind, raw) = object_word(object);
            for value in [
                CutKind::Handoff.word(),
                kind | from.word() << SECOND_SHIFT | to.word() << THIRD_SHIFT,
                raw.index(),
                raw.generation().get(),
            ] {
                word(value);
            }
        }
        SyncCut::Discard { texture } => {
            let raw = texture.raw();
            for value in [CutKind::Discard.word(), raw.index(), raw.generation().get()] {
                word(value);
            }
        }
    }
}

/// The next cut of `words`; `None` for words no cut was written as.
fn read_cut(words: &mut CommandWords<'_>) -> Option<SyncCut> {
    match CutKind::from_word(words.word())? {
        CutKind::Stages => Some(SyncCut::Stages {
            before: StageMask(words.word()),
            after: StageMask(words.word()),
            before_access: AccessMask(words.word()),
            after_access: AccessMask(words.word()),
        }),
        CutKind::Layout => {
            let raw = raw_of(words.word(), words.word());
            let range = SubresourceRange {
                first_mip: words.word(),
                mips: words.word(),
                first_layer: words.word(),
                layers: words.word(),
            };
            let layouts = words.word();
            let layout = |shift: u32| Layout::from_word(layouts >> shift & FIELD_MASK);
            Some(SyncCut::Layout {
                texture: TextureId::from_raw(raw?),
                range,
                from: layout(0)?,
                to: layout(SECOND_SHIFT)?,
            })
        }
        CutKind::Alias => {
            let kinds = words.word();
            let before = raw_of(words.word(), words.word());
            let after = raw_of(words.word(), words.word());
            let before_kind = kinds & FIELD_MASK;
            Some(SyncCut::Alias {
                before: if before_kind == FIELD_MASK {
                    None
                } else {
                    Some(object_of(before_kind, before?)?)
                },
                after: object_of(kinds >> SECOND_SHIFT & FIELD_MASK, after?)?,
            })
        }
        CutKind::Handoff => {
            let packed = words.word();
            let raw = raw_of(words.word(), words.word());
            Some(SyncCut::Handoff {
                object: object_of(packed & FIELD_MASK, raw?)?,
                from: QueueRole::from_word(packed >> SECOND_SHIFT & FIELD_MASK)?,
                to: QueueRole::from_word(packed >> THIRD_SHIFT & FIELD_MASK)?,
            })
        }
        CutKind::Discard => Some(SyncCut::Discard {
            texture: TextureId::from_raw(raw_of(words.word(), words.word())?),
        }),
    }
}

/// The cuts of the words of a `Cuts` command, in their order; it stops at words no cut was
/// written as.
pub fn read_cuts<'w>(mut words: CommandWords<'w>) -> impl Iterator<Item = SyncCut> + 'w {
    let count = words.word();
    (0..count).map_while(move |_| read_cut(&mut words))
}

/// What a draw asks of the render pass it is in, for the cuts recorded before it.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum DrawStart {
    /// The first draw of the pass: the cuts before it were written before the pass.
    First,
    /// Nothing: no cut holds it back, or the order of the rasterizer does.
    Goes,
    /// The pass ends, its cuts are written, and it opens again on what it stored: a cut holds the
    /// draw back from the draws before it.
    Splits,
}

/// What the cuts recorded inside a render pass ask of it (spec
/// `331-carte-graphique-metal-dessin-et-calcul` point 20): the one rule the recorder, which counts
/// ahead, and the encoding of a realization whose card cuts no render pass both follow, command by
/// command. A cut before the first draw orders the whole pass, its clears and its loads included:
/// it is written before the pass. A cut after a draw that holds back the render passes splits the
/// pass, at the next draw alone: the cuts of the exit of a pass never split it. A cut between
/// attachments alone asks nothing: the draws of a pass reach each texel in their order.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct RenderCuts {
    entry: PassKinds,
    splits: u32,
    drawn: bool,
    waits: bool,
    suspends: bool,
}

/// Whether a command draws: a draw of no vertex, of no instance or of no group reaches nothing, so
/// it neither begins the draws of its pass nor waits for a cut, for [`RenderCuts`] as for the border
/// the strict verifier reads.
#[inline]
pub fn draws(opcode: Opcode, words: CommandWords<'_>) -> bool {
    opcode.draws() && command_kinds(opcode, words).0.contains(PassKinds::RENDER)
}

/// Whether a command `opcode` that serves `serves` ends the border of its tape: the cuts before it
/// order the whole pass, those after it do not. The opening of a render pass ends none, even when
/// it clears; a `Cuts` serves nothing.
#[inline]
pub(crate) fn ends_border(opcode: Opcode, serves: PassKinds) -> bool {
    opcode != Opcode::BeginRender && serves != PassKinds::NONE
}

impl SyncCut {
    /// Whether it changes what a texture holds, its layout or its content, whatever it orders.
    pub(crate) const fn changes_texture(&self) -> bool {
        matches!(self, Self::Layout { .. } | Self::Discard { .. })
    }
}

impl RenderCuts {
    /// Fixed (format): the stages that reach the attachments alone, in the order of the draws.
    const ATTACHMENTS: StageMask = StageMask::COLOR_OUTPUT.with(StageMask::DEPTH);

    /// A render pass just opened; `resumes`, it goes on from a tape that may have drawn;
    /// `suspends`, the next tape goes on with it.
    pub const fn opened(resumes: bool, suspends: bool) -> Self {
        Self {
            entry: PassKinds::NONE,
            splits: 0,
            drawn: resumes,
            waits: false,
            suspends,
        }
    }

    /// Notes `cut`, recorded inside the pass.
    pub fn cut(&mut self, cut: &SyncCut) {
        let Some(SyncCut::Stages { before, after, .. }) = cut.by_stages() else {
            return;
        };
        let waited = PassKinds::of_stages(before);
        if waited.is_empty() || !PassKinds::of_stages(after).contains(PassKinds::RENDER) {
            return;
        }
        if !self.drawn {
            self.entry = self.entry.with(waited);
        } else if !(Self::ATTACHMENTS.contains(before) && Self::ATTACHMENTS.contains(after)) {
            self.waits = true;
        }
    }

    /// Notes a draw of the pass: what it asks before it is encoded.
    #[inline]
    pub fn draw(&mut self) -> DrawStart {
        if self.waits {
            self.waits = false;
            self.splits = self.splits.saturating_add(1);
            DrawStart::Splits
        } else if self.drawn {
            DrawStart::Goes
        } else {
            self.drawn = true;
            DrawStart::First
        }
    }

    /// The sorts of pass the whole pass waits for: those of the cuts before its first draw.
    pub const fn entry(&self) -> PassKinds {
        self.entry
    }

    /// Whether a cut waits for a draw of the next tape of the pass: its order is lost, since the
    /// encoding of a tape knows its own commands alone. Each realization says it
    /// ([`crate::SKIPPED_CUT_BEFORE_NEXT_TAPE`]).
    pub const fn left_to_next_tape(&self) -> bool {
        self.suspends && self.waits
    }

    /// Whether the next tape goes on with the pass.
    pub const fn suspends(&self) -> bool {
        self.suspends
    }

    /// The times a draw split the pass.
    pub const fn splits(&self) -> u32 {
        self.splits
    }
}

impl PassRecorder<'_> {
    /// Records `cuts` as those of the exit of the pass, in their order: what the pass leaves its
    /// resources in, its last commands. Said by whoever records them, never read from the commands
    /// before: a pass that does nothing has its exit all the same, and what it leaves is not what
    /// it enters with. No command of the pass comes after.
    pub fn exit_cuts(&mut self, cuts: &[SyncCut]) {
        self.note_exit();
        self.cuts(cuts);
    }

    /// Records `cuts`, in their order: one command per group that fits a chunk. Inside a render
    /// pass: before its first draw, they order the whole pass; after a draw, a cut that holds back
    /// the draws that follow may end the pass and open it again ([`RenderCuts`]), which costs the
    /// store and the load of its targets on a card by tiles.
    pub fn cuts(&mut self, cuts: &[SyncCut]) {
        self.note_cuts(cuts);
        let limit = self.command_words_limit();
        let mut rest = cuts;
        while !rest.is_empty() {
            // The words of the count, then as many cuts as fit the limit, at least one.
            let mut words = 1;
            let mut taken = 0;
            for cut in rest {
                let next = words + cut_words(cut);
                if next > limit && taken > 0 {
                    break;
                }
                words = next;
                taken += 1;
            }
            let (group, after) = rest.split_at(taken);
            rest = after;
            let count = t3dd_base::saturated_u32(group.len());
            self.command(Opcode::Cuts, words, |sink| {
                sink.word(count);
                for cut in group {
                    write_cut(cut, sink);
                }
            });
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use core::sync::atomic::AtomicU32;
    use t3dd_base::test_support::handle_at_generation;

    /// The words written, for a test.
    struct Written(Vec<u32>);

    impl WordSink for Written {
        fn word(&mut self, word: u32) {
            self.0.push(word);
        }
    }

    #[test]
    fn every_cut_reads_back_as_written() {
        let raw = handle_at_generation(77, 4);
        let cuts = [
            SyncCut::Stages {
                before: StageMask::COPY,
                after: StageMask::FRAGMENT,
                before_access: AccessMask::COPY_WRITE,
                after_access: AccessMask::SHADER_READ,
            },
            SyncCut::Layout {
                texture: TextureId::from_raw(raw),
                range: SubresourceRange {
                    first_mip: 1,
                    mips: 2,
                    first_layer: 0,
                    layers: 6,
                },
                from: Layout::CopyDestination,
                to: Layout::ShaderRead,
            },
            SyncCut::Alias {
                before: None,
                after: DeviceObject::Buffer(BufferId::from_raw(raw)),
            },
            SyncCut::Alias {
                before: Some(DeviceObject::Texture(TextureId::from_raw(raw))),
                after: DeviceObject::Buffer(BufferId::from_raw(raw)),
            },
            SyncCut::Handoff {
                object: DeviceObject::Texture(TextureId::from_raw(raw)),
                from: QueueRole::Copy,
                to: QueueRole::Main,
            },
            SyncCut::Discard {
                texture: TextureId::from_raw(raw),
            },
        ];
        let mut written = Written(vec![u32::try_from(cuts.len()).unwrap_or(0)]);
        for cut in &cuts {
            let before = written.0.len();
            write_cut(cut, &mut written);
            assert_eq!(
                written.0.len() - before,
                usize::try_from(cut_words(cut)).unwrap_or(0)
            );
        }
        let words: Vec<AtomicU32> = written.0.into_iter().map(AtomicU32::new).collect();
        let read: Vec<SyncCut> = read_cuts(CommandWords::new(&words)).collect();
        assert_eq!(read, cuts);
    }

    /// `a_cut_splits_a_render_pass_only_before_a_draw_it_holds_back` (spec
    /// `331-carte-graphique-metal-dessin-et-calcul` point 20): the cuts before the first draw are
    /// waited for by the whole pass; after it, a cut splits the pass once, at the next draw, unless
    /// it holds back no render pass, goes between attachments alone, or no draw follows. Fault
    /// seen failing: the cut between attachments taken as the others.
    #[test]
    fn a_cut_splits_a_render_pass_only_before_a_draw_it_holds_back() {
        let cut = |before, after| SyncCut::Stages {
            before,
            after,
            before_access: AccessMask::ALL,
            after_access: AccessMask::ALL,
        };
        let sampled = cut(StageMask::COLOR_OUTPUT, StageMask::FRAGMENT);
        let mut cuts = RenderCuts::opened(false, true);
        cuts.cut(&cut(StageMask::COPY, StageMask::FRAGMENT));
        cuts.cut(&cut(StageMask::COMPUTE, StageMask::COPY));
        assert_eq!(cuts.entry(), PassKinds::COPY);
        assert_eq!(cuts.draw(), DrawStart::First);
        assert_eq!(cuts.draw(), DrawStart::Goes);
        cuts.cut(&cut(StageMask::COLOR_OUTPUT, StageMask::COPY));
        cuts.cut(&cut(StageMask::DEPTH, StageMask::COLOR_OUTPUT));
        assert_eq!(cuts.draw(), DrawStart::Goes);
        cuts.cut(&sampled);
        cuts.cut(&sampled);
        assert_eq!(cuts.draw(), DrawStart::Splits);
        assert_eq!(cuts.draw(), DrawStart::Goes);
        cuts.cut(&sampled);
        assert_eq!((cuts.entry(), cuts.splits()), (PassKinds::COPY, 1));
        // The draw it holds back is in the next tape; a pass that ends here holds none back.
        assert!(cuts.left_to_next_tape());
        // A pass that goes on from another tape may have drawn there.
        let mut resumed = RenderCuts::opened(true, false);
        resumed.cut(&sampled);
        assert!(!resumed.left_to_next_tape());
        assert_eq!(resumed.draw(), DrawStart::Splits);
        // A range of a heap that changes of resource waits for everything before.
        let mut taken = RenderCuts::opened(false, false);
        taken.cut(&SyncCut::Alias {
            before: None,
            after: DeviceObject::Buffer(BufferId::from_raw(RawHandle::new(1, NonZeroU32::MIN))),
        });
        assert_eq!(taken.entry(), PassKinds::ALL);
        assert_eq!(taken.draw(), DrawStart::First);
    }
}
