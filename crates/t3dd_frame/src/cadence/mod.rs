//! The cadence of the images (`docs/design/frame.md` §3.9, §3.12, §3.16 point 6): the delay of
//! display D, the case the mode `auto` takes and its lock, the instant each image shows, and
//! the blend that keeps the image from jumping when the case or the display changes.
//!
//! Per output stage, by the exclusive node of its image that takes the slots, never by the
//! conductor: the delays of the steps taken enter the measure of D (`DelayMeter`), the case is
//! chosen again when the display, the rate or a setting changes (`choose_cadence`), and the
//! instant shown is the start of the image less D, in the simulated time of the track; in the
//! cases where the phase is locked, the step just published. Constant work per image, and per
//! step taken; nothing allocated.

mod case;
mod delay;

pub use case::{CadenceCase, CadenceChoice, CadenceInputs, CadenceLock, choose_cadence};
pub use delay::{
    DELAY_CLOSED_CLASSES, DELAY_HIGHEST_STEPS, DELAY_LOWEST_DIVISOR, DelayMeter, DelayRules,
};

use t3dd_base::Nanos;
use t3dd_settings::{PublishedCopies, SettingType};

use crate::clock::{RealAnchor, SimClock, SimInstant};
use crate::interp::{DisplayInstant, InterpolationMode};
use crate::ring::FrameSlot;
use crate::settings::{FrameCadenceSettings, FrameInterpolationSettings};
use crate::track::FrameError;

/// The blend under way from the instants of a former case to those of the new one: what the
/// former rule placed ahead of the new one when the case changed, taken back evenly over the
/// span.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
struct Blend {
    /// The simulated nanoseconds the former rule was ahead (positive) or behind.
    offset_ns: i128,
    /// The real instant the case changed.
    from: Nanos,
    /// The real nanoseconds the blend lasts.
    span_ns: u64,
}

/// The cadence of one output stage: its case, its measure of D, the blend under way, and the
/// image it last placed.
#[derive(Debug)]
pub struct OutputCadence {
    choice: Option<CadenceChoice>,
    meter: DelayMeter,
    blend: Option<Blend>,
    last: Option<(Nanos, SimInstant)>,
    changes: u64,
}

