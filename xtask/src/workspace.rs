//! The workspace as Cargo describes it: its members, their targets, and the dependencies
//! they declare on one another.
//!
//! Cargo is the authority on manifests. The tool asks it rather than reading them itself:
//! renamed dependencies, dependencies inherited from the workspace table and dependencies
//! declared for one platform only all come out resolved.

use std::collections::{BTreeMap, BTreeSet};
use std::env;
use std::path::{Path, PathBuf};

use crate::document::{self, Shape};
use crate::error::Result;
use crate::process;
use serde_json::Value;

/// Version of the description format asked from Cargo. An identifier of that format: the
/// fields read are the ones this version defines.
pub const METADATA_FORMAT_VERSION: &str = "1";

/// Fixed (standard): the folder of builds that Cargo makes by default, beside the manifest of a
/// workspace, when nothing names another: the one writing of it in the tooling.
pub const DEFAULT_BUILD_FOLDER: &str = "target";

/// Table of a manifest's `[package.metadata]` where a crate of this project declares its
/// work package, its layer, its design, and what the crate graph checks.
pub const PROJECT_METADATA_TABLE: &str = "t3dd";

/// Key of that table which holds the layer of the crate.
const LAYER_KEY: &str = "couche";

/// The kind Cargo gives a target that builds a program.
pub(crate) const BINARY_KIND: &str = "bin";

/// Key of a target, in the description of Cargo, that lists the features it asks before it is
/// built; absent when it asks none.
const REQUIRED_FEATURES_KEY: &str = "required-features";

/// The manifest of a package, or of the workspace, in its directory.
pub use conformity_check::layout::MANIFEST;

/// The git command that lists, NUL-separated, every file git tracks or would track: the
/// files of the repository, what a copy of the workspace holds.
const LIST_REPOSITORY_FILES: &[&str] = &[
    "ls-files",
    "--cached",
    "--others",
    "--exclude-standard",
    "-z",
];

/// Where the description comes from, for error messages.
const METADATA_ORIGIN: &str = "the workspace description printed by `cargo metadata`";

/// How a crate uses a dependency it declares.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub enum DependencyKind {
    /// Linked into the crate.
    Normal,
    /// Used by the build script of the crate.
    Build,
    /// Used by the tests, examples and benchmarks of the crate.
    Development,
}

impl DependencyKind {
    /// The kind of a dependency of the description Cargo prints. Cargo writes `null`, or
    /// nothing, for a normal dependency.
    pub fn from_metadata(dependency: &Value) -> Result<Self> {
        match dependency
            .get("kind")
            .filter(|kind| !kind.is_null())
            .map(Value::as_str)
        {
            None => Ok(Self::Normal),
            Some(Some("build")) => Ok(Self::Build),
            Some(Some("dev")) => Ok(Self::Development),
            Some(_) => Err(METADATA.error("known dependency kind in `kind`")),
        }
    }

    /// The kind, as a word for a message.
    pub fn label(self) -> &'static str {
        match self {
            Self::Normal => "normal",
            Self::Build => "build",
            Self::Development => "development",
        }
    }
}

/// A dependency a member declares on a crate that lives at a path.
#[derive(Debug)]
pub struct PathDependency {
    /// Directory of the crate depended on.
    pub directory: PathBuf,
    /// How the member uses it.
    pub kind: DependencyKind,
}

/// Kind of Cargo target of a procedural-macro crate: a library too, built for the machine
/// that builds, never linked into the program that uses its macros.
pub const PROC_MACRO_KIND: &str = "proc-macro";

/// Something a member builds: a library, a binary, an example.
#[derive(Debug)]
pub struct Target {
    /// Its name.
    pub name: String,
    /// The kinds Cargo gives it: `lib`, `bin`, `proc-macro`…
    pub kinds: Vec<String>,
    /// Its root source file.
    pub source: PathBuf,
    /// The features it asks before it is built (`required-features`): a build that does not
    /// turn them all on leaves it out.
    pub required_features: Vec<String>,
}

