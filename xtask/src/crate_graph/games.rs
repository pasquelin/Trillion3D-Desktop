//! What the graph of a game of the workspace may hold (`docs/specs/P1-coeur-du-moteur/001-socle-du-moteur-et-reglages/001-core-sommaire-et-validation.md` §3.2, §3.6, §3.12): no
//! crate of the tools, no module of the editor only; in a program built for the server
//! host, no module that does not name that host and no crate of the visual effects; and no
//! module a game keeps in more outputs than a module it requires.
//!
//! The graph of a game is the one Cargo resolves for it, once per system, with
//! `cargo metadata --locked` and without `--no-deps`: it runs no build script, and
//! `--locked` makes it fail rather than rewrite the lock file. Only the dependencies a
//! build links are followed: normal ones, and not those of a crate of procedural macros,
//! built for the machine that compiles
//! (`docs/specs/P1-coeur-du-moteur/008-modules-et-compilation/001-workspace-sommaire-et-validation.md`).
//!
//! `cargo metadata` resolves the features of the whole workspace at once: a dependency that a
//! feature of another member turns on is in its graph too. `cargo tree --package <game>`
//! resolves them as a build of that game does: only the links it shows too are followed.
//!
//! A program is built for the server host when its graph holds the module of the
//! dedicated server, the only module that composition takes besides the ones that name
//! the server (`docs/specs/P1-coeur-du-moteur/001-socle-du-moteur-et-reglages/001-core-sommaire-et-validation.md` §3.12).
//!
//! The helpers of the crates of macros (`t3dd_macro_support`) reach a game only through a
//! crate of procedural macros, built for the machine that compiles and never linked into the
//! program; any other path to them is refused
//! (`docs/specs/P1-coeur-du-moteur/008-modules-et-compilation/amendements/032-audit-des-macros-et-des-aides-d-outillage.md`,
//! point 2).

use std::collections::{BTreeMap, BTreeSet, VecDeque};
use std::panic;
use std::path::{Path, PathBuf};
use std::thread;

use crate::document::Shape;
use crate::error::{Error, Result};
use crate::process;
use crate::workspace::{DependencyKind, MANIFEST, METADATA_FORMAT_VERSION, PROC_MACRO_KIND};
use serde_json::Value;

use super::maintainer_rules::EFFECT_CRATES;
use super::manifest::{self, KIND_TOOL, Package};
use super::modules::MARKS;
use super::platform_features::{DEPENDENCY_PREFIX, PLATFORM_TARGETS};
use super::violation::Violation;

/// The host of the editor (`docs/specs/P1-coeur-du-moteur/001-socle-du-moteur-et-reglages/001-core-sommaire-et-validation.md` §3.6).
const EDITOR_HOST: &str = "editor";

/// The host of the dedicated server (`docs/specs/P1-coeur-du-moteur/001-socle-du-moteur-et-reglages/001-core-sommaire-et-validation.md` §3.12).
const SERVER_HOST: &str = "server";

/// The module of the dedicated server: its presence makes a program one built for the
/// server host (`docs/specs/P1-coeur-du-moteur/001-socle-du-moteur-et-reglages/001-core-sommaire-et-validation.md` §3.12).
const SERVER_MODULE: &str = "server";

/// The helpers the crates of procedural macros share: only those crates take it
/// (`docs/specs/P1-coeur-du-moteur/008-modules-et-compilation/amendements/032-audit-des-macros-et-des-aides-d-outillage.md`,
/// point 2).
pub const MACRO_SUPPORT_CRATE: &str = "t3dd_macro_support";

/// Where the description comes from, for error messages.
const ORIGIN: &str = "the resolved graph printed by `cargo metadata`";

/// Reads the resolved description Cargo prints.
const RESOLVED: Shape<'static> = Shape::of(ORIGIN);

/// What a build of a game, on one system, takes from the resolved graph.
struct GameGraph {
    /// The packages the build links or builds for the game, the game left out, in the order
    /// of their names: its normal dependencies, the crates of procedural macros among them,
    /// but not the dependencies of those, built for the machine that compiles
    /// (`docs/specs/P1-coeur-du-moteur/008-modules-et-compilation/001-workspace-sommaire-et-validation.md`).
    linked: Vec<Package>,
    /// The crates from the game to [`MACRO_SUPPORT_CRATE`], both included, when a path that
    /// goes through no crate of procedural macros reaches it.
    macro_support_path: Option<Vec<String>>,
}

