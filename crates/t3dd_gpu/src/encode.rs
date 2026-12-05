//! The work of an image on a device (§3.10, §3.11): the tapes of the image lent by whoever
//! builds the graph of the image, before the encoding, and given back after the submission.
//!
//! **Where it lives.** The nodes of an image receive only `&self`; what they change lives in
//! the device (`ImageWork`), made at its opening and dropped before the realization. Each part
//! is a cell borrowed without waiting (`AtomicRefCell::try_borrow_mut`, one compare-exchange):
//! a borrow refused is a fault of construction, two images of one device at once or a caller
//! that keeps a borrow, never a wait and never a panic.
//!
//! **The tapes of an image** (`ImageTapes`) are made off the image with their places reserved,
//! `gpu.tape.tapes_per_image` × `gpu.tape.max_growth_factor`, the bound up to which the
//! reservoir of chunks grows; they are filled in the order of submission, with the waits of
//! each queue on the others, lent to the device, then taken back and drained by their owner,
//! who pushes its kept tapes again at the next image: nothing is allocated per image.

use core::ops::Range;
use core::sync::atomic::{AtomicBool, AtomicU32, AtomicU64, Ordering};
use std::sync::{Arc, Weak};

use atomic_refcell::{AtomicRef, AtomicRefCell, AtomicRefMut};
use t3dd_base::{ErrorCode, HasErrorCode};
use t3dd_journal::journal;
use t3dd_tasks::{BlockOutput, FrameTask, PlanInput, TaskContext, TaskFault, WorkPlan};

use crate::backend::DeviceOptions;
use crate::backend::objects::{GrowthRefusal, NativeQueue, NativeSlot, NativeWait};
use crate::backend::submit::{
    BatchKind, BatchList, EncodeReport, HeadCuts, KeptBatch, NativeBatch, SkipReason,
};
use crate::device::GpuDevice;
use crate::model::error::{GpuError, codes};
use crate::module::GPU_CHANNEL;
use crate::queue::timeline::TimelinePoint;
use crate::queue::{QueueMap, QueueRole};
use crate::retire::widen;
use crate::settings::memory::within;
use crate::settings::tape::GpuTapeSettings;
use crate::tape::kept::KeptTape;
use crate::tape::recorder::CommandTape;

/// A tape of an image, owned: recorded for this image, or kept from one image to the next. A
/// kept tape whose form the plan chose counts for no word and enters no block: its native form
/// is resubmitted at its place in the list of its queue.
#[derive(Debug)]
pub enum ImageTape {
    /// A tape recorded for this image.
    Recorded(CommandTape),
    /// A tape kept from one image to the next.
    Kept(KeptTape),
}

/// The tapes of an image in their order of submission, and the wait of each logical queue on
/// the others: its places reserved off the image, never grown.
#[derive(Debug)]
pub struct ImageTapes {
    tapes: Vec<ImageTape>,
    /// Per pair of two logical queues, the value the second must reach before the submission
    /// of the first in this image (`wait_place`): the highest kept, 0 for none.
    waits: [u64; WAIT_PAIRS],
}

/// Fixed (structure): the pairs of two different logical queues; a queue never waits for
/// itself, the order of its submissions holds it.
const WAIT_PAIRS: usize = QueueRole::COUNT * (QueueRole::COUNT - 1);

/// The place of the wait of `on` on `of` among the pairs, `None` when they are one queue.
const fn wait_place(on: QueueRole, of: QueueRole) -> Option<usize> {
    let (on, of) = (on.rank(), of.rank());
    if on == of {
        return None;
    }
    // The queues other than `on`, in their order, `of` among them.
    Some(on * (QueueRole::COUNT - 1) + of - (of > on) as usize)
}

impl ImageTapes {
    /// Adds `tape` at the end, in the order of submission, without allocation.
    ///
    /// # Errors
    ///
    /// The tape itself when the list is full: whoever pushes it skips its pass and says it, as
    /// a tape refused (`gpu.tape_full`; the setting to raise is `gpu.tape.tapes_per_image`).
    pub fn push(&mut self, tape: ImageTape) -> Result<(), ImageTape> {
        if self.tapes.len() >= self.tapes.capacity() {
            return Err(tape);
        }
        self.tapes.push(tape);
        Ok(())
    }

    /// The submission of `on` in this image waits for `point`: the highest value is kept. A
    /// point of `on` itself is left out: the order of its submissions holds it.
    pub fn wait(&mut self, on: QueueRole, point: TimelinePoint) {
        if let Some(wait) = wait_place(on, point.role).and_then(|place| self.waits.get_mut(place)) {
            *wait = (*wait).max(point.value);
        }
    }

    /// Its tapes.
    pub fn len(&self) -> usize {
        self.tapes.len()
    }

    /// Whether it holds no tape.
    pub fn is_empty(&self) -> bool {
        self.tapes.is_empty()
    }

    /// Gives its tapes back to their owner, in their order, and sets its waits back to none.
    pub fn drain(&mut self) -> std::vec::Drain<'_, ImageTape> {
        self.waits = [0; WAIT_PAIRS];
        self.tapes.drain(..)
    }
}

impl ImageTape {
    /// The tape to encode.
    fn command(&self) -> &CommandTape {
        match self {
            Self::Recorded(tape) => tape,
            Self::Kept(kept) => kept.tape(),
        }
    }

    /// Whether the plan of the image in progress on `device` chose its kept form: it enters no
    /// block.
    fn resubmitted(&self, device: &GpuDevice) -> bool {
        matches!(self, Self::Kept(kept) if kept.is_chosen(device))
    }
}

/// A kept form the plan of the image in progress chose, noted at its verification: its native
/// queue, its part, its native object, the rank of its tape, and the blocks of its queue before
/// it.
#[derive(Clone, Copy, Debug)]
pub(crate) struct KeptNote {
    /// Its native queue.
    pub(crate) queue: NativeQueue,
    /// Its part of the kept table.
    pub(crate) part: u32,
    /// Its native object: what a list discards when the form is gone from its cell.
    pub(crate) slot: NativeSlot,
    /// The rank of its tape in the image.
    rank: u32,
    /// The blocks of its queue before it, written by the second pass of the plan.
    pub(crate) before: u32,
}

impl ImageTapes {
    /// The waits of the submission of the native queue `queue` in this image, through the map
    /// of the queues, into `out`: the highest value per other native queue, a wait on `queue`
    /// itself left out (the order of the queue holds it). The number written.
    pub(crate) fn native_waits(
        &self,
        queues: &QueueMap,
        queue: NativeQueue,
        out: &mut [NativeWait; QueueRole::COUNT],
    ) -> usize {
        let mut written = 0;
        for on in QueueRole::ALL {
            if queues.native(on) != queue {
                continue;
            }
            for of in QueueRole::ALL {
                let value = wait_place(on, of)
                    .and_then(|place| self.waits.get(place).copied())
                    .unwrap_or(0);
                let native = queues.native(of);
                if value == 0 || native == queue {
                    continue;
                }
                written = note_wait(
                    out,
                    written,
                    NativeWait {
                        queue: native,
                        value,
                    },
                );
            }
        }
        written
    }
}

/// Notes `wait` in `waits`, whose first `count` are held: the highest value per native queue.
/// The count after it.
pub(crate) fn note_wait(
    waits: &mut [NativeWait; QueueRole::COUNT],
    count: usize,
    wait: NativeWait,
) -> usize {
    let held = waits.get_mut(..count).unwrap_or(&mut []);
    if let Some(same) = held.iter_mut().find(|noted| noted.queue == wait.queue) {
        same.value = same.value.max(wait.value);
        count
    } else if let Some(free) = waits.get_mut(count) {
        *free = wait;
        count + 1
    } else {
        count
    }
}

/// Gives back the right to encode `tapes`, nothing encoded.
pub(crate) fn give_encoding_back(tapes: &[&CommandTape]) {
    for tape in tapes {
        tape.give_encoding_back();
    }
}

/// The native queue of rank `rank` among the queues of a device.
pub(crate) fn queue_at(rank: usize) -> NativeQueue {
    NativeQueue(u32::try_from(rank).unwrap_or(u32::MAX))
}

/// A block of an image (§3.10 points 2 and 3): its batch, the ranks in the image of its first
/// and of its last tape, and what its encoding did. Written by the part that encodes it, read
/// in the order of the blocks by the submission.
#[derive(Debug)]
pub(crate) struct ImageBlock {
    batch: NativeBatch,
    first: u32,
    last: u32,
    report: EncodeReport,
}

impl ImageBlock {
    /// An empty block on the first native queue.
    fn empty() -> Self {
        Self {
            batch: NativeBatch::empty(BatchKind::Image, NativeQueue(0)),
            first: 0,
            last: 0,
            report: EncodeReport::default(),
        }
    }

    /// Takes its batch and its report, leaving an empty batch of the same queue and kind and
    /// a report of nothing.
    pub(crate) fn take(&mut self) -> (NativeBatch, EncodeReport) {
        let empty = NativeBatch::empty(self.batch.kind(), self.batch.queue());
        (
            core::mem::replace(&mut self.batch, empty),
            core::mem::take(&mut self.report),
        )
    }

    /// For the tests: the native queue of its batch, kept when the batch is taken.
    #[cfg(test)]
    pub(crate) fn queue(&self) -> NativeQueue {
        self.batch.queue()
    }
}

