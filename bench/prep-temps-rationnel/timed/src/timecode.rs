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

use crate::fields;
use crate::forms::Rate;
use crate::span::LARGEST_NOMINAL;
use crate::stats::{nanos, series, stream, tag};
use bench_runner::{ParamsReader, clock_step_changes, clock_step_or_refusal};
use serde_json::{Value, json};
use std::hint::black_box;
use std::time::Instant;

/// Minutes in an hour, hours in a day, minutes in a block of the dropped-number rule: the rule's
/// own counts, not settings (seconds in a minute: `bench_runner::SECONDS_PER_MINUTE`).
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
        self.nominal * bench_runner::SECONDS_PER_MINUTE - self.dropped
    }

    /// Images in a block of ten minutes: one whole minute and nine short ones.
    fn per_block(self) -> u64 {
        self.first_of_minute(MINUTES_PER_BLOCK)
    }

    /// Images in a day of the code (107 892 an hour at 30000/1001 with dropped numbers).
    pub fn per_day(self) -> u64 {
        self.first_of_minute(MINUTES_PER_HOUR * HOURS_PER_DAY)
    }

    /// The first image of the minute `minute` of the day (0 to 1 439; 1 440, the first of the
    /// next day, is the count of a day).
    fn first_of_minute(self, minute: u64) -> u64 {
        minute * self.nominal * bench_runner::SECONDS_PER_MINUTE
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

/// A timecode: days apart, then hours, minutes, seconds and images, in the sizes of the design
/// (`docs/specs/P1-coeur-du-moteur/001-socle-du-moteur-et-reglages/001-core-sommaire-et-validation.md` §3.13: `u8` for hours, minutes and seconds, `u16` for images, `u32` for the days
/// given apart): twelve bytes, so that a pass over 10⁶ codes reads what the engine would.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Default)]
pub struct Code {
    /// Whole days before the code.
    pub days: u32,
    /// 0 to 23.
    pub hours: u8,
    /// 0 to 59.
    pub minutes: u8,
    /// 0 to 59.
    pub seconds: u8,
    /// 0 to the images of a second less one.
    pub frames: u16,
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
/// back before it is cut into hours, minutes, seconds and images. Refused past `u32::MAX` days.
/// The format counts at most `LARGEST_NOMINAL` images a second (`one` refuses the others).
pub fn reference_timecode_of_frame(frame: u64, format: Format) -> Result<Code, Refused> {
    let per_day = format.per_day();
    let days = u32::try_from(frame / per_day).map_err(|_| Refused::OutOfRange)?;
    let mut label = frame % per_day;
    if format.dropped > 0 {
        let (blocks, within) = (label / format.per_block(), label % format.per_block());
        label += format.dropped * (MINUTES_PER_BLOCK - 1) * blocks;
        if within > format.dropped {
            label += format.dropped * ((within - format.dropped) / format.per_short_minute());
        }
    }
    let seconds = label / format.nominal;
    // Each field under its bound: the label is within a day of the code (under 24 hours), the
    // images under the images of a second.
    Ok(Code {
        days,
        hours: (seconds / bench_runner::SECONDS_PER_HOUR) as u8,
        minutes: (seconds / bench_runner::SECONDS_PER_MINUTE % MINUTES_PER_HOUR) as u8,
        seconds: (seconds % bench_runner::SECONDS_PER_MINUTE) as u8,
        frames: (label % format.nominal) as u16,
    })
}

/// The frame of `code`, or why it is refused: a field past its bound, or a skipped number.
pub fn reference_frame_of_timecode(code: Code, format: Format) -> Result<u64, Refused> {
    let (hours, minutes, seconds, frames) = (
        u64::from(code.hours),
        u64::from(code.minutes),
        u64::from(code.seconds),
        u64::from(code.frames),
    );
    if hours >= HOURS_PER_DAY
        || minutes >= MINUTES_PER_HOUR
        || seconds >= bench_runner::SECONDS_PER_MINUTE
        || frames >= format.nominal
    {
        return Err(Refused::OutOfRange);
    }
    if seconds == 0 && frames < format.dropped && !minutes.is_multiple_of(MINUTES_PER_BLOCK) {
        return Err(Refused::Skipped);
    }
    let minutes = hours * MINUTES_PER_HOUR + minutes;
    let label = (minutes * bench_runner::SECONDS_PER_MINUTE + seconds) * format.nominal + frames;
    let skipped = format.dropped * (minutes - minutes / MINUTES_PER_BLOCK);
    u64::from(code.days)
        .checked_mul(format.per_day())
        .and_then(|d| d.checked_add(label - skipped))
        .ok_or(Refused::OutOfRange)
}

/// A public value: a frame of a format and its code.
struct Published {
    rate: Rate,
    dropped: bool,
    frame: u64,
    code: Code,
}

const fn code(days: u32, hours: u8, minutes: u8, seconds: u8, frames: u16) -> Code {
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
    // The public rule and the design's choice together: the code of SMPTE ST 12-1 goes back to
    // `00:00:00;00` after 24 hours; the design counts the days apart (`docs/specs/P1-coeur-du-moteur/001-socle-du-moteur-et-reglages/001-core-sommaire-et-validation.md` §3.13).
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
        rate: Rate { num, den: 1001 },
        dropped,
        frame,
        code,
    }
}

/// The checks of one family of frames: the round trips that fail.
#[derive(Default)]
struct Checked {
    values: u64,
    round_trips_wrong: u64,
}

impl Checked {
    fn check(&mut self, frame: u64, format: Format) {
        self.values += 1;
        let back = reference_timecode_of_frame(frame, format)
            .and_then(|code| reference_frame_of_timecode(code, format));
        if back != Ok(frame) {
            self.round_trips_wrong += 1;
        }
    }

    fn written(&self) -> Value {
        json!({
            fields::VALUES: self.values,
            fields::ROUND_TRIPS_WRONG: self.round_trips_wrong,
        })
    }
}

/// The days given apart, against what the rounded rate alone says, computed apart from the
/// conversions: a day holds `86 400 × nominal` images less the numbers dropped in its 24 × 54
/// short minutes; its last image is `23:59:59` and the last image of a second; the first image
/// of day `d` is `d` days and `00:00:00:00`.
fn days_apart(format: Format, days: u64) -> Value {
    let short_minutes_per_hour = MINUTES_PER_HOUR - MINUTES_PER_HOUR / MINUTES_PER_BLOCK;
    let expected =
        HOURS_PER_DAY * MINUTES_PER_HOUR * bench_runner::SECONDS_PER_MINUTE * format.nominal
            - format.dropped * HOURS_PER_DAY * short_minutes_per_hour;
    // The last of each field, from the rule's counts alone; none read from the conversions.
    let last = (|| {
        Some(Code {
            days: 0,
            hours: u8::try_from(HOURS_PER_DAY - 1).ok()?,
            minutes: u8::try_from(MINUTES_PER_HOUR - 1).ok()?,
            seconds: u8::try_from(bench_runner::SECONDS_PER_MINUTE - 1).ok()?,
            frames: u16::try_from(format.nominal - 1).ok()?,
        })
    })();
    let first_wrong = (1..=days)
        .filter(|&d| {
            let wanted = u32::try_from(d).map(|days| Code {
                days,
                ..Code::default()
            });
            reference_timecode_of_frame(d * expected, format).ok() != wanted.ok()
        })
        .count();
    json!({
        fields::IMAGES_PER_DAY_EXPECTED: expected,
        fields::IMAGES_PER_DAY_RIGHT: format.per_day() == expected,
        fields::LAST_IMAGE_OF_A_DAY_RIGHT: last.is_some()
            && reference_timecode_of_frame(expected - 1, format).ok() == last,
        "first_images_of_a_day_checked": days,
        fields::FIRST_IMAGES_OF_A_DAY_WRONG: first_wrong,
    })
}

/// Every code of a day that names a skipped number: how many, how many refused as skipped.
fn skipped_codes(format: Format) -> Value {
    if format.dropped == 0 {
        return json!({ fields::CODES: 0, fields::REFUSED_AS_SKIPPED: 0 });
    }
    let (mut codes, mut refused) = (0u64, 0u64);
    for hours in 0..HOURS_PER_DAY {
        for minutes in (0..MINUTES_PER_HOUR).filter(|m| !m.is_multiple_of(MINUTES_PER_BLOCK)) {
            for frames in 0..format.dropped {
                codes += 1;
                // Under 24, 60 and the numbers dropped (at most 4): each fits its field.
                let named = code(0, hours as u8, minutes as u8, 0, frames as u16);
                refused +=
                    u64::from(reference_frame_of_timecode(named, format) == Err(Refused::Skipped));
            }
        }
    }
    json!({ fields::CODES: codes, fields::REFUSED_AS_SKIPPED: refused })
}

/// The public values of `format`, each both ways.
fn published(format: Format) -> Vec<Value> {
    PUBLISHED
        .iter()
        .filter(|p| p.rate == format.rate && p.dropped == (format.dropped > 0))
        .map(|p| {
            let to_code = reference_timecode_of_frame(p.frame, format);
            let to_frame = reference_frame_of_timecode(p.code, format);
            json!({
                fields::FRAME: p.frame,
                "code": p.code.text(p.dropped),
                "code_of_frame": to_code.ok().map(|c| c.text(p.dropped)),
                "frame_of_code": to_frame.ok(),
                fields::BOTH_WAYS_RIGHT: to_code == Ok(p.code) && to_frame == Ok(p.frame),
            })
        })
        .collect()
}

/// The time of one pass over `frames`, frame to code.
fn time_to_code(frames: &[u64], format: Format) -> u64 {
    let start = Instant::now();
    for &frame in frames {
        let _ = black_box(reference_timecode_of_frame(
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
    if format.nominal == 0 {
        return Err(format!(
            "{}: the rate rounds to no image in a second of the code",
            format.text()
        ));
    }
    if format.nominal > LARGEST_NOMINAL {
        return Err(format!(
            "{}: more images in a second than a code holds ({LARGEST_NOMINAL})",
            format.text()
        ));
    }
    if format.dropped >= format.nominal {
        return Err(format!(
            "{}: {} numbers dropped of {} in a second",
            format.text(),
            format.dropped,
            format.nominal
        ));
    }
    let per_day = format.per_day();
    let mut draw = stream(r.seed, tag(&format.text()));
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
        .collect::<Result<_, _>>()
        .map_err(|why| format!("{}: a frame of the day has no code: {why:?}", format.text()))?;
    let mut order = stream(r.seed, tag(&format!("order {}", format.text())));
    // Frame to code, then code to frame.
    let mut taken: [Vec<f64>; 2] = Default::default();
    let warmup = Instant::now();
    let mut warmup_ns = 0;
    for round in 0..r.warmup_rounds + r.samples {
        if round == r.warmup_rounds {
            warmup_ns = nanos(warmup);
        }
        for way in order.order(taken.len()) {
            let ns = if way == 0 {
                time_to_code(&drawn, format)
            } else {
                time_to_frame(&codes, format)
            };
            if round >= r.warmup_rounds {
                taken[way].push(ns as f64 / drawn.len() as f64);
            }
        }
    }
    Ok(json!({
        fields::FORMAT: format.text(),
        fields::NUM: format.rate.num,
        fields::DEN: format.rate.den,
        fields::NOMINAL: format.nominal,
        fields::DROPPED: format.dropped,
        "images_per_day": per_day,
        fields::IN_A_ROW_FROM_0: in_a_row.written(),
        fields::DRAWN_OVER_A_DAY: over_a_day.written(),
        fields::AROUND_EACH_CHANGE_OF_MINUTE: minute_changes.written(),
        fields::AROUND_EACH_CHANGE_OF_DAY: day_changes.written(),
        fields::DAYS_APART: days_apart(format, r.days),
        fields::SKIPPED_CODES: skipped_codes(format),
        fields::PUBLISHED_VALUES: published(format),
        "warmup_ns": warmup_ns,
        "tick_ns_per_conversion": r.step / drawn.len() as f64,
        "ns_per_conversion": {
            "frame_to_code": series(&taken[0]),
            "code_to_frame": series(&taken[1]),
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
        nominal: v.get(fields::NOMINAL)?.as_u64()?,
        dropped: v.get(fields::DROPPED)?.as_u64()?,
    })
}

/// Part T3.
pub fn run(r: &ParamsReader) -> Result<Value, String> {
    let formats = r.list(fields::FORMATS, "a format", format_of)?;
    let changes = clock_step_changes()?;
    let settings = Settings {
        values: r.whole(fields::VALUES)?,
        window: r.whole(fields::MINUTE_WINDOW)?,
        days: r.whole(fields::DAYS)?,
        samples: r.whole(fields::SAMPLES)?,
        warmup_rounds: r.whole(fields::WARMUP_ROUNDS)?,
        seed: r.whole(fields::SEED)?,
        step: clock_step_or_refusal(changes)?,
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
        "clock_step_changes": changes,
        fields::FORMATS: per_format,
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
        assert_eq!(
            reference_timecode_of_frame(2 * drop.per_day(), drop).map(|c| c.text(true)),
            Ok("2d 00:00:00;00".to_owned())
        );
        for f in [drop, format(24000, 24, 0), format(30000, 30, 2)] {
            let read = days_apart(f, 3);
            assert_eq!(read["images_per_day_right"], json!(true), "{}", f.text());
            assert_eq!(
                read["last_image_of_a_day_right"],
                json!(true),
                "{}",
                f.text()
            );
            assert_eq!(
                read["first_images_of_a_day_wrong"],
                json!(0),
                "{}",
                f.text()
            );
        }
        assert_eq!(
            days_apart(drop, 1)["images_per_day_expected"],
            json!(5_178_816)
        );
    }

    #[test]
    fn a_code_takes_the_sizes_of_the_design() {
        assert_eq!(std::mem::size_of::<Code>(), 12);
        // The shared bound is the count of the numbers the images field of a code holds: its
        // largest value (the field's zero less one, in its own type) plus one.
        assert_eq!(
            LARGEST_NOMINAL,
            u64::from(Code::default().frames.wrapping_sub(1)) + 1
        );
        assert_eq!(
            reference_timecode_of_frame(u64::MAX, format(30000, 30, 2)),
            Err(Refused::OutOfRange)
        );
    }

    #[test]
    fn a_short_run_of_the_part_reads_its_settings() {
        let params = json!({
            "formats": [{ "num": 30000, "den": 1001, "nominal": 30, "dropped": 2 }],
            "values": 100, "minute_window": 2, "days": 1, "samples": 1,
            "warmup_rounds": 0, "seed": 1,
        });
        let read = run(&ParamsReader::new(&params));
        assert!(read.is_ok(), "{read:?}");
        let read = read.unwrap_or_default();
        let first = &read["formats"][0];
        assert_eq!(first["in_a_row_from_0"]["round_trips_wrong"], json!(0));
        assert_eq!(
            first["around_each_change_of_minute"]["values"],
            json!(1439 * 4)
        );
        assert_eq!(first["around_each_change_of_day"]["values"], json!(4));
        assert_eq!(
            first["days_apart"]["last_image_of_a_day_right"],
            json!(true)
        );
        let refused = |nominal: u64, dropped: u64| {
            let f = Format {
                nominal,
                dropped,
                ..format(30000, 30, 2)
            };
            let s = Settings {
                values: 1,
                window: 1,
                days: 1,
                samples: 1,
                warmup_rounds: 0,
                seed: 1,
                step: 1.0,
            };
            one(f, &s).err().unwrap_or_default()
        };
        assert!(refused(0, 0).contains("no image"));
        assert!(refused(2, 2).contains("2 numbers dropped of 2"));
        assert!(refused(LARGEST_NOMINAL + 1, 0).contains("more images"));
        // At the bound, the last image of a second has its number.
        let at_bound = Format {
            nominal: LARGEST_NOMINAL,
            dropped: 0,
            ..format(30000, 30, 2)
        };
        assert_eq!(
            reference_timecode_of_frame(LARGEST_NOMINAL - 1, at_bound).map(|c| c.frames),
            Ok(u16::MAX)
        );
        assert!(
            one(
                at_bound,
                &Settings {
                    values: 1,
                    window: 1,
                    days: 1,
                    samples: 1,
                    warmup_rounds: 0,
                    seed: 1,
                    step: 1.0,
                }
            )
            .is_ok()
        );
    }
}
