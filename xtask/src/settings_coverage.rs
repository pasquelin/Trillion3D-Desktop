//! `dev.settings_coverage.check`: the coverage of the settings, C-9 (docs/design/reglages.md
//! §3.15, §12; docs/design/workspace.md §15.4). The step `settings-coverage` of
//! `tools/check.sh` is its call, without logic.
//!
//! Four points, each said by the event `dev.settings_coverage.step_done` once done:
//!
//! 1. the test `settings_coverage` of `t3dd_settings` (`tests/commands_coverage.rs`), marked
//!    ignored so that the step `test` does not run it a second time, run alone on its one
//!    target with `--ignored`, the workspace selected with the features of the step
//!    `test-all-features` so that no crate is built a second time, what it prints kept: it
//!    calls the one rule of the coverage, that of `setting.coverage.check`, on the
//!    declarations present, on every profile of host and every synthetic machine;
//! 2. `setting.coverage.check` on each game checked (the one the call names, or those of
//!    `dev.crate_graph.game_workspaces`), without a window, through the tool `t3dd`: until a
//!    game and the tool exist in the workspace, the point says it was not run and why; once
//!    both exist and the call is not written, the point fails, so that the check never passes
//!    in silence over a game it did not read;
//! 3. the join of the listed constants of a default or a bound of a setting
//!    (`Setting default (<key>):`, `Setting bound (<key>):`, listed by `dev.hardcoded.check`)
//!    to the constants the declarations name, as the test of point 1 prints them (reglages.md,
//!    amendment 19, points 16 and 59 (c)), and to those the declarations of the games name once
//!    point 2 reads them: until then, the constants not joined are said
//!    `unverified_setting_constants`, without a failure; from then on, one not joined fails the
//!    point. Two keys of numeric build settings that give the same variable fail it too;
//! 4. the dated report, written in the folder of `dev.settings_coverage.report_dir` (ignored by
//!    git), never over one that exists, for the report of the work package to copy.
//!
//! The coverage is 100 % when the test passed and no point failed.

use std::collections::{HashMap, HashSet};
use std::io::Write;
use std::path::{Path, PathBuf};

use bench_runner::serde_json::{self, Value, json};
use bench_runner::{Reason, refused};

use crate::error::{Error, Result};
use crate::hardcoded::PATH_SEPARATOR;

/// The package of the test of the coverage.
pub const TEST_PACKAGE: &str = "t3dd_settings";

/// The target of the test, `tests/commands_coverage.rs` of its package.
const TEST_TARGET: &str = "commands_coverage";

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
const REPORT_FORMAT: &str = "t3dd.settings-coverage.v1";

/// The option of `cargo test` that names the target of the test.
const TEST_TARGET_OPTION: &str = "--test";

/// The options of Cargo that select every package of the workspace but one, the tool, which the
/// step `test-all-features` of `tools/check.sh` leaves out too: the test is built with the
/// features that step builds the workspace with, and reuses its build.
const WORKSPACE_OPTION: &str = "--workspace";
const EXCLUDE_OPTION: &str = "--exclude";

/// The package of the tool, left out of the selection of the test as that step leaves it out.
const TOOL_PACKAGE: &str = env!("CARGO_PKG_NAME");

/// The option of the test that keeps what it printed, even when it passes.
const SHOW_OUTPUT: &str = "--show-output";

/// Fixed (format): the number of the point of the test, in the payload of the event
/// `dev.settings_coverage.step_done`, as the manual writes it.
pub const TEST_POINT: u64 = 1;
/// Fixed (format): the number of the point of the game, in the payload of the event.
pub const GAME_POINT: u64 = 2;
/// Fixed (format): the number of the point of the constants of settings, in the payload of the
/// event.
pub const CONSTANTS_POINT: u64 = 3;
/// Fixed (format): the number of the point of the report, in the payload of the event.
pub const REPORT_POINT: u64 = 4;
/// Fixed (format): the number of points, in the payload of the event, as the manual writes it:
/// the last one is the report.
pub const POINTS: u64 = REPORT_POINT;

/// Fixed (format): a point that failed, in the payload of the event, as the manual writes it.
const FAILED: u64 = 0;
/// Fixed (format): a point that passed, in the payload of the event.
const PASSED: u64 = 1;
/// Fixed (format): a point not run, and why the result says, in the payload of the event: the
/// point of the games until a game is read, the point of the report when the call writes none.
const NOT_RUN: u64 = 2;

