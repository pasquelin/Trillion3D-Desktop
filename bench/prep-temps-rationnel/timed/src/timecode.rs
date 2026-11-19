//! Part T3, the timecode: `reference_timecode_of_frame` and `reference_frame_of_timecode`, the
//! public rule of the television timecode (SMPTE ST 12-1) written in its shortest form, with and
//! without dropped numbers. Dropped numbers: at the start of each minute that is not a multiple
//! of ten, the numbers 0 and 1 are skipped at 30000/1001, 0 to 3 at 60000/1001; no image is lost,
//! only numbers. A frame past a day gives its days apart, never a code that wraps.
//!
//! Checked on each format: the round trip frame → code → frame on frames taken in a row from 0,
//! drawn over a day, around each change of minute and around each change of day; every code that
//! names a skipped number refused; the days given apart; the public values of `PUBLISHED`. Timed:
//! the conversion each way, on the frames drawn over a day.

use crate::forms::Rate;
use crate::params::Reader;
use crate::stats::{Rng, series, tag};
use bench_runner::{DEFAULT_CLOCK_STEP_CHANGES, clock_step_ns};
use serde_json::{Value, json};
use std::hint::black_box;
use std::time::Instant;

/// Seconds in a minute, minutes in an hour, hours in a day, minutes in a block of the
/// dropped-number rule: the rule's own counts, not settings.
const SECONDS_PER_MINUTE: u64 = 60;
const MINUTES_PER_HOUR: u64 = 60;
const HOURS_PER_DAY: u64 = 24;
const MINUTES_PER_BLOCK: u64 = 10;

/// A timecode format: its rate, the images its code counts in a second (the rate rounded: 30 at
/// 30000/1001), and the numbers dropped at the start of a minute (0: no number dropped).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Format {
    /// The rate of the images.
    pub rate: Rate,
    /// The images the code counts in one of its seconds.
    pub nominal: u64,
    /// The numbers skipped at the start of each minute not a multiple of ten.
    pub dropped: u64,
}

impl Format {
    /// Images in a minute whose first numbers are skipped.
    fn per_short_minute(self) -> u64 {
        self.nominal * SECONDS_PER_MINUTE - self.dropped
    }

    /// Images in a block of ten minutes: one whole minute and nine short ones.
    fn per_block(self) -> u64 {
        self.nominal * SECONDS_PER_MINUTE * MINUTES_PER_BLOCK
            - self.dropped * (MINUTES_PER_BLOCK - 1)
    }

    /// Images in a day of the code (107 892 an hour at 30000/1001 with dropped numbers).
    pub fn per_day(self) -> u64 {
        let minutes = MINUTES_PER_HOUR * HOURS_PER_DAY;
        self.nominal * SECONDS_PER_MINUTE * minutes
            - self.dropped * (minutes - minutes / MINUTES_PER_BLOCK)
    }

    /// The first image of the minute `minute` of the day (0 to 1 439).
    fn first_of_minute(self, minute: u64) -> u64 {
        minute * self.nominal * SECONDS_PER_MINUTE
            - self.dropped * (minute - minute / MINUTES_PER_BLOCK)
    }

    /// `30000/1001` or `30000/1001 drop`.
    pub fn text(self) -> String {
        if self.dropped == 0 {
            self.rate.text()
        } else {
            format!("{} drop", self.rate.text())
        }
    }
}

/// A timecode: days apart, then hours, minutes, seconds and images.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Default)]
pub struct Code {
    /// Whole days before the code.
    pub days: u64,
    /// 0 to 23.
    pub hours: u64,
    /// 0 to 59.
    pub minutes: u64,
    /// 0 to 59.
    pub seconds: u64,
    /// 0 to the images of a second less one.
    pub frames: u64,
}

