//! The realisation of the loop by winit 0.30.13 (`docs/specs/P2-fenetre-carte-graphique-et-affichage/011-affichage-a-l-ecran-et-latence/023-presentation-la-latence-mesuree-marqueurs-er.md` §3.20; W3 to W6):
//! on the main thread, on every platform where winit has a path. Each event is dated at its
//! receipt by the clock of the engine and handed to the shared code; at the end of each passage
//! (`about_to_wait`), the requests first (`take_requests`), then the time of the nearest turn
//! asked read again, and how the loop waits written only when that time changed (16.17 (n) (3)):
//! `Wait` at rest, no timer armed, no wake.
//!
//! The keys are named by their physical position, their usage on the page of the keyboard of
//! HID; the motion of the mouse is the raw motion of the device (`DeviceEvent::MouseMotion`, W6),
//! never the position of the pointer.
//!
//! **The cursor held by the engine** (`docs/specs/P2-fenetre-carte-graphique-et-affichage/011-affichage-a-l-ecran-et-latence/001-mires-sommaire-et-validation.md`): where the system refuses
//! to lock the cursor, it is confined, hidden and put back at the centre after each move; where
//! it refuses to confine it (macOS), the engine keeps it inside the window, putting it back on
//! the inner edge after each move out, and at its last position inside when the system tells
//! that it left the window, the moves outside never told. Either only while the window has the
//! focus: a window without it never takes the cursor of the person.

use std::collections::HashMap;
use std::sync::Arc;
use std::time::{Duration, Instant};

use t3dd_base::Fnv;
use t3dd_base::Nanos;
use t3dd_collections::intern;
use winit::application::ApplicationHandler;
use winit::dpi::{PhysicalPosition, PhysicalSize};
use winit::event::{
    DeviceEvent, DeviceId, ElementState, Ime, MouseButton, MouseScrollDelta, WindowEvent,
};
use winit::event_loop::{ActiveEventLoop, ControlFlow, EventLoop, EventLoopProxy};
use winit::keyboard::{KeyCode, PhysicalKey};
use winit::monitor::MonitorHandle;
use winit::window::{CursorGrabMode, Fullscreen, UserAttentionType, Window};

use crate::backend::{
    LoopWaker, NativeCreated, NativeWindowId, NativeWindows, PlatformEvent, PumpHost, WheelUnit,
    WindowBackend, WindowError,
};
use crate::client::{AttentionKind, WindowChange, WindowMode, WindowSpec};
use crate::codes;
use crate::cursor::{CursorGrab, CursorIcon, CursorMode, CursorPlan, cursor_plan};
use crate::display::{
    DisplayInfo, DisplayKey, DisplayReadOutcome, DisplayReads, DisplaySource, DisplayTable, HdrCaps,
};
#[cfg(target_os = "macos")]
use crate::header::WindowHeader;
use crate::header::{HeaderMoment, HeaderWindow};
use crate::keepalive::{HeldWindow, WindowKeepAlive};

/// Fixed (math): the millihertz of a hertz.
const MILLIHERTZ_PER_HERTZ: u32 = 1_000;

/// Fixed (format): the first code of evdev winit does not name under Wayland (`BTN_TASK`,
/// 0x117; 0x110 to 0x116 named). It takes the position past the five buttons winit names, as on
/// the other systems.
const EVDEV_FIRST_UNNAMED_BUTTON: u16 = 0x117;

/// Fixed (format): the first button of X11 winit does not name (1 to 3, 8 and 9 named; 4 to 7
/// the wheel). It takes the position past the five buttons winit names, as on the other systems.
const X11_FIRST_UNNAMED_BUTTON: u16 = 10;

/// Fixed (format): the positions of the buttons winit names, 0 the first: their ranks.
#[derive(Clone, Copy)]
enum NamedButton {
    Left,
    Right,
    Middle,
    Back,
    Forward,
}

t3dd_base::define_choice_table!(pub(crate) NamedButton { Left, Right, Middle, Back, Forward } byte);

/// Fixed (format): the count of the buttons winit names; the others are numbered past them.
const NAMED_BUTTONS: u16 = t3dd_base::exact_u16_of_usize(NamedButton::ALL.len());

/// How the system under winit numbers a button winit does not name.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
enum ButtonNumbers {
    /// By its position (macOS, Windows, the others).
    Position,
    /// By its code of evdev (Wayland).
    Evdev,
    /// By its number of X11.
    X11,
}

impl ButtonNumbers {
    /// The numbering of the loop `event_loop`.
    fn of(event_loop: &EventLoop<()>) -> Self {
        match system::wayland_session(event_loop) {
            None => Self::Position,
            Some(true) => Self::Evdev,
            Some(false) => Self::X11,
        }
    }
}

// The code of each system, in a module of its own (`07-conventions-rust.md`): the identity of a
// display, and the session of X11 or Wayland.
#[cfg(target_os = "macos")]
#[path = "winit_backend/macos.rs"]
mod system;
#[cfg(all(
    unix,
    not(any(
        target_vendor = "apple",
        target_os = "android",
        target_os = "emscripten",
        target_os = "redox"
    ))
))]
#[path = "winit_backend/free_unix.rs"]
mod system;
#[cfg(not(any(
    target_os = "macos",
    all(
        unix,
        not(any(
            target_vendor = "apple",
            target_os = "android",
            target_os = "emscripten",
            target_os = "redox"
        ))
    )
)))]
#[path = "winit_backend/elsewhere.rs"]
mod system;

/// What wakes the loop of winit: its proxy, which posts an event of ours.
struct ProxyWaker(EventLoopProxy<()>);

impl LoopWaker for ProxyWaker {
    fn wake(&self) {
        // A loop gone takes no wake: nothing to tell.
        let _closed = self.0.send_event(());
    }
}

/// What the tests read of the loop of winit (16.17 (n) (3), the part that is winit's own): the
/// passages winit began because the time of `WaitUntil` was reached, the passages ended, and how
/// the loop waits after each passage, as `ActiveEventLoop::control_flow` reads it back. Behind the
/// option of the tests only: the loop shipped counts nothing.
#[cfg(any(test, all(feature = "conformance", debug_assertions)))]
#[derive(Debug, Default)]
pub struct WaitProbe {
    /// The passages begun with `StartCause::ResumeTimeReached`.
    pub resume_time_reached: core::sync::atomic::AtomicU64,
    /// The passages ended (`about_to_wait`).
    pub passages: core::sync::atomic::AtomicU64,
    /// Whether the loop waits until a time (`WaitUntil`) after its last passage; `Wait` otherwise.
    pub waits_until: core::sync::atomic::AtomicBool,
}

/// The loop of winit, made on the main thread.
pub struct WinitBackend {
    event_loop: EventLoop<()>,
    waker: Arc<ProxyWaker>,
    buttons: ButtonNumbers,
    #[cfg(any(test, all(feature = "conformance", debug_assertions)))]
    probe: Arc<WaitProbe>,
}

