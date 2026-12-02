//! The three buttons of the system in the header of a window (F35; `docs/design/gpu.md` §10 and
//! its appendix, P210; `docs/design/presentation.md` 15.3 and 16.16).
//!
//! Under macOS, the close, minimize and zoom buttons of a window are moved into a row of the
//! window's own header. This module reads, writes and reads back; it computes nothing. Where the
//! buttons go, what counts as at the target and what is kept are said by the plan of the caller
//! ([`TitleBarPlan`]), which the module drives step by step during one call: the plan judged
//! alone, every read, the first step of the plan on what is read, the writes, the read back judged
//! by the plan, and rule R if it does not hold, all in one call.
//!
//! **All or nothing**: every read and every refusal comes before the first write. Once written,
//! undoing never depends on the plan: if its putting back is not finite, or if the call stops
//! after the first write (a panic of the plan), a guard writes back the frames read before the
//! first write, a copy.
//!
//! The form of the title bar (a container, child of the frame of the window, that holds the
//! buttons) is not an interface Apple documents: a bar not built so answers
//! [`ButtonsPlacement::Unplaced`], never a crash. Every message is a safe method of
//! `objc2-app-kit`, on the main thread (the caller holds the marker, P154); the view is taken from
//! the handle by the one conversion the surface uses (P169), and no other `unsafe` is here.
//!
//! Under UIKit, a view answers [`ButtonsPlacement::NoButtons`], touching nothing.
//!
//! The row of the head held in full screen ([`ButtonRow`]) and the few computations it shares with
//! it (the side the buttons start from, the centre in the row, the rectangle of the group) are
//! the head's (`full_screen_head`).

use objc2::MainThreadMarker;
use raw_window_handle::{RawWindowHandle, WindowHandle};

use crate::BridgeError;

#[cfg(target_os = "macos")]
use objc2::rc::{Retained, Weak};
#[cfg(target_os = "macos")]
use objc2_app_kit::{NSButton, NSView, NSWindow, NSWindowButton, NSWindowStyleMask};
#[cfg(target_os = "macos")]
use objc2_foundation::{NSArray, NSPoint, NSRect, NSSize};

#[cfg(target_os = "macos")]
use crate::surface::{appkit_view, view_of};

/// Fixed (structure): the standard buttons of a window, in this order: close, minimize, zoom.
pub(crate) const BUTTONS: usize = 3;

/// Fixed (structure): the rank of close among the three buttons.
#[cfg(target_os = "macos")]
pub(crate) const CLOSE: usize = 0;

/// Fixed (structure): the rank of minimize among the three buttons.
#[cfg(target_os = "macos")]
pub(crate) const MINIMIZE: usize = 1;

/// Fixed (structure): the rank of zoom (the green button) among the three buttons.
#[cfg(target_os = "macos")]
pub(crate) const ZOOM: usize = 2;

/// Fixed (structure): the kinds of the three buttons, in their ranks.
#[cfg(target_os = "macos")]
const KINDS: [NSWindowButton; BUTTONS] = [
    NSWindowButton::CloseButton,
    NSWindowButton::MiniaturizeButton,
    NSWindowButton::ZoomButton,
];

/// Fixed (format): the parts of a rectangle given out, in this order: left, top, width, height.
pub(crate) const RECT_PARTS: usize = 4;

/// Fixed (format): the parts of a point (left, top) or of a size (width, height).
const PAIR_PARTS: usize = 2;

/// Fixed (math): half of a length; the centre of a frame read, and a button centred in its row by
/// half the room left.
#[cfg(target_os = "macos")]
pub(crate) const HALF: f64 = 0.5;

/// A rectangle: `[left, top, width, height]`, points from the window's top-left corner.
pub type RectPt = [f64; RECT_PARTS];

/// What the bridge read of a title bar; nothing in it is decided.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct TitleBarRead {
    /// The width and the height of the window.
    pub window_pt: [f64; PAIR_PARTS],
    /// The frame of the container of the title bar, brought to the window.
    pub container_pt: RectPt,
    /// The frame of the container as it is in its parent (the frame of the window).
    pub container_in_frame_pt: RectPt,
    /// The frames of close, minimize and zoom, brought to the window.
    pub buttons_pt: [RectPt; BUTTONS],
}

/// What the plan gives to write: the frame of the container, then the origin (left, top) of each
/// button; the size of a button is never written.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct TitleBarWrite {
    /// The frame of the container.
    pub container_pt: RectPt,
    /// The origin of close, minimize and zoom: left, top.
    pub origins_pt: [[f64; PAIR_PARTS]; BUTTONS],
}

/// The numbers of a place, as the plan gives them with a write: kept by [`TitleBarPlace`] with its
/// container, never read by the bridge, and handed back to the plan by
/// [`restore_system_buttons`].
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct PlaceNumbers {
    /// The height of the container.
    pub height_pt: f64,
    /// The buttons start from the right edge.
    pub from_right: bool,
    /// Each button's offsets: down from the container's top, across from its starting side.
    pub offsets_pt: [[f64; PAIR_PARTS]; BUTTONS],
}

/// What the plan decides on the first reading of a call.
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum TitleBarStep {
    /// Refused (`gpu.surface.button_row_invalid`), nothing written.
    Refused,
    /// A bar of another form: [`ButtonsPlacement::Unplaced`], nothing written.
    OtherForm,
    /// Nothing to write: [`ButtonsPlacement::Placed`], `moved: false`.
    Keep,
    /// Write `write`, and keep `before` with the container if the write holds.
    Write {
        /// What to write.
        write: TitleBarWrite,
        /// The numbers of the place read, kept by the [`TitleBarPlace`] given back.
        before: PlaceNumbers,
    },
}

/// The plan of the caller, driven by the bridge during one call, on the main thread: the bridge
/// passes what it read, and writes only what a step gives back. It is expected pure and total;
/// whatever it gives or does, the bridge never leaves the buttons half placed.
pub trait TitleBarPlan {
    /// Before anything is read: whether the row and the tolerance hold, judged alone.
    fn judge_alone(&mut self) -> bool;
    /// The first reading; `kept`: the place given back, for a putting back only.
    fn first(&mut self, read: &TitleBarRead, kept: Option<&PlaceNumbers>) -> TitleBarStep;
    /// Whether the write, read back, holds.
    fn holds(&mut self, back: &TitleBarRead) -> bool;
    /// Rule R: the place read before, into the container as it is `now`.
    fn put_back(&mut self, now: &TitleBarRead) -> TitleBarWrite;
    /// Whether the putting back, read back, leaves the buttons as they were before the call.
    fn as_before(&mut self, back: &TitleBarRead) -> bool;
}

