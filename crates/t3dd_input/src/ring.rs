//! The rings of the input: one per producer, one writer each, and the bounded queue of the
//! injection, several writers; their one reader is the boundary of each step.
//!
//! A producer dates its event, advances the slot of its device on the board, then pushes its
//! record. A full ring never makes it wait: the record that does not fit is counted
//! (`ring_overflowed`), and the slot stays right. The boundary that follows sees the
//! overflow and resynchronises the fronts on the held buttons: no key stays down, no release
//! is lost; what may be lost, and is counted, is a press shorter than the overflow.

use core::num::NonZeroUsize;
use core::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::sync::Arc;

use t3dd_alloc::CacheAligned;
use t3dd_base::{NS_PER_MS, Nanos};
use t3dd_collections::{BitSet, BoundedQueue, NameId, SpscConsumer, SpscRing};

use crate::board::{BoardShape, InputStateBoard};
use crate::devices::{
    DeviceDescription, DeviceKind, DeviceRefusal, DeviceState, DeviceTable, InputDeviceId,
    InputPath,
};
use crate::producer::ProducerKind;
use crate::record::{InputKind, InputRecord, NO_WINDOW, PAIR, RecordFlags, TouchPhase};

/// Fixed (format): the bits of a word of held buttons.
const BITS_PER_WORD: usize = u64::BITS as usize;

/// The place of the lowest bit set in `bits`.
#[inline]
fn lowest_bit(bits: u64) -> usize {
    usize::try_from(bits.trailing_zeros()).unwrap_or(BITS_PER_WORD)
}

/// A count of slots as the counters keep it.
#[inline]
fn as_count(slots: usize) -> u64 {
    u64::try_from(slots).unwrap_or(u64::MAX)
}

/// What dates an event: its receipt on the producer's thread, and the system's time when the
/// path gives one, already brought to the engine's clock.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct EventTime {
    /// The instant the producer received the event.
    pub received: Nanos,
    /// The instant the system gives, on the engine's clock, when it gives one.
    pub system: Option<Nanos>,
}

impl EventTime {
    /// An event dated at its receipt only.
    pub const fn received(at: Nanos) -> Self {
        Self {
            received: at,
            system: None,
        }
    }
}

/// How a write ended.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Written {
    /// The record is in the ring.
    Pushed,
    /// The ring was full: the record is counted, the slot is right.
    Overflowed,
    /// The device is no longer the one of its slot: nothing written.
    StaleDevice,
    /// The element is past what a slot holds: nothing written.
    UnknownCode,
    /// A text from a producer opened without a text ring: nothing written.
    NoTextRing,
}

/// What a release of every held button wrote: at a loss of focus.
#[derive(Clone, Copy, PartialEq, Eq, Debug, Default)]
pub struct Released {
    /// The synthetic releases pushed.
    pub released: u32,
    /// The synthetic releases that did not fit, counted as overflows: the next boundary
    /// writes them by its resynchronisation.
    pub overflowed: u32,
}

impl Released {
    /// Adds how one write ended.
    fn note(&mut self, written: Written) {
        if written == Written::Pushed {
            self.released += 1;
        } else {
            self.overflowed += 1;
        }
    }
}

/// The front a button of a device of `kind` writes: a key for a keyboard, a button
/// otherwise.
fn front_kind(kind: DeviceKind) -> InputKind {
    if kind == DeviceKind::Keyboard {
        InputKind::Key
    } else {
        InputKind::Button
    }
}

/// The rules a producer dates its events by: `input.os_timestamp` and
/// `input.timestamp.max_skew_ms`, applied at once when they change.
pub struct StampRules {
    use_system: AtomicBool,
    max_skew_ns: AtomicU64,
}

impl StampRules {
    /// Rules that take the system's time when `use_system`, within `max_skew_ms`.
    pub fn new(use_system: bool, max_skew_ms: u32) -> Self {
        Self {
            use_system: AtomicBool::new(use_system),
            max_skew_ns: AtomicU64::new(u64::from(max_skew_ms) * NS_PER_MS),
        }
    }

    /// The instant of an event and its flags, or `None` for the flags when a time of the
    /// system was refused: later than the receipt, or earlier by more than the skew.
    fn stamp(&self, time: EventTime) -> (Nanos, RecordFlags, bool) {
        let Some(system) = time.system else {
            return (time.received, RecordFlags::NONE, false);
        };
        if !self.use_system.load(Ordering::Relaxed) {
            return (time.received, RecordFlags::NONE, false);
        }
        let skew = self.max_skew_ns.load(Ordering::Relaxed);
        if system <= time.received && time.received.0 - system.0 <= skew {
            (system, RecordFlags::SYSTEM_TIME, false)
        } else {
            (time.received, RecordFlags::NONE, true)
        }
    }
}

/// The counts of one producer, read by `input.status`.
#[derive(Default)]
pub(crate) struct ProducerCounters {
    open: AtomicBool,
    pushed: AtomicU64,
    overflowed: AtomicU64,
    stamp_rejected: AtomicU64,
    unknown_code: AtomicU64,
    stale_device: AtomicU64,
    text_without_ring: AtomicU64,
    capacity: AtomicU64,
    consumed: AtomicU64,
}

/// What `input.status` reads of a producer.
#[derive(Clone, Copy, PartialEq, Eq, Debug, Default)]
pub struct ProducerStatus {
    /// Whether its ring is open.
    pub open: bool,
    /// The records pushed.
    pub pushed: u64,
    /// The records that did not fit (`input.ring_overflowed`).
    pub overflowed: u64,
    /// The times of the system refused (`input.stamp_rejected`).
    pub stamp_rejected: u64,
    /// The events refused for an element past what a device slot holds: written nowhere.
    pub unknown_code: u64,
    /// The events refused for a device no longer in its slot: written nowhere.
    pub stale_device: u64,
    /// The texts refused because the producer was opened without a text ring.
    pub text_without_ring: u64,
    /// The free slots of its ring: its capacity less what was pushed and not yet read by the
    /// last boundary.
    pub free_slots: u64,
}

/// The sizes of the rings, from the settings: `input.ring_records` records per ring, and
/// `input.text_ring_bytes` for a producer of text.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct RingSizes {
    /// The records of each ring, and of the injection queue.
    pub records: NonZeroUsize,
    /// The bytes of the text ring of a producer of text.
    pub text_bytes: NonZeroUsize,
}

