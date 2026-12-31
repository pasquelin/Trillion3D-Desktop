//! The times of the card (`docs/specs/P2-fenetre-carte-graphique-et-affichage/010-carte-graphique/015-gpu-temps-gpu-marqueurs-diagnostic-en.md`
//! §3.21; F16k and F24 of the annex of §10; P63 and P98 of the audit): the heap of timestamps of a
//! device of Metal 4, the timestamps its batches write in it, their reading, and the reading of the
//! clock of the card.
//!
//! - **The heap** is made once, after the opening ([`BridgeDevice::reserve_timestamps`]), of the
//!   places its caller asks, and lives as long as the device: a command buffer of Metal 4 retains
//!   nothing. The caller chooses which place each timestamp takes; the boundary checks its bounds.
//!   Metal bounds the places of a heap and states the bound nowhere but in the error of a refusal
//!   (4,096 on a card of the family Apple8, read on 2026-12-26): places past what the card takes are
//!   spread over several heaps, whose size is asked of the card itself ([`in_heaps`]).
//! - **A timestamp** is written between two encoders, by the command buffer itself
//!   ([`NativeBatch::write_timestamp`]), never inside one. Inside a render encoder, a timestamp
//!   after the fragment stage reads zero when nothing was drawn, and one in the middle of a pass
//!   takes the time of its end on a card by tiles; inside a compute encoder, the time of the end of
//!   a fill read as the one of its beginning. Tried on a card of the family Apple8; the zero is the
//!   defect a thread of the forum of Apple reports.
//! - **The reading** is made on the processor, once the queue reached the value of the submission
//!   ([`BridgeDevice::read_timestamps`]): the header of `resolveCounterRange:` says the signal of a
//!   shared event after the work is enough. Nothing waits. The entries are never invalidated: that
//!   message asks that the heap be in no use on the card, and other images are in flight; the
//!   caller tells a place never written by its value, the one read before.
//! - **The clock** ([`BridgeDevice::sample_timestamp_clock`]): the device gives its clock in
//!   nanoseconds, the heap gives ticks of the frequency the device states; the sample is brought to
//!   the ticks of the heap. Not verified past the card tried.
//!
//! **Metal 3** has no such heap: it samples its counters at the borders of the stages, by the
//! descriptors of the passes (*Sampling GPU data into counter sample buffers*, read on
//! 2026-12-26). The places are then samples of buffers of counters, and a timestamp is the end of
//! a pass of copy of its own between two passes of the batch. That pass waits for the fence of the
//! queue, fills one word of a buffer nothing reads, samples, then updates the fence: a card may
//! leave out the samples of a pass of copy without a command, and a pass that asks the sample of
//! its end alone may fail (sources of `wgpu` and of Dawn, read on 2026-12-26). So each place has
//! two samples, the start and the end, and the end is read. The clock of the card and these samples
//! are one clock, in nanoseconds: the pages state no unit but give both to the same conversion
//! (*Converting GPU timestamps into CPU time*). A device that gives no such sample refuses every
//! call (`gpu.path_blocked`).
//!
//! **Why `unsafe`.** Searched on 2026-12-22 for the heap of Metal 4 and on 2026-12-26 for the samples
//! of Metal 3; every way, its address and why it is left are in
//! `docs/specs/P2-fenetre-carte-graphique-et-affichage/010-carte-graphique/021-gpu-frontieres-non-rust.md`.
//! `objc2-metal` 0.3.2, the last version, marks these messages `unsafe` for the bounds of an index,
//! of a count or of a range, for two pointers, and for a constant of the system. No safe crate gives
//! the same times: `mtl-rs` and `metal` sign as safe the same messages without a check, `apple-metal`
//! has no way to name the samples of a pass, and `wgpu` writes no timestamp between two passes on a
//! card of Apple. The boundary checks the bounds itself before each message.

use core::num::NonZeroU64;
use core::ops::Range;
use core::ptr::NonNull;
use core::sync::atomic::{AtomicU64, Ordering};
use std::sync::OnceLock;

use objc2::rc::Retained;
use objc2::runtime::ProtocolObject;
use objc2_foundation::{NSData, NSRange};
use objc2_metal::{
    MTL4CommandBuffer, MTL4CounterHeap, MTL4CounterHeapDescriptor, MTL4CounterHeapType,
    MTLBlitPassDescriptor, MTLBuffer, MTLCommonCounterSetTimestamp, MTLCounterSampleBuffer,
    MTLCounterSampleBufferDescriptor, MTLCounterSamplingPoint, MTLCounterSet, MTLDevice,
    MTLResourceOptions, MTLStorageMode,
};

