//! A tab split in panes: one; two side by side; two one over the other; three (a large one at the
//! start, two one over the other at the end); four (two by two). The layouts of the views of the
//! scene of the web editor, which the panes of the calibrator take (docs/specs/P2-fenetre-carte-graphique-et-affichage/011-affichage-a-l-ecran-et-latence/001-mires-sommaire-et-validation.md,
//! `009-editeur` A1, A1.2 C; `009-editeur`). The panes and the gutters between
//! them tile the room of the tab exactly, at every size: no pixel left, none shared. A handle in
//! each gutter ([`Sash`]) moves its boundary, never leaving a pane narrower than its least side
//! (`controls.look.pane_least`); the split keeps each boundary as a share of its room, so that a
//! tab resized keeps its proportions. What a pane shows is the caller's: the split gives where
//! each lies, in the order of reading (top left, top right, bottom left, bottom right), and draws
//! only its gutters.
//!
//! A « pane » here is a part of a tab of a document, inside the window, with no window of its
//! own: not one of the windows of the system the editor opens for its settings, its dialogs or a
//! panel taken out (the editor's `panes.rs`).

use super::{Cursor, Event, Intent, Look, Rect, Sash, SashAxis, SashSpec};
use crate::canvas::Canvas;
use crate::numbers::TWICE;
use crate::theme;

/// Fixed (structure): the most panes a tab splits into: two by two. Not a setting: the layouts are
/// those a person chooses among, one, two or four panes; a view past them opens in its own window.
pub const MOST_PANES: usize = 4;

/// Fixed (structure): the most pieces of gutter a layout draws: the gutter down between the two
/// columns, and the two pieces across, one in each column, of the layout of four (the crossing
/// is the gutter down's).
const GUTTER_PIECES: usize = 3;

/// Fixed (structure): the boundaries a split moves: between its columns, between its rows.
const EDGES: usize = SplitEdge::ALL.len();

/// Fixed (structure): the panes of a layout of two, side by side or one over the other.
const PAIR: usize = 2;

/// Fixed (structure): the panes of the layout of three.
const TRIO: usize = 3;

/// Fixed (structure): the layouts a tab splits by: one, two side by side, two one over the
/// other, three, four.
const LAYOUTS: usize = 5;

/// How a tab is split.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum PaneLayout {
    /// One pane, the whole tab.
    #[default]
    Single,
    /// Two panes side by side.
    SideBySide,
    /// Two panes, one over the other.
    Stacked,
    /// Three panes: a large one at the start, two one over the other at the end.
    Three,
    /// Four panes, two by two.
    Four,
}

impl PaneLayout {
    /// Every layout, in the order a list offers them.
    pub const ALL: [Self; LAYOUTS] = [
        Self::Single,
        Self::SideBySide,
        Self::Stacked,
        Self::Three,
        Self::Four,
    ];

    /// The panes it holds.
    pub const fn panes(self) -> usize {
        match self {
            Self::Single => 1,
            Self::SideBySide | Self::Stacked => PAIR,
            Self::Three => TRIO,
            Self::Four => MOST_PANES,
        }
    }

    /// The layout that holds `count` panes, side by side when two: the one a tab passes to when a
    /// pane is opened in it or closed. None for no pane, or more than [`MOST_PANES`].
    pub const fn holding(count: usize) -> Option<Self> {
        match count {
            1 => Some(Self::Single),
            PAIR => Some(Self::SideBySide),
            TRIO => Some(Self::Three),
            MOST_PANES => Some(Self::Four),
            _ => None,
        }
    }

    /// Whether it has a boundary at `edge`.
    const fn has(self, edge: SplitEdge) -> bool {
        match edge {
            SplitEdge::Across => matches!(self, Self::SideBySide | Self::Three | Self::Four),
            SplitEdge::Down => matches!(self, Self::Stacked | Self::Three | Self::Four),
        }
    }
}

/// A boundary of a split.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum SplitEdge {
    /// The boundary between its columns, which moves left and right.
    #[default]
    Across,
    /// The boundary between its rows, which moves up and down.
    Down,
}

// Both boundaries in the order of their places (`ALL`), each at its place among the shares and
// the handles of a split (`rank`).
t3dd_base::define_choice_table!(pub(crate) SplitEdge { Across, Down });