/// What the producers, the boundary and the commands share: the board, the table of the
/// devices, the rules of the time, whether a loss of focus releases the held buttons, the
/// counts of each producer and the injection queue. Infrastructure of the module, one per
/// module, made off the frame.
pub struct InputShared {
    pub(crate) board: InputStateBoard,
    pub(crate) devices: DeviceTable,
    pub(crate) stamps: StampRules,
    /// `input.focus_loss.release`: read by `ProducerRing::focus_lost`, so that the module of
    /// the window reads no setting of the input.
    focus_loss_release: AtomicBool,
    producers: [CacheAligned<ProducerCounters>; ProducerKind::COUNT],
    pub(crate) injection: BoundedQueue<InputRecord>,
    pub(crate) injection_seq: CacheAligned<AtomicU64>,
}

impl InputShared {
    /// The board and the table of `shape`, the rules of the time, whether a loss of focus
    /// releases the held buttons (`input.focus_loss.release`), and an injection queue of
    /// `sizes.records` records.
    pub fn new(
        shape: BoardShape,
        stamps: StampRules,
        focus_loss_release: bool,
        sizes: RingSizes,
    ) -> Self {
        Self {
            board: InputStateBoard::new(shape),
            devices: DeviceTable::new(shape.slots),
            stamps,
            focus_loss_release: AtomicBool::new(focus_loss_release),
            producers: core::array::from_fn(|_| CacheAligned(ProducerCounters::default())),
            injection: BoundedQueue::new(sizes.records),
            injection_seq: CacheAligned(AtomicU64::new(0)),
        }
    }

    /// The board of the devices, to read: only the producers of this crate and the injection
    /// write it.
    pub fn board(&self) -> &InputStateBoard {
        &self.board
    }

    /// The table of the devices, to read: only the producers and the boundary change it.
    pub fn devices(&self) -> &DeviceTable {
        &self.devices
    }

    /// The counts of producer `kind`.
    pub fn producer_status(&self, kind: ProducerKind) -> ProducerStatus {
        let counters = &self.producers[kind.index()];
        ProducerStatus {
            open: counters.open.load(Ordering::Relaxed),
            pushed: counters.pushed.load(Ordering::Relaxed),
            overflowed: counters.overflowed.load(Ordering::Relaxed),
            stamp_rejected: counters.stamp_rejected.load(Ordering::Relaxed),
            unknown_code: counters.unknown_code.load(Ordering::Relaxed),
            stale_device: counters.stale_device.load(Ordering::Relaxed),
            text_without_ring: counters.text_without_ring.load(Ordering::Relaxed),
            free_slots: {
                let pushed = counters.pushed.load(Ordering::Relaxed);
                let consumed = counters.consumed.load(Ordering::Relaxed);
                let capacity = counters.capacity.load(Ordering::Relaxed);
                capacity.saturating_sub(pushed.saturating_sub(consumed))
            },
        }
    }

    pub(crate) fn counters(&self, kind: ProducerKind) -> &ProducerCounters {
        &self.producers[kind.index()]
    }

    /// Readies the board slot of a device just attached and returns it.
    pub(crate) fn attach_device(
        &self,
        description: DeviceDescription,
    ) -> Result<InputDeviceId, DeviceRefusal> {
        let id = self.devices.attach(description)?;
        self.board
            .ready_slot(id.slot(), description.kind == DeviceKind::Injected);
        Ok(id)
    }
}

/// The ring of one producer, and its one writer: made by `InputRings::open_producer`, handed
/// to the producer's thread. Every write dates the event, advances the slot of the device,
/// then pushes the record; none allocates, none waits, none takes a lock. It keeps the slots
/// of the devices it attached, read only at a loss of focus.
pub struct ProducerRing {
    kind: ProducerKind,
    records: SpscRing<InputRecord>,
    attached: BitSet,
    text: Option<SpscRing<u8>>,
    text_place: u64,
    pushed: u64,
    overflowed: u64,
    seq: u32,
    shared: Arc<InputShared>,
}

impl ProducerRing {
    /// The producer this ring belongs to.
    pub fn kind(&self) -> ProducerKind {
        self.kind
    }

    /// Whether the events of `kind` are served natively now: the producer writes none of
    /// them. One atomic load.
    #[inline]
    pub fn served_natively(&self, kind: InputKind) -> bool {
        self.shared.board.native_kinds() & kind.bit() != 0
    }

    /// Takes a slot for a device seen arriving, readies its slot, and writes its attach
    /// record. Off the frame: a scan of the table at most.
    ///
    /// # Errors
    ///
    /// `DeviceRefusal::TableFull` (`input.device_table_full`): the device is not read.
    pub fn attach(
        &mut self,
        kind: DeviceKind,
        path: InputPath,
        name: NameId,
        window: u32,
        time: EventTime,
    ) -> Result<InputDeviceId, DeviceRefusal> {
        let id = self.shared.attach_device(DeviceDescription {
            kind,
            path,
            producer: self.kind,
            name,
        })?;
        // The set holds every slot of the table from the opening: this never allocates.
        self.attached.insert(id.slot());
        let record = InputRecord::new(InputKind::Attach, id.compact(), window, 0, Nanos(0));
        self.push(record, time, RecordFlags::NONE);
        Ok(id)
    }

    /// A key or a button (`kind`) pressed or released.
    #[inline]
    pub fn front(
        &mut self,
        device: InputDeviceId,
        window: u32,
        kind: InputKind,
        code: u16,
        down: bool,
        time: EventTime,
    ) -> Written {
        if let Some(refused) = self.refuse(device) {
            return refused;
        }
        if !kind.is_front() || !self.shared.board.knows_button(code) {
            return self.refused(Written::UnknownCode);
        }
        self.shared.board.set_held(device.slot(), code, down);
        let record = InputRecord::front(kind, device.compact(), window, code, down);
        self.push(record, time, RecordFlags::NONE)
    }

