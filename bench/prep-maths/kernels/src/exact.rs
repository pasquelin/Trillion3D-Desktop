//! The exactness of each case, measured on the outputs of the largest size, outside any timing.
//!
//! - A double-precision case is compared to the same loop of trillion3d-math in double
//!   precision (the web engine's results): share of elements identical to the bit, largest
//!   gap in units in the last place (ULP), and the largest relative error of an element.
//! - A single-precision case is compared to the double-precision result of trillion3d-math
//!   rounded to `f32` (of glam when trillion3d-math has no such loop): share of elements
//!   identical to the bit, largest relative error of an element.
//! - A loop that decides (M6, M7) is compared decision by decision.
//! - A structure-of-arrays case is compared besides to the first glam case of its precision,
//!   its scalar form.

use crate::cases::{Case, GLAM, T3D, decides, item_len};
use crate::data::single;
use serde_json::{Value, json};

/// The exactness measures of every case, in the order of `cases`; `values` are their outputs.
pub fn exactness(cases: &[Case], values: &[Vec<f64>]) -> Vec<Vec<Value>> {
    let find = |op: &str, precision: &str, candidate: &str| {
        cases
            .iter()
            .position(|c| c.op == op && c.precision == precision && c.candidate == candidate)
    };
    let bits_f64: Measure = |a, r, item| bits(a, r, item, false);
    let bits_f32: Measure = |a, r, item| bits(a, r, item, true);
    cases
        .iter()
        .enumerate()
        .map(|(i, case)| {
            let (op, item) = (case.op, item_len(case.op));
            let mut found = Vec::new();
            let mut against = |reference: Option<usize>, how: Measure| {
                if let Some(r) = reference.filter(|&r| r != i) {
                    let (a, b) = (&values[i], &values[r]);
                    let mut measure = if a.len() == b.len() {
                        how(a, b, item)
                    } else {
                        json!({ "error": format!("{} outputs against {}", a.len(), b.len()) })
                    };
                    measure["against"] = json!(cases[r].id());
                    found.push(measure);
                }
            };
            if decides(op) {
                against(find(op, "f64", T3D), decisions);
            } else {
                match case.precision {
                    "f64" if case.candidate != T3D => against(find(op, "f64", T3D), bits_f64),
                    "f32" => against(
                        find(op, "f64", T3D).or(find(op, "f64", GLAM)),
                        relative_to_rounded,
                    ),
                    "f64-to-f32" if case.candidate != T3D => {
                        against(find(op, case.precision, T3D), bits_f32)
                    }
                    _ => {}
                }
            }
            if case.soa() {
                let scalar = find(op, case.precision, GLAM);
                match (decides(op), case.precision) {
                    (true, _) => against(scalar, decisions),
                    (false, "f64") => against(scalar, bits_f64),
                    _ => against(scalar, bits_f32),
                }
            }
            found
        })
        .collect()
}

/// A comparison of a case's outputs `a` with a reference's `r`, of the same length, `item`
/// numbers per element.
type Measure = fn(&[f64], &[f64], usize) -> Value;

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

/// The reference as it is.
fn exactly(value: f64) -> f64 {
    value
}

/// The share of elements of `a` identical to the bit to those of `r`, each number of `r` read
/// through `reference`.
fn identical_share(a: &[f64], r: &[f64], item: usize, reference: fn(f64) -> f64) -> f64 {
    let items = a.chunks(item).zip(r.chunks(item));
    let same = items
        .filter(|(x, y)| {
            x.iter()
                .zip(*y)
                .all(|(p, q)| p.to_bits() == reference(*q).to_bits())
        })
        .count();
    same as f64 / (a.len() / item).max(1) as f64
}

fn bits(a: &[f64], r: &[f64], item: usize, single: bool) -> Value {
    let max_ulp = a.iter().zip(r).try_fold(0, |worst, (x, y)| {
        ulps(*x, *y, single).map(|g| g.max(worst))
    });
    json!({
        "measure": if single { "bits, f32" } else { "bits, f64" },
        "elements": a.len() / item,
        "identical_share": identical_share(a, r, item, exactly),
        "max_ulp": max_ulp,
        "max_relative_error": worst_relative(a, r, item, exactly),
    })
}

/// The largest relative error of an element: its largest gap over the largest magnitude of the
/// reference element, so that a component near zero does not inflate it (as it does a gap in
/// ULP); each number of `r` read through `reference`. `None` when an error is not finite.
fn worst_relative(a: &[f64], r: &[f64], item: usize, reference: fn(f64) -> f64) -> Option<f64> {
    let mut worst = 0.0f64;
    for (x, y) in a.chunks(item).zip(r.chunks(item)) {
        let gap = x
            .iter()
            .zip(y)
            .map(|(p, q)| (p - reference(*q)).abs())
            .fold(0.0, f64::max);
        let scale = y.iter().map(|q| reference(*q).abs()).fold(0.0, f64::max);
        let error = if gap == 0.0 { 0.0 } else { gap / scale };
        if !error.is_finite() {
            return None;
        }
        worst = worst.max(error);
    }
    Some(worst)
}

/// Against the reference rounded to `f32`, rounded as it is read: no copy of it is made.
fn relative_to_rounded(a: &[f64], r: &[f64], item: usize) -> Value {
    json!({
        "measure": "relative error against the reference rounded to f32",
        "elements": a.len() / item,
        "identical_share": identical_share(a, r, item, single),
        "max_relative_error": worst_relative(a, r, item, single),
    })
}

fn decisions(a: &[f64], r: &[f64], _item: usize) -> Value {
    let agree = a.iter().zip(r).filter(|(x, y)| x == y).count();
    json!({
        "measure": "decisions",
        "elements": a.len(),
        "agreeing_share": agree as f64 / a.len().max(1) as f64,
        "positive_share_of_reference": r.iter().filter(|v| **v == 1.0).count() as f64 / r.len().max(1) as f64,
    })
}