impl SplitEdge {
    /// The direction its handle moves in.
    const fn axis(self) -> SashAxis {
        match self {
            Self::Across => SashAxis::Columns,
            Self::Down => SashAxis::Rows,
        }
    }

    /// The start and the length of `rect` along the direction it moves in.
    const fn along(self, rect: Rect) -> (i64, i64) {
        match self {
            Self::Across => (rect.x, rect.w),
            Self::Down => (rect.y, rect.h),
        }
    }
}

/// What the person did to a split, for the caller to make a command of.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum SplitIntent {
    /// Nothing to do.
    None,
    /// A boundary moves: its new share of its room, already shown by the split.
    Changed(SplitEdge, f64),
    /// A boundary is let go after a move, or stepped: its share, final. A release, or a loss
    /// of the focus, with no move since the press gives [`SplitIntent::None`].
    Committed(SplitEdge, f64),
}

/// Where the panes of a split and its gutters lie, at one rectangle.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct PanesLaid {
    /// The panes, in the order of reading; the first [`PanesLaid::count`] are laid.
    panes: [Rect; MOST_PANES],
    /// The panes laid.
    count: usize,
    /// The pieces of gutter, each with the boundary it is.
    gutters: [(SplitEdge, Rect); GUTTER_PIECES],
    /// The pieces of gutter laid.
    gutter_count: usize,
}

impl PanesLaid {
    /// The panes, in the order of reading: top left, top right, bottom left, bottom right; for
    /// three, the large one, then the one at the top of the end, then the one under it.
    pub fn panes(&self) -> &[Rect] {
        &self.panes[..self.count]
    }

    /// The pieces of gutter between the panes, each with the boundary it is.
    pub fn gutters(&self) -> &[(SplitEdge, Rect)] {
        &self.gutters[..self.gutter_count]
    }

    /// The piece of gutter of `edge` under `point`.
    fn gutter_at(&self, edge: SplitEdge, point: (f32, f32)) -> Option<Rect> {
        self.gutters()
            .iter()
            .find(|(of, piece)| *of == edge && piece.contains(point))
            .map(|(_, piece)| *piece)
    }

    /// Adds a pane.
    fn pane(&mut self, pane: Rect) {
        self.panes[self.count] = pane;
        self.count += 1;
    }

    /// Adds a piece of gutter.
    fn gutter(&mut self, edge: SplitEdge, piece: Rect) {
        self.gutters[self.gutter_count] = (edge, piece);
        self.gutter_count += 1;
    }
}

/// A span cut in two at a share of its room: the first part, the gutter, the second part, their
/// lengths together the span's whatever its length (a gutter wider than the span takes it all).
fn cut(length: i64, gap: i64, first: i64) -> (i64, i64, i64) {
    let length = length.max(0);
    let first = first.clamp(0, length);
    let gap = gap.clamp(0, length - first);
    (first, gap, length - first - gap)
}

/// What a split was last drawn as: redrawn only when one of them changes.
#[derive(Clone, Copy, Debug, PartialEq)]
struct Drawn {
    rect: Rect,
    layout: PaneLayout,
    shares: [f64; EDGES],
    focused: [bool; EDGES],
    gutter: i64,
}

/// The state of a tab split in panes, kept by the caller with the tab, made once.
#[derive(Debug)]
pub struct PaneSplit {
    /// The layout.
    layout: PaneLayout,
    /// The share of its room the first column, then the first row, takes.
    shares: [f64; EDGES],
    /// The handles of the two boundaries.
    sashes: [Sash; EDGES],
    /// Whether the boundary of each handle moved since the press that took it: a release with
    /// no move writes no share.
    dragged: [bool; EDGES],
    /// What it was last drawn as.
    drawn: Option<Drawn>,
}

impl PaneSplit {
    /// A split of `layout`, its first column and its first row taking `share` of their room
    /// (`look.panes.1`, the setting `controls.look.pane_split`, which its range keeps a number). A
    /// share that is not a number takes the default of that setting, as compiled
    /// (`theme::PANE_SPLIT`), not the one the look holds: the split cannot read a look it is not
    /// given.
    pub fn new(layout: PaneLayout, share: f64) -> Self {
        // A share that is no number takes the default of the setting.
        let share = if share.is_finite() {
            share
        } else {
            theme::PANE_SPLIT
        }
        .clamp(0.0, 1.0);
        Self {
            layout,
            shares: [share; EDGES],
            sashes: [Sash::default(); EDGES],
            dragged: [false; EDGES],
            drawn: None,
        }
    }

