//! A timed loop: one pass computes every output of its inputs, already laid out as the
//! candidate wants them. The pass allocates nothing and generates nothing.
//!
//! The barrier against the optimiser is placed once per pass, not per element: the inputs are
//! read through `black_box` at the start of a pass and the outputs handed to `black_box` at its
//! end, so no pass can be merged with another or dropped, while the loop over the elements
//! stays free to be compiled as it would be in an application.

use std::hint::black_box;

/// One loop of one candidate, ready to be timed.
pub trait Kernel {
    /// Runs `passes` passes over all the elements.
    fn run(&mut self, passes: u64);
    /// The outputs, flattened in the canonical order of the loop (see [`Flat`]).
    fn values(&self) -> Vec<f64>;
    /// Whether the outputs left by the timed passes are, bit for bit, those of the loop's
    /// function recomputed now, outside the timed region. The outputs start out wrong on
    /// purpose (see [`map`]): a pass that wrote nothing fails this check.
    fn check(&self) -> bool;
}

/// Writes an output in the canonical order of its loop, every number widened to `f64`
/// (exactly: an `f32` widens without rounding).
pub trait Flat {
    /// Appends the numbers of `self` to `out`.
    fn flat(&self, out: &mut Vec<f64>);
}

/// The loop `output[i] = f(&input[i])`.
struct Map<I, O, F> {
    input: Vec<I>,
    output: Vec<O>,
    f: F,
}

/// A kernel computing `f` of each input. The output buffer is first filled with the outputs of
/// the inputs shifted by one, so that it holds the expected values only once a pass ran.
pub fn map<I, O, F>(input: Vec<I>, f: F) -> Box<dyn Kernel>
where
    I: 'static,
    O: Flat + 'static,
    F: Fn(&I) -> O + 'static,
{
    let output = input
        .iter()
        .cycle()
        .skip(1)
        .take(input.len())
        .map(&f)
        .collect();
    Box::new(Map { input, output, f })
}

impl<I, O: Flat, F: Fn(&I) -> O> Kernel for Map<I, O, F> {
    fn run(&mut self, passes: u64) {
        for _ in 0..passes {
            let input = black_box(self.input.as_slice());
            for (out, item) in self.output.iter_mut().zip(input) {
                *out = (self.f)(item);
            }
            black_box(self.output.as_mut_slice());
        }
    }

    fn values(&self) -> Vec<f64> {
        let mut values = Vec::new();
        let mut outputs = self.output.iter();
        if let Some(first) = outputs.next() {
            first.flat(&mut values);
            values.reserve(values.len() * outputs.len());
        }
        for out in outputs {
            out.flat(&mut values);
        }
        values
    }

    fn check(&self) -> bool {
        // Element by element, through two small buffers: nothing of the loop's size is built.
        let (mut expected, mut found) = (Vec::new(), Vec::new());
        self.input.iter().zip(&self.output).all(|(item, out)| {
            expected.clear();
            found.clear();
            (self.f)(item).flat(&mut expected);
            out.flat(&mut found);
            same_bits(&expected, &found)
        })
    }
}

/// A loop over whole buffers, for a candidate that offers its own batch function.
struct Batch<I, F> {
    input: I,
    output: Vec<f64>,
    f: F,
    view: fn(&[f64]) -> Vec<f64>,
}

/// A kernel calling `f(&input, &mut output)` once per pass, `output` of `len` floats, zeroed
/// first; `view` turns the output into the canonical order of the loop.
pub fn batch<I, F>(input: I, len: usize, f: F, view: fn(&[f64]) -> Vec<f64>) -> Box<dyn Kernel>
where
    I: 'static,
    F: Fn(&I, &mut [f64]) + 'static,
{
    Box::new(Batch {
        input,
        output: vec![0.0; len],
        f,
        view,
    })
}

impl<I, F: Fn(&I, &mut [f64])> Kernel for Batch<I, F> {
    fn run(&mut self, passes: u64) {
        for _ in 0..passes {
            let input = black_box(&self.input);
            (self.f)(input, &mut self.output);
            black_box(self.output.as_mut_slice());
        }
    }

    fn values(&self) -> Vec<f64> {
        (self.view)(&self.output)
    }

    fn check(&self) -> bool {
        // The whole buffer, not only its view: the same check, and the cells the view leaves
        // out are compared too.
        let mut expected = vec![0.0; self.output.len()];
        (self.f)(&self.input, &mut expected);
        same_bits(&expected, &self.output)
    }
}