/// The layer a manifest declares, as the manifest writes it. A value that is not a layer
/// number is kept, so that the check of the layers can name the crate that writes it,
/// and a command that does not use layers is not stopped by it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum DeclaredLayer {
    /// A layer number.
    Number(u32),
    /// Anything else, written as JSON.
    Malformed(String),
}

/// A crate of the workspace.
#[derive(Debug)]
pub struct Member {
    /// Name of the package.
    pub name: String,
    /// Its manifest.
    pub manifest: PathBuf,
    /// The layer its manifest declares, when it declares one.
    pub declared_layer: Option<DeclaredLayer>,
    /// What it builds.
    pub targets: Vec<Target>,
    /// The dependencies it declares on crates that live at a path.
    pub path_dependencies: Vec<PathDependency>,
}

impl Member {
    /// Directory of the crate: the one that holds its manifest.
    pub fn directory(&self) -> &Path {
        self.manifest.parent().unwrap_or(&self.manifest)
    }

    /// Its targets that build a program.
    pub fn programs(&self) -> impl Iterator<Item = &Target> {
        self.targets
            .iter()
            .filter(|target| target.kinds.iter().any(|kind| kind == BINARY_KIND))
    }
}

/// A dependency between two members, by their indices in [`Workspace::members`].
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub struct Edge {
    /// The member that declares the dependency.
    pub from: usize,
    /// The member it depends on.
    pub to: usize,
    /// How it uses it.
    pub kind: DependencyKind,
}

/// Which way [`Workspace::next_members`] follows dependencies.
#[derive(Clone, Copy)]
enum Direction {
    /// From a member to the members it depends on.
    TowardsDependencies,
    /// From a member to the members that depend on it.
    TowardsDependents,
}

/// The workspace, as Cargo describes it.
#[derive(Debug)]
pub struct Workspace {
    /// Directory of the root manifest.
    pub root: PathBuf,
    /// Directory where Cargo puts what it builds.
    pub target_directory: PathBuf,
    /// Directory where Cargo puts what it makes on the way (`build.build-dir`): the target
    /// directory unless set apart.
    pub build_directory: PathBuf,
    /// The members, sorted by name: lookups by name rely on it.
    members: Vec<Member>,
    /// Names of the members a plain `cargo build` builds, sorted.
    default_members: Vec<String>,
}

impl Workspace {
    /// A workspace of `members`, of which those named in `default_members` are built by a
    /// plain `cargo build`.
    pub fn new(
        root: PathBuf,
        target_directory: PathBuf,
        mut members: Vec<Member>,
        mut default_members: Vec<String>,
    ) -> Self {
        // Cargo refuses two members of the same name: no order between equals to keep.
        members.sort_unstable_by(|left, right| left.name.cmp(&right.name));
        default_members.sort_unstable();
        Self {
            root,
            build_directory: target_directory.clone(),
            target_directory,
            members,
            default_members,
        }
    }

    /// Asks Cargo for the workspace that contains `directory`.
    ///
    /// Cargo resolves nothing for this: no dependency is downloaded and the lock file is
    /// neither read nor written.
    pub fn load(directory: &Path) -> Result<Self> {
        Self::from_metadata(&description(directory)?)
    }

    /// Reads the description Cargo printed.
    pub fn from_metadata(text: &str) -> Result<Self> {
        Self::from_document(&METADATA.parse(text)?)
    }

    /// Reads the description Cargo printed, already read as JSON.
    pub fn from_document(document: &Value) -> Result<Self> {
        let packages = METADATA.array(document, "packages")?;
        let members = packages
            .iter()
            .map(member)
            .collect::<Result<Vec<Member>>>()?;
        let mut names_by_id = BTreeMap::new();
        for (package, member) in packages.iter().zip(&members) {
            names_by_id.insert(METADATA.string(package, "id")?, member.name.as_str());
        }
        let default_members = METADATA
            .strings(document, "workspace_default_members")?
            .into_iter()
            .map(|id| {
                names_by_id
                    .get(id)
                    .map(|name| (*name).to_owned())
                    .ok_or_else(|| METADATA.error("package for each default member"))
            })
            .collect::<Result<Vec<String>>>()?;
        let mut workspace = Self::new(
            PathBuf::from(METADATA.string(document, "workspace_root")?),
            PathBuf::from(METADATA.string(document, "target_directory")?),
            members,
            default_members,
        );
        // A Cargo before the build directory set apart writes none: it is the target directory.
        if let Some(build) = document.get("build_directory").and_then(Value::as_str) {
            workspace.build_directory = PathBuf::from(build);
        }
        Ok(workspace)
    }