    /// Changes its layout; the shares of its boundaries are kept, the handle of a boundary it no
    /// longer has let go and its focus taken.
    pub fn set_layout(&mut self, layout: PaneLayout) {
        self.layout = layout;
        for (sash, edge) in self.sashes.iter_mut().zip(SplitEdge::ALL) {
            if !layout.has(edge) {
                *sash = Sash::default();
            }
        }
    }

    /// Puts the boundary `edge` at `share` of its room (a command, an undo).
    pub fn set_share(&mut self, edge: SplitEdge, share: f64) {
        if share.is_finite() {
            self.shares[edge.rank()] = share.clamp(0.0, 1.0);
        }
    }

    /// Gives the focus of the keyboard to the handle of `edge`, or to none: its arrows then move
    /// it by a step.
    pub fn focus(&mut self, edge: Option<SplitEdge>) {
        for (sash, of) in self.sashes.iter_mut().zip(SplitEdge::ALL) {
            sash.focused = edge == Some(of) && self.layout.has(of);
        }
    }

    /// The room the gutter leaves along `edge` in `rect`, in pixels.
    fn room(edge: SplitEdge, look: &Look, rect: Rect) -> i64 {
        (edge.along(rect).1 - look.gutter).max(0)
    }

    /// The first part of the span of `edge` in `rect`, in pixels: its share of the room the
    /// gutter leaves, kept to the least side of a pane on each side where the room holds two (the
    /// share kept is not changed: a tab made larger again finds its proportion).
    fn first(&self, edge: SplitEdge, look: &Look, rect: Rect) -> i64 {
        let room = Self::room(edge, look, rect);
        // A share lies in [0, 1] (set_share and new keep it so) and the room is a count of pixels:
        // the product, rounded, lies in [0, room], which an i64 holds.
        let first = (self.shares[edge.rank()] * room as f64).round() as i64;
        let least = look.panes.0.max(0);
        if room >= least.saturating_mul(TWICE) {
            first.clamp(least, room - least)
        } else {
            first
        }
    }

    /// Where its panes and its gutters lie in `rect`.
    pub fn lay(&self, look: &Look, rect: Rect) -> PanesLaid {
        let mut laid = PanesLaid::default();
        let gap = look.gutter;
        let (a, ga, b) = cut(rect.w, gap, self.first(SplitEdge::Across, look, rect));
        let (c, gc, d) = cut(rect.h, gap, self.first(SplitEdge::Down, look, rect));
        let (end_x, low_y) = (rect.x + a + ga, rect.y + c + gc);
        let (rect_w, rect_h) = (rect.w.max(0), rect.h.max(0));
        match self.layout {
            PaneLayout::Single => laid.pane(Rect::new(rect.x, rect.y, rect_w, rect_h)),
            PaneLayout::SideBySide => {
                laid.pane(Rect::new(rect.x, rect.y, a, rect_h));
                laid.pane(Rect::new(end_x, rect.y, b, rect_h));
                laid.gutter(SplitEdge::Across, Rect::new(rect.x + a, rect.y, ga, rect_h));
            }
            PaneLayout::Stacked => {
                laid.pane(Rect::new(rect.x, rect.y, rect_w, c));
                laid.pane(Rect::new(rect.x, low_y, rect_w, d));
                laid.gutter(SplitEdge::Down, Rect::new(rect.x, rect.y + c, rect_w, gc));
            }
            PaneLayout::Three => {
                laid.pane(Rect::new(rect.x, rect.y, a, rect_h));
                laid.pane(Rect::new(end_x, rect.y, b, c));
                laid.pane(Rect::new(end_x, low_y, b, d));
                laid.gutter(SplitEdge::Across, Rect::new(rect.x + a, rect.y, ga, rect_h));
                laid.gutter(SplitEdge::Down, Rect::new(end_x, rect.y + c, b, gc));
            }
            PaneLayout::Four => {
                laid.pane(Rect::new(rect.x, rect.y, a, c));
                laid.pane(Rect::new(end_x, rect.y, b, c));
                laid.pane(Rect::new(rect.x, low_y, a, d));
                laid.pane(Rect::new(end_x, low_y, b, d));
                laid.gutter(SplitEdge::Across, Rect::new(rect.x + a, rect.y, ga, rect_h));
                laid.gutter(SplitEdge::Down, Rect::new(rect.x, rect.y + c, a, gc));
                laid.gutter(SplitEdge::Down, Rect::new(end_x, rect.y + c, b, gc));
            }
        }
        laid
    }

