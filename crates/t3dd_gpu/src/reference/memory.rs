//! The objects of a device of the reference backend: the part of the contract that makes,
//! retires and releases them (its proof is in `retire.rs`), its upload ring, and what a test
//! drives in place of a GPU: the values submitted and reached on each native queue, and the
//! budget the system gives. Its service point is one call to the part that reads back, which
//! frees the abandoned cases whose writer is done and the native objects of the rings given
//! back.
//!
//! **The upload ring.** Each region holds one atomic word: its state, its generation and the
//! count of its live slices, so that the opening and the taking of a slice see one another
//! through one compare-exchange. The opening moves the word from closed or of a turn before,
//! with no live slice, to reopening, sets the position back to zero, then publishes it open;
//! a slice raises the count only on a region open in the current generation, takes its
//! position by a compare-exchange, and lowers the count at its end: no slice of a turn before
//! is alive when the position goes back to zero. The bytes are processor memory set to zero
//! at the opening, off the frame, lent to the writer under a lock as an `UploadBytes`, which
//! writes only initialized bytes, so that they read back as bytes. The reference backend alone
//! takes it, never a shipped game (option `reference-backend`).

use core::num::NonZeroU32;
use core::sync::atomic::{AtomicU32, AtomicU64, Ordering};
use std::sync::Mutex;

use t3dd_base::sync::MutexThroughPoison;

use crate::backend::objects::{
    CreateRequest, Footprint, MemoryReading, NativeQueue, NativeSlot, NativeTableReading,
    NativeWait, NotYet, ObjectBackend, RegionOutcome, Released, ResourceDesc, ServiceNote,
};
use crate::memory::upload_bytes::UploadBytes;
use crate::memory::upload_ring::RegionFit;
use crate::model::capability::{GpuCapabilities, GpuLimits, widen_limit};
use crate::model::error::GpuError;
use crate::model::handles::{BindIndex, SamplerIndex};
use crate::queue::QueueMap;
use crate::reference::open::ReferenceDevice;
use crate::reference::retire::{CaseContent, ReferenceObjects};
use crate::retire::widen;
use crate::settings::memory::{ObjectOptions, ObjectSizes};

/// The number of the next device of the reference backend, in the process: what tells the
/// slots of two devices apart.
static NEXT_DEVICE: AtomicU32 = AtomicU32::new(1);

/// Fixed (structure): the bits of the count of the live slices in the word of a region.
const LIVE_MASK: u64 = 0xffff_ffff;
/// Fixed (structure): where the state starts in the word of a region, after the count.
const RING_STATE_SHIFT: u32 = 32;
/// Fixed (structure): the bits of the state, once shifted.
const RING_STATE_MASK: u64 = 0xff;
/// Fixed (structure): where the generation starts in the word of a region, after the state.
const GENERATION_SHIFT: u32 = 40;
/// Fixed (structure): a region never opened, or not open.
const CLOSED: u64 = 0;
/// Fixed (structure): a region open to its slices.
const OPENED: u64 = 1;
/// Fixed (structure): a region whose position is being set back to zero.
const REOPENING: u64 = 2;

/// The word of a region of `state` and `generation`, no slice alive.
fn ring_word(state: u64, generation: u64) -> u64 {
    state << RING_STATE_SHIFT | generation << GENERATION_SHIFT
}

/// The state in the word of a region.
fn ring_state(word: u64) -> u64 {
    word >> RING_STATE_SHIFT & RING_STATE_MASK
}

/// The generation in the word of a region; it wraps, only its change matters.
fn ring_generation(word: u64) -> u64 {
    word >> GENERATION_SHIFT
}

/// The upload ring of a device of the reference backend: see the module.
pub(super) struct ReferenceRing {
    /// The bytes of a region of the current ring: changed only with the ring, every region
    /// reopening.
    region_bytes: AtomicU64,
    /// The last buffer made with the mark of the upload ring, and its bytes: the only one a
    /// switch takes.
    marked: Mutex<Option<(NativeSlot, u64)>>,
    /// The buffer the slices come from: the first one marked, then the one switched to last;
    /// never switched to again.
    serving: Mutex<Option<NativeSlot>>,
    /// The step of the offsets of its slices: `GpuLimits::upload_align_bytes` of its profile.
    align: u64,
    /// Per region: its state, its generation, the count of its live slices.
    words: Box<[AtomicU64]>,
    /// Per region: the bytes taken from its start.
    positions: Box<[AtomicU64]>,
    /// Per region: its word before a switch moved it to reopening, to put back when another
    /// region has a live slice.
    before: Box<[AtomicU64]>,
    /// The bytes of the ring, set to zero at its opening.
    bytes: Mutex<Box<[u8]>>,
}