    /// The members, sorted by name.
    pub fn members(&self) -> &[Member] {
        &self.members
    }

    /// The member named `name`, with its index.
    pub fn member(&self, name: &str) -> Option<(usize, &Member)> {
        let index = self
            .members
            .binary_search_by(|member| member.name.as_str().cmp(name))
            .ok()?;
        self.members.get(index).map(|member| (index, member))
    }

    /// Whether a plain `cargo build` builds the member named `name`.
    pub fn is_default_member(&self, name: &str) -> bool {
        self.default_members
            .binary_search_by(|member| member.as_str().cmp(name))
            .is_ok()
    }

    /// The dependencies members declare on one another, of every kind, each once.
    ///
    /// A dependency is matched by the directory it points to, not by its name: a crate of
    /// the registry that bears the name of a member is not that member. A dependency
    /// declared twice with the same kind, such as once for every platform and once for
    /// one, is one edge.
    pub fn edges(&self) -> Vec<Edge> {
        let by_directory: BTreeMap<&Path, usize> = self
            .members
            .iter()
            .enumerate()
            .map(|(index, member)| (member.directory(), index))
            .collect();
        let declared = self
            .members
            .iter()
            .map(|member| member.path_dependencies.len())
            .sum();
        let mut edges = Vec::with_capacity(declared);
        for (from, member) in self.members.iter().enumerate() {
            for dependency in &member.path_dependencies {
                if let Some(&to) = by_directory.get(dependency.directory.as_path()) {
                    edges.push(Edge {
                        from,
                        to,
                        kind: dependency.kind,
                    });
                }
            }
        }
        edges.sort_unstable();
        edges.dedup();
        edges
    }

    /// The dependencies members declare on a path where no member lives, of every kind,
    /// each with the index of the member that declares it. Such a dependency is not an
    /// edge between members, and `cargo deny` does not stop it: its check of sources does
    /// not look at a dependency on a path, and its check of licences skips a crate marked
    /// `publish = false`.
    ///
    /// A dependency declared twice with the same kind, such as once for every platform and
    /// once for one, is listed once, as it is one edge between members.
    pub fn foreign_path_dependencies(&self) -> Vec<(usize, &PathDependency)> {
        let directories: BTreeSet<&Path> = self.members.iter().map(Member::directory).collect();
        let mut seen: BTreeSet<(usize, &Path, DependencyKind)> = BTreeSet::new();
        self.members
            .iter()
            .enumerate()
            .flat_map(|(from, member)| {
                member
                    .path_dependencies
                    .iter()
                    .map(move |dependency| (from, dependency))
            })
            .filter(|(from, dependency)| {
                let directory = dependency.directory.as_path();
                !directories.contains(directory) && seen.insert((*from, directory, dependency.kind))
            })
            .collect()
    }

    /// Indices of the members that depend on the member at `index`, directly or through
    /// other members, sorted: every member a change to it can make a build compile again.
    /// Development dependencies are not followed: a build compiles them only for tests,
    /// examples and benchmarks.
    pub fn dependents_of(&self, index: usize) -> Vec<usize> {
        let next = self.next_members(Direction::TowardsDependents);
        Self::others_reached(&next, index)
    }

    /// For every member, by index, the members that depend on it, as [`Self::dependents_of`]
    /// gives them: the dependencies are read once for all of them.
    pub fn dependents_of_every_member(&self) -> Vec<Vec<usize>> {
        let next = self.next_members(Direction::TowardsDependents);
        (0..self.members.len())
            .map(|index| Self::others_reached(&next, index))
            .collect()
    }

