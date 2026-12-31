//! The pointer over a window, and where a press of its main button let go is given.

/// Fixed (structure): the height a press let go out of the window is let go at, above its top,
/// where no control lies ([`Pointer::released`]).
const RELEASED_OUTSIDE_Y: f32 = -1.0;

/// A point of the pointer, in pixels of the image; none, out of the window.
type Place = Option<(f64, f64)>;

/// Where the pointer is over the window, and where it was last over it while the main button is
/// down.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub(crate) struct Pointer {
    at: Place,
    last: Place,
}

impl Pointer {
    /// Where it is; none, out of the window.
    pub(crate) const fn at(&self) -> Place {
        self.at
    }

    /// Where a drag is: where the pointer is, or, out of the window, where it was last over it
    /// while the main button is down. Read before [`Self::released`].
    pub(crate) fn dragged(&self) -> Place {
        self.at.or(self.last)
    }

    /// Moved to `to`, or out of the window (none), the main button `down` or up.
    pub(crate) fn moved(&mut self, to: Place, down: bool) {
        self.at = to;
        self.last = to.or(self.last).filter(|_| down);
    }

    /// Over a window not in front, at `at`: kept for the click that brings it in front, no
    /// control told.
    pub(crate) fn passes(&mut self, at: (f64, f64)) {
        self.at = Some(at);
    }

    /// The main button pressed: where, if over the window.
    pub(crate) fn pressed(&mut self) -> Place {
        if self.at.is_some() {
            self.last = self.at;
        }
        self.at
    }

    /// The main button let go: where the press is given to the control that took it. Over the
    /// window, where the pointer is; out of it, across where it was last over the window (what a
    /// drag along a line reads, a number, a slider, so that it keeps what it gave) and above the
    /// window, where no control lies (a click, a tab closed or a row chosen, is given up, as a
    /// desktop application gives it up). None, the pointer never over the window.
    pub(crate) fn released(&mut self) -> Option<(f32, f32)> {
        let last = self.last.take();
        match (self.at, last) {
            (Some((x, y)), _) => Some((x as f32, y as f32)),
            (None, Some((x, _))) => Some((x as f32, RELEASED_OUTSIDE_Y)),
            (None, None) => None,
        }
    }

    /// Trades it with the pointer of a window of its own, `at` and `last`: always both, so that a
    /// release given to a window reads the last point over that window, never over another.
    pub(crate) fn trade(&mut self, at: &mut Place, last: &mut Place) {
        std::mem::swap(&mut self.at, at);
        std::mem::swap(&mut self.last, last);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A press over a window of its own, let go out of it after an event of the main window came
    /// between: the release reads the last point over the window of its own. Fault caught: the
    /// last point was the main window's alone, a release was given at the point of another window.
    #[test]
    fn a_release_reads_the_last_point_of_its_own_window() {
        let mut pointer = Pointer::default();
        pointer.moved(Some((5.0, 5.0)), false);
        let (mut apart, mut apart_last) = (None, None);
        // An event of the window of its own: its pointer stands in the main window's. Pressed
        // there at (40, 30).
        pointer.trade(&mut apart, &mut apart_last);
        pointer.moved(Some((40.0, 30.0)), false);
        assert_eq!(pointer.pressed(), Some((40.0, 30.0)));
        pointer.trade(&mut apart, &mut apart_last);
        // An event of the main window, the button still down.
        assert_eq!(pointer.at(), Some((5.0, 5.0)));
        pointer.moved(Some((6.0, 6.0)), true);
        // The pointer leaves the window of its own, then its release comes.
        pointer.trade(&mut apart, &mut apart_last);
        pointer.moved(None, true);
        assert_eq!(pointer.released(), Some((40.0, RELEASED_OUTSIDE_Y)));
        assert_eq!(pointer.released(), None, "a release is read once");
    }

    /// Let go over the window, the press is given where the pointer is; a move with the button up
    /// forgets the last point. Fault caught: a release out of the window given at the point of an
    /// older press.
    #[test]
    fn a_move_with_the_button_up_forgets_the_last_point() {
        let mut pointer = Pointer::default();
        assert_eq!(pointer.pressed(), None, "no press out of the window");
        pointer.moved(Some((10.0, 20.0)), false);
        assert_eq!(pointer.pressed(), Some((10.0, 20.0)));
        pointer.moved(Some((12.0, 22.0)), true);
        assert_eq!(pointer.released(), Some((12.0, 22.0)));
        assert_eq!(pointer.pressed(), Some((12.0, 22.0)));
        pointer.moved(None, false);
        assert_eq!(pointer.released(), None);
    }

    /// A drag that leaves the window is, until its button is let go, where the pointer was last over
    /// it: the rectangle let go outside still chooses. Fault posed: nowhere, and it chose nothing.
    #[test]
    fn a_drag_out_of_the_window_is_where_it_left_it() {
        let mut pointer = Pointer::default();
        pointer.moved(Some((5.0, 5.0)), false);
        assert_eq!(pointer.pressed(), Some((5.0, 5.0)));
        pointer.moved(Some((40.0, 30.0)), true);
        pointer.moved(None, true);
        assert_eq!(pointer.dragged(), Some((40.0, 30.0)));
        let _up = pointer.released();
        assert_eq!(pointer.dragged(), None);
    }
}
