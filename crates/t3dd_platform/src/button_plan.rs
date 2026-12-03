//! The place of the three buttons of the system in a row of the header, out of full screen and in
//! the full screen of the system (`docs/design/presentation.md` 15.3, 15.13, 16.4 and 16.16 (a)).
//!
//! The boundary with the system reads, writes and reads back; it computes nothing. Everything
//! decided about the place of the buttons is decided here, by small pure machines the caller hands
//! to the boundary through a copy of their fields: [`ButtonsOnRow`] places the buttons in a row,
//! [`PlaceBack`] puts a place kept back, [`HeadOnRow`] holds the head of a window in full screen
//! (the three buttons made for it on the row, the detached title bar hidden). Each takes what the
//! boundary read and gives what it must write, step by step, during one call of the boundary. They
//! read nothing, write nothing, allocate nothing and never panic, on any value; they are the same
//! on every target, so their tests run everywhere. [`button_group`] gives the rectangle of the
//! three buttons.
//!
//! A rectangle is `[left, top, width, height]`, in points from the window's top-left corner, `top`
//! going down.

use crate::menu_band::finite_above_zero;

/// Fixed (format): the parts of a rectangle, in this order: left, top, width, height.
const RECT_PARTS: usize = 4;

/// Fixed (format): the parts of a point (left, top) or of a size (width, height).
const PAIR_PARTS: usize = 2;

/// A rectangle: `[left, top, width, height]`, points from the window's top-left corner.
pub type RectPt = [f64; RECT_PARTS];

/// Fixed (structure): the standard buttons of a window, in this order: close, minimize, zoom.
const BUTTONS: usize = 3;

/// Fixed (structure): the rank of close among the three buttons.
const CLOSE: usize = 0;

/// Fixed (structure): the rank of minimize among the three buttons.
const MINIMIZE: usize = 1;

/// Fixed (structure): the rank of zoom among the three buttons.
const ZOOM: usize = 2;

/// Fixed (math): half of a length; a button is centred in its row by half the room left.
const HALF: f64 = 0.5;

/// The row of a header the buttons are placed in: points, from the window's top-left corner. The
/// tolerance, read from its setting by the caller, is passed beside it.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct SystemButtonsRow {
    /// The top of the row, from the top of the window.
    pub top_pt: f64,
    /// The height of the row; the buttons are centred in it.
    pub height_pt: f64,
    /// The margin of the first button (close) from the window's starting side: the left edge, or
    /// the right one in a language written from right to left.
    pub left_pt: f64,
}

/// What the boundary read of a title bar, copied by the caller; nothing in it is decided.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct TitleBarReading {
    /// The width and the height of the window.
    pub window_pt: [f64; PAIR_PARTS],
    /// The frame of the container of the title bar, brought to the window.
    pub container_pt: RectPt,
    /// The frame of the container as it is in its parent (the frame of the window).
    pub container_in_frame_pt: RectPt,
    /// The frames of close, minimize and zoom, brought to the window.
    pub buttons_pt: [RectPt; BUTTONS],
}

/// What the boundary writes: the frame of the container, then the origin (left, top) of each
/// button; the size of a button is never written.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct TitleBarWriting {
    /// The frame of the container.
    pub container_pt: RectPt,
    /// The origin of close, minimize and zoom: left, top.
    pub origins_pt: [[f64; PAIR_PARTS]; BUTTONS],
}

/// A place of the buttons, as read before a call wrote: the height of the container, the side the
/// buttons start from, and each button's offsets from the container's top and from its starting
/// side. The boundary keeps it with the container, without reading it, and hands it back to
/// [`PlaceBack`].
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct PlaceKept {
    /// The height of the container.
    pub height_pt: f64,
    /// The buttons start from the right edge (a language written from right to left).
    pub from_right: bool,
    /// Each button's offsets: down from the container's top, across from its starting side to the
    /// button's near edge.
    pub offsets_pt: [[f64; PAIR_PARTS]; BUTTONS],
}

/// What a machine decides on the first reading of a call.
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum TitleBarDecision {
    /// The row cannot hold the buttons (lower than one of them), or no place was given back:
    /// refused, nothing written.
    Refused,
    /// The title bar is not of the form expected: nothing written.
    OtherForm,
    /// Already at the target, to the tolerance: nothing written.
    Keep,
    /// Write `write`; `before` is the place read, kept for a later putting back.
    Write {
        /// What to write.
        write: TitleBarWriting,
        /// The place read before the write.
        before: PlaceKept,
    },
}

/// A rectangle, from the window's top-left corner, `top` going down.
#[derive(Debug, Clone, Copy, PartialEq)]
struct Rect {
    left: f64,
    top: f64,
    width: f64,
    height: f64,
}

impl Rect {
    fn of([left, top, width, height]: RectPt) -> Self {
        Rect {
            left,
            top,
            width,
            height,
        }
    }

    fn right(&self) -> f64 {
        self.left + self.width
    }

    fn parts(&self) -> RectPt {
        [self.left, self.top, self.width, self.height]
    }
}

/// Fixed (structure): an empty rectangle, the state of a machine before its first reading.
const NO_RECT: Rect = Rect {
    left: 0.0,
    top: 0.0,
    width: 0.0,
    height: 0.0,
};

/// Fixed (structure): an empty place, the state of a machine before its first reading.
const NO_PLACE: PlaceKept = PlaceKept {
    height_pt: 0.0,
    from_right: false,
    offsets_pt: [[0.0; PAIR_PARTS]; BUTTONS],
};

/// Whether `a` is within `tolerance` of `b` (never, for a value not finite).
fn near(a: f64, b: f64, tolerance: f64) -> bool {
    (a - b).abs() <= tolerance
}

/// A row judged alone, with its tolerance: every value of the row finite and not negative, of some
/// height, its bottom finite; the tolerance finite and above zero.
fn row_holds(row: &SystemButtonsRow, tolerance_pt: f64) -> bool {
    [row.top_pt, row.height_pt, row.left_pt]
        .iter()
        .all(|value| value.is_finite() && *value >= 0.0)
        && row.height_pt > 0.0
        && (row.top_pt + row.height_pt).is_finite()
        && finite_above_zero(tolerance_pt)
}

/// Whether a row is lower than one of `buttons`.
fn lower_than_a_button(row: &SystemButtonsRow, buttons: &[Rect; BUTTONS]) -> bool {
    buttons.iter().any(|button| row.height_pt < button.height)
}

/// Whether the container's left, top and width are those of `edges`, to the tolerance.
fn same_edges(bar: &Rect, edges: &Rect, tolerance: f64) -> bool {
    near(bar.left, edges.left, tolerance)
        && near(bar.top, edges.top, tolerance)
        && near(bar.width, edges.width, tolerance)
}

/// Whether two rectangles are the same, to the tolerance.
fn same_rect(a: &Rect, b: &Rect, tolerance: f64) -> bool {
    same_edges(a, b, tolerance) && near(a.height, b.height, tolerance)
}

/// Whether the buttons start from the right edge: close right of zoom.
fn starts_from_right(buttons: &[Rect; BUTTONS]) -> bool {
    buttons[CLOSE].left > buttons[ZOOM].left
}

