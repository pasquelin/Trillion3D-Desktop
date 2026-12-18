//! Features tied to some platforms (DEC-117).
//!
//! A crate marks such a feature in its manifest:
//! `[package.metadata.t3dd.platform-features] <feature> = { platforms = ["macos"], design =
//! "<design>#<section>" }`. Every other feature is built and tested on the three systems of
//! the continuous integration. The check refuses a mark that names a feature the crate does
//! not have, a platform that is not one of the project, a reference to a section that does
//! not exist, and a feature that turns on a marked one without being marked for the same
//! platforms or fewer: without that last refusal, a portable feature would pull in the
//! feature of one system, and the rule would be got round. For the same reason, a
//! dependency declared for more platforms than a marked feature it turns on is refused.

use std::collections::{BTreeMap, BTreeSet};

use super::justification::Sections;
use super::manifest::{PLATFORM_FEATURES_TABLE, Package, PlatformFeature};
use super::violation::Violation;

/// The platforms a feature can be tied to, the three systems of the continuous
/// integration, each with the target whose resolved graph stands for it. A fixed list, not
/// a setting: one more value would be one more platform for the whole project.
pub const PLATFORM_TARGETS: &[(&str, &str)] = &[
    ("macos", "aarch64-apple-darwin"),
    ("linux", "x86_64-unknown-linux-gnu"),
    ("windows", "x86_64-pc-windows-msvc"),
];

/// The names of the platforms of [`PLATFORM_TARGETS`].
pub const PLATFORMS: &[&str] = &[
    PLATFORM_TARGETS[0].0,
    PLATFORM_TARGETS[1].0,
    PLATFORM_TARGETS[2].0,
];

/// The words of a `cfg(…)` expression, spaces left out, that name platforms of the
/// project: a family of systems, or the maker of the systems of Apple, whose only system
/// among the platforms is macOS.
const PLATFORM_WORDS: &[(&str, &[&str])] = &[
    ("unix", &["macos", "linux"]),
    ("windows", &["windows"]),
    ("target_vendor=\"apple\"", &["macos"]),
];

/// What names a system in a `cfg(…)` expression, spaces left out, before its quoted name.
/// A system that is none of the platforms names none of them.
const TARGET_OS_KEY: &str = "target_os=";

/// What starts a `cfg(…)` expression, and the list of systems it may hold, spaces left out.
const CFG_START: &str = "cfg(";
const ANY_START: &str = "any(";

/// The parts of a `cfg(…)` expression that make it other than a list of systems (`not`,
/// `all`): such a declaration is read as one for every platform.
const NARROWING_WORDS: &[&str] = &["not(", "all("];

/// What separates the terms of a list in a `cfg(…)` expression.
const CFG_SEPARATOR: char = ',';

/// What closes a list in a `cfg(…)` expression.
const CFG_END: char = ')';

/// The feature that stands for the default features of a crate.
const DEFAULT_FEATURE: &str = "default";

/// What turns on a dependency rather than a feature, in the list of a feature.
pub const DEPENDENCY_PREFIX: &str = "dep:";

/// What separates a dependency from one of its features, in the list of a feature:
/// `dep/feature`, and `dep?/feature`, which turns it on only when something else turns the
/// dependency on.
pub const DEPENDENCY_FEATURE_SEPARATOR: char = '/';

/// What marks, after the name of a dependency, a feature turned on only if the dependency
/// is.
const WEAK_DEPENDENCY_MARK: char = '?';

/// What an entry of the list of a feature turns on: the feature `option` of the package itself
/// (`option`, the dependency `None`) or of the dependency named locally `dependency`
/// (`dependency/option`, `dependency?/option`); `None` for a dependency turned on alone
/// (`dep:name`). The one reading of an entry: each caller then tells what the names stand for.
pub(super) fn split_entry(entry: &str) -> Option<(Option<&str>, &str)> {
    if entry.starts_with(DEPENDENCY_PREFIX) {
        return None;
    }
    Some(match entry.split_once(DEPENDENCY_FEATURE_SEPARATOR) {
        Some((dependency, option)) => (
            Some(dependency.trim_end_matches(WEAK_DEPENDENCY_MARK)),
            option,
        ),
        None => (None, entry),
    })
}

