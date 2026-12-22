//! The part of the contract of a backend that encodes the command tapes into native batches,
//! submits them, keeps the native form of a kept tape, waits for the values of the queues and
//! reads back to the processor. A native batch is owned by the realization, in a case it
//! reserves at the opening of the device; this crate holds only a handle to it
//! (`NativeBatch`), never copied, so that a batch is submitted or discarded once. Every method
//! is one indirect call of the one trait object of the device, and none has a default body: a
//! realization that forgets one does not compile.

use core::num::NonZeroU32;

use t3dd_base::{ErrorCode, NanoDuration};
pub use t3dd_gpu_words::BatchKind;

use crate::backend::objects::{NativeQueue, NativeSlot, NativeWait};
use crate::handle_table::HandleTable;
use crate::memory::kinds::{DeviceObject, TextureFormat};
use crate::model::error::{GpuError, codes};
use crate::queue::{QueueMap, QueueRole};
use crate::retire::widen;
use crate::tape::cut::PassKinds;
use crate::tape::cut::{AccessMask, StageMask, SyncCut};
use crate::tape::format::{EXTENT_AXES, FILL_ALIGN, LoadAction};
use crate::tape::recorder::CommandTape;
use crate::watch::ReserveCount;

/// A handle to a native batch, held in a case of the realization: the case, its generation,
/// the device, the native queue and the kind. Empty (no generation), nothing is encoded and
/// nothing is to submit or discard. The realization compares the device first
/// (`gpu.wrong_device`), then the generation of the case (`gpu.stale_handle`), before any
/// native call; the generation of a case changes each time the case is given back (a batch
/// submitted or discarded), so that a handle from before names it no more.
///
/// # A native batch is handed once
///
/// It is neither `Copy` nor `Clone`: a batch has one owner and one end, submitted or
/// discarded once, which the type holds at compilation.
///
/// ```compile_fail,E0277
/// fn copied<T: Clone>() {}
/// copied::<t3dd_gpu::NativeBatch>();
/// ```
#[must_use]
#[derive(PartialEq, Eq, Debug)]
pub struct NativeBatch {
    case: u32,
    generation: Option<NonZeroU32>,
    device: u32,
    queue: NativeQueue,
    kind: BatchKind,
}

/// Fixed (structure): a native batch takes 20 bytes, the size the design gives its cases.
const _: () = assert!(size_of::<NativeBatch>() == 20);

impl NativeBatch {
    /// An empty batch of `kind`, for `queue`: what the layer makes before `encode`.
    pub(crate) const fn empty(kind: BatchKind, queue: NativeQueue) -> Self {
        Self {
            case: 0,
            generation: None,
            device: 0,
            queue,
            kind,
        }
    }

    /// What it is for.
    pub const fn kind(&self) -> BatchKind {
        self.kind
    }

    /// The native queue it is submitted on.
    pub const fn queue(&self) -> NativeQueue {
        self.queue
    }

    /// Whether nothing is encoded in it.
    pub const fn is_empty(&self) -> bool {
        self.generation.is_none()
    }

    /// Makes it name the case `case` of the generation `generation`, of the device `device`:
    /// the realization calls it on an empty batch only.
    ///
    /// # Errors
    ///
    /// `gpu.usage_mismatch` on a batch filled already: never two native batches behind one
    /// handle; nothing changes.
    pub fn fill(&mut self, case: u32, generation: NonZeroU32, device: u32) -> Result<(), GpuError> {
        if !self.is_empty() {
            return Err(GpuError::UsageMismatch {
                what: "a native batch filled twice",
            });
        }
        self.case = case;
        self.generation = Some(generation);
        self.device = device;
        Ok(())
    }

    /// Its case, the generation of the case and its device, left in it, or `None` when it is
    /// empty: what the realization checks before it executes anything.
    pub const fn named(&self) -> Option<(u32, NonZeroU32, u32)> {
        match self.generation {
            Some(generation) => Some((self.case, generation, self.device)),
            None => None,
        }
    }

    /// Empties it: its case, the generation of the case and its device, or `None` when it was
    /// empty.
    pub fn take(&mut self) -> Option<(u32, NonZeroU32, u32)> {
        self.generation
            .take()
            .map(|generation| (self.case, generation, self.device))
    }
}

/// A kept form in a list of batches: it runs after the `before` first batches of the list, in
/// the same submission.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct KeptEntry {
    /// The batches of the list that run before it.
    pub before: u32,
    /// Its native object.
    pub slot: NativeSlot,
}

/// The native batches of one submission and the kept forms among them, in their order, in a
/// list whose capacity is reserved off the frame (`gpu.pools.max_per_queue` batches,
/// `gpu.kept.max_tapes` kept entries) and that never grows. Two lists exchange by
/// `core::mem::swap`, without allocation.
#[derive(Debug)]
pub struct BatchList {
    batches: Vec<NativeBatch>,
    kept: Vec<KeptEntry>,
    /// What its passes declare (`docs/specs/P2-fenetre-carte-graphique-et-affichage/010-carte-graphique/005-gpu-files-compteurs-coupures-de-sync.md` §3.9, `docs/specs/P2-fenetre-carte-graphique-et-affichage/010-carte-graphique/001-gpu-sommaire-et-validation.md` lines 1 and 2): it
    /// follows the list through every exchange.
    declared: DeclaredEntry,
}

/// A pass of a declared entry: its name, its true logical queue, and how many accesses and cuts
/// it takes, after those of the passes before it.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct DeclaredPass {
    /// The name of the pass, as its header gives it.
    pub pass: u32,
    /// Its logical queue.
    pub queue: QueueRole,
    /// Its accesses, taken in order from `DeclaredView::uses`.
    pub accesses: u32,
    /// The cuts of its border, taken in order from `DeclaredView::cuts`.
    pub cuts: u32,
    /// The cuts recorded after its commands that change what a texture holds, taken in order from
    /// `DeclaredView::cuts` after those of its border.
    pub changes: u32,
}

/// An access a pass declares, resolved: the handle, to name it and for the verifier; the word of
/// its native object, for the boundary.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct DeclaredUse {
    /// The buffer or the texture.
    pub object: DeviceObject,
    /// The word the boundary of the realization names it by, resolved once at the filling
    /// (`ObjectBackend::boundary_word`); 0 where the boundary judges nothing.
    pub boundary: u64,
    /// The stages that touch it.
    pub stages: StageMask,
    /// The accesses they make.
    pub accesses: AccessMask,
    /// Whether the pass writes it.
    pub writes: bool,
}

/// A wait of a list, by logical queues: `on` waits for `of` at `value`, in the values the
/// boundary signals; [`DeclaredWait::SAME_QUEUE`] when `of` is folded on the native queue of
/// `on`, its wait become the cut at the head.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct DeclaredWait {
    /// The logical queue that waits.
    pub on: QueueRole,
    /// The logical queue waited for.
    pub of: QueueRole,
    /// The value.
    pub value: u64,
}

impl DeclaredWait {
    /// Fixed (format): the value of a wait folded on its own native queue.
    pub const SAME_QUEUE: u64 = u64::MAX;

    /// The wait of `on` for `of` at `value`: `SAME_QUEUE` when both are folded on one native
    /// queue (`docs/specs/P2-fenetre-carte-graphique-et-affichage/010-carte-graphique/001-gpu-sommaire-et-validation.md` line 4).
    pub(crate) fn between(queues: &QueueMap, on: QueueRole, of: QueueRole, value: u64) -> Self {
        let value = if queues.native(on) == queues.native(of) {
            Self::SAME_QUEUE
        } else {
            value
        };
        Self { on, of, value }
    }
}

