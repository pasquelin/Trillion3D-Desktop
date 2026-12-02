//! The head of a window in the full screen of the system (F36; `docs/design/gpu.md` amendment 15,
//! P211; `docs/design/presentation.md` amendment 16, 16.3 and 16.4).
//!
//! Under macOS, in the full screen of the green button, the system shows the title bar of the
//! window in a window of its own that slides down when the pointer reaches the top of the screen.
//! Four functions keep the header of the window whole instead:
//!
//! - [`read_menu_band`] reads, and writes nothing, what the band of the menu bar is made of: the
//!   room the system leaves above the window, the height of the menu bar shown, the one the main
//!   menu reports, the safe area of the screen and its scale;
//! - [`hold_full_screen_head`] hides the window the system shows our title bar in (found by the
//!   public relation of our own close button, never by a name), and puts three buttons made by the
//!   factory of AppKit on the row of the header, above everything in the content view;
//! - [`release_full_screen_head`] removes those buttons and gives the hidden bar its values back (a
//!   head dropped without it does the same);
//! - [`show_full_screen_signs`] puts close and zoom in relief, or out of it: their signs show while
//!   the pointer is over the group.
//!
//! **All or nothing**: every read comes before the first write; once written, the frames and the
//! hit tests are read back, and a call off the target undoes what it wrote to hold (the buttons it
//! made removed, the ones it moved put back, the bar it hid given back; [`HeadAnswer::Unheld`] says
//! the two writes that stay). Every message is a safe method of `objc2-app-kit`, on the main thread
//! (the caller holds the marker); the view is taken from the handle by the one conversion the
//! surface uses, and no other `unsafe` is here. No target and no action of a button is ever
//! written: they are those the factory gives.
//!
//! Under UIKit, a view answers [`HeadAnswer::NotFullScreen`], touching nothing.

use objc2::MainThreadMarker;
use raw_window_handle::{RawWindowHandle, WindowHandle};

use crate::BridgeError;
use crate::window_buttons::{ButtonRow, RECT_PARTS, check_row};

#[cfg(target_os = "macos")]
use objc2::Message;
#[cfg(target_os = "macos")]
use objc2::rc::{Retained, Weak};
#[cfg(target_os = "macos")]
use objc2_app_kit::{
    NSApplication, NSButton, NSView, NSWindow, NSWindowOrderingMode, NSWindowStyleMask,
};
#[cfg(target_os = "macos")]
use objc2_foundation::{NSPoint, NSRect, NSSize};

#[cfg(target_os = "macos")]
use crate::surface::{appkit_view, view_of};
#[cfg(target_os = "macos")]
use crate::window_buttons::{
    BUTTONS, CLOSE, HALF, MINIMIZE, Rect, Side, ZOOM, check_fits, group_of, near, side_of,
    standard_buttons, three_buttons, top_in_row, top_left_of, window_rect_of,
};

/// What the band of the menu bar is made of, read; nothing is written. Points, except
/// `menu_bar_reported`, whose unit is the one the main menu reports.
#[derive(Debug, Clone, Copy, PartialEq, Default)]
pub struct MenuBand {
    /// The window carries the style of the full screen.
    pub full_screen: bool,
    /// The top of the window's screen minus the top of the window: the band the system leaves
    /// above it, raw, in and out of full screen (nothing is decided here: the reserved band is
    /// computed by the caller, from these values).
    pub left_by_system_pt: f64,
    /// The top of the screen minus the top of its visible frame: the menu bar shown (0 when it is
    /// hidden).
    pub menu_shown_pt: f64,
    /// The height of the menu bar the main menu of the application reports (0 without a main
    /// menu); its unit (points or pixels) is the one the system gives.
    pub menu_bar_reported: f64,
    /// The top inset of the safe area of the screen (0 without a housing of a camera).
    pub safe_top_pt: f64,
    /// The backing scale of the screen.
    pub scale: f64,
}

/// What the window the system shows our title bar in, during the full screen, is to a call.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum BarState {
    /// Found by the guard, hidden, and ignoring the mouse.
    Hidden,
    /// Not found: our close button is in no window, or in a window whose content view does not
    /// hold it. Nothing is written on it.
    NotFound,
    /// Our close button is still in our own window: no detached bar. Nothing is written on it.
    InWindow,
}

/// Why a call did not hold the head on the row (see [`HeadAnswer::Unheld`] for what is undone).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum UnheldWhy {
    /// The factory of AppKit gave no button.
    FactoryRefused,
    /// The gap the system puts between close and minimize is not read, or is not positive.
    NoSystemGap,
    /// Once written, a button was read back off its target, or not taking the hit test at its
    /// centre.
    OffTarget,
}

/// What a call did with the head of the window.
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum HeadAnswer {
    /// The three buttons are on the row, read back at the target: `group_pt` is their rectangle
    /// (`[left, top, width, height]`, points from the window's top-left corner); `bar` says what
    /// became of the detached bar; `wrote` whether the call wrote anything.
    Held {
        /// The rectangle of the three buttons, read back.
        group_pt: [f64; RECT_PARTS],
        /// What became of the detached title bar.
        bar: BarState,
        /// Whether the call wrote anything.
        wrote: bool,
    },
    /// The window is not in full screen: nothing written.
    NotFullScreen,
    /// No buttons to hold: no title bar, the buttons hidden, a view without a window.
    NoButtons,
    /// The head not held on the row. `FactoryRefused` and `NoSystemGap` come before any write.
    /// `OffTarget` undoes what the call wrote to hold: the buttons it made removed (the head then
    /// holds none), the buttons it moved put back where they were read, the bar it hid given its
    /// values back. Two writes stay: the buttons of the head put above the other views again, and
    /// a bar the head held, replaced by AppKit, given its values back. A head that held buttons
    /// keeps them, to be given back by its owner.
    Unheld {
        /// Why.
        why: UnheldWhy,
    },
}

/// What [`release_full_screen_head`] gave back.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct HeadGivenBack {
    /// The three buttons made by AppKit are out of every view.
    pub buttons_removed: bool,
    /// The detached bar still existed, and got its values back.
    pub bar_given_back: bool,
}

/// The head of a window held in full screen: the three buttons made by AppKit (strong references,
/// ours to remove), and the window AppKit shows our title bar in with its content view (weak
/// references) and their two values before the call that hid them.
///
/// Opaque, not `Clone`; neither `Send` nor `Sync`: it holds views of AppKit, of the main thread
/// only. Given back by [`release_full_screen_head`]; dropped without it (an owner that lets it go,
/// an early return), it gives back the same all the same, with no answer.
#[derive(Debug)]
pub struct FullScreenHead {
    /// Close, minimize and zoom, made by the factory of AppKit, in the content view of the window.
    #[cfg(target_os = "macos")]
    buttons: [Retained<NSButton>; BUTTONS],
    /// The detached bar hidden by a call, as long as AppKit keeps it.
    #[cfg(target_os = "macos")]
    bar: Option<HiddenBar>,
    /// No head exists where no buttons are ever held.
    #[cfg(not(target_os = "macos"))]
    never: core::convert::Infallible,
}

