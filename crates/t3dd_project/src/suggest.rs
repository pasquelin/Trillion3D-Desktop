//! `project.module.suggest`: an engine that helps its author, both ways
//! (docs/specs/P1-coeur-du-moteur/001-socle-du-moteur-et-reglages/006-core-demarrage-allumage-entretien-arr.md §3.10, §3.12): a taken module that serves nothing (no scene names a
//! type it provides; the network module of a game that uses none of its types among them),
//! a module that a scene needs and the project does not take, a module dependency added by
//! hand without the list generated again, and, apart and for information only, the modules
//! a new project takes that this one does not.
//!
//! The types a scene names are read by the scene module's reader of block headers, which
//! the `t3dd` tool gives here: this crate reads the bytes of each scene file and passes them.

use std::collections::{BTreeMap, BTreeSet};
use std::path::{Path, PathBuf};

use t3dd_base::{EngineError, HostKind};

use crate::build_mark::BuildMarkText;
use crate::catalog::ModuleCatalog;
use crate::create::in_new_project;
use crate::error::{io_failed, read_optional_bytes};
use crate::game_manifest::TakenModule;
use crate::project::Project;

/// What a scene file ends with.
const SCENE_FILE_SUFFIX: &str = ".scene.toml";

/// What a scene directory ends with: every TOML file under it is a part of the scene.
const SCENE_DIRECTORY_SUFFIX: &str = ".scene";

/// The extension of a part of a scene directory.
const TOML_EXTENSION: &str = "toml";

/// The directory Cargo builds into, beside the manifest: nothing of the project's own is
/// there.
const BUILD_DIRECTORY: &str = "target";

/// Reads the types a scene file names, from its bytes, without decoding its values.
pub trait SceneTypeScanner {
    /// The names of the component types the scene file `bytes` names.
    fn types_used(&self, bytes: &[u8]) -> Result<Vec<String>, EngineError>;
}

/// One piece of advice.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Suggestion {
    /// A taken module that no scene of the project needs: it can be left.
    Unused {
        /// The module.
        module: String,
        /// Why: the types it provides, which no scene names.
        provided: Vec<String>,
    },
    /// A scene names a type that no taken module provides and a module of the engine does.
    Missing {
        /// The module that provides it.
        module: String,
        /// The type.
        type_name: String,
        /// The first scene that names it.
        scene: PathBuf,
    },
    /// A module the game links that the generated list does not hold: its dependency was
    /// added by hand, and the list was not generated again.
    NotGenerated {
        /// The module.
        module: String,
    },
    /// For information: a module a new project takes, which this one does not (it may have
    /// come after the project was made).
    DefaultAbsent {
        /// The module.
        module: String,
    },
}

impl Suggestion {
    /// The module it names.
    pub fn module(&self) -> &str {
        match self {
            Self::Unused { module, .. }
            | Self::Missing { module, .. }
            | Self::NotGenerated { module }
            | Self::DefaultAbsent { module } => module,
        }
    }
}

/// What `project.module.suggest` advises.
#[derive(Clone, Debug, PartialEq)]
pub struct SuggestReport {
    /// The advice, in a fixed order: unused, missing, not generated, then default absent;
    /// each by module name.
    pub suggestions: Vec<Suggestion>,
    /// The scene files read; none when no reader of scenes was given.
    pub scenes_read: Vec<PathBuf>,
    /// The refusal of the module table of the game's manifest, when it is wrong: the advice
    /// is then drawn from the engine's modules alone, which a wrong table never hides.
    pub game_refused: Option<EngineError>,
}