    /// A key held down that the system repeats: a press flagged `REPEAT`, which changes
    /// nothing held.
    #[inline]
    pub fn key_repeat(
        &mut self,
        device: InputDeviceId,
        window: u32,
        code: u16,
        time: EventTime,
    ) -> Written {
        if let Some(refused) = self.refuse(device) {
            return refused;
        }
        if !self.shared.board.knows_button(code) {
            return self.refused(Written::UnknownCode);
        }
        let record = InputRecord::front(InputKind::Key, device.compact(), window, code, true);
        self.push(record, time, RecordFlags::REPEAT)
    }

    /// An absolute axis and its value.
    #[inline]
    pub fn axis(
        &mut self,
        device: InputDeviceId,
        window: u32,
        axis: u16,
        value: f32,
        time: EventTime,
    ) -> Written {
        if let Some(refused) = self.refuse(device) {
            return refused;
        }
        if !self.shared.board.knows_axis(axis) {
            return self.refused(Written::UnknownCode);
        }
        let (at, stamped) = self.stamp(time);
        self.shared.board.write_axis(device.slot(), axis, value, at);
        let record = InputRecord::axis(device.compact(), window, axis, value);
        self.push_at(record, at, stamped)
    }

    /// A relative motion or a wheel (`kind`) and its two displacements.
    #[inline]
    pub fn motion(
        &mut self,
        device: InputDeviceId,
        window: u32,
        kind: InputKind,
        delta: [f64; PAIR],
        time: EventTime,
    ) -> Written {
        if let Some(refused) = self.refuse(device) {
            return refused;
        }
        if !matches!(kind, InputKind::Relative | InputKind::Wheel) {
            return self.refused(Written::UnknownCode);
        }
        self.shared.board.add_motion(device.slot(), kind, delta);
        let record = InputRecord::motion(kind, device.compact(), window, delta);
        self.push(record, time, RecordFlags::NONE)
    }

    /// A finger of a touch surface.
    #[inline]
    #[expect(
        clippy::too_many_arguments,
        reason = "a touch is a device, a window, a finger, a phase, a position, a pressure and a time: each a field of its record"
    )]
    pub fn touch(
        &mut self,
        device: InputDeviceId,
        window: u32,
        finger: u16,
        phase: TouchPhase,
        position: [f64; PAIR],
        pressure: Option<f32>,
        time: EventTime,
    ) -> Written {
        if let Some(refused) = self.refuse(device) {
            return refused;
        }
        let record =
            InputRecord::touch(device.compact(), window, finger, phase, position, pressure);
        self.push(record, time, RecordFlags::NONE)
    }

    /// A text: its bytes go to the text ring, its record carries their place and length. A
    /// text that does not fit whole is counted as an overflow; a producer opened without a
    /// text ring refuses every text, and counts it apart.
    pub fn text(
        &mut self,
        device: InputDeviceId,
        window: u32,
        text: &str,
        time: EventTime,
    ) -> Written {
        if let Some(refused) = self.refuse(device) {
            return refused;
        }
        let bytes = text.as_bytes();
        if self.text.is_none() {
            return self.refused(Written::NoTextRing);
        }
        let (Some(ring), Ok(length)) = (self.text.as_mut(), u32::try_from(bytes.len())) else {
            return self.overflow();
        };
        if ring.free_slots() < bytes.len() || self.records.is_full() {
            return self.overflow();
        }
        for byte in bytes {
            // Room was checked above: the ring has one writer, this one.
            if ring.push(*byte).is_err() {
                return self.overflow();
            }
        }
        let place = self.text_place;
        self.text_place = self.text_place.wrapping_add(u64::from(length));
        let record = InputRecord::text(device.compact(), window, place, length);
        self.push(record, time, RecordFlags::NONE)
    }

    /// A device seen leaving: a synthetic release for each held button, its axes at rest,
    /// the slot marked detached, then its detach record, all for `window` (`NO_WINDOW` for a
    /// device of no window). The boundary that reads it frees the slot.
    pub fn detach(
        &mut self,
        device: InputDeviceId,
        window: u32,
        button_kind: InputKind,
        time: EventTime,
    ) -> Written {
        if let Some(refused) = self.refuse(device) {
            return refused;
        }
        let slot = device.slot();
        let (at, stamped) = self.stamp(time);
        let synthetic = stamped.with(RecordFlags::SYNTHETIC);
        self.release_slot(slot, device.compact(), button_kind, window, at, synthetic);
        self.shared.board.rest_axes(slot, at);
        if self.shared.devices.mark_detached(device).is_err() {
            return self.refused(Written::StaleDevice);
        }
        self.attached.remove(slot);
        let record = InputRecord::new(InputKind::Detach, device.compact(), window, 0, Nanos(0));
        // A full ring stays full until this writer pushes: the mark is set before the overflow
        // is counted, so the boundary that sees the count sees the mark.
        if self.records.is_full() {
            self.shared.devices.note_detach_lost(device);
        }
        self.push_at(record, at, stamped)
    }

    /// The window `window` lost the focus: a synthetic release, for `window`, of every button
    /// a device of this ring holds, its bit cleared on the board. Nothing when
    /// `input.focus_loss.release` is false. The system gives the keyboard to one window at a
    /// time, so what the devices of this ring hold is what that window held. Called before
    /// any other record of that window; costs nothing on the path of an event.
    pub fn focus_lost(&mut self, window: u32, time: EventTime) -> Released {
        if !self.shared.focus_loss_release.load(Ordering::Relaxed) {
            return Released::default();
        }
        self.release_held(window, time)
    }

    /// A synthetic release of every button a device of this ring holds, for `window`: a scan
    /// of the slots this ring attached, and, per held button, an atomic « and » and a write.
    pub(crate) fn release_held(&mut self, window: u32, time: EventTime) -> Released {
        let (at, stamped) = self.stamp(time);
        let synthetic = stamped.with(RecordFlags::SYNTHETIC);
        let mut released = Released::default();
        // Taken out for the scan and put back: an empty set holds no memory, nothing moves.
        let attached = core::mem::take(&mut self.attached);
        for slot in attached.iter() {
            let Some(view) = self.shared.devices.view_slot(slot) else {
                continue;
            };
            if view.state == DeviceState::Attached && view.description.producer == self.kind {
                let front = front_kind(view.description.kind);
                let compact = view.id.compact();
                let of_slot = self.release_slot(slot, compact, front, window, at, synthetic);
                released.released += of_slot.released;
                released.overflowed += of_slot.overflowed;
            }
        }
        self.attached = attached;
        released
    }

    /// A release of every button the device `compact` holds on `slot`, each a front of
    /// `kind` for `window` at `at` with `flags`, its bit cleared on the board first: a full
    /// ring counts the release, and the next boundary writes it by its resynchronisation.
    fn release_slot(
        &mut self,
        slot: usize,
        compact: u32,
        kind: InputKind,
        window: u32,
        at: Nanos,
        flags: RecordFlags,
    ) -> Released {
        let mut released = Released::default();
        for word in 0..self.shared.board.held_words_per_slot() {
            let mut bits = self.shared.board.held_bits(slot, word);
            while bits != 0 {
                let bit = lowest_bit(bits);
                bits &= bits - 1;
                let Ok(code) = u16::try_from(word * BITS_PER_WORD + bit) else {
                    continue;
                };
                self.shared.board.set_held(slot, code, false);
                let record = InputRecord::front(kind, compact, window, code, false);
                released.note(self.push_at(record, at, flags));
            }
        }
        released
    }

    /// Whether `device` is no longer the one of its slot: one load of its word.
    #[inline]
    fn refuse(&self, device: InputDeviceId) -> Option<Written> {
        (!self.shared.devices.holds_compact(device.compact()))
            .then(|| self.refused(Written::StaleDevice))
    }

    /// Counts an event refused for its device or its element: written nowhere, never lost
    /// without a trace.
    #[cold]
    fn refused(&self, refusal: Written) -> Written {
        let counters = self.shared.counters(self.kind);
        let count = match refusal {
            Written::StaleDevice => &counters.stale_device,
            Written::NoTextRing => &counters.text_without_ring,
            _ => &counters.unknown_code,
        };
        count.fetch_add(1, Ordering::Relaxed);
        refusal
    }

    /// The instant of an event and the flag of its time; counts a time of the system refused.
    #[inline]
    fn stamp(&self, time: EventTime) -> (Nanos, RecordFlags) {
        let (at, stamped, rejected) = self.shared.stamps.stamp(time);
        if rejected {
            self.shared
                .counters(self.kind)
                .stamp_rejected
                .fetch_add(1, Ordering::Relaxed);
        }
        (at, stamped)
    }

    /// Dates `record` by `time` and pushes it.
    #[inline]
    fn push(&mut self, record: InputRecord, time: EventTime, flags: RecordFlags) -> Written {
        let (at, stamped) = self.stamp(time);
        self.push_at(record, at, flags.with(stamped))
    }

    /// Gives `record` its instant, flags and order, and pushes it; counts it when the ring is
    /// full.
    #[inline]
    fn push_at(&mut self, mut record: InputRecord, at: Nanos, flags: RecordFlags) -> Written {
        record.at_ns = at.0;
        record.flags = flags;
        record.seq = self.seq;
        self.seq = self.seq.wrapping_add(1);
        self.shared
            .board
            .note_time(InputDeviceId::slot_of_compact(record.device), at);
        if self.records.push(record).is_err() {
            return self.overflow();
        }
        let counters = self.shared.counters(self.kind);
        self.pushed += 1;
        counters.pushed.store(self.pushed, Ordering::Relaxed);
        Written::Pushed
    }

    /// Counts a record that did not fit.
    fn overflow(&mut self) -> Written {
        let counters = self.shared.counters(self.kind);
        self.overflowed += 1;
        counters
            .overflowed
            .store(self.overflowed, Ordering::Release);
        Written::Overflowed
    }
}

