//! `project.create`: a new game, whose manifest takes the modules a new project takes for
//! its host and its system (`active-by-default`), each with its default mark, and what they
//! require; its main file; its generated list; and, unless `project.vcs.prepare` is off or
//! the command says otherwise, its preparation for git (docs/design/core.md §3.2, §3.6
//! point 5, §3.15).
//!
//! Everything is computed before anything is written: the list is generated from a copy of
//! the new game, then removed. The copy is made beside the game, at the same depth, so that
//! it sees what the game will see (the toolchain, the configuration of Cargo, the workspace
//! around it), with the toolchain file and the configuration of Cargo the game's directory
//! already holds. When it cannot be made there (a directory that cannot be written, a
//! workspace around it that does not list it), it is made in the system's temporary
//! directory, a workspace of its own, with the whole paths of the engine and the nearest
//! toolchain file and configuration of Cargo. A creation that fails before its files are
//! written leaves nothing in the project, and can be asked again; once they are written, a
//! failure of the preparation for git is a warning.

use std::path::{Path, PathBuf};

use t3dd_alloc::AllocatorChoice;
use t3dd_base::{EngineError, HostKind, MessageTemplate};

use crate::catalog::{CatalogModule, ModuleCatalog, is_package_name};
use crate::changes::plan_marks;
use crate::codes;
use crate::error::{fail, io_failed, path, read_optional_bytes, text};
use crate::game_manifest::{GameManifest, LOCK_FILE, MANIFEST_FILE, TakenModule};
use crate::generate::{GenerateReport, GeneratedList};
use crate::only_in::OnlyIn;
use crate::programs::{RustTools, absolute};
use crate::project::{ENGINE_MODULES_FILE, Project};
use crate::vcs::{
    VcsGenerateReport, VcsSettings, VersionProvider, plan as vcs_plan, write_vcs_files,
};
use crate::writer::ProjectWriter;

/// The main file of a new game, relative to its root.
pub const MAIN_FILE: &str = "src/main.rs";

/// What ends the name of the copy of a new game its list is generated from, beside it.
const STAGING_SUFFIX: &str = ".t3dd-creating";

/// What starts the name of the copy of a new game made in the system's temporary directory.
const APART_STAGING_PREFIX: &str = "t3dd-creating-";

/// The files that pin the toolchain of a directory, as rustup reads them, in its order.
const TOOLCHAIN_FILES: [&str; 2] = ["rust-toolchain", "rust-toolchain.toml"];

/// The files of the configuration of Cargo in a directory, as Cargo reads them.
const CARGO_CONFIG_FILES: [&str; 2] = [".cargo/config", ".cargo/config.toml"];

/// What makes a manifest a workspace of its own, so that Cargo looks for none around it.
const OWN_WORKSPACE: &str = "\n[workspace]\n";

/// The main file of a new game: it starts the engine with the generated list, in the launch
/// profile of its output: development in a build for development, a shipped game in the
/// outputs "test" and "production".
const MAIN_TEXT: &str = "//! The game.

mod engine_modules;

/// The launch profile of a build for development.
#[cfg(feature = \"t3dd-development\")]
const LAUNCH_PROFILE: t3dd_base::HostProfile = t3dd_base::HostProfile::Development;

/// The launch profile of a shipped game, in the outputs \"test\" and \"production\".
#[cfg(not(feature = \"t3dd-development\"))]
const LAUNCH_PROFILE: t3dd_base::HostProfile = t3dd_base::HostProfile::ShippedGame;

fn main() -> Result<(), t3dd_base::EngineError> {
    let mut engine = t3dd_engine::EngineBuilder::new(t3dd_base::HostKind::Game, LAUNCH_PROFILE)
        .modules(
            engine_modules::PRESENT,
            engine_modules::DIRECTORY,
            engine_modules::MARK,
        )
        .start()?;
    engine.run()?;
    Ok(())
}
";

