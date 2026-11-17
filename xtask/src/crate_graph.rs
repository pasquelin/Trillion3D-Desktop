//! Verifies that the crates of the engine form layers, and that nothing depends in a
//! circle.
//!
//! A crate may depend on crates of its own layer or of a lower one, never of a higher one.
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
//! Not seen: a crate replaced through the `paths` key of the configuration of Cargo,
//! which appears in neither.

use std::collections::BTreeMap;
use std::fmt;
use std::fs;
use std::path::{Path, PathBuf};

use crate::error::{Error, Result};
use crate::json::Value;
use crate::workspace::{DeclaredLayer, DependencyKind, Edge, Workspace};

/// Directory, under the workspace root, that holds the layered crates of the engine.
/// A member that lives elsewhere (tooling, examples, benchmarks) has no layer: it may
/// depend on any crate of the engine, and no crate of the engine may depend on it.
const ENGINE_DIRECTORY: &str = "crates";

/// The table of crates, under the workspace root: one line per crate, columns separated
/// by tabulations. It is the authority on the layer of a crate.
const LAYER_TABLE: &str = "tools/crates.tsv";

/// Column of the table that holds the name of the crate, counted from zero.
const TABLE_NAME_COLUMN: usize = 0;

/// Column of the table that holds the layer of the crate, counted from zero.
const TABLE_LAYER_COLUMN: usize = 2;

/// First character of a comment line of the table.
const TABLE_COMMENT: char = '#';

/// The lock file of the workspace, under its root: it lists every package a build uses.
const LOCK_FILE: &str = "Cargo.lock";

/// What starts a package in the lock file.
const LOCK_PACKAGE_HEADER: &str = "[[package]]";

/// What starts any table of the lock file.
const LOCK_TABLE_START: char = '[';

/// What separates a key from its value in the lock file.
const LOCK_KEY_SEPARATOR: char = '=';

/// What encloses a text value in the lock file.
const LOCK_QUOTE: char = '"';

/// The generated map of the crates, under the workspace root.
const LAYER_MAP: &str = "docs/architecture/crates.md";

/// What starts, in the map, the heading of the section that lists the crates of a layer.
const MAP_LAYER_HEADING: &str = "### Couche ";

/// What starts any heading of the map.
const MAP_HEADING: char = '#';

/// What starts, in a section of the map, the table row of a crate: its name follows, up
/// to the closing backquote.
const MAP_CRATE_ROW: &str = "| `";

/// The layer of each crate, by name, as one declaration file gives it.
type Layers = BTreeMap<String, u32>;

/// One way the workspace breaks the layering.
#[derive(Debug, PartialEq, Eq)]
pub enum Violation {
    /// A crate of the engine has no line in the table of crates.
    MissingFromTable {
        /// The crate.
        name: String,
    },
    /// A line of the table names a crate that is not in the engine directory.
    MissingFromWorkspace {
        /// The name in the table.
        name: String,
    },
    /// The manifest of a crate does not declare the layer the table gives it.
    ManifestDisagrees {
        /// The crate.
        name: String,
        /// Its layer in the table.
        table: u32,
        /// The layer its manifest declares, if any.
        manifest: Option<u32>,
    },
    /// The map does not show a crate in the layer the table gives it.
    MapDisagrees {
        /// The crate.
        name: String,
        /// Its layer in the table.
        table: u32,
        /// The layer under which the map lists it, if it does.
        map: Option<u32>,
    },
    /// The manifest of a crate declares a layer that is not a layer number.
    MalformedLayer {
        /// The crate.
        name: String,
        /// What its manifest writes, as JSON.
        written: String,
    },
    /// The map lists a crate the table does not know.
    MapNamesUnknownCrate {
        /// The name in the map.
        name: String,
    },
    /// A crate depends on a crate of a higher layer.
    UpwardDependency {
        /// The crate that declares the dependency.
        from: String,
        /// Its layer.
        from_layer: u32,
        /// The crate depended on.
        to: String,
        /// Its layer, higher.
        to_layer: u32,
        /// How the dependency is used.
        kind: DependencyKind,
    },
    /// A crate of the engine depends on a member that lives outside the engine.
    EngineDependsOnTooling {
        /// The crate of the engine.
        from: String,
        /// The member outside the engine.
        to: String,
        /// How the dependency is used.
        kind: DependencyKind,
    },
    /// A member depends on a path where no member of the workspace lives.
    PathOutsideWorkspace {
        /// The member that declares the dependency.
        from: String,
        /// The path it declares, relative to the workspace root when it lies under it.
        path: PathBuf,
        /// How the dependency is used.
        kind: DependencyKind,
    },
    /// The lock file lists a package taken from a path that is not a member.
    PathPackageOutsideWorkspace {
        /// The name of the package.
        name: String,
        /// Its version.
        version: String,
    },
    /// Crates depend on one another in a circle.
    Cycle {
        /// The crates of the circle, each depending on the next, the last on the first.
        path: Vec<String>,
    },
}

