//! The recorder of a pass and the tape it gives (§3.10). A `PassRecorder` belongs to one task;
//! it touches only its tape and its slices of the upload ring: nothing it records changes a
//! shared state, so every pass records in parallel. The checks it makes are always on and cost
//! a few comparisons of integers per command: a count of words within the bounds of a chunk,
//! pushed data that fits the block.
//!
//! **An empty reservoir.** When the recorder finds no free chunk, its tape is refused: the next
//! commands are not written, only counted (the methods of recording have no `Result`, so that
//! the hot path pays no test per call on the caller's side), and `finish` gives
//! `gpu.tape_full` with the commands lost instead of a tape: a pass is never submitted half.
//! The reservoir never grows while an image records. One exception: `send_ranges`, which
//! takes the room of each copy before its span; without a free chunk it gives
//! `gpu.tape_full` without refusing the tape, and its copies already written stay. After that
//! refusal, the caller records nothing more in the pass and closes it (`finish`): otherwise a
//! command that asks a chunk refuses the tape, and the spans already sent are lost.
//!
//! **A tape** holds the chunks it was written in, shared with its device's reservoir: thrown
//! away, it gives them back; it knows its words, the cost of its encoding, without an
//! estimate. A recorder dropped before `finish` gives its chunks back too.

use core::sync::atomic::{AtomicBool, AtomicU32, Ordering};
use std::sync::Arc;

use crate::device::{GpuDevice, TexelsStaging};
use crate::memory::kinds::DeviceObject;
use crate::memory::kinds::TextureFormat;
use crate::memory::range_buffer::RangeBuffer;
use crate::memory::upload_bytes::UploadBytes;
use crate::memory::upload_ring::{
    IMAGE_OFF_MAIN, Lease, NO_REGION, OFF_MAIN_UPLOAD, OPEN, UploadSpan,
};
use crate::model::error::GpuError;
use crate::model::handles::{BufferId, PipelineId, TextureId};
use crate::queue::QueueRole;
use crate::readback::{ReadSource, ReadTicket, ReadbackRing};
use crate::retire::widen;
use crate::settings::tape::WORD_BYTES;
use crate::settings::timing::TimingScopes;
use crate::tape::chunk_pool::ChunkPool;
use crate::tape::cut::{
    AccessMask, PassKinds, RenderCuts, StageMask, SyncCut, command_kinds, draws, ends_border,
    object_of, object_word, raw_of,
};
use crate::tape::format::{
    ATTACHMENT_WORDS, AccelBuild, BufferCopy, BufferRange, BufferRef, BufferTexels, CommandWords,
    DrawArgs, EXTENT_AXES, GROUP_AXES, HandleWord, INDIRECT_WORDS, IndirectBatch,
    MAX_COMMAND_WORDS, Opcode, RANGE_WORDS, READ_BACK_HEAD_WORDS, READ_TEXTURE_WORDS, REGION_WORDS,
    ReadKind, RenderCounts, RenderPassDesc, TEXELS_WORDS, TextureCopy, TextureRegion, TimingLabel,
    WIDE_WORDS, WordSink, accel_word, header, pipeline_word, read_header,
};
use crate::timing::TimestampMark;

/// The kinds of pass a tape records.
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
pub enum PassKind {
    /// A render pass: draws into its attachments.
    Render,
    /// A compute pass.
    Compute,
    /// A pass of copies.
    Copy,
}

/// What a tape says of its pass: the queue it is submitted on, the region of the upload ring
/// its uploads take from, its name for the reports, and the resources it declares.
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
pub struct PassHeader<'a> {
    /// The name of the pass, as the render graph numbers it: what a report of a skipped
    /// command or a fault names.
    pub pass: u32,
    /// The logical queue the tape is submitted on.
    pub queue: QueueRole,
    /// The region of the upload ring the pass uploads into.
    pub region: PassRegion,
    /// The resources the pass declares and how it uses them (§3.9): written at the head of
    /// its tape when the pass opens, read back by `CommandTape::accesses`.
    pub accesses: &'a [DeclaredAccess],
}

impl PassHeader<'_> {
    /// The pass `pass` on the main queue, its uploads in `region`, declaring no resource: the
    /// header of a pass that needs no barrier of its own.
    pub const fn main(pass: u32, region: PassRegion) -> Self {
        Self::on(pass, QueueRole::Main, region)
    }

    /// The pass `pass` on the queue `queue`, its uploads in `region`, declaring no resource.
    pub const fn on(pass: u32, queue: QueueRole, region: PassRegion) -> Self {
        Self {
            pass,
            queue,
            region,
            accesses: &[],
        }
    }
}

/// A resource a pass declares and how it uses it (§3.9): the stages that touch it, the
/// accesses they make, and whether one of them writes it.
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
pub struct DeclaredAccess {
    /// The resource: a buffer or a texture.
    pub resource: DeviceObject,
    /// The stages that touch it.
    pub stages: StageMask,
    /// The accesses they make.
    pub accesses: AccessMask,
    /// Whether the pass writes it; otherwise it only reads it.
    pub writes: bool,
}

impl DeclaredAccess {
    /// Its words in a tape: the kind and the handle of its resource, its stages, its accesses
    /// and whether it writes.
    fn write(&self, sink: &mut ChunkSink<'_>) {
        let (kind, raw) = object_word(self.resource);
        for word in [
            kind,
            raw.index(),
            raw.generation().get(),
            self.stages.0,
            self.accesses.0,
            u32::from(self.writes),
        ] {
            sink.word(word);
        }
    }

    /// The access the words of `words` hold, read in the order `write` wrote them.
    fn read(words: &mut CommandWords<'_>) -> Option<Self> {
        let kind = words.word();
        let (index, generation) = (words.word(), words.word());
        let resource = object_of(kind, raw_of(index, generation)?)?;
        Some(Self {
            resource,
            stages: StageMask(words.word()),
            accesses: AccessMask(words.word()),
            writes: words.word() != 0,
        })
    }
}

/// The region of the upload ring a pass uploads into, and the word an upload expects it in:
/// the region of an image, open; a background region, leased under the number of its lease;
/// or no region at all. The recorder keeps it on its own line of cache, so that an upload
/// compares the word of the region to it with the same load and the same comparison for every
/// kind of region.
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
pub struct PassRegion {
    index: u32,
    expected: u64,
}

impl PassRegion {
    /// The region `region` of an image, expected open.
    pub const fn image(region: u32) -> Self {
        Self {
            index: region,
            expected: OPEN as u64,
        }
    }

    /// The background region `region` of a lease, expected in `word`: leased, under the number
    /// of the lease.
    pub(crate) const fn leased(region: u32, word: u64) -> Self {
        Self {
            index: region,
            expected: word,
        }
    }

    /// No region: a pass that uploads nothing. Its index lies outside every ring, so the
    /// bounds check of an upload refuses it (`gpu.usage_mismatch`), and its tape is refused at
    /// `finish` when a command names the upload ring: a range another pass took.
    pub const fn without() -> Self {
        Self {
            index: u32::MAX,
            expected: NO_REGION as u64,
        }
    }

    /// The index of its region; outside every ring for a pass without one. The encoding of pushed data
    /// takes its slice there for a tape of a lease, and in the region of the image that encodes it for
    /// a tape of an image (spec `331-carte-graphique-metal-dessin-et-calcul` point 9).
    pub const fn index(self) -> u32 {
        self.index
    }

    /// The word an upload expects its region in: open for an image, leased under the number of
    /// its lease for the background, a state no region is ever in for a pass without one.
    pub(crate) const fn expected(self) -> u64 {
        self.expected
    }

    /// The region of an image named by a pass of a native queue other than the main one: it
    /// expects what a pass without a region expects, so its upload is refused, and its tape is
    /// refused at `finish` when a command names the upload ring. Only the list of the image on
    /// the main queue reads the region of the image, which is sealed on that queue alone.
    const fn image_off_main() -> Self {
        Self {
            index: IMAGE_OFF_MAIN,
            expected: NO_REGION as u64,
        }
    }

    /// Whether it is the region of an image.
    pub(crate) const fn is_image(self) -> bool {
        self.expected == OPEN as u64
    }

    /// Whether it is the region of an image named off the main queue.
    const fn is_image_off_main(self) -> bool {
        self.index == IMAGE_OFF_MAIN && self.expected == NO_REGION as u64
    }

    /// Whether its pass reads no region: said so, or an image named off the main queue. Nothing
    /// would hold back the region its tape read.
    pub(crate) const fn is_none(self) -> bool {
        self.expected == NO_REGION as u64
    }

    /// Whether its pass belongs to an image: the region of an image, on the main queue or off
    /// it.
    pub(crate) const fn names_image(self) -> bool {
        self.is_image() || self.is_image_off_main()
    }

    /// The lease of a background region it names, if any: its region and its number.
    pub(crate) fn lease(self) -> Option<Lease> {
        Lease::of_word(self.index, self.expected)
    }
}

/// The region a pass of `header` on `device` keeps: the one of its header, but the region of an
/// image on a native queue other than the main one, which becomes the region of an image off the
/// main queue (a role folded on the main native queue is the main queue). Two loads of the
/// table of the queues and a comparison, at the opening of a pass.
fn region_of(device: &GpuDevice, header: &PassHeader<'_>) -> PassRegion {
    let queues = device.queues();
    if header.region.is_image() && queues.native(header.queue) != queues.native(QueueRole::Main) {
        PassRegion::image_off_main()
    } else {
        header.region
    }
}

/// Fixed (format): the fewest words left at the end of a chunk: its link word.
const LINK_WORDS: u32 = 1;
/// Fixed (format): the words that open a render pass before its attachments: their counts,
/// and whether the pass resumes or suspends.
const BEGIN_RENDER_WORDS: u32 = 2;
/// Fixed (format): the words of a draw: its four counts.
const DRAW_WORDS: u32 = 4;
/// Fixed (format): the words of a count of groups.
const GROUP_WORDS: u32 = t3dd_base::exact_u32_of_usize(GROUP_AXES);
/// Fixed (format): the words of an extent copied.
const EXTENT_WORDS: u32 = t3dd_base::exact_u32_of_usize(EXTENT_AXES);
/// Fixed (format): the words of a build of an acceleration structure: its handle, its two
/// ranges, whether it updates.
const BUILD_ACCEL_WORDS: u32 = HandleWord::WORDS + 2 * RANGE_WORDS + 1;
/// Fixed (format): the bytes of a word of a tape, as a length of bytes.
const WORD_LEN: usize = WORD_BYTES as usize;
/// Fixed (format): the words of a copy between two buffers: its source range, its target and
/// the offset in the target.
const COPY_BUFFER_WORDS: u32 = RANGE_WORDS + HandleWord::WORDS + WIDE_WORDS;
/// Fixed (format): the words of a declared access: the kind of its resource, its handle, its
/// stages, its accesses and whether it writes.
const ACCESS_WORDS: u32 = 6;

/// Hands `word` the words of `bytes` pushed to the shaders, each read little-endian: the full
/// words as they are, then a last word short of bytes, if any, filled with zeros.
fn pushed_words(bytes: &[u8], mut word: impl FnMut(u32)) {
    let (full, rest) = bytes.as_chunks::<WORD_LEN>();
    for &full in full {
        word(u32::from_le_bytes(full));
    }
    if !rest.is_empty() {
        let mut packed = [0_u8; WORD_LEN];
        packed[..rest.len()].copy_from_slice(rest);
        word(u32::from_le_bytes(packed));
    }
}

/// The tape being written: its chunks, where it is, and what it counted.
#[derive(Debug)]
struct Writing<'d> {
    first: u32,
    current: u32,
    /// The words of the current chunk, read once at its taking: nothing per word.
    words: &'d [AtomicU32],
    /// The next word of the current chunk.
    at: u32,
}

impl<'d> Writing<'d> {
    /// Makes the current chunk hold a command of `words` words after its header: when it does
    /// not, the next chunk is taken from `pool`, linked, and the rest of this one marked
    /// ended. `false`, nothing changed, when no chunk is free.
    #[inline]
    fn make_room(&mut self, pool: &'d ChunkPool, words: u32) -> bool {
        let room = pool.chunk_words() - LINK_WORDS;
        if self.at + 1 + words <= room {
            return true;
        }
        let Some(next) = pool.take() else {
            return false;
        };
        if let Some(cell) = (self.at < room)
            .then(|| self.words.get(widen(self.at)))
            .flatten()
        {
            // Relaxed: see the module of the reservoir.
            cell.store(header(Opcode::ChunkEnd, 0), Ordering::Relaxed);
        }
        pool.set_link(self.current, next);
        self.current = next;
        self.words = pool.chunk(next);
        self.at = 0;
        true
    }
}

/// Records one pass into a tape of its device's chunks.
#[derive(Debug)]
pub struct PassRecorder<'d> {
    device: &'d GpuDevice,
    pool: &'d Arc<ChunkPool>,
    /// `None` once refused, or once the tape is handed out.
    writing: Option<Writing<'d>>,
    /// The first chunk taken, kept to give back when the tape is refused.
    refused_first: Option<u32>,
    words: u64,
    commands: u32,
    dropped: u32,
    /// Its pass, its declared accesses in its tape.
    header: PassHeader<'static>,
    kind: PassKind,
    writes_readback: bool,
    /// Whether a range of timing was begun.
    timed: bool,
    names_upload_ring: bool,
    /// What its pushed data take of the upload ring at the encoding, each block on the step of a slice.
    pushed_bytes: u32,
    /// The sorts its commands serve, and the sorts of the cuts no command of their sort follows yet
    /// (§3.9,
    /// `docs/specs/P2-fenetre-carte-graphique-et-affichage/010-carte-graphique/005-gpu-files-compteurs-coupures-de-sync.md`).
    serves: PassKinds,
    owes: PassKinds,
    /// What the cuts recorded inside its render pass ask of it; nothing in another pass.
    cuts_inside: RenderCuts,
    /// Whether it goes on with the pass of the tape before it.
    continues: bool,
    /// Whether a command that ends its border was recorded (`cut::ends_border`), or it goes on with
    /// a pass, whose border is in another tape.
    past_border: bool,
    /// The cuts recorded since that change what a texture holds.
    changes: u32,
    /// The commands recorded before the cuts of its exit (`exit_cuts`), once those are recorded.
    exit_at: Option<u32>,
    /// `gpu.timing.scopes` read once when the pass began: the same for all its ranges.
    timing: TimingScopes,
    /// The ranges of timing open in the tape, recorded or not.
    timing_depth: u32,
    /// Where it stands of the cuts that part the ranges of timing of its render pass.
    parting: Parting,
}