/// Fixed (structure): the waits of one list at most, each logical queue waiting for each other.
pub const DECLARED_WAITS: usize = QueueRole::COUNT * (QueueRole::COUNT - 1);

/// What the passes of a list declare: four arrays reserved at the opening, never grown, emptied
/// with the list. Each pass takes its accesses and its cuts after those of the passes before it.
#[derive(Debug, Default)]
pub(crate) struct DeclaredEntry {
    passes: Vec<DeclaredPass>,
    uses: Vec<DeclaredUse>,
    cuts: Vec<SyncCut>,
    waits: Vec<DeclaredWait>,
    /// Whether it is that of a kept tape that goes on with the pass of the tape before it.
    part: bool,
}

/// The places of a declared entry, reserved once.
#[derive(Clone, Copy, PartialEq, Eq, Debug, Default)]
pub struct EntryPlaces {
    /// Its passes.
    pub passes: usize,
    /// Its accesses.
    pub uses: usize,
    /// Its cuts.
    pub cuts: usize,
}

/// A declared entry, read: its passes in their order, their accesses and cuts, its waits.
#[derive(Clone, Copy, Debug)]
pub struct DeclaredView<'a> {
    /// Its passes.
    pub passes: &'a [DeclaredPass],
    /// Their accesses, pass after pass.
    pub uses: &'a [DeclaredUse],
    /// Pass after pass, the cuts of its border, then those after its commands that change what a
    /// texture holds.
    pub cuts: &'a [SyncCut],
    /// Its waits.
    pub waits: &'a [DeclaredWait],
}

impl<'a> DeclaredView<'a> {
    /// Each pass, with its accesses, the cuts of its border and its changes of textures after its
    /// commands.
    pub fn each_pass(
        &self,
    ) -> impl Iterator<
        Item = (
            DeclaredPass,
            &'a [DeclaredUse],
            &'a [SyncCut],
            &'a [SyncCut],
        ),
    > + 'a {
        let (mut uses, mut cuts) = (self.uses, self.cuts);
        self.passes.iter().map(move |pass| {
            let (own_uses, rest) = uses.split_at(widen(pass.accesses).min(uses.len()));
            uses = rest;
            let (own_cuts, rest) = cuts.split_at(widen(pass.cuts).min(cuts.len()));
            let (changes, rest) = rest.split_at(widen(pass.changes).min(rest.len()));
            cuts = rest;
            (*pass, own_uses, own_cuts, changes)
        })
    }

    /// Whether nothing is declared.
    pub fn is_empty(&self) -> bool {
        self.passes.is_empty()
    }
}

/// The part of a declared entry found full: what its filling refuses its image or its submission
/// by (`gpu.table_full`), the setting that sizes that part named.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(crate) enum EntryFull {
    /// Its passes.
    Passes,
    /// Its accesses.
    Uses,
    /// Its cuts.
    Cuts,
}

impl DeclaredEntry {
    /// An entry of `places`, reserved now: off the frame.
    pub(crate) fn with_places(places: EntryPlaces) -> Self {
        Self {
            passes: Vec::with_capacity(places.passes),
            uses: Vec::with_capacity(places.uses),
            cuts: Vec::with_capacity(places.cuts),
            waits: Vec::with_capacity(DECLARED_WAITS),
            part: false,
        }
    }

    /// The entry of a kept tape, said to go on with the pass of the tape before it when `part`:
    /// `append` then joins it to that pass.
    pub(crate) fn with_part(mut self, part: bool) -> Self {
        self.part = part;
        self
    }

    /// Empties it, its places kept.
    pub(crate) fn clear(&mut self) {
        self.passes.clear();
        self.uses.clear();
        self.cuts.clear();
        self.waits.clear();
    }

    /// Whether it has places at all: an entry nobody reads is never reserved, nor filled.
    pub(crate) fn reserved(&self) -> bool {
        self.passes.capacity() != 0
    }

    /// Opens a pass of `pass` on `queue`.
    ///
    /// # Errors
    ///
    /// `EntryFull` when its passes are full: nothing added.
    pub(crate) fn open_pass(&mut self, pass: u32, queue: QueueRole) -> Result<(), EntryFull> {
        if self.passes.len() >= self.passes.capacity() {
            return Err(EntryFull::Passes);
        }
        self.passes.push(DeclaredPass {
            pass,
            queue,
            accesses: 0,
            cuts: 0,
            changes: 0,
        });
        Ok(())
    }

    /// Whether a tape of `pass` on `queue` can go on with the pass opened last: the same one.
    pub(crate) fn goes_on(&self, pass: u32, queue: QueueRole) -> bool {
        self.passes
            .last()
            .is_some_and(|open| open.pass == pass && open.queue == queue)
    }

    /// Whether the pass opened last declares `used` at the rank `rank` of its accesses: what each
    /// tape of one pass declares again.
    pub(crate) fn declares(&self, rank: usize, used: &DeclaredUse) -> bool {
        self.passes.last().is_some_and(|open| {
            let own = widen(open.accesses).min(self.uses.len());
            let own = self.uses.len() - own..;
            self.uses.get(own).and_then(|uses| uses.get(rank)) == Some(used)
        })
    }

    /// Adds `used` to the pass opened last.
    ///
    /// # Errors
    ///
    /// `EntryFull` when its accesses are full, or no pass is open.
    pub(crate) fn add_use(&mut self, used: DeclaredUse) -> Result<(), EntryFull> {
        let Some(pass) = self.passes.last_mut() else {
            return Err(EntryFull::Passes);
        };
        if self.uses.len() >= self.uses.capacity() {
            return Err(EntryFull::Uses);
        }
        self.uses.push(used);
        pass.accesses += 1;
        Ok(())
    }

    /// Adds `cut` to the border of the pass opened last, before any of its changes.
    ///
    /// # Errors
    ///
    /// `EntryFull` when its cuts are full, or no pass is open.
    pub(crate) fn add_cut(&mut self, cut: SyncCut) -> Result<(), EntryFull> {
        self.push_cut(cut).map(|pass| pass.cuts += 1)
    }

    /// Adds `cut`, recorded after the commands of the pass opened last, to its changes of
    /// textures: after the last cut of its border.
    ///
    /// # Errors
    ///
    /// As `add_cut`.
    pub(crate) fn add_change(&mut self, cut: SyncCut) -> Result<(), EntryFull> {
        self.push_cut(cut).map(|pass| pass.changes += 1)
    }

    /// Writes `cut` after the others: the pass opened last, which counts it.
    fn push_cut(&mut self, cut: SyncCut) -> Result<&mut DeclaredPass, EntryFull> {
        let Some(pass) = self.passes.last_mut() else {
            return Err(EntryFull::Passes);
        };
        if self.cuts.len() >= self.cuts.capacity() {
            return Err(EntryFull::Cuts);
        }
        self.cuts.push(cut);
        Ok(pass)
    }

    /// Adds `wait`, once: a second wait of the same two queues keeps the higher value.
    pub(crate) fn add_wait(&mut self, wait: DeclaredWait) {
        if let Some(known) = self
            .waits
            .iter_mut()
            .find(|known| known.on == wait.on && known.of == wait.of)
        {
            known.value = known.value.max(wait.value);
        } else if self.waits.len() < self.waits.capacity() {
            self.waits.push(wait);
        }
    }

