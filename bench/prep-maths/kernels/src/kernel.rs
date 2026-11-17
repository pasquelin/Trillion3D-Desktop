//! A timed loop: one pass computes every output of its inputs, already laid out as the
//! candidate wants them. The pass allocates nothing and generates nothing.
//!
//! The barrier against the optimiser is placed once per pass, not per element: the inputs are
//! read through `black_box` at the start of a pass and the outputs handed to `black_box` at its
//! end, so no pass can be merged with another or dropped, while the loop over the elements
//! stays free to be compiled as it would be in an application.

use std::convert::identity;
use std::hint::black_box;

/// One loop of one candidate, ready to be timed.
pub trait Kernel {
    /// Runs `passes` passes over all the elements.
    fn run(&mut self, passes: u64);
    /// Hands each output, in order, flattened in the canonical order of the loop (see
    /// [`Flat`]); an output laid out by structure of arrays holds several elements.
    fn visit(&self, visit: &mut dyn FnMut(&[f64]));
    /// Whether the outputs left by the passes are, bit for bit, those of the loop's function
    /// recomputed now, outside the timed region. The outputs start out wrong in every number by
    /// construction ([`Wrong`]; NaN for a batch): an output no pass wrote fails this check.
    fn check(&self) -> bool;
    /// Bytes of inputs read and of outputs written by one pass.
    fn bytes(&self) -> (usize, usize);
    /// Bytes of the inputs a pass reads that are padding added by a tuple of the bench, not
    /// numbers nor the candidate's own types ([`Packed`]): none, for every case.
    fn padding(&self) -> usize;
}

/// The bytes of an input that carry numbers or a candidate's own type, the padding a tuple of
/// the bench would add left out. A candidate's type counts whole, its own alignment included
/// (a `Vec3A` is 16 bytes for 12 of numbers): it is what the candidate reads.
pub trait Packed {
    const BYTES: usize;
}

macro_rules! packed_whole {
    ($($ty:ty),* $(,)?) => {
        $(impl Packed for $ty {
            const BYTES: usize = size_of::<$ty>();
        })*
    };
}

packed_whole!(
    f32,
    f64,
    u32,
    glam::Vec3,
    glam::Vec3A,
    glam::Vec4,
    glam::DVec3,
    glam::Quat,
    glam::DQuat,
    glam::Mat4,
    glam::DMat4,
    glam::Affine3A,
    glam::DAffine3,
    wide::f32x4,
    wide::f32x8,
    wide::f64x2,
    wide::f64x4,
    ultraviolet::f32x8,
    ultraviolet::Vec3x8,
    ultraviolet::Rotor3x8,
);

impl<T: Packed, const K: usize> Packed for [T; K] {
    const BYTES: usize = K * T::BYTES;
}

impl<A: Packed, B: Packed> Packed for (A, B) {
    const BYTES: usize = A::BYTES + B::BYTES;
}

impl<A: Packed, B: Packed, C: Packed> Packed for (A, B, C) {
    const BYTES: usize = A::BYTES + B::BYTES + C::BYTES;
}

/// The padding of `n` inputs of type `I`.
fn padding_of<I: Packed>(n: usize) -> usize {
    n * (size_of::<I>() - I::BYTES)
}

/// Writes an output in the canonical order of its loop, every number widened to `f64`
/// (exactly: an `f32` widens without rounding).
pub trait Flat {
    /// Appends the numbers of `self` to `out`.
    fn flat(&self, out: &mut Vec<f64>);
}

/// An output differing from `self` in every number: the starting value of an output buffer.
pub trait Wrong {
    fn wrong(&self) -> Self;
}

/// The loop `output[i] = f(&input[i])`.
struct Map<I, O, F> {
    input: Vec<I>,
    output: Vec<O>,
    f: F,
}