impl Violation {
    /// A stable identifier of the kind of violation, for a program that reads the result.
    pub fn identifier(&self) -> &'static str {
        match self {
            Self::MissingFromTable { .. } => "missing-from-table",
            Self::MissingFromWorkspace { .. } => "missing-from-workspace",
            Self::ManifestDisagrees { .. } => "manifest-disagrees",
            Self::MapDisagrees { .. } => "map-disagrees",
            Self::MalformedLayer { .. } => "malformed-layer",
            Self::MapNamesUnknownCrate { .. } => "map-names-unknown-crate",
            Self::UpwardDependency { .. } => "upward-dependency",
            Self::EngineDependsOnTooling { .. } => "engine-depends-on-tooling",
            Self::PathOutsideWorkspace { .. } => "path-outside-workspace",
            Self::PathPackageOutsideWorkspace { .. } => "path-package-outside-workspace",
            Self::Cycle { .. } => "cycle",
        }
    }
}

impl fmt::Display for Violation {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::MissingFromTable { name } => {
                write!(
                    formatter,
                    "`{name}` is in `{ENGINE_DIRECTORY}/` but not in `{LAYER_TABLE}`"
                )
            }
            Self::MissingFromWorkspace { name } => write!(
                formatter,
                "`{LAYER_TABLE}` lists `{name}`, which is not a crate of `{ENGINE_DIRECTORY}/`"
            ),
            Self::ManifestDisagrees {
                name,
                table,
                manifest,
            } => {
                write!(
                    formatter,
                    "`{LAYER_TABLE}` puts `{name}` in layer {table}, its manifest "
                )?;
                match manifest {
                    Some(layer) => write!(formatter, "declares layer {layer}"),
                    None => write!(formatter, "declares no layer"),
                }
            }
            Self::MapDisagrees { name, table, map } => {
                write!(
                    formatter,
                    "`{LAYER_TABLE}` puts `{name}` in layer {table}, `{LAYER_MAP}` "
                )?;
                match map {
                    Some(layer) => write!(formatter, "lists it in layer {layer}")?,
                    None => write!(formatter, "does not list it")?,
                }
                write!(formatter, ": regenerate the map from the table")
            }
            Self::MalformedLayer { name, written } => write!(
                formatter,
                "the manifest of `{name}` declares the layer {written}, which is not a layer \
                 number"
            ),
            Self::MapNamesUnknownCrate { name } => write!(
                formatter,
                "`{LAYER_MAP}` lists `{name}`, which `{LAYER_TABLE}` does not: regenerate the \
                 map from the table"
            ),
            Self::UpwardDependency {
                from,
                from_layer,
                to,
                to_layer,
                kind,
            } => write!(
                formatter,
                "`{from}` (layer {from_layer}) depends on `{to}` (layer {to_layer}), a higher \
                 layer ({} dependency)",
                kind.label()
            ),
            Self::EngineDependsOnTooling { from, to, kind } => write!(
                formatter,
                "`{from}`, a crate of the engine, depends on `{to}`, which lives outside \
                 `{ENGINE_DIRECTORY}/` ({} dependency)",
                kind.label()
            ),
            Self::PathOutsideWorkspace { from, path, kind } => write!(
                formatter,
                "`{from}` depends on the path `{}`, where no member of the workspace lives \
                 ({} dependency): make it a member, or take the crate from a registry",
                path.display(),
                kind.label()
            ),
            Self::PathPackageOutsideWorkspace { name, version } => write!(
                formatter,
                "`{LOCK_FILE}` lists `{name}` {version}, taken from a path outside the \
                 workspace by a dependency, a `[patch]` or a `[replace]`: make it a member, or \
                 take the crate from a registry"
            ),
            Self::Cycle { path } => {
                write!(formatter, "dependency cycle: ")?;
                for name in path {
                    write!(formatter, "`{name}` -> ")?;
                }
                match path.first() {
                    Some(first) => write!(formatter, "`{first}`"),
                    None => Ok(()),
                }
            }
        }
    }
}