/// Whether `a` and `b` hold the same numbers, bit for bit.
fn same_bits(a: &[f64], b: &[f64]) -> bool {
    a.len() == b.len() && a.iter().zip(b).all(|(x, y)| x.to_bits() == y.to_bits())
}

// --- Canonical orders ------------------------------------------------------------------

impl Flat for f32 {
    fn flat(&self, out: &mut Vec<f64>) {
        out.push(f64::from(*self));
    }
}

impl Flat for f64 {
    fn flat(&self, out: &mut Vec<f64>) {
        out.push(*self);
    }
}

impl Flat for bool {
    fn flat(&self, out: &mut Vec<f64>) {
        out.push(if *self { 1.0 } else { 0.0 });
    }
}

impl<T: Flat, const K: usize> Flat for [T; K] {
    fn flat(&self, out: &mut Vec<f64>) {
        for item in self {
            item.flat(out);
        }
    }
}

impl<A: Flat, B: Flat> Flat for (A, B) {
    fn flat(&self, out: &mut Vec<f64>) {
        self.0.flat(out);
        self.1.flat(out);
    }
}

/// A column-major 4×4 matrix of an affine transform, written as its 12 meaningful numbers:
/// the three rows of each of the four columns, as glam's affine types hold them.
pub struct Affine16<T>(pub [T; 16]);

impl<T: Flat> Flat for Affine16<T> {
    fn flat(&self, out: &mut Vec<f64>) {
        for column in 0..4 {
            for row in 0..3 {
                self.0[column * 4 + row].flat(out);
            }
        }
    }
}

/// `values` of a buffer of column-major 4×4 matrices, as [`Affine16`] writes one.
pub fn affine_view(values: &[f64]) -> Vec<f64> {
    let mut out = Vec::with_capacity(values.len() / 16 * 12);
    for matrix in values.as_chunks::<16>().0 {
        Affine16(*matrix).flat(&mut out);
    }
    out
}

/// A buffer read as it is.
pub fn plain_view(values: &[f64]) -> Vec<f64> {
    values.to_vec()
}

macro_rules! flat_glam {
    ($($ty:ty => $to:ident),* $(,)?) => {
        $(impl Flat for $ty {
            fn flat(&self, out: &mut Vec<f64>) {
                self.$to().flat(out);
            }
        })*
    };
}

flat_glam!(
    glam::Vec3 => to_array, glam::Vec3A => to_array, glam::DVec3 => to_array,
    glam::Quat => to_array, glam::DQuat => to_array,
    glam::Affine3A => to_cols_array, glam::DAffine3 => to_cols_array,
);

impl Flat for glam::Mat4 {
    fn flat(&self, out: &mut Vec<f64>) {
        Affine16(self.to_cols_array()).flat(out);
    }
}

impl Flat for glam::DMat4 {
    fn flat(&self, out: &mut Vec<f64>) {
        Affine16(self.to_cols_array()).flat(out);
    }
}

/// The lanes of a SIMD vector, in order.
pub trait Lanes {
    /// One number per lane.
    type Array: AsRef<[f64]>;
    /// Every lane, widened to `f64`.
    fn lanes(&self) -> Self::Array;
}

macro_rules! lanes {
    ($($ty:ty => $count:literal),*) => {
        $(impl Lanes for $ty {
            type Array = [f64; $count];
            fn lanes(&self) -> [f64; $count] {
                self.to_array().map(f64::from)
            }
        })*
    };
}

lanes!(
    wide::f32x4 => 4,
    wide::f32x8 => 8,
    wide::f64x2 => 2,
    wide::f64x4 => 4,
    ultraviolet::f32x8 => 8
);

/// `K` numbers of `L` elements laid out by structure of arrays: written element by element,
/// as the same elements laid out one by one would be.
pub struct Soa<V, const K: usize>(pub [V; K]);

impl<V: Lanes, const K: usize> Flat for Soa<V, K> {
    fn flat(&self, out: &mut Vec<f64>) {
        let columns = self.0.each_ref().map(Lanes::lanes);
        for lane in 0..columns[0].as_ref().len() {
            for column in &columns {
                out.push(column.as_ref()[lane]);
            }
        }
    }
}

/// `L` decisions held as the low bits of a mask, lane 0 first.
pub struct Mask<const L: usize>(pub u32);

impl<const L: usize> Flat for Mask<L> {
    fn flat(&self, out: &mut Vec<f64>) {
        for lane in 0..L {
            (self.0 >> lane & 1 == 1).flat(out);
        }
    }
}
