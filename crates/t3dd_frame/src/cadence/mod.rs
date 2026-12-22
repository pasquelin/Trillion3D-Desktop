//! The cadence of the images (`docs/specs/P1-coeur-du-moteur/002-boucle-d-image/004-point-de-service-et-publication.md` §3.9, §3.12, §3.16): the delay of
//! display D, the case the mode `auto` takes and its lock, the instant each image shows, and
//! the blend that keeps the image from jumping when the case or the display changes.
//!
//! Per output stage, by the exclusive node of its image that takes the slots, never by the
//! conductor: the delays of the steps taken enter the measure of D (`DelayMeter`), the case is
//! chosen again when the display, the rate or a setting changes (`choose_cadence`), and the
//! instant shown is the start of the image less D, in the simulated time of the track; in the
//! cases where the phase is locked, the step just published. Constant work per image, and per
//! step taken; nothing allocated. And the clock of the effects, whose fixed step is apart from
//! the step of the game and from the image (`EffectClock`). `ImagePlacing` puts it together for a
//! stage that feeds consumers.

mod case;
mod delay;
mod effect_clock;
mod placing;

pub use case::{CadenceCase, CadenceChoice, CadenceInputs, CadenceLock, choose_cadence};
pub use delay::{DelayMeter, DelayRules};
pub use effect_clock::{EffectClock, EffectClockRules};
pub use placing::ImagePlacing;
pub(crate) use placing::{DELAY_WINDOW, UNPLACED};

use t3dd_base::Nanos;
use t3dd_settings::{PublishedCopies, SettingRef, SettingSetValue, SettingType};

use crate::clock::{RealAnchor, SimClock, SimInstant};
use crate::interp::{DisplayInstant, InterpolationMode};
use crate::ring::FrameSlot;
use crate::settings::{FrameCadenceSettings, FrameInterpolationSettings};
use crate::track::FrameError;

/// Fixed (structure): the shortest length of a step, in nanoseconds, that the cadence and the
/// interpolation divide by: a step without length, which no rate gives, still divides. Not a
/// behaviour, so not a setting.
pub(crate) const LEAST_STEP_NS: u64 = 1;

/// Fixed (structure): the last steps taken that are kept: what the delay of display spans, with
/// room to spare. An image placed before them holds the start of the oldest anchor. Not a
/// behaviour, so not a setting.
const TAKEN_STEPS: usize = 16;

/// The last steps taken, each its clock and the real anchor it was played under: an image placed
/// before the newest anchor goes on under the one that ran then, so that a new speed, rate or
/// resume neither holds nor hurries what is shown, and its fraction is that of the step that holds
/// its instant, whatever the length of the steps after it.
#[derive(Debug, Default)]
struct TakenSteps {
    held: [Option<(SimClock, RealAnchor)>; TAKEN_STEPS],
    /// Where the newest one is.
    newest: usize,
}

impl TakenSteps {
    /// Whether no step is kept.
    #[inline]
    fn is_empty(&self) -> bool {
        self.held[self.newest].is_none()
    }

    /// Keeps a step taken, in the place of the oldest.
    #[inline]
    fn note(&mut self, clock: SimClock, real: RealAnchor) {
        self.newest = (self.newest + 1) % TAKEN_STEPS;
        self.held[self.newest] = Some((clock, real));
    }

