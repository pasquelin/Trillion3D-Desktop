//! `dev.settings_coverage.check`: the coverage of the settings, C-9 (docs/specs/P1-coeur-du-moteur/001-socle-du-moteur-et-reglages/163-reglages-sommaire-et-validation.md
//! §3.15, §12; docs/specs/P1-coeur-du-moteur/008-modules-et-compilation/005-workspace-lot-outillage-p1.md §15.4). The step `settings-coverage` of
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
//!    `dev.crate_graph.game_workspaces`), without a window, through the tool `t3dd`: the game,
//!    built for development, and the tool are built; the game is launched in folders of its
//!    own, under the temporary folder of the system, and the tool calls it until it answers,
//!    within `dev.settings_coverage.game_wait_ms`; the game is then stopped and its folders
//!    removed, whatever the call gave. A declaration of the game incomplete fails the point;
//!    the constants its declarations name go to point 3. Until a game and the tool exist in the
//!    workspace, the point says it was not run and why; a game named that is not read while
//!    another one is fails it, so that the check never passes in silence over a game it did not
//!    read;
//! 3. the join of the listed constants of a default or a bound of a setting
//!    (`Setting default (<key>):`, `Setting bound (<key>):`, listed by `dev.hardcoded.check`)
//!    to the constants the declarations name, as the test of point 1 prints them (docs/specs/P1-coeur-du-moteur/001-socle-du-moteur-et-reglages/163-reglages-sommaire-et-validation.md,
//!    `194-reglages-decision-019-2-reglages-amendement-19-suite-2.md` point 16 and
//!    `195-reglages-decision-019-3-les-defauts-ou-un-fait.md` point 59 (c)), and to those the
//!    declarations of the games name, as point 2 reads them. The games register the sets of their
//!    hosts only: the constants not joined are said `unverified_setting_constants`, without a
//!    failure, until the declarations of every set are given (`core-LT6`); from then on, one not
//!    joined fails the point. Two keys of numeric build settings that give the same variable fail
//!    it too;
//! 4. the dated report, written in the folder of `dev.settings_coverage.report_dir` (ignored by
//!    git), never over one that exists, for the report of the work package to copy.
//!
//! The coverage is 100 % when the test passed and no point failed.

use std::collections::{HashMap, HashSet};
use std::ffi::OsString;
use std::io::Write;
use std::path::{Path, PathBuf};
use std::process::{Child, Command, Stdio};
use std::time::Instant;

use bench_runner::serde_json::{self, Value, json};
use bench_runner::{Reason, refused};

use crate::build_time::builder::{MESSAGES, artifact_of};
use crate::document::Shape;
use crate::error::{Error, Result};
use crate::hardcoded::PATH_SEPARATOR;
use crate::process::{capture, cargo, say, spawn_error};
use crate::settings::SettingsCoverageSettings;
use crate::words::{FEATURES_OPTION, action};

/// The package of the test of the coverage.
pub const TEST_PACKAGE: &str = "t3dd_settings";

/// The target of the test, `tests/commands_coverage.rs` of its package.
const TEST_TARGET: &str = "commands_coverage";

/// The test, by its whole path in its target.
pub const TEST_NAME: &str = "settings_coverage";

/// The game whose settings the tool `t3dd` checks, relative to the root of the repository,
/// when the call names none: the one game of the workspace in P1.
pub const DEFAULT_GAME: &str = "examples/p1-simulation";

/// The folder of the package of the tool `t3dd`, relative to the root of the repository.
const TOOL_PACKAGE_DIR: &str = "crates/t3dd_cli";

/// The program of the tool `t3dd`, in the folder of its package: without it, the tool does
/// not exist yet.
const TOOL_PROGRAM: &str = "src/main.rs";

/// Fixed (format): the arguments of Cargo that build a package for development, its programs
/// said as JSON on the standard output, the lock file of the workspace kept as it is; the
/// manifest of the package follows.
const BUILD_ARGUMENTS: &[&str] = &[
    "build",
    "--locked",
    "--message-format=json",
    "--manifest-path",
];

/// Fixed (format): the argument of the facade that names the folder of the project, for the game
/// and the tool alike (docs/specs/P1-coeur-du-moteur/001-socle-du-moteur-et-reglages/001-core-sommaire-et-validation.md §3.2).
const PROJECT_FLAG: &str = "--project";

