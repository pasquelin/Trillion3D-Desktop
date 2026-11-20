//! A game project, as the `project.module.*` commands see it: its root, the engine it is
//! built against, the catalogue of that engine's modules, the target it is built for, the
//! allocator it chooses there, and how many build marks its list may hold.

use std::ffi::OsString;
use std::path::{Component, Path, PathBuf};

use t3dd_alloc::AllocatorChoice;
use t3dd_base::EngineError;

use crate::catalog::ModuleCatalog;
use crate::game_manifest::{GameManifest, MANIFEST_FILE};
use crate::programs::{RustTools, TargetFacts};

/// The file of the generated module list, relative to the root of the game.
pub const ENGINE_MODULES_FILE: &str = "src/engine_modules.rs";

/// The default of `project.build_mark.max_variants`: the most sets of a game's features
/// that change its graph the generated list holds a build mark for (amendment 14).
pub const DEFAULT_MAX_BUILD_VARIANTS: u32 = 64;

/// The lowest value of `project.build_mark.max_variants`: one, a game without options.
pub const MAX_BUILD_VARIANTS_LOWEST: u32 = 1;

/// The highest value of `project.build_mark.max_variants`.
pub const MAX_BUILD_VARIANTS_HIGHEST: u32 = 4096;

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
    /// The target the game is built for (`aarch64-apple-darwin`), or the path of a file of
    /// target specification.
    pub target: String,
    /// The allocator the project chooses for that target (`memory.allocator`).
    pub allocator: AllocatorChoice,
    /// `project.build_mark.max_variants`, brought within its bounds where it is read.
    pub max_build_variants: u32,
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

    /// The most build marks the list may hold, within the bounds of its setting.
    pub(crate) fn build_variants_limit(&self) -> usize {
        let limit = self
            .max_build_variants
            .clamp(MAX_BUILD_VARIANTS_LOWEST, MAX_BUILD_VARIANTS_HIGHEST);
        usize::try_from(limit).unwrap_or(usize::MAX)
    }

    /// The path the game's manifest writes for the crate at `crate_path` in the engine's
    /// repository: relative to the game when both share a root, so that the project moves
    /// with the engine beside it; whole otherwise.
    pub(crate) fn dependency_path(&self, crate_path: &str) -> String {
        relative_path(&self.root, &self.engine_root.join(crate_path))
    }
}

/// The path from the directory `from` to `to`, with `/` between its parts. Each path is
/// made whole, the links of its longest existing part followed, and the `.` and `..` of the
/// rest resolved by their text; two paths without a common root (two drives) give `to`
/// whole.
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
    parts.extend(to.into_iter().skip(common));
    if parts.is_empty() {
        String::from(".")
    } else {
        parts.join("/")
    }
}

/// `path` made whole, with the links of its longest existing part followed: a project made
/// in a directory that does not exist yet still meets the engine on the same real path.
fn resolved(path: &Path) -> PathBuf {
    let whole = std::path::absolute(path).unwrap_or_else(|_| path.to_path_buf());
    let mut existing = whole.as_path();
    let mut rest: Vec<OsString> = Vec::new();
    loop {
        if let Ok(real) = existing.canonicalize() {
            let mut out = real;
            for part in rest.iter().rev() {
                out.push(part);
            }
            return out;
        }
        match (existing.parent(), existing.file_name()) {
            (Some(parent), Some(name)) => {
                rest.push(name.to_owned());
                existing = parent;
            }
            _ => return whole,
        }
    }
}

/// The root of `path` (its drive and its root separator) and its parts, after
/// [`resolved`], with `.` and `..` resolved by their text.
fn absolute_parts(path: &Path) -> (String, Vec<String>) {
    let whole = resolved(path);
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

    #[cfg(unix)]
    #[test]
    fn dependency_paths_follow_links() -> Result<(), Box<dyn std::error::Error>> {
        let directory =
            std::env::temp_dir().join(format!("t3dd-project-links-{}", std::process::id()));
        let real = directory.join("real");
        std::fs::create_dir_all(real.join("games"))?;
        std::fs::create_dir_all(real.join("engine"))?;
        let games = directory.join("games-link");
        if games.exists() {
            std::fs::remove_file(&games)?;
        }
        std::os::unix::fs::symlink(real.join("games"), &games)?;
        // The game is reached through a link, and is not made yet: its `..` is the real
        // parent of the link's target, not the directory of the link.
        let found = relative_path(&games.join("rally"), &real.join("engine"));
        std::fs::remove_dir_all(&directory)?;
        assert_eq!(found, "../../engine");
        Ok(())
    }
}
