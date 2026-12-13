//! The one list of what stays out of a shipped build, `tools/hors-livre.tsv`: the options of the
//! tests, the modules of their aids, the programs of the tooling, and the only exceptions wanted
//! in a shipped build, each with its reason (docs/design/workspace.md, amendment 46). Read by the
//! rule of the manifests (`test_support`) and by `dev.shipped_build.check`; a line that names
//! nothing of the workspace any more is refused ([`check`]), so the list keeps nothing dead.

use std::fs;
use std::path::{Component, Path};

use conformity_check::layout::RUST_EXTENSION;

use crate::error::{Error, Result};

use super::manifest::Package;
use super::platform_features::DEPENDENCY_FEATURE_SEPARATOR;
use super::read::declaration;
use super::violation::Violation;

/// The list, relative to the root of the workspace.
pub const TEST_OPTION_LIST: &str = "tools/hors-livre.tsv";

/// What starts a comment line of the list.
const COMMENT: char = '#';

/// What separates the columns of a line.
const COLUMN_SEPARATOR: char = '\t';

/// Fixed (format): the columns of a line: its kind, its name, its reason.
const COLUMNS: usize = 3;

/// The kind of a line that names an option of the tests.
const KIND_OPTION: &str = "option";

/// The kind of a line that names a module of aids.
const KIND_MODULE: &str = "module";

/// The kind of a line that names an exception wanted in a shipped build.
const KIND_ALLOWED: &str = "allowed";

/// The kind of a line that names a program of the tooling, never shipped.
const KIND_TOOL: &str = "tool";

/// What stands, in the place of a crate, for every crate.
const EVERY_CRATE: &str = "*";

/// What separates, in an exception, the crate that asks from the option it asks.
const ASKER_SEPARATOR: char = '>';

/// An option of the tests.
#[derive(Debug, Clone, PartialEq, Eq)]
struct TestOption {
    /// The crate that declares it; `None` for every crate.
    package: Option<String>,
    /// The option.
    feature: String,
}

impl TestOption {
    /// Whether this is the option `feature` of `package`.
    fn is(&self, package: &str, feature: &str) -> bool {
        self.feature == feature && self.package.as_deref().is_none_or(|name| name == package)
    }
}

/// An exception: the crate `asker` may turn on `option` outside the tests.
#[derive(Debug, Clone, PartialEq, Eq)]
struct Allowance {
    /// The crate that asks.
    asker: String,
    /// The crate whose option it asks.
    package: String,
    /// The option.
    feature: String,
}

/// What the list holds.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct TestOptionList {
    /// The options of the tests.
    options: Vec<TestOption>,
    /// The modules of aids, by name.
    modules: Vec<String>,
    /// The exceptions.
    allowed: Vec<Allowance>,
    /// The programs of the tooling, by crate.
    tools: Vec<String>,
}

impl TestOptionList {
    /// Reads the list under `root`. A missing list is an error, not a success: without it, the
    /// options of the tests but `test-support` could not be told.
    pub fn read(root: &Path) -> Result<Self> {
        let path = root.join(TEST_OPTION_LIST);
        let text = fs::read_to_string(&path).map_err(Error::io("read", &path))?;
        Self::parse(&text, &path)
    }

    /// Reads the text `text` of the list at `path`.
    pub fn parse(text: &str, path: &Path) -> Result<Self> {
        let mut list = Self::default();
        for (index, line) in text.lines().enumerate() {
            if line.trim().is_empty() || line.starts_with(COMMENT) {
                continue;
            }
            let error = declaration(path, index);
            let columns: Vec<&str> = line.split(COLUMN_SEPARATOR).map(str::trim).collect();
            let [kind, name, reason] = columns[..] else {
                return Err(error(format!(
                    "{COLUMNS} columns separated by tabs are expected: kind, name, reason"
                )));
            };
            if name.is_empty() || reason.is_empty() {
                return Err(error("a line names something and says why".to_owned()));
            }
            match kind {
                KIND_OPTION => list.options.push(option_of(name, &error)?),
                KIND_MODULE => list.modules.push(name.to_owned()),
                KIND_ALLOWED => {
                    let (asker, option) = name.split_once(ASKER_SEPARATOR).ok_or_else(|| {
                        error(format!(
                            "an exception is written `<crate>{ASKER_SEPARATOR}<crate>/<option>`"
                        ))
                    })?;
                    let TestOption {
                        package: Some(package),
                        feature,
                    } = option_of(option, &error)?
                    else {
                        return Err(error(format!(
                            "an exception names its crate, never `{EVERY_CRATE}`"
                        )));
                    };
                    list.allowed.push(Allowance {
                        asker: asker.to_owned(),
                        package,
                        feature,
                    });
                }
                KIND_TOOL => list.tools.push(name.to_owned()),
                other => {
                    return Err(error(format!(
                        "`{other}` is not a kind: `{KIND_OPTION}`, `{KIND_MODULE}`, \
                         `{KIND_ALLOWED}` or `{KIND_TOOL}`"
                    )));
                }
            }
        }
        Ok(list)
    }

