//! `dev.shipped_build.check`: no test and no aid of the tests in a shipped program, the test
//! pattern excepted (docs/design/workspace.md, amendment 46). Two proofs, for each program of the
//! workspace that is not of the tooling (`tool` in `tools/hors-livre.tsv`):
//!
//! - the graph Cargo resolves for its build, normal and build dependencies only, every target,
//!   holds no option of the tests the list names, but for its exceptions: what the build turns on,
//!   after the unification of the features, not what one manifest writes;
//! - its build in the release profile compiles no file of a module of aids the list names: the
//!   files the compiler read, as the file of dependencies Cargo writes beside the program lists
//!   them. An aid inlined or renamed still sits in a file listed. The symbols are not read: the
//!   release profile strips them (`strip = "symbols"`, DEC-067), and a second build that kept them
//!   would cost a whole optimised build more and prove less.

use std::collections::BTreeSet;
use std::fs;
use std::io::BufRead;
use std::path::{Path, PathBuf};

use serde_json::Value;

use crate::build_time::builder::{ARTIFACT_MESSAGE, MESSAGE_FORMAT};
use crate::crate_graph::test_options::{Allowance, TestOptionList};
use crate::error::{Error, Result};
use crate::process;
use crate::workspace::Workspace;

/// The kind Cargo gives a target that builds a program.
const PROGRAM_KIND: &str = "bin";

/// What separates, in the format given to `cargo tree`, a package from its features, and what
/// ends the features: Cargo writes ` (*)` after a package already shown.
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
    /// The file, relative to the root of the workspace when it lies under it.
    pub file: String,
    /// The module of aids it belongs to.
    pub module: String,
}

