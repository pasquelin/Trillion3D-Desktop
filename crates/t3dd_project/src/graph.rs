//! The graph Cargo resolves for a game, for one target and one set of its features: the
//! packages a build of it links, the features each has on, and the content hash of all of
//! it. A dependency that no feature turns on is not in that graph, so a module the build
//! does not take is neither compiled nor linked (docs/design/core.md §3.2).

use std::collections::{BTreeMap, BTreeSet};
use std::path::Path;

use serde_json::Value;
use t3dd_base::EngineError;
use t3dd_collections::{ContentHash, ContentHasher};

use crate::programs::output_invalid;

/// The kind of crate of the foundation (`[package.metadata.t3dd] kind`).
const SOCLE_KIND: &str = "socle";

/// The kind of crate that is a module.
const MODULE_KIND: &str = "module";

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
}

/// The graph Cargo resolved for a game.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct ResolvedGraph {
    /// The features of the game that are on, in the order of their names.
    pub root_features: Vec<String>,
    /// The features the game declares, each with what it turns on.
    pub declared_features: BTreeMap<String, Vec<String>>,
    /// The packages a build links, the game left out, in the order of their names.
    pub linked: Vec<LinkedPackage>,
    /// The content hash of the graph: every linked package, the game included, with its
    /// version, its features and its links; never a path, so that it is the same on every
    /// machine.
    pub hash: ContentHash,
}

impl ResolvedGraph {
    /// Reads the graph from the description Cargo printed; `cargo` names the program in
    /// an error.
    pub fn from_metadata(description: &Value, cargo: &Path) -> Result<Self, EngineError> {
        let unreadable = |what: &str| output_invalid(cargo, what);
        let packages = description
            .get("packages")
            .and_then(Value::as_array)
            .ok_or_else(|| unreadable("the packages of the game"))?;
        let by_id: BTreeMap<&str, &Value> = packages
            .iter()
            .filter_map(|package| Some((package.get("id")?.as_str()?, package)))
            .collect();
        let resolve = description
            .get("resolve")
            .ok_or_else(|| unreadable("the resolved graph of the game"))?;
        let root = resolve
            .get("root")
            .and_then(Value::as_str)
            .ok_or_else(|| unreadable("the package of the game"))?;

        // Each node: the features it is built with, and the packages it links.
        let mut nodes: BTreeMap<&str, (Vec<String>, Vec<&str>)> = BTreeMap::new();
        for node in resolve
            .get("nodes")
            .and_then(Value::as_array)
            .ok_or_else(|| unreadable("the nodes of the resolved graph"))?
        {
            let id = node
                .get("id")
                .and_then(Value::as_str)
                .ok_or_else(|| unreadable("the id of a node"))?;
            let mut features: Vec<String> = node
                .get("features")
                .and_then(Value::as_array)
                .map(|features| {
                    features
                        .iter()
                        .filter_map(Value::as_str)
                        .map(str::to_owned)
                        .collect()
                })
                .unwrap_or_default();
            features.sort();
            let mut links = Vec::new();
            for dependency in node
                .get("deps")
                .and_then(Value::as_array)
                .map(Vec::as_slice)
                .unwrap_or_default()
            {
                // Only what a build links: a dependency of the tests or of a build script
                // says nothing of the binary.
                let linked = dependency
                    .get("dep_kinds")
                    .and_then(Value::as_array)
                    .is_some_and(|kinds| {
                        kinds
                            .iter()
                            .any(|kind| kind.get("kind").is_none_or(Value::is_null))
                    });
                if linked && let Some(package) = dependency.get("pkg").and_then(Value::as_str) {
                    links.push(package);
                }
            }
            nodes.insert(id, (features, links));
        }

        let mut reached = BTreeSet::from([root]);
        let mut pending = vec![root];
        while let Some(id) = pending.pop() {
            for &next in nodes
                .get(id)
                .map(|(_, links)| links.as_slice())
                .unwrap_or_default()
            {
                if reached.insert(next) {
                    pending.push(next);
                }
            }
        }

        // Each reached package once: its description, its name and version, and its label
        // `name@version`. Every package a reached node links is reached too.
        let mut identities: BTreeMap<&str, (&Value, &str, &str, String)> = BTreeMap::new();
        for &id in &reached {
            let package = by_id
                .get(id)
                .copied()
                .ok_or_else(|| unreadable("a package of the graph"))?;
            let (Some(name), Some(version)) = (
                package.get("name").and_then(Value::as_str),
                package.get("version").and_then(Value::as_str),
            ) else {
                return Err(unreadable("the name and version of a package"));
            };
            identities.insert(id, (package, name, version, format!("{name}@{version}")));
        }

        let mut lines: Vec<String> = Vec::with_capacity(reached.len());
        let mut linked = Vec::with_capacity(reached.len());
        let mut root_features = Vec::new();
        for &id in &reached {
            let (package, name, version, label) = identities
                .get(id)
                .ok_or_else(|| unreadable("a package of the graph"))?;
            // Each id is reached once: its node is taken out, not copied.
            let (features, links) = nodes
                .remove(id)
                .ok_or_else(|| unreadable("a node of the resolved graph"))?;
            let mut linked_labels = links
                .iter()
                .map(|link| {
                    identities
                        .get(link)
                        .map(|(_, _, _, label)| label.as_str())
                        .ok_or_else(|| unreadable("a package of the graph"))
                })
                .collect::<Result<Vec<&str>, EngineError>>()?;
            linked_labels.sort_unstable();
            lines.push(format!(
                "{label}\n{}\n{}\n",
                features.join(","),
                linked_labels.join(",")
            ));
            if id == root {
                root_features = features;
                continue;
            }
            let project = package
                .get("metadata")
                .and_then(|metadata| metadata.get("t3dd"));
            let kind = project
                .and_then(|project| project.get("kind"))
                .and_then(Value::as_str);
            linked.push(LinkedPackage {
                name: (*name).to_owned(),
                version: (*version).to_owned(),
                features,
                socle: kind == Some(SOCLE_KIND),
                module: if kind == Some(MODULE_KIND) {
                    project
                        .and_then(|project| project.get("module"))
                        .and_then(|module| module.get("name"))
                        .and_then(Value::as_str)
                        .map(str::to_owned)
                } else {
                    None
                },
            });
        }
        lines.sort();
        let mut hasher = ContentHasher::new();
        for line in &lines {
            hasher.update(line.as_bytes());
        }
        linked.sort_by(|left, right| {
            (left.name.as_str(), left.version.as_str())
                .cmp(&(right.name.as_str(), right.version.as_str()))
        });

        let declared_features = by_id
            .get(root)
            .and_then(|package| package.get("features"))
            .and_then(Value::as_object)
            .map(|features| {
                features
                    .iter()
                    .map(|(name, enabled)| {
                        let enabled = enabled
                            .as_array()
                            .map(|entries| {
                                entries
                                    .iter()
                                    .filter_map(Value::as_str)
                                    .map(str::to_owned)
                                    .collect()
                            })
                            .unwrap_or_default();
                        (name.clone(), enabled)
                    })
                    .collect()
            })
            .unwrap_or_default();

        Ok(Self {
            root_features,
            declared_features,
            linked,
            hash: hasher.finish(),
        })
    }

