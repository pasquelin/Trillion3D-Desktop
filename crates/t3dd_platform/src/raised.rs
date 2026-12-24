//! Where a surface raised over its owner goes: a list under its button, a bubble beside a control
//! (`docs/specs/P2-fenetre-carte-graphique-et-affichage/407-fenetre-surfaces/001-fenetre-surfaces.md`).
//! One function for every raised surface, on the desktop as inside a window: it knows no window and no
//! display, only rectangles of one plane.

use t3dd_math::{HALF_WIDE, PAIR_PARTS, Rect};

/// The side of its anchor a raised surface is on.
#[derive(Clone, Copy, PartialEq, Eq, Debug, Default)]
pub enum RaisedSide {
    /// Under it.
    #[default]
    Below,
    /// Over it.
    Above,
    /// On its right.
    Right,
    /// On its left.
    Left,
}

impl RaisedSide {
    /// Fixed (structure): every side.
    pub const ALL: [Self; 4] = [Self::Below, Self::Above, Self::Right, Self::Left];

    /// Fixed (format): its name in a command.
    pub const fn name(self) -> &'static str {
        match self {
            Self::Below => "below",
            Self::Above => "above",
            Self::Right => "right",
            Self::Left => "left",
        }
    }

    /// The side across the anchor.
    const fn across(self) -> Self {
        match self {
            Self::Below => Self::Above,
            Self::Above => Self::Below,
            Self::Right => Self::Left,
            Self::Left => Self::Right,
        }
    }

    /// The room between `anchor` and the edge of `area` on this side.
    const fn room(self, anchor: &Rect, area: &Rect) -> f64 {
        match self {
            Self::Below => area.bottom() - anchor.bottom(),
            Self::Above => anchor.top - area.top,
            Self::Right => area.right() - anchor.right(),
            Self::Left => anchor.left - area.left,
        }
    }
}

/// Which edges a raised surface shares with its anchor, along the side it is on.
#[derive(Clone, Copy, PartialEq, Eq, Debug, Default)]
pub enum RaisedAlign {
    /// The left ones, or the top ones.
    #[default]
    Start,
    /// None: the centres are in line.
    Centre,
    /// The right ones, or the bottom ones.
    End,
}

impl RaisedAlign {
    /// Fixed (structure): every alignment.
    pub const ALL: [Self; 3] = [Self::Start, Self::Centre, Self::End];

    /// Fixed (format): its name in a command.
    pub const fn name(self) -> &'static str {
        match self {
            Self::Start => "start",
            Self::Centre => "centre",
            Self::End => "end",
        }
    }

    /// The start of a length `size` aligned with the length `length` that starts at `start`.
    const fn along(self, start: f64, length: f64, size: f64) -> f64 {
        match self {
            Self::Start => start,
            Self::Centre => start + (length - size) * HALF_WIDE,
            Self::End => start + length - size,
        }
    }
}

/// How a raised surface may be placed.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct RaisedRules {
    /// The side asked.
    pub side: RaisedSide,
    /// The alignment asked.
    pub align: RaisedAlign,
    /// Whether it goes to the other side of its anchor when it has no room on the one asked.
    pub may_flip: bool,
    /// Whether it is moved to stay whole in the area.
    pub may_slide: bool,
}

