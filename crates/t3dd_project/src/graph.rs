//! The graph of a build of a game, for one target and one set of its features: the
//! packages it links, the features each has on, and the content hash of all of it. A
//! dependency that no feature turns on is not in that graph, so a module the build does not
//! take is neither compiled nor linked (docs/design/core.md §3.2).
//!
//! What each package is (a crate of the foundation, a module) and how the game's code calls
//! its direct dependencies come from Cargo's description of the packages, read once. The
//! graph itself comes from the tree of the build (`cargo tree --edges normal`): Cargo's
//! description unites the features of a package over the build, the tests and the build
//! scripts, while a build turns on only its own.

use std::collections::{BTreeMap, BTreeSet};
use std::path::Path;

use serde_json::Value;
use t3dd_base::EngineError;
use t3dd_collections::{ContentHash, ContentHasher};

use crate::build_mark::{DESCRIPTIONS_CRATE, DESCRIPTIONS_OPTION};
use crate::programs::output_invalid;

/// The kind of crate of the foundation (`[package.metadata.t3dd] kind`).
const SOCLE_KIND: &str = "socle";

/// The kind of crate that is a module.
const MODULE_KIND: &str = "module";

/// What a package is, from its manifest.
#[derive(Clone, Debug, PartialEq, Eq, Default)]
struct PackageKind {
    /// Whether it is a crate of the foundation.
    socle: bool,
    /// The module it carries, if it is a module.
    module: Option<String>,
}

/// What Cargo's description says of the packages of a game, whatever its features: the
/// kind of each, the features the game declares, and the name the game's code gives each
/// of its direct dependencies.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct PackageIndex {
    /// By label, `name@version`, as the tree of a build names a package.
    kinds: BTreeMap<String, PackageKind>,
    /// The features the game declares, each with what it turns on.
    pub declared_features: BTreeMap<String, Vec<String>>,
    /// By package name: the name the game's code calls a direct dependency by, `-` turned
    /// into `_`, its renaming followed.
    code_names: BTreeMap<String, String>,
    /// The dependencies of the game's own code, as its manifest declares them.
    pub dependencies: Vec<DeclaredDependency>,
}

/// A dependency the manifest of a game declares for its own code.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct DeclaredDependency {
    /// Its key in the manifest: the name given when renamed, the package's otherwise.
    pub key: String,
    /// The package.
    pub package: String,
    /// Whether it is optional, turned on by a feature of the game.
    pub optional: bool,
}

impl PackageIndex {
    /// Whether the game declares a dependency on the package `name` for its own code.
    pub fn declares(&self, name: &str) -> bool {
        self.code_names.contains_key(name)
    }

    /// Reads the index from the description Cargo printed of the game, its dependencies
    /// resolved; `cargo` names the program in an error.
    pub fn from_metadata(description: &Value, cargo: &Path) -> Result<Self, EngineError> {
        let unreadable = |what: &str| output_invalid(cargo, what);
        let packages = description
            .get("packages")
            .and_then(Value::as_array)
            .ok_or_else(|| unreadable("the packages of the game"))?;
        let root = description
            .get("resolve")
            .and_then(|resolve| resolve.get("root"))
            .and_then(Value::as_str)
            .ok_or_else(|| unreadable("the package of the game"))?;
        let mut index = Self {
            kinds: BTreeMap::new(),
            declared_features: BTreeMap::new(),
            code_names: BTreeMap::new(),
            dependencies: Vec::new(),
        };
        for package in packages {
            let text = |key: &str| package.get(key).and_then(Value::as_str);
            let (Some(name), Some(version)) = (text("name"), text("version")) else {
                return Err(unreadable("the name and version of a package"));
            };
            let project = package
                .get("metadata")
                .and_then(|metadata| metadata.get("t3dd"));
            let kind = project
                .and_then(|project| project.get("kind"))
                .and_then(Value::as_str);
            index.kinds.insert(
                format!("{name}@{version}"),
                PackageKind {
                    socle: kind == Some(SOCLE_KIND),
                    module: project
                        .filter(|_| kind == Some(MODULE_KIND))
                        .and_then(|project| project.get("module"))
                        .and_then(|module| module.get("name"))
                        .and_then(Value::as_str)
                        .map(str::to_owned),
                },
            );
            if text("id") != Some(root) {
                continue;
            }
            if let Some(features) = package.get("features").and_then(Value::as_object) {
                for (feature, enabled) in features {
                    index
                        .declared_features
                        .insert(feature.clone(), texts(enabled));
                }
            }
            for dependency in package
                .get("dependencies")
                .and_then(Value::as_array)
                .map(Vec::as_slice)
                .unwrap_or_default()
            {
                // Only what the game's own code names: a dependency of its tests or of its
                // build script is not.
                if !dependency.get("kind").is_none_or(Value::is_null) {
                    continue;
                }
                let Some(name) = dependency.get("name").and_then(Value::as_str) else {
                    continue;
                };
                let called = dependency
                    .get("rename")
                    .and_then(Value::as_str)
                    .unwrap_or(name);
                index
                    .code_names
                    .insert(name.to_owned(), called.replace('-', "_"));
                index.dependencies.push(DeclaredDependency {
                    key: called.to_owned(),
                    package: name.to_owned(),
                    optional: dependency
                        .get("optional")
                        .and_then(Value::as_bool)
                        .unwrap_or(false),
                });
            }
        }
        Ok(index)
    }
}

