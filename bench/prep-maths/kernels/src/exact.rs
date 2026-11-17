//! The exactness of each case, measured on the outputs of the largest size, outside any timing.
//!
//! - A double-precision case is compared to the same loop of trillion3d-math in double
//!   precision (the web engine's results): share of elements identical to the bit, largest
//!   gap in units in the last place (ULP), and the largest relative error of an element.
//! - A single-precision case is compared to the double-precision result of trillion3d-math
//!   rounded to `f32` (of glam when trillion3d-math has no such loop): share of elements
//!   identical to the bit, largest relative error of an element.
//! - M9 (`f64` to `f32`) is compared to trillion3d-math to the bit, in ULP of `f32`.
//! - A loop that decides (M6, M7) is compared decision by decision.
//! - A structure-of-arrays case is compared besides to the first glam case of its precision,
//!   its scalar form.
//!
//! Only the references are flattened; a case's outputs are read element by element.

use crate::data::single;
use crate::kernel::{same_bits, values};
use crate::model::{Candidate, Case, Layout, Loop, Precision};
use serde_json::{Value, json};
use std::collections::HashMap;

/// How a case is compared to a reference.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
enum Kind {
    /// To the bit, gaps in ULP of `f32` when `single`, of `f64` otherwise.
    Bits { single: bool },
    /// Against the reference rounded to `f32`.
    Rounded,
    /// Decision by decision.
    Decisions,
}

/// The most numbers an element's output holds (a 4×4 matrix is read as its 12 meaningful
/// ones): the size of the buffer a comparison reads an element into.
const MAX_ITEM: usize = 16;

/// The exactness measures of every case of `lp`, `n` elements each, in the order of `cases`.
pub fn exactness(lp: &Loop, cases: &[Case], n: usize) -> Vec<Vec<Value>> {
    let find = |precision: Precision, candidate: Candidate| {
        cases
            .iter()
            .position(|c| c.precision == precision && c.candidate == candidate)
    };
    let t3d_f64 = find(Precision::F64, Candidate::Trillion3d);
    let plan: Vec<Vec<(usize, Kind)>> = cases
        .iter()
        .enumerate()
        .map(|(i, case)| {
            let mut wanted = Vec::new();
            let main = if lp.decides {
                t3d_f64.map(|r| (r, Kind::Decisions))
            } else {
                match case.precision {
                    Precision::F64 => t3d_f64.map(|r| (r, Kind::Bits { single: false })),
                    Precision::F32 => t3d_f64
                        .or(find(Precision::F64, Candidate::Glam))
                        .map(|r| (r, Kind::Rounded)),
                    Precision::F64ToF32 => find(Precision::F64ToF32, Candidate::Trillion3d)
                        .map(|r| (r, Kind::Bits { single: true })),
                }
            };
            wanted.extend(main);
            if case.layout == Layout::Soa {
                let kind = if lp.decides {
                    Kind::Decisions
                } else {
                    Kind::Bits {
                        single: case.precision.single_output(),
                    }
                };
                wanted.extend(find(case.precision, Candidate::Glam).map(|r| (r, kind)));
            }
            wanted.retain(|(r, _)| *r != i);
            wanted
        })
        .collect();
    let mut references: HashMap<usize, Vec<f64>> = HashMap::new();
    for &(r, _) in plan.iter().flatten() {
        references
            .entry(r)
            // A case not built gives no number: its comparisons then end in an error.
            .or_insert_with(|| {
                cases[r]
                    .kernel
                    .as_deref()
                    .map_or_else(Vec::new, |k| values(k, lp.item_len * n))
            });
    }
    plan.iter()
        .zip(cases)
        .map(|(wanted, case)| {
            // One reading of the case's outputs feeds every comparison it has.
            let mut tallies: Vec<(Tally, &[f64])> = wanted
                .iter()
                .map(|&(r, kind)| (Tally::new(kind, lp.item_len), references[&r].as_slice()))
                .collect();
            if let (false, Some(kernel)) = (tallies.is_empty(), case.kernel.as_deref()) {
                kernel.visit(&mut |numbers| {
                    for (tally, reference) in &mut tallies {
                        tally.feed(numbers, reference);
                    }
                });
            }
            tallies
                .into_iter()
                .zip(wanted)
                .map(|((tally, reference), &(r, _))| {
                    let mut measure = tally.finish(reference.len());
                    measure["against"] = json!(cases[r].id());
                    measure
                })
                .collect()
        })
        .collect()
}

