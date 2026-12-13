//! `dev.shipped_build.check`: no test and no aid of the tests in a shipped program, the test
//! pattern excepted (docs/design/workspace.md, amendment 46). Two proofs, for each program of the
//! workspace that is not of the tooling (`tool` in `tools/hors-livre.tsv`), each read alone, as a
//! program is shipped:
//!
//! - the graph Cargo resolves for its build, normal and build dependencies only, every target,
//!   holds no option of the tests the list names, but for its exceptions: what the build turns on,
//!   after the unification of the features, not what one manifest writes;
//! - its own build in the release profile, `cargo build --release --locked --package <program>`,
//!   compiles no file of a module of aids the list names: the files the compiler read, as the file
//!   of dependencies Cargo writes beside the program lists them. An aid inlined or renamed still
//!   sits in a file listed. The build of the whole workspace is not read: Cargo joins there the
//!   features of every member, so that an exception of the test pattern would enter the editor.
//!   The symbols are not read: the release profile strips them (`strip = "symbols"`, DEC-067),
//!   and a second build that kept them would cost a whole optimised build more and prove less.

use std::collections::BTreeSet;
use std::fs;
use std::io::BufRead;
use std::path::{Path, PathBuf};

use serde_json::Value;

use crate::build_time::builder::{ARTIFACT_MESSAGE, MESSAGE_FORMAT};
use crate::crate_graph::test_modules::SOURCE_FOLDER;
use crate::crate_graph::test_options::TestOptionList;
use crate::error::{Error, Result};
use crate::process;
use crate::workspace::{Member, Workspace};

/// What separates, in the format given to `cargo tree`, a package from its features, and the
/// features from the ` (*)` Cargo writes after a package already shown.
const TREE_COLUMN: char = '\t';

/// The format of a line of `cargo tree`: the package, then its features joined by commas.
const TREE_FORMAT: &str = "{p}\t{f}\t";

/// What separates the features of a package in a line of `cargo tree`.
const FEATURE_SEPARATOR: char = ',';

/// The extension of the file of dependencies Cargo writes beside a program.
const DEPENDENCY_FILE_EXTENSION: &str = "d";

/// What separates, in the file of dependencies, the program from the files it was built from:
/// a colon then a space, which a path of Windows (`C:\…`) never writes.
const RULE_SEPARATOR: &str = ": ";

/// What escapes a space within a path, in the file of dependencies.
const ESCAPED_SPACE: &str = "\\ ";

/// One option of the tests found in the graph of a shipped program.
#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord)]
pub struct OptionFound {
    /// The program.
    pub program: String,
    /// The crate whose option is on.
    pub package: String,
    /// The option.
    pub feature: String,
}

/// One file of a module of aids compiled into a shipped program.
#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord)]
pub struct FileFound {
    /// The program.
    pub program: String,
    /// The file, relative to the root of the workspace.
    pub file: String,
    /// The module of aids it belongs to.
    pub module: String,
}

/// One executable of a shipped program its build by default does not make: it asks features.
#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord)]
pub struct SkippedTarget {
    /// The program.
    pub program: String,
    /// The executable.
    pub target: String,
    /// The features it asks.
    pub required_features: Vec<String>,
}

/// What the check found.
#[derive(Debug, Default)]
pub struct ShippedReport {
    /// The shipped programs read, by crate.
    pub programs: Vec<String>,
    /// The executables their builds by default do not make, not read.
    pub skipped: Vec<SkippedTarget>,
    /// The options of the tests on in their graphs.
    pub options: Vec<OptionFound>,
    /// The files of modules of aids compiled into them.
    pub files: Vec<FileFound>,
}

impl ShippedReport {
    /// Whether no shipped program holds anything of the tests.
    pub fn passed(&self) -> bool {
        self.options.is_empty() && self.files.is_empty()
    }
}

/// The folder of the sources of a member, relative to the root of the workspace.
#[derive(Debug)]
struct Sources {
    package: String,
    folder: PathBuf,
}

/// An executable a build made: its package's manifest, its name, its path.
#[derive(Debug, PartialEq, Eq)]
struct Built {
    manifest: PathBuf,
    target: String,
    executable: PathBuf,
}

