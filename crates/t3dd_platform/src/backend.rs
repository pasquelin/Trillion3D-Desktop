//! The contract a realisation of the loop fills (`docs/specs/P2-fenetre-carte-graphique-et-affichage/011-affichage-a-l-ecran-et-latence/023-presentation-la-latence-mesuree-marqueurs-er.md` §3.20, §4): winit
//! here, the kit of a console elsewhere. Cold calls only: the loop is made once, on the main
//! thread, and runs until the engine stops; the shared code (the table of the windows, the rings,
//! the requests, the turns asked) is never written again by a realisation.
//!
//! **The order of a passage** (16.17 (n) (3)), which every realisation keeps: at the end of each
//! passage of its loop, after its events, it calls `PumpHost::take_requests` — which applies the
//! requests and marks the windows whose turn is due, their time taken off, then lets the lines
//! registered by other modules ask their next turn — and only then reads `next_turn_due`, compares
//! it with the time it last posed, and changes how it waits when they differ: until the next event
//! of the system, or until that time, the sooner of the two. A time read before `take_requests`
//! would keep a time already served, and make one turn too many.

use core::fmt;

use t3dd_base::{EngineError, Nanos};
use t3dd_input::TouchPhase;
use t3dd_math::PAIR_PARTS;

use crate::client::{WindowChange, WindowClient, WindowPlace, WindowSpec};
use crate::cursor::CursorIcon;
use crate::display::{DisplayKey, DisplaySource};
use crate::drawn_buttons::WindowEdge;
use crate::event_line::WindowFrame;
use crate::header::{HeaderMoment, HeaderWindow};
use crate::keepalive::WindowKeepAlive;
use crate::keys::{KeyModifiers, KeySigns, LogicalKey};

/// What identifies a window of the system for its realisation, as it gives it at its creation:
/// the shared code never reads into it.
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
pub struct NativeWindowId(pub u64);