/// The place of `buttons` in `bar`, counted from the side `from_right` says.
fn read_place(bar: &Rect, buttons: &[Rect; BUTTONS], from_right: bool) -> PlaceKept {
    PlaceKept {
        height_pt: bar.height,
        from_right,
        offsets_pt: buttons.map(|button| {
            [
                button.top - bar.top,
                if from_right {
                    bar.right() - button.right()
                } else {
                    button.left - bar.left
                },
            ]
        }),
    }
}

/// The target of `row`, from the place `read` of `buttons` in `bar`: the container grown to the row
/// if it is lower (its top the window's), but never past the window's height; each button centred
/// in the row, the first at the margin, the others at the gaps read. The window never refuses a
/// row: a button whose place falls outside the window is cut by it, as the header is.
fn target_place(
    bar: &Rect,
    buttons: &[Rect; BUTTONS],
    read: PlaceKept,
    row: &SystemButtonsRow,
    [window_width, window_height]: [f64; PAIR_PARTS],
) -> PlaceKept {
    let first = if read.from_right {
        row.left_pt - (window_width - bar.right())
    } else {
        row.left_pt - bar.left
    };
    let mut target = read;
    target.height_pt = bar
        .height
        .max((row.top_pt + row.height_pt).min(window_height));
    for (offset, (button, was)) in target
        .offsets_pt
        .iter_mut()
        .zip(buttons.iter().zip(read.offsets_pt))
    {
        offset[0] = row.top_pt + (row.height_pt - button.height) * HALF - bar.top;
        offset[1] = first + (was[1] - read.offsets_pt[CLOSE][1]);
    }
    target
}

/// Whether `bar` and `buttons` are at `place`, the container's edges at `edges`.
fn at_place(
    bar: &Rect,
    buttons: &[Rect; BUTTONS],
    edges: &Rect,
    place: &PlaceKept,
    tolerance: f64,
) -> bool {
    let read = read_place(bar, buttons, place.from_right);
    same_edges(bar, edges, tolerance)
        && near(read.height_pt, place.height_pt, tolerance)
        && read
            .offsets_pt
            .iter()
            .zip(place.offsets_pt)
            .all(|(is, wanted)| {
                near(is[0], wanted[0], tolerance) && near(is[1], wanted[1], tolerance)
            })
}

/// What writes `place` into the container whose edges are `edges`: its frame with those edges and
/// the height of `place`, then each button, of the size read in `buttons`, at its offsets.
fn writing_of(edges: &Rect, buttons: &[Rect; BUTTONS], place: &PlaceKept) -> TitleBarWriting {
    let mut origins_pt = [[0.0; PAIR_PARTS]; BUTTONS];
    for (origin, (button, offset)) in origins_pt
        .iter_mut()
        .zip(buttons.iter().zip(place.offsets_pt))
    {
        let left = if place.from_right {
            edges.right() - offset[1] - button.width
        } else {
            edges.left + offset[1]
        };
        *origin = [left, edges.top + offset[0]];
    }
    TitleBarWriting {
        container_pt: Rect {
            height: place.height_pt,
            ..*edges
        }
        .parts(),
        origins_pt,
    }
}

/// Whether every value of a writing is finite.
fn writing_finite(write: &TitleBarWriting) -> bool {
    write.container_pt.iter().all(|value| value.is_finite())
        && write
            .origins_pt
            .iter()
            .flatten()
            .all(|value| value.is_finite())
}

/// Whether every value of a place is finite.
fn place_finite(place: &PlaceKept) -> bool {
    place.height_pt.is_finite()
        && place
            .offsets_pt
            .iter()
            .flatten()
            .all(|value| value.is_finite())
}

/// The part the two machines share once the target is known: the read back judged against it,
/// rule R, and its judgement.
#[derive(Debug, Clone, Copy)]
struct Moving {
    tolerance_pt: f64,
    /// The container as read at the start of the call.
    first: Rect,
    /// The place to write.
    target: PlaceKept,
    /// The place read at the start of the call, put back by rule R.
    before: PlaceKept,
    /// The container as read when the place before was put back.
    now: Rect,
}

impl Moving {
    const fn new(tolerance_pt: f64) -> Self {
        Moving {
            tolerance_pt,
            first: NO_RECT,
            target: NO_PLACE,
            before: NO_PLACE,
            now: NO_RECT,
        }
    }

    /// Records the target and the place read, and decides: nothing to write if already at the
    /// target; else the writing, if every value of it and of the place read is finite (a reading
    /// that gives none is of a form not expected).
    fn decide(
        &mut self,
        bar: Rect,
        buttons: &[Rect; BUTTONS],
        target: PlaceKept,
        before: PlaceKept,
    ) -> TitleBarDecision {
        self.first = bar;
        self.target = target;
        self.before = before;
        if at_place(&bar, buttons, &bar, &target, self.tolerance_pt) {
            return TitleBarDecision::Keep;
        }
        let write = writing_of(&bar, buttons, &target);
        if writing_finite(&write) && place_finite(&before) {
            TitleBarDecision::Write { write, before }
        } else {
            TitleBarDecision::OtherForm
        }
    }

    fn holds(&self, back: &TitleBarReading) -> bool {
        at_place(
            &Rect::of(back.container_pt),
            &back.buttons_pt.map(Rect::of),
            &self.first,
            &self.target,
            self.tolerance_pt,
        )
    }

    fn put_back(&mut self, now: &TitleBarReading) -> TitleBarWriting {
        self.now = Rect::of(now.container_pt);
        writing_of(&self.now, &now.buttons_pt.map(Rect::of), &self.before)
    }

    fn as_before(&self, back: &TitleBarReading) -> bool {
        at_place(
            &Rect::of(back.container_pt),
            &back.buttons_pt.map(Rect::of),
            &self.now,
            &self.before,
            self.tolerance_pt,
        ) && same_edges(&self.now, &self.first, self.tolerance_pt)
    }
}

/// The form a title bar must have to be written: the frame of its container the same in the
/// window as in its parent (the frame of the window drawn at the window's origin, unflipped).
fn form_holds(read: &TitleBarReading, tolerance_pt: f64) -> bool {
    same_rect(
        &Rect::of(read.container_pt),
        &Rect::of(read.container_in_frame_pt),
        tolerance_pt,
    )
}

/// The placement of the buttons in a row (`docs/design/presentation.md` 15.3): the container grown
/// to the row, its top the window's, never past the window's height; the buttons centred in the
/// row, the first at the margin from their starting side, the gaps the system put between them
/// kept. Its steps are those of the plan of the boundary.
#[derive(Debug, Clone, Copy)]
pub struct ButtonsOnRow {
    row: SystemButtonsRow,
    moving: Moving,
}

impl ButtonsOnRow {
    /// A placement in `row`, a frame read counting as at its target within `tolerance_pt`.
    #[must_use]
    pub const fn new(row: SystemButtonsRow, tolerance_pt: f64) -> Self {
        ButtonsOnRow {
            row,
            moving: Moving::new(tolerance_pt),
        }
    }

