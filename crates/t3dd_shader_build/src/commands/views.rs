//! The arguments and the answers of the commands `shader_build.*`.

use t3dd_command::{command_args, command_result};

use crate::variants::AxisCost;

/// Fixed (format): the longest path, name or word a command takes, in bytes.
const TEXT_BYTES: u32 = 4_096;

/// Fixed (format): the most values a list of arguments holds.
const LIST_MOST: u32 = 256;

/// Fixed (format): the least length of a text or a list that may be empty.
const EMPTY: u32 = 0;

/// The arguments of `shader_build.run`.
#[command_args]
#[reflect(name = "shader_build.run_args", default)]
#[derive(Clone, Debug, Default, PartialEq)]
pub(crate) struct RunArgs {
    /// The sources compiled first, as `shader_build.source.list` names them; none: no order.
    #[reflect(length(EMPTY..=LIST_MOST))]
    pub(crate) sources: Vec<String>,
    /// The APIs, among `metal` and `vulkan`; none: each one whose compilers are here.
    #[reflect(length(EMPTY..=LIST_MOST))]
    pub(crate) apis: Vec<String>,
    /// The profile, `dev` or `release`; empty: `dev`.
    #[reflect(length(EMPTY..=TEXT_BYTES))]
    pub(crate) profile: String,
}

/// The arguments of `shader_build.variants.list`.
#[command_args]
#[reflect(name = "shader_build.variants_args", default)]
#[derive(Clone, Debug, Default, PartialEq)]
pub(crate) struct VariantsArgs {
    /// The source whose recipes are said, as `shader_build.source.list` names it; empty: every
    /// recipe.
    #[reflect(length(EMPTY..=TEXT_BYTES))]
    pub(crate) source: String,
}

/// The arguments of `shader_build.bindings.generate`.
#[command_args]
#[reflect(name = "shader_build.generate_args", default)]
#[derive(Clone, Debug, Default, PartialEq)]
pub(crate) struct GenerateArgs {
    /// A source whose structures Rust shares, as `shader_build.source.list` names it; empty: every
    /// one.
    #[reflect(length(EMPTY..=TEXT_BYTES))]
    pub(crate) source: String,
}

/// The arguments of `shader_build.artifact.export`.
#[command_args]
#[reflect(name = "shader_build.export_args", default)]
#[derive(Clone, Debug, Default, PartialEq)]
pub(crate) struct ExportArgs {
    /// The recipe.
    #[reflect(length(1..=TEXT_BYTES))]
    pub(crate) recipe: String,
    /// The values of its axes, each `axis=value`; an axis left out is 0.
    #[reflect(length(EMPTY..=LIST_MOST))]
    pub(crate) values: Vec<String>,
    /// The API, `metal` or `vulkan`.
    #[reflect(length(1..=TEXT_BYTES))]
    pub(crate) api: String,
    /// The file, a logical path `root:relative`.
    #[reflect(length(1..=TEXT_BYTES))]
    pub(crate) path: String,
    /// Whether a file that exists is replaced.
    pub(crate) replace: bool,
}

/// What a build did of one source.
#[command_result]
#[reflect(name = "shader_build.built_source", default)]
#[derive(Clone, Debug, Default, PartialEq)]
pub(crate) struct BuiltSource {
    /// The source.
    pub(crate) source: String,
    /// Its programs.
    pub(crate) programs: u32,
    /// The pipelines of the recipes that take it.
    pub(crate) pipelines: u32,
    /// Its jobs taken from the cache.
    pub(crate) cache_hits: u32,
    /// Its jobs compiled.
    pub(crate) compiled: u32,
    /// The time its compilers took, added up, in milliseconds.
    pub(crate) compile_ms: u64,
}

/// What an axis costs.
#[command_result]
#[reflect(name = "shader_build.axis_row", default)]
#[derive(Clone, Debug, Default, PartialEq)]
pub(crate) struct AxisRow {
    /// The recipe.
    pub(crate) recipe: String,
    /// The axis.
    pub(crate) axis: String,
    /// Its kind: `program`, `constant` or `branch`.
    pub(crate) kind: String,
    /// Whether the last package did not have it.
    pub(crate) added: bool,
    /// The programs of the recipe without the axis.
    pub(crate) programs_before: u64,
    /// Its programs with it.
    pub(crate) programs: u64,
    /// The pipelines of the recipe without the axis.
    pub(crate) pipelines_before: u64,
    /// Its pipelines with it.
    pub(crate) pipelines: u64,
    /// The cost in one line.
    pub(crate) cost: String,
}

impl AxisRow {
    pub(super) fn of(cost: &AxisCost) -> Self {
        Self {
            recipe: cost.recipe.clone(),
            axis: cost.axis.clone(),
            kind: cost.kind.to_owned(),
            added: cost.added,
            programs_before: cost.programs_before,
            programs: cost.programs,
            pipelines_before: cost.pipelines_before,
            pipelines: cost.pipelines,
            cost: cost.said(),
        }
    }
}

/// A package written.
#[command_result]
#[reflect(name = "shader_build.package_row", default)]
#[derive(Clone, Debug, Default, PartialEq)]
pub(crate) struct PackageRow {
    /// Its API.
    pub(crate) api: String,
    /// Its file, relative to the root of the project.
    pub(crate) path: String,
    /// Its bytes.
    pub(crate) bytes: u64,
}