    /// What the handle of `edge` moves in `rect`: its span, the pane after the gutter ending at
    /// the end of the room, and the least side of a pane on each side.
    fn spec(edge: SplitEdge, look: &Look, rect: Rect) -> SashSpec {
        let (start, length) = edge.along(rect);
        let gap = look.gutter.clamp(0, length.max(0));
        let least = look.panes.0;
        SashSpec {
            axis: edge.axis(),
            span: (start, start + length - gap),
            least: (least, least),
        }
    }

    /// The share of its room a boundary of `edge` at `boundary` leaves to the pane before it.
    fn share_at(edge: SplitEdge, look: &Look, rect: Rect, boundary: f64) -> Option<f64> {
        let start = edge.along(rect).0;
        let room = Self::room(edge, look, rect);
        // Places and rooms in pixels, far below 2⁵³: exact in an f64.
        (room > 0).then(|| ((boundary - start as f64) / room as f64).clamp(0.0, 1.0))
    }

    /// Takes `event` for the split at `rect`: a press on a gutter takes its handle, a move drags
    /// it ([`SplitIntent::Changed`], the share already shown), a release after a move or the
    /// arrows of a handle with the focus end it ([`SplitIntent::Committed`]); a release, or a
    /// loss of the focus, with no move since the press gives [`SplitIntent::None`] and writes no
    /// share.
    pub fn event(&mut self, event: Event<'_>, look: &Look, rect: Rect) -> SplitIntent {
        let laid = self.lay(look, rect);
        for edge in SplitEdge::ALL {
            if !self.layout.has(edge) {
                continue;
            }
            let hit = match event {
                Event::Down(point, _) => laid.gutter_at(edge, point).unwrap_or_default(),
                _ => Rect::default(),
            };
            let spec = Self::spec(edge, look, rect);
            // A place in pixels, far below 2⁵³: exact in an f64.
            let boundary = (edge.along(rect).0 + self.first(edge, look, rect)) as f64;
            let index = edge.rank();
            let held_before = self.sashes[index].holds();
            let intent = self.sashes[index].event(event, look, (hit, &spec), boundary);
            // Each press the handle takes starts with no move, even after a release lost.
            if hit != Rect::default() && self.sashes[index].holds() {
                self.dragged[index] = false;
            }
            let (Intent::Changed(moved) | Intent::Committed(moved)) = intent else {
                continue;
            };
            let at = moved.round();
            if let Intent::Changed(_) = intent {
                // A move of less than a pixel moves no boundary.
                if at == boundary {
                    return SplitIntent::None;
                }
                let Some(share) = Self::share_at(edge, look, rect, at) else {
                    return SplitIntent::None;
                };
                self.shares[index] = share;
                self.dragged[index] = true;
                return SplitIntent::Changed(edge, share);
            }
            let released = held_before && !self.sashes[index].holds();
            if released && !self.dragged[index] {
                // Pressed and let go without a move: the boundary drawn, held to the least side
                // of a pane, is not the share kept, which nothing changed.
                return SplitIntent::None;
            }
            // Let go after a move, or stepped: the share where it lands, or the one kept with no
            // room.
            let share = Self::share_at(edge, look, rect, at).unwrap_or(self.shares[index]);
            self.shares[index] = share;
            return SplitIntent::Committed(edge, share);
        }
        SplitIntent::None
    }

    /// What the pointer looks like at `point`: over a gutter, the bar that moves it.
    pub fn cursor_at(&self, point: (f32, f32), look: &Look, rect: Rect) -> Option<Cursor> {
        // While a handle is held, its bar, wherever the pointer is.
        if let Some((_, edge)) = self
            .sashes
            .iter()
            .zip(SplitEdge::ALL)
            .find(|(sash, _)| sash.holds())
        {
            return Some(Sash::cursor(&Self::spec(edge, look, rect)));
        }
        let laid = self.lay(look, rect);
        laid.gutters()
            .iter()
            .find(|(_, piece)| piece.contains(point))
            .map(|(edge, _)| Sash::cursor(&Self::spec(*edge, look, rect)))
    }

