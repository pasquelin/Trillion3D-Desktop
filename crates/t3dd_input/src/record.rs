//! The record of one input event: 64 bytes, written by its producer into its ring, read by
//! the boundary of each step. Its shape is a format: the boundary, the glance of an image and
//! the record of a session read it the same way.

use t3dd_base::Nanos;

/// Fixed (format): the bytes of a record, one line of cache of most processors; the shape of
/// `InputRecord` is checked against it at compile time.
pub const RECORD_BYTES: usize = 64;

/// Fixed (format): the bytes of the payload of a record, what is left of `RECORD_BYTES` once
/// the time, the order, the device, the window, the kind, the flags, the code and the reserve
/// are written.
pub const PAYLOAD_BYTES: usize = 36;

/// Fixed (format): the codes of the buttons and the keys of a record, common to every kind of
/// device: an injected device plays every kind, so a key and a button of a mouse never share a
/// code. The physical keys of a full keyboard (the keyboard page of HID ends at 0xE7, its
/// eight modifiers included), the buttons of a mouse and of a gamepad named by position, and
/// the margin of adapted peripherals; 512 held bits are eight words, 64 bytes a slot. Not a
/// setting: a project could not lower it under the codes a real keyboard sends. A code at or
/// past it is refused and counted.
pub const BUTTON_CODES: u16 = 512;

/// Fixed (format): the codes of the absolute axes of a record: two sticks and two triggers,
/// the eight axes of a flight stick of HID, and a margin. An axis at or past it is refused and
/// counted.
pub const AXIS_CODES: u16 = 16;

/// Fixed (format): how far from rest an absolute axis lies on the board, on either side: −1 to
/// 1, the range of the common path (gilrs); the producers of the other paths bring their values
/// into it.
pub(crate) const AXIS_VALUE_MOST: f64 = 1.0;

/// Fixed (format): the bytes of text one record carries: the payload less the byte of their
/// count. A longer text is cut, at the bounds of its characters, into several records.
pub const TEXT_PIECE_BYTES: usize = PAYLOAD_BYTES - 1;

/// Fixed (format): the byte of the payload of a text that counts its bytes, after them.
const TEXT_LENGTH: usize = TEXT_PIECE_BYTES;

/// Fixed (format): the compact window of a device that belongs to no window (a gamepad).
pub const NO_WINDOW: u32 = 0;

/// Fixed (format): the two numbers of a motion (across, down), of a position, or of an
/// injected value.
pub const PAIR: usize = 2;

/// Fixed (math): the bytes of a number of 32 bits in the payload.
const WORD32_BYTES: usize = core::mem::size_of::<u32>();

/// Fixed (math): the bytes of a number of 64 bits in the payload.
const WORD64_BYTES: usize = core::mem::size_of::<u64>();

/// Fixed (format): what a record carries; its number is written in each record.
#[repr(u8)]
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug, Default)]
pub enum InputKind {
    /// A key of a keyboard, by its physical position: pressed or released.
    #[default]
    Key = 0,
    /// A button of a mouse or a gamepad: pressed or released.
    Button = 1,
    /// An absolute axis (a stick, a trigger): its value.
    Axis = 2,
    /// A relative motion (a mouse): two displacements in the unit of the device.
    Relative = 3,
    /// A wheel: two displacements in the unit of the device.
    Wheel = 4,
    /// A finger on a touch surface: its phase, its position and its pressure.
    Touch = 5,
    /// A piece of a text: at most `TEXT_PIECE_BYTES` bytes of UTF-8, cut at the bound of a
    /// character; the pieces of one text follow each other in the ring of their producer,
    /// each but the last flagged `TEXT_CONTINUES`.
    Text = 6,
    /// A device attached.
    Attach = 7,
    /// A device detached: the last record of its slot before the slot is freed.
    Detach = 8,
}

impl InputKind {
    /// Every kind, in the order of their numbers.
    pub(crate) const ALL: &[Self] = &[
        Self::Key,
        Self::Button,
        Self::Axis,
        Self::Relative,
        Self::Wheel,
        Self::Touch,
        Self::Text,
        Self::Attach,
        Self::Detach,
    ];

    /// Whether a record of this kind presses or releases an element.
    pub const fn is_front(self) -> bool {
        matches!(self, Self::Key | Self::Button)
    }
}

