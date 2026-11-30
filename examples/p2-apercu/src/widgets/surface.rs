//! What a control opens over the content (a list, a submenu, a picker, a tooltip), in one form for
//! every control that opens something. It is never drawn in the window that opens it: it is a
//! surface of its own, a window of the system without a frame, that the host makes, places and
//! closes.
//!
//! The control describes it by a [`Surface`]: where it hangs (its anchor, in the pixels of the
//! window that opens it), the side it prefers and how it lines up there, the size it wants and the
//! least it takes, where the keys go, whether the pointer goes through it, what closes it. The host
//! places it by the one [`Surface::place`], within the work area of the screen given in the same
//! pixels, so that it may pass the edges of its window; then it gives it its own events, in its own
//! pixels, and has it drawn at (0, 0) of its own canvas: the control's `event_surface` and
//! `draw_surface`, with the size the host gave it. It is open while the control gives a surface;
//! a choice closes it by giving none.
//!
//! The chain is the window that opened and what it opened (a list and its submenu): the host gives
//! [`super::Event::FocusLost`] to a control only when the focus leaves the chain, and a press in the
//! chain is never a press away.

use super::Rect;
use super::empty::Align;

/// The side of its anchor a surface opens at.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Side {
    /// Under it: a list under its field.
    Below,
    /// Over it.
    Above,
    /// At its right: a submenu, a tooltip of a vertical bar.
    Right,
    /// At its left.
    Left,
}

impl Side {
    /// The side across from it.
    const fn opposite(self) -> Self {
        match self {
            Self::Below => Self::Above,
            Self::Above => Self::Below,
            Self::Right => Self::Left,
            Self::Left => Self::Right,
        }
    }

    /// Whether it lies above or below its anchor.
    const fn vertical(self) -> bool {
        matches!(self, Self::Below | Self::Above)
    }
}

/// Where the keys go while a surface is open.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum SurfaceKeys {
    /// To the surface, which takes the focus: a picker whose values are typed.
    Takes,
    /// To the window that opened it, which keeps the focus and gives them to the control: a list
    /// (its arrows, Enter, Escape), a field that proposes (the text typed stays in the field).
    Shares,
    /// Nowhere in it: a tooltip.
    Leaves,
}

/// What closes a surface, besides what the control decides (a choice).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct Closes {
    /// Escape.
    pub(crate) escape: bool,
    /// A press out of the chain.
    pub(crate) press_away: bool,
    /// The focus leaving the chain, the application no longer active.
    pub(crate) focus_lost: bool,
    /// The window that opened it scrolling under it.
    pub(crate) scroll: bool,
}

impl Closes {
    /// Everything closes it: a list, a menu, a picker, a tooltip.
    pub(crate) const ALL: Self = Self {
        escape: true,
        press_away: true,
        focus_lost: true,
        scroll: true,
    };
}

/// What a control opens over the content, as the host makes it.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct Surface {
    /// What it hangs from, in the pixels of the window that opens it: a field, a row, a control;
    /// a point (a rectangle of no size) for a menu at the pointer.
    pub(crate) anchor: Rect,
    /// The side it prefers; it turns to the other one when the room there is short.
    pub(crate) side: Side,
    /// How it lines up with its anchor across that side; at its start, it turns to end with the
    /// anchor when it would pass the end of the work area.
    pub(crate) align: Align,
    /// The space between it and its anchor.
    pub(crate) gap: i64,
    /// The size it wants: its content whole.
    pub(crate) size: (i64, i64),
    /// The least it takes; between the two, its content scrolls.
    pub(crate) least: (i64, i64),
    /// Where the keys go.
    pub(crate) keys: SurfaceKeys,
    /// Whether the pointer goes through it to what is under it (a tooltip).
    pub(crate) pointer_through: bool,
    /// What closes it.
    pub(crate) closes: Closes,
}

