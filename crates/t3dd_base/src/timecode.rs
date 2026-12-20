//! Time code: hours, minutes, seconds and images, with or without dropped frame numbers.

use crate::error::BaseError;
use crate::rate::{Rate, VIDEO_RATE_DENOMINATOR, VIDEO_RATE_FACTOR};
use crate::text::{
    CLOCK_FIELD_DIGITS, CLOCK_FIELD_STEP, DECIMAL_BASE, LeadingZeros, decimal_digits, read_number,
    write_padded,
};
use crate::time::{
    HOURS_PER_DAY, MINUTES_PER_HOUR, SECONDS_PER_DAY, SECONDS_PER_HOUR, SECONDS_PER_MINUTE,
};

/// Fixed (format): the longest text a `Timecode` can write, its fields at their largest
/// values, valid or not: `255:255:255;65535` (`001-socle-du-moteur-et-reglages/amendements/003-ce-que-la-relecture-complete-de-core-l1-a-corrige.md` point 4): hours,
/// minutes and seconds of 8 bits, each with the separator after it, then images of 16 bits.
pub const TIMECODE_TEXT_BYTES: usize =
    3 * (decimal_digits(u8::MAX as u64) + 1) + FRAME_FIELD_MAX_DIGITS;

/// Fixed (format): the form named by `base.text_invalid` when a time code cannot be read.
const TIMECODE_TEXT_FORM: &str = "a time code, `hh:mm:ss:ff`, or `hh:mm:ss;ff` with dropped frame numbers, two digits or more for the images, without a leading zero past two";

/// Fixed (standard): the drop-frame rule skips numbers in every minute except each tenth
/// one (SMPTE ST 12-1).
const MINUTES_PER_DROP_CYCLE: u64 = 10;

/// Fixed (standard): the rates of the drop-frame rule, as `(numerator, denominator, frame
/// numbers skipped per minute)`, 30000/1001 and 60000/1001: the public rule of television
/// time code (SMPTE ST 12-1).
const DROP_FRAME_RATES: [(u32, u32, u64); 2] = [
    (30 * VIDEO_RATE_FACTOR, VIDEO_RATE_DENOMINATOR, 2),
    (60 * VIDEO_RATE_FACTOR, VIDEO_RATE_DENOMINATOR, 4),
];

/// Fixed (format): the first value of the hours, minutes and seconds fields that takes more
/// digits than `CLOCK_FIELD_DIGITS`: the base of the decimals to that power, 100, in the type of
/// the fields.
const FIELD_PAST: u8 = {
    let mut past = 1;
    let mut digits = 0;
    while digits < CLOCK_FIELD_DIGITS {
        past *= DECIMAL_BASE;
        digits += 1;
    }
    past
};

/// Fixed (format): the digits of the image field written at least: two.
const FRAME_FIELD_MIN_DIGITS: usize = 2;

/// Fixed (format): the most digits of the image field read, enough for `u16::MAX`: 5.
const FRAME_FIELD_MAX_DIGITS: usize = decimal_digits(u16::MAX as u64);

/// Fixed (format): where the hours start in the text.
const HOURS_AT: usize = 0;

/// Fixed (format): where the minutes start, past the hours and their separator.
const MINUTES_AT: usize = HOURS_AT + CLOCK_FIELD_STEP;

/// Fixed (format): where the seconds start, past the minutes and their separator.
const SECONDS_AT: usize = MINUTES_AT + CLOCK_FIELD_STEP;

/// Fixed (format): where the images start, past the seconds and their separator, `:` or
/// `;`.
const FRAMES_AT: usize = SECONDS_AT + CLOCK_FIELD_STEP;

/// How a time code counts at a format: images per time code second, and frame numbers
/// skipped per dropping minute (0 without the rule).
#[derive(Clone, Copy, Debug)]
struct Counting {
    per_second: u64,
    dropped: u64,
}