    /// The row and the tolerance judged alone, before anything is read: every value of the row
    /// finite and not negative, of some height, its bottom finite; the tolerance finite and above
    /// zero.
    #[must_use]
    pub fn judge_alone(&mut self) -> bool {
        row_holds(&self.row, self.moving.tolerance_pt)
    }

    /// The first reading: a container whose frame differs in its parent and in the window, or
    /// whose top is not the window's, is of another form; a row lower than a button is refused;
    /// already at the target, nothing to write; else the writing and the place read.
    #[must_use]
    pub fn first(&mut self, read: &TitleBarReading) -> TitleBarDecision {
        let tolerance = self.moving.tolerance_pt;
        let bar = Rect::of(read.container_pt);
        if !form_holds(read, tolerance) || !near(bar.top, 0.0, tolerance) {
            return TitleBarDecision::OtherForm;
        }
        let buttons = read.buttons_pt.map(Rect::of);
        if lower_than_a_button(&self.row, &buttons) {
            return TitleBarDecision::Refused;
        }
        let before = read_place(&bar, &buttons, starts_from_right(&buttons));
        let target = target_place(&bar, &buttons, before, &self.row, read.window_pt);
        self.moving.decide(bar, &buttons, target, before)
    }

    /// Whether the frames read back are at the target, the container's edges those read first.
    #[must_use]
    pub fn holds(&mut self, back: &TitleBarReading) -> bool {
        self.moving.holds(back)
    }

    /// Rule R: the place read first, into the container as it is `now` (its left, top and width
    /// read again), the size of a button never written.
    #[must_use]
    pub fn put_back(&mut self, now: &TitleBarReading) -> TitleBarWriting {
        self.moving.put_back(now)
    }

    /// Whether the frames read back after rule R are those of before the call: at the place read
    /// first, the container's edges those read first.
    #[must_use]
    pub fn as_before(&mut self, back: &TitleBarReading) -> bool {
        self.moving.as_before(back)
    }
}

/// The putting back of a place kept into the title bar as it is now (rule R; `restore` of
/// `docs/design/presentation.md` 15.3). Its steps are those of the plan of the boundary.
#[derive(Debug, Clone, Copy)]
pub struct PlaceBack {
    moving: Moving,
}

impl PlaceBack {
    /// A putting back, a frame read counting as at its target within `tolerance_pt`.
    #[must_use]
    pub const fn new(tolerance_pt: f64) -> Self {
        PlaceBack {
            moving: Moving::new(tolerance_pt),
        }
    }

    /// The tolerance judged alone, before anything is read: finite and above zero.
    #[must_use]
    pub fn judge_alone(&mut self) -> bool {
        finite_above_zero(self.moving.tolerance_pt)
    }

    /// The first reading and the place `kept` given back: a container whose frame differs in its
    /// parent and in the window is of another form; no place, or one not finite, is refused;
    /// already at it, nothing to write; else the writing of `kept` into the container as read,
    /// and the place read.
    #[must_use]
    pub fn first(&mut self, read: &TitleBarReading, kept: Option<&PlaceKept>) -> TitleBarDecision {
        if !form_holds(read, self.moving.tolerance_pt) {
            return TitleBarDecision::OtherForm;
        }
        let Some(kept) = kept.filter(|kept| place_finite(kept)) else {
            return TitleBarDecision::Refused;
        };
        let bar = Rect::of(read.container_pt);
        let buttons = read.buttons_pt.map(Rect::of);
        let before = read_place(&bar, &buttons, kept.from_right);
        self.moving.decide(bar, &buttons, *kept, before)
    }

    /// Whether the frames read back are at the place given back, the container's edges those read
    /// first.
    #[must_use]
    pub fn holds(&mut self, back: &TitleBarReading) -> bool {
        self.moving.holds(back)
    }

    /// Rule R: the place read first, into the container as it is `now`.
    #[must_use]
    pub fn put_back(&mut self, now: &TitleBarReading) -> TitleBarWriting {
        self.moving.put_back(now)
    }

    /// Whether the frames read back after rule R are those of before the call.
    #[must_use]
    pub fn as_before(&mut self, back: &TitleBarReading) -> bool {
        self.moving.as_before(back)
    }
}

/// The two values of the detached title bar of a window in full screen that a call writes.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct DetachedBarValues {
    /// Its content view is hidden.
    pub hidden: bool,
    /// Its window ignores the mouse.
    pub ignores_mouse: bool,
}

impl DetachedBarValues {
    /// A bar hidden, ignoring the mouse: as a call leaves it.
    pub const HIDDEN: DetachedBarValues = DetachedBarValues {
        hidden: true,
        ignores_mouse: true,
    };
}

/// The detached title bar, as the boundary found it.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum DetachedBarReading {
    /// Found by the guard of the boundary: a bar to hide, its two values as read.
    Guarded(DetachedBarValues),
    /// The guard does not hold: nothing is ever written on the bar.
    NotFound,
    /// The close button of the window is still in the window itself: no detached bar.
    InWindow,
}

/// The detached bar the head of the window already holds, compared part by part, by their
/// references, to the bar found.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum HeldBarReading {
    /// The head holds no bar.
    None,
    /// The head holds a bar.
    Held {
        /// Its window is the window of the bar found.
        same_window: bool,
        /// Its content view is the content view of the bar found.
        same_content: bool,
        /// Its values from before the head hid it.
        kept: DetachedBarValues,
    },
}

/// What the boundary read of the head of a window in full screen, copied by the caller; nothing in
/// it is decided. Rectangles are `[left, top, width, height]`, points from the window's top-left
/// corner, except those of the window's own buttons.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct HeadReading {
    /// The width and the height of the window.
    pub window_pt: [f64; PAIR_PARTS],
    /// The frames of the window's own close, minimize and zoom, in their common parent: what
    /// counts of them is their gaps along the row and their heights.
    pub system_buttons_pt: [RectPt; BUTTONS],
    /// The frames of the buttons of the head: those it holds, or those the boundary just made,
    /// in no view yet.
    pub buttons_pt: [RectPt; BUTTONS],
    /// The buttons were just made by the boundary, for this call.
    pub made: bool,
    /// Minimize is enabled (read on buttons just made).
    pub minimise_enabled: bool,
    /// A button the head holds is not hit at the centre of its frame read: a view lies above it.
    pub covered: [bool; BUTTONS],
    /// The detached bar found.
    pub bar: DetachedBarReading,
    /// The bar the head holds, compared to the one found.
    pub held_bar: HeldBarReading,
}

/// What the boundary writes for the head, in this order: the buttons just made put above
/// everything (always, for buttons just made), minimize greyed, the origins given, the buttons
/// held put above again, the bar found hidden; once the call holds, the parts of the bar held
/// given back, and the bar found kept.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct HeadWriting {
    /// The origin (left, top) to write for each button off its target; `None`: not written.
    pub origins_pt: [Option<[f64; PAIR_PARTS]>; BUTTONS],
    /// Each button the head holds to put above the other views again.
    pub raise: [bool; BUTTONS],
    /// Grey minimize.
    pub grey_minimise: bool,
    /// Hide the bar found.
    pub hide_bar: bool,
    /// The values from before the head keeps for the bar found, once the call holds; `None`: the
    /// head keeps the bar it holds.
    pub keep_bar: Option<DetachedBarValues>,
    /// The parts of the bar held to give back their values, once the call holds: its content
    /// view, then its window.
    pub give_back_held: [bool; PAIR_PARTS],
}