    /// Whether `feature` of `package` is an option of the tests.
    pub fn is_test_option(&self, package: &str, feature: &str) -> bool {
        self.options
            .iter()
            .any(|option| option.is(package, feature))
    }

    /// Whether `asker` may turn on `feature` of `package` outside the tests.
    pub fn allows(&self, asker: &str, package: &str, feature: &str) -> bool {
        self.admits(package, feature, |name| name == asker)
    }

    /// Whether an exception admits `feature` of `package` for a crate that asks and that
    /// `asks` accepts.
    pub fn admits(&self, package: &str, feature: &str, asks: impl Fn(&str) -> bool) -> bool {
        self.allowed.iter().any(|allowance| {
            allowance.package == package && allowance.feature == feature && asks(&allowance.asker)
        })
    }

    /// Whether `package` is a program of the tooling.
    pub fn is_tool(&self, package: &str) -> bool {
        self.tools.iter().any(|tool| tool == package)
    }

    /// The module of aids the source file `path` belongs to: a file `<module>.rs`, or a file
    /// under a folder `<module>`.
    pub fn module_of(&self, path: &Path) -> Option<&str> {
        let stem = path
            .extension()
            .filter(|extension| *extension == RUST_EXTENSION)
            .and_then(|_| path.file_stem());
        let folders = path.parent().into_iter().flat_map(Path::components);
        self.modules.iter().map(String::as_str).find(|module| {
            stem.is_some_and(|stem| stem == *module)
                || folders.clone().any(
                    |component| matches!(component, Component::Normal(name) if name == *module),
                )
        })
    }
}

/// The option written `name`, `<crate>/<option>` or `*/<option>`.
fn option_of(name: &str, error: &impl Fn(String) -> Error) -> Result<TestOption> {
    let (package, feature) = name
        .split_once(DEPENDENCY_FEATURE_SEPARATOR)
        .filter(|(package, feature)| !package.is_empty() && !feature.is_empty())
        .ok_or_else(|| {
            error(format!(
                "an option is written `<crate>{DEPENDENCY_FEATURE_SEPARATOR}<option>`, \
                 `{EVERY_CRATE}` for every crate"
            ))
        })?;
    Ok(TestOption {
        package: (package != EVERY_CRATE).then(|| package.to_owned()),
        feature: feature.to_owned(),
    })
}

