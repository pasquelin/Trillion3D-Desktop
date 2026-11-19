//! The transcendental functions of the engine: the one path through which any crate takes
//! a sine, an arc tangent, an exponential, a logarithm or a power.
//!
//! By default they are the platform's, the fastest; their last bit may differ from one
//! system to the next. With the `deterministic` feature they are the crate's portable
//! implementation: the same bits on every architecture, within a few units in the last
//! place of the exact value (the trigonometric functions give NaN beyond 2⁶² radians, where
//! an angle has no meaning left).
//!
//! The `f32` forms compute in `f64` under `deterministic`, then round once.

use crate::portable;

/// Whether the portable implementation is in use.
const PORTABLE: bool = cfg!(feature = "deterministic");

/// The sine.
#[inline]
#[must_use]
pub fn sin(x: f64) -> f64 {
    if PORTABLE { portable::sin(x) } else { x.sin() }
}

/// The cosine.
#[inline]
#[must_use]
pub fn cos(x: f64) -> f64 {
    if PORTABLE { portable::cos(x) } else { x.cos() }
}

/// The sine and the cosine, from one reduction of the argument.
#[inline]
#[must_use]
pub fn sin_cos(x: f64) -> (f64, f64) {
    if PORTABLE {
        portable::sin_cos(x)
    } else {
        x.sin_cos()
    }
}

/// The tangent.
#[inline]
#[must_use]
pub fn tan(x: f64) -> f64 {
    if PORTABLE { portable::tan(x) } else { x.tan() }
}

/// The arc sine, in [−π/2, π/2]; NaN outside [−1, 1].
#[inline]
#[must_use]
pub fn asin(x: f64) -> f64 {
    if PORTABLE { portable::asin(x) } else { x.asin() }
}

/// The arc cosine, in [0, π]; NaN outside [−1, 1].
#[inline]
#[must_use]
pub fn acos(x: f64) -> f64 {
    if PORTABLE { portable::acos(x) } else { x.acos() }
}

/// The arc tangent, in [−π/2, π/2].
#[inline]
#[must_use]
pub fn atan(x: f64) -> f64 {
    if PORTABLE { portable::atan(x) } else { x.atan() }
}

/// The angle of the point `(x, y)` from the first axis, in [−π, π].
#[inline]
#[must_use]
pub fn atan2(y: f64, x: f64) -> f64 {
    if PORTABLE {
        portable::atan2(y, x)
    } else {
        y.atan2(x)
    }
}

/// The exponential, eˣ.
#[inline]
#[must_use]
pub fn exp(x: f64) -> f64 {
    if PORTABLE { portable::exp(x) } else { x.exp() }
}

/// The natural logarithm; NaN for a negative value.
#[inline]
#[must_use]
pub fn ln(x: f64) -> f64 {
    if PORTABLE { portable::ln(x) } else { x.ln() }
}

/// `x` to the power `y`, with the special values of IEEE 754.
#[inline]
#[must_use]
pub fn pow(x: f64, y: f64) -> f64 {
    if PORTABLE {
        portable::pow(x, y)
    } else {
        x.powf(y)
    }
}

/// The sine, in `f32`.
#[inline]
#[must_use]
pub fn sin_f32(x: f32) -> f32 {
    if PORTABLE {
        portable::sin(f64::from(x)) as f32
    } else {
        x.sin()
    }
}

/// The cosine, in `f32`.
#[inline]
#[must_use]
pub fn cos_f32(x: f32) -> f32 {
    if PORTABLE {
        portable::cos(f64::from(x)) as f32
    } else {
        x.cos()
    }
}

/// The sine and the cosine, in `f32`.
#[inline]
#[must_use]
pub fn sin_cos_f32(x: f32) -> (f32, f32) {
    if PORTABLE {
        let (s, c) = portable::sin_cos(f64::from(x));
        (s as f32, c as f32)
    } else {
        x.sin_cos()
    }
}

/// The tangent, in `f32`.
#[inline]
#[must_use]
pub fn tan_f32(x: f32) -> f32 {
    if PORTABLE {
        portable::tan(f64::from(x)) as f32
    } else {
        x.tan()
    }
}

/// The arc sine, in `f32`.
#[inline]
#[must_use]
pub fn asin_f32(x: f32) -> f32 {
    if PORTABLE {
        portable::asin(f64::from(x)) as f32
    } else {
        x.asin()
    }
}

/// The arc cosine, in `f32`.
#[inline]
#[must_use]
pub fn acos_f32(x: f32) -> f32 {
    if PORTABLE {
        portable::acos(f64::from(x)) as f32
    } else {
        x.acos()
    }
}

/// The arc tangent, in `f32`.
#[inline]
#[must_use]
pub fn atan_f32(x: f32) -> f32 {
    if PORTABLE {
        portable::atan(f64::from(x)) as f32
    } else {
        x.atan()
    }
}

/// The angle of the point `(x, y)`, in `f32`.
#[inline]
#[must_use]
pub fn atan2_f32(y: f32, x: f32) -> f32 {
    if PORTABLE {
        portable::atan2(f64::from(y), f64::from(x)) as f32
    } else {
        y.atan2(x)
    }
}

/// The exponential, in `f32`.
#[inline]
#[must_use]
pub fn exp_f32(x: f32) -> f32 {
    if PORTABLE {
        portable::exp(f64::from(x)) as f32
    } else {
        x.exp()
    }
}

/// The natural logarithm, in `f32`.
#[inline]
#[must_use]
pub fn ln_f32(x: f32) -> f32 {
    if PORTABLE {
        portable::ln(f64::from(x)) as f32
    } else {
        x.ln()
    }
}

/// `x` to the power `y`, in `f32`.
#[inline]
#[must_use]
pub fn pow_f32(x: f32, y: f32) -> f32 {
    if PORTABLE {
        portable::pow(f64::from(x), f64::from(y)) as f32
    } else {
        x.powf(y)
    }
}
