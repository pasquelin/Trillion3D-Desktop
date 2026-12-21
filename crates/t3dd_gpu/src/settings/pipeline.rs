//! The settings of the pipelines (`gpu.pipeline.*`) and of the cache the driver produces on the
//! machine of the player (`gpu.pipeline_cache.*`), `docs/specs/P2-fenetre-carte-graphique-et-affichage/010-carte-graphique/009-gpu-lectures-gpu-vers-processeur-ex.md` §3.14 and §9; and what a
//! device reads of them at its opening (`PipelineOptions`). Each default and each bound is written
//! once, here.

use core::num::{NonZeroU32, NonZeroUsize};
use std::path::PathBuf;

use t3dd_reflect::{Reflect, value_as};
use t3dd_settings::{CombinationError, SettingSetValue, Settings};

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
/// Setting bound (gpu.pipeline.ends_per_watcher): `reasoning:` a mebi-end, some 16 MiB at most per
/// watcher (a place of the queue holds a handle and the word of its sequence).
pub(crate) const ENDS_PER_WATCHER_HIGHEST: u32 = 1 << 20;
/// Setting bound (gpu.pipeline_cache.keep_identities): `standard:` the design's own range.
pub(crate) const KEEP_IDENTITIES_LOWEST: u32 = 1;
/// Setting bound (gpu.pipeline_cache.keep_identities): `standard:` the design's own range.
pub(crate) const KEEP_IDENTITIES_HIGHEST: u32 = 64;
/// Setting bound (gpu.pipeline_cache.max_bytes): `standard:` 1 MiB, the design's lowest bound.
pub(crate) const CACHE_BYTES_LOWEST: u64 = 1 << 20;
/// Setting bound (gpu.pipeline_cache.max_bytes): `standard:` 16 GiB, the design's highest bound.
pub(crate) const CACHE_BYTES_HIGHEST: u64 = 16 << 30;
/// Setting bound (gpu.pipeline_cache.orphan_age_s): `reasoning:` ten minutes, past a slow writing
/// of a cache of several GiB in progress.
pub(crate) const ORPHAN_AGE_S_LOWEST: u32 = 600;
/// Setting bound (gpu.pipeline_cache.orphan_age_s): `reasoning:` a week, past which a temporary is
/// an orphan whatever the machine.
pub(crate) const ORPHAN_AGE_S_HIGHEST: u32 = 604_800;
/// Setting default (gpu.pipeline_cache.max_bytes): `reasoning:` a cache grows only by what a
/// loading adds: a cache written is at most twice the size of the last one written, within the
/// bounds.
pub const CACHE_BYTES_GROWTH: u64 = 2;
/// Setting default (gpu.pipeline_cache.first_bytes): `reasoning:` 64 MiB, the pipelines of a full
/// game on one card and driver hold some tens of MiB of binaries in the caches of the drivers.
pub const FIRST_BYTES_DEFAULT: u64 = 64 << 20;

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
#[settings(domain = "gpu.pipeline_cache", group = none, check = cache_folder_valid)]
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

    /// The largest cache written or read. Empty: a cache written is at most twice the size of the
    /// last one written, at least `gpu.pipeline_cache.first_bytes` (the first cache); a cache read
    /// at most the highest bound, its size the one its file holds.
    #[reflect(range(CACHE_BYTES_LOWEST..=CACHE_BYTES_HIGHEST), unit = "bytes")]
    #[setting(default = None, machine = none,
              origin = "reasoning: a cache grows only by what a loading adds; empty is the rule on the last cache written",
              sources = "project, platform, user, session", writer = player)]
    pub max_bytes: Option<u64>,

    /// The largest first cache written, where none was written yet, and the least the rule of
    /// `gpu.pipeline_cache.max_bytes` gives.
    #[reflect(range(CACHE_BYTES_LOWEST..=CACHE_BYTES_HIGHEST), unit = "bytes")]
    #[setting(default = FIRST_BYTES_DEFAULT, machine = none,
              origin = "reasoning: room for the first cache of a full game, which the rule of max_bytes then lets grow twice per writing",
              sources = "project, platform, user, session", writer = player)]
    pub first_bytes: u64,

    /// The age past which a temporary file of a writing of the cache that never ended (a process
    /// stopped in the middle) is removed by the next writing; a younger one may be another
    /// process's writing in progress, and is left.
    #[reflect(range(ORPHAN_AGE_S_LOWEST..=ORPHAN_AGE_S_HIGHEST), unit = "s")]
    #[setting(default = 3_600, machine = none,
              origin = "reasoning: an hour, far past the longest writing of a cache (a few seconds for gigabytes), so that a writing in progress of another process is never taken for an orphan",
              sources = "project, platform, user, session", writer = player)]
    pub orphan_age_s: u32,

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

