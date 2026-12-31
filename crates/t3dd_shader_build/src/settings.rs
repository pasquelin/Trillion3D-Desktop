//! The settings `shader_build.*`
//! (`docs/specs/P3-rendu-3d-editeur-et-personnages/013-shaders-et-pipelines/006-surface-de-commande.md`
//! §9), each declared once. A rule the text calls `auto`, "rule of the profile" or "empty" is an
//! empty value.

use std::time::Duration;

use t3dd_reflect::{Reflect, Reflected as _, value_as};
use t3dd_settings::{SettingList, SettingSetDecl, Settings};
use t3dd_shader_package::format::PackageApi;

use crate::metal_chain::Optimization;

/// Fixed (format): a mebibyte and a gibibyte.
const MIB: u64 = 1 << 20;
const GIB: u64 = 1 << 30;

/// Setting bound (shader_build.job_cache.max_bytes): the least and the most.
pub(crate) const CACHE_BYTES_LEAST: u64 = 16 * MIB;
/// Setting bound (shader_build.job_cache.max_bytes): see [`CACHE_BYTES_LEAST`].
pub(crate) const CACHE_BYTES_MOST: u64 = 256 * GIB;

/// Fixed (structure): the packages the rule of `shader_build.job_cache.max_bytes` keeps: that of
/// the sources of today and three others.
pub(crate) const CACHED_PACKAGES: u64 = 4;

/// Setting bound (shader_build.job_cache.work_keep_s): two hours, twice the longest deadline of a
/// compiler: a folder of work a job still writes in is never swept.
pub(crate) const WORK_KEEP_S_LEAST: u32 = 7_200;
/// Setting bound (shader_build.job_cache.work_keep_s): a year, past which nothing is ever swept.
pub(crate) const WORK_KEEP_S_MOST: u32 = 31_536_000;

/// Setting bound (shader_build.job.message_characters): the first lines of an error, its place
/// with them.
pub(crate) const MESSAGE_CHARACTERS_LEAST: u32 = 256;
/// Setting bound (shader_build.job.message_characters): what a person still reads of one error.
pub(crate) const MESSAGE_CHARACTERS_MOST: u32 = 65_536;

/// An API the packages of the project are built for.
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug, t3dd_settings::SettingChoice, Reflect)]
#[reflect(name = "shader_build.api_choice")]
pub enum ApiChoice {
    /// Metal.
    Metal,
    /// Vulkan.
    Vulkan,
    /// Direct3D 12.
    Direct3d12,
}

/// Fixed (structure): the APIs there are to choose from, the longest list of `shader_build.apis`.
const API_CHOICES: u32 = t3dd_base::exact_u32_of_usize(ApiChoice::TYPE_DESC.variants.len());

impl From<ApiChoice> for PackageApi {
    fn from(choice: ApiChoice) -> Self {
        match choice {
            ApiChoice::Metal => Self::Metal,
            ApiChoice::Vulkan => Self::Vulkan,
            ApiChoice::Direct3d12 => Self::Direct3d12,
        }
    }
}

/// The language a new source is written in.
#[derive(
    Clone, Copy, PartialEq, Eq, Hash, Debug, Default, t3dd_settings::SettingChoice, Reflect,
)]
#[reflect(name = "shader_build.language_choice")]
pub enum LanguageChoice {
    /// Slang.
    #[default]
    Slang,
    /// Rust: refused by name until its compiler is here.
    Rust,
}

impl LanguageChoice {
    /// Its word.
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::Slang => "slang",
            Self::Rust => "rust",
        }
    }
}

/// The level the programs are compiled at.
#[derive(
    Clone, Copy, PartialEq, Eq, Hash, Debug, Default, t3dd_settings::SettingChoice, Reflect,
)]
#[reflect(name = "shader_build.optimization_choice")]
pub enum OptimizationChoice {
    /// None: the shortest compilation.
    None,
    /// The smallest program.
    Size,
    /// The fastest program.
    #[default]
    Speed,
}

impl From<OptimizationChoice> for Optimization {
    fn from(choice: OptimizationChoice) -> Self {
        match choice {
            OptimizationChoice::None => Self::None,
            OptimizationChoice::Size => Self::Size,
            OptimizationChoice::Speed => Self::Speed,
        }
    }
}

