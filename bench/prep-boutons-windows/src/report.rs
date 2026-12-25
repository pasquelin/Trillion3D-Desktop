//! What the images of a case say: the delay from the present to the refresh that showed the image,
//! the images that wait, the way the system showed them.

use crate::cases::Case;
use bench_runner::{median_iqr, noise_gap, noise_threshold, quantile, quartiles};
use serde_json::{Value, json};
use t3dd_window_frame_probe::{Area, Mode, Picture, Run};

/// Fixed (math): the milliseconds in one second.
const MS_PER_SECOND: f64 = 1000.0;
/// Fixed (math): the rank of the slow images a result says beside the median.
const SLOW_RANK: f64 = 0.95;
/// Fixed (format): the bytes of one pixel of a picture.
const PIXEL_BYTES: usize = 3;

/// Every image kept of one case, and the means of its rounds: an image is shown at a refresh, so a
/// median jumps from one refresh to the next where a mean moves by the share of the late images.
#[derive(Default)]
pub struct Record {
    /// The delays read, in milliseconds.
    delays: Vec<f64>,
    /// The times between two images shown one after the other, in refreshes.
    steps: Vec<f64>,
    /// The images that waited, just after each present.
    waiting: Vec<f64>,
    /// The mean delay of each round, in milliseconds.
    round_means: Vec<f64>,
    /// The delays until the image was read on the screen itself, in milliseconds.
    seen: Vec<f64>,
    /// Their mean in each round, in milliseconds.
    seen_means: Vec<f64>,
    /// The images presented.
    presented: usize,
    /// The images shown of each mode, in the order of [`MODES`].
    modes: [usize; MODES.len()],
    /// The refresh the compositor says, in milliseconds.
    refresh_ms: Option<f64>,
    /// What the system answers when it says of no image that it was shown.
    unread: Option<String>,
    /// The runs that stopped, each with what the system said.
    pub refusals: Vec<String>,
}

/// Fixed (structure): the modes, with their names in the result.
const MODES: [(Mode, &str); 4] = [
    (Mode::Composed, "composed"),
    (Mode::Overlay, "overlay"),
    (Mode::Unnamed, "unnamed"),
    (Mode::Failed, "failed"),
];

/// The mean of `values`; none when there is none.
fn mean(values: &[f64]) -> Option<f64> {
    (!values.is_empty()).then(|| values.iter().sum::<f64>() / values.len() as f64)
}

/// `values` from the lowest to the highest.
fn sorted(values: &[f64]) -> Vec<f64> {
    let mut sorted = values.to_vec();
    sorted.sort_by(f64::total_cmp);
    sorted
}

/// The spread of `values`; `null` figures when there is none.
fn spread(values: &[f64]) -> Value {
    let sorted = sorted(values);
    let (q1, median, q3) = quartiles(&sorted);
    json!({
        "count": sorted.len(),
        "median": median,
        "q1": q1,
        "q3": q3,
        "iqr": q3 - q1,
        "p95": quantile(&sorted, SLOW_RANK),
        "min": sorted.first(),
        "max": sorted.last(),
    })
}

impl Record {
    /// Adds the images of one run.
    pub fn add(&mut self, run: &Run) {
        let ms = |ticks: f64| ticks * MS_PER_SECOND / run.ticks_per_second as f64;
        let shown = run
            .images
            .iter()
            .filter_map(|image| Some((image, image.shown?)));
        let delays: Vec<f64> = shown
            .clone()
            .map(|(image, shown)| ms((shown - image.presented) as f64))
            .collect();
        let refresh = run.refresh_ticks as f64;
        for [first, second] in run.images.array_windows() {
            if let (Some(first), Some(second)) = (first.shown, second.shown) {
                self.steps.push((second - first) as f64 / refresh);
            }
        }
        for image in &run.images {
            self.waiting.extend(image.waiting.map(f64::from));
            for ((mode, _), count) in MODES.iter().zip(&mut self.modes) {
                *count += usize::from(image.mode == Some(*mode));
            }
        }
        self.presented += run.images.len();
        self.refresh_ms = Some(ms(refresh));
        self.round_means.extend(mean(&delays));
        self.delays.extend(delays);
        let seen: Vec<f64> = run.seen.iter().map(|ticks| ms(*ticks as f64)).collect();
        self.seen_means.extend(mean(&seen));
        self.seen.extend(seen);
        self.unread.clone_from(&run.unread);
    }

    /// The case as the result writes it.
    pub fn written(&self, case: &Case) -> Value {
        let modes: serde_json::Map<String, Value> = MODES
            .iter()
            .zip(&self.modes)
            .map(|((_, name), count)| ((*name).to_owned(), json!(count)))
            .collect();
        json!({
            "form": case.form.name,
            "size": case.size,
            "pace": case.pace,
            "refresh_ms": self.refresh_ms,
            "images_presented": self.presented,
            "images_read": self.delays.len(),
            "delay_ms": spread(&self.delays),
            "delay_ms_mean_of_rounds": self.round_means,
            "seen_ms": spread(&self.seen),
            "seen_ms_mean_of_rounds": self.seen_means,
            "images_waiting": spread(&self.waiting),
            "refreshes_between_images": spread(&self.steps),
            "modes": modes,
            "unread": self.unread,
            "refusals": self.refusals,
        })
    }