impl Code {
    /// `01:00:00:00`, `01:00:00;00` with dropped numbers (the design's forms), the days apart
    /// before it (`1d 00:00:00;00`).
    pub fn text(self, dropped: bool) -> String {
        let mark = if dropped { ';' } else { ':' };
        let days = if self.days > 0 {
            format!("{}d ", self.days)
        } else {
            String::new()
        };
        format!(
            "{days}{:02}:{:02}:{:02}{mark}{:02}",
            self.hours, self.minutes, self.seconds, self.frames
        )
    }
}

/// Why a code is refused.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Refused {
    /// The code names a number the rule skips.
    Skipped,
    /// A field past its bound.
    OutOfRange,
}

/// The code of `frame`: the days apart, then the frame of the day, its skipped numbers added
/// back before it is cut into hours, minutes, seconds and images.
pub fn reference_timecode_of_frame(frame: u64, format: Format) -> Code {
    let per_day = format.per_day();
    let (days, mut label) = (frame / per_day, frame % per_day);
    if format.dropped > 0 {
        let (blocks, within) = (label / format.per_block(), label % format.per_block());
        label += format.dropped * (MINUTES_PER_BLOCK - 1) * blocks;
        if within > format.dropped {
            label += format.dropped * ((within - format.dropped) / format.per_short_minute());
        }
    }
    let seconds = label / format.nominal;
    Code {
        days,
        hours: seconds / (SECONDS_PER_MINUTE * MINUTES_PER_HOUR),
        minutes: seconds / SECONDS_PER_MINUTE % MINUTES_PER_HOUR,
        seconds: seconds % SECONDS_PER_MINUTE,
        frames: label % format.nominal,
    }
}

/// The frame of `code`, or why it is refused: a field past its bound, or a skipped number.
pub fn reference_frame_of_timecode(code: Code, format: Format) -> Result<u64, Refused> {
    if code.hours >= HOURS_PER_DAY
        || code.minutes >= MINUTES_PER_HOUR
        || code.seconds >= SECONDS_PER_MINUTE
        || code.frames >= format.nominal
    {
        return Err(Refused::OutOfRange);
    }
    if code.seconds == 0
        && code.frames < format.dropped
        && !code.minutes.is_multiple_of(MINUTES_PER_BLOCK)
    {
        return Err(Refused::Skipped);
    }
    let minutes = code.hours * MINUTES_PER_HOUR + code.minutes;
    let label = (minutes * SECONDS_PER_MINUTE + code.seconds) * format.nominal + code.frames;
    let skipped = format.dropped * (minutes - minutes / MINUTES_PER_BLOCK);
    code.days
        .checked_mul(format.per_day())
        .and_then(|d| d.checked_add(label - skipped))
        .ok_or(Refused::OutOfRange)
}

/// A public value: a frame of a format and its code.
struct Published {
    num: u32,
    den: u32,
    dropped: bool,
    frame: u64,
    code: Code,
}

const fn code(days: u64, hours: u64, minutes: u64, seconds: u64, frames: u64) -> Code {
    Code {
        days,
        hours,
        minutes,
        seconds,
        frames,
    }
}

/// Public values of the rule, each checked both ways on the formats that are run. Their
/// sources (README.md of the bench, « Valeurs publiques ») : the rule of SMPTE ST 12-1, and the
/// counts published for it, 17 982 images in ten minutes and 107 892 in an hour at 29.97 with
/// dropped numbers, 215 784 an hour at 59.94; without dropped numbers, a code counts the rounded
/// rate (`01:00:00:00` is image 108 000 at 30000/1001, 86 400 at 24000/1001).
const PUBLISHED: [Published; 13] = [
    pub_value(30000, true, 0, code(0, 0, 0, 0, 0)),
    pub_value(30000, true, 1799, code(0, 0, 0, 59, 29)),
    pub_value(30000, true, 1800, code(0, 0, 1, 0, 2)),
    pub_value(30000, true, 17_981, code(0, 0, 9, 59, 29)),
    pub_value(30000, true, 17_982, code(0, 0, 10, 0, 0)),
    pub_value(30000, true, 107_892, code(0, 1, 0, 0, 0)),
    pub_value(30000, true, 2_589_407, code(0, 23, 59, 59, 29)),
    pub_value(30000, true, 2_589_408, code(1, 0, 0, 0, 0)),
    pub_value(60000, true, 3599, code(0, 0, 0, 59, 59)),
    pub_value(60000, true, 3600, code(0, 0, 1, 0, 4)),
    pub_value(60000, true, 215_784, code(0, 1, 0, 0, 0)),
    pub_value(30000, false, 108_000, code(0, 1, 0, 0, 0)),
    pub_value(24000, false, 86_400, code(0, 1, 0, 0, 0)),
];

