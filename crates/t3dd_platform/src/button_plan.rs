//! The place of the three buttons of the system in a row of the header, out of full screen
//! (`docs/design/presentation.md` 15.3, 15.13 and 16.16 (a)).
//!
//! The boundary with the system reads, writes and reads back; it computes nothing. Everything
//! decided about the place of the buttons is decided here, by small pure machines the caller hands
//! to the boundary through a copy of their fields: [`ButtonsOnRow`] places the buttons in a row,
//! [`PlaceBack`] puts a place kept back. Each takes what the boundary read and gives what it must
//! write, step by step, during one call of the boundary. They read nothing, write nothing, allocate
//! nothing and never panic, on any value; they are the same on every target, so their tests run
//! everywhere. [`button_group`] gives the rectangle of the three buttons.
//!
//! A rectangle is `[left, top, width, height]`, in points from the window's top-left corner, `top`
//! going down.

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

/// A tolerance finite and above zero.
fn tolerance_holds(tolerance_pt: f64) -> bool {
    tolerance_pt.is_finite() && tolerance_pt > 0.0
}

/// Whether two rectangles are the same, to the tolerance.
fn same_rect(a: &Rect, b: &Rect, tolerance: f64) -> bool {
    near(a.left, b.left, tolerance)
        && near(a.top, b.top, tolerance)
        && near(a.width, b.width, tolerance)
        && near(a.height, b.height, tolerance)
}

/// Whether the container's left, top and width are those of `edges`, to the tolerance.
fn same_edges(bar: &Rect, edges: &Rect, tolerance: f64) -> bool {
    near(bar.left, edges.left, tolerance)
        && near(bar.top, edges.top, tolerance)
        && near(bar.width, edges.width, tolerance)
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

/// The target of `row`: the container grown to the row if it is lower (its top the window's), but
/// never past the window's height; each button centred in the row, the first at the margin, the
/// others at the gaps read. The window never refuses a row: a button whose place falls outside the
/// window is cut by it, as the header is.
fn target_place(
    bar: &Rect,
    buttons: &[Rect; BUTTONS],
    row: &SystemButtonsRow,
    [window_width, window_height]: [f64; PAIR_PARTS],
) -> PlaceKept {
    let read = read_place(bar, buttons, starts_from_right(buttons));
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
        let row = &self.row;
        [row.top_pt, row.height_pt, row.left_pt]
            .iter()
            .all(|value| value.is_finite() && *value >= 0.0)
            && row.height_pt > 0.0
            && (row.top_pt + row.height_pt).is_finite()
            && tolerance_holds(self.moving.tolerance_pt)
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
        if buttons
            .iter()
            .any(|button| self.row.height_pt < button.height)
        {
            return TitleBarDecision::Refused;
        }
        let before = read_place(&bar, &buttons, starts_from_right(&buttons));
        let target = target_place(&bar, &buttons, &self.row, read.window_pt);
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
        tolerance_holds(self.moving.tolerance_pt)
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
    /// in a container whose edges moved, they are not. A putting back of a place kept follows the
    /// same rule. Red if the edges are taken from the first reading instead of the reading of now,
    /// or if `as_before` does not compare the edges.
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
        for (row, tolerance) in refused {
            assert!(
                !ButtonsOnRow::new(row, tolerance).judge_alone(),
                "{row:?}, tolerance {tolerance}"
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