/// Where a render pass stands of the cuts that part its ranges of timing
/// (`gpu.timing.split_passes`): one is due before a draw that follows a draw and a mark of timing,
/// both of the same tape, a tape that resumes its pass following the draws of the tape before.
/// Never after the last draw: no cut is left to the next tape.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
enum Parting {
    /// The setting is off, or the pass draws nothing: no range is parted.
    Off,
    /// No draw in the pass yet: the marks before the first are written before the pass.
    Undrawn,
    /// It drew, or resumes a pass another tape may have drawn in, and no mark came since.
    Drawn,
    /// It drew, then a mark came: the next draw is parted from those before.
    Due,
}

/// Fixed (structure): the cut that parts the draws of two ranges of timing: what a pass drew made
/// ready for the draws that follow, which ends the encoder of a card that dates nothing inside.
const PARTING_CUT: SyncCut = SyncCut::Stages {
    before: StageMask::COLOR_OUTPUT.with(StageMask::DEPTH),
    after: StageMask::FRAGMENT,
    before_access: AccessMask::COLOR_WRITE.with(AccessMask::DEPTH_WRITE),
    after_access: AccessMask::SHADER_READ,
};

/// The words of a command being written into a chunk.
pub(crate) struct ChunkSink<'p> {
    words: &'p [AtomicU32],
    at: u32,
    /// Whether the command names the buffer of the upload ring.
    names_upload_ring: bool,
}

impl WordSink for ChunkSink<'_> {
    #[inline]
    fn word(&mut self, word: u32) {
        if let Some(cell) = self.words.get(widen(self.at)) {
            // Relaxed: see the module of the reservoir.
            cell.store(word, Ordering::Relaxed);
        }
        self.at += 1;
    }

    /// Writes a handle, and notes the upload ring: the one point every handle of a buffer goes
    /// through, a range of `upload` and a `BufferRef::Upload` written by hand alike.
    #[inline]
    fn handle(&mut self, handle: HandleWord) {
        self.names_upload_ring |= handle == HandleWord::UPLOAD;
        let [first, second] = handle.words();
        self.word(first);
        self.word(second);
    }
}

impl<'d> PassRecorder<'d> {
    /// A recorder of a pass of `kind` on `device`, its first chunk taken, the declared accesses
    /// of `header` written at the head of its tape; refused from the start when the reservoir
    /// is empty.
    ///
    /// # Errors
    ///
    /// `gpu.tape_full` when the declared accesses take more words than a command may (a chunk
    /// less its header and its link): nothing is kept, the chunk given back.
    fn new(
        device: &'d GpuDevice,
        header: &PassHeader<'_>,
        kind: PassKind,
    ) -> Result<Self, GpuError> {
        let pool = &device.tapes.pool;
        let timing = device.recorded_timing();
        let first = pool.take();
        if first.is_none() {
            // The reservoir grows at the next service point: it is asked.
            device.objects.ask_service();
        }
        let mut recorder = Self {
            device,
            pool,
            writing: first.map(|first| Writing {
                first,
                current: first,
                words: pool.chunk(first),
                at: 0,
            }),
            refused_first: None,
            words: 0,
            commands: 0,
            dropped: u32::from(first.is_none()),
            header: PassHeader {
                accesses: &[],
                region: region_of(device, header),
                ..*header
            },
            kind,
            writes_readback: false,
            timed: false,
            names_upload_ring: false,
            pushed_bytes: 0,
            serves: PassKinds::NONE,
            owes: PassKinds::NONE,
            cuts_inside: RenderCuts::opened(false, false),
            continues: false,
            past_border: false,
            changes: 0,
            exit_at: None,
            timing: timing.scopes,
            timing_depth: 0,
            parting: if kind == PassKind::Render && timing.split_passes {
                Parting::Undrawn
            } else {
                Parting::Off
            },
        };
        recorder.write_accesses(header.accesses)?;
        Ok(recorder)
    }

    /// Writes `accesses` at the head of the tape, in its first chunk, not counted as a command;
    /// nothing for an empty list.
    ///
    /// # Errors
    ///
    /// `gpu.tape_full` past the words of a command. The bound of `gpu.validate.declared_per_pass`
    /// is not tested here: the declaration is recorded whole, and each realization skips and
    /// counts at its encoding a pass past it (spec `331-carte-graphique-metal-dessin-et-calcul`
    /// point 10).
    fn write_accesses(&mut self, accesses: &[DeclaredAccess]) -> Result<(), GpuError> {
        if accesses.is_empty() {
            return Ok(());
        }
        let words = t3dd_base::saturated_u32(accesses.len()).saturating_mul(ACCESS_WORDS);
        if words > self.command_words_limit() {
            return Err(GpuError::TapeFull {
                dropped: 1,
                chunks: self.pool.chunks(),
            });
        }
        // A recorder refused from the start writes nothing: its `finish` says it.
        let Some(writing) = self.writing.as_mut() else {
            return Ok(());
        };
        // The first chunk is empty and holds a command: no other chunk is taken.
        let mut sink = ChunkSink {
            words: writing.words,
            at: writing.at,
            names_upload_ring: false,
        };
        sink.word(header(Opcode::Accesses, words));
        for access in accesses {
            access.write(&mut sink);
        }
        writing.at = sink.at;
        self.words += u64::from(1 + words);
        Ok(())
    }