impl core::fmt::Debug for ReferenceRing {
    fn fmt(&self, f: &mut core::fmt::Formatter<'_>) -> core::fmt::Result {
        f.debug_struct("ReferenceRing")
            .field("region_bytes", &self.region_bytes.load(Ordering::Relaxed))
            .field("regions", &self.words.len())
            .finish_non_exhaustive()
    }
}

/// A live slice: its end lowers the count of its region, even when the writer panics.
struct LiveSlice<'r>(&'r AtomicU64);

impl Drop for LiveSlice<'_> {
    fn drop(&mut self) {
        // Release: the writes into the slice happen before an opening that reads the count
        // at zero (acquire).
        self.0.fetch_sub(1, Ordering::Release);
    }
}

impl ReferenceRing {
    /// The ring of a device sized by `sizes`: one region per image in flight, then the
    /// background regions, all of one size, the one the layer fits to `limits` (`RegionFit`), its
    /// bytes set to zero now, off the frame.
    fn new(sizes: &ObjectSizes, limits: &GpuLimits) -> Self {
        let count = sizes
            .images_in_flight
            .saturating_add(sizes.upload_background_regions);
        let regions = widen(count);
        let region_bytes = RegionFit::of(limits).fit(sizes.upload_bytes_per_image);
        let bytes = region_bytes.saturating_mul(u64::from(count));
        Self {
            region_bytes: AtomicU64::new(region_bytes),
            marked: Mutex::new(None),
            serving: Mutex::new(None),
            align: widen_limit(limits.upload_align_bytes),
            words: (0..regions)
                .map(|_| AtomicU64::new(ring_word(CLOSED, 0)))
                .collect(),
            positions: (0..regions).map(|_| AtomicU64::new(0)).collect(),
            before: (0..regions).map(|_| AtomicU64::new(0)).collect(),
            bytes: Mutex::new(
                vec![0; usize::try_from(bytes).unwrap_or(usize::MAX)].into_boxed_slice(),
            ),
        }
    }

    /// The word and the position of `region`, or `gpu.out_of_bounds`.
    fn region(&self, region: u32) -> Result<(&AtomicU64, &AtomicU64), GpuError> {
        let index = widen(region);
        match (self.words.get(index), self.positions.get(index)) {
            (Some(word), Some(position)) => Ok((word, position)),
            _ => Err(GpuError::OutOfBounds {
                what: "a region of the upload ring",
            }),
        }
    }

    /// Opens `region` again when no slice of it is alive: see the module.
    fn reopen(&self, region: u32) -> Result<RegionOutcome, GpuError> {
        let (word, position) = self.region(region)?;
        let current = word.load(Ordering::Acquire);
        if current & LIVE_MASK != 0 || ring_state(current) == REOPENING {
            return Ok(RegionOutcome::NotYet);
        }
        let generation = ring_generation(current);
        // Acquire on success: the end of every slice of the turn before (its release
        // subtraction) happens before the position is set back to zero. A slice taken
        // meanwhile changed the word: the exchange fails, and nothing changes.
        if word
            .compare_exchange(
                current,
                ring_word(REOPENING, generation),
                Ordering::Acquire,
                Ordering::Relaxed,
            )
            .is_err()
        {
            return Ok(RegionOutcome::NotYet);
        }
        // Relaxed: no slice can be taken while the word says reopening, and the release store
        // below publishes this zero to every slice of the new turn.
        position.store(0, Ordering::Relaxed);
        // Release: a slice that raises the count on this word (acquire) sees the position at
        // zero.
        word.store(
            ring_word(OPENED, generation.wrapping_add(1)),
            Ordering::Release,
        );
        Ok(RegionOutcome::Opened)
    }

    /// Opens `region`, never submitted: as `reopen` the first time; a region open already
    /// stays as it is, its position kept.
    fn open_once(&self, region: u32) -> Result<RegionOutcome, GpuError> {
        let (word, _) = self.region(region)?;
        // Relaxed: only the state is read, to leave an open region alone; `reopen` orders
        // what it changes itself.
        if ring_state(word.load(Ordering::Relaxed)) == OPENED {
            return Ok(RegionOutcome::Opened);
        }
        self.reopen(region)
    }