    /// What it would be drawn as at `rect`.
    fn key(&self, look: &Look, rect: Rect) -> Drawn {
        Drawn {
            rect,
            layout: self.layout,
            shares: self.shares,
            focused: self.sashes.map(|sash| sash.focused),
            gutter: look.gutter,
        }
    }

    /// Whether it must be drawn again at `rect`: its layout, a boundary, the focus of a handle,
    /// the rectangle or the gutter changed since it was last drawn. The panes are the caller's.
    pub fn stale(&self, look: &Look, rect: Rect) -> bool {
        self.drawn != Some(self.key(look, rect))
    }

    /// Draws its gutters at `rect` (the frame of the window shows between the panes), a handle
    /// with the focus in the accent. The panes are drawn by the caller, at [`PaneSplit::lay`].
    pub fn draw(&mut self, canvas: &mut Canvas, look: &Look, rect: Rect) {
        let laid = self.lay(look, rect);
        for (edge, piece) in laid.gutters() {
            canvas.fill(piece.x, piece.y, piece.w, piece.h, look.chassis);
            self.sashes[edge.rank()].draw(canvas, look, *piece);
        }
        self.drawn = Some(self.key(look, rect));
    }
}

#[cfg(test)]
// Every `as` of these tests converts a small count, size, place or test value (pixels, places,
// channels below a few thousands, shares of a thousand): within the type it goes to, and exact in
// a float.
mod tests {
    use super::{MOST_PANES, PaneLayout, PaneSplit, SplitEdge, SplitIntent, cut};
    use crate::canvas::rgb;
    use crate::widgets::test_kit::{NONE, canvas, filled_canvas, look};
    use crate::widgets::{Event, Key, Rect};

    /// Every share a test lays a split at: the ends, the middle, and two between.
    const SHARES: [f64; 5] = [0.0, 0.25, 0.5, 0.731, 1.0];

    /// Two panes side by side at `share` in a room of 1000 pixels and a gutter by 400, and the
    /// point on the gutter at 100 down, which the tests of a drag press.
    fn side_by_side(share: f64) -> (super::Look, Rect, PaneSplit, (f32, f32)) {
        let look = look(1.0);
        let rect = Rect::new(0, 0, 1000 + look.gutter, 400);
        let split = PaneSplit::new(PaneLayout::SideBySide, share);
        let gutter = split.lay(&look, rect).gutters()[0].1;
        (look, rect, split, (gutter.x as f32, 100.0))
    }

    /// Each pixel of `rect` covered once by the panes and the gutters of `split`, none outside:
    /// the count of the pixels covered other than once, and of those covered outside.
    fn holes_and_overlaps(split: &PaneSplit, scale: f64, rect: Rect) -> (usize, usize) {
        let look = look(scale);
        let laid = split.lay(&look, rect);
        let (w, h) = (rect.w.max(0) as usize, rect.h.max(0) as usize);
        let mut counts = vec![0u8; w * h];
        let mut outside = 0;
        let pieces = laid
            .panes()
            .iter()
            .copied()
            .chain(laid.gutters().iter().map(|(_, piece)| *piece));
        for piece in pieces {
            assert!(piece.w >= 0 && piece.h >= 0, "{piece:?} in {rect:?}");
            for y in piece.y..piece.bottom() {
                for x in piece.x..piece.right() {
                    if (rect.x..rect.right()).contains(&x) && (rect.y..rect.bottom()).contains(&y) {
                        counts[(y - rect.y) as usize * w + (x - rect.x) as usize] += 1;
                    } else {
                        outside += 1;
                    }
                }
            }
        }
        (counts.iter().filter(|count| **count != 1).count(), outside)
    }