/// An event of the system, as a realisation hands it to the shared code, on the main thread,
/// dated at its receipt (`PumpHost::on_event`). Its size is fixed; a text is borrowed for the
/// length of the call.
#[derive(Clone, Copy, PartialEq, Debug)]
pub enum PlatformEvent<'a> {
    /// A key, by its physical position (`code`, its usage on the page of the keyboard of HID) and
    /// by what it means under the layout of the keyboard (`logical`): pressed or released, repeated
    /// by the system, or written by the system itself when a window took or lost the focus
    /// (`synthetic`), which the loop never writes. While a method of input composes, the system
    /// keeps the presses it takes (macOS), whose releases may still come.
    Key {
        /// The window that has the keyboard.
        window: NativeWindowId,
        /// The physical position of the key (`KeyPlace::of_usage` names it); none for a key without
        /// a usage there, which the rings of the input never take.
        code: Option<u16>,
        /// What it means under the layout of the keyboard, borrowed for the call.
        logical: LogicalKey<'a>,
        /// Pressed, or released.
        down: bool,
        /// A press the system repeats while the key is held.
        repeat: bool,
        /// Written by the system for a key held when the focus changed, not by the player.
        synthetic: bool,
    },
    /// The keys held that change the others are now `held`: before the key they come with, and none
    /// as the window loses the focus.
    Modifiers {
        /// The window that has the keyboard.
        window: NativeWindowId,
        /// Those held.
        held: KeyModifiers,
    },
    /// What the keys type under the layout of the keyboard: said as the loop starts where the system
    /// says it (macOS), and as the person chooses another layout; elsewhere, learned as a key is
    /// pressed, before that key.
    KeySigns {
        /// The sign of each key, borrowed for the call.
        signs: &'a KeySigns,
    },
    /// The text a method of input composes, not written yet: shown at the caret, in place of the one
    /// before; empty, nothing is composed any more. What it commits comes by `Text`. Only for a
    /// window whose method of input is open (`WindowSpec::ime`), without which a dead key composes
    /// nothing under macOS.
    Composition {
        /// The window that has the keyboard.
        window: NativeWindowId,
        /// The text, borrowed for the call.
        text: &'a str,
        /// The start and the end of the caret in it, in bytes; none when it is not to be shown.
        cursor: Option<[usize; PAIR_PARTS]>,
    },
    /// The pointer is at `position_px`: where an interface looks for what is under it, never what a
    /// game turns its view by (`Motion`). While a button is held, it goes on past the edges of the
    /// window, below zero comprised. Never told while the cursor is locked.
    PointerMoved {
        /// The window under the pointer, or the one a button was pressed in while it is held.
        window: NativeWindowId,
        /// Its position from the top left corner of the inner area, in pixels of the window
        /// (its scale already in it), as the sizes are.
        position_px: [f64; PAIR_PARTS],
    },
    /// The pointer left the window.
    PointerLeft {
        /// The window.
        window: NativeWindowId,
    },
    /// The system asks what the window shows again: it uncovered it, or resizes it.
    RedrawRequested {
        /// The window.
        window: NativeWindowId,
    },
    /// The system went to its dark appearance, or to its light one.
    AppearanceChanged {
        /// The window.
        window: NativeWindowId,
        /// Whether it is dark now.
        dark: bool,
    },
    /// A button of the mouse (0 the first, by position), pressed or released.
    MouseButton {
        /// The window under the pointer.
        window: NativeWindowId,
        /// The button, by its position.
        button: u8,
        /// Pressed, or released.
        down: bool,
    },
    /// The raw motion of the mouse, in the unit of the device, without acceleration.
    Motion {
        /// The two displacements.
        delta: [f64; PAIR_PARTS],
    },
    /// The wheel: two displacements, in the unit the system gives; the shared code writes them in
    /// lines (`window.scroll.pixels_per_line`).
    Wheel {
        /// The window under the pointer.
        window: NativeWindowId,
        /// The two displacements.
        delta: [f64; PAIR_PARTS],
        /// Their unit.
        unit: WheelUnit,
    },
    /// A text the system wrote for the keys pressed, or its method of input committed.
    Text {
        /// The window that has the keyboard.
        window: NativeWindowId,
        /// The text, borrowed for the call.
        text: &'a str,
    },
    /// A finger on a touch surface.
    Touch {
        /// The window touched.
        window: NativeWindowId,
        /// The system's identifier of the finger.
        finger: u64,
        /// Its phase.
        phase: TouchPhase,
        /// Its position in the window, in pixels.
        position: [f64; PAIR_PARTS],
        /// Its pressure, from 0 to 1, when the device gives one.
        pressure: Option<f32>,
    },
    /// A window took or lost the focus.
    Focus {
        /// The window.
        window: NativeWindowId,
        /// Whether it has the focus now.
        focused: bool,
        /// Whether it is minimised, where the system says it. A window that has the focus is not,
        /// unless the system says it is.
        minimized: Option<bool>,
    },
    /// The size of the inner area of a window changed.
    Resized {
        /// The window.
        window: NativeWindowId,
        /// The size, in pixels.
        size_px: [u32; PAIR_PARTS],
        /// Whether it is minimised, where the system says it; `None` elsewhere, where a size of
        /// nothing says it.
        minimized: Option<bool>,
        /// Whether it is maximised, where the system says it with the size; `None` elsewhere, where the
        /// last state told or asked stays.
        maximized: Option<bool>,
    },
    /// The manager of the windows maximised a window, or gave it back, where the system says it apart
    /// from the size (X11), or keeps the size (macOS, one dragged off its place).
    Maximized {
        /// The window.
        window: NativeWindowId,
        /// Whether it is maximised now.
        maximized: bool,
    },
    /// A window out of sight was minimised or given back, where nothing else told it: one already
    /// covered (macOS), or one its manager minimised (X11).
    Minimized {
        /// The window.
        window: NativeWindowId,
        /// Whether it is minimised now.
        minimized: bool,
    },
    /// The scale of a window changed (it moved to another display, or the display's changed).
    ScaleChanged {
        /// The window.
        window: NativeWindowId,
        /// The scale.
        scale: f64,
    },
    /// A window moved.
    Moved {
        /// The window.
        window: NativeWindowId,
        /// The position of its outer frame, in pixels.
        position_px: [i32; PAIR_PARTS],
    },
    /// A window was hidden from sight, or came back.
    Occluded {
        /// The window.
        window: NativeWindowId,
        /// Whether it is hidden now.
        occluded: bool,
        /// Whether it is minimised, where the system says it.
        minimized: Option<bool>,
    },
    /// The player asked to close a window.
    CloseRequested {
        /// The window.
        window: NativeWindowId,
    },
    /// The person dropped a file or a folder on a window, one event for each: for an interface, which
    /// reads what it is; no record of the input says it. Told under macOS, Windows and X11; Wayland
    /// does not say it yet.
    FileDropped {
        /// The window under the pointer.
        window: NativeWindowId,
        /// Its path, borrowed for the call.
        path: &'a std::path::Path,
    },
    /// The system takes the native surfaces back (Android in the background).
    Suspended,
    /// The system gives the native surfaces back.
    Resumed,
}

