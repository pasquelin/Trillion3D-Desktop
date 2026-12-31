//! The instants the images of the output came back at, noted by the thread of the conductor and read
//! by the point of service once the measure is over.

use std::sync::atomic::{AtomicBool, AtomicU32, AtomicU64, AtomicUsize, Ordering};

use serde_json::{Value, json};
use t3dd_frame::conductor::ImageReport;

use crate::fields;
use crate::offscreen::ImageWatch;

/// The field: the images counted.
const IMAGES: &str = "images";
/// The field: the images lost during the measure, which are not counted: they drew nothing.
const LOST: &str = "images_lost";
/// The field: the standard deviation of the interval between two images, in nanoseconds.
const DEVIATION_NS: &str = "interval_deviation_ns";
/// The field of a figure: its 99th centile.
const P99: &str = "p99";
/// Fixed (structure): the images a second the room of the log is made for: past any card on a scene
/// of a thousand instances.
const MOST_IMAGES_PER_SECOND: u64 = 20_000;
/// Fixed (math): the nanoseconds of a second.
const NANOS_PER_SECOND: f64 = 1e9;
/// Fixed (math): the images the slowest one of is read: a hundred.
const HUNDRED: usize = 100;

/// The refusal of a measure without an image.
const NO_IMAGE: &str = "no image came back during the measure";

/// The log of the images.
#[derive(Debug)]
pub struct ImageLog {
    returned: Box<[AtomicU64]>,
    images: AtomicUsize,
    lost: AtomicU32,
    failed: AtomicU32,
    /// Whether the next image is the first one counted: the thread of the conductor alone writes the
    /// counts, so that a restart falls on no image half noted.
    restarts: AtomicBool,
}

impl ImageLog {
    /// With room for `lasts_ms` milliseconds of images: nothing is allocated as they come.
    pub fn new(lasts_ms: u64) -> Self {
        let room = lasts_ms.div_ceil(bench_runner::MILLIS_PER_SECOND) * MOST_IMAGES_PER_SECOND;
        Self {
            returned: (0..room).map(|_| AtomicU64::new(0)).collect(),
            images: AtomicUsize::new(0),
            lost: AtomicU32::new(0),
            failed: AtomicU32::new(0),
            restarts: AtomicBool::new(false),
        }
    }

    /// Forgets the images before.
    pub fn restart(&self) {
        self.restarts.store(true, Ordering::Release);
    }

    /// The figures of the images counted since `restart`.
    ///
    /// # Errors
    ///
    /// Too few images, more than the room, or an image that failed: no figure is given for less than
    /// what was asked.
    pub fn figures(&self) -> Result<Value, String> {
        if self.restarts.load(Ordering::Acquire) {
            return Err(NO_IMAGE.to_owned());
        }
        let images = self.images.load(Ordering::Acquire);
        let failed = self.failed.load(Ordering::Relaxed);
        if failed > 0 {
            return Err(format!("{failed} images failed during the measure"));
        }
        let Some(returned) = self.returned.get(..images) else {
            return Err(format!("{images} images: more than the log has room for"));
        };
        let at: Vec<u64> = returned
            .iter()
            .map(|at| at.load(Ordering::Relaxed))
            .collect();
        let mut figures = figures_of(&at)?;
        figures[LOST] = json!(self.lost.load(Ordering::Relaxed));
        Ok(figures)
    }

    /// Notes an image that came back at `returned`, that `failed` or was `lost`.
    fn note(&self, returned: u64, failed: bool, lost: bool) {
        let restarts = self.restarts.load(Ordering::Acquire);
        if restarts {
            for count in [&self.failed, &self.lost] {
                count.store(0, Ordering::Relaxed);
            }
            self.images.store(0, Ordering::Relaxed);
        }
        if failed {
            self.failed.fetch_add(1, Ordering::Relaxed);
        } else if lost {
            self.lost.fetch_add(1, Ordering::Relaxed);
        } else {
            let rank = self.images.load(Ordering::Relaxed);
            if let Some(place) = self.returned.get(rank) {
                place.store(returned, Ordering::Relaxed);
            }
            self.images.store(rank + 1, Ordering::Release);
        }
        if restarts {
            self.restarts.store(false, Ordering::Release);
        }
    }
}

