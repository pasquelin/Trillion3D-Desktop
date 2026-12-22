//! The times of the card (`docs/specs/P2-fenetre-carte-graphique-et-affichage/010-carte-graphique/015-gpu-temps-gpu-marqueurs-diagnostic-en.md`
//! §3.21; F16k and F24 of the annex of §10; P63 and P98 of the audit): the heap of timestamps of a
//! device of Metal 4, the timestamps its batches write in it, their reading, and the reading of the
//! clock of the card.
//!
//! - **The heap** is made once, after the opening ([`BridgeDevice::reserve_timestamps`]), of the
//!   places its caller asks, and lives as long as the device: a command buffer of Metal 4 retains
//!   nothing. The caller chooses which place each timestamp takes; the boundary checks its bounds.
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
//! Metal 3 has no such heap: it samples its counters at the borders of the stages, by the
//! descriptors of the passes, which the boundary does not write yet. Every call is refused there
//! (`gpu.path_blocked`).
//!
//! **Why `unsafe`.** Searched on 2026-12-22: `objc2-metal` 0.3.2 marks these messages `unsafe` for
//! the bounds of an index or of a range and for two pointers; no safe crate over the heaps of
//! counters of Metal 4 was found (`mtl-rs` declares the messages itself, without a check).

use core::num::NonZeroU64;
use core::ops::Range;
use core::ptr::NonNull;
use std::sync::OnceLock;

