//! The upload ring of a device: one buffer the processor writes, marked so that the GPU never
//! writes it, cut in one region per image in flight (`gpu.upload.bytes_per_image`), then
//! `gpu.upload.background_regions` background regions of the same size, which this layer alone
//! opens, for the work outside an image. The
//! realization alone makes its memory writable, so it alone takes the slices and proves that
//! two of them never overlap, and that a region never opens again under a live slice. This
//! layer keeps what is common: the state of each region for its image, its seal (the value its
//! image was submitted at), the refusal of a rewrite after the submission
//! (`gpu.region_submitted`) and the count of the refusals. A region opens again only once the
//! GPU reached its seal; a full region refuses (`gpu.upload_full`), and counts what it refused.
//!
//! The ring opens small and changes only at the service point (§3.8): it grows there to twice its
//! size once an image took more than `gpu.upload.grow_permille` of its region, before anything is
//! refused, or to the size that would have held what a sealed region refused, at most the upper
//! bound of `gpu.upload.bytes_per_image`. It goes back to the size of that setting when
//! `gpu.memory.trim` asked it. A change takes two service points: at the first, the layer makes the
//! new buffer; at the next one, once it is resident, the layer writes its views, the realization
//! switches to it once no slice of the current ring lives, and the old buffer and its views are
//! retired by the realization, then given back at a service point once every queue passed them.
//! At most two buffers live at once. The current buffer and the size of a region are atomic words:
//! the table of handles reads the first, one load.
//!
//! **What a shader reads.** Each region has a view of its own in the resource table, never one view
//! of the whole ring, which may pass what a view names (`GpuLimits::buffer_view_bytes`) and what an
//! offset of 32 bits reaches: an [`UploadSpan`] is the case of the view of its region and the offset
//! in that region. Two sets of cases, one case per region each, are taken from the resource table at
//! the opening. The set in service changes with the buffer of the ring: the cases of the other set
//! are written only once the buffer that left and its views were given back, so that no case is ever
//! written while the card may read it.
//!
//! The caller never holds a slice: it gives the function that writes it, and the realization
//! lends the slice to that function for the time of the call. An upload takes its exact bytes,
//! at an offset the realization aligns on `GpuLimits::upload_align_bytes`; nothing is kept from
//! one upload to the next. What a slice pays here: one atomic load (and, for the first of an
//! image, one compare-exchange), one indirect call to the
//! realization, which calls the function once (a second indirect call); in the realization,
//! one compare-exchange for the count of the live slices, one for the position, one
//! subtraction at the end; never anything per byte, no message, no copy, no allocation, no
//! lock on the path of an image.

use core::num::NonZeroUsize;
use core::sync::atomic::{AtomicBool, AtomicU32, AtomicU64, AtomicUsize, Ordering};

use t3dd_base::HasErrorCode;
use t3dd_collections::BoundedQueue;
use t3dd_journal::journal;
use t3dd_math::integer::steps_multiple;

use crate::backend::DeviceBackend;
use crate::backend::objects::{
    CreateRequest, NativeQueue, NativeSlot, NativeWait, RegionOutcome, Released, ResourceDesc,
};
use crate::device::GpuDevice;
use crate::memory::kinds::{BufferDesc, BufferUsage, MemoryKind};
use crate::memory::upload_bytes::UploadBytes;
use crate::model::capability::{GpuLimits, step_of_limit};
use crate::model::error::GpuError;
use crate::model::handles::BindIndex;
use crate::module::GPU_CHANNEL;
use crate::queue::QueueRole;
use crate::queue::timeline::TimelinePoint;
use crate::retire::{ObjectSlots, ViewInfo, widen};
use crate::settings::memory::{
    ObjectSizes, PERMILLE, UPLOAD_BACKGROUND_HIGHEST, UPLOAD_BYTES_HIGHEST,
};
use crate::tape::recorder::PassRegion;
use crate::watch::image_thread;

/// Fixed (structure): a region not open yet, or never opened in the current buffer.
const IDLE: u8 = 0;
/// Fixed (structure): a region open to the recorders of its image, which took nothing from it yet:
/// a change of the ring may set it aside. What the header of a pass of an image expects.
pub(crate) const OPEN: u8 = 1;
/// Fixed (structure): a region whose image was submitted.
const SEALED: u8 = 2;
/// Fixed (structure): a background region the realization opened, in the queue of the ready
/// ones.
const READY: u8 = 3;
/// Fixed (structure): a background region a lease holds, until the submission that seals it.
pub(crate) const LEASED: u8 = 4;
/// Fixed (structure): a background region whose lease was given to a submission, deposited and
/// not submitted yet: no upload takes from it, no drop of the lease touches it; whoever submits
/// the deposit seals it.
const GIVEN: u8 = 5;
/// Fixed (structure): an image region open, which its image claimed, or from which it took a slice:
/// the ring does not change until its seal.
const TAKEN: u8 = 6;
/// Fixed (structure): an image region no image holds, open, sealed or never opened, set aside by the
/// service point for the time of the switch of the ring: no slice is taken from it, no seal touches
/// it, no image opens it. Its state before takes the place of the number of a lease, which an image
/// region never has.
const SET_ASIDE: u8 = 7;
/// Fixed (structure): a region whose submission panicked, or was refused once a part of its image
/// left: the card may read it, up to a value no one knows. It opens again, and the ring changes,
/// only once a later submission proved the end of the lost one (`GpuDevice::prove_doubtful_regions`).
const DOUBTFUL: u8 = 8;
/// Fixed (structure): an image region that one thread opens, the image that is about to be recorded
/// or the service point: no other touches it, and the ring does not change, until it is open or back
/// as it was.
const OPENING: u8 = 9;
/// Fixed (format): the bits of the state in the word of a region, its low byte; the number of
/// its last lease takes the 56 bits above.
const STATE_BITS: u32 = u8::BITS;

/// The word of a region in `state` under the lease `number`; 0 for a region never leased.
fn region_word(state: u8, number: u64) -> u64 {
    (number << STATE_BITS) | u64::from(state)
}

/// The state the word `word` of a region holds.
const fn state_of(word: u64) -> u8 {
    word.to_le_bytes()[0]
}

/// The number of the lease the word `word` of a region holds.
const fn number_of(word: u64) -> u64 {
    word >> STATE_BITS
}

/// The word `word` with its state changed to `state`, its number kept.
fn with_state(word: u64, state: u8) -> u64 {
    region_word(state, number_of(word))
}

/// A lease of a background region: its index, and its number, raised by each lease of the
/// region and never coming back in the life of the device; a lease spent names a number gone.
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
pub(crate) struct Lease {
    /// The index of the region in the ring.
    pub(crate) region: u32,
    /// The number of the lease.
    pub(crate) number: u64,
}

impl Lease {
    /// The lease the word `word` of the region `region` expects, when it expects one.
    pub(crate) fn of_word(region: u32, word: u64) -> Option<Self> {
        (state_of(word) == LEASED).then_some(Self {
            region,
            number: number_of(word),
        })
    }

    /// The word of its region while it is in `state` under this lease.
    fn word(self, state: u8) -> u64 {
        region_word(state, self.number)
    }
}

/// Fixed (structure): the queue of the seal of a region sealed on the main queue only, or never
/// sealed (at its value zero).
const ON_MAIN: u32 = u32::MAX;
/// Fixed (structure): the word of a buffer waiting for its return: none.
const NO_BUFFER: u64 = u64::MAX;
/// Fixed (structure): the state a pass without a region expects; no region is ever in it.
pub(crate) const NO_REGION: u8 = u8::MAX;
/// Fixed (structure): the index a pass of an image off the main queue names, outside every
/// ring, so that its upload is refused and says why.
pub(crate) const IMAGE_OFF_MAIN: u32 = u32::MAX - 1;

/// A slice taken from a region: where it lies in the ring's buffer, and exactly the bytes
/// asked.
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
pub struct UploadChunk {
    /// Its offset in the buffer of the ring.
    pub offset: u64,
    /// Its bytes: exactly those asked.
    pub bytes: u64,
}

/// Where a shader reads bytes of the upload ring: the case of the view of one region in the
/// resource table, and the offset of the bytes in that region, never in the ring. Valid for the
/// submission of the pass that took it, on its queue: a pass of another queue that is given it
/// reads a region that may be open again, and copies what it needs from a buffer of the card
/// instead.
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
pub struct UploadSpan {
    /// The case of the view of the region: what a shader indexes.
    pub index: BindIndex,
    /// The offset of the first byte in the region.
    pub offset: u32,
}

/// Fixed (format): the most bytes the offset of an [`UploadSpan`], of 32 bits, reaches.
const SPAN_REACH: u64 = u32::MAX as u64;

/// How a card bounds the size of a region of the upload ring, so that one view reads it whole and
/// each region starts where a view may: read from its limits, the one writing of that rule.
#[derive(Clone, Copy, Debug)]
pub(crate) struct RegionFit {
    /// The step of the size: a multiple of the step of the slices and of that of a view.
    step: u64,
    /// The most bytes of a region, a multiple of the step.
    most: u64,
    /// The most bytes a view names, as the card says it.
    view_bytes: u64,
}

impl RegionFit {
    /// The bounds `limits` sets.
    pub(crate) fn of(limits: &GpuLimits) -> Self {
        let step = steps_multiple(
            step_of_limit(limits.upload_align_bytes),
            step_of_limit(limits.buffer_view_align_bytes),
        );
        let most = limits.buffer_view_bytes.min(SPAN_REACH) / step * step;
        Self {
            step,
            most: most.max(step),
            view_bytes: limits.buffer_view_bytes,
        }
    }

    /// The bytes of a region asked at `bytes`: up to the next step, at most what a view reads.
    pub(crate) fn fit(&self, bytes: u64) -> u64 {
        bytes
            .checked_next_multiple_of(self.step)
            .unwrap_or(u64::MAX)
            .min(self.most)
    }
}

/// Fixed (structure): the sets of cases of the views of the ring: the one in service, and the one
/// of the buffer that comes or that leaves.
pub(crate) const VIEW_SETS: usize = 2;

/// One set of cases of the resource table, one per region, and the views of one buffer of the ring
/// written there.
struct ViewSet {
    /// The case of each region: taken at the opening, never given back.
    cases: Box<[u32]>,
    /// The native view of each region (`slot_word`), `NO_BUFFER` while its case holds none: written
    /// and read by the service point alone.
    natives: Box<[AtomicU64]>,
}

impl ViewSet {
    /// A set of `regions` cases taken from `table`, no view written.
    ///
    /// # Errors
    ///
    /// `gpu.table_full` when the table has not the cases.
    fn take(table: &ObjectSlots<ViewInfo>, regions: u32) -> Result<Self, GpuError> {
        let cases = (0..regions)
            .map(|_| table.take())
            .collect::<Result<Box<[u32]>, GpuError>>()?;
        Ok(Self {
            natives: cases.iter().map(|_| AtomicU64::new(NO_BUFFER)).collect(),
            cases,
        })
    }

    /// Writes the view of each region of `region_bytes` of `buffer`, resident, into its case; a
    /// region whose view is written already keeps it. At the service point, by one thread, the card
    /// reading none of these cases.
    ///
    /// # Errors
    ///
    /// The first refusal of the realization: the views written before it stay.
    fn write(
        &self,
        backend: &dyn DeviceBackend,
        buffer: NativeSlot,
        region_bytes: u64,
    ) -> Result<(), GpuError> {
        for ((case, native), region) in self.cases.iter().zip(&self.natives).zip(0_u64..) {
            // Relaxed: written and read by the service point alone.
            if native.load(Ordering::Relaxed) != NO_BUFFER {
                continue;
            }
            let made = backend.create(&CreateRequest::UploadView {
                ring: buffer,
                offset: region * region_bytes,
                bytes: region_bytes,
                case: BindIndex(*case),
            })?;
            native.store(slot_word(made), Ordering::Relaxed);
        }
        Ok(())
    }

    /// Whether a view is written in one of its cases.
    fn holds_a_view(&self) -> bool {
        self.natives
            .iter()
            .any(|native| native.load(Ordering::Relaxed) != NO_BUFFER)
    }
}

/// Fixed (format): the word of a ring no shader reads yet: its views are not written.
const NOT_READABLE: u64 = 0;

/// The word a shader's reading of the ring starts from: the bytes of a region, never zero and at most
/// what 32 bits hold, above the rank of the set in service, one bit.
fn readable_word(set: usize, region_bytes: u64) -> u64 {
    region_bytes << 1 | u64::from(set != 0)
}

/// The buffer a change of the ring made, until the service point that switches to it.
struct Coming {
    /// Its native slot (`slot_word`), `NO_BUFFER` for none.
    slot: AtomicU64,
    /// The bytes of a region in it.
    region_bytes: AtomicU64,
    /// What the budget took for it: its footprint.
    footprint: AtomicU64,
}

/// What a [`Coming`] holds, read.
#[derive(Clone, Copy, Debug)]
struct NewBuffer {
    slot: NativeSlot,
    region_bytes: u64,
    footprint: u64,
}

/// One region of the ring.
struct Region {
    /// Its word: its state in the low byte, the number of its last lease above (0 for a region
    /// of an image, never leased); a change of the ring never sets the number back.
    state: AtomicU64,
    /// The value its last image, or its last background submission, was submitted at.
    after: AtomicU64,
    /// The native queue of that submission; `ON_MAIN` for the main queue.
    queue: AtomicU32,
    /// The bytes refused for want of room since its opening: raised on the path of a refusal
    /// only.
    refused_bytes: AtomicU64,
    /// The slices refused for want of room since its opening.
    refused_slices: AtomicU64,
}

impl Region {
    /// A region never opened, nothing refused.
    fn idle() -> Self {
        Self {
            state: AtomicU64::new(u64::from(IDLE)),
            after: AtomicU64::new(0),
            queue: AtomicU32::new(ON_MAIN),
            refused_bytes: AtomicU64::new(0),
            refused_slices: AtomicU64::new(0),
        }
    }

    /// The state of the region for its image, which claims it or takes from it: `TAKEN` when it is
    /// open to it. The claim, or the first taking, marks it so by one compare-exchange, and the ring
    /// no longer changes under the image; the takings after it pay one load.
    fn take_for_image(&self) -> u8 {
        let (open, taken) = (u64::from(OPEN), u64::from(TAKEN));
        // Acquire: a region read open here is open in the realization too (its opening was
        // stored with release after the realization opened it).
        let mut word = self.state.load(Ordering::Acquire);
        if word == open {
            // Either this exchange or that of the change (`set_aside_unused`) wins the open
            // region: the change sees the region taken, or this taking sees it set aside.
            word =
                match self
                    .state
                    .compare_exchange(open, taken, Ordering::AcqRel, Ordering::Acquire)
                {
                    Ok(_) => taken,
                    Err(now) => now,
                };
        }
        state_of(word)
    }

    /// Seals the image region at `value` of the main queue when its image left it open, taken from
    /// or not. A region a change set aside meanwhile held nothing of its image: nothing to seal.
    fn seal_image(&self, value: u64) {
        // Acquire: the opening stored the state with release. An image region is never leased:
        // its word is its state.
        let word = self.state.load(Ordering::Acquire);
        if !matches!(state_of(word), OPEN | TAKEN) {
            return;
        }
        // Relaxed: published by the release of the exchange below, and read of a sealed region
        // only.
        self.after.store(value, Ordering::Relaxed);
        self.queue.store(ON_MAIN, Ordering::Relaxed);
        // Release: an opening that reads the seal (acquire) reads the value written above.
        let _ = self.state.compare_exchange(
            word,
            u64::from(SEALED),
            Ordering::AcqRel,
            Ordering::Acquire,
        );
    }

    /// Holds the image region, left open by its image, until its end is proved: the card may read
    /// it. Nothing for a region sealed already.
    fn doubt_image(&self) {
        // The two words of a region its image holds: taken, or open and nothing taken.
        for held in [TAKEN, OPEN] {
            // Release: the service point that reads the doubt (acquire) finds the image over.
            let _ = self.state.compare_exchange(
                u64::from(held),
                u64::from(DOUBTFUL),
                Ordering::AcqRel,
                Ordering::Acquire,
            );
        }
    }

    /// Seals the region in doubt at `value` of the main queue, submitted after what may read it.
    /// At the service point, which alone changes a region in doubt.
    fn seal_proved(&self, value: u64) {
        let word = self.state.load(Ordering::Acquire);
        if state_of(word) != DOUBTFUL {
            return;
        }
        // Relaxed: published by the release of the exchange below.
        self.after.store(value, Ordering::Relaxed);
        self.queue.store(ON_MAIN, Ordering::Relaxed);
        // Release: an opening that reads the seal (acquire) reads the value written above.
        let _ = self.state.compare_exchange(
            word,
            with_state(word, SEALED),
            Ordering::AcqRel,
            Ordering::Acquire,
        );
    }

    /// Sets the image region aside for a switch of the ring, its state kept in its word: `false`
    /// when an image holds it, opens it, or left it in doubt. At the service point.
    fn set_aside(&self) -> bool {
        // Lost to an image that takes or opens its region, or to one that ends: read again.
        self.state
            .try_update(Ordering::AcqRel, Ordering::Acquire, |word| {
                let state = state_of(word);
                matches!(state, IDLE | OPEN | SEALED)
                    .then(|| region_word(SET_ASIDE, u64::from(state)))
            })
            .is_ok()
    }

