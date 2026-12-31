//! A rectangle of the plane, from a top-left corner, `top` going down, in `f64`: what the boundary
//! with a system reads and writes of the frames of a window (points from the window's top-left
//! corner), and what the plans that place them compute. Written once, for every crate.

use crate::fixed::{HALF_WIDE, PAIR_PARTS, RECT_PARTS};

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
    /// The rectangle of no size at the origin.
    pub const ZERO: Rect = Rect::of([0.0; RECT_PARTS]);

    /// The rectangle of its parts: left, top, width, height.
    #[inline]
    pub const fn of([left, top, width, height]: [f64; RECT_PARTS]) -> Self {
        Rect {
            left,
            top,
            width,
            height,
        }
    }

    /// Its parts: left, top, width, height.
    #[inline]
    pub const fn parts(&self) -> [f64; RECT_PARTS] {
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

    /// Whether it and `other` are the same within `tolerance`, part by part: each of left, top,
    /// width and height off by at most `tolerance` (a part not a number is never near).
    #[inline]
    pub const fn near(&self, other: &Rect, tolerance: f64) -> bool {
        (self.left - other.left).abs() <= tolerance
            && (self.top - other.top).abs() <= tolerance
            && (self.width - other.width).abs() <= tolerance
            && (self.height - other.height).abs() <= tolerance
    }

    /// Whether the point `[x, y]` is inside: on or right of the left edge and left of the right
    /// one, on or below the top edge and above the bottom one (a point not a number is never
    /// inside).
    #[inline]
    pub const fn contains(&self, [x, y]: [f64; PAIR_PARTS]) -> bool {
        x >= self.left && x < self.right() && y >= self.top && y < self.bottom()
    }

    /// The centre: left, top.
    #[inline]
    pub const fn centre(&self) -> [f64; PAIR_PARTS] {
        [
            self.left + self.width * HALF_WIDE,
            self.top + self.height * HALF_WIDE,
        ]
    }

    /// What it and `other` both cover; none when they share no surface.
    #[inline]
    pub const fn common(&self, other: &Rect) -> Option<Rect> {
        let (left, top) = (self.left.max(other.left), self.top.max(other.top));
        let width = self.right().min(other.right()) - left;
        let height = self.bottom().min(other.bottom()) - top;
        if width > 0.0 && height > 0.0 {
            Some(Rect::of([left, top, width, height]))
        } else {
            None
        }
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
        assert_eq!(Rect::ZERO.parts(), [0.0; RECT_PARTS]);
    }

    /// Red if an edge is not half open (the left and top in, the right and bottom out), or if a
    /// point not a number is inside.
    #[test]
    fn a_point_inside_is_half_open() {
        let rect = Rect::of([10.0, 20.0, 30.0, 40.0]);
        assert!(rect.contains([10.0, 20.0]));
        assert!(rect.contains([39.5, 59.5]));
        assert!(!rect.contains([40.0, 30.0]));
        assert!(!rect.contains([20.0, 60.0]));
        assert!(!rect.contains([9.5, 30.0]));
        assert!(!rect.contains([20.0, 19.5]));
        assert!(!rect.contains([f64::NAN, 30.0]));
    }

    /// Red if two rectangles that only touch share something.
    #[test]
    fn two_rectangles_share_what_both_cover() {
        let rect = Rect::of([0.0, 0.0, 30.0, 40.0]);
        let across = Rect::of([20.0, -10.0, 30.0, 30.0]);
        let common = Some(Rect::of([20.0, 0.0, 10.0, 20.0]));
        assert_eq!([rect.common(&across), across.common(&rect)], [common; 2]);
        assert_eq!(rect.common(&Rect::of([30.0, 0.0, 10.0, 40.0])), None);
        assert_eq!(rect.common(&Rect::of([0.0, 50.0, 30.0, 10.0])), None);
    }

    /// Red if a part is left out of the comparison, or if the bound is not inclusive.
    #[test]
    fn rectangles_near_part_by_part() {
        let rect = Rect::of([10.0, 20.0, 30.0, 40.0]);
        assert!(rect.near(&rect, 0.0));
        for rank in 0..RECT_PARTS {
            let mut parts = rect.parts();
            parts[rank] += 0.5;
            assert!(rect.near(&Rect::of(parts), 0.5), "{rank}");
            parts[rank] += 0.25;
            assert!(!rect.near(&Rect::of(parts), 0.5), "{rank}");
            parts[rank] = f64::NAN;
            assert!(!rect.near(&Rect::of(parts), 0.5), "{rank}");
        }
    }
}
