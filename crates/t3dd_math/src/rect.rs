//! A rectangle of the plane, from a top-left corner, `top` going down, in `f64`: what the boundary
//! with a system reads and writes of the frames of a window (points from the window's top-left
//! corner), and what the plans that place them compute. Written once, for every crate.

use crate::fixed::{HALF_WIDE, PAIR_PARTS, RECT_PARTS};

/// A rectangle as its parts, in this order: left, top, width, height.
pub type RectPt = [f64; RECT_PARTS];

/// A rectangle from a top-left corner, `top` going down.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Rect {
    /// The left edge.
    pub left: f64,
    /// The top edge.
    pub top: f64,
    /// The width.
    pub width: f64,
    /// The height.
    pub height: f64,
}

impl Rect {
    /// The rectangle of its parts: left, top, width, height.
    #[inline]
    pub const fn of([left, top, width, height]: RectPt) -> Self {
        Rect {
            left,
            top,
            width,
            height,
        }
    }

    /// Its parts: left, top, width, height.
    #[inline]
    pub const fn parts(&self) -> RectPt {
        [self.left, self.top, self.width, self.height]
    }

    /// The right edge.
    #[inline]
    pub const fn right(&self) -> f64 {
        self.left + self.width
    }

    /// The bottom edge.
    #[inline]
    pub const fn bottom(&self) -> f64 {
        self.top + self.height
    }

    /// The centre: left, top.
    #[inline]
    pub const fn centre(&self) -> [f64; PAIR_PARTS] {
        [
            self.left + self.width * HALF_WIDE,
            self.top + self.height * HALF_WIDE,
        ]
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_rectangle_gives_back_its_parts_and_its_edges() {
        let parts = [10.0, 20.0, 30.0, 40.0];
        let rect = Rect::of(parts);
        assert_eq!(rect.parts(), parts);
        assert_eq!(rect.right(), 40.0);
        assert_eq!(rect.bottom(), 60.0);
        assert_eq!(rect.centre(), [25.0, 40.0]);
    }
}
