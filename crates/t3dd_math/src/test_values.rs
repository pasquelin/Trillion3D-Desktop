//! Values for the unit tests: drawn by the crate's own generator, the same on every run.

use crate::draw;
use crate::stored::{Quat, Vec3};

/// A source of test values: a key and a running index.
pub(crate) struct TestValues {
    key: u64,
    index: u64,
}

impl TestValues {
    /// A source for one test, named by `key`.
    pub(crate) fn new(key: u64) -> Self {
        Self { key, index: 0 }
    }

    /// A value in `[low, high]`: the draw is in `[0, 1)`, but the rounding of the product and
    /// the sum can reach `high`.
    pub(crate) fn f32_in(&mut self, low: f32, high: f32) -> f32 {
        let bits = draw::word(self.key, 0, self.index);
        self.index += 1;
        // The high half of the word: under 2³², nothing is lost.
        low + (high - low) * draw::unit_f32((bits >> 32) as u32)
    }

    /// A value in `[low, high]`, in `f64`, the rounding able to reach `high` as above.
    pub(crate) fn f64_in(&mut self, low: f64, high: f64) -> f64 {
        let bits = draw::word(self.key, 0, self.index);
        self.index += 1;
        low + (high - low) * draw::unit_f64(bits)
    }

    /// A vector with each axis in `[low, high]`.
    pub(crate) fn vec3_in(&mut self, low: f32, high: f32) -> Vec3 {
        Vec3::new(
            self.f32_in(low, high),
            self.f32_in(low, high),
            self.f32_in(low, high),
        )
    }

    /// A unit quaternion.
    pub(crate) fn rotation(&mut self) -> Quat {
        loop {
            let q = Quat::from_xyzw(
                self.f32_in(-1.0, 1.0),
                self.f32_in(-1.0, 1.0),
                self.f32_in(-1.0, 1.0),
                self.f32_in(-1.0, 1.0),
            );
            if q.length() > 0.1 {
                return q.normalize();
            }
        }
    }
}

/// Whether `a` and `b` are within `tolerance` of each other on every axis.
pub(crate) fn near(a: Vec3, b: Vec3, tolerance: f32) -> bool {
    (a - b).abs().to_array().iter().all(|d| *d <= tolerance)
}