impl core::fmt::Debug for WinitBackend {
    fn fmt(&self, f: &mut core::fmt::Formatter<'_>) -> core::fmt::Result {
        f.debug_struct("WinitBackend").finish_non_exhaustive()
    }
}

/// The refusal of the system to make its loop or a window.
fn system_refused(what: &dyn core::fmt::Display) -> WindowError {
    WindowError::new(
        codes::SYSTEM_REFUSED,
        t3dd_base::message!("the window system refused: {what}", what = what.to_string()),
    )
}

impl WinitBackend {
    /// The loop of winit, made on the calling thread: the main thread.
    ///
    /// # Errors
    ///
    /// `window.system_refused`: a loop was made already in the process, or the system refused it.
    pub fn new() -> Result<Self, WindowError> {
        let event_loop = EventLoop::new().map_err(|error| system_refused(&error))?;
        let waker = Arc::new(ProxyWaker(event_loop.create_proxy()));
        let buttons = ButtonNumbers::of(&event_loop);
        Ok(Self {
            event_loop,
            waker,
            buttons,
            #[cfg(any(test, all(feature = "conformance", debug_assertions)))]
            probe: Arc::default(),
        })
    }

    /// What the tests read of the loop.
    #[cfg(any(test, all(feature = "conformance", debug_assertions)))]
    pub fn probe(&self) -> Arc<WaitProbe> {
        Arc::clone(&self.probe)
    }
}

/// The loop of winit, boxed: the maker of the module `window` (`WindowModule::new`).
///
/// # Errors
///
/// As `WinitBackend::new`.
pub(crate) fn boxed() -> Result<Box<dyn WindowBackend>, WindowError> {
    Ok(Box::new(WinitBackend::new()?))
}

impl WindowBackend for WinitBackend {
    fn waker(&self) -> Arc<dyn LoopWaker> {
        Arc::clone(&self.waker) as Arc<dyn LoopWaker>
    }

    fn run(self: Box<Self>, host: &mut dyn PumpHost) -> Result<(), WindowError> {
        let mut app = App {
            host,
            windows: HashMap::new(),
            buttons: self.buttons,
            posed: None,
            #[cfg(any(test, all(feature = "conformance", debug_assertions)))]
            probe: Arc::clone(&self.probe),
        };
        self.event_loop.run_app(&mut app).map_err(|error| {
            WindowError::new(
                codes::LOOP_FAILED,
                t3dd_base::message!(
                    "the loop of winit left on a fault: {error}",
                    error = error.to_string()
                ),
            )
        })
    }
}

/// How the engine holds the cursor of a window the system does not hold.
#[derive(Clone, Copy, PartialEq, Eq, Debug, Default)]
enum Held {
    /// The system holds it, or nobody does.
    #[default]
    BySystem,
    /// Put back at the centre after each move: a lock the system refuses.
    Recentred,
    /// Put back on the inner edge after each move out: a confinement the system refuses.
    Confined,
}

/// One window of winit: the main thread's hold, whether it has the focus, how the engine holds
/// its cursor, its inner size as last told, and the last position of the cursor seen inside it
/// while the engine holds it.
struct Entry {
    window: Arc<Window>,
    focused: bool,
    held: Held,
    size: PhysicalSize<u32>,
    last_inside: Option<PhysicalPosition<f64>>,
    /// Whether it is minimised, as last read.
    minimized: bool,
    /// Whether the header of the window took the press of the main button now down: its release
    /// goes to no one either.
    press_taken: bool,
}

impl HeaderWindow for Entry {
    fn handle(&self) -> Option<raw_window_handle::WindowHandle<'_>> {
        use raw_window_handle::HasWindowHandle as _;
        self.window.window_handle().ok()
    }

    fn scale(&self) -> f64 {
        self.window.scale_factor()
    }

    fn full_screen(&self) -> bool {
        self.window.fullscreen().is_some()
    }

    fn maximized(&self) -> bool {
        self.window.is_maximized()
    }

    fn display(&self) -> Option<DisplayKey> {
        self.window
            .current_monitor()
            .map(|monitor| key_of(&monitor))
    }
}

/// The windows of winit, by their identity.
type Windows = HashMap<winit::window::WindowId, Entry>;

/// The handler of the events of winit.
struct App<'a> {
    host: &'a mut dyn PumpHost,
    windows: Windows,
    buttons: ButtonNumbers,
    /// The time of the turn last posed as `WaitUntil`; `None` for `Wait`.
    posed: Option<Nanos>,
    #[cfg(any(test, all(feature = "conformance", debug_assertions)))]
    probe: Arc<WaitProbe>,
}

/// The window of the system of a window of winit.
fn native(id: winit::window::WindowId) -> NativeWindowId {
    NativeWindowId(u64::from(id))
}

/// The window of winit of a window of the system: the key of `Windows`.
fn winit_id(id: NativeWindowId) -> winit::window::WindowId {
    winit::window::WindowId::from(id.0)
}

impl App<'_> {
    /// Notes a passage for the tests, and how the loop waits after it, read back from winit once
    /// the wait of this passage is written.
    #[cfg(any(test, all(feature = "conformance", debug_assertions)))]
    fn note_passage(&self, event_loop: &ActiveEventLoop) {
        use core::sync::atomic::Ordering;
        self.probe.passages.fetch_add(1, Ordering::Relaxed);
        let until = matches!(event_loop.control_flow(), ControlFlow::WaitUntil(_));
        self.probe.waits_until.store(until, Ordering::Relaxed);
    }

    /// Hands `event` to the shared code, dated now.
    fn hand(&mut self, event: &PlatformEvent<'_>) {
        let now = self.host.now();
        self.host.on_event(event, now);
    }

    /// Tells the header of `window` the moment `moment`.
    fn header(
        &mut self,
        event_loop: &ActiveEventLoop,
        window: NativeWindowId,
        moment: HeaderMoment,
    ) {
        self.host.header_moment(
            &mut Natives {
                event_loop,
                windows: &mut self.windows,
            },
            window,
            moment,
        );
    }

    /// Tells the header of `window` where the pointer is, or that it left.
    fn header_pointer(
        &mut self,
        event_loop: &ActiveEventLoop,
        window: NativeWindowId,
        at: Option<PhysicalPosition<f64>>,
    ) {
        self.host.header_pointer(
            &mut Natives {
                event_loop,
                windows: &mut self.windows,
            },
            window,
            at.map(|at| [at.x, at.y]),
        );
    }

    /// Whether the header of `window` keeps this press or release of the main button: a press it
    /// takes, and the release of that press.
    fn header_keeps(
        &mut self,
        event_loop: &ActiveEventLoop,
        window: NativeWindowId,
        down: bool,
    ) -> bool {
        let taken = down
            && self.host.header_pressed(
                &mut Natives {
                    event_loop,
                    windows: &mut self.windows,
                },
                window,
            );
        let press_was_taken = self
            .windows
            .get_mut(&winit_id(window))
            .is_some_and(|entry| core::mem::replace(&mut entry.press_taken, taken));
        if down { taken } else { press_was_taken }
    }
}

