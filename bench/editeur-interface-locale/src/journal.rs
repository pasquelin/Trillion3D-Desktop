//! What the bench reads in the journal of the events of the editor: the images handed over and
//! what they sent to the GPU, the times the screen showed them, the period of the screen, and the
//! cadence of those times against criterion C-6 (`docs/design/editeur.md` §12).

use crate::editor_run::{MILLI, facts};

use bench_runner::quantile;
use serde_json::{Value, json};

/// Fixed (structure): the criterion C-6 of the design of the editor (§12): the standard deviation
/// of the time between two images shown under 0.5 ms.
const C6_DEVIATION_MOST_MS: f64 = 0.5;

/// Fixed (structure): C-6: the 1 % slowest at least 90 % of the mean rate.
const C6_SLOWEST_SHARE: f64 = 0.9;

/// Fixed (structure): C-6: no gap beyond 1.5 periods of the screen.
const C6_GAP_MOST_PERIODS: f64 = 1.5;

/// Fixed (structure): the share of the slowest gaps C-6 reads, 1 %.
const SLOWEST_PER: usize = 100;

/// Fixed (structure): a gap « on the period of the screen » lies within a quarter of a period of a
/// whole number of periods: a screen that lowered its rate between two images asked shows gaps of
/// another length.
const ON_PERIOD_WITHIN: f64 = 0.25;

/// Fixed (structure): the median of a summary.
pub const MEDIAN: f64 = 0.5;

/// Fixed (structure): the 99th percentile of a summary.
const P99: f64 = 0.99;

/// Fixed (math): two times shown make a gap.
const PAIR: usize = 2;

/// Fixed (math): a deviation is the root of the mean of the squares.
const SQUARE: i32 = 2;

/// An image the journal tells: when (since the opening, and on the clock of the display, in
/// milliseconds), the work it took on the main thread (ms), and the bytes it sent to the GPU with
/// whether it was the whole image; none for an image not handed over.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Image {
    pub at_ms: f64,
    pub handed_ms: f64,
    pub work_ms: f64,
    pub bytes: u64,
    pub whole: bool,
}

/// The images handed over that the journal tells, in their order (« main: image by …, 3.1 ms,
/// handed over at 12.345678 s, 1234 bytes sent in 2 rectangles »).
pub fn images(journal: &str) -> Vec<Image> {
    facts(journal)
        .filter_map(|(at_ms, fact)| {
            let rest = fact.strip_prefix("main: image by ")?;
            let (head, sent) = rest.split_once(", handed over at ")?;
            let work_ms = head
                .rsplit(", ")
                .next()?
                .strip_suffix(" ms")?
                .parse()
                .ok()?;
            let (handed, sent) = sent.split_once(" s, ")?;
            let (bytes, how) = sent.split_once(" bytes sent in ")?;
            Some(Image {
                at_ms,
                handed_ms: handed.parse::<f64>().ok()? * MILLI,
                work_ms,
                bytes: bytes.parse().ok()?,
                whole: how == "the whole image",
            })
        })
        .collect()
}

/// The times the screen showed the images of the main window, in milliseconds of the clock of
/// the display (« screen: image shown at 12.345678 s »); those not shown left out.
pub fn shown_ms(journal: &str) -> Vec<f64> {
    facts(journal)
        .filter_map(|(_, fact)| {
            let seconds = fact
                .strip_prefix("screen: image shown at ")?
                .strip_suffix(" s")?;
            seconds.parse::<f64>().ok().map(|seconds| seconds * MILLI)
        })
        .collect()
}

/// The images presented and those replaced before the screen showed them, from the end lines of the
/// editor (« …: 1180 presented, 3 replaced by a newer one, … »).
pub fn presented_and_replaced(stdout: &str) -> Option<(u64, u64)> {
    let line = stdout.split(" replaced by a newer one").next()?;
    let (before, replaced) = line.rsplit_once(", ")?;
    let presented = before.rsplit(": ").next()?.strip_suffix(" presented")?;
    Some((
        presented.trim().parse().ok()?,
        replaced.trim().parse().ok()?,
    ))
}

/// The share of the images replaced before the screen showed them, of those that reached it
/// (presented or replaced): the images skipped, whatever the number of images of a launch.
pub fn skipped_share((presented, replaced): (u64, u64)) -> Option<f64> {
    let reached = presented + replaced;
    (reached > 0).then(|| replaced as f64 / reached as f64)
}

/// The period of the screen the editor read, in milliseconds, from its end line (« screen period
/// 8.33 ms »).
pub fn screen_period_ms(stdout: &str) -> Option<f64> {
    let after = stdout.split("screen period ").nth(1)?;
    after.split(" ms").next()?.parse().ok()
}

