//! The icon of a panel held on its rail, and what each gesture of the pointer makes of it, out of
//! the loop of the window so that it is tried without one: a press holds it; while the pointer
//! stays within a few points it is a click (it opens or closes the panel); past them the icon
//! follows the pointer and aims at the place of the rails nearest it; let go, it lands there;
//! Escape lets it go back where it was.

use crate::session::PanelZone;

/// Where the icon carried would land: a place on a rail (a zone and a rank among its icons).
pub(crate) type Aim = (PanelZone, usize);

/// The icon of a panel held: where the press was, whether it has gone far enough to follow the
/// pointer, and where it would land, if anywhere.
#[derive(Debug, Clone, Copy, PartialEq)]
pub(crate) struct Held {
    pub(crate) from: (f64, f64),
    pub(crate) carried: bool,
    pub(crate) aim: Option<Aim>,
}

/// What a gesture made of the icon held.
#[derive(Debug, Clone, Copy, PartialEq)]
pub(crate) enum Step {
    /// Nothing to show: still a click in the making.
    Still,
    /// The icon follows the pointer, aimed where it was: only the icon moves.
    Follows,
    /// The icon follows the pointer, aimed at another place or at none: what shows where it
    /// lands changes.
    Aims,
    /// Let go short of the start: a click on the icon.
    Click,
    /// Let go carried, aimed at another place: the panel moves there.
    Land(Aim),
    /// Let go where it was or aimed at nothing, or Escape: the icon goes back, nothing moves.
    Back,
}

impl Held {
    /// The icon pressed at `from`.
    pub(crate) const fn new(from: (f64, f64)) -> Self {
        Self {
            from,
            carried: false,
            aim: None,
        }
    }

    /// The pointer moved to `at`: past `start` pixels from the press the icon is carried, aimed
    /// at what `aimed` says of that point (nothing off the rails or far from their places).
    pub(crate) fn moved(&mut self, at: (f64, f64), start: f64, aimed: Option<Aim>) -> Step {
        let was = (self.carried, self.aim);
        self.carried = self.carried || (at.0 - self.from.0).hypot(at.1 - self.from.1) > start;
        if !self.carried {
            return Step::Still;
        }
        self.aim = aimed;
        if was == (true, aimed) {
            Step::Follows
        } else {
            Step::Aims
        }
    }

    /// The button let go, the icon standing at `origin`: a click, a landing, or nothing.
    pub(crate) fn released(&self, origin: Aim) -> Step {
        match self.aim {
            _ if !self.carried => Step::Click,
            Some(aim) if aim != origin => Step::Land(aim),
            _ => Step::Back,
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
        let mut held = Held::new((100.0, 100.0));
        // Within the start, whatever lies under the pointer: still a click.
        assert_eq!(
            held.moved((106.0, 104.0), START, Some(ELSEWHERE)),
            Step::Still
        );
        assert_eq!(held.aim, None);
        assert_eq!(held.released(ORIGIN), Step::Click);
        // Past it: carried, aimed at the place under the pointer.
        assert_eq!(
            held.moved((100.0, 108.5), START, Some(ELSEWHERE)),
            Step::Aims
        );
        assert_eq!(held.aim, Some(ELSEWHERE));
        // Back within the start, it stays carried, aimed the same: only the icon moves.
        assert_eq!(
            held.moved((100.0, 100.0), START, Some(ELSEWHERE)),
            Step::Follows
        );
        assert_eq!(held.released(ORIGIN), Step::Land(ELSEWHERE));
        // Over its own place: let go there, nothing moves.
        assert_eq!(held.moved((100.0, 90.0), START, Some(ORIGIN)), Step::Aims);
        assert_eq!(held.released(ORIGIN), Step::Back);
        // Far from every place: aimed at nothing; let go there, nothing moves.
        assert_eq!(held.moved((400.0, 400.0), START, None), Step::Aims);
        assert_eq!(held.aim, None);
        assert_eq!(held.released(ORIGIN), Step::Back);
    }

    #[test]
    fn escape_sends_a_carried_icon_back_and_leaves_a_press_alone() {
        let mut held = Held::new((10.0, 10.0));
        assert_eq!(held.escape(), Step::Still);
        held.moved((40.0, 10.0), START, Some(ELSEWHERE));
        assert_eq!(held.escape(), Step::Back);
    }
}