    /// The word the image region had before it was set aside; `None` for a region that is not.
    fn before_aside(&self) -> Option<u64> {
        let word = self.state.load(Ordering::Acquire);
        (state_of(word) == SET_ASIDE).then(|| number_of(word))
    }

    /// What its opening waits for: the value of its last seal, on its queue.
    fn seal_wait(&self, main: NativeQueue) -> NativeWait {
        // Relaxed: read after the acquire load of the seal, written before it.
        let queue = match self.queue.load(Ordering::Relaxed) {
            ON_MAIN => main,
            queue => NativeQueue(queue),
        };
        NativeWait {
            queue,
            value: self.after.load(Ordering::Relaxed),
        }
    }

    /// Its refusals forgotten: at its opening, and when the ring changes.
    fn forget_refusals(&self) {
        // Relaxed: counts, written here by the thread that opens the region or changes the ring. A
        // service point that reads them at the opening by an image may miss one refusal: the next
        // one asks again.
        self.refused_bytes.store(0, Ordering::Relaxed);
        self.refused_slices.store(0, Ordering::Relaxed);
    }
}

/// A buffer the ring left, retired by the realization, given back at a service point once
/// every queue passed it.
struct Leaving {
    /// Its native slot (`slot_word`), `NO_BUFFER` for none.
    slot: AtomicU64,
    /// What the budget gives back with it: its footprint, 0 for a buffer the ring never took.
    bytes: AtomicU64,
}

/// Where a growth of the upload ring goes under the budget.
#[derive(Clone, Copy, Debug)]
enum Growth {
    /// To regions of `bytes`, whose buffer the realization measured at `footprint` bytes.
    To { bytes: u64, footprint: u64 },
    /// Held by the budget: regions of `permitted` bytes at most hold, not above the current.
    Held { permitted: u64 },
}

/// What the service point of the upload ring did, for the service point of the module.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(crate) struct RingServed {
    /// A shrink stays asked: the ring is still larger than the size of its setting.
    pub(crate) shrink_left: bool,
    /// A buffer the ring left still waits for its return.
    pub(crate) leaving_waits: bool,
    /// That buffer left the ring at this service point.
    pub(crate) just_left: bool,
    /// The bytes the ring gave back by going back to the size of its setting at this service
    /// point; 0 when it did not.
    pub(crate) shrunk_bytes: u64,
}

/// The upload ring of a device.
pub struct UploadRing {
    /// The current buffer: its rank and its generation (`slot_word`); the device is `device`.
    native: AtomicU64,
    device: u32,
    region_bytes: AtomicU64,
    /// What the engine took for it: the footprint the API gives for its buffer.
    taken: AtomicU64,
    /// The buffer of the opening: what a new buffer copies, but its length.
    desc: BufferDesc,
    /// The bytes of a region the setting gave at the opening, which a trim goes back to.
    set_bytes: u64,
    /// The share of a region, in thousandths, past which the ring grows (`gpu.upload.grow_permille`).
    grow_permille: u32,
    /// The regions of the images, the first of `regions`; the background regions follow.
    images: u32,
    regions: Box<[Region]>,
    /// The background regions the realization opened, ready to be leased.
    ready: BoundedQueue<u32>,
    /// The leases refused since the opening because no background region was ready.
    background_refused: AtomicU64,
    /// The buffer the ring left last, until its return; one at a time.
    leaving: Leaving,
    /// The buffer a change made, until the ring switches to it; never while one leaves.
    coming: Coming,
    /// How the card bounds a region.
    fit: RegionFit,
    /// The two sets of cases of its views.
    views: [ViewSet; VIEW_SETS],
    /// What a shader reads the ring by now (`readable_word`): the set in service and the bytes of a
    /// region; `NOT_READABLE` until the views of the opening are written.
    readable: AtomicU64,
    /// The rank of the set of the current buffer: written and read by the service point alone.
    serving: AtomicUsize,
    /// Whether the journal said a region brought under the size asked by what a view names.
    reduced_said: AtomicBool,
    /// The slices refused for want of room.
    refused: AtomicU64,
    /// The most bytes a region took in one turn since the opening.
    high: AtomicU64,
    /// The bytes of a region the refusals read since the last change want, raised before the
    /// refusals of a region are forgotten, consumed by the change.
    wanted: AtomicU64,
    /// The bytes of a region a turn that refused nothing wants ahead of the need: as `wanted`, but
    /// the ring grows to them whole or not at all.
    ahead: AtomicU64,
    /// The largest demand of a turn a growth answered, or was held for: one no larger asks nothing
    /// before a refusal. Back to zero as the ring goes back to its setting.
    answered: AtomicU64,
    /// The times the ring changed its buffer since the opening.
    switched: AtomicU64,
    /// The service points where a change waited for a background region leased.
    switch_waiting: AtomicU64,
    /// The changes the realization refused since the opening: the footprint of its new buffer,
    /// its new buffer not made, or the switch to it refused.
    switch_refused: AtomicU64,
    /// Whether the journal said a refused change since the last change of the buffer: once per
    /// run of refusals.
    switch_refusal_said: AtomicBool,
    /// The service points where a growth was held by the budget.
    growth_held: AtomicU64,
    /// The bytes of a region the budget holds a growth to, needed by a refusal, 0 for none: wanted
    /// again once the budget leaves more than `held_room`, without another refusal. Written by the
    /// service point alone.
    held: AtomicU64,
    /// The bytes that were left under the critical threshold at that point.
    held_room: AtomicU64,
    /// Whether the journal said a growth held since the last change of the buffer or the last
    /// growth point the budget did not hold.
    growth_held_said: AtomicBool,
    /// The last look of the service point for a larger ring ([`RingLook`]). Written by the service
    /// point alone.
    look: AtomicU64,
}

/// What the service point last found as it looked for a ring larger than a refusal met
/// ([`UploadRing::look`]): an odd word while it found none, another one at each such look.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct RingLook(u64);

impl RingLook {
    /// Whether no larger ring was found: the budget held it, the realization refused it, or a region
    /// is as large as it may be. False again once a larger buffer is on its way.
    const fn found_none(self) -> bool {
        self.0 & 1 != 0
    }

    /// The look after this one, which finds none.
    const fn none_again(self) -> Self {
        Self(self.0.wrapping_add(1) | 1)
    }

    /// This look, forgotten when it found none.
    const fn over(self) -> Self {
        Self(self.0.wrapping_add(self.0 & 1))
    }
}

/// Where the size of the upload ring stands: `upload.growth` of `gpu.memory.status`.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum RingGrowth {
    /// As large as what is sent asks.
    Settled,
    /// A larger buffer is made, the ring changes to it at a next service point.
    Growing,
    /// The memory of the card is almost full: the ring grows once some is free.
    HeldByBudget,
    /// The card refused the larger buffer: asked again at the next upload refused.
    RefusedByCard,
    /// A region is as large as it may be.
    AtItsLargest,
}

impl RingGrowth {
    /// Fixed (format): its word in `gpu.memory.status`.
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::Settled => "settled",
            Self::Growing => "growing",
            Self::HeldByBudget => "held_by_budget",
            Self::RefusedByCard => "refused_by_card",
            Self::AtItsLargest => "at_its_largest",
        }
    }

    /// What it means for whoever loads a scene, and what to do of it; `None` when nothing is to do.
    pub const fn advice(self) -> Option<&'static str> {
        match self {
            Self::Settled | Self::Growing => None,
            Self::HeldByBudget => Some(MEMORY_FULL),
            Self::RefusedByCard => Some(
                "The graphics card refused more memory. Load fewer objects at once. The display goes on.",
            ),
            Self::AtItsLargest => Some(
                "One image sends more than the graphics card reads at once. Load fewer objects at once. The display goes on.",
            ),
        }
    }
}

/// Fixed (format): what is said of a memory of the card almost full, to a person or to an AI.
const MEMORY_FULL: &str = "The memory of the graphics card is full. Load fewer objects at once, or remove some. The display goes on, and the rest arrives over the next images.";

/// Fixed (format): the bits of the generation in the word of a buffer of the ring, its low half;
/// its rank takes the half above.
const GENERATION_BITS: u32 = u32::BITS;

/// Derived: the mask of the generation in the word of a buffer of the ring.
const GENERATION_MASK: u64 = (1 << GENERATION_BITS) - 1;

/// The word of `slot` in the ring: its rank and its generation.
fn slot_word(slot: NativeSlot) -> u64 {
    (u64::from(slot.rank()) << GENERATION_BITS) | u64::from(slot.generation())
}

/// The bytes of a region that would have held what a sealed region took and refused in its
/// turn: what it took, what it refused, and the padding each refused slice may need, rounded
/// up to a multiple of `align`, at most `bound`. A function without state.
pub(crate) fn wanted_region_bytes(
    taken: u64,
    refused_bytes: u64,
    refused_slices: u64,
    align: u64,
    bound: u64,
) -> u64 {
    let align = align.max(1);
    let wanted = taken
        .saturating_add(refused_bytes)
        .saturating_add(refused_slices.saturating_mul(align - 1));
    wanted.div_ceil(align).saturating_mul(align).min(bound)
}

/// The bytes of a region the ring asks after a turn that took `taken` of a region of `current`
/// bytes and refused nothing: twice as many past `permille` thousandths of it, at most `bound`;
/// 0 under that share, nothing asked. A function without state.
pub(crate) fn wanted_ahead(taken: u64, current: u64, permille: u32, bound: u64) -> u64 {
    if taken.saturating_mul(PERMILLE) > current.saturating_mul(u64::from(permille)) {
        current
            .saturating_mul(crate::memory::heap::GROWTH)
            .min(bound)
    } else {
        0
    }
}

/// Says in the journal a region of `asked` bytes brought to `given`, what one view of the card reads.
fn say_reduced(asked: u64, given: u64, fit: &RegionFit) {
    journal!(
        warn,
        GPU_CHANNEL,
        "a region of the upload ring asks {} bytes; a view of the card reads {} bytes at most, the region takes {}",
        asked,
        fit.view_bytes,
        given
    );
}

/// What an upload, or a block pushed to the shaders, of an image off the main queue is refused
/// for: the main queue alone reads the region of its image.
pub(crate) const OFF_MAIN_UPLOAD: &str = "an upload of an image on a queue other than the main one";

impl UploadRing {
    /// The region `region` an upload takes from, once its word is `expected`, the word the header
    /// of its pass says: the same load for every kind of region, and for the uploads of the
    /// recording and those of the encoding (pushed data); an image region is marked taken by its
    /// first slice ([`Region::take_for_image`]). A pass without a
    /// region names an index outside the ring: the bounds check refuses it, and the refusal says
    /// so, on the path of the refusal only.
    fn region_expected(&self, region: u32, expected: u64) -> Result<&Region, GpuError> {
        let held = self
            .region(region)
            .map_err(|error| match (state_of(expected), region) {
                (NO_REGION, IMAGE_OFF_MAIN) => GpuError::UsageMismatch {
                    what: OFF_MAIN_UPLOAD,
                },
                (NO_REGION, _) => GpuError::UsageMismatch {
                    what: "an upload in a pass without a region",
                },
                _ => error,
            })?;
        let open = if expected == u64::from(OPEN) {
            held.take_for_image() == TAKEN
        } else {
            // Acquire: a lease read here is open in the realization too, as an image region is.
            held.state.load(Ordering::Acquire) == expected
        };
        if !open {
            return Err(GpuError::UsageMismatch {
                what: if state_of(expected) == LEASED {
                    "an upload into a lease spent"
                } else {
                    "a chunk of a region not open"
                },
            });
        }
        Ok(held)
    }

    /// Counts one slice of `bytes` refused for want of room in `held`: what the service point reads
    /// to grow the ring.
    fn count_refusal(&self, held: &Region, bytes: u64) {
        // Relaxed: counts read at the service point, after the seal of the region.
        self.refused.fetch_add(1, Ordering::Relaxed);
        held.refused_bytes.fetch_add(bytes, Ordering::Relaxed);
        held.refused_slices.fetch_add(1, Ordering::Relaxed);
    }

    /// Takes a slice of `bytes` from `region`, found in the state `expected`, by `take`, which
    /// writes it as `ObjectBackend::upload_write` does (the region and the bytes given), and
    /// returns its offset: the one path of every slice, an upload of the recording or the pushed
    /// data of a tape at the encoding, whose realization keeps what else its writing found. A
    /// refusal for want of room counts `counted` bytes refused to the region, so that the ring
    /// grows at the next service point.
    ///
    /// # Errors
    ///
    /// Those of `take`, `gpu.upload_full` with the bytes asked; `gpu.usage_mismatch` for a pass
    /// without a region, a region not open, or a lease spent.
    pub(crate) fn take_slice(
        &self,
        (region, expected): (u32, u64),
        (bytes, counted): (u64, u64),
        take: &mut dyn FnMut(u32, u64) -> Result<u64, GpuError>,
    ) -> Result<u64, GpuError> {
        let held = self.region_expected(region, expected)?;
        take(region, bytes).map_err(|error| match error {
            GpuError::UploadFull { left, .. } => {
                self.count_refusal(held, counted);
                GpuError::UploadFull { asked: bytes, left }
            }
            error => error,
        })
    }

    /// The ring of a device sized by `sizes`, a region fitted to `limits`, its buffer made on
    /// `backend` with the mark of the upload ring, its two sets of cases taken from the resource
    /// table `table`. At the opening.
    ///
    /// # Errors
    ///
    /// `gpu.table_full` when the resource table has not the cases; what the realization refused.
    pub(crate) fn new(
        backend: &dyn DeviceBackend,
        (sizes, limits): (&ObjectSizes, &GpuLimits),
        desc: BufferDesc,
        table: &ObjectSlots<ViewInfo>,
    ) -> Result<Self, GpuError> {
        // The regions of the images, then the background regions, all of one size.
        let regions = sizes
            .images_in_flight
            .saturating_add(sizes.upload_background_regions);
        let fit = RegionFit::of(limits);
        let region_bytes = fit.fit(sizes.upload_bytes_per_image);
        let reduced = region_bytes < sizes.upload_bytes_per_image;
        if reduced {
            say_reduced(sizes.upload_bytes_per_image, region_bytes, &fit);
        }
        let views = [
            ViewSet::take(table, regions)?,
            ViewSet::take(table, regions)?,
        ];
        let bytes = region_bytes.saturating_mul(u64::from(regions));
        let desc = BufferDesc {
            bytes,
            kind: MemoryKind::Upload,
            usage: BufferUsage::COPY_SOURCE.with(BufferUsage::SHADER_READ),
            ..desc
        };
        let taken = backend.footprint(ResourceDesc::Buffer(&desc))?.bytes;
        let native = backend.create(&CreateRequest::Buffer {
            desc: &desc,
            at: None,
            upload_ring: true,
        })?;
        let background = widen(sizes.upload_background_regions);
        Ok(Self {
            native: AtomicU64::new(slot_word(native)),
            device: native.device(),
            region_bytes: AtomicU64::new(region_bytes),
            taken: AtomicU64::new(taken),
            desc,
            set_bytes: region_bytes,
            grow_permille: sizes.upload_grow_permille,
            images: sizes.images_in_flight,
            regions: (0..regions).map(|_| Region::idle()).collect(),
            ready: BoundedQueue::new(NonZeroUsize::new(background).unwrap_or(NonZeroUsize::MIN)),
            background_refused: AtomicU64::new(0),
            leaving: Leaving {
                slot: AtomicU64::new(NO_BUFFER),
                bytes: AtomicU64::new(0),
            },
            coming: Coming {
                slot: AtomicU64::new(NO_BUFFER),
                region_bytes: AtomicU64::new(0),
                footprint: AtomicU64::new(0),
            },
            fit,
            views,
            readable: AtomicU64::new(NOT_READABLE),
            serving: AtomicUsize::new(0),
            reduced_said: AtomicBool::new(reduced),
            refused: AtomicU64::new(0),
            high: AtomicU64::new(0),
            wanted: AtomicU64::new(0),
            ahead: AtomicU64::new(0),
            answered: AtomicU64::new(0),
            switched: AtomicU64::new(0),
            switch_waiting: AtomicU64::new(0),
            switch_refused: AtomicU64::new(0),
            switch_refusal_said: AtomicBool::new(false),
            growth_held: AtomicU64::new(0),
            held: AtomicU64::new(0),
            held_room: AtomicU64::new(0),
            growth_held_said: AtomicBool::new(false),
            look: AtomicU64::new(0),
        })
    }

    /// The buffer of the ring now, for the realization that copies from it: one load of its
    /// word.
    #[inline]
    pub fn native(&self) -> NativeSlot {
        // Acquire: the word stored after the switch of the realization (release) shows it.
        self.slot_of(self.native.load(Ordering::Acquire))
    }

    /// The native slot of `word`, on the device of the ring.
    fn slot_of(&self, word: u64) -> NativeSlot {
        NativeSlot::new(
            t3dd_base::saturated_u32_of(word >> GENERATION_BITS),
            t3dd_base::saturated_u32_of(word & GENERATION_MASK),
            self.device,
        )
    }

