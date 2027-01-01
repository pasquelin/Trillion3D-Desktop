//! What winit gives of the free systems of the Unix family (Linux, the BSD): the identity of a
//! display, whether the session is Wayland or X11, and what keeps a child over its parent.

use core::cell::RefCell;

use t3dd_math::PAIR_PARTS;
use winit::dpi::PhysicalPosition;
use winit::event::KeyEvent;
use winit::event_loop::{ActiveEventLoop, EventLoop, EventLoopBuilder};
use winit::keyboard::{Key, KeyCode};
use winit::monitor::MonitorHandle;
use winit::raw_window_handle::{HasWindowHandle as _, RawWindowHandle};
use winit::window::{Window, WindowAttributes};
use x11rb::connection::RequestConnection as _;
use x11rb::protocol::xproto::{
    AtomEnum, ClientMessageEvent, ConfigureWindowAux, ConnectionExt as _, EventMask, PropMode,
    StackMode,
};
use x11rb::rust_connection::RustConnection;
use x11rb::wrapper::ConnectionExt as _;

use super::{no_window_menu, system_refused};
use crate::backend::WindowError;
use crate::client::ChildRole;

/// Whether this system puts a window without a frame where it is asked, over another window: what a
/// menu or a tooltip needs. X11 does; a session of Wayland is told apart by the loop.
pub(super) const FLOATS_CHILDREN: bool = true;

/// Whether a full screen has a level of its own, which the engine leaves: X11 does not.
pub(super) const FULL_SCREEN_HAS_ITS_LEVEL: bool = false;

/// Whether winit takes the button that closes away from a window: `set_enabled_buttons` does nothing for
/// X11 nor Wayland.
pub(super) const TAKES_CLOSE_AWAY: bool = false;

/// Whether a place on the desktop is in points: X11 places them in pixels, the same for every display.
pub(super) const DESKTOP_IN_POINTS: bool = false;

/// Whether a new window is sized at the scale of a first display, then put on its own: X11 scales it
/// once shown, and Wayland at its first configuration.
pub(super) const SIZED_BEFORE_PLACED: bool = false;

/// Whether the level of a child keeps it over its parent, written again by the engine as the focus
/// comes and goes (X11; Wayland takes no level).
pub(super) const LEVEL_KEEPS_CHILDREN: bool = true;

/// Whether winit loses the key pressed after a text chosen by the mouse in the list of the method of
/// input: under macOS alone.
pub(super) const CHOICE_LOSES_A_KEY: bool = false;

/// Whether a window already out of sight is minimised, or given back, without a word of the system:
/// the engine then reads it at each turn of the loop. Under X11 its manager says it
/// (`SystemWatch`); Wayland says it to nobody.
pub(super) const MINIMIZES_UNTOLD: bool = false;

/// Whether the engine alone ties the menus and the tooltips to their parent, stacks them and says where
/// they went: under X11 they are out of the hands of the manager of the windows (`under_parent`), which
/// does it for the others. Wayland has none of them.
pub(super) const FLOATING_UNMANAGED: bool = true;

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
    if with_server(|x11| x11_menu(x11, id)).map_err(|error| system_refused(&error))? {
        Ok(())
    } else {
        Err(no_window_menu("the manager of the windows has none"))
    }
}

/// Whether the manager of the windows has a menu for `window`; `None` under Wayland, whose compositor
/// says it to no one, and where the server did not answer.
pub(super) fn has_window_menu(window: &Window) -> Option<bool> {
    let id = x11_window(window)?;
    with_server(|x11| {
        let place = x11.query_pointer(id)?.reply()?;
        Ok(menu_atom(x11, place.root)?.is_some())
    })
    .ok()
}

/// Puts `window` under every other window: asked of the server, which hands it to the manager.
///
/// # Errors
///
/// `window.system_refused`: Wayland lets no program do it, or the server refused.
pub(super) fn lower(window: &Window) -> Result<(), WindowError> {
    let id = x11_window(window)
        .ok_or_else(|| system_refused(&"Wayland puts no window under the others"))?;
    let under = ConfigureWindowAux::new().stack_mode(StackMode::BELOW);
    with_server(|x11| Ok(x11.configure_window(id, &under)?.check()?))
        .map_err(|error| system_refused(&error))
}