    /// Indices of the members a plain `cargo build` compiles, sorted: the default members,
    /// and the members they depend on, directly or not, other than for development.
    pub fn members_built_by_default(&self) -> Vec<usize> {
        let defaults: Vec<usize> = (0..self.members.len())
            .filter(|&index| self.is_default_member(&self.members[index].name))
            .collect();
        let next = self.next_members(Direction::TowardsDependencies);
        let reached = reached(&next, &defaults);
        (0..self.members.len())
            .filter(|&member| reached[member])
            .collect()
    }

    /// For each member, by index, the members one dependency a build compiles leads to,
    /// following it in `direction`.
    fn next_members(&self, direction: Direction) -> Vec<Vec<usize>> {
        let mut next = vec![Vec::new(); self.members.len()];
        for edge in self.edges() {
            if edge.kind == DependencyKind::Development {
                continue;
            }
            let (from, to) = match direction {
                Direction::TowardsDependencies => (edge.from, edge.to),
                Direction::TowardsDependents => (edge.to, edge.from),
            };
            next[from].push(to);
        }
        next
    }

    /// The members `next` leads to from the member at `index`, itself left out, sorted.
    fn others_reached(next: &[Vec<usize>], index: usize) -> Vec<usize> {
        let reached = reached(next, &[index]);
        (0..next.len())
            .filter(|&member| reached[member] && member != index)
            .collect()
    }
}

/// Which members `next` leads to from `starts`, by index. The starts themselves count as
/// reached.
pub(crate) fn reached(next: &[Vec<usize>], starts: &[usize]) -> Vec<bool> {
    let mut reached = vec![false; next.len()];
    for &start in starts {
        reached[start] = true;
    }
    let mut pending = starts.to_vec();
    while let Some(member) = pending.pop() {
        for &following in &next[member] {
            if !reached[following] {
                reached[following] = true;
                pending.push(following);
            }
        }
    }
    reached
}

/// Reads the description Cargo prints of a workspace.
pub const METADATA: Shape<'static> = Shape::of(METADATA_ORIGIN);

/// The description Cargo prints of the workspace that contains `directory`, its members
/// only.
///
/// Cargo resolves nothing for this: no dependency is downloaded and the lock file is
/// neither read nor written.
pub fn description(directory: &Path) -> Result<String> {
    process::capture(
        process::cargo()
            .args([
                "metadata",
                "--no-deps",
                "--format-version",
                METADATA_FORMAT_VERSION,
            ])
            .current_dir(directory),
    )
}

/// Directory, in the workspace root and in each directory above it, where Cargo looks
/// for configuration. In the home directory, it is also the default home of Cargo.
pub const CARGO_CONFIGURATION_DIRECTORY: &str = ".cargo";

/// The names Cargo accepts for a configuration file, the current one first.
pub const CARGO_CONFIGURATION_FILES: &[&str] = &["config.toml", "config"];

/// Variable that names the home of Cargo, where its user-wide configuration lives.
pub const CARGO_HOME_VARIABLE: &str = "CARGO_HOME";

/// Where a configuration file of Cargo lies, for a build started at a root.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum CargoConfigurationPlace {
    /// In the configuration directory of the root (`0`), or of the directory that many
    /// levels above it.
    Above(usize),
    /// In the home of Cargo.
    CargoHome,
}

/// A configuration file Cargo merges for a build.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CargoConfigurationFile {
    /// The file.
    pub path: PathBuf,
    /// Its name, one of [`CARGO_CONFIGURATION_FILES`].
    pub name: &'static str,
    /// Where it lies.
    pub place: CargoConfigurationPlace,
}

/// The home of Cargo: the directory its variable names, or the configuration directory
/// of the home directory.
pub fn cargo_home() -> Option<PathBuf> {
    env::var_os(CARGO_HOME_VARIABLE)
        .map(PathBuf::from)
        .or_else(|| env::home_dir().as_deref().map(default_cargo_home))
}

/// Where Cargo makes its home when its variable is not set: the configuration directory
/// of the home directory `home`.
pub fn default_cargo_home(home: &Path) -> PathBuf {
    home.join(CARGO_CONFIGURATION_DIRECTORY)
}

