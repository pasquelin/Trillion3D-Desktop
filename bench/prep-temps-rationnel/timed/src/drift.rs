//! Part T2, the drift over a day. For the rational form: every index of a day and the first
//! image of the next one, each instant checked by a test of the rounding that does not use the
//! formula (`instant × num ≤ k × 10⁹ × den < (instant + 1) × num`, in 128 bits), against the
//! floor of the exact fraction computed by another road (the instant the design defines), and
//! through the inverse (`index_at`). For the
//! witnesses (what a rational rate avoids): their drift in images and in nanoseconds at each
//! checkpoint. Counts, not times: nothing here is timed.

use crate::fields;
use crate::forms::{Rate, reference_rational, reference_rational_inverse};
use crate::params::RateParams;
use crate::span::first_of_next_day;
use bench_runner::NANOS_PER_SECOND;
use bench_runner::ParamsReader;
use serde_json::{Value, json};

/// Whether `instant` is the floor of `k × 10⁹ × den / num`, by the test of the demand:
/// `instant × num ≤ k × 10⁹ × den < (instant + 1) × num`, in 128 bits.
fn is_floor(instant: u64, k: u64, rate: Rate) -> bool {
    let num = u128::from(rate.num);
    let scaled = u128::from(k) * u128::from(NANOS_PER_SECOND) * u128::from(rate.den);
    u128::from(instant) * num <= scaled && scaled < (u128::from(instant) + 1) * num
}

/// The floor of `k × 10⁹ × den / num` by another road than the form: `k = q × num + r`, so the
/// fraction is `q × 10⁹ × den` plus `r × 10⁹ × den / num`, whose floor alone is taken.
fn floor_by_parts(k: u64, rate: Rate) -> u128 {
    let num = u64::from(rate.num);
    let scale = u128::from(NANOS_PER_SECOND) * u128::from(rate.den);
    let (q, r) = (k / num, k % num);
    u128::from(q) * scale + u128::from(r) * scale / u128::from(num)
}

/// The rational form over every index from 0 to the first image of the next day.
fn exactness(rate: Rate, day_seconds: u64, examples: u64) -> Result<Value, String> {
    let last = u64::try_from(first_of_next_day(day_seconds, rate.num, rate.den))
        .map_err(|_| format!("{}: a day of images leaves 64 bits", rate.text()))?;
    let (mut not_floor, mut largest_gap) = (0u64, 0u128);
    let (mut instant_not_in_its_image, mut end_not_in_its_image, mut lost_or_doubled) =
        (0u64, 0u64, 0u64);
    let mut first_cases = Vec::new();
    let mut next = reference_rational(0, rate);
    for k in 0..=last {
        let instant = next;
        next = reference_rational(k + 1, rate);
        if !is_floor(instant, k, rate) {
            not_floor += 1;
        }
        largest_gap = largest_gap.max(u128::from(instant).abs_diff(floor_by_parts(k, rate)));
        let of_instant = reference_rational_inverse(instant, rate);
        let of_end = reference_rational_inverse(next.saturating_sub(1), rate);
        instant_not_in_its_image += u64::from(of_instant != k);
        end_not_in_its_image += u64::from(of_end != k);
        if of_instant != k || of_end != k {
            lost_or_doubled += 1;
            if (first_cases.len() as u64) < examples {
                first_cases.push(json!({
                    "k": k,
                    "instant_ns": instant,
                    "index_at_instant": of_instant,
                    "next_instant_ns": next,
                    "index_at_next_instant_less_1_ns": of_end,
                }));
            }
        }
    }
    Ok(json!({
        "indices_checked": last + 1,
        "first_index_of_next_day": last,
        fields::INSTANTS_NOT_THE_FLOOR: not_floor,
        fields::LARGEST_GAP_TO_THE_FLOOR: largest_gap,
        fields::INDEX_AT_INSTANT_K_NOT_K: instant_not_in_its_image,
        fields::INDEX_BEFORE_THE_NEXT_NOT_K: end_not_in_its_image,
        fields::IMAGES_LOST_OR_DOUBLED: lost_or_doubled,
        "first_cases": first_cases,
    }))
}

