//! The one list of what stays out of a shipped build, `tools/hors-livre.tsv`: the options of the
//! tests, the modules of their aids, the programs of the tooling, and the only exceptions wanted
//! in a shipped build, each with its reason (docs/specs/P1-coeur-du-moteur/008-modules-et-compilation/001-workspace-sommaire-et-validation.md, amendment 46). Read by the
//! rule of the manifests (`test_support`), by the rule of the sources (`test_modules`) and by
//! `dev.shipped_build.check`; a line that names nothing of the workspace any more is refused
//! ([`check`], [`TestOptionList::check_modules`]), so the list keeps nothing dead. `test-support`
//! is an option of the tests whatever the list says, and a list without its line is refused.

use std::collections::BTreeSet;
use std::ffi::OsStr;
use std::fs;
use std::path::{Component, Path};

use conformity_check::layout::RUST_EXTENSION;

use crate::error::{Error, Result};
use crate::words::{TABLE_COLUMN_SEPARATOR, TABLE_COMMENT, action};

use crate::workspace::DependencyKind;

use super::manifest::Package;
use super::platform_features::DEPENDENCY_FEATURE_SEPARATOR;
use super::read::declaration;
use super::test_support::{TEST_SUPPORT, option_turned_on};
use super::violation::Violation;

/// The list, relative to the root of the workspace.
pub const TEST_OPTION_LIST: &str = "tools/hors-livre.tsv";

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

/// Fixed (standard): the folder of a build directory where Cargo has a build script write
/// (`OUT_DIR`).
const SCRIPT_OUTPUT_FOLDER: &str = "out";

/// An option of the tests, or a module of aids, of one crate or of every crate.
#[derive(Debug, Clone, PartialEq, Eq)]
struct Scoped {
    /// The crate that declares it; `None` for every crate.
    package: Option<String>,
    /// The option, or the module.
    name: String,
}

impl Scoped {
    /// Whether this is `name` of `package`.
    fn is(&self, package: &str, name: &str) -> bool {
        self.name == name && self.package.as_deref().is_none_or(|own| own == package)
    }

    /// The entry as the list writes it, after its kind.
    fn written(&self) -> String {
        format!(
            "{}{DEPENDENCY_FEATURE_SEPARATOR}{}",
            self.package.as_deref().unwrap_or(EVERY_CRATE),
            self.name
        )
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
    options: Vec<Scoped>,
    /// The modules of aids.
    modules: Vec<Scoped>,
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
        let text = fs::read_to_string(&path).map_err(Error::io(action::READ, &path))?;
        Self::parse(&text, &path)
    }