/// A public value at `num/1001`.
const fn pub_value(num: u32, dropped: bool, frame: u64, code: Code) -> Published {
    Published {
        num,
        den: 1001,
        dropped,
        frame,
        code,
    }
}

/// The checks of one family of frames: round trips that fail, days not given apart.
#[derive(Default)]
struct Checked {
    values: u64,
    round_trips_wrong: u64,
    days_not_apart: u64,
}

impl Checked {
    fn check(&mut self, frame: u64, format: Format) {
        self.values += 1;
        let code = reference_timecode_of_frame(frame, format);
        if reference_frame_of_timecode(code, format) != Ok(frame) {
            self.round_trips_wrong += 1;
        }
        let per_day = format.per_day();
        let within = reference_timecode_of_frame(frame % per_day, format);
        if code.days != frame / per_day || within != (Code { days: 0, ..code }) {
            self.days_not_apart += 1;
        }
    }

    fn written(&self) -> Value {
        json!({
            "values": self.values,
            "round_trips_wrong": self.round_trips_wrong,
            "days_not_apart": self.days_not_apart,
        })
    }
}

/// Every code of a day that names a skipped number: how many, how many refused as skipped.
fn skipped_codes(format: Format) -> Value {
    if format.dropped == 0 {
        return json!({ "codes": 0, "refused_as_skipped": 0 });
    }
    let (mut codes, mut refused) = (0u64, 0u64);
    for hours in 0..HOURS_PER_DAY {
        for minutes in (0..MINUTES_PER_HOUR).filter(|m| !m.is_multiple_of(MINUTES_PER_BLOCK)) {
            for frames in 0..format.dropped {
                codes += 1;
                let named = code(0, hours, minutes, 0, frames);
                refused +=
                    u64::from(reference_frame_of_timecode(named, format) == Err(Refused::Skipped));
            }
        }
    }
    json!({ "codes": codes, "refused_as_skipped": refused })
}

/// The public values of `format`, each both ways.
fn published(format: Format) -> Vec<Value> {
    PUBLISHED
        .iter()
        .filter(|p| {
            Rate {
                num: p.num,
                den: p.den,
            } == format.rate
                && p.dropped == (format.dropped > 0)
        })
        .map(|p| {
            let to_code = reference_timecode_of_frame(p.frame, format);
            let to_frame = reference_frame_of_timecode(p.code, format);
            json!({
                "frame": p.frame,
                "code": p.code.text(p.dropped),
                "code_of_frame": to_code.text(p.dropped),
                "frame_of_code": to_frame.ok(),
                "both_ways_right": to_code == p.code && to_frame == Ok(p.frame),
            })
        })
        .collect()
}

/// A duration in whole nanoseconds; past 584 years, the largest.
fn nanos(start: Instant) -> u64 {
    u64::try_from(start.elapsed().as_nanos()).unwrap_or(u64::MAX)
}

/// The time of one pass over `frames`, frame to code.
fn time_to_code(frames: &[u64], format: Format) -> u64 {
    let start = Instant::now();
    for &frame in frames {
        black_box(reference_timecode_of_frame(
            black_box(frame),
            black_box(format),
        ));
    }
    nanos(start)
}

/// The time of one pass over `codes`, code to frame.
fn time_to_frame(codes: &[Code], format: Format) -> u64 {
    let start = Instant::now();
    for &code in codes {
        let _ = black_box(reference_frame_of_timecode(
            black_box(code),
            black_box(format),
        ));
    }
    nanos(start)
}