    /// Adds the passes of `other`, their accesses and their cuts, after its own. The entry of a
    /// tape that goes on with the pass opened last joins that pass, as the tape itself does: only
    /// the accesses that pass does not declare yet and its changes of textures are added.
    ///
    /// # Errors
    ///
    /// `EntryFull` when they do not hold whole: nothing added, but for an entry that joins a pass,
    /// whose first accesses may be in: its caller refuses the image.
    pub(crate) fn append(&mut self, other: &Self) -> Result<(), EntryFull> {
        if other.part
            && let [joined] = other.passes.as_slice()
            && self.goes_on(joined.pass, joined.queue)
        {
            for (rank, used) in other.uses.iter().enumerate() {
                if !self.declares(rank, used) {
                    self.add_use(*used)?;
                }
            }
            // It has no border of its own: those of its cuts that change a texture are changes.
            for cut in other.cuts.iter().filter(|cut| cut.changes_texture()) {
                self.add_change(*cut)?;
            }
            return Ok(());
        }
        if self.passes.len() + other.passes.len() > self.passes.capacity() {
            return Err(EntryFull::Passes);
        }
        if self.uses.len() + other.uses.len() > self.uses.capacity() {
            return Err(EntryFull::Uses);
        }
        if self.cuts.len() + other.cuts.len() > self.cuts.capacity() {
            return Err(EntryFull::Cuts);
        }
        self.passes.extend_from_slice(&other.passes);
        self.uses.extend_from_slice(&other.uses);
        self.cuts.extend_from_slice(&other.cuts);
        Ok(())
    }

    /// Its places: what a refusal of it full names.
    pub(crate) fn places(&self) -> EntryPlaces {
        EntryPlaces {
            passes: self.passes.capacity(),
            uses: self.uses.capacity(),
            cuts: self.cuts.capacity(),
        }
    }

    /// Gives each wait left at zero the value `value_of` reads for its queue waited for: the
    /// waits of a deposit, read as it leaves. A wait whose queue has no value is taken out.
    pub(crate) fn finish_waits(&mut self, value_of: impl Fn(QueueRole) -> Option<u64>) {
        self.waits.retain_mut(|wait| {
            if wait.value != 0 {
                return true;
            }
            match value_of(wait.of) {
                Some(value) => {
                    wait.value = value;
                    true
                }
                None => false,
            }
        });
    }

    /// The logical queues its passes run on, one bit per rank.
    pub(crate) fn queues(&self) -> u8 {
        self.passes
            .iter()
            .fold(0, |bits, pass| bits | (1 << pass.queue.rank()))
    }

    /// It, read.
    pub(crate) fn view(&self) -> DeclaredView<'_> {
        DeclaredView {
            passes: &self.passes,
            uses: &self.uses,
            cuts: &self.cuts,
            waits: &self.waits,
        }
    }
}

impl BatchList {
    /// A list of `places` batches and `kept_places` kept entries, reserved now: off the frame.
    pub(crate) fn with_places(places: usize, kept_places: usize) -> Self {
        Self {
            batches: Vec::with_capacity(places),
            kept: Vec::with_capacity(kept_places),
            declared: DeclaredEntry::default(),
        }
    }

    /// The list, with a declared entry of `places` reserved now: off the frame.
    pub(crate) fn declaring(mut self, places: EntryPlaces) -> Self {
        self.declared = DeclaredEntry::with_places(places);
        self
    }

    /// What its passes declare, in the order of its batches and kept forms: empty when nothing
    /// is declared, or when nothing reads it (`gpu.validate.declared_accesses` and
    /// `gpu.validate.tracking` off).
    pub fn declared(&self) -> DeclaredView<'_> {
        self.declared.view()
    }

    /// Its declared entry, to fill.
    pub(crate) fn declared_mut(&mut self) -> &mut DeclaredEntry {
        &mut self.declared
    }

    /// For the tests: a list of `places` batches, without kept entries.
    #[cfg(test)]
    pub(crate) fn with_capacity(places: usize) -> Self {
        Self::with_places(places, 0)
    }

    /// Adds the kept form `kept` at the end of the list, after the batches it holds now,
    /// without allocation.
    ///
    /// # Errors
    ///
    /// `gpu.table_full` when its kept entries are full: nothing added.
    pub(crate) fn push_kept(&mut self, kept: &KeptBatch) -> Result<(), GpuError> {
        if self.kept.len() >= self.kept.capacity() {
            return Err(GpuError::TableFull {
                table: "kept entries of a list",
                capacity: t3dd_base::saturated_u32(self.kept.capacity()),
                setting: crate::GpuKeptSettings::MAX_TAPES_NAME,
            });
        }
        self.kept.push(KeptEntry {
            before: t3dd_base::saturated_u32(self.batches.len()),
            slot: kept.slot(),
        });
        Ok(())
    }

    /// Its kept entries, in their order: what the realization runs among the batches.
    pub fn kept(&self) -> &[KeptEntry] {
        &self.kept
    }

    /// Whether it holds neither a batch nor a kept entry.
    pub(crate) fn holds_nothing(&self) -> bool {
        self.batches.is_empty() && self.kept.is_empty()
    }

    /// Adds `batch` at its end, without allocation.
    ///
    /// # Errors
    ///
    /// The batch itself when the list is full: it never grows.
    pub(crate) fn push(&mut self, batch: NativeBatch) -> Result<(), NativeBatch> {
        if self.batches.len() >= self.batches.capacity() {
            return Err(batch);
        }
        self.batches.push(batch);
        Ok(())
    }

    /// Its batches, in their order: what the realization checks before any native call (the
    /// device, the queue, the generation, the capacity of the array of the call).
    pub fn as_slice(&self) -> &[NativeBatch] {
        &self.batches
    }

    /// Takes its batches out, in their order, and empties its kept entries: the realization
    /// reads them first (`kept`). It takes them all: each submitted, or discarded by it.
    ///
    /// # A submitted batch cannot be reused
    ///
    /// `submitted_batch_cannot_be_reused`: each batch leaves the list by value, as `submit`
    /// takes it, and a batch is neither `Copy` nor `Clone`: once handed on, it is gone. This
    /// compiles, each batch handed on once:
    ///
    /// ```
    /// fn hand_on(_batch: t3dd_gpu::NativeBatch) {}
    /// pub fn submit(list: &mut t3dd_gpu::BatchList) {
    ///     for batch in list.drain() {
    ///         hand_on(batch);
    ///     }
    /// }
    /// ```
    ///
    /// and its twin, which differs only by a second handing of the same batch, does not:
    ///
    /// ```compile_fail,E0382
    /// fn hand_on(_batch: t3dd_gpu::NativeBatch) {}
    /// pub fn submit(list: &mut t3dd_gpu::BatchList) {
    ///     for batch in list.drain() {
    ///         hand_on(batch);
    ///         hand_on(batch);
    ///     }
    /// }
    /// ```
    pub fn drain(&mut self) -> std::vec::Drain<'_, NativeBatch> {
        self.kept.clear();
        self.declared.clear();
        self.batches.drain(..)
    }
}

/// A command skipped at the encoding: why, and its refusal (the error `EncodeReport::first_skip`
/// keeps when it is the first fault).
pub type SkippedCommand = (SkipReason, GpuError);

/// A command at fault, skipped with its refusal `error`.
#[inline]
pub const fn faulty_command(error: GpuError) -> SkippedCommand {
    (SkipReason::Faulty, error)
}

/// A command at fault for a use its resource lacks or a misuse of the layer, named by `what`
/// (`gpu.usage_mismatch`).
#[inline]
pub const fn misused_command(what: &'static str) -> SkippedCommand {
    faulty_command(GpuError::UsageMismatch { what })
}