impl Drop for ProducerRing {
    fn drop(&mut self) {
        self.shared
            .counters(self.kind)
            .open
            .store(false, Ordering::Relaxed);
    }
}

/// The reading side of one producer's ring.
struct Feed {
    kind: ProducerKind,
    records: SpscConsumer<InputRecord>,
    text: Option<SpscConsumer<u8>>,
    overflow_seen: u64,
    consumed: u64,
    consumed_said: u64,
}

/// What a boundary read.
#[derive(Clone, Copy, PartialEq, Eq, Debug, Default)]
pub struct DrainReport {
    /// The records handed over, synthetic ones included.
    pub records: u32,
    /// The synthetic fronts written by the resynchronisation after an overflow.
    pub resynchronised: u32,
    /// The records of a device no longer in its slot, or fronts that changed nothing.
    pub dropped: u32,
    /// The detaches confirmed: their slots are free.
    pub detaches_confirmed: u32,
}

/// The reading side of every ring: kept by the boundary, its one reader. It hands the records
/// over in one total order (time, then producer, then order in the ring), keeps the buttons
/// each device holds as the records said, confirms the detaches, and resynchronises a
/// producer whose ring overflowed.
pub struct InputRings {
    shared: Arc<InputShared>,
    sizes: RingSizes,
    feeds: Vec<Feed>,
    injection_head: Option<InputRecord>,
    held: Box<[u64]>,
    windows: Box<[u32]>,
    text: Box<[u8]>,
}

impl InputRings {
    /// The reading side of rings of `sizes`, over `shared`. Reserves the buttons held by the
    /// records, the text scratch, and the place of one feed per producer.
    pub fn new(shared: Arc<InputShared>, sizes: RingSizes) -> Self {
        let slots = usize::from(shared.board.shape().slots.get());
        let held = slots * shared.board.held_words_per_slot();
        Self {
            shared,
            sizes,
            feeds: Vec::with_capacity(ProducerKind::COUNT),
            injection_head: None,
            held: vec![0; held].into_boxed_slice(),
            windows: vec![NO_WINDOW; slots].into_boxed_slice(),
            text: vec![0; sizes.text_bytes.get()].into_boxed_slice(),
        }
    }

    /// What the producers share.
    pub fn shared(&self) -> &Arc<InputShared> {
        &self.shared
    }