/// Adds to `violations` every line of `list` that names nothing of the members `packages`: an
/// option no member declares, an exception whose crate does not depend on the option's crate
/// or whose option is not one of the tests, a program of the tooling that is not a member.
pub fn check(list: &TestOptionList, packages: &[Package], violations: &mut Vec<Violation>) {
    let member = |name: &str| packages.iter().find(|package| package.name == name);
    let declares = |package: &Package, feature: &str| package.feature(feature).is_some();
    let mut unknown = |entry: String| violations.push(Violation::TestListUnknown { entry });
    for option in &list.options {
        let declared = match &option.package {
            Some(name) => member(name).is_some_and(|package| declares(package, &option.feature)),
            None => packages
                .iter()
                .any(|package| declares(package, &option.feature)),
        };
        if !declared {
            let package = option.package.as_deref().unwrap_or(EVERY_CRATE);
            unknown(format!(
                "{KIND_OPTION} {package}{DEPENDENCY_FEATURE_SEPARATOR}{}",
                option.feature
            ));
        }
    }
    for allowance in &list.allowed {
        let depends = member(&allowance.asker).is_some_and(|asker| {
            asker
                .dependencies
                .iter()
                .any(|dependency| dependency.name == allowance.package)
        });
        if !depends || !list.is_test_option(&allowance.package, &allowance.feature) {
            unknown(format!(
                "{KIND_ALLOWED} {}{ASKER_SEPARATOR}{}{DEPENDENCY_FEATURE_SEPARATOR}{}",
                allowance.asker, allowance.package, allowance.feature
            ));
        }
    }
    for tool in &list.tools {
        if member(tool).is_none() {
            unknown(format!("{KIND_TOOL} {tool}"));
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::crate_graph::manifest::Dependency;
    use crate::workspace::DependencyKind;

    const PATH: &str = "tools/list.tsv";

    fn parsed(text: &str) -> Result<TestOptionList> {
        TestOptionList::parse(text, Path::new(PATH))
    }

    #[test]
    fn reads_each_kind_of_line() -> Result<()> {
        let list = parsed(
            "# comment\n\noption\t*/test-support\tthe aids\n\
             option\towner/probe\ta probe\nmodule\ttest_support\tthe module\n\
             allowed\tuser>owner/probe\tthe pattern\ntool\txtask\tthe tooling\n",
        )?;
        assert!(list.is_test_option("any", "test-support"));
        assert!(list.is_test_option("owner", "probe"));
        assert!(!list.is_test_option("other", "probe"));
        assert!(list.allows("user", "owner", "probe"));
        assert!(!list.allows("other", "owner", "probe"));
        assert!(list.is_tool("xtask") && !list.is_tool("user"));
        assert_eq!(list.modules, ["test_support"]);
        Ok(())
    }

    #[test]
    fn refuses_a_malformed_line() {
        for line in [
            "option\t*/test-support",
            "option\ttest-support\tno crate",
            "option\t/test-support\tno crate",
            "allowed\towner/probe\tno asker",
            "allowed\tuser>*/probe\tevery crate",
            "unknown\tname\treason",
            "tool\txtask\t",
            "tool\txtask\treason\textra",
        ] {
            match parsed(line) {
                Err(Error::Declaration { line: 1, .. }) => {}
                other => panic!("{line:?}: {other:?}"),
            }
        }
    }

    #[test]
    fn tells_the_files_of_a_module_of_aids() -> Result<()> {
        let list = parsed("module\ttest_support\tthe module\n")?;
        for path in [
            "/w/crates/a/src/test_support.rs",
            "/w/crates/a/src/test_support/aids.rs",
        ] {
            assert_eq!(
                list.module_of(Path::new(path)),
                Some("test_support"),
                "{path}"
            );
        }
        for path in [
            "/w/crates/a/src/test_supports.rs",
            "/w/crates/a/src/support.rs",
            "/w/crates/a/test_support.txt",
        ] {
            assert_eq!(list.module_of(Path::new(path)), None, "{path}");
        }
        Ok(())
    }

    fn package(name: &str, features: &[(&str, &[&str])], dependencies: Vec<Dependency>) -> Package {
        Package::of_test(
            name,
            Path::new("/w").join(name).join("Cargo.toml"),
            features,
            dependencies,
        )
    }

    #[test]
    fn a_line_that_names_nothing_is_refused() -> Result<()> {
        let list = parsed(
            "option\t*/test-support\ta\noption\towner/probe\tb\noption\towner/gone\tc\n\
             allowed\tuser>owner/probe\td\nallowed\tother>owner/probe\te\n\
             allowed\tuser>owner/plain\tf\ntool\tuser\tg\ntool\tgone\th\n",
        )?;
        let dependency = Dependency {
            name: "owner".to_owned(),
            rename: None,
            kind: DependencyKind::Normal,
            optional: false,
            features: Vec::new(),
            default_features: true,
            target: None,
        };
        let packages = [
            package(
                "owner",
                &[("test-support", &[]), ("probe", &[]), ("plain", &[])],
                Vec::new(),
            ),
            package("user", &[], vec![dependency]),
            package("other", &[], Vec::new()),
        ];
        let mut violations = Vec::new();
        check(&list, &packages, &mut violations);
        let entries: Vec<String> = violations
            .iter()
            .map(|violation| match violation {
                Violation::TestListUnknown { entry } => entry.clone(),
                other => panic!("{other:?}"),
            })
            .collect();
        assert_eq!(
            entries,
            [
                "option owner/gone",
                "allowed other>owner/probe",
                "allowed user>owner/plain",
                "tool gone",
            ]
        );
        Ok(())
    }
}
