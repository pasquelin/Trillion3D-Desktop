//! What is kept beside the rings, to read without consuming (`InputStateBoard`): one slot per
//! device, reserved when the module starts.
//!
//! - the monotonic sums of the relative motions (mouse, wheel), in fixed point on 64 bits at
//!   `MOTION_SUM_SCALE`: a reader reads a difference of two readings, so two readers of one
//!   image read the same thing and neither hinders the other;
//! - the last values of the absolute axes and their times: for a real device, under a
//!   sequence number its one producer writes; for an injected device, each value and its
//!   number of injection in one word, written by any thread;
//! - the held buttons, in words of bits changed by atomic « or » and « and »;
//! - the word of the kinds served natively, read by the other producer before it writes.
//!
//! Everything is atomic words: no lock, no `unsafe`. A read under a sequence number that
//! crosses a write starts again at most `input.read_retries` times, then gives the previous
//! reading back and counts it (`read_stale`): a read is always bounded.
//!
//! Each word but the axes of a real device stands alone: a sum, a word of held bits, an
//! injected axis, the newest instant. Nothing is published along with it, so it is written
//! and read relaxed; what a reader must see before it reads the board is ordered by what it
//! read first (a record taken from a producer's ring, the count of an overflow). An injected
//! device is the exception: its slot is written after its record is queued, so a record of
//! the injection queue orders nothing on the board. Only the axes of a real device span
//! several words, under their sequence number, with its release and acquire.

use core::num::NonZeroU16;
use core::sync::atomic::{AtomicBool, AtomicI64, AtomicU32, AtomicU64, Ordering, fence};

use t3dd_alloc::{CACHE_ALIGNMENT_BYTES, CacheAligned};
use t3dd_base::Nanos;
use t3dd_math::PAIR_PARTS;

use crate::record::{AXIS_CODES, BUTTON_CODES, InputKind, InputKinds};

/// Fixed (format): the bits of the fraction of the sums of motion. A step of a sum is 2⁻¹⁶ of
/// the unit of the device; on 64 bits, 2⁴⁷ units of the device fit before the sum turns,
/// years at 8 000 Hz. The boundary and the glance of an image read the same sums at the same
/// scale.
const MOTION_SUM_FRACTION_BITS: u32 = 16;

/// Fixed (format): the steps of a sum of motion in one unit of the device.
pub const MOTION_SUM_SCALE: f64 = (1_u64 << MOTION_SUM_FRACTION_BITS) as f64;

/// Fixed (format): the bits of a word of held buttons: those of every word of bits.
pub(crate) const BITS_PER_WORD: usize = t3dd_collections::WORD_BITS;

/// Fixed (math): the bytes of an atomic word.
const WORD_BYTES: usize = core::mem::size_of::<u64>();

/// Fixed (format): the bits of the value of an injected axis in its word; the number of the
/// injection takes the others.
const INJECTED_VALUE_BITS: u32 = 32;

/// Fixed (format): the words of an axis on its slot, side by side on one line: its value,
/// then its time.
const AXIS_WORDS: usize = 2;

/// Fixed (math): what a write moves the sequence number of a slot by: odd while the write is
/// open, even again once it is whole.
const WRITE_SPAN: u64 = 2;

/// Fixed (format): the four sums of motion of a device, two per kind of motion, each at its
/// rank in a slot.
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
pub enum MotionSum {
    /// The relative motion, across.
    RelativeX,
    /// The relative motion, down.
    RelativeY,
    /// The wheel, across.
    WheelX,
    /// The wheel, down.
    WheelY,
}

t3dd_base::define_choice_table!(pub(crate) MotionSum {
    RelativeX,
    RelativeY,
    WheelX,
    WheelY
});

impl MotionSum {
    /// Fixed (format): the sums of a slot, two per kind of motion (relative, wheel).
    pub const COUNT: usize = Self::ALL.len();

    /// The two sums of `kind`: `None` unless it is a relative motion or a wheel.
    pub const fn of_kind(kind: InputKind) -> Option<[Self; PAIR_PARTS]> {
        match kind {
            InputKind::Relative => Some([Self::RelativeX, Self::RelativeY]),
            InputKind::Wheel => Some([Self::WheelX, Self::WheelY]),
            _ => None,
        }
    }
}

