//! The encoding of the passes of drawing and of compute from the tapes
//! (`005-gpu-files-compteurs-coupures-de-sync.md` §3.9 "Ce que l'encodage vérifie en plus";
//! `009-gpu-lectures-gpu-vers-processeur-ex.md` §3.15;
//! `docs/specs/P2-fenetre-carte-graphique-et-affichage/010-carte-graphique/042-gpu-suite-metal-pont-l1-frontiere-metal.md`
//! §14, lot `metal-dessin`; spec `331-carte-graphique-metal-dessin-et-calcul` points 7 to 10): the
//! render pass with its targets and its depth, the pose of a pipeline and of its state of depth,
//! the pushed data, the draw, the indirect draw of one draw, the dispatch, direct and indirect; and
//! the test of the bit of the encoding, the resources a command names against what its pass
//! declares.
//!
//! A tape is one pass. Its declaration is read once, at its start, into the room of its batch
//! (the accesses of the declared entry of a list, `gpu.tape.tapes_per_image` times
//! `gpu.validate.declared_per_pass`, reserved with the cases of the batches; a tape that declares
//! more live buffers and textures than the whole place is skipped whole, as on the reference): the boundary is
//! given it just before its pass opens, for the targets and the arguments of that pass, and the
//! copies are tested against it here. A render
//! pass opens at its first command; a pass of compute at its first command that needs one, and
//! again after a copy, which ends it at the boundary, with the pipeline and the pushed data the
//! tape posed; either ends with its tape. A copy inside a render pass, and a pipeline in a pass not
//! of its sort, are skipped, as on the reference. A card by tiles takes no cut between the draws of a
//! render pass: a cut recorded before the first draw is written before the pass; a cut that holds a
//! later draw back ends the pass, is written, and the pass opens again on what it stored; each is
//! also kept for the end of the pass, for the passes after. The
//! pushed data of a command is a slice of the upload ring, taken as every upload is, in the region
//! of the tape: its bytes written once, never copied again on the processor, its address posed by
//! the boundary in the table of its pass. The ranges of timing are marked between two encoders
//! (`crate::timing`). Nothing here waits, locks or allocates.

use core::num::NonZeroU32;

use t3dd_base::RawHandle;
use t3dd_gpu::{
    ARGUMENTS_OFF_THEIR_WORD, ARGUMENTS_WITHOUT_INDIRECT, ATTACHMENT_WITHOUT_TARGET_USE, BufferId,
    BufferUsage, CHANNELS, COMPUTE_PIPELINE_OUTSIDE_ITS_PASS, CommandTape, CommandWords,
    DECLARED_ACCESSES_TABLE, DRAW_ARGS_BYTES, DRAW_WITHOUT_PIPELINE, DeviceObject, DrawStart,
    EXTENT_AXES, GROUP_AXES, GpuError, GpuValidateSettings, HandleKind, HandleTable, HandleWord,
    INDIRECT_ALIGN, LoadAction, Opcode, PIPELINE_ON_ANOTHER_OBJECT, PLACE_FIELDS, PassKind,
    PassKinds, PassRegion, RENDER_PIPELINE_OUTSIDE_ITS_PASS, RenderCounts, RenderCuts,
    SKIPPED_OUTSIDE_ITS_RESOURCE, SkipReason, SkippedCommand, SyncCut, TapeReader, TextureId,
    TextureUsage, TimestampMark, TimingLabel, Untimed, UploadBytes, check_clear, check_inside,
    faulty_command, misused_command,
};
use t3dd_metal_bridge as bridge;

use crate::device::MetalDevice;
use crate::encode_base::{encoded_kinds, later, skip};
use crate::memory::NO_RING;
use crate::pipeline::{PipelinePose, RenderPose};
use crate::table::{Native, widen};
use crate::timing::BatchMarks;

// For the tests, by the encodings of this thread: the cut given to the boundary at each split of a
// render pass; the one given before each render pass a tape opens, none when nothing holds it back;
// and whether the next pass opened again is refused, once.
#[cfg(test)]
std::thread_local! {
    pub(crate) static SPLITS: core::cell::RefCell<Vec<bridge::Cut>> =
        const { core::cell::RefCell::new(Vec::new()) };
    pub(crate) static ENTRIES: core::cell::RefCell<Vec<Option<bridge::Cut>>> =
        const { core::cell::RefCell::new(Vec::new()) };
    pub(crate) static CONTINUED: core::cell::Cell<u32> = const { core::cell::Cell::new(0) };
    pub(crate) static REFUSE_REOPENING: core::cell::Cell<bool> =
        const { core::cell::Cell::new(false) };
}

/// Fixed (structure): the bit of the second word of a render pass that says it goes on from the
/// tape before, as the recorder writes it.
const RESUMES: u32 = 1;
/// Fixed (structure): the bit that says it goes on in the next tape.
const SUSPENDS: u32 = 1 << 1;

/// Fixed (format): the bytes of the arguments of a dispatch, a count of groups per axis, one word
/// each.
const DISPATCH_BYTES: u64 = GROUP_AXES as u64 * INDIRECT_ALIGN;

/// Fixed (format): the nearest and the farthest depths of the viewport a pipeline is posed with.
const DEPTH_RANGE: [f32; 2] = [0.0, 1.0];

/// A target of a render pass, resolved: its slot and its extent, its load and whether it is
/// stored.
#[derive(Debug, Clone, Copy)]
struct Target {
    slot: bridge::NativeSlot,
    extent: [u32; EXTENT_AXES],
    load: LoadAction,
    stored: bool,
}

/// The pass a tape opened, as its encoding goes.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub(crate) enum OpenPass {
    /// None yet.
    #[default]
    None,
    /// A render pass on targets of `extent` texels.
    Render {
        /// The width and the height of its targets.
        extent: [u32; EXTENT_AXES],
    },
    /// A pass of compute.
    Compute,
}

