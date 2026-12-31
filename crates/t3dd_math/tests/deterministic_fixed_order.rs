//! Under the `deterministic` feature, the cross product of [`Vec3A`](t3dd_math::Vec3A) and the
//! inverse of [`Affine`] round each product, then add or subtract, in the order their
//! documentation gives: no fused multiply-add, whatever the machine offers. Each is compared,
//! bit for bit, with its formula written out here in scalar code, on values drawn by the crate's
//! counter-based generator. The test compares with a formula, not with values written on one
//! machine, so it holds as it is on every architecture.
#![cfg(feature = "deterministic")]

use t3dd_math::{AFFINE_TERMS, AXES, Affine, Mat3, Vec3, draw};

/// The key of the drawn inputs.
const INPUT_KEY: u64 = 0xF1BE_D0DE;

/// How many cross products, and how many inverses, are compared.
const DRAWS: usize = 20_000;

/// The drawn values lie in `[-REACH, REACH)`.
const REACH: f32 = 100.0;

/// Values drawn in `[-REACH, REACH)`, one block of the generator after the other.
struct Drawn {
    counter: u128,
    block: [u32; draw::BLOCK_WORDS],
    used: usize,
}

impl Drawn {
    fn new() -> Self {
        Self {
            counter: 0,
            block: [0; draw::BLOCK_WORDS],
            used: draw::BLOCK_WORDS,
        }
    }

    fn value(&mut self) -> f32 {
        if self.used == draw::BLOCK_WORDS {
            self.counter += 1;
            self.block = draw::block(INPUT_KEY, self.counter);
            self.used = 0;
        }
        let bits = self.block[self.used];
        self.used += 1;
        -REACH + (REACH + REACH) * draw::unit_f32(bits)
    }

    fn values<const N: usize>(&mut self) -> [f32; N] {
        core::array::from_fn(|_| self.value())
    }
}

/// `a × b`: each product rounded, then the difference.
fn cross_formula(a: [f32; AXES], b: [f32; AXES]) -> [f32; AXES] {
    [
        a[1] * b[2] - a[2] * b[1],
        a[2] * b[0] - a[0] * b[2],
        a[0] * b[1] - a[1] * b[0],
    ]
}

/// The inverse of the transform whose twelve values are `m` (three columns of the linear part,
/// then the translation). The rows of the inverse of the linear part are the cross products of
/// its columns `y × z`, `z × x`, `x × y`, each scaled by the inverse of the determinant
/// `(x₀·r₀ + x₁·r₁) + x₂·r₂`, `r` the first of them; the translation is the opposite of the
/// old one through the new linear part, `(c₀·t₀ + c₁·t₁) + c₂·t₂`.
fn inverse_formula(m: [f32; AFFINE_TERMS]) -> [f32; AFFINE_TERMS] {
    let x = [m[0], m[1], m[2]];
    let y = [m[3], m[4], m[5]];
    let z = [m[6], m[7], m[8]];
    let t = [m[9], m[10], m[11]];
    let rows = [
        cross_formula(y, z),
        cross_formula(z, x),
        cross_formula(x, y),
    ];
    let determinant = x[0] * rows[0][0] + x[1] * rows[0][1] + x[2] * rows[0][2];
    let scale = 1.0 / determinant;
    let rows = rows.map(|row| row.map(|value| value * scale));
    let moved = rows.map(|row| -(row[0] * t[0] + row[1] * t[1] + row[2] * t[2]));
    [
        rows[0][0], rows[1][0], rows[2][0], rows[0][1], rows[1][1], rows[2][1], rows[0][2],
        rows[1][2], rows[2][2], moved[0], moved[1], moved[2],
    ]
}

/// Whether `a` and `b` are the same bits; any NaN matches any NaN.
fn same_bits(a: f32, b: f32) -> bool {
    a.to_bits() == b.to_bits() || (a.is_nan() && b.is_nan())
}

#[test]
fn cross_rounds_each_product_in_order() {
    let mut drawn = Drawn::new();
    let mut differing = 0;
    let mut first = None;
    for _ in 0..DRAWS {
        let (a, b) = (drawn.values::<AXES>(), drawn.values::<AXES>());
        let got = Vec3::from_array(a)
            .to_aligned()
            .cross(Vec3::from_array(b).to_aligned())
            .store()
            .to_array();
        let want = cross_formula(a, b);
        if !got.iter().zip(&want).all(|(g, w)| same_bits(*g, *w)) {
            differing += 1;
            first.get_or_insert((a, b, got, want));
        }
    }
    assert_eq!(
        differing, 0,
        "{differing} of {DRAWS} cross products differ from the formula; the first: {first:?}"
    );
}

#[test]
fn inverse_rounds_each_product_in_order() {
    let mut drawn = Drawn::new();
    let mut differing = 0;
    let mut first = None;
    for _ in 0..DRAWS {
        let m = drawn.values::<AFFINE_TERMS>();
        let affine = Affine::from_cols_array(m);
        let got = affine.inverse().to_cols_array();
        let want = inverse_formula(m);
        if !got.iter().zip(&want).all(|(g, w)| same_bits(*g, *w)) {
            differing += 1;
            first.get_or_insert((m, got, want));
            continue;
        }
        // Judged only where the inverse matches the formula: a wrong inverse is reported by
        // the count below, never under the name of `try_inverse`.
        assert_eq!(
            affine.try_inverse().map(Affine::to_cols_array),
            want.iter().all(|v| v.is_finite()).then_some(got),
            "try_inverse says whether the inverse is finite"
        );
    }
    assert_eq!(
        differing, 0,
        "{differing} of {DRAWS} inverses differ from the formula; the first: {first:?}"
    );
}

#[test]
fn inverse_of_a_flat_transform_is_not_finite() {
    let flat = Affine::from_mat3_translation(
        Mat3::from_cols(Vec3::X, Vec3::Y, Vec3::ZERO),
        Vec3::new(1.0, 2.0, 3.0),
    );
    assert!(!flat.inverse().to_cols_array().iter().all(|v| v.is_finite()));
    assert_eq!(
        flat.try_inverse(),
        None,
        "try_inverse says whether the inverse is finite"
    );
}
