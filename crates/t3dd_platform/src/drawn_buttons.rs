//! The buttons of a window drawn by the interface, where the system draws none in its header
//! (`docs/specs/P2-fenetre-carte-graphique-et-affichage/403-fenetre-en-tete/001-fenetre-en-tete.md`):
//! which ones and on which side ([`ButtonLayout`]), where each is in the row of the header
//! ([`placed_buttons`]), and the edge of the window under a point ([`edge_at`]).
//!
//! Pure: nothing read, nothing allocated but by [`ButtonLayout::text`], no panic, on any value; the
//! same on every target. Under Linux the desktop says the layout; under Windows, a window drawn by
//! Vulkan takes the same buttons.
//!
//! Everything is in points, from the window's top-left corner, `top` going down.

use t3dd_math::{HALF_WIDE, PAIR_PARTS, Rect};

use crate::button_plan::SystemButtonsRow;
use crate::cursor::CursorIcon;

/// Fixed (structure): the buttons a window may have.
pub const WINDOW_BUTTONS: usize = 3;

/// A button of a window.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum WindowButton {
    /// Closes it.
    Close,
    /// Puts it away.
    Minimize,
    /// Makes it as large as the screen allows, or gives it back.
    Maximize,
}

impl WindowButton {
    /// Every button.
    pub const ALL: [Self; WINDOW_BUTTONS] = [Self::Close, Self::Minimize, Self::Maximize];

    /// Fixed (format): its name in a command, in a setting and in what a desktop says.
    pub const fn name(self) -> &'static str {
        match self {
            Self::Close => "close",
            Self::Minimize => "minimize",
            Self::Maximize => "maximize",
        }
    }

    /// The button `name` names.
    fn of_name(name: &str) -> Option<Self> {
        Self::ALL.into_iter().find(|button| button.name() == name)
    }
}

/// An edge or a corner of a window, which resizes it.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum WindowEdge {
    /// Its top edge.
    North,
    /// Its bottom edge.
    South,
    /// Its right edge.
    East,
    /// Its left edge.
    West,
    /// Its top right corner.
    NorthEast,
    /// Its top left corner.
    NorthWest,
    /// Its bottom right corner.
    SouthEast,
    /// Its bottom left corner.
    SouthWest,
}

impl WindowEdge {
    /// Fixed (format): its name in a command.
    pub const fn name(self) -> &'static str {
        match self {
            Self::North => "north",
            Self::South => "south",
            Self::East => "east",
            Self::West => "west",
            Self::NorthEast => "north_east",
            Self::NorthWest => "north_west",
            Self::SouthEast => "south_east",
            Self::SouthWest => "south_west",
        }
    }

    /// The shape of the cursor over it.
    pub const fn cursor(self) -> CursorIcon {
        match self {
            Self::North | Self::South => CursorIcon::NsResize,
            Self::East | Self::West => CursorIcon::EwResize,
            Self::NorthEast | Self::SouthWest => CursorIcon::NeswResize,
            Self::NorthWest | Self::SouthEast => CursorIcon::NwseResize,
        }
    }
}

/// A side of a header.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum HeaderSide {
    /// Its left end.
    Left,
    /// Its right end.
    Right,
}

impl HeaderSide {
    /// Fixed (format): its name in a command.
    pub const fn name(self) -> &'static str {
        match self {
            Self::Left => "left",
            Self::Right => "right",
        }
    }
}

/// Which buttons a window has, on which side of its header, in the order they are drawn from left to
/// right.
#[derive(Clone, Copy, PartialEq, Eq, Debug, Default)]
pub struct ButtonLayout {
    /// Those of the left first; a button is there once.
    places: [Option<(HeaderSide, WindowButton)>; WINDOW_BUTTONS],
}