/// What a command may make of a resource its pass declares.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Wanted {
    /// Read it.
    Read,
    /// Write it.
    Write,
}

/// What a tape posed, posed again in its pass opened again: a pass of compute after a copy, a
/// render pass after the cut that split it.
#[derive(Debug, Clone, Copy, Default)]
struct Posed {
    /// The pipeline of compute posed last.
    compute: Option<bridge::NativeSlot>,
    /// The render pipeline posed last in the render pass, and how. Each draw is refused without it
    /// before the boundary, as on the reference (spec
    /// `331-carte-graphique-metal-dessin-et-calcul` point 12).
    render: Option<(bridge::NativeSlot, RenderPose)>,
    /// The block of pushed data bound last.
    push: Option<bridge::PushData>,
}

/// A render pass a tape left open for the next tape of its batch, which goes on with it: neither
/// stored nor loaded between the two.
#[derive(Debug)]
pub(crate) struct CarriedPass {
    extent: [u32; EXTENT_AXES],
    /// What the tapes of the pass kept for its end: the cut, then the marks of timing.
    held_cut: Option<bridge::Cut>,
    marks_kept: Option<(u32, u32)>,
}

/// How a tape shares its render pass with the tapes beside it in its batch.
#[derive(Debug, Default)]
pub(crate) struct PassShare {
    /// The pass the tape before left open for this one.
    pub(crate) carried: Option<CarriedPass>,
    /// Whether the next tape goes on in the pass this one ends with: it is left open.
    pub(crate) left_open: bool,
    /// Whether the last tape that goes on in the pass this one opens suspends it for a pass of its
    /// own: the pass stores its targets for it.
    pub(crate) stores: bool,
}

/// What the encoding of one tape keeps from one command to the next: its pass, its region of the
/// upload ring, its declaration, its resources named as the boundary names them, and what it
/// refuses, posed or keeps for the end of its pass.
#[derive(Debug)]
pub(crate) struct TapeEncoding<'r> {
    /// The pass it opened, or went on with.
    pass: OpenPass,
    /// The pass it shares with the tapes beside it.
    share: PassShare,
    /// The sort of its pass, as its recorder wrote it.
    kind: PassKind,
    /// The region of the upload ring its pushed data is taken from, as its header names it.
    region: PassRegion,
    /// The accesses it declares, in the room of its batch; read when `tested`.
    declared: &'r mut Vec<bridge::AccessEntry>,
    /// Whether it declares anything: a pass that declares nothing is not tested.
    tested: bool,
    /// Why the rest of the tape is skipped: its declaration past its room, or refused by the
    /// boundary as its pass opened. No command after runs unchecked.
    refused: Option<SkippedCommand>,
    /// What it posed.
    posed: Posed,
    /// The cuts recorded inside its open render pass, joined, written once the pass ends.
    held_cut: Option<bridge::Cut>,
    /// What its recorder counted of the cuts inside its render pass, then the same rule followed
    /// again, command by command, once the pass is open.
    recorded_cuts: RenderCuts,
    cuts: RenderCuts,
    /// The words of its `BeginRender`, read again when a cut splits its render pass.
    begin: Option<CommandWords<'r>>,
    /// The marks of timing of its batch, its own after those of the tapes before; its batch holds
    /// them again once the tape ends.
    pub(crate) marks: BatchMarks,
    /// Its ranges of timing whose beginning is marked, not their end.
    ranges_open: u32,
    /// The marks recorded before the first draw of its render pass, written before it opened, not
    /// reached yet.
    marks_ahead: u32,
    /// The marks recorded inside its open render pass, written once its encoder ends: the first
    /// place of their chain, and how many.
    marks_kept: Option<(u32, u32)>,
    /// The ranges open whose beginning is among the marks kept: closed before the encoder ends,
    /// they are not timed.
    begins_kept: u32,
}

impl<'r> TapeEncoding<'r> {
    /// Why the commands left of the tape are skipped, if they are.
    pub(crate) const fn refused(&self) -> Option<SkippedCommand> {
        self.refused
    }

    /// A command of copy was encoded, or refused, in the tape, or a mark of timing written: the
    /// boundary ends an open pass of compute for it, so the next command of compute opens it again.
    pub(crate) fn copy_ends_compute(&mut self) {
        if self.pass == OpenPass::Compute {
            self.pass = OpenPass::None;
        }
    }

    /// `Ok` when a draw may be encoded: a render pipeline posed in its open render pass; the draw
    /// skipped otherwise (`gpu.invalid_description`), as on the reference.
    fn posed_for_draw(&self) -> Result<(), SkippedCommand> {
        if self.posed.render.is_some() {
            Ok(())
        } else {
            Err(faulty_command(DRAW_WITHOUT_PIPELINE))
        }
    }

    /// Goes on in the render pass `carried`, which the tape before left open.
    fn goes_on_in(&mut self, carried: CarriedPass) {
        let CarriedPass {
            extent,
            held_cut,
            marks_kept,
        } = carried;
        self.pass = OpenPass::Render { extent };
        self.held_cut = held_cut;
        self.marks_kept = marks_kept;
    }

    /// Whether its render pass is open: a cut is then kept for its end.
    pub(crate) fn in_render_pass(&self) -> bool {
        matches!(self.pass, OpenPass::Render { .. })
    }

    /// Notes `cut`, recorded inside the open render pass, for the draws left in it.
    pub(crate) fn note_cut(&mut self, cut: &SyncCut) {
        self.cuts.cut(cut);
    }

    /// The cut kept no longer holds back the render passes: what it orders for them is written.
    fn draws_released(&mut self) {
        self.held_cut = self.held_cut.and_then(|held| {
            let after = held.after.without(PassKinds::RENDER);
            (!after.is_empty()).then_some(bridge::Cut { after, ..held })
        });
    }

