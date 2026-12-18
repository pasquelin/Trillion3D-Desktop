//! `crate-graph`: the rules the crates of the workspace keep between them.
//!
//! - the layers and the cycles, and nothing taken from a path where no member lives
//!   (`layers`);
//! - what the manifests declare about modules and the foundation (`modules`);
//! - the features tied to some platforms (`platform_features`);
//! - the dependencies refused or reserved, and the citation of each entry of
//!   `[workspace.dependencies]` by a design (`dependencies`);
//! - the options of the tests, `test-support` and those of the list `tools/hors-livre.tsv`
//!   (`test_options`), asked only by `[dev-dependencies]`, `test-support` turning on nothing
//!   (`test_support`), and every module the sources place behind one named in the list
//!   (`test_modules`);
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
/// The lists of the maintainer, written once, in the conformity package
/// (docs/specs/P1-coeur-du-moteur/008-modules-et-compilation/001-workspace-sommaire-et-validation.md, §15.12).
pub use conformity_check::maintainer_rules;
pub mod manifest;
mod modules;
pub mod platform_features;
pub mod read;
mod test_modules;
pub mod test_options;
pub mod test_support;
mod toolchain;
mod violation;

use std::path::{Path, PathBuf};

use crate::error::Result;
use crate::workspace::Workspace;

use self::justification::Sections;
use self::manifest::Package;
use self::read::Declarations;
pub use self::violation::Violation;

/// What the check is given beyond the workspace: the values of its settings, resolved by the
/// registry of the settings of the tooling (`docs/specs/P1-coeur-du-moteur/008-modules-et-compilation/001-workspace-sommaire-et-validation.md`, §15.12), or, for a
/// test, their defaults.
#[derive(Debug, Clone)]
pub struct Settings {
    /// The games whose graph is checked, relative to the workspace root.
    pub game_workspaces: Vec<PathBuf>,
    /// How many threads read the sources of the members, one per core of the machine when 0: the
    /// threads of the walk of the modules of `dev.hardcoded.check`, whose setting it takes
    /// (`dev.hardcoded.threads`).
    pub threads: usize,
}

impl Settings {
    /// The settings of the check, from the values `held` of its settings and `reading` of the
    /// settings of the walk of the modules it shares.
    pub fn of(
        held: &crate::settings::CrateGraphSettings,
        reading: &crate::settings::HardcodedSettings,
    ) -> Self {
        Self {
            game_workspaces: crate::settings::texts(&held.game_workspaces)
                .into_iter()
                .map(PathBuf::from)
                .collect(),
            threads: reading.thread_count(),
        }
    }
}

