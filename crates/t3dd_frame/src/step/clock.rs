//! The settings of the clock a track reads in its own copies (`docs/specs/P1-coeur-du-moteur/002-boucle-d-image/002-architecture-conducteur-et-lots.md` §3.5,
//! §3.8): the eleven settings `frame.*` of scope `track`, in five sets, its rate and its step
//! mode among them (`002-architecture-conducteur-et-lots.md` A14.134). Node 1 reads them only at
//! a boundary whose step 1c applied a version that changed one of the five sets; node S2 reads
//! them for a track being born. Where the world holds no copy, the value every track reads
//! stays.

use core::num::NonZeroU32;

use t3dd_base::Rate;
use t3dd_ecs::World;
use t3dd_settings::{
    FieldIndex, ReloadTarget, SettingRef, SettingSetDecl, SettingSetValue, SettingType,
    SettingValue,
};

use crate::clock::{SimSpeed, StepMode};
use crate::conductor::TrackClockSettings;
use crate::settings::{
    FrameLockstepSettings, FramePipelineSettings, FrameSimSettings, FrameTimeSettings,
    FrameVariableStepSettings, read_copy,
};

/// Fixed (structure): the five sets the settings of the clock of a track live in, by their
/// declarations.
const CLOCK_SETS: [&SettingSetDecl; 5] = [
    FrameTimeSettings::DECL,
    FrameSimSettings::DECL,
    FramePipelineSettings::DECL,
    FrameVariableStepSettings::DECL,
    FrameLockstepSettings::DECL,
];

/// Fixed (format): the resource whose reload takes the bounds of catching up and the ring of a
/// track (five settings of `frame.sim.*` and `frame.pipeline.*`), as their declarations name it.
pub(crate) const FRAME_SLOTS: ReloadTarget = ReloadTarget::Resource("frame_slots");

/// Fixed (format): the resource whose reload takes the steps per image of a track in lockstep
/// (`frame.lockstep.substeps`), with a new anchor of its clock, as its declaration names it.
pub(crate) const TRACK_CLOCK: ReloadTarget = ReloadTarget::Resource("track_clock");

/// Fixed (structure): the two reloads the settings of the clock of a track wait for, each said
/// reloaded at most once per track at a time.
pub(crate) const CLOCK_RELOADS: [ReloadTarget; 2] = [FRAME_SLOTS, TRACK_CLOCK];

/// What is known of the wait of one setting of the clock: nothing waits (or, in what a lot of
/// service tells, nothing changed), the value that waits, or, in what a lot of service tells
/// only, the end of the wait.
#[derive(Clone, Copy, PartialEq, Eq, Debug, Default)]
pub(crate) enum Waiting<T> {
    #[default]
    Nothing,
    Value(T),
    Ended,
}

impl<T: Copy + PartialEq> Waiting<T> {
    /// Whether this wait, told by a lot of service, is a value other than the one `kept`.
    fn replaces(self, kept: Self) -> bool {
        self.value()
            .is_some_and(|value| kept.value() != Some(value))
    }

    /// What a lot of service tells of the setting: the value that waits, read by `read`, when
    /// one is told (a value no setting of the build gives changes nothing), or the end of the
    /// wait.
    pub(crate) fn tell(
        &mut self,
        told: Option<&SettingValue>,
        read: fn(&SettingValue) -> Option<T>,
    ) {
        match told {
            Some(value) => {
                if let Some(value) = read(value) {
                    *self = Self::Value(value);
                }
            }
            None => *self = Self::Ended,
        }
    }

    /// What `newer`, told by a later lot of service, makes of the wait kept: replaced by its
    /// value, emptied by its end, kept when it tells nothing.
    pub(crate) fn follow(&mut self, newer: Self) {
        match newer {
            Self::Nothing => {}
            Self::Value(_) => *self = newer,
            Self::Ended => *self = Self::Nothing,
        }
    }

    /// The value that waits.
    pub(crate) fn value(self) -> Option<T> {
        match self {
            Self::Value(value) => Some(value),
            Self::Nothing | Self::Ended => None,
        }
    }
}