    /// Keeps `cut`, recorded inside the open render pass, for the end of the pass: the boundary
    /// writes no cut inside a render pass. Its stages, before and after, are already widened to
    /// their sorts of pass, which orders more, never less; it waits for the render passes only if it
    /// was recorded so: a split adds them, its next part alone needs them.
    pub(crate) fn hold_cut(&mut self, cut: bridge::Cut) {
        self.held_cut = Some(match self.held_cut {
            Some(held) => bridge::Cut {
                before: held.before.with(cut.before),
                after: held.after.with(cut.after),
            },
            None => cut,
        });
    }

    /// `Ok` when a command may make `wanted` of the resource its tape names `word`, which the
    /// boundary names `slot`: always in a pass that declared nothing; written, the resource
    /// declared written; read, declared read, or written by a pass that also reads it. The command
    /// skipped otherwise, by `gpu.access_undeclared` naming the resource. The upload ring is never
    /// declared: a pass reads there what it wrote itself, in the region its header names, before its
    /// batch leaves. One pass over the accesses the pass declares.
    pub(crate) fn check(
        &self,
        word: HandleWord,
        slot: bridge::NativeSlot,
        wanted: Wanted,
    ) -> Result<(), SkippedCommand> {
        let own_uploads = word.kind == HandleKind::Upload && matches!(wanted, Wanted::Read);
        if !self.tested || own_uploads {
            return Ok(());
        }
        let allowed = self
            .declared
            .iter()
            .filter(|access| access.resource == slot)
            .any(|access| match wanted {
                Wanted::Write => access.write,
                Wanted::Read => !access.write || access.access.intersects(t3dd_gpu::DECLARED_READS),
            });
        if allowed {
            Ok(())
        } else {
            Err(undeclared(word))
        }
    }
}

/// The skip of a command that names `word` its pass does not declare as it uses it.
fn undeclared(word: HandleWord) -> SkippedCommand {
    let resource = NonZeroU32::new(word.generation)
        .map(|generation| RawHandle::new(word.index, generation))
        .and_then(|raw| match word.kind {
            HandleKind::Buffer => Some(DeviceObject::Buffer(BufferId::from_raw(raw))),
            HandleKind::Texture => Some(DeviceObject::Texture(TextureId::from_raw(raw))),
            HandleKind::Pipeline | HandleKind::Accel | HandleKind::Upload => None,
        });
    (SkipReason::Faulty, GpuError::AccessUndeclared { resource })
}

/// The skip of a command the boundary refused, its resource named when the boundary says the
/// pass does not declare it.
fn skip_naming(word: HandleWord, error: bridge::BridgeError) -> SkippedCommand {
    match error {
        bridge::BridgeError::AccessUndeclared { .. } => undeclared(word),
        other => skip(other),
    }
}

/// The handle word of a resource a pass declares; none for what no command names directly.
fn word_of(resource: DeviceObject) -> Option<HandleWord> {
    let (kind, raw) = match resource {
        DeviceObject::Buffer(buffer) => (HandleKind::Buffer, buffer.raw()),
        DeviceObject::Texture(texture) => (HandleKind::Texture, texture.raw()),
        _ => return None,
    };
    Some(HandleWord {
        kind,
        index: raw.index(),
        generation: raw.generation().get(),
    })
}

/// A side of a target in texels as Metal takes it in a viewport: a float, exact for every side up
/// to 2^24 texels, past the largest side of a texture of any device.
fn side_as_float(side: u32) -> f32 {
    side as f32
}

/// A part of a render pass, split by its cuts or recorded in several tapes: whether a part comes
/// before it, and after it.
#[derive(Debug, Clone, Copy)]
struct RenderPart {
    again: bool,
    goes_on: bool,
}

impl RenderPart {
    /// The actions of the boundary on a target recorded `load` and `stored`: every part but the
    /// first loads what the one before stored; every part but the last stores the target, whatever
    /// the pass says, for the next one to load.
    const fn actions(self, load: LoadAction, stored: bool) -> (bridge::LoadOp, bridge::StoreOp) {
        let load = if self.again {
            bridge::LoadOp::Load
        } else {
            load_op(load)
        };
        (load, store_op(stored || self.goes_on))
    }
}

/// The action of the boundary at the start of a pass for `load`.
const fn load_op(load: LoadAction) -> bridge::LoadOp {
    match load {
        LoadAction::Load => bridge::LoadOp::Load,
        LoadAction::Clear(_) => bridge::LoadOp::Clear,
        LoadAction::DontCare => bridge::LoadOp::DontCare,
    }
}

/// The action of the boundary at the end of a pass: stored or not.
const fn store_op(stored: bool) -> bridge::StoreOp {
    if stored {
        bridge::StoreOp::Store
    } else {
        bridge::StoreOp::DontCare
    }
}

/// The colour a clear writes, as the boundary takes it: none for another load.
fn clear_of(load: LoadAction) -> [f32; CHANNELS] {
    match load {
        LoadAction::Clear(colour) => colour,
        LoadAction::Load | LoadAction::DontCare => [0.0; CHANNELS],
    }
}

/// The words of the `BeginRender` that opens `tape`, after its declaration: none for a tape that
/// does another command first.
fn opening(tape: &CommandTape) -> Option<CommandWords<'_>> {
    let (opcode, words) = tape
        .read()
        .find(|(opcode, _)| *opcode != Opcode::Accesses)?;
    (opcode == Opcode::BeginRender).then_some(words)
}

