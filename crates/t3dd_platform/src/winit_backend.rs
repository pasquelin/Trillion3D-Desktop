//! The realisation of the loop by winit 0.30.13 (`docs/design/presentation.md` §3.20; W3 to W6):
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
//! **The cursor held by the engine** (`presentation.md` amendment 22): where the system refuses
//! to lock the cursor, it is confined, hidden and put back at the centre after each move; where
//! it refuses to confine it (macOS), the engine keeps it inside the window, putting it back on
//! the inner edge after each move out. Either only while the window has the focus: a window
//! without it never takes the cursor of the person.

use std::collections::HashMap;
use std::sync::Arc;
use std::time::{Duration, Instant};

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
use crate::cursor::{CursorGrab, CursorMode, cursor_plan};
use crate::display::{
    DisplayInfo, DisplayKey, DisplayReadOutcome, DisplaySource, DisplayTable, HdrCaps,
};

/// Fixed (math): the millihertz of a hertz.
const MILLIHERTZ_PER_HERTZ: u32 = 1_000;

/// Fixed (format): the buttons of the mouse winit names, in the order of their positions, 0 the
/// first.
const BUTTONS: &[MouseButton] = &[
    MouseButton::Left,
    MouseButton::Right,
    MouseButton::Middle,
    MouseButton::Back,
    MouseButton::Forward,
];

/// Fixed (format): the first code of a button of evdev (`BTN_MOUSE`, 0x110), which winit gives
/// as is for a button it does not name under Wayland: such a button is its position past it.
const EVDEV_FIRST_BUTTON: u16 = 0x110;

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
#[cfg(any(test, feature = "conformance"))]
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
    #[cfg(any(test, feature = "conformance"))]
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
        Ok(Self {
            event_loop,
            waker,
            #[cfg(any(test, feature = "conformance"))]
            probe: Arc::default(),
        })
    }

    /// What the tests read of the loop.
    #[cfg(any(test, feature = "conformance"))]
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
            posed: None,
            #[cfg(any(test, feature = "conformance"))]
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

/// One window of winit: the main thread's hold, whether it has the focus, and how the engine
/// holds its cursor.
struct Entry {
    window: Arc<Window>,
    focused: bool,
    held: Held,
}

/// The windows of winit, by their identity.
type Windows = HashMap<winit::window::WindowId, Entry>;

/// The handler of the events of winit.
struct App<'a> {
    host: &'a mut dyn PumpHost,
    windows: Windows,
    /// The time of the turn last posed as `WaitUntil`; `None` for `Wait`.
    posed: Option<Nanos>,
    #[cfg(any(test, feature = "conformance"))]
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
    #[cfg(any(test, feature = "conformance"))]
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
}

