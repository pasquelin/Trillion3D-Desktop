//! The readings, writings and plans of the three buttons of the system in the header of a window
//! (`docs/specs/P2-fenetre-carte-graphique-et-affichage/011-affichage-a-l-ecran-et-latence/011-presentation-sommaire-et-validation.md` 15.3, 16.16, 16.17 and amendment 31; `docs/specs/P2-fenetre-carte-graphique-et-affichage/010-carte-graphique/001-gpu-sommaire-et-validation.md` amendment
//! 53): written
//! once, for the boundary that reads and writes them (`t3dd_metal_bridge`, F35 and F36) and for
//! the platform whose pure machines decide (`t3dd_platform`). Data and three traits, nothing
//! else: no state, no `unsafe`, no call to the system; it uses `t3dd_math` alone.
//!
//! The boundary reads what is here and writes only what a plan gives back, step by step, during
//! one call: a [`TitleBarPlan`] for the buttons on a row (F35), a [`HeadPlan`] for the head held
//! in full screen (F36), a [`GiveBackPlan`] for its giving back. Rectangles are [`Rect`], in
//! points from the window's top-left corner, `top` going down, unless said otherwise.

use t3dd_math::{PAIR_PARTS, Rect};

/// Fixed (structure): the standard buttons of a window, in this order: close, minimize, zoom.
pub const BUTTONS: usize = 3;

/// Fixed (structure): the rank of close among the three buttons.
pub const CLOSE: usize = 0;

/// Fixed (structure): the rank of minimize among the three buttons.
pub const MINIMIZE: usize = 1;

/// Fixed (structure): the rank of zoom (the green button) among the three buttons.
pub const ZOOM: usize = 2;

/// What the boundary read of a title bar; nothing in it is decided.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct TitleBarReading {
    /// The width and the height of the window.
    pub window_pt: [f64; PAIR_PARTS],
    /// The frame of the container of the title bar, brought to the window.
    pub container_pt: Rect,
    /// The frame of the container as it is in its parent (the frame of the window).
    pub container_in_frame_pt: Rect,
    /// The frames of close, minimize and zoom, brought to the window.
    pub buttons_pt: [Rect; BUTTONS],
}

/// What the boundary writes: the frame of the container, then the origin (left, top) of each
/// button; the size of a button is never written.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct TitleBarWriting {
    /// The frame of the container.
    pub container_pt: Rect,
    /// The origin of close, minimize and zoom: left, top.
    pub origins_pt: [[f64; PAIR_PARTS]; BUTTONS],
}

impl TitleBarWriting {
    /// Whether every value of it is finite: the frame of the container and the origins.
    #[must_use]
    pub fn is_finite(&self) -> bool {
        self.container_pt
            .parts()
            .into_iter()
            .chain(self.origins_pt.into_iter().flatten())
            .all(f64::is_finite)
    }
}

/// A place of the buttons, as read before a call wrote: the height of the container, the side the
/// buttons start from, and each button's offsets from the container's top and from its starting
/// side. The boundary keeps it with the container, without reading it, and hands it back to the
/// plan of a putting back.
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

impl PlaceKept {
    /// Whether every length of it is finite: its height and its offsets (its side is a flag).
    #[must_use]
    pub fn is_finite(&self) -> bool {
        self.height_pt.is_finite()
            && self
                .offsets_pt
                .iter()
                .flatten()
                .all(|value| value.is_finite())
    }
}

/// What a plan decides on the first reading of a call of F35.
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum TitleBarDecision {
    /// The row cannot hold the buttons (lower than one of them), or no place was given back:
    /// refused (`gpu.surface.button_row_invalid`), nothing written.
    Refused,
    /// The title bar is not of the form expected: nothing written.
    OtherForm,
    /// Already at the target, to the tolerance: nothing written.
    Keep,
    /// Write `write`; `before` is the place read, kept with the container if the write holds.
    Write {
        /// What to write.
        write: TitleBarWriting,
        /// The place read before the write.
        before: PlaceKept,
    },
}

/// The plan of the caller for the buttons on a row (F35), driven by the boundary during one call,
/// on the main thread: the boundary passes what it read, and writes only what a step gives back.
/// It is expected pure and total; whatever it gives or does, the boundary never leaves the buttons
/// half placed.
pub trait TitleBarPlan {
    /// Before anything is read: whether the row and the tolerance hold, judged alone.
    fn judge_alone(&mut self) -> bool;
    /// The first reading; `kept`: the place given back, for a putting back only.
    fn first(&mut self, read: &TitleBarReading, kept: Option<&PlaceKept>) -> TitleBarDecision;
    /// Whether the write, read back, holds.
    fn holds(&mut self, back: &TitleBarReading) -> bool;
    /// Rule R: the place read before, into the container as it is `now`.
    fn put_back(&mut self, now: &TitleBarReading) -> TitleBarWriting;
    /// Whether the putting back, read back, leaves the buttons as they were before the call.
    fn as_before(&mut self, back: &TitleBarReading) -> bool;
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

/// The detached title bar, as the boundary found it (`docs/specs/P2-fenetre-carte-graphique-et-affichage/011-affichage-a-l-ecran-et-latence/011-presentation-sommaire-et-validation.md` 16.3 (a)).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum DetachedBarReading {
    /// Our window in full screen, the window of our close button not ours, its content view
    /// holding close: a bar to hide, its two values as read.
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
    /// The head holds a bar (alive or not).
    Held {
        /// Its window is the window of the bar found.
        same_window: bool,
        /// Its content view is the content view of the bar found.
        same_content: bool,
        /// Its values from before the head hid it.
        kept: DetachedBarValues,
    },
}

