//! The submission of an image (§3.11): the exclusive node after the encoding takes the batches
//! of the blocks in their order, one list per native queue, and hands each list to the
//! realization in one submission, its waits first. An image is never submitted by halves on a
//! fault of construction: every list of the node is borrowed before any case is touched, and a
//! refused image discards its batches in the same image, or leaves them in their cases for the
//! plan of the next image to throw.
//!
//! **The deposits behind a held token.** An image is never thrown because the submission token
//! of a queue is held: its batches go, without waiting, into its case of image on that queue,
//! one case per region of image of the upload ring, and the index of the case into the queue of
//! the deposits of that queue. Whoever holds the flag of the queue drains it in order, the head
//! first, one submission per deposit; a deposit that finds the token held again stays at the
//! head. The node of an image drains before its own submission, the service point before it
//! serves, and whoever gives a token back rereads: the depositor counts and passes a barrier
//! before trying the flag, the one that gives the token back passes its own before rereading,
//! so one of the two submits, without a wait and without a loop on a held token. A list never
//! passes a deposit of its queue: it goes behind it.
//!
//! **The empty submission of the main queue.** An image that sent nothing on the main queue
//! seals its region by an empty submission there, after the value of the image on each other
//! queue. When a list of the image is deposited on another queue, the empty submission is
//! deposited too, in the case of image of the main queue, waiting by case: its drainer reads
//! the value of that list in its case, and while that case still holds it, the deposit stays at
//! the head as behind a held token. The drainer of the other queue, once it wrote the case,
//! passes a barrier, rereads the image deposits of the main queue, leaves its mark of
//! resumption and drains it: no image deposit waits for a service point. Nothing here locks,
//! waits or allocates: every place is reserved at the opening of the device.
//!
//! **The submissions outside an image.** `GpuDevice::submit_background` encodes its tapes on
//! the calling thread, a tool or a background work, never a thread of the image, into one
//! background batch, then deposits it by value at the tail of the same queue, with its waits,
//! the background region it seals and its case of ticket, and tries the flag: a background
//! submission never passes a deposit made before it on its queue. Its batch left during its own
//! drain, the call gives its point; otherwise its ticket, which `background_state` reads.
//!
//! **The cuts owed** (§3.9, `docs/specs/P2-fenetre-carte-graphique-et-affichage/010-carte-graphique/001-gpu-sommaire-et-validation.md` line 1). A list publishes the cuts
//! it leaves owed to its native queue once it took its place there, submitted or its deposit in
//! the queue of deposits, never before; a deposit keeps in its case the bits its plan read, and
//! a deposit refused at its drain gives them back before its case is freed and its count goes
//! down; a reader reads the count of the images deposited, then their cases, then the word. A
//! background batch reads the cuts owed to its queue at its encoding, counts itself, then lifts
//! the cuts its tapes leave owed, before its own drain; it never erases any.

use core::any::Any;
use core::num::NonZeroUsize;
use core::panic::AssertUnwindSafe;
use core::sync::atomic::{AtomicBool, AtomicU8, AtomicU32, AtomicU64, Ordering, fence};
use std::panic::{catch_unwind, resume_unwind};

use atomic_refcell::{AtomicRefCell, AtomicRefMut};
use t3dd_base::{ErrorCode, HasErrorCode};
use t3dd_collections::BoundedQueue;
use t3dd_frame::conductor::ImageInput;
use t3dd_journal::journal;
use t3dd_tasks::{ExclusiveOutcome, ExclusiveTask, RunInput, TaskContext, TaskFault};

use crate::backend::objects::{NativeQueue, NativeWait};
use crate::backend::submit::{
    BatchKind, BatchList, DeclaredEntry, DeclaredWait, EncodeReport, EntryPlaces, HeadCuts,
    KeptBatch, NativeBatch,
};
use crate::device::GpuDevice;
#[cfg(test)]
use crate::encode::OwedStop;
use crate::encode::{
    ENCODED_AGAIN, ImageTapes, KeptNote, add, give_encoding_back, note_wait, queue_at,
};
#[cfg(any(test, all(feature = "test-support", debug_assertions)))]
use crate::image_gate::CardStep;
use crate::image_gate::{CardNode, ImageAccess};
use crate::memory::upload_ring::{BackgroundRegion, Lease};
use crate::model::error::{GpuError, codes};
use crate::module::GPU_CHANNEL;
use crate::queue::QueueRole;
use crate::queue::timeline::TimelinePoint;
use crate::retire::widen;
use crate::tape::cut::PassKinds;
use crate::tape::recorder::CommandTape;
use crate::timing::NumberedImage;
use crate::verify::entry::{BACKGROUND_ENTRY, LIST_ENTRY, declare_tape, entry_full, fits};
use crate::watch::image_thread;

/// The node that submits the batches of an image (§3.11), exclusive, after the encoding. It
/// holds its device through the gate of the image only, for the time of its run: the gate
/// closed, it does nothing.
///
/// In an image of the conductor, it notes the image with each submission, for the ranges of
/// timing (`docs/specs/P2-fenetre-carte-graphique-et-affichage/010-carte-graphique/015-gpu-temps-gpu-marqueurs-diagnostic-en.md` §3.21): its output (the place of the stage and the generation
/// of the place: the stage for its whole life, whatever node submits for it, never one that
/// took the place after) and the number the conductor gave it. It deposits in the image the
/// time of the card of the last image of the same output the service point timed
/// (`ImageInput::gpu_ns`, which feeds `FrameLoad::gpu_ns`): an image some images in flight
/// back, never a wait for the card; empty before the first one timed and while
/// `gpu.timing.scopes` is `off` (the conductor empties it at each image).
///
/// A panic of the submission loses the image and fails its run (`gpu.node_panicked`).
#[derive(Debug)]
pub struct SubmitTask {
    card: CardNode,
}

impl SubmitTask {
    /// The submission node of the device of `access`, off the image.
    pub fn new(access: &ImageAccess) -> Self {
        Self {
            card: CardNode::new("submission", access),
        }
    }

    /// Submits the image of `input`; one without a number outside an image of the conductor.
    fn submit(&self, input: &mut dyn RunInput) {
        let Some(device) = self.card.access.enter() else {
            return;
        };
        let Some(input) = input.as_any_mut().downcast_mut::<ImageInput>() else {
            device.submit_image(None);
            return;
        };
        let image = NumberedImage {
            output: input.output().to_raw(),
            generation: input.output_generation(),
            number: input.image,
        };
        device.submit_image(Some(image));
        input.gpu_ns = device.image_gpu_ns(image.output_key());
    }
}

impl ExclusiveTask for SubmitTask {
    fn run(
        &self,
        _ctx: &TaskContext<'_>,
        input: &mut dyn RunInput,
    ) -> Result<ExclusiveOutcome, TaskFault> {
        self.card.lost_before()?;
        self.card.exclusive(&mut || {
            self.submit(input);
            ExclusiveOutcome::Continue
        })
    }
}

/// The kept forms noted by the plan of an image, emptied as they fall: from its submission on they
/// are in its lists, which give their tokens back whatever way it ends. Left noted after a panic,
/// the plan of the next image would throw them a second time.
struct SubmittedNotes<'a>(AtomicRefMut<'a, Vec<KeptNote>>);

impl Drop for SubmittedNotes<'_> {
    fn drop(&mut self) {
        self.0.clear();
    }
}

/// Fixed (format): no image sends its lists.
pub(crate) const NO_REGION: u32 = u32::MAX;

/// The region of the image whose lists leave: nothing proves its end meanwhile, a list of it being
/// still to come. A panic that goes on past this puts it in doubt, a list having perhaps reached the
/// card at a value no one read.
struct RegionThatLeaves<'a>(&'a GpuDevice, u32);

impl<'a> RegionThatLeaves<'a> {
    /// The lists of the image of `region` leave from here on.
    fn new(device: &'a GpuDevice, region: u32) -> Self {
        // Relaxed: whoever reads the region in doubt by a deposit of this image reads this before.
        device.image.leaving.store(region, Ordering::Relaxed);
        Self(device, region)
    }
}

impl Drop for RegionThatLeaves<'_> {
    fn drop(&mut self) {
        let ring = self.0.upload_ring();
        if std::thread::panicking() {
            ring.doubt(self.1);
        }
        // Release: a service point that reads the image over submits after its last list.
        self.0.image.leaving.store(NO_REGION, Ordering::Release);
        if ring.is_in_doubt(self.1) {
            // The service point that came meanwhile left it in doubt.
            self.0.objects.ask_service();
        }
    }
}

/// The flag of the drain of a queue, held: given back as it falls, a panic of a submission
/// included, or no deposit of the queue would ever leave again.
struct DrainFlag<'a>(&'a AtomicBool);

impl Drop for DrainFlag<'_> {
    fn drop(&mut self) {
        self.0.store(false, Ordering::SeqCst);
    }
}

/// Fixed (structure): the word of a case of image deposited and not submitted yet; a value of
/// a queue never reaches it.
const PENDING: u64 = u64::MAX;

/// Fixed (structure): the word of a case of image whose submission was refused.
const REFUSED: u64 = u64::MAX - 1;

/// What `GpuDevice::submit_background` gave.
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
pub enum BackgroundSubmit {
    /// Its batch left during its own drain, at this point: the ordinary case.
    Submitted(TimelinePoint),
    /// Its batch waits in the background queue behind a held token: its ticket says when it
    /// leaves.
    Queued(BackgroundTicket),
}

/// The ticket of a background submission deposited: its queue, its case, the generation of
/// the case and its device. Read by `GpuDevice::background_state` until
/// `gpu.pools.max_per_queue` other deposits on its queue took the case again.
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
pub struct BackgroundTicket {
    role: QueueRole,
    queue: u32,
    case: u32,
    generation: u32,
    device: u32,
}

/// What became of a background submission, as its ticket reads it.
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
pub enum BackgroundState {
    /// Still deposited, behind a held token.
    Pending,
    /// Submitted, at this point.
    Submitted(TimelinePoint),
    /// Thrown with the queued batches at the loss of the device.
    Lost,
    /// Refused at its submission by this code: its batch discarded.
    Refused(ErrorCode),
}

/// A background submission deposited by value: its batch, its waits (one per native queue at
/// most), the background region it seals and its case of ticket.
#[derive(Debug)]
struct BackgroundDeposit {
    batch: NativeBatch,
    waits: [NativeWait; QueueRole::COUNT],
    count: usize,
    region: Option<Lease>,
    case: u32,
}

/// One deposit of a queue of deposits.
#[derive(Debug)]
enum Deposit {
    /// The index of a case of image.
    Image(u32),
    /// A background submission.
    Background(BackgroundDeposit),
}

/// A case of ticket of a native queue: what its last background submission became.
#[derive(Debug)]
struct TicketCase {
    /// `PENDING` while deposited, `REFUSED` once refused, its value once submitted.
    word: AtomicU64,
    /// Raised each time the case is taken again.
    generation: AtomicU32,
    /// The code of its refusal, its rank in `codes::ALL`, written before the word says
    /// `REFUSED`: one atomic word, which no reader can hold against a later writer.
    refusal: AtomicU32,
    /// The declared entry of its submission (`docs/specs/P2-fenetre-carte-graphique-et-affichage/010-carte-graphique/001-gpu-sommaire-et-validation.md` line 1): filled
    /// by the thread that took the case, exchanged with the list of its queue as it leaves.
    /// Reserved only when something reads it.
    entry: AtomicRefCell<DeclaredEntry>,
}

/// The rank of `code` in `codes::ALL`, to keep in one atomic word; past the list for a code
/// it does not hold.
fn code_rank(code: ErrorCode) -> u32 {
    codes::ALL
        .iter()
        .position(|listed| **listed == code)
        .map_or(u32::MAX, t3dd_base::saturated_u32)
}

/// The code of rank `rank` in `codes::ALL`; a rank past it, written by no refusal, reads as
/// a refusal of the API.
fn code_of_rank(rank: u32) -> ErrorCode {
    codes::ALL
        .get(widen(rank))
        .map_or(codes::NATIVE_REFUSED, |code| **code)
}

/// What became of the list of one native queue for an image.
enum Sent {
    /// Submitted, at this value.
    Value(u64),
    /// Deposited behind a held token.
    Deposited,
    /// Refused: discarded, the image refused.
    Refused,
}

/// What a case of image holds while its image is deposited: the batches and the kept entries,
/// exchanged against the list of the node, the waits of their submission, and the parts of the
/// kept forms its entries name, each held until the deposit is submitted.
struct CaseLoad {
    list: BatchList,
    /// The waits by value.
    waits: [NativeWait; QueueRole::COUNT],
    count: usize,
    /// The waits by case: one bit per native queue whose case of image of the same region holds
    /// a list deposited by the same image, whose value, written in that case once submitted,
    /// this deposit waits for. Only the empty submission of the main queue of an image that sent
    /// nothing on it has any.
    case_roles: u32,
    parts: Vec<u32>,
    /// The image the list carries, noted for the ranges of timing once its drainer has its
    /// value.
    image: Option<NumberedImage>,
}

/// A case of image of a native queue: the image that holds the region `r` of the upload ring
/// deposits into the case `r`, never elsewhere.
struct ImageCase {
    load: AtomicRefCell<CaseLoad>,
    /// `PENDING` while deposited, `REFUSED` once its submission was refused, the value its
    /// batches signal once submitted (0 before any deposit): written last by whoever submits
    /// them, which frees the case.
    word: AtomicU64,
    /// The sorts of the cuts owed the plan of its image read on its queue, while it is
    /// deposited; 0 when free: written before the count of the images deposited goes up, set
    /// back to 0 (`Release`) once given back, read (`Acquire`) after that count.
    owed: AtomicU8,
}

/// The deposits of one native queue.
struct QueueDeposits {
    /// The deposits, in their order: the indices of the cases of image, the background
    /// submissions by value.
    deposits: BoundedQueue<Deposit>,
    /// The deposit a held token stopped: the first out at the next drain.
    head: BoundedQueue<Deposit>,
    /// One case of ticket per place of `gpu.pools.max_per_queue`.
    tickets: Box<[TicketCase]>,
    /// The indices of the cases of ticket free, taken again in their order.
    free_tickets: BoundedQueue<u32>,
    /// The list a background deposit is submitted through, of one place: borrowed by whoever
    /// holds the flag.
    list: AtomicRefCell<BatchList>,
    /// The deposits not submitted yet, counted before they enter the queue.
    pending: AtomicU32,
    /// Those of them that are images.
    pending_images: AtomicU32,
    /// Whether one drains: taken by a compare-exchange, never waited for.
    draining: AtomicBool,
    /// Left by whoever gives the token back and finds the flag held: the drainer refused reads
    /// it after giving the flag back, and drains again.
    resume: AtomicBool,
    /// One case per region of image.
    images: Box<[ImageCase]>,
}

impl QueueDeposits {
    /// Whether no deposit is left in the queue nor at its head.
    fn is_empty(&self) -> bool {
        self.head.is_empty() && self.deposits.is_empty()
    }
}

/// The deposits of a device behind a held token, one queue per native queue: made at its
/// opening, dropped before the realization.
pub(crate) struct BackgroundWork {
    queues: Box<[QueueDeposits]>,
    /// The images skipped since the opening because a case of image was still taken.
    skipped_images: AtomicU64,
    /// Whether a service point played outside the module runs (`conformance::service_point`):
    /// taken by a compare-exchange, never waited for.
    #[cfg(any(test, feature = "conformance"))]
    pub(crate) outside_point: AtomicBool,
    /// For the tests: called by a drainer between its refusal and the giving back of its flag.
    #[cfg(test)]
    pub(crate) after_refusal: AtomicRefCell<Option<StopHook>>,
    /// For the tests: called by a drainer that emptied its queue, before it gives its flag
    /// back.
    #[cfg(test)]
    pub(crate) after_drain: AtomicRefCell<Option<StopHook>>,
}

/// For the tests: what a drainer calls at a point of stop, with its device and its queue.
#[cfg(test)]
pub(crate) type StopHook = fn(&GpuDevice, NativeQueue);

impl core::fmt::Debug for BackgroundWork {
    fn fmt(&self, f: &mut core::fmt::Formatter<'_>) -> core::fmt::Result {
        f.debug_struct("BackgroundWork")
            .field("queues", &self.queues.len())
            .finish_non_exhaustive()
    }
}

impl BackgroundWork {
    /// The deposits of a device of `natives` native queues: per queue, `images` cases of image
    /// (`gpu.images_in_flight_capacity`) with a list of `max_per_queue` places each
    /// (`gpu.pools.max_per_queue`) and `kept_tapes` kept entries (`gpu.kept.max_tapes`),
    /// `max_per_queue` cases of ticket, and a queue of `max_per_queue` + `images` places.
    /// Each list declares its passes in an entry of `entry` places (`verify::entry::declared_entry_places`),
    /// each case of ticket in an entry of `background` places
    /// (`verify::entry::background_entry_places`).
    pub(crate) fn new(
        natives: u32,
        max_per_queue: u32,
        (kept_tapes, entry, background): (u32, EntryPlaces, EntryPlaces),
        images: u32,
    ) -> Self {
        let places = |count: u32| NonZeroUsize::new(widen(count)).unwrap_or(NonZeroUsize::MIN);
        let free_tickets = || {
            let free = BoundedQueue::new(places(max_per_queue));
            for case in 0..max_per_queue {
                // A place per case: never full.
                let _ = free.push(case);
            }
            free
        };
        let ticket = |_| TicketCase {
            word: AtomicU64::new(0),
            generation: AtomicU32::new(0),
            refusal: AtomicU32::new(code_rank(codes::QUEUE_BUSY)),
            entry: AtomicRefCell::new(DeclaredEntry::with_places(background)),
        };
        let case = || ImageCase {
            load: AtomicRefCell::new(CaseLoad {
                list: BatchList::with_places(widen(max_per_queue), widen(kept_tapes))
                    .declaring(entry),
                waits: [NativeWait {
                    queue: NativeQueue(0),
                    value: 0,
                }; QueueRole::COUNT],
                count: 0,
                case_roles: 0,
                parts: Vec::with_capacity(widen(kept_tapes)),
                image: None,
            }),
            word: AtomicU64::new(0),
            owed: AtomicU8::new(0),
        };
        Self {
            queues: (0..natives)
                .map(|_| QueueDeposits {
                    deposits: BoundedQueue::new(places(max_per_queue.saturating_add(images))),
                    // Fixed (structure): one deposit at most is stopped at a time.
                    head: BoundedQueue::new(NonZeroUsize::MIN),
                    tickets: (0..max_per_queue).map(ticket).collect(),
                    free_tickets: free_tickets(),
                    // Fixed (structure): a background deposit holds one batch.
                    list: AtomicRefCell::new(BatchList::with_places(1, 0)),
                    pending: AtomicU32::new(0),
                    pending_images: AtomicU32::new(0),
                    draining: AtomicBool::new(false),
                    resume: AtomicBool::new(false),
                    images: (0..images).map(|_| case()).collect(),
                })
                .collect(),
            skipped_images: AtomicU64::new(0),
            #[cfg(any(test, feature = "conformance"))]
            outside_point: AtomicBool::new(false),
            #[cfg(test)]
            after_refusal: AtomicRefCell::new(None),
            #[cfg(test)]
            after_drain: AtomicRefCell::new(None),
        }
    }