/// What the verification found.
#[derive(Debug)]
pub struct Report {
    /// Number of members of the workspace.
    pub members: usize,
    /// Number of those that are layered crates of the engine.
    pub engine_crates: usize,
    /// Number of dependencies members declare on one another.
    pub dependencies: usize,
    /// Every way the workspace breaks the layering; empty when it holds.
    pub violations: Vec<Violation>,
}

impl Report {
    /// The report as a JSON value.
    pub fn to_json(&self) -> Value {
        let violations = self
            .violations
            .iter()
            .map(|violation| {
                Value::object([
                    ("kind", Value::string(violation.identifier())),
                    ("message", Value::string(violation.to_string())),
                ])
            })
            .collect();
        Value::object([
            ("members", Value::count(self.members)),
            ("engine_crates", Value::count(self.engine_crates)),
            ("dependencies", Value::count(self.dependencies)),
            (
                "layered_and_acyclic",
                Value::Bool(self.violations.is_empty()),
            ),
            ("violations", Value::Array(violations)),
        ])
    }
}

/// Verifies the workspace against the layer declarations found under its root.
pub fn verify(workspace: &Workspace) -> Result<Report> {
    let table_path = workspace.root.join(LAYER_TABLE);
    let table = fs::read_to_string(&table_path).map_err(Error::io("read", &table_path))?;
    let map_path = workspace.root.join(LAYER_MAP);
    let map = fs::read_to_string(&map_path).map_err(Error::io("read", &map_path))?;
    // Without a lock file, the packages taken from a path cannot be checked: that is an
    // error, not a success.
    let lock_path = workspace.root.join(LOCK_FILE);
    let lock = fs::read_to_string(&lock_path).map_err(Error::io("read", &lock_path))?;
    Ok(inspect(
        workspace,
        &Declarations {
            table: parse_table(&table, &table_path)?,
            map: parse_map(&map, &map_path)?,
            locked: parse_lock(&lock, &lock_path)?,
        },
    ))
}

/// What the files of the workspace declare: the layers in the table and in the map, and
/// the packages in the lock file.
struct Declarations {
    table: Layers,
    map: Layers,
    locked: Vec<LockedPackage>,
}

/// A package the lock file lists.
#[derive(Debug, PartialEq)]
struct LockedPackage {
    name: String,
    version: String,
    /// Whether the lock file gives it a source: a registry or a repository. A package
    /// without one is taken from a path.
    has_source: bool,
}

