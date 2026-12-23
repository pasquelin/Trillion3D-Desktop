//! The clock of the effects (`docs/specs/P1-coeur-du-moteur/002-boucle-d-image/007-temps-du-film-et-horloges.md` §3.17, §4): the fixed step of the effects,
//! apart from the step of the game and from the image. Advanced at each image by the time shown
//! times its scale, it gives the effect steps due, and the age of an effect, deduced from the
//! steps elapsed since its birth, never written in the world.
//!
//! Exact, without drift: the effect time is a whole count of nanoseconds (with a fixed
//! fraction for the scale), and the steps due are the steps of the rate whose whole span it
//! covers, by `Rate::index_at_ns`, never by a sum. It never goes back: when the rate changes,
//! the effect time reached is kept, and the steps of the new rate count from it. On a display
//! driven in `lockstep`, where the time shown at image `n` is the instant of image `n` of its
//! rate, the steps due by image `n` are a function of `n` alone: the same at every launch.
//! Constant work per image, nothing allocated. Made by the module of the effects, which reads
//! its settings and gives them here: without that module, no clock exists.

use t3dd_base::{Nanos, Rate, RationalTime, Rounding};

/// Fixed (format): the bits of the fraction of the scale of the effect time: a scale is held
/// in whole sixty-five-thousand-five-hundred-and-thirty-sixths, so that the time stays a whole
/// count and never drifts.
const SCALE_FRACTION_BITS: u32 = 16;

/// Fixed (format): the scale of one, in the fixed fraction.
const SCALE_ONE: u64 = 1 << SCALE_FRACTION_BITS;

/// Fixed (format): the highest scale the fixed fraction holds, in it: the effect time of an
/// image is then at most its time shown times 65 535.
const SCALE_MOST: u64 = u32::MAX as u64;

/// Fixed (format): the rate the effect time and the ages are given at, one a nanosecond, the
/// unit of its count: an instant of one rate of the effect steps is never rounded under its
/// value when the rate changes.
const EFFECT_TIME_RATE: Rate = Rate::whole(Rate::WHOLE_MAX);

/// What the clock of the effects follows, given by the module of the effects from its settings:
/// read again at the next image.
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
pub struct EffectClockRules {
    /// The rate of the effect steps (`frame.effects.rate_hz`).
    pub rate: Rate,
    /// The most effect steps one image runs (`frame.effects.max_steps_per_image`); past them,
    /// the time is given up, and counted.
    pub max_steps_per_image: u32,
    /// Whether the pause of the game suspends the clock (`frame.effects.follow_game_pause`).
    pub follow_game_pause: bool,
}

/// The clock of the effects: its effect time, its steps elapsed, and what holds it.
#[derive(Clone, Debug)]
pub struct EffectClock {
    rules: EffectClockRules,
    /// The scale of the time shown, in the fixed fraction.
    scale: u64,
    /// The effect time since `origin_ns`, in nanoseconds shifted by the fraction of the
    /// scale.
    time: u128,
    /// The effect time, in nanoseconds, at the start of the step under way when the rate last
    /// changed: where `time` and the steps of the rate count from.
    origin_ns: u64,
    /// The steps elapsed when the rate last changed.
    origin_steps: u64,
    /// The effect steps elapsed: run, skipped, played by a prewarm or given up.
    elapsed: u64,
    /// The effect steps given up past the most per image.
    given_up: u64,
    paused: bool,
    game_paused: bool,
}

impl EffectClock {
    /// A clock under `rules`, at the effect time 0, of scale one, running.
    pub fn new(rules: EffectClockRules) -> Self {
        Self {
            rules,
            scale: SCALE_ONE,
            time: 0,
            origin_ns: 0,
            origin_steps: 0,
            elapsed: 0,
            given_up: 0,
            paused: false,
            game_paused: false,
        }
    }

    /// Its rules.
    #[inline]
    pub fn rules(&self) -> EffectClockRules {
        self.rules
    }

    /// Takes `rules`, at the next image. A new rate counts from the start of the step under
    /// way: the effect time reached there is kept, and so is the part of the step already
    /// elapsed, so no time is lost or counted twice, and the effect time never goes back.
    pub fn set_rules(&mut self, rules: EffectClockRules) {
        if rules.rate != self.rules.rate {
            let start = self.step_start_ns();
            let into = start.saturating_sub(u128::from(self.origin_ns));
            self.time = self.time.saturating_sub(into << SCALE_FRACTION_BITS);
            self.origin_ns = u64::try_from(start).unwrap_or(u64::MAX);
            self.origin_steps = self.elapsed;
        }
        self.rules = rules;
    }

