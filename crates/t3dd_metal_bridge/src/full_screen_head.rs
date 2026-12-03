//! The head of a window in the full screen of the system (F36; `docs/design/gpu.md` amendment 15,
//! P211; `docs/design/presentation.md` amendment 16, 16.3, 16.4 and 16.16).
//!
//! Under macOS, in the full screen of the green button, the system shows the title bar of the
//! window in a window of its own that slides down when the pointer reaches the top of the screen.
//! Four functions keep the header of the window whole instead, and a fifth leaves the full screen
//! as the menu of the system does:
//!
//! - [`read_menu_band`] reads, and writes nothing, what the band of the menu bar is made of: the
//!   room the system leaves above the window, the height of the menu bar shown, the one the main
//!   menu reports, the safe area of the screen and its scale;
//! - [`hold_full_screen_head`] hides the window the system shows our title bar in (found by the
//!   public relation of our own close button, never by a name), and puts three buttons made by the
//!   factory of AppKit on the row of the header, above everything in the content view, where the
//!   plan of the caller ([`HeadPlan`]) says;
//! - [`release_full_screen_head`] removes those buttons and gives the hidden bar its values back,
//!   once it has taken the window of the bar off the screen if the plan of the caller
//!   ([`GiveBackPlan`]) orders it (a head dropped without it does the same, without a plan, and
//!   takes no window off the screen);
//! - [`show_full_screen_signs`] puts close and zoom in relief, or out of it: their signs show while
//!   the pointer is over the group;
//! - [`leave_full_screen`] sends the window the message of the menu and of the keys that leaves the
//!   full screen, only while it is in it, so that an exit asked by a command ends, for winit, with
//!   the animation of the system.
//!
//! The module reads, writes and reads back; it computes nothing. Where the buttons go, what is
//! hidden, what counts as held and what the head keeps are said by the plan of the caller, which
//! the module drives step by step during one call: the plan judged alone, every read, the first
//! step of the plan on what is read, the writes, the read back judged by the plan.
//!
//! **All or nothing**: every read and every refusal comes before the first write; once written,
//! the frames and the hit tests are read back, and a call that does not hold undoes everything it
//! wrote (the buttons it made removed, the ones it moved put back where they were read, the ones
//! it put above put back at the rank read, the bar it hid given the values read): nothing of it
//! stays, a call stopped by a panic of the plan included. The bar the head held is given back
//! only once a call holds. Every message is a safe method of `objc2-app-kit`, on the main thread
//! (the caller holds the marker); the view is taken from the handle by the one conversion the
//! surface uses, and no other `unsafe` is here. No target and no action of a button is ever
//! written: they are those the factory gives.
//!
//! Under UIKit, a view answers [`HeadAnswer::NotFullScreen`], touching nothing.

use objc2::MainThreadMarker;
use raw_window_handle::{AppKitWindowHandle, RawWindowHandle, WindowHandle};

use crate::BridgeError;
use crate::window_buttons::{BUTTONS, PAIR_PARTS, RectPt};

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
    CLOSE, HALF, MINIMIZE, Rect, ZOOM, standard_buttons, still_gives, three_buttons, top_left_of,
    window_rect_of,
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
    /// centre; or a held button to put above again is no longer in the content view.
    OffTarget,
    /// A reference the head keeps to one of the window's own buttons gives nothing: AppKit let
    /// it go. Answered as soon as the references are read again, before any other button is read;
    /// the window's buttons are not looked for by their kind, which would give one of the head's.
    SystemButtonsGone,
}

/// What a call did with the head of the window.
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum HeadAnswer {
    /// The three buttons are held on the row: `buttons_pt` are the frames of close, minimize and
    /// zoom (`[left, top, width, height]`, points from the window's top-left corner), read (read
    /// back if the call wrote; their group is the caller's to compute); `bar` says what became of
    /// the detached bar; `wrote` whether the call wrote anything.
    Held {
        /// The frames of the three buttons, read.
        buttons_pt: [RectPt; BUTTONS],
        /// What became of the detached title bar.
        bar: BarState,
        /// Whether the call wrote anything.
        wrote: bool,
    },
    /// The window is not in full screen: nothing written.
    NotFullScreen,
    /// No buttons to hold: no title bar, the buttons hidden, a view without a window.
    NoButtons,
    /// The head not held on the row, and nothing this call wrote left written: the buttons it made
    /// removed (the head then holds none), the ones it moved put back where they were read, the
    /// ones it put above put back at the rank read, the bar it hid given the values read; the bar
    /// the head held not touched. A head that held buttons keeps them, to be given back by its
    /// owner.
    Unheld {
        /// Why.
        why: UnheldWhy,
    },
}

/// The two values of a detached bar a call writes.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct BarValues {
    /// The content view is hidden.
    pub hidden: bool,
    /// The window ignores the mouse.
    pub ignores_mouse: bool,
}

/// The detached bar, as the guard found it (presentation.md 16.3 (a)).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum BarRead {
    /// Our window in full screen, the window of our close button not ours, its content view
    /// holding close: a bar to hide, its two values as read.
    Guarded(BarValues),
    /// The guard does not hold: nothing is ever written on the bar.
    NotFound,
    /// Our close button is in our own window.
    InWindow,
}

/// The bar the head holds, compared part by part, by their references, to the bar found.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum HeldBarRead {
    /// The head holds no bar.
    None,
    /// The head holds a bar (alive or not).
    Held {
        /// Its window is the window of the bar found.
        same_window: bool,
        /// Its content view is the content view of the bar found.
        same_content: bool,
        /// Its values from before the head hid it.
        kept: BarValues,
    },
}

/// What the bridge read of the head, before any write; nothing in it is decided. Rectangles are
/// `[left, top, width, height]`, points from the window's top-left corner, except those of the
/// window's own buttons.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct HeadRead {
    /// The width and the height of the window.
    pub window_pt: [f64; PAIR_PARTS],
    /// The frames of the window's own close, minimize and zoom, in their common parent, as AppKit
    /// gives them (the top is the origin's height in that parent).
    pub system_buttons_pt: [RectPt; BUTTONS],
    /// The frames of the head's buttons, or of those just made by the factory, in no view yet.
    pub buttons_pt: [RectPt; BUTTONS],
    /// The buttons were just made by the factory, for this call.
    pub made: bool,
    /// Minimize is enabled: read on buttons just made; for the buttons a head holds, greyed by the
    /// call that made them, not read, `false`.
    pub minimise_enabled: bool,
    /// A held button not hit at the centre of its frame read (always `false` for buttons just
    /// made, in no view).
    pub covered: [bool; BUTTONS],
    /// The detached bar found.
    pub bar: BarRead,
    /// The bar the head holds, compared to the one found.
    pub held_bar: HeldBarRead,
}

/// What the plan gives to write, in this order: the buttons just made put above everything
/// (always, for buttons just made), minimize greyed, the origins given, the buttons held put above
/// again, the bar found hidden; once the call holds, the parts of the bar held given back, and the
/// bar found kept.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct HeadWrite {
    /// The origin (left, top) to write for each button; `None`: not written.
    pub origins_pt: [Option<[f64; PAIR_PARTS]>; BUTTONS],
    /// Each button the head holds to put above the other views again (no effect on buttons just
    /// made: they are put above when they are put into the view).
    pub raise: [bool; BUTTONS],
    /// Grey minimize.
    pub grey_minimise: bool,
    /// Hide the bar found (no effect where the guard found none).
    pub hide_bar: bool,
    /// The values from before the head keeps for the bar found, once the call holds; `None`: the
    /// head keeps the bar it holds.
    pub keep_bar: Option<BarValues>,
    /// The parts of the bar held to give their values back, once the call holds: its content view,
    /// then its window.
    pub give_back_held: [bool; PAIR_PARTS],
}

/// What the plan decides on the first reading of a call.
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum HeadStep {
    /// Refused (`gpu.surface.button_row_invalid`), nothing written.
    Refused,
    /// Not held ([`HeadAnswer::Unheld`]), nothing written.
    Unheld(UnheldWhy),
    /// Nothing to write: [`HeadAnswer::Held`], `wrote: false`. Refused on buttons just made, which
    /// are in no view (`gpu.surface.button_row_invalid`).
    Keep,
    /// Write this.
    Write(HeadWrite),
}

/// What the bridge read back once it wrote.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct HeadBack {
    /// The frames of the head's buttons, read back.
    pub buttons_pt: [RectPt; BUTTONS],
    /// A button not hit at the centre of its frame read back.
    pub covered: [bool; BUTTONS],
}

/// The plan of the caller for the head, driven by the bridge during one call, on the main thread:
/// the bridge passes what it read, and writes only what a step gives back. It is expected pure and
/// total; whatever it gives or does, a call that does not hold leaves nothing written.
pub trait HeadPlan {
    /// Before anything is read: whether the row and the tolerance hold, judged alone.
    fn judge_alone(&mut self) -> bool;
    /// The first reading.
    fn first(&mut self, read: &HeadRead) -> HeadStep;
    /// Whether the write, read back, holds.
    fn holds(&mut self, back: &HeadBack) -> bool;
}

/// The window of the bar a head holds, as [`release_full_screen_head`] read it.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct BarWindowSeen {
    /// The window still exists (the head's weak reference still gives it).
    pub exists: bool,
    /// It is our window (compared by address).
    pub ours: bool,
    /// It is on the screen.
    pub on_screen: bool,
}

/// Where the content view of the bar a head holds is, as [`release_full_screen_head`] read it.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ContentIn {
    /// In no window, or freed (or the head holds no bar).
    Gone,
    /// In our window.
    OurWindow,
    /// In the window of the bar.
    BarWindow,
    /// In another window, which nothing touches.
    Another {
        /// That window is on the screen.
        on_screen: bool,
    },
}

/// What [`release_full_screen_head`] read, before any write; nothing in it is decided.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct GiveBackRead {
    /// Our window (the one of the head's close button) still exists.
    pub our_window: bool,
    /// Our window carries the style of the full screen.
    pub full_screen: bool,
    /// The window of the bar the head holds.
    pub bar_window: BarWindowSeen,
    /// Where the content view of that bar is now.
    pub content_in: ContentIn,
}

/// What the plan of the caller orders at the giving back: the one write it may add. The values of
/// the bar are always given back, and the buttons always removed.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct GiveBackOrder {
    /// Take the window of the bar the head holds off the screen, before anything else is written.
    pub put_away_bar_window: bool,
}

/// The plan of the caller for the giving back of a head, driven by the bridge during one call, on
/// the main thread: one step, from what is read to the order (presentation.md 16.17 (d)).
pub trait GiveBackPlan {
    /// The order, on what the giving back read.
    fn order(&mut self, read: &GiveBackRead) -> GiveBackOrder;
}

/// What [`release_full_screen_head`] gave back.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct HeadGivenBack {
    /// The three buttons made by AppKit are out of every view.
    pub buttons_removed: bool,
    /// The detached bar still existed, and got its values back.
    pub bar_given_back: bool,
    /// The window of the bar was taken off the screen, as the plan ordered.
    pub bar_window_put_away: bool,
    /// The plan ordered the window of the bar off the screen, and the guard of the bridge refused:
    /// that window, read by the same call, was ours or no longer existed.
    pub order_refused: bool,
    /// Where the content view of the bar was, as read before any write.
    pub content_in: ContentIn,
}

/// The head of a window held in full screen: the three buttons made by AppKit (strong references,
/// ours to remove), the window AppKit shows our title bar in with its content view (weak
/// references) and their two values before the call that hid them, and the window's own three
/// buttons, read by the call that made ours and kept once it held (weak references, never written,
/// never read out of full screen).
///
/// Opaque, not `Clone`; neither `Send` nor `Sync`: it holds views of AppKit, of the main thread
/// only. Given back by [`release_full_screen_head`]; dropped without it (an owner that lets it go,
/// an early return), it gives back the same all the same, with no answer.
#[derive(Debug)]
pub struct FullScreenHead {
    /// The buttons made by AppKit, and the references to the window's own.
    #[cfg(target_os = "macos")]
    held: HeadHeld<Retained<NSButton>, Weak<NSButton>>,
    /// The detached bar hidden by a call, as long as AppKit keeps it.
    #[cfg(target_os = "macos")]
    bar: Option<AppKitBar>,
    /// No head exists where no buttons are ever held.
    #[cfg(not(target_os = "macos"))]
    never: core::convert::Infallible,
}