/// The exact instant of `k` in ns, as a real: its floor and remainder taken in integers, so that
/// a drift is read to a small share of a nanosecond.
fn exact_ns(k: u64, rate: Rate) -> (u128, f64) {
    let scaled = u128::from(k) * u128::from(NANOS_PER_SECOND) * u128::from(rate.den);
    let num = u128::from(rate.num);
    (scaled / num, (scaled % num) as f64 / num as f64)
}

/// The drift of a time `whole + share` (ns) against the exact instant of `k`, in ns.
fn drift_ns(whole: f64, k: u64, rate: Rate) -> f64 {
    let (floor, share) = exact_ns(k, rate);
    whole - floor as f64 - share
}

/// The witnesses at `rate`, at each checkpoint: the sum of periods in `f64` seconds, the sum of
/// periods rounded to the nanosecond, the product `k / rate` in `f64` seconds.
fn witnesses(rate: Rate, checkpoints: &[u64]) -> Value {
    let (num, den) = (u128::from(rate.num), u128::from(rate.den));
    let mut targets: Vec<(u64, u64)> = checkpoints
        .iter()
        .map(|&seconds| {
            let k = u128::from(seconds) * num / den;
            (u64::try_from(k).unwrap_or(u64::MAX), seconds)
        })
        .collect();
    targets.sort_unstable();
    let period_s = f64::from(rate.den) / f64::from(rate.num);
    let rate_f64 = f64::from(rate.num) / f64::from(rate.den);
    let ns_per_s = NANOS_PER_SECOND as f64;
    let period_ns = ns_per_s * period_s;
    // The period rounded to the nearest nanosecond, a half up.
    let rounded = u64::try_from((2 * u128::from(NANOS_PER_SECOND) * den + num) / (2 * num))
        .unwrap_or(u64::MAX);
    let (mut sum_s, mut sum_ns) = (0.0f64, 0u64);
    let mut out = Vec::new();
    let mut next = 0;
    let last = targets.last().map_or(0, |t| t.0);
    let mut k = 0u64;
    loop {
        while next < targets.len() && targets[next].0 == k {
            let at = |whole: f64| {
                let ns = drift_ns(whole, k, rate);
                json!({ "drift_ns": ns, "drift_images": ns / period_ns })
            };
            let (floor, share) = exact_ns(k, rate);
            let rounded_drift = (i128::from(sum_ns) - floor as i128) as f64 - share;
            out.push(json!({
                "seconds": targets[next].1,
                "index": k,
                "sum_of_periods_f64_seconds": at(sum_s * ns_per_s),
                "sum_of_periods_rounded_ns": {
                    "period_ns": rounded,
                    "drift_ns": rounded_drift,
                    "drift_images": rounded_drift / period_ns,
                },
                "product_f64_seconds": at(k as f64 / rate_f64 * ns_per_s),
            }));
            next += 1;
        }
        if k >= last {
            break;
        }
        sum_s += period_s;
        sum_ns = sum_ns.saturating_add(rounded);
        k += 1;
    }
    json!(out)
}

/// The rate `played` against the rate `against` (30 against 30000/1001, by default: the
/// study's calculation, about 108 images an hour): at each checkpoint, the images apart, and how
/// far apart the same image falls, exact fractions read as reals.
fn played_against(played: Rate, against: Rate, checkpoints: &[u64]) -> Value {
    let (pn, pd) = (f64::from(played.num), f64::from(played.den));
    let (an, ad) = (f64::from(against.num), f64::from(against.den));
    let out: Vec<Value> = checkpoints
        .iter()
        .map(|&seconds| {
            let t = seconds as f64;
            let k =
                (u128::from(seconds) * u128::from(against.num) / u128::from(against.den)) as f64;
            json!({
                "seconds": seconds,
                "images_apart": t * (pn / pd - an / ad),
                "index": k,
                "same_image_apart_ns": k * NANOS_PER_SECOND as f64 * (pd / pn - ad / an),
            })
        })
        .collect();
    json!({ fields::PLAYED: played.text(), fields::AGAINST: against.text(), "checkpoints": out })
}

