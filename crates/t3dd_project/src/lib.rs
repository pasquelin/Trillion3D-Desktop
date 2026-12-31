//! Tooling for a game project: module list, catalogue and presence proofs; never linked into
//! a host.
//!
//! Work package P1. Design: `docs/specs/P1-coeur-du-moteur/001-socle-du-moteur-et-reglages/003-core-architecture.md` (§3.2, §3.6, §3.10, §3.12, §3.15, §3.16
//! point 5, §6.7, §9; lot L8).
//!
//! The logic of the `project.*` commands of the `t3dd` tool, which declares them and calls
//! this crate once per command ([`COMMANDS`]). A game chooses its modules by its Cargo
//! dependencies on them, and nothing else: taking a module, leaving it or changing its mark
//! (`all`, `test`, `development`) edits the manifest of the game ([`Project::add_module`],
//! [`Project::remove_module`], [`Project::set_module_mark`]), then writes again the Rust
//! file the game compiles in ([`Project::generate`]): the modules it links, in start order,
//! with their load fingerprints; the directory of every module of the engine, and of the
//! game's own module; the line of the global allocator for its target; and the build mark of
//! each set of its features that changes its graph. [`Project::check`] says when that file is stale, and
//! [`Project::check_presence`] proves on a shipped binary, read as bytes, which modules and
//! options it was built with. The catalogue of the engine's modules is drawn from the
//! manifests of the engine's crates ([`export_catalog`]). A new project is made ready for
//! a team using git ([`NewProject::create`], [`vcs_generate`]).
//!
//! It reads what `cargo metadata` and `rustc` print, and runs `git`; it writes a file of a
//! project only through the [`ProjectWriter`] the tool gives it, which keeps the copy it
//! replaces. It runs outside any frame, and no host links it. It reads its settings,
//! `project.*` ([`SETTING_SETS`]), declared in `t3dd_project_settings`, which the tool inscribes.

mod build_mark;
mod catalog;
mod changes;
mod check;
pub mod codes;
mod commands;
mod create;
mod error;
mod game_manifest;
mod generate;
mod graph;
mod listing;
mod only_in;
mod order;
mod programs;
mod project;
mod settings;
mod suggest;
#[cfg(test)]
mod test_support;
mod vcs;
mod writer;

pub use build_mark::{BUILD_MARK_FORMAT, BuildMarkText, MULTIPLAYER_OPTIONS};
pub use catalog::{
    CATALOG_FORMAT, CatalogModule, ENGINE_CRATES, EngineCrate, ExportReport, ModuleCatalog,
    export_catalog,
};
pub use changes::{ChangeReport, ModuleChange};
pub use check::PresenceReport;
pub use commands::{COMMANDS, CommandClass, ProjectCommand, command};
pub use create::{CreateReport, MAIN_FILE, NewProject};
pub use game_manifest::MANIFEST_FILE;
pub use generate::{
    GenerateReport, GeneratedList, ListedModule, allocator_for_target, allocator_line,
};
pub use listing::{ListFilter, ModuleDescription, ModuleList, ModuleRow};
pub use only_in::{DEVELOPMENT_FEATURE, OnlyIn, TEST_FEATURE};
pub use programs::{RustTools, TargetFacts, target_name};
pub use project::{ENGINE_MODULES_FILE, Project};
pub use settings::ProjectSettings;
pub use suggest::{SceneTypeScanner, SuggestReport, Suggestion};
pub use vcs::{
    ATTRIBUTES_FILE, GitProgram, IGNORE_FILE, LfsState, MERGE_DRIVER_COMMAND, MERGE_DRIVER_NAME,
    MERGED_DOCUMENT_PATTERNS, MergeDriver, VcsGenerateReport, VcsPlan, VcsReport, VcsStatus,
    VcsStatusReport, VersionProvider, vcs_generate, vcs_status,
};
pub use writer::ProjectWriter;
// The settings `project.*`, declared once in the crate a host that is not the tool links too
// (`docs/specs/P1-coeur-du-moteur/001-socle-du-moteur-et-reglages/001-core-sommaire-et-validation.md`): their paths here do not change.
pub use t3dd_project_settings::{
    BuildMarkSettings, CargoSettings, CreateSettings, PresenceSettings, RustcSettings,
    SETTING_SETS, VcsSettings,
};