/// The waits of the seven settings of the clock of a track for the reload of their resource:
/// what node S2 of the main track reads of them in a series (`SettingsService::pending_reloads`),
/// then what the conductor keeps over what node 1 reads in the copies until the reload of the
/// track takes them, then says them reloaded. Empty, it changes nothing.
#[derive(Clone, Copy, PartialEq, Eq, Debug, Default)]
pub(crate) struct ClockWaits {
    catchup_span_ms: Waiting<u32>,
    max_ticks_per_job: Waiting<Option<u32>>,
    max_backlog_ticks: Waiting<Option<u32>>,
    backlog_lots: Waiting<u32>,
    max_pending_ticks: Waiting<Option<u32>>,
    lockstep_substeps: Waiting<Option<u32>>,
    rate_hz: Waiting<Rate>,
}

impl ClockWaits {
    /// Takes what a series told of the setting at `location` (its set and its field), when it
    /// is one of the seven: `Some` value that waits, or `None` for the end of its wait.
    pub(crate) fn tell(
        &mut self,
        location: (&'static SettingSetDecl, FieldIndex),
        told: Option<&SettingValue>,
    ) {
        let is = |setting: SettingRef| {
            core::ptr::eq(setting.set, location.0) && setting.field == location.1
        };
        if is(FrameSimSettings::CATCHUP_SPAN_MS) {
            self.catchup_span_ms.tell(told, whole);
        } else if is(FrameSimSettings::MAX_TICKS_PER_JOB) {
            self.max_ticks_per_job.tell(told, optional);
        } else if is(FrameSimSettings::MAX_BACKLOG_TICKS) {
            self.max_backlog_ticks.tell(told, optional);
        } else if is(FrameSimSettings::BACKLOG_LOTS) {
            self.backlog_lots.tell(told, whole);
        } else if is(FramePipelineSettings::MAX_PENDING_TICKS) {
            self.max_pending_ticks.tell(told, optional);
        } else if is(FrameLockstepSettings::SUBSTEPS) {
            self.lockstep_substeps.tell(told, optional);
        } else if is(FrameSimSettings::RATE_HZ) {
            self.rate_hz.tell(told, rate);
        }
    }

    /// The waits kept, followed by what a later lot of service told (`newer`): a value told
    /// replaces the one kept, an end told empties it.
    pub(crate) fn follow(&mut self, newer: &Self) {
        self.catchup_span_ms.follow(newer.catchup_span_ms);
        self.max_ticks_per_job.follow(newer.max_ticks_per_job);
        self.max_backlog_ticks.follow(newer.max_backlog_ticks);
        self.backlog_lots.follow(newer.backlog_lots);
        self.max_pending_ticks.follow(newer.max_pending_ticks);
        self.lockstep_substeps.follow(newer.lockstep_substeps);
        self.rate_hz.follow(newer.rate_hz);
    }

    /// `clock` with the values that wait in place of its own.
    pub(crate) fn over(&self, mut clock: TrackClockSettings) -> TrackClockSettings {
        put(&mut clock.catchup_span_ms, self.catchup_span_ms.value());
        put(&mut clock.max_ticks_per_job, self.max_ticks_per_job.value());
        put(&mut clock.max_backlog_ticks, self.max_backlog_ticks.value());
        put(&mut clock.backlog_lots, self.backlog_lots.value());
        put(&mut clock.max_pending_ticks, self.max_pending_ticks.value());
        put(&mut clock.lockstep_substeps, self.lockstep_substeps.value());
        put(&mut clock.rate_hz, self.rate_hz.value().map(Some));
        clock
    }

    /// Whether a value waits for the reload of the ring (`FRAME_SLOTS`).
    pub(crate) fn slots(&self) -> bool {
        self.catchup_span_ms.value().is_some()
            || self.max_ticks_per_job.value().is_some()
            || self.max_backlog_ticks.value().is_some()
            || self.backlog_lots.value().is_some()
            || self.max_pending_ticks.value().is_some()
    }

    /// Whether a value waits for the reload of the clock (`TRACK_CLOCK`).
    pub(crate) fn clock(&self) -> bool {
        self.lockstep_substeps.value().is_some() || self.rate_hz.value().is_some()
    }

    /// Whether a new rate waits.
    #[cfg(feature = "paired-tracks")]
    pub(crate) fn rate(&self) -> bool {
        self.rate_hz.value().is_some()
    }

    /// Whether `told`, what a lot of service told, gives a setting of `target`, the ring
    /// (`FRAME_SLOTS`) or the clock (`TRACK_CLOCK`), a value other than the one kept here: a
    /// value told again unchanged, or a wait that only ended, gives none.
    pub(crate) fn told_anew(&self, told: &Self, target: ReloadTarget) -> bool {
        if target == FRAME_SLOTS {
            told.catchup_span_ms.replaces(self.catchup_span_ms)
                || told.max_ticks_per_job.replaces(self.max_ticks_per_job)
                || told.max_backlog_ticks.replaces(self.max_backlog_ticks)
                || told.backlog_lots.replaces(self.backlog_lots)
                || told.max_pending_ticks.replaces(self.max_pending_ticks)
        } else {
            target == TRACK_CLOCK
                && (told.lockstep_substeps.replaces(self.lockstep_substeps)
                    || told.rate_hz.replaces(self.rate_hz))
        }
    }

    /// The values of `target`, the ring (`FRAME_SLOTS`) or the clock (`TRACK_CLOCK`), said
    /// reloaded: none waits for it any more.
    pub(crate) fn clear(&mut self, target: ReloadTarget) {
        if target == FRAME_SLOTS {
            *self = Self {
                lockstep_substeps: self.lockstep_substeps,
                rate_hz: self.rate_hz,
                ..Self::default()
            };
        } else if target == TRACK_CLOCK {
            self.lockstep_substeps = Waiting::Nothing;
            self.rate_hz = Waiting::Nothing;
        }
    }
}

/// Whether the version `world` last applied changed a field of one of the five sets: what its
/// copies mark changed by that version alone. A borrow of the copies per set, only after a
/// version was applied.
pub(crate) fn clock_moved(world: &World) -> bool {
    CLOCK_SETS.iter().any(|set| {
        let mut moved = false;
        let _ = world.with_settings(set, &mut |_, changed| moved = !changed.is_clear());
        moved
    })
}

/// `field` takes `read`, when there is one.
#[inline]
fn put<T>(field: &mut T, read: Option<T>) {
    if let Some(read) = read {
        *field = read;
    }
}

/// A whole number of 32 bits, as a setting holds it.
pub(crate) fn whole(value: &SettingValue) -> Option<u32> {
    value
        .as_unsigned()
        .and_then(|value| u32::try_from(value).ok())
}

/// A rate, as `frame.sim.rate_hz` holds it.
fn rate(value: &SettingValue) -> Option<Rate> {
    <Rate as SettingType>::from_value(value).ok()
}

/// An optional whole number: empty is the rule `auto`.
fn optional(value: &SettingValue) -> Option<Option<u32>> {
    match value {
        SettingValue::Empty => Some(None),
        other => whole(other).map(Some),
    }
}

/// The eleven settings of the clock in the copies of `world`, the value of `base` where it holds
/// no copy, or a value no setting of the build gives. Off the steady state: one read of the
/// copies per set.
pub(crate) fn read_clock(world: &World, base: TrackClockSettings) -> TrackClockSettings {
    let mut read = base;
    let value = |copy: &dyn SettingSetValue, setting: SettingRef| copy.read(setting.field);
    let time_scale = read_copy(world, FrameTimeSettings::DECL, |copy| {
        value(copy, FrameTimeSettings::TIME_SCALE)
            .as_float()
            .and_then(SimSpeed::new)
    });
    put(&mut read.time_scale, time_scale);
    let sim = read_copy(world, FrameSimSettings::DECL, |copy| {
        Some((
            whole(&value(copy, FrameSimSettings::CATCHUP_SPAN_MS)),
            optional(&value(copy, FrameSimSettings::MAX_TICKS_PER_JOB)),
            optional(&value(copy, FrameSimSettings::MAX_BACKLOG_TICKS)),
            whole(&value(copy, FrameSimSettings::BACKLOG_LOTS)),
            rate(&value(copy, FrameSimSettings::RATE_HZ)),
            <StepMode as SettingType>::from_value(&value(copy, FrameSimSettings::STEP_MODE)).ok(),
        ))
    });
    if let Some((span, per_job, backlog, lots, rate_hz, step_mode)) = sim {
        put(&mut read.catchup_span_ms, span);
        put(&mut read.max_ticks_per_job, per_job);
        put(&mut read.max_backlog_ticks, backlog);
        put(&mut read.backlog_lots, lots);
        put(&mut read.rate_hz, rate_hz.map(Some));
        put(&mut read.step_mode, step_mode.map(Some));
    }
    let pending = read_copy(world, FramePipelineSettings::DECL, |copy| {
        optional(&value(copy, FramePipelineSettings::MAX_PENDING_TICKS))
    });
    put(&mut read.max_pending_ticks, pending);
    let variable = read_copy(world, FrameVariableStepSettings::DECL, |copy| {
        Some((
            whole(&value(copy, FrameVariableStepSettings::MIN_STEP_FRACTION))
                .and_then(NonZeroU32::new),
            optional(&value(copy, FrameVariableStepSettings::MAX_STEP_TICKS)),
        ))
    });
    if let Some((fraction, ticks)) = variable {
        put(&mut read.min_step_fraction, fraction);
        put(&mut read.max_step_ticks, ticks);
    }
    let substeps = read_copy(world, FrameLockstepSettings::DECL, |copy| {
        optional(&value(copy, FrameLockstepSettings::SUBSTEPS))
    });
    put(&mut read.lockstep_substeps, substeps);
    read
}

#[cfg(test)]
mod tests {
    use t3dd_settings::{SettingRef, SettingValue};