/// The folders of a launch of a game, under its own folder: the project, then the folders of
/// the person, each given as the fact that names it.
const PROJECT_FOLDER: &str = "project";
/// See [`PROJECT_FOLDER`].
const USER_FOLDERS: &[(&str, &str)] = &[
    (t3dd_settings::fact_names::USER_CONFIG_DIR, "config"),
    (t3dd_settings::fact_names::USER_DATA_DIR, "data"),
    (t3dd_settings::fact_names::USER_CACHE_DIR, "cache"),
    (t3dd_settings::fact_names::USER_RUNTIME_DIR, RUNTIME_FOLDER),
];
/// See [`PROJECT_FOLDER`]: the runtime folder, where a game announces itself.
const RUNTIME_FOLDER: &str = "run";

/// The file, in the folder of a launch, that keeps what the game wrote on its error stream: said
/// when it does not answer.
const GAME_ERRORS_FILE: &str = "game.err";

/// What starts the name of the folder of a launch, in the temporary folder of the system; the
/// number of the process of the check and the place of the game in its list follow. Short: the
/// door of the game lives under it, and a path of a local socket is bounded by the system.
const RUN_FOLDER_PREFIX: &str = "t3dd-coverage-";

/// Fixed (format): the words of the tool that call a command of the host it attaches to, by its
/// name, its envelope written as JSON (docs/specs/P1-coeur-du-moteur/007-commandes-et-pilotage/001-commandes-sommaire-et-validation.md §3.12.1).
const ATTACH_OPTION: &str = "--attach";
/// See [`ATTACH_OPTION`].
const CALL_WORD: &str = "call";
/// See [`ATTACH_OPTION`].
const JSON_OPTION: &str = "--json";

/// The command of the game that reports its coverage.
const COVERAGE_COMMAND: &str = "setting.coverage.check";

/// Fixed (format): the code of the tool for a host it does not reach: a game launched answers it
/// until it has announced itself.
const HOST_UNREACHABLE: &str = "host.unreachable";

/// Fixed (format): the fields of the envelope of the tool read here (`t3dd.result.v1`).
const RESULT_FIELD: &str = "result";
/// See [`RESULT_FIELD`].
const ERROR_FIELD: &str = "error";
/// See [`RESULT_FIELD`].
const CODE_FIELD: &str = "code";
/// See [`RESULT_FIELD`].
const MESSAGE_FIELD: &str = "message";

/// Fixed (format): the fields of the result of `setting.coverage.check` read here.
const SETTINGS_FIELD: &str = "settings";
/// See [`SETTINGS_FIELD`].
const INCOMPLETE_FIELD: &str = "incomplete";
/// See [`SETTINGS_FIELD`].
const NAME_FIELD: &str = "name";
/// See [`SETTINGS_FIELD`].
const LACKS_FIELD: &str = "lacks";
/// See [`SETTINGS_FIELD`].
const TO_MEASURE_FIELD: &str = "to_measure";
/// See [`SETTINGS_FIELD`].
const NAMED_FIELD: &str = "named_constants";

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
    /// Every game named read through the tool: what each one gave, and the constants their
    /// declarations name, all games together.
    Read {
        /// What each game gave, in the order of the list.
        games: Vec<GameRead>,
        /// The constants the declarations of the games name.
        named: Vec<NamedConstant>,
    },
}

impl GamePoint {
    /// The point as the report and the result write it.
    pub fn said(&self) -> String {
        match self {
            Self::NotRun(reason) => format!("not run: {reason}"),
            Self::Read { games, .. } => {
                let each: Vec<String> = games.iter().map(GameRead::said).collect();
                format!("read: {}", each.join("; "))
            }
        }
    }

    /// The outcome of the point, as the payload of the event writes it: a game read passed, a
    /// declaration incomplete having failed the point already.
    pub fn outcome(&self) -> u64 {
        match self {
            Self::NotRun(_) => NOT_RUN,
            Self::Read { .. } => PASSED,
        }
    }

    /// Whether the games were read.
    pub fn read(&self) -> bool {
        matches!(self, Self::Read { .. })
    }