impl ApplicationHandler for App<'_> {
    #[cfg(any(test, all(feature = "conformance", debug_assertions)))]
    fn new_events(&mut self, _event_loop: &ActiveEventLoop, cause: winit::event::StartCause) {
        if matches!(cause, winit::event::StartCause::ResumeTimeReached { .. }) {
            self.probe
                .resume_time_reached
                .fetch_add(1, core::sync::atomic::Ordering::Relaxed);
        }
    }

    fn resumed(&mut self, _event_loop: &ActiveEventLoop) {
        self.hand(&PlatformEvent::Resumed);
    }

    fn suspended(&mut self, _event_loop: &ActiveEventLoop) {
        self.hand(&PlatformEvent::Suspended);
    }

    fn window_event(
        &mut self,
        event_loop: &ActiveEventLoop,
        id: winit::window::WindowId,
        event: WindowEvent,
    ) {
        let window = native(id);
        match event {
            WindowEvent::KeyboardInput {
                event,
                is_synthetic,
                ..
            } => {
                let down = event.state == ElementState::Pressed;
                if let PhysicalKey::Code(code) = event.physical_key
                    && let Some(code) = usage_of(code)
                {
                    self.hand(&PlatformEvent::Key {
                        window,
                        code,
                        down,
                        repeat: event.repeat,
                        synthetic: is_synthetic,
                    });
                }
                if down
                    && !is_synthetic
                    && let Some(text) = event.text.as_deref()
                {
                    self.hand(&PlatformEvent::Text { window, text });
                }
            }
            WindowEvent::Ime(Ime::Commit(text)) => {
                self.hand(&PlatformEvent::Text {
                    window,
                    text: &text,
                });
            }
            WindowEvent::MouseInput { state, button, .. } => {
                if button == MouseButton::Left
                    && self.header_keeps(event_loop, window, state == ElementState::Pressed)
                {
                    return;
                }
                self.hand(&PlatformEvent::MouseButton {
                    window,
                    button: button_of(button, self.buttons),
                    down: state == ElementState::Pressed,
                });
            }
            WindowEvent::MouseWheel { delta, .. } => {
                let (delta, unit) = match delta {
                    MouseScrollDelta::LineDelta(x, y) => {
                        ([f64::from(x), f64::from(y)], WheelUnit::Lines)
                    }
                    MouseScrollDelta::PixelDelta(position) => {
                        ([position.x, position.y], WheelUnit::Pixels)
                    }
                };
                self.hand(&PlatformEvent::Wheel {
                    window,
                    delta,
                    unit,
                });
            }
            WindowEvent::Touch(touch) => self.hand(&PlatformEvent::Touch {
                window,
                finger: touch.id,
                phase: match touch.phase {
                    winit::event::TouchPhase::Started => t3dd_input::TouchPhase::Start,
                    winit::event::TouchPhase::Moved => t3dd_input::TouchPhase::Move,
                    winit::event::TouchPhase::Ended => t3dd_input::TouchPhase::End,
                    winit::event::TouchPhase::Cancelled => t3dd_input::TouchPhase::Cancel,
                },
                position: [touch.location.x, touch.location.y],
                // The cast takes a pressure between 0 and 1 to its 32-bit value.
                pressure: touch.force.map(|force| force.normalized() as f32),
            }),
            WindowEvent::CursorMoved { position, .. } => {
                if let Some(entry) = self.windows.get_mut(&id)
                    && entry.focused
                    && entry.held != Held::BySystem
                {
                    if holds(entry.size, position) {
                        entry.last_inside = Some(position);
                    }
                    if let Some(target) = held_target(entry.held, entry.size, position) {
                        // A system that refuses to move the cursor keeps it as it is.
                        let _refused = entry.window.set_cursor_position(target);
                    }
                }
                self.header_pointer(event_loop, window, Some(position));
            }
            WindowEvent::CursorLeft { .. } => {
                // Under macOS the moves outside the window are never told: the cursor that left
                // is put back where it was last seen inside.
                if let Some(entry) = self.windows.get(&id)
                    && entry.focused
                    && let Some(target) = left_target(entry.held, entry.size, entry.last_inside)
                {
                    let _refused = entry.window.set_cursor_position(target);
                }
                self.header_pointer(event_loop, window, None);
            }
            WindowEvent::Focused(focused) => {
                if let Some(entry) = self.windows.get_mut(&id) {
                    entry.focused = focused;
                    // Back with the focus, a cursor the engine holds comes back inside.
                    if focused
                        && let Some(target) = left_target(entry.held, entry.size, entry.last_inside)
                    {
                        let _refused = entry.window.set_cursor_position(target);
                    }
                }
                self.hand(&PlatformEvent::Focus { window, focused });
                let moment = if focused {
                    HeaderMoment::Changed
                } else {
                    HeaderMoment::FocusLost
                };
                self.header(event_loop, window, moment);
            }
            WindowEvent::Resized(size) => {
                let minimized = self.windows.get_mut(&id).map(|entry| {
                    entry.minimized =
                        minimized_after_resize(entry.size, size, entry.minimized, || {
                            entry.window.is_minimized()
                        });
                    entry.size = size;
                    entry.minimized
                });
                self.hand(&PlatformEvent::Resized {
                    window,
                    size_px: [size.width, size.height],
                    minimized,
                });
                self.header(event_loop, window, HeaderMoment::Changed);
            }
            WindowEvent::ScaleFactorChanged { scale_factor, .. } => {
                self.hand(&PlatformEvent::ScaleChanged {
                    window,
                    scale: scale_factor,
                });
                self.header(event_loop, window, HeaderMoment::Changed);
            }
            WindowEvent::ThemeChanged(_) => {
                self.header(event_loop, window, HeaderMoment::Changed);
            }
            WindowEvent::Moved(position) => self.hand(&PlatformEvent::Moved {
                window,
                position_px: [position.x, position.y],
            }),
            WindowEvent::Occluded(occluded) => {
                let minimized = self.windows.get_mut(&id).and_then(|entry| {
                    let minimized = entry.window.is_minimized();
                    if let Some(on) = minimized {
                        entry.minimized = on;
                    }
                    minimized
                });
                self.hand(&PlatformEvent::Occluded {
                    window,
                    occluded,
                    minimized,
                });
            }
            WindowEvent::CloseRequested => self.hand(&PlatformEvent::CloseRequested { window }),
            _ => {}
        }
    }

    fn device_event(
        &mut self,
        _event_loop: &ActiveEventLoop,
        _device: DeviceId,
        event: DeviceEvent,
    ) {
        if let DeviceEvent::MouseMotion { delta } = event {
            self.hand(&PlatformEvent::Motion {
                delta: [delta.0, delta.1],
            });
        }
    }

    fn about_to_wait(&mut self, event_loop: &ActiveEventLoop) {
        // The requests first: (a) and (b) of the order of a passage.
        self.host.take_requests(&mut Natives {
            event_loop,
            windows: &mut self.windows,
        });
        if self.host.leave_asked() {
            event_loop.exit();
            return;
        }
        // (c): the time read again only now, the wait written only when it changed.
        let due = self.host.next_turn_due();
        if due == self.posed {
            #[cfg(any(test, all(feature = "conformance", debug_assertions)))]
            self.note_passage(event_loop);
            return;
        }
        self.posed = due;
        let flow = match due {
            Some(at) => {
                let ahead = at.0.saturating_sub(self.host.now().0);
                ControlFlow::WaitUntil(Instant::now() + Duration::from_nanos(ahead))
            }
            None => ControlFlow::Wait,
        };
        event_loop.set_control_flow(flow);
        #[cfg(any(test, all(feature = "conformance", debug_assertions)))]
        self.note_passage(event_loop);
    }

    fn exiting(&mut self, event_loop: &ActiveEventLoop) {
        self.host.exiting(&mut Natives {
            event_loop,
            windows: &mut self.windows,
        });
    }

    fn user_event(&mut self, _event_loop: &ActiveEventLoop, (): ()) {
        // A wake: the requests are taken at the end of this passage.
    }
}