use objc2::rc::Retained;
use objc2::runtime::ProtocolObject;
use objc2_foundation::NSRange;
use objc2_metal::{
    MTL4CommandBuffer, MTL4CounterHeap, MTL4CounterHeapDescriptor, MTL4CounterHeapType, MTLDevice,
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
const NANOS_PER_SECOND: u128 = 1_000_000_000;

/// The heap of timestamps of a device.
#[derive(Debug)]
struct TimestampHeap {
    native: Retained<ProtocolObject<dyn MTL4CounterHeap>>,
    /// Its places.
    places: u32,
    /// The ticks of its timestamps in a second.
    frequency: NonZeroU64,
}

// SAFETY: P171 — not verified: `MTL4Counters.h` (SDK of macOS 27.2, read on 2026-12-22) says nothing
// of the threads that use a heap of counters. The heap moves with its device, and is used elsewhere
// without being changed: named as the argument of the command that writes a timestamp, and read.
unsafe impl Send for TimestampHeap {}
// SAFETY: P171 — the same heap: several threads hold it at once only to name it as an argument, each
// for a place of its own, while the service point reads other places; no message that changes the
// object (its label, the invalidation of its entries) is ever sent.
unsafe impl Sync for TimestampHeap {}

/// What a device holds of the times of the card: its heap, once reserved.
#[derive(Debug, Default)]
pub(crate) struct CounterHome {
    heap: OnceLock<TimestampHeap>,
}

impl CounterHome {
    /// The heap, or its absence said (`gpu.path_blocked`).
    fn heap(&self) -> Result<&TimestampHeap, BridgeError> {
        self.heap.get().ok_or(BridgeError::PathBlocked)
    }

    /// Keeps the heap until the end of the process: the card may still write it (P4). The objects
    /// kept.
    pub(crate) fn keep(&self) -> usize {
        self.heap.get().map_or(0, |heap| {
            keep_forever(&heap.native);
            1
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
    let ticks = u128::from(nanos) * u128::from(frequency.get()) / NANOS_PER_SECOND;
    u64::try_from(ticks).unwrap_or(u64::MAX)
}

impl BridgeDevice {
    /// Reserves the heap of timestamps, of `places` places, once, after the opening (F16k). Off the
    /// image: it allocates.
    ///
    /// Refused under Metal 3 (`gpu.path_blocked`); for no place, or a second time
    /// (`gpu.invalid_description`); when Metal gives no heap, states no frequency, or gives a
    /// timestamp of another size than a word of 64 bits (`gpu.native_refused`).
    pub fn reserve_timestamps(&self, places: u32) -> Result<(), BridgeError> {
        if self.api() != ApiPath::Metal4 {
            return Err(BridgeError::PathBlocked);
        }
        if places == 0 || self.counters().heap.get().is_some() {
            return Err(BridgeError::InvalidDescription);
        }
        let device = self.native();
        let frequency =
            NonZeroU64::new(device.queryTimestampFrequency()).ok_or(BridgeError::NativeRefused)?;
        if device.sizeOfCounterHeapEntry(MTL4CounterHeapType::Timestamp) != TIMESTAMP_BYTES {
            return Err(BridgeError::NativeRefused);
        }
        // The error of a refusal is given to be released later (P181).
        let native = crate::autorelease::per_call(|| {
            let descriptor = MTL4CounterHeapDescriptor::new();
            descriptor.setType(MTL4CounterHeapType::Timestamp);
            // SAFETY: P63 — a count is a number, not an index: a count Metal does not take makes
            // `newCounterHeapWithDescriptor:error:` give an error, handled below. It is never zero.
            unsafe { descriptor.setCount(places as usize) };
            device.newCounterHeapWithDescriptor_error(&descriptor).ok()
        })
        .ok_or(BridgeError::NativeRefused)?;
        self.counters()
            .heap
            .set(TimestampHeap {
                native,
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
        Ok(TimestampClock {
            ticks: ticks_of(card, frequency),
            frequency,
        })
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
        let count = places.len();
        crate::autorelease::per_call(|| {
            let range = NSRange::new(places.start as usize, count);
            // SAFETY: P63 — the range is inside the heap and not empty (checked above); the queue
            // reached the value its caller names, so the card wrote these places (its charge, said
            // above).
            let data = unsafe { heap.native.resolveCounterRange(range) }
                .ok_or(BridgeError::NativeRefused)?;
            // SAFETY: P63 — the bytes are those of an object Metal has just made for this call ("a
            // newly allocated autoreleased NSData"), immutable by its class, named by nothing else
            // here, and held by `data` past the last use of the slice.
            let bytes = unsafe { data.as_bytes_unchecked() };
            let (words, rest) = bytes.as_chunks::<TIMESTAMP_BYTES>();
            if words.len() != count || !rest.is_empty() {
                return Err(BridgeError::NativeRefused);
            }
            for word in words {
                read(u64::from_ne_bytes(*word));
            }
            Ok(true)
        })
    }
}

impl NativeBatch {
    /// Has the card write its clock in the place `place` of the heap of the device, once the
    /// commands of the batch written so far are done (F16k): the open pass of copy or of compute
    /// ends first, and opens again at its next command. One message, and the end of the pass if one
    /// is open; no allocation. A cut not yet written keeps waiting for its next command; one written
    /// inside the pass ended still holds back the commands after the mark, by one barrier more.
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
        native.end_pass_for_mark();
        let Parts::Metal4 { buffer, .. } = &native.parts else {
            return Err(BridgeError::PathBlocked);
        };
        // SAFETY: P63 — the place is inside the heap (checked above), whose type is that of the
        // timestamps; no encoder is open in the command buffer, which this batch alone holds (P173);
        // the heap is of this device and lives until the card is done with it (kept by the
        // destruction of the device otherwise).
        unsafe { buffer.writeTimestampIntoHeap_atIndex(&heap.native, place as usize) };
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::common::paths;
    use crate::cut::{Cut, PassKinds};
    use crate::device::tests::{send, wait_done};
    use crate::encode::BufferFill;
    use crate::encode::tests::Stage;
    use crate::test_support::Must;

    /// Fixed (test): the places of the heap.
    const PLACES: u32 = 8;
    /// Fixed (test): the bytes the timed batch fills.
    const FILLED: u64 = 4096;

    #[test]
    fn nanoseconds_become_ticks_of_the_heap() {
        let clock = NonZeroU64::new(24_000_000).must();
        assert_eq!(ticks_of(1_000_000_000, clock), 24_000_000);
        assert_eq!(ticks_of(125, clock), 3);
        // Past what a word holds in the middle of the sum: no overflow.
        assert_eq!(ticks_of(u64::MAX, clock), 442_721_857_769_029_238);
    }

    /// A mark between copies ends their encoder, whose barrier held back that encoder alone: the cut
    /// written in it is written again before the first copy after the mark, once.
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
    /// and lie between the clock of the card read before the submission and after its end. Under
    /// Metal 3, every call is refused by its name.
    #[test]
    fn timestamp_heap_returns_values() {
        for (_, api) in paths() {
            let mut stage = Stage::new(api);
            if api == ApiPath::Metal3 {
                let device = stage.device();
                assert_eq!(
                    device.reserve_timestamps(PLACES),
                    Err(BridgeError::PathBlocked)
                );
                assert_eq!(
                    device.sample_timestamp_clock(),
                    Err(BridgeError::PathBlocked)
                );
                continue;
            }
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
}