/// A project to create.
#[derive(Clone, Debug)]
pub struct NewProject<'a> {
    /// Its directory, which holds no manifest yet; its name is the game's.
    pub path: PathBuf,
    /// The host it is made for.
    pub host: HostKind,
    /// The system it is made for (`cfg(target_os)` names).
    pub platform: String,
    /// The modules it takes; the modules a new project takes for its host and system when
    /// none are given.
    pub modules: Option<Vec<String>>,
    /// Whether it is prepared for git; `project.vcs.prepare` when not said.
    pub vcs: Option<bool>,
    /// The root of the engine's repository.
    pub engine_root: PathBuf,
    /// The catalogue of the engine's modules.
    pub catalog: &'a ModuleCatalog,
    /// The programs of the toolchain.
    pub tools: &'a RustTools,
    /// The target its list is generated for.
    pub target: String,
    /// The allocator it chooses for that target (`memory.allocator`).
    pub allocator: AllocatorChoice,
    /// `project.build_mark.max_variants`.
    pub max_build_variants: u32,
}

/// What `project.create` did.
#[derive(Clone, Debug, PartialEq)]
pub struct CreateReport {
    /// The manifest written.
    pub manifest: PathBuf,
    /// The modules taken, in start order, with their marks.
    pub modules: Vec<(String, OnlyIn)>,
    /// The list generated.
    pub list: GenerateReport,
    /// The preparation for git, when made whole.
    pub vcs: Option<VcsGenerateReport>,
    /// Every file written, in the order written, those of a preparation for git stopped by
    /// an error included.
    pub files: Vec<PathBuf>,
    /// What was not done, with its reason, the project being made: the preparation for git,
    /// when it failed.
    pub warnings: Vec<EngineError>,
}

static EXISTS_TEMPLATE: MessageTemplate = MessageTemplate::checked(
    "a project already exists at {path}",
    &["path"],
    Some("choose an empty directory"),
    None,
);

static FILE_EXISTS_TEMPLATE: MessageTemplate = MessageTemplate::checked(
    "{path} is already there: a new project would replace it",
    &["path"],
    Some("choose an empty directory, or move the file away"),
    None,
);

static NAME_TEMPLATE: MessageTemplate = MessageTemplate::checked(
    "{name} cannot name a game: a name is ASCII letters, digits, '-' and '_', and does not start with a digit",
    &["name"],
    None,
    None,
);

static VCS_UNAVAILABLE_TEMPLATE: MessageTemplate = MessageTemplate::checked(
    "the project is made, but not prepared for git: {reason}",
    &["reason"],
    Some("prepare it again once the reason is dealt with"),
    Some("project.vcs.generate"),
);

/// Whether a new project made for `host` takes `module`: it is active by default and may
/// live in that host, on the system `platform` (§3.2, §3.6 point 5).
pub(crate) fn in_new_project(module: &CatalogModule, host: HostKind, platform: &str) -> bool {
    module.active_by_default && module.fits(host, platform)
}

/// A copy of the new game, removed with what it holds when dropped.
struct Staging {
    path: PathBuf,
}

impl Staging {
    /// Writes at `path` a copy of a game with the manifest `manifest`, its main file, and
    /// each file of `copied`, from where it is to its place in the copy.
    fn write(
        path: PathBuf,
        manifest: &str,
        copied: &[(PathBuf, &str)],
    ) -> Result<Self, EngineError> {
        if path.exists() {
            std::fs::remove_dir_all(&path).map_err(|error| io_failed("remove", &path, &error))?;
        }
        let staging = Self { path };
        let mut files: Vec<(PathBuf, Vec<u8>)> = vec![
            (
                staging.path.join(MANIFEST_FILE),
                manifest.as_bytes().to_vec(),
            ),
            (staging.path.join(MAIN_FILE), MAIN_TEXT.as_bytes().to_vec()),
        ];
        for (from, to) in copied {
            let bytes = std::fs::read(from).map_err(|error| io_failed("read", from, &error))?;
            files.push((staging.path.join(to), bytes));
        }
        for (at, bytes) in files {
            if let Some(directory) = at.parent() {
                std::fs::create_dir_all(directory)
                    .map_err(|error| io_failed("create", directory, &error))?;
            }
            std::fs::write(&at, bytes).map_err(|error| io_failed("write", &at, &error))?;
        }
        Ok(staging)
    }
}

impl Drop for Staging {
    fn drop(&mut self) {
        // A copy left behind is the worst that happens; the next creation removes it.
        let _ = std::fs::remove_dir_all(&self.path);
    }
}

