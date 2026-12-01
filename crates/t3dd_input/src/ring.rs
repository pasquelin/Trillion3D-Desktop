//! The rings of the input: one per producer, one writer each, and the bounded queue of the
//! injection, several writers; their one reader is the boundary of each step.
//!
//! A producer dates its event, advances the slot of its device on the board, then pushes its
//! record. A full ring never makes it wait: the record that does not fit is counted
//! (`ring_overflowed`), and the slot stays right. The boundary that follows sees the
//! overflow and resynchronises the fronts on the held buttons: no key stays down, no release
//! is lost; what may be lost, and is counted, is a press shorter than the overflow.

use core::num::{NonZeroU16, NonZeroUsize};
use core::sync::atomic::{AtomicBool, AtomicU8, AtomicU32, AtomicU64, Ordering};
use std::sync::Arc;

use t3dd_alloc::CacheAligned;
use t3dd_base::{NS_PER_MS, Nanos};
use t3dd_collections::{BitSet, BoundedQueue, NameId, SpscConsumer, SpscRing};
use t3dd_module::{ServiceRequester, TopicEmitter};

use crate::board::injected_axis_word;
use crate::board::{BITS_PER_WORD, BoardShape, InputStateBoard};
use crate::commands::device_words;
use crate::devices::{
    AttachedDevice, DeviceDescription, DeviceKind, DeviceRefusal, DeviceState, DeviceTable,
    InputPath,
};
use crate::inject::{InjectionPort, InputError};
use crate::producer::{ENGINE_PRODUCERS, PLATFORM_PRODUCERS_MOST, ProducerKind};
use crate::record::{
    InputKind, InputRecord, NO_WINDOW, PAIR, RecordFlags, TouchPhase, text_pieces,
};
use crate::settings::Background;

/// The places of the bits set in `bits`, lowest first.
#[inline]
pub(crate) fn set_bits(mut bits: u64) -> impl Iterator<Item = usize> {
    core::iter::from_fn(move || {
        (bits != 0).then(|| {
            let bit = usize::try_from(bits.trailing_zeros()).unwrap_or(BITS_PER_WORD);
            bits &= bits - 1;
            bit
        })
    })
}

/// A count of slots as the counters keep it.
#[inline]
pub(crate) fn as_count(slots: usize) -> u64 {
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
    /// The start of a finger more than the places of the ring (`input.touch.max_points`):
    /// nothing written.
    TouchPointsFull,
    /// A move or an end of a finger the ring does not follow (its start refused, or its place
    /// given back by a cancel): nothing written.
    UnknownFinger,
}

/// What a loss of focus wrote: a release of every held button, a cancel of every finger
/// down; and whether the producers write presses now.
#[derive(Clone, Copy, PartialEq, Eq, Debug, Default)]
pub struct Released {
    /// The synthetic releases of buttons and cancels of fingers pushed.
    pub released: u32,
    /// The synthetic releases and cancels that did not fit, counted as overflows: the next
    /// boundary writes the releases of the buttons by its resynchronisation, and the cancels
    /// of the fingers in their place.
    pub overflowed: u32,
    /// Whether the producers write presses, axes, motions, touches and texts while the
    /// process has not the focus (`input.background = keep`); a release always passes. The
    /// producers of the main thread keep it in a variable of their thread.
    pub accepts_presses: bool,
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

    /// Adds what another release wrote.
    fn add(&mut self, other: Self) {
        self.released += other.released;
        self.overflowed += other.overflowed;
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

    /// Changes `input.os_timestamp`, as the module reads it at the service point that receives
    /// it: a producer dates its next event by it. One atomic write.
    pub(crate) fn set_use_system(&self, use_system: bool) {
        self.use_system.store(use_system, Ordering::Relaxed);
    }

    /// Whether a producer dates its events by the system's time, `input.os_timestamp = auto`,
    /// as `input.status` says it: one relaxed load, off the frame.
    pub(crate) fn uses_system(&self) -> bool {
        self.use_system.load(Ordering::Relaxed)
    }

    /// Changes `input.timestamp.max_skew_ms`, as the module reads it at the service point that
    /// receives it: a producer dates its next event by it. One atomic write.
    pub(crate) fn set_max_skew_ms(&self, max_skew_ms: u32) {
        self.max_skew_ns
            .store(u64::from(max_skew_ms) * NS_PER_MS, Ordering::Relaxed);
    }

    /// The instant of an event, its flags, and whether a time of the system was refused:
    /// later than the receipt, or earlier by more than the skew.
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

/// The counts of one producer, read by `input.status`. What the boundary touches at each
/// call (`overflowed`, read; `consumed`, written) has a line of its own, so that it never
/// takes away the line the producer writes at each record.
#[derive(Default)]
pub(crate) struct ProducerCounters {
    open: AtomicBool,
    pushed: AtomicU64,
    overflowed: CacheAligned<AtomicU64>,
    stamp_rejected: AtomicU64,
    unknown_code: AtomicU64,
    stale_device: AtomicU64,
    touch_points_full: AtomicU64,
    touch_unknown_finger: AtomicU64,
    time_raised: AtomicU64,
    capacity: AtomicU64,
    consumed: CacheAligned<AtomicU64>,
}

/// The counts of a ring that its one writer keeps: each is kept here, then stored in its
/// shared word, so that a count costs no read-modify-write on the path of an event.
#[derive(Clone, Copy)]
struct RingCounts {
    pushed: u64,
    overflowed: u64,
    stamp_rejected: u64,
    unknown_code: u64,
    stale_device: u64,
    touch_points_full: u64,
    touch_unknown_finger: u64,
    time_raised: u64,
}

impl RingCounts {
    /// The counts `counters` hold, when a ring opens.
    fn of(counters: &ProducerCounters) -> Self {
        let read = |count: &AtomicU64| count.load(Ordering::Relaxed);
        Self {
            pushed: read(&counters.pushed),
            overflowed: read(&counters.overflowed),
            stamp_rejected: read(&counters.stamp_rejected),
            unknown_code: read(&counters.unknown_code),
            stale_device: read(&counters.stale_device),
            touch_points_full: read(&counters.touch_points_full),
            touch_unknown_finger: read(&counters.touch_unknown_finger),
            time_raised: read(&counters.time_raised),
        }
    }
}

/// One more of the count `local` of a ring, stored in `shared` with `order`.
#[inline]
fn bump(local: &mut u64, shared: &AtomicU64, order: Ordering) {
    *local += 1;
    shared.store(*local, order);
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
    /// The starts of a finger refused for want of a place: written nowhere.
    pub touch_points_full: u64,
    /// The moves and ends of a finger the ring does not follow: written nowhere.
    pub touch_unknown_finger: u64,
    /// The records dated earlier than the record before them in the ring, given its time.
    pub time_raised: u64,
    /// The free slots of its ring: its capacity less what was pushed and not yet read by the
    /// last boundary.
    pub free_slots: u64,
}

/// The sizes of the rings, from the settings: `input.ring_records` records per ring, and
/// `input.touch.max_points` places of fingers per ring; a text travels in the records, in
/// pieces.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct RingSizes {
    /// The records of each ring, and of the injection queue.
    pub records: NonZeroUsize,
    /// The fingers a ring follows at once: the places of its table, reserved when it opens.
    pub touch_points: NonZeroU16,
}

/// What the focus of the process does: `input.focus_loss.release` and `input.background`,
/// read by the rings, so that the module of the window reads no setting of the input.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct FocusRules {
    /// Whether a loss of focus releases the held buttons, rests the axes and cancels the
    /// fingers (`input.focus_loss.release`).
    pub release: bool,
    /// What the producers write while the process has not the focus (`input.background`).
    pub background: Background,
}

/// Fixed (format): the bit of the focus in the word « presses are accepted »: one window of
/// the process at least has the focus. Only the ring of the window writes it.
const FOCUS_BIT: u8 = 1;

/// Fixed (format): the bit of `input.background = keep` in the word « presses are accepted »:
/// the producers write presses without the focus. Only the module writes it.
const KEEP_BIT: u8 = 1 << 1;

/// What the producers, the boundary and the commands share: the board, the table of the
/// devices, the rules of the time and of the focus, whether presses are written now, the
/// counts of each producer and the injection queue. Infrastructure of the module, one per
/// module, made off the frame.
pub struct InputShared {
    pub(crate) board: InputStateBoard,
    pub(crate) devices: DeviceTable,
    pub(crate) stamps: StampRules,
    /// `input.focus_loss.release`.
    focus_loss_release: AtomicBool,
    /// Whether the producers write presses now: two bits, the focus (`FOCUS_BIT`) and
    /// `input.background = keep` (`KEEP_BIT`), each written alone by its one writer, only
    /// when it changes; presses are accepted when either is set. Read by a producer off the
    /// main thread once per event.
    presses: AtomicU8,
    producers: Box<[Arc<CacheAligned<ProducerCounters>>]>,
    /// The places of the fingers of a ring: an injected touch names one of them.
    pub(crate) touch_points: u16,
    pub(crate) injection: BoundedQueue<InputRecord>,
    pub(crate) injections: CacheAligned<InjectionCounts>,
}

/// The counts of the writers of the injection queue: the number of the next injection; the
/// injections between their start and the end of their write on the board; those whose
/// record entered the queue. The numbers are taken relaxed, a call reserving its own at once:
/// they only tell the injections apart, and publish nothing. The writers change the two others
/// in release, and the boundary reads them in acquire: the accepted once per step while the
/// door is open, to know whether the queue holds a record to take; both at a step that took an
/// injection, for the correction.
#[derive(Default)]
pub(crate) struct InjectionCounts {
    pub(crate) seq: AtomicU64,
    pub(crate) in_flight: AtomicU64,
    pub(crate) accepted: AtomicU64,
}

impl InputShared {
    /// The board and the table of `shape`, the rules of the time and of the focus, an
    /// injection queue of `sizes.records` records, and the counts of the producers of the
    /// engine and of the `platform` producers of the kit of a console (at most
    /// `PLATFORM_PRODUCERS_MOST`). The process starts with the focus: a host without a window
    /// (a tool with gamepads) accepts presses.
    pub fn new(
        shape: BoardShape,
        stamps: StampRules,
        focus: FocusRules,
        sizes: RingSizes,
        platform: usize,
    ) -> Self {
        let producers = ENGINE_PRODUCERS + platform.min(PLATFORM_PRODUCERS_MOST);
        Self {
            board: InputStateBoard::new(shape),
            devices: DeviceTable::new(shape.slots),
            stamps,
            focus_loss_release: AtomicBool::new(focus.release),
            presses: AtomicU8::new(if focus.background == Background::Keep {
                FOCUS_BIT | KEEP_BIT
            } else {
                FOCUS_BIT
            }),
            producers: (0..producers)
                .map(|_| Arc::new(CacheAligned(ProducerCounters::default())))
                .collect(),
            touch_points: sizes.touch_points.get(),
            injection: BoundedQueue::new(sizes.records),
            injections: CacheAligned(InjectionCounts::default()),
        }
    }

