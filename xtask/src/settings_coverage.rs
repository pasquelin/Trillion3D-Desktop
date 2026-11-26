//! `dev.settings_coverage.check`: the coverage of the settings, C-9 (docs/design/reglages.md
//! §3.15, §12; docs/design/workspace.md §15.4). The step `settings-coverage` of
//! `tools/check.sh` is its call, without logic.
//!
//! Three points, each said by the event `dev.settings_coverage.step_done` once done:
//!
//! 1. the test `settings_coverage` of `t3dd_settings` (`tests/commands_coverage.rs`), marked
//!    ignored so that the step `test` does not run it a second time, run alone on its one
//!    target with `--ignored`, what it prints kept: it calls the one rule of the coverage, that
//!    of `setting.coverage.check`, on the declarations present, on every profile of host and
//!    every synthetic machine;
//! 2. `setting.coverage.check` on the game `game`, without a window, through the tool `t3dd`:
//!    until the game and the tool exist in the workspace, the point says it was not run and
//!    why; once both exist and the call is not written, the point fails, so that the check
//!    never passes in silence over a game it did not read;
//! 3. the dated report, written in the folder of `dev.settings_coverage.report_dir` (ignored by
//!    git), never over one that exists, for the report of the work package to copy.
//!
//! The coverage is 100 % when the test passed and no point failed.

use std::io::{BufRead, Write};
use std::path::{Path, PathBuf};

use bench_runner::serde_json::{self, Value, json};
use bench_runner::{Reason, refused};

use crate::error::{Error, Result};
use crate::process;

/// The package of the test of the coverage.
pub const TEST_PACKAGE: &str = "t3dd_settings";

/// The target of the test, `tests/commands_coverage.rs` of its package.
pub const TEST_TARGET: &str = "commands_coverage";

/// The test, by its whole path in its target.
pub const TEST_NAME: &str = "settings_coverage";

/// The game whose settings the tool `t3dd` checks, relative to the root of the repository,
/// when the call names none: the one game of the workspace in P1.
pub const DEFAULT_GAME: &str = "examples/p1-simulation";

/// The program of the tool `t3dd`, in the folder of its package: without it, the tool does
/// not exist yet.
const TOOL_PROGRAM: &str = "crates/t3dd_cli/src/main.rs";

/// The manifest of a game, in its folder.
const GAME_MANIFEST: &str = "Cargo.toml";

/// The file of the report, in its folder.
pub const REPORT_FILE: &str = "settings-coverage.json";

/// The format of the report.
pub const REPORT_FORMAT: &str = "t3dd.settings-coverage.v1";

/// What `cargo test` writes when exactly one test passed: the proof that the test ran.
const ONE_PASSED: &str = "test result: ok. 1 passed";

/// The number of each point of the check, in the payload of its event.
pub const TEST_POINT: u64 = 1;
/// The point of the game.
pub const GAME_POINT: u64 = 2;
/// The point of the report.
pub const REPORT_POINT: u64 = 3;

/// What the game point found.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum GamePoint {
    /// Not run, for the reason said: the game or the tool is not in the workspace yet.
    NotRun(String),
}

impl GamePoint {
    /// The point as the report and the result write it.
    pub fn said(&self) -> String {
        match self {
            Self::NotRun(reason) => format!("not run: {reason}"),
        }
    }
}

/// The point of the game `game`, in the repository at `root`.
pub fn game_point(root: &Path, game: &str) -> Result<GamePoint> {
    if !root.join(game).join(GAME_MANIFEST).is_file() {
        return Ok(GamePoint::NotRun(format!(
            "the game `{game}` has no manifest in the workspace yet"
        )));
    }
    if !root.join(TOOL_PROGRAM).is_file() {
        return Ok(GamePoint::NotRun(format!(
            "the tool `t3dd` has no program in the workspace yet (`{TOOL_PROGRAM}`)"
        )));
    }
    Err(Error::Failed {
        message: format!(
            "the game `{game}` and the tool `t3dd` exist, and the call of `setting.coverage.check` \
             through the tool is not written in this check yet: the coverage of the game is not \
             read"
        ),
    })
}

/// The lines the test printed, from what `cargo test --show-output` wrote: those between its
/// heading `---- <test> stdout ----` and the next line that holds nothing.
pub fn printed_lines(output: &[String], test: &str) -> Vec<String> {
    let heading = format!("---- {test} stdout ----");
    output
        .iter()
        .skip_while(|line| line.trim() != heading)
        .skip(1)
        // A line of spaces is the test's own (an empty list it prints); libtest ends the
        // output with a line that holds nothing.
        .take_while(|line| !line.is_empty())
        .cloned()
        .collect()
}

/// Runs the test of the coverage alone in the repository at `root`, what Cargo writes echoed
/// on `echo`: whether it ran and passed, and what it printed.
pub fn run_test(root: &Path, echo: &mut dyn Write) -> Result<(bool, Vec<String>)> {
    let mut command = process::cargo();
    command
        .current_dir(root)
        .args([
            "test",
            "--package",
            TEST_PACKAGE,
            "--locked",
            "--test",
            TEST_TARGET,
        ])
        .args(["--", "--ignored", "--exact", TEST_NAME, "--show-output"]);
    let (output, status) = crate::commands::check::run_merged(&mut command, |lines| {
        let mut output = Vec::new();
        for line in lines.lines() {
            let line = line.map_err(Error::io("read", "the lines of the test"))?;
            let _echoed = writeln!(echo, "{line}").is_ok();
            output.push(line);
        }
        Ok(output)
    })?;
    let ran = output.iter().any(|line| line.starts_with(ONE_PASSED));
    Ok((ran && status.success(), printed_lines(&output, TEST_NAME)))
}

