//! The time of the world: the date of the audit (`UtcTime`), and the wall clock read at
//! the same instant as the monotonic clock (`WallTime`). Neither orders nor measures the
//! engine, and neither is read in a frame.

use core::fmt;

use crate::error::BaseError;
use crate::text::{
    CLOCK_FIELD_DIGITS, CLOCK_FIELD_STEP, DECIMAL_BASE, LeadingZeros, decimal_digits, read_keyword,
    read_number, write_ascii, write_padded,
};
use crate::time::{self, MonotonicClock, NS_PER_SECOND_SIGNED, Nanos, signed};
use crate::units;

/// Fixed (math): seconds in a minute, signed.
const SECONDS_PER_MINUTE: i64 = signed(time::SECONDS_PER_MINUTE);
/// Fixed (math): seconds in an hour, signed.
const SECONDS_PER_HOUR: i64 = signed(time::SECONDS_PER_HOUR);
/// Fixed (math): seconds in a day, signed.
const SECONDS_PER_DAY: i64 = signed(time::SECONDS_PER_DAY);
/// Fixed (math): hours in a day, signed.
const HOURS_PER_DAY: i64 = signed(time::HOURS_PER_DAY);
/// Fixed (math): minutes in an hour, signed.
const MINUTES_PER_HOUR: i64 = signed(time::MINUTES_PER_HOUR);
/// Fixed (math): months in a year.
const MONTHS_PER_YEAR: i64 = 12;
/// Fixed (math): nanoseconds in a day.
const NS_PER_DAY: i64 = SECONDS_PER_DAY * NS_PER_SECOND_SIGNED;

/// Fixed (math): the proleptic Gregorian calendar repeats every 400 years, which hold
/// 146097 days.
const DAYS_PER_ERA: i64 = 146_097;
/// Fixed (math): the years of that cycle, 400, and the rule of the leap year it ends with.
const YEARS_PER_ERA: i64 = 400;
/// Fixed (math): days of a year without a leap day.
const DAYS_PER_COMMON_YEAR: i64 = 365;
/// Fixed (math): a leap year every 4 years, except every 100 years, except every 400
/// (`YEARS_PER_ERA`).
const YEARS_PER_LEAP: i64 = 4;
/// Fixed (math): the century, whose year is not a leap year unless it ends an era.
const YEARS_PER_CENTURY: i64 = 100;
/// Fixed (math): days of 4 years, less their leap day: 1460.
const DAYS_PER_LEAP_CYCLE_LESS_ONE: i64 = YEARS_PER_LEAP * DAYS_PER_COMMON_YEAR;
/// Fixed (math): days of 100 years: 36524, with 24 leap days, since the hundredth year has
/// none.
const DAYS_PER_CENTURY: i64 =
    YEARS_PER_CENTURY * DAYS_PER_COMMON_YEAR + YEARS_PER_CENTURY / YEARS_PER_LEAP - 1;
/// Fixed (math): days of 400 years, less one: 146096.
const DAYS_PER_ERA_LESS_ONE: i64 = DAYS_PER_ERA - 1;
/// Fixed (math): the days of the long months of the Gregorian calendar.
const DAYS_PER_LONG_MONTH: i64 = 31;
/// Fixed (math): the days of April, June, September and November.
const DAYS_PER_SHORT_MONTH: i64 = 30;
/// Fixed (math): the days of February in a common year; a leap year adds one.
const DAYS_PER_COMMON_FEBRUARY: i64 = 28;
/// Fixed (math): the computation starts its year in March, so that the leap day ends it.
const MARCH: i64 = 3;
/// Fixed (math): counted from March, months of 31 and 30 days alternate in groups of 5
/// months, 153 days: the days before a month are `(153 × month + 2) / 5`, `2` rounding each
/// month down to its first day.
const MONTHS_PER_GROUP: i64 = 5;
/// Fixed (math): the days of a group of 5 months.
const DAYS_PER_MONTH_GROUP: i64 = 153;
/// Fixed (math): what rounds each month of a group down to its first day.
const MONTH_GROUP_ROUNDING: i64 = 2;
/// Fixed (math): days from 0000-03-01, where the computation counts its eras from, to
/// 1970-01-01.
const EPOCH_FROM_ERA_START_DAYS: i64 = 719_468;