/// What a pipeline of drawing posed outside a render pass misuses (`gpu.usage_mismatch`), the
/// same on every realization.
pub const RENDER_PIPELINE_OUTSIDE_ITS_PASS: &str = "a render pipeline outside a render pass";

/// What a pipeline of compute posed outside a pass of compute misuses (`gpu.usage_mismatch`), the
/// same on every realization.
pub const COMPUTE_PIPELINE_OUTSIDE_ITS_PASS: &str =
    "a pipeline of compute outside a pass of compute";

/// What a copy, a fill or a read back recorded in a render pass misuses (`gpu.usage_mismatch`),
/// the same on every realization: a render pass holds draws alone.
pub const COPY_INSIDE_RENDER_PASS: &str = "a copy inside a render pass";

/// What a pipeline handle that names another object misuses (`gpu.usage_mismatch`), the same on
/// every realization.
pub const PIPELINE_ON_ANOTHER_OBJECT: &str = "a pipeline handle on another object";

/// Fixed (format): the step of the offset of indirect arguments and of an indirect count, one word
/// of 32 bits, as the card reads them: the same on every realization.
pub const INDIRECT_ALIGN: u64 = size_of::<u32>() as u64;

/// What indirect arguments in a buffer without the use `INDIRECT` misuse (`gpu.usage_mismatch`),
/// the same on every realization.
pub const ARGUMENTS_WITHOUT_INDIRECT: &str = "indirect arguments in a buffer without indirect";

/// The refusal of indirect arguments whose offset is off [`INDIRECT_ALIGN`], the same on every
/// realization.
pub const ARGUMENTS_OFF_THEIR_WORD: GpuError = GpuError::OutOfBounds {
    what: "indirect arguments not aligned on their word",
};

/// The refusal of a draw with no render pipeline posed in its render pass, or outside a render
/// pass: each realization refuses it at its encoding, before the boundary, the same way (spec
/// `331-carte-graphique-metal-dessin-et-calcul` point 12).
pub const DRAW_WITHOUT_PIPELINE: GpuError = GpuError::InvalidDescription {
    reason: "a draw without a render pipeline posed in its render pass",
};

/// The skip of a cut recorded after the last draw of a tape that suspends its render pass, and that
/// holds back the draws of the next tape ([`crate::RenderCuts::left_to_next_tape`]): the two tapes are
/// one render pass, which a card by tiles cannot cut, and which neither tape can split alone. Said
/// and counted the same way on every realization (spec
/// `331-carte-graphique-metal-dessin-et-calcul` point 20).
pub const SKIPPED_CUT_BEFORE_NEXT_TAPE: SkippedCommand = (
    SkipReason::PathBlocked,
    GpuError::PathBlocked {
        capability: "cut_between_tapes_of_a_render_pass",
        reason: "a cut that holds back the draws of the next tape of its render pass: record it before a draw of that tape",
    },
);

/// The table a pass declares its accesses in, which `gpu.table_full` names past the place of the
/// accesses of a list (`gpu.tape.tapes_per_image` times `gpu.validate.declared_per_pass`, the
/// setting it names): the same on every realization, each skipping at its encoding a pass past it.
pub const DECLARED_ACCESSES_TABLE: &str = "declared accesses of a pass";

/// The refusal of a command whose words do not hold its format, of a range or a place outside
/// its resource, or of a handle of another sort than the command names: the same on every
/// realization.
pub const OUTSIDE_ITS_RESOURCE: GpuError = GpuError::OutOfBounds {
    what: "a range or a place outside its resource",
};

/// A command skipped for `OUTSIDE_ITS_RESOURCE`, written once: a constant, so that a check
/// that passes builds no refusal.
pub const SKIPPED_OUTSIDE_ITS_RESOURCE: SkippedCommand = faulty_command(OUTSIDE_ITS_RESOURCE);

/// The refusal of a copy from a resource without `COPY_SOURCE`, the same on every realization.
pub const COPY_WITHOUT_SOURCE_USE: GpuError = GpuError::UsageMismatch {
    what: "a copy from a resource without copy_source",
};

/// The refusal of a copy into a resource without `COPY_DESTINATION`.
pub const COPY_WITHOUT_DESTINATION_USE: GpuError = GpuError::UsageMismatch {
    what: "a copy into a resource without copy_destination",
};

/// The refusal of a fill whose offset or length is not on its word (`FILL_ALIGN`).
pub(crate) const FILL_OFF_THE_WORD: GpuError = GpuError::OutOfBounds {
    what: "a fill not aligned on its word",
};

/// The refusal of a fill into a buffer without `COPY_DESTINATION`.
pub(crate) const FILL_WITHOUT_DESTINATION_USE: GpuError = GpuError::UsageMismatch {
    what: "a fill into a buffer without copy_destination",
};

/// The refusal of an offset of rows off the step of a copy from a texture to a buffer.
pub(crate) const COPY_OFF_THE_STEP_FROM_TEXTURE: GpuError = GpuError::OutOfBounds {
    what: "an offset of rows off the step of a copy from a texture",
};

/// The refusal of an offset of rows off the step of a copy from a buffer to a texture.
pub(crate) const COPY_OFF_THE_STEP_TO_TEXTURE: GpuError = GpuError::OutOfBounds {
    what: "an offset of rows off the step of a copy to a texture",
};

/// The refusal of a step of rows off the step of the rows of a copy between a buffer and a
/// texture.
pub(crate) const COPY_OFF_THE_PITCH: GpuError = GpuError::OutOfBounds {
    what: "a step of rows off the pitch of a copy",
};

/// The refusal of a copy within one resource whose source and destination share a byte or a
/// texel.
pub const COPY_OVERLAPPING: GpuError = GpuError::OutOfBounds {
    what: "a copy within one resource whose source and destination overlap",
};

/// The refusal of a copy between two textures of different formats.
pub const COPY_ACROSS_FORMATS: GpuError = GpuError::InvalidDescription {
    reason: "a copy between textures of one format",
};

/// The refusal of a read that declares another format than its texture's.
pub const READ_OF_ANOTHER_FORMAT: GpuError = GpuError::InvalidDescription {
    reason: "a read of another format than its texture's",
};

/// The refusal of an attachment of a render pass without `RENDER_TARGET`.
pub const ATTACHMENT_WITHOUT_TARGET_USE: GpuError = GpuError::UsageMismatch {
    what: "an attachment without render_target",
};

/// The refusal of a clear of an integer target to a colour other than zero, the same on every
/// realization: the colour of a clear is told in floats, which do not hold every integer of 32 bits.
pub const INTEGER_CLEAR_PAST_ZERO: GpuError = GpuError::InvalidDescription {
    reason: "an integer target is cleared to zero alone",
};

/// The refusal of a command inside a render pass whose opening was refused.
pub const PASS_COMMAND_REFUSED: GpuError = GpuError::UsageMismatch {
    what: "a command of a render pass refused",
};

/// The checks every realization makes of a command before it encodes it, written once: each
/// reads plain values (offsets, lengths, steps, whether a use is held), so that the reference and
/// every native realization call it on their own shapes, in the order of the reference. None
/// allocates nor calls through a pointer.
///
/// A fill: its offset and its length on the word of a fill, then its buffer writable by a copy.
#[inline]
pub fn check_fill(offset: u64, bytes: u64, copies_into: bool) -> Result<(), SkippedCommand> {
    if !offset.is_multiple_of(FILL_ALIGN) || !bytes.is_multiple_of(FILL_ALIGN) {
        return Err(faulty_command(FILL_OFF_THE_WORD));
    }
    if !copies_into {
        return Err(faulty_command(FILL_WITHOUT_DESTINATION_USE));
    }
    Ok(())
}