/// Fixed (format): the words of a message of X11 are of 32 bits.
pub(super) const WORD_BITS: u8 = 32;

/// The number of `window` under X11; none under Wayland.
pub(super) fn x11_window(window: &Window) -> Option<u32> {
    match window.window_handle().ok()?.as_raw() {
        RawWindowHandle::Xlib(xlib) => u32::try_from(xlib.window).ok(),
        RawWindowHandle::Xcb(xcb) => Some(xcb.window.get()),
        _ => None,
    }
}

/// Where the pointer is in `window` now. X11 says nothing of a pointer that rests while its window
/// moves or changes its size, and winit has no call that asks it; a compositor of Wayland says it.
pub(super) fn pointer_px(window: &Window) -> Option<[f64; PAIR_PARTS]> {
    let [at, _] = x11_pointer(x11_window(window)?).ok()?;
    Some(at.map(f64::from))
}

/// The same, then the corner of `window` on the desktop, both in one answer of the server: its manager
/// moves it some time after it is asked.
pub(super) fn pointer_and_corner_px(window: &Window) -> Option<[[i32; PAIR_PARTS]; PAIR_PARTS]> {
    x11_pointer(x11_window(window)?).ok()
}

/// What the server of X11 answers, or why it does not.
pub(super) type Asked<T> = Result<T, Box<dyn core::error::Error>>;

std::thread_local! {
    /// The server of X11, asked by the main thread for what winit does not say or do: kept from the first
    /// question, since each floating window that opens asks it.
    static SERVER: RefCell<Option<RustConnection>> = const { RefCell::new(None) };
}

/// Asks the server by the connection kept. One that fails is dropped: the next call makes another.
fn with_server<T>(ask: impl FnOnce(&RustConnection) -> Asked<T>) -> Asked<T> {
    SERVER.with_borrow_mut(|kept| {
        let x11 = match kept.take() {
            Some(x11) => x11,
            None => x11rb::connect(None)?.0,
        };
        let answer = ask(&x11)?;
        *kept = Some(x11);
        Ok(answer)
    })
}

/// Asks the server where the pointer is in the window `window`, then where its corner is.
fn x11_pointer(window: u32) -> Asked<[[i32; PAIR_PARTS]; PAIR_PARTS]> {
    let place = with_server(|x11| Ok(x11.query_pointer(window)?.reply()?))?;
    let [x, y] = [place.win_x, place.win_y].map(i32::from);
    let corner = [i32::from(place.root_x) - x, i32::from(place.root_y) - y];
    Ok([[x, y], corner])
}

/// The message that asks the menu of a window, where the manager of the windows of `root` lists it.
fn menu_atom(x11: &RustConnection, root: u32) -> Asked<Option<u32>> {
    /// Fixed (format): what the manager supports, and the message that asks the menu.
    const SUPPORTED: &[u8] = b"_NET_SUPPORTED";
    const MENU: &[u8] = b"_GTK_SHOW_WINDOW_MENU";
    let [supported, menu] = [SUPPORTED, MENU].map(|name| x11.intern_atom(false, name));
    let (supported, menu) = (supported?.reply()?.atom, menu?.reply()?.atom);
    let words = u32::try_from(x11.maximum_request_bytes())?;
    let listed = x11
        .get_property(false, root, supported, AtomEnum::ATOM, 0, words)?
        .reply()?;
    let has = listed
        .value32()
        .is_some_and(|mut listed| listed.any(|atom| atom == menu));
    Ok(has.then_some(menu))
}