/// What the nodes of an image change on a device: made at its opening, dropped before the
/// realization.
pub(crate) struct ImageWork {
    /// The tapes lent for the image in progress.
    tapes: AtomicRefCell<Option<ImageTapes>>,
    /// The places of a list of the tapes of an image.
    tape_places: usize,
    /// The blocks of the image, `gpu.pools.max_per_queue` + (native queues) cases.
    pub(crate) blocks: BlockOutput<ImageBlock>,
    /// Per native queue, the list of the batches the submission hands to the realization.
    pub(crate) lists: Box<[AtomicRefCell<BatchList>]>,
    /// Whether the image in progress is refused: what it neither submitted nor deposited is
    /// discarded; the lists of its other queues submitted or deposited run.
    refused: AtomicBool,
    /// The code of the first refusal of the image in progress, for the journal.
    refusal: AtomicRefCell<Option<ErrorCode>>,
    /// The images refused since the opening.
    refused_images: AtomicU64,
    /// `gpu.pools.max_per_queue`: the bound of the parts of the encoding.
    max_per_queue: u32,
    /// The bound of the cases of image, B (`DeviceOptions::image_case_bound`), fixed for the
    /// life of the device: the most parts `claim_image_cases` asks reserves for.
    pub(crate) case_bound: u32,
    /// `gpu.pools.image_cases` at the opening, as `gpu.status` says it.
    pub(crate) image_cases: u32,
    /// The parts the plan of the last image wanted, min(participants, `max_per_queue`), taken
    /// before its bringing down to `reserved_parts`: written by the plan, read by
    /// `claim_image_cases`, which takes as many reserves for the next image, at most
    /// `case_bound`. A thin image narrows the one image claimed after it, never the ones after:
    /// its plan sees the participants again. `gpu.pools.image_cases` at the opening.
    pub(crate) last_parts: AtomicU32,
    /// The parts whose reserves `claim_image_cases` took for the image in progress: written by
    /// it, read by the plan, which never shares the image in more parts. `gpu.pools.image_cases`
    /// at the opening.
    pub(crate) reserved_parts: AtomicU32,
    /// Per native queue, its first block in the round, then the end of the last one: the
    /// blocks of the queue `q` are `starts[q]` to `starts[q + 1]` − 1.
    pub(crate) starts: Box<[AtomicU32]>,
    /// `gpu.encode.min_block_words`, carried at each change.
    pub(crate) min_block_words: AtomicU32,
    /// The region of image of the image in progress, written by `claim_image_cases` once its
    /// checks passed and read by the submission for its case of image, the order of the graph
    /// giving the before and after.
    pub(crate) region: AtomicU32,
    /// The commands the images skipped at their encoding since the opening, by reason, in the
    /// order of `SkipReason::ALL`: `encode.skipped` of `gpu.status`.
    skipped: [AtomicU64; SkipReason::COUNT],
    /// The kept forms the plan of the image in progress chose, in the order of submission,
    /// `gpu.kept.max_tapes` places reserved: one per part, never full. Emptied by the
    /// submission, or thrown by the next plan.
    pub(crate) kept: AtomicRefCell<Vec<KeptNote>>,
    /// The kept tapes encoded in an image instead of resubmitted since the opening:
    /// `encode.kept_reencoded` of `gpu.status`.
    kept_reencoded: AtomicU64,
    /// `encode.image_case_growth_refused` of `gpu.status`: the growths of the cases of image
    /// refused at the service point since the opening.
    image_case_growth_refused: AtomicU64,
}

impl core::fmt::Debug for ImageWork {
    fn fmt(&self, f: &mut core::fmt::Formatter<'_>) -> core::fmt::Result {
        f.debug_struct("ImageWork")
            .field("tape_places", &self.tape_places)
            .field("max_per_queue", &self.max_per_queue)
            .finish_non_exhaustive()
    }
}

impl ImageWork {
    /// The work of a device opened with `device_options`, on `natives` native queues.
    ///
    /// # Errors
    ///
    /// `gpu.setting_out_of_range` for a value of `device_options` outside its range, or places
    /// of reserves that `DeviceOptions::image_case_bound` refuses.
    pub(crate) fn new(device_options: &DeviceOptions, natives: u32) -> Result<Self, GpuError> {
        let case_bound = device_options.image_case_bound()?.get();
        let options = &device_options.tapes;
        let per_image = within(
            GpuTapeSettings::TAPES_PER_IMAGE,
            GpuTapeSettings::TAPES_PER_IMAGE_RANGE,
            options.tape.tapes_per_image,
        )?;
        let growth = options.sizes()?.growth_factor;
        let max_per_queue = options.max_per_queue()?.get();
        let image_cases = options.image_cases()?.get();
        let places = widen(max_per_queue);
        let kept_places = widen(options.kept_tapes()?);
        Ok(Self {
            tapes: AtomicRefCell::new(None),
            tape_places: usize::try_from(per_image.saturating_mul(growth)).unwrap_or(usize::MAX),
            blocks: BlockOutput::with_capacity(
                max_per_queue.saturating_add(natives),
                ImageBlock::empty,
            ),
            lists: (0..natives)
                .map(|_| AtomicRefCell::new(BatchList::with_places(places, kept_places)))
                .collect(),
            refused: AtomicBool::new(false),
            refusal: AtomicRefCell::new(None),
            refused_images: AtomicU64::new(0),
            max_per_queue,
            case_bound,
            image_cases,
            last_parts: AtomicU32::new(image_cases),
            reserved_parts: AtomicU32::new(image_cases),
            starts: (0..=natives).map(|_| AtomicU32::new(0)).collect(),
            min_block_words: AtomicU32::new(options.encode.min_block_words),
            region: AtomicU32::new(0),
            skipped: core::array::from_fn(|_| AtomicU64::new(0)),
            kept: AtomicRefCell::new(Vec::with_capacity(kept_places)),
            kept_reencoded: AtomicU64::new(0),
            image_case_growth_refused: AtomicU64::new(0),
        })
    }

    /// The kept tapes encoded in an image instead of resubmitted since the opening.
    pub(crate) fn kept_reencoded(&self) -> u64 {
        // Relaxed: a count shown, never a proof.
        self.kept_reencoded.load(Ordering::Relaxed)
    }

    /// Counts a growth of the cases of image the realization refused at the service point, and
    /// says it in the journal, channel `gpu`: once per note, the realization trying it again
    /// only once something changed.
    pub(crate) fn say_growth_refused(&self, refusal: GrowthRefusal) {
        // Relaxed: a count shown, never a proof.
        self.image_case_growth_refused
            .fetch_add(1, Ordering::Relaxed);
        journal!(
            warn,
            GPU_CHANNEL,
            "the reserves of image of {} parts were refused at the service point ({}); the next images take the parts reserved",
            refusal.wanted,
            refusal.error.code()
        );
    }

    /// The growths of the cases of image refused at the service point since the opening.
    pub(crate) fn image_case_growth_refused(&self) -> u64 {
        // Relaxed: a count shown, never a proof.
        self.image_case_growth_refused.load(Ordering::Relaxed)
    }

    /// Puts each kept form of `notes` into the list of its queue, then discards the lists:
    /// each epoch token given back, as for a batch not submitted. A note whose list is
    /// borrowed stays, for the next plan.
    pub(crate) fn throw_kept(&self, device: &GpuDevice, notes: &mut Vec<KeptNote>) {
        if notes.is_empty() {
            return;
        }
        notes.retain(|note| !self.throw_note(device, note));
        for cell in &self.lists {
            if let Ok(mut list) = cell.try_borrow_mut() {
                self.discard_list(device, &mut list);
            }
        }
    }

    /// Puts the kept form of `note` into the list of its queue, to be discarded with it; a
    /// full list is discarded first. `false` when the list is borrowed: nothing done.
    fn throw_note(&self, device: &GpuDevice, note: &KeptNote) -> bool {
        let Some(cell) = self.lists.get(widen(note.queue.0)) else {
            return true;
        };
        let Ok(mut list) = cell.try_borrow_mut() else {
            return false;
        };
        // By its slot: a round that never reached its submission may have let its tape go.
        let form = KeptBatch::new(note.slot, note.queue);
        self.push_kept_or_discard(device, &mut list, &form, None);
        true
    }

    /// Pushes `batch` into `list`. A full list is first noted as the refusal `full` of the
    /// image when given, then discarded, and takes it empty.
    pub(crate) fn push_or_discard(
        &self,
        device: &GpuDevice,
        list: &mut BatchList,
        batch: NativeBatch,
        full: Option<ErrorCode>,
    ) {
        if let Err(batch) = list.push(batch) {
            self.discard_full(device, list, full);
            let _ = list.push(batch);
        }
    }

    /// Pushes the kept form `form` into `list`, as `push_or_discard` pushes a batch: an empty
    /// list takes it, its entries holding every part.
    pub(crate) fn push_kept_or_discard(
        &self,
        device: &GpuDevice,
        list: &mut BatchList,
        form: &KeptBatch,
        full: Option<ErrorCode>,
    ) {
        if list.push_kept(form).is_err() {
            self.discard_full(device, list, full);
            let _ = list.push_kept(form);
        }
    }

    /// Discards the full `list`, first noted as the refusal `full` of the image when given.
    fn discard_full(&self, device: &GpuDevice, list: &mut BatchList, full: Option<ErrorCode>) {
        if let Some(code) = full {
            self.refuse(code);
        }
        self.discard_list(device, list);
    }

    /// Marks the image in progress refused by `code` (see `refused`), its first code kept for
    /// the journal.
    pub(crate) fn refuse(&self, code: ErrorCode) {
        // Relaxed: read by the submission after the node, which the graph orders.
        self.refused.store(true, Ordering::Relaxed);
        if let Ok(mut first) = self.refusal.try_borrow_mut() {
            first.get_or_insert(code);
        }
    }

    /// Whether the image in progress is refused.
    pub(crate) fn is_refused(&self) -> bool {
        self.refused.load(Ordering::Relaxed)
    }

    /// Counts the image in progress refused and says it in the journal, channel `gpu`.
    pub(crate) fn say_refused(&self) {
        let code = self
            .refusal
            .try_borrow_mut()
            .ok()
            .and_then(|mut first| first.take())
            .unwrap_or(codes::USAGE_MISMATCH);
        let count = self.refused_images.fetch_add(1, Ordering::Relaxed) + 1;
        journal!(
            warn,
            GPU_CHANNEL,
            "an image refused by {}: what it had neither submitted nor deposited was discarded, the lists of its other queues already submitted or deposited run ({} images refused since the opening)",
            code,
            count
        );
    }

    /// Adds the commands an image skipped, by reason, to the counts since the opening: one
    /// atomic addition per reason that skipped any.
    pub(crate) fn count_skipped(&self, skipped: &[u32; SkipReason::COUNT]) {
        for (count, more) in self.skipped.iter().zip(skipped) {
            if *more > 0 {
                // Relaxed: a count shown, never a proof.
                count.fetch_add(u64::from(*more), Ordering::Relaxed);
            }
        }
    }

    /// The commands the images skipped at their encoding since the opening, by reason, in the
    /// order of `SkipReason::ALL`.
    pub(crate) fn skipped(&self) -> [u64; SkipReason::COUNT] {
        // Relaxed: a count shown, never a proof.
        core::array::from_fn(|reason| {
            self.skipped
                .get(reason)
                .map_or(0, |count| count.load(Ordering::Relaxed))
        })
    }