/// The source of a copy or of a read back: readable by a copy.
#[inline]
pub fn check_copy_source(copies_from: bool) -> Result<(), SkippedCommand> {
    if copies_from {
        Ok(())
    } else {
        Err(faulty_command(COPY_WITHOUT_SOURCE_USE))
    }
}

/// The target of a copy: writable by a copy.
#[inline]
pub fn check_copy_destination(copies_into: bool) -> Result<(), SkippedCommand> {
    if copies_into {
        Ok(())
    } else {
        Err(faulty_command(COPY_WITHOUT_DESTINATION_USE))
    }
}

/// The load of a target of `format`: an integer target takes no clear past zero. A comparison for
/// every other format.
#[inline]
pub fn check_clear(format: TextureFormat, load: LoadAction) -> Result<(), SkippedCommand> {
    match load {
        LoadAction::Clear(colour)
            if format.is_integer() && colour.iter().any(|channel| *channel != 0.0) =>
        {
            Err(faulty_command(INTEGER_CLEAR_PAST_ZERO))
        }
        _ => Ok(()),
    }
}

/// The rows of a buffer a copy to or from a texture names: their offset on the step of the way
/// of the copy (`offset_step`, to a texture if `to_texture`), then their step on the step of the
/// rows (`rows_step`); each step as the realization reads it from its device.
#[inline]
pub fn check_rows_steps(
    (offset, row_bytes): (u64, u64),
    (offset_step, rows_step): (u64, u64),
    to_texture: bool,
) -> Result<(), SkippedCommand> {
    if !offset.is_multiple_of(offset_step) {
        return Err(faulty_command(if to_texture {
            COPY_OFF_THE_STEP_TO_TEXTURE
        } else {
            COPY_OFF_THE_STEP_FROM_TEXTURE
        }));
    }
    if !row_bytes.is_multiple_of(rows_step) {
        return Err(faulty_command(COPY_OFF_THE_PITCH));
    }
    Ok(())
}

/// A range of `bytes` bytes from `offset`: inside a resource of `length` bytes.
#[inline]
pub fn check_inside(offset: u64, bytes: u64, length: u64) -> Result<(), SkippedCommand> {
    if offset.checked_add(bytes).is_some_and(|end| end <= length) {
        Ok(())
    } else {
        Err(SKIPPED_OUTSIDE_ITS_RESOURCE)
    }
}

/// The rows of a buffer a copy to or from a texture names, `bytes` bytes from `offset`, read
/// `row_bytes` apart, for `extent` texels of `texel` bytes: each row as long as a row of the
/// region, the rows inside the range (the last one whole, no step after it), their start and
/// their step on a texel.
#[inline]
pub fn check_rows_hold(
    (offset, bytes, row_bytes): (u64, u64, u64),
    (extent, texel): ([u32; EXTENT_AXES], u64),
) -> Result<(), SkippedCommand> {
    let row = u64::from(extent[0]).saturating_mul(texel);
    let needed = u64::from(extent[1].saturating_sub(1))
        .saturating_mul(row_bytes)
        .saturating_add(row);
    let texel = texel.max(1);
    let on_texel = offset.is_multiple_of(texel) && row_bytes.is_multiple_of(texel);
    if row_bytes < row || bytes < needed || !on_texel {
        return Err(SKIPPED_OUTSIDE_ITS_RESOURCE);
    }
    Ok(())
}

/// A copy within one resource: refused when its source and its destination overlap.
#[inline]
pub fn check_apart(overlapping: bool) -> Result<(), SkippedCommand> {
    if overlapping {
        Err(faulty_command(COPY_OVERLAPPING))
    } else {
        Ok(())
    }
}

/// Why a command was skipped at the encoding.
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
pub enum SkipReason {
    /// It names an object whose handle is gone (`gpu.stale_handle`).
    StaleHandle,
    /// It names an object destroyed (`gpu.use_after_destroy`).
    UseAfterDestroy,
    /// It names a resource not resident yet (`gpu.not_resident_yet`).
    NotResidentYet,
    /// It is at fault: a fill misaligned or into a buffer without `COPY_DESTINATION`, a copy
    /// outside the shape of its resource, a copy whose source has not `COPY_SOURCE` or whose
    /// target has not `COPY_DESTINATION`, a transient attachment loaded or stored; its code is
    /// in `EncodeReport::first_skip`.
    Faulty,
    /// Its operation is one the realization does not encode (`gpu.path_blocked`).
    PathBlocked,
}

// Every reason, in the order of the counts of `EncodeReport::skipped`, each at its rank.
t3dd_base::define_choice_table!(SkipReason {
    StaleHandle,
    UseAfterDestroy,
    NotResidentYet,
    Faulty,
    PathBlocked
});

impl SkipReason {
    /// Fixed (structure): the number of reasons.
    pub const COUNT: usize = Self::ALL.len();

    /// The code a command skipped for this reason is refused by; `None` for `Faulty`, whose
    /// code varies from one command to the next and is the one of its refusal
    /// (`EncodeReport::first_skip`).
    pub fn code(self) -> Option<ErrorCode> {
        match self {
            Self::StaleHandle => Some(codes::STALE_HANDLE),
            Self::UseAfterDestroy => Some(codes::USE_AFTER_DESTROY),
            Self::NotResidentYet => Some(codes::NOT_RESIDENT_YET),
            Self::Faulty => None,
            Self::PathBlocked => Some(codes::PATH_BLOCKED),
        }
    }
}

/// What an encoding did: on the stack, given by value.
#[derive(Clone, Copy, PartialEq, Eq, Debug, Default)]
pub struct EncodeReport {
    /// The commands encoded.
    pub commands: u32,
    /// The commands skipped, by reason (`SkipReason::rank`).
    pub skipped: [u32; SkipReason::COUNT],
    /// The refusal of the first command skipped: what the layer says in the journal, channel
    /// `gpu`, one line per image at most, with the count of the image.
    pub first_skip: Option<GpuError>,
    /// Nothing encoded and the batch left empty, with the reason (the background reservoir
    /// empty, `gpu.pool_exhausted`; no free case, `gpu.table_full`, which names
    /// `gpu.pools.max_per_queue`).
    pub refused: Option<GpuError>,
}

impl EncodeReport {
    /// Counts a command skipped, by its reason; the refusal of the first is kept.
    #[inline]
    pub fn count_skip(&mut self, (reason, error): SkippedCommand) {
        self.count_skips(reason, 1, error);
    }

    /// Counts `commands` commands skipped for `reason`; `error`, the refusal of the first, is
    /// kept when none was before.
    #[inline]
    pub fn count_skips(&mut self, reason: SkipReason, commands: u32, error: GpuError) {
        if let Some(count) = self.skipped.get_mut(reason.rank()) {
            *count = count.saturating_add(commands);
        }
        self.first_skip.get_or_insert(error);
    }
}

/// The native form of a kept tape, resubmitted image after image: a native object of the
/// realization, named by its slot, for one native queue. It is made by `encode_kept` alone;
/// nothing makes it from a `NativeBatch`. Its end is that of an object: the layer gives it
/// back by `ObjectBackend::retire`, then `release`, at the service point.
#[must_use]
#[derive(PartialEq, Eq, Debug)]
pub struct KeptBatch {
    slot: NativeSlot,
    queue: NativeQueue,
}

