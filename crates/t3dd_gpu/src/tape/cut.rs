//! The synchronization cuts (§3.9): what the render graph emits at the boundaries of passes,
//! grouped, one write per group. Our stages, accesses and layouts are ours, of the finest model
//! of the three APIs; each realization keeps only what its API knows (Metal ignores the
//! layouts). A group is one `Cuts` command: its count, then each cut, its kind first.

use core::num::NonZeroU32;

use t3dd_base::RawHandle;

use crate::binding::{SamplerId, ViewId};
use crate::memory::kinds::DeviceObject;
use crate::model::handles::{BufferId, HeapId, TextureId};
use crate::queue::QueueRole;
use crate::tape::format::{
    CommandWords, CopyKind, EXTENT_AXES, GROUP_AXES, LoadAction, Opcode, READ_BACK_HEAD_WORDS,
    ReadKind, WordSink,
};
use crate::tape::recorder::PassRecorder;

/// Stages of the pipelines, as a set of bits.
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug, Default)]
pub struct StageMask(pub u32);

impl StageMask {
    /// The reading of the arguments of indirect commands.
    pub const INDIRECT: Self = Self(1);
    /// The vertex and mesh shaders.
    pub const VERTEX: Self = Self(1 << 1);
    /// The fragment shaders.
    pub const FRAGMENT: Self = Self(1 << 2);
    /// The writes of the colour attachments.
    pub const COLOR_OUTPUT: Self = Self(1 << 3);
    /// The tests and writes of the depth attachment.
    pub const DEPTH: Self = Self(1 << 4);
    /// The compute shaders.
    pub const COMPUTE: Self = Self(1 << 5);
    /// The copies, fills and clears.
    pub const COPY: Self = Self(1 << 6);
    /// The builds of acceleration structures.
    pub const ACCEL: Self = Self(1 << 7);
    /// Every stage.
    pub const ALL: Self = Self((1 << 8) - 1);
}

/// The sorts of the native passes the commands of a batch are encoded in, as a set of three bits
/// (`docs/design/gpu.md` §3.9, amendment 29 line 1): what a command serves, what a cut owes to
/// the work that follows it on its native queue.
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug, Default)]
pub struct PassKinds(u8);

impl PassKinds {
    /// No sort.
    pub const NONE: Self = Self(0);
    /// The render passes.
    pub const RENDER: Self = Self(1);
    /// The compute passes, the builds of acceleration structures included.
    pub const COMPUTE: Self = Self(1 << 1);
    /// The passes of copies.
    pub const COPY: Self = Self(1 << 2);
    /// Every sort.
    pub const ALL: Self = Self(Self::RENDER.0 | Self::COMPUTE.0 | Self::COPY.0);
    /// Fixed (structure): the bits of a set, three.
    pub(crate) const BITS: u32 = 3;

    /// Both sets.
    #[must_use]
    #[inline]
    pub const fn with(self, other: Self) -> Self {
        Self(self.0 | other.0)
    }

    /// The sorts of this set that are not in `other`.
    #[must_use]
    #[inline]
    pub(crate) const fn without(self, other: Self) -> Self {
        Self(self.0 & !other.0)
    }

    /// The sorts still owed once work that serves `serves` and owes `owes` follows: those it
    /// serves paid, those it owes added.
    #[must_use]
    #[inline]
    pub(crate) const fn followed_by(self, serves: Self, owes: Self) -> Self {
        self.without(serves).with(owes)
    }

    /// Whether every sort of `other` is in this set.
    #[inline]
    pub const fn contains(self, other: Self) -> bool {
        self.0 & other.0 == other.0
    }

    /// Whether the set holds no sort.
    #[inline]
    pub const fn is_empty(self) -> bool {
        self.0 == 0
    }

    /// Its three bits.
    #[inline]
    pub(crate) const fn bits(self) -> u8 {
        self.0
    }

    /// The set of the three low bits of `bits`.
    #[inline]
    pub(crate) const fn of_bits(bits: u8) -> Self {
        Self(bits & Self::ALL.0)
    }

    /// The sorts that execute the stages of `stages`: the stages of a render pass, the render
    /// passes; compute and the builds, the compute passes; the copies, the passes of copies; the
    /// reading of indirect arguments, the render and the compute passes. The table of the stages,
    /// the one of the layer.
    pub(crate) const fn of_stages(stages: StageMask) -> Self {
        let render = StageMask::VERTEX.0
            | StageMask::FRAGMENT.0
            | StageMask::COLOR_OUTPUT.0
            | StageMask::DEPTH.0
            | StageMask::INDIRECT.0;
        let compute = StageMask::COMPUTE.0 | StageMask::ACCEL.0 | StageMask::INDIRECT.0;
        let mut kinds = Self::NONE;
        if stages.0 & render != 0 {
            kinds = kinds.with(Self::RENDER);
        }
        if stages.0 & compute != 0 {
            kinds = kinds.with(Self::COMPUTE);
        }
        if stages.0 & StageMask::COPY.0 != 0 {
            kinds = kinds.with(Self::COPY);
        }
        kinds
    }
}