    /// Each layout, at every share, at sizes from none to wider than the gutter many times, at
    /// three densities, places its panes with no hole and no overlap, and as many panes as it
    /// holds.
    #[test]
    fn each_layout_places_its_panes_with_no_hole_and_no_overlap_at_every_size() {
        for layout in PaneLayout::ALL {
            for share in SHARES {
                for scale in [1.0, 1.5, 2.0] {
                    let mut split = PaneSplit::new(layout, share);
                    split.set_share(SplitEdge::Down, 1.0 - share);
                    for w in (0..48).chain([97, 301]) {
                        for h in [0, 1, 3, 7, 12, 40, 255] {
                            let rect = Rect::new(13, -7, w, h);
                            let (wrong, outside) = holes_and_overlaps(&split, scale, rect);
                            assert_eq!(
                                (wrong, outside),
                                (0, 0),
                                "{layout:?} at {share}, scale {scale}, {rect:?}"
                            );
                            let laid = split.lay(&look(scale), rect);
                            assert_eq!(laid.panes().len(), layout.panes(), "{layout:?}");
                        }
                    }
                }
            }
        }
    }

    /// The layouts take one pane after another as panes open: one, two side by side, three, four;
    /// none for no pane or a fifth.
    #[test]
    fn a_tab_passes_to_the_layout_that_holds_its_panes() {
        assert_eq!(PaneLayout::holding(0), None);
        assert_eq!(PaneLayout::holding(1), Some(PaneLayout::Single));
        assert_eq!(PaneLayout::holding(2), Some(PaneLayout::SideBySide));
        assert_eq!(PaneLayout::holding(3), Some(PaneLayout::Three));
        assert_eq!(PaneLayout::holding(MOST_PANES), Some(PaneLayout::Four));
        assert_eq!(PaneLayout::holding(MOST_PANES + 1), None);
        for count in 1..=MOST_PANES {
            let layout = PaneLayout::holding(count).unwrap_or_default();
            assert_eq!(layout.panes(), count);
        }
    }

    /// Four panes lie in the order of reading, the equal shares giving equal quarters; three put
    /// the large one at the start.
    #[test]
    fn the_panes_lie_in_the_order_of_reading() {
        let look = look(1.0);
        let gap = look.gutter;
        let rect = Rect::new(0, 0, 200 + gap, 100 + gap);
        let four = PaneSplit::new(PaneLayout::Four, 0.5).lay(&look, rect);
        let low = 50 + gap;
        let end = 100 + gap;
        assert_eq!(
            four.panes(),
            [
                Rect::new(0, 0, 100, 50),
                Rect::new(end, 0, 100, 50),
                Rect::new(0, low, 100, 50),
                Rect::new(end, low, 100, 50),
            ]
        );
        let three = PaneSplit::new(PaneLayout::Three, 0.5).lay(&look, rect);
        assert_eq!(
            three.panes(),
            [
                Rect::new(0, 0, 100, 100 + gap),
                Rect::new(end, 0, 100, 50),
                Rect::new(end, low, 100, 50),
            ]
        );
        assert!(three.panes()[2].contains((150.0 + gap as f32, 80.0)));
    }

    /// A gutter dragged moves its boundary, never past the least side of a pane, and gives the
    /// share as it moves, then once let go; an arrow steps a handle with the focus.
    #[test]
    fn a_gutter_dragged_moves_its_boundary_within_the_least_side_of_a_pane() {
        let (look, rect, mut split, (x, y)) = side_by_side(0.5);
        assert_eq!(
            split.event(Event::Down((x, y), NONE), &look, rect),
            SplitIntent::None
        );
        assert_eq!(
            split.event(Event::Move((x + 100.0, y), NONE), &look, rect),
            SplitIntent::Changed(SplitEdge::Across, 0.6)
        );
        assert_eq!(split.lay(&look, rect).panes()[0].w, 600);
        // Far past the end: the second pane keeps its least side.
        split.event(Event::Move((5000.0, y), NONE), &look, rect);
        let least = look.panes.0;
        assert_eq!(split.lay(&look, rect).panes()[1].w, least);
        let intent = split.event(Event::Up((5000.0, y), NONE), &look, rect);
        assert_eq!(
            intent,
            SplitIntent::Committed(SplitEdge::Across, (1000 - least) as f64 / 1000.0)
        );
        // A press on a pane takes no handle.
        split.event(Event::Down((10.0, y), NONE), &look, rect);
        assert_eq!(
            split.event(Event::Move((20.0, y), NONE), &look, rect),
            SplitIntent::None
        );
        split.event(Event::Up((20.0, y), NONE), &look, rect);
        // The keys move a handle with the focus.
        split.set_share(SplitEdge::Across, 0.5);
        split.focus(Some(SplitEdge::Across));
        let stepped = (500 + look.sash_step) as f64 / 1000.0;
        assert_eq!(
            split.event(Event::Key(Key::Right, NONE), &look, rect),
            SplitIntent::Committed(SplitEdge::Across, stepped)
        );
    }

