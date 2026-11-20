//! `project.module.suggest`: an engine that helps its author, both ways
//! (docs/design/core.md §3.10, §3.12): a taken module that serves nothing (no scene names a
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
use crate::error::io_failed;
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

/// What `project.module.suggest` advises.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct SuggestReport {
    /// The advice, in a fixed order: unused, missing, not generated, then default absent;
    /// each by module name.
    pub suggestions: Vec<Suggestion>,
    /// The scene files read; none when no reader of scenes was given.
    pub scenes_read: Vec<PathBuf>,
}

impl Project<'_> {
    /// The advice drawn from the files of the project alone, without running Cargo: what
    /// the scenes need, and the modules a new project takes.
    pub fn file_suggestions(
        &self,
        scenes: Option<&dyn SceneTypeScanner>,
    ) -> Result<SuggestReport, EngineError> {
        let manifest = self.manifest()?;
        let taken: BTreeSet<String> = manifest
            .taken(self.catalog)
            .into_iter()
            .map(|module| module.name)
            .collect();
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
            for module in &self.catalog.modules {
                if taken.contains(&module.name)
                    && !module.provides.is_empty()
                    && !module
                        .provides
                        .iter()
                        .any(|provided| used.contains_key(provided))
                {
                    suggestions.push(Suggestion::Unused {
                        module: module.name.clone(),
                        provided: module.provides.clone(),
                    });
                }
            }
            let mut missing: Vec<(String, String, PathBuf)> = Vec::new();
            for (type_name, scene) in &used {
                let provided_by_taken = self.catalog.modules.iter().any(|module| {
                    taken.contains(&module.name) && module.provides.contains(type_name)
                });
                if provided_by_taken {
                    continue;
                }
                if let Some(module) = self
                    .catalog
                    .modules
                    .iter()
                    .find(|module| module.provides.contains(type_name))
                {
                    missing.push((module.name.clone(), type_name.clone(), (*scene).clone()));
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
        for module in &self.catalog.modules {
            if module.active_by_default
                && module.hosts.contains(&HostKind::Game)
                && !taken.contains(&module.name)
            {
                suggestions.push(Suggestion::DefaultAbsent {
                    module: module.name.clone(),
                });
            }
        }
        Ok(SuggestReport {
            suggestions,
            scenes_read,
        })
    }

    /// `project.module.suggest`: the advice of [`Project::file_suggestions`], and the
    /// modules the game links that the generated list does not hold, which asks Cargo.
    pub fn suggest(
        &self,
        scenes: Option<&dyn SceneTypeScanner>,
    ) -> Result<SuggestReport, EngineError> {
        let mut report = self.file_suggestions(scenes)?;
        let fresh = self.generated_list()?;
        let listed = listed_modules(&self.engine_modules_path())?;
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

/// The modules the generated list at `path` holds: those of its build marks. None when the
/// list is not there.
pub(crate) fn listed_modules(path: &Path) -> Result<BTreeSet<String>, EngineError> {
    let bytes = match std::fs::read(path) {
        Ok(bytes) => bytes,
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => return Ok(BTreeSet::new()),
        Err(error) => return Err(io_failed("read", path, &error)),
    };
    Ok(BuildMarkText::find_all(&bytes)
        .into_iter()
        .flat_map(|mark| mark.modules)
        .collect())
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
        for entry in entries {
            let entry = entry.map_err(|error| io_failed("read", &directory, &error))?;
            let path = entry.path();
            let name = entry.file_name().to_string_lossy().into_owned();
            let kind = entry
                .file_type()
                .map_err(|error| io_failed("read", &path, &error))?;
            if kind.is_dir() {
                if name.starts_with('.') || (directory == root && name == BUILD_DIRECTORY) {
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