    /// The steps, from the newest back to the oldest; the simulated time gone back (a state of the
    /// world restored) ends them.
    #[inline]
    fn back(&self) -> impl Iterator<Item = (SimClock, RealAnchor)> + '_ {
        let mut before = SimInstant(u64::MAX);
        (0..TAKEN_STEPS)
            .map_while(|back| self.held[(self.newest + TAKEN_STEPS - back) % TAKEN_STEPS])
            .take_while(move |(clock, _)| clock.end <= core::mem::replace(&mut before, clock.start))
    }

    /// The simulated instant reached at the real instant `at`, `real` being the newest anchor:
    /// under the anchor that ran then, never past the start of the one after it. One comparison
    /// past the newest anchor, the steady state.
    #[inline]
    fn sim_at(&self, real: RealAnchor, at: Nanos) -> SimInstant {
        if at >= real.real {
            return real.sim_at(at);
        }
        let mut after = real.sim;
        for (_, former) in self.back() {
            if at >= former.real {
                return former.sim_at(at).min(after);
            }
            after = after.min(former.sim);
        }
        after
    }

    /// Where `tau` falls in the step that holds it, from 0 at its start to just under 1 at its
    /// end; in the steps that end with `newest`, all of its length, when none kept holds it.
    #[inline]
    fn fraction(&self, newest: SimClock, tau: SimInstant) -> f32 {
        self.back()
            .take_while(|(clock, _)| tau < clock.end)
            .find(|(clock, _)| clock.start <= tau)
            .map_or_else(
                || fraction_in(newest, tau),
                |(clock, _)| fraction_in(clock, tau),
            )
    }
}

/// The blend under way from the instants of a former case to those of the new one: what the
/// former rule placed ahead of the new one when the case changed, taken back evenly over the
/// span.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
struct Blend {
    /// The simulated nanoseconds the former rule was ahead (positive) or behind, measured at
    /// the first image placed after the change: none before it.
    offset_ns: Option<i128>,
    /// The real instant the case changed.
    from: Nanos,
    /// The real nanoseconds the blend lasts.
    span_ns: u64,
}

/// The cadence of one output stage: its case, its measure of D, the blend under way, the image
/// it last placed and the mode that image is drawn in.
#[derive(Debug)]
pub struct OutputCadence {
    choice: CadenceChoice,
    meter: DelayMeter,
    blend: Option<Blend>,
    last: Option<(Nanos, SimInstant)>,
    drawn: InterpolationMode,
    changes: u64,
    delay_ns: u64,
    steps: TakenSteps,
}

impl OutputCadence {
    /// The cadence of a stage whose first case is `first`, measuring D under `rules`, for
    /// steps of `step_ns` nanoseconds. Off the frame.
    ///
    /// # Errors
    ///
    /// `setting.out_of_range`: a rule of D out of the range of its setting.
    pub fn new(first: CadenceChoice, rules: DelayRules, step_ns: u64) -> Result<Self, FrameError> {
        Ok(Self {
            choice: first,
            meter: DelayMeter::new(rules, step_ns)?,
            blend: None,
            last: None,
            drawn: first.mode,
            changes: 0,
            delay_ns: 0,
            steps: TakenSteps::default(),
        })
    }

    /// The measure of D.
    pub fn meter(&self) -> &DelayMeter {
        &self.meter
    }

    /// The same, to change its rules or its step.
    pub fn meter_mut(&mut self) -> &mut DelayMeter {
        &mut self.meter
    }

    /// The case and mode chosen last.
    pub fn choice(&self) -> CadenceChoice {
        self.choice
    }

    /// The mode the image `instant` placed last is drawn in, what the interpolation is given:
    /// that of the case, but `interpolate` while a blend passes to a case that shows the step
    /// just published, so that the image follows the instant the blend places.
    pub fn mode(&self) -> InterpolationMode {
        self.drawn
    }

    /// The changes of case since the stage was made: what `frame.cadence_changed` says.
    pub fn changes(&self) -> u64 {
        self.changes
    }

    /// The D the image placed last was placed by, in nanoseconds: none in the modes that show the
    /// step just published, nor before any delay is measured.
    pub fn delay_ns(&self) -> u64 {
        self.delay_ns
    }

