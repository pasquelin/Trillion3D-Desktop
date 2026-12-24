//! What the commands `shader_build.*` read of the program that hosts them: its folders, its
//! registry, and the running copy of the settings, followed at each lot that changes them.

use core::num::NonZeroU32;
use std::collections::BTreeMap;
use std::ffi::OsString;
use std::path::{Path, PathBuf};
use std::sync::{Mutex, OnceLock, Weak};
use std::time::Duration;

use t3dd_base::ErrorCode;
use t3dd_base::sync::MutexThroughPoison;
use t3dd_command::{JobId, Registry, ServiceWaker};
use t3dd_reflect::Reflect;
use t3dd_shader_package::format::PackageApi;
use t3dd_shader_package::{PACKAGE_EXTENSION, PackageBytes, read_package};

use crate::BuildError;
use crate::codes::{ALREADY_RUNNING, API_BLOCKED, CACHE_FAILED, NOT_SERVING};
use crate::job_cache::JobCache;
use crate::manifest::{MANIFEST_FILE, Manifest, SHADERS_FOLDER};
use crate::metal_chain::MetalRoute;
use crate::request::{
    BlockedApi, BuildGoal, BuildOptions, BuildProfile, BuildRequest, ManifestFile, ToolPaths,
};
use crate::settings::{BuildSettings, CACHE_BYTES_LEAST, CACHE_BYTES_MOST, CACHED_PACKAGES};
use crate::variants::Budgets;

/// Fixed (structure): the folder of the packages, under the root of the project: with the outputs
/// of Cargo, which no repository keeps.
const PACKAGES_FOLDER: &str = "target/t3dd-shaders";

/// Fixed (structure): the folder of the cache of the jobs, under the cache folder of the person.
const CACHE_FOLDER: &str =
    t3dd_base::joined_text!(t3dd_user_folders::ENGINE_USER_FOLDER, "/shader-jobs");

/// Fixed (structure): the folder of the crates of a workspace, under its root.
const CRATES_FOLDER: &str = "crates";

/// What a program gives the commands, once, before it serves.
pub struct BuildHost {
    /// Its registry, held weakly: a compiler that ends takes the job of the build again.
    pub registry: Weak<Registry>,
    /// The root of the project.
    pub root: PathBuf,
    /// The cache folder of the person (`os.user_cache_dir`).
    pub user_cache: Option<PathBuf>,
    /// The folder of data of the person, where the key of development of the machine is.
    pub user_data: Option<PathBuf>,
    /// The path of the system.
    pub search: Option<OsString>,
    /// The value of the variable `T3DD_SLANGC`.
    pub slangc_variable: Option<OsString>,
    /// The cores allowed (`cpu.allowed_units`).
    pub allowed_units: NonZeroU32,
    /// The settings `shader_build.*`, as the registry gives them.
    pub settings: BuildSettings,
}

/// The build that runs.
#[derive(Clone, Copy, Debug)]
pub(super) struct RunningBuild {
    pub(super) job: JobId,
    pub(super) done: u32,
    pub(super) total: u32,
}

/// The host, and what changes of it.
pub(super) struct Serving {
    pub(super) host: BuildHost,
    settings: Mutex<BuildSettings>,
    running: Mutex<Option<RunningBuild>>,
}

static SERVING: OnceLock<Serving> = OnceLock::new();

impl BuildHost {
    /// Gives this host to the commands of the process. The first one given stays: `false` for
    /// another.
    pub fn serve(self) -> bool {
        let settings = Mutex::new(self.settings.clone());
        SERVING
            .set(Serving {
                host: self,
                settings,
                running: Mutex::new(None),
            })
            .is_ok()
    }

    /// Gives the commands the values a lot changed of one set of
    /// [`SETTING_SETS`](crate::settings::SETTING_SETS).
    pub fn follow(values: &dyn Reflect) {
        if let Some(serving) = SERVING.get() {
            serving.settings.locked().take(values);
        }
    }
}

/// The host of the process.
pub(super) fn serving() -> Result<&'static Serving, BuildError> {
    SERVING.get().ok_or_else(|| {
        BuildError::new(
            NOT_SERVING,
            "this program did not give the build its folders",
        )
    })
}

/// Fixed (structure): the APIs a build of this repository gives.
const APIS: [PackageApi; 3] = [
    PackageApi::Metal,
    PackageApi::Vulkan,
    PackageApi::Direct3d12,
];

/// The file of the package of `api` for `profile`, relative to the root of the project.
pub(super) fn package_file(profile: BuildProfile, api: PackageApi) -> String {
    format!(
        "{PACKAGES_FOLDER}/{}/{}.{PACKAGE_EXTENSION}",
        profile.as_str(),
        api.as_str()
    )
}

impl Serving {
    pub(super) fn settings(&self) -> BuildSettings {
        self.settings.locked().clone()
    }