/// The outcome of a point that ran, as the payload of the event writes it.
pub fn outcome(passed: bool) -> u64 {
    if passed { PASSED } else { FAILED }
}

/// What the point `point` gave, `given`, its event sent first by `done`: the outcome
/// `outcome_of` says of it, or failed for an error, so that every point says its end, even one
/// that stopped before its work.
pub fn announced<T>(
    point: u64,
    given: Result<T>,
    outcome_of: impl FnOnce(&T) -> u64,
    done: &dyn Fn(u64, u64),
) -> Result<T> {
    done(point, given.as_ref().map_or(outcome(false), outcome_of));
    given
}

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

    /// The outcome of the point, as the payload of the event writes it.
    pub fn outcome(&self) -> u64 {
        match self {
            Self::NotRun(_) => NOT_RUN,
        }
    }

    /// The constants the declarations of the game name, for the join of the constants of
    /// settings, once the point has read them: none while it is not run. Once the point reads
    /// the game, it gives them here, and a constant they do not join fails the join
    /// (reglages.md, amendment 19, point 59 (c)).
    pub fn declarations_named(&self) -> Option<&[NamedConstant]> {
        match self {
            Self::NotRun(_) => None,
        }
    }
}

/// The point of the games `games`, in the repository at `root`: not run while none of them can
/// be read, and why for each.
pub fn games_point(root: &Path, games: &[String]) -> Result<GamePoint> {
    if games.is_empty() {
        return Ok(GamePoint::NotRun(NO_GAME.to_owned()));
    }
    let mut reasons = Vec::new();
    for game in games {
        match game_point(root, game)? {
            GamePoint::NotRun(reason) => reasons.push(reason),
        }
    }
    Ok(GamePoint::NotRun(reasons.join("; ")))
}

/// What the coverage says when it is given no game, for the point of the games and for its dry
/// run alike.
pub const NO_GAME: &str = "no game is named: dev.crate_graph.game_workspaces is empty";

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

/// The line after which the test `settings_coverage` prints the constants its declarations
/// name, one per line, indented: `<setting> (<kind>) <- <path written>`.
const NAMED_HEADING: &str =
    "constants named by the declarations, for the join of dev.settings_coverage.check:";

/// What separates, in a line of the constants named, the setting and its kind from the path.
const NAMED_ARROW: &str = " <- ";

/// What opens the kind of a constant named, after its setting.
const KIND_OPENING: &str = " (";

/// What closes the kind of a constant named.
const KIND_CLOSING: &str = ")";

/// A constant the declaration of a setting names for its default or a bound, as the declaration
/// writes it (reglages.md, amendment 19, point 15).
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct NamedConstant {
    /// The setting declared.
    pub key: String,
    /// `default` or `bound`.
    pub kind: String,
    /// The path written in the declaration: `t3dd_reflect::MOST`, `crate::forms::PATH_BYTES`,
    /// or a name alone.
    pub written: String,
}

impl NamedConstant {
    /// The constant the check of the set of a setting names: a bound (reglages.md, amendment
    /// 19, point 46).
    pub fn bound(checked: &crate::hardcoded::checks::CheckedBound) -> Self {
        Self {
            key: checked.key.clone(),
            kind: crate::hardcoded::reader::SettingConstantKind::Bound
                .word()
                .to_owned(),
            written: checked.written.clone(),
        }
    }
}

/// The constants the declarations name, from the lines `printed` by the test
/// `settings_coverage` (its declarations, frozen in a registry); none when the test printed no
/// such list. A line that does not read is an error: the join never passes over it.
fn named_constants(printed: &[String]) -> Result<Option<Vec<NamedConstant>>> {
    let Some(at) = printed.iter().position(|line| line.trim() == NAMED_HEADING) else {
        return Ok(None);
    };
    printed
        .iter()
        .skip(at + 1)
        .take_while(|line| line.starts_with(char::is_whitespace))
        .map(|line| line.trim())
        // An empty list is printed as a line of spaces.
        .filter(|line| !line.is_empty())
        .map(|line| {
            let read = line.split_once(NAMED_ARROW).and_then(|(setting, written)| {
                let (key, kind) = setting.rsplit_once(KIND_OPENING)?;
                Some(NamedConstant {
                    key: key.to_owned(),
                    kind: kind.strip_suffix(KIND_CLOSING)?.to_owned(),
                    written: written.to_owned(),
                })
            });
            read.ok_or_else(|| Error::Failed {
                message: format!(
                    "the test {TEST_NAME} printed a constant named that does not read as \
                     `<setting> (<kind>) <- <path>`: `{line}`"
                ),
            })
        })
        .collect::<Result<Vec<_>>>()
        .map(Some)
}