    /// Counts an image whose deposited batches the submission refused by `code`, and says it
    /// in the journal, channel `gpu`: its batches were discarded, its case says it refused.
    pub(crate) fn say_deposit_refused(&self, code: ErrorCode) {
        let count = self.refused_images.fetch_add(1, Ordering::Relaxed) + 1;
        journal!(
            warn,
            GPU_CHANNEL,
            "the deposited batches of an image refused by {}: discarded ({} images refused since the opening)",
            code,
            count
        );
    }

    /// The tapes lent, borrowed for reading by the plan or by a part; `None` when the cell is
    /// held (the image refused) or nothing is lent.
    fn lent(&self) -> Option<AtomicRef<'_, ImageTapes>> {
        let Ok(tapes) = self.tapes.try_borrow() else {
            self.refuse(codes::USAGE_MISMATCH);
            return None;
        };
        AtomicRef::filter_map(tapes, Option::as_ref)
    }

    /// The tapes lent, borrowed for the submission; `None` as for `lent`.
    pub(crate) fn lent_mut(&self) -> Option<AtomicRefMut<'_, ImageTapes>> {
        let Ok(tapes) = self.tapes.try_borrow_mut() else {
            self.refuse(codes::USAGE_MISMATCH);
            return None;
        };
        AtomicRefMut::filter_map(tapes, Option::as_mut)
    }

    /// Discards every batch of `list`, a fault of the device noted as the refusal of the image.
    pub(crate) fn discard_list(&self, device: &GpuDevice, list: &mut BatchList) {
        if list.holds_nothing() {
            return;
        }
        if let Err(error) = device.backend_ref().discard(list) {
            self.refuse(error.code());
        }
    }

    /// Puts `batch` in the list of its queue to be discarded with it; a full list is discarded
    /// first.
    fn throw(&self, device: &GpuDevice, batch: NativeBatch) {
        let Some(cell) = self.lists.get(widen(batch.queue().0)) else {
            return;
        };
        let Ok(mut list) = cell.try_borrow_mut() else {
            // The batch stays with nobody to end it: the list is held by a fault of
            // construction, said by the refusal of the image.
            self.refuse(codes::USAGE_MISMATCH);
            drop(batch);
            return;
        };
        self.push_or_discard(device, &mut list, batch, None);
    }

    /// The plan of the encoding: throws what a round before left, then shares the tapes in
    /// blocks queue by queue and starts the round. The most blocks of a queue.
    fn plan(&self, device: &GpuDevice, participants: u32) -> u32 {
        // Relaxed: the plan runs before the parts and the submission, ordered by the graph.
        self.refused.store(false, Ordering::Relaxed);
        if let Ok(mut first) = self.refusal.try_borrow_mut() {
            *first = None;
        }
        // A batch left filled in a case of the round before (an image refused, or a panic
        // between `encode` and `submit`): thrown, with what the list of its queue held.
        let mut thrown = false;
        for block in 0..self.blocks.cases() {
            match self.blocks.write(block, |case| case.take().0) {
                Ok(batch) if !batch.is_empty() => {
                    thrown = true;
                    self.throw(device, batch);
                }
                Ok(_) => {}
                Err(error) => {
                    self.refuse(error.code());
                    return 0;
                }
            }
        }
        // The kept forms a round before noted and no list received: thrown the same way.
        let Ok(mut notes) = self.kept.try_borrow_mut() else {
            self.refuse(codes::USAGE_MISMATCH);
            return 0;
        };
        self.throw_kept(device, &mut notes);
        if thrown {
            for cell in &self.lists {
                if let Ok(mut list) = cell.try_borrow_mut() {
                    self.discard_list(device, &mut list);
                }
            }
        }
        let Some(tapes) = self.lent() else {
            return 0;
        };
        // The parts the plan wants, noted before their bringing down to the reserves taken, so
        // that the next image takes as many; a part past the reserves taken never exists:
        // workers come since the reservation help elsewhere in this image.
        let wanted = participants.clamp(1, self.max_per_queue.max(1));
        // Relaxed: read by `claim_image_cases` of the next image, which the graph orders after.
        self.last_parts.store(wanted, Ordering::Relaxed);
        // Relaxed: written by `claim_image_cases` before the image, which the graph orders.
        let workers = wanted
            .min(self.reserved_parts.load(Ordering::Relaxed))
            .max(1);
        let queues = device.queues();
        let native_of = |tape: &CommandTape| queues.native(tape.header().queue).0;
        // Three passes over the tapes in all: the forms chosen and the words to encode summed,
        // the blocks of every queue counted, then written.
        let words = self.choose_forms(device, &tapes.tapes, workers, &mut notes);
        // Relaxed: a value of a setting, read alone.
        let floor = self.min_block_words.load(Ordering::Relaxed);
        let target = block_target(words, workers, floor).unwrap_or(u64::MAX);
        let natives = u32::try_from(self.lists.len()).unwrap_or(u32::MAX);
        let counts = share(
            &tapes.tapes,
            (device, native_of),
            natives,
            target,
            |_, _, _, _| {},
            |_, _| {},
        );
        // The starts of the blocks of each queue, summed.
        let mut starts = [0_u32; QueueRole::COUNT];
        let mut total = 0_u32;
        for (queue, (count, start)) in counts.iter().zip(&mut starts).enumerate() {
            *start = total;
            if let Some(shared) = self.starts.get(queue).filter(|_| queue < widen(natives)) {
                shared.store(total, Ordering::Relaxed);
            }
            total = total.saturating_add(*count);
        }
        let most = counts.iter().copied().max().unwrap_or(0);
        if let Some(end) = self.starts.get(widen(natives)) {
            end.store(total, Ordering::Relaxed);
        }
        if let Err(error) = self.blocks.begin(total) {
            self.refuse(error.code());
            return 0;
        }
        // Each block's tapes and queue written into its case, and each form chosen its blocks
        // before it: the notes come in the order of submission, as the forms do.
        let mut cursor = 0;
        share(
            &tapes.tapes,
            (device, native_of),
            natives,
            target,
            |queue, rank, first, last| {
                let at = starts
                    .get(widen(queue))
                    .map_or(u32::MAX, |start| start.saturating_add(rank));
                let written = self.blocks.write(at, |case| {
                    case.batch = NativeBatch::empty(BatchKind::Image, NativeQueue(queue));
                    case.first = first;
                    case.last = last;
                });
                if let Err(error) = written {
                    self.refuse(error.code());
                }
            },
            |rank, before| {
                while let Some(note) = notes.get_mut(cursor) {
                    cursor += 1;
                    if note.rank == rank {
                        note.before = before;
                        break;
                    }
                }
            },
        );
        if self.is_refused() { 0 } else { most }
    }

    /// The first pass of the plan over the kept tapes, in the order of submission: each asks its
    /// form when it is to ask; a form made is chosen, a closure of a block reserved from the
    /// budget (`gpu.pools.max_per_queue` − W') when it closes the current block of its queue
    /// that holds tapes, then verified, and noted in `notes`; the others are encoded in their
    /// block and counted. The service of the module asked once when a request entered. The
    /// words of the tapes to encode, a form chosen counting for none.
    fn choose_forms(
        &self,
        device: &GpuDevice,
        tapes: &[ImageTape],
        workers: u32,
        notes: &mut Vec<KeptNote>,
    ) -> u64 {
        let queues = device.queues();
        let mut closures = self.max_per_queue.saturating_sub(workers);
        // Per native queue, whether its current block holds a tape.
        let mut open = [false; QueueRole::COUNT];
        let mut asked = false;
        let mut reencoded = 0_u64;
        let mut words = 0_u64;
        for (rank, tape) in tapes.iter().enumerate() {
            let command = tape.command();
            if command.words() == 0 {
                continue;
            }
            let queue = queues.native(command.header().queue);
            let Some(open) = open.get_mut(widen(queue.0)) else {
                words = words.saturating_add(command.words());
                continue;
            };
            if let ImageTape::Kept(kept) = tape {
                if let Some((part, slot)) =
                    kept.choose(device, queue, *open, &mut closures, &mut asked)
                {
                    let note = KeptNote {
                        queue,
                        part,
                        slot,
                        rank: u32::try_from(rank).unwrap_or(u32::MAX),
                        before: 0,
                    };
                    if notes.len() < notes.capacity() {
                        notes.push(note);
                    } else {
                        // Never: a note per part, and the table has a place per part.
                        self.refuse(codes::TABLE_FULL);
                    }
                    *open = false;
                    continue;
                }
                reencoded += 1;
            }
            // Encoded in its block.
            *open = true;
            words = words.saturating_add(command.words());
        }
        if reencoded > 0 {
            // Relaxed: a count shown, never a proof.
            self.kept_reencoded.fetch_add(reencoded, Ordering::Relaxed);
        }
        if asked {
            device.ask_kept_service();
        }
        words
    }

    /// Encodes, for each part of `parts`, the block of that rank of each native queue.
    fn encode_parts(&self, device: &GpuDevice, ctx: &TaskContext<'_>, parts: Range<u32>) {
        let Some(tapes) = self.lent() else {
            return;
        };
        let handles = device.handles();
        let queues = device.queues();
        for part in parts {
            let ends = self.starts.iter().skip(1);
            for (queue, (start, end)) in self.starts.iter().zip(ends).enumerate() {
                // Relaxed: written by the plan, which the scheduler orders before the parts.
                let block = start.load(Ordering::Relaxed).saturating_add(part);
                if block >= end.load(Ordering::Relaxed) {
                    continue;
                }
                let native = queue_at(queue);
                let written = self.blocks.write(block, |case| {
                    let first = widen(case.first);
                    let last = widen(case.last);
                    let mut run = ctx
                        .scratch()
                        .vec_with_capacity(last.saturating_sub(first).saturating_add(1));
                    let encode = |run: &[&CommandTape], case: &mut ImageBlock| {
                        let report = device.backend_ref().encode(
                            run,
                            &handles,
                            part,
                            HeadCuts::NONE,
                            &mut case.batch,
                        );
                        if report.refused.is_some() {
                            // Nothing encoded: the retry encodes them as the first time.
                            give_encoding_back(run);
                        }
                        add(&mut case.report, &report);
                    };
                    // The tapes of the queue of the block, in the order of the image, in one
                    // call: those of the other queues and the empty ones are passed over without
                    // cutting the run, which only a kept form resubmitted cuts (never in the
                    // middle of a block, which closes at each).
                    for image_tape in tapes.tapes.get(first..=last).unwrap_or(&[]) {
                        let tape = image_tape.command();
                        if queues.native(tape.header().queue) != native || tape.words() == 0 {
                            continue;
                        }
                        if image_tape.resubmitted(device) {
                            if !run.is_empty() {
                                encode(&run, case);
                                run.clear();
                            }
                        } else if tape.header().region.lease().is_some() {
                            // The region of a lease is the background's alone: in every build,
                            // the tape is skipped and said.
                            skip_faulty(&mut case.report, tape, LEASE_IN_IMAGE);
                        } else if tape.take_encoding() {
                            run.push(tape);
                        } else {
                            skip_faulty(&mut case.report, tape, ENCODED_AGAIN);
                        }
                    }
                    if !run.is_empty() {
                        encode(&run, case);
                    }
                });
                if let Err(error) = written {
                    self.refuse(error.code());
                }
            }
        }
    }
}