/// Fixed (format): the digits of the fraction of a second written: nine, since a `UtcTime`
/// counts nanoseconds, the digits of a nanosecond within a second. RFC 3339 gives the form of
/// the fraction, not its length.
const FRACTION_DIGITS: usize = decimal_digits(units::NS_PER_SECOND) - 1;

/// Fixed (format): the length of the text of a `UtcTime`, `YYYY-MM-DDTHH:MM:SS.nnnnnnnnnZ`.
pub const UTC_TIME_TEXT_BYTES: usize = 30;

/// Fixed (format): the digits of the year of a date: four, from 1677 to 2262.
const YEAR_DIGITS: usize = 4;
/// Fixed (format): where the year of a date starts. Each field starts past the one before
/// and its separator, `-`, `-`, `T`, `:`, `:`; then the fraction past `.`, and `Z` past
/// the fraction.
const YEAR_AT: usize = 0;
/// Fixed (format): where the month starts.
const MONTH_AT: usize = YEAR_AT + YEAR_DIGITS + 1;
/// Fixed (format): where the day starts.
const DAY_AT: usize = MONTH_AT + CLOCK_FIELD_STEP;
/// Fixed (format): where the hour starts.
const HOUR_AT: usize = DAY_AT + CLOCK_FIELD_STEP;
/// Fixed (format): the length of the calendar date at the head of the text of a `UtcTime`,
/// `YYYY-MM-DD` (the full date of RFC 3339, the calendar date of ISO 8601): the bytes before
/// the `T` that starts the time.
pub const DATE_TEXT_BYTES: usize = HOUR_AT - 1;
/// Fixed (format): where the minute starts.
const MINUTE_AT: usize = HOUR_AT + CLOCK_FIELD_STEP;
/// Fixed (format): where the second starts.
const SECOND_AT: usize = MINUTE_AT + CLOCK_FIELD_STEP;
/// Fixed (format): where the fraction, or the zone, may start when reading: past the
/// seconds.
const AFTER_SECONDS_AT: usize = SECOND_AT + CLOCK_FIELD_DIGITS;
/// Fixed (format): where the digits of the fraction start, past its point.
const FRACTION_AT: usize = AFTER_SECONDS_AT + 1;
/// Fixed (format): where the zone starts when written, past the fraction.
const ZONE_AT: usize = FRACTION_AT + FRACTION_DIGITS;
const _: () = assert!(
    ZONE_AT + 1 == UTC_TIME_TEXT_BYTES,
    "the text of a date ends with its zone"
);
/// Fixed (format): the separators of the date, at their places.
const DATE_SEPARATORS: [(usize, u8); 2] = [(MONTH_AT - 1, b'-'), (DAY_AT - 1, b'-')];
/// Fixed (format): the separators of the time of day, at their places.
const TIME_SEPARATORS: [(usize, u8); 2] = [(MINUTE_AT - 1, b':'), (SECOND_AT - 1, b':')];

/// Fixed (format): the form named by `base.text_invalid` when a date cannot be read.
const UTC_TIME_TEXT_FORM: &str =
    "an RFC 3339 date, as `2026-11-19T08:30:00.000000000Z`, between the years 1677 and 2262";
/// Fixed (format): the form named when a time scale cannot be read.
const TIME_SCALE_TEXT_FORM: &str = "`utc` or `tai`";
/// Fixed (format): the form named when a source of the wall clock cannot be read.
const WALL_SOURCE_TEXT_FORM: &str = "`system`, `ptp`, `timecode` or `given`";