/// Fixed (structure): a writing with nothing in it, from which a decision is built.
const NO_HEAD_WRITING: HeadWriting = HeadWriting {
    origins_pt: [None; BUTTONS],
    raise: [false; BUTTONS],
    grey_minimise: false,
    hide_bar: false,
    keep_bar: None,
    give_back_held: [false; PAIR_PARTS],
};

/// Fixed (format): the rank of the content view among the two parts of a bar in
/// [`HeadWriting::give_back_held`].
const CONTENT_PART: usize = 0;

/// Fixed (format): the rank of the window among the two parts of a bar in
/// [`HeadWriting::give_back_held`].
const WINDOW_PART: usize = 1;

/// What [`HeadOnRow`] decides on the first reading of a call.
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum HeadDecision {
    /// The row cannot hold the buttons (lower than one of the window's own), or a value to write
    /// would not be finite: refused, nothing written.
    Refused,
    /// The gap the system puts between the window's own buttons is not read, or is not
    /// positive: not held, nothing written.
    NoSystemGap,
    /// Nothing to write: the buttons at their targets, the bar as it must be.
    Keep,
    /// Write this.
    Write(HeadWriting),
}

/// What the boundary read back once it wrote: the frames of the head's buttons, and whether each
/// is not hit at the centre of its frame read back.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct HeadReadBack {
    /// The frames of the buttons of the head, read back.
    pub buttons_pt: [RectPt; BUTTONS],
    /// A button not hit at the centre of its frame read back.
    pub covered: [bool; BUTTONS],
}

/// Whether every origin a head writing gives is finite.
fn origins_finite(write: &HeadWriting) -> bool {
    write
        .origins_pt
        .iter()
        .flatten()
        .flatten()
        .all(|value| value.is_finite())
}

/// A length read that is not finite counts as zero: the plan never gives a value to write that is
/// not finite because of one.
fn length_or_zero(length: f64) -> f64 {
    if length.is_finite() { length } else { 0.0 }
}

/// The values from before of the bar found, `read`: those read, except for a part it shares with
/// the bar the head holds (AppKit kept its window, or its content view): the value the head kept
/// for that part, the one read there being the head's own.
fn before_of(read: DetachedBarValues, held: HeldBarReading) -> DetachedBarValues {
    match held {
        HeldBarReading::Held {
            same_window,
            same_content,
            kept,
        } => DetachedBarValues {
            hidden: if same_content {
                kept.hidden
            } else {
                read.hidden
            },
            ignores_mouse: if same_window {
                kept.ignores_mouse
            } else {
                read.ignores_mouse
            },
        },
        HeldBarReading::None => read,
    }
}

/// Whether the bar the head holds is the bar found: its window and its content view both.
fn same_bar(held: HeldBarReading) -> bool {
    matches!(
        held,
        HeldBarReading::Held {
            same_window: true,
            same_content: true,
            ..
        }
    )
}

/// The head of a window in the full screen of the system held on a row of its header
/// (`docs/design/presentation.md` 16.3 (b), 16.4 and 16.16 (a)): each button centred in the row,
/// the first at the margin from the side the window's own buttons start from, the others at the
/// gaps the system put between those; the detached title bar hidden, with the values from before
/// the head keeps. Its steps are those of the plan of the boundary.
#[derive(Debug, Clone, Copy)]
pub struct HeadOnRow {
    row: SystemButtonsRow,
    tolerance_pt: f64,
    /// The targets of the first reading, against which the read back is judged.
    targets: [Rect; BUTTONS],
}

impl HeadOnRow {
    /// A head held in `row`, a frame read counting as at its target within `tolerance_pt`.
    #[must_use]
    pub const fn new(row: SystemButtonsRow, tolerance_pt: f64) -> Self {
        HeadOnRow {
            row,
            tolerance_pt,
            targets: [NO_RECT; BUTTONS],
        }
    }

    /// The row and the tolerance judged alone, before anything is read: the same judgement as
    /// [`ButtonsOnRow::judge_alone`].
    #[must_use]
    pub fn judge_alone(&mut self) -> bool {
        row_holds(&self.row, self.tolerance_pt)
    }

    /// The first reading. A row lower than one of the window's own buttons is refused; a gap of
    /// the system not read (not finite) or not positive gives [`HeadDecision::NoSystemGap`]; else
    /// the target of each button, and what to write: the origin of each button off its target, to
    /// the tolerance; a held button covered put above again; minimize greyed if the buttons were
    /// just made and it is enabled; the bar found hidden unless it is the bar held, hidden
    /// already; the values from before to keep (a part shared with the bar held takes the head's)
    /// and the parts of the bar held it does not share given back, unless it is the bar held.
    /// Nothing to write: [`HeadDecision::Keep`]; buttons just made are always written (put into
    /// their view). A value to write not finite (finite reads whose sum overflows) is refused.
    #[must_use]
    pub fn first(&mut self, read: &HeadReading) -> HeadDecision {
        let system = read.system_buttons_pt.map(Rect::of);
        if lower_than_a_button(&self.row, &system) {
            return HeadDecision::Refused;
        }
        let from_right = starts_from_right(&system);
        // The gap of each button from close, along the row from the starting side: the place of
        // the buttons read in close's own frame.
        let offsets = read_place(&system[CLOSE], &system, from_right)
            .offsets_pt
            .map(|[_, across]| across);
        if !offsets.iter().all(|offset| offset.is_finite()) || offsets[MINIMIZE] <= 0.0 {
            return HeadDecision::NoSystemGap;
        }
        let window_width = length_or_zero(read.window_pt[0]);
        let mut write = NO_HEAD_WRITING;
        for (index, frame) in read.buttons_pt.map(Rect::of).iter().enumerate() {
            let width = length_or_zero(frame.width);
            let height = length_or_zero(frame.height);
            let target = Rect {
                left: if from_right {
                    window_width - self.row.left_pt - offsets[index] - width
                } else {
                    self.row.left_pt + offsets[index]
                },
                top: self.row.top_pt + (self.row.height_pt - height) * HALF,
                width,
                height,
            };
            self.targets[index] = target;
            if !same_rect(frame, &target, self.tolerance_pt) {
                write.origins_pt[index] = Some([target.left, target.top]);
            }
            write.raise[index] = !read.made && read.covered[index];
        }
        write.grey_minimise = read.made && read.minimise_enabled;
        if let DetachedBarReading::Guarded(values) = read.bar {
            let same = same_bar(read.held_bar);
            write.hide_bar = !same || values != DetachedBarValues::HIDDEN;
            if !same {
                write.keep_bar = Some(before_of(values, read.held_bar));
                if let HeldBarReading::Held {
                    same_window,
                    same_content,
                    ..
                } = read.held_bar
                {
                    write.give_back_held[CONTENT_PART] = !same_content;
                    write.give_back_held[WINDOW_PART] = !same_window;
                }
            }
        }
        if !origins_finite(&write) {
            return HeadDecision::Refused;
        }
        if !read.made && write == NO_HEAD_WRITING {
            HeadDecision::Keep
        } else {
            HeadDecision::Write(write)
        }
    }

