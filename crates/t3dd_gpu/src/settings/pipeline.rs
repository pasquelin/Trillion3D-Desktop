//! The settings of the pipelines (`gpu.pipeline.*`) and of the cache the driver produces on the
//! machine of the player (`gpu.pipeline_cache.*`), `docs/design/gpu.md` §3.14 and §9; and what a
//! device reads of them at its opening (`PipelineOptions`). Each default and each bound is written
//! once, here.

use core::num::{NonZeroU32, NonZeroUsize};
use std::path::PathBuf;

use t3dd_reflect::{Reflect, value_as};
use t3dd_settings::{SettingSetValue, Settings};

use crate::device::GpuDevice;
use crate::model::error::GpuError;
use crate::settings::memory::within;

/// Setting bound (gpu.pipeline.creation_works): `reasoning:` one work at least, so that a
/// creation always runs.
pub(crate) const CREATION_WORKS_LOWEST: u32 = 1;
/// Setting bound (gpu.pipeline.creation_works): `reasoning:` the works of the background of a
/// module are bounded by `module.background_per_module` (16 by default): past it, a post is
/// refused; 64 leaves a project that raises that bound room to follow.
pub(crate) const CREATION_WORKS_HIGHEST: u32 = 64;
/// Setting bound (gpu.pipeline.ends_per_watcher): `reasoning:` a few ends between two service
/// points of the watcher.
pub(crate) const ENDS_PER_WATCHER_LOWEST: u32 = 16;
/// Setting bound (gpu.pipeline.ends_per_watcher): `reasoning:` a mebi-end, 4 MiB of handles at
/// most per watcher.
pub(crate) const ENDS_PER_WATCHER_HIGHEST: u32 = 1 << 20;
/// Setting bound (gpu.pipeline_cache.keep_identities): `standard:` the design's own range.
pub(crate) const KEEP_IDENTITIES_LOWEST: u32 = 1;
/// Setting bound (gpu.pipeline_cache.keep_identities): `standard:` the design's own range.
pub(crate) const KEEP_IDENTITIES_HIGHEST: u32 = 64;
/// Setting bound (gpu.pipeline_cache.max_bytes): `standard:` 1 MiB, the design's lowest bound.
pub(crate) const CACHE_BYTES_LOWEST: u64 = 1 << 20;
/// Setting bound (gpu.pipeline_cache.max_bytes): `standard:` 16 GiB, the design's highest bound.
pub(crate) const CACHE_BYTES_HIGHEST: u64 = 16 << 30;
/// Setting default (gpu.pipeline_cache.max_bytes): `reasoning:` a cache grows only by what a
/// loading adds: twice the size of the last cache written, within the bounds.
pub const CACHE_BYTES_GROWTH: u64 = 2;

/// The settings `gpu.pipeline.*`: how the creations of the pipelines run.
#[derive(Clone, Debug, PartialEq, Eq, Settings, Reflect)]
#[reflect(name = "gpu.pipeline_settings", version = 1, default)]
#[settings(domain = "gpu.pipeline", group = none)]
pub struct GpuPipelineSettings {
    /// The works of the background that make the pipelines of a device at once, each taking one
    /// creation after another as indivisible steps, on the workers of service.
    #[reflect(range(CREATION_WORKS_LOWEST..=CREATION_WORKS_HIGHEST), unit = "count(works)")]
    #[setting(default = 8, machine = none,
              origin = "to_measure: bench/pipelines-chargement; half the works a module holds at once by default (module.background_per_module), the workers of service bounding the creations that run",
              sources = "project, platform, user, session", writer = author,
              takes_effect = reload(module, reason = "the device reads it at its opening"))]
    pub creation_works: u32,

    /// The ends of creations a watcher holds between two of its service points; past them, it
    /// reads every state again, and no end is lost.
    #[reflect(range(ENDS_PER_WATCHER_LOWEST..=ENDS_PER_WATCHER_HIGHEST), unit = "count(ends)")]
    #[setting(default = 1_024, machine = none,
              origin = "reasoning: the pipelines of a loading screen end in the thousands; a watcher served at each image takes them in a few service points",
              sources = "project, platform, user, session", writer = author,
              takes_effect = reload(module, reason = "the device reads it at its opening"))]
    pub ends_per_watcher: u32,
}

/// The settings `gpu.pipeline_cache.*`: the cache the driver produces on the machine of the
/// player, read again at the next launch (§3.14).
#[derive(Clone, Debug, PartialEq, Eq, Settings, Reflect)]
#[reflect(name = "gpu.pipeline_cache_settings", version = 1, default)]
#[settings(domain = "gpu.pipeline_cache", group = none)]
pub struct GpuPipelineCacheSettings {
    /// Whether the cache of the driver is read at the opening and written at the end of the
    /// loading and at the close.
    #[setting(default = true, machine = none,
              origin = "reasoning: reading the cache of the driver again spares compiling every pipeline at each launch (§3.14); its limit is declared (DEC-241, question 9)",
              sources = "project, platform, user, session", writer = player,
              takes_effect = reload(module, reason = "the device reads its cache at its opening"))]
    pub enable: bool,

    /// The identities of card and driver whose cache is kept, the most recent first: older files
    /// are removed after each writing.
    #[reflect(range(KEEP_IDENTITIES_LOWEST..=KEEP_IDENTITIES_HIGHEST), unit = "count(identities)")]
    #[setting(default = 4, machine = none,
              origin = "reasoning: a machine of two cards, plus a driver updated whose former cache is not replaced yet, with one of margin",
              sources = "project, platform, user, session", writer = player)]
    pub keep_identities: u32,

    /// The largest cache read or written. Empty: the rule, twice the size of the last cache
    /// written, within the bounds.
    #[reflect(range(CACHE_BYTES_LOWEST..=CACHE_BYTES_HIGHEST), unit = "bytes")]
    #[setting(default = None, machine = none,
              origin = "reasoning: a cache grows only by what a loading adds; empty is the rule on the last cache written",
              sources = "project, platform, user, session", writer = player)]
    pub max_bytes: Option<u64>,

    /// The folder of the cache, under the folder of cache of the person (`os.user_cache_dir`).
    /// Empty: the rule, `t3dd/pipelines/<the name of the program>`, so that two programs never
    /// share a file.
    #[reflect(length(0..=CACHE_FOLDER_MAX_BYTES))]
    #[setting(default = String::new(), machine = none,
              origin = "reasoning: one folder per program, as the caches of the drivers key their files by program",
              sources = "project, platform", writer = author,
              takes_effect = reload(module, reason = "the device names its file at its opening"))]
    pub folder: String,
}