/// The constants the declarations of the test name, for the join, from what it `printed`: none
/// when it did not pass, its verdict failing the coverage already; a failure when it passed and
/// printed no list, so that the join never reads an empty one in silence.
pub fn declared_names(passed: bool, printed: &[String]) -> Result<Vec<NamedConstant>> {
    match named_constants(printed)? {
        Some(named) => Ok(named),
        None if !passed => Ok(Vec::new()),
        None => Err(Error::Failed {
            message: format!(
                "the test {TEST_NAME} passed and printed no line `{NAMED_HEADING}`: the constants \
                 of settings cannot be joined to its declarations"
            ),
        }),
    }
}

/// Whether the path `written` names the constant `listed`, whatever path names it: the same
/// name, the same type of its `impl` (the part before the name, when it starts with a capital),
/// and the same crate when the path starts with one of `crates`. A constant listed by its module
/// (`t3dd_reflect::pattern_syntax::MOST`) and read through the re-export at the root of its
/// crate (`t3dd_reflect::MOST`) is the same constant (workspace.md, amendment 16, point 6 (d));
/// a path the declaration writes from within the crate (`crate::…`, a name it imported) names
/// no crate, and the setting the constant cites tells it apart.
fn names(written: &str, listed: &crate::hardcoded::ListedConstant, crates: &[&str]) -> bool {
    let parts: Vec<&str> = written
        .split(PATH_SEPARATOR)
        .map(str::trim)
        .filter(|part| !part.is_empty())
        .collect();
    let Some((name, before)) = parts.split_last() else {
        return false;
    };
    let owner = before
        .last()
        .filter(|part| part.starts_with(|first: char| first.is_ascii_uppercase()));
    let crate_named = before.first().filter(|first| crates.contains(first));
    *name == listed.constant.name
        && owner.copied() == listed.constant.owner.as_deref()
        && crate_named.is_none_or(|named| Some(*named) == crate_of(listed))
}

/// The crate of the constant `listed`: the first part of its path.
fn crate_of(listed: &crate::hardcoded::ListedConstant) -> Option<&str> {
    listed.path.split(PATH_SEPARATOR).next()
}

/// The point of the constants of settings `constants`: a constant is joined when the
/// declaration of the setting it cites names it, for what it holds, by any path that names it
/// (`named`, the texts of the declarations the test reads and the bounds the checks of the sets
/// name, and `game_named`, those of the game once its declarations are read; reglages.md
/// amendment 19 points 15, 16, 46 and 59 (c)); each other one as `<key> (<kind>) <- <path>
/// (<file>:<line>)`, unverified while the declarations of the game are not read, a failure once
/// they are. A path that names two constants listed, of one name, setting and kind in two
/// modules, fails the point: it joins neither (point 59 (c)).
pub fn constants_point(
    constants: &[crate::hardcoded::ListedConstant],
    named: &[NamedConstant],
    game_named: Option<&[NamedConstant]>,
) -> Result<Vec<String>> {
    let mut crates: Vec<&str> = constants.iter().filter_map(crate_of).collect();
    crates.sort_unstable();
    crates.dedup();
    // The constants by the setting they cite, each by its place in `constants`.
    let mut by_key: HashMap<&str, Vec<usize>> = HashMap::new();
    for (at, listed) in constants.iter().enumerate() {
        by_key
            .entry(listed.constant.key.as_str())
            .or_default()
            .push(at);
    }
    let mut joined: HashSet<usize> = HashSet::new();
    let mut ambiguous: Vec<String> = Vec::new();
    for named in named.iter().chain(game_named.unwrap_or_default()) {
        let hits: Vec<(usize, &crate::hardcoded::ListedConstant)> = by_key
            .get(named.key.as_str())
            .into_iter()
            .flatten()
            .filter_map(|&at| constants.get(at).map(|listed| (at, listed)))
            .filter(|(_, listed)| {
                named.kind == listed.constant.kind.word() && names(&named.written, listed, &crates)
            })
            .collect();
        if hits.len() > 1 {
            let paths: Vec<&str> = hits
                .iter()
                .map(|(_, listed)| listed.path.as_str())
                .collect();
            ambiguous.push(format!(
                "`{}` ({} of {}) names {}",
                named.written,
                named.kind,
                named.key,
                paths.join(" and ")
            ));
        }
        joined.extend(hits.into_iter().map(|(at, _)| at));
    }
    if !ambiguous.is_empty() {
        ambiguous.sort_unstable();
        ambiguous.dedup();
        return Err(Error::Failed {
            message: format!(
                "a path a declaration writes names two constants of settings: {}; rename one of \
                 them",
                ambiguous.join("; ")
            ),
        });
    }
    let unverified: Vec<String> = constants
        .iter()
        .enumerate()
        .filter(|(at, _)| !joined.contains(at))
        .map(|(_, listed)| {
            format!(
                "{} ({}) <- {} ({}:{})",
                listed.constant.key,
                listed.constant.kind.word(),
                listed.path,
                listed.file,
                listed.constant.line
            )
        })
        .collect();
    if game_named.is_some() && !unverified.is_empty() {
        return Err(Error::Failed {
            message: format!(
                "the declarations of the game are read, and {} constants of settings are named \
                 by no declaration of the setting they cite: {}",
                unverified.len(),
                unverified.join("; ")
            ),
        });
    }
    Ok(unverified)
}

