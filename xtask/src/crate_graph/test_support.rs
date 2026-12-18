//! The options of the tests: `test-support`, which opens the aids the tests of other crates
//! share (docs/regles/07-conventions-rust.md, « Les aides d'essai partagées entre crates » ;
//! docs/specs/P1-coeur-du-moteur/008-modules-et-compilation/001-workspace-sommaire-et-validation.md, §3.3), and every other option the list `tools/hors-livre.tsv` names
//! (`test_options`; docs/specs/P1-coeur-du-moteur/008-modules-et-compilation/001-workspace-sommaire-et-validation.md, amendment 46). Only a declaration of
//! `[dev-dependencies]` turns one on, whatever its platform, or another option of the tests, of
//! the same crate or of a crate that depends on it; neither a declaration of `[dependencies]` or
//! of `[build-dependencies]` nor another feature does, `default` among them, but for an exception
//! of the list; `test-support` turns on nothing itself (`test-support = []`). So a build shipped
//! never holds the aids.
//!
//! The dependency of tests of a crate on itself that turns on `test-support` alone, never
//! renamed, is how the crate's own integration tests reach its aids: the edge it makes is no
//! cycle ([`self_test_dependencies`]). Cargo tolerates that dependency without documenting it;
//! a renamed one it ignores, and the check keeps it as a cycle.

use std::collections::BTreeSet;

use crate::workspace::DependencyKind;

use super::manifest::Package;
use super::platform_features::split_entry;
use super::test_options::TestOptionList;
use super::violation::Violation;

/// The name of the option that opens the aids of the tests a crate shares with the tests of
/// other crates.
pub const TEST_SUPPORT: &str = "test-support";

/// Adds to `violations` every way the members `packages` turn on an option of the tests that
/// `list` names elsewhere than from `[dev-dependencies]` or another option of the tests, but for
/// the exceptions of `list`, and every option `test-support` that turns on something. Reads
/// nothing: everything is given.
pub fn check(packages: &[Package], list: &TestOptionList, violations: &mut Vec<Violation>) {
    for package in packages {
        // A dependency declared twice outside the tests (normal and for the build script, or
        // for two platforms) is refused once for each option.
        let mut refused = BTreeSet::new();
        for dependency in &package.dependencies {
            if dependency.kind == DependencyKind::Development {
                continue;
            }
            for feature in &dependency.features {
                if list.is_test_option(&dependency.name, feature)
                    && !list.allows(&package.name, &dependency.name, feature)
                    && refused.insert((dependency.name.as_str(), feature.as_str()))
                {
                    violations.push(Violation::TestOptionOutsideTests {
                        from: package.name.clone(),
                        to: dependency.name.clone(),
                        option: feature.clone(),
                    });
                }
            }
        }
        for (feature, turned_on) in &package.features {
            if feature == TEST_SUPPORT && !turned_on.is_empty() {
                violations.push(Violation::TestSupportTurnsOn {
                    package: package.name.clone(),
                    turned_on: turned_on.clone(),
                });
            }
            if list.is_test_option(&package.name, feature) {
                continue;
            }
            for value in turned_on {
                if let Some((owner, option)) = option_turned_on(package, value)
                    && list.is_test_option(owner, option)
                    && !list.allows(&package.name, owner, option)
                {
                    violations.push(Violation::TestOptionByFeature {
                        package: package.name.clone(),
                        feature: feature.clone(),
                        option: value.clone(),
                    });
                }
            }
        }
    }
}