/// What a head holds of the buttons: the three it made, and the references it keeps to the
/// window's own (presentation.md 16.16 (a)). The window's own are looked for by their kind only by
/// the call that makes the head's: once the head's are in the content view, that search gives one
/// of them. Every call after reads the window's own through these references.
#[cfg(target_os = "macos")]
#[derive(Debug)]
struct HeadHeld<B, K> {
    /// Close, minimize and zoom, made by the factory, in the content view of the window.
    buttons: [B; BUTTONS],
    /// The window's close, minimize and zoom, read by the call that made `buttons`.
    originals: [K; BUTTONS],
}

/// The detached title bar a call hid: a reference to each of its parts, its content view of the
/// type `C` and its window of the type `W`, with their values before the head hid them.
#[cfg(target_os = "macos")]
#[derive(Debug)]
struct HiddenBar<C: BarPart, W: BarPart> {
    content: C::Kept,
    window: W::Kept,
    /// Their values before the head hid them, given back at the exit.
    before: BarValues,
}

/// The detached bar as AppKit has it, hidden by a call: weak references to its content view and to
/// its window.
#[cfg(target_os = "macos")]
type AppKitBar = HiddenBar<Retained<NSView>, Retained<NSWindow>>;

/// The detached bar the guard found: its content view and its window.
#[cfg(target_os = "macos")]
struct FoundBar<C, W> {
    content: C,
    window: W,
}

/// What the guard on close found of the detached bar (presentation.md 16.3 (a)): its parts, or why
/// there are none. The side of a call lends it as it is; its values are read by [`read_bar`].
#[cfg(target_os = "macos")]
enum BarGuard<F> {
    /// The parts of the bar found.
    Found(F),
    /// Close is in no window, or in one whose content view does not hold it.
    NotFound,
    /// Close is in our window.
    InWindow,
}

#[cfg(target_os = "macos")]
impl<F> BarGuard<F> {
    /// The parts of the bar found, if the guard found one.
    fn found(&self) -> Option<&F> {
        match self {
            BarGuard::Found(found) => Some(found),
            BarGuard::NotFound | BarGuard::InWindow => None,
        }
    }
}

/// One part of a detached bar, by its type: its content view or its window, as AppKit has them, or
/// as the double of the tests does (presentation.md 16.16, the bar replaced in part). The matching
/// of the parts is written once, with these five gestures ([`read_bar`], [`bar_held`],
/// [`write_bar`], [`keep_bar`], [`give_bar_back`]): the side of a call chooses no part, no field and
/// no value, neither to write nor to read.
#[cfg(target_os = "macos")]
trait BarPart {
    /// The reference a head keeps to the part.
    type Kept;
    /// Whether `kept` still gives this part.
    fn kept_as(&self, kept: &Self::Kept) -> bool;
    /// Writes `value` on the part.
    fn write(&self, value: bool);
    /// A reference to keep to the part.
    fn keep(&self) -> Self::Kept;
    /// Writes `value` through `kept`; whether it still gave a part.
    fn write_kept(kept: &Self::Kept, value: bool) -> bool;
    /// Reads the value of the part.
    fn read(&self) -> bool;
}

/// A part of a detached bar as AppKit has it, and its two messages, one to read its value and one
/// to write it (presentation.md 16.16, the bar replaced in part): a content view is hidden, a window
/// ignores the mouse.
#[cfg(target_os = "macos")]
trait AppKitPart: Message {
    /// Its message to write, with `value`.
    fn write(&self, value: bool);
    /// Its message to read.
    fn read(&self) -> bool;
}

#[cfg(target_os = "macos")]
impl AppKitPart for NSView {
    fn write(&self, value: bool) {
        self.setHidden(value);
    }

    fn read(&self) -> bool {
        self.isHidden()
    }
}

#[cfg(target_os = "macos")]
impl AppKitPart for NSWindow {
    fn write(&self, value: bool) {
        self.setIgnoresMouseEvents(value);
    }

    fn read(&self) -> bool {
        self.ignoresMouseEvents()
    }
}

/// A part of AppKit, kept by a weak reference, compared by address.
#[cfg(target_os = "macos")]
impl<T: AppKitPart> BarPart for Retained<T> {
    type Kept = Weak<T>;

    fn kept_as(&self, kept: &Weak<T>) -> bool {
        still_gives(kept, self)
    }

    fn write(&self, value: bool) {
        AppKitPart::write(&**self, value);
    }

    fn read(&self) -> bool {
        AppKitPart::read(&**self)
    }

    fn keep(&self) -> Weak<T> {
        Weak::from_retained(self)
    }

    fn write_kept(kept: &Weak<T>, value: bool) -> bool {
        let Some(part) = kept.load() else {
            return false;
        };
        AppKitPart::write(&*part, value);
        true
    }
}

/// The bar the guard found, with its two values, each read on its own part: `hidden` on its content
/// view, then `ignores_mouse` on its window; nothing is read where the guard found no bar.
#[cfg(target_os = "macos")]
fn read_bar<C: BarPart, W: BarPart>(guard: &BarGuard<FoundBar<C, W>>) -> BarRead {
    match guard {
        BarGuard::Found(found) => BarRead::Guarded(BarValues {
            hidden: found.content.read(),
            ignores_mouse: found.window.read(),
        }),
        BarGuard::NotFound => BarRead::NotFound,
        BarGuard::InWindow => BarRead::InWindow,
    }
}

/// The bar the head holds compared, part by part, to the bar found: its window to the window, its
/// content view to the content view.
#[cfg(target_os = "macos")]
fn bar_held<C: BarPart, W: BarPart>(
    held: Option<&HiddenBar<C, W>>,
    found: Option<&FoundBar<C, W>>,
) -> HeldBarRead {
    let Some(held) = held else {
        return HeldBarRead::None;
    };
    let (same_window, same_content) = found.map_or((false, false), |found| {
        (
            found.window.kept_as(&held.window),
            found.content.kept_as(&held.content),
        )
    });
    HeldBarRead::Held {
        same_window,
        same_content,
        kept: held.before,
    }
}

/// Gives the bar found `values`: `hidden` to its content view, then `ignores_mouse` to its window.
#[cfg(target_os = "macos")]
fn write_bar<C: BarPart, W: BarPart>(found: &FoundBar<C, W>, values: BarValues) {
    found.content.write(values.hidden);
    found.window.write(values.ignores_mouse);
}

/// The bar found, as the head keeps it: a reference to each part, with `before`, its values from
/// before the head hid it.
#[cfg(target_os = "macos")]
fn keep_bar<C: BarPart, W: BarPart>(found: &FoundBar<C, W>, before: BarValues) -> HiddenBar<C, W> {
    HiddenBar {
        content: found.content.keep(),
        window: found.window.keep(),
        before,
    }
}

/// Gives the parts of a hidden bar flagged in `parts` (its content view, then its window) their
/// values from before, through the references kept, as far as they still give a part; whether a
/// part flagged still existed.
#[cfg(target_os = "macos")]
fn give_bar_back<C: BarPart, W: BarPart>(bar: &HiddenBar<C, W>, parts: [bool; PAIR_PARTS]) -> bool {
    let content = parts[CONTENT_PART] && C::write_kept(&bar.content, bar.before.hidden);
    let window = parts[WINDOW_PART] && W::write_kept(&bar.window, bar.before.ignores_mouse);
    content || window
}

