//! `crate-graph`: the rules the crates of the workspace keep between them.
//!
//! - the layers and the cycles, and nothing taken from a path where no member lives
//!   (`layers`);
//! - what the manifests declare about modules and the foundation (`modules`);
//! - the features tied to some platforms (`platform_features`);
//! - the dependencies refused or reserved, and the citation of each entry of
//!   `[workspace.dependencies]` by a design (`dependencies`);
//! - what the graph of each game may hold (`games`);
//! - the `paths` key of the configuration of Cargo (`cargo_paths`);
//! - the stable compiler for the whole workspace (`toolchain`).
//!
//! Each violation carries a stable identifier and structured fields (`violation`).

mod cargo_paths;
mod dependencies;
mod games;
mod justification;
mod layers;
pub mod maintainer_rules;
pub mod manifest;
mod modules;
pub mod platform_features;
pub mod read;
mod toolchain;
mod violation;

use std::io::{self, Write};
use std::path::{Path, PathBuf};

use crate::error::{Error, Result};
use crate::json::Value;
use crate::workspace::Workspace;

use self::justification::Sections;
use self::manifest::Package;
use self::read::Declarations;
use self::violation::Violation;

/// The domains of commands of the foundation and of the `t3dd` tool (`commandes.md`
/// §9.3), and the one of the tooling of the repository: no module may own one of them.
///
/// The default of the setting `dev.crate_graph.socle_domains`, copied from the list of
/// `commandes.md` until the lot that writes the command registry publishes it as a
/// constant; the tooling then reads that constant and the setting goes (request D4 of
/// `docs/design/workspace.md`, §15.16).
pub const DEFAULT_SOCLE_DOMAINS: [&str; 36] = [
    "command",
    "job",
    "event",
    "session",
    "script",
    "gesture",
    "confirmation",
    "module",
    "journal",
    "memory",
    "error",
    "name",
    "engine",
    "profiling",
    "base",
    "math",
    "id",
    "task",
    "ecs",
    "entity",
    "component",
    "world",
    "system",
    "history",
    "backup",
    "persist",
    "play",
    "frame",
    "setting",
    "project",
    "host",
    "mcp",
    "utcp",
    "http",
    "cli",
    "dev",
];

/// The games of the workspace whose graph is checked, relative to the workspace root: the
/// default of the setting `dev.crate_graph.game_workspaces`, the only game of the
/// workspace in P1.
pub const DEFAULT_GAME_WORKSPACES: [&str; 1] = ["examples/p1-simulation"];

/// What the check is given beyond the workspace: the values of its settings. Until the
/// settings registry reaches the tooling, they are their defaults
/// (`docs/design/workspace.md`, §15.12).
#[derive(Debug, Clone)]
pub struct Settings {
    /// The domains of the foundation and of the tools.
    pub socle_domains: Vec<String>,
    /// The games whose graph is checked, relative to the workspace root.
    pub game_workspaces: Vec<PathBuf>,
}

impl Default for Settings {
    fn default() -> Self {
        Self {
            socle_domains: DEFAULT_SOCLE_DOMAINS.map(str::to_owned).to_vec(),
            game_workspaces: DEFAULT_GAME_WORKSPACES.map(PathBuf::from).to_vec(),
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
    /// The games whose graph was read.
    pub games_checked: Vec<String>,
    /// The games the settings name that are not in the workspace.
    pub games_absent: Vec<String>,
    /// Every rule the workspace breaks; empty when it keeps them all.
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
                    ("fields", violation.fields()),
                ])
            })
            .collect();
        let names = |names: &[String]| Value::strings(names.iter().map(String::as_str));
        Value::object([
            ("members", Value::count(self.members)),
            ("engine_crates", Value::count(self.engine_crates)),
            ("dependencies", Value::count(self.dependencies)),
            ("games_checked", names(&self.games_checked)),
            ("games_absent", names(&self.games_absent)),
            ("passed", Value::Bool(self.violations.is_empty())),
            ("violations", Value::Array(violations)),
        ])
    }

    /// Prints the report on standard output, and each violation on standard error.
    pub fn print(&self) -> Result<()> {
        io::stdout()
            .write_all(self.to_json().to_pretty_string().as_bytes())
            .map_err(Error::io("write", "standard output"))?;
        let mut stderr = io::stderr().lock();
        for violation in &self.violations {
            writeln!(stderr, "crate-graph: {violation}")
                .map_err(Error::io("write", "standard error"))?;
        }
        Ok(())
    }
}

/// Verifies the workspace that contains `directory`.
pub fn verify_at(directory: &Path, settings: &Settings) -> Result<Report> {
    let (workspace, packages) = manifest::read_workspace(directory)?;
    verify(&workspace, &packages, settings)
}