/// What the check of the games found besides the violations.
pub struct GameCounts {
    /// The games read.
    pub checked: Vec<String>,
    /// The games the setting names that are not in the workspace.
    pub absent: Vec<String>,
}

/// Adds what the graphs of the games named in `games` break to `violations`. `root` is
/// the workspace root, `members` the members as their manifests declare them.
pub fn check(
    root: &Path,
    games: &[PathBuf],
    members: &[Package],
    violations: &mut Vec<Violation>,
) -> Result<GameCounts> {
    let mut counts = GameCounts {
        checked: Vec::new(),
        absent: Vec::new(),
    };
    let mut present: Vec<(String, PathBuf)> = Vec::with_capacity(games.len());
    for game in games {
        let label = game.display().to_string();
        let manifest = root.join(game).join(MANIFEST);
        if manifest.is_file() {
            counts.checked.push(label.clone());
            present.push((label, manifest));
        } else {
            counts.absent.push(label);
        }
    }

    // One resolution per game and per system, for the target that stands for the system: a
    // dependency declared for one system only is in the graph of that system only. Each is
    // a process of its own: they run side by side, and their results are read in order.
    let resolved: Vec<Result<GameGraph>> = thread::scope(|scope| {
        let handles: Vec<_> = present
            .iter()
            .flat_map(|(_, manifest)| {
                PLATFORM_TARGETS
                    .iter()
                    .map(move |(_, target)| scope.spawn(move || game_graph(root, manifest, target)))
            })
            .collect();
        handles
            .into_iter()
            .map(|handle| {
                handle
                    .join()
                    .unwrap_or_else(|payload| panic::resume_unwind(payload))
            })
            .collect()
    });

    let mut resolved = resolved.into_iter();
    for (label, manifest) in &present {
        let mut found = Vec::new();
        // Once per game: the path of the first system, in the order of `PLATFORM_TARGETS`,
        // that sees one is kept, whatever the others see.
        let mut macro_support_path = None;
        for graph in resolved.by_ref().take(PLATFORM_TARGETS.len()) {
            let graph = graph?;
            check_graph(label, &graph.linked, &mut found);
            macro_support_path = macro_support_path.or(graph.macro_support_path);
        }
        if let Some(path) = macro_support_path {
            found.push(Violation::MacroSupportInGame {
                game: label.clone(),
                path,
            });
        }
        check_marks(label, manifest, members, &mut found);
        // The same fault seen on several systems is reported once. Each violation names
        // its game: only those of this game can repeat it.
        let first = violations.len();
        for violation in found {
            if !violations[first..].contains(&violation) {
                violations.push(violation);
            }
        }
    }
    Ok(counts)
}

/// What a build of the game at `manifest` for `target` takes.
fn game_graph(root: &Path, manifest: &Path, target: &str) -> Result<GameGraph> {
    let description = process::capture(
        process::cargo()
            .args(["metadata", "--locked", "--format-version"])
            .arg(METADATA_FORMAT_VERSION)
            .args(["--filter-platform", target])
            .arg("--manifest-path")
            .arg(manifest)
            .current_dir(root),
    )?;
    let document = RESOLVED.parse(&description)?;
    let game = game_id(&document, manifest)?;
    let tree = process::capture(
        process::cargo()
            .args(["tree", "--locked", "--edges", "normal"])
            .args(["--prefix", "depth", "--format", "{p}"])
            .args(["--target", target, "--package", game, "--manifest-path"])
            .arg(manifest)
            .current_dir(root),
    )?;
    linked_packages(&document, game, &links_of_the_tree(&tree)?)
}

/// The identifier of the package whose manifest is `manifest`, in the resolved description
/// `document`.
fn game_id<'d>(document: &'d Value, manifest: &Path) -> Result<&'d str> {
    for package in RESOLVED.array(document, "packages")? {
        if Path::new(RESOLVED.string(package, "manifest_path")?) == manifest {
            return RESOLVED.string(package, "id");
        }
    }
    Err(RESOLVED.error("package of the game"))
}

