//! The icon of a panel held on its rail, and what each gesture of the pointer makes of it, out of
//! the loop of the window so that it is tried without one: a press holds it; while the pointer
//! stays within a few points it is a click (it opens or closes the panel); past them the icon
//! follows the pointer and aims at the place of the rails nearest it; let go, it lands there;
//! Escape lets it go back where it was.

use crate::session::PanelZone;

/// Where the icon carried would land: a place on a rail (a zone and a rank among its icons).
pub(crate) type Aim = (PanelZone, usize);

/// The icon of a panel held: where the press was, whether it has gone far enough to follow the
/// pointer, and where it would land.
#[derive(Debug, Clone, Copy, PartialEq)]
pub(crate) struct Held {
    pub(crate) from: (f64, f64),
    pub(crate) carried: bool,
    pub(crate) aim: Aim,
}

/// What a gesture made of the icon held.
#[derive(Debug, Clone, Copy, PartialEq)]
pub(crate) enum Step {
    /// Nothing to show: still a click in the making.
    Still,
    /// The icon follows the pointer, aimed anew: the rails are drawn again.
    Follows,
    /// Let go short of the start: a click on the icon.
    Click,
    /// Let go carried, aimed at another place: the panel moves there.
    Land(Aim),
    /// Let go where it was, or Escape: the icon goes back, nothing moves.
    Back,
}

impl Held {
    /// The icon pressed at `from`, standing at `origin` on its rail.
    pub(crate) const fn new(from: (f64, f64), origin: Aim) -> Self {
        Self {
            from,
            carried: false,
            aim: origin,
        }
    }

    /// The pointer moved to `at`: past `start` pixels from the press the icon is carried, aimed
    /// at what `aimed` says of that point, or at its own place `origin` off the rails.
    pub(crate) fn moved(
        &mut self,
        at: (f64, f64),
        start: f64,
        aimed: Option<Aim>,
        origin: Aim,
    ) -> Step {
        self.carried = self.carried || (at.0 - self.from.0).hypot(at.1 - self.from.1) > start;
        if !self.carried {
            return Step::Still;
        }
        self.aim = aimed.unwrap_or(origin);
        Step::Follows
    }

    /// The button let go, the icon standing at `origin`: a click, a landing, or nothing.
    pub(crate) fn released(&self, origin: Aim) -> Step {
        if !self.carried {
            Step::Click
        } else if self.aim == origin {
            Step::Back
        } else {
            Step::Land(self.aim)
        }
    }

    /// Escape: a carried icon goes back; one only pressed is no drag to cancel.
    pub(crate) fn escape(&self) -> Step {
        if self.carried {
            Step::Back
        } else {
            Step::Still
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const ORIGIN: Aim = (PanelZone::RightBottom, 1);
    const ELSEWHERE: Aim = (PanelZone::LowStart, 0);
    /// Four points at two pixels to the point.
    const START: f64 = 8.0;

    #[test]
    fn a_press_moved_within_the_start_stays_a_click_and_past_it_the_icon_follows() {
        let mut held = Held::new((100.0, 100.0), ORIGIN);
        // Within the start, whatever lies under the pointer: still a click.
        assert_eq!(
            held.moved((106.0, 104.0), START, Some(ELSEWHERE), ORIGIN),
            Step::Still
        );
        assert_eq!(held.aim, ORIGIN);
        assert_eq!(held.released(ORIGIN), Step::Click);
        // Past it: carried, aimed at the place under the pointer.
        assert_eq!(
            held.moved((100.0, 108.5), START, Some(ELSEWHERE), ORIGIN),
            Step::Follows
        );
        assert_eq!(held.aim, ELSEWHERE);
        // Back within the start, it stays carried: no click any more.
        assert_eq!(
            held.moved((100.0, 100.0), START, Some(ELSEWHERE), ORIGIN),
            Step::Follows
        );
        assert_eq!(held.released(ORIGIN), Step::Land(ELSEWHERE));
        // Off the rails, it aims at its own place: let go there, nothing moves.
        assert_eq!(
            held.moved((400.0, 400.0), START, None, ORIGIN),
            Step::Follows
        );
        assert_eq!(held.aim, ORIGIN);
        assert_eq!(held.released(ORIGIN), Step::Back);
    }

    #[test]
    fn escape_sends_a_carried_icon_back_and_leaves_a_press_alone() {
        let mut held = Held::new((10.0, 10.0), ORIGIN);
        assert_eq!(held.escape(), Step::Still);
        held.moved((40.0, 10.0), START, Some(ELSEWHERE), ORIGIN);
        assert_eq!(held.escape(), Step::Back);
    }
}
