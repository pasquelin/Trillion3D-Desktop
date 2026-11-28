//! The settings of the clock a track reads in its own copies (`docs/design/frame.md`
//! amendment 12 point 64): the nine settings `frame.*` of scope `track`, in five sets. Node 1
//! reads them only at a boundary whose step 1c applied a version that changed one of the five
//! sets; node S2 reads them for a track being born. Where the world holds no copy, the value
//! every track reads stays.

use core::num::NonZeroU32;

use t3dd_ecs::World;
use t3dd_settings::{FieldIndex, ReloadTarget, SettingRef, SettingSetDecl, SettingValue};

use crate::clock::SimSpeed;
use crate::conductor::TrackClockSettings;
use crate::settings::{
    FrameLockstepSettings, FramePipelineSettings, FrameSimSettings, FrameTimeSettings,
    FrameVariableStepSettings,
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

/// Fixed (name): the resource whose reload takes the bounds of catching up and the ring of a
/// track (five settings of `frame.sim.*` and `frame.pipeline.*`), as their declarations name it.
pub(crate) const FRAME_SLOTS: ReloadTarget = ReloadTarget::Resource("frame_slots");

/// Fixed (name): the resource whose reload takes the steps per image of a track in lockstep
/// (`frame.lockstep.substeps`), with a new anchor of its clock, as its declaration names it.
pub(crate) const TRACK_CLOCK: ReloadTarget = ReloadTarget::Resource("track_clock");

/// The values of the six settings of the clock of a track that wait for the reload of their
/// resource (amendment 13 point 98 (b)): read at node S2 of the main track
/// (`SettingsService::pending_reloads`), kept by the conductor over what node 1 reads in the
/// copies until the reload of the track takes them, then said reloaded. Empty, it changes
/// nothing.
#[derive(Clone, Copy, PartialEq, Eq, Debug, Default)]
pub(crate) struct ClockWaits {
    catchup_span_ms: Option<u32>,
    max_ticks_per_job: Option<Option<u32>>,
    max_backlog_ticks: Option<Option<u32>>,
    backlog_lots: Option<u32>,
    max_pending_ticks: Option<Option<u32>>,
    lockstep_substeps: Option<Option<u32>>,
}

impl ClockWaits {
    /// Takes `value` for the setting at `location` (its set and its field), when it is one of
    /// the six and the value is one the setting holds.
    pub(crate) fn take(
        &mut self,
        location: (&'static SettingSetDecl, FieldIndex),
        value: &SettingValue,
    ) {
        let is = |setting: SettingRef| {
            core::ptr::eq(setting.set, location.0) && setting.field == location.1
        };
        if is(FrameSimSettings::CATCHUP_SPAN_MS) {
            self.catchup_span_ms = whole(value).or(self.catchup_span_ms);
        } else if is(FrameSimSettings::MAX_TICKS_PER_JOB) {
            self.max_ticks_per_job = optional(value).or(self.max_ticks_per_job);
        } else if is(FrameSimSettings::MAX_BACKLOG_TICKS) {
            self.max_backlog_ticks = optional(value).or(self.max_backlog_ticks);
        } else if is(FrameSimSettings::BACKLOG_LOTS) {
            self.backlog_lots = whole(value).or(self.backlog_lots);
        } else if is(FramePipelineSettings::MAX_PENDING_TICKS) {
            self.max_pending_ticks = optional(value).or(self.max_pending_ticks);
        } else if is(FrameLockstepSettings::SUBSTEPS) {
            self.lockstep_substeps = optional(value).or(self.lockstep_substeps);
        }
    }

    /// The values of `newer` where it holds one, these elsewhere.
    pub(crate) fn merge(&mut self, newer: &Self) {
        self.catchup_span_ms = newer.catchup_span_ms.or(self.catchup_span_ms);
        self.max_ticks_per_job = newer.max_ticks_per_job.or(self.max_ticks_per_job);
        self.max_backlog_ticks = newer.max_backlog_ticks.or(self.max_backlog_ticks);
        self.backlog_lots = newer.backlog_lots.or(self.backlog_lots);
        self.max_pending_ticks = newer.max_pending_ticks.or(self.max_pending_ticks);
        self.lockstep_substeps = newer.lockstep_substeps.or(self.lockstep_substeps);
    }

    /// `clock` with the values that wait in place of its own.
    pub(crate) fn over(&self, mut clock: TrackClockSettings) -> TrackClockSettings {
        if let Some(span) = self.catchup_span_ms {
            clock.catchup_span_ms = span;
        }
        if let Some(job) = self.max_ticks_per_job {
            clock.max_ticks_per_job = job;
        }
        if let Some(backlog) = self.max_backlog_ticks {
            clock.max_backlog_ticks = backlog;
        }
        if let Some(lots) = self.backlog_lots {
            clock.backlog_lots = lots;
        }
        if let Some(pending) = self.max_pending_ticks {
            clock.max_pending_ticks = pending;
        }
        if let Some(substeps) = self.lockstep_substeps {
            clock.lockstep_substeps = substeps;
        }
        clock
    }

    /// Whether a value waits for the reload of the ring (`FRAME_SLOTS`).
    pub(crate) fn slots(&self) -> bool {
        self.catchup_span_ms.is_some()
            || self.max_ticks_per_job.is_some()
            || self.max_backlog_ticks.is_some()
            || self.backlog_lots.is_some()
            || self.max_pending_ticks.is_some()
    }

    /// Whether a value waits for the reload of the clock (`TRACK_CLOCK`).
    pub(crate) fn clock(&self) -> bool {
        self.lockstep_substeps.is_some()
    }

    /// The values of the ring said reloaded: none waits for it any more.
    pub(crate) fn clear_slots(&mut self) {
        *self = Self {
            lockstep_substeps: self.lockstep_substeps,
            ..Self::default()
        };
    }

    /// The value of the clock said reloaded.
    pub(crate) fn clear_clock(&mut self) {
        self.lockstep_substeps = None;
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

/// The value of `setting` in the copies of `world`, when it holds one.
fn value_of(world: &World, setting: SettingRef) -> Option<SettingValue> {
    let mut value = None;
    let _ = world.with_settings(setting.set, &mut |copy, _| {
        value = Some(copy.read(setting.field));
    });
    value
}

/// A whole number of 32 bits, as a setting holds it.
fn whole(value: &SettingValue) -> Option<u32> {
    value
        .as_unsigned()
        .and_then(|value| u32::try_from(value).ok())
}

/// An optional whole number: empty is the rule `auto`.
fn optional(value: &SettingValue) -> Option<Option<u32>> {
    match value {
        SettingValue::Empty => Some(None),
        other => whole(other).map(Some),
    }
}

/// The nine settings of the clock in the copies of `world`, the value of `base` where it holds
/// no copy, or a value no setting of the build gives. Off the steady state: a read per setting.
pub(crate) fn read_clock(world: &World, base: TrackClockSettings) -> TrackClockSettings {
    let mut read = base;
    let take = |setting: SettingRef| value_of(world, setting);
    if let Some(speed) = take(FrameTimeSettings::TIME_SCALE)
        .and_then(|value| value.as_float())
        .and_then(SimSpeed::new)
    {
        read.time_scale = speed;
    }
    if let Some(span) = take(FrameSimSettings::CATCHUP_SPAN_MS)
        .as_ref()
        .and_then(whole)
    {
        read.catchup_span_ms = span;
    }
    if let Some(job) = take(FrameSimSettings::MAX_TICKS_PER_JOB)
        .as_ref()
        .and_then(optional)
    {
        read.max_ticks_per_job = job;
    }
    if let Some(backlog) = take(FrameSimSettings::MAX_BACKLOG_TICKS)
        .as_ref()
        .and_then(optional)
    {
        read.max_backlog_ticks = backlog;
    }
    if let Some(lots) = take(FrameSimSettings::BACKLOG_LOTS)
        .as_ref()
        .and_then(whole)
    {
        read.backlog_lots = lots;
    }
    if let Some(pending) = take(FramePipelineSettings::MAX_PENDING_TICKS)
        .as_ref()
        .and_then(optional)
    {
        read.max_pending_ticks = pending;
    }
    if let Some(fraction) = take(FrameVariableStepSettings::MIN_STEP_FRACTION)
        .as_ref()
        .and_then(whole)
        .and_then(NonZeroU32::new)
    {
        read.min_step_fraction = fraction;
    }
    if let Some(most) = take(FrameVariableStepSettings::MAX_STEP_TICKS)
        .as_ref()
        .and_then(optional)
    {
        read.max_step_ticks = most;
    }
    if let Some(substeps) = take(FrameLockstepSettings::SUBSTEPS)
        .as_ref()
        .and_then(optional)
    {
        read.lockstep_substeps = substeps;
    }
    read
}