/// Whether a window resized from `was` to `now` is minimised, `known` as last read: the system
/// asked (`read`, a call that costs a request to the server under X11) only when the size goes to
/// nothing or leaves it, where the state may have changed; a size of nothing where the system
/// does not say it.
fn minimized_after_resize(
    was: PhysicalSize<u32>,
    now: PhysicalSize<u32>,
    known: bool,
    read: impl FnOnce() -> Option<bool>,
) -> bool {
    let nothing = |size: PhysicalSize<u32>| size.width == 0 && size.height == 0;
    if nothing(was) == nothing(now) {
        known
    } else {
        read().unwrap_or(nothing(now))
    }
}

/// Whether the position `at` lies within the inner area of `size`.
fn holds(size: PhysicalSize<u32>, at: PhysicalPosition<f64>) -> bool {
    (0.0..f64::from(size.width)).contains(&at.x) && (0.0..f64::from(size.height)).contains(&at.y)
}

/// The centre of the inner area of `size`.
fn centre(size: PhysicalSize<u32>) -> PhysicalPosition<u32> {
    PhysicalPosition::new(size.width >> 1, size.height >> 1)
}

/// The whole pixel of the inner area of `size` nearest to `at`.
fn inside(size: PhysicalSize<u32>, at: PhysicalPosition<f64>) -> PhysicalPosition<u32> {
    // The cast takes a position on the side, within it, to its whole pixel.
    let within = |at: f64, side: u32| (at.max(0.0) as u32).min(side.saturating_sub(1));
    PhysicalPosition::new(within(at.x, size.width), within(at.y, size.height))
}

/// Where the engine puts the cursor it holds over a window of `size`, at its new position `at`,
/// in whole pixels; `None` when it stays where it is. No motion is written: the game reads the
/// raw motion of the device.
fn held_target(
    held: Held,
    size: PhysicalSize<u32>,
    at: PhysicalPosition<f64>,
) -> Option<PhysicalPosition<u32>> {
    let target = match held {
        Held::BySystem => return None,
        Held::Recentred => centre(size),
        Held::Confined => inside(size, at),
    };
    // The pixel of `at` is the one its floor names: a position just left of the edge is out.
    let pixel = (at.x.floor(), at.y.floor());
    (pixel != (f64::from(target.x), f64::from(target.y))).then_some(target)
}

/// Where the engine puts the cursor it holds when the system tells that it left a window of
/// `size`: at the centre for a cursor recentred; for one confined, at its last position seen
/// inside, `last`, or at the centre when none was seen.
fn left_target(
    held: Held,
    size: PhysicalSize<u32>,
    last: Option<PhysicalPosition<f64>>,
) -> Option<PhysicalPosition<u32>> {
    match held {
        Held::BySystem => None,
        Held::Recentred => Some(centre(size)),
        Held::Confined => Some(last.map_or_else(|| centre(size), |at| inside(size, at))),
    }
}

/// The button of the mouse by its position: the buttons winit names first (`NamedButton`); past
/// them, its number as the system under winit gives it, brought back to its position: a code of
/// evdev under Wayland, a number of X11 past the wheel under X11, as is elsewhere.
fn button_of(button: MouseButton, numbers: ButtonNumbers) -> u8 {
    match button {
        MouseButton::Left => NamedButton::Left.byte(),
        MouseButton::Right => NamedButton::Right.byte(),
        MouseButton::Middle => NamedButton::Middle.byte(),
        MouseButton::Back => NamedButton::Back.byte(),
        MouseButton::Forward => NamedButton::Forward.byte(),
        MouseButton::Other(n) => {
            let position = match numbers {
                ButtonNumbers::Position => Some(n),
                ButtonNumbers::Evdev => n
                    .checked_sub(EVDEV_FIRST_UNNAMED_BUTTON)
                    .map(|past| past + NAMED_BUTTONS),
                ButtonNumbers::X11 => n
                    .checked_sub(X11_FIRST_UNNAMED_BUTTON)
                    .map(|past| past + NAMED_BUTTONS),
            };
            position.map_or(u8::MAX, t3dd_base::saturated_u8_of_u16)
        }
    }
}

/// The windows of winit, lent to the shared code for a batch of requests.
struct Natives<'a> {
    event_loop: &'a ActiveEventLoop,
    windows: &'a mut Windows,
}

impl Natives<'_> {
    /// The monitor of `key`, or the primary one.
    fn monitor(&self, key: Option<DisplayKey>) -> Option<MonitorHandle> {
        match key {
            Some(key) => self
                .event_loop
                .available_monitors()
                .find(|monitor| key_of(monitor) == key),
            None => self.event_loop.primary_monitor(),
        }
    }

    /// The full screen of `mode`, on its display or that of `window`.
    ///
    /// # Errors
    ///
    /// `window.unknown_display`: no display of the system has the key named.
    /// `window.system_refused`: an exclusive mode without a video mode of the size of its
    /// display, or without a display at all; never a window left windowed and said exclusive.
    fn fullscreen(
        &self,
        mode: WindowMode,
        window: Option<&Window>,
    ) -> Result<Option<Fullscreen>, WindowError> {
        let named = |key: DisplayKey| {
            self.monitor(Some(key)).ok_or_else(|| {
                WindowError::new(
                    codes::UNKNOWN_DISPLAY,
                    t3dd_base::message!("no display of the system has the key named";
                        hint_command = "window.display.list"),
                )
            })
        };
        let own = || window.and_then(Window::current_monitor);
        match mode {
            WindowMode::Windowed => Ok(None),
            WindowMode::Borderless { display } => {
                let monitor = display.map(named).transpose()?.or_else(own);
                Ok(Some(Fullscreen::Borderless(monitor)))
            }
            WindowMode::Exclusive { display } => {
                let monitor = display
                    .map(named)
                    .transpose()?
                    .or_else(own)
                    .or_else(|| self.monitor(None))
                    .ok_or_else(|| system_refused(&"no display takes the exclusive mode"))?;
                let size = monitor.size();
                monitor
                    .video_modes()
                    .filter(|video| video.size() == size)
                    .max_by_key(winit::monitor::VideoModeHandle::refresh_rate_millihertz)
                    .map(|video| Some(Fullscreen::Exclusive(video)))
                    .ok_or_else(|| system_refused(&"the display has no video mode of its own size"))
            }
        }
    }
}