/// The detached title bar a call hid: the window AppKit shows it in and its content view, by weak
/// references, with their values before the head hid them.
#[cfg(target_os = "macos")]
#[derive(Debug)]
struct HiddenBar {
    window: Weak<NSWindow>,
    content: Weak<NSView>,
    /// Their values before the head hid them, given back at the exit.
    before: BarValues,
}

/// The two values of a detached bar a call writes.
#[cfg(target_os = "macos")]
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
struct BarValues {
    /// The content view is hidden.
    hidden: bool,
    /// The window ignores the mouse.
    ignores_mouse: bool,
}

#[cfg(target_os = "macos")]
impl BarValues {
    /// A bar hidden, ignoring the mouse: as a call leaves it.
    const HIDDEN: BarValues = BarValues {
        hidden: true,
        ignores_mouse: true,
    };
}

/// Reads what the band of the menu bar of `window` is made of; writes nothing.
///
/// A view without a window, a window without a screen, and a view of UIKit give zeros. Refused: a
/// handle of another kind than AppKit or UIKit, or a view of another class
/// (`gpu.surface.window_kind_unsupported`).
pub fn read_menu_band(
    window: &WindowHandle<'_>,
    main: MainThreadMarker,
) -> Result<MenuBand, BridgeError> {
    match window.as_raw() {
        #[cfg(target_os = "macos")]
        RawWindowHandle::AppKit(handle) => {
            let view = appkit_view(view_of(handle.ns_view, window))?;
            Ok(view
                .window()
                .map_or_else(MenuBand::default, |window| band_of_window(&window, main)))
        }
        #[cfg(not(target_os = "macos"))]
        RawWindowHandle::UiKit(_) => {
            let _ = main;
            Ok(MenuBand::default())
        }
        _ => Err(BridgeError::WindowKindUnsupported),
    }
}

/// Holds the head of `window` in full screen, the buttons on `row` (F36; presentation.md 16.4).
///
/// In order, on the main thread, every read before the first write: the row judged alone; the view
/// and its window (none: [`NoButtons`]); the style (no title bar: [`NoButtons`]; not in full
/// screen: [`NotFullScreen`]); the three buttons of the window (one missing, or close hidden:
/// [`NoButtons`]) and the gap of the system between them (not positive: [`Unheld`]); the detached
/// bar, by the guard; then, if `head` holds no buttons, the factory three times (a refusal:
/// [`Unheld`], nothing written); the buttons put into the content view above everything, minimize
/// greyed, each placed on the row only if off it, put above again if it does not take the hit test
/// at its centre; the bar hidden; and, once written, everything read back: off the target, the
/// buttons made are removed, those moved put back and the bar hidden given back ([`Unheld`], which
/// says the two writes that stay).
///
/// Refused, before anything is written: a row not finite, negative, of no height, whose bottom is
/// not finite, or lower than a button of the window, or a tolerance not finite, of zero or less
/// (`gpu.surface.button_row_invalid`); a handle of another kind than AppKit or UIKit, or a view of
/// another class (`gpu.surface.window_kind_unsupported`).
///
/// [`NoButtons`]: HeadAnswer::NoButtons
/// [`NotFullScreen`]: HeadAnswer::NotFullScreen
/// [`Unheld`]: HeadAnswer::Unheld
pub fn hold_full_screen_head(
    window: &WindowHandle<'_>,
    main: MainThreadMarker,
    row: &ButtonRow,
    head: &mut Option<FullScreenHead>,
) -> Result<HeadAnswer, BridgeError> {
    check_row(row)?;
    match window.as_raw() {
        #[cfg(target_os = "macos")]
        RawWindowHandle::AppKit(handle) => {
            let view = appkit_view(view_of(handle.ns_view, window))?;
            hold_on_window(view, main, row, head)
        }
        #[cfg(not(target_os = "macos"))]
        RawWindowHandle::UiKit(_) => {
            let _ = (main, head);
            Ok(HeadAnswer::NotFullScreen)
        }
        _ => Err(BridgeError::WindowKindUnsupported),
    }
}

/// Gives back what `head` holds, and only that: the three buttons removed from their view, the
/// detached bar (if AppKit still keeps it) and its content view (even put back into our window by
/// AppKit) given their two values from before. Takes no window: reads and writes nothing else, and
/// is called on a window closed too. Cannot fail.
pub fn release_full_screen_head(main: MainThreadMarker, head: FullScreenHead) -> HeadGivenBack {
    let _ = main;
    #[cfg(target_os = "macos")]
    {
        give_head_back(head)
    }
    #[cfg(not(target_os = "macos"))]
    {
        match head.never {}
    }
}

/// Puts close and zoom of `head` in relief (`shown`), or out of it: their signs show while they
/// are. Two messages, in this order; minimize is never touched. Reads nothing, allocates nothing,
/// cannot fail (the buttons are held by `head`). Called only when the pointer crosses the edge of
/// the group: two calls of the same value write it twice, with nothing seen.
pub fn show_full_screen_signs(main: MainThreadMarker, head: &FullScreenHead, shown: bool) {
    let _ = main;
    #[cfg(target_os = "macos")]
    {
        head.buttons[CLOSE].setHighlighted(shown);
        head.buttons[ZOOM].setHighlighted(shown);
    }
    #[cfg(not(target_os = "macos"))]
    {
        let _ = shown;
        match head.never {}
    }
}

/// The band of a window that has one, read: its screen (none: zeros), its style, the frames, the
/// main menu of the application.
#[cfg(target_os = "macos")]
fn band_of_window(window: &NSWindow, main: MainThreadMarker) -> MenuBand {
    let Some(screen) = window.screen() else {
        return MenuBand::default();
    };
    let reported = NSApplication::sharedApplication(main)
        .mainMenu()
        .map_or(0.0, |menu| menu.menuBarHeight());
    band_of(
        &Tops {
            full_screen: window.styleMask().contains(NSWindowStyleMask::FullScreen),
            screen: top_of(&screen.frame()),
            visible: top_of(&screen.visibleFrame()),
            window: top_of(&window.frame()),
        },
        reported,
        screen.safeAreaInsets().top,
        screen.backingScaleFactor(),
    )
}

/// The tops a band is counted from, in the coordinates of the screens (going up).
#[cfg(target_os = "macos")]
#[derive(Debug, Clone, Copy)]
struct Tops {
    full_screen: bool,
    screen: f64,
    visible: f64,
    window: f64,
}

/// The top of a rectangle of AppKit, its origin at the bottom.
#[cfg(target_os = "macos")]
fn top_of(rect: &NSRect) -> f64 {
    rect.origin.y + rect.size.height
}

/// The band from the tops read, as read: two differences of tops, no threshold, no choice.
#[cfg(target_os = "macos")]
fn band_of(tops: &Tops, reported: f64, safe_top_pt: f64, scale: f64) -> MenuBand {
    MenuBand {
        full_screen: tops.full_screen,
        left_by_system_pt: tops.screen - tops.window,
        menu_shown_pt: tops.screen - tops.visible,
        menu_bar_reported: reported,
        safe_top_pt,
        scale,
    }
}