/// Asks the menu of the window `window` where the pointer is: whether the manager of the windows has one.
fn x11_menu(x11: &RustConnection, window: u32) -> Asked<bool> {
    let place = x11.query_pointer(window)?.reply()?;
    let Some(menu) = menu_atom(x11, place.root)? else {
        return Ok(false);
    };
    // The first word is the pointer that asks: 0, the manager takes the main one.
    let [x, y] = [place.root_x, place.root_y].map(|part| u32::try_from(part.max(0)));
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

/// Says that the menu or the tooltip `window` is over `parent`, as a program does for a window its
/// manager does not see: what composes the screen reads it.
pub(super) fn tie_floating(window: &Window, parent: &Window) {
    let (Some(window), Some(parent)) = (x11_window(window), x11_window(parent)) else {
        return;
    };
    // Refused, it is over its parent all the same.
    let _refused = with_server(|x11| {
        let name = AtomEnum::WM_TRANSIENT_FOR;
        x11.change_property32(PropMode::REPLACE, window, name, AtomEnum::WINDOW, &[parent])?
            .check()?;
        Ok(())
    });
}

/// Stacks the menus and the tooltips `floating`, each given with each window of the manager under it, in
/// the order they are in: over every window while a window of the engine has the focus (`front`), else
/// just over the highest frame of those windows, under the program the person went to.
pub(super) fn stack_floating(floating: &[[&Window; PAIR_PARTS]], front: bool) {
    stack(floating, front, |_, _| Ok(true));
}

/// [`stack_floating`], once the windows of the screen changed place, when a window of the manager went
/// over a menu or a tooltip that is over it: it puts its windows in order after the engine did.
/// Those `lowered` as the person went to another program are just over their windows: put down before
/// the manager put a palette down, one would stay over that program. The others are left alone: they
/// opened over it.
pub(super) fn keep_stacked(floating: &[[&Window; PAIR_PARTS]], front: bool, lowered: bool) {
    stack(floating, front, |x11, floating| {
        is_out_of_place(x11, floating, lowered)
    });
}

/// Stacks `floating` where `asked`, by the numbers of the windows, says it.
fn stack(
    floating: &[[&Window; PAIR_PARTS]],
    front: bool,
    asked: impl FnOnce(&RustConnection, &[[u32; PAIR_PARTS]]) -> Asked<bool>,
) {
    let numbers =
        |[window, under]: &[&Window; PAIR_PARTS]| Some([x11_window(window)?, x11_window(under)?]);
    let floating: Vec<_> = floating.iter().filter_map(numbers).collect();
    let Some(&[first, _]) = floating.first() else {
        return;
    };
    // Refused, they stay where they are.
    let _refused = with_server(|x11| {
        if asked(x11, &floating)? {
            restack(x11, first, &floating, front)?;
        }
        Ok(())
    });
}

/// Whether one of `floating` is under the frame of a window it is over; for those `lowered`, also
/// whether a window of another is between it and the highest of those frames.
fn is_out_of_place(
    x11: &RustConnection,
    floating: &[[u32; PAIR_PARTS]],
    lowered: bool,
) -> Asked<bool> {
    let Some([first, _]) = floating.first() else {
        return Ok(false);
    };
    let root = x11.query_tree(*first)?.reply()?.root;
    let order = x11.query_tree(root)?.reply()?.children;
    let mut pairs = Vec::with_capacity(floating.len());
    for [window, under] in floating {
        pairs.push([*window, framed(x11, *under, root)?]);
    }
    Ok(out_of_place(&order, &pairs, lowered))
}

/// [`is_out_of_place`], in the `order` of the screen, from the bottom to the top; `pairs` gives each
/// window with each frame it is over.
fn out_of_place(order: &[u32], pairs: &[[u32; PAIR_PARTS]], lowered: bool) -> bool {
    let at = |window: u32| order.iter().position(|other| *other == window);
    pairs.iter().any(|[window, _]| {
        let frames = pairs.iter().filter(|[known, _]| known == window);
        let highest = frames.filter_map(|[_, frame]| at(*frame)).max();
        let (Some(place), Some(highest)) = (at(*window), highest) else {
            return false;
        };
        let between = order.get(highest + 1..place);
        place < highest
            || lowered
                && between.is_some_and(|between| {
                    let ours = |other: &u32| pairs.iter().any(|[known, _]| known == other);
                    !between.iter().all(ours)
                })
    })
}

/// [`stack_floating`], by the numbers of the windows; `first` is any of them. The orders go together: the
/// server is waited for once, whatever their number.
fn restack(
    x11: &RustConnection,
    first: u32,
    floating: &[[u32; PAIR_PARTS]],
    front: bool,
) -> Asked<()> {
    let root = x11.query_tree(first)?.reply()?.root;
    // From the bottom to the top.
    let order = x11.query_tree(root)?.reply()?.children;
    let known = |at: &&u32| floating.iter().any(|[window, _]| window == *at);
    let ordered = order.iter().filter(known);
    let over = ConfigureWindowAux::new().stack_mode(StackMode::ABOVE);
    let mut asked = Vec::with_capacity(floating.len());
    if front {
        for window in ordered {
            asked.push(x11.configure_window(*window, &over)?);
        }
    } else {
        // Most are over the same windows: the frame of each is looked for once.
        let mut frames: Vec<[u32; PAIR_PARTS]> = Vec::new();
        for [_, under] in floating {
            if !frames.iter().any(|[known, _]| known == under) {
                frames.push([*under, framed(x11, *under, root)?]);
            }
        }
        let at = |frame: u32| order.iter().position(|other| *other == frame);
        // Each put just over the frame goes under the one put there before it.
        for window in ordered.rev() {
            let unders = floating.iter().filter(|[known, _]| known == window);
            let highest = unders
                .filter_map(|[_, under]| frames.iter().find(|[known, _]| known == under))
                .max_by_key(|[_, frame]| at(*frame));
            if let Some([_, frame]) = highest {
                asked.push(x11.configure_window(*window, &over.sibling(*frame))?);
            }
        }
    }
    for order in asked {
        // One gone meanwhile leaves the others to stack.
        let _gone = order.check();
    }
    Ok(())
}

/// The frame the manager put around `window`, a child of the `root`; the window itself without one.
fn framed(x11: &RustConnection, mut window: u32, root: u32) -> Asked<u32> {
    loop {
        let parent = x11.query_tree(window)?.reply()?.parent;
        if parent == root || parent == x11rb::NONE {
            return Ok(window);
        }
        window = parent;
    }
}

/// Whether `window` is maximised: under X11, a request to the server.
pub(super) fn maximized(window: &Window) -> Option<bool> {
    Some(window.is_maximized())
}

/// No mark of a document not saved on a window of this system: its title says it.
pub(super) fn document_edited(_window: &Window, _on: bool) {}

/// Nothing here: the end of the loop closes no window of another owner.
pub(super) fn closes_free_no_window() {}

/// Not asked here: the system tells the changes alone, or nothing of the sight of a window.
pub(super) fn occluded(_window: &Window) -> Option<bool> {
    None
}

/// What the key of `event` types with no key held.
pub(super) fn typed_alone(event: &KeyEvent) -> Option<Key> {
    use winit::platform::modifier_supplement::KeyEventExtModifierSupplement as _;
    Some(event.key_without_modifiers())
}

/// The layout of the keyboard: winit says it here by the keys pressed alone.
pub(super) type Layout = ();

/// Never told here: what the keys type is learned as they are pressed.
pub(super) fn layout_changed(_layout: &mut Layout) -> bool {
    false
}

/// Never asked here.
pub(super) fn sign_of(_key: KeyCode) -> Option<String> {
    None
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A chooser (9) over a palette (2) of the main window (1), another program (5): lowered, it stays
    /// just over the highest of its two windows, whichever the manager puts on top. Fault seen failing:
    /// the windows between not looked at (the chooser left over the other program, the palette put down
    /// after it).
    #[test]
    fn a_lowered_surface_is_just_over_its_windows() {
        let pairs = [[9, 2], [9, 1]];
        for (order, lowered, out) in [
            ([2, 1, 9, 5], true, false),
            ([1, 2, 9, 5], true, false),
            ([2, 1, 5, 9], true, true),
            ([2, 1, 5, 9], false, false),
            ([2, 9, 1, 5], false, true),
            ([5, 1, 2, 9], true, false),
        ] {
            assert_eq!(out_of_place(&order, &pairs, lowered), out, "{order:?}");
        }
        // Two over the same window are both in their place.
        assert!(!out_of_place(&[1, 9, 8, 5], &[[9, 1], [8, 1]], true));
    }
}