    /// Whether the frames read back are at their targets, to the tolerance, and each button is hit
    /// at its centre.
    #[must_use]
    pub fn holds(&mut self, back: &HeadReadBack) -> bool {
        back.buttons_pt
            .iter()
            .zip(&self.targets)
            .all(|(frame, target)| same_rect(&Rect::of(*frame), target, self.tolerance_pt))
            && !back.covered.iter().any(|covered| *covered)
    }
}

/// The rectangle of the three buttons: from the leftmost left and the highest top to the rightmost
/// right and the lowest bottom.
#[must_use]
pub fn button_group(buttons: &[RectPt; BUTTONS]) -> RectPt {
    let buttons = buttons.map(Rect::of);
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
    [left, top, right - left, bottom - top]
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The width and the height of the window of the tests, in points.
    const WINDOW: [f64; 2] = [800.0, 500.0];

    /// The tolerance of the tests, in points.
    const TOLERANCE: f64 = 0.5;

    /// The row of the header of the tests: 40 points under a gutter of 6, the first button 6
    /// points from the window's side.
    const ROW: SystemButtonsRow = SystemButtonsRow {
        top_pt: 6.0,
        height_pt: 40.0,
        left_pt: 6.0,
    };

    /// The container of the title bar as the system lays it out: across the window, 28 high.
    const SYSTEM_BAR: RectPt = [0.0, 0.0, 800.0, 28.0];

    /// The size of a button: width, height.
    const BUTTON: [f64; 2] = [14.0, 16.0];

    /// The near edge of each button from the starting side, as the system lays them out: gaps of
    /// 20 then 22 points, so that a gap written fixed shows.
    const SYSTEM_ACROSS: [f64; BUTTONS] = [7.0, 27.0, 49.0];

    /// The top of each button in the bar, as the system lays them out.
    const SYSTEM_TOP: f64 = 6.0;

    /// The buttons laid out by the system in `bar`, from the right if `from_right`.
    fn system_buttons(bar: RectPt, from_right: bool) -> [RectPt; BUTTONS] {
        let bar = Rect::of(bar);
        SYSTEM_ACROSS.map(|across| {
            [
                if from_right {
                    bar.right() - across - BUTTON[0]
                } else {
                    bar.left + across
                },
                bar.top + SYSTEM_TOP,
                BUTTON[0],
                BUTTON[1],
            ]
        })
    }

    /// A reading of the system's title bar, the container `bar`, from the right if `from_right`.
    fn reading(bar: RectPt, from_right: bool) -> TitleBarReading {
        TitleBarReading {
            window_pt: WINDOW,
            container_pt: bar,
            container_in_frame_pt: bar,
            buttons_pt: system_buttons(bar, from_right),
        }
    }

    /// The reading after `write`, the buttons keeping the size read in `read`.
    fn after(read: &TitleBarReading, write: &TitleBarWriting) -> TitleBarReading {
        let mut buttons_pt = read.buttons_pt;
        for (button, origin) in buttons_pt.iter_mut().zip(write.origins_pt) {
            button[0] = origin[0];
            button[1] = origin[1];
        }
        TitleBarReading {
            container_pt: write.container_pt,
            container_in_frame_pt: write.container_pt,
            buttons_pt,
            ..*read
        }
    }

    fn written(decision: TitleBarDecision) -> (TitleBarWriting, PlaceKept) {
        match decision {
            TitleBarDecision::Write { write, before } => (write, before),
            other => panic!("{other:?} where Write was due"),
        }
    }

    fn assert_near(is: f64, wanted: f64, what: &str) {
        assert!(
            near(is, wanted, 1e-9),
            "{what}: {is} where {wanted} was due"
        );
    }

    /// Each button centred in the row, the first at the margin from its starting side, the gaps of
    /// the system kept, on both sides; the container grown to the row, never past the window; a
    /// reading already at the target, to the tolerance, gives nothing to write; a container lower
    /// than the window's top is of another form; the target read back holds, a frame off it does
    /// not. Red if the centring, the mirror at the right, the gaps read, the bound of the window,
    /// the `Keep` within the tolerance or the check of the top is taken out.
    #[test]
    fn title_bar_plan_follows_the_row() {
        for from_right in [false, true] {
            let read = reading(SYSTEM_BAR, from_right);
            let mut plan = ButtonsOnRow::new(ROW, TOLERANCE);
            assert!(plan.judge_alone());
            let (write, before) = written(plan.first(&read));
            assert_eq!(
                before,
                read_place(
                    &Rect::of(SYSTEM_BAR),
                    &read.buttons_pt.map(Rect::of),
                    from_right
                )
            );
            assert_eq!(
                write.container_pt,
                [0.0, 0.0, 800.0, ROW.top_pt + ROW.height_pt]
            );
            let centre = ROW.top_pt + ROW.height_pt * HALF;
            for (index, origin) in write.origins_pt.iter().enumerate() {
                assert_near(origin[1] + BUTTON[1] * HALF, centre, "centred");
                let across = if from_right {
                    WINDOW[0] - (origin[0] + BUTTON[0])
                } else {
                    origin[0]
                };
                assert_near(
                    across,
                    ROW.left_pt + SYSTEM_ACROSS[index] - SYSTEM_ACROSS[CLOSE],
                    "the margin and the gaps of the system",
                );
            }
            let back = after(&read, &write);
            assert!(plan.holds(&back), "{from_right}: the target read back");
            let mut off = back;
            off.buttons_pt[1][1] += 2.0 * TOLERANCE;
            assert!(
                !plan.holds(&off),
                "{from_right}: a button off the target held"
            );

            // Already at the target, a button a little low within the tolerance: nothing to write.
            let mut near_target = back;
            near_target.buttons_pt[2][1] += TOLERANCE * HALF;
            let mut plan = ButtonsOnRow::new(ROW, TOLERANCE);
            assert_eq!(plan.first(&near_target), TitleBarDecision::Keep);
        }

        // A row whose bottom passes the window's: the container grows to the window, no further.
        let low = SystemButtonsRow {
            top_pt: WINDOW[1] - 20.0,
            ..ROW
        };
        let mut plan = ButtonsOnRow::new(low, TOLERANCE);
        let (write, _) = written(plan.first(&reading(SYSTEM_BAR, false)));
        assert_near(
            write.container_pt[3],
            WINDOW[1],
            "the container bounded by the window",
        );

        // A container 2 points below the window's top: of another form, nothing to write.
        let lower = [0.0, 2.0, 800.0, 28.0];
        let mut plan = ButtonsOnRow::new(ROW, TOLERANCE);
        assert_eq!(
            plan.first(&reading(lower, false)),
            TitleBarDecision::OtherForm
        );

        // A container whose frame in its parent is not the one in the window: of another form.
        let mut moved = reading(SYSTEM_BAR, false);
        moved.container_in_frame_pt[1] += 2.0 * TOLERANCE;
        let mut plan = ButtonsOnRow::new(ROW, TOLERANCE);
        assert_eq!(plan.first(&moved), TitleBarDecision::OtherForm);

        // A row lower than one button is refused; one as high as the highest is not.
        let mut taller = reading(SYSTEM_BAR, false);
        taller.buttons_pt[2][3] = BUTTON[1] + 2.0;
        let short = SystemButtonsRow {
            height_pt: BUTTON[1] + 1.0,
            ..ROW
        };
        assert_eq!(
            ButtonsOnRow::new(short, TOLERANCE).first(&taller),
            TitleBarDecision::Refused
        );
        let enough = SystemButtonsRow {
            height_pt: BUTTON[1] + 2.0,
            ..ROW
        };
        assert_ne!(
            ButtonsOnRow::new(enough, TOLERANCE).first(&taller),
            TitleBarDecision::Refused
        );
    }

    /// Rule R: off the target, the place read first is put back into the container as it is read
    /// now (its left, top and width; the window was resized meanwhile), on both sides; the frames
    /// read back at it, the container's edges those of the first reading, are as before; at it but
    /// in a container whose edges moved, they are not; nor with a button AppKit moved during the
    /// putting back, the edges untouched. A putting back of a place kept follows the same rule. Red
    /// if the edges are taken from the first reading instead of the reading of now, if `as_before`
    /// does not compare the edges, or if it does not compare the place of the buttons.
    #[test]
    fn title_bar_put_back_follows_rule_r() {
        for from_right in [false, true] {
            let read = reading(SYSTEM_BAR, from_right);
            let mut plan = ButtonsOnRow::new(ROW, TOLERANCE);
            let (_, before) = written(plan.first(&read));

            // Nothing moved by the write: the reading of now is the first one.
            let put = plan.put_back(&read);
            assert_eq!(put.container_pt, SYSTEM_BAR);
            let back = after(&read, &put);
            assert_eq!(
                back.buttons_pt, read.buttons_pt,
                "{from_right}: not the place read"
            );
            assert!(
                plan.as_before(&back),
                "{from_right}: the place read first not as before"
            );
            // `system_buttons_relaid_by_appkit_says_so`: AppKit moved a button during the putting
            // back, the edges of the container untouched: not as before.
            let mut relaid = back;
            relaid.buttons_pt[MINIMIZE][0] += 2.0 * TOLERANCE;
            assert!(
                !plan.as_before(&relaid),
                "{from_right}: a button moved by AppKit said as before"
            );

            // AppKit laid the bar out meanwhile, wider, lower and further right.
            let resized = [3.0, 2.0, 1000.0, 46.0];
            let now = TitleBarReading {
                container_pt: resized,
                container_in_frame_pt: resized,
                buttons_pt: system_buttons(resized, from_right),
                ..read
            };
            let put = plan.put_back(&now);
            assert_eq!(
                put.container_pt,
                [3.0, 2.0, 1000.0, SYSTEM_BAR[3]],
                "{from_right}: the edges of now"
            );
            let wanted = system_buttons([3.0, 2.0, 1000.0, SYSTEM_BAR[3]], from_right);
            for (origin, button) in put.origins_pt.iter().zip(wanted) {
                assert_eq!(
                    *origin,
                    [button[0], button[1]],
                    "{from_right}: a button off its place"
                );
            }
            let back = after(&now, &put);
            assert!(
                !plan.as_before(&back),
                "{from_right}: a container whose edges moved said as before"
            );

            // The putting back of the place kept, on the resized bar, written at the edges of now.
            let mut back_plan = PlaceBack::new(TOLERANCE);
            assert!(back_plan.judge_alone());
            let (write, _) = written(back_plan.first(&now, Some(&before)));
            assert_eq!(write.container_pt, [3.0, 2.0, 1000.0, SYSTEM_BAR[3]]);
            for (origin, button) in write.origins_pt.iter().zip(wanted) {
                assert_eq!(
                    *origin,
                    [button[0], button[1]],
                    "{from_right}: a button put back off"
                );
            }
            assert!(back_plan.holds(&after(&now, &write)));
        }
        let read = reading(SYSTEM_BAR, false);
        assert_eq!(
            PlaceBack::new(TOLERANCE).first(&read, None),
            TitleBarDecision::Refused
        );
    }

    /// Every bound of a row is judged alone, value by value and by its bottom, and the tolerance
    /// with it; a putting back judges its tolerance alone. Red if one bound is not refused.
    #[test]
    fn row_judged_alone() {
        assert!(ButtonsOnRow::new(ROW, TOLERANCE).judge_alone());
        let refused = [
            (
                SystemButtonsRow {
                    top_pt: f64::NAN,
                    ..ROW
                },
                TOLERANCE,
            ),
            (
                SystemButtonsRow {
                    left_pt: f64::INFINITY,
                    ..ROW
                },
                TOLERANCE,
            ),
            (
                SystemButtonsRow {
                    top_pt: -1.0,
                    ..ROW
                },
                TOLERANCE,
            ),
            (
                SystemButtonsRow {
                    left_pt: -1.0,
                    ..ROW
                },
                TOLERANCE,
            ),
            (
                SystemButtonsRow {
                    height_pt: 0.0,
                    ..ROW
                },
                TOLERANCE,
            ),
            // Each value finite, their sum not: the container would grow to an infinite height.
            (
                SystemButtonsRow {
                    top_pt: f64::MAX,
                    height_pt: f64::MAX,
                    ..ROW
                },
                TOLERANCE,
            ),
            (ROW, 0.0),
            (ROW, -0.5),
            (ROW, f64::NAN),
        ];
        assert!(HeadOnRow::new(ROW, TOLERANCE).judge_alone());
        for (row, tolerance) in refused {
            assert!(
                !ButtonsOnRow::new(row, tolerance).judge_alone(),
                "{row:?}, tolerance {tolerance}"
            );
            assert!(
                !HeadOnRow::new(row, tolerance).judge_alone(),
                "the head: {row:?}, tolerance {tolerance}"
            );
        }
        assert!(PlaceBack::new(TOLERANCE).judge_alone());
        for tolerance in [0.0, -0.5, f64::NAN, f64::INFINITY] {
            assert!(
                !PlaceBack::new(tolerance).judge_alone(),
                "tolerance {tolerance}"
            );
        }
    }

    /// Every value of a writing.
    fn values(write: &TitleBarWriting) -> impl Iterator<Item = f64> + '_ {
        write
            .container_pt
            .iter()
            .chain(write.origins_pt.iter().flatten())
            .copied()
    }

    /// A NaN, an infinity, a zero or a large value in each field read, one at a time: no machine
    /// panics, and no first step gives a value to write that is not finite (nor a place kept); a
    /// reading of finite values of a window's size gives a putting back all finite. Red if the
    /// check of the values to write is taken out (a NaN read becomes a NaN written).
    #[test]
    fn plans_total_on_any_value() {
        let odd = [
            f64::NAN,
            f64::INFINITY,
            f64::NEG_INFINITY,
            0.0,
            -0.0,
            f64::MAX,
        ];
        let base = reading(SYSTEM_BAR, false);
        let fields = 2 + 4 + 4 + 4 * BUTTONS;
        for field in 0..fields {
            for value in odd {
                let mut read = base;
                let slot = match field {
                    0..2 => &mut read.window_pt[field],
                    2..6 => &mut read.container_pt[field - 2],
                    6..10 => &mut read.container_in_frame_pt[field - 6],
                    _ => &mut read.buttons_pt[(field - 10) / 4][(field - 10) % 4],
                };
                *slot = value;
                let mut on_row = ButtonsOnRow::new(ROW, TOLERANCE);
                let mut back = PlaceBack::new(TOLERANCE);
                let kept = read_place(&Rect::of(SYSTEM_BAR), &base.buttons_pt.map(Rect::of), false);
                for decision in [on_row.first(&read), back.first(&read, Some(&kept))] {
                    if let TitleBarDecision::Write { write, before } = decision {
                        assert!(
                            values(&write).all(f64::is_finite) && place_finite(&before),
                            "field {field} at {value}: {write:?}, {before:?}"
                        );
                    }
                }
                let _ = (on_row.holds(&read), on_row.as_before(&read));
                let _ = (back.holds(&read), back.as_before(&read));
                let put = [on_row.put_back(&read), back.put_back(&read)];
                if value.is_finite() && value.abs() < WINDOW[0] {
                    assert!(
                        put.iter().all(|put| values(put).all(f64::is_finite)),
                        "field {field} at {value}: {put:?}"
                    );
                }
            }
        }

        // The head: every field read, one at a time; a size of a button of the head not finite
        // counts as zero, and the head is still written, finite.
        let base = head_reading(false);
        let fields = 2 + 4 * BUTTONS + 4 * BUTTONS;
        for field in 0..fields {
            for value in odd {
                let mut read = base;
                let slot = match field {
                    0..2 => &mut read.window_pt[field],
                    2..14 => &mut read.system_buttons_pt[(field - 2) / 4][(field - 2) % 4],
                    _ => &mut read.buttons_pt[(field - 14) / 4][(field - 14) % 4],
                };
                *slot = value;
                let mut plan = HeadOnRow::new(ROW, TOLERANCE);
                let decision = plan.first(&read);
                if let HeadDecision::Write(write) = decision {
                    assert!(
                        write
                            .origins_pt
                            .iter()
                            .flatten()
                            .flatten()
                            .all(|v| v.is_finite()),
                        "head, field {field} at {value}: {write:?}"
                    );
                }
                let size_of_a_button = field >= 14 && (field - 14) % 4 >= 2;
                if size_of_a_button && !value.is_finite() {
                    assert!(
                        matches!(decision, HeadDecision::Write(_)),
                        "head, field {field} at {value}: {decision:?}"
                    );
                }
                let _ = plan.holds(&HeadReadBack {
                    buttons_pt: read.buttons_pt,
                    covered: [false; BUTTONS],
                });
            }
        }

        // Finite reads whose sum is not: the largest window, a button of the head of the largest
        // negative width, from the right; refused, nothing to write.
        let mut read = head_reading(true);
        read.window_pt[0] = f64::MAX;
        read.buttons_pt[CLOSE][2] = -f64::MAX;
        assert_eq!(
            HeadOnRow::new(ROW, TOLERANCE).first(&read),
            HeadDecision::Refused
        );
    }

    /// The width and the height of the window of the head, in points.
    const HEAD_WINDOW: [f64; 2] = [1512.0, 982.0];

    /// The width of the parent of the window's own buttons, in the detached bar.
    const PARENT_WIDTH: f64 = 1512.0;

    /// A detached bar shown, taking the mouse.
    const SHOWN: DetachedBarValues = DetachedBarValues {
        hidden: false,
        ignores_mouse: false,
    };

    /// The window's own buttons in their parent, from the right if `from_right`.
    fn head_system_buttons(from_right: bool) -> [RectPt; BUTTONS] {
        SYSTEM_ACROSS.map(|across| {
            [
                if from_right {
                    PARENT_WIDTH - across - BUTTON[0]
                } else {
                    across
                },
                SYSTEM_TOP,
                BUTTON[0],
                BUTTON[1],
            ]
        })
    }

    /// The first reading of a head: its buttons just made, in no view, at the origin; minimize
    /// enabled by the factory; the bar found shown, no bar held.
    fn head_reading(from_right: bool) -> HeadReading {
        HeadReading {
            window_pt: HEAD_WINDOW,
            system_buttons_pt: head_system_buttons(from_right),
            buttons_pt: [[0.0, 0.0, BUTTON[0], BUTTON[1]]; BUTTONS],
            made: true,
            minimise_enabled: true,
            covered: [false; BUTTONS],
            bar: DetachedBarReading::Guarded(SHOWN),
            held_bar: HeldBarReading::None,
        }
    }

    fn head_written(decision: HeadDecision) -> HeadWriting {
        match decision {
            HeadDecision::Write(write) => write,
            other => panic!("{other:?} where Write was due"),
        }
    }

    /// The reading of a head after `write`: every origin written, the buttons held, the bar found
    /// as `bar`, held as `held_bar`.
    fn head_after(
        read: &HeadReading,
        write: &HeadWriting,
        bar: DetachedBarReading,
        held_bar: HeldBarReading,
    ) -> HeadReading {
        let mut buttons_pt = read.buttons_pt;
        for (button, origin) in buttons_pt.iter_mut().zip(write.origins_pt) {
            if let Some([left, top]) = origin {
                button[0] = left;
                button[1] = top;
            }
        }
        HeadReading {
            buttons_pt,
            made: false,
            minimise_enabled: false,
            bar,
            held_bar,
            ..*read
        }
    }

    /// `head_plan_in_order`: the steps of the head in their order. Buttons just made: centred in
    /// the row, the first at the margin from the side the window's own buttons start from, the
    /// others at their gaps, on both sides; minimize greyed, the bar hidden and its values kept;
    /// the read back holds at the targets, not off them nor covered. A gap of zero: no gap of the
    /// system. A row lower than a button of the window: refused. The same bar held, hidden: kept,
    /// nothing written. A bar replaced in part: the part shared keeps the value the head kept, only
    /// the part not shared is given back. A held button covered is put above again, one not
    /// covered is not. Red if the side is inverted, a gap of zero accepted, a low row accepted,
    /// the same bar hidden again, the part shared taken from the reading or given back, or a
    /// button not covered put above.
    #[test]
    fn head_plan_in_order() {
        let centre = ROW.top_pt + ROW.height_pt * HALF;
        for from_right in [false, true] {
            let read = head_reading(from_right);
            let mut plan = HeadOnRow::new(ROW, TOLERANCE);
            assert!(plan.judge_alone());
            let write = head_written(plan.first(&read));
            for (index, origin) in write.origins_pt.iter().enumerate() {
                let Some([left, top]) = origin else {
                    panic!("{from_right}: button {index} not written");
                };
                assert_near(top + BUTTON[1] * HALF, centre, "centred");
                let across = if from_right {
                    HEAD_WINDOW[0] - (left + BUTTON[0])
                } else {
                    *left
                };
                assert_near(
                    across,
                    ROW.left_pt + SYSTEM_ACROSS[index] - SYSTEM_ACROSS[CLOSE],
                    "the margin and the gaps of the system",
                );
            }
            assert_eq!(write.raise, [false; BUTTONS], "buttons just made raised");
            assert!(write.grey_minimise && write.hide_bar);
            assert_eq!(write.keep_bar, Some(SHOWN));
            assert_eq!(write.give_back_held, [false; 2]);
            let held = head_after(&read, &write, read.bar, read.held_bar);
            let mut back = HeadReadBack {
                buttons_pt: held.buttons_pt,
                covered: [false; BUTTONS],
            };
            assert!(plan.holds(&back), "{from_right}: the targets read back");
            back.covered[ZOOM] = true;
            assert!(!plan.holds(&back), "{from_right}: a button covered held");
            back.covered[ZOOM] = false;
            back.buttons_pt[MINIMIZE][1] += 2.0 * TOLERANCE;
            assert!(!plan.holds(&back), "{from_right}: a button off held");
        }

        // Minimize at close's place: no gap of the system.
        let mut no_gap = head_reading(false);
        no_gap.system_buttons_pt[MINIMIZE] = no_gap.system_buttons_pt[CLOSE];
        assert_eq!(
            HeadOnRow::new(ROW, TOLERANCE).first(&no_gap),
            HeadDecision::NoSystemGap
        );

        // A row lower than one of the window's own buttons: refused; as high as it: not.
        let mut taller = head_reading(false);
        taller.system_buttons_pt[ZOOM][3] = BUTTON[1] + 2.0;
        let short = SystemButtonsRow {
            height_pt: BUTTON[1] + 1.0,
            ..ROW
        };
        assert_eq!(
            HeadOnRow::new(short, TOLERANCE).first(&taller),
            HeadDecision::Refused
        );
        let enough = SystemButtonsRow {
            height_pt: BUTTON[1] + 2.0,
            ..ROW
        };
        assert_ne!(
            HeadOnRow::new(enough, TOLERANCE).first(&taller),
            HeadDecision::Refused
        );

        // Minimize greyed by the factory: not greyed again.
        let mut grey = head_reading(false);
        grey.minimise_enabled = false;
        assert!(!head_written(HeadOnRow::new(ROW, TOLERANCE).first(&grey)).grey_minimise);

        // A second call: the buttons held at their targets, the same bar held, hidden.
        let read = head_reading(false);
        let write = head_written(HeadOnRow::new(ROW, TOLERANCE).first(&read));
        let same = HeldBarReading::Held {
            same_window: true,
            same_content: true,
            kept: SHOWN,
        };
        let hidden = DetachedBarReading::Guarded(DetachedBarValues::HIDDEN);
        let second = head_after(&read, &write, hidden, same);
        assert_eq!(
            HeadOnRow::new(ROW, TOLERANCE).first(&second),
            HeadDecision::Keep
        );
        // The same bar shown again by AppKit: hidden again, the values kept by the head kept.
        let shown_again = HeadReading {
            bar: DetachedBarReading::Guarded(SHOWN),
            ..second
        };
        let again = head_written(HeadOnRow::new(ROW, TOLERANCE).first(&shown_again));
        assert!(again.hide_bar);
        assert_eq!((again.keep_bar, again.give_back_held), (None, [false; 2]));

        // A bar replaced in part: the window kept, a new content view hidden by AppKit; then the
        // content view kept, in a new window that ignores the mouse.
        let replaced = [
            (
                (true, false),
                DetachedBarValues::HIDDEN,
                DetachedBarValues {
                    hidden: true,
                    ignores_mouse: false,
                },
                [true, false],
            ),
            (
                (false, true),
                DetachedBarValues::HIDDEN,
                DetachedBarValues {
                    hidden: false,
                    ignores_mouse: true,
                },
                [false, true],
            ),
            ((false, false), SHOWN, SHOWN, [true, true]),
        ];
        for ((same_window, same_content), read_values, before, given_back) in replaced {
            let held_bar = HeldBarReading::Held {
                same_window,
                same_content,
                kept: SHOWN,
            };
            let reading = head_after(
                &read,
                &write,
                DetachedBarReading::Guarded(read_values),
                held_bar,
            );
            let write = head_written(HeadOnRow::new(ROW, TOLERANCE).first(&reading));
            assert!(write.hide_bar, "{held_bar:?}");
            assert_eq!(
                write.keep_bar,
                Some(before),
                "{held_bar:?}: the values kept"
            );
            assert_eq!(write.give_back_held, given_back, "{held_bar:?}: given back");
        }

        // A held button covered is put above again; the others are not; nothing else written.
        let mut covered = second;
        covered.covered[MINIMIZE] = true;
        let write = head_written(HeadOnRow::new(ROW, TOLERANCE).first(&covered));
        assert_eq!(write.raise, [false, true, false]);
        assert_eq!(write.origins_pt, [None; BUTTONS]);
        assert!(!write.hide_bar && !write.grey_minimise);

        // No bar found: nothing written on a bar, nothing given back, whatever the head holds;
        // with a bar held, the boundary reads it as sharing no part with the bar found (none).
        let held_alone = HeldBarReading::Held {
            same_window: false,
            same_content: false,
            kept: SHOWN,
        };
        for bar in [DetachedBarReading::NotFound, DetachedBarReading::InWindow] {
            for held_bar in [second.held_bar, held_alone, HeldBarReading::None] {
                let reading = HeadReading {
                    bar,
                    held_bar,
                    ..second
                };
                assert_eq!(
                    HeadOnRow::new(ROW, TOLERANCE).first(&reading),
                    HeadDecision::Keep,
                    "{bar:?}, {held_bar:?}"
                );
            }
        }
    }

    /// `same_bar_only_with_both_parts`: the bar the head holds is the bar found only if its window
    /// and its content view are both the ones found; a bar found hidden is then kept as it is,
    /// and otherwise hidden and kept anew. Red if the content view, or the window, is not compared.
    #[test]
    fn same_bar_only_with_both_parts() {
        let read = head_reading(false);
        let write = head_written(HeadOnRow::new(ROW, TOLERANCE).first(&read));
        let hidden = DetachedBarReading::Guarded(DetachedBarValues::HIDDEN);
        for (same_window, same_content) in
            [(true, true), (true, false), (false, true), (false, false)]
        {
            let held_bar = HeldBarReading::Held {
                same_window,
                same_content,
                kept: SHOWN,
            };
            let decision =
                HeadOnRow::new(ROW, TOLERANCE).first(&head_after(&read, &write, hidden, held_bar));
            if same_window && same_content {
                assert_eq!(decision, HeadDecision::Keep);
            } else {
                let write = head_written(decision);
                assert!(write.hide_bar && write.keep_bar.is_some(), "{held_bar:?}");
            }
        }
    }

    /// The rectangle of three buttons, the lowest bottom the third's and the rightmost right the
    /// second's. Red if a bound is taken from the first button instead of across the three.
    #[test]
    fn button_group_of_three() {
        let buttons = [
            [10.0, 8.0, 14.0, 16.0],
            [40.0, 6.0, 14.0, 16.0],
            [25.0, 9.0, 14.0, 20.0],
        ];
        assert_eq!(button_group(&buttons), [10.0, 6.0, 44.0, 23.0]);
    }
}
