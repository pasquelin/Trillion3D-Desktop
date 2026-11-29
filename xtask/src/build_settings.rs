//! `dev.build_settings.check`: the tests of each crate that reads a numeric build setting,
//! played again with every one of its build settings at the least value it admits, then at the
//! most (docs/design/workspace.md, §15; docs/design/reglages.md §3.13). A build setting is
//! otherwise compiled at its default only, and the effect of another value seen by hand.
//!
//! The tool never knows the bounds: they are expressions of each crate. It gives the variable
//! of each setting one of the two words [`t3dd_base::BUILD_VALUE_LEAST`] and
//! [`t3dd_base::BUILD_VALUE_MOST`], which the reader of `t3dd_base` resolves to the bound at
//! compile time. Unless the range of a setting is one value, one of the two differs from its
//! default.
//!
//! The crates and their variables are read from the declarations, never written here: each
//! call of `build_setting!` that the check of the hard-coded values lists, its crate the member
//! of the workspace whose folder holds its file. A crate is tested with the features permitted
//! on this system on, as the step `test-all-features` tests it, in a build directory of its own,
//! so that the build of the workspace is not compiled again after the check.

use std::collections::BTreeMap;
use std::io::{BufRead, BufReader, Write};
use std::path::Path;
use std::process::{Command, Stdio};

use crate::crate_graph::manifest::Package;
use crate::error::{Error, Result};
use crate::features::features_argument;
use crate::hardcoded::ListedBuildSetting;
use crate::process;

/// The two bounds every build setting of a crate is set to in turn, as the words its variable
/// takes.
pub const BOUNDS: &[&str] = &[t3dd_base::BUILD_VALUE_LEAST, t3dd_base::BUILD_VALUE_MOST];

/// Where the builds of the check go, under the root of the repository.
pub const BUILD_SETTINGS_TARGET: &str = "target/build-settings";

/// What starts the line the test harness writes for a test.
const TEST_LINE_OPENING: &str = "test ";

/// What ends the line the test harness writes for a test that failed.
const FAILED_TEST_END: &str = " ... FAILED";

/// A crate that reads numeric build settings, and the variables of the build that give them.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Reader {
    /// The package.
    pub package: String,
    /// The variables of its build settings, sorted, each once.
    pub variables: Vec<String>,
}

/// What the tests of a crate gave with its build settings at one bound.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct BoundRun {
    /// The bound, as the word its variables were given.
    pub bound: &'static str,
    /// Whether its tests built and passed.
    pub passed: bool,
    /// The tests that failed, as the test harness names them.
    pub failed_tests: Vec<String>,
}

/// What the tests of a crate gave at each bound.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct CrateRuns {
    /// The crate and its variables.
    pub reader: Reader,
    /// One run per bound, in the order of [`BOUNDS`].
    pub runs: Vec<BoundRun>,
}

impl CrateRuns {
    /// Whether every run passed.
    pub fn passed(&self) -> bool {
        self.runs.iter().all(|run| run.passed)
    }
}

/// The crates of `members`, in the repository at `root`, that declare the build settings
/// `listed`, by name, each with its variables. A setting whose file lies in no member is
/// refused: it would never be checked.
pub fn readers(
    root: &Path,
    members: &[Package],
    listed: &[ListedBuildSetting],
) -> Result<Vec<Reader>> {
    let mut variables: BTreeMap<&str, Vec<String>> = BTreeMap::new();
    for declared in listed {
        let file = root.join(&declared.file);
        let package = members
            .iter()
            .filter_map(|member| {
                let folder = member.manifest.parent()?;
                file.starts_with(folder)
                    .then_some((folder.components().count(), member.name.as_str()))
            })
            .max()
            .map(|(_, name)| name)
            .ok_or_else(|| Error::Failed {
                message: format!(
                    "the build setting `{}` is declared in `{}`, outside every member of the \
                     workspace: no test of a crate would read it",
                    declared.setting.key, declared.file
                ),
            })?;
        variables
            .entry(package)
            .or_default()
            .push(declared.setting.variable.clone());
    }
    Ok(variables
        .into_iter()
        .map(|(package, mut variables)| {
            variables.sort();
            variables.dedup();
            Reader {
                package: package.to_owned(),
                variables,
            }
        })
        .collect())
}