/// A tape that writes a case of reading back and was encoded already: encoded again, it would
/// write a case its ring may have given to a new ticket.
pub(crate) const ENCODED_AGAIN: GpuError = GpuError::UsageMismatch {
    what: "a tape that reads back, encoded again",
};

/// A tape of the image that names the background region of a lease.
const LEASE_IN_IMAGE: GpuError = GpuError::UsageMismatch {
    what: "a tape of an image that names a background region",
};

/// Counts in `sum` the commands of `tape`, refused before the encoding by `refusal`: at fault.
fn skip_faulty(sum: &mut EncodeReport, tape: &CommandTape, refusal: GpuError) {
    if let Some(count) = sum.skipped.get_mut(SkipReason::Faulty as usize) {
        *count = count.saturating_add(tape.commands());
    }
    sum.first_skip.get_or_insert(refusal);
}

/// Adds what an encoding did to `sum`: the counts added, the first skip and the first refusal
/// kept.
pub(crate) fn add(sum: &mut EncodeReport, report: &EncodeReport) {
    sum.commands = sum.commands.saturating_add(report.commands);
    for (count, more) in sum.skipped.iter_mut().zip(report.skipped) {
        *count = count.saturating_add(more);
    }
    if sum.first_skip.is_none() {
        sum.first_skip = report.first_skip;
    }
    if sum.refused.is_none() {
        sum.refused = report.refused;
    }
}

/// The words a block aims at (§3.10 point 2): `total`, the words of the image to encode,
/// divided by `workers`, rounded up, never under `floor`; `None` when the image has no word to
/// encode.
fn block_target(total: u64, workers: u32, floor: u32) -> Option<u64> {
    (total > 0).then(|| {
        total
            .div_ceil(u64::from(workers.max(1)))
            .max(u64::from(floor))
    })
}

/// The sharing of one native queue on the way: its blocks closed, the words of its current
/// block, and the ranks of the first and of the last tape of that block.
#[derive(Clone, Copy, Default)]
struct Sharing {
    count: u32,
    words: u64,
    open: Option<(u32, u32)>,
}

/// Shares the tapes of the first `natives` native queues in blocks (§3.10 point 3), every
/// queue in the same pass: the tapes of a queue, in the order of submission, are added to its
/// current block while it stays under `target`. Calls `block` with the queue, the rank of the
/// block in its queue, and the ranks of its first and of its last tape; returns the blocks of
/// each queue. A tape without a word enters no block. A kept form resubmitted on the device
/// enters none either: it closes the current block of its queue, and `form` is called with the
/// rank of its tape and the blocks of its queue before it, in the order of submission. One
/// pass, no allocation.
fn share(
    tapes: &[ImageTape],
    (device, native_of): (&GpuDevice, impl Fn(&CommandTape) -> u32),
    natives: u32,
    target: u64,
    mut block: impl FnMut(u32, u32, u32, u32),
    mut form: impl FnMut(u32, u32),
) -> [u32; QueueRole::COUNT] {
    let mut sharing = [Sharing::default(); QueueRole::COUNT];
    for (rank, image_tape) in tapes.iter().enumerate() {
        let tape = image_tape.command();
        let queue = native_of(tape);
        let Some(on) = sharing
            .get_mut(widen(queue))
            .filter(|_| tape.words() > 0 && queue < natives)
        else {
            continue;
        };
        let rank = u32::try_from(rank).unwrap_or(u32::MAX);
        if image_tape.resubmitted(device) {
            if let Some((first, last)) = on.open.take() {
                block(queue, on.count, first, last);
                on.count += 1;
                on.words = 0;
            }
            form(rank, on.count);
            continue;
        }
        let (first, _) = on.open.unwrap_or((rank, rank));
        on.open = Some((first, rank));
        on.words = on.words.saturating_add(tape.words());
        if on.words >= target {
            block(queue, on.count, first, rank);
            on.count += 1;
            on.words = 0;
            on.open = None;
        }
    }
    let mut counts = [0; QueueRole::COUNT];
    for (queue, (on, count)) in sharing.iter_mut().zip(&mut counts).enumerate() {
        if let Some((first, last)) = on.open {
            block(
                u32::try_from(queue).unwrap_or(u32::MAX),
                on.count,
                first,
                last,
            );
            on.count += 1;
        }
        *count = on.count;
    }
    counts
}

/// The node that encodes the tapes of an image (§3.10, §13): its plan shares them in blocks,
/// queue by queue; its part of rank j encodes the block of rank j of each native queue. It
/// holds its device weakly: the device closed, it does nothing.
#[derive(Debug)]
pub struct NativeEncodeTask {
    device: Weak<GpuDevice>,
}

impl NativeEncodeTask {
    /// The encoding node of `device`, off the image.
    pub fn new(device: &Arc<GpuDevice>) -> Self {
        Self {
            device: Arc::downgrade(device),
        }
    }
}

impl FrameTask for NativeEncodeTask {
    fn plan(&self, input: &PlanInput) -> WorkPlan {
        let blocks = self
            .device
            .upgrade()
            .map_or(0, |device| device.image.plan(&device, input.participants));
        WorkPlan { blocks, rows: None }
    }

    fn run(&self, ctx: &TaskContext<'_>, blocks: Range<u32>) -> Result<(), TaskFault> {
        if let Some(device) = self.device.upgrade() {
            device.image.encode_parts(&device, ctx, blocks);
        }
        Ok(())
    }
}

impl GpuDevice {
    /// A list of the tapes of an image, its places reserved now: off the image, one
    /// allocation.
    pub fn new_image_tapes(&self) -> ImageTapes {
        ImageTapes {
            tapes: Vec::with_capacity(self.image.tape_places),
            waits: [0; WAIT_PAIRS],
        }
    }

    /// Lends `tapes` for the image about to be encoded, before its encoding node. Never waits,
    /// never allocates.
    ///
    /// # Errors
    ///
    /// The list itself when one is lent already or the cell is borrowed: a fault of
    /// construction the caller says; the image then has nothing to encode nor to submit.
    pub fn lend_image_tapes(&self, tapes: ImageTapes) -> Result<(), ImageTapes> {
        let Ok(mut lent) = self.image.tapes.try_borrow_mut() else {
            return Err(tapes);
        };
        if lent.is_some() {
            return Err(tapes);
        }
        *lent = Some(tapes);
        Ok(())
    }

    /// Takes back the tapes lent, after the submission of the image; `None` when nothing is
    /// lent or the cell is borrowed. Never waits, never allocates.
    pub fn take_back_image_tapes(&self) -> Option<ImageTapes> {
        self.image.tapes.try_borrow_mut().ok()?.take()
    }
}

#[cfg(test)]
pub(crate) mod tests {
    use super::*;
    use crate::backend::submit::{BatchKind, BatchList, NativeBatch};
    use crate::handle_table::Resolved;
    use crate::memory::kinds::{BufferDesc, BufferUsage};
    use crate::model::handles::BufferId;
    use crate::readback::{ReadOutcome, ReadSource, ReadTicket, ReadbackRing};
    use crate::retire::tests::{buffer_desc, device, reference};
    use crate::settings::memory::setting_key;
    use crate::settings::surface::SURFACE_MAX_LOWEST;
    use crate::settings::tape::{
        GpuPoolSettings, POOL_BACKGROUND_LOWEST, POOL_GROWTH_LOWEST, POOL_SPARE_LOWEST,
    };
    use crate::tape::format::{BufferRange, BufferRef, HandleKind, HandleWord};
    use crate::tape::recorder::{PassHeader, PassRegion};
    use t3dd_base::ModuleName;
    use t3dd_tasks::{
        AttachedRole, AttachedThread, Band, Choice, CoreOccupancy, Count, ExclusiveTask, GraphSlot,
        GraphSpec, NativeThreads, NodeKind, NodeSpec, RunWait, Scheduler, SchedulerConfig,
        VersionBase,
    };
    use t3dd_topology::{CpuTopology, LevelDescription, TopologyDescription};

    use crate::submit::SubmitTask;

    /// A scheduler of `frame` workers of frame, whose service never helps the frame, running
    /// the graph of an image of one device: its encoding, then its submission.
    pub(crate) struct Images {
        me: AttachedThread,
        slot: GraphSlot,
        // Dropped last: the thread attached and the graph go before it.
        _scheduler: Scheduler,
    }

    impl Images {
        /// The graph of the images of `device`, on `frame` workers of frame.
        pub(crate) fn new(device: &Arc<GpuDevice>, frame: u32) -> Self {
            Self::of(device, frame, true)
        }

        /// The graph of the encoding alone of the images of `device`, on `frame` workers of
        /// frame: the test submits.
        pub(crate) fn encoding(device: &Arc<GpuDevice>, frame: u32) -> Self {
            Self::of(device, frame, false)
        }