    /// This case against `reference`, the same pace and size without the frame.
    pub fn against(&self, case: &Case, reference: &Record) -> Value {
        let gap = |own: &[f64], theirs: &[f64]| {
            let (own, theirs) = (median_iqr(&sorted(own)), median_iqr(&sorted(theirs)));
            let more_ms = own.0 - theirs.0;
            json!({
                "more_ms": more_ms,
                "noise_ms": noise_threshold(own.1, theirs.1),
                "more_refreshes": self.refresh_ms.map(|refresh| more_ms / refresh),
                "verdict": noise_gap(own, theirs, None).words("less delay", "more delay"),
            })
        };
        json!({
            "form": case.form.name,
            "size": case.size,
            "pace": case.pace,
            "delay": gap(&self.round_means, &reference.round_means),
            "seen": gap(&self.seen_means, &reference.seen_means),
        })
    }
}

/// The colours of `picture` inside `area`, counted: one alone says that nothing is drawn there.
pub fn colors_in(picture: &Picture, area: Area) -> usize {
    let inside = |position: usize, first: i32, last: i32| {
        i32::try_from(position).is_ok_and(|position| (first..last).contains(&position))
    };
    let mut colors: Vec<&[u8; PIXEL_BYTES]> = picture
        .rgb
        .chunks_exact(picture.width as usize * PIXEL_BYTES)
        .enumerate()
        .filter(|(row, _)| inside(*row, area.top, area.bottom))
        .flat_map(|(_, row)| row.as_chunks::<PIXEL_BYTES>().0.iter().enumerate())
        .filter(|(column, _)| inside(*column, area.left, area.right))
        .map(|(_, pixel)| pixel)
        .collect();
    colors.sort_unstable();
    colors.dedup();
    colors.len()
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::cases::{FORMS, REFRESH_PACE, WINDOW_SIZE};
    use t3dd_window_frame_probe::{Facts, Image};

    /// Fixed (test): a clock of one tick each microsecond.
    const TICKS_PER_SECOND: i64 = 1_000_000;
    /// Fixed (test): a refresh of 10 ms.
    const REFRESH_TICKS: u64 = 10_000;

    /// A run whose images are presented at each refresh and shown `late` ticks after.
    fn run(late: i64) -> Run {
        let refresh = 10_000;
        Run {
            facts: Facts {
                adapter: String::new(),
                adapter_is_software: true,
                has_output: false,
                hardware_composition: None,
                overlay: None,
                tearing_offered: false,
                window: (2, 2),
                caption_buttons: None,
            },
            images: (0..4)
                .map(|number| Image {
                    presented: number * refresh,
                    // The last image is never said shown.
                    shown: (number < 3).then_some(number * refresh + late),
                    waiting: Some(1),
                    mode: Some(Mode::Composed),
                })
                .collect(),
            seen: vec![late; 3],
            unread: None,
            ticks_per_second: TICKS_PER_SECOND,
            refresh_ticks: REFRESH_TICKS,
            picture: None,
        }
    }

    fn case() -> Case {
        Case {
            form: FORMS[1],
            pace: REFRESH_PACE,
            size: WINDOW_SIZE,
        }
    }

    /// The delay is that of the images shown alone, in milliseconds, and the time between two
    /// images shown is counted in refreshes.
    #[test]
    fn a_case_reads_the_images_shown() {
        let mut record = Record::default();
        record.add(&run(15_000));
        let written = record.written(&case());
        assert_eq!(written["images_presented"], 4);
        assert_eq!(written["images_read"], 3);
        assert_eq!(written["delay_ms"]["median"], 15.0);
        assert_eq!(written["refreshes_between_images"]["median"], 1.0);
        assert_eq!(written["refresh_ms"], 10.0);
        assert_eq!(written["modes"]["composed"], 4);
    }

    /// One refresh more is said as one refresh more.
    #[test]
    fn a_refresh_more_is_more_delay() {
        let (mut reference, mut late) = (Record::default(), Record::default());
        for _ in 0..3 {
            reference.add(&run(15_000));
            late.add(&run(25_000));
        }
        let gap = late.against(&case(), &reference);
        for read in ["delay", "seen"] {
            assert_eq!(gap[read]["more_ms"], 10.0);
            assert_eq!(gap[read]["more_refreshes"], 1.0);
            assert_eq!(gap[read]["verdict"], "more delay");
        }
    }

    /// A case the system refused has no delay, and its comparison says it was not measured.
    #[test]
    fn a_case_refused_is_not_measured() {
        let mut reference = Record::default();
        reference.add(&run(15_000));
        let gap = Record::default().against(&case(), &reference);
        assert_eq!(gap["delay"]["verdict"], "not measured");
    }

    /// The colours are those of the area alone.
    #[test]
    fn the_colors_of_an_area() {
        let picture = Picture {
            width: 2,
            height: 2,
            rgb: vec![0, 0, 0, 1, 1, 1, 2, 2, 2, 1, 1, 1],
        };
        let area = |left, top, right, bottom| Area {
            left,
            top,
            right,
            bottom,
        };
        assert_eq!(colors_in(&picture, area(1, 0, 2, 2)), 1);
        assert_eq!(colors_in(&picture, area(0, 0, 2, 2)), 3);
    }
}