    /// Reads the text `text` of the list at `path`. A list without the line `*/test-support` is
    /// refused: the rule of `test-support` never hangs on a line the list could lose.
    pub fn parse(text: &str, path: &Path) -> Result<Self> {
        let mut list = Self::default();
        for (index, line) in text.lines().enumerate() {
            if line.trim().is_empty() || line.starts_with(TABLE_COMMENT) {
                continue;
            }
            let error = declaration(path, index);
            let columns: Vec<&str> = line.split(TABLE_COLUMN_SEPARATOR).map(str::trim).collect();
            let [kind, name, reason] = columns[..] else {
                return Err(error(format!(
                    "{COLUMNS} columns separated by tabs are expected: kind, name, reason"
                )));
            };
            if name.is_empty() || reason.is_empty() {
                return Err(error("a line names something and says why".to_owned()));
            }
            match kind {
                KIND_OPTION => list.options.push(scoped_of(name, "option", &error)?),
                KIND_MODULE => list.modules.push(scoped_of(name, "module", &error)?),
                KIND_ALLOWED => {
                    let (asker, option) = name.split_once(ASKER_SEPARATOR).ok_or_else(|| {
                        error(format!(
                            "an exception is written `<crate>{ASKER_SEPARATOR}<crate>/<option>`"
                        ))
                    })?;
                    let Scoped {
                        package: Some(package),
                        name: feature,
                    } = scoped_of(option, "option", &error)?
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
        let every_crate = Scoped {
            package: None,
            name: TEST_SUPPORT.to_owned(),
        };
        if !list.options.contains(&every_crate) {
            return Err(Error::Failed {
                message: format!(
                    "`{}` has no line of kind `{KIND_OPTION}` named \
                     `{EVERY_CRATE}{DEPENDENCY_FEATURE_SEPARATOR}{TEST_SUPPORT}`: the option that \
                     opens the aids of the tests is always one of the tests, and the list says so",
                    path.display()
                ),
            });
        }
        Ok(list)
    }

    /// Whether `feature` of `package` is an option of the tests: `test-support`, always, or an
    /// option the list names.
    pub fn is_test_option(&self, package: &str, feature: &str) -> bool {
        feature == TEST_SUPPORT
            || self
                .options
                .iter()
                .any(|option| option.is(package, feature))
    }

    /// Whether an exception of the list names `feature` of `package`, whatever crate asks it.
    pub fn has_exception(&self, package: &str, feature: &str) -> bool {
        self.admits(package, feature, |_| true)
    }

    /// Whether `module` of `package` is a module of aids of the list.
    pub fn names_module(&self, package: &str, module: &str) -> bool {
        self.modules.iter().any(|entry| entry.is(package, module))
    }

    /// Adds to `violations` every module of aids of the list that no crate bears among the names
    /// `present`: for each member, the stems of the source files under its `src/`, and the
    /// folders above them.
    pub fn check_modules(
        &self,
        present: &BTreeSet<(String, String)>,
        violations: &mut Vec<Violation>,
    ) {
        for module in &self.modules {
            if !present
                .iter()
                .any(|(package, name)| module.is(package, name))
            {
                violations.push(Violation::TestListUnknown {
                    entry: format!("{KIND_MODULE} {}", module.written()),
                });
            }
        }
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

    /// The module of aids of `package` the source file `path`, relative to the folder of that
    /// member or to its `src/`, belongs to: a file `<module>.rs`, or a file under a folder
    /// `<module>`. Only the folders of `path` are read: a folder above it tells nothing.
    pub fn module_of(&self, package: &str, path: &Path) -> Option<&str> {
        self.module_where(path, |module| {
            module.package.as_deref().is_none_or(|own| own == package)
        })
    }

    /// The module of aids the file `path`, relative to the root of the workspace and under the
    /// folder of no member (a folder beside the members), belongs to, as [`Self::module_of`]
    /// tells it, by the lines of every crate only: a file of no member may be of a third party,
    /// which a line of one crate never names.
    pub fn module_of_no_member(&self, path: &Path) -> Option<&str> {
        self.module_where(path, |module| module.package.is_none())
    }

    /// The module of aids the file `path`, relative to a build directory, belongs to, as
    /// [`Self::module_of_no_member`] tells it: only the part of `path` under the first folder
    /// `out`, where a build script writes, is read, never the folders of the layout of Cargo
    /// above it (`release/build/<package>/<hash>/`); a file under no such folder, by its name
    /// alone.
    pub fn module_of_built(&self, path: &Path) -> Option<&str> {
        let mut parts = path.components();
        let written: &Path = if parts
            .by_ref()
            .any(|part| part.as_os_str() == SCRIPT_OUTPUT_FOLDER)
        {
            parts.as_path()
        } else {
            path.file_name().map(Path::new)?
        };
        self.module_of_no_member(written)
    }

    /// The module of aids among those `scoped` accepts that the file `path` belongs to.
    fn module_where(&self, path: &Path, scoped: impl Fn(&Scoped) -> bool) -> Option<&str> {
        self.modules
            .iter()
            .filter(|module| scoped(module))
            .map(|module| module.name.as_str())
            .find(|module| module_names(path).any(|name| name == *module))
    }
}

/// The names a module of aids could bear in the source file `path`, relative to the folder that
/// holds it: the stem of a file of Rust, then the name of each folder above it.
pub(super) fn module_names(path: &Path) -> impl Iterator<Item = &OsStr> {
    let stem = path
        .extension()
        .filter(|extension| *extension == RUST_EXTENSION)
        .and_then(|_| path.file_stem());
    let folders = path
        .parent()
        .into_iter()
        .flat_map(Path::components)
        .filter_map(|component| match component {
            Component::Normal(name) => Some(name),
            _ => None,
        });
    stem.into_iter().chain(folders)
}

/// The option or the module, `what`, written `name`: `<crate>/<name>` or `*/<name>`.
fn scoped_of(name: &str, what: &str, error: &impl Fn(String) -> Error) -> Result<Scoped> {
    let (package, own) = name
        .split_once(DEPENDENCY_FEATURE_SEPARATOR)
        .filter(|(package, own)| !package.is_empty() && !own.is_empty())
        .ok_or_else(|| {
            error(format!(
                "a line of this kind is written `<crate>{DEPENDENCY_FEATURE_SEPARATOR}<{what}>`, \
                 `{EVERY_CRATE}` for every crate"
            ))
        })?;
    Ok(Scoped {
        package: (package != EVERY_CRATE).then(|| package.to_owned()),
        name: own.to_owned(),
    })
}

/// Adds to `violations` every line of `list` that names nothing of the members `packages`: an
/// option no member declares (but `*/test-support`, which every list holds), an exception whose
/// crate no longer turns the option on outside the tests (by a declaration of `[dependencies]` or
/// `[build-dependencies]`, or by one of its features) or whose option is not one of the tests, a
/// program of the tooling that is not a member. The modules of aids are read with the sources
/// (`test_modules`).
pub fn check(list: &TestOptionList, packages: &[Package], violations: &mut Vec<Violation>) {
    let member = |name: &str| packages.iter().find(|package| package.name == name);
    let declares = |package: &Package, feature: &str| package.feature(feature).is_some();
    let mut unknown = |entry: String| violations.push(Violation::TestListUnknown { entry });
    for option in &list.options {
        let declared = match &option.package {
            Some(name) => member(name).is_some_and(|package| declares(package, &option.name)),
            // The line every list must hold is never dead, even in a workspace that shares no aid.
            None if option.name == TEST_SUPPORT => true,
            None => packages
                .iter()
                .any(|package| declares(package, &option.name)),
        };
        if !declared {
            unknown(format!("{KIND_OPTION} {}", option.written()));
        }
    }
    for allowance in &list.allowed {
        let asks = member(&allowance.asker).is_some_and(|asker| turns_on(list, asker, allowance));
        if !asks || !list.is_test_option(&allowance.package, &allowance.feature) {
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

/// Whether `asker` turns on the option of `allowance` outside the tests: by a declaration that is
/// not of `[dev-dependencies]`, or by one of its features that is not an option of the tests of
/// `list` (one that is is itself turned on only in the tests).
fn turns_on(list: &TestOptionList, asker: &Package, allowance: &Allowance) -> bool {
    let by_declaration = asker.dependencies.iter().any(|dependency| {
        dependency.kind != DependencyKind::Development
            && dependency.name == allowance.package
            && dependency.features.contains(&allowance.feature)
    });
    by_declaration
        || asker.features.iter().any(|(feature, turned_on)| {
            !list.is_test_option(&asker.name, feature)
                && turned_on.iter().any(|value| {
                    option_turned_on(asker, value)
                        == Some((allowance.package.as_str(), allowance.feature.as_str()))
                })
        })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::crate_graph::manifest::Dependency;

    const PATH: &str = "tools/list.tsv";

    /// The line every list holds.
    const TEST_SUPPORT_LINE: &str = "option\t*/test-support\tthe aids\n";

    fn parsed(text: &str) -> Result<TestOptionList> {
        TestOptionList::parse(text, Path::new(PATH))
    }

    /// The list `text`, after the line every list holds.
    fn with_test_support(text: &str) -> Result<TestOptionList> {
        parsed(&format!("{TEST_SUPPORT_LINE}{text}"))
    }

    #[test]
    fn reads_each_kind_of_line() -> Result<()> {
        let list = parsed(
            "# comment\n\noption\t*/test-support\tthe aids\n\
             option\towner/probe\ta probe\nmodule\t*/test_support\tthe module\n\
             module\towner/built\tthe built probe\n\
             allowed\tuser>owner/probe\tthe pattern\ntool\txtask\tthe tooling\n",
        )?;
        assert!(list.is_test_option("any", "test-support"));
        assert!(list.is_test_option("owner", "probe"));
        assert!(!list.is_test_option("other", "probe"));
        assert!(list.allows("user", "owner", "probe"));
        assert!(!list.allows("other", "owner", "probe"));
        assert!(list.has_exception("owner", "probe") && !list.has_exception("owner", "plain"));
        assert!(list.is_tool("xtask") && !list.is_tool("user"));
        assert!(list.names_module("any", "test_support") && !list.names_module("any", "support"));
        assert!(list.names_module("owner", "built") && !list.names_module("other", "built"));
        Ok(())
    }

    #[test]
    fn refuses_a_malformed_line() {
        for line in [
            "option\t*/test-support",
            "option\ttest-support\tno crate",
            "option\t/test-support\tno crate",
            "module\ttest_support\tno crate",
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

    /// `test-support` is an option of the tests whatever the list says, and a list that loses
    /// its line is refused.
    #[test]
    fn test_support_never_hangs_on_a_line() {
        for text in [
            "",
            "option\towner/probe\ta probe\n",
            "option\towner/test-support\tone crate only\n",
        ] {
            match parsed(text) {
                Err(Error::Failed { message }) => {
                    assert!(message.contains("*/test-support"), "{message}");
                }
                other => panic!("{text:?}: {other:?}"),
            }
        }
        assert!(TestOptionList::default().is_test_option("any", TEST_SUPPORT));
    }

    #[test]
    fn tells_the_files_of_a_module_of_aids() -> Result<()> {
        let list =
            with_test_support("module\t*/test_support\tthe module\nmodule\towner/built\tb\n")?;
        for path in [
            "test_support.rs",
            "test_support/aids.rs",
            "widgets/test_support.rs",
        ] {
            assert_eq!(
                list.module_of("any", Path::new(path)),
                Some("test_support"),
                "{path}"
            );
        }
        for path in ["test_supports.rs", "support.rs", "test_support.txt"] {
            assert_eq!(list.module_of("any", Path::new(path)), None, "{path}");
        }
        // A module of one crate is told in that crate only.
        assert_eq!(
            list.module_of("owner", Path::new("probe/built.rs")),
            Some("built")
        );
        assert_eq!(list.module_of("other", Path::new("probe/built.rs")), None);
        // A file of no member, of a third party maybe, by the lines of every crate only.
        assert_eq!(list.module_of_no_member(Path::new("probe/built.rs")), None);
        assert_eq!(
            list.module_of_no_member(Path::new("beside/test_support/a.rs")),
            Some("test_support")
        );
        // In a build directory, only what a build script wrote under `out` is read.
        for (path, module) in [
            ("release/build/test_support/1/out/a.rs", None),
            (
                "release/build/a/1/out/test_support/a.rs",
                Some("test_support"),
            ),
            ("release/build/a/1/out/built.rs", None),
            ("release/test_support/a.rs", None),
            ("release/test_support.rs", Some("test_support")),
        ] {
            assert_eq!(list.module_of_built(Path::new(path)), module, "{path}");
        }
        let names: Vec<&OsStr> = module_names(Path::new("a/b/c.rs")).collect();
        assert_eq!(names, ["c", "a", "b"]);
        Ok(())
    }

    fn package(name: &str, features: &[(&str, &[&str])], dependencies: Vec<Dependency>) -> Package {
        Package::of_test(
            name,
            Path::new("/w").join(name).join(crate::workspace::MANIFEST),
            features,
            dependencies,
        )
    }

    /// A declaration of `kind` on `owner` that turns on `features`.
    fn on_owner(kind: DependencyKind, features: &[&str]) -> Dependency {
        Dependency {
            name: "owner".to_owned(),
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

    fn unknown_entries(violations: &[Violation]) -> Vec<String> {
        violations
            .iter()
            .map(|violation| match violation {
                Violation::TestListUnknown { entry } => entry.clone(),
                other => panic!("{other:?}"),
            })
            .collect()
    }

    #[test]
    fn a_line_that_names_nothing_is_refused() -> Result<()> {
        let list = with_test_support(
            "option\towner/probe\tb\noption\towner/gone\tc\n\
             allowed\tuser>owner/probe\td\nallowed\tother>owner/probe\te\n\
             allowed\tuser>owner/plain\tf\ntool\tuser\tg\ntool\tgone\th\n",
        )?;
        let packages = [
            package(
                "owner",
                &[("test-support", &[]), ("probe", &[]), ("plain", &[])],
                Vec::new(),
            ),
            package(
                "user",
                &[],
                vec![on_owner(DependencyKind::Normal, &["probe", "plain"])],
            ),
            package("other", &[], Vec::new()),
        ];
        let mut violations = Vec::new();
        check(&list, &packages, &mut violations);
        // `*/test-support` holds even where no member declares it.
        let mut alone = Vec::new();
        check(&list, &[package("other", &[], Vec::new())], &mut alone);
        assert!(
            !unknown_entries(&alone)
                .iter()
                .any(|entry| entry.contains("test-support"))
        );
        assert_eq!(
            unknown_entries(&violations),
            [
                "option owner/gone",
                "allowed other>owner/probe",
                "allowed user>owner/plain",
                "tool gone",
            ]
        );
        Ok(())
    }

    /// An exception holds while its crate turns the option on outside the tests: by a declaration
    /// of `[dependencies]` or `[build-dependencies]`, or by a feature; a crate that only depends
    /// on the option's crate, or asks the option from its tests or from one of its own options of
    /// the tests, leaves it dead.
    #[test]
    fn an_exception_no_longer_asked_is_refused() -> Result<()> {
        let list = with_test_support("option\towner/probe\tb\nallowed\tuser>owner/probe\tc\n")?;
        let owner = || {
            package(
                "owner",
                &[("test-support", &[]), ("probe", &[])],
                Vec::new(),
            )
        };
        let dead = |features: &[(&str, &[&str])], uses: Vec<Dependency>| {
            let mut violations = Vec::new();
            check(
                &list,
                &[owner(), package("user", features, uses)],
                &mut violations,
            );
            !unknown_entries(&violations).is_empty()
        };
        assert!(!dead(
            &[],
            vec![on_owner(DependencyKind::Normal, &["probe"])]
        ));
        assert!(!dead(
            &[],
            vec![on_owner(DependencyKind::Build, &["probe"])]
        ));
        let mut optional = on_owner(DependencyKind::Normal, &[]);
        optional.optional = true;
        assert!(!dead(&[("shown", &["owner?/probe"])], vec![optional]));
        assert!(dead(&[], vec![on_owner(DependencyKind::Normal, &[])]));
        // Asked by an option of the tests of the crate that asks, the exception is dead too.
        let mut optional = on_owner(DependencyKind::Normal, &[]);
        optional.optional = true;
        assert!(dead(&[("test-support", &["owner?/probe"])], vec![optional]));
        assert!(dead(
            &[],
            vec![on_owner(DependencyKind::Development, &["probe"])]
        ));
        Ok(())
    }

    #[test]
    fn a_module_without_a_file_is_refused() -> Result<()> {
        let list = with_test_support(
            "module\t*/test_kit\ta\nmodule\t*/gone\tb\n\
             module\towner/built\tc\nmodule\tother/built\td\n",
        )?;
        let present: BTreeSet<(String, String)> = [
            ("controls", "lib"),
            ("controls", "widgets"),
            ("controls", "test_kit"),
            ("owner", "built"),
        ]
        .into_iter()
        .map(|(package, name)| (package.to_owned(), name.to_owned()))
        .collect();
        let mut violations = Vec::new();
        list.check_modules(&present, &mut violations);
        assert_eq!(
            unknown_entries(&violations),
            ["module */gone", "module other/built"]
        );
        Ok(())
    }
}
