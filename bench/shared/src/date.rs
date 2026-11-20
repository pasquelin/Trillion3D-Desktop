//! The date a result writes, in UTC: one function for every date the benches and the
//! build-time tool write ([`rfc3339_utc`], RFC 3339 to the second), read from the clock of
//! the system in Rust, on every system alike: no program is run (`date` is not on every
//! system), no library is added.
//!
//! The name of a folder of a run ([`utc_stamp`]) is the same date without its separators.

use std::time::{SystemTime, UNIX_EPOCH};

use crate::Stop;

/// Seconds in a day: UTC counts no leap second, as the clock of the system does not.
const SECONDS_PER_DAY: u64 = 86_400;
/// Seconds in an hour.
const SECONDS_PER_HOUR: u64 = 3_600;
/// Seconds in a minute.
const SECONDS_PER_MINUTE: u64 = 60;

/// The separators of the date (`-`) and of the time (`:`) in RFC 3339, left out of the name
/// of a folder: the name stays one word on every system (`:` is refused in a name on
/// Windows).
const STAMP_LEFT_OUT: [char; 2] = ['-', ':'];

/// The date and time, in UTC, `seconds` after 1970-01-01T00:00:00Z, in RFC 3339 to the
/// second: `2026-11-20T01:30:00Z`. The one writing of a date of the benches and of the
/// build-time tool.
pub fn rfc3339_utc(seconds: u64) -> String {
    let (year, month, day) = calendar_date(seconds / SECONDS_PER_DAY);
    let second_of_day = seconds % SECONDS_PER_DAY;
    format!(
        "{year:04}-{month:02}-{day:02}T{:02}:{:02}:{:02}Z",
        second_of_day / SECONDS_PER_HOUR,
        second_of_day % SECONDS_PER_HOUR / SECONDS_PER_MINUTE,
        second_of_day % SECONDS_PER_MINUTE
    )
}

/// The date and time now, in UTC, in RFC 3339 ([`rfc3339_utc`]); a failure when the clock of
/// the system is set before 1970.
pub fn utc_now() -> Result<String, Stop> {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|since| rfc3339_utc(since.as_secs()))
        .map_err(|_| Stop::Failed("the clock of the system is set before 1970".to_owned()))
}

/// The date and time now, in UTC, as the name of a folder: [`utc_now`] without its
/// separators (`20261120T013000Z`).
pub fn utc_stamp() -> Result<String, Stop> {
    utc_now().map(|date| stamp_of(&date))
}

/// The name of a folder a date in RFC 3339 gives: the date without its separators.
fn stamp_of(date: &str) -> String {
    date.replace(STAMP_LEFT_OUT, "")
}

/// The year, the month and the day, in the Gregorian calendar, `days` after 1970-01-01.
///
/// The calendar repeats every 400 years. The days are counted from a 1 March, so that the
/// leap day ends a year instead of cutting it: in such a year, the months from March follow
/// a pattern of 153 days every five months.
fn calendar_date(days: u64) -> (u64, u64, u64) {
    /// Days from 0000-03-01 to 1970-01-01.
    const DAYS_BEFORE_1970: u64 = 719_468;
    const DAYS_PER_400_YEARS: u64 = 146_097;
    const DAYS_PER_100_YEARS: u64 = 36_524;
    const DAYS_PER_4_YEARS: u64 = 1_461;
    const DAYS_PER_YEAR: u64 = 365;
    const DAYS_PER_5_MONTHS: u64 = 153;
    const MONTHS_PER_YEAR: u64 = 12;
    /// Months from March, where the count starts, to the end of the calendar year.
    const MONTHS_FROM_MARCH_TO_DECEMBER: u64 = 10;
    /// The month of March, counted from January.
    const MARCH: u64 = 3;

    let day = days + DAYS_BEFORE_1970;
    let cycle = day / DAYS_PER_400_YEARS;
    let day_of_cycle = day % DAYS_PER_400_YEARS;
    let year_of_cycle = (day_of_cycle - day_of_cycle / (DAYS_PER_4_YEARS - 1)
        + day_of_cycle / DAYS_PER_100_YEARS
        - day_of_cycle / (DAYS_PER_400_YEARS - 1))
        / DAYS_PER_YEAR;
    let day_of_year =
        day_of_cycle - (DAYS_PER_YEAR * year_of_cycle + year_of_cycle / 4 - year_of_cycle / 100);
    // Counted from March: 0 is March, 11 is February.
    let month_from_march = (5 * day_of_year + 2) / DAYS_PER_5_MONTHS;
    let day_of_month = day_of_year - (DAYS_PER_5_MONTHS * month_from_march + 2) / 5 + 1;
    let (month, year_started) = if month_from_march < MONTHS_FROM_MARCH_TO_DECEMBER {
        (month_from_march + MARCH, 0)
    } else {
        (month_from_march + MARCH - MONTHS_PER_YEAR, 1)
    };
    (
        year_of_cycle + cycle * 400 + year_started,
        month,
        day_of_month,
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Known instants, their seconds since 1970 read elsewhere (`calendar.timegm` of Python).
    #[test]
    fn known_instants_are_written_in_rfc_3339() {
        let known: [(u64, &str); 14] = [
            (0, "1970-01-01T00:00:00Z"),
            (86_399, "1970-01-01T23:59:59Z"),
            // The end of a year, and the first second of the next.
            (946_684_799, "1999-12-31T23:59:59Z"),
            (946_684_800, "2000-01-01T00:00:00Z"),
            (1_767_225_599, "2025-12-31T23:59:59Z"),
            (1_767_225_600, "2026-01-01T00:00:00Z"),
            // 29 February: of a year divisible by 400, and of a year divisible by 4.
            (951_782_400, "2000-02-29T00:00:00Z"),
            (1_709_251_199, "2024-02-29T23:59:59Z"),
            (1_709_251_200, "2024-03-01T00:00:00Z"),
            // 2100 is divisible by 100, not by 400: 1 March follows 28 February.
            (4_107_542_399, "2100-02-28T23:59:59Z"),
            (4_107_542_400, "2100-03-01T00:00:00Z"),
            (1_735_689_600, "2025-01-01T00:00:00Z"),
            (1_794_873_599, "2026-11-16T23:59:59Z"),
            (1_795_138_200, "2026-11-20T01:30:00Z"),
        ];
        for (seconds, written) in known {
            assert_eq!(rfc3339_utc(seconds), written, "{seconds}");
        }
    }

    #[test]
    fn the_name_of_a_folder_is_the_date_without_its_separators() {
        assert_eq!(stamp_of(&rfc3339_utc(1_795_138_200)), "20261120T013000Z");
        let now = utc_stamp();
        assert!(
            now.as_ref()
                .is_ok_and(|stamp| stamp.len() == "20261120T013000Z".len()
                    && !stamp.contains(STAMP_LEFT_OUT)),
            "{:?}",
            now.err().map(|stop| stop.message().to_owned())
        );
    }

    /// Now, read twice: an RFC 3339 date, the second never before the first (one second
    /// apart at most around a change of second).
    #[test]
    fn now_is_a_date_of_this_clock() {
        let (first, second) = (utc_now(), utc_now());
        assert!(
            first.as_ref().is_ok_and(|date| date.ends_with('Z')
                && date.as_bytes().get(10) == Some(&b'T')
                && date.len() == "2026-11-20T01:30:00Z".len()),
            "{:?}",
            first.as_ref().err().map(Stop::message)
        );
        assert!(matches!((&first, &second), (Ok(a), Ok(b)) if a <= b));
    }
}
