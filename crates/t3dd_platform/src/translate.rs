//! The events of the system written into the ring of the window (`docs/design/presentation.md`
//! §3.9; amendment 8 points 1, 2, 26 and 44): on the main thread, each dated at its receipt, one
//! record of 64 bytes each, nothing allocated. The producer `Window` attaches three devices when
//! its loop starts — its keyboard, its mouse, its touch surface — and writes for them:
//!
//! - the keys the system writes itself when the focus changes (`is_synthetic`, under X11 and
//!   Windows) are never written (point 2): the loss of the focus follows one rule everywhere;
//! - no press, axis, motion, wheel, touch nor text is written while the process has not the focus,
//!   by a boolean of the main thread, which the bit of the focus gives back (point 26); a release
//!   always is;
//! - a kind of input served natively by another producer (the raw input, GameController) is not
//!   written by this one: one kind, one producer (§3.9).

use t3dd_base::Nanos;
use t3dd_collections::{NameId, intern};
use t3dd_input::{
    AttachedDevice, DeviceKind, EventTime, InputKind, InputPath, ProducerRing, TouchPhase,
};

use crate::backend::PAIR;

/// Fixed (format): the code of the first button of the mouse, the others after it by their
/// position; past the 232 usages of the page of the keyboard of HID (0 to 0xE7), which the keys
/// take, and within the 512 codes of a slot (`BUTTON_CODES`).
pub(crate) const MOUSE_BUTTON_FIRST_CODE: u16 = 0x100;

/// Fixed (format): the names of the three devices of the window, as `input.device.list` shows
/// them.
const KEYBOARD_NAME: &str = "window-keyboard";
const MOUSE_NAME: &str = "window-mouse";
const TOUCH_NAME: &str = "window-touch";

/// The devices of the producer `Window`, attached when the loop starts.
#[derive(Clone, Copy, Debug)]
struct Devices {
    keyboard: AttachedDevice,
    mouse: AttachedDevice,
    touch: AttachedDevice,
}

/// What the loop writes the events through: its devices, and whether presses are accepted.
pub(crate) struct Translator {
    devices: Option<Devices>,
    /// Whether presses are accepted now, as the bit of the focus last gave it back.
    accepts: bool,
}

/// A name of a device, interned: `None` when the table of the names refuses it, the device then
/// attached without a name.
fn name_of(text: &str) -> Option<NameId> {
    intern(text).ok()
}

impl Translator {
    /// Attaches the devices of the window on `ring`, at `now`, off any image: the names interned
    /// once. Without a ring (the module `input` gave none), nothing is written.
    pub(crate) fn attach(ring: Option<&mut ProducerRing>, now: Nanos) -> Self {
        let Some(ring) = ring else {
            return Self {
                devices: None,
                accepts: true,
            };
        };
        let time = EventTime::received(now);
        let mut attach = |kind, name: &str| {
            let name = name_of(name)?;
            ring.attach(
                kind,
                InputPath::WindowEvents,
                name,
                t3dd_input::NO_WINDOW,
                time,
            )
            .ok()
        };
        let devices = match (
            attach(DeviceKind::Keyboard, KEYBOARD_NAME),
            attach(DeviceKind::Mouse, MOUSE_NAME),
            attach(DeviceKind::Touch, TOUCH_NAME),
        ) {
            (Some(keyboard), Some(mouse), Some(touch)) => Some(Devices {
                keyboard,
                mouse,
                touch,
            }),
            _ => None,
        };
        Self {
            devices,
            accepts: ring.accepts_presses(),
        }
    }