/// The row of the head held in full screen, in points from the window's top-left corner.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct ButtonRow {
    /// The top of the row, from the top of the window.
    pub top_pt: f64,
    /// The height of the row; the buttons are centred in it.
    pub height_pt: f64,
    /// The margin of the first button (close) from the window's starting side: the left edge, or
    /// the right one in a language written from right to left.
    pub left_pt: f64,
    /// How far a frame read may be from its target and still be at it.
    pub tolerance_pt: f64,
}

/// The place of the buttons as the system had it, read before a call wrote: the container of the
/// title bar (by a weak reference, never by its address), and the numbers of the place the plan
/// gave with the write, kept as given, never read here.
///
/// `Clone`, not `Copy` (a clone makes a new weak reference); neither `Send` nor `Sync`: it holds a
/// view of AppKit, of the main thread only.
#[derive(Debug, Clone)]
pub struct TitleBarPlace {
    /// The container of the title bar, as long as AppKit keeps it.
    #[cfg(target_os = "macos")]
    bar: Weak<NSView>,
    /// The numbers of the place, handed back to the plan by a putting back.
    #[cfg(target_os = "macos")]
    numbers: PlaceNumbers,
    /// No place exists where no buttons are ever placed.
    #[cfg(not(target_os = "macos"))]
    never: core::convert::Infallible,
}

impl TitleBarPlace {
    /// Whether both containers still exist and are the same object.
    pub fn same_bar(&self, other: &TitleBarPlace) -> bool {
        #[cfg(target_os = "macos")]
        {
            match (self.bar.load(), other.bar.load()) {
                (Some(mine), Some(theirs)) => Retained::as_ptr(&mine) == Retained::as_ptr(&theirs),
                _ => false,
            }
        }
        #[cfg(not(target_os = "macos"))]
        {
            let _ = other;
            match self.never {}
        }
    }

    /// Whether the container still exists: AppKit has not let it go.
    pub fn bar_alive(&self) -> bool {
        #[cfg(target_os = "macos")]
        {
            self.bar.load().is_some()
        }
        #[cfg(not(target_os = "macos"))]
        {
            match self.never {}
        }
    }
}

/// What a call did with the buttons.
#[derive(Debug, Clone)]
pub enum ButtonsPlacement {
    /// The buttons are at the target: `buttons_pt` are the frames of close, minimize and zoom,
    /// read (read back if the call wrote); `moved` says whether the call wrote; `before` is the
    /// place read at the start of the call, given only when it wrote.
    Placed {
        /// The frames of the three buttons, read.
        buttons_pt: [RectPt; BUTTONS],
        /// Whether the call wrote anything.
        moved: bool,
        /// The place read at the start of the call, given only by a call that wrote.
        before: Option<TitleBarPlace>,
    },
    /// Left where the system put them, nothing written: the window is in full screen, or AppKit
    /// rebuilt the title bar since the place given to [`restore_system_buttons`] was read.
    SystemPlaced,
    /// No buttons to place: no title bar, the buttons hidden, a view without a window, UIKit.
    NoButtons,
    /// Not placed: the bar is not built as expected (nothing written), or the frames were read
    /// back off the target and the place read before was put back. `as_before`: the buttons are
    /// exactly as they were before the call; `false`: AppKit laid them out itself meanwhile, at a
    /// place of its own.
    Unplaced {
        /// Whether the buttons are exactly as before the call.
        as_before: bool,
    },
}

/// Places the three buttons of the system of `window` where `plan` says (F35).
///
/// In this order: `plan` judged alone (false: `gpu.surface.button_row_invalid`, nothing read); the
/// view of the handle, its window, the window's style (full screen: [`SystemPlaced`]; no title
/// bar: [`NoButtons`]), its three standard buttons (one missing, or close hidden: [`NoButtons`]),
/// the container of its title bar (not found: [`Unplaced`]); the reading, and the first step of
/// the plan on it: refused (`gpu.surface.button_row_invalid`), another form ([`Unplaced`]),
/// nothing to write ([`Placed`], `moved: false`), or a write; a write with a value not finite is
/// refused (`gpu.surface.button_row_invalid`); the parent of the buttons checked (a bar of another
/// form: [`Unplaced`], nothing written); the write, read back and judged by the plan; off the
/// target, rule R as the plan gives it, read back, and [`Unplaced`].
///
/// Refused, before anything is read: a handle of another kind than AppKit or UIKit, or a view of
/// another class (`gpu.surface.window_kind_unsupported`).
///
/// [`SystemPlaced`]: ButtonsPlacement::SystemPlaced
/// [`NoButtons`]: ButtonsPlacement::NoButtons
/// [`Unplaced`]: ButtonsPlacement::Unplaced
/// [`Placed`]: ButtonsPlacement::Placed
pub fn place_system_buttons(
    window: &WindowHandle<'_>,
    main: MainThreadMarker,
    plan: &mut dyn TitleBarPlan,
) -> Result<ButtonsPlacement, BridgeError> {
    match window.as_raw() {
        #[cfg(target_os = "macos")]
        RawWindowHandle::AppKit(handle) => drive(plan, None, || {
            Ok(TitleBar::find(
                appkit_view(view_of(handle.ns_view, window))?,
                main,
            ))
        })
        .map(ButtonsPlacement::from),
        #[cfg(not(target_os = "macos"))]
        RawWindowHandle::UiKit(_) => {
            let _ = main;
            judged(plan).map(|()| ButtonsPlacement::NoButtons)
        }
        _ => Err(BridgeError::WindowKindUnsupported),
    }
}