/// The settings `shader_build.language.*`.
#[derive(Clone, Debug, PartialEq, Settings, Reflect)]
#[reflect(name = "shader_build.language_settings", version = 1, default)]
#[settings(domain = "shader_build.language", group = none)]
pub struct LanguageSettings {
    /// The language of a new source.
    #[setting(default = LanguageChoice::Slang, machine = none,
              origin = "reasoning: (DEC-031): one compiler gives the three APIs; Rust is an option, blocked before its bench",
              sources = "project", writer = author)]
    pub default: LanguageChoice,

    /// The language of a source that exists in both: one source per line, its path, a tab, then
    /// `slang` or `rust`. Empty: each follows `shader_build.language.default`.
    #[setting(default = String::new(), machine = none,
              origin = "reasoning: each source follows the default",
              sources = "project", writer = author)]
    pub per_source: String,
}

/// The settings `shader_build.budget.*`.
#[derive(Clone, Debug, PartialEq, Settings, Reflect)]
#[reflect(name = "shader_build.budget_settings", version = 1, default)]
#[settings(domain = "shader_build.budget", group = none)]
pub struct BudgetSettings {
    /// The most programs one source makes; past it the build fails before it compiles.
    #[reflect(range(1..=65_536), unit = "count(programs)")]
    #[setting(default = 256, machine = none,
              origin = "to_measure: shader-variantes",
              sources = "project", writer = author)]
    pub programs_per_source: u32,

    /// The most pipelines one recipe makes; past it the build fails before it compiles.
    #[reflect(range(1..=65_536), unit = "count(pipelines)")]
    #[setting(default = 64, machine = none,
              origin = "to_measure: shader-variantes",
              sources = "project", writer = author)]
    pub pipelines_per_recipe: u32,
}

/// The settings `shader_build.compile.*`.
#[derive(Clone, Debug, PartialEq, Settings, Reflect)]
#[reflect(name = "shader_build.compile_settings", version = 1, default)]
#[settings(domain = "shader_build.compile", group = none)]
pub struct CompileSettings {
    /// The level of optimization, the same in development and for a delivery: the author sees the
    /// rate of the player. `none` or `size` is asked by a project, to debug a program.
    #[setting(default = OptimizationChoice::Speed, machine = none,
              origin = "reasoning: (C-10): the fastest program, in development too: programs without optimization keep the card busy for whole refreshes, for a compilation hardly shorter",
              sources = "project", writer = author)]
    pub optimization: OptimizationChoice,

    /// Whether a program carries what a debugger reads. Empty: yes in development, no for a
    /// delivery.
    #[setting(default = None, machine = none,
              origin = "reasoning: (T-GPU-16): empty is the rule of the profile",
              sources = "project", writer = author)]
    pub debug_info: Option<bool>,
}

/// The settings `shader_build.job_cache.*`.
#[derive(Clone, Debug, PartialEq, Settings, Reflect)]
#[reflect(name = "shader_build.job_cache_settings", version = 1, default)]
#[settings(domain = "shader_build.job_cache", group = none)]
pub struct JobCacheSettings {
    /// The folder of the results of the jobs. Empty: under the cache folder of the person
    /// (`os.user_cache_dir`).
    #[setting(default = String::new(), machine = none,
              origin = "reasoning: every tree of the person shares the results; the folder may be emptied at any time",
              scope = user, sources = "user", writer = author)]
    pub dir: String,

    /// A folder of results a team shares, read and never written. Empty: none.
    #[setting(default = String::new(), machine = none,
              origin = "reasoning: nothing is shared until a project names a folder",
              sources = "project, user", writer = author)]
    pub shared_dir: String,

    /// The bytes `shader_build.job_cache.trim` brings the folder back to. Empty: four times the
    /// last whole packages.
    #[reflect(range(CACHE_BYTES_LEAST..=CACHE_BYTES_MOST), unit = "bytes")]
    #[setting(default = None, machine = none,
              origin = "reasoning: (§9): the sources of today and three changes of branch come back without a compilation",
              scope = user, sources = "user", writer = author)]
    pub max_bytes: Option<u64>,

    /// How long the folder of work of a build stopped by force is kept before the trimming of the
    /// cache sweeps it.
    #[reflect(range(WORK_KEEP_S_LEAST..=WORK_KEEP_S_MOST), unit = "s")]
    #[setting(default = 86_400, machine = none,
              origin = "reasoning: a day: past the longest deadline of a compiler, and time to look at what a build stopped left",
              scope = user, sources = "user", writer = author)]
    pub work_keep_s: u32,
}

