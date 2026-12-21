//! The settings of the bench: each one a variable with a default, read and checked before the
//! lock and the build (README.md, « Réglages »). The machine side's own settings are
//! `bench-runner`'s.

use crate::fields;
use crate::span::{FAMILIES, LARGEST_NOMINAL, first_of_next_day, rate_text, span};
use bench_runner::NANOS_PER_SECOND;
use bench_runner::{Stop, known_names_in, setting_text, whole_setting};
use serde_json::{Value, json};

/// The parts, in the order they run by default.
pub const PARTS: [&str; 3] = ["T1", "T2", "T3"];

/// The seed of the orders of the forms and of the frames drawn over a day: the date the bench
/// was written (2026-11-19), any value would do; written in the result so that a run replays.
const DEFAULT_SEED: u64 = 20_261_119;
/// Samples of a series of T1 and T3, after the warm-up: the count of the other benches of P1;
/// at least 10 in a measure (the demand), 1 in a trial.
const DEFAULT_SAMPLES: u64 = 21;
/// Rounds of warm-up of a group of T1 and of a format of T3, not kept: each round calls every
/// form (or both conversions) once.
const DEFAULT_WARMUP_ROUNDS: u64 = 2;
const LEAST_WARMUP_ROUNDS: u64 = 1;
/// The day of the demand, 24 h: the end of the indices of T1 `day_end`, the span of T2.
const DEFAULT_DAY_SECONDS: u64 = bench_runner::SECONDS_PER_DAY;

/// The rates of T1: those of the demand. 120 is the default of a new game (DEC-116), 1000 the
/// upper bound of `frame.sim.rate_hz`.
const DEFAULT_T1_RATES: &str = "60,120,1000,24000/1001,30000/1001,60000/1001";
/// `k₀`, the first index of the family `start`: a conductor starts at 0.
const DEFAULT_T1_START_INDEX: u64 = 0;
/// Calls in a sample of T1: 10⁶, the demand's least.
const DEFAULT_T1_CALLS: u64 = 1_000_000;
const LEAST_T1_CALLS: u64 = 1_000_000;

/// The rates of T2: those of the demand.
const DEFAULT_T2_RATES: &str = "24000/1001,30000/1001,60000/1001,120";
/// The checkpoints of the witnesses, in seconds: 1 h and 24 h (the demand).
const DEFAULT_T2_CHECKPOINTS_SECONDS: &str = "3600,86400";
/// The rate played against another: 30 against 30000/1001, the study's calculation.
const DEFAULT_T2_PLAYED_AGAINST: &str = "30:30000/1001";
/// The first images lost or doubled the result shows, rate by rate, if any.
const DEFAULT_T2_EXAMPLES: u64 = 5;

/// The formats of T3: every rate with dropped numbers, with and without them, and the whole
/// rates around them.
const DEFAULT_T3_FORMATS: &str =
    "24000/1001,24,25,30000/1001,30000/1001:drop,30,50,60000/1001,60000/1001:drop,60";
/// Frames of the families « in a row from 0 » and « drawn over a day », each: 10⁶ (the demand).
const DEFAULT_T3_VALUES: u64 = 1_000_000;
const LEAST_T3_VALUES: u64 = 1_000_000;
/// Frames on each side of a change of minute or of day: twice the most numbers a minute drops
/// (4, at 60000/1001).
const DEFAULT_T3_MINUTE_WINDOW: u64 = 8;
/// Changes of day crossed by the family « around each change of day ».
const DEFAULT_T3_DAYS: u64 = 2;

/// The television and film rates a decimal is often written for: the hint a refused decimal
/// gives when its value is one of them, rounded to the digits typed (`docs/specs/P1-coeur-du-moteur/001-socle-du-moteur-et-reglages/001-core-sommaire-et-validation.md` §3.13: the exact
/// form to write, never a guess taken).
const DECIMAL_HINTS: [Fraction; 5] = [
    (24000, 1001),
    (30000, 1001),
    (48000, 1001),
    (60000, 1001),
    (120000, 1001),
];
/// The written mark of a format with dropped numbers.
const DROP_MARK: &str = ":drop";
/// The rates at which numbers are dropped, and how many at the start of a minute: the public
/// rule of the television timecode (SMPTE ST 12-1), which the design takes (`docs/specs/P1-coeur-du-moteur/001-socle-du-moteur-et-reglages/001-core-sommaire-et-validation.md` §3.13).
const DROP_RULE: [(Fraction, u64); 2] = [((30000, 1001), 2), ((60000, 1001), 4)];
/// The most days a code gives apart: 32 bits (`docs/specs/P1-coeur-du-moteur/001-socle-du-moteur-et-reglages/001-core-sommaire-et-validation.md` §3.13).
const LARGEST_DAYS: u64 = u32::MAX as u64;

