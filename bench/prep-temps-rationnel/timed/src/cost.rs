//! Part T1, the cost per step: each form of `forms.rs` called on consecutive indices (or
//! instants), on one thread, timed per sample of `calls` calls, the forms of a group taken in
//! turn, in an order drawn anew each round, after warm-up rounds that are not kept.
//!
//! `num` and `den` reach each call through `std::hint::black_box`, and so does the index: in the
//! engine they are settings read while it runs and a counter that moves, never constants the
//! compiler folds, nor a loop it may rewrite as a whole. Every result goes through `black_box`
//! too, so that no call is dropped. The loop alone (`loop_alone`, the same loop returning the
//! index) is timed with the others: what a call costs on top of it.

use crate::forms::{
    NS_PER_SECOND, Rate, reference_integer, reference_integer_inverse, reference_rational,
    reference_rational_den1, reference_rational_den1_inverse, reference_rational_inverse,
};
use crate::params::Reader;
use crate::stats::{Rng, series, tag};
use bench_runner::{DEFAULT_CLOCK_STEP_CHANGES, clock_step_ns};
use serde_json::{Value, json};
use std::hint::black_box;
use std::time::Instant;

/// The families of indices, by the demand's words: consecutive from `k₀` (what a conductor
/// does), and near the end of a day. The third, past 64 bits, is the bench's own, for
/// information: the indices from which `k × 10⁹ × den` no longer fits in 64 bits (from about
/// 3.6 days of images at 60000/1001 and 8.9 days at 24000/1001; at a whole rate, from
/// 1.8 × 10¹⁰ steps, about 4.9 years at 120), where the 128-bit division takes its long path;
/// only the 128-bit forms run there.
pub const FAMILIES: [&str; 3] = ["start", "day_end", "past_64_bits"];

/// One form timed.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
enum Form {
    LoopAlone,
    Integer,
    Rational,
    RationalDen1,
    IntegerInverse,
    RationalInverse,
    RationalDen1Inverse,
}

impl Form {
    /// The name the result writes.
    fn name(self) -> &'static str {
        match self {
            Form::LoopAlone => "loop_alone",
            Form::Integer => "reference_integer",
            Form::Rational => "reference_rational",
            Form::RationalDen1 => "reference_rational_den1",
            Form::IntegerInverse => "reference_integer_inverse",
            Form::RationalInverse => "reference_rational_inverse",
            Form::RationalDen1Inverse => "reference_rational_den1_inverse",
        }
    }

    /// Whether the form takes an instant and gives an index.
    fn is_inverse(self) -> bool {
        matches!(
            self,
            Form::IntegerInverse | Form::RationalInverse | Form::RationalDen1Inverse
        )
    }

    /// Whether the form computes 64-bit products: those must stay under `u64::MAX`.
    fn in_64_bits(self) -> bool {
        matches!(
            self,
            Form::Integer | Form::RationalDen1 | Form::IntegerInverse | Form::RationalDen1Inverse
        )
    }

    /// The forms timed for `rate` in `family`: the whole forms only at a whole rate; past 64
    /// bits, none of the 64-bit forms (their products would wrap).
    fn of(rate: Rate, family: &str) -> Vec<Form> {
        let mut forms = vec![Form::LoopAlone, Form::Rational, Form::RationalInverse];
        if family != FAMILIES[2] {
            forms.extend([Form::RationalDen1, Form::RationalDen1Inverse]);
            if rate.den == 1 {
                forms.extend([Form::Integer, Form::IntegerInverse]);
            }
        }
        forms
    }

    /// The value of the form at index `k` or instant `ns`: what the forms must agree on. `None`
    /// for the loop alone.
    fn value(self, k: u64, ns: u64, rate: Rate) -> Option<u64> {
        match self {
            Form::LoopAlone => None,
            Form::Integer => Some(reference_integer(k, rate)),
            Form::Rational => Some(reference_rational(k, rate)),
            Form::RationalDen1 => Some(reference_rational_den1(k, rate)),
            Form::IntegerInverse => Some(reference_integer_inverse(ns, rate)),
            Form::RationalInverse => Some(reference_rational_inverse(ns, rate)),
            Form::RationalDen1Inverse => Some(reference_rational_den1_inverse(ns, rate)),
        }
    }

    /// The time of one sample, in ns: `span.calls` calls. Each form gets its own copy of the
    /// loop (generic), with the formula inlined as the engine's build would.
    fn time(self, rate: Rate, span: &Span) -> u64 {
        match self {
            Form::LoopAlone => forward(|k, _| k, rate, span),
            Form::Integer => forward(reference_integer, rate, span),
            Form::Rational => forward(reference_rational, rate, span),
            Form::RationalDen1 => forward(reference_rational_den1, rate, span),
            Form::IntegerInverse => inverse(reference_integer_inverse, rate, span),
            Form::RationalInverse => inverse(reference_rational_inverse, rate, span),
            Form::RationalDen1Inverse => inverse(reference_rational_den1_inverse, rate, span),
        }
    }
}

