//! A game project, as the `project.module.*` commands see it: its root, the engine it is
//! built against, the catalogue of that engine's modules, the target it is built for, the
//! allocator it chooses there, how many build marks its list may hold and the blocks its
//! binaries are read by.

use std::ffi::OsString;
use std::path::{Component, MAIN_SEPARATOR_STR, Path, PathBuf, Prefix};
use std::sync::OnceLock;

use t3dd_alloc::AllocatorChoice;
use t3dd_alloc::settings::DEFAULT_ALLOCATOR;
use t3dd_base::EngineError;

use crate::catalog::ModuleCatalog;
use crate::game_manifest::{GameManifest, MANIFEST_FILE};
use crate::programs::{RustTools, TargetFacts, whole_target};
use crate::settings::ProjectSettings;

/// The file of the generated module list, relative to the root of the game.
pub const ENGINE_MODULES_FILE: &str = "src/engine_modules.rs";

/// A game project.
#[derive(Debug)]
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
    /// The allocator the project chooses for its target (`memory.allocator`).
    pub allocator: AllocatorChoice,
    /// The settings `project.build_mark.*`, `project.presence.*` and `project.create.*`,
    /// checked against their declarations by [`Project::new`].
    pub(crate) settings: ProjectSettings,
    /// The target the game is built for: a triple, or the whole path of a file of target
    /// specification.
    pub(crate) target: String,
    /// What the compiler says of the target, read once, at its first need, with the
    /// toolchain the root pins: the module window asks it at each opening.
    pub(crate) facts: OnceLock<TargetFacts>,
    /// The directory Cargo and the compiler run from, whose toolchain and configuration
    /// they read; the root when none. A copy of a new game made elsewhere runs from the
    /// game's place.
    pub(crate) run_from: Option<PathBuf>,
}

impl Clone for Project<'_> {
    /// A copy, which reads the facts of its target again: it is made to be given another
    /// root, other programs or another target.
    fn clone(&self) -> Self {
        Self {
            root: self.root.clone(),
            engine_root: self.engine_root.clone(),
            catalog: self.catalog,
            tools: self.tools,
            allocator: self.allocator,
            settings: self.settings,
            target: self.target.clone(),
            facts: OnceLock::new(),
            run_from: self.run_from.clone(),
        }
    }
}

impl<'a> Project<'a> {
    /// The project of the game at `root`, built against the engine at `engine_root`, for
    /// `target` (a triple, or a file of target specification, read from the current
    /// directory as `root` is), with the default of `memory.allocator` and the values
    /// `settings`. A value of `settings` out of the range of its declaration is refused,
    /// naming the setting and its range.
    pub fn new(
        root: PathBuf,
        engine_root: PathBuf,
        catalog: &'a ModuleCatalog,
        tools: &'a RustTools,
        target: &str,
        settings: &ProjectSettings,
    ) -> Result<Self, EngineError> {
        settings.check()?;
        Ok(Self {
            root,
            engine_root,
            catalog,
            tools,
            allocator: DEFAULT_ALLOCATOR,
            settings: *settings,
            target: whole_target(target)?,
            facts: OnceLock::new(),
            run_from: None,
        })
    }

    /// The same project, built for `target`.
    pub fn with_target(&self, target: &str) -> Result<Self, EngineError> {
        Ok(Self {
            target: whole_target(target)?,
            ..self.clone()
        })
    }
}