/// One format: the checks, then the times.
fn one(format: Format, r: &Settings) -> Result<Value, String> {
    if format.nominal == 0 || format.dropped >= format.nominal {
        return Err(format!(
            "{}: no image in a second of the code",
            format.text()
        ));
    }
    let per_day = format.per_day();
    let mut draw = Rng::new(r.seed, tag(&format.text()));
    let drawn: Vec<u64> = (0..r.values).map(|_| draw.below(per_day)).collect();
    let mut in_a_row = Checked::default();
    for frame in 0..r.values {
        in_a_row.check(frame, format);
    }
    let mut over_a_day = Checked::default();
    for &frame in &drawn {
        over_a_day.check(frame, format);
    }
    let mut minute_changes = Checked::default();
    for minute in 1..MINUTES_PER_HOUR * HOURS_PER_DAY {
        let first = format.first_of_minute(minute);
        for frame in first.saturating_sub(r.window)..first + r.window {
            minute_changes.check(frame, format);
        }
    }
    let mut day_changes = Checked::default();
    for day in 1..=r.days {
        let first = day * per_day;
        for frame in first.saturating_sub(r.window)..first + r.window {
            day_changes.check(frame, format);
        }
    }

    let codes: Vec<Code> = drawn
        .iter()
        .map(|&f| reference_timecode_of_frame(f, format))
        .collect();
    let mut order = Rng::new(r.seed, tag(&format!("order {}", format.text())));
    let (mut to_code, mut to_frame) = (Vec::new(), Vec::new());
    let warmup = Instant::now();
    let mut warmup_ns = 0;
    for round in 0..r.warmup_rounds + r.samples {
        if round == r.warmup_rounds {
            warmup_ns = nanos(warmup);
        }
        for way in order.order(2) {
            let ns = if way == 0 {
                time_to_code(&drawn, format)
            } else {
                time_to_frame(&codes, format)
            };
            if round >= r.warmup_rounds {
                let per = ns as f64 / drawn.len() as f64;
                if way == 0 {
                    to_code.push(per)
                } else {
                    to_frame.push(per)
                }
            }
        }
    }
    Ok(json!({
        "format": format.text(),
        "num": format.rate.num,
        "den": format.rate.den,
        "nominal": format.nominal,
        "dropped": format.dropped,
        "images_per_day": per_day,
        "in_a_row_from_0": in_a_row.written(),
        "drawn_over_a_day": over_a_day.written(),
        "around_each_change_of_minute": minute_changes.written(),
        "around_each_change_of_day": day_changes.written(),
        "skipped_codes": skipped_codes(format),
        "published_values": published(format),
        "warmup_ns": warmup_ns,
        "tick_ns_per_conversion": r.step / drawn.len() as f64,
        "ns_per_conversion": {
            "frame_to_code": series(&to_code),
            "code_to_frame": series(&to_frame),
        },
    }))
}

/// The settings of T3, as read.
struct Settings {
    values: u64,
    window: u64,
    days: u64,
    samples: u64,
    warmup_rounds: u64,
    seed: u64,
    step: f64,
}

/// A format `{ "num", "den", "nominal", "dropped" }`.
fn format_of(v: &Value) -> Option<Format> {
    Some(Format {
        rate: crate::params::rate(v)?,
        nominal: v.get("nominal")?.as_u64()?,
        dropped: v.get("dropped")?.as_u64()?,
    })
}

