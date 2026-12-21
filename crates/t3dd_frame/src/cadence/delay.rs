//! The delay of display D (`docs/specs/P1-coeur-du-moteur/002-boucle-d-image/004-point-de-service-et-publication.md` §3.9): from the instant a step is due to
//! the instant an image takes its publication, measured on the last steps, a centile of them
//! plus a margin. In constant time and without allocation: a ring of the last delays, a
//! histogram of fixed classes in geometric progression, and, for the delays past the last
//! closed class, a monotonic file of their raw values, so that no delay is ever brought back
//! under its true value.

use std::collections::VecDeque;

use t3dd_base::PERMILLE;
use t3dd_math::transcendental;

use super::LEAST_STEP_NS;
use crate::conductor::count_out_of_range;
use crate::settings::FrameInterpolationSettings;
use crate::track::FrameError;

/// Fixed (format): the closed classes of the histogram of D (§9, constants kept): the
/// resolution of the measure, about 11 % of its value per class; the range is set by the two
/// constants below, the precision of the rounding only by this one.
const DELAY_CLOSED_CLASSES: usize = 64;

/// Fixed (format): the lowest edge of the closed classes, a step divided by this.
const DELAY_LOWEST_DIVISOR: u64 = 256;

/// Fixed (format): the highest edge of the closed classes, this many steps; past it, the open
/// class keeps the raw values.
const DELAY_HIGHEST_STEPS: u64 = 4;

/// The rank of the open class, after the closed ones.
const OPEN_CLASS: usize = DELAY_CLOSED_CLASSES;

/// What the measure of D reads of the settings `frame.interpolation.*`.
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
pub struct DelayRules {
    /// The steps the delays are measured over (`delay_window_ticks`).
    pub window_ticks: u32,
    /// The centile taken, in thousandths (`delay_quantile_permille`).
    pub quantile_permille: u32,
    /// The margin added, a step divided by this (`delay_margin_fraction`).
    pub margin_fraction: u32,
    /// The most D moves per image, a step divided by this (`delay_slew_fraction`).
    pub slew_fraction: u32,
    /// What a starved image adds to D, a step divided by this (`starved_raise_fraction`).
    pub starved_raise_fraction: u32,
}

impl DelayRules {
    /// Judges the rules by the declarations of their settings: the first value out of the
    /// range its setting declares is refused with that range, never brought back within it in
    /// silence.
    ///
    /// # Errors
    ///
    /// `setting.out_of_range`, naming the setting and its range.
    pub fn check(&self) -> Result<(), FrameError> {
        // Every field named, so that a field added stops the compilation until it is judged.
        let Self {
            window_ticks,
            quantile_permille,
            margin_fraction,
            slew_fraction,
            starved_raise_fraction,
        } = *self;
        type Set = FrameInterpolationSettings;
        for (setting, value, range) in [
            (
                Set::DELAY_WINDOW_TICKS,
                window_ticks,
                Set::DELAY_WINDOW_TICKS_RANGE,
            ),
            (
                Set::DELAY_QUANTILE_PERMILLE,
                quantile_permille,
                Set::DELAY_QUANTILE_PERMILLE_RANGE,
            ),
            (
                Set::DELAY_MARGIN_FRACTION,
                margin_fraction,
                Set::DELAY_MARGIN_FRACTION_RANGE,
            ),
            (
                Set::DELAY_SLEW_FRACTION,
                slew_fraction,
                Set::DELAY_SLEW_FRACTION_RANGE,
            ),
            (
                Set::STARVED_RAISE_FRACTION,
                starved_raise_fraction,
                Set::STARVED_RAISE_FRACTION_RANGE,
            ),
        ] {
            if !range.contains(&value) {
                return Err(count_out_of_range(setting, value as usize, &range));
            }
        }
        Ok(())
    }
}

/// The measure of D for one output stage.
#[derive(Debug)]
pub struct DelayMeter {
    rules: DelayRules,
    step_ns: u64,
    edges: [u64; DELAY_CLOSED_CLASSES + 1],
    counts: [u32; DELAY_CLOSED_CLASSES + 1],
    ring: Vec<u64>,
    head: usize,
    filled: usize,
    sequence: u64,
    open: VecDeque<(u64, u64)>,
    delay: Option<u64>,
}