/// Gives every part of the bar a head holds its value from before the first call, through the
/// references kept alone: the one giving back of [`release_full_screen_head`] and of the drop of
/// a head. Whether the bar still existed.
#[cfg(target_os = "macos")]
fn give_whole_bar_back<C: BarPart, W: BarPart>(bar: Option<HiddenBar<C, W>>) -> bool {
    bar.is_some_and(|bar| give_bar_back(&bar, BOTH_PARTS))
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

/// Holds the head of `window` in full screen where `plan` says (F36; presentation.md 16.4 and
/// 16.16 (a)).
///
/// In order, on the main thread: `plan` judged alone (false: `gpu.surface.button_row_invalid`,
/// nothing read); every read: the view and its window (none: [`NoButtons`]), the style (no title
/// bar: [`NoButtons`]; not in full screen: [`NotFullScreen`]), the three buttons of the window (by
/// their kind while `head` holds no buttons, one missing: [`NoButtons`]; through the references
/// `head` keeps once it holds its own, one giving nothing: [`Unheld`], nothing else read; close
/// hidden: [`NoButtons`]) and their frames, the detached bar by the guard and its
/// two values, the bar `head` holds compared to it, the buttons `head` holds (their frames, and
/// whether each is hit at its centre); if `head` holds no buttons, the factory three times (a
/// refusal: [`Unheld`]); the first step of the plan on what is read: refused
/// (`gpu.surface.button_row_invalid`), not held ([`Unheld`]), nothing to write ([`Held`], `wrote:
/// false`; refused on buttons just made), or a write; a write with a value not finite is refused
/// (`gpu.surface.button_row_invalid`); the rank of each held button the plan puts above, read (one
/// absent from the content view: [`Unheld`]); the writes; the read back, judged by the plan: not
/// held, everything the call wrote undone ([`Unheld`]); held, the parts of the bar held the plan
/// gives back given back, the bar found kept, and [`Held`]. Nothing is written before the plan's
/// write, and buttons just made that a call does not hold go out with it, in no view; the call
/// that makes them and holds keeps the references to the window's buttons it read.
///
/// Refused, before anything is read: a handle of another kind than AppKit or UIKit, or a view of
/// another class (`gpu.surface.window_kind_unsupported`).
///
/// [`NoButtons`]: HeadAnswer::NoButtons
/// [`NotFullScreen`]: HeadAnswer::NotFullScreen
/// [`Unheld`]: HeadAnswer::Unheld
/// [`Held`]: HeadAnswer::Held
pub fn hold_full_screen_head(
    window: &WindowHandle<'_>,
    main: MainThreadMarker,
    plan: &mut dyn HeadPlan,
    head: &mut Option<FullScreenHead>,
) -> Result<HeadAnswer, BridgeError> {
    match window.as_raw() {
        #[cfg(target_os = "macos")]
        RawWindowHandle::AppKit(handle) => {
            let mut no_bar = None;
            let (held, bar) = match head.as_mut() {
                Some(FullScreenHead { held, bar, .. }) => (Some(&*held), bar),
                None => (None, &mut no_bar),
            };
            let (answer, made) = drive(plan, held, || {
                let view = appkit_view(view_of(handle.ns_view, window))?;
                Ok(AppKitWindow::find(view, main, bar))
            });
            if let Some(held) = made {
                *head = Some(FullScreenHead { held, bar: no_bar });
            }
            answer
        }
        #[cfg(not(target_os = "macos"))]
        RawWindowHandle::UiKit(_) => {
            let _ = (main, head);
            if plan.judge_alone() {
                Ok(HeadAnswer::NotFullScreen)
            } else {
                Err(BridgeError::ButtonRowInvalid)
            }
        }
        _ => Err(BridgeError::WindowKindUnsupported),
    }
}

/// Gives back what `head` holds, as `plan` orders (presentation.md 16.4 and 16.17 (d)), in one
/// call: every read first (our window, the one of the head's close, and its style; the window of
/// the bar held, ours or not, on the screen or not; the window the content view of that bar is in
/// now); the order of `plan`; the window of the bar held taken off the screen if it orders so,
/// unless that window, as read, is ours or gone (the order refused, and said); then the three
/// buttons removed from their view, and the detached bar (if AppKit still keeps it) and its content
/// view (wherever it is) given their two values from before. Takes no window, and is called on a
/// window closed too. Cannot fail.
pub fn release_full_screen_head(
    main: MainThreadMarker,
    head: FullScreenHead,
    plan: &mut dyn GiveBackPlan,
) -> HeadGivenBack {
    let _ = main;
    #[cfg(target_os = "macos")]
    {
        give_back_planned(
            AppKitGiveBack {
                head,
                bar_window: None,
            },
            plan,
        )
    }
    #[cfg(not(target_os = "macos"))]
    {
        let _ = plan;
        match head.never {}
    }
}

/// Leaves the full screen of the system of `window` by the message of the menu and of the keys of
/// AppKit (presentation.md 16.17 (d), when an exit ends): if the style of the window has the full
/// screen, `toggleFullScreen` sent to it, and `true`; otherwise nothing, and `false` (sent out of
/// the full screen, the message would enter it). An exit so asked is one of AppKit: winit says the
/// window out of the full screen only at the end of its animation. A view without a window, and a
/// view of UIKit, answer `false`, touching nothing. Four messages in the full screen (the class of
/// the view checked, its window, its style, the message), three out of it, two for a view without
/// a window; no allocation.
///
/// Refused (`gpu.surface.window_kind_unsupported`): a handle of another kind than AppKit or UIKit,
/// before any message; a view of another class, at the check of its class, before any other
/// message.
pub fn leave_full_screen(
    window: &WindowHandle<'_>,
    main: MainThreadMarker,
) -> Result<bool, BridgeError> {
    let _ = main;
    leave_by_kind(window.as_raw(), |handle| {
        #[cfg(target_os = "macos")]
        {
            let view = appkit_view(view_of(handle.ns_view, window))?;
            Ok(view.window().is_some_and(|window| {
                let full_screen = window.styleMask().contains(NSWindowStyleMask::FullScreen);
                if full_screen {
                    window.toggleFullScreen(None);
                }
                full_screen
            }))
        }
        #[cfg(not(target_os = "macos"))]
        {
            let _ = handle;
            Ok(false)
        }
    })
}

/// The kind of the handle of [`leave_full_screen`], before any message: AppKit runs `appkit`,
/// UIKit answers `false`, any other kind is refused (`gpu.surface.window_kind_unsupported`).
fn leave_by_kind(
    raw: RawWindowHandle,
    appkit: impl FnOnce(AppKitWindowHandle) -> Result<bool, BridgeError>,
) -> Result<bool, BridgeError> {
    match raw {
        #[cfg(target_os = "macos")]
        RawWindowHandle::AppKit(handle) => appkit(handle),
        #[cfg(not(target_os = "macos"))]
        RawWindowHandle::UiKit(_) => {
            let _ = appkit;
            Ok(false)
        }
        _ => Err(BridgeError::WindowKindUnsupported),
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
        head.held.buttons[CLOSE].setHighlighted(shown);
        head.held.buttons[ZOOM].setHighlighted(shown);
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

/// What [`release_full_screen_head`] reads and writes: the giving back driven by a plan
/// (presentation.md 16.17 (d)), as AppKit has it or as the double of the tests.
#[cfg(target_os = "macos")]
trait GiveBackSide {
    /// Every read of the giving back, before any write.
    fn read(&mut self) -> GiveBackRead;
    /// Takes the window of the bar read by [`GiveBackSide::read`] off the screen.
    fn put_away_bar_window(&mut self);
    /// The buttons out of their view, then the values from before given to the bar; whether the
    /// bar still existed. It takes the side: nothing of it can be written after.
    fn give_back(self) -> bool;
}

/// The giving back of [`release_full_screen_head`], in this order: every read; the order of the
/// plan; the guard of the bridge (an order on a window of the bar that is ours, or gone, is not
/// carried out); the window of the bar off the screen if the order holds; then the buttons removed
/// and the values given back. Never refused.
#[cfg(target_os = "macos")]
fn give_back_planned<S: GiveBackSide>(mut side: S, plan: &mut dyn GiveBackPlan) -> HeadGivenBack {
    let read = side.read();
    let ordered = plan.order(&read).put_away_bar_window;
    let order_refused = ordered && (!read.bar_window.exists || read.bar_window.ours);
    let bar_window_put_away = ordered && !order_refused;
    if bar_window_put_away {
        side.put_away_bar_window();
    }
    HeadGivenBack {
        buttons_removed: true,
        bar_given_back: side.give_back(),
        bar_window_put_away,
        order_refused,
        content_in: read.content_in,
    }
}

/// A head given back by [`release_full_screen_head`]: the head, and the window of its bar as read.
#[cfg(target_os = "macos")]
struct AppKitGiveBack {
    head: FullScreenHead,
    bar_window: Option<Retained<NSWindow>>,
}

#[cfg(target_os = "macos")]
impl GiveBackSide for AppKitGiveBack {
    /// Our window, the window of the head's close (`window()`), and its style; the window of the
    /// bar held, by its weak reference (ours, compared by address; on the screen); the window the
    /// content view of the bar held is in now. Only reads; the window of the bar is kept for the
    /// order, within this one call.
    fn read(&mut self) -> GiveBackRead {
        let ours = self.head.held.buttons[CLOSE].window();
        let bar = self.head.bar.as_ref();
        let bar_window = bar.and_then(|bar| bar.window.load());
        // Whether `window` is the one read, compared by address.
        let is = |read: Option<&NSWindow>, window: &NSWindow| {
            read.is_some_and(|read| core::ptr::eq(read, window))
        };
        let content_window = bar
            .and_then(|bar| bar.content.load())
            .and_then(|content| content.window());
        let content_in = match content_window {
            None => ContentIn::Gone,
            Some(window) if is(ours.as_deref(), &window) => ContentIn::OurWindow,
            Some(window) if is(bar_window.as_deref(), &window) => ContentIn::BarWindow,
            Some(window) => ContentIn::Another {
                on_screen: window.isVisible(),
            },
        };
        let read = GiveBackRead {
            our_window: ours.is_some(),
            full_screen: ours
                .as_ref()
                .is_some_and(|our| our.styleMask().contains(NSWindowStyleMask::FullScreen)),
            bar_window: BarWindowSeen {
                exists: bar_window.is_some(),
                ours: bar_window
                    .as_deref()
                    .is_some_and(|bar| is(ours.as_deref(), bar)),
                on_screen: bar_window.as_ref().is_some_and(|bar| bar.isVisible()),
            },
            content_in,
        };
        self.bar_window = bar_window;
        read
    }

    fn put_away_bar_window(&mut self) {
        if let Some(bar_window) = &self.bar_window {
            bar_window.orderOut(None);
        }
    }

    /// The bar taken out of the head first; the head's drop then removes its buttons (its bar
    /// gone, it gives nothing back), and the bar is given its values here, to say whether it still
    /// existed.
    fn give_back(self) -> bool {
        let AppKitGiveBack { mut head, .. } = self;
        let bar = head.bar.take();
        drop(head);
        give_whole_bar_back(bar)
    }
}

/// A head dropped gives back what it still holds, as [`release_full_screen_head`] does, without a
/// plan: its buttons out of their view, then its bar given its values (presentation.md 16.3:
/// everything is given back at the exit); it reads nothing and takes no window off the screen
/// (16.17 (d)); the references to the window's own buttons go with it. On the main thread: the
/// head is neither `Send` nor `Sync`.
#[cfg(target_os = "macos")]
impl Drop for FullScreenHead {
    fn drop(&mut self) {
        for button in &self.held.buttons {
            button.removeFromSuperview();
        }
        give_whole_bar_back(self.bar.take());
    }
}

/// Fixed (format): the rank of the content view among the two parts of a bar in
/// [`HeadWrite::give_back_held`].
#[cfg(target_os = "macos")]
const CONTENT_PART: usize = 0;

/// Fixed (format): the rank of the window among the two parts of a bar in
/// [`HeadWrite::give_back_held`].
#[cfg(target_os = "macos")]
const WINDOW_PART: usize = 1;

/// Fixed (format): both parts of a bar, its content view and its window.
#[cfg(target_os = "macos")]
const BOTH_PARTS: [bool; PAIR_PARTS] = [true; PAIR_PARTS];

/// Fixed (structure): the two values of a bar the head hides: its content view hidden, its window
/// ignoring the mouse.
#[cfg(target_os = "macos")]
const HIDDEN: BarValues = BarValues {
    hidden: true,
    ignores_mouse: true,
};

/// Our window in full screen, found, before its own buttons are read, as AppKit has it or as the
/// double of the tests does: where those buttons are read from, then the side of the call.
#[cfg(target_os = "macos")]
trait HeadWindow {
    /// The side of the call, once the window's own buttons are read.
    type Side: HeadSide;
    /// The window's own close, minimize and zoom, looked for by their kind in its views; `None` if
    /// one is missing.
    fn search(&self) -> Option<[<Self::Side as HeadSide>::Original; BUTTONS]>;
    /// The window's own close, minimize and zoom, through the references a head keeps; `None` if
    /// one gives nothing.
    fn load(
        &self,
        kept: &[<Self::Side as HeadSide>::Kept; BUTTONS],
    ) -> Option<[<Self::Side as HeadSide>::Original; BUTTONS]>;
    /// The side of the call, with the window's own buttons: close hidden, the answer of a window
    /// that has no head to hold; then the rest of what is found, the bar by the guard on close
    /// (presentation.md 16.3 (a)).
    fn adopt(
        self,
        originals: [<Self::Side as HeadSide>::Original; BUTTONS],
    ) -> Result<Self::Side, HeadAnswer>;
}

/// What the bridge reads and writes for a call: our window in full screen as AppKit has it, or the
/// double of the tests. Rectangles are in points from the window's top-left corner, except those
/// of the buttons of the window, which are in their common parent.
#[cfg(target_os = "macos")]
trait HeadSide {
    /// A button made by the factory.
    type Button;
    /// A view of the content view, kept to give a button its rank back.
    type View;
    /// One of the window's own buttons, as the call read it.
    type Original;
    /// The reference a head keeps to one of the window's own buttons.
    type Kept;
    /// The content view of a detached bar.
    type Content: BarPart;
    /// The window of a detached bar.
    type Window: BarPart;
    /// The references to keep to the window's own buttons this call read.
    fn keep(&self) -> [Self::Kept; BUTTONS];
    /// The width and the height of the window.
    fn window_pt(&self) -> [f64; PAIR_PARTS];
    /// The frames of close, minimize and zoom of the window, in their common parent.
    fn originals(&self) -> [RectPt; BUTTONS];
    /// What the guard found of the detached bar, as it found it (its parts, or why there are
    /// none; their values are read by [`read_bar`]), and the bar the head holds, lent to the call.
    fn bars(&mut self) -> (&GuardOf<Self>, &mut Option<HiddenOf<Self>>);
    /// Three buttons made by the factory, in no view yet; `None` if it refused one.
    fn make_buttons(&mut self) -> Option<[Self::Button; BUTTONS]>;
    /// The frame of a button.
    fn frame(&self, button: &Self::Button) -> RectPt;
    /// Whether a button is enabled.
    fn enabled(&self, button: &Self::Button) -> bool;
    /// Whether the hit test of the content view at the centre of `frame` gives the button.
    fn hits(&self, button: &Self::Button, frame: &RectPt) -> bool;
    /// The rank, in the content view, of each of `buttons` flagged in `which`, with the view just
    /// below it (none if it is the first): one copy of the list of children; `None` if one of them
    /// is not among them.
    fn ranks(
        &self,
        buttons: &[Self::Button; BUTTONS],
        which: [bool; BUTTONS],
    ) -> Option<[Option<Rank<Self::View>>; BUTTONS]>;
    /// Puts a button into the content view, above everything (also to put it above again).
    fn put_above(&mut self, button: &Self::Button);
    /// Puts a button of the content view back just above `below`, or below everything without.
    fn put_back_above(&mut self, button: &Self::Button, below: Option<&Self::View>);
    /// Enables or greys a button.
    fn set_enabled(&mut self, button: &Self::Button, enabled: bool);
    /// Writes the origin of a button so that it lies at `frame`, whose size is the one read.
    fn set_origin(&mut self, button: &Self::Button, frame: &RectPt);
    /// Takes a button out of its view.
    fn remove(&mut self, button: &Self::Button);
}

/// What the guard found of the detached bar, by the parts of the side `S`.
#[cfg(target_os = "macos")]
type GuardOf<S> = BarGuard<FoundBar<<S as HeadSide>::Content, <S as HeadSide>::Window>>;

/// The bar a head holds, by the parts of the side `S`.
#[cfg(target_os = "macos")]
type HiddenOf<S> = HiddenBar<<S as HeadSide>::Content, <S as HeadSide>::Window>;

/// The rank of a button among the children of the content view, read before the first write, and
/// the view just below it then.
#[cfg(target_os = "macos")]
struct Rank<V> {
    index: usize,
    below: Option<V>,
}

/// What the bridge says of the bar found, in an answer that holds.
#[cfg(target_os = "macos")]
fn state_of(bar: BarRead) -> BarState {
    match bar {
        BarRead::Guarded(_) => BarState::Hidden,
        BarRead::NotFound => BarState::NotFound,
        BarRead::InWindow => BarState::InWindow,
    }
}

/// Whether every value a write gives is finite: the guard of a call to the system, before any
/// write.
#[cfg(target_os = "macos")]
fn finite(write: &HeadWrite) -> bool {
    write
        .origins_pt
        .iter()
        .flatten()
        .flatten()
        .all(|value| value.is_finite())
}

/// What a head of the side `S` holds: its buttons and its references to the window's own.
#[cfg(target_os = "macos")]
type HeldBy<S> = HeadHeld<<S as HeadSide>::Button, <S as HeadSide>::Kept>;

/// The steps of presentation.md 16.16 (a) for F36: `plan` judged alone, before anything is read;
/// the window found (or the answer of a window that has no head to hold); its own buttons, looked
/// for by their kind if the head lends none of its own (one missing: no buttons), through the
/// references the head keeps if it does (one giving nothing: not held, nothing else read): the
/// search would give one of the head's buttons once they are in the content view; the two values
/// of the bar the guard found, read once the side is adopted and before the factory, nothing
/// written in between; the factory if the head lends no buttons; then the call. What the head
/// holds is lent to the call, which cannot let it go; the buttons the call made, and the
/// references to the window's buttons it read, go out with the answer only if the call holds them.
#[cfg(target_os = "macos")]
fn drive<W: HeadWindow>(
    plan: &mut dyn HeadPlan,
    held: Option<&HeldBy<W::Side>>,
    find: impl FnOnce() -> Result<Result<W, HeadAnswer>, BridgeError>,
) -> (Result<HeadAnswer, BridgeError>, Option<HeldBy<W::Side>>) {
    if !plan.judge_alone() {
        return (Err(BridgeError::ButtonRowInvalid), None);
    }
    let window = match find() {
        Ok(Ok(window)) => window,
        Ok(Err(answer)) => return (Ok(answer), None),
        Err(refused) => return (Err(refused), None),
    };
    let originals = match held {
        None => window.search().ok_or(HeadAnswer::NoButtons),
        Some(held) => window.load(&held.originals).ok_or(HeadAnswer::Unheld {
            why: UnheldWhy::SystemButtonsGone,
        }),
    };
    let mut side = match originals.and_then(|originals| window.adopt(originals)) {
        Ok(side) => side,
        Err(answer) => return (Ok(answer), None),
    };
    let bar = read_bar(side.bars().0);
    let mut made = None;
    let buttons: &[<W::Side as HeadSide>::Button; BUTTONS] = match held {
        Some(held) => &held.buttons,
        None => match side.make_buttons() {
            Some(buttons) => made.insert(buttons),
            None => {
                let why = UnheldWhy::FactoryRefused;
                return (Ok(HeadAnswer::Unheld { why }), None);
            }
        },
    };
    let answer = hold_on(&mut side, plan, buttons, held.is_none(), bar);
    let holds = matches!(answer, Ok(HeadAnswer::Held { .. }));
    let made = made.filter(|_| holds).map(|buttons| HeadHeld {
        buttons,
        originals: side.keep(),
    });
    (answer, made)
}

/// The steps of presentation.md 16.16 (a) for F36 once the buttons are lent or `made`, `bar` being
/// the bar found as read: every other read, the first step of the plan, the guard of the values to
/// write, the ranks, the writes under the guard that undoes them, the read back judged by the
/// plan, and, once held, the parts of the bar held the plan gives back given back and the bar
/// found kept.
#[cfg(target_os = "macos")]
fn hold_on<S: HeadSide>(
    side: &mut S,
    plan: &mut dyn HeadPlan,
    buttons: &[S::Button; BUTTONS],
    made: bool,
    bar: BarRead,
) -> Result<HeadAnswer, BridgeError> {
    // Every other read; buttons just made are in no view, never hit tested.
    let (frames, covered) = buttons_read(&*side, buttons, !made);
    let read = HeadRead {
        window_pt: side.window_pt(),
        system_buttons_pt: side.originals(),
        buttons_pt: frames,
        made,
        minimise_enabled: made && side.enabled(&buttons[MINIMIZE]),
        covered,
        bar,
        held_bar: {
            let (guard, held) = side.bars();
            bar_held(held.as_ref(), guard.found())
        },
    };
    // The first step of the plan, then the guard of the values to write.
    let write = match plan.first(&read) {
        HeadStep::Refused => return Err(BridgeError::ButtonRowInvalid),
        HeadStep::Unheld(why) => return Ok(HeadAnswer::Unheld { why }),
        HeadStep::Keep if made => return Err(BridgeError::ButtonRowInvalid),
        HeadStep::Keep => {
            return Ok(HeadAnswer::Held {
                buttons_pt: frames,
                bar: state_of(bar),
                wrote: false,
            });
        }
        HeadStep::Write(write) => write,
    };
    if !finite(&write) {
        return Err(BridgeError::ButtonRowInvalid);
    }
    // Before the first write: the rank of each held button to put above again, and, on the one
    // path where a plan greys a held minimize, whether it was enabled.
    let raise = if made { [false; BUTTONS] } else { write.raise };
    let ranks = if raise.contains(&true) {
        let Some(ranks) = side.ranks(buttons, raise) else {
            let why = UnheldWhy::OffTarget;
            return Ok(HeadAnswer::Unheld { why });
        };
        ranks
    } else {
        [const { None }; BUTTONS]
    };
    let enabled_before = (write.grey_minimise && !made).then(|| side.enabled(&buttons[MINIMIZE]));

    // The writes, each one kept by the guard that undoes it.
    let mut undo = HeadUndo {
        side,
        buttons,
        made,
        frames,
        moved: [false; BUTTONS],
        ranks,
        enabled_before,
        bar_read: None,
        armed: true,
    };
    if made {
        for button in buttons {
            undo.side.put_above(button);
        }
    }
    if write.grey_minimise {
        undo.side.set_enabled(&buttons[MINIMIZE], false);
    }
    for (index, origin) in write.origins_pt.iter().enumerate() {
        if let Some([left, top]) = *origin {
            let [_, _, width, height] = frames[index];
            undo.side
                .set_origin(&buttons[index], &[left, top, width, height]);
            undo.moved[index] = true;
        }
    }
    for (button, raised) in buttons.iter().zip(raise) {
        if raised {
            undo.side.put_above(button);
        }
    }
    if let (true, BarRead::Guarded(values), (BarGuard::Found(found), _)) =
        (write.hide_bar, bar, undo.side.bars())
    {
        write_bar(found, HIDDEN);
        undo.bar_read = Some(values);
    }

    // The read back, judged by the plan.
    let (back_frames, back_covered) = buttons_read(&*undo.side, buttons, true);
    let back = HeadBack {
        buttons_pt: back_frames,
        covered: back_covered,
    };
    if !plan.holds(&back) {
        undo.undo();
        let why = UnheldWhy::OffTarget;
        return Ok(HeadAnswer::Unheld { why });
    }
    undo.armed = false;
    let (guard, held) = undo.side.bars();
    if let Some(held) = held.as_ref() {
        give_bar_back(held, write.give_back_held);
    }
    if let (Some(before), Some(found)) = (write.keep_bar, guard.found()) {
        *held = Some(keep_bar(found, before));
    }
    Ok(HeadAnswer::Held {
        buttons_pt: back_frames,
        bar: state_of(bar),
        wrote: true,
    })
}

/// The frames of `buttons`, read, and whether each is not hit at the centre of its frame (`false`
/// for all, nothing hit tested, unless `hit_tested`).
#[cfg(target_os = "macos")]
fn buttons_read<S: HeadSide>(
    side: &S,
    buttons: &[S::Button; BUTTONS],
    hit_tested: bool,
) -> ([RectPt; BUTTONS], [bool; BUTTONS]) {
    let frames = buttons.each_ref().map(|button| side.frame(button));
    let covered =
        core::array::from_fn(|index| hit_tested && !side.hits(&buttons[index], &frames[index]));
    (frames, covered)
}

/// What a call wrote, kept from its first write on, to undo it all: the buttons made, the frames
/// and the ranks read, the enabled state of minimize read, the values read of the bar found.
/// Armed, it undoes when it is dropped, a panic of the plan included; the call that holds disarms
/// it.
#[cfg(target_os = "macos")]
struct HeadUndo<'a, S: HeadSide> {
    side: &'a mut S,
    buttons: &'a [S::Button; BUTTONS],
    made: bool,
    /// The frames read before the first write.
    frames: [RectPt; BUTTONS],
    /// The buttons whose origin was written.
    moved: [bool; BUTTONS],
    /// The rank read of each held button put above again.
    ranks: [Option<Rank<S::View>>; BUTTONS],
    /// Whether a held minimize was enabled, if the call greyed it.
    enabled_before: Option<bool>,
    /// The values read of the bar found, if the call hid it.
    bar_read: Option<BarValues>,
    armed: bool,
}

#[cfg(target_os = "macos")]
impl<S: HeadSide> HeadUndo<'_, S> {
    /// Undoes everything the call wrote, once: the bar found given the values read; the buttons
    /// made taken out of the view; the held buttons moved put back at the origin read, minimize
    /// given its enabled state read, and those put above put back at their rank read, from the
    /// lowest rank to the highest, each just above the view read below it (a view the call did not
    /// move, or a button already put back), so that the order of before comes back.
    fn undo(&mut self) {
        self.armed = false;
        if let (Some(values), (BarGuard::Found(found), _)) = (self.bar_read, self.side.bars()) {
            write_bar(found, values);
        }
        if self.made {
            for button in self.buttons {
                self.side.remove(button);
            }
            return;
        }
        for ((button, frame), moved) in self.buttons.iter().zip(&self.frames).zip(self.moved) {
            if moved {
                self.side.set_origin(button, frame);
            }
        }
        if let Some(enabled) = self.enabled_before {
            self.side.set_enabled(&self.buttons[MINIMIZE], enabled);
        }
        let mut order = [CLOSE, MINIMIZE, ZOOM];
        order.sort_unstable_by_key(|button| {
            self.ranks[*button]
                .as_ref()
                .map_or(usize::MAX, |rank| rank.index)
        });
        for button in order {
            if let Some(rank) = &self.ranks[button] {
                self.side
                    .put_back_above(&self.buttons[button], rank.below.as_ref());
            }
        }
    }
}

#[cfg(target_os = "macos")]
impl<S: HeadSide> Drop for HeadUndo<'_, S> {
    fn drop(&mut self) {
        if self.armed {
            self.undo();
        }
    }
}

