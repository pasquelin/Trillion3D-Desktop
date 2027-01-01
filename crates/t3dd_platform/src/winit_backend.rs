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

use t3dd_base::{Fnv, NanoDuration, Nanos};
use t3dd_collections::intern;
use t3dd_math::PAIR_PARTS;
use winit::application::ApplicationHandler;
use winit::dpi::{PhysicalPosition, PhysicalSize, Position};
use winit::event::{
    DeviceEvent, DeviceId, ElementState, Ime, MouseButton, MouseScrollDelta, WindowEvent,
};
use winit::event_loop::{
    ActiveEventLoop, ControlFlow, DeviceEvents, EventLoop, EventLoopBuilder, EventLoopProxy,
};
use winit::keyboard::{Key, KeyCode, ModifiersState, PhysicalKey};
use winit::monitor::MonitorHandle;
use winit::window::{
    CursorGrabMode, Fullscreen, ResizeDirection, Theme, UserAttentionType, Window,
    WindowAttributes, WindowButtons, WindowLevel,
};

use crate::backend::{
    LoopWaker, NativeCreated, NativeWindowId, NativeWindows, PlatformEvent, PumpHost, WheelUnit,
    WindowBackend, WindowError,
};
use crate::client::{
    AttentionKind, ChildRole, WindowChange, WindowMode, WindowPlace, WindowRights, WindowSpec,
};
use crate::codes;
use crate::cursor::{CursorGrab, CursorIcon, CursorMode, CursorPlan, cursor_plan};
use crate::display::{
    DisplayInfo, DisplayKey, DisplayReadOutcome, DisplayReads, DisplaySource, DisplayTable, HdrCaps,
};
use crate::drawn_buttons::{WindowButton, WindowEdge};
use crate::event_line::WindowFrame;
use crate::header::{HeaderMoment, HeaderWindow, WindowHeader};
use crate::keepalive::{HeldWindow, WindowKeepAlive};
use crate::keys::{
    KeyModifiers, KeyPlace, KeySigns, LogicalKey, NamedKey, with_key_places, with_named_keys,
};
use crate::settings::WindowBaseSettings;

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
#[cfg(target_os = "windows")]
#[path = "winit_backend/windows.rs"]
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
    target_os = "windows",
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

// What the loop does not say of the windows: under X11 alone, whose loop reads neither the state the
// manager gives a window, nor the desktop shown, nor the order of the windows.
#[cfg(all(
    unix,
    not(any(
        target_vendor = "apple",
        target_os = "android",
        target_os = "emscripten",
        target_os = "redox"
    ))
))]
#[path = "winit_backend/x11_watch.rs"]
mod system_watch;
#[cfg(not(all(
    unix,
    not(any(
        target_vendor = "apple",
        target_os = "android",
        target_os = "emscripten",
        target_os = "redox"
    ))
)))]
#[path = "winit_backend/no_watch.rs"]
mod system_watch;

use system_watch::SystemWatch;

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
    let what = what.to_string();
    let what = without_source(&what);
    WindowError::new(
        codes::SYSTEM_REFUSED,
        // Whole, whatever its length: the reason of the system is the only one there is.
        t3dd_base::ErrorMessage::built(
            &REFUSED,
            format!("the window system refused: {what}"),
            vec![("what", t3dd_base::BuiltDetail::Text(what.to_owned()))],
        ),
    )
}

/// The reason `said` by winit, without the file and the line of its source that it writes before one of
/// the system: a folder of the machine that built the program, which no one else is to read.
fn without_source(said: &str) -> &str {
    /// Fixed (format): what winit writes before the file, then the line, then the reason.
    const BEFORE_SOURCE: &str = "os error at ";
    /// Fixed (format): what winit writes between the line and the reason.
    const AFTER_LINE: &str = ": ";
    let Some(source) = said.strip_prefix(BEFORE_SOURCE) else {
        return said;
    };
    let ends_a_line = |at: usize| {
        let line = source.get(..at).and_then(|file| file.rsplit_once(':'));
        line.is_some_and(|(_, line)| line.parse::<u32>().is_ok())
    };
    source
        .match_indices(AFTER_LINE)
        .find(|(at, _)| ends_a_line(*at))
        .and_then(|(at, _)| source.get(at + AFTER_LINE.len()..))
        .unwrap_or(said)
}

/// The refusal of the system.
static REFUSED: t3dd_base::MessageTemplate =
    t3dd_base::MessageTemplate::checked("the window system refused: {what}", &["what"], None, None);

impl WinitBackend {
    /// The loop of winit, made on the calling thread: the main thread.
    ///
    /// # Errors
    ///
    /// `window.system_refused`: a loop was made already in the process, or the system refused it.
    pub fn new() -> Result<Self, WindowError> {
        Self::made(EventLoop::builder())
    }

    /// The loop of winit of a run that closes by itself (a check, a snapshot): the application is
    /// never brought before the one the person works in, where the system lets it be asked (macOS);
    /// elsewhere, as `new`. Its windows ask no focus by their own `WindowPlacement::active`.
    ///
    /// # Errors
    ///
    /// As `new`.
    pub fn behind() -> Result<Self, WindowError> {
        let mut builder = EventLoop::builder();
        system::stay_behind(&mut builder);
        Self::made(builder)
    }

