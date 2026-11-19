//! The settings of the bench: each one a variable with a default, read and checked before the
//! lock and the build (README.md, « Réglages »). The machine side's own settings are
//! `bench-runner`'s.

use crate::span::{FAMILIES, NS_PER_SECOND, span};
use bench_runner::{Stop, setting_text, whole_setting};
use serde_json::{Value, json};

/// The parts, in the order they run by default.
pub const PARTS: [&str; 3] = ["T1", "T2", "T3"];

const DEFAULT_SEED: u64 = 20_261_119;
/// Samples of a series of T1 and T3, after the warm-up: the count of the other benches of P1;
/// at least 10 in a measure (the demand), 1 in a trial.
const DEFAULT_SAMPLES: u64 = 21;
const LEAST_SAMPLES: u64 = 10;
/// Rounds of warm-up of a group of T1 and of a format of T3, not kept: each round calls every
/// form (or both conversions) once.
const DEFAULT_WARMUP_ROUNDS: u64 = 2;
const LEAST_WARMUP_ROUNDS: u64 = 1;
/// The day of the demand, 24 h: the end of the indices of T1 `day_end`, the span of T2.
const DEFAULT_DAY_SECONDS: u64 = 86_400;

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

/// The written mark of a format with dropped numbers.
const DROP_MARK: &str = ":drop";
/// The rates at which numbers are dropped, and how many at the start of a minute: the public
/// rule of the television timecode (SMPTE ST 12-1), which the design takes (`core.md` §3.13).
const DROP_RULE: [(Fraction, u64); 2] = [((30000, 1001), 2), ((60000, 1001), 4)];
/// The most images a code counts in a second: its images field is 16 bits (`core.md` §3.13).
const LARGEST_NOMINAL: u64 = u16::MAX as u64;
/// The most days a code gives apart: 32 bits (`core.md` §3.13).
const LARGEST_DAYS: u64 = u32::MAX as u64;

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

/// The names of a list setting, each one of `known`, none twice; the default when unset.
fn names(name: &str, default: &str, known: &[&str]) -> Result<Vec<String>, Stop> {
    items(name, default, |item| {
        if known.contains(&item) {
            Ok(item.to_owned())
        } else {
            Err(format!("unknown '{item}'; known: {}", known.join(", ")))
        }
    })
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
    for item in text.split(',').map(str::trim) {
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
    let read_as = |text: &str| items_of(name, text, &read);
    let value = read_as(&setting_text(name)?.unwrap_or_else(|| default.to_owned()))?;
    if value != read_as(default)? {
        coverage.push(short.to_owned());
    }
    Ok(value)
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
/// (`core.md` §3.13). Its period is at least one nanosecond.
pub fn rate(text: &str) -> Result<Fraction, String> {
    if text.contains('.') {
        return Err(format!(
            "'{text}' is a decimal; write the exact fraction (29.97 is 30000/1001)"
        ));
    }
    let (num, den) = text.split_once('/').unwrap_or((text, "1"));
    let whole = |part: &str| -> Result<u32, String> {
        part.trim()
            .parse::<u32>()
            .ok()
            .filter(|&n| n >= 1)
            .ok_or_else(|| format!("'{text}' is not a rate: two whole numbers from 1 to 2³² − 1"))
    };
    let (num, den) = (whole(num)?, whole(den)?);
    let common = gcd(num, den);
    let (num, den) = (num / common, den / common);
    if u64::from(num) >= NS_PER_SECOND * u64::from(den) {
        return Err(format!(
            "'{text}': a period under one nanosecond cannot be told in whole nanoseconds"
        ));
    }
    Ok((num, den))
}

/// The written form of a reduced rate.
fn rate_text((num, den): Fraction) -> String {
    if den == 1 {
        num.to_string()
    } else {
        format!("{num}/{den}")
    }
}

/// A rate as the timed program reads it.
fn rate_json((num, den): Fraction) -> Value {
    json!({ "num": num, "den": den, "text": rate_text((num, den)) })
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
        format!("{}{DROP_MARK}", rate_text((num, den)))
    } else {
        rate_text((num, den))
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
                        .map(|(r, _)| rate_text(*r))
                        .collect::<Vec<_>>()
                        .join(" and ")
                )
            })?
    } else {
        0
    };
    Ok(json!({ "num": num, "den": den, "nominal": nominal, "dropped": dropped, "text": written }))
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

