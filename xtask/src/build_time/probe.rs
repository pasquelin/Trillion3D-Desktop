//! The change the incremental measure makes: a probe function added to a crate of the
//! copy, whose one-line body changes before each trial.

use std::fs;
use std::path::{Path, PathBuf};

use super::Options;
use super::builder::LIBRARY_KINDS;
use super::layout::Layout;
use crate::error::{Error, Result};
use crate::words::action;
use crate::workspace::{BINARY_KIND, Member, Workspace};

/// Name of the function the incremental measure adds to the modified crate.
const PROBE_FUNCTION: &str = "xtask_build_time_probe";

/// The options of `cargo build` that compile what a development dependency serves: the tests,
/// the benchmarks and the examples.
const TEST_OPTIONS: &[&str] = &[
    "--all-targets",
    "--bench",
    "--benches",
    "--example",
    "--examples",
    "--test",
    "--tests",
];

/// Whether the build given the arguments `arguments` compiles tests, benchmarks or examples.
fn builds_tests(arguments: &[String]) -> bool {
    arguments.iter().any(|argument| {
        let option = argument
            .split_once('=')
            .map_or(argument.as_str(), |(option, _)| option);
        TEST_OPTIONS.contains(&option)
    })
}

/// Which crate the incremental measure modifies, and where.
#[derive(Debug)]
pub(super) struct Modification {
    /// The crate.
    pub(super) crate_name: String,
    /// Its index among the members of the workspace.
    pub(super) member: usize,
    /// The source file that receives the probe function, relative to the workspace root.
    pub(super) file: PathBuf,
    /// The indices of the members that depend on the crate, directly or not, sorted: for
    /// development only when the build compiles the tests ([`builds_tests`]); without arguments
    /// for the build, only those a plain build compiles. Empty for a leaf crate.
    pub(super) dependents: Vec<usize>,
}

impl Modification {
    /// Chooses the crate and the file to modify: the crate the options name, or else the leaf
    /// on top of the graph of `workspace` ([`super::default_modified_crate`]). Refuses a crate
    /// that is not a leaf unless asked, and a crate the measured build would not build: a
    /// plain `cargo build` builds the default members only. Arguments for the measured build
    /// may build others; whether they do is checked after the first build.
    pub(super) fn plan(workspace: &Workspace, options: &Options) -> Result<Self> {
        let name = match &options.modified_crate {
            Some(name) => name.clone(),
            None => super::default_modified_crate(workspace)?,
        };
        let Some((index, member)) = workspace.member(&name) else {
            return Err(Error::UnknownCrate { name });
        };
        if options.cargo_arguments.is_empty() && !workspace.is_default_member(&name) {
            return Err(Error::NotADefaultMember { name });
        }
        let mut dependents = if builds_tests(&options.cargo_arguments) {
            workspace.dependents_with_tests_of(index)
        } else {
            workspace.dependents_of(index)
        };
        // Without arguments for the build, a dependent a plain build does not compile is
        // no dependent of the measure. With some, the build says which it compiles.
        if options.cargo_arguments.is_empty() {
            let built = workspace.members_built_by_default();
            dependents.retain(|dependent| built.binary_search(dependent).is_ok());
        }
        if !dependents.is_empty() && !options.allow_dependents {
            return Err(Error::NotALeaf {
                name,
                dependents: names(workspace, &dependents),
            });
        }
        let Some(source) = probe_file(member) else {
            return Err(Error::NoModifiableTarget { name });
        };
        Ok(Self {
            crate_name: name,
            member: index,
            file: in_workspace(&workspace.root, source)?,
            dependents,
        })
    }
}

/// The names of the members at `indices`.
pub(super) fn names(workspace: &Workspace, indices: &[usize]) -> Vec<String> {
    indices
        .iter()
        .filter_map(|&index| workspace.members().get(index))
        .map(|member| member.name.clone())
        .collect()
}