/// A displacement in the steps of a sum of motion: rounded to the nearest step, saturated
/// at the ends of 64 bits; not a number counts as no motion.
#[inline]
pub fn to_sum_steps(delta: f64) -> i64 {
    // `as` from a float saturates and sends not-a-number to zero: the conversion named here.
    (delta * MOTION_SUM_SCALE).round() as i64
}

/// A difference of two sums of motion, back in the unit of the device.
#[inline]
pub fn from_sum_steps(steps: i64) -> f64 {
    // Exact below 2⁵³ steps: far beyond the motion of one step or one image.
    steps as f64 / MOTION_SUM_SCALE
}

/// The shape of a board: what each slot reserves. The module gives the two codes of the
/// format (`BUTTON_CODES`, `AXIS_CODES`); a trial may give fewer, never more.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct BoardShape {
    /// The slots, one per device (`input.devices.max`).
    pub slots: NonZeroU16,
    /// The codes of buttons and keys a slot holds a bit for, at most `BUTTON_CODES`: a code
    /// at or past it is unknown.
    pub button_codes: NonZeroU16,
    /// The absolute axes of a slot, at most `AXIS_CODES`: an axis at or past it is unknown.
    pub axes: NonZeroU16,
}

impl BoardShape {
    /// This shape, its codes within those of the format of a record.
    fn within_format(self) -> Self {
        Self {
            slots: self.slots,
            button_codes: NonZeroU16::new(self.button_codes.get().min(BUTTON_CODES))
                .unwrap_or(self.button_codes),
            axes: NonZeroU16::new(self.axes.get().min(AXIS_CODES)).unwrap_or(self.axes),
        }
    }
}

/// Fixed (structure): the atomic words of one line of `CacheAligned`, the alignment the
/// foundation compiles into the engine (`CACHE_ALIGNMENT_BYTES`): never a line read on a
/// machine.
const LINE_WORDS: usize = CACHE_ALIGNMENT_BYTES as usize / WORD_BYTES;

/// One line of words, alone on its line of cache.
type Line = CacheAligned<[AtomicU64; LINE_WORDS]>;

const _: () = assert!(
    core::mem::size_of::<Line>() == LINE_WORDS * WORD_BYTES,
    "a line of the board is its words, without padding"
);

/// Words reserved per slot, in whole lines: a slot never shares a line of cache with
/// another, so two producers that write two devices never evict each other's line.
struct SlotLines {
    lines: Box<[Line]>,
    per_slot: usize,
    words: usize,
}

impl SlotLines {
    /// `words` words for each of `slots` slots, in whole lines each.
    fn new(slots: usize, words: usize) -> Self {
        let per_slot = words.div_ceil(LINE_WORDS);
        Self {
            lines: (0..slots * per_slot)
                .map(|_| CacheAligned(core::array::from_fn(|_| AtomicU64::new(0))))
                .collect(),
            per_slot,
            words,
        }
    }

    /// The word `at` of slot `slot`.
    #[inline]
    fn word(&self, slot: usize, at: usize) -> Option<&AtomicU64> {
        if at >= self.words {
            return None;
        }
        self.lines
            .get(slot * self.per_slot + at / LINE_WORDS)
            .and_then(|line| line.0.get(at % LINE_WORDS))
    }

    /// The words of slot `slot`, in order.
    fn of(&self, slot: usize) -> impl Iterator<Item = &AtomicU64> {
        let first = slot * self.per_slot;
        self.lines
            .get(first..first + self.per_slot)
            .unwrap_or(&[])
            .iter()
            .flat_map(|line| line.0.iter())
            .take(self.words)
    }
}

/// The words of a slot that are not arrays, alone on their line: only its writers write it.
#[derive(Default)]
struct SlotHeader {
    sums: [AtomicI64; MotionSum::COUNT],
    sequence: AtomicU64,
    newest_at: AtomicU64,
    injected: AtomicBool,
}

/// How a read of the axes of a slot ended.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum AxisRead {
    /// A whole reading, after this many tries.
    Fresh {
        /// The tries, one at least.
        tries: u32,
    },
    /// Every try crossed a write: the previous reading is kept, and counted.
    Stale {
        /// The tries made.
        tries: u32,
    },
}