impl Project<'_> {
    /// The target the game is built for, as Cargo and the compiler take it.
    pub fn target(&self) -> &str {
        &self.target
    }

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

    /// The directory Cargo and the compiler run from.
    pub(crate) fn program_directory(&self) -> &Path {
        self.run_from.as_deref().unwrap_or(&self.root)
    }

    /// What the compiler knows of the target, read once.
    pub(crate) fn target_facts(&self) -> Result<&TargetFacts, EngineError> {
        if let Some(facts) = self.facts.get() {
            return Ok(facts);
        }
        let facts = self
            .tools
            .target_facts(&self.target, self.program_directory())?;
        Ok(self.facts.get_or_init(|| facts))
    }

    /// The most build marks the list may hold (`project.build_mark.max_variants`, checked
    /// when the project was made).
    pub(crate) fn build_variants_limit(&self) -> usize {
        usize::try_from(self.settings.build_mark.max_variants).unwrap_or(usize::MAX)
    }

    /// The size of the blocks a binary is read by (`project.presence.read_block_bytes`,
    /// checked when the project was made).
    pub(crate) fn read_block_bytes(&self) -> usize {
        usize::try_from(self.settings.presence.read_block_bytes).unwrap_or(usize::MAX)
    }

    /// How many times a creation opens its lock file again
    /// (`project.create.lock_reopen_tries`, checked when the project was made).
    pub(crate) fn lock_reopen_tries(&self) -> u32 {
        self.settings.create.lock_reopen_tries
    }

    /// The path the game's manifest writes for the crate at `crate_path` in the engine's
    /// repository: relative to the game when both share a root, so that the project moves
    /// with the engine beside it; whole otherwise.
    pub(crate) fn dependency_path(&self, crate_path: &str) -> String {
        relative_path(&self.root, &self.engine_root.join(crate_path))
    }

    /// The whole path of the crate at `crate_path` in the engine's repository, for a copy
    /// of the game made elsewhere than beside it.
    pub(crate) fn whole_dependency_path(&self, crate_path: &str) -> String {
        whole_path(&self.engine_root.join(crate_path))
    }
}

/// The path from the directory `from` to `to`, with `/` between its parts. Each path is
/// made whole, the links of its longest existing part followed, and the `.` and `..` of the
/// rest resolved; two paths without a common root (two drives) give `to` whole, with the
/// separators of the system.
pub(crate) fn relative_path(from: &Path, to: &Path) -> String {
    let (from_root, from) = absolute_parts(from);
    let (to_root, to) = absolute_parts(to);
    if from_root != to_root {
        return joined_whole(&to_root, &to);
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

/// `path` whole, resolved as [`relative_path`] resolves it, with the separators of the
/// system.
fn whole_path(path: &Path) -> String {
    let (root, parts) = absolute_parts(path);
    joined_whole(&root, &parts)
}

/// A whole path from its root and its parts, with the separators of the system.
fn joined_whole(root: &PathRoot, parts: &[String]) -> String {
    let mut whole = root.prefix.clone();
    if root.separator {
        whole.push_str(MAIN_SEPARATOR_STR);
    }
    whole.push_str(&parts.join(MAIN_SEPARATOR_STR));
    whole
}

/// The root of a whole path: its drive, its share or nothing, then whether a separator
/// follows.
#[derive(Clone, Debug, PartialEq, Eq)]
struct PathRoot {
    prefix: String,
    separator: bool,
}

/// The text of the prefix of a path on Windows, the same whether it is written plainly or
/// in its long form (`\\?\`), which the system gives a path whose links were followed: a
/// drive is its letter in capital and `:`, a share `\\server\share`.
fn prefix_text(prefix: Prefix<'_>) -> String {
    match prefix {
        Prefix::Disk(letter) | Prefix::VerbatimDisk(letter) => {
            format!("{}:", char::from(letter.to_ascii_uppercase()))
        }
        Prefix::UNC(server, share) | Prefix::VerbatimUNC(server, share) => format!(
            r"\\{}\{}",
            server.to_string_lossy(),
            share.to_string_lossy()
        ),
        Prefix::Verbatim(name) => format!(r"\\?\{}", name.to_string_lossy()),
        Prefix::DeviceNS(name) => format!(r"\\.\{}", name.to_string_lossy()),
    }
}

/// `path` made whole, with the links of its longest existing part followed: a project made
/// in a directory that does not exist yet still meets the engine on the same real path. A
/// `..` past that part goes up from the real parent.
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
        let Some(parent) = existing.parent() else {
            return whole;
        };
        match existing.components().next_back() {
            Some(Component::Normal(name)) => rest.push(name.to_owned()),
            Some(Component::ParentDir) => rest.push(OsString::from("..")),
            Some(Component::CurDir) => {}
            _ => return whole,
        }
        existing = parent;
    }
}