/// What the boundary read of the head of a window in full screen, before any write; nothing in it
/// is decided. The frames are in points from the window's top-left corner, except those of the
/// window's own buttons.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct HeadReading {
    /// The width and the height of the window.
    pub window_pt: [f64; PAIR_PARTS],
    /// The frames of the window's own close, minimize and zoom, in their common parent, as the
    /// system gives them (the top is the origin's height in that parent): what counts of them is
    /// their gaps along the row and their heights.
    pub system_buttons_pt: [Rect; BUTTONS],
    /// The frames of the buttons of the head: those it holds, or those the boundary just made,
    /// in no view yet.
    pub buttons_pt: [Rect; BUTTONS],
    /// The buttons were just made by the boundary, for this call.
    pub made: bool,
    /// Minimize is enabled: read on buttons just made; for the buttons a head holds, greyed by the
    /// call that made them, not read, `false`.
    pub minimise_enabled: bool,
    /// A button the head holds is not hit at the centre of its frame read: a view lies above it
    /// (always `false` for buttons just made, in no view).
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
    /// Each button the head holds to put above the other views again (no effect on buttons just
    /// made: they are put above when they are put into the view).
    pub raise: [bool; BUTTONS],
    /// Grey minimize.
    pub grey_minimise: bool,
    /// Hide the bar found (no effect where the guard found none).
    pub hide_bar: bool,
    /// The values from before the head keeps for the bar found, once the call holds; `None`: the
    /// head keeps the bar it holds.
    pub keep_bar: Option<DetachedBarValues>,
    /// The parts of the bar held to give back their values, once the call holds: its content
    /// view, then its window.
    pub give_back_held: [bool; BAR_PARTS],
}

impl HeadWriting {
    /// Whether every origin it gives is finite (its other values are flags).
    #[must_use]
    pub fn is_finite(&self) -> bool {
        self.origins_pt
            .into_iter()
            .flatten()
            .flatten()
            .all(f64::is_finite)
    }
}

/// Fixed (format): the parts of a bar of the title, its content view and its window (the ranks
/// [`CONTENT_PART`] and [`WINDOW_PART`]).
pub const BAR_PARTS: usize = 2;

/// Fixed (format): the rank of the content view among the two parts of a bar in
/// [`HeadWriting::give_back_held`].
pub const CONTENT_PART: usize = 0;

/// Fixed (format): the rank of the window among the two parts of a bar in
/// [`HeadWriting::give_back_held`].
pub const WINDOW_PART: usize = 1;

/// What a plan decides on the first reading of a call of F36.
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum HeadDecision {
    /// The row cannot hold the buttons (lower than one of the window's own), or a value to write
    /// would not be finite: refused (`gpu.surface.button_row_invalid`), nothing written.
    Refused,
    /// The gap the system puts between the window's own buttons is not read, or is not
    /// positive: not held, nothing written.
    NoSystemGap,
    /// Nothing to write: the buttons at their targets, the bar as it must be. Refused on buttons
    /// just made, which are in no view.
    Keep,
    /// Write this.
    Write(HeadWriting),
}

/// What the boundary read back once it wrote: the frames of the head's buttons, and whether each
/// is not hit at the centre of its frame read back.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct HeadReadBack {
    /// The frames of the buttons of the head, read back.
    pub buttons_pt: [Rect; BUTTONS],
    /// A button not hit at the centre of its frame read back.
    pub covered: [bool; BUTTONS],
}

/// The plan of the caller for the head (F36), driven by the boundary during one call, on the main
/// thread: the boundary passes what it read, and writes only what a step gives back. It is
/// expected pure and total; whatever it gives or does, a call that does not hold leaves nothing
/// written.
pub trait HeadPlan {
    /// Before anything is read: whether the row and the tolerance hold, judged alone.
    fn judge_alone(&mut self) -> bool;
    /// The first reading.
    fn first(&mut self, read: &HeadReading) -> HeadDecision;
    /// Whether the write, read back, holds.
    fn holds(&mut self, back: &HeadReadBack) -> bool;
}

/// The window of the bar a head holds, as read at its giving back.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct BarWindowReading {
    /// The window still exists (the head's reference still gives it).
    pub exists: bool,
    /// It is our window (compared by address).
    pub ours: bool,
    /// It is on the screen.
    pub on_screen: bool,
}

/// Where the content view of the bar a head holds is now.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ContentPlace {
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

/// What the boundary read at the giving back of a head, before any write; nothing in it is
/// decided.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct GiveBackReading {
    /// Our window (the one of the head's close button) still exists.
    pub our_window: bool,
    /// Our window carries the style of the full screen.
    pub full_screen: bool,
    /// The window of the bar the head holds.
    pub bar_window: BarWindowReading,
    /// Where the content view of that bar is now (told back for the counts; it does not change
    /// the choice).
    pub content_in: ContentPlace,
}

/// What the plan of the caller orders at the giving back: the one write it may add. The values of
/// the bar are always given back, and the buttons always removed.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct GiveBackOrder {
    /// Take the window of the bar the head holds off the screen, before anything else is written.
    pub put_away_bar_window: bool,
}

/// The plan of the caller for the giving back of a head, driven by the boundary during one call,
/// on the main thread: one step, from what is read to the order (`docs/specs/P2-fenetre-carte-graphique-et-affichage/011-affichage-a-l-ecran-et-latence/011-presentation-sommaire-et-validation.md` 16.17 (d)).
pub trait GiveBackPlan {
    /// The order, on what the giving back read.
    fn order(&mut self, read: &GiveBackReading) -> GiveBackOrder;
}