    /// The producers whose counts are kept: those of the engine, then those of the kit.
    pub(crate) fn producer_count(&self) -> usize {
        self.producers.len()
    }

    /// Changes `input.focus_loss.release`, as the module reads it at the service point that
    /// receives it: for the next loss of focus. One atomic write.
    pub(crate) fn set_focus_release(&self, release: bool) {
        self.focus_loss_release.store(release, Ordering::Relaxed);
    }

    /// Changes `input.background`, as the module reads it at the service point that receives
    /// it: its bit only, in the word « presses are accepted », which a producer off the main
    /// thread reads at its next event (the rings of the main thread and of the raw input at
    /// their next change of focus). One atomic read, and a write only when the bit changes: the
    /// module is its one writer, so the read sees its last write.
    pub(crate) fn set_background(&self, background: Background) {
        let keep = background == Background::Keep;
        if (self.presses.load(Ordering::Relaxed) & KEEP_BIT != 0) == keep {
            return;
        }
        if keep {
            self.presses.fetch_or(KEEP_BIT, Ordering::Relaxed);
        } else {
            self.presses.fetch_and(!KEEP_BIT, Ordering::Relaxed);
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

    /// The counts of producer `kind`, off the frame: nothing for a producer whose counts are
    /// not kept; for the injection queue, its own sources (`injection_status`).
    pub fn producer_status(&self, kind: ProducerKind) -> ProducerStatus {
        if kind == ProducerKind::Injection {
            return self.injection_status();
        }
        let Some(counters) = self.producers.get(kind.index()) else {
            return ProducerStatus::default();
        };
        let pushed = counters.pushed.load(Ordering::Relaxed);
        let consumed = counters.consumed.load(Ordering::Relaxed);
        let capacity = counters.capacity.load(Ordering::Relaxed);
        ProducerStatus {
            open: counters.open.load(Ordering::Relaxed),
            pushed,
            overflowed: counters.overflowed.load(Ordering::Relaxed),
            stamp_rejected: counters.stamp_rejected.load(Ordering::Relaxed),
            unknown_code: counters.unknown_code.load(Ordering::Relaxed),
            stale_device: counters.stale_device.load(Ordering::Relaxed),
            touch_points_full: counters.touch_points_full.load(Ordering::Relaxed),
            touch_unknown_finger: counters.touch_unknown_finger.load(Ordering::Relaxed),
            time_raised: counters.time_raised.load(Ordering::Relaxed),
            free_slots: capacity.saturating_sub(pushed.saturating_sub(consumed)),
        }
    }

    /// The records that did not fit the ring of producer `kind`, while that ring is open: two
    /// relaxed loads, read by the module at its service point only. `None` for a ring closed,
    /// for the injection, whose full queue is said to the caller of the command, and for a
    /// producer whose counts are not kept.
    pub(crate) fn ring_overflowed(&self, kind: ProducerKind) -> Option<u64> {
        if kind == ProducerKind::Injection {
            return None;
        }
        let counters = self.producers.get(kind.index())?;
        counters
            .open
            .load(Ordering::Relaxed)
            .then(|| counters.overflowed.load(Ordering::Relaxed))
    }

    /// The injection queue, as `input.status` says it, off the frame: whether its door is
    /// open, its free places now, the injections accepted, the events a full queue did not
    /// take, and the times the boundary raised. Relaxed loads of counts that publish nothing,
    /// and one look at the length of the queue: not a picture of one instant. The refusals of
    /// an injection go back to its caller, never counted: they read 0.
    fn injection_status(&self) -> ProducerStatus {
        let Some(counters) = self.producers.get(ProducerKind::Injection.index()) else {
            return ProducerStatus::default();
        };
        let queue = &self.injection;
        ProducerStatus {
            open: counters.open.load(Ordering::Relaxed),
            pushed: self.injections.accepted.load(Ordering::Relaxed),
            overflowed: counters.overflowed.load(Ordering::Relaxed),
            time_raised: counters.time_raised.load(Ordering::Relaxed),
            free_slots: as_count(queue.capacity().saturating_sub(queue.len())),
            ..ProducerStatus::default()
        }
    }

    /// Counts `events` of a call that a full injection queue did not take: one relaxed
    /// addition, on the path of that refusal only. Several threads of commands may add; the
    /// boundary never reads it.
    pub(crate) fn injection_overflowed(&self, events: u64) {
        if let Some(counters) = self.producers.get(ProducerKind::Injection.index()) {
            counters.overflowed.fetch_add(events, Ordering::Relaxed);
        }
    }

    /// Readies the board slot of a device just attached and returns it.
    pub(crate) fn attach_device(
        &self,
        description: DeviceDescription,
    ) -> Result<AttachedDevice, DeviceRefusal> {
        let id = self.devices.attach(description)?;
        self.board
            .ready_slot(id.slot(), description.kind == DeviceKind::Injected);
        Ok(id)
    }
}

/// A finger given a place: its device, in compact form, and the system's id of the finger.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
struct FingerPlace {
    device: u32,
    finger: u64,
}

/// A place of a finger, as its ring knows it.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
enum Place {
    /// No finger: a start may take it.
    Free,
    /// A finger down.
    Down(FingerPlace),
    /// The end of its finger did not fit the ring: the boundary gives it back, then clears its
    /// bit of « end due », and the place is free again.
    EndDue,
}

/// The ends of fingers lost on a full ring, shared by the ring and the boundary: a bit
/// « end due » per place and the device of each place, reserved when the ring opens. Written
/// by the ring only when an end does not fit, read by the boundary only when the ring
/// overflowed: nothing on the path of an event.
struct FingerEnds {
    due: Box<[AtomicU64]>,
    devices: Box<[AtomicU32]>,
}

impl FingerEnds {
    /// The words of `places` places.
    fn new(places: usize) -> Self {
        Self {
            due: (0..places.div_ceil(BITS_PER_WORD))
                .map(|_| AtomicU64::new(0))
                .collect(),
            devices: (0..places).map(|_| AtomicU32::new(0)).collect(),
        }
    }

    /// The word of `place` and its bit.
    fn bit_of(&self, place: usize) -> (Option<&AtomicU64>, u64) {
        (
            self.due.get(place / BITS_PER_WORD),
            1_u64 << (place % BITS_PER_WORD),
        )
    }

    /// The end of the finger of `place`, of `device`, did not fit: its device written, then
    /// its bit set (release), before the overflow is counted.
    fn note(&self, place: usize, device: u32) {
        if let Some(kept) = self.devices.get(place) {
            kept.store(device, Ordering::Relaxed);
        }
        if let (Some(word), bit) = self.bit_of(place) {
            word.fetch_or(bit, Ordering::Release);
        }
    }

    /// Whether the boundary gave the end of `place` back (acquire): read by the ring only for
    /// a place it knows due.
    fn given_back(&self, place: usize) -> bool {
        match self.bit_of(place) {
            (Some(word), bit) => word.load(Ordering::Acquire) & bit == 0,
            (None, _) => true,
        }
    }

    /// Hands over a synthetic cancel for each end due, at `now`, for no window; one of a
    /// device no longer in its slot is dropped, its detach having ended its fingers. Then
    /// clears their bits (release), which gives the places back to the ring. A scan of
    /// ⌈`input.touch.max_points` ÷ 64⌉ words.
    fn give_back(
        &self,
        devices: &DeviceTable,
        now: Nanos,
        report: &mut DrainReport,
        visit: &mut dyn FnMut(&InputRecord),
    ) {
        for (word_at, word) in self.due.iter().enumerate() {
            let bits = word.load(Ordering::Acquire);
            if bits == 0 {
                continue;
            }
            for bit in set_bits(bits) {
                let place = word_at * BITS_PER_WORD + bit;
                let device = self
                    .devices
                    .get(place)
                    .map_or(0, |kept| kept.load(Ordering::Relaxed));
                match u16::try_from(place) {
                    Ok(code) if devices.holds_compact(device) => {
                        let mut record = InputRecord::touch(
                            device,
                            NO_WINDOW,
                            code,
                            TouchPhase::Cancel,
                            [0.0; PAIR],
                            None,
                        );
                        record.at_ns = now.0;
                        record.flags = RecordFlags::SYNTHETIC.with(RecordFlags::OVERFLOW);
                        report.records += 1;
                        visit(&record);
                    }
                    _ => report.dropped += 1,
                }
            }
            word.fetch_and(!bits, Ordering::Release);
        }
    }
}

/// The ring of one producer, and its one writer: made by `InputRings::open_producer`, handed
/// to the producer's thread. Every write dates the event, advances the slot of the device,
/// then pushes the record; none allocates, none waits, none takes a lock. It keeps the slots
/// of the devices it attached, read only at a loss of focus; the places of the fingers, and
/// the ends of fingers it could not push, shared with the boundary; and the time of its last
/// record, which the next one never goes before.
pub struct ProducerRing {
    kind: ProducerKind,
    records: SpscRing<InputRecord>,
    attached: BitSet,
    fingers: Box<[Place]>,
    ends: Arc<FingerEnds>,
    last_at: Nanos,
    counts: RingCounts,
    /// The counts of its producer, reached without an index.
    counters: Arc<CacheAligned<ProducerCounters>>,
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
    /// record; when the record does not fit, marks the attach lost, for the boundary to say it.
    /// Off the frame: a scan of the table at most.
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
    ) -> Result<AttachedDevice, DeviceRefusal> {
        let id = self.shared.attach_device(DeviceDescription {
            kind,
            path,
            producer: self.kind,
            name,
        })?;
        // The set holds every slot of the table from the opening: this never allocates.
        self.attached.insert(id.slot());
        let record = InputRecord::new(InputKind::Attach, id.compact(), window, 0, Nanos(0));
        let (at, stamped) = self.stamp(time);
        if !self.try_push(record, at, stamped) {
            // The mark is set before the overflow is counted, as for a detach lost, so the
            // boundary that sees the count, or a later record of the device, sees the mark.
            self.shared.devices.note_attach_lost(id);
            self.overflow();
        }
        Ok(id)
    }

    /// A key or a button (`kind`) pressed or released.
    #[inline]
    pub fn front(
        &mut self,
        device: AttachedDevice,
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
        device: AttachedDevice,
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
        device: AttachedDevice,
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
        device: AttachedDevice,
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

    /// A finger of a touch surface: `finger` is the system's id, which a new finger may take
    /// again once the one before it ended. The ring gives it a place, from 0 to
    /// `input.touch.max_points` − 1, at its start, and takes it back when its end or its
    /// cancel fits the ring: the place is the code of the record. An end that does not fit is
    /// given back by the next boundary, and its place is taken again only then. A start more
    /// than the places is refused and counted, and so, apart, is the rest of a finger the ring
    /// does not follow. At most `input.touch.max_points` comparisons, in lines of this ring;
    /// a start also reads the bit of a place it knows due.
    #[inline]
    #[expect(
        clippy::too_many_arguments,
        reason = "a touch is a device, a window, a finger, a phase, a position, a pressure and a time: each a field of its record"
    )]
    pub fn touch(
        &mut self,
        device: AttachedDevice,
        window: u32,
        finger: u64,
        phase: TouchPhase,
        position: [f64; PAIR],
        pressure: Option<f32>,
        time: EventTime,
    ) -> Written {
        if let Some(refused) = self.refuse(device) {
            return refused;
        }
        let compact = device.compact();
        let wanted = FingerPlace {
            device: compact,
            finger,
        };
        let starts = phase == TouchPhase::Start;
        let mut held = None;
        let mut free = None;
        for at in 0..self.fingers.len() {
            match self.fingers[at] {
                Place::Down(down) if down == wanted => {
                    held = Some(at);
                    break;
                }
                Place::Free if free.is_none() => free = Some(at),
                Place::EndDue if starts && free.is_none() && self.ends.given_back(at) => {
                    self.fingers[at] = Place::Free;
                    free = Some(at);
                }
                _ => {}
            }
        }
        let place = match (held, phase) {
            (Some(at), _) => at,
            (None, TouchPhase::Start) => match free {
                Some(at) => at,
                None => return self.refused(Written::TouchPointsFull),
            },
            // A finger the ring does not follow: its start was refused, or a cancel gave its
            // place back.
            (None, _) => return self.refused(Written::UnknownFinger),
        };
        let (Ok(code), Some(kept)) = (u16::try_from(place), self.fingers.get_mut(place)) else {
            return self.refused(Written::TouchPointsFull);
        };
        let record = InputRecord::touch(compact, window, code, phase, position, pressure);
        if matches!(phase, TouchPhase::End | TouchPhase::Cancel) {
            let (at, stamped) = self.stamp(time);
            return self.end_finger(place, record, at, stamped);
        }
        *kept = Place::Down(wanted);
        self.push(record, time, RecordFlags::NONE)
    }