    /// Opens the ring of producer `kind`, with a text ring when `text`: off the frame, it
    /// reserves the ring. `None` when that producer's ring is open already, or for the
    /// injection, which has its queue.
    pub fn open_producer(&mut self, kind: ProducerKind, text: bool) -> Option<ProducerRing> {
        if kind == ProducerKind::Injection || self.feeds.iter().any(|feed| feed.kind == kind) {
            return None;
        }
        let (records, consumer) = SpscRing::new(self.sizes.records);
        let (text_ring, text_consumer) = if text {
            let (ring, consumer) = SpscRing::new(self.sizes.text_bytes);
            (Some(ring), Some(consumer))
        } else {
            (None, None)
        };
        let counters = self.shared.counters(kind);
        counters.open.store(true, Ordering::Relaxed);
        counters
            .capacity
            .store(as_count(records.capacity()), Ordering::Relaxed);
        let consumed = counters.consumed.load(Ordering::Relaxed);
        self.feeds.push(Feed {
            kind,
            records: consumer,
            text: text_consumer,
            overflow_seen: counters.overflowed.load(Ordering::Acquire),
            consumed,
            consumed_said: consumed,
        });
        Some(ProducerRing {
            kind,
            records,
            attached: BitSet::with_capacity(self.shared.devices.capacity()),
            text: text_ring,
            text_place: 0,
            pushed: counters.pushed.load(Ordering::Relaxed),
            overflowed: counters.overflowed.load(Ordering::Relaxed),
            seq: 0,
            shared: Arc::clone(&self.shared),
        })
    }

    /// Hands over, to `visit`, every record dated at or before `now`, in one total order,
    /// then resynchronises each producer whose ring overflowed since the last call. A text
    /// record is handed over with its bytes. Never allocates, never waits; the records dated
    /// after `now` wait for the next call.
    pub fn drain(&mut self, now: Nanos, visit: &mut dyn FnMut(&InputRecord, &[u8])) -> DrainReport {
        let mut report = DrainReport::default();
        while let Some(from) = self.next_feed(now) {
            let record = match from {
                Some(at) => {
                    self.feeds[at].consumed += 1;
                    self.feeds[at].records.pop()
                }
                None => self.injection_head.take(),
            };
            let Some(record) = record else {
                break;
            };
            let length = self.take_text(from, &record);
            self.hand_over(&record, length, &mut report, visit);
        }
        self.resynchronise(now, &mut report, visit);
        for feed in &mut self.feeds {
            if feed.consumed != feed.consumed_said {
                feed.consumed_said = feed.consumed;
                self.shared
                    .counters(feed.kind)
                    .consumed
                    .store(feed.consumed, Ordering::Relaxed);
            }
        }
        report
    }

    /// The feed whose head comes first and is due: `Some(Some(at))` for a ring, `Some(None)`
    /// for the injection queue, `None` when nothing is due.
    fn next_feed(&mut self, now: Nanos) -> Option<Option<usize>> {
        if self.injection_head.is_none() {
            self.injection_head = self.shared.injection.pop();
        }
        let mut best: Option<((u64, ProducerKind, u32), Option<usize>)> = None;
        for (at, feed) in self.feeds.iter().enumerate() {
            if let Some(head) = feed.records.peek() {
                let key = (head.at_ns, feed.kind, head.seq);
                if best.as_ref().is_none_or(|(known, _)| key < *known) {
                    best = Some((key, Some(at)));
                }
            }
        }
        if let Some(head) = &self.injection_head {
            let key = (head.at_ns, ProducerKind::Injection, head.seq);
            if best.as_ref().is_none_or(|(known, _)| key < *known) {
                best = Some((key, None));
            }
        }
        best.filter(|((at, _, _), _)| *at <= now.0)
            .map(|(_, from)| from)
    }

    /// Takes the bytes of a text record from the text ring of its feed into the scratch;
    /// returns how many.
    fn take_text(&mut self, from: Option<usize>, record: &InputRecord) -> usize {
        let Some((_, length)) = record.text_span() else {
            return 0;
        };
        let Some(text) = from.and_then(|at| self.feeds[at].text.as_mut()) else {
            return 0;
        };
        let length = usize::try_from(length).unwrap_or(0).min(self.text.len());
        let mut taken = 0;
        while taken < length {
            match text.pop() {
                Some(byte) => {
                    self.text[taken] = byte;
                    taken += 1;
                }
                None => break,
            }
        }
        taken
    }

    /// Hands one record over: drops it when its device left its slot, or when it is a front
    /// that changes nothing the records said; confirms a detach.
    fn hand_over(
        &mut self,
        record: &InputRecord,
        text: usize,
        report: &mut DrainReport,
        visit: &mut dyn FnMut(&InputRecord, &[u8]),
    ) {
        if !self.shared.devices.holds_compact(record.device) {
            report.dropped += 1;
            return;
        }
        let slot = InputDeviceId::slot_of_compact(record.device);
        if let Some(window) = self.windows.get_mut(slot) {
            *window = record.window;
        }
        if let Some(down) = record.pressed()
            && !record.flags.contains(RecordFlags::REPEAT)
            && !self.note_front(slot, record.code, down)
        {
            report.dropped += 1;
            return;
        }
        if record.kind == InputKind::Detach {
            self.clear_held(slot);
            if self
                .shared
                .devices
                .confirm_detached(record.device)
                .is_some()
            {
                report.detaches_confirmed += 1;
            }
        }
        report.records += 1;
        visit(record, &self.text[..text]);
    }

    /// Notes a front of `code` on `slot` as the records said it; whether it changed anything.
    fn note_front(&mut self, slot: usize, code: u16, down: bool) -> bool {
        let words = self.shared.board.held_words_per_slot();
        let at = slot * words + usize::from(code) / BITS_PER_WORD;
        let Some(word) = self.held.get_mut(at) else {
            return false;
        };
        let bit = 1_u64 << (usize::from(code) % BITS_PER_WORD);
        let before = *word & bit != 0;
        if down {
            *word |= bit;
        } else {
            *word &= !bit;
        }
        before != down
    }

    fn clear_held(&mut self, slot: usize) {
        let words = self.shared.board.held_words_per_slot();
        if let Some(held) = self.held.get_mut(slot * words..(slot + 1) * words) {
            held.fill(0);
        }
    }