        /// The graph of the images of `device`, on `frame` workers of frame, its submission
        /// node when `submits`.
        fn of(device: &Arc<GpuDevice>, frame: u32, submits: bool) -> Self {
            let description = TopologyDescription::of_levels(
                vec![LevelDescription::cores("Performance", 4)],
                128,
                16_384,
            );
            let topology = CpuTopology::from_description(&description)
                .unwrap_or_else(|error| panic!("a topology: {error}"));
            let config = SchedulerConfig {
                frame_workers: Count::Set(frame),
                service_workers: Count::Set(1),
                max_participants: Count::Set(frame + 2),
                service_helps_frame: Choice::Off,
                stack_bytes_frame: 256 << 10,
                stack_bytes_service: 256 << 10,
                arena_initial_bytes: Some(64 << 10),
                ..SchedulerConfig::default()
            };
            let scheduler = Scheduler::start_with(&config, &topology, Box::new(NativeThreads))
                .unwrap_or_else(|error| panic!("a scheduler: {error}"));
            let me = scheduler
                .attach_current_thread(AttachedRole::Participant("test"), CoreOccupancy::Sleeping)
                .unwrap_or_else(|error| panic!("attached: {error}"));
            let module = ModuleName("gpu");
            let mut nodes = vec![NodeSpec::new(
                "encode",
                module,
                NodeKind::Parallel(Box::new(NativeEncodeTask::new(device))),
            )];
            if submits {
                let submit: Box<dyn ExclusiveTask> = Box::new(SubmitTask::new(device));
                nodes.push(NodeSpec::new("submit", module, NodeKind::Exclusive(submit)));
            }
            let spec = GraphSpec::new("image", nodes);
            let slot = scheduler
                .reserve_graph_slot()
                .unwrap_or_else(|error| panic!("a slot: {error}"));
            let compiled = scheduler
                .compile_graph(spec)
                .unwrap_or_else(|error| panic!("compiled: {error}"));
            let Ok(bound) = compiled.bind(&mut ()) else {
                panic!("the graph of an image is bound");
            };
            if let Err(refused) = scheduler.install_graph(slot, bound) {
                panic!("installed: {}", refused.error);
            }
            Self {
                me,
                slot,
                _scheduler: scheduler,
            }
        }

        /// Runs the graph of one image, to its end.
        pub(crate) fn run(&mut self) {
            let ticket = self
                .me
                .run_graph(self.slot, Band::Frame, VersionBase(0))
                .unwrap_or_else(|error| panic!("a run: {error}"));
            loop {
                match self.me.wait(ticket) {
                    Ok(RunWait::Finished(_)) => break,
                    Ok(RunWait::NotYet) => {}
                    Err(error) => panic!("a wait: {error}"),
                }
            }
        }
    }

    /// A buffer of `words` words of four bytes on `device`, a source and a target of copies.
    pub(crate) fn buffer(device: &GpuDevice, words: u64) -> BufferId {
        let desc = buffer_desc(words * 4);
        let desc = BufferDesc {
            usage: desc.usage.with(BufferUsage::COPY_SOURCE),
            ..desc
        };
        device
            .create_buffer(&desc, None)
            .unwrap_or_else(|error| panic!("a buffer: {error}"))
    }

    /// The words of `buffer` on `device`.
    pub(crate) fn words(device: &GpuDevice, buffer: BufferId) -> Vec<u32> {
        let word = HandleWord::of(HandleKind::Buffer, buffer.raw());
        let Resolved::Live(slot) = device.handles().resolve(word) else {
            panic!("a live buffer");
        };
        let mut read = Vec::new();
        assert!(reference(device).read_content(slot, &mut |bytes| {
            read = bytes
                .as_chunks::<4>()
                .0
                .iter()
                .map(|word| u32::from_le_bytes(*word))
                .collect();
        }));
        read
    }

    #[test]
    fn a_block_is_encoded_in_one_call() {
        use crate::retire::tests::{device_counting_encodes, every_queue_native};

        let mut options = every_queue_native();
        // One block per queue: the floor of a block past every word of the image.
        options.tapes.encode.min_block_words = 1 << 20;
        let (device, encodes) = device_counting_encodes(&options);
        let device = Arc::new(device);
        let mut images = Images::new(&device, 2);
        let (main_last, main_each) = (buffer(&device, 1), buffer(&device, 4));
        let (copy_last, copy_each) = (buffer(&device, 1), buffer(&device, 4));
        let empty = || {
            let header = PassHeader {
                pass: 9,
                queue: QueueRole::Main,
                region: PassRegion::without(),
                accesses: &[],
            };
            let tape = device
                .begin_copy(&header)
                .and_then(crate::tape::recorder::PassRecorder::finish)
                .unwrap_or_else(|error| panic!("an empty tape: {error}"));
            ImageTape::Recorded(tape)
        };
        // The tapes of the main queue and of the copy queue alternate, with empty tapes between.
        assert_eq!(device.claim_image_cases(0), Ok(()));
        let mut tapes = device.new_image_tapes();
        for rank in 0..4 {
            let main = ranked_tape(&device, QueueRole::Main, rank, main_last, main_each);
            let copy = ranked_tape(&device, QueueRole::Copy, rank, copy_last, copy_each);
            for tape in [main, empty(), copy, empty()] {
                assert!(tapes.push(tape).is_ok());
            }
        }
        assert!(device.lend_image_tapes(tapes).is_ok());
        encodes.store(0, Ordering::SeqCst);
        images.run();
        assert!(device.take_back_image_tapes().is_some());
        // One call per block, one block per queue; each queue ran its commands in their order.
        assert_eq!(encodes.load(Ordering::SeqCst), 2);
        assert_eq!(words(&device, main_each), [1, 2, 3, 4]);
        assert_eq!(words(&device, main_last), [4]);
        assert_eq!(words(&device, copy_each), [1, 2, 3, 4]);
        assert_eq!(words(&device, copy_last), [4]);
    }

    /// A tape on `role` of rank `rank`: it fills the whole of `last` with `rank` + 1, then the
    /// word `rank` of `each` with `rank` + 1.
    pub(crate) fn ranked_tape(
        device: &GpuDevice,
        role: QueueRole,
        rank: u32,
        last: BufferId,
        each: BufferId,
    ) -> ImageTape {
        let header = PassHeader {
            pass: rank + 1,
            queue: role,
            region: PassRegion::without(),
            accesses: &[],
        };
        let mut pass = device
            .begin_copy(&header)
            .unwrap_or_else(|error| panic!("a pass: {error}"));
        pass.fill_buffer(
            BufferRange {
                buffer: BufferRef::Buffer(last),
                offset: 0,
                bytes: 4,
            },
            rank + 1,
        );
        pass.fill_buffer(
            BufferRange {
                buffer: BufferRef::Buffer(each),
                offset: u64::from(rank) * 4,
                bytes: 4,
            },
            rank + 1,
        );
        ImageTape::Recorded(
            pass.finish()
                .unwrap_or_else(|error| panic!("a tape: {error}")),
        )
    }

    /// Lends `count` ranked tapes of the main queue to `device`, filling `last` and `each`.
    pub(crate) fn lend_ranked(device: &GpuDevice, count: u32, last: BufferId, each: BufferId) {
        let mut tapes = device.new_image_tapes();
        for rank in 0..count {
            let tape = ranked_tape(device, QueueRole::Main, rank, last, each);
            assert!(tapes.push(tape).is_ok());
        }
        assert!(device.lend_image_tapes(tapes).is_ok());
    }

    /// The blocks of the last round, with their first and last tapes.
    pub(crate) fn blocks_of(device: &GpuDevice) -> Vec<(u32, u32)> {
        device
            .image
            .blocks
            .read_in_order()
            .filter_map(|case| case.value().map(|block| (block.first, block.last)))
            .collect()
    }

    /// `options` with `image_cases` cases of image, the reservoirs and the surfaces at their
    /// lowest bounds, and `gpu.pools.max_per_queue` at its floor, the fewest places that hold
    /// them all: B is `image_cases`. The floor read from the refusal of
    /// `gpu.pools.max_per_queue` one place under it; any other answer is a fault of the test.
    pub(crate) fn at_the_case_floor(mut options: DeviceOptions, image_cases: u32) -> DeviceOptions {
        let pools = &mut options.tapes.pools;
        pools.spare = POOL_SPARE_LOWEST;
        pools.background = POOL_BACKGROUND_LOWEST;
        pools.max_growth_factor = POOL_GROWTH_LOWEST;
        pools.image_cases = image_cases;
        options.surfaces.surface.max = SURFACE_MAX_LOWEST;
        options.tapes.pools.max_per_queue = 1;
        let max_per_queue = setting_key(GpuPoolSettings::MAX_PER_QUEUE);
        match options.image_case_bound() {
            Err(GpuError::SettingOutOfRange { key, lowest, .. }) if key == max_per_queue => {
                options.tapes.pools.max_per_queue = u32::try_from(lowest).unwrap_or(u32::MAX);
            }
            other => panic!("one place is under the floor of {max_per_queue}: {other:?}"),
        }
        options
    }

    /// The images refused since the opening.
    pub(crate) fn refused_images(device: &GpuDevice) -> u64 {
        device.image.refused_images.load(Ordering::Relaxed)
    }

    #[test]
    fn parts_stay_under_max_per_queue() {
        // Reserves and participants both past `gpu.pools.max_per_queue`: the plan shares the
        // image in `max_per_queue` parts, never more.
        let device = Arc::new(device(&at_the_case_floor(DeviceOptions::default(), 2)));
        let most = device.image.max_per_queue;
        let past = most + 2;
        // `past` tapes per part: shared among `past` parts, a block would hold fewer, and the
        // blocks would pass `most`.
        let tapes = most * past;
        let (last, each) = (buffer(&device, 1), buffer(&device, u64::from(tapes)));
        lend_ranked(&device, tapes, last, each);
        // No floor of words: only the parts bound the blocks.
        device.image.min_block_words.store(1, Ordering::Relaxed);
        device.image.reserved_parts.store(past, Ordering::Relaxed);
        assert_eq!(
            device.image.plan(&device, past),
            most,
            "the blocks of the queue"
        );
        assert!(!device.image.is_refused());
        assert_eq!(
            device.image.last_parts.load(Ordering::Relaxed),
            most,
            "the parts the plan wanted"
        );
        assert_eq!(blocks_of(&device).len(), widen(most));
        assert!(device.take_back_image_tapes().is_some());
    }

    #[test]
    fn a_plan_never_passes_the_reserved_parts() {
        let device = Arc::new(device(&at_the_case_floor(DeviceOptions::default(), 4)));
        // The realization takes two parts: its other cases are not made yet.
        reference(&device).reserve_at_most(2);
        let (last, each) = (buffer(&device, 1), buffer(&device, 8));
        let mut images = Images::new(&device, 4);
        assert_eq!(device.claim_image_cases(0), Ok(()));
        lend_ranked(&device, 8, last, each);
        images.run();
        assert!(device.take_back_image_tapes().is_some());
        assert_eq!(refused_images(&device), 0);
        assert_eq!(
            blocks_of(&device),
            [(0, 3), (4, 7)],
            "four workers, two parts reserved, two blocks"
        );
        assert_eq!(words(&device, each), [1, 2, 3, 4, 5, 6, 7, 8]);
    }

