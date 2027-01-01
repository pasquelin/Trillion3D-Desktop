//! The files that hold the settings and the kept copies: a call that writes at a path its caller
//! gives waits for a person when that path reaches one of them, unless the caller holds the scope
//! `admin` (`docs/specs/P1-coeur-du-moteur/007-commandes-et-pilotage/006-commandes-securite.md` §3.9.2).
//!
//! The host makes the guard once, before any thread of the engine, and publishes it with its
//! registry. At the gate, the guard compares texts alone: no disk read, no lock, no allocation.

use std::path::{Component, Path, PathBuf};

use crate::context::published;
use crate::decl::Effect;
use crate::endpoint::Grants;
use crate::error::CommandError;
use crate::persist::{StoragePath, StorageRoot};
use crate::registry::Registry;

/// Fixed (structure): the roots kept whole: the files of the user, the copies, the checkpoints.
pub(crate) const KEPT_ROOTS: [StorageRoot; 3] = [
    StorageRoot::User,
    StorageRoot::Backup,
    StorageRoot::Checkpoint,
];

/// Fixed (structure): what is kept in the folder of a project: the file of its settings, and the
/// folder of its platforms.
pub(crate) const KEPT_IN_PROJECT: [&str; 2] = ["settings/project.toml", "settings/platforms"];

/// The files a caller without the scope `admin` never writes by their path alone.
#[derive(Clone, Debug, Default)]
pub struct FilesGuard {
    /// Each path kept, with everything under it; none: the whole root.
    kept: Vec<(StorageRoot, Option<String>)>,
    /// Whether every path is kept: the folder of a root could not be told.
    every: bool,
}

impl FilesGuard {
    /// The guard of a host whose roots are `roots` and which read its settings from `files` too.
    ///
    /// Two roots may share a folder (the working folder is often the one of the project): each
    /// path kept is carried over to every root that reaches it, on the real folders, links
    /// followed. Reads the disk: made once, at the start. A folder that cannot be told keeps every
    /// path: a confirmation too many, never one less.
    pub fn of(roots: &[(StorageRoot, PathBuf)], files: &[StoragePath]) -> Self {
        let mut kept: Vec<(StorageRoot, Option<String>)> =
            KEPT_ROOTS.into_iter().map(|root| (root, None)).collect();
        kept.extend(KEPT_IN_PROJECT.map(|path| (StorageRoot::Project, Some(path.to_owned()))));
        kept.extend(
            files
                .iter()
                .map(|file| (file.root, Some(file.relative.clone()))),
        );
        let mut places = Vec::new();
        for (root, below) in &kept {
            for (_, folder) in roots.iter().filter(|(given, _)| given == root) {
                let named = below
                    .as_deref()
                    .map_or_else(|| folder.clone(), |below| folder.join(below));
                // The place its name says, and the one its links lead to.
                let (Some(folder), Some(led)) = (place_of(folder), place_of(&named)) else {
                    return Self::of_every_path();
                };
                if let Some(below) = below {
                    places.push(folder.join(below));
                }
                places.push(led);
            }
        }
        for (root, folder) in roots {
            let Some(folder) = place_of(folder) else {
                return Self::of_every_path();
            };
            for place in &places {
                if let Some(below) = below(place, &folder) {
                    kept.push((*root, Some(below).filter(|below| !below.is_empty())));
                } else if reaches(&folder, place) {
                    kept.push((*root, None));
                }
            }
        }
        kept.sort_unstable();
        kept.dedup();
        Self { kept, every: false }
    }

    /// The guard that keeps every path.
    fn of_every_path() -> Self {
        t3dd_journal::journal!(
            warn,
            crate::codes::CHANNEL,
            "a folder of the host cannot be told: every file written at a path waits for a person, unless its caller holds the scope admin"
        );
        Self {
            kept: Vec::new(),
            every: true,
        }
    }

    /// Whether `path` reaches a file kept: itself, or anything under it.
    pub fn keeps(&self, path: &StoragePath) -> bool {
        self.every
            || self.kept.iter().any(|(root, below)| {
                *root == path.root
                    && below
                        .as_deref()
                        .is_none_or(|below| all_reached(path.relative.split('/'), below.split('/')))
            })
    }
}

/// The check of the gate for a call of the class `effect` that writes at `path`: whether it waits
/// for a person. Its class as the caller holds it; then, without the scope `admin`, a file the
/// guard keeps. A host that published no guard keeps every path.
pub fn write_waits(
    registry: &Registry,
    effect: Effect,
    path: &StoragePath,
    grants: Grants,
) -> Result<bool, CommandError> {
    let waits = registry.admit_class(effect, grants)?;
    Ok(waits
        || !grants.admin()
            && published::<FilesGuard>(registry).is_none_or(|guard| guard.keeps(path)))
}

/// [`write_waits`] for the path `text` as a caller writes it: `root:relative`, or a path of the
/// project. A text that is no path waits for its class alone: the command refuses it.
pub fn write_waits_at(
    registry: &Registry,
    effect: Effect,
    text: &str,
    grants: Grants,
) -> Result<bool, CommandError> {
    match StoragePath::parse(text).or_else(|| StoragePath::new(StorageRoot::Project, text)) {
        Some(path) => write_waits(registry, effect, &path, grants),
        None => registry.admit_class(effect, grants),
    }
}

