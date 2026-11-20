//! `project.create`: a new game, whose manifest takes the modules a new project takes for
//! its host and its system (`active-by-default`), each with its default mark, and what they
//! require; its generated list; and, unless `project.vcs.prepare` is off or the command says
//! otherwise, its preparation for git (docs/design/core.md §3.2, §3.6 point 5, §3.15).

use std::path::PathBuf;

use t3dd_alloc::AllocatorChoice;
use t3dd_base::{EngineError, HostKind, MessageTemplate};

use crate::catalog::{CatalogModule, ModuleCatalog};
use crate::changes::plan_marks;
use crate::codes;
use crate::error::{fail, path, text};
use crate::game_manifest::{GameManifest, MANIFEST_FILE};
use crate::generate::GenerateReport;
use crate::only_in::OnlyIn;
use crate::programs::RustTools;
use crate::project::Project;
use crate::vcs::{VcsGenerateReport, VcsSettings, VersionProvider, vcs_generate};
use crate::writer::ProjectWriter;

/// The main file of a new game, relative to its root.
pub const MAIN_FILE: &str = "src/main.rs";

/// The main file of a new game: it starts the engine with the generated list.
const MAIN_TEXT: &str = "//! The game.

mod engine_modules;

fn main() -> Result<(), t3dd_base::EngineError> {
    let mut engine = t3dd_engine::EngineBuilder::new(
        t3dd_base::HostKind::Game,
        t3dd_base::HostProfile::Development,
    )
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
}

static EXISTS_TEMPLATE: MessageTemplate = MessageTemplate::checked(
    "a project already exists at {path}",
    &["path"],
    Some("choose an empty directory"),
    None,
);

static NAME_TEMPLATE: MessageTemplate = MessageTemplate::checked(
    "{name} cannot name a game: a name is ASCII letters, digits, `-` and `_`, and does not start with a digit",
    &["name"],
    None,
    None,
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

impl NewProject<'_> {
    /// `project.create`: writes the manifest and the main file of the game through
    /// `writer`, generates its list, and prepares it for git as `settings` and the request
    /// say, through `provider`.
    pub fn create(
        &self,
        settings: &VcsSettings,
        provider: &dyn VersionProvider,
        writer: &mut dyn ProjectWriter,
    ) -> Result<CreateReport, EngineError> {
        let manifest_path = self.path.join(MANIFEST_FILE);
        if manifest_path.exists() {
            return Err(fail(
                codes::ALREADY_EXISTS,
                &EXISTS_TEMPLATE,
                vec![("path", path(&self.path))],
            ));
        }
        let name = self
            .path
            .file_name()
            .map(|name| name.to_string_lossy().into_owned())
            .unwrap_or_default();
        if !is_package_name(&name) {
            return Err(fail(
                codes::NAME_INVALID,
                &NAME_TEMPLATE,
                vec![("name", text(format!("`{name}`")))],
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
                .modules
                .iter()
                .filter(|module| in_new_project(module, self.host, Some(&self.platform)))
                .map(|module| (module.name.clone(), module.default_only_in))
                .collect(),
        };
        let plan = plan_marks(&wanted, &[], self.catalog)?;

        let project = Project {
            root: self.path.clone(),
            engine_root: self.engine_root.clone(),
            catalog: self.catalog,
            tools: self.tools,
            target: self.target.clone(),
            allocator: self.allocator,
        };
        let mut manifest = GameManifest::new_game(manifest_path.clone(), &name);
        // The catalogue holds every crate a game names: it refuses to be read without one.
        for engine_crate in &self.catalog.engine_crates {
            manifest.add_dependency(
                &engine_crate.name,
                &project.dependency_path(&engine_crate.path),
                OnlyIn::All,
            )?;
        }
        let modules = project.take_planned(&mut manifest, &plan)?;
        writer.replace_file(&manifest_path, manifest.to_text().as_bytes())?;
        writer.replace_file(&self.path.join(MAIN_FILE), MAIN_TEXT.as_bytes())?;
        let list = project.generate(writer)?;

        let vcs = if self.vcs.unwrap_or(settings.prepare) {
            Some(vcs_generate(&self.path, settings, provider, false, writer)?)
        } else {
            None
        };
        Ok(CreateReport {
            manifest: manifest_path,
            modules,
            list,
            vcs,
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