/// Fixed (structure): a kept batch takes 16 bytes.
const _: () = assert!(size_of::<KeptBatch>() == 16);

impl KeptBatch {
    /// The kept form `slot`, for `queue`: made by the realization in `encode_kept`.
    pub const fn new(slot: NativeSlot, queue: NativeQueue) -> Self {
        Self { slot, queue }
    }

    /// Its native object.
    pub const fn slot(&self) -> NativeSlot {
        self.slot
    }

    /// The native queue it is resubmitted on.
    pub const fn queue(&self) -> NativeQueue {
        self.queue
    }
}

/// Why a kept form was refused at its verification, in the order of the checks: the device, its
/// pending state, the queue, then the retirements. In each case the layer encodes the tape in a
/// batch of the image.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum KeptStale {
    /// Of another device (`gpu.wrong_device`).
    WrongDevice,
    /// Not ready yet, in either of two senses the layer treats alike (nothing submitted, the
    /// tape encoded in the batch of the image, the form neither retired nor asked again): its
    /// encoding has not finished on its background task; or the copy this resubmission would
    /// take has not reached the value of its previous submission, a realization that keeps
    /// one copy per image in flight refusing it before the native call. The reference never
    /// gives it: it encodes a form whole and runs it at the submission.
    Pending,
    /// It names an object retired or released since its encoding.
    Stale,
    /// Any other refusal before the native call, by its code.
    Refused(GpuError),
}

/// What a wait of the watcher thread gave.
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
pub enum WaitOutcome {
    /// At least one armed value is reached.
    Reached,
    /// The deadline passed, never before it.
    TimedOut,
    /// The device is lost.
    Lost,
    /// The wait was cut (`SubmitBackend::cut_wait`): never a deadline passed.
    Cut,
    /// The wait was woken (`SubmitBackend::wake_wait`): not final, and never a deadline passed.
    Woken,
}

/// A ring of reading back to the processor: its rank in the table of the realization
/// (`gpu.readback.max_rings` places) and its generation there.
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
pub struct ReadRingId {
    rank: u32,
    generation: u32,
}

impl ReadRingId {
    /// The ring `rank` of the generation `generation`.
    pub const fn new(rank: u32, generation: u32) -> Self {
        Self { rank, generation }
    }

    /// Its rank in the table of the realization.
    pub const fn rank(self) -> u32 {
        self.rank
    }

    /// Its generation: changed at each release of the rank.
    pub const fn generation(self) -> u32 {
        self.generation
    }
}

/// What the reading of a case of a ring of reading back gave.
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
pub enum SlotRead {
    /// Its writer is done: the bytes were lent to the reader, once, and the case is free.
    Read,
    /// Its writer is not done: nothing was read.
    NotYet,
    /// The device is lost.
    Lost,
    /// The case is free and marked never written: its command was skipped at the encoding, or
    /// its batch discarded. The mark is taken off, once; nothing was read.
    Unwritten,
}

/// Fixed (structure): the most marks of a block, one per logical queue that waits for another
/// folded on its native queue, plus one for a cut owed to its native queue before it.
const HEAD_CUT_PLACES: usize = QueueRole::COUNT + 1;

/// The ranks, in a block passed to `SubmitBackend::encode`, of the tapes that begin with a cut
/// (§3.9), each with the sorts its cut holds back: before the first command of each, the
/// realization writes a cut that orders all that was encoded before it on its native queue, from
/// every stage to the stages of the sorts of its `after` (`docs/specs/P2-fenetre-carte-graphique-et-affichage/010-carte-graphique/001-gpu-sommaire-et-validation.md`
/// line 1), then encodes the tape as usual. The layer poses them where a wait between two logical
/// queues folded on one native queue was dropped (every sort), and at the first tape of a batch
/// when a cut is owed to its native queue (the sorts owed). Two marks of one rank are joined, their
/// sorts together. At most `QueueRole::COUNT` + 1 ranks: never full (an invariant of structure).
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct HeadCuts {
    ranks: [u32; HEAD_CUT_PLACES],
    afters: [PassKinds; HEAD_CUT_PLACES],
    len: u8,
}

impl HeadCuts {
    /// No tape begins with a cut.
    pub const NONE: Self = Self {
        ranks: [0; HEAD_CUT_PLACES],
        afters: [PassKinds::NONE; HEAD_CUT_PLACES],
        len: 0,
    };

    /// The first tape of the block alone begins with a cut, towards every sort.
    pub const AT_HEAD: Self = {
        let mut afters = [PassKinds::NONE; HEAD_CUT_PLACES];
        afters[0] = PassKinds::ALL;
        Self {
            ranks: [0; HEAD_CUT_PLACES],
            afters,
            len: 1,
        }
    };

    /// The sorts the cut the tape of rank `rank` begins with holds back; `None` when it begins
    /// with none.
    #[inline]
    pub fn after_of(&self, rank: u32) -> Option<PassKinds> {
        self.place_of(rank)
            .and_then(|place| self.afters.get(place).copied())
    }

    /// The place of the mark of rank `rank`, if it is marked.
    #[inline]
    fn place_of(&self, rank: u32) -> Option<usize> {
        self.ranks().iter().position(|marked| *marked == rank)
    }

    /// Whether no tape begins with a cut.
    #[inline]
    pub const fn is_empty(&self) -> bool {
        self.len == 0
    }

    /// The ranks marked, in the order they were added.
    #[inline]
    pub fn ranks(&self) -> &[u32] {
        self.ranks.get(..usize::from(self.len)).unwrap_or(&[])
    }

    /// Marks the tape of rank `rank` towards the sorts `after`; a rank marked already joins
    /// them to its own. A mark of no sort marks nothing. `false` when the places are full, which
    /// the structure never lets happen.
    pub(crate) fn add(&mut self, rank: u32, after: PassKinds) -> bool {
        if after.is_empty() {
            return true;
        }
        if let Some(place) = self.place_of(rank) {
            if let Some(held) = self.afters.get_mut(place) {
                *held = held.with(after);
            }
            return true;
        }
        let place = usize::from(self.len);
        let (Some(slot), Some(held)) = (self.ranks.get_mut(place), self.afters.get_mut(place))
        else {
            return false;
        };
        *slot = rank;
        *held = after;
        self.len += 1;
        true
    }
}

/// The part of the contract of a backend that encodes, submits, waits and reads back.
pub trait SubmitBackend: Send + Sync {
    /// Encodes `block`, the tapes of one queue in their order, into `out`, resolving every
    /// handle through `handles`: one call per block, from a worker of the encoding node. On an
    /// empty batch, it takes a case, fills the batch and opens a native batch (in a background
    /// pool for a background batch); on a batch filled already, it continues it, after
    /// comparing its device, the generation of its case, its queue and its kind
    /// (`gpu.wrong_device`, `gpu.stale_handle`, `gpu.usage_mismatch`). A command that cannot be
    /// encoded is skipped and counted by its reason; a `read_back` takes its case from free to
    /// writing, or is skipped (`gpu.readback_in_use`). `part` is the rank of the part of the
    /// encoding node that calls, under the bound of the cases of image
    /// (`DeviceOptions::image_case_bound`): a realization takes its reserve of the image by it.
    /// An empty block opens the batch as another does: the present of a surface on `copy` opens
    /// its batch so. `cuts` names the tapes of `block`, by their
    /// rank in it, that begin with a cut: before the first command of each, a cut of every stage
    /// to the stages of the sorts of its mark (`HeadCuts::after_of`) on its native queue, the
    /// realization naming them whatever the first command of the tape (the boundary writes it by
    /// the first command of a sort it holds back, a command of another sort passing before it);
    /// a mark whose sorts have no stage the realization encodes is not written, and is no skip;
    /// a mark at rank 0 is taken by the first pass of the batch. A realization that runs in order has
    /// nothing to write. No wait, no allocation.
    fn encode(
        &self,
        block: &[&CommandTape],
        handles: &HandleTable<'_>,
        part: u32,
        cuts: HeadCuts,
        out: &mut NativeBatch,
    ) -> EncodeReport;