/// A reading of the axes of a slot, reserved by its reader once: the values, their times,
/// and the scratch a try reads into, so that a failed try leaves the previous reading whole.
pub struct AxisSnapshot {
    values: Box<[f32]>,
    times: Box<[u64]>,
    scratch_values: Box<[f32]>,
    scratch_times: Box<[u64]>,
}

impl AxisSnapshot {
    /// A reading of `axes` axes, all at rest.
    pub fn new(axes: NonZeroU16) -> Self {
        let count = usize::from(axes.get());
        Self {
            values: vec![0.0; count].into_boxed_slice(),
            times: vec![0; count].into_boxed_slice(),
            scratch_values: vec![0.0; count].into_boxed_slice(),
            scratch_times: vec![0; count].into_boxed_slice(),
        }
    }

    /// The value of each axis.
    pub fn values(&self) -> &[f32] {
        &self.values
    }

    /// The instant of each value, in nanoseconds of the engine's clock.
    pub fn times(&self) -> &[u64] {
        &self.times
    }
}

/// The board: a slot per device, reserved when the module starts.
pub struct InputStateBoard {
    shape: BoardShape,
    headers: Box<[CacheAligned<SlotHeader>]>,
    held: SlotLines,
    /// The value and the time of each axis, side by side: a write of an axis dirties the line
    /// of the header and one line of its axes.
    axes: SlotLines,
    /// The reads of each slot that gave the previous reading back: counted by the readers,
    /// reset when the slot is readied for a device, away from the lines the writers write.
    stale_reads: Box<[AtomicU64]>,
    native_kinds: AtomicU32,
}

impl InputStateBoard {
    /// A board of `shape`, every slot at rest; its codes past those of the format of a
    /// record are cut to them.
    pub fn new(shape: BoardShape) -> Self {
        let shape = shape.within_format();
        let slots = usize::from(shape.slots.get());
        let held_words = usize::from(shape.button_codes.get()).div_ceil(BITS_PER_WORD);
        let axes = usize::from(shape.axes.get());
        Self {
            shape,
            headers: (0..slots)
                .map(|_| CacheAligned(SlotHeader::default()))
                .collect(),
            held: SlotLines::new(slots, held_words),
            axes: SlotLines::new(slots, axes * AXIS_WORDS),
            stale_reads: (0..slots).map(|_| AtomicU64::new(0)).collect(),
            native_kinds: AtomicU32::new(0),
        }
    }

    /// What each slot reserves.
    pub fn shape(&self) -> BoardShape {
        self.shape
    }

    /// Whether `code` names a button or a key a slot holds.
    #[inline]
    pub fn knows_button(&self, code: u16) -> bool {
        code < self.shape.button_codes.get()
    }

    /// Whether `axis` names an axis a slot holds.
    #[inline]
    pub fn knows_axis(&self, axis: u16) -> bool {
        axis < self.shape.axes.get()
    }

    /// Readies slot `slot` for a device just attached: no button held, every axis at rest,
    /// written by one producer or, `injected`, by any thread. The sums are not reset: they
    /// only grow, and a reader reads their differences.
    pub(crate) fn ready_slot(&self, slot: usize, injected: bool) {
        let Some(header) = self.headers.get(slot) else {
            return;
        };
        header.injected.store(injected, Ordering::Relaxed);
        for word in self.held.of(slot) {
            word.store(0, Ordering::Relaxed);
        }
        // Under the sequence number: a reader that crosses it never takes the times of the
        // device before for a whole reading.
        let sequence = self.begin_write(header);
        for word in self.axes.of(slot) {
            word.store(0, Ordering::Relaxed);
        }
        header
            .sequence
            .store(sequence + WRITE_SPAN, Ordering::Release);
        header.newest_at.store(0, Ordering::Relaxed);
        if let Some(count) = self.stale_reads.get(slot) {
            count.store(0, Ordering::Relaxed);
        }
    }

    // ----- the writers ------------------------------------------------------------------

    /// Adds a motion of `kind` (relative or wheel) to the sums of `slot`: an atomic addition,
    /// right whatever the order of the writers.
    #[inline]
    pub(crate) fn add_motion(&self, slot: usize, kind: InputKind, delta: [f64; PAIR_PARTS]) {
        let (Some(header), Some(sums)) = (self.headers.get(slot), MotionSum::of_kind(kind)) else {
            return;
        };
        for (sum, delta) in sums.into_iter().zip(delta) {
            header.sums[sum.rank()].fetch_add(to_sum_steps(delta), Ordering::Relaxed);
        }
    }