/// A feature of a member: the crate, then the feature.
type FeatureId<'p> = (&'p str, &'p str);

/// The features of the members, what each turns on, and the marks.
pub struct Features<'p> {
    /// Each member, by its name.
    by_name: BTreeMap<&'p str, &'p Package>,
    /// Each feature of each member, in the order of the members and of their features.
    all: Vec<FeatureId<'p>>,
    /// What each feature turns on directly, among the features of the members.
    turns_on: BTreeMap<FeatureId<'p>, Vec<FeatureId<'p>>>,
    /// The mark of each feature tied to platforms.
    marks: BTreeMap<FeatureId<'p>, &'p PlatformFeature>,
}

impl<'p> Features<'p> {
    /// Reads the features of `packages`, the members of the workspace.
    pub fn of(packages: &'p [Package]) -> Self {
        let by_name: BTreeMap<&'p str, &'p Package> = packages
            .iter()
            .map(|package| (package.name.as_str(), package))
            .collect();
        let mut all = Vec::new();
        let mut turns_on = BTreeMap::new();
        let mut marks = BTreeMap::new();
        for package in packages {
            for mark in &package.platform_features {
                marks.insert((package.name.as_str(), mark.feature.as_str()), mark);
            }
            for (feature, enabled) in &package.features {
                let id = (package.name.as_str(), feature.as_str());
                all.push(id);
                let targets: Vec<FeatureId<'p>> = enabled
                    .iter()
                    .filter_map(|entry| target_of(package, &by_name, entry))
                    .collect();
                turns_on.insert(id, targets);
            }
        }
        Self {
            by_name,
            all,
            turns_on,
            marks,
        }
    }

    /// The marked features `feature` turns on, itself included, each with its mark.
    fn marked_from(&self, feature: FeatureId<'p>) -> Vec<(FeatureId<'p>, &'p PlatformFeature)> {
        let mut reached = self.closure(feature);
        reached.insert(feature);
        reached
            .into_iter()
            .filter_map(|id| self.marks.get(&id).map(|&mark| (id, mark)))
            .collect()
    }

    /// Every feature `start` turns on, directly or through other features, itself left out.
    fn closure(&self, start: FeatureId<'p>) -> BTreeSet<FeatureId<'p>> {
        let mut reached = BTreeSet::new();
        let mut pending = vec![start];
        while let Some(feature) = pending.pop() {
            for &next in self.turns_on.get(&feature).into_iter().flatten() {
                if next != start && reached.insert(next) {
                    pending.push(next);
                }
            }
        }
        reached
    }

    /// Whether a feature may be turned on on `platform`: neither it nor any feature it
    /// turns on is tied to other platforms.
    fn permitted_on(&self, feature: FeatureId<'p>, platform: &str) -> bool {
        let allows = |id: &FeatureId<'p>| {
            self.marks
                .get(id)
                .is_none_or(|mark| mark.platforms.iter().any(|named| named == platform))
        };
        allows(&feature) && self.closure(feature).iter().all(allows)
    }

    /// The features permitted on `platform`, as `<crate>/<feature>`: every feature of the
    /// members, but those tied to other platforms, and those that turn such a feature on.
    pub fn permitted(&self, platform: &str) -> Vec<String> {
        self.permitted_where(platform, |_| true)
    }

    /// The features of the member `package` permitted on `platform`, as `<crate>/<feature>`:
    /// those of [`Features::permitted`] that are its own.
    pub fn permitted_of(&self, platform: &str, package: &str) -> Vec<String> {
        self.permitted_where(platform, |member| member == package)
    }

    /// The features permitted on `platform` of the members `member` keeps.
    fn permitted_where(&self, platform: &str, member: impl Fn(&str) -> bool) -> Vec<String> {
        self.all
            .iter()
            .filter(|&&feature| member(feature.0) && self.permitted_on(feature, platform))
            .map(|&feature| feature_path(feature))
            .collect()
    }
}