    /// The span of `bytes` at `offset` of the ring's buffer, in the region `region`: one atomic
    /// load, one subtraction, three comparisons; no lock, no allocation. From any thread.
    ///
    /// # Errors
    ///
    /// `gpu.usage_mismatch` for a region the ring has not, a pass without a region;
    /// `gpu.not_resident_yet` before the views are written; `gpu.out_of_bounds` for bytes outside
    /// the region.
    pub(crate) fn span(
        &self,
        region: u32,
        offset: u64,
        bytes: u64,
    ) -> Result<UploadSpan, GpuError> {
        // Acquire: a set read in service shows its views written, and the buffer they name.
        let word = self.readable.load(Ordering::Acquire);
        let [first, second] = &self.views;
        let set = if word & 1 == 0 { first } else { second };
        let Some(case) = set.cases.get(widen(region)) else {
            return Err(GpuError::UsageMismatch {
                what: "a span of the upload ring in a pass without a region",
            });
        };
        if word == NOT_READABLE {
            return Err(GpuError::NotResidentYet);
        }
        let region_bytes = word >> 1;
        offset
            .checked_sub(u64::from(region) * region_bytes)
            .filter(|start| {
                start
                    .checked_add(bytes)
                    .is_some_and(|end| end <= region_bytes)
            })
            .and_then(|start| u32::try_from(start).ok())
            .map(|offset| UploadSpan {
                index: BindIndex(*case),
                offset,
            })
            .ok_or(GpuError::OutOfBounds {
                what: "a range of the upload ring in another region than its pass",
            })
    }

    /// Whether its views are written, so that a shader reads it: `upload.readable` of
    /// `gpu.memory.status`.
    pub fn is_readable(&self) -> bool {
        // Relaxed: a state said; a span reads its own.
        self.readable.load(Ordering::Relaxed) != NOT_READABLE
    }

    /// The most bytes one view names, as the card says it, which bounds a region:
    /// `upload.view_bytes` of `gpu.memory.status`.
    pub fn view_bytes(&self) -> u64 {
        self.fit.view_bytes
    }

    /// The set of cases of the current buffer, and the other one: that of the buffer that comes or
    /// that leaves. At the service point.
    fn sets(&self) -> (usize, usize) {
        // Relaxed: written and read by the service point alone.
        let serving = self.serving.load(Ordering::Relaxed);
        (serving, VIEW_SETS - 1 - serving)
    }

    /// The buffer a change made, which the ring does not serve yet. At the service point.
    fn coming(&self) -> Option<NewBuffer> {
        // Relaxed: written and read by the service point alone.
        let word = self.coming.slot.load(Ordering::Relaxed);
        (word != NO_BUFFER).then(|| NewBuffer {
            slot: self.slot_of(word),
            region_bytes: self.coming.region_bytes.load(Ordering::Relaxed),
            footprint: self.coming.footprint.load(Ordering::Relaxed),
        })
    }

    /// Whether the buffer the ring left, or a view of it, still waits for its return. At the
    /// service point.
    fn leaves(&self) -> bool {
        // Relaxed: written and read by the service point alone.
        self.leaving.slot.load(Ordering::Relaxed) != NO_BUFFER
            || (self.coming().is_none() && self.views[self.sets().1].holds_a_view())
    }

    /// The bytes of a region wanted at `wanted`, fitted to what one view reads; brought under it, said
    /// once in the journal. At the service point.
    fn fitted(&self, wanted: u64) -> u64 {
        let fitted = self.fit.fit(wanted);
        if fitted < wanted && !self.reduced_said.swap(true, Ordering::Relaxed) {
            say_reduced(wanted, fitted, &self.fit);
        }
        fitted
    }

    /// Opens, in the current buffer, each background region never opened there, or sealed once
    /// the card reached its seal (`main` is the main queue, that of a seal at zero), and puts it
    /// in the queue of the ready ones; one the realization did not open waits for the next
    /// service point. What a sealed one took in its turn is read for
    /// [`UploadRing::high_bytes`]. At the service point, by one thread.
    fn open_background(&self, backend: &dyn DeviceBackend, main: NativeQueue, align: u64) {
        for (index, held) in self.regions.iter().enumerate().skip(widen(self.images)) {
            let Ok(region) = u32::try_from(index) else {
                break;
            };
            // Acquire: a seal read shows the value and the queue written before it (release).
            let word = held.state.load(Ordering::Acquire);
            let after = match state_of(word) {
                IDLE => None,
                SEALED => {
                    // What its turn took and wanted, before the opening sets it back to zero
                    // and forgets its refusals; unread, only the highest misses it.
                    let _ = self.note_turn(backend, region, align);
                    Some(held.seal_wait(main))
                }
                _ => continue,
            };
            if backend.open_upload_region(region, after) != Ok(RegionOutcome::Opened) {
                continue;
            }
            held.forget_refusals();
            // Release: a lease that takes it from the queue finds it open in the realization.
            // Its number kept: the next lease raises it.
            held.state.store(with_state(word, READY), Ordering::Release);
            // The queue holds every background region: it never refuses.
            let _ = self.ready.push(region);
        }
    }

    /// What the sealed region `region` took in its turn, read before its opening sets it back
    /// to zero, and kept for [`UploadRing::high_bytes`]: one indirect call. A region that
    /// refused slices raises the size the ring wants, once, its refusals taken out: what would
    /// have held its turn, on steps of `align`, kept until the ring changes or a growth held
    /// consumes it. One that refused nothing but took a large share raises it too
    /// ([`wanted_ahead`]), so that a demand that rises finds its room before a refusal; a demand
    /// already answered, by a growth or by a growth held, asks nothing again.
    fn note_turn(
        &self,
        backend: &dyn DeviceBackend,
        region: u32,
        align: u64,
    ) -> Result<(), GpuError> {
        let taken = backend.upload_taken(region)?;
        // Relaxed: a count read at the service point and by the commands.
        self.high.fetch_max(taken, Ordering::Relaxed);
        let Some(held) = self.regions.get(widen(region)) else {
            return Ok(());
        };
        // Taken out, never only read: a refusal raises the size wanted once, so that a demand
        // consumed (a growth held) comes back only with a new refusal, never from a region
        // still sealed. Nothing counts a refusal into a sealed region.
        let slices = held.refused_slices.swap(0, Ordering::Relaxed);
        // Relaxed: written by the openings and the service, a demand answered twice at worst.
        let current = self.region_bytes();
        // What is needed, what is wished ahead of the need, and the demand they answer.
        let (needed, wished, answered) = if slices == 0 {
            if taken <= self.answered.load(Ordering::Relaxed) {
                return Ok(());
            }
            let wished = wanted_ahead(taken, current, self.grow_permille, UPLOAD_BYTES_HIGHEST);
            (0, wished, taken)
        } else {
            let needed = wanted_region_bytes(
                taken,
                held.refused_bytes.swap(0, Ordering::Relaxed),
                slices,
                align,
                UPLOAD_BYTES_HIGHEST,
            );
            // A ring that grew already and refuses again follows a demand that rises: twice its size
            // is wished, so that it is not refused at each step.
            let wished = if current > self.set_bytes {
                current
                    .saturating_mul(crate::memory::heap::GROWTH)
                    .min(UPLOAD_BYTES_HIGHEST)
            } else {
                0
            };
            (needed, wished, needed)
        };
        if needed.max(wished) != 0 {
            self.answered.fetch_max(answered, Ordering::Relaxed);
            // Relaxed: read and consumed by the service point.
            self.wanted.fetch_max(needed, Ordering::Relaxed);
            self.ahead.fetch_max(wished, Ordering::Relaxed);
        }
        Ok(())
    }

    /// The bytes of a region that would have held what each region that refused took and
    /// refused in its turn, kept since the last change of the ring; 0 when none refused. The
    /// sealed regions that refused are read first. `None` while an image takes from its region:
    /// the ring does not change under it. A region open and unused holds nothing, and refused
    /// nothing: whoever opens the regions ahead of their images never holds the ring back. At the
    /// service point, by one thread.
    fn wanted_bytes(&self, backend: &dyn DeviceBackend, align: u64) -> Option<u64> {
        for (index, held) in self.regions.iter().enumerate() {
            // Acquire: a seal read shows the refusals counted before it.
            match state_of(held.state.load(Ordering::Acquire)) {
                TAKEN | DOUBTFUL | OPENING => return None,
                SEALED if held.refused_slices.load(Ordering::Relaxed) != 0 => {
                    let region = u32::try_from(index).ok()?;
                    self.note_turn(backend, region, align).ok()?;
                }
                _ => {}
            }
        }
        // Relaxed: one raised by an image that opens its region at this moment is read here, at the
        // next service point, or consumed with a growth held or a change of the ring; the next
        // refusal asks again.
        let wanted = self.wanted.load(Ordering::Relaxed);
        Some(wanted.max(self.ahead.load(Ordering::Relaxed)))
    }

    /// Its regions, one per image in flight.
    pub fn regions(&self) -> u32 {
        self.images
    }

    /// Its background regions, after those of the images (`gpu.upload.background_regions`).
    pub fn background_regions(&self) -> u32 {
        t3dd_base::saturated_u32(self.regions.len()).saturating_sub(self.images)
    }

    /// The bytes of a region of the current buffer.
    pub fn region_bytes(&self) -> u64 {
        // Relaxed: a size said; a slice reads its own in the realization.
        self.region_bytes.load(Ordering::Relaxed)
    }

    /// What the engine took for the ring: the footprint of its current buffer.
    pub(crate) fn taken(&self) -> u64 {
        // Relaxed: written at the service point, read at the opening and by the commands.
        self.taken.load(Ordering::Relaxed)
    }

    /// The times the ring changed its buffer since the opening: grown, or given back by a
    /// trim.
    pub fn switched(&self) -> u64 {
        self.switched.load(Ordering::Relaxed)
    }

    /// The service points where a change of the buffer waited for a background region
    /// leased: `upload.switch_waiting` of `gpu.memory.status`.
    pub fn switch_waiting(&self) -> u64 {
        self.switch_waiting.load(Ordering::Relaxed)
    }

    /// The changes of the buffer the realization refused since the opening, the footprint of its
    /// new buffer, its new buffer not made or the switch to it refused: `upload.switch_refused`
    /// of `gpu.memory.status`.
    pub fn switch_refused(&self) -> u64 {
        self.switch_refused.load(Ordering::Relaxed)
    }

    /// The service points where a growth of the ring was held by the budget:
    /// `upload.growth_held` of `gpu.memory.status`.
    pub fn growth_held(&self) -> u64 {
        self.growth_held.load(Ordering::Relaxed)
    }

    /// Whether the budget holds a growth, wanted again once it leaves more room. One load.
    pub(crate) fn holds_a_growth(&self) -> bool {
        // Relaxed: written by the service point, which reads it.
        self.held.load(Ordering::Relaxed) != 0
    }

    /// Wants again the growth the budget held, once `room` bytes are left under the critical threshold,
    /// more than when it was held: an upload refused may have no other image to be refused again. Tried
    /// once per rise of the room, never at each service point. At the service point.
    fn want_held_again(&self, room: u64) {
        // Relaxed: written and read by the service point alone.
        let held = self.held.load(Ordering::Relaxed);
        if held != 0 && room > self.held_room.load(Ordering::Relaxed) {
            self.held.store(0, Ordering::Relaxed);
            if held > self.region_bytes() {
                self.wanted.fetch_max(held, Ordering::Relaxed);
            }
        }
    }

    /// Where its size stands now, and the bytes of a region it wants and has not: 0 when it wants
    /// none.
    pub fn growth(&self) -> (RingGrowth, u64) {
        // Relaxed: a state said, which the service point changes.
        let held = self.held.load(Ordering::Relaxed);
        let wanted = self.wanted.load(Ordering::Relaxed);
        if held != 0 {
            (RingGrowth::HeldByBudget, held)
        } else if let Some(coming) = self.coming() {
            (RingGrowth::Growing, coming.region_bytes)
        } else if self.switch_refusal_said.load(Ordering::Relaxed) {
            (RingGrowth::RefusedByCard, wanted)
        } else if self.look().found_none() {
            (RingGrowth::AtItsLargest, wanted)
        } else {
            (RingGrowth::Settled, 0)
        }
    }

    /// Counts a change to regions of `bytes` the realization refused with `error`, and says it in
    /// the journal at the first refusal since the last change. At the service point, by one
    /// thread; on the path of a refusal only. What was wished ahead of the need is given up: the
    /// next change asks what was refused alone, which a smaller buffer may hold.
    fn note_switch_refused(&self, bytes: u64, error: &GpuError) {
        // Relaxed: as `UploadRing::wanted_bytes`.
        self.ahead.store(0, Ordering::Relaxed);
        if self.wanted.load(Ordering::Relaxed) != 0 {
            self.note_none_larger();
        }
        // Relaxed: counts written by the service point alone, read by the commands.
        self.switch_refused.fetch_add(1, Ordering::Relaxed);
        if !self.switch_refusal_said.swap(true, Ordering::Relaxed) {
            journal!(
                warn,
                GPU_CHANNEL,
                "the upload ring did not change to regions of {} bytes ({}): it keeps regions of {} bytes, and tries again at the next service point that changes it",
                bytes,
                error.code(),
                self.region_bytes()
            );
        }
    }

    /// Whether the region `region` refused a slice for want of room since its opening. One load.
    pub fn has_refused(&self, region: u32) -> bool {
        // Relaxed: asked after the passes of the image, which its nodes order.
        self.region(region)
            .is_ok_and(|held| held.refused_slices.load(Ordering::Relaxed) != 0)
    }

    /// The last look of the service point for a larger ring: what whoever is refused keeps from its
    /// first refusal, for [`UploadRing::makes_room`]. One load.
    pub fn look(&self) -> RingLook {
        // Relaxed: a word written by the service point; read one image late at worst.
        RingLook(self.look.load(Ordering::Relaxed))
    }

    /// Whether what the region `region` refused since its opening waits for a larger ring, which a
    /// service point is to make: whoever was refused sends it again later, and is not at fault.
    /// `since` is the look at its first refusal in a row: one older says nothing of the memory left
    /// now. `false` when the region refused nothing, and once a service point looked since then and
    /// found no larger ring: the refusal then lasts. Two loads.
    pub fn makes_room(&self, region: u32, since: RingLook) -> bool {
        let look = self.look();
        self.has_refused(region) && (!look.found_none() || look == since)
    }

    /// Notes that the service point looked for a larger ring and found none: whether the look before
    /// had found one. At the service point.
    fn note_none_larger(&self) -> bool {
        let before = self.look();
        // Relaxed: as `UploadRing::look`.
        self.look.store(before.none_again().0, Ordering::Relaxed);
        !before.found_none()
    }

    /// Forgets a look that found no larger ring: one is on its way, or served. At the service point.
    fn forget_none_larger(&self) {
        // Relaxed: as `UploadRing::look`.
        self.look.store(self.look().over().0, Ordering::Relaxed);
    }

    /// Notes that no region larger than the current ones exists for the `needed` bytes one refused,
    /// and says it in the journal, once until the ring changes. At the service point.
    fn note_at_most(&self, needed: u64) {
        if self.note_none_larger() {
            journal!(
                warn,
                GPU_CHANNEL,
                t3dd_base::joined_text!(
                    "the upload ring is as large as it may be, regions of {} bytes: an image that sends {} bytes stays refused (",
                    crate::model::error::codes::UPLOAD_FULL.as_str(),
                    "); no setting raises that bound, send fewer bytes in one image"
                ),
                self.region_bytes(),
                needed
            );
        }
    }

    /// The bytes a trim gives back: those of the current buffer past the size the setting
    /// gave its regions; 0 when the ring did not grow.
    pub fn trimmable_bytes(&self) -> u64 {
        self.region_bytes()
            .saturating_sub(self.set_bytes)
            .saturating_mul(self.region_count())
    }

    /// Its regions, of the images and of the background.
    pub(crate) fn region_count(&self) -> u64 {
        u64::try_from(self.regions.len()).unwrap_or(u64::MAX)
    }

    /// The description of a buffer of the ring with regions of `bytes`.
    fn buffer_desc(&self, bytes: u64) -> BufferDesc {
        BufferDesc {
            bytes: bytes.saturating_mul(self.region_count()),
            ..self.desc
        }
    }

    /// The background regions ready to be leased now: `upload.background_ready` of
    /// `gpu.memory.status`.
    pub fn background_ready(&self) -> u32 {
        t3dd_base::saturated_u32(self.ready.len())
    }

    /// The leases refused since the opening because no background region was ready
    /// (`gpu.upload_region_busy`): `upload.background_refused` of `gpu.memory.status`.
    pub fn background_refused(&self) -> u64 {
        self.background_refused.load(Ordering::Relaxed)
    }

    /// The slices refused for want of room since the opening.
    pub fn refused(&self) -> u64 {
        self.refused.load(Ordering::Relaxed)
    }

    /// The most bytes a region took in one turn since the opening, padding included: read by
    /// whoever opens a sealed region again, before it opens, and when the ring changes.
    pub fn high_bytes(&self) -> u64 {
        self.high.load(Ordering::Relaxed)
    }

    fn region(&self, region: u32) -> Result<&Region, GpuError> {
        self.regions
            .get(widen(region))
            .ok_or(GpuError::OutOfBounds {
                what: "a region of the upload ring",
            })
    }