    /// Notes the focus of the process as the table of the windows says it (amendment 8 point 44):
    /// the bit of the focus written by `set_process_focus`, the boolean it gives back kept; then,
    /// for a window that lost the focus (`lost`, its compact form), `focus_lost`, whose boolean is
    /// kept in turn.
    pub(crate) fn focus(
        &mut self,
        ring: Option<&mut ProducerRing>,
        any_focused: bool,
        lost: Option<u32>,
        at: Nanos,
    ) {
        let Some(ring) = ring else {
            return;
        };
        self.accepts = ring.set_process_focus(any_focused);
        if let Some(window) = lost {
            self.accepts = ring
                .focus_lost(window, EventTime::received(at))
                .accepts_presses;
        }
    }

    /// A key; a press written only while presses are accepted; a key the system wrote itself
    /// never.
    #[expect(
        clippy::too_many_arguments,
        reason = "a key is a ring, a window, a code, a front, a repeat, its origin and a time: each a field of its event"
    )]
    pub(crate) fn key(
        &mut self,
        ring: Option<&mut ProducerRing>,
        window: u32,
        code: u16,
        down: bool,
        repeat: bool,
        synthetic: bool,
        at: Nanos,
    ) {
        if synthetic {
            return;
        }
        let (Some(ring), Some(devices)) = (ring, self.devices) else {
            return;
        };
        if (down && !self.accepts) || ring.served_natively(InputKind::Key) {
            return;
        }
        let time = EventTime::received(at);
        if repeat && down {
            ring.key_repeat(devices.keyboard, window, code, time);
        } else {
            ring.front(devices.keyboard, window, InputKind::Key, code, down, time);
        }
    }

    /// A button of the mouse.
    pub(crate) fn mouse_button(
        &mut self,
        ring: Option<&mut ProducerRing>,
        window: u32,
        button: u8,
        down: bool,
        at: Nanos,
    ) {
        let (Some(ring), Some(devices)) = (ring, self.devices) else {
            return;
        };
        if (down && !self.accepts) || ring.served_natively(InputKind::Button) {
            return;
        }
        let code = MOUSE_BUTTON_FIRST_CODE + u16::from(button);
        ring.front(
            devices.mouse,
            window,
            InputKind::Button,
            code,
            down,
            EventTime::received(at),
        );
    }

    /// A raw motion of the mouse (`Relative`, for no window) or a wheel (for `window`).
    pub(crate) fn motion(
        &mut self,
        ring: Option<&mut ProducerRing>,
        window: u32,
        kind: InputKind,
        delta: [f64; PAIR],
        at: Nanos,
    ) {
        let (Some(ring), Some(devices)) = (ring, self.devices) else {
            return;
        };
        if !self.accepts || ring.served_natively(kind) {
            return;
        }
        ring.motion(devices.mouse, window, kind, delta, EventTime::received(at));
    }

    /// A text.
    pub(crate) fn text(
        &mut self,
        ring: Option<&mut ProducerRing>,
        window: u32,
        text: &str,
        at: Nanos,
    ) {
        let (Some(ring), Some(devices)) = (ring, self.devices) else {
            return;
        };
        if !self.accepts || ring.served_natively(InputKind::Text) {
            return;
        }
        ring.text(devices.keyboard, window, text, EventTime::received(at));
    }

    /// A finger; its start written only while presses are accepted, its end always.
    #[expect(
        clippy::too_many_arguments,
        reason = "a touch is a ring, a window, a finger, a phase, a position, a pressure and a time: each a field of its record"
    )]
    pub(crate) fn touch(
        &mut self,
        ring: Option<&mut ProducerRing>,
        window: u32,
        finger: u64,
        phase: TouchPhase,
        position: [f64; PAIR],
        pressure: Option<f32>,
        at: Nanos,
    ) {
        let (Some(ring), Some(devices)) = (ring, self.devices) else {
            return;
        };
        let ends = matches!(phase, TouchPhase::End | TouchPhase::Cancel);
        if (!ends && !self.accepts) || ring.served_natively(InputKind::Touch) {
            return;
        }
        ring.touch(
            devices.touch,
            window,
            finger,
            phase,
            position,
            pressure,
            EventTime::received(at),
        );
    }
}