/// A package as a tree of Cargo names it: its name and its version.
type Named<'t> = (&'t str, &'t str);

/// The links the tree `tree` shows, each from a package to one of its dependencies: a line per
/// package, its depth, then `<name> v<version>` and where it comes from. A package already shown
/// is followed by `(*)`, its dependencies left to the first time. Two packages of one name and
/// one version are read as one: more links, never fewer.
fn links_of_the_tree(tree: &str) -> Result<BTreeSet<(Named<'_>, Named<'_>)>> {
    let mut links = BTreeSet::new();
    let mut above: Vec<Named<'_>> = Vec::new();
    for line in tree.lines().filter(|line| !line.trim().is_empty()) {
        let unread = || Error::Failed {
            message: format!("a line of `cargo tree` does not read: `{line}`"),
        };
        let name_starts = line
            .find(|character: char| !character.is_ascii_digit())
            .ok_or_else(unread)?;
        let (depth, package) = line.split_at(name_starts);
        let depth: usize = depth.parse().map_err(|_| unread())?;
        let mut words = package.split_whitespace();
        let named = words
            .next()
            .zip(words.next().and_then(|version| version.strip_prefix('v')))
            .ok_or_else(unread)?;
        if depth > above.len() {
            return Err(unread());
        }
        above.truncate(depth);
        if let Some(&parent) = above.last() {
            links.insert((parent, named));
        }
        above.push(named);
    }
    Ok(links)
}

/// Reads, from the resolved description `document`, what a build of the package `game` takes:
/// the packages it links, the game left out, and the path to [`MACRO_SUPPORT_CRATE`] that goes
/// through no crate of procedural macros, if any. Only the links of `built`, those of the build
/// of that game alone, are followed.
fn linked_packages(
    document: &Value,
    game: &str,
    built: &BTreeSet<(Named<'_>, Named<'_>)>,
) -> Result<GameGraph> {
    let mut by_id: BTreeMap<&str, &Value> = BTreeMap::new();
    for package in RESOLVED.array(document, "packages")? {
        by_id.insert(RESOLVED.string(package, "id")?, package);
    }
    let resolve = RESOLVED.field(document, "resolve")?;
    let mut links: BTreeMap<&str, Vec<&str>> = BTreeMap::new();
    for node in RESOLVED.array(resolve, "nodes")? {
        let id = RESOLVED.string(node, "id")?;
        let mut linked = Vec::new();
        for dependency in RESOLVED.array(node, "deps")? {
            let normal = RESOLVED
                .array(dependency, "dep_kinds")?
                .iter()
                .any(|kind| kind.get("kind").is_none_or(Value::is_null));
            if normal {
                linked.push(RESOLVED.string(dependency, "pkg")?);
            }
        }
        links.insert(id, linked);
    }

    let package_of = |id: &str| {
        by_id
            .get(id)
            .copied()
            .ok_or_else(|| RESOLVED.error("package of a dependency"))
    };

    let named = |id: &str| -> Result<Named<'_>> {
        let package = package_of(id)?;
        Ok((
            RESOLVED.string(package, "name")?,
            RESOLVED.string(package, "version")?,
        ))
    };

    // One walk from the game, breadth first, each crate once. The dependencies of a crate of
    // procedural macros are not walked: they are built for the machine that compiles and never
    // enter the program. Every crate the walk reaches is linked; when it reaches the helpers of
    // the crates of macros, the way there is the shortest one.
    let mut came_from: BTreeMap<&str, &str> = BTreeMap::new();
    let mut reached = BTreeSet::new();
    let mut pending = VecDeque::from([game]);
    let mut macro_support = None;
    while let Some(id) = pending.pop_front() {
        let package = package_of(id)?;
        if macro_support.is_none() && RESOLVED.string(package, "name")? == MACRO_SUPPORT_CRATE {
            macro_support = Some(id);
        }
        if id != game && is_proc_macro(package)? {
            continue;
        }
        for &next in links.get(id).into_iter().flatten() {
            if next != game && built.contains(&(named(id)?, named(next)?)) && reached.insert(next) {
                came_from.insert(next, id);
                pending.push_back(next);
            }
        }
    }

    let macro_support_path = match macro_support {
        None => None,
        Some(id) => {
            let mut path = vec![id];
            let mut at = id;
            while let Some(&before) = came_from.get(at) {
                path.push(before);
                at = before;
            }
            Some(
                path.into_iter()
                    .rev()
                    .map(|id| Ok(RESOLVED.string(package_of(id)?, "name")?.to_owned()))
                    .collect::<Result<Vec<String>>>()?,
            )
        }
    };
    let mut linked = reached
        .into_iter()
        .filter_map(|id| by_id.get(id).copied())
        .map(manifest::read_package)
        .collect::<Result<Vec<Package>>>()?;
    // In the order of their names, whatever the order Cargo lists them in.
    linked.sort_unstable_by(|left, right| left.name.cmp(&right.name));
    Ok(GameGraph {
        linked,
        macro_support_path,
    })
}