/// Gives a head back: its buttons out of their view, then its bar given its values (presentation.md
/// 16.4, `release_full_screen_head`).
#[cfg(target_os = "macos")]
fn give_head_back(mut head: FullScreenHead) -> HeadGivenBack {
    let bar = head.bar.take();
    // Its drop takes the buttons out of their view; the bar, taken first, is given back here, to
    // answer whether it still existed.
    drop(head);
    HeadGivenBack {
        buttons_removed: true,
        bar_given_back: bar.is_some_and(give_bar_back),
    }
}

/// A head dropped gives back what it still holds, as [`release_full_screen_head`] does: its
/// buttons out of their view, then its bar given its values (presentation.md 16.3: everything is
/// given back at the exit). On the main thread: the head is neither `Send` nor `Sync`.
#[cfg(target_os = "macos")]
impl Drop for FullScreenHead {
    fn drop(&mut self) {
        for button in &self.buttons {
            button.removeFromSuperview();
        }
        if let Some(bar) = self.bar.take() {
            give_bar_back(bar);
        }
    }
}

/// Gives a hidden bar its two values back, as far as AppKit still keeps it; whether it did.
#[cfg(target_os = "macos")]
fn give_bar_back(bar: HiddenBar) -> bool {
    let content = bar.content.load();
    if let Some(content) = &content {
        content.setHidden(bar.before.hidden);
    }
    let window = bar.window.load();
    if let Some(window) = &window {
        window.setIgnoresMouseEvents(bar.before.ignores_mouse);
    }
    content.is_some() || window.is_some()
}

/// How the detached bar found stands to the one the head holds.
#[cfg(target_os = "macos")]
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum HeldBar {
    /// The head holds no bar.
    None,
    /// The head holds the bar found: its window and its content view.
    Same,
    /// The head holds another bar (AppKit rebuilt it, or gave it another content view), alive or
    /// not: whether the bar found keeps its window, or its content view, and the values the head
    /// kept from before it hid them.
    Other {
        same_window: bool,
        same_content: bool,
        before: BarValues,
    },
}

/// The detached bar, as the guard found it.
#[cfg(target_os = "macos")]
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum BarFound {
    /// Our window in full screen, the window of our close button not ours, its content view
    /// holding close: a bar to hide, its two values as read.
    Guarded { read: BarValues },
    /// The guard does not hold: nothing is written on the bar.
    NotFound,
    /// Our close button is in our own window.
    InWindow,
}

/// What the core of a call did; [`HeadAnswer`] once mapped.
#[cfg(target_os = "macos")]
#[derive(Debug, Clone, Copy, PartialEq)]
enum Core {
    Held {
        group: Rect,
        bar: BarState,
        wrote: bool,
    },
    Unheld(UnheldWhy),
}

#[cfg(target_os = "macos")]
impl From<Core> for HeadAnswer {
    fn from(core: Core) -> Self {
        match core {
            Core::Held { group, bar, wrote } => HeadAnswer::Held {
                group_pt: group.parts(),
                bar,
                wrote,
            },
            Core::Unheld(why) => HeadAnswer::Unheld { why },
        }
    }
}

/// What the core reads and writes: our window in full screen as AppKit has it, or the double of
/// the tests. Rectangles are in points from the window's top-left corner, except those of the
/// buttons of the window, which are in their common parent.
#[cfg(target_os = "macos")]
trait HeadSide {
    /// A button made by the factory.
    type Button;
    /// The frames of close, minimize and zoom of the window, in their common parent.
    fn originals(&self) -> [Rect; BUTTONS];
    /// The detached bar, by the guard, with its two values as read.
    fn bar_found(&self) -> BarFound;
    /// How the bar found stands to the one the head holds.
    fn bar_held(&self) -> HeldBar;
    /// The width of the window: where the margin is counted from in a language written from right
    /// to left.
    fn window_width(&self) -> f64;
    /// Three buttons made by the factory, in no view yet; `None` if it refused one.
    fn make_buttons(&mut self) -> Option<[Self::Button; BUTTONS]>;
    /// The frame of a button.
    fn frame(&self, button: &Self::Button) -> Rect;
    /// Whether a button is enabled.
    fn enabled(&self, button: &Self::Button) -> bool;
    /// Gives the bar the head holds its values back, and lets it go; whether it still existed.
    fn give_back_held_bar(&mut self) -> bool;
    /// Puts a button into the content view, above everything (also to put it above again).
    fn put_above(&mut self, button: &Self::Button);
    /// Greys a button.
    fn disable(&mut self, button: &Self::Button);
    /// Writes the origin of a button so that it lies at `frame`, whose size is the one read.
    fn set_frame(&mut self, button: &Self::Button, frame: &Rect);
    /// Whether the hit test of the content view at the centre of `frame` gives the button.
    fn hits(&self, button: &Self::Button, frame: &Rect) -> bool;
    /// Takes a button out of its view.
    fn remove(&mut self, button: &Self::Button);
    /// Hides the bar found and makes it ignore the mouse.
    fn hide_bar(&mut self);
    /// Gives the bar found `before`, its two values from before this call wrote.
    fn unhide_bar(&mut self, before: BarValues);
    /// The head takes the bar found as hidden, with `before`, its values from before the head hid
    /// it.
    fn keep_bar(&mut self, before: BarValues);
}

/// The values from before of the bar found: those read, except for a part it shares with another
/// bar the head holds (AppKit kept the window, or the content view): the value the head kept of
/// that part, the one read there being the head's own. With the same bar held, the values read: a
/// call undoes only what it wrote.
#[cfg(target_os = "macos")]
fn before_of(read: BarValues, held: HeldBar) -> BarValues {
    match held {
        HeldBar::Other {
            same_window,
            same_content,
            before,
        } => BarValues {
            hidden: if same_content {
                before.hidden
            } else {
                read.hidden
            },
            ignores_mouse: if same_window {
                before.ignores_mouse
            } else {
                read.ignores_mouse
            },
        },
        HeldBar::None | HeldBar::Same => read,
    }
}

/// How far each button is from close, along the row, from the starting side.
#[cfg(target_os = "macos")]
fn offsets_of(buttons: &[Rect; BUTTONS], side: Side) -> [f64; BUTTONS] {
    let close = buttons[CLOSE];
    buttons.map(|button| match side {
        Side::Left => button.left - close.left,
        Side::Right => close.right() - button.right(),
    })
}

/// The targets of the buttons, of `sizes`, on `row`: each centred in it, the first at the margin
/// from the starting side, the others at the offsets of the system.
#[cfg(target_os = "macos")]
fn targets_of(
    offsets: &[f64; BUTTONS],
    side: Side,
    sizes: &[Rect; BUTTONS],
    row: &ButtonRow,
    window_width: f64,
) -> [Rect; BUTTONS] {
    let mut targets = *sizes;
    for (target, offset) in targets.iter_mut().zip(offsets) {
        target.top = top_in_row(row, target.height);
        target.left = match side {
            Side::Left => row.left_pt + offset,
            Side::Right => window_width - row.left_pt - offset - target.width,
        };
    }
    targets
}