/// Checks the shipped programs of the workspace at `root`: for each, its graph, then its own
/// build in the release profile.
pub fn check(root: &Path) -> Result<ShippedReport> {
    let list = TestOptionList::read(root)?;
    let workspace = Workspace::load(root)?;
    // The folders of the sources of the members, relative to the root, each with its member: a
    // file of aids is told under one of them, never by a folder above the root.
    let sources: Vec<Sources> = workspace
        .members()
        .iter()
        .filter_map(|member| {
            let folder = member
                .directory()
                .join(SOURCE_FOLDER)
                .strip_prefix(&workspace.root)
                .ok()?
                .to_path_buf();
            Some(Sources {
                package: member.name.clone(),
                folder,
            })
        })
        .collect();
    let programs: Vec<&Member> = workspace
        .members()
        .iter()
        .filter(|member| !list.is_tool(&member.name) && member.programs().next().is_some())
        .collect();
    let mut report = ShippedReport::default();
    for program in &programs {
        let name = program.name.as_str();
        let graph = process::capture(process::cargo().current_dir(root).args([
            "tree",
            "--locked",
            "--package",
            name,
            "--edges",
            "normal,build",
            "--target",
            "all",
            "--prefix",
            "none",
            "--format",
            TREE_FORMAT,
        ]))?;
        report
            .options
            .extend(options_in_graph(name, &graph, &list)?);
        let built = build_program(root, name)?;
        for target in program.programs() {
            let executable = built
                .iter()
                .find(|built| built.manifest == program.manifest && built.target == target.name);
            match executable {
                Some(built) => {
                    let dependencies = built.executable.with_extension(DEPENDENCY_FILE_EXTENSION);
                    let text = fs::read_to_string(&dependencies)
                        .map_err(Error::io("read", &dependencies))?;
                    report.files.extend(files_of_aids(
                        name,
                        &text,
                        &dependencies,
                        &workspace.root,
                        &sources,
                        &list,
                    )?);
                }
                None if !target.required_features.is_empty() => {
                    report.skipped.push(SkippedTarget {
                        program: name.to_owned(),
                        target: target.name.clone(),
                        required_features: target.required_features.clone(),
                    });
                }
                None => {
                    return Err(Error::Failed {
                        message: format!(
                            "the release build of `{name}` gave no executable `{}`: nothing \
                             could be read of it",
                            target.name
                        ),
                    });
                }
            }
        }
    }
    report.programs = programs
        .into_iter()
        .map(|program| program.name.clone())
        .collect();
    // The options of a program are each found once (`options_in_graph`); a file, once for each
    // executable of its program.
    report.options.sort();
    report.files.sort();
    report.files.dedup();
    report.skipped.sort();
    Ok(report)
}

/// The options of the tests on in the graph `graph` of `program`, as `cargo tree` writes it with
/// [`TREE_FORMAT`], but those an exception of `list` admits: one whose crate that asks is in the
/// graph too. A graph that does not hold `program` is an error: it was not read.
fn options_in_graph(program: &str, graph: &str, list: &TestOptionList) -> Result<Vec<OptionFound>> {
    let lines: Vec<(&str, &str)> = graph
        .lines()
        .filter_map(|line| {
            let mut columns = line.split(TREE_COLUMN);
            let name = columns.next()?.split_whitespace().next()?;
            Some((name, columns.next()?))
        })
        .collect();
    let in_graph: BTreeSet<&str> = lines.iter().map(|(name, _)| *name).collect();
    if !in_graph.contains(program) {
        return Err(Error::Failed {
            message: format!(
                "the graph `cargo tree` gave for `{program}` does not hold it: nothing could be \
                 read of it"
            ),
        });
    }
    let mut found = BTreeSet::new();
    for (package, features) in &lines {
        for feature in features.split(FEATURE_SEPARATOR) {
            if list.is_test_option(package, feature)
                && !list.admits(package, feature, |asker| in_graph.contains(asker))
            {
                found.insert(OptionFound {
                    program: program.to_owned(),
                    package: (*package).to_owned(),
                    feature: feature.to_owned(),
                });
            }
        }
    }
    Ok(found.into_iter().collect())
}

