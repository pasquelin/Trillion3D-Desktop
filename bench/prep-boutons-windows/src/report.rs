//! What the images of a case say: the delay from the present to the refresh that showed the image,
//! the images that wait, the way the system showed them.

use crate::cases::Case;
use bench_runner::{mean, median_iqr, noise_gap, noise_threshold, spread};
use serde_json::{Value, json};
use t3dd_window_frame_probe::{Area, Mode, Picture, Run};

/// Fixed (math): the milliseconds in one second.
const MS_PER_SECOND: f64 = 1000.0;
/// Fixed (format): the bytes of one pixel of a picture.
const PIXEL_BYTES: usize = 3;
/// Fixed (structure): the part of the height of the buttons left out at the top and at the bottom,
/// one over this number.
const BORDER_SHARE: i32 = 4;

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

/// `values` from the lowest to the highest.
fn sorted(values: &[f64]) -> Vec<f64> {
    let mut sorted = values.to_vec();
    sorted.sort_by(f64::total_cmp);
    sorted
}

/// The mean of the round of `values`; none when the round read none.
fn round_mean(values: &[f64]) -> Option<f64> {
    (!values.is_empty()).then(|| mean(values))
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
        self.round_means.extend(round_mean(&delays));
        self.delays.extend(delays);
        let seen: Vec<f64> = run.seen.iter().map(|ticks| ms(*ticks as f64)).collect();
        self.seen_means.extend(round_mean(&seen));
        self.seen.extend(seen);
        self.unread.clone_from(&run.unread);
        self.refusals
            .extend(run.cut_short.as_ref().map(ToString::to_string));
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

    /// This case against `reference`, the same pace and size without the frame; not measured under
    /// `least_rounds` rounds read on either side.
    pub fn against(&self, case: &Case, reference: &Record, least_rounds: usize) -> Value {
        let read = |means: &[f64]| {
            if means.len() < least_rounds {
                (f64::NAN, f64::NAN)
            } else {
                median_iqr(&sorted(means))
            }
        };
        let gap = |own: &[f64], theirs: &[f64]| {
            let rounds = [own.len(), theirs.len()];
            let (own, theirs) = (read(own), read(theirs));
            let more_ms = own.0 - theirs.0;
            json!({
                "more_ms": more_ms,
                "noise_ms": noise_threshold(own.1, theirs.1),
                "more_refreshes": self.refresh_ms.map(|refresh| more_ms / refresh),
                "rounds": rounds,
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

/// The half of `area` in the middle of its height: it holds the signs of the buttons, and leaves
/// out the border the system draws on the first row, which is no button.
pub fn middle_rows(area: Area) -> Area {
    let margin = (area.bottom - area.top) / BORDER_SHARE;
    Area {
        top: area.top + margin,
        bottom: area.bottom - margin,
        ..area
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
    use t3dd_window_frame_probe::{Facts, Image, ProbeError};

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
            cut_short: None,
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
        let gap = late.against(&case(), &reference, 3);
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
        let gap = Record::default().against(&case(), &reference, 1);
        assert_eq!(gap["delay"]["verdict"], "not measured");
    }

    /// Fewer rounds than a measure needs give no verdict, and the result says how many were read.
    #[test]
    fn too_few_rounds_are_not_measured() {
        let (mut reference, mut late) = (Record::default(), Record::default());
        for _ in 0..3 {
            reference.add(&run(15_000));
        }
        late.add(&run(25_000));
        let gap = late.against(&case(), &reference, 3);
        assert_eq!(gap["delay"]["verdict"], "not measured");
        assert_eq!(gap["delay"]["rounds"], json!([1, 3]));
    }

    /// A look at the screen cut short leaves the delays read, and says why it stopped.
    #[test]
    fn a_look_cut_short_keeps_the_delays() {
        let mut record = Record::default();
        record.add(&Run {
            seen: Vec::new(),
            cut_short: Some(ProbeError {
                step: "look",
                message: "not seen".to_owned(),
            }),
            ..run(15_000)
        });
        let written = record.written(&case());
        assert_eq!(written["images_read"], 3);
        assert_eq!(written["seen_ms"], Value::Null);
        assert_eq!(written["refusals"], json!(["look: not seen"]));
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
        assert_eq!(middle_rows(area(807, 0, 953, 30)), area(807, 7, 953, 23));
    }
}
