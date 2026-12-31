//! Arithmetic shared by single values and packs of values.
//!
//! A kernel written once over [`Lane`] serves both an isolated operation (on `f32` or `f64`)
//! and a series (on a pack of four `f32` or of two or four `f64`). The same operations run in
//! the same order in both, so an element gives the same bits whether it is computed alone,
//! inside a pack, or in the tail of a series. Every operation here rounds once: there is no
//! fused multiply-add.

use core::ops::{Add, Div, Mul, Sub};

use wide::{f32x4, f64x2, f64x4};

use crate::fixed::{AFFINE_COLUMNS, AXES, FRUSTUM_PLANES, PLANE_TERMS, QUAT_PARTS, SPHERE_TERMS};

/// A real number, alone or packed: the operations the kernels of this crate need.
pub(crate) trait Lane:
    Copy + Add<Output = Self> + Sub<Output = Self> + Mul<Output = Self> + Div<Output = Self>
{
    /// `value` in every lane. Every constant a kernel needs is exact in `f32`.
    fn constant(value: f32) -> Self;
    /// The square root, correctly rounded.
    fn sqrt(self) -> Self;
    /// The smaller of the two; a NaN on one side gives the other side.
    fn min(self, other: Self) -> Self;
    /// The larger of the two; a NaN on one side gives the other side.
    fn max(self, other: Self) -> Self;

    /// Under `deterministic`, a zero of either sign comes out as +0: `min`, `max` and the sum
    /// of the lanes of a dot product may keep −0 on one architecture and +0 on another. Adding
    /// +0 turns −0 into +0 and leaves every other value as it is; without the option, the
    /// value as it is, at no cost.
    #[inline(always)]
    fn positive_zero(self) -> Self {
        if cfg!(feature = "deterministic") {
            self + Self::constant(0.0)
        } else {
            self
        }
    }
}

impl Lane for f32 {
    #[inline(always)]
    fn constant(value: f32) -> Self {
        value
    }
    #[inline(always)]
    fn sqrt(self) -> Self {
        f32::sqrt(self)
    }
    #[inline(always)]
    fn min(self, other: Self) -> Self {
        f32::min(self, other)
    }
    #[inline(always)]
    fn max(self, other: Self) -> Self {
        f32::max(self, other)
    }
}

impl Lane for f64 {
    #[inline(always)]
    fn constant(value: f32) -> Self {
        f64::from(value)
    }
    #[inline(always)]
    fn sqrt(self) -> Self {
        f64::sqrt(self)
    }
    #[inline(always)]
    fn min(self, other: Self) -> Self {
        f64::min(self, other)
    }
    #[inline(always)]
    fn max(self, other: Self) -> Self {
        f64::max(self, other)
    }
}

impl Lane for f32x4 {
    #[inline(always)]
    fn constant(value: f32) -> Self {
        f32x4::splat(value)
    }
    #[inline(always)]
    fn sqrt(self) -> Self {
        f32x4::sqrt(self)
    }
    #[inline(always)]
    fn min(self, other: Self) -> Self {
        f32x4::min(self, other)
    }
    #[inline(always)]
    fn max(self, other: Self) -> Self {
        f32x4::max(self, other)
    }
}

impl Lane for f64x2 {
    #[inline(always)]
    fn constant(value: f32) -> Self {
        f64x2::splat(f64::from(value))
    }
    #[inline(always)]
    fn sqrt(self) -> Self {
        f64x2::sqrt(self)
    }
    #[inline(always)]
    fn min(self, other: Self) -> Self {
        f64x2::min(self, other)
    }
    #[inline(always)]
    fn max(self, other: Self) -> Self {
        f64x2::max(self, other)
    }
}

impl Lane for f64x4 {
    #[inline(always)]
    fn constant(value: f32) -> Self {
        f64x4::splat(f64::from(value))
    }
    #[inline(always)]
    fn sqrt(self) -> Self {
        f64x4::sqrt(self)
    }
    #[inline(always)]
    fn min(self, other: Self) -> Self {
        f64x4::min(self, other)
    }
    #[inline(always)]
    fn max(self, other: Self) -> Self {
        f64x4::max(self, other)
    }
}

/// An affine transform by its four columns: three of the linear part, then the translation.
pub(crate) type Columns<R> = [[R; AXES]; AFFINE_COLUMNS];

/// A point through an affine transform: `((c₀·x + c₁·y) + c₂·z) + t`, row by row.
#[inline(always)]
pub(crate) fn affine_point<R: Lane>(m: &Columns<R>, p: [R; AXES]) -> [R; AXES] {
    let row = |r: usize| p[0] * m[0][r] + p[1] * m[1][r] + p[2] * m[2][r] + m[3][r];
    core::array::from_fn(row)
}