    /// Holds or releases button `code` of `slot`; returns whether it was held before. An
    /// atomic « or » or « and » on its bit: right whatever the order of the writers.
    #[inline]
    pub(crate) fn set_held(&self, slot: usize, code: u16, down: bool) -> bool {
        let Some((word, bit)) = self.held_word(slot, code) else {
            return false;
        };
        let before = if down {
            word.fetch_or(bit, Ordering::Relaxed)
        } else {
            word.fetch_and(!bit, Ordering::Relaxed)
        };
        before & bit != 0
    }

    /// Writes the value of axis `axis` of the real device of `slot`, at `at`: its one
    /// producer only, under the sequence number of the slot. The newest instant of the slot is
    /// the caller's to note (`note_time`), once per event.
    #[inline]
    pub(crate) fn write_axis(&self, slot: usize, axis: u16, value: f32, at: Nanos) {
        if !self.knows_axis(axis) {
            return;
        }
        let Some(header) = self.headers.get(slot) else {
            return;
        };
        let sequence = self.begin_write(header);
        if let Some((word, time)) = self.axis_words(slot, usize::from(axis)) {
            word.store(u64::from(value.to_bits()), Ordering::Relaxed);
            time.store(at.0, Ordering::Relaxed);
        }
        header
            .sequence
            .store(sequence + WRITE_SPAN, Ordering::Release);
    }

    /// Marks the start of a write under the sequence number of a slot: its number goes odd.
    /// Returns the number it had.
    fn begin_write(&self, header: &SlotHeader) -> u64 {
        let sequence = header.sequence.load(Ordering::Relaxed);
        header.sequence.store(sequence + 1, Ordering::Relaxed);
        fence(Ordering::Release);
        sequence
    }

    /// Writes the value of axis `axis` of the injected device of `slot`, with the number of
    /// its injection, in one word: any thread may call it. The newest instant of the slot is
    /// the caller's to note (`note_time`), once per event.
    #[inline]
    pub(crate) fn inject_axis(&self, slot: usize, axis: u16, value: f32, number: u32) {
        self.store_injected_axis(slot, usize::from(axis), injected_axis_word(value, number));
    }

    /// The word of axis `axis` of the injected device of `slot`: its value and the number of
    /// its injection. One load.
    pub(crate) fn injected_axis(&self, slot: usize, axis: usize) -> u64 {
        self.axis_words(slot, axis)
            .map_or(0, |(word, _)| word.load(Ordering::Relaxed))
    }

    /// Writes the word of axis `axis` of the injected device of `slot`, in one store.
    pub(crate) fn store_injected_axis(&self, slot: usize, axis: usize, packed: u64) {
        if let Some((word, _)) = self.axis_words(slot, axis) {
            word.store(packed, Ordering::Relaxed);
        }
    }

    /// Sets the bits `set` and clears the bits `clear` of the word `word` of held buttons of
    /// `slot`: an atomic « or » and an atomic « and », each only when it changes a bit.
    pub(crate) fn correct_held(&self, slot: usize, word: usize, set: u64, clear: u64) {
        let Some(bits) = self.held.word(slot, word) else {
            return;
        };
        if set != 0 {
            bits.fetch_or(set, Ordering::Relaxed);
        }
        if clear != 0 {
            bits.fetch_and(!clear, Ordering::Relaxed);
        }
    }

    /// Notes an event of `slot` at `at`: the newest instant of the slot only grows. An
    /// injected device takes the maximum of its writers; a real device has one producer,
    /// whose instants never go back, so a store keeps the maximum without a read-modify-write.
    #[inline]
    pub(crate) fn note_time(&self, slot: usize, at: Nanos) {
        if let Some(header) = self.headers.get(slot) {
            if header.injected.load(Ordering::Relaxed) {
                header.newest_at.fetch_max(at.0, Ordering::Relaxed);
            } else {
                header.newest_at.store(at.0, Ordering::Relaxed);
            }
        }
    }