    /// The deposits of `queue`.
    fn queue(&self, queue: NativeQueue) -> Option<&QueueDeposits> {
        self.queues.get(widen(queue.0))
    }
}

impl GpuDevice {
    /// Claims the cases of image of `region` on every native queue for the image about to be
    /// recorded, then takes the reserves of the image (§3.10): to call before anything of the
    /// image is recorded and before any image of a surface is acquired. One atomic load per
    /// native queue, then one call of the realization, which takes the reserves of as many
    /// parts as the plan of the last image wanted, at most the bound of the cases of image
    /// (`DeviceOptions::image_case_bound`); no wait, no allocation. Fewer reserves taken
    /// than asked (cases a growth of the workers asks, not made yet) ask the service point, which
    /// makes them: the plan of this image never shares it in more parts than were taken.
    ///
    /// # Errors
    ///
    /// `gpu.pool_exhausted` (`reservoir: image_case`) when a case still holds the image of its
    /// turn before, which the rhythm of the images in flight never lets happen;
    /// `gpu.pool_exhausted` (`reservoir: spare`) when the realization found no free reserve to
    /// exchange for a busy one, or took none: either way the image is skipped before anything
    /// is recorded, counted and said, and the region is not written. `gpu.usage_mismatch`, counted
    /// the same way, when the upload ring changes its buffer at that very moment: claimed, the image
    /// holds the ring until its submission. `gpu.out_of_bounds` for a
    /// region outside the ring; what else the realization refused, counted the same way.
    pub fn claim_image_cases(&self, region: u32) -> Result<(), GpuError> {
        let background = &self.background;
        for deposits in &background.queues {
            let Some(case) = deposits.images.get(widen(region)) else {
                return Err(GpuError::OutOfBounds {
                    what: "a region of image",
                });
            };
            // Acquire: the submission that freed the case wrote its word last (release).
            if case.word.load(Ordering::Acquire) == PENDING {
                let size = t3dd_base::saturated_u32(deposits.images.len());
                let count = background.skipped_images.fetch_add(1, Ordering::Relaxed) + 1;
                journal!(
                    warn,
                    GPU_CHANNEL,
                    "an image skipped before its recording: the case of image {} still holds the image of its turn before ({} images skipped since the opening)",
                    region,
                    count
                );
                return Err(GpuError::PoolExhausted {
                    reservoir: "image_case",
                    size,
                });
            }
        }
        // Relaxed: written by the plan of the image before, which the graph orders before. At
        // most B: a part past the cells of cases would never find its reserve.
        let parts = self
            .image
            .last_parts
            .load(Ordering::Relaxed)
            .min(self.image.case_bound)
            .max(1);
        // A realization that takes no part is read as its refusal: a part of the plan never
        // runs without its reserve.
        let reserved = match self.backend_ref().reserve_image_pools(region, parts) {
            Ok(0) => Err(GpuError::PoolExhausted {
                reservoir: "spare",
                size: 0,
            }),
            reserved => reserved,
        };
        // Last: a claim refused holds nothing of the ring.
        let reserved =
            reserved.and_then(|taken| self.upload_ring().hold_for_image(region).map(|()| taken));
        let taken = match reserved {
            Ok(taken) => taken,
            Err(error) => {
                let count = background.skipped_images.fetch_add(1, Ordering::Relaxed) + 1;
                if let GpuError::PoolExhausted { reservoir, .. } = error {
                    journal!(
                        warn,
                        GPU_CHANNEL,
                        "an image skipped before its recording: the reservoir {} had no free reserve for the reserves of the image of region {} ({} images skipped since the opening)",
                        reservoir,
                        region,
                        count
                    );
                } else {
                    journal!(
                        warn,
                        GPU_CHANNEL,
                        "an image skipped before its recording: its reserves or its region were refused ({}) ({} images skipped since the opening)",
                        error.code().as_str(),
                        count
                    );
                }
                return Err(error);
            }
        };
        // Relaxed: read by the plan of this image, which the graph orders after.
        self.image.reserved_parts.store(taken, Ordering::Relaxed);
        if taken < parts {
            // The cases of the workers come since are made at the next service point.
            self.objects.ask_service();
        }
        // Relaxed: read by the submission of this image, which the graph orders after.
        self.image.region.store(region, Ordering::Relaxed);
        Ok(())
    }