/// Where a surface of `size` (width, height) goes beside `anchor`, kept in `area`, and the side it is
/// on: the one asked; the other when it has no room there and has more across; then moved to stay
/// whole. One larger than the area starts at its top left corner. The three rectangles are of one plane.
pub fn place_raised(
    anchor: Rect,
    size: [f64; PAIR_PARTS],
    rules: RaisedRules,
    area: Rect,
) -> (Rect, RaisedSide) {
    let [width, height] = size;
    let needed = match rules.side {
        RaisedSide::Below | RaisedSide::Above => height,
        RaisedSide::Right | RaisedSide::Left => width,
    };
    let (asked, across) = (rules.side, rules.side.across());
    let room = asked.room(&anchor, &area);
    let flips = rules.may_flip && room < needed && across.room(&anchor, &area) > room;
    let side = if flips { across } else { asked };
    let (left, top) = match side {
        RaisedSide::Below | RaisedSide::Above => {
            let top = if side == RaisedSide::Below {
                anchor.bottom()
            } else {
                anchor.top - height
            };
            (rules.align.along(anchor.left, anchor.width, width), top)
        }
        RaisedSide::Right | RaisedSide::Left => {
            let left = if side == RaisedSide::Right {
                anchor.right()
            } else {
                anchor.left - width
            };
            (left, rules.align.along(anchor.top, anchor.height, height))
        }
    };
    let whole = |at: f64, size: f64, start: f64, end: f64| {
        if rules.may_slide {
            at.min(end - size).max(start)
        } else {
            at
        }
    };
    let placed = Rect {
        left: whole(left, width, area.left, area.right()),
        top: whole(top, height, area.top, area.bottom()),
        width,
        height,
    };
    (placed, side)
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A screen of 1000 by 800 whose bar takes the 30 at the top and whose dock takes the 70 at the
    /// bottom.
    const AREA: Rect = Rect::of([0.0, 30.0, 1000.0, 700.0]);

    fn under(side: RaisedSide, align: RaisedAlign) -> RaisedRules {
        RaisedRules {
            side,
            align,
            may_flip: true,
            may_slide: true,
        }
    }

    /// Faults seen failing: the edge of the screen read in place of the one of the work area; a flip
    /// to a side with less room.
    #[test]
    fn popup_flips_at_the_work_area_edge() {
        let rules = under(RaisedSide::Below, RaisedAlign::Start);
        let near_bottom = Rect::of([100.0, 600.0, 80.0, 20.0]);
        // It fits exactly over the dock, and no lower.
        let (placed, side) = place_raised(near_bottom, [120.0, 110.0], rules, AREA);
        assert_eq!((placed.top, side), (620.0, RaisedSide::Below));
        let (placed, side) = place_raised(near_bottom, [120.0, 111.0], rules, AREA);
        assert_eq!((placed.top, side), (489.0, RaisedSide::Above));
        // No room on either side: the one that has more, and moved to stay whole.
        let near_top = Rect::of([100.0, 60.0, 80.0, 20.0]);
        let (placed, side) = place_raised(near_top, [120.0, 690.0], rules, AREA);
        assert_eq!((placed.top, side), (40.0, RaisedSide::Below));
        let stays = RaisedRules {
            may_flip: false,
            may_slide: false,
            ..rules
        };
        let (placed, side) = place_raised(near_bottom, [120.0, 300.0], stays, AREA);
        assert_eq!((placed.top, side), (620.0, RaisedSide::Below));
    }

    #[test]
    fn a_raised_surface_is_on_its_side_aligned_and_whole() {
        let anchor = Rect::of([400.0, 300.0, 100.0, 20.0]);
        let size = [60.0, 40.0];
        for (side, align, corner) in [
            (RaisedSide::Below, RaisedAlign::Start, [400.0, 320.0]),
            (RaisedSide::Below, RaisedAlign::Centre, [420.0, 320.0]),
            (RaisedSide::Above, RaisedAlign::End, [440.0, 260.0]),
            (RaisedSide::Right, RaisedAlign::Start, [500.0, 300.0]),
            (RaisedSide::Left, RaisedAlign::Centre, [340.0, 290.0]),
        ] {
            let (placed, on) = place_raised(anchor, size, under(side, align), AREA);
            assert_eq!(([placed.left, placed.top], on), (corner, side));
        }
        // Past the right edge it is moved left; one larger than the area starts at its corner.
        let rules = under(RaisedSide::Below, RaisedAlign::Start);
        let at_edge = Rect::of([980.0, 300.0, 20.0, 20.0]);
        let (placed, _) = place_raised(at_edge, size, rules, AREA);
        assert_eq!(placed.right(), AREA.right());
        let (placed, _) = place_raised(at_edge, [2000.0, 40.0], rules, AREA);
        assert_eq!(placed.left, AREA.left);
    }
}