    /// Puts every axis of the real device of `slot` at rest, at `at`, under its sequence
    /// number: its producer does it when the device leaves.
    pub(crate) fn rest_axes(&self, slot: usize, at: Nanos) {
        let Some(header) = self.headers.get(slot) else {
            return;
        };
        let sequence = self.begin_write(header);
        for axis in 0..usize::from(self.shape.axes.get()) {
            if let Some((word, time)) = self.axis_words(slot, axis) {
                word.store(0, Ordering::Relaxed);
                time.store(at.0, Ordering::Relaxed);
            }
        }
        header
            .sequence
            .store(sequence + WRITE_SPAN, Ordering::Release);
    }

    // ----- the readers ------------------------------------------------------------------

    /// The kinds served natively now: the other producer writes no record of them.
    #[inline]
    pub fn native_kinds(&self) -> InputKinds {
        InputKinds(self.native_kinds.load(Ordering::Acquire))
    }

    /// A sum of motion of `slot`, in steps of `MOTION_SUM_SCALE`.
    #[inline]
    pub fn motion_sum(&self, slot: usize, sum: MotionSum) -> i64 {
        self.headers
            .get(slot)
            .map_or(0, |header| header.sums[sum.rank()].load(Ordering::Relaxed))
    }

    /// Whether button `code` of `slot` is held.
    #[inline]
    pub fn is_held(&self, slot: usize, code: u16) -> bool {
        self.held_word(slot, code)
            .is_some_and(|(word, bit)| word.load(Ordering::Relaxed) & bit != 0)
    }

    /// The word `word` of held buttons of `slot`: bit `b` is the code `64 × word + b`.
    #[inline]
    pub fn held_bits(&self, slot: usize, word: usize) -> u64 {
        self.held
            .word(slot, word)
            .map_or(0, |bits| bits.load(Ordering::Relaxed))
    }

    /// The words of held buttons of a slot.
    pub fn held_words_per_slot(&self) -> usize {
        self.held.words
    }

    /// The newest instant of an event of `slot`.
    pub fn newest_at(&self, slot: usize) -> Nanos {
        Nanos(
            self.headers
                .get(slot)
                .map_or(0, |header| header.newest_at.load(Ordering::Relaxed)),
        )
    }

    /// The reads of `slot` that gave the previous reading back (`input.read_stale`).
    pub fn stale_reads(&self, slot: usize) -> u64 {
        self.stale_reads
            .get(slot)
            .map_or(0, |count| count.load(Ordering::Relaxed))
    }

    /// Reads the axes of `slot` into `snapshot`: for a real device, under its sequence
    /// number, at most `1 + retries` tries (`input.read_retries`), then the previous reading
    /// is kept and counted; for an injected device, one load per axis. Never waits, never
    /// allocates.
    pub fn read_axes(&self, slot: usize, snapshot: &mut AxisSnapshot, retries: u32) -> AxisRead {
        let Some(header) = self.headers.get(slot) else {
            return AxisRead::Stale { tries: 0 };
        };
        if header.injected.load(Ordering::Relaxed) {
            for (out, word) in snapshot
                .values
                .iter_mut()
                .zip(self.axes.of(slot).step_by(AXIS_WORDS))
            {
                *out = axis_value(word.load(Ordering::Relaxed));
            }
            let newest = header.newest_at.load(Ordering::Relaxed);
            snapshot.times.fill(newest);
            return AxisRead::Fresh { tries: 1 };
        }
        let mut tries = 0;
        while tries <= retries {
            tries += 1;
            let before = header.sequence.load(Ordering::Acquire);
            if before & 0b1 != 0 {
                continue;
            }
            let mut words = self.axes.of(slot);
            for (value, time) in snapshot
                .scratch_values
                .iter_mut()
                .zip(snapshot.scratch_times.iter_mut())
            {
                let (Some(word), Some(at)) = (words.next(), words.next()) else {
                    break;
                };
                *value = axis_value(word.load(Ordering::Relaxed));
                *time = at.load(Ordering::Relaxed);
            }
            fence(Ordering::Acquire);
            if header.sequence.load(Ordering::Relaxed) == before {
                // The whole reading becomes the kept one; the previous one is the next scratch.
                core::mem::swap(&mut snapshot.values, &mut snapshot.scratch_values);
                core::mem::swap(&mut snapshot.times, &mut snapshot.scratch_times);
                return AxisRead::Fresh { tries };
            }
        }
        if let Some(count) = self.stale_reads.get(slot) {
            count.fetch_add(1, Ordering::Relaxed);
        }
        AxisRead::Stale { tries }
    }