/// Whether a frame is at its target, to the tolerance.
#[cfg(target_os = "macos")]
fn at(frame: &Rect, target: &Rect, tolerance: f64) -> bool {
    near(frame.left, target.left, tolerance)
        && near(frame.top, target.top, tolerance)
        && near(frame.width, target.width, tolerance)
        && near(frame.height, target.height, tolerance)
}

/// Steps 4 to 10 of presentation.md 16.4, on a window found in full screen with its buttons. The
/// buttons the head holds are lent to the call, which cannot let them go; the factory is called
/// only when none are lent, and the buttons it made go out with the answer if the call keeps them.
#[cfg(target_os = "macos")]
fn hold_on<S: HeadSide>(
    side: &mut S,
    row: &ButtonRow,
    held: Option<&[S::Button; BUTTONS]>,
) -> (Result<Core, BridgeError>, Option<[S::Button; BUTTONS]>) {
    // Step 4: the buttons of the window, the row high enough, the gap of the system.
    let originals = side.originals();
    if let Err(refused) = check_fits(row.height_pt, originals.map(|button| button.height)) {
        return (Err(refused), None);
    }
    let start = side_of(&originals);
    let offsets = offsets_of(&originals, start);
    let gap_read = offsets[MINIMIZE] > 0.0;
    if !gap_read {
        return (Ok(Core::Unheld(UnheldWhy::NoSystemGap)), None);
    }
    // Steps 5 and 6: the bar, and the one the head holds.
    let (bar, read) = match side.bar_found() {
        BarFound::Guarded { read } => (BarState::Hidden, Some(read)),
        BarFound::NotFound => (BarState::NotFound, None),
        BarFound::InWindow => (BarState::InWindow, None),
    };
    let held_bar = side.bar_held();
    let width = side.window_width();
    // Step 7: the factory, only if the head has no buttons.
    let fresh = held.is_none();
    let mut made = None;
    let buttons: &[S::Button; BUTTONS] = match held {
        Some(buttons) => buttons,
        None => match side.make_buttons() {
            Some(buttons) => made.insert(buttons),
            None => return (Ok(Core::Unheld(UnheldWhy::FactoryRefused)), None),
        },
    };
    let frames = buttons.each_ref().map(|button| side.frame(button));
    let targets = targets_of(&offsets, start, &frames, row, width);
    let grey = fresh && side.enabled(&buttons[MINIMIZE]);
    // The bar found to hide (all but the bar held, already hidden), with its values from before;
    // the bar to keep once the call holds (all but the bar held).
    let to_hide = read
        .filter(|read| held_bar != HeldBar::Same || *read != BarValues::HIDDEN)
        .map(|read| before_of(read, held_bar));
    let to_keep = to_hide.filter(|_| held_bar != HeldBar::Same);

    // The writes.
    let mut wrote = false;
    if read.is_some() && matches!(held_bar, HeldBar::Other { .. }) {
        wrote |= side.give_back_held_bar();
    }
    if fresh {
        for button in buttons {
            side.put_above(button);
        }
        wrote = true;
    }
    if grey {
        side.disable(&buttons[MINIMIZE]);
    }
    // Step 8: each button on the row only if off it; above again if it does not take the hit test.
    let mut moved = [false; BUTTONS];
    for ((button, frame), (target, moved)) in buttons
        .iter()
        .zip(&frames)
        .zip(targets.iter().zip(moved.iter_mut()))
    {
        if !at(frame, target, row.tolerance_pt) {
            side.set_frame(button, target);
            *moved = true;
            wrote = true;
        }
    }
    for (button, target) in buttons.iter().zip(&targets) {
        if !side.hits(button, target) {
            side.put_above(button);
            wrote = true;
        }
    }
    // Step 9: the bar hidden.
    if to_hide.is_some() {
        side.hide_bar();
        wrote = true;
    }
    // Step 10, once written: read back; off the target, what the call wrote to hold is undone.
    let group = if wrote {
        let back = buttons.each_ref().map(|button| side.frame(button));
        let holds = back
            .iter()
            .zip(&targets)
            .all(|(frame, target)| at(frame, target, row.tolerance_pt))
            && buttons
                .iter()
                .zip(&targets)
                .all(|(button, target)| side.hits(button, target));
        if !holds {
            if let Some(before) = to_hide {
                side.unhide_bar(before);
            }
            if fresh {
                for button in buttons {
                    side.remove(button);
                }
            } else {
                for ((button, frame), moved) in buttons.iter().zip(&frames).zip(moved) {
                    if moved {
                        side.set_frame(button, frame);
                    }
                }
            }
            return (Ok(Core::Unheld(UnheldWhy::OffTarget)), None);
        }
        if let Some(before) = to_keep {
            side.keep_bar(before);
        }
        group_of(&back)
    } else {
        group_of(&frames)
    };
    (Ok(Core::Held { group, bar, wrote }), made)
}

/// The steps of presentation.md 16.4 on the view of an AppKit handle: the window found, then the
/// core, which borrows the buttons of the head in `head` and hands its bar back after the call; a
/// head is made only where `head` held none.
#[cfg(target_os = "macos")]
fn hold_on_window(
    view: &NSView,
    main: MainThreadMarker,
    row: &ButtonRow,
    head: &mut Option<FullScreenHead>,
) -> Result<HeadAnswer, BridgeError> {
    let mut side = match AppKitHead::find(view, main) {
        Ok(side) => side,
        Err(answer) => return Ok(answer),
    };
    // The head stays where it is: its buttons are lent to the call, its bar handed to it.
    let held = head.as_mut().map(|held| {
        side.held_bar = held.bar.take();
        &held.buttons
    });
    let (core, made) = hold_on(&mut side, row, held);
    let bar = side.held_bar.take();
    if let Some(held) = head.as_mut() {
        held.bar = bar;
    } else {
        *head = made.map(|buttons| FullScreenHead { buttons, bar });
    }
    core.map(HeadAnswer::from)
}

/// The detached bar the guard found: its window and content view (their two values as read are in
/// [`BarFound::Guarded`]).
#[cfg(target_os = "macos")]
struct FoundBar {
    window: Retained<NSWindow>,
    content: Retained<NSView>,
}

/// Our window in full screen, found: the size of its frame (read once), its content view, its
/// style, its three buttons, the detached bar the guard found, and the bar the head holds during
/// the call.
#[cfg(target_os = "macos")]
struct AppKitHead {
    main: MainThreadMarker,
    window_size: NSSize,
    content: Retained<NSView>,
    style: NSWindowStyleMask,
    originals: [Retained<NSButton>; BUTTONS],
    found: Option<FoundBar>,
    found_as: BarFound,
    held_bar: Option<HiddenBar>,
}