/// Verifies `workspace`, whose members' manifests declare `packages`, against the files
/// found under its root.
fn verify(workspace: &Workspace, packages: &[Package], settings: &Settings) -> Result<Report> {
    let root = workspace.root.as_path();
    let declarations = Declarations::read(root)?;
    let mut violations = Vec::new();
    let counts = layers::check(workspace, &declarations, &mut violations);
    let mut sections = Sections::new(root);
    modules::check(
        workspace,
        packages,
        &settings.socle_domains,
        &mut sections,
        &mut violations,
    );
    platform_features::check(packages, &mut sections, &mut violations);
    dependencies::check_refused_and_reserved(packages, &mut violations);
    dependencies::check_citations(root, &mut violations)?;
    cargo_paths::check(root, &mut violations)?;
    toolchain::check(root, packages, &mut violations)?;
    let games = games::check(root, &settings.game_workspaces, packages, &mut violations)?;
    Ok(Report {
        members: workspace.members().len(),
        engine_crates: counts.engine_crates,
        dependencies: counts.dependencies,
        games_checked: games.checked,
        games_absent: games.absent,
        violations,
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::process;
    use crate::test_support::{TemporaryDirectory, commit, package_manifest};
    use crate::workspace::DependencyKind;

    /// The test of the work package: the crates of this very workspace keep every rule.
    #[test]
    fn this_workspace_keeps_the_rules_of_the_crate_graph() -> Result<()> {
        let report = verify_at(Path::new(env!("CARGO_MANIFEST_DIR")), &Settings::default())?;
        let found: Vec<String> = report.violations.iter().map(ToString::to_string).collect();
        assert!(
            found.is_empty(),
            "the crate graph breaks its rules:\n{}",
            found.join("\n")
        );
        assert!(report.engine_crates > 0, "no crate of the engine was found");
        Ok(())
    }

    /// The files every workspace written for a test needs besides its crates: the
    /// declarations of the layers, a design that cites nothing, the stack rule.
    fn write_declarations(directory: &TemporaryDirectory, table: &str, map: &str) -> Result<()> {
        directory.write(read::LAYER_TABLE, table)?;
        directory.write(read::LAYER_MAP, map)?;
        directory.write(
            "docs/design/core.md",
            "# Core\n\n| **Statut** | VALIDÉ |\n| **Chantier** | P1 |\n\n\
             ## 10. Stack et dépendances\n\n### 3.6 Modules\n",
        )?;
        directory.write("docs/regles/04-stack-imposee.md", "# Stack\n")?;
        directory.write(".gitignore", "/target/\n")
    }

    fn generate_lock_file(directory: &TemporaryDirectory) -> Result<()> {
        process::capture(
            process::cargo()
                .args(["generate-lockfile", "--offline"])
                .current_dir(directory.path()),
        )
        .map(|_| ())
    }

    fn no_games() -> Settings {
        Settings {
            game_workspaces: Vec::new(),
            ..Settings::default()
        }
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
        write_declarations(
            &directory,
            "low\tP1\t0\nhigh\tP1\t1\n",
            "### Couche 0 — Socle\n| `low` |\n### Couche 1 — Cœur\n| `high` |\n",
        )?;
        commit(&directory)?;

        // Without a lock file, the check cannot be made: an error, not a success.
        match verify_at(directory.path(), &no_games()) {
            Err(Error::Io { path, .. }) => assert!(path.ends_with(read::LOCK_FILE)),
            other => panic!("expected the lock file to be missing, got {other:?}"),
        }
        generate_lock_file(&directory)?;
        let report = verify_at(directory.path(), &no_games())?;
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
        let json = report.to_json();
        assert_eq!(json.get("passed"), Some(&Value::Bool(false)));
        let first = json
            .get("violations")
            .and_then(Value::as_array)
            .and_then(<[Value]>::first);
        assert_eq!(
            first
                .and_then(|violation| violation.get("fields"))
                .and_then(|fields| fields.get("dependency_kind"))
                .and_then(Value::as_str),
            Some("build")
        );

        // A layer written as text is named with its crate.
        directory.write(
            "crates/low/Cargo.toml",
            &crate_manifest("low", Some("\"0\""), ""),
        )?;
        let report = verify_at(directory.path(), &no_games())?;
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

    /// What the manifests declare about modules, on a workspace written for the test: one
    /// case per refusal, next to a neighbour that passes.
    #[test]
    fn reports_what_the_manifests_of_modules_break() -> Result<()> {
        let directory = TemporaryDirectory::create("crate-graph-modules")?;
        let crate_at = |name: &str, layer: u32, tables: &str| -> Result<()> {
            directory.write(
                &format!("crates/{name}/Cargo.toml"),
                &package_manifest(
                    name,
                    &format!("[package.metadata.t3dd]\ncouche = {layer}\n{tables}"),
                ),
            )?;
            directory.write(&format!("crates/{name}/src/lib.rs"), "")
        };
        directory.write(
            "Cargo.toml",
            "[workspace]\nresolver = \"3\"\nmembers = [\"crates/*\"]\n",
        )?;
        crate_at(
            "t3dd_base",
            0,
            "kind = \"socle\"\n[dependencies]\nt3dd_sky = { path = \"../t3dd_sky\" }\n",
        )?;
        crate_at(
            "t3dd_sky",
            0,
            "kind = \"module\"\npublic-deps = [\"t3dd_rain\", \"absent\"]\n\
             build-script = \"docs/design/core.md#3.6\"\n\
             [package.metadata.t3dd.module]\nname = \"sky\"\nextra-domains = [\"memory\"]\n\
             hosts = [\"game\"]\nrequires = [\"rain\", \"sea\", \"wind\"]\n\
             default-only-in = \"sometimes\"\nneeds = [\"gpu.compute\", \"GPU\"]\n\
             [dependencies]\nt3dd_rain = { path = \"../t3dd_rain\" }\n",
        )?;
        directory.write("crates/t3dd_sky/build.rs", "fn main() {}\n")?;
        crate_at(
            "t3dd_rain",
            0,
            "kind = \"module\"\n[package.metadata.t3dd.module]\nname = \"rain\"\n",
        )?;
        crate_at(
            "t3dd_wind",
            0,
            "kind = \"module\"\n[package.metadata.t3dd.module]\nname = \"wind\"\n",
        )?;
        crate_at("t3dd_save", 0, "kind = \"socle\"\n")?;
        // A value of the wrong type, kept as written.
        crate_at("t3dd_moss", 0, "web-target = \"yes\"\n")?;
        crate_at("t3dd_glow", 0, "[dependencies]\nglam = \"0.34\"\n")?;
        directory.write("crates/t3dd_glow/build.rs", "fn main() {}\n")?;
        let names = [
            "t3dd_base",
            "t3dd_glow",
            "t3dd_moss",
            "t3dd_rain",
            "t3dd_save",
            "t3dd_sky",
            "t3dd_wind",
        ];
        let table: String = names
            .iter()
            .map(|name| format!("{name}\tP1\t0\n"))
            .collect();
        let map: String = names.iter().map(|name| format!("| `{name}` |\n")).collect();
        write_declarations(&directory, &table, &format!("### Couche 0 — Socle\n{map}"))?;
        commit(&directory)?;
        // `glam` is a crate of a registry: the description without dependencies needs no
        // network, but the lock file does. Its packages are written by hand instead.
        let lock: String = names
            .iter()
            .map(|name| format!("[[package]]\nname = \"{name}\"\nversion = \"0.0.0\"\n\n"))
            .collect();
        directory.write(read::LOCK_FILE, &format!("version = 4\n\n{lock}"))?;

        let report = verify_at(directory.path(), &no_games())?;
        let found: Vec<(&str, String)> = report
            .violations
            .iter()
            .map(|violation| (violation.identifier(), violation.to_string()))
            .collect();
        let identifiers: Vec<&str> = found.iter().map(|(identifier, _)| *identifier).collect();
        assert_eq!(
            identifiers,
            [
                "build-script-unjustified",
                "malformed-metadata",
                "mechanic-without-module",
                "public-dep-not-a-dependency",
                "requires-unknown-module",
                "requires-not-a-dependency",
                "default-only-in-invalid",
                "needs-not-a-fact",
                "domain-owned-twice",
                "socle-depends-on-module",
                "socle-depends-on-module",
                "reserved-dependency",
            ],
            "{found:#?}"
        );
        let message = |identifier: &str| {
            found
                .iter()
                .find(|(found, _)| *found == identifier)
                .map(|(_, message)| message.clone())
                .unwrap_or_default()
        };
        assert!(message("public-dep-not-a-dependency").contains("`absent`"));
        assert!(message("build-script-unjustified").contains("`t3dd_glow`"));
        assert!(message("requires-unknown-module").contains("`sea`"));
        assert!(message("requires-not-a-dependency").contains("`wind`"));
        assert!(message("needs-not-a-fact").contains("`GPU`"));
        assert!(message("domain-owned-twice").contains("`memory`"));
        let malformed = message("malformed-metadata");
        assert!(
            malformed.contains("`t3dd_moss`") && malformed.contains("`web-target`"),
            "{malformed}"
        );
        Ok(())
    }
}