    /// The loop `builder` makes.
    fn made(mut builder: EventLoopBuilder<()>) -> Result<Self, WindowError> {
        let event_loop = builder.build().map_err(|error| system_refused(&error))?;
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

    fn floats_children(&self) -> bool {
        // The numbers of the buttons say the session: Wayland alone gives the codes of evdev.
        system::FLOATS_CHILDREN && self.buttons != ButtonNumbers::Evdev
    }

    fn hides_windows(&self) -> bool {
        self.buttons != ButtonNumbers::Evdev
    }

    fn takes_close_away(&self) -> bool {
        system::TAKES_CLOSE_AWAY
    }

    fn run(self: Box<Self>, host: &mut dyn PumpHost) -> Result<(), WindowError> {
        let mut app = App {
            host,
            windows: HashMap::new(),
            buttons: self.buttons,
            posed: None,
            levels: ChildLevels::default(),
            watch: SystemWatch::new(Arc::clone(&self.waker)),
            layout: system::Layout::default(),
            signs: KeySigns::UNKNOWN,
            #[cfg(any(test, all(feature = "conformance", debug_assertions)))]
            probe: Arc::clone(&self.probe),
        };
        self.event_loop.run_app(&mut app).map_err(|error| {
            WindowError::new(
                codes::LOOP_FAILED,
                t3dd_base::message!(
                    "the loop of winit left on a fault: {error}",
                    error = without_source(&error.to_string()).to_owned()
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
    /// Whether it is maximised, as last told by the system.
    maximized: bool,
    /// Whether it is asked shown: the system may hide it meanwhile (`away`).
    shown: bool,
    /// Whether it was left on a virtual desktop that is not the one shown, where the menus over it are
    /// hidden with it (`SystemWatch`).
    away: bool,
    /// Whether the header of the window took the press of the main button now down: its release
    /// goes to no one either.
    press_taken: bool,
    /// The window it is a child of.
    parent: Option<winit::window::WindowId>,
    /// Whether it is a menu or a tooltip.
    floats: bool,
    /// Whether it was put elsewhere, and the system says nothing of it (`system::FLOATING_UNMANAGED`).
    place_untold: bool,
    /// Whether a text its method of input gave was the last of a composition, none begun since
    /// (`system::CHOICE_LOSES_A_KEY`).
    text_given: bool,
    /// Whether it was made for the person to resize.
    resizes: bool,
    /// What the person may do of it, as last written.
    rights: WindowRights,
}

impl Entry {
    /// Writes what the person may do of the window, `rights`, when it changed; one over another keeps the
    /// buttons it was made with. Whether it did.
    fn follow_rights(&mut self, rights: WindowRights) -> bool {
        if self.parent.is_some() || self.rights == rights {
            return false;
        }
        self.rights = rights;
        let resizes = self.resizes && rights.resize;
        self.window.set_resizable(resizes);
        // Without a frame, a window of a fixed size has no button that maximises (`under_own_header`).
        let maximizes = rights.maximize && (resizes || self.window.is_decorated());
        let mut buttons = WindowButtons::empty();
        buttons.set(WindowButtons::CLOSE, rights.close);
        buttons.set(WindowButtons::MINIMIZE, rights.minimize);
        buttons.set(WindowButtons::MAXIMIZE, maximizes);
        self.window.set_enabled_buttons(buttons);
        true
    }

    /// Opens the method of input again after a text it gave, when none is composed since. A text chosen
    /// by the mouse comes outside any key, and winit 0.30.13 then takes the next key for one of the
    /// method of input, and loses it (its request 4650); closed then open, it forgets it.
    fn hear_the_next_key(&mut self) {
        if core::mem::take(&mut self.text_given) {
            self.window.set_ime_allowed(false);
            self.window.set_ime_allowed(true);
        }
    }
}

impl HeaderWindow for Entry {
    fn handle(&self) -> Option<raw_window_handle::WindowHandle<'_>> {
        use raw_window_handle::HasWindowHandle as _;
        self.window.window_handle().ok()
    }

    fn keep_alive(&self) -> Option<WindowKeepAlive> {
        // The hold is a clone of the main thread's: the window of the system is destroyed when the
        // last of them goes.
        let held: Arc<dyn HeldWindow> = Arc::clone(&self.window) as Arc<dyn HeldWindow>;
        Some(WindowKeepAlive::new(held))
    }

    fn scale(&self) -> f64 {
        self.window.scale_factor()
    }

    fn full_screen(&self) -> bool {
        self.window.fullscreen().is_some()
    }

    fn ask_full_screen(&self) {
        if self.window.fullscreen().is_none() {
            self.window
                .set_fullscreen(Some(Fullscreen::Borderless(None)));
        }
    }

    fn maximized(&self) -> bool {
        self.window.is_maximized()
    }

    fn display(&self) -> Option<DisplayKey> {
        self.window
            .current_monitor()
            .map(|monitor| key_of(&monitor))
    }

    fn size_px(&self) -> Option<[u32; PAIR_PARTS]> {
        Some([self.size.width, self.size.height])
    }

    fn focused(&self) -> bool {
        self.focused
    }

    fn resizable(&self) -> bool {
        self.window.is_resizable()
    }

    fn allows(&self, button: WindowButton) -> bool {
        match button {
            WindowButton::Close => self.rights.close,
            WindowButton::Minimize => self.rights.minimize,
            WindowButton::Maximize => self.rights.maximize,
        }
    }

    fn dark(&self) -> Option<bool> {
        self.window.theme().map(|theme| theme == Theme::Dark)
    }

    fn has_menu(&self) -> Option<bool> {
        system::has_window_menu(&self.window)
    }

    fn pointer_px(&self) -> Option<[f64; PAIR_PARTS]> {
        system::pointer_px(&self.window)
    }

    fn pointer_and_corner_px(&self) -> Option<[[i32; PAIR_PARTS]; PAIR_PARTS]> {
        system::pointer_and_corner_px(&self.window)
    }
}

/// The refusal of a system without a menu of a window: Windows always has one.
#[cfg(not(target_os = "windows"))]
fn no_window_menu(why: &'static str) -> WindowError {
    WindowError::new(
        codes::MENU_UNAVAILABLE,
        t3dd_base::message!("no menu of the window to open: {why}", why = why;
            hint = "its entries are the commands of the window: window.set"),
    )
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
    /// The level of the children, written again as the focus comes and goes, and only then.
    levels: ChildLevels,
    /// What the loop of winit does not say of the windows.
    watch: SystemWatch,
    /// The layout of the keyboard last seen, where the system says it.
    layout: system::Layout,
    /// What the keys type under it.
    signs: KeySigns,
    #[cfg(any(test, all(feature = "conformance", debug_assertions)))]
    probe: Arc<WaitProbe>,
}

/// The level of a child of the engine: over its parent while a window of the engine has the focus
/// (`front`), then under every ordinary window, so that it never covers another application nor a
/// dialog of the system. Never the ordinary level then: a window that enters a level may be put before
/// those already there (AppKit says so, and window managers of X11 do it), the application just
/// brought forward comprised.
fn child_level(front: bool) -> WindowLevel {
    if front {
        WindowLevel::AlwaysOnTop
    } else {
        WindowLevel::AlwaysOnBottom
    }
}

/// The level a child opens at. A menu or a tooltip asked while another application has the focus
/// opens over its parent all the same, which the person points at.
fn opening_level(front: bool, floats: bool) -> WindowLevel {
    if floats && !front {
        WindowLevel::Normal
    } else {
        child_level(front)
    }
}

/// What the level of the children follows.
#[derive(Default)]
struct ChildLevels {
    /// Whether they are over their parents: a window of the engine has the focus, or just lost it.
    front: bool,
    /// Whether a window took the focus or lost it since the last passage. A window that takes it may
    /// come over a child whose level the system wrote again meanwhile (its full screen).
    moved: bool,
    /// When they go down, the focus lost.
    lower_at: Option<Nanos>,
}

impl ChildLevels {
    /// The level to write now, if one, `front` saying whether a window of the engine has the focus. They
    /// go down once it is lost for `settles` (`window.focus_settle_ms`): the system takes the focus from
    /// a window, or closes it, some time before it gives it to the next one (X11), and the children
    /// would go under their parent and come back. The
    /// windows are looked at, never the events of the focus alone: a window destroyed with the focus
    /// loses it without one (X11).
    fn step(&mut self, front: bool, now: Nanos, settles: NanoDuration) -> Option<WindowLevel> {
        let moved = core::mem::take(&mut self.moved);
        if front {
            self.lower_at = None;
            let came = !core::mem::replace(&mut self.front, true);
            return (came || moved).then(|| child_level(true));
        }
        if !self.front {
            return None;
        }
        let at = *self.lower_at.get_or_insert(now.saturating_add(settles));
        if now < at {
            return None;
        }
        *self = Self::default();
        Some(child_level(false))
    }
}

/// The window of the manager the menu or the tooltip `entry` is over, through those it is over.
fn managed_under<'a>(windows: &'a Windows, entry: &Entry) -> Option<&'a Entry> {
    managed_from(windows, entry.parent?)
}

/// The window `id`, or the window of the manager it is over when it is a menu or a tooltip.
fn managed_from(windows: &Windows, id: winit::window::WindowId) -> Option<&Entry> {
    let mut under = windows.get(&id)?;
    // A window is never over itself: the shared code refuses it.
    while under.floats {
        under = windows.get(&under.parent?)?;
    }
    Some(under)
}

/// The menus and the tooltips of `windows`, each with every window of the manager under it, one pair
/// for each: one over a palette is over the window of that palette too.
fn floating_over(windows: &Windows) -> Vec<[&Window; PAIR_PARTS]> {
    let mut pairs = Vec::new();
    for entry in windows.values().filter(|entry| entry.floats) {
        let mut under = managed_under(windows, entry);
        while let Some(over) = under {
            pairs.push([&*entry.window, &*over.window]);
            under = managed_under(windows, over);
        }
    }
    pairs
}

/// The start of a length `size` centred in the length `length` that starts at `start`, in wide
/// numbers: a place past the numbers of the system stays at their end.
fn centred(start: i32, length: u32, size: u32) -> i32 {
    let at = i64::from(start) + ((i64::from(length) - i64::from(size)) >> 1);
    i32::try_from(at).unwrap_or(if at < 0 { i32::MIN } else { i32::MAX })
}

/// What a place is counted from: the inner area of a window, or a display, in its own pixels.
#[derive(Clone, Copy)]
struct Area {
    corner: PhysicalPosition<i32>,
    size: PhysicalSize<u32>,
    scale: f64,
}

/// Where `place` puts a window of `size`, in its own pixels at `scale`, on the desktop, counted from
/// `area`; `None` when the place asks one the system does not give. `in_points`: the
/// system places its windows in points (`system::DESKTOP_IN_POINTS`), the same for two displays of
/// different scales, which their pixels are not.
fn place_on_desktop(
    place: WindowPlace,
    size: PhysicalSize<u32>,
    scale: f64,
    area: Option<Area>,
    in_points: bool,
) -> Option<Position> {
    let from = |area: Area, at: PhysicalPosition<i32>| {
        if in_points {
            Position::Logical(at.to_logical(area.scale))
        } else {
            Position::Physical(at)
        }
    };
    match place {
        WindowPlace::Desktop([x, y]) => Some(PhysicalPosition::new(x, y).into()),
        WindowPlace::OnDisplay { at_px: [x, y], .. } | WindowPlace::InParent([x, y]) => {
            area.map(|area| {
                let (left, top) = (area.corner.x, area.corner.y);
                let at = PhysicalPosition::new(left.saturating_add(x), top.saturating_add(y));
                from(area, at)
            })
        }
        WindowPlace::CentredOnParent => area.map(|area| {
            // Its size in the pixels of its parent.
            let size = if in_points {
                size.to_logical::<f64>(scale).to_physical(area.scale)
            } else {
                size
            };
            let at = PhysicalPosition::new(
                centred(area.corner.x, area.size.width, size.width),
                centred(area.corner.y, area.size.height, size.height),
            );
            from(area, at)
        }),
    }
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

    /// Writes the level of the children again as the focus comes and goes (`ChildLevels`); nothing
    /// without a child.
    fn level_children(&mut self) {
        let front = self.windows.values().any(|entry| entry.focused);
        if self.windows.values().all(|entry| entry.parent.is_none()) {
            self.levels = ChildLevels {
                front,
                ..ChildLevels::default()
            };
            return;
        }
        let settles = self.host.client().map_or_else(
            || NanoDuration::from_millis(WindowBaseSettings::default().focus_settle_ms.into()),
            |client| client.focus_settle(),
        );
        let Some(level) = self.levels.step(front, self.host.now(), settles) else {
            return;
        };
        for child in self.windows.values().filter(|entry| entry.parent.is_some()) {
            write_level(&child.window, level);
        }
        if system::FLOATING_UNMANAGED {
            let floating = floating_over(&self.windows);
            system::stack_floating(&floating, level == WindowLevel::AlwaysOnTop);
            self.watch
                .stacked(&self.windows, level == WindowLevel::AlwaysOnTop);
        }
    }

    /// Hands the shared code what the loop of winit does not say of the windows. Allocates nothing while
    /// nothing changed.
    fn hear_watch(&mut self, event_loop: &ActiveEventLoop) {
        self.watch.follow(&self.windows);
        loop {
            let host = &*self.host;
            let follows = || {
                host.client().map_or_else(
                    || WindowBaseSettings::default().menus_follow_desktop,
                    |client| client.menus_follow_desktop(),
                )
            };
            let front = self.levels.front;
            let Some(event) = self.watch.next(&mut self.windows, front, follows) else {
                return;
            };
            self.hand(&event);
            if let PlatformEvent::Maximized { window, .. } = event {
                self.header(event_loop, window, HeaderMoment::Changed);
            }
        }
    }

    /// Writes what the project lets the person do of the windows (`window.allow_*`), then tells their
    /// headers. Allocates nothing while nothing changed.
    fn follow_rights(&mut self, event_loop: &ActiveEventLoop) {
        let Some(rights) = self.host.client().map(|client| client.rights()) else {
            return;
        };
        let entries = self.windows.iter_mut();
        let changed =
            entries.filter_map(|(id, entry)| entry.follow_rights(rights).then(|| native(*id)));
        for window in changed.collect::<Vec<_>>() {
            self.header(event_loop, window, HeaderMoment::Changed);
        }
    }

    /// Reads what every key types as the layout of the keyboard changed, where the system says it, and
    /// tells it. Allocates nothing while the layout stays.
    fn read_signs(&mut self) {
        if !system::layout_changed(&mut self.layout) {
            return;
        }
        let mut signs = KeySigns::UNKNOWN;
        for (key, place) in KEY_PLACES {
            if KeySigns::holds(*place)
                && let Some(typed) = system::sign_of(*key)
            {
                signs.learn(*place, &typed);
            }
        }
        if signs != self.signs {
            self.signs = signs;
            self.tell_signs();
        }
    }

    /// The key at `place` types `key`, no key held: told when it was not known so. It says the layout
    /// where the system does not, and one changed since it was last read.
    fn learn_sign(&mut self, place: Option<KeyPlace>, key: Option<&Key>) {
        if let (Some(place), Some(Key::Character(typed))) = (place, key)
            && self.signs.learn(place, typed)
        {
            self.tell_signs();
        }
    }

    /// Tells what the keys type.
    fn tell_signs(&mut self) {
        let signs = self.signs;
        self.hand(&PlatformEvent::KeySigns { signs: &signs });
    }

    /// Whether the window `id` is maximised, where the system says it as the size or the place
    /// changes; `None` elsewhere, and for one minimised, which is maximised again, or not, as it
    /// comes back.
    fn read_maximized(&mut self, id: winit::window::WindowId) -> Option<bool> {
        // Under X11 the server would be asked at each step of a size: the manager says it apart
        // (`SystemWatch`).
        if self.buttons == ButtonNumbers::X11 {
            return None;
        }
        let entry = self.windows.get_mut(&id).filter(|entry| !entry.minimized)?;
        let maximized = system::maximized(&entry.window)?;
        entry.maximized = maximized;
        Some(maximized)
    }

    /// Tells the windows out of sight minimised, or given back, since the last turn, where the system does
    /// not (`system::MINIMIZES_UNTOLD`). Allocates nothing while nothing changed.
    fn tell_minimized(&mut self) {
        let changed = self.windows.iter_mut().filter_map(|(id, entry)| {
            let now = entry.window.is_minimized()?;
            let told = minimized_untold(entry.minimized, now, || system::occluded(&entry.window));
            told.then(|| {
                entry.minimized = now;
                (native(*id), now)
            })
        });
        for (window, minimized) in changed.collect::<Vec<_>>() {
            self.hand(&PlatformEvent::Minimized { window, minimized });
        }
    }

    /// Tells where the menus and the tooltips just placed are, where the system does not
    /// (`system::FLOATING_UNMANAGED`). Allocates nothing without one.
    fn tell_places(&mut self) {
        let moved = self.windows.iter_mut().filter_map(|(id, entry)| {
            let at = core::mem::take(&mut entry.place_untold)
                .then(|| entry.window.outer_position().ok())
                .flatten()?;
            Some((native(*id), [at.x, at.y]))
        });
        for (window, position_px) in moved.collect::<Vec<_>>() {
            self.hand(&PlatformEvent::Moved {
                window,
                position_px,
            });
        }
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
                front: self.levels.front,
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
                front: self.levels.front,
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
                    front: self.levels.front,
                },
                window,
            );
        let press_was_taken = self
            .windows
            .get_mut(&winit_id(window))
            .is_some_and(|entry| core::mem::replace(&mut entry.press_taken, taken));
        if !down && press_was_taken {
            self.host.header_released(
                &mut Natives {
                    event_loop,
                    windows: &mut self.windows,
                    front: self.levels.front,
                },
                window,
            );
        }
        if down { taken } else { press_was_taken }
    }

    /// Whether the header of `window` keeps this press or release of the second button.
    fn header_keeps_second(
        &mut self,
        event_loop: &ActiveEventLoop,
        window: NativeWindowId,
        down: bool,
    ) -> bool {
        self.host.header_second(
            &mut Natives {
                event_loop,
                windows: &mut self.windows,
                front: self.levels.front,
            },
            window,
            down,
        )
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
                let place = match event.physical_key {
                    PhysicalKey::Code(code) => place_of(code),
                    PhysicalKey::Unidentified(_) => None,
                };
                if down && !is_synthetic {
                    self.learn_sign(place, system::typed_alone(&event).as_ref());
                }
                self.hand(&PlatformEvent::Key {
                    window,
                    code: place.map(KeyPlace::usage),
                    logical: logical_of(&event.logical_key),
                    down,
                    repeat: event.repeat,
                    synthetic: is_synthetic,
                });
                if down
                    && !is_synthetic
                    && let Some(text) = event.text.as_deref()
                {
                    self.hand(&PlatformEvent::Text { window, text });
                }
            }
            WindowEvent::ModifiersChanged(held) => self.hand(&PlatformEvent::Modifiers {
                window,
                held: modifiers_of(held.state()),
            }),
            WindowEvent::Ime(Ime::Commit(text)) => {
                if let Some(entry) = self.windows.get_mut(&id) {
                    entry.text_given = system::CHOICE_LOSES_A_KEY;
                }
                self.hand(&PlatformEvent::Text {
                    window,
                    text: &text,
                });
            }
            WindowEvent::Ime(Ime::Preedit(text, cursor)) => {
                if let Some(entry) = self.windows.get_mut(&id) {
                    entry.text_given &= text.is_empty();
                }
                self.hand(&PlatformEvent::Composition {
                    window,
                    text: &text,
                    cursor: cursor.map(|(start, end)| [start, end]),
                });
            }
            // A method of input that goes leaves no text being composed.
            WindowEvent::Ime(Ime::Disabled) => self.hand(&PlatformEvent::Composition {
                window,
                text: "",
                cursor: None,
            }),
            WindowEvent::MouseInput { state, button, .. } => {
                let down = state == ElementState::Pressed;
                let kept = match button {
                    MouseButton::Left => self.header_keeps(event_loop, window, down),
                    MouseButton::Right => self.header_keeps_second(event_loop, window, down),
                    MouseButton::Middle => self.host.header_middle(
                        &mut Natives {
                            event_loop,
                            windows: &mut self.windows,
                            front: self.levels.front,
                        },
                        window,
                        down,
                    ),
                    _ => false,
                };
                if kept {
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
            WindowEvent::Touch(touch) => {
                let phase = match touch.phase {
                    winit::event::TouchPhase::Started => t3dd_input::TouchPhase::Start,
                    winit::event::TouchPhase::Moved => t3dd_input::TouchPhase::Move,
                    winit::event::TouchPhase::Ended => t3dd_input::TouchPhase::End,
                    winit::event::TouchPhase::Cancelled => t3dd_input::TouchPhase::Cancel,
                };
                let position = [touch.location.x, touch.location.y];
                let kept = self.host.header_touch(
                    &mut Natives {
                        event_loop,
                        windows: &mut self.windows,
                        front: self.levels.front,
                    },
                    window,
                    touch.id,
                    phase,
                    position,
                );
                if kept {
                    return;
                }
                self.hand(&PlatformEvent::Touch {
                    window,
                    finger: touch.id,
                    phase,
                    position,
                    // The cast takes a pressure between 0 and 1 to its 32-bit value.
                    pressure: touch.force.map(|force| force.normalized() as f32),
                });
            }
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
                self.hand(&PlatformEvent::PointerMoved {
                    window,
                    position_px: [position.x, position.y],
                });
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
                self.hand(&PlatformEvent::PointerLeft { window });
            }
            WindowEvent::Focused(focused) => {
                self.levels.moved = true;
                let mut minimized = None;
                if let Some(entry) = self.windows.get_mut(&id) {
                    entry.focused = focused;
                    minimized = entry.window.is_minimized();
                    // As the loop takes it: the next size starts from it.
                    entry.minimized &= !focused || minimized == Some(true);
                    // Back with the focus, a cursor the engine holds comes back inside.
                    if focused
                        && let Some(target) = left_target(entry.held, entry.size, entry.last_inside)
                    {
                        let _refused = entry.window.set_cursor_position(target);
                    }
                }
                self.hand(&PlatformEvent::Focus {
                    window,
                    focused,
                    minimized,
                });
                let moment = if focused {
                    HeaderMoment::Changed
                } else {
                    HeaderMoment::FocusLost
                };
                self.header(event_loop, window, moment);
            }
            WindowEvent::Resized(size) => {
                let minimized = self.windows.get_mut(&id).map(|entry| {
                    let read = || entry.window.is_minimized();
                    entry.minimized = if cfg!(windows) {
                        // Minimised, a window without a frame keeps a size there; the read is free.
                        read().unwrap_or(entry.minimized)
                    } else {
                        minimized_after_resize(entry.size, size, entry.minimized, read)
                    };
                    entry.size = size;
                    entry.minimized
                });
                let maximized = self.read_maximized(id);
                self.hand(&PlatformEvent::Resized {
                    window,
                    size_px: [size.width, size.height],
                    minimized,
                    maximized,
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
            WindowEvent::ThemeChanged(theme) => {
                self.hand(&PlatformEvent::AppearanceChanged {
                    window,
                    dark: theme == Theme::Dark,
                });
                self.header(event_loop, window, HeaderMoment::Changed);
            }
            WindowEvent::RedrawRequested => {
                self.hand(&PlatformEvent::RedrawRequested { window });
            }
            WindowEvent::Moved(position) => {
                self.hand(&PlatformEvent::Moved {
                    window,
                    position_px: [position.x, position.y],
                });
                // One dragged off its place is maximised no longer, its size kept (macOS).
                if self.windows.get(&id).is_some_and(|entry| entry.maximized)
                    && self.read_maximized(id) == Some(false)
                {
                    self.hand(&PlatformEvent::Maximized {
                        window,
                        maximized: false,
                    });
                    self.header(event_loop, window, HeaderMoment::Changed);
                }
            }
            WindowEvent::Occluded(occluded) => {
                let minimized = self.windows.get_mut(&id).and_then(|entry| {
                    // One in sight is not, though the system may say so as it opens again: kept, the
                    // next change of size would say it.
                    let minimized = entry.window.is_minimized().map(|on| on && occluded);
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
            WindowEvent::DroppedFile(path) => {
                self.hand(&PlatformEvent::FileDropped {
                    window,
                    path: &path,
                });
            }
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
        // Before the requests, which are answered from it.
        if system::MINIMIZES_UNTOLD {
            self.tell_minimized();
        }
        // Before them too: the turn they play writes the menus again, and nothing else wakes the loop.
        self.read_signs();
        // The requests first: (a) and (b) of the order of a passage.
        self.host.take_requests(&mut Natives {
            event_loop,
            windows: &mut self.windows,
            front: self.levels.front,
        });
        if system::FLOATING_UNMANAGED {
            self.tell_places();
        }
        self.follow_rights(event_loop);
        self.hear_watch(event_loop);
        if system::LEVEL_KEEPS_CHILDREN {
            self.level_children();
        }
        // Here, past the key that may have given the text: winit is done with it.
        if system::CHOICE_LOSES_A_KEY {
            self.windows.values_mut().for_each(Entry::hear_the_next_key);
        }
        if self.host.leave_asked() {
            // winit closes every window of the application as it ends, those of AppKit comprised. Here alone,
            // at its true end: a window closed while the loop goes on is freed as its owner meant. And at
            // each turn until it ends: a menu of the bar held open makes it turn on.
            system::closes_free_no_window();
            event_loop.exit();
            // Under Windows winit still waits for a message after this call, before it reads the exit: for
            // minutes when none comes. Elsewhere the wait stays: under macOS the loop turns on while a menu
            // of the bar is held open, and would turn without a rest.
            if cfg!(windows) {
                event_loop.set_control_flow(ControlFlow::Poll);
            }
            return;
        }
        // (c): the time read again only now, the wait written only when it changed.
        let due = [self.host.next_turn_due(), self.levels.lower_at]
            .into_iter()
            .flatten()
            .min();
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
            front: self.levels.front,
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

/// Whether the state minimised `now` of a window is to be told, `known` as last read. One in sight is
/// not minimised, though the system may say so as it opens: `occluded` is asked then alone.
fn minimized_untold(known: bool, now: bool, occluded: impl FnOnce() -> Option<bool>) -> bool {
    now != known && (!now || occluded() == Some(true))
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
    /// Whether the children are over their parents (`ChildLevels::front`).
    front: bool,
}

/// Writes the level `level` of the child `window`. A full screen is left alone where it has a level of
/// its own; elsewhere it goes down to the ordinary level alone, for what is on its display is not over
/// it.
fn write_level(window: &Window, level: WindowLevel) {
    let level = match (window.fullscreen(), level) {
        (Some(_), _) if system::FULL_SCREEN_HAS_ITS_LEVEL => return,
        (Some(_), WindowLevel::AlwaysOnBottom) => WindowLevel::Normal,
        _ => level,
    };
    window.set_window_level(level);
}

impl Natives<'_> {
    /// Ties the menu or the tooltip `id` to the window it is over, where nothing else does
    /// (`system::FLOATING_UNMANAGED`).
    fn tie(&self, id: winit::window::WindowId) {
        if system::FLOATING_UNMANAGED
            && let Some(child) = self.windows.get(&id).filter(|entry| entry.floats)
            && let Some(over) = child.parent.and_then(|parent| self.windows.get(&parent))
        {
            system::tie_floating(&child.window, &over.window);
        }
    }

    /// Whether a window of the engine has the focus, or just lost it: a child shown between two of them
    /// opens over its parent.
    fn is_front(&self) -> bool {
        self.front || self.windows.values().any(|entry| entry.focused)
    }

    /// The window `id`; refused when winit no longer holds it.
    fn open_window(&self, id: NativeWindowId) -> Result<&Window, WindowError> {
        self.windows
            .get(&winit_id(id))
            .map(|entry| &*entry.window)
            .ok_or_else(|| system_refused(&"the window is no longer open"))
    }

    /// The inner area of the window `id` on the desktop; `None` where the system does not say it
    /// (Wayland) or for a window it no longer holds.
    fn inner_area(&self, id: winit::window::WindowId) -> Option<Area> {
        let window = &self.windows.get(&id)?.window;
        Some(Area {
            corner: window.inner_position().ok()?,
            size: window.inner_size(),
            scale: window.scale_factor(),
        })
    }

    /// What `place` is counted from, for a child of `parent`.
    fn area_of(&self, place: WindowPlace, parent: Option<winit::window::WindowId>) -> Option<Area> {
        match place {
            WindowPlace::OnDisplay { display, .. } => {
                self.monitor(Some(display)).map(|monitor| Area {
                    corner: monitor.position(),
                    size: monitor.size(),
                    scale: monitor.scale_factor(),
                })
            }
            WindowPlace::Desktop(_) => None,
            WindowPlace::InParent(_) | WindowPlace::CentredOnParent => {
                parent.and_then(|parent| self.inner_area(parent))
            }
        }
    }

    /// Where `place` puts `window`, a child of `parent`, as it is now.
    fn place_of_window(
        &self,
        place: WindowPlace,
        window: &Window,
        parent: Option<winit::window::WindowId>,
    ) -> Option<Position> {
        place_on_desktop(
            place,
            window.outer_size(),
            window.scale_factor(),
            self.area_of(place, parent),
            system::DESKTOP_IN_POINTS,
        )
    }

    /// The attributes of a window asked by `spec`, a child of `parent`, `attributes` before.
    fn placed(
        &self,
        mut attributes: WindowAttributes,
        spec: &WindowSpec,
        parent: Option<winit::window::WindowId>,
    ) -> WindowAttributes {
        let placement = &spec.placement;
        // One over a window left on another desktop is shown with it, as in `change`.
        let away = placement.floats()
            && parent
                .and_then(|parent| managed_from(self.windows, parent))
                .is_some_and(|under| under.away);
        attributes = attributes
            .with_visible(placement.visible && !away)
            .with_resizable(placement.resizable)
            .with_transparent(placement.transparent)
            .with_active(placement.active);
        if let Some([width, height]) = placement.least_size_px {
            attributes = attributes.with_min_inner_size(PhysicalSize::new(width, height));
        }
        if let Some(dark) = placement.dark {
            attributes = attributes.with_theme(Some(if dark { Theme::Dark } else { Theme::Light }));
        }
        if let Some(at) = placement.place.and_then(|place| {
            let area = self.area_of(place, parent);
            let [width, height] = spec.size_px.unwrap_or_default();
            // Its display is not known yet: taken at the scale of what its place is counted from.
            let scale = area.map_or(1.0, |area| area.scale);
            let size = PhysicalSize::new(width, height);
            place_on_desktop(place, size, scale, area, system::DESKTOP_IN_POINTS)
        }) {
            attributes = attributes.with_position(at);
        }
        let Some(child) = placement.child else {
            return attributes;
        };
        if system::LEVEL_KEEPS_CHILDREN {
            let level = opening_level(self.is_front(), child.role.floats());
            attributes = attributes.with_window_level(level);
        }
        if child.role.floats() {
            attributes = attributes
                .with_decorations(false)
                .with_resizable(false)
                .with_active(false);
        }
        if child.role == ChildRole::Palette && !placement.resizable {
            attributes = attributes.with_enabled_buttons(WindowButtons::CLOSE);
        }
        let parent = parent.and_then(|parent| self.windows.get(&parent));
        system::under_parent(attributes, parent.map(|entry| &*entry.window), child.role)
    }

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
    fn create(
        &mut self,
        spec: &WindowSpec,
        parent: Option<NativeWindowId>,
    ) -> Result<NativeCreated, WindowError> {
        let parent = parent.map(winit_id);
        let mut attributes = Window::default_attributes()
            .with_title(&*spec.title)
            .with_decorations(spec.decorations);
        if let Some([width, height]) = spec.size_px {
            attributes = attributes.with_inner_size(PhysicalSize::new(width, height));
        }
        attributes = attributes.with_fullscreen(self.fullscreen(spec.mode, None)?);
        attributes = self.placed(attributes, spec, parent);
        // Where no line serves it, this header is refused before any window is asked.
        if spec.header == WindowHeader::Own {
            attributes = system::under_own_header(attributes);
        }
        let window = self
            .event_loop
            .create_window(attributes)
            .map_err(|error| system_refused(&error))?;
        // Asked again where it is, or it would open at half or at twice its size. Both sides differ
        // then: one alone is the limit of the display, kept. winit tells the change of scale of Windows
        // after this, and leaves the size then.
        if system::SIZED_BEFORE_PLACED
            && spec.mode == WindowMode::Windowed
            && let Some([width, height]) = spec.size_px
        {
            let made = window.inner_size();
            if made.width != width && made.height != height {
                // The size the system gives is read below.
                let _given = window.request_inner_size(PhysicalSize::new(width, height));
            }
        }
        // macOS opens a window by the corner of its inner area: put by the one of its frame, which the
        // place names, now that its bar and its scale are known.
        if system::DESKTOP_IN_POINTS
            && spec.mode == WindowMode::Windowed
            && let Some(place) = spec.placement.place
            && let Some(at) = self.place_of_window(place, &window, parent)
        {
            window.set_outer_position(at);
        }
        window.set_ime_allowed(spec.ime);
        if let Some(child) = spec.placement.child
            && child.role == ChildRole::Tooltip
        {
            // A system that keeps the pointer on it lets it be seen all the same.
            let _refused = window.set_cursor_hittest(false);
        }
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
            own_close: false,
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
                maximized: false,
                shown: spec.placement.visible,
                away: false,
                press_taken: false,
                parent,
                floats: spec.placement.floats(),
                place_untold: false,
                text_given: false,
                resizes: spec.placement.resizable,
                rights: WindowRights::ALL,
            },
        );
        self.tie(id);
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
        let placed = match *change {
            WindowChange::Place(place) => self
                .windows
                .get(&key)
                .and_then(|entry| self.place_of_window(place, &entry.window, entry.parent)),
            _ => None,
        };
        let level = match *change {
            WindowChange::Visible(true) if system::LEVEL_KEEPS_CHILDREN => self
                .windows
                .get(&key)
                .filter(|entry| entry.parent.is_some())
                .map(|entry| opening_level(self.is_front(), entry.floats)),
            _ => None,
        };
        // Shown with the window it is over, once that one's desktop is shown again.
        let away = self
            .windows
            .get(&key)
            .filter(|entry| entry.floats)
            .and_then(|entry| managed_under(self.windows, entry))
            .is_some_and(|under| under.away);
        let Some(entry) = self.windows.get_mut(&key) else {
            // A window winit no longer holds: nothing applied, nothing written as applied.
            return Err(system_refused(&"the window is no longer open"));
        };
        entry.place_untold |= system::FLOATING_UNMANAGED
            && entry.floats
            && matches!(change, WindowChange::Position(_) | WindowChange::Place(_));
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
            WindowChange::Place(WindowPlace::InParent(_) | WindowPlace::CentredOnParent)
                if entry.parent.is_none() =>
            {
                return Err(system_refused(
                    &"the window is over no other: count its place from the desktop or a display",
                ));
            }
            WindowChange::Place(_) => window.set_outer_position(placed.ok_or_else(|| {
                system_refused(&"the system says neither where its windows are nor that display")
            })?),
            WindowChange::LeastSize(least) => window
                .set_min_inner_size(least.map(|[width, height]| PhysicalSize::new(width, height))),
            WindowChange::CompositionArea {
                position_px: [x, y],
                size_px: [width, height],
            } => window.set_ime_cursor_area(
                PhysicalPosition::new(*x, *y),
                PhysicalSize::new(*width, *height),
            ),
            WindowChange::DocumentEdited(on) => system::document_edited(window, *on),
            WindowChange::Mode(_) => window.set_fullscreen(fullscreen),
            WindowChange::Cursor(mode) => {
                entry.held = set_cursor(window, *mode)?;
                entry.last_inside = None;
            }
            WindowChange::CursorIcon(icon) => window.set_cursor(icon_of(*icon)),
            WindowChange::Ime(on) => {
                window.set_ime_allowed(*on);
                entry.text_given &= *on;
            }
            WindowChange::Decorations(on) => window.set_decorations(*on),
            WindowChange::Visible(on) => {
                window.set_visible(*on && !away);
                entry.shown = *on;
                // X11 may drop the level of a window it does not show.
                if let Some(level) = level {
                    write_level(window, level);
                }
            }
            WindowChange::Minimized(on) => window.set_minimized(*on),
            WindowChange::Maximized(on) => window.set_maximized(*on),
            WindowChange::Focus => window.focus_window(),
            WindowChange::Attention(kind) => window.request_user_attention(Some(match kind {
                AttentionKind::Informational => UserAttentionType::Informational,
                AttentionKind::Critical => UserAttentionType::Critical,
            })),
            WindowChange::PassesPointer(on) => window
                .set_cursor_hittest(!on)
                .map_err(|error| system_refused(&error))?,
            // The shared code applies these two itself.
            WindowChange::Over(_) | WindowChange::Surface(_) => {}
        }
        Ok(())
    }

    /// By the level of the child where it alone keeps it over its parent; elsewhere the system ties the
    /// two as the child is made, then through the line of the headers.
    fn put_over(&mut self, id: NativeWindowId, parent: NativeWindowId, tied: bool) -> bool {
        if !(tied || system::LEVEL_KEEPS_CHILDREN) {
            return false;
        }
        let front = self.is_front();
        let Some(entry) = self.windows.get_mut(&winit_id(id)) else {
            return false;
        };
        let parent = Some(winit_id(parent));
        let moved = core::mem::replace(&mut entry.parent, parent) != parent;
        if system::LEVEL_KEEPS_CHILDREN {
            // The line of the headers may show it in place of `change`, which writes the level.
            write_level(&entry.window, opening_level(front, entry.floats));
        }
        if moved {
            self.tie(winit_id(id));
        }
        true
    }

    fn destroy(&mut self, id: NativeWindowId) {
        // The main thread's hold dropped here, on the main thread.
        self.windows.remove(&winit_id(id));
    }

    fn keep_alive(&mut self, id: NativeWindowId) -> Option<WindowKeepAlive> {
        // For a surface: the loop makes the main thread its last holder.
        self.windows.get(&winit_id(id))?.keep_alive()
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

    fn hear_motions(&mut self, on: bool) {
        let heard = if on {
            DeviceEvents::default()
        } else {
            DeviceEvents::Never
        };
        self.event_loop.listen_device_events(heard);
    }

    fn occluded(&mut self, id: NativeWindowId) -> Option<bool> {
        system::occluded(&self.windows.get(&winit_id(id))?.window)
    }

    fn minimized(&mut self, id: NativeWindowId) -> Option<bool> {
        self.windows.get(&winit_id(id))?.window.is_minimized()
    }

    fn frame_of(&mut self, id: NativeWindowId) -> Option<WindowFrame> {
        let window = &self.windows.get(&winit_id(id))?.window;
        let (inner, outer) = (window.inner_position().ok()?, window.outer_position().ok()?);
        let size = window.outer_size();
        Some(WindowFrame {
            inner_px: [inner.x, inner.y],
            outer_px: [outer.x, outer.y],
            outer_size_px: [size.width, size.height],
        })
    }

    fn place_of(&mut self, id: NativeWindowId) -> Option<WindowPlace> {
        let entry = self.windows.get(&winit_id(id))?;
        let window = &entry.window;
        // Where the system puts it meanwhile is no place to open it at again.
        if entry.minimized
            || window.fullscreen().is_some()
            || system::maximized(window) == Some(true)
        {
            return None;
        }
        let (monitor, outer) = (window.current_monitor()?, window.outer_position().ok()?);
        let from = monitor.position();
        Some(WindowPlace::OnDisplay {
            display: key_of(&monitor),
            at_px: [
                outer.x.saturating_sub(from.x),
                outer.y.saturating_sub(from.y),
            ],
        })
    }

    fn drag(&mut self, id: NativeWindowId) -> Result<(), WindowError> {
        self.open_window(id)?
            .drag_window()
            .map_err(|error| system_refused(&error))
    }

    fn drag_edge(&mut self, id: NativeWindowId, edge: WindowEdge) -> Result<(), WindowError> {
        self.open_window(id)?
            .drag_resize_window(match edge {
                WindowEdge::North => ResizeDirection::North,
                WindowEdge::South => ResizeDirection::South,
                WindowEdge::East => ResizeDirection::East,
                WindowEdge::West => ResizeDirection::West,
                WindowEdge::NorthEast => ResizeDirection::NorthEast,
                WindowEdge::NorthWest => ResizeDirection::NorthWest,
                WindowEdge::SouthEast => ResizeDirection::SouthEast,
                WindowEdge::SouthWest => ResizeDirection::SouthWest,
            })
            .map_err(|error| system_refused(&error))
    }

    fn window_menu(
        &mut self,
        id: NativeWindowId,
        at_px: [f64; PAIR_PARTS],
    ) -> Result<(), WindowError> {
        system::window_menu(self.open_window(id)?, at_px)
    }

    fn lower(&mut self, id: NativeWindowId) -> Result<(), WindowError> {
        system::lower(self.open_window(id)?)
    }

    fn window_menu_on_release(&self) -> bool {
        system::menu_on_release(self.event_loop)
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
        CursorIcon::ColResize => Shape::ColResize,
        CursorIcon::RowResize => Shape::RowResize,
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
fn read_displays(event_loop: &ActiveEventLoop, out: &mut DisplayTable) -> DisplayReadOutcome {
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
fn key_of(monitor: &MonitorHandle) -> DisplayKey {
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

/// Writes the place of each key of winit, one jump at a key, from the one list of the places, and,
/// for the tests, its list.
macro_rules! places {
    ($($key:ident,)*) => {
        /// The place of a key of winit; none without a usage on the page of the keyboard of HID.
        const fn place_of(key: KeyCode) -> Option<KeyPlace> {
            match key {
                $(KeyCode::$key => Some(KeyPlace::$key),)*
                _ => None,
            }
        }

        /// The table of `place_of`, as a list.
        const KEY_PLACES: &[(KeyCode, KeyPlace)] = &[$((KeyCode::$key, KeyPlace::$key),)*];
    };
}

with_key_places!(places);

/// Writes the key of a name of each of winit an interface reads, from the one list of their names.
macro_rules! named {
    ($($key:ident,)*) => {
        /// The key of a name of winit an interface reads; none for the others.
        const fn named_of(key: winit::keyboard::NamedKey) -> Option<NamedKey> {
            match key {
                $(winit::keyboard::NamedKey::$key => Some(NamedKey::$key),)*
                _ => None,
            }
        }
    };
}

with_named_keys!(named);

/// The meaning of a key of winit under the layout of the keyboard, its sign borrowed: nothing
/// allocated.
fn logical_of(key: &Key) -> LogicalKey<'_> {
    match key {
        Key::Named(name) => named_of(*name).map_or(LogicalKey::Unknown, LogicalKey::Named),
        Key::Character(sign) => LogicalKey::Sign(sign.as_str()),
        Key::Dead(accent) => LogicalKey::Dead(*accent),
        Key::Unidentified(_) => LogicalKey::Unknown,
    }
}

/// The keys held winit gives, either side of the keyboard.
fn modifiers_of(held: ModifiersState) -> KeyModifiers {
    KeyModifiers::NONE
        .with(KeyModifiers::SHIFT, held.shift_key())
        .with(KeyModifiers::CONTROL, held.control_key())
        .with(KeyModifiers::ALT, held.alt_key())
        .with(KeyModifiers::SUPER, held.super_key())
}

#[cfg(test)]
mod tests {
    use t3dd_base::{NanoDuration, Nanos};
    use winit::dpi::{LogicalPosition, PhysicalPosition, PhysicalSize, Position};
    use winit::event::MouseButton;
    use winit::keyboard::{Key, KeyCode, ModifiersState, NamedKey as Named, NativeKey};
    use winit::window::WindowLevel;

    use super::{
        Area, ButtonNumbers, ChildLevels, Held, KEY_PLACES, button_of, child_level, cursor_steps,
        held_of, held_target, key_from, left_target, logical_of, minimized_after_resize,
        minimized_untold, modifiers_of, opening_level, place_of, place_on_desktop, system_refused,
    };
    use crate::client::WindowPlace;
    use crate::cursor::{CursorGrab, CursorMode, cursor_plan};
    use crate::display::DisplayKey;
    use crate::keys::{KeyModifiers, LogicalKey, NamedKey};

    /// winit writes the file of its source before the reason of the system: a folder of the machine that
    /// built the program, which `window.get` would say to anyone. Fault seen failing: the reason handed as
    /// winit says it.
    #[test]
    fn a_refusal_says_no_folder_of_the_machine_that_built_it() {
        for (said, reason) in [
            (
                "os error at /build/winit/src/window.rs:12: no room: 3",
                "no room: 3",
            ),
            ("os error at C:\\build: a\\window.rs:12: no room", "no room"),
            ("no display", "no display"),
        ] {
            let refused = system_refused(&said).0.message.to_string();
            assert_eq!(refused, format!("the window system refused: {reason}"));
        }
    }

    #[test]
    fn every_key_of_the_table_takes_a_distinct_usage_within_the_board() {
        let mut seen = Vec::with_capacity(KEY_PLACES.len());
        for (key, place) in KEY_PLACES {
            let usage = place.usage();
            assert!(usage < crate::translate::MOUSE_BUTTON_FIRST_CODE, "{key:?}");
            assert!(
                !seen.contains(&usage),
                "{key:?} takes a usage taken already"
            );
            assert_eq!(place_of(*key), Some(*place));
            seen.push(usage);
        }
        assert!(place_of(KeyCode::Fn).is_none());
    }

    /// The key right of the tabulation of a French keyboard types « a »: its sign comes from the
    /// layout, its place does not.
    #[test]
    fn a_key_says_its_sign_under_the_layout_and_its_name() {
        let sign = Key::Character("a".into());
        assert_eq!(logical_of(&sign), LogicalKey::Sign("a"));
        assert_eq!(
            logical_of(&Key::Named(Named::Enter)),
            LogicalKey::Named(NamedKey::Enter)
        );
        assert_eq!(
            logical_of(&Key::Dead(Some('^'))),
            LogicalKey::Dead(Some('^'))
        );
        // A name no interface reads, and a key the system does not say.
        assert_eq!(
            logical_of(&Key::Named(Named::BrowserBack)),
            LogicalKey::Unknown
        );
        assert_eq!(
            logical_of(&Key::Unidentified(NativeKey::Unidentified)),
            LogicalKey::Unknown
        );
    }

    #[test]
    fn the_keys_held_of_winit_keep_their_names() {
        let pairs = [
            (ModifiersState::SHIFT, KeyModifiers::SHIFT),
            (ModifiersState::CONTROL, KeyModifiers::CONTROL),
            (ModifiersState::ALT, KeyModifiers::ALT),
            (ModifiersState::SUPER, KeyModifiers::SUPER),
        ];
        for (given, read) in pairs {
            assert_eq!(modifiers_of(given), read);
        }
        assert_eq!(modifiers_of(ModifiersState::empty()), KeyModifiers::NONE);
    }

    #[test]
    fn a_child_is_placed_from_the_inner_area_of_its_parent() {
        let pixels = |x, y| Some(Position::Physical(PhysicalPosition::new(x, y)));
        let parent = Some(Area {
            corner: PhysicalPosition::new(-100, 50),
            size: PhysicalSize::new(800, 600),
            scale: 2.0,
        });
        let at = |place, width, parent| {
            place_on_desktop(place, PhysicalSize::new(width, 100), 1.0, parent, false)
        };
        assert_eq!(
            at(WindowPlace::InParent([10, 20]), 200, parent),
            pixels(-90, 70)
        );
        assert_eq!(
            at(WindowPlace::CentredOnParent, 200, parent),
            pixels(200, 300)
        );
        // Larger than its parent, it goes past it on both sides.
        assert_eq!(
            at(WindowPlace::CentredOnParent, 1000, parent),
            pixels(-200, 300)
        );
        // A system that does not say where the parent is places the child itself.
        assert_eq!(at(WindowPlace::InParent([10, 20]), 200, None), None);
        assert_eq!(at(WindowPlace::Desktop([1, 2]), 200, None), pixels(1, 2));
    }

    /// A desktop in points: a child of the scale 2 over a parent of the scale 1, on another display,
    /// is placed where the parent is, not at half of it.
    #[test]
    fn a_child_of_another_scale_is_placed_in_the_points_of_the_desktop() {
        let parent = Some(Area {
            corner: PhysicalPosition::new(2000, 100),
            size: PhysicalSize::new(800, 600),
            scale: 1.0,
        });
        let at = |place| place_on_desktop(place, PhysicalSize::new(400, 200), 2.0, parent, true);
        let points = |x, y| Some(Position::Logical(LogicalPosition::new(x, y)));
        assert_eq!(at(WindowPlace::InParent([10, 20])), points(2010.0, 120.0));
        // 200 points by 100 in the middle of 800 by 600.
        assert_eq!(at(WindowPlace::CentredOnParent), points(2300.0, 350.0));
        // Counted from a display, the same place again, whatever the scale the window opens at.
        let on_display = WindowPlace::OnDisplay {
            display: DisplayKey(1),
            at_px: [10, 20],
        };
        assert_eq!(at(on_display), points(2010.0, 120.0));
    }

    #[test]
    fn a_child_never_stays_over_another_application() {
        assert_eq!(child_level(true), WindowLevel::AlwaysOnTop);
        // Under the ordinary windows, not among them: a window that enters their level may cover them.
        assert_eq!(child_level(false), WindowLevel::AlwaysOnBottom);
    }

    #[test]
    fn the_children_go_down_once_the_focus_stays_away() {
        let top = Some(WindowLevel::AlwaysOnTop);
        let start = Nanos(1);
        let settles = NanoDuration::from_millis(40);
        let later = start.saturating_add(settles);
        let mut levels = ChildLevels::default();
        assert_eq!(
            levels.step(false, start, settles),
            None,
            "never in front: nothing"
        );
        assert_eq!(levels.step(true, start, settles), top);
        assert_eq!(levels.step(true, start, settles), None, "nothing moved");
        // From one window of the engine to another, a passage between the two: they stay.
        assert_eq!(levels.step(false, start, settles), None);
        assert_eq!(levels.lower_at, Some(later), "the loop is woken for it");
        levels.moved = true;
        assert_eq!(
            levels.step(true, start, settles),
            top,
            "written again over the window that took it"
        );
        assert_eq!(levels.lower_at, None);
        // To another application.
        assert_eq!(levels.step(false, start, settles), None);
        assert_eq!(
            levels.step(false, later, settles),
            Some(WindowLevel::AlwaysOnBottom)
        );
        assert_eq!(levels.step(false, later, settles), None);
        assert_eq!(levels.lower_at, None);
        // A person asks for no wait: they go down at once.
        assert_eq!(levels.step(true, later, settles), top);
        let none = NanoDuration::from_millis(0);
        let below = Some(WindowLevel::AlwaysOnBottom);
        assert_eq!(levels.step(false, later, none), below);
    }

    /// The person points at a window of the engine while another application has the focus.
    #[test]
    fn a_menu_opened_without_the_focus_is_not_under_its_parent() {
        assert_eq!(opening_level(false, true), WindowLevel::Normal);
        assert_eq!(opening_level(false, false), WindowLevel::AlwaysOnBottom);
        assert_eq!(opening_level(true, true), WindowLevel::AlwaysOnTop);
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

    /// Fault seen failing: one in sight told minimised as it opens.
    #[test]
    fn a_window_minimised_under_another_is_told_and_one_that_opens_is_not() {
        let not_asked = || -> Option<bool> { panic!("the sight is not asked") };
        assert!(minimized_untold(false, true, || Some(true)));
        assert!(!minimized_untold(false, true, || Some(false)), "it opens");
        assert!(!minimized_untold(false, true, || None));
        assert!(minimized_untold(true, false, not_asked), "given back");
        assert!(!minimized_untold(true, true, not_asked));
        assert!(!minimized_untold(false, false, not_asked));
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