#[cfg(target_os = "macos")]
impl AppKitHead {
    /// Steps 2, 3 and 5 of presentation.md 16.4: the window of `view`, its style, its three
    /// buttons, its content view, and the detached bar by the guard (16.3 (a)). Only reads; the
    /// marker proves the main thread.
    fn find(view: &NSView, main: MainThreadMarker) -> Result<AppKitHead, HeadAnswer> {
        let window = view.window().ok_or(HeadAnswer::NoButtons)?;
        let style = window.styleMask();
        if !style.contains(NSWindowStyleMask::Titled) {
            return Err(HeadAnswer::NoButtons);
        }
        if !style.contains(NSWindowStyleMask::FullScreen) {
            return Err(HeadAnswer::NotFullScreen);
        }
        let [close, minimize, zoom] = standard_buttons(&window).ok_or(HeadAnswer::NoButtons)?;
        if close.isHidden() {
            return Err(HeadAnswer::NoButtons);
        }
        let content = window.contentView().ok_or(HeadAnswer::NoButtons)?;
        let (found_as, found) = match close.window() {
            None => (BarFound::NotFound, None),
            Some(bar) if Retained::as_ptr(&bar) == Retained::as_ptr(&window) => {
                (BarFound::InWindow, None)
            }
            Some(bar) => match bar.contentView() {
                Some(bar_content) if close.isDescendantOf(&bar_content) => (
                    BarFound::Guarded {
                        read: BarValues {
                            hidden: bar_content.isHidden(),
                            ignores_mouse: bar.ignoresMouseEvents(),
                        },
                    },
                    Some(FoundBar {
                        window: bar,
                        content: bar_content,
                    }),
                ),
                _ => (BarFound::NotFound, None),
            },
        };
        Ok(AppKitHead {
            main,
            window_size: window.frame().size,
            content,
            style,
            originals: [close, minimize, zoom],
            found,
            found_as,
            held_bar: None,
        })
    }

    /// A rectangle of the window's coordinates (origin at the bottom), from its top-left corner.
    fn top_left(&self, rect: NSRect) -> Rect {
        top_left_of(self.window_size.height, rect)
    }

    /// A rectangle from the window's top-left corner, in the window's coordinates.
    fn window_rect(&self, rect: &Rect) -> NSRect {
        window_rect_of(self.window_size.height, rect)
    }
}

/// Whether a weak reference still gives `object`, compared by address.
#[cfg(target_os = "macos")]
fn still_gives<T: Message>(weak: &Weak<T>, object: &Retained<T>) -> bool {
    weak.load()
        .is_some_and(|held| Retained::as_ptr(&held) == Retained::as_ptr(object))
}

/// How the bar found stands to the one the head holds, from whether the head's references still
/// give its window and its content view: the same bar only if they give both; otherwise another,
/// with the part it shares and `before`, the values the head kept.
#[cfg(target_os = "macos")]
fn held_bar_of(same_window: bool, same_content: bool, before: BarValues) -> HeldBar {
    if same_window && same_content {
        HeldBar::Same
    } else {
        HeldBar::Other {
            same_window,
            same_content,
            before,
        }
    }
}

/// A rectangle of AppKit as it is read, in its own coordinates, its top as its origin's height.
#[cfg(target_os = "macos")]
fn as_read(rect: NSRect) -> Rect {
    Rect {
        left: rect.origin.x,
        top: rect.origin.y,
        width: rect.size.width,
        height: rect.size.height,
    }
}

#[cfg(target_os = "macos")]
impl HeadSide for AppKitHead {
    type Button = Retained<NSButton>;

    /// Their frames in their common parent: the differences along the row and the heights are
    /// what is read of them, the parent's height never.
    fn originals(&self) -> [Rect; BUTTONS] {
        self.originals
            .each_ref()
            .map(|button| as_read(button.frame()))
    }

    fn bar_found(&self) -> BarFound {
        self.found_as
    }

    fn bar_held(&self) -> HeldBar {
        let (Some(held), Some(found)) = (&self.held_bar, &self.found) else {
            return HeldBar::None;
        };
        held_bar_of(
            still_gives(&held.window, &found.window),
            still_gives(&held.content, &found.content),
            held.before,
        )
    }

    fn window_width(&self) -> f64 {
        self.window_size.width
    }

    fn make_buttons(&mut self) -> Option<[Retained<NSButton>; BUTTONS]> {
        three_buttons(|kind| {
            NSWindow::standardWindowButton_forStyleMask(kind, self.style, self.main)
        })
    }

    fn frame(&self, button: &Retained<NSButton>) -> Rect {
        self.top_left(self.content.convertRect_toView(button.frame(), None))
    }

    fn enabled(&self, button: &Retained<NSButton>) -> bool {
        button.isEnabled()
    }

    fn give_back_held_bar(&mut self) -> bool {
        self.held_bar.take().is_some_and(give_bar_back)
    }

    fn put_above(&mut self, button: &Retained<NSButton>) {
        self.content
            .addSubview_positioned_relativeTo(button, NSWindowOrderingMode::Above, None);
    }

    fn disable(&mut self, button: &Retained<NSButton>) {
        button.setEnabled(false);
    }

    fn set_frame(&mut self, button: &Retained<NSButton>, frame: &Rect) {
        let in_content = self
            .content
            .convertRect_fromView(self.window_rect(frame), None);
        button.setFrameOrigin(in_content.origin);
    }

    /// The point is the centre of `frame` in the window's coordinates: the coordinates of the
    /// parent of the content view, the frame of the window, which covers it from its origin
    /// (presentation.md 16.4 step 8, to be checked by 16.12 (k)). A view is a descendant of
    /// itself: the button hit, or a view within it, both answer yes.
    fn hits(&self, button: &Retained<NSButton>, frame: &Rect) -> bool {
        let centre = NSPoint::new(
            frame.left + frame.width * HALF,
            self.window_size.height - (frame.top + frame.height * HALF),
        );
        self.content
            .hitTest(centre)
            .is_some_and(|hit| hit.isDescendantOf(button))
    }

    fn remove(&mut self, button: &Retained<NSButton>) {
        button.removeFromSuperview();
    }

    fn hide_bar(&mut self) {
        if let Some(found) = &self.found {
            found.content.setHidden(true);
            found.window.setIgnoresMouseEvents(true);
        }
    }

    fn unhide_bar(&mut self, before: BarValues) {
        if let Some(found) = &self.found {
            found.content.setHidden(before.hidden);
            found.window.setIgnoresMouseEvents(before.ignores_mouse);
        }
    }

    fn keep_bar(&mut self, before: BarValues) {
        if let Some(found) = &self.found {
            self.held_bar = Some(HiddenBar {
                window: Weak::new(&found.window),
                content: Weak::new(&found.content),
                before,
            });
        }
    }
}

#[cfg(all(test, target_os = "macos"))]
mod tests {
    use super::*;

    /// The tolerance of the tests, in points.
    const TOLERANCE: f64 = 0.5;

