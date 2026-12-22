//! What the notes of an output give: the images per second really shown, the mean and the worst time
//! between two of them, the time the processor and the card spent
//! (`docs/specs/P2-fenetre-carte-graphique-et-affichage/011-affichage-a-l-ecran-et-latence/004-mires-les-familles-de-l-image-le-cadre.md`
//! §3.14).
//!
//! The images per second are a count over a time, never a mean of rates: a mean of rates hides the
//! slow images. The window ends at the last image shown, so that a window at rest keeps the figures
//! of its last movement. A time between two images counts unless the output had nothing new to show
//! during it and it is longer than `debug_panel.rest_gap_ms`: a rest.

use std::collections::VecDeque;

use t3dd_base::{NanoDuration, Nanos};
use t3dd_present::ImageEvent;

/// What a meter follows of the settings.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(crate) struct MeterRules {
    /// `debug_panel.window_ms`.
    pub(crate) window: NanoDuration,
    /// `debug_panel.rest_gap_ms`.
    pub(crate) rest_gap: NanoDuration,
}

/// The rates of an output; `None`, not measured.
#[derive(Clone, Copy, PartialEq, Debug, Default)]
pub(crate) struct Rates {
    /// The images shown per second.
    pub(crate) fps: Option<f64>,
    /// The mean time between two images shown.
    pub(crate) mean_ns: Option<u64>,
    /// The longest one.
    pub(crate) worst_ns: Option<u64>,
    /// The mean time of an image from its start on the processor to its return.
    pub(crate) cpu_ns: Option<u64>,
    /// The mean time the card spent on an image, among those it says.
    pub(crate) gpu_ns: Option<u64>,
}

/// The time an image took.
#[derive(Clone, Copy, Debug)]
struct Work {
    at: Nanos,
    cpu_ns: u64,
    gpu_ns: Option<u64>,
}

/// The images of one output over the last window.
#[derive(Debug, Default)]
pub(crate) struct Meter {
    /// When the last image showed.
    last: Option<Nanos>,
    /// The times between two images: when each ended, how long it was.
    gaps: VecDeque<(Nanos, u64)>,
    works: VecDeque<Work>,
    /// The images that left after a rest and are not shown yet.
    rested: Vec<u64>,
}

/// The mean of `values`, `None` of none.
fn mean(values: impl Iterator<Item = u64>) -> Option<u64> {
    let (sum, count) = values.fold((0_u64, 0_u64), |(sum, count), value| {
        (sum.saturating_add(value), count + 1)
    });
    sum.checked_div(count)
}

impl Meter {
    /// Takes one note. Whether an image showed.
    pub(crate) fn take(&mut self, event: ImageEvent, rules: MeterRules) -> bool {
        match event {
            ImageEvent::AfterRest { image } => {
                self.rested.push(image);
                false
            }
            ImageEvent::Worked { at, cpu_ns, gpu_ns } => {
                self.works.push_back(Work { at, cpu_ns, gpu_ns });
                while self
                    .works
                    .front()
                    .is_some_and(|work| out_of(work.at, at, rules))
                {
                    self.works.pop_front();
                }
                false
            }
            ImageEvent::Shown { image, at } => {
                self.shown(image, at, rules);
                true
            }
        }
    }

    /// Takes the image `image` shown at `at`.
    fn shown(&mut self, image: u64, at: Nanos, rules: MeterRules) {
        // The one that left after the rest may have been replaced by this one before it showed.
        let waiting = self.rested.len();
        self.rested.retain(|rested| *rested > image);
        let rested = self.rested.len() < waiting;
        if let Some(last) = self.last {
            let gap = at.0.saturating_sub(last.0);
            if !(rested && gap > rules.rest_gap.0) {
                self.gaps.push_back((at, gap));
            }
        }
        self.last = Some(at);
        while self
            .gaps
            .front()
            .is_some_and(|(ended, _)| out_of(*ended, at, rules))
        {
            self.gaps.pop_front();
        }
    }

    /// Forgets the last image shown: notes were missed, the next time would not be one between two
    /// images that follow.
    pub(crate) fn broken(&mut self) {
        self.last = None;
        self.rested.clear();
    }

    /// The rates of the window.
    pub(crate) fn rates(&self) -> Rates {
        let gaps = || self.gaps.iter().map(|(_, gap)| *gap);
        let mean_ns = mean(gaps());
        Rates {
            fps: mean_ns
                .filter(|mean| *mean > 0)
                .map(|mean| t3dd_base::seconds_from_nanoseconds(mean).recip()),
            mean_ns,
            worst_ns: gaps().max(),
            cpu_ns: mean(self.works.iter().map(|work| work.cpu_ns)),
            gpu_ns: mean(self.works.iter().filter_map(|work| work.gpu_ns)),
        }
    }
}

/// Whether what ended at `at` left the window that ends at `now`.
fn out_of(at: Nanos, now: Nanos, rules: MeterRules) -> bool {
    now.0.saturating_sub(at.0) >= rules.window.0
}

#[cfg(test)]
mod tests {
    use super::*;

    const MS: u64 = 1_000_000;
    const RULES: MeterRules = MeterRules {
        window: NanoDuration(1_000 * MS),
        rest_gap: NanoDuration(250 * MS),
    };

