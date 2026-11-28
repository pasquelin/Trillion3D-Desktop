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
pub use publish::{
    COPY_SATURATION_FACT, FrameCadenceSettings, FrameInterpolationSettings,
    FramePublishProbeSettings, FramePublishSettings, PUBLISH_THREADS_MOST, publish_threads,
};
pub use service::{FrameFamilySettings, FrameReloadSettings};