/// A feature of a member as Cargo names it from outside: `<crate>/<feature>`.
fn feature_path((package, feature): FeatureId<'_>) -> String {
    format!("{package}{DEPENDENCY_FEATURE_SEPARATOR}{feature}")
}

/// The feature of a member an entry of a feature's list turns on, if it is one.
fn target_of<'p>(
    package: &'p Package,
    by_name: &BTreeMap<&str, &'p Package>,
    entry: &'p str,
) -> Option<FeatureId<'p>> {
    let (dependency, feature) = split_entry(entry)?;
    let member: &'p Package = match dependency {
        Some(local) => by_name
            .get(package.dependency(local)?.name.as_str())
            .copied()?,
        None => package,
    };
    member
        .feature(feature)
        .map(|_| (member.name.as_str(), feature))
}

/// Adds what the marks of features tied to platforms break to `violations`.
pub fn check(packages: &[Package], sections: &mut Sections<'_>, violations: &mut Vec<Violation>) {
    for package in packages {
        for mark in &package.platform_features {
            if package.feature(&mark.feature).is_none() {
                violations.push(Violation::PlatformFeatureUnknown {
                    name: package.name.clone(),
                    feature: mark.feature.clone(),
                });
            }
            for platform in &mark.platforms {
                if !PLATFORMS.contains(&platform.as_str()) {
                    violations.push(Violation::PlatformUnknown {
                        name: package.name.clone(),
                        feature: mark.feature.clone(),
                        platform: platform.clone(),
                    });
                }
            }
            if !mark
                .design
                .as_deref()
                .is_some_and(|reference| sections.exists(reference))
            {
                violations.push(Violation::JustificationNotFound {
                    name: package.name.clone(),
                    key: format!("{PLATFORM_FEATURES_TABLE}.{}.design", mark.feature),
                    reference: mark.design.clone(),
                });
            }
        }
    }

    let features = Features::of(packages);
    for &feature in &features.all {
        let own = features.marks.get(&feature);
        for reached in features.closure(feature) {
            let Some(mark) = features.marks.get(&reached) else {
                continue;
            };
            let narrow_enough = own.is_some_and(|own| {
                own.platforms
                    .iter()
                    .all(|platform| mark.platforms.contains(platform))
            });
            if !narrow_enough {
                violations.push(Violation::PlatformFeatureLeaks {
                    name: feature.0.to_owned(),
                    feature: feature.1.to_owned(),
                    activates: feature_path(reached),
                    platforms: mark.platforms.clone(),
                });
            }
        }
    }
    check_declarations(packages, &features, violations);
}

/// A dependency on a member that turns on a marked feature, by its list of features or its
/// default features, must be declared for the platforms of the mark or fewer.
fn check_declarations<'p>(
    packages: &'p [Package],
    features: &Features<'p>,
    violations: &mut Vec<Violation>,
) {
    for package in packages {
        for dependency in &package.dependencies {
            let Some(&member) = features.by_name.get(dependency.name.as_str()) else {
                continue;
            };
            let declared_for = platforms_of(dependency.target.as_deref());
            let turned_on = dependency
                .features
                .iter()
                .map(String::as_str)
                .chain(dependency.default_features.then_some(DEFAULT_FEATURE))
                .filter(|feature| member.feature(feature).is_some());
            let mut reported = BTreeSet::new();
            for feature in turned_on {
                for (marked, mark) in features.marked_from((member.name.as_str(), feature)) {
                    let narrow_enough = declared_for
                        .iter()
                        .all(|platform| mark.platforms.iter().any(|named| named == platform));
                    if !narrow_enough && reported.insert(marked) {
                        violations.push(Violation::PlatformDependencyLeaks {
                            name: package.name.clone(),
                            dependency: dependency.local_name().to_owned(),
                            activates: feature_path(marked),
                            platforms: mark.platforms.clone(),
                        });
                    }
                }
            }
        }
    }
}