/// Our window in full screen, found: the size of its frame (read once), its content view, its
/// style, its three buttons as the call read them, what the guard found of the detached bar (its
/// parts, not their values), and the slot of the bar the head holds, lent to the call.
#[cfg(target_os = "macos")]
struct AppKitHead<'h> {
    main: MainThreadMarker,
    window_size: NSSize,
    content: Retained<NSView>,
    style: NSWindowStyleMask,
    originals: [Retained<NSButton>; BUTTONS],
    found: BarGuard<FoundBar<Retained<NSView>, Retained<NSWindow>>>,
    held_bar: &'h mut Option<AppKitBar>,
}

/// Our window in full screen, found by steps 2 and 3 of presentation.md 16.4, before its own
/// buttons are read: the window, its style, and the slot of the bar the head holds, lent to the
/// call.
#[cfg(target_os = "macos")]
struct AppKitWindow<'h> {
    main: MainThreadMarker,
    window: Retained<NSWindow>,
    style: NSWindowStyleMask,
    held_bar: &'h mut Option<AppKitBar>,
}

#[cfg(target_os = "macos")]
impl<'h> AppKitWindow<'h> {
    /// The window of `view` and its style: no window or no title bar, no buttons; not in full
    /// screen, nothing more is read. Only reads; the marker proves the main thread.
    fn find(
        view: &NSView,
        main: MainThreadMarker,
        held_bar: &'h mut Option<AppKitBar>,
    ) -> Result<AppKitWindow<'h>, HeadAnswer> {
        let window = view.window().ok_or(HeadAnswer::NoButtons)?;
        let style = window.styleMask();
        if !style.contains(NSWindowStyleMask::Titled) {
            return Err(HeadAnswer::NoButtons);
        }
        if !style.contains(NSWindowStyleMask::FullScreen) {
            return Err(HeadAnswer::NotFullScreen);
        }
        Ok(AppKitWindow {
            main,
            window,
            style,
            held_bar,
        })
    }
}

#[cfg(target_os = "macos")]
impl<'h> HeadWindow for AppKitWindow<'h> {
    type Side = AppKitHead<'h>;

    /// `standardWindowButton`, three times: a button of the kind found in the views of the window,
    /// which, in full screen, is the window's own only while no button of the head is there.
    fn search(&self) -> Option<[Retained<NSButton>; BUTTONS]> {
        standard_buttons(&self.window)
    }

    /// The three references loaded, one message each, none written.
    fn load(&self, kept: &[Weak<NSButton>; BUTTONS]) -> Option<[Retained<NSButton>; BUTTONS]> {
        let [Some(close), Some(minimize), Some(zoom)] = kept.each_ref().map(Weak::load) else {
            return None;
        };
        Some([close, minimize, zoom])
    }