    /// Takes a slice of `bytes` of the open region `region`, lends it to `write`, and returns
    /// its offset: see the module.
    pub(super) fn write(
        &self,
        region: u32,
        bytes: u64,
        write: &mut dyn FnMut(&mut UploadBytes<'_>),
    ) -> Result<u64, GpuError> {
        let (word, position) = self.region(region)?;
        let mut current = word.load(Ordering::Relaxed);
        loop {
            if ring_state(current) != OPENED {
                return Err(GpuError::UsageMismatch {
                    what: "a slice of a region not open",
                });
            }
            if current & LIVE_MASK == LIVE_MASK {
                return Err(GpuError::OutOfBounds {
                    what: "the live slices of a region",
                });
            }
            // Acquire: the slice sees the position its opening set back to zero (published
            // with release). The exchange holds only on a region open in this generation.
            match word.compare_exchange_weak(
                current,
                current + 1,
                Ordering::Acquire,
                Ordering::Relaxed,
            ) {
                Ok(_) => break,
                Err(now) => current = now,
            }
        }
        let live = LiveSlice(word);
        // Relaxed: the count, raised with acquire, orders this read after the opening that
        // published the size (a switch changes it only with every region reopening).
        let region_bytes = self.region_bytes.load(Ordering::Relaxed);
        let base = u64::from(region) * region_bytes;
        let mut taken = position.load(Ordering::Relaxed);
        let (start, end) = loop {
            // The offset in the ring's buffer is a multiple of the step, whatever the base of
            // the region.
            let start = (base + taken).next_multiple_of(self.align) - base;
            let Some(end) = start.checked_add(bytes).filter(|&end| end <= region_bytes) else {
                return Err(GpuError::UploadFull {
                    asked: bytes,
                    left: region_bytes.saturating_sub(start.min(region_bytes)),
                });
            };
            // Relaxed: the count, raised with acquire, already orders this slice after the
            // opening; the position only has to be taken once, which the exchange proves.
            match position.compare_exchange_weak(taken, end, Ordering::Relaxed, Ordering::Relaxed) {
                Ok(_) => break (start, end),
                Err(now) => taken = now,
            }
        };
        let span = usize::try_from(base + start).unwrap_or(usize::MAX)
            ..usize::try_from(base + end).unwrap_or(usize::MAX);
        {
            let mut held = self.bytes.locked();
            if let Some(slice) = held.get_mut(span) {
                write(&mut UploadBytes::held(slice));
            }
        }
        drop(live);
        Ok(base + start)
    }

    /// Lends `bytes` of the ring from `offset` to `read`, under the lock of its bytes: what
    /// the execution copies from.
    ///
    /// # Errors
    ///
    /// `gpu.out_of_bounds` for a range outside the ring; `read` is not called.
    pub(super) fn read(
        &self,
        offset: u64,
        bytes: u64,
        read: &mut dyn FnMut(&[u8]),
    ) -> Result<(), GpuError> {
        let outside = GpuError::OutOfBounds {
            what: "a range of the upload ring",
        };
        let end = offset.checked_add(bytes).ok_or(outside)?;
        let span = usize::try_from(offset).map_err(|_| outside)?
            ..usize::try_from(end).map_err(|_| outside)?;
        let held = self.bytes.locked();
        read(held.get(span).ok_or(outside)?);
        Ok(())
    }

    /// Notes `slot`, a buffer of `bytes` made with the mark of the upload ring.
    /// The first one is the buffer the slices come from.
    fn note_marked(&self, slot: NativeSlot, bytes: u64) {
        *self.marked.locked() = Some((slot, bytes));
        self.serving.locked().get_or_insert(slot);
    }

    /// The bytes taken in the current turn of `region`.
    fn taken(&self, region: u32) -> Result<u64, GpuError> {
        let (_, position) = self.region(region)?;
        // Relaxed: a reading of the service point, which orders nothing.
        Ok(position.load(Ordering::Relaxed))
    }

    /// Whether no region holds a live slice nor is being opened again.
    fn idle(&self) -> bool {
        self.words.iter().all(|word| {
            // Relaxed: a guess; the switch reads each word again and orders what it changes.
            let word = word.load(Ordering::Relaxed);
            word & LIVE_MASK == 0 && ring_state(word) != REOPENING
        })
    }

    /// Takes the slices from `ring` from now on, when no slice of any region is alive: every
    /// region passes to reopening (all back as they were when one has a live slice), the bytes
    /// are exchanged under their lock for new ones set to zero, made before it and the old ones
    /// given back after it, then each region is published
    /// closed, one generation more.
    fn switch(&self, ring: NativeSlot) -> Result<RegionOutcome, GpuError> {
        // The ring in use first, as every realization says it: even once a newer ring carries
        // the mark, the one in use is refused as in use.
        let mut serving = self.serving.locked();
        if *serving == Some(ring) {
            return Err(GpuError::UsageMismatch {
                what: "a switch to the upload ring in use",
            });
        }
        let marked = *self.marked.locked();
        let Some((_, bytes)) = marked.filter(|(slot, _)| *slot == ring) else {
            return Err(GpuError::UsageMismatch {
                what: "a ring switched to a buffer without the mark of the upload ring",
            });
        };
        for (moved, word) in self.words.iter().enumerate() {
            let current = word.load(Ordering::Acquire);
            // Acquire on success: the end of every slice of the turn before happens before the
            // bytes change. A slice taken meanwhile changed the word: the exchange fails.
            let reopening = current & LIVE_MASK == 0
                && ring_state(current) != REOPENING
                && word
                    .compare_exchange(
                        current,
                        ring_word(REOPENING, ring_generation(current)),
                        Ordering::Acquire,
                        Ordering::Relaxed,
                    )
                    .is_ok();
            if !reopening {
                // Back as they were: no slice could be taken on a word that says reopening.
                for (word, before) in self.words.iter().zip(&*self.before).take(moved) {
                    word.store(before.load(Ordering::Relaxed), Ordering::Release);
                }
                return Ok(RegionOutcome::NotYet);
            }
            if let Some(before) = self.before.get(moved) {
                // Relaxed: read back by this thread alone.
                before.store(current, Ordering::Relaxed);
            }
        }
        let regions = u64::try_from(self.words.len()).unwrap_or(u64::MAX).max(1);
        // Made before the lock and given back after it: a write or a copy of the ring waits
        // for the exchange alone, never for an allocation.
        let fresh = vec![0; usize::try_from(bytes).unwrap_or(usize::MAX)].into_boxed_slice();
        let left = core::mem::replace(&mut *self.bytes.locked(), fresh);
        drop(left);
        // Relaxed: published by the release store of each word below.
        self.region_bytes.store(bytes / regions, Ordering::Relaxed);
        for (word, position) in self.words.iter().zip(&*self.positions) {
            position.store(0, Ordering::Relaxed);
            let generation = ring_generation(word.load(Ordering::Relaxed));
            // Release: a slice that raises the count of a region opened later sees the size
            // and the positions of the new ring.
            word.store(
                ring_word(CLOSED, generation.wrapping_add(1)),
                Ordering::Release,
            );
        }
        *serving = Some(ring);
        Ok(RegionOutcome::Opened)
    }
}

/// The objects and the upload ring of a device opened with `capabilities` and `options`, its
/// table of native objects holding `max_rings` rings of reading back too; and the sizes they
/// were made of.
pub(super) fn objects_of(
    capabilities: &GpuCapabilities,
    options: &ObjectOptions,
    max_rings: NonZeroU32,
) -> Result<(ReferenceObjects, ReferenceRing, ObjectSizes), GpuError> {
    let profile = capabilities.profile();
    let sizes = options.sizes(profile)?;
    Ok((
        ReferenceObjects::new(
            NEXT_DEVICE.fetch_add(1, Ordering::Relaxed),
            QueueMap::of(capabilities).native_count(),
            &sizes,
            max_rings,
            profile.memory.budget_bytes,
        )?,
        ReferenceRing::new(&sizes, &profile.limits),
        sizes,
    ))
}

impl ObjectBackend for ReferenceDevice {
    fn create(&self, request: &CreateRequest<'_>) -> Result<NativeSlot, GpuError> {
        #[cfg(test)]
        if let CreateRequest::Heap(desc) = request {
            // Made as a test set it: its footprint, then the bytes past it.
            let bytes = self
                .trial
                .heap_footprint(desc.bytes)
                .saturating_add(self.trial.heap_made_past());
            let made = crate::memory::kinds::HeapDesc { bytes, ..**desc };
            let slot = self.objects.create(&CreateRequest::Heap(&made))?;
            self.execution.note_shape(slot, request);
            return Ok(slot);
        }
        let slot = self.objects.create(request)?;
        if let CreateRequest::Buffer {
            desc,
            upload_ring: true,
            ..
        } = request
        {
            self.ring.note_marked(slot, desc.bytes);
        }
        self.execution.note_shape(slot, request);
        Ok(slot)
    }