/// Part T3.
pub fn run(r: &Reader) -> Result<Value, String> {
    let formats = r.objects("formats", "a format", format_of)?;
    let settings = Settings {
        values: r.whole("values")?,
        window: r.whole("minute_window")?,
        days: r.whole("days")?,
        samples: r.whole("samples")?,
        warmup_rounds: r.whole("warmup_rounds")?,
        seed: r.whole("seed")?,
        step: clock_step_ns(DEFAULT_CLOCK_STEP_CHANGES)
            .ok_or("the step of the clock cannot be read")?,
    };
    if settings.values == 0 || settings.samples == 0 {
        return Err("values and samples must be at least 1".into());
    }
    let per_format = formats
        .into_iter()
        .map(|f| one(f, &settings))
        .collect::<Result<Vec<_>, _>>()?;
    Ok(json!({
        "clock_step_ns": settings.step,
        "clock_step_changes": DEFAULT_CLOCK_STEP_CHANGES,
        "formats": per_format,
    }))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn format(num: u32, nominal: u64, dropped: u64) -> Format {
        Format {
            rate: Rate { num, den: 1001 },
            nominal,
            dropped,
        }
    }

    #[test]
    fn the_published_values_come_back_both_ways() {
        let formats = [
            format(30000, 30, 2),
            format(60000, 60, 4),
            format(30000, 30, 0),
            format(24000, 24, 0),
        ];
        let mut seen = 0;
        for f in formats {
            for value in published(f) {
                assert_eq!(
                    value["both_ways_right"],
                    json!(true),
                    "{} {value}",
                    f.text()
                );
                seen += 1;
            }
        }
        assert_eq!(seen, PUBLISHED.len());
    }

    #[test]
    fn a_day_holds_the_published_counts() {
        assert_eq!(format(30000, 30, 2).per_day(), 107_892 * 24);
        assert_eq!(format(60000, 60, 4).per_day(), 215_784 * 24);
        assert_eq!(format(30000, 30, 0).per_day(), 108_000 * 24);
        assert_eq!(format(30000, 30, 2).per_block(), 17_982);
    }

    #[test]
    fn skipped_numbers_and_fields_past_their_bounds_are_refused() {
        let drop = format(30000, 30, 2);
        assert_eq!(
            reference_frame_of_timecode(code(0, 0, 1, 0, 1), drop),
            Err(Refused::Skipped)
        );
        assert_eq!(
            reference_frame_of_timecode(code(0, 0, 10, 0, 0), drop),
            Ok(17_982)
        );
        assert_eq!(
            reference_frame_of_timecode(code(0, 0, 0, 0, 30), drop),
            Err(Refused::OutOfRange)
        );
        assert_eq!(
            reference_frame_of_timecode(code(0, 24, 0, 0, 0), drop),
            Err(Refused::OutOfRange)
        );
        // 24 × 54 short minutes a day, two numbers each.
        assert_eq!(
            skipped_codes(drop),
            json!({ "codes": 2592, "refused_as_skipped": 2592 })
        );
        assert_eq!(
            skipped_codes(format(30000, 30, 0)),
            json!({ "codes": 0, "refused_as_skipped": 0 })
        );
    }

    #[test]
    fn days_are_given_apart_and_every_check_passes_on_a_day_s_edges() {
        let drop = format(60000, 60, 4);
        let mut checked = Checked::default();
        for frame in [
            0,
            3599,
            3600,
            drop.per_day() - 1,
            drop.per_day(),
            3 * drop.per_day() + 7,
        ] {
            checked.check(frame, drop);
        }
        assert_eq!(checked.written()["round_trips_wrong"], json!(0));
        assert_eq!(checked.written()["days_not_apart"], json!(0));
        assert_eq!(
            reference_timecode_of_frame(2 * drop.per_day(), drop).text(true),
            "2d 00:00:00;00"
        );
    }

    #[test]
    fn a_short_run_of_the_part_reads_its_settings() {
        let params = json!({
            "formats": [{ "num": 30000, "den": 1001, "nominal": 30, "dropped": 2 }],
            "values": 100, "minute_window": 2, "days": 1, "samples": 1,
            "warmup_rounds": 0, "seed": 1,
        });
        let read = run(&Reader(&params));
        assert!(read.is_ok(), "{read:?}");
        let read = read.unwrap_or_default();
        let one = &read["formats"][0];
        assert_eq!(one["in_a_row_from_0"]["round_trips_wrong"], json!(0));
        assert_eq!(
            one["around_each_change_of_minute"]["values"],
            json!(1439 * 4)
        );
        assert_eq!(one["around_each_change_of_day"]["values"], json!(4));
    }
}