use crate::device::BridgeDevice;
use crate::draw::OpenWork;
use crate::encode::{NativeBatch, Parts};
use crate::queue::{ApiPath, NativeQueue};
use crate::{BridgeError, keep_forever};

/// Fixed (format): the bytes of a timestamp read from the heap (`MTL4TimestampHeapEntry`: one
/// word of 64 bits), which the device is asked to confirm.
const TIMESTAMP_BYTES: usize = size_of::<u64>();

/// Fixed (structure): the nanoseconds of a second, the unit the device gives its clock in.
const NANOS_PER_SECOND: NonZeroU64 = NonZeroU64::MIN.saturating_add(t3dd_base::NS_PER_SECOND - 1);

/// Fixed (structure): the samples of a place under Metal 3, the start and the end of its pass.
const SAMPLES_PER_PLACE: usize = 2;

/// Fixed (standard): the places of one buffer of samples of Metal 3 at most: 32 KiB of timestamps,
/// the length past which Metal refuses a buffer by its error ("Expected range: 8 -> 32768", read on
/// a card on 2026-12-26; no page of Metal states it).
const PLACES_PER_BUFFER: usize = 32 * 1024 / (TIMESTAMP_BYTES * SAMPLES_PER_PLACE);

/// Fixed (standard): the value Metal gives a sample it could not take (`MTLCounterErrorValue`,
/// every bit set).
const SAMPLE_IN_ERROR: u64 = u64::MAX;

/// The bytes a pass of Metal 3 that samples fills, so that it holds a command: one word.
pub(crate) const SCRAP_BYTES: usize = size_of::<u32>();

/// What the timestamps are written in.
#[derive(Debug)]
enum TimestampStore {
    /// The heaps of Metal 4.
    Heaps {
        /// The heaps, each of `each` places, the last one maybe fewer.
        heaps: Box<[Retained<ProtocolObject<dyn MTL4CounterHeap>>]>,
        /// The places of a heap, never zero.
        each: usize,
    },
    /// The samples of Metal 3.
    Samples {
        /// The buffers of samples, each of [`PLACES_PER_BUFFER`] places, the last one fewer.
        buffers: Box<[Retained<ProtocolObject<dyn MTLCounterSampleBuffer>>]>,
        /// The descriptor of the pass of each place, made once: a mark allocates none.
        passes: Box<[Retained<MTLBlitPassDescriptor>]>,
        /// What those passes fill, read by nothing.
        scrap: Retained<ProtocolObject<dyn MTLBuffer>>,
    },
    /// No place: whole commits alone are timed (`crate::commit_times`).
    None,
}

/// The places of the timestamps of a device.
#[derive(Debug)]
struct TimestampHeap {
    store: TimestampStore,
    /// Its places.
    places: u32,
    /// The ticks of its timestamps in a second.
    frequency: NonZeroU64,
}

// SAFETY: P171 — not verified: `MTL4Counters.h` (SDK of macOS 27.2, read on 2026-12-22) says nothing
// of the threads that use a heap of counters. The heap moves with its device, and is used elsewhere
// without being changed: named as the argument of the command that writes a timestamp, and read.
// The same of the samples of Metal 3 (`MTLCounters.h`, read on 2026-12-26: nothing of the threads);
// a descriptor of a pass is written at its making alone, then copied by the making of its encoder.
unsafe impl Send for TimestampHeap {}
// SAFETY: P171 — the same heap: several threads hold it at once only to name it as an argument, each
// for a place of its own, while the service point reads other places; no message that changes the
// object (its label, the invalidation of its entries) is ever sent.
unsafe impl Sync for TimestampHeap {}

/// What a device holds of the times of the card: its heap, once reserved.
#[derive(Debug, Default)]
pub(crate) struct CounterHome {
    heap: OnceLock<TimestampHeap>,
    /// What brings the nanoseconds of the clock of the host to those of the card, by a wrapping
    /// sum: their difference at the last reading of both.
    host_to_card: AtomicU64,
}