/// Builds `program` alone in the release profile, as it is shipped, in the build directory of
/// the step `release`, so that what is already built is taken again: each executable it made.
fn build_program(root: &Path, program: &str) -> Result<Vec<Built>> {
    let mut command = process::cargo();
    command.current_dir(root).args([
        "build",
        "--release",
        "--locked",
        "--package",
        program,
        MESSAGE_FORMAT,
    ]);
    let (built, status) = process::run_reading(&mut command, read_built)?;
    if !status.success() {
        return Err(Error::Failed {
            message: format!(
                "`{}` failed, as Cargo says above",
                process::describe(&command)
            ),
        });
    }
    Ok(built)
}

/// Reads the messages of Cargo, one JSON object a line: each executable built.
fn read_built(lines: impl BufRead) -> Result<Vec<Built>> {
    let mut built = Vec::new();
    for line in lines.lines() {
        let line = line.map_err(Error::io("read", "the messages of Cargo"))?;
        // A line that is not a message (none is expected) has nothing to say.
        let Ok(message) = serde_json::from_str::<Value>(&line) else {
            continue;
        };
        if message.get("reason").and_then(Value::as_str) != Some(ARTIFACT_MESSAGE) {
            continue;
        }
        let manifest = message.get("manifest_path").and_then(Value::as_str);
        let target = message
            .get("target")
            .and_then(|target| target.get("name"))
            .and_then(Value::as_str);
        let executable = message.get("executable").and_then(Value::as_str);
        if let (Some(manifest), Some(target), Some(executable)) = (manifest, target, executable) {
            built.push(Built {
                manifest: PathBuf::from(manifest),
                target: target.to_owned(),
                executable: PathBuf::from(executable),
            });
        }
    }
    Ok(built)
}