/// A comparison accumulated element by element.
struct Tally {
    kind: Kind,
    item: usize,
    /// Numbers of the reference consumed.
    at: usize,
    elements: usize,
    /// Elements equal to the reference to the bit: for a loop that decides, the agreeing ones
    /// (a decision is written 1 or 0).
    identical: usize,
    positives: usize,
    max_ulp: Option<u64>,
    worst_relative: Option<f64>,
    misaligned: bool,
}

impl Tally {
    fn new(kind: Kind, item: usize) -> Self {
        Tally {
            kind,
            item,
            at: 0,
            elements: 0,
            identical: 0,
            positives: 0,
            max_ulp: Some(0),
            worst_relative: Some(0.0),
            misaligned: item > MAX_ITEM,
        }
    }

    /// The numbers of one output (one element or several), against the reference from where
    /// the last one stopped.
    fn feed(&mut self, numbers: &[f64], reference: &[f64]) {
        if self.misaligned || !numbers.len().is_multiple_of(self.item) {
            self.misaligned = true;
            return;
        }
        let rounded = self.kind == Kind::Rounded;
        let mut buffer = [0.0f64; MAX_ITEM];
        for element in numbers.chunks(self.item) {
            let Some(found) = reference.get(self.at..self.at + self.item) else {
                self.misaligned = true;
                return;
            };
            self.at += self.item;
            self.elements += 1;
            let expected = &mut buffer[..self.item];
            for (e, q) in expected.iter_mut().zip(found) {
                *e = if rounded { single(*q) } else { *q };
            }
            let expected = &*expected;
            if same_bits(element, expected) {
                self.identical += 1;
            }
            match self.kind {
                Kind::Decisions => {
                    self.positives += expected.iter().filter(|v| **v == 1.0).count();
                }
                Kind::Bits { single } => {
                    for (x, y) in element.iter().zip(expected) {
                        self.max_ulp = self
                            .max_ulp
                            .zip(ulps(*x, *y, single))
                            .map(|(a, b)| a.max(b));
                    }
                    self.relative(element, expected);
                }
                Kind::Rounded => self.relative(element, expected),
            }
        }
    }

    fn relative(&mut self, element: &[f64], expected: &[f64]) {
        self.worst_relative = self
            .worst_relative
            .zip(element_relative(element, expected))
            .map(|(a, b)| a.max(b));
    }

    fn finish(self, reference_len: usize) -> Value {
        if self.misaligned || self.at != reference_len {
            return json!({
                "error": format!("{} numbers read against {reference_len}", self.at),
            });
        }
        let share = |count: usize| count as f64 / self.elements.max(1) as f64;
        match self.kind {
            Kind::Decisions => json!({
                "measure": "decisions",
                "elements": self.elements,
                "agreeing_share": share(self.identical),
                "positive_share_of_reference": share(self.positives),
            }),
            Kind::Bits { single } => json!({
                "measure": if single { "bits, f32" } else { "bits, f64" },
                "elements": self.elements,
                "identical_share": share(self.identical),
                "max_ulp": self.max_ulp,
                "max_relative_error": self.worst_relative,
            }),
            Kind::Rounded => json!({
                "measure": "relative error against the reference rounded to f32",
                "elements": self.elements,
                "identical_share": share(self.identical),
                "max_relative_error": self.worst_relative,
            }),
        }
    }
}

/// Units in the last place between `a` and `b`, read in single precision when `single` is
/// set; `None` when one is not finite and they differ.
fn ulps(a: f64, b: f64, single: bool) -> Option<u64> {
    if !a.is_finite() || !b.is_finite() {
        return (a.to_bits() == b.to_bits()).then_some(0);
    }
    // Floats ordered as integers: the negative ones mirrored below zero, `-0` on `+0`.
    let key = |x: f64| -> i64 {
        if single {
            let i = (x as f32).to_bits() as i32;
            i64::from(if i < 0 { i32::MIN.wrapping_sub(i) } else { i })
        } else {
            let i = x.to_bits() as i64;
            if i < 0 { i64::MIN.wrapping_sub(i) } else { i }
        }
    };
    Some(key(a).abs_diff(key(b)))
}