impl ImageWatch for ImageLog {
    fn image_done(&self, report: &ImageReport, drew: bool) {
        let failed = report.failed || report.consumer_fault;
        self.note(report.returned.0, failed, !drew);
    }
}

/// The figures of images that came back at the instants `at`, in nanoseconds.
fn figures_of(at: &[u64]) -> Result<Value, String> {
    let (Some(first), Some(last)) = (at.first(), at.last()) else {
        return Err(NO_IMAGE.to_owned());
    };
    let mut intervals: Vec<f64> = at
        .iter()
        .zip(at.iter().skip(1))
        .map(|(before, after)| after.saturating_sub(*before) as f64)
        .collect();
    if intervals.is_empty() || first == last {
        return Err("one image alone came back during the measure".to_owned());
    }
    intervals.sort_by(f64::total_cmp);
    let figure = centiles(&intervals);
    // The longest hundredth, one interval at least.
    let slowest = &intervals[intervals.len() - intervals.len().div_ceil(HUNDRED)..];
    let mean = bench_runner::mean(&intervals);
    let squares: Vec<f64> = intervals
        .iter()
        .map(|each| (each - mean) * (each - mean))
        .collect();
    Ok(json!({
        IMAGES: at.len(),
        fields::FPS_MEAN: intervals.len() as f64 * NANOS_PER_SECOND / last.saturating_sub(*first) as f64,
        fields::FPS_LOW: NANOS_PER_SECOND / bench_runner::mean(slowest),
        DEVIATION_NS: bench_runner::mean(&squares).sqrt(),
        fields::INTERVAL_NS: figure,
    }))
}

/// The median and the 99th centile of `sorted`.
pub fn centiles(sorted: &[f64]) -> Value {
    json!({
        fields::MEDIAN: bench_runner::quantile(sorted, bench_runner::MEDIAN),
        P99: bench_runner::quantile(sorted, bench_runner::P99),
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The mean counts the intervals, not the images, and the low figure is the mean of the longest
    /// hundredth. Faults: one image too many in the mean; the shortest intervals read for the longest.
    #[test]
    fn the_figures_read_the_intervals() -> Result<(), String> {
        // A hundred intervals of 10 ms, then two of 20 ms: the hundredth of them is two.
        let mut at: Vec<u64> = (0..=100).map(|image| image * 10_000_000).collect();
        at.extend([1_020_000_000, 1_040_000_000]);
        let figures = figures_of(&at)?;
        let read = |field: &str| figures[field].as_f64().unwrap_or_default();
        assert!((read(fields::FPS_MEAN) - 102.0 / 1.04).abs() < 1e-6);
        assert!((read(fields::FPS_LOW) - 50.0).abs() < 1e-6);
        assert_eq!(figures[fields::INTERVAL_NS][fields::MEDIAN], json!(1e7));
        assert!(figures_of(&[5]).is_err());
        Ok(())
    }

    /// An image lost comes back at once and drew nothing: it is said, and never counted as an image; one
    /// that failed gives no figure. Faults: the images lost counted, which makes a slow card look fast; the
    /// loss of the warming kept in the measure.
    #[test]
    fn an_image_lost_is_not_counted_as_drawn() -> Result<(), String> {
        const MILLI: u64 = 1_000_000;
        let log = ImageLog::new(1);
        log.note(0, false, true);
        log.restart();
        for (at, lost) in [
            (0, false),
            (1, true),
            (2, true),
            (10, false),
            (11, true),
            (20, false),
        ] {
            log.note(at * MILLI, false, lost);
        }
        let figures = log.figures()?;
        assert_eq!(figures[IMAGES], json!(3));
        assert_eq!(figures[LOST], json!(3));
        assert_eq!(figures[fields::FPS_MEAN], json!(100.0));
        log.note(30 * MILLI, true, false);
        assert!(log.figures().is_err());
        Ok(())
    }

    /// An image past the room is said, never left out of the count. Fault: a log full that gives the
    /// figures of its first images.
    #[test]
    fn a_full_log_gives_no_figure() {
        let log = ImageLog::new(1);
        log.images.store(log.returned.len() + 1, Ordering::Release);
        assert!(log.figures().is_err());
        log.restart();
        assert!(log.figures().is_err(), "no image yet");
    }
}
