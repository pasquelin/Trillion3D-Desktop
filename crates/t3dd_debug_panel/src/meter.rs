//! What the notes of an output give: the images per second really shown, the mean and the worst time
//! between two of them, the time the processor and the card spent
//! (`docs/specs/P2-fenetre-carte-graphique-et-affichage/011-affichage-a-l-ecran-et-latence/004-mires-les-familles-de-l-image-le-cadre.md`
//! §3.15).
//!
//! The images per second are a count over a time, never a mean of rates: a mean of rates hides the
//! slow images. The window ends at the last image shown, so that a window at rest keeps the figures
//! of its last movement. A time between two images counts unless the output had nothing new to show
//! during it and it is longer than `debug_panel.rest_gap_ms`: a rest. A rest its painter said counts
//! in no figure, however short.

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
    /// `debug_panel.untold_most`: past it, the system tells no instant any more.
    pub(crate) untold_most: u32,
}

/// The rates of an output; `None`, not measured.
#[derive(Clone, Copy, PartialEq, Debug, Default)]
pub(crate) struct Rates {
    /// Whether the times are those the images showed, said by the system; else those they were handed
    /// to it.
    pub(crate) by_display: bool,
    /// The images shown per second.
    pub(crate) fps: Option<f64>,
    /// The mean time between two images shown.
    pub(crate) mean_ns: Option<u64>,
    /// The longest one.
    pub(crate) worst_ns: Option<u64>,
    /// The mean time of an image from its start on the processor to its return.
    pub(crate) cpu_ns: Option<u64>,
    /// The mean time the processor worked on an image, until it was handed to the card, among those
    /// that say it.
    pub(crate) cpu_work_ns: Option<u64>,
    /// The mean time it then waited for its return, among the same.
    pub(crate) cpu_wait_ns: Option<u64>,
    /// The mean time the card spent on an image, among those it says.
    pub(crate) gpu_ns: Option<u64>,
}

/// The time an image took.
#[derive(Clone, Copy, Debug)]
struct Work {
    at: Nanos,
    cpu_ns: u64,
    cpu_work_ns: Option<u64>,
    gpu_ns: Option<u64>,
}

/// The images of one source, one instant each: the times between them over the last window.
#[derive(Debug, Default)]
struct Suite {
    /// The instant of the last image.
    last: Option<Nanos>,
    /// The times between two images: when each ended, how long it was.
    gaps: VecDeque<(Nanos, u64)>,
    /// The images that left after a rest and are not met yet, each with whether its painter said it.
    rested: Vec<(u64, bool)>,
}

impl Suite {
    /// Takes the image `image`, whose instant is `at`.
    fn take(&mut self, image: u64, at: Nanos, rules: MeterRules) {
        // The one that left after the rest may have been replaced by this one before it showed.
        let (mut rested, mut said) = (false, false);
        self.rested.retain(|(after, by_painter)| {
            let ended = *after <= image;
            rested |= ended;
            said |= ended && *by_painter;
            !ended
        });
        if let Some(last) = self.last {
            let gap = at.0.saturating_sub(last.0);
            // An image alone after a rest measures nothing: the last figures stay.
            if !(said || rested && gap > rules.rest_gap.0) {
                self.gaps.push_back((at, gap));
                while self
                    .gaps
                    .front()
                    .is_some_and(|(ended, _)| out_of(*ended, at, rules))
                {
                    self.gaps.pop_front();
                }
            }
        }
        self.last = Some(at);
    }

    /// Forgets the last image: the next time would not be one between two images that follow.
    fn broken(&mut self) {
        self.last = None;
        self.rested.clear();
    }
}

/// The images of one output over the last window: by the instants the system says they showed, and by
/// those they were handed to it.
#[derive(Debug, Default)]
pub(crate) struct Meter {
    shown: Suite,
    presented: Suite,
    /// The images handed over since the system last told an instant.
    untold: u32,
    works: VecDeque<Work>,
    /// The images whose painter said they are of no figure, not back yet.
    idle: Vec<u64>,
}

/// The mean of `values`, `None` of none.
fn mean(values: impl Iterator<Item = u64>) -> Option<u64> {
    let (sum, count) = values.fold((0_u64, 0_u64), |(sum, count), value| {
        (sum.saturating_add(value), count + 1)
    });
    sum.checked_div(count)
}