    /// Submits the batches and the kept forms of the image in progress, one submission per
    /// native queue: no wait, no allocation. Each submission notes `image`, the image of the
    /// conductor it carries, for the ranges of timing.
    pub(crate) fn submit_image(&self, image: Option<NumberedImage>) {
        let work = &self.image;
        // Relaxed: written by `claim_image_cases` before the image, which the graph orders.
        let region = work.region.load(Ordering::Relaxed);
        let Ok(mut notes) = work.kept.try_borrow_mut() else {
            work.refuse(codes::USAGE_MISMATCH);
            self.seal_thrown_region(region);
            return work.say_refused();
        };
        // First every list of the node: one refused, nothing is taken nor submitted, the
        // batches stay in their cases and the plan of the next image throws them; the kept
        // forms noted go into the lists free, discarded with them, the others stay noted.
        let mut lists: [Option<AtomicRefMut<'_, BatchList>>; QueueRole::COUNT] =
            core::array::from_fn(|_| None);
        let mut borrowed = true;
        for (held, cell) in lists.iter_mut().zip(work.lists.iter()) {
            match cell.try_borrow_mut() {
                Ok(list) => *held = Some(list),
                Err(_) => borrowed = false,
            }
        }
        if !borrowed {
            drop(lists);
            work.refuse(codes::USAGE_MISMATCH);
            work.throw_kept(self, &mut notes);
            self.seal_thrown_region(region);
            return work.say_refused();
        }
        // A list found filled: a panic between `push` and `submit`.
        for list in lists.iter_mut().flatten() {
            work.discard_list(self, list);
        }
        let mut report = EncodeReport::default();
        // The kept forms are in the lists from here on: discarded with them, their tokens given
        // back.
        let notes = SubmittedNotes(notes);
        let notes = notes.0.as_slice();
        self.fill_lists(&mut lists, notes, &mut report);
        if let Some(error) = report.refused {
            work.refuse(error.code());
        }
        say_skipped(&report, "an image");
        work.count_skipped(&report);
        let tapes = work.lent_mut();
        let Some(tapes) = tapes.filter(|_| !work.is_refused()) else {
            for list in lists.iter_mut().flatten() {
                work.discard_list(self, list);
            }
            // The cell of the tapes borrowed: a fault of construction, counted and said.
            if work.is_refused() {
                self.seal_thrown_region(region);
                work.say_refused();
            }
            return;
        };
        let main = self.queues().native(QueueRole::Main);
        let mut values = [None; QueueRole::COUNT];
        // One bit per native queue whose list is deposited.
        let (mut on_main, mut deposited) = (false, 0_u32);
        let _leaves = RegionThatLeaves::new(self, region);
        // In the order of the waits of this image, which the plan made: a queue after those it
        // waits for.
        for rank in work.native_order() {
            let Some(list) = lists
                .get_mut(usize::from(rank))
                .and_then(Option::as_mut)
                .filter(|list| !list.holds_nothing())
            else {
                continue;
            };
            let queue = queue_at(usize::from(rank));
            on_main |= queue == main;
            // What was deposited on the queue before goes first.
            self.drain_deposits(queue);
            let mut waits = [NativeWait { queue, value: 0 }; QueueRole::COUNT];
            let count = tapes.native_waits(self.queues(), queue, &mut waits);
            let (count, cases) =
                self.this_image_waits(&tapes, queue, (&values, deposited), (&mut waits, count));
            let waits = waits.get(..count).unwrap_or(&[]);
            self.declare_waits(&tapes, list, &values);
            match self.send(queue, region, list, (waits, cases), (notes, image)) {
                Sent::Value(value) => {
                    if let Some(sent) = values.get_mut(widen(queue.0)) {
                        *sent = Some(value);
                    }
                    if let Some(image) = image {
                        self.timing.note_image(queue, value, image);
                    }
                }
                Sent::Deposited => deposited |= queue_bit(queue),
                Sent::Refused => {}
            }
        }
        if !on_main && !work.is_refused() {
            let list = lists.get_mut(widen(main.0)).and_then(Option::as_mut);
            self.seal_without_main(region, list, &values, deposited);
        }
        if work.is_refused() {
            // A list of the main queue deposited is sealed by its drainer; one submitted is
            // sealed already: only an open region, its list thrown, is sealed here.
            if deposited & queue_bit(main) == 0 {
                let left = deposited != 0 || values.iter().any(Option::is_some);
                self.close_thrown_region(region, left);
            }
            work.say_refused();
        }
        if values.iter().any(Option::is_some) {
            self.objects.ask_service();
        }
    }

    /// Fills the list of each native queue in its order: the batches of its blocks and, at
    /// their places, the kept forms of `notes`, each read under the guard of a borrow. What the
    /// encodings did is added to `report`.
    fn fill_lists(
        &self,
        lists: &mut [Option<AtomicRefMut<'_, BatchList>>; QueueRole::COUNT],
        notes: &[KeptNote],
        report: &mut EncodeReport,
    ) {
        let work = &self.image;
        // Per native queue, the next note to look at.
        let mut next = [0_usize; QueueRole::COUNT];
        for block in 0..work.blocks.cases() {
            let taken = work.blocks.write(block, |case| case.take());
            let (batch, encoded) = match taken {
                Ok(taken) => taken,
                Err(error) => {
                    work.refuse(error.code());
                    continue;
                }
            };
            add(report, &encoded);
            let queue = batch.queue();
            let rank = widen(queue.0);
            let (Some(list), Some(cursor)) = (
                lists.get_mut(rank).and_then(Option::as_mut),
                next.get_mut(rank),
            ) else {
                if !batch.is_empty() {
                    work.refuse(codes::USAGE_MISMATCH);
                }
                continue;
            };
            // Relaxed: written by the plan, which the graph orders before.
            let first = work
                .starts
                .get(rank)
                .map_or(0, |start| start.load(Ordering::Relaxed));
            self.push_noted(
                list,
                notes,
                (queue, cursor),
                Some(block.saturating_sub(first)),
            );
            if !batch.is_empty() {
                if encoded.refused.is_none() && !self.declare_block(list, block) {
                    work.refuse(codes::TABLE_FULL);
                }
                work.push_or_discard(self, list, batch, Some(codes::TABLE_FULL));
            }
        }
        for (rank, (list, cursor)) in lists.iter_mut().zip(next.iter_mut()).enumerate() {
            if let Some(list) = list.as_mut() {
                self.push_noted(list, notes, (queue_at(rank), cursor), None);
            }
        }
    }

    /// Sends `list` on `queue` after `waits`, the one path every list takes to its native queue:
    /// judged first by the strict verifier when it tracks (`docs/specs/P2-fenetre-carte-graphique-et-affichage/010-carte-graphique/001-gpu-sommaire-et-validation.md`
    /// line 6 (a)), then sent, then written into its state with the value received, or its
    /// state given back as it was. A list that left, sent or discarded, arms the service for the
    /// rings of reading back given back while it wrote into them (`serve_after_list`).
    ///
    /// # Errors
    ///
    /// What the verifier refuses (`gpu.cut_missing`, `gpu.layout_mismatch`), nothing sent and
    /// the list discarded, as the realization discards a list it refuses; `gpu.queue_busy` while
    /// another queue holds its state, the list left as it was, to go again; what the realization
    /// refuses, the list discarded by it.
    pub(crate) fn submit_list(
        &self,
        queue: NativeQueue,
        list: &mut BatchList,
        waits: &[NativeWait],
    ) -> Result<u64, GpuError> {
        let judged = match self.verify.judge(self.queues(), list) {
            Ok(judged) => judged,
            // Refused while another queue held the state: its holder rereads, never this one.
            Err(GpuError::QueueBusy) => return Err(GpuError::QueueBusy),
            Err(error) => {
                // Discarded as the realization discards a list it refuses: whoever sent it, a
                // deposit drained included, finds it empty, its cases and its kept forms given
                // back. A batch of another device or generation is never in a list of the layer.
                let _ = self.backend_ref().discard(list);
                self.serve_after_list(None);
                // Refused after holding the state, given back: a list another queue deposited
                // meanwhile is read again now, as after a send.
                if self.verify.take_contended() {
                    self.reread_every_queue();
                }
                return Err(error);
            }
        };
        #[cfg(any(test, all(feature = "test-support", debug_assertions)))]
        self.image.asked_panics.play(CardStep::Submit);
        let sent = self.backend_ref().submit(queue, list, waits);
        #[cfg(any(test, all(feature = "test-support", debug_assertions)))]
        self.image.asked_panics.play(CardStep::Submitted);
        if let (Some(judged), Ok(value)) = (judged, &sent) {
            judged.sent(*value);
        }
        match sent {
            Ok(value) => self.serve_after_list(Some((queue, value))),
            // The list left as it was, to go again.
            Err(GpuError::QueueBusy) => {}
            // Discarded by the realization.
            Err(_) => self.serve_after_list(None),
        }
        // A list refused while the state was held waits behind its token: reread now.
        if self.verify.take_contended() {
            self.reread_every_queue();
        }
        sent
    }

    /// Declares in the entry of `list` the tapes of the block `block`, in the order of its
    /// encoding: `false` when the entry is full (`gpu.table_full`). Nothing when the entry is
    /// not reserved (nobody reads it).
    fn declare_block(&self, list: &mut BatchList, block: u32) -> bool {
        let entry = list.declared_mut();
        if !entry.reserved() {
            return true;
        }
        let work = &self.image;
        let Some(tapes) = work.lent() else {
            return true;
        };
        let mut full = None;
        let declared = work.blocks.write(block, |case| {
            case.each_tape(self, &tapes, &mut |tape, head| {
                full = declare_tape(entry, tape, head, self).err();
                full.is_none()
            })
        });
        match (declared, full) {
            (Ok(true), _) => true,
            (_, Some(full)) => {
                entry_full(full, entry, LIST_ENTRY);
                false
            }
            // The block not found: refused all the same, never judged in part.
            (_, None) => false,
        }
    }

    /// Writes into the entry of `list` its waits by logical queue (`docs/specs/P2-fenetre-carte-graphique-et-affichage/010-carte-graphique/001-gpu-sommaire-et-validation.md`
    /// `docs/specs/P2-fenetre-carte-graphique-et-affichage/010-carte-graphique/001-gpu-sommaire-et-validation.md` line 4): for each logical queue with a pass in it, each queue it waits for
    /// by value, or in this image at the value its list received (`values`, per native queue);
    /// a queue folded on the same native queue, `SAME_QUEUE`; a list of this image deposited
    /// elsewhere, its value left at zero, read when the deposit leaves (`finish_case_waits`).
    fn declare_waits(
        &self,
        tapes: &ImageTapes,
        list: &mut BatchList,
        values: &[Option<u64>; QueueRole::COUNT],
    ) {
        let queues = self.queues();
        let entry = list.declared_mut();
        let present = entry.queues();
        for on in QueueRole::ALL
            .into_iter()
            .filter(|on| present & (1 << on.rank()) != 0)
        {
            for of in QueueRole::ALL.into_iter().filter(|of| *of != on) {
                let by_value = tapes.wait_value(on, of);
                let this_image = tapes.holds(of) && tapes.waits_this_image(on, of);
                if by_value == 0 && !this_image {
                    continue;
                }
                let value = if this_image {
                    values
                        .get(widen(queues.native(of).0))
                        .copied()
                        .flatten()
                        .unwrap_or(0)
                        .max(by_value)
                } else {
                    by_value
                };
                entry.add_wait(DeclaredWait::between(queues, on, of, value));
            }
        }
    }

    /// Gives the waits of the entry of `list` left at zero (a list of the image deposited on
    /// another queue) the values `waits` holds for their native queue as the deposit leaves.
    fn finish_case_waits(&self, list: &mut BatchList, waits: &[NativeWait]) {
        let queues = self.queues();
        list.declared_mut().finish_waits(|of| {
            let native = queues.native(of);
            waits
                .iter()
                .filter(|wait| wait.queue == native)
                .map(|wait| wait.value)
                .max()
        });
    }

    /// Pushes into `list`, from `cursor`, the kept forms of `notes` on `queue` that come before
    /// the block `upto` of the queue (every one left for `None`), in their order.
    fn push_noted(
        &self,
        list: &mut BatchList,
        notes: &[KeptNote],
        (queue, cursor): (NativeQueue, &mut usize),
        upto: Option<u32>,
    ) {
        let work = &self.image;
        while let Some(note) = notes.get(*cursor) {
            if note.queue == queue && upto.is_some_and(|upto| note.before > upto) {
                return;
            }
            *cursor += 1;
            if note.queue != queue {
                continue;
            }
            let Some(form) = self.kept_form_of(note.part) else {
                // Its tape holds it until the image ends: a fault of the layer. Pushed by its
                // slot all the same, so that the list the refused image discards gives back
                // the epoch token its verification opened.
                let held = KeptBatch::new(note.slot, note.queue);
                work.push_kept_or_discard(self, list, &held, None);
                work.refuse(codes::USAGE_MISMATCH);
                continue;
            };
            work.push_kept_or_discard(self, list, &form, Some(codes::TABLE_FULL));
            // Its declared entry, made once with the form, beside it in the order of the list.
            if list.declared_mut().reserved() {
                let appended = self
                    .kept_entry_of(note.part)
                    .map(|entry| list.declared_mut().append(&entry));
                match appended {
                    Some(Ok(())) => {}
                    Some(Err(full)) => {
                        entry_full(full, list.declared_mut(), LIST_ENTRY);
                        work.refuse(codes::TABLE_FULL);
                    }
                    // Never: a kept form is made with its entry whenever an entry is read.
                    None => work.refuse(codes::TABLE_FULL),
                }
            }
        }
    }

    /// Adds to the waits of `queue`, after its `count` waits by value, those of the waits of
    /// this image of its logical queues (`ImageTapes::wait_this_image`) on other native queues:
    /// the value a list of the image received there (`values`), or, the list deposited there
    /// (`deposited`, one bit per native queue), a wait by case. A queue whose list holds no tape
    /// of the queue waited for, or whose list was refused, gives none. The count of the waits and
    /// the bits of the waits by case.
    fn this_image_waits(
        &self,
        tapes: &ImageTapes,
        queue: NativeQueue,
        (values, deposited): (&[Option<u64>; QueueRole::COUNT], u32),
        (waits, mut count): (&mut [NativeWait; QueueRole::COUNT], usize),
    ) -> (usize, u32) {
        let queues = self.queues();
        let mut cases = 0_u32;
        for on in QueueRole::ALL
            .into_iter()
            .filter(|on| queues.native(*on) == queue)
        {
            for of in QueueRole::ALL {
                let native = queues.native(of);
                if native == queue || !tapes.holds(of) || !tapes.waits_this_image(on, of) {
                    continue;
                }
                if let Some(value) = values.get(widen(native.0)).copied().flatten() {
                    count = note_wait(
                        waits,
                        count,
                        NativeWait {
                            queue: native,
                            value,
                        },
                    );
                } else if deposited & queue_bit(native) != 0 {
                    cases |= queue_bit(native);
                }
            }
        }
        (count, cases)
    }

    /// Submits `list` on `queue` after `waits`, by value, or deposits it behind a held token, or
    /// behind a deposit still in the queue, or when it waits by case for a list of the image
    /// deposited on another queue (the bits of the second of `waits`), with the parts of the
    /// kept forms `notes` names on `queue`: a list never passes a deposit, nor waits for a value
    /// not submitted yet. A refusal discards it and refuses the image.
    fn send(
        &self,
        queue: NativeQueue,
        region: u32,
        list: &mut BatchList,
        (waits, cases): (&[NativeWait], u32),
        (notes, image): (&[KeptNote], Option<NumberedImage>),
    ) -> Sent {
        let work = &self.image;
        let behind = self
            .background
            .queue(queue)
            .is_some_and(|deposits| deposits.pending.load(Ordering::SeqCst) != 0);
        if behind || cases != 0 {
            // A deposit left after the drain (its token held, or a case it waits for not
            // written yet), or a list it waits for deposited: the list goes behind it.
            return self.deposit_or_refuse(queue, region, list, (waits, cases), (notes, image));
        }
        match self.submit_list(queue, list, waits) {
            Ok(value) => {
                // The cuts owed published once the list took its place, before anything reads
                // the value of the image.
                #[cfg(test)]
                work.stop_owed(self, queue, OwedStop::BeforePublication);
                work.publish_owed(queue);
                self.seal_image_region(queue, region, value);
                self.arm_submitted(queue, value);
                Sent::Value(value)
            }
            // The token held: the batches wait behind it, never thrown.
            Err(GpuError::QueueBusy) => {
                self.deposit_or_refuse(queue, region, list, (waits, cases), (notes, image))
            }
            Err(error) => {
                work.discard_list(self, list);
                work.refuse(error.code());
                Sent::Refused
            }
        }
    }

    /// Deposits `list` into the case of image `region` of `queue`, after the waits by value and
    /// by case of `waits`; the case unable to take it, discards it and refuses the image.
    fn deposit_or_refuse(
        &self,
        queue: NativeQueue,
        region: u32,
        list: &mut BatchList,
        waits: (&[NativeWait], u32),
        carried: (&[KeptNote], Option<NumberedImage>),
    ) -> Sent {
        if self.deposit_image(queue, region, list, waits, carried) {
            Sent::Deposited
        } else {
            let work = &self.image;
            work.discard_list(self, list);
            work.refuse(codes::USAGE_MISMATCH);
            Sent::Refused
        }
    }

    /// Seals the region `region` of an image that sent nothing on the main queue. When it sent
    /// on another queue: an empty submission on the main queue, its deposits drained first,
    /// after the value of the image on each other queue, the region sealed at its value. When a
    /// list of the image was deposited on another queue (`deposited`, one bit per native
    /// queue), the empty submission is deposited too, in the case of image of the main queue,
    /// waiting by case for each such list: its drainer reads their values in their cases, and
    /// the region is sealed at its submission. When it sent nothing: no native call, the region
    /// sealed at the highest value submitted on the main queue.
    fn seal_without_main(
        &self,
        region: u32,
        list: Option<&mut AtomicRefMut<'_, BatchList>>,
        values: &[Option<u64>; QueueRole::COUNT],
        deposited: u32,
    ) {
        let main = self.queues().native(QueueRole::Main);
        if deposited == 0 && values.iter().all(Option::is_none) {
            self.seal_image_region(main, region, self.last_submitted(main));
            return;
        }
        let mut waits = [NativeWait {
            queue: main,
            value: 0,
        }; QueueRole::COUNT];
        let mut count = 0;
        for (queue, value) in values.iter().enumerate() {
            let queue = queue_at(queue);
            if queue == main {
                continue;
            }
            if let (Some(value), Some(wait)) = (value, waits.get_mut(count)) {
                *wait = NativeWait {
                    queue,
                    value: *value,
                };
                count += 1;
            }
        }
        let Some(list) = list else {
            self.image.refuse(codes::USAGE_MISMATCH);
            return;
        };
        self.drain_deposits(main);
        let waits = waits.get(..count).unwrap_or(&[]);
        if deposited == 0 {
            self.send(main, region, list, (waits, 0), (&[], None));
        } else {
            self.deposit_or_refuse(main, region, list, (waits, deposited), (&[], None));
        }
    }

    /// Seals the region of image `region`, open, whose list on the main queue was thrown or
    /// never filled, at the highest value submitted on the main queue: the next turn opens it at
    /// zero, as an image that sent nothing.
    fn seal_thrown_region(&self, region: u32) {
        let main = self.queues().native(QueueRole::Main);
        self.upload_ring()
            .seal_thrown(region, self.last_submitted(main));
    }

    /// `seal_thrown_region`, or the region in doubt when a part of its image `left` for the card on
    /// another queue, or may have: the main queue says nothing of the end of that part.
    fn close_thrown_region(&self, region: u32, left: bool) {
        if left {
            self.upload_ring().doubt(region);
        } else {
            self.seal_thrown_region(region);
        }
    }

    /// Whether a list of the image of `region` is still to leave: its submission runs, or a list of it
    /// waits in its case of a native queue.
    pub(crate) fn has_lists_to_send(&self, region: u32) -> bool {
        // Acquire: the image read over submitted its last list before.
        let leaves = self.image.leaving.load(Ordering::Acquire) == region;
        leaves
            || self.background.queues.iter().any(|deposits| {
                let case = deposits.images.get(widen(region));
                // Acquire: as a claim reads it.
                case.is_some_and(|case| case.word.load(Ordering::Acquire) == PENDING)
            })
    }

    /// Submits nothing on every native queue, the main one last, after the others: its value on the
    /// main queue, which the card reaches once it ended everything submitted before this call, a
    /// submission that panicked included, whatever became of its value. `None` when a queue does not
    /// take it (its token held, a refusal, a panic). At the service point: it allocates its list.
    pub(crate) fn submit_after_everything(&self) -> Option<u64> {
        let main = self.queues().native(QueueRole::Main);
        let mut waits = [NativeWait {
            queue: main,
            value: 0,
        }; QueueRole::COUNT];
        let mut count = 0;
        let mut list = BatchList::with_places(0, 0);
        let mut send = |queue: NativeQueue, waits: &[NativeWait]| {
            // Its panic goes no further: the regions stay in doubt.
            let (sent, _) = self.submit_deposited(queue, &mut list, waits);
            match sent {
                Ok(value) => {
                    self.arm_submitted(queue, value);
                    Some(value)
                }
                Err(error) => {
                    if error == GpuError::QueueBusy {
                        self.objects.ask_service();
                    }
                    None
                }
            }
        };
        let others = (0..self.background.queues.len()).map(queue_at);
        for queue in others.filter(|queue| *queue != main) {
            let value = send(queue, &[])?;
            if let Some(wait) = waits.get_mut(count) {
                *wait = NativeWait { queue, value };
                count += 1;
            }
        }
        send(main, waits.get(..count).unwrap_or(&[]))
    }

    /// Gives back the region of the image in progress, lost by a panic of a node of the card, no
    /// recorder of it left. A list of it deposited on the main queue keeps it: its drainer seals it.
    /// Nothing for a region sealed already, nor for one in doubt, which the service point opens again
    /// once the card is done with it.
    pub(crate) fn abandon_image_region(&self) {
        // Relaxed: written by `claim_image_cases` before the image, which the graph orders.
        let region = self.image.region.load(Ordering::Relaxed);
        let deposited = self
            .background
            .queue(self.queues().native(QueueRole::Main))
            .and_then(|deposits| deposits.images.get(widen(region)))
            // Acquire: as a claim reads it.
            .is_some_and(|case| case.word.load(Ordering::Acquire) == PENDING);
        if !deposited {
            self.abandon_upload_region(region);
        }
    }

    /// Seals the region of image `region` at `value` when `queue` is the main queue: the
    /// region opens again once the card reached the submission of its image.
    fn seal_image_region(&self, queue: NativeQueue, region: u32, value: u64) {
        if queue != self.queues().native(QueueRole::Main) {
            return;
        }
        let point = TimelinePoint {
            role: QueueRole::Main,
            value,
        };
        if let Err(error) = self.upload_ring().seal(region, point) {
            journal!(
                warn,
                GPU_CHANNEL,
                "the region {} of the upload ring was not sealed by its image: {}",
                region,
                error.code()
            );
        }
    }

    /// Deposits the batches and the kept entries of `list` into the case of image `region` of
    /// `queue`, behind what is deposited, with `waits`, by value and by case (one bit per
    /// native queue whose case of image `region` it waits for), then tries the flag. Each kept
    /// form `notes` names on `queue` raises the count of the deposits of its part, so that
    /// neither the form nor the chunks of its tape are given back before the deposit is
    /// submitted.
    /// Never waits, never allocates: the list of the node is exchanged against the empty list
    /// of the case. `false` when the case cannot take them (a fault of whoever keeps the rhythm
    /// of the images, which `claim_image_cases` refuses first): nothing deposited, `list` as it
    /// was.
    fn deposit_image(
        &self,
        queue: NativeQueue,
        region: u32,
        list: &mut BatchList,
        (waits, case_roles): (&[NativeWait], u32),
        (notes, image): (&[KeptNote], Option<NumberedImage>),
    ) -> bool {
        let Some(deposits) = self.background.queue(queue) else {
            return false;
        };
        let Some(case) = deposits.images.get(widen(region)) else {
            return false;
        };
        // Acquire: the submission that freed the case wrote its word last (release).
        if case.word.load(Ordering::Acquire) == PENDING {
            return false;
        }
        {
            let Ok(mut load) = case.load.try_borrow_mut() else {
                return false;
            };
            if !load.list.holds_nothing() || waits.len() > load.waits.len() {
                return false;
            }
            core::mem::swap(&mut load.list, list);
            for (kept, wait) in load.waits.iter_mut().zip(waits) {
                *kept = *wait;
            }
            load.count = waits.len();
            load.case_roles = case_roles;
            load.image = image;
            load.parts.clear();
            for note in notes.iter().filter(|note| note.queue == queue) {
                // A place per part: never full.
                if load.parts.len() < load.parts.capacity() {
                    self.hold_for_deposit(note.part);
                    load.parts.push(note.part);
                }
            }
        }
        // Relaxed: published to the drainer by the queue, to `claim_image_cases` by the order
        // of the graph.
        case.word.store(PENDING, Ordering::Relaxed);
        // The bits of the cuts owed its plan read, before the count goes up: a reader that
        // counts it reads them.
        let work = &self.image;
        case.owed
            .store(work.owed_read_of(queue).bits(), Ordering::Release);
        // Counted before it enters the queue: a count never under what the queue holds.
        deposits.pending.fetch_add(1, Ordering::SeqCst);
        deposits.pending_images.fetch_add(1, Ordering::SeqCst);
        if deposits.deposits.push(Deposit::Image(region)).is_err() {
            // Never: the queue has a place per case of image; undone all the same.
            case.owed.store(0, Ordering::Release);
            deposits.pending.fetch_sub(1, Ordering::SeqCst);
            deposits.pending_images.fetch_sub(1, Ordering::SeqCst);
            if let Ok(mut load) = case.load.try_borrow_mut() {
                core::mem::swap(&mut load.list, list);
                for part in load.parts.drain(..) {
                    self.end_deposit(part);
                }
            }
            case.word.store(0, Ordering::Release);
            return false;
        }
        // The cuts owed published once the deposit took its place in the queue.
        #[cfg(test)]
        work.stop_owed(self, queue, OwedStop::BeforePublication);
        work.publish_owed(queue);
        // The barrier before the flag: whoever gives the flag or the token back passes its own
        // before rereading, so one of the two sees the other.
        fence(Ordering::SeqCst);
        self.drain(queue, deposits);
        true
    }

    /// Drains the deposits of `queue` when it has any: one atomic load when it has none. The
    /// node of an image calls it before its own submission on `queue`.
    pub(crate) fn drain_deposits(&self, queue: NativeQueue) {
        let Some(deposits) = self.background.queue(queue) else {
            return;
        };
        if deposits.pending.load(Ordering::SeqCst) == 0 {
            return;
        }
        self.drain(queue, deposits);
    }

    /// Drains the deposits of every native queue: the service point, before it serves.
    pub(crate) fn drain_every_queue(&self) {
        for queue in 0..self.background.queues.len() {
            self.drain_deposits(queue_at(queue));
        }
    }

    /// After a call that held the token of `queue` outside the node of an image: rereads the
    /// deposits and, when there are any, leaves the mark of resumption, then drains when the
    /// flag is free. Never waits.
    pub(crate) fn reread_after_token(&self, queue: NativeQueue) {
        let Some(deposits) = self.background.queue(queue) else {
            return;
        };
        fence(Ordering::SeqCst);
        if deposits.pending.load(Ordering::SeqCst) == 0 {
            return;
        }
        deposits.resume.store(true, Ordering::SeqCst);
        self.drain(queue, deposits);
    }

    /// After a call that held the submission token of the queue of `role` outside this layer
    /// (a gate of the frames of a runtime): rereads the deposits of its native queue and, when
    /// there are any, leaves the mark of resumption and drains when the flag is free. Never
    /// waits.
    ///
    /// # Errors
    ///
    /// `gpu.background_in_frame` on a thread of the image, before anything else: nothing read
    /// nor submitted.
    pub fn after_queue_call(&self, role: QueueRole) -> Result<(), GpuError> {
        if let Some(thread) = image_thread() {
            return Err(GpuError::BackgroundInFrame { thread });
        }
        self.reread_after_token(self.queues().native(role));
        Ok(())
    }

    /// Rereads the deposits of every native queue: the service point, after the realization
    /// served, which may have held a token.
    pub(crate) fn reread_every_queue(&self) {
        for queue in 0..self.background.queues.len() {
            self.reread_after_token(queue_at(queue));
        }
    }

    /// Takes the flag of `queue` when it is free and submits its deposits in order; gives it
    /// back and drains again while something is left to it. Never waits: the flag held, the
    /// drainer in progress rereads after giving it back.
    fn drain(&self, queue: NativeQueue, deposits: &QueueDeposits) {
        loop {
            let taken =
                deposits
                    .draining
                    .compare_exchange(false, true, Ordering::SeqCst, Ordering::SeqCst);
            if taken.is_err() {
                return;
            }
            // A mark left before the flag was taken is served by this drain: cleared, so that a
            // later token held does not cost one turn more.
            deposits.resume.store(false, Ordering::SeqCst);
            let flag = DrainFlag(&deposits.draining);
            let drained = self.empty_deposits(queue, deposits);
            #[cfg(test)]
            self.stop_before_release(queue, drained);
            drop(flag);
            fence(Ordering::SeqCst);
            if drained {
                // A deposit that came after the last look: its depositor found the flag held.
                if deposits.is_empty() {
                    return;
                }
            } else {
                // The token held: whoever holds it rereads when it gives it back, or the service
                // point asked here drains.
                self.objects.ask_service();
                if !deposits.resume.swap(false, Ordering::SeqCst) {
                    return;
                }
            }
        }
    }

    /// Submits the deposits of `queue` in their order, the head first, the flag held. `false`
    /// when the token is held: the deposit stays at the head.
    fn empty_deposits(&self, queue: NativeQueue, deposits: &QueueDeposits) -> bool {
        while let Some(deposit) = deposits.head.pop().or_else(|| deposits.deposits.pop()) {
            let stopped = match deposit {
                Deposit::Image(index) => {
                    (!self.submit_deposit(queue, deposits, index)).then_some(Deposit::Image(index))
                }
                Deposit::Background(deposit) => self
                    .submit_background_deposit(queue, deposits, deposit)
                    .err()
                    .map(Deposit::Background),
            };
            if let Some(deposit) = stopped {
                // The flag held, the drainer alone touches the head: its place is free.
                if deposits.head.push(deposit).is_err() {
                    journal!(
                        error,
                        GPU_CHANNEL,
                        "a deposit of queue {} lost its place at the head",
                        queue.0
                    );
                }
                return false;
            }
        }
        true
    }

    /// `submit_list` for a deposit, which gives its case, its counts and its region back before a
    /// panic goes on: the list discarded and refused, and the panic, for the caller to let go on
    /// (`resume_unwind`) once done. Left where it was, the deposit would hold its queue for ever:
    /// every image after it waits behind it.
    fn submit_deposited(
        &self,
        queue: NativeQueue,
        list: &mut BatchList,
        waits: &[NativeWait],
    ) -> (Result<u64, GpuError>, Option<Box<dyn Any + Send>>) {
        // Unwind safe: the list is discarded, nothing the submission wrote in it is read after.
        let sent = catch_unwind(AssertUnwindSafe(|| self.submit_list(queue, list, waits)));
        match sent {
            Ok(sent) => (sent, None),
            Err(panic) => {
                let _ = self.backend_ref().discard(list);
                self.serve_after_list(None);
                let what = "a submission that panicked";
                (Err(GpuError::UsageMismatch { what }), Some(panic))
            }
        }
    }

    /// Submits the deposit of the case `index` of `queue`, then does what the node does around
    /// its submission: the seal of the region of the image, the word of the case written
    /// last, which frees it, the counts, the ask of service; then it resumes every other native
    /// queue, the main one or not, that holds a deposit of image, which may wait for this case.
    /// `false` when the token is held, or when a case the deposit waits for still holds its list
    /// deposited: nothing changed.
    fn submit_deposit(&self, queue: NativeQueue, deposits: &QueueDeposits, index: u32) -> bool {
        let Some(case) = deposits.images.get(widen(index)) else {
            return true;
        };
        let Ok(mut load) = case.load.try_borrow_mut() else {
            // Never: the depositor gives the case back before its index enters the queue.
            return false;
        };
        let CaseLoad {
            list,
            waits,
            count,
            case_roles,
            parts,
            image,
        } = &mut *load;
        let image = *image;
        let mut all = *waits;
        let Some(count) = self.read_case_waits(index, *case_roles, &mut all, *count) else {
            // Not ready: it stays at the head, as behind a held token.
            return false;
        };
        let waits = all.get(..count).unwrap_or(&[]);
        // The waits by case of its entry, read now (`docs/specs/P2-fenetre-carte-graphique-et-affichage/010-carte-graphique/001-gpu-sommaire-et-validation.md` line 4).
        self.finish_case_waits(list, waits);
        let (submitted, panicked) = self.submit_deposited(queue, list, waits);
        if panicked.is_some() {
            // Given to the card or not: its region waits for the proof, whatever its queue.
            self.upload_ring().doubt(index);
        }
        // Submitted or discarded: the epoch holds the objects its forms name, and each part is
        // let go.
        if !matches!(submitted, Err(GpuError::QueueBusy)) {
            for part in parts.drain(..) {
                self.end_deposit(part);
            }
        }
        drop(load);
        let word = match submitted {
            Err(GpuError::QueueBusy) => return false,
            Ok(value) => {
                // The image the deposit carries, noted now that it has its value, in the ring of
                // the drainer of `queue`: the node may be writing its own at the same time.
                if let Some(image) = image {
                    self.timing.note_drained_image(queue, value, image);
                }
                self.seal_image_region(queue, index, value);
                self.arm_submitted(queue, value);
                value
            }
            // The realization discarded the list: on the main queue, the region of its image is
            // sealed as a list thrown; the cuts owed its plan read are given back first, before
            // the case is freed and the count goes down, the count of the lifts raised.
            Err(error) => {
                if queue == self.queues().native(QueueRole::Main) {
                    self.close_thrown_region(index, count != 0);
                }
                // Acquire: written before its count went up (release).
                let owed = PassKinds::of_bits(case.owed.load(Ordering::Acquire));
                self.image.lift_owed(queue, owed);
                self.image.say_deposit_refused(error.code());
                REFUSED
            }
        };
        // Release: a reader that reads the case empty after the count reads the word after the
        // giving back.
        case.owed.store(0, Ordering::Release);
        // Release: whoever reads the case free (acquire) finds it given back, and the drainer
        // of the main queue its value or its refusal; the drainer touches it no more.
        case.word.store(word, Ordering::Release);
        #[cfg(test)]
        self.image.stop_owed(self, queue, OwedStop::BeforeCountDown);
        deposits.pending.fetch_sub(1, Ordering::SeqCst);
        deposits.pending_images.fetch_sub(1, Ordering::SeqCst);
        #[cfg(test)]
        self.image.stop_owed(self, queue, OwedStop::AfterCountDown);
        // Submitted or refused, the service is asked: what this case held is to give back.
        self.objects.ask_service();
        // The barrier after the word: a drainer of another queue that read the case still
        // deposited passes its own before reading the mark, so one of the two sees the other.
        fence(Ordering::SeqCst);
        // Every other native queue that holds a deposit of image may wait for this case: it is
        // resumed now, never left for the next image nor a service point.
        for (rank, other) in self.background.queues.iter().enumerate() {
            let other_queue = queue_at(rank);
            if other_queue != queue && other.pending_images.load(Ordering::SeqCst) != 0 {
                other.resume.store(true, Ordering::SeqCst);
                self.drain(other_queue, other);
            }
        }
        if let Some(panic) = panicked {
            resume_unwind(panic);
        }
        true
    }

    /// Adds to `waits`, after its `count` waits by value, the waits by case of a deposit of
    /// the case of image `region`: for each native queue of `case_roles`, the word of its case
    /// of image `region`, read once (acquire): its value is a wait; refused, its list was
    /// discarded and nothing of it runs, no wait. The count of the waits, or `None` while one of
    /// these cases still holds its list deposited.
    fn read_case_waits(
        &self,
        region: u32,
        case_roles: u32,
        waits: &mut [NativeWait; QueueRole::COUNT],
        mut count: usize,
    ) -> Option<usize> {
        if case_roles == 0 {
            return Some(count);
        }
        for (rank, deposits) in self.background.queues.iter().enumerate() {
            let queue = queue_at(rank);
            if case_roles & queue_bit(queue) == 0 {
                continue;
            }
            let Some(case) = deposits.images.get(widen(region)) else {
                continue;
            };
            // Acquire: the drainer of that queue wrote the word last (release).
            match case.word.load(Ordering::Acquire) {
                PENDING => return None,
                REFUSED => {}
                value => {
                    if let Some(wait) = waits.get_mut(count) {
                        *wait = NativeWait { queue, value };
                        count += 1;
                    }
                }
            }
        }
        Some(count)
    }

    /// Submits the background deposit `deposit` of `queue` through the list of the queue, the
    /// flag held, then does what its submission asks: the seal of the region it leased, its
    /// value armed, the word of its case of ticket written last, the case free again, the count
    /// down, the service asked. Refused by the realization, its batch is discarded, its case
    /// says why, and its region is sealed at its seal before, nothing having read it. The
    /// deposit itself back when the token is held: nothing changed.
    fn submit_background_deposit(
        &self,
        queue: NativeQueue,
        deposits: &QueueDeposits,
        mut deposit: BackgroundDeposit,
    ) -> Result<(), BackgroundDeposit> {
        let Ok(mut list) = deposits.list.try_borrow_mut() else {
            // Never: whoever holds the flag alone borrows it.
            return Err(deposit);
        };
        if !deposit.batch.is_empty() {
            let batch = core::mem::replace(
                &mut deposit.batch,
                NativeBatch::empty(BatchKind::Background, queue),
            );
            if let Err(batch) = list.push(batch) {
                // Never: the list is drained by each submission.
                deposit.batch = batch;
                return Err(deposit);
            }
        }
        let ticket = deposits.tickets.get(widen(deposit.case));
        // Its entry leaves with it, exchanged with that of the list, and comes back after: the
        // case is the deposit's until its word is written.
        let mut entry = ticket.and_then(|ticket| ticket.entry.try_borrow_mut().ok());
        if let Some(entry) = entry.as_deref_mut() {
            core::mem::swap(list.declared_mut(), entry);
        }
        let waits = deposit.waits.get(..deposit.count).unwrap_or(&[]);
        let (submitted, panicked) = self.submit_deposited(queue, &mut list, waits);
        if let Some(entry) = entry.as_deref_mut() {
            core::mem::swap(list.declared_mut(), entry);
        }
        drop(entry);
        if matches!(submitted, Err(GpuError::QueueBusy)) {
            // The list left as it was: its batch back into the deposit.
            if let Some(batch) = list.drain().next() {
                deposit.batch = batch;
            }
            return Err(deposit);
        }
        drop(list);
        let Some(ticket) = ticket else {
            return Ok(());
        };
        let ring = self.upload_ring();
        let main = self.queues().native(QueueRole::Main);
        let word = match submitted {
            Ok(value) => {
                if let Some(region) = deposit.region {
                    ring.seal_given(region, Some((queue, value)), main);
                }
                self.arm_submitted(queue, value);
                value
            }
            Err(error) => {
                match deposit.region {
                    Some(region) if panicked.is_some() => ring.doubt_given(region),
                    Some(region) => ring.seal_given(region, None, main),
                    None => {}
                }
                // Release: a reader that reads this code reads the generation of the deposit
                // it refuses, raised before; the word below publishes it to the others.
                ticket
                    .refusal
                    .store(code_rank(error.code()), Ordering::Release);
                journal!(
                    warn,
                    GPU_CHANNEL,
                    "a background submission on queue {} refused by {}: its batch discarded",
                    queue.0,
                    error.code()
                );
                REFUSED
            }
        };
        // Release: whoever reads the ticket (acquire) finds its value, or its refusal.
        ticket.word.store(word, Ordering::Release);
        // A place per case: never full.
        let _ = deposits.free_tickets.push(deposit.case);
        deposits.pending.fetch_sub(1, Ordering::SeqCst);
        self.objects.ask_service();
        if let Some(panic) = panicked {
            resume_unwind(panic);
        }
        Ok(())
    }

    /// Submits `tapes` outside an image, on the queue of `role`, after `waits`, with the lease
    /// `region` when its passes upload: encoded on the calling thread in one background batch,
    /// deposited at the tail of the background queue of the native queue, then drained when
    /// the flag is free. Never waits: the token held, the batch stays deposited, and the node
    /// of the next image or the next service point submits it, in its order. The lease given is
    /// spent: its region is sealed by the submission, on its queue.
    ///
    /// # Errors
    ///
    /// Before anything is encoded, nothing deposited and the lease still leased:
    /// `gpu.background_in_frame` on a thread of the image; `gpu.wrong_device` for a tape of
    /// another device; `gpu.usage_mismatch` for a tape of another queue than `role`, a tape that
    /// names a region of image or a background region other than that of `region`, a lease
    /// spent, or a tape that reads back encoded already; `gpu.wait_not_submitted` for a wait on
    /// a value not submitted yet; `gpu.queue_busy` when every case of ticket of the queue is
    /// taken; what the encoding refused (the background reservoir empty, `gpu.pool_exhausted`):
    /// the caller tries again after the next service point.
    pub fn submit_background(
        &self,
        role: QueueRole,
        tapes: &[&CommandTape],
        waits: &[TimelinePoint],
        region: Option<&mut BackgroundRegion<'_>>,
    ) -> Result<BackgroundSubmit, GpuError> {
        if let Some(thread) = image_thread() {
            return Err(GpuError::BackgroundInFrame { thread });
        }
        let lease = region.as_deref().map(BackgroundRegion::lease);
        let ring = self.upload_ring();
        for tape in tapes {
            if !tape.is_of(self) {
                return Err(GpuError::WrongDevice {
                    object: "command tape",
                });
            }
            let header = tape.header();
            let named = header.region.lease();
            if header.queue != role
                || header.region.names_image()
                || named.is_some_and(|named| Some(named) != lease)
            {
                return Err(GpuError::UsageMismatch {
                    what: "a background tape of another queue or another region",
                });
            }
        }
        if lease.is_some_and(|lease| !ring.is_live(lease)) {
            return Err(GpuError::UsageMismatch {
                what: "a lease spent",
            });
        }
        let queue = self.queues().native(role);
        let waits_given = waits;
        let (waits, count) = self.native_waits(queue, waits)?;
        let deposits = self
            .background
            .queue(queue)
            .ok_or(GpuError::UnknownQueue { queue: queue.0 })?;
        let taken = tapes.iter().take_while(|tape| tape.take_encoding()).count();
        if taken < tapes.len() {
            give_encoding_back(tapes.get(..taken).unwrap_or(&[]));
            return Err(ENCODED_AGAIN);
        }
        let Some(case) = deposits.free_tickets.pop() else {
            give_encoding_back(tapes);
            return Err(GpuError::QueueBusy);
        };
        let ticket = self.take_ticket(role, queue, deposits, case);
        // A wait on its own native queue (a logical queue folded on it): the first pass begins
        // with a cut, which the boundary lets the wait go for; the wait is kept all the same, for
        // an empty batch or a first command of another kind (§3.9).
        let own = waits
            .get(..count)
            .unwrap_or(&[])
            .iter()
            .any(|wait| wait.queue == queue);
        let mut cuts = if own {
            HeadCuts::AT_HEAD
        } else {
            HeadCuts::NONE
        };
        // The cuts owed to its queue, at its encoding (`docs/specs/P2-fenetre-carte-graphique-et-affichage/010-carte-graphique/001-gpu-sommaire-et-validation.md` line 1
        // (c)): its first tape marked towards the sorts owed; nothing erased.
        let owed = self.image.owed_now(self, queue);
        // One rank at most: never full.
        let _ = cuts.add(0, owed);
        // Its entry checked to hold it before the encoding, so that a submission it cannot hold
        // is refused before any batch is made; filled after.
        if let Err(error) = self.background_fits(deposits, case, tapes, &cuts) {
            give_encoding_back(tapes);
            // A place per case: never full.
            let _ = deposits.free_tickets.push(case);
            return Err(error);
        }
        let mut batch = NativeBatch::empty(BatchKind::Background, queue);
        let report = self
            .backend_ref()
            .encode(tapes, &self.handles(), 0, cuts, &mut batch);
        if let Some(error) = report.refused {
            give_encoding_back(tapes);
            // A place per case: never full.
            let _ = deposits.free_tickets.push(case);
            return Err(error);
        }
        say_skipped(&report, "a background submission");
        self.declare_background(deposits, case, (role, tapes, waits_given), &cuts);
        if let Some(lease) = lease {
            ring.give_lease(lease);
        }
        let deposit = BackgroundDeposit {
            batch,
            waits,
            count,
            region: lease,
            case,
        };
        // What its tapes leave owed to its queue, lifted once it entered the queue of deposits.
        let leaves = tapes.iter().fold(PassKinds::NONE, |owed, tape| {
            let (serves, owes) = tape.kinds();
            owed.followed_by(serves, owes)
        });
        // Counted before it enters the queue: a count never under what the queue holds.
        deposits.pending.fetch_add(1, Ordering::SeqCst);
        if let Err(deposit) = deposits.deposits.push(Deposit::Background(deposit)) {
            // Never: a place per case of ticket and per case of image.
            deposits.pending.fetch_sub(1, Ordering::SeqCst);
            journal!(
                error,
                GPU_CHANNEL,
                "a background submission on queue {} found no place in its queue: discarded",
                queue.0
            );
            if let (Deposit::Background(deposit), Ok(mut list)) =
                (deposit, deposits.list.try_borrow_mut())
                && list.push(deposit.batch).is_ok()
            {
                let _ = self.backend_ref().discard(&mut list);
                self.serve_after_list(None);
            }
            if let Some(lease) = lease {
                ring.take_lease_back(lease);
            }
            let _ = deposits.free_tickets.push(case);
            return Err(GpuError::QueueBusy);
        }
        // Counted first, lifted before its own drain: an image whose plan sees the lift finds the
        // batch counted at its send and takes its place behind it.
        #[cfg(test)]
        self.image.stop_owed(self, queue, OwedStop::BeforeLift);
        self.image.lift_owed(queue, leaves);
        // The barrier before the flag: whoever gives the flag or the token back passes its own
        // before rereading, so one of the two sees the other.
        fence(Ordering::SeqCst);
        self.drain(queue, deposits);
        match self.background_state(ticket) {
            Ok(BackgroundState::Submitted(point)) => Ok(BackgroundSubmit::Submitted(point)),
            _ => Ok(BackgroundSubmit::Queued(ticket)),
        }
    }

    /// Checks that the entry of the case of ticket `case` holds the passes of `tapes`, marked by
    /// `cuts`, before they are encoded (`docs/specs/P2-fenetre-carte-graphique-et-affichage/010-carte-graphique/001-gpu-sommaire-et-validation.md` line 1 (d)): counted at
    /// most, never written. Nothing when the entry is not reserved.
    ///
    /// # Errors
    ///
    /// `gpu.table_full` when its passes, its accesses or its cuts would not hold, said in the
    /// journal.
    fn background_fits(
        &self,
        deposits: &QueueDeposits,
        case: u32,
        tapes: &[&CommandTape],
        cuts: &HeadCuts,
    ) -> Result<(), GpuError> {
        let Some(entry) = deposits
            .tickets
            .get(widen(case))
            .and_then(|ticket| ticket.entry.try_borrow().ok())
        else {
            return Ok(());
        };
        if !entry.reserved() {
            return Ok(());
        }
        let head = |rank| cuts.after_of(rank).unwrap_or(PassKinds::NONE);
        fits(entry.places(), tapes, head).map_err(|full| entry_full(full, &entry, BACKGROUND_ENTRY))
    }

    /// Declares in the entry of the case of ticket `case` the passes of `tapes`, a background
    /// submission on `role` after `waits`, once encoded, its tapes marked by `cuts`
    /// (`docs/specs/P2-fenetre-carte-graphique-et-affichage/010-carte-graphique/001-gpu-sommaire-et-validation.md` line 1 (b)), and its waits by logical queue: each queue
    /// it waits for at its value, `SAME_QUEUE` for one folded on its native queue. Nothing when
    /// the entry is not reserved. Never full: `background_fits` counted it first.
    fn declare_background(
        &self,
        deposits: &QueueDeposits,
        case: u32,
        (role, tapes, waits): (QueueRole, &[&CommandTape], &[TimelinePoint]),
        cuts: &HeadCuts,
    ) {
        let Some(mut entry) = deposits
            .tickets
            .get(widen(case))
            .and_then(|ticket| ticket.entry.try_borrow_mut().ok())
        else {
            return;
        };
        if !entry.reserved() {
            return;
        }
        entry.clear();
        for (rank, tape) in (0_u32..).zip(tapes) {
            let head = cuts.after_of(rank).unwrap_or(PassKinds::NONE);
            if let Err(full) = declare_tape(&mut entry, tape, head, self) {
                // Never, the entry counted first: judged as nothing rather than in part.
                entry_full(full, &entry, BACKGROUND_ENTRY);
                entry.clear();
                return;
            }
        }
        let queues = self.queues();
        for point in waits
            .iter()
            .filter(|point| point.value > 0 && point.role != role)
        {
            entry.add_wait(DeclaredWait::between(queues, role, point.role, point.value));
        }
    }

    /// The waits of `waits` brought to the highest value per native queue, each checked against
    /// the values the layer submitted; waits on the value zero, reached always, left out.
    fn native_waits(
        &self,
        queue: NativeQueue,
        waits: &[TimelinePoint],
    ) -> Result<([NativeWait; QueueRole::COUNT], usize), GpuError> {
        let mut native = [NativeWait { queue, value: 0 }; QueueRole::COUNT];
        let mut count = 0;
        for point in waits.iter().filter(|point| point.value > 0) {
            let on = self.queues().native(point.role);
            let submitted = self.last_submitted(on);
            if point.value > submitted {
                return Err(GpuError::WaitNotSubmitted {
                    value: point.value,
                    submitted,
                });
            }
            count = note_wait(
                &mut native,
                count,
                NativeWait {
                    queue: on,
                    value: point.value,
                },
            );
        }
        Ok((native, count))
    }

    /// Takes the case of ticket `case` of `queue` again for a new deposit: its generation
    /// raised, then its word pending.
    fn take_ticket(
        &self,
        role: QueueRole,
        queue: NativeQueue,
        deposits: &QueueDeposits,
        case: u32,
    ) -> BackgroundTicket {
        let generation = deposits.tickets.get(widen(case)).map_or(0, |ticket| {
            let generation = ticket.generation.fetch_add(1, Ordering::AcqRel) + 1;
            // Release: a reader that reads it pending reads the generation above.
            ticket.word.store(PENDING, Ordering::Release);
            generation
        });
        BackgroundTicket {
            role,
            queue: queue.0,
            case,
            generation,
            device: self.mark(),
        }
    }

    /// What became of the background submission of `ticket`: one atomic load of its word,
    /// between two of its generation. Never waits.
    ///
    /// # Errors
    ///
    /// `gpu.wrong_device` for a ticket of another device; `gpu.stale_handle` once its case was
    /// taken again (a ticket is read before `gpu.pools.max_per_queue` other deposits on its
    /// queue); `gpu.out_of_bounds` for a ticket outside the cases.
    pub fn background_state(&self, ticket: BackgroundTicket) -> Result<BackgroundState, GpuError> {
        if ticket.device != self.mark() {
            return Err(GpuError::WrongDevice {
                object: "background ticket",
            });
        }
        let case = self
            .background
            .queue(NativeQueue(ticket.queue))
            .and_then(|deposits| deposits.tickets.get(widen(ticket.case)))
            .ok_or(GpuError::OutOfBounds {
                what: "a background ticket",
            })?;
        let stale = GpuError::StaleHandle {
            object: "background ticket",
        };
        if case.generation.load(Ordering::Acquire) != ticket.generation {
            return Err(stale);
        }
        // Acquire: the word is written last, after the refusal and the generation.
        let state = match case.word.load(Ordering::Acquire) {
            PENDING => BackgroundState::Pending,
            // Acquire: a code of a later refusal is read with the generation of its deposit,
            // which the second read below then finds raised: a case taken again is told stale.
            REFUSED => BackgroundState::Refused(code_of_rank(case.refusal.load(Ordering::Acquire))),
            value => BackgroundState::Submitted(TimelinePoint {
                role: ticket.role,
                value,
            }),
        };
        if case.generation.load(Ordering::Acquire) != ticket.generation {
            return Err(stale);
        }
        Ok(state)
    }

    /// The deposits of the native queue of `role` not submitted yet: `background_pending` of
    /// `gpu.queue.list`.
    pub(crate) fn background_pending(&self, role: QueueRole) -> u32 {
        self.background
            .queue(self.queues().native(role))
            .map_or(0, |deposits| deposits.pending.load(Ordering::Relaxed))
    }

    /// For the tests: the hook of a drainer before the giving back of its flag, after its
    /// refusal (`drained` false) or after it emptied the queue.
    #[cfg(test)]
    fn stop_before_release(&self, queue: NativeQueue, drained: bool) {
        let hooks = &self.background;
        let hook = if drained {
            &hooks.after_drain
        } else {
            &hooks.after_refusal
        };
        let hook = hook.try_borrow().ok().and_then(|hook| *hook);
        if let Some(hook) = hook {
            hook(self, queue);
        }
    }

    /// Drains what the node of an image deposited on `queue` before a submission that takes
    /// the token itself (the present of a surface, §3.20): one atomic load when nothing is
    /// deposited.
    ///
    /// # Errors
    ///
    /// `gpu.queue_busy` when the flag or the token is held while images are deposited: nothing
    /// submitted; the caller tries again as after a held token.
    pub(crate) fn drain_before_own(&self, queue: NativeQueue) -> Result<(), GpuError> {
        let Some(deposits) = self.background.queue(queue) else {
            return Ok(());
        };
        if deposits.pending_images.load(Ordering::SeqCst) == 0 {
            return Ok(());
        }
        let taken =
            deposits
                .draining
                .compare_exchange(false, true, Ordering::SeqCst, Ordering::SeqCst);
        if taken.is_err() {
            return Err(GpuError::QueueBusy);
        }
        let drained = self.empty_deposits(queue, deposits);
        deposits.draining.store(false, Ordering::SeqCst);
        if drained {
            Ok(())
        } else {
            self.objects.ask_service();
            Err(GpuError::QueueBusy)
        }
    }

    /// The sorts of the cuts owed the images deposited on `queue` and not submitted read, as a
    /// reader reads them before the word (`docs/specs/P2-fenetre-carte-graphique-et-affichage/010-carte-graphique/001-gpu-sommaire-et-validation.md` line 1 (c), order
    /// (3)): the count of the images deposited (`Acquire`), then, when it is not zero, the case of
    /// each region (`Acquire`). One atomic load when none is deposited.
    pub(crate) fn owed_in_deposits(&self, queue: NativeQueue) -> PassKinds {
        let Some(deposits) = self.background.queue(queue) else {
            return PassKinds::NONE;
        };
        if deposits.pending_images.load(Ordering::Acquire) == 0 {
            return PassKinds::NONE;
        }
        deposits.images.iter().fold(PassKinds::NONE, |owed, case| {
            owed.with(PassKinds::of_bits(case.owed.load(Ordering::Acquire)))
        })
    }

    /// For the tests: the word of the case of image `region` of `queue`.
    #[cfg(test)]
    pub(crate) fn image_case_word(&self, queue: NativeQueue, region: u32) -> Option<u64> {
        let case = self.background.queue(queue)?.images.get(widen(region))?;
        Some(case.word.load(Ordering::Acquire))
    }

    /// For the tests: the cases of ticket of `queue` free.
    #[cfg(test)]
    pub(crate) fn free_ticket_cases(&self, queue: NativeQueue) -> usize {
        self.background
            .queue(queue)
            .map_or(0, |deposits| deposits.free_tickets.len())
    }
}

/// The bit of `queue` in a word of queues; none past the bits of the word.
fn queue_bit(queue: NativeQueue) -> u32 {
    1_u32.checked_shl(queue.0).unwrap_or(0)
}

/// Says in the journal, channel `gpu`, the commands `what` (an image, a background submission)
/// skipped, one line at most, with the refusal of the first.
fn say_skipped(report: &EncodeReport, what: &str) {
    let skipped: u64 = report.skipped.iter().copied().map(u64::from).sum();
    if skipped == 0 {
        return;
    }
    let first = report
        .first_skip
        .map_or(codes::USAGE_MISMATCH, |error| error.code());
    // In the order of `SkipReason::ALL`.
    let [stale, destroyed, resident, faulty, blocked] = report.skipped;
    journal!(
        warn,
        GPU_CHANNEL,
        "{} commands of {} skipped at their encoding, the first refused by {} (stale {}, destroyed {}, not resident {}, at fault {}, blocked {})",
        skipped,
        what,
        first,
        stale,
        destroyed,
        resident,
        faulty,
        blocked
    );
}

#[cfg(test)]
pub(crate) mod tests {
    use std::sync::Arc;

    use super::*;
    use crate::backend::DeviceOptions;
    use crate::backend::objects::RegionOutcome;
    use crate::backend::submit::{BatchKind, NativeBatch, SubmitBackend};
    use crate::encode::owed_tests::give_back;
    use crate::encode::tests::{
        at_the_case_floor, buffer, copy_tape, images, kept_copy_word, lend_all, lend_ranked,
        ranked_tape, refused_images, tape_on, words,
    };
    use crate::encode::{ImageTape, ImageTapes};
    use crate::model::handles::BufferId;
    use crate::retire::tests::{device, reference};
    use crate::tape::format::{BufferCopy, BufferRange, BufferRef};
    use crate::tape::recorder::{CommandTape, PassHeader, PassRegion};
    use crate::test_images::TestImages;

    /// A device of the default options and the graph of its images on two workers.
    fn opened() -> (Arc<GpuDevice>, TestImages) {
        let device = Arc::new(device(&DeviceOptions::default()));
        let images = images(&device, 2, true);
        (device, images)
    }

    /// Runs one image of `count` ranked tapes of the main queue on the region `region`, the
    /// tapes taken back after it.
    fn run_image(
        device: &GpuDevice,
        images: &mut TestImages,
        region: u32,
        count: u32,
        (last, each): (BufferId, BufferId),
    ) {
        assert_eq!(device.claim_image_cases(region), Ok(()));
        lend_ranked(device, count, last, each);
        images.run();
        assert!(device.take_back_image_tapes().is_some());
    }

    /// Claims the cases of the image 1 on `device`, whose realization gives no reserve: the claim
    /// is refused (`PoolExhausted` of the spare reserve), the image skipped, and the region of the
    /// image refused not written.
    #[track_caller]
    fn assert_image_claim_refused(device: &GpuDevice) {
        assert_eq!(
            device.claim_image_cases(1),
            Err(GpuError::PoolExhausted {
                reservoir: "spare",
                size: 0,
            })
        );
        assert_eq!(device.background.skipped_images.load(Ordering::Relaxed), 1);
        assert_eq!(device.image.region.load(Ordering::Relaxed), 0);
    }

    /// The main native queue of `device`.
    fn main_of(device: &GpuDevice) -> NativeQueue {
        device.queues().native(QueueRole::Main)
    }

    /// The value the submission of the case `region` of the main queue signals; panics when it
    /// is not submitted.
    fn submitted_value(device: &GpuDevice, region: u32) -> u64 {
        match device.image_case_word(main_of(device), region) {
            Some(word) if word != PENDING && word != REFUSED => word,
            other => panic!("the case {region} is not submitted: {other:?}"),
        }
    }

    #[test]
    fn an_image_finding_the_token_held_waits_for_nothing() {
        let (device, mut images) = opened();
        let main = main_of(&device);
        let buffers = (buffer(&device, 1), buffer(&device, 2));
        assert_eq!(device.begin_upload_region(1), Ok(RegionOutcome::Opened));
        // The card never reaches what is submitted before the test says so.
        reference(&device).hold_queue(main, true);
        reference(&device).hold_token(main, true);
        run_image(&device, &mut images, 1, 2, buffers);
        assert_eq!(device.image_case_word(main, 1), Some(PENDING), "deposited");
        assert_eq!(words(&device, buffers.1), [0, 0], "nothing submitted yet");
        assert_eq!(refused_images(&device), 0, "the image is not thrown");
        // The token given back, the service point drains.
        reference(&device).hold_token(main, false);
        device.drain_every_queue();
        let value = submitted_value(&device, 1);
        assert_eq!(words(&device, buffers.1), [1, 2]);
        // The region is sealed at the value of its image: it opens again once reached.
        assert_eq!(device.begin_upload_region(1), Ok(RegionOutcome::NotYet));
        reference(&device).simulate_progress(main, value);
        assert_eq!(device.begin_upload_region(1), Ok(RegionOutcome::Opened));
    }

    #[test]
    fn idle_scene_submits_nothing() {
        let (device, mut images) = opened();
        let realization = reference(&device);
        let queues = device.queues();
        // Each native queue once: roles folded onto one queue name it once.
        let mut natives: Vec<NativeQueue> = QueueRole::ALL
            .iter()
            .map(|role| queues.native(*role))
            .collect();
        natives.sort_by_key(|queue| queue.0);
        natives.dedup();
        // The value the next submission would signal on each native queue, one past the last.
        let before: Vec<u64> = natives
            .iter()
            .map(|queue| realization.simulate_submission(*queue))
            .collect();
        let armed: Vec<u64> = natives
            .iter()
            .map(|queue| device.last_submitted(*queue))
            .collect();
        // Images in which nothing changes: no tape lent, then an empty list of tapes lent.
        for region in 0..2 {
            assert_eq!(device.claim_image_cases(region), Ok(()));
            if region == 1 {
                assert!(device.lend_image_tapes(device.new_image_tapes()).is_ok());
            }
            images.run();
            let _ = device.take_back_image_tapes();
        }
        assert_eq!(refused_images(&device), 0);
        // No native call on any queue: the next value follows the one taken before.
        for (queue, value) in natives.iter().zip(&before) {
            assert_eq!(
                realization.simulate_submission(*queue),
                value + 1,
                "nothing submitted on queue {}",
                queue.0
            );
        }
        // Nothing armed on the watcher: it is never woken.
        let after: Vec<u64> = natives
            .iter()
            .map(|queue| device.last_submitted(*queue))
            .collect();
        assert_eq!(after, armed);
    }

    #[test]
    fn a_claim_asks_no_more_than_the_case_bound() {
        let options = at_the_case_floor(DeviceOptions::default(), 3);
        let device = device(&options);
        let bound = device.image.case_bound;
        // The bound `gpu.status` says, that of the options.
        let status = crate::commands::status::encode_status_of(&device);
        assert_eq!(status.case_bound, bound);
        assert_eq!(
            options.image_case_bound().map(core::num::NonZeroU32::get),
            Ok(bound)
        );
        assert_eq!(status.image_cases, 3);
        // A plan that wanted more parts than B: the claim asks B, no more.
        device.image.last_parts.store(bound + 5, Ordering::Relaxed);
        assert_eq!(device.claim_image_cases(0), Ok(()));
        assert_eq!(reference(&device).parts_asked(), bound);
        assert_eq!(device.image.reserved_parts.load(Ordering::Relaxed), bound);
    }

    #[test]
    fn a_reservation_of_no_part_skips_the_image() {
        let device = device(&DeviceOptions::default());
        // The realization takes no part: the image is skipped as for a refusal, never
        // planned on a part without its reserve.
        reference(&device).reserve_at_most(0);
        assert_image_claim_refused(&device);
    }

    #[test]
    fn a_refused_reservation_skips_the_image_before_its_recording() {
        let device = device(&DeviceOptions::default());
        assert_eq!(device.claim_image_cases(0), Ok(()));
        // The realization finds no free reserve to exchange for a busy one.
        reference(&device).reserve_at_most(crate::reference::ReferenceDevice::RESERVE_REFUSED);
        assert_image_claim_refused(&device);
        // Nothing was lent nor recorded.
        assert!(device.take_back_image_tapes().is_none());
        // Reserves free again: the next image is claimed.
        reference(&device).reserve_at_most(crate::reference::ReferenceDevice::RESERVE_ALL);
        assert_eq!(device.claim_image_cases(1), Ok(()));
        assert_eq!(device.image.region.load(Ordering::Relaxed), 1);
        assert_eq!(device.background.skipped_images.load(Ordering::Relaxed), 1);
    }

    #[test]
    fn an_image_deposit_always_finds_its_case() {
        let options = DeviceOptions::default();
        let cases = options.objects.flight.images_in_flight_capacity;
        let (device, mut images) = opened();
        let main = main_of(&device);
        let (last, each) = (buffer(&device, 1), buffer(&device, 1));
        reference(&device).hold_queue(main, true);
        reference(&device).hold_token(main, true);
        // One image per case, the rhythm of the images in flight held by the test.
        for region in 0..cases {
            run_image(&device, &mut images, region, 1, (last, each));
            assert_eq!(device.image_case_word(main, region), Some(PENDING));
        }
        assert_eq!(refused_images(&device), 0, "each image found its case");
        reference(&device).hold_token(main, false);
        device.drain_every_queue();
        let values: Vec<u64> = (0..cases)
            .map(|region| submitted_value(&device, region))
            .collect();
        assert!(values.is_sorted(), "they left in their order: {values:?}");
        // The value of the image 0 reached: the image `cases` deposits into the case 0.
        reference(&device).simulate_progress(main, values[0]);
        reference(&device).hold_token(main, true);
        run_image(&device, &mut images, 0, 1, (last, each));
        assert_eq!(device.image_case_word(main, 0), Some(PENDING));
        assert_eq!(device.background.skipped_images.load(Ordering::Relaxed), 0);
        // The case 0 still taken: the image is refused before anything is recorded.
        assert_eq!(
            device.claim_image_cases(0),
            Err(GpuError::PoolExhausted {
                reservoir: "image_case",
                size: cases,
            })
        );
        assert_eq!(device.background.skipped_images.load(Ordering::Relaxed), 1);
        assert_eq!(refused_images(&device), 0);
        reference(&device).hold_token(main, false);
        device.drain_every_queue();
        assert!(submitted_value(&device, 0) > values[cases as usize - 1]);
    }

    /// A tape of the main queue that copies the two words of `from` into `to`.
    fn copy_words_tape(device: &GpuDevice, from: BufferId, to: BufferId) -> CommandTape {
        tape_on(device, QueueRole::Main, 1, |pass| {
            pass.copy_buffer(&BufferCopy {
                from: BufferRange {
                    buffer: BufferRef::Buffer(from),
                    offset: 0,
                    bytes: 8,
                },
                to,
                to_offset: 0,
            });
        })
    }

    /// A case of the reference that holds a live batch is given to no other: images deposited
    /// with the token held keep their batches in their cases (those of the part 0). After each
    /// image deposited, a batch and a copy of it naming its case are submitted in one list, so
    /// that its case is given back twice; then the free cases left in the part 0 are all taken:
    /// as many as the images deposited leave, each a case of its own, none held, and the part
    /// full after them (`gpu.table_full`); batches of the main queue take and give back the
    /// cases of every other part meanwhile. The token given back, each image deposited runs its
    /// own words, in their order. Fault seen failing: a case given back to its stack whether a
    /// batch held it or not.
    #[test]
    fn busy_pool_is_never_reset() {
        let options = DeviceOptions::default();
        let cases = options.objects.flight.images_in_flight_capacity;
        let parts = options
            .image_case_bound()
            .unwrap_or_else(|error| panic!("the bound of the cases of image: {error}"))
            .get();
        assert!(parts > 1, "a part besides the one of the images");
        let rounds = cases.saturating_mul(parts - 1);
        let (device, mut images) = opened();
        let main = main_of(&device);
        let (last, each) = (buffer(&device, 1), buffer(&device, u64::from(cases)));
        let (source, passing) = (buffer(&device, 2), buffer(&device, 2));
        reference(&device).hold_queue(main, true);
        reference(&device).hold_token(main, true);
        let transit = copy_words_tape(&device, source, passing);
        for region in 0..cases {
            assert_eq!(device.claim_image_cases(region), Ok(()));
            let tape = ranked_tape(&device, QueueRole::Main, region, last, each);
            lend_all(&device, vec![tape]);
            images.run();
            assert!(device.take_back_image_tapes().is_some());
            assert_eq!(device.image_case_word(main, region), Some(PENDING));
            let in_part = |batch: &mut NativeBatch, part| {
                reference(&device)
                    .encode(&[], &device.handles(), part, HeadCuts::NONE, batch)
                    .refused
            };
            let held = region + 1;
            // While the part 0 has a free case, that case given back twice: a batch and a copy
            // naming its case, in one submission of the realization, its token lent for it
            // alone; the images stay deposited, as no call of the layer rereads.
            if held < cases {
                let mut batch = NativeBatch::empty(BatchKind::Image, main);
                assert_eq!(in_part(&mut batch, 0), None);
                let (case, generation, owner) = batch
                    .named()
                    .unwrap_or_else(|| panic!("a batch names its case"));
                let mut copy = NativeBatch::empty(BatchKind::Image, main);
                assert_eq!(copy.fill(case, generation, owner), Ok(()));
                let mut twice = BatchList::with_capacity(2);
                assert!(twice.push(batch).is_ok() && twice.push(copy).is_ok());
                reference(&device).hold_token(main, false);
                let sent = reference(&device).submit(main, &mut twice, &[]);
                reference(&device).hold_token(main, true);
                assert!(sent.is_ok(), "{sent:?}");
            }
            // The free cases of the part 0: as many as the images deposited leave, each its own.
            let mut probes = BatchList::with_capacity(widen(cases));
            let mut taken = Vec::new();
            for _ in held..cases {
                let mut probe = NativeBatch::empty(BatchKind::Image, main);
                assert_eq!(in_part(&mut probe, 0), None, "a free case of the part 0");
                taken.extend(probe.named().map(|(case, ..)| case));
                assert!(probes.push(probe).is_ok());
            }
            taken.sort_unstable();
            taken.dedup();
            assert_eq!(taken.len(), widen(cases - held), "each free case once");
            assert_eq!(
                reference(&device).image_cases_taken(main),
                widen(cases),
                "the cases held by the images are none of them"
            );
            let mut full = NativeBatch::empty(BatchKind::Image, main);
            assert!(
                matches!(in_part(&mut full, 0), Some(GpuError::TableFull { .. })),
                "the part 0 full"
            );
            assert_eq!(reference(&device).discard(&mut probes), Ok(()));
            // Batches of the main queue take and give back every case of the other parts
            // meanwhile.
            for round in 0..rounds {
                let mut batch = NativeBatch::empty(BatchKind::Image, main);
                let report = reference(&device).encode(
                    &[&transit],
                    &device.handles(),
                    1 + round % (parts - 1),
                    HeadCuts::NONE,
                    &mut batch,
                );
                assert_eq!(report.refused, None);
                let mut list = BatchList::with_capacity(1);
                assert!(list.push(batch).is_ok());
                assert_eq!(reference(&device).discard(&mut list), Ok(()));
            }
        }
        reference(&device).hold_token(main, false);
        device.drain_every_queue();
        let ranks: Vec<u32> = (1..=cases).collect();
        assert_eq!(words(&device, each), ranks, "each image ran its own words");
        assert_eq!(words(&device, last), [cases], "in their order");
        assert_eq!(
            words(&device, passing),
            [0, 0],
            "no batch passing through ran"
        );
    }

    #[test]
    fn a_present_never_passes_a_deposited_image() {
        let (device, mut images) = opened();
        let main = main_of(&device);
        let (last, each, copied) = (buffer(&device, 1), buffer(&device, 2), buffer(&device, 2));
        reference(&device).hold_token(main, true);
        run_image(&device, &mut images, 0, 2, (last, each));
        // The token given back by a call that does not reread: the image stays deposited.
        reference(&device).hold_token(main, false);
        assert_eq!(device.image_case_word(main, 0), Some(PENDING));
        // A submission of the layer that takes the token itself, as the present does.
        assert_eq!(device.drain_before_own(main), Ok(()));
        let tape = copy_words_tape(&device, each, copied);
        let mut batch = NativeBatch::empty(BatchKind::Image, main);
        let report =
            device
                .backend_ref()
                .encode(&[&tape], &device.handles(), 0, HeadCuts::NONE, &mut batch);
        assert_eq!(report.refused, None);
        let mut list = BatchList::with_capacity(1);
        assert!(list.push(batch).is_ok());
        let own = device.backend_ref().submit(main, &mut list, &[]);
        device.reread_after_token(main);
        let image = submitted_value(&device, 0);
        assert!(own.is_ok_and(|own| own > image), "it went behind the image");
        assert_eq!(words(&device, copied), [1, 2], "its copy read the image");
    }

    #[test]
    fn the_status_says_the_skipped_commands() {
        use crate::commands::status::encode_status_of;
        use crate::memory::kinds::DeviceObject;

        let (device, mut images) = opened();
        let (last, each) = (buffer(&device, 1), buffer(&device, 2));
        assert_eq!(device.claim_image_cases(0), Ok(()));
        lend_ranked(&device, 2, last, each);
        // Destroyed after the recording: its two fills are skipped at the encoding.
        assert_eq!(device.destroy(DeviceObject::Buffer(each)), Ok(()));
        images.run();
        assert!(device.take_back_image_tapes().is_some());
        assert_eq!(words(&device, last), [2], "the other commands ran");
        let skipped = encode_status_of(&device).skipped;
        assert_eq!(skipped.use_after_destroy, 2);
        assert_eq!(
            (skipped.stale_handle, skipped.faulty, skipped.path_blocked),
            (0, 0, 0)
        );
    }

    #[test]
    fn a_block_never_spans_two_queues() {
        let (device, mut images) = opened();
        let queues = device.queues();
        let (main, copy) = (
            queues.native(QueueRole::Main),
            queues.native(QueueRole::Copy),
        );
        assert_ne!(
            main, copy,
            "the reference serves the copies on a queue of their own"
        );
        let (main_last, copy_last, each) =
            (buffer(&device, 1), buffer(&device, 1), buffer(&device, 10));
        // Ten tapes, the queue changing at each, more times than the two workers; the copy
        // queue first, so that a tape of the main queue encoded in a batch of the copy queue,
        // which runs after the main one, would leave its rank in `main_last`.
        let tapes = (0..10)
            .map(|rank| {
                let (role, last) = if rank % 2 == 0 {
                    (QueueRole::Copy, copy_last)
                } else {
                    (QueueRole::Main, main_last)
                };
                ranked_tape(&device, role, rank, last, each)
            })
            .collect();
        lend_all(&device, tapes);
        assert_eq!(device.claim_image_cases(0), Ok(()));
        images.run();
        assert!(device.take_back_image_tapes().is_some());
        assert_eq!(refused_images(&device), 0, "no refusal of place");
        assert_eq!(words(&device, each), (1..=10).collect::<Vec<u32>>());
        assert_eq!(
            words(&device, main_last),
            [10],
            "the main queue in its order"
        );
        assert_eq!(
            words(&device, copy_last),
            [9],
            "the copy queue in its order"
        );
        // Each block holds the tapes of one queue; at most two blocks per queue.
        let blocks: Vec<NativeQueue> = device
            .image
            .blocks
            .read_in_order()
            .filter_map(|case| case.value().map(|block| block.queue()))
            .collect();
        let of = |queue: NativeQueue| blocks.iter().filter(|block| **block == queue).count();
        assert!(of(main) <= 2 && of(copy) <= 2, "{blocks:?}");
        // At most W' + Q − 1 blocks for the image.
        let (workers, natives) = (2, 2);
        assert!(blocks.len() < workers + natives, "{blocks:?}");
    }

    #[test]
    fn submission_without_allocation() {
        let device = Arc::new(device(&DeviceOptions::default()));
        let mut encoding = images(&device, 2, false);
        let main = main_of(&device);
        let (last, each) = (buffer(&device, 1), buffer(&device, 4));
        let mut region = 0;
        // Encodes one image of four tapes on the next region, its tapes made before.
        let mut encode = |device: &GpuDevice| {
            assert_eq!(device.claim_image_cases(region), Ok(()));
            region = (region + 1) % 2;
            lend_ranked(device, 4, last, each);
            encoding.run();
        };
        // The first images settle what is made once.
        for _ in 0..2 {
            encode(&device);
            device.submit_image(None);
            assert!(device.take_back_image_tapes().is_some());
        }
        encode(&device);
        // An image of the conductor: its mark noted with its submission, without allocation.
        let image = |number| NumberedImage {
            output: 3,
            generation: 1,
            number: t3dd_base::FrameIndex(number),
        };
        let counted =
            t3dd_base::test_support::allocations_of!(|| device.submit_image(Some(image(1))));
        assert_eq!(counted, 0, "the submission allocates nothing");
        assert_eq!(device.timing.marks().last(), Some(&(main, image(1))));
        assert!(device.take_back_image_tapes().is_some());
        // The token held: the deposit, then its drain, allocate nothing either; the deposit
        // carries its image, noted by the drain once it has its value.
        reference(&device).hold_token(main, true);
        encode(&device);
        let counted =
            t3dd_base::test_support::allocations_of!(|| device.submit_image(Some(image(2))));
        assert_eq!(counted, 0, "the deposit allocates nothing");
        assert_eq!(device.timing.marks().last(), Some(&(main, image(1))));
        assert!(device.take_back_image_tapes().is_some());
        reference(&device).hold_token(main, false);
        let counted = t3dd_base::test_support::allocations_of!(|| device.drain_every_queue());
        assert_eq!(counted, 0, "the drain allocates nothing");
        assert_eq!(device.timing.marks().last(), Some(&(main, image(2))));
        assert_eq!(words(&device, each), [1, 2, 3, 4]);
        assert_eq!(refused_images(&device), 0);
        // A kept form between two recorded tapes: resubmitted, closing a block.
        let scratch = buffer(&device, 1);
        let mut kept = Some(kept_copy_word(&device, last, scratch));
        for round in 0..3 {
            assert_eq!(device.claim_image_cases(region), Ok(()));
            region = (region + 1) % 2;
            let form = kept.take().unwrap_or_else(|| panic!("the kept tape"));
            lend_all(
                &device,
                vec![
                    ranked_tape(&device, QueueRole::Main, 0, last, each),
                    ImageTape::Kept(form),
                    ranked_tape(&device, QueueRole::Main, 1, last, each),
                ],
            );
            encoding.run();
            let counted = t3dd_base::test_support::allocations_of!(|| device.submit_image(None));
            if round > 0 {
                assert_eq!(counted, 0, "a form resubmitted allocates nothing");
            }
            let mut tapes = device
                .take_back_image_tapes()
                .unwrap_or_else(|| panic!("the tapes given back"));
            kept = Some(kept_of(&mut tapes));
        }
        assert_eq!(device.image.kept_reencoded(), 0, "resubmitted each time");
        assert_eq!(
            words(&device, scratch),
            [1],
            "the form ran after the first tape"
        );
        let counted = t3dd_base::test_support::allocations_of!(|| drop(kept.take()));
        assert_eq!(counted, 0, "a kept tape let go allocates nothing");
        assert_eq!(refused_images(&device), 0);
    }

    /// Lends `tapes` for the image of `region` on `device` and runs it.
    fn run_tapes(
        device: &GpuDevice,
        images: &mut TestImages,
        region: u32,
        tapes: Vec<ImageTape>,
    ) -> ImageTapes {
        assert_eq!(device.claim_image_cases(region), Ok(()));
        lend_all(device, tapes);
        images.run();
        device
            .take_back_image_tapes()
            .unwrap_or_else(|| panic!("the tapes given back"))
    }

    /// The kept tape among `tapes`.
    fn kept_of(tapes: &mut ImageTapes) -> crate::tape::kept::KeptTape {
        tapes
            .drain()
            .find_map(|tape| match tape {
                ImageTape::Kept(kept) => Some(kept),
                ImageTape::Recorded(_) => None,
            })
            .unwrap_or_else(|| panic!("the kept tape"))
    }

    #[test]
    fn a_held_token_deposits_its_forms() {
        use crate::memory::kinds::DeviceObject;

        let (device, mut images) = opened();
        let main = main_of(&device);
        let (x, y, scratch) = (buffer(&device, 1), buffer(&device, 1), buffer(&device, 1));
        run_image(&device, &mut images, 0, 1, (x, scratch));
        assert_eq!(words(&device, x), [1]);
        // The token held: the list deposited with its kept entry.
        let kept = kept_copy_word(&device, x, y);
        reference(&device).hold_token(main, true);
        let mut tapes = run_tapes(&device, &mut images, 1, vec![ImageTape::Kept(kept)]);
        assert_eq!(device.image_case_word(main, 1), Some(PENDING));
        assert_eq!(device.image.kept_reencoded(), 0, "resubmitted");
        // The object it names destroyed: the next plan finds the form stale, before the token
        // comes back; it stays in its cell.
        assert_eq!(device.destroy(DeviceObject::Buffer(x)), Ok(()));
        let kept = kept_of(&mut tapes);
        let mut tapes = run_tapes(&device, &mut images, 0, vec![ImageTape::Kept(kept)]);
        let kept = kept_of(&mut tapes);
        assert!(kept.form_guard().is_some(), "the form stays in its cell");
        // The tape let go: its chunks stay with the deposit.
        let free = device.tape_chunks().free;
        drop(kept);
        assert_eq!(device.tape_chunks().free, free, "nothing given back yet");
        // The token back: the deposit submitted, the form ran, then went into retreat.
        reference(&device).hold_token(main, false);
        device.drain_every_queue();
        assert_eq!(words(&device, y), [1], "the deposited form ran");
        assert_eq!(device.kept_forms_in_retreat(), 1, "the form in retreat");
        assert!(device.tape_chunks().free > free, "the chunks given back");
        assert_eq!(refused_images(&device), 0);
    }

    #[test]
    fn a_region_without_main_work_is_sealed() {
        let (device, mut images) = opened();
        let main = main_of(&device);
        let (last, each) = (buffer(&device, 1), buffer(&device, 1));
        reference(&device).hold_queue(main, true);
        assert_eq!(device.begin_upload_region(0), Ok(RegionOutcome::Opened));
        // The only tape on the copy queue: an empty submission on the main queue, after the
        // copy of the image, seals the region at its value.
        let before = device.last_submitted(main);
        let copy = ranked_tape(&device, QueueRole::Copy, 0, last, each);
        drop(run_tapes(&device, &mut images, 0, vec![copy]));
        assert_eq!(words(&device, each), [1]);
        let sealed = device.last_submitted(main);
        assert_eq!(sealed, before + 1, "one empty submission on the main queue");
        let copy = device.queues().native(QueueRole::Copy);
        assert_eq!(
            last_waits(&device, main),
            [NativeWait {
                queue: copy,
                value: device.last_submitted(copy),
            }],
            "the empty submission waits for the copy of the image"
        );
        assert_eq!(
            device.begin_upload_region(0),
            Ok(RegionOutcome::NotYet),
            "sealed until the main queue reaches it"
        );
        reference(&device).hold_queue(main, false);
        reference(&device).simulate_progress(main, sealed);
        assert_eq!(device.begin_upload_region(0), Ok(RegionOutcome::Opened));
        // An image without any tape: no native call, its region opens again.
        assert_eq!(device.begin_upload_region(1), Ok(RegionOutcome::Opened));
        drop(run_tapes(&device, &mut images, 1, Vec::new()));
        assert_eq!(device.last_submitted(main), sealed, "no native call");
        assert_eq!(device.begin_upload_region(1), Ok(RegionOutcome::Opened));
        assert_eq!(refused_images(&device), 0);
    }

    /// The waits of the last submission on `queue` of the reference `device`.
    fn last_waits(device: &GpuDevice, queue: NativeQueue) -> Vec<NativeWait> {
        let mut waits = [NativeWait { queue, value: 0 }; QueueRole::COUNT];
        let count = reference(device).last_waits(queue, &mut waits);
        waits.get(..count).unwrap_or(&[]).to_vec()
    }

    #[test]
    fn a_region_waits_for_a_list_deposited_on_another_queue() {
        let device = Arc::new(device(&DeviceOptions::default()));
        let mut encoding = images(&device, 2, false);
        let main = main_of(&device);
        let copy = device.queues().native(QueueRole::Copy);
        let target = buffer(&device, 1);
        reference(&device).hold_queue(main, true);
        assert_eq!(device.begin_upload_region(0), Ok(RegionOutcome::Opened));
        // The only tape of the image, on the copy queue, fills a buffer: a pass of an image off
        // the main queue never reads the region of the image.
        let header = PassHeader::on(1, QueueRole::Copy, PassRegion::image(0));
        let tape = copy_tape(&device, &header, |pass| {
            pass.fill_buffer(
                BufferRange {
                    buffer: BufferRef::Buffer(target),
                    offset: 0,
                    bytes: 4,
                },
                7,
            );
        });
        assert_eq!(device.claim_image_cases(0), Ok(()));
        lend_all(&device, vec![ImageTape::Recorded(tape)]);
        encoding.run();
        // The token of the copy queue held: its list deposited, and the empty submission of the
        // main queue deposited behind its case, nothing submitted there, the region not sealed.
        reference(&device).hold_token(copy, true);
        let before = device.last_submitted(main);
        let counted = t3dd_base::test_support::allocations_of!(|| device.submit_image(None));
        assert_eq!(counted, 0, "the deposits allocate nothing");
        assert!(device.take_back_image_tapes().is_some());
        assert_eq!(device.image_case_word(copy, 0), Some(PENDING));
        assert_eq!(device.image_case_word(main, 0), Some(PENDING));
        assert_eq!(
            device.last_submitted(main),
            before,
            "nothing on the main queue"
        );
        assert_eq!(
            device.begin_upload_region(0),
            Ok(RegionOutcome::Opened),
            "the region still open, not sealed"
        );
        assert_eq!(words(&device, target), [0]);
        // The token given back: the list of the copy submitted, then, by the same drainer,
        // without a service point nor an image, the empty submission after its value.
        let counted = t3dd_base::test_support::allocations_of!(|| give_back(&device, copy));
        assert_eq!(counted, 0, "the drains allocate nothing");
        assert_eq!(words(&device, target), [7]);
        let copied = match device.image_case_word(copy, 0) {
            Some(word) if word != PENDING && word != REFUSED => word,
            other => panic!("the copy submitted: {other:?}"),
        };
        let sealed = submitted_value(&device, 0);
        assert_eq!(sealed, before + 1, "one empty submission on the main queue");
        assert_eq!(
            last_waits(&device, main),
            [NativeWait {
                queue: copy,
                value: copied,
            }],
            "the empty submission waits for the copy deposited"
        );
        assert_eq!(
            device.begin_upload_region(0),
            Ok(RegionOutcome::NotYet),
            "sealed at the empty submission"
        );
        reference(&device).hold_queue(main, false);
        reference(&device).simulate_progress(main, sealed);
        assert_eq!(device.begin_upload_region(0), Ok(RegionOutcome::Opened));
        assert_eq!(refused_images(&device), 0);
    }

    #[test]
    fn an_image_never_passes_a_deposited_empty_submission() {
        let (device, mut images) = opened();
        let main = main_of(&device);
        let copy = device.queues().native(QueueRole::Copy);
        let (last, each) = (buffer(&device, 1), buffer(&device, 1));
        // An image of the copy queue alone, its token held: the empty submission of the main
        // queue deposited behind the case of the copy.
        reference(&device).hold_token(copy, true);
        let tape = ranked_tape(&device, QueueRole::Copy, 0, last, each);
        drop(run_tapes(&device, &mut images, 0, vec![tape]));
        assert_eq!(device.image_case_word(main, 0), Some(PENDING));
        // The next image, on the main queue, whose token is free: behind it, never before.
        run_image(&device, &mut images, 1, 1, (last, each));
        assert_eq!(
            device.image_case_word(main, 1),
            Some(PENDING),
            "deposited behind the empty submission"
        );
        give_back(&device, copy);
        let (first, second) = (submitted_value(&device, 0), submitted_value(&device, 1));
        assert!(first < second, "in their order: {first} then {second}");
        assert_eq!(refused_images(&device), 0);
    }

    #[test]
    fn a_deposited_image_leaves_when_the_token_is_given_back() {
        let (device, mut images) = opened();
        let main = main_of(&device);
        let (last, each) = (buffer(&device, 1), buffer(&device, 2));
        reference(&device).hold_queue(main, true);
        assert_eq!(device.begin_upload_region(0), Ok(RegionOutcome::Opened));
        // The token given back by a call of the layer, with no service point nor next node.
        reference(&device).hold_token(main, true);
        run_image(&device, &mut images, 0, 2, (last, each));
        assert_eq!(device.image_case_word(main, 0), Some(PENDING));
        give_back(&device, main);
        let value = submitted_value(&device, 0);
        assert_eq!(words(&device, each), [1, 2]);
        assert_eq!(
            device.begin_upload_region(0),
            Ok(RegionOutcome::NotYet),
            "the region of the image sealed"
        );
        reference(&device).simulate_progress(main, value);
        // The token comes back while the depositor stands between its refusal and the giving
        // back of its flag: it reads the mark and submits.
        if let Ok(mut hook) = device.background.after_refusal.try_borrow_mut() {
            *hook = Some(give_back);
        }
        reference(&device).hold_token(main, true);
        run_image(&device, &mut images, 1, 2, (last, each));
        let second = submitted_value(&device, 1);
        assert!(second > value);
        reference(&device).simulate_progress(main, second);
        // The token held and given back outside the layer: the lots of the image leave at the
        // call that says it, on a thread of a tool.
        if let Ok(mut hook) = device.background.after_refusal.try_borrow_mut() {
            *hook = None;
        }
        reference(&device).hold_token(main, true);
        run_image(&device, &mut images, 2, 2, (last, each));
        reference(&device).hold_token(main, false);
        assert_eq!(device.image_case_word(main, 2), Some(PENDING));
        assert_eq!(device.after_queue_call(QueueRole::Main), Ok(()));
        assert!(submitted_value(&device, 2) > second);
        assert_eq!(refused_images(&device), 0);
    }

    /// One service point of `device`, outside the module (`conformance::service_point`), on a
    /// device no module serves.
    pub(crate) fn service_point(device: &GpuDevice) {
        if let Err(error) = crate::conformance::service_point(device) {
            panic!("a service point outside the module: {error}");
        }
    }

    /// The background submission of `tapes` on the main queue, without waits nor lease.
    fn background(device: &GpuDevice, tapes: &[&CommandTape]) -> BackgroundSubmit {
        device
            .submit_background(QueueRole::Main, tapes, &[], None)
            .unwrap_or_else(|error| panic!("a background submission: {error}"))
    }

    /// A tape of the main queue that fills the two words of `to` with `value`.
    fn fill_tape(device: &GpuDevice, to: BufferId, value: u32) -> CommandTape {
        fill_tape_on(device, QueueRole::Main, to, value)
    }

    /// A tape of the queue of `role` that fills the two words of `to` with `value`.
    fn fill_tape_on(device: &GpuDevice, role: QueueRole, to: BufferId, value: u32) -> CommandTape {
        tape_on(device, role, 1, |pass| {
            pass.fill_buffer(
                BufferRange {
                    buffer: BufferRef::Buffer(to),
                    offset: 0,
                    bytes: 8,
                },
                value,
            );
        })
    }

    /// A tape of the main queue in `region` that uploads the word `value` and copies it into
    /// the first word of `to`.
    fn upload_tape(
        device: &GpuDevice,
        region: PassRegion,
        value: u32,
        to: BufferId,
    ) -> CommandTape {
        let header = PassHeader::main(1, region);
        copy_tape(device, &header, |pass| {
            let sent = pass
                .upload(4, &mut |bytes| {
                    assert!(bytes.write(0, &value.to_le_bytes()).is_ok());
                })
                .unwrap_or_else(|error| panic!("an upload: {error}"));
            pass.copy_buffer(&BufferCopy {
                from: sent,
                to,
                to_offset: 0,
            });
        })
    }

    /// The lease of the background region of `device`, opened by a service point.
    fn lease(device: &GpuDevice) -> BackgroundRegion<'_> {
        device
            .begin_background_region()
            .unwrap_or_else(|error| panic!("a lease: {error}"))
    }

    /// What the ticket of a queued submission says.
    fn state_of(device: &GpuDevice, submit: BackgroundSubmit) -> Result<BackgroundState, GpuError> {
        match submit {
            BackgroundSubmit::Queued(ticket) => device.background_state(ticket),
            BackgroundSubmit::Submitted(point) => panic!("submitted at once at {point:?}"),
        }
    }

    /// A panic of the submission of a deposit refuses the deposit, gives its case and its queue back,
    /// then goes on to the drainer: the deposits after it leave, in their order, and so does the next
    /// image. Fault seen failing: the flag of the drain held for good by the panic, the case still
    /// deposited: every image after refused before its recording, blamed on nobody.
    #[test]
    fn a_panic_of_a_deposit_gives_its_queue_back() {
        use crate::image_gate::CardStep;

        let (device, mut images) = opened();
        let main = main_of(&device);
        let (each, last, to) = (buffer(&device, 1), buffer(&device, 2), buffer(&device, 2));
        let panicking_drain = || {
            device.panic_for_tests(CardStep::Submit, 1);
            let drain = core::panic::AssertUnwindSafe(|| device.drain_every_queue());
            assert!(std::panic::catch_unwind(drain).is_err(), "it goes on");
        };
        reference(&device).hold_token(main, true);
        run_image(&device, &mut images, 1, 2, (each, last));
        let lost = background(&device, &[&fill_tape(&device, to, 3)]);
        let after = background(&device, &[&fill_tape(&device, to, 4)]);
        assert_eq!(device.background_pending(QueueRole::Main), 3);
        reference(&device).hold_token(main, false);
        panicking_drain();
        assert_eq!(device.image_case_word(main, 1), Some(REFUSED), "the image");
        panicking_drain();
        assert!(
            matches!(state_of(&device, lost), Ok(BackgroundState::Refused(_))),
            "the background submission"
        );
        assert_eq!(words(&device, last), [0, 0], "neither ran");
        device.drain_every_queue();
        assert!(matches!(
            state_of(&device, after),
            Ok(BackgroundState::Submitted(_))
        ));
        assert_eq!(words(&device, to), [4, 4]);
        assert_eq!(device.background_pending(QueueRole::Main), 0);
        run_image(&device, &mut images, 1, 2, (each, last));
        assert_eq!(words(&device, last), [1, 2], "the next image of its case");
    }

    /// The region of an image whose submission panicked once the native call took its list is written
    /// again only when the card is done with it: by the node, then by the drainer of a deposit. Its
    /// value was never read: a submission of nothing, made after it, proves its end; refused, the
    /// region waits. Fault seen failing: the region given back at its seal before, open while the card
    /// reads it.
    #[test]
    fn a_region_the_card_may_read_waits_for_the_proof_of_its_end() {
        use crate::image_gate::CardStep;

        let (device, mut images) = opened();
        let main = main_of(&device);
        let buffers = (buffer(&device, 1), buffer(&device, 2));
        for deposited in [false, true] {
            assert_eq!(device.begin_upload_region(1), Ok(RegionOutcome::Opened));
            assert_eq!(device.claim_image_cases(1), Ok(()));
            lend_ranked(&device, 2, buffers.0, buffers.1);
            // The card never reaches what is submitted before the test says so.
            reference(&device).hold_queue(main, true);
            if deposited {
                reference(&device).hold_token(main, true);
                images.run();
                reference(&device).hold_token(main, false);
                device.panic_for_tests(CardStep::Submitted, 1);
                let drain = core::panic::AssertUnwindSafe(|| device.drain_every_queue());
                assert!(std::panic::catch_unwind(drain).is_err(), "it goes on");
            } else {
                // Its node stops the panic, and gives back what the image held.
                device.panic_for_tests(CardStep::Submitted, 1);
                images.run();
            }
            assert_eq!(device.panics_left_for_tests(CardStep::Submitted), 0);
            assert!(device.take_back_image_tapes().is_some());
            assert_eq!(words(&device, buffers.1), [1, 2], "the card took it");
            let opens = |outcome| assert_eq!(device.begin_upload_region(1), Ok(outcome));
            reference(&device).hold_token(main, true);
            opens(RegionOutcome::NotYet);
            assert_eq!(device.upload_ring().switched(), 0, "the ring waits too");
            reference(&device).hold_token(main, false);
            opens(RegionOutcome::NotYet);
            let proof = device.last_submitted(main);
            reference(&device).simulate_progress(main, proof - 1);
            opens(RegionOutcome::NotYet);
            reference(&device).simulate_progress(main, proof);
            opens(RegionOutcome::Opened);
            reference(&device).hold_queue(main, false);
            // The next image of the region runs.
            run_image(&device, &mut images, 1, 2, buffers);
            assert_eq!(refused_images(&device), u64::from(deposited));
        }
    }

    /// The case of a sampler whose last use leaves after an image lost by a panic, the card holding
    /// its list at a value no one read, is given back only once the card is past that list. Fault
    /// to be seen: the case given back at the service point, without the proof of the realization.
    #[test]
    fn a_sampler_outlives_an_image_the_panic_of_its_submission_lost() {
        use crate::binding::SamplerDesc;
        use crate::image_gate::CardStep;
        use crate::memory::kinds::DeviceObject;

        let (device, mut images) = opened();
        let main = main_of(&device);
        let buffers = (buffer(&device, 1), buffer(&device, 2));
        let asked = || {
            device
                .create_sampler(&SamplerDesc::default())
                .unwrap_or_else(|error| panic!("a sampler: {error}"))
        };
        let sampler = asked();
        assert_eq!(asked(), sampler);
        assert_eq!(device.begin_upload_region(1), Ok(RegionOutcome::Opened));
        assert_eq!(device.claim_image_cases(1), Ok(()));
        lend_ranked(&device, 2, buffers.0, buffers.1);
        reference(&device).hold_queue(main, true);
        device.panic_for_tests(CardStep::Submitted, 1);
        images.run();
        assert_eq!(device.panics_left_for_tests(CardStep::Submitted), 0);
        assert!(device.take_back_image_tapes().is_some());
        for _ in 0..2 {
            assert_eq!(device.destroy(DeviceObject::Sampler(sampler)), Ok(()));
        }
        let held_at = |value| {
            reference(&device).simulate_progress(main, value);
            for _ in 0..3 {
                let _ = device.serve_objects();
            }
            device.objects.samplers.held_count()
        };
        // The last value read is the one before the list lost.
        let read = device.last_submitted(main);
        assert_eq!(held_at(read), 1, "the card may still read the case");
        // The submission of nothing that proves the end of the list, made after it.
        assert_eq!(device.begin_upload_region(1), Ok(RegionOutcome::NotYet));
        let proof = device.last_submitted(main);
        assert!(proof > read + 1, "the list lost has its value");
        assert_eq!(held_at(proof), 0);
    }

    /// A region put in doubt by a deposit while its image still sends its other lists is proved only
    /// after the last of them. Fault seen failing: the proof submitted between two lists, the region
    /// open again while the card reads it for the second.
    #[test]
    fn a_region_whose_image_still_leaves_is_not_proved() {
        let (device, _images) = opened();
        let main = main_of(&device);
        assert_eq!(device.begin_upload_region(1), Ok(RegionOutcome::Opened));
        assert_eq!(device.claim_image_cases(1), Ok(()));
        let leaves = RegionThatLeaves::new(&device, 1);
        device.upload_ring().doubt(1);
        let before = device.last_submitted(main);
        assert_eq!(device.begin_upload_region(1), Ok(RegionOutcome::NotYet));
        assert_eq!(device.last_submitted(main), before, "nothing proves it yet");
        drop(leaves);
        assert_eq!(device.begin_upload_region(1), Ok(RegionOutcome::Opened));
        assert!(device.last_submitted(main) > before, "proved");
    }

    /// Another queue that follows the main one in the image never reads the region: what the main
    /// queue sends goes to it by a buffer of the card, its tape refused when it names the ring
    /// (`an_image_pass_off_the_main_queue_reads_no_region`). The region opens again once the card
    /// ended the list of the main queue, the other still running. Fault to be seen: a wait for the
    /// lists of every queue, which would hold the ring back for a reading no one does.
    #[test]
    fn a_region_waits_for_no_queue_that_cannot_read_it() {
        let (device, mut images) = opened();
        let (main, copy) = (main_of(&device), device.queues().native(QueueRole::Copy));
        assert_ne!(main, copy, "a queue of its own");
        let (sent, read) = (buffer(&device, 1), buffer(&device, 1));
        assert_eq!(device.begin_upload_region(0), Ok(RegionOutcome::Opened));
        let upload = upload_tape(&device, PassRegion::image(0), 7, sent);
        reference(&device).hold_queue(copy, true);
        crate::encode::tests::run_waiting(
            &device,
            &mut images,
            vec![
                ImageTape::Recorded(upload),
                crate::encode::tests::copy_on(&device, QueueRole::Copy, sent, read),
            ],
            &[(QueueRole::Copy, QueueRole::Main)],
        );
        assert_eq!(refused_images(&device), 0);
        assert_eq!(words(&device, read), [7], "by the buffer of the card");
        assert!(device.completed(QueueRole::Copy) < device.last_submitted(copy));
        assert_eq!(device.begin_upload_region(0), Ok(RegionOutcome::Opened));
    }

    #[test]
    fn a_background_submission_gives_its_point() {
        use crate::memory::kinds::DeviceObject;

        let (device, _images) = opened();
        let (from, to) = (buffer(&device, 2), buffer(&device, 2));
        let (fill, copy) = (
            fill_tape(&device, from, 3),
            copy_words_tape(&device, from, to),
        );
        let BackgroundSubmit::Submitted(point) = background(&device, &[&fill, &copy]) else {
            panic!("the batch leaves during its own drain");
        };
        assert_eq!(point.role, QueueRole::Main);
        assert_eq!(point.value, device.last_submitted(main_of(&device)));
        assert!(device.completed(QueueRole::Main) >= point.value, "reached");
        assert_eq!(words(&device, to), [3, 3]);
        // A buffer its tape names, destroyed after: given back within two service points.
        drop((fill, copy));
        let before = device.memory_report().buffers;
        assert_eq!(device.destroy(DeviceObject::Buffer(to)), Ok(()));
        service_point(&device);
        service_point(&device);
        assert_eq!(device.memory_report().buffers, before - 1);
    }

    #[test]
    fn a_held_token_queues_without_waiting() {
        let (device, _images) = opened();
        let main = main_of(&device);
        let to = buffer(&device, 2);
        let fill = fill_tape(&device, to, 4);
        reference(&device).hold_token(main, true);
        let queued = background(&device, &[&fill]);
        assert_eq!(state_of(&device, queued), Ok(BackgroundState::Pending));
        assert_eq!(device.background_pending(QueueRole::Main), 1);
        assert_eq!(words(&device, to), [0, 0], "nothing submitted");
        // The token given back outside the layer: the next service point submits it.
        reference(&device).hold_token(main, false);
        service_point(&device);
        let Ok(BackgroundState::Submitted(point)) = state_of(&device, queued) else {
            panic!("submitted at the service point");
        };
        assert_eq!(point.value, device.last_submitted(main));
        assert_eq!(words(&device, to), [4, 4]);
        assert_eq!(device.background_pending(QueueRole::Main), 0);
    }

    #[test]
    fn background_submissions_keep_their_order() {
        let (device, _images) = opened();
        let main = main_of(&device);
        let (between, to) = (buffer(&device, 2), buffer(&device, 2));
        let (fill, copy) = (
            fill_tape(&device, between, 5),
            copy_words_tape(&device, between, to),
        );
        reference(&device).hold_token(main, true);
        let first = background(&device, &[&fill]);
        // The token given back without a reread: the next submission finds the first deposited.
        reference(&device).hold_token(main, false);
        let BackgroundSubmit::Submitted(second) = background(&device, &[&copy]) else {
            panic!("the second leaves during its own drain");
        };
        let Ok(BackgroundState::Submitted(first)) = state_of(&device, first) else {
            panic!("the first submitted by the same drain");
        };
        assert!(first.value < second.value, "{first:?} then {second:?}");
        assert_eq!(
            words(&device, to),
            [5, 5],
            "the copy reads what the fill wrote"
        );
    }

    #[test]
    fn the_image_node_drains_the_background_queue() {
        let (device, mut images) = opened();
        let main = main_of(&device);
        let (last, each) = (buffer(&device, 1), buffer(&device, 2));
        let to = buffer(&device, 2);
        let fill = fill_tape(&device, to, 6);
        reference(&device).hold_token(main, true);
        let queued = background(&device, &[&fill]);
        reference(&device).hold_token(main, false);
        // The next image submits the deposit before its own lists.
        run_image(&device, &mut images, 0, 1, (last, each));
        let Ok(BackgroundState::Submitted(point)) = state_of(&device, queued) else {
            panic!("submitted by the node of the image");
        };
        assert!(
            point.value < device.last_submitted(main),
            "before the image"
        );
        assert_eq!(words(&device, to), [6, 6]);
        assert_eq!(refused_images(&device), 0);
    }

    #[test]
    fn a_refused_background_batch_says_why() {
        let (device, _images) = opened();
        let to = buffer(&device, 2);
        let fill = fill_tape(&device, to, 7);
        reference(&device).refuse_next_submission(main_of(&device));
        let refused = background(&device, &[&fill]);
        assert_eq!(
            state_of(&device, refused),
            Ok(BackgroundState::Refused(codes::NATIVE_REFUSED))
        );
        assert_eq!(words(&device, to), [0, 0], "its batch discarded");
        assert_eq!(device.background_pending(QueueRole::Main), 0);
    }

    #[test]
    fn a_drain_that_empties_its_queue_serves_the_mark_of_resumption() {
        let (device, _images) = opened();
        let to = buffer(&device, 2);
        let fill = fill_tape(&device, to, 7);
        let main = main_of(&device);
        reference(&device).hold_token(main, true);
        let deposited = background(&device, &[&fill]);
        assert_eq!(state_of(&device, deposited), Ok(BackgroundState::Pending));
        reference(&device).hold_token(main, false);
        device.reread_after_token(main);
        assert_eq!(words(&device, to), [7, 7], "drained");
        let deposits = device
            .background
            .queue(main)
            .unwrap_or_else(|| panic!("its deposits"));
        assert!(
            !deposits.resume.load(Ordering::SeqCst),
            "the mark served by the drain that emptied the queue"
        );
    }

    /// An image on the region 0 of the upload ring that uploads `bytes` and copies them into
    /// `to`, refused at the submission of its main list.
    fn refused_image_uploading(
        device: &GpuDevice,
        images: &mut TestImages,
        bytes: u64,
        to: BufferId,
    ) {
        assert_eq!(device.begin_upload_region(0), Ok(RegionOutcome::Opened));
        let header = PassHeader::main(1, PassRegion::image(0));
        let tape = copy_tape(device, &header, |pass| {
            let asked = usize::try_from(bytes).unwrap_or(usize::MAX);
            let from = pass
                .upload(asked, &mut |_| {})
                .unwrap_or_else(|error| panic!("the turn of the region holds the upload: {error}"));
            pass.copy_buffer(&BufferCopy {
                from: BufferRange { bytes: 8, ..from },
                to,
                to_offset: 0,
            });
        });
        assert_eq!(device.claim_image_cases(0), Ok(()));
        lend_all(device, vec![ImageTape::Recorded(tape)]);
        reference(device).refuse_next_submission(main_of(device));
        images.run();
        assert!(device.take_back_image_tapes().is_some());
    }

    #[test]
    fn a_refused_image_seals_its_region() {
        let (device, mut images) = opened();
        let to = buffer(&device, 2);
        let third = device.upload_ring().region_bytes() / 3;
        // Ten images refused in a row, each taking a third of the region: each seals it at the
        // highest value submitted on the main queue, reached, and the next opens it at zero.
        for refused in 1..=10 {
            refused_image_uploading(&device, &mut images, third, to);
            assert_eq!(refused_images(&device), refused);
        }
        assert_eq!(
            words(&device, to),
            [0, 0],
            "no batch of a refused image ran"
        );
    }

    #[test]
    fn every_code_of_a_refusal_is_kept_in_one_word() {
        for code in codes::ALL {
            assert_eq!(code_of_rank(code_rank(**code)), **code);
        }
    }

    /// A background batch in flight on another queue than that of the images is held by no
    /// case of theirs: deposited on the copy queue under its token held, it waits while, image
    /// after image, every image case of that queue is taken at once and given back, as the
    /// pools of an image are reset, and an image runs on the main queue; the token given back,
    /// it runs its own words.
    #[test]
    fn background_batch_survives_frame_pool_reset() {
        let options = DeviceOptions::default();
        let images_in_flight = options.objects.flight.images_in_flight_capacity;
        let parts = options
            .image_case_bound()
            .unwrap_or_else(|error| panic!("the bound of the cases of image: {error}"))
            .get();
        let image_cases = images_in_flight.saturating_mul(parts);
        let (device, mut images) = opened();
        let copy = device.queues().native(QueueRole::Copy);
        assert_ne!(
            copy,
            main_of(&device),
            "the copies have a queue of their own"
        );
        let (last, each) = (buffer(&device, 1), buffer(&device, 2));
        let (to, passing) = (buffer(&device, 2), buffer(&device, 2));
        let fill = fill_tape_on(&device, QueueRole::Copy, to, 9);
        reference(&device).hold_token(copy, true);
        let queued = device
            .submit_background(QueueRole::Copy, &[&fill], &[], None)
            .unwrap_or_else(|error| panic!("a background submission: {error}"));
        assert_eq!(state_of(&device, queued), Ok(BackgroundState::Pending));
        let transit = fill_tape_on(&device, QueueRole::Copy, passing, 1);
        for region in 0..images_in_flight {
            let mut taken = BatchList::with_capacity(widen(image_cases));
            for case in 0..image_cases {
                let mut batch = NativeBatch::empty(BatchKind::Image, copy);
                // Each part takes its cases, one per image in flight.
                let report = reference(&device).encode(
                    &[&transit],
                    &device.handles(),
                    case / images_in_flight,
                    HeadCuts::NONE,
                    &mut batch,
                );
                assert_eq!(
                    report.refused, None,
                    "every image case of the copy queue is free"
                );
                assert!(taken.push(batch).is_ok());
            }
            assert_eq!(reference(&device).discard(&mut taken), Ok(()));
            run_image(&device, &mut images, region, 1, (last, each));
        }
        assert_eq!(state_of(&device, queued), Ok(BackgroundState::Pending));
        assert_eq!(words(&device, to), [0, 0], "still in flight");
        reference(&device).hold_token(copy, false);
        service_point(&device);
        let Ok(BackgroundState::Submitted(point)) = state_of(&device, queued) else {
            panic!("submitted at the service point");
        };
        assert_eq!(point.role, QueueRole::Copy);
        assert_eq!(words(&device, to), [9, 9], "it ran its own words");
        assert_eq!(
            words(&device, passing),
            [0, 0],
            "no image batch of the copy queue ran"
        );
    }

    #[test]
    fn a_background_tape_names_only_its_lease() {
        let (device, _images) = opened();
        let main = main_of(&device);
        let (from, to) = (buffer(&device, 2), buffer(&device, 2));
        let header = PassHeader::main(1, PassRegion::image(0));
        let tape = copy_tape(&device, &header, |pass| {
            pass.copy_buffer(&BufferCopy {
                from: BufferRange {
                    buffer: BufferRef::Buffer(from),
                    offset: 0,
                    bytes: 8,
                },
                to,
                to_offset: 0,
            });
        });
        let before = device.last_submitted(main);
        assert!(matches!(
            device.submit_background(QueueRole::Main, &[&tape], &[], None),
            Err(GpuError::UsageMismatch { .. })
        ));
        assert_eq!(device.last_submitted(main), before, "nothing encoded");
    }

    #[test]
    fn an_image_tape_naming_a_lease_is_skipped() {
        use crate::commands::status::encode_status_of;

        let (device, mut images) = opened();
        let to = buffer(&device, 1);
        service_point(&device);
        let leased = lease(&device);
        let tape = upload_tape(&device, leased.pass_region(), 7, to);
        let commands = u64::from(tape.commands());
        assert_eq!(device.claim_image_cases(0), Ok(()));
        lend_all(&device, vec![ImageTape::Recorded(tape)]);
        images.run();
        assert!(device.take_back_image_tapes().is_some());
        assert_eq!(words(&device, to), [0], "the tape skipped");
        assert_eq!(encode_status_of(&device).skipped.faulty, commands);
        assert_eq!(refused_images(&device), 0);
    }

    #[test]
    fn a_background_upload_reaches_the_reference() {
        use crate::handle_table::Resolved;
        use crate::memory::kinds::{TextureDesc, TextureFormat, TextureUsage};
        use crate::retire::tests::texture_desc;
        use crate::tape::format::{HandleKind, HandleWord};

        let (device, _images) = opened();
        service_point(&device);
        let mut leased = lease(&device);
        let texture = device
            .create_texture(
                &TextureDesc {
                    width: 3,
                    height: 2,
                    usage: TextureUsage::COPY_DESTINATION.with(TextureUsage::COPY_SOURCE),
                    ..texture_desc(1)
                },
                None,
            )
            .unwrap_or_else(|error| panic!("a texture: {error}"));
        // A pattern of 3 × 2 texels of four bytes, rows of twelve bytes.
        let pattern: Vec<u8> = (1..=24).collect();
        let header = PassHeader::main(1, leased.pass_region());
        let tape = copy_tape(&device, &header, |pass| {
            pass.upload_texels(&pattern, texture, [3, 2], TextureFormat::Rgba8Unorm)
                .unwrap_or_else(|error| panic!("an upload into the lease: {error}"));
        });
        let submitted = device.submit_background(QueueRole::Main, &[&tape], &[], Some(&mut leased));
        assert!(matches!(submitted, Ok(BackgroundSubmit::Submitted(_))));
        let word = HandleWord::of(HandleKind::Texture, texture.raw());
        let Resolved::Live(slot) = device.handles().resolve(word) else {
            panic!("a live texture");
        };
        let mut read = Vec::new();
        assert!(reference(&device).read_content(slot, &mut |bytes| read = bytes.to_vec()));
        assert_eq!(read, pattern, "its 24 bytes");
        // The lease is spent: a second submission with it is refused.
        assert!(matches!(
            device.submit_background(QueueRole::Main, &[], &[], Some(&mut leased)),
            Err(GpuError::UsageMismatch { .. })
        ));
    }

    #[test]
    fn a_background_region_opens_again_once_its_value_is_reached() {
        let (device, _images) = opened();
        let main = main_of(&device);
        let to = buffer(&device, 1);
        reference(&device).hold_queue(main, true);
        service_point(&device);
        let mut leased = lease(&device);
        let tape = upload_tape(&device, leased.pass_region(), 8, to);
        let submitted = device.submit_background(QueueRole::Main, &[&tape], &[], Some(&mut leased));
        let Ok(BackgroundSubmit::Submitted(point)) = submitted else {
            panic!("submitted: {submitted:?}");
        };
        drop(leased);
        // The value not reached: the region stays sealed.
        service_point(&device);
        assert!(matches!(
            device.begin_background_region(),
            Err(GpuError::UploadRegionBusy { regions: 1 })
        ));
        reference(&device).simulate_progress(main, point.value);
        service_point(&device);
        let again = lease(&device);
        let tape = upload_tape(&device, again.pass_region(), 9, to);
        assert_eq!(tape.commands(), 1, "the region opened again, from zero");
    }

    /// The device and the target of the second depositor of
    /// `a_background_deposit_is_never_left_behind`, and what its submissions gave.
    static SECOND: std::sync::Mutex<Option<(Arc<GpuDevice>, BufferId)>> =
        std::sync::Mutex::new(None);
    static SECOND_GAVE: std::sync::Mutex<Vec<BackgroundSubmit>> = std::sync::Mutex::new(Vec::new());
    /// Whether the next drain that empties its queue lets the second depositor deposit.
    static SECOND_ARMED: AtomicBool = AtomicBool::new(false);

    /// The hook of a drainer that emptied its queue, its flag still held: once armed, another
    /// thread deposits, finds the flag held and leaves.
    fn deposit_from_another_thread(_device: &GpuDevice, _queue: NativeQueue) {
        if !SECOND_ARMED.swap(false, Ordering::SeqCst) {
            return;
        }
        let second = SECOND.lock().ok().and_then(|held| held.clone());
        let Some((device, to)) = second else {
            return;
        };
        let gave = std::thread::spawn(move || {
            let tape = fill_tape(&device, to, 1);
            background(&device, &[&tape])
        })
        .join();
        if let (Ok(gave), Ok(mut all)) = (gave, SECOND_GAVE.lock()) {
            all.push(gave);
        }
    }

    #[test]
    fn a_background_deposit_is_never_left_behind() {
        let (device, _images) = opened();
        let (first, second) = (buffer(&device, 2), buffer(&device, 2));
        if let Ok(mut held) = SECOND.lock() {
            *held = Some((Arc::clone(&device), second));
        }
        if let Ok(mut hook) = device.background.after_drain.try_borrow_mut() {
            *hook = Some(deposit_from_another_thread);
        }
        let tape = fill_tape(&device, first, 2);
        for round in 0..64 {
            SECOND_ARMED.store(true, Ordering::SeqCst);
            assert!(matches!(
                background(&device, &[&tape]),
                BackgroundSubmit::Submitted(_)
            ));
            let gave = SECOND_GAVE
                .lock()
                .ok()
                .and_then(|mut all| all.pop())
                .unwrap_or_else(|| panic!("round {round}: the second depositor deposited"));
            // Deposited while the flag was held: it left at the reread of the drainer, with
            // no service point.
            let BackgroundSubmit::Queued(ticket) = gave else {
                panic!("round {round}: the second found the flag held");
            };
            assert!(
                matches!(
                    device.background_state(ticket),
                    Ok(BackgroundState::Submitted(_))
                ),
                "round {round}: the second left behind"
            );
        }
        assert_eq!(words(&device, second), [1, 1]);
        if let Ok(mut hook) = device.background.after_drain.try_borrow_mut() {
            *hook = None;
        }
        if let Ok(mut held) = SECOND.lock() {
            *held = None;
        }
    }

    #[test]
    fn a_background_deposit_allocates_nothing() {
        let (device, _images) = opened();
        let main = main_of(&device);
        let to = buffer(&device, 2);
        let tape = fill_tape(&device, to, 3);
        let options = DeviceOptions::default().tapes;
        let places = options.pools.max_per_queue;
        // At most the background reservoir deposited at once: each deposit holds a reserve.
        let round = options
            .background_reserves()
            .unwrap_or_else(|error| panic!("the background reservoir: {error}"))
            .get();
        // A hundred deposits under the held token, drained by rounds within the reservoir.
        let hundred = || {
            let mut deposited = 0;
            while deposited < 100 {
                reference(&device).hold_token(main, true);
                for _ in 0..round.min(100 - deposited) {
                    let queued = background(&device, &[&tape]);
                    assert!(matches!(queued, BackgroundSubmit::Queued(_)));
                    deposited += 1;
                }
                reference(&device).hold_token(main, false);
                device.drain_every_queue();
            }
        };
        // Primed: each case of the reference taken once, its lock made; the cases taken in turn,
        // as many hundreds as it takes to reach every one.
        for _ in 0..=places.div_ceil(100) {
            hundred();
        }
        let counted = t3dd_base::test_support::allocations_of!(hundred);
        assert_eq!(counted, 0, "a hundred deposits allocate nothing");
        assert_eq!(device.background_pending(QueueRole::Main), 0);
    }

    #[test]
    fn a_ring_switch_waits_for_its_leases() {
        use crate::commands::memory::memory_status_of;

        let (device, _images) = opened();
        let to = buffer(&device, 1);
        service_point(&device);
        let mut leased = lease(&device);
        // An image region that refused a slice for want of room, sealed: the ring would grow.
        assert_eq!(device.begin_upload_region(0), Ok(RegionOutcome::Opened));
        let past = device.upload_ring().region_bytes() + 1;
        assert!(matches!(
            device.take_upload_chunk(0, past, &mut |_| {}),
            Err(GpuError::UploadFull { .. })
        ));
        let sealed = TimelinePoint {
            role: QueueRole::Main,
            value: device.last_submitted(main_of(&device)),
        };
        assert_eq!(device.upload_ring().seal(0, sealed), Ok(()));
        // The lease alive: the ring does not change, counted, and the lease still uploads.
        let _ = device.serve_upload_ring(false);
        let ring = device.upload_ring();
        assert_eq!((ring.switched(), ring.switch_waiting()), (0, 1));
        assert_eq!(memory_status_of(&device, None).upload.switch_waiting, 1);
        let tape = upload_tape(&device, leased.pass_region(), 5, to);
        let submitted = device.submit_background(QueueRole::Main, &[&tape], &[], Some(&mut leased));
        assert!(matches!(submitted, Ok(BackgroundSubmit::Submitted(_))));
        assert_eq!(words(&device, to), [5]);
        // Its value reached: the next service point opens it again, then makes the new buffer; the
        // one after changes the ring, and the background region is ready in the new one.
        drop(leased);
        service_point(&device);
        assert_eq!(device.upload_ring().switched(), 0);
        service_point(&device);
        let ring = device.upload_ring();
        assert_eq!((ring.switched(), ring.switch_waiting()), (1, 1));
        assert_eq!(ring.background_ready(), 1);
    }

    #[test]
    fn the_lists_say_the_background_work() {
        use crate::commands::memory::{memory_status_of, queue_list_of};

        let (device, _images) = opened();
        let main = main_of(&device);
        let tape = fill_tape(&device, buffer(&device, 2), 1);
        reference(&device).hold_token(main, true);
        let _ = background(&device, &[&tape]);
        let lines = queue_list_of(&device).queues;
        let pending: Vec<u32> = lines.iter().map(|line| line.background_pending).collect();
        let main_line = lines
            .iter()
            .position(|line| line.role == QueueRole::Main.as_str())
            .unwrap_or_else(|| panic!("a line of the main queue"));
        assert_eq!(pending.get(main_line), Some(&1), "{pending:?}");
        reference(&device).hold_token(main, false);
        // Before the first service point, a lease is refused, counted; after, one is ready.
        assert!(device.begin_background_region().is_err());
        service_point(&device);
        let upload = memory_status_of(&device, None).upload;
        assert_eq!((upload.background_ready, upload.background_refused), (1, 1));
        let lines = queue_list_of(&device).queues;
        assert!(lines.iter().all(|line| line.background_pending == 0));
    }
}
