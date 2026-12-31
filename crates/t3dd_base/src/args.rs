//! Encoded arguments: the values of a record of the journal or of an error message, in
//! slots of 8 bytes with a 4-bit kind each. Every value is copied, a text included: no
//! reference is ever stored, so a buffer turns into words and back without `unsafe`, and
//! reads alone, without its template. Formatting happens only when read.

use core::fmt;

use crate::error::ErrorCode;
use crate::handle::RawHandle;
use crate::id::{AssetId, PlayerId, StableId};
use crate::label::NameKey;
use crate::module::ModuleName;
use crate::rate::{RATE_TEXT_BYTES, Rate};
use crate::text::halves;
use crate::time::{FrameIndex, NanoDuration, Nanos, TickIndex, TrackId};

/// Fixed (structure): the bytes of a slot, one word of 64 bits.
const SLOT_BYTES: usize = size_of::<u64>();

/// Fixed (structure): the slots of a value of 128 bits.
const WIDE_SLOTS: usize = size_of::<u128>() / SLOT_BYTES;

/// Fixed (format): the bits of the kind of a slot, enough for the fifteen kinds, in the word of the
/// kinds that the history of the journal keeps
/// (`docs/specs/P1-coeur-du-moteur/001-socle-du-moteur-et-reglages/004-core-t3dd-base-handles-identifiants-t.md`
/// §3.3).
const KIND_BITS: usize = 4;

/// Fixed (structure): the mask of the bits of the kind of a slot.
const KIND_MASK: u64 = (1 << KIND_BITS) - 1;

/// Fixed (format): the slots of a record of the journal
/// (`docs/specs/P1-coeur-du-moteur/001-socle-du-moteur-et-reglages/004-core-t3dd-base-handles-identifiants-t.md`
/// §3.3).
pub const ENCODED_ARGS_SLOTS: usize = 12;

/// Fixed (format): the words of `EncodedArgs` as stored in the history of the journal: the
/// word of the kinds, then one word per slot.
pub const ENCODED_ARGS_WORDS: usize = ENCODED_ARGS_SLOTS + 1;

/// Fixed (structure): the slots of an error message, which keep `EngineError` under 128 bytes
/// (`docs/specs/P1-coeur-du-moteur/001-socle-du-moteur-et-reglages/004-core-t3dd-base-handles-identifiants-t.md`
/// §3.3).
pub const MESSAGE_ARGS_SLOTS: usize = 6;

/// Fixed (format): the first byte of a text holds its length on its low 7 bits.
const TEXT_LEN_MASK: u8 = 0x7f;

/// Fixed (format): the high bit of the first byte of a text marks it cut.
const TEXT_TRUNCATED: u8 = 0x80;

/// Fixed (format): what a cut text ends with, when written.
const TRUNCATION_MARK: &str = "…";

/// Fixed (format): an opening brace written twice in a template, which writes one.
pub(crate) const OPENING_BRACE_TWICE: &str = "{{";

/// Fixed (format): a closing brace written twice in a template, which writes one.
const CLOSING_BRACE_TWICE: &str = "}}";

/// Fixed (format): the kind of a slot, on 4 bits, by its number (`rank`), which the word of
/// the kinds and the history of the journal keep: a number never changes, and a retired one is
/// never reused. A value of 128 bits takes two slots, a text one slot for its length and
/// first bytes and as many as its bytes need; the slots after the first are
/// `Continuation`.
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
pub enum ArgKind {
    /// No value: the values end here.
    Empty,
    /// An unsigned integer.
    Unsigned,
    /// A signed integer.
    Signed,
    /// A real number, `f64`.
    Float,
    /// A boolean.
    Bool,
    /// A generational handle, written `17v3`.
    Handle,
    /// An interned name, by its number; its text comes from the reader's lookup.
    Name,
    /// A value of 128 bits, written as an `AssetId`: two slots.
    Wide,
    /// A duration in nanoseconds.
    Duration,
    /// An instant of the engine in nanoseconds.
    Instant,
    /// The index of a step.
    Tick,
    /// A text, copied.
    Text,
    /// The rest of the value of an earlier slot.
    Continuation,
    /// A `StableId`, written with its dash: two slots.
    StableId,
    /// A real number, `f32`, kept in its own bits and written as an `f32`.
    Float32,
}

// Every kind fits the bits of a kind, and the kinds of every slot leave the bit that says
// values were dropped within the word of the kinds: 64 bits for a record of the journal,
// 32 for an error message.
const _: () = assert!(
    ArgKind::ALL.len() <= 1 << KIND_BITS
        && ENCODED_ARGS_SLOTS * KIND_BITS < u64::BITS as usize
        && MESSAGE_ARGS_SLOTS * KIND_BITS < u32::BITS as usize
);

crate::define_choice_table!(pub(crate) ArgKind {
    Empty,
    Unsigned,
    Signed,
    Float,
    Bool,
    Handle,
    Name,
    Wide,
    Duration,
    Instant,
    Tick,
    Text,
    Continuation,
    StableId,
    Float32
} read wide);

/// The bit of the word of the kinds, past the kinds of the slots, that says values were
/// dropped for want of room.
fn dropped_bit(capacity: usize) -> u64 {
    1 << (KIND_BITS * capacity)
}

/// The word of a slot of 8 bytes.
fn slot_word(slot: &[u8]) -> u64 {
    let mut bytes = [0u8; SLOT_BYTES];
    bytes.copy_from_slice(slot);
    u64::from_le_bytes(bytes)
}

/// The arguments of a record of the journal: 104 bytes, a word of 12 kinds of 4 bits and
/// 12 slots of 8 bytes. Up to 12 values, or a text of 95 bytes.
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
pub struct EncodedArgs {
    kinds: u64,
    slots: [u8; ENCODED_ARGS_SLOTS * SLOT_BYTES],
}

impl EncodedArgs {
    /// Fixed (structure): no value.
    pub const EMPTY: Self = Self {
        kinds: 0,
        slots: [0; ENCODED_ARGS_SLOTS * SLOT_BYTES],
    };