/// Writes `parts` to `out`, separated by commas, then ends the line.
fn push_joined<'a>(out: &mut String, parts: impl IntoIterator<Item = &'a String>) {
    for (rank, part) in parts.into_iter().enumerate() {
        if rank > 0 {
            out.push(',');
        }
        out.push_str(part);
    }
    out.push('\n');
}

/// The texts of a list of Cargo's description.
fn texts(list: &Value) -> Vec<String> {
    list.as_array()
        .map(|entries| {
            entries
                .iter()
                .filter_map(Value::as_str)
                .map(str::to_owned)
                .collect()
        })
        .unwrap_or_default()
}

/// A package a build of the game links.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct LinkedPackage {
    /// The name of the package.
    pub name: String,
    /// Its version.
    pub version: String,
    /// The features it is built with, in the order of their names.
    pub features: Vec<String>,
    /// Whether it is a crate of the foundation.
    pub socle: bool,
    /// The module it carries, if it is a module.
    pub module: Option<String>,
    /// The name the game's code calls it by, when this build of the game links it
    /// directly.
    pub code_name: Option<String>,
}

/// The graph of a build of a game.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct ResolvedGraph {
    /// The features of the game that are on, in the order of their names.
    pub root_features: Vec<String>,
    /// The packages the build links, the game left out, in the order of their labels
    /// (`name@version`) as texts.
    pub linked: Vec<LinkedPackage>,
    /// The content hash of the graph: every linked package, the game included, with its
    /// version, its features and its links; never a path, so that it is the same on every
    /// machine.
    pub hash: ContentHash,
    /// The packages the game links directly, by their places in `linked`.
    direct: Vec<usize>,
    /// What each package of `linked` links, by places in `linked`.
    links: Vec<Vec<usize>>,
}

/// One package of the tree, as `name@version`, its features and what it links.
#[derive(Default)]
struct TreeNode {
    name: String,
    version: String,
    features: Vec<String>,
    links: BTreeSet<String>,
    /// Whether the game links it directly, at the first depth of the tree.
    direct: bool,
}