impl Counting {
    /// The counting of `format`, or why it has none. Constant: `TimecodeFormat::check`
    /// runs it at compile time.
    const fn of(format: TimecodeFormat) -> Result<Self, BaseError> {
        let rate = format.rate;
        let per_second = if rate.is_whole() {
            rate.num()
        } else if rate.den() == VIDEO_RATE_DENOMINATOR
            && rate.num().is_multiple_of(VIDEO_RATE_FACTOR)
        {
            rate.num() / VIDEO_RATE_FACTOR
        } else {
            return Err(BaseError::TimecodeRateInvalid { rate });
        };
        // The image field is 16 bits: the images of a second must fit it. Widening cast:
        // exact.
        if per_second > u16::MAX as u32 {
            return Err(BaseError::TimecodeRateInvalid { rate });
        }
        let dropped = if format.drop_frame {
            let mut at = 0;
            loop {
                if at == DROP_FRAME_RATES.len() {
                    return Err(BaseError::TimecodeDropFrameInvalid { rate });
                }
                let (num, den, dropped) = DROP_FRAME_RATES[at];
                if num == rate.num() && den == rate.den() {
                    break dropped;
                }
                at += 1;
            }
        } else {
            0
        };
        // Widening cast: exact.
        Ok(Self {
            per_second: per_second as u64,
            dropped,
        })
    }

    /// Images in a minute where numbers are skipped.
    fn per_dropping_minute(self) -> u64 {
        self.per_second * SECONDS_PER_MINUTE - self.dropped
    }

    /// Images in a cycle of ten minutes: one minute without skipped numbers, nine with.
    fn per_drop_cycle(self) -> u64 {
        self.per_second * SECONDS_PER_MINUTE * MINUTES_PER_DROP_CYCLE
            - (MINUTES_PER_DROP_CYCLE - 1) * self.dropped
    }

    /// Images in a day.
    fn per_day(self) -> u64 {
        if self.dropped == 0 {
            self.per_second * SECONDS_PER_DAY
        } else {
            self.per_drop_cycle() * (HOURS_PER_DAY * MINUTES_PER_HOUR / MINUTES_PER_DROP_CYCLE)
        }
    }
}

/// The format of a time code: its rate, and whether frame numbers are dropped (only at
/// 30000/1001 and 60000/1001).
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
pub struct TimecodeFormat {
    /// The rate of the images.
    pub rate: Rate,
    /// Whether the drop-frame rule applies.
    pub drop_frame: bool,
}

impl TimecodeFormat {
    /// Whether a time code can be counted at this format: a whole rate or a video rate
    /// (`n × 1000 / 1001`) whose images of a second fit 16 bits
    /// (`base.timecode_rate_invalid`), and dropped frame numbers only at 30000/1001 and
    /// 60000/1001 (`base.timecode_drop_frame_invalid`). Constant: the derivation of the
    /// reflection checks a fixed format at compile time.
    pub const fn check(self) -> Result<(), BaseError> {
        match Counting::of(self) {
            Ok(_) => Ok(()),
            Err(error) => Err(error),
        }
    }
}

/// A time code: hours, minutes, seconds, images. With dropped frame numbers, at the start
/// of every minute that is not a multiple of ten, numbers 0 and 1 are skipped at
/// 30000/1001 (0 to 3 at 60000/1001): no image is lost, only numbers, so the time code
/// keeps up with the clock. Conversions with image indices are exact both ways; past 24
/// hours, the days are given apart, never folded in silence.
///
/// Text form: `01:00:00:00`, and `01:00:00;00` (a semicolon before the images) with
/// dropped frame numbers.
#[derive(Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord, Debug)]
pub struct Timecode {
    /// Hours, below 24.
    pub hours: u8,
    /// Minutes, below 60.
    pub minutes: u8,
    /// Seconds, below 60.
    pub seconds: u8,
    /// Images within the second, below the images per time code second.
    pub frames: u16,
}