impl Project<'_> {
    /// The advice drawn from the files of the project alone, without running Cargo: what
    /// the scenes need, and the modules a new project takes. A wrong module table of the
    /// game's manifest does not keep the advice back: its refusal is given beside it.
    pub fn file_suggestions(
        &self,
        scenes: Option<&dyn SceneTypeScanner>,
    ) -> Result<SuggestReport, EngineError> {
        let platform = &self.target_facts()?.os;
        let ((_, catalog, taken), game_refused) = self.game_and_taken_or_engine(&self.manifest()?);
        let report = self.suggestions_for(&taken, &catalog, scenes, platform)?;
        Ok(SuggestReport {
            game_refused,
            ..report
        })
    }

    /// [`Project::file_suggestions`], for the modules `taken` that the caller has read
    /// from the manifest already, in the order of their names, the game's own module among
    /// them, with `catalog`, which holds it, on the system `platform` of the project's
    /// target.
    pub(crate) fn suggestions_for(
        &self,
        taken: &[TakenModule],
        catalog: &ModuleCatalog,
        scenes: Option<&dyn SceneTypeScanner>,
        platform: &str,
    ) -> Result<SuggestReport, EngineError> {
        let is_taken = |name: &str| {
            taken
                .binary_search_by(|kept| kept.name.as_str().cmp(name))
                .is_ok()
        };
        let mut suggestions = Vec::new();
        let mut scenes_read = Vec::new();
        if let Some(scanner) = scenes {
            scenes_read = scene_files(&self.root)?;
            // Each type named, with the first scene that names it.
            let mut used: BTreeMap<String, &PathBuf> = BTreeMap::new();
            for scene in &scenes_read {
                let bytes =
                    std::fs::read(scene).map_err(|error| io_failed("read", scene, &error))?;
                for type_name in scanner.types_used(&bytes)? {
                    used.entry(type_name).or_insert(scene);
                }
            }
            // One pass over the taken modules: those that serve no scene, and the types
            // that no taken module provides.
            let mut unprovided: BTreeMap<&str, &PathBuf> = used
                .iter()
                .map(|(type_name, scene)| (type_name.as_str(), *scene))
                .collect();
            for module in catalog.modules() {
                if !is_taken(&module.name) {
                    continue;
                }
                let mut serves = false;
                for provided in &module.provides {
                    serves |= used.contains_key(provided);
                    unprovided.remove(provided.as_str());
                }
                // Without a scene, nothing says a module serves none. The game's own module,
                // which no command leaves, provides its types and is never advised away.
                if !module.provides.is_empty()
                    && !serves
                    && !scenes_read.is_empty()
                    && self.catalog.module(&module.name).is_some()
                {
                    suggestions.push(Suggestion::Unused {
                        module: module.name.clone(),
                        provided: module.provides.clone(),
                    });
                }
            }
            let mut missing: Vec<(String, String, PathBuf)> = Vec::new();
            for (type_name, scene) in unprovided {
                if let Some(module) = catalog
                    .modules()
                    .iter()
                    .find(|module| module.provides.iter().any(|provided| provided == type_name))
                {
                    missing.push((module.name.clone(), type_name.to_owned(), scene.clone()));
                }
            }
            missing.sort();
            suggestions.extend(missing.into_iter().map(|(module, type_name, scene)| {
                Suggestion::Missing {
                    module,
                    type_name,
                    scene,
                }
            }));
        }
        for module in catalog.modules() {
            if in_new_project(module, HostKind::Game, platform) && !is_taken(&module.name) {
                suggestions.push(Suggestion::DefaultAbsent {
                    module: module.name.clone(),
                });
            }
        }
        Ok(SuggestReport {
            suggestions,
            scenes_read,
            game_refused: None,
        })
    }

    /// `project.module.suggest`: the advice of [`Project::file_suggestions`], and the
    /// modules the game links that the generated list does not hold, which asks Cargo.
    pub fn suggest(
        &self,
        scenes: Option<&dyn SceneTypeScanner>,
    ) -> Result<SuggestReport, EngineError> {
        // The list reads the facts of the target, which the project keeps: they are read
        // once. The game's manifest is read once, for the list and for the advice.
        let (game, catalog, taken) = self.game_and_taken(&self.manifest()?)?;
        let fresh = self.generated_list_from(game.as_ref(), &catalog)?;
        let platform = &self.target_facts()?.os;
        let mut report = self.suggestions_for(&taken, &catalog, scenes, platform)?;
        let listed = read_optional_bytes(&self.engine_modules_path())?
            .as_deref()
            .map(listed_in)
            .unwrap_or_default();
        let not_generated: Vec<Suggestion> = fresh
            .modules
            .iter()
            .filter(|module| !listed.contains(&module.name))
            .map(|module| Suggestion::NotGenerated {
                module: module.name.clone(),
            })
            .collect();
        let at = report
            .suggestions
            .iter()
            .position(|suggestion| matches!(suggestion, Suggestion::DefaultAbsent { .. }))
            .unwrap_or(report.suggestions.len());
        report.suggestions.splice(at..at, not_generated);
        Ok(report)
    }
}

/// The modules the generated list `bytes` holds: those of its build marks.
pub(crate) fn listed_in(bytes: &[u8]) -> BTreeSet<String> {
    BuildMarkText::find_all(bytes)
        .into_iter()
        .flat_map(|mark| mark.modules)
        .collect()
}

/// The scene files under `root`, in the order of their paths: `*.scene.toml`, and every
/// TOML file under a `*.scene` directory. Hidden directories and the build directory are
/// not read.
pub(crate) fn scene_files(root: &Path) -> Result<Vec<PathBuf>, EngineError> {
    let mut found = Vec::new();
    let mut pending = vec![(root.to_path_buf(), false)];
    while let Some((directory, in_scene)) = pending.pop() {
        let entries =
            std::fs::read_dir(&directory).map_err(|error| io_failed("read", &directory, &error))?;
        let at_root = directory == root;
        for entry in entries {
            let entry = entry.map_err(|error| io_failed("read", &directory, &error))?;
            let path = entry.path();
            let file_name = entry.file_name();
            let name = file_name.to_string_lossy();
            let kind = entry
                .file_type()
                .map_err(|error| io_failed("read", &path, &error))?;
            if kind.is_dir() {
                if name.starts_with('.') || (at_root && name == BUILD_DIRECTORY) {
                    continue;
                }
                pending.push((path, in_scene || name.ends_with(SCENE_DIRECTORY_SUFFIX)));
            } else if name.ends_with(SCENE_FILE_SUFFIX)
                || (in_scene
                    && path
                        .extension()
                        .is_some_and(|extension| extension == TOML_EXTENSION))
            {
                found.push(path);
            }
        }
    }
    found.sort();
    Ok(found)
}