    /// Pushes the end or the cancel of the finger of `place`: when it fits, the place is free;
    /// when it does not, the ring notes the end due for the boundary, keeps the place, then
    /// counts the overflow.
    fn end_finger(
        &mut self,
        place: usize,
        record: InputRecord,
        at: Nanos,
        flags: RecordFlags,
    ) -> Written {
        let fits = self.try_push(record, at, flags);
        if let Some(kept) = self.fingers.get_mut(place) {
            *kept = if fits { Place::Free } else { Place::EndDue };
        }
        if fits {
            return Written::Pushed;
        }
        self.ends.note(place, record.device);
        self.overflow()
    }

    /// A text: cut at the bounds of its characters into pieces of at most `TEXT_PIECE_BYTES`
    /// bytes, one record each, one after the other at one instant, each but the last flagged
    /// `TEXT_CONTINUES` (a bit of a byte written anyway). Written whole, or counted whole as
    /// one overflow: one look at the free places of the ring per text, never per key. A
    /// keystroke (one to four bytes) is one record; an empty text is no event: it writes
    /// nothing, is neither dated nor counted, and its device is not checked.
    pub fn text(
        &mut self,
        device: AttachedDevice,
        window: u32,
        text: &str,
        time: EventTime,
    ) -> Written {
        // No event: neither dated nor counted.
        if text.is_empty() {
            return Written::Pushed;
        }
        if let Some(refused) = self.refuse(device) {
            return refused;
        }
        if self.records.free_slots() < text_pieces(text).count() {
            return self.overflow();
        }
        let (at, stamped) = self.stamp(time);
        let mut written = Written::Pushed;
        let mut pieces = text_pieces(text).peekable();
        while let Some(piece) = pieces.next() {
            let Some(record) = InputRecord::text_piece(device.compact(), window, piece) else {
                continue;
            };
            let flags = if pieces.peek().is_some() {
                stamped.with(RecordFlags::TEXT_CONTINUES)
            } else {
                stamped
            };
            // Room was checked above: the ring has one writer, this one.
            written = self.push_at(record, at, flags);
        }
        written
    }

    /// A device seen leaving: a synthetic release for each held button, a synthetic cancel
    /// for each of its fingers down (their places given back), its axes at rest, the slot
    /// marked detached, then its detach record, all for `NO_WINDOW`: the device leaves every
    /// window. The boundary that reads it frees the slot.
    pub fn detach(
        &mut self,
        device: AttachedDevice,
        button_kind: InputKind,
        time: EventTime,
    ) -> Written {
        if let Some(refused) = self.refuse(device) {
            return refused;
        }
        let slot = device.slot();
        let (at, stamped) = self.stamp(time);
        let synthetic = stamped.with(RecordFlags::SYNTHETIC);
        self.release_slot(
            slot,
            device.compact(),
            button_kind,
            NO_WINDOW,
            at,
            synthetic,
        );
        self.cancel_fingers(Some(device.compact()), NO_WINDOW, at, synthetic);
        self.shared.board.rest_axes(slot, at);
        if self.shared.devices.mark_detached(device).is_err() {
            return self.refused(Written::StaleDevice);
        }
        self.attached.remove(slot);
        let record = InputRecord::new(InputKind::Detach, device.compact(), NO_WINDOW, 0, Nanos(0));
        if self.try_push(record, at, stamped) {
            return Written::Pushed;
        }
        // The mark is set before the overflow is counted, so the boundary that sees the count
        // sees the mark; a record in the ring never has it.
        self.shared.devices.note_detach_lost(device);
        self.overflow()
    }

    /// The window `window` lost the focus: a synthetic release, for `window`, of every button
    /// a device of this ring holds, its bit cleared on the board; the axes of its devices at
    /// rest; and a synthetic cancel of every finger down on this ring, its place given back.
    /// None of it when `input.focus_loss.release` is false. The system gives the keyboard to
    /// one window at a time, so what the devices of this ring hold is what that window held.
    /// The main thread calls it on its rings after `set_process_focus`; a producer on its own
    /// thread calls it, with `NO_WINDOW`, when it sees `accepts_presses` fall. Never writes
    /// the word « presses are accepted »: it says it back in the result, one relaxed load.
    /// Costs nothing on the path of an event.
    pub fn focus_lost(&mut self, window: u32, time: EventTime) -> Released {
        let mut released = if self.shared.focus_loss_release.load(Ordering::Relaxed) {
            self.release_held(window, time)
        } else {
            Released::default()
        };
        released.accepts_presses = self.accepts_presses();
        released
    }

    /// Whether at least one window of the process has the focus, as the main thread's table
    /// of the windows says at each notice of focus: the one writer of the bit of the focus,
    /// one atomic « or » or « and » on it alone, on the ring of the window only; on any other
    /// ring, it writes nothing. Returns whether presses are accepted now.
    pub fn set_process_focus(&mut self, focused: bool) -> bool {
        if self.kind != ProducerKind::Window {
            return self.accepts_presses();
        }
        let word = &self.shared.presses;
        let after = if focused {
            word.fetch_or(FOCUS_BIT, Ordering::Relaxed) | FOCUS_BIT
        } else {
            word.fetch_and(!FOCUS_BIT, Ordering::Relaxed) & !FOCUS_BIT
        };
        after != 0
    }

    /// Whether the producers write presses, axes, motions, touches and texts now: the focus,
    /// or `input.background = keep`; a release always passes. One relaxed load of a word
    /// written only when the focus changes: for a producer off the main thread (gilrs, a kit).
    #[inline]
    pub fn accepts_presses(&self) -> bool {
        self.shared.presses.load(Ordering::Relaxed) != 0
    }