/// The date of the world for the audit and for files: nanoseconds since the Unix epoch, in
/// universal time. It never orders nor measures anything, and is never read in a frame.
///
/// Text form: RFC 3339, always with nine digits of fraction and `Z`
/// (`2026-11-19T08:30:00.000000000Z`).
#[derive(Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord, Debug)]
pub struct UtcTime(pub i64);

/// Reads the date of the world.
#[derive(Clone, Copy, Debug)]
pub struct UtcClock;

impl UtcClock {
    /// The date now, from the clock of the system. Beyond the years 1677 to 2262, which 64
    /// bits of nanoseconds hold, it is held at the nearest bound. In the browser
    /// (`wasm32-unknown-unknown`), where the standard library has no clock of the system and
    /// reading it panics: from the source the host of the page gave
    /// (`UtcClock::set_host_source`), or the epoch, `UtcTime(0)`, until it gives one.
    pub fn now() -> UtcTime {
        date_source::now()
    }
}

/// Where the date comes from: the clock of the system.
#[cfg(not(all(target_arch = "wasm32", target_os = "unknown")))]
mod date_source {
    use std::time::{SystemTime, UNIX_EPOCH};

    use super::{UtcTime, WallSource};

    /// Fixed (structure): what a reading of the wall clock says of its source.
    pub(super) const KIND: WallSource = WallSource::System;

    /// The date now, from the clock of the system, held at the bounds of 64 bits. Under the
    /// analysis for the web, which judges the host side too when a crate of macros depends
    /// on this one, it states that it expects the date of the system refused there.
    #[cfg_attr(
        all(
            t3dd_web_analysis,
            not(all(target_arch = "wasm32", target_os = "unknown"))
        ),
        expect(
            clippy::disallowed_methods,
            reason = "the host side of the date of the engine itself: never compiled for the browser"
        )
    )]
    pub(super) fn now() -> UtcTime {
        let ns = match SystemTime::now().duration_since(UNIX_EPOCH) {
            Ok(after) => i64::try_from(after.as_nanos()).unwrap_or(i64::MAX),
            Err(before) => i64::try_from(before.duration().as_nanos()).map_or(i64::MIN, |ns| -ns),
        };
        UtcTime(ns)
    }
}

/// In the browser, where the date comes from: a source the host of the page gives, once.
#[cfg(all(target_arch = "wasm32", target_os = "unknown"))]
use given_date as date_source;

/// The date given by the host of the page, everything of it in one place: the source of
/// the date in the browser; compiled for the tests too, which run natively.
#[cfg(any(test, all(target_arch = "wasm32", target_os = "unknown")))]
mod given_date {
    use std::sync::OnceLock;

    use super::{UtcClock, UtcTime, WallSource};

    /// Fixed (structure): what a reading of the wall clock says of its source: given by the
    /// host.
    pub(super) const KIND: WallSource = WallSource::Given;

    /// A source of the date given from outside, once: the epoch until it is given, a second
    /// source refused and the first kept.
    struct GivenDate(OnceLock<fn() -> UtcTime>);

    impl GivenDate {
        /// No source yet.
        const fn new() -> Self {
            Self(OnceLock::new())
        }

        /// The date from the source given, or the epoch, `UtcTime(0)`, until one is.
        fn read(&self) -> UtcTime {
            self.0.get().map_or(UtcTime(0), |read| read())
        }

        /// Takes `read` as the source, if none was given: says whether it was taken.
        fn give(&self, read: fn() -> UtcTime) -> bool {
            self.0.set(read).is_ok()
        }
    }

    /// The source of the date, given once by the host of the page.
    static HOST_SOURCE: GivenDate = GivenDate::new();

    /// The date now, from the source given, or the epoch until one is.
    pub(super) fn now() -> UtcTime {
        HOST_SOURCE.read()
    }

    impl UtcClock {
        /// Gives the clock its source of the date in the browser: once, by the host of the
        /// page, before the first date is read. Says whether it was taken: a second source
        /// is refused, the first stays.
        #[must_use]
        pub fn set_host_source(read: fn() -> UtcTime) -> bool {
            HOST_SOURCE.give(read)
        }
    }