    /// The constants the declarations of the games name, for the join of the constants of
    /// settings, once the point has read them: none while it is not run. The games register the
    /// sets of their hosts only: the join fails for a constant joined by none once the declarations
    /// of every set are given too
    /// (`001-socle-du-moteur-et-reglages/195-reglages-decision-019-3-les-defauts-ou-un-fait.md`,
    /// point 59 (c);
    /// docs/specs/P1-coeur-du-moteur/007-commandes-et-pilotage/007-commandes-les-trois-surfaces.md,
    /// §3.12.1).
    pub fn declarations_named(&self) -> Option<&[NamedConstant]> {
        match self {
            Self::NotRun(_) => None,
            Self::Read { named, .. } => Some(named),
        }
    }
}

/// What `setting.coverage.check` gave for a game, read through the tool, the constants its
/// declarations name apart.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct GameRead {
    /// The game, relative to the root of the repository.
    pub game: String,
    /// The settings it declares.
    pub settings: u64,
    /// The defaults still to measure.
    pub to_measure: usize,
    /// How many constants its declarations name.
    pub named: usize,
}

impl GameRead {
    /// The game as the point says it.
    fn said(&self) -> String {
        format!(
            "`{}`, {} settings, {} defaults to measure, {} constants named",
            self.game, self.settings, self.to_measure, self.named
        )
    }
}

/// The point of the games `games`, in the repository at `root`, the waits of `held`, what it
/// does said on `echo`: not run while no game nor the tool is in the workspace, and why for
/// each; else each game read through the tool. A game not read while another one is fails the
/// point: the check never passes over a game it did not read.
pub fn games_point(
    root: &Path,
    games: &[String],
    held: &SettingsCoverageSettings,
    echo: &mut dyn Write,
) -> Result<GamePoint> {
    if games.is_empty() {
        return Ok(GamePoint::NotRun(NO_GAME.to_owned()));
    }
    let reasons: Vec<String> = games
        .iter()
        .filter_map(|game| missing(root, game))
        .collect();
    if reasons.len() == games.len() {
        return Ok(GamePoint::NotRun(reasons.join("; ")));
    }
    // Said once, whatever the games: none is read without it.
    let tool = Path::new(TOOL_PACKAGE_DIR).join(TOOL_PROGRAM);
    if !root.join(&tool).is_file() {
        return Ok(GamePoint::NotRun(format!(
            "the tool `t3dd` has no program in the workspace yet (`{}`)",
            tool.display()
        )));
    }
    if !reasons.is_empty() {
        return Err(Error::Failed {
            message: format!(
                "some games can be read and others cannot: {}; the coverage never passes over a \
                 game it did not read",
                reasons.join("; ")
            ),
        });
    }
    let tool = built_program(root, TOOL_PACKAGE_DIR, &[], echo)?;
    let mut read = Vec::new();
    let mut named = Vec::new();
    for (place, game) in games.iter().enumerate() {
        let (game_read, game_named) = read_game(root, game, &tool, place, held, echo)?;
        read.push(game_read);
        named.extend(game_named);
    }
    Ok(GamePoint::Read { games: read, named })
}

/// What the coverage says when it is given no game, for the point of the games and for its dry
/// run alike.
pub const NO_GAME: &str = "no game is named: dev.crate_graph.game_workspaces is empty";

/// Why the game `game`, in the repository at `root`, cannot be read yet: its manifest is not in
/// the workspace.
fn missing(root: &Path, game: &str) -> Option<String> {
    (!root.join(game).join(crate::workspace::MANIFEST).is_file())
        .then(|| format!("the game `{game}` has no manifest in the workspace yet"))
}