impl CounterHome {
    /// The heap, or its absence said (`gpu.path_blocked`).
    fn heap(&self) -> Result<&TimestampHeap, BridgeError> {
        self.heap.get().ok_or(BridgeError::PathBlocked)
    }

    /// Makes the clock of the card readable, in nanoseconds, without a place reserved, unless some
    /// are.
    pub(crate) fn clock_alone(&self) {
        let _ = self.heap.get_or_init(|| TimestampHeap {
            store: TimestampStore::None,
            places: 0,
            frequency: NANOS_PER_SECOND,
        });
    }

    /// Keeps the heap until the end of the process: the card may still write it (P4). The objects
    /// kept.
    pub(crate) fn keep(&self) -> usize {
        self.heap.get().map_or(0, |heap| {
            match &heap.store {
                TimestampStore::Heaps { heaps, .. } => {
                    heaps.iter().for_each(keep_forever);
                    heaps.len()
                }
                // The descriptors hold their buffer of samples themselves, and the card reads none.
                TimestampStore::Samples { buffers, scrap, .. } => {
                    buffers.iter().for_each(keep_forever);
                    keep_forever(scrap);
                    buffers.len() + 1
                }
                TimestampStore::None => 0,
            }
        })
    }
}

/// The clock of the card, read once.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct TimestampClock {
    /// The clock, in the ticks of the timestamps.
    pub ticks: u64,
    /// The ticks in a second.
    pub frequency: NonZeroU64,
}

/// `nanos` nanoseconds in ticks of a clock of `frequency` ticks in a second.
fn ticks_of(nanos: u64, frequency: NonZeroU64) -> u64 {
    let ticks =
        u128::from(nanos) * u128::from(frequency.get()) / u128::from(NANOS_PER_SECOND.get());
    u64::try_from(ticks).unwrap_or(u64::MAX)
}

/// `places` places in heaps made by `make` from their count of places, and the places of each, the
/// last one maybe fewer; `None` when it refuses one place, or a heap after the first. One heap when
/// the card takes it; otherwise heaps of the greatest power of two the card takes, which is not
/// always the fewest heaps. No page of Metal states the bound, so a refusal goes down the powers of
/// two: a few heaps refused at most, off the image.
fn in_heaps<H>(
    places: usize,
    mut make: impl FnMut(usize) -> Option<H>,
) -> Option<(Box<[H]>, usize)> {
    let mut each = places;
    let first = loop {
        if let Some(heap) = make(each) {
            break heap;
        }
        each = 1 << each.checked_sub(1)?.checked_ilog2()?;
    };
    let rest = runs_of(each..places, each).map(|(_, inside)| make(inside.len()));
    let heaps = core::iter::once(Some(first))
        .chain(rest)
        .collect::<Option<_>>()?;
    Some((heaps, each))
}

/// The places `places` cut at the borders of the stores that hold them, `each` places in each,
/// never zero: the rank of a store, and the places inside it.
fn runs_of(places: Range<usize>, each: usize) -> impl Iterator<Item = (usize, Range<usize>)> {
    let mut next = places.start;
    core::iter::from_fn(move || {
        if next >= places.end {
            return None;
        }
        let (rank, inside) = (next / each, next % each);
        let run = (places.end - next).min(each - inside);
        next += run;
        Some((rank, inside..inside + run))
    })
}

/// The heaps of timestamps of `device`, of `places` places in all, and the ticks of its clock in a
/// second.
fn heaps_of_metal4(
    device: &ProtocolObject<dyn MTLDevice>,
    places: u32,
) -> Result<(TimestampStore, NonZeroU64), BridgeError> {
    let frequency =
        NonZeroU64::new(device.queryTimestampFrequency()).ok_or(BridgeError::NativeRefused)?;
    if device.sizeOfCounterHeapEntry(MTL4CounterHeapType::Timestamp) != TIMESTAMP_BYTES {
        return Err(BridgeError::NativeRefused);
    }
    // The error of a refusal is given to be released later (P181).
    crate::autorelease::per_call(|| {
        let descriptor = MTL4CounterHeapDescriptor::new();
        descriptor.setType(MTL4CounterHeapType::Timestamp);
        in_heaps(places as usize, |count| {
            // SAFETY: P63 — a count is a number, not an index: a count Metal does not take makes
            // `newCounterHeapWithDescriptor:error:` give an error, on which fewer places are asked.
            // It is never zero.
            unsafe { descriptor.setCount(count) };
            device.newCounterHeapWithDescriptor_error(&descriptor).ok()
        })
    })
    .map(|(heaps, each)| (TimestampStore::Heaps { heaps, each }, frequency))
    .ok_or(BridgeError::NativeRefused)
}

