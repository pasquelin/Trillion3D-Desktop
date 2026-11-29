//! The settings of the frame loop, each declared once with its default, its bounds, its
//! sources and when it takes effect (`docs/design/frame.md` §9; `reglages.md` §3.3).
//!
//! A name of setting is the domain of its set followed by the name of its field, so the
//! settings are declared in one set per domain (`frame`, `frame.sim`, `frame.wait`…);
//! `FrameConductorSettings` holds those the conductor reads. Each lot declares, in its own
//! file, the settings its code reads (`reglages.md` amendment 19 point 13): the conductor's
//! here (`levee-frame`), the service point's (frame-L3), the publication's (frame-L4), the
//! sleep's (frame-L5), and the commands' and the history's (frame-L6), which also inscribes
//! the sets.

mod conductor;
mod history;
mod idle;
mod publish;
mod service;

pub use conductor::{
    FrameClockSourceSettings, FrameConductorSettings, FrameLockstepSettings, FrameMailboxSettings,
    FrameOutputSettings, FramePacingSettings, FramePipelineSettings, FrameSimSettings,
    FrameTimeSettings, FrameTracksSettings, FrameVariableStepSettings, FrameWaitSettings,
};
pub use idle::FrameIdleSettings;
pub use service::{
    FrameFamilyBudgets, FrameFamilySettings, FrameReloadSettings, FrameServiceSettings,
};

use t3dd_ecs::World;
use t3dd_settings::{SettingSetDecl, SettingSetValue};

/// What `read` gives of the copy of `set` in `world`; `None` where the world holds no copy of
/// it, or `read` finds nothing it takes. One borrow of the copy, nothing allocated: the one
/// way the loop reads a setting in the copies of a world.
pub(crate) fn read_copy<T>(
    world: &World,
    set: &'static SettingSetDecl,
    read: impl Fn(&dyn SettingSetValue) -> Option<T>,
) -> Option<T> {
    let mut value = None;
    let _ = world.with_settings(set, &mut |copy, _| value = read(copy));
    value
}