/// Whether the package of the resolved description is a crate of procedural macros: one of
/// its targets is of that kind.
fn is_proc_macro(package: &Value) -> Result<bool> {
    for target in RESOLVED.array(package, "targets")? {
        for kind in RESOLVED.array(target, "kind")? {
            if kind.as_str() == Some(PROC_MACRO_KIND) {
                return Ok(true);
            }
        }
    }
    Ok(false)
}

/// Adds what the linked packages of one game, on one system, break to `found`.
fn check_graph(game: &str, graph: &[Package], found: &mut Vec<Violation>) {
    let server = graph.iter().any(|package| {
        package
            .module
            .as_ref()
            .is_some_and(|module| module.name.as_deref() == Some(SERVER_MODULE))
    });
    for package in graph {
        let module = package.module.as_ref();
        let editor_only = module.is_some_and(|module| {
            !module.hosts.is_empty() && module.hosts.iter().all(|host| host == EDITOR_HOST)
        });
        // The rule the package breaks, if any: the names are copied only then, in one place.
        let broken: Option<fn(String, String) -> Violation> = if package.is_kind(KIND_TOOL) {
            Some(|game, name| Violation::ToolInGame { game, name })
        } else if editor_only {
            Some(|game, name| Violation::EditorModuleInGame { game, name })
        } else if server && EFFECT_CRATES.contains(&package.name.as_str()) {
            Some(|game, name| Violation::EffectsOnServer { game, name })
        } else if server && module.is_some_and(|module| !module.is_hosted_on(SERVER_HOST)) {
            Some(|game, name| Violation::ModuleNotOnServer { game, name })
        } else {
            None
        };
        if let Some(violation) = broken {
            found.push(violation(game.to_owned(), package.name.clone()));
        }
    }
}

/// The mark the game gives each module it takes, by the name of its crate: a dependency
/// that is not optional is kept in every output; one the test feature turns on, in the
/// outputs for development and for test; one only the development feature turns on, in
/// the output for development. The marks come from [`MARKS`], widest first.
///
/// Only the dependencies a build of the game links count: a development dependency on a
/// module, for the tests of the game, says nothing of its outputs. A module the game takes
/// twice, for every system and again for one, takes the widest of its marks.
fn marks(game: &Package) -> BTreeMap<&str, &'static str> {
    let turned_on_by = |feature: &str, local_name: &str| {
        game.feature(feature).is_some_and(|enabled| {
            enabled
                .iter()
                .any(|entry| entry.strip_prefix(DEPENDENCY_PREFIX).unwrap_or(entry) == local_name)
        })
    };
    let [all, test, development] = MARKS;
    let mut marks: BTreeMap<&str, &'static str> = BTreeMap::new();
    for dependency in &game.dependencies {
        if dependency.kind != DependencyKind::Normal {
            continue;
        }
        let mark = if !dependency.optional {
            all
        } else if turned_on_by(t3dd_project::TEST_FEATURE, dependency.local_name()) {
            test
        } else if turned_on_by(t3dd_project::DEVELOPMENT_FEATURE, dependency.local_name()) {
            development
        } else {
            continue;
        };
        let kept = marks.entry(dependency.name.as_str()).or_insert(mark);
        if mark_rank(mark) < mark_rank(kept) {
            *kept = mark;
        }
    }
    marks
}