/// Reads the packages of the lock file: the name, the version and whether there is a
/// source, in each `[[package]]` table. Any other table ends a package.
fn parse_lock(text: &str, path: &Path) -> Result<Vec<LockedPackage>> {
    // The package being read: the line of its header, its name, version and source.
    type Open = (usize, Option<String>, Option<String>, bool);
    let close = |open: Open| -> Result<LockedPackage> {
        let (index, name, version, has_source) = open;
        match (name, version) {
            (Some(name), Some(version)) => Ok(LockedPackage {
                name,
                version,
                has_source,
            }),
            _ => Err(declaration(path, index)(
                "a package without a name or a version".to_owned(),
            )),
        }
    };
    let mut packages = Vec::new();
    let mut open: Option<Open> = None;
    for (index, line) in text.lines().enumerate() {
        let line = line.trim();
        if line.starts_with(LOCK_TABLE_START) {
            if let Some(package) = open.take() {
                packages.push(close(package)?);
            }
            if line == LOCK_PACKAGE_HEADER {
                open = Some((index, None, None, false));
            }
            continue;
        }
        let Some((_, name, version, has_source)) = open.as_mut() else {
            continue;
        };
        let Some((key, value)) = line.split_once(LOCK_KEY_SEPARATOR) else {
            continue;
        };
        let text_value = || {
            value
                .trim()
                .strip_prefix(LOCK_QUOTE)
                .and_then(|value| value.strip_suffix(LOCK_QUOTE))
                .map(str::to_owned)
        };
        match key.trim() {
            "name" => *name = text_value(),
            "version" => *version = text_value(),
            "source" => *has_source = true,
            _ => {}
        }
    }
    if let Some(package) = open {
        packages.push(close(package)?);
    }
    Ok(packages)
}

/// Reads the table of crates: the layer of each crate it lists.
fn parse_table(text: &str, path: &Path) -> Result<Layers> {
    let mut layers = Layers::new();
    for (index, line) in text.lines().enumerate() {
        if line.trim().is_empty() || line.starts_with(TABLE_COMMENT) {
            continue;
        }
        let error = declaration(path, index);
        let column = |number: usize| line.split('\t').nth(number).map(str::trim);
        let (Some(name), Some(layer)) = (column(TABLE_NAME_COLUMN), column(TABLE_LAYER_COLUMN))
        else {
            return Err(error(
                "too few columns for a crate and its layer".to_owned(),
            ));
        };
        insert_once(&mut layers, name, parse_layer(layer, &error)?, &error)?;
    }
    Ok(layers)
}

/// The error for the line at `index`, counted from zero, of the declaration file at `path`.
fn declaration(path: &Path, index: usize) -> impl Fn(String) -> Error {
    move |reason| Error::Declaration {
        path: path.to_path_buf(),
        line: index + 1,
        reason,
    }
}

/// Reads a layer number.
fn parse_layer(text: &str, error: &impl Fn(String) -> Error) -> Result<u32> {
    text.parse()
        .map_err(|_| error(format!("`{text}` is not a layer number")))
}

/// Records the layer of a crate, which the file must name only once.
fn insert_once(
    layers: &mut Layers,
    name: &str,
    layer: u32,
    error: &impl Fn(String) -> Error,
) -> Result<()> {
    match layers.insert(name.to_owned(), layer) {
        None => Ok(()),
        Some(_) => Err(error(format!("`{name}` is listed twice"))),
    }
}

/// Reads the map of the crates: the layer under which it lists each crate.
fn parse_map(text: &str, path: &Path) -> Result<Layers> {
    let mut layers = Layers::new();
    let mut section = None;
    for (index, line) in text.lines().enumerate() {
        let error = declaration(path, index);
        if let Some(heading) = line.strip_prefix(MAP_LAYER_HEADING) {
            let number = heading.split_whitespace().next().unwrap_or_default();
            section = Some(parse_layer(number, &error)?);
        } else if line.starts_with(MAP_HEADING) {
            section = None;
        } else if let (Some(layer), Some(row)) = (section, line.strip_prefix(MAP_CRATE_ROW)) {
            let Some((name, _)) = row.split_once('`') else {
                return Err(error(
                    "a crate name is not closed by a backquote".to_owned(),
                ));
            };
            insert_once(&mut layers, name, layer, &error)?;
        }
    }
    Ok(layers)
}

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