/// The cross product `a × b`.
#[inline(always)]
pub(crate) fn cross<R: Lane>(a: [R; AXES], b: [R; AXES]) -> [R; AXES] {
    [
        a[1] * b[2] - a[2] * b[1],
        a[2] * b[0] - a[0] * b[2],
        a[0] * b[1] - a[1] * b[0],
    ]
}

/// A vector turned by a unit quaternion `(x, y, z, w)` without a matrix: `u`, the vector
/// part, crossed with `v` and doubled gives `t` (the doubling is an addition, exact); the
/// result is `v` plus `t` scaled by `w`, plus `u` crossed with `t`.
#[inline(always)]
pub(crate) fn rotate<R: Lane>(q: [R; QUAT_PARTS], v: [R; AXES]) -> [R; AXES] {
    let u = [q[0], q[1], q[2]];
    let c = cross(u, v);
    let t = [c[0] + c[0], c[1] + c[1], c[2] + c[2]];
    let ut = cross(u, t);
    [
        v[0] + t[0] * q[3] + ut[0],
        v[1] + t[1] * q[3] + ut[1],
        v[2] + t[2] * q[3] + ut[2],
    ]
}

/// One axis of a box through an affine transform, from its corners: each column contributes
/// the smaller (for the low bound) or the larger (for the high bound) of its products with
/// the two bounds of the box on that column's axis, and the three contributions and the
/// translation are added in the order of [`affine_point`]. Rounding keeps order, so the bounds
/// returned hold every corner of the box as [`affine_point`] moves it, and the box itself
/// through the identity, for finite bounds.
///
/// The one writing of the method: the series calls it with a pack of boxes in the lanes
/// ([`box_through`]); the box alone calls it with the three axes of its result in the lanes.
#[inline(always)]
pub(crate) fn box_axis<R: Lane>(
    columns: [R; AXES],
    translation: R,
    low: [R; AXES],
    high: [R; AXES],
) -> (R, R) {
    let reach = |a: usize| {
        let (from_low, from_high) = (low[a] * columns[a], high[a] * columns[a]);
        (
            from_low.min(from_high).positive_zero(),
            from_low.max(from_high).positive_zero(),
        )
    };
    let [x, y, z]: [(R, R); AXES] = core::array::from_fn(reach);
    (x.0 + y.0 + z.0 + translation, x.1 + y.1 + z.1 + translation)
}

/// A box through an affine transform, axis by axis ([`box_axis`]). Returns the new low and
/// high corners.
#[inline(always)]
pub(crate) fn box_through<R: Lane>(
    m: &Columns<R>,
    low: [R; AXES],
    high: [R; AXES],
) -> ([R; AXES], [R; AXES]) {
    let row = |r: usize| box_axis([m[0][r], m[1][r], m[2][r]], m[3][r], low, high);
    let [a, b, c]: [(R, R); AXES] = core::array::from_fn(row);
    ([a.0, b.0, c.0], [a.1, b.1, c.1])
}

/// A plane as its normal and its offset `(nx, ny, nz, d)`; a point `p` is on the inner side
/// when `n · p + d` is not negative.
pub(crate) type PlaneRow<R> = [R; PLANE_TERMS];

/// The least margin of a sphere `(cx, cy, cz, r)` over six planes: for each plane,
/// `((nx·cx + ny·cy) + nz·cz) + d + r`, the products summed in order; the least of the six,
/// from the first plane on, with no early exit. The sphere reaches the inner side of every
/// plane when the margin is not negative.
#[inline(always)]
pub(crate) fn sphere_margin<R: Lane>(
    planes: &[PlaneRow<R>; FRUSTUM_PLANES],
    s: [R; SPHERE_TERMS],
) -> R {
    let margin = |p: &PlaneRow<R>| p[0] * s[0] + p[1] * s[1] + p[2] * s[2] + p[3] + s[3];
    let mut least = margin(&planes[0]);
    for plane in &planes[1..] {
        least = least.min(margin(plane));
    }
    least.positive_zero()
}

/// A vector scaled to unit length by the reciprocal of its length: one division, three
/// products. A zero vector gives non-finite components.
#[inline(always)]
pub(crate) fn unit_by_reciprocal<R: Lane>(v: [R; AXES]) -> [R; AXES] {
    let inverse = R::constant(1.0) / (v[0] * v[0] + v[1] * v[1] + v[2] * v[2]).sqrt();
    [v[0] * inverse, v[1] * inverse, v[2] * inverse]
}

/// `a − b`, axis by axis.
#[inline(always)]
pub(crate) fn difference<R: Lane>(a: [R; AXES], b: [R; AXES]) -> [R; AXES] {
    [a[0] - b[0], a[1] - b[1], a[2] - b[2]]
}

/// `a + b`, axis by axis.
#[inline(always)]
pub(crate) fn sum<R: Lane>(a: [R; AXES], b: [R; AXES]) -> [R; AXES] {
    [a[0] + b[0], a[1] + b[1], a[2] + b[2]]
}
