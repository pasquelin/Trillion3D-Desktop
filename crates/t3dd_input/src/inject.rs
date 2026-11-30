//! The injection by command (`input.event.simulate`): any thread that serves a command
//! writes here, so it takes the bounded queue of several writers, of the size of a ring,
//! read by the same boundary. An injected event takes exactly the path of a real one: the
//! same boundary, the same order, and the slot of its device advanced as a real device's,
//! by operations that admit several writers. The door holds the injected devices the module
//! opened (`input.inject.devices`); an event goes to one of them, never to a real device,
//! whose axes have one writer.

use core::sync::atomic::Ordering;
use std::sync::Arc;

use t3dd_base::{ErrorCode, HasErrorCode, Nanos};

use crate::codes;
use crate::devices::{DeviceKind, DeviceState, InputDeviceId};
use crate::record::{InputKind, InputRecord, PAIR, RecordFlags, TEXT_PIECE_BYTES, TouchPhase};
use crate::ring::InputShared;

/// One event to inject.
#[derive(Clone, Copy, PartialEq, Debug)]
pub struct InjectedEvent<'a> {
    /// What it is: a key, a button, an axis, a relative motion, a wheel, a touch or a text.
    pub kind: InputKind,
    /// The element: the key, the button, the axis, or the place of the finger; unread for a
    /// motion, a wheel and a text.
    pub code: u16,
    /// The value: for a key or a button, pressed when the first is not zero; for an axis,
    /// the first; for a motion, both displacements; for a touch, the position.
    pub value: [f64; PAIR],
    /// The injected device; the first of the door when absent.
    pub device: Option<InputDeviceId>,
    /// The compact window, `NO_WINDOW` for none.
    pub window: u32,
    /// Its instant: the acceptance of the command, or the one the call gives (the replay of
    /// a recorded sequence).
    pub at: Nanos,
    /// The phase of a touch.
    pub phase: Option<TouchPhase>,
    /// The pressure of a touch, from 0 to 1, when the call gives one.
    pub pressure: Option<f32>,
    /// The text of a text: at most `TEXT_PIECE_BYTES` bytes, a whole keystroke.
    pub text: Option<&'a str>,
}

#[cfg(test)]
impl InjectedEvent<'static> {
    /// An event of `kind` on `code` with `value` at `at`, to the first injected device, of no
    /// window, without the arguments of a touch or a text.
    pub(crate) const fn bare(kind: InputKind, code: u16, value: [f64; PAIR], at: Nanos) -> Self {
        Self {
            kind,
            code,
            value,
            device: None,
            window: crate::record::NO_WINDOW,
            at,
            phase: None,
            pressure: None,
            text: None,
        }
    }
}

/// The number of an injection: its order among every injection of the module.
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug, PartialOrd, Ord)]
pub struct InjectionId(pub u64);

/// Why an injection was refused.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum InputError {
    /// The injection queue is full (`input.ring_full`): retry after the next step, or inject
    /// fewer events per call.
    RingFull,
    /// The element is past what a device slot holds, or past the places of the fingers
    /// (`input.unknown_code`).
    UnknownCode,
    /// The device no longer exists, or is not an injected device (`input.unknown_device`).
    UnknownDevice,
    /// An attach or a detach: the injected devices are opened by the module
    /// (`input.kind_not_injectable`).
    KindNotInjectable,
    /// A touch without its phase, or a text without its text (`input.missing_argument`).
    MissingArgument,
    /// A text longer than one record carries (`input.text_too_long`): the command cuts it.
    TextTooLong,
    /// The table of the devices is full (`input.device_table_full`): detach a device, or raise
    /// `input.devices.max`.
    DeviceTableFull,
}

impl HasErrorCode for InputError {
    fn code(&self) -> ErrorCode {
        match self {
            Self::RingFull => codes::RING_FULL,
            Self::UnknownCode => codes::UNKNOWN_CODE,
            Self::UnknownDevice => codes::UNKNOWN_DEVICE,
            Self::KindNotInjectable => codes::KIND_NOT_INJECTABLE,
            Self::MissingArgument => codes::MISSING_ARGUMENT,
            Self::TextTooLong => codes::TEXT_TOO_LONG,
            Self::DeviceTableFull => codes::DEVICE_TABLE_FULL,
        }
    }
}

/// The door of the injection: shared by every thread that serves a command. It holds the
/// injected devices, opened with it (`InputRings::open_injection`).
pub struct InjectionPort {
    shared: Arc<InputShared>,
    devices: Box<[InputDeviceId]>,
}

/// One injection between its start and the end of its write on the board: the count of the
/// injections in flight goes down as it drops, whatever way the write ends.
struct InFlight<'a> {
    shared: &'a InputShared,
}

impl<'a> InFlight<'a> {
    /// The start of an injection.
    fn start(shared: &'a InputShared) -> Self {
        shared.injections.in_flight.fetch_add(1, Ordering::Release);
        Self { shared }
    }
}

impl Drop for InFlight<'_> {
    fn drop(&mut self) {
        self.shared
            .injections
            .in_flight
            .fetch_sub(1, Ordering::Release);
    }
}

impl InjectionPort {
    /// The door over `shared`, holding `devices`, attached already: one at least.
    pub(crate) fn new(shared: Arc<InputShared>, devices: Box<[InputDeviceId]>) -> Self {
        Self { shared, devices }
    }

    /// The injected devices, in the order they were opened: `injected-0` first.
    pub fn devices(&self) -> &[InputDeviceId] {
        &self.devices
    }