    fn retire(&self, slot: NativeSlot) -> Result<(), GpuError> {
        #[cfg(any(test, all(feature = "test-support", debug_assertions)))]
        if self.levers.retire_refused() {
            return Err(GpuError::NativeRefused {
                object: "a retirement",
            });
        }
        self.execution.retire(slot, &self.objects)
    }

    fn release(&self, slot: NativeSlot) -> Result<Released, NotYet> {
        self.execution.release(slot, &self.objects)
    }

    fn service(&self) -> ServiceNote {
        #[cfg(any(test, all(feature = "test-support", debug_assertions)))]
        self.levers.serve_inside();
        self.readback.service(&self.objects);
        self.settle_reserves();
        self.service_note()
    }

    fn is_ready(&self, _slot: NativeSlot) -> bool {
        true
    }

    fn completed(&self, queue: NativeQueue) -> u64 {
        self.objects.completed(queue)
    }

    fn footprint(&self, resource: ResourceDesc<'_>) -> Result<Footprint, GpuError> {
        let footprint = self.objects.footprint(resource)?;
        #[cfg(test)]
        if let ResourceDesc::Heap(desc) = resource {
            return Ok(Footprint {
                bytes: self.trial.heap_footprint(desc.bytes),
                align: self.trial.heap_round(),
            });
        }
        Ok(footprint)
    }