/// The platforms a declaration is for: every platform without a target; the platform a
/// target of [`PLATFORM_TARGETS`] stands for; the platforms a `cfg(…)` expression names,
/// when it is a list of systems, families of systems or the maker of Apple's, alone or in
/// `any(…)`. A system that is none of the platforms adds none. Every platform for anything
/// else, which this reading does not weigh: another target, `not(…)`, `all(…)`, another
/// key.
fn platforms_of(target: Option<&str>) -> Vec<&'static str> {
    let Some(target) = target else {
        return PLATFORMS.to_vec();
    };
    if let Some(&(platform, _)) = PLATFORM_TARGETS
        .iter()
        .find(|(_, triple)| *triple == target)
    {
        return vec![platform];
    }
    let compact: String = target
        .chars()
        .filter(|character| !character.is_whitespace())
        .collect();
    let Some(inner) = compact
        .strip_prefix(CFG_START)
        .and_then(|rest| rest.strip_suffix(CFG_END))
    else {
        return PLATFORMS.to_vec();
    };
    if NARROWING_WORDS.iter().any(|word| inner.contains(word)) {
        return PLATFORMS.to_vec();
    }
    let inner = inner
        .strip_prefix(ANY_START)
        .and_then(|rest| rest.strip_suffix(CFG_END))
        .unwrap_or(inner);
    let mut named: Vec<&'static str> = Vec::new();
    for word in inner.split(CFG_SEPARATOR) {
        let systems: Option<&[&'static str]> = match word.strip_prefix(TARGET_OS_KEY) {
            Some(quoted) => Some(
                PLATFORMS
                    .iter()
                    .find(|platform| quoted.trim_matches('"') == **platform)
                    .map(std::slice::from_ref)
                    .unwrap_or_default(),
            ),
            None => PLATFORM_WORDS
                .iter()
                .find(|(family, _)| *family == word)
                .map(|(_, systems)| *systems),
        };
        let Some(systems) = systems else {
            return PLATFORMS.to_vec();
        };
        for &system in systems {
            if !named.contains(&system) {
                named.push(system);
            }
        }
    }
    named
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::crate_graph::manifest::Dependency;
    use crate::error::Result;
    use crate::test_support::TemporaryDirectory;
    use crate::workspace::DependencyKind;

    fn package(name: &str, features: &[(&str, &[&str])]) -> Package {
        Package::of_test(
            name,
            format!("/w/{name}/Cargo.toml").into(),
            features,
            Vec::new(),
        )
    }

    fn mark(feature: &str, platforms: &[&str], design: Option<&str>) -> PlatformFeature {
        PlatformFeature {
            feature: feature.to_owned(),
            platforms: platforms
                .iter()
                .map(|platform| (*platform).to_owned())
                .collect(),
            design: design.map(str::to_owned),
        }
    }

    const DESIGN: &str = "docs/specs/P2-fenetre-carte-graphique-et-affichage/010-carte-graphique/001-gpu-sommaire-et-validation.md#4.2";

    /// `gpu` has a feature tied to macOS, `metal`, and three that turn it on: `fast`, tied
    /// to macOS as well, `wide`, tied to macOS and Linux, and `all`, tied to nothing.
    /// `app` turns on `metal` through its dependency, renamed `graphics`.
    fn packages() -> Vec<Package> {
        let mut gpu = package(
            "gpu",
            &[
                ("metal", &[]),
                ("fast", &["metal"]),
                ("wide", &["fast"]),
                ("all", &["wide", "dep:extra"]),
                ("plain", &[]),
            ],
        );
        gpu.platform_features = vec![
            mark("metal", &["macos"], Some(DESIGN)),
            mark("fast", &["macos"], Some(DESIGN)),
            mark("wide", &["macos", "linux"], Some(DESIGN)),
        ];
        let mut app = package("app", &[("render", &["graphics?/metal"]), ("default", &[])]);
        app.dependencies.push(Dependency {
            name: "gpu".to_owned(),
            rename: Some("graphics".to_owned()),
            kind: DependencyKind::Normal,
            optional: true,
            features: Vec::new(),
            default_features: false,
            target: None,
        });
        vec![gpu, app]
    }

    #[test]
    fn a_feature_tied_to_a_platform_is_permitted_there_only() {
        let packages = packages();
        let features = Features::of(&packages);
        assert_eq!(
            features.permitted("macos"),
            [
                "gpu/metal",
                "gpu/fast",
                "gpu/wide",
                "gpu/all",
                "gpu/plain",
                "app/render",
                "app/default"
            ]
        );
        assert_eq!(features.permitted("linux"), ["gpu/plain", "app/default"]);
        assert_eq!(features.permitted("windows"), ["gpu/plain", "app/default"]);
        // The features of one member: its own among those, nothing of another member.
        assert_eq!(
            features.permitted_of("macos", "app"),
            ["app/render", "app/default"]
        );
        assert_eq!(features.permitted_of("linux", "gpu"), ["gpu/plain"]);
        assert!(features.permitted_of("linux", "absent").is_empty());
    }

    #[test]
    fn refuses_a_feature_that_leaks_a_feature_of_fewer_platforms() -> Result<()> {
        let directory = TemporaryDirectory::create("platform-features");
        directory.write(
            "docs/specs/P2-fenetre-carte-graphique-et-affichage/010-carte-graphique/001-gpu-sommaire-et-validation.md",
            "# GPU\n\n### 4.2 Metal\n",
        );
        let mut sections = Sections::new(directory.path());
        let mut violations = Vec::new();
        check(&packages(), &mut sections, &mut violations);
        let leaks: Vec<(String, String, String)> = violations
            .iter()
            .filter_map(|violation| match violation {
                Violation::PlatformFeatureLeaks {
                    name,
                    feature,
                    activates,
                    ..
                } => Some((name.clone(), feature.clone(), activates.clone())),
                _ => None,
            })
            .collect();
        let leak = |name: &str, feature: &str, activates: &str| {
            (name.to_owned(), feature.to_owned(), activates.to_owned())
        };
        // `fast` is tied to macOS like `metal`: no leak. `wide` adds Linux to both;
        // `all` and `render` are tied to nothing.
        assert_eq!(
            leaks,
            [
                leak("gpu", "wide", "gpu/fast"),
                leak("gpu", "wide", "gpu/metal"),
                leak("gpu", "all", "gpu/fast"),
                leak("gpu", "all", "gpu/metal"),
                leak("gpu", "all", "gpu/wide"),
                leak("app", "render", "gpu/metal"),
            ]
        );
        assert_eq!(violations.len(), leaks.len(), "{violations:?}");
        Ok(())
    }

    #[test]
    fn refuses_a_mark_that_names_what_does_not_exist() -> Result<()> {
        let directory = TemporaryDirectory::create("platform-marks");
        directory.write(
            "docs/specs/P2-fenetre-carte-graphique-et-affichage/010-carte-graphique/001-gpu-sommaire-et-validation.md",
            "### 4.2 Metal\n",
        );
        let mut gpu = package("gpu", &[("metal", &[])]);
        gpu.platform_features = vec![
            mark("metal", &["macos", "beos"], Some(DESIGN)),
            mark("vulkan", &["linux"], Some(DESIGN)),
            mark(
                "metal",
                &["macos"],
                Some(
                    "docs/specs/P2-fenetre-carte-graphique-et-affichage/010-carte-graphique/001-gpu-sommaire-et-validation.md#9",
                ),
            ),
            mark("metal", &["macos"], None),
        ];
        let mut sections = Sections::new(directory.path());
        let mut violations = Vec::new();
        check(&[gpu], &mut sections, &mut violations);
        let identifiers: Vec<&str> = violations.iter().map(Violation::identifier).collect();
        assert_eq!(
            identifiers,
            [
                "platform-unknown",
                "platform-feature-unknown",
                "justification-not-found",
                "justification-not-found",
            ]
        );
        Ok(())
    }

    /// A declaration `gpu = { …, features = ["metal"] }` for every platform turns on a
    /// feature of macOS on every system: refused. Declared for macOS alone, it passes; so
    /// does a feature that is no mark. Default features count when the declaration keeps
    /// them.
    #[test]
    fn refuses_a_declaration_that_turns_on_a_feature_beyond_its_platforms() {
        let mut gpu = package(
            "gpu",
            &[("metal", &[]), ("plain", &[]), ("default", &["metal"])],
        );
        gpu.platform_features = vec![mark("metal", &["macos"], Some(DESIGN))];
        let declaration = |features: &[&str], default_features, target: Option<&str>| Dependency {
            name: "gpu".to_owned(),
            rename: None,
            kind: DependencyKind::Normal,
            optional: false,
            features: features
                .iter()
                .map(|feature| (*feature).to_owned())
                .collect(),
            default_features,
            target: target.map(str::to_owned),
        };
        let leaks = |dependency: Dependency| {
            let mut app = package("app", &[]);
            app.dependencies.push(dependency);
            let packages = [gpu.clone(), app];
            let features = Features::of(&packages);
            let mut violations = Vec::new();
            check_declarations(&packages, &features, &mut violations);
            violations
        };
        let leak = Violation::PlatformDependencyLeaks {
            name: "app".to_owned(),
            dependency: "gpu".to_owned(),
            activates: "gpu/metal".to_owned(),
            platforms: vec!["macos".to_owned()],
        };
        assert_eq!(
            leaks(declaration(&["metal"], false, None)),
            std::slice::from_ref(&leak)
        );
        assert_eq!(
            leaks(declaration(&[], true, None)),
            std::slice::from_ref(&leak)
        );
        assert_eq!(
            leaks(declaration(&["metal"], false, Some("cfg(unix)"))),
            [leak]
        );
        for passes in [
            declaration(&["metal"], false, Some("cfg(target_os = \"macos\")")),
            declaration(&["metal"], true, Some("aarch64-apple-darwin")),
            // As the project writes its dependencies on the systems of Apple.
            declaration(&["metal"], false, Some("cfg(target_vendor = \"apple\")")),
            declaration(
                &["metal"],
                false,
                Some("cfg(any(target_os = \"macos\", target_os = \"ios\"))"),
            ),
            declaration(&["plain"], false, None),
        ] {
            assert_eq!(leaks(passes.clone()), [], "{passes:?}");
        }
    }

    #[test]
    fn reads_the_platforms_a_declaration_is_for() {
        assert_eq!(platforms_of(None), PLATFORMS);
        assert_eq!(platforms_of(Some("cfg(windows)")), ["windows"]);
        assert_eq!(platforms_of(Some("cfg(unix)")), ["macos", "linux"]);
        assert_eq!(
            platforms_of(Some("cfg(any(target_os = \"linux\", windows))")),
            ["linux", "windows"]
        );
        assert_eq!(platforms_of(Some("x86_64-pc-windows-msvc")), ["windows"]);
        // A system that is none of the platforms adds none: the systems of Apple other
        // than macOS, Android.
        assert_eq!(
            platforms_of(Some(
                "cfg(any(target_os = \"macos\", target_os = \"ios\", target_os = \"tvos\", \
                 target_os = \"visionos\"))"
            )),
            ["macos"]
        );
        assert_eq!(
            platforms_of(Some("cfg(target_os = \"android\")")),
            [] as [&str; 0]
        );
        // The maker of Apple's systems: macOS, among the platforms.
        assert_eq!(
            platforms_of(Some("cfg(target_vendor = \"apple\")")),
            ["macos"]
        );
        assert_eq!(
            platforms_of(Some("cfg(any(target_vendor = \"apple\", windows))")),
            ["macos", "windows"]
        );
        // What this reading does not weigh counts as every platform: never too lenient.
        for every in [
            "cfg(not(windows))",
            "cfg(all(unix, target_arch = \"aarch64\"))",
            "cfg(not(target_os = \"android\"))",
            "cfg(target_family = \"unix\")",
            "cfg(target_vendor = \"pc\")",
            "wasm32-unknown-unknown",
        ] {
            assert_eq!(platforms_of(Some(every)), PLATFORMS, "{every}");
        }
    }
}