    /// Steps 3 to 5 of presentation.md 16.4: close hidden, its content view, the detached bar by
    /// the guard on close (16.3 (a)), its parts only, the size of the window. Only reads.
    fn adopt(self, originals: [Retained<NSButton>; BUTTONS]) -> Result<AppKitHead<'h>, HeadAnswer> {
        let close = &originals[CLOSE];
        if close.isHidden() {
            return Err(HeadAnswer::NoButtons);
        }
        let window = self.window;
        let content = window.contentView().ok_or(HeadAnswer::NoButtons)?;
        let found = match close.window() {
            None => BarGuard::NotFound,
            Some(bar) if Retained::as_ptr(&bar) == Retained::as_ptr(&window) => BarGuard::InWindow,
            Some(bar) => match bar.contentView() {
                Some(bar_content) if close.isDescendantOf(&bar_content) => {
                    BarGuard::Found(FoundBar {
                        window: bar,
                        content: bar_content,
                    })
                }
                _ => BarGuard::NotFound,
            },
        };
        Ok(AppKitHead {
            main: self.main,
            window_size: window.frame().size,
            content,
            style: self.style,
            originals,
            found,
            held_bar: self.held_bar,
        })
    }
}

/// A rectangle of AppKit as it is read, in its own coordinates, its top as its origin's height.
#[cfg(target_os = "macos")]
fn as_read(rect: NSRect) -> RectPt {
    [
        rect.origin.x,
        rect.origin.y,
        rect.size.width,
        rect.size.height,
    ]
}

#[cfg(target_os = "macos")]
impl HeadSide for AppKitHead<'_> {
    type Button = Retained<NSButton>;
    type View = Retained<NSView>;
    type Original = Retained<NSButton>;
    type Kept = Weak<NSButton>;
    type Content = Retained<NSView>;
    type Window = Retained<NSWindow>;

    /// Three weak references: three boxes of `objc2`, on the one call that makes the head's
    /// buttons and holds.
    fn keep(&self) -> [Weak<NSButton>; BUTTONS] {
        self.originals.each_ref().map(Weak::from_retained)
    }

    fn window_pt(&self) -> [f64; PAIR_PARTS] {
        [self.window_size.width, self.window_size.height]
    }

    /// Their frames in their common parent: the differences along the row and the heights are
    /// what is read of them, the parent's height never.
    fn originals(&self) -> [RectPt; BUTTONS] {
        self.originals
            .each_ref()
            .map(|button| as_read(button.frame()))
    }

    fn bars(&mut self) -> (&GuardOf<Self>, &mut Option<AppKitBar>) {
        (&self.found, self.held_bar)
    }

    fn make_buttons(&mut self) -> Option<[Retained<NSButton>; BUTTONS]> {
        three_buttons(|kind| {
            NSWindow::standardWindowButton_forStyleMask(kind, self.style, self.main)
        })
    }

    fn frame(&self, button: &Retained<NSButton>) -> RectPt {
        top_left_of(
            self.window_size.height,
            self.content.convertRect_toView(button.frame(), None),
        )
        .parts()
    }

    fn enabled(&self, button: &Retained<NSButton>) -> bool {
        button.isEnabled()
    }

    /// The point is the centre of `frame` in the window's coordinates: the coordinates of the
    /// parent of the content view, the frame of the window, which covers it from its origin
    /// (presentation.md 16.4 step 8, to be checked by 16.12 (k)). A view is a descendant of
    /// itself: the button hit, or a view within it, both answer yes.
    fn hits(&self, button: &Retained<NSButton>, frame: &RectPt) -> bool {
        let [left, top, width, height] = *frame;
        let centre = NSPoint::new(
            left + width * HALF,
            self.window_size.height - (top + height * HALF),
        );
        self.content
            .hitTest(centre)
            .is_some_and(|hit| hit.isDescendantOf(button))
    }

    /// One pass over the children of the content view, the view before each kept as the one below
    /// it; the buttons compared by address. The three buttons are three views: a child is one of
    /// them at most, so the view below it is handed over, not retained once more.
    fn ranks(
        &self,
        buttons: &[Retained<NSButton>; BUTTONS],
        which: [bool; BUTTONS],
    ) -> Option<[Option<Rank<Retained<NSView>>>; BUTTONS]> {
        let mut ranks = [const { None }; BUTTONS];
        let mut below: Option<Retained<NSView>> = None;
        for (index, child) in self.content.subviews().iter().enumerate() {
            for ((rank, button), flagged) in ranks.iter_mut().zip(buttons).zip(which) {
                let button: &NSView = button;
                if flagged && core::ptr::eq::<NSView>(&*child, button) {
                    *rank = Some(Rank {
                        index,
                        below: below.take(),
                    });
                }
            }
            below = Some(child);
        }
        let all_found = ranks
            .iter()
            .zip(which)
            .all(|(rank, flagged)| !flagged || rank.is_some());
        all_found.then_some(ranks)
    }

    fn put_above(&mut self, button: &Retained<NSButton>) {
        self.content
            .addSubview_positioned_relativeTo(button, NSWindowOrderingMode::Above, None);
    }

    /// Just above `below` (`Above`, the view given), or below every sibling without it (`Below`,
    /// no view).
    fn put_back_above(&mut self, button: &Retained<NSButton>, below: Option<&Retained<NSView>>) {
        let mode = if below.is_some() {
            NSWindowOrderingMode::Above
        } else {
            NSWindowOrderingMode::Below
        };
        self.content
            .addSubview_positioned_relativeTo(button, mode, below.map(|view| &**view));
    }

    fn set_enabled(&mut self, button: &Retained<NSButton>, enabled: bool) {
        button.setEnabled(enabled);
    }

    fn set_origin(&mut self, button: &Retained<NSButton>, frame: &RectPt) {
        let in_window = window_rect_of(self.window_size.height, &Rect::of(*frame));
        let in_content = self.content.convertRect_fromView(in_window, None);
        button.setFrameOrigin(in_content.origin);
    }

    fn remove(&mut self, button: &Retained<NSButton>) {
        button.removeFromSuperview();
    }
}

#[cfg(all(test, target_os = "macos"))]
mod tests {
    use core::ptr::NonNull;
    use std::cell::Cell;
    use std::rc::Rc;

    use objc2::runtime::NSObject;
    use raw_window_handle::{UiKitWindowHandle, WebWindowHandle};

    use super::*;

    /// The size of the window of the double, in points.
    const WINDOW: [f64; PAIR_PARTS] = [1512.0, 982.0];

    /// The window's own buttons in their parent, as the system lays them out.
    const SYSTEM: [RectPt; BUTTONS] = [
        [7.0, 6.0, 14.0, 16.0],
        [27.0, 6.0, 14.0, 16.0],
        [47.0, 6.0, 14.0, 16.0],
    ];

    /// The origins the plans of the tests write.
    const PLACE: [[f64; PAIR_PARTS]; BUTTONS] = [[6.0, 18.0], [26.0, 18.0], [46.0, 18.0]];

    /// A bar shown, taking the mouse.
    const SHOWN: BarValues = BarValues {
        hidden: false,
        ignores_mouse: false,
    };

    /// Views of the content view that are not buttons: two below the buttons, and the surface,
    /// which covers them.
    const A: usize = 100;
    const B: usize = 101;
    const SURFACE: usize = 102;

    /// The two windows and the two content views the bars of the double are made of.
    const FIRST: usize = 0;
    const SECOND: usize = 1;

    /// The window's own close, minimize and zoom.
    const ORIGINALS: [usize; BUTTONS] = [200, 201, 202];

    /// Everything the double holds: what a call may write, and nothing else.
    #[derive(Debug)]
    struct State {
        /// The frames of the buttons made, by their number.
        frames: Vec<RectPt>,
        enabled: Vec<bool>,
        /// The children of the content view, from the lowest.
        views: Vec<usize>,
        /// Whether each window of a bar ignores the mouse, shared with the parts that are windows.
        windows: Rc<[Cell<bool>; 2]>,
        /// Whether each content view of a bar is hidden, shared with the parts that are content
        /// views.
        contents: Rc<[Cell<bool>; 2]>,
        /// The bar the head holds.
        held: Option<HiddenBar<DoublePart, DoublePart>>,
    }

    /// What the double holds, as seen at one moment: its state, the values of the parts copied,
    /// the bar held by the indices of its window and of its content view, and its values from
    /// before.
    #[derive(Debug, PartialEq)]
    struct Seen {
        frames: Vec<RectPt>,
        enabled: Vec<bool>,
        views: Vec<usize>,
        windows: [bool; 2],
        contents: [bool; 2],
        held: Option<(usize, usize, BarValues)>,
    }

    /// A part of a bar of the double, by its index (`FIRST`, `SECOND`) among the parts of its kind:
    /// its value lives in the array of the double it shares (the windows or the content views),
    /// and its reads and writes are counted with the double's.
    #[derive(Debug, Clone)]
    struct DoublePart {
        index: usize,
        values: Rc<[Cell<bool>; 2]>,
        reads: Rc<Cell<usize>>,
        writes: Rc<Cell<usize>>,
        /// Kept, the reference gives nothing, as one of AppKit once its object is freed; set only
        /// by a test.
        let_go: bool,
    }

    /// The five gestures on the indices of the double; a kept part gives nothing once let go.
    impl BarPart for DoublePart {
        type Kept = DoublePart;

        fn kept_as(&self, kept: &DoublePart) -> bool {
            kept.index == self.index && Rc::ptr_eq(&kept.values, &self.values)
        }

        fn write(&self, value: bool) {
            self.writes.set(self.writes.get() + 1);
            self.values[self.index].set(value);
        }

        fn keep(&self) -> DoublePart {
            self.clone()
        }

        fn write_kept(kept: &DoublePart, value: bool) -> bool {
            if kept.let_go {
                return false;
            }
            kept.write(value);
            true
        }

        fn read(&self) -> bool {
            self.reads.set(self.reads.get() + 1);
            self.values[self.index].get()
        }
    }

    /// Our window in full screen: buttons that may refuse to move, a factory that may refuse, the
    /// bar the window's own close is in (its window and content view) or the reason none is found.
    ///
    /// Its search by kind does what AppKit does (presentation.md 16.16 (a), the original buttons
    /// kept by the head): the window's own button while it is in our window (case A); a button of
    /// the head of that kind once it is in the content view and the window's own is out of our
    /// window (case C); the window's own, out of our window, while no button of the head is there
    /// (case B). A close of the head read for the window's own is in our window.
    struct Double {
        state: State,
        /// The bar found, by the indices of its window and of its content view.
        found: Option<(usize, usize)>,
        /// What the guard found of the bar for the call: its parts, or why there are none.
        guard: BarGuard<FoundBar<DoublePart, DoublePart>>,
        /// Why the guard finds no bar where `found` is `None`: `NotFound` or `InWindow`.
        elsewhere: BarRead,
        factory_refuses: bool,
        buttons_stay: bool,
        /// AppKit let the window's own buttons go: the references a head keeps give nothing.
        originals_gone: bool,
        /// One of the window's own buttons is missing: the search by kind gives nothing.
        search_misses: bool,
        /// The window's own buttons, as the call read them.
        adopted: [usize; BUTTONS],
        /// The searches by kind.
        searches: Cell<usize>,
        /// The reads, those of the parts of the bars included.
        reads: Rc<Cell<usize>>,
        /// The writes, those of the parts of the bars included.
        writes: Rc<Cell<usize>>,
    }

    impl Double {
        /// A window in full screen, its bar found shown (the first window, the first content
        /// view), no head yet.
        fn new() -> Self {
            Double {
                state: State {
                    frames: Vec::new(),
                    enabled: Vec::new(),
                    views: vec![A, B],
                    windows: Rc::default(),
                    contents: Rc::default(),
                    held: None,
                },
                found: Some((FIRST, FIRST)),
                guard: BarGuard::NotFound,
                elsewhere: BarRead::NotFound,
                factory_refuses: false,
                buttons_stay: false,
                originals_gone: false,
                search_misses: false,
                adopted: ORIGINALS,
                searches: Cell::new(0),
                reads: Rc::default(),
                writes: Rc::default(),
            }
        }

        /// What the double holds now.
        fn seen(&self) -> Seen {
            let values = |values: &[Cell<bool>; 2]| values.each_ref().map(Cell::get);
            Seen {
                frames: self.state.frames.clone(),
                enabled: self.state.enabled.clone(),
                views: self.state.views.clone(),
                windows: values(&self.state.windows),
                contents: values(&self.state.contents),
                held: self
                    .state
                    .held
                    .as_ref()
                    .map(|held| (held.window.index, held.content.index, held.before)),
            }
        }

        /// The part of the index `index` among `values`.
        fn part(&self, values: &Rc<[Cell<bool>; 2]>, index: usize) -> DoublePart {
            DoublePart {
                index,
                values: Rc::clone(values),
                reads: Rc::clone(&self.reads),
                writes: Rc::clone(&self.writes),
                let_go: false,
            }
        }

        fn wrote(&self) {
            self.writes.set(self.writes.get() + 1);
        }

        /// A button made by the factory, not one of the window's own.
        fn made(&self, button: usize) -> bool {
            button < self.state.frames.len()
        }