    /// The folder of the cache of the jobs: the setting, or its rule.
    pub(super) fn cache_dir(&self, settings: &BuildSettings) -> Result<PathBuf, BuildError> {
        if !settings.job_cache.dir.is_empty() {
            return Ok(self.host.root.join(&settings.job_cache.dir));
        }
        self.host
            .user_cache
            .as_ref()
            .map(|cache| cache.join(CACHE_FOLDER))
            .ok_or_else(|| {
                BuildError::new(
                    CACHE_FAILED,
                    "the system gives no cache folder: name one with `shader_build.job_cache.dir`",
                )
            })
    }

    pub(super) fn cache(&self) -> Result<JobCache, BuildError> {
        let settings = self.settings();
        Ok(JobCache::new(self.cache_dir(&settings)?, None))
    }

    /// The most bytes the cache keeps: the setting, or four times the last whole packages.
    pub(super) fn cache_bytes_most(&self) -> u64 {
        self.settings().job_cache.max_bytes.unwrap_or_else(|| {
            let packages: u64 = [BuildProfile::Dev, BuildProfile::Release]
                .into_iter()
                .map(|profile| {
                    APIS.into_iter()
                        .filter_map(|api| {
                            let file = self.host.root.join(package_file(profile, api));
                            file.metadata().ok().map(|metadata| metadata.len())
                        })
                        .sum()
                })
                .max()
                .unwrap_or(0);
            packages
                .saturating_mul(CACHED_PACKAGES)
                .clamp(CACHE_BYTES_LEAST, CACHE_BYTES_MOST)
        })
    }

    /// What a build is done with.
    pub(super) fn options(&self) -> Result<BuildOptions, BuildError> {
        let settings = self.settings();
        let host = &self.host;
        let folder = |path: &str| (!path.is_empty()).then(|| host.root.join(path));
        Ok(BuildOptions {
            cache_dir: self.cache_dir(&settings)?,
            shared_cache_dir: folder(&settings.job_cache.shared_dir),
            language: settings.language,
            budgets: Budgets {
                programs_per_source: settings.budget.programs_per_source,
                pipelines_per_recipe: settings.budget.pipelines_per_recipe,
            },
            optimization: settings.compile.optimization.into(),
            debug_info: settings.compile.debug_info,
            metal_route: MetalRoute::default(),
            max_processes: settings
                .build
                .max_processes
                .and_then(NonZeroU32::new)
                .unwrap_or(host.allowed_units),
            deadline: Duration::from_millis(u64::from(settings.job.deadline_ms)),
            message_characters: settings.job.message_characters,
            tools: ToolPaths {
                slangc: settings.tools.slangc,
                spirv_cross: settings.tools.spirv_cross,
                spirv_val: settings.tools.spirv_val,
                metal: settings.tools.metal,
                slangc_variable: host.slangc_variable.clone(),
                search: host.search.clone(),
            },
            slang_version: settings.build.slang_version,
            root: host.root.clone(),
            user_data: host.user_data.clone(),
            release_seed: folder(&settings.key.release_seed),
        })
    }

    /// The manifests under the root of the project: its own, and those of its crates, in the order
    /// of their paths.
    pub(super) fn manifests(&self) -> Vec<ManifestFile> {
        let root = &self.host.root;
        let mut folders = vec![String::new()];
        if let Ok(entries) = std::fs::read_dir(root.join(CRATES_FOLDER)) {
            folders.extend(entries.flatten().filter_map(|entry| {
                let name = entry.file_name().into_string().ok()?;
                Some(format!("{CRATES_FOLDER}/{name}/"))
            }));
        }
        folders.sort_unstable();
        folders
            .into_iter()
            .map(|folder| format!("{folder}{SHADERS_FOLDER}/{MANIFEST_FILE}"))
            .filter_map(|shown| {
                let path = root.join(&shown);
                path.is_file().then_some(ManifestFile { path, shown })
            })
            .collect()
    }

    /// The manifests, read.
    pub(super) fn read_manifests(&self) -> Result<Vec<Manifest>, BuildError> {
        self.manifests()
            .iter()
            .map(|file| Manifest::read(&file.path, &file.shown))
            .collect()
    }

    /// The APIs whose chain does not run here, those `shader_build.apis` leaves out with them.
    pub(super) fn blocked(options: &BuildOptions) -> Vec<BlockedApi> {
        APIS.into_iter()
            .filter_map(|api| blocked_by(api, options).map(|why| BlockedApi { api, why }))
            .collect()
    }

    /// The APIs of `asked`, or, when none is asked, those of `shader_build.apis` whose programs are
    /// all here; and those of them whose chain does not run here.
    pub(super) fn apis(
        &self,
        asked: &[String],
        options: &BuildOptions,
    ) -> Result<(Vec<PackageApi>, Vec<BlockedApi>), BuildError> {
        let mut open = Vec::new();
        let mut blocked = Vec::new();
        let build = self.settings().build;
        for api in APIS {
            if asked.is_empty() && !build.builds_for(api) {
                continue;
            }
            match blocked_by(api, options) {
                None => open.push(api),
                Some(why) => blocked.push(BlockedApi { api, why }),
            }
        }
        if asked.is_empty() {
            return Ok((open, blocked));
        }
        let mut chosen = Vec::with_capacity(asked.len());
        for word in asked {
            if let Some(api) = open.iter().find(|api| api.as_str() == word) {
                if !chosen.contains(api) {
                    chosen.push(*api);
                }
                continue;
            }
            let held = blocked.iter().find(|held| held.api.as_str() == word);
            let why = held.map_or_else(
                || {
                    let known = APIS.map(PackageApi::as_str).join(", ");
                    format!("`{word}` is not an API: {known}")
                },
                |held| format!("`{word}`: {}", held.why),
            );
            return Err(BuildError::new(API_BLOCKED, why));
        }
        Ok((chosen, blocked))
    }