/// The report of the coverage, made on `stamp` for the game `game`: the verdict of the test and
/// what it printed, what the point of the game said.
pub fn report_of(
    stamp: &str,
    game: &str,
    test_passed: bool,
    test_lines: &[String],
    point: &GamePoint,
) -> Value {
    json!({
        "format": REPORT_FORMAT,
        "date": stamp,
        "test": {
            "package": TEST_PACKAGE,
            "target": TEST_TARGET,
            "name": TEST_NAME,
            "passed": test_passed,
            "printed": test_lines,
        },
        "game": {
            "path": game,
            "checked": false,
            "said": point.said(),
        },
        "passed": test_passed,
    })
}

/// Writes `report` as the file of the report in `folder`, relative to the root `root`: never
/// over a report that exists (`result_exists`), never in a folder git sees
/// (`results_dir_seen_by_git`). Gives the file written.
pub fn write_report(root: &Path, folder: &Path, report: &Value) -> Result<PathBuf> {
    let file = folder.join(REPORT_FILE);
    if file.exists() {
        return Err(refused(
            Reason::ResultExists,
            format!("the report exists already: {}", file.display()),
        )
        .into());
    }
    let resolved = bench_runner::resolved(folder).map_err(Error::Usage)?;
    let target = resolved.folder.join(REPORT_FILE);
    if bench_runner::in_repository(root, &resolved.folder) && !ignored_by_git(root, &target) {
        return Err(refused(
            Reason::ResultsDirSeenByGit,
            format!(
                "git sees the folder of the report, {}: write it in a folder git ignores, or \
                 outside the repository",
                folder.display()
            ),
        )
        .into());
    }
    let text = serde_json::to_string_pretty(report).map_err(|source| Error::Json {
        origin: "the report of the coverage".to_owned(),
        source,
    })?;
    bench_runner::write_new(&target, &format!("{text}\n")).map_err(|message| {
        if target.exists() {
            Error::from(refused(Reason::ResultExists, message))
        } else {
            Error::Failed { message }
        }
    })?;
    Ok(target)
}

/// Whether git ignores `file`, in the repository at `root`.
fn ignored_by_git(root: &Path, file: &Path) -> bool {
    process::lenient_output(process::git(root).args(["check-ignore", "--"]).arg(file))
        .is_some_and(|ignored| ignored.lines().count() == 1)
}

#[cfg(test)]
mod tests {
    use super::{GamePoint, REPORT_FILE, game_point, printed_lines, report_of, write_report};
    use crate::error::{Error, Result};
    use crate::test_support::{TemporaryDirectory, commit};

    #[test]
    fn the_lines_the_test_printed_are_kept() {
        let output: Vec<String> = [
            "running 1 test",
            "test settings_coverage ... ok",
            "",
            "successes:",
            "",
            "---- settings_coverage stdout ----",
            "settings checked: 12, each default on 3 profiles of host and 5 machines",
            "to measure:",
            "  ",
            "",
            "successes:",
            "test result: ok. 1 passed; 0 failed",
        ]
        .map(String::from)
        .to_vec();
        assert_eq!(
            printed_lines(&output, "settings_coverage"),
            [
                "settings checked: 12, each default on 3 profiles of host and 5 machines",
                "to measure:",
                "  "
            ]
        );
        assert!(printed_lines(&output, "other").is_empty());
    }

    #[test]
    fn the_game_point_says_what_is_missing() -> Result<()> {
        let root = TemporaryDirectory::create("coverage-game")?;
        let said = game_point(root.path(), "examples/game")?;
        assert!(matches!(&said, GamePoint::NotRun(reason) if reason.contains("examples/game")));
        root.write("examples/game/Cargo.toml", "")?;
        let said = game_point(root.path(), "examples/game")?;
        assert!(matches!(&said, GamePoint::NotRun(reason) if reason.contains("t3dd")));
        // Both there: the call is not written, and the point fails rather than pass in silence.
        root.write("crates/t3dd_cli/src/main.rs", "")?;
        assert!(matches!(
            game_point(root.path(), "examples/game"),
            Err(Error::Failed { .. })
        ));
        Ok(())
    }

    #[test]
    fn the_report_is_written_once_and_never_where_git_sees_it() -> Result<()> {
        let root = TemporaryDirectory::create("coverage-report")?;
        root.write(".gitignore", "ignored/\n")?;
        commit(&root)?;
        let report = report_of(
            "20261126T000000Z",
            "examples/game",
            true,
            &["settings checked: 1".to_owned()],
            &GamePoint::NotRun("absent".to_owned()),
        );
        let folder = root
            .path()
            .join("ignored/settings-coverage/20261126T000000Z");
        let written = write_report(root.path(), &folder, &report)?;
        assert!(written.ends_with(REPORT_FILE));
        let read: bench_runner::serde_json::Value =
            bench_runner::serde_json::from_str(&root.read(&format!(
                "ignored/settings-coverage/20261126T000000Z/{REPORT_FILE}"
            ))?)
            .map_err(|source| Error::Json {
                origin: "the report".to_owned(),
                source,
            })?;
        assert_eq!(read["format"], super::REPORT_FORMAT);
        assert_eq!(read["test"]["passed"], true);
        assert_eq!(read["game"]["said"], "not run: absent");
        // Never over a report that exists.
        assert!(matches!(
            write_report(root.path(), &folder, &report),
            Err(Error::Refused { message }) if message.contains("result_exists")
        ));
        // Never where git sees it.
        assert!(matches!(
            write_report(root.path(), &root.path().join("seen"), &report),
            Err(Error::Refused { message }) if message.contains("results_dir_seen_by_git")
        ));
        Ok(())
    }
}