/// Puts `place` back into the title bar of `window` as it is now, by the rule R `plan` follows
/// (F35).
///
/// The same steps as [`place_system_buttons`] up to the container; then, if the container found is
/// not the one of `place` (its weak reference gives no object, or another view: AppKit rebuilt the
/// bar), [`SystemPlaced`], the plan not called and nothing written; else the numbers `place` keeps
/// are handed to the first step of the plan, and the call goes on as a placement.
///
/// [`SystemPlaced`]: ButtonsPlacement::SystemPlaced
pub fn restore_system_buttons(
    window: &WindowHandle<'_>,
    main: MainThreadMarker,
    place: &TitleBarPlace,
    plan: &mut dyn TitleBarPlan,
) -> Result<ButtonsPlacement, BridgeError> {
    match window.as_raw() {
        #[cfg(target_os = "macos")]
        RawWindowHandle::AppKit(handle) => drive(plan, Some((&place.bar, &place.numbers)), || {
            Ok(TitleBar::find(
                appkit_view(view_of(handle.ns_view, window))?,
                main,
            ))
        })
        .map(ButtonsPlacement::from),
        #[cfg(not(target_os = "macos"))]
        RawWindowHandle::UiKit(_) => {
            let _ = (main, place);
            judged(plan).map(|()| ButtonsPlacement::NoButtons)
        }
        _ => Err(BridgeError::WindowKindUnsupported),
    }
}

/// `plan` judged alone: `gpu.surface.button_row_invalid` if it does not hold.
fn judged(plan: &mut dyn TitleBarPlan) -> Result<(), BridgeError> {
    if plan.judge_alone() {
        Ok(())
    } else {
        Err(BridgeError::ButtonRowInvalid)
    }
}

/// A row every value of which is finite and not negative, of some height, its bottom (the height
/// the container grows to) finite too, with a tolerance above zero; else
/// `gpu.surface.button_row_invalid`.
pub(crate) fn check_row(row: &ButtonRow) -> Result<(), BridgeError> {
    let placed = [row.top_pt, row.height_pt, row.left_pt];
    if placed
        .iter()
        .any(|value| !value.is_finite() || *value < 0.0)
        || row.height_pt <= 0.0
        || !(row.top_pt + row.height_pt).is_finite()
    {
        return Err(BridgeError::ButtonRowInvalid);
    }
    check_tolerance(row.tolerance_pt)
}

/// A tolerance finite and above zero; else `gpu.surface.button_row_invalid`.
fn check_tolerance(tolerance_pt: f64) -> Result<(), BridgeError> {
    if tolerance_pt.is_finite() && tolerance_pt > 0.0 {
        Ok(())
    } else {
        Err(BridgeError::ButtonRowInvalid)
    }
}

/// A row at least as high as each button read; else `gpu.surface.button_row_invalid`.
#[cfg(target_os = "macos")]
pub(crate) fn check_fits(
    row_height_pt: f64,
    button_heights: [f64; BUTTONS],
) -> Result<(), BridgeError> {
    if button_heights.iter().any(|height| row_height_pt < *height) {
        Err(BridgeError::ButtonRowInvalid)
    } else {
        Ok(())
    }
}

/// A rectangle in points, from the window's top-left corner, `top` going down.
#[cfg(target_os = "macos")]
#[derive(Debug, Clone, Copy, PartialEq)]
pub(crate) struct Rect {
    pub(crate) left: f64,
    pub(crate) top: f64,
    pub(crate) width: f64,
    pub(crate) height: f64,
}

#[cfg(target_os = "macos")]
impl Rect {
    /// The rectangle of its parts: left, top, width, height.
    fn of([left, top, width, height]: RectPt) -> Self {
        Rect {
            left,
            top,
            width,
            height,
        }
    }

    pub(crate) fn right(&self) -> f64 {
        self.left + self.width
    }

    /// The rectangle given out: left, top, width, height.
    pub(crate) fn parts(&self) -> RectPt {
        [self.left, self.top, self.width, self.height]
    }
}

/// A rectangle of the window's coordinates (origin at the bottom), from its top-left corner, in a
/// window `window_height` high.
#[cfg(target_os = "macos")]
pub(crate) fn top_left_of(window_height: f64, rect: NSRect) -> Rect {
    Rect {
        left: rect.origin.x,
        top: window_height - (rect.origin.y + rect.size.height),
        width: rect.size.width,
        height: rect.size.height,
    }
}

/// A rectangle from the window's top-left corner, in the window's coordinates, in a window
/// `window_height` high.
#[cfg(target_os = "macos")]
pub(crate) fn window_rect_of(window_height: f64, rect: &Rect) -> NSRect {
    NSRect::new(
        NSPoint::new(rect.left, window_height - rect.top - rect.height),
        NSSize::new(rect.width, rect.height),
    )
}

/// The button `button_of` gives for each of the three kinds, in their ranks; `None` if it gives
/// none for one.
#[cfg(target_os = "macos")]
pub(crate) fn three_buttons(
    button_of: impl FnMut(NSWindowButton) -> Option<Retained<NSButton>>,
) -> Option<[Retained<NSButton>; BUTTONS]> {
    let [Some(close), Some(minimize), Some(zoom)] = KINDS.map(button_of) else {
        return None;
    };
    Some([close, minimize, zoom])
}

/// The three standard buttons of `window`, in their ranks; `None` if one is missing.
#[cfg(target_os = "macos")]
pub(crate) fn standard_buttons(window: &NSWindow) -> Option<[Retained<NSButton>; BUTTONS]> {
    three_buttons(|kind| window.standardWindowButton(kind))
}

/// The top of a button `height` high, centred in `row`, from the window's top.
#[cfg(target_os = "macos")]
pub(crate) fn top_in_row(row: &ButtonRow, height: f64) -> f64 {
    row.top_pt + (row.height_pt - height) * HALF
}

/// The side the buttons start from: the left, or the right in a language written from right to
/// left (close is then the rightmost).
#[cfg(target_os = "macos")]
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Side {
    Left,
    Right,
}

/// The side the buttons start from, read from their frames.
#[cfg(target_os = "macos")]
pub(crate) fn side_of(buttons: &[Rect; BUTTONS]) -> Side {
    if buttons[CLOSE].left > buttons[ZOOM].left {
        Side::Right
    } else {
        Side::Left
    }
}

/// Whether `a` is within `tolerance` of `b`.
#[cfg(target_os = "macos")]
pub(crate) fn near(a: f64, b: f64, tolerance: f64) -> bool {
    (a - b).abs() <= tolerance
}