/// Whether the segments `path` go through every segment of `kept`, in order.
fn all_reached<'p>(
    mut path: impl Iterator<Item = &'p str>,
    mut kept: impl Iterator<Item = &'p str>,
) -> bool {
    kept.all(|kept| path.next().is_some_and(|given| same_name(given, kept)))
}

/// Whether the name `given` may name the file `kept` on some disk. In doubt, it does: a name with
/// a letter out of ASCII (each disk folds and composes them its way), and a short name of Windows
/// (`PROJEC~1.TOM`). Otherwise the case is ignored, and so are the dots and the spaces at the end,
/// which Windows drops.
fn same_name(given: &str, kept: &str) -> bool {
    let (given, kept) = (
        given.trim_end_matches(['.', ' ']),
        kept.trim_end_matches(['.', ' ']),
    );
    !given.is_ascii() || !kept.is_ascii() || given.contains('~') || given.eq_ignore_ascii_case(kept)
}

/// Whether the place `path` is `kept` or lies under it, by the rule of the names.
pub(crate) fn reaches(path: &Path, kept: &Path) -> bool {
    below(path, kept).is_some()
}

/// The path of `place` under `folder`, `/`-separated, empty for `folder` itself; none out of it.
fn below(place: &Path, folder: &Path) -> Option<String> {
    let mut names = place.components();
    for kept in folder.components() {
        let same = match (names.next()?, kept) {
            (Component::Normal(given), Component::Normal(kept)) => {
                same_name(&given.to_string_lossy(), &kept.to_string_lossy())
            }
            (given, kept) => given.as_os_str().eq_ignore_ascii_case(kept.as_os_str()),
        };
        if !same {
            return None;
        }
    }
    let below: Vec<_> = names
        .map(|name| name.as_os_str().to_string_lossy())
        .collect();
    Some(below.join("/"))
}

#[cfg(not(target_family = "wasm"))]
use crate::persist::place_of;

/// A page has no folder and no link: a path is its own place.
#[cfg(target_family = "wasm")]
fn place_of(path: &Path) -> Option<PathBuf> {
    Some(path.to_path_buf())
}

#[cfg(test)]
mod tests {
    use super::*;

    use t3dd_base::test_support::{Outcome, TestFolder};

    /// A path written as a caller writes it.
    fn path(text: &str) -> Result<StoragePath, String> {
        StoragePath::parse(text).ok_or_else(|| format!("no path: {text}"))
    }

    /// A project in the working folder, the files of the user beside it.
    fn folders(name: &str) -> Result<(TestFolder, Vec<(StorageRoot, PathBuf)>), std::io::Error> {
        let folder = TestFolder::new(name);
        let project = folder.path().join("work/game");
        std::fs::create_dir_all(project.join("settings/platforms"))?;
        std::fs::create_dir_all(folder.path().join("home"))?;
        let roots = vec![
            (StorageRoot::Project, project),
            (StorageRoot::Local, folder.path().join("work")),
            (StorageRoot::User, folder.path().join("home")),
        ];
        Ok((folder, roots))
    }

    /// Every writing of a name that some disk takes for the file kept is kept; another is not.
    #[test]
    fn the_names_rule_never_misses_a_kept_file() -> Outcome {
        let (_folder, roots) = folders("t3dd-guard-names")?;
        let guard = FilesGuard::of(&roots, &[path("local:mine/launch.toml")?]);
        for kept in [
            "project:settings/project.toml",
            "project:Settings/PROJECT.toml",
            "project:settings/project.toml. .",
            "project:settings /project.toml",
            "project:settings/PROJEC~1.TOM",
            "project:SETTIN~1/project.toml",
            "project:\u{17f}ettings/project.toml",
            "project:settings/platforms/mac.toml",
            "project:settings/Platforms/deep/mac.toml",
            "user:settings.json",
            "user:anything/at/all",
            "backup:x",
            "checkpoint:x",
            "local:mine/launch.toml",
            "local:Mine/Launch.toml",
        ] {
            assert!(guard.keeps(&path(kept)?), "{kept}");
        }
        for free in [
            "project:settings/profiles/a.toml",
            "project:settings/project.toml.bak",
            "project:settings.toml",
            "project:levels/project.toml",
            "local:mine/other.toml",
        ] {
            assert!(!guard.keeps(&path(free)?), "{free}");
        }
        Ok(())
    }

    /// A root that reaches the folder of another keeps its files too, a link followed.
    #[test]
    fn the_guard_follows_the_real_folders_of_the_roots() -> Outcome {
        let (folder, mut roots) = folders("t3dd-guard-roots")?;
        let guard = FilesGuard::of(&roots, &[]);
        assert!(guard.keeps(&path("local:game/settings/project.toml")?));
        assert!(guard.keeps(&path("local:GAME/settings/platforms/mac.toml")?));
        assert!(!guard.keeps(&path("local:settings/project.toml")?));
        // The working folder in the folder of the user: all of it is kept.
        roots[1].1 = folder.path().join("home/deep");
        assert!(FilesGuard::of(&roots, &[]).keeps(&path("local:anything")?));
        #[cfg(unix)]
        {
            let link = folder.path().join("link");
            std::os::unix::fs::symlink(folder.path().join("work/game"), &link)?;
            roots[1].1 = link;
            let guard = FilesGuard::of(&roots, &[]);
            assert!(guard.keeps(&path("local:settings/project.toml")?));
            assert!(!guard.keeps(&path("local:notes.txt")?));
        }
        Ok(())
    }
}