impl ButtonLayout {
    /// The layout whose left and right ends hold the buttons these names name. A name that is none of
    /// the three is passed over, as is a button named again.
    pub fn of_names(left: &[&str], right: &[&str]) -> Self {
        let left = left.iter().map(|name| (HeaderSide::Left, *name));
        let right = right.iter().map(|name| (HeaderSide::Right, *name));
        Self::of_sides(left.chain(right))
    }

    /// The layout `text` writes: the names of the left end, a colon, those of the right end, each list
    /// cut by commas (`close:minimize,maximize`). Without a colon, all are on the left.
    pub fn of_text(text: &str) -> Self {
        let (left, right) = text.split_once(':').unwrap_or((text, ""));
        let left = left.split(',').map(|name| (HeaderSide::Left, name.trim()));
        let right = right
            .split(',')
            .map(|name| (HeaderSide::Right, name.trim()));
        Self::of_sides(left.chain(right))
    }

    /// The layout of these names, each with its side: those of the left first.
    fn of_sides<'a>(named: impl Iterator<Item = (HeaderSide, &'a str)>) -> Self {
        let mut layout = Self::default();
        let mut free = 0;
        for (side, name) in named {
            let Some(button) = WindowButton::of_name(name) else {
                continue;
            };
            if layout.buttons().any(|(_, there)| there == button) {
                continue;
            }
            if let Some(place) = layout.places.get_mut(free) {
                *place = Some((side, button));
                free += 1;
            }
        }
        layout
    }

    /// The same without `button`.
    #[must_use]
    pub fn without(mut self, button: WindowButton) -> Self {
        for place in &mut self.places {
            *place = place.filter(|(_, there)| *there != button);
        }
        self
    }

    /// The same in an interface written from right to left: the two ends swapped, and the order of each.
    #[must_use]
    pub fn mirrored(self) -> Self {
        let mut layout = Self::default();
        let from_right = self.places.iter().rev().flatten();
        for (place, (side, button)) in layout.places.iter_mut().zip(from_right) {
            let other = match side {
                HeaderSide::Left => HeaderSide::Right,
                HeaderSide::Right => HeaderSide::Left,
            };
            *place = Some((other, *button));
        }
        layout
    }

    /// The buttons and their side, from left to right.
    pub fn buttons(&self) -> impl Iterator<Item = (HeaderSide, WindowButton)> + '_ {
        self.places.iter().flatten().copied()
    }

    /// What [`Self::of_text`] reads as this layout.
    pub fn text(&self) -> String {
        let side = |side: HeaderSide| {
            self.buttons()
                .filter(|(on, _)| *on == side)
                .map(|(_, button)| button.name())
                .collect::<Vec<_>>()
                .join(",")
        };
        format!("{}:{}", side(HeaderSide::Left), side(HeaderSide::Right))
    }
}

/// A button drawn by the interface: where.
#[derive(Clone, Copy, PartialEq, Debug)]
pub struct DrawnButton {
    /// Which.
    pub button: WindowButton,
    /// The side of the header it is on.
    pub side: HeaderSide,
    /// Its square.
    pub rect_pt: Rect,
}

/// The size of the buttons drawn, and the gap between two of them.
#[derive(Clone, Copy, PartialEq, Debug)]
pub struct DrawnButtonSize {
    /// The side of the square of a button; never above the height of the row.
    pub button_pt: f64,
    /// The gap between two buttons of a side.
    pub gap_pt: f64,
}