/// The rectangle of the three buttons.
#[cfg(target_os = "macos")]
pub(crate) fn group_of(buttons: &[Rect; BUTTONS]) -> Rect {
    let left = buttons.iter().map(|b| b.left).fold(f64::INFINITY, f64::min);
    let top = buttons.iter().map(|b| b.top).fold(f64::INFINITY, f64::min);
    let right = buttons
        .iter()
        .map(Rect::right)
        .fold(f64::NEG_INFINITY, f64::max);
    let bottom = buttons
        .iter()
        .map(|b| b.top + b.height)
        .fold(f64::NEG_INFINITY, f64::max);
    Rect {
        left,
        top,
        width: right - left,
        height: bottom - top,
    }
}

/// A place and the container it was read in, as the core sees it: `B` is AppKit's weak reference,
/// or the identity of a container of the double of the tests.
#[cfg(target_os = "macos")]
struct Held<B> {
    bar: B,
    numbers: PlaceNumbers,
}

/// What the core did; [`ButtonsPlacement`] once the container is AppKit's.
#[cfg(target_os = "macos")]
enum Answer<B> {
    Placed {
        buttons: [RectPt; BUTTONS],
        moved: bool,
        before: Option<Held<B>>,
    },
    /// An answer that holds no container.
    Said(ButtonsPlacement),
}

#[cfg(target_os = "macos")]
impl From<Answer<Weak<NSView>>> for ButtonsPlacement {
    fn from(answer: Answer<Weak<NSView>>) -> Self {
        match answer {
            Answer::Placed {
                buttons,
                moved,
                before,
            } => ButtonsPlacement::Placed {
                buttons_pt: buttons,
                moved,
                before: before.map(|held| TitleBarPlace {
                    bar: held.bar,
                    numbers: held.numbers,
                }),
            },
            Answer::Said(answer) => answer,
        }
    }
}

/// The frames the core reads and writes: AppKit's title bar, or the double of the tests.
#[cfg(target_os = "macos")]
trait BarFrames {
    /// What keeps the container between calls.
    type Bar;
    /// The view the three buttons are direct children of: the origins of the buttons are written
    /// in it.
    type Parent;
    /// The reading of the call, before any write: the size of the window and the frame of the
    /// container as the search of the title bar read them, and each button read by itself.
    fn read(&self) -> TitleBarRead;
    /// The container and the buttons read again, after a write: the size of the window is the one
    /// read first, and the frame of the container in its parent is the one in the window.
    fn read_back(&self) -> TitleBarRead;
    /// The parent of the three buttons, taken and checked only just before the first write (a
    /// call that only reads never needs it): `None` for a bar of another form, where nothing is
    /// written.
    fn parent_of_buttons(&self) -> Option<Self::Parent>;
    /// Writes the frame of the container.
    fn set_bar(&mut self, frame: Rect);
    /// Writes the origin of a button, in `parent`, so that it lies at `frame`, whose size is the
    /// one read: the size is never written.
    fn set_button_origin(&mut self, parent: &Self::Parent, button: usize, frame: Rect);
    /// Whether the container is the one `bar` keeps.
    fn holds(&self, bar: &Self::Bar) -> bool;
    /// A keeper of the container, made only when a call wrote.
    fn keep(&self) -> Self::Bar;
}

/// A title bar found, or the answer of a window that has none to place.
#[cfg(target_os = "macos")]
enum Found<F> {
    Bar(F),
    Answer(ButtonsPlacement),
}

/// The steps of presentation.md 16.16 (a) for F35: `plan` judged alone, the title bar found, the
/// container of `place` compared (a putting back), then the move.
#[cfg(target_os = "macos")]
fn drive<F: BarFrames>(
    plan: &mut dyn TitleBarPlan,
    place: Option<(&F::Bar, &PlaceNumbers)>,
    find: impl FnOnce() -> Result<Found<F>, BridgeError>,
) -> Result<Answer<F::Bar>, BridgeError> {
    judged(plan)?;
    let mut frames = match find()? {
        Found::Bar(frames) => frames,
        Found::Answer(answer) => return Ok(Answer::Said(answer)),
    };
    let kept = match place {
        Some((bar, _)) if !frames.holds(bar) => {
            return Ok(Answer::Said(ButtonsPlacement::SystemPlaced));
        }
        Some((_, numbers)) => Some(numbers),
        None => None,
    };
    move_by(&mut frames, plan, kept)
}

/// Whether every value of a write is finite: the guard of a call to the system, before any write.
#[cfg(target_os = "macos")]
fn finite(write: &TitleBarWrite) -> bool {
    write
        .container_pt
        .iter()
        .chain(write.origins_pt.iter().flatten())
        .all(|value| value.is_finite())
}

/// Whether the frames read back are those read first, to the bit: the container and the three
/// buttons.
#[cfg(target_os = "macos")]
fn same_bits(back: &TitleBarRead, first: &TitleBarRead) -> bool {
    back.container_pt
        .iter()
        .chain(back.buttons_pt.iter().flatten())
        .zip(
            first
                .container_pt
                .iter()
                .chain(first.buttons_pt.iter().flatten()),
        )
        .all(|(back, first)| back.to_bits() == first.to_bits())
}

/// Writes `write`: the frame of the container, then the origin of each button, of the size read in
/// `sizes`.
#[cfg(target_os = "macos")]
fn write_frames<F: BarFrames>(
    frames: &mut F,
    parent: &F::Parent,
    sizes: &TitleBarRead,
    write: &TitleBarWrite,
) {
    frames.set_bar(Rect::of(write.container_pt));
    for (index, (button, [left, top])) in sizes.buttons_pt.iter().zip(write.origins_pt).enumerate()
    {
        frames.set_button_origin(
            parent,
            index,
            Rect {
                left,
                top,
                ..Rect::of(*button)
            },
        );
    }
}

/// What the first write of a call is undone with: the frames read before it. Armed, it writes them
/// back when it is dropped, a panic of the plan included; the call that ends disarms it.
#[cfg(target_os = "macos")]
struct Undo<'a, F: BarFrames> {
    frames: &'a mut F,
    parent: F::Parent,
    read: TitleBarRead,
    armed: bool,
}

#[cfg(target_os = "macos")]
impl<F: BarFrames> Undo<'_, F> {
    fn write(&mut self, sizes: &TitleBarRead, write: &TitleBarWrite) {
        write_frames(self.frames, &self.parent, sizes, write);
    }

    /// Writes back the container and the origins of the buttons as read before the first write: a
    /// copy, no computing.
    fn write_back(&mut self) {
        let read = self.read;
        let write = TitleBarWrite {
            container_pt: read.container_pt,
            origins_pt: read.buttons_pt.map(|[left, top, _, _]| [left, top]),
        };
        self.write(&read, &write);
    }
}