/// A kernel computing `f` of each input.
pub fn map<I, O, F>(input: Vec<I>, f: F) -> Box<dyn Kernel>
where
    I: Packed + 'static,
    O: Flat + Wrong + 'static,
    F: Fn(&I) -> O + 'static,
{
    let output = input.iter().map(|x| f(x).wrong()).collect();
    Box::new(Map { input, output, f })
}

impl<I: Packed, O: Flat, F: Fn(&I) -> O> Kernel for Map<I, O, F> {
    fn run(&mut self, passes: u64) {
        for _ in 0..passes {
            let input = black_box(self.input.as_slice());
            for (out, x) in self.output.iter_mut().zip(input) {
                *out = (self.f)(x);
            }
            black_box(self.output.as_mut_slice());
        }
    }

    fn visit(&self, visit: &mut dyn FnMut(&[f64])) {
        visit_outputs(&self.output, visit);
    }

    fn check(&self) -> bool {
        check_outputs(self.input.iter().map(&self.f), &self.output)
    }

    fn bytes(&self) -> (usize, usize) {
        let n = self.output.len();
        (n * size_of::<I>(), n * size_of::<O>())
    }

    fn padding(&self) -> usize {
        padding_of::<I>(self.input.len())
    }
}

/// The loop `output[i] = f(&a[i], &b[i])`, its inputs in two arrays: so that no tuple of the
/// bench adds padding to an element.
struct Map2<A, B, O, F> {
    a: Vec<A>,
    b: Vec<B>,
    output: Vec<O>,
    f: F,
}

/// A kernel computing `f` of each pair of inputs, read from two arrays of the same length.
pub fn map2<A, B, O, F>(a: Vec<A>, b: Vec<B>, f: F) -> Box<dyn Kernel>
where
    A: Packed + 'static,
    B: Packed + 'static,
    O: Flat + Wrong + 'static,
    F: Fn(&A, &B) -> O + 'static,
{
    let output = a.iter().zip(&b).map(|(x, y)| f(x, y).wrong()).collect();
    Box::new(Map2 { a, b, output, f })
}

impl<A: Packed, B: Packed, O: Flat, F: Fn(&A, &B) -> O> Kernel for Map2<A, B, O, F> {
    fn run(&mut self, passes: u64) {
        for _ in 0..passes {
            let (a, b) = black_box((self.a.as_slice(), self.b.as_slice()));
            for ((out, x), y) in self.output.iter_mut().zip(a).zip(b) {
                *out = (self.f)(x, y);
            }
            black_box(self.output.as_mut_slice());
        }
    }

    fn visit(&self, visit: &mut dyn FnMut(&[f64])) {
        visit_outputs(&self.output, visit);
    }

    fn check(&self) -> bool {
        let expected = self.a.iter().zip(&self.b).map(|(x, y)| (self.f)(x, y));
        self.a.len() == self.output.len()
            && self.b.len() == self.output.len()
            && check_outputs(expected, &self.output)
    }

    fn bytes(&self) -> (usize, usize) {
        let n = self.output.len();
        (n * (size_of::<A>() + size_of::<B>()), n * size_of::<O>())
    }

    fn padding(&self) -> usize {
        padding_of::<A>(self.a.len()) + padding_of::<B>(self.b.len())
    }
}

fn visit_outputs<O: Flat>(outputs: &[O], visit: &mut dyn FnMut(&[f64])) {
    let mut numbers = Vec::new();
    for out in outputs {
        numbers.clear();
        out.flat(&mut numbers);
        visit(&numbers);
    }
}

/// Whether `outputs` are, bit for bit, the `expected` ones; element by element, through two
/// small buffers: nothing of the loop's size is built.
fn check_outputs<O: Flat>(expected: impl Iterator<Item = O>, outputs: &[O]) -> bool {
    let (mut want, mut found) = (Vec::new(), Vec::new());
    expected.zip(outputs).all(|(e, out)| {
        want.clear();
        found.clear();
        e.flat(&mut want);
        out.flat(&mut found);
        same_bits(&want, &found)
    })
}