    /// For each producer whose ring overflowed since the last call: each of its devices gets
    /// a synthetic front for each button the board and the records disagree on; a device
    /// whose detach record was lost is confirmed.
    fn resynchronise(
        &mut self,
        now: Nanos,
        report: &mut DrainReport,
        visit: &mut dyn FnMut(&InputRecord, &[u8]),
    ) {
        for at in 0..self.feeds.len() {
            let kind = self.feeds[at].kind;
            let overflowed = self
                .shared
                .counters(kind)
                .overflowed
                .load(Ordering::Acquire);
            if overflowed == self.feeds[at].overflow_seen {
                continue;
            }
            self.feeds[at].overflow_seen = overflowed;
            for slot in 0..self.shared.devices.capacity() {
                let Some(view) = self.shared.devices.view_slot(slot) else {
                    continue;
                };
                if view.description.producer != kind {
                    continue;
                }
                self.resynchronise_slot(slot, view.id, view.description.kind, now, report, visit);
                if view.state == DeviceState::Detached
                    && self.shared.devices.detach_lost(slot)
                    && self
                        .shared
                        .devices
                        .confirm_detached(view.id.compact())
                        .is_some()
                {
                    self.clear_held(slot);
                    report.detaches_confirmed += 1;
                }
            }
        }
    }

