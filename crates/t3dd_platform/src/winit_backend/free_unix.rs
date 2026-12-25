//! What winit gives of the free systems of the Unix family (Linux, the BSD): the identity of a
//! display, whether the session is Wayland or X11, and what keeps a child over its parent.

use t3dd_math::PAIR_PARTS;
use winit::dpi::PhysicalPosition;
use winit::event_loop::{ActiveEventLoop, EventLoop, EventLoopBuilder};
use winit::monitor::MonitorHandle;
use winit::raw_window_handle::{HasWindowHandle as _, RawWindowHandle};
use winit::window::{Window, WindowAttributes};
use x11rb::connection::RequestConnection as _;
use x11rb::protocol::xproto::{AtomEnum, ClientMessageEvent, ConnectionExt as _, EventMask};

use super::{no_window_menu, system_refused};
use crate::backend::WindowError;
use crate::client::ChildRole;

/// Whether this system puts a window without a frame where it is asked, over another window: what a
/// menu or a tooltip needs. X11 does; a session of Wayland is told apart by the loop.
pub(super) const FLOATS_CHILDREN: bool = true;

/// Whether a full screen has a level of its own, which the engine leaves: X11 does not.
pub(super) const FULL_SCREEN_HAS_ITS_LEVEL: bool = false;

/// Whether a place on the desktop is in points: X11 places them in pixels, the same for every display.
pub(super) const DESKTOP_IN_POINTS: bool = false;

/// Whether a new window is sized at the scale of a first display, then put on its own: X11 scales it
/// once shown, and Wayland at its first configuration.
pub(super) const SIZED_BEFORE_PLACED: bool = false;

/// Whether the level of a child keeps it over its parent, written again by the engine as the focus
/// comes and goes (X11; Wayland takes no level).
pub(super) const LEVEL_KEEPS_CHILDREN: bool = true;

/// The identity of `monitor` the system gives: its number, under X11 as under Wayland (the same
/// call reads either).
pub(super) fn identity(monitor: &MonitorHandle) -> Option<u64> {
    use winit::platform::x11::MonitorHandleExtX11 as _;
    Some(u64::from(monitor.native_id()))
}

/// The attributes of a window whose header is the interface's: no frame of the system, whose buttons
/// the interface draws.
pub(super) fn under_own_header(attributes: WindowAttributes) -> WindowAttributes {
    attributes.with_decorations(false)
}

/// Whether the menu of a window opens as the button comes up: under X11, the window pressed holds the
/// pointer until then.
pub(super) fn menu_on_release(event_loop: &ActiveEventLoop) -> bool {
    use winit::platform::wayland::ActiveEventLoopExtWayland as _;
    !event_loop.is_wayland()
}

/// Opens the menu the manager of the windows has for `window`, at `at_px` of it. Under X11, winit has
/// no call for it: it is asked of the manager by the message GTK made, where the manager lists it.
///
/// # Errors
///
/// `window.menu_unavailable`: the manager has none; `window.system_refused`.
pub(super) fn window_menu(window: &Window, at_px: [f64; PAIR_PARTS]) -> Result<(), WindowError> {
    let Some(id) = x11_window(window) else {
        // The compositor opens it at the last press; one without a menu ignores the request, and says
        // so to winit alone.
        window.show_window_menu(PhysicalPosition::new(at_px[0], at_px[1]));
        return Ok(());
    };
    if x11_menu(id).map_err(|error| system_refused(&error))? {
        Ok(())
    } else {
        Err(no_window_menu("the manager of the windows has none"))
    }
}

/// The number of `window` under X11; none under Wayland.
fn x11_window(window: &Window) -> Option<u32> {
    match window.window_handle().ok()?.as_raw() {
        RawWindowHandle::Xlib(xlib) => u32::try_from(xlib.window).ok(),
        RawWindowHandle::Xcb(xcb) => Some(xcb.window.get()),
        _ => None,
    }
}