#[cfg(target_os = "macos")]
impl<F: BarFrames> Drop for Undo<'_, F> {
    fn drop(&mut self) {
        if self.armed {
            self.write_back();
        }
    }
}

/// The steps of presentation.md 16.16 (a) for F35, from the reading on: the first step of the
/// plan; a write not finite refused; the parent of the buttons checked; the guard armed, the
/// write, read back, judged by the plan; off the target, the putting back of the plan (rule R)
/// written, read back and judged by it, or, not finite, the frames read first written back by the
/// guard and compared to the bit.
#[cfg(target_os = "macos")]
fn move_by<F: BarFrames>(
    frames: &mut F,
    plan: &mut dyn TitleBarPlan,
    kept: Option<&PlaceNumbers>,
) -> Result<Answer<F::Bar>, BridgeError> {
    let read = frames.read();
    let (write, before) = match plan.first(&read, kept) {
        TitleBarStep::Refused => return Err(BridgeError::ButtonRowInvalid),
        TitleBarStep::OtherForm => {
            return Ok(Answer::Said(ButtonsPlacement::Unplaced { as_before: true }));
        }
        TitleBarStep::Keep => {
            return Ok(Answer::Placed {
                buttons: read.buttons_pt,
                moved: false,
                before: None,
            });
        }
        TitleBarStep::Write { write, before } => (write, before),
    };
    if !finite(&write) {
        return Err(BridgeError::ButtonRowInvalid);
    }
    // The parent of the buttons, after every read and before the first write
    // (presentation.md 15.13 (g)); a call that only reads never takes it.
    let Some(parent) = frames.parent_of_buttons() else {
        return Ok(Answer::Said(ButtonsPlacement::Unplaced { as_before: true }));
    };
    let mut undo = Undo {
        frames,
        parent,
        read,
        armed: true,
    };
    undo.write(&read, &write);
    let back = undo.frames.read_back();
    if plan.holds(&back) {
        undo.armed = false;
        return Ok(Answer::Placed {
            buttons: back.buttons_pt,
            moved: true,
            before: Some(Held {
                bar: undo.frames.keep(),
                numbers: before,
            }),
        });
    }
    // Rule R: the read back, made after the write and with none since, is the container and the
    // buttons as they are now (presentation.md 15.13 (h)).
    let put = plan.put_back(&back);
    let as_before = if finite(&put) {
        undo.write(&back, &put);
        let again = undo.frames.read_back();
        plan.as_before(&again)
    } else {
        undo.write_back();
        let again = undo.frames.read_back();
        same_bits(&again, &read)
    };
    undo.armed = false;
    Ok(Answer::Said(ButtonsPlacement::Unplaced { as_before }))
}

/// The title bar of a window, found: the frame of the window (whose coordinates are the window's)
/// and its size, read once (nothing a call writes changes it), the container and its frame as the
/// search read it, in its parent and in the window, and the three buttons. The parent of the
/// buttons is not part of it: only a call that writes takes it.
#[cfg(target_os = "macos")]
struct TitleBar {
    frame_view: Retained<NSView>,
    window_size: NSSize,
    container: Retained<NSView>,
    container_found: NSRect,
    container_in_window: NSRect,
    buttons: [Retained<NSButton>; BUTTONS],
}

#[cfg(target_os = "macos")]
impl TitleBar {
    /// Steps 2 and 3 of presentation.md 16.16 (a) for F35: the window of `view`, its style, its
    /// three buttons, the container of its title bar, found without `superview`: the child,
    /// holding close, of the view close shares with `view` (the frame of the window); the one copy
    /// of a list of children a call that only reads makes. Only reads; the marker proves the main
    /// thread (P154).
    fn find(view: &NSView, _main: MainThreadMarker) -> Found<TitleBar> {
        let Some(window) = view.window() else {
            return Found::Answer(ButtonsPlacement::NoButtons);
        };
        let style = window.styleMask();
        if style.contains(NSWindowStyleMask::FullScreen) {
            return Found::Answer(ButtonsPlacement::SystemPlaced);
        }
        if !style.contains(NSWindowStyleMask::Titled) {
            return Found::Answer(ButtonsPlacement::NoButtons);
        }
        let Some([close, minimize, zoom]) = standard_buttons(&window) else {
            return Found::Answer(ButtonsPlacement::NoButtons);
        };
        if close.isHidden() {
            return Found::Answer(ButtonsPlacement::NoButtons);
        }
        let unbuilt = Found::Answer(ButtonsPlacement::Unplaced { as_before: true });
        let Some(frame_view) = close.ancestorSharedWithView(view) else {
            return unbuilt;
        };
        let Some(container) = child_holding(&frame_view.subviews(), &close) else {
            return unbuilt;
        };
        let container_found = container.frame();
        Found::Bar(TitleBar {
            container_in_window: frame_view.convertRect_toView(container_found, None),
            window_size: frame_view.frame().size,
            frame_view,
            container,
            container_found,
            buttons: [close, minimize, zoom],
        })
    }

    /// A rectangle of the window's coordinates (origin at the bottom), from its top-left corner.
    fn top_left(&self, rect: NSRect) -> RectPt {
        top_left_of(self.window_size.height, rect).parts()
    }

    /// The frames of close, minimize and zoom, each read by the button itself.
    fn buttons_read(&self) -> [RectPt; BUTTONS] {
        self.buttons
            .each_ref()
            .map(|button| self.top_left(button.convertRect_toView(button.bounds(), None)))
    }
}

#[cfg(target_os = "macos")]
impl BarFrames for TitleBar {
    type Bar = Weak<NSView>;
    type Parent = Retained<NSView>;

    fn read(&self) -> TitleBarRead {
        TitleBarRead {
            window_pt: [self.window_size.width, self.window_size.height],
            container_pt: self.top_left(self.container_in_window),
            container_in_frame_pt: self.top_left(self.container_found),
            buttons_pt: self.buttons_read(),
        }
    }

    fn read_back(&self) -> TitleBarRead {
        let container = self.top_left(self.container.frame());
        TitleBarRead {
            window_pt: [self.window_size.width, self.window_size.height],
            container_pt: container,
            container_in_frame_pt: container,
            buttons_pt: self.buttons_read(),
        }
    }

