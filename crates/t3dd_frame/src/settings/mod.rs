//! The settings of the frame loop, each declared once with its default, its bounds, its
//! sources and when it takes effect (`docs/specs/P1-coeur-du-moteur/002-boucle-d-image/009-surface-de-commande.md` §9; `docs/specs/P1-coeur-du-moteur/001-socle-du-moteur-et-reglages/163-reglages-sommaire-et-validation.md` §3.3).
//!
//! A name of setting is the domain of its set followed by the name of its field, so the
//! settings are declared in one set per domain (`frame`, `frame.sim`, `frame.wait`…);
//! `FrameConductorSettings` holds those the conductor reads. Each part of the loop declares, in
//! its own file, the settings its code reads: the conductor's here, the service point's, the
//! publication's, the sleep's, and the commands' and the history's, which also inscribes the
//! sets.

mod conductor;
mod consumers;
mod history;
mod idle;
#[cfg(feature = "paired-tracks")]
mod pairing;
mod publish;
#[cfg(feature = "rollback")]
mod rewind;
mod service;

pub use conductor::{
    FrameClockSourceSettings, FrameConductorSettings, FrameLockstepSettings, FrameMailboxSettings,
    FrameOutputSettings, FramePacingSettings, FramePipelineSettings, FrameSimSettings,
    FrameTimeSettings, FrameTracksSettings, FrameVariableStepSettings, FrameWaitSettings,
    OutputBoardSettings, SIM_RATE_SETTING, rate_within_bounds,
};
pub use consumers::{CONSUMER_CHANNELS_MOST, FrameChannelSettings, FrameConsumerSettings};
pub use history::{
    FAMILY_KEYS, FINGERPRINT_EVERY_MOST, FrameCommandSettings, FrameFingerprintSettings,
    FrameHistorySettings, FrameInterpolationBlendSettings, FrameRunSettings,
    FrameWaitHelperSettings, IMAGE_RATE_MOST_HZ, RUN_STOP_MOST, SETS_TO_RUN, SETTING_SETS,
    STEP_MAX_HIGHEST, declare_sets_to_run, declare_sets_to_show,
};
pub use idle::FrameIdleSettings;
#[cfg(feature = "paired-tracks")]
pub use pairing::FramePairingSettings;
pub use publish::{
    COPY_SATURATION_FACT, FrameCadenceSettings, FrameInterpolationSettings,
    FrameOutputRateSettings, FramePublishProbeSettings, FramePublishSettings, OUTPUT_RATE_LOWEST,
    PUBLISH_SETS, PUBLISH_THREADS_MOST, publish_threads,
};
#[cfg(feature = "rollback")]
pub use rewind::{
    FrameEffectsSettings, FrameResimSettings, FrameRewindSettings, FrameRollbackSettings,
};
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

/// `frame.pipeline.trim_keep_permille` read in the copies of `world`, its declared default
/// where the world holds no copy: the share of their need the trim of the lot of service leaves
/// the lanes and the writers of the channels
/// (`docs/specs/P1-coeur-du-moteur/002-boucle-d-image/002-architecture-conducteur-et-lots.md`
/// A57.10).
pub(crate) fn trim_keep_permille(world: &World) -> u32 {
    read_copy(world, FramePipelineSettings::DECL, |copy| {
        copy.read(FramePipelineSettings::TRIM_KEEP_PERMILLE.field)
            .as_unsigned()
    })
    .and_then(|keep| u32::try_from(keep).ok())
    .unwrap_or(FramePipelineSettings::default().trim_keep_permille)
}
