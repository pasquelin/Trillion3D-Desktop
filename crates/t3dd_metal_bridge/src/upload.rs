//! The upload ring of the boundary (`docs/design/gpu.md` §3.8, "anneau d'envoi"; F12 of the
//! audit: P30, P31, P32, P190).
//!
//! An [`UploadRing`] is a buffer marked "upload ring" (F6), of a kind the processor sees, cut into
//! regions, one per image in flight. The pointer to its memory is read once, at its making, by
//! `contents()`, and kept in an `AtomicPtr<u8>`: no mark `Sync` is posed for it, no message is
//! sent per slice. A region opens by [`UploadRing::begin_region`] only once the value it waits for
//! is reached (P32), never waiting; a recorder takes a slice of the open region by
//! [`UploadRing::upload_slice`], from any thread, and writes it without sharing anything. The
//! slices of one turn of a region never overlap, and none outlives the turn: each region holds
//! one atomic word, its state, its generation and the count of its live slices; a slice counts
//! itself in it while it lives, and the region opens again only once that count is zero. The
//! bytes of a slice are not initialized (a buffer is not cleared, and the page of `contents()`
//! says nothing of its first content): they are `MaybeUninit<u8>`, which safe Rust never reads
//! unwritten.

use core::mem::MaybeUninit;
use core::num::NonZeroUsize;
use core::sync::atomic::{AtomicPtr, AtomicU64, AtomicUsize, Ordering};

use crossbeam_utils::CachePadded;
use objc2::rc::Retained;
use objc2_metal::MTLBuffer;

use crate::BridgeError;
use crate::device::{BridgeDevice, DeviceId};
use crate::encode::APPLE_BUFFER_COPY_ALIGNMENT;
use crate::memory::{BufferDesc, MemoryKind, NativeObject, SharedBuffer, TextureFormat};
use crate::queue::NativeWait;
use crate::table::NativeSlot;

/// Fixed (standard), computed: the multiple of bytes every slice starts at, so that a slice may be
/// the source of any copy (§9): a copy between buffers starts at a multiple of
/// `APPLE_BUFFER_COPY_ALIGNMENT`, a copy from a buffer to a texture at a multiple of the bytes of
/// its pixel; the least common multiple of the first and of the pixel of every format admitted,
/// which a format added raises by itself. A slice is padded by less than this alignment.
const UPLOAD_SLICE_ALIGNMENT: usize =
    TextureFormat::texel_multiple(APPLE_BUFFER_COPY_ALIGNMENT) as usize;

// Every copy from a slice starts at a multiple of its own alignment; the alignment is told as a
// 32-bit count.
const _: () = assert!(
    (UPLOAD_SLICE_ALIGNMENT as u64).is_multiple_of(APPLE_BUFFER_COPY_ALIGNMENT)
        && TextureFormat::every_texel_divides(UPLOAD_SLICE_ALIGNMENT as u64)
        && UPLOAD_SLICE_ALIGNMENT <= u32::MAX as usize
);

/// The multiple of bytes every slice of an upload ring starts at (§3.8, F12): the least common
/// multiple of the alignment of a copy between buffers and of the pixel of every format the
/// boundary takes, computed on its table of formats, never written, so that a slice is the source
/// of any copy the boundary takes. The one source of the alignment of an upload on this path.
pub const fn upload_slice_alignment() -> u32 {
    UPLOAD_SLICE_ALIGNMENT as u32
}

/// Fixed (structure): the bits of the word of a region that count its live slices, its low half,
/// a word inside the crate that nothing writes outside it. Enough: a region whose count is full
/// (`u32::MAX` live slices) refuses a slice rather than overflow into its state, and only slices
/// forgotten without their end come near it.
const LIVE_BITS: u32 = u32::BITS;

/// Fixed (structure): the count of the live slices of a region, in its word.
const LIVE_MASK: u64 = (1 << LIVE_BITS) - 1;

/// Fixed (structure), computed: the bits of the word of a region that hold its state, above its
/// count: enough for its last state.
const STATE_BITS: u32 = (RegionState::Reopening as u64).ilog2() + 1;

/// Fixed (structure): the state of a region, in its word.
const STATE_MASK: u64 = ((1 << STATE_BITS) - 1) << LIVE_BITS;

/// Fixed (structure): where the generation of a region starts in its word, above its state; it
/// takes the bits left, and wraps.
const GENERATION_SHIFT: u32 = LIVE_BITS + STATE_BITS;

