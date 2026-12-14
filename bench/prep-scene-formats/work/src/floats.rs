//! Q-SC4: writing a float in its shortest form. The standard library, `ryu` and `zmij`: time
//! per value for `f32` and `f64`, exactness of every value written then read back by
//! `str::parse` of the same type, and the time to write the whole TOML file.

use crate::data::{self, Rng, Scene};
use crate::events;
use crate::fields;
use crate::forms;
use bench_runner::timing::{self, Protocol, Timed};
use serde_json::{Value, json};
use std::fmt::{Debug, Display, Write as _};
use std::str::FromStr;

/// How the canonical writer writes a float (design §3.4): called once per value.
pub trait FloatText {
    fn f64(&mut self, out: &mut String, value: f64);
    fn f32(&mut self, out: &mut String, value: f32);
}

/// `write!(out, "{}", x)`. Its text of a whole number has no decimal point (`1` for 1.0),
/// which TOML reads as an integer: the canonical writer adds `.0` then, and so does this one.
pub struct StdDisplay;
/// `write!(out, "{:?}", x)`: always a decimal point or an exponent.
pub struct StdDebug;
pub struct Ryu(pub ryu::Buffer);
pub struct Zmij(pub zmij::Buffer);

fn point_if_whole(out: &mut String, from: usize) {
    if !out.as_bytes()[from..]
        .iter()
        .any(|b| matches!(b, b'.' | b'e' | b'E' | b'i' | b'N'))
    {
        out.push_str(".0");
    }
}

/// `value` written by its standard display, with a point when it is whole: made for each type,
/// so that the measured writing pays no call through a pointer.
fn displayed<T: core::fmt::Display>(out: &mut String, value: T) {
    let from = out.len();
    let _ = write!(out, "{value}");
    point_if_whole(out, from);
}

impl FloatText for StdDisplay {
    fn f64(&mut self, out: &mut String, value: f64) {
        displayed(out, value);
    }
    fn f32(&mut self, out: &mut String, value: f32) {
        displayed(out, value);
    }
}

impl FloatText for StdDebug {
    fn f64(&mut self, out: &mut String, value: f64) {
        let _ = write!(out, "{value:?}");
    }
    fn f32(&mut self, out: &mut String, value: f32) {
        let _ = write!(out, "{value:?}");
    }
}

impl FloatText for Ryu {
    fn f64(&mut self, out: &mut String, value: f64) {
        out.push_str(self.0.format(value));
    }
    fn f32(&mut self, out: &mut String, value: f32) {
        out.push_str(self.0.format(value));
    }
}

impl FloatText for Zmij {
    fn f64(&mut self, out: &mut String, value: f64) {
        out.push_str(self.0.format(value));
    }
    fn f32(&mut self, out: &mut String, value: f32) {
        out.push_str(self.0.format(value));
    }
}

/// The formatters, by name, as the whole-file writer calls them.
pub const WRITERS: [&str; 4] = [
    fields::STD_DISPLAY,
    fields::STD_DEBUG,
    fields::RYU,
    fields::ZMIJ,
];

pub fn writer(name: &str) -> Option<Box<dyn FloatText>> {
    Some(match name {
        fields::STD_DISPLAY => Box::new(StdDisplay),
        fields::STD_DEBUG => Box::new(StdDebug),
        fields::RYU => Box::new(Ryu(ryu::Buffer::new())),
        fields::ZMIJ => Box::new(Zmij(zmij::Buffer::new())),
        _ => return None,
    })
}

/// A float type, as this part needs it.
trait Kind: Copy + Display + Debug + FromStr + ryu::Float + zmij::Float + PartialEq + 'static {
    const NAME: &'static str;
    fn bits(self) -> u64;
    fn is_nan(self) -> bool;
    fn is_finite(self) -> bool;
    /// Any bit pattern (NaN and infinities included).
    fn any(bits: u64) -> Self;
    /// A subnormal of random sign and mantissa (zero mantissa gives a signed zero).
    fn subnormal(bits: u64) -> Self;
    /// A value as the scene holds them.
    fn scene(rng: &mut Rng) -> Self;
    fn specials() -> Vec<Self>;
}