impl PlatformEvent<'_> {
    /// The window it is of; none for the raw motion of the mouse and for what is of every window.
    pub const fn window(&self) -> Option<NativeWindowId> {
        match *self {
            Self::Key { window, .. }
            | Self::Modifiers { window, .. }
            | Self::Composition { window, .. }
            | Self::PointerMoved { window, .. }
            | Self::PointerLeft { window }
            | Self::RedrawRequested { window }
            | Self::AppearanceChanged { window, .. }
            | Self::MouseButton { window, .. }
            | Self::Wheel { window, .. }
            | Self::Text { window, .. }
            | Self::Touch { window, .. }
            | Self::Focus { window, .. }
            | Self::Resized { window, .. }
            | Self::Maximized { window, .. }
            | Self::Minimized { window, .. }
            | Self::ScaleChanged { window, .. }
            | Self::Moved { window, .. }
            | Self::Occluded { window, .. }
            | Self::CloseRequested { window }
            | Self::FileDropped { window, .. } => Some(window),
            Self::Motion { .. } | Self::KeySigns { .. } | Self::Suspended | Self::Resumed => None,
        }
    }

    /// Whether a button of the mouse or a finger goes down.
    pub const fn presses(&self) -> bool {
        matches!(
            self,
            Self::MouseButton { down: true, .. }
                | Self::Touch {
                    phase: TouchPhase::Start,
                    ..
                }
        )
    }
}

/// The unit of a displacement of the wheel, as the system gives it.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum WheelUnit {
    /// Lines of text: a wheel of notches.
    Lines,
    /// Pixels: a touchpad, a precise wheel.
    Pixels,
}

/// What the system gave a window it created: its size, its position and its scale, as they are,
/// never as they were asked.
#[derive(Clone, Copy, PartialEq, Debug)]
pub struct NativeCreated {
    /// The window of the system.
    pub id: NativeWindowId,
    /// The size of its inner area, in pixels.
    pub size_px: [u32; PAIR_PARTS],
    /// The position of its outer frame, in pixels.
    pub position_px: [i32; PAIR_PARTS],
    /// Its scale.
    pub scale: f64,
    /// Whether it is minimised, where the system says it.
    pub minimized: Option<bool>,
    /// Whether who gives it alone closes it, though its request did not say it
    /// (`WindowPlacement::own_close`): false of a window of the system.
    pub own_close: bool,
}

/// What wakes the loop from any thread, once per batch of requests: the proxy of winit, the call
/// of a kit. Never blocks; never allocates once made.
pub trait LoopWaker: Send + Sync {
    /// Wakes the loop: its next passage calls `PumpHost::take_requests`.
    fn wake(&self);
}