    /// Seals the image region `region`: its image was submitted at `point` of the main queue; it
    /// opens again once the GPU reached it. Only a region open: a region its image did not open
    /// keeps its seal before, as `seal_thrown` keeps it. By the thread that submits the image, or
    /// the drainer of its deposit, the only ones that change a region taken once its image is
    /// recorded.
    ///
    /// # Errors
    ///
    /// `gpu.usage_mismatch` for a point of another queue, or for a background region, which a
    /// lease holds and its submission seals; `gpu.out_of_bounds`.
    pub fn seal(&self, region: u32, point: TimelinePoint) -> Result<(), GpuError> {
        if point.role != QueueRole::Main {
            return Err(GpuError::UsageMismatch {
                what: "a region sealed on a queue other than the main one",
            });
        }
        let held = self.region(region)?;
        if region >= self.images {
            return Err(GpuError::UsageMismatch {
                what: "a background region sealed as the region of an image",
            });
        }
        held.seal_image(point.value);
        Ok(())
    }

    /// Seals the image region `region` whose list on the main queue was thrown or never filled
    /// (its image refused), at `value` of the main queue, the highest submitted there: no batch
    /// of the image read it. Only a region open: by a compare-exchange to sealed, so
    /// that a region its image never opened keeps its seal before. By the thread that submits
    /// the image, or the drainer of its deposit, as [`UploadRing::seal`].
    pub(crate) fn seal_thrown(&self, region: u32, value: u64) {
        if region < self.images
            && let Ok(held) = self.region(region)
        {
            held.seal_image(value);
        }
    }

    /// Holds the image region `region` until the end of its image is proved, the card having perhaps
    /// received a part of it (`DOUBTFUL`). By the thread that submits the image, or the drainer of
    /// its deposit.
    pub(crate) fn doubt(&self, region: u32) {
        if region < self.images
            && let Ok(held) = self.region(region)
        {
            held.doubt_image();
        }
    }

    /// Whether the end of the region `region` is still to prove: the submission of its image
    /// panicked, or was refused once a part of it left.
    pub fn is_in_doubt(&self, region: u32) -> bool {
        self.region(region)
            .is_ok_and(|held| state_of(held.state.load(Ordering::Acquire)) == DOUBTFUL)
    }

    /// Holds the open image region `region` for the image that claims it, until its seal: what the
    /// image takes at its encoding, its pushed data, is never refused by a change of the ring, which
    /// would skip one command of an image submitted all the same. Nothing for a region not open.
    ///
    /// # Errors
    ///
    /// `gpu.usage_mismatch` while the ring changes, the region set aside; `gpu.out_of_bounds`.
    pub(crate) fn hold_for_image(&self, region: u32) -> Result<(), GpuError> {
        if self.region(region)?.take_for_image() == SET_ASIDE {
            return Err(GpuError::UsageMismatch {
                what: "an image that starts while the upload ring changes",
            });
        }
        Ok(())
    }

    /// Sets aside, for the time of a switch, each image region no image holds, so that no image
    /// opens nor takes one under the switch: `false` when an image holds its region, which holds the
    /// change. Whatever it answers, [`UploadRing::put_back_unused`] gives back those set aside when
    /// the ring did not switch. At the service point, by one thread.
    fn set_aside_unused(&self) -> bool {
        let mut images = self.regions.iter().take(widen(self.images));
        images.all(Region::set_aside)
    }

    /// Keeps what the sealed regions set aside took in their turn, for [`UploadRing::high_bytes`]: the
    /// new buffer never opens them from their seal, which reads it otherwise. At the service point.
    fn note_turns_set_aside(&self, backend: &dyn DeviceBackend, align: u64) {
        for (region, held) in (0_u32..self.images).zip(&self.regions) {
            if held.before_aside() == Some(u64::from(SEALED)) {
                // Unread, only the highest misses it.
                let _ = self.note_turn(backend, region, align);
            }
        }
    }

    /// For the tests: whether an image holds its region, which keeps the ring from changing.
    #[cfg(any(test, all(feature = "test-support", debug_assertions)))]
    pub fn held_by_an_image(&self) -> bool {
        let mut images = self.regions.iter().take(widen(self.images));
        images.any(|held| state_of(held.state.load(Ordering::Acquire)) == TAKEN)
    }

    /// Gives back the regions a change set aside, the ring not switched, each in its state before:
    /// nothing was taken from them. At the service point, by one thread.
    fn put_back_unused(&self) {
        for held in self.regions.iter().take(widen(self.images)) {
            // Only the service point changes a region set aside. Release: as its opening.
            if let Some(before) = held.before_aside() {
                held.state.store(before, Ordering::Release);
            }
        }
    }

    /// Whether `bytes` at `offset` of the ring's buffer may be written again before the
    /// submission: they lie in the open region `region`. The realization keeps the position
    /// of its slices, so this layer checks the region, never what it gave.
    ///
    /// # Errors
    ///
    /// `gpu.region_submitted` once the region is sealed; `gpu.out_of_bounds` for bytes outside
    /// the region.
    pub fn check_rewrite(&self, region: u32, offset: u64, bytes: u64) -> Result<(), GpuError> {
        let held = self.region(region)?;
        // Acquire: a seal read shows everything done before it (release).
        if !matches!(state_of(held.state.load(Ordering::Acquire)), OPEN | TAKEN) {
            return Err(GpuError::RegionSubmitted);
        }
        let region_bytes = self.region_bytes();
        let base = u64::from(region) * region_bytes;
        let end = base + region_bytes;
        let inside = offset >= base && offset.checked_add(bytes).is_some_and(|last| last <= end);
        if inside {
            Ok(())
        } else {
            Err(GpuError::OutOfBounds {
                what: "a rewrite of the upload ring",
            })
        }
    }
}

impl GpuDevice {
    /// Seals the regions in doubt (`DOUBTFUL`) behind a submission of nothing, made after what may
    /// read them, on every native queue, the main one waiting for the others: once the card reached
    /// it, nothing of them is read. The region of an image that still has a list to send stays in
    /// doubt: that list leaves later. A queue that does not take it leaves them all in doubt, for a
    /// later service point. At the service point, by one thread: one load per region without a
    /// doubt.
    fn prove_doubtful_regions(&self) {
        let ring = &self.objects.upload;
        let proved = |(region, held): &(u32, &Region)| {
            // Acquire: the doubt read shows what its image submitted.
            state_of(held.state.load(Ordering::Acquire)) == DOUBTFUL
                && (*region >= ring.images || !self.has_lists_to_send(*region))
        };
        let doubtful = || (0_u32..).zip(&*ring.regions).filter(proved);
        if doubtful().next().is_none() {
            return;
        }
        // Read before the submission: a region that comes to doubt after it is not proved by it.
        let regions: Vec<&Region> = doubtful().map(|(_, held)| held).collect();
        if let Some(value) = self.submit_after_everything() {
            for held in regions {
                held.seal_proved(value);
            }
        }
    }

    /// Opens `region` of the upload ring for an image, once the GPU reached, on the main
    /// queue, the value its last image was submitted at, and once no slice of its turn before
    /// is alive (the realization's proof); otherwise changes nothing and waits for nothing. A
    /// region open for its image already is left as it is, its position and its slices kept,
    /// without calling the realization. At the service point only, by one thread: one atomic
    /// load; for a region never submitted or sealed, one exchange, one indirect call (and, sealed,
    /// two readings of its seal, one indirect call that reads what the card reached and one that reads
    /// what its turn took, for [`UploadRing::high_bytes`]), and one store once it opened. The image
    /// about to be recorded opens its own ([`GpuDevice::hold_image_region`]).
    ///
    /// # Errors
    ///
    /// `gpu.out_of_bounds` for a region the ring has not; `gpu.usage_mismatch` for a
    /// background region, which this layer alone opens, at the service point; what the
    /// realization refused.
    pub fn begin_upload_region(&self, region: u32) -> Result<RegionOutcome, GpuError> {
        let objects = &self.objects;
        let held = objects.upload.region(region)?;
        if region >= objects.upload.images {
            return Err(GpuError::UsageMismatch {
                what: "the opening of a background region by an image",
            });
        }
        self.prove_doubtful_regions();
        self.open_image_region(region, held, OPEN)
    }

    /// Whether the image about to be recorded holds the image region `region`, so that all its
    /// uploads and its pushed data are taken from it: the region open already, else opened here, once
    /// the card reached the end of the image that held it before. An image never depends on a service
    /// point that ran between that end and its recording. `false`, and the service of the module asked:
    /// the card still reads the region, its end is not proved, the service point opens it or the ring
    /// changes at this very moment, or the realization refused to open it; the image is not to be
    /// recorded, its commands that take from the region would all be skipped. `false` too for a region
    /// that is not one of an image, the service not asked.
    /// By the thread of the image, once its cases are claimed: two loads for a region it holds already;
    /// else what [`GpuDevice::begin_upload_region`] costs; no wait, no allocation, no lock.
    pub fn hold_image_region(&self, region: u32) -> bool {
        let ring = &self.objects.upload;
        let held = match ring.region(region) {
            Ok(held) if region < ring.images => held,
            _ => return false,
        };
        // Its answer is read in the word: a region the service point opened meanwhile is as good.
        let _ = self.open_image_region(region, held, TAKEN);
        let holds = held.take_for_image() == TAKEN;
        if !holds {
            self.objects.ask_service();
        }
        holds
    }

    /// Opens the image region `region`, `held`, into the state `opened` (`OPEN`, or `TAKEN` for the
    /// image that opens it itself) once the card reached its seal; a region open already is left as it
    /// is. The image and the service point may come together: one exchange gives the opening to one of
    /// them, the other changes nothing. The card is asked before that exchange, so that a service point
    /// holds no region it would not open.
    ///
    /// # Errors
    ///
    /// What the realization refused: the region is back as it was.
    fn open_image_region(
        &self,
        region: u32,
        held: &Region,
        opened: u8,
    ) -> Result<RegionOutcome, GpuError> {
        let objects = &self.objects;
        let backend = self.backend_ref();
        // An image region is sealed on the main queue only.
        let main = objects.queues.native(QueueRole::Main);
        // Acquire: a seal read shows the value written before it (release).
        let word = held.state.load(Ordering::Acquire);
        let sealed = match state_of(word) {
            // Open already: its position and its slices stay.
            OPEN | TAKEN => return Ok(RegionOutcome::Opened),
            SEALED => true,
            IDLE => false,
            // Its end not proved yet, opened by another, or set aside by a change.
            _ => return Ok(RegionOutcome::NotYet),
        };
        if sealed {
            let wait = held.seal_wait(main);
            if backend.completed(wait.queue) < wait.value {
                return Ok(RegionOutcome::NotYet);
            }
        }
        #[cfg(test)]
        tests::stop_opening(tests::OpeningStop::BeforeExchange);
        // Acquire: the seal read again below is the one of this word.
        if held
            .state
            .compare_exchange(
                word,
                u64::from(OPENING),
                Ordering::AcqRel,
                Ordering::Acquire,
            )
            .is_err()
        {
            return Ok(RegionOutcome::NotYet);
        }
        #[cfg(test)]
        tests::stop_opening(tests::OpeningStop::Marked);
        let after = sealed.then(|| held.seal_wait(main));
        // What its turn took and refused, read once no other thread opens it, before the opening
        // forgets it.
        let noted = if sealed {
            objects
                .upload
                .note_turn(backend, region, self.upload_align())
        } else {
            Ok(())
        };
        let outcome = noted.and_then(|()| backend.open_upload_region(region, after));
        let next = if outcome == Ok(RegionOutcome::Opened) {
            held.forget_refusals();
            u64::from(opened)
        } else {
            word
        };
        // Release: a slice that reads the region open (acquire) finds it open in the
        // realization too. An image region is never leased: its word is its state.
        held.state.store(next, Ordering::Release);
        outcome
    }

    /// Gives back the image region `region` of an image lost before anything of it was submitted,
    /// its recorders ended: sealed at its seal before, reached already, as a lease dropped is, so
    /// that the next service point reads what it refused, and that it opens again from its start.
    /// Nothing for a region its image does not hold. Asks the service of the module, without
    /// which no one would grow the ring for an image that never leaves. By the thread of the
    /// image, once its cases are claimed: one compare-exchange, no wait, no allocation.
    pub fn abandon_upload_region(&self, region: u32) {
        let ring = &self.objects.upload;
        if region < ring.images
            && let Ok(held) = ring.region(region)
        {
            // Release: the service point that reads the seal reads the refusals counted before.
            let _ = held.state.compare_exchange(
                u64::from(TAKEN),
                u64::from(SEALED),
                Ordering::AcqRel,
                Ordering::Acquire,
            );
        }
        self.objects.ask_service();
    }