    /// The view close shares with minimize, a view of the container (or the container itself),
    /// whose children hold the three buttons, compared by address: the second copy of a list of
    /// children, made only by a call that writes. No search further down: a bar where the three
    /// are not its direct children is of another form.
    fn parent_of_buttons(&self) -> Option<Retained<NSView>> {
        let [close, minimize, _] = &self.buttons;
        let parent = close.ancestorSharedWithView(minimize)?;
        if !parent.isDescendantOf(&self.container) {
            return None;
        }
        let children = parent.subviews();
        let buttons_among = children
            .iter()
            .filter(|child| {
                let child: &NSView = child;
                self.buttons.iter().any(|button| {
                    let button: &NSView = button;
                    core::ptr::eq(child, button)
                })
            })
            .count();
        (buttons_among == BUTTONS).then_some(parent)
    }

    fn set_bar(&mut self, frame: Rect) {
        self.container
            .setFrame(window_rect_of(self.window_size.height, &frame));
    }

    fn set_button_origin(&mut self, parent: &Retained<NSView>, button: usize, frame: Rect) {
        let target = window_rect_of(self.window_size.height, &frame);
        // Converted after the container is written: the parent may have moved with it.
        let in_parent = self.frame_view.convertRect_toView(target, Some(parent));
        self.buttons[button].setFrameOrigin(in_parent.origin);
    }

    fn holds(&self, bar: &Weak<NSView>) -> bool {
        bar.load()
            .is_some_and(|held| Retained::as_ptr(&held) == Retained::as_ptr(&self.container))
    }

    fn keep(&self) -> Weak<NSView> {
        Weak::new(&self.container)
    }
}

