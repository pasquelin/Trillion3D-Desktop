//! The layers and the cycles: a crate may depend on crates of its own layer or of a lower
//! one, never of a higher one, and nothing depends in a circle.
//!
//! The layer of a crate is declared three times: in the table of crates, which is the
//! authority; in the manifest of the crate; and in the generated map of the crates. The
//! three must agree, so that none of them can be bent to let a dependency through.
//!
//! The dependencies are the ones Cargo reports, of every kind: a test that reaches up a
//! layer couples the two crates as surely as the library does.
//!
//! A crate taken from a path outside the workspace escapes the layers, and `cargo deny`
//! does not stop it: its check of sources does not look at a dependency on a path, and
//! its check of licences skips a crate marked `publish = false`, as the configuration of
//! this repository asks. Two checks stand in for it here:
//!
//! - a member may depend on a path only where another member lives, whatever the kind of
//!   the dependency;
//! - every package the lock file lists without a source, that is, taken from a path, must
//!   be a member: this also catches a crate a `[patch]` or a `[replace]` takes from a
//!   path, which the manifests of the members name as a crate of a registry.
//!
//! A crate replaced through the `paths` key of the configuration of Cargo appears in
//! neither: the check of `cargo_paths` refuses the key itself.
//!
//! One edge is left out of the search of the cycles: the dependency of tests of a crate on
//! itself that turns on its option `test-support` alone (`test_support`).

use std::collections::BTreeSet;

use crate::workspace::{DeclaredLayer, DependencyKind, Edge, Workspace};

use super::read::{Declarations, ENGINE_DIRECTORY};
use super::violation::Violation;

/// Where a member of the workspace stands with respect to the layers.
#[derive(Clone, Copy, PartialEq, Eq)]
enum Placement {
    /// It lives outside the engine directory: it has no layer.
    Outside,
    /// A crate of the engine the table does not list: its layer is unknown.
    Unlisted,
    /// A crate of the engine, in the layer the table gives it.
    Layer(u32),
}

/// What the check of the layers counted.
pub struct LayerCounts {
    /// Number of members that are layered crates of the engine.
    pub engine_crates: usize,
    /// Number of dependencies members declare on one another.
    pub dependencies: usize,
}

