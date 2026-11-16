//! The workspace as Cargo describes it: its members, their targets, and the dependencies
//! they declare on one another.
//!
//! Cargo is the authority on manifests. The tool asks it rather than reading them itself:
//! renamed dependencies, dependencies inherited from the workspace table and dependencies
//! declared for one platform only all come out resolved.

use std::collections::BTreeMap;
use std::path::{Path, PathBuf};

use crate::error::{Error, Result};
use crate::json::{self, Value};
use crate::process;

/// Version of the description format asked from Cargo. An identifier of that format: the
/// fields read below are the ones this version defines.
const METADATA_FORMAT_VERSION: &str = "1";

/// Table of a manifest's `[package.metadata]` where a crate of this project declares its
/// work package, its layer and its design.
const PROJECT_METADATA_TABLE: &str = "t3dd";

/// Key of that table which holds the layer of the crate.
const LAYER_KEY: &str = "couche";

/// Where the description comes from, for error messages.
const METADATA_ORIGIN: &str = "the workspace description printed by `cargo metadata`";

/// How a crate uses a dependency it declares.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum DependencyKind {
    /// Linked into the crate.
    Normal,
    /// Used by the build script of the crate.
    Build,
    /// Used by the tests, examples and benchmarks of the crate.
    Development,
}

impl DependencyKind {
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

/// Something a member builds: a library, a binary, an example.
#[derive(Debug)]
pub struct Target {
    /// The kinds Cargo gives it: `lib`, `bin`, `proc-macro`…
    pub kinds: Vec<String>,
    /// Its root source file.
    pub source: PathBuf,
}

/// A crate of the workspace.
#[derive(Debug)]
pub struct Member {
    /// Name of the package.
    pub name: String,
    /// Its manifest.
    pub manifest: PathBuf,
    /// The layer its manifest declares, when it declares one.
    pub declared_layer: Option<u32>,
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
}

/// A dependency between two members, by their indices in [`Workspace::members`].
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Edge {
    /// The member that declares the dependency.
    pub from: usize,
    /// The member it depends on.
    pub to: usize,
    /// How it uses it.
    pub kind: DependencyKind,
}

/// The workspace, as Cargo describes it.
#[derive(Debug)]
pub struct Workspace {
    /// Directory of the root manifest.
    pub root: PathBuf,
    /// Directory where Cargo puts what it builds.
    pub target_directory: PathBuf,
    /// The members, sorted by name.
    pub members: Vec<Member>,
}

impl Workspace {
    /// Asks Cargo for the workspace that contains `directory`.
    ///
    /// Cargo resolves nothing for this: no dependency is downloaded and the lock file is
    /// neither read nor written.
    pub fn load(directory: &Path) -> Result<Self> {
        let mut command = process::cargo();
        command
            .args([
                "metadata",
                "--no-deps",
                "--format-version",
                METADATA_FORMAT_VERSION,
            ])
            .current_dir(directory);
        Self::from_metadata(&process::capture(&mut command)?)
    }

    /// Reads the description Cargo printed.
    pub fn from_metadata(text: &str) -> Result<Self> {
        let document = json::parse(text).map_err(|source| Error::Json {
            origin: METADATA_ORIGIN.to_owned(),
            source,
        })?;
        let mut members = array(&document, "packages")?
            .iter()
            .map(member)
            .collect::<Result<Vec<Member>>>()?;
        // Cargo refuses two members of the same name: no order between equals to keep.
        members.sort_unstable_by(|left, right| left.name.cmp(&right.name));
        Ok(Self {
            root: PathBuf::from(string(&document, "workspace_root")?),
            target_directory: PathBuf::from(string(&document, "target_directory")?),
            members,
        })
    }

    /// The member named `name`, with its index.
    pub fn member(&self, name: &str) -> Option<(usize, &Member)> {
        self.members
            .binary_search_by(|member| member.name.as_str().cmp(name))
            .ok()
            .map(|index| (index, &self.members[index]))
    }

    /// The dependencies members declare on one another, of every kind.
    ///
    /// A dependency is matched by the directory it points to, not by its name: a crate of
    /// the registry that bears the name of a member is not that member.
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
        edges
    }

    /// Names of the members that declare a dependency on the member at `index`, sorted:
    /// the members are, and each is named once.
    pub fn dependents_of(&self, index: usize) -> Vec<&str> {
        let Some(target) = self.members.get(index).map(Member::directory) else {
            return Vec::new();
        };
        self.members
            .iter()
            .enumerate()
            .filter(|&(from, member)| {
                from != index
                    && member
                        .path_dependencies
                        .iter()
                        .any(|dependency| dependency.directory == target)
            })
            .map(|(_, member)| member.name.as_str())
            .collect()
    }
}

fn member(package: &Value) -> Result<Member> {
    let declared_layer = package
        .get("metadata")
        .and_then(|metadata| metadata.get(PROJECT_METADATA_TABLE))
        .and_then(|table| table.get(LAYER_KEY))
        .map(|layer| {
            layer.as_u32().ok_or_else(|| {
                shape(&format!(
                    "whole number in `package.metadata.{PROJECT_METADATA_TABLE}.{LAYER_KEY}`"
                ))
            })
        })
        .transpose()?;
    Ok(Member {
        name: string(package, "name")?.to_owned(),
        manifest: PathBuf::from(string(package, "manifest_path")?),
        declared_layer,
        targets: array(package, "targets")?
            .iter()
            .map(target)
            .collect::<Result<_>>()?,
        path_dependencies: array(package, "dependencies")?
            .iter()
            .filter_map(|dependency| path_dependency(dependency).transpose())
            .collect::<Result<_>>()?,
    })
}

