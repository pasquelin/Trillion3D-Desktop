//! What a build is asked, and what it answers.

use core::fmt;
use core::num::NonZeroU32;
use std::collections::BTreeMap;
use std::ffi::OsString;
use std::path::PathBuf;
use std::time::Duration;

use t3dd_shader_package::format::PackageApi;

use crate::metal_chain::MetalRoute;
use crate::settings::LanguageSettings;
pub use crate::variants::AxisCost;
use crate::variants::Budgets;
use crate::{BuildError, codes};

/// The profile of a build. The key that seals a package follows it, never a path: the key of
/// development of the machine, or the key of delivery.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Default)]
pub enum BuildProfile {
    /// Development.
    #[default]
    Dev,
    /// Delivery.
    Release,
}

impl BuildProfile {
    /// Its word.
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::Dev => "dev",
            Self::Release => "release",
        }
    }

    /// The profile of the word `word`.
    pub fn named(word: &str) -> Option<Self> {
        [Self::Dev, Self::Release]
            .into_iter()
            .find(|profile| profile.as_str() == word)
    }
}

/// What a build makes.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Default)]
pub enum BuildGoal {
    /// The sealed packages.
    #[default]
    Packages,
    /// Nothing but the cache of the jobs: every program is compiled and validated, and the
    /// generated texts are compared with those on the disk.
    Check,
    /// The generated texts alone: the structures are read, no program is compiled.
    Bindings,
    /// The programs of one variant, their bytes given as they are.
    Variant {
        /// The rank of the manifest of its recipe.
        manifest: usize,
        /// The rank of its recipe in that manifest.
        recipe: usize,
        /// Its values, packed.
        values: u64,
    },
}

/// The level of optimization of the programs.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Optimization {
    /// None: the compilation that ends first.
    None,
    /// The smallest program.
    Size,
    /// The fastest program.
    Speed,
}

/// A manifest to build: its file, and what it is said by, relative to the root of the repository or
/// of the project.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ManifestFile {
    /// Its file.
    pub path: PathBuf,
    /// What it is said by.
    pub shown: String,
}

/// The programs the build launches: the values of the settings `shader_build.tools.*`, an empty
/// one looked for in the path of the system.
#[derive(Clone, Debug, PartialEq, Eq, Default)]
pub struct ToolPaths {
    /// `shader_build.tools.slangc`.
    pub slangc: String,
    /// `shader_build.tools.spirv_cross`.
    pub spirv_cross: String,
    /// `shader_build.tools.spirv_val`.
    pub spirv_val: String,
    /// `shader_build.tools.metal`: `xcrun`, which launches the tools of Metal.
    pub metal: String,
    /// The value of the variable `T3DD_SLANGC`.
    pub slangc_variable: Option<OsString>,
    /// The path of the system the empty ones are looked for in.
    pub search: Option<OsString>,
}

/// How a build is done: what the settings `shader_build.*` say.
#[derive(Clone, Debug, PartialEq)]
pub struct BuildOptions {
    /// `shader_build.language.*`.
    pub language: LanguageSettings,
    /// The most programs and pipelines.
    pub budgets: Budgets,
    /// `shader_build.compile.optimization`; `None` follows the profile.
    pub optimization: Option<Optimization>,
    /// `shader_build.compile.debug_info`; `None` follows the profile.
    pub debug_info: Option<bool>,
    /// The way from Slang to a library of Metal.
    pub metal_route: MetalRoute,
    /// `shader_build.job_cache.dir`, resolved.
    pub cache_dir: PathBuf,
    /// `shader_build.job_cache.shared_dir`: read, never written.
    pub shared_cache_dir: Option<PathBuf>,
    /// `shader_build.max_processes`, resolved.
    pub max_processes: NonZeroU32,
    /// `shader_build.job.deadline_ms`.
    pub deadline: Duration,
    /// The programs.
    pub tools: ToolPaths,
    /// `shader_build.slang_version`.
    pub slang_version: String,
    /// The root the relative paths of the settings are read from.
    pub root: PathBuf,
    /// The folder of data of the person, where the key of development of the machine is.
    pub user_data: Option<PathBuf>,
    /// `shader_build.key.release_seed`.
    pub release_seed: Option<PathBuf>,
}

impl BuildOptions {
    /// The level the programs of `profile` are compiled at.
    pub(crate) fn optimization_for(&self, profile: BuildProfile) -> Optimization {
        self.optimization.unwrap_or(match profile {
            BuildProfile::Dev => Optimization::None,
            BuildProfile::Release => Optimization::Speed,
        })
    }