/// Where the pointer is in `window` now. X11 says nothing of a pointer that rests while its window
/// moves or changes its size, and winit has no call that asks it; a compositor of Wayland says it.
pub(super) fn pointer_px(window: &Window) -> Option<[f64; PAIR_PARTS]> {
    x11_pointer(x11_window(window)?).ok()
}

/// Asks the server where the pointer is in the window `window`, by a connection of its own, closed
/// after.
fn x11_pointer(window: u32) -> Result<[f64; PAIR_PARTS], Box<dyn core::error::Error>> {
    let (x11, _) = x11rb::connect(None)?;
    let place = x11.query_pointer(window)?.reply()?;
    Ok([place.win_x, place.win_y].map(f64::from))
}

/// Asks the menu of the window `window` where the pointer is, by a connection of its own, closed
/// after: whether the manager of the windows has one.
fn x11_menu(window: u32) -> Result<bool, Box<dyn core::error::Error>> {
    /// Fixed (format): what the manager supports, and the message that asks the menu.
    const SUPPORTED: &[u8] = b"_NET_SUPPORTED";
    const MENU: &[u8] = b"_GTK_SHOW_WINDOW_MENU";
    /// Fixed (format): the words of a message are of 32 bits.
    const WORD_BITS: u8 = 32;
    let (x11, _) = x11rb::connect(None)?;
    let atoms = [SUPPORTED, MENU].map(|name| x11.intern_atom(false, name));
    let [supported, menu] = atoms;
    let (supported, menu) = (supported?.reply()?.atom, menu?.reply()?.atom);
    let place = x11.query_pointer(window)?.reply()?;
    let words = u32::try_from(x11.maximum_request_bytes())?;
    let listed = x11
        .get_property(false, place.root, supported, AtomEnum::ATOM, 0, words)?
        .reply()?;
    if !listed
        .value32()
        .is_some_and(|mut listed| listed.any(|atom| atom == menu))
    {
        return Ok(false);
    }
    // The first word is the pointer that asks: 0, the manager takes the main one.
    let at = [place.root_x, place.root_y].map(|part| u32::try_from(part.max(0)));
    let [x, y] = at;
    let event = ClientMessageEvent::new(WORD_BITS, window, menu, [0, x?, y?, 0, 0]);
    let managers = EventMask::SUBSTRUCTURE_REDIRECT | EventMask::SUBSTRUCTURE_NOTIFY;
    x11.send_event(false, place.root, managers, event)?
        .check()?;
    Ok(true)
}

/// Whether the loop `event_loop` runs on Wayland rather than X11, read once.
pub(super) fn wayland_session(event_loop: &EventLoop<()>) -> Option<bool> {
    use winit::platform::wayland::EventLoopExtWayland as _;
    Some(event_loop.is_wayland())
}

/// No application is put before another as the loop starts: nothing to ask.
pub(super) fn stay_behind(_builder: &mut EventLoopBuilder<()>) {}

/// The attributes of a child under X11, where winit names no parent: its kind told to the manager
/// of windows; a menu and a tooltip out of its hands, so that it never frames them, moves them, nor
/// gives them the focus. Wayland reads none of it.
pub(super) fn under_parent(
    attributes: WindowAttributes,
    _parent: Option<&Window>,
    role: ChildRole,
) -> WindowAttributes {
    use winit::platform::x11::{WindowAttributesExtX11 as _, WindowType};
    let kind = match role {
        ChildRole::Palette => WindowType::Utility,
        ChildRole::Menu => WindowType::PopupMenu,
        ChildRole::Tooltip => WindowType::Tooltip,
    };
    attributes
        .with_x11_window_type(vec![kind])
        .with_override_redirect(role.floats())
}

/// Whether `window` is maximised.
pub(super) fn maximized(window: &Window) -> bool {
    window.is_maximized()
}

/// No mark of a document not saved on a window of this system: its title says it.
pub(super) fn document_edited(_window: &Window, _on: bool) {}