impl ApplicationHandler for App<'_> {
    #[cfg(any(test, feature = "conformance"))]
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
        _event_loop: &ActiveEventLoop,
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
                self.hand(&PlatformEvent::MouseButton {
                    window,
                    button: button_of(button),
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
                if let Some(entry) = self.windows.get(&id)
                    && entry.focused
                {
                    hold_cursor(&entry.window, entry.held, position);
                }
            }
            WindowEvent::Focused(focused) => {
                if let Some(entry) = self.windows.get_mut(&id) {
                    entry.focused = focused;
                }
                self.hand(&PlatformEvent::Focus { window, focused });
            }
            WindowEvent::Resized(size) => self.hand(&PlatformEvent::Resized {
                window,
                size_px: [size.width, size.height],
            }),
            WindowEvent::ScaleFactorChanged { scale_factor, .. } => {
                self.hand(&PlatformEvent::ScaleChanged {
                    window,
                    scale: scale_factor,
                });
            }
            WindowEvent::Moved(position) => self.hand(&PlatformEvent::Moved {
                window,
                position_px: [position.x, position.y],
            }),
            WindowEvent::Occluded(occluded) => {
                self.hand(&PlatformEvent::Occluded { window, occluded });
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
            #[cfg(any(test, feature = "conformance"))]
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
        #[cfg(any(test, feature = "conformance"))]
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

/// Holds the cursor the engine holds over `window`, at its new position `at`, in whole pixels: no
/// motion is written, the game reading the raw motion of the device.
fn hold_cursor(window: &Window, held: Held, at: PhysicalPosition<f64>) {
    let size = window.inner_size();
    let target = match held {
        Held::BySystem => return,
        Held::Recentred => PhysicalPosition::new(size.width >> 1, size.height >> 1),
        Held::Confined => {
            // The cast takes a position on the side, within it, to its whole pixel.
            let inside = |at: f64, side: u32| (at.max(0.0) as u32).min(side.saturating_sub(1));
            PhysicalPosition::new(inside(at.x, size.width), inside(at.y, size.height))
        }
    };
    if (f64::from(target.x), f64::from(target.y)) != (at.x.trunc(), at.y.trunc()) {
        // A system that refuses to move the cursor keeps it as it is: nothing more to do.
        let _refused = window.set_cursor_position(target);
    }
}

/// The button of the mouse by its position: the buttons winit names, then, past them, its
/// number, a code of evdev brought back to its position.
fn button_of(button: MouseButton) -> u8 {
    if let MouseButton::Other(n) = button {
        let position = n.checked_sub(EVDEV_FIRST_BUTTON).unwrap_or(n);
        return u8::try_from(position).unwrap_or(u8::MAX);
    }
    BUTTONS
        .iter()
        .position(|named| *named == button)
        .and_then(|at| u8::try_from(at).ok())
        .unwrap_or(u8::MAX)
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
    fn fullscreen(&self, mode: WindowMode, window: Option<&Window>) -> Option<Fullscreen> {
        let own = || window.and_then(Window::current_monitor);
        match mode {
            WindowMode::Windowed => None,
            WindowMode::Borderless { display } => Some(Fullscreen::Borderless(
                display.and_then(|key| self.monitor(Some(key))).or_else(own),
            )),
            WindowMode::Exclusive { display } => {
                let monitor = display
                    .and_then(|key| self.monitor(Some(key)))
                    .or_else(own)
                    .or_else(|| self.monitor(None))?;
                let size = monitor.size();
                monitor
                    .video_modes()
                    .filter(|video| video.size() == size)
                    .max_by_key(winit::monitor::VideoModeHandle::refresh_rate_millihertz)
                    .map(Fullscreen::Exclusive)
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
        attributes = attributes.with_fullscreen(self.fullscreen(spec.mode, None));
        let window = self
            .event_loop
            .create_window(attributes)
            .map_err(|error| system_refused(&error))?;
        window.set_ime_allowed(spec.ime);
        let id = window.id();
        let size = window.inner_size();
        let position = window.outer_position().unwrap_or_default();
        let created = NativeCreated {
            id: native(id),
            size_px: [size.width, size.height],
            position_px: [position.x, position.y],
            scale: window.scale_factor(),
        };
        self.windows.insert(
            id,
            Entry {
                window: Arc::new(window),
                focused: false,
                held: Held::BySystem,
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
            ),
            _ => None,
        };
        let Some(entry) = self.windows.get_mut(&key) else {
            return Ok(());
        };
        let window = &entry.window;
        match change {
            WindowChange::Title(title) => window.set_title(title),
            WindowChange::Size([width, height]) => {
                // The size the system gives comes back by `Resized`.
                let _given = window.request_inner_size(PhysicalSize::new(*width, *height));
            }
            WindowChange::Position([x, y]) => {
                window.set_outer_position(PhysicalPosition::new(*x, *y));
            }
            WindowChange::Mode(_) => window.set_fullscreen(fullscreen),
            WindowChange::Cursor(mode) => entry.held = set_cursor(window, *mode),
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

    fn displays(&mut self) -> &mut dyn DisplaySource {
        self
    }
}

/// Applies the cursor `mode` to `window`: how the engine holds the cursor the system does not. A
/// lock the system refuses is a confinement by the system, hidden and recentred; a confinement
/// the system refuses (macOS) is held by the engine, on the inner edge.
fn set_cursor(window: &Window, mode: CursorMode) -> Held {
    let mut plan = cursor_plan(mode, true);
    let grabbed = match plan.grab {
        CursorGrab::Free => window.set_cursor_grab(CursorGrabMode::None),
        CursorGrab::Confined => window.set_cursor_grab(CursorGrabMode::Confined),
        CursorGrab::Locked => window.set_cursor_grab(CursorGrabMode::Locked),
    };
    let held = match (grabbed, plan.grab) {
        (Ok(()), _) => Held::BySystem,
        (Err(_), CursorGrab::Locked) => {
            plan = cursor_plan(mode, false);
            // Confined by the system when it can; recentred by the engine either way, which keeps
            // the cursor inside too.
            let _confined = window.set_cursor_grab(CursorGrabMode::Confined);
            Held::Recentred
        }
        (Err(_), _) => Held::Confined,
    };
    window.set_cursor_visible(plan.visible);
    if plan.recenter && held == Held::BySystem {
        Held::Recentred
    } else {
        held
    }
}

impl DisplaySource for Natives<'_> {
    fn read(&mut self, out: &mut DisplayTable) -> DisplayReadOutcome {
        out.clear();
        let primary = self.event_loop.primary_monitor();
        if let Some(monitor) = &primary {
            out.push(info_of(monitor));
        }
        for monitor in self.event_loop.available_monitors() {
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

    fn notifies_changes(&self) -> bool {
        // winit 0.30 tells no change of the displays (W5, W6): read again at the events.
        false
    }
}

/// The identity of a display: the system's, where winit gives it; elsewhere its name, which
/// stays the same when the display moves on the desktop.
fn key_of(monitor: &MonitorHandle) -> DisplayKey {
    #[cfg(target_os = "macos")]
    {
        use winit::platform::macos::MonitorHandleExtMacOS as _;
        DisplayKey(u64::from(monitor.native_id()))
    }
    #[cfg(not(target_os = "macos"))]
    {
        use core::hash::{Hash as _, Hasher as _};
        let mut hasher = std::hash::DefaultHasher::new();
        monitor.name().hash(&mut hasher);
        DisplayKey(hasher.finish())
    }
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
const USAGES: &[(KeyCode, u16)] = &[
    (KeyCode::KeyA, 0x04),
    (KeyCode::KeyB, 0x05),
    (KeyCode::KeyC, 0x06),
    (KeyCode::KeyD, 0x07),
    (KeyCode::KeyE, 0x08),
    (KeyCode::KeyF, 0x09),
    (KeyCode::KeyG, 0x0A),
    (KeyCode::KeyH, 0x0B),
    (KeyCode::KeyI, 0x0C),
    (KeyCode::KeyJ, 0x0D),
    (KeyCode::KeyK, 0x0E),
    (KeyCode::KeyL, 0x0F),
    (KeyCode::KeyM, 0x10),
    (KeyCode::KeyN, 0x11),
    (KeyCode::KeyO, 0x12),
    (KeyCode::KeyP, 0x13),
    (KeyCode::KeyQ, 0x14),
    (KeyCode::KeyR, 0x15),
    (KeyCode::KeyS, 0x16),
    (KeyCode::KeyT, 0x17),
    (KeyCode::KeyU, 0x18),
    (KeyCode::KeyV, 0x19),
    (KeyCode::KeyW, 0x1A),
    (KeyCode::KeyX, 0x1B),
    (KeyCode::KeyY, 0x1C),
    (KeyCode::KeyZ, 0x1D),
    (KeyCode::Digit1, 0x1E),
    (KeyCode::Digit2, 0x1F),
    (KeyCode::Digit3, 0x20),
    (KeyCode::Digit4, 0x21),
    (KeyCode::Digit5, 0x22),
    (KeyCode::Digit6, 0x23),
    (KeyCode::Digit7, 0x24),
    (KeyCode::Digit8, 0x25),
    (KeyCode::Digit9, 0x26),
    (KeyCode::Digit0, 0x27),
    (KeyCode::Enter, 0x28),
    (KeyCode::Escape, 0x29),
    (KeyCode::Backspace, 0x2A),
    (KeyCode::Tab, 0x2B),
    (KeyCode::Space, 0x2C),
    (KeyCode::Minus, 0x2D),
    (KeyCode::Equal, 0x2E),
    (KeyCode::BracketLeft, 0x2F),
    (KeyCode::BracketRight, 0x30),
    (KeyCode::Backslash, 0x31),
    (KeyCode::Semicolon, 0x33),
    (KeyCode::Quote, 0x34),
    (KeyCode::Backquote, 0x35),
    (KeyCode::Comma, 0x36),
    (KeyCode::Period, 0x37),
    (KeyCode::Slash, 0x38),
    (KeyCode::CapsLock, 0x39),
    (KeyCode::F1, 0x3A),
    (KeyCode::F2, 0x3B),
    (KeyCode::F3, 0x3C),
    (KeyCode::F4, 0x3D),
    (KeyCode::F5, 0x3E),
    (KeyCode::F6, 0x3F),
    (KeyCode::F7, 0x40),
    (KeyCode::F8, 0x41),
    (KeyCode::F9, 0x42),
    (KeyCode::F10, 0x43),
    (KeyCode::F11, 0x44),
    (KeyCode::F12, 0x45),
    (KeyCode::PrintScreen, 0x46),
    (KeyCode::ScrollLock, 0x47),
    (KeyCode::Pause, 0x48),
    (KeyCode::Insert, 0x49),
    (KeyCode::Home, 0x4A),
    (KeyCode::PageUp, 0x4B),
    (KeyCode::Delete, 0x4C),
    (KeyCode::End, 0x4D),
    (KeyCode::PageDown, 0x4E),
    (KeyCode::ArrowRight, 0x4F),
    (KeyCode::ArrowLeft, 0x50),
    (KeyCode::ArrowDown, 0x51),
    (KeyCode::ArrowUp, 0x52),
    (KeyCode::NumLock, 0x53),
    (KeyCode::NumpadDivide, 0x54),
    (KeyCode::NumpadMultiply, 0x55),
    (KeyCode::NumpadSubtract, 0x56),
    (KeyCode::NumpadAdd, 0x57),
    (KeyCode::NumpadEnter, 0x58),
    (KeyCode::Numpad1, 0x59),
    (KeyCode::Numpad2, 0x5A),
    (KeyCode::Numpad3, 0x5B),
    (KeyCode::Numpad4, 0x5C),
    (KeyCode::Numpad5, 0x5D),
    (KeyCode::Numpad6, 0x5E),
    (KeyCode::Numpad7, 0x5F),
    (KeyCode::Numpad8, 0x60),
    (KeyCode::Numpad9, 0x61),
    (KeyCode::Numpad0, 0x62),
    (KeyCode::NumpadDecimal, 0x63),
    (KeyCode::IntlBackslash, 0x64),
    (KeyCode::ContextMenu, 0x65),
    (KeyCode::Power, 0x66),
    (KeyCode::NumpadEqual, 0x67),
    (KeyCode::F13, 0x68),
    (KeyCode::F14, 0x69),
    (KeyCode::F15, 0x6A),
    (KeyCode::F16, 0x6B),
    (KeyCode::F17, 0x6C),
    (KeyCode::F18, 0x6D),
    (KeyCode::F19, 0x6E),
    (KeyCode::F20, 0x6F),
    (KeyCode::F21, 0x70),
    (KeyCode::F22, 0x71),
    (KeyCode::F23, 0x72),
    (KeyCode::F24, 0x73),
    (KeyCode::Help, 0x75),
    (KeyCode::Select, 0x77),
    (KeyCode::Again, 0x79),
    (KeyCode::Undo, 0x7A),
    (KeyCode::Cut, 0x7B),
    (KeyCode::Copy, 0x7C),
    (KeyCode::Paste, 0x7D),
    (KeyCode::Find, 0x7E),
    (KeyCode::AudioVolumeMute, 0x7F),
    (KeyCode::AudioVolumeUp, 0x80),
    (KeyCode::AudioVolumeDown, 0x81),
    (KeyCode::NumpadComma, 0x85),
    (KeyCode::IntlRo, 0x87),
    (KeyCode::KanaMode, 0x88),
    (KeyCode::IntlYen, 0x89),
    (KeyCode::Convert, 0x8A),
    (KeyCode::NonConvert, 0x8B),
    (KeyCode::Lang1, 0x90),
    (KeyCode::Lang2, 0x91),
    (KeyCode::Lang3, 0x92),
    (KeyCode::Lang4, 0x93),
    (KeyCode::Lang5, 0x94),
    (KeyCode::NumpadParenLeft, 0xB6),
    (KeyCode::NumpadParenRight, 0xB7),
    (KeyCode::NumpadBackspace, 0xBB),
    (KeyCode::NumpadHash, 0xCC),
    (KeyCode::NumpadMemoryStore, 0xD0),
    (KeyCode::NumpadMemoryRecall, 0xD1),
    (KeyCode::NumpadMemoryClear, 0xD2),
    (KeyCode::NumpadMemoryAdd, 0xD3),
    (KeyCode::NumpadMemorySubtract, 0xD4),
    (KeyCode::NumpadClear, 0xD8),
    (KeyCode::NumpadClearEntry, 0xD9),
    (KeyCode::ControlLeft, 0xE0),
    (KeyCode::ShiftLeft, 0xE1),
    (KeyCode::AltLeft, 0xE2),
    (KeyCode::SuperLeft, 0xE3),
    (KeyCode::ControlRight, 0xE4),
    (KeyCode::ShiftRight, 0xE5),
    (KeyCode::AltRight, 0xE6),
    (KeyCode::SuperRight, 0xE7),
];

/// The usage of a key on the page of the keyboard of HID: a search of the table, at a key only.
fn usage_of(key: KeyCode) -> Option<u16> {
    USAGES
        .iter()
        .find(|(named, _)| *named == key)
        .map(|(_, usage)| *usage)
}

#[cfg(test)]
mod tests {
    use winit::event::MouseButton;
    use winit::keyboard::KeyCode;

    use super::{USAGES, button_of, usage_of};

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
        assert_eq!(button_of(MouseButton::Left), 0);
        assert_eq!(button_of(MouseButton::Forward), 4);
        // Under Wayland, a code of evdev: the first side button past the five named.
        assert_eq!(button_of(MouseButton::Other(0x115)), 5);
        // Elsewhere, the number winit gives.
        assert_eq!(button_of(MouseButton::Other(7)), 7);
    }
}