    #[cfg(test)]
    mod tests {
        use super::*;

        /// A date some seconds past the epoch.
        fn first() -> UtcTime {
            UtcTime(1_000_000_000)
        }

        /// Another date, refused once a source is given.
        fn second() -> UtcTime {
            UtcTime(2_000_000_000)
        }

        #[test]
        fn given_date_is_the_epoch_until_given_and_keeps_its_first_source() {
            let given = GivenDate::new();
            assert_eq!(given.read(), UtcTime(0));
            assert!(given.give(first));
            assert_eq!(given.read(), first());
            assert!(!given.give(second));
            assert_eq!(given.read(), first());
        }

        /// The only test that gives the source of the process: nothing native reads it.
        #[test]
        fn the_host_source_gives_the_date_and_says_so() {
            assert!(UtcClock::set_host_source(first));
            assert_eq!(now(), first());
            assert!(!UtcClock::set_host_source(second));
            assert_eq!(now(), first());
            assert_eq!(KIND, WallSource::Given);
        }
    }
}

/// The days since 1970-01-01 of a date of the proleptic Gregorian calendar.
fn days_from_civil(year: i64, month: i64, day: i64) -> i64 {
    // The year runs from March, so that the leap day ends it.
    let year = if month < MARCH { year - 1 } else { year };
    let era = year.div_euclid(YEARS_PER_ERA);
    let year_of_era = year.rem_euclid(YEARS_PER_ERA);
    let month_from_march = (month - MARCH).rem_euclid(MONTHS_PER_YEAR);
    let day_of_year =
        (DAYS_PER_MONTH_GROUP * month_from_march + MONTH_GROUP_ROUNDING) / MONTHS_PER_GROUP + day
            - 1;
    let day_of_era = year_of_era * DAYS_PER_COMMON_YEAR + year_of_era / YEARS_PER_LEAP
        - year_of_era / YEARS_PER_CENTURY
        + day_of_year;
    era * DAYS_PER_ERA + day_of_era - EPOCH_FROM_ERA_START_DAYS
}

/// The date `(year, month, day)` of the proleptic Gregorian calendar, `days` after
/// 1970-01-01: the inverse of `days_from_civil`.
fn civil_from_days(days: i64) -> (i64, i64, i64) {
    let shifted = days + EPOCH_FROM_ERA_START_DAYS;
    let era = shifted.div_euclid(DAYS_PER_ERA);
    let day_of_era = shifted.rem_euclid(DAYS_PER_ERA);
    // Leap days removed, to count whole years of 365 days.
    let year_of_era = (day_of_era - day_of_era / DAYS_PER_LEAP_CYCLE_LESS_ONE
        + day_of_era / DAYS_PER_CENTURY
        - day_of_era / DAYS_PER_ERA_LESS_ONE)
        / DAYS_PER_COMMON_YEAR;
    let day_of_year = day_of_era
        - (DAYS_PER_COMMON_YEAR * year_of_era + year_of_era / YEARS_PER_LEAP
            - year_of_era / YEARS_PER_CENTURY);
    let month_from_march =
        (MONTHS_PER_GROUP * day_of_year + MONTH_GROUP_ROUNDING) / DAYS_PER_MONTH_GROUP;
    let day = day_of_year
        - (DAYS_PER_MONTH_GROUP * month_from_march + MONTH_GROUP_ROUNDING) / MONTHS_PER_GROUP
        + 1;
    let month = (month_from_march + MARCH - 1) % MONTHS_PER_YEAR + 1;
    let year = year_of_era + era * YEARS_PER_ERA + i64::from(month < MARCH);
    (year, month, day)
}

/// The days of `month` in `year`.
fn days_in_month(year: i64, month: i64) -> i64 {
    let leap =
        (year % YEARS_PER_LEAP == 0 && year % YEARS_PER_CENTURY != 0) || year % YEARS_PER_ERA == 0;
    match month {
        2 => DAYS_PER_COMMON_FEBRUARY + i64::from(leap),
        4 | 6 | 9 | 11 => DAYS_PER_SHORT_MONTH,
        _ => DAYS_PER_LONG_MONTH,
    }
}

