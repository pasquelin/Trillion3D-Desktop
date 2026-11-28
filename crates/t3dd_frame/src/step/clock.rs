//! The settings of the clock a track reads in its own copies (`docs/design/frame.md`
//! amendment 12 point 64): the nine settings `frame.*` of scope `track`, in five sets. Node 1
//! reads them only at a boundary whose step 1c applied a version that changed one of the five
//! sets; node S2 reads them for a track being born. Where the world holds no copy, the value
//! every track reads stays.

use core::num::NonZeroU32;

use t3dd_ecs::World;
use t3dd_settings::{SettingRef, SettingSetDecl, SettingValue};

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