impl JobCacheSettings {
    /// `shader_build.job_cache.work_keep_s`, as a time.
    pub(crate) fn work_keep(&self) -> Duration {
        Duration::from_secs(u64::from(self.work_keep_s))
    }
}

/// The settings `shader_build.job.*`.
#[derive(Clone, Debug, PartialEq, Settings, Reflect)]
#[reflect(name = "shader_build.job_settings", version = 1, default)]
#[settings(domain = "shader_build.job", group = none)]
pub struct JobSettings {
    /// The time a compiler may take: past it, its whole tree is stopped and its job fails.
    #[reflect(range(1_000..=3_600_000), unit = "ms")]
    #[setting(default = 120_000, machine = none,
              origin = "to_measure: shader-compilation",
              sources = "project, user", writer = author)]
    pub deadline_ms: u32,

    /// The most characters kept of what a compiler says when it fails: past them, the end is cut.
    #[reflect(range(MESSAGE_CHARACTERS_LEAST..=MESSAGE_CHARACTERS_MOST), unit = "count(characters)")]
    #[setting(default = 4_096, machine = none,
              origin = "reasoning: some tens of lines: the first errors, which the others follow from",
              sources = "project, user", writer = author)]
    pub message_characters: u32,
}

/// The settings `shader_build.tools.*`: a path, relative to the root of the project when it is
/// relative; empty, the path of the system.
#[derive(Clone, Debug, PartialEq, Settings, Reflect)]
#[reflect(name = "shader_build.tools_settings", version = 1, default)]
#[settings(domain = "shader_build.tools", group = none)]
pub struct ToolsSettings {
    /// The compiler of Slang. Empty: the variable `T3DD_SLANGC`, then the path of the system.
    #[setting(default = String::new(), machine = none,
              origin = "reasoning: (§3.11): the search the tooling does too",
              scope = user, sources = "user", writer = author)]
    pub slangc: String,

    /// `spirv-cross`.
    #[setting(default = String::new(), machine = none,
              origin = "reasoning: the path of the system holds it where it is installed",
              scope = user, sources = "user", writer = author)]
    pub spirv_cross: String,

    /// `spirv-val`, which validates every module of Vulkan.
    #[setting(default = String::new(), machine = none,
              origin = "reasoning: the path of the system holds it where it is installed",
              scope = user, sources = "user", writer = author)]
    pub spirv_val: String,

    /// `xcrun`, which launches the compiler and the archiver of Metal.
    #[setting(default = String::new(), machine = none,
              origin = "reasoning: the path of the system holds it on every Mac with the tools of Apple",
              scope = user, sources = "user", writer = author)]
    pub metal: String,
}

/// The settings `shader_build.key.*`.
#[derive(Clone, Debug, PartialEq, Settings, Reflect)]
#[reflect(name = "shader_build.key_settings", version = 1, default)]
#[settings(domain = "shader_build.key", group = none)]
pub struct KeySettings {
    /// The file of the seed that signs a delivery, out of the repository, its rights those of its
    /// owner alone. Empty: no delivery is signed.
    #[setting(default = String::new(), machine = none,
              origin = "reasoning: (§3.11): the key of development never signs a delivery in its place",
              scope = user, sources = "user", writer = author)]
    pub release_seed: String,
}