/// Builds the package whose folder is `package`, relative to the root `root`, with `more`
/// arguments of Cargo, what it does said on `echo`: its one program.
fn built_program(
    root: &Path,
    package: &str,
    more: &[&str],
    echo: &mut dyn Write,
) -> Result<PathBuf> {
    let manifest = root.join(package).join(crate::workspace::MANIFEST);
    // Cargo says the manifest of an artifact by its canonical path.
    let manifest = manifest
        .canonicalize()
        .map_err(Error::io(action::RESOLVE, &manifest))?;
    say(echo, &format!("building {package}"))?;
    let mut command = cargo();
    command
        .current_dir(root)
        .args(BUILD_ARGUMENTS)
        .arg(&manifest)
        .args(more);
    let said = capture(&mut command)?;
    let mut programs = Vec::new();
    for line in said.lines().filter(|line| !line.trim().is_empty()) {
        let message = MESSAGES.parse(line)?;
        if let Some(artifact) = artifact_of(&message)?
            && Path::new(artifact.manifest) == manifest
            && let Some(program) = artifact.executable
        {
            programs.push(PathBuf::from(program));
        }
    }
    match programs.as_slice() {
        [program] => Ok(program.clone()),
        _ => Err(Error::Failed {
            message: format!(
                "the build of {package} gave {} programs where one was awaited",
                programs.len()
            ),
        }),
    }
}

/// The folder of the launch of the game at `place` in the list, in the temporary folder of the
/// system: never one a former check left, whose process had this number.
fn run_folder(place: usize) -> PathBuf {
    std::env::temp_dir().join(format!("{RUN_FOLDER_PREFIX}{}-{place}", std::process::id()))
}

/// The folder of a launch of a game: removed when dropped, whatever the end of the call.
struct RunFolder(PathBuf);

impl RunFolder {
    /// The folder of the launch of the game at `place`, made empty, with the folders of the
    /// launch in it.
    fn new(place: usize) -> Result<Self> {
        let run = Self(run_folder(place));
        if run.0.exists() {
            std::fs::remove_dir_all(&run.0).map_err(Error::io(action::REMOVE, &run.0))?;
        }
        let folders =
            std::iter::once(PROJECT_FOLDER).chain(USER_FOLDERS.iter().map(|(_, name)| *name));
        for name in folders {
            let folder = run.0.join(name);
            std::fs::create_dir_all(&folder).map_err(Error::io(action::CREATE, &folder))?;
        }
        Ok(run)
    }

    /// The arguments of the facade for the game and the tool alike: the project and the folders
    /// of the person, all in the folder of the launch.
    fn arguments(&self) -> Vec<OsString> {
        let mut arguments = vec![
            OsString::from(PROJECT_FLAG),
            self.0.join(PROJECT_FOLDER).into_os_string(),
        ];
        for (fact, name) in USER_FOLDERS {
            let mut argument =
                OsString::from(format!("{}={fact}=", t3dd_settings::file::FACT_FLAG));
            argument.push(self.0.join(name));
            arguments.push(argument);
        }
        arguments
    }

    /// Whether a game announced itself in the runtime folder of the launch: a file of
    /// announcement in one of its folders.
    fn announced(&self) -> bool {
        let Ok(folders) = std::fs::read_dir(self.0.join(RUNTIME_FOLDER)) else {
            return false;
        };
        folders.flatten().any(|folder| {
            std::fs::read_dir(folder.path()).is_ok_and(|files| {
                files.flatten().any(|file| {
                    file.path().extension()
                        == Some(std::ffi::OsStr::new(t3dd_base::JSON_EXTENSION_NAME))
                })
            })
        })
    }

    /// Removes the folder.
    fn remove(&self) {
        // A folder that cannot be removed fails the point of a game read (`read_game`); on a
        // failure already said, it is left to the cleaning of the temporary folder of the system.
        let _removed = std::fs::remove_dir_all(&self.0);
    }
}

impl Drop for RunFolder {
    fn drop(&mut self) {
        self.remove();
    }
}

/// A game launched by the check in a folder of its own: stopped, then its folder removed, when
/// dropped, whatever the end of the call.
struct GameRun {
    game: Child,
    // Dropped after the game is stopped.
    folder: RunFolder,
}

impl GameRun {
    /// Launches `program` with the arguments of `folder`, without a window, its error stream kept
    /// in the folder of the launch.
    fn launch(folder: RunFolder, program: &Path) -> Result<Self> {
        let kept = folder.0.join(GAME_ERRORS_FILE);
        let errors = std::fs::File::create(&kept).map_err(Error::io(action::CREATE, &kept))?;
        let mut command = Command::new(program);
        command
            .args(folder.arguments())
            .stdin(Stdio::null())
            .stdout(Stdio::null())
            .stderr(errors);
        let game = command.spawn().map_err(spawn_error(&command))?;
        Ok(Self { game, folder })
    }