    /// A meter given images at `at`, in milliseconds of a clock of the test.
    fn meter(at: &[u64]) -> Meter {
        let mut meter = Meter::default();
        for (image, at) in at.iter().enumerate() {
            show(&mut meter, image, *at);
        }
        meter
    }

    fn show(meter: &mut Meter, image: usize, at: u64) {
        let image = u64::try_from(image).unwrap_or(u64::MAX);
        let shown = ImageEvent::Shown {
            image,
            at: Nanos(at * MS),
        };
        assert!(meter.take(shown, RULES));
    }

    /// Ten images of 10 ms and one of 100 ms: 11 images in 200 ms are 55 a second, not the mean of
    /// their rates (91.8). Fault seen failing: the mean of the rates.
    #[test]
    fn the_rate_is_a_count_over_a_time() {
        let mut at: Vec<u64> = (0..=10).map(|image| image * 10).collect();
        at.push(200);
        let rates = meter(&at).rates();
        let fps = rates.fps.unwrap_or_default();
        assert!((fps - 55.0).abs() < 0.01, "{fps}");
        assert_eq!(rates.mean_ns, Some(200 * MS / 11));
        assert_eq!(rates.worst_ns, Some(100 * MS));
    }

    /// The worst image leaves the figures with its second. Fault seen failing: the window never
    /// slid.
    #[test]
    fn the_worst_image_is_that_of_the_last_second() {
        let slow_then_steady = |steady: u64| -> Vec<u64> {
            let mut at = vec![0, 200];
            at.extend((1..=steady).map(|image| 200 + image * 10));
            at
        };
        assert_eq!(
            meter(&slow_then_steady(99)).rates().worst_ns,
            Some(200 * MS)
        );
        assert_eq!(
            meter(&slow_then_steady(100)).rates().worst_ns,
            Some(10 * MS)
        );
    }

    /// Three seconds at rest are no slow image; three seconds that something new waited for its image
    /// are one. Faults seen failing: the rest counted; every long time left out.
    #[test]
    fn a_rest_is_no_slow_image_and_a_freeze_is_one() {
        let mut rested = meter(&[0, 10, 20]);
        rested.take(ImageEvent::AfterRest { image: 3 }, RULES);
        show(&mut rested, 3, 3_020);
        assert_eq!(rested.rates().fps, None, "one image since the rest");
        show(&mut rested, 4, 3_030);
        assert_eq!(rested.rates().worst_ns, Some(10 * MS));

        let mut frozen = meter(&[0, 10, 20]);
        show(&mut frozen, 3, 3_020);
        assert_eq!(frozen.rates().worst_ns, Some(3_000 * MS));
    }

    /// An image every 100 ms, nothing new between two: ten images a second are shown, and said.
    /// Fault seen failing: every time after a refusal left out.
    #[test]
    fn a_slow_source_is_said_at_its_rate() {
        let mut meter = Meter::default();
        for image in 0..5 {
            meter.take(
                ImageEvent::AfterRest {
                    image: u64::try_from(image).unwrap_or(0),
                },
                RULES,
            );
            show(&mut meter, image, 100 * u64::try_from(image).unwrap_or(0));
        }
        let fps = meter.rates().fps.unwrap_or_default();
        assert!((fps - 10.0).abs() < 0.01, "{fps}");
    }

    /// The image after the rest replaced before it showed: the one shown in its place ends the rest.
    /// Fault seen failing: the word waited for that very image.
    #[test]
    fn a_rest_ended_by_a_replaced_image_is_a_rest() {
        let mut meter = meter(&[0, 10]);
        meter.take(ImageEvent::AfterRest { image: 2 }, RULES);
        show(&mut meter, 3, 5_000);
        assert_eq!(meter.rates().fps, None);
    }

    /// Nothing measured is absent, never zero; so is the time of a card that says none. Fault seen
    /// failing: `unwrap_or(0)` in the mean.
    #[test]
    fn what_is_not_measured_is_absent() {
        assert_eq!(Meter::default().rates(), Rates::default());
        assert_eq!(meter(&[5]).rates(), Rates::default(), "one image, no time");
        let mut meter = Meter::default();
        let worked = |at, cpu_ns, gpu_ns| ImageEvent::Worked {
            at: Nanos(at),
            cpu_ns,
            gpu_ns,
        };
        meter.take(worked(1, 2_000, None), RULES);
        meter.take(worked(2, 4_000, None), RULES);
        assert_eq!(meter.rates().cpu_ns, Some(3_000));
        assert_eq!(meter.rates().gpu_ns, None);
        meter.take(worked(3, 3_000, Some(500)), RULES);
        assert_eq!(meter.rates().gpu_ns, Some(500), "of those that say it");
    }

    /// Notes missed cut the suite of the images. Fault seen failing: the hole counted as one image.
    #[test]
    fn a_hole_in_the_notes_is_no_slow_image() {
        let mut meter = meter(&[0, 10]);
        meter.broken();
        show(&mut meter, 40, 900);
        assert_eq!(meter.rates().worst_ns, Some(10 * MS));
    }
}