/// Fixed (format): the folder of the rule of `gpu.pipeline_cache.folder`, under the folder of the
/// engine in the folder of cache of the person, before the name of the program.
const CACHE_FOLDER_RULE: &str = "pipelines";

/// Fixed (format): the setting the check of the folder names.
const CACHE_FOLDER_IN_CAUSE: &[&str] = &[GpuPipelineCacheSettings::FOLDER_NAME];

/// The check of `gpu.pipeline_cache.folder`: a path under the folder of cache of the person,
/// never out of it: neither absolute (nor with a root or a prefix of a drive) nor climbing (`..`).
fn cache_folder_valid(set: &dyn SettingSetValue) -> Result<(), CombinationError> {
    let Some(cache) = value_as::<GpuPipelineCacheSettings>(set) else {
        return Ok(());
    };
    if folder_stays_under(&cache.folder) {
        Ok(())
    } else {
        Err(CombinationError {
            settings: CACHE_FOLDER_IN_CAUSE,
            reason: "the folder of the cache of pipelines lies under the folder of cache of the person: a relative path without `..`",
        })
    }
}

/// Whether `folder` stays under the folder it is joined to: only plain names and `.`.
fn folder_stays_under(folder: &str) -> bool {
    std::path::Path::new(folder).components().all(|part| {
        matches!(
            part,
            std::path::Component::Normal(_) | std::path::Component::CurDir
        )
    })
}

impl GpuPipelineCacheSettings {
    /// The value set of `gpu.pipeline_cache.max_bytes`, checked; `None` when it is empty.
    ///
    /// # Errors
    ///
    /// `gpu.setting_out_of_range` for a value set outside its range.
    pub fn set_max_bytes(&self) -> Result<Option<u64>, GpuError> {
        self.max_bytes
            .map(|bytes| within(Self::MAX_BYTES, Self::MAX_BYTES_RANGE, bytes))
            .transpose()
    }

    /// The ceiling of a cache **read**: the value set, checked; empty, the highest bound. The
    /// size read is the one its file holds past its header, checked before any buffer is asked (a
    /// header that announces more than its file is refused), and its content is guarded by its
    /// BLAKE3 hash (`docs/specs/P2-fenetre-carte-graphique-et-affichage/010-carte-graphique/001-gpu-sommaire-et-validation.md` line 5 (e)).
    ///
    /// # Errors
    ///
    /// `gpu.setting_out_of_range` for a value set outside its range.
    pub fn read_limit(&self) -> Result<u64, GpuError> {
        Ok(self.set_max_bytes()?.unwrap_or(CACHE_BYTES_HIGHEST))
    }

    /// The largest cache **written** when the last one written held `last` bytes and the last
    /// writing refused `refused` bytes: the value set, checked; empty, the rule the design
    /// promises, twice the larger of the two, at least `gpu.pipeline_cache.first_bytes`, within
    /// the bounds (`docs/specs/P2-fenetre-carte-graphique-et-affichage/010-carte-graphique/001-gpu-sommaire-et-validation.md` line 5 (e)): a cache at most doubles at each attempt, never
    /// stuck and never swollen at once.
    ///
    /// # Errors
    ///
    /// `gpu.setting_out_of_range` for a value set outside its range.
    pub fn write_limit(&self, last: u64, refused: u64) -> Result<u64, GpuError> {
        let first = self.first_bytes()?;
        Ok(self.set_max_bytes()?.unwrap_or_else(|| {
            last.max(refused)
                .saturating_mul(CACHE_BYTES_GROWTH)
                .max(first)
                .clamp(CACHE_BYTES_LOWEST, CACHE_BYTES_HIGHEST)
        }))
    }