impl NativeWindows for Natives<'_> {
    fn create(&mut self, spec: &WindowSpec) -> Result<NativeCreated, WindowError> {
        let mut attributes = Window::default_attributes()
            .with_title(&*spec.title)
            .with_decorations(spec.decorations);
        if let Some([width, height]) = spec.size_px {
            attributes = attributes.with_inner_size(PhysicalSize::new(width, height));
        }
        attributes = attributes.with_fullscreen(self.fullscreen(spec.mode, None)?);
        // The other systems refuse this header before any window is asked.
        #[cfg(target_os = "macos")]
        if spec.header == WindowHeader::Own {
            attributes = system::under_own_header(attributes);
        }
        let window = self
            .event_loop
            .create_window(attributes)
            .map_err(|error| system_refused(&error))?;
        window.set_ime_allowed(spec.ime);
        let id = window.id();
        let size = window.inner_size();
        let position = window.outer_position().unwrap_or_default();
        let minimized = window
            .is_minimized()
            .unwrap_or(size.width == 0 && size.height == 0);
        let created = NativeCreated {
            id: native(id),
            size_px: [size.width, size.height],
            position_px: [position.x, position.y],
            scale: window.scale_factor(),
            minimized: Some(minimized),
        };
        self.windows.insert(
            id,
            Entry {
                window: Arc::new(window),
                focused: false,
                held: Held::BySystem,
                size,
                last_inside: None,
                minimized,
                press_taken: false,
            },
        );
        Ok(created)
    }

    fn change(&mut self, id: NativeWindowId, change: &WindowChange) -> Result<(), WindowError> {
        let key = winit_id(id);
        let fullscreen = match *change {
            WindowChange::Mode(mode) => self.fullscreen(
                mode,
                self.windows.get(&key).map(|entry| entry.window.as_ref()),
            )?,
            _ => None,
        };
        let Some(entry) = self.windows.get_mut(&key) else {
            // A window winit no longer holds: nothing applied, nothing written as applied.
            return Err(system_refused(&"the window is no longer open"));
        };
        let window = &entry.window;
        match change {
            WindowChange::Title(title) => window.set_title(title),
            WindowChange::Size([width, height]) => {
                // The size the system gives comes back by `Resized`.
                if let Some(given) = window.request_inner_size(PhysicalSize::new(*width, *height)) {
                    entry.size = given;
                }
            }
            WindowChange::Position([x, y]) => {
                window.set_outer_position(PhysicalPosition::new(*x, *y));
            }
            WindowChange::Mode(_) => window.set_fullscreen(fullscreen),
            WindowChange::Cursor(mode) => {
                entry.held = set_cursor(window, *mode)?;
                entry.last_inside = None;
            }
            WindowChange::CursorIcon(icon) => window.set_cursor(icon_of(*icon)),
            WindowChange::Ime(on) => window.set_ime_allowed(*on),
            WindowChange::Decorations(on) => window.set_decorations(*on),
            WindowChange::Visible(on) => window.set_visible(*on),
            WindowChange::Minimized(on) => window.set_minimized(*on),
            WindowChange::Maximized(on) => window.set_maximized(*on),
            WindowChange::Focus => window.focus_window(),
            WindowChange::Attention(kind) => window.request_user_attention(Some(match kind {
                AttentionKind::Informational => UserAttentionType::Informational,
                AttentionKind::Critical => UserAttentionType::Critical,
            })),
        }
        Ok(())
    }

    fn destroy(&mut self, id: NativeWindowId) {
        // The main thread's hold dropped here, on the main thread.
        self.windows.remove(&winit_id(id));
    }

    fn keep_alive(&mut self, id: NativeWindowId) -> Option<WindowKeepAlive> {
        // The surface's hold is a clone of the main thread's: the window of the system is
        // destroyed when the last of the two goes, and the loop makes it the main thread's.
        let entry = self.windows.get(&winit_id(id))?;
        let held: Arc<dyn HeldWindow> = Arc::clone(&entry.window) as Arc<dyn HeldWindow>;
        Some(WindowKeepAlive::new(held))
    }

    fn display_of(&mut self, id: NativeWindowId) -> Option<DisplayKey> {
        let entry = self.windows.get(&winit_id(id))?;
        entry
            .window
            .current_monitor()
            .map(|monitor| key_of(&monitor))
    }

    fn header_window(&mut self, id: NativeWindowId) -> Option<&dyn HeaderWindow> {
        self.windows
            .get(&winit_id(id))
            .map(|entry| entry as &dyn HeaderWindow)
    }

    fn drag(&mut self, id: NativeWindowId) -> Result<(), WindowError> {
        let entry = self
            .windows
            .get(&winit_id(id))
            .ok_or_else(|| system_refused(&"the window is no longer open"))?;
        entry
            .window
            .drag_window()
            .map_err(|error| system_refused(&error))
    }

    fn displays(&mut self) -> &mut dyn DisplaySource {
        self
    }
}

/// Applies the cursor `mode` to `window`: how the engine holds the cursor the system does not. A
/// lock the system refuses is a confinement by the system, hidden and recentred; a confinement
/// the system refuses (macOS) is held by the engine, on the inner edge.
///
/// # Errors
///
/// `window.system_refused`: the system refused to free the cursor; the mode in force stays, which
/// `window.get` goes on saying.
fn set_cursor(window: &Window, mode: CursorMode) -> Result<Held, WindowError> {
    let (plan, held) = cursor_steps(mode, |grab| {
        window
            .set_cursor_grab(match grab {
                CursorGrab::Free => CursorGrabMode::None,
                CursorGrab::Confined => CursorGrabMode::Confined,
                CursorGrab::Locked => CursorGrabMode::Locked,
            })
            .is_ok()
    })
    .ok_or_else(|| system_refused(&"the cursor could not be freed"))?;
    window.set_cursor_visible(plan.visible);
    Ok(held)
}

/// The grabs asked of the system for the cursor `mode`, in order, through `grab`, which says
/// whether the system took each: the plan applied and how the engine holds the cursor; `None`
/// when the system refuses to free it. A lock refused falls back on a confinement; a confinement
/// refused frees the cursor first, so that no grab of the system stays (a lock before it, under
/// macOS), then the engine holds it.
fn cursor_steps(
    mode: CursorMode,
    mut grab: impl FnMut(CursorGrab) -> bool,
) -> Option<(CursorPlan, Held)> {
    let mut plan = cursor_plan(mode, true);
    let mut grabbed = grab(plan.grab);
    if !grabbed && plan.grab == CursorGrab::Locked {
        plan = cursor_plan(mode, false);
        // Confined by the system when it can; recentred by the engine either way, which keeps
        // the cursor inside too.
        grabbed = grab(plan.grab);
    }
    if !grabbed {
        match plan.grab {
            CursorGrab::Free => return None,
            CursorGrab::Confined => {
                // A system that refuses to free it keeps its grab: the engine holds the cursor
                // all the same.
                let _freed = grab(CursorGrab::Free);
            }
            CursorGrab::Locked => {}
        }
    }
    Some((plan, held_of(&plan, grabbed)))
}