/// The settings `shader_build.*` that have no family.
#[derive(Clone, Debug, PartialEq, Settings, Reflect)]
#[reflect(name = "shader_build.settings", version = 1, default)]
#[settings(domain = "shader_build", group = none)]
pub struct ShaderBuildSettings {
    /// The compilers launched at once. Empty: the cores allowed (`cpu.allowed_units`).
    #[reflect(range(1..=1_024), unit = "count(processes)")]
    #[setting(default = None, machine = none,
              origin = "reasoning: (§9): a compiler runs on one thread; more of them than cores add changes of context only",
              scope = user, sources = "user", writer = author)]
    pub max_processes: Option<u32>,

    /// The version of `slangc` the project is built with: another one is refused, so that the same
    /// sources give the same packages on every machine.
    #[setting(default = String::from("2026.24"), machine = none,
              origin = "fact: (§8): the version the texts of the engine were tried with, 2026-12-14",
              sources = "project", writer = author)]
    pub slang_version: String,

    /// The APIs a build writes a package for when its call names none; one whose compilers are not
    /// here is left out, and said.
    #[reflect(length(1..=API_CHOICES))]
    #[setting(default = SettingList::of(&[ApiChoice::Metal, ApiChoice::Vulkan,
                                          ApiChoice::Direct3d12]),
              machine = none,
              origin = "reasoning: a new project runs on every system; one that aims at a single system compiles for it alone",
              sources = "project, user", writer = author)]
    pub apis: SettingList<ApiChoice>,
}

impl ShaderBuildSettings {
    /// Whether a build whose call names no API writes the package of `api`.
    pub(crate) fn builds_for(&self, api: PackageApi) -> bool {
        self.apis
            .iter()
            .any(|choice| PackageApi::from(choice) == api)
    }
}

/// Every set of the settings `shader_build.*`, for the program that hosts the build.
pub const SETTING_SETS: &[&SettingSetDecl] = &[
    LanguageSettings::DECL,
    BudgetSettings::DECL,
    CompileSettings::DECL,
    JobCacheSettings::DECL,
    JobSettings::DECL,
    ToolsSettings::DECL,
    KeySettings::DECL,
    ShaderBuildSettings::DECL,
];

/// The settings `shader_build.*` together, as a program hands them to the commands.
#[derive(Clone, Debug, PartialEq, Default)]
pub struct BuildSettings {
    /// `shader_build.language.*`.
    pub language: LanguageSettings,
    /// `shader_build.budget.*`.
    pub budget: BudgetSettings,
    /// `shader_build.compile.*`.
    pub compile: CompileSettings,
    /// `shader_build.job_cache.*`.
    pub job_cache: JobCacheSettings,
    /// `shader_build.job.*`.
    pub job: JobSettings,
    /// `shader_build.tools.*`.
    pub tools: ToolsSettings,
    /// `shader_build.key.*`.
    pub key: KeySettings,
    /// `shader_build.max_processes`, `shader_build.slang_version`, `shader_build.apis`.
    pub build: ShaderBuildSettings,
}

impl BuildSettings {
    /// The settings a host resolved: `resolved` gives the values of each set of [`SETTING_SETS`];
    /// one it does not carry keeps its defaults.
    pub fn read<'a>(
        mut resolved: impl FnMut(&'static SettingSetDecl) -> Option<&'a dyn Reflect>,
    ) -> Self {
        let mut read = Self::default();
        for set in SETTING_SETS {
            if let Some(values) = resolved(set) {
                read.take(values);
            }
        }
        read
    }

    /// Takes the values of one set of [`SETTING_SETS`]; values of another type change nothing.
    pub(crate) fn take(&mut self, values: &dyn Reflect) {
        fn into<T: Reflect + Clone>(place: &mut T, values: &dyn Reflect) {
            if let Some(values) = value_as::<T>(values) {
                values.clone_into(place);
            }
        }
        into(&mut self.language, values);
        into(&mut self.budget, values);
        into(&mut self.compile, values);
        into(&mut self.job_cache, values);
        into(&mut self.job, values);
        into(&mut self.tools, values);
        into(&mut self.key, values);
        into(&mut self.build, values);
    }
}

impl LanguageSettings {
    /// The language of the source `source`, or the line of `per_source` that does not read.
    ///
    /// # Errors
    ///
    /// The line that is not a path, a tab and a language.
    pub fn of(&self, source: &str) -> Result<LanguageChoice, String> {
        let mut found = self.default;
        for line in self.per_source.lines().filter(|line| !line.is_empty()) {
            let (path, word) = line.split_once('\t').ok_or_else(|| line.to_owned())?;
            let language = [LanguageChoice::Slang, LanguageChoice::Rust]
                .into_iter()
                .find(|language| language.as_str() == word.trim())
                .ok_or_else(|| line.to_owned())?;
            if path == source {
                found = language;
            }
        }
        Ok(found)
    }
}