/// The input buffers of a batch function, which a pass reads whole.
pub trait Buffers {
    /// Bytes of every buffer.
    fn bytes(&self) -> usize;
}

impl Buffers for Vec<f64> {
    fn bytes(&self) -> usize {
        self.len() * size_of::<f64>()
    }
}

impl<A: Buffers, B: Buffers> Buffers for (A, B) {
    fn bytes(&self) -> usize {
        self.0.bytes() + self.1.bytes()
    }
}

/// Hands an output buffer to a visitor in the canonical order of the loop.
pub type View = fn(&[f64], &mut dyn FnMut(&[f64]));

/// A loop over whole buffers, for a candidate that offers its own batch function.
struct Batch<I, F> {
    input: I,
    output: Vec<f64>,
    f: F,
    view: View,
}

/// A kernel calling `f(&input, &mut output)` once per pass, `output` of `len` floats, NaN
/// first; `view` reads an output buffer in the canonical order of the loop.
pub fn batch<I, F>(input: I, len: usize, f: F, view: View) -> Box<dyn Kernel>
where
    I: Buffers + 'static,
    F: Fn(&I, &mut [f64]) + 'static,
{
    let output = vec![f64::NAN; len];
    Box::new(Batch {
        input,
        output,
        f,
        view,
    })
}

impl<I: Buffers, F: Fn(&I, &mut [f64])> Kernel for Batch<I, F> {
    fn run(&mut self, passes: u64) {
        for _ in 0..passes {
            let input = black_box(&self.input);
            (self.f)(input, &mut self.output);
            black_box(self.output.as_mut_slice());
        }
    }

    fn visit(&self, visit: &mut dyn FnMut(&[f64])) {
        (self.view)(&self.output, visit);
    }

    fn check(&self) -> bool {
        // The expected buffer starts at zero, the output at NaN: a function that writes nothing
        // leaves them different.
        let mut expected = vec![0.0; self.output.len()];
        (self.f)(&self.input, &mut expected);
        same_bits(&expected, &self.output)
    }

    fn padding(&self) -> usize {
        // Flat buffers of numbers.
        0
    }

    fn bytes(&self) -> (usize, usize) {
        (self.input.bytes(), self.output.len() * size_of::<f64>())
    }
}

/// Whether `a` and `b` hold the same numbers, bit for bit.
pub fn same_bits(a: &[f64], b: &[f64]) -> bool {
    a.len() == b.len() && a.iter().zip(b).all(|(x, y)| x.to_bits() == y.to_bits())
}

/// The numbers of every output of `kernel`, flattened: for a reference only. `len` is how many
/// there are, so that the buffer is allocated once.
pub fn values(kernel: &dyn Kernel, len: usize) -> Vec<f64> {
    let mut all = Vec::with_capacity(len);
    kernel.visit(&mut |numbers| all.extend_from_slice(numbers));
    all
}

// --- Canonical orders and wrong values -----------------------------------------------------

macro_rules! float {
    ($($ty:ty),*) => {
        $(impl Flat for $ty {
            fn flat(&self, out: &mut Vec<f64>) {
                out.push(f64::from(*self));
            }
        }
        impl Wrong for $ty {
            fn wrong(&self) -> Self {
                if self.is_nan() { 0.0 } else { <$ty>::NAN }
            }
        })*
    };
}

float!(f32, f64);

impl Flat for bool {
    fn flat(&self, out: &mut Vec<f64>) {
        out.push(if *self { 1.0 } else { 0.0 });
    }
}

impl Wrong for bool {
    fn wrong(&self) -> Self {
        !*self
    }
}

impl<T: Flat, const K: usize> Flat for [T; K] {
    fn flat(&self, out: &mut Vec<f64>) {
        for item in self {
            item.flat(out);
        }
    }
}