impl UtcTime {
    /// Writes the 30 bytes of the text form.
    pub fn write_text(self, out: &mut [u8; UTC_TIME_TEXT_BYTES]) {
        let days = self.0.div_euclid(NS_PER_DAY);
        let in_day = self.0.rem_euclid(NS_PER_DAY);
        let (year, month, day) = civil_from_days(days);
        let seconds = in_day / NS_PER_SECOND_SIGNED;
        let fields = [
            // Within 64 bits of nanoseconds, the year has four digits.
            (YEAR_AT, YEAR_DIGITS, year),
            (MONTH_AT, CLOCK_FIELD_DIGITS, month),
            (DAY_AT, CLOCK_FIELD_DIGITS, day),
            (HOUR_AT, CLOCK_FIELD_DIGITS, seconds / SECONDS_PER_HOUR),
            (
                MINUTE_AT,
                CLOCK_FIELD_DIGITS,
                seconds / SECONDS_PER_MINUTE % MINUTES_PER_HOUR,
            ),
            (SECOND_AT, CLOCK_FIELD_DIGITS, seconds % SECONDS_PER_MINUTE),
            (FRACTION_AT, FRACTION_DIGITS, in_day % NS_PER_SECOND_SIGNED),
        ];
        for (at, width, value) in fields {
            write_padded(value.unsigned_abs(), width, &mut out[at..]);
        }
        let others = [
            (HOUR_AT - 1, b'T'),
            (FRACTION_AT - 1, b'.'),
            (ZONE_AT, b'Z'),
        ];
        for (at, separator) in DATE_SEPARATORS
            .into_iter()
            .chain(TIME_SEPARATORS)
            .chain(others)
        {
            out[at] = separator;
        }
    }

    /// Reads an RFC 3339 date: `T` or `t`, a fraction of 0 to 9 digits, `Z`, `z` or an
    /// offset `±hh:mm`. A leap second (`60`), more than nine digits of fraction, or a date
    /// beyond the years 1677 to 2262 are refused: they have no exact value here.
    pub fn parse(text: &str) -> Result<Self, BaseError> {
        parse_rfc3339(text.as_bytes())
            .map(Self)
            .ok_or(BaseError::TextInvalid {
                expected: UTC_TIME_TEXT_FORM,
            })
    }
}