    /// Chooses the case again from `inputs`, at the real instant `now`: a case that changes
    /// is counted, and the instants pass from the former rule to the new one in `blend_ticks`
    /// steps of the measure of D (`frame.interpolation.blend_ticks`, a count of steps); before
    /// the very first image, nothing shown is to be kept continuous, and no blend starts.
    ///
    /// # Errors
    ///
    /// `frame.follow_sim_unavailable`: `follow_sim` forced on a display that does not allow
    /// it; the former case stays.
    pub fn choose(
        &mut self,
        inputs: &CadenceInputs,
        blend_ticks: u32,
        now: Nanos,
    ) -> Result<CadenceChoice, FrameError> {
        let choice = choose_cadence(inputs)?;
        // Back to the measure from a case that showed the step just published: D, not moved
        // meanwhile, is taken whole at the next image, the blend keeping that image from
        // jumping.
        if shows_latest(self.choice.mode) && !shows_latest(choice.mode) {
            self.meter.forget_delay();
        }
        if choice != self.choice {
            self.changes += 1;
            if self.last.is_some() {
                self.blend = Some(Blend {
                    offset_ns: None,
                    from: now,
                    span_ns: self.meter.step_ns().saturating_mul(u64::from(blend_ticks)),
                });
            }
        }
        self.choice = choice;
        Ok(choice)
    }

    /// Measures the delay of each step of `slot`, taken by an image at the real instant
    /// `taken`: from the instant each was due, under the real anchor of the lot that played it,
    /// to `taken`. A step without an anchor, which does not follow the real time, measures nothing,
    /// and forgets the steps before it: their anchors say nothing of the simulated time after it.
    /// One record per step, and the step kept.
    pub fn take_slot(&mut self, slot: &FrameSlot, taken: Nanos) {
        for step in slot.step_index() {
            if let Some(real) = step.real {
                let due = real.real_at(step.clock.start);
                self.meter.record(taken.0.saturating_sub(due.0));
                self.steps.note(step.clock, real);
            } else if !self.steps.is_empty() {
                self.forget_steps();
            }
        }
    }

    /// Forgets the steps taken: the next ones are of another track, whose simulated time is its
    /// own.
    pub(crate) fn forget_steps(&mut self) {
        self.steps = TakenSteps::default();
    }

    /// The instant the image that starts at the real instant `start` shows when the steps do not
    /// follow the real time: the end of `newest`, the newest step published, whatever the mode. No
    /// delay places it, no blend goes on, and the delay of display is taken whole again at the
    /// first image placed by it.
    fn newest_shown(&mut self, start: Nanos, newest: SimClock) -> DisplayInstant {
        self.delay_ns = 0;
        self.meter.forget_delay();
        self.blend = None;
        self.last = Some((start, newest.end));
        self.drawn = InterpolationMode::Latest;
        DisplayInstant {
            tau: newest.end,
            fraction: 1.0,
        }
    }