/// The samples of `places` timestamps of `device` under Metal 3, and the pass of each.
fn samples_of_metal3(
    device: &ProtocolObject<dyn MTLDevice>,
    places: u32,
) -> Result<TimestampStore, BridgeError> {
    if !device.supportsCounterSampling(MTLCounterSamplingPoint::AtStageBoundary) {
        return Err(BridgeError::PathBlocked);
    }
    let places = places as usize;
    // The list of the sets, the errors and the descriptors are given to be released later (P181).
    crate::autorelease::per_call(|| {
        // SAFETY: P63 — a constant string of Metal, set by the system at the load of the library
        // and never changed; present since macOS 10.15, under the floor of the engine.
        let time = unsafe { MTLCommonCounterSetTimestamp };
        let set = device
            .counterSets()
            .and_then(|sets| sets.iter().find(|set| &*set.name() == time))
            .ok_or(BridgeError::PathBlocked)?;
        let buffers = runs_of(0..places, PLACES_PER_BUFFER)
            .map(|(_, inside)| {
                let descriptor = MTLCounterSampleBufferDescriptor::new();
                descriptor.setCounterSet(Some(&set));
                descriptor.setStorageMode(MTLStorageMode::Shared);
                // SAFETY: P63 — a count is a number, not an index: a count Metal does not take
                // makes the creation give an error, handled below. It is never zero.
                unsafe { descriptor.setSampleCount(inside.len() * SAMPLES_PER_PLACE) };
                device
                    .newCounterSampleBufferWithDescriptor_error(&descriptor)
                    .map_err(|_| BridgeError::NativeRefused)
            })
            .collect::<Result<Box<[_]>, _>>()?;
        let passes = (0..places)
            .map(|place| {
                let pass = MTLBlitPassDescriptor::blitPassDescriptor();
                // SAFETY: P63 — the first of the attachments of samples of a pass of copy, which
                // every device that samples at the borders of the stages has.
                let samples = unsafe { pass.sampleBufferAttachments().objectAtIndexedSubscript(0) };
                samples.setSampleBuffer(buffers.get(place / PLACES_PER_BUFFER).map(|held| &**held));
                let first = place % PLACES_PER_BUFFER * SAMPLES_PER_PLACE;
                // SAFETY: P63 — the first of the two samples of a place, inside its buffer, made
                // above of as many samples as its places have.
                unsafe { samples.setStartOfEncoderSampleIndex(first) };
                // SAFETY: P63 — the second one, inside the same buffer.
                unsafe { samples.setEndOfEncoderSampleIndex(first + 1) };
                pass
            })
            .collect();
        let scrap = device
            .newBufferWithLength_options(SCRAP_BYTES, MTLResourceOptions::StorageModePrivate)
            .ok_or(BridgeError::NativeRefused)?;
        Ok(TimestampStore::Samples {
            buffers,
            passes,
            scrap,
        })
    })
}

/// The words of 64 bits of `data`, the bytes Metal gave for `count` of them; refused when they are
/// not as many.
fn words_of(data: &NSData, count: usize) -> Result<&[[u8; TIMESTAMP_BYTES]], BridgeError> {
    // SAFETY: P63 — the bytes are those of an object Metal has just made for this call ("a newly
    // allocated autoreleased NSData"), immutable by its class, named by nothing else here, and held
    // by `data` past the last use of the slice.
    let bytes = unsafe { data.as_bytes_unchecked() };
    let (words, rest) = bytes.as_chunks::<TIMESTAMP_BYTES>();
    if words.len() != count || !rest.is_empty() {
        return Err(BridgeError::NativeRefused);
    }
    Ok(words)
}