/// The state of a region, in its word.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
#[repr(u64)]
enum RegionState {
    /// Never opened: no slice is taken.
    Closed,
    /// Open for its turn: slices are taken.
    Open,
    /// Being opened again by `begin_region`, its position going back to its start: no slice is
    /// taken.
    Reopening,
}

/// The one atomic word of a region (§3.8, F12, P190): its state, its generation, and the count of
/// its live slices. The generation tells two turns apart, so that a compare-and-swap that read the
/// word of a turn before fails.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
struct RegionWord(u64);

impl RegionWord {
    /// The word of a region never opened: closed, of the first generation, no slice alive.
    const CLOSED: Self = Self((RegionState::Closed as u64) << LIVE_BITS);

    /// Its state. The bits of the state hold one value no state takes, which no word is ever
    /// given ([`RegionWord::CLOSED`], [`RegionWord::reopening`] and [`RegionWord::opened`] write
    /// a state, a count moves only the count): a build with debug assertions stops on it; any
    /// other reads it as closed.
    fn state(self) -> RegionState {
        let state = (self.0 & STATE_MASK) >> LIVE_BITS;
        debug_assert!(
            state <= RegionState::Reopening as u64,
            "a region word of no state: {state}"
        );
        if state == RegionState::Open as u64 {
            RegionState::Open
        } else if state == RegionState::Reopening as u64 {
            RegionState::Reopening
        } else {
            RegionState::Closed
        }
    }

    /// Its slices alive.
    fn live(self) -> u64 {
        self.0 & LIVE_MASK
    }

    /// One more live slice, on a region open: `None` on a region that is not, or whose count is
    /// full (slices forgotten without their end, past `u32::MAX`).
    fn one_more_live(self) -> Option<Self> {
        (self.state() == RegionState::Open && self.live() < LIVE_MASK).then_some(Self(self.0 + 1))
    }

    /// The word of the next turn, being opened, no slice alive: its generation one further.
    fn reopening(self) -> Self {
        let generation = (self.0 >> GENERATION_SHIFT).wrapping_add(1);
        Self((generation << GENERATION_SHIFT) | ((RegionState::Reopening as u64) << LIVE_BITS))
    }

    /// The same turn, open, no slice alive.
    fn opened(self) -> Self {
        Self((self.0 & !(STATE_MASK | LIVE_MASK)) | ((RegionState::Open as u64) << LIVE_BITS))
    }
}

/// A region of the ring: its word, and the bytes taken in its turn. Each holds a line of cache of
/// its own in the ring ([`CachePadded`], the size of the line of the target): the reopening of a
/// region, or the slices of another, never dirty the line the recorders of this one share.
#[derive(Debug)]
struct Region {
    /// Its [`RegionWord`].
    word: AtomicU64,
    /// The bytes taken in its turn.
    position: AtomicUsize,
}

/// A region full (`gpu.upload_full`): the slice asked is not taken; nothing else changes.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct UploadFull {
    /// The bytes asked.
    pub requested: usize,
    /// The bytes left in the region (none for a region past the ring's, or not open).
    pub remaining: usize,
}

impl UploadFull {
    /// The stable code of the refusal.
    pub fn code(&self) -> &'static str {
        "gpu.upload_full"
    }
}

/// What [`UploadRing::begin_region`] did.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum RegionOutcome {
    /// The region is open: empty, for a new turn; or, given no value, open already, as it was.
    Opened,
    /// The value it waits for is not reached yet, or a slice of the region lives: nothing changed,
    /// and nothing waited.
    NotYet,
}

/// A slice of a region of the ring, of bytes not initialized, for one recorder (F12, P190). It
/// counts itself among the live slices of its region while it lives: the region does not open
/// again under it.
#[derive(Debug)]
pub struct UploadSlice<'r> {
    bytes: &'r mut [MaybeUninit<u8>],
    offset: u64,
    /// Its place in the count of the live slices of its region, left at its end.
    _live: LiveSlice<'r>,
}

/// One live slice counted in the word of its region, from its count to its end: the count goes
/// down when this dies, whether the slice was taken or refused after its count.
#[derive(Debug)]
struct LiveSlice<'r>(&'r AtomicU64);

impl Drop for LiveSlice<'_> {
    /// Its region counts one live slice less. `Release`: the writes of its slice happen before
    /// the reopening of the region, whose compare-and-swap reads the count with `Acquire`. One
    /// atomic subtraction.
    #[inline]
    fn drop(&mut self) {
        self.0.fetch_sub(1, Ordering::Release);
    }
}