    /// A share at an end lays the pane before it at its least side where the room holds two, the
    /// share kept: in less room it lays as it is, and in the room again at its least. A share that
    /// is no number takes the default.
    #[test]
    fn a_share_at_an_end_lays_its_pane_at_the_least_side_and_is_kept() {
        let look = look(1.0);
        let least = look.panes.0;
        let wide = Rect::new(0, 0, 1000 + look.gutter, 300);
        let narrow = Rect::new(0, 0, least + look.gutter, 300);
        let split = PaneSplit::new(PaneLayout::SideBySide, 0.0);
        assert_eq!(split.lay(&look, wide).panes()[0].w, least);
        assert_eq!(split.lay(&look, narrow).panes()[0].w, 0, "no room for two");
        assert_eq!(split.lay(&look, wide).panes()[0].w, least, "the share kept");
        let ends = PaneSplit::new(PaneLayout::SideBySide, 1.0);
        assert_eq!(ends.lay(&look, wide).panes()[1].w, least);
        let none = PaneSplit::new(PaneLayout::SideBySide, f64::NAN);
        let half = (crate::theme::PANE_SPLIT * 1000.0).round() as i64;
        assert_eq!(none.lay(&look, wide).panes()[0].w, half);
    }

    /// A handle held keeps the bar of its boundary under the pointer wherever it goes, and lets
    /// it go at the release; a move of less than a pixel moves nothing; a release with no room
    /// left gives the share kept; a layout that loses the boundary lets its handle go.
    #[test]
    fn a_handle_held_keeps_its_bar_moves_by_whole_pixels_and_lets_go_with_its_boundary() {
        let (look, rect, mut split, (x, y)) = side_by_side(0.5);
        let far = (10.0, 10.0);
        assert_eq!(split.cursor_at(far, &look, rect), None);
        split.event(Event::Down((x, y), NONE), &look, rect);
        assert_eq!(
            split.cursor_at(far, &look, rect),
            Some(crate::widgets::Cursor::ColumnResize)
        );
        assert_eq!(
            split.event(Event::Move((x + 0.4, y), NONE), &look, rect),
            SplitIntent::None,
            "less than a pixel"
        );
        assert_eq!(
            split.event(Event::Move((x + 50.0, y), NONE), &look, rect),
            SplitIntent::Changed(SplitEdge::Across, 0.55)
        );
        split.focus(Some(SplitEdge::Across));
        split.event(Event::Key(Key::Right, NONE), &look, rect);
        assert_eq!(
            split.cursor_at(far, &look, rect),
            Some(crate::widgets::Cursor::ColumnResize),
            "an arrow during the drag keeps the bar"
        );
        split.focus(None);
        let squeezed = Rect::new(0, 0, look.gutter, 400);
        let kept = match split.event(Event::Up((x, y), NONE), &look, squeezed) {
            SplitIntent::Committed(SplitEdge::Across, share) => share,
            other => panic!("{other:?}: no room, the share kept"),
        };
        assert!(kept > 0.5, "{kept}");
        assert_eq!(split.cursor_at(far, &look, rect), None, "let go");
        split.event(Event::Down((x, y), NONE), &look, rect);
        split.set_layout(PaneLayout::Stacked);
        split.set_layout(PaneLayout::SideBySide);
        assert_eq!(
            split.event(Event::Move((x + 50.0, y), NONE), &look, rect),
            SplitIntent::None,
            "the handle let go with its boundary"
        );
        assert_eq!(split.cursor_at(far, &look, rect), None);
    }