/// Reads an RFC 3339 date into nanoseconds since the epoch.
fn parse_rfc3339(bytes: &[u8]) -> Option<i64> {
    let field = |at: usize, digits: usize| -> Option<i64> {
        read_number(bytes.get(at..at + digits)?, LeadingZeros::Allowed)
    };
    let (year, month, day) = (
        field(YEAR_AT, YEAR_DIGITS)?,
        field(MONTH_AT, CLOCK_FIELD_DIGITS)?,
        field(DAY_AT, CLOCK_FIELD_DIGITS)?,
    );
    let (hour, minute, second) = (
        field(HOUR_AT, CLOCK_FIELD_DIGITS)?,
        field(MINUTE_AT, CLOCK_FIELD_DIGITS)?,
        field(SECOND_AT, CLOCK_FIELD_DIGITS)?,
    );
    if DATE_SEPARATORS
        .into_iter()
        .chain(TIME_SEPARATORS)
        .any(|(at, separator)| bytes.get(at) != Some(&separator))
        || !matches!(bytes.get(HOUR_AT - 1), Some(b'T' | b't'))
        || !(1..=MONTHS_PER_YEAR).contains(&month)
        || !(1..=days_in_month(year, month)).contains(&day)
        || hour >= HOURS_PER_DAY
        || minute >= MINUTES_PER_HOUR
        || second >= SECONDS_PER_MINUTE
    {
        return None;
    }
    let mut at = AFTER_SECONDS_AT;
    let mut fraction_ns = 0;
    if bytes.get(at) == Some(&b'.') {
        at += 1;
        let start = at;
        while bytes.get(at).is_some_and(u8::is_ascii_digit) {
            at += 1;
        }
        let digits = at - start;
        if digits == 0 || digits > FRACTION_DIGITS {
            return None;
        }
        let missing = u32::try_from(FRACTION_DIGITS - digits).ok()?;
        fraction_ns = read_number::<i64>(&bytes[start..at], LeadingZeros::Allowed)?
            * i64::from(DECIMAL_BASE).pow(missing);
    }
    let offset_seconds = match bytes.get(at..)? {
        [b'Z' | b'z'] => 0,
        [
            sign @ (b'+' | b'-'),
            hours_tens,
            hours_units,
            b':',
            minutes_tens,
            minutes_units,
        ] => {
            let hours: i64 = read_number(&[*hours_tens, *hours_units], LeadingZeros::Allowed)?;
            let minutes: i64 =
                read_number(&[*minutes_tens, *minutes_units], LeadingZeros::Allowed)?;
            if hours >= HOURS_PER_DAY || minutes >= MINUTES_PER_HOUR {
                return None;
            }
            let magnitude = hours * SECONDS_PER_HOUR + minutes * SECONDS_PER_MINUTE;
            if *sign == b'+' { magnitude } else { -magnitude }
        }
        _ => return None,
    };
    let seconds = days_from_civil(year, month, day) * SECONDS_PER_DAY
        + hour * SECONDS_PER_HOUR
        + minute * SECONDS_PER_MINUTE
        + second
        - offset_seconds;
    i64::try_from(i128::from(seconds) * i128::from(NS_PER_SECOND_SIGNED) + i128::from(fraction_ns))
        .ok()
}

impl fmt::Display for UtcTime {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        let mut out = [0u8; UTC_TIME_TEXT_BYTES];
        self.write_text(&mut out);
        write_ascii(&out, f)
    }
}

/// The time scale of a reading of the wall clock.
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
pub enum TimeScale {
    /// Universal time, with leap seconds: `utc`.
    Utc,
    /// International atomic time, without: `tai`.
    Tai,
}

impl TimeScale {
    /// Fixed (structure): every scale.
    pub const ALL: [TimeScale; 2] = [Self::Utc, Self::Tai];

    /// The text form.
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::Utc => "utc",
            Self::Tai => "tai",
        }
    }

    /// Reads the text form.
    pub fn parse(text: &str) -> Result<Self, BaseError> {
        read_keyword(text, &Self::ALL, Self::as_str, TIME_SCALE_TEXT_FORM)
    }
}

/// Where a reading of the wall clock comes from.
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
pub enum WallSource {
    /// The clock of the system: `system`.
    System,
    /// A precision time protocol on the network: `ptp`.
    Ptp,
    /// A broadcast time code: `timecode`.
    Timecode,
    /// Given by whatever drives the engine: `given`.
    Given,
}

impl WallSource {
    /// Fixed (structure): every source.
    pub const ALL: [WallSource; 4] = [Self::System, Self::Ptp, Self::Timecode, Self::Given];

    /// The text form.
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::System => "system",
            Self::Ptp => "ptp",
            Self::Timecode => "timecode",
            Self::Given => "given",
        }
    }

    /// Reads the text form.
    pub fn parse(text: &str) -> Result<Self, BaseError> {
        read_keyword(text, &Self::ALL, Self::as_str, WALL_SOURCE_TEXT_FORM)
    }
}

/// A reading of the wall clock, the time of the world, taken at the same instant as the
/// monotonic clock: to keep in step with another machine, a broadcast time code or a
/// precision clock of the network. `Nanos` stays the time of the engine.
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
pub struct WallTime {
    /// Nanoseconds since the Unix epoch, on `scale`.
    pub since_unix_ns: i64,
    /// The time scale.
    pub scale: TimeScale,
    /// Where the reading comes from.
    pub source: WallSource,
    /// How long the reading may have taken: it happened between `at` and
    /// `at + uncertainty_ns` on the monotonic clock.
    pub uncertainty_ns: u32,
    /// The monotonic instant of the reading.
    pub at: Nanos,
}

