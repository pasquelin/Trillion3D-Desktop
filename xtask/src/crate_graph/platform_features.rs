//! Features tied to some platforms (DEC-117).
//!
//! A crate marks such a feature in its manifest:
//! `[package.metadata.t3dd.platform-features] <feature> = { platforms = ["macos"], design =
//! "<design>#<section>" }`. Every other feature is built and tested on the three systems of
//! the continuous integration. The check refuses a mark that names a feature the crate does
//! not have, a platform that is not one of the project, a reference to a section that does
//! not exist, and a feature that turns on a marked one without being marked for the same
//! platforms or fewer: without that last refusal, a portable feature would pull in the
//! feature of one system, and the rule would be got round.

use std::collections::{BTreeMap, BTreeSet};

use super::justification::Sections;
use super::manifest::{PLATFORM_FEATURES_TABLE, Package, PlatformFeature};
use super::violation::Violation;

/// The platforms a feature can be tied to: the three systems of the continuous
/// integration. A fixed list, not a setting: one more value would be one more platform for
/// the whole project.
pub const PLATFORMS: [&str; 3] = ["macos", "linux", "windows"];

/// What turns on a dependency rather than a feature, in the list of a feature.
pub const DEPENDENCY_PREFIX: &str = "dep:";

/// What separates a dependency from one of its features, in the list of a feature.
const DEPENDENCY_FEATURE_SEPARATOR: char = '/';

/// What marks, after the name of a dependency, a feature turned on only if the dependency
/// is.
const WEAK_DEPENDENCY_MARK: char = '?';

/// A feature of a member: the crate, then the feature.
type FeatureId<'p> = (&'p str, &'p str);

/// The features of the members, what each turns on, and the marks.
pub struct Features<'p> {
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
        let by_name: BTreeMap<&str, &Package> = packages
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
            all,
            turns_on,
            marks,
        }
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
        self.all
            .iter()
            .filter(|&&feature| self.permitted_on(feature, platform))
            .map(|(package, feature)| format!("{package}{DEPENDENCY_FEATURE_SEPARATOR}{feature}"))
            .collect()
    }
}

/// The feature of a member an entry of a feature's list turns on, if it is one.
fn target_of<'p>(
    package: &'p Package,
    by_name: &BTreeMap<&str, &'p Package>,
    entry: &'p str,
) -> Option<FeatureId<'p>> {
    if entry.starts_with(DEPENDENCY_PREFIX) {
        return None;
    }
    match entry.split_once(DEPENDENCY_FEATURE_SEPARATOR) {
        Some((dependency, feature)) => {
            let dependency =
                package.dependency(dependency.trim_end_matches(WEAK_DEPENDENCY_MARK))?;
            let member: &'p Package = by_name.get(dependency.name.as_str()).copied()?;
            member
                .feature(feature)
                .map(|_| (member.name.as_str(), feature))
        }
        None => package
            .feature(entry)
            .map(|_| (package.name.as_str(), entry)),
    }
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
                    activates: format!("{}{DEPENDENCY_FEATURE_SEPARATOR}{}", reached.0, reached.1),
                    platforms: mark.platforms.clone(),
                });
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::crate_graph::manifest::Dependency;
    use crate::error::Result;
    use crate::test_support::TemporaryDirectory;
    use crate::workspace::DependencyKind;

    fn package(name: &str, features: &[(&str, &[&str])]) -> Package {
        Package {
            name: name.to_owned(),
            manifest: format!("/w/{name}/Cargo.toml").into(),
            kind: None,
            public_deps: Vec::new(),
            build_script: None,
            web_target: false,
            module: None,
            platform_features: Vec::new(),
            dependencies: Vec::new(),
            features: features
                .iter()
                .map(|(feature, enabled)| {
                    let enabled: Vec<String> =
                        enabled.iter().map(|entry| (*entry).to_owned()).collect();
                    ((*feature).to_owned(), enabled)
                })
                .collect(),
            has_build_script: false,
            malformed: Vec::new(),
        }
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

    const DESIGN: &str = "docs/design/gpu.md#4.2";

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
    }

    #[test]
    fn refuses_a_feature_that_leaks_a_feature_of_fewer_platforms() -> Result<()> {
        let directory = TemporaryDirectory::create("platform-features")?;
        directory.write("docs/design/gpu.md", "# GPU\n\n### 4.2 Metal\n")?;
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
        let directory = TemporaryDirectory::create("platform-marks")?;
        directory.write("docs/design/gpu.md", "### 4.2 Metal\n")?;
        let mut gpu = package("gpu", &[("metal", &[])]);
        gpu.platform_features = vec![
            mark("metal", &["macos", "beos"], Some(DESIGN)),
            mark("vulkan", &["linux"], Some(DESIGN)),
            mark("metal", &["macos"], Some("docs/design/gpu.md#9")),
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
}