    use super::{ClockWaits, FRAME_SLOTS, TRACK_CLOCK};
    use crate::settings::{FrameLockstepSettings, FrameSimSettings};

    /// What a lot of service tells of the settings of a clock: a value that waits for each
    /// setting given one, the end of its wait for each given none.
    fn told(values: &[(SettingRef, Option<u64>)]) -> ClockWaits {
        let mut waits = ClockWaits::default();
        for &(setting, value) in values {
            let value = value.map(SettingValue::Unsigned);
            waits.tell((setting.set, setting.field), value.as_ref());
        }
        waits
    }

    #[test]
    fn only_a_new_value_takes_back_what_was_said_reloaded() {
        let lots = FrameSimSettings::BACKLOG_LOTS;
        let span = FrameSimSettings::CATCHUP_SPAN_MS;
        // Kept when the ring was said reloaded: 4 lots and a span of 200 ms waited for it.
        let kept = told(&[(lots, Some(4)), (span, Some(200))]);
        // 4 told again unchanged, the wait of the span ended: no new value.
        let again = told(&[(lots, Some(4)), (span, None)]);
        assert!(!kept.told_anew(&again, FRAME_SLOTS));
        // 6: a new value for the ring, none for the clock.
        let six = told(&[(lots, Some(6))]);
        assert!(kept.told_anew(&six, FRAME_SLOTS));
        assert!(!kept.told_anew(&six, TRACK_CLOCK));
        // Steps per image: a new value for the clock alone.
        let substeps = told(&[(FrameLockstepSettings::SUBSTEPS, Some(3))]);
        assert!(kept.told_anew(&substeps, TRACK_CLOCK));
        assert!(!kept.told_anew(&substeps, FRAME_SLOTS));
        // A value where none was kept is new.
        assert!(ClockWaits::default().told_anew(&again, FRAME_SLOTS));
    }
}