    /// The width of the window of the double, in points.
    const WIDTH: f64 = 1512.0;

    /// The row of the header of the tests: 40 points under a gutter of 6, the first button 6
    /// points from the window's side.
    const ROW: ButtonRow = ButtonRow {
        top_pt: 6.0,
        height_pt: 40.0,
        left_pt: 6.0,
        tolerance_pt: TOLERANCE,
    };

    /// The size of a button of the double.
    const BUTTON: (f64, f64) = (14.0, 16.0);

    /// The near edge of each button of the window from the starting side, in their parent.
    const SYSTEM_ACROSS: [f64; BUTTONS] = [7.0, 27.0, 47.0];

    /// The width of the parent of the buttons of the window, in the bar the system detached.
    const PARENT_WIDTH: f64 = 1512.0;

    /// A bar shown, taking the mouse.
    const SHOWN: BarValues = BarValues {
        hidden: false,
        ignores_mouse: false,
    };

    /// The bar the head holds, rebuilt by AppKit (window and content view new), shown before the
    /// head hid it.
    const REBUILT: HeldBar = HeldBar::Other {
        same_window: false,
        same_content: false,
        before: SHOWN,
    };

    /// The buttons of the window laid out by the system, from `side`.
    fn originals(side: Side) -> [Rect; BUTTONS] {
        SYSTEM_ACROSS.map(|across| Rect {
            left: match side {
                Side::Left => across,
                Side::Right => PARENT_WIDTH - across - BUTTON.0,
            },
            top: 6.0,
            width: BUTTON.0,
            height: BUTTON.1,
        })
    }

    /// What the double was asked to do.
    #[derive(Debug, Clone, Copy, PartialEq)]
    enum Step {
        Made,
        PutAbove(usize),
        Disabled(usize),
        Moved(usize, f64, f64),
        Removed(usize),
        HeldBarGivenBack,
        BarHidden,
        BarUnhidden(BarValues),
        BarKept(BarValues),
    }

    /// Our window in full screen as the core sees it: buttons that may refuse to move or to take
    /// the hit test, a factory that may refuse, a detached bar found or not, whose values read
    /// follow what the core writes on it.
    struct Double {
        originals: [Rect; BUTTONS],
        found: BarFound,
        held: HeldBar,
        factory_refuses: bool,
        buttons_stay: bool,
        hit_refused: bool,
        made_enabled: bool,
        /// The frames of the buttons made, by their number.
        frames: Vec<Rect>,
        steps: Vec<Step>,
    }

    impl Double {
        fn new(side: Side) -> Self {
            Double {
                originals: originals(side),
                found: BarFound::Guarded { read: SHOWN },
                held: HeldBar::None,
                factory_refuses: false,
                buttons_stay: false,
                hit_refused: false,
                made_enabled: true,
                frames: Vec::new(),
                steps: Vec::new(),
            }
        }

        /// The values the next call reads on the bar found, if there is one.
        fn set_read(&mut self, values: BarValues) {
            if let BarFound::Guarded { read } = &mut self.found {
                *read = values;
            }
        }
    }

    impl HeadSide for Double {
        type Button = usize;

        fn originals(&self) -> [Rect; BUTTONS] {
            self.originals
        }

        fn bar_found(&self) -> BarFound {
            self.found
        }

        fn bar_held(&self) -> HeldBar {
            self.held
        }

        fn window_width(&self) -> f64 {
            WIDTH
        }

        fn make_buttons(&mut self) -> Option<[usize; BUTTONS]> {
            if self.factory_refuses {
                return None;
            }
            self.steps.push(Step::Made);
            let first = self.frames.len();
            for _ in 0..BUTTONS {
                self.frames.push(Rect {
                    left: 0.0,
                    top: 0.0,
                    width: BUTTON.0,
                    height: BUTTON.1,
                });
            }
            Some([first, first + 1, first + 2])
        }

        fn frame(&self, button: &usize) -> Rect {
            self.frames[*button]
        }

        fn enabled(&self, _button: &usize) -> bool {
            self.made_enabled
        }

        fn give_back_held_bar(&mut self) -> bool {
            self.steps.push(Step::HeldBarGivenBack);
            true
        }

        fn put_above(&mut self, button: &usize) {
            self.steps.push(Step::PutAbove(*button));
        }

        fn disable(&mut self, button: &usize) {
            self.steps.push(Step::Disabled(*button));
        }

        fn set_frame(&mut self, button: &usize, frame: &Rect) {
            self.steps.push(Step::Moved(*button, frame.left, frame.top));
            if !self.buttons_stay {
                self.frames[*button] = *frame;
            }
        }

        fn hits(&self, _button: &usize, _frame: &Rect) -> bool {
            !self.hit_refused
        }

        fn remove(&mut self, button: &usize) {
            self.steps.push(Step::Removed(*button));
        }

        fn hide_bar(&mut self) {
            self.steps.push(Step::BarHidden);
            self.set_read(BarValues::HIDDEN);
        }

        fn unhide_bar(&mut self, before: BarValues) {
            self.steps.push(Step::BarUnhidden(before));
            self.set_read(before);
        }

        fn keep_bar(&mut self, before: BarValues) {
            self.steps.push(Step::BarKept(before));
        }
    }

    fn held(core: Result<Core, BridgeError>) -> (Rect, BarState, bool) {
        match core {
            Ok(Core::Held { group, bar, wrote }) => (group, bar, wrote),
            other => panic!("{other:?} where Held was due"),
        }
    }

    fn assert_near(is: f64, wanted: f64, what: &str) {
        assert!(
            near(is, wanted, 1e-9),
            "{what}: {is} where {wanted} was due"
        );
    }

    /// The buttons made are centred in the row, the first at the margin from the side the buttons
    /// of the window start from (read on their frames), the others at the offsets of the system;
    /// on both sides; the bar hidden and kept, minimize greyed. Red if a button is off its place,
    /// if the side is not the one of the buttons of the window, or if the group answered is not
    /// the one read.
    #[test]
    fn head_targets_on_both_sides() {
        for side in [Side::Left, Side::Right] {
            let mut double = Double::new(side);
            let (core, buttons) = hold_on(&mut double, &ROW, None);
            let (group, bar, wrote) = held(core);
            let Some(buttons) = buttons else {
                panic!("{side:?}: no buttons held");
            };
            assert!(wrote, "{side:?}: the first call wrote nothing");
            assert_eq!(bar, BarState::Hidden, "{side:?}");
            let centre = ROW.top_pt + ROW.height_pt * HALF;
            let placed = buttons.map(|button| double.frames[button]);
            for (index, button) in placed.iter().enumerate() {
                assert_near(button.top + button.height * HALF, centre, "centred");
                let across = match side {
                    Side::Left => button.left,
                    Side::Right => WIDTH - button.right(),
                };
                assert_near(
                    across,
                    ROW.left_pt + SYSTEM_ACROSS[index] - SYSTEM_ACROSS[0],
                    "the margin and the gaps of the system",
                );
            }
            assert_eq!(group, group_of(&placed), "{side:?}: the group read back");
            assert!(double.steps.contains(&Step::Disabled(buttons[MINIMIZE])));
            assert!(double.steps.contains(&Step::BarHidden));
            assert!(double.steps.contains(&Step::BarKept(SHOWN)));
        }
    }