/// The indices and instants a group calls the forms on.
#[derive(Debug, PartialEq, Eq)]
struct Span {
    /// First and last index, both called.
    first: u64,
    last: u64,
    /// Calls per sample: `last − first + 1`.
    calls: u64,
    /// The instant of the first index, where the inverse forms start.
    first_ns: u64,
    /// What the instant given to an inverse form moves by from one call to the next: the period,
    /// floored to the nanosecond, so that the instants walk the same images as the indices.
    stride_ns: u64,
    /// The last instant given to an inverse form.
    last_ns: u64,
}

/// The index of the first image of the day after `day_seconds`: the least `k` whose instant is
/// `day_seconds` or later, `⌈day_seconds × num / den⌉`.
pub fn first_of_next_day(day_seconds: u64, rate: Rate) -> u128 {
    (u128::from(day_seconds) * u128::from(rate.num)).div_ceil(u128::from(rate.den))
}

/// The least index whose product `k × 10⁹ × den` reaches 2⁶⁴.
fn first_past_64_bits(rate: Rate) -> u128 {
    (1u128 << 64).div_ceil(u128::from(NS_PER_SECOND) * u128::from(rate.den))
}

/// The instant of `k`, in 128 bits: checked against 64 bits by the caller.
fn instant_wide(k: u128, rate: Rate) -> u128 {
    k * u128::from(NS_PER_SECOND) * u128::from(rate.den) / u128::from(rate.num)
}

/// The span of `family` at `rate`: `calls` indices from `start_index`, the `calls` indices that
/// end with the first image of the next day (fewer when the day holds fewer), or `calls` indices
/// from the first past 64 bits. Refused when an index or an instant leaves 64 bits.
fn span(
    family: &str,
    rate: Rate,
    start_index: u64,
    day_seconds: u64,
    calls: u64,
) -> Result<Span, String> {
    let calls = u128::from(calls);
    let (first, last) = match family {
        "start" => (u128::from(start_index), u128::from(start_index) + calls - 1),
        "day_end" => {
            let last = first_of_next_day(day_seconds, rate);
            ((last + 1).saturating_sub(calls), last)
        }
        "past_64_bits" => {
            let first = first_past_64_bits(rate);
            (first, first + calls - 1)
        }
        _ => return Err(format!("unknown family '{family}'")),
    };
    let fits = |v: u128, what: &str| {
        u64::try_from(v).map_err(|_| {
            format!(
                "{} {family}: the {what} ({v}) leaves 64 bits; lower the index or the calls",
                rate.text()
            )
        })
    };
    let stride = u128::from(NS_PER_SECOND) * u128::from(rate.den) / u128::from(rate.num);
    if stride == 0 {
        return Err(format!(
            "{}: a period under one nanosecond cannot be timed",
            rate.text()
        ));
    }
    let first_ns = instant_wide(first, rate);
    fits(instant_wide(last, rate), "last instant")?;
    Ok(Span {
        first: fits(first, "first index")?,
        last: fits(last, "last index")?,
        calls: fits(last - first + 1, "count of calls")?,
        first_ns: fits(first_ns, "first instant")?,
        stride_ns: fits(stride, "period")?,
        last_ns: fits(first_ns + (last - first) * stride, "last instant given")?,
    })
}

