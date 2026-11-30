//! The injection by command (`input.event.simulate`): any thread that serves a command
//! writes here, so it takes the bounded queue of several writers, of the size of a ring,
//! read by the same boundary. An injected event takes exactly the path of a real one: the
//! same boundary, the same order, and the slot of its device advanced as a real device's,
//! by operations that admit several writers.

use core::sync::atomic::Ordering;
use std::sync::Arc;

use t3dd_base::{ErrorCode, HasErrorCode, Nanos};
use t3dd_collections::NameId;

use crate::codes;
use crate::devices::{DeviceDescription, DeviceKind, DeviceRefusal, InputDeviceId, InputPath};
use crate::producer::ProducerKind;
use crate::record::{InputKind, InputRecord, PAIR, RecordFlags};
use crate::ring::InputShared;

/// One event to inject.
#[derive(Clone, Copy, PartialEq, Debug)]
pub struct InjectedEvent {
    /// What it is: a key, a button, an axis, a relative motion or a wheel.
    pub kind: InputKind,
    /// The element: the key, the button or the axis; unread for a motion.
    pub code: u16,
    /// The value: for a key or a button, pressed when the first is not zero; for an axis,
    /// the first; for a motion, both displacements.
    pub value: [f64; PAIR],
    /// The compact window, `NO_WINDOW` for none.
    pub window: u32,
    /// Its instant: the acceptance of the command, or the one the call gives (the replay of
    /// a recorded sequence).
    pub at: Nanos,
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
    /// The element is past what a device slot holds, or the kind cannot be injected
    /// (`input.unknown_code`).
    UnknownCode,
    /// The table of the devices is full (`input.device_table_full`): detach a device, or raise
    /// `input.devices.max`.
    DeviceTableFull,
}

impl HasErrorCode for InputError {
    fn code(&self) -> ErrorCode {
        match self {
            Self::RingFull => codes::RING_FULL,
            Self::UnknownCode => codes::UNKNOWN_CODE,
            Self::DeviceTableFull => codes::DEVICE_TABLE_FULL,
        }
    }
}

/// The door of the injection: shared by every thread that serves a command. It holds the
/// injected device every event goes to.
pub struct InjectionPort {
    shared: Arc<InputShared>,
    device: InputDeviceId,
}

impl InjectionPort {
    /// Opens the door: attaches the injected device, named `name`. Off the frame.
    ///
    /// # Errors
    ///
    /// `InputError::DeviceTableFull` when no slot is free.
    pub fn open(shared: Arc<InputShared>, name: NameId) -> Result<Self, InputError> {
        let device = shared
            .attach_device(DeviceDescription {
                kind: DeviceKind::Injected,
                path: InputPath::Injection,
                producer: ProducerKind::Injection,
                name,
            })
            .map_err(|refusal| match refusal {
                DeviceRefusal::TableFull | DeviceRefusal::Stale => InputError::DeviceTableFull,
            })?;
        Ok(Self { shared, device })
    }

    /// The injected device.
    pub fn device(&self) -> InputDeviceId {
        self.device
    }

    /// Whether `event` can be injected: its kind, and its element within what a slot holds.
    ///
    /// # Errors
    ///
    /// `InputError::UnknownCode`.
    pub fn check(&self, event: &InjectedEvent) -> Result<(), InputError> {
        let board = &self.shared.board;
        let known = match event.kind {
            InputKind::Key | InputKind::Button => board.knows_button(event.code),
            InputKind::Axis => board.knows_axis(event.code),
            InputKind::Relative | InputKind::Wheel => true,
            InputKind::Touch | InputKind::Text | InputKind::Attach | InputKind::Detach => false,
        };
        if known {
            Ok(())
        } else {
            Err(InputError::UnknownCode)
        }
    }