/// The check of the variables of the numeric build settings `settings`: two keys never give the
/// same variable (`a.b_c` and `a_b.c` both give `T3DD_A_B_C`), each build of a game reading one
/// variable per setting. The variables compared are those written beside each key, which the
/// compilation checks are the ones of their keys.
pub fn variables_point(settings: &[crate::hardcoded::ListedBuildSetting]) -> Result<()> {
    let mut by_variable: Vec<&crate::hardcoded::ListedBuildSetting> = settings.iter().collect();
    by_variable.sort_unstable_by(|left, right| left.setting.variable.cmp(&right.setting.variable));
    // Sorted by variable, a variable given by two keys has two neighbours of different keys.
    let shared: Vec<String> = by_variable
        .iter()
        .zip(by_variable.iter().skip(1))
        .filter(|(left, right)| {
            left.setting.variable == right.setting.variable && left.setting.key != right.setting.key
        })
        .map(|(left, right)| {
            format!(
                "`{}` ({}:{}) and `{}` ({}:{}) both give `{}`",
                left.setting.key,
                left.file,
                left.setting.line,
                right.setting.key,
                right.file,
                right.setting.line,
                left.setting.variable
            )
        })
        .collect();
    if shared.is_empty() {
        return Ok(());
    }
    Err(Error::Failed {
        message: format!(
            "two build settings give the same variable of the build: {}; rename one of the keys",
            shared.join("; ")
        ),
    })
}

/// The lines the test printed, from what `cargo test --show-output` wrote: those between its
/// heading `---- <test> stdout ----` and the next line that holds nothing.
fn printed_lines(output: &[String], test: &str) -> Vec<String> {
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

/// What the run of the test of the coverage gave.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct TestRun {
    /// Whether it was built, found and run.
    pub ran: bool,
    /// Whether it ran and passed.
    pub passed: bool,
    /// What it printed.
    pub printed: Vec<String>,
}

/// The arguments of Cargo that select the target of the test, `features` the argument of the
/// permitted features: the workspace but the tool, as the step `test-all-features` selects it,
/// so that Cargo gives every crate the same features and builds none a second time.
fn test_selection(features: &str) -> Vec<String> {
    [WORKSPACE_OPTION, EXCLUDE_OPTION, TOOL_PACKAGE, features]
        .into_iter()
        .filter(|argument| !argument.is_empty())
        .chain([TEST_TARGET_OPTION, TEST_TARGET])
        .map(str::to_owned)
        .collect()
}

/// Runs the test of the coverage alone in the repository at `root`, what Cargo writes echoed
/// on `echo`: whether it ran, whether it passed, and what it printed. A system that is none of
/// the platforms the marks of features name is refused, as `dev.features.list` refuses it.
pub fn run_test(root: &Path, echo: &mut dyn Write) -> Result<TestRun> {
    let platform = crate::features::current_platform()?;
    let features = crate::features::permitted_features(root, platform)?;
    let selection = test_selection(&crate::features::features_argument(&features));
    let run = crate::commands::check::run_ignored(
        root,
        &selection,
        TEST_NAME,
        &[SHOW_OUTPUT],
        true,
        echo,
    )?;
    Ok(TestRun {
        ran: run.ran,
        passed: run.passed,
        printed: printed_lines(&run.lines, TEST_NAME),
    })
}