impl Meter {
    /// Takes one note. Whether an image was presented or showed.
    pub(crate) fn take(&mut self, event: ImageEvent, rules: MeterRules) -> bool {
        match event {
            ImageEvent::AfterRest { image, said, aside } => {
                self.shown.rested.push((image, said));
                self.presented.rested.push((image, said));
                if aside {
                    self.idle.push(image);
                }
                false
            }
            ImageEvent::Worked {
                image,
                at,
                cpu_ns,
                cpu_work_ns,
                gpu_ns,
            } => {
                let idle = self.idle.contains(&image);
                self.idle.retain(|said| *said > image);
                if idle {
                    return false;
                }
                self.works.push_back(Work {
                    at,
                    cpu_ns,
                    cpu_work_ns,
                    gpu_ns,
                });
                while self
                    .works
                    .front()
                    .is_some_and(|work| out_of(work.at, at, rules))
                {
                    self.works.pop_front();
                }
                false
            }
            ImageEvent::Presented { image, at } => {
                self.presented.take(image, at, rules);
                self.untold = self.untold.saturating_add(1);
                // The system tells no instant any more, or never did: what it told is of another
                // movement. A count, not a time: after a freeze, the image that ends it is handed
                // over before it is told.
                if self.untold > rules.untold_most {
                    self.shown = Suite::default();
                }
                true
            }
            ImageEvent::Shown { image, at } => {
                self.untold = 0;
                self.shown.take(image, at, rules);
                true
            }
        }
    }

    /// Notes were missed: the times across the hole are of no image.
    pub(crate) fn broken(&mut self) {
        self.shown.broken();
        self.presented.broken();
        self.idle.clear();
    }