    /// The effect steps due at this image, which showed `shown`: the time shown times the
    /// scale is added to the effect time, and the steps whose whole span it now covers are
    /// due, at most `max_steps_per_image`; the others are given up, and counted. None while
    /// the clock is held.
    #[inline]
    pub fn advance(&mut self, shown: Nanos) -> u32 {
        if self.held() {
            return 0;
        }
        self.time = self
            .time
            .saturating_add(u128::from(shown.0) * u128::from(self.scale));
        let due = self.catch_up();
        let run = due.min(u64::from(self.rules.max_steps_per_image));
        self.given_up = self.given_up.saturating_add(due - run);
        t3dd_base::saturated_u32_of(run)
    }

    /// Holds the clock: no effect time passes.
    pub fn pause(&mut self) {
        self.paused = true;
    }

    /// Lets the clock run again.
    pub fn resume(&mut self) {
        self.paused = false;
    }

    /// Whether the game is paused: the clock is held with it when its rules follow the pause
    /// of the game.
    pub fn set_game_paused(&mut self, paused: bool) {
        self.game_paused = paused;
    }

    /// The scale of the time shown: 1 runs the effects at the speed of the images, 0 holds
    /// them; a value below 0, or not a number, is 0, and one past 65 535 is 65 535. Held in
    /// whole sixty-five-thousand-five-hundred-and-thirty-sixths.
    pub fn set_scale(&mut self, scale: f32) {
        let fixed = (f64::from(scale) * SCALE_ONE as f64).round();
        self.scale = if fixed.is_nan() || fixed <= 0.0 {
            0
        } else {
            (fixed as u64).min(SCALE_MOST)
        };
    }

    /// Skips `by` of effect time: the steps it spans are elapsed, never run. A span below 0 is
    /// nothing.
    pub fn skip(&mut self, by: RationalTime) {
        self.add_time(by);
        let _ = self.catch_up();
    }

    /// Plays `span` of effect time before the first image of an effect: the steps it spans,
    /// to run now, without the most per image. A span below 0 is nothing.
    pub fn prewarm(&mut self, span: RationalTime) -> u32 {
        self.add_time(span);
        t3dd_base::saturated_u32_of(self.catch_up())
    }

    /// The effect time of the steps elapsed, to the nanosecond: it never goes back, whatever
    /// the rates the clock had.
    #[inline]
    pub fn now(&self) -> RationalTime {
        RationalTime::new(
            i64::try_from(self.step_start_ns()).unwrap_or(i64::MAX),
            EFFECT_TIME_RATE,
        )
    }

    /// The age of an effect born at `born`, an effect time of this clock: the effect time
    /// elapsed since, to the nanosecond.
    #[inline]
    pub fn age(&self, born: RationalTime) -> RationalTime {
        let born = born.rescale(EFFECT_TIME_RATE, Rounding::Floor).value;
        RationalTime::new(self.now().value.saturating_sub(born), EFFECT_TIME_RATE)
    }

    /// The effect time, in nanoseconds, at the start of the step under way: the origin of the
    /// rate, and the steps elapsed since at that rate.
    #[inline]
    fn step_start_ns(&self) -> u128 {
        let steps = self.elapsed.saturating_sub(self.origin_steps);
        u128::from(self.origin_ns).saturating_add(self.rules.rate.instant_ns(steps))
    }

    /// The effect steps given up past the most per image, since the clock was made.
    #[inline]
    pub fn given_up(&self) -> u64 {
        self.given_up
    }

    /// Whether no effect time passes: paused, or the game paused and followed.
    #[inline]
    fn held(&self) -> bool {
        self.paused || (self.rules.follow_game_pause && self.game_paused)
    }

    /// Adds `span`, not scaled, to the effect time.
    fn add_time(&mut self, span: RationalTime) {
        let ns = u128::try_from(span.to_ns_floor()).unwrap_or(0);
        self.time = self.time.saturating_add(ns << SCALE_FRACTION_BITS);
    }

    /// The steps whose whole span the effect time now covers and that were not yet elapsed:
    /// elapsed now.
    #[inline]
    fn catch_up(&mut self) -> u64 {
        let ns = u64::try_from(self.time >> SCALE_FRACTION_BITS).unwrap_or(u64::MAX);
        let total = self
            .origin_steps
            .saturating_add(self.rules.rate.index_at_ns(ns));
        let due = total.saturating_sub(self.elapsed);
        self.elapsed = self.elapsed.max(total);
        due
    }
}
