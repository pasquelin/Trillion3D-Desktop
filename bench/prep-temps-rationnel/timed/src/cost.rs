//! Part T1, the cost per step: each form of `forms.rs` called on consecutive indices (or
//! instants), on one thread, timed per sample of `calls` calls, the forms of a group taken in
//! turn, in an order drawn anew each round, after warm-up rounds that are not kept. Where a
//! group's indices fall, and whether they stay in 64 bits: `span.rs`.
//!
//! `num` and `den` reach each call through `std::hint::black_box`, and so does the index: in the
//! engine they are settings read while it runs and a counter that moves, never constants the
//! compiler folds, nor a loop it may rewrite as a whole. Every result goes through `black_box`
//! too, so that no call is dropped. The loops alone (`loop_alone`, `loop_alone_inverse`: the same
//! loops returning the index or the instant) are timed with the others: what a call costs on top
//! of each.

use crate::fields;
use crate::forms::{
    Rate, reference_integer, reference_integer_inverse, reference_rational,
    reference_rational_den1, reference_rational_den1_inverse, reference_rational_inverse,
};
use crate::params::RateParams;
use crate::span::{Span, span, uses_64_bits};
use crate::stats::{nanos, series, stream, tag};
use bench_runner::{ParamsReader, clock_step_changes, clock_step_or_refusal};
use serde_json::{Value, json};
use std::hint::black_box;
use std::time::Instant;

/// One form timed.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
enum Form {
    LoopAlone,
    LoopAloneInverse,
    Integer,
    Rational,
    RationalDen1,
    IntegerInverse,
    RationalInverse,
    RationalDen1Inverse,
}

impl Form {
    /// Every form, in the order a group lists them.
    const ALL: [Form; 8] = [
        Form::LoopAlone,
        Form::LoopAloneInverse,
        Form::Rational,
        Form::RationalInverse,
        Form::RationalDen1,
        Form::RationalDen1Inverse,
        Form::Integer,
        Form::IntegerInverse,
    ];