/// Whether the tape `next` can go on in the pass the tape `before` it in its batch leaves open: the
/// first suspends the pass the second resumes, on the same targets and with the same stores, and
/// no cut stands between their draws, nor splits the pass of the second: it would end the pass. No
/// allocation; a tape that suspends nothing costs one test.
pub(crate) fn shares_pass(before: &CommandTape, next: &CommandTape) -> bool {
    let ending = before.cuts_inside();
    // A tape that resumes has no entry of its own: a cut before its first draw splits it.
    if !ending.suspends() || ending.left_to_next_tape() || next.cuts_inside().splits() > 0 {
        return false;
    }
    let (Some(mut ours), Some(mut theirs)) = (opening(before), opening(next)) else {
        return false;
    };
    let counts = ours.word();
    if counts != theirs.word() {
        return false;
    }
    if ours.word() & SUSPENDS == 0 || theirs.word() & RESUMES == 0 {
        return false;
    }
    let counts = RenderCounts::from_word(counts);
    (0..counts.colors().saturating_add(counts.depth())).all(|_| {
        match (ours.attachment(), theirs.attachment()) {
            // The load is that of the first tape alone: the others go on.
            (Some((ours, _, our_store)), Some((theirs, _, their_store))) => {
                ours == theirs && our_store == their_store
            }
            _ => false,
        }
    })
}

