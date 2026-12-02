//! The three buttons of the system in the header of a window (F35; `docs/design/gpu.md` §10 and
//! its appendix, P210; `docs/design/presentation.md` 15.3).
//!
//! Under macOS, the close, minimize and zoom buttons of a window are moved into a row of the
//! window's own header: the container of the title bar grows to the row, its top staying the
//! window's, its width unchanged, never past the window's height; the buttons are centred in the
//! row, the first at the margin, the gaps the system put between them kept. The window never
//! refuses a row: a row that ends below the window, or a margin wider than it, is placed, and what
//! falls outside the window is cut by it, as the header is. Nothing of the engine lives here: the
//! row, the tolerance, the moment of the call and the place kept between calls are the caller's.
//!
//! **All or nothing**: every read and every refusal comes before the first write; once written,
//! the frames are read back, and a place off the target is put back as it was read before the
//! write, then read back again. A place is put back by one rule (R), the same everywhere: into the
//! container *as it is at that moment* (its left, width and top read again, they follow the
//! window), only the container's height and the buttons' place within it written, the size of a
//! button never.
//!
//! The form of the title bar (a container, child of the frame of the window, that holds the
//! buttons) is not an interface Apple documents: a bar not built so answers
//! [`ButtonsPlacement::Unplaced`], never a crash. Every message is a safe method of
//! `objc2-app-kit`, on the main thread (the caller holds the marker, P154); the view is taken from
//! the handle by the one conversion the surface uses (P169), and no other `unsafe` is here.
//!
//! Under UIKit, a view answers [`ButtonsPlacement::NoButtons`], touching nothing.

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
#[cfg(target_os = "macos")]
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

/// Fixed (math): half of a length; a button is centred in its row by half the room left.
#[cfg(target_os = "macos")]
pub(crate) const HALF: f64 = 0.5;

/// The row of a header the buttons are placed in: points, from the window's top-left corner.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct ButtonRow {
    /// The top of the row, from the top of the window.
    pub top_pt: f64,
    /// The height of the row; the buttons are centred in it.
    pub height_pt: f64,
    /// The margin of the first button (close) from the window's starting side: the left edge, or
    /// the right one in a language written from right to left.
    pub left_pt: f64,
    /// How far a frame read may be from its target and still be at it: nothing is written that is
    /// already in place, and a frame read back further than this is off the target.
    pub tolerance_pt: f64,
}