/// The root of `path` and its parts, after [`resolved`], with `.` and `..` resolved.
fn absolute_parts(path: &Path) -> (PathRoot, Vec<String>) {
    let whole = resolved(path);
    let mut root = PathRoot {
        prefix: String::new(),
        separator: false,
    };
    let mut parts: Vec<String> = Vec::new();
    for component in whole.components() {
        match component {
            Component::CurDir => {}
            Component::ParentDir => {
                parts.pop();
            }
            Component::Prefix(prefix) => root.prefix = prefix_text(prefix.kind()),
            Component::RootDir => root.separator = true,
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
        // A `..` past what exists goes up from the real parent too.
        let through = relative_path(
            &games.join("new").join("..").join("rally"),
            &real.join("engine"),
        );
        std::fs::remove_dir_all(&directory)?;
        assert_eq!(found, "../../engine");
        assert_eq!(through, "../../engine");
        Ok(())
    }

    #[test]
    fn a_copy_reads_the_facts_of_its_target_again() -> Result<(), EngineError> {
        let catalog = crate::catalog::tests::sample();
        let tools = RustTools::default();
        let project = Project::new(
            PathBuf::from("game"),
            PathBuf::from("engine"),
            &catalog,
            &tools,
            "aarch64-apple-darwin",
            &ProjectSettings::default(),
        )?;
        let facts = TargetFacts {
            triple: String::from("aarch64-apple-darwin"),
            name: String::from("aarch64-apple-darwin"),
            os: String::from("macos"),
            arch: String::from("aarch64"),
            families: vec![String::from("unix")],
        };
        assert!(project.facts.set(facts).is_ok());
        // Copied to be given another root or other programs, it reads them again.
        let moved = Project {
            root: PathBuf::from("elsewhere"),
            ..project.clone()
        };
        assert!(moved.facts.get().is_none());
        assert!(project.facts.get().is_some());
        Ok(())
    }

    #[test]
    fn a_value_out_of_its_range_is_refused_never_raised() -> Result<(), EngineError> {
        use crate::settings::{BuildMarkSettings, CreateSettings, PresenceSettings};

        let catalog = crate::catalog::tests::sample();
        let tools = RustTools::default();
        let made = |settings: &ProjectSettings| {
            Project::new(
                PathBuf::from("game"),
                PathBuf::from("engine"),
                &catalog,
                &tools,
                "aarch64-apple-darwin",
                settings,
            )
        };
        let range = BuildMarkSettings::MAX_VARIANTS_RANGE;
        let below = ProjectSettings {
            build_mark: BuildMarkSettings {
                max_variants: range.start() - 1,
            },
            ..ProjectSettings::default()
        };
        let refused = made(&below).err();
        assert_eq!(
            refused.as_ref().map(|error| error.code),
            Some(t3dd_settings::codes::OUT_OF_RANGE)
        );
        let said = format!("{} to {}", range.start(), range.end());
        assert!(refused.is_some_and(|error| error.to_string().contains(&said)));
        // Within the range, the value given is the value used.
        let most_variants = *BuildMarkSettings::MAX_VARIANTS_RANGE.end();
        let least_block = crate::build_mark::LEAST_READ_BLOCK_BYTES;
        let widest = ProjectSettings {
            build_mark: BuildMarkSettings {
                max_variants: most_variants,
            },
            presence: PresenceSettings {
                read_block_bytes: least_block,
            },
            create: CreateSettings {
                lock_reopen_tries: 3,
            },
        };
        let project = made(&widest)?;
        assert_eq!(
            u32::try_from(project.build_variants_limit()),
            Ok(most_variants)
        );
        assert_eq!(u32::try_from(project.read_block_bytes()), Ok(least_block));
        assert_eq!(project.lock_reopen_tries(), 3);
        assert_eq!(project.clone().settings, widest);
        Ok(())
    }

    #[test]
    fn a_drive_reads_the_same_in_its_long_form() {
        let drive = std::ffi::OsStr::new("server");
        let share = std::ffi::OsStr::new("games");
        assert_eq!(prefix_text(Prefix::VerbatimDisk(b'c')), "C:");
        assert_eq!(prefix_text(Prefix::Disk(b'C')), "C:");
        assert_eq!(
            prefix_text(Prefix::VerbatimUNC(drive, share)),
            prefix_text(Prefix::UNC(drive, share))
        );
        // Two drives: the whole path, with the separators of the system.
        let root = PathRoot {
            prefix: String::from("D:"),
            separator: true,
        };
        let parts = [String::from("engine"), String::from("crates")];
        assert_eq!(
            joined_whole(&root, &parts),
            format!("D:{MAIN_SEPARATOR_STR}engine{MAIN_SEPARATOR_STR}crates")
        );
    }
}