impl MetalDevice {
    /// Begins the encoding of `tape`: its declaration read into `room`, each resource gone left out
    /// (a command that names it is skipped by its handle first); given to the boundary just before
    /// its pass of drawing or of compute opens. The room holds the accesses of the declared entry
    /// of a list
    /// (`docs/specs/P3-rendu-3d-editeur-et-personnages/331-carte-graphique-metal-dessin-et-calcul/001-carte-graphique-metal-dessin-et-calcul.md`),
    /// the place the passes of a list share: one pass may take it whole. It never grows: a live
    /// resource found past it refuses the whole tape (`gpu.table_full`, naming
    /// `gpu.validate.declared_per_pass`), each command skipped and counted, no access left out of
    /// the test, as the reference refuses it (spec `331-carte-graphique-metal-dessin-et-calcul`
    /// point 10). The room is empty when the boundary does not check the declared accesses: nothing
    /// is tested then.
    pub(crate) fn begin_tape<'r>(
        &self,
        tape: &'r CommandTape,
        handles: &HandleTable<'_>,
        room: &'r mut Vec<bridge::AccessEntry>,
        share: PassShare,
    ) -> TapeEncoding<'r> {
        room.clear();
        let mut tested = false;
        let mut refused = None;
        if room.capacity() > 0 {
            for access in tape.accesses() {
                tested = true;
                let Some(word) = word_of(access.resource) else {
                    continue;
                };
                let resource = self
                    .named(handles, word)
                    .ok()
                    .and_then(|held| held.as_deref().and_then(Native::bridge_slot));
                if let Some(resource) = resource {
                    // Past the room only when the room and the bound of the recording part.
                    if room.len() == room.capacity() {
                        refused = Some(faulty_command(GpuError::TableFull {
                            table: DECLARED_ACCESSES_TABLE,
                            capacity: t3dd_base::saturated_u32(room.capacity()),
                            setting: GpuValidateSettings::DECLARED_PER_PASS_NAME,
                        }));
                        break;
                    }
                    room.push(bridge::AccessEntry {
                        resource,
                        stages: access.stages,
                        access: access.accesses,
                        write: access.writes,
                    });
                }
            }
        }
        TapeEncoding {
            pass: OpenPass::None,
            share,
            kind: tape.kind(),
            region: tape.header().region,
            declared: room,
            tested,
            refused,
            posed: Posed::default(),
            held_cut: None,
            recorded_cuts: tape.cuts_inside(),
            cuts: RenderCuts::opened(false, false),
            begin: None,
            marks: BatchMarks::default(),
            ranges_open: 0,
            marks_ahead: 0,
            marks_kept: None,
            begins_kept: 0,
        }
    }

    /// Marks `mark` in the batch of the tape: written now, between two encoders, or, inside the
    /// open render pass, kept for its end. Nothing on a device that gives no time of the card. A
    /// mark without a free place is counted, never a command skipped: the drawing is whole.
    fn mark(
        &self,
        batch: &mut bridge::NativeBatch,
        state: &mut TapeEncoding<'_>,
        mut mark: TimestampMark,
    ) {
        let Ok(times) = &self.timing else {
            return;
        };
        state.ranges_open = match mark {
            TimestampMark::Begin(_) => state.ranges_open.saturating_add(1),
            TimestampMark::End | TimestampMark::EndUntimed(_) => {
                state.ranges_open.saturating_sub(1)
            }
        };
        if state.in_render_pass() {
            match mark {
                TimestampMark::Begin(_) => state.begins_kept += 1,
                // Its beginning is kept too: both are written at the same place.
                TimestampMark::End if state.begins_kept > 0 => {
                    state.begins_kept -= 1;
                    mark = TimestampMark::EndUntimed(Untimed::InsideRenderPass);
                }
                TimestampMark::End | TimestampMark::EndUntimed(_) => {}
            }
        }
        let Some(place) = times.take_place(&mut state.marks, mark) else {
            return;
        };
        let passes_timed = times.passes_timed();
        if !passes_timed {
            batch.ask_times();
        }
        if state.in_render_pass() {
            let (first, count) = state.marks_kept.unwrap_or((place, 0));
            state.marks_kept = Some((first, count + 1));
            return;
        }
        if passes_timed {
            state.copy_ends_compute();
            self.write_mark(batch, place);
        }
    }

    /// Has the card write its clock in `place`. Refused by the boundary, which never happens for a
    /// place of its heap between two encoders, the place is read unwritten, and counted lost.
    fn write_mark(&self, batch: &mut bridge::NativeBatch, place: u32) {
        let _ = batch.write_timestamp(self.bridge(), place);
    }

    /// Writes the marks kept from inside the render pass, its encoder just ended.
    fn write_marks_kept(&self, batch: &mut bridge::NativeBatch, state: &mut TapeEncoding<'_>) {
        state.begins_kept = 0;
        let (Ok(times), Some((mut place, count))) = (&self.timing, state.marks_kept.take()) else {
            return;
        };
        if !times.passes_timed() {
            return;
        }
        for _ in 0..count {
            self.write_mark(batch, place);
            place = times.next_of(place);
        }
    }

    /// Writes the marks of the render pass about to open recorded before its first draw, among the
    /// commands `after` its `BeginRender` (`TapeReader::marks_ahead`): written before the pass, a
    /// range that holds the draws times it whole. The commands before that draw are read again, in a
    /// tape that times alone.
    pub(crate) fn write_marks_ahead(
        &self,
        after: &TapeReader<'_>,
        batch: &mut bridge::NativeBatch,
        state: &mut TapeEncoding<'_>,
    ) {
        // Inside the pass a tape goes on with, no mark can be written before its draws: each is
        // kept as it is reached.
        if self.timing.is_err() || state.refused.is_some() || state.share.carried.is_some() {
            return;
        }
        for mark in after.marks_ahead() {
            self.mark(batch, state, mark);
            state.marks_ahead += 1;
        }
    }

    /// Gives the declaration of the tape to the boundary for the pass about to open: the boundary
    /// takes it at the opening, or lets it go with a pass refused, so that nothing armed outlives
    /// the tape. Refused, the rest of the tape is skipped by the refusal.
    fn arm(
        &self,
        batch: &mut bridge::NativeBatch,
        state: &mut TapeEncoding<'_>,
    ) -> Result<(), SkippedCommand> {
        if !state.tested {
            return Ok(());
        }
        batch
            .declare_pass(self.bridge(), state.declared)
            .map_err(|error| {
                let refused = skip(error);
                state.refused = Some(refused);
                refused
            })
    }

    /// Ends the pass the tape opened, if any; writes the marks of timing kept from inside its
    /// render pass, and the ends its commands skipped left out, so that no range of it stays open
    /// over the next tape; then writes the cut kept from inside its render pass: refused by the
    /// boundary, its skip. The render pass the next tape goes on with is left open and given back,
    /// with what it keeps for its end; so is the one a tape skipped whole did not go on with.
    pub(crate) fn end_tape(
        &self,
        batch: &mut bridge::NativeBatch,
        state: &mut TapeEncoding<'_>,
    ) -> Result<Option<CarriedPass>, SkippedCommand> {
        if let Some(carried) = state.share.carried.take() {
            state.goes_on_in(carried);
        }
        if let (OpenPass::Render { extent }, true) = (state.pass, state.share.left_open) {
            // Kept for the end of the pass, as every mark inside it.
            for _ in 0..state.ranges_open {
                self.mark(batch, state, TimestampMark::End);
            }
            return Ok(Some(CarriedPass {
                extent,
                held_cut: state.held_cut.take(),
                marks_kept: state.marks_kept.take(),
            }));
        }
        match state.pass {
            OpenPass::Render { .. } => batch.end_render(),
            OpenPass::Compute => batch.end_compute(),
            OpenPass::None => {}
        }
        state.pass = OpenPass::None;
        self.write_marks_kept(batch, state);
        for _ in 0..state.ranges_open {
            self.mark(batch, state, TimestampMark::End);
        }
        if let Some(cut) = state.held_cut {
            batch.cut(self.bridge(), &cut).map_err(skip)?;
        }
        Ok(None)
    }

    /// Encodes one command of drawing or of compute into `batch`.
    pub(crate) fn encode_drawing<'r>(
        &self,
        handles: &HandleTable<'_>,
        opcode: Opcode,
        mut words: CommandWords<'r>,
        batch: &mut bridge::NativeBatch,
        state: &mut TapeEncoding<'r>,
    ) -> Result<(), SkippedCommand> {
        if state.in_render_pass() && t3dd_gpu::draws(opcode, words) {
            match state.cuts.draw() {
                DrawStart::Goes => {}
                DrawStart::First => state.draws_released(),
                DrawStart::Splits => self.split_render_pass(handles, batch, state)?,
            }
        }
        match opcode {
            Opcode::BeginRender => {
                state.begin = Some(words);
                self.begin_render(handles, words, batch, state)
            }
            Opcode::SetPipeline => {
                let word = words.handle().ok_or(SKIPPED_OUTSIDE_ITS_RESOURCE)?;
                self.set_pipeline(handles, word, batch, state)
            }
            Opcode::PushData => self.push_data(handles, words, batch, state),
            Opcode::Draw => {
                state.posed_for_draw()?;
                let call = bridge::DrawCall {
                    vertex_count: words.word(),
                    instance_count: words.word(),
                    first_vertex: words.word(),
                    first_instance: words.word(),
                };
                batch.draw(&call).map_err(skip)
            }
            Opcode::DrawOneIndirect => {
                let (word, buffer, offset) = self.indirect(handles, words, DRAW_ARGS_BYTES)?;
                state.posed_for_draw()?;
                batch
                    .draw_indirect_one(self.bridge(), buffer, offset)
                    .map_err(|error| skip_naming(word, error))
            }
            Opcode::Dispatch => {
                let groups: [u32; GROUP_AXES] = core::array::from_fn(|_| words.word());
                self.open_compute(batch, state)?;
                batch.dispatch(groups).map_err(skip)
            }
            Opcode::DispatchIndirect => {
                let (word, buffer, offset) = self.indirect(handles, words, DISPATCH_BYTES)?;
                self.open_compute(batch, state)?;
                batch
                    .dispatch_indirect(self.bridge(), buffer, offset)
                    .map_err(|error| skip_naming(word, error))
            }
            // Written before the render pass opened.
            Opcode::BeginTiming | Opcode::EndTiming if state.marks_ahead > 0 => {
                state.marks_ahead -= 1;
                Ok(())
            }
            Opcode::BeginTiming => {
                let label =
                    TimingLabel::from_word(words.word()).ok_or(SKIPPED_OUTSIDE_ITS_RESOURCE)?;
                self.mark(batch, state, TimestampMark::Begin(label));
                Ok(())
            }
            Opcode::EndTiming => {
                self.mark(batch, state, TimestampMark::End);
                Ok(())
            }
            // The draws this lot does not encode
            // (`docs/specs/P2-fenetre-carte-graphique-et-affichage/010-carte-graphique/042-gpu-suite-metal-pont-l1-frontiere-metal.md`
            // §14, lot `metal-L2`): their pipeline first, as the reference checks it, then their
            // path.
            Opcode::DrawIndirect | Opcode::DrawMesh | Opcode::DrawMeshIndirect => {
                state.posed_for_draw()?;
                Err(later(opcode.as_str()))
            }
            _ => Err(later(opcode.as_str())),
        }
    }

    /// The buffer and the offset of the indirect arguments of `bytes` bytes `words` names, in the
    /// order of the reference: the range inside its buffer, the use `INDIRECT`, its offset on a
    /// word, the arguments inside the range. Their declaration is the boundary's.
    fn indirect(
        &self,
        handles: &HandleTable<'_>,
        mut words: CommandWords<'_>,
        bytes: u64,
    ) -> Result<(HandleWord, bridge::NativeSlot, u64), SkippedCommand> {
        let (word, offset, range) = words.range().ok_or(SKIPPED_OUTSIDE_ITS_RESOURCE)?;
        let (buffer, shape) = self.buffer(handles, word)?;
        check_inside(offset, range, shape.bytes)?;
        if !shape.usage.contains(BufferUsage::INDIRECT) {
            return Err(misused_command(ARGUMENTS_WITHOUT_INDIRECT));
        }
        if !offset.is_multiple_of(INDIRECT_ALIGN) {
            return Err(faulty_command(ARGUMENTS_OFF_THEIR_WORD));
        }
        if range < bytes {
            return Err(SKIPPED_OUTSIDE_ITS_RESOURCE);
        }
        Ok((word, buffer, offset))
    }

    /// Ends the open render pass, writes the cut that holds its next draw back from those before,
    /// and opens the pass again on what it stored, what the tape posed posed again. Whatever the cut
    /// recorded waits for, the next part waits for the render passes too: it loads the targets the
    /// part before stores. Refused, the rest of the tape is skipped by the refusal: no draw runs
    /// unordered, or on targets lost.
    #[cold]
    fn split_render_pass(
        &self,
        handles: &HandleTable<'_>,
        batch: &mut bridge::NativeBatch,
        state: &mut TapeEncoding<'_>,
    ) -> Result<(), SkippedCommand> {
        let split = self.reopen_render_pass(handles, batch, state);
        if let Err(refused) = split {
            state.refused = Some(refused);
        }
        split
    }

    /// [`Self::split_render_pass`], its refusal left to its caller.
    fn reopen_render_pass(
        &self,
        handles: &HandleTable<'_>,
        batch: &mut bridge::NativeBatch,
        state: &mut TapeEncoding<'_>,
    ) -> Result<(), SkippedCommand> {
        batch.end_render();
        state.pass = OpenPass::None;
        self.write_marks_kept(batch, state);
        let recorded = state.held_cut.map_or(PassKinds::NONE, |held| held.before);
        let cut = bridge::Cut {
            before: recorded.with(PassKinds::RENDER),
            after: PassKinds::RENDER,
        };
        #[cfg(test)]
        SPLITS.with_borrow_mut(|splits| splits.push(cut));
        batch.cut(self.bridge(), &cut).map_err(skip)?;
        state.draws_released();
        #[cfg(test)]
        if REFUSE_REOPENING.take() {
            return Err(skip(bridge::BridgeError::PathBlocked));
        }
        // Kept at the opening of the pass: absent only with it.
        let words = state.begin.ok_or(SKIPPED_OUTSIDE_ITS_RESOURCE)?;
        self.begin_render(handles, words, batch, state)?;
        let Posed { render, push, .. } = state.posed;
        if let (Some((pipeline, pose)), OpenPass::Render { extent }) = (render, state.pass) {
            self.pose_render(batch, pipeline, &pose, extent)?;
        }
        if push.is_some() {
            batch
                .bind(self.bridge(), &bridge::BindAddresses { push })
                .map_err(skip)?;
        }
        Ok(())
    }

    /// Opens the render pass the words of a `BeginRender` describe: each target resolved and
    /// checked, in the order of the reference, before the boundary opens the pass. The cuts
    /// recorded before its first draw are written first, so that its clears and its loads wait
    /// too; a tape that resumes its pass waits for the render passes besides. Split by its cuts or
    /// recorded in several tapes, the pass stores every target until its last part, which alone
    /// stores as recorded; each part but the first loads what the one before stored. A tape that
    /// goes on with the pass the one before left open opens nothing: no target is stored nor
    /// loaded between the two.
    fn begin_render(
        &self,
        handles: &HandleTable<'_>,
        mut words: CommandWords<'_>,
        batch: &mut bridge::NativeBatch,
        state: &mut TapeEncoding<'_>,
    ) -> Result<(), SkippedCommand> {
        let counts = RenderCounts::from_word(words.word());
        let flags = words.word();
        let resumes = flags & RESUMES != 0;
        let suspends = flags & SUSPENDS != 0;
        if state.share.carried.is_some() {
            return self.continue_render(batch, state, suspends);
        }
        let reopened = state.cuts.splits() > 0;
        // The pass left open holds the tapes that go on with it: it stores as recorded, unless the
        // last of them suspends it for a pass of its own, in another batch or behind a cut.
        let part = RenderPart {
            again: resumes || reopened,
            goes_on: state.share.stores || state.cuts.splits() < state.recorded_cuts.splits(),
        };
        let count = widen(counts.colors());
        if count > bridge::APPLE_COLOR_TARGETS_PER_PASS || counts.depth() > 1 {
            return Err(faulty_command(GpuError::OutOfBounds {
                what: "colour attachments past the targets of a pass",
            }));
        }
        // On the stack: the first target fills every place, each next one its own.
        let mut colors: Option<
            [bridge::ColorAttachmentDesc; bridge::APPLE_COLOR_TARGETS_PER_PASS],
        > = None;
        let mut extent = None;
        for index in 0..count {
            let target = self.target(handles, &mut words, false)?;
            let (load, store) = part.actions(target.load, target.stored);
            let color = bridge::ColorAttachmentDesc {
                texture: target.slot,
                load,
                store,
                clear: clear_of(target.load).map(f64::from),
            };
            if let Some(place) = colors
                .get_or_insert([color; bridge::APPLE_COLOR_TARGETS_PER_PASS])
                .get_mut(index)
            {
                *place = color;
            }
            extent.get_or_insert(target.extent);
        }
        let depth = if counts.depth() == 1 {
            let target = self.target(handles, &mut words, true)?;
            extent.get_or_insert(target.extent);
            let [clear_depth, ..] = clear_of(target.load);
            let (load, store) = part.actions(target.load, target.stored);
            Some(bridge::DepthAttachmentDesc {
                texture: target.slot,
                load,
                store,
                clear_depth,
                clear_stencil: 0,
            })
        } else {
            None
        };
        let targets = bridge::RenderTargets {
            colors: colors
                .as_ref()
                .and_then(|colors| colors.get(..count))
                .unwrap_or(&[]),
            depth,
            resumes: false,
            suspends: false,
        };
        if !reopened {
            state.cuts = RenderCuts::opened(resumes, suspends);
            let mut before = encoded_kinds(state.recorded_cuts.entry());
            if resumes {
                before = before.with(PassKinds::RENDER);
            }
            let cut = (!before.is_empty()).then_some(bridge::Cut {
                before,
                after: PassKinds::RENDER,
            });
            #[cfg(test)]
            ENTRIES.with_borrow_mut(|entries| entries.push(cut));
            if let Some(cut) = cut {
                batch.cut(self.bridge(), &cut).map_err(skip)?;
            }
        }
        self.arm(batch, state)?;
        batch.begin_render(self.bridge(), &targets).map_err(skip)?;
        state.pass = OpenPass::Render {
            extent: extent.unwrap_or_default(),
        };
        Ok(())
    }

    /// Goes on in the render pass the tape before left open, under the declaration of this tape and
    /// with nothing posed: the draws follow those before in their order, without a store nor a load
    /// of the targets. Refused, the tape is skipped and the pass stays open for the next one.
    fn continue_render(
        &self,
        batch: &mut bridge::NativeBatch,
        state: &mut TapeEncoding<'_>,
        suspends: bool,
    ) -> Result<(), SkippedCommand> {
        self.arm(batch, state)?;
        batch.continue_render(self.bridge()).map_err(skip)?;
        #[cfg(test)]
        CONTINUED.set(CONTINUED.get() + 1);
        if let Some(carried) = state.share.carried.take() {
            state.goes_on_in(carried);
        }
        state.cuts = RenderCuts::opened(true, suspends);
        Ok(())
    }

    /// The next target of a render pass in `words`: its slot and its extent, its load and whether
    /// it is stored; a target of colour (`depth` false) or of depth, a render target of its one
    /// level and its one layer, resident.
    fn target(
        &self,
        handles: &HandleTable<'_>,
        words: &mut CommandWords<'_>,
        depth: bool,
    ) -> Result<Target, SkippedCommand> {
        let ((target, place), load, stored) =
            words.attachment().ok_or(SKIPPED_OUTSIDE_ITS_RESOURCE)?;
        let texture = self.texture(handles, target)?;
        if !texture.usage.contains(TextureUsage::RENDER_TARGET) {
            return Err(faulty_command(ATTACHMENT_WITHOUT_TARGET_USE));
        }
        check_clear(texture.format, load)?;
        if texture.format.is_depth() != depth {
            return Err(misused_command(if depth {
                "a depth attachment of a colour format"
            } else {
                "a colour attachment of a depth format"
            }));
        }
        if place != [0; PLACE_FIELDS] {
            return Err(later("attachment_place"));
        }
        // An allocation of its own named before the service point that makes it resident.
        if !self.bridge().is_ready(texture.slot).map_err(skip)? {
            return Err((SkipReason::NotResidentYet, GpuError::NotResidentYet));
        }
        Ok(Target {
            slot: texture.slot,
            extent: texture.extent,
            load,
            stored,
        })
    }

    /// Opens a pass of compute for the commands of a tape of compute that needs one: once, and
    /// again after a copy ended it, its declaration given again, the pipeline and the pushed data
    /// the tape posed posed again.
    fn open_compute(
        &self,
        batch: &mut bridge::NativeBatch,
        state: &mut TapeEncoding<'_>,
    ) -> Result<(), SkippedCommand> {
        if state.pass != OpenPass::None || state.kind != PassKind::Compute {
            return Ok(());
        }
        self.arm(batch, state)?;
        batch.begin_compute(self.bridge()).map_err(skip)?;
        state.pass = OpenPass::Compute;
        let Posed { compute, push, .. } = state.posed;
        if let Some(pipeline) = compute {
            batch
                .set_compute_pipeline(self.bridge(), pipeline)
                .map_err(skip)?;
        }
        if push.is_some() {
            batch
                .bind(self.bridge(), &bridge::BindAddresses { push })
                .map_err(skip)?;
        }
        Ok(())
    }

    /// Poses the pipeline `word` names: a render pipeline with its state of depth and its
    /// rasterizer over its whole targets, or a pipeline of compute, each in a pass of its sort
    /// alone; in another, skipped (`gpu.usage_mismatch`), as the reference does.
    fn set_pipeline(
        &self,
        handles: &HandleTable<'_>,
        word: HandleWord,
        batch: &mut bridge::NativeBatch,
        state: &mut TapeEncoding<'_>,
    ) -> Result<(), SkippedCommand> {
        let (native, pose) = match self.named_as(handles, word, "pipeline")?.as_deref() {
            Some(Native::Pipeline { slot, pose }) => (*slot, *pose),
            _ => return Err(misused_command(PIPELINE_ON_ANOTHER_OBJECT)),
        };
        match pose {
            PipelinePose::Render(pose) => {
                let OpenPass::Render { extent } = state.pass else {
                    return Err(misused_command(RENDER_PIPELINE_OUTSIDE_ITS_PASS));
                };
                // A pipeline whose pose is skipped leaves the one posed before.
                self.pose_render(batch, native, &pose, extent)?;
                state.posed.render = Some((native, pose));
                Ok(())
            }
            PipelinePose::Compute => {
                if state.kind != PassKind::Compute {
                    return Err(misused_command(COMPUTE_PIPELINE_OUTSIDE_ITS_PASS));
                }
                self.open_compute(batch, state)?;
                batch
                    .set_compute_pipeline(self.bridge(), native)
                    .map_err(skip)?;
                state.posed.compute = Some(native);
                Ok(())
            }
        }
    }

    /// Poses the render pipeline `native` as `pose` says in the open render pass, over the whole of
    /// its targets of `extent` texels.
    fn pose_render(
        &self,
        batch: &mut bridge::NativeBatch,
        native: bridge::NativeSlot,
        pose: &RenderPose,
        [width, height]: [u32; EXTENT_AXES],
    ) -> Result<(), SkippedCommand> {
        batch
            .set_render_pipeline(self.bridge(), native, pose.depth)
            .map_err(skip)?;
        let [near, far] = DEPTH_RANGE;
        batch
            .set_raster(&bridge::RasterState {
                cull: pose.cull,
                front: pose.front,
                viewport: [
                    0.0,
                    0.0,
                    side_as_float(width),
                    side_as_float(height),
                    near,
                    far,
                ],
                scissor: [0, 0, width, height],
                depth_bias: pose.bias,
            })
            .map_err(skip)
    }

    /// Binds the block of pushed data the words of a `PushData` carry: a slice of the upload ring
    /// taken as every upload is, once the layer finds the region the header of the tape names in
    /// the state its pass expects (a region of an image open, a lease not spent); the words written
    /// into it once, its address posed by the boundary for the next draws or dispatches. A slice
    /// refused for want of room is counted to its region, so that the ring grows at the next
    /// service point.
    fn push_data(
        &self,
        handles: &HandleTable<'_>,
        mut words: CommandWords<'_>,
        batch: &mut bridge::NativeBatch,
        state: &mut TapeEncoding<'_>,
    ) -> Result<(), SkippedCommand> {
        let length = words.word();
        self.open_compute(batch, state)?;
        let mut write = |slice: &mut UploadBytes<'_>| words.write_pushed(length, slice);
        // The ring the slice is in, read once with it: a switch of the ring between two readings
        // would name a slice of one ring in another.
        let mut ring = None;
        let offset = handles
            .take_pushed_slice(state.region, u64::from(length), &mut |region, bytes| {
                let (slot, offset) = self.write_upload(region, bytes, &mut write)?;
                ring = Some(slot);
                Ok(offset)
            })
            .map_err(faulty_command)?;
        // Given with every slice taken: absent only with the ring, refused before.
        let ring = ring.ok_or(faulty_command(NO_RING))?;
        let push = Some(bridge::PushData {
            ring,
            offset,
            bytes: length,
        });
        batch
            .bind(self.bridge(), &bridge::BindAddresses { push })
            .map_err(skip)?;
        state.posed.push = push;
        Ok(())
    }
}