impl Drop for UploadSlice<'_> {
    /// Nothing of its own: its end is that of its fields, its bytes first, then its count in the
    /// word of its region. It is here so that no code can take a slice apart, which the compiler
    /// refuses for a type that has a `Drop`: its bytes never outlive its count (P190). No cost.
    #[inline]
    fn drop(&mut self) {}
}

impl UploadSlice<'_> {
    /// Its bytes, to write.
    pub fn bytes(&mut self) -> &mut [MaybeUninit<u8>] {
        self.bytes
    }

    /// Where it starts in the buffer of the ring, for the commands that read it.
    pub fn offset(&self) -> u64 {
        self.offset
    }
}

/// The upload ring of the boundary (F12): its buffer, the pointer to its memory, and the word and
/// the position of each region. `Send` and `Sync` by its fields: recorders take slices of it from
/// any thread.
#[derive(Debug)]
pub struct UploadRing {
    device: DeviceId,
    slot: NativeSlot,
    /// The buffer, held as long as the ring, never read: the pointer stays valid (P190).
    _buffer: SharedBuffer,
    /// The memory of the buffer, read once by `contents()`.
    base: AtomicPtr<u8>,
    /// The bytes of each region, a multiple of [`UPLOAD_SLICE_ALIGNMENT`].
    region_bytes: usize,
    /// Each region: its word, and the bytes taken in its turn, on its own line of cache.
    regions: Box<[CachePadded<Region>]>,
}

impl BridgeDevice {
    /// Makes an upload ring of `regions` regions (F6, F12): its buffer made by `desc`, which must
    /// carry the mark "upload ring" and a kind the processor sees, written by no GPU (both checked
    /// by F6 and here: `gpu.usage_mismatch`); the regions share its bytes, each a multiple of the
    /// alignment of a copy (`gpu.invalid_description` if one would be empty). The buffer is a slot
    /// of the table, resident from the next service point. Off the image: it allocates.
    pub fn create_upload_ring(
        &self,
        desc: &BufferDesc,
        regions: NonZeroUsize,
    ) -> Result<UploadRing, BridgeError> {
        if !desc.upload_ring || !matches!(desc.kind, MemoryKind::Upload | MemoryKind::DeviceVisible)
        {
            return Err(BridgeError::UsageMismatch);
        }
        let total = usize::try_from(desc.bytes).map_err(|_| BridgeError::OutOfBounds)?;
        let region_bytes = (total / regions) / UPLOAD_SLICE_ALIGNMENT * UPLOAD_SLICE_ALIGNMENT;
        if region_bytes == 0 {
            return Err(BridgeError::InvalidDescription);
        }
        let slot = self.create_buffer(desc)?;
        let buffer = self
            .table()
            .with_object(slot.rank(), |object| match object {
                Some(NativeObject::Buffer(buffer)) => {
                    Ok(SharedBuffer(Retained::clone(&buffer.native.0)))
                }
                _ => Err(BridgeError::NotLive),
            })?;
        // P190: the memory of a buffer the processor sees, read once.
        let base = buffer.0.contents().cast::<u8>().as_ptr();
        Ok(UploadRing {
            device: self.id(),
            slot,
            _buffer: buffer,
            base: AtomicPtr::new(base),
            region_bytes,
            regions: (0..regions.get())
                .map(|_| {
                    CachePadded::new(Region {
                        word: AtomicU64::new(RegionWord::CLOSED.0),
                        position: AtomicUsize::new(0),
                    })
                })
                .collect(),
        })
    }
}

impl UploadRing {
    /// The slot of its buffer, for the commands that read it, and for its release.
    pub fn slot(&self) -> NativeSlot {
        self.slot
    }

    /// The bytes of each region.
    pub fn region_bytes(&self) -> usize {
        self.region_bytes
    }