impl DelayMeter {
    /// The measure under `rules`, for steps of `step_ns` nanoseconds: its ring and its file
    /// reserved now, for `window_ticks` delays. Off the frame.
    ///
    /// # Errors
    ///
    /// `setting.out_of_range`: a rule out of the range of its setting (`DelayRules::check`).
    pub fn new(rules: DelayRules, step_ns: u64) -> Result<Self, FrameError> {
        rules.check()?;
        let window = rules.window_ticks as usize;
        let mut meter = Self {
            rules,
            step_ns: step_ns.max(LEAST_STEP_NS),
            edges: [0; DELAY_CLOSED_CLASSES + 1],
            counts: [0; DELAY_CLOSED_CLASSES + 1],
            ring: vec![0; window],
            head: 0,
            filled: 0,
            sequence: 0,
            open: VecDeque::with_capacity(window),
            delay: None,
        };
        meter.place_edges();
        Ok(meter)
    }

    /// The rules it measures under.
    pub fn rules(&self) -> DelayRules {
        self.rules
    }

    /// Takes `rules`, from the next image, without allocating: the window stays the one its ring
    /// was reserved for until the reload of the window (`reload_window`).
    ///
    /// # Errors
    ///
    /// `setting.out_of_range`: a rule out of the range of its setting; the rules before stay.
    pub fn set_rules(&mut self, rules: DelayRules) -> Result<(), FrameError> {
        rules.check()?;
        let window_ticks = self.rules.window_ticks;
        self.rules = DelayRules {
            window_ticks,
            ..rules
        };
        Ok(())
    }

    /// The reload of the window (`reload(resource("delay_window"))`, §9), off the image:
    /// reserves the ring and the file again for `window_ticks` delays and forgets the delays
    /// measured; D keeps its value and moves from it, so that the image does not jump. Nothing
    /// when the window does not change.
    ///
    /// # Errors
    ///
    /// `setting.out_of_range`: a window out of the range of its setting; the measure stays.
    pub fn reload_window(&mut self, window_ticks: u32) -> Result<(), FrameError> {
        if window_ticks == self.rules.window_ticks {
            return Ok(());
        }
        let rules = DelayRules {
            window_ticks,
            ..self.rules
        };
        let delay = self.delay;
        *self = Self::new(rules, self.step_ns)?;
        self.delay = delay;
        Ok(())
    }

    /// Forgets D, not the delays measured: the next image takes the D aimed at, whole. When
    /// the images come back to the measure after a case that did not move D.
    pub(crate) fn forget_delay(&mut self) {
        self.delay = None;
    }

    /// The nanoseconds of a step it measures in.
    pub fn step_ns(&self) -> u64 {
        self.step_ns
    }

    /// Takes steps of `step_ns` nanoseconds: the classes are placed again and the delays kept
    /// counted in them. Off the steady state, when the rate of the track changes.
    pub fn set_step(&mut self, step_ns: u64) {
        let step_ns = step_ns.max(LEAST_STEP_NS);
        if step_ns == self.step_ns {
            return;
        }
        self.step_ns = step_ns;
        self.place_edges();
        self.counts = [0; DELAY_CLOSED_CLASSES + 1];
        self.open.clear();
        let window = self.ring.len();
        let oldest = self.sequence.saturating_sub(self.filled as u64);
        for at in 0..self.filled {
            let place = (self.head + window - self.filled + at) % window;
            let value = self.ring[place];
            self.count_in(oldest + at as u64, value);
        }
    }

    /// Places the edges of the closed classes, from a step divided by `DELAY_LOWEST_DIVISOR`
    /// to `DELAY_HIGHEST_STEPS` steps, in geometric progression.
    fn place_edges(&mut self) {
        let lowest = self.step_ns as f64 / DELAY_LOWEST_DIVISOR as f64;
        let span = (DELAY_HIGHEST_STEPS * DELAY_LOWEST_DIVISOR) as f64;
        let classes = DELAY_CLOSED_CLASSES as f64;
        for (class, edge) in self.edges.iter_mut().enumerate() {
            let at = transcendental::pow(span, class as f64 / classes);
            *edge = (lowest * at).ceil() as u64;
        }
        // The last edge exactly, whatever the rounding of the power.
        self.edges[DELAY_CLOSED_CLASSES] = self.step_ns.saturating_mul(DELAY_HIGHEST_STEPS);
    }