/// The relative error of an element: its largest gap over the largest magnitude of the
/// reference element, so that a component near zero does not inflate it (as it does a gap in
/// ULP). `None` when a number of either is NaN, or the error is not finite.
fn element_relative(element: &[f64], expected: &[f64]) -> Option<f64> {
    if element.iter().chain(expected).any(|v| v.is_nan()) {
        return None;
    }
    let gap = element
        .iter()
        .zip(expected)
        .map(|(p, q)| (p - q).abs())
        .fold(0.0, f64::max);
    let scale = expected.iter().map(|q| q.abs()).fold(0.0, f64::max);
    let error = if gap == 0.0 { 0.0 } else { gap / scale };
    error.is_finite().then_some(error)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn ulps_of_zeros_exponents_signs_and_nan() {
        assert_eq!(ulps(0.0, -0.0, false), Some(0));
        assert_eq!(ulps(0.0, -0.0, true), Some(0));
        // Across a change of exponent: 1 and the float just below it.
        assert_eq!(ulps(1.0, 1.0 - f64::EPSILON / 2.0, false), Some(1));
        assert_eq!(
            ulps(1.0, f64::from(1.0f32 - f32::EPSILON / 2.0), true),
            Some(1)
        );
        // Opposite signs: the smallest subnormals on each side of zero.
        let tiny = f64::from_bits(1);
        assert_eq!(ulps(tiny, -tiny, false), Some(2));
        assert_eq!(ulps(f64::NAN, 1.0, false), None);
        assert_eq!(ulps(f64::NAN, f64::NAN, false), Some(0));
    }

    #[test]
    fn a_nan_is_never_an_exact_result() {
        assert_eq!(element_relative(&[f64::NAN, 1.0], &[1.0, 1.0]), None);
        assert_eq!(element_relative(&[1.0, 1.0], &[f64::NAN, 1.0]), None);
        assert_eq!(element_relative(&[1.0, 2.0], &[1.0, 2.0]), Some(0.0));
        assert_eq!(element_relative(&[1.0, 2.5], &[1.0, 2.0]), Some(0.25));
        assert_eq!(element_relative(&[1.0], &[0.0]), None);
    }

    #[test]
    fn the_identical_share_counts_whole_elements() {
        let mut tally = Tally::new(Kind::Bits { single: false }, 2);
        let reference = [1.0, 2.0, 3.0, 4.0];
        tally.feed(&[1.0, 2.0], &reference);
        tally.feed(&[3.0, 4.5], &reference);
        let measure = tally.finish(reference.len());
        assert_eq!(measure["identical_share"], json!(0.5));
        assert_eq!(measure["elements"], json!(2));
    }

    #[test]
    fn a_short_output_is_an_error_not_a_measure() {
        let mut tally = Tally::new(Kind::Rounded, 1);
        tally.feed(&[1.0], &[1.0, 2.0]);
        assert!(tally.finish(2).get("error").is_some());
    }

    #[test]
    fn decisions_count_agreements() {
        let mut tally = Tally::new(Kind::Decisions, 1);
        tally.feed(&[1.0, 0.0, 1.0, 1.0], &[1.0, 0.0, 0.0, 1.0]);
        let measure = tally.finish(4);
        assert_eq!(measure["agreeing_share"], json!(0.75));
        assert_eq!(measure["positive_share_of_reference"], json!(0.5));
    }

    /// Every loop at 16 elements, every case built and run once: no measure ends in an error,
    /// every case but the references is measured, and a structure-of-arrays form is measured
    /// twice (against trillion3d-math or glam `f64`, and against its scalar form).
    #[test]
    fn exactness_from_end_to_end() {
        use crate::cases::LOOPS;
        use crate::model::{Timed, Want};
        let want = Want {
            timed: Timed::All,
            everything: true,
        };
        for lp in &LOOPS {
            let mut cases = (lp.build)(16, 1, &want);
            for case in &mut cases {
                if let Some(kernel) = case.kernel.as_deref_mut() {
                    kernel.run(1);
                }
            }
            let measures = exactness(lp, &cases, 16);
            for (case, found) in cases.iter().zip(&measures) {
                for measure in found {
                    assert!(measure.get("error").is_none(), "{}: {measure}", case.id());
                }
                // trillion3d-math in f64 is the reference; glam in f64 takes its place where
                // trillion3d-math has no f64 form (M11).
                let has_t3d_f64 = cases
                    .iter()
                    .any(|c| c.candidate == Candidate::Trillion3d && c.precision == Precision::F64);
                let is_main_reference = match (case.candidate, case.precision) {
                    (Candidate::Trillion3d, Precision::F64 | Precision::F64ToF32) => true,
                    (Candidate::Glam, Precision::F64) => !has_t3d_f64,
                    _ => false,
                };
                if case.layout == Layout::Soa {
                    assert_eq!(found.len(), 2, "{}", case.id());
                } else if !is_main_reference {
                    assert!(!found.is_empty(), "{} is not measured", case.id());
                }
            }
        }
    }
}