    /// A row lower than one of the buttons of the window is refused, and the call made no button,
    /// hid no bar and wrote no frame. Red if the answer is not `gpu.surface.button_row_invalid`,
    /// or if anything was made or written (the fault it catches: the check of the row's height
    /// left out of step 4).
    #[test]
    fn full_screen_head_row_lower_than_a_button_is_refused() {
        let mut double = Double::new(Side::Left);
        let low = ButtonRow {
            height_pt: BUTTON.1 - 1.0,
            ..ROW
        };
        let (core, buttons) = hold_on(&mut double, &low, None);
        assert_eq!(core, Err(BridgeError::ButtonRowInvalid));
        assert_eq!(
            BridgeError::ButtonRowInvalid.code(),
            "gpu.surface.button_row_invalid"
        );
        assert!(buttons.is_none(), "buttons held after a refusal");
        assert!(double.steps.is_empty(), "{:?}", double.steps);
    }

    /// Made buttons that refuse to move are read back off the target: the call answers
    /// `Unheld { OffTarget }`, the buttons it made are removed, the bar it hid is given back, the
    /// head holds nothing and the bar is not kept. Red if one of those is missing.
    #[test]
    fn unheld_undoes_what_the_call_wrote() {
        let mut double = Double::new(Side::Left);
        double.buttons_stay = true;
        let (core, buttons) = hold_on(&mut double, &ROW, None);
        assert_eq!(core, Ok(Core::Unheld(UnheldWhy::OffTarget)));
        assert!(buttons.is_none(), "the head holds buttons after Unheld");
        for button in 0..BUTTONS {
            assert!(
                double.steps.contains(&Step::Removed(button)),
                "button {button} not removed: {:?}",
                double.steps
            );
        }
        assert!(double.steps.contains(&Step::BarUnhidden(SHOWN)));
        assert!(
            !double
                .steps
                .iter()
                .any(|step| matches!(step, Step::BarKept(_)))
        );
    }

    /// Held buttons moved by a call and read back off the target are put back where they were
    /// read; the head keeps them (its owner lets them go), the bar the call hid is given back.
    /// Red if a button stays at the target written, or is removed by the call, or if the call
    /// gives out a set of its own.
    #[test]
    fn unheld_puts_held_buttons_back() {
        let mut double = Double::new(Side::Left);
        let (_, buttons) = hold_on(&mut double, &ROW, None);
        let Some(buttons) = buttons else {
            panic!("no buttons held");
        };
        // The window was laid out again: the buttons are off the row, and now refuse the hit
        // test; the bar was rebuilt by AppKit.
        for button in buttons {
            double.frames[button].top += 10.0;
        }
        let before = buttons.map(|button| double.frames[button]);
        double.hit_refused = true;
        double.held = REBUILT;
        double.set_read(SHOWN);
        double.steps.clear();
        let (core, again) = hold_on(&mut double, &ROW, Some(&buttons));
        assert_eq!(core, Ok(Core::Unheld(UnheldWhy::OffTarget)));
        assert_eq!(again, None, "a set given out while the head holds one");
        assert_eq!(buttons.map(|button| double.frames[button]), before);
        assert!(
            !double
                .steps
                .iter()
                .any(|step| matches!(step, Step::Removed(_))),
            "a held button removed by the call"
        );
        assert!(double.steps.contains(&Step::BarUnhidden(SHOWN)));
    }

    /// The factory refuses: `Unheld { FactoryRefused }`, nothing written. Red if anything is.
    #[test]
    fn factory_refused_writes_nothing() {
        let mut double = Double::new(Side::Left);
        double.factory_refuses = true;
        let (core, buttons) = hold_on(&mut double, &ROW, None);
        assert_eq!(core, Ok(Core::Unheld(UnheldWhy::FactoryRefused)));
        assert!(buttons.is_none());
        assert!(double.steps.is_empty(), "{:?}", double.steps);
    }

    /// Minimize at close's place: no gap of the system; `Unheld { NoSystemGap }`, nothing made,
    /// nothing written. Red if anything is.
    #[test]
    fn no_system_gap_writes_nothing() {
        let mut double = Double::new(Side::Right);
        double.originals[MINIMIZE] = double.originals[CLOSE];
        let (core, _) = hold_on(&mut double, &ROW, None);
        assert_eq!(core, Ok(Core::Unheld(UnheldWhy::NoSystemGap)));
        assert!(double.steps.is_empty(), "{:?}", double.steps);
    }

    /// A second call, the buttons on the row and the same bar hidden: `wrote: false`, nothing
    /// written, the factory not called. Red if anything is written or made.
    #[test]
    fn second_call_writes_nothing() {
        let mut double = Double::new(Side::Left);
        let (_, buttons) = hold_on(&mut double, &ROW, None);
        double.held = HeldBar::Same;
        double.steps.clear();
        let (core, again) = hold_on(&mut double, &ROW, buttons.as_ref());
        let (_, bar, wrote) = held(core);
        assert!(!wrote, "the second call said it wrote");
        assert_eq!(bar, BarState::Hidden);
        assert!(again.is_none(), "the second call gave out a set");
        assert!(double.steps.is_empty(), "{:?}", double.steps);
    }

    /// The bar rebuilt by AppKit: the one the head held is given back before the new one is
    /// hidden and kept. Red if the order is another, or if the new bar is not kept.
    #[test]
    fn rebuilt_bar_gives_the_old_one_back_first() {
        let mut double = Double::new(Side::Left);
        let (_, buttons) = hold_on(&mut double, &ROW, None);
        double.held = REBUILT;
        double.set_read(SHOWN);
        double.steps.clear();
        let (core, _) = hold_on(&mut double, &ROW, buttons.as_ref());
        let (_, _, wrote) = held(core);
        assert!(wrote);
        assert_eq!(
            double.steps,
            [
                Step::HeldBarGivenBack,
                Step::BarHidden,
                Step::BarKept(SHOWN)
            ]
        );
    }