/// The rank of a mark among [`MARKS`]: a lower rank is a wider mark.
fn mark_rank(mark: &str) -> Option<usize> {
    MARKS.iter().position(|known| *known == mark)
}

/// Adds the modules the game at `manifest` keeps in more outputs than a module they
/// require to `found`.
fn check_marks(label: &str, manifest: &Path, members: &[Package], found: &mut Vec<Violation>) {
    let Some(game) = members.iter().find(|member| member.manifest == manifest) else {
        return;
    };
    let marks = marks(game);
    let module_crate = |module: &str| {
        members.iter().find(|member| {
            member
                .module
                .as_ref()
                .is_some_and(|table| table.name.as_deref() == Some(module))
        })
    };
    for member in members {
        let (Some(module), Some(&mark)) = (&member.module, marks.get(member.name.as_str())) else {
            continue;
        };
        for required in &module.requires {
            let Some(required_crate) = module_crate(required) else {
                continue;
            };
            let Some(&required_mark) = marks.get(required_crate.name.as_str()) else {
                continue;
            };
            if mark_rank(required_mark) > mark_rank(mark) {
                found.push(Violation::OnlyInWidens {
                    game: label.to_owned(),
                    module: module.name.clone().unwrap_or_else(|| member.name.clone()),
                    mark: mark.to_owned(),
                    required: required.clone(),
                    required_mark: required_mark.to_owned(),
                });
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::test_support::{TemporaryDirectory, package_manifest};

    /// The manifest of a module named `module`, with its hosts and what it requires.
    fn module_manifest(module: &str, hosts: &str, requires: &str, dependencies: &str) -> String {
        package_manifest(
            &format!("t3dd_{module}"),
            &format!(
                "[package.metadata.t3dd]\nkind = \"module\"\n\
                 [package.metadata.t3dd.module]\nname = \"{module}\"\nhosts = [{hosts}]\n\
                 requires = [{requires}]\n{dependencies}"
            ),
        )
    }

    /// A workspace of modules and two games: `client` takes the scene, the window, the
    /// editor tools (marked for development), the picker (for test) that requires them,
    /// and a tool; `server` takes the module of the dedicated server, the scene, the window
    /// and the effects.
    fn write_workspace(directory: &TemporaryDirectory) -> Result<()> {
        directory.write(
            crate::workspace::MANIFEST,
            "[workspace]\nresolver = \"3\"\nmembers = [\"crates/*\", \"games/*\"]\n",
        );
        let modules = [
            ("scene", "\"game\", \"editor\", \"server\"", "", ""),
            ("window", "\"game\", \"editor\"", "", ""),
            ("server", "\"server\"", "", ""),
            ("editing", "\"editor\"", "", ""),
            (
                "picker",
                "\"game\", \"editor\"",
                "\"editing\"",
                "[dependencies]\nt3dd_editing = { path = \"../t3dd_editing\" }\n",
            ),
            ("effects", "\"game\", \"editor\"", "", ""),
        ];
        for (module, hosts, requires, dependencies) in modules {
            directory.write(
                &format!("crates/t3dd_{module}/Cargo.toml"),
                &module_manifest(module, hosts, requires, dependencies),
            );
            directory.write(&format!("crates/t3dd_{module}/src/lib.rs"), "");
        }
        directory.write(
            "crates/t3dd_tool/Cargo.toml",
            &package_manifest("t3dd_tool", "[package.metadata.t3dd]\nkind = \"tool\"\n"),
        );
        directory.write("crates/t3dd_tool/src/lib.rs", "");
        directory.write(
            "games/client/Cargo.toml",
            &package_manifest(
                "client",
                "[features]\nt3dd-development = [\"t3dd-test\", \"dep:t3dd_editing\"]\n\
                 t3dd-test = [\"dep:t3dd_picker\"]\n\
                 [dependencies]\n\
                 t3dd_scene = { path = \"../../crates/t3dd_scene\" }\n\
                 t3dd_window = { path = \"../../crates/t3dd_window\" }\n\
                 t3dd_tool = { path = \"../../crates/t3dd_tool\" }\n\
                 t3dd_editing = { path = \"../../crates/t3dd_editing\", optional = true }\n\
                 t3dd_picker = { path = \"../../crates/t3dd_picker\", optional = true }\n",
            ),
        );
        directory.write(
            "games/server/Cargo.toml",
            &package_manifest(
                "server",
                "[dependencies]\n\
                 t3dd_server = { path = \"../../crates/t3dd_server\" }\n\
                 t3dd_scene = { path = \"../../crates/t3dd_scene\" }\n\
                 t3dd_window = { path = \"../../crates/t3dd_window\" }\n\
                 t3dd_effects = { path = \"../../crates/t3dd_effects\" }\n",
            ),
        );
        for game in ["client", "server"] {
            directory.write(&format!("games/{game}/src/main.rs"), "fn main() {}\n");
        }
        directory.generate_lock_file()
    }

    /// The games `games` of the workspace written in `directory` checked, from the root as
    /// Cargo writes it: what was checked, and the violations said.
    fn checked(
        directory: &TemporaryDirectory,
        games: &[&str],
    ) -> Result<(GameCounts, Vec<Violation>)> {
        let (workspace, members) = manifest::read_workspace(directory.path())?;
        let games: Vec<PathBuf> = games.iter().map(PathBuf::from).collect();
        let mut violations = Vec::new();
        let counts = check(&workspace.root, &games, &members, &mut violations)?;
        Ok((counts, violations))
    }

    /// The test the work package names: a program built for the server host that takes a
    /// module that does not name it is refused, with the module.
    #[test]
    fn server_graph_refuses_client_module() -> Result<()> {
        let directory = TemporaryDirectory::create("games-server");
        write_workspace(&directory)?;
        let (counts, violations) = checked(&directory, &["games/server", "games/absent"])?;
        assert_eq!(counts.checked, ["games/server"]);
        assert_eq!(counts.absent, ["games/absent"]);
        let game = "games/server".to_owned();
        // The effects are refused by their name, whatever their hosts say.
        assert_eq!(
            violations,
            [
                Violation::EffectsOnServer {
                    game: game.clone(),
                    name: "t3dd_effects".to_owned(),
                },
                Violation::ModuleNotOnServer {
                    game,
                    name: "t3dd_window".to_owned(),
                },
            ]
        );
        Ok(())
    }

    #[test]
    fn a_game_takes_no_tool_and_no_module_wider_than_what_it_requires() -> Result<()> {
        let directory = TemporaryDirectory::create("games-client");
        write_workspace(&directory)?;
        let (_, violations) = checked(&directory, &["games/client"])?;
        let game = "games/client".to_owned();
        // The editor tools are optional and off by default: not in the graph. The picker
        // is kept for test and requires them, kept for development only. The window does
        // not name the server, and this game is no server program: nothing said.
        assert_eq!(
            violations,
            [
                Violation::ToolInGame {
                    game: game.clone(),
                    name: "t3dd_tool".to_owned(),
                },
                Violation::OnlyInWidens {
                    game,
                    module: "picker".to_owned(),
                    mark: "test".to_owned(),
                    required: "editing".to_owned(),
                    required_mark: "development".to_owned(),
                },
            ]
        );
        Ok(())
    }

    #[test]
    fn an_editor_module_linked_by_a_game_is_refused() -> Result<()> {
        let directory = TemporaryDirectory::create("games-editor");
        write_workspace(&directory)?;
        // The editor tools, no longer optional.
        let manifest = directory
            .read("games/client/Cargo.toml")?
            .replace(", \"dep:t3dd_editing\"]", "]")
            .replace(", optional = true }\nt3dd_picker", " }\nt3dd_picker");
        directory.write("games/client/Cargo.toml", &manifest);
        directory.generate_lock_file()?;
        let (_, violations) = checked(&directory, &["games/client"])?;
        assert!(
            violations.contains(&Violation::EditorModuleInGame {
                game: "games/client".to_owned(),
                name: "t3dd_editing".to_owned(),
            }),
            "{violations:?}"
        );
        Ok(())
    }

    /// Another member turns on, on a module the game shares, the feature that takes the editor
    /// tools: the build of the game alone does not, and is not refused. Turned on by the game
    /// itself, the same feature is refused.
    #[test]
    fn a_feature_another_member_turns_on_is_not_of_the_game() -> Result<()> {
        let directory = TemporaryDirectory::create("games-features");
        write_workspace(&directory)?;
        let scene = directory.read("crates/t3dd_scene/Cargo.toml")?;
        directory.write(
            "crates/t3dd_scene/Cargo.toml",
            &format!(
                "{scene}\n[features]\ntools = [\"dep:t3dd_editing\"]\n[dependencies]\n\
                 t3dd_editing = {{ path = \"../t3dd_editing\", optional = true }}\n"
            ),
        );
        let taken = "t3dd_scene = { path = \"../../crates/t3dd_scene\", features = [\"tools\"] }\n";
        directory.write(
            "games/workshop/Cargo.toml",
            &package_manifest("workshop", &format!("[dependencies]\n{taken}")),
        );
        directory.write("games/workshop/src/main.rs", "fn main() {}\n");
        directory.generate_lock_file()?;
        let refused = |game: &str| Violation::EditorModuleInGame {
            game: game.to_owned(),
            name: "t3dd_editing".to_owned(),
        };
        let (_, violations) = checked(&directory, &["games/client", "games/workshop"])?;
        assert!(
            violations.contains(&refused("games/workshop")),
            "{violations:?}"
        );
        assert!(
            !violations.contains(&refused("games/client")),
            "{violations:?}"
        );
        Ok(())
    }

    #[test]
    fn reads_the_links_of_a_tree() -> Result<()> {
        let tree = "0game v0.1.0 (/w/game)\n1a v1.0.0\n2b v2.0.0 (proc-macro)\n1b v2.0.0 (*)\n";
        let links = links_of_the_tree(tree)?;
        let (game, a, b) = (("game", "0.1.0"), ("a", "1.0.0"), ("b", "2.0.0"));
        assert_eq!(links, BTreeSet::from([(game, a), (a, b), (game, b)]));
        for broken in ["game v1", "1a v1", "0game", "0game 1.0.0"] {
            assert!(links_of_the_tree(broken).is_err(), "{broken}");
        }
        Ok(())
    }

    /// A workspace where the helpers of the crates of macros are taken by `t3dd_derive`, a
    /// crate of procedural macros the scene takes, which also takes `t3dd_codegen`, a crate of
    /// the tools; and by `t3dd_helpers`, an ordinary library `t3dd_tools` takes. The game
    /// `client` takes the scene; `leaky` takes the library, and the helpers themselves on
    /// Windows only; `mixed` takes the crate of macros, which reaches the helpers first, and
    /// the tools, which reach them later; `on_windows` takes the library on Windows only.
    fn write_macro_workspace(directory: &TemporaryDirectory) -> Result<()> {
        directory.write(
            crate::workspace::MANIFEST,
            "[workspace]\nresolver = \"3\"\nmembers = [\"crates/*\", \"games/*\"]\n",
        );
        let taken =
            |name: &str, folder: &str| format!("{name} = {{ path = \"{folder}{name}\" }}\n");
        let crates = [
            (MACRO_SUPPORT_CRATE, String::new()),
            (
                "t3dd_derive",
                format!(
                    "[lib]\nproc-macro = true\n[dependencies]\n{}{}",
                    taken(MACRO_SUPPORT_CRATE, "../"),
                    taken("t3dd_codegen", "../")
                ),
            ),
            (
                "t3dd_codegen",
                "[package.metadata.t3dd]\nkind = \"tool\"\n".to_owned(),
            ),
            (
                "t3dd_scene",
                format!("[dependencies]\n{}", taken("t3dd_derive", "../")),
            ),
            (
                "t3dd_helpers",
                format!("[dependencies]\n{}", taken(MACRO_SUPPORT_CRATE, "../")),
            ),
            (
                "t3dd_tools",
                format!("[dependencies]\n{}", taken("t3dd_helpers", "../")),
            ),
        ];
        for (name, tables) in &crates {
            directory.write(
                &format!("crates/{name}/Cargo.toml"),
                &package_manifest(name, tables),
            );
            directory.write(&format!("crates/{name}/src/lib.rs"), "");
        }
        let crates_folder = "../../crates/";
        let games = [
            (
                "client",
                format!("[dependencies]\n{}", taken("t3dd_scene", crates_folder)),
            ),
            (
                "leaky",
                format!(
                    "[dependencies]\n{}[target.'cfg(windows)'.dependencies]\n{}",
                    taken("t3dd_helpers", crates_folder),
                    taken(MACRO_SUPPORT_CRATE, crates_folder)
                ),
            ),
            (
                "mixed",
                format!(
                    "[dependencies]\n{}{}",
                    taken("t3dd_derive", crates_folder),
                    taken("t3dd_tools", crates_folder)
                ),
            ),
            (
                "on_windows",
                format!(
                    "[target.'cfg(windows)'.dependencies]\n{}",
                    taken("t3dd_helpers", crates_folder)
                ),
            ),
        ];
        for (game, tables) in &games {
            directory.write(
                &format!("games/{game}/Cargo.toml"),
                &package_manifest(game, tables),
            );
            directory.write(&format!("games/{game}/src/main.rs"), "fn main() {}\n");
        }
        directory.generate_lock_file()
    }

    #[test]
    fn macro_support_reached_by_a_game_is_refused() -> Result<()> {
        let directory = TemporaryDirectory::create("games-macro-support-refused");
        write_macro_workspace(&directory)?;
        let (_, violations) = checked(
            &directory,
            &["games/leaky", "games/mixed", "games/on_windows"],
        )?;
        let path = |names: &[&str]| names.iter().map(|&name| name.to_owned()).collect();
        // Once per game, though every system sees it: the path of the first system that sees
        // one, though Windows sees a shorter one; and Windows's when it alone sees one. Behind
        // the crate of macros, the helpers reached first do not hide the way that reaches them
        // later without one.
        assert_eq!(
            violations,
            [
                Violation::MacroSupportInGame {
                    game: "games/leaky".to_owned(),
                    path: path(&["leaky", "t3dd_helpers", MACRO_SUPPORT_CRATE]),
                },
                Violation::MacroSupportInGame {
                    game: "games/mixed".to_owned(),
                    path: path(&["mixed", "t3dd_tools", "t3dd_helpers", MACRO_SUPPORT_CRATE]),
                },
                Violation::MacroSupportInGame {
                    game: "games/on_windows".to_owned(),
                    path: path(&["on_windows", "t3dd_helpers", MACRO_SUPPORT_CRATE]),
                },
            ]
        );
        Ok(())
    }

    #[test]
    fn macro_support_behind_a_macro_crate_is_accepted() -> Result<()> {
        let directory = TemporaryDirectory::create("games-macro-support-accepted");
        write_macro_workspace(&directory)?;
        let (_, violations) = checked(&directory, &["games/client"])?;
        // Nor the tool the crate of macros takes: built for the machine that compiles, it never
        // enters the program.
        assert_eq!(violations, []);
        Ok(())
    }

    /// A development dependency on a module says nothing of the outputs of the game; a
    /// module taken twice takes the widest of its marks.
    #[test]
    fn the_marks_come_from_the_dependencies_a_build_links() -> Result<()> {
        let game = r#"{
            "name": "client", "id": "client", "manifest_path": "/w/client/Cargo.toml",
            "targets": [], "metadata": null,
            "features": {"t3dd-development": ["t3dd-test", "dep:t3dd_editing"],
                         "t3dd-test": ["dep:t3dd_picker"]},
            "dependencies": [
                {"name": "t3dd_editing", "kind": null, "optional": true},
                {"name": "t3dd_editing", "kind": "dev", "optional": false},
                {"name": "t3dd_picker", "kind": null, "optional": true},
                {"name": "t3dd_picker", "kind": null, "optional": false,
                 "target": "cfg(unix)"},
                {"name": "t3dd_scene", "kind": "build", "optional": false}
            ]
        }"#;
        let game = manifest::read_package(&RESOLVED.parse(game)?)?;
        let marks = marks(&game);
        assert_eq!(marks.get("t3dd_editing"), Some(&"development"));
        assert_eq!(marks.get("t3dd_picker"), Some(&"all"));
        assert_eq!(marks.get("t3dd_scene"), None);
        Ok(())
    }
}
