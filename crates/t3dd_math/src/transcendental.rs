//! The transcendental functions of the engine: the one path through which any crate takes
//! a sine, an arc tangent, an exponential, a logarithm or a power.
//!
//! By default they are the standard library's, the fastest on each target; their last bit
//! may differ from one system to the next. With the `deterministic` feature they come from
//! the `libm` crate, a portable implementation that never calls the system: the same bits on
//! every architecture. Its precision is published function by function by the test
//! `deterministic_transcendentals_error_published`: within one unit in the last place for the
//! `f32` functions.

/// The implementation in use: the standard library's.
#[cfg(not(feature = "deterministic"))]
mod chosen {
    pub(super) fn sin(x: f64) -> f64 {
        x.sin()
    }
    pub(super) fn cos(x: f64) -> f64 {
        x.cos()
    }
    pub(super) fn sin_cos(x: f64) -> (f64, f64) {
        x.sin_cos()
    }
    pub(super) fn tan(x: f64) -> f64 {
        x.tan()
    }
    pub(super) fn asin(x: f64) -> f64 {
        x.asin()
    }
    pub(super) fn acos(x: f64) -> f64 {
        x.acos()
    }
    pub(super) fn atan(x: f64) -> f64 {
        x.atan()
    }
    pub(super) fn atan2(y: f64, x: f64) -> f64 {
        y.atan2(x)
    }
    pub(super) fn exp(x: f64) -> f64 {
        x.exp()
    }
    pub(super) fn ln(x: f64) -> f64 {
        x.ln()
    }
    pub(super) fn pow(x: f64, y: f64) -> f64 {
        x.powf(y)
    }
    pub(super) fn sin_f32(x: f32) -> f32 {
        x.sin()
    }
    pub(super) fn cos_f32(x: f32) -> f32 {
        x.cos()
    }
    pub(super) fn sin_cos_f32(x: f32) -> (f32, f32) {
        x.sin_cos()
    }
    pub(super) fn tan_f32(x: f32) -> f32 {
        x.tan()
    }
    pub(super) fn asin_f32(x: f32) -> f32 {
        x.asin()
    }
    pub(super) fn acos_f32(x: f32) -> f32 {
        x.acos()
    }
    pub(super) fn atan_f32(x: f32) -> f32 {
        x.atan()
    }
    pub(super) fn atan2_f32(y: f32, x: f32) -> f32 {
        y.atan2(x)
    }
    pub(super) fn exp_f32(x: f32) -> f32 {
        x.exp()
    }
    pub(super) fn ln_f32(x: f32) -> f32 {
        x.ln()
    }
    pub(super) fn pow_f32(x: f32, y: f32) -> f32 {
        x.powf(y)
    }
}

/// The implementation in use: the `libm` crate's, the same bits everywhere.
#[cfg(feature = "deterministic")]
mod chosen {
    pub(super) use libm::{
        acos, acosf as acos_f32, asin, asinf as asin_f32, atan, atan2, atan2f as atan2_f32,
        atanf as atan_f32, cos, cosf as cos_f32, exp, expf as exp_f32, log as ln,
        logf as ln_f32, pow, powf as pow_f32, sin, sincos as sin_cos, sincosf as sin_cos_f32,
        sinf as sin_f32, tan, tanf as tan_f32,
    };
}

/// The sine.
#[inline]
#[must_use]
pub fn sin(x: f64) -> f64 {
    chosen::sin(x)
}

/// The cosine.
#[inline]
#[must_use]
pub fn cos(x: f64) -> f64 {
    chosen::cos(x)
}

/// The sine and the cosine, from one reduction of the argument.
#[inline]
#[must_use]
pub fn sin_cos(x: f64) -> (f64, f64) {
    chosen::sin_cos(x)
}

/// The tangent.
#[inline]
#[must_use]
pub fn tan(x: f64) -> f64 {
    chosen::tan(x)
}

/// The arc sine, in [−π/2, π/2]; NaN outside [−1, 1].
#[inline]
#[must_use]
pub fn asin(x: f64) -> f64 {
    chosen::asin(x)
}

/// The arc cosine, in [0, π]; NaN outside [−1, 1].
#[inline]
#[must_use]
pub fn acos(x: f64) -> f64 {
    chosen::acos(x)
}

/// The arc tangent, in [−π/2, π/2].
#[inline]
#[must_use]
pub fn atan(x: f64) -> f64 {
    chosen::atan(x)
}

/// The angle of the point `(x, y)` from the first axis, in [−π, π].
#[inline]
#[must_use]
pub fn atan2(y: f64, x: f64) -> f64 {
    chosen::atan2(y, x)
}

/// The exponential, eˣ.
#[inline]
#[must_use]
pub fn exp(x: f64) -> f64 {
    chosen::exp(x)
}

/// The natural logarithm; NaN for a negative value.
#[inline]
#[must_use]
pub fn ln(x: f64) -> f64 {
    chosen::ln(x)
}

/// `x` to the power `y`, with the special values of IEEE 754.
#[inline]
#[must_use]
pub fn pow(x: f64, y: f64) -> f64 {
    chosen::pow(x, y)
}

/// The sine, in `f32`.
#[inline]
#[must_use]
pub fn sin_f32(x: f32) -> f32 {
    chosen::sin_f32(x)
}

/// The cosine, in `f32`.
#[inline]
#[must_use]
pub fn cos_f32(x: f32) -> f32 {
    chosen::cos_f32(x)
}

/// The sine and the cosine, in `f32`.
#[inline]
#[must_use]
pub fn sin_cos_f32(x: f32) -> (f32, f32) {
    chosen::sin_cos_f32(x)
}

/// The tangent, in `f32`.
#[inline]
#[must_use]
pub fn tan_f32(x: f32) -> f32 {
    chosen::tan_f32(x)
}

/// The arc sine, in `f32`.
#[inline]
#[must_use]
pub fn asin_f32(x: f32) -> f32 {
    chosen::asin_f32(x)
}

/// The arc cosine, in `f32`.
#[inline]
#[must_use]
pub fn acos_f32(x: f32) -> f32 {
    chosen::acos_f32(x)
}

/// The arc tangent, in `f32`.
#[inline]
#[must_use]
pub fn atan_f32(x: f32) -> f32 {
    chosen::atan_f32(x)
}

/// The angle of the point `(x, y)`, in `f32`.
#[inline]
#[must_use]
pub fn atan2_f32(y: f32, x: f32) -> f32 {
    chosen::atan2_f32(y, x)
}

/// The exponential, in `f32`.
#[inline]
#[must_use]
pub fn exp_f32(x: f32) -> f32 {
    chosen::exp_f32(x)
}

/// The natural logarithm, in `f32`.
#[inline]
#[must_use]
pub fn ln_f32(x: f32) -> f32 {
    chosen::ln_f32(x)
}

/// `x` to the power `y`, in `f32`.
#[inline]
#[must_use]
pub fn pow_f32(x: f32, y: f32) -> f32 {
    chosen::pow_f32(x, y)
}