impl Kind for f32 {
    const NAME: &'static str = fields::F32;
    fn bits(self) -> u64 {
        u64::from(self.to_bits())
    }
    fn is_nan(self) -> bool {
        f32::is_nan(self)
    }
    fn is_finite(self) -> bool {
        f32::is_finite(self)
    }
    fn any(bits: u64) -> Self {
        f32::from_bits((bits >> 32) as u32)
    }
    fn subnormal(bits: u64) -> Self {
        f32::from_bits(((bits >> 32) as u32) & 0x807F_FFFF)
    }
    fn scene(rng: &mut Rng) -> Self {
        // As the scene's f32 are: a rotation component or a scale, one in two each.
        if rng.one_in(2) {
            rng.range(data::ROTATION_RANGE.0, data::ROTATION_RANGE.1) as f32
        } else {
            let (low, high) = data::SCALE_RANGE;
            rng.range(f64::from(low), f64::from(high)) as f32
        }
    }
    fn specials() -> Vec<Self> {
        let mut out = vec![
            0.0,
            -0.0,
            1.0,
            -1.0,
            f32::MIN_POSITIVE,
            -f32::MIN_POSITIVE,
            f32::MAX,
            f32::MIN,
            f32::EPSILON,
            f32::from_bits(1),
            f32::from_bits(0x8000_0001),
            f32::from_bits(0x007F_FFFF),
            f32::INFINITY,
            f32::NEG_INFINITY,
            f32::NAN,
            f32::from_bits(0x7FC0_1234),
            f32::from_bits(0xFF80_0001),
        ];
        for v in [f32::MAX, f32::MIN_POSITIVE, 1.0, 0.1] {
            out.extend([v.next_up(), v.next_down()]);
        }
        out
    }
}

impl Kind for f64 {
    const NAME: &'static str = fields::F64;
    fn bits(self) -> u64 {
        self.to_bits()
    }
    fn is_nan(self) -> bool {
        f64::is_nan(self)
    }
    fn is_finite(self) -> bool {
        f64::is_finite(self)
    }
    fn any(bits: u64) -> Self {
        f64::from_bits(bits)
    }
    fn subnormal(bits: u64) -> Self {
        f64::from_bits(bits & 0x800F_FFFF_FFFF_FFFF)
    }
    fn scene(rng: &mut Rng) -> Self {
        // As the scene's f64 are: a position component.
        rng.range(-data::POSITION_RANGE, data::POSITION_RANGE)
    }
    fn specials() -> Vec<Self> {
        let mut out = vec![
            0.0,
            -0.0,
            1.0,
            -1.0,
            f64::MIN_POSITIVE,
            -f64::MIN_POSITIVE,
            f64::MAX,
            f64::MIN,
            f64::EPSILON,
            f64::from_bits(1),
            f64::from_bits(0x8000_0000_0000_0001),
            f64::from_bits(0x000F_FFFF_FFFF_FFFF),
            f64::INFINITY,
            f64::NEG_INFINITY,
            f64::NAN,
            f64::from_bits(0x7FF8_0000_0000_1234),
            f64::from_bits(0xFFF0_0000_0000_0001),
        ];
        for v in [f64::MAX, f64::MIN_POSITIVE, 1.0, 0.1] {
            out.extend([v.next_up(), v.next_down()]);
        }
        out
    }
}

/// Shares of the exactness set, in percent, after the special values (the demand names the
/// kinds, not their shares): any bit pattern, 70 %; subnormals, 20 %; values as the scene holds
/// them, the rest. Written once here; the result quotes them.
const ANY_PERCENT: u64 = 70;
const SUBNORMAL_PERCENT: u64 = 20;