    /// A bar AppKit replaced in part keeps, for the part the head held already, the value the head
    /// kept from before, and takes the value read only for the new part (the one read on the part
    /// held is the head's own): the same window with another content view, then the same content
    /// view in another window; once kept, and given back when the call is off the target. The
    /// fault it catches: the value read on the part held kept as the one from before, a window of
    /// the bar left ignoring the mouse, or its content view left hidden, at the exit. Red if the
    /// value kept or given back is the one read on the part held, or the one kept on the new part.
    #[test]
    fn replaced_bar_keeps_the_values_of_the_part_held() {
        // The window kept, a new content view, hidden by AppKit: hidden from the new view, the
        // mouse from the head.
        let new_content = (
            HeldBar::Other {
                same_window: true,
                same_content: false,
                before: SHOWN,
            },
            BarValues::HIDDEN,
            BarValues {
                hidden: true,
                ignores_mouse: false,
            },
        );
        // The content view kept, in a new window that ignores the mouse: hidden from the head,
        // the mouse from the new window.
        let new_window = (
            HeldBar::Other {
                same_window: false,
                same_content: true,
                before: SHOWN,
            },
            BarValues::HIDDEN,
            BarValues {
                hidden: false,
                ignores_mouse: true,
            },
        );
        for (replaced, read, before) in [new_content, new_window] {
            for off_target in [false, true] {
                let mut double = Double::new(Side::Left);
                let (_, buttons) = hold_on(&mut double, &ROW, None);
                double.held = replaced;
                double.set_read(read);
                double.hit_refused = off_target;
                double.steps.clear();
                let (core, _) = hold_on(&mut double, &ROW, buttons.as_ref());
                let last = if off_target {
                    assert_eq!(core, Ok(Core::Unheld(UnheldWhy::OffTarget)));
                    Step::BarUnhidden(before)
                } else {
                    let _ = held(core);
                    Step::BarKept(before)
                };
                let on_bars: Vec<Step> = double
                    .steps
                    .iter()
                    .copied()
                    .filter(|step| {
                        matches!(
                            step,
                            Step::HeldBarGivenBack
                                | Step::BarHidden
                                | Step::BarUnhidden(_)
                                | Step::BarKept(_)
                        )
                    })
                    .collect();
                assert_eq!(
                    on_bars,
                    [Step::HeldBarGivenBack, Step::BarHidden, last],
                    "{replaced:?}, read {read:?}, off the target: {off_target}"
                );
            }
        }
    }

    /// The rule of the bar held (the function alone, not its wiring into the bar AppKit has,
    /// which the test of the head dropped, in shown windows, checks through a bar whose content
    /// view is replaced): the bar the head holds is the bar found only if its window and its
    /// content view are both the ones found; otherwise another bar, which says the part it shares
    /// and carries the values the head kept. Red if the content view or the window is not
    /// compared, or if a part shared or the values kept are lost.
    #[test]
    fn held_bar_same_only_with_the_same_content_view() {
        assert_eq!(held_bar_of(true, true, SHOWN), HeldBar::Same);
        for (same_window, same_content) in [(true, false), (false, true), (false, false)] {
            assert_eq!(
                held_bar_of(same_window, same_content, SHOWN),
                HeldBar::Other {
                    same_window,
                    same_content,
                    before: SHOWN,
                }
            );
        }
    }

    /// The guard does not hold (no bar, or our close button in our window): the buttons are held,
    /// nothing is written on a bar, and the state says so. Red if a bar is hidden or kept, or if
    /// the state is another.
    #[test]
    fn bar_not_found_is_never_written() {
        for (found, state) in [
            (BarFound::NotFound, BarState::NotFound),
            (BarFound::InWindow, BarState::InWindow),
        ] {
            let mut double = Double::new(Side::Left);
            double.found = found;
            double.made_enabled = false;
            let (core, _) = hold_on(&mut double, &ROW, None);
            let (_, bar, _) = held(core);
            assert_eq!(bar, state);
            assert!(
                !double.steps.iter().any(|step| matches!(
                    step,
                    Step::BarHidden | Step::BarKept(_) | Step::HeldBarGivenBack
                )),
                "{found:?}: {:?}",
                double.steps
            );
            assert!(
                !double
                    .steps
                    .iter()
                    .any(|step| matches!(step, Step::Disabled(_))),
                "minimize greyed by the call when the factory greyed it"
            );
        }
    }

    /// While the head holds its buttons, no call makes another set, whatever it answers: a row
    /// refused, no gap of the system, buttons off the target, a bar rebuilt, a second call. The
    /// buttons are only lent to a call, which cannot let them go. Red if a call gives out a set of
    /// its own (the caller would hold two: two sets of buttons on the window), or if the factory is
    /// called more than once.
    #[test]
    fn one_set_made_while_the_head_holds_its_buttons() {
        let mut double = Double::new(Side::Left);
        let (_, head) = hold_on(&mut double, &ROW, None);
        let Some(head) = head else {
            panic!("no buttons held by the first call");
        };
        let low = ButtonRow {
            height_pt: BUTTON.1 - 1.0,
            ..ROW
        };
        let (core, made) = hold_on(&mut double, &low, Some(&head));
        assert_eq!(core, Err(BridgeError::ButtonRowInvalid));
        assert!(made.is_none(), "a refused row gave out a set");
        let laid_out = double.originals;
        double.originals[MINIMIZE] = double.originals[CLOSE];
        let (core, made) = hold_on(&mut double, &ROW, Some(&head));
        assert_eq!(core, Ok(Core::Unheld(UnheldWhy::NoSystemGap)));
        assert!(made.is_none(), "no gap of the system gave out a set");
        double.originals = laid_out;
        double.hit_refused = true;
        let (core, made) = hold_on(&mut double, &ROW, Some(&head));
        assert_eq!(core, Ok(Core::Unheld(UnheldWhy::OffTarget)));
        assert!(made.is_none(), "buttons off the target gave out a set");
        double.hit_refused = false;
        double.held = REBUILT;
        let (core, made) = hold_on(&mut double, &ROW, Some(&head));
        let _ = held(core);
        assert!(made.is_none(), "a rebuilt bar gave out a set");
        double.held = HeldBar::Same;
        let (core, made) = hold_on(&mut double, &ROW, Some(&head));
        let _ = held(core);
        assert!(made.is_none(), "a second call gave out a set");
        let made = double
            .steps
            .iter()
            .filter(|step| **step == Step::Made)
            .count();
        assert_eq!(made, 1, "sets of buttons made: {:?}", double.steps);
    }

    /// The band read: the room above the window raw, in and out of full screen, the menu bar shown
    /// from the visible frame. Red if outside full screen the room is not the gap of the tops
    /// (set to zero there, a choice the bridge does not make), or if a value is not the difference
    /// of its tops.
    #[test]
    fn menu_band_from_the_tops() {
        let tops = Tops {
            full_screen: true,
            screen: 982.0,
            visible: 949.0,
            window: 950.0,
        };
        let band = band_of(&tops, 74.0, 32.0, 2.0);
        assert_near(
            band.left_by_system_pt,
            32.0,
            "the room left above the window",
        );
        assert_near(band.menu_shown_pt, 33.0, "the menu bar shown");
        assert_near(band.menu_bar_reported, 74.0, "the height reported");
        assert_near(band.safe_top_pt, 32.0, "the safe area");
        assert_near(band.scale, 2.0, "the scale");
        let out = band_of(
            &Tops {
                full_screen: false,
                ..tops
            },
            74.0,
            32.0,
            2.0,
        );
        assert!(!out.full_screen);
        assert_near(
            out.left_by_system_pt,
            32.0,
            "the raw room outside full screen",
        );
    }
}