/// Part T2.
pub fn run(r: &ParamsReader) -> Result<Value, String> {
    let rates = r.rates(fields::RATES)?;
    let day_seconds = r.whole(fields::DAY_SECONDS)?;
    let checkpoints = r.wholes(fields::CHECKPOINTS_SECONDS)?;
    let examples = r.whole(fields::EXAMPLES)?;
    let mut per_rate = Vec::new();
    for &rate in &rates {
        per_rate.push(json!({
            fields::RATE: rate.text(),
            fields::NUM: rate.num,
            fields::DEN: rate.den,
            fields::RATIONAL: exactness(rate, day_seconds, examples)?,
            "witnesses": witnesses(rate, &checkpoints),
        }));
    }
    Ok(json!({
        fields::RATES: per_rate,
        "played_against": played_against(r.rate(fields::PLAYED)?, r.rate(fields::AGAINST)?, &checkpoints),
    }))
}

#[cfg(test)]
mod tests {
    use super::*;

    const NTSC: Rate = Rate {
        num: 30000,
        den: 1001,
    };

    #[test]
    fn the_test_of_the_rounding_and_the_other_road_agree_with_the_form() {
        for k in [0, 1, 2, 3, 29_999, 30_000, 2_589_411] {
            let instant = reference_rational(k, NTSC);
            assert!(is_floor(instant, k, NTSC), "{k}");
            assert!(!is_floor(instant + 1, k, NTSC), "{k}");
            assert_eq!(u128::from(instant), floor_by_parts(k, NTSC), "{k}");
        }
    }

    #[test]
    fn a_wrong_round_trip_is_counted_and_shown() {
        // A short day, one second at 30000/1001: indices 0 to 30, the first of the next second.
        let read = exactness(NTSC, 1, 2);
        assert!(read.is_ok(), "{read:?}");
        let read = read.unwrap_or_default();
        assert_eq!(read["indices_checked"], json!(31));
        assert_eq!(read["instants_not_the_floor"], json!(0));
        assert_eq!(
            read["largest_gap_to_the_floor_of_the_fraction_ns"],
            json!(0)
        );
        // The design's inverse does not bring back the image of 20 of these 31 instants: those
        // whose instant, floored, falls before the exact start of their image (the period,
        // 33 366 666.67 ns, is not whole; every third image starts on a whole nanosecond). The
        // last nanosecond of each image is always in it.
        assert_eq!(read["index_at_instant_k_not_k"], json!(20));
        assert_eq!(read["images_lost_or_doubled"], json!(20));
        assert_eq!(read["index_at_instant_k_plus_1_less_1_ns_not_k"], json!(0));
        assert_eq!(read["first_cases"].as_array().map(Vec::len), Some(2));
        for case in read["first_cases"].as_array().into_iter().flatten() {
            assert!(
                case["index_at_instant"] != case["k"]
                    || case["index_at_next_instant_less_1_ns"] != case["k"]
            );
        }
    }

    #[test]
    fn the_witnesses_drift_and_the_study_s_figure_comes_back() {
        let at_hour = witnesses(NTSC, &[3600]);
        let rounded = at_hour[0]["sum_of_periods_rounded_ns"]["drift_ns"].as_f64();
        // 33 366 667 ns a period, a third of a nanosecond long: 107 892 images later, about
        // 36 µs ahead.
        assert!(
            rounded.is_some_and(|d| (d - 35_964.0).abs() < 1.0),
            "{rounded:?}"
        );
        let against = played_against(Rate { num: 30, den: 1 }, NTSC, &[3600]);
        let apart = against["checkpoints"][0]["images_apart"].as_f64();
        assert!(
            apart.is_some_and(|a| (a - 107.892).abs() < 0.001),
            "{apart:?}"
        );
    }
}