    /// The injected device `event` goes to: the one it names, checked by two reads (the word
    /// of its slot, its description), or the first.
    fn device_of(&self, event: &InjectedEvent<'_>) -> Result<InputDeviceId, InputError> {
        let Some(asked) = event.device else {
            return self
                .devices
                .first()
                .copied()
                .ok_or(InputError::UnknownDevice);
        };
        match self.shared.devices.view(asked) {
            Ok(view)
                if view.state == DeviceState::Attached
                    && view.description.kind == DeviceKind::Injected =>
            {
                Ok(asked)
            }
            _ => Err(InputError::UnknownDevice),
        }
    }

    /// Whether `event` can be injected: its device, its kind, its element and its arguments.
    ///
    /// # Errors
    ///
    /// `UnknownDevice`, `KindNotInjectable`, `MissingArgument`, `TextTooLong`, `UnknownCode`.
    pub fn check(&self, event: &InjectedEvent<'_>) -> Result<InputDeviceId, InputError> {
        let device = self.device_of(event)?;
        let board = &self.shared.board;
        let known = match event.kind {
            InputKind::Key | InputKind::Button => board.knows_button(event.code),
            InputKind::Axis => board.knows_axis(event.code),
            InputKind::Relative | InputKind::Wheel => true,
            InputKind::Touch => {
                if event.phase.is_none() {
                    return Err(InputError::MissingArgument);
                }
                event.code < self.shared.touch_points
            }
            InputKind::Text => match event.text {
                None => return Err(InputError::MissingArgument),
                Some(text) if text.len() > TEXT_PIECE_BYTES => {
                    return Err(InputError::TextTooLong);
                }
                Some(_) => true,
            },
            InputKind::Attach | InputKind::Detach => return Err(InputError::KindNotInjectable),
        };
        if known {
            Ok(device)
        } else {
            Err(InputError::UnknownCode)
        }
    }

    /// Writes `event` into the injection queue, then advances the slot of its injected
    /// device (a touch and a text advance none: the board keeps neither). One record per call:
    /// a text of at most `TEXT_PIECE_BYTES`, cut by the command. Between a count of the
    /// injections in flight up and down, it counts the injection accepted once its record is
    /// in the queue, before the slot: an injection refused writes nothing. Never waits, never
    /// allocates, takes no lock.
    ///
    /// # Errors
    ///
    /// As `check` (nothing written); `InputError::RingFull` (nothing written).
    pub fn push(&self, event: &InjectedEvent<'_>) -> Result<InjectionId, InputError> {
        self.push_then(event, || {})
    }

    /// `push`, calling `queued` once the record is in the queue and before the slot is
    /// written: where two writers of the same key may cross.
    pub(crate) fn push_then(
        &self,
        event: &InjectedEvent<'_>,
        queued: impl FnOnce(),
    ) -> Result<InjectionId, InputError> {
        let device = self.check(event)?;
        let counts = &self.shared.injections;
        let number = counts.seq.fetch_add(1, Ordering::Relaxed);
        // The order in the queue, and the number an injected axis keeps: the low bits of the
        // number of the injection.
        let seq = low_word(number);
        let Some(mut record) = record_of(event, device.compact()) else {
            return Err(InputError::TextTooLong);
        };
        record.at_ns = event.at.0;
        record.flags = RecordFlags::INJECTED;
        record.seq = seq;
        let flight = InFlight::start(&self.shared);
        self.shared
            .injection
            .push(record)
            .map_err(|_| InputError::RingFull)?;
        counts.accepted.fetch_add(1, Ordering::Release);
        queued();
        let slot = device.slot();
        let board = &self.shared.board;
        match event.kind {
            InputKind::Key | InputKind::Button => {
                board.set_held(slot, event.code, pressed(event));
            }
            InputKind::Axis => board.inject_axis(slot, event.code, axis_value(event), seq),
            InputKind::Relative | InputKind::Wheel => {
                board.add_motion(slot, event.kind, event.value);
            }
            InputKind::Touch | InputKind::Text | InputKind::Attach | InputKind::Detach => {}
        }
        if !matches!(event.kind, InputKind::Touch | InputKind::Text) {
            board.note_time(slot, event.at);
        }
        drop(flight);
        Ok(InjectionId(number))
    }
}

/// The record of `event`, checked, for the device of compact form `device`: `None` for a
/// text without its text or past what one record carries, which `check` refused already.
fn record_of(event: &InjectedEvent<'_>, device: u32) -> Option<InputRecord> {
    let window = event.window;
    match event.kind {
        InputKind::Key | InputKind::Button => Some(InputRecord::front(
            event.kind,
            device,
            window,
            event.code,
            pressed(event),
        )),
        InputKind::Axis => Some(InputRecord::axis(
            device,
            window,
            event.code,
            axis_value(event),
        )),
        InputKind::Touch => Some(InputRecord::touch(
            device,
            window,
            event.code,
            event.phase?,
            event.value,
            event.pressure,
        )),
        InputKind::Text => InputRecord::text_piece(device, window, event.text?),
        InputKind::Relative | InputKind::Wheel | InputKind::Attach | InputKind::Detach => {
            Some(InputRecord::motion(event.kind, device, window, event.value))
        }
    }
}

/// Whether an injected key or button is pressed.
fn pressed(event: &InjectedEvent<'_>) -> bool {
    event.value[0] != 0.0
}

/// The value of an injected axis: the nearest `f32`.
fn axis_value(event: &InjectedEvent<'_>) -> f32 {
    // `as` between floats rounds to the nearest: the conversion named here.
    event.value[0] as f32
}

/// The low 32 bits of a number.
fn low_word(number: u64) -> u32 {
    u32::try_from(number & u64::from(u32::MAX)).unwrap_or(0)
}

#[cfg(test)]
mod tests;