    /// The build of the whole project.
    pub(super) fn request(
        &self,
        apis: Vec<PackageApi>,
        profile: BuildProfile,
        goal: BuildGoal,
        options: BuildOptions,
    ) -> BuildRequest {
        BuildRequest {
            manifests: self.manifests(),
            apis,
            leaves_apis: false,
            profile,
            first: Vec::new(),
            // Only the report of the packages says what an axis adds.
            last_axes: if goal == BuildGoal::Packages {
                self.last_axes()
            } else {
                BTreeMap::new()
            },
            goal,
            options,
        }
    }

    /// The names of the axes of each recipe of the last package written, whatever its API; none
    /// when there is no package yet.
    pub(super) fn last_axes(&self) -> BTreeMap<String, Vec<String>> {
        [BuildProfile::Dev, BuildProfile::Release]
            .into_iter()
            .flat_map(|profile| APIS.map(|api| package_file(profile, api)))
            .filter_map(|file| {
                let path = self.host.root.join(file);
                let written = path.metadata().ok()?.modified().ok()?;
                Some((written, path))
            })
            .max()
            .and_then(|(_, path)| axes_in(&path))
            .unwrap_or_default()
    }

    /// Takes the one place of a build for `job`.
    pub(super) fn begin(&self, job: JobId) -> Result<(), BuildError> {
        let mut running = self.running.locked();
        if running.is_some() {
            return Err(BuildError::new(
                ALREADY_RUNNING,
                "a build runs already: wait for its end, or stop it with `shader_build.cancel`",
            ));
        }
        *running = Some(RunningBuild {
            job,
            done: 0,
            total: 0,
        });
        Ok(())
    }

    pub(super) fn running(&self) -> Option<RunningBuild> {
        *self.running.locked()
    }

    pub(super) fn progressed(&self, (done, total): (u32, u32)) {
        if let Some(running) = self.running.locked().as_mut() {
            (running.done, running.total) = (done, total);
        }
    }

    /// Gives the place of the build back.
    pub(super) fn end(&self) {
        *self.running.locked() = None;
    }
}

/// Why the chain of `api` does not run here, `None` when it does.
fn blocked_by(api: PackageApi, options: &BuildOptions) -> Option<String> {
    let request = BuildRequest {
        manifests: Vec::new(),
        apis: vec![api],
        leaves_apis: false,
        profile: BuildProfile::Dev,
        first: Vec::new(),
        last_axes: BTreeMap::new(),
        goal: BuildGoal::Check,
        options: options.clone(),
    };
    crate::job::check_apis(&request)
        .and_then(|()| {
            crate::job::tools_of(&request)
                .into_iter()
                .try_for_each(|tool| tool.find(&options.root, &options.tools).map(drop))
        })
        .err()
        .map(|error| error.to_string())
}

/// The names of the axes the author declared, by recipe, in the package `path`.
fn axes_in(path: &Path) -> Option<BTreeMap<String, Vec<String>>> {
    let most = path.metadata().ok()?.len();
    let bytes = PackageBytes::read_file(path, most).ok()?;
    let package = read_package(&bytes).ok()?;
    let recipes = package.recipes().iter().map(|recipe| {
        let axes = recipe
            .axes
            .iter()
            .map(|axis| axis.name.as_str().to_owned())
            .filter(|name| name != crate::variants::BRANCHING_AXIS)
            .collect();
        (recipe.name.as_str().to_owned(), axes)
    });
    Some(recipes.collect())
}

/// What a compiler that ends does for the job of a command: it wakes it. A wake that comes while
/// a step runs, or while the job goes to sleep, takes it again: the registry keeps it.
pub(super) struct JobWaker {
    pub(super) registry: Weak<Registry>,
    pub(super) job: JobId,
}

impl ServiceWaker for JobWaker {
    fn wake(&self) {
        if let Some(registry) = self.registry.upgrade() {
            // A job that runs, or that ended meanwhile, is not asleep.
            let _asleep = registry.wake_job(self.job);
        }
    }
}

/// The refusal `error` as a command gives it.
pub(super) fn refusal(error: &BuildError) -> t3dd_command::CommandError {
    refusal_text(error.code(), &error.to_string())
}

/// A refusal of the code `code` that says `why`.
pub(super) fn refusal_text(code: ErrorCode, why: &str) -> t3dd_command::CommandError {
    t3dd_command::CommandError::new(code, t3dd_base::message!("{why}", why = why.to_owned()))
}