/// The report of the coverage, made on `stamp` for the games `games`: the verdict of the test
/// and what it printed, what the point of the games said.
pub fn report_of(
    stamp: &str,
    games: &[String],
    test: &TestRun,
    point: &GamePoint,
    unverified: &[String],
) -> Value {
    json!({
        "format": REPORT_FORMAT,
        "date": stamp,
        "test": {
            "package": TEST_PACKAGE,
            "target": TEST_TARGET,
            "name": TEST_NAME,
            "ran": test.ran,
            "passed": test.passed,
            "printed": test.printed,
        },
        "games": {
            "paths": games,
            "checked": false,
            "said": point.said(),
        },
        "unverified_setting_constants": unverified,
    })
}

/// Writes `report` in `folder`, under the root `root`, when `write` asks for it, the event of its
/// point sent by `done`: the file written; none when the call writes none, its point said not
/// run, and nothing on the disk.
pub fn report_kept(
    root: &Path,
    folder: &Path,
    report: &Value,
    write: bool,
    done: &dyn Fn(u64, u64),
) -> Result<Option<PathBuf>> {
    if !write {
        done(REPORT_POINT, NOT_RUN);
        return Ok(None);
    }
    announced(
        REPORT_POINT,
        write_report(root, folder, report),
        |_| outcome(true),
        done,
    )
    .map(Some)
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
    if bench_runner::in_repository(root, &resolved.folder)
        && !crate::build_time::series::all_ignored(root, &[&target])
    {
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

#[cfg(test)]
mod tests {
    use super::{
        FAILED, GamePoint, NAMED_HEADING, NOT_RUN, NamedConstant, PASSED, REPORT_FILE,
        REPORT_POINT, TEST_POINT, announced, constants_point, declared_names, game_point,
        games_point, printed_lines, report_kept, report_of, test_selection, variables_point,
        write_report,
    };
    use crate::error::{Error, Result};
    use crate::test_support::{TemporaryDirectory, commit};

    /// A report not asked for is not written: nothing on the disk, its point said not run;
    /// asked for, it is the file written, its point passed.
    #[test]
    fn a_report_not_asked_for_leaves_nothing_on_the_disk() -> Result<()> {
        let outside = TemporaryDirectory::create("coverage-kept");
        outside.write(".gitignore", "ignored/\n");
        commit(&outside)?;
        let folder = outside.path().join("ignored/report");
        let heard = std::cell::RefCell::new(Vec::new());
        let done = |point: u64, outcome: u64| heard.borrow_mut().push((point, outcome));
        let report = bench_runner::serde_json::json!({ "date": "d" });
        let kept = report_kept(outside.path(), &folder, &report, false, &done)?;
        assert!(kept.is_none());
        assert!(!outside.path().join("ignored").exists());
        let kept = report_kept(outside.path(), &folder, &report, true, &done)?;
        assert!(kept.is_some_and(|file| file.is_file()));
        assert_eq!(
            heard.into_inner(),
            [(REPORT_POINT, NOT_RUN), (REPORT_POINT, PASSED)]
        );
        Ok(())
    }

    /// Every point sends its event: what it gave says its outcome, and an error before its work
    /// (a system unknown, manifests that do not read) says it failed.
    #[test]
    fn a_point_says_its_end_even_on_an_error() {
        let heard = std::cell::RefCell::new(Vec::new());
        let done = |point: u64, outcome: u64| heard.borrow_mut().push((point, outcome));
        let stopped: Result<bool> = Err(Error::Usage("before the test".to_owned()));
        assert!(announced(TEST_POINT, stopped, |_| PASSED, &done).is_err());
        assert!(
            announced(
                TEST_POINT,
                Ok(false),
                |passed| super::outcome(*passed),
                &done
            )
            .is_ok()
        );
        assert!(
            announced(
                TEST_POINT,
                Ok(true),
                |passed| super::outcome(*passed),
                &done
            )
            .is_ok()
        );
        assert_eq!(
            heard.into_inner(),
            [
                (TEST_POINT, FAILED),
                (TEST_POINT, FAILED),
                (TEST_POINT, PASSED)
            ]
        );
    }

    /// The test of the coverage is selected as the step `test-all-features` of the script
    /// selects the workspace, the features between the two and its target last: Cargo then
    /// gives every crate the features of that step, and builds none of them a second time.
    #[test]
    fn the_test_is_selected_as_the_step_of_the_tests_selects_the_workspace() -> Result<()> {
        use crate::commands::check::CHECK_SCRIPT;
        let script = std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
            .join("..")
            .join(CHECK_SCRIPT);
        let text = std::fs::read_to_string(&script).map_err(Error::io("read", &script))?;
        let plain = test_selection("");
        let (workspace, target) = plain.split_at(plain.len() - 2);
        assert_eq!(target, [super::TEST_TARGET_OPTION, super::TEST_TARGET]);
        let step = format!(
            "set -- with_permitted_features cargo test {} ;;",
            workspace.join(" ")
        );
        assert!(
            text.lines().any(|line| line.trim() == step),
            "`{CHECK_SCRIPT}` has no line `{step}`"
        );
        let features = "--features=a/b";
        let with = test_selection(features);
        assert_eq!(with[..workspace.len()], *workspace);
        assert_eq!(with[workspace.len()], features);
        assert_eq!(with[workspace.len() + 1..], *target);
        Ok(())
    }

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

    /// The constants the declarations name are read from what the test printed, a line that
    /// does not read refused; a test that passed without the list fails the join.
    #[test]
    fn the_constants_named_are_read_from_what_the_test_printed() -> Result<()> {
        let printed: Vec<String> = [
            "settings checked: 2, each default on 3 profiles of host and 5 machines",
            NAMED_HEADING,
            "  setting.file_max_bytes (bound) <- FILE_BYTES_MOST",
            "  setting.max_text_bytes (default) <- crate::commands::forms::PATH_BYTES",
            "after the list",
            "  setting.ignored (bound) <- IGNORED",
        ]
        .map(String::from)
        .to_vec();
        let named = |key: &str, kind: &str, written: &str| NamedConstant {
            key: key.to_owned(),
            kind: kind.to_owned(),
            written: written.to_owned(),
        };
        assert_eq!(
            declared_names(true, &printed)?,
            [
                named("setting.file_max_bytes", "bound", "FILE_BYTES_MOST"),
                named(
                    "setting.max_text_bytes",
                    "default",
                    "crate::commands::forms::PATH_BYTES"
                ),
            ]
        );
        // An empty list is a line of spaces.
        let empty = [NAMED_HEADING.to_owned(), "  ".to_owned()];
        assert_eq!(declared_names(true, &empty)?, []);
        let unread = [NAMED_HEADING.to_owned(), "  FILE_BYTES_MOST".to_owned()];
        assert!(matches!(
            declared_names(true, &unread),
            Err(Error::Failed { .. })
        ));
        let without = &printed[..1];
        assert!(matches!(
            declared_names(true, without),
            Err(Error::Failed { .. })
        ));
        assert_eq!(declared_names(false, without)?, []);
        Ok(())
    }

    /// A constant is joined when the declaration of the setting it cites names it, for what it
    /// holds, by any path: through the re-export at the root of its crate, by its whole path,
    /// or from within its crate; the join compares the constant, never the path written
    /// (workspace.md, amendment 16, point 6 (d); reglages.md, amendment 19, point 16).
    #[test]
    fn the_join_compares_the_constant_not_the_path() -> Result<()> {
        let constant =
            |path: &str, name: &str, owner: Option<&str>| crate::hardcoded::ListedConstant {
                file: "crates/t3dd_reflect/src/pattern_syntax.rs".to_owned(),
                path: path.to_owned(),
                constant: crate::hardcoded::SettingConstant {
                    kind: crate::hardcoded::reader::SettingConstantKind::Bound,
                    key: "reflect.pattern.most".to_owned(),
                    name: name.to_owned(),
                    line: 3,
                    within: Vec::new(),
                    owner: owner.map(str::to_owned),
                },
            };
        let named = |written: &str| NamedConstant {
            key: "reflect.pattern.most".to_owned(),
            kind: "bound".to_owned(),
            written: written.to_owned(),
        };
        let by_module = constant("t3dd_reflect::pattern_syntax::MOST", "MOST", None);
        let associated = constant("t3dd_alloc::budget::Budget::POOLS", "POOLS", Some("Budget"));
        let both = [by_module, associated];
        for read in [
            ["t3dd_reflect::MOST", "t3dd_alloc::Budget::POOLS"],
            [
                "::t3dd_reflect::pattern_syntax::MOST",
                "t3dd_alloc::budget::Budget::POOLS",
            ],
            ["MOST", "crate::budget::Budget::POOLS"],
        ] {
            assert_eq!(
                constants_point(&both, &read.map(named), Some(&[]))?,
                Vec::<String>::new()
            );
        }
        // A bound the check of its set names is joined as a bound (point 46).
        let checked = NamedConstant::bound(&crate::hardcoded::checks::CheckedBound {
            key: "reflect.pattern.most".to_owned(),
            written: "MOST".to_owned(),
        });
        assert_eq!(
            constants_point(
                &both,
                &[checked, named("t3dd_alloc::Budget::POOLS")],
                Some(&[])
            )?,
            Vec::<String>::new()
        );
        // Another crate, another name, the name without its type, another setting or another
        // kind is another constant.
        // Both constants in the list, so that both crates are known: each read below leaves one
        // of them unjoined.
        let unjoined = |reads: [NamedConstant; 2]| {
            matches!(
                constants_point(&both, &reads, Some(&[])),
                Err(Error::Failed { .. })
            )
        };
        let pools = || named("t3dd_alloc::Budget::POOLS");
        for other in ["t3dd_alloc::MOST", "t3dd_reflect::LEAST"] {
            assert!(unjoined([named(other), pools()]), "{other}");
        }
        assert!(unjoined([
            named("t3dd_reflect::MOST"),
            named("t3dd_alloc::POOLS")
        ]));
        let mut other_setting = named("MOST");
        other_setting.key = "reflect.pattern.least".to_owned();
        assert!(unjoined([other_setting, pools()]));
        let mut other_kind = named("MOST");
        other_kind.kind = "default".to_owned();
        assert!(unjoined([other_kind, pools()]));
        // A path that names two constants of one name, setting and kind in two modules joins
        // neither, even before the declarations of the game are read.
        let twins = [
            constant("t3dd_reflect::pattern::MOST", "MOST", None),
            constant("t3dd_reflect::pattern_syntax::MOST", "MOST", None),
        ];
        assert!(matches!(
            constants_point(&twins, &[named("t3dd_reflect::MOST")], None),
            Err(Error::Failed { message }) if message.contains("t3dd_reflect::pattern::MOST and t3dd_reflect::pattern_syntax::MOST")
        ));
        assert_eq!(constants_point(&twins, &[], None)?.len(), twins.len());
        Ok(())
    }

    /// Two keys of build settings that give the same variable fail the point, whatever the
    /// order of their files; one key declared twice, or keys of their own variables, pass.
    #[test]
    fn two_build_settings_never_give_one_variable() {
        let setting =
            |file: &str, key: &str, variable: &str| crate::hardcoded::ListedBuildSetting {
                file: file.to_owned(),
                setting: crate::hardcoded::BuildSettingRead {
                    key: key.to_owned(),
                    variable: variable.to_owned(),
                    line: 4,
                },
            };
        let first = setting("crates/t3dd_a/src/lib.rs", "a.b_c", "T3DD_A_B_C");
        let second = setting("crates/t3dd_b/src/lib.rs", "a_b.c", "T3DD_A_B_C");
        let other = setting("crates/t3dd_b/src/lib.rs", "a.d", "T3DD_A_D");
        for settings in [
            [first.clone(), other.clone(), second.clone()],
            [second.clone(), first.clone(), other.clone()],
        ] {
            assert!(matches!(
                variables_point(&settings),
                Err(Error::Failed { message }) if message.contains("`a.b_c`") && message.contains("`a_b.c`")
            ));
        }
        assert!(variables_point(&[first.clone(), first, other]).is_ok());
        assert!(variables_point(&[]).is_ok());
    }

    /// The constants of settings not joined are unverified while the declarations of the game
    /// are not read, whatever is on the disk; once they are read, the constants they name are
    /// joined, and one left unjoined fails the join rather than pass in silence.
    #[test]
    fn the_join_fails_only_once_the_declarations_of_the_game_are_read() -> Result<()> {
        let root = TemporaryDirectory::create("coverage-constants");
        let listed = |name: &str| crate::hardcoded::ListedConstant {
            file: "crates/t3dd_alloc/src/lib.rs".to_owned(),
            path: format!("t3dd_alloc::{name}"),
            constant: crate::hardcoded::SettingConstant {
                kind: crate::hardcoded::reader::SettingConstantKind::Bound,
                key: "memory.budget_bytes".to_owned(),
                name: name.to_owned(),
                line: 3,
                within: Vec::new(),
                owner: None,
            },
        };
        let both = [listed("LEAST"), listed("MOST")];
        // The example of the game on the disk reads no declaration: nothing fails.
        root.write("examples/game/Cargo.toml", "");
        let point = game_point(root.path(), "examples/game")?;
        assert_eq!(
            constants_point(&both, &[], point.declarations_named())?,
            [
                "memory.budget_bytes (bound) <- t3dd_alloc::LEAST (crates/t3dd_alloc/src/lib.rs:3)",
                "memory.budget_bytes (bound) <- t3dd_alloc::MOST (crates/t3dd_alloc/src/lib.rs:3)",
            ]
        );
        // The declarations of the game read, as the point of the game will give them: one of
        // the two named, the other one fails the join.
        let game = [NamedConstant {
            key: "memory.budget_bytes".to_owned(),
            kind: "bound".to_owned(),
            written: "t3dd_alloc::LEAST".to_owned(),
        }];
        assert!(matches!(
            constants_point(&both, &[], Some(&game)),
            Err(Error::Failed { message }) if message.contains("t3dd_alloc::MOST") && !message.contains("t3dd_alloc::LEAST")
        ));
        assert_eq!(
            constants_point(&both[..1], &[], Some(&game))?,
            Vec::<String>::new()
        );
        Ok(())
    }

    /// A point of the games not run says so in its event, never « passed », and why: no game
    /// named, or each game missing.
    #[test]
    fn the_point_of_the_games_not_run_is_said_not_run() -> Result<()> {
        let root = TemporaryDirectory::create("coverage-games-point");
        let none = games_point(root.path(), &[])?;
        assert_eq!(none.outcome(), NOT_RUN);
        assert!(none.said().contains("dev.crate_graph.game_workspaces"));
        let games = ["examples/a".to_owned(), "examples/b".to_owned()];
        let missing = games_point(root.path(), &games)?;
        assert_eq!(missing.outcome(), NOT_RUN);
        assert!(missing.said().contains("examples/a") && missing.said().contains("examples/b"));
        Ok(())
    }

    #[test]
    fn the_game_point_says_what_is_missing() -> Result<()> {
        let root = TemporaryDirectory::create("coverage-game");
        let said = game_point(root.path(), "examples/game")?;
        assert!(matches!(&said, GamePoint::NotRun(reason) if reason.contains("examples/game")));
        root.write("examples/game/Cargo.toml", "");
        let said = game_point(root.path(), "examples/game")?;
        assert!(matches!(&said, GamePoint::NotRun(reason) if reason.contains("t3dd")));
        // Both there: the call is not written, and the point fails rather than pass in silence.
        root.write("crates/t3dd_cli/src/main.rs", "");
        assert!(matches!(
            game_point(root.path(), "examples/game"),
            Err(Error::Failed { .. })
        ));
        Ok(())
    }

    #[test]
    fn the_report_is_written_once_and_never_where_git_sees_it() -> Result<()> {
        let root = TemporaryDirectory::create("coverage-report");
        root.write(".gitignore", "ignored/\n");
        commit(&root)?;
        let test = super::TestRun {
            ran: true,
            passed: true,
            printed: vec!["settings checked: 1".to_owned()],
        };
        let report = report_of(
            "20261126T000000Z",
            &["examples/game".to_owned()],
            &test,
            &GamePoint::NotRun("absent".to_owned()),
            &["memory.budget_bytes (default) <- t3dd_alloc::BUDGET (a.rs:3)".to_owned()],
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
        assert_eq!(read["test"]["ran"], true);
        assert_eq!(read["test"]["passed"], true);
        assert_eq!(read["games"]["paths"][0], "examples/game");
        assert_eq!(read["games"]["said"], "not run: absent");
        assert_eq!(
            read["unverified_setting_constants"][0],
            "memory.budget_bytes (default) <- t3dd_alloc::BUDGET (a.rs:3)"
        );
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