/// What a series of values says: its count, median, 99th percentile, mean and largest.
pub fn summary(values: &[f64]) -> Value {
    let mut sorted = values.to_vec();
    sorted.sort_by(f64::total_cmp);
    json!({
        "count": sorted.len(),
        "median": quantile(&sorted, MEDIAN),
        "p99": quantile(&sorted, P99),
        "mean": bench_runner::mean(&sorted),
        "largest": sorted.last().copied(),
    })
}

/// The cadence of the images the screen showed, against criterion C-6 of the design of the editor
/// (§12): the standard deviation of the time between two images shown (under 0.5 ms), the mean of
/// the 1 % slowest against the mean (the slowest 1 % at least 90 % of the mean rate: their time
/// at most the mean divided by 0.9), and the gaps beyond 1.5 periods of the screen (none).
pub fn cadence(shown: &[f64], period_ms: f64) -> Value {
    let gaps: Vec<f64> = shown.windows(PAIR).map(|pair| pair[1] - pair[0]).collect();
    let mean = bench_runner::mean(&gaps);
    let deviation = (gaps
        .iter()
        .map(|gap| (gap - mean).powi(SQUARE))
        .sum::<f64>()
        / gaps.len().max(1) as f64)
        .sqrt();
    let mut slowest = gaps.clone();
    slowest.sort_by(|a, b| b.total_cmp(a));
    let one_percent = slowest.len().div_ceil(SLOWEST_PER).max(1);
    let slowest_mean = bench_runner::mean(&slowest[..one_percent.min(slowest.len())]);
    let beyond = gaps
        .iter()
        .filter(|gap| **gap > C6_GAP_MOST_PERIODS * period_ms)
        .count();
    let on_period = gaps
        .iter()
        .filter(|gap| {
            let periods = *gap / period_ms;
            (periods - periods.round()).abs() <= ON_PERIOD_WITHIN && periods.round() >= 1.0
        })
        .count();
    json!({
        "intervals": summary(&gaps),
        "standard_deviation_ms": deviation,
        "slowest_one_percent_mean_ms": slowest_mean,
        "gaps_beyond_one_and_a_half_periods": beyond,
        "gaps_on_the_period_of_the_screen": on_period,
        "c6": {
            "standard_deviation_under_half_a_ms": deviation < C6_DEVIATION_MOST_MS,
            "slowest_one_percent_at_least_ninety_percent_of_the_mean_rate": slowest_mean * C6_SLOWEST_SHARE <= mean,
            "no_gap_beyond_one_and_a_half_periods": beyond == 0,
        },
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    const JOURNAL: &str = "      10.0 loop woken by an event
      12.5 main: image by asked, 3.2 ms, handed over at 0.990000 s, 400 bytes sent in 2 rectangles
      20.0 main: image by asked, 1.0 ms, Some(false)
      21.0 main: image by spin, 9.5 ms, handed over at 0.999000 s, 43706784 bytes sent in the whole image
      30.0 screen: image shown at 1.000000 s
      31.0 screen: image not shown at 1.008000 s
      32.0 screen: image shown at 1.016500 s
      33.0 screen: 2 times kept, 0 lost past the room kept, 0 lost by the surface
";

    #[test]
    fn the_journal_tells_the_images_handed_over_and_the_times_shown() {
        let read = images(JOURNAL);
        assert_eq!(read.len(), 2, "the image not handed over left out");
        assert_eq!(
            read[0],
            Image {
                at_ms: 12.5,
                handed_ms: 990.0,
                work_ms: 3.2,
                bytes: 400,
                whole: false
            }
        );
        let end = "…: 1180 presented, 20 replaced by a newer one, 0 of a size passed";
        assert_eq!(presented_and_replaced(end), Some((1180, 20)));
        assert_eq!(skipped_share((1180, 20)), Some(20.0 / 1200.0));
        assert_eq!(skipped_share((0, 0)), None);
        assert!(read[1].whole && read[1].bytes == 43_706_784);
        let shown = shown_ms(JOURNAL);
        assert_eq!(shown.len(), 2);
        assert!((shown[1] - shown[0] - 16.5).abs() < 1e-6);
        assert_eq!(
            screen_period_ms("…; screen period 8.33 ms; image 4112x2658"),
            Some(8.33)
        );
    }

    #[test]
    fn a_regular_cadence_holds_c6_and_a_late_image_breaks_it() {
        let regular: Vec<f64> = (0..200).map(|at| f64::from(at) * 8.33).collect();
        let held = cadence(&regular, 8.33);
        assert_eq!(held["c6"]["no_gap_beyond_one_and_a_half_periods"], true);
        assert_eq!(held["c6"]["standard_deviation_under_half_a_ms"], true);
        let mut late = regular.clone();
        for time in late.iter_mut().skip(100) {
            *time += 8.33;
        }
        assert_eq!(
            cadence(&late, 8.33)["gaps_beyond_one_and_a_half_periods"],
            1
        );
    }
}