    /// Whether the programs of `profile` carry what a debugger reads.
    pub(crate) fn debug_info_for(&self, profile: BuildProfile) -> bool {
        self.debug_info.unwrap_or(profile == BuildProfile::Dev)
    }
}

/// A build asked.
#[derive(Clone, Debug, PartialEq)]
pub struct BuildRequest {
    /// The manifests, in the order of the packages' recipes.
    pub manifests: Vec<ManifestFile>,
    /// The APIs, one package each.
    pub apis: Vec<PackageApi>,
    /// Whether an API whose compilers do not answer is left out and said blocked, the others built;
    /// `false` refuses the whole build.
    pub leaves_apis: bool,
    /// The profile.
    pub profile: BuildProfile,
    /// The sources whose programs are compiled before the others, said with the folder of their
    /// manifest: what an author works on answers first. A package is always whole.
    pub first: Vec<String>,
    /// The axes of each recipe in the last package, which the report compares: an axis it has not
    /// is said added.
    pub last_axes: BTreeMap<String, Vec<String>>,
    /// What is made.
    pub goal: BuildGoal,
    /// How.
    pub options: BuildOptions,
}

/// Where a build is.
#[derive(Clone, Debug, PartialEq)]
pub enum BuildProgress {
    /// Compilers run, or a wake is due.
    Running {
        /// The jobs ended.
        done: u32,
        /// The jobs known so far.
        total: u32,
    },
    /// Every job ended: what was made, and the jobs that failed. Given once.
    Finished(BuildReport),
    /// The build as a whole is refused or cancelled. Given once.
    Failed(BuildError),
}

/// What a build made.
#[derive(Clone, Debug, PartialEq, Default)]
pub struct BuildReport {
    /// Its sources, in the order of their names.
    pub sources: Vec<SourceReport>,
    /// What each axis of each recipe costs.
    pub axes: Vec<AxisCost>,
    /// The jobs that failed. With one, no package is made.
    pub failures: Vec<JobFailure>,
    /// The APIs left out ([`BuildRequest::leaves_apis`]).
    pub blocked: Vec<BlockedApi>,
    /// The packages, one per API, none when a job failed or when the goal makes none.
    pub packages: Vec<BuiltPackage>,
    /// The generated texts of the manifests that declare a structure or a recipe.
    pub generated: Vec<GeneratedText>,
    /// The artifacts of the one variant asked ([`BuildGoal::Variant`]).
    pub artifacts: Vec<ExportedArtifact>,
}

impl BuildReport {
    /// The jobs stopped at their deadline.
    pub fn timed_out(&self) -> impl Iterator<Item = &JobFailure> {
        self.failures
            .iter()
            .filter(|failure| failure.error.code() == codes::JOB_TIMED_OUT)
    }
}

/// An API whose chain does not run here, and why.
#[derive(Clone, Debug, PartialEq)]
pub struct BlockedApi {
    /// The API.
    pub api: PackageApi,
    /// Why.
    pub why: String,
}

/// What a build did of one source.
#[derive(Clone, Debug, PartialEq, Default)]
pub struct SourceReport {
    /// The source, said with the folder of its manifest.
    pub source: String,
    /// Its programs.
    pub programs: u32,
    /// The pipelines of the recipes that take it.
    pub pipelines: u32,
    /// Its jobs whose result was in the cache.
    pub cache_hits: u32,
    /// Its jobs that launched compilers.
    pub compiled: u32,
    /// The time its compilers took, added up.
    pub duration: Duration,
}

/// A job that failed.
#[derive(Clone, Debug, PartialEq)]
pub struct JobFailure {
    /// The job: its source, its entry point, its values.
    pub job: String,
    /// What it refuses, with the file and the line when the compiler says them.
    pub error: BuildError,
}

impl fmt::Display for JobFailure {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "{}: {}", self.job, self.error)
    }
}

/// A sealed package.
#[derive(Clone, Debug, PartialEq)]
pub struct BuiltPackage {
    /// Its API.
    pub api: PackageApi,
    /// The bytes of its file.
    pub bytes: Vec<u8>,
}

/// The generated text of a manifest.
#[derive(Clone, Debug, PartialEq)]
pub struct GeneratedText {
    /// Its file.
    pub path: PathBuf,
    /// What the file is said by.
    pub shown: String,
    /// The text the sources of today give.
    pub text: String,
    /// Whether the file on the disk holds that text.
    pub current: bool,
}

/// The bytes of one entry point of a variant.
#[derive(Clone, Debug, PartialEq)]
pub struct ExportedArtifact {
    /// Its API.
    pub api: PackageApi,
    /// Its entry point.
    pub entry: String,
    /// Its bytes.
    pub bytes: Vec<u8>,
}