impl Default for Settings {
    /// The defaults of the settings, read from their declaration
    /// (`crate::settings::CrateGraphSettings`).
    fn default() -> Self {
        Self::of(
            &crate::settings::CrateGraphSettings::default(),
            &crate::settings::HardcodedSettings::default(),
        )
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
    let test_options = test_options::TestOptionList::read(root)?;
    let mut violations = Vec::new();
    let self_tests = test_support::self_test_dependencies(packages);
    let counts = layers::check(workspace, &declarations, &self_tests, &mut violations);
    let mut sections = Sections::new(root);
    modules::check(workspace, packages, &mut sections, &mut violations);
    platform_features::check(packages, &mut sections, &mut violations);
    dependencies::check_refused_and_reserved(packages, &mut violations);
    test_support::check(packages, &test_options, &mut violations);
    test_options::check(&test_options, packages, &mut violations);
    test_modules::check(
        root,
        &test_options,
        packages,
        settings.threads,
        &mut violations,
    )?;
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
    use crate::error::Error;
    use crate::test_support::{TemporaryDirectory, commit, package_manifest};
    use crate::workspace::{DependencyKind, MANIFEST};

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
    fn write_declarations(directory: &TemporaryDirectory, table: &str, map: &str) {
        directory.write(conformity_check::crate_map::CRATE_TABLE, table);
        directory.write(read::LAYER_MAP, map);
        directory.write(
            test_options::TEST_OPTION_LIST,
            "option\t*/test-support\tthe aids\n",
        );
        directory.write(
            "docs/specs/P1-coeur-du-moteur/001-socle-du-moteur-et-reglages/001-core-sommaire-et-validation.md",
            "# Core\n\n| **Statut** | VALIDÉ |\n| **Chantier** | P1 |\n\n\
             ## 10. Stack et dépendances\n\n### 3.6 Modules\n",
        );
        directory.write("docs/regles/04-stack-imposee.md", "# Stack\n");
        directory.write(t3dd_project::IGNORE_FILE, "/target/\n");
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
        let directory = TemporaryDirectory::create("crate-graph");
        let crate_manifest = |name: &str, layer: Option<&str>, dependencies: &str| {
            let metadata = layer
                .map(|layer| format!("[package.metadata.t3dd]\ncouche = {layer}\n"))
                .unwrap_or_default();
            package_manifest(name, &format!("{metadata}{dependencies}"))
        };
        directory.write(
            MANIFEST,
            "[workspace]\nresolver = \"3\"\nmembers = [\"crates/*\", \"tool\"]\n",
        );
        directory.write(
            "crates/low/Cargo.toml",
            &crate_manifest(
                "low",
                Some("0"),
                "[dependencies]\nhigh = { path = \"../high\" }\n\
                 [target.'cfg(unix)'.dependencies]\nhigh = { path = \"../high\" }\n",
            ),
        );
        directory.write(
            "crates/high/Cargo.toml",
            &crate_manifest(
                "high",
                Some("1"),
                "[dev-dependencies]\nrenamed = { path = \"../low\", package = \"low\" }\n\
                 [build-dependencies]\ntool = { path = \"../../tool\" }\n",
            ),
        );
        directory.write("tool/Cargo.toml", &crate_manifest("tool", None, ""));
        for source in [
            "crates/low/src/lib.rs",
            "crates/high/src/lib.rs",
            "tool/src/lib.rs",
        ] {
            directory.write(source, "");
        }
        write_declarations(
            &directory,
            "low\tP1\t0\nhigh\tP1\t1\n",
            "### Couche 0 — Socle\n| `low` |\n### Couche 1 — Cœur\n| `high` |\n",
        );
        commit(&directory)?;

        // Without a lock file, the check cannot be made: an error, not a success.
        match verify_at(directory.path(), &no_games()) {
            Err(Error::Io { path, .. }) => assert!(path.ends_with(crate::words::LOCK_FILE)),
            other => panic!("expected the lock file to be missing, got {other:?}"),
        }
        directory.generate_lock_file()?;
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
        let first = report.violations.first().map(Violation::fields);
        assert_eq!(
            first
                .as_ref()
                .and_then(|fields| fields.get("dependency_kind"))
                .and_then(serde_json::Value::as_str),
            Some("build")
        );

        // A layer written as text is named with its crate.
        directory.write(
            "crates/low/Cargo.toml",
            &crate_manifest("low", Some("\"0\""), ""),
        );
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
        let directory = TemporaryDirectory::create("crate-graph-modules");
        let crate_at = |name: &str, layer: u32, tables: &str| {
            directory.write(
                &format!("crates/{name}/Cargo.toml"),
                &package_manifest(
                    name,
                    &format!("[package.metadata.t3dd]\ncouche = {layer}\n{tables}"),
                ),
            );
            directory.write(&format!("crates/{name}/src/lib.rs"), "");
        };
        directory.write(
            MANIFEST,
            "[workspace]\nresolver = \"3\"\nmembers = [\"crates/*\"]\n",
        );
        crate_at(
            "t3dd_base",
            0,
            "kind = \"socle\"\n[dependencies]\nt3dd_sky = { path = \"../t3dd_sky\" }\n",
        );
        crate_at(
            "t3dd_sky",
            0,
            "kind = \"module\"\npublic-deps = [\"t3dd_rain\", \"absent\"]\n\
             build-script = \"docs/specs/P1-coeur-du-moteur/001-socle-du-moteur-et-reglages/001-core-sommaire-et-validation.md#3.6\"\n\
             [package.metadata.t3dd.module]\nname = \"sky\"\nextra-domains = [\"memory\"]\n\
             hosts = [\"game\"]\nrequires = [\"rain\", \"sea\", \"wind\"]\n\
             default-only-in = \"sometimes\"\nneeds = [\"gpu.compute\", \"GPU\"]\n\
             [dependencies]\nt3dd_rain = { path = \"../t3dd_rain\" }\n",
        );
        directory.write("crates/t3dd_sky/build.rs", "fn main() {}\n");
        crate_at(
            "t3dd_rain",
            0,
            "kind = \"module\"\n[package.metadata.t3dd.module]\nname = \"rain\"\n",
        );
        crate_at(
            "t3dd_wind",
            0,
            "kind = \"module\"\n[package.metadata.t3dd.module]\nname = \"wind\"\n\
             extra-domains = [\"audio\"]\n",
        );
        crate_at("t3dd_save", 0, "kind = \"socle\"\n");
        // A value of the wrong type, kept as written.
        crate_at("t3dd_moss", 0, "web-target = \"yes\"\n");
        crate_at("t3dd_glow", 0, "[dependencies]\nglam = \"0.34\"\n");
        directory.write("crates/t3dd_glow/build.rs", "fn main() {}\n");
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
        write_declarations(&directory, &table, &format!("### Couche 0 — Socle\n{map}"));
        commit(&directory)?;
        // `glam` is a crate of a registry: the description without dependencies needs no
        // network, but the lock file does. Its packages are written by hand instead.
        let lock: String = names
            .iter()
            .map(|name| format!("[[package]]\nname = \"{name}\"\nversion = \"0.0.0\"\n\n"))
            .collect();
        directory.write(crate::words::LOCK_FILE, &format!("version = 4\n\n{lock}"));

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
                "domain-reserved",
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
        let reserved = message("domain-reserved");
        assert!(
            reserved.contains("`t3dd_wind`") && reserved.contains("`audio`"),
            "{reserved}"
        );
        let malformed = message("malformed-metadata");
        assert!(
            malformed.contains("`t3dd_moss`") && malformed.contains("`web-target`"),
            "{malformed}"
        );
        Ok(())
    }
}