impl<T: Wrong, const K: usize> Wrong for [T; K] {
    fn wrong(&self) -> Self {
        self.each_ref().map(Wrong::wrong)
    }
}

impl<A: Flat, B: Flat> Flat for (A, B) {
    fn flat(&self, out: &mut Vec<f64>) {
        self.0.flat(out);
        self.1.flat(out);
    }
}

impl<A: Wrong, B: Wrong> Wrong for (A, B) {
    fn wrong(&self) -> Self {
        (self.0.wrong(), self.1.wrong())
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

impl<T: Wrong> Wrong for Affine16<T> {
    fn wrong(&self) -> Self {
        Affine16(self.0.wrong())
    }
}

/// A buffer of column-major 4×4 matrices, each handed as [`Affine16`] writes one.
pub fn affine_view(values: &[f64], visit: &mut dyn FnMut(&[f64])) {
    let mut numbers = Vec::with_capacity(AFFINE_NUMBERS);
    for matrix in values.as_chunks::<16>().0 {
        numbers.clear();
        Affine16(*matrix).flat(&mut numbers);
        visit(&numbers);
    }
}

/// The numbers of an affine transform [`Affine16`] writes.
const AFFINE_NUMBERS: usize = 12;

/// A buffer handed as it is.
pub fn plain_view(values: &[f64], visit: &mut dyn FnMut(&[f64])) {
    visit(values);
}

/// glam's types, through their arrays of numbers, read through `$view`: a 4×4 matrix through
/// [`Affine16`], the others as they are.
macro_rules! glam_type {
    ($($ty:ty => $to:ident, $from:ident, $view:path);* $(;)?) => {
        $(impl Flat for $ty {
            fn flat(&self, out: &mut Vec<f64>) {
                $view(self.$to()).flat(out);
            }
        }
        impl Wrong for $ty {
            fn wrong(&self) -> Self {
                <$ty>::$from(&self.$to().wrong())
            }
        })*
    };
}

glam_type!(
    glam::Vec3 => to_array, from_slice, identity;
    glam::Vec3A => to_array, from_slice, identity;
    glam::DVec3 => to_array, from_slice, identity;
    glam::Quat => to_array, from_slice, identity;
    glam::DQuat => to_array, from_slice, identity;
    glam::Affine3A => to_cols_array, from_cols_array, identity;
    glam::DAffine3 => to_cols_array, from_cols_array, identity;
    glam::Mat4 => to_cols_array, from_cols_array, Affine16;
    glam::DMat4 => to_cols_array, from_cols_array, Affine16;
);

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
        }
        impl Wrong for $ty {
            fn wrong(&self) -> Self {
                <$ty>::from(self.to_array().wrong())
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

impl<V: Wrong, const K: usize> Wrong for Soa<V, K> {
    fn wrong(&self) -> Self {
        Soa(self.0.wrong())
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

impl<const L: usize> Wrong for Mask<L> {
    fn wrong(&self) -> Self {
        Mask(!self.0 & ((1u32 << L) - 1))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_map_that_ran_passes_its_check_and_one_that_did_not_fails() {
        let mut kernel = map((0..16).map(|i| i as f32).collect::<Vec<_>>(), |x| x * 2.0);
        assert!(!kernel.check(), "outputs start wrong");
        kernel.run(1);
        assert!(kernel.check());
    }

    #[test]
    fn decisions_start_wrong_too() {
        let mut kernel = map((0..16).collect::<Vec<u32>>(), |x| x % 3 == 0);
        assert!(!kernel.check());
        kernel.run(1);
        assert!(kernel.check());
    }

    #[test]
    fn a_batch_that_writes_nothing_fails_its_check() {
        let lazy = batch(
            vec![1.0f64; 8],
            8,
            |_: &Vec<f64>, _: &mut [f64]| {},
            plain_view,
        );
        assert!(!lazy.check());
        let mut busy = batch(
            vec![1.0f64; 8],
            8,
            |i: &Vec<f64>, o: &mut [f64]| o.copy_from_slice(i),
            plain_view,
        );
        assert!(!busy.check());
        busy.run(1);
        assert!(busy.check());
    }

    #[test]
    fn a_loop_that_writes_only_part_fails_its_check() {
        // Half the outputs written: the other half keeps its first, wrong, value.
        let mut half = batch(
            vec![1.0f64; 8],
            8,
            |i: &Vec<f64>, o: &mut [f64]| o[..4].copy_from_slice(&i[..4]),
            plain_view,
        );
        half.run(1);
        assert!(!half.check());
    }

    #[test]
    fn bytes_count_inputs_and_outputs() {
        let kernel = map2(vec![[0f32; 3]; 10], vec![0f32; 10], |a, b| a[0] + b);
        assert_eq!(kernel.bytes(), (10 * 16, 10 * 4));
    }

    #[test]
    fn wrong_values_differ_in_every_number() {
        fn differs<T: Flat + Wrong>(value: T) {
            let (mut a, mut b) = (Vec::new(), Vec::new());
            value.flat(&mut a);
            value.wrong().flat(&mut b);
            assert!(!a.is_empty() && a.len() == b.len());
            assert!(a.iter().zip(&b).all(|(x, y)| x.to_bits() != y.to_bits()));
        }
        differs(Soa([wide::f32x4::from([1.0, f32::NAN, 0.0, -2.0]); 2]));
        differs(Soa(
            [wide::f32x8::from([1.0, f32::NAN, 0.0, -2.0, 3.0, 4.0, 5.0, 6.0]); 3],
        ));
        differs(Soa([wide::f64x2::from([1.0, f64::NAN]); 3]));
        differs(Soa([wide::f64x4::from([1.0, f64::NAN, 0.0, -2.0]); 3]));
        differs(Soa(
            [ultraviolet::f32x8::from([1.0, f32::NAN, 0.0, -2.0, 3.0, 4.0, 5.0, 6.0]); 3],
        ));
        differs(glam::Vec3::new(1.0, f32::NAN, 0.0));
        differs(glam::Vec3A::new(1.0, 2.0, 3.0));
        differs(glam::DVec3::new(1.0, 2.0, f64::NAN));
        differs(glam::Quat::from_xyzw(0.0, 0.0, 0.0, 1.0));
        differs(glam::DQuat::from_xyzw(0.0, 0.0, 0.0, 1.0));
        differs(glam::Affine3A::IDENTITY);
        differs(glam::DAffine3::IDENTITY);
        differs(glam::Mat4::IDENTITY);
        differs(glam::DMat4::IDENTITY);
        differs(Affine16([1.0f32; 16]));
        differs((true, [1.0f64, 2.0]));
        assert_eq!(Mask::<4>(0b0101).wrong().0, 0b1010);
        assert_eq!(Mask::<8>(0b0101_0101).wrong().0, 0b1010_1010);
    }

    #[test]
    fn a_batch_counts_the_bytes_of_its_buffers() {
        assert_eq!((vec![0.0f64; 3], vec![0.0f64; 5]).bytes(), 64);
        let kernel = batch(
            (vec![0.0f64; 4], vec![0.0f64; 6]),
            2,
            |_: &(Vec<f64>, Vec<f64>), _: &mut [f64]| {},
            plain_view,
        );
        assert_eq!(kernel.bytes(), (80, 16));
        assert_eq!(kernel.padding(), 0);
    }

    #[test]
    fn padding_is_what_a_tuple_adds() {
        assert_eq!(<([f32; 3], [f32; 3])>::BYTES, 24);
        assert_eq!(size_of::<([f32; 3], wide::f32x4)>(), 32);
        assert_eq!(padding_of::<([f32; 3], wide::f32x4)>(2), 2 * (32 - 28));
        assert_eq!(padding_of::<(glam::Vec3A, glam::Vec3A)>(5), 0);
    }
}