impl BridgeDevice {
    /// Reserves the heap of timestamps, of `places` places, once, after the opening (F16k). Off the
    /// image: it allocates.
    ///
    /// Refused for no place, or a second time (`gpu.invalid_description`); under Metal 3, by a
    /// device that does not sample at the borders of the stages, or has no counter of time
    /// (`gpu.path_blocked`); when Metal refuses a heap of one place, a heap after the first or a
    /// buffer of samples, states no frequency, or gives a timestamp of another size than a word of
    /// 64 bits (`gpu.native_refused`).
    pub fn reserve_timestamps(&self, places: u32) -> Result<(), BridgeError> {
        if places == 0 || self.counters().heap.get().is_some() {
            return Err(BridgeError::InvalidDescription);
        }
        let device = self.native();
        let (store, frequency) = match self.api() {
            ApiPath::Metal4 => heaps_of_metal4(device, places)?,
            ApiPath::Metal3 => (samples_of_metal3(device, places)?, NANOS_PER_SECOND),
        };
        self.counters()
            .heap
            .set(TimestampHeap {
                store,
                places,
                frequency,
            })
            .map_err(|_| BridgeError::InvalidDescription)
    }

    /// Reads the clock of the card, in the ticks of its timestamps (F24, P98). Off the image: the
    /// message may enter the kernel of the system. No wait, no allocation. Refused without a heap
    /// reserved (`gpu.path_blocked`).
    pub fn sample_timestamp_clock(&self) -> Result<TimestampClock, BridgeError> {
        let frequency = self.counters().heap()?.frequency;
        let (mut processor, mut card) = (0_u64, 0_u64);
        // SAFETY: P98 — both pointers name a word of 64 bits of this call, aligned, writable and
        // alive for its length, two words apart; the message writes each once and keeps neither.
        unsafe {
            self.native().sampleTimestamps_gpuTimestamp(
                NonNull::from(&mut processor),
                NonNull::from(&mut card),
            );
        }
        self.counters()
            .host_to_card
            .store(card.wrapping_sub(processor), Ordering::Relaxed);
        Ok(TimestampClock {
            ticks: ticks_of(card, frequency),
            frequency,
        })
    }

    /// `nanos` nanoseconds of the clock of the host in the ticks of the clock of the card; `None`
    /// without that clock.
    pub(crate) fn ticks_of_host(&self, nanos: u64) -> Option<u64> {
        let home = self.counters();
        let frequency = home.heap().ok()?.frequency;
        let card = nanos.wrapping_add(home.host_to_card.load(Ordering::Relaxed));
        Some(ticks_of(card, frequency))
    }

    /// Gives `read` the timestamps of the places `places`, in their order, once `queue` reached
    /// `value`, the value of the submission that writes them: `false`, nothing read, before. The
    /// caller answers for the value being theirs: read early, a timestamp is a wrong number, never
    /// an access outside the heap. Off the image; no wait, and no allocation but the bytes Metal
    /// gives, released before the return.
    ///
    /// Refused without a heap (`gpu.path_blocked`), past its places (`gpu.out_of_bounds`), or when
    /// Metal gives no bytes, or not as many as asked (`gpu.native_refused`).
    pub fn read_timestamps(
        &self,
        queue: NativeQueue,
        value: u64,
        places: Range<u32>,
        read: &mut dyn FnMut(u64),
    ) -> Result<bool, BridgeError> {
        let heap = self.counters().heap()?;
        if places.is_empty() || places.end > heap.places {
            return Err(BridgeError::OutOfBounds);
        }
        if self.completed(queue) < value {
            return Ok(false);
        }
        let places = places.start as usize..places.end as usize;
        crate::autorelease::per_call(|| {
            match &heap.store {
                TimestampStore::Heaps { heaps, each } => {
                    for (rank, inside) in runs_of(places, *each) {
                        let heap = heaps.get(rank).ok_or(BridgeError::OutOfBounds)?;
                        let count = inside.len();
                        // SAFETY: P63 — the range is inside this heap and not empty (its places are
                        // checked above, then cut at the borders of the heaps); the queue reached
                        // the value its caller names, so the card wrote these places (its charge,
                        // said above).
                        let data = unsafe { heap.resolveCounterRange(NSRange::from(inside)) }
                            .ok_or(BridgeError::NativeRefused)?;
                        for word in words_of(&data, count)? {
                            read(u64::from_ne_bytes(*word));
                        }
                    }
                }
                TimestampStore::Samples { buffers, .. } => {
                    for (rank, inside) in runs_of(places, PLACES_PER_BUFFER) {
                        let buffer = buffers.get(rank).ok_or(BridgeError::OutOfBounds)?;
                        let samples = inside.len() * SAMPLES_PER_PLACE;
                        let range = NSRange::new(inside.start * SAMPLES_PER_PLACE, samples);
                        // SAFETY: P63 — the range is inside this buffer, not empty, and the buffer
                        // is of shared memory; the queue reached the value its caller names, as
                        // above.
                        let data = unsafe { buffer.resolveCounterRange(range) }
                            .ok_or(BridgeError::NativeRefused)?;
                        let (places, _) =
                            words_of(&data, samples)?.as_chunks::<SAMPLES_PER_PLACE>();
                        for [_, end] in places {
                            let ticks = u64::from_ne_bytes(*end);
                            // A sample in error is one the card did not write.
                            read(if ticks == SAMPLE_IN_ERROR { 0 } else { ticks });
                        }
                    }
                }
                // Never: it has no place.
                TimestampStore::None => return Err(BridgeError::PathBlocked),
            }
            Ok(true)
        })
    }
}