    /// The name the result writes.
    fn name(self) -> &'static str {
        match self {
            Form::LoopAlone => "loop_alone",
            Form::LoopAloneInverse => "loop_alone_inverse",
            Form::Integer => fields::REFERENCE_INTEGER,
            Form::Rational => fields::REFERENCE_RATIONAL,
            Form::RationalDen1 => fields::REFERENCE_RATIONAL_DEN1,
            Form::IntegerInverse => "reference_integer_inverse",
            Form::RationalInverse => "reference_rational_inverse",
            Form::RationalDen1Inverse => "reference_rational_den1_inverse",
        }
    }

    /// Whether the form takes an instant and gives an index.
    fn is_inverse(self) -> bool {
        matches!(
            self,
            Form::LoopAloneInverse
                | Form::IntegerInverse
                | Form::RationalInverse
                | Form::RationalDen1Inverse
        )
    }

    /// Whether the form computes 64-bit products at `rate`, which must stay under `u64::MAX`:
    /// the whole forms always (they are only right at a whole rate, which [`uses_64_bits`]
    /// requires), the `den = 1` branch only at `den = 1` (it takes 128 bits otherwise).
    fn in_64_bits(self, rate: Rate) -> bool {
        match self {
            Form::Integer | Form::IntegerInverse => true,
            Form::RationalDen1 | Form::RationalDen1Inverse => rate.den == 1,
            _ => false,
        }
    }

    /// The forms timed for `rate` in `family`: every form that does not compute in 64 bits at
    /// this rate (the loops alone, the 128-bit forms, the `den = 1` branch at `den ≠ 1`); the
    /// others only where 64 bits hold, at a whole rate and short of 64 bits ([`uses_64_bits`]).
    fn of(rate: Rate, family: &str) -> Vec<Form> {
        let room = uses_64_bits(family, rate.den);
        Form::ALL
            .into_iter()
            .filter(|f| room || !f.in_64_bits(rate))
            .collect()
    }

    /// The value of the form at index `k` or instant `ns`: what the forms must agree on. `None`
    /// for the loops alone.
    fn value(self, k: u64, ns: u64, rate: Rate) -> Option<u64> {
        match self {
            Form::LoopAlone | Form::LoopAloneInverse => None,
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
            Form::LoopAloneInverse => inverse(|ns, _| ns, rate, span),
            Form::Integer => forward(reference_integer, rate, span),
            Form::Rational => forward(reference_rational, rate, span),
            Form::RationalDen1 => forward(reference_rational_den1, rate, span),
            Form::IntegerInverse => inverse(reference_integer_inverse, rate, span),
            Form::RationalInverse => inverse(reference_rational_inverse, rate, span),
            Form::RationalDen1Inverse => inverse(reference_rational_den1_inverse, rate, span),
        }
    }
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
pub fn run(r: &ParamsReader) -> Result<Value, String> {
    let rates = r.rates(fields::RATES)?;
    let families = r.texts(fields::FAMILIES)?;
    let start_index = r.whole(fields::START_INDEX)?;
    let day_seconds = r.whole(fields::DAY_SECONDS)?;
    let calls = r.whole(fields::CALLS)?;
    let samples = r.whole(fields::SAMPLES)?;
    let warmup_rounds = r.whole(fields::WARMUP_ROUNDS)?;
    let seed = r.whole(fields::SEED)?;
    if calls == 0 || samples == 0 {
        return Err("calls and samples must be at least 1".into());
    }
    let changes = clock_step_changes()?;
    let step = clock_step_or_refusal(changes)?;
    let mut groups = Vec::new();
    for &rate in &rates {
        for family in &families {
            let span = span(family, rate.num, rate.den, start_index, day_seconds, calls)?;
            let forms = Form::of(rate, family);
            agree(&forms, rate, &span)?;
            let mut order = stream(seed, tag(&format!("{}/{family}", rate.text())));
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
                .map(|(form, ns)| json!({ fields::FORM: form.name(), fields::NS_PER_CALL: series(ns) }))
                .collect();
            let mut group = span.written();
            for (key, value) in [
                (fields::RATE, json!(rate.text())),
                (fields::NUM, json!(rate.num)),
                (fields::DEN, json!(rate.den)),
                (fields::FAMILY, json!(family)),
                ("forms_agree", json!(true)),
                (fields::TICK_NS_PER_CALL, json!(step / span.calls as f64)),
                ("warmup_ns", json!(warmup_ns)),
                (fields::FORMS, json!(timed)),
            ] {
                group[key] = value;
            }
            groups.push(group);
        }
    }
    Ok(json!({
        "clock_step_ns": step,
        "clock_step_changes": changes,
        fields::GROUPS: groups,
    }))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::span::FAMILIES;

    const NTSC: Rate = Rate {
        num: 30000,
        den: 1001,
    };
    const GAME: Rate = Rate { num: 120, den: 1 };

    #[test]
    fn the_64_bit_forms_are_kept_where_they_cannot_wrap() {
        assert_eq!(
            Form::of(GAME, "start"),
            [
                Form::LoopAlone,
                Form::LoopAloneInverse,
                Form::Rational,
                Form::RationalInverse,
                Form::RationalDen1,
                Form::RationalDen1Inverse,
                Form::Integer,
                Form::IntegerInverse
            ]
        );
        assert!(!Form::of(NTSC, "day_end").contains(&Form::Integer));
        // At den ≠ 1, the den = 1 branch takes 128 bits: it runs past 64 bits too.
        assert!(Form::of(NTSC, "past_64_bits").contains(&Form::RationalDen1));
        assert!(!Form::of(GAME, "past_64_bits").contains(&Form::RationalDen1));
        // The placement refuses a span that wraps exactly where a 64-bit form runs.
        for rate in [GAME, NTSC] {
            for family in FAMILIES {
                assert_eq!(
                    Form::of(rate, family).iter().any(|f| f.in_64_bits(rate)),
                    uses_64_bits(family, rate.den),
                    "{} {family}",
                    rate.text()
                );
            }
        }
    }

    #[test]
    fn the_forms_of_a_group_agree_and_each_runs() {
        for (rate, family) in [(GAME, "start"), (NTSC, "day_end"), (NTSC, "past_64_bits")] {
            let Ok(s) = span(family, rate.num, rate.den, 0, 86_400, 1000) else {
                panic!("no span for {family}")
            };
            assert_eq!(agree(&Form::of(rate, family), rate, &s), Ok(()));
            for form in Form::of(rate, family) {
                form.time(rate, &s);
            }
        }
    }
}