    /// The class of `delay`: the closed class whose edges hold it (the first for a delay
    /// under the lowest edge), or the open one past the last edge. Six comparisons.
    #[inline]
    fn class_of(&self, delay: u64) -> usize {
        if delay > self.edges[DELAY_CLOSED_CLASSES] {
            return OPEN_CLASS;
        }
        // The first edge at or above the delay closes its class.
        let upper = self.edges[1..].partition_point(|&edge| edge < delay);
        upper.min(DELAY_CLOSED_CLASSES - 1)
    }

    /// Counts the delay `value`, of rank `sequence`, in its class.
    #[inline]
    fn count_in(&mut self, sequence: u64, value: u64) {
        let class = self.class_of(value);
        self.counts[class] = self.counts[class].saturating_add(1);
        if class == OPEN_CLASS {
            while self.open.back().is_some_and(|&(_, kept)| kept <= value) {
                self.open.pop_back();
            }
            self.open.push_back((sequence, value));
        }
    }

    /// Measures the delay of one step, in nanoseconds: it enters the window, and the oldest
    /// leaves it. Two increments of the histogram; no allocation.
    pub fn record(&mut self, delay_ns: u64) {
        let window = self.ring.len();
        if self.filled == window {
            let oldest = self.ring[self.head];
            let class = self.class_of(oldest);
            self.counts[class] = self.counts[class].saturating_sub(1);
            let leaving = self.sequence - window as u64;
            if self.open.front().is_some_and(|&(rank, _)| rank == leaving) {
                self.open.pop_front();
            }
        } else {
            self.filled += 1;
        }
        self.ring[self.head] = delay_ns;
        self.head = (self.head + 1) % window;
        self.count_in(self.sequence, delay_ns);
        self.sequence += 1;
    }

    /// The delays in the window.
    pub fn measured(&self) -> usize {
        self.filled
    }

    /// The centile of the delays in the window: the upper edge of its class, or the largest
    /// raw value of the open class when it falls there; `None` before any delay. At most 65
    /// counters read.
    pub fn centile(&self) -> Option<u64> {
        if self.filled == 0 {
            return None;
        }
        let quantile = u64::from(self.rules.quantile_permille);
        let wanted = (self.filled as u64 * quantile).div_ceil(PERMILLE).max(1);
        let mut seen = 0_u64;
        for (class, &count) in self.counts.iter().enumerate() {
            seen += u64::from(count);
            if seen >= wanted {
                return Some(if class == OPEN_CLASS {
                    self.open
                        .front()
                        .map_or(self.edges[DELAY_CLOSED_CLASSES], |&(_, value)| value)
                } else {
                    self.edges[class + 1]
                });
            }
        }
        self.open.front().map(|&(_, value)| value)
    }

    /// The D aimed at: the centile and its margin.
    pub fn target(&self) -> Option<u64> {
        let margin = self.step_ns / u64::from(self.rules.margin_fraction);
        self.centile().map(|centile| centile.saturating_add(margin))
    }

    /// D for the next image: moved towards the target by at most a fraction of a step, so
    /// that the image never jumps, then raised at once by a fraction of a step when the last
    /// image was starved. Taken whole at the first measure. `None` before any delay.
    pub fn image(&mut self, starved: bool) -> Option<u64> {
        let target = self.target();
        let mut delay = match (self.delay, target) {
            (None, Some(target)) => target,
            (None, None) => return None,
            (Some(delay), _) => delay,
        };
        if let Some(target) = target {
            let slew = self.step_ns / u64::from(self.rules.slew_fraction);
            delay = if target > delay {
                delay.saturating_add(slew.min(target - delay))
            } else {
                delay - slew.min(delay - target)
            };
        }
        if starved {
            let raise = self.step_ns / u64::from(self.rules.starved_raise_fraction);
            delay = delay.saturating_add(raise);
        }
        self.delay = Some(delay);
        Some(delay)
    }
}