    /// Its pass; its declared accesses are in its tape (`CommandTape::accesses`).
    pub fn header(&self) -> &PassHeader<'static> {
        &self.header
    }

    /// Writes one command of `opcode` and `words` words, those `write` gives, at the end of
    /// the tape; a refused tape counts it instead. A command longer than a chunk refuses the
    /// tape too, as a reservoir empty does, without asking it to grow: a recorder never writes
    /// one, and a pass is never submitted without one of its commands.
    #[inline]
    pub(crate) fn command(
        &mut self,
        opcode: Opcode,
        words: u32,
        write: impl FnOnce(&mut ChunkSink<'_>),
    ) {
        let pool: &'d ChunkPool = self.pool;
        let room = pool.chunk_words() - LINK_WORDS;
        let Some(writing) = self.writing.as_mut() else {
            self.dropped = self.dropped.saturating_add(1);
            return;
        };
        if words >= room || words > MAX_COMMAND_WORDS {
            let first = writing.first;
            self.end_refused(first);
            return;
        }
        if !writing.make_room(pool, words) {
            let first = writing.first;
            self.refuse(first);
            return;
        }
        let mut sink = ChunkSink {
            words: writing.words,
            at: writing.at,
            names_upload_ring: false,
        };
        sink.word(header(opcode, words));
        write(&mut sink);
        // The sorts of the command, read in its words, from the table of the layer: a cut is
        // served by the first command of each sort of its `after`.
        let written = writing
            .words
            .get(widen(writing.at) + 1..widen(sink.at))
            .unwrap_or(&[]);
        let (serves, owes) = command_kinds(opcode, CommandWords::new(written));
        self.owes = self.owes.followed_by(serves, owes);
        self.serves = self.serves.with(serves);
        self.past_border |= ends_border(opcode, serves);
        // The rule of `cut::draws`, its sorts already read. `opcode` is a constant of each recorder:
        // the test costs nothing once compiled.
        if opcode.draws() && serves.contains(PassKinds::RENDER) {
            self.cuts_inside.draw();
        }
        writing.at = sink.at;
        self.names_upload_ring |= sink.names_upload_ring;
        self.words += u64::from(1 + words);
        self.commands += 1;
    }

    /// Says that this tape goes on with the pass of the tape before it: a long pass shared among
    /// several tapes, each on a part of its own. The whole pass is judged once, against the cuts
    /// of its first tape; nothing orders two tapes of one pass, which must not depend on each
    /// other.
    pub fn continues_pass(&mut self) {
        self.continues = true;
        self.past_border = true;
    }

    /// Notes `cuts`: for its render pass, if it is one, and those past its border that change what
    /// a texture holds.
    pub(crate) fn note_cuts(&mut self, cuts: &[SyncCut]) {
        if self.past_border {
            let changes = cuts.iter().filter(|cut| cut.changes_texture()).count();
            self.changes = self
                .changes
                .saturating_add(t3dd_base::saturated_u32(changes));
        }
        if self.kind == PassKind::Render {
            for cut in cuts {
                self.cuts_inside.cut(cut);
            }
        }
    }

    /// Notes that what is recorded from now on is the exit of the pass: past its border, whether a
    /// command of it did anything or not.
    pub(crate) fn note_exit(&mut self) {
        self.past_border = true;
        self.exit_at.get_or_insert(self.commands);
    }

    /// The tape that starts at `first` is refused for the reservoir empty: refused as
    /// `end_refused` says, and the reservoir asked to grow.
    #[cold]
    fn refuse(&mut self, first: u32) {
        self.end_refused(first);
        // The reservoir grows at the next service point: it is asked.
        self.device.objects.ask_service();
    }

    /// The tape that starts at `first` is refused: the command refused counted, the chunks
    /// already written kept to give back at the end.
    #[cold]
    fn end_refused(&mut self, first: u32) {
        self.writing = None;
        self.refused_first = Some(first);
        self.dropped = self.dropped.saturating_add(1);
    }

    /// Before a draw of the pass: the cut due between two ranges of timing, if any. `draws`: whether
    /// the draw reaches anything; a draw of nothing waits for no cut.
    #[inline]
    fn part_ranges(&mut self, draws: bool) {
        if self.parting != Parting::Off && draws {
            self.part_ranges_now();
        }
    }

    /// [`Self::part_ranges`], `gpu.timing.split_passes` on.
    #[cold]
    fn part_ranges_now(&mut self) {
        if core::mem::replace(&mut self.parting, Parting::Drawn) == Parting::Due {
            self.cuts(&[PARTING_CUT]);
        }
    }

    /// Notes a mark of timing recorded: the next draw is of another range than the draws before.
    fn note_mark(&mut self) {
        if self.parting == Parting::Drawn {
            self.parting = Parting::Due;
        }
    }

    /// Opens the render pass `pass`: its attachments and their actions.
    fn begin_pass(&mut self, pass: &RenderPassDesc<'_>) {
        self.cuts_inside = RenderCuts::opened(pass.resumes, pass.suspends);
        if pass.resumes && self.parting == Parting::Undrawn {
            // A card may go on in one pass from the tape before: a range of this tape would have no
            // time of its own without a cut.
            self.parting = Parting::Drawn;
        }
        let colors = t3dd_base::saturated_u32(pass.colors.len());
        let depth = u32::from(pass.depth.is_some());
        // Counted whole: a pass of more attachments than one command holds is refused for its
        // words, before its counts are packed in their halves.
        let words =
            BEGIN_RENDER_WORDS + (colors.saturating_add(depth)).saturating_mul(ATTACHMENT_WORDS);
        self.command(Opcode::BeginRender, words, |sink| {
            sink.word(RenderCounts::of(colors, depth).word());
            sink.word(u32::from(pass.resumes) | u32::from(pass.suspends) << 1);
            for color in pass.colors {
                sink.attachment(&color.target, color.load, color.store);
            }
            if let Some(depth) = &pass.depth {
                sink.attachment(&depth.target, depth.load, depth.store);
            }
        });
    }

    /// The most words a command carries after its header on this device: a chunk less its
    /// header and its link.
    pub(crate) fn command_words_limit(&self) -> u32 {
        (self.pool.chunk_words() - LINK_WORDS - 1).min(MAX_COMMAND_WORDS)
    }

    /// Binds `pipeline`: one acquire load of its state, nothing waits (§3.14).
    ///
    /// # Errors
    ///
    /// `gpu.pipeline_not_ready` while its creation runs or after it failed, `gpu.stale_handle` for
    /// a handle no pipeline of the device holds: nothing is recorded; the caller skips the draw or
    /// binds a fallback.
    pub fn set_pipeline(&mut self, pipeline: PipelineId) -> Result<(), GpuError> {
        self.device.check_pipeline_ready(pipeline)?;
        self.command(Opcode::SetPipeline, HandleWord::WORDS, |sink| {
            sink.handle(pipeline_word(pipeline));
        });
        Ok(())
    }

    /// Pushes `bytes` to the shaders, at most `gpu.push_data_bytes`.
    ///
    /// # Errors
    ///
    /// `gpu.out_of_bounds` for more bytes than a block holds; `gpu.usage_mismatch` for a pass of an
    /// image on a native queue other than the main one, as an upload is: the block goes through the
    /// region of the image, which the main queue alone reads. Nothing is recorded.
    pub fn push_data(&mut self, bytes: &[u8]) -> Result<(), GpuError> {
        if self.header.region.is_image_off_main() {
            return Err(GpuError::UsageMismatch {
                what: OFF_MAIN_UPLOAD,
            });
        }
        let words = t3dd_base::saturated_u32(bytes.len().div_ceil(WORD_LEN));
        if words > self.device.tapes.push_words {
            return Err(GpuError::OutOfBounds {
                what: t3dd_base::joined_text!(
                    "a block of pushed data, set by ",
                    crate::GpuPushSettings::PUSH_DATA_BYTES_NAME
                ),
            });
        }
        let length = t3dd_base::saturated_u32(bytes.len());
        let taken = u64::from(length).next_multiple_of(self.device.upload_align().max(1));
        self.pushed_bytes = self
            .pushed_bytes
            .saturating_add(t3dd_base::saturated_u32_of(taken));
        self.command(Opcode::PushData, 1 + words, |sink| {
            sink.word(length);
            pushed_words(bytes, |word| sink.word(word));
        });
        Ok(())
    }

    /// Takes exactly `bytes` of the upload ring, in the region of the pass, and lends them to
    /// `write` for the time of the call, as an `UploadBytes`: the range to name in the
    /// commands. No chunk is kept from one upload to the next.
    ///
    /// # Errors
    ///
    /// `gpu.upload_full` with the bytes asked and those left, `write` not called; what the
    /// region refused (`gpu.usage_mismatch` for a region not in the state the header expects,
    /// or for a pass without a region).
    pub fn upload(
        &mut self,
        bytes: usize,
        write: &mut dyn FnMut(&mut UploadBytes<'_>),
    ) -> Result<BufferRange, GpuError> {
        let bytes = u64::try_from(bytes).unwrap_or(u64::MAX);
        let region = self.header.region;
        let chunk =
            self.device
                .take_upload_slice(region.index, region.expected, bytes, bytes, write)?;
        Ok(BufferRange {
            buffer: BufferRef::Upload,
            offset: chunk.offset,
            bytes: chunk.bytes,
        })
    }

    /// Where a shader reads `range`, a range [`Self::upload`] gave to a pass of the same region: the
    /// case of the view of that region and the offset in it, to push to the shader. The tape names
    /// the upload ring from then on: it is not kept (`gpu.kept_tape_names_upload_ring`). No cut is
    /// due: the processor writes before the submission, the card only reads, and the region opens
    /// again only once the card passed the submission. One atomic load and a few comparisons.
    ///
    /// # Errors
    ///
    /// Nothing recorded: `gpu.usage_mismatch` for a range outside the ring or a pass without a
    /// region; `gpu.not_resident_yet` until a service point wrote the views of the ring;
    /// `gpu.out_of_bounds` for a range of another region.
    pub fn upload_span(&mut self, range: &BufferRange) -> Result<UploadSpan, GpuError> {
        if range.buffer != BufferRef::Upload {
            return Err(GpuError::UsageMismatch {
                what: "a span of a range outside the upload ring",
            });
        }
        let span =
            self.device
                .upload_ring()
                .span(self.header.region.index, range.offset, range.bytes)?;
        self.names_upload_ring = true;
        Ok(span)
    }

    /// Sends what `ranges` marked through the upload ring, in the region of the pass: for each
    /// span, in the order of `RangeBuffer::send`, it takes first the room of a copy in the
    /// tape, then the span from the ring, and records the copy of what it took into
    /// `ranges.buffer()`, at the offset of the span. A span the region does not hold whole
    /// leaves in part, rounded down to the copy step (`GpuLimits::upload_align_bytes`), at
    /// least one step when one step is left; the rest waits for a later send, and the bytes
    /// still marked are counted refused to the region once, after the send, so that the ring
    /// grows at the service point to what was missing.
    ///
    /// An empty reservoir of chunks stops the send without refusing the tape: the span stays
    /// whole, the copies already written stay, and the reservoir grows at the next service
    /// point. Then record nothing more in the pass and close it (`finish`): a command that
    /// asks a chunk would refuse the tape, and the spans already sent would be lost.
    ///
    /// # Errors
    ///
    /// `gpu.usage_mismatch` in a render pass, where a copy is not allowed: refused before any
    /// send, nothing taken from the ring nor from the tape, every span in its place;
    /// `gpu.tape_full` when the reservoir has no free chunk, or the tape is refused already;
    /// any other refusal of the ring (a region not in the state the header expects): the send
    /// stops there, the span refused whole.
    pub fn send_ranges(&mut self, ranges: &mut RangeBuffer) -> Result<(), GpuError> {
        self.send_ranges_within(ranges, u64::MAX)
    }

    /// [`Self::send_ranges`], `most` bytes at most: what a caller leaves in the region is for the
    /// passes after it. What it holds back for that reason is counted as refused, so that the ring
    /// grows for it as for what the region has no room for.
    ///
    /// # Errors
    ///
    /// Those of [`Self::send_ranges`].
    pub fn send_ranges_within(
        &mut self,
        ranges: &mut RangeBuffer,
        most: u64,
    ) -> Result<(), GpuError> {
        if self.kind == PassKind::Render {
            return Err(GpuError::UsageMismatch {
                what: "a range send in a render pass",
            });
        }
        let step = self.device.upload_align();
        let target = ranges.buffer();
        let region = self.header.region;
        let mut ring_refused = false;
        let mut left = most;
        let mut held_back = false;
        let outcome = ranges.send(&mut |offset, bytes| {
            let whole = t3dd_base::saturated_u64(bytes.len());
            let part = if whole <= left {
                bytes
            } else {
                held_back = true;
                let part = usize::try_from(left / step * step).unwrap_or(usize::MAX);
                bytes.get(..part).unwrap_or(bytes)
            };
            if part.is_empty() {
                return Ok(0);
            }
            let taken = self.send_span(step, target, offset, part, &mut ring_refused)?;
            left = left.saturating_sub(taken.next_multiple_of(step));
            Ok(taken)
        });
        if ring_refused {
            self.device
                .add_refused_upload_bytes(region.index, ranges.pending_bytes());
        } else if held_back {
            self.want_upload(ranges.pending_bytes());
        }
        outcome
    }

    /// Says that `bytes` more would leave now if the region of the pass were larger: the ring grows
    /// for them as for what it refused, and nothing is refused. For a caller that sends by parts.
    pub fn want_upload(&self, bytes: u64) {
        self.device.refuse_pushed(self.header.region.index, bytes);
    }

    /// Sends one span of a buffer of ranges, `bytes` at `offset` of `target`: what
    /// `send_ranges` hands each span to. The bytes taken, or `Ok(0)` when the region holds
    /// less than a step; `ring_refused` set at a refusal of the ring for want of room.
    fn send_span(
        &mut self,
        step: u64,
        target: BufferId,
        offset: u64,
        bytes: &[u8],
        ring_refused: &mut bool,
    ) -> Result<u64, GpuError> {
        let pool: &'d ChunkPool = self.pool;
        let Some(writing) = self.writing.as_mut() else {
            return Err(GpuError::TapeFull {
                dropped: self.dropped,
                chunks: pool.chunks(),
            });
        };
        if !writing.make_room(pool, COPY_BUFFER_WORDS) {
            // The tape is not refused: the span stays whole, and the reservoir grows at the
            // next service point.
            self.device.objects.ask_service();
            return Err(GpuError::TapeFull {
                dropped: self.dropped,
                chunks: pool.chunks(),
            });
        }
        let region = self.header.region;
        let whole = u64::try_from(bytes.len()).unwrap_or(u64::MAX);
        let take = |asked: u64| {
            let asked_len = usize::try_from(asked).unwrap_or(usize::MAX);
            let part = bytes.get(..asked_len).unwrap_or(bytes);
            self.device
                .take_upload_slice(region.index, region.expected, asked, 0, &mut |slice| {
                    // The slice holds exactly the bytes asked: the write never fails.
                    let _ = slice.write(0, part);
                })
        };
        let chunk = match take(whole) {
            Ok(chunk) => chunk,
            Err(GpuError::UploadFull { left, .. }) => {
                *ring_refused = true;
                let held = left / step * step;
                if held < step {
                    return Ok(0);
                }
                match take(held) {
                    Ok(chunk) => chunk,
                    Err(GpuError::UploadFull { .. }) => return Ok(0),
                    Err(error) => return Err(error),
                }
            }
            Err(error) => return Err(error),
        };
        // The room was made above: the copy is written in the current chunk.
        self.copy_buffer(&BufferCopy {
            from: BufferRange {
                buffer: BufferRef::Upload,
                offset: chunk.offset,
                bytes: chunk.bytes,
            },
            to: target,
            to_offset: offset,
        });
        Ok(chunk.bytes)
    }

    /// A draw.
    pub fn draw(&mut self, draw: &DrawArgs) {
        self.part_ranges(draw.vertex_count > 0 && draw.instance_count > 0);
        self.command(Opcode::Draw, DRAW_WORDS, |sink| {
            for word in [
                draw.vertex_count,
                draw.instance_count,
                draw.first_vertex,
                draw.first_instance,
            ] {
                sink.word(word);
            }
        });
    }

    /// Draws whose arguments and count the GPU reads (level 1 everywhere).
    pub fn draw_indirect(&mut self, batch: &IndirectBatch) {
        self.part_ranges(true);
        self.command(Opcode::DrawIndirect, INDIRECT_WORDS, |sink| {
            sink.indirect(batch);
        });
    }

    /// One draw whose four arguments the GPU reads in `args`: the vertices of an instance, the
    /// instances, the first vertex and the first instance, as [`DrawArgs`] lays them, without a
    /// count
    /// (`docs/specs/P2-fenetre-carte-graphique-et-affichage/010-carte-graphique/042-gpu-suite-metal-pont-l1-frontiere-metal.md`
    /// §14, lot `metal-dessin`). The same on every API; the range is checked at the encoding: a
    /// buffer of the use `INDIRECT`, its sixteen bytes inside it, its offset on four bytes.
    pub fn draw_one_indirect(&mut self, args: BufferRange) {
        self.part_ranges(true);
        self.command(Opcode::DrawOneIndirect, RANGE_WORDS, |sink| {
            sink.range(&args);
        });
    }

    /// A draw of mesh groups.
    pub fn draw_mesh(&mut self, groups: [u32; GROUP_AXES]) {
        self.part_ranges(!groups.contains(&0));
        self.groups(Opcode::DrawMesh, groups);
    }

    /// Mesh draws whose arguments and count the GPU reads.
    pub fn draw_mesh_indirect(&mut self, batch: &IndirectBatch) {
        self.part_ranges(true);
        self.command(Opcode::DrawMeshIndirect, INDIRECT_WORDS, |sink| {
            sink.indirect(batch);
        });
    }

    /// A dispatch of compute groups.
    pub fn dispatch(&mut self, groups: [u32; GROUP_AXES]) {
        self.groups(Opcode::Dispatch, groups);
    }

    /// A command of a count of groups on each axis.
    fn groups(&mut self, opcode: Opcode, groups: [u32; GROUP_AXES]) {
        self.command(opcode, GROUP_WORDS, |sink| {
            for word in groups {
                sink.word(word);
            }
        });
    }

    /// A dispatch whose groups the GPU reads in `args`.
    pub fn dispatch_indirect(&mut self, args: BufferRange) {
        self.command(Opcode::DispatchIndirect, RANGE_WORDS, |sink| {
            sink.range(&args);
        });
    }

    /// The next tile phase of the render pass.
    ///
    /// # Errors
    ///
    /// `gpu.usage_mismatch` outside a render pass: nothing is recorded.
    pub fn next_phase(&mut self) -> Result<(), GpuError> {
        if self.kind != PassKind::Render {
            return Err(GpuError::UsageMismatch {
                what: "a tile phase outside a render pass",
            });
        }
        self.command(Opcode::NextPhase, 0, |_| {});
        Ok(())
    }

    /// A copy between two buffers.
    pub fn copy_buffer(&mut self, copy: &BufferCopy) {
        self.command(Opcode::CopyBuffer, COPY_BUFFER_WORDS, |sink| {
            sink.range(&copy.from);
            sink.handle(BufferRef::Buffer(copy.to).handle());
            sink.wide(copy.to_offset);
        });
    }

    /// A copy of texels.
    pub fn copy_texture(&mut self, copy: &TextureCopy) {
        let ends = match copy {
            TextureCopy::BufferToTexture { .. } | TextureCopy::TextureToBuffer { .. } => {
                TEXELS_WORDS + REGION_WORDS
            }
            TextureCopy::TextureToTexture { .. } => REGION_WORDS + REGION_WORDS,
        };
        self.command(Opcode::CopyTexture, 1 + ends + EXTENT_WORDS, |sink| {
            sink.word(copy.kind().word());
            let extent = match copy {
                TextureCopy::BufferToTexture { from, to, extent } => {
                    sink.texels(from);
                    sink.region(to);
                    extent
                }
                TextureCopy::TextureToBuffer { from, to, extent } => {
                    sink.region(from);
                    sink.texels(to);
                    extent
                }
                TextureCopy::TextureToTexture { from, to, extent } => {
                    sink.region(from);
                    sink.region(to);
                    extent
                }
            };
            for axis in extent {
                sink.word(*axis);
            }
        });
    }

    /// Sends `texels`, the rows of `extent` texels of `format` packed one after the other,
    /// through the upload ring in the region of the pass, then records their copy into the
    /// corner of `texture`: a texture filled from the processor by one upload and one copy.
    /// In the ring, each row starts on the step of the rows of a copy of the device
    /// (`GpuDevice::texels_upload_bytes` gives the bytes taken): one write of the whole when the
    /// packed rows already fall on it, one write per row otherwise.
    ///
    /// `format` is the one its caller declares, as for a read back: the format of `texture` is
    /// not read (that would take the lock of the information of its table while a pass
    /// records), so a format that is not the texture's goes unseen here; the copy then reads
    /// the texels with the bytes of a texel of `format`.
    ///
    /// # Errors
    ///
    /// `gpu.usage_mismatch` in a render pass, where a copy is not allowed; `gpu.out_of_bounds`
    /// when `extent` has no width or no height, when `texels` is not exactly the bytes of
    /// `extent` texels of `format`, or when a row in the ring passes what 32 bits count. Each of
    /// those is refused before anything is taken from the ring. Then what [`Self::upload`]
    /// refuses.
    pub fn upload_texels(
        &mut self,
        texels: &[u8],
        texture: TextureId,
        extent: [u32; EXTENT_AXES],
        format: TextureFormat,
    ) -> Result<(), GpuError> {
        if self.kind == PassKind::Render {
            return Err(GpuError::UsageMismatch {
                what: "an upload of texels in a render pass",
            });
        }
        let TexelsStaging {
            packed,
            pitch,
            row_bytes,
            staged,
            ..
        } = self
            .device
            .texels_staging(extent, format)
            .filter(|staging| staging.texels == texels.len())
            .ok_or_else(Self::texels_refused)?;
        let mut written = Ok(());
        let range = self.upload(staged, &mut |bytes| {
            written = if pitch == packed {
                bytes.write(0, texels)
            } else {
                texels
                    .chunks_exact(packed)
                    .enumerate()
                    .try_for_each(|(row, line)| bytes.write(row * pitch, line))
            };
        })?;
        written?;
        self.copy_texture(&TextureCopy::BufferToTexture {
            from: BufferTexels { range, row_bytes },
            to: TextureRegion::corner(texture),
            extent,
        });
        Ok(())
    }

    /// The refusal of texels of an extent of no width or no height, that are not the bytes of
    /// the extent of their texture, or whose rows in the ring pass what the copy counts.
    const fn texels_refused() -> GpuError {
        GpuError::OutOfBounds {
            what: "texels of an upload, the bytes of the extent of their texture",
        }
    }

    /// Fills `range` with `value`, repeated; its offset and its bytes are multiples of 4.
    pub fn fill_buffer(&mut self, range: BufferRange, value: u32) {
        self.command(Opcode::FillBuffer, RANGE_WORDS + 1, |sink| {
            sink.range(&range);
            sink.word(value);
        });
    }

    /// Builds or updates an acceleration structure.
    pub fn build_accel(&mut self, build: &AccelBuild) {
        self.command(Opcode::BuildAccel, BUILD_ACCEL_WORDS, |sink| {
            sink.handle(accel_word(build.accel));
            sink.range(&build.source);
            sink.range(&build.scratch);
            sink.word(u32::from(build.update));
        });
    }

    /// Copies `from` into a free case of `ring`, which the processor reads once the copy is
    /// done (`ReadbackRing::try_take`): the ticket of the case. The case is taken now; it comes
    /// back to the free ones once read or abandoned. A tape that ends without reaching the
    /// realization (refused at `finish`, its recorder or itself dropped before its encoding)
    /// leaves its tickets to be read `ReadOutcome::Unwritten` or abandoned: their case comes
    /// back.
    ///
    /// # Errors
    ///
    /// Nothing recorded, no case taken: `gpu.wrong_device` for a ring of another device;
    /// `gpu.out_of_bounds` for more bytes than a case holds; `gpu.readback_full`, counted,
    /// when every case is taken; `gpu.tape_full` when the tape is refused. A texture gone, or
    /// of another format than the one declared, is the encoding's to skip.
    pub fn read_back(
        &mut self,
        ring: &ReadbackRing,
        from: ReadSource,
    ) -> Result<ReadTicket, GpuError> {
        ring.check_device(self.device)?;
        ring.check_live()?;
        let past = GpuError::OutOfBounds {
            what: "a read back past the bytes of a case",
        };
        let (bytes, row_bytes, words) = match from {
            ReadSource::Buffer(range) => (range.bytes, range.bytes, RANGE_WORDS),
            ReadSource::Texture { extent, format, .. } => {
                // The bytes of a texel from the format its caller declares: no lock, no table.
                // The step of the rows, which the caller does not choose: the least multiple of
                // the copy step and of the step of the rows of the device that holds a row.
                let texel = format.texel_bytes();
                let step = self.device.read_row_step();
                let row = u64::from(extent[0])
                    .checked_mul(texel)
                    .and_then(|row| row.checked_next_multiple_of(step))
                    .ok_or(past)?;
                let bytes = u64::from(extent[1]).checked_mul(row).ok_or(past)?;
                (bytes, row, READ_TEXTURE_WORDS)
            }
        };
        if bytes > ring.slot_bytes() {
            return Err(past);
        }
        let slot = ring.take_slot(self.device)?;
        let id = ring.id();
        self.command(Opcode::ReadBack, READ_BACK_HEAD_WORDS + words, |sink| {
            sink.word(id.rank());
            sink.word(id.generation());
            sink.word(slot);
            match from {
                ReadSource::Buffer(range) => {
                    sink.word(ReadKind::Buffer.word());
                    sink.range(&range);
                }
                ReadSource::Texture {
                    from,
                    extent,
                    format,
                } => {
                    sink.word(ReadKind::Texture.word());
                    sink.region(&from);
                    for axis in extent {
                        sink.word(axis);
                    }
                    sink.word(format.word());
                    sink.wide(row_bytes);
                }
            }
        });
        if self.writing.is_none() {
            // The tape is refused: its case was never written.
            ring.put_back(slot);
            return Err(GpuError::TapeFull {
                dropped: self.dropped,
                chunks: self.pool.chunks(),
            });
        }
        self.writes_readback = true;
        let first = self.writing.as_ref().map_or(0, |writing| writing.first);
        Ok(ReadTicket::new(
            id,
            slot,
            (bytes, row_bytes),
            (first, self.pool.generation(first)),
        ))
    }

    /// Opens a range of timing. Recorded only when `gpu.timing.scopes`, as the pass began,
    /// keeps its depth: `off` records nothing, `passes` the outer ranges alone.
    ///
    /// A tape kept and replayed (`docs/specs/P2-fenetre-carte-graphique-et-affichage/010-carte-graphique/001-gpu-sommaire-et-validation.md` §3.10) keeps the ranges recorded with the scopes of
    /// the pass that recorded it until it is recorded again: a change of `gpu.timing.scopes`
    /// reaches the passes recorded after it (`GpuDevice::recorded_timing` says it changed). The service point still pairs a replayed range by
    /// the scopes in force, and drops what they drop.
    pub fn begin_timing(&mut self, label: TimingLabel) {
        let depth = self.timing_depth;
        self.timing_depth = depth.saturating_add(1);
        if self.timing.keeps(depth) {
            self.timed = true;
            self.command(Opcode::BeginTiming, 1, |sink| sink.word(label.0.raw()));
            self.note_mark();
        }
    }

    /// Closes the last range of timing opened; recorded when its beginning was.
    pub fn end_timing(&mut self) {
        let Some(depth) = self.timing_depth.checked_sub(1) else {
            // An end without a beginning: recorded while the times are on, to be dropped and
            // counted when it is read; under `off`, nothing is recorded.
            if self.timing != TimingScopes::Off {
                self.command(Opcode::EndTiming, 0, |_| {});
            }
            return;
        };
        self.timing_depth = depth;
        if self.timing.keeps(depth) {
            self.command(Opcode::EndTiming, 0, |_| {});
            self.note_mark();
        }
    }

    /// Ends the pass: its tape, or, when the reservoir was empty on the way or a command was
    /// longer than a chunk, `gpu.tape_full` with the commands lost and its chunks given back: a
    /// pass is never half submitted. The tickets of a tape refused are read
    /// `ReadOutcome::Unwritten` or abandoned.
    ///
    /// # Errors
    ///
    /// `gpu.tape_full`; `gpu.usage_mismatch` for a tape that names the upload ring without a region
    /// of it, or in an image off the main queue.
    pub fn finish(mut self) -> Result<CommandTape, GpuError> {
        if self.names_upload_ring && self.header.region.is_none() {
            // Its chunks given back as it drops.
            return Err(GpuError::UsageMismatch {
                what: if self.header.region.is_image_off_main() {
                    "a tape of an image on a queue other than the main one that names the upload ring"
                } else {
                    "a tape without a region that names the upload ring"
                },
            });
        }
        let Some(writing) = self.writing.take() else {
            if let Some(first) = self.refused_first.take() {
                if self.writes_readback {
                    self.pool.raise_generation(first);
                }
                self.pool.give_tape(first);
            }
            return Err(GpuError::TapeFull {
                dropped: self.dropped,
                chunks: self.pool.chunks(),
            });
        };
        Ok(CommandTape {
            pool: Arc::clone(self.pool),
            shape: TapeShape {
                first: writing.first,
                last: writing.current,
                end: writing.at,
                words: self.words,
                commands: self.commands,
                dropped: self.dropped,
                header: self.header,
                kind: self.kind,
                writes_readback: self.writes_readback,
                timed: self.timed,
                names_upload_ring: self.names_upload_ring,
                serves: self.serves,
                owes: self.owes,
                cuts_inside: self.cuts_inside,
                continues: self.continues,
                changes: self.changes,
                exit_at: self.exit_at,
            },
            pushed_bytes: self.pushed_bytes,
            owns_chunks: true,
            encoded: AtomicBool::new(false),
        })
    }
}

impl Drop for PassRecorder<'_> {
    fn drop(&mut self) {
        let first = self
            .writing
            .take()
            .map(|writing| writing.first)
            .or_else(|| self.refused_first.take());
        if let Some(first) = first {
            if self.writes_readback {
                // Its tickets read a case no encoding reached as given back.
                self.pool.raise_generation(first);
            }
            self.pool.give_tape(first);
        }
    }
}