    /// A writer that appends after the values already there.
    pub fn writer(&mut self) -> ArgWriter<'_> {
        ArgWriter::new(KindsWord::Log(&mut self.kinds), &mut self.slots)
    }

    /// A reader of the values.
    pub fn view(&self) -> ArgsView<'_> {
        ArgsView {
            kinds: self.kinds,
            slots: &self.slots,
        }
    }

    /// The buffer as words, for a ring read word by word: the kinds, then the slots.
    pub fn to_words(&self) -> [u64; ENCODED_ARGS_WORDS] {
        let mut words = [0; ENCODED_ARGS_WORDS];
        words[0] = self.kinds;
        let (slots, _) = self.slots.as_chunks::<SLOT_BYTES>();
        for (word, slot) in words[1..].iter_mut().zip(slots) {
            *word = u64::from_le_bytes(*slot);
        }
        words
    }

    /// The buffer from its words. Words our writer did not write (a ring damaged, a history
    /// of another version) are refused from their first slot that does not read: an unused
    /// kind, a continuation of nothing, a value of two slots without its second, a text past
    /// its slots, a handle of no generation. That slot and every one after it are emptied and
    /// the buffer marks values dropped, so that no later value is read under the name of the
    /// one refused. Words our writer wrote come back unchanged.
    pub fn from_words(words: &[u64; ENCODED_ARGS_WORDS]) -> Self {
        let mut args = Self::EMPTY;
        args.kinds = words[0];
        let (slots, _) = args.slots.as_chunks_mut::<SLOT_BYTES>();
        for (slot, word) in slots.iter_mut().zip(&words[1..]) {
            *slot = word.to_le_bytes();
        }
        let (end, refused) = args.view().values().read_end();
        let dropped = dropped_bit(ENCODED_ARGS_SLOTS);
        // The kinds of the slots read, and the mark of values dropped, which a refusal sets.
        let kept_kinds = (1_u64 << (KIND_BITS * end)) - 1;
        args.kinds &= kept_kinds | dropped;
        if refused {
            args.kinds |= dropped;
        }
        args.slots[end * SLOT_BYTES..].fill(0);
        args
    }

    /// The same values without the first `count`: the slots after them move to the front
    /// with their kinds, a text keeps its bytes and its mark of a cut, and the mark of values
    /// dropped stays. Used to read a record of the journal without its subject.
    pub fn without_leading(&self, count: usize) -> Self {
        let kind_of = |slot: usize| (self.kinds >> (KIND_BITS * slot)) & KIND_MASK;
        let continuation = ArgKind::Continuation.wide_word();
        // The slots the first `count` values take: one each, and the continuations after
        // them.
        let mut skip = 0;
        for _ in 0..count {
            if skip >= ENCODED_ARGS_SLOTS {
                break;
            }
            skip += 1;
            while skip < ENCODED_ARGS_SLOTS && kind_of(skip) == continuation {
                skip += 1;
            }
        }
        if skip == 0 {
            return *self;
        }
        let kinds_mask = dropped_bit(ENCODED_ARGS_SLOTS) - 1;
        let mut moved = Self::EMPTY;
        moved.kinds =
            ((self.kinds & kinds_mask) >> (KIND_BITS * skip)) | (self.kinds & !kinds_mask);
        let kept = (ENCODED_ARGS_SLOTS - skip) * SLOT_BYTES;
        moved.slots[..kept].copy_from_slice(&self.slots[skip * SLOT_BYTES..]);
        moved
    }
}

/// The arguments of an error message: 52 bytes, a word of 6 kinds of 4 bits and 6 slots of
/// 8 bytes. Up to 6 values, or a text of 47 bytes.
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
pub struct MessageArgs {
    kinds: u32,
    slots: [u8; MESSAGE_ARGS_SLOTS * SLOT_BYTES],
}

impl MessageArgs {
    /// Fixed (structure): no value.
    pub const EMPTY: Self = Self {
        kinds: 0,
        slots: [0; MESSAGE_ARGS_SLOTS * SLOT_BYTES],
    };

    /// A writer that appends after the values already there.
    pub fn writer(&mut self) -> ArgWriter<'_> {
        ArgWriter::new(KindsWord::Message(&mut self.kinds), &mut self.slots)
    }

    /// A reader of the values.
    pub fn view(&self) -> ArgsView<'_> {
        ArgsView {
            kinds: u64::from(self.kinds),
            slots: &self.slots,
        }
    }
}

/// The word of the kinds of the buffer a writer fills.
enum KindsWord<'a> {
    Log(&'a mut u64),
    Message(&'a mut u32),
}

/// Writes values into either buffer, in order. Never allocates, never fails: a value that
/// does not fit is dropped, the buffer marks it, and nothing more is written after it, so
/// that no later value takes its place under its name; a text that does not fit is cut at a
/// character boundary and marked cut.
pub struct ArgWriter<'a> {
    kinds: KindsWord<'a>,
    slots: &'a mut [u8],
    next: usize,
    /// Slots a text leaves free for the values still to come (`write_all`).
    reserved: usize,
    /// The values written or dropped: counted where a value's first slot gets its kind,
    /// or where it is dropped, so that each writing call counts one.
    values: usize,
}

impl<'a> ArgWriter<'a> {
    /// A writer that starts at the first empty slot.
    fn new(kinds: KindsWord<'a>, slots: &'a mut [u8]) -> Self {
        let word = match &kinds {
            KindsWord::Log(word) => **word,
            KindsWord::Message(word) => u64::from(**word),
        };
        let capacity = slots.len() / SLOT_BYTES;
        // After a dropped value, nothing more is written.
        let next = if word & dropped_bit(capacity) != 0 {
            capacity
        } else {
            (0..capacity)
                .find(|&slot| (word >> (KIND_BITS * slot)) & KIND_MASK == 0)
                .unwrap_or(capacity)
        };
        Self {
            kinds,
            slots,
            next,
            reserved: 0,
            values: 0,
        }
    }

    /// Writes `values` in order, each through its `EncodeArg`. A text leaves the slots of
    /// the values after it that can still be written (`EncodeArg::slots`: two for an
    /// identifier of 128 bits): only the first ones that fit beside its first slot, since
    /// nothing is written after a value dropped. A value whose encoding writes no value, or
    /// more than one, is taken back and dropped.
    pub fn write_all(&mut self, values: &[&dyn EncodeArg]) {
        for (at, value) in values.iter().enumerate() {
            let first_slot = self.next;
            if !self.write_one(*value, 0) || self.kind_at(first_slot) != ArgKind::Text {
                continue;
            }
            // A text took what it needed; the values after it may need some of it back.
            let after = &values[at + 1..];
            if self.capacity() - self.next >= WIDE_SLOTS * after.len() {
                // Each value after takes at most two slots: all of them fit.
                continue;
            }
            let reserved = room_after(after, self.capacity() - first_slot - 1);
            if self.next + reserved > self.capacity() {
                self.take_back(first_slot);
                self.values -= 1;
                self.write_one(*value, reserved);
            }
        }
    }

    /// Writes `value` through its `EncodeArg`, a text leaving `reserved` slots; takes it back
    /// and drops it when its encoding writes no value or more than one. Whether it was
    /// written.
    fn write_one(&mut self, value: &dyn EncodeArg, reserved: usize) -> bool {
        let (first_slot, written_before) = (self.next, self.values);
        self.reserved = reserved;
        value.encode(self);
        self.reserved = 0;
        let written = self.values - written_before == 1;
        if !written {
            self.take_back(first_slot);
            self.mark_dropped();
        }
        self.values = written_before + 1;
        written
    }

    /// The kind of `slot`; `Empty` past the buffer.
    fn kind_at(&self, slot: usize) -> ArgKind {
        if slot >= self.capacity() {
            return ArgKind::Empty;
        }
        let word = match &self.kinds {
            KindsWord::Log(word) => **word,
            KindsWord::Message(word) => u64::from(**word),
        };
        ArgKind::from_wide_word((word >> (KIND_BITS * slot)) & KIND_MASK).unwrap_or(ArgKind::Empty)
    }

    /// The slots the one value written so far takes: a text counts one, the least it takes.
    fn slots_of_value(&self) -> usize {
        if self.kind_at(0) == ArgKind::Text {
            1
        } else {
            self.next
        }
    }

    /// Takes back the slots from `first_slot` on: their kinds and their bytes.
    fn take_back(&mut self, first_slot: usize) {
        let capacity = self.capacity();
        if first_slot >= capacity {
            return;
        }
        // The kinds of the slots before `first_slot`, and the dropped bit, are kept.
        let kept = ((1_u64 << (KIND_BITS * first_slot)) - 1) | dropped_bit(capacity);
        match &mut self.kinds {
            KindsWord::Log(word) => **word &= kept,
            // The kinds of a message and its dropped bit are its low
            // `MESSAGE_ARGS_SLOTS * KIND_BITS + 1` bits, within 32 (checked at compile time).
            KindsWord::Message(word) => **word &= crate::integer::saturated_u32_of(kept),
        }
        self.slots[first_slot * SLOT_BYTES..].fill(0);
        self.next = first_slot;
    }