t3dd_base::define_flags! {
    /// A set of kinds of records, a bit per kind at its number: the kinds served natively,
    /// read by the other producer before it writes.
    #[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
    pub struct InputKinds(pub(crate) u32) of InputKind;
}

t3dd_base::define_flags! {
    /// What is known of a record, a word of bits. No flag: an event dated at its receipt,
    /// real, first of its kind.
    #[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
    pub struct RecordFlags(pub u8) {
        /// The time is the system's, brought to the engine's clock; otherwise the receipt's.
        SYSTEM_TIME,
        /// Written by the engine, not by a device: a release on a detach, a loss of focus or a
        /// resynchronisation after an overflow.
        SYNTHETIC,
        /// Written by an injection (`input.event.simulate`): kept up to the markers of latency.
        INJECTED,
        /// A key held down that the system repeats.
        REPEAT,
        /// Written by the resynchronisation that follows an overflow of a ring.
        OVERFLOW,
        /// A piece of a text that another piece follows: every piece of a text but its last. A
        /// reader that wants the whole text knows where it ends, even when a boundary cuts it.
        TEXT_CONTINUES,
    }
}

/// Fixed (format): the phase of a finger on a touch surface, a byte of the payload of a touch.
#[repr(u8)]
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
pub enum TouchPhase {
    /// The finger touched.
    Start = 0,
    /// The finger moved.
    Move = 1,
    /// The finger left.
    End = 2,
    /// The system took the finger back (a gesture of the system).
    Cancel = 3,
}

impl TouchPhase {
    /// The phase of its number.
    pub const fn from_number(number: u8) -> Option<Self> {
        match number {
            0 => Some(Self::Start),
            1 => Some(Self::Move),
            2 => Some(Self::End),
            3 => Some(Self::Cancel),
            _ => None,
        }
    }
}

/// One input event, 64 bytes, aligned on its size.
///
/// The payload, by kind (little-endian numbers):
/// - `Key`, `Button`: byte 0, 1 when pressed, 0 when released;
/// - `Axis`: an `f32` at byte 0;
/// - `Relative`, `Wheel`: two `f64`, at bytes 0 and 8;
/// - `Touch`: two `f64` (the position, in pixels of the window) at bytes 0 and 8, an `f32`
///   pressure at byte 16, byte 20 its phase, byte 21 1 when the pressure is given; the code
///   is the finger;
/// - `Text`: up to `TEXT_PIECE_BYTES` bytes of UTF-8 from byte 0, and their count at byte 35;
/// - `Attach`, `Detach`: nothing.
#[repr(C, align(64))]
#[derive(Clone, Copy, PartialEq, Debug)]
pub struct InputRecord {
    /// The instant of the event, on the engine's monotonic clock: the system's when the flag
    /// `SYSTEM_TIME` says so, its receipt's otherwise.
    pub at_ns: u64,
    /// The order of the record in its ring: two equal times are told apart by it.
    pub(crate) seq: u32,
    /// The device, in its compact form (`AttachedDevice::compact`): its slot and generation.
    pub device: u32,
    /// The window, in its compact form; `NO_WINDOW` for a device of no window.
    pub window: u32,
    /// What the payload carries.
    pub kind: InputKind,
    /// What is known of the event.
    pub flags: RecordFlags,
    /// The element of the device: the physical key, the button, the axis, the finger.
    pub code: u16,
    /// The value; its layout is said by the kind.
    pub payload: [u8; PAYLOAD_BYTES],
    /// Alignment; never read.
    _reserved: u32,
}

const _: () = assert!(
    core::mem::size_of::<InputRecord>() == RECORD_BYTES,
    "a record of input is 64 bytes: a format"
);

/// Fixed (format): the byte of the payload that says whether a touch carries its pressure.
const TOUCH_PRESSURE_GIVEN: usize = 21;
/// Fixed (format): the byte of the payload of the phase of a touch.
const TOUCH_PHASE: usize = 20;
/// Fixed (format): the byte of the payload of the pressure of a touch.
const TOUCH_PRESSURE: usize = 16;
/// Fixed (format): the byte of the payload of the second number of a pair.
const SECOND: usize = 8;

impl InputRecord {
    /// A record of `kind` for `device` and `window`, at `at`, without payload; its order is
    /// given by the ring it enters.
    pub(crate) fn new(kind: InputKind, device: u32, window: u32, code: u16, at: Nanos) -> Self {
        Self {
            at_ns: at.0,
            seq: 0,
            device,
            window,
            kind,
            flags: RecordFlags::NONE,
            code,
            payload: [0; PAYLOAD_BYTES],
            _reserved: 0,
        }
    }

