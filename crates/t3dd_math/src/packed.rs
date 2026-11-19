//! Arithmetic shared by single values and packs of values.
//!
//! A kernel written once over [`Real`] serves both an isolated operation (on `f32` or `f64`)
//! and a series (on a pack of four `f32` or of two or four `f64`). The same operations run in
//! the same order in both, so an element gives the same bits whether it is computed alone,
//! inside a pack, or in the tail of a series. Every operation here rounds once: there is no
//! fused multiply-add.

use core::ops::{Add, Div, Mul, Neg, Sub};

use wide::{f32x4, f64x2, f64x4};

/// A real number, alone or packed: the operations the kernels of this crate need.
pub(crate) trait Real:
    Copy
    + Add<Output = Self>
    + Sub<Output = Self>
    + Mul<Output = Self>
    + Div<Output = Self>
    + Neg<Output = Self>
{
    /// `value` in every lane. Every constant a kernel needs is exact in `f32`.
    fn constant(value: f32) -> Self;
    /// The absolute value.
    fn abs(self) -> Self;
    /// The square root, correctly rounded.
    fn sqrt(self) -> Self;
    /// The smaller of the two; a NaN on one side gives the other side.
    fn min(self, other: Self) -> Self;
    /// The larger of the two; a NaN on one side gives the other side.
    fn max(self, other: Self) -> Self;
}

impl Real for f32 {
    #[inline(always)]
    fn constant(value: f32) -> Self {
        value
    }
    #[inline(always)]
    fn abs(self) -> Self {
        f32::abs(self)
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

impl Real for f64 {
    #[inline(always)]
    fn constant(value: f32) -> Self {
        f64::from(value)
    }
    #[inline(always)]
    fn abs(self) -> Self {
        f64::abs(self)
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

impl Real for f32x4 {
    #[inline(always)]
    fn constant(value: f32) -> Self {
        f32x4::splat(value)
    }
    #[inline(always)]
    fn abs(self) -> Self {
        f32x4::abs(self)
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

impl Real for f64x2 {
    #[inline(always)]
    fn constant(value: f32) -> Self {
        f64x2::splat(f64::from(value))
    }
    #[inline(always)]
    fn abs(self) -> Self {
        f64x2::abs(self)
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

impl Real for f64x4 {
    #[inline(always)]
    fn constant(value: f32) -> Self {
        f64x4::splat(f64::from(value))
    }
    #[inline(always)]
    fn abs(self) -> Self {
        f64x4::abs(self)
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
pub(crate) type Columns<R> = [[R; 3]; 4];

/// A point through an affine transform: `((c₀·x + c₁·y) + c₂·z) + t`, row by row.
#[inline(always)]
pub(crate) fn affine_point<R: Real>(m: &Columns<R>, p: [R; 3]) -> [R; 3] {
    let row = |r: usize| p[0] * m[0][r] + p[1] * m[1][r] + p[2] * m[2][r] + m[3][r];
    [row(0), row(1), row(2)]
}

/// The cross product `a × b`.
#[inline(always)]
pub(crate) fn cross<R: Real>(a: [R; 3], b: [R; 3]) -> [R; 3] {
    [
        a[1] * b[2] - a[2] * b[1],
        a[2] * b[0] - a[0] * b[2],
        a[0] * b[1] - a[1] * b[0],
    ]
}

/// A vector turned by a unit quaternion `(x, y, z, w)`, with two cross products:
/// `t = 2 (u × v)`, then `v + w t + u × t`, where `u` is the vector part of the quaternion.
/// The doubling is an addition, exact.
#[inline(always)]
pub(crate) fn rotate<R: Real>(q: [R; 4], v: [R; 3]) -> [R; 3] {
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

/// A box through an affine transform, by its centre and its half extent: the centre
/// transformed as a point, the extent by the absolute values of the linear part. Returns the
/// new low and high corners.
#[inline(always)]
pub(crate) fn box_through<R: Real>(m: &Columns<R>, low: [R; 3], high: [R; 3]) -> ([R; 3], [R; 3]) {
    let half = R::constant(0.5);
    let centre = [
        (low[0] + high[0]) * half,
        (low[1] + high[1]) * half,
        (low[2] + high[2]) * half,
    ];
    let extent = [
        (high[0] - low[0]) * half,
        (high[1] - low[1]) * half,
        (high[2] - low[2]) * half,
    ];
    let mid = affine_point(m, centre);
    let reach = |r: usize| {
        extent[0] * m[0][r].abs() + extent[1] * m[1][r].abs() + extent[2] * m[2][r].abs()
    };
    let e = [reach(0), reach(1), reach(2)];
    (
        [mid[0] - e[0], mid[1] - e[1], mid[2] - e[2]],
        [mid[0] + e[0], mid[1] + e[1], mid[2] + e[2]],
    )
}

/// A plane as its normal and its offset `(nx, ny, nz, d)`; a point `p` is on the inner side
/// when `n · p + d` is not negative.
pub(crate) type PlaneRow<R> = [R; 4];

/// The least margin of a sphere `(cx, cy, cz, r)` over six planes: for each plane,
/// `((nx·cx + ny·cy) + nz·cz) + d + r`, the products summed in order; the least of the six,
/// from the first plane on, with no early exit. The sphere reaches the inner side of every
/// plane when the margin is not negative.
#[inline(always)]
pub(crate) fn sphere_margin<R: Real>(planes: &[PlaneRow<R>; 6], s: [R; 4]) -> R {
    let margin =
        |p: &PlaneRow<R>| p[0] * s[0] + p[1] * s[1] + p[2] * s[2] + p[3] + s[3];
    let mut least = margin(&planes[0]);
    for plane in &planes[1..] {
        least = least.min(margin(plane));
    }
    least
}

/// A vector scaled to unit length by the reciprocal of its length: one division, three
/// products. A zero vector gives non-finite components.
#[inline(always)]
pub(crate) fn unit_by_reciprocal<R: Real>(v: [R; 3]) -> [R; 3] {
    let inverse = R::constant(1.0) / (v[0] * v[0] + v[1] * v[1] + v[2] * v[2]).sqrt();
    [v[0] * inverse, v[1] * inverse, v[2] * inverse]
}

/// `a − b`, axis by axis.
#[inline(always)]
pub(crate) fn difference<R: Real>(a: [R; 3], b: [R; 3]) -> [R; 3] {
    [a[0] - b[0], a[1] - b[1], a[2] - b[2]]
}

/// `a + b`, axis by axis.
#[inline(always)]
pub(crate) fn sum<R: Real>(a: [R; 3], b: [R; 3]) -> [R; 3] {
    [a[0] + b[0], a[1] + b[1], a[2] + b[2]]
}