    /// The slots of the buffer.
    fn capacity(&self) -> usize {
        self.slots.len() / SLOT_BYTES
    }

    /// Sets `bits` in the word of the kinds.
    fn mark(&mut self, bits: u64) {
        match &mut self.kinds {
            KindsWord::Log(word) => **word |= bits,
            // The bits of a message, `MESSAGE_ARGS_SLOTS` kinds and the dropped bit, are its
            // low `MESSAGE_ARGS_SLOTS * KIND_BITS + 1`, within 32 (checked at compile time).
            KindsWord::Message(word) => **word |= u32::try_from(bits).unwrap_or(0),
        }
    }

    /// Gives `slot` its kind; the first slot of a value counts the value.
    fn set_kind(&mut self, slot: usize, kind: ArgKind) {
        if kind != ArgKind::Continuation {
            self.values += 1;
        }
        self.mark(kind.wide_word() << (KIND_BITS * slot));
    }

    /// Says that a value was dropped, counts it, and writes nothing more.
    fn mark_dropped(&mut self) {
        self.values += 1;
        self.mark(dropped_bit(self.capacity()));
        self.next = self.capacity();
    }

    /// Writes one slot.
    fn put(&mut self, kind: ArgKind, word: u64) {
        if self.next >= self.capacity() {
            self.mark_dropped();
            return;
        }
        let at = self.next * SLOT_BYTES;
        self.slots[at..at + SLOT_BYTES].copy_from_slice(&word.to_le_bytes());
        self.set_kind(self.next, kind);
        self.next += 1;
    }

    /// An unsigned integer.
    pub fn unsigned(&mut self, value: u64) {
        self.put(ArgKind::Unsigned, value);
    }

    /// A signed integer.
    pub fn signed(&mut self, value: i64) {
        self.put(ArgKind::Signed, u64::from_le_bytes(value.to_le_bytes()));
    }

    /// A real number.
    pub fn float(&mut self, value: f64) {
        self.put(ArgKind::Float, value.to_bits());
    }

    /// A boolean.
    pub fn bool(&mut self, value: bool) {
        self.put(ArgKind::Bool, u64::from(value));
    }

    /// A generational handle.
    pub fn handle(&mut self, value: RawHandle) {
        self.put(ArgKind::Handle, value.to_word());
    }

    /// An interned name, by its number.
    pub fn name(&mut self, raw: u32) {
        self.put(ArgKind::Name, u64::from(raw));
    }

    /// A real number of 32 bits, kept in its bits and written as an `f32`.
    pub fn float32(&mut self, value: f32) {
        self.put(ArgKind::Float32, u64::from(value.to_bits()));
    }

    /// A value of 128 bits, in two slots, written as an `AssetId`: dropped whole when two
    /// do not remain.
    pub fn wide(&mut self, value: u128) {
        self.put_two(ArgKind::Wide, value);
    }

    /// A `StableId`, in two slots, written with its dash: dropped whole when two do not
    /// remain.
    pub fn stable_id(&mut self, value: StableId) {
        self.put_two(ArgKind::StableId, value.to_bits());
    }

    /// Writes a value of 128 bits in two slots, low half first.
    fn put_two(&mut self, kind: ArgKind, value: u128) {
        if self.capacity() - self.next < WIDE_SLOTS {
            self.mark_dropped();
            return;
        }
        let (high, low) = halves(value);
        self.put(kind, low);
        self.put(ArgKind::Continuation, high);
    }

    /// A duration.
    pub fn duration(&mut self, value: NanoDuration) {
        self.put(ArgKind::Duration, value.0);
    }

    /// An instant of the engine.
    pub fn instant(&mut self, value: Nanos) {
        self.put(ArgKind::Instant, value.0);
    }

    /// The index of a step.
    pub fn tick(&mut self, value: TickIndex) {
        self.put(ArgKind::Tick, value.0);
    }

    /// A text, copied: its length, then its bytes, over as many slots as they need. It
    /// leaves the slots of the values still to come (`write_all`); when what remains
    /// cannot hold it, it is cut at a character boundary and marked.
    pub fn text(&mut self, value: &str) {
        let remaining = self.capacity() - self.next;
        if remaining == 0 {
            self.mark_dropped();
            return;
        }
        // At least one slot, and never more than remain.
        let room_slots = remaining.saturating_sub(self.reserved).max(1);
        let room = (room_slots * SLOT_BYTES - 1).min(usize::from(TEXT_LEN_MASK));
        let (kept, truncated) = if value.len() <= room {
            (value, false)
        } else {
            let mut cut = room;
            while !value.is_char_boundary(cut) {
                cut -= 1;
            }
            (&value[..cut], true)
        };
        // At most 95 bytes: below the mask.
        let length = u8::try_from(kept.len()).unwrap_or(TEXT_LEN_MASK);
        let start = self.next * SLOT_BYTES;
        let used_slots = (1 + kept.len()).div_ceil(SLOT_BYTES);
        let end = start + used_slots * SLOT_BYTES;
        self.slots[start] = if truncated {
            length | TEXT_TRUNCATED
        } else {
            length
        };
        self.slots[start + 1..start + 1 + kept.len()].copy_from_slice(kept.as_bytes());
        self.slots[start + 1 + kept.len()..end].fill(0);
        self.set_kind(self.next, ArgKind::Text);
        for slot in self.next + 1..self.next + used_slots {
            self.set_kind(slot, ArgKind::Continuation);
        }
        self.next += used_slots;
    }
}

/// The slots the first `values` that fit in `room` slots take, in order: a value that does
/// not fit is dropped and none after it is written, so those after it need no room.
fn room_after(values: &[&dyn EncodeArg], room: usize) -> usize {
    let mut taken = 0;
    for value in values {
        let slots = value.slots();
        if taken + slots > room {
            break;
        }
        taken += slots;
    }
    taken
}

/// A value read from encoded arguments.
#[derive(Clone, Copy, PartialEq, Debug)]
pub enum ArgValue<'a> {
    /// An unsigned integer.
    Unsigned(u64),
    /// A signed integer.
    Signed(i64),
    /// A real number.
    Float(f64),
    /// A boolean.
    Bool(bool),
    /// A generational handle.
    Handle(RawHandle),
    /// An interned name, by its number.
    Name(u32),
    /// A value of 128 bits, written as an `AssetId`.
    Wide(u128),
    /// A `StableId`.
    StableId(StableId),
    /// A real number of 32 bits.
    Float32(f32),
    /// A duration.
    Duration(NanoDuration),
    /// An instant of the engine.
    Instant(Nanos),
    /// The index of a step.
    Tick(TickIndex),
    /// A text, and whether it was cut.
    Text {
        /// The text kept.
        text: &'a str,
        /// Whether it was cut to fit.
        truncated: bool,
    },
}

/// Reads encoded arguments, without their template and without reference inside.
#[derive(Clone, Copy, Debug)]
pub struct ArgsView<'a> {
    kinds: u64,
    slots: &'a [u8],
}

impl<'a> ArgsView<'a> {
    /// The values, in order.
    pub fn values(&self) -> ArgValues<'a> {
        ArgValues {
            kinds: self.kinds,
            slots: self.slots,
            next: 0,
        }
    }

    /// The value at `index`, counted in values, not in slots.
    pub fn value(&self, index: usize) -> Option<ArgValue<'a>> {
        self.values().nth(index)
    }

    /// Whether values were dropped for want of room.
    pub fn dropped(&self) -> bool {
        self.kinds & dropped_bit(self.slots.len() / SLOT_BYTES) != 0
    }

    /// Whether there is no value.
    pub fn is_empty(&self) -> bool {
        self.values().next().is_none()
    }
}