    /// Writes `event` into the injection queue, then advances the slot of the injected
    /// device. Never waits, never allocates, takes no lock.
    ///
    /// # Errors
    ///
    /// `InputError::UnknownCode` (nothing written); `InputError::RingFull` (nothing written).
    pub fn push(&self, event: &InjectedEvent) -> Result<InjectionId, InputError> {
        self.check(event)?;
        let number = self.shared.injection_seq.fetch_add(1, Ordering::Relaxed);
        // The order in the queue, and the number an injected axis keeps: the low bits of the
        // number of the injection.
        let seq = low_word(number);
        let compact = self.device.compact();
        let mut record = match event.kind {
            InputKind::Key | InputKind::Button => InputRecord::front(
                event.kind,
                compact,
                event.window,
                event.code,
                pressed(event),
            ),
            InputKind::Axis => {
                InputRecord::axis(compact, event.window, event.code, axis_value(event))
            }
            _ => InputRecord::motion(event.kind, compact, event.window, event.value),
        };
        record.at_ns = event.at.0;
        record.flags = RecordFlags::INJECTED;
        record.seq = seq;
        self.shared
            .injection
            .push(record)
            .map_err(|_| InputError::RingFull)?;
        let slot = self.device.slot();
        let board = &self.shared.board;
        match event.kind {
            InputKind::Key | InputKind::Button => {
                board.set_held(slot, event.code, pressed(event));
            }
            InputKind::Axis => {
                board.inject_axis(slot, event.code, axis_value(event), seq);
            }
            _ => board.add_motion(slot, event.kind, event.value),
        }
        board.note_time(slot, event.at);
        Ok(InjectionId(number))
    }
}

/// Whether an injected key or button is pressed.
fn pressed(event: &InjectedEvent) -> bool {
    event.value[0] != 0.0
}

/// The value of an injected axis: the nearest `f32`.
fn axis_value(event: &InjectedEvent) -> f32 {
    // `as` between floats rounds to the nearest: the conversion named here.
    event.value[0] as f32
}

/// The low 32 bits of a number.
fn low_word(number: u64) -> u32 {
    u32::try_from(number & u64::from(u32::MAX)).unwrap_or(0)
}

#[cfg(test)]
mod tests {
    use core::num::{NonZeroU16, NonZeroUsize};
    use std::sync::Arc;

    use t3dd_base::Nanos;
    use t3dd_collections::intern;

    use super::{InjectedEvent, InjectionPort, InputError};
    use crate::board::BoardShape;
    use crate::record::{InputKind, NO_WINDOW};
    use crate::ring::{FocusRules, InputShared, RingSizes, StampRules};
    use crate::settings::Background;

    fn event(kind: InputKind, code: u16) -> InjectedEvent {
        InjectedEvent {
            kind,
            code,
            value: [1.0, 0.0],
            window: NO_WINDOW,
            at: Nanos(1),
        }
    }

    #[test]
    fn injection_refuses_without_writing() -> Result<(), Box<dyn std::error::Error>> {
        let sizes = RingSizes {
            records: NonZeroUsize::new(2).ok_or("records")?,
            touch_points: NonZeroU16::new(2).ok_or("places")?,
        };
        let shape = BoardShape {
            slots: NonZeroU16::new(2).ok_or("slots")?,
            button_codes: NonZeroU16::new(64).ok_or("codes")?,
            axes: NonZeroU16::new(4).ok_or("axes")?,
        };
        let focus = FocusRules {
            release: true,
            background: Background::Ignore,
        };
        let shared = Arc::new(InputShared::new(
            shape,
            StampRules::new(true, 50),
            focus,
            sizes,
        ));
        let port = InjectionPort::open(Arc::clone(&shared), intern("agent")?)
            .map_err(|error| format!("{error:?}"))?;
        let slot = port.device().slot();
        // A kind the injection does not carry, or an element past the slot: refused.
        for (kind, code) in [
            (InputKind::Touch, 0),
            (InputKind::Text, 0),
            (InputKind::Attach, 0),
            (InputKind::Detach, 0),
            (InputKind::Key, 64),
            (InputKind::Axis, 4),
        ] {
            assert_eq!(port.push(&event(kind, code)), Err(InputError::UnknownCode));
        }
        assert!(shared.injection.is_empty());
        // The queue full: refused, and the slot is not written.
        for code in 0..2 {
            port.push(&event(InputKind::Key, code))
                .map_err(|error| format!("{error:?}"))?;
        }
        assert_eq!(
            port.push(&event(InputKind::Key, 2)),
            Err(InputError::RingFull)
        );
        assert!(shared.board.is_held(slot, 1));
        assert!(!shared.board.is_held(slot, 2));
        Ok(())
    }
}