fn exactness_set<T: Kind>(count: usize, seed: u64) -> Vec<T> {
    let mut rng = Rng::new(seed, &format!("exactness {}", T::NAME));
    let mut out = T::specials();
    out.truncate(count);
    while out.len() < count {
        let pick = rng.next_u64() % bench_runner::WHOLE_PERCENT;
        let bits = rng.next_u64();
        out.push(if pick < ANY_PERCENT {
            T::any(bits)
        } else if pick < ANY_PERCENT + SUBNORMAL_PERCENT {
            T::subnormal(bits)
        } else {
            T::scene(&mut rng)
        });
    }
    out
}

/// The timing sets: values as the scene holds them, and finite values of any bit pattern.
fn timing_sets<T: Kind>(count: usize, seed: u64) -> [(&'static str, Vec<T>); 2] {
    let mut rng = Rng::new(seed, &format!("timing {}", T::NAME));
    let scene = (0..count).map(|_| T::scene(&mut rng)).collect();
    let mut any = Vec::with_capacity(count);
    while any.len() < count {
        let v = T::any(rng.next_u64());
        if v.is_finite() {
            any.push(v);
        }
    }
    [(fields::SCENE, scene), (fields::ANY_FINITE, any)]
}

/// Whether `text` is a TOML 1.1 float as written: sign, digits without leading zero, a
/// fraction or an exponent (or both); or `inf`, `nan` with an optional sign.
pub fn toml_float(text: &str) -> bool {
    let body = text.strip_prefix(['+', '-']).unwrap_or(text);
    if body == "inf" || body == "nan" {
        return true;
    }
    let (mantissa, exponent) = match body.find(['e', 'E']) {
        Some(at) => (&body[..at], Some(&body[at + 1..])),
        None => (body, None),
    };
    let (whole, fraction) = match mantissa.split_once('.') {
        Some((w, f)) => (w, Some(f)),
        None => (mantissa, None),
    };
    let digits = |s: &str| !s.is_empty() && s.bytes().all(|b| b.is_ascii_digit());
    let whole_ok = digits(whole) && (whole == "0" || !whole.starts_with('0'));
    let fraction_ok = fraction.is_none_or(digits);
    let exponent_ok = exponent.is_none_or(|e| digits(e.strip_prefix(['+', '-']).unwrap_or(e)));
    whole_ok && fraction_ok && exponent_ok && (fraction.is_some() || exponent.is_some())
}

/// Raw formatting of one value, as a candidate gives it (no `.0` added): what the timing and
/// the exactness measure.
fn format_one<T: Kind>(
    name: &str,
    value: T,
    out: &mut String,
    r: &mut ryu::Buffer,
    z: &mut zmij::Buffer,
) {
    match name {
        fields::STD_DISPLAY => {
            let _ = write!(out, "{value}");
        }
        fields::STD_DEBUG => {
            let _ = write!(out, "{value:?}");
        }
        fields::RYU => out.push_str(r.format(value)),
        _ => out.push_str(z.format(value)),
    }
}

/// One pass of a formatter over `values`, monomorphic so that the dispatch on the name is not
/// in the loop.
fn pass<T: Kind>(name: &str, values: &[T], out: &mut String) -> usize {
    out.clear();
    match name {
        fields::STD_DISPLAY => values.iter().for_each(|v| {
            let _ = write!(out, "{v}");
            out.push('\n');
        }),
        fields::STD_DEBUG => values.iter().for_each(|v| {
            let _ = write!(out, "{v:?}");
            out.push('\n');
        }),
        fields::RYU => {
            let mut buffer = ryu::Buffer::new();
            values.iter().for_each(|&v| {
                out.push_str(buffer.format(v));
                out.push('\n');
            });
        }
        _ => {
            let mut buffer = zmij::Buffer::new();
            values.iter().for_each(|&v| {
                out.push_str(buffer.format(v));
                out.push('\n');
            });
        }
    }
    std::hint::black_box(out.len())
}

fn exactness<T: Kind>(name: &str, values: &[T]) -> Value {
    let (mut r, mut z) = (ryu::Buffer::new(), zmij::Buffer::new());
    let mut text = String::with_capacity(400);
    let (mut exact, mut nans, mut nan_kept, mut payload_lost) = (0u64, 0u64, 0u64, 0u64);
    let (mut wrong, mut not_toml) = (0u64, 0u64);
    let (mut wrong_examples, mut not_toml_examples) = (Vec::new(), Vec::new());
    for &v in values {
        text.clear();
        format_one(name, v, &mut text, &mut r, &mut z);
        if !toml_float(&text) {
            not_toml += 1;
            if not_toml_examples.len() < 5 {
                not_toml_examples.push(json!({ "bits": format!("{:#x}", v.bits()), "text": text }));
            }
        }
        let back = text.parse::<T>().ok();
        if v.is_nan() {
            nans += 1;
            if let Some(b) = back.filter(|b| b.is_nan()) {
                nan_kept += 1;
                if b.bits() != v.bits() {
                    payload_lost += 1;
                }
                continue;
            }
        } else if back.is_some_and(|b| b.bits() == v.bits()) {
            exact += 1;
            continue;
        }
        wrong += 1;
        if wrong_examples.len() < 5 {
            wrong_examples.push(json!({ "bits": format!("{:#x}", v.bits()), "text": text }));
        }
    }
    json!({
        fields::FORMATTER: name,
        fields::TYPE: T::NAME,
        "values": values.len(),
        "read_back_to_the_bit": exact,
        fields::NOT_READ_BACK: wrong,
        "not_read_back_examples": wrong_examples,
        "nan": nans,
        "nan_read_as_nan": nan_kept,
        "nan_payload_lost": payload_lost,
        // Texts that are not a TOML float as written (`1` for 1.0, `NaN`): the canonical
        // writer has to mend them.
        "not_a_toml_float": not_toml,
        "not_a_toml_float_examples": not_toml_examples,
    })
}

fn per_value<T: Kind>(
    count: usize,
    seed: u64,
    p: Protocol,
    out: &mut Vec<Value>,
) -> Result<(), String> {
    let sets = timing_sets::<T>(count, seed);
    let mut buffers: Vec<String> = (0..sets.len() * WRITERS.len())
        .map(|_| String::with_capacity(count * 32))
        .collect();
    let pairs = sets
        .iter()
        .flat_map(|(set, values)| WRITERS.map(move |name| (*set, values.as_slice(), name)));
    let mut cases = Vec::new();
    for ((set, values, name), buffer) in pairs.zip(buffers.iter_mut()) {
        cases.push(Timed::new(format!("{}/{set}/{name}", T::NAME), move || {
            if pass(name, values, buffer) == 0 {
                return Err("nothing written".into());
            }
            Ok(())
        }));
    }
    for mut timing in timing::measure(
        crate::PROGRAM,
        &mut cases,
        p,
        &format!("floats {}", T::NAME),
    )? {
        timing[fields::VALUES_PER_PASS] = json!(count);
        out.push(timing);
    }
    Ok(())
}

/// The part Q-SC4 of the demand, without the whole file: time per value, then exactness.
pub fn floats(
    timing_values: usize,
    exact_values: usize,
    seed: u64,
    p: Protocol,
) -> Result<Value, String> {
    let mut timings = Vec::new();
    per_value::<f32>(timing_values, seed, p, &mut timings)?;
    per_value::<f64>(timing_values, seed, p, &mut timings)?;
    let mut exact = Vec::new();
    let narrow = exactness_set::<f32>(exact_values, seed);
    for name in WRITERS {
        bench_runner::say!("exactness f32 {name}");
        exact.push(exactness(name, &narrow));
    }
    drop(narrow);
    let wide = exactness_set::<f64>(exact_values, seed);
    for name in WRITERS {
        bench_runner::say!("exactness f64 {name}");
        exact.push(exactness(name, &wide));
    }
    Ok(json!({
        "protocol": p.to_json(),
        fields::TIMING_VALUES: timing_values,
        fields::TIMING_SETS: {
            fields::SCENE: format!(
                "f32: one in two a rotation component uniform in [{}, {}), else a scale uniform in [{}, {}); f64: a position component uniform in [-{p}, {p})",
                data::ROTATION_RANGE.0,
                data::ROTATION_RANGE.1,
                data::SCALE_RANGE.0,
                data::SCALE_RANGE.1,
                p = data::POSITION_RANGE,
            ),
            fields::ANY_FINITE: "uniform over the bit patterns, non-finite values drawn again",
        },
        fields::EXACTNESS_SET: {
            "values_per_type": exact_values,
            "special_values_first": "zeros of both signs, ±1, smallest normal, largest finite, epsilon, smallest and largest subnormal, infinities, NaN with and without payload, the neighbours of MAX, MIN_POSITIVE, 1 and 0.1",
            "then_percent": { "any_bit_pattern": ANY_PERCENT, "subnormal": SUBNORMAL_PERCENT, fields::SCENE: bench_runner::WHOLE_PERCENT - ANY_PERCENT - SUBNORMAL_PERCENT },
            "read_back_by": "str::parse of the same type",
        },
        fields::TIMINGS: timings,
        fields::EXACTNESS: exact,
    }))
}

/// The whole TOML file of `scene`, written by each formatter: time per file, then each file
/// read back by toml_parser against the expected checksum.
pub fn whole_file(scene: &Scene, p: Protocol) -> Result<Value, String> {
    let order = scene.by_id();
    let expected = scene.checksum();
    let mut outputs: Vec<String> = WRITERS.iter().map(|_| String::new()).collect();
    let mut cases = Vec::new();
    for (name, out) in WRITERS.iter().zip(outputs.iter_mut()) {
        let mut floats = writer(name).ok_or("unknown formatter")?;
        let order = &order;
        cases.push(Timed::new(forms::toml_file_case(name), move || {
            out.clear();
            data::write_toml(scene, order, None, floats.as_mut(), out);
            Ok(())
        }));
    }
    let timings = timing::measure(crate::PROGRAM, &mut cases, p, "whole file")?;
    drop(cases);
    let reference = WRITERS
        .iter()
        .position(|n| *n == fields::STD_DEBUG)
        .and_then(|k| outputs.get(k));
    let mut files = Vec::new();
    for ((name, out), mut timing) in WRITERS.iter().zip(&outputs).zip(timings) {
        let read = events::read_whole(out, events::Form::Direct);
        if let Some(problem) = read.differs(&expected, &format!("the file written by {name}")) {
            return Err(problem);
        }
        timing[fields::BYTES] = json!(out.len());
        timing[fields::SAME_BYTES_AS_STD_DEBUG] = json!(reference == Some(out));
        files.push(timing);
    }
    Ok(json!({
        "protocol": p.to_json(),
        fields::OBJECTS: scene.objects.len(),
        "expected_checksum": expected.to_json(),
        fields::READ_BACK: "each file read by toml_parser (direct form): checksum equal to the expected one",
        fields::TIMINGS: files,
    }))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn toml_floats_are_recognised() {
        for good in [
            "1.0", "-0.0", "1e30", "1.5E-7", "inf", "-nan", "+1.25", "0.5",
        ] {
            assert!(toml_float(good), "{good}");
        }
        for bad in ["1", "NaN", "01.5", "1.", ".5", "1e", "infinity", ""] {
            assert!(!toml_float(bad), "{bad}");
        }
    }

    #[test]
    fn every_writer_reads_back_a_few_values() {
        let (mut r, mut z) = (ryu::Buffer::new(), zmij::Buffer::new());
        for name in WRITERS {
            for v in f64::specials().into_iter().filter(|v| !v.is_nan()) {
                let mut text = String::new();
                format_one(name, v, &mut text, &mut r, &mut z);
                assert_eq!(
                    text.parse::<f64>().map(f64::to_bits),
                    Ok(v.to_bits()),
                    "{name} {text}"
                );
            }
        }
        let mut whole = String::new();
        StdDisplay.f64(&mut whole, 1.0);
        assert_eq!(whole, "1.0");
    }
}