impl NativeBatch {
    /// Has the card write its clock in the place `place` of the heap of the device, once the
    /// commands of the batch written so far are done (F16k): the open pass of copy or of compute
    /// ends first, and opens again at its next command. One message, and the end of the pass if one
    /// is open; under Metal 3, a pass of copy of its own, a few messages; no allocation of the
    /// processor (`a_mark_allocates_nothing_once_warm`), those of Metal itself not checked. A cut
    /// not yet written keeps waiting for its next command; one written inside the pass ended holds
    /// back the commands after the mark, by the barrier that pass ends with.
    ///
    /// Refused without a heap (`gpu.path_blocked`), past its places (`gpu.out_of_bounds`), or
    /// inside a pass of drawing (`gpu.invalid_description`): the caller ends it first.
    pub fn write_timestamp(
        &mut self,
        device: &BridgeDevice,
        place: u32,
    ) -> Result<(), BridgeError> {
        self.check(device)?;
        let heap = device.counters().heap()?;
        if place >= heap.places {
            return Err(BridgeError::OutOfBounds);
        }
        let native = &mut self.parts.native;
        if matches!(native.work, OpenWork::Render(_)) {
            return Err(BridgeError::InvalidDescription);
        }
        native.end_pass();
        match (&heap.store, &native.parts) {
            (TimestampStore::Heaps { heaps, each }, Parts::Metal4 { buffer, .. }) => {
                let place = place as usize;
                let heap = heaps.get(place / each).ok_or(BridgeError::OutOfBounds)?;
                // SAFETY: P63 — the place is inside this heap (checked above among those of all the
                // heaps, each of `each` places, the last one maybe fewer), whose type is that of
                // the timestamps; no encoder is open in the command buffer, which this batch alone
                // holds (P173); the heap is of this device and lives until the card is done with it
                // (kept by the destruction of the device otherwise).
                unsafe { buffer.writeTimestampIntoHeap_atIndex(heap, place % each) };
                Ok(())
            }
            (TimestampStore::Samples { passes, scrap, .. }, Parts::Metal3 { .. }) => {
                let pass = passes.get(place as usize).ok_or(BridgeError::OutOfBounds)?;
                native.sample_between_passes(pass, scrap)
            }
            // Never: the batch is of the device, of one path.
            _ => Err(BridgeError::PathBlocked),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::common::{allocations, paths};
    use crate::cut::{Cut, PassKinds};
    use crate::device::tests::{send, wait_done};
    use crate::encode::BufferFill;
    use crate::encode::tests::Stage;
    use crate::test_support::Must;

    /// Fixed (test): the places of the heap.
    const PLACES: u32 = 8;
    /// Fixed (test): the bytes the timed batch fills.
    const FILLED: u64 = 4096;
    /// Fixed (test): places past those of one buffer of samples, and past those the heap of Metal 4
    /// of a card of the family Apple8 takes, no power of two: the last store is not full.
    const PAST_ONE_STORE: u32 = 10_000;

    #[test]
    fn nanoseconds_become_ticks_of_the_heap() {
        let clock = NonZeroU64::new(24_000_000).must();
        assert_eq!(ticks_of(1_000_000_000, clock), 24_000_000);
        assert_eq!(ticks_of(125, clock), 3);
        // Past what a word holds in the middle of the sum: no overflow.
        assert_eq!(ticks_of(u64::MAX, clock), 442_721_857_769_029_238);
    }

    /// A mark between copies ends their encoder, whose barrier held back that encoder alone: the cut
    /// written in it is written for the passes after the mark as the encoder ends, once.
    #[test]
    fn a_mark_keeps_the_cut_written_in_its_pass() {
        for (_, api) in paths() {
            if api == ApiPath::Metal3 {
                continue;
            }
            let mut stage = Stage::new(api);
            stage.device().reserve_timestamps(PLACES).must();
            let buffer = stage.buffer(FILLED);
            stage.ready();
            let mut batch = stage.batch();
            let device = stage.device();
            let fill = BufferFill {
                buffer,
                offset: 0,
                bytes: FILLED,
                byte: 1,
            };
            let copies = Cut {
                before: PassKinds::COPY,
                after: PassKinds::COPY,
            };
            batch.fill_buffer(device, &fill).must();
            batch.cut(device, &copies).must();
            batch.fill_buffer(device, &fill).must();
            let in_pass = batch.cut_messages();
            for place in 0..2 {
                batch.write_timestamp(device, place).must();
            }
            batch.fill_buffer(device, &fill).must();
            assert_eq!(batch.cut_messages(), in_pass + 1, "ordered after the mark");
            batch.write_timestamp(device, 2).must();
            batch.fill_buffer(device, &fill).must();
            assert_eq!(
                batch.cut_messages(),
                in_pass + 1,
                "a barrier of the queue lasts"
            );
            stage.run(batch);
        }
    }

    /// `timestamp_heap_returns_values` (`docs/specs/P2-fenetre-carte-graphique-et-affichage/010-carte-graphique/033-gpu-suite-essai-ce-qu-il-prouve.md`):
    /// two timestamps around a fill, and two with nothing between, are not zero, follow each other,
    /// and lie between the clock of the card read before the submission and after its end, under
    /// Metal 4 by its heap and under Metal 3 by its samples. Fault seen failing: under Metal 3, no
    /// place reserved, every call refused.
    #[test]
    fn timestamp_heap_returns_values() {
        for (_, api) in paths() {
            let mut stage = Stage::new(api);
            stage.device().reserve_timestamps(PLACES).must();
            assert_eq!(
                stage.device().reserve_timestamps(PLACES),
                Err(BridgeError::InvalidDescription)
            );
            let buffer = stage.buffer(FILLED);
            stage.ready();
            let before = stage.device().sample_timestamp_clock().must();
            let mut batch = stage.batch();
            let device = stage.device();
            assert_eq!(
                batch.write_timestamp(device, PLACES),
                Err(BridgeError::OutOfBounds)
            );
            batch.write_timestamp(device, 0).must();
            batch
                .fill_buffer(
                    device,
                    &BufferFill {
                        buffer,
                        offset: 0,
                        bytes: FILLED,
                        byte: 1,
                    },
                )
                .must();
            for place in 1..4 {
                batch.write_timestamp(device, place).must();
            }
            let sent = send(device, batch, &[]);
            let queue = device.queue(0).must();
            wait_done(&stage.opened, queue, sent.value);
            let after = device.sample_timestamp_clock().must();
            let mut ticks = Vec::new();
            let read =
                device.read_timestamps(queue, sent.value, 0..4, &mut |tick| ticks.push(tick));
            assert_eq!(read, Ok(true));
            assert_eq!(ticks.len(), 4);
            assert!(!ticks.contains(&0), "{ticks:?}");
            assert!(ticks.is_sorted(), "{ticks:?}");
            assert!(
                before.ticks <= ticks[0] && ticks[3] <= after.ticks,
                "{before:?} {ticks:?} {after:?}"
            );
            assert_eq!(
                device.read_timestamps(queue, sent.value + 1, 0..1, &mut |_| {}),
                Ok(false),
                "a value not reached"
            );
            assert_eq!(
                device.read_timestamps(queue, sent.value, 0..PLACES + 1, &mut |_| {}),
                Err(BridgeError::OutOfBounds)
            );
            stage.pool.recycle(sent.spent).must();
        }
    }

    /// A mark allocates nothing, whether it ends an open pass of copy or follows another mark, under
    /// both paths. Without the debug assertions: with them, `objc2` checks each message, and
    /// allocates.
    #[test]
    #[ignore = "run by the step bridge-alloc of tools/check.sh, without debug assertions"]
    fn a_mark_allocates_nothing_once_warm() {
        for (_, api) in paths() {
            let mut stage = Stage::new(api);
            stage.device().reserve_timestamps(PLACES).must();
            let buffer = stage.buffer(FILLED);
            stage.ready();
            crate::prime_this_thread();
            let mut batch = stage.batch();
            let device = stage.device();
            let fill = BufferFill {
                buffer,
                offset: 0,
                bytes: FILLED,
                byte: 1,
            };
            // The first turn makes what the batch keeps; the second one is that of an image.
            for (turn, first) in [0, 2].into_iter().enumerate() {
                batch.fill_buffer(device, &fill).must();
                for place in first..first + 2 {
                    let (counted, marked) = allocations(|| batch.write_timestamp(device, place));
                    marked.must();
                    if turn > 0 {
                        assert_eq!(counted, 0, "{api:?}: the mark of the place {place}");
                    }
                }
            }
            stage.run(batch);
        }
    }

    /// The places asked are held whatever the bound of the card: by one heap when it takes them all,
    /// otherwise by heaps of the greatest power of two it takes, the last one of what is left; by
    /// nothing when it refuses one place, or a heap after the first.
    #[test]
    fn places_past_the_bound_of_a_heap_go_to_other_heaps() {
        let within = |bound: usize| move |count: usize| (count <= bound).then_some(count);
        let made = |places, bound| {
            in_heaps(places, within(bound)).map(|(heaps, each)| (heaps.into_vec(), each))
        };
        assert_eq!(made(576, 4096), Some((vec![576], 576)));
        assert_eq!(made(4096, 4096), Some((vec![4096], 4096)));
        assert_eq!(made(8192, 4096), Some((vec![4096; 2], 4096)));
        assert_eq!(made(10_000, 4096), Some((vec![4096, 4096, 1808], 4096)));
        assert_eq!(made(49_152, 4096), Some((vec![4096; 12], 4096)));
        // A bound that is no power of two.
        assert_eq!(made(8, 3), Some((vec![2; 4], 2)));
        assert_eq!(made(3, 1), Some((vec![1; 3], 1)));
        assert_eq!(made(3, 0), None);
        let mut left = 1;
        let one_heap = in_heaps(8, |count| {
            (count <= 4 && left > 0).then(|| {
                left -= 1;
                count
            })
        });
        assert_eq!(one_heap, None);
    }

    #[test]
    fn a_range_is_cut_at_the_borders_of_the_stores() {
        let runs = |places, each| runs_of(places, each).collect::<Vec<_>>();
        assert_eq!(runs(1..3, 4), [(0, 1..3)]);
        assert_eq!(runs(4..8, 4), [(1, 0..4)]);
        assert_eq!(runs(3..9, 4), [(0, 3..4), (1, 0..4), (2, 0..1)]);
        assert_eq!(runs(3..3, 4), []);
    }

    /// Places past those of one buffer of samples or of one heap: the marks written on each side of
    /// the border of two of them are read in one range, in their order, under both paths.
    #[test]
    fn places_past_one_store_are_read_in_order() {
        for (_, api) in paths() {
            let mut stage = Stage::new(api);
            stage.device().reserve_timestamps(PAST_ONE_STORE).must();
            stage.ready();
            let mut batch = stage.batch();
            let device = stage.device();
            let each = match &device.counters().heap().must().store {
                TimestampStore::Heaps { each, .. } => *each,
                TimestampStore::Samples { .. } | TimestampStore::None => PLACES_PER_BUFFER,
            };
            // A card that takes them all in one heap has no border: any place does.
            let border = u32::try_from(each).must().min(PAST_ONE_STORE / 2);
            for place in border - 2..border + 2 {
                batch.write_timestamp(device, place).must();
            }
            batch.write_timestamp(device, PAST_ONE_STORE - 1).must();
            let sent = send(device, batch, &[]);
            let queue = device.queue(0).must();
            wait_done(&stage.opened, queue, sent.value);
            let mut ticks = Vec::new();
            for places in [border - 2..border + 2, PAST_ONE_STORE - 1..PAST_ONE_STORE] {
                let read =
                    device.read_timestamps(queue, sent.value, places, &mut |tick| ticks.push(tick));
                assert_eq!(read, Ok(true));
            }
            assert_eq!(ticks.len(), 5);
            assert!(!ticks.contains(&0), "{ticks:?}");
            assert!(ticks.is_sorted(), "{ticks:?}");
            stage.pool.recycle(sent.spent).must();
        }
    }
}