    /// The modules the build links, by module name, each with its package.
    pub fn modules(&self) -> impl Iterator<Item = (&str, &LinkedPackage)> {
        self.linked
            .iter()
            .filter_map(|package| Some((package.module.as_deref()?, package)))
    }

    /// Whether a crate of the foundation is built with its option `option`.
    pub fn socle_option_on(&self, option: &str) -> bool {
        self.linked.iter().any(|package| {
            package.socle && package.features.iter().any(|feature| feature == option)
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn graph_follows_linked_dependencies_only() -> Result<(), Box<dyn std::error::Error>> {
        let description: Value = serde_json::from_str(
            r#"{
              "packages": [
                {"id": "game", "name": "game", "version": "0.1.0", "features": {"t3dd-test": ["dep:link"]}},
                {"id": "frame", "name": "t3dd_frame", "version": "0.0.0", "metadata": {"t3dd": {"kind": "socle"}}},
                {"id": "link", "name": "t3dd_link", "version": "0.0.0",
                 "metadata": {"t3dd": {"kind": "module", "module": {"name": "link"}}}},
                {"id": "macro", "name": "helper", "version": "1.0.0"},
                {"id": "tests", "name": "tester", "version": "1.0.0"}
              ],
              "resolve": {
                "root": "game",
                "nodes": [
                  {"id": "game", "features": ["t3dd-test"], "deps": [
                    {"pkg": "link", "dep_kinds": [{"kind": null}]},
                    {"pkg": "tests", "dep_kinds": [{"kind": "dev"}]},
                    {"pkg": "macro", "dep_kinds": [{"kind": "build"}]}
                  ]},
                  {"id": "link", "features": [], "deps": [{"pkg": "frame", "dep_kinds": [{"kind": null, "target": null}]}]},
                  {"id": "frame", "features": ["rollback"], "deps": []},
                  {"id": "macro", "features": [], "deps": []},
                  {"id": "tests", "features": [], "deps": []}
                ]
              }
            }"#,
        )?;
        let graph = ResolvedGraph::from_metadata(&description, Path::new("cargo"))?;
        let names: Vec<&str> = graph
            .linked
            .iter()
            .map(|package| package.name.as_str())
            .collect();
        assert_eq!(names, ["t3dd_frame", "t3dd_link"]);
        assert_eq!(graph.root_features, ["t3dd-test"]);
        assert_eq!(
            graph.modules().map(|(name, _)| name).collect::<Vec<_>>(),
            ["link"]
        );
        assert!(graph.socle_option_on("rollback"));
        assert!(!graph.socle_option_on("replication"));
        assert_eq!(graph.declared_features["t3dd-test"], ["dep:link"]);
        Ok(())
    }
}