/// The configuration files Cargo merges for a build started at `root`, as Cargo finds
/// them: those of `root` and of every directory above it, nearest first, then the one of
/// `cargo_home`, the home of Cargo. A home that is itself one of those directories is
/// listed once, in its place, as the home.
pub fn cargo_configuration_files(
    root: &Path,
    cargo_home: Option<&Path>,
) -> Vec<CargoConfigurationFile> {
    let mut found = Vec::new();
    let mut list = |directory: &Path, place| {
        for name in CARGO_CONFIGURATION_FILES {
            let path = directory.join(name);
            if path.is_file() {
                found.push(CargoConfigurationFile { path, name, place });
            }
        }
    };
    let mut home_is_above = false;
    for (depth, directory) in root.ancestors().enumerate() {
        let directory = directory.join(CARGO_CONFIGURATION_DIRECTORY);
        if cargo_home == Some(directory.as_path()) {
            home_is_above = true;
            list(&directory, CargoConfigurationPlace::CargoHome);
        } else {
            list(&directory, CargoConfigurationPlace::Above(depth));
        }
    }
    if let Some(home) = cargo_home.filter(|_| !home_is_above) {
        list(home, CargoConfigurationPlace::CargoHome);
    }
    found
}

/// Every file of the repository at `root` git tracks or would track, relative to `root`,
/// as git lists them, NUL-separated: what git ignores, a build directory or another working
/// tree, is not among them.
pub fn repository_files(root: &Path) -> Result<String> {
    process::capture(process::git(root).args(LIST_REPOSITORY_FILES))
}

/// A value of a manifest as it is written, as JSON on one line: what a message shows of a
/// value of the wrong type.
pub fn written(value: &Value) -> String {
    value.to_string()
}

fn member(package: &Value) -> Result<Member> {
    let declared_layer = package
        .get("metadata")
        .and_then(|metadata| metadata.get(PROJECT_METADATA_TABLE))
        .and_then(|table| table.get(LAYER_KEY))
        .map(|layer| match document::as_u32(layer) {
            Some(number) => DeclaredLayer::Number(number),
            None => DeclaredLayer::Malformed(written(layer)),
        });
    Ok(Member {
        name: METADATA.string(package, "name")?.to_owned(),
        manifest: PathBuf::from(METADATA.string(package, "manifest_path")?),
        declared_layer,
        targets: METADATA
            .array(package, "targets")?
            .iter()
            .map(target)
            .collect::<Result<_>>()?,
        path_dependencies: METADATA
            .array(package, "dependencies")?
            .iter()
            .filter_map(|dependency| path_dependency(dependency).transpose())
            .collect::<Result<_>>()?,
    })
}

fn target(target: &Value) -> Result<Target> {
    let required_features = match target.get(REQUIRED_FEATURES_KEY) {
        None => Vec::new(),
        Some(_) => METADATA
            .strings(target, REQUIRED_FEATURES_KEY)?
            .into_iter()
            .map(str::to_owned)
            .collect(),
    };
    Ok(Target {
        name: METADATA.string(target, "name")?.to_owned(),
        kinds: METADATA
            .strings(target, "kind")?
            .into_iter()
            .map(str::to_owned)
            .collect(),
        source: PathBuf::from(METADATA.string(target, "src_path")?),
        required_features,
    })
}