/// Compares the workspace with the declarations, and adds what breaks the layers to
/// `violations`; the edge of tests of each member of `self_tests` to itself is no cycle.
/// Reads nothing: everything is given.
pub fn check(
    workspace: &Workspace,
    declarations: &Declarations,
    self_tests: &BTreeSet<&str>,
    violations: &mut Vec<Violation>,
) -> LayerCounts {
    let (table, map) = (&declarations.table, &declarations.map);
    let engine_directory = workspace.root.join(ENGINE_DIRECTORY);
    let members = workspace.members();

    // Where each member stands, by its index; and the names of the crates of the engine,
    // sorted because the members are, to find the lines of the table no crate answers.
    let mut placements = Vec::with_capacity(members.len());
    let mut engine_names = Vec::with_capacity(members.len());
    for member in members {
        if let Some(DeclaredLayer::Malformed(written)) = &member.declared_layer {
            violations.push(Violation::MalformedLayer {
                name: member.name.clone(),
                written: written.clone(),
            });
        }
        let placement = if !member.directory().starts_with(&engine_directory) {
            Placement::Outside
        } else if let Some(&expected) = table.get(&member.name) {
            // The layer the manifest declares, when it disagrees; a malformed declaration
            // is already reported, under its own name.
            let disagreeing = match &member.declared_layer {
                None => Some(None),
                Some(DeclaredLayer::Number(layer)) => (*layer != expected).then_some(Some(*layer)),
                Some(DeclaredLayer::Malformed(_)) => None,
            };
            if let Some(manifest) = disagreeing {
                violations.push(Violation::ManifestDisagrees {
                    name: member.name.clone(),
                    table: expected,
                    manifest,
                });
            }
            let listed = map.get(&member.name).copied();
            if listed != Some(expected) {
                violations.push(Violation::MapDisagrees {
                    name: member.name.clone(),
                    table: expected,
                    map: listed,
                });
            }
            Placement::Layer(expected)
        } else {
            violations.push(Violation::MissingFromTable {
                name: member.name.clone(),
            });
            Placement::Unlisted
        };
        if placement != Placement::Outside {
            engine_names.push(member.name.as_str());
        }
        placements.push(placement);
    }

    for name in table.keys() {
        if engine_names.binary_search(&name.as_str()).is_err() {
            violations.push(Violation::MissingFromWorkspace { name: name.clone() });
        }
    }
    for name in map.keys().filter(|name| !table.contains_key(*name)) {
        violations.push(Violation::MapNamesUnknownCrate { name: name.clone() });
    }

    // The indices of the edges are those of the members: `Workspace::edges` numbers them.
    let edges = workspace.edges();
    let name_of = |index: usize| members[index].name.clone();
    for edge in &edges {
        match (placements[edge.from], placements[edge.to]) {
            (Placement::Layer(from_layer), Placement::Layer(to_layer)) if to_layer > from_layer => {
                violations.push(Violation::UpwardDependency {
                    from: name_of(edge.from),
                    from_layer,
                    to: name_of(edge.to),
                    to_layer,
                    kind: edge.kind,
                });
            }
            // A crate of the engine, listed or not, never depends on what lives outside.
            (Placement::Layer(_) | Placement::Unlisted, Placement::Outside) => {
                violations.push(Violation::EngineDependsOnTooling {
                    from: name_of(edge.from),
                    to: name_of(edge.to),
                    kind: edge.kind,
                });
            }
            // Anything else is allowed, or cannot be judged by layer: a crate without a line
            // in the table is already reported.
            _ => {}
        }
    }

    for (from, dependency) in workspace.foreign_path_dependencies() {
        let path = &dependency.directory;
        violations.push(Violation::PathOutsideWorkspace {
            from: name_of(from),
            path: path
                .strip_prefix(&workspace.root)
                .unwrap_or(path)
                .to_path_buf(),
            kind: dependency.kind,
        });
    }

    for package in &declarations.locked {
        if !package.has_source && workspace.member(&package.name).is_none() {
            violations.push(Violation::PathPackageOutsideWorkspace {
                name: package.name.clone(),
                version: package.version.clone(),
            });
        }
    }

    let circling: Vec<Edge> = edges
        .iter()
        .copied()
        .filter(|edge| {
            !(edge.from == edge.to
                && edge.kind == DependencyKind::Development
                && self_tests.contains(members[edge.from].name.as_str()))
        })
        .collect();
    for cycle in find_cycles(members.len(), &circling) {
        violations.push(Violation::Cycle {
            path: cycle.into_iter().map(name_of).collect(),
        });
    }

    LayerCounts {
        engine_crates: engine_names.len(),
        dependencies: edges.len(),
    }
}

/// Progress of the search on one node.
#[derive(Clone, Copy, PartialEq, Eq)]
enum Visit {
    /// Not reached yet.
    Unseen,
    /// On the path being explored.
    OnPath,
    /// Explored, with everything it reaches.
    Done,
}