/// What the check found.
#[derive(Debug, Default)]
pub struct ShippedReport {
    /// The shipped programs read, by crate.
    pub programs: Vec<String>,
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

/// Checks the shipped programs of the workspace at `root`: their graphs, then their build in the
/// release profile.
pub fn check(root: &Path) -> Result<ShippedReport> {
    let list = TestOptionList::read(root)?;
    let workspace = Workspace::load(root)?;
    let programs: Vec<(String, PathBuf)> = workspace
        .members()
        .iter()
        .filter(|member| {
            !list.is_tool(&member.name)
                && member
                    .targets
                    .iter()
                    .any(|target| target.kinds.iter().any(|kind| kind == PROGRAM_KIND))
        })
        .map(|member| (member.name.clone(), member.manifest.clone()))
        .collect();
    let mut report = ShippedReport::default();
    for (program, _) in &programs {
        let graph = process::capture(process::cargo().current_dir(root).args([
            "tree",
            "--locked",
            "--package",
            program,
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
            .extend(options_in_graph(program, &graph, &list));
    }
    let built = build_programs(root)?;
    for (program, manifest_path) in &programs {
        let executables: Vec<&PathBuf> = built
            .iter()
            .filter(|(path, _)| path == manifest_path)
            .map(|(_, executable)| executable)
            .collect();
        if executables.is_empty() {
            return Err(Error::Failed {
                message: format!(
                    "the release build gave no program of `{program}`: nothing could be read of it"
                ),
            });
        }
        for executable in executables {
            let dependencies = executable.with_extension(DEPENDENCY_FILE_EXTENSION);
            let text =
                fs::read_to_string(&dependencies).map_err(Error::io("read", &dependencies))?;
            report
                .files
                .extend(files_of_aids(program, &text, root, &list));
        }
    }
    report.programs = programs.into_iter().map(|(program, _)| program).collect();
    report.options.sort();
    report.options.dedup();
    report.files.sort();
    report.files.dedup();
    Ok(report)
}

/// The options of the tests on in the graph `graph` of `program`, as `cargo tree` writes it with
/// [`TREE_FORMAT`], but those an exception of `list` admits: one whose crate that asks is in the
/// graph too.
pub fn options_in_graph(program: &str, graph: &str, list: &TestOptionList) -> Vec<OptionFound> {
    let lines: Vec<(&str, Vec<&str>)> = graph
        .lines()
        .filter_map(|line| {
            let (package, rest) = line.split_once(TREE_COLUMN)?;
            let features = rest.split(TREE_COLUMN).next().unwrap_or_default();
            let name = package.split_whitespace().next()?;
            let features = features
                .split(FEATURE_SEPARATOR)
                .filter(|feature| !feature.is_empty())
                .collect();
            Some((name, features))
        })
        .collect();
    let in_graph: BTreeSet<&str> = lines.iter().map(|(name, _)| *name).collect();
    let admitted = |package: &str, feature: &str| {
        list.allowed.iter().any(
            |Allowance {
                 asker,
                 package: owner,
                 feature: option,
             }| {
                owner == package && option == feature && in_graph.contains(asker.as_str())
            },
        )
    };
    let mut found = BTreeSet::new();
    for (package, features) in &lines {
        for feature in features {
            if list.is_test_option(package, feature) && !admitted(package, feature) {
                found.insert(OptionFound {
                    program: program.to_owned(),
                    package: (*package).to_owned(),
                    feature: (*feature).to_owned(),
                });
            }
        }
    }
    found.into_iter().collect()
}

/// Builds the workspace in the release profile, as the step `release` does, so that a build
/// already made is taken again: the manifest of each program built, with its path.
fn build_programs(root: &Path) -> Result<Vec<(PathBuf, PathBuf)>> {
    let mut command = process::cargo();
    command.current_dir(root).args([
        "build",
        "--workspace",
        "--release",
        "--locked",
        MESSAGE_FORMAT,
    ]);
    let (programs, status) = process::run_reading(&mut command, read_programs)?;
    if !status.success() {
        return Err(Error::Failed {
            message: format!(
                "`{}` failed, as Cargo says above",
                process::describe(&command)
            ),
        });
    }
    Ok(programs)
}

/// Reads the messages of Cargo, one JSON object a line: the manifest and the path of each program
/// built.
fn read_programs(lines: impl BufRead) -> Result<Vec<(PathBuf, PathBuf)>> {
    let mut programs = Vec::new();
    for line in lines.lines() {
        let line = line.map_err(Error::io("read", "the messages of Cargo"))?;
        // A line that is not a message (none is expected) has nothing to say.
        let Ok(message) = serde_json::from_str::<Value>(&line) else {
            continue;
        };
        if message.get("reason").and_then(Value::as_str) != Some(ARTIFACT_MESSAGE) {
            continue;
        }
        let manifest_path = message.get("manifest_path").and_then(Value::as_str);
        let executable = message.get("executable").and_then(Value::as_str);
        if let (Some(manifest_path), Some(executable)) = (manifest_path, executable) {
            programs.push((PathBuf::from(manifest_path), PathBuf::from(executable)));
        }
    }
    Ok(programs)
}

/// The files of modules of aids of `list` that the file of dependencies `text` of `program`
/// names, each relative to `root` when it lies under it.
pub fn files_of_aids(
    program: &str,
    text: &str,
    root: &Path,
    list: &TestOptionList,
) -> Vec<FileFound> {
    let Some((_, sources)) = text
        .lines()
        .next()
        .and_then(|rule| rule.split_once(RULE_SEPARATOR))
    else {
        return Vec::new();
    };
    // A space escaped stays within its path: each is replaced by a byte no path holds, the paths
    // split on the spaces left, and the byte turned back into a space.
    let held = sources.replace(ESCAPED_SPACE, "\0");
    held.split(' ')
        .filter(|source| !source.is_empty())
        .filter_map(|source| {
            let path = PathBuf::from(source.replace('\0', " "));
            let module = list.module_of(&path)?.to_owned();
            let file = path
                .strip_prefix(root)
                .unwrap_or(&path)
                .display()
                .to_string();
            Some(FileFound {
                program: program.to_owned(),
                file,
                module,
            })
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn list() -> TestOptionList {
        let text = "option\t*/test-support\ta\noption\towner/probe\tb\n\
                    module\ttest_support\tc\nallowed\tpattern>owner/probe\td\n";
        match TestOptionList::parse(text, Path::new("tools/list.tsv")) {
            Ok(list) => list,
            Err(error) => panic!("{error}"),
        }
    }

    #[test]
    fn an_option_of_the_tests_in_a_graph_is_found() {
        let graph = "editor v0.0.0 (/w/editor)\t\t\n\
                     owner v0.0.0 (/w/owner)\tplain,test-support\t\n\
                     owner v0.0.0 (/w/owner)\tplain,test-support\t (*)\n\
                     serde v1.0.0\tdefault,std\t\n";
        let found = options_in_graph("editor", graph, &list());
        assert_eq!(
            found,
            [OptionFound {
                program: "editor".to_owned(),
                package: "owner".to_owned(),
                feature: "test-support".to_owned(),
            }]
        );
        assert_eq!(
            options_in_graph("editor", "owner v0.0.0 (/w/owner)\tplain\t\n", &list()),
            []
        );
    }

    #[test]
    fn an_exception_holds_only_with_its_asker_in_the_graph() {
        let with = "game v0.0.0\t\t\npattern v0.0.0\t\t\nowner v0.0.0\tprobe\t\n";
        assert_eq!(options_in_graph("game", with, &list()), []);
        let without = "game v0.0.0\t\t\nowner v0.0.0\tprobe\t\n";
        assert_eq!(options_in_graph("game", without, &list()).len(), 1);
    }

    #[test]
    fn a_file_of_aids_in_a_build_is_found() {
        let root = Path::new("/w");
        let text = "/w/target/release/editor: /w/crates/a/src/lib.rs \
                    /w/crates/a/src/test_support.rs /w/my\\ folder/test_support/aids.rs\n\n\
                    /w/crates/a/src/lib.rs:\n";
        let found = files_of_aids("editor", text, root, &list());
        let files: Vec<&str> = found.iter().map(|found| found.file.as_str()).collect();
        assert_eq!(
            files,
            [
                "crates/a/src/test_support.rs",
                "my folder/test_support/aids.rs"
            ]
        );
        assert!(found.iter().all(|found| found.module == "test_support"));
        let clean = "/w/target/release/editor: /w/crates/a/src/lib.rs\n";
        assert_eq!(files_of_aids("editor", clean, root, &list()), []);
        // A path of Windows: its drive is no separator.
        let windows = "C:\\w\\target\\release\\editor.exe: C:\\w\\crates\\a\\src\\lib.rs\n";
        assert_eq!(files_of_aids("editor", windows, root, &list()), []);
    }
}