/// Refused when a 64-bit form of `forms` would wrap on `span`: `last × 10⁹` for the forward
/// ones, `last_ns × num` for the inverse ones.
fn check_64_bits(forms: &[Form], rate: Rate, span: &Span) -> Result<(), String> {
    if !forms.iter().any(|f| f.in_64_bits()) {
        return Ok(());
    }
    let forward = span.last.checked_mul(NS_PER_SECOND);
    let inverse = span.last_ns.checked_mul(u64::from(rate.num));
    if forward.is_none() || inverse.is_none() {
        return Err(format!(
            "{}: the 64-bit forms would wrap from index {} to {}; lower the index",
            rate.text(),
            span.first,
            span.last
        ));
    }
    Ok(())
}

/// Whether every form gives the same value on every call of `span`, forward and inverse apart:
/// the forms timed are the same function. Out of what is timed.
fn agree(forms: &[Form], rate: Rate, span: &Span) -> Result<(), String> {
    for i in 0..span.calls {
        let (k, ns) = (span.first + i, span.first_ns + i * span.stride_ns);
        for inverse in [false, true] {
            let mut values = forms
                .iter()
                .filter(|f| f.is_inverse() == inverse)
                .filter_map(|f| f.value(k, ns, rate).map(|v| (f.name(), v)));
            if let Some((name, value)) = values.next()
                && let Some((other, differs)) = values.find(|(_, v)| *v != value)
            {
                return Err(format!(
                    "{}: {name} gives {value} and {other} gives {differs} at index {k}, \
                     instant {ns}",
                    rate.text()
                ));
            }
        }
    }
    Ok(())
}

/// A duration in whole nanoseconds; past 584 years, the largest.
fn nanos(start: Instant) -> u64 {
    u64::try_from(start.elapsed().as_nanos()).unwrap_or(u64::MAX)
}

/// `span.calls` calls of a forward form, on the indices of `span`.
fn forward(form: impl Fn(u64, Rate) -> u64, rate: Rate, span: &Span) -> u64 {
    let start = Instant::now();
    for k in span.first..=span.last {
        black_box(form(black_box(k), black_box(rate)));
    }
    nanos(start)
}

/// `span.calls` calls of an inverse form, on the instants of `span`.
fn inverse(form: impl Fn(u64, Rate) -> u64, rate: Rate, span: &Span) -> u64 {
    let start = Instant::now();
    let mut ns = span.first_ns;
    for _ in 0..span.calls {
        black_box(form(black_box(ns), black_box(rate)));
        ns += span.stride_ns;
    }
    nanos(start)
}

/// Part T1.
pub fn run(r: &Reader) -> Result<Value, String> {
    let rates = r.rates("rates")?;
    let families = r.texts("families")?;
    let start_index = r.whole("start_index")?;
    let day_seconds = r.whole("day_seconds")?;
    let calls = r.whole("calls")?;
    let samples = r.whole("samples")?;
    let warmup_rounds = r.whole("warmup_rounds")?;
    let seed = r.whole("seed")?;
    if calls == 0 || samples == 0 {
        return Err("calls and samples must be at least 1".into());
    }
    let step =
        clock_step_ns(DEFAULT_CLOCK_STEP_CHANGES).ok_or("the step of the clock cannot be read")?;
    let mut groups = Vec::new();
    for &rate in &rates {
        for family in &families {
            let span = span(family, rate, start_index, day_seconds, calls)?;
            let forms = Form::of(rate, family);
            check_64_bits(&forms, rate, &span)?;
            agree(&forms, rate, &span)?;
            let mut order = Rng::new(seed, tag(&format!("{}/{family}", rate.text())));
            let mut taken: Vec<Vec<f64>> = vec![Vec::new(); forms.len()];
            let warmup = Instant::now();
            let mut warmup_ns = 0;
            for round in 0..warmup_rounds + samples {
                if round == warmup_rounds {
                    warmup_ns = nanos(warmup);
                }
                for i in order.order(forms.len()) {
                    let ns = forms[i].time(rate, &span);
                    if round >= warmup_rounds {
                        taken[i].push(ns as f64 / span.calls as f64);
                    }
                }
            }
            let timed: Vec<Value> = forms
                .iter()
                .zip(&taken)
                .map(|(form, ns)| json!({ "form": form.name(), "ns_per_call": series(ns) }))
                .collect();
            groups.push(json!({
                "rate": rate.text(),
                "num": rate.num,
                "den": rate.den,
                "family": family,
                "first_index": span.first,
                "last_index": span.last,
                "calls": span.calls,
                "first_ns": span.first_ns,
                "stride_ns": span.stride_ns,
                "last_ns": span.last_ns,
                "forms_agree": true,
                "tick_ns_per_call": step / span.calls as f64,
                "warmup_ns": warmup_ns,
                "forms": timed,
            }));
        }
    }
    Ok(json!({
        "clock_step_ns": step,
        "clock_step_changes": DEFAULT_CLOCK_STEP_CHANGES,
        "groups": groups,
    }))
}