/// The contract of a realisation of the loop of the system (§3.20).
pub trait WindowBackend {
    /// What wakes its loop, made before `run`, on the main thread: the requests and the request
    /// to leave use it.
    fn waker(&self) -> std::sync::Arc<dyn LoopWaker>;

    /// Whether its system puts a menu or a tooltip over another window, where it is asked. Where it
    /// does not (Wayland, whose windows are placed by the compositor alone, and the telephones),
    /// the interface draws them inside the window (`window.child_unavailable`).
    fn floats_children(&self) -> bool;

    /// Whether its system hides a window that a request hides. Where it does not (Wayland), the
    /// window stays on the screen, is said shown, and goes on drawing.
    fn hides_windows(&self) -> bool {
        true
    }

    /// Whether its system takes the button that closes away from a person the project refuses it to
    /// (`window.allow_close`). Where the library of windows does not (Linux), the button stays, and the
    /// loop does nothing of what it asks.
    fn takes_close_away(&self) -> bool {
        true
    }

    /// Runs the loop of the system on the main thread, until `host` asks it to leave
    /// (`PumpHost::leave_asked`, read after each `take_requests`), or the system ends it. At the
    /// end of each passage, `take_requests` first, then `next_turn_due` (the order of a passage,
    /// above). Never returns on iOS, where winit's loop does not: there the callback of exit of
    /// the system calls `PumpHost::exiting`. What the loop did is counted by the shared code.
    ///
    /// # Errors
    ///
    /// What made the loop leave on a fault (`window.loop_failed`).
    fn run(self: Box<Self>, host: &mut dyn PumpHost) -> Result<(), WindowError>;
}

/// What the shared code gives the realisation, on the main thread (§4; 16.17 (n) (3)).
pub trait PumpHost {
    /// An event of the system, received at `received` on the clock of the engine: dated, written
    /// into its ring, or applied to the table of the windows.
    fn on_event(&mut self, event: &PlatformEvent<'_>, received: Nanos);

    /// Applies the requests of the other threads (create, change, destroy, read the displays
    /// again) through `out`; then marks the windows whose asked turn is due, their time taken off,
    /// and lets the lines registered ask their next turn.
    fn take_requests(&mut self, out: &mut dyn NativeWindows);

    /// The moment `moment` of the window `window` for the header the interface draws in it, if it
    /// does.
    fn header_moment(
        &mut self,
        out: &mut dyn NativeWindows,
        window: NativeWindowId,
        moment: HeaderMoment,
    );

    /// The pointer of the window `window` is at `at_px` (pixels from its top-left corner), or left
    /// it.
    fn header_pointer(
        &mut self,
        out: &mut dyn NativeWindows,
        window: NativeWindowId,
        at_px: Option<[f64; PAIR_PARTS]>,
    );

    /// The main button went down in the window `window`: whether its header took the press, which
    /// then goes to no one else. Called while the press is being received: a drag starts from it.
    fn header_pressed(&mut self, out: &mut dyn NativeWindows, window: NativeWindowId) -> bool;

    /// The main button came up in the window `window`, whose header took its press: what that header
    /// asks then is done.
    fn header_released(&mut self, out: &mut dyn NativeWindows, window: NativeWindowId);

    /// The second button went down in the window `window`, or came up: whether its header took it, and
    /// it then goes to no one else.
    fn header_second(
        &mut self,
        out: &mut dyn NativeWindows,
        window: NativeWindowId,
        down: bool,
    ) -> bool;

    /// As [`Self::header_second`], of the middle button.
    fn header_middle(
        &mut self,
        _out: &mut dyn NativeWindows,
        _window: NativeWindowId,
        _down: bool,
    ) -> bool {
        false
    }

    /// The finger or the pen `finger` touched the window `window`, moved over it or left it, at `at_px`:
    /// whether its header took the touch, which then goes to no one else until it ends.
    fn header_touch(
        &mut self,
        _out: &mut dyn NativeWindows,
        _window: NativeWindowId,
        _finger: u64,
        _phase: TouchPhase,
        _at_px: [f64; PAIR_PARTS],
    ) -> bool {
        false
    }

    /// The system notified a change of the displays (§3.8 point 1: a display plugged or
    /// unplugged, a mode, a cadence, a range): they are read again at the next `take_requests`.
    fn displays_notified(&mut self);

    /// The nearest time a turn of the loop is asked at, on the clock of the engine: `None` when no
    /// turn is asked, the loop then waits for the next event. One read of a field.
    fn next_turn_due(&self) -> Option<Nanos>;

    /// The clock of the engine, read now: what converts a turn asked into the instant of the
    /// system the realisation waits until.
    fn now(&self) -> Nanos;

    /// Whether the loop is asked to leave: read after each `take_requests`.
    fn leave_asked(&self) -> bool;

    /// What asks windows of the module it is the host of, for a realisation that makes windows of
    /// its own and lends them to it; none for a host that serves no module.
    fn client(&self) -> Option<WindowClient> {
        None
    }

    /// The callback of exit of a loop that never returns (iOS): every window closed, its
    /// surfaces first, on the main thread, then the stop of the engine waited for.
    fn exiting(&mut self, out: &mut dyn NativeWindows);
}

/// The windows of the system, as the realisation makes them on the main thread, lent to
/// `PumpHost::take_requests`.
pub trait NativeWindows {
    /// Creates a window, a child of `parent` when its spec asks one: what the system gave it.
    ///
    /// # Errors
    ///
    /// `window.no_display`, `window.system_refused`.
    fn create(
        &mut self,
        spec: &WindowSpec,
        parent: Option<NativeWindowId>,
    ) -> Result<NativeCreated, WindowError>;

