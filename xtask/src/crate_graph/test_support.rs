//! The option `test-support`, which opens the aids the tests of other crates share
//! (docs/regles/07-conventions-rust.md, « Les aides d'essai partagées entre crates » ;
//! docs/design/workspace.md, §3.3): only a declaration of `[dev-dependencies]` turns it on,
//! whatever its platform; neither a declaration of `[dependencies]` or of
//! `[build-dependencies]` nor a feature does, `default` among them; it turns on nothing itself
//! (`test-support = []`). So a build shipped never holds the aids.
//!
//! The dependency of tests of a crate on itself that turns on `test-support` alone, never
//! renamed, is how the crate's own integration tests reach its aids: the edge it makes is no
//! cycle ([`self_test_dependencies`]). Cargo tolerates that dependency without documenting it;
//! a renamed one it ignores, and the check keeps it as a cycle.

use std::collections::BTreeSet;

use crate::workspace::DependencyKind;

use super::manifest::Package;
use super::violation::Violation;

/// The name of the option that opens the aids of the tests a crate shares with the tests of
/// other crates.
pub const TEST_SUPPORT: &str = "test-support";

/// What separates, in a value of a feature, a dependency from the feature of it the value
/// turns on: `dep/feature`, and `dep?/feature`, which turns it on only when something else
/// turns the dependency on.
const DEPENDENCY_FEATURE_SEPARATOR: char = '/';

/// Adds to `violations` every way the members `packages` turn on an option `test-support`
/// elsewhere than from `[dev-dependencies]`, and every option `test-support` that turns on
/// something. Reads nothing: everything is given.
pub fn check(packages: &[Package], violations: &mut Vec<Violation>) {
    for package in packages {
        // A dependency declared twice outside the tests (normal and for the build script, or
        // for two platforms) is refused once.
        let mut refused = BTreeSet::new();
        for dependency in &package.dependencies {
            if dependency.kind != DependencyKind::Development
                && dependency.features.iter().any(|f| f == TEST_SUPPORT)
                && refused.insert(dependency.name.as_str())
            {
                violations.push(Violation::TestSupportOutsideTests {
                    from: package.name.clone(),
                    to: dependency.name.clone(),
                });
            }
        }
        for (feature, turned_on) in &package.features {
            if feature == TEST_SUPPORT {
                if !turned_on.is_empty() {
                    violations.push(Violation::TestSupportTurnsOn {
                        package: package.name.clone(),
                        turned_on: turned_on.clone(),
                    });
                }
            } else if turned_on.iter().any(|value| turns_on_test_support(value)) {
                violations.push(Violation::TestSupportByFeature {
                    package: package.name.clone(),
                    feature: feature.clone(),
                });
            }
        }
    }
}

/// Whether `value`, written in the list of a feature, turns on an option `test-support`: the
/// package's own (`test-support`), or a dependency's (`dep/test-support`,
/// `dep?/test-support`).
fn turns_on_test_support(value: &str) -> bool {
    let feature = value
        .split_once(DEPENDENCY_FEATURE_SEPARATOR)
        .map_or(value, |(_dependency, feature)| feature);
    feature == TEST_SUPPORT
}

/// The members whose every dependency of tests on themselves turns on exactly
/// `[test-support]` and is not renamed: the edge of tests from each to itself is no cycle.
/// A member that also declares a dependency of tests on itself with another feature, or
/// renamed, keeps its edge, a cycle; a dependency on itself of another kind is a cycle, as
/// it is not of tests.
///
/// A dependency is on the member itself when it bears its name: Cargo takes a crate of that
/// name from elsewhere only renamed, and a renamed one keeps the edge anyway.
pub fn self_test_dependencies(packages: &[Package]) -> BTreeSet<&str> {
    packages
        .iter()
        .filter(|package| {
            let mut on_itself = package
                .dependencies
                .iter()
                .filter(|dependency| {
                    dependency.kind == DependencyKind::Development
                        && dependency.name == package.name
                })
                .peekable();
            on_itself.peek().is_some()
                && on_itself.all(|dependency| {
                    dependency.rename.is_none() && dependency.features == [TEST_SUPPORT]
                })
        })
        .map(|package| package.name.as_str())
        .collect()
}

