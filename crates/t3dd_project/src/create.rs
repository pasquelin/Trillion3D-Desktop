//! `project.create`: a new game, whose manifest takes the modules a new project takes for
//! its host and its system (`active-by-default`), each with its default mark, and what they
//! require; its main file; its generated list; and, unless `project.vcs.prepare` is off or
//! the command says otherwise, its preparation for git (docs/design/core.md §3.2, §3.6
//! point 5, §3.15).
//!
//! Everything is computed before anything is written: the list is generated from a copy of
//! the new game made beside it, at the same depth, then removed. A creation that fails
//! leaves nothing in the project, and can be asked again.

use std::path::{Path, PathBuf};

use t3dd_alloc::AllocatorChoice;
use t3dd_base::{EngineError, HostKind, MessageTemplate};

use crate::catalog::{CatalogModule, ModuleCatalog};
use crate::changes::plan_marks;
use crate::codes;
use crate::error::{fail, io_failed, path, text};
use crate::game_manifest::{GameManifest, MANIFEST_FILE};
use crate::generate::GenerateReport;
use crate::only_in::OnlyIn;
use crate::programs::{RustTools, absolute};
use crate::project::{ENGINE_MODULES_FILE, Project};
use crate::vcs::{VcsGenerateReport, VcsSettings, VersionProvider, vcs_generate};
use crate::writer::ProjectWriter;

/// The main file of a new game, relative to its root.
pub const MAIN_FILE: &str = "src/main.rs";

/// What ends the name of the copy of a new game its list is generated from, beside it.
const STAGING_SUFFIX: &str = ".t3dd-creating";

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
    /// The preparation for git, when made.
    pub vcs: Option<VcsGenerateReport>,
    /// What was not done, with its reason, the project being made: git that does not run.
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
    Some("install git, or name its program in `project.vcs.program`, then prepare the project"),
    Some("project.vcs.generate"),
);

/// Whether a new project made for `host` takes `module`: it is active by default and may
/// live in that host, on `platform` when the system is known (§3.2, §3.6 point 5).
pub(crate) fn in_new_project(
    module: &CatalogModule,
    host: HostKind,
    platform: Option<&str>,
) -> bool {
    module.active_by_default
        && match platform {
            Some(platform) => module.fits(host, platform),
            None => module.hosts.contains(&host),
        }
}

/// Whether `name` can name a package of Cargo.
fn is_package_name(name: &str) -> bool {
    !name.is_empty()
        && !name.starts_with(|first: char| first.is_ascii_digit())
        && name
            .chars()
            .all(|letter| letter.is_ascii_alphanumeric() || letter == '-' || letter == '_')
}

/// A copy of the new game beside it, removed with what it holds when dropped.
struct Staging {
    path: PathBuf,
}

impl Staging {
    /// Writes the copy of the game named `name`, beside `project`, with its manifest and
    /// its main file.
    fn new(project: &Path, name: &str, manifest: &str) -> Result<Self, EngineError> {
        let path = project.with_file_name(format!(".{name}{STAGING_SUFFIX}"));
        let staging = Self { path };
        if staging.path.exists() {
            std::fs::remove_dir_all(&staging.path)
                .map_err(|error| io_failed("remove", &staging.path, &error))?;
        }
        let main = staging.path.join(MAIN_FILE);
        if let Some(directory) = main.parent() {
            std::fs::create_dir_all(directory)
                .map_err(|error| io_failed("create", directory, &error))?;
        }
        let manifest_path = staging.path.join(MANIFEST_FILE);
        std::fs::write(&manifest_path, manifest)
            .map_err(|error| io_failed("write", &manifest_path, &error))?;
        std::fs::write(&main, MAIN_TEXT).map_err(|error| io_failed("write", &main, &error))?;
        Ok(staging)
    }
}

impl Drop for Staging {
    fn drop(&mut self) {
        // A copy left behind is the worst that happens; the next creation removes it.
        let _ = std::fs::remove_dir_all(&self.path);
    }
}

impl NewProject<'_> {
    /// `project.create`: computes the manifest, the main file and the list of the game,
    /// then writes them through `writer`, and prepares the project for git as `settings`
    /// and the request say, through `provider`. Git that does not run is a warning: the
    /// project is made.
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
                .filter(|module| in_new_project(module, self.host, Some(&self.platform)))
                .map(|module| (module.name.clone(), module.default_only_in))
                .collect(),
        };
        let plan = plan_marks(&wanted, &[], self.catalog)?;

        let project = Project {
            root: root.clone(),
            engine_root: self.engine_root.clone(),
            catalog: self.catalog,
            tools: self.tools,
            target: self.target.clone(),
            allocator: self.allocator,
            max_build_variants: self.max_build_variants,
        };
        let mut manifest = GameManifest::new_game(manifest_path.clone(), &name);
        // The catalogue holds every crate a game names: it refuses to be read without one.
        for engine_crate in self.catalog.engine_crates() {
            manifest.add_dependency(
                &engine_crate.name,
                &project.dependency_path(&engine_crate.path),
                OnlyIn::All,
            )?;
        }
        let modules = project
            .take_planned(&mut manifest, &plan)?
            .into_iter()
            .map(|module| (module.name, module.only_in))
            .collect();
        let manifest_text = manifest.to_text();

        // The list, from a copy beside the game: same depth, same paths to the engine.
        let list = {
            let staging = Staging::new(&root, &name, &manifest_text)?;
            Project {
                root: staging.path.clone(),
                ..project.clone()
            }
            .generated_list()?
        };

        writer.replace_file(&manifest_path, manifest_text.as_bytes())?;
        writer.replace_file(&root.join(MAIN_FILE), MAIN_TEXT.as_bytes())?;
        let list_path = project.engine_modules_path();
        writer.replace_file(&list_path, list.text.as_bytes())?;

        let mut warnings = Vec::new();
        let vcs = if self.vcs.unwrap_or(settings.prepare) {
            match vcs_generate(&root, settings, provider, false, writer) {
                Ok(report) => Some(report),
                Err(error) if error.code == codes::PROGRAM_FAILED => {
                    warnings.push(fail(
                        codes::VCS_UNAVAILABLE,
                        &VCS_UNAVAILABLE_TEMPLATE,
                        vec![("reason", text(error.to_string()))],
                    ));
                    None
                }
                Err(error) => return Err(error),
            }
        } else {
            None
        };
        Ok(CreateReport {
            manifest: manifest_path,
            modules,
            list: GenerateReport {
                path: list_path,
                written: true,
                list,
            },
            vcs,
            warnings,
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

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