        /// The bar the guard finds on the close the call read: none on a close of the head, which
        /// is in our window.
        fn found_bar(&self) -> Option<(usize, usize)> {
            self.found.filter(|_| !self.made(self.adopted[CLOSE]))
        }

        fn read(&self) {
            self.reads.set(self.reads.get() + 1);
        }

        fn at(&self, view: usize) -> Option<usize> {
            self.state.views.iter().position(|seen| *seen == view)
        }

        /// A head held by a first call (buttons 0, 1 and 2 at [`PLACE`], its bar the one found,
        /// hidden), then the content view of the bar replaced by AppKit: the bar found is the
        /// first window with the second content view, shown.
        fn held_then_replaced(views: &[usize]) -> Self {
            let mut double = Double::new();
            let (answer, made) = call(&mut double, &mut TestPlan::writing(), None);
            assert!(matches!(answer, Ok(HeadAnswer::Held { .. })), "{answer:?}");
            let made = made.map(|held| (held.buttons, held.originals));
            assert_eq!(made, Some((HELD.buttons, HELD.originals)));
            double.state.views = views.to_vec();
            double.found = Some((FIRST, SECOND));
            double.reads.set(0);
            double.writes.set(0);
            double
        }
    }

    impl HeadWindow for &mut Double {
        type Side = Self;

        fn search(&self) -> Option<[usize; BUTTONS]> {
            self.searches.set(self.searches.get() + 1);
            if self.search_misses {
                return None;
            }
            if self.found.is_none() && self.elsewhere == BarRead::InWindow {
                return Some(ORIGINALS);
            }
            Some(core::array::from_fn(|kind| {
                let of_the_head = self
                    .state
                    .views
                    .iter()
                    .copied()
                    .find(|view| self.made(*view) && *view % BUTTONS == kind);
                of_the_head.unwrap_or(ORIGINALS[kind])
            }))
        }

        fn load(&self, kept: &[usize; BUTTONS]) -> Option<[usize; BUTTONS]> {
            (!self.originals_gone).then_some(*kept)
        }

        /// The guard on the close read: a close of the head is in our window.
        fn adopt(self, originals: [usize; BUTTONS]) -> Result<Self, HeadAnswer> {
            self.adopted = originals;
            let in_window = self.made(originals[CLOSE]) || self.elsewhere == BarRead::InWindow;
            self.guard = match self.found_bar() {
                Some((window, content)) => BarGuard::Found(FoundBar {
                    content: self.part(&self.state.contents, content),
                    window: self.part(&self.state.windows, window),
                }),
                None if in_window => BarGuard::InWindow,
                None => BarGuard::NotFound,
            };
            Ok(self)
        }
    }

    impl HeadSide for &mut Double {
        type Button = usize;
        type View = usize;
        type Original = usize;
        type Kept = usize;
        type Content = DoublePart;
        type Window = DoublePart;

        fn keep(&self) -> [usize; BUTTONS] {
            self.adopted
        }

        fn window_pt(&self) -> [f64; PAIR_PARTS] {
            self.read();
            WINDOW
        }

        fn originals(&self) -> [RectPt; BUTTONS] {
            self.read();
            core::array::from_fn(|kind| {
                let button = self.adopted[kind];
                if self.made(button) {
                    self.state.frames[button]
                } else {
                    SYSTEM[kind]
                }
            })
        }

        fn bars(&mut self) -> (&GuardOf<Self>, &mut Option<HiddenOf<Self>>) {
            (&self.guard, &mut self.state.held)
        }

        fn make_buttons(&mut self) -> Option<[usize; BUTTONS]> {
            if self.factory_refuses {
                return None;
            }
            let first = self.state.frames.len();
            for _ in 0..BUTTONS {
                self.state.frames.push([0.0, 0.0, 14.0, 16.0]);
                self.state.enabled.push(true);
            }
            Some([first, first + 1, first + 2])
        }

        fn frame(&self, button: &usize) -> RectPt {
            self.read();
            self.state.frames[*button]
        }

        fn enabled(&self, button: &usize) -> bool {
            self.read();
            self.state.enabled[*button]
        }

        /// Hit if it is in the content view and the surface is not above it.
        fn hits(&self, button: &usize, _frame: &RectPt) -> bool {
            self.read();
            self.at(*button)
                .is_some_and(|at| !self.state.views[at..].contains(&SURFACE))
        }

        fn ranks(
            &self,
            buttons: &[usize; BUTTONS],
            which: [bool; BUTTONS],
        ) -> Option<[Option<Rank<usize>>; BUTTONS]> {
            self.read();
            let mut ranks = [const { None }; BUTTONS];
            for ((rank, button), flagged) in ranks.iter_mut().zip(buttons).zip(which) {
                if flagged {
                    let index = self.at(*button)?;
                    let below = index.checked_sub(1).map(|below| self.state.views[below]);
                    *rank = Some(Rank { index, below });
                }
            }
            Some(ranks)
        }

        fn put_above(&mut self, button: &usize) {
            self.wrote();
            self.state.views.retain(|view| view != button);
            self.state.views.push(*button);
        }

        fn put_back_above(&mut self, button: &usize, below: Option<&usize>) {
            self.wrote();
            self.state.views.retain(|view| view != button);
            let at = below
                .and_then(|below| self.at(*below))
                .map_or(0, |at| at + 1);
            self.state.views.insert(at, *button);
        }

        fn set_enabled(&mut self, button: &usize, enabled: bool) {
            self.wrote();
            self.state.enabled[*button] = enabled;
        }

        fn set_origin(&mut self, button: &usize, frame: &RectPt) {
            self.wrote();
            if !self.buttons_stay {
                self.state.frames[*button][0] = frame[0];
                self.state.frames[*button][1] = frame[1];
            }
        }

        fn remove(&mut self, button: &usize) {
            self.wrote();
            self.state.views.retain(|view| view != button);
        }
    }

    /// A plan of the tests: each step answers as set; it may panic at `holds`.
    struct TestPlan {
        alone: bool,
        first: HeadStep,
        holds: bool,
        panics_at_holds: bool,
        read: Option<HeadRead>,
    }

    impl TestPlan {
        /// A plan that writes every origin at [`PLACE`], greys minimize, hides the bar found and
        /// keeps it shown before, and holds.
        fn writing() -> Self {
            TestPlan {
                alone: true,
                first: HeadStep::Write(HeadWrite {
                    origins_pt: PLACE.map(Some),
                    raise: [false; BUTTONS],
                    grey_minimise: true,
                    hide_bar: true,
                    keep_bar: Some(SHOWN),
                    give_back_held: [false; PAIR_PARTS],
                }),
                holds: true,
                panics_at_holds: false,
                read: None,
            }
        }

        /// A plan whose first step is `first`, and which holds.
        fn answering(first: HeadStep) -> Self {
            TestPlan {
                first,
                ..TestPlan::writing()
            }
        }
    }

    impl HeadPlan for TestPlan {
        fn judge_alone(&mut self) -> bool {
            self.alone
        }

        fn first(&mut self, read: &HeadRead) -> HeadStep {
            self.read = Some(*read);
            self.first
        }

        fn holds(&mut self, _back: &HeadBack) -> bool {
            assert!(!self.panics_at_holds, "the plan of the test stops at holds");
            self.holds
        }
    }

    /// A call on `double`, by `plan`, the head lending `held`.
    fn call(
        double: &mut Double,
        plan: &mut TestPlan,
        held: Option<&HeadHeld<usize, usize>>,
    ) -> (
        Result<HeadAnswer, BridgeError>,
        Option<HeadHeld<usize, usize>>,
    ) {
        drive(plan, held, || Ok(Ok(double)))
    }

    /// What the head of [`Double::held_then_replaced`] holds: the buttons it made, the window's
    /// own read by the call that made them.
    const HELD: HeadHeld<usize, usize> = HeadHeld {
        buttons: [0, 1, 2],
        originals: ORIGINALS,
    };

    /// A plan that moves the three held buttons down, puts close and minimize above, hides the
    /// bar found, keeps it, gives back the content view of the bar held; it holds as `holds` says.
    fn moving(holds: bool) -> TestPlan {
        TestPlan {
            holds,
            ..TestPlan::answering(HeadStep::Write(HeadWrite {
                origins_pt: PLACE.map(|[left, top]| Some([left, top + 10.0])),
                raise: [true, true, false],
                grey_minimise: false,
                hide_bar: true,
                keep_bar: Some(SHOWN),
                give_back_held: [true, false],
            }))
        }
    }

    /// `plan_refused_reads_and_writes_nothing`: a plan that does not hold alone is refused before
    /// anything is read; a plan that refuses on the reading, of buttons just made, writes nothing
    /// and leaves them in no view; a plan that keeps buttons just made is refused, nothing
    /// written. Red if the plan is judged after the first read, or a keep of buttons just made is
    /// answered as held.
    #[test]
    fn plan_refused_reads_and_writes_nothing() {
        let mut double = Double::new();
        let mut searched = false;
        let mut alone = TestPlan {
            alone: false,
            ..TestPlan::writing()
        };
        let (answer, made) = drive(&mut alone, None, || {
            searched = true;
            Ok(Ok(&mut double))
        });
        assert_eq!(answer, Err(BridgeError::ButtonRowInvalid));
        assert_eq!(
            BridgeError::ButtonRowInvalid.code(),
            "gpu.surface.button_row_invalid"
        );
        assert!(made.is_none());
        assert!(!searched, "the window searched before the plan was judged");
        assert_eq!(double.reads.get(), 0, "read before the plan was judged");

        for first in [HeadStep::Refused, HeadStep::Keep] {
            let mut double = Double::new();
            let before = double.state.views.clone();
            let (answer, made) = call(&mut double, &mut TestPlan::answering(first), None);
            assert_eq!(answer, Err(BridgeError::ButtonRowInvalid), "{first:?}");
            assert!(made.is_none(), "{first:?}: buttons kept");
            assert_eq!(double.writes.get(), 0, "{first:?}: written");
            assert_eq!(
                double.state.views, before,
                "{first:?}: a button put in a view"
            );
        }
    }

    /// The plan says no gap of the system: `Unheld { NoSystemGap }`, nothing written, no buttons
    /// kept. Red if anything is.
    #[test]
    fn no_system_gap_writes_nothing() {
        let mut double = Double::new();
        let mut plan = TestPlan::answering(HeadStep::Unheld(UnheldWhy::NoSystemGap));
        let (answer, made) = call(&mut double, &mut plan, None);
        let why = UnheldWhy::NoSystemGap;
        assert_eq!(answer, Ok(HeadAnswer::Unheld { why }));
        assert!(made.is_none());
        assert_eq!(double.writes.get(), 0);
    }

    /// `non_finite_write_refused_before_any_write`: a write with a value not finite is refused
    /// before the first write and before the ranks are read, for buttons just made and for buttons
    /// held. Red if the guard of the values comes after the first write.
    #[test]
    fn non_finite_write_refused_before_any_write() {
        let mut write = HeadWrite {
            raise: [true; BUTTONS],
            ..match TestPlan::writing().first {
                HeadStep::Write(write) => write,
                other => panic!("{other:?}"),
            }
        };
        write.origins_pt[ZOOM] = Some([f64::NAN, 18.0]);
        let mut double = Double::new();
        let (answer, made) = call(
            &mut double,
            &mut TestPlan::answering(HeadStep::Write(write)),
            None,
        );
        assert_eq!(answer, Err(BridgeError::ButtonRowInvalid));
        assert!(made.is_none());
        assert_eq!(double.writes.get(), 0, "written before the guard");

        let mut double = Double::held_then_replaced(&[A, 0, 1, 2]);
        let before = double.seen();
        let plan = &mut TestPlan::answering(HeadStep::Write(write));
        let (answer, _) = call(&mut double, plan, Some(&HELD));
        assert_eq!(answer, Err(BridgeError::ButtonRowInvalid));
        assert_eq!((double.writes.get(), &double.seen()), (0, &before));
    }