/// The toolchain file and the configuration of Cargo of `directory`, each with its place in
/// a copy; with `nearest`, those of the nearest directory above it too, when it has none.
fn settings_files(directory: &Path, nearest: bool) -> Vec<(PathBuf, &'static str)> {
    let mut found = Vec::new();
    for names in [&TOOLCHAIN_FILES, &CARGO_CONFIG_FILES] {
        let mut place = Some(directory);
        while let Some(at) = place {
            let here: Vec<(PathBuf, &'static str)> = names
                .iter()
                .map(|name| (at.join(name), *name))
                .filter(|(file, _)| file.is_file())
                .collect();
            if !here.is_empty() {
                found.extend(here);
                break;
            }
            place = if nearest { at.parent() } else { None };
        }
    }
    found
}

/// The list generated from a copy of the new game, and the lock file Cargo wrote there when
/// the game is a workspace of its own.
struct StagedList {
    list: GeneratedList,
    lock: Option<Vec<u8>>,
}

impl NewProject<'_> {
    /// The manifest of the new game named `name` at `root`, taking `plan`, its paths to the
    /// engine written by `path_of`; the modules taken.
    fn manifest(
        &self,
        project: &Project<'_>,
        name: &str,
        plan: &std::collections::BTreeMap<String, OnlyIn>,
        path_of: &dyn Fn(&str) -> String,
    ) -> Result<(GameManifest, Vec<TakenModule>), EngineError> {
        let mut manifest = GameManifest::new_game(project.manifest_path(), name);
        // The catalogue holds every crate a game names: it refuses to be read without one.
        for engine_crate in self.catalog.engine_crates() {
            manifest.add_dependency(
                &engine_crate.name,
                &path_of(&engine_crate.path),
                OnlyIn::All,
            )?;
        }
        let taken = project.take_planned_with(&mut manifest, plan, path_of)?;
        Ok((manifest, taken))
    }

    /// The list of the game named `name` at `root`, from a copy beside it, or apart when
    /// it cannot be made there.
    fn staged_list(
        &self,
        project: &Project<'_>,
        name: &str,
        beside_manifest: &str,
        apart_manifest: &str,
    ) -> Result<StagedList, EngineError> {
        let root = &project.root;
        let beside = root.with_file_name(format!(".{name}{STAGING_SUFFIX}"));
        if let Ok(staging) = Staging::write(beside, beside_manifest, &settings_files(root, false)) {
            let manifest = staging.path.join(MANIFEST_FILE);
            // Cargo refuses a package that a workspace around it does not list.
            if let Ok(workspace) = self.tools.workspace_manifest(&manifest) {
                let own = workspace.canonicalize().ok() == manifest.canonicalize().ok();
                let list = Project {
                    root: staging.path.clone(),
                    ..project.clone()
                }
                .generated_list()?;
                let lock = if own {
                    read_optional_bytes(&staging.path.join(LOCK_FILE))?
                } else {
                    None
                };
                return Ok(StagedList { list, lock });
            }
        }
        let apart = std::env::temp_dir().join(format!(
            "{APART_STAGING_PREFIX}{name}-{}",
            std::process::id()
        ));
        let staging = Staging::write(apart, apart_manifest, &settings_files(root, true))?;
        let list = Project {
            root: staging.path.clone(),
            ..project.clone()
        }
        .generated_list()?;
        // Apart, the copy is a workspace of its own, which the game may not be: its lock
        // file is not the game's.
        Ok(StagedList { list, lock: None })
    }

    /// `project.create`: computes the manifest, the main file and the list of the game,
    /// then writes them through `writer`, and prepares the project for git as `settings`
    /// and the request say, through `provider`. Once the files of the game are written, a
    /// failure of the preparation for git is a warning: the project is made.
    pub fn create(
        &self,
        settings: &VcsSettings,
        provider: &dyn VersionProvider,
        writer: &mut dyn ProjectWriter,
    ) -> Result<CreateReport, EngineError> {
        let root = absolute(&self.path)?;
        let manifest_path = root.join(MANIFEST_FILE);
        if manifest_path.exists() {
            return Err(fail(
                codes::ALREADY_EXISTS,
                &EXISTS_TEMPLATE,
                vec![("path", path(&root))],
            ));
        }
        for file in [MAIN_FILE, ENGINE_MODULES_FILE] {
            let at = root.join(file);
            if at.exists() {
                return Err(fail(
                    codes::PROJECT_FILE_EXISTS,
                    &FILE_EXISTS_TEMPLATE,
                    vec![("path", path(&at))],
                ));
            }
        }
        let name = root
            .file_name()
            .map(|name| name.to_string_lossy().into_owned())
            .unwrap_or_default();
        if !is_package_name(&name) {
            return Err(fail(
                codes::NAME_INVALID,
                &NAME_TEMPLATE,
                vec![("name", text(format!("\"{name}\"")))],
            ));
        }

        let wanted: Vec<(String, OnlyIn)> = match &self.modules {
            Some(names) => names
                .iter()
                .map(|name| {
                    self.catalog
                        .known(name)
                        .map(|module| (module.name.clone(), module.default_only_in))
                })
                .collect::<Result<_, _>>()?,
            None => self
                .catalog
                .modules()
                .iter()
                .filter(|module| in_new_project(module, self.host, &self.platform))
                .map(|module| (module.name.clone(), module.default_only_in))
                .collect(),
        };
        let plan = plan_marks(&wanted, &[], self.catalog)?;

        let mut project = Project::new(
            root.clone(),
            self.engine_root.clone(),
            self.catalog,
            self.tools,
            &self.target,
        )?;
        project.allocator = self.allocator;
        project.max_build_variants = self.max_build_variants;
        let (manifest, taken) = self.manifest(&project, &name, &plan, &|crate_path| {
            project.dependency_path(crate_path)
        })?;
        let (apart, _) = self.manifest(&project, &name, &plan, &|crate_path| {
            project.whole_dependency_path(crate_path)
        })?;
        let modules = taken
            .into_iter()
            .map(|module| (module.name, module.only_in))
            .collect();
        let manifest_text = manifest.to_text();
        let apart_text = format!("{}{OWN_WORKSPACE}", apart.to_text());
        let staged = self.staged_list(&project, &name, &manifest_text, &apart_text)?;

        let list_path = project.engine_modules_path();
        let mut files = vec![
            manifest_path.clone(),
            root.join(MAIN_FILE),
            list_path.clone(),
        ];
        writer.replace_file(&manifest_path, manifest_text.as_bytes())?;
        writer.replace_file(&root.join(MAIN_FILE), MAIN_TEXT.as_bytes())?;
        writer.replace_file(&list_path, staged.list.text.as_bytes())?;
        if let Some(lock) = &staged.lock {
            let at = root.join(LOCK_FILE);
            writer.replace_file(&at, lock)?;
            files.push(at);
        }

        // The files of the game are written: from here, a failure is a warning.
        let mut warnings = Vec::new();
        let mut vcs = None;
        if self.vcs.unwrap_or(settings.prepare) {
            let mut written = Vec::new();
            let prepared = write_vcs_files(&root, settings, false, writer, &mut written)
                .and_then(|()| provider.prepare(&root, &vcs_plan(settings), false));
            files.extend(written.iter().cloned());
            match prepared {
                Ok(repository) => {
                    vcs = Some(VcsGenerateReport {
                        dry_run: false,
                        files: written,
                        repository,
                    });
                }
                Err(error) if error.code == codes::VCS_PROGRAM_MISSING => warnings.push(error),
                Err(error) => warnings.push(fail(
                    codes::VCS_UNAVAILABLE,
                    &VCS_UNAVAILABLE_TEMPLATE,
                    vec![("reason", text(error.to_string()))],
                )),
            }
        }
        Ok(CreateReport {
            manifest: manifest_path,
            modules,
            list: GenerateReport {
                path: list_path,
                written: true,
                list: staged.list,
            },
            vcs,
            files,
            warnings,
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_main_file_names_the_feature_of_development() {
        let named = format!("feature = \"{}\"", crate::only_in::DEVELOPMENT_FEATURE);
        assert_eq!(MAIN_TEXT.matches(&named).count(), 2, "{MAIN_TEXT}");
    }

    #[test]
    fn package_names_follow_cargo() {
        for good in ["rally", "space-game", "game_2", "_tools"] {
            assert!(is_package_name(good), "{good}");
        }
        for bad in ["", "2fast", "my game", "jeu-é", "a/b"] {
            assert!(!is_package_name(bad), "{bad}");
        }
    }
}