    /// The instant the image that starts at the real instant `start` shows, with `newest` the
    /// newest step published, `real` its real anchor, and whether the image before was starved.
    /// Without an anchor, the steps do not follow the real time: the end of `newest`, whatever the
    /// mode (`newest_shown`). Under one: the step just published in the modes that show it
    /// (`latest`, `follow_sim`), the start less D otherwise, D moved for this image; a return to
    /// the measure takes the D aimed at then, whole, never one left from before. An image placed
    /// before `real` goes on under the anchor of the steps before it (`take_slot`). Past the first
    /// image of a new case, the instant passes from the former rule to the new one by the
    /// blend, never to an instant older than that of the image before; the mode the image is
    /// drawn in is then `mode`.
    pub fn instant(
        &mut self,
        start: Nanos,
        real: Option<RealAnchor>,
        newest: SimClock,
        starved: bool,
    ) -> DisplayInstant {
        let Some(real) = real else {
            return self.newest_shown(start, newest);
        };
        let mode = self.choice.mode;
        let rule = if shows_latest(mode) {
            self.delay_ns = 0;
            newest.end
        } else {
            self.delay_ns = self.meter.image(starved).unwrap_or(0);
            let at = Nanos(start.0.saturating_sub(self.delay_ns));
            self.steps.sim_at(real, at)
        };
        // The offset of a blend just begun: where the former rule, carried on from the image
        // placed last, would have placed this image, against the new one.
        if let Some(blend) = self.blend.as_mut()
            && blend.offset_ns.is_none()
        {
            let former = self.last.map(|(before, tau)| {
                let from = RealAnchor {
                    real: before,
                    sim: tau,
                    ..real
                };
                from.sim_at(start)
            });
            blend.offset_ns =
                Some(former.map_or(0, |former| i128::from(former.0) - i128::from(rule.0)));
        }
        let (tau, drawn) = match self.blend {
            Some(blend) if blend.span_ns > 0 => {
                let elapsed = start.0.saturating_sub(blend.from.0).min(blend.span_ns);
                let left = i128::from(blend.span_ns - elapsed);
                let offset = blend.offset_ns.unwrap_or(0) * left / i128::from(blend.span_ns);
                let placed = (i128::from(rule.0) + offset).max(0);
                let placed = SimInstant(u64::try_from(placed).unwrap_or(u64::MAX));
                // Never past the end of the newest step, unless the image extrapolates or the
                // image before already was (the hold below keeps it): the offset taken back in
                // a straight line would pass the steps, which come by whole steps, and the
                // image would show none.
                let placed = if mode == InterpolationMode::Extrapolate {
                    placed
                } else {
                    placed.min(newest.end)
                };
                // Never older than the image before: a lead is taken back by holding the
                // instant, never by playing the scene backwards; the blend ends once the new
                // rule has caught up.
                let held = self.last.filter(|&(_, before)| placed < before);
                let tau = held.map_or(placed, |(_, before)| before);
                if left == 0 && held.is_none() {
                    self.blend = None;
                    (tau, mode)
                } else {
                    (tau, interpolating(mode))
                }
            }
            _ => {
                self.blend = None;
                (rule, mode)
            }
        };
        self.last = Some((start, tau));
        self.drawn = drawn;
        DisplayInstant {
            tau,
            fraction: self.steps.fraction(newest, tau),
        }
    }
}

/// Whether `mode` shows the step just published rather than an instant placed by D.
#[inline]
const fn shows_latest(mode: InterpolationMode) -> bool {
    matches!(
        mode,
        InterpolationMode::Latest | InterpolationMode::FollowSim
    )
}

/// The mode an image of a blend is drawn in: a mode that shows the step just published
/// interpolates at the instant the blend places.
#[inline]
const fn interpolating(mode: InterpolationMode) -> InterpolationMode {
    if shows_latest(mode) {
        InterpolationMode::Interpolate
    } else {
        mode
    }
}

/// Where `tau` falls in the steps that end with `newest`, from 0 at the start of the step
/// that holds it to just under 1 at its end, every step taken of the length of `newest`: the
/// fraction between the two states that bound the step holding `tau`. 1 at or past the end of
/// `newest`.
#[inline]
fn fraction_in(newest: SimClock, tau: SimInstant) -> f32 {
    let span = newest
        .end
        .0
        .saturating_sub(newest.start.0)
        .max(LEAST_STEP_NS);
    if tau >= newest.end {
        return 1.0;
    }
    // One division: a rest of 0 is the start of a step.
    let rest = (newest.end.0 - tau.0) % span;
    let into = if rest == 0 { 0 } else { span - rest };
    // A fraction of one step: an `f32` keeps it.
    (into as f64 / span as f64) as f32
}

/// What an output stage reads of its settings at the start of an image: the rules of D, the
/// mode, the lock and its tolerance, and the steps of an extrapolation. The distance that cuts,
/// of the scope of a track, is read from the copy of the track (`CpuInterpolation::read_track_copy`).
#[derive(Clone, Copy, PartialEq, Debug)]
pub struct StageRules {
    /// The rules of the measure of D.
    pub delay: DelayRules,
    /// `frame.interpolation.mode`.
    pub mode: InterpolationMode,
    /// `frame.cadence.lock`.
    pub lock: CadenceLock,
    /// `frame.cadence.lock_tolerance_ppm`.
    pub tolerance_ppm: u32,
    /// `frame.interpolation.extrapolate_max_ticks`.
    pub extrapolate_max_ticks: u32,
}