    // ----- the places -------------------------------------------------------------------

    /// The value word and the time word of axis `axis` of `slot`.
    #[inline]
    fn axis_words(&self, slot: usize, axis: usize) -> Option<(&AtomicU64, &AtomicU64)> {
        let first = axis * AXIS_WORDS;
        Some((
            self.axes.word(slot, first)?,
            self.axes.word(slot, first + 1)?,
        ))
    }

    /// The word of held buttons of `slot` that holds `code`, and its bit there.
    fn held_word(&self, slot: usize, code: u16) -> Option<(&AtomicU64, u64)> {
        if !self.knows_button(code) {
            return None;
        }
        let (word, bit) = t3dd_collections::bit_place(usize::from(code));
        Some((self.held.word(slot, word)?, bit))
    }

    /// Leaves the sequence number of `slot` odd, as a producer stopped in the middle of a
    /// write would: for the test that proves a read stays bounded.
    #[cfg(test)]
    fn hold_write_open(&self, slot: usize) {
        if let Some(header) = self.headers.get(slot) {
            self.begin_write(header);
        }
    }
}

/// The value of an axis from its word: its low 32 bits; an injected axis keeps the number of
/// its injection above them.
fn axis_value(word: u64) -> f32 {
    f32::from_bits(u32::try_from(word & u64::from(u32::MAX)).unwrap_or(0))
}

/// The word of an injected axis: its value in the low 32 bits, the number of its injection
/// above them.
pub(crate) fn injected_axis_word(value: f32, number: u32) -> u64 {
    u64::from(value.to_bits()) | (u64::from(number) << INJECTED_VALUE_BITS)
}

#[cfg(test)]
mod tests {
    use core::num::NonZeroU16;
    use core::sync::atomic::Ordering;

    use t3dd_base::Nanos;

    use super::{
        AxisRead, AxisSnapshot, BoardShape, InputStateBoard, MotionSum, from_sum_steps,
        to_sum_steps,
    };
    use crate::record::InputKind;

    fn shape() -> BoardShape {
        BoardShape {
            slots: NonZeroU16::MIN.saturating_add(3),
            button_codes: NonZeroU16::MIN.saturating_add(299),
            axes: NonZeroU16::MIN.saturating_add(5),
        }
    }

    #[test]
    fn slots_never_share_a_line_of_cache() {
        let board = InputStateBoard::new(shape());
        assert_eq!(
            core::mem::align_of::<super::Line>(),
            usize::try_from(t3dd_alloc::CACHE_ALIGNMENT_BYTES).unwrap_or(0)
        );
        // 300 codes are five words, in lines of their own per slot; six axes and their times,
        // twelve words, too.
        for slot in 0..4 {
            let first_line = &board.held.lines[slot * board.held.per_slot].0[0];
            assert!(
                board
                    .held
                    .word(slot, 0)
                    .is_some_and(|word| core::ptr::eq(word, first_line))
            );
            // The value and the time of an axis share one line.
            let axis_line = &board.axes.lines[slot * board.axes.per_slot].0;
            assert!(board.axis_words(slot, 0).is_some_and(|(value, time)| {
                core::ptr::eq(value, &axis_line[0]) && core::ptr::eq(time, &axis_line[1])
            }));
        }
        assert!(board.held.word(0, 5).is_none());
    }

    #[test]
    fn a_shape_never_passes_the_codes_of_the_format() {
        let wide = BoardShape {
            slots: NonZeroU16::MIN,
            button_codes: NonZeroU16::MAX,
            axes: NonZeroU16::MAX,
        };
        let board = InputStateBoard::new(wide);
        assert!(board.knows_button(super::BUTTON_CODES - 1));
        assert!(!board.knows_button(super::BUTTON_CODES));
        assert!(board.knows_axis(super::AXIS_CODES - 1));
        assert!(!board.knows_axis(super::AXIS_CODES));
        assert_eq!(InputStateBoard::new(shape()).shape(), shape());
    }