    /// Opens `region` for a new turn (F12, P32), once the GPU reached `after` (the value of the
    /// last submission that read the region's previous turn) and no slice of the region lives:
    /// its position goes back to its start. Not reached, or a slice alive:
    /// [`RegionOutcome::NotYet`], nothing changed, nothing waited. Refused for a device that is not
    /// the ring's (`gpu.wrong_device`), a region past the ring's (`gpu.out_of_bounds`), or a wait
    /// on a value not submitted (`gpu.wait_not_submitted`).
    ///
    /// No value (`after` is `None`) says the region was never sent: a region already open stays
    /// as it is, its position and its slices kept, and the call gives [`RegionOutcome::Opened`];
    /// a region never opened opens.
    ///
    /// The word of the region passes, by one compare-and-swap, from closed or open with no live
    /// slice to being opened again, of the next generation; the position goes back to zero; then
    /// the word is published open (`Release`). A slice counts itself live only on an open region,
    /// so no slice of a turn before lives when the position goes back to zero, and every slice of
    /// the new turn sees it there.
    ///
    /// Cost: one message to the event of the queue of `after`; one atomic read, one
    /// compare-and-swap and two stores. No allocation.
    pub fn begin_region(
        &self,
        device: &BridgeDevice,
        region: usize,
        after: Option<NativeWait>,
    ) -> Result<RegionOutcome, BridgeError> {
        if device.id() != self.device {
            return Err(BridgeError::WrongDevice);
        }
        let region = self.regions.get(region).ok_or(BridgeError::OutOfBounds)?;
        if let Some(wait) = after {
            device.timelines().check_wait(wait)?;
            if device.completed(wait.queue) < wait.value {
                return Ok(RegionOutcome::NotYet);
            }
        }
        // `Relaxed`: only the guess of the compare-and-swap, which reads it again.
        let word = RegionWord(region.word.load(Ordering::Relaxed));
        // No value: the region was never sent; open already, it stays as it is.
        if after.is_none() && word.state() == RegionState::Open {
            return Ok(RegionOutcome::Opened);
        }
        if word.state() == RegionState::Reopening || word.live() != 0 {
            return Ok(RegionOutcome::NotYet);
        }
        let reopening = word.reopening();
        // `Acquire`: the writes of every slice of the turn before, whose ends lowered the count
        // with `Release`, happen before the position goes back to zero.
        if region
            .word
            .compare_exchange(word.0, reopening.0, Ordering::Acquire, Ordering::Relaxed)
            .is_err()
        {
            return Ok(RegionOutcome::NotYet);
        }
        // `Relaxed`: published by the store of the word that opens the region.
        region.position.store(0, Ordering::Relaxed);
        region.word.store(reopening.opened().0, Ordering::Release);
        Ok(RegionOutcome::Opened)
    }