    /// Takes the reserves of the image that holds the region of image `region`, for the
    /// `parts` first parts of its encoding, on every native queue, before anything of the image
    /// is recorded and before any image of a surface is acquired (§3.10): each reserve kept
    /// when it is free and borrowed by nobody, exchanged otherwise for a free one of the spare
    /// reservoir, else of the background reservoir of its family. Keeps `region` and the count
    /// of the parts taken, which `encode` of a batch of image reads: the parts taken, at least
    /// 1 (a realization that takes none is read as the refusal of its spare reservoir), at most
    /// `parts` and at most the cases made; the cases a growth of the workers asks are made at
    /// the next service point. Called by `GpuDevice::claim_image_cases` alone. No wait, no
    /// allocation.
    ///
    /// # Errors
    ///
    /// `gpu.pool_exhausted` (`reservoir: "spare"`) when no free reserve is left to exchange: the
    /// cases exchanged before stay so, their reserves free for the next image of `region`;
    /// `gpu.usage_mismatch` for a case found empty (two images of one device at once);
    /// `gpu.out_of_bounds` for a region outside the ring.
    fn reserve_image_pools(&self, region: u32, parts: u32) -> Result<u32, GpuError>;

    /// Makes the native form of `tape`, kept, for `queue`, in a kept pool, at the service point
    /// of the module, outside the image: the only way to make a `KeptBatch`. A form is faithful
    /// to its tape or does not exist: no command of it is skipped.
    ///
    /// # Errors
    ///
    /// `gpu.pool_exhausted` when the kept reservoir is empty (the tape is then encoded at each
    /// image); `gpu.path_blocked` where the realization does not carry kept forms; the refusal
    /// of the first command its encoding would skip, for any reason, its case given back; so the layer
    /// refuses each `PushData` of it (`HandleTable::take_pushed_slice`).
    fn encode_kept(
        &self,
        tape: &CommandTape,
        handles: &HandleTable<'_>,
        queue: NativeQueue,
    ) -> Result<KeptBatch, GpuError>;

    /// Submits the batches of `batches` and its kept forms on `queue`, in their order, in one
    /// native call, after `waits`, and drains the list (reused, reserved: no allocation): each
    /// batch moved out once. A kept form is not checked again: its verification opened its
    /// epoch, held until this submission; the value is noted on its case, the value of its last
    /// resubmission. A list without batch nor entry signals the value after its waits. The waits
    /// are taken here, never when a batch opens, each checked against the value already
    /// submitted on its queue. Its `read_back` cases pass from writing to written, with the
    /// queue and the value noted.
    ///
    /// # Errors
    ///
    /// `gpu.queue_busy` before any native call: the list is left as it was. Any other refusal
    /// (the device, a generation, the capacity, a wait): each batch of the list is discarded,
    /// as `discard` does, and the refusal returned; never an ordinary case, the layer making
    /// only lists of its device, of live generations, of the reserved capacity, with waits
    /// already submitted.
    fn submit(
        &self,
        queue: NativeQueue,
        batches: &mut BatchList,
        waits: &[NativeWait],
    ) -> Result<u64, GpuError>;

    /// Drains `batches`, each batch ended without being submitted: its native batch closed,
    /// its cases of reading back given back, its epoch closed, its pieces given back to their
    /// pool; the epoch token of each kept entry given back, and only it: never the form nor its
    /// case, which may have another occupant already. No wait, no allocation.
    ///
    /// # Errors
    ///
    /// A batch of another device or of a past generation is skipped, and the first of these
    /// refusals returned once the list is empty (`gpu.wrong_device`, `gpu.stale_handle`).
    fn discard(&self, batches: &mut BatchList) -> Result<(), GpuError>;

    /// Verifies the kept form `kept` for a submission on `queue`, at the plan of an image, with
    /// no native call nor signal. The checks, in their order: the device, its pending state,
    /// the queue, then the retirements of the objects it names; the realization never gives a
    /// form back here. Received, it opens the epoch token of the form, held until the
    /// submission that carries it is submitted or discarded.
    ///
    /// # Errors
    ///
    /// Why it was refused; no token is opened.
    fn verify_kept(&self, queue: NativeQueue, kept: &KeptBatch) -> Result<(), KeptStale>;

    /// Waits, asleep, until one of the values of `armed` is reached, or until `timeout` passed
    /// from the call: the deadline is computed once, on the monotonic clock, and `TimedOut` is
    /// never given before it; a wake without cause rereads the values and sleeps for what is
    /// left. The watcher thread only.
    fn wait_any(&self, armed: &[NativeWait], timeout: NanoDuration) -> WaitOutcome;

    /// Cuts the wait of the watcher, from any thread, without a wait nor an allocation: the
    /// `wait_any` in progress returns `WaitOutcome::Cut` at once, and so does every later one: a
    /// cut is final, as the stop it follows. The realization notes its instant, from which the
    /// wait of its closing counts. Called by the stop of the module and by the drop of the part
    /// that watches, each after it set the stop (§3.11).
    fn cut_wait(&self);

    /// Wakes the wait of the watcher, from any thread, without a wait nor an allocation: the
    /// `wait_any` in progress returns `WaitOutcome::Woken` at once; posed while no wait is in
    /// progress, it is kept, and the next wait returns `Woken` at once, once. A wait that ends
    /// on `Reached` may take a wake posed during it with it. Never final, unlike a cut. Called
    /// by an arm or a wait of a tool lower than the value the watcher awaits, or of a nearer
    /// deadline (§3.11).
    fn wake_wait(&self);

    /// Makes a ring of reading back of `slots` cases of `slot_bytes` bytes each: a native
    /// object of kind `Readback`, counted as a buffer. Off the frame.
    ///
    /// # Errors
    ///
    /// Before any native allocation: `gpu.table_full`, which names the size and
    /// `gpu.readback.max_rings`; `gpu.invalid_description` for no case or no byte.
    fn create_readback_ring(&self, slots: u32, slot_bytes: u64) -> Result<ReadRingId, GpuError>;

    /// Gives `ring` back.
    ///
    /// # Errors
    ///
    /// `gpu.readback_in_use` while a case is writing, written, borrowed, or dropped with a
    /// writer not done; `gpu.stale_handle` for a ring given back already.
    fn release_readback_ring(&self, ring: ReadRingId) -> Result<(), GpuError>;

    /// Reads the case `slot` of `ring`, without ever waiting: once the queue noted has reached
    /// the value noted, the case is borrowed, `read` is called once with its bytes, then the
    /// case is free again, even when `read` panics; `NotYet` otherwise, `read` not called;
    /// `Lost` after the loss of the device; `Unwritten` for a free case marked never written,
    /// its mark taken off by a compare-exchange, so given once.
    ///
    /// # Errors
    ///
    /// `gpu.stale_handle`, `gpu.out_of_bounds`, `gpu.readback_not_requested` for a free case
    /// without the mark, `gpu.readback_abandoned` for a case abandoned.
    fn read_slot(
        &self,
        ring: ReadRingId,
        slot: u32,
        read: &mut dyn FnMut(&[u8]),
    ) -> Result<SlotRead, GpuError>;