/// The place of the buttons as the system had it, read before a call wrote: the container of the
/// title bar (by a weak reference, never by its address), its height, and each button's offsets
/// from its top and from its starting side. No width and no origin of the container are kept: they
/// follow the window, and are read again when the place is put back.
///
/// `Clone`, not `Copy` (a clone makes a new weak reference); neither `Send` nor `Sync`: it holds a
/// view of AppKit, of the main thread only.
#[derive(Debug, Clone)]
pub struct TitleBarPlace {
    /// The container of the title bar, as long as AppKit keeps it.
    #[cfg(target_os = "macos")]
    bar: Weak<NSView>,
    /// The height of the container and the offsets of the buttons in it.
    #[cfg(target_os = "macos")]
    place: BarPlace,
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
    /// The buttons are at the target, read back: `group_pt` is the rectangle of the three
    /// (`[left, top, width, height]`, points from the window's top-left corner); `moved` says
    /// whether the call wrote; `before` is the place read at the start of the call, given only
    /// when it wrote.
    Placed {
        /// The rectangle of the three buttons, read back.
        group_pt: [f64; RECT_PARTS],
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

/// Places the three buttons of the system of `window` in `row` (F35).
///
/// The view of the handle, its window, the window's style (full screen: [`SystemPlaced`]; no title
/// bar: [`NoButtons`]), its three standard buttons (one missing, or close hidden: [`NoButtons`]),
/// the container of its title bar; then the target, nothing written if the buttons are already at
/// it; else the parent of the buttons checked (a bar of another form: [`Unplaced`], nothing
/// written), the container grown to the row but never past the window's height, and the buttons
/// centred in it, read back; off the target, the place read before is put back (rule R) and the
/// answer is [`Unplaced`].
///
/// Refused, before anything is written: a row not finite, negative, of no height, whose bottom is
/// not finite, or lower than a button, or a tolerance not finite, of zero or less
/// (`gpu.surface.button_row_invalid`); a handle of another kind than AppKit or UIKit, or a view of
/// another class (`gpu.surface.window_kind_unsupported`). Never refused for the size of the
/// window: a row that ends below it, or a margin wider than it, is placed, cut by the window.
///
/// [`SystemPlaced`]: ButtonsPlacement::SystemPlaced
/// [`NoButtons`]: ButtonsPlacement::NoButtons
/// [`Unplaced`]: ButtonsPlacement::Unplaced
pub fn place_system_buttons(
    window: &WindowHandle<'_>,
    main: MainThreadMarker,
    row: &ButtonRow,
) -> Result<ButtonsPlacement, BridgeError> {
    check_row(row)?;
    match window.as_raw() {
        #[cfg(target_os = "macos")]
        RawWindowHandle::AppKit(handle) => {
            let view = appkit_view(view_of(handle.ns_view, window))?;
            Ok(
                match TitleBar::find(view, main, row.tolerance_pt, Some(row.height_pt))? {
                    Found::Bar(mut bar) => ButtonsPlacement::from(place_on(&mut bar, row)),
                    Found::Answer(answer) => answer,
                },
            )
        }
        #[cfg(not(target_os = "macos"))]
        RawWindowHandle::UiKit(_) => {
            let _ = main;
            Ok(ButtonsPlacement::NoButtons)
        }
        _ => Err(BridgeError::WindowKindUnsupported),
    }
}

/// Puts `place` back into the title bar of `window` as it is now (rule R; F35): its left, width
/// and top read again, its height and the buttons' place within it written; read back to
/// `tolerance_pt`.
///
/// The same steps as [`place_system_buttons`] up to the container; then, if the container found is
/// not the one of `place` (its weak reference gives no object, or another view: AppKit rebuilt the
/// bar), [`SystemPlaced`] and nothing written; nothing written either if the buttons are already
/// at `place`. Off the target once written, the place read at the start of this call is put back,
/// and the answer is [`Unplaced`].
///
/// Refused, before anything is written: a tolerance not finite, of zero or less
/// (`gpu.surface.button_row_invalid`); a handle of another kind than AppKit or UIKit, or a view of
/// another class (`gpu.surface.window_kind_unsupported`).
///
/// [`SystemPlaced`]: ButtonsPlacement::SystemPlaced
/// [`Unplaced`]: ButtonsPlacement::Unplaced
pub fn restore_system_buttons(
    window: &WindowHandle<'_>,
    main: MainThreadMarker,
    place: &TitleBarPlace,
    tolerance_pt: f64,
) -> Result<ButtonsPlacement, BridgeError> {
    check_tolerance(tolerance_pt)?;
    match window.as_raw() {
        #[cfg(target_os = "macos")]
        RawWindowHandle::AppKit(handle) => {
            let view = appkit_view(view_of(handle.ns_view, window))?;
            Ok(match TitleBar::find(view, main, tolerance_pt, None)? {
                Found::Bar(mut bar) => ButtonsPlacement::from(restore_on(
                    &mut bar,
                    &place.bar,
                    &place.place,
                    tolerance_pt,
                )),
                Found::Answer(answer) => answer,
            })
        }
        #[cfg(not(target_os = "macos"))]
        RawWindowHandle::UiKit(_) => {
            let _ = (main, place);
            Ok(ButtonsPlacement::NoButtons)
        }
        _ => Err(BridgeError::WindowKindUnsupported),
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
    pub(crate) fn right(&self) -> f64 {
        self.left + self.width
    }

    /// The rectangle given out: left, top, width, height.
    pub(crate) fn parts(&self) -> [f64; RECT_PARTS] {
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

/// Where a button is in the container: down from its top, and across from its starting side to the
/// button's near edge.
#[cfg(target_os = "macos")]
#[derive(Debug, Clone, Copy, PartialEq)]
struct Offset {
    down: f64,
    across: f64,
}

/// The part of a place the placement changes: the container's height and the buttons' place in it.
#[cfg(target_os = "macos")]
#[derive(Debug, Clone, Copy, PartialEq)]
struct BarPlace {
    height: f64,
    side: Side,
    offsets: [Offset; BUTTONS],
}

/// A place and the container it was read in, as the core sees it: `B` is AppKit's weak reference,
/// or the identity of a container of the double of the tests.
#[cfg(target_os = "macos")]
struct Held<B> {
    bar: B,
    place: BarPlace,
}

/// What the core did; [`ButtonsPlacement`] once the container is AppKit's.
#[cfg(target_os = "macos")]
enum Answer<B> {
    Placed {
        group: Rect,
        moved: bool,
        before: Option<Held<B>>,
    },
    SystemPlaced,
    Unplaced {
        as_before: bool,
    },
}

#[cfg(target_os = "macos")]
impl From<Answer<Weak<NSView>>> for ButtonsPlacement {
    fn from(answer: Answer<Weak<NSView>>) -> Self {
        match answer {
            Answer::Placed {
                group,
                moved,
                before,
            } => ButtonsPlacement::Placed {
                group_pt: group.parts(),
                moved,
                before: before.map(|held| TitleBarPlace {
                    bar: held.bar,
                    place: held.place,
                }),
            },
            Answer::SystemPlaced => ButtonsPlacement::SystemPlaced,
            Answer::Unplaced { as_before } => ButtonsPlacement::Unplaced { as_before },
        }
    }
}

/// The frames the core reads and writes: AppKit's title bar, or the double of the tests, which may
/// refuse to move.
#[cfg(target_os = "macos")]
trait BarFrames {
    /// What keeps the container between calls.
    type Bar;
    /// The view the three buttons are direct children of: the origins of the buttons are written
    /// in it.
    type Parent;
    /// The width of the window: where the margin is counted from in a language written from right
    /// to left.
    fn window_width(&self) -> f64;
    /// The height of the window: the container never grows past it.
    fn window_height(&self) -> f64;
    /// The frame of the container as the search of the title bar read it: the first read of the
    /// call, nothing being written before it.
    fn bar_as_found(&self) -> Rect;
    /// The frame of the container, read again: after a write.
    fn bar(&self) -> Rect;
    /// The frames of close, minimize and zoom, each read by the button itself.
    fn buttons(&self) -> [Rect; BUTTONS];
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

/// The side the buttons start from, read from their frames.
#[cfg(target_os = "macos")]
pub(crate) fn side_of(buttons: &[Rect; BUTTONS]) -> Side {
    if buttons[CLOSE].left > buttons[ZOOM].left {
        Side::Right
    } else {
        Side::Left
    }
}

/// The place of `buttons` in `bar`, counted from `side`.
#[cfg(target_os = "macos")]
fn read_place(bar: &Rect, buttons: &[Rect; BUTTONS], side: Side) -> BarPlace {
    BarPlace {
        height: bar.height,
        side,
        offsets: buttons.map(|button| Offset {
            down: button.top - bar.top,
            across: match side {
                Side::Left => button.left - bar.left,
                Side::Right => bar.right() - button.right(),
            },
        }),
    }
}

/// The target of `row`: the container grown to the row if it is lower (its top the window's), but
/// never past the window's height; each button centred in the row, the first at the margin, the
/// others at the gaps read. The window never refuses a row: a button whose place falls outside the
/// window is cut by it, as the header is.
#[cfg(target_os = "macos")]
fn target_place(
    bar: &Rect,
    buttons: &[Rect; BUTTONS],
    side: Side,
    row: &ButtonRow,
    window_width: f64,
    window_height: f64,
) -> BarPlace {
    let read = read_place(bar, buttons, side);
    let first = match side {
        Side::Left => row.left_pt - bar.left,
        Side::Right => row.left_pt - (window_width - bar.right()),
    };
    let mut target = read;
    target.height = bar
        .height
        .max((row.top_pt + row.height_pt).min(window_height));
    for (offset, (button, was)) in target
        .offsets
        .iter_mut()
        .zip(buttons.iter().zip(read.offsets))
    {
        offset.down = top_in_row(row, button.height) - bar.top;
        offset.across = first + (was.across - read.offsets[0].across);
    }
    target
}

/// Whether `a` is within `tolerance` of `b`.
#[cfg(target_os = "macos")]
pub(crate) fn near(a: f64, b: f64, tolerance: f64) -> bool {
    (a - b).abs() <= tolerance
}

/// Whether the container's left, top and width are those of `edges`, to the tolerance.
#[cfg(target_os = "macos")]
fn same_edges(bar: &Rect, edges: &Rect, tolerance: f64) -> bool {
    near(bar.left, edges.left, tolerance)
        && near(bar.top, edges.top, tolerance)
        && near(bar.width, edges.width, tolerance)
}

/// Whether `bar` and `buttons` are at `place`, the container's edges at `edges`.
#[cfg(target_os = "macos")]
fn at_place(
    bar: &Rect,
    buttons: &[Rect; BUTTONS],
    edges: &Rect,
    place: &BarPlace,
    tol: f64,
) -> bool {
    let read = read_place(bar, buttons, place.side);
    same_edges(bar, edges, tol)
        && near(read.height, place.height, tol)
        && read.offsets.iter().zip(place.offsets).all(|(is, wanted)| {
            near(is.down, wanted.down, tol) && near(is.across, wanted.across, tol)
        })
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

/// Writes `place` into the container whose edges are `edges` (its frame with those edges and the
/// height of `place`, then each button, as read in `buttons`, at its offsets, its size untouched),
/// then reads back: the container and the buttons read back, and whether they are at `place`, the
/// container's edges at `edges`, to `tolerance`. The one write of the placement, of rule R and of
/// the putting back.
#[cfg(target_os = "macos")]
fn write_and_read_back<F: BarFrames>(
    frames: &mut F,
    parent: &F::Parent,
    edges: &Rect,
    buttons: &[Rect; BUTTONS],
    place: &BarPlace,
    tolerance: f64,
) -> (Rect, [Rect; BUTTONS], bool) {
    frames.set_bar(Rect {
        height: place.height,
        ..*edges
    });
    for (index, (button, offset)) in buttons.iter().zip(place.offsets).enumerate() {
        let left = match place.side {
            Side::Left => edges.left + offset.across,
            Side::Right => edges.right() - offset.across - button.width,
        };
        frames.set_button_origin(
            parent,
            index,
            Rect {
                left,
                top: edges.top + offset.down,
                ..*button
            },
        );
    }
    let read_back = frames.buttons();
    let bar = frames.bar();
    let holds = at_place(&bar, &read_back, edges, place, tolerance);
    (bar, read_back, holds)
}

/// Steps 7 to 10 of presentation.md 15.3, the same for the placement and the putting back, on the
/// container and the buttons as read at the start of the call: nothing written if they are already
/// at `target`; else the parent of the buttons taken and checked (a bar of another form: nothing
/// written, `Unplaced`), `target` written and read back; off it, the place read before put back by
/// rule R, into the container as it is then.
#[cfg(target_os = "macos")]
fn move_to<F: BarFrames>(
    frames: &mut F,
    bar: &Rect,
    buttons: &[Rect; BUTTONS],
    target: &BarPlace,
    tolerance: f64,
) -> Answer<F::Bar> {
    if at_place(bar, buttons, bar, target, tolerance) {
        return Answer::Placed {
            group: group_of(buttons),
            moved: false,
            before: None,
        };
    }
    // Step 8: the parent of the buttons, after every read and before the first write
    // (presentation.md 15.13 (g)); a call that only reads never takes it.
    let Some(parent) = frames.parent_of_buttons() else {
        return Answer::Unplaced { as_before: true };
    };
    let before = read_place(bar, buttons, target.side);
    let (bar_back, read_back, holds) =
        write_and_read_back(frames, &parent, bar, buttons, target, tolerance);
    if holds {
        return Answer::Placed {
            group: group_of(&read_back),
            moved: true,
            before: Some(Held {
                bar: frames.keep(),
                place: before,
            }),
        };
    }
    // Rule R: AppKit may have laid the bar out since the write; the read back, made after the
    // write and with none since, is the container and the buttons as they are now
    // (presentation.md 15.13 (h)).
    let (_, _, holds) =
        write_and_read_back(frames, &parent, &bar_back, &read_back, &before, tolerance);
    Answer::Unplaced {
        as_before: holds && same_edges(&bar_back, bar, tolerance),
    }
}

/// The placement of `row` (presentation.md 15.3, steps 6 to 10), on frames already found. The
/// target keeps the container's top at the window's, its height counted from there (step 6): a
/// container that starts lower is a bar of another form, `Unplaced`, nothing written.
#[cfg(target_os = "macos")]
fn place_on<F: BarFrames>(frames: &mut F, row: &ButtonRow) -> Answer<F::Bar> {
    let bar = frames.bar_as_found();
    if !near(bar.top, 0.0, row.tolerance_pt) {
        return Answer::Unplaced { as_before: true };
    }
    let buttons = frames.buttons();
    let side = side_of(&buttons);
    let target = target_place(
        &bar,
        &buttons,
        side,
        row,
        frames.window_width(),
        frames.window_height(),
    );
    move_to(frames, &bar, &buttons, &target, row.tolerance_pt)
}

/// The putting back of `place`, read in the container `kept` keeps (presentation.md 15.3,
/// `restore_system_buttons`), on frames already found; both borrowed, so that a call that only
/// reads makes no weak reference. The container and the buttons read at the start of the call are
/// those of rule R: nothing is written between.
#[cfg(target_os = "macos")]
fn restore_on<F: BarFrames>(
    frames: &mut F,
    kept: &F::Bar,
    place: &BarPlace,
    tolerance: f64,
) -> Answer<F::Bar> {
    if !frames.holds(kept) {
        return Answer::SystemPlaced;
    }
    let bar = frames.bar_as_found();
    let buttons = frames.buttons();
    move_to(frames, &bar, &buttons, place, tolerance)
}

/// The title bar of a window, found: the frame of the window (whose coordinates are the window's)
/// and its size, read once (nothing a call writes changes it), the container and its frame as the
/// search read it, and the three buttons. The parent of the buttons is not part of it: only a call
/// that writes takes it.
#[cfg(target_os = "macos")]
struct TitleBar {
    frame_view: Retained<NSView>,
    window_size: NSSize,
    container: Retained<NSView>,
    container_found: NSRect,
    buttons: [Retained<NSButton>; BUTTONS],
}

/// A title bar found, or the answer of a window that has none to place.
#[cfg(target_os = "macos")]
enum Found {
    Bar(TitleBar),
    Answer(ButtonsPlacement),
}

#[cfg(target_os = "macos")]
impl TitleBar {
    /// Steps 2 to 5 of presentation.md 15.3: the window of `view`, its style, its three buttons
    /// (and, for a placement, the refusal of a row of `row_height_pt` lower than one of them:
    /// step 4, before the container is looked for), the container of its title bar, found without
    /// `superview`: the child, holding close, of the view close shares with `view` (the frame of
    /// the window); the one copy of a list of children a call that only reads makes. Only reads;
    /// the marker proves the main thread (P154).
    fn find(
        view: &NSView,
        _main: MainThreadMarker,
        tolerance: f64,
        row_height_pt: Option<f64>,
    ) -> Result<Found, BridgeError> {
        let Some(window) = view.window() else {
            return Ok(Found::Answer(ButtonsPlacement::NoButtons));
        };
        let style = window.styleMask();
        if style.contains(NSWindowStyleMask::FullScreen) {
            return Ok(Found::Answer(ButtonsPlacement::SystemPlaced));
        }
        if !style.contains(NSWindowStyleMask::Titled) {
            return Ok(Found::Answer(ButtonsPlacement::NoButtons));
        }
        let Some([close, minimize, zoom]) = standard_buttons(&window) else {
            return Ok(Found::Answer(ButtonsPlacement::NoButtons));
        };
        if close.isHidden() {
            return Ok(Found::Answer(ButtonsPlacement::NoButtons));
        }
        if let Some(row_height_pt) = row_height_pt {
            check_fits(
                row_height_pt,
                [&close, &minimize, &zoom].map(|button| button.frame().size.height),
            )?;
        }
        let unbuilt = Ok(Found::Answer(ButtonsPlacement::Unplaced {
            as_before: true,
        }));
        let Some(frame_view) = close.ancestorSharedWithView(view) else {
            return unbuilt;
        };
        let Some(container) = child_holding(&frame_view.subviews(), &close) else {
            return unbuilt;
        };
        // The frame of the window is drawn at the window's origin, unflipped: its coordinates are
        // the window's. A frame built otherwise is not the bar this function knows.
        let frame = container.frame();
        let in_window = frame_view.convertRect_toView(frame, None);
        if !same_rect(&frame, &in_window, tolerance) {
            return unbuilt;
        }
        Ok(Found::Bar(TitleBar {
            window_size: frame_view.frame().size,
            frame_view,
            container,
            container_found: frame,
            buttons: [close, minimize, zoom],
        }))
    }

    /// A rectangle of the window's coordinates (origin at the bottom), from its top-left corner.
    fn top_left(&self, rect: NSRect) -> Rect {
        top_left_of(self.window_size.height, rect)
    }

    /// A rectangle from the window's top-left corner, in the window's coordinates.
    fn window_rect(&self, rect: Rect) -> NSRect {
        window_rect_of(self.window_size.height, &rect)
    }
}

#[cfg(target_os = "macos")]
impl BarFrames for TitleBar {
    type Bar = Weak<NSView>;
    type Parent = Retained<NSView>;

    fn window_width(&self) -> f64 {
        self.window_size.width
    }

    fn window_height(&self) -> f64 {
        self.window_size.height
    }

    fn bar_as_found(&self) -> Rect {
        self.top_left(self.container_found)
    }

    fn bar(&self) -> Rect {
        self.top_left(self.container.frame())
    }

    fn buttons(&self) -> [Rect; BUTTONS] {
        self.buttons
            .each_ref()
            .map(|button| self.top_left(button.convertRect_toView(button.bounds(), None)))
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
        self.container.setFrame(self.window_rect(frame));
    }

    fn set_button_origin(&mut self, parent: &Retained<NSView>, button: usize, frame: Rect) {
        let target = self.window_rect(frame);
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

/// Whether two rectangles of AppKit are the same, to the tolerance.
#[cfg(target_os = "macos")]
fn same_rect(a: &NSRect, b: &NSRect, tolerance: f64) -> bool {
    near(a.origin.x, b.origin.x, tolerance)
        && near(a.origin.y, b.origin.y, tolerance)
        && near(a.size.width, b.size.width, tolerance)
        && near(a.size.height, b.size.height, tolerance)
}

/// The one of `children` that holds `inner` (or is it).
#[cfg(target_os = "macos")]
fn child_holding(children: &NSArray<NSView>, inner: &NSView) -> Option<Retained<NSView>> {
    children.iter().find(|child| inner.isDescendantOf(child))
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A row every bound of which is refused, value by value and by the bottom of the row, before
    /// anything is read.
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

    /// The core of the placement, against a double of the title bar.
    #[cfg(target_os = "macos")]
    mod on_a_double {
        use super::super::*;

        /// The width and the height of the window of the double, in points.
        const WIDTH: f64 = 800.0;
        const HEIGHT: f64 = 500.0;

        /// The tolerance of the tests, in points.
        const TOLERANCE: f64 = 0.5;

        /// The row of the header of the tests: 40 points under a gutter of 6, the first button 6
        /// points from the window's side.
        const ROW: ButtonRow = ButtonRow {
            top_pt: 6.0,
            height_pt: 40.0,
            left_pt: 6.0,
            tolerance_pt: TOLERANCE,
        };

        /// The container of the title bar as the system lays it out: across the window, 28 high.
        const SYSTEM_BAR: Rect = Rect {
            left: 0.0,
            top: 0.0,
            width: WIDTH,
            height: 28.0,
        };

        /// The size of a button of the double.
        const BUTTON: (f64, f64) = (14.0, 16.0);

        /// The near edge of each button from the starting side, and its top, as the system lays
        /// them out.
        const SYSTEM_ACROSS: [f64; BUTTONS] = [7.0, 27.0, 47.0];
        const SYSTEM_TOP: f64 = 6.0;

        /// The buttons laid out by the system in a bar, from `side`.
        fn system_buttons(bar: &Rect, side: Side) -> [Rect; BUTTONS] {
            SYSTEM_ACROSS.map(|across| Rect {
                left: match side {
                    Side::Left => bar.left + across,
                    Side::Right => bar.right() - across - BUTTON.0,
                },
                top: bar.top + SYSTEM_TOP,
                width: BUTTON.0,
                height: BUTTON.1,
            })
        }

        /// A write the double received.
        #[derive(Debug, Clone, Copy, PartialEq)]
        enum Write {
            Bar(Rect),
            Button(usize, f64, f64),
        }

        /// A title bar that may refuse to move: its buttons stay where they are, or, after a given
        /// count of writes, it lays the bar and the buttons out itself, as AppKit may; or it is of
        /// another form, the three buttons not the direct children of one view of the container.
        struct Double {
            width: f64,
            height: f64,
            bar: Rect,
            /// The frame of the container as the search of a call read it: frozen at the start of
            /// each call ([`Double::search`]), as AppKit's title bar keeps the one `find` read.
            found: Rect,
            buttons: [Rect; BUTTONS],
            bar_id: u32,
            buttons_stay: bool,
            relaid: Option<(usize, Rect, [Rect; BUTTONS])>,
            another_form: bool,
            /// How many times the parent of the buttons was taken: what stands, in the double, for
            /// the second copy of a list of children.
            parents_taken: core::cell::Cell<usize>,
            writes: Vec<Write>,
        }

        impl Double {
            fn new(side: Side) -> Self {
                Double {
                    width: WIDTH,
                    height: HEIGHT,
                    bar: SYSTEM_BAR,
                    found: SYSTEM_BAR,
                    buttons: system_buttons(&SYSTEM_BAR, side),
                    bar_id: 1,
                    buttons_stay: false,
                    relaid: None,
                    another_form: false,
                    parents_taken: core::cell::Cell::new(0),
                    writes: Vec::new(),
                }
            }

            /// The search of the title bar, at the start of a call: the frame of the container is
            /// read once and frozen for the call.
            fn search(&mut self) -> &mut Self {
                self.found = self.bar;
                self
            }

            fn wrote(&mut self, write: Write) {
                self.writes.push(write);
                if let Some((count, bar, buttons)) = self.relaid
                    && self.writes.len() == count
                {
                    self.bar = bar;
                    self.buttons = buttons;
                }
            }
        }

        impl BarFrames for Double {
            type Bar = u32;
            type Parent = ();

            fn window_width(&self) -> f64 {
                self.width
            }

            fn window_height(&self) -> f64 {
                self.height
            }

            fn bar_as_found(&self) -> Rect {
                self.found
            }

            fn bar(&self) -> Rect {
                self.bar
            }

            fn buttons(&self) -> [Rect; BUTTONS] {
                self.buttons
            }

            fn parent_of_buttons(&self) -> Option<()> {
                self.parents_taken.set(self.parents_taken.get() + 1);
                (!self.another_form).then_some(())
            }

            fn set_bar(&mut self, frame: Rect) {
                self.bar = frame;
                self.wrote(Write::Bar(frame));
            }

            fn set_button_origin(&mut self, _parent: &(), button: usize, frame: Rect) {
                if !self.buttons_stay {
                    self.buttons[button].left = frame.left;
                    self.buttons[button].top = frame.top;
                }
                self.wrote(Write::Button(button, frame.left, frame.top));
            }

            fn holds(&self, bar: &u32) -> bool {
                *bar == self.bar_id
            }

            fn keep(&self) -> u32 {
                self.bar_id
            }
        }

        fn placed(answer: Answer<u32>) -> (Rect, bool, Option<Held<u32>>) {
            match answer {
                Answer::Placed {
                    group,
                    moved,
                    before,
                } => (group, moved, before),
                Answer::SystemPlaced => panic!("SystemPlaced where Placed was due"),
                Answer::Unplaced { as_before } => {
                    panic!("Unplaced {{ as_before: {as_before} }} where Placed was due")
                }
            }
        }

        fn unplaced(answer: Answer<u32>) -> bool {
            match answer {
                Answer::Unplaced { as_before } => as_before,
                Answer::Placed { moved, .. } => {
                    panic!("Placed (moved: {moved}) where Unplaced was due")
                }
                Answer::SystemPlaced => panic!("SystemPlaced where Unplaced was due"),
            }
        }

        fn assert_near(is: f64, wanted: f64, what: &str) {
            assert!(
                near(is, wanted, 1e-9),
                "{what}: {is} where {wanted} was due"
            );
        }

        /// Each button centred in the row, the first at the margin from the starting side, the
        /// gaps of the system kept; the container grown to the row, its edges unchanged; on both
        /// sides. Red if a button is not centred, the first not at the margin, or a gap changed.
        #[test]
        fn buttons_centred_in_the_row_from_their_starting_side() {
            for side in [Side::Left, Side::Right] {
                let mut double = Double::new(side);
                let (group, moved, before) = placed(place_on(double.search(), &ROW));
                assert!(
                    moved && before.is_some(),
                    "{side:?}: a placement that wrote"
                );
                assert_eq!(
                    double.bar,
                    Rect {
                        height: ROW.top_pt + ROW.height_pt,
                        ..SYSTEM_BAR
                    },
                    "{side:?}: the container grown to the row"
                );
                let centre = ROW.top_pt + ROW.height_pt / 2.0;
                for (index, button) in double.buttons.iter().enumerate() {
                    assert_near(button.top + button.height / 2.0, centre, "centred");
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
                assert_eq!(
                    group,
                    group_of(&double.buttons),
                    "{side:?}: the group read back"
                );
            }
        }

        /// A row whose bottom passes the bottom of the window, then a margin larger than its width:
        /// neither is refused, both are placed; the container never grows past the window, the
        /// buttons stay on the row. Red if a row is refused or not `Placed`, if the container is
        /// written higher than the window, or if a button is off its place in the row.
        #[test]
        fn row_outside_the_window_is_placed_not_refused() {
            let rows = [
                ButtonRow {
                    top_pt: HEIGHT - 20.0,
                    ..ROW
                },
                ButtonRow {
                    left_pt: WIDTH + 100.0,
                    ..ROW
                },
            ];
            for row in rows {
                assert_eq!(check_row(&row), Ok(()), "{row:?} refused");
                let mut double = Double::new(Side::Left);
                let (_, moved, _) = placed(place_on(double.search(), &row));
                assert!(moved, "{row:?}: the placement wrote nothing");
                let wanted = (row.top_pt + row.height_pt).min(HEIGHT);
                assert_near(double.bar.height, wanted, "the container's height");
                for write in &double.writes {
                    if let Write::Bar(frame) = write {
                        assert!(
                            frame.top + frame.height <= HEIGHT,
                            "{row:?}: the container written past the window: {frame:?}"
                        );
                    }
                }
                let centre = row.top_pt + row.height_pt / 2.0;
                for (index, button) in double.buttons.iter().enumerate() {
                    assert_near(button.top + button.height / 2.0, centre, "centred");
                    assert_near(
                        button.left,
                        row.left_pt + SYSTEM_ACROSS[index] - SYSTEM_ACROSS[0],
                        "the margin and the gaps of the system",
                    );
                }
            }
        }

        /// A second call finds the buttons in place and writes nothing; it gives no place, and
        /// never takes the parent of the buttons (the second copy of a list of children is made
        /// only by a call that writes). Red if the second call writes, gives a place, or takes the
        /// parent.
        #[test]
        fn second_call_writes_nothing() {
            let mut double = Double::new(Side::Left);
            let _ = placed(place_on(double.search(), &ROW));
            assert_eq!(
                double.parents_taken.get(),
                1,
                "the call that wrote took the parent once"
            );
            double.writes.clear();
            double.parents_taken.set(0);
            let (_, moved, before) = placed(place_on(double.search(), &ROW));
            assert!(!moved, "the second call moved");
            assert!(before.is_none(), "a call that only reads gave a place");
            assert!(double.writes.is_empty(), "the second call wrote");
            assert_eq!(
                double.parents_taken.get(),
                0,
                "a call that only reads took the parent of the buttons"
            );
        }

        /// A bar of another form (the three buttons not the direct children of one view of the
        /// container): a placement or a putting back that would write answers
        /// `Unplaced { as_before: true }`, nothing written; a call where all is in place answers
        /// `Placed { moved: false }`. Red if anything is written on such a bar, if a call that
        /// would write answers otherwise, or if a call in place is refused for the form of a bar it
        /// does not write.
        #[test]
        fn bar_of_another_form_is_never_written() {
            let mut double = Double::new(Side::Left);
            double.another_form = true;
            let (bar, buttons) = (double.bar, double.buttons);
            assert!(
                unplaced(place_on(double.search(), &ROW)),
                "the answer says the buttons are not as before"
            );
            assert!(double.writes.is_empty(), "a placement wrote on it");
            assert_eq!((double.bar, double.buttons), (bar, buttons));

            let mut double = Double::new(Side::Left);
            let (_, _, before) = placed(place_on(double.search(), &ROW));
            let Some(before) = before else {
                panic!("the placement gave no place");
            };
            double.another_form = true;
            double.writes.clear();
            let (_, moved, _) = placed(place_on(double.search(), &ROW));
            assert!(!moved && double.writes.is_empty(), "a call in place wrote");
            assert!(
                unplaced(restore_on(
                    double.search(),
                    &before.bar,
                    &before.place,
                    TOLERANCE
                )),
                "the answer says the buttons are not as before"
            );
            assert!(double.writes.is_empty(), "a putting back wrote on it");
        }

        /// A container whose top is not the window's (2 points lower): the height of the target
        /// counts from the window's top, so its bottom would pass the row by 2 points, under the
        /// header. A placement answers `Unplaced { as_before: true }`, nothing written, on both
        /// sides. Red if anything is written on such a bar, or if the answer is another. (A putting
        /// back follows rule R, the top read again: `system_buttons_restore_keeps_the_current_width`.)
        #[test]
        fn bar_below_the_window_top_is_never_placed() {
            let lower = Rect {
                top: 2.0,
                ..SYSTEM_BAR
            };
            for side in [Side::Left, Side::Right] {
                let mut double = Double::new(side);
                double.bar = lower;
                double.buttons = system_buttons(&lower, side);
                let (bar, buttons) = (double.bar, double.buttons);
                assert!(
                    unplaced(place_on(double.search(), &ROW)),
                    "{side:?}: the answer says the buttons are not as before"
                );
                assert!(
                    double.writes.is_empty(),
                    "{side:?}: a placement wrote on it"
                );
                assert_eq!((double.bar, double.buttons), (bar, buttons));
            }
        }

        /// A row lower than one of the buttons read is refused (step 4, checked by the search of the
        /// title bar before the container is looked for); one as high as the highest is not. Red if
        /// a single button lower than the row is let through, or a row exactly as high refused.
        #[test]
        fn row_lower_than_a_button_is_refused() {
            let heights = [BUTTON.1, BUTTON.1, BUTTON.1 + 2.0];
            assert_eq!(
                check_fits(BUTTON.1 + 1.0, heights),
                Err(BridgeError::ButtonRowInvalid)
            );
            assert_eq!(check_fits(BUTTON.1 + 2.0, heights), Ok(()));
        }

        /// `system_buttons_restored_when_unplaced`: buttons that refuse to move are read back off
        /// the target; the place read before is put back by rule R. Red if the frames are not those
        /// of before the call, or the answer is not `Unplaced { as_before: true }`.
        #[test]
        fn system_buttons_restored_when_unplaced() {
            let mut double = Double::new(Side::Left);
            double.buttons_stay = true;
            let buttons = double.buttons;
            let as_before = unplaced(place_on(double.search(), &ROW));
            assert!(as_before, "the answer says the buttons are not as before");
            assert_eq!(
                double.bar, SYSTEM_BAR,
                "the container is not as before the call"
            );
            assert_eq!(
                double.buttons, buttons,
                "the buttons are not as before the call"
            );
            let bars = double
                .writes
                .iter()
                .filter(|write| matches!(write, Write::Bar(_)))
                .count();
            assert_eq!(bars, 2, "the container written, then put back");
        }

        /// `system_buttons_relaid_by_appkit_says_so`: the double lays the bar and the buttons out
        /// itself once the placement is written, at a place of its own. Red if the answer is not
        /// `Unplaced { as_before: false }`.
        #[test]
        fn system_buttons_relaid_by_appkit_says_so() {
            let mut double = Double::new(Side::Left);
            double.buttons_stay = true;
            let own = Rect {
                left: 3.0,
                top: 2.0,
                width: WIDTH - 100.0,
                height: SYSTEM_BAR.height + 2.0,
            };
            // The placement writes the container and the three buttons; AppKit lays the bar out
            // after the fourth write.
            let placement_writes = 1 + BUTTONS;
            double.relaid = Some((placement_writes, own, system_buttons(&own, Side::Left)));
            let as_before = unplaced(place_on(double.search(), &ROW));
            assert!(
                !as_before,
                "a bar laid out by AppKit meanwhile said as before"
            );
            assert_eq!(
                double.writes.get(placement_writes),
                Some(&Write::Bar(Rect {
                    height: SYSTEM_BAR.height,
                    ..own
                })),
                "the putting back did not write the container read back, at the height read before"
            );
        }

        /// `system_buttons_restore_keeps_the_current_width`: between the placement and the putting
        /// back, the container's width, left and top change (the window was resized); on both
        /// sides. Red if the putting back writes a width, a left or a top other than those read at
        /// that moment, a size of a button, or if a button is not at its offset from the starting
        /// side.
        #[test]
        fn system_buttons_restore_keeps_the_current_width() {
            for side in [Side::Left, Side::Right] {
                let mut double = Double::new(side);
                let (_, _, before) = placed(place_on(double.search(), &ROW));
                let Some(before) = before else {
                    panic!("{side:?}: the placement gave no place");
                };
                let resized = Rect {
                    left: 3.0,
                    top: 2.0,
                    width: WIDTH + 200.0,
                    height: double.bar.height,
                };
                double.width = resized.right();
                double.bar = resized;
                double.buttons = system_buttons(&resized, side).map(|button| Rect {
                    top: button.top + 12.0,
                    ..button
                });
                double.writes.clear();
                let (_, moved, _) = placed(restore_on(
                    double.search(),
                    &before.bar,
                    &before.place,
                    TOLERANCE,
                ));
                assert!(moved, "{side:?}: the putting back wrote nothing");
                assert_eq!(
                    double.writes.first(),
                    Some(&Write::Bar(Rect {
                        height: SYSTEM_BAR.height,
                        ..resized
                    })),
                    "{side:?}: the container written with the edges read now"
                );
                assert_eq!(
                    double.bar,
                    Rect {
                        height: SYSTEM_BAR.height,
                        ..resized
                    }
                );
                for (button, system) in double.buttons.iter().zip(system_buttons(&resized, side)) {
                    assert_eq!(*button, system, "{side:?}: a button off its place");
                }
            }
        }

        /// `system_buttons_restore_on_a_rebuilt_bar_writes_nothing`: the container is not the one
        /// of the place kept (AppKit rebuilt the bar). Red if anything is written, or the answer is
        /// not `SystemPlaced`.
        #[test]
        fn system_buttons_restore_on_a_rebuilt_bar_writes_nothing() {
            let mut double = Double::new(Side::Left);
            let (_, _, before) = placed(place_on(double.search(), &ROW));
            let Some(before) = before else {
                panic!("the placement gave no place");
            };
            double.bar_id += 1;
            double.writes.clear();
            assert!(matches!(
                restore_on(double.search(), &before.bar, &before.place, TOLERANCE),
                Answer::SystemPlaced
            ));
            assert!(
                double.writes.is_empty(),
                "the putting back wrote on a rebuilt bar"
            );
        }
    }
}