impl ResolvedGraph {
    /// Reads the graph from the tree Cargo printed (`RustTools::tree`), with what `index`
    /// says of each package; `cargo` names the program in an error.
    pub fn from_tree(
        printed: &str,
        index: &PackageIndex,
        cargo: &Path,
    ) -> Result<Self, EngineError> {
        let unreadable = || output_invalid(cargo, "the tree of the build");
        let mut nodes: BTreeMap<String, TreeNode> = BTreeMap::new();
        // The label of the package last met at each depth: the parent of a line is the one
        // a depth above it.
        let mut path: Vec<String> = Vec::new();
        let mut root: Option<String> = None;
        for line in printed.lines() {
            let digits = line.bytes().take_while(u8::is_ascii_digit).count();
            if digits == 0 {
                continue;
            }
            let depth: usize = line[..digits].parse().map_err(|_| unreadable())?;
            let mut parts = line[digits..].split('|');
            let (Some(package), Some(features)) = (parts.next(), parts.next()) else {
                return Err(unreadable());
            };
            let mut words = package.split_whitespace();
            let (Some(name), Some(version)) = (
                words.next(),
                words.next().and_then(|version| version.strip_prefix('v')),
            ) else {
                return Err(unreadable());
            };
            let label = format!("{name}@{version}");
            if depth == 0 {
                root = Some(label.clone());
            } else {
                let parent = path.get(depth - 1).ok_or_else(unreadable)?;
                nodes
                    .entry(parent.clone())
                    .or_default()
                    .links
                    .insert(label.clone());
            }
            path.truncate(depth);
            path.push(label.clone());
            // A package met again is the same package, with the same features: it is read
            // once.
            let node = nodes.entry(label).or_default();
            node.direct |= depth == 1;
            if node.name.is_empty() {
                name.clone_into(&mut node.name);
                version.clone_into(&mut node.version);
                node.features = features
                    .split(',')
                    .filter(|feature| !feature.is_empty())
                    .map(str::to_owned)
                    .collect();
                node.features.sort();
            }
        }
        let root = root.ok_or_else(unreadable)?;
        let mut hasher = ContentHasher::new();
        let mut linked = Vec::with_capacity(nodes.len());
        let mut root_features = Vec::new();
        // The places of the linked packages, in the order of their labels: what a link names
        // is found by halves.
        let labels: Vec<String> = nodes
            .keys()
            .filter(|label| **label != root)
            .cloned()
            .collect();
        let places = |names: &BTreeSet<String>| -> Vec<usize> {
            names
                .iter()
                .filter_map(|label| labels.binary_search(label).ok())
                .collect()
        };
        let mut direct = Vec::new();
        let mut links = Vec::with_capacity(labels.len());
        // One buffer for the text of every package: `label`, its features, its links, a line
        // each.
        let mut text = String::new();
        // The labels are in order: the hash does not depend on the order of the tree.
        for (label, node) in nodes {
            text.clear();
            text.push_str(&label);
            text.push('\n');
            push_joined(&mut text, &node.features);
            push_joined(&mut text, &node.links);
            hasher.update(text.as_bytes());
            if label == root {
                root_features = node.features;
                direct = places(&node.links);
                continue;
            }
            links.push(places(&node.links));
            let kind = index.kinds.get(&label).cloned().unwrap_or_default();
            linked.push(LinkedPackage {
                // Only what this build of the game links directly can be named by its code: a
                // dependency the game declares but this set of features leaves off may still
                // be reached through another crate.
                code_name: node
                    .direct
                    .then(|| index.code_names.get(&node.name).cloned())
                    .flatten(),
                name: node.name,
                version: node.version,
                features: node.features,
                socle: kind.socle,
                module: kind.module,
            });
        }
        Ok(Self {
            root_features,
            linked,
            hash: hasher.finish(),
            direct,
            links,
        })
    }

    /// The modules the build links, by module name, each with its package.
    pub fn modules(&self) -> impl Iterator<Item = (&str, &LinkedPackage)> {
        self.linked
            .iter()
            .filter_map(|package| Some((package.module.as_deref()?, package)))
    }

    /// The names of the modules the build links once the game no longer depends directly on
    /// the packages `cut` says, in the order of their names: those still reached from the
    /// game through the links Cargo resolved. With nothing cut, every module the build
    /// links, those of [`ResolvedGraph::modules`]: the one count of the modules of a build,
    /// for its mark, the proof of a binary and the commands that would take a dependency
    /// away. Finding the package of a module of the build, for its entry in the list, goes
    /// through [`ResolvedGraph::modules`], which lists the same packages.
    pub fn modules_reached(&self, cut: &dyn Fn(&LinkedPackage) -> bool) -> Vec<&str> {
        let mut reached = vec![false; self.linked.len()];
        let mut pending: Vec<usize> = self
            .direct
            .iter()
            .copied()
            .filter(|&at| !cut(&self.linked[at]))
            .collect();
        while let Some(at) = pending.pop() {
            if !std::mem::replace(&mut reached[at], true) {
                pending.extend(self.links[at].iter().copied());
            }
        }
        let mut modules: Vec<&str> = self
            .linked
            .iter()
            .zip(reached)
            .filter_map(|(package, reached)| reached.then_some(package.module.as_deref()?))
            .collect();
        modules.sort_unstable();
        modules.dedup();
        modules
    }

    /// Whether a crate of the foundation is built with its option `option`.
    pub fn socle_option_on(&self, option: &str) -> bool {
        self.linked.iter().any(|package| {
            package.socle && package.features.iter().any(|feature| feature == option)
        })
    }