/// The shape of winit of the shape `icon`.
fn icon_of(icon: CursorIcon) -> winit::window::CursorIcon {
    use winit::window::CursorIcon as Shape;
    match icon {
        CursorIcon::Default => Shape::Default,
        CursorIcon::Pointer => Shape::Pointer,
        CursorIcon::Text => Shape::Text,
        CursorIcon::Crosshair => Shape::Crosshair,
        CursorIcon::Move => Shape::Move,
        CursorIcon::Grab => Shape::Grab,
        CursorIcon::Grabbing => Shape::Grabbing,
        CursorIcon::Wait => Shape::Wait,
        CursorIcon::Progress => Shape::Progress,
        CursorIcon::NotAllowed => Shape::NotAllowed,
        CursorIcon::Help => Shape::Help,
        CursorIcon::EwResize => Shape::EwResize,
        CursorIcon::NsResize => Shape::NsResize,
        CursorIcon::NeswResize => Shape::NeswResize,
        CursorIcon::NwseResize => Shape::NwseResize,
    }
}

/// How the engine holds the cursor of the plan `plan`, applied or refused by the system
/// (`grabbed`): put back at the centre when the plan says so; confined by the engine only for a
/// confinement the system refused; by the system otherwise, a cursor freed comprised.
fn held_of(plan: &CursorPlan, grabbed: bool) -> Held {
    if plan.recenter {
        Held::Recentred
    } else if plan.grab == CursorGrab::Confined && !grabbed {
        Held::Confined
    } else {
        Held::BySystem
    }
}

impl DisplaySource for Natives<'_> {
    fn read(&mut self, out: &mut DisplayTable) -> DisplayReadOutcome {
        read_displays(self.event_loop, out)
    }

    fn notifies_changes(&self) -> bool {
        // winit 0.30 tells no change of the displays (W5, W6): read again at the events.
        false
    }

    fn reads(&self) -> DisplayReads {
        // winit reads neither: the boundaries of the systems and the surface read them (§3.8).
        DisplayReads::default()
    }
}

/// Writes in `out`, emptied first, the displays `event_loop` gives, the first of the system first.
pub fn read_displays(event_loop: &ActiveEventLoop, out: &mut DisplayTable) -> DisplayReadOutcome {
    out.clear();
    let primary = event_loop.primary_monitor();
    if let Some(monitor) = &primary {
        out.push(info_of(monitor));
    }
    for monitor in event_loop.available_monitors() {
        if primary.as_ref() != Some(&monitor) {
            out.push(info_of(&monitor));
        }
    }
    if out.displays().is_empty() {
        DisplayReadOutcome::NoDisplay
    } else {
        DisplayReadOutcome::Read
    }
}

/// The identity of a display: the system's, where winit gives a number (macOS, X11, Wayland),
/// so that two displays of one model stay two; its name elsewhere, which stays the same when the
/// display moves on the desktop.
pub fn key_of(monitor: &MonitorHandle) -> DisplayKey {
    key_from(system::identity(monitor), || monitor.name())
}

/// The key of a display of identity `system` given by the system; without one, of its name,
/// read by `name` only then, hashed by the one FNV-1a of the engine: a published algorithm, the
/// same from one version of the engine and of Rust to the next, so that a key made of a name
/// lasts (a display a setting names).
fn key_from(system: Option<u64>, name: impl FnOnce() -> Option<String>) -> DisplayKey {
    DisplayKey(system.unwrap_or_else(|| {
        Fnv::start()
            .bytes(name().unwrap_or_default().as_bytes())
            .value()
    }))
}

/// What is read of `monitor` through winit: its cadence from its millihertz, as a fraction;
/// none when winit does not say it. The variable range and the high range are read by the
/// boundaries of the systems (`fenetre-L2`).
fn info_of(monitor: &MonitorHandle) -> DisplayInfo {
    let position = monitor.position();
    let size = monitor.size();
    DisplayInfo {
        key: key_of(monitor),
        name: monitor.name().and_then(|name| intern(&name).ok()),
        position_px: [position.x, position.y],
        size_px: [size.width, size.height],
        scale: monitor.scale_factor(),
        nominal: monitor
            .refresh_rate_millihertz()
            .filter(|&millihertz| millihertz > 0)
            .and_then(|millihertz| t3dd_base::Rate::new(millihertz, MILLIHERTZ_PER_HERTZ).ok()),
        variable_range: None,
        hdr: HdrCaps::default(),
    }
}

