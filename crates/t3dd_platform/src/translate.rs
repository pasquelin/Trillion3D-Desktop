//! The events of the system written into the ring of the window (`docs/specs/P2-fenetre-carte-graphique-et-affichage/011-affichage-a-l-ecran-et-latence/020-presentation-suite-les-manettes-gilrs-est-le-chem.md`
//! §3.9; amendment 8 points 1, 2, 26 and 44): on the main thread, each dated at its receipt, one
//! record of 64 bytes each, nothing allocated. The producer `Window` attaches three devices when
//! its loop starts — its keyboard, its mouse, its touch surface —, each on its own: a device the
//! table refuses leaves the others written; it detaches them when the loop ends. It writes:
//!
//! - the keys the system writes itself when the focus changes (`is_synthetic`, under X11 and
//!   Windows) are never written (point 2): the loss of the focus follows one rule everywhere;
//! - no press, axis, motion, wheel, touch nor text is written while the process has not the focus,
//!   by a boolean of the main thread, which the bit of the focus gives back (point 26); a release
//!   always is;
//! - a kind of input served natively by another producer (the raw input, GameController) is not
//!   written by this one: one kind, one producer (§3.9);
//! - the characters of control a system puts in a text (a backspace, a return, an escape) are not
//!   text: the keys say them.

use t3dd_base::Nanos;
use t3dd_collections::intern;
use t3dd_input::{
    AttachedDevice, DeviceKind, EventTime, InputKind, InputPath, ProducerRing, TouchPhase,
};
use t3dd_math::PAIR_PARTS;

/// Fixed (format): the code of the first button of the mouse, the others after it by their
/// position; past the 232 usages of the page of the keyboard of HID (0 to 0xE7), which the keys
/// take, and within the 512 codes of a slot (`BUTTON_CODES`).
pub(crate) const MOUSE_BUTTON_FIRST_CODE: u16 = 0x100;

/// Fixed (format): the names of the three devices of the window, as `input.device.list` shows
/// them.
const KEYBOARD_NAME: &str = "window-keyboard";
const MOUSE_NAME: &str = "window-mouse";
const TOUCH_NAME: &str = "window-touch";

/// What the loop writes the events through: its devices, and whether presses are accepted.
pub(crate) struct Translator {
    keyboard: Option<AttachedDevice>,
    mouse: Option<AttachedDevice>,
    touch: Option<AttachedDevice>,
    /// Whether presses are accepted now, as the bit of the focus last gave it back.
    accepts: bool,
}

impl Translator {
    /// No device: nothing is written.
    pub(crate) const fn none() -> Self {
        Self {
            keyboard: None,
            mouse: None,
            touch: None,
            accepts: true,
        }
    }

    /// Attaches the devices of the window on `ring`, at `now`, off any image: the names interned
    /// once; a device the table refuses is not written, the others are. Without a ring (the
    /// module `input` gave none), nothing is written.
    pub(crate) fn attach(ring: Option<&mut ProducerRing>, now: Nanos) -> Self {
        let Some(ring) = ring else {
            return Self::none();
        };
        let time = EventTime::received(now);
        let mut attach = |kind, name: &str| {
            let name = intern(name).ok()?;
            ring.attach(
                kind,
                InputPath::WindowEvents,
                name,
                t3dd_input::NO_WINDOW,
                time,
            )
            .ok()
        };
        let keyboard = attach(DeviceKind::Keyboard, KEYBOARD_NAME);
        let mouse = attach(DeviceKind::Mouse, MOUSE_NAME);
        let touch = attach(DeviceKind::Touch, TOUCH_NAME);
        Self {
            keyboard,
            mouse,
            touch,
            accepts: ring.accepts_presses(),
        }
    }

    /// Detaches the devices attached, at `now`: the loop ends, or a next life of the module takes
    /// its place. Their held buttons released, their slots given back by the boundary.
    pub(crate) fn detach(&mut self, ring: Option<&mut ProducerRing>, now: Nanos) {
        let Some(ring) = ring else {
            return;
        };
        let time = EventTime::received(now);
        for (device, kind) in [
            (self.keyboard.take(), InputKind::Key),
            (self.mouse.take(), InputKind::Button),
            (self.touch.take(), InputKind::Button),
        ] {
            if let Some(device) = device {
                ring.detach(device, kind, time);
            }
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
            self.release(Some(ring), window, at);
        }
    }

    /// Releases what `window` holds, whose releases go elsewhere from now on: to another window, or to
    /// a menu of the system.
    pub(crate) fn release(&mut self, ring: Option<&mut ProducerRing>, window: u32, at: Nanos) {
        if let Some(ring) = ring {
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
        let (Some(ring), Some(keyboard)) = (ring, self.keyboard) else {
            return;
        };
        if (down && !self.accepts) || ring.served_natively(InputKind::Key) {
            return;
        }
        let time = EventTime::received(at);
        if repeat && down {
            ring.key_repeat(keyboard, window, code, time);
        } else {
            ring.front(keyboard, window, InputKind::Key, code, down, time);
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
        let (Some(ring), Some(mouse)) = (ring, self.mouse) else {
            return;
        };
        if (down && !self.accepts) || ring.served_natively(InputKind::Button) {
            return;
        }
        let code = MOUSE_BUTTON_FIRST_CODE + u16::from(button);
        ring.front(
            mouse,
            window,
            InputKind::Button,
            code,
            down,
            EventTime::received(at),
        );
    }

    /// A raw motion of the mouse (`Relative`, for no window) or a wheel in lines (for `window`).
    pub(crate) fn motion(
        &mut self,
        ring: Option<&mut ProducerRing>,
        window: u32,
        kind: InputKind,
        delta: [f64; PAIR_PARTS],
        at: Nanos,
    ) {
        let (Some(ring), Some(mouse)) = (ring, self.mouse) else {
            return;
        };
        if !self.accepts || ring.served_natively(kind) {
            return;
        }
        ring.motion(mouse, window, kind, delta, EventTime::received(at));
    }

    /// A text, its characters of control left out: each run of text between them written, at
    /// the same instant, nothing allocated.
    pub(crate) fn text(
        &mut self,
        ring: Option<&mut ProducerRing>,
        window: u32,
        text: &str,
        at: Nanos,
    ) {
        let (Some(ring), Some(keyboard)) = (ring, self.keyboard) else {
            return;
        };
        if !self.accepts || ring.served_natively(InputKind::Text) {
            return;
        }
        let time = EventTime::received(at);
        for run in text.split(char::is_control).filter(|run| !run.is_empty()) {
            ring.text(keyboard, window, run, time);
        }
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
        position: [f64; PAIR_PARTS],
        pressure: Option<f32>,
        at: Nanos,
    ) {
        let (Some(ring), Some(touch)) = (ring, self.touch) else {
            return;
        };
        let ends = matches!(phase, TouchPhase::End | TouchPhase::Cancel);
        if (!ends && !self.accepts) || ring.served_natively(InputKind::Touch) {
            return;
        }
        ring.touch(
            touch,
            window,
            finger,
            phase,
            position,
            pressure,
            EventTime::received(at),
        );
    }
}