impl GpuDevice {
    /// Begins recording the render pass `pass`, as `header` says.
    ///
    /// # Errors
    ///
    /// `gpu.invalid_description` for a pass without any attachment; `gpu.tape_full` for
    /// declared accesses past the words of a command: nothing is taken.
    pub fn begin_render(
        &self,
        pass: &RenderPassDesc<'_>,
        header: &PassHeader<'_>,
    ) -> Result<PassRecorder<'_>, GpuError> {
        if pass.colors.is_empty() && pass.depth.is_none() {
            return Err(GpuError::InvalidDescription {
                reason: "a render pass has an attachment",
            });
        }
        let mut recorder = PassRecorder::new(self, header, PassKind::Render)?;
        recorder.begin_pass(pass);
        Ok(recorder)
    }

    /// Begins recording a compute pass, as `header` says.
    ///
    /// # Errors
    ///
    /// `gpu.tape_full` for declared accesses past the words of a command: nothing is taken.
    pub fn begin_compute(&self, header: &PassHeader<'_>) -> Result<PassRecorder<'_>, GpuError> {
        PassRecorder::new(self, header, PassKind::Compute)
    }

    /// Begins recording a pass of copies, as `header` says.
    ///
    /// # Errors
    ///
    /// `gpu.tape_full` for declared accesses past the words of a command: nothing is taken.
    pub fn begin_copy(&self, header: &PassHeader<'_>) -> Result<PassRecorder<'_>, GpuError> {
        PassRecorder::new(self, header, PassKind::Copy)
    }

    /// The chunks of the reservoir of its tapes: how many, how many free now, and how many
    /// a recorder found missing since the opening.
    pub fn tape_chunks(&self) -> TapeChunks {
        let pool = &self.tapes.pool;
        TapeChunks {
            chunks: pool.chunks(),
            free: pool.free_chunks(),
            refused: pool.refused(),
            grown: pool.grown(),
        }
    }
}

/// The chunks of the reservoir of the tapes of a device.
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
pub struct TapeChunks {
    /// Its chunks: `gpu.tape.chunks` per segment set.
    pub chunks: u32,
    /// Those free now.
    pub free: u32,
    /// The chunks a recorder found missing since the opening, each refusing its pass.
    pub refused: u64,
    /// The segments the service points grew since the opening.
    pub grown: u32,
}

/// What a finished tape is, apart from its reservoir: plain data, which a part of the kept table
/// holds for a kept tape (§3.10, "Keep"), so that whoever ends the part gives its chunks back.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(crate) struct TapeShape {
    /// Its first chunk.
    pub(crate) first: u32,
    /// Its last chunk.
    pub(crate) last: u32,
    /// The end of its words in its last chunk.
    pub(crate) end: u32,
    /// Its words.
    pub(crate) words: u64,
    /// Its commands.
    pub(crate) commands: u32,
    /// The commands its recorder refused.
    pub(crate) dropped: u32,
    /// Its pass.
    pub(crate) header: PassHeader<'static>,
    /// The kind of its pass.
    pub(crate) kind: PassKind,
    /// Whether it writes a case of a ring of reading back.
    pub(crate) writes_readback: bool,
    /// Whether it begins a range of timing.
    pub(crate) timed: bool,
    /// Whether it names the buffer of the upload ring.
    pub(crate) names_upload_ring: bool,
    /// The sorts its commands serve, noted at `finish` (§3.9,
    /// `docs/specs/P2-fenetre-carte-graphique-et-affichage/010-carte-graphique/005-gpu-files-compteurs-coupures-de-sync.md`):
    /// the cuts owed to its native queue before it that it pays.
    pub(crate) serves: PassKinds,
    /// The sorts of the `after` of its cuts that no command of the same sort follows in it: what
    /// it owes to the work after it on its native queue, in its image, the next one or a
    /// background batch.
    pub(crate) owes: PassKinds,
    /// What the cuts recorded inside its render pass ask of it.
    pub(crate) cuts_inside: RenderCuts,
    /// Whether it goes on with the pass of the tape before it.
    pub(crate) continues: bool,
    /// The cuts recorded past its border that change what a texture holds.
    pub(crate) changes: u32,
    /// The commands before the cuts of its exit; `None` when its recorder said none.
    pub(crate) exit_at: Option<u32>,
}

/// A finished tape: its chunks, its words and its pass. Thrown away, it gives its chunks back,
/// unless a part of the kept table holds them.
#[derive(Debug)]
pub struct CommandTape {
    pool: Arc<ChunkPool>,
    shape: TapeShape,
    /// What its pushed data take of the upload ring at the encoding: zero for the tape the service
    /// point reads a part through, which no image encodes.
    pushed_bytes: u32,
    /// Whether its drop gives its chunks back: false for a kept tape whose part holds them, and
    /// for the tape the service point reads a part through.
    owns_chunks: bool,
    /// Taken by the encoding of a tape that writes a case of reading back: such a tape is
    /// encoded once, so that a case given back to its ring is never written by an old tape.
    encoded: AtomicBool,
}

impl CommandTape {
    /// The tape of `shape` on `pool`, which gives nothing back when it drops: what the service
    /// point encodes the form of a part through, its chunks held by the part.
    pub(crate) fn unowned(pool: Arc<ChunkPool>, shape: TapeShape) -> Self {
        Self {
            pool,
            shape,
            pushed_bytes: 0,
            owns_chunks: false,
            encoded: AtomicBool::new(false),
        }
    }

    /// What it is, apart from its reservoir.
    pub(crate) fn shape(&self) -> TapeShape {
        self.shape
    }

    /// Its reservoir.
    pub(crate) fn pool(&self) -> &Arc<ChunkPool> {
        &self.pool
    }

    /// Its chunks are held by a part of the kept table from now: its drop gives nothing back.
    pub(crate) fn give_up_chunks(&mut self) {
        self.owns_chunks = false;
    }