/// Fixed (format): the usage of each key on the page of the keyboard of HID (0x07), its physical
/// position, the code of its records; a key without a usage there is not written. One key per
/// usage: the star of the keypad of some keyboards is its multiplication, which the table names.
/// Each variant is named as the key of winit it is the usage of; `usages!` names them again, and
/// the compiler holds the two lists equal: a name of the list missing here does not build, and a
/// variant missing from the list is never made, which the refused warnings say. The numbers stay
/// out of the call of the macro: the rule of the hard-coded values reads such a call token by
/// token, and admits a number only in an item documented `Fixed`.
#[repr(u16)]
enum Usage {
    KeyA = 0x04,
    KeyB = 0x05,
    KeyC = 0x06,
    KeyD = 0x07,
    KeyE = 0x08,
    KeyF = 0x09,
    KeyG = 0x0A,
    KeyH = 0x0B,
    KeyI = 0x0C,
    KeyJ = 0x0D,
    KeyK = 0x0E,
    KeyL = 0x0F,
    KeyM = 0x10,
    KeyN = 0x11,
    KeyO = 0x12,
    KeyP = 0x13,
    KeyQ = 0x14,
    KeyR = 0x15,
    KeyS = 0x16,
    KeyT = 0x17,
    KeyU = 0x18,
    KeyV = 0x19,
    KeyW = 0x1A,
    KeyX = 0x1B,
    KeyY = 0x1C,
    KeyZ = 0x1D,
    Digit1 = 0x1E,
    Digit2 = 0x1F,
    Digit3 = 0x20,
    Digit4 = 0x21,
    Digit5 = 0x22,
    Digit6 = 0x23,
    Digit7 = 0x24,
    Digit8 = 0x25,
    Digit9 = 0x26,
    Digit0 = 0x27,
    Enter = 0x28,
    Escape = 0x29,
    Backspace = 0x2A,
    Tab = 0x2B,
    Space = 0x2C,
    Minus = 0x2D,
    Equal = 0x2E,
    BracketLeft = 0x2F,
    BracketRight = 0x30,
    Backslash = 0x31,
    Semicolon = 0x33,
    Quote = 0x34,
    Backquote = 0x35,
    Comma = 0x36,
    Period = 0x37,
    Slash = 0x38,
    CapsLock = 0x39,
    F1 = 0x3A,
    F2 = 0x3B,
    F3 = 0x3C,
    F4 = 0x3D,
    F5 = 0x3E,
    F6 = 0x3F,
    F7 = 0x40,
    F8 = 0x41,
    F9 = 0x42,
    F10 = 0x43,
    F11 = 0x44,
    F12 = 0x45,
    PrintScreen = 0x46,
    ScrollLock = 0x47,
    Pause = 0x48,
    Insert = 0x49,
    Home = 0x4A,
    PageUp = 0x4B,
    Delete = 0x4C,
    End = 0x4D,
    PageDown = 0x4E,
    ArrowRight = 0x4F,
    ArrowLeft = 0x50,
    ArrowDown = 0x51,
    ArrowUp = 0x52,
    NumLock = 0x53,
    NumpadDivide = 0x54,
    NumpadMultiply = 0x55,
    NumpadSubtract = 0x56,
    NumpadAdd = 0x57,
    NumpadEnter = 0x58,
    Numpad1 = 0x59,
    Numpad2 = 0x5A,
    Numpad3 = 0x5B,
    Numpad4 = 0x5C,
    Numpad5 = 0x5D,
    Numpad6 = 0x5E,
    Numpad7 = 0x5F,
    Numpad8 = 0x60,
    Numpad9 = 0x61,
    Numpad0 = 0x62,
    NumpadDecimal = 0x63,
    IntlBackslash = 0x64,
    ContextMenu = 0x65,
    Power = 0x66,
    NumpadEqual = 0x67,
    F13 = 0x68,
    F14 = 0x69,
    F15 = 0x6A,
    F16 = 0x6B,
    F17 = 0x6C,
    F18 = 0x6D,
    F19 = 0x6E,
    F20 = 0x6F,
    F21 = 0x70,
    F22 = 0x71,
    F23 = 0x72,
    F24 = 0x73,
    Help = 0x75,
    Select = 0x77,
    Again = 0x79,
    Undo = 0x7A,
    Cut = 0x7B,
    Copy = 0x7C,
    Paste = 0x7D,
    Find = 0x7E,
    AudioVolumeMute = 0x7F,
    AudioVolumeUp = 0x80,
    AudioVolumeDown = 0x81,
    NumpadComma = 0x85,
    IntlRo = 0x87,
    KanaMode = 0x88,
    IntlYen = 0x89,
    Convert = 0x8A,
    NonConvert = 0x8B,
    Lang1 = 0x90,
    Lang2 = 0x91,
    Lang3 = 0x92,
    Lang4 = 0x93,
    Lang5 = 0x94,
    NumpadParenLeft = 0xB6,
    NumpadParenRight = 0xB7,
    NumpadBackspace = 0xBB,
    NumpadHash = 0xCC,
    NumpadMemoryStore = 0xD0,
    NumpadMemoryRecall = 0xD1,
    NumpadMemoryClear = 0xD2,
    NumpadMemoryAdd = 0xD3,
    NumpadMemorySubtract = 0xD4,
    NumpadClear = 0xD8,
    NumpadClearEntry = 0xD9,
    ControlLeft = 0xE0,
    ShiftLeft = 0xE1,
    AltLeft = 0xE2,
    SuperLeft = 0xE3,
    ControlRight = 0xE4,
    ShiftRight = 0xE5,
    AltRight = 0xE6,
    SuperRight = 0xE7,
}

/// Writes the lookup of the usages once, one jump at a key, and, for the tests, its list.
macro_rules! usages {
    ($($key:ident,)*) => {
        /// The usage of a key on the page of the keyboard of HID: one jump, at a key only.
        const fn usage_of(key: KeyCode) -> Option<u16> {
            match key {
                $(KeyCode::$key => Some(Usage::$key as u16),)*
                _ => None,
            }
        }

        /// The table of `usage_of`, as a list the tests walk.
        #[cfg(test)]
        const USAGES: &[(KeyCode, u16)] = &[$((KeyCode::$key, Usage::$key as u16),)*];
    };
}

usages! {
    KeyA,
    KeyB,
    KeyC,
    KeyD,
    KeyE,
    KeyF,
    KeyG,
    KeyH,
    KeyI,
    KeyJ,
    KeyK,
    KeyL,
    KeyM,
    KeyN,
    KeyO,
    KeyP,
    KeyQ,
    KeyR,
    KeyS,
    KeyT,
    KeyU,
    KeyV,
    KeyW,
    KeyX,
    KeyY,
    KeyZ,
    Digit1,
    Digit2,
    Digit3,
    Digit4,
    Digit5,
    Digit6,
    Digit7,
    Digit8,
    Digit9,
    Digit0,
    Enter,
    Escape,
    Backspace,
    Tab,
    Space,
    Minus,
    Equal,
    BracketLeft,
    BracketRight,
    Backslash,
    Semicolon,
    Quote,
    Backquote,
    Comma,
    Period,
    Slash,
    CapsLock,
    F1,
    F2,
    F3,
    F4,
    F5,
    F6,
    F7,
    F8,
    F9,
    F10,
    F11,
    F12,
    PrintScreen,
    ScrollLock,
    Pause,
    Insert,
    Home,
    PageUp,
    Delete,
    End,
    PageDown,
    ArrowRight,
    ArrowLeft,
    ArrowDown,
    ArrowUp,
    NumLock,
    NumpadDivide,
    NumpadMultiply,
    NumpadSubtract,
    NumpadAdd,
    NumpadEnter,
    Numpad1,
    Numpad2,
    Numpad3,
    Numpad4,
    Numpad5,
    Numpad6,
    Numpad7,
    Numpad8,
    Numpad9,
    Numpad0,
    NumpadDecimal,
    IntlBackslash,
    ContextMenu,
    Power,
    NumpadEqual,
    F13,
    F14,
    F15,
    F16,
    F17,
    F18,
    F19,
    F20,
    F21,
    F22,
    F23,
    F24,
    Help,
    Select,
    Again,
    Undo,
    Cut,
    Copy,
    Paste,
    Find,
    AudioVolumeMute,
    AudioVolumeUp,
    AudioVolumeDown,
    NumpadComma,
    IntlRo,
    KanaMode,
    IntlYen,
    Convert,
    NonConvert,
    Lang1,
    Lang2,
    Lang3,
    Lang4,
    Lang5,
    NumpadParenLeft,
    NumpadParenRight,
    NumpadBackspace,
    NumpadHash,
    NumpadMemoryStore,
    NumpadMemoryRecall,
    NumpadMemoryClear,
    NumpadMemoryAdd,
    NumpadMemorySubtract,
    NumpadClear,
    NumpadClearEntry,
    ControlLeft,
    ShiftLeft,
    AltLeft,
    SuperLeft,
    ControlRight,
    ShiftRight,
    AltRight,
    SuperRight,
}

#[cfg(test)]
mod tests {
    use winit::dpi::{PhysicalPosition, PhysicalSize};
    use winit::event::MouseButton;
    use winit::keyboard::KeyCode;