/// The command that runs the tests of `reader`, in the repository at `root`, with the
/// `features` given and each of its variables set to `bound`: every test, past a failure,
/// against the lock file, in [`BUILD_SETTINGS_TARGET`].
pub fn test_command(root: &Path, reader: &Reader, bound: &str, features: &[String]) -> Command {
    let mut command = process::cargo();
    command
        .current_dir(root)
        .args(["test", "--locked", "--no-fail-fast", "--package"])
        .arg(&reader.package)
        .arg("--target-dir")
        .arg(root.join(BUILD_SETTINGS_TARGET));
    let argument = features_argument(features);
    if !argument.is_empty() {
        command.arg(argument);
    }
    for variable in &reader.variables {
        command.env(variable, bound);
    }
    command
}

/// Runs the tests of each of `readers`, in the repository at `root`, at each bound of
/// [`BOUNDS`] in turn, with the features `features_of` gives its package. What Cargo and the
/// tests say goes to `progress` as it comes, each run announced before it starts and said once
/// it ends.
pub fn check(
    root: &Path,
    readers: &[Reader],
    features_of: &dyn Fn(&str) -> Vec<String>,
    progress: &mut dyn Write,
) -> Result<Vec<CrateRuns>> {
    let mut checked = Vec::with_capacity(readers.len());
    for reader in readers {
        let features = features_of(&reader.package);
        let mut runs = Vec::with_capacity(BOUNDS.len());
        for &bound in BOUNDS {
            say(
                progress,
                &format!(
                    "-- {} with {} at `{bound}`",
                    reader.package,
                    reader.variables.join(", ")
                ),
            )?;
            let run = run_tests(
                &mut test_command(root, reader, bound, &features),
                bound,
                progress,
            )?;
            say(progress, &format!("{}", Said(&reader.package, &run)))?;
            runs.push(run);
        }
        checked.push(CrateRuns {
            reader: reader.clone(),
            runs,
        });
    }
    Ok(checked)
}

/// The failure of the check: each crate whose tests failed at a bound, with the tests that
/// failed; nothing when every run passed.
pub fn outcome(checked: &[CrateRuns]) -> Result<()> {
    let failed: Vec<String> = checked
        .iter()
        .flat_map(|crate_runs| {
            crate_runs
                .runs
                .iter()
                .filter(|run| !run.passed)
                .map(|run| Said(&crate_runs.reader.package, run).to_string())
        })
        .collect();
    if failed.is_empty() {
        return Ok(());
    }
    Err(Error::Failed {
        message: format!(
            "the tests of a crate failed with its build settings at a bound: {}",
            failed.join("; ")
        ),
    })
}

/// A run said in words: the crate, the bound, and what failed.
struct Said<'a>(&'a str, &'a BoundRun);

impl std::fmt::Display for Said<'_> {
    fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        let Self(package, run) = self;
        write!(formatter, "{package} at `{}`: ", run.bound)?;
        if run.passed {
            formatter.write_str("passed")
        } else if run.failed_tests.is_empty() {
            formatter.write_str("FAILED, no test failed: the build failed, as Cargo says above")
        } else {
            write!(formatter, "FAILED: {}", run.failed_tests.join(", "))
        }
    }
}

/// Runs `command` to its end, what it writes on its standard output passed on to `echo` line by
/// line as it comes, and read for the tests that failed; its error stream is the tool's. When
/// the output cannot be read, Cargo is stopped and waited for before the error: it never runs on
/// behind the tool, holding the lock of its build directory.
fn run_tests(command: &mut Command, bound: &'static str, echo: &mut dyn Write) -> Result<BoundRun> {
    let mut child = command
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .spawn()
        .map_err(process::spawn_error(command))?;
    let mut failed_tests = Vec::new();
    if let Some(stdout) = child.stdout.take()
        && let Err(error) = read_tests(BufReader::new(stdout), &mut failed_tests, echo)
    {
        // Stopped or already ended, Cargo is waited for; the error read is the one said.
        let _stopped = child.kill().is_ok();
        let _waited = child.wait().is_ok();
        return Err(error);
    }
    let status = child.wait().map_err(Error::io("wait for", "cargo test"))?;
    Ok(BoundRun {
        bound,
        passed: status.success(),
        failed_tests,
    })
}