impl Surface {
    /// Where it lies within `work` (the work area of the screen of its anchor, in the pixels of
    /// the window that opens it): at its side when the room there holds it, else at the other side
    /// when that one does, else at the side with more room, as long as the room allows (never less
    /// than its least), never over its anchor while the room allows; across, lined up as it asks;
    /// then kept within `work`. The one placing of every surface.
    pub(crate) fn place(&self, work: Rect) -> Rect {
        let anchor = self.anchor;
        let gap = self.gap;
        let room = |side: Side| match side {
            Side::Below => work.bottom() - anchor.bottom() - gap,
            Side::Above => anchor.y - gap - work.y,
            Side::Right => work.right() - anchor.right() - gap,
            Side::Left => anchor.x - gap - work.x,
        };
        let vertical = self.side.vertical();
        let (along, across, least_along, least_across) = if vertical {
            (self.size.1, self.size.0, self.least.1, self.least.0)
        } else {
            (self.size.0, self.size.1, self.least.0, self.least.1)
        };
        let (whole_along, whole_across) = if vertical {
            (work.h, work.w)
        } else {
            (work.w, work.h)
        };
        let near = self.side;
        let far = near.opposite();
        let side = if room(near) >= along || room(near) >= room(far) {
            near
        } else {
            far
        };
        let along = along.min(room(side)).max(least_along).min(whole_along);
        let across = across.max(least_across).min(whole_across);
        let rect = match side {
            Side::Below => Rect::new(0, anchor.bottom() + gap, across, along),
            Side::Above => Rect::new(0, anchor.y - gap - along, across, along),
            Side::Right => Rect::new(anchor.right() + gap, 0, along, across),
            Side::Left => Rect::new(anchor.x - gap - along, 0, along, across),
        };
        let rect = if vertical {
            Rect {
                x: self.lined((anchor.x, anchor.w), across, work.right()),
                ..rect
            }
        } else {
            Rect {
                y: self.lined((anchor.y, anchor.h), across, work.bottom()),
                ..rect
            }
        };
        rect.kept_within(work)
    }

    /// Where a surface `size` long across starts, lined up with an anchor at `start`, `length`
    /// long, the work area ending at `end`.
    fn lined(&self, (start, length): (i64, i64), size: i64, end: i64) -> i64 {
        match self.align {
            Align::Start if start + size > end => start + length - size,
            Align::Start => start,
            Align::Middle => start + (length - size) / 2,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A list of `size` under the field at `anchor`.
    fn list(anchor: Rect, size: (i64, i64)) -> Surface {
        Surface {
            anchor,
            side: Side::Below,
            align: Align::Start,
            gap: 2,
            size,
            least: (size.0, 20),
            keys: SurfaceKeys::Shares,
            pointer_through: false,
            closes: Closes::ALL,
        }
    }

    const WORK: Rect = Rect::new(0, 0, 1000, 800);

    #[test]
    fn a_list_opens_under_its_field_and_passes_the_edge_of_its_window() {
        // The window that opens it ends at 400; the screen goes on to 800.
        let field = Rect::new(100, 360, 200, 30);
        let placed = list(field, (200, 300)).place(WORK);
        assert_eq!(placed, Rect::new(100, 392, 200, 300));
        assert!(placed.bottom() > 400, "past the window, within the screen");
    }

    #[test]
    fn a_list_turns_above_when_only_the_room_above_holds_it() {
        let field = Rect::new(100, 700, 200, 30);
        assert_eq!(
            list(field, (200, 300)).place(WORK),
            Rect::new(100, 398, 200, 300)
        );
    }

    #[test]
    fn a_list_taller_than_both_rooms_takes_the_larger_shortened_and_never_covers_its_field() {
        let field = Rect::new(100, 300, 200, 30);
        let placed = list(field, (200, 2000)).place(WORK);
        assert_eq!(placed, Rect::new(100, 332, 200, 468));
        assert!(placed.y >= field.bottom(), "the field stays seen");
        let field = Rect::new(100, 500, 200, 30);
        let placed = list(field, (200, 2000)).place(WORK);
        assert_eq!(placed, Rect::new(100, 0, 200, 498));
        assert!(placed.bottom() <= field.y);
    }

    #[test]
    fn a_menu_at_a_point_turns_to_the_other_side_of_it_at_the_edges() {
        let mut menu = list(Rect::new(950, 790, 0, 0), (180, 120));
        menu.gap = 0;
        menu.least = (180, 20);
        assert_eq!(menu.place(WORK), Rect::new(770, 670, 180, 120));
    }

    #[test]
    fn a_tooltip_sits_in_the_middle_of_its_side_and_turns_round_at_the_edge() {
        let tip = |anchor: Rect, side: Side| Surface {
            anchor,
            side,
            align: Align::Middle,
            gap: 6,
            size: (100, 40),
            least: (100, 40),
            keys: SurfaceKeys::Leaves,
            pointer_through: true,
            closes: Closes::ALL,
        };
        let control = Rect::new(400, 400, 40, 40);
        assert_eq!(
            tip(control, Side::Above).place(WORK),
            Rect::new(370, 354, 100, 40)
        );
        let at_top = Rect::new(400, 10, 40, 40);
        assert_eq!(
            tip(at_top, Side::Above).place(WORK),
            Rect::new(370, 56, 100, 40)
        );
        let at_right = Rect::new(940, 400, 40, 40);
        assert_eq!(
            tip(at_right, Side::Right).place(WORK),
            Rect::new(834, 400, 100, 40)
        );
    }

    #[test]
    fn a_surface_wider_than_the_screen_keeps_its_start_on_the_screen() {
        let placed = list(Rect::new(-50, 100, 40, 30), (1200, 100)).place(WORK);
        assert_eq!(placed.x, 0);
        assert!(placed.w <= WORK.w);
    }
}