impl Timecode {
    /// The time code of image `index`, and the days elapsed before it.
    pub fn from_index(index: u64, format: TimecodeFormat) -> Result<(Timecode, u32), BaseError> {
        let counting = Counting::of(format)?;
        let per_day = counting.per_day();
        let days = u32::try_from(index / per_day).map_err(|_| BaseError::TimecodeOutOfRange)?;
        let in_day = index % per_day;
        let number = if counting.dropped == 0 {
            in_day
        } else {
            // Add back the numbers skipped before this image.
            let cycles = in_day / counting.per_drop_cycle();
            let in_cycle = in_day % counting.per_drop_cycle();
            let skipped_in_cycle = if in_cycle < counting.dropped {
                0
            } else {
                counting.dropped * ((in_cycle - counting.dropped) / counting.per_dropping_minute())
            };
            in_day + (MINUTES_PER_DROP_CYCLE - 1) * counting.dropped * cycles + skipped_in_cycle
        };
        let total_seconds = number / counting.per_second;
        let out_of_range = |_| BaseError::TimecodeOutOfRange;
        let timecode = Timecode {
            hours: u8::try_from(total_seconds / SECONDS_PER_HOUR).map_err(out_of_range)?,
            minutes: u8::try_from(total_seconds / SECONDS_PER_MINUTE % MINUTES_PER_HOUR)
                .map_err(out_of_range)?,
            seconds: u8::try_from(total_seconds % SECONDS_PER_MINUTE).map_err(out_of_range)?,
            frames: u16::try_from(number % counting.per_second).map_err(out_of_range)?,
        };
        Ok((timecode, days))
    }

    /// The index of the image this time code names, within its day. A field out of range
    /// is refused with `base.timecode_out_of_range`, a skipped frame number with
    /// `base.timecode_skipped`.
    pub fn to_index(self, format: TimecodeFormat) -> Result<u64, BaseError> {
        let counting = Counting::of(format)?;
        let (hours, minutes, seconds, frames) = (
            u64::from(self.hours),
            u64::from(self.minutes),
            u64::from(self.seconds),
            u64::from(self.frames),
        );
        if hours >= HOURS_PER_DAY
            || minutes >= MINUTES_PER_HOUR
            || seconds >= SECONDS_PER_MINUTE
            || frames >= counting.per_second
        {
            return Err(BaseError::TimecodeOutOfRange);
        }
        if seconds == 0 && minutes % MINUTES_PER_DROP_CYCLE != 0 && frames < counting.dropped {
            return Err(BaseError::TimecodeSkipped);
        }
        let total_minutes = hours * MINUTES_PER_HOUR + minutes;
        let number = (total_minutes * SECONDS_PER_MINUTE + seconds) * counting.per_second + frames;
        // Never below zero: each minute holds more images than it skips numbers.
        Ok(number - counting.dropped * (total_minutes - total_minutes / MINUTES_PER_DROP_CYCLE))
    }

    /// Writes the text form, with a semicolon before the images when `drop_frame`;
    /// returns its length in bytes.
    pub fn write_text(self, drop_frame: bool, out: &mut [u8; TIMECODE_TEXT_BYTES]) -> usize {
        let mut len = write_padded(u64::from(self.hours), CLOCK_FIELD_DIGITS, out);
        out[len] = b':';
        len += 1;
        len += write_padded(u64::from(self.minutes), CLOCK_FIELD_DIGITS, &mut out[len..]);
        out[len] = b':';
        len += 1;
        len += write_padded(u64::from(self.seconds), CLOCK_FIELD_DIGITS, &mut out[len..]);
        out[len] = if drop_frame { b';' } else { b':' };
        len += 1;
        len + write_padded(
            u64::from(self.frames),
            FRAME_FIELD_MIN_DIGITS,
            &mut out[len..],
        )
    }