    use super::{
        ButtonNumbers, Held, USAGES, button_of, cursor_steps, held_of, held_target, key_from,
        left_target, minimized_after_resize, usage_of,
    };
    use crate::cursor::{CursorGrab, CursorMode, cursor_plan};
    use crate::display::DisplayKey;

    #[test]
    fn every_key_of_the_table_takes_a_distinct_usage_within_the_board() {
        let mut seen = Vec::with_capacity(USAGES.len());
        for (key, usage) in USAGES {
            assert!(
                *usage < crate::translate::MOUSE_BUTTON_FIRST_CODE,
                "{key:?}"
            );
            assert!(!seen.contains(usage), "{key:?} takes a usage taken already");
            assert_eq!(
                USAGES.iter().filter(|(other, _)| other == key).count(),
                1,
                "{key:?} named twice"
            );
            assert_eq!(usage_of(*key), Some(*usage));
            seen.push(*usage);
        }
        assert!(usage_of(KeyCode::Fn).is_none());
    }

    #[test]
    fn a_button_winit_does_not_name_is_its_position() {
        for numbers in [
            ButtonNumbers::Position,
            ButtonNumbers::Evdev,
            ButtonNumbers::X11,
        ] {
            assert_eq!(button_of(MouseButton::Left, numbers), 0);
            assert_eq!(button_of(MouseButton::Forward, numbers), 4);
        }
        // Under Wayland, the first code of evdev past those named is the sixth, as elsewhere.
        assert_eq!(
            button_of(MouseButton::Other(0x117), ButtonNumbers::Evdev),
            5
        );
        // Under X11, the first button past the wheel and the two side buttons is the sixth.
        assert_eq!(button_of(MouseButton::Other(10), ButtonNumbers::X11), 5);
        // Elsewhere, the number winit gives, never taken for a code of evdev.
        assert_eq!(button_of(MouseButton::Other(5), ButtonNumbers::Position), 5);
        assert_eq!(
            button_of(MouseButton::Other(0x115), ButtonNumbers::Position),
            u8::MAX
        );
    }

    #[test]
    fn a_cursor_freed_is_held_by_the_system_and_a_refused_confinement_by_the_engine() {
        let free = cursor_plan(CursorMode::Visible, true);
        assert_eq!(held_of(&free, false), Held::BySystem);
        assert_eq!(held_of(&free, true), Held::BySystem);
        let confined = cursor_plan(CursorMode::Confined, true);
        assert_eq!(held_of(&confined, true), Held::BySystem);
        assert_eq!(held_of(&confined, false), Held::Confined);
        let recentred = cursor_plan(CursorMode::Locked, false);
        assert_eq!(held_of(&recentred, false), Held::Recentred);
    }

    #[test]
    fn a_cursor_just_past_the_edge_is_put_back_inside() {
        let size = PhysicalSize::new(100, 50);
        // Half a pixel left of the window: out, put back on its first column.
        assert_eq!(
            held_target(Held::Confined, size, PhysicalPosition::new(-0.5, 10.0)),
            Some(PhysicalPosition::new(0, 10))
        );
        // Inside: left where it is.
        assert_eq!(
            held_target(Held::Confined, size, PhysicalPosition::new(10.5, 10.0)),
            None
        );
        assert_eq!(
            held_target(Held::BySystem, size, PhysicalPosition::new(-5.0, 10.0)),
            None
        );
    }

    #[test]
    fn a_confined_cursor_that_left_the_window_comes_back_where_it_was_inside() {
        let size = PhysicalSize::new(100, 50);
        let last = Some(PhysicalPosition::new(98.0, 20.0));
        assert_eq!(
            left_target(Held::Confined, size, last),
            Some(PhysicalPosition::new(98, 20))
        );
        assert_eq!(
            left_target(Held::Confined, size, None),
            Some(PhysicalPosition::new(50, 25))
        );
        assert_eq!(
            left_target(Held::Recentred, size, last),
            Some(PhysicalPosition::new(50, 25))
        );
        assert_eq!(left_target(Held::BySystem, size, last), None);
    }

    #[test]
    fn the_key_of_a_name_is_its_published_hash() {
        // The values the authors of FNV-1a publish for the empty text and for « a »: a key made
        // of a name stays the same from one version to the next.
        let no_name = || -> Option<String> { None };
        assert_eq!(key_from(None, no_name), DisplayKey(0xcbf2_9ce4_8422_2325));
        assert_eq!(
            key_from(None, || Some("a".to_owned())),
            DisplayKey(0xaf63_dc4c_8601_ec8c)
        );
    }

    #[test]
    fn two_displays_of_one_model_keep_two_keys() {
        let model = || Some("one model".to_owned());
        assert_ne!(key_from(Some(1), model), key_from(Some(2), model));
        // The name is read only without an identity of the system.
        assert_eq!(
            key_from(Some(1), || -> Option<String> {
                panic!("the name is not read")
            }),
            DisplayKey(1)
        );
        // Without one, the name says the display.
        assert_eq!(key_from(None, model), key_from(None, model));
        assert_ne!(
            key_from(None, model),
            key_from(None, || Some("another".to_owned()))
        );
    }

    #[test]
    fn a_confinement_refused_frees_the_cursor_before_the_engine_holds_it() {
        let asked = |mode: CursorMode, takes: &[CursorGrab]| {
            let mut asked = Vec::new();
            let held = cursor_steps(mode, |grab| {
                asked.push(grab);
                takes.contains(&grab)
            })
            .map(|(_, held)| held);
            (asked, held)
        };
        // A lock and its confinement refused (macOS): freed, then recentred by the engine.
        assert_eq!(
            asked(CursorMode::Locked, &[CursorGrab::Free]),
            (
                vec![CursorGrab::Locked, CursorGrab::Confined, CursorGrab::Free],
                Some(Held::Recentred)
            )
        );
        // A confinement refused: freed, then held by the engine.
        assert_eq!(
            asked(CursorMode::Confined, &[CursorGrab::Free]),
            (
                vec![CursorGrab::Confined, CursorGrab::Free],
                Some(Held::Confined)
            )
        );
        // A cursor the system refuses to free: the mode in force stays.
        assert_eq!(
            asked(CursorMode::Visible, &[]),
            (vec![CursorGrab::Free], None)
        );
    }

    #[test]
    fn the_state_minimised_is_asked_only_when_the_size_goes_to_nothing_or_leaves_it() {
        let nothing = PhysicalSize::new(0, 0);
        let some = PhysicalSize::new(640, 480);
        let other = PhysicalSize::new(800, 600);
        let never = || -> Option<bool> { panic!("the system is not asked") };
        assert!(!minimized_after_resize(some, other, false, never));
        assert!(minimized_after_resize(some, other, true, never));
        assert!(minimized_after_resize(some, nothing, false, || Some(true)));
        assert!(!minimized_after_resize(nothing, some, true, || Some(false)));
        // Where the system does not say it, a size of nothing does.
        assert!(minimized_after_resize(some, nothing, false, || None));
    }
}