    /// Abandons the case `slot` of `ring`: a case writing is dropped once its writer is done, a
    /// case written is dropped at once; the service point frees it. A free case marked never
    /// written has its mark taken off, once, and is accepted.
    ///
    /// # Errors
    ///
    /// `gpu.readback_not_requested` for a free case without the mark, `gpu.readback_in_use`
    /// for a borrowed one.
    fn abandon_slot(&self, ring: ReadRingId, slot: u32) -> Result<(), GpuError>;

    /// Whether `ring` can be named by a tape now: a realization whose objects are ready at
    /// their creation says `true`; one that makes them resident at a service point says
    /// whether its buffer is resident. A ring given back says `false`. No wait, no allocation.
    fn ring_ready(&self, ring: ReadRingId) -> bool;

    /// The reserves of the background reservoir of the family of `queue`: those free now and its
    /// places (its starting size, the reserves the surfaces brought, those waiting for their
    /// withdrawal included, and its growths); a queue without a background reservoir gives
    /// `{ free: 0, places: 0 }`. A read for the tools and the tests, off the image: exact at rest
    /// only. No wait, no allocation.
    fn count_background_reserves(&self, queue: NativeQueue) -> ReserveCount;
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A batch of the image on the main queue, filled.
    fn filled(case: u32) -> NativeBatch {
        let mut batch = NativeBatch::empty(BatchKind::Image, NativeQueue(0));
        let filled = batch.fill(case, NonZeroU32::MIN, 1);
        assert!(filled.is_ok());
        batch
    }

    /// The layer's part of the rule the twins of `BatchList::drain` hold: a batch enters a
    /// list by value and leaves it by value, fixed here at the compilation by the types of
    /// the two functions.
    #[test]
    fn submitted_batch_cannot_be_reused() {
        let push: fn(&mut BatchList, NativeBatch) -> Result<(), NativeBatch> = BatchList::push;
        let drain: for<'a> fn(&'a mut BatchList) -> std::vec::Drain<'a, NativeBatch> =
            BatchList::drain;
        let mut list = BatchList::with_capacity(1);
        assert!(push(&mut list, filled(4)).is_ok());
        let mut out = drain(&mut list);
        assert!(out.next().is_some_and(|batch| !batch.is_empty()));
        assert!(out.next().is_none());
    }

    #[test]
    fn a_batch_is_filled_once_and_emptied_by_take() {
        let mut batch = filled(4);
        assert!(!batch.is_empty());
        assert!(matches!(
            batch.fill(5, NonZeroU32::MIN, 1),
            Err(GpuError::UsageMismatch { .. })
        ));
        assert_eq!(batch.take(), Some((4, NonZeroU32::MIN, 1)));
        assert!(batch.is_empty());
        assert_eq!(batch.take(), None);
    }

    #[test]
    fn a_skip_reason_names_its_code() {
        use t3dd_base::HasErrorCode;
        for reason in SkipReason::ALL {
            let refusal = match reason {
                SkipReason::StaleHandle => GpuError::StaleHandle { object: "resource" },
                SkipReason::UseAfterDestroy => GpuError::UseAfterDestroy { object: "resource" },
                SkipReason::NotResidentYet => GpuError::NotResidentYet,
                SkipReason::PathBlocked => GpuError::PathBlocked {
                    capability: "draw",
                    reason: "not traced",
                },
                SkipReason::Faulty => {
                    assert_eq!(reason.code(), None, "a fault is named by its refusal");
                    continue;
                }
            };
            assert_eq!(reason.code(), Some(refusal.code()), "{reason:?}");
        }
    }

    #[test]
    fn a_batch_list_never_grows() {
        let mut list = BatchList::with_capacity(2);
        let capacity = list.batches.capacity();
        let mut given = None;
        let counted = t3dd_base::test_support::allocations_of!(|| {
            assert!(list.push(filled(1)).is_ok());
            assert!(list.push(filled(2)).is_ok());
            given = list.push(filled(3)).err();
        });
        assert_eq!(counted, 0, "no allocation");
        assert_eq!(
            given
                .as_mut()
                .and_then(NativeBatch::take)
                .map(|(case, ..)| case),
            Some(3),
            "the third push gives its batch back"
        );
        assert_eq!(
            list.batches.capacity(),
            capacity,
            "the capacity never changes"
        );
        let mut cases = [0; 2];
        for (case, mut batch) in cases.iter_mut().zip(list.drain()) {
            *case = batch.take().map_or(0, |(case, ..)| case);
        }
        assert_eq!(cases, [1, 2]);
    }

    /// The refusals both realizations give, each pinned to the variant and the words, to the
    /// character, that the reference and Metal wrote each on its own before they were written
    /// once (`docs/specs/P2-fenetre-carte-graphique-et-affichage/010-carte-graphique/001-gpu-sommaire-et-validation.md` line 2): a change of their text is seen here.
    #[test]
    fn the_shared_refusals_keep_their_words() {
        let pinned = [
            (
                OUTSIDE_ITS_RESOURCE,
                GpuError::OutOfBounds {
                    what: "a range or a place outside its resource",
                },
            ),
            (
                COPY_WITHOUT_SOURCE_USE,
                GpuError::UsageMismatch {
                    what: "a copy from a resource without copy_source",
                },
            ),
            (
                COPY_WITHOUT_DESTINATION_USE,
                GpuError::UsageMismatch {
                    what: "a copy into a resource without copy_destination",
                },
            ),
            (
                FILL_OFF_THE_WORD,
                GpuError::OutOfBounds {
                    what: "a fill not aligned on its word",
                },
            ),
            (
                FILL_WITHOUT_DESTINATION_USE,
                GpuError::UsageMismatch {
                    what: "a fill into a buffer without copy_destination",
                },
            ),
            (
                COPY_OFF_THE_STEP_FROM_TEXTURE,
                GpuError::OutOfBounds {
                    what: "an offset of rows off the step of a copy from a texture",
                },
            ),
            (
                COPY_OFF_THE_STEP_TO_TEXTURE,
                GpuError::OutOfBounds {
                    what: "an offset of rows off the step of a copy to a texture",
                },
            ),
            (
                COPY_OFF_THE_PITCH,
                GpuError::OutOfBounds {
                    what: "a step of rows off the pitch of a copy",
                },
            ),
            (
                COPY_OVERLAPPING,
                GpuError::OutOfBounds {
                    what: "a copy within one resource whose source and destination overlap",
                },
            ),
            (
                COPY_ACROSS_FORMATS,
                GpuError::InvalidDescription {
                    reason: "a copy between textures of one format",
                },
            ),
            (
                READ_OF_ANOTHER_FORMAT,
                GpuError::InvalidDescription {
                    reason: "a read of another format than its texture's",
                },
            ),
            (
                ATTACHMENT_WITHOUT_TARGET_USE,
                GpuError::UsageMismatch {
                    what: "an attachment without render_target",
                },
            ),
            (
                PASS_COMMAND_REFUSED,
                GpuError::UsageMismatch {
                    what: "a command of a render pass refused",
                },
            ),
        ];
        for (at, (refusal, words)) in pinned.iter().enumerate() {
            assert_eq!(refusal, words, "{at}");
        }
        assert_eq!(
            SKIPPED_OUTSIDE_ITS_RESOURCE,
            (SkipReason::Faulty, OUTSIDE_ITS_RESOURCE)
        );
    }
}