    /// A synthetic release of every button a device of this ring holds, its axes at rest, and
    /// a cancel of every finger down, for `window`: a scan of the slots this ring attached and
    /// of its places of fingers, and, per held button, an atomic « and » and a write; per
    /// device, its axes; per finger, a write.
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
                released.add(self.release_slot(slot, compact, front, window, at, synthetic));
                self.shared.board.rest_axes(slot, at);
            }
        }
        self.attached = attached;
        released.add(self.cancel_fingers(None, window, at, synthetic));
        released
    }

    /// A cancel of every finger still down, of the device `compact` or, `None`, of every
    /// device of this ring, for `window` at `at` with `flags`; a cancel that does not fit is
    /// given back by the next boundary (`end_finger`). A scan of the `input.touch.max_points`
    /// places of this ring. The system gives no position with the cancel: the record carries
    /// the origin.
    fn cancel_fingers(
        &mut self,
        compact: Option<u32>,
        window: u32,
        at: Nanos,
        flags: RecordFlags,
    ) -> Released {
        let mut cancelled = Released::default();
        for place in 0..self.fingers.len() {
            let Some(Place::Down(down)) = self.fingers.get(place).copied() else {
                continue;
            };
            if compact.is_some_and(|device| device != down.device) {
                continue;
            }
            let Ok(code) = u16::try_from(place) else {
                continue;
            };
            let record = InputRecord::touch(
                down.device,
                window,
                code,
                TouchPhase::Cancel,
                [0.0; PAIR],
                None,
            );
            cancelled.note(self.end_finger(place, record, at, flags));
        }
        cancelled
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
            for bit in set_bits(self.shared.board.held_bits(slot, word)) {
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

    /// Whether `device` is no longer attached in its slot: one load of its word.
    #[inline]
    fn refuse(&mut self, device: AttachedDevice) -> Option<Written> {
        if self.shared.devices.is_attached(device) {
            None
        } else {
            Some(self.refused(Written::StaleDevice))
        }
    }

    /// Counts an event refused for its device or its element: written nowhere, never lost
    /// without a trace.
    #[cold]
    fn refused(&mut self, refusal: Written) -> Written {
        let counters = &self.counters;
        let (local, shared) = match refusal {
            Written::StaleDevice => (&mut self.counts.stale_device, &counters.stale_device),
            Written::TouchPointsFull => (
                &mut self.counts.touch_points_full,
                &counters.touch_points_full,
            ),
            Written::UnknownFinger => (
                &mut self.counts.touch_unknown_finger,
                &counters.touch_unknown_finger,
            ),
            _ => (&mut self.counts.unknown_code, &counters.unknown_code),
        };
        bump(local, shared, Ordering::Relaxed);
        refusal
    }

    /// The instant of an event and the flag of its time; counts a time of the system refused.
    /// The time of a ring never goes back: an instant earlier than the last record's takes
    /// that one, without the flag of the system's time, and is counted. One comparison and
    /// one local write.
    #[inline]
    fn stamp(&mut self, time: EventTime) -> (Nanos, RecordFlags) {
        let (at, stamped, rejected) = self.shared.stamps.stamp(time);
        if rejected {
            let counters = &self.counters;
            bump(
                &mut self.counts.stamp_rejected,
                &counters.stamp_rejected,
                Ordering::Relaxed,
            );
        }
        if at < self.last_at {
            return self.raised();
        }
        self.last_at = at;
        (at, stamped)
    }

    /// An instant raised to the last record's, counted.
    #[cold]
    fn raised(&mut self) -> (Nanos, RecordFlags) {
        let counters = &self.counters;
        bump(
            &mut self.counts.time_raised,
            &counters.time_raised,
            Ordering::Relaxed,
        );
        (self.last_at, RecordFlags::NONE)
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
    fn push_at(&mut self, record: InputRecord, at: Nanos, flags: RecordFlags) -> Written {
        if self.try_push(record, at, flags) {
            Written::Pushed
        } else {
            self.overflow()
        }
    }

    /// Gives `record` its instant, flags and order, and pushes it; whether it fit. A record
    /// that did not fit is the caller's to count (`overflow`), once what the boundary must see
    /// with the count is written.
    #[inline]
    fn try_push(&mut self, mut record: InputRecord, at: Nanos, flags: RecordFlags) -> bool {
        record.at_ns = at.0;
        record.flags = flags;
        record.seq = self.seq;
        self.seq = self.seq.wrapping_add(1);
        self.shared
            .board
            .note_time(AttachedDevice::slot_of_compact(record.device), at);
        if self.records.push(record).is_err() {
            return false;
        }
        let counters = &self.counters;
        bump(&mut self.counts.pushed, &counters.pushed, Ordering::Relaxed);
        true
    }

    /// Counts a record that did not fit.
    fn overflow(&mut self) -> Written {
        let counters = &self.counters;
        bump(
            &mut self.counts.overflowed,
            &counters.overflowed,
            Ordering::Release,
        );
        Written::Overflowed
    }
}

impl Drop for ProducerRing {
    fn drop(&mut self) {
        self.counters.open.store(false, Ordering::Relaxed);
    }
}

/// The reading side of one producer's ring.
struct Feed {
    kind: ProducerKind,
    records: SpscConsumer<InputRecord>,
    ends: Arc<FingerEnds>,
    /// The counts of its producer, reached without an index.
    counters: Arc<CacheAligned<ProducerCounters>>,
    overflow_seen: u64,
    consumed: u64,
    consumed_said: u64,
}

/// What the boundary tells the module that runs it, made at its preparation: the events of a
/// device attached and of a device gone, and the service of the module, asked when the
/// boundary sees a ring that overflowed so that the module tells it (`input.ring_overflowed`).
/// Each costs nothing until a device comes or goes or a ring overflows.
pub(crate) struct BoundaryTeller {
    /// `input.device.added`.
    pub(crate) added: TopicEmitter,
    /// `input.device.removed`.
    pub(crate) removed: TopicEmitter,
    /// The service of the module.
    pub(crate) service: ServiceRequester,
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
/// producer whose ring overflowed. Run by the module, it tells the attaches and the detaches it
/// hands over, and asks the service of the module when it sees an overflow.
pub struct InputRings {
    shared: Arc<InputShared>,
    sizes: RingSizes,
    feeds: Vec<Feed>,
    injection_head: Option<InputRecord>,
    held: Box<[u64]>,
    injected: Option<InjectedSlots>,
    teller: Option<BoundaryTeller>,
}

/// Fixed (format): the mark of a slot of the table that holds no injected device.
const NOT_INJECTED: u16 = u16::MAX;

/// What the boundary, the one reader of the injection queue, keeps of the injected devices:
/// their slots, the last value of each of their axes as the records said (the buttons they
/// hold, it keeps with every device's), the injected records it took since the opening, and
/// the time of the last one. Reserved when the injection opens.
struct InjectedSlots {
    /// The slot of each injected device, in the order of the door.
    slots: Box<[usize]>,
    /// For each slot of the table, the place of its device in `slots`, or `NOT_INJECTED`.
    place_of: Box<[u16]>,
    /// The axes of a slot.
    axes: usize,
    /// The word of each axis of each injected device, as its records said it.
    said_axes: Box<[u64]>,
    /// The injected records taken from the queue and handed over or dropped.
    taken: u64,
    /// The time of the last injected record taken: the next is never dated before it.
    last_at: u64,
    /// The injected records whose time was raised to the one before them, and the count last
    /// published in the counts of the injection, `counters`.
    raised: u64,
    raised_said: u64,
    counters: Arc<CacheAligned<ProducerCounters>>,
    /// Whether this call took an injected record.
    took: bool,
    /// Whether a correction waits for a writer still in flight.
    due: bool,
}

impl InjectedSlots {
    /// Notes what the injected `record`, taken from the queue, says of its axis.
    fn note(&mut self, record: &InputRecord) {
        self.taken += 1;
        self.took = true;
        let Some(value) = record.axis_value() else {
            return;
        };
        let slot = AttachedDevice::slot_of_compact(record.device);
        let Some(&place) = self.place_of.get(slot) else {
            return;
        };
        let at = usize::from(place) * self.axes + usize::from(record.code);
        if let Some(said) = self.said_axes.get_mut(at) {
            *said = injected_axis_word(value, record.seq);
        }
    }
}

impl InputRings {
    /// The reading side of rings of `sizes`, over `shared`. Reserves the buttons held by the
    /// records and the place of one feed per producer.
    pub fn new(shared: Arc<InputShared>, sizes: RingSizes) -> Self {
        let slots = usize::from(shared.board.shape().slots.get());
        let held = slots * shared.board.held_words_per_slot();
        let producers = shared.producer_count();
        Self {
            shared,
            sizes,
            feeds: Vec::with_capacity(producers),
            injection_head: None,
            held: vec![0; held].into_boxed_slice(),
            injected: None,
            teller: None,
        }
    }

    /// What the producers share.
    pub fn shared(&self) -> &Arc<InputShared> {
        &self.shared
    }

    /// Tells, from now on, the attaches and the detaches handed over, and the overflows seen,
    /// through `teller`, which the preparation of the module made.
    pub(crate) fn tell_through(&mut self, teller: BoundaryTeller) {
        self.teller = Some(teller);
    }

    /// Opens the door of the injection, off the frame: attaches one injected device per name
    /// of `names`, in order, and reserves what the boundary keeps of them; says the door open
    /// in the counts of the injection. `None` when the injection is open already.
    ///
    /// # Errors
    ///
    /// `InputError::DeviceTableFull` when the table has no slot for an injected device, or
    /// `names` is empty.
    pub(crate) fn open_injection(
        &mut self,
        names: &[NameId],
    ) -> Option<Result<InjectionPort, InputError>> {
        if self.injected.is_some() {
            return None;
        }
        // The counts of the injection, which `input.status` reads: the door open. Always there:
        // the producers of the engine are always counted.
        let counters = Arc::clone(self.shared.producers.get(ProducerKind::Injection.index())?);
        let devices = names
            .iter()
            .map(|&name| {
                self.shared
                    .attach_device(DeviceDescription {
                        kind: DeviceKind::Injected,
                        path: InputPath::Injection,
                        producer: ProducerKind::Injection,
                        name,
                    })
                    .map_err(|_| InputError::DeviceTableFull)
            })
            .collect::<Result<Box<[AttachedDevice]>, InputError>>();
        let devices = match devices {
            Ok(devices) if !devices.is_empty() => devices,
            Ok(_) => return Some(Err(InputError::DeviceTableFull)),
            Err(error) => return Some(Err(error)),
        };
        let mut place_of = vec![NOT_INJECTED; self.shared.devices.capacity()].into_boxed_slice();
        for (place, device) in devices.iter().enumerate() {
            if let (Some(mark), Ok(place)) = (place_of.get_mut(device.slot()), u16::try_from(place))
            {
                *mark = place;
            }
        }
        let axes = usize::from(self.shared.board.shape().axes.get());
        counters.open.store(true, Ordering::Relaxed);
        self.injected = Some(InjectedSlots {
            slots: devices.iter().map(|device| device.slot()).collect(),
            place_of,
            axes,
            said_axes: vec![0; devices.len() * axes].into_boxed_slice(),
            taken: 0,
            last_at: 0,
            raised: 0,
            raised_said: 0,
            counters,
            took: false,
            due: false,
        });
        Some(Ok(InjectionPort::new(Arc::clone(&self.shared), devices)))
    }

    /// Opens the ring of producer `kind`: off the frame, it reserves the ring. `None` when
    /// that producer's ring is open already, for the injection, which has its queue, and for
    /// a producer of the kit whose counts the module did not reserve.
    pub fn open_producer(&mut self, kind: ProducerKind) -> Option<ProducerRing> {
        if kind == ProducerKind::Injection || self.feeds.iter().any(|feed| feed.kind == kind) {
            return None;
        }
        // `None` past the producers whose counts are kept, before anything is reserved.
        let counters = Arc::clone(self.shared.producers.get(kind.index())?);
        let (records, consumer) = SpscRing::new(self.sizes.records);
        counters.open.store(true, Ordering::Relaxed);
        counters
            .capacity
            .store(as_count(records.capacity()), Ordering::Relaxed);
        let consumed = counters.consumed.load(Ordering::Relaxed);
        let overflowed = counters.overflowed.load(Ordering::Acquire);
        let places = usize::from(self.sizes.touch_points.get());
        let ends = Arc::new(FingerEnds::new(places));
        self.feeds.push(Feed {
            kind,
            records: consumer,
            ends: Arc::clone(&ends),
            counters: Arc::clone(&counters),
            overflow_seen: overflowed,
            consumed,
            consumed_said: consumed,
        });
        Some(ProducerRing {
            kind,
            records,
            attached: BitSet::with_capacity(self.shared.devices.capacity()),
            fingers: vec![Place::Free; places].into_boxed_slice(),
            ends,
            last_at: Nanos(0),
            counts: RingCounts::of(&counters),
            counters,
            seq: 0,
            shared: Arc::clone(&self.shared),
        })
    }

    /// Hands over, to `visit`, every record dated at or before `now`, in one total order,
    /// then resynchronises each producer whose ring overflowed since the last call. A text
    /// is read in the records (`InputRecord::text`). Never allocates, never waits; the
    /// records dated after `now` wait for the next call. When the door of the injection is
    /// open, the count of the injections accepted is read once, in acquire, at the start: the
    /// queue is touched only while it says more than the boundary drew from it, at the start
    /// and after each injected record handed over, so a step without an injection never looks
    /// at the queue. An injection counted during the call waits for the next one. A call that
    /// took an injected record, and the one after a correction put off, put the board of the
    /// injected devices back in the order of the queue (`correct_injected`).
    pub fn drain(&mut self, now: Nanos, visit: &mut dyn FnMut(&InputRecord)) -> DrainReport {
        let mut report = DrainReport::default();
        // Acquire: each writer counts its injection after its record entered the queue, so
        // the records counted are there to take.
        let ready = self.injected.as_ref().map_or(0, |_| {
            self.shared.injections.accepted.load(Ordering::Acquire)
        });
        if self.injection_head.is_none() {
            self.injection_head = self.take_injection(ready);
        }
        while let Some(from) = self.next_feed(now) {
            let (record, producer) = match from {
                Some(at) => {
                    self.feeds[at].consumed += 1;
                    (self.feeds[at].records.pop(), self.feeds[at].kind)
                }
                None => (self.injection_head.take(), ProducerKind::Injection),
            };
            let Some(record) = record else {
                break;
            };
            self.hand_over(&record, producer, now, &mut report, visit);
            if from.is_none() {
                if let Some(injected) = &mut self.injected {
                    injected.note(&record);
                }
                self.injection_head = self.take_injection(ready);
            }
        }
        self.resynchronise(now, &mut report, visit);
        self.publish_raised();
        self.correct_injected();
        for feed in &mut self.feeds {
            if feed.consumed != feed.consumed_said {
                feed.consumed_said = feed.consumed;
                feed.counters
                    .consumed
                    .store(feed.consumed, Ordering::Relaxed);
            }
        }
        report
    }

    /// The next record of the injection queue, when the `ready` injections counted are more
    /// than the boundary drew: those it handed over or dropped (no head is held when it is
    /// called). Never a look at the queue otherwise. The queue has several writers, so the
    /// time of a record is raised, as it is taken, to that of the injected record taken before
    /// it, and counted; the queue is then ordered by time, as each ring is. One comparison.
    fn take_injection(&mut self, ready: u64) -> Option<InputRecord> {
        let injected = self.injected.as_mut()?;
        if injected.taken >= ready {
            return None;
        }
        let mut record = self.shared.injection.pop()?;
        if record.at_ns < injected.last_at {
            record.at_ns = injected.last_at;
            injected.raised += 1;
        }
        injected.last_at = record.at_ns;
        Some(record)
    }

    /// Publishes the times of the injection raised, at the end of a call that took an injected
    /// record, and only when the count moved: one relaxed store, as `consumed`.
    fn publish_raised(&mut self) {
        if let Some(injected) = &mut self.injected
            && injected.took
            && injected.raised != injected.raised_said
        {
            injected.raised_said = injected.raised;
            injected
                .counters
                .time_raised
                .store(injected.raised, Ordering::Relaxed);
        }
    }

    /// Puts the board of the injected devices back in the order of the queue, when a call
    /// took an injected record or a correction was put off: two writers of the same key may
    /// have written the board in the other order than their records. It reads the writers in
    /// flight, then the injections accepted; when none is in flight and every one accepted
    /// was taken, it writes each held button and each axis the records said where the board
    /// says otherwise; else it puts the correction off to the next call. An injection finished
    /// before the reads is never undone: its record taken, the board is what it said; not
    /// taken, the correction waits. Nothing when nothing was injected.
    fn correct_injected(&mut self) {
        let Self {
            injected: Some(injected),
            shared,
            held,
            ..
        } = self
        else {
            return;
        };
        if !injected.took && !injected.due {
            return;
        }
        injected.took = false;
        let in_flight = shared.injections.in_flight.load(Ordering::Acquire);
        let accepted = shared.injections.accepted.load(Ordering::Acquire);
        if in_flight != 0 || accepted != injected.taken {
            injected.due = true;
            return;
        }
        injected.due = false;
        let board = &shared.board;
        let words = board.held_words_per_slot();
        for (place, &slot) in injected.slots.iter().enumerate() {
            for word in 0..words {
                let said = held.get(slot * words + word).copied().unwrap_or(0);
                let now = board.held_bits(slot, word);
                if said != now {
                    board.correct_held(slot, word, said & !now, now & !said);
                }
            }
            for axis in 0..injected.axes {
                let Some(&said) = injected.said_axes.get(place * injected.axes + axis) else {
                    continue;
                };
                if board.injected_axis(slot, axis) != said {
                    board.store_injected_axis(slot, axis, said);
                }
            }
        }
    }

    /// The feed whose head comes first and is due: `Some(Some(at))` for a ring, `Some(None)`
    /// for the injection queue, `None` when nothing is due.
    fn next_feed(&self, now: Nanos) -> Option<Option<usize>> {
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

    /// Hands one record of `producer` over: drops it when its device left its slot, when it
    /// is a front that changes nothing the records said, or a repeat of a key they say
    /// released; confirms a detach. Run by the module, it tells an attach and a detach it
    /// hands over, and before a detach the attach of its device that a full ring lost, at
    /// `now`: nothing more for any other record.
    fn hand_over(
        &mut self,
        record: &InputRecord,
        producer: ProducerKind,
        now: Nanos,
        report: &mut DrainReport,
        visit: &mut dyn FnMut(&InputRecord),
    ) {
        let Some(device) = self.shared.devices.holder_of_compact(record.device) else {
            report.dropped += 1;
            return;
        };
        let slot = device.slot();
        if let Some(down) = record.pressed() {
            let passes = if record.flags.contains(RecordFlags::REPEAT) {
                self.held_by_records(slot, record.code)
            } else {
                self.note_front(slot, record.code, down)
            };
            if !passes {
                report.dropped += 1;
                return;
            }
        }
        match record.kind {
            InputKind::Detach => {
                self.clear_held(slot);
                self.tell_attach_lost(device, producer, now);
                if let Some(gone) = self.shared.devices.confirm_detached(record.device) {
                    report.detaches_confirmed += 1;
                    if let Some(teller) = &self.teller {
                        let at = Nanos(record.at_ns);
                        teller.removed.emit(device_words(gone, producer, at, false));
                    }
                }
            }
            InputKind::Attach => {
                if let Some(teller) = &self.teller {
                    let at = Nanos(record.at_ns);
                    teller.added.emit(device_words(device, producer, at, false));
                }
            }
            _ => {}
        }
        report.records += 1;
        visit(record);
    }

    /// The word of `held` and the bit of `code` on `slot`.
    #[inline]
    fn held_place(&self, slot: usize, code: u16) -> (usize, u64) {
        let words = self.shared.board.held_words_per_slot();
        (
            slot * words + usize::from(code) / BITS_PER_WORD,
            1_u64 << (usize::from(code) % BITS_PER_WORD),
        )
    }

    /// Whether the records said `code` of `slot` held.
    #[inline]
    fn held_by_records(&self, slot: usize, code: u16) -> bool {
        let (at, bit) = self.held_place(slot, code);
        self.held.get(at).is_some_and(|word| word & bit != 0)
    }

    /// Notes a front of `code` on `slot` as the records said it; whether it changed anything.
    fn note_front(&mut self, slot: usize, code: u16, down: bool) -> bool {
        let (at, bit) = self.held_place(slot, code);
        let Some(word) = self.held.get_mut(at) else {
            return false;
        };
        let before = *word & bit != 0;
        if down {
            *word |= bit;
        } else {
            *word &= !bit;
        }
        before != down
    }

    /// Takes the mark of an attach of `device`, of `producer`, that a full ring lost, and, run
    /// by the module, tells that attach at `now`, lost: one exchange.
    fn tell_attach_lost(&self, device: AttachedDevice, producer: ProducerKind, now: Nanos) {
        if self.shared.devices.take_attach_lost(device.slot())
            && let Some(teller) = &self.teller
        {
            teller.added.emit(device_words(device, producer, now, true));
        }
    }

    fn clear_held(&mut self, slot: usize) {
        let words = self.shared.board.held_words_per_slot();
        if let Some(held) = self.held.get_mut(slot * words..(slot + 1) * words) {
            held.fill(0);
        }
    }

    /// For each producer whose ring overflowed since the last call: the ends of its fingers
    /// that did not fit are given back; each of its devices gets a synthetic front for each
    /// button the board and the records disagree on; a device
    /// whose detach record was lost is confirmed, and a synthetic detach is handed over in
    /// place of its record. The board already holds the writes still in the ring: a front
    /// dated after `now` comes out up to a step early, at `now`, and its own record is then
    /// dropped as changing nothing. Run by the module, it tells, slot by slot, an attach a full
    /// ring lost before such a detach, and asks the service of the module once per call that
    /// saw an overflow.
    fn resynchronise(
        &mut self,
        now: Nanos,
        report: &mut DrainReport,
        visit: &mut dyn FnMut(&InputRecord),
    ) {
        let mut overflow_seen = false;
        for at in 0..self.feeds.len() {
            let kind = self.feeds[at].kind;
            let overflowed = self.feeds[at].counters.overflowed.load(Ordering::Acquire);
            if overflowed == self.feeds[at].overflow_seen {
                continue;
            }
            overflow_seen = true;
            self.feeds[at].overflow_seen = overflowed;
            self.feeds[at]
                .ends
                .give_back(&self.shared.devices, now, report, visit);
            for slot in 0..self.shared.devices.capacity() {
                let Some(view) = self.shared.devices.view_slot(slot) else {
                    continue;
                };
                if view.description.producer != kind {
                    continue;
                }
                self.tell_attach_lost(view.id, kind, now);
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
                    if let Some(teller) = &self.teller {
                        teller.removed.emit(device_words(view.id, kind, now, true));
                    }
                    let mut record =
                        InputRecord::new(InputKind::Detach, view.id.compact(), NO_WINDOW, 0, now);
                    record.flags = RecordFlags::SYNTHETIC.with(RecordFlags::OVERFLOW);
                    report.records += 1;
                    visit(&record);
                }
            }
        }
        if overflow_seen && let Some(teller) = &self.teller {
            teller.service.request();
        }
    }

    /// The synthetic fronts of one slot after an overflow.
    fn resynchronise_slot(
        &mut self,
        slot: usize,
        device: AttachedDevice,
        kind: DeviceKind,
        now: Nanos,
        report: &mut DrainReport,
        visit: &mut dyn FnMut(&InputRecord),
    ) {
        let front = front_kind(kind);
        let words = self.shared.board.held_words_per_slot();
        for word in 0..words {
            let first = word * BITS_PER_WORD;
            let said = self.held[slot * words + word];
            let board = self.shared.board.held_bits(slot, word);
            for bit in set_bits(said ^ board) {
                let Ok(code) = u16::try_from(first + bit) else {
                    continue;
                };
                let down = board & (1 << bit) != 0;
                self.held[slot * words + word] ^= 1 << bit;
                // The board keeps no window of a press: the synthetic front belongs to none.
                let mut record = InputRecord::front(front, device.compact(), NO_WINDOW, code, down);
                record.at_ns = now.0;
                record.flags = RecordFlags::SYNTHETIC.with(RecordFlags::OVERFLOW);
                report.resynchronised += 1;
                report.records += 1;
                visit(&record);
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

    use super::{
        EventTime, FocusRules, InputRings, InputShared, ProducerRing, Released, RingSizes,
        StampRules, Written,
    };
    use crate::board::{AxisSnapshot, BoardShape};
    use crate::devices::{AttachedDevice, DeviceKind, DeviceState, InputPath};
    use crate::inject::{InjectedEvent, InjectionPort};
    use crate::producer::ProducerKind;
    use crate::record::{
        InputKind, InputRecord, NO_WINDOW, RecordFlags, TEXT_PIECE_BYTES, TouchPhase,
    };
    use crate::settings::Background;
    use crate::test_support::Outcome;

    /// Rings of `records` records over a board of four slots.
    fn rings(records: usize, max_skew_ms: u32) -> Outcome<InputRings> {
        let sizes = RingSizes {
            records: NonZeroUsize::new(records).ok_or("no records")?,
            touch_points: NonZeroU16::new(2).ok_or("no places")?,
        };
        let shape = BoardShape {
            slots: NonZeroU16::new(4).ok_or("no slots")?,
            button_codes: NonZeroU16::new(256).ok_or("no codes")?,
            axes: NonZeroU16::new(8).ok_or("no axes")?,
        };
        let stamps = StampRules::new(true, max_skew_ms);
        let shared = InputShared::new(shape, stamps, focus(), sizes, 0);
        Ok(InputRings::new(Arc::new(shared), sizes))
    }

    /// The door of the injection over `rings`, with one injected device.
    fn open_injection(rings: &mut InputRings) -> Outcome<InjectionPort> {
        Ok(rings
            .open_injection(&[intern("agent")?])
            .ok_or("the injection opens once")?
            .map_err(|error| format!("{error:?}"))?)
    }

    /// The rules of the focus by default: release on a loss of focus, ignore the background.
    fn focus() -> FocusRules {
        FocusRules {
            release: true,
            background: Background::Ignore,
        }
    }

    fn at(ns: u64) -> EventTime {
        EventTime::received(Nanos(ns))
    }

    /// Every record a drain hands over.
    fn drained(rings: &mut InputRings, now: u64) -> Vec<InputRecord> {
        let mut seen = Vec::new();
        rings.drain(Nanos(now), &mut |record| seen.push(*record));
        seen
    }

    fn key(
        ring: &mut ProducerRing,
        device: AttachedDevice,
        code: u16,
        down: bool,
        ns: u64,
    ) -> Written {
        ring.front(device, 1, InputKind::Key, code, down, at(ns))
    }

    /// A device of `kind` attached by `ring`, for window 1.
    fn device(
        ring: &mut ProducerRing,
        kind: DeviceKind,
        path: InputPath,
    ) -> Outcome<AttachedDevice> {
        Ok(ring
            .attach(kind, path, intern("trial device")?, 1, at(1))
            .map_err(|refusal| format!("{refusal:?}"))?)
    }

    #[test]
    fn focus_loss_releases_every_held_button() -> Outcome {
        let mut rings = rings(16, 50)?;
        let mut window = rings.open_producer(ProducerKind::Window).ok_or("open")?;
        let mut pads = rings.open_producer(ProducerKind::Pads).ok_or("open")?;
        let keys = device(&mut window, DeviceKind::Keyboard, InputPath::WindowEvents)?;
        let mouse = device(&mut window, DeviceKind::Mouse, InputPath::WindowEvents)?;
        let pad = device(&mut pads, DeviceKind::Gamepad, InputPath::Gilrs)?;
        // Two keys, one past the first word of held bits, a button and an axis of the mouse;
        // a button of a pad, on another ring.
        key(&mut window, keys, 3, true, 2);
        key(&mut window, keys, 70, true, 2);
        window.front(mouse, 1, InputKind::Button, 1, true, at(2));
        window.axis(mouse, 1, 0, 0.5, at(2));
        pads.front(pad, NO_WINDOW, InputKind::Button, 4, true, at(2));
        drained(&mut rings, 2);
        assert!(!window.set_process_focus(false));
        let released = window.focus_lost(7, at(3));
        assert_eq!(
            released,
            Released {
                released: 3,
                overflowed: 0,
                accepts_presses: false
            }
        );
        assert!(!window.accepts_presses());
        let seen: Vec<(InputKind, u16, Option<bool>, u32, bool)> = drained(&mut rings, 3)
            .iter()
            .map(|record| {
                (
                    record.kind,
                    record.code,
                    record.pressed(),
                    record.window,
                    record.flags.contains(RecordFlags::SYNTHETIC),
                )
            })
            .collect();
        assert_eq!(
            seen,
            [
                (InputKind::Key, 3, Some(false), 7, true),
                (InputKind::Key, 70, Some(false), 7, true),
                (InputKind::Button, 1, Some(false), 7, true),
            ]
        );
        let board = rings.shared().board();
        assert!(!board.is_held(keys.slot(), 3) && !board.is_held(keys.slot(), 70));
        assert!(!board.is_held(mouse.slot(), 1));
        assert!(board.is_held(pad.slot(), 4));
        let mut axes = AxisSnapshot::new(board.shape().axes);
        board.read_axes(mouse.slot(), &mut axes, 0);
        assert_eq!(axes.values()[0], 0.0);
        assert!(window.set_process_focus(true));
        assert!(window.accepts_presses() && pads.accepts_presses());
        // `input.focus_loss.release` false: nothing is written, but whether presses are
        // written is still said; with `input.background = keep`, they are.
        let shared = InputShared::new(
            board.shape(),
            StampRules::new(true, 50),
            FocusRules {
                release: false,
                background: Background::Keep,
            },
            rings.sizes,
            0,
        );
        let mut rings = InputRings::new(Arc::new(shared), rings.sizes);
        let mut window = rings.open_producer(ProducerKind::Window).ok_or("open")?;
        let keys = device(&mut window, DeviceKind::Keyboard, InputPath::WindowEvents)?;
        key(&mut window, keys, 3, true, 2);
        drained(&mut rings, 2);
        assert!(window.set_process_focus(false));
        assert_eq!(
            window.focus_lost(7, at(3)),
            Released {
                released: 0,
                overflowed: 0,
                accepts_presses: true
            }
        );
        assert!(drained(&mut rings, 3).is_empty());
        assert!(rings.shared().board().is_held(keys.slot(), 3));
        // A full ring: the releases are counted, and the next boundary writes them.
        let mut rings = self::rings(4, 50)?;
        let mut window = rings.open_producer(ProducerKind::Window).ok_or("open")?;
        let keys = device(&mut window, DeviceKind::Keyboard, InputPath::WindowEvents)?;
        for code in 1..4 {
            key(&mut window, keys, code, true, 2);
        }
        window.set_process_focus(false);
        let released = window.focus_lost(7, at(3));
        assert_eq!((released.released, released.overflowed), (0, 3));
        let lost = RecordFlags::SYNTHETIC.with(RecordFlags::OVERFLOW);
        let rewritten: Vec<(u16, Option<bool>)> = drained(&mut rings, 3)
            .iter()
            .filter(|record| record.flags == lost)
            .map(|record| (record.code, record.pressed()))
            .collect();
        assert_eq!(
            rewritten,
            [(1, Some(false)), (2, Some(false)), (3, Some(false))]
        );
        assert!((1..4).all(|code| !rings.shared().board().is_held(keys.slot(), code)));
        assert!(drained(&mut rings, 4).is_empty());
        Ok(())
    }

    #[test]
    fn focus_bit_follows_the_windows_not_the_last_caller() -> Outcome {
        let mut rings = rings(16, 50)?;
        let mut window = rings.open_producer(ProducerKind::Window).ok_or("open")?;
        let mut pads = rings.open_producer(ProducerKind::Pads).ok_or("open")?;
        // The process starts with the focus.
        assert!(window.accepts_presses() && pads.accepts_presses());
        // Only the ring of the window writes the bit of the focus.
        assert!(pads.set_process_focus(false));
        assert!(pads.accepts_presses());
        // The focus falls, the pads see it; it comes back before their loss of focus runs:
        // that late call leaves the presses accepted.
        assert!(!window.set_process_focus(false));
        assert!(!pads.accepts_presses());
        assert!(window.set_process_focus(true));
        let late = pads.focus_lost(NO_WINDOW, at(2));
        assert!(late.accepts_presses);
        assert!(window.accepts_presses() && pads.accepts_presses());
        // A loss of focus of the window's own ring writes no word either.
        assert!(window.focus_lost(1, at(3)).accepts_presses);
        assert!(pads.accepts_presses());
        Ok(())
    }

    #[test]
    fn producer_time_never_goes_back() -> Outcome {
        let mut rings = rings(16, 50)?;
        let mut raw = rings.open_producer(ProducerKind::Raw).ok_or("open")?;
        let mouse = device(&mut raw, DeviceKind::Mouse, InputPath::RawInput)?;
        let ms = 1_000_000;
        let dated = |received: u64, system: u64| EventTime {
            received: Nanos(received * ms),
            system: Some(Nanos(system * ms)),
        };
        let step = [1.0, 0.0];
        // A time of the system later than its receipt: refused, the receipt's is taken.
        raw.motion(mouse, 1, InputKind::Relative, step, dated(100, 120));
        // Accepted, but earlier than the record before it: raised to its time.
        raw.motion(mouse, 1, InputKind::Relative, step, dated(101, 60));
        raw.motion(mouse, 1, InputKind::Relative, step, dated(102, 101));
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
            [(100 * ms, false), (100 * ms, false), (101 * ms, true)]
        );
        let status = rings.shared().producer_status(ProducerKind::Raw);
        assert_eq!((status.stamp_rejected, status.time_raised), (1, 1));
        Ok(())
    }

    #[test]
    fn text_cut_in_pieces_at_char_boundaries() -> Outcome {
        let mut rings = rings(4, 50)?;
        let mut ring = rings.open_producer(ProducerKind::Window).ok_or("open")?;
        let keys = device(&mut ring, DeviceKind::Keyboard, InputPath::WindowEvents)?;
        drained(&mut rings, 1);
        // 61 bytes: one byte, then characters of three; byte 35 falls inside a character.
        let text = format!("a{}", "€".repeat(20));
        assert_eq!(ring.text(keys, 1, &text, at(2)), Written::Pushed);
        let pieces = drained(&mut rings, 2);
        let read: Vec<(usize, bool, u64)> = pieces
            .iter()
            .map(|record| {
                (
                    record.text().map_or(0, str::len),
                    record.flags.contains(RecordFlags::TEXT_CONTINUES),
                    record.at_ns,
                )
            })
            .collect();
        assert_eq!(read, [(34, true, 2), (27, false, 2)]);
        assert!(read.iter().all(|(bytes, _, _)| *bytes <= TEXT_PIECE_BYTES));
        let joined: String = pieces.iter().filter_map(InputRecord::text).collect();
        assert_eq!(joined, text);
        // An empty text is no event: nothing written, and its time, refused, not counted.
        let later = EventTime {
            received: Nanos(3),
            system: Some(Nanos(4)),
        };
        assert_eq!(ring.text(keys, 1, "", later), Written::Pushed);
        let status = rings.shared().producer_status(ProducerKind::Window);
        assert_eq!(status.stamp_rejected, 0);
        // A keystroke is one record, the last of its text.
        assert_eq!(ring.text(keys, 1, "é", at(3)), Written::Pushed);
        let stroke = drained(&mut rings, 3);
        assert_eq!(stroke.len(), 1);
        assert_eq!(stroke[0].text(), Some("é"));
        assert!(!stroke[0].flags.contains(RecordFlags::TEXT_CONTINUES));
        // Three places taken, one free: a text of two pieces is counted whole, none written.
        for code in 0..3 {
            key(&mut ring, keys, code, true, 4);
        }
        assert_eq!(ring.text(keys, 1, &text, at(4)), Written::Overflowed);
        let status = rings.shared().producer_status(ProducerKind::Window);
        assert_eq!(status.overflowed, 1);
        assert!(
            drained(&mut rings, 4)
                .iter()
                .all(|record| record.kind != InputKind::Text)
        );
        Ok(())
    }

    #[test]
    fn touch_fingers_bounded_and_counted() -> Outcome {
        let mut rings = rings(8, 50)?;
        let mut ring = rings.open_producer(ProducerKind::Window).ok_or("open")?;
        let first = device(&mut ring, DeviceKind::Touch, InputPath::WindowEvents)?;
        let second = device(&mut ring, DeviceKind::Touch, InputPath::WindowEvents)?;
        drained(&mut rings, 1);
        let touch = |ring: &mut ProducerRing, device: AttachedDevice, finger: u64, phase, ns| {
            ring.touch(device, 1, finger, phase, [1.0, 2.0], None, at(ns))
        };
        let fingers = |records: &[InputRecord]| -> Vec<(u32, u16, Option<TouchPhase>, u32)> {
            records
                .iter()
                .filter(|record| record.kind == InputKind::Touch)
                .map(|record| {
                    let phase = record.touch_value().map(|(phase, _, _)| phase);
                    (record.device, record.code, phase, record.window)
                })
                .collect()
        };
        // Two places: a third finger is refused, counted.
        assert_eq!(
            touch(&mut ring, first, 1000, TouchPhase::Start, 2),
            Written::Pushed
        );
        assert_eq!(
            touch(&mut ring, second, 2000, TouchPhase::Start, 2),
            Written::Pushed
        );
        assert_eq!(
            touch(&mut ring, first, 3000, TouchPhase::Start, 2),
            Written::TouchPointsFull
        );
        assert_eq!(
            touch(&mut ring, first, 1000, TouchPhase::Move, 3),
            Written::Pushed
        );
        let (a, b) = (first.compact(), second.compact());
        assert_eq!(
            fingers(&drained(&mut rings, 3)),
            [
                (a, 0, Some(TouchPhase::Start), 1),
                (b, 1, Some(TouchPhase::Start), 1),
                (a, 0, Some(TouchPhase::Move), 1),
            ]
        );
        let status = rings.shared().producer_status(ProducerKind::Window);
        assert_eq!(status.touch_points_full, 1);
        // An end gives its place back.
        assert_eq!(
            touch(&mut ring, first, 1000, TouchPhase::End, 4),
            Written::Pushed
        );
        drained(&mut rings, 4);
        assert_eq!(
            touch(&mut ring, first, 3000, TouchPhase::Start, 5),
            Written::Pushed
        );
        // A detach cancels the fingers of the device that leaves, for no window.
        ring.detach(first, InputKind::Button, at(6));
        assert_eq!(
            fingers(&drained(&mut rings, 6)),
            [
                (a, 0, Some(TouchPhase::Start), 1),
                (a, 0, Some(TouchPhase::Cancel), NO_WINDOW),
            ]
        );
        assert_eq!(
            touch(&mut ring, second, 4000, TouchPhase::Start, 7),
            Written::Pushed
        );
        drained(&mut rings, 7);
        // A loss of focus cancels every finger of the ring, for the window that loses it.
        let released = ring.focus_lost(9, at(8));
        assert_eq!((released.released, released.overflowed), (2, 0));
        assert_eq!(
            fingers(&drained(&mut rings, 8)),
            [
                (b, 0, Some(TouchPhase::Cancel), 9),
                (b, 1, Some(TouchPhase::Cancel), 9),
            ]
        );
        assert_eq!(
            touch(&mut ring, second, 5000, TouchPhase::Start, 9),
            Written::Pushed
        );
        assert_eq!(
            touch(&mut ring, second, 6000, TouchPhase::Start, 9),
            Written::Pushed
        );
        Ok(())
    }

    #[test]
    fn finger_end_never_lost_on_full_ring() -> Outcome {
        let mut rings = rings(4, 50)?;
        let mut ring = rings.open_producer(ProducerKind::Window).ok_or("open")?;
        let screen = device(&mut ring, DeviceKind::Touch, InputPath::WindowEvents)?;
        drained(&mut rings, 1);
        let touch = |ring: &mut ProducerRing, finger: u64, phase| {
            ring.touch(screen, 1, finger, phase, [1.0, 2.0], None, at(2))
        };
        let fingers =
            |records: &[InputRecord]| -> Vec<(u16, Option<TouchPhase>, u32, RecordFlags)> {
                records
                    .iter()
                    .filter(|record| record.kind == InputKind::Touch)
                    .map(|record| {
                        let phase = record.touch_value().map(|(phase, _, _)| phase);
                        (record.code, phase, record.window, record.flags)
                    })
                    .collect()
            };
        // Two fingers down and two moves fill the ring: the end of the first does not fit.
        touch(&mut ring, 1, TouchPhase::Start);
        touch(&mut ring, 2, TouchPhase::Start);
        touch(&mut ring, 2, TouchPhase::Move);
        touch(&mut ring, 2, TouchPhase::Move);
        assert_eq!(touch(&mut ring, 1, TouchPhase::End), Written::Overflowed);
        // Its place is not given to a new finger before the boundary gives the end back.
        assert_eq!(
            touch(&mut ring, 3, TouchPhase::Start),
            Written::TouchPointsFull
        );
        // Nothing more is written: the next boundary gives the end back, after what it
        // handed over, for no window.
        let seen = fingers(&drained(&mut rings, 5));
        let lost = RecordFlags::SYNTHETIC.with(RecordFlags::OVERFLOW);
        assert_eq!(seen.len(), 5);
        assert_eq!(
            seen.last(),
            Some(&(0, Some(TouchPhase::Cancel), NO_WINDOW, lost))
        );
        // The place opens again.
        assert_eq!(touch(&mut ring, 3, TouchPhase::Start), Written::Pushed);
        let seen = fingers(&drained(&mut rings, 5));
        assert_eq!(seen, [(0, Some(TouchPhase::Start), 1, RecordFlags::NONE)]);
        Ok(())
    }

    /// Two pads attached by a ring of the pads, seen by the boundary.
    fn two_pads(
        rings: &mut InputRings,
        ring: &mut ProducerRing,
    ) -> Outcome<(AttachedDevice, AttachedDevice)> {
        let first = device(ring, DeviceKind::Gamepad, InputPath::Gilrs)?;
        let second = device(ring, DeviceKind::Gamepad, InputPath::Gilrs)?;
        drained(rings, 1);
        Ok((first, second))
    }

    #[test]
    fn unknown_finger_counted_apart() -> Outcome {
        let mut rings = rings(16, 50)?;
        let mut ring = rings.open_producer(ProducerKind::Window).ok_or("open")?;
        let screen = device(&mut ring, DeviceKind::Touch, InputPath::WindowEvents)?;
        let touch = |ring: &mut ProducerRing, finger: u64, phase| {
            ring.touch(screen, 1, finger, phase, [1.0, 2.0], None, at(2))
        };
        touch(&mut ring, 1, TouchPhase::Start);
        touch(&mut ring, 2, TouchPhase::Start);
        // A third start finds no place; its move and its end are of a finger unknown.
        assert_eq!(
            touch(&mut ring, 3, TouchPhase::Start),
            Written::TouchPointsFull
        );
        assert_eq!(
            touch(&mut ring, 3, TouchPhase::Move),
            Written::UnknownFinger
        );
        assert_eq!(touch(&mut ring, 3, TouchPhase::End), Written::UnknownFinger);
        // A loss of focus cancels the fingers down; what the system says of them after is
        // of fingers unknown, though places are free.
        ring.focus_lost(1, at(3));
        assert_eq!(
            touch(&mut ring, 1, TouchPhase::Move),
            Written::UnknownFinger
        );
        let status = rings.shared().producer_status(ProducerKind::Window);
        assert_eq!(
            (status.touch_points_full, status.touch_unknown_finger),
            (1, 3)
        );
        Ok(())
    }

    #[test]
    fn detach_is_confirmed_by_its_record() -> Outcome {
        let mut rings = rings(4, 50)?;
        let mut ring = rings.open_producer(ProducerKind::Pads).ok_or("open")?;
        let (first, second) = two_pads(&mut rings, &mut ring)?;
        // The detach record of the first waits in the ring, dated after the boundary; the ring
        // then overflows: the boundary does not confirm the detach before reading its record.
        assert_eq!(
            ring.detach(first, InputKind::Button, at(10)),
            Written::Pushed
        );
        for code in 0..4 {
            ring.front(second, NO_WINDOW, InputKind::Button, code, true, at(11));
        }
        drained(&mut rings, 5);
        let state = rings.shared().devices().view(first).map(|view| view.state);
        assert_eq!(state, Ok(DeviceState::Detached));
        let seen = drained(&mut rings, 20);
        assert!(rings.shared().devices().view(first).is_err());
        let detaches: Vec<RecordFlags> = seen
            .iter()
            .filter(|record| record.kind == InputKind::Detach)
            .map(|record| record.flags)
            .collect();
        assert_eq!(detaches, [RecordFlags::NONE]);
        Ok(())
    }

    #[test]
    fn lost_detach_is_given_back() -> Outcome {
        let mut rings = rings(4, 50)?;
        let mut ring = rings.open_producer(ProducerKind::Pads).ok_or("open")?;
        let (first, second) = two_pads(&mut rings, &mut ring)?;
        // The ring fills, then the detach record of the first does not fit: the boundary
        // confirms the detach in its place and hands over a synthetic detach.
        for code in 0..4 {
            ring.front(second, NO_WINDOW, InputKind::Button, code, true, at(2));
        }
        assert_eq!(
            ring.detach(first, InputKind::Button, at(3)),
            Written::Overflowed
        );
        // Detached: its producer writes nothing more for it.
        assert_eq!(
            ring.axis(first, NO_WINDOW, 0, 0.5, at(3)),
            Written::StaleDevice
        );
        let seen = drained(&mut rings, 30);
        let detaches: Vec<(u32, u64, RecordFlags)> = seen
            .iter()
            .filter(|record| record.kind == InputKind::Detach)
            .map(|record| (record.device, record.at_ns, record.flags))
            .collect();
        assert_eq!(
            detaches,
            [(
                first.compact(),
                30,
                RecordFlags::SYNTHETIC.with(RecordFlags::OVERFLOW)
            )]
        );
        assert!(rings.shared().devices().view(first).is_err());
        assert_eq!(rings.shared().devices().present(), 1);
        // The slot is free again, at its next generation.
        let again = device(&mut ring, DeviceKind::Gamepad, InputPath::Gilrs)?;
        assert_eq!(again.slot(), first.slot());
        Ok(())
    }

    #[test]
    fn ring_overflow_resyncs_held_buttons() -> Outcome {
        let mut rings = rings(4, 50)?;
        let mut ring = rings.open_producer(ProducerKind::Window).ok_or("open")?;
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
                (10, Some(false), NO_WINDOW),
                (20, Some(true), NO_WINDOW),
                (30, Some(true), NO_WINDOW)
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
    fn repeat_of_released_key_is_dropped() -> Outcome {
        let mut rings = rings(16, 50)?;
        let mut ring = rings.open_producer(ProducerKind::Raw).ok_or("open")?;
        let keys = device(&mut ring, DeviceKind::Keyboard, InputPath::RawInput)?;
        drained(&mut rings, 1);
        // Held: its repeat passes. Released: a repeat that comes after is dropped, counted.
        key(&mut ring, keys, 5, true, 2);
        ring.key_repeat(keys, 1, 5, at(3));
        key(&mut ring, keys, 5, false, 4);
        ring.key_repeat(keys, 1, 5, at(5));
        let mut seen = Vec::new();
        let report = rings.drain(Nanos(5), &mut |record| {
            seen.push((record.pressed(), record.flags.contains(RecordFlags::REPEAT)));
        });
        assert_eq!(
            seen,
            [
                (Some(true), false),
                (Some(true), true),
                (Some(false), false)
            ]
        );
        assert_eq!((report.records, report.dropped), (3, 1));
        Ok(())
    }

    #[test]
    fn stamp_rejected_on_skew() -> Outcome {
        let mut rings = rings(16, 5)?;
        let mut ring = rings.open_producer(ProducerKind::Raw).ok_or("open")?;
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
                focus(),
                rings.sizes,
                0,
            )),
            rings.sizes,
        );
        let mut ring = rings.open_producer(ProducerKind::Raw).ok_or("open")?;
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
        let mut window = rings.open_producer(ProducerKind::Window).ok_or("open")?;
        let mut raw = rings.open_producer(ProducerKind::Raw).ok_or("open")?;
        assert!(rings.open_producer(ProducerKind::Raw).is_none());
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
        let port = open_injection(&mut rings)?;
        raw.motion(mouse, 1, InputKind::Relative, [2.0, 0.0], at(5));
        key(&mut window, keys, 4, true, 3);
        window.text(keys, 1, "héllo", at(5));
        port.push(&InjectedEvent::bare(
            InputKind::Button,
            1,
            [1.0, 0.0],
            Nanos(4),
        ))
        .map_err(|error| format!("{error:?}"))?;
        port.push(&InjectedEvent::bare(
            InputKind::Button,
            2,
            [1.0, 0.0],
            Nanos(5),
        ))
        .map_err(|error| format!("{error:?}"))?;
        key(&mut window, keys, 4, false, 9);
        let mut order = Vec::new();
        let mut text = String::new();
        rings.drain(Nanos(6), &mut |record| {
            order.push((record.at_ns, record.kind));
            text.push_str(record.text().unwrap_or_default());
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
                (5, InputKind::Button),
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
        let mut ring = rings.open_producer(ProducerKind::Pads).ok_or("open")?;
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
        assert_eq!(ring.detach(pad, InputKind::Button, at(3)), Written::Pushed);
        // Detached, not yet confirmed: its producer writes nothing more for it.
        assert_eq!(
            ring.axis(pad, NO_WINDOW, 1, 0.5, at(4)),
            Written::StaleDevice
        );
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
        let status = rings.shared().producer_status(ProducerKind::Pads);
        assert_eq!((status.stale_device, status.unknown_code), (2, 2));
        assert_eq!(status.overflowed, 0);
        Ok(())
    }

    #[test]
    fn input_path_allocates_nothing() -> Outcome {
        let mut rings = rings(64, 50)?;
        let mut ring = rings.open_producer(ProducerKind::Window).ok_or("open")?;
        let keys = ring
            .attach(
                DeviceKind::Keyboard,
                InputPath::WindowEvents,
                intern("keys")?,
                1,
                at(1),
            )
            .map_err(|refusal| format!("{refusal:?}"))?;
        let port = open_injection(&mut rings)?;
        let mut pads = rings.open_producer(ProducerKind::Pads).ok_or("open")?;
        let pad_name = intern("pad")?;
        let long_text = "€".repeat(30);
        let mut seen = 0_u32;
        let mut written = Vec::with_capacity(32);
        let mut released = Vec::with_capacity(4);
        let mut lost_ends = Vec::with_capacity(4);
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
                    let start = TouchPhase::Start;
                    pads.touch(pad, NO_WINDOW, 1, start, [0.0; 2], None, at(now));
                    for code in 0..80 {
                        pads.front(pad, NO_WINDOW, InputKind::Button, code, true, at(now));
                    }
                    // The end of the finger does not fit: the boundary gives it back.
                    let end = TouchPhase::End;
                    lost_ends.push(pads.touch(pad, NO_WINDOW, 1, end, [0.0; 2], None, at(now)));
                    let report = rings.drain(Nanos(now), &mut |_| seen += 1);
                    resynchronised += report.resynchronised;
                    pads.detach(pad, InputKind::Button, at(now));
                }
                written.push(key(&mut ring, keys, 7, true, now));
                written.push(ring.motion(keys, 1, InputKind::Wheel, [0.0, 1.0], at(now)));
                written.push(ring.text(keys, 1, "a", at(now)));
                written.push(ring.text(keys, 1, &long_text, at(now)));
                written.push(key(&mut ring, keys, 7, false, now));
                // A finger down, a key held, then the focus lost: a cancel and a release.
                written.push(ring.touch(keys, 1, 9, TouchPhase::Start, [0.0; 2], None, at(now)));
                written.push(key(&mut ring, keys, 8, true, now));
                ring.set_process_focus(false);
                released.push(ring.focus_lost(1, at(now)));
                ring.set_process_focus(true);
                let motion = InjectedEvent {
                    window: 1,
                    ..InjectedEvent::bare(InputKind::Relative, 0, [1.0, 1.0], Nanos(now))
                };
                seen += u32::from(port.push(&motion).is_ok());
                // An injected key and an axis: the boundary compares the injected slots.
                let down = [f64::from(u8::from(round % 2 == 0)), 0.0];
                let key = InjectedEvent::bare(InputKind::Key, 3, down, Nanos(now));
                seen += u32::from(port.push(&key).is_ok());
                let axis = InjectedEvent::bare(InputKind::Axis, 1, down, Nanos(now));
                seen += u32::from(port.push(&axis).is_ok());
                let report = rings.drain(Nanos(now), &mut |_| seen += 1);
                seen += report.records;
            });
            assert_eq!(counted.count_total, 0, "round {round}");
        }
        assert!(written.iter().all(|written| *written == Written::Pushed));
        assert!(released.iter().all(|released| released.released == 2));
        assert!(seen > 0);
        assert!(resynchronised > 0);
        assert_eq!(lost_ends, [Written::Overflowed; 4]);
        // Every pad left and was freed: only the keyboard and the injected device are left.
        assert_eq!(rings.shared().devices().present(), 2);
        Ok(())
    }
}