    /// Takes exactly `bytes` from the open region `region`, at an offset the realization aligns
    /// on `GpuLimits::upload_align_bytes`, and lends them to `write` for the time of the call,
    /// as an `UploadBytes`: `write` writes the bytes it sends, never reads them. No chunk is
    /// kept from one upload to the next. From any thread, without a lock; what it pays is in
    /// the documentation of the module.
    ///
    /// # Errors
    ///
    /// `gpu.upload_full` with the bytes asked and those left, nothing taken and `write` not
    /// called; `gpu.usage_mismatch` for a region not open; `gpu.out_of_bounds`.
    pub fn take_upload_chunk(
        &self,
        region: u32,
        bytes: u64,
        write: &mut dyn FnMut(&mut UploadBytes<'_>),
    ) -> Result<UploadChunk, GpuError> {
        self.take_upload_slice(region, u64::from(OPEN), bytes, bytes, write)
    }

    /// The taking common to every pass: exactly `bytes` from `region`, once its word is
    /// `expected`, the word the header of the pass says (an image region open, a background
    /// region leased under the number of its lease, so that a lease spent takes nothing from
    /// the lease after it). A
    /// pass without a region names an index outside the ring: the bounds check refuses it, and
    /// the refusal says so, on the path of the refusal only. A refusal for want of room counts
    /// `counted` bytes refused to the region: `bytes`, unless the caller counts its refusals
    /// itself (a send of a buffer of ranges, which counts what still waits once).
    ///
    /// # Errors
    ///
    /// Those of [`GpuDevice::take_upload_chunk`]; `gpu.usage_mismatch` for a pass without a
    /// region.
    pub(crate) fn take_upload_slice(
        &self,
        region: u32,
        expected: u64,
        bytes: u64,
        counted: u64,
        write: &mut dyn FnMut(&mut UploadBytes<'_>),
    ) -> Result<UploadChunk, GpuError> {
        let backend = self.backend_ref();
        self.objects
            .upload
            .take_slice(
                (region, expected),
                (bytes, counted),
                &mut |region, bytes| backend.upload_write(region, bytes, write),
            )
            .map(|offset| UploadChunk { offset, bytes })
    }

    /// The bytes the region `region` still has for whole slices, the next one on its step; no bound for
    /// a region the realization does not read. By the thread that gathers the image, its uploads over:
    /// what is left is for the pushed data of its tapes, taken at the encoding. One indirect call.
    pub fn upload_room(&self, region: u32) -> u64 {
        let Ok(taken) = self.backend_ref().upload_taken(region) else {
            return u64::MAX;
        };
        let taken = taken
            .checked_next_multiple_of(self.upload_align().max(1))
            .unwrap_or(u64::MAX);
        self.objects.upload.region_bytes().saturating_sub(taken)
    }

    /// Counts `bytes` of pushed data the region `region` has no room for, none of them taken yet: those
    /// of the tape refused, and of the tapes of its image counted before it. The ring grows for them as
    /// for an upload it refused.
    pub fn refuse_pushed(&self, region: u32, bytes: u64) {
        let ring = &self.objects.upload;
        if let Ok(held) = ring.region(region) {
            ring.count_refusal(held, bytes);
        }
    }

    /// Adds `bytes` to the bytes the region `region` refused for want of room since its
    /// opening: what a send of a buffer of ranges still holds after a refusal, counted once.
    /// On the path of a refusal only; nothing for a region outside the ring.
    pub(crate) fn add_refused_upload_bytes(&self, region: u32, bytes: u64) {
        if let Ok(held) = self.objects.upload.region(region) {
            // Relaxed: counts read at the service point, after the seal of the region.
            held.refused_bytes.fetch_add(bytes, Ordering::Relaxed);
        }
    }

    /// The service point of the upload ring, after the objects were served, by one thread:
    /// the buffer the ring left and its views given back once every queue passed them; the views of
    /// the buffer of the opening written once it is resident; the background regions
    /// not open in the current buffer opened, into the queue of the ready ones; then the
    /// change of the buffer, while no image takes from its region and no buffer waits for its return, in
    /// two service points: a new buffer made, of the size of the setting when `shrink` (a trim asked
    /// it), else of the size a sealed region that refused slices wanted, when it is larger; at the
    /// next one, once that buffer is resident, its views written and the ring switched to it.
    /// Returns whether a shrink stays asked (the ring still larger than the size of the setting),
    /// whether a buffer the ring left still waits for its return, whether it left at this point, and
    /// the bytes a shrink done here gave back. Off the frame; a change makes a buffer and retires one, and
    /// allocates nothing in this layer.
    pub(crate) fn serve_upload_ring(&self, shrink: bool) -> RingServed {
        let ring = &self.objects.upload;
        let backend = self.backend_ref();
        let none_leaving = self.give_back_left_buffer();
        let align = self.upload_align();
        self.show_opening_buffer();
        self.prove_doubtful_regions();
        ring.open_background(backend, self.objects.queues.native(QueueRole::Main), align);
        let current = ring.region_bytes();
        let shrinking = shrink && current > ring.set_bytes;
        ring.want_held_again(self.objects.budget.room_under_critical());
        let wanted = none_leaving
            .then(|| ring.wanted_bytes(backend, align))
            .flatten();
        let (shrink_left, shrunk_bytes) = match (wanted, ring.coming()) {
            (None, _) => (shrinking, 0),
            (Some(_), Some(coming)) => {
                let less = current
                    .saturating_sub(coming.region_bytes)
                    .saturating_mul(ring.region_count());
                let changed = self.switch_upload_buffer(coming, align);
                (
                    shrink && ring.region_bytes() > ring.set_bytes,
                    if changed { less } else { 0 },
                )
            }
            (Some(_), None) if shrinking => {
                // Refused, it is counted, and asked again.
                let _ = self.make_upload_buffer(ring.set_bytes, None);
                (true, 0)
            }
            (Some(wanted), None) => {
                // Relaxed: as `UploadRing::wanted_bytes`.
                let needed = ring.wanted.load(Ordering::Relaxed);
                if needed != 0 && ring.fit.fit(needed) <= current {
                    ring.note_at_most(needed);
                }
                if wanted > current {
                    let wanted = ring.fitted(wanted);
                    if wanted > current {
                        self.grow_upload_ring(wanted, current);
                    }
                }
                (false, 0)
            }
        };
        let leaving_waits = ring.leaves();
        RingServed {
            shrink_left,
            leaving_waits,
            just_left: leaving_waits && none_leaving,
            shrunk_bytes,
        }
    }

    /// Writes the views of the buffer of the opening at the first service point that finds it
    /// resident: from then on a shader reads the ring. A view refused is counted and said as a
    /// refused change is, and tried again at the next service point. Once done, one load.
    fn show_opening_buffer(&self) {
        let ring = &self.objects.upload;
        let backend = self.backend_ref();
        let native = ring.native();
        if ring.is_readable() || !backend.is_ready(native) {
            return;
        }
        let region_bytes = ring.region_bytes();
        let (serving, _) = ring.sets();
        match ring.views[serving].write(backend, native, region_bytes) {
            // Release: a span that reads the set in service (acquire) finds its views written.
            Ok(()) => ring
                .readable
                .store(readable_word(serving, region_bytes), Ordering::Release),
            Err(error) => ring.note_switch_refused(region_bytes, &error),
        }
    }

    /// Makes the buffer the ring grows to, from regions of `current` bytes towards `wanted`, under the
    /// budget: the measure the pressure reads plus the footprint of the new buffer stay under the critical
    /// threshold, the old buffer still counted until its return; past it, the size is brought to
    /// the largest that holds, on the steps of a region; not above `current`, nothing grows, the
    /// point is counted (`upload.growth_held`) and said once per run of such points (the size
    /// wanted, the size permitted, the budget), its size wanted kept for the service point that finds
    /// more room, and the refusal of the upload stays. A footprint the realization refuses is no budget: the change is counted
    /// refused ([`UploadRing::switch_refused`]), its size wanted kept. At the service point: two
    /// loads and a comparison, and a few footprints asked of the realization.
    fn grow_upload_ring(&self, wanted: u64, current: u64) {
        let ring = &self.objects.upload;
        let room = self.objects.budget.room_under_critical();
        let growth = self.growth_under(wanted, current, room, ring.fit.step);
        let whole = matches!(&growth, Ok(Growth::To { bytes, .. }) if *bytes == wanted);
        // Relaxed: as `UploadRing::wanted_bytes`.
        let needed = match ring.wanted.load(Ordering::Relaxed) {
            0 => 0,
            needed => ring.fitted(needed),
        };
        if wanted > needed && !whole {
            // A growth ahead of the need never takes the last of the memory, nor asks again a size
            // the realization refuses: given up, then what was
            // refused alone is looked at. A larger demand, or a refusal, wishes again.
            ring.ahead.store(0, Ordering::Relaxed);
            if needed > current {
                self.grow_upload_ring(needed, current);
            }
            return;
        }
        match growth {
            Ok(Growth::Held { permitted }) => {
                // Relaxed: counts written by the service point alone, read by the commands.
                ring.growth_held.fetch_add(1, Ordering::Relaxed);
                ring.note_none_larger();
                if !ring.growth_held_said.swap(true, Ordering::Relaxed) {
                    journal!(
                        warn,
                        GPU_CHANNEL,
                        t3dd_base::joined_text!(
                            "{} The upload ring did not grow to regions of {} bytes: {} bytes are left under the critical threshold of a budget of {} bytes, where regions of {} bytes at most hold, not above their {} bytes; an upload past a region stays refused (",
                            crate::model::error::codes::UPLOAD_FULL.as_str(),
                            "); raise ",
                            crate::GpuMemorySettings::CRITICAL_PERMILLE_NAME,
                            ", or load less at once"
                        ),
                        MEMORY_FULL,
                        wanted,
                        room,
                        self.memory_status().budget_bytes,
                        permitted,
                        current
                    );
                }
                // Kept apart: wanted again once the budget leaves more room, never at each service
                // point (`UploadRing::want_held_again`).
                ring.held.store(wanted, Ordering::Relaxed);
                ring.held_room.store(room, Ordering::Relaxed);
                ring.wanted.store(0, Ordering::Relaxed);
                ring.ahead.store(0, Ordering::Relaxed);
            }
            Ok(Growth::To { bytes, footprint }) => {
                // A point the budget did not hold ends the run of the held ones.
                ring.growth_held_said.store(false, Ordering::Relaxed);
                let made = self.make_upload_buffer(bytes, Some(footprint));
                if made.is_err() && wanted > needed && needed > current {
                    // The realization refused more than the need: the need alone, at once. Left to the
                    // next point, whoever is refused meanwhile would be at fault for a ring that grows.
                    self.grow_upload_ring(needed, current);
                }
            }
            Err((bytes, error)) => {
                ring.growth_held_said.store(false, Ordering::Relaxed);
                ring.note_switch_refused(bytes, &error);
            }
        }
    }

    /// The size of region the ring grows to from `current` towards `wanted` under `room`, the
    /// bytes left under the critical threshold, with the footprint of its buffer: `wanted` when
    /// its buffer holds there, else the largest that holds on steps of `step`, always under
    /// `wanted`: the room shared by the regions; when the realization rounds that buffer up (to
    /// the `Footprint::align` it gives, a page) or adds to it (a header, its fixed part), the
    /// room rounded down to that alignment, less that fixed part, shared again. When none above
    /// `current` holds, held: a size not above it, the largest the room lets a region take, the
    /// size the journal says permitted.
    ///
    /// # Errors
    ///
    /// The size whose footprint the realization refused, and its refusal.
    fn growth_under(
        &self,
        wanted: u64,
        current: u64,
        room: u64,
        step: u64,
    ) -> Result<Growth, (u64, GpuError)> {
        let ring = &self.objects.upload;
        let regions = ring.region_count().max(1);
        let footprint = |bytes: u64| {
            self.backend_ref()
                .footprint(ResourceDesc::Buffer(&ring.buffer_desc(bytes)))
                .map_err(|error| (bytes, error))
        };
        let taken = footprint(wanted)?.bytes;
        if taken < room {
            return Ok(Growth::To {
                bytes: wanted,
                footprint: taken,
            });
        }
        // The largest size on steps, under the size wanted, whose buffer of `total` bytes at
        // most the regions share.
        let below = wanted.saturating_sub(step);
        let most = |total: u64| (total / regions / step * step).min(below);
        let shared = most(room.saturating_sub(1));
        if shared <= current {
            return Ok(Growth::Held { permitted: shared });
        }
        let first = footprint(shared)?;
        if first.bytes < room {
            return Ok(Growth::To {
                bytes: shared,
                footprint: first.bytes,
            });
        }
        // What the realization does to the bytes of a buffer, read on that footprint: rounded up
        // to its alignment, plus a fixed part.
        let align = first.align.max(1);
        let rounded = shared
            .saturating_mul(regions)
            .checked_next_multiple_of(align)
            .unwrap_or(u64::MAX);
        let fixed = first.bytes.saturating_sub(rounded);
        let pages = room.saturating_sub(1).saturating_sub(fixed) / align * align;
        let paged = most(pages);
        if paged <= current {
            return Ok(Growth::Held { permitted: paged });
        }
        let second = footprint(paged)?.bytes;
        Ok(if second < room {
            Growth::To {
                bytes: paged,
                footprint: second,
            }
        } else {
            Growth::Held { permitted: current }
        })
    }

    /// One step of a change of the buffer of the ring to a new one of regions of the same size, as a
    /// trim or a growth changes it, whatever the regions of the images: the first makes the buffer,
    /// once the one it left before is given back; one after a service point, once the buffer is
    /// resident, switches to it. The conformance suite switches the realization to a ring of its own
    /// this way, and the layer names the buffer the realization serves after it, whatever the case
    /// saw. Returns whether the ring changed at this step, which is the realization's `Opened`. Off
    /// the frame, by the caller of the suite alone.
    #[cfg(any(test, feature = "conformance"))]
    pub(crate) fn renew_upload_buffer(&self) -> bool {
        let ring = &self.objects.upload;
        if let Some(coming) = ring.coming() {
            for held in ring.regions.iter().take(widen(ring.images)) {
                // Whatever an image took: its region is read as unused, and changes with the ring.
                let _ = held.state.compare_exchange(
                    u64::from(TAKEN),
                    u64::from(OPEN),
                    Ordering::AcqRel,
                    Ordering::Acquire,
                );
            }
            return self.switch_upload_buffer(coming, self.upload_align());
        }
        if self.give_back_left_buffer() {
            let _ = self.make_upload_buffer(ring.region_bytes(), None);
        }
        false
    }

    /// Gives back the views of the buffer the ring left, then that buffer, each once the realization
    /// says every queue passed it, with the bytes the budget took for it. A view leaves in two calls,
    /// as any view: a step that moved one forward asks the next service point, what only waits for
    /// the card asks nothing. Returns whether nothing waits any more.
    fn give_back_left_buffer(&self) -> bool {
        let ring = &self.objects.upload;
        let backend = self.backend_ref();
        if !ring.leaves() {
            return true;
        }
        let (mut moved, mut waits) = (false, false);
        for native in &ring.views[ring.sets().1].natives {
            // Relaxed, here and below: written and read by the service point alone.
            let word = native.load(Ordering::Relaxed);
            if word == NO_BUFFER {
                continue;
            }
            match backend.release(ring.slot_of(word)) {
                Ok(Released::Gone) => {
                    native.store(NO_BUFFER, Ordering::Relaxed);
                    moved = true;
                }
                Ok(Released::Nulled) => {
                    moved = true;
                    waits = true;
                }
                Err(_) => waits = true,
            }
        }
        let leaving = &ring.leaving;
        let word = leaving.slot.load(Ordering::Relaxed);
        if word != NO_BUFFER {
            // A buffer said nulled breaks the contract of the realization: it waits, never given
            // back on that word.
            if !waits && backend.release(ring.slot_of(word)) == Ok(Released::Gone) {
                self.objects
                    .budget
                    .give(leaving.bytes.load(Ordering::Relaxed));
                leaving.slot.store(NO_BUFFER, Ordering::Relaxed);
            } else {
                waits = true;
            }
        }
        if waits && moved {
            self.objects.ask_service();
        }
        !waits
    }

    /// Retires `slot`, a buffer the ring leaves or never served, after the views written on it, those
    /// of the set out of service, and keeps them until their return with the bytes the budget gives
    /// back then. A buffer the realization refuses to retire is kept until the device closes, never
    /// given back under a queue that may still read it; a view it refuses keeps its case, and the ring
    /// its buffer.
    fn leave_upload_buffer(&self, slot: NativeSlot, bytes: u64) {
        let ring = &self.objects.upload;
        let backend = self.backend_ref();
        for native in &ring.views[ring.sets().1].natives {
            // Relaxed, here and below: written and read by the service point alone.
            let word = native.load(Ordering::Relaxed);
            if word != NO_BUFFER {
                // Refused, its release says not yet: its case is never written again.
                let _ = backend.retire(ring.slot_of(word));
            }
        }
        if backend.retire(slot).is_err() {
            return;
        }
        ring.leaving.bytes.store(bytes, Ordering::Relaxed);
        ring.leaving.slot.store(slot_word(slot), Ordering::Relaxed);
    }

    /// Makes the buffer of regions of `bytes` the ring changes to at a later service point, once it is
    /// resident: the first step of a change. Made only while the change could go on: every
    /// background region ready (none leased, counted otherwise) and no slice of the current buffer
    /// alive. The budget takes its footprint now, asked of the realization when `measured` does not
    /// give it; the service is asked again. A new buffer the realization did not make is counted
    /// ([`UploadRing::switch_refused`]) and said in the journal once per run of refusals.
    ///
    /// # Errors
    ///
    /// What the realization refused; a change that waits is no error.
    fn make_upload_buffer(&self, bytes: u64, measured: Option<u64>) -> Result<(), GpuError> {
        let ring = &self.objects.upload;
        let backend = self.backend_ref();
        // On its way, however long a lease holds it: a look before that found none is over.
        ring.forget_none_larger();
        if ring.background_ready() < ring.background_regions() {
            // Relaxed: a count read by the commands.
            ring.switch_waiting.fetch_add(1, Ordering::Relaxed);
            return Ok(());
        }
        if !backend.upload_idle() {
            return Ok(());
        }
        let desc = ring.buffer_desc(bytes);
        let made = measured
            .map_or_else(
                || {
                    backend
                        .footprint(ResourceDesc::Buffer(&desc))
                        .map(|footprint| footprint.bytes)
                },
                Ok,
            )
            .and_then(|footprint| {
                backend
                    .create(&CreateRequest::Buffer {
                        desc: &desc,
                        at: None,
                        upload_ring: true,
                    })
                    .map(|slot| (slot, footprint))
            });
        match made {
            Ok((slot, footprint)) => {
                self.objects.budget.take(footprint);
                let coming = &ring.coming;
                // Relaxed: written and read by the service point alone.
                coming.region_bytes.store(bytes, Ordering::Relaxed);
                coming.footprint.store(footprint, Ordering::Relaxed);
                coming.slot.store(slot_word(slot), Ordering::Relaxed);
                self.objects.ask_service();
                Ok(())
            }
            Err(error) => {
                ring.note_switch_refused(bytes, &error);
                Err(error)
            }
        }
    }

    /// Changes the buffer of the ring to `new`, made at a service point before: the second step of a
    /// change, once `new` is resident and every background region is ready (none leased): they are
    /// taken out of their queue for the change, so that none is leased under it. Its views are
    /// written into the set of cases out of service, which no view holds and the card does not read;
    /// the regions no image holds are set aside, so that no image opens one nor takes a slice of
    /// the buffer that leaves, and what the sealed ones took is read; the realization switches once no
    /// slice of the current buffer lives;
    /// then the set in service changes, the old buffer and its views leave, the regions are never
    /// opened in the new one, their refusals forgotten; those open before the change are opened there at once, and the
    /// background regions too, what they took read on steps of `align`. While a lease, an image
    /// that takes from its region, a slice or the residency holds the change, `new` waits for the
    /// next service point, the regions set aside given back. A view or the switch refused by the
    /// realization leaves the ring on its current buffer: counted ([`UploadRing::switch_refused`]), said in the journal once per run of
    /// refusals, `new` and its views leaving. Returns whether the ring changed.
    fn switch_upload_buffer(&self, new: NewBuffer, align: u64) -> bool {
        let objects = &self.objects;
        let ring = &objects.upload;
        let backend = self.backend_ref();
        if !backend.is_ready(new.slot) {
            return false;
        }
        let background = ring.regions.len().saturating_sub(widen(ring.images));
        let mut taken_out = [0_u32; BACKGROUND_MOST];
        let mut count = 0;
        while count < background.min(BACKGROUND_MOST) {
            let Some(region) = ring.ready.pop() else {
                break;
            };
            taken_out[count] = region;
            count += 1;
        }
        let put_back = |regions: &[u32]| {
            for region in regions {
                // The queue holds every background region: it never refuses.
                let _ = ring.ready.push(*region);
            }
        };
        if count < background {
            put_back(&taken_out[..count]);
            ring.switch_waiting.fetch_add(1, Ordering::Relaxed);
            return false;
        }
        // Asked before the views are written: a switch that cannot open would leave them unused.
        if !backend.upload_idle() {
            put_back(&taken_out[..count]);
            return false;
        }
        let (_, other) = ring.sets();
        let switched = ring.views[other]
            .write(backend, new.slot, new.region_bytes)
            .and_then(|()| {
                if ring.set_aside_unused() {
                    ring.note_turns_set_aside(backend, align);
                    backend.switch_upload_ring(new.slot)
                } else {
                    Ok(RegionOutcome::NotYet)
                }
            });
        if switched != Ok(RegionOutcome::Opened) {
            ring.put_back_unused();
        }
        match switched {
            Ok(RegionOutcome::Opened) => {}
            // A slice or a region taken meanwhile: the buffer and its views wait for the next
            // service point.
            Ok(RegionOutcome::NotYet) => {
                put_back(&taken_out[..count]);
                return false;
            }
            Err(error) => {
                ring.note_switch_refused(new.region_bytes, &error);
                ring.coming.slot.store(NO_BUFFER, Ordering::Relaxed);
                self.leave_upload_buffer(new.slot, new.footprint);
                put_back(&taken_out[..count]);
                return false;
            }
        }
        let (old, old_taken) = (ring.native(), ring.taken());
        // Relaxed: written and read by the service point alone.
        ring.coming.slot.store(NO_BUFFER, Ordering::Relaxed);
        ring.serving.store(other, Ordering::Relaxed);
        ring.taken.store(new.footprint, Ordering::Relaxed);
        ring.region_bytes.store(new.region_bytes, Ordering::Relaxed);
        // Release: a resolution that reads the word (acquire) names the new buffer.
        ring.native.store(slot_word(new.slot), Ordering::Release);
        // Release: a span that reads the set in service (acquire) finds its views written.
        ring.readable
            .store(readable_word(other, new.region_bytes), Ordering::Release);
        self.leave_upload_buffer(old, old_taken);
        for (region, held) in (0_u32..).zip(&ring.regions) {
            held.forget_refusals();
            held.after.store(0, Ordering::Relaxed);
            held.queue.store(ON_MAIN, Ordering::Relaxed);
            // Release: published after the size and the buffer above. The number of its last
            // lease kept: no number ever comes back.
            let before = held.before_aside();
            let word = before.unwrap_or_else(|| held.state.load(Ordering::Acquire));
            let reopened = before == Some(u64::from(OPEN))
                && backend.open_upload_region(region, None) == Ok(RegionOutcome::Opened);
            let state = if reopened { OPEN } else { IDLE };
            held.state.store(with_state(word, state), Ordering::Release);
        }
        // The size wanted is consumed by the change: the refusals of the new buffer raise it.
        ring.wanted.store(0, Ordering::Relaxed);
        ring.ahead.store(0, Ordering::Relaxed);
        ring.held.store(0, Ordering::Relaxed);
        if new.region_bytes <= ring.set_bytes {
            // Back to the setting: the demands start again from it.
            ring.answered.store(0, Ordering::Relaxed);
        }
        ring.switched.fetch_add(1, Ordering::Relaxed);
        // A refusal, and a growth held, after this change are said again.
        ring.switch_refusal_said.store(false, Ordering::Relaxed);
        ring.growth_held_said.store(false, Ordering::Relaxed);
        ring.forget_none_larger();
        ring.open_background(backend, objects.queues.native(QueueRole::Main), align);
        true
    }
}

/// The lease of a background region of the upload ring, for the passes of a submission outside
/// an image: its passes upload into it, and the submission that receives it seals it on its
/// queue. Dropped without a submission, its region is sealed at its seal before, reached
/// already, and opens again at the next service point, its position back at zero, no batch
/// having read it. Neither `Copy` nor `Clone`. It holds the number of its lease: spent, by its
/// submission or by its drop, it touches the region no more, whoever leases it next.
pub struct BackgroundRegion<'d> {
    device: &'d GpuDevice,
    lease: Lease,
}

impl BackgroundRegion<'_> {
    /// The region of the passes of this lease, expected leased under its number: once the
    /// submission sealed it, an upload into it is refused (`gpu.usage_mismatch`), even through
    /// a copy of this value once the region is leased again.
    pub fn pass_region(&self) -> PassRegion {
        PassRegion::leased(self.lease.region, self.lease.word(LEASED))
    }