/// The root source file of the target of a crate that can hold the probe function.
///
/// A library is preferred, then a binary ([`BINARY_KIND`]), which holds the probe function when
/// the crate has no library. A procedural-macro crate cannot: it exports nothing but its macros.
pub(super) fn probe_file(member: &Member) -> Option<&Path> {
    LIBRARY_KINDS
        .iter()
        .chain([&BINARY_KIND])
        .find_map(|wanted| {
            member
                .targets
                .iter()
                .find(|target| target.kinds.iter().any(|kind| kind == wanted))
                .map(|target| target.source.as_path())
        })
}

/// A path of the workspace, relative to its root. Both come from the same description
/// of the workspace by Cargo, which names them alike.
fn in_workspace(root: &Path, path: &Path) -> Result<PathBuf> {
    path.strip_prefix(root)
        .map(Path::to_path_buf)
        .map_err(|_| Error::OutsideWorkspace {
            path: path.to_path_buf(),
        })
}

/// The source text of the probe function whose body returns `value`.
///
/// It is public and documented, so that it raises no warning in a library that refuses
/// them, and it is called by nothing: only its own crate is rebuilt for it, and whatever
/// depends on that crate. In a binary, a public item nothing calls falls under the lint
/// `dead_code_pub_in_binary`, which the compiler allows by default (Rust 1.97 and later):
/// a binary crate that turns that lint on warns about the probe.
fn probe_source(value: usize) -> String {
    format!(
        "\n/// Build-time measurement probe: it exists only in the measured copy of the \
         workspace.\npub fn {PROBE_FUNCTION}() -> usize {{\n    {value}\n}}\n"
    )
}

/// The probe function, in the copy of the modified crate.
pub(super) struct Probe {
    /// The file that holds it, in the copy.
    file: PathBuf,
    /// What the file held before the measure.
    original: String,
}

impl Probe {
    /// Reads the file of the copy that will hold the probe function.
    pub(super) fn open(layout: &Layout, modification: &Modification) -> Result<Self> {
        let file = layout.path(&layout.snapshot).join(&modification.file);
        let original = fs::read_to_string(&file).map_err(Error::io(action::READ, &file))?;
        Ok(Self { file, original })
    }