impl OutputCadence {
    /// The cadence of a stage measuring D under `rules`, for steps of `step_ns`
    /// nanoseconds. Off the frame.
    pub fn new(rules: DelayRules, step_ns: u64) -> Self {
        Self {
            choice: None,
            meter: DelayMeter::new(rules, step_ns),
            blend: None,
            last: None,
            changes: 0,
        }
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
    pub fn choice(&self) -> Option<CadenceChoice> {
        self.choice
    }

    /// The changes of case since the stage was made: what `frame.cadence_changed` says.
    pub fn changes(&self) -> u64 {
        self.changes
    }

    /// Chooses the case again from `inputs`, at the real instant `now`: a case that changes
    /// is counted, and the instants pass from the former rule to the new one in `blend_ticks`
    /// steps of `step_ns` (`frame.interpolation.blend_ticks`, a count of steps).
    ///
    /// # Errors
    ///
    /// `frame.follow_sim_unavailable`: `follow_sim` forced on a display that does not allow
    /// it; the former case stays.
    pub fn choose(
        &mut self,
        inputs: &CadenceInputs,
        blend_ticks: u32,
        step_ns: u64,
        now: Nanos,
    ) -> Result<CadenceChoice, FrameError> {
        let choice = choose_cadence(inputs)?;
        if self.choice.is_some_and(|former| former != choice) {
            self.changes += 1;
            self.blend = Some(Blend {
                offset_ns: 0,
                from: now,
                span_ns: step_ns.saturating_mul(u64::from(blend_ticks)),
            });
        }
        self.choice = Some(choice);
        Ok(choice)
    }

    /// Measures the delay of each step of `slot`, taken by an image at the real instant
    /// `taken`: from the instant each was due, under the real anchor the slot carries, to
    /// `taken`. A slot without its anchor measures nothing. One record per step.
    pub fn take_slot(&mut self, slot: &FrameSlot, taken: Nanos) {
        let publication = slot.publication();
        let Some(real) = publication.real_anchor() else {
            return;
        };
        for clock in publication.clocks() {
            let due = due_at(real, clock.start);
            self.meter.record(taken.0.saturating_sub(due.0));
        }
    }

    /// The instant the image that starts at the real instant `start` shows, under the real
    /// anchor `real`, with `newest` the newest step published, and whether the image before
    /// was starved: the step just published in the modes that show it (`latest`,
    /// `follow_sim`), the start less D otherwise, D moved for this image. Past the first
    /// image of a new case, the instant passes from the former rule to the new one by the
    /// blend.
    pub fn instant(
        &mut self,
        start: Nanos,
        real: RealAnchor,
        newest: SimClock,
        starved: bool,
    ) -> DisplayInstant {
        let mode = self
            .choice
            .map_or(InterpolationMode::Interpolate, |choice| choice.mode);
        let rule = match mode {
            InterpolationMode::Latest | InterpolationMode::FollowSim => newest.end,
            InterpolationMode::Auto
            | InterpolationMode::Interpolate
            | InterpolationMode::Extrapolate => {
                let delay = self.meter.image(starved).unwrap_or(0);
                sim_at(real, Nanos(start.0.saturating_sub(delay)))
            }
        };
        // The offset of a blend just begun: where the former rule would have placed this
        // image, against the new one.
        if let (Some(blend), Some((before, tau))) = (self.blend.as_mut(), self.last)
            && blend.from >= before
            && blend.offset_ns == 0
        {
            let former = sim_at(
                RealAnchor {
                    real: before,
                    sim: tau,
                    ..real
                },
                start,
            );
            blend.offset_ns = i128::from(former.0) - i128::from(rule.0);
        }
        let tau = match self.blend {
            Some(blend) if blend.span_ns > 0 => {
                let elapsed = start.0.saturating_sub(blend.from.0).min(blend.span_ns);
                let left = i128::from(blend.span_ns - elapsed);
                let offset = blend.offset_ns * left / i128::from(blend.span_ns);
                if left == 0 {
                    self.blend = None;
                }
                let placed = (i128::from(rule.0) + offset).max(0);
                SimInstant(u64::try_from(placed).unwrap_or(u64::MAX))
            }
            _ => {
                self.blend = None;
                rule
            }
        };
        self.last = Some((start, tau));
        DisplayInstant {
            tau,
            fraction: fraction_in(newest, tau),
        }
    }
}

/// The real instant a step that starts at `start` is due at under `real`.
#[inline]
pub fn due_at(real: RealAnchor, start: SimInstant) -> Nanos {
    let span = start.0.saturating_sub(real.sim.0);
    Nanos(real.real.0.saturating_add(real.speed.real_span(span)))
}

/// The simulated instant reached at the real instant `at` under `real`: the anchor's own
/// before it.
#[inline]
pub fn sim_at(real: RealAnchor, at: Nanos) -> SimInstant {
    let elapsed = at.0.saturating_sub(real.real.0);
    SimInstant(real.sim.0.saturating_add(real.speed.sim_span(elapsed)))
}

/// Where `tau` falls in the steps that end with `newest`, from 0 at the start of the step
/// that holds it to 1 at its end, the steps taken of the length of `newest`; 1 past it.
#[inline]
fn fraction_in(newest: SimClock, tau: SimInstant) -> f32 {
    let span = newest.end.0.saturating_sub(newest.start.0).max(1);
    if tau >= newest.end {
        return 1.0;
    }
    let before = newest.end.0 - tau.0;
    let into = span - before % span;
    // A fraction of one step: an `f32` keeps it.
    (into as f64 / span as f64) as f32
}

/// What an output stage reads of its settings at the start of an image: the rules of D, the
/// mode, the lock and its tolerance, the steps of an extrapolation and the distance that cuts.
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
    /// `frame.interpolation.snap_distance_m`.
    pub snap_distance_m: f64,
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
            snap_distance_m: interpolation.snap_distance_m,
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
            let read = |setting: t3dd_settings::SettingRef| copy.read(setting.field);
            let whole = |setting, kept: u32| {
                read(setting)
                    .as_unsigned()
                    .and_then(|value| u32::try_from(value).ok())
                    .unwrap_or(kept)
            };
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
            rules.snap_distance_m = read(Set::SNAP_DISTANCE_M)
                .as_float()
                .unwrap_or(rules.snap_distance_m);
            if let Ok(mode) = InterpolationMode::from_value(&read(Set::MODE)) {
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
            rules.tolerance_ppm = copy
                .read(Set::LOCK_TOLERANCE_PPM.field)
                .as_unsigned()
                .and_then(|value| u32::try_from(value).ok())
                .unwrap_or(rules.tolerance_ppm);
        }
        Some(rules)
    }
}