    /// Its lease: the index of its region in the ring, and its number.
    pub(crate) fn lease(&self) -> Lease {
        self.lease
    }
}

impl UploadRing {
    /// Whether `lease` holds its region now: neither given to a submission nor dropped, and no
    /// lease after it.
    pub(crate) fn is_live(&self, lease: Lease) -> bool {
        self.region(lease.region)
            .is_ok_and(|held| held.state.load(Ordering::Acquire) == lease.word(LEASED))
    }

    /// Gives `lease` to a submission: from now on no upload takes from it and no drop of the
    /// lease touches it. `false` when it does not hold its region.
    pub(crate) fn give_lease(&self, lease: Lease) -> bool {
        self.region(lease.region).is_ok_and(|held| {
            held.state
                .compare_exchange(
                    lease.word(LEASED),
                    lease.word(GIVEN),
                    Ordering::AcqRel,
                    Ordering::Acquire,
                )
                .is_ok()
        })
    }

    /// Takes `lease`, given, back to its holder: its submission was refused before anything
    /// was deposited, and the lease stays leased.
    pub(crate) fn take_lease_back(&self, lease: Lease) {
        if let Ok(held) = self.region(lease.region) {
            // A lease given and not deposited: no one else changes its word.
            let _ = held.state.compare_exchange(
                lease.word(GIVEN),
                lease.word(LEASED),
                Ordering::AcqRel,
                Ordering::Acquire,
            );
        }
    }

    /// Holds the region of `lease`, given to a submission that panicked, until its end is proved
    /// (`DOUBTFUL`). By the thread that submits the deposit.
    pub(crate) fn doubt_given(&self, lease: Lease) {
        if let Ok(held) = self.region(lease.region) {
            // Release: the service point that reads the doubt (acquire) finds the submission over.
            let _ = held.state.compare_exchange(
                lease.word(GIVEN),
                lease.word(DOUBTFUL),
                Ordering::AcqRel,
                Ordering::Acquire,
            );
        }
    }

    /// Seals the region of `lease`, given to a submission: at `value` of `queue` (`main` is the
    /// main queue) once submitted, so that it opens again once the card reached it; at its seal
    /// before, reached already, when `value` is `None` (the submission refused, its batch
    /// discarded, nothing read it). By the thread that submits the deposit, which alone holds
    /// the region given.
    pub(crate) fn seal_given(
        &self,
        lease: Lease,
        sealed: Option<(NativeQueue, u64)>,
        main: NativeQueue,
    ) {
        let Ok(held) = self.region(lease.region) else {
            return;
        };
        if held.state.load(Ordering::Acquire) != lease.word(GIVEN) {
            return;
        }
        if let Some((queue, value)) = sealed {
            // Relaxed: published by the release of the exchange below.
            held.after.store(value, Ordering::Relaxed);
            let queue = if queue == main { ON_MAIN } else { queue.0 };
            held.queue.store(queue, Ordering::Relaxed);
        }
        // Release: an opening that reads the seal (acquire) reads the value and the queue.
        let _ = held.state.compare_exchange(
            lease.word(GIVEN),
            lease.word(SEALED),
            Ordering::AcqRel,
            Ordering::Acquire,
        );
    }
}

impl core::fmt::Debug for BackgroundRegion<'_> {
    fn fmt(&self, f: &mut core::fmt::Formatter<'_>) -> core::fmt::Result {
        f.debug_struct("BackgroundRegion")
            .field("lease", &self.lease)
            .finish_non_exhaustive()
    }
}

impl Drop for BackgroundRegion<'_> {
    fn drop(&mut self) {
        let Ok(held) = self.device.objects.upload.region(self.lease.region) else {
            return;
        };
        // Still leased by this lease: no submission sealed it. Its seal before stays, reached
        // already: the next service point opens it again. A lease spent touches nothing.
        let unsealed = held.state.compare_exchange(
            self.lease.word(LEASED),
            self.lease.word(SEALED),
            Ordering::AcqRel,
            Ordering::Acquire,
        );
        if unsealed.is_ok() {
            self.device.objects.ask_service();
        }
    }
}

impl GpuDevice {
    /// Leases a background region of the upload ring ready now, for the passes of a
    /// submission outside an image: one take from the queue of the ready regions, no wait.
    ///
    /// # Errors
    ///
    /// `gpu.background_in_frame` on a thread of the image, before anything else;
    /// `gpu.path_blocked` when `gpu.upload.background_regions` is 0; `gpu.upload_region_busy`
    /// when none is ready (each leased, or waiting for its value), counted, and the service of
    /// the module asked.
    pub fn begin_background_region(&self) -> Result<BackgroundRegion<'_>, GpuError> {
        if let Some(thread) = image_thread() {
            return Err(GpuError::BackgroundInFrame { thread });
        }
        let ring = &self.objects.upload;
        let regions = ring.background_regions();
        if regions == 0 {
            return Err(GpuError::PathBlocked {
                capability: "background_upload",
                reason: t3dd_base::joined_text!(
                    crate::GpuUploadSettings::BACKGROUND_REGIONS_NAME,
                    " is 0"
                ),
            });
        }
        let Some(region) = ring.ready.pop() else {
            // Relaxed: a count read by the commands.
            ring.background_refused.fetch_add(1, Ordering::Relaxed);
            self.objects.ask_service();
            return Err(GpuError::UploadRegionBusy { regions });
        };
        let held = ring.region(region)?;
        // Release: an upload that reads it leased (acquire) finds it open in the realization,
        // as the opening that made it ready stored.
        // A number never used on the region: one past its last lease. The ready queue gives the
        // region to one thread at a time.
        let lease = Lease {
            region,
            number: number_of(held.state.load(Ordering::Acquire)).wrapping_add(1),
        };
        held.state.store(lease.word(LEASED), Ordering::Release);
        Ok(BackgroundRegion {
            device: self,
            lease,
        })
    }
}

/// Fixed (structure): the most background regions a change of the buffer takes out of their
/// queue at once, the upper bound of `gpu.upload.background_regions`.
const BACKGROUND_MOST: usize = UPLOAD_BACKGROUND_HIGHEST as usize;