    /// Changes a window; the system may adjust or refuse, and what it did comes back by its
    /// events.
    ///
    /// # Errors
    ///
    /// `window.system_refused`.
    fn change(&mut self, id: NativeWindowId, change: &WindowChange) -> Result<(), WindowError>;

    /// Gives the window `id` the cursor its header wants, that of an edge, or with none the one the
    /// interface `asked`: a program that lends its window keeps its own meanwhile.
    ///
    /// # Errors
    ///
    /// `window.system_refused`.
    fn header_cursor(
        &mut self,
        id: NativeWindowId,
        wanted: Option<CursorIcon>,
        asked: CursorIcon,
    ) -> Result<(), WindowError> {
        self.change(id, &WindowChange::CursorIcon(wanted.unwrap_or(asked)))
    }

    /// Gives the frame of the system to the window `id`, whose header nothing draws any more, or takes
    /// it off.
    ///
    /// # Errors
    ///
    /// `window.system_refused`.
    fn header_frame(&mut self, id: NativeWindowId, framed: bool) -> Result<(), WindowError> {
        self.change(id, &WindowChange::Decorations(framed))
    }

    /// The button of the header of the window `id` that closes was used: whether the program that lends
    /// that window answers it itself, as the button of the system. Else its close is asked of the module.
    fn header_closes(&mut self, _id: NativeWindowId) -> bool {
        false
    }

    /// Puts the child `id` over `parent` from now on (`WindowChange::Over`); `tied` when the line of the
    /// headers tied the two already. Whether the child is over it.
    fn put_over(&mut self, _id: NativeWindowId, _parent: NativeWindowId, tied: bool) -> bool {
        tied
    }

    /// Destroys a window: the realisation drops its hold, on the main thread.
    fn destroy(&mut self, id: NativeWindowId);

    /// The shared hold of the window `id`, cloned for a surface made on it; `None` when the
    /// realisation holds no such window.
    fn keep_alive(&mut self, id: NativeWindowId) -> Option<WindowKeepAlive>;

    /// The display the system gives the window `id` (`current_monitor`); none when it gives
    /// none.
    fn display_of(&mut self, id: NativeWindowId) -> Option<DisplayKey>;