/// The one of `children` that holds `inner` (or is it).
#[cfg(target_os = "macos")]
fn child_holding(children: &NSArray<NSView>, inner: &NSView) -> Option<Retained<NSView>> {
    children.iter().find(|child| inner.isDescendantOf(child))
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A row of the head every bound of which is refused, value by value and by the bottom of the
    /// row, before anything is read.
    #[test]
    fn row_out_of_bounds_is_refused() {
        let row = ButtonRow {
            top_pt: 6.0,
            height_pt: 40.0,
            left_pt: 6.0,
            tolerance_pt: 0.5,
        };
        assert_eq!(check_row(&row), Ok(()));
        let refused = [
            ButtonRow {
                top_pt: f64::NAN,
                ..row
            },
            ButtonRow {
                left_pt: f64::INFINITY,
                ..row
            },
            ButtonRow {
                top_pt: -1.0,
                ..row
            },
            ButtonRow {
                left_pt: -1.0,
                ..row
            },
            ButtonRow {
                height_pt: 0.0,
                ..row
            },
            // Each value finite, their sum not: the container would grow to an infinite height.
            ButtonRow {
                top_pt: f64::MAX,
                height_pt: f64::MAX,
                ..row
            },
            ButtonRow {
                tolerance_pt: 0.0,
                ..row
            },
            ButtonRow {
                tolerance_pt: -0.5,
                ..row
            },
            ButtonRow {
                tolerance_pt: f64::NAN,
                ..row
            },
        ];
        for refused in refused {
            assert_eq!(
                check_row(&refused),
                Err(BridgeError::ButtonRowInvalid),
                "{refused:?}"
            );
        }
        assert_eq!(
            BridgeError::ButtonRowInvalid.code(),
            "gpu.surface.button_row_invalid"
        );
    }

    /// The bridge of F35 driving a plan of the test, against a double of the title bar.
    #[cfg(target_os = "macos")]
    mod on_a_double {
        use super::super::*;

        /// The container of the title bar as the system lays it out: across a window of 800 by
        /// 500 points, 28 high.
        const SYSTEM_BAR: Rect = Rect {
            left: 0.0,
            top: 0.0,
            width: 800.0,
            height: 28.0,
        };

        /// The size of the window of the double, in points.
        const WINDOW: [f64; PAIR_PARTS] = [800.0, 500.0];

        /// The buttons as the system lays them out: 14 by 16, at 7, 27 and 47 from the left, 6
        /// down.
        const SYSTEM_BUTTONS: [Rect; BUTTONS] = [
            Rect {
                left: 7.0,
                top: 6.0,
                width: 14.0,
                height: 16.0,
            },
            Rect {
                left: 27.0,
                top: 6.0,
                width: 14.0,
                height: 16.0,
            },
            Rect {
                left: 47.0,
                top: 6.0,
                width: 14.0,
                height: 16.0,
            },
        ];

        /// A place written by the plans of the tests: the container grown to 46 points, the
        /// buttons 12 points lower and 1 point to the left.
        const WRITE: TitleBarWrite = TitleBarWrite {
            container_pt: [0.0, 0.0, 800.0, 46.0],
            origins_pt: [[6.0, 18.0], [26.0, 18.0], [46.0, 18.0]],
        };

        /// The numbers of the place the plans of the tests give with their write.
        const NUMBERS: PlaceNumbers = PlaceNumbers {
            height_pt: 28.0,
            from_right: false,
            offsets_pt: [[6.0, 7.0], [6.0, 27.0], [6.0, 47.0]],
        };

        /// A write the double received.
        #[derive(Debug, Clone, Copy, PartialEq)]
        enum Written {
            Bar(Rect),
            Button(usize, f64, f64),
        }

        /// A title bar: its buttons may refuse to move, or it is of another form (the three
        /// buttons not the direct children of one view of the container).
        struct Double {
            bar: Rect,
            buttons: [Rect; BUTTONS],
            bar_id: u32,
            buttons_stay: bool,
            another_form: bool,
            /// How many times the parent of the buttons was taken: what stands, in the double, for
            /// the second copy of a list of children.
            parents_taken: core::cell::Cell<usize>,
            writes: Vec<Written>,
        }

        impl Double {
            fn new() -> Self {
                Double {
                    bar: SYSTEM_BAR,
                    buttons: SYSTEM_BUTTONS,
                    bar_id: 1,
                    buttons_stay: false,
                    another_form: false,
                    parents_taken: core::cell::Cell::new(0),
                    writes: Vec::new(),
                }
            }

            fn frames(&self) -> (Rect, [Rect; BUTTONS]) {
                (self.bar, self.buttons)
            }
        }

        impl BarFrames for &mut Double {
            type Bar = u32;
            type Parent = ();

            fn read(&self) -> TitleBarRead {
                self.read_back()
            }

            fn read_back(&self) -> TitleBarRead {
                TitleBarRead {
                    window_pt: WINDOW,
                    container_pt: self.bar.parts(),
                    container_in_frame_pt: self.bar.parts(),
                    buttons_pt: self.buttons.map(|button| button.parts()),
                }
            }

            fn parent_of_buttons(&self) -> Option<()> {
                self.parents_taken.set(self.parents_taken.get() + 1);
                (!self.another_form).then_some(())
            }

            fn set_bar(&mut self, frame: Rect) {
                self.bar = frame;
                self.writes.push(Written::Bar(frame));
            }

            fn set_button_origin(&mut self, _parent: &(), button: usize, frame: Rect) {
                if !self.buttons_stay {
                    self.buttons[button].left = frame.left;
                    self.buttons[button].top = frame.top;
                }
                self.writes
                    .push(Written::Button(button, frame.left, frame.top));
            }

            fn holds(&self, bar: &u32) -> bool {
                *bar == self.bar_id
            }

            fn keep(&self) -> u32 {
                self.bar_id
            }
        }

        /// A plan of the tests: each step answers as set, notes that it ran and what it read, and
        /// may panic.
        struct TestPlan {
            alone: bool,
            first: TitleBarStep,
            holds: bool,
            put_back: TitleBarWrite,
            as_before: bool,
            panics_at: Option<&'static str>,
            steps: Vec<&'static str>,
            kept: Option<PlaceNumbers>,
            put_back_read: Option<TitleBarRead>,
        }

        impl TestPlan {
            /// A plan that writes [`WRITE`] and holds.
            fn writing() -> Self {
                TestPlan {
                    alone: true,
                    first: TitleBarStep::Write {
                        write: WRITE,
                        before: NUMBERS,
                    },
                    holds: true,
                    put_back: WRITE,
                    as_before: true,
                    panics_at: None,
                    steps: Vec::new(),
                    kept: None,
                    put_back_read: None,
                }
            }

            fn step(&mut self, step: &'static str) {
                self.steps.push(step);
                assert!(
                    self.panics_at != Some(step),
                    "the plan of the test stops at {step}"
                );
            }
        }

        impl TitleBarPlan for TestPlan {
            fn judge_alone(&mut self) -> bool {
                self.step("judge_alone");
                self.alone
            }

            fn first(&mut self, _read: &TitleBarRead, kept: Option<&PlaceNumbers>) -> TitleBarStep {
                self.step("first");
                self.kept = kept.copied();
                self.first
            }

            fn holds(&mut self, _back: &TitleBarRead) -> bool {
                self.step("holds");
                self.holds
            }

            fn put_back(&mut self, now: &TitleBarRead) -> TitleBarWrite {
                self.step("put_back");
                self.put_back_read = Some(*now);
                self.put_back
            }

            fn as_before(&mut self, _back: &TitleBarRead) -> bool {
                self.step("as_before");
                self.as_before
            }
        }

        /// A placement on `double`, by `plan`.
        fn place(double: &mut Double, plan: &mut TestPlan) -> Result<Answer<u32>, BridgeError> {
            drive(plan, None, || Ok(Found::Bar(double)))
        }

        /// A putting back of `kept` (the container `bar` keeps) on `double`, by `plan`.
        fn restore(
            double: &mut Double,
            bar: u32,
            kept: &PlaceNumbers,
            plan: &mut TestPlan,
        ) -> Result<Answer<u32>, BridgeError> {
            drive(plan, Some((&bar, kept)), || Ok(Found::Bar(double)))
        }

        fn unplaced(answer: Result<Answer<u32>, BridgeError>) -> bool {
            match answer {
                Ok(Answer::Said(ButtonsPlacement::Unplaced { as_before })) => as_before,
                Ok(Answer::Placed { moved, .. }) => {
                    panic!("Placed (moved: {moved}) where Unplaced was due")
                }
                Ok(Answer::Said(other)) => panic!("{other:?} where Unplaced was due"),
                Err(error) => panic!("{error:?} where Unplaced was due"),
            }
        }

        /// A plan that holds: the write written, read back, the frames read back answered, the
        /// numbers of the plan kept with the container. A second call whose plan keeps writes
        /// nothing, gives no place and never takes the parent of the buttons (the second copy of a
        /// list of children is made only by a call that writes). Red if the second call writes,
        /// gives a place, or takes the parent.
        #[test]
        fn second_call_writes_nothing() {
            let mut double = Double::new();
            let answer = place(&mut double, &mut TestPlan::writing());
            let Ok(Answer::Placed {
                buttons,
                moved: true,
                before: Some(held),
            }) = answer
            else {
                panic!("a placement that holds did not answer Placed with a place");
            };
            assert_eq!(buttons, double.buttons.map(|button| button.parts()));
            assert_eq!((held.bar, held.numbers), (double.bar_id, NUMBERS));
            assert_eq!(double.bar, Rect::of(WRITE.container_pt));
            assert_eq!(double.parents_taken.get(), 1, "the call that wrote");
            double.writes.clear();
            double.parents_taken.set(0);
            let mut keep = TestPlan {
                first: TitleBarStep::Keep,
                ..TestPlan::writing()
            };
            let answer = place(&mut double, &mut keep);
            assert!(matches!(
                answer,
                Ok(Answer::Placed {
                    moved: false,
                    before: None,
                    ..
                })
            ));
            assert!(double.writes.is_empty(), "the second call wrote");
            assert_eq!(double.parents_taken.get(), 0, "the parent taken");
        }

        /// A bar of another form (the three buttons not the direct children of one view of the
        /// container): a plan that would write answers `Unplaced { as_before: true }`, nothing
        /// written; a plan that keeps answers `Placed { moved: false }`. Red if anything is
        /// written on such a bar, or if a call in place is refused for the form of a bar it does
        /// not write.
        #[test]
        fn bar_of_another_form_is_never_written() {
            let mut double = Double::new();
            double.another_form = true;
            let before = double.frames();
            assert!(unplaced(place(&mut double, &mut TestPlan::writing())));
            assert!(double.writes.is_empty(), "a placement wrote on it");
            assert_eq!(double.frames(), before);
            let mut keep = TestPlan {
                first: TitleBarStep::Keep,
                ..TestPlan::writing()
            };
            assert!(matches!(
                place(&mut double, &mut keep),
                Ok(Answer::Placed { moved: false, .. })
            ));
        }

        /// A plan that does not hold alone is refused before anything is read; one refused on the
        /// reading, or of another form, writes nothing; a write with a value not finite is refused
        /// before any write, the parent of the buttons not taken. Red if the plan is judged after
        /// the search of the title bar, or the write is checked after the first write.
        #[test]
        fn title_bar_plan_refused_reads_and_writes_nothing() {
            let mut double = Double::new();
            let mut searched = false;
            let mut alone = TestPlan {
                alone: false,
                ..TestPlan::writing()
            };
            let answer = drive(&mut alone, None, || {
                searched = true;
                Ok(Found::Bar(&mut double))
            });
            assert!(matches!(answer, Err(BridgeError::ButtonRowInvalid)));
            assert!(
                !searched,
                "the title bar searched before the plan was judged"
            );

            let mut refused = TestPlan {
                first: TitleBarStep::Refused,
                ..TestPlan::writing()
            };
            assert!(matches!(
                place(&mut double, &mut refused),
                Err(BridgeError::ButtonRowInvalid)
            ));
            let mut other = TestPlan {
                first: TitleBarStep::OtherForm,
                ..TestPlan::writing()
            };
            assert!(unplaced(place(&mut double, &mut other)));

            let mut not_finite = WRITE;
            not_finite.origins_pt[2][1] = f64::NAN;
            let mut nan = TestPlan {
                first: TitleBarStep::Write {
                    write: not_finite,
                    before: NUMBERS,
                },
                ..TestPlan::writing()
            };
            assert!(matches!(
                place(&mut double, &mut nan),
                Err(BridgeError::ButtonRowInvalid)
            ));
            assert!(double.writes.is_empty(), "written: {:?}", double.writes);
            assert_eq!(double.parents_taken.get(), 0, "the parent taken");
        }

        /// `system_buttons_restored_when_unplaced`: buttons that refuse to move are read back off
        /// the target; the putting back of the plan is given the frames read back (the bar as it
        /// is now), written with the size of the buttons read then, read back, and the answer is
        /// the plan's. Red if the putting back is not given the read back, is not written, or the
        /// answer is not the one of the plan.
        #[test]
        fn system_buttons_restored_when_unplaced() {
            for as_before in [true, false] {
                let mut double = Double::new();
                double.buttons_stay = true;
                let mut plan = TestPlan {
                    holds: false,
                    put_back: TitleBarWrite {
                        container_pt: SYSTEM_BAR.parts(),
                        origins_pt: SYSTEM_BUTTONS.map(|button| [button.left, button.top]),
                    },
                    as_before,
                    ..TestPlan::writing()
                };
                assert_eq!(unplaced(place(&mut double, &mut plan)), as_before);
                let now = plan.put_back_read.map(|read| read.container_pt);
                assert_eq!(now, Some(WRITE.container_pt), "not the bar read back");
                assert_eq!(double.frames(), (SYSTEM_BAR, SYSTEM_BUTTONS));
                assert_eq!(
                    double.writes.get(1 + BUTTONS),
                    Some(&Written::Bar(SYSTEM_BAR)),
                    "the putting back not written"
                );
                assert_eq!(
                    plan.steps,
                    ["judge_alone", "first", "holds", "put_back", "as_before"]
                );
            }
        }

        /// `system_buttons_restore_on_a_rebuilt_bar_writes_nothing`: the container is not the one
        /// of the place kept (AppKit rebuilt the bar): `SystemPlaced`, the plan never called after
        /// its judgement alone, nothing written. The same container: the numbers kept handed to
        /// the first step of the plan. Red if anything is written on a rebuilt bar, the answer is
        /// not `SystemPlaced`, or the numbers kept are not handed to the plan.
        #[test]
        fn system_buttons_restore_on_a_rebuilt_bar_writes_nothing() {
            let mut double = Double::new();
            let mut plan = TestPlan::writing();
            let rebuilt = double.bar_id + 1;
            assert!(matches!(
                restore(&mut double, rebuilt, &NUMBERS, &mut plan),
                Ok(Answer::Said(ButtonsPlacement::SystemPlaced))
            ));
            assert!(double.writes.is_empty(), "written on a rebuilt bar");
            assert_eq!(plan.steps, ["judge_alone"]);
            let mut plan = TestPlan::writing();
            let bar = double.bar_id;
            let _ = restore(&mut double, bar, &NUMBERS, &mut plan);
            assert_eq!(plan.kept, Some(NUMBERS));
        }

        /// `title_bar_undone_without_the_plan`: a plan whose putting back is not finite, then one
        /// that panics at `holds`, then one that panics at `as_before` (caught here): the frames
        /// of the double after the call are those of before; the first answers
        /// `Unplaced { as_before: true }`, its plan's own `as_before` false and never asked. Red if
        /// the guard is taken out, if the putting back not finite leaves without writing, or if
        /// `as_before` is taken from the plan on that path.
        #[test]
        fn title_bar_undone_without_the_plan() {
            let mut double = Double::new();
            let before = double.frames();
            let mut not_finite = WRITE;
            not_finite.container_pt[3] = f64::INFINITY;
            let mut plan = TestPlan {
                holds: false,
                put_back: not_finite,
                as_before: false,
                ..TestPlan::writing()
            };
            assert!(
                unplaced(place(&mut double, &mut plan)),
                "the frames written back said not as before"
            );
            assert_eq!(double.frames(), before, "a putting back not finite");
            assert!(!plan.steps.contains(&"as_before"), "the plan judged it");

            for (stops, holds) in [("holds", true), ("as_before", false)] {
                let mut double = Double::new();
                let mut plan = TestPlan {
                    holds,
                    panics_at: Some(stops),
                    put_back: TitleBarWrite {
                        container_pt: [0.0, 0.0, 800.0, 30.0],
                        ..WRITE
                    },
                    ..TestPlan::writing()
                };
                let stopped = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
                    let _ = place(&mut double, &mut plan);
                }));
                assert!(stopped.is_err(), "the plan of the test did not stop");
                assert_eq!(double.frames(), before, "stopped at {stops}");
            }
        }
    }
}