/// Whether `opcode` is a command of drawing or of compute, encoded here.
pub(crate) const fn is_drawing(opcode: Opcode) -> bool {
    matches!(
        opcode,
        Opcode::BeginRender
            | Opcode::SetPipeline
            | Opcode::PushData
            | Opcode::Draw
            | Opcode::DrawIndirect
            | Opcode::DrawOneIndirect
            | Opcode::DrawMesh
            | Opcode::DrawMeshIndirect
            | Opcode::Dispatch
            | Opcode::DispatchIndirect
            | Opcode::BuildAccel
            | Opcode::BeginTiming
            | Opcode::EndTiming
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    /// `a_part_of_a_split_pass_hands_its_targets_to_the_next` (spec
    /// `331-carte-graphique-metal-dessin-et-calcul` point 20): a target cleared and not stored is
    /// stored by every part but the last, and loaded by every part but the first; a pass in one
    /// part does as recorded. Fault seen failing: each part storing as the pass says.
    #[test]
    fn a_part_of_a_split_pass_hands_its_targets_to_the_next() {
        use bridge::{LoadOp, StoreOp};
        let clear = LoadAction::Clear([0.0; CHANNELS]);
        for (again, goes_on, expected) in [
            (false, false, (LoadOp::Clear, StoreOp::DontCare)),
            (false, true, (LoadOp::Clear, StoreOp::Store)),
            (true, true, (LoadOp::Load, StoreOp::Store)),
            (true, false, (LoadOp::Load, StoreOp::DontCare)),
        ] {
            let part = RenderPart { again, goes_on };
            assert_eq!(part.actions(clear, false), expected, "{part:?}");
        }
    }
}