    /// Whether the text form of this time code reads back (`parse` of `write_text`): the
    /// hours, the minutes and the seconds take two digits each, below 100; the images any
    /// count. Refused with the error `parse` gives that text. Without writing it: what a time
    /// code given typed is checked with, as its text would be read.
    pub fn check_text_form(self) -> Result<(), BaseError> {
        if [self.hours, self.minutes, self.seconds]
            .into_iter()
            .all(|field| field < FIELD_PAST)
        {
            Ok(())
        } else {
            Err(BaseError::TextInvalid {
                expected: TIMECODE_TEXT_FORM,
            })
        }
    }

    /// Reads the text form; returns the time code and whether it is written with dropped
    /// frame numbers. The ranges of the fields are checked against a format by `to_index`.
    pub fn parse(text: &str) -> Result<(Timecode, bool), BaseError> {
        let invalid = BaseError::TextInvalid {
            expected: TIMECODE_TEXT_FORM,
        };
        let bytes = text.as_bytes();
        // `hh:mm:ss`, then the separator of the images and the images.
        let field = |at: usize| {
            bytes
                .get(at..at + CLOCK_FIELD_DIGITS)
                .and_then(|digits| read_number::<u8>(digits, LeadingZeros::Allowed))
                .ok_or(invalid)
        };
        let frames_text = bytes.get(FRAMES_AT..).ok_or(invalid)?;
        if bytes.get(MINUTES_AT - 1) != Some(&b':')
            || bytes.get(SECONDS_AT - 1) != Some(&b':')
            || !(FRAME_FIELD_MIN_DIGITS..=FRAME_FIELD_MAX_DIGITS).contains(&frames_text.len())
        {
            return Err(invalid);
        }
        let drop_frame = match bytes.get(FRAMES_AT - 1) {
            Some(b':') => false,
            Some(b';') => true,
            _ => return Err(invalid),
        };
        let timecode = Timecode {
            hours: field(HOURS_AT)?,
            minutes: field(MINUTES_AT)?,
            seconds: field(SECONDS_AT)?,
            // Two digits may start with a zero (`05`); more may not, so that each value
            // has one text.
            frames: read_number(
                frames_text,
                if frames_text.len() > FRAME_FIELD_MIN_DIGITS {
                    LeadingZeros::Refused
                } else {
                    LeadingZeros::Allowed
                },
            )
            .ok_or(invalid)?,
        };
        Ok((timecode, drop_frame))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::HasErrorCode;
    use crate::error::codes;
    use crate::test_support::{Outcome, refused};

    /// Image indices checked from zero at each format.
    const INDICES_CHECKED: u64 = 1_000_000;

    /// The text form of a time code reads back exactly when `check_text_form` accepts it, with
    /// the same refusal, at the edges of two digits and of a byte.
    #[test]
    fn the_text_form_is_checked_as_it_reads_back() {
        let edges = [0_u8, 99, 100, 255];
        for hours in edges {
            for minutes in edges {
                for seconds in edges {
                    for frames in [0_u16, 99, 100, u16::MAX] {
                        let timecode = Timecode {
                            hours,
                            minutes,
                            seconds,
                            frames,
                        };
                        for drop_frame in [false, true] {
                            let mut out = [0u8; TIMECODE_TEXT_BYTES];
                            let len = timecode.write_text(drop_frame, &mut out);
                            let text = core::str::from_utf8(&out[..len]).unwrap_or_default();
                            let read = Timecode::parse(text).map(|_| ());
                            assert_eq!(read, timecode.check_text_form(), "{timecode:?}");
                        }
                    }
                }
            }
        }
    }

    /// Images checked on each side of the end of a day.
    const AROUND_A_DAY: u64 = 10_000;

    /// Pairs computed from the drop-frame rule, each checked apart by
    /// `fixture_values_hold_by_counting_minutes`.
    const FIXTURE: &str = include_str!("../tests/fixtures/timecode.txt");

    /// The rows of the public reference values, comments and blank lines left out: each line
    /// with its five fields (rate, mode, index, days, text).
    fn fixture_rows() -> Outcome<Vec<(&'static str, [&'static str; 5])>> {
        FIXTURE
            .lines()
            .filter(|line| !line.starts_with('#') && !line.trim().is_empty())
            .map(|line| {
                let fields: Vec<&str> = line.split_whitespace().collect();
                let &[rate, mode, index, days, written] = fields.as_slice() else {
                    return Err(format!("a fixture line has five fields: {line}").into());
                };
                Ok((line, [rate, mode, index, days, written]))
            })
            .collect()
    }