    /// Whether it names the buffer of the upload ring.
    pub(crate) fn names_upload_ring(&self) -> bool {
        self.shape.names_upload_ring
    }

    /// Takes the right to encode it: always for a tape that writes no case of reading back;
    /// once, by a compare-exchange, for one that does. `false` when it was encoded already.
    pub(crate) fn take_encoding(&self) -> bool {
        !self.shape.writes_readback
            || self
                .encoded
                .compare_exchange(false, true, Ordering::AcqRel, Ordering::Relaxed)
                .is_ok()
    }

    /// Whether it writes a case of reading back and was encoded already: `take_encoding` would
    /// refuse it. A read, nothing taken.
    pub(crate) fn encoded_already(&self) -> bool {
        self.shape.writes_readback && self.encoded.load(Ordering::Acquire)
    }

    /// The sorts its commands serve, and those of its cuts no command of their sort follows.
    #[inline]
    pub(crate) fn kinds(&self) -> (PassKinds, PassKinds) {
        (self.shape.serves, self.shape.owes)
    }

    /// Gives back the right `take_encoding` took, the encoding refused with nothing encoded:
    /// the encoding taken again encodes it as the first time.
    pub(crate) fn give_encoding_back(&self) {
        if self.shape.writes_readback {
            self.encoded.store(false, Ordering::Release);
        }
    }

    /// Its words: the cost of its encoding, cuts and pushed data included.
    pub fn words(&self) -> u64 {
        self.shape.words
    }

    /// The most bytes its pushed data take, at each encoding, of the region of the upload ring of its
    /// image: what the image must still have there (`GpuDevice::upload_room`).
    pub fn pushed_bytes(&self) -> u64 {
        u64::from(self.pushed_bytes)
    }

    /// Its commands.
    pub fn commands(&self) -> u32 {
        self.shape.commands
    }

    /// The commands the recorder refused, each over the bounds of a chunk.
    pub fn dropped(&self) -> u32 {
        self.shape.dropped
    }

    /// Its pass; its declared accesses are read by `accesses`.
    pub fn header(&self) -> &PassHeader<'static> {
        &self.shape.header
    }

    /// The resources its pass declared and their accesses, as written at the head of the tape;
    /// none when the pass declared none.
    pub fn accesses(&self) -> DeclaredAccesses<'_> {
        let (words, left) = match self.head() {
            Some((words, length)) => (words, length / ACCESS_WORDS),
            None => (CommandWords::new(&[]), 0),
        };
        DeclaredAccesses { words, left }
    }

    /// The words of the declared accesses at the head of its first chunk, and their count;
    /// `None` when its pass declared none.
    fn head(&self) -> Option<(CommandWords<'_>, u32)> {
        let words = self.pool.chunk(self.shape.first);
        // Relaxed: see the module of the reservoir.
        let first = words.first()?.load(Ordering::Relaxed);
        let (opcode, length) = read_header(first)?;
        if opcode != Opcode::Accesses || self.shape.words == 0 {
            return None;
        }
        let held = words.get(1..widen(1 + length))?;
        Some((CommandWords::new(held), length))
    }

    /// What the cuts recorded inside its render pass ask of it: what it waits for, and the times
    /// a draw splits it, known before its first command is encoded.
    pub fn cuts_inside(&self) -> RenderCuts {
        self.shape.cuts_inside
    }

    /// Whether it goes on with the pass of the tape before it ([`PassRecorder::continues_pass`]).
    pub fn continues_pass(&self) -> bool {
        self.shape.continues
    }

    /// The cuts recorded past its border that change what a texture holds, counted.
    pub(crate) fn changes(&self) -> u32 {
        self.shape.changes
    }

    /// The commands before the cuts of its exit, every one when its recorder said none: the border
    /// of its pass is read in them alone.
    pub(crate) fn exit_at(&self) -> u32 {
        self.shape.exit_at.unwrap_or(self.shape.commands)
    }

    /// The kind of its pass.
    pub fn kind(&self) -> PassKind {
        self.shape.kind
    }

    /// Whether it writes a slot of a readback ring.
    pub fn writes_readback(&self) -> bool {
        self.shape.writes_readback
    }

    /// Whether it was recorded on the reservoir of `device`.
    pub fn is_of(&self, device: &GpuDevice) -> bool {
        Arc::ptr_eq(&self.pool, &device.tapes.pool)
    }

    /// Its commands, in their order, after the declared accesses at its head.
    pub fn read(&self) -> TapeReader<'_> {
        TapeReader {
            tape: self,
            chunk: Some(self.shape.first),
            words: self.pool.chunk(self.shape.first),
            at: self.head().map_or(0, |(_, length)| 1 + length),
        }
    }
}

/// The declared accesses at the head of a tape, read in their order.
#[derive(Debug)]
pub struct DeclaredAccesses<'t> {
    words: CommandWords<'t>,
    left: u32,
}

impl Iterator for DeclaredAccesses<'_> {
    type Item = DeclaredAccess;

    fn next(&mut self) -> Option<Self::Item> {
        self.left = self.left.checked_sub(1)?;
        DeclaredAccess::read(&mut self.words)
    }
}

impl Drop for CommandTape {
    fn drop(&mut self) {
        if self.owns_chunks {
            if self.shape.writes_readback {
                // Its tickets read a case no encoding reached as given back.
                self.pool.raise_generation(self.shape.first);
            }
            self.pool.give_tape(self.shape.first);
        }
    }
}

/// The commands of a tape, read in order: each its code and its words.
#[derive(Clone, Debug)]
pub struct TapeReader<'t> {
    tape: &'t CommandTape,
    chunk: Option<u32>,
    /// The words of the current chunk, read once when the reader enters it.
    words: &'t [AtomicU32],
    at: u32,
}

impl TapeReader<'_> {
    /// The marks of timing among the commands left before their first draw, in their order, read
    /// without moving this reader: written before a render pass opens, they time its draws, and
    /// whole the pass of a range that holds them. Without a draw, those before the first end of a
    /// range: the range still times what the pass does, its clears. Nothing is read in a tape that
    /// begins no range.
    pub fn marks_ahead(&self) -> impl Iterator<Item = TimestampMark> {
        let timed = self.tape.shape.timed;
        let drawn = timed && self.clone().any(|(opcode, words)| draws(opcode, words));
        self.clone()
            .take_while(move |(opcode, words)| {
                timed && !draws(*opcode, *words) && (drawn || *opcode != Opcode::EndTiming)
            })
            .filter_map(|(opcode, mut words)| match opcode {
                Opcode::BeginTiming => {
                    TimingLabel::from_word(words.word()).map(TimestampMark::Begin)
                }
                Opcode::EndTiming => Some(TimestampMark::End),
                _ => None,
            })
    }
}