/// Fixed (structure): the most images T2 counts one by one for a rate, and T3 around the changes
/// of day: those of the most days a code gives apart at the default window. Past it a run would not
/// end; a day at 120 images a second holds ten million, this bound about eighteen years of them.
const MOST_IMAGES: u64 = (LARGEST_DAYS + 1) * 2 * DEFAULT_T3_MINUTE_WINDOW;
/// Fixed (math): the most seconds T2 reads a drift at: half of what 64 bits hold in nanoseconds
/// (292 years), so that a sum of rounded periods, at most half as long again, stays in them.
const MOST_T2_SECONDS: u64 = u64::MAX / bench_runner::NANOS_PER_SECOND / 2;
/// Fixed (structure): the widest window around a change of minute, the images of a minute of the
/// fastest format a code counts: a wider one only counts the next change again.
const WIDEST_MINUTE_WINDOW: u64 = LARGEST_NOMINAL * bench_runner::SECONDS_PER_MINUTE;

/// The settings, as read.
pub struct Settings {
    pub parts: Vec<String>,
    pub t1: Value,
    pub t2: Value,
    pub t3: Value,
    /// The coverage settings that differ from their defaults, by their short names: the result
    /// file takes them after the parts (`variant_parts`).
    pub coverage: Vec<String>,
    written: Value,
}