/// Finds the circles of a graph of `count` nodes: one per edge that closes a circle,
/// each as the nodes it goes through, in order.
///
/// A depth-first search that keeps its own stack: the depth of the graph does not bound
/// what it can walk. Every edge must join two of the `count` nodes.
fn find_cycles(count: usize, edges: &[Edge]) -> Vec<Vec<usize>> {
    let mut successors = vec![Vec::new(); count];
    for edge in edges {
        successors[edge.from].push(edge.to);
    }
    for list in &mut successors {
        list.sort_unstable();
        list.dedup();
    }

    let mut cycles = Vec::new();
    let mut state = vec![Visit::Unseen; count];
    // The path being explored: each of its nodes, with the next of its successors to try.
    let mut path: Vec<(usize, usize)> = Vec::new();
    for start in 0..count {
        if state[start] != Visit::Unseen {
            continue;
        }
        state[start] = Visit::OnPath;
        path.push((start, 0));
        while let Some((node, cursor)) = path.last_mut() {
            let node = *node;
            let successor = successors[node].get(*cursor).copied();
            *cursor += 1;
            let Some(successor) = successor else {
                state[node] = Visit::Done;
                path.pop();
                continue;
            };
            match state[successor] {
                Visit::Unseen => {
                    state[successor] = Visit::OnPath;
                    path.push((successor, 0));
                }
                Visit::OnPath => {
                    if let Some(opening) =
                        path.iter().position(|&(on_path, _)| on_path == successor)
                    {
                        cycles.push(
                            path[opening..]
                                .iter()
                                .map(|&(on_path, _)| on_path)
                                .collect(),
                        );
                    }
                }
                Visit::Done => {}
            }
        }
    }
    cycles
}

#[cfg(test)]
mod tests {
    use std::path::{Path, PathBuf};

    use super::*;
    use crate::crate_graph::read::tests::{LOCK, layers};
    use crate::crate_graph::read::{LOCK_FILE, Layers, parse_lock};
    use crate::error::Result;
    use crate::workspace::{DependencyKind, Member, PathDependency};

    const ROOT: &str = "/w";

    fn member(directory: &str, name: &str, layer: Option<u32>, uses: &[(&str, &str)]) -> Member {
        let kind = DependencyKind::Normal;
        Member {
            name: name.to_owned(),
            manifest: Path::new(ROOT)
                .join(directory)
                .join(name)
                .join("Cargo.toml"),
            declared_layer: layer.map(DeclaredLayer::Number),
            targets: Vec::new(),
            path_dependencies: uses
                .iter()
                .map(|(directory, name)| PathDependency {
                    directory: Path::new(ROOT).join(directory).join(name),
                    kind,
                })
                .collect(),
        }
    }

    fn workspace(members: Vec<Member>) -> Workspace {
        let names = members.iter().map(|member| member.name.clone()).collect();
        Workspace::new(
            PathBuf::from(ROOT),
            Path::new(ROOT).join("target"),
            members,
            names,
        )
    }

    fn edge(from: usize, to: usize) -> Edge {
        Edge {
            from,
            to,
            kind: DependencyKind::Normal,
        }
    }

    /// The declarations of `table` and `map`, with an empty lock file.
    fn declarations(table: Layers, map: Layers) -> Declarations {
        Declarations {
            table,
            map,
            locked: Vec::new(),
        }
    }

    fn inspect(
        workspace: &Workspace,
        declarations: &Declarations,
    ) -> (Vec<Violation>, LayerCounts) {
        let mut violations = Vec::new();
        let counts = check(workspace, declarations, &BTreeSet::new(), &mut violations);
        (violations, counts)
    }

    fn violations(workspace: &Workspace, declared: &[(&str, u32)]) -> Vec<Violation> {
        let declared = layers(declared);
        inspect(workspace, &declarations(declared.clone(), declared)).0
    }

    #[test]
    fn accepts_dependencies_that_go_down_or_stay_level() {
        let workspace = workspace(vec![
            member("crates", "base", Some(0), &[]),
            member("crates", "also_base", Some(0), &[("crates", "base")]),
            member(
                "crates",
                "top",
                Some(5),
                &[("crates", "base"), ("crates", "also_base")],
            ),
            member("", "tool", None, &[("crates", "top")]),
        ]);
        let declared = layers(&[("base", 0), ("also_base", 0), ("top", 5)]);
        let (found, counts) = inspect(&workspace, &declarations(declared.clone(), declared));
        assert_eq!(found, []);
        assert_eq!(
            (
                workspace.members().len(),
                counts.engine_crates,
                counts.dependencies
            ),
            (4, 3, 4)
        );
    }