    /// Why the game does not answer: it ended, with its status, or it did not answer within the
    /// wait; what it wrote on its error stream follows.
    fn silent(
        &self,
        game: &str,
        ended: Option<std::process::ExitStatus>,
        held: &SettingsCoverageSettings,
    ) -> Error {
        let kept = self.folder.0.join(GAME_ERRORS_FILE);
        let wrote = std::fs::read_to_string(&kept).unwrap_or_default();
        let why = match ended {
            Some(status) => {
                format!("the game `{game}` ended ({status}) before it answered the tool")
            }
            None => format!(
                "the game `{game}` did not answer the tool within {} ms \
                 (dev.settings_coverage.game_wait_ms)",
                held.game_wait_ms
            ),
        };
        Error::Failed {
            message: format!("{why}; it wrote: {}", wrote.trim()),
        }
    }

    /// Whether the game ended, its status if so; past `deadline`, why it does not answer.
    fn still_waited(
        &mut self,
        game: &str,
        program: &Path,
        deadline: Instant,
        held: &SettingsCoverageSettings,
    ) -> Result<()> {
        let ended = self
            .game
            .try_wait()
            .map_err(Error::io(action::WAIT_FOR, program))?;
        if ended.is_some() || Instant::now() >= deadline {
            return Err(self.silent(game, ended, held));
        }
        std::thread::sleep(held.game_look());
        Ok(())
    }
}

impl Drop for GameRun {
    fn drop(&mut self) {
        // A game already ended is only taken back.
        let _stopped = self.game.kill();
        let _ended = self.game.wait();
    }
}

/// Reads the game `game`, at `place` in the list, in the repository at `root`, through the tool
/// `tool`, the waits of `held`, what it does said on `echo`: built for development, launched in a
/// folder of its own, called by the tool until it answers, then stopped. What it gave, and the
/// constants its declarations name.
fn read_game(
    root: &Path,
    game: &str,
    tool: &Path,
    place: usize,
    held: &SettingsCoverageSettings,
    echo: &mut dyn Write,
) -> Result<(GameRead, Vec<NamedConstant>)> {
    let features = [FEATURES_OPTION, t3dd_project::DEVELOPMENT_FEATURE];
    let program = built_program(root, game, &features, echo)?;
    let folder = RunFolder::new(place)?;
    let arguments = folder.arguments();
    say(
        echo,
        &format!(
            "launching {game} without a window, then calling {COVERAGE_COMMAND} through the tool"
        ),
    )?;
    let mut run = GameRun::launch(folder, &program)?;
    let pid = run.game.id().to_string();
    let deadline = Instant::now() + held.game_wait();
    // The tool, a whole process, is called only once the game announced itself.
    while !run.folder.announced() {
        run.still_waited(game, &program, deadline, held)?;
    }
    let mut command = Command::new(tool);
    command
        .args(&arguments)
        .args([
            ATTACH_OPTION,
            &pid,
            CALL_WORD,
            COVERAGE_COMMAND,
            JSON_OPTION,
        ])
        .stdin(Stdio::null());
    let envelope = loop {
        let output = command.output().map_err(spawn_error(&command))?;
        let envelope: Value =
            serde_json::from_slice(&output.stdout).map_err(|_| Error::Failed {
                message: format!(
                    "the tool gave no envelope for {COVERAGE_COMMAND} on `{game}`: {}",
                    String::from_utf8_lossy(&output.stderr).trim()
                ),
            })?;
        if envelope[ERROR_FIELD][CODE_FIELD] != HOST_UNREACHABLE {
            if !output.status.success() {
                return Err(Error::Failed {
                    message: format!(
                        "{COVERAGE_COMMAND} on `{game}` failed: {} ({})",
                        envelope[ERROR_FIELD][MESSAGE_FIELD], envelope[ERROR_FIELD][CODE_FIELD]
                    ),
                });
            }
            break envelope;
        }
        run.still_waited(game, &program, deadline, held)?;
    };
    // Stopped, its folder removed, before the answer is read: a launch that leaves its folder
    // fails the point, nothing of a check staying on the machine.
    drop(run);
    let left = run_folder(place);
    if left.exists() {
        return Err(Error::Failed {
            message: format!(
                "the folder of the launch of `{game}` is left: {}",
                left.display()
            ),
        });
    }
    game_read(game, &envelope[RESULT_FIELD])
}