/// Setting bound (gpu.pipeline_cache.folder): `reasoning:` a path under a folder of the person,
/// short enough for every system.
pub(crate) const CACHE_FOLDER_MAX_BYTES: u32 = 240;

/// Fixed (format): the folders of the rule of `gpu.pipeline_cache.folder`, under the folder of
/// cache of the person, before the name of the program.
const CACHE_FOLDER_RULE: [&str; 2] = ["t3dd", "pipelines"];

impl GpuPipelineCacheSettings {
    /// The largest cache read or written when the last one written held `last` bytes: the value
    /// set, checked; empty, the rule.
    ///
    /// # Errors
    ///
    /// `gpu.setting_out_of_range` for a value set outside its range.
    pub fn max_bytes_for(&self, last: u64) -> Result<u64, GpuError> {
        match self.max_bytes {
            Some(bytes) => within(Self::MAX_BYTES, Self::MAX_BYTES_RANGE, bytes),
            None => Ok(last
                .saturating_mul(CACHE_BYTES_GROWTH)
                .clamp(CACHE_BYTES_LOWEST, CACHE_BYTES_HIGHEST)),
        }
    }

    /// The identities kept, checked.
    ///
    /// # Errors
    ///
    /// `gpu.setting_out_of_range` outside its range.
    pub fn keep(&self) -> Result<NonZeroU32, GpuError> {
        let keep = within(
            Self::KEEP_IDENTITIES,
            Self::KEEP_IDENTITIES_RANGE,
            self.keep_identities,
        )?;
        Ok(NonZeroU32::new(keep).unwrap_or(NonZeroU32::MIN))
    }

    /// The folder of the cache under `user_cache`, the folder of cache of the person, for the
    /// program `program` names, asked only when the rule needs it: the setting, else the rule.
    /// `None` without a folder of cache, or when the cache is turned off: nothing is read nor
    /// written.
    pub fn folder_under(
        &self,
        user_cache: Option<PathBuf>,
        program: fn() -> String,
    ) -> Option<PathBuf> {
        if !self.enable {
            return None;
        }
        let mut folder = user_cache?;
        if self.folder.is_empty() {
            folder.extend(CACHE_FOLDER_RULE);
            folder.push(program());
        } else {
            folder.push(&self.folder);
        }
        Some(folder)
    }
}

/// What a device reads of the pipelines at its opening, taken once by the module.
#[derive(Clone, PartialEq, Eq, Debug, Default)]
pub struct PipelineOptions {
    /// `gpu.pipeline.*`.
    pub pipeline: GpuPipelineSettings,
    /// `gpu.pipeline_cache.*`.
    pub cache: GpuPipelineCacheSettings,
    /// The folder of the cache, its rule applied (`GpuPipelineCacheSettings::folder_under`);
    /// `None`: no cache is read nor written.
    pub cache_folder: Option<PathBuf>,
}

impl PipelineOptions {
    /// The works that make the pipelines at once, checked.
    ///
    /// # Errors
    ///
    /// `gpu.setting_out_of_range` outside its range.
    pub fn creation_works(&self) -> Result<NonZeroU32, GpuError> {
        let works = within(
            GpuPipelineSettings::CREATION_WORKS,
            GpuPipelineSettings::CREATION_WORKS_RANGE,
            self.pipeline.creation_works,
        )?;
        Ok(NonZeroU32::new(works).unwrap_or(NonZeroU32::MIN))
    }

    /// The ends a watcher holds, checked.
    ///
    /// # Errors
    ///
    /// `gpu.setting_out_of_range` outside its range.
    pub fn ends_per_watcher(&self) -> Result<NonZeroUsize, GpuError> {
        let ends = within(
            GpuPipelineSettings::ENDS_PER_WATCHER,
            GpuPipelineSettings::ENDS_PER_WATCHER_RANGE,
            self.pipeline.ends_per_watcher,
        )?;
        Ok(
            NonZeroUsize::new(usize::try_from(ends).unwrap_or(usize::MAX))
                .unwrap_or(NonZeroUsize::MIN),
        )
    }
}

/// Carries to the open `device` what `values` changed of `gpu.pipeline_cache.*`: the identities
/// kept and the largest cache, read at its next writing. Off the frame, at node S3.
pub(crate) fn carry_pipeline_setting(device: &GpuDevice, values: &dyn SettingSetValue) {
    if let Some(cache) = value_as::<GpuPipelineCacheSettings>(values) {
        device.set_pipeline_cache_settings(cache);
    }
}