    #[test]
    fn a_thin_image_does_not_narrow_the_next_ones() {
        let device = device(&at_the_case_floor(DeviceOptions::default(), 4));
        let (last, each) = (buffer(&device, 1), buffer(&device, 8));
        // One image at one participant, then three at four: each claimed before its plan.
        let mut parts = Vec::new();
        for participants in [1, 4, 4, 4] {
            assert_eq!(device.claim_image_cases(0), Ok(()));
            lend_ranked(&device, 8, last, each);
            parts.push(device.image.plan(&device, participants));
            assert!(device.take_back_image_tapes().is_some());
        }
        // The thin image takes one part; the next one, claimed with its plan, still one; then
        // as many as the workers.
        assert_eq!(parts, [1, 1, 4, 4]);
    }

    #[test]
    fn encode_blocks_follow_worker_count() {
        let device = device(&at_the_case_floor(DeviceOptions::default(), 64));
        let (last, each) = (buffer(&device, 1), buffer(&device, 12));
        lend_ranked(&device, 12, last, each);
        for (workers, expected) in [
            (1, &[(0, 11)][..]),
            (2, &[(0, 5), (6, 11)][..]),
            (3, &[(0, 3), (4, 7), (8, 11)][..]),
        ] {
            let parts = device.image.plan(&device, workers);
            assert_eq!(parts, workers);
            assert_eq!(blocks_of(&device), expected, "at {workers} workers");
        }
        // At 64 workers, one tape per block, in the order of submission, never past 64 parts.
        assert_eq!(device.image.plan(&device, 64), 12);
        let blocks = blocks_of(&device);
        assert_eq!(blocks.len(), 12);
        assert!(
            blocks
                .iter()
                .zip(0..)
                .all(|(block, rank)| *block == (rank, rank))
        );
        assert!(device.take_back_image_tapes().is_some());
    }

    #[test]
    fn a_borrowed_image_list_refuses_its_image() {
        let device = Arc::new(device(&DeviceOptions::default()));
        let (last, each) = (buffer(&device, 1), buffer(&device, 2));
        let mut images = Images::new(&device, 2);
        lend_ranked(&device, 2, last, each);
        let held = device
            .image
            .lists
            .first()
            .map(AtomicRefCell::try_borrow_mut);
        assert!(matches!(held, Some(Ok(_))));
        images.run();
        drop(held);
        assert!(device.take_back_image_tapes().is_some());
        assert_eq!(refused_images(&device), 1, "the fault counted");
        assert_eq!(words(&device, each), [0, 0], "nothing submitted");
        let left = device
            .image
            .blocks
            .read_in_order()
            .filter(|case| case.value().is_some_and(|block| !block.batch.is_empty()))
            .count();
        assert!(left > 0, "the batches stayed in their cases");
        // The next image throws them, then submits its own.
        lend_ranked(&device, 2, last, each);
        images.run();
        assert!(device.take_back_image_tapes().is_some());
        assert_eq!(refused_images(&device), 1);
        assert_eq!(words(&device, each), [1, 2]);
        assert!(
            device
                .image
                .blocks
                .read_in_order()
                .all(|case| case.value().is_some_and(|block| block.batch.is_empty()))
        );
        // A kept form of the copy queue, noted at the plan of an image whose main list is
        // borrowed: put in the list of its queue and discarded, none left noted.
        let ImageTape::Recorded(copy) = ranked_tape(&device, QueueRole::Copy, 0, last, each) else {
            panic!("a recorded tape");
        };
        let kept = copy.keep().unwrap_or_else(|error| panic!("kept: {error}"));
        assert!(kept.ask_form(&device));
        device.serve_kept_forms();
        lend_all(
            &device,
            vec![
                ranked_tape(&device, QueueRole::Main, 1, last, each),
                ImageTape::Kept(kept),
            ],
        );
        let held = device
            .image
            .lists
            .first()
            .map(AtomicRefCell::try_borrow_mut);
        assert!(matches!(held, Some(Ok(_))));
        images.run();
        drop(held);
        assert_eq!(refused_images(&device), 2, "the fault counted");
        let noted = device.image.kept.try_borrow().map(|notes| notes.len());
        assert_eq!(noted.ok(), Some(0), "no kept form left noted");
        drop(device.take_back_image_tapes());
    }

    #[test]
    fn an_unsubmitted_batch_is_discarded_in_its_image() {
        use crate::memory::kinds::DeviceObject;

        let device = Arc::new(device(&DeviceOptions::default()));
        let (last, each) = (buffer(&device, 1), buffer(&device, 2));
        let mut images = Images::new(&device, 2);
        assert_eq!(device.claim_image_cases(0), Ok(()));
        lend_ranked(&device, 2, last, each);
        // The tapes kept borrowed for reading: the encoding runs, the submission cannot take
        // them, and the image is refused after its batches were encoded.
        let held = device.image.tapes.try_borrow();
        assert!(held.is_ok());
        images.run();
        drop(held);
        assert_eq!(refused_images(&device), 1, "the fault counted");
        assert_eq!(words(&device, each), [0, 0], "nothing submitted");
        assert!(device.take_back_image_tapes().is_some());
        let left = |device: &GpuDevice| {
            device.image.lists.iter().any(|cell| {
                cell.try_borrow()
                    .map_or(true, |list| !list.as_slice().is_empty())
            }) || device
                .image
                .blocks
                .read_in_order()
                .any(|case| case.value().is_some_and(|block| !block.batch.is_empty()))
        };
        assert!(!left(&device), "no batch left after its image");
        // On the reference, which holds no epoch per batch, each case of a batch of images free.
        for queue in 0..device.queues().native_count() {
            assert_eq!(
                reference(&device).image_cases_taken(NativeQueue(queue)),
                0,
                "every case of the queue {queue} free"
            );
        }
        // Its batches discarded in the same image: their epoch closes, and the buffer they
        // named, destroyed, is given back by the service points that follow.
        assert_eq!(device.destroy(DeviceObject::Buffer(each)), Ok(()));
        let released: u32 = (0..3).map(|_| device.serve_objects().released).sum();
        assert_eq!(released, 1, "the buffer given back");
    }