    /// The synthetic fronts of one slot after an overflow.
    fn resynchronise_slot(
        &mut self,
        slot: usize,
        device: InputDeviceId,
        kind: DeviceKind,
        now: Nanos,
        report: &mut DrainReport,
        visit: &mut dyn FnMut(&InputRecord, &[u8]),
    ) {
        let front = front_kind(kind);
        let words = self.shared.board.held_words_per_slot();
        for word in 0..words {
            let first = word * BITS_PER_WORD;
            let said = self.held[slot * words + word];
            let board = self.shared.board.held_bits(slot, word);
            let mut differ = said ^ board;
            while differ != 0 {
                let bit = lowest_bit(differ);
                differ &= differ - 1;
                let Ok(code) = u16::try_from(first + bit) else {
                    continue;
                };
                let down = board & (1 << bit) != 0;
                self.held[slot * words + word] ^= 1 << bit;
                let window = self.windows.get(slot).copied().unwrap_or(NO_WINDOW);
                let mut record = InputRecord::front(front, device.compact(), window, code, down);
                record.at_ns = now.0;
                record.flags = RecordFlags::SYNTHETIC.with(RecordFlags::OVERFLOW);
                report.resynchronised += 1;
                report.records += 1;
                visit(&record, &[]);
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use core::num::{NonZeroU16, NonZeroUsize};
    use std::sync::Arc;

    use t3dd_base::Nanos;
    use t3dd_collections::intern;

    use super::{EventTime, InputRings, InputShared, ProducerRing, RingSizes, StampRules, Written};
    use crate::board::BoardShape;
    use crate::devices::{DeviceKind, DeviceState, InputDeviceId, InputPath};
    use crate::inject::{InjectedEvent, InjectionPort};
    use crate::producer::ProducerKind;
    use crate::record::{InputKind, InputRecord, NO_WINDOW, RecordFlags};

    type Outcome = Result<(), Box<dyn std::error::Error>>;

    /// Rings of `records` records over a board of four slots.
    fn rings(records: usize, max_skew_ms: u32) -> Result<InputRings, Box<dyn std::error::Error>> {
        let sizes = RingSizes {
            records: NonZeroUsize::new(records).ok_or("no records")?,
            text_bytes: NonZeroUsize::new(64).ok_or("no bytes")?,
        };
        let shape = BoardShape {
            slots: NonZeroU16::new(4).ok_or("no slots")?,
            button_codes: NonZeroU16::new(256).ok_or("no codes")?,
            axes: NonZeroU16::new(8).ok_or("no axes")?,
        };
        let shared = InputShared::new(shape, StampRules::new(true, max_skew_ms), true, sizes);
        Ok(InputRings::new(Arc::new(shared), sizes))
    }

    fn at(ns: u64) -> EventTime {
        EventTime::received(Nanos(ns))
    }

    /// Every record a drain hands over.
    fn drained(rings: &mut InputRings, now: u64) -> Vec<InputRecord> {
        let mut seen = Vec::new();
        rings.drain(Nanos(now), &mut |record, _| seen.push(*record));
        seen
    }

    fn key(
        ring: &mut ProducerRing,
        device: InputDeviceId,
        code: u16,
        down: bool,
        ns: u64,
    ) -> Written {
        ring.front(device, 1, InputKind::Key, code, down, at(ns))
    }

    #[test]
    fn detach_is_confirmed_by_its_record_or_when_its_record_was_lost() -> Outcome {
        let mut rings = rings(4, 50)?;
        let mut ring = rings
            .open_producer(ProducerKind::Pads, false)
            .ok_or("open")?;
        let name = intern("pad")?;
        let attach = |ring: &mut ProducerRing| {
            ring.attach(
                DeviceKind::Gamepad,
                InputPath::Gilrs,
                name,
                NO_WINDOW,
                at(1),
            )
            .map_err(|refusal| format!("{refusal:?}"))
        };
        let first = attach(&mut ring)?;
        let second = attach(&mut ring)?;
        drained(&mut rings, 1);
        // The detach record of the first waits in the ring, dated after the boundary; the ring
        // then overflows: the boundary does not confirm the detach before reading its record.
        assert_eq!(
            ring.detach(first, NO_WINDOW, InputKind::Button, at(10)),
            Written::Pushed
        );
        for code in 0..4 {
            ring.front(second, NO_WINDOW, InputKind::Button, code, true, at(11));
        }
        drained(&mut rings, 5);
        let state = rings.shared().devices().view(first).map(|view| view.state);
        assert_eq!(state, Ok(DeviceState::Detached));
        drained(&mut rings, 20);
        assert!(rings.shared().devices().view(first).is_err());
        // The detach record of the second does not fit: the boundary confirms it in its place.
        for code in 4..8 {
            ring.front(second, NO_WINDOW, InputKind::Button, code, true, at(21));
        }
        assert_eq!(
            ring.detach(second, NO_WINDOW, InputKind::Button, at(22)),
            Written::Overflowed
        );
        drained(&mut rings, 30);
        assert!(rings.shared().devices().view(second).is_err());
        assert_eq!(rings.shared().devices().present(), 0);
        Ok(())
    }

    #[test]
    fn ring_overflow_resyncs_held_buttons() -> Outcome {
        let mut rings = rings(4, 50)?;
        let mut ring = rings
            .open_producer(ProducerKind::Window, false)
            .ok_or("open")?;
        let keyboard = ring
            .attach(
                DeviceKind::Keyboard,
                InputPath::WindowEvents,
                intern("keys")?,
                1,
                at(1),
            )
            .map_err(|refusal| format!("{refusal:?}"))?;
        assert_eq!(drained(&mut rings, 1).len(), 1);
        // Key 10 pressed and seen; then the ring fills while the boundary is late: key 10
        // released (lost), keys 20 and 30 pressed (lost).
        assert_eq!(key(&mut ring, keyboard, 10, true, 2), Written::Pushed);
        assert_eq!(drained(&mut rings, 2).len(), 1);
        for (code, ns) in [(11, 3), (12, 4), (13, 5), (14, 6)] {
            assert_eq!(key(&mut ring, keyboard, code, true, ns), Written::Pushed);
        }
        assert_eq!(key(&mut ring, keyboard, 10, false, 8), Written::Overflowed);
        assert_eq!(key(&mut ring, keyboard, 20, true, 9), Written::Overflowed);
        assert_eq!(key(&mut ring, keyboard, 30, true, 10), Written::Overflowed);
        let status = rings.shared().producer_status(ProducerKind::Window);
        assert_eq!(status.overflowed, 3);
        assert_eq!(status.free_slots, 0);
        // The slot stayed right: 10 released, 20 and 30 held.
        let board = &rings.shared().board;
        assert!(!board.is_held(keyboard.slot(), 10));
        assert!(board.is_held(keyboard.slot(), 20));
        let seen = drained(&mut rings, 10);
        let synthetic: Vec<(u16, Option<bool>, u32)> = seen
            .iter()
            .filter(|record| record.flags.contains(RecordFlags::OVERFLOW))
            .map(|record| (record.code, record.pressed(), record.window))
            .collect();
        assert_eq!(
            synthetic,
            [
                (10, Some(false), 1),
                (20, Some(true), 1),
                (30, Some(true), 1)
            ]
        );
        assert_eq!(seen.len(), 4 + 3);
        let status = rings.shared().producer_status(ProducerKind::Window);
        assert_eq!(status.free_slots, 4);
        // Nothing more to say at the next boundary: no key stays down, none comes twice.
        assert!(drained(&mut rings, 11).is_empty());
        Ok(())
    }

    #[test]
    fn stamp_rejected_on_skew() -> Outcome {
        let mut rings = rings(16, 5)?;
        let mut ring = rings
            .open_producer(ProducerKind::Raw, false)
            .ok_or("open")?;
        let mouse = ring
            .attach(
                DeviceKind::Mouse,
                InputPath::RawInput,
                intern("mouse")?,
                1,
                at(0),
            )
            .map_err(|refusal| format!("{refusal:?}"))?;
        let ms = 1_000_000;
        let dated = |received: u64, system: u64| EventTime {
            received: Nanos(received),
            system: Some(Nanos(system)),
        };
        let step = [1.0, 0.0];
        // Within the skew: the system's time is kept.
        ring.motion(
            mouse,
            1,
            InputKind::Relative,
            step,
            dated(100 * ms, 97 * ms),
        );
        // Later than its receipt: refused, the receipt's is taken.
        ring.motion(
            mouse,
            1,
            InputKind::Relative,
            step,
            dated(101 * ms, 102 * ms),
        );
        // Earlier by more than the skew (a jump of the wall clock): refused.
        ring.motion(
            mouse,
            1,
            InputKind::Relative,
            step,
            dated(102 * ms, 90 * ms),
        );
        let seen: Vec<(u64, bool)> = drained(&mut rings, 200 * ms)
            .iter()
            .filter(|record| record.kind == InputKind::Relative)
            .map(|record| {
                (
                    record.at_ns,
                    record.flags.contains(RecordFlags::SYSTEM_TIME),
                )
            })
            .collect();
        assert_eq!(
            seen,
            [(97 * ms, true), (101 * ms, false), (102 * ms, false)]
        );
        let status = rings.shared().producer_status(ProducerKind::Raw);
        assert_eq!(status.stamp_rejected, 2);
        // With `input.os_timestamp = reception`, the system's time is not even looked at.
        let mut rings = super::InputRings::new(
            Arc::new(InputShared::new(
                rings.shared().board().shape(),
                StampRules::new(false, 5),
                true,
                rings.sizes,
            )),
            rings.sizes,
        );
        let mut ring = rings
            .open_producer(ProducerKind::Raw, false)
            .ok_or("open")?;
        let mouse = ring
            .attach(
                DeviceKind::Mouse,
                InputPath::RawInput,
                intern("mouse")?,
                1,
                at(0),
            )
            .map_err(|refusal| format!("{refusal:?}"))?;
        ring.motion(
            mouse,
            1,
            InputKind::Relative,
            step,
            dated(103 * ms, 102 * ms),
        );
        let last = drained(&mut rings, 200 * ms);
        assert_eq!(last.last().map(|record| record.at_ns), Some(103 * ms));
        let status = rings.shared().producer_status(ProducerKind::Raw);
        assert_eq!(status.stamp_rejected, 0);
        Ok(())
    }

    #[test]
    fn rings_merge_by_time_then_producer_then_order() -> Outcome {
        let mut rings = rings(16, 50)?;
        let mut window = rings
            .open_producer(ProducerKind::Window, true)
            .ok_or("open")?;
        let mut raw = rings
            .open_producer(ProducerKind::Raw, false)
            .ok_or("open")?;
        assert!(rings.open_producer(ProducerKind::Raw, false).is_none());
        let keys = window
            .attach(
                DeviceKind::Keyboard,
                InputPath::WindowEvents,
                intern("keys")?,
                1,
                at(1),
            )
            .map_err(|refusal| format!("{refusal:?}"))?;
        let mouse = raw
            .attach(
                DeviceKind::Mouse,
                InputPath::RawInput,
                intern("mouse")?,
                1,
                at(1),
            )
            .map_err(|refusal| format!("{refusal:?}"))?;
        let port = InjectionPort::open(Arc::clone(rings.shared()), intern("agent")?)
            .map_err(|error| format!("{error:?}"))?;
        raw.motion(mouse, 1, InputKind::Relative, [2.0, 0.0], at(5));
        key(&mut window, keys, 4, true, 3);
        window.text(keys, 1, "héllo", at(5));
        port.push(&InjectedEvent {
            kind: InputKind::Button,
            code: 1,
            value: [1.0, 0.0],
            window: NO_WINDOW,
            at: Nanos(4),
        })
        .map_err(|error| format!("{error:?}"))?;
        key(&mut window, keys, 4, false, 9);
        let mut order = Vec::new();
        let mut text = String::new();
        rings.drain(Nanos(6), &mut |record, bytes| {
            order.push((record.at_ns, record.kind));
            if !bytes.is_empty() {
                text = String::from_utf8_lossy(bytes).into_owned();
            }
        });
        assert_eq!(
            order,
            [
                (1, InputKind::Attach),
                (1, InputKind::Attach),
                (3, InputKind::Key),
                (4, InputKind::Button),
                (5, InputKind::Text),
                (5, InputKind::Relative),
            ]
        );
        assert_eq!(text, "héllo");
        // Dated after the boundary: waits for the next one.
        assert_eq!(drained(&mut rings, 9).len(), 1);
        Ok(())
    }

    #[test]
    fn detach_releases_then_frees_the_slot_at_the_boundary() -> Outcome {
        let mut rings = rings(16, 50)?;
        let mut ring = rings
            .open_producer(ProducerKind::Pads, false)
            .ok_or("open")?;
        let pad = ring
            .attach(
                DeviceKind::Gamepad,
                InputPath::Gilrs,
                intern("pad")?,
                NO_WINDOW,
                at(1),
            )
            .map_err(|refusal| format!("{refusal:?}"))?;
        ring.front(pad, NO_WINDOW, InputKind::Button, 3, true, at(2));
        ring.axis(pad, NO_WINDOW, 1, 0.5, at(2));
        assert_eq!(
            ring.detach(pad, NO_WINDOW, InputKind::Button, at(3)),
            Written::Pushed
        );
        assert_eq!(ring.axis(pad, NO_WINDOW, 1, 0.5, at(4)), Written::Pushed);
        let seen = drained(&mut rings, 5);
        let kinds: Vec<(InputKind, Option<bool>)> = seen
            .iter()
            .map(|record| (record.kind, record.pressed()))
            .collect();
        assert_eq!(
            kinds,
            [
                (InputKind::Attach, None),
                (InputKind::Button, Some(true)),
                (InputKind::Axis, None),
                (InputKind::Button, Some(false)),
                (InputKind::Detach, None),
            ]
        );
        // The slot is free again: a write for the old device is refused.
        assert_eq!(rings.shared().devices.present(), 0);
        assert_eq!(
            ring.axis(pad, NO_WINDOW, 1, 0.5, at(6)),
            Written::StaleDevice
        );
        let again = ring
            .attach(
                DeviceKind::Gamepad,
                InputPath::Gilrs,
                intern("pad")?,
                NO_WINDOW,
                at(7),
            )
            .map_err(|refusal| format!("{refusal:?}"))?;
        assert_eq!(again.slot(), pad.slot());
        assert_ne!(again.compact(), pad.compact());
        // An element past what a slot holds is refused too; both refusals are counted.
        assert_eq!(
            ring.axis(again, NO_WINDOW, 8, 0.5, at(8)),
            Written::UnknownCode
        );
        assert_eq!(
            ring.front(again, NO_WINDOW, InputKind::Button, 256, true, at(8)),
            Written::UnknownCode
        );
        assert_eq!(ring.text(again, NO_WINDOW, "a", at(8)), Written::NoTextRing);
        let status = rings.shared().producer_status(ProducerKind::Pads);
        assert_eq!((status.stale_device, status.unknown_code), (1, 2));
        assert_eq!((status.text_without_ring, status.overflowed), (1, 0));
        Ok(())
    }

    #[test]
    fn input_path_allocates_nothing() -> Outcome {
        let mut rings = rings(64, 50)?;
        let mut ring = rings
            .open_producer(ProducerKind::Window, true)
            .ok_or("open")?;
        let keys = ring
            .attach(
                DeviceKind::Keyboard,
                InputPath::WindowEvents,
                intern("keys")?,
                1,
                at(1),
            )
            .map_err(|refusal| format!("{refusal:?}"))?;
        let port = InjectionPort::open(Arc::clone(rings.shared()), intern("agent")?)
            .map_err(|error| format!("{error:?}"))?;
        let mut pads = rings
            .open_producer(ProducerKind::Pads, false)
            .ok_or("open")?;
        let pad_name = intern("pad")?;
        let mut seen = 0_u32;
        let mut written = Vec::with_capacity(16);
        let mut resynchronised = 0;
        for round in 0..4_u64 {
            let now = 10 * (round + 1);
            let counted = allocation_counter::measure(|| {
                // A pad arrives, moves an axis, presses more buttons than its ring holds (the
                // boundary resynchronises them), then leaves.
                if let Ok(pad) = pads.attach(
                    DeviceKind::Gamepad,
                    InputPath::Gilrs,
                    pad_name,
                    NO_WINDOW,
                    at(now),
                ) {
                    pads.axis(pad, NO_WINDOW, 1, 0.5, at(now));
                    for code in 0..80 {
                        pads.front(pad, NO_WINDOW, InputKind::Button, code, true, at(now));
                    }
                    let report = rings.drain(Nanos(now), &mut |_, _| seen += 1);
                    resynchronised += report.resynchronised;
                    pads.detach(pad, NO_WINDOW, InputKind::Button, at(now));
                }
                written.push(key(&mut ring, keys, 7, true, now));
                written.push(ring.motion(keys, 1, InputKind::Wheel, [0.0, 1.0], at(now)));
                written.push(ring.text(keys, 1, "a", at(now)));
                written.push(key(&mut ring, keys, 7, false, now));
                let injected = port.push(&InjectedEvent {
                    kind: InputKind::Relative,
                    code: 0,
                    value: [1.0, 1.0],
                    window: 1,
                    at: Nanos(now),
                });
                seen += u32::from(injected.is_ok());
                let report = rings.drain(Nanos(now), &mut |_, _| seen += 1);
                seen += report.records;
            });
            assert_eq!(counted.count_total, 0, "round {round}");
        }
        assert!(written.iter().all(|written| *written == Written::Pushed));
        assert!(seen > 0);
        assert!(resynchronised > 0);
        // Every pad left and was freed: only the keyboard and the injected device are left.
        assert_eq!(rings.shared().devices().present(), 2);
        Ok(())
    }
}