fn target(target: &Value) -> Result<Target> {
    let kinds = array(target, "kind")?
        .iter()
        .map(|kind| {
            kind.as_str()
                .map(str::to_owned)
                .ok_or_else(|| shape("string in `kind`"))
        })
        .collect::<Result<_>>()?;
    Ok(Target {
        kinds,
        source: PathBuf::from(string(target, "src_path")?),
    })
}

/// The dependency, when it points to a path; `None` for a crate of a registry.
fn path_dependency(dependency: &Value) -> Result<Option<PathDependency>> {
    let Some(directory) = dependency.get("path").and_then(Value::as_str) else {
        return Ok(None);
    };
    // Cargo writes `null`, or nothing, for a normal dependency.
    let kind = match dependency
        .get("kind")
        .filter(|kind| !kind.is_null())
        .map(Value::as_str)
    {
        None => DependencyKind::Normal,
        Some(Some("build")) => DependencyKind::Build,
        Some(Some("dev")) => DependencyKind::Development,
        Some(_) => return Err(shape("known dependency kind in `kind`")),
    };
    Ok(Some(PathDependency {
        directory: PathBuf::from(directory),
        kind,
    }))
}

fn string<'a>(value: &'a Value, key: &str) -> Result<&'a str> {
    value
        .get(key)
        .and_then(Value::as_str)
        .ok_or_else(|| shape(&format!("string `{key}`")))
}

fn array<'a>(value: &'a Value, key: &str) -> Result<&'a [Value]> {
    value
        .get(key)
        .and_then(Value::as_array)
        .ok_or_else(|| shape(&format!("array `{key}`")))
}

fn shape(expected: &str) -> Error {
    Error::UnexpectedShape {
        origin: METADATA_ORIGIN.to_owned(),
        expected: expected.to_owned(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const DESCRIPTION: &str = r#"{
        "packages": [
            {
                "name": "top",
                "manifest_path": "/w/crates/top/Cargo.toml",
                "dependencies": [
                    {"name": "base", "kind": null, "path": "/w/crates/base"},
                    {"name": "renamed", "kind": "dev", "path": "/w/crates/base"},
                    {"name": "helper", "kind": "build", "path": "/w/tool"},
                    {"name": "base", "kind": null},
                    {"name": "elsewhere", "kind": null, "path": "/other/elsewhere"}
                ],
                "targets": [{"kind": ["bin"], "src_path": "/w/crates/top/src/main.rs"}],
                "metadata": {"t3dd": {"chantier": "P1", "couche": 5}}
            },
            {
                "name": "base",
                "manifest_path": "/w/crates/base/Cargo.toml",
                "dependencies": [],
                "targets": [{"kind": ["lib"], "src_path": "/w/crates/base/src/lib.rs"}],
                "metadata": {"t3dd": {"couche": 0}}
            },
            {
                "name": "tool",
                "manifest_path": "/w/tool/Cargo.toml",
                "dependencies": [],
                "targets": [],
                "metadata": null
            }
        ],
        "workspace_root": "/w",
        "target_directory": "/w/target"
    }"#;

    #[test]
    fn reads_members_layers_and_edges() -> Result<()> {
        let workspace = Workspace::from_metadata(DESCRIPTION)?;
        assert_eq!(workspace.root, Path::new("/w"));
        assert_eq!(workspace.target_directory, Path::new("/w/target"));
        let names: Vec<&str> = workspace.members.iter().map(|m| m.name.as_str()).collect();
        assert_eq!(names, ["base", "tool", "top"]);
        let layers: Vec<Option<u32>> = workspace.members.iter().map(|m| m.declared_layer).collect();
        assert_eq!(layers, [Some(0), None, Some(5)]);
        let targets: Vec<Vec<(&[String], &Path)>> = workspace
            .members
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
                vec![(
                    &["bin".to_owned()][..],
                    Path::new("/w/crates/top/src/main.rs")
                )],
            ]
        );
        // The registry crate named like a member and the crate outside the workspace are
        // not edges; the renamed dependency is one.
        assert_eq!(
            workspace.edges(),
            [
                Edge {
                    from: 2,
                    to: 0,
                    kind: DependencyKind::Normal
                },
                Edge {
                    from: 2,
                    to: 0,
                    kind: DependencyKind::Development
                },
                Edge {
                    from: 2,
                    to: 1,
                    kind: DependencyKind::Build
                },
            ]
        );
        assert_eq!(workspace.dependents_of(0), ["top"]);
        assert!(workspace.dependents_of(2).is_empty());
        assert_eq!(workspace.member("tool").map(|(index, _)| index), Some(1));
        assert!(workspace.member("absent").is_none());
        Ok(())
    }

    #[test]
    fn refuses_a_description_with_another_shape() {
        let no_root = r#"{"packages": [], "target_directory": "/w/target"}"#;
        assert!(matches!(
            Workspace::from_metadata(no_root),
            Err(Error::UnexpectedShape { .. })
        ));
        let layer_as_text = DESCRIPTION.replace("\"couche\": 0", "\"couche\": \"0\"");
        assert!(matches!(
            Workspace::from_metadata(&layer_as_text),
            Err(Error::UnexpectedShape { .. })
        ));
        assert!(matches!(
            Workspace::from_metadata("{"),
            Err(Error::Json { .. })
        ));
    }
}