/// What the result `result` of `setting.coverage.check` on the game `game` gives: a declaration
/// incomplete fails the point, each named with what it lacks; a field missing, a constant named
/// that does not read, or no constant named at all — a game registers the sets of its hosts, whose
/// declarations name constants: none read is a result that lost them — fails it too.
fn game_read(game: &str, result: &Value) -> Result<(GameRead, Vec<NamedConstant>)> {
    let origin = format!("the result of {COVERAGE_COMMAND} on `{game}`");
    let shape = Shape::of(&origin);
    let settings = shape
        .field(result, SETTINGS_FIELD)?
        .as_u64()
        .ok_or_else(|| shape.error(&format!("number `{SETTINGS_FIELD}`")))?;
    let incomplete = shape.array(result, INCOMPLETE_FIELD)?;
    if !incomplete.is_empty() {
        let rows: Vec<String> = incomplete
            .iter()
            .map(|row| {
                format!(
                    "{}{}{}",
                    row[NAME_FIELD].as_str().unwrap_or_default(),
                    t3dd_base::CODE_SEPARATOR,
                    shape
                        .strings(row, LACKS_FIELD)
                        .unwrap_or_default()
                        .join(", ")
                )
            })
            .collect();
        return Err(Error::Failed {
            message: format!(
                "the game `{game}` declares {} settings incomplete: {}",
                rows.len(),
                rows.join("; ")
            ),
        });
    }
    let to_measure = shape.array(result, TO_MEASURE_FIELD)?.len();
    let named = shape
        .strings(result, NAMED_FIELD)?
        .into_iter()
        .map(|line| named_line(line, &origin))
        .collect::<Result<Vec<_>>>()?;
    if named.is_empty() {
        return Err(Error::Failed {
            message: format!(
                "{origin} names no constant: the declarations of the sets of a game name some"
            ),
        });
    }
    let read = GameRead {
        game: game.to_owned(),
        settings,
        to_measure,
        named: named.len(),
    };
    Ok((read, named))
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
/// writes it
/// (`001-socle-du-moteur-et-reglages/194-reglages-decision-019-2-reglages-amendement-19-suite-2.md`,
/// point 15).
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
    /// The constant the check of the set of a setting names: a bound
    /// (docs/specs/P1-coeur-du-moteur/001-socle-du-moteur-et-reglages/163-reglages-sommaire-et-validation.md,
    /// `194-reglages-decision-019-2-reglages-amendement-19-suite-2.md` point 46).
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
        .map(|line| named_line(line, &format!("the test {TEST_NAME}")))
        .collect::<Result<Vec<_>>>()
        .map(Some)
}