    /// A press and a release on a gutter, with no move, write no share: the boundary drawn at the
    /// least side of a pane is not the share kept. A real move does. After a drag whose release
    /// was lost, a new press and a release with no move write nothing either.
    #[test]
    fn a_press_and_a_release_with_no_move_write_no_share() {
        let (look, rect, mut split, (x, y)) = side_by_side(0.0);
        split.event(Event::Down((x, y), NONE), &look, rect);
        assert_eq!(
            split.event(Event::Up((x, y), NONE), &look, rect),
            SplitIntent::None
        );
        split.event(Event::Down((x, y), NONE), &look, rect);
        assert_eq!(
            split.event(Event::FocusLost, &look, rect),
            SplitIntent::None,
            "the focus lost"
        );
        let narrow = Rect::new(0, 0, 100 + look.gutter, 400);
        assert_eq!(
            split.lay(&look, narrow).panes()[0].w,
            0,
            "the share kept at zero"
        );
        split.event(Event::Down((x, y), NONE), &look, rect);
        split.event(Event::Move((x + 100.0, y), NONE), &look, rect);
        assert_eq!(
            split.event(Event::Up((x + 100.0, y), NONE), &look, rect),
            SplitIntent::Committed(SplitEdge::Across, 0.24)
        );
        // A drag whose release is lost, then a press and a release with no move.
        let gutter = split.lay(&look, rect).gutters()[0].1;
        let x = gutter.x as f32;
        split.event(Event::Down((x, y), NONE), &look, rect);
        split.event(Event::Move((x + 60.0, y), NONE), &look, rect);
        let gutter = split.lay(&look, rect).gutters()[0].1;
        let x = gutter.x as f32;
        split.event(Event::Down((x, y), NONE), &look, rect);
        assert_eq!(
            split.event(Event::Up((x, y), NONE), &look, rect),
            SplitIntent::None,
            "a press after a release lost starts with no move"
        );
    }

    /// A split already drawn, unchanged, is not stale; its layout, a share, the focus of a handle
    /// or its rectangle changed make it so.
    #[test]
    fn a_split_unchanged_is_not_drawn_again() {
        let look = look(1.0);
        let rect = Rect::new(0, 0, 400, 300);
        let mut split = PaneSplit::new(PaneLayout::Four, 0.5);
        let mut image = canvas(400, 300);
        assert!(split.stale(&look, rect), "never drawn");
        split.draw(&mut image, &look, rect);
        assert!(!split.stale(&look, rect));
        assert!(
            split.stale(&look, Rect::new(0, 0, 401, 300)),
            "another size"
        );
        split.set_share(SplitEdge::Down, 0.25);
        assert!(split.stale(&look, rect), "a share");
        split.draw(&mut image, &look, rect);
        split.set_layout(PaneLayout::Three);
        assert!(split.stale(&look, rect), "a layout");
        split.draw(&mut image, &look, rect);
        split.focus(Some(SplitEdge::Down));
        assert!(split.stale(&look, rect), "the focus");
    }

    /// The gutters are drawn in the frame of the window, the panes left to the caller; laid and
    /// drawn again, nothing is allocated.
    #[test]
    fn a_split_draws_only_its_gutters_and_allocates_nothing() {
        let look = look(2.0);
        let rect = Rect::new(10, 10, 600, 400);
        let ground = rgb(1, 2, 3);
        let mut image = filled_canvas(620, 420, ground);
        let mut split = PaneSplit::new(PaneLayout::Four, 0.5);
        split.draw(&mut image, &look, rect);
        let laid = split.lay(&look, rect);
        for pane in laid.panes() {
            let (x, y) = pane.middle_px();
            assert_eq!(image.pixel(x, y), Some(ground), "{pane:?} untouched");
        }
        for (_, piece) in laid.gutters() {
            let (x, y) = piece.middle_px();
            assert_eq!(image.pixel(x, y), Some(look.chassis), "{piece:?}");
        }
        let counted = allocation_counter::measure(|| {
            let laid = split.lay(&look, rect);
            assert_eq!(laid.panes().len(), MOST_PANES);
            split.draw(&mut image, &look, rect);
        });
        assert_eq!(counted.count_total, 0, "{counted:?}");
    }

    /// A span cut at any first part keeps its length, a gutter wider than it taking it all.
    #[test]
    fn a_span_cut_keeps_its_length() {
        for length in -2..30 {
            for gap in 0..8 {
                for first in -3..33 {
                    let (a, g, b) = cut(length, gap, first);
                    assert!(a >= 0 && g >= 0 && b >= 0);
                    assert_eq!(a + g + b, length.max(0), "{length} {gap} {first}");
                }
            }
        }
    }
}
