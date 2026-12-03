//! Under the `deterministic` feature, the cross product of [`Vec3A`](t3dd_math::Vec3A) rounds
//! each product, then subtracts, in the order its documentation gives: no fused multiply-add,
//! whatever the machine offers. It is compared, bit for bit, with its formula written out here
//! in scalar code, on values drawn by the crate's counter-based generator. The test compares
//! with a formula, not with values written on one machine, so it holds as it is on every
//! architecture.
#![cfg(feature = "deterministic")]

use t3dd_math::{AXES, Vec3, draw};

/// The key of the drawn inputs.
const INPUT_KEY: u64 = 0xF1BE_D0DE;

/// How many cross products are compared.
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