/// Where each group of T1 falls (`span.rs`, shared with the timed program), or the first one
/// that would leave 64 bits: refused here, before the lock and the build.
fn place_t1(t1: &Value) -> Result<Vec<Value>, Stop> {
    let whole = |key: &str| t1[key].as_u64().unwrap_or(0);
    let mut placed = Vec::new();
    for rate in t1["rates"].as_array().into_iter().flatten() {
        let part = |key: &str| {
            rate[key]
                .as_u64()
                .and_then(|n| u32::try_from(n).ok())
                .unwrap_or(1)
        };
        for family in t1["families"].as_array().into_iter().flatten() {
            let family = family.as_str().unwrap_or("");
            let at = span(
                family,
                part("num"),
                part("den"),
                whole("start_index"),
                whole("day_seconds"),
                whole("calls"),
            )
            .map_err(|why| {
                Stop::Usage(format!(
                    "T3DD_PREP_TEMPS_T1_RATES, _FAMILIES, _START_INDEX, _CALLS or                      T3DD_PREP_TEMPS_DAY_SECONDS: {why}"
                ))
            })?;
            let mut written = at.written();
            written["rate"] = rate["text"].clone();
            written["family"] = json!(family);
            placed.push(written);
        }
    }
    Ok(placed)
}

/// Every setting of the bench, its default when unset; a trial lowers the least counts of a
/// measure to one.
pub fn read(trial: bool) -> Result<Settings, Stop> {
    let mut parts = names("T3DD_PREP_TEMPS_PARTS", &PARTS.join(","), &PARTS)?;
    // Run in the order of the demand, whatever the order given.
    parts.sort_by_key(|p| PARTS.iter().position(|q| q == p));
    let seed = whole_setting("T3DD_PREP_TEMPS_SEED", DEFAULT_SEED, 0)?;
    let least = |measure: u64| if trial { 1 } else { measure };
    let samples = whole_setting(
        "T3DD_PREP_TEMPS_SAMPLES",
        DEFAULT_SAMPLES,
        least(LEAST_SAMPLES),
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
        "T3DD_PREP_TEMPS_DAY_SECONDS",
        DEFAULT_DAY_SECONDS,
        1,
        "day",
        &mut day_coverage,
    )?;

    let families_default = FAMILIES.join(",");
    let known_family = |item: &str| {
        FAMILIES
            .iter()
            .find(|f| **f == item)
            .map(|f| (*f).to_owned())
            .ok_or_else(|| format!("unknown '{item}'; known: {}", FAMILIES.join(", ")))
    };
    let mut t1 = json!({
        "rates": covered("T3DD_PREP_TEMPS_T1_RATES", DEFAULT_T1_RATES, rate, "t1rates", &mut t1_coverage)?
            .into_iter().map(rate_json).collect::<Vec<_>>(),
        "families": covered("T3DD_PREP_TEMPS_T1_FAMILIES", &families_default, known_family, "t1families", &mut t1_coverage)?,
        "start_index": covered_whole("T3DD_PREP_TEMPS_T1_START_INDEX", DEFAULT_T1_START_INDEX, 0, "t1start", &mut t1_coverage)?,
        "calls": whole_setting("T3DD_PREP_TEMPS_T1_CALLS", DEFAULT_T1_CALLS, least(LEAST_T1_CALLS))?,
        "day_seconds": day_seconds,
        "samples": samples,
        "warmup_rounds": warmup_rounds,
        "seed": seed,
    });
    if runs("T1") {
        t1["groups_placed"] = json!(place_t1(&t1)?);
    }

    let checkpoints = covered(
        "T3DD_PREP_TEMPS_T2_CHECKPOINTS_SECONDS",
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
    let against_text = setting_text("T3DD_PREP_TEMPS_T2_PLAYED_AGAINST")?
        .unwrap_or_else(|| DEFAULT_T2_PLAYED_AGAINST.to_owned());
    let (played, against) = played_against(&against_text)
        .map_err(|why| Stop::Usage(format!("T3DD_PREP_TEMPS_T2_PLAYED_AGAINST: {why}")))?;
    if Ok((played, against)) != played_against(DEFAULT_T2_PLAYED_AGAINST) {
        t2_coverage.push("t2against".to_owned());
    }
    let t2 = json!({
        "rates": covered("T3DD_PREP_TEMPS_T2_RATES", DEFAULT_T2_RATES, rate, "t2rates", &mut t2_coverage)?
            .into_iter().map(rate_json).collect::<Vec<_>>(),
        "day_seconds": day_seconds,
        "checkpoints_seconds": checkpoints,
        "played": rate_json(played),
        "against": rate_json(against),
        "examples": whole_setting("T3DD_PREP_TEMPS_T2_EXAMPLES", DEFAULT_T2_EXAMPLES, 0)?,
    });

    let days = whole_setting("T3DD_PREP_TEMPS_T3_DAYS", DEFAULT_T3_DAYS, 1)?;
    if days > LARGEST_DAYS {
        return Err(Stop::Usage(format!(
            "T3DD_PREP_TEMPS_T3_DAYS: {days} is more days than a code gives apart ({LARGEST_DAYS})"
        )));
    }
    let t3 = json!({
        "formats": covered("T3DD_PREP_TEMPS_T3_FORMATS", DEFAULT_T3_FORMATS, format, "t3formats", &mut t3_coverage)?,
        "values": whole_setting("T3DD_PREP_TEMPS_T3_VALUES", DEFAULT_T3_VALUES, least(LEAST_T3_VALUES))?,
        "minute_window": whole_setting("T3DD_PREP_TEMPS_T3_MINUTE_WINDOW", DEFAULT_T3_MINUTE_WINDOW, 1)?,
        "days": days,
        "samples": samples,
        "warmup_rounds": warmup_rounds,
        "seed": seed,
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
        "seed": seed,
        "samples": samples,
        "warmup_rounds": warmup_rounds,
        "day_seconds": day_seconds,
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
        assert!(rate("29.97").is_err_and(|why| why.contains("30000/1001")));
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
        assert!(format("70000").is_err_and(|why| why.contains("more than a code holds")));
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
        let t1 = |rates: Value, families: Value, start: u64| {
            json!({
                "rates": rates, "families": families, "start_index": start,
                "day_seconds": 86_400, "calls": 1_000_000,
            })
        };
        let all = json!(FAMILIES);
        let defaults: Vec<Value> = DEFAULT_T1_RATES
            .split(',')
            .filter_map(|r| rate(r).ok())
            .map(rate_json)
            .collect();
        let placed = place_t1(&t1(json!(defaults), all.clone(), DEFAULT_T1_START_INDEX));
        assert!(placed.is_ok_and(|p| p.len() == 18));
        let one_a_second = json!([rate_json((1, 1))]);
        assert!(matches!(
            place_t1(&t1(one_a_second.clone(), json!(["past_64_bits"]), 0)),
            Err(Stop::Usage(_))
        ));
        assert!(place_t1(&t1(one_a_second, json!(["start"]), 0)).is_ok());
        // 10¹¹ steps at 120: `k × 10⁹` leaves 64 bits for the whole forms.
        let game = json!([rate_json((120, 1))]);
        assert!(matches!(
            place_t1(&t1(game, json!(["start"]), 100_000_000_000)),
            Err(Stop::Usage(_))
        ));
    }

    #[test]
    fn the_default_formats_and_rates_are_read() {
        assert!(DEFAULT_T3_FORMATS.split(',').all(|f| format(f).is_ok()));
        for list in [DEFAULT_T1_RATES, DEFAULT_T2_RATES] {
            assert!(list.split(',').all(|r| rate(r).is_ok()), "{list}");
        }
        assert_eq!(
            played_against(DEFAULT_T2_PLAYED_AGAINST),
            Ok(((30, 1), (30000, 1001)))
        );
        assert!(played_against("30").is_err());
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
        let coverage = parts(&["t1families", "day"]);
        assert_eq!(
            bench_runner::variant_name(
                "bench/resultats/P1/prep-temps-rationnel.json",
                &variant_parts(&parts(&PARTS), &coverage)
            ),
            "bench/resultats/P1/prep-temps-rationnel-t1families-day.json"
        );
        assert_eq!(
            bench_runner::variant_name(
                "bench/resultats/P1/prep-temps-rationnel.json",
                &variant_parts(&parts(&["T1"]), &coverage)
            ),
            "bench/resultats/P1/prep-temps-rationnel-t1-t1families-day.json"
        );
    }
}