/// The crate and the option that `value`, written in the list of a feature of `package`, turns
/// on: the package's own (`option`), or a dependency's (`dep/option`, `dep?/option`), the
/// dependency named by its crate; `None` for a dependency turned on alone (`dep:name`).
pub(super) fn option_turned_on<'p>(
    package: &'p Package,
    value: &'p str,
) -> Option<(&'p str, &'p str)> {
    let (dependency, option) = split_entry(value)?;
    let owner = match dependency {
        Some(local) => package
            .dependency(local)
            .map_or(local, |dependency| dependency.name.as_str()),
        None => package.name.as_str(),
    };
    Some((owner, option))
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
    use crate::workspace::{DEFAULT_BUILD_FOLDER, MANIFEST, Member, PathDependency, Workspace};

    const ROOT: &str = "/w";

    /// A member `name` that declares `dependencies` and has `features`.
    fn package(name: &str, features: &[(&str, &[&str])], dependencies: Vec<Dependency>) -> Package {
        Package::of_test(
            name,
            Path::new(ROOT).join(name).join(MANIFEST),
            features,
            dependencies,
        )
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

    /// The list of the tests: `test-support` of every crate and `probe` of `owner`, an option of
    /// the tests, which `pattern` may ask outside the tests.
    fn list() -> TestOptionList {
        let text = "option\t*/test-support\tthe aids\noption\towner/probe\ta probe\n\
                    allowed\tpattern>owner/probe\tthe pattern\n";
        match TestOptionList::parse(text, Path::new(ROOT)) {
            Ok(list) => list,
            Err(error) => panic!("{error}"),
        }
    }

    /// The owner of the aids, `owner`, with its options, and `user`, which declares `uses`.
    fn refusals(user_features: &[(&str, &[&str])], uses: Vec<Dependency>) -> Vec<Violation> {
        refusals_of("user", user_features, uses)
    }

    /// The same, the user named `user`.
    fn refusals_of(
        user: &str,
        user_features: &[(&str, &[&str])],
        uses: Vec<Dependency>,
    ) -> Vec<Violation> {
        let packages = [
            package(
                "owner",
                &[(TEST_SUPPORT, &[]), ("probe", &[]), ("plain", &[])],
                Vec::new(),
            ),
            package(user, user_features, uses),
        ];
        let mut violations = Vec::new();
        check(&packages, &list(), &mut violations);
        violations
    }

    fn outside_tests_of(option: &str) -> Violation {
        Violation::TestOptionOutsideTests {
            from: "user".to_owned(),
            to: "owner".to_owned(),
            option: option.to_owned(),
        }
    }

    fn outside_tests() -> Violation {
        outside_tests_of(TEST_SUPPORT)
    }

    fn by_feature_of(feature: &str, option: &str) -> Violation {
        Violation::TestOptionByFeature {
            package: "user".to_owned(),
            feature: feature.to_owned(),
            option: option.to_owned(),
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
    fn an_option_of_the_list_is_held_as_test_support_is() {
        let found = refusals(
            &[],
            vec![declaration(
                "owner",
                DependencyKind::Normal,
                &["probe", "plain"],
            )],
        );
        assert_eq!(found, [outside_tests_of("probe")]);
        let message = outside_tests_of("probe").to_string();
        assert!(
            message.contains("`probe`") && message.contains("`tools/hors-livre.tsv`"),
            "{message}"
        );
        // From the tests, it passes.
        let tests = declaration("owner", DependencyKind::Development, &["probe"]);
        assert_eq!(refusals(&[], vec![tests]), []);
    }

    #[test]
    fn an_exception_of_the_list_is_admitted_for_its_asker_alone() {
        let asks = || vec![declaration("owner", DependencyKind::Normal, &["probe"])];
        assert_eq!(refusals_of("pattern", &[], asks()), []);
        let by_feature = |user: &str| {
            let mut optional = declaration("owner", DependencyKind::Normal, &[]);
            optional.optional = true;
            refusals_of(user, &[("shown", &["owner/probe"])], vec![optional])
        };
        assert_eq!(by_feature("pattern"), []);
        // Another option of the same crate, or another asker, is refused.
        let more = vec![declaration(
            "owner",
            DependencyKind::Normal,
            &["probe", TEST_SUPPORT],
        )];
        assert_eq!(refusals_of("pattern", &[], more).len(), 1);
        assert_eq!(refusals(&[], asks()), [outside_tests_of("probe")]);
        assert_eq!(by_feature("user"), [by_feature_of("shown", "owner/probe")]);
    }

    #[test]
    fn an_option_of_the_tests_may_turn_on_another() {
        let packages = [package(
            "owner",
            &[(TEST_SUPPORT, &[]), ("probe", &[TEST_SUPPORT])],
            Vec::new(),
        )];
        let mut violations = Vec::new();
        check(&packages, &list(), &mut violations);
        assert_eq!(violations, []);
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
        for value in [
            "owner/test-support",
            "owner?/test-support",
            "owner/probe",
            "owner?/probe",
        ] {
            let found = refusals(&[("shown", &[value])], uses());
            assert_eq!(found, [by_feature_of("shown", value)], "{value}");
        }
        // The neighbours that turn on something else pass.
        for value in [
            "owner/test-supports",
            "dep:owner",
            "owner?/shown",
            "owner/plain",
        ] {
            assert_eq!(refusals(&[("shown", &[value])], uses()), [], "{value}");
        }
        let message = by_feature_of("shown", "owner/probe").to_string();
        assert!(
            message.contains("`shown`")
                && message.contains("`user`")
                && message.contains("`owner/probe`"),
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
        check(&packages, &list(), &mut violations);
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
            check(&packages, &list(), &mut violations);
            assert_eq!(
                violations,
                [by_feature_of(feature, TEST_SUPPORT)],
                "{feature}"
            );
        }
    }

    /// A member `name` that depends on itself by `dependencies`: the path of each is its own
    /// folder.
    fn on_itself(name: &str, dependencies: Vec<Dependency>) -> (Member, Package) {
        let directory = Path::new(ROOT).join(name);
        let member = Member {
            name: name.to_owned(),
            manifest: directory.join(MANIFEST),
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
            Path::new(ROOT).join(DEFAULT_BUILD_FOLDER),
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
        let directory = TemporaryDirectory::create("crate-graph-test-support");
        directory.write(
            MANIFEST,
            "[workspace]\nresolver = \"3\"\nmembers = [\"tools/*\"]\n",
        );
        let member = |name: &str, tables: &str| {
            directory.write(
                &format!("tools/{name}/Cargo.toml"),
                &package_manifest(name, tables),
            );
            directory.write(&format!("tools/{name}/src/lib.rs"), "");
        };
        member(
            "owner",
            "[features]\ntest-support = []\n\
             [dev-dependencies]\nowner = { path = \".\", features = [\"test-support\"] }\n",
        );
        member(
            "user",
            "[dependencies]\nowner = { path = \"../owner\" }\n\
             [target.'cfg(unix)'.dev-dependencies]\n\
             owner = { path = \"../owner\", features = [\"test-support\"] }\n",
        );
        member(
            "careless",
            "[features]\ntest-support = []\nshown = [\"owner/test-support\"]\n\
             [dependencies]\nowner = { path = \"../owner\", features = [\"test-support\"] }\n\
             [dev-dependencies]\n\
             renamed = { path = \".\", package = \"careless\", features = [\"test-support\"] }\n",
        );
        directory.write(conformity_check::crate_map::CRATE_TABLE, "");
        directory.write(super::super::read::LAYER_MAP, "");
        directory.write(
            super::super::test_options::TEST_OPTION_LIST,
            "option\t*/test-support\tthe aids\n",
        );
        directory.write(
            "docs/specs/P1-coeur-du-moteur/001-socle-du-moteur-et-reglages/001-core-sommaire-et-validation.md",
            "# Core\n\n| **Statut** | VALIDÉ |\n| **Chantier** | P1 |\n\n\
             ## 10. Stack et dépendances\n",
        );
        directory.write("docs/regles/04-stack-imposee.md", "# Stack\n");
        directory.write(t3dd_project::IGNORE_FILE, "/target/\n");
        commit(&directory)?;
        directory.generate_lock_file()?;
        let settings = Settings {
            game_workspaces: Vec::new(),
            ..Settings::default()
        };
        let report = verify_at(directory.path(), &settings)?;
        assert_eq!(
            report.violations,
            [
                Violation::Cycle {
                    path: vec!["careless".to_owned()]
                },
                Violation::TestOptionOutsideTests {
                    from: "careless".to_owned(),
                    to: "owner".to_owned(),
                    option: TEST_SUPPORT.to_owned(),
                },
                Violation::TestOptionByFeature {
                    package: "careless".to_owned(),
                    feature: "shown".to_owned(),
                    option: "owner/test-support".to_owned(),
                },
            ]
        );
        Ok(())
    }
}