    /// A tape of a pass of copies on the main queue, what `record` writes.
    fn copy_pass(
        device: &GpuDevice,
        record: impl FnOnce(&mut crate::tape::recorder::PassRecorder<'_>),
    ) -> CommandTape {
        let header = PassHeader {
            pass: 1,
            queue: QueueRole::Main,
            region: PassRegion::without(),
            accesses: &[],
        };
        let mut pass = device
            .begin_copy(&header)
            .unwrap_or_else(|error| panic!("a pass: {error}"));
        record(&mut pass);
        pass.finish()
            .unwrap_or_else(|error| panic!("a tape: {error}"))
    }

    /// A tape that reads the word of `buffer` back into `ring`, and its ticket.
    fn read_word(
        device: &GpuDevice,
        ring: &ReadbackRing,
        buffer: BufferId,
    ) -> (CommandTape, ReadTicket) {
        let mut ticket = None;
        let tape = copy_pass(device, |pass| {
            let whole = BufferRange {
                buffer: BufferRef::Buffer(buffer),
                offset: 0,
                bytes: 4,
            };
            ticket = pass.read_back(ring, ReadSource::Buffer(whole)).ok();
        });
        (tape, ticket.unwrap_or_else(|| panic!("a ticket")))
    }

    /// Lends `tapes` to `device` for its next image.
    fn lend(device: &GpuDevice, tapes: Vec<CommandTape>) {
        let mut lent = device.new_image_tapes();
        for tape in tapes {
            assert!(lent.push(ImageTape::Recorded(tape)).is_ok());
        }
        assert!(device.lend_image_tapes(lent).is_ok());
    }

    /// Takes the tapes of the last image back, recorded ones in their order.
    fn taken_back(device: &GpuDevice) -> Vec<CommandTape> {
        let mut tapes = device
            .take_back_image_tapes()
            .unwrap_or_else(|| panic!("the tapes given back"));
        tapes
            .drain()
            .filter_map(|tape| match tape {
                ImageTape::Recorded(tape) => Some(tape),
                ImageTape::Kept(_) => None,
            })
            .collect()
    }

    #[test]
    fn a_kept_tape_gets_its_form_at_the_service_point() {
        let device = Arc::new(device(&DeviceOptions::default()));
        let target = buffer(&device, 1);
        let fill = copy_pass(&device, |pass| {
            let whole = BufferRange {
                buffer: BufferRef::Buffer(target),
                offset: 0,
                bytes: 4,
            };
            pass.fill_buffer(whole, 1);
        });
        let kept = fill.keep().unwrap_or_else(|error| panic!("kept: {error}"));
        let mut tapes = device.new_image_tapes();
        assert!(tapes.push(ImageTape::Kept(kept)).is_ok());
        assert!(device.lend_image_tapes(tapes).is_ok());
        let mut images = Images::new(&device, 1);
        // Image 1: no form yet; the plan asks it.
        images.run();
        let mut tapes = device
            .take_back_image_tapes()
            .unwrap_or_else(|| panic!("the tapes given back"));
        assert_eq!(words(&device, target), [1], "the tape encoded in the image");
        let has_form = |tapes: &ImageTapes| {
            tapes.tapes.iter().any(|tape| match tape {
                ImageTape::Kept(kept) => kept.form_guard().is_some(),
                ImageTape::Recorded(_) => false,
            })
        };
        assert!(!has_form(&tapes), "no form made in the image");
        assert_eq!(device.image.kept_reencoded(), 1, "encoded, counted");
        // The service point makes it.
        device.serve_kept_forms();
        assert!(has_form(&tapes), "the form made at the service point");
        // Image 2: a recorded tape sets the target to 0, then the form runs after it.
        let zero = copy_pass(&device, |pass| {
            let whole = BufferRange {
                buffer: BufferRef::Buffer(target),
                offset: 0,
                bytes: 4,
            };
            pass.fill_buffer(whole, 0);
        });
        let kept = tapes.drain().find_map(|tape| match tape {
            ImageTape::Kept(kept) => Some(kept),
            ImageTape::Recorded(_) => None,
        });
        let mut tapes = device.new_image_tapes();
        assert!(tapes.push(ImageTape::Recorded(zero)).is_ok());
        assert!(
            tapes
                .push(ImageTape::Kept(
                    kept.unwrap_or_else(|| panic!("the kept tape"))
                ))
                .is_ok()
        );
        assert!(device.lend_image_tapes(tapes).is_ok());
        images.run();
        assert_eq!(words(&device, target), [1], "the form ran after the tape");
        assert_eq!(blocks_of(&device), [(0, 0)], "no block carries the form");
        assert_eq!(
            device.image.kept_reencoded(),
            1,
            "resubmitted, not encoded again"
        );
        assert_eq!(refused_images(&device), 0);
        drop(taken_back(&device));
    }

    /// A tape of the main queue that fills the word of `buffer` with `value`.
    fn fill_word(device: &GpuDevice, buffer: BufferId, value: u32) -> CommandTape {
        copy_pass(device, |pass| {
            let whole = BufferRange {
                buffer: BufferRef::Buffer(buffer),
                offset: 0,
                bytes: 4,
            };
            pass.fill_buffer(whole, value);
        })
    }

    /// A kept tape of the main queue that copies the word of `from` into `to`, its form made.
    pub(crate) fn kept_copy_word(device: &GpuDevice, from: BufferId, to: BufferId) -> KeptTape {
        let copy = copy_pass(device, |pass| {
            pass.copy_buffer(&crate::tape::format::BufferCopy {
                from: BufferRange {
                    buffer: BufferRef::Buffer(from),
                    offset: 0,
                    bytes: 4,
                },
                to,
                to_offset: 0,
            });
        });
        let kept = copy.keep().unwrap_or_else(|error| panic!("kept: {error}"));
        assert!(kept.ask_form(device));
        device.serve_kept_forms();
        assert!(kept.form_guard().is_some(), "its form made");
        kept
    }

    /// Lends `tapes` to `device`, in their order.
    fn lend_all(device: &GpuDevice, tapes: Vec<ImageTape>) {
        let mut lent = device.new_image_tapes();
        for tape in tapes {
            assert!(lent.push(tape).is_ok());
        }
        assert!(device.lend_image_tapes(lent).is_ok());
    }

    #[test]
    fn a_queue_says_what_was_submitted() {
        use crate::commands::memory::queue_list_of;

        let device = Arc::new(device(&DeviceOptions::default()));
        let main = device.queues().native(QueueRole::Main);
        let said = |device: &GpuDevice| {
            queue_list_of(device)
                .queues
                .iter()
                .find(|line| line.role == QueueRole::Main.as_str())
                .map(|line| line.submitted)
        };
        assert_eq!(said(&device), Some(0), "nothing submitted yet");
        let x = buffer(&device, 1);
        lend_all(&device, vec![ImageTape::Recorded(fill_word(&device, x, 1))]);
        let mut images = Images::new(&device, 1);
        images.run();
        assert_eq!(refused_images(&device), 0);
        let submitted = device.last_submitted(main);
        assert_ne!(submitted, 0);
        assert_eq!(said(&device), Some(submitted), "the value of the image");
        drop(taken_back(&device));
    }

    #[test]
    fn a_kept_form_keeps_its_place_in_its_queue() {
        let device = Arc::new(device(&DeviceOptions::default()));
        let main = device.queues().native(QueueRole::Main);
        let (x, y) = (buffer(&device, 1), buffer(&device, 1));
        let kept = kept_copy_word(&device, x, y);
        lend_all(
            &device,
            vec![
                ImageTape::Recorded(fill_word(&device, x, 1)),
                ImageTape::Kept(kept),
                ImageTape::Recorded(fill_word(&device, x, 2)),
            ],
        );
        let mut images = Images::new(&device, 2);
        let before = device.last_submitted(main);
        images.run();
        assert_eq!(refused_images(&device), 0);
        // The count first: a form sent apart, before or after its neighbours, is one
        // submission too many even when the order holds.
        assert_eq!(
            device.last_submitted(main),
            before + 1,
            "one submission on the queue"
        );
        assert_eq!(words(&device, y), [1], "the form ran between the two fills");
        assert_eq!(words(&device, x), [2]);
        assert_eq!(device.image.kept_reencoded(), 0, "resubmitted");
        drop(taken_back(&device));
    }

    /// Takes the tapes of the last image back: its kept tape.
    fn kept_back(device: &GpuDevice) -> KeptTape {
        device
            .take_back_image_tapes()
            .and_then(|mut tapes| {
                tapes.drain().find_map(|tape| match tape {
                    ImageTape::Kept(kept) => Some(kept),
                    ImageTape::Recorded(_) => None,
                })
            })
            .unwrap_or_else(|| panic!("the kept tape given back"))
    }

    #[test]
    fn a_form_retired_after_the_plan_still_runs_in_its_image() {
        use crate::memory::kinds::DeviceObject;

        let device = Arc::new(device(&DeviceOptions::default()));
        let main = device.queues().native(QueueRole::Main);
        let realization = reference(&device);
        let mut encoding = Images::encoding(&device, 2);
        let mut image = |tapes: Vec<ImageTape>| {
            lend_all(&device, tapes);
            encoding.run();
        };
        let (x, y) = (buffer(&device, 1), buffer(&device, 1));
        image(vec![ImageTape::Recorded(fill_word(&device, x, 1))]);
        device.submit_image();
        drop(taken_back(&device));
        // The buffer the form names destroyed between the plan and the submission, with no
        // service point between: the form runs in its submission.
        realization.hold_queue(main, true);
        image(vec![ImageTape::Kept(kept_copy_word(&device, x, y))]);
        assert_eq!(noted(&device), 1, "the form chosen at the plan");
        assert_eq!(device.destroy(DeviceObject::Buffer(x)), Ok(()));
        device.submit_image();
        assert_eq!(words(&device, y), [1], "the form ran in its submission");
        // The next plan finds it stale: in retreat, given back only once its queue reached the
        // value of that submission.
        image(vec![ImageTape::Kept(kept_back(&device))]);
        assert_eq!(noted(&device), 0, "stale at the plan");
        device.submit_image();
        let sent = device.last_submitted(main);
        let kept = kept_back(&device);
        device.serve_kept_forms();
        assert_eq!(device.kept_forms_in_retreat(), 1, "not before its value");
        realization.hold_queue(main, false);
        realization.simulate_progress(main, sent);
        device.serve_kept_forms();
        assert_eq!(device.kept_forms_in_retreat(), 0, "given back after it");
        // The buffer given back at the service point that follows the value of the submission.
        assert!(device.resource(DeviceObject::Buffer(x)).is_some());
        let _ = device.serve_objects();
        assert_eq!(device.resource(DeviceObject::Buffer(x)), None);
        drop(kept);
        // A buffer destroyed and given back by a service point between the plan and the
        // submission: the reference skips the command and counts it, never a run on it.
        let (x, y) = (buffer(&device, 1), buffer(&device, 1));
        image(vec![ImageTape::Recorded(fill_word(&device, x, 5))]);
        device.submit_image();
        drop(taken_back(&device));
        image(vec![ImageTape::Kept(kept_copy_word(&device, x, y))]);
        assert_eq!(noted(&device), 1, "the form chosen at the plan");
        assert_eq!(device.destroy(DeviceObject::Buffer(x)), Ok(()));
        let _ = device.serve_objects();
        assert_eq!(device.resource(DeviceObject::Buffer(x)), None, "given back");
        let skipped = realization.skipped_at_submit();
        device.submit_image();
        assert_eq!(
            words(&device, y),
            [0],
            "nothing read from a buffer given back"
        );
        assert_eq!(
            realization.skipped_at_submit(),
            skipped + 1,
            "skipped, counted"
        );
        drop(kept_back(&device));
        assert_eq!(refused_images(&device), 0);
    }

    /// A kept tape of the main queue that fills the word of `buffer` with `value`, its form
    /// made.
    fn kept_fill_word(device: &GpuDevice, buffer: BufferId, value: u32) -> ImageTape {
        let kept = fill_word(device, buffer, value)
            .keep()
            .unwrap_or_else(|error| panic!("kept: {error}"));
        assert!(kept.ask_form(device));
        device.serve_kept_forms();
        assert!(kept.form_guard().is_some(), "its form made");
        ImageTape::Kept(kept)
    }

    /// The kept forms the last plan noted.
    fn noted(device: &GpuDevice) -> usize {
        device
            .image
            .kept
            .try_borrow()
            .map_or(0, |notes| notes.len())
    }

    #[test]
    fn kept_closures_stay_within_the_table() {
        let workers = 2;
        let mut options = at_the_case_floor(DeviceOptions::default(), workers);
        options.tapes.kept.max_tapes = 64;
        let max_per_queue = options.tapes.pools.max_per_queue;
        // The closures the budget holds, `gpu.pools.max_per_queue` − W'.
        let budget = max_per_queue - workers;
        let device = device(&options);
        let target = buffer(&device, 1);
        // A still scene: forty forms and no recorded tape, all resubmitted, no block closed.
        let tapes = (0..40)
            .map(|value| kept_fill_word(&device, target, value))
            .collect();
        lend_all(&device, tapes);
        assert_eq!(device.image.plan(&device, workers), 0, "nothing to encode");
        assert!(!device.image.is_refused());
        assert!(blocks_of(&device).is_empty(), "no block");
        assert_eq!(noted(&device), 40, "every form chosen");
        assert_eq!(device.image.kept_reencoded(), 0);
        drop(device.take_back_image_tapes());
        // Forms between recorded tapes, two more than the budget: as many closures as it
        // holds, the two others encoded.
        let mut tapes = vec![ImageTape::Recorded(fill_word(&device, target, 1))];
        for value in 0..budget + 2 {
            tapes.push(kept_fill_word(&device, target, 2 * value + 2));
            tapes.push(ImageTape::Recorded(fill_word(
                &device,
                target,
                2 * value + 3,
            )));
        }
        lend_all(&device, tapes);
        let parts = device.image.plan(&device, workers);
        assert!(!device.image.is_refused(), "no refusal of place");
        assert!(parts > 0 && parts <= max_per_queue, "{parts}");
        let blocks = blocks_of(&device);
        assert!(blocks.len() <= widen(max_per_queue), "{blocks:?}");
        assert_eq!(
            blocks.first(),
            Some(&(0, 0)),
            "the first form closes its block"
        );
        assert_eq!(noted(&device), widen(budget), "the closures of the budget");
        assert_eq!(device.image.kept_reencoded(), 2, "the others encoded");
        drop(device.take_back_image_tapes());
    }

    /// The word the reading of `ticket` gives, its copy done.
    fn word_read(device: &GpuDevice, ring: &ReadbackRing, ticket: ReadTicket) -> Option<u32> {
        let mut word = None;
        let outcome = ring.try_take(device, ticket, &mut |bytes| {
            word = bytes
                .as_chunks::<4>()
                .0
                .first()
                .map(|w| u32::from_le_bytes(*w));
        });
        assert_eq!(outcome, Ok(ReadOutcome::Ready));
        word
    }

    #[test]
    fn a_tape_that_reads_back_is_encoded_once() {
        let device = Arc::new(device(&DeviceOptions::default()));
        let (old, new) = (buffer(&device, 1), buffer(&device, 1));
        let mut images = Images::new(&device, 2);
        let ring = device
            .create_readback_ring(1, 4)
            .unwrap_or_else(|error| panic!("a ring: {error}"));
        let seed = copy_pass(&device, |pass| {
            pass.fill_buffer(
                BufferRange {
                    buffer: BufferRef::Buffer(old),
                    offset: 0,
                    bytes: 4,
                },
                1,
            );
            pass.fill_buffer(
                BufferRange {
                    buffer: BufferRef::Buffer(new),
                    offset: 0,
                    bytes: 4,
                },
                2,
            );
        });
        lend(&device, vec![seed]);
        images.run();
        drop(taken_back(&device));
        // A read whose image is refused after its encoding: its batch discarded.
        let (read, ticket) = read_word(&device, &ring, old);
        lend(&device, vec![read]);
        let held = device.image.tapes.try_borrow();
        assert!(held.is_ok());
        images.run();
        drop(held);
        // Given to the encoding again: refused by the layer, counted; its case stays its ticket's.
        let faulty = || device.image.skipped()[SkipReason::Faulty as usize];
        let before = faulty();
        lend(&device, taken_back(&device));
        images.run();
        assert_eq!(
            faulty(),
            before + 1,
            "the second encoding refused and counted"
        );
        assert_eq!(
            ring.try_take(&device, ticket, &mut |_| ()),
            Ok(ReadOutcome::Unwritten)
        );
        // The case taken by a new read; the old tape given again before it never writes it.
        let mut tapes = taken_back(&device);
        let (fresh, ticket) = read_word(&device, &ring, new);
        tapes.push(fresh);
        lend(&device, tapes);
        images.run();
        drop(taken_back(&device));
        assert_eq!(
            word_read(&device, &ring, ticket),
            Some(2),
            "the new ticket reads its own bytes"
        );
    }

    #[test]
    fn a_read_refused_for_room_is_encoded_on_its_retry() {
        // The fewest cases of image: the places of one part beside the reservoirs.
        let device = Arc::new(device(&at_the_case_floor(DeviceOptions::default(), 1)));
        let source = buffer(&device, 1);
        let mut images = Images::new(&device, 1);
        let ring = device
            .create_readback_ring(1, 4)
            .unwrap_or_else(|error| panic!("a ring: {error}"));
        // Every case of the images of the main queue held: the encoding is refused for room.
        let main = device.objects.queues.native(QueueRole::Main);
        let mut held = BatchList::with_capacity(64);
        loop {
            let mut batch = NativeBatch::empty(BatchKind::Image, main);
            let report =
                device
                    .backend_ref()
                    .encode(&[], &device.handles(), 0, HeadCuts::NONE, &mut batch);
            if report.refused.is_some() {
                break;
            }
            assert!(held.push(batch).is_ok());
        }
        let (read, ticket) = read_word(&device, &ring, source);
        lend(&device, vec![read]);
        images.run();
        assert_eq!(refused_images(&device), 1, "refused for room");
        assert!(device.backend_ref().discard(&mut held).is_ok());
        // Taken again once the room is back: encoded as the first time.
        lend(&device, taken_back(&device));
        images.run();
        drop(taken_back(&device));
        assert_eq!(word_read(&device, &ring, ticket), Some(0));
    }

    /// A tape of an empty pass of copies on `role`.
    fn empty_tape(device: &GpuDevice, role: QueueRole) -> CommandTape {
        let header = PassHeader {
            pass: 1,
            queue: role,
            region: PassRegion::without(),
            accesses: &[],
        };
        device
            .begin_copy(&header)
            .and_then(crate::tape::recorder::PassRecorder::finish)
            .unwrap_or_else(|error| panic!("a tape: {error}"))
    }

    #[test]
    fn an_empty_tape_enters_no_block() {
        use crate::memory::kinds::{TextureDesc, TextureUsage};
        use crate::retire::tests::texture_desc;
        use crate::tape::format::{
            ColorAttachment, LoadAction, RenderPassDesc, StoreAction, TextureRegion,
        };

        let device = Arc::new(device(&DeviceOptions::default()));
        let main = device.queues().native(QueueRole::Main);
        let mut images = Images::new(&device, 2);
        // A tape of copies without a command: no block, no batch.
        let before = device.last_submitted(main);
        lend(&device, vec![empty_tape(&device, QueueRole::Main)]);
        images.run();
        assert!(blocks_of(&device).is_empty(), "no block");
        assert_eq!(device.last_submitted(main), before, "no batch submitted");
        drop(taken_back(&device));
        // A pass of rendering that only clears its target: encoded, the target cleared.
        let texture = device
            .create_texture(
                &TextureDesc {
                    usage: TextureUsage::RENDER_TARGET,
                    ..texture_desc(4)
                },
                None,
            )
            .unwrap_or_else(|error| panic!("a target: {error}"));
        let colors = [ColorAttachment {
            target: TextureRegion::corner(texture),
            load: LoadAction::Clear([1.0, 0.0, 0.0, 1.0]),
            store: StoreAction::Store,
        }];
        let header = PassHeader {
            pass: 1,
            queue: QueueRole::Main,
            region: PassRegion::without(),
            accesses: &[],
        };
        let clear = device
            .begin_render(
                &RenderPassDesc {
                    colors: &colors,
                    depth: None,
                    resumes: false,
                    suspends: false,
                },
                &header,
            )
            .and_then(crate::tape::recorder::PassRecorder::finish)
            .unwrap_or_else(|error| panic!("a pass that clears: {error}"));
        lend(&device, vec![clear]);
        images.run();
        assert_eq!(blocks_of(&device).len(), 1, "one block");
        drop(taken_back(&device));
        let word = HandleWord::of(HandleKind::Texture, texture.raw());
        let Resolved::Live(slot) = device.handles().resolve(word) else {
            panic!("a live target");
        };
        let mut cleared = Vec::new();
        assert!(reference(&device).read_content(slot, &mut |bytes| cleared = bytes.to_vec()));
        let (texels, rest) = cleared.as_chunks::<4>();
        assert!(rest.is_empty() && !texels.is_empty());
        assert!(
            texels.iter().all(|texel| *texel == [255, 0, 0, 255]),
            "the target cleared"
        );
        assert_eq!(refused_images(&device), 0);
    }

    #[test]
    fn image_tapes_are_lent_and_given_back() {
        let device = Arc::new(device(&DeviceOptions::default()));
        let mut images = Images::new(&device, 2);
        let mut tapes = device.new_image_tapes();
        let capacity = tapes.tapes.capacity();
        for role in [QueueRole::Main, QueueRole::Copy, QueueRole::Main] {
            assert!(
                tapes
                    .push(ImageTape::Recorded(empty_tape(&device, role)))
                    .is_ok()
            );
        }
        // A value the copy queue submitted already.
        let copied = TimelinePoint {
            role: QueueRole::Copy,
            value: device.completed(QueueRole::Copy),
        };
        tapes.wait(QueueRole::Main, copied);
        assert!(device.lend_image_tapes(tapes).is_ok());
        let second = device.new_image_tapes();
        assert!(
            device.lend_image_tapes(second).is_err(),
            "a second loan while one is lent gives its list back"
        );
        // The image encoded and submitted between the loan and the taking back.
        images.run();
        assert_eq!(refused_images(&device), 0);
        let mut back = device
            .take_back_image_tapes()
            .unwrap_or_else(|| panic!("the tapes come back"));
        let waited = |tapes: &ImageTapes| {
            wait_place(QueueRole::Main, QueueRole::Copy)
                .and_then(|place| tapes.waits.get(place).copied())
        };
        assert_eq!(back.len(), 3);
        assert_eq!(
            back.tapes.capacity(),
            capacity,
            "the capacity has not changed"
        );
        assert_eq!(waited(&back), Some(copied.value));
        assert_eq!(back.drain().count(), 3);
        assert_eq!(waited(&back), Some(0));
        // The next image lends again.
        assert!(device.lend_image_tapes(back).is_ok());
        assert!(device.take_back_image_tapes().is_some());
        assert!(device.take_back_image_tapes().is_none());
        // A cell borrowed refuses the loan at once, never a wait nor a panic.
        let held = device.image.tapes.try_borrow();
        assert!(held.is_ok());
        assert!(device.lend_image_tapes(device.new_image_tapes()).is_err());
        assert!(device.take_back_image_tapes().is_none());
        drop(held);
    }

    #[test]
    fn every_pair_of_queues_has_its_own_wait() {
        let mut seen = [false; WAIT_PAIRS];
        for on in QueueRole::ALL {
            for of in QueueRole::ALL {
                match wait_place(on, of) {
                    None => assert_eq!(on, of),
                    Some(place) => {
                        assert!(!seen[place], "{on:?} on {of:?} shares a place");
                        seen[place] = true;
                    }
                }
            }
        }
        assert!(seen.iter().all(|seen| *seen));
    }

    #[test]
    fn a_wait_on_its_own_role_notes_nothing() {
        let device = device(&DeviceOptions::default());
        let mut tapes = device.new_image_tapes();
        tapes.wait(
            QueueRole::Main,
            TimelinePoint {
                role: QueueRole::Main,
                value: 9,
            },
        );
        assert_eq!(tapes.waits, [0; WAIT_PAIRS], "no place changed");
    }

    #[test]
    fn a_full_list_of_tapes_gives_the_tape_back() {
        let mut options = DeviceOptions::default();
        options.tapes.tape.max_growth_factor = 1;
        let device = device(&options);
        let mut tapes = device.new_image_tapes();
        let capacity = tapes.tapes.capacity();
        let counted = allocation_counter::measure(|| {
            for _ in 0..capacity {
                let tape = ImageTape::Recorded(empty_tape(&device, QueueRole::Main));
                assert!(tapes.push(tape).is_ok());
            }
        });
        assert_eq!(counted.count_total, 0, "no allocation");
        let over = ImageTape::Recorded(empty_tape(&device, QueueRole::Main));
        assert!(tapes.push(over).is_err());
        assert_eq!(tapes.tapes.capacity(), capacity);
    }
}