    #[test]
    fn board_read_is_bounded() {
        let board = InputStateBoard::new(shape());
        let mut snapshot = AxisSnapshot::new(shape().axes);
        board.write_axis(1, 2, 0.5, Nanos(10));
        assert_eq!(
            board.read_axes(1, &mut snapshot, 4),
            AxisRead::Fresh { tries: 1 }
        );
        assert_eq!(snapshot.values()[2], 0.5);
        assert_eq!(snapshot.times()[2], 10);
        // A producer stopped in the middle of a write: the reader tries 1 + retries times,
        // then keeps the previous reading and counts it.
        board.hold_write_open(1);
        assert_eq!(
            board.read_axes(1, &mut snapshot, 4),
            AxisRead::Stale { tries: 5 }
        );
        assert_eq!(
            board.read_axes(1, &mut snapshot, 0),
            AxisRead::Stale { tries: 1 }
        );
        assert_eq!(snapshot.values()[2], 0.5);
        assert_eq!(board.stale_reads(1), 2);
        assert_eq!(board.stale_reads(0), 0);
        // The next device of the slot does not take the stale reads of the one before.
        board.ready_slot(1, false);
        assert_eq!(board.stale_reads(1), 0);
        // A slot readied for the next device writes its axes under its sequence number: a
        // read that crosses it tries again.
        board.write_axis(2, 0, 0.25, Nanos(20));
        let mut other = AxisSnapshot::new(shape().axes);
        board.read_axes(2, &mut other, 0);
        let sequence = board.headers[2].sequence.load(Ordering::Relaxed);
        board.ready_slot(2, false);
        assert_eq!(
            board.headers[2].sequence.load(Ordering::Relaxed),
            sequence + super::WRITE_SPAN
        );
        assert_eq!(
            board.read_axes(2, &mut other, 0),
            AxisRead::Fresh { tries: 1 }
        );
        assert_eq!((other.values()[0], other.times()[0]), (0.0, 0));
    }

    #[test]
    fn readers_read_differences_of_monotonic_sums() {
        let board = InputStateBoard::new(shape());
        let before = board.motion_sum(0, MotionSum::RelativeX);
        board.add_motion(0, InputKind::Relative, [1.5, -2.0]);
        board.add_motion(0, InputKind::Relative, [0.25, 0.0]);
        board.add_motion(0, InputKind::Wheel, [0.0, 3.0]);
        let after = board.motion_sum(0, MotionSum::RelativeX);
        assert_eq!(from_sum_steps(after - before), 1.75);
        assert_eq!(
            from_sum_steps(board.motion_sum(0, MotionSum::RelativeY)),
            -2.0
        );
        assert_eq!(from_sum_steps(board.motion_sum(0, MotionSum::WheelY)), 3.0);
        assert_eq!(to_sum_steps(f64::NAN), 0);
    }

    #[test]
    fn held_bits_and_injected_axes_take_several_writers() {
        let board = InputStateBoard::new(shape());
        board.ready_slot(3, true);
        std::thread::scope(|scope| {
            for writer in 0..4_u16 {
                let board = &board;
                scope.spawn(move || {
                    for code in (writer * 70)..(writer * 70 + 70) {
                        board.set_held(3, code, true);
                    }
                    board.inject_axis(3, writer, f32::from(writer), u32::from(writer));
                    board.note_time(3, Nanos(5));
                    board.add_motion(3, InputKind::Relative, [1.0, 0.0]);
                });
            }
        });
        assert!((0..280).all(|code| board.is_held(3, code)));
        assert!(!board.is_held(3, 280));
        assert!(!board.set_held(3, 299, true));
        assert!(board.set_held(3, 299, false));
        assert!(!board.knows_button(300));
        assert_eq!(
            from_sum_steps(board.motion_sum(3, MotionSum::RelativeX)),
            4.0
        );
        let mut snapshot = AxisSnapshot::new(shape().axes);
        assert_eq!(
            board.read_axes(3, &mut snapshot, 0),
            AxisRead::Fresh { tries: 1 }
        );
        assert_eq!(&snapshot.values()[..4], &[0.0, 1.0, 2.0, 3.0]);
        assert_eq!(board.newest_at(3), Nanos(5));
    }
}