/// What a command of `opcode` and of words `words` serves and owes (`docs/design/gpu.md` §3.9,
/// amendment 29 line 1 (a)): the table of the sorts of every command, the one of the layer, read
/// by the recorder, never copied by a realization. A command serves the sort of the native pass
/// the boundary encodes it in, not the one of its tape: a reading back, a copy, a fill, the
/// copies; a `BeginRender` that clears an attachment, a draw, the render passes; a dispatch, a
/// build, the compute passes. A command that touches nothing serves nothing: a copy, a reading or
/// a fill of no byte or of an extent without texel, a `BeginRender` that clears nothing, a direct
/// draw or dispatch of no element (an indirect one always serves: its count is the card's). A
/// `Cuts` serves nothing and owes the sorts of the `after` of its cuts of stages; every other
/// command owes nothing. Serving nothing is never wrong: the cut owed passes on, at worst a cut
/// too many.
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
            let counts = words.word();
            let _flags = words.word();
            let attachments = (counts & u32::from(u16::MAX)) + (counts >> u16::BITS);
            let clears = (0..attachments)
                .any(|_| matches!(words.attachment(), Some((_, LoadAction::Clear(_), _))));
            touches(PassKinds::RENDER, clears)
        }
        Opcode::Draw => {
            let (vertices, instances) = (words.word(), words.word());
            touches(PassKinds::RENDER, vertices != 0 && instances != 0)
        }
        Opcode::DrawMesh => touches(PassKinds::RENDER, every_word_set(&mut words, GROUP_AXES)),
        Opcode::DrawIndirect | Opcode::DrawMeshIndirect => PassKinds::RENDER,
        Opcode::Dispatch => touches(PassKinds::COMPUTE, every_word_set(&mut words, GROUP_AXES)),
        Opcode::DispatchIndirect | Opcode::BuildAccel => PassKinds::COMPUTE,
        Opcode::CopyBuffer | Opcode::FillBuffer => {
            let bytes = words.range().map_or(0, |(_, _, bytes)| bytes);
            touches(PassKinds::COPY, bytes != 0)
        }
        Opcode::CopyTexture => {
            let read = match CopyKind::of(words.word()) {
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
            let reads = match ReadKind::of(words.word()) {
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

/// Fixed (format): the words of a reading back before the kind of its source: its ring, its
/// generation and its case, the words of its head but its kind.
const READ_BACK_CASE_WORDS: u32 = READ_BACK_HEAD_WORDS - 1;

/// Whether the next `axes` words of `words`, a count of groups or an extent, are all not zero;
/// every word read.
fn every_word_set(words: &mut CommandWords<'_>, axes: usize) -> bool {
    (0..axes).fold(true, |every, _| words.word() != 0 && every)
}

/// Accesses to memory, as a set of bits.
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug, Default)]
pub struct AccessMask(pub u32);

impl AccessMask {
    /// The reading of indirect arguments.
    pub const INDIRECT_READ: Self = Self(1);
    /// A read by a shader.
    pub const SHADER_READ: Self = Self(1 << 1);
    /// A write by a shader.
    pub const SHADER_WRITE: Self = Self(1 << 2);
    /// A write of a colour attachment.
    pub const COLOR_WRITE: Self = Self(1 << 3);
    /// A read of the depth attachment.
    pub const DEPTH_READ: Self = Self(1 << 4);
    /// A write of the depth attachment.
    pub const DEPTH_WRITE: Self = Self(1 << 5);
    /// The source of a copy.
    pub const COPY_READ: Self = Self(1 << 6);
    /// The destination of a copy, a fill or a clear.
    pub const COPY_WRITE: Self = Self(1 << 7);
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

impl Layout {
    /// Fixed (format): every layout, in the order of its value.
    const ALL: [Layout; 8] = [
        Self::Undefined,
        Self::General,
        Self::ColorTarget,
        Self::DepthTarget,
        Self::ShaderRead,
        Self::CopySource,
        Self::CopyDestination,
        Self::Present,
    ];
}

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

/// The kinds of cut, as their first word.
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
#[repr(u8)]
enum CutKind {
    Stages,
    Layout,
    Alias,
    Handoff,
    Discard,
}

impl CutKind {
    /// Fixed (format): every kind, in the order of its value.
    const ALL: [CutKind; 5] = [
        Self::Stages,
        Self::Layout,
        Self::Alias,
        Self::Handoff,
        Self::Discard,
    ];

    /// The kind its word says.
    fn of(word: u32) -> Option<Self> {
        Self::ALL.get(usize::try_from(word).ok()?).copied()
    }
}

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

/// The kinds of object a cut names, as their packed field says them.
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
#[repr(u8)]
enum ObjectKind {
    Buffer,
    Texture,
    Heap,
    View,
    Sampler,
}

impl ObjectKind {
    /// Fixed (format): every kind, in the order of its value.
    const ALL: [ObjectKind; 5] = [
        Self::Buffer,
        Self::Texture,
        Self::Heap,
        Self::View,
        Self::Sampler,
    ];
}

/// The kind of `object` as a word, and its handle.
pub(crate) const fn object_word(object: DeviceObject) -> (u32, RawHandle) {
    let (kind, raw) = match object {
        DeviceObject::Buffer(id) => (ObjectKind::Buffer, id.raw()),
        DeviceObject::Texture(id) => (ObjectKind::Texture, id.raw()),
        DeviceObject::Heap(id) => (ObjectKind::Heap, id.raw()),
        DeviceObject::View(id) => (ObjectKind::View, id.raw()),
        DeviceObject::Sampler(id) => (ObjectKind::Sampler, id.raw()),
    };
    (kind as u32, raw)
}

/// The object of kind `kind` and handle `raw`.
pub(crate) fn object_of(kind: u32, raw: RawHandle) -> Option<DeviceObject> {
    let kind = ObjectKind::ALL.get(usize::try_from(kind).ok()?).copied()?;
    Some(match kind {
        ObjectKind::Buffer => DeviceObject::Buffer(BufferId::from_raw(raw)),
        ObjectKind::Texture => DeviceObject::Texture(TextureId::from_raw(raw)),
        ObjectKind::Heap => DeviceObject::Heap(HeapId::from_raw(raw)),
        ObjectKind::View => DeviceObject::View(ViewId::from_raw(raw)),
        ObjectKind::Sampler => DeviceObject::Sampler(SamplerId::from_raw(raw)),
    })
}

/// The handle of the two words `index` and `generation`; `None` for a generation of zero,
/// which no handle has.
pub(crate) fn raw_of(index: u32, generation: u32) -> Option<RawHandle> {
    Some(RawHandle::new(index, NonZeroU32::new(generation)?))
}

/// The queue of rank `rank`.
fn queue_of(rank: u32) -> Option<QueueRole> {
    QueueRole::ALL.get(usize::try_from(rank).ok()?).copied()
}

/// The queue `role` as a word.
fn queue_word(role: QueueRole) -> u32 {
    u32::try_from(role.rank()).unwrap_or(u32::MAX)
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
                CutKind::Stages as u32,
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
                CutKind::Layout as u32,
                raw.index(),
                raw.generation().get(),
                range.first_mip,
                range.mips,
                range.first_layer,
                range.layers,
                from as u32 | (to as u32) << SECOND_SHIFT,
            ] {
                word(value);
            }
        }
        SyncCut::Alias { before, after } => {
            let (after_kind, after_raw) = object_word(after);
            let (before_kind, before_raw) = before.map_or((FIELD_MASK, after_raw), object_word);
            for value in [
                CutKind::Alias as u32,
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
                CutKind::Handoff as u32,
                kind | queue_word(from) << SECOND_SHIFT | queue_word(to) << THIRD_SHIFT,
                raw.index(),
                raw.generation().get(),
            ] {
                word(value);
            }
        }
        SyncCut::Discard { texture } => {
            let raw = texture.raw();
            for value in [CutKind::Discard as u32, raw.index(), raw.generation().get()] {
                word(value);
            }
        }
    }
}

/// The next cut of `words`; `None` for words no cut was written as.
fn read_cut(words: &mut CommandWords<'_>) -> Option<SyncCut> {
    match CutKind::of(words.word())? {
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
            let layout = |shift: u32| {
                Layout::ALL
                    .get(usize::try_from(layouts >> shift & FIELD_MASK).ok()?)
                    .copied()
            };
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
                from: queue_of(packed >> SECOND_SHIFT & FIELD_MASK)?,
                to: queue_of(packed >> THIRD_SHIFT & FIELD_MASK)?,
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

impl PassRecorder<'_> {
    /// Records `cuts`, in their order: one command per group that fits a chunk.
    pub fn cuts(&mut self, cuts: &[SyncCut]) {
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
            let count = u32::try_from(group.len()).unwrap_or(u32::MAX);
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

    /// The words written, for a test.
    struct Written(Vec<u32>);

    impl WordSink for Written {
        fn word(&mut self, word: u32) {
            self.0.push(word);
        }
    }

    #[test]
    fn every_cut_reads_back_as_written() {
        let raw = RawHandle::new(77, NonZeroU32::MIN.saturating_add(3));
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
}