/// The dependency, when it points to a path; `None` for a crate of a registry.
fn path_dependency(dependency: &Value) -> Result<Option<PathDependency>> {
    let Some(directory) = dependency.get("path").and_then(Value::as_str) else {
        return Ok(None);
    };
    Ok(Some(PathDependency {
        directory: PathBuf::from(directory),
        kind: DependencyKind::from_metadata(dependency)?,
    }))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::error::Error;

    const DESCRIPTION: &str = r#"{
        "packages": [
            {
                "name": "top",
                "id": "path+file:///w/crates/top#0.0.0",
                "manifest_path": "/w/crates/top/Cargo.toml",
                "dependencies": [
                    {"name": "base", "kind": null, "path": "/w/crates/base"},
                    {"name": "renamed", "kind": "dev", "path": "/w/crates/base"},
                    {"name": "helper", "kind": "build", "path": "/w/tool"},
                    {"name": "base", "kind": null},
                    {"name": "elsewhere", "kind": null, "path": "/other/elsewhere"},
                    {"name": "base", "kind": null, "path": "/w/crates/base", "target": "cfg(unix)"}
                ],
                "targets": [
                    {"name": "top", "kind": ["bin"], "src_path": "/w/crates/top/src/main.rs"},
                    {"name": "probe", "kind": ["bin"], "src_path": "/w/crates/top/src/probe.rs",
                     "required-features": ["probe"]}
                ],
                "metadata": {"t3dd": {"chantier": "P1", "couche": 5}}
            },
            {
                "name": "base",
                "id": "path+file:///w/crates/base#0.0.0",
                "manifest_path": "/w/crates/base/Cargo.toml",
                "dependencies": [],
                "targets": [{"name": "base", "kind": ["lib"], "src_path": "/w/crates/base/src/lib.rs"}],
                "metadata": {"t3dd": {"couche": 0}}
            },
            {
                "name": "tool",
                "id": "path+file:///w/tool#0.0.0",
                "manifest_path": "/w/tool/Cargo.toml",
                "dependencies": [{"name": "top", "kind": null, "path": "/w/crates/top"}],
                "targets": [],
                "metadata": null
            }
        ],
        "workspace_default_members": [
            "path+file:///w/crates/top#0.0.0",
            "path+file:///w/crates/base#0.0.0"
        ],
        "workspace_root": "/w",
        "target_directory": "/w/target"
    }"#;

    #[test]
    fn reads_members_layers_and_edges() -> Result<()> {
        let workspace = Workspace::from_metadata(DESCRIPTION)?;
        assert_eq!(workspace.root, Path::new("/w"));
        assert_eq!(workspace.target_directory, Path::new("/w/target"));
        assert_eq!(workspace.build_directory, Path::new("/w/target"));
        let apart = Workspace::from_metadata(
            r#"{"packages": [], "workspace_default_members": [],
            "workspace_root": "/w", "target_directory": "/t", "build_directory": "/b"}"#,
        )?;
        assert_eq!(apart.build_directory, Path::new("/b"));
        let members = workspace.members();
        let names: Vec<&str> = members.iter().map(|m| m.name.as_str()).collect();
        assert_eq!(names, ["base", "tool", "top"]);
        let layers: Vec<Option<DeclaredLayer>> =
            members.iter().map(|m| m.declared_layer.clone()).collect();
        assert_eq!(
            layers,
            [
                Some(DeclaredLayer::Number(0)),
                None,
                Some(DeclaredLayer::Number(5))
            ]
        );
        let targets: Vec<Vec<(&[String], &Path)>> = members
            .iter()
            .map(|member| {
                let targets = member.targets.iter();
                targets
                    .map(|target| (target.kinds.as_slice(), target.source.as_path()))
                    .collect()
            })
            .collect();
        assert_eq!(
            targets,
            [
                vec![(
                    &["lib".to_owned()][..],
                    Path::new("/w/crates/base/src/lib.rs")
                )],
                Vec::new(),
                vec![
                    (
                        &[BINARY_KIND.to_owned()][..],
                        Path::new("/w/crates/top/src/main.rs")
                    ),
                    (
                        &[BINARY_KIND.to_owned()][..],
                        Path::new("/w/crates/top/src/probe.rs")
                    )
                ],
            ]
        );
        // The programs of `top`, each with its name and the features it asks.
        let programs: Vec<(&str, &[String])> = members[2]
            .programs()
            .map(|target| (target.name.as_str(), target.required_features.as_slice()))
            .collect();
        assert_eq!(
            programs,
            [("top", &[][..]), ("probe", &["probe".to_owned()][..])]
        );
        assert_eq!(members[0].programs().count(), 0);
        // The registry crate named like a member and the crate outside the workspace are
        // not edges (the second is reported apart, below); the renamed dependency is one;
        // the dependency declared again for one
        // platform is the same edge.
        let edge = |from, to, kind| Edge { from, to, kind };
        assert_eq!(
            workspace.edges(),
            [
                edge(1, 2, DependencyKind::Normal),
                edge(2, 0, DependencyKind::Normal),
                edge(2, 0, DependencyKind::Development),
                edge(2, 1, DependencyKind::Build),
            ]
        );
        // `tool` depends on `top`, which depends on `base`: both depend on `base`. `top`
        // also depends on `tool`, for its build script: each depends on the other.
        assert_eq!(workspace.dependents_of(0), [1, 2]);
        assert_eq!(workspace.dependents_of(2), [1]);
        assert_eq!(workspace.dependents_of(1), [2]);
        // Read once for every member, the same dependents.
        assert_eq!(
            workspace.dependents_of_every_member(),
            [vec![1, 2], vec![2], vec![1]]
        );
        let foreign: Vec<(usize, &Path)> = workspace
            .foreign_path_dependencies()
            .into_iter()
            .map(|(from, dependency)| (from, dependency.directory.as_path()))
            .collect();
        assert_eq!(foreign, [(2, Path::new("/other/elsewhere"))]);
        assert_eq!(workspace.member("tool").map(|(index, _)| index), Some(1));
        assert!(workspace.member("absent").is_none());
        Ok(())
    }

    #[test]
    fn knows_which_members_a_plain_build_covers() -> Result<()> {
        let workspace = Workspace::from_metadata(DESCRIPTION)?;
        assert!(workspace.is_default_member("base"));
        assert!(workspace.is_default_member("top"));
        assert!(!workspace.is_default_member("tool"));
        assert!(!workspace.is_default_member("absent"));
        // `tool` is not a default member, but `top` needs it for its build script.
        assert_eq!(workspace.members_built_by_default(), [0, 1, 2]);
        Ok(())
    }

    #[test]
    fn follows_no_development_dependency() -> Result<()> {
        // `tool` depends on nothing any more; `top` only uses `base` for its tests, and
        // nothing a plain build compiles needs `tool`.
        let description = DESCRIPTION
            .replace(
                r#"{"name": "top", "kind": null, "path": "/w/crates/top"}"#,
                "",
            )
            .replace(
                r#"{"name": "base", "kind": null, "path": "/w/crates/base"},"#,
                "",
            )
            .replace(
                r#"{"name": "base", "kind": null, "path": "/w/crates/base", "target": "cfg(unix)"}"#,
                r#"{"name": "other", "kind": null}"#,
            )
            .replace(r#""kind": "build", "path": "/w/tool""#, r#""kind": null"#);
        let workspace = Workspace::from_metadata(&description)?;
        assert!(workspace.dependents_of(0).is_empty());
        assert_eq!(workspace.members_built_by_default(), [0, 2]);
        Ok(())
    }

    #[test]
    fn keeps_a_layer_that_is_not_a_number_as_it_is_written() -> Result<()> {
        let layer_as_text = DESCRIPTION.replace("\"couche\": 0", "\"couche\": \"0\"");
        let workspace = Workspace::from_metadata(&layer_as_text)?;
        let base = workspace
            .member("base")
            .map(|(_, member)| &member.declared_layer);
        assert_eq!(
            base,
            Some(&Some(DeclaredLayer::Malformed("\"0\"".to_owned())))
        );
        Ok(())
    }

    #[test]
    fn refuses_a_description_with_another_shape() {
        let no_root = r#"{"packages": [], "workspace_default_members": [],
                          "target_directory": "/w/target"}"#;
        assert!(matches!(
            Workspace::from_metadata(no_root),
            Err(Error::UnexpectedShape { .. })
        ));
        let unknown_default = r#"{"packages": [], "workspace_default_members": ["x"],
                                  "workspace_root": "/w", "target_directory": "/w/target"}"#;
        assert!(matches!(
            Workspace::from_metadata(unknown_default),
            Err(Error::UnexpectedShape { .. })
        ));
        assert!(matches!(
            Workspace::from_metadata("{"),
            Err(Error::Json { .. })
        ));
    }
}