impl WallTime {
    /// The date for the audit, when the scale is universal time. `None` on atomic time,
    /// whose difference to universal time (the leap seconds) is not known here.
    pub const fn utc(self) -> Option<UtcTime> {
        match self.scale {
            TimeScale::Utc => Some(UtcTime(self.since_unix_ns)),
            TimeScale::Tai => None,
        }
    }
}

/// Reads the wall clock of the system against the monotonic clock; in the browser, the
/// date the host of the page gives (`UtcClock::set_host_source`).
#[derive(Clone, Copy, Debug)]
pub struct WallClock;

impl WallClock {
    /// Reads the clock of the system between two readings of `clock`; the gap between
    /// them is the uncertainty. Never in a frame: by a service, a device thread or a
    /// command. In the browser, the date is the one the host of the page gives
    /// (`UtcClock::set_host_source`), and the reading says so: `WallSource::Given`.
    pub fn sample(clock: &MonotonicClock) -> WallTime {
        let before = clock.now();
        let since_unix_ns = UtcClock::now().0;
        let after = clock.now();
        WallTime {
            since_unix_ns,
            scale: TimeScale::Utc,
            source: date_source::KIND,
            // A reading of the clock of the system, or in the browser of the source the
            // host gives, takes far less than four seconds.
            uncertainty_ns: crate::integer::saturated_u32_of(after.saturating_since(before).0),
            at: before,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::HasErrorCode;
    use crate::error::codes;
    use crate::test_support::{Outcome, check_keyword_list};

    /// Readings of the wall clock checked.
    const SAMPLES: usize = 10_000;

    /// The days of each month, a leap year every 4 years but not every 100, except every 400.
    #[test]
    fn days_of_each_month() {
        let common = [31, 28, 31, 30, 31, 30, 31, 31, 30, 31, 30, 31];
        for (year, leap) in [(2000, true), (1900, false), (2024, true), (2023, false)] {
            for (month, days) in (1..).zip(common) {
                let expected = if month == 2 && leap { days + 1 } else { days };
                assert_eq!(days_in_month(year, month), expected, "{year}-{month}");
            }
        }
    }

    #[test]
    fn wall_time_sample_brackets_monotonic() {
        let clock = MonotonicClock::start();
        let mut previous_at = Nanos(0);
        for _ in 0..SAMPLES {
            let before = clock.now();
            let sample = WallClock::sample(&clock);
            let after = clock.now();
            assert!(sample.at >= before && sample.at >= previous_at);
            assert!(sample.at.0 + u64::from(sample.uncertainty_ns) <= after.0);
            assert_eq!(
                (sample.scale, sample.source),
                (TimeScale::Utc, WallSource::System)
            );
            assert_eq!(sample.utc(), Some(UtcTime(sample.since_unix_ns)));
            previous_at = sample.at;
        }
        let atomic = WallTime {
            scale: TimeScale::Tai,
            ..WallClock::sample(&clock)
        };
        assert_eq!(atomic.utc(), None);
    }

    #[test]
    fn utc_time_text_roundtrip() {
        for (ns, written) in [
            (0, "1970-01-01T00:00:00.000000000Z"),
            (-1, "1969-12-31T23:59:59.999999999Z"),
            (951_782_400_000_000_000, "2000-02-29T00:00:00.000000000Z"),
            (i64::MAX, "2262-04-11T23:47:16.854775807Z"),
            (i64::MIN, "1677-09-21T00:12:43.145224192Z"),
        ] {
            assert_eq!(UtcTime(ns).to_string(), written);
            assert_eq!(UtcTime::parse(written), Ok(UtcTime(ns)), "{written}");
        }
        let now = UtcClock::now();
        assert_eq!(UtcTime::parse(&now.to_string()), Ok(now));
        // Offsets, short fractions and lower case.
        let expected = UtcTime(
            951_782_400_000_000_000
                + (12 * 3600 + 34 * 60 + 56 - 3600) * 1_000_000_000
                + 500_000_000,
        );
        assert_eq!(UtcTime::parse("2000-02-29T12:34:56.5+01:00"), Ok(expected));
        assert_eq!(UtcTime::parse("2000-02-29t11:34:56.500z"), Ok(expected));
        assert_eq!(UtcTime::parse("2000-02-29T11:04:56.5-00:30"), Ok(expected));
        assert_eq!(
            UtcTime::parse("2000-02-29T11:34:56Z"),
            Ok(UtcTime(expected.0 - 500_000_000))
        );
        for bad in [
            "",
            "2001-02-29T00:00:00Z",
            "2000-13-01T00:00:00Z",
            "2000-00-01T00:00:00Z",
            "2000-01-32T00:00:00Z",
            "2000-01-01T24:00:00Z",
            "2000-01-01T00:00:60Z",
            "2000-01-01T00:00:00",
            "2000-01-01 00:00:00Z",
            "2000-01-01T00:00:00.Z",
            "2000-01-01T00:00:00.0000000001Z",
            "2000-01-01T00:00:00+0100",
            "2000-01-01T00:00:00+24:00",
            "2263-01-01T00:00:00Z",
            "1677-01-01T00:00:00Z",
            "2000-01-01T00:00:00ZZ",
        ] {
            assert_eq!(
                UtcTime::parse(bad).map_err(|error| error.code()),
                Err(codes::TEXT_INVALID),
                "{bad}"
            );
        }
    }

    #[test]
    fn calendar_round_trips_every_day_of_four_centuries() {
        let first = days_from_civil(1800, 1, 1);
        let last = days_from_civil(2200, 12, 31);
        let mut expected = (1800, 1, 1);
        for days in first..=last {
            let date = civil_from_days(days);
            assert_eq!(date, expected);
            assert_eq!(days_from_civil(date.0, date.1, date.2), days);
            expected = if date.2 < days_in_month(date.0, date.1) {
                (date.0, date.1, date.2 + 1)
            } else if date.1 < MONTHS_PER_YEAR {
                (date.0, date.1 + 1, 1)
            } else {
                (date.0 + 1, 1, 1)
            };
        }
        assert_eq!(days_from_civil(1970, 1, 1), 0);
    }

    #[test]
    fn wall_texts_stable() {
        for scale in [TimeScale::Utc, TimeScale::Tai] {
            assert_eq!(TimeScale::parse(scale.as_str()), Ok(scale));
        }
        for source in [
            WallSource::System,
            WallSource::Ptp,
            WallSource::Timecode,
            WallSource::Given,
        ] {
            assert_eq!(WallSource::parse(source.as_str()), Ok(source));
        }
        assert_eq!(
            TimeScale::parse("UTC").map_err(|error| error.code()),
            Err(codes::TEXT_INVALID)
        );
        assert_eq!(
            WallSource::parse("ntp").map_err(|error| error.code()),
            Err(codes::TEXT_INVALID)
        );
    }

    #[test]
    fn wall_lists_are_whole() -> Outcome {
        check_keyword_list(
            TimeScale::Utc,
            &TimeScale::ALL,
            |scale| match scale {
                TimeScale::Utc => Some(TimeScale::Tai),
                TimeScale::Tai => None,
            },
            TimeScale::as_str,
            TimeScale::parse("gps"),
        )?;
        check_keyword_list(
            WallSource::System,
            &WallSource::ALL,
            |source| match source {
                WallSource::System => Some(WallSource::Ptp),
                WallSource::Ptp => Some(WallSource::Timecode),
                WallSource::Timecode => Some(WallSource::Given),
                WallSource::Given => None,
            },
            WallSource::as_str,
            WallSource::parse("ntp"),
        )
    }
}