    /// `unheld_leaves_nothing_written`: a plan moves held buttons, puts close and minimize above,
    /// hides a new bar that shares its window with the bar held, then does not hold: everything is
    /// as before the call (frames, order of the views, values of both bars, the bar held), from
    /// three orders of the views; the same when the plan stops at `holds` (caught here); a held
    /// button no longer in the content view: `Unheld`, nothing written; buttons just made that do
    /// not hold: taken out of the view, the bar found given its values back. Red if the old bar is
    /// given back before the read back, the ranks are not undone, undone in the fixed order close,
    /// minimize, zoom (the second order), or from the highest rank (the third order), or the guard
    /// is taken out.
    #[test]
    fn unheld_leaves_nothing_written() {
        let starts: [&[usize]; 3] = [
            &[A, 0, B, 1, SURFACE, 2],
            &[A, 1, 0, SURFACE, 2],
            &[A, 0, 1, SURFACE, 2],
        ];
        for start in starts {
            let mut double = Double::held_then_replaced(start);
            let before = double.seen();
            let (answer, made) = call(&mut double, &mut moving(false), Some(&HELD));
            let why = UnheldWhy::OffTarget;
            assert_eq!(answer, Ok(HeadAnswer::Unheld { why }), "{start:?}");
            assert!(made.is_none());
            assert!(
                double.writes.get() > 0,
                "{start:?}: nothing was written to undo"
            );
            assert_eq!(double.seen(), before, "{start:?}");

            let mut double = Double::held_then_replaced(start);
            let mut stops = TestPlan {
                panics_at_holds: true,
                ..moving(true)
            };
            let stopped = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
                let _ = call(&mut double, &mut stops, Some(&HELD));
            }));
            assert!(stopped.is_err(), "the plan of the test did not stop");
            assert_eq!(double.seen(), before, "{start:?}: stopped at holds");
        }

        let mut double = Double::held_then_replaced(&[A, 1, SURFACE, 2]);
        let before = double.seen();
        let (answer, _) = call(&mut double, &mut moving(true), Some(&HELD));
        let why = UnheldWhy::OffTarget;
        assert_eq!(answer, Ok(HeadAnswer::Unheld { why }));
        assert_eq!((double.writes.get(), &double.seen()), (0, &before));

        let mut double = Double::new();
        double.buttons_stay = true;
        let before = double.seen();
        let mut plan = TestPlan {
            holds: false,
            ..TestPlan::writing()
        };
        let (answer, made) = call(&mut double, &mut plan, None);
        assert_eq!(answer, Ok(HeadAnswer::Unheld { why }));
        assert!(made.is_none(), "buttons kept by a call that does not hold");
        let after = double.seen();
        assert_eq!(after.views, before.views);
        assert_eq!(
            (after.windows, after.contents),
            (before.windows, before.contents)
        );
    }

    /// `held_gives_back_only_the_parts_not_shared`: a bar whose content view AppKit replaced, its
    /// window kept: once the call holds, the old content view gets its value back, the window
    /// shared stays as the head hid it, and the head keeps the bar found with the values the plan
    /// gives. Red if the part shared is given back too.
    #[test]
    fn held_gives_back_only_the_parts_not_shared() {
        let mut double = Double::held_then_replaced(&[A, 0, 1, 2]);
        assert!(double.seen().windows[FIRST], "hidden by the first call");
        let (answer, made) = call(&mut double, &mut moving(true), Some(&HELD));
        assert!(
            matches!(answer, Ok(HeadAnswer::Held { wrote: true, .. })),
            "{answer:?}"
        );
        assert!(made.is_none());
        let after = double.seen();
        assert!(
            !after.contents[FIRST],
            "the old content view not given back"
        );
        assert!(after.windows[FIRST], "the window shared given back");
        assert!(after.contents[SECOND], "the new content view not hidden");
        assert_eq!(after.held, Some((FIRST, SECOND, SHOWN)));
    }

    /// `replaced_in_part_then_given_back_gives_each_part_its_value` (presentation.md 16.16, the bar
    /// replaced in part), in two cases: (a) the content view replaced in the same window, (b) the
    /// same content view in another window. A first call holds and hides the bar; the double
    /// replaces the part; the second call, whose plan gives what the plan of the caller gives (the
    /// values from before the first call, the part not shared given back), reads the bar found with
    /// the values of its own parts, each read on its own, and the two parts compared each to its
    /// own, and answers `Held { bar: Hidden, wrote: true }`; then the giving back of
    /// `release_full_screen_head` and of the drop of a head: every part of both bars has its value
    /// from before the first call, and the bar is said given back; with the same references once
    /// the objects of one part or of both are let go, each part still giving an object is written,
    /// and the bar is said given back while one does, not once none does. Red if the value read is
    /// kept for the part shared, if the window is compared twice, if the flags of the two parts are
    /// crossed, if the giving back at the exit is bounded to the parts not shared, if the two
    /// fields are crossed at the read, if one part is read for both fields, or if the bar is said
    /// given back whatever its references give, or only while both give an object.
    #[test]
    fn replaced_in_part_then_given_back_gives_each_part_its_value() {
        // The case, the bar found once the part is replaced (window, content view), the parts of
        // the bar held the plan gives back (content view, window), the parts the read finds the
        // same (window, content view), and the values the read finds on the bar found: in (a), the
        // new content view shown and the window shared ignoring the mouse, as the first call wrote
        // it; in (b), the content view shared hidden and the new window taking the mouse.
        let cases = [
            (
                "the content view replaced in the same window",
                (FIRST, SECOND),
                [true, false],
                (true, false),
                BarValues {
                    hidden: false,
                    ignores_mouse: true,
                },
            ),
            (
                "the same content view in another window",
                (SECOND, FIRST),
                [false, true],
                (false, true),
                BarValues {
                    hidden: true,
                    ignores_mouse: false,
                },
            ),
        ];
        for (case, found, give_back_held, (same_window, same_content), values) in cases {
            let mut double = Double::new();
            let before = double.seen();
            let (answer, made) = call(&mut double, &mut TestPlan::writing(), None);
            assert!(
                matches!(
                    answer,
                    Ok(HeadAnswer::Held {
                        bar: BarState::Hidden,
                        ..
                    })
                ),
                "{case}: the first call: {answer:?}"
            );
            let held = made.unwrap_or_else(|| panic!("{case}: no buttons held"));

            double.found = Some(found);
            let mut plan = TestPlan::answering(HeadStep::Write(HeadWrite {
                origins_pt: [None; BUTTONS],
                raise: [false; BUTTONS],
                grey_minimise: false,
                hide_bar: true,
                keep_bar: Some(SHOWN),
                give_back_held,
            }));
            let (answer, _) = call(&mut double, &mut plan, Some(&held));
            assert!(
                matches!(
                    answer,
                    Ok(HeadAnswer::Held {
                        bar: BarState::Hidden,
                        wrote: true,
                        ..
                    })
                ),
                "{case}: the call that follows: {answer:?}"
            );
            let read = plan
                .read
                .unwrap_or_else(|| panic!("{case}: the plan was not asked"));
            assert_eq!(
                read.bar,
                BarRead::Guarded(values),
                "{case}: the values of the bar found"
            );
            let compared = HeldBarRead::Held {
                same_window,
                same_content,
                kept: SHOWN,
            };
            assert_eq!(read.held_bar, compared, "{case}: the parts compared");

            let held = double
                .state
                .held
                .take()
                .unwrap_or_else(|| panic!("{case}: no bar held"));
            let kept_with =
                |content_let_go: bool, window_let_go: bool| HiddenBar::<DoublePart, DoublePart> {
                    content: DoublePart {
                        let_go: content_let_go,
                        ..held.content.clone()
                    },
                    window: DoublePart {
                        let_go: window_let_go,
                        ..held.window.clone()
                    },
                    before: held.before,
                };
            let given_back = give_whole_bar_back(Some(kept_with(false, false)));
            assert!(given_back, "{case}: the bar not said given back");
            let after = double.seen();
            assert_eq!(
                (after.windows, after.contents),
                (before.windows, before.contents),
                "{case}: (windows ignoring the mouse, content views hidden), the head given back"
            );

            // The same references once AppKit let the objects of some go: each part still giving
            // an object is written, and the bar is said given back while one does.
            for (content_let_go, window_let_go) in [(true, false), (false, true), (true, true)] {
                let writes = double.writes.get();
                let said = give_whole_bar_back(Some(kept_with(content_let_go, window_let_go)));
                let alive = usize::from(!content_let_go) + usize::from(!window_let_go);
                assert_eq!(
                    (said, double.writes.get() - writes),
                    (alive > 0, alive),
                    "{case}: (said given back, parts written), the content view let go \
                     {content_let_go}, the window let go {window_let_go}"
                );
            }
        }
    }

    /// `weak_reference_still_gives_only_its_object` (presentation.md 16.16, the bar replaced in
    /// part): on the real runtime of Objective-C, with no window and off the main thread, a weak
    /// reference gives its own object, not another object alive, and nothing once its object is
    /// freed. The comparison a part of AppKit is matched with (its gesture `kept_as`), and the one
    /// of the container of the buttons of a window (`TitleBar::holds`). Red if the comparison is
    /// only whether the reference gives something, or always true; red if the reference still
    /// gives an object once its own is freed, the case where the head writes nothing to a part.
    #[test]
    fn weak_reference_still_gives_only_its_object() {
        let object = NSObject::new();
        let other = NSObject::new();
        let weak = Weak::from_retained(&object);
        assert!(still_gives(&weak, &object), "its own object not given");
        assert!(!still_gives(&weak, &other), "another object alive given");
        drop(object);
        assert!(
            weak.load().is_none(),
            "an object given once its own is freed"
        );
    }

    /// A giving back of the tests: what it reads is set; each gesture written, in order, in `done`.
    struct DoubleGiveBack<'d> {
        read: GiveBackRead,
        done: &'d mut Vec<&'static str>,
    }

    impl GiveBackSide for DoubleGiveBack<'_> {
        fn read(&mut self) -> GiveBackRead {
            self.done.push("read");
            self.read
        }

        fn put_away_bar_window(&mut self) {
            self.done.push("put away");
        }

        fn give_back(self) -> bool {
            self.done.push("given back");
            true
        }
    }

    /// A plan of the tests that gives the same order whatever it reads, and keeps what it read.
    struct OrderPlan {
        put_away: bool,
        read: Option<GiveBackRead>,
    }

    impl GiveBackPlan for OrderPlan {
        fn order(&mut self, read: &GiveBackRead) -> GiveBackOrder {
            self.read = Some(*read);
            GiveBackOrder {
                put_away_bar_window: self.put_away,
            }
        }
    }

    /// The reading of a finished exit that leaves the window of the bar on the screen.
    const LEFT_ON_SCREEN: GiveBackRead = GiveBackRead {
        our_window: true,
        full_screen: false,
        bar_window: BarWindowSeen {
            exists: true,
            ours: false,
            on_screen: true,
        },
        content_in: ContentIn::BarWindow,
    };

    /// The giving back on `read`, the plan ordering `put_away`: its answer and its gestures.
    fn given_back(read: GiveBackRead, put_away: bool) -> (HeadGivenBack, Vec<&'static str>) {
        let mut done = Vec::new();
        let mut plan = OrderPlan {
            put_away,
            read: None,
        };
        let answer = give_back_planned(
            DoubleGiveBack {
                read,
                done: &mut done,
            },
            &mut plan,
        );
        assert_eq!(plan.read, Some(read), "the plan did not get what was read");
        (answer, done)
    }

    /// presentation.md 16.17 (d), (f) 6: the giving back reads everything first, puts the window
    /// of the bar away only on the plan's order, before anything else is written, never when that
    /// window, as read, is ours or gone (the order refused, and said), always removes the buttons
    /// and gives the values back, and tells where the content view was. Red if a window is put
    /// away without the order, or if an order on our window or on a window gone is carried out. The
    /// order carried out after the values given back: the posed fault is refused by the compiler,
    /// its refusal recorded (the giving back takes the side). The drop of a head goes through no
    /// side: a window it would take off the screen is seen on the real AppKit, by the shown test
    /// `full_screen_head_dropped_after_the_exit_puts_nothing_away`.
    #[test]
    fn release_follows_the_give_back_order() {
        let (answer, done) = given_back(LEFT_ON_SCREEN, true);
        assert_eq!(done, ["read", "put away", "given back"]);
        assert!(answer.bar_window_put_away && !answer.order_refused);
        assert!(answer.buttons_removed && answer.bar_given_back);
        assert_eq!(answer.content_in, ContentIn::BarWindow);

        let (answer, done) = given_back(LEFT_ON_SCREEN, false);
        assert_eq!(done, ["read", "given back"], "put away without the order");
        assert!(!answer.bar_window_put_away && !answer.order_refused);

        let refused = [
            (
                "our window",
                BarWindowSeen {
                    ours: true,
                    ..LEFT_ON_SCREEN.bar_window
                },
            ),
            (
                "a window gone",
                BarWindowSeen {
                    exists: false,
                    on_screen: false,
                    ..LEFT_ON_SCREEN.bar_window
                },
            ),
        ];
        for (case, bar_window) in refused {
            let read = GiveBackRead {
                bar_window,
                content_in: ContentIn::OurWindow,
                ..LEFT_ON_SCREEN
            };
            let (answer, done) = given_back(read, true);
            assert_eq!(done, ["read", "given back"], "{case} put away");
            assert!(
                answer.order_refused && !answer.bar_window_put_away,
                "{case}"
            );
            assert_eq!(answer.content_in, ContentIn::OurWindow);
        }
    }

    /// presentation.md 16.17 (f) 9, its part of the kind of the window: a handle of another kind
    /// than AppKit (the web; UIKit, under macOS) is refused, `gpu.surface.window_kind_unsupported`,
    /// before any message: the part of AppKit, which sends them, never runs; a handle of AppKit
    /// runs it. Red if the refusal is removed.
    #[test]
    fn leave_full_screen_refuses_another_kind_before_any_message() {
        let ran = Cell::new(false);
        let appkit_part = |_| {
            ran.set(true);
            Ok(true)
        };
        let others = [
            RawWindowHandle::Web(WebWindowHandle::new(1)),
            RawWindowHandle::UiKit(UiKitWindowHandle::new(NonNull::dangling())),
        ];
        for other in others {
            let answer = leave_by_kind(other, appkit_part);
            assert_eq!(
                answer.map_err(BridgeError::code),
                Err("gpu.surface.window_kind_unsupported"),
                "{other:?} not refused"
            );
            assert!(!ran.get(), "a message sent for {other:?}");
        }
        let appkit = RawWindowHandle::AppKit(AppKitWindowHandle::new(NonNull::dangling()));
        assert_eq!(leave_by_kind(appkit, appkit_part), Ok(true));
        assert!(
            ran.get(),
            "the part of AppKit not run for a handle of AppKit"
        );
    }

    /// The factory refuses: `Unheld { FactoryRefused }`, the plan never asked, nothing written.
    /// Red if anything is.
    #[test]
    fn factory_refused_writes_nothing() {
        let mut double = Double::new();
        double.factory_refuses = true;
        let mut plan = TestPlan::writing();
        let (answer, made) = call(&mut double, &mut plan, None);
        let why = UnheldWhy::FactoryRefused;
        assert_eq!(answer, Ok(HeadAnswer::Unheld { why }));
        assert!(made.is_none() && plan.read.is_none());
        assert_eq!(double.writes.get(), 0);
    }

    /// A first call reads the buttons just made (not covered, minimize enabled) and holds them;
    /// a second call whose plan keeps reads the held buttons, writes nothing, makes nothing and
    /// answers the frames read. Red if anything is written or made, or the reading is another.
    #[test]
    fn second_call_writes_nothing() {
        let mut double = Double::new();
        let mut plan = TestPlan::writing();
        let (answer, made) = call(&mut double, &mut plan, None);
        let read = plan
            .read
            .unwrap_or_else(|| panic!("the plan was not asked"));
        assert!(read.made && read.minimise_enabled && read.covered == [false; BUTTONS]);
        assert_eq!(read.bar, BarRead::Guarded(SHOWN));
        assert!(matches!(
            answer,
            Ok(HeadAnswer::Held {
                bar: BarState::Hidden,
                wrote: true,
                ..
            })
        ));
        let held = made.unwrap_or_else(|| panic!("no buttons held"));
        assert!(
            !double.state.enabled[held.buttons[MINIMIZE]],
            "minimize not greyed"
        );
        double.writes.set(0);
        let mut keep = TestPlan::answering(HeadStep::Keep);
        let (answer, again) = call(&mut double, &mut keep, Some(&held));
        let buttons_pt = held.buttons.map(|button| double.state.frames[button]);
        assert_eq!(
            answer,
            Ok(HeadAnswer::Held {
                buttons_pt,
                bar: BarState::Hidden,
                wrote: false
            })
        );
        assert!(again.is_none() && double.writes.get() == 0);
        assert_eq!(double.state.frames.len(), BUTTONS, "buttons made again");
        let read = keep
            .read
            .unwrap_or_else(|| panic!("the plan was not asked"));
        let same = HeldBarRead::Held {
            same_window: true,
            same_content: true,
            kept: SHOWN,
        };
        assert_eq!((read.made, read.held_bar), (false, same));
    }

    /// `originals_kept_from_the_call_that_made_the_buttons`: a first call looks for the window's
    /// own buttons by their kind, makes the head's and holds, keeping the references to the
    /// window's; a second call reads them through those references: its plan gets the frames of
    /// the window's own, the bar found by the guard is the one held, the answer is `Held { bar:
    /// Hidden, wrote: false }`, and nothing is looked for by its kind. Red if the window's buttons
    /// are looked for by their kind at every call (the head's close found instead, in our window).
    #[test]
    fn originals_kept_from_the_call_that_made_the_buttons() {
        let mut double = Double::new();
        let (answer, made) = call(&mut double, &mut TestPlan::writing(), None);
        assert!(
            matches!(
                answer,
                Ok(HeadAnswer::Held {
                    bar: BarState::Hidden,
                    wrote: true,
                    ..
                })
            ),
            "{answer:?}"
        );
        assert_eq!(
            double.searches.get(),
            1,
            "the first call looked for nothing"
        );
        let held = made.unwrap_or_else(|| panic!("no buttons held"));
        assert_eq!(held.originals, ORIGINALS, "another button kept");

        double.searches.set(0);
        double.writes.set(0);
        let mut keep = TestPlan::answering(HeadStep::Keep);
        let (answer, _) = call(&mut double, &mut keep, Some(&held));
        let read = keep
            .read
            .unwrap_or_else(|| panic!("the plan was not asked"));
        assert_eq!(
            read.system_buttons_pt, SYSTEM,
            "the plan got the frames of other buttons than the window's own"
        );
        assert_eq!(read.bar, BarRead::Guarded(HIDDEN));
        let same = HeldBarRead::Held {
            same_window: true,
            same_content: true,
            kept: SHOWN,
        };
        assert_eq!(read.held_bar, same);
        let buttons_pt = held.buttons.map(|button| double.state.frames[button]);
        assert_eq!(
            answer,
            Ok(HeadAnswer::Held {
                buttons_pt,
                bar: BarState::Hidden,
                wrote: false
            })
        );
        assert_eq!(double.searches.get(), 0, "looked for by their kind");
        assert_eq!(double.writes.get(), 0);
    }

    /// `originals_gone_unheld_writes_nothing`: a reference the head keeps gives nothing:
    /// `Unheld { SystemButtonsGone }`, nothing looked for by its kind, nothing else read, the plan
    /// not asked, nothing written. Red if the call falls back on the search by kind (it finds the
    /// head's buttons and holds, `InWindow`), or answers `NoButtons`.
    #[test]
    fn originals_gone_unheld_writes_nothing() {
        let mut double = Double::new();
        let (_, made) = call(&mut double, &mut TestPlan::writing(), None);
        let held = made.unwrap_or_else(|| panic!("no buttons held"));
        double.originals_gone = true;
        double.searches.set(0);
        double.reads.set(0);
        double.writes.set(0);
        let before = double.seen();
        let mut plan = TestPlan::writing();
        let (answer, again) = call(&mut double, &mut plan, Some(&held));
        let why = UnheldWhy::SystemButtonsGone;
        assert_eq!(answer, Ok(HeadAnswer::Unheld { why }));
        assert!(again.is_none(), "buttons given out");
        assert!(plan.read.is_none(), "the plan was asked");
        assert_eq!(double.searches.get(), 0, "looked for by their kind");
        assert_eq!(double.reads.get(), 0, "read after a reference gave nothing");
        assert_eq!((double.writes.get(), &double.seen()), (0, &before));
    }

    /// `no_original_on_the_first_call_answers_no_buttons`: the head holds nothing yet and the
    /// search by kind misses one of the window's own buttons: `NoButtons`, nothing read, the plan
    /// not asked, the factory not called, nothing written, nothing given out. Red if the call
    /// answers `Unheld { SystemButtonsGone }` (the answer of a reference that gives nothing,
    /// which needs a head held), or goes on to the factory.
    #[test]
    fn no_original_on_the_first_call_answers_no_buttons() {
        let mut double = Double::new();
        double.search_misses = true;
        let before = double.seen();
        let mut plan = TestPlan::writing();
        let (answer, made) = call(&mut double, &mut plan, None);
        assert_eq!(answer, Ok(HeadAnswer::NoButtons));
        assert!(made.is_none(), "buttons given out");
        assert!(plan.read.is_none(), "the plan was asked");
        assert_eq!(double.searches.get(), 1, "not looked for by their kind");
        assert_eq!(double.reads.get(), 0, "read after a button was missing");
        assert!(double.state.frames.is_empty(), "the factory was called");
        assert_eq!((double.writes.get(), &double.seen()), (0, &before));
    }

    /// `originals_kept_through_the_animated_entry`: a first call while the window's own close is
    /// still in our window (the animation of the entry) holds, `InWindow`, and keeps the references
    /// all the same; AppKit then puts the window's buttons in a detached bar; the second call finds
    /// the bar through them and hides it: `Held { bar: Hidden, wrote: true }`, the plan getting the
    /// frames of the window's own. It proves the logic of the bridge, not what AppKit does. Red if
    /// the references are kept only when the bar is found, as those of the bar are.
    #[test]
    fn originals_kept_through_the_animated_entry() {
        let mut double = Double::new();
        double.found = None;
        double.elsewhere = BarRead::InWindow;
        let (answer, made) = call(&mut double, &mut TestPlan::writing(), None);
        assert!(
            matches!(
                answer,
                Ok(HeadAnswer::Held {
                    bar: BarState::InWindow,
                    wrote: true,
                    ..
                })
            ),
            "{answer:?}"
        );
        let held = made.unwrap_or_else(|| panic!("no buttons held"));

        double.found = Some((FIRST, FIRST));
        double.searches.set(0);
        let mut plan = TestPlan::writing();
        let (answer, _) = call(&mut double, &mut plan, Some(&held));
        assert!(
            matches!(
                answer,
                Ok(HeadAnswer::Held {
                    bar: BarState::Hidden,
                    wrote: true,
                    ..
                })
            ),
            "{answer:?}"
        );
        let read = plan
            .read
            .unwrap_or_else(|| panic!("the plan was not asked"));
        assert_eq!(
            read.system_buttons_pt, SYSTEM,
            "the plan got the frames of other buttons than the window's own"
        );
        let after = double.seen();
        assert!(
            after.contents[FIRST] && after.windows[FIRST],
            "the bar not hidden"
        );
        assert_eq!(after.held, Some((FIRST, FIRST, SHOWN)));
        assert_eq!(double.searches.get(), 0, "looked for by their kind");
    }

    /// The guard does not hold (no bar, or our close button in our window): the buttons are held,
    /// nothing is written on a bar, nothing kept, and the state says so. Red if a bar is written
    /// or kept, or if the state is another.
    #[test]
    fn bar_not_found_is_never_written() {
        for (elsewhere, state) in [
            (BarRead::NotFound, BarState::NotFound),
            (BarRead::InWindow, BarState::InWindow),
        ] {
            let mut double = Double::new();
            double.found = None;
            double.elsewhere = elsewhere;
            let before = double.seen();
            let (answer, _) = call(&mut double, &mut TestPlan::writing(), None);
            assert!(
                matches!(answer, Ok(HeadAnswer::Held { bar, .. }) if bar == state),
                "{answer:?}"
            );
            let after = double.seen();
            assert_eq!(
                (after.windows, after.contents, after.held),
                (before.windows, before.contents, None)
            );
        }
    }

    /// While the head holds its buttons, no call makes another set, whatever it answers: a plan
    /// refused, no gap of the system, buttons off the target, a call that holds, a second call.
    /// Red if a call gives out a set of its own, or if the factory is called more than once.
    #[test]
    fn one_set_made_while_the_head_holds_its_buttons() {
        let mut double = Double::new();
        let (_, head) = call(&mut double, &mut TestPlan::writing(), None);
        let head = head.unwrap_or_else(|| panic!("no buttons held by the first call"));
        let plans = [
            TestPlan::answering(HeadStep::Refused),
            TestPlan::answering(HeadStep::Unheld(UnheldWhy::NoSystemGap)),
            TestPlan {
                holds: false,
                ..TestPlan::writing()
            },
            TestPlan::writing(),
            TestPlan::answering(HeadStep::Keep),
        ];
        for mut plan in plans {
            let (_, made) = call(&mut double, &mut plan, Some(&head));
            assert!(made.is_none(), "{:?} gave out a set", plan.first);
        }
        assert_eq!(double.state.frames.len(), BUTTONS, "sets of buttons made");
    }

    fn assert_near(is: f64, wanted: f64, what: &str) {
        assert!(
            (is - wanted).abs() <= 1e-9,
            "{what}: {is} where {wanted} was due"
        );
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