    /// A key or a button, pressed or released.
    pub(crate) fn front(kind: InputKind, device: u32, window: u32, code: u16, down: bool) -> Self {
        let mut record = Self::new(kind, device, window, code, Nanos(0));
        record.payload[0] = u8::from(down);
        record
    }

    /// Whether a key or a button is pressed; `None` for another kind.
    pub fn pressed(&self) -> Option<bool> {
        self.kind.is_front().then_some(self.payload[0] != 0)
    }

    /// An absolute axis and its value.
    pub(crate) fn axis(device: u32, window: u32, code: u16, value: f32) -> Self {
        let mut record = Self::new(InputKind::Axis, device, window, code, Nanos(0));
        write_f32(&mut record.payload, 0, value);
        record
    }

    /// The value of an absolute axis; `None` for another kind.
    pub fn axis_value(&self) -> Option<f32> {
        (self.kind == InputKind::Axis).then(|| read_f32(&self.payload, 0))
    }

    /// A relative motion or a wheel: `kind` is one of the two.
    pub(crate) fn motion(kind: InputKind, device: u32, window: u32, delta: [f64; PAIR]) -> Self {
        let mut record = Self::new(kind, device, window, 0, Nanos(0));
        write_f64(&mut record.payload, 0, delta[0]);
        write_f64(&mut record.payload, SECOND, delta[1]);
        record
    }

    /// The two displacements of a relative motion or a wheel; `None` for another kind.
    pub fn motion_delta(&self) -> Option<[f64; PAIR]> {
        matches!(self.kind, InputKind::Relative | InputKind::Wheel)
            .then(|| [read_f64(&self.payload, 0), read_f64(&self.payload, SECOND)])
    }

    /// A finger of a touch surface: `finger` is its code.
    pub(crate) fn touch(
        device: u32,
        window: u32,
        finger: u16,
        phase: TouchPhase,
        position: [f64; PAIR],
        pressure: Option<f32>,
    ) -> Self {
        let mut record = Self::new(InputKind::Touch, device, window, finger, Nanos(0));
        write_f64(&mut record.payload, 0, position[0]);
        write_f64(&mut record.payload, SECOND, position[1]);
        write_f32(&mut record.payload, TOUCH_PRESSURE, pressure.unwrap_or(0.0));
        record.payload[TOUCH_PHASE] = phase as u8;
        record.payload[TOUCH_PRESSURE_GIVEN] = u8::from(pressure.is_some());
        record
    }

    /// The phase, the position and the pressure of a touch; `None` for another kind.
    pub fn touch_value(&self) -> Option<(TouchPhase, [f64; PAIR], Option<f32>)> {
        if self.kind != InputKind::Touch {
            return None;
        }
        let phase = TouchPhase::from_number(self.payload[TOUCH_PHASE])?;
        let position = [read_f64(&self.payload, 0), read_f64(&self.payload, SECOND)];
        let pressure = (self.payload[TOUCH_PRESSURE_GIVEN] != 0)
            .then(|| read_f32(&self.payload, TOUCH_PRESSURE));
        Some((phase, position, pressure))
    }

    /// A piece of a text: `piece` is at most `TEXT_PIECE_BYTES` bytes of UTF-8, cut at the
    /// bound of a character (`text_pieces`); `None` past it.
    pub(crate) fn text_piece(device: u32, window: u32, piece: &str) -> Option<Self> {
        let bytes = piece.as_bytes();
        let length = u8::try_from(bytes.len())
            .ok()
            .filter(|_| bytes.len() <= TEXT_PIECE_BYTES)?;
        let mut record = Self::new(InputKind::Text, device, window, 0, Nanos(0));
        record.payload[..bytes.len()].copy_from_slice(bytes);
        record.payload[TEXT_LENGTH] = length;
        Some(record)
    }

    /// The piece of text a text record carries, its bytes checked; `None` for another kind,
    /// or for bytes that are not a whole piece of UTF-8. A reader puts the pieces that follow
    /// each other end to end.
    pub fn text(&self) -> Option<&str> {
        if self.kind != InputKind::Text {
            return None;
        }
        let bytes = self.payload.get(..usize::from(self.payload[TEXT_LENGTH]))?;
        core::str::from_utf8(bytes).ok()
    }