    /// Writes the file with a probe function that returns `value`.
    pub(super) fn set(&self, value: usize) -> Result<()> {
        let text = format!("{}{}", self.original, probe_source(value));
        fs::write(&self.file, text).map_err(Error::io(action::WRITE, &self.file))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::build_time::Measure;
    use crate::build_time::fixture::{fixture, options};
    use crate::test_support::package_manifest;
    use crate::workspace::Target;

    fn member_with(kinds: &[&str]) -> Member {
        Member {
            name: "sample".to_owned(),
            manifest: PathBuf::from("/w/sample/Cargo.toml"),
            declared_layer: None,
            targets: kinds
                .iter()
                .map(|kind| Target {
                    name: (*kind).to_owned(),
                    kinds: vec![(*kind).to_owned()],
                    source: PathBuf::from(format!("/w/sample/src/{kind}.rs")),
                    required_features: Vec::new(),
                })
                .collect(),
            path_dependencies: Vec::new(),
        }
    }

    #[test]
    fn prefers_the_library_and_refuses_a_procedural_macro() {
        let both = member_with(&["bin", "example", "lib"]);
        assert_eq!(probe_file(&both), Some(Path::new("/w/sample/src/lib.rs")));
        let binary = member_with(&["test", "bin"]);
        assert_eq!(probe_file(&binary), Some(Path::new("/w/sample/src/bin.rs")));
        assert_eq!(probe_file(&member_with(&["proc-macro"])), None);
        assert_eq!(probe_file(&member_with(&[])), None);
    }

    #[test]
    fn changes_one_line_between_two_trials() {
        let (first, second) = (probe_source(1), probe_source(2));
        let differing: Vec<(&str, &str)> = first
            .lines()
            .zip(second.lines())
            .filter(|(first, second)| first != second)
            .collect();
        assert_eq!(differing, [("    1", "    2")]);
        assert_eq!(first.lines().count(), second.lines().count());
        assert!(first.contains(&format!("pub fn {PROBE_FUNCTION}() -> usize {{")));
    }

    #[test]
    fn plans_the_modification_of_a_leaf_crate() -> Result<()> {
        let directory = fixture("probe-plan")?;
        let workspace = Workspace::load(directory.path())?;
        let mut options = options(Measure::Incremental)?;

        let modification = Modification::plan(&workspace, &options)?;
        assert_eq!(modification.crate_name, "leaf");
        assert_eq!(modification.file, Path::new("crates/leaf/src/lib.rs"));
        assert!(modification.dependents.is_empty());
        assert_eq!(
            workspace
                .members()
                .get(modification.member)
                .map(|m| m.name.as_str()),
            Some("leaf")
        );

        options.modified_crate = Some("app".to_owned());
        assert_eq!(
            Modification::plan(&workspace, &options)?.file,
            Path::new("app/src/main.rs")
        );

        options.modified_crate = Some("absent".to_owned());
        let absent = Modification::plan(&workspace, &options);
        assert!(matches!(absent, Err(Error::UnknownCrate { .. })));
        // An option to correct: status 2, for a measure alone as for a series.
        assert_eq!(
            absent.err().map(|error| error.exit_status()),
            Some(t3dd_base::exit_status::USAGE)
        );

        // A member a plain build leaves out is refused, unless the build is told more.
        options.modified_crate = Some("tool".to_owned());
        assert!(matches!(
            Modification::plan(&workspace, &options),
            Err(Error::NotADefaultMember { .. })
        ));
        options.cargo_arguments = vec!["--package".to_owned(), "tool".to_owned()];
        assert_eq!(
            Modification::plan(&workspace, &options)?.file,
            Path::new("tool/src/lib.rs")
        );
        Ok(())
    }

    #[test]
    fn a_build_of_the_tests_is_told_by_its_arguments() {
        let given = |words: &[&str]| {
            builds_tests(
                &words
                    .iter()
                    .map(|&word| word.to_owned())
                    .collect::<Vec<_>>(),
            )
        };
        assert!(given(&["--tests"]));
        assert!(given(&["--package", "leaf", "--test=one"]));
        assert!(!given(&["--package", "tests"]));
        assert!(!given(&[]));
    }

    /// With no crate named, the measure reads the leaf of the graph: `app` and `leaf` depend
    /// on one member each, and `app` comes first by name.
    #[test]
    fn reads_the_leaf_when_no_crate_is_named() -> Result<()> {
        let directory = fixture("probe-leaf")?;
        let workspace = Workspace::load(directory.path())?;
        let mut options = options(Measure::Incremental)?;
        options.modified_crate = None;
        assert_eq!(Modification::plan(&workspace, &options)?.crate_name, "app");
        Ok(())
    }

    #[test]
    fn refuses_a_crate_with_dependents_unless_asked() -> Result<()> {
        let directory = fixture("probe-dependents")?;
        let workspace = Workspace::load(directory.path())?;
        let mut options = options(Measure::Incremental)?;
        options.modified_crate = Some("base".to_owned());

        match Modification::plan(&workspace, &options) {
            Err(Error::NotALeaf { name, dependents }) => {
                assert_eq!(name, "base");
                assert_eq!(dependents, ["app", "leaf"]);
            }
            other => panic!("expected a refusal, got {other:?}"),
        }
        options.allow_dependents = true;
        let modification = Modification::plan(&workspace, &options)?;
        assert_eq!(names(&workspace, &modification.dependents), ["app", "leaf"]);
        Ok(())
    }

    #[test]
    fn refuses_a_crate_that_cannot_hold_the_probe() -> Result<()> {
        let directory = fixture("probe-macro")?;
        directory.write(
            "crates/macros/Cargo.toml",
            &package_manifest("macros", "[lib]\nproc-macro = true\n"),
        );
        directory.write("crates/macros/src/lib.rs", "//! Macros.\n");
        let workspace = Workspace::load(directory.path())?;
        let mut options = options(Measure::Incremental)?;
        options.modified_crate = Some("macros".to_owned());
        assert!(matches!(
            Modification::plan(&workspace, &options),
            Err(Error::NoModifiableTarget { .. })
        ));
        Ok(())
    }
}