    fn time_format(num: u32, den: u32, drop_frame: bool) -> Result<TimecodeFormat, BaseError> {
        Ok(TimecodeFormat {
            rate: Rate::new(num, den)?,
            drop_frame,
        })
    }

    fn text(timecode: Timecode, drop_frame: bool) -> Outcome<String> {
        let mut out = [0u8; TIMECODE_TEXT_BYTES];
        let len = timecode.write_text(drop_frame, &mut out);
        Ok(String::from_utf8(out[..len].to_vec())?)
    }

    /// Index to time code and back, over `indices`; each time code after the one before,
    /// except across the end of a day.
    fn roundtrip(format: TimecodeFormat, indices: impl Iterator<Item = u64>) -> Outcome {
        let per_day = Counting::of(format)?.per_day();
        let mut previous: Option<(Timecode, u32)> = None;
        for index in indices {
            let (timecode, days) = Timecode::from_index(index, format)?;
            let back = timecode.to_index(format)?;
            assert_eq!(
                u64::from(days) * per_day + back,
                index,
                "{timecode:?} at {format:?}"
            );
            if let Some((before, days_before)) = previous {
                assert!(
                    (days, timecode) > (days_before, before),
                    "{before:?} then {timecode:?}"
                );
            }
            previous = Some((timecode, days));
        }
        Ok(())
    }

    #[test]
    fn timecode_format_checked_in_a_constant() -> Outcome {
        assert_eq!(FRAME_FIELD_MAX_DIGITS, 5);
        assert_eq!(
            DROP_FRAME_RATES,
            [(30_000, 1001, 2), (60_000, 1001, 4)],
            "the rates of the drop-frame rule"
        );
        const FILM: Result<(), BaseError> = TimecodeFormat {
            rate: Rate::whole(24),
            drop_frame: false,
        }
        .check();
        assert_eq!(FILM, Ok(()));
        for (num, den) in [(30_000, 1001), (60_000, 1001), (25, 1), (24_000, 1001)] {
            assert_eq!(time_format(num, den, false)?.check(), Ok(()));
        }
        for (num, den) in [(30_000, 1001), (60_000, 1001)] {
            assert_eq!(time_format(num, den, true)?.check(), Ok(()));
        }
        // Dropped numbers elsewhere, a rate neither whole nor of video, images past 16 bits.
        let rate = Rate::whole(25);
        assert_eq!(
            time_format(25, 1, true)?.check(),
            Err(BaseError::TimecodeDropFrameInvalid { rate })
        );
        for (num, den) in [(1, 3), (70_000, 1)] {
            let rate = Rate::new(num, den)?;
            assert_eq!(
                time_format(num, den, false)?.check(),
                Err(BaseError::TimecodeRateInvalid { rate })
            );
        }
        Ok(())
    }