/// Where the buttons of `layout` are in `row`, over a window `width_pt` wide: centred in the row,
/// those of the left from its margin, those of the right up to the same margin from the other end. In
/// a window too narrow for both, those of the right follow those of the left.
pub fn placed_buttons(
    layout: &ButtonLayout,
    row: &SystemButtonsRow,
    size: DrawnButtonSize,
    width_pt: f64,
) -> [Option<DrawnButton>; WINDOW_BUTTONS] {
    let side_pt = size.button_pt.min(row.height_pt).max(0.0);
    let step_pt = side_pt + size.gap_pt.max(0.0);
    let top = row.top_pt + (row.height_pt - side_pt) * HALF_WIDE;
    let on = |side| layout.buttons().filter(move |(at, _)| *at == side).count() as f64;
    let left_end = row.left_pt + on(HeaderSide::Left) * step_pt;
    // The gap after the last button of the right is not there.
    let right_start =
        width_pt - row.left_pt - on(HeaderSide::Right) * step_pt + (step_pt - side_pt);
    let mut next = [row.left_pt, right_start.max(left_end)];
    let mut placed = [None; WINDOW_BUTTONS];
    for (place, (side, button)) in placed.iter_mut().zip(layout.buttons()) {
        let left = &mut next[usize::from(side == HeaderSide::Right)];
        *place = Some(DrawnButton {
            button,
            side,
            rect_pt: Rect {
                left: *left,
                top,
                width: side_pt,
                height: side_pt,
            },
        });
        *left += step_pt;
    }
    placed
}

/// The rectangle around the buttons of `placed` on `side`: what the header keeps free there.
pub fn side_group(
    placed: &[Option<DrawnButton>; WINDOW_BUTTONS],
    side: HeaderSide,
) -> Option<Rect> {
    let mut on = placed.iter().flatten().filter(|button| button.side == side);
    let first = on.next()?.rect_pt;
    let last = on.next_back().map_or(first, |button| button.rect_pt);
    Some(Rect {
        width: last.right() - first.left,
        ..first
    })
}

/// How thick the edges that resize a window are.
#[derive(Clone, Copy, PartialEq, Debug)]
pub struct EdgeBand {
    /// The band along each edge, inside the window.
    pub border_pt: f64,
    /// How far from a corner, along the band, a point is on that corner.
    pub corner_pt: f64,
}