    /// The rates of the window: by the instants the images showed when the system tells them, by
    /// those they were handed to it otherwise.
    pub(crate) fn rates(&self) -> Rates {
        let by_display = !self.shown.gaps.is_empty();
        let suite = if by_display {
            &self.shown
        } else {
            &self.presented
        };
        let gaps = || suite.gaps.iter().map(|(_, gap)| *gap);
        let mean_ns = mean(gaps());
        let worked = || {
            self.works
                .iter()
                .filter_map(|work| Some((work.cpu_ns, work.cpu_work_ns?)))
        };
        Rates {
            by_display,
            fps: mean_ns
                .filter(|mean| *mean > 0)
                .map(|mean| t3dd_base::seconds_from_nanoseconds(mean).recip()),
            mean_ns,
            worst_ns: gaps().max(),
            cpu_ns: mean(self.works.iter().map(|work| work.cpu_ns)),
            cpu_work_ns: mean(worked().map(|(_, work)| work)),
            cpu_wait_ns: mean(worked().map(|(whole, work)| whole.saturating_sub(work))),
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
        untold_most: 16,
    };

    /// The image `image` leaves after a refresh without news.
    fn rest(image: u64) -> ImageEvent {
        ImageEvent::AfterRest {
            image,
            said: false,
            aside: false,
        }
    }

    /// A window painted again every 125 ms, at rest between two: said by who paints it, none of them is
    /// slow, and the figures are those of the movement before. Fault to see failing: a still window
    /// said at eight images a second.
    #[test]
    fn a_rest_said_counts_in_no_figure_however_short() {
        let mut meter = meter(&[0, 10, 20]);
        for (image, at) in [(3, 145), (4, 270), (5, 395)] {
            let said = ImageEvent::AfterRest {
                image: u64::try_from(image).unwrap_or(0),
                said: true,
                aside: true,
            };
            meter.take(said, RULES);
            show(&mut meter, image, at);
        }
        let rates = meter.rates();
        assert_eq!(
            (rates.mean_ns, rates.worst_ns),
            (Some(10 * MS), Some(10 * MS))
        );
    }

    /// The work of an image its painter said of no figure, seconds after a slow movement, is not taken
    /// for that of the movement, and nothing of it is kept; that of a view drawn once after a rest is. Fault to see failing: a processor of 40 ms
    /// said at 1 ms once a line of the interface was drawn again at rest; a setting changed by a
    /// command that changes no figure.
    #[test]
    fn the_work_of_an_image_aside_counts_in_no_figure() {
        let mut meter = Meter::default();
        let worked = |image: u64, at: u64, millis: u64| ImageEvent::Worked {
            image,
            at: Nanos(at * MS),
            cpu_ns: millis * MS,
            cpu_work_ns: None,
            gpu_ns: Some(millis * MS),
        };
        meter.take(worked(1, 40, 40), RULES);
        meter.take(worked(2, 80, 40), RULES);
        let after = |image, aside| ImageEvent::AfterRest {
            image,
            said: true,
            aside,
        };
        meter.take(after(3, true), RULES);
        meter.take(worked(3, 5_000, 1), RULES);
        let rates = meter.rates();
        assert_eq!((rates.cpu_ns, rates.gpu_ns), (Some(40 * MS), Some(40 * MS)));
        assert!(meter.idle.is_empty());
        // The movement that follows is counted.
        meter.take(worked(4, 5_010, 9), RULES);
        assert_eq!(meter.rates().cpu_ns, Some(9 * MS));
        meter.take(after(5, false), RULES);
        meter.take(worked(5, 9_000, 7), RULES);
        assert_eq!(meter.rates().cpu_ns, Some(7 * MS));
    }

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
    /// their rates (91.8).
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

    /// The worst image leaves the figures with its second.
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

    /// Three seconds at rest are no slow image; three seconds that something new waited for its
    /// image are one.
    #[test]
    fn a_rest_is_no_slow_image_and_a_freeze_is_one() {
        let mut rested = meter(&[0, 10, 20]);
        rested.take(rest(3), RULES);
        show(&mut rested, 3, 3_020);
        assert_eq!(
            rested.rates().worst_ns,
            Some(10 * MS),
            "one image since the rest: the figures of before it"
        );
        show(&mut rested, 4, 3_030);
        assert_eq!(rested.rates().worst_ns, Some(10 * MS));

        let mut frozen = meter(&[0, 10, 20]);
        show(&mut frozen, 3, 3_020);
        assert_eq!(frozen.rates().worst_ns, Some(3_000 * MS));
    }

    /// An image every 100 ms, nothing new between two: ten images a second are shown, and said.
    #[test]
    fn a_slow_source_is_said_at_its_rate() {
        let mut meter = Meter::default();
        for image in 0..5 {
            meter.take(rest(u64::try_from(image).unwrap_or(0)), RULES);
            show(&mut meter, image, 100 * u64::try_from(image).unwrap_or(0));
        }
        let fps = meter.rates().fps.unwrap_or_default();
        assert!((fps - 10.0).abs() < 0.01, "{fps}");
    }

    /// The image after the rest replaced before it showed: the one shown in its place ends the
    /// rest.
    #[test]
    fn a_rest_ended_by_a_replaced_image_is_a_rest() {
        let mut meter = meter(&[0, 10]);
        meter.take(rest(2), RULES);
        show(&mut meter, 3, 5_000);
        assert_eq!(meter.rates().worst_ns, Some(10 * MS));
    }

    /// The system tells no instant any more: the images are counted by the time they were handed over
    /// once more than `untold_most` of them were. Fault to see failing: 16 images whatever the rule.
    #[test]
    fn the_instants_of_the_system_are_left_after_the_images_asked() {
        let rules = MeterRules {
            untold_most: 2,
            ..RULES
        };
        let mut meter = meter(&[0, 10, 20]);
        let mut hand = |image: u64| {
            let at = Nanos((20 + image * 10) * MS);
            meter.take(ImageEvent::Presented { image, at }, rules);
            meter.rates().by_display
        };
        assert_eq!([3, 4, 5].map(&mut hand), [true, true, false]);
    }

    /// Nothing measured is absent, never zero; so is the time of a card that says none.
    #[test]
    fn what_is_not_measured_is_absent() {
        assert_eq!(Meter::default().rates(), Rates::default());
        assert_eq!(meter(&[5]).rates(), Rates::default(), "one image, no time");
        let mut meter = Meter::default();
        let worked = |at, cpu_ns, gpu_ns| ImageEvent::Worked {
            image: at,
            at: Nanos(at),
            cpu_ns,
            cpu_work_ns: None,
            gpu_ns,
        };
        meter.take(worked(1, 2_000, None), RULES);
        meter.take(worked(2, 4_000, None), RULES);
        assert_eq!(meter.rates().cpu_ns, Some(3_000));
        assert_eq!(meter.rates().gpu_ns, None);
        meter.take(worked(3, 3_000, Some(500)), RULES);
        assert_eq!(meter.rates().gpu_ns, Some(500), "of those that say it");
    }

    /// The work of the processor and its wait are told apart, each of the images that say it: an image
    /// of 2 ms of work taken back 6 ms later is no work of 8 ms. Fault to see failing: the whole time
    /// of the image said as its work.
    #[test]
    fn the_wait_of_the_processor_is_not_its_work() {
        let mut meter = Meter::default();
        let worked = |image, cpu_ns, cpu_work_ns| ImageEvent::Worked {
            image,
            at: Nanos(image),
            cpu_ns,
            cpu_work_ns,
            gpu_ns: None,
        };
        meter.take(worked(1, 8 * MS, None), RULES);
        let rates = meter.rates();
        assert_eq!((rates.cpu_work_ns, rates.cpu_wait_ns), (None, None));
        meter.take(worked(2, 8 * MS, Some(2 * MS)), RULES);
        meter.take(worked(3, 8 * MS, Some(4 * MS)), RULES);
        let rates = meter.rates();
        assert_eq!(rates.cpu_ns, Some(8 * MS));
        assert_eq!(rates.cpu_work_ns, Some(3 * MS));
        assert_eq!(rates.cpu_wait_ns, Some(5 * MS));
        // Handed after the cycle that took it back began: no wait, never one below zero.
        let mut late = Meter::default();
        late.take(worked(1, MS, Some(2 * MS)), RULES);
        assert_eq!(late.rates().cpu_wait_ns, Some(0));
    }

    /// A system that never says when an image showed: the images handed to it give the rate.
    #[test]
    fn images_without_a_display_time_give_a_rate() {
        let mut meter = Meter::default();
        for image in 0..=10_u64 {
            let at = Nanos(image * 20 * MS);
            assert!(meter.take(ImageEvent::Presented { image, at }, RULES));
        }
        let rates = meter.rates();
        assert!(!rates.by_display);
        assert_eq!(rates.mean_ns, Some(20 * MS));
        assert!((rates.fps.unwrap_or_default() - 50.0).abs() < 0.01);
    }

    /// The instants of display, told, are the ones counted; once they stop coming, those of the
    /// images handed over are.
    #[test]
    fn the_times_of_display_go_first_while_they_come() {
        let mut meter = meter(&[0, 10, 20]);
        let hand = |meter: &mut Meter, image: u64, at: u64| {
            let at = Nanos(at * MS);
            meter.take(ImageEvent::Presented { image, at }, RULES);
        };
        hand(&mut meter, 3, 0);
        hand(&mut meter, 4, 30);
        assert_eq!(meter.rates().mean_ns, Some(10 * MS));
        for image in 0..=40_u64 {
            hand(&mut meter, 5 + image, 1_100 + image * 30);
        }
        assert_eq!(meter.rates().mean_ns, Some(30 * MS));
    }

    /// The image that ends a freeze is handed over before the system tells it showed: the freeze is
    /// still the worst image.
    #[test]
    fn a_freeze_longer_than_the_window_is_told() {
        let mut meter = meter(&[0, 10, 20]);
        for (image, at) in [(3, 3_020), (4, 3_030)] {
            let handed = ImageEvent::Presented {
                image: u64::try_from(image).unwrap_or(0),
                at: Nanos(at * MS),
            };
            meter.take(handed, RULES);
            show(&mut meter, image, at);
        }
        assert!(meter.rates().by_display);
        assert_eq!(meter.rates().worst_ns, Some(3_000 * MS));
    }

    /// The rests of a window whose system tells no instant are not kept for ever.
    #[test]
    fn the_rests_never_told_are_let_go() {
        let mut meter = Meter::default();
        for image in 0..1_000 {
            let at = Nanos(image * 500 * MS);
            meter.take(rest(image), RULES);
            meter.take(ImageEvent::Presented { image, at }, RULES);
        }
        let kept = meter.shown.rested.len() + meter.presented.rested.len();
        assert_eq!(kept, 0);
    }

    /// Notes missed cut the suite of the images.
    #[test]
    fn a_hole_in_the_notes_is_no_slow_image() {
        let mut meter = meter(&[0, 10]);
        meter.broken();
        show(&mut meter, 40, 900);
        assert_eq!(meter.rates().worst_ns, Some(10 * MS));
    }
}