    #[test]
    fn timecode_drop_frame_roundtrip() -> Outcome {
        for (num, den) in [(30_000, 1001), (60_000, 1001)] {
            for drop_frame in [true, false] {
                let format = time_format(num, den, drop_frame)?;
                roundtrip(format, 0..INDICES_CHECKED)?;
                let per_day = Counting::of(format)?.per_day();
                roundtrip(format, per_day - AROUND_A_DAY..per_day + AROUND_A_DAY)?;
            }
        }
        // The public reference values.
        let mut lines = 0;
        for (line, [rate, mode, index, days, written]) in fixture_rows()? {
            let drop_frame = mode == "drop";
            let format = TimecodeFormat {
                rate: Rate::parse(rate)?,
                drop_frame,
            };
            let index: u64 = index.parse()?;
            let days: u32 = days.parse()?;
            let (timecode, found_days) = Timecode::from_index(index, format)?;
            assert_eq!(
                (text(timecode, drop_frame)?.as_str(), found_days),
                (written, days),
                "{line}"
            );
            assert_eq!(
                Timecode::parse(written),
                Ok((timecode, drop_frame)),
                "{line}"
            );
            let per_day = Counting::of(format)?.per_day();
            assert_eq!(
                timecode.to_index(format),
                Ok(index - u64::from(days) * per_day),
                "{line}"
            );
            lines += 1;
        }
        assert!(lines >= 20, "the fixture lost lines");
        Ok(())
    }

    /// The index of a time code text, counted the slow way, apart from the code tested:
    /// minute by minute from midnight, each minute holding its images less the numbers it
    /// skips. `per_second` and `skipped` are given by hand.
    fn index_by_counting_minutes(
        written: &str,
        days: u64,
        per_second: u64,
        skipped: u64,
    ) -> Outcome<u64> {
        let fields: Vec<u64> = written
            .split([':', ';'])
            .map(str::parse)
            .collect::<Result<_, _>>()?;
        let &[hours, minutes, seconds, frames] = fields.as_slice() else {
            return Err(format!("a time code has four fields: {written}").into());
        };
        let skipped_in = |minute: u64| {
            if minute.is_multiple_of(10) {
                0
            } else {
                skipped
            }
        };
        let images_in = |minute: u64| per_second * 60 - skipped_in(minute);
        let per_day: u64 = (0..24 * 60).map(images_in).sum();
        let minute = hours * 60 + minutes;
        let before: u64 = (0..minute).map(images_in).sum();
        Ok(days * per_day + before + seconds * per_second + frames - skipped_in(minute))
    }

    #[test]
    fn fixture_values_hold_by_counting_minutes() -> Outcome {
        // Two values worked out by hand at 30000/1001 with dropped numbers: the first
        // minute holds 1800 images, and each of the next nine 1798.
        assert_eq!(index_by_counting_minutes("00:01:00;02", 0, 30, 2)?, 1800);
        assert_eq!(index_by_counting_minutes("00:10:00;00", 0, 30, 2)?, 17_982);
        for (line, [rate, mode, index, days, written]) in fixture_rows()? {
            // Images per time code second, and numbers skipped per minute, by hand.
            let (per_second, skipped) = match (rate, mode) {
                ("30000/1001", "drop") => (30, 2),
                ("60000/1001", "drop") => (60, 4),
                ("30000/1001", "nondrop") => (30, 0),
                ("24000/1001", "nondrop") => (24, 0),
                ("25", "nondrop") => (25, 0),
                _ => return Err(format!("no count by hand for: {line}").into()),
            };
            assert_eq!(
                index_by_counting_minutes(written, days.parse()?, per_second, skipped)?,
                index.parse::<u64>()?,
                "{line}"
            );
        }
        Ok(())
    }

    #[test]
    fn timecode_skipped_number_refused() -> Outcome {
        let at = |minutes, frames| Timecode {
            hours: 0,
            minutes,
            seconds: 0,
            frames,
        };
        let ntsc = time_format(30_000, 1001, true)?;
        for frames in [0, 1] {
            assert_eq!(
                at(1, frames).to_index(ntsc),
                Err(BaseError::TimecodeSkipped)
            );
        }
        assert_eq!(at(1, 2).to_index(ntsc), Ok(1800));
        assert_eq!(at(10, 0).to_index(ntsc), Ok(17_982));
        let double = time_format(60_000, 1001, true)?;
        for frames in [0, 1, 2, 3] {
            assert_eq!(
                at(1, frames).to_index(double).map_err(|error| error.code()),
                Err(codes::TIMECODE_SKIPPED)
            );
        }
        assert_eq!(at(1, 4).to_index(double), Ok(3600));
        // Without the rule, no number is skipped.
        assert_eq!(
            at(1, 0).to_index(time_format(30_000, 1001, false)?),
            Ok(1800)
        );
        Ok(())
    }