/// The edge or the corner under `at_pt` of a window `size_pt` large; none inside it, nor out of it.
pub fn edge_at(
    at_pt: [f64; PAIR_PARTS],
    size_pt: [f64; PAIR_PARTS],
    band: EdgeBand,
) -> Option<WindowEdge> {
    let ([x, y], [width, height]) = (at_pt, size_pt);
    if !(x >= 0.0 && y >= 0.0 && x < width && y < height) {
        return None;
    }
    // How far the point is from each edge.
    let [west, north, east, south] = [x, y, width - x, height - y];
    if [west, north, east, south]
        .into_iter()
        .all(|far| far > band.border_pt)
    {
        return None;
    }
    let corner = band.corner_pt.max(band.border_pt);
    let near = |far: f64, reach: f64| far <= reach;
    // The nearest of two opposite edges, so that a window smaller than two bands has both.
    let (left, top) = (west <= east, north <= south);
    let across = near(west.min(east), corner);
    let along = near(north.min(south), corner);
    Some(match (across && along, top, left) {
        (true, true, true) => WindowEdge::NorthWest,
        (true, true, false) => WindowEdge::NorthEast,
        (true, false, true) => WindowEdge::SouthWest,
        (true, false, false) => WindowEdge::SouthEast,
        (false, ..) if near(north, band.border_pt) => WindowEdge::North,
        (false, ..) if near(south, band.border_pt) => WindowEdge::South,
        (false, _, true) => WindowEdge::West,
        (false, _, false) => WindowEdge::East,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    const ROW: SystemButtonsRow = SystemButtonsRow {
        top_pt: 8.0,
        height_pt: 28.0,
        left_pt: 10.0,
    };
    const SIZE: DrawnButtonSize = DrawnButtonSize {
        button_pt: 24.0,
        gap_pt: 6.0,
    };

    /// The order and the sides a desktop writes, kept; what is no button of a window, and a button
    /// named twice, passed over. Fault posed: the buttons sorted → the first line is red.
    #[test]
    fn a_layout_keeps_the_order_and_the_side_the_desktop_says() {
        for (text, kept) in [
            ("close,maximize,minimize:", "close,maximize,minimize:"),
            (
                "appmenu:minimize,maximize,close",
                ":minimize,maximize,close",
            ),
            ("icon,menu:minimize,spacer,close", ":minimize,close"),
            (" close : minimize ", "close:minimize"),
            ("close:close,minimize,minimize", "close:minimize"),
            ("close", "close:"),
            (":", ":"),
            ("", ":"),
        ] {
            assert_eq!(ButtonLayout::of_text(text).text(), kept, "{text:?}");
        }
        let said = ButtonLayout::of_names(&["close"], &["minimize", "unknown", "maximize"]);
        assert_eq!(said.text(), "close:minimize,maximize");
        let fixed = said.without(WindowButton::Minimize);
        assert_eq!(fixed.text(), "close:maximize");
    }

    /// Fault posed: the gap after the last button kept → the right margin is wrong.
    #[test]
    fn the_buttons_keep_the_margin_of_the_row_at_both_ends() {
        let lefts = |text: &str, width: f64| {
            placed_buttons(&ButtonLayout::of_text(text), &ROW, SIZE, width)
                .map(|placed| placed.map(|placed| (placed.button, placed.rect_pt.left)))
        };
        use WindowButton::{Close, Maximize, Minimize};
        assert_eq!(
            lefts("close:minimize,maximize", 640.0),
            [
                Some((Close, 10.0)),
                Some((Minimize, 576.0)),
                Some((Maximize, 606.0))
            ]
        );
        assert_eq!(lefts("close:", 640.0), [Some((Close, 10.0)), None, None]);
        // Too narrow for both: none over another.
        assert_eq!(
            lefts("close:minimize,maximize", 50.0),
            [
                Some((Close, 10.0)),
                Some((Minimize, 40.0)),
                Some((Maximize, 70.0))
            ]
        );
        let placed = placed_buttons(&ButtonLayout::of_text(":minimize,close"), &ROW, SIZE, 640.0);
        let rect = |left, width| Rect {
            left,
            top: 10.0,
            width,
            height: 24.0,
        };
        assert_eq!(
            side_group(&placed, HeaderSide::Right),
            Some(rect(576.0, 54.0))
        );
        assert_eq!(side_group(&placed, HeaderSide::Left), None);
        // A row lower than a button: the button takes its height.
        let low = SystemButtonsRow {
            height_pt: 16.0,
            ..ROW
        };
        let placed = placed_buttons(&ButtonLayout::of_text("close:"), &low, SIZE, 640.0);
        let square = placed[0].map(|placed| placed.rect_pt);
        assert_eq!(
            square,
            Some(Rect {
                left: 10.0,
                top: 8.0,
                width: 16.0,
                height: 16.0
            })
        );
    }

    /// Fault posed: the corner as short as the border → the points near a corner are red.
    #[test]
    fn an_edge_is_told_from_a_corner_and_from_the_content() {
        let band = EdgeBand {
            border_pt: 6.0,
            corner_pt: 16.0,
        };
        let at = |x, y| edge_at([x, y], [640.0, 480.0], band);
        for (x, y, edge) in [
            (1.0, 1.0, Some(WindowEdge::NorthWest)),
            (12.0, 1.0, Some(WindowEdge::NorthWest)),
            (639.0, 12.0, Some(WindowEdge::NorthEast)),
            (1.0, 470.0, Some(WindowEdge::SouthWest)),
            (630.0, 479.0, Some(WindowEdge::SouthEast)),
            (320.0, 1.0, Some(WindowEdge::North)),
            (320.0, 479.0, Some(WindowEdge::South)),
            (1.0, 240.0, Some(WindowEdge::West)),
            (639.0, 240.0, Some(WindowEdge::East)),
            (12.0, 12.0, None),
            (320.0, 240.0, None),
            (-1.0, 240.0, None),
            (640.0, 240.0, None),
            (f64::NAN, 1.0, None),
        ] {
            assert_eq!(at(x, y), edge, "{x} {y}");
        }
    }
}