/// Compares the workspace with the declarations. Reads nothing: everything is given.
fn inspect(workspace: &Workspace, declarations: &Declarations) -> Report {
    let (table, map) = (&declarations.table, &declarations.map);
    let engine_directory = workspace.root.join(ENGINE_DIRECTORY);
    let members = workspace.members();
    let mut violations = Vec::new();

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

    for cycle in find_cycles(members.len(), &edges) {
        violations.push(Violation::Cycle {
            path: cycle.into_iter().map(name_of).collect(),
        });
    }

    Report {
        members: members.len(),
        engine_crates: engine_names.len(),
        dependencies: edges.len(),
        violations,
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
    use std::path::PathBuf;

    use super::*;
    use crate::process;
    use crate::test_support::{TemporaryDirectory, package_manifest};
    use crate::workspace::{Member, PathDependency};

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

    fn layers(entries: &[(&str, u32)]) -> Layers {
        entries
            .iter()
            .map(|(name, layer)| ((*name).to_owned(), *layer))
            .collect()
    }

    /// The declarations of `table` and `map`, with an empty lock file.
    fn declarations(table: Layers, map: Layers) -> Declarations {
        Declarations {
            table,
            map,
            locked: Vec::new(),
        }
    }

    fn violations(workspace: &Workspace, declared: &[(&str, u32)]) -> Vec<Violation> {
        let declared = layers(declared);
        inspect(workspace, &declarations(declared.clone(), declared)).violations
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
        let report = inspect(&workspace, &declarations(declared.clone(), declared));
        assert_eq!(report.violations, []);
        assert_eq!(
            (report.members, report.engine_crates, report.dependencies),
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
        // Each kind is reported; the dependency on the member `core` is not.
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

    /// A lock file of a workspace of one member, `base`, that uses a crate of a registry,
    /// a crate of a repository, and a crate a `[patch]` takes from a path.
    const LOCK: &str = r#"# This file is automatically @generated by Cargo.
version = 4

[[package]]
name = "base"
version = "0.1.0"
dependencies = [
 "from_git",
 "patched",
 "serde",
]

[[package]]
name = "from_git"
version = "0.2.0"
source = "git+https://example.invalid/from_git#0123456789abcdef"

[[package]]
name = "patched"
version = "1.0.0"

[[package]]
name = "serde"
version = "1.0.219"
source = "registry+https://github.com/rust-lang/crates.io-index"
checksum = "0000"

[[patch.unused]]
name = "unused"
version = "3.0.0"
"#;

    #[test]
    fn reads_the_packages_of_the_lock_file() -> Result<()> {
        let locked = parse_lock(LOCK, Path::new(LOCK_FILE))?;
        let read: Vec<(&str, &str, bool)> = locked
            .iter()
            .map(|package| {
                (
                    package.name.as_str(),
                    package.version.as_str(),
                    package.has_source,
                )
            })
            .collect();
        assert_eq!(
            read,
            [
                ("base", "0.1.0", false),
                ("from_git", "0.2.0", true),
                ("patched", "1.0.0", false),
                ("serde", "1.0.219", true),
            ]
        );
        assert!(matches!(
            parse_lock("[[package]]\nname = \"lonely\"\n", Path::new(LOCK_FILE)),
            Err(Error::Declaration { line: 1, .. })
        ));
        Ok(())
    }

    #[test]
    fn refuses_a_package_a_patch_takes_from_a_path() -> Result<()> {
        let workspace = workspace(vec![member("crates", "base", Some(0), &[])]);
        let declared = layers(&[("base", 0)]);
        let report = inspect(
            &workspace,
            &Declarations {
                table: declared.clone(),
                map: declared,
                locked: parse_lock(LOCK, Path::new(LOCK_FILE))?,
            },
        );
        // The member, the crate of the registry and the crate of the repository pass.
        assert_eq!(
            report.violations,
            [Violation::PathPackageOutsideWorkspace {
                name: "patched".to_owned(),
                version: "1.0.0".to_owned(),
            }]
        );
        let message = report.violations[0].to_string();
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
            inspect(&workspace, &declarations(table, map)).violations,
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
    fn reads_the_table_of_crates() -> Result<()> {
        let path = Path::new("crates.tsv");
        let text = "# name\twork package\tlayer\n\nt3dd_a\tP1\t0\tdesign\tlib\tA.\nt3dd_b\tP2\t3\n";
        assert_eq!(
            parse_table(text, path)?,
            layers(&[("t3dd_a", 0), ("t3dd_b", 3)])
        );
        // Lines ended the Windows way, cells padded with spaces, and a layer followed by
        // an empty column.
        let text = "t3dd_a \tP1\t 0\r\nt3dd_b\tP2\t3\t\r\n";
        assert_eq!(
            parse_table(text, path)?,
            layers(&[("t3dd_a", 0), ("t3dd_b", 3)])
        );
        for malformed in [
            "t3dd_a\tP1\n",
            "t3dd_a\tP1\tzero\n",
            "t3dd_a\tP1\t0\nt3dd_a\tP1\t1\n",
        ] {
            assert!(
                matches!(parse_table(malformed, path), Err(Error::Declaration { .. })),
                "{malformed:?}"
            );
        }
        Ok(())
    }

    #[test]
    fn says_where_a_declaration_cannot_be_read() {
        let error = |result: Result<Layers>| match result {
            Err(Error::Declaration { path, line, .. }) => Some((path, line)),
            _ => None,
        };
        assert_eq!(
            error(parse_table(
                "# header\nt3dd_a\tP1\t0\n\nt3dd_b\tP1\tx\n",
                Path::new("crates.tsv")
            )),
            Some((PathBuf::from("crates.tsv"), 4))
        );
        assert_eq!(
            error(parse_map(
                "# Map\n### Couche 0 — Socle\n| `t3dd_a | P1 |\n",
                Path::new("crates.md")
            )),
            Some((PathBuf::from("crates.md"), 3))
        );
    }

    #[test]
    fn reads_the_map_of_the_crates() -> Result<()> {
        let path = Path::new("crates.md");
        let text = "## Les couches\n\n| 0 | Socle | … |\n\n### Couche 0 — Socle\n\n\
                    | Crate | Chantier |\n|-------|:---:|\n| `t3dd_a` | P1 |\n\n\
                    ### Couche 3 — Contenu\n\n| `t3dd_b` | P2 |\n\n\
                    ## Par chantier\n\n| P1 | `t3dd_a` |\n| `not_a_layer_row` | x |\n";
        assert_eq!(
            parse_map(text, path)?,
            layers(&[("t3dd_a", 0), ("t3dd_b", 3)])
        );
        assert_eq!(
            parse_map(&text.replace('\n', "\r\n"), path)?,
            layers(&[("t3dd_a", 0), ("t3dd_b", 3)])
        );
        for malformed in [
            "### Couche x — Socle\n",
            "### Couche 0 — Socle\n| `t3dd_a | P1 |\n",
            "### Couche 0 — Socle\n| `t3dd_a` |\n| `t3dd_a` |\n",
        ] {
            assert!(
                matches!(parse_map(malformed, path), Err(Error::Declaration { .. })),
                "{malformed:?}"
            );
        }
        Ok(())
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

    /// The test of the work package: the crates of this very workspace are layered, their
    /// three layer declarations agree, and nothing depends in a circle.
    #[test]
    fn this_workspace_is_layered_and_acyclic() -> Result<()> {
        let workspace = Workspace::load(Path::new(env!("CARGO_MANIFEST_DIR")))?;
        let report = verify(&workspace)?;
        let found: Vec<String> = report.violations.iter().map(ToString::to_string).collect();
        assert!(
            found.is_empty(),
            "the crate graph breaks the layering:\n{}",
            found.join("\n")
        );
        assert!(report.engine_crates > 0, "no crate of the engine was found");
        Ok(())
    }

    /// The whole chain on a workspace written for the test, with Cargo describing it: an
    /// upward dependency, a circle and a dependency on tooling are each reported.
    #[test]
    fn reports_the_violations_of_a_workspace_on_disk() -> Result<()> {
        let directory = TemporaryDirectory::create("crate-graph")?;
        let crate_manifest = |name: &str, layer: Option<&str>, dependencies: &str| {
            let metadata = layer
                .map(|layer| format!("[package.metadata.t3dd]\ncouche = {layer}\n"))
                .unwrap_or_default();
            package_manifest(name, &format!("{metadata}{dependencies}"))
        };
        directory.write(
            "Cargo.toml",
            "[workspace]\nresolver = \"3\"\nmembers = [\"crates/*\", \"tool\"]\n",
        )?;
        directory.write(
            "crates/low/Cargo.toml",
            &crate_manifest(
                "low",
                Some("0"),
                "[dependencies]\nhigh = { path = \"../high\" }\n\
                 [target.'cfg(unix)'.dependencies]\nhigh = { path = \"../high\" }\n",
            ),
        )?;
        directory.write(
            "crates/high/Cargo.toml",
            &crate_manifest(
                "high",
                Some("1"),
                "[dev-dependencies]\nrenamed = { path = \"../low\", package = \"low\" }\n\
                 [build-dependencies]\ntool = { path = \"../../tool\" }\n",
            ),
        )?;
        directory.write("tool/Cargo.toml", &crate_manifest("tool", None, ""))?;
        for source in [
            "crates/low/src/lib.rs",
            "crates/high/src/lib.rs",
            "tool/src/lib.rs",
        ] {
            directory.write(source, "")?;
        }
        directory.write(LAYER_TABLE, "low\tP1\t0\nhigh\tP1\t1\n")?;
        directory.write(
            LAYER_MAP,
            "### Couche 0 — Socle\n| `low` |\n### Couche 1 — Cœur\n| `high` |\n",
        )?;

        // Without a lock file, the check cannot be made: an error, not a success.
        let workspace = Workspace::load(directory.path())?;
        match verify(&workspace) {
            Err(Error::Io { path, .. }) => assert!(path.ends_with(LOCK_FILE)),
            other => panic!("expected the lock file to be missing, got {other:?}"),
        }
        process::capture(
            process::cargo()
                .args(["generate-lockfile", "--offline"])
                .current_dir(directory.path()),
        )?;
        let report = verify(&workspace)?;
        assert_eq!(
            report.violations,
            [
                Violation::EngineDependsOnTooling {
                    from: "high".to_owned(),
                    to: "tool".to_owned(),
                    kind: DependencyKind::Build,
                },
                Violation::UpwardDependency {
                    from: "low".to_owned(),
                    from_layer: 0,
                    to: "high".to_owned(),
                    to_layer: 1,
                    kind: DependencyKind::Normal,
                },
                Violation::Cycle {
                    path: vec!["high".to_owned(), "low".to_owned()]
                },
            ]
        );
        // The dependency declared for every platform and again for one is counted once.
        assert_eq!(report.dependencies, 3);
        assert_eq!(
            report.to_json().get("layered_and_acyclic"),
            Some(&Value::Bool(false))
        );

        // A layer written as text is named with its crate.
        directory.write(
            "crates/low/Cargo.toml",
            &crate_manifest("low", Some("\"0\""), ""),
        )?;
        let report = verify(&Workspace::load(directory.path())?)?;
        assert!(
            report.violations.contains(&Violation::MalformedLayer {
                name: "low".to_owned(),
                written: "\"0\"".to_owned()
            }),
            "{:?}",
            report.violations
        );
        Ok(())
    }
}
