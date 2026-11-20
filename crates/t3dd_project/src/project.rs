//! A game project, as the `project.module.*` commands see it: its root, the engine it is
//! built against, the catalogue of that engine's modules, the target it is built for and
//! the allocator it chooses there.

use std::path::{Component, Path, PathBuf};

use t3dd_alloc::AllocatorChoice;
use t3dd_base::EngineError;

use crate::catalog::ModuleCatalog;
use crate::game_manifest::{GameManifest, MANIFEST_FILE};
use crate::programs::{RustTools, TargetFacts};

/// The file of the generated module list, relative to the root of the game.
pub const ENGINE_MODULES_FILE: &str = "src/engine_modules.rs";

/// A game project.
#[derive(Clone, Debug)]
pub struct Project<'a> {
    /// The directory of the game: where its manifest is.
    pub root: PathBuf,
    /// The root of the engine's repository, which the paths of the catalogue are relative
    /// to: a module the game takes is a dependency on the crate at that path.
    pub engine_root: PathBuf,
    /// The catalogue of the engine's modules.
    pub catalog: &'a ModuleCatalog,
    /// The programs of the toolchain.
    pub tools: &'a RustTools,
    /// The target the game is built for (`aarch64-apple-darwin`).
    pub target: String,
    /// The allocator the project chooses for that target (`memory.allocator`).
    pub allocator: AllocatorChoice,
}

impl Project<'_> {
    /// The manifest of the game.
    pub fn manifest_path(&self) -> PathBuf {
        self.root.join(MANIFEST_FILE)
    }

    /// The file of the generated module list.
    pub fn engine_modules_path(&self) -> PathBuf {
        self.root.join(ENGINE_MODULES_FILE)
    }

    /// Reads the manifest of the game.
    pub(crate) fn manifest(&self) -> Result<GameManifest, EngineError> {
        GameManifest::read(&self.root)
    }

    /// What the compiler knows of the target.
    pub(crate) fn target_facts(&self) -> Result<TargetFacts, EngineError> {
        self.tools.target_facts(&self.target, &self.root)
    }

    /// The path the game's manifest writes for the crate at `crate_path` in the engine's
    /// repository: relative to the game when both share a root, so that the project moves
    /// with the engine beside it; whole otherwise.
    pub(crate) fn dependency_path(&self, crate_path: &str) -> String {
        relative_path(&self.root, &self.engine_root.join(crate_path))
    }
}

/// The path from the directory `from` to `to`, with `/` between its parts. Each path is
/// made absolute and its `.` and `..` resolved by their text first; two paths without a
/// common root (two drives) give `to` whole.
pub(crate) fn relative_path(from: &Path, to: &Path) -> String {
    let (from_root, from) = absolute_parts(from);
    let (to_root, to) = absolute_parts(to);
    if from_root != to_root {
        return format!("{to_root}{}", to.join("/"));
    }
    let common = from
        .iter()
        .zip(&to)
        .take_while(|(left, right)| left == right)
        .count();
    let mut parts: Vec<String> = vec![String::from(".."); from.len() - common];
    parts.extend(to[common..].iter().cloned());
    if parts.is_empty() {
        String::from(".")
    } else {
        parts.join("/")
    }
}

/// The root of `path` (its drive and its root separator) and its parts, made absolute
/// against the current directory, with `.` and `..` resolved by their text.
fn absolute_parts(path: &Path) -> (String, Vec<String>) {
    let whole = std::path::absolute(path).unwrap_or_else(|_| path.to_path_buf());
    let mut root = String::new();
    let mut parts: Vec<String> = Vec::new();
    for component in whole.components() {
        match component {
            Component::CurDir => {}
            Component::ParentDir => {
                parts.pop();
            }
            Component::Prefix(prefix) => root.push_str(&prefix.as_os_str().to_string_lossy()),
            Component::RootDir => root.push('/'),
            Component::Normal(part) => parts.push(part.to_string_lossy().into_owned()),
        }
    }
    (root, parts)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn dependency_paths_are_relative() {
        assert_eq!(
            relative_path(
                Path::new("/work/games/rally"),
                Path::new("/work/engine/crates/t3dd_scene")
            ),
            "../../engine/crates/t3dd_scene"
        );
        assert_eq!(
            relative_path(
                Path::new("/work/engine/examples/demo"),
                Path::new("/work/engine/./crates/../crates/t3dd_link")
            ),
            "../../crates/t3dd_link"
        );
        assert_eq!(relative_path(Path::new("/a/b"), Path::new("/a/b")), ".");
    }
}