    /// A slice of `bytes` bytes of `region`, from any thread (F12, P190): counted live in the
    /// word of the region by one compare-and-swap, on a region open alone (`Acquire`); then taken
    /// by one compare-and-swap on the region's position, which moves only when the slice fits, so
    /// that a refusal never moves it (`gpu.upload_full`, with the bytes left; a region not open
    /// leaves none). Every slice starts at a multiple of the alignment of a copy. Its bytes are
    /// not initialized. Its end counts it out.
    ///
    /// Cost: one atomic read of the pointer; two compare-and-swaps, each after an atomic read
    /// (more only under contention); a comparison; at its end, one atomic subtraction. No message,
    /// no copy, no allocation.
    #[inline]
    pub fn upload_slice(&self, region: usize, bytes: usize) -> Result<UploadSlice<'_>, UploadFull> {
        let full = |remaining| UploadFull {
            requested: bytes,
            remaining,
        };
        let index = region;
        let region = self.regions.get(index).ok_or(full(0))?;
        let step = bytes
            .checked_next_multiple_of(UPLOAD_SLICE_ALIGNMENT)
            .ok_or(full(0))?;
        // `Acquire` on success: pairs with the `Release` of the store that opened the region, so
        // the position is read at zero or past it.
        region
            .word
            .try_update(Ordering::Acquire, Ordering::Relaxed, |word| {
                RegionWord(word).one_more_live().map(|word| word.0)
            })
            .map_err(|_| full(0))?;
        let live = LiveSlice(&region.word);
        let region_bytes = self.region_bytes;
        let start = region
            .position
            .try_update(Ordering::Relaxed, Ordering::Relaxed, |taken| {
                (step <= region_bytes.saturating_sub(taken)).then_some(taken + step)
            })
            .map_err(|taken| full(region_bytes.saturating_sub(taken)))?;
        // Inside the buffer: `index < regions`, `start + bytes <= region_bytes`, and the regions
        // fit in the buffer.
        let offset = index * region_bytes + start;
        let at = self
            .base
            .load(Ordering::Relaxed)
            .wrapping_add(offset)
            .cast::<MaybeUninit<u8>>();
        // SAFETY: P190 — `at` is inside the memory of the buffer, which `contents()` gave once,
        // non-null for a buffer the processor sees (the kind is checked at the making), and valid
        // on its whole length while the buffer lives: the ring holds it, and the slice borrows the
        // ring (its validity past that is not written in the page: the cautious way). The range
        // `offset..offset + bytes` is in the region, so in the buffer. Two live slices never
        // overlap: the compare-and-swap on the position gives each slice of a turn its own range;
        // the position goes back to zero only in `begin_region`, once it passed the one word of
        // the region (state, generation, live slices) from closed or open with no live slice to
        // being opened again, by a compare-and-swap, and before it publishes the word open
        // (`Release`); this slice counted itself live in that word on an open region (`Acquire`)
        // before it read the position, and is counted out only at its end: no slice of a turn
        // before lives when the position goes back to zero. The bytes may never have been written:
        // the slice is of `MaybeUninit<u8>`, which has no invalid value.
        let slice = unsafe { core::slice::from_raw_parts_mut(at, bytes) };
        Ok(UploadSlice {
            bytes: slice,
            offset: offset as u64,
            _live: live,
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::common::{options, paths};
    use crate::device::open;
    use crate::encode::{BufferToTexture, NativeBatch};
    use crate::epoch::BatchKind;
    use crate::memory::{BufferUsage, TextureDesc, TextureUsage};
    use crate::test_support::{Must, RaiseOnDrop, wait_until};
    use objc2_metal::MTLSharedEvent;

    /// The regions of the rings of the tests.
    const REGIONS: NonZeroUsize = match NonZeroUsize::new(2) {
        Some(regions) => regions,
        None => NonZeroUsize::MIN,
    };

    /// The bytes of the rings of the tests: two regions of 4 KiB.
    const RING_BYTES: u64 = 8192;

    /// The threads that take slices at once.
    const THREADS: usize = 8;

    /// The bytes of a slice of the tests, for the tests that take one slice at a time.
    const SLICE: usize = 8;

    fn ring_desc() -> BufferDesc {
        BufferDesc {
            bytes: RING_BYTES,
            kind: MemoryKind::Upload,
            usage: BufferUsage::COPY_SOURCE,
            upload_ring: true,
        }
    }

    /// A ring of the tests, each of its regions opened for its first turn.
    fn open_ring(device: &BridgeDevice) -> UploadRing {
        let ring = device.create_upload_ring(&ring_desc(), REGIONS).must();
        for region in 0..REGIONS.get() {
            assert_eq!(
                ring.begin_region(device, region, None),
                Ok(RegionOutcome::Opened)
            );
        }
        ring
    }

    /// A value submitted on the first queue of `device` and reached by the GPU: what a region waits
    /// for before it opens again.
    fn reached_value(device: &BridgeDevice) -> NativeWait {
        let queue = device.queue(0).must();
        let mut pool = device.create_pool(queue).must();
        let mut batches = vec![device.open_batch(&mut pool, BatchKind::Frame).must()];
        let mut spent = Vec::with_capacity(1);
        let value = device.submit(&mut batches, &[], &mut spent).must();
        // Under Metal 4, the feedback of the commit too: the parts are then free as they die.
        wait_until("the GPU never reached the value", || {
            device.completed(queue) >= value && device.timelines().feedback_up_to(queue, value)
        });
        NativeWait { queue, value }
    }

    /// `upload_region_never_reopens_under_a_live_slice` (F12, P190): a region never opened gives
    /// no slice; opened, while a slice of it lives, it does not open again even once its value is
    /// reached ([`RegionOutcome::NotYet`], its position kept); once the slice ends, it opens, and
    /// its first slice is at its start again. On each path.
    #[test]
    fn upload_region_never_reopens_under_a_live_slice() {
        for (adapter, api) in paths() {
            let opened = open(adapter, &options(api)).must();
            let device = &opened.device;
            let ring = device.create_upload_ring(&ring_desc(), REGIONS).must();
            assert_eq!(
                ring.upload_slice(0, SLICE).err(),
                Some(UploadFull {
                    requested: SLICE,
                    remaining: 0,
                }),
                "{api:?}: a region never opened"
            );
            assert_eq!(
                ring.begin_region(device, 0, None),
                Ok(RegionOutcome::Opened)
            );
            let live = ring.upload_slice(0, SLICE).must();
            let first = live.offset();
            let after = Some(reached_value(device));
            assert_eq!(
                ring.begin_region(device, 0, after),
                Ok(RegionOutcome::NotYet),
                "{api:?}: reopened under a live slice"
            );
            assert!(
                ring.upload_slice(0, SLICE).must().offset() > first,
                "{api:?}: its position moved"
            );
            drop(live);
            assert_eq!(
                ring.begin_region(device, 0, after),
                Ok(RegionOutcome::Opened),
                "{api:?}"
            );
            assert_eq!(
                ring.upload_slice(0, SLICE).must().offset(),
                first,
                "{api:?}"
            );
        }
    }

    /// `a_refused_slice_gives_its_count_back` (F12, P190): a slice refused by a region full gives
    /// its place in the count of the live slices back, as a slice that ends does: the region, its
    /// whole room taken and let go, then a slice refused, opens again once its value is reached,
    /// and its next slice is at its start. On each path.
    #[test]
    fn a_refused_slice_gives_its_count_back() {
        for (adapter, api) in paths() {
            let opened = open(adapter, &options(api)).must();
            let device = &opened.device;
            let ring = open_ring(device);
            let whole = ring.upload_slice(0, ring.region_bytes()).must();
            let first = whole.offset();
            drop(whole);
            assert_eq!(
                ring.upload_slice(0, SLICE).err(),
                Some(UploadFull {
                    requested: SLICE,
                    remaining: 0,
                }),
                "{api:?}: a region full"
            );
            let after = Some(reached_value(device));
            assert_eq!(
                ring.begin_region(device, 0, after),
                Ok(RegionOutcome::Opened),
                "{api:?}: the refused slice kept its count"
            );
            assert_eq!(ring.upload_slice(0, SLICE).must().offset(), first);
        }
    }

    /// The rounds of `begin_region_racing_a_slice_never_overlaps`: each holds a slice while the
    /// other thread tries at least one whole reopening, then takes a second slice. It bounds the
    /// reopenings tried under a live slice that the test sees, from below, at one per round.
    const RACE_ROUNDS: usize = 1000;

    /// The bytes of each slice of the race.
    const RACE_SLICE: usize = 64;

    /// The tries of the reopening thread the race waits for, counted once a slice is taken, so
    /// that one whole try runs under the slice: the try under way when the count is read may have
    /// begun before the slice, and the next begins after it.
    const TRIES_FOR_A_WHOLE_REOPENING: u64 = 2;

    /// `begin_region_racing_a_slice_never_overlaps` (F12, P190): one thread opens a region again
    /// and again, its value reached, while another, for [`RACE_ROUNDS`] rounds, waits for a
    /// reopening, takes a slice, waits until a whole reopening was tried after it, then takes a
    /// second slice: the two never overlap. A reopening that passed under the first slice would
    /// put the position back to the start of the region, and the second slice on the first: so no
    /// reopening passes while a slice lives. Every wait is for a fact, bounded only by the delay
    /// of a fault. On each path.
    #[test]
    fn begin_region_racing_a_slice_never_overlaps() {
        use core::sync::atomic::AtomicBool;
        for (adapter, api) in paths() {
            let opened = open(adapter, &options(api)).must();
            let device = &opened.device;
            let ring = open_ring(device);
            let after = Some(reached_value(device));
            let (tried, opens, done) =
                (AtomicU64::new(0), AtomicU64::new(0), AtomicBool::new(false));
            std::thread::scope(|scope| {
                scope.spawn(|| {
                    while !done.load(Ordering::Acquire) {
                        if ring.begin_region(device, 0, after) == Ok(RegionOutcome::Opened) {
                            opens.fetch_add(1, Ordering::AcqRel);
                        }
                        tried.fetch_add(1, Ordering::AcqRel);
                    }
                });
                let _done = RaiseOnDrop(&done);
                let slice = || {
                    let mut taken = None;
                    wait_until("no slice of an open region", || {
                        taken = ring.upload_slice(0, RACE_SLICE).ok();
                        taken.is_some()
                    });
                    taken.must()
                };
                for round in 0..RACE_ROUNDS {
                    let seen = opens.load(Ordering::Acquire);
                    wait_until("never opened again", || {
                        opens.load(Ordering::Acquire) > seen
                    });
                    let held = slice();
                    let before = tried.load(Ordering::Acquire);
                    wait_until("no reopening tried", || {
                        tried.load(Ordering::Acquire) >= before + TRIES_FOR_A_WHOLE_REOPENING
                    });
                    let second = slice();
                    let (a, b) = (held.offset(), second.offset());
                    let width = RACE_SLICE as u64;
                    assert!(
                        a + width <= b || b + width <= a,
                        "{api:?}: round {round}, slices at {a} and {b} overlap"
                    );
                }
            });
        }
    }

    /// `upload_slices_never_overlap` (P190): threads take slices of one region at once and fill
    /// each with their own byte; every slice is inside the region, aligned, and apart from every
    /// other; past the region, the slice is refused with what is left, and the
    /// position does not move. A ring not marked, or of memory the processor does not see or
    /// write (`Device`, `Readback`), is refused. On each path.
    #[test]
    fn upload_slices_never_overlap() {
        for (adapter, api) in paths() {
            let opened = open(adapter, &options(api)).must();
            let device = &opened.device;
            let unmarked = BufferDesc {
                upload_ring: false,
                ..ring_desc()
            };
            assert_eq!(
                device.create_upload_ring(&unmarked, REGIONS).err(),
                Some(BridgeError::UsageMismatch)
            );
            for unseen in [MemoryKind::Device, MemoryKind::Readback] {
                let unseen = BufferDesc {
                    kind: unseen,
                    ..ring_desc()
                };
                assert_eq!(
                    device.create_upload_ring(&unseen, REGIONS).err(),
                    Some(BridgeError::UsageMismatch),
                    "{api:?}: a ring the processor does not write is refused"
                );
            }
            let ring = open_ring(device);
            let region = 1;
            let sizes = [3, 16, 40, 1];
            let taken = std::thread::scope(|scope| {
                let workers: Vec<_> = (0..THREADS)
                    .map(|thread| {
                        let ring = &ring;
                        scope.spawn(move || {
                            let mark = u8::try_from(thread + 1).must();
                            let mut slices: Vec<_> = sizes
                                .iter()
                                .map(|bytes| ring.upload_slice(region, *bytes).must())
                                .collect();
                            for slice in &mut slices {
                                for byte in slice.bytes() {
                                    byte.write(mark);
                                }
                            }
                            slices
                                .iter_mut()
                                .map(|slice| (slice.offset(), slice.bytes().len()))
                                .collect::<Vec<_>>()
                        })
                    })
                    .collect();
                workers
                    .into_iter()
                    .flat_map(|worker| worker.join().must())
                    .collect::<Vec<_>>()
            });
            let start = (region * ring.region_bytes()) as u64;
            let end = start + ring.region_bytes() as u64;
            let mut ranges: Vec<_> = taken
                .iter()
                .map(|(offset, bytes)| {
                    assert_eq!(*offset % UPLOAD_SLICE_ALIGNMENT as u64, 0);
                    (*offset, *offset + *bytes as u64)
                })
                .collect();
            ranges.sort_unstable();
            assert!(ranges.iter().all(|(from, to)| *from >= start && *to <= end));
            assert!(
                ranges.windows(2).all(|pair| pair[0].1 <= pair[1].0),
                "{api:?}"
            );
            let refused = ring.upload_slice(region, ring.region_bytes());
            let UploadFull { remaining, .. } = refused.err().must();
            assert_eq!(
                ring.upload_slice(region, ring.region_bytes())
                    .err()
                    .map(|full| full.remaining),
                Some(remaining),
                "{api:?}: a refusal does not move the position"
            );
            assert!(ring.upload_slice(REGIONS.get(), 1).is_err());
        }
    }

    /// The alignment of a slice is a least common multiple, not the largest of its terms (§3.8):
    /// with the pixels of the formats admitted (4, 8 and 16 bytes), a start of 12 or of 3 bytes
    /// gives 48, where the largest would give 16 and miss a term; the alignment of today, 16, the
    /// one the boundary tells.
    #[test]
    fn slice_alignment_is_a_least_common_multiple() {
        assert_eq!(TextureFormat::texel_multiple(12), 48);
        assert_eq!(TextureFormat::texel_multiple(3), 48);
        assert_eq!(UPLOAD_SLICE_ALIGNMENT, 16);
        assert_eq!(
            upload_slice_alignment(),
            16,
            "the alignment told is the one applied"
        );
    }

    /// `upload_regions_hold_a_line_of_cache_each` (§3.8): no two regions of a ring share a line of
    /// cache, of the size the library gives for the target: the starts of two regions next to each
    /// other are a whole line apart, and each starts on a line. On each path.
    #[test]
    fn upload_regions_hold_a_line_of_cache_each() {
        let line = core::mem::align_of::<CachePadded<()>>();
        for (adapter, api) in paths() {
            let opened = open(adapter, &options(api)).must();
            let ring = opened
                .device
                .create_upload_ring(&ring_desc(), REGIONS)
                .must();
            let starts: Vec<usize> = ring
                .regions
                .iter()
                .map(|region| core::ptr::from_ref::<Region>(region).addr())
                .collect();
            assert!(
                starts.iter().all(|start| start % line == 0),
                "{api:?}: a region off its line"
            );
            assert!(
                starts.windows(2).all(|pair| pair[1] - pair[0] >= line),
                "{api:?}: two regions on one line of {line} bytes"
            );
        }
    }

    /// `upload_slice_feeds_a_wide_texture_copy` (§3.8): a slice is the source of a copy to a
    /// texture of the widest pixel, whatever was taken before
    /// it: a slice of three bytes, then one of a pixel of `Rgba32Float`, copied into a texture of
    /// one pixel. On each path.
    #[test]
    fn upload_slice_feeds_a_wide_texture_copy() {
        for (adapter, api) in paths() {
            let mut opened = open(adapter, &options(api)).must();
            let device = &opened.device;
            let ring = open_ring(device);
            let format = TextureFormat::Rgba32Float;
            let texture = device
                .create_texture(&TextureDesc {
                    width: 1,
                    height: 1,
                    format,
                    usage: TextureUsage::COPY_DESTINATION,
                    kind: MemoryKind::Device,
                })
                .must();
            opened.service.service(&opened.device).must();
            let device = &opened.device;
            let texel = format.texel_bytes();
            ring.upload_slice(0, 3).must();
            let slice = ring.upload_slice(0, usize::try_from(texel).must()).must();
            let mut pool = device.create_pool(device.queue(0).must()).must();
            let mut batch = device.open_batch(&mut pool, BatchKind::Frame).must();
            let copy = BufferToTexture {
                source: ring.slot(),
                source_offset: slice.offset(),
                bytes_per_row: texel,
                destination: texture,
                origin: [0, 0],
                extent: [1, 1],
            };
            assert_eq!(
                batch.copy_buffer_to_texture(device, &copy),
                Ok(()),
                "{api:?}"
            );
            pool.discard(batch).must();
        }
    }

    /// `upload_region_opens_only_after_its_value` (P32): a region open, given no value (never
    /// sent), stays as it is, its position kept; a region whose previous turn a batch in flight
    /// reads does not open, and nothing waits; once the GPU reached the value, it opens, and its
    /// first slice is at its start again. On each path.
    #[test]
    fn upload_region_opens_only_after_its_value() {
        for (adapter, api) in paths() {
            let opened = open(adapter, &options(api)).must();
            let device = &opened.device;
            let ring = open_ring(device);
            let first = ring.upload_slice(0, SLICE).must().offset();
            assert_eq!(
                ring.begin_region(device, 0, None),
                Ok(RegionOutcome::Opened),
                "{api:?}"
            );
            assert!(
                ring.upload_slice(0, SLICE).must().offset() > first,
                "{api:?}: an open region given no value moved"
            );
            let queue = device.queue(0).must();
            let mut pool = device.create_pool(queue).must();
            let batch: NativeBatch = device.open_batch(&mut pool, BatchKind::Frame).must();
            let event = batch.hold_on_gpu(device);
            let mut batches = vec![batch];
            let mut spent = Vec::with_capacity(1);
            let value = device.submit(&mut batches, &[], &mut spent).must();
            let after = Some(NativeWait { queue, value });
            assert_eq!(
                ring.begin_region(device, 0, after),
                Ok(RegionOutcome::NotYet),
                "{api:?}"
            );
            assert!(
                ring.upload_slice(0, SLICE).must().offset() > first,
                "{api:?}: not reopened"
            );
            event.setSignaledValue(1);
            wait_until("the GPU never reached the value", || {
                device.completed(queue) >= value
            });
            assert_eq!(
                ring.begin_region(device, 0, after),
                Ok(RegionOutcome::Opened)
            );
            assert_eq!(
                ring.upload_slice(0, SLICE).must().offset(),
                first,
                "{api:?}"
            );
            pool.recycle(spent.pop().must()).must();
        }
    }
}