    /// Whether the explanations of the commands are in the build: the reflection is built
    /// with its option of the texts (docs/design/core.md, amendment 24, point 16).
    pub fn descriptions_on(&self) -> bool {
        self.linked.iter().any(|package| {
            package.name == DESCRIPTIONS_CRATE
                && package
                    .features
                    .iter()
                    .any(|feature| feature == DESCRIPTIONS_OPTION)
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn graph_reads_the_tree_of_the_build() -> Result<(), Box<dyn std::error::Error>> {
        let description: Value = serde_json::from_str(
            r#"{
              "packages": [
                {"id": "game", "name": "game", "version": "0.1.0",
                 "features": {"t3dd-test": ["dep:link"]},
                 "dependencies": [
                   {"name": "t3dd_link", "rename": "link", "kind": null, "optional": true},
                   {"name": "t3dd_frame", "kind": null},
                   {"name": "tester", "kind": "dev"}
                 ]},
                {"id": "frame", "name": "t3dd_frame", "version": "0.0.0", "metadata": {"t3dd": {"kind": "socle"}}},
                {"id": "link", "name": "t3dd_link", "version": "0.0.0",
                 "metadata": {"t3dd": {"kind": "module", "module": {"name": "link"}}}},
                {"id": "tests", "name": "tester", "version": "1.0.0"}
              ],
              "resolve": {"root": "game", "nodes": []}
            }"#,
        )?;
        let index = PackageIndex::from_metadata(&description, Path::new("cargo"))?;
        // A test of the game turns on `rollback`; the build does not.
        let tree = "0game v0.1.0 (/w/game)|t3dd-test|\n1t3dd_frame v0.0.0 (/w/frame)||\n\
                    1t3dd_link v0.0.0 (/w/link)||\n2t3dd_frame v0.0.0 (/w/frame)|| (*)\n";
        let graph = ResolvedGraph::from_tree(tree, &index, Path::new("cargo"))?;
        let names: Vec<&str> = graph
            .linked
            .iter()
            .map(|package| package.name.as_str())
            .collect();
        assert_eq!(names, ["t3dd_frame", "t3dd_link"]);
        assert_eq!(graph.root_features, ["t3dd-test"]);
        let modules: Vec<(&str, Option<&str>)> = graph
            .modules()
            .map(|(name, package)| (name, package.code_name.as_deref()))
            .collect();
        assert_eq!(modules, [("link", Some("link"))]);
        assert!(!graph.socle_option_on("rollback"));
        assert_eq!(index.declared_features["t3dd-test"], ["dep:link"]);
        // The dependencies of its own code, by their keys in its manifest.
        let declared: Vec<(&str, &str, bool)> = index
            .dependencies
            .iter()
            .map(|dependency| {
                (
                    dependency.key.as_str(),
                    dependency.package.as_str(),
                    dependency.optional,
                )
            })
            .collect();
        assert_eq!(
            declared,
            [
                ("link", "t3dd_link", true),
                ("t3dd_frame", "t3dd_frame", false)
            ]
        );
        // The same tree in another order gives the same hash; another feature, another one.
        let reordered = "0game v0.1.0 (/x/game)|t3dd-test|\n1t3dd_link v0.0.0 (/x/link)||\n\
                         2t3dd_frame v0.0.0 (/x/frame)||\n1t3dd_frame v0.0.0 (/x/frame)|| (*)\n";
        assert_eq!(
            ResolvedGraph::from_tree(reordered, &index, Path::new("cargo"))?.hash,
            graph.hash
        );
        let rollback = tree.replace(
            "1t3dd_frame v0.0.0 (/w/frame)||",
            "1t3dd_frame v0.0.0 (/w/frame)|rollback|",
        );
        let with_option = ResolvedGraph::from_tree(&rollback, &index, Path::new("cargo"))?;
        assert!(with_option.socle_option_on("rollback"));
        assert_ne!(with_option.hash, graph.hash);
        // The explanations of the commands follow the option of the reflection alone.
        assert!(!graph.descriptions_on());
        let texts = format!("{tree}1t3dd_reflect v0.0.0 (/w/reflect)|descriptions|\n");
        assert!(ResolvedGraph::from_tree(&texts, &index, Path::new("cargo"))?.descriptions_on());
        let elsewhere = tree.replace(
            "1t3dd_frame v0.0.0 (/w/frame)||",
            "1t3dd_frame v0.0.0 (/w/frame)|descriptions|",
        );
        assert!(
            !ResolvedGraph::from_tree(&elsewhere, &index, Path::new("cargo"))?.descriptions_on()
        );
        // Without `t3dd-test`, the game no longer links the module itself, which the frame
        // still brings: its code cannot name it.
        let through = "0game v0.1.0 (/w/game)||\n1t3dd_frame v0.0.0 (/w/frame)||\n\
                       2t3dd_link v0.0.0 (/w/link)||\n";
        let indirect = ResolvedGraph::from_tree(through, &index, Path::new("cargo"))?;
        let modules: Vec<(&str, Option<&str>)> = indirect
            .modules()
            .map(|(name, package)| (name, package.code_name.as_deref()))
            .collect();
        assert_eq!(modules, [("link", None)]);
        Ok(())
    }
}