#[cfg(test)]
mod tests {
    use std::path::{Path, PathBuf};

    use super::*;
    use crate::crate_graph::layers;
    use crate::crate_graph::manifest::Dependency;
    use crate::crate_graph::read::Declarations;
    use crate::crate_graph::{Settings, verify_at};
    use crate::error::Result;
    use crate::test_support::{TemporaryDirectory, commit, package_manifest};
    use crate::workspace::{Member, PathDependency, Workspace};

    const ROOT: &str = "/w";

    /// A member `name` that declares `dependencies` and has `features`.
    fn package(name: &str, features: &[(&str, &[&str])], dependencies: Vec<Dependency>) -> Package {
        Package {
            name: name.to_owned(),
            manifest: Path::new(ROOT).join(name).join("Cargo.toml"),
            kind: None,
            public_deps: Vec::new(),
            build_script: None,
            web_target: false,
            module: None,
            platform_features: Vec::new(),
            dependencies,
            features: features
                .iter()
                .map(|(feature, turned_on)| {
                    let turned_on = turned_on.iter().map(|entry| (*entry).to_owned()).collect();
                    ((*feature).to_owned(), turned_on)
                })
                .collect(),
            has_build_script: false,
            malformed: Vec::new(),
        }
    }

    /// A declaration of `kind` on `name` that turns on `features`, for every platform.
    fn declaration(name: &str, kind: DependencyKind, features: &[&str]) -> Dependency {
        Dependency {
            name: name.to_owned(),
            rename: None,
            kind,
            optional: false,
            features: features
                .iter()
                .map(|feature| (*feature).to_owned())
                .collect(),
            default_features: true,
            target: None,
        }
    }

    /// The owner of the aids, `owner`, with its option, and `user`, which declares `uses`.
    fn refusals(user_features: &[(&str, &[&str])], uses: Vec<Dependency>) -> Vec<Violation> {
        let packages = [
            package("owner", &[(TEST_SUPPORT, &[])], Vec::new()),
            package("user", user_features, uses),
        ];
        let mut violations = Vec::new();
        check(&packages, &mut violations);
        violations
    }

    fn outside_tests() -> Violation {
        Violation::TestSupportOutsideTests {
            from: "user".to_owned(),
            to: "owner".to_owned(),
        }
    }

    fn by_feature(feature: &str) -> Violation {
        Violation::TestSupportByFeature {
            package: "user".to_owned(),
            feature: feature.to_owned(),
        }
    }

    #[test]
    fn test_support_turned_on_by_a_normal_dependency_is_refused() {
        let found = refusals(
            &[],
            vec![declaration(
                "owner",
                DependencyKind::Normal,
                &[TEST_SUPPORT],
            )],
        );
        assert_eq!(found, [outside_tests()]);
        // Declared for every platform and again for one, it is refused once.
        let mut for_one = declaration("owner", DependencyKind::Normal, &[TEST_SUPPORT]);
        for_one.target = Some("cfg(unix)".to_owned());
        let found = refusals(
            &[],
            vec![
                declaration("owner", DependencyKind::Normal, &[TEST_SUPPORT]),
                for_one,
            ],
        );
        assert_eq!(found, [outside_tests()]);
        let message = outside_tests().to_string();
        assert!(
            message.contains("`user`")
                && message.contains("`owner`")
                && message.contains("`[dev-dependencies]`"),
            "{message}"
        );
    }

    #[test]
    fn test_support_turned_on_by_a_build_dependency_is_refused() {
        let found = refusals(
            &[],
            vec![declaration("owner", DependencyKind::Build, &[TEST_SUPPORT])],
        );
        assert_eq!(found, [outside_tests()]);
    }