/// The values of encoded arguments, in order.
#[derive(Clone, Debug)]
pub struct ArgValues<'a> {
    kinds: u64,
    slots: &'a [u8],
    next: usize,
}

impl<'a> ArgValues<'a> {
    /// The slots of the buffer.
    fn capacity(&self) -> usize {
        self.slots.len() / SLOT_BYTES
    }

    /// The kind of `slot`; `None` past the buffer or for an unused number.
    fn kind(&self, slot: usize) -> Option<ArgKind> {
        if slot >= self.capacity() {
            return None;
        }
        ArgKind::from_wide_word((self.kinds >> (KIND_BITS * slot)) & KIND_MASK)
    }

    /// The word of `slot`.
    fn word(&self, slot: usize) -> u64 {
        let at = slot * SLOT_BYTES;
        self.slots.get(at..at + SLOT_BYTES).map_or(0, slot_word)
    }

    /// A value of 128 bits whose low half is `low`: its high half is the next slot, read
    /// and passed; `None` when that slot does not continue the value.
    fn second_half(&mut self, low: u64) -> Option<u128> {
        if self.kind(self.next) != Some(ArgKind::Continuation) {
            return None;
        }
        self.next += 1;
        let high = self.word(self.next - 1);
        Some((u128::from(high) << 64) | u128::from(low))
    }

    /// Whether the `count` slots from `slot` on are within the buffer and all continue a
    /// value.
    fn continued(&self, slot: usize, count: usize) -> bool {
        (slot..slot + count).all(|at| self.kind(at) == Some(ArgKind::Continuation))
    }

    /// Reads to the end: the slot where the values end, and whether they end on a slot that
    /// does not read rather than on an empty slot or the end of the buffer.
    fn read_end(mut self) -> (usize, bool) {
        loop {
            let slot = self.next;
            match self.step() {
                Step::Value(_) => {}
                Step::End => return (slot.min(self.capacity()), false),
                Step::Refused => return (slot, true),
            }
        }
    }

    /// Reads the value at the place of the reader.
    fn step(&mut self) -> Step<'a> {
        if self.next >= self.capacity() {
            return Step::End;
        }
        let slot = self.next;
        self.next += 1;
        let word = self.word(slot);
        let value = match self.kind(slot) {
            Some(ArgKind::Empty) => return Step::End,
            Some(ArgKind::Unsigned) => ArgValue::Unsigned(word),
            Some(ArgKind::Signed) => ArgValue::Signed(i64::from_le_bytes(word.to_le_bytes())),
            Some(ArgKind::Float) => ArgValue::Float(f64::from_bits(word)),
            Some(ArgKind::Bool) => ArgValue::Bool(word != 0),
            Some(ArgKind::Handle) => match RawHandle::from_word(word) {
                Some(handle) => ArgValue::Handle(handle),
                None => return Step::Refused,
            },
            Some(ArgKind::Name) => ArgValue::Name(crate::low_half(word)),
            Some(ArgKind::Wide) => match self.second_half(word) {
                Some(value) => ArgValue::Wide(value),
                None => return Step::Refused,
            },
            Some(ArgKind::StableId) => match self.second_half(word) {
                Some(value) => ArgValue::StableId(StableId::from_bits(value)),
                None => return Step::Refused,
            },
            Some(ArgKind::Float32) => ArgValue::Float32(f32::from_bits(crate::low_half(word))),
            Some(ArgKind::Duration) => ArgValue::Duration(NanoDuration(word)),
            Some(ArgKind::Instant) => ArgValue::Instant(Nanos(word)),
            Some(ArgKind::Tick) => ArgValue::Tick(TickIndex(word)),
            Some(ArgKind::Text) => {
                let (text, truncated, used_slots) = self.text(slot);
                if !self.continued(slot + 1, used_slots - 1) {
                    return Step::Refused;
                }
                self.next = slot + used_slots;
                ArgValue::Text { text, truncated }
            }
            // A slot that continues nothing, or an unused number.
            Some(ArgKind::Continuation) | None => return Step::Refused,
        };
        Step::Value(value)
    }

    /// The text that starts at `slot`, whether it was cut, and the slots it takes.
    fn text(&self, slot: usize) -> (&'a str, bool, usize) {
        let slots: &'a [u8] = self.slots;
        let start = slot * SLOT_BYTES;
        let first = slots.get(start).copied().unwrap_or(0);
        let length = usize::from(first & TEXT_LEN_MASK);
        let after = slots.get(start + 1..).unwrap_or_default();
        let bytes = &after[..length.min(after.len())];
        // Written by `ArgWriter`, the bytes are whole characters; read from words of
        // another origin, they keep their longest valid start, marked cut.
        let (text, whole) = match core::str::from_utf8(bytes) {
            Ok(text) => (text, true),
            Err(error) => (
                core::str::from_utf8(&bytes[..error.valid_up_to()]).unwrap_or_default(),
                false,
            ),
        };
        (
            text,
            first & TEXT_TRUNCATED != 0 || !whole,
            (1 + length).div_ceil(SLOT_BYTES),
        )
    }
}

/// What a reader finds at its place.
enum Step<'a> {
    /// A value.
    Value(ArgValue<'a>),
    /// No more value: an empty slot, or the end of the buffer.
    End,
    /// A slot that does not read, which only words our writer did not write hold.
    Refused,
}

impl<'a> Iterator for ArgValues<'a> {
    type Item = ArgValue<'a>;

    /// The next value. The values end at an empty slot, and at a slot that does not read:
    /// no value after it is read in its place.
    fn next(&mut self) -> Option<ArgValue<'a>> {
        match self.step() {
            Step::Value(value) => Some(value),
            Step::End | Step::Refused => {
                self.next = self.capacity();
                None
            }
        }
    }
}

/// A value that can enter encoded arguments. Each crate implements it for its own types
/// (`NameId` in the collections, `EntityHandle` in the ECS).
///
/// The contract: `encode` writes **exactly one value**, by one call of the writer (one
/// text, one number, one identifier). The names of a template count values, so a value
/// written as two would shift every later one under the wrong name: `write_all` takes back
/// an encoding that writes none or more than one, and drops that value.
pub trait EncodeArg {
    /// Writes the value: exactly one call of the writer.
    fn encode(&self, out: &mut ArgWriter<'_>);

    /// The slots the value takes: one, and two for what is written by `wide` or
    /// `stable_id`. A text before it leaves them free; a text itself counts one, the least
    /// it takes. Measured by encoding the value apart, on the stack: a type that wraps an
    /// identifier of 128 bits needs to say nothing.
    fn slots(&self) -> usize {
        let mut apart = MessageArgs::EMPTY;
        let mut writer = apart.writer();
        self.encode(&mut writer);
        writer.slots_of_value()
    }
}

impl<T: EncodeArg + ?Sized> EncodeArg for &T {
    fn encode(&self, out: &mut ArgWriter<'_>) {
        (**self).encode(out);
    }