/// The files of modules of aids of `list` that the file of dependencies `text`, read at `path`,
/// of `program` names: each under the folder of the sources of a member, `sources`, relative to
/// `root`, a module of that member. A file elsewhere tells nothing: a folder above the root, or outside the sources of a
/// member, is never read as a module. A text with no rule, or a rule with no source, is an error:
/// it was not read.
fn files_of_aids(
    program: &str,
    text: &str,
    path: &Path,
    root: &Path,
    sources: &[Sources],
    list: &TestOptionList,
) -> Result<Vec<FileFound>> {
    let unread = || Error::Failed {
        message: format!(
            "`{}` names no file `{program}` was built from: nothing could be read of it",
            path.display()
        ),
    };
    let (_, rule) = text
        .lines()
        .next()
        .and_then(|rule| rule.split_once(RULE_SEPARATOR))
        .ok_or_else(unread)?;
    // A space escaped stays within its path: each is replaced by a byte no path holds, the paths
    // split on the spaces left, and the byte turned back into a space.
    let held = rule.replace(ESCAPED_SPACE, "\0");
    let files: Vec<PathBuf> = held
        .split(' ')
        .filter(|source| !source.is_empty())
        .map(|source| PathBuf::from(source.replace('\0', " ")))
        .collect();
    if files.is_empty() {
        return Err(unread());
    }
    Ok(files
        .iter()
        .filter_map(|file| {
            let relative = file.strip_prefix(root).ok()?;
            let module = sources.iter().find_map(|sources| {
                let inside = relative.strip_prefix(&sources.folder).ok()?;
                list.module_of(&sources.package, inside)
            })?;
            Some(FileFound {
                program: program.to_owned(),
                file: relative.display().to_string(),
                module: module.to_owned(),
            })
        })
        .collect())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn list() -> TestOptionList {
        let text = "option\t*/test-support\ta\noption\towner/probe\tb\n\
                    module\t*/test_support\tc\nallowed\tpattern>owner/probe\td\n";
        match TestOptionList::parse(text, Path::new("tools/list.tsv")) {
            Ok(list) => list,
            Err(error) => panic!("{error}"),
        }
    }

    #[test]
    fn an_option_of_the_tests_in_a_graph_is_found() -> Result<()> {
        let graph = "editor v0.0.0 (/w/editor)\t\t\n\
                     owner v0.0.0 (/w/owner)\tplain,test-support\t\n\
                     owner v0.0.0 (/w/owner)\tplain,test-support\t (*)\n\
                     serde v1.0.0\tdefault,std\t\n";
        let found = options_in_graph("editor", graph, &list())?;
        assert_eq!(
            found,
            [OptionFound {
                program: "editor".to_owned(),
                package: "owner".to_owned(),
                feature: "test-support".to_owned(),
            }]
        );
        let clean = "editor v0.0.0\t\t\nowner v0.0.0 (/w/owner)\tplain\t\n";
        assert_eq!(options_in_graph("editor", clean, &list())?, []);
        // `test-support` is an option of the tests even when the list forgets it: the list
        // without it is refused (`test_options`).
        Ok(())
    }

    #[test]
    fn a_graph_without_its_program_is_an_error() {
        for graph in ["", "owner v0.0.0 (/w/owner)\tplain\t\n"] {
            assert!(
                matches!(
                    options_in_graph("editor", graph, &list()),
                    Err(Error::Failed { .. })
                ),
                "{graph:?}"
            );
        }
    }

    #[test]
    fn an_exception_holds_only_with_its_asker_in_the_graph() -> Result<()> {
        let with = "game v0.0.0\t\t\npattern v0.0.0\t\t\nowner v0.0.0\tprobe\t\n";
        assert_eq!(options_in_graph("game", with, &list())?, []);
        let without = "game v0.0.0\t\t\nowner v0.0.0\tprobe\t\n";
        assert_eq!(options_in_graph("game", without, &list())?.len(), 1);
        Ok(())
    }

    fn sources() -> Vec<Sources> {
        [("a", "crates/a/src"), ("spaced", "my folder/src")]
            .into_iter()
            .map(|(package, folder)| Sources {
                package: package.to_owned(),
                folder: PathBuf::from(folder),
            })
            .collect()
    }

    fn files(text: &str, root: &str) -> Result<Vec<FileFound>> {
        files_of_aids(
            "editor",
            text,
            Path::new("editor.d"),
            Path::new(root),
            &sources(),
            &list(),
        )
    }

    #[test]
    fn a_file_of_aids_in_a_build_is_found() -> Result<()> {
        let text = "/w/target/release/editor: /w/crates/a/src/lib.rs \
                    /w/crates/a/src/test_support.rs /w/my\\ folder/src/test_support/aids.rs\n\n\
                    /w/crates/a/src/lib.rs:\n";
        let found = files(text, "/w")?;
        let named: Vec<&str> = found.iter().map(|found| found.file.as_str()).collect();
        assert_eq!(
            named,
            [
                "crates/a/src/test_support.rs",
                "my folder/src/test_support/aids.rs"
            ]
        );
        assert!(found.iter().all(|found| found.module == "test_support"));
        assert_eq!(
            files("/w/target/release/editor: /w/crates/a/src/lib.rs\n", "/w")?,
            []
        );
        // A path of Windows: its drive is no separator.
        let windows = "C:\\w\\target\\release\\editor.exe: C:\\w\\crates\\a\\src\\lib.rs\n";
        assert_eq!(files(windows, "C:\\w")?, []);
        Ok(())
    }

    /// A folder above the root, or outside the sources of a member, that bears the name of a
    /// module of aids tells nothing.
    #[test]
    fn a_folder_outside_the_sources_tells_nothing() -> Result<()> {
        let root = "/x/test_support/w";
        let text = "/x/test_support/w/target/release/editor: \
                    /x/test_support/w/crates/a/src/lib.rs \
                    /x/test_support/w/crates/a/build/test_support.rs \
                    /other/test_support.rs\n";
        assert_eq!(files(text, root)?, []);
        let aid = "/x/test_support/w/target/release/editor: \
                   /x/test_support/w/crates/a/src/test_support.rs\n";
        assert_eq!(files(aid, root)?.len(), 1);
        Ok(())
    }

    #[test]
    fn a_file_of_dependencies_unread_is_an_error() {
        for text in ["", "\n", "no rule here\n", "/w/target/release/editor: \n"] {
            assert!(
                matches!(files(text, "/w"), Err(Error::Failed { .. })),
                "{text:?}"
            );
        }
    }
}