    #[test]
    fn test_support_turned_on_by_a_feature_is_refused() {
        let uses = || {
            let mut optional = declaration("owner", DependencyKind::Normal, &[]);
            optional.optional = true;
            vec![optional]
        };
        for value in ["owner/test-support", "owner?/test-support"] {
            let found = refusals(&[("shown", &[value])], uses());
            assert_eq!(found, [by_feature("shown")], "{value}");
        }
        // The neighbours that turn on something else pass.
        for value in ["owner/test-supports", "dep:owner", "owner?/shown"] {
            assert_eq!(refusals(&[("shown", &[value])], uses()), [], "{value}");
        }
        let message = by_feature("shown").to_string();
        assert!(
            message.contains("`shown`") && message.contains("`user`"),
            "{message}"
        );
    }

    #[test]
    fn test_support_that_turns_on_anything_is_refused() {
        let packages = [package(
            "owner",
            &[(TEST_SUPPORT, &["dep:foo"]), ("foo", &[])],
            Vec::new(),
        )];
        let mut violations = Vec::new();
        check(&packages, &mut violations);
        let turns_on = Violation::TestSupportTurnsOn {
            package: "owner".to_owned(),
            turned_on: vec!["dep:foo".to_owned()],
        };
        assert_eq!(violations, std::slice::from_ref(&turns_on));
        let message = turns_on.to_string();
        assert!(
            message.contains("`dep:foo`") && message.contains("`test-support = []`"),
            "{message}"
        );
        assert_eq!(turns_on.identifier(), "test-support-turns-on");
    }

    #[test]
    fn test_support_from_a_platform_test_dependency_is_accepted() {
        let mut for_one = declaration("owner", DependencyKind::Development, &[TEST_SUPPORT]);
        for_one.target = Some("cfg(target_os = \"macos\")".to_owned());
        let normal = declaration("owner", DependencyKind::Normal, &[]);
        assert_eq!(refusals(&[], vec![normal.clone(), for_one]), []);
        let everywhere = declaration("owner", DependencyKind::Development, &[TEST_SUPPORT]);
        assert_eq!(refusals(&[], vec![normal, everywhere]), []);
    }

    #[test]
    fn test_support_turned_on_by_its_own_package_is_refused() {
        for feature in ["default", "foo"] {
            let packages = [package(
                "user",
                &[(TEST_SUPPORT, &[]), (feature, &[TEST_SUPPORT])],
                Vec::new(),
            )];
            let mut violations = Vec::new();
            check(&packages, &mut violations);
            assert_eq!(violations, [by_feature(feature)], "{feature}");
        }
    }

    /// A member `name` that depends on itself by `dependencies`: the path of each is its own
    /// folder.
    fn on_itself(name: &str, dependencies: Vec<Dependency>) -> (Member, Package) {
        let directory = Path::new(ROOT).join(name);
        let member = Member {
            name: name.to_owned(),
            manifest: directory.join("Cargo.toml"),
            declared_layer: None,
            targets: Vec::new(),
            path_dependencies: dependencies
                .iter()
                .map(|dependency| PathDependency {
                    directory: directory.clone(),
                    kind: dependency.kind,
                })
                .collect(),
        };
        (member, package(name, &[(TEST_SUPPORT, &[])], dependencies))
    }

    /// The cycles the check of the layers finds in a workspace of one member, outside the
    /// engine, that depends on itself by `dependencies`.
    fn cycles(dependencies: Vec<Dependency>) -> Vec<Violation> {
        let (member, package) = on_itself("owner", dependencies);
        let workspace = Workspace::new(
            PathBuf::from(ROOT),
            Path::new(ROOT).join("target"),
            vec![member],
            Vec::new(),
        );
        let declarations = Declarations {
            table: Default::default(),
            map: Default::default(),
            locked: Vec::new(),
        };
        let packages = [package];
        let mut violations = Vec::new();
        layers::check(
            &workspace,
            &declarations,
            &self_test_dependencies(&packages),
            &mut violations,
        );
        violations
    }

    fn one_node_cycle() -> Violation {
        Violation::Cycle {
            path: vec!["owner".to_owned()],
        }
    }