    #[test]
    fn refuses_a_dependency_on_a_higher_layer() {
        let workspace = workspace(vec![
            member("crates", "base", Some(0), &[("crates", "top")]),
            member("crates", "top", Some(5), &[]),
        ]);
        assert_eq!(
            violations(&workspace, &[("base", 0), ("top", 5)]),
            [Violation::UpwardDependency {
                from: "base".to_owned(),
                from_layer: 0,
                to: "top".to_owned(),
                to_layer: 5,
                kind: DependencyKind::Normal,
            }]
        );
    }

    #[test]
    fn refuses_a_cycle_even_inside_one_layer() {
        let workspace = workspace(vec![
            member("crates", "a", Some(1), &[("crates", "b")]),
            member("crates", "b", Some(1), &[("crates", "c")]),
            member("crates", "c", Some(1), &[("crates", "a")]),
            member("crates", "d", Some(1), &[("crates", "a")]),
        ]);
        let found = violations(&workspace, &[("a", 1), ("b", 1), ("c", 1), ("d", 1)]);
        let path = ["a", "b", "c"].map(str::to_owned).to_vec();
        assert_eq!(found, [Violation::Cycle { path }]);
        assert_eq!(
            found.first().map(ToString::to_string).as_deref(),
            Some("dependency cycle: `a` -> `b` -> `c` -> `a`")
        );
    }

    #[test]
    fn refuses_a_crate_that_depends_on_itself() {
        let workspace = workspace(vec![member("crates", "a", Some(1), &[("crates", "a")])]);
        assert_eq!(
            violations(&workspace, &[("a", 1)]),
            [Violation::Cycle {
                path: vec!["a".to_owned()]
            }]
        );
    }

    #[test]
    fn refuses_an_engine_crate_that_depends_on_tooling() {
        let workspace = workspace(vec![
            member("crates", "base", Some(0), &[("", "tool")]),
            member("", "tool", None, &[]),
        ]);
        assert_eq!(
            violations(&workspace, &[("base", 0)]),
            [Violation::EngineDependsOnTooling {
                from: "base".to_owned(),
                to: "tool".to_owned(),
                kind: DependencyKind::Normal,
            }]
        );
    }

    #[test]
    fn reports_both_faults_of_an_unlisted_crate_that_depends_on_tooling() {
        let workspace = workspace(vec![
            member("crates", "new", Some(0), &[("", "tool")]),
            member("", "tool", None, &[]),
        ]);
        assert_eq!(
            violations(&workspace, &[]),
            [
                Violation::MissingFromTable {
                    name: "new".to_owned()
                },
                Violation::EngineDependsOnTooling {
                    from: "new".to_owned(),
                    to: "tool".to_owned(),
                    kind: DependencyKind::Normal,
                },
            ]
        );
    }

    #[test]
    fn refuses_a_dependency_on_a_path_outside_the_workspace() {
        let mut base = member("crates", "base", Some(0), &[("crates", "core")]);
        for (place, kind) in [
            ("/elsewhere/normal", DependencyKind::Normal),
            ("/w/vendor/build", DependencyKind::Build),
            ("/elsewhere/dev", DependencyKind::Development),
            // Declared again, for one platform: the same dependency, reported once.
            ("/elsewhere/normal", DependencyKind::Normal),
        ] {
            base.path_dependencies.push(PathDependency {
                directory: PathBuf::from(place),
                kind,
            });
        }
        let workspace = workspace(vec![base, member("crates", "core", Some(0), &[])]);
        let outside = |path: &str, kind| Violation::PathOutsideWorkspace {
            from: "base".to_owned(),
            path: PathBuf::from(path),
            kind,
        };
        // Each kind is reported, each dependency once; the dependency on the member `core`
        // is not.
        let found = violations(&workspace, &[("base", 0), ("core", 0)]);
        assert_eq!(
            found,
            [
                outside("/elsewhere/normal", DependencyKind::Normal),
                outside("vendor/build", DependencyKind::Build),
                outside("/elsewhere/dev", DependencyKind::Development),
            ]
        );
        let message = found.first().map(ToString::to_string).unwrap_or_default();
        assert!(message.contains("`base`") && message.contains("/elsewhere/normal"));
    }