/// The constant named by the line `line`, `<setting> (<kind>) <- <path written>`, as `origin`
/// gave it: a line that does not read is an error, the join never passes over it.
fn named_line(line: &str, origin: &str) -> Result<NamedConstant> {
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
            "{origin} gave a constant named that does not read as `<setting> (<kind>) <- <path>`: \
             `{line}`"
        ),
    })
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
/// (`t3dd_reflect::pattern_syntax::MOST`) and read through the re-export at the root of its crate
/// (`t3dd_reflect::MOST`) is the same constant
/// (`docs/specs/P1-coeur-du-moteur/008-modules-et-compilation/amendements/015-ce-que-le-code-de-lt5-valeurs-en-dur-couverture-des-reglages.md`,
/// point 6 (d)); a path the declaration writes from within the crate (`crate::…`, a name it
/// imported) names no crate, and the setting the constant cites tells it apart.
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
/// (`named`, the texts of the declarations the test reads, the bounds the checks of the sets
/// name and the texts the games read give, and `every_set`, those of the declarations of every
/// set of every host once a game gives them; `001-socle-du-moteur-et-reglages/194-reglages-decision-019-2-reglages-amendement-19-suite-2.md`
/// points 15, 16 and 46, and `001-socle-du-moteur-et-reglages/195-reglages-decision-019-3-les-defauts-ou-un-fait.md` point 59
/// (c)); each other one as `<key> (<kind>) <- <path> (<file>:<line>)`, unverified while the
/// declarations of every set are not given, a failure once they are. A path that names two
/// constants listed, of one name, setting and kind in two modules, fails the point: it joins
/// neither (point 59 (c)).
pub fn constants_point(
    constants: &[crate::hardcoded::ListedConstant],
    named: &[NamedConstant],
    every_set: Option<&[NamedConstant]>,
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
    for named in named.iter().chain(every_set.unwrap_or_default()) {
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
    if every_set.is_some() && !unverified.is_empty() {
        return Err(Error::Failed {
            message: format!(
                "the declarations of every set are read, and {} constants of settings are named \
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
            "checked": point.read(),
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
        REPORT_POINT, TEST_POINT, announced, constants_point, declared_names, games_point,
        printed_lines, report_kept, report_of, test_selection, variables_point, write_report,
    };
    use crate::error::{Error, Result};
    use crate::test_support::{TemporaryDirectory, commit};

    /// A report not asked for is not written: nothing on the disk, its point said not run;
    /// asked for, it is the file written, its point passed.
    #[test]
    fn a_report_not_asked_for_leaves_nothing_on_the_disk() -> Result<()> {
        let outside = TemporaryDirectory::create("coverage-kept");
        outside.write(t3dd_project::IGNORE_FILE, "ignored/\n");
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
        let script = bench_runner::test_support::repository_root().join(CHECK_SCRIPT);
        let text = std::fs::read_to_string(&script)
            .map_err(Error::io(crate::words::action::READ, &script))?;
        let plain = test_selection("");
        let (workspace, target) = plain.split_at(plain.len() - 2);
        assert_eq!(target, [super::TEST_TARGET_OPTION, super::TEST_TARGET]);
        // The step leaves the tool out of the workspace (`left_out`), and says the command its
        // selection gives: the tests through cargo-nextest, which builds what `cargo test` builds.
        let left_out = format!("left_out={}", super::TOOL_PACKAGE);
        let shown = format!(
            "cargo nextest run --no-tests=warn {} $(cargo xtask call dev.features.list",
            workspace.join(" ")
        );
        assert!(
            text.lines().any(|line| line.trim() == left_out),
            "`{CHECK_SCRIPT}` has no line `{left_out}`"
        );
        assert!(
            text.lines()
                .any(|line| line.replace('\\', "").contains(&shown)),
            "`{CHECK_SCRIPT}` does not show `{shown}`"
        );
        assert!(
            text.lines()
                .any(|line| line.trim() == "set -- with_permitted_features tests_on_crates ;;"),
            "`{CHECK_SCRIPT}` does not run the tests on the selection of its crates"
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
    /// (`docs/specs/P1-coeur-du-moteur/008-modules-et-compilation/amendements/015-ce-que-le-code-de-lt5-valeurs-en-dur-couverture-des-reglages.md`,
    /// point 6 (d);
    /// `001-socle-du-moteur-et-reglages/194-reglages-decision-019-2-reglages-amendement-19-suite-2.md`,
    /// point 16).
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
        // A bound the check of its set names is joined as a bound
        // (`194-reglages-decision-019-2-reglages-amendement-19-suite-2.md` point 46).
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

    /// The constants of settings not joined are unverified while the declarations of every set
    /// are not given, whatever is on the disk; once they are, the constants they name are
    /// joined, and one left unjoined fails the join rather than pass in silence.
    #[test]
    fn the_join_fails_only_once_the_declarations_of_every_set_are_given() -> Result<()> {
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
        let point = point_of(root.path(), &["examples/game"])?;
        assert_eq!(
            constants_point(&both, &[], point.declarations_named())?,
            [
                "memory.budget_bytes (bound) <- t3dd_alloc::LEAST (crates/t3dd_alloc/src/lib.rs:3)",
                "memory.budget_bytes (bound) <- t3dd_alloc::MOST (crates/t3dd_alloc/src/lib.rs:3)",
            ]
        );
        // The declarations of every set given: one of the two named, the other one fails the
        // join.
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
        let none = point_of(root.path(), &[])?;
        assert_eq!(none.outcome(), NOT_RUN);
        assert!(none.said().contains("dev.crate_graph.game_workspaces"));
        let missing = point_of(root.path(), &["examples/a", "examples/b"])?;
        assert_eq!(missing.outcome(), NOT_RUN);
        assert!(missing.said().contains("examples/a") && missing.said().contains("examples/b"));
        Ok(())
    }

    /// The point of the games `games` in the repository at `root`, with the default waits, what
    /// it does said nowhere.
    fn point_of(root: &std::path::Path, games: &[&str]) -> Result<GamePoint> {
        let games: Vec<String> = games.iter().map(|game| (*game).to_owned()).collect();
        let held = crate::settings::SettingsCoverageSettings::default();
        games_point(root, &games, &held, &mut std::io::sink())
    }

    /// Until the game and the tool are in the workspace, the point is not run and says what is
    /// missing; a game that cannot be read while another one can fails it, before anything is
    /// built.
    #[test]
    fn the_game_point_says_what_is_missing() -> Result<()> {
        let root = TemporaryDirectory::create("coverage-game");
        let said = point_of(root.path(), &["examples/game"])?;
        assert!(matches!(&said, GamePoint::NotRun(reason) if reason.contains("examples/game")));
        root.write("examples/game/Cargo.toml", "");
        let said = point_of(root.path(), &["examples/game"])?;
        assert!(matches!(&said, GamePoint::NotRun(reason) if reason.contains("t3dd")));
        root.write("crates/t3dd_cli/src/main.rs", "");
        assert!(matches!(
            point_of(root.path(), &["examples/game", "examples/absent"]),
            Err(Error::Failed { message }) if message.contains("examples/absent")
        ));
        Ok(())
    }

    /// The result of `setting.coverage.check` on a game: its constants named read, a declaration
    /// incomplete, a field missing or a constant that does not read failing the point.
    #[test]
    fn the_result_of_a_game_is_read_or_fails_the_point() -> Result<()> {
        let whole = bench_runner::serde_json::json!({
            "settings": 2,
            "incomplete": [],
            "to_measure": ["a.b: bench/x"],
            "measured_without_machine": [],
            "named_constants": ["a.b (default) <- B_DEFAULT", "a.c (bound) <- t3dd_a::C_MOST"],
        });
        let (read, named) = super::game_read("examples/game", &whole)?;
        assert_eq!(
            read,
            super::GameRead {
                game: "examples/game".to_owned(),
                settings: 2,
                to_measure: 1,
                named: 2,
            }
        );
        assert_eq!(named[1].key, "a.c");
        assert_eq!(named[1].kind, "bound");
        assert_eq!(named[1].written, "t3dd_a::C_MOST");
        let mut incomplete = whole.clone();
        incomplete["incomplete"] =
            bench_runner::serde_json::json!([{ "name": "a.b", "lacks": ["unit", "description"] }]);
        assert!(matches!(
            super::game_read("examples/game", &incomplete),
            Err(Error::Failed { message }) if message.contains("a.b: unit, description")
        ));
        let mut unread = whole.clone();
        unread["named_constants"] = bench_runner::serde_json::json!(["B_DEFAULT"]);
        assert!(matches!(
            super::game_read("examples/game", &unread),
            Err(Error::Failed { message }) if message.contains("B_DEFAULT")
        ));
        let mut none_named = whole.clone();
        none_named["named_constants"] = bench_runner::serde_json::json!([]);
        assert!(matches!(
            super::game_read("examples/game", &none_named),
            Err(Error::Failed { message }) if message.contains("names no constant")
        ));
        let mut missing = whole;
        missing["settings"] = bench_runner::serde_json::Value::Null;
        assert!(matches!(
            super::game_read("examples/game", &missing),
            Err(Error::UnexpectedShape { expected, .. }) if expected.contains("settings")
        ));
        Ok(())
    }

    #[test]
    fn the_report_is_written_once_and_never_where_git_sees_it() -> Result<()> {
        let root = TemporaryDirectory::create("coverage-report");
        root.write(t3dd_project::IGNORE_FILE, "ignored/\n");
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