    /// The size of the first cache written, checked.
    ///
    /// # Errors
    ///
    /// `gpu.setting_out_of_range` outside its range.
    pub fn first_bytes(&self) -> Result<u64, GpuError> {
        within(Self::FIRST_BYTES, Self::FIRST_BYTES_RANGE, self.first_bytes)
    }

    /// The age past which a temporary file of a writing is an orphan, checked.
    ///
    /// # Errors
    ///
    /// `gpu.setting_out_of_range` outside its range.
    pub fn orphan_age(&self) -> Result<core::time::Duration, GpuError> {
        let seconds = within(
            Self::ORPHAN_AGE_S,
            Self::ORPHAN_AGE_S_RANGE,
            self.orphan_age_s,
        )?;
        Ok(core::time::Duration::from_secs(u64::from(seconds)))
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
            folder.push(t3dd_user_folders::ENGINE_USER_FOLDER);
            folder.push(CACHE_FOLDER_RULE);
            folder.push(program());
        } else if folder_stays_under(&self.folder) {
            folder.push(&self.folder);
        } else {
            // Refused by the check of the set; never a folder out of the person's.
            return None;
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
/// kept, the largest cache and the age of an orphan temporary, read at its next writing. Off the
/// frame, at node S3.
pub(crate) fn carry_pipeline_setting(device: &GpuDevice, values: &dyn SettingSetValue) {
    if let Some(cache) = value_as::<GpuPipelineCacheSettings>(values) {
        device.set_pipeline_cache_settings(cache);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A folder out of the folder of cache of the person is refused by the check of the set, and
    /// never joined.
    #[test]
    fn a_folder_out_of_the_persons_cache_is_refused() {
        let with = |folder: &str| GpuPipelineCacheSettings {
            folder: folder.to_owned(),
            ..GpuPipelineCacheSettings::default()
        };
        for refused in ["/etc", "../elsewhere", "games/../../out"] {
            assert!(cache_folder_valid(&with(refused)).is_err(), "{refused}");
            assert_eq!(
                with(refused).folder_under(Some(PathBuf::from("/cache")), String::new),
                None
            );
        }
        for taken in ["", "games/mine", "./mine"] {
            assert!(cache_folder_valid(&with(taken)).is_ok(), "{taken}");
        }
        assert_eq!(
            with("").folder_under(Some(PathBuf::from("/cache")), || "game".to_owned()),
            Some(PathBuf::from("/cache/t3dd/pipelines/game"))
        );
    }

    /// The rule bounds the writing, twice the last cache written, its floor the first; the reading
    /// is bounded by a ceiling alone.
    #[test]
    fn the_rule_bounds_the_writing() {
        let rule = GpuPipelineCacheSettings::default();
        assert_eq!(rule.read_limit(), Ok(CACHE_BYTES_HIGHEST));
        // The first cache: the floor; then twice the last one written.
        assert_eq!(rule.write_limit(0, 0), Ok(FIRST_BYTES_DEFAULT));
        assert_eq!(
            rule.write_limit(FIRST_BYTES_DEFAULT, 0),
            Ok(2 * FIRST_BYTES_DEFAULT)
        );
        assert_eq!(rule.write_limit(u64::MAX, 0), Ok(CACHE_BYTES_HIGHEST));
        // A size refused raises the next bound: twice the larger, never stuck.
        assert_eq!(rule.write_limit(5 << 20, 150 << 20), Ok(300 << 20));
        let set = GpuPipelineCacheSettings {
            max_bytes: Some(CACHE_BYTES_LOWEST),
            ..GpuPipelineCacheSettings::default()
        };
        assert_eq!(set.write_limit(1 << 30, 1 << 30), Ok(CACHE_BYTES_LOWEST));
        assert_eq!(set.read_limit(), Ok(CACHE_BYTES_LOWEST));
        let outside = GpuPipelineCacheSettings {
            max_bytes: Some(1),
            ..GpuPipelineCacheSettings::default()
        };
        assert!(outside.write_limit(0, 0).is_err() && outside.read_limit().is_err());
    }
}