    #[test]
    fn refuses_a_package_a_patch_takes_from_a_path() -> Result<()> {
        let workspace = workspace(vec![member("crates", "base", Some(0), &[])]);
        let declared = layers(&[("base", 0)]);
        let (found, _) = inspect(
            &workspace,
            &Declarations {
                table: declared.clone(),
                map: declared,
                locked: parse_lock(LOCK, Path::new(LOCK_FILE))?,
            },
        );
        // The member, the crate of the registry and the crate of the repository pass.
        assert_eq!(
            found,
            [Violation::PathPackageOutsideWorkspace {
                name: "patched".to_owned(),
                version: "1.0.0".to_owned(),
            }]
        );
        let message = found[0].to_string();
        assert!(message.contains("`patched` 1.0.0"), "{message}");
        assert!(message.contains("[patch]"), "{message}");
        Ok(())
    }

    #[test]
    fn names_the_crate_whose_layer_is_not_a_number() {
        let mut odd = member("crates", "odd", None, &[]);
        odd.declared_layer = Some(DeclaredLayer::Malformed("\"2\"".to_owned()));
        let found = violations(&workspace(vec![odd]), &[("odd", 2)]);
        assert_eq!(
            found,
            [Violation::MalformedLayer {
                name: "odd".to_owned(),
                written: "\"2\"".to_owned()
            }]
        );
        let message = found.first().map(ToString::to_string).unwrap_or_default();
        assert!(message.contains("`odd`"), "{message}");
    }

    #[test]
    fn refuses_declarations_that_disagree() {
        let workspace = workspace(vec![
            member("crates", "raised", Some(4), &[]),
            member("crates", "silent", None, &[]),
            member("crates", "unlisted", Some(0), &[]),
            member("", "tool", None, &[]),
        ]);
        let table = layers(&[("raised", 1), ("silent", 2), ("gone", 3), ("tool", 5)]);
        let map = layers(&[("raised", 1), ("silent", 3), ("stale", 0)]);
        assert_eq!(
            inspect(&workspace, &declarations(table, map)).0,
            [
                Violation::ManifestDisagrees {
                    name: "raised".to_owned(),
                    table: 1,
                    manifest: Some(4)
                },
                Violation::ManifestDisagrees {
                    name: "silent".to_owned(),
                    table: 2,
                    manifest: None
                },
                Violation::MapDisagrees {
                    name: "silent".to_owned(),
                    table: 2,
                    map: Some(3)
                },
                Violation::MissingFromTable {
                    name: "unlisted".to_owned()
                },
                Violation::MissingFromWorkspace {
                    name: "gone".to_owned()
                },
                Violation::MissingFromWorkspace {
                    name: "tool".to_owned()
                },
                Violation::MapNamesUnknownCrate {
                    name: "stale".to_owned()
                },
            ]
        );
    }

    #[test]
    fn reports_one_cycle_per_edge_that_closes_one() {
        // 0 -> 1 -> 0 and 0 -> 2 -> 0.
        let edges = [edge(0, 1), edge(1, 0), edge(0, 2), edge(2, 0)];
        assert_eq!(find_cycles(3, &edges), [vec![0, 1], vec![0, 2]]);
    }

    #[test]
    fn finds_a_cycle_entered_from_outside_it() {
        // 0 leads into the circle 1 -> 2 -> 1, and is not part of it.
        let edges = [edge(0, 1), edge(1, 2), edge(2, 1)];
        assert_eq!(find_cycles(3, &edges), [vec![1, 2]]);
    }

    #[test]
    fn finds_no_cycle_among_nodes_without_edges() {
        assert!(find_cycles(4, &[]).is_empty());
        assert!(find_cycles(0, &[]).is_empty());
    }

    #[test]
    fn finds_no_cycle_in_a_deep_chain() {
        let count = 10_000;
        let edges: Vec<Edge> = (1..count).map(|node| edge(node - 1, node)).collect();
        assert!(find_cycles(count, &edges).is_empty());
    }
}