#[cfg(test)]
mod tests {
    use super::*;

    const NTSC: Rate = Rate {
        num: 30000,
        den: 1001,
    };
    const GAME: Rate = Rate { num: 120, den: 1 };

    #[test]
    fn the_families_place_their_indices() {
        let start = span("start", GAME, 5, 86_400, 10);
        assert_eq!(
            start.as_ref().map(|s| (s.first, s.last, s.calls)),
            Ok((5, 14, 10))
        );
        // The first image of the next day at 120: 120 × 86 400.
        let end = span("day_end", GAME, 0, 86_400, 10);
        assert_eq!(
            end.as_ref().map(|s| (s.first, s.last)),
            Ok((10_367_991, 10_368_000))
        );
        // At 30000/1001, a day holds 2 589 410.6 images: the next day starts at 2 589 411.
        assert_eq!(first_of_next_day(86_400, NTSC), 2_589_411);
        // A short day holds fewer images than the calls asked: all of them.
        let short = span("day_end", GAME, 0, 1, 1000);
        assert_eq!(short.as_ref().map(|s| (s.first, s.calls)), Ok((0, 121)));
        let Ok(past) = span("past_64_bits", NTSC, 0, 86_400, 3) else {
            panic!("no span past 64 bits")
        };
        assert!(u128::from(past.first) * 1_000_000_000 * 1001 >= 1u128 << 64);
        assert!(u128::from(past.first - 1) * 1_000_000_000 * 1001 < 1u128 << 64);
        assert!(span("other", GAME, 0, 1, 1).is_err());
    }

    #[test]
    fn the_64_bit_forms_are_kept_where_they_cannot_wrap() {
        assert_eq!(
            Form::of(GAME, "start"),
            [
                Form::LoopAlone,
                Form::Rational,
                Form::RationalInverse,
                Form::RationalDen1,
                Form::RationalDen1Inverse,
                Form::Integer,
                Form::IntegerInverse
            ]
        );
        assert!(!Form::of(NTSC, "day_end").contains(&Form::Integer));
        assert!(
            !Form::of(GAME, "past_64_bits")
                .iter()
                .any(|f| f.in_64_bits())
        );
        // 10¹¹ steps at 120: an instant of 8.3 × 10¹⁷ ns fits in 64 bits, `k × 10⁹` does not.
        let Ok(far) = span("start", GAME, 100_000_000_000, 86_400, 2) else {
            panic!("no span far from the start")
        };
        assert!(check_64_bits(&Form::of(GAME, "start"), GAME, &far).is_err());
        assert!(check_64_bits(&Form::of(GAME, "past_64_bits"), GAME, &far).is_ok());
    }

    #[test]
    fn the_forms_of_a_group_agree_and_each_runs() {
        for (rate, family) in [(GAME, "start"), (NTSC, "day_end"), (NTSC, "past_64_bits")] {
            let Ok(s) = span(family, rate, 0, 86_400, 1000) else {
                panic!("no span for {family}")
            };
            assert_eq!(agree(&Form::of(rate, family), rate, &s), Ok(()));
            for form in Form::of(rate, family) {
                form.time(rate, &s);
            }
        }
    }
}