    /// The instant of the record.
    pub fn at(&self) -> Nanos {
        Nanos(self.at_ns)
    }
}

/// The pieces of `text`, in order: each the longest run of at most `TEXT_PIECE_BYTES` bytes
/// that ends at the bound of a character. No piece is empty: a character takes four bytes at
/// most.
pub(crate) fn text_pieces(text: &str) -> impl Iterator<Item = &str> {
    let mut rest = text;
    core::iter::from_fn(move || {
        if rest.is_empty() {
            return None;
        }
        let (piece, after) = rest.split_at(rest.floor_char_boundary(TEXT_PIECE_BYTES));
        rest = after;
        Some(piece)
    })
}

fn write_f32(payload: &mut [u8; PAYLOAD_BYTES], at: usize, value: f32) {
    payload[at..at + WORD32_BYTES].copy_from_slice(&value.to_le_bytes());
}

fn read_f32(payload: &[u8; PAYLOAD_BYTES], at: usize) -> f32 {
    let mut bytes = [0; WORD32_BYTES];
    bytes.copy_from_slice(&payload[at..at + WORD32_BYTES]);
    f32::from_le_bytes(bytes)
}

fn write_f64(payload: &mut [u8; PAYLOAD_BYTES], at: usize, value: f64) {
    payload[at..at + WORD64_BYTES].copy_from_slice(&value.to_le_bytes());
}

fn read_f64(payload: &[u8; PAYLOAD_BYTES], at: usize) -> f64 {
    let mut bytes = [0; WORD64_BYTES];
    bytes.copy_from_slice(&payload[at..at + WORD64_BYTES]);
    f64::from_le_bytes(bytes)
}

#[cfg(test)]
mod tests {
    use super::{InputKind, InputRecord, RECORD_BYTES, RecordFlags, TouchPhase};

    /// `InputKind::ALL` lists every kind of record once, in order:
    /// the members of `InputKinds`.
    #[test]
    fn every_kind_of_record_is_listed() {
        t3dd_base::test_support::lists_every_variant(InputKind::Key, InputKind::ALL, |kind| {
            match kind {
                InputKind::Key => Some(InputKind::Button),
                InputKind::Button => Some(InputKind::Axis),
                InputKind::Axis => Some(InputKind::Relative),
                InputKind::Relative => Some(InputKind::Wheel),
                InputKind::Wheel => Some(InputKind::Touch),
                InputKind::Touch => Some(InputKind::Text),
                InputKind::Text => Some(InputKind::Attach),
                InputKind::Attach => Some(InputKind::Detach),
                InputKind::Detach => None,
            }
        });
    }

    #[test]
    fn a_record_is_one_line_of_64_bytes() {
        assert_eq!(core::mem::size_of::<InputRecord>(), RECORD_BYTES);
        assert_eq!(core::mem::align_of::<InputRecord>(), RECORD_BYTES);
    }

    #[test]
    fn each_payload_reads_back_what_was_written() {
        let key = InputRecord::front(InputKind::Key, 7, 1, 30, true);
        assert_eq!(key.pressed(), Some(true));
        assert_eq!(key.axis_value(), None);
        let axis = InputRecord::axis(7, 0, 2, -0.25);
        assert_eq!(axis.axis_value(), Some(-0.25));
        let wheel = InputRecord::motion(InputKind::Wheel, 7, 1, [0.5, -3.0]);
        assert_eq!(wheel.motion_delta(), Some([0.5, -3.0]));
        let touch = InputRecord::touch(7, 1, 3, TouchPhase::Move, [10.5, 20.0], Some(0.75));
        assert_eq!(
            touch.touch_value(),
            Some((TouchPhase::Move, [10.5, 20.0], Some(0.75)))
        );
        let bare = InputRecord::touch(7, 1, 3, TouchPhase::End, [1.0, 2.0], None);
        assert_eq!(
            bare.touch_value(),
            Some((TouchPhase::End, [1.0, 2.0], None))
        );
        let text = InputRecord::text_piece(7, 1, "héllo");
        assert_eq!(text.as_ref().and_then(InputRecord::text), Some("héllo"));
        assert_eq!(key.text(), None);
    }

    #[test]
    fn flags_combine() {
        let flags = RecordFlags::SYNTHETIC.with(RecordFlags::OVERFLOW);
        assert!(flags.contains(RecordFlags::OVERFLOW));
        assert!(!flags.contains(RecordFlags::INJECTED));
    }
}