    #[test]
    fn timecode_format_and_fields_checked() -> Outcome {
        let zero = Timecode {
            hours: 0,
            minutes: 0,
            seconds: 0,
            frames: 0,
        };
        for (num, den) in [(25, 1), (24_000, 1001), (24, 1)] {
            let rate = Rate::new(num, den)?;
            assert_eq!(
                zero.to_index(time_format(num, den, true)?),
                Err(BaseError::TimecodeDropFrameInvalid { rate })
            );
        }
        let half = Rate::new(25, 2)?;
        assert_eq!(
            zero.to_index(time_format(25, 2, false)?),
            Err(BaseError::TimecodeRateInvalid { rate: half })
        );
        assert_eq!(
            Timecode::from_index(0, time_format(100_000, 1, false)?).map_err(|error| error.code()),
            Err(codes::TIMECODE_RATE_INVALID)
        );
        let at_25 = time_format(25, 1, false)?;
        for wrong in [
            Timecode { hours: 24, ..zero },
            Timecode {
                minutes: 60,
                ..zero
            },
            Timecode {
                seconds: 60,
                ..zero
            },
            Timecode { frames: 25, ..zero },
        ] {
            assert_eq!(
                wrong.to_index(at_25),
                Err(BaseError::TimecodeOutOfRange),
                "{wrong:?}"
            );
        }
        // Days past 32 bits.
        assert_eq!(
            Timecode::from_index(u64::MAX, time_format(1, 1, false)?),
            Err(BaseError::TimecodeOutOfRange)
        );
        for wrong in [
            "",
            "00:00:00",
            "00:00:00:0",
            "00-00-00:00",
            "0:00:00:00",
            "00:00:00,00",
            "00:00:00:000000",
            "00:00:00:005",
            "00:00:00:0119",
            "aa:00:00:00",
        ] {
            assert_eq!(
                Timecode::parse(wrong).map_err(|error| error.code()),
                Err(codes::TEXT_INVALID),
                "{wrong}"
            );
        }
        let long = Timecode {
            frames: 119,
            ..zero
        };
        assert_eq!(text(long, false)?, "00:00:00:119");
        assert_eq!(Timecode::parse("00:00:00:119"), Ok((long, false)));
        let short = Timecode { frames: 5, ..zero };
        assert_eq!(Timecode::parse("00:00:00:05"), Ok((short, false)));
        Ok(())
    }

    #[test]
    fn timecode_text_holds_its_largest_fields() -> Outcome {
        // Built by hand, past every range: the text is written whole, never past its buffer.
        let largest = Timecode {
            hours: u8::MAX,
            minutes: u8::MAX,
            seconds: u8::MAX,
            frames: u16::MAX,
        };
        let written = text(largest, true)?;
        assert_eq!(written, "255:255:255;65535");
        assert_eq!(written.len(), TIMECODE_TEXT_BYTES);
        Ok(())
    }

    #[test]
    fn timecode_rate_past_16_bits_names_the_limit() -> Outcome {
        let fast = time_format(96_000, 1, false)?;
        let zero = Timecode {
            hours: 0,
            minutes: 0,
            seconds: 0,
            frames: 0,
        };
        let error = refused(zero.to_index(fast))?;
        assert_eq!(error, BaseError::TimecodeRateInvalid { rate: fast.rate });
        assert!(error.to_string().contains("65535"), "{error}");
        // The largest count that fits is accepted.
        assert_eq!(zero.to_index(time_format(65_535, 1, false)?), Ok(0));
        Ok(())
    }
}