/// Reads the lines of `output`, each passed on to `echo`, and adds to `failed` each test the
/// harness says failed, by its name.
fn read_tests(output: impl BufRead, failed: &mut Vec<String>, echo: &mut dyn Write) -> Result<()> {
    for line in output.split(b'\n') {
        let line = line.map_err(Error::io("read", "the output of cargo test"))?;
        let line = String::from_utf8_lossy(&line);
        say(echo, &line)?;
        if let Some(name) = failed_test(&line) {
            failed.push(name.to_owned());
        }
    }
    Ok(())
}

/// The name of the test a line of the harness says failed: `test <name> ... FAILED`.
fn failed_test(line: &str) -> Option<&str> {
    line.trim_end()
        .strip_prefix(TEST_LINE_OPENING)?
        .strip_suffix(FAILED_TEST_END)
}

/// Writes one line on `progress`.
fn say(progress: &mut dyn Write, line: &str) -> Result<()> {
    writeln!(progress, "{line}").map_err(Error::io("write", "the progress stream"))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::hardcoded::BuildSettingRead;

    /// A member named `name` whose manifest lies in `folder`, under `root`.
    fn member(root: &Path, folder: &str, name: &str) -> Package {
        Package {
            name: name.to_owned(),
            manifest: root.join(folder).join("Cargo.toml"),
            kind: None,
            public_deps: Vec::new(),
            build_script: None,
            web_target: false,
            module: None,
            platform_features: Vec::new(),
            dependencies: Vec::new(),
            features: Vec::new(),
            has_build_script: false,
            malformed: Vec::new(),
        }
    }

    /// The build setting `key` of the variable `variable`, declared in `file`.
    fn declared(file: &str, key: &str, variable: &str) -> ListedBuildSetting {
        ListedBuildSetting {
            file: file.to_owned(),
            setting: BuildSettingRead {
                key: key.to_owned(),
                variable: variable.to_owned(),
                line: 1,
            },
        }
    }

    /// Each crate is the member whose folder holds the file, the deepest one when a member
    /// lies inside another; its variables sorted, each once, the crates by name.
    #[test]
    fn the_crates_and_their_variables_are_read_from_the_declarations() -> Result<()> {
        let root = Path::new("/repository");
        let members = [
            member(root, "crates/t3dd_scene", "t3dd_scene"),
            member(root, "crates/t3dd_reflect", "t3dd_reflect"),
            member(root, "crates/t3dd_reflect/inner", "inner"),
            member(root, "crates/t3dd_none", "t3dd_none"),
        ];
        let listed = [
            declared("crates/t3dd_scene/src/a.rs", "scene.a.b", "T3DD_SCENE_A_B"),
            declared(
                "crates/t3dd_reflect/src/p.rs",
                "reflect.p.z",
                "T3DD_REFLECT_P_Z",
            ),
            declared(
                "crates/t3dd_reflect/src/q.rs",
                "reflect.p.a",
                "T3DD_REFLECT_P_A",
            ),
            declared(
                "crates/t3dd_reflect/src/q.rs",
                "reflect.p.a",
                "T3DD_REFLECT_P_A",
            ),
            declared(
                "crates/t3dd_reflect/inner/src/lib.rs",
                "inner.a.b",
                "T3DD_INNER_A_B",
            ),
        ];
        let found = readers(root, &members, &listed)?;
        let reader = |package: &str, variables: &[&str]| Reader {
            package: package.to_owned(),
            variables: variables
                .iter()
                .map(|&variable| variable.to_owned())
                .collect(),
        };
        assert_eq!(
            found,
            [
                reader("inner", &["T3DD_INNER_A_B"]),
                reader("t3dd_reflect", &["T3DD_REFLECT_P_A", "T3DD_REFLECT_P_Z"]),
                reader("t3dd_scene", &["T3DD_SCENE_A_B"]),
            ]
        );
        assert!(readers(root, &members, &[])?.is_empty());
        Ok(())
    }

    /// A declaration in no member is refused, its key and its file named.
    #[test]
    fn a_setting_outside_every_member_is_refused() {
        let root = Path::new("/repository");
        let members = [member(root, "crates/t3dd_scene", "t3dd_scene")];
        let listed = [declared(
            "tools/loose/src/a.rs",
            "loose.a.b",
            "T3DD_LOOSE_A_B",
        )];
        let refused = readers(root, &members, &listed).map_err(|error| error.to_string());
        assert!(
            refused
                .as_ref()
                .is_err_and(|message| message.contains("`loose.a.b`")
                    && message.contains("`tools/loose/src/a.rs`")),
            "{refused:?}"
        );
    }

    /// The command tests the package alone, past a failure, in its own build directory, with
    /// the features of the package, every variable of the package set to the bound.
    #[test]
    fn the_tests_run_with_every_variable_at_the_bound() {
        let root = Path::new("/repository");
        let reader = Reader {
            package: "t3dd_reflect".to_owned(),
            variables: vec!["T3DD_A_B".to_owned(), "T3DD_C_D".to_owned()],
        };
        let command = test_command(
            root,
            &reader,
            t3dd_base::BUILD_VALUE_MOST,
            &["t3dd_reflect/fast".to_owned()],
        );
        let arguments: Vec<String> = command
            .get_args()
            .map(|argument| argument.to_string_lossy().into_owned())
            .collect();
        assert_eq!(
            arguments,
            [
                "test",
                "--locked",
                "--no-fail-fast",
                "--package",
                "t3dd_reflect",
                "--target-dir",
                "/repository/target/build-settings",
                "--features=t3dd_reflect/fast",
            ]
        );
        let variables: Vec<(String, Option<String>)> = command
            .get_envs()
            .map(|(name, value)| {
                (
                    name.to_string_lossy().into_owned(),
                    value.map(|value| value.to_string_lossy().into_owned()),
                )
            })
            .collect();
        assert_eq!(
            variables,
            [
                ("T3DD_A_B".to_owned(), Some("most".to_owned())),
                ("T3DD_C_D".to_owned(), Some("most".to_owned())),
            ]
        );
        assert_eq!(BOUNDS, ["least", "most"]);
        let bare = test_command(root, &reader, t3dd_base::BUILD_VALUE_LEAST, &[]);
        assert!(
            bare.get_args()
                .all(|argument| !argument.to_string_lossy().starts_with("--features"))
        );
    }

    /// The tests the harness says failed are read, by their names, the unit tests and the
    /// examples of the documentation alike; every line is passed on.
    #[test]
    fn reads_the_tests_that_failed() -> Result<()> {
        let output = "\nrunning 3 tests\ntest a::passes ... ok\ntest a::fails ... FAILED\n\
                      test b::ignored ... ignored\n\nfailures:\n\n---- a::fails stdout ----\n\
                      test crates/x/src/lib.rs - item (line 12) ... FAILED\r\n\
                      test result: FAILED. 1 passed; 2 failed\n";
        let mut failed = Vec::new();
        let mut echoed = Vec::new();
        read_tests(output.as_bytes(), &mut failed, &mut echoed)?;
        assert_eq!(failed, ["a::fails", "crates/x/src/lib.rs - item (line 12)"]);
        assert_eq!(String::from_utf8_lossy(&echoed), output);
        Ok(())
    }

    /// A crate that failed at a bound is said with the bound and its tests; one that failed
    /// without a test failing is said not to have built; every run passing is no failure.
    #[test]
    fn the_failure_names_each_crate_its_bound_and_its_tests() {
        let run = |bound, passed, tests: &[&str]| BoundRun {
            bound,
            passed,
            failed_tests: tests.iter().map(|&test| test.to_owned()).collect(),
        };
        let crate_runs = |package: &str, runs| CrateRuns {
            reader: Reader {
                package: package.to_owned(),
                variables: Vec::new(),
            },
            runs,
        };
        let passing = crate_runs(
            "t3dd_a",
            vec![run("least", true, &[]), run("most", true, &[])],
        );
        assert!(passing.passed());
        assert!(outcome(std::slice::from_ref(&passing)).is_ok());
        let failing = [
            passing,
            crate_runs(
                "t3dd_b",
                vec![
                    run("least", false, &["x::y", "x::z"]),
                    run("most", false, &[]),
                ],
            ),
        ];
        assert!(!failing[1].passed());
        let said = outcome(&failing).map_err(|error| error.to_string());
        assert_eq!(
            said,
            Err(
                "the tests of a crate failed with its build settings at a bound: t3dd_b at \
                 `least`: FAILED: x::y, x::z; t3dd_b at `most`: FAILED, no test failed: the \
                 build failed, as Cargo says above"
                    .to_owned()
            )
        );
    }
}