    #[test]
    fn a_self_test_dependency_on_test_support_is_no_cycle() {
        let tests = declaration("owner", DependencyKind::Development, &[TEST_SUPPORT]);
        assert_eq!(cycles(vec![tests.clone()]), []);
        // Declared again for one platform, the same.
        let mut for_one = tests.clone();
        for_one.target = Some("cfg(unix)".to_owned());
        assert_eq!(cycles(vec![tests, for_one]), []);
        // On itself for the library, it is a cycle.
        let normal = declaration("owner", DependencyKind::Normal, &[TEST_SUPPORT]);
        assert_eq!(cycles(vec![normal]), [one_node_cycle()]);
    }

    #[test]
    fn a_renamed_self_test_dependency_is_a_cycle() {
        let mut renamed = declaration("owner", DependencyKind::Development, &[TEST_SUPPORT]);
        renamed.rename = Some("aids".to_owned());
        assert_eq!(cycles(vec![renamed.clone()]), [one_node_cycle()]);
        // Beside the admitted one, it keeps the edge.
        let tests = declaration("owner", DependencyKind::Development, &[TEST_SUPPORT]);
        assert_eq!(cycles(vec![tests, renamed]), [one_node_cycle()]);
    }

    #[test]
    fn a_self_test_dependency_with_another_feature_is_a_cycle() {
        for features in [&["shown"][..], &[TEST_SUPPORT, "shown"][..], &[][..]] {
            let tests = declaration("owner", DependencyKind::Development, features);
            assert_eq!(cycles(vec![tests]), [one_node_cycle()], "{features:?}");
        }
    }

    /// The whole chain, with Cargo describing a workspace written for the test: a member that
    /// asks the option of another from its tests and reaches its own aids by a dependency of
    /// tests on itself keeps the rules; one that asks it from its library, from a feature, or
    /// on itself renamed, does not.
    #[test]
    fn the_check_of_a_workspace_on_disk_reads_the_rule() -> Result<()> {
        let directory = TemporaryDirectory::create("crate-graph-test-support")?;
        directory.write(
            "Cargo.toml",
            "[workspace]\nresolver = \"3\"\nmembers = [\"tools/*\"]\n",
        )?;
        let member = |name: &str, tables: &str| -> Result<()> {
            directory.write(
                &format!("tools/{name}/Cargo.toml"),
                &package_manifest(name, tables),
            )?;
            directory.write(&format!("tools/{name}/src/lib.rs"), "")
        };
        member(
            "owner",
            "[features]\ntest-support = []\n\
             [dev-dependencies]\nowner = { path = \".\", features = [\"test-support\"] }\n",
        )?;
        member(
            "user",
            "[dependencies]\nowner = { path = \"../owner\" }\n\
             [target.'cfg(unix)'.dev-dependencies]\n\
             owner = { path = \"../owner\", features = [\"test-support\"] }\n",
        )?;
        member(
            "careless",
            "[features]\ntest-support = []\nshown = [\"owner/test-support\"]\n\
             [dependencies]\nowner = { path = \"../owner\", features = [\"test-support\"] }\n\
             [dev-dependencies]\n\
             renamed = { path = \".\", package = \"careless\", features = [\"test-support\"] }\n",
        )?;
        directory.write(conformity_check::crate_map::CRATE_TABLE, "")?;
        directory.write(super::super::read::LAYER_MAP, "")?;
        directory.write(
            "docs/design/core.md",
            "# Core\n\n| **Statut** | VALIDÉ |\n| **Chantier** | P1 |\n\n\
             ## 10. Stack et dépendances\n",
        )?;
        directory.write("docs/regles/04-stack-imposee.md", "# Stack\n")?;
        directory.write(".gitignore", "/target/\n")?;
        commit(&directory)?;
        directory.generate_lock_file()?;
        let settings = Settings {
            game_workspaces: Vec::new(),
        };
        let report = verify_at(directory.path(), &settings)?;
        assert_eq!(
            report.violations,
            [
                Violation::Cycle {
                    path: vec!["careless".to_owned()]
                },
                Violation::TestSupportOutsideTests {
                    from: "careless".to_owned(),
                    to: "owner".to_owned(),
                },
                Violation::TestSupportByFeature {
                    package: "careless".to_owned(),
                    feature: "shown".to_owned(),
                },
            ]
        );
        Ok(())
    }
}