/// The reading of an item that must be one of `known`.
fn one_of<'a>(known: &'a [&'a str]) -> impl Fn(&str) -> Result<String, String> + 'a {
    move |item: &str| {
        if known.contains(&item) {
            Ok(item.to_owned())
        } else {
            Err(format!("unknown '{item}'; known: {}", known.join(", ")))
        }
    }
}

/// The items of a list setting, each read by `read`, none twice; the default when unset.
fn items<T: PartialEq>(
    name: &str,
    default: &str,
    read: impl Fn(&str) -> Result<T, String>,
) -> Result<Vec<T>, Stop> {
    let text = setting_text(name)?.unwrap_or_else(|| default.to_owned());
    items_of(name, &text, read)
}

/// The items of `text`, each read by `read`, none twice.
fn items_of<T: PartialEq>(
    name: &str,
    text: &str,
    read: impl Fn(&str) -> Result<T, String>,
) -> Result<Vec<T>, Stop> {
    let mut out = Vec::new();
    for item in bench_runner::list_items(text) {
        let value = read(item).map_err(|why| Stop::Usage(format!("{name}: {why}")))?;
        if !out.contains(&value) {
            out.push(value);
        }
    }
    Ok(out)
}

/// [`items`], and whether what is read differs from the default read the same way (a coverage
/// setting: the result file then takes `short` in its name).
fn covered<T: PartialEq>(
    name: &str,
    default: &str,
    read: impl Fn(&str) -> Result<T, String>,
    short: &str,
    coverage: &mut Vec<String>,
) -> Result<Vec<T>, Stop> {
    let value = items(name, default, &read)?;
    if !same_items(&value, &items_of(name, default, &read)?) {
        coverage.push(short.to_owned());
    }
    Ok(value)
}

/// Whether two lists hold the same items, in any order: each list is read with no item twice,
/// so the same length and every item of one in the other say it.
fn same_items<T: PartialEq>(a: &[T], b: &[T]) -> bool {
    a.len() == b.len() && a.iter().all(|x| b.contains(x))
}

/// A whole coverage setting: [`whole_setting`], its short name kept when it differs from the
/// default.
fn covered_whole(
    name: &str,
    default: u64,
    least: u64,
    short: &str,
    coverage: &mut Vec<String>,
) -> Result<u64, Stop> {
    let value = whole_setting(name, default, least)?;
    if value != default {
        coverage.push(short.to_owned());
    }
    Ok(value)
}

/// A rate as read: `(num, den)`, reduced.
type Fraction = (u32, u32);

fn gcd(a: u32, b: u32) -> u32 {
    if b == 0 { a } else { gcd(b, a % b) }
}

/// A rate as the design writes it, `120` or `24000/1001`, reduced (`48/2` is `24`). A decimal
/// is refused with the exact form to write: guessing the fraction would be a silent correction
/// (`docs/specs/P1-coeur-du-moteur/001-socle-du-moteur-et-reglages/001-core-sommaire-et-validation.md` §3.13). Its period is at least one nanosecond.
pub fn rate(text: &str) -> Result<Fraction, String> {
    if text.contains('.') {
        return Err(decimal_hint(text));
    }
    let (num, den) = text.split_once('/').unwrap_or((text, "1"));
    let whole = |part: &str| -> Result<u32, String> {
        part.trim()
            .parse::<u32>()
            .ok()
            .filter(|&n| n >= 1)
            .ok_or_else(|| not_a_rate(text))
    };
    let (num, den) = (whole(num)?, whole(den)?);
    let common = gcd(num, den);
    let (num, den) = (num / common, den / common);
    if u64::from(num) >= NANOS_PER_SECOND * u64::from(den) {
        return Err(format!(
            "'{text}': a period under one nanosecond cannot be told in whole nanoseconds"
        ));
    }
    Ok((num, den))
}

/// The refusal of `text`, which is no rate.
fn not_a_rate(text: &str) -> String {
    format!("'{text}' is not a rate: two whole numbers from 1 to 2³² − 1")
}

/// The refusal of a decimal rate, with the form to write: the whole rate when the value is
/// whole (`24.0` is `24`); the known fraction whose value, rounded to the digits typed, is the
/// value typed (`23.98` and `23.976` are `24000/1001`); otherwise an example, said as such.
fn decimal_hint(text: &str) -> String {
    let typed = text.trim();
    let digits = typed.split_once('.').map_or(0, |(_, d)| d.len());
    let Ok(value) = typed.parse::<f64>() else {
        return not_a_rate(text);
    };
    if value >= 1.0 && value.fract() == 0.0 && value <= f64::from(u32::MAX) {
        return format!("'{text}' is a decimal; write the whole rate: {value:.0}");
    }
    // Rounded to `digits` decimals, the fraction reads as the value typed: within half a unit
    // of the last digit typed.
    let half_unit = 0.5 * 10f64.powi(-i32::try_from(digits).unwrap_or(i32::MAX));
    match DECIMAL_HINTS
        .iter()
        .find(|(num, den)| (f64::from(*num) / f64::from(*den) - value).abs() <= half_unit)
    {
        Some(&(num, den)) => format!(
            "'{text}' is a decimal; write the exact fraction: {}",
            rate_text(num, den)
        ),
        None => format!(
            "'{text}' is a decimal; write the exact fraction (no fraction is known for this \
             value; for example, 29.97 is 30000/1001)"
        ),
    }
}

/// A rate as the timed program reads it.
fn rate_json((num, den): Fraction) -> Value {
    json!({ fields::NUM: num, fields::DEN: den, "text": rate_text(num, den) })
}

/// A timecode format, `<rate>` or `<rate>:drop`: the images its code counts in a second (the
/// rate rounded, a half up: 30 at 30000/1001; refused when none or more than a code holds) and
/// the numbers it drops (`DROP_RULE`; refused at another rate). Written from the reduced rate,
/// so that `24` and `48/2` are one format.
pub fn format(text: &str) -> Result<Value, String> {
    let (rate_part, dropped) = match text.strip_suffix(DROP_MARK) {
        Some(r) => (r, true),
        None => (text, false),
    };
    let (num, den) = rate(rate_part)?;
    let nominal = (2 * u64::from(num) + u64::from(den)) / (2 * u64::from(den));
    if nominal == 0 {
        return Err(format!(
            "'{text}': the rate rounds to no image in a second of the code"
        ));
    }
    if nominal > LARGEST_NOMINAL {
        return Err(format!(
            "'{text}': {nominal} images in a second, more than a code holds ({LARGEST_NOMINAL})"
        ));
    }
    let written = if dropped {
        format!("{}{DROP_MARK}", rate_text(num, den))
    } else {
        rate_text(num, den)
    };
    let dropped = if dropped {
        DROP_RULE
            .iter()
            .find(|(r, _)| *r == (num, den))
            .map(|(_, n)| *n)
            .ok_or_else(|| {
                format!(
                    "'{text}': numbers are dropped at {} only",
                    DROP_RULE
                        .iter()
                        .map(|&((num, den), _)| rate_text(num, den))
                        .collect::<Vec<_>>()
                        .join(" and ")
                )
            })?
    } else {
        0
    };
    Ok(
        json!({ fields::NUM: num, fields::DEN: den, fields::NOMINAL: nominal, fields::DROPPED: dropped, "text": written }),
    )
}

/// `<played>:<against>`, two rates.
fn played_against(text: &str) -> Result<(Fraction, Fraction), String> {
    let (played, against) = text
        .split_once(':')
        .ok_or_else(|| format!("'{text}' is not '<rate>:<rate>'"))?;
    Ok((rate(played)?, rate(against)?))
}

/// What the result file of a measure adds to the published name: the parts run, when not all
/// (`t1`, `t2t3`…); then each coverage setting that differs from its default (`t1families`,
/// `day`…), so that a narrower measure never takes the published name.
pub fn variant_parts(parts: &[String], coverage: &[String]) -> Vec<String> {
    let mut out = Vec::new();
    if parts != PARTS {
        out.push(parts.iter().map(|p| p.to_lowercase()).collect());
    }
    out.extend(coverage.iter().cloned());
    out
}

// The variables of the settings named more than once: each written here once.
/// The variable of the setting `day_seconds`.
const DAY_SECONDS_VAR: &str = "T3DD_PREP_TEMPS_DAY_SECONDS";
/// The variable of the setting `t1_rates`.
const T1_RATES_VAR: &str = "T3DD_PREP_TEMPS_T1_RATES";
/// The variable of the setting `t2_played_against`.
const T2_PLAYED_AGAINST_VAR: &str = "T3DD_PREP_TEMPS_T2_PLAYED_AGAINST";
/// The variable of the setting `t3_days`.
const T3_DAYS_VAR: &str = "T3DD_PREP_TEMPS_T3_DAYS";
/// The variable of the setting `minute_window`.
const T3_MINUTE_WINDOW_VAR: &str = "T3DD_PREP_TEMPS_T3_MINUTE_WINDOW";
/// The variable of the setting `checkpoints_seconds`.
const T2_CHECKPOINTS_VAR: &str = "T3DD_PREP_TEMPS_T2_CHECKPOINTS_SECONDS";

/// Where each group of T1 falls (`span.rs`, shared with the timed program), or the first one
/// that would leave 64 bits: refused here, before the lock and the build.
fn place_t1(
    rates: &[Fraction],
    families: &[String],
    start_index: u64,
    day_seconds: u64,
    calls: u64,
) -> Result<Vec<Value>, Stop> {
    let mut placed = Vec::new();
    for &(num, den) in rates {
        for family in families {
            let at = span(family, num, den, start_index, day_seconds, calls).map_err(|why| {
                Stop::Usage(format!(
                    "{T1_RATES_VAR}, _FAMILIES, _START_INDEX, _CALLS or \
                     {DAY_SECONDS_VAR}: {why}"
                ))
            })?;
            let mut written = at.written();
            written[fields::RATE] = json!(rate_text(num, den));
            written[fields::FAMILY] = json!(family);
            placed.push(written);
        }
    }
    Ok(placed)
}

/// Refuses, before the lock and the build, a time of T2 (the day, then each checkpoint, under the
/// name of its setting) past [`MOST_T2_SECONDS`], or at which one of `rates` has more than
/// [`MOST_IMAGES`]: the count would wrap, or not end.
fn bound_t2(rates: &[Fraction], times: &[(&str, &[u64])]) -> Result<(), Stop> {
    for &(name, seconds) in times {
        for &seconds in seconds {
            if seconds > MOST_T2_SECONDS {
                return Err(Stop::Usage(format!(
                    "{name}: {seconds} s is past {MOST_T2_SECONDS} s, whose instants leave 64 bits"
                )));
            }
            for &(num, den) in rates {
                let images = first_of_next_day(seconds, num, den);
                if images > u128::from(MOST_IMAGES) {
                    return Err(Stop::Usage(format!(
                        "{name}: {seconds} s at {} are {images} images, more than T2 counts one \
                         by one ({MOST_IMAGES})",
                        rate_text(num, den)
                    )));
                }
            }
        }
    }
    Ok(())
}

/// Refuses a window around a change of minute wider than [`WIDEST_MINUTE_WINDOW`], or one that,
/// around each of `days` changes of day, counts more than [`MOST_IMAGES`].
fn bound_t3(days: u64, window: u64) -> Result<(), Stop> {
    if window > WIDEST_MINUTE_WINDOW {
        return Err(Stop::Usage(format!(
            "{T3_MINUTE_WINDOW_VAR}: {window} is past {WIDEST_MINUTE_WINDOW}, the images of a \
             minute of the fastest format"
        )));
    }
    if days.saturating_mul(2).saturating_mul(window) > MOST_IMAGES {
        return Err(Stop::Usage(format!(
            "{T3_DAYS_VAR} and {T3_MINUTE_WINDOW_VAR}: {days} changes of day with {window} images \
             on each side are more than T3 counts one by one ({MOST_IMAGES})"
        )));
    }
    Ok(())
}

/// Every setting of the bench, its default when unset; a trial lowers the least counts of a
/// measure to one.
pub fn read(trial: bool) -> Result<Settings, Stop> {
    // Run in the order of the demand, whatever the order given.
    let parts: Vec<String> = known_names_in(&setting_text, "T3DD_PREP_TEMPS_PARTS", &PARTS)?
        .into_iter()
        .map(str::to_owned)
        .collect();
    let seed = whole_setting("T3DD_PREP_TEMPS_SEED", DEFAULT_SEED, 0)?;
    let least = |measure: u64| bench_runner::least_in(trial, measure);
    let samples = whole_setting(
        "T3DD_PREP_TEMPS_SAMPLES",
        DEFAULT_SAMPLES,
        bench_runner::least_samples(trial),
    )?;
    let warmup_rounds = whole_setting(
        "T3DD_PREP_TEMPS_WARMUP_ROUNDS",
        DEFAULT_WARMUP_ROUNDS,
        least(LEAST_WARMUP_ROUNDS),
    )?;
    let runs = |part: &str| parts.iter().any(|p| p == part);
    // The coverage settings of the parts that run: each one that differs from its default names
    // the result file.
    let (mut t1_coverage, mut t2_coverage, mut t3_coverage) = (Vec::new(), Vec::new(), Vec::new());
    let mut day_coverage = Vec::new();
    let day_seconds = covered_whole(
        DAY_SECONDS_VAR,
        DEFAULT_DAY_SECONDS,
        1,
        "day",
        &mut day_coverage,
    )?;

    let t1_rates = covered(
        T1_RATES_VAR,
        DEFAULT_T1_RATES,
        rate,
        "t1rates",
        &mut t1_coverage,
    )?;
    let families = covered(
        "T3DD_PREP_TEMPS_T1_FAMILIES",
        &FAMILIES.join(bench_runner::LIST_SEPARATOR),
        one_of(&FAMILIES),
        "t1families",
        &mut t1_coverage,
    )?;
    let start_index = covered_whole(
        "T3DD_PREP_TEMPS_T1_START_INDEX",
        DEFAULT_T1_START_INDEX,
        0,
        "t1start",
        &mut t1_coverage,
    )?;
    let calls = whole_setting(
        "T3DD_PREP_TEMPS_T1_CALLS",
        DEFAULT_T1_CALLS,
        least(LEAST_T1_CALLS),
    )?;
    let mut t1 = json!({
        fields::RATES: t1_rates.iter().copied().map(rate_json).collect::<Vec<_>>(),
        fields::FAMILIES: families,
        fields::START_INDEX: start_index,
        fields::CALLS: calls,
        fields::DAY_SECONDS: day_seconds,
        fields::SAMPLES: samples,
        fields::WARMUP_ROUNDS: warmup_rounds,
        fields::SEED: seed,
    });
    if runs("T1") {
        t1["groups_placed"] = json!(place_t1(
            &t1_rates,
            &families,
            start_index,
            day_seconds,
            calls
        )?);
    }

    let checkpoints = covered(
        T2_CHECKPOINTS_VAR,
        DEFAULT_T2_CHECKPOINTS_SECONDS,
        |item| {
            item.parse::<u64>()
                .ok()
                .filter(|&s| s >= 1)
                .ok_or_else(|| format!("'{item}' is not a whole number of seconds, 1 at least"))
        },
        "t2checkpoints",
        &mut t2_coverage,
    )?;
    let against_text = setting_text(T2_PLAYED_AGAINST_VAR)?
        .unwrap_or_else(|| DEFAULT_T2_PLAYED_AGAINST.to_owned());
    let (played, against) = played_against(&against_text)
        .map_err(|why| Stop::Usage(format!("{T2_PLAYED_AGAINST_VAR}: {why}")))?;
    if Ok((played, against)) != played_against(DEFAULT_T2_PLAYED_AGAINST) {
        t2_coverage.push("t2against".to_owned());
    }
    let t2_rates = covered(
        "T3DD_PREP_TEMPS_T2_RATES",
        DEFAULT_T2_RATES,
        rate,
        "t2rates",
        &mut t2_coverage,
    )?;
    if runs("T2") {
        let counted = [t2_rates.as_slice(), &[played, against]].concat();
        bound_t2(
            &counted,
            &[
                (DAY_SECONDS_VAR, &[day_seconds]),
                (T2_CHECKPOINTS_VAR, &checkpoints),
            ],
        )?;
    }
    let t2 = json!({
        fields::RATES: t2_rates.into_iter().map(rate_json).collect::<Vec<_>>(),
        fields::DAY_SECONDS: day_seconds,
        fields::CHECKPOINTS_SECONDS: checkpoints,
        fields::PLAYED: rate_json(played),
        fields::AGAINST: rate_json(against),
        fields::EXAMPLES: whole_setting("T3DD_PREP_TEMPS_T2_EXAMPLES", DEFAULT_T2_EXAMPLES, 0)?,
    });

    let days = covered_whole(T3_DAYS_VAR, DEFAULT_T3_DAYS, 1, "t3days", &mut t3_coverage)?;
    let minute_window = covered_whole(
        T3_MINUTE_WINDOW_VAR,
        DEFAULT_T3_MINUTE_WINDOW,
        1,
        "t3window",
        &mut t3_coverage,
    )?;
    if days > LARGEST_DAYS {
        return Err(Stop::Usage(format!(
            "{T3_DAYS_VAR}: {days} is more days than a code gives apart ({LARGEST_DAYS})"
        )));
    }
    if runs("T3") {
        bound_t3(days, minute_window)?;
    }
    let t3 = json!({
        fields::FORMATS: covered("T3DD_PREP_TEMPS_T3_FORMATS", DEFAULT_T3_FORMATS, format, "t3formats", &mut t3_coverage)?,
        fields::VALUES: whole_setting("T3DD_PREP_TEMPS_T3_VALUES", DEFAULT_T3_VALUES, least(LEAST_T3_VALUES))?,
        fields::MINUTE_WINDOW: minute_window,
        fields::DAYS: days,
        fields::SAMPLES: samples,
        fields::WARMUP_ROUNDS: warmup_rounds,
        fields::SEED: seed,
    });

    let mut coverage = Vec::new();
    if runs("T1") || runs("T2") {
        coverage.extend(day_coverage);
    }
    for (part, own) in [
        ("T1", t1_coverage),
        ("T2", t2_coverage),
        ("T3", t3_coverage),
    ] {
        if runs(part) {
            coverage.extend(own);
        }
    }
    let written = json!({
        "parts": parts,
        "coverage_differing_from_default": coverage,
        fields::SEED: seed,
        fields::SAMPLES: samples,
        fields::WARMUP_ROUNDS: warmup_rounds,
        fields::DAY_SECONDS: day_seconds,
        "t1": t1,
        "t2": t2,
        "t3": t3,
    });
    Ok(Settings {
        parts,
        t1,
        t2,
        t3,
        coverage,
        written,
    })
}

impl Settings {
    /// The settings as the result writes them.
    pub fn written(&self) -> Value {
        self.written.clone()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_rate_is_read_reduced_and_a_decimal_refused() {
        assert_eq!(rate("120"), Ok((120, 1)));
        assert_eq!(rate("24000/1001"), Ok((24000, 1001)));
        assert_eq!(rate("48/2"), Ok((24, 1)));
        assert!(rate("29.97").is_err_and(|why| why.ends_with("exact fraction: 30000/1001")));
        assert!(rate("23.976").is_err_and(|why| why.ends_with("exact fraction: 24000/1001")));
        assert!(rate("59.94").is_err_and(|why| why.ends_with("exact fraction: 60000/1001")));
        assert!(rate("12.5").is_err_and(|why| why.contains("no fraction is known")));
        // The value counts, not the text: rounded to the digits typed.
        for (typed, exact) in [
            ("23.98", "24000/1001"),
            ("23.976", "24000/1001"),
            ("29.970", "30000/1001"),
            ("59.940", "60000/1001"),
            ("119.88", "120000/1001"),
            ("47.952", "48000/1001"),
        ] {
            assert!(
                rate(typed).is_err_and(|why| why.ends_with(&format!("exact fraction: {exact}"))),
                "{typed}"
            );
        }
        // Too few digits to tell it from the whole rate, or another value: no fraction.
        assert!(rate("23.9").is_err_and(|why| why.contains("no fraction is known")));
        assert!(rate("23.975").is_err_and(|why| why.contains("no fraction is known")));
        // A whole value written as a decimal: the whole rate.
        assert!(rate("24.0").is_err_and(|why| why.ends_with("write the whole rate: 24")));
        assert!(rate("30.000").is_err_and(|why| why.ends_with("write the whole rate: 30")));
        assert!(rate("0").is_err());
        assert!(rate("30/0").is_err());
        assert!(rate("1000000000").is_err());
        assert_eq!(rate("999999999"), Ok((999_999_999, 1)));
        assert!(rate("x").is_err());
    }

    #[test]
    fn a_format_counts_the_rounded_rate_and_drops_only_where_the_rule_does() {
        let ntsc = format("30000/1001:drop");
        assert_eq!(
            ntsc.map(|f| (f["nominal"].clone(), f["dropped"].clone())),
            Ok((json!(30), json!(2)))
        );
        let film = format("24000/1001");
        assert_eq!(
            film.map(|f| (f["nominal"].clone(), f["dropped"].clone())),
            Ok((json!(24), json!(0)))
        );
        assert_eq!(
            format("60000/1001:drop").map(|f| f["dropped"].clone()),
            Ok(json!(4))
        );
        assert!(format("30:drop").is_err());
        assert!(format("24000/1001:drop").is_err());
        // Under half an image a second: no image in a second of the code, refused here.
        assert!(format("1/3").is_err_and(|why| why.contains("no image")));
        assert!(format("65537").is_err_and(|why| why.contains("more than a code holds")));
        // 65 536 images a second: the numbers 0 to 65 535 of a 16-bit field.
        assert!(format("65536").is_ok());
        // Written from the reduced rate: `24` and `48/2` are one format.
        assert_eq!(format("48/2").map(|f| f["text"].clone()), Ok(json!("24")));
        assert_eq!(format("24"), format("48/2"));
        assert_eq!(
            format("120000/2002:drop").map(|f| f["text"].clone()),
            Ok(json!("60000/1001:drop"))
        );
    }

    /// The groups of T1 are placed by the timed program's own `span.rs`: what would leave 64 bits
    /// there is refused here, before the lock and the build.
    #[test]
    fn a_group_of_t1_that_would_leave_64_bits_is_refused_before_the_build() {
        let place = |rates: &[Fraction], families: &[&str], start: u64| {
            let families: Vec<String> = families.iter().map(|f| (*f).to_owned()).collect();
            place_t1(rates, &families, start, 86_400, 1_000_000)
        };
        let defaults: Vec<Fraction> = bench_runner::list_items(DEFAULT_T1_RATES)
            .filter_map(|r| rate(r).ok())
            .collect();
        let placed = place(&defaults, &FAMILIES, DEFAULT_T1_START_INDEX);
        assert!(placed.is_ok_and(|p| p.len() == 18));
        assert!(matches!(
            place(&[(1, 1)], &["past_64_bits"], 0),
            Err(Stop::Usage(_))
        ));
        assert!(place(&[(1, 1)], &["start"], 0).is_ok());
        // 10¹¹ steps at 120: `k × 10⁹` leaves 64 bits for the whole forms.
        assert!(matches!(
            place(&[(120, 1)], &["start"], 100_000_000_000),
            Err(Stop::Usage(_))
        ));
    }

    /// A time or a window that would count without end, or leave 64 bits, is refused before the
    /// lock and the build; the defaults and the most days a code gives apart are taken.
    #[test]
    fn a_count_without_end_is_refused_before_the_build() {
        let t2 = |rate: Fraction, seconds: u64| bound_t2(&[rate], &[("X", &[seconds])]);
        assert!(t2((60_000, 1001), 86_400).is_ok());
        assert!(matches!(t2((1, 1), u64::MAX), Err(Stop::Usage(_))));
        // The most seconds, taken while their images are countable: not one more, nor at 8 a second.
        assert!(t2((1, 1), MOST_T2_SECONDS).is_ok());
        assert!(matches!(
            t2((1, 1), MOST_T2_SECONDS + 1),
            Err(Stop::Usage(_))
        ));
        assert!(matches!(t2((8, 1), MOST_T2_SECONDS), Err(Stop::Usage(_))));
        assert!(matches!(t2((120, 1), 1_000_000_000), Err(Stop::Usage(_))));
        assert!(bound_t3(DEFAULT_T3_DAYS, DEFAULT_T3_MINUTE_WINDOW).is_ok());
        assert!(bound_t3(LARGEST_DAYS, DEFAULT_T3_MINUTE_WINDOW).is_ok());
        assert!(matches!(bound_t3(1, u64::MAX), Err(Stop::Usage(_))));
        assert!(bound_t3(1, WIDEST_MINUTE_WINDOW).is_ok());
        assert!(matches!(
            bound_t3(LARGEST_DAYS, WIDEST_MINUTE_WINDOW),
            Err(Stop::Usage(_))
        ));
    }

    #[test]
    fn the_default_formats_and_rates_are_read() {
        assert!(bench_runner::list_items(DEFAULT_T3_FORMATS).all(|f| format(f).is_ok()));
        for list in [DEFAULT_T1_RATES, DEFAULT_T2_RATES] {
            assert!(
                bench_runner::list_items(list).all(|r| rate(r).is_ok()),
                "{list}"
            );
        }
        assert_eq!(
            played_against(DEFAULT_T2_PLAYED_AGAINST),
            Ok(((30, 1), (30000, 1001)))
        );
        assert!(played_against("30").is_err());
    }

    /// The same rates in another order are the default: no suffix for them.
    #[test]
    fn a_list_is_compared_with_its_default_in_any_order() {
        let read = |text: &str| items_of("T", text, rate);
        let (Ok(given), Ok(default)) = (read("1000,120,60"), read("60,120,1000")) else {
            panic!("rates not read")
        };
        assert!(same_items(&given, &default));
        let Ok(fewer) = read("60,120") else {
            panic!("rates not read")
        };
        assert!(!same_items(&fewer, &default));
        assert!(!same_items(&default, &fewer));
    }

    #[test]
    fn a_variant_never_takes_the_published_name() {
        let parts = |list: &[&str]| list.iter().map(|p| (*p).to_owned()).collect::<Vec<_>>();
        let named = |list: &[&str]| {
            bench_runner::variant_name(
                "bench/resultats/P1/prep-temps-rationnel.json",
                &variant_parts(&parts(list), &[]),
            )
        };
        assert_eq!(
            named(&PARTS),
            "bench/resultats/P1/prep-temps-rationnel.json"
        );
        assert_eq!(
            named(&["T1"]),
            "bench/resultats/P1/prep-temps-rationnel-t1.json"
        );
        assert_eq!(
            named(&["T2", "T3"]),
            "bench/resultats/P1/prep-temps-rationnel-t2t3.json"
        );
        // A narrower coverage names the file too, every part run or not.
        // In the order `read` lists them: the day first, then the parts' own settings.
        let coverage = parts(&["day", "t1families"]);
        assert_eq!(
            bench_runner::variant_name(
                "bench/resultats/P1/prep-temps-rationnel.json",
                &variant_parts(&parts(&PARTS), &coverage)
            ),
            "bench/resultats/P1/prep-temps-rationnel-day-t1families.json"
        );
        assert_eq!(
            bench_runner::variant_name(
                "bench/resultats/P1/prep-temps-rationnel.json",
                &variant_parts(&parts(&["T1"]), &coverage)
            ),
            "bench/resultats/P1/prep-temps-rationnel-t1-day-t1families.json"
        );
    }
}