impl core::fmt::Debug for UploadRing {
    fn fmt(&self, f: &mut core::fmt::Formatter<'_>) -> core::fmt::Result {
        f.debug_struct("UploadRing")
            .field("region_bytes", &self.region_bytes)
            .field("regions", &self.regions.len())
            .finish_non_exhaustive()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::backend::DeviceOptions;
    use crate::encode::tests::copy_tape;
    use crate::retire::tests::{device, refuse_past, serve_ring_steps};
    use crate::settings::memory::GpuUploadSettings;

    /// A writer that sends nothing.
    fn write_nothing(_: &mut UploadBytes<'_>) {}

    /// Takes 16 bytes from the region of `lease`, as a pass of the lease does.
    fn upload_into(device: &GpuDevice, lease: &BackgroundRegion<'_>) -> Result<(), GpuError> {
        upload_by(device, lease.pass_region(), 16)
    }

    /// Takes `bytes` from the region `region` names, as a pass with that region does.
    fn upload_by(device: &GpuDevice, region: PassRegion, bytes: u64) -> Result<(), GpuError> {
        device
            .take_upload_slice(
                region.index(),
                region.expected(),
                bytes,
                bytes,
                &mut write_nothing,
            )
            .map(|_| ())
    }

    /// A seal takes only an image region its image opened: a background region is refused, its
    /// word kept; an image region not open keeps its state. Fault seen failing: a seal that wrote
    /// any region sealed, a lease of a background region overwritten.
    #[test]
    fn a_seal_takes_only_an_open_image_region() {
        let device = device(&DeviceOptions::default());
        let ring = device.upload_ring();
        let point = TimelinePoint {
            role: QueueRole::Main,
            value: 1,
        };
        let word = |region: u32| {
            ring.region(region)
                .map(|held| held.state.load(Ordering::SeqCst))
                .unwrap_or_else(|error| panic!("a region: {error}"))
        };
        let background = ring.images;
        let before = word(background);
        assert!(matches!(
            ring.seal(background, point),
            Err(GpuError::UsageMismatch { .. })
        ));
        assert_eq!(word(background), before, "its word kept");
        assert_ne!(state_of(word(0)), OPEN, "not opened by an image");
        let before = word(0);
        assert_eq!(ring.seal(0, point), Ok(()));
        assert_eq!(word(0), before, "a region not open keeps its state");
        assert_eq!(
            device.begin_upload_region(0),
            Ok(RegionOutcome::Opened),
            "opened by its image"
        );
        assert_eq!(ring.seal(0, point), Ok(()));
        assert_eq!(state_of(word(0)), SEALED);
    }

    #[test]
    fn a_dropped_lease_opens_again_at_the_next_service_point() {
        let device = device(&DeviceOptions::default());
        let busy = |device: &GpuDevice| {
            matches!(
                device.begin_background_region(),
                Err(GpuError::UploadRegionBusy { regions: 1 })
            )
        };
        // Before the first service point, no background region is ready.
        assert!(busy(&device));
        device.serve_upload_ring(false);
        assert_eq!(device.upload_ring().background_ready(), 1);
        let Ok(lease) = device.begin_background_region() else {
            panic!("the background region opened by the service point is leased");
        };
        assert_eq!(upload_into(&device, &lease), Ok(()));
        // Leased: a second lease is refused, counted.
        assert!(busy(&device));
        assert_eq!(device.upload_ring().background_refused(), 2);
        let region = lease.pass_region();
        drop(lease);
        // Dropped without a submission: nothing uploads into it any more, and the next service
        // point opens it again.
        assert!(matches!(
            upload_by(&device, region, 16),
            Err(GpuError::UsageMismatch { .. })
        ));
        device.serve_upload_ring(false);
        let Ok(again) = device.begin_background_region() else {
            panic!("the region of the dropped lease opens again");
        };
        assert_eq!(upload_into(&device, &again), Ok(()));
        drop(again);
        // Without background regions, no upload outside an image.
        let mut options = DeviceOptions::default();
        options.objects.upload = GpuUploadSettings {
            background_regions: 0,
            ..options.objects.upload
        };
        assert!(matches!(
            crate::retire::tests::device(&options).begin_background_region(),
            Err(GpuError::PathBlocked {
                capability: "background_upload",
                ..
            })
        ));
    }

    /// A tape of the main queue on `region` that uploads 16 bytes and copies them into `to`.
    fn tape_by(
        device: &GpuDevice,
        region: PassRegion,
        to: crate::model::handles::BufferId,
    ) -> crate::tape::recorder::CommandTape {
        use crate::tape::format::BufferCopy;
        use crate::tape::recorder::PassHeader;

        let header = PassHeader::main(1, region);
        copy_tape(device, &header, |pass| {
            let from = pass
                .upload(16, &mut |_| {})
                .unwrap_or_else(|error| panic!("an upload of the lease: {error}"));
            pass.copy_buffer(&BufferCopy {
                from,
                to,
                to_offset: 0,
            });
        })
    }

    #[test]
    fn a_spent_lease_never_touches_the_next_one() {
        use crate::retire::tests::buffer_desc;
        use crate::submit::BackgroundSubmit;

        let device = device(&DeviceOptions::default());
        let to = device
            .create_buffer(&buffer_desc(64), None)
            .unwrap_or_else(|error| panic!("a buffer: {error}"));
        device.serve_upload_ring(false);
        // A submitted with its tape, and kept by its holder.
        let Ok(mut a) = device.begin_background_region() else {
            panic!("a lease A");
        };
        let a_region = a.pass_region();
        let tape = tape_by(&device, a_region, to);
        assert!(matches!(
            device.submit_background(QueueRole::Main, &[&tape], &[], Some(&mut a)),
            Ok(BackgroundSubmit::Submitted(_))
        ));
        // The card reached it: the next service point opens the region again, and B leases it.
        device.serve_upload_ring(false);
        let Ok(mut b) = device.begin_background_region() else {
            panic!("a lease B of the same region");
        };
        // A given again: refused before anything is encoded.
        assert!(matches!(
            device.submit_background(QueueRole::Main, &[], &[], Some(&mut a)),
            Err(GpuError::UsageMismatch {
                what: "a lease spent"
            })
        ));
        // A drops: B's region untouched, its upload passes; an upload by a copy of A's region
        // is refused.
        drop(a);
        assert_eq!(upload_into(&device, &b), Ok(()));
        assert!(matches!(
            upload_by(&device, a_region, 16),
            Err(GpuError::UsageMismatch {
                what: "an upload into a lease spent"
            })
        ));
        let tape = tape_by(&device, b.pass_region(), to);
        assert!(matches!(
            device.submit_background(QueueRole::Main, &[&tape], &[], Some(&mut b)),
            Ok(BackgroundSubmit::Submitted(_))
        ));
        // B's submission sealed it: B spent too.
        assert!(upload_into(&device, &b).is_err());
    }

    /// A change of the ring under a live slice makes no buffer: the background regions are put
    /// back, and the change comes at the next service point, the slice ended. Fault this test is
    /// made to see: the buffer made first, then retired without having served.
    #[test]
    fn a_change_under_a_live_slice_makes_no_buffer() {
        let device = device(&DeviceOptions::default());
        device.serve_upload_ring(false);
        let ring = device.upload_ring();
        refuse_past(&device, ring.region_bytes().saturating_mul(2));
        assert_eq!(device.begin_upload_region(0), Ok(RegionOutcome::Opened));
        let point = TimelinePoint {
            role: QueueRole::Main,
            value: 1,
        };
        let mut served = None;
        let taken = device.take_upload_chunk(0, 16, &mut |_| {
            // Sealed under its slice: no image region is open, so the ring may change.
            assert_eq!(ring.seal(0, point), Ok(()));
            served = Some(device.serve_upload_ring(false));
        });
        assert!(taken.is_ok());
        assert!(
            served.is_some_and(|served| !served.leaving_waits),
            "no buffer made, none to give back"
        );
        assert_eq!((ring.switched(), ring.switch_refused()), (0, 0));
        assert_eq!(
            ring.background_ready(),
            ring.background_regions(),
            "the regions put back"
        );
        serve_ring_steps(&device, false);
        assert_eq!(ring.switched(), 1, "changed once the slice ended");
    }

    /// Makes the ring of `device` want regions four times larger: a lease refused that much.
    fn wants_four_times(device: &GpuDevice) -> u64 {
        let past = device.upload_ring().region_bytes().saturating_mul(4);
        refuse_past(device, past);
        past
    }

    /// Fixed (test): a budget so large that it never holds a growth back.
    const OPEN_BUDGET: u64 = u64::MAX >> 8;

    /// The device `open` makes on `budget`, the budget set open first, its objects and its
    /// upload ring served once.
    fn budgeted_ring(
        budget: &'static AtomicU64,
        open: impl FnOnce(&'static AtomicU64) -> GpuDevice,
    ) -> GpuDevice {
        // Open before the device too, whose opening may read it.
        budget.store(OPEN_BUDGET, Ordering::SeqCst);
        let device = open(budget);
        serve_budget(&device, false);
        device
    }

    /// Sets the budget `budget` reads open, then serves the objects of `device` and its upload
    /// ring, shrunk when `shrink`.
    fn open_budget(device: &GpuDevice, budget: &AtomicU64, shrink: bool) {
        budget.store(OPEN_BUDGET, Ordering::SeqCst);
        serve_budget(device, shrink);
    }

    /// Serves the objects of `device`, which read the budget, and its upload ring by the steps of a
    /// change, shrunk when `shrink`.
    fn serve_budget(device: &GpuDevice, shrink: bool) {
        device.serve_objects();
        serve_ring_steps(device, shrink);
    }

    /// Sets the budget `budget` reads so that `room` bytes are left under the critical
    /// threshold of `device`, as its next service point reads it.
    fn leave_room(device: &GpuDevice, budget: &AtomicU64, room: u64) {
        use crate::settings::memory::{GpuMemorySettings, PERMILLE};

        let status = device.memory_status();
        let used = status.used_bytes.unwrap_or(status.taken_bytes);
        let critical = u64::from(GpuMemorySettings::default().critical_permille);
        budget.store(
            (used + room).saturating_mul(PERMILLE).div_ceil(critical),
            Ordering::SeqCst,
        );
        device.serve_objects();
    }

    /// [`leave_room`], then serves the upload ring of `device` by the steps of a change.
    fn leave_room_served(device: &GpuDevice, budget: &AtomicU64, room: u64) {
        leave_room(device, budget, room);
        serve_ring_steps(device, false);
    }

    #[test]
    fn a_growth_stays_under_the_budget() {
        use crate::retire::tests::device_with_budget;

        static BUDGET: AtomicU64 = AtomicU64::new(OPEN_BUDGET);
        let device = budgeted_ring(&BUDGET, device_with_budget);
        let ring = device.upload_ring();
        let set = ring.region_bytes();
        let regions = ring.region_count();
        // Room for regions twice as large, not four times: the ring grows to what holds.
        let wanted = wants_four_times(&device);
        leave_room_served(&device, &BUDGET, regions * set * 2 + 1);
        let grown = ring.region_bytes();
        assert!(grown >= set * 2 && grown < wanted, "{set} grew to {grown}");
        let status = device.memory_status();
        assert!(
            device.objects.budget.room_under_critical() > 0,
            "{status:?}"
        );
        assert_eq!(ring.growth_held(), 0);
        // No room for any growth: nothing grows, the point counted, the refusal still said. The
        // buffer the ring left given back first.
        serve_ring_steps(&device, false);
        let wanted = wants_four_times(&device);
        leave_room_served(&device, &BUDGET, 1);
        assert_eq!(ring.region_bytes(), grown);
        assert_eq!(ring.growth_held(), 1);
        assert!(wanted > grown);
    }

    #[test]
    fn a_growth_takes_the_largest_size_whose_footprint_holds() {
        use crate::retire::tests::device_with_budget_in_pages;

        /// Fixed (test): the page the footprints of the device are rounded up to.
        const PAGE: u64 = 1 << 16;
        static BUDGET: AtomicU64 = AtomicU64::new(OPEN_BUDGET);
        // Room for regions twice as large and a part of a page: the room shared by the regions
        // makes a buffer one page too large once rounded up; the room rounded down to the page,
        // regions twice as large hold, whatever part of a page is left, and nothing larger.
        for past_pages in [PAGE / 4, 3 * PAGE / 4] {
            let device = budgeted_ring(&BUDGET, |budget| device_with_budget_in_pages(budget, PAGE));
            let ring = device.upload_ring();
            let set = ring.region_bytes();
            let regions = ring.region_count();
            wants_four_times(&device);
            leave_room_served(&device, &BUDGET, regions * set * 2 + past_pages);
            assert_eq!(
                (ring.region_bytes(), ring.growth_held()),
                (set * 2, 0),
                "{past_pages} past whole pages"
            );
        }
    }

    /// An image that takes more than the share of its region makes the ring grow to twice its size,
    /// before anything is refused; one under the share leaves it. Fault seen failing: the growth
    /// after a refusal only. Fault not posed yet: a growth whatever the share taken.
    #[test]
    fn a_ring_grows_before_it_refuses() {
        use crate::retire::tests::reference;

        let device = device(&DeviceOptions::default());
        let ring = device.upload_ring();
        let set = ring.region_bytes();
        let share = set * u64::from(GpuUploadSettings::default().grow_permille) / PERMILLE;
        let align = device.upload_align();
        // One image takes `bytes` of its region, is over on the card, and the next one opens it.
        let turn = |bytes: u64| {
            assert_eq!(device.begin_upload_region(0), Ok(RegionOutcome::Opened));
            assert!(device.take_upload_chunk(0, bytes, &mut |_| {}).is_ok());
            let value = submit_image(&device, 0);
            reach(&device, value);
            assert_eq!(device.begin_upload_region(0), Ok(RegionOutcome::Opened));
            serve_ring_steps(&device, false);
            serve_ring_steps(&device, false);
            let main = device.queues().native(QueueRole::Main);
            let nothing = reference(&device).simulate_submission(main);
            let point = TimelinePoint {
                role: QueueRole::Main,
                value: nothing,
            };
            let _ = ring.seal(0, point);
            reach(&device, nothing);
        };
        turn(share / align * align);
        assert_eq!((ring.region_bytes(), ring.switched()), (set, 0));
        turn((share / align + 2) * align);
        assert_eq!((ring.region_bytes(), ring.switched()), (set * 2, 1));
        assert_eq!(ring.refused.load(Ordering::Relaxed), 0, "nothing refused");
    }

    /// A growth ahead of the need takes its whole size or nothing: a budget that holds only part of
    /// it is left to the resources, nothing held is said, since nothing was refused. Fault not posed
    /// yet: the largest size that holds taken, as after a refusal.
    #[test]
    fn a_growth_ahead_never_takes_the_last_of_the_memory() {
        use crate::retire::tests::device_with_budget;

        static BUDGET: AtomicU64 = AtomicU64::new(OPEN_BUDGET);
        let device = budgeted_ring(&BUDGET, device_with_budget);
        let ring = device.upload_ring();
        device.serve_upload_ring(false);
        let set = ring.region_bytes();
        assert_eq!(device.begin_upload_region(0), Ok(RegionOutcome::Opened));
        assert!(
            device
                .take_upload_chunk(0, set - 256, &mut write_nothing)
                .is_ok()
        );
        let value = submit_image(&device, 0);
        reach(&device, value);
        // Opened again: its turn is read.
        assert_eq!(device.begin_upload_region(0), Ok(RegionOutcome::Opened));
        // Room for regions half as large again, not twice.
        leave_room_served(&device, &BUDGET, ring.region_count() * (set + set / 2));
        assert_eq!((ring.region_bytes(), ring.switched()), (set, 0));
        assert_eq!(ring.growth_held(), 0, "nothing was refused");
    }

    /// A demand that goes on rising past a region that grew is refused once, then finds its room:
    /// the ring at least doubles at its second refusal. Fault not posed yet: the exact size asked at
    /// each refusal.
    #[test]
    fn a_rising_demand_is_not_refused_at_each_step() {
        let device = device(&DeviceOptions::default());
        let ring = device.upload_ring();
        // Opens the background region.
        device.serve_upload_ring(false);
        let set = ring.region_bytes();
        refuse_past(&device, set * 2);
        serve_ring_steps(&device, false);
        serve_ring_steps(&device, false);
        let grown = ring.region_bytes();
        assert!(grown >= set * 2 && grown < set * 3, "{grown}");
        refuse_past(&device, grown + 1);
        serve_ring_steps(&device, false);
        serve_ring_steps(&device, false);
        assert!(ring.region_bytes() >= grown * 2);
    }

    /// Twice the size does not hold in the budget, what was refused does: the ring takes what was
    /// refused, never all that is left. Fault not posed yet: the doubling taken for a need.
    #[test]
    fn a_refusal_takes_its_need_where_the_double_does_not_hold() {
        use crate::retire::tests::device_with_budget;

        static BUDGET: AtomicU64 = AtomicU64::new(OPEN_BUDGET);
        let device = budgeted_ring(&BUDGET, device_with_budget);
        let ring = device.upload_ring();
        refuse_past(&device, ring.region_bytes() * 2);
        serve_ring_steps(&device, false);
        serve_ring_steps(&device, false);
        let grown = ring.region_bytes();
        let past = grown + grown / 4;
        let need = wanted_region_bytes(0, past, 1, device.upload_align(), UPLOAD_BYTES_HIGHEST);
        refuse_past(&device, past);
        // The bytes in use read again, the larger ring counted.
        device.serve_objects();
        leave_room_served(&device, &BUDGET, ring.region_count() * (grown + grown / 2));
        assert_eq!((ring.region_bytes(), ring.growth_held()), (need, 0));
    }

    #[test]
    fn a_held_growth_says_the_size_permitted() {
        use crate::module::GPU_CHANNEL;
        use crate::module::tests::journal_lines_after;
        use crate::retire::tests::device_with_budget;

        static BUDGET: AtomicU64 = AtomicU64::new(OPEN_BUDGET);
        let device = budgeted_ring(&BUDGET, device_with_budget);
        let ring = device.upload_ring();
        let set = ring.region_bytes();
        let regions = ring.region_count();
        let align = device.upload_align();
        // A size of this test alone, then room for regions of half their size: held.
        let past = set * 5;
        refuse_past(&device, past);
        leave_room(&device, &BUDGET, regions * set / 2);
        let room = device.objects.budget.room_under_critical();
        let before = t3dd_journal::newest_sequence();
        device.serve_upload_ring(false);
        assert_eq!((ring.region_bytes(), ring.growth_held()), (set, 1));
        // The line names the size wanted and the largest the budget permits.
        let wanted = wanted_region_bytes(0, past, 1, align, UPLOAD_BYTES_HIGHEST);
        let permitted = (room - 1) / regions / align * align;
        assert!(permitted > 0 && permitted < set);
        let said = format!(
            "The upload ring did not grow to regions of {wanted} bytes: {room} bytes are left under the critical threshold of a budget of {} bytes, where regions of {permitted} bytes at most hold",
            BUDGET.load(Ordering::SeqCst)
        );
        assert_eq!(
            journal_lines_after(before, GPU_CHANNEL, &said)
                .unwrap_or_else(|error| panic!("the journal read: {error}")),
            1
        );
    }

    /// A growth the budget holds is made once the budget leaves more room, without another upload
    /// refused: a still scene sends nothing any more. Nothing is tried while the room stays the same.
    /// Fault seen failing: the size wanted forgotten with the growth held, the ring small for ever
    /// (request 196).
    #[test]
    fn a_held_growth_is_made_once_the_budget_frees_memory() {
        use crate::retire::tests::{device_with_budget, reference};

        static BUDGET: AtomicU64 = AtomicU64::new(OPEN_BUDGET);
        // The refusal in a background region, opened again at once; then in an image region
        // sealed at a value the card does not reach, which stays sealed.
        for sealed in [false, true] {
            let device = budgeted_ring(&BUDGET, device_with_budget);
            let ring = device.upload_ring();
            let set = ring.region_bytes();
            if sealed {
                let main = device.queues().native(QueueRole::Main);
                assert_eq!(device.begin_upload_region(0), Ok(RegionOutcome::Opened));
                assert!(matches!(
                    device.take_upload_chunk(0, set * 4, &mut |_| {}),
                    Err(GpuError::UploadFull { .. })
                ));
                let value = reference(&device).simulate_submission(main);
                let point = TimelinePoint {
                    role: QueueRole::Main,
                    value,
                };
                assert_eq!(ring.seal(0, point), Ok(()));
            } else {
                wants_four_times(&device);
            }
            // No room for any growth: the point held.
            leave_room_served(&device, &BUDGET, 1);
            assert_eq!(
                (ring.region_bytes(), ring.growth_held()),
                (set, 1),
                "sealed {sealed}"
            );
            let (growth, wanted) = ring.growth();
            assert_eq!(growth, RingGrowth::HeldByBudget, "sealed {sealed}");
            assert!(wanted >= set * 4 && growth.advice().is_some());
            // The room the same: not asked again.
            serve_ring_steps(&device, false);
            assert_eq!(ring.growth_held(), 1, "sealed {sealed}");
            // The budget open again, no upload refused since, the region maybe still sealed.
            open_budget(&device, &BUDGET, false);
            assert!(ring.region_bytes() >= set * 4, "sealed {sealed}");
            assert_eq!(
                (ring.switched(), ring.growth()),
                (1, (RingGrowth::Settled, 0))
            );
        }
    }

    #[test]
    fn a_change_reopens_the_held_growth_journal() {
        use crate::module::GPU_CHANNEL;
        use crate::module::tests::journal_lines_after;
        use crate::retire::tests::device_with_budget;

        static BUDGET: AtomicU64 = AtomicU64::new(OPEN_BUDGET);
        let device = budgeted_ring(&BUDGET, device_with_budget);
        let ring = device.upload_ring();
        let set = ring.region_bytes();
        let align = device.upload_align();
        // Grown once, its old buffer given back.
        refuse_past(&device, set * 2);
        serve_ring_steps(&device, false);
        serve_ring_steps(&device, false);
        let grown = ring.region_bytes();
        assert!(grown > set);
        // A size of this test alone, which the line of each held growth names.
        let past = grown * 3;
        let wanted = wanted_region_bytes(0, past, 1, align, UPLOAD_BYTES_HIGHEST);
        let said = format!("The upload ring did not grow to regions of {wanted} bytes");
        let before = t3dd_journal::newest_sequence();
        // A region refused `past`, then the budget leaves no room: the growth held.
        let held = || {
            refuse_past(&device, past);
            // The memory read again first: a buffer given back since leaves the measure.
            device.serve_objects();
            leave_room_served(&device, &BUDGET, 1);
        };
        held();
        assert_eq!((ring.growth_held(), ring.region_bytes()), (1, grown));
        // A return to the size of its setting ends the run: the next held growth is said again.
        open_budget(&device, &BUDGET, true);
        assert_eq!(ring.region_bytes(), set, "back to the size of its setting");
        serve_ring_steps(&device, false);
        held();
        assert_eq!(
            (ring.region_bytes(), ring.switched(), ring.growth_held()),
            (set, 2, 2)
        );
        assert_eq!(
            journal_lines_after(before, GPU_CHANNEL, &said)
                .unwrap_or_else(|error| panic!("the journal read: {error}")),
            2
        );
    }

    /// Opens every region of `device` whose image ended, as whoever opens the regions ahead of
    /// their images does.
    fn open_every_region(device: &GpuDevice) {
        for region in 0..device.upload_ring().regions() {
            assert!(device.begin_upload_region(region).is_ok());
        }
    }

    /// Submits the image of `region` of `device`: its region sealed at the value returned, which
    /// the card did not reach.
    fn submit_image(device: &GpuDevice, region: u32) -> u64 {
        let main = device.queues().native(QueueRole::Main);
        let value = crate::retire::tests::reference(device).simulate_submission(main);
        let point = TimelinePoint {
            role: QueueRole::Main,
            value,
        };
        assert_eq!(device.upload_ring().seal(region, point), Ok(()));
        value
    }

    /// The card reaches `value` on the main queue of `device`.
    fn reach(device: &GpuDevice, value: u64) {
        let main = device.queues().native(QueueRole::Main);
        crate::retire::tests::reference(device).simulate_progress(main, value);
    }

    /// Two images in flight, every other region open ahead of its image: a slice refused grows the
    /// ring once, the buffer the images read kept until the card passed them, the free region open
    /// again at once; then a trim brings the ring back, its regions open too. Fault seen failing: a
    /// region open and unused holds the change, the ring never grows and never goes back.
    #[test]
    fn a_ring_whose_free_regions_are_open_grows_once_then_goes_back() {
        let device = device(&DeviceOptions::default());
        let ring = device.upload_ring();
        assert!(ring.regions() > 2, "two images in flight, a region free");
        device.serve_upload_ring(false);
        open_every_region(&device);
        let set = ring.region_bytes();
        let past = set.saturating_mul(2);
        for region in [0, 1] {
            assert!(
                device
                    .take_upload_chunk(region, 16, &mut write_nothing)
                    .is_ok()
            );
        }
        assert!(matches!(
            device.take_upload_chunk(1, past, &mut write_nothing),
            Err(GpuError::UploadFull { .. })
        ));
        let _ = submit_image(&device, 0);
        let last = submit_image(&device, 1);
        serve_ring_steps(&device, false);
        assert_eq!(ring.switched(), 1, "the free region does not hold the ring");
        assert!(ring.region_bytes() >= past);
        assert!(
            device
                .take_upload_chunk(2, past, &mut write_nothing)
                .is_ok(),
            "the free region open in the new buffer"
        );
        // The card still reads the buffer that left: kept, whatever the service points.
        serve_ring_steps(&device, false);
        assert!(ring.leaves(), "never given back under an image in flight");
        reach(&device, last);
        let third = submit_image(&device, 2);
        reach(&device, third);
        for _ in 0..4 {
            serve_ring_steps(&device, false);
            open_every_region(&device);
        }
        assert!(!ring.leaves());
        assert_eq!(ring.switched(), 1, "one refusal, one growth");
        // Every region open and unused: a trim brings the ring back all the same.
        serve_ring_steps(&device, true);
        assert_eq!((ring.region_bytes(), ring.switched()), (set, 2));
    }

    /// What an image took is kept when the ring changes before the card ended it: its region leaves
    /// with the old buffer, never opened from its seal. Fault it catches: the sealed region left
    /// without its turn read, the highest level at zero.
    #[test]
    fn a_change_of_the_ring_keeps_the_level_of_a_sealed_region() {
        let device = device(&DeviceOptions::default());
        let ring = device.upload_ring();
        device.serve_upload_ring(false);
        let bytes = 3 * device.upload_align();
        assert!(device.hold_image_region(0));
        assert!(
            device
                .take_upload_chunk(0, bytes, &mut write_nothing)
                .is_ok()
        );
        let _ = submit_image(&device, 0);
        assert_eq!(device.begin_upload_region(0), Ok(RegionOutcome::NotYet));
        // Made at a first step, served at a later one, the card still reading the region.
        assert!((0..4).any(|_| device.renew_upload_buffer()), "changed");
        assert_eq!(ring.high_bytes(), bytes);
    }

    /// An image that takes from its region holds a change already prepared: its slice stays in the
    /// buffer served, until its seal. Fault seen failing: the region taken read as unused, the
    /// buffer changed under its slice.
    #[test]
    fn a_region_an_image_takes_from_holds_the_change() {
        let device = device(&DeviceOptions::default());
        let ring = device.upload_ring();
        device.serve_upload_ring(false);
        open_every_region(&device);
        refuse_past(&device, ring.region_bytes().saturating_mul(2));
        device.serve_upload_ring(false);
        assert!(ring.coming().is_some(), "the new buffer made");
        let served = ring.native();
        let chunk = device
            .take_upload_chunk(0, 16, &mut write_nothing)
            .unwrap_or_else(|error| panic!("a chunk: {error}"));
        serve_ring_steps(&device, false);
        assert_eq!((ring.switched(), ring.native()), (0, served));
        assert_eq!(ring.check_rewrite(0, chunk.offset, 16), Ok(()));
        let _ = submit_image(&device, 0);
        serve_ring_steps(&device, false);
        assert_eq!(ring.switched(), 1, "changed once the image left");
    }

    /// An image holds its region from its claim, before any slice: its pushed data, taken at the
    /// encoding, finds the ring as its claim did; a claim that falls during a change is refused
    /// whole and counted, as a slice then is. Faults seen failing: the claim that leaves the region
    /// unused, the ring changed under the image; the regions not set aside before the switch, a slice
    /// taken in the buffer that leaves.
    #[test]
    fn an_image_claimed_holds_the_ring_until_its_seal() {
        let device = device(&DeviceOptions::default());
        let ring = device.upload_ring();
        device.serve_upload_ring(false);
        open_every_region(&device);
        refuse_past(&device, ring.region_bytes().saturating_mul(2));
        device.serve_upload_ring(false);
        assert!(ring.coming().is_some(), "the new buffer made");
        // The instant of the change: nothing is taken of the buffer that leaves.
        assert!(ring.set_aside_unused());
        assert!(matches!(
            device.take_upload_chunk(0, 16, &mut write_nothing),
            Err(GpuError::UsageMismatch { .. })
        ));
        assert!(matches!(
            device.claim_image_cases(0),
            Err(GpuError::UsageMismatch { .. })
        ));
        ring.put_back_unused();
        assert_eq!(device.claim_image_cases(0), Ok(()));
        serve_ring_steps(&device, false);
        assert_eq!(ring.switched(), 0, "held by the image claimed");
        let _ = submit_image(&device, 0);
        serve_ring_steps(&device, false);
        assert_eq!(ring.switched(), 1);
    }

    /// Two images in preparation, the ring that grows for the first while the card still reads it:
    /// the image after them opens no region the card reads, the second keeps its slices until it
    /// leaves, then each opens its region in the larger buffer once the card is done with it, the
    /// buffer that left kept until then. Fault seen failing: the growth after a refusal only.
    #[test]
    fn a_ring_grows_between_two_images_while_the_card_reads_the_first() {
        let device = device(&DeviceOptions::default());
        let ring = device.upload_ring();
        device.serve_upload_ring(false);
        let set = ring.region_bytes();
        let takes = |region: u32, bytes: u64| {
            device
                .take_upload_chunk(region, bytes, &mut write_nothing)
                .is_ok()
        };
        // Past the share of a region, within the region: nothing is refused. The next image that
        // opens the region reads what that turn took.
        assert!(device.hold_image_region(0) && takes(0, set - 256));
        let before = submit_image(&device, 0);
        reach(&device, before);
        assert!(device.hold_image_region(0) && takes(0, 16));
        let first = submit_image(&device, 0);
        assert!(device.hold_image_region(1) && takes(1, 16));
        assert!(!device.hold_image_region(0), "the card still reads it");
        serve_ring_steps(&device, false);
        assert_eq!(ring.switched(), 0, "held by the second image");
        assert!(takes(1, 16), "its region still open");
        let second = submit_image(&device, 1);
        serve_ring_steps(&device, false);
        assert_eq!((ring.switched(), ring.region_bytes()), (1, set * 2));
        reach(&device, first);
        assert!(device.hold_image_region(0) && takes(0, set + 16));
        serve_ring_steps(&device, false);
        assert!(ring.leaves(), "the second image still reads the old buffer");
        reach(&device, second);
        assert!(device.hold_image_region(1) && takes(1, set + 16));
        serve_ring_steps(&device, false);
        assert!(!ring.leaves());
        assert_eq!(ring.refused.load(Ordering::Relaxed), 0, "nothing refused");
    }

    /// An image opens its own region once the card is done with the image that held it, no point of
    /// service between; while the card still reads it, or while the ring changes, the image is refused
    /// and the service asked, the region left as it was (request 162). Fault seen failing: a sealed region not
    /// set aside, opened by its image in the buffer that leaves.
    #[test]
    fn an_image_opens_the_region_the_card_is_done_with() {
        let device = device(&DeviceOptions::default());
        let ring = device.upload_ring();
        device.serve_upload_ring(false);
        let state = |region: u32| {
            ring.region(region)
                .map(|held| held.state.load(Ordering::SeqCst))
                .unwrap_or_else(|error| panic!("a region: {error}"))
        };
        assert!(device.hold_image_region(0), "never opened before");
        assert!(device.hold_image_region(0), "held already");
        let value = submit_image(&device, 0);
        assert!(!device.hold_image_region(0), "the card still reads it");
        assert_eq!(state(0), u64::from(SEALED), "left as it was");
        reach(&device, value);
        // The instant of a change: no region is opened under it, sealed or never opened.
        assert!(ring.set_aside_unused());
        assert!(!device.hold_image_region(0));
        assert!(!device.hold_image_region(1));
        ring.put_back_unused();
        assert_eq!((state(0), state(1)), (u64::from(SEALED), u64::from(IDLE)));
        assert!(device.hold_image_region(0), "open again");
        assert!(device.take_upload_chunk(0, 16, &mut write_nothing).is_ok());
        assert!(!ring.set_aside_unused(), "held by its image");
        ring.put_back_unused();
        // A background region, or none, is no region of an image.
        assert!(!device.hold_image_region(ring.regions()));
        assert!(!device.hold_image_region(u32::MAX));
    }

    /// Where a test stops the opening of an image region, to play there what another thread does.
    #[derive(Clone, Copy, PartialEq, Eq, Debug)]
    pub(super) enum OpeningStop {
        /// Its state read, the card found done with it, nothing marked yet.
        BeforeExchange,
        /// Marked as being opened, the realization not called yet.
        Marked,
    }

    /// What an opening plays, and where.
    type AtOpening = Option<(OpeningStop, Box<dyn FnOnce()>)>;

    std::thread_local! {
        /// What the next opening of this thread plays, once.
        static AT_OPENING: core::cell::RefCell<AtOpening> =
            const { core::cell::RefCell::new(None) };
    }

    /// Plays what the test left for the stop `at`, once.
    pub(super) fn stop_opening(at: OpeningStop) {
        let play = AT_OPENING.with_borrow_mut(|left| left.take_if(|(stop, _)| *stop == at));
        if let Some((_, play)) = play {
            play();
        }
    }

    /// A device whose region 0 the card is done with, a service point of it opening that region:
    /// what the image that comes at the stop `at` finds, its region held and the offset of its first
    /// slice, or none; and what the service point answers.
    fn image_during_an_opening(
        at: OpeningStop,
    ) -> (std::sync::Arc<GpuDevice>, Option<u64>, RegionOutcome) {
        let device = std::sync::Arc::new(device(&DeviceOptions::default()));
        device.serve_upload_ring(false);
        assert!(device.hold_image_region(0));
        let value = submit_image(&device, 0);
        reach(&device, value);
        let found = std::rc::Rc::new(core::cell::Cell::new(None));
        let (other, noted) = (std::sync::Arc::clone(&device), std::rc::Rc::clone(&found));
        AT_OPENING.set(Some((
            at,
            Box::new(move || {
                let ring = other.upload_ring();
                let first = other.hold_image_region(0).then(|| first_slice(&other));
                assert!(!ring.set_aside_unused(), "the change of the ring waits");
                ring.put_back_unused();
                noted.set(first);
            }),
        )));
        let outcome = device
            .begin_upload_region(0)
            .unwrap_or_else(|error| panic!("the opening: {error}"));
        (device, found.get(), outcome)
    }

    /// The offset of a slice taken from the region 0 of `device`.
    fn first_slice(device: &GpuDevice) -> u64 {
        device
            .take_upload_chunk(0, 16, &mut write_nothing)
            .map(|chunk| chunk.offset)
            .unwrap_or_else(|error| panic!("a slice: {error}"))
    }

    /// An image that opens its region while a point of service is about to: the point of service
    /// changes nothing, and the slices of the image stay its own. Fault seen failing: the opening
    /// without its exchange, the position of the region back at its start under a slice taken.
    #[test]
    fn an_image_before_the_service_point_keeps_its_region() {
        let (device, first, outcome) = image_during_an_opening(OpeningStop::BeforeExchange);
        let first = first.unwrap_or_else(|| panic!("the image holds its region"));
        assert_eq!(outcome, RegionOutcome::NotYet);
        assert_ne!(first_slice(&device), first, "two slices of one turn");
    }

    /// An image that comes while a point of service opens its region is refused, and the ring does
    /// not change; the next one goes. Fault seen failing: the opening without its exchange, the image
    /// that takes a slice before the region starts again.
    #[test]
    fn an_image_during_the_opening_of_its_region_is_refused() {
        let (device, first, outcome) = image_during_an_opening(OpeningStop::Marked);
        assert_eq!((first, outcome), (None, RegionOutcome::Opened));
        assert!(device.hold_image_region(0), "the next one goes");
    }

    /// An image lost before its submission gives its region back: what it refused grows the ring,
    /// and the region opens again from its start; a region its image took nothing from, or sealed,
    /// is left as it is. Fault seen failing: the region left taken, the ring held for good.
    #[test]
    fn a_region_abandoned_grows_the_ring_for_what_it_refused() {
        let device = device(&DeviceOptions::default());
        let ring = device.upload_ring();
        device.serve_upload_ring(false);
        open_every_region(&device);
        let past = ring.region_bytes().saturating_mul(2);
        assert!(matches!(
            device.take_upload_chunk(0, past, &mut write_nothing),
            Err(GpuError::UploadFull { .. })
        ));
        serve_ring_steps(&device, false);
        assert_eq!(ring.switched(), 0, "its image may still take from it");
        device.abandon_upload_region(0);
        // Taken by no image: still open.
        device.abandon_upload_region(1);
        assert!(device.take_upload_chunk(1, 16, &mut write_nothing).is_ok());
        let value = submit_image(&device, 1);
        device.abandon_upload_region(1);
        assert_eq!(
            device.begin_upload_region(1),
            Ok(RegionOutcome::NotYet),
            "its seal kept"
        );
        reach(&device, value);
        serve_ring_steps(&device, false);
        assert_eq!(ring.switched(), 1);
        open_every_region(&device);
        assert!(
            device
                .take_upload_chunk(0, past, &mut write_nothing)
                .is_ok()
        );
    }

    /// What an image was refused waits for a larger ring until a service point finds none: held by
    /// the budget, the refusal lasts; the budget open again, the ring grows and the word falls. A
    /// region that refused nothing waits for nothing. Fault seen failing: every refusal taken for
    /// one that waits, a pass that asks too much never at fault.
    #[test]
    fn a_refusal_waits_until_no_larger_ring_comes() {
        use crate::retire::tests::device_with_budget;

        static BUDGET: AtomicU64 = AtomicU64::new(OPEN_BUDGET);
        let device = budgeted_ring(&BUDGET, device_with_budget);
        let ring = device.upload_ring();
        let set = ring.region_bytes();
        // An image that asks twice a region, then is lost, the first refusal of its row at `since`.
        let refuse = |since: RingLook| {
            assert!(device.hold_image_region(0));
            assert!(!ring.has_refused(0) && !ring.makes_room(0, ring.look()));
            assert!(matches!(
                device.take_upload_chunk(0, set * 2, &mut write_nothing),
                Err(GpuError::UploadFull { .. })
            ));
            assert!(ring.has_refused(0));
            let waits = ring.makes_room(0, since);
            device.abandon_upload_region(0);
            waits
        };
        let first = ring.look();
        assert!(refuse(first), "no service point looked yet");
        leave_room_served(&device, &BUDGET, 1);
        assert_eq!((ring.region_bytes(), ring.growth_held()), (set, 1));
        assert!(!refuse(first), "the budget holds the ring");
        // A later row of refusals: no service point looked for it yet, nor said what memory is left.
        let later = ring.look();
        assert!(refuse(later), "an old look accuses no one");
        leave_room_served(&device, &BUDGET, 1);
        assert_eq!((ring.region_bytes(), ring.growth_held()), (set, 2));
        assert!(!refuse(later), "the budget holds it still");
        // The budget open again, a lease holds the change: the ring is to grow all the same.
        let held = device
            .begin_background_region()
            .unwrap_or_else(|error| panic!("a background region: {error}"));
        open_budget(&device, &BUDGET, false);
        assert_eq!(ring.region_bytes(), set, "the lease holds the change");
        assert!(refuse(later), "a larger ring is on its way");
        drop(held);
        open_budget(&device, &BUDGET, false);
        assert!(ring.region_bytes() >= set * 2);
    }

    #[test]
    fn a_background_region_that_refused_grows_the_ring() {
        let device = device(&DeviceOptions::default());
        device.serve_upload_ring(false);
        let ring = device.upload_ring();
        let set = ring.region_bytes();
        let past = set.saturating_mul(2);
        // Sealed by the drop of its lease at a value reached already: the next service point
        // opens the region again, and grows the ring for what it refused.
        refuse_past(&device, past);
        serve_ring_steps(&device, false);
        assert!(ring.region_bytes() >= past, "the ring grew for the refusal");
        assert_eq!(ring.switched(), 1);
    }

    #[test]
    fn the_grown_size_stays_under_its_bound() {
        // What the region took, what it refused, and the padding of each refused slice,
        // rounded up to the alignment: 100 + 50 + 2 × 63 = 276, so 5 steps of 64.
        assert_eq!(
            wanted_region_bytes(100, 50, 2, 64, UPLOAD_BYTES_HIGHEST),
            320
        );
        // A refusal larger than the upper bound gives the bound, not more.
        let past = UPLOAD_BYTES_HIGHEST + 1;
        assert_eq!(
            wanted_region_bytes(1, past, 1, 256, UPLOAD_BYTES_HIGHEST),
            UPLOAD_BYTES_HIGHEST
        );
        assert_eq!(
            wanted_region_bytes(u64::MAX, u64::MAX, u64::MAX, 256, UPLOAD_BYTES_HIGHEST),
            UPLOAD_BYTES_HIGHEST
        );
    }
}