    fn slots(&self) -> usize {
        (**self).slots()
    }
}

/// Unsigned integers that widen to 64 bits.
macro_rules! encode_unsigned {
    ($($ty:ty),*) => {
        $(impl EncodeArg for $ty {
            fn encode(&self, out: &mut ArgWriter<'_>) {
                out.unsigned(u64::from(*self));
            }
        })*
    };
}

/// Signed integers that widen to 64 bits.
macro_rules! encode_signed {
    ($($ty:ty),*) => {
        $(impl EncodeArg for $ty {
            fn encode(&self, out: &mut ArgWriter<'_>) {
                out.signed(i64::from(*self));
            }
        })*
    };
}

encode_unsigned!(u8, u16, u32, u64);
encode_signed!(i8, i16, i32, i64);

impl EncodeArg for usize {
    fn encode(&self, out: &mut ArgWriter<'_>) {
        // Exact on every target the engine builds for: pointers are at most 64 bits.
        out.unsigned(u64::try_from(*self).unwrap_or(u64::MAX));
    }
}

impl EncodeArg for isize {
    fn encode(&self, out: &mut ArgWriter<'_>) {
        // Exact on every target the engine builds for: pointers are at most 64 bits.
        out.signed(i64::try_from(*self).unwrap_or(if *self < 0 { i64::MIN } else { i64::MAX }));
    }
}

impl EncodeArg for f32 {
    fn encode(&self, out: &mut ArgWriter<'_>) {
        out.float32(*self);
    }
}

impl EncodeArg for f64 {
    fn encode(&self, out: &mut ArgWriter<'_>) {
        out.float(*self);
    }
}

impl EncodeArg for bool {
    fn encode(&self, out: &mut ArgWriter<'_>) {
        out.bool(*self);
    }
}

impl EncodeArg for str {
    fn encode(&self, out: &mut ArgWriter<'_>) {
        out.text(self);
    }
}

impl EncodeArg for String {
    fn encode(&self, out: &mut ArgWriter<'_>) {
        out.text(self);
    }
}

impl EncodeArg for RawHandle {
    fn encode(&self, out: &mut ArgWriter<'_>) {
        out.handle(*self);
    }
}

impl EncodeArg for StableId {
    fn encode(&self, out: &mut ArgWriter<'_>) {
        out.stable_id(*self);
    }
}

impl EncodeArg for AssetId {
    fn encode(&self, out: &mut ArgWriter<'_>) {
        out.wide(self.to_bits());
    }
}

impl EncodeArg for Nanos {
    fn encode(&self, out: &mut ArgWriter<'_>) {
        out.instant(*self);
    }
}

impl EncodeArg for NanoDuration {
    fn encode(&self, out: &mut ArgWriter<'_>) {
        out.duration(*self);
    }
}

impl EncodeArg for TickIndex {
    fn encode(&self, out: &mut ArgWriter<'_>) {
        out.tick(*self);
    }
}

impl EncodeArg for FrameIndex {
    fn encode(&self, out: &mut ArgWriter<'_>) {
        out.unsigned(self.0);
    }
}

impl EncodeArg for TrackId {
    fn encode(&self, out: &mut ArgWriter<'_>) {
        out.unsigned(u64::from(self.to_raw()));
    }
}

impl EncodeArg for PlayerId {
    fn encode(&self, out: &mut ArgWriter<'_>) {
        out.unsigned(u64::from(self.to_raw()));
    }
}

impl EncodeArg for ErrorCode {
    fn encode(&self, out: &mut ArgWriter<'_>) {
        out.text(self.as_str());
    }
}

impl EncodeArg for ModuleName {
    fn encode(&self, out: &mut ArgWriter<'_>) {
        out.text(self.0);
    }
}

impl EncodeArg for NameKey {
    fn encode(&self, out: &mut ArgWriter<'_>) {
        out.text(self.as_str());
    }
}

impl EncodeArg for Rate {
    fn encode(&self, out: &mut ArgWriter<'_>) {
        let mut text = [0u8; RATE_TEXT_BYTES];
        let len = self.write_text(&mut text);
        // ASCII, written by `Rate`.
        out.text(core::str::from_utf8(&text[..len]).unwrap_or_default());
    }
}

/// Gives the text of an interned name to whoever formats arguments: the surface passes
/// one, backed by the table of names of the collections.
pub trait NameLookup {
    /// The text of the name numbered `raw`, if known.
    fn name_text(&self, raw: u32) -> Option<&str>;
}

/// A lookup that knows no name: names are written by their number, `name#7`.
#[derive(Clone, Copy, Debug, Default)]
pub struct NoNames;

impl NameLookup for NoNames {
    fn name_text(&self, _raw: u32) -> Option<&str> {
        None
    }
}

/// Writes one value.
fn write_value(
    value: ArgValue<'_>,
    lookup: &dyn NameLookup,
    out: &mut dyn fmt::Write,
) -> fmt::Result {
    match value {
        ArgValue::Unsigned(value) => write!(out, "{value}"),
        ArgValue::Signed(value) => write!(out, "{value}"),
        ArgValue::Float(value) => write!(out, "{value}"),
        ArgValue::Bool(value) => write!(out, "{value}"),
        ArgValue::Handle(handle) => write!(out, "{handle}"),
        ArgValue::Name(raw) => match lookup.name_text(raw) {
            Some(text) => out.write_str(text),
            None => write!(out, "name#{raw}"),
        },
        ArgValue::Wide(value) => write!(out, "{}", AssetId::from_bits(value)),
        ArgValue::StableId(id) => write!(out, "{id}"),
        ArgValue::Float32(value) => write!(out, "{value}"),
        ArgValue::Duration(duration) => write!(out, "{} ns", duration.0),
        ArgValue::Instant(instant) => write!(out, "@{} ns", instant.0),
        ArgValue::Tick(tick) => write!(out, "tick {}", tick.0),
        ArgValue::Text { text, truncated } => {
            out.write_str(text)?;
            if truncated {
                out.write_str(TRUNCATION_MARK)
            } else {
                Ok(())
            }
        }
    }
}

/// Writes `template`: its text as it is, `{{` and `}}` as one brace, and each mark through
/// `mark`, given the mark's name (empty for `{}`); `mark` writes the value and says whether
/// it had one. A mark without value is written as it is.
pub(crate) fn write_marks(
    template: &str,
    out: &mut dyn fmt::Write,
    mark: &mut dyn FnMut(&str, &mut dyn fmt::Write) -> Result<bool, fmt::Error>,
) -> fmt::Result {
    let mut rest = template;
    while let Some(brace) = rest.find(['{', '}']) {
        out.write_str(&rest[..brace])?;
        let from_brace = &rest[brace..];
        if let Some(after) = from_brace
            .strip_prefix(OPENING_BRACE_TWICE)
            .or_else(|| from_brace.strip_prefix(CLOSING_BRACE_TWICE))
        {
            out.write_str(&from_brace[..1])?;
            rest = after;
            continue;
        }
        if let Some(after) = from_brace.strip_prefix('}') {
            out.write_str("}")?;
            rest = after;
            continue;
        }
        let Some(close) = from_brace.find('}') else {
            return out.write_str(from_brace);
        };
        if !mark(&from_brace[1..close], out)? {
            out.write_str(&from_brace[..=close])?;
        }
        rest = &from_brace[close + 1..];
    }
    out.write_str(rest)
}

/// Formats `template` with `args`, on the reader's side. A mark `{}` takes the next value
/// in order (the journal); a mark `{name}` takes the value of that name in `names` (a
/// message). `{{` and `}}` write a brace. A mark without value is written as it is.
pub fn write_formatted(
    template: &str,
    names: &[&str],
    args: ArgsView<'_>,
    lookup: &dyn NameLookup,
    out: &mut dyn fmt::Write,
) -> fmt::Result {
    // The marks `{}` take the values in order, from one pass over them.
    let mut in_order = args.values();
    write_marks(template, out, &mut |name, out| {
        let value = if name.is_empty() {
            in_order.next()
        } else {
            names
                .iter()
                .position(|known| *known == name)
                .and_then(|index| args.value(index))
        };
        match value {
            Some(value) => write_value(value, lookup, out).map(|()| true),
            None => Ok(false),
        }
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::test_support::{Outcome, handle_at_generation};

    /// Fixed (test): the room of the text the arguments are formatted into.
    const FIXED_TEXT_BYTES: usize = 128;

    /// A lookup that knows one name.
    struct OneName;

    impl NameLookup for OneName {
        fn name_text(&self, raw: u32) -> Option<&str> {
            (raw == 7).then_some("player.speed")
        }
    }

    fn stable_id() -> StableId {
        StableId::from_parts(0x3f2a_9c0d_81e4_b7a2, 0x17)
    }

    /// Writes the first kinds of values into `writer`: twelve slots, the two values of
    /// 128 bits taking two each.
    fn write_first_kinds(writer: &mut ArgWriter<'_>) {
        writer.unsigned(u64::MAX);
        writer.signed(i64::MIN);
        writer.float(-0.5);
        writer.float32(0.1);
        writer.bool(true);
        writer.handle(handle_at_generation(17, 3));
        writer.name(7);
        writer.wide(u128::MAX - 1);
        writer.stable_id(stable_id());
        writer.duration(NanoDuration(12));
    }

    fn first_kinds() -> [ArgValue<'static>; 10] {
        [
            ArgValue::Unsigned(u64::MAX),
            ArgValue::Signed(i64::MIN),
            ArgValue::Float(-0.5),
            ArgValue::Float32(0.1),
            ArgValue::Bool(true),
            ArgValue::Handle(handle_at_generation(17, 3)),
            ArgValue::Name(7),
            ArgValue::Wide(u128::MAX - 1),
            ArgValue::StableId(stable_id()),
            ArgValue::Duration(NanoDuration(12)),
        ]
    }

    /// Writes the other kinds of values into `writer`.
    fn write_last_kinds(writer: &mut ArgWriter<'_>) {
        writer.instant(Nanos(34));
        writer.tick(TickIndex(56));
        writer.text("é!");
    }

    fn last_kinds() -> [ArgValue<'static>; 3] {
        [
            ArgValue::Instant(Nanos(34)),
            ArgValue::Tick(TickIndex(56)),
            ArgValue::Text {
                text: "é!",
                truncated: false,
            },
        ]
    }

    fn read(view: ArgsView<'_>) -> Vec<ArgValue<'_>> {
        view.values().collect()
    }

    /// The values `values` written by `write_all` into a message.
    fn message_of(values: &[&dyn EncodeArg]) -> MessageArgs {
        let mut args = MessageArgs::EMPTY;
        args.writer().write_all(values);
        args
    }

    /// The number of each kind is a format, kept in the history of the journal: it never
    /// changes.
    #[test]
    fn every_kind_keeps_its_number() {
        let numbers = [
            (ArgKind::Empty, 0),
            (ArgKind::Unsigned, 1),
            (ArgKind::Signed, 2),
            (ArgKind::Float, 3),
            (ArgKind::Bool, 4),
            (ArgKind::Handle, 5),
            (ArgKind::Name, 6),
            (ArgKind::Wide, 7),
            (ArgKind::Duration, 8),
            (ArgKind::Instant, 9),
            (ArgKind::Tick, 10),
            (ArgKind::Text, 11),
            (ArgKind::Continuation, 12),
            (ArgKind::StableId, 13),
            (ArgKind::Float32, 14),
        ];
        assert_eq!(numbers.len(), ArgKind::ALL.len());
        for (kind, number) in numbers {
            assert_eq!(kind.rank(), number, "{kind:?}");
            assert_eq!(ArgKind::from_rank(number), Some(kind));
        }
        assert_eq!(
            (SLOT_BYTES, WIDE_SLOTS, KIND_BITS, KIND_MASK),
            (8, 2, 4, 0xf)
        );
    }

    #[test]
    fn encoded_args_roundtrip_every_kind() {
        // The log: the first kinds fill its 12 slots exactly.
        let mut log = EncodedArgs::EMPTY;
        write_first_kinds(&mut log.writer());
        assert_eq!(read(log.view()), first_kinds());
        assert!(!log.view().dropped());
        let mut rest = EncodedArgs::EMPTY;
        write_last_kinds(&mut rest.writer());
        assert_eq!(read(rest.view()), last_kinds());
        // To words and back.
        let back = EncodedArgs::from_words(&log.to_words());
        assert_eq!(back, log);
        assert_eq!(read(back.view()), first_kinds());
        // A full buffer drops the next value and says so.
        let mut full = log;
        full.writer().unsigned(1);
        assert!(full.view().dropped());
        assert_eq!(read(full.view()), first_kinds());

        // The message: 6 slots, the first six values; the seventh is dropped, and nothing
        // after it is written.
        let mut message = MessageArgs::EMPTY;
        write_first_kinds(&mut message.writer());
        assert_eq!(read(message.view()), first_kinds()[..6]);
        assert!(message.view().dropped());

        // Values through the trait, references included.
        let text = String::from("door");
        let args = message_of(&[&3_u8, &-4_i32, &"open", &text, &Rate::whole(120)]);
        assert_eq!(
            read(args.view()),
            [
                ArgValue::Unsigned(3),
                ArgValue::Signed(-4),
                ArgValue::Text {
                    text: "open",
                    truncated: false
                },
                ArgValue::Text {
                    text: "door",
                    truncated: false
                },
                ArgValue::Text {
                    text: "120",
                    truncated: false
                },
            ]
        );
        assert!(MessageArgs::EMPTY.view().is_empty());
        assert_eq!(size_of::<EncodedArgs>(), 104);
        assert_eq!(size_of::<MessageArgs>(), 52);
    }

    #[test]
    fn encoded_args_never_allocate() {
        let text = String::from("door");
        let long = "/".repeat(100);
        let mut formatted = crate::StackText::<FIXED_TEXT_BYTES>::new();
        let mut every_read_matched = true;
        let counted = crate::test_support::allocations_of!(|| {
            // Writing: every kind, a full buffer, and the trait with texts and identifiers.
            let mut log = EncodedArgs::EMPTY;
            write_first_kinds(&mut log.writer());
            log.writer().unsigned(1);
            let mut rest = EncodedArgs::EMPTY;
            write_last_kinds(&mut rest.writer());
            let back = EncodedArgs::from_words(&log.to_words());
            let mut message = MessageArgs::EMPTY;
            write_first_kinds(&mut message.writer());
            let args = message_of(&[&3_u8, &text, &Rate::whole(120), &stable_id()]);
            let cut = message_of(&[&long.as_str(), &AssetId::from_bits(7)]);
            // Reading: the values, back in order, and a formatted text.
            every_read_matched = log.view().values().eq(first_kinds())
                && rest.view().values().eq(last_kinds())
                && back == log
                && message
                    .view()
                    .values()
                    .eq(first_kinds().into_iter().take(6))
                && args.view().values().count() == 4
                && cut.view().value(1) == Some(ArgValue::Wide(7))
                && write_formatted(
                    "{count} {what} at {rate} for {id}",
                    &["count", "what", "rate", "id"],
                    args.view(),
                    &NoNames,
                    &mut formatted,
                )
                .is_ok();
        });
        assert!(every_read_matched, "a value read back differs");
        assert_eq!(
            formatted.as_str(),
            "3 door at 120 for 3f2a9c0d81e4b7a2-0000000000000017"
        );
        assert_eq!(counted, 0, "the encoded arguments allocated");
    }

    #[test]
    fn dropped_value_never_shifts_the_next_under_its_name() -> Outcome {
        // Five values, then an identifier of two slots where one remains: dropped, and the
        // value after it is not written in its place.
        let args = message_of(&[&1_u8, &2_u8, &3_u8, &4_u8, &5_u8, &stable_id(), &9_u32]);
        let view = args.view();
        assert!(view.dropped());
        assert_eq!(view.values().count(), 5);
        let mut written = String::new();
        write_formatted(
            "id={id} retry={retry}",
            &["a", "b", "c", "d", "e", "id", "retry"],
            view,
            &NoNames,
            &mut written,
        )?;
        assert_eq!(written, "id={id} retry={retry}");
        // A writer opened on a buffer that dropped a value writes nothing more.
        let mut reopened = args;
        reopened.writer().unsigned(1);
        assert_eq!(reopened, args);
        Ok(())
    }

    #[test]
    fn text_leaves_a_slot_to_each_value_after_it() -> Outcome {
        let path = "/".repeat(100);
        let args = message_of(&[&path.as_str(), &13_u32]);
        let view = args.view();
        assert!(!view.dropped());
        // Five of the six slots for the path, one for the code.
        assert_eq!(
            view.value(0),
            Some(ArgValue::Text {
                text: &path[..39],
                truncated: true
            })
        );
        assert_eq!(view.value(1), Some(ArgValue::Unsigned(13)));
        let mut written = String::new();
        write_formatted(
            "cannot open {path}: {code}",
            &["path", "code"],
            view,
            &NoNames,
            &mut written,
        )?;
        assert_eq!(written, format!("cannot open {}…: 13", &path[..39]));
        Ok(())
    }

    #[test]
    fn text_leaves_two_slots_to_an_identifier_after_it() -> Outcome {
        let path = "/".repeat(100);
        let args = message_of(&[&path.as_str(), &stable_id()]);
        let view = args.view();
        assert!(!view.dropped());
        // Four of the six slots for the path, two for the identifier.
        assert_eq!(
            view.value(0),
            Some(ArgValue::Text {
                text: &path[..31],
                truncated: true
            })
        );
        assert_eq!(view.value(1), Some(ArgValue::StableId(stable_id())));
        let mut written = String::new();
        write_formatted(
            "cannot load {path} for {id}",
            &["path", "id"],
            view,
            &NoNames,
            &mut written,
        )?;
        assert_eq!(
            written,
            format!(
                "cannot load {}… for 3f2a9c0d81e4b7a2-0000000000000017",
                &path[..31]
            )
        );
        // The same through a reference, and for an asset.
        let asset = AssetId::from_bits(7);
        let args = message_of(&[&path.as_str(), &&asset]);
        assert_eq!(args.view().value(1), Some(ArgValue::Wide(7)));
        Ok(())
    }

    /// An encoding that breaks the contract: two values for one.
    struct TwoValues;

    impl EncodeArg for TwoValues {
        fn encode(&self, out: &mut ArgWriter<'_>) {
            out.unsigned(1);
            out.unsigned(2);
        }
    }

    /// An encoding that breaks the contract: no value.
    struct NoValue;

    impl EncodeArg for NoValue {
        fn encode(&self, _out: &mut ArgWriter<'_>) {}
    }

    #[test]
    fn encoding_of_more_or_less_than_one_value_is_dropped() {
        for broken in [&TwoValues as &dyn EncodeArg, &NoValue] {
            let args = message_of(&[&7_u8, broken, &8_u8]);
            let view = args.view();
            assert!(view.dropped());
            // The value before is kept; the broken one is taken back; none comes after.
            assert_eq!(read(view), [ArgValue::Unsigned(7)]);
        }
    }

    #[test]
    fn text_arg_cut_at_char_boundary() -> Outcome {
        for (capacity, longest) in [(ENCODED_ARGS_SLOTS, 95), (MESSAGE_ARGS_SLOTS, 47)] {
            let fits = "a".repeat(longest);
            let one_more = "a".repeat(longest + 1);
            // A two-byte character across the limit: cut before it.
            let across = format!("{}é", "a".repeat(longest - 1));
            for (text, kept, truncated) in [
                (fits.as_str(), fits.as_str(), false),
                (one_more.as_str(), fits.as_str(), true),
                (across.as_str(), &fits[..longest - 1], true),
            ] {
                let mut log = EncodedArgs::EMPTY;
                let mut message = MessageArgs::EMPTY;
                let read = if capacity == ENCODED_ARGS_SLOTS {
                    log.writer().text(text);
                    log.view().value(0)
                } else {
                    message.writer().text(text);
                    message.view().value(0)
                };
                assert_eq!(
                    read,
                    Some(ArgValue::Text {
                        text: kept,
                        truncated
                    }),
                    "{capacity} slots, {} bytes",
                    text.len()
                );
            }
        }
        // After other values, a text takes what remains.
        let mut message = MessageArgs::EMPTY;
        let mut writer = message.writer();
        writer.unsigned(1);
        writer.unsigned(2);
        writer.text("abcdefghijklmnopqrstuvwxyz0123456789");
        let view = message.view();
        // Four slots remain: a length byte and 31 bytes.
        assert_eq!(
            view.value(2),
            Some(ArgValue::Text {
                text: "abcdefghijklmnopqrstuvwxyz01234",
                truncated: true
            })
        );
        let mut written = String::new();
        write_formatted("{} {} {}", &[], view, &NoNames, &mut written)?;
        assert_eq!(written, "1 2 abcdefghijklmnopqrstuvwxyz01234…");
        Ok(())
    }

    #[test]
    fn formatted_by_position_and_by_name() -> Outcome {
        let mut log = EncodedArgs::EMPTY;
        write_first_kinds(&mut log.writer());
        let mut written = String::new();
        write_formatted(
            "{} {} {} {} {} {} {} {} {} {} {}",
            &[],
            log.view(),
            &OneName,
            &mut written,
        )?;
        let wide = format!("{:032x}", u128::MAX - 1);
        // An `f32` is written as an `f32`; a `StableId` with its dash, read back by its own
        // reader; a value of 128 bits as an `AssetId`.
        assert_eq!(
            written,
            format!(
                "18446744073709551615 -9223372036854775808 -0.5 0.1 true 17v3 player.speed {wide} 3f2a9c0d81e4b7a2-0000000000000017 12 ns {{}}"
            )
        );
        assert_eq!(
            StableId::parse("3f2a9c0d81e4b7a2-0000000000000017"),
            Ok(stable_id())
        );
        assert_eq!(AssetId::parse(&wide)?.to_bits(), u128::MAX - 1);
        let mut rest = EncodedArgs::EMPTY;
        write_last_kinds(&mut rest.writer());
        let mut written = String::new();
        write_formatted("{} {} {}", &[], rest.view(), &OneName, &mut written)?;
        assert_eq!(written, "@34 ns tick 56 é!");

        let args = message_of(&[&5_u32, &"queue"]);
        let mut written = String::new();
        write_formatted(
            "{name} full; retry in {retry_after_ms} ms {{ok}} {missing}",
            &["retry_after_ms", "name"],
            args.view(),
            &NoNames,
            &mut written,
        )?;
        assert_eq!(written, "queue full; retry in 5 ms {ok} {missing}");
        let names = message_of(&[&RawName(9), &0.1_f32]);
        let mut written = String::new();
        write_formatted("{} {}", &[], names.view(), &NoNames, &mut written)?;
        assert_eq!(written, "name#9 0.1");
        Ok(())
    }

    #[test]
    fn values_without_the_leading_ones_keep_their_kinds_and_marks() {
        let id = stable_id();
        let long = "é".repeat(60);
        let mut args = EncodedArgs::EMPTY;
        args.writer().write_all(&[
            &handle_at_generation(17, 3),
            &TickIndex(9),
            &long.as_str(),
            &id,
            &3_u32,
        ]);
        let rest = args.without_leading(2);
        let values = read(rest.view());
        assert_eq!(values.len(), 3);
        // The text kept its bytes and its mark of a cut.
        let ArgValue::Text { text, truncated } = values[0] else {
            panic!("the first value left is the text");
        };
        assert!(truncated);
        assert!(long.starts_with(text));
        assert_eq!(values[1], ArgValue::StableId(id));
        assert_eq!(values[2], ArgValue::Unsigned(3));
        // A value of two slots taken off whole.
        assert_eq!(
            read(args.without_leading(4).view()),
            [ArgValue::Unsigned(3)]
        );
        assert_eq!(args.without_leading(0), args);
        assert!(args.without_leading(5).view().is_empty());
        assert!(args.without_leading(usize::MAX).view().is_empty());

        // The mark of values dropped stays.
        let mut full = EncodedArgs::EMPTY;
        {
            let mut writer = full.writer();
            for value in 0..13_u64 {
                writer.unsigned(value);
            }
        }
        assert!(full.view().dropped());
        let rest = full.without_leading(2);
        assert!(rest.view().dropped());
        assert_eq!(rest.view().values().count(), 10);
        assert_eq!(rest.view().value(0), Some(ArgValue::Unsigned(2)));
    }

    /// An identifier of another crate that wraps a `StableId` and says nothing of its slots.
    struct WrappedId(StableId);

    impl EncodeArg for WrappedId {
        fn encode(&self, out: &mut ArgWriter<'_>) {
            self.0.encode(out);
        }
    }

    #[test]
    fn text_leaves_two_slots_to_a_wrapped_identifier_that_says_nothing() {
        let path = "/".repeat(100);
        let args = message_of(&[&path.as_str(), &WrappedId(stable_id())]);
        let view = args.view();
        assert!(!view.dropped());
        assert_eq!(
            view.value(0),
            Some(ArgValue::Text {
                text: &path[..31],
                truncated: true
            })
        );
        assert_eq!(view.value(1), Some(ArgValue::StableId(stable_id())));
        assert_eq!(WrappedId(stable_id()).slots(), WIDE_SLOTS);
        assert_eq!(path.as_str().slots(), 1);
        assert_eq!(7_u8.slots(), 1);
    }

    #[test]
    fn text_keeps_the_room_of_a_value_after_it_that_cannot_fit_anyway() {
        // Four values, a text, then an identifier: two slots remain, the identifier and the
        // first slot of the text cannot both hold. The text takes both, the identifier is
        // dropped as it would be anyway.
        let path = "/".repeat(100);
        let args = message_of(&[&1_u8, &2_u8, &3_u8, &4_u8, &path.as_str(), &stable_id()]);
        let view = args.view();
        assert!(view.dropped());
        assert_eq!(
            view.value(4),
            Some(ArgValue::Text {
                text: &path[..15],
                truncated: true
            })
        );
        assert_eq!(view.values().count(), 5);
        // A value after it that fits keeps its slot, and the identifier after that one
        // gives none back: the text takes the rest.
        let args = message_of(&[&1_u8, &2_u8, &3_u8, &path.as_str(), &9_u8, &stable_id()]);
        let view = args.view();
        assert!(view.dropped());
        assert_eq!(
            view.value(3),
            Some(ArgValue::Text {
                text: &path[..15],
                truncated: true
            })
        );
        assert_eq!(view.value(4), Some(ArgValue::Unsigned(9)));
        assert_eq!(view.values().count(), 5);
    }

    /// The words of `values` written into a record of the journal.
    fn words_of(values: &[&dyn EncodeArg]) -> [u64; ENCODED_ARGS_WORDS] {
        let mut args = EncodedArgs::EMPTY;
        args.writer().write_all(values);
        args.to_words()
    }

    /// Sets the kind of `slot` in `words` to the number `kind`.
    fn with_kind(
        mut words: [u64; ENCODED_ARGS_WORDS],
        slot: usize,
        kind: u64,
    ) -> [u64; ENCODED_ARGS_WORDS] {
        words[0] &= !(KIND_MASK << (KIND_BITS * slot));
        words[0] |= kind << (KIND_BITS * slot);
        words
    }

    #[test]
    fn words_that_do_not_read_end_the_values_and_mark_them_dropped() {
        let handle = handle_at_generation(17, 3);
        let id = stable_id();
        let good = words_of(&[&1_u32, &handle, &id, &"door", &5_u32]);
        let unused_kind = u64::try_from(ArgKind::ALL.len()).unwrap_or(u64::MAX);
        let continuation = ArgKind::Continuation.wide_word();
        let mut no_generation = good;
        no_generation[2] = crate::word_of_halves(17, 0);
        let damaged = [
            // An unused kind where the handle is.
            (with_kind(good, 1, unused_kind), 1),
            // A handle of no generation.
            (no_generation, 1),
            // A continuation of nothing where the handle is.
            (with_kind(good, 1, continuation), 1),
            // An identifier without its second slot.
            (with_kind(good, 3, ArgKind::Unsigned.wide_word()), 2),
            // A text whose length passes its slots.
            (
                {
                    let mut words = good;
                    words[5] |= 0x7f;
                    words
                },
                3,
            ),
        ];
        for (words, kept) in damaged {
            let args = EncodedArgs::from_words(&words);
            let view = args.view();
            assert!(view.dropped(), "{words:x?}");
            assert_eq!(view.values().count(), kept, "{words:x?}");
            // No value after the damaged one is read in its place.
            assert!(
                !view.values().any(|value| value == ArgValue::Unsigned(5)),
                "{words:x?}"
            );
            // A writer opened on it writes nothing more, as after a value dropped.
            let mut reopened = args;
            reopened.writer().unsigned(1);
            assert_eq!(reopened, args);
        }
        // Words our writer wrote come back unchanged, the mark of values dropped included.
        assert_eq!(EncodedArgs::from_words(&good).to_words(), good);
        let mut full = [0_u64; ENCODED_ARGS_WORDS];
        {
            let mut args = EncodedArgs::EMPTY;
            let mut writer = args.writer();
            for value in 0..13_u64 {
                writer.unsigned(value);
            }
            full.copy_from_slice(&args.to_words());
        }
        assert_eq!(EncodedArgs::from_words(&full).to_words(), full);
        // Slots past an empty one are emptied: a writer appends after the values read.
        let mut stray = good;
        stray[0] |= ArgKind::Unsigned.wide_word() << (KIND_BITS * (ENCODED_ARGS_SLOTS - 1));
        stray[ENCODED_ARGS_WORDS - 1] = 77;
        let mut args = EncodedArgs::from_words(&stray);
        assert!(!args.view().dropped());
        args.writer().unsigned(8);
        let values: Vec<_> = args.view().values().collect();
        assert_eq!(values.len(), 6);
        assert_eq!(values[5], ArgValue::Unsigned(8));
    }

    /// A name by its number, as the collections encode one.
    struct RawName(u32);

    impl EncodeArg for RawName {
        fn encode(&self, out: &mut ArgWriter<'_>) {
            out.name(self.0);
        }
    }
}