    /// Whether the window `id` is out of sight now, asked of the system at this call; `None` where the
    /// system says its changes alone, or when the realisation holds no such window.
    fn occluded(&mut self, id: NativeWindowId) -> Option<bool>;

    /// Whether the window `id` is minimised now, asked of the system at this call; `None` where the
    /// system does not say it (Wayland), or when the realisation holds no such window.
    fn minimized(&mut self, id: NativeWindowId) -> Option<bool>;

    /// The window `id` as the service of the headers reads it; `None` when the realisation holds no
    /// such window.
    fn header_window(&mut self, id: NativeWindowId) -> Option<&dyn HeaderWindow>;

    /// Where the window `id` is on the desktop now, read of the system; `None` where it does not say
    /// it (Wayland), or when the realisation holds no such window.
    fn frame_of(&mut self, id: NativeWindowId) -> Option<WindowFrame>;

    /// The place of the window `id` on its display, both read of the system now
    /// (`WindowPlace::OnDisplay`); `None` as `frame_of`, while it is minimised, maximised or in full
    /// screen, and for a realisation that does not say it.
    fn place_of(&mut self, _id: NativeWindowId) -> Option<WindowPlace> {
        None
    }

    /// The system drags the window `id` with the pointer, from the press being received.
    ///
    /// # Errors
    ///
    /// `window.system_refused`.
    fn drag(&mut self, id: NativeWindowId) -> Result<(), WindowError>;

    /// The system resizes the window `id` by its edge `edge` with the pointer, from the press being
    /// received.
    ///
    /// # Errors
    ///
    /// `window.system_refused`.
    fn drag_edge(&mut self, id: NativeWindowId, edge: WindowEdge) -> Result<(), WindowError>;

    /// Opens the menu the system has for the window `id`, at `at_px` (pixels from its top-left
    /// corner), where the pointer is.
    ///
    /// # Errors
    ///
    /// `window.menu_unavailable`, `window.system_refused`.
    fn window_menu(
        &mut self,
        id: NativeWindowId,
        at_px: [f64; PAIR_PARTS],
    ) -> Result<(), WindowError>;

    /// Puts the window `id` under every other window, its focus left to the system.
    ///
    /// # Errors
    ///
    /// `window.system_refused`: the system lets no window be put under the others (Wayland, macOS).
    fn lower(&mut self, _id: NativeWindowId) -> Result<(), WindowError> {
        Err(WindowError::new(
            crate::codes::SYSTEM_REFUSED,
            t3dd_base::message!("this system puts no window under the others"),
        ))
    }

    /// Whether that menu opens as the button comes up rather than down: under X11, the pointer is
    /// held by the window pressed until then, and the menu cannot take it.
    fn window_menu_on_release(&self) -> bool;

    /// Hears the raw motions of the mouse, or no more: nothing where the system does not let it be
    /// chosen, or where they are not heard.
    fn hear_motions(&mut self, on: bool);

    /// The displays of the system, read on the main thread.
    fn displays(&mut self) -> &mut dyn DisplaySource;
}

/// A refusal of the window system or of the shared code, with its code.
#[derive(Clone, PartialEq)]
pub struct WindowError(pub EngineError);

impl WindowError {
    /// The refusal `code`, said by `message`.
    pub fn new(code: t3dd_base::ErrorCode, message: t3dd_base::ErrorMessage) -> Self {
        Self(EngineError::new(code, message))
    }

    /// Its code.
    pub fn code(&self) -> t3dd_base::ErrorCode {
        self.0.code
    }
}

impl fmt::Debug for WindowError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        fmt::Debug::fmt(&self.0, f)
    }
}

impl fmt::Display for WindowError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        fmt::Display::fmt(&self.0, f)
    }
}

impl From<WindowError> for EngineError {
    fn from(error: WindowError) -> Self {
        error.0
    }
}