impl<'t> Iterator for TapeReader<'t> {
    type Item = (Opcode, CommandWords<'t>);

    fn next(&mut self) -> Option<Self::Item> {
        let pool: &'t ChunkPool = &self.tape.pool;
        let room = pool.chunk_words() - LINK_WORDS;
        loop {
            let chunk = self.chunk?;
            if chunk == self.tape.shape.last && self.at >= self.tape.shape.end {
                self.chunk = None;
                return None;
            }
            let header_word = (self.at < room)
                .then(|| self.words.get(widen(self.at)))
                .flatten()
                // Relaxed: see the module of the reservoir.
                .map(|cell| cell.load(Ordering::Relaxed));
            match header_word.and_then(read_header) {
                Some((Opcode::ChunkEnd, _)) | None => {
                    self.chunk = pool.link(chunk);
                    self.words = self.chunk.map_or(&[], |next| pool.chunk(next));
                    self.at = 0;
                }
                Some((opcode, words)) => {
                    let start = self.at + 1;
                    self.at = start + words;
                    let held = self.words.get(widen(start)..widen(self.at)).unwrap_or(&[]);
                    return Some((opcode, CommandWords::new(held)));
                }
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::backend::DeviceOptions;
    use crate::commands::read::tests::texture_of;
    use crate::encode::tests::copy_tape;
    use crate::memory::kinds::DeviceObject;
    use crate::retire::tests::{buffer_desc, device};
    use crate::settings::tape::{CHUNK_BYTES_LOWEST, CHUNKS_LOWEST, PUSH_DATA_BYTES, WORD_BYTES};
    use crate::tape::cut::{AccessMask, StageMask, SyncCut, read_cuts};

    /// A device whose reservoir holds `chunks` chunks of the smallest size.
    fn device_of(chunks: u32) -> GpuDevice {
        let mut options = DeviceOptions::default();
        options.tapes.tape.chunk_bytes = CHUNK_BYTES_LOWEST;
        options.tapes.tape.chunks = chunks;
        device(&options)
    }

    /// The header of a pass of these tests, on the main queue, region 0 of the upload ring.
    const HEADER: PassHeader<'static> = PassHeader::main(7, PassRegion::image(0));

    /// Fault seen failing: a block pushed off the main queue recorded, its command skipped at the
    /// encoding.
    #[test]
    fn an_image_pass_off_the_main_queue_reads_no_region() {
        use crate::retire::tests::every_queue_native;

        let device = device(&every_queue_native());
        assert_eq!(
            device.begin_upload_region(0),
            Ok(crate::backend::objects::RegionOutcome::Opened)
        );
        let on = |queue| PassHeader { queue, ..HEADER };
        let ring = BufferRange {
            buffer: BufferRef::Upload,
            offset: 0,
            bytes: 16,
        };
        let target = device
            .create_buffer(&buffer_desc(64), None)
            .unwrap_or_else(|error| panic!("a buffer: {error}"));
        // An upload of an image on the copy queue: refused at once, saying why.
        let mut copy = device
            .begin_copy(&on(QueueRole::Copy))
            .unwrap_or_else(|error| panic!("a pass: {error}"));
        assert!(matches!(
            copy.upload(16, &mut |_| {}),
            Err(GpuError::UsageMismatch {
                what: "an upload of an image on a queue other than the main one"
            })
        ));
        // A copy from the ring written by hand: the tape refused at its end.
        copy.copy_buffer(&BufferCopy {
            from: ring,
            to: target,
            to_offset: 0,
        });
        assert!(matches!(copy.finish(), Err(GpuError::UsageMismatch { .. })));
        // Indirect arguments taken in the ring, on the compute queue: refused as well.
        let mut compute = device
            .begin_compute(&on(QueueRole::Compute))
            .unwrap_or_else(|error| panic!("a pass: {error}"));
        // A block pushed to the shaders: refused as it is recorded, never dropped at the encoding.
        assert!(matches!(
            compute.push_data(&[7; 16]),
            Err(GpuError::UsageMismatch {
                what: "an upload of an image on a queue other than the main one"
            })
        ));
        compute.dispatch_indirect(ring);
        assert!(matches!(
            compute.finish(),
            Err(GpuError::UsageMismatch { .. })
        ));
        // The same under a header that says no region, on any queue: a range another pass took, which
        // the end of that pass alone holds back.
        for queue in [QueueRole::Main, QueueRole::Compute] {
            let mut without = device
                .begin_compute(&PassHeader::on(7, queue, PassRegion::without()))
                .unwrap_or_else(|error| panic!("a pass: {error}"));
            without.dispatch_indirect(ring);
            assert!(matches!(
                without.finish(),
                Err(GpuError::UsageMismatch { .. })
            ));
        }
        // Where a shader reads a slice the main queue took: refused in a pass of the compute queue.
        assert_eq!(
            crate::conformance::service_point(&device).map(drop),
            Ok(()),
            "the views of the ring written"
        );
        let mut main = device
            .begin_compute(&on(QueueRole::Main))
            .unwrap_or_else(|error| panic!("a pass: {error}"));
        let taken = main
            .upload(16, &mut |_| {})
            .unwrap_or_else(|error| panic!("an upload: {error}"));
        assert!(main.upload_span(&taken).is_ok());
        let mut compute = device
            .begin_compute(&on(QueueRole::Compute))
            .unwrap_or_else(|error| panic!("a pass: {error}"));
        assert!(matches!(
            compute.upload_span(&taken),
            Err(GpuError::UsageMismatch { .. })
        ));
        drop((main, compute));
        // A copy pass of the image that names no ring passes.
        let mut quiet = device
            .begin_copy(&on(QueueRole::Copy))
            .unwrap_or_else(|error| panic!("a pass: {error}"));
        quiet.fill_buffer(
            BufferRange {
                buffer: BufferRef::Buffer(target),
                offset: 0,
                bytes: 16,
            },
            1,
        );
        let quiet = quiet
            .finish()
            .unwrap_or_else(|error| panic!("a copy pass of the image: {error}"));
        // A tape of an image, even off the main queue, is no background tape.
        assert_eq!(
            device
                .submit_background(QueueRole::Copy, &[&quiet], &[], None)
                .map(|_| ()),
            Err(GpuError::UsageMismatch {
                what: "a background tape of another queue or another region"
            })
        );
        drop(quiet);
        // Every chunk given back by the refused tapes.
        assert_eq!(device.tape_chunks().free, device.tape_chunks().chunks);
        // A role folded on the main native queue is the main queue: it uploads.
        let folded = device_of(CHUNKS_LOWEST);
        assert_eq!(
            folded.begin_upload_region(0),
            Ok(crate::backend::objects::RegionOutcome::Opened)
        );
        let main = folded.queues().native(QueueRole::Main);
        assert_eq!(folded.queues().native(QueueRole::Compute), main, "folded");
        let mut pass = folded
            .begin_compute(&on(QueueRole::Compute))
            .unwrap_or_else(|error| panic!("a pass: {error}"));
        assert!(pass.upload(16, &mut |_| {}).is_ok());
    }

    /// The fills a chunk of the smallest size holds: its words less its link, cut in fills of
    /// a header, a range and a value.
    fn fills_per_chunk() -> u32 {
        (CHUNK_BYTES_LOWEST / WORD_BYTES - LINK_WORDS) / (1 + RANGE_WORDS + 1)
    }

    /// A copy of the whole of `range` into the start of `to`.
    fn copy_of(range: BufferRange, to: crate::model::handles::BufferId) -> BufferCopy {
        BufferCopy {
            from: range,
            to,
            to_offset: 0,
        }
    }

    #[test]
    fn a_tape_reads_back_its_commands_across_its_chunks() {
        let device = device_of(CHUNKS_LOWEST);
        let buffer = device
            .create_buffer(&buffer_desc(1 << 16), None)
            .unwrap_or_else(|error| panic!("a buffer: {error}"));
        let range = BufferRange {
            buffer: BufferRef::Buffer(buffer),
            offset: 16,
            bytes: 64,
        };
        // More commands than one chunk holds: the tape crosses chunks.
        let per_chunk = fills_per_chunk();
        let fills = per_chunk * 3;
        let cut = SyncCut::Stages {
            before: StageMask::COPY,
            after: StageMask::COPY,
            before_access: AccessMask::COPY_WRITE,
            after_access: AccessMask::COPY_READ,
        };
        let tape = copy_tape(&device, &HEADER, |recorder| {
            for value in 0..fills {
                recorder.fill_buffer(range, value);
            }
            recorder.cuts(&[cut]);
            recorder.copy_buffer(&copy_of(range, buffer));
        });
        assert_eq!(tape.commands(), fills + 2);
        let mut read = tape.read();
        for value in 0..fills {
            let Some((Opcode::FillBuffer, mut words)) = read.next() else {
                panic!("the fill {value}");
            };
            let handle = HandleWord::of(crate::tape::format::HandleKind::Buffer, buffer.raw());
            assert_eq!(words.range(), Some((handle, 16, 64)));
            assert_eq!(words.word(), value);
        }
        let Some((Opcode::Cuts, words)) = read.next() else {
            panic!("the cuts");
        };
        assert_eq!(read_cuts(words).collect::<Vec<_>>(), [cut]);
        assert!(matches!(read.next(), Some((Opcode::CopyBuffer, _))));
        assert!(read.next().is_none());
        // Thrown away, the tape gives every chunk back.
        let held = device.tape_chunks();
        assert!(held.free + 3 <= held.chunks);
        drop(tape);
        assert_eq!(device.tape_chunks().free, held.chunks);
        assert!(device.destroy(DeviceObject::Buffer(buffer)).is_ok());
    }

    /// The marks written before a render pass are those before its first draw, whatever is recorded
    /// between: a range ended before the draws does not take their time. In a pass without a draw,
    /// the end of a range stops them: the range times the clears.
    #[test]
    fn the_marks_before_the_first_draw_are_read_ahead() {
        use TimestampMark::{Begin, End};

        use crate::tape::format::{ColorAttachment, LoadAction, StoreAction, TextureRegion};
        let device = device_of(CHUNKS_LOWEST);
        // The nested ranges recorded too.
        let resized = device
            .timing
            .carry(&crate::settings::timing::GpuTimingSettings {
                scopes: TimingScopes::Labels,
                ..Default::default()
            });
        assert!(!resized, "the size of the history unchanged");
        let colors = [ColorAttachment {
            target: TextureRegion::corner(texture_of(
                &device,
                [4, 4],
                crate::memory::kinds::TextureUsage::RENDER_TARGET,
            )),
            load: LoadAction::DontCare,
            store: StoreAction::Store,
        }];
        let [outer, inner] = ["gpu.test.outer", "gpu.test.inner"].map(|name| {
            TimingLabel(t3dd_collections::intern(name).unwrap_or_else(|error| panic!("{error:?}")))
        });
        let ahead = |record: &dyn Fn(&mut PassRecorder<'_>)| {
            let pass = RenderPassDesc {
                colors: &colors,
                depth: None,
                resumes: false,
                suspends: false,
            };
            let mut recorder = device
                .begin_render(&pass, &HEADER)
                .unwrap_or_else(|error| panic!("a pass: {error}"));
            record(&mut recorder);
            let tape = recorder
                .finish()
                .unwrap_or_else(|error| panic!("the tape: {error}"));
            let mut read = tape.read();
            assert!(matches!(read.next(), Some((Opcode::BeginRender, _))));
            let marks: Vec<_> = read.marks_ahead().collect();
            assert_eq!(
                read.count() + 1,
                usize::try_from(tape.commands()).unwrap_or(usize::MAX),
                "the reader did not move"
            );
            marks
        };
        let draw = DrawArgs {
            vertex_count: 3,
            instance_count: 1,
            first_vertex: 0,
            first_instance: 0,
        };
        let posed = ahead(&|pass| {
            pass.begin_timing(outer);
            assert_eq!(pass.push_data(&[1, 2, 3, 4]), Ok(()));
            pass.begin_timing(inner);
            pass.draw(&draw);
            pass.begin_timing(outer);
        });
        assert_eq!(posed, [Begin(outer), Begin(inner)]);
        let ended = ahead(&|pass| {
            pass.begin_timing(outer);
            pass.end_timing();
            pass.begin_timing(inner);
            pass.draw(&draw);
            pass.end_timing();
        });
        assert_eq!(ended, [Begin(outer), End, Begin(inner)]);
        let undrawn = ahead(&|pass| {
            pass.begin_timing(outer);
            pass.end_timing();
        });
        assert_eq!(undrawn, [Begin(outer)]);
    }

    /// `gpu.timing.split_passes` cuts a render pass between the draws of two ranges of timing, once,
    /// and never else: not before its first draw, not between two draws of one range, not for a draw
    /// of nothing, not after the last draw, which would leave the cut to the next tape, not for nested
    /// ranges that `gpu.timing.scopes` leaves out. Off, nothing is recorded more. Fault seen failing:
    /// no cut, both effects dated at the end of the pass; a cut for a mark that is not recorded; no
    /// cut before the first range of a tape that resumes its pass, dated with the tape before.
    #[test]
    fn the_ranges_of_a_pass_are_parted_when_asked() {
        use crate::tape::format::{ColorAttachment, LoadAction, StoreAction, TextureRegion};
        let device = device_of(CHUNKS_LOWEST);
        let colors = [ColorAttachment {
            target: TextureRegion::corner(texture_of(
                &device,
                [4, 4],
                crate::memory::kinds::TextureUsage::RENDER_TARGET,
            )),
            load: LoadAction::DontCare,
            store: StoreAction::Store,
        }];
        let label = TimingLabel(
            t3dd_collections::intern("gpu.test.effect").unwrap_or_else(|error| panic!("{error:?}")),
        );
        let draw = |vertex_count| DrawArgs {
            vertex_count,
            instance_count: 1,
            first_vertex: 0,
            first_instance: 0,
        };
        let recorded = |split_passes, scopes, nested, resumes| {
            let resized = device
                .timing
                .carry(&crate::settings::timing::GpuTimingSettings {
                    split_passes,
                    scopes,
                    ..Default::default()
                });
            assert!(!resized, "the size of the history unchanged");
            let pass = RenderPassDesc {
                colors: &colors,
                depth: None,
                resumes,
                suspends: true,
            };
            let mut recorder = device
                .begin_render(&pass, &HEADER)
                .unwrap_or_else(|error| panic!("a pass: {error}"));
            if nested {
                recorder.begin_timing(label);
            }
            for _ in 0..3 {
                recorder.begin_timing(label);
                recorder.draw(&draw(0));
                recorder.draw(&draw(3));
                recorder.draw(&draw(3));
                recorder.end_timing();
            }
            if nested {
                recorder.end_timing();
            }
            recorder
                .finish()
                .unwrap_or_else(|error| panic!("the tape: {error}"))
        };
        let outer = TimingScopes::Passes;
        let [off, on] = [false, true].map(|split| recorded(split, outer, false, false));
        assert_eq!(off.cuts_inside().splits(), 0);
        assert_eq!(on.cuts_inside().splits(), 2, "between the three effects");
        assert!(!on.cuts_inside().left_to_next_tape());
        assert_eq!(on.commands(), off.commands() + 2, "a cut each");
        // Inside the range of the whole pass: parted as well, but only when they are recorded.
        for (scopes, splits) in [(outer, 0), (TimingScopes::Labels, 2)] {
            let nested = recorded(true, scopes, true, false);
            assert_eq!(nested.cuts_inside().splits(), splits, "{scopes:?}");
            assert!(!nested.cuts_inside().left_to_next_tape());
        }
        // The first range of a tape that resumes the pass is parted from the draws of the tape before.
        for (split, splits) in [(false, 0), (true, 3)] {
            let resumed = recorded(split, outer, false, true);
            assert_eq!(resumed.cuts_inside().splits(), splits, "resumed, {split}");
        }
    }

    #[test]
    fn tape_pool_exhausted_refuses_the_pass() {
        let device = device_of(CHUNKS_LOWEST);
        let range = BufferRange {
            buffer: BufferRef::Upload,
            offset: 0,
            bytes: 4,
        };
        // One tape holds every chunk but one; the next pass outgrows that one.
        let per_chunk = fills_per_chunk();
        let held = copy_tape(&device, &HEADER, |holder| {
            for value in 0..per_chunk * (CHUNKS_LOWEST - 1) {
                holder.fill_buffer(range, value);
            }
        });
        let mut refused = device
            .begin_copy(&HEADER)
            .unwrap_or_else(|error| panic!("a pass: {error}"));
        let asked = per_chunk * 2;
        for value in 0..asked {
            refused.fill_buffer(range, value);
        }
        // The whole pass is refused, never half of it, with the commands it lost.
        let lost = asked - per_chunk;
        assert_eq!(
            refused.finish().map(|tape| tape.commands()),
            Err(GpuError::TapeFull {
                dropped: lost,
                chunks: CHUNKS_LOWEST,
            })
        );
        // Its chunk came back: only the first tape holds chunks; the chunk it missed is
        // counted.
        let counts = device.tape_chunks();
        assert_eq!((counts.free, counts.refused), (1, 1));
        drop(held);
        assert_eq!(device.tape_chunks().free, counts.chunks);
    }

    #[test]
    fn tape_records_without_allocation() {
        let device = device_of(CHUNKS_LOWEST);
        let range = BufferRange {
            buffer: BufferRef::Upload,
            offset: 0,
            bytes: 256,
        };
        let cuts = [SyncCut::Stages {
            before: StageMask::COPY,
            after: StageMask::FRAGMENT,
            before_access: AccessMask::COPY_WRITE,
            after_access: AccessMask::SHADER_READ,
        }];
        assert!(device.begin_upload_region(0).is_ok());
        let mark = [9_u8; 16];
        let mut ranges = ranges_of(&device, 64 * 16, 1);
        let marked = ranges
            .take_range(16, 16)
            .unwrap_or_else(|| panic!("a range"));
        let mut round = 0_u8;
        // A range of timing around the pass, and one inside it: interned before the count.
        let label = TimingLabel(
            t3dd_collections::intern("gpu.test.recorded")
                .unwrap_or_else(|error| panic!("{error:?}")),
        );
        let mut record = || {
            let mut recorder = device
                .begin_copy(&HEADER)
                .unwrap_or_else(|error| panic!("a pass: {error}"));
            recorder.begin_timing(label);
            recorder.begin_timing(label);
            // An upload, its writer lent in place.
            let sent = recorder.upload(mark.len(), &mut |bytes| {
                assert!(bytes.write(0, &mark).is_ok());
            });
            assert!(sent.is_ok());
            // A range written anew, sent through the ring by its copy.
            round = round.wrapping_add(1);
            assert_eq!(ranges.write(marked, 0, &[round; 16]), Ok(()));
            assert_eq!(recorder.send_ranges(&mut ranges), Ok(()));
            assert_eq!(ranges.pending_bytes(), 0);
            // Some chunks of the reservoir, crossed.
            for value in 0..300 {
                recorder.fill_buffer(range, value);
                recorder.cuts(&cuts);
                recorder.dispatch([value, 1, 1]);
                let pushed = recorder.push_data(&[1, 2, 3, 4, 5]);
                assert!(pushed.is_ok());
            }
            recorder.end_timing();
            recorder.end_timing();
            recorder
                .finish()
                .unwrap_or_else(|error| panic!("the tape: {error}"))
        };
        // Warm: the first pass of the thread.
        drop(record());
        let counted = t3dd_base::test_support::allocations_of!(|| {
            for _ in 0..10 {
                let tape = record();
                assert!(tape.words() > 0);
            }
        });
        assert_eq!(counted, 0);
    }

    /// `a_tape_that_reads_the_ring_is_not_kept` (G-R3.7): a tape whose pass took a span of the upload
    /// ring, and names it by no command, is refused at its keeping, as one that copies from it: the
    /// region is written again for the next images. The same tape without the span is kept. Fault
    /// seen failing: the mark taken out of `upload_span`.
    #[test]
    fn a_tape_that_reads_the_ring_is_not_kept() {
        let device = device(&DeviceOptions::default());
        device.serve_upload_ring(false);
        assert!(device.begin_upload_region(0).is_ok());
        let recorded = |read: bool| {
            let mut pass = device
                .begin_compute(&HEADER)
                .unwrap_or_else(|error| panic!("a pass: {error}"));
            let block = pass
                .upload(64, &mut |_| {})
                .unwrap_or_else(|error| panic!("an upload: {error}"));
            if read {
                let span = pass
                    .upload_span(&block)
                    .unwrap_or_else(|error| panic!("a span: {error}"));
                assert_eq!(u64::from(span.offset), block.offset);
            }
            pass.dispatch([1, 1, 1]);
            pass.finish()
                .unwrap_or_else(|error| panic!("a tape: {error}"))
        };
        assert_eq!(
            recorded(true).keep().map(|_| ()),
            Err(GpuError::KeptTapeNamesUploadRing)
        );
        assert_eq!(recorded(false).keep().map(|_| ()), Ok(()));
    }

    /// `reading_the_ring_allocates_nothing_once_warm` (G-R3.8): once a first pass ran, uploads and
    /// the spans a shader reads them by allocate nothing. Fault seen failing: a list of spans made
    /// at each reading.
    #[test]
    fn reading_the_ring_allocates_nothing_once_warm() {
        let device = device(&DeviceOptions::default());
        device.serve_upload_ring(false);
        assert!(device.begin_upload_region(0).is_ok());
        let record = || {
            let mut pass = device
                .begin_compute(&HEADER)
                .unwrap_or_else(|error| panic!("a pass: {error}"));
            for _ in 0..100 {
                let block = pass
                    .upload(16, &mut |_| {})
                    .unwrap_or_else(|error| panic!("an upload: {error}"));
                let span = pass
                    .upload_span(&block)
                    .unwrap_or_else(|error| panic!("a span: {error}"));
                assert!(pass.push_data(&span.offset.to_le_bytes()).is_ok());
            }
            pass.finish()
                .unwrap_or_else(|error| panic!("a tape: {error}"))
        };
        // Warm: the first pass of the thread.
        drop(record());
        let counted = t3dd_base::test_support::allocations_of!(|| {
            for _ in 0..10 {
                drop(record());
            }
        });
        assert_eq!(counted, 0);
    }

    /// The words of pushed bytes packed one by one, each in a word of zeros: the reference the
    /// packing by full words must match.
    fn pushed_words_one_by_one(bytes: &[u8]) -> Vec<u32> {
        bytes
            .chunks(WORD_LEN)
            .map(|word| {
                let mut packed = [0_u8; WORD_LEN];
                packed[..word.len()].copy_from_slice(word);
                u32::from_le_bytes(packed)
            })
            .collect()
    }

    #[test]
    fn pushed_words_are_those_packed_one_by_one() {
        const LONGEST: usize = 17;
        // Contents of all kinds: zeros, all ones, counting, and a mix of high and low bits.
        let contents: [fn(usize) -> u8; 4] = [
            |_| 0,
            |_| u8::MAX,
            |at| u8::try_from(at + 1).unwrap_or(0),
            |at| u8::try_from((at * 37 + 11) % 256).unwrap_or(0),
        ];
        let mut tried = 0_usize;
        for content in contents {
            for length in 0..=LONGEST {
                let bytes: Vec<u8> = (0..length).map(content).collect();
                let mut packed = Vec::new();
                pushed_words(&bytes, |word| packed.push(word));
                assert_eq!(
                    packed,
                    pushed_words_one_by_one(&bytes),
                    "the words of {bytes:?}"
                );
                tried += 1;
            }
        }
        // Every content at every length from 0 to LONGEST.
        assert_eq!(tried, contents.len() * (LONGEST + 1));
    }

    #[test]
    fn pushed_data_over_its_block_is_refused() {
        let device = device_of(CHUNKS_LOWEST);
        let mut recorder = device
            .begin_compute(&HEADER)
            .unwrap_or_else(|error| panic!("a pass: {error}"));
        let block = vec![7_u8; usize::try_from(PUSH_DATA_BYTES).unwrap_or(0)];
        assert!(recorder.push_data(&block).is_ok());
        let over = vec![7_u8; block.len() + 1];
        assert!(matches!(
            recorder.push_data(&over),
            Err(GpuError::OutOfBounds { .. })
        ));
        let tape = recorder
            .finish()
            .unwrap_or_else(|error| panic!("the tape: {error}"));
        assert_eq!(tape.commands(), 1);
    }

    #[test]
    fn an_upload_takes_its_exact_bytes_from_the_region_of_its_image() {
        let device = device_of(CHUNKS_LOWEST);
        assert!(device.begin_upload_region(0).is_ok());
        let mut recorder = device
            .begin_copy(&HEADER)
            .unwrap_or_else(|error| panic!("a pass: {error}"));
        let mut written = 0;
        let range = recorder
            .upload(10, &mut |slice| written = slice.len())
            .unwrap_or_else(|error| panic!("an upload: {error}"));
        assert_eq!(written, 10);
        assert_eq!(range.buffer, BufferRef::Upload);
        assert_eq!(range.bytes, 10);
        // A region not open refuses: the pass of another image.
        let mut other = device
            .begin_copy(&PassHeader {
                region: PassRegion::image(1),
                ..HEADER
            })
            .unwrap_or_else(|error| panic!("a pass: {error}"));
        assert!(matches!(
            other.upload(10, &mut |_| {}),
            Err(GpuError::UsageMismatch { .. })
        ));
    }

    /// The refusals of the work outside an image, each with its code, changing nothing. The
    /// refusals of the submission outside an image and of the lease join them with the
    /// submission.
    #[test]
    fn background_refusals_are_named() {
        let device = device_of(CHUNKS_LOWEST);
        let ring = device.upload_ring();
        assert_eq!(ring.background_regions(), 1, "the default: one region");
        // A background region is opened by this layer alone, never by an image.
        let background = ring.regions();
        assert_eq!(
            device.begin_upload_region(background),
            Err(GpuError::UsageMismatch {
                what: "the opening of a background region by an image",
            })
        );
        // Past the background regions, the ring has no region.
        assert!(matches!(
            device.begin_upload_region(background + 1),
            Err(GpuError::OutOfBounds { .. })
        ));
        // A pass without a region refuses any upload, and says why.
        let mut without = device
            .begin_copy(&PassHeader {
                region: PassRegion::without(),
                ..HEADER
            })
            .unwrap_or_else(|error| panic!("a pass: {error}"));
        let mut lent = false;
        assert_eq!(
            without.upload(10, &mut |_| lent = true),
            Err(GpuError::UsageMismatch {
                what: "an upload in a pass without a region",
            })
        );
        assert!(!lent);
        drop(without);
        background_submissions_refuse_by_name(&device);
    }

    /// The refusals of a submission outside an image, each with its code, nothing encoded and
    /// the lease kept leased; then a ticket read after the cases of its queue were taken again.
    fn background_submissions_refuse_by_name(device: &GpuDevice) {
        use t3dd_base::HasErrorCode;

        use crate::model::error::codes;
        use crate::queue::timeline::TimelinePoint;
        use crate::submit::{BackgroundState, BackgroundSubmit};

        let header = |queue, region| PassHeader {
            queue,
            region,
            ..HEADER
        };
        let tape_of = |device: &GpuDevice, header: &PassHeader<'_>| {
            device
                .begin_copy(header)
                .and_then(PassRecorder::finish)
                .unwrap_or_else(|error| panic!("a tape: {error}"))
        };
        let submit = |tapes: &[&CommandTape],
                      waits: &[TimelinePoint],
                      lease: Option<&mut crate::BackgroundRegion<'_>>| {
            device
                .submit_background(QueueRole::Main, tapes, waits, lease)
                .map(|_| ())
                .map_err(|error| error.code())
        };
        let _ = device.serve_upload_ring(false);
        let mut lease = device
            .begin_background_region()
            .unwrap_or_else(|error| panic!("a lease: {error}"));
        let main = device.queues().native(QueueRole::Main);
        let before = device.last_submitted(main);
        let other = device_of(CHUNKS_LOWEST);
        let foreign = tape_of(&other, &header(QueueRole::Main, PassRegion::without()));
        let copy_queue = tape_of(device, &header(QueueRole::Copy, PassRegion::without()));
        let leased = tape_of(device, &header(QueueRole::Main, lease.pass_region()));
        let not_submitted = TimelinePoint {
            role: QueueRole::Main,
            value: before + 1,
        };
        assert_eq!(submit(&[&foreign], &[], None), Err(codes::WRONG_DEVICE));
        assert_eq!(
            submit(&[&copy_queue], &[], None),
            Err(codes::USAGE_MISMATCH)
        );
        // A tape of the region of a lease, given without it.
        assert_eq!(submit(&[&leased], &[], None), Err(codes::USAGE_MISMATCH));
        assert_eq!(
            submit(&[&leased], &[not_submitted], Some(&mut lease)),
            Err(codes::WAIT_NOT_SUBMITTED)
        );
        assert_eq!(device.last_submitted(main), before, "nothing encoded");
        // Refused, the lease stays leased: given again, it is spent by its submission, and an
        // upload into it is refused from then on.
        assert_eq!(submit(&[&leased], &[], Some(&mut lease)), Ok(()));
        let mut spent = device
            .begin_copy(&header(QueueRole::Main, lease.pass_region()))
            .unwrap_or_else(|error| panic!("a pass: {error}"));
        assert!(matches!(
            spent.upload(4, &mut |_| {}),
            Err(GpuError::UsageMismatch { .. })
        ));
        drop(spent);
        // A ticket read once its case was taken again: `gpu.pools.max_per_queue` deposits later.
        let realization = crate::retire::tests::reference(device);
        realization.hold_token(main, true);
        let Ok(BackgroundSubmit::Queued(ticket)) =
            device.submit_background(QueueRole::Main, &[], &[], None)
        else {
            panic!("queued behind the held token");
        };
        realization.hold_token(main, false);
        device.drain_every_queue();
        assert!(matches!(
            device.background_state(ticket),
            Ok(BackgroundState::Submitted(_))
        ));
        for _ in 0..DeviceOptions::default().tapes.pools.max_per_queue {
            assert_eq!(submit(&[], &[], None), Ok(()));
        }
        assert_eq!(
            device
                .background_state(ticket)
                .map_err(|error| error.code()),
            Err(codes::STALE_HANDLE)
        );
    }

    /// Holds every free chunk of `device` in recorders that wrote nothing.
    fn hold_every_chunk(device: &GpuDevice) -> Vec<PassRecorder<'_>> {
        (0..device.tape_chunks().free)
            .map(|_| {
                device
                    .begin_copy(&HEADER)
                    .unwrap_or_else(|error| panic!("a pass: {error}"))
            })
            .collect()
    }

    #[test]
    fn an_empty_reservoir_grows_at_the_next_service_point() {
        let device = device_of(CHUNKS_LOWEST);
        let range = BufferRange {
            buffer: BufferRef::Upload,
            offset: 0,
            bytes: 4,
        };
        let pass = || {
            let mut recorder = device
                .begin_copy(&HEADER)
                .unwrap_or_else(|error| panic!("a pass: {error}"));
            recorder.fill_buffer(range, 1);
            recorder.finish().map(|tape| tape.commands())
        };
        let holders = hold_every_chunk(&device);
        assert!(matches!(pass(), Err(GpuError::TapeFull { .. })));
        // The service point grows the reservoir by one segment, counted; the same pass is
        // written.
        assert!(device.serve_tapes());
        let grown = device.tape_chunks();
        assert_eq!((grown.chunks, grown.grown), (2 * CHUNKS_LOWEST, 1));
        assert_eq!(pass(), Ok(1));
        // Nothing refused since: the next service point grows nothing.
        assert!(!device.serve_tapes());
        drop(holders);
        assert_eq!(device.tape_chunks().free, 2 * CHUNKS_LOWEST);
    }

    #[test]
    fn a_tape_written_across_a_growth_reads_back_whole() {
        let device = device_of(CHUNKS_LOWEST);
        let range = BufferRange {
            buffer: BufferRef::Upload,
            offset: 0,
            bytes: 4,
        };
        // The tape starts on the last chunk of the opening.
        let mut holders = hold_every_chunk(&device);
        let mut across = holders
            .pop()
            .unwrap_or_else(|| panic!("a chunk of the opening"));
        let per_chunk = fills_per_chunk();
        for value in 0..per_chunk {
            across.fill_buffer(range, value);
        }
        // A pass refused, then the growth; the tape goes on into the chunks of the new segment.
        let refused = device
            .begin_copy(&HEADER)
            .unwrap_or_else(|error| panic!("a pass: {error}"));
        assert!(refused.finish().is_err());
        assert!(device.serve_tapes());
        let fills = per_chunk * 3;
        for value in per_chunk..fills {
            across.fill_buffer(range, value);
        }
        let tape = across
            .finish()
            .unwrap_or_else(|error| panic!("the tape: {error}"));
        assert_eq!(tape.commands(), fills);
        let mut read = tape.read();
        for value in 0..fills {
            let Some((Opcode::FillBuffer, mut words)) = read.next() else {
                panic!("the fill {value}");
            };
            assert_eq!(words.range().map(|(_, offset, _)| offset), Some(0));
            assert_eq!(words.word(), value);
        }
        assert!(read.next().is_none());
        drop(holders);
    }

    #[test]
    fn an_image_of_its_worst_tapes_is_never_refused() {
        use crate::settings::memory::GpuFlightSettings;
        use crate::settings::tape::{GpuTapeSettings, WorstImage, chunks_rule};
        let worst = WorstImage {
            commands: GpuTapeSettings::COMMANDS_PER_IMAGE_DEFAULT,
            tapes: GpuTapeSettings::TAPES_PER_IMAGE_DEFAULT,
            images: GpuFlightSettings::IMAGES_IN_FLIGHT_CAPACITY_DEFAULT,
        };
        // No tape kept: its chunks would hide a rule that forgets the end of each tape.
        let device = device_of(chunks_rule(worst, CHUNK_BYTES_LOWEST, 0));
        let per_tape = worst.commands / worst.tapes;
        let typical = crate::tape::format::TYPICAL_COMMAND_WORDS;
        // Every image in flight records its worst tapes, none given back.
        let mut tapes = Vec::new();
        for _ in 0..worst.images {
            for _ in 0..worst.tapes {
                let mut recorder = device
                    .begin_copy(&HEADER)
                    .unwrap_or_else(|error| panic!("a pass: {error}"));
                for _ in 0..per_tape {
                    recorder.command(Opcode::Cuts, typical - 1, |sink| {
                        for _ in 1..typical {
                            sink.word(0);
                        }
                    });
                }
                tapes.push(recorder.finish());
            }
        }
        assert!(tapes.iter().all(Result::is_ok));
        assert_eq!(device.tape_chunks().refused, 0);
    }

    #[test]
    fn a_transient_target_is_refused_outside_its_pass() {
        use crate::backend::objects::NativeQueue;
        use crate::backend::submit::{
            BatchKind, BatchList, NativeBatch, SkipReason, SubmitBackend,
        };
        use crate::memory::kinds::{MemoryKind, TextureDesc, TextureUsage};
        use crate::retire::tests::texture_desc;
        use crate::tape::format::{ColorAttachment, LoadAction, StoreAction, TextureRegion};
        let device = device_of(CHUNKS_LOWEST);
        let held = || device.objects.textures.held_count();
        let before = held();
        let transient = TextureUsage::RENDER_TARGET.with(TextureUsage::TRANSIENT);
        // Read by a shader, or out of device memory: refused, no case taken.
        for (usage, kind) in [
            (
                transient.with(TextureUsage::SHADER_READ),
                MemoryKind::Device,
            ),
            (
                transient.with(TextureUsage::COPY_SOURCE),
                MemoryKind::Device,
            ),
            (TextureUsage::TRANSIENT, MemoryKind::Device),
            (transient, MemoryKind::Upload),
        ] {
            let desc = TextureDesc {
                usage,
                kind,
                ..texture_desc(16)
            };
            assert!(
                matches!(
                    device.create_texture(&desc, None),
                    Err(GpuError::UsageMismatch { .. })
                ),
                "{usage:?} in {kind:?}"
            );
            assert_eq!(held(), before);
        }
        // A render target alone, in device memory: made, and named transient.
        let made = texture_of(&device, [16, 16], transient);
        assert_eq!(
            transient.words().collect::<Vec<_>>(),
            ["render_target", "transient"]
        );
        // A pass that stores it: skipped and counted at its encoding, nothing recorded.
        let colors = [ColorAttachment {
            target: TextureRegion::corner(made),
            load: LoadAction::DontCare,
            store: StoreAction::Store,
        }];
        let pass = RenderPassDesc {
            colors: &colors,
            depth: None,
            resumes: false,
            suspends: false,
        };
        let tape = device
            .begin_render(&pass, &HEADER)
            .and_then(PassRecorder::finish)
            .unwrap_or_else(|error| panic!("a pass that stores its target: {error}"));
        let mut batch = NativeBatch::empty(BatchKind::Image, NativeQueue(0));
        let report = crate::retire::tests::reference(&device).encode(
            &[&tape],
            &device.handles(),
            0,
            crate::HeadCuts::NONE,
            &mut batch,
        );
        assert_eq!(report.refused, None);
        assert_eq!(report.commands, 0);
        assert_eq!(report.skipped[SkipReason::Faulty.rank()], 1);
        assert!(matches!(
            report.first_skip,
            Some(GpuError::UsageMismatch { .. })
        ));
        let mut list = BatchList::with_capacity(1);
        assert!(list.push(batch).is_ok());
        assert_eq!(
            crate::retire::tests::reference(&device).discard(&mut list),
            Ok(())
        );
        assert!(device.destroy(DeviceObject::Texture(made)).is_ok());
    }

    #[test]
    fn a_render_pass_without_attachment_is_refused() {
        let device = device_of(CHUNKS_LOWEST);
        let pass = RenderPassDesc {
            colors: &[],
            depth: None,
            resumes: false,
            suspends: false,
        };
        assert!(matches!(
            device.begin_render(&pass, &HEADER),
            Err(GpuError::InvalidDescription { .. })
        ));
    }

    #[test]
    fn a_command_longer_than_a_chunk_refuses_its_tape() {
        use crate::memory::kinds::TextureUsage;
        use crate::tape::format::{ColorAttachment, LoadAction, StoreAction, TextureRegion};
        let device = device_of(CHUNKS_LOWEST);
        let target = texture_of(&device, [16, 16], TextureUsage::RENDER_TARGET);
        let color = ColorAttachment {
            target: TextureRegion::corner(target),
            load: LoadAction::DontCare,
            store: StoreAction::Store,
        };
        let free = device.tape_chunks().free;
        let recorded = |count: u32| {
            let colors = vec![color; widen(count)];
            let pass = RenderPassDesc {
                colors: &colors,
                depth: None,
                resumes: false,
                suspends: false,
            };
            device
                .begin_render(&pass, &HEADER)
                .and_then(PassRecorder::finish)
        };
        let limit = (CHUNK_BYTES_LOWEST / WORD_BYTES - LINK_WORDS - 1).min(MAX_COMMAND_WORDS);
        let most = (limit - BEGIN_RENDER_WORDS) / ATTACHMENT_WORDS;
        // As many attachments as a command holds: the pass opened whole.
        let tape = recorded(most).unwrap_or_else(|error| panic!("a pass: {error}"));
        assert_eq!(tape.commands(), 1);
        drop(tape);
        // One more: its opening never dropped alone, the tape refused, its chunk given back.
        assert!(matches!(
            recorded(most + 1),
            Err(GpuError::TapeFull { dropped: 1, .. })
        ));
        assert_eq!(device.tape_chunks().free, free, "its chunk given back");
    }

    /// The copies between buffers of `tape`: of each, the offset in its target and its bytes.
    fn copies_of(tape: &CommandTape) -> Vec<(u64, u64)> {
        tape.read()
            .filter(|(opcode, _)| *opcode == Opcode::CopyBuffer)
            .filter_map(|(_, mut words)| {
                let (_, _, bytes) = words.range()?;
                words.handle()?;
                Some((words.wide(), bytes))
            })
            .collect()
    }

    /// A buffer of ranges of `bytes` on `device`, cut in at most `ranges` ranges.
    fn ranges_of(device: &GpuDevice, bytes: u64, ranges: u32) -> RangeBuffer {
        device
            .create_range_buffer(&buffer_desc(bytes), ranges)
            .unwrap_or_else(|error| panic!("a buffer of ranges: {error}"))
    }

    #[test]
    fn the_range_sender_takes_what_the_region_holds() {
        let device = device_of(CHUNKS_LOWEST);
        let step = device.upload_align();
        let region = device.upload_ring().region_bytes();
        // Room enough that the sub-allocator finds both ranges in its classes.
        let mut ranges = ranges_of(&device, 64 * step, 4);
        let taken = |range: Option<crate::memory::range_buffer::RangeId>| {
            range.unwrap_or_else(|| panic!("a range"))
        };
        // The ranges aligned on a power of two that divides the copy step.
        let align = 1 << step.trailing_zeros();
        // A span smaller than the room, half a step its range rounds up to a step, then one of
        // ten steps.
        let small = taken(ranges.take_range(step / 2, align));
        let large = taken(ranges.take_range(10 * step, align));
        let marked = step + 10 * step;
        assert_eq!(ranges.pending_bytes(), marked);
        assert!(device.begin_upload_region(0).is_ok());
        // The region keeps three steps; the small span leaves two.
        assert!(
            device
                .take_upload_chunk(0, region - 3 * step, &mut |_| {})
                .is_ok()
        );
        let mut recorder = device
            .begin_copy(&HEADER)
            .unwrap_or_else(|error| panic!("a pass: {error}"));
        assert_eq!(recorder.send_ranges(&mut ranges), Ok(()));
        // The small span whole; two steps of the large one, never refused for its size.
        assert_eq!(ranges.pending_bytes(), 8 * step);
        // Less than a step left: nothing taken, nothing written, the span in its place.
        assert_eq!(recorder.send_ranges(&mut ranges), Ok(()));
        assert_eq!(ranges.pending_bytes(), 8 * step);
        let tape = recorder
            .finish()
            .unwrap_or_else(|error| panic!("a tape: {error}"));
        assert_eq!(
            copies_of(&tape),
            [(small.offset(), step), (large.offset(), 2 * step)],
            "each copy at the offset of its span"
        );
        // An empty reservoir of chunks: `gpu.tape_full`, the span whole, the tape not refused.
        let device = device_of(CHUNKS_LOWEST);
        assert!(device.begin_upload_region(0).is_ok());
        let mut ranges = ranges_of(&device, 64 * step, 1);
        taken(ranges.take_range(step, align));
        let holders: Vec<PassRecorder<'_>> = (1..CHUNKS_LOWEST)
            .map(|_| {
                device
                    .begin_copy(&HEADER)
                    .unwrap_or_else(|error| panic!("a pass: {error}"))
            })
            .collect();
        let mut recorder = device
            .begin_copy(&HEADER)
            .unwrap_or_else(|error| panic!("a pass: {error}"));
        let fill = BufferRange {
            buffer: BufferRef::Upload,
            offset: 0,
            bytes: 4,
        };
        for value in 0..fills_per_chunk() {
            recorder.fill_buffer(fill, value);
        }
        assert!(matches!(
            recorder.send_ranges(&mut ranges),
            Err(GpuError::TapeFull { .. })
        ));
        assert_eq!(ranges.pending_bytes(), step, "the span stays whole");
        let tape = recorder
            .finish()
            .unwrap_or_else(|error| panic!("the tape is not refused: {error}"));
        assert_eq!(tape.commands(), fills_per_chunk());
        drop(holders);
        // A render pass: refused before any send.
        let target = texture_of(
            &device,
            [4, 4],
            crate::memory::kinds::TextureUsage::RENDER_TARGET,
        );
        let colors = [crate::tape::format::ColorAttachment {
            target: crate::tape::format::TextureRegion::corner(target),
            load: crate::tape::format::LoadAction::DontCare,
            store: crate::tape::format::StoreAction::DontCare,
        }];
        let mut render = device
            .begin_render(
                &RenderPassDesc {
                    colors: &colors,
                    depth: None,
                    resumes: false,
                    suspends: false,
                },
                &HEADER,
            )
            .unwrap_or_else(|error| panic!("a render pass: {error}"));
        assert!(matches!(
            render.send_ranges(&mut ranges),
            Err(GpuError::UsageMismatch { .. })
        ));
        assert_eq!(ranges.pending_bytes(), step);
        let tape = render
            .finish()
            .unwrap_or_else(|error| panic!("a tape: {error}"));
        assert!(copies_of(&tape).is_empty(), "no copy in a render pass");
    }

    #[test]
    fn declared_accesses_ride_the_tape() {
        use crate::memory::kinds::{DeviceObject, TextureUsage};
        let device = device_of(CHUNKS_LOWEST);
        let buffer = device
            .create_buffer(&buffer_desc(64), None)
            .unwrap_or_else(|error| panic!("a buffer: {error}"));
        let texture = texture_of(&device, [4, 4], TextureUsage::COPY_DESTINATION);
        let accesses = [
            DeclaredAccess {
                resource: DeviceObject::Buffer(buffer),
                stages: StageMask::COPY,
                accesses: AccessMask::COPY_READ,
                writes: false,
            },
            DeclaredAccess {
                resource: DeviceObject::Texture(texture),
                stages: StageMask::COPY,
                accesses: AccessMask::COPY_WRITE,
                writes: true,
            },
            DeclaredAccess {
                resource: DeviceObject::Buffer(buffer),
                stages: StageMask::COMPUTE.with(StageMask::FRAGMENT),
                accesses: AccessMask::SHADER_READ,
                writes: false,
            },
        ];
        let range = BufferRange {
            buffer: BufferRef::Buffer(buffer),
            offset: 0,
            bytes: 4,
        };
        let recorded = |accesses: &[DeclaredAccess]| {
            let mut recorder = device.begin_copy(&PassHeader { accesses, ..HEADER })?;
            recorder.fill_buffer(range, 7);
            recorder.finish()
        };
        // Three accesses, read back as written; the commands after them, as recorded.
        let tape = recorded(&accesses).unwrap_or_else(|error| panic!("a tape: {error}"));
        assert_eq!(tape.accesses().collect::<Vec<_>>(), accesses);
        assert_eq!(tape.commands(), 1);
        let read: Vec<Opcode> = tape.read().map(|(opcode, _)| opcode).collect();
        assert_eq!(read, [Opcode::FillBuffer]);
        // None declared: nothing read.
        let tape = recorded(&[]).unwrap_or_else(|error| panic!("a tape: {error}"));
        assert_eq!(tape.accesses().count(), 0);
        assert_eq!(tape.read().count(), 1);
        // More than a command holds: the opening is refused, nothing kept.
        let free = device.tape_chunks().free;
        let limit = (CHUNK_BYTES_LOWEST / WORD_BYTES - LINK_WORDS - 1).min(MAX_COMMAND_WORDS);
        let past = widen(limit / ACCESS_WORDS + 1);
        let many = vec![accesses[0]; past];
        assert!(matches!(recorded(&many), Err(GpuError::TapeFull { .. })));
        assert_eq!(device.tape_chunks().free, free, "its chunk given back");
        // As many as a command holds: written whole.
        let most = vec![accesses[1]; past - 1];
        let tape = recorded(&most).unwrap_or_else(|error| panic!("a tape: {error}"));
        assert_eq!(tape.accesses().collect::<Vec<_>>(), most);
    }

    #[test]
    fn a_read_past_its_case_is_refused_at_the_recording() {
        use crate::memory::kinds::{TextureFormat, TextureUsage};
        use crate::readback::ReadSource;
        use crate::tape::format::TextureRegion;

        let device = device_of(CHUNKS_LOWEST);
        // `texture_of` makes rgba8 textures.
        let format = TextureFormat::Rgba8Unorm;
        let [width, height] = [3, 2];
        let texture = texture_of(
            &device,
            [width, height],
            TextureUsage::COPY_SOURCE.with(TextureUsage::COPY_DESTINATION),
        );
        let row = u64::from(width) * format.texel_bytes();
        let step = row.next_multiple_of(device.read_row_step());
        assert!(step > row, "a step past the row of texels");
        let source = ReadSource::Texture {
            from: TextureRegion::corner(texture),
            extent: [width, height],
            format,
        };
        let ring_of = |bytes| {
            device
                .create_readback_ring(1, bytes)
                .unwrap_or_else(|error| panic!("a ring of reading back: {error}"))
        };
        // A case that holds the last row packed, (h − 1) × step + row: the reader would receive
        // h × step bytes, so the reading is refused, no case taken.
        let packed = ring_of(u64::from(height - 1) * step + row);
        let whole = ring_of(u64::from(height) * step);
        let mut recorder = device
            .begin_copy(&HEADER)
            .unwrap_or_else(|error| panic!("a pass: {error}"));
        assert!(matches!(
            recorder.read_back(&packed, source),
            Err(GpuError::OutOfBounds { .. })
        ));
        assert_eq!(packed.free_slots(), 1, "no case taken");
        // A case of h × step bytes: the ticket is given.
        let ticket = recorder
            .read_back(&whole, source)
            .unwrap_or_else(|error| panic!("a reading of h × step bytes: {error}"));
        assert_eq!(ticket.bytes(), u64::from(height) * step);
        assert_eq!(whole.free_slots(), 0);
    }
}