impl Default for StageRules {
    /// The defaults declared.
    fn default() -> Self {
        Self::of(
            &FrameInterpolationSettings::default(),
            &FrameCadenceSettings::default(),
        )
    }
}

impl StageRules {
    /// The rules the two sets give.
    pub fn of(interpolation: &FrameInterpolationSettings, cadence: &FrameCadenceSettings) -> Self {
        Self {
            delay: DelayRules {
                window_ticks: interpolation.delay_window_ticks,
                quantile_permille: interpolation.delay_quantile_permille,
                margin_fraction: interpolation.delay_margin_fraction,
                slew_fraction: interpolation.delay_slew_fraction,
                starved_raise_fraction: interpolation.starved_raise_fraction,
            },
            mode: interpolation.mode,
            lock: cadence.lock,
            tolerance_ppm: cadence.lock_tolerance_ppm,
            extrapolate_max_ticks: interpolation.extrapolate_max_ticks,
        }
    }

    /// Reads again the rules from `copies`, the copies of the scope of a stage, when the
    /// buffers applied at the start of its image changed one of the two sets: `None` when
    /// neither changed, so that an image where nothing changed reads nothing. A set the stage
    /// has no copy of keeps its rules.
    pub fn read_changed(&self, copies: &PublishedCopies) -> Option<Self> {
        let changed = |set| copies.changed(set).is_some_and(|bits| !bits.is_clear());
        let interpolation_changed = changed(FrameInterpolationSettings::DECL);
        let cadence_changed = changed(FrameCadenceSettings::DECL);
        if !interpolation_changed && !cadence_changed {
            return None;
        }
        let mut rules = *self;
        if let Some(copy) = copies
            .get(FrameInterpolationSettings::DECL)
            .filter(|_| interpolation_changed)
        {
            let whole = |setting, kept| whole_of(copy, setting, kept);
            type Set = FrameInterpolationSettings;
            rules.delay.window_ticks = whole(Set::DELAY_WINDOW_TICKS, rules.delay.window_ticks);
            rules.delay.quantile_permille =
                whole(Set::DELAY_QUANTILE_PERMILLE, rules.delay.quantile_permille);
            rules.delay.margin_fraction =
                whole(Set::DELAY_MARGIN_FRACTION, rules.delay.margin_fraction);
            rules.delay.slew_fraction = whole(Set::DELAY_SLEW_FRACTION, rules.delay.slew_fraction);
            rules.delay.starved_raise_fraction = whole(
                Set::STARVED_RAISE_FRACTION,
                rules.delay.starved_raise_fraction,
            );
            rules.extrapolate_max_ticks =
                whole(Set::EXTRAPOLATE_MAX_TICKS, rules.extrapolate_max_ticks);
            if let Ok(mode) = InterpolationMode::from_value(&copy.read(Set::MODE.field)) {
                rules.mode = mode;
            }
        }
        if let Some(copy) = copies
            .get(FrameCadenceSettings::DECL)
            .filter(|_| cadence_changed)
        {
            type Set = FrameCadenceSettings;
            if let Ok(lock) = CadenceLock::from_value(&copy.read(Set::LOCK.field)) {
                rules.lock = lock;
            }
            rules.tolerance_ppm = whole_of(copy, Set::LOCK_TOLERANCE_PPM, rules.tolerance_ppm);
        }
        Some(rules)
    }
}

/// The whole number `copy` holds for `setting`, or `kept` when it holds none that fits.
#[inline]
fn whole_of(copy: &dyn SettingSetValue, setting: SettingRef, kept: u32) -> u32 {
    copy.read(setting.field)
        .as_unsigned()
        .and_then(|value| u32::try_from(value).ok())
        .unwrap_or(kept)
}