    fn heap_bytes(&self, heap: NativeSlot) -> Result<u64, GpuError> {
        self.objects.heap_bytes(heap)
    }

    fn memory(&self) -> MemoryReading {
        self.objects.memory()
    }

    fn open_upload_region(
        &self,
        region: u32,
        after: Option<NativeWait>,
    ) -> Result<RegionOutcome, GpuError> {
        match after {
            Some(wait) if !self.objects.reached(wait)? => Ok(RegionOutcome::NotYet),
            Some(_) => self.ring.reopen(region),
            // Never submitted: opened once; open already, its position stays.
            None => self.ring.open_once(region),
        }
    }

    fn upload_write(
        &self,
        region: u32,
        bytes: u64,
        write: &mut dyn FnMut(&mut UploadBytes<'_>),
    ) -> Result<u64, GpuError> {
        self.ring.write(region, bytes, write)
    }

    fn upload_taken(&self, region: u32) -> Result<u64, GpuError> {
        self.ring.taken(region)
    }

    fn upload_idle(&self) -> bool {
        self.ring.idle()
    }

    fn switch_upload_ring(&self, ring: NativeSlot) -> Result<RegionOutcome, GpuError> {
        self.ring.switch(ring)
    }

    fn native_table(&self) -> NativeTableReading {
        self.objects.native_table()
    }
}

impl ReferenceDevice {
    /// Submits nothing on `queue`, as a submission would: the value it signals, one more than
    /// the last.
    pub fn simulate_submission(&self, queue: NativeQueue) -> u64 {
        self.objects.simulate_submission(queue)
    }

    /// The GPU reaches `value` on `queue`, at most the last value submitted there.
    pub fn simulate_progress(&self, queue: NativeQueue, value: u64) {
        self.objects.simulate_progress(queue, value);
        self.execution.wake();
    }

    /// The system gives `bytes` as the budget, read at the next service point.
    pub fn set_budget(&self, bytes: u64) {
        self.objects.set_budget(bytes);
    }

    /// What the case `index` of the resource table holds; `None` past the table.
    pub fn resource_case(&self, index: BindIndex) -> Option<CaseContent> {
        self.objects.resource_case(index)
    }

    /// What the case `index` of the sampler table holds; `None` past the table.
    pub fn sampler_case(&self, index: SamplerIndex) -> Option<CaseContent> {
        self.objects.sampler_case(index)
    }

    /// The bytes of its neutral buffer, read from `gpu.bind.neutral_buffer_bytes` at its
    /// opening.
    pub fn neutral_buffer_bytes(&self) -> u32 {
        self.objects.neutral_buffer_bytes()
    }
}