/// An API whose chain does not run here.
#[command_result]
#[reflect(name = "shader_build.blocked_row", default)]
#[derive(Clone, Debug, Default, PartialEq)]
pub(crate) struct BlockedRow {
    /// The API.
    pub(crate) api: String,
    /// Why.
    pub(crate) why: String,
}

/// What `shader_build.run` wrote.
#[command_result]
#[reflect(name = "shader_build.build_result", default)]
#[derive(Clone, Debug, Default, PartialEq)]
pub(crate) struct BuildResult {
    /// The packages written.
    pub(crate) packages: Vec<PackageRow>,
    /// What was done of each source.
    pub(crate) sources: Vec<BuiltSource>,
    /// What each axis costs.
    pub(crate) axes: Vec<AxisRow>,
    /// The APIs no package is written for, and why.
    pub(crate) blocked: Vec<BlockedRow>,
}

/// What `shader_build.check` read, when it found nothing.
#[command_result]
#[reflect(name = "shader_build.check_result", default)]
#[derive(Clone, Debug, Default, PartialEq)]
pub(crate) struct CheckResult {
    /// What was done of each source.
    pub(crate) sources: Vec<BuiltSource>,
    /// The generated texts, all up to date.
    pub(crate) generated: Vec<String>,
    /// The APIs not checked here, and why.
    pub(crate) blocked: Vec<BlockedRow>,
}

/// A program of the chain.
#[command_result]
#[reflect(name = "shader_build.tool_row", default)]
#[derive(Clone, Debug, Default, PartialEq)]
pub(crate) struct ToolRow {
    /// Its name.
    pub(crate) name: String,
    /// The setting that names it.
    pub(crate) setting: String,
    /// Its file; empty when it is not found.
    pub(crate) path: String,
    /// What it says of its version; empty when it says none.
    pub(crate) version: String,
    /// What is wrong with it; empty when nothing is.
    pub(crate) problem: String,
}

/// What `shader_build.status` says.
#[command_result]
#[reflect(name = "shader_build.status_result", default)]
#[derive(Clone, Debug, Default, PartialEq)]
pub(crate) struct StatusResult {
    /// The programs of the chain.
    pub(crate) tools: Vec<ToolRow>,
    /// The APIs whose chain does not run here, and why.
    pub(crate) blocked: Vec<BlockedRow>,
    /// The results the cache of the jobs holds.
    pub(crate) cache_entries: u64,
    /// Their bytes.
    pub(crate) cache_bytes: u64,
    /// Whether a build runs.
    pub(crate) running: bool,
    /// Its jobs ended.
    pub(crate) jobs_done: u32,
    /// Its jobs known so far.
    pub(crate) jobs: u32,
}

/// A source of shaders.
#[command_result]
#[reflect(name = "shader_build.source_row", default)]
#[derive(Clone, Debug, Default, PartialEq)]
pub(crate) struct SourceRow {
    /// The source.
    pub(crate) source: String,
    /// Its language: `slang` or `rust`.
    pub(crate) language: String,
    /// The recipes that take it; none for a source that only shares structures.
    pub(crate) recipes: Vec<String>,
}

/// The sources.
#[command_result]
#[reflect(name = "shader_build.source_list", default)]
#[derive(Clone, Debug, Default, PartialEq)]
pub(crate) struct SourceList {
    /// Each source.
    pub(crate) sources: Vec<SourceRow>,
}

/// The axes of the recipes.
#[command_result]
#[reflect(name = "shader_build.variant_list", default)]
#[derive(Clone, Debug, Default, PartialEq)]
pub(crate) struct VariantList {
    /// Each axis.
    pub(crate) axes: Vec<AxisRow>,
}

/// The generated texts written.
#[command_result]
#[reflect(name = "shader_build.generated_files", default)]
#[derive(Clone, Debug, Default, PartialEq)]
pub(crate) struct GeneratedFiles {
    /// Their paths; none when every one was up to date.
    pub(crate) written: Vec<String>,
}

/// A file of compiled bytes.
#[command_result]
#[reflect(name = "shader_build.exported_file", default)]
#[derive(Clone, Debug, Default, PartialEq)]
pub(crate) struct ExportedFile {
    /// Its path.
    pub(crate) path: String,
    /// Its bytes.
    pub(crate) bytes: u64,
}

/// The files of a variant.
#[command_result]
#[reflect(name = "shader_build.exported_files", default)]
#[derive(Clone, Debug, Default, PartialEq)]
pub(crate) struct ExportedFiles {
    /// One per entry point.
    pub(crate) files: Vec<ExportedFile>,
}

/// What the cache of the jobs holds.
#[command_result]
#[reflect(name = "shader_build.cache_status", default)]
#[derive(Clone, Debug, Default, PartialEq)]
pub(crate) struct CacheStatus {
    /// Its folder.
    pub(crate) folder: String,
    /// Its results.
    pub(crate) entries: u64,
    /// Their bytes.
    pub(crate) bytes: u64,
    /// The bytes it is brought back to.
    pub(crate) max_bytes: u64,
}

/// What was given back of the cache of the jobs.
#[command_result]
#[reflect(name = "shader_build.cache_freed", default)]
#[derive(Clone, Debug, Default, PartialEq)]
pub(crate) struct CacheFreed {
    /// The bytes.
    pub(crate) freed_bytes: u64,
}
