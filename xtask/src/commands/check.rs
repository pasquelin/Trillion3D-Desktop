//! `dev.check.run`, the steps of `tools/check.sh`, and `dev.ignored_test.run`, one test kept
//! out of the plain run, run alone and proven run.
//!
//! `tools/check.sh` stays the one list of the steps (docs/specs/P1-coeur-du-moteur/008-modules-et-compilation/005-workspace-lot-outillage-p1.md §15.8, question
//! A1): `dev.check.run` runs it, reads where each step starts and ends from the lines it writes
//! (`== <step>`, then `== <step>: passed` or `FAILED`), and answers one entry per step. The
//! script calls `dev.ignored_test.run` for the tests it runs alone (`004-ce-que-le-code-de-lt1-ecrit-en-plus-listes-du-mainteneur.md`, point 5): a
//! test renamed would otherwise leave its step passing with nothing run.

use std::collections::VecDeque;
use std::ffi::OsStr;
use std::io::{self, BufRead, BufReader, Write};
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::time::{Duration, Instant};

use t3dd_command::{CommandError, codes, command_args, command_result, command_set};

use crate::error::{Error, FailureOutput, Result};
use crate::process;
use crate::words::action;

/// The script of the checks, relative to the root of the repository.
pub const CHECK_SCRIPT: &str = "tools/check.sh";

/// What starts a line of the script that marks a step.
const STEP_MARK: &str = "== ";

/// What ends the line of a step that passed.
const PASSED_MARK: &str = ": passed";

/// What ends the line of a step that failed.
const FAILED_MARK: &str = ": FAILED";

/// What ends the line of a step the check of a lot left out: the change concerns nothing it checks.
const SKIPPED_MARK: &str = ": skipped";

/// The option of the script that makes its run the check of a lot.
const LOT_OPTION: &str = "--lot";

/// The option of the script that names the commit the check of a lot reads the change from.
const BASE_OPTION: &str = "--base";

/// Fixed (format): the exit status of the script for a command line it does not understand (an
/// unknown step), its own, written by its line `usage_status=`.
const SCRIPT_USAGE_STATUS: u8 = 2;

/// The value of the setting `dev.check.shell` that asks the tool to find the shell itself: the
/// first [`SHELL_PROGRAM`] of the `PATH`. Its default (docs/specs/P1-coeur-du-moteur/008-modules-et-compilation/001-workspace-sommaire-et-validation.md, `013-ce-que-le-code-de-lt3-commandes-dev-precise.md`,
/// point 10), which the declaration of the setting names (`crate::settings::CheckSettings`).
pub const SHELL_AUTO: &str = "auto";

/// The program that runs the script, on every system: the script is bash, and a system that
/// does not run it by its first line (Windows) runs it through this program, as the continuous
/// integration does.
const SHELL_PROGRAM: &str = "bash";

/// The folders of Windows that hold the launcher of its Linux subsystem, named `bash.exe` too:
/// it runs the script in another system, never the bash of Git. The system folder, the view of
/// it a program of 32 bits has, and the folder of the aliases of applications. Compared without
/// case, as the name of the launcher is, without its extension.
const SUBSYSTEM_LAUNCHER_FOLDERS: &[&str] = &["system32", "sysnative", "windowsapps"];

/// What starts the line of the script that lists its default steps, between quotes.
const DEFAULT_STEPS_LINE: &str = "default_steps=\"";

/// What starts the line of the script that lists the steps of the check of a lot, between quotes.
const LOT_STEPS_LINE: &str = "lot_steps=\"";

/// What starts the words the script takes in the place of a step: its options, and its help.
const SCRIPT_OPTION_MARK: char = '-';

/// The word of the script that writes its help in the place of a step.
const SCRIPT_HELP_WORD: &str = "help";

/// What `cargo test` writes when exactly one test passed: the proof that the test asked for
/// ran.
const ONE_PASSED: &str = "test result: ok. 1 passed";

/// What `cargo test` writes before it runs exactly one test: the test was built and found.
const ONE_RUNNING: &str = "running 1 test";

/// The option of Cargo that selects one package.
const PACKAGE_OPTION: &str = "--package";

/// What one run of an ignored test gave.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct IgnoredTestRun {
    /// Whether the test was built, found and run.
    pub ran: bool,
    /// Whether it ran and passed.
    pub passed: bool,
    /// The lines Cargo and the test wrote, when they were asked to be kept.
    pub lines: Vec<String>,
}

/// The arguments of `dev.check.run`.
#[command_args]
#[reflect(name = "dev.check_run_args", default)]
#[derive(Clone, Debug, Default, PartialEq)]
pub struct CheckRunArgs {
    /// The steps, in their order; when empty, the default steps of `tools/check.sh`, or those of
    /// the check of a lot.
    pub steps: Vec<String>,
    /// The last lines of each step kept in its entry (the setting `dev.check.tail_lines`): the
    /// value of the project, or the default of the setting, when absent.
    #[reflect(unit = "count(lines)")]
    pub tail_lines: Option<u32>,
    /// The bash that runs the script (the setting `dev.check.shell`): `auto`, the first `bash`
    /// of the `PATH`, found by the tool and run by its whole path; a name without a folder,
    /// looked for the same way; or the path of a program. The value of the project, or the
    /// default of the setting, when absent.
    pub shell: Option<String>,
    /// Whether the run is the check of a lot (`tools/check.sh --lot`): the tests of the crates the
    /// change touches, the crates that depend on them compiled and analysed only; a step that
    /// checks none of them is skipped.
    pub lot: bool,
    /// The commit the check of a lot reads the change from (`--base`); when absent, the default
    /// of `dev.changed_crates.list`. Makes the run the check of a lot.
    pub base: Option<String>,
}

impl CheckRunArgs {
    /// The options of the script these arguments give, before the steps.
    fn script_options(&self) -> Vec<String> {
        match &self.base {
            Some(base) => vec![BASE_OPTION.to_owned(), base.clone()],
            None if self.lot => vec![LOT_OPTION.to_owned()],
            None => Vec::new(),
        }
    }

    /// What starts the line of the script that lists the steps of a run that names none.
    fn listed_on(&self) -> &'static str {
        if self.lot || self.base.is_some() {
            LOT_STEPS_LINE
        } else {
            DEFAULT_STEPS_LINE
        }
    }

    /// The settings of the run these arguments and the project of the repository at `root`
    /// give: the bash, and the lines kept of each step.
    fn settings(
        &self,
        root: &Path,
    ) -> std::result::Result<crate::settings::CheckSettings, CommandError> {
        let mut session = crate::settings::Session::new();
        session.give(crate::settings::CheckSettings::SHELL, self.shell.clone());
        session.give(crate::settings::CheckSettings::TAIL_LINES, self.tail_lines);
        Ok(crate::settings::resolve(root, &session)?.set())
    }
}

/// One step that ran.
#[command_result]
#[reflect(name = "dev.check_step", default)]
#[derive(Clone, Debug, Default, PartialEq)]
pub struct StepEntry {
    /// The step.
    #[reflect(trusted)]
    pub name: String,
    /// Whether it passed; a step skipped passed.
    pub passed: bool,
    /// Whether the check of a lot left it out: the change concerns nothing it checks.
    pub skipped: bool,
    /// How long it took, in milliseconds.
    #[reflect(unit = "ms")]
    pub milliseconds: u32,
    /// The end of what it wrote.
    #[reflect(untrusted)]
    pub log_tail: String,
}

/// What `dev.check.run` found.
#[command_result]
#[reflect(name = "dev.check_run", default)]
#[derive(Clone, Debug, Default, PartialEq)]
pub struct CheckRunReport {
    /// Each step that ran, in its order.
    pub steps: Vec<StepEntry>,
    /// Whether every step passed.
    pub passed: bool,
}

/// The arguments of `dev.ignored_test.run`.
#[command_args]
#[reflect(name = "dev.ignored_test_args", default)]
#[derive(Clone, Debug, Default, PartialEq)]
pub struct IgnoredTestArgs {
    /// The package of the test.
    pub package: String,
    /// The whole path of the test, as `cargo test` names it.
    pub test: String,
    /// More arguments for `cargo test`, before `--`: a target, features.
    pub cargo_args: Vec<String>,
}

/// What `dev.ignored_test.run` found.
#[command_result]
#[reflect(name = "dev.ignored_test", default)]
#[derive(Clone, Debug, Default, PartialEq)]
pub struct IgnoredTestReport {
    /// Whether the test ran, and passed.
    pub passed: bool,
}

/// Where a step is in the lines of the script.
struct Step {
    name: String,
    started: Instant,
    tail: VecDeque<String>,
}

/// Reads the lines of the script, echoes each on `echo`, and answers the steps that ended, in
/// their order; `done` hears of each as it ends, with how long it took. `tail_lines` lines of
/// each step are kept.
pub fn read_steps(
    lines: impl BufRead,
    tail_lines: usize,
    echo: &mut dyn Write,
    done: &mut dyn FnMut(&StepEntry),
) -> Result<Vec<StepEntry>> {
    let mut steps = Vec::new();
    let mut current: Option<Step> = None;
    for line in process::output_lines(lines) {
        let line = line.map_err(Error::io(action::READ, "the lines of the checks"))?;
        let _echoed = writeln!(echo, "{line}").is_ok();
        let mark = line.strip_prefix(STEP_MARK);
        // Each end of a step: its mark, whether the step passed, whether it was skipped.
        let ended = mark.and_then(|rest| {
            [
                (PASSED_MARK, true, false),
                (SKIPPED_MARK, true, true),
                (FAILED_MARK, false, false),
            ]
            .into_iter()
            .find_map(|(end, passed, skipped)| {
                rest.strip_suffix(end).map(|name| (name, passed, skipped))
            })
        });
        match (mark, ended, current.as_mut()) {
            (_, Some((name, passed, skipped)), Some(step)) if step.name == name => {
                let entry = StepEntry {
                    name: name.to_owned(),
                    passed,
                    skipped,
                    milliseconds: milliseconds(step.started.elapsed()),
                    log_tail: Vec::from(std::mem::take(&mut step.tail)).join("\n"),
                };
                done(&entry);
                steps.push(entry);
                current = None;
            }
            (Some(name), None, _) if !name.is_empty() && !name.contains(' ') => {
                // Grown line by line: `tail_lines` is the caller's, never a size to reserve.
                current = Some(Step {
                    name: name.to_owned(),
                    started: Instant::now(),
                    tail: VecDeque::new(),
                });
            }
            (_, _, Some(step)) => {
                if step.tail.len() == tail_lines {
                    step.tail.pop_front();
                }
                if tail_lines > 0 {
                    step.tail.push_back(line);
                }
            }
            _ => {}
        }
    }
    Ok(steps)
}

/// A duration in whole milliseconds.
fn milliseconds(duration: Duration) -> u32 {
    t3dd_base::saturated_u32_of_u128(duration.as_millis())
}

/// Runs `command` with its two streams into one, read line by line by `read`; gives what
/// `read` answered and the status of the command.
pub fn run_merged<T>(
    command: &mut Command,
    read: impl FnOnce(BufReader<io::PipeReader>) -> Result<T>,
) -> Result<(T, std::process::ExitStatus)> {
    let (reader, writer) = io::pipe().map_err(Error::io(action::OPEN_PIPE, "a command"))?;
    let second = writer
        .try_clone()
        .map_err(Error::io(action::OPEN_PIPE, "a command"))?;
    let mut child = command
        .stdin(Stdio::null())
        .stdout(writer)
        .stderr(second)
        .spawn()
        .map_err(process::spawn_error(command))?;
    // The ends the child holds are its own now: closed here, the reading ends with it.
    command.stdout(Stdio::null()).stderr(Stdio::null());
    let read = read(BufReader::new(reader));
    let status = child
        .wait()
        .map_err(Error::io(action::WAIT_FOR, process::describe(command)))?;
    Ok((read?, status))
}

/// Refuses, among the steps `asked`, a word the script takes in the place of a step (an option,
/// its help): it would run no step. The call and its dry run refuse the same words.
pub fn refuse_script_words(asked: &[String]) -> Result<()> {
    match asked
        .iter()
        .find(|word| word.starts_with(SCRIPT_OPTION_MARK) || *word == SCRIPT_HELP_WORD)
    {
        Some(word) => Err(Error::Usage(format!(
            "`{word}` is not a step of `{CHECK_SCRIPT}`: `{CHECK_SCRIPT} --help` lists them"
        ))),
        None => Ok(()),
    }
}

/// The steps a run of the script of the repository at `root` takes: those `asked`, or, when none
/// is, those the script lists on its line that starts with `listed_on` ([`refuse_script_words`]
/// first).
pub fn steps_to_run(root: &Path, asked: &[String], listed_on: &str) -> Result<Vec<String>> {
    refuse_script_words(asked)?;
    if !asked.is_empty() {
        return Ok(asked.to_vec());
    }
    let script = root.join(CHECK_SCRIPT);
    let text = std::fs::read_to_string(&script).map_err(Error::io(action::READ, &script))?;
    listed_steps(&text, listed_on).ok_or_else(|| Error::Failed {
        message: format!("`{CHECK_SCRIPT}` lists no steps (`{listed_on}…\"`)"),
    })
}

/// The steps of the call `args` ([`steps_to_run`]), as the command answers their errors: a word
/// that is not a step is an argument refused; a script that cannot be read, or lists no steps,
/// comes before any work, `command.internal`, never a step that failed.
pub fn planned_steps(
    root: &Path,
    args: &CheckRunArgs,
) -> std::result::Result<Vec<String>, CommandError> {
    steps_to_run(root, &args.steps, args.listed_on())
        .map_err(|error| crate::commands::command_error(&error, codes::INTERNAL))
}

/// The steps the text of the script lists between quotes, on its line that starts with `start`.
fn listed_steps(script: &str, start: &str) -> Option<Vec<String>> {
    let listed = script.lines().find_map(|line| line.strip_prefix(start))?;
    let (listed, _) = listed.split_once('"')?;
    let steps: Vec<String> = listed.split_whitespace().map(str::to_owned).collect();
    (!steps.is_empty()).then_some(steps)
}

/// What a run of the script gave.
pub struct ScriptRun {
    /// Each step that ended, in its order.
    pub steps: Vec<StepEntry>,
    /// Whether the script itself ended well: a script stopped in the middle of a step, by a
    /// signal or by the system, did not, whatever its steps said before.
    pub succeeded: bool,
}

/// What the setting `shell` names, read without the `PATH`.
#[derive(Debug, PartialEq, Eq)]
pub enum ShellSetting {
    /// A program to look for in the folders of the `PATH`, by this file name: [`SHELL_AUTO`]
    /// (the [`SHELL_PROGRAM`] of the system), or a name without a folder.
    Search(String),
    /// A program named by its path.
    Path(PathBuf),
}

/// Reads the setting `shell` and refuses, before anything runs, what it cannot be: an empty
/// value, or the launcher of the Linux subsystem of Windows named by its path. The call and its
/// dry run read it so; only the call then looks at the `PATH` ([`script_shell`]).
pub fn shell_setting(shell: &str) -> Result<ShellSetting> {
    if shell.is_empty() {
        return Err(Error::Usage(format!(
            "`shell` is `{SHELL_AUTO}`, the name of a bash, or its path; never empty"
        )));
    }
    if shell == SHELL_AUTO {
        return Ok(ShellSetting::Search(format!(
            "{SHELL_PROGRAM}{}",
            std::env::consts::EXE_SUFFIX
        )));
    }
    if !shell.contains(std::path::is_separator) {
        // A name without a folder is looked for as `auto` is: Windows, left to search, would
        // look in its own folder first.
        let named = Path::new(shell);
        return Ok(ShellSetting::Search(if named.extension().is_some() {
            shell.to_owned()
        } else {
            format!("{shell}{}", std::env::consts::EXE_SUFFIX)
        }));
    }
    let program = PathBuf::from(shell);
    if is_subsystem_launcher(&program) {
        return Err(Error::Usage(format!(
            "`{shell}` is the launcher of the Linux subsystem of Windows, not a bash that runs \
             `{CHECK_SCRIPT}` here: install Git Bash, or name its bash with the setting \
             `dev.check.shell` (the argument `shell`)"
        )));
    }
    Ok(ShellSetting::Path(program))
}

/// The program that runs the script, as the setting `shell` says ([`shell_setting`]): a program
/// named by its path, or the first program of its name in the folders of `path` (the `PATH` of
/// the tool), found here rather than by the system and run by its whole path. The launcher of
/// the Linux subsystem of Windows is skipped in that search; no other program found is a
/// refusal (`shell_missing`), which says whether the launcher was seen.
pub fn script_shell(shell: &str, path: Option<&OsStr>) -> Result<PathBuf> {
    match shell_setting(shell)? {
        ShellSetting::Path(program) => Ok(program),
        ShellSetting::Search(file_name) => {
            let found = path
                .map(|path| programs_on_path(path, &file_name))
                .unwrap_or_default();
            let launcher_seen = found.iter().any(|program| is_subsystem_launcher(program));
            found
                .into_iter()
                .find(|program| !is_subsystem_launcher(program))
                .ok_or(Error::ShellMissing {
                    file_name,
                    launcher_seen,
                })
        }
    }
}

// Every file named `file_name` in the folders of `path`, in their order: the one search of a
// program in the path of the system, written once in `t3dd_process_transport`
// (docs/specs/P1-coeur-du-moteur/001-socle-du-moteur-et-reglages/001-core-sommaire-et-validation.md).
pub(crate) use t3dd_process_transport::programs_on_path;

/// Whether `program` is the `bash` of a folder of [`SUBSYSTEM_LAUNCHER_FOLDERS`]: its name
/// without its extension and its folder, both compared without case.
fn is_subsystem_launcher(program: &Path) -> bool {
    let named = |name: Option<&OsStr>, expected: &str| {
        name.and_then(OsStr::to_str)
            .is_some_and(|name| name.eq_ignore_ascii_case(expected))
    };
    let folder = program.parent().and_then(Path::file_name);
    named(program.file_stem(), SHELL_PROGRAM)
        && SUBSYSTEM_LAUNCHER_FOLDERS
            .iter()
            .any(|expected| named(folder, expected))
}

/// Runs the steps `steps` of the script of the repository at `root`, through `shell`
/// ([`script_shell`]).
pub fn run_steps(
    root: &Path,
    shell: &Path,
    options: &[String],
    steps: &[String],
    tail_lines: usize,
    echo: &mut dyn Write,
    done: &mut dyn FnMut(&StepEntry),
) -> Result<ScriptRun> {
    let mut command = Command::new(shell);
    command
        .arg(CHECK_SCRIPT)
        .args(options)
        .args(steps)
        .current_dir(root);
    let (entries, status) = run_merged(&mut command, |lines| {
        read_steps(lines, tail_lines, echo, done)
    })
    .map_err(|error| match error {
        // The shell itself is not there, or is no program: it is the shell that is missing.
        // Any other failure to start it (no process, no memory, no file left) is of the system.
        Error::Spawn { program, source } if cannot_run(&source) => {
            Error::ShellNotStarted { program, source }
        }
        other => other,
    })?;
    if status.code() == Some(i32::from(SCRIPT_USAGE_STATUS)) {
        return Err(Error::Usage(format!(
            "`{CHECK_SCRIPT}` does not understand the steps {}: `{CHECK_SCRIPT} --help` lists them",
            steps.join(", ")
        )));
    }
    if entries.is_empty() && !status.success() {
        return Err(process::failure(
            &command,
            status,
            FailureOutput::Captured(String::new()),
        ));
    }
    Ok(ScriptRun {
        steps: entries,
        succeeded: status.success(),
    })
}

/// The code of an answer whose steps were not all read, for `error`: a shell the system could not
/// start ran no step, so none failed.
fn failure_code(error: &Error) -> t3dd_base::ErrorCode {
    if matches!(error, Error::Spawn { .. }) {
        codes::INTERNAL
    } else {
        commands::STEP_FAILED
    }
}

/// Fixed (standard): the errors of the system for a file that is no program it runs: `ENOEXEC` of
/// the systems of the Unix family; `ERROR_BAD_EXE_FORMAT` and `ERROR_EXE_MACHINE_TYPE_MISMATCH` of
/// Windows, which answers the second for a file too short to be a program.
const NOT_A_PROGRAM: &[i32] = if cfg!(windows) { &[193, 216] } else { &[8] };

/// Whether `error`, met starting a program, is of the program itself: it is not there, or the
/// system does not run it.
fn cannot_run(error: &io::Error) -> bool {
    matches!(
        error.kind(),
        io::ErrorKind::NotFound | io::ErrorKind::PermissionDenied | io::ErrorKind::NotADirectory
    ) || error
        .raw_os_error()
        .is_some_and(|code| NOT_A_PROGRAM.contains(&code))
}

/// Runs the ignored test `test` of the package `package` alone, with the arguments of Cargo
/// `cargo_args`, what it writes echoed on `echo`: whether it ran and passed. A test that does
/// not exist, or was renamed, did not run.
pub fn run_ignored_test(
    root: &Path,
    arguments: &IgnoredTestArgs,
    test_arguments: &[&str],
    keep: bool,
    echo: &mut dyn Write,
) -> Result<IgnoredTestRun> {
    let selection: Vec<String> = [PACKAGE_OPTION, &arguments.package]
        .into_iter()
        .map(str::to_owned)
        .chain(arguments.cargo_args.iter().cloned())
        .collect();
    run_ignored(
        root,
        &selection,
        &arguments.test,
        test_arguments,
        keep,
        echo,
    )
}

/// Runs the ignored test `test` alone, among the packages and targets the arguments of Cargo
/// `cargo_args` select, the arguments of the test `test_arguments` after it, what it writes
/// echoed on `echo`, and kept when `keep`: whether it ran and passed. A test that does not
/// exist, or was renamed, did not run.
pub fn run_ignored(
    root: &Path,
    cargo_args: &[String],
    test: &str,
    test_arguments: &[&str],
    keep: bool,
    echo: &mut dyn Write,
) -> Result<IgnoredTestRun> {
    let mut command = process::cargo();
    command
        .current_dir(root)
        .args(["test", "--locked"])
        .args(cargo_args)
        .args(["--", "--ignored", "--exact", test])
        .args(test_arguments);
    let (run, status) = run_merged(&mut command, |lines| {
        let mut run = IgnoredTestRun::default();
        for line in process::output_lines(lines) {
            let line = line.map_err(Error::io(action::READ, "the lines of the test"))?;
            run.ran |= line.starts_with(ONE_RUNNING);
            run.passed |= line.starts_with(ONE_PASSED);
            let _echoed = writeln!(echo, "{line}").is_ok();
            if keep {
                run.lines.push(line);
            }
        }
        Ok(run)
    })?;
    Ok(IgnoredTestRun {
        passed: run.passed && status.success(),
        ..run
    })
}

/// The commands of the checks.
#[command_set]
pub mod commands {
    use std::io;

    use t3dd_command::{CommandError, ControlCtx, HandlerResult, ObserveCtx, Plan};

    use super::{
        CheckRunArgs, CheckRunReport, IgnoredTestArgs, IgnoredTestReport, failure_code,
        planned_steps, run_ignored_test, run_steps, script_shell, shell_setting,
    };
    use crate::commands::events::{self, topics};
    use crate::commands::{command_error, start_root};
    use crate::error::Error;
    use crate::settings::PROJECT_FILE_INVALID;

    t3dd_base::error_code!(
        /// A step of the checks failed: the result says which.
        pub STEP_FAILED = "dev.check.step_failed"
    );
    t3dd_base::error_code!(
        /// The test asked for did not run, or failed.
        pub NOT_RUN = "dev.ignored_test.not_run"
    );

    /// Run steps of `tools/check.sh` and answer one entry per step.
    ///
    /// `tools/check.sh` is the one list of the steps; without `steps`, it runs its default
    /// ones, or those of the check of a lot (`lot`, `base`). Each entry: the step, whether it
    /// passed, how long it took, the end of what it wrote. Each step that ends is the event
    /// `dev.check.step_done`. Fails with
    /// `dev.check.step_failed` when a step fails or the script ends badly; a step the script
    /// does not know, or a word it takes for an option or its help, is refused. The script
    /// runs through the bash `shell` names (`auto`: the first of the `PATH`); the launcher of
    /// the Linux subsystem of Windows is skipped on the `PATH` and refused when named. No bash
    /// found is a refusal (`shell_missing`), never a step that failed.
    #[command(name = "dev.check.run", effect = control, phase = immediate, scope = global,
              idempotent, errors(STEP_FAILED, PROJECT_FILE_INVALID),
              example(args = r#"{"steps": ["fmt", "crate-graph"]}"#))]
    pub fn run(
        args: &CheckRunArgs,
        result: &mut CheckRunReport,
        ctx: &mut ControlCtx<'_>,
    ) -> HandlerResult {
        let invocation = ctx.site().invocation();
        let registry = ctx.registry();
        let root = start_root()?;
        let steps = planned_steps(&root, args)?;
        let settings = args.settings(&root)?;
        let shell = script_shell(&settings.shell, std::env::var_os("PATH").as_deref())
            .map_err(|error| command_error(&error, STEP_FAILED))?;
        let total = events::word(steps.len());
        let mut rank = 0;
        let tail = crate::settings::count_of(settings.tail_lines);
        let run = run_steps(
            &root,
            &shell,
            &args.script_options(),
            &steps,
            tail,
            &mut io::stderr(),
            &mut |step| {
                rank += 1;
                events::announce(
                    registry,
                    invocation,
                    &topics::STEP_DONE,
                    [
                        rank,
                        total,
                        u64::from(step.passed),
                        u64::from(step.milliseconds),
                    ],
                );
            },
        )
        .map_err(|error| command_error(&error, failure_code(&error)))?;
        // Every step asked ran and passed, and the script ended well.
        result.passed = run.succeeded
            && run.steps.len() == steps.len()
            && run.steps.iter().all(|step| step.passed);
        result.steps = run.steps;
        if result.passed {
            Ok(t3dd_command::Applied::Done)
        } else {
            Err(CommandError::new(
                STEP_FAILED,
                t3dd_base::message!("a step of the checks failed"; hint = "the result names each step and how it ended"),
            ))
        }
    }

    /// What `dev.check.run` would do.
    #[plan]
    pub fn run_plan(args: &CheckRunArgs, _ctx: &ObserveCtx<'_>) -> Result<Plan, CommandError> {
        // The steps as the call reads them: the script read for its defaults, a word that is
        // not a step refused, an unreadable script `internal`.
        let root = start_root()?;
        let steps = planned_steps(&root, args)?;
        shell_setting(&args.settings(&root)?.shell)
            .map_err(|error| command_error(&error, STEP_FAILED))?;
        let of_a_lot = if args.script_options().is_empty() {
            ""
        } else {
            ", the check of a lot: the tests of the crates the change touches, the crates that depend \
             on them compiled only"
        };
        Ok(Plan {
            summary: format!(
                "runs the steps {} of tools/check.sh{of_a_lot}",
                steps.join(", ")
            ),
            ..Plan::default()
        })
    }

    /// Run one ignored test alone, and fail unless it ran and passed.
    ///
    /// `cargo test --package <package> --locked <cargo_args> -- --ignored --exact <test>`,
    /// what it writes on standard error as it comes; fails with `dev.ignored_test.not_run`
    /// unless exactly that one test ran and passed: a test renamed would otherwise leave its
    /// step passing with nothing run.
    #[command(name = "dev.ignored_test.run", effect = control, phase = immediate,
              scope = global, idempotent, errors(NOT_RUN),
              example(args = r#"{"package": "xtask", "test": "features::tests::web_target_refuses_what_fails_on_the_web"}"#))]
    pub fn run_ignored(
        args: &IgnoredTestArgs,
        result: &mut IgnoredTestReport,
        _ctx: &mut ControlCtx<'_>,
    ) -> HandlerResult {
        refuse_unnamed(args)?;
        let root = start_root()?;
        result.passed = run_ignored_test(&root, args, &[], false, &mut io::stderr())
            .map_err(|error| command_error(&error, NOT_RUN))?
            .passed;
        if result.passed {
            Ok(t3dd_command::Applied::Done)
        } else {
            Err(CommandError::new(
                NOT_RUN,
                t3dd_base::message!("the test did not run, or failed"; hint = "a test renamed is not found by its whole path"),
            ))
        }
    }

    /// Refuses a test whose package or whole path is not named: what the call and its dry run
    /// refuse alike.
    fn refuse_unnamed(args: &IgnoredTestArgs) -> Result<(), CommandError> {
        if args.package.is_empty() || args.test.is_empty() {
            return Err(command_error(
                &Error::Usage("`package` and `test` must be given".to_owned()),
                NOT_RUN,
            ));
        }
        Ok(())
    }

    /// What `dev.ignored_test.run` would do.
    #[plan]
    pub fn run_ignored_plan(
        args: &IgnoredTestArgs,
        _ctx: &ObserveCtx<'_>,
    ) -> Result<Plan, CommandError> {
        refuse_unnamed(args)?;
        Ok(Plan {
            summary: format!(
                "runs the test {} of {} alone with `cargo test`",
                args.test, args.package
            ),
            ..Plan::default()
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// What opens the line of the script that writes its status for a command line it does not
    /// understand.
    const SCRIPT_USAGE_LINE: &str = "usage_status=";

    /// What starts the line of the script that lists the steps run only when named.
    const ON_DEMAND_STEPS_LINE: &str = "on_demand_steps=\"";

    /// The two tables of the steps of the manual are the two lists of the script, in their
    /// order: a step added, removed or renamed on one side alone fails.
    #[test]
    fn the_manual_lists_the_steps_of_the_script() -> Result<()> {
        let script = bench_runner::test_support::repository_root().join(CHECK_SCRIPT);
        let text = std::fs::read_to_string(&script).map_err(Error::io(action::READ, &script))?;
        for (start, heading) in [
            (DEFAULT_STEPS_LINE, "| Step | What it checks | Command |"),
            (
                ON_DEMAND_STEPS_LINE,
                "| Step | What it checks | Why it is left out |",
            ),
        ] {
            let written: Vec<String> = crate::test_support::manual_table(heading)?
                .iter()
                .filter_map(|row| row.first())
                .map(|step| step.trim_matches('`').to_owned())
                .collect();
            assert_eq!(
                Some(written),
                super::listed_steps(&text, start),
                "{heading}"
            );
        }
        Ok(())
    }

    /// The status the tool reads for a command line the script does not understand is the one
    /// the script writes.
    #[test]
    fn the_usage_status_is_the_one_the_script_writes() -> Result<()> {
        let script = bench_runner::test_support::repository_root().join(CHECK_SCRIPT);
        let text = std::fs::read_to_string(&script).map_err(Error::io(action::READ, &script))?;
        let written = text
            .lines()
            .find_map(|line| line.strip_prefix(SCRIPT_USAGE_LINE))
            .and_then(|status| status.trim().parse::<u8>().ok());
        assert_eq!(written, Some(SCRIPT_USAGE_STATUS));
        Ok(())
    }

    /// Runs the step `step` of the script of the repository, copied in a folder of its own with the
    /// sources `sources`, the functions `functions` standing for the programs it calls: what it
    /// gave, and the names left in its temporary folder.
    fn step_with(
        step: &str,
        sources: &[(&str, &str)],
        functions: &str,
    ) -> Result<(std::process::Output, Vec<String>)> {
        script_with(&[step], sources, functions)
    }

    /// [`step_with`], for the words `arguments` of the command line.
    fn script_with(
        arguments: &[&str],
        sources: &[(&str, &str)],
        functions: &str,
    ) -> Result<(std::process::Output, Vec<String>)> {
        let script = bench_runner::test_support::repository_root().join(CHECK_SCRIPT);
        let text = std::fs::read_to_string(&script).map_err(Error::io(action::READ, &script))?;
        let folder = crate::test_support::TemporaryDirectory::create("check-step");
        folder.write(CHECK_SCRIPT, &text);
        folder.write("functions.sh", functions);
        folder.write("temporary/kept", "");
        for (file, text) in sources {
            folder.write(file, text);
        }
        let temporary = folder.path().join("temporary");
        let mut command = std::process::Command::new(shell()?);
        command
            .arg(folder.path().join(CHECK_SCRIPT))
            .args(arguments)
            .env("BASH_ENV", folder.path().join("functions.sh"))
            .env("TMPDIR", &temporary)
            .stdin(std::process::Stdio::null());
        let output = command.output().map_err(process::spawn_error(&command))?;
        let left = std::fs::read_dir(&temporary)
            .map_err(Error::io(action::READ_DIRECTORY, &temporary))?
            .map(|entry| entry.map(|entry| entry.file_name().to_string_lossy().into_owned()))
            .collect::<io::Result<_>>()
            .map_err(Error::io(action::READ_DIRECTORY, &temporary))?;
        Ok((output, left))
    }

    /// `cargo-deny` is asked of Cargo, which finds it outside the `PATH`: missing for Cargo, the
    /// step fails with the command that installs it; found by Cargo alone, it runs.
    #[test]
    fn the_step_deny_asks_cargo_for_cargo_deny() -> Result<()> {
        let outside = "command() { return 1; }\n";
        let (found, _) = step_with(
            "deny",
            &[],
            &format!("{outside}cargo() {{ echo \"ran $*\"; }}\n"),
        )?;
        let said = String::from_utf8_lossy(&found.stdout);
        assert!(found.status.success(), "{found:?}");
        assert!(said.contains("ran deny check bans licenses sources"));
        let (missing, _) = step_with("deny", &[], "cargo() { return 101; }\n")?;
        assert!(!missing.status.success());
        assert!(String::from_utf8_lossy(&missing.stderr).contains("cargo install cargo-deny"));
        Ok(())
    }

    /// The check of a lot is asked of the script by its options, before the steps; a base makes
    /// the run one, and without a step it takes the steps the script lists for it.
    #[test]
    fn the_check_of_a_lot_is_asked_by_the_options_of_the_script() -> Result<()> {
        let args = |lot, base: Option<&str>| CheckRunArgs {
            lot,
            base: base.map(str::to_owned),
            ..CheckRunArgs::default()
        };
        assert!(args(false, None).script_options().is_empty());
        assert_eq!(args(true, None).script_options(), [LOT_OPTION]);
        assert_eq!(
            args(false, Some("abc")).script_options(),
            [BASE_OPTION, "abc"]
        );
        let root = bench_runner::test_support::repository_root();
        let steps = |args: &CheckRunArgs| steps_to_run(root, &[], args.listed_on());
        let full = steps(&args(false, None))?;
        let of_a_lot = steps(&args(true, None))?;
        assert_eq!(steps(&args(false, Some("abc")))?, of_a_lot);
        assert!(of_a_lot.len() < full.len());
        assert!(of_a_lot.iter().all(|step| full.contains(step)));
        Ok(())
    }

    /// The functions that stand for Cargo when it seals the test shaders: a package and no key.
    const SEALED: &str = r#"if [ "${3:-}" = dev.test_shaders.generate ]; then
        echo 'export T3DD_TEST_SHADERS=/sealed'
        return 0
    fi
"#;

    /// The documentation tests run after a failure of the others, and the step still fails: one
    /// failure hides no other.
    #[test]
    fn the_step_test_runs_the_documentation_tests_after_a_failure() -> Result<()> {
        let failing = format!(
            "cargo() {{\n    {SEALED}    [ \"$1 $2\" = 'nextest run' ] && return 1\n    echo \"ran $*\"\n}}\n"
        );
        let (ran, _) = step_with("test", &[], &failing)?;
        let said = String::from_utf8_lossy(&ran.stdout);
        assert!(said.contains("ran test --doc --no-fail-fast"), "{said}");
        assert!(!ran.status.success(), "{ran:?}");
        Ok(())
    }

    /// A seal that fails says its code, whether its envelope holds on one line or, longer, over
    /// several. Fault: the reading of the one line alone, « code unreadable » past 32 KiB (issue
    /// request 146).
    #[test]
    fn a_seal_that_fails_says_its_code_from_a_long_envelope_too() -> Result<()> {
        let code = "dev.test_shaders.compile_failed";
        for said in [0, super::super::LONGEST_LINE] {
            let envelope = serde_json::json!({
                "error": { "code": code, "message": "x".repeat(said) }
            });
            let shown = super::super::in_short_lines(envelope.to_string());
            assert_eq!(shown.lines().count() > 1, said > 0);
            let failing =
                format!("cargo() {{\n    cat >&2 <<'END'\n{shown}\nEND\n    return 1\n}}\n");
            let (ran, _) = step_with("test", &[], &failing)?;
            let errors = String::from_utf8_lossy(&ran.stderr);
            assert!(
                errors.contains(&format!("seal of the test shaders failed: {code}\n")),
                "{}",
                &errors[errors.len().saturating_sub(600)..]
            );
        }
        Ok(())
    }

    /// The steps of the tests ask Cargo for `cargo-nextest`: missing, the step fails with the
    /// command that installs it; found, the tests run through it, then the documentation tests.
    #[test]
    fn the_step_test_asks_cargo_for_cargo_nextest() -> Result<()> {
        let found = format!("cargo() {{\n    {SEALED}    echo \"ran $*\"\n}}\n");
        let (ran, _) = step_with("test", &[], &found)?;
        let said = String::from_utf8_lossy(&ran.stdout);
        assert!(ran.status.success(), "{ran:?}");
        assert!(
            said.contains("ran nextest run --no-tests=warn --workspace"),
            "{said}"
        );
        assert!(
            said.contains("ran test --doc --no-fail-fast --workspace"),
            "{said}"
        );
        let missing = format!(
            "cargo() {{\n    {SEALED}    [ \"$1\" = nextest ] && return 101\n    echo \"ran $*\"\n}}\n"
        );
        let (refused, _) = step_with("test", &[], &missing)?;
        assert!(!refused.status.success());
        assert!(
            String::from_utf8_lossy(&refused.stderr).contains("cargo install cargo-nextest"),
            "{refused:?}"
        );
        Ok(())
    }

    /// The step of the boundary crates lets pass the skip of a machine without a card, wherever its
    /// reason starts on the line, and that one alone: another reason, or a reason that goes on,
    /// fails it (request 142).
    #[test]
    fn the_step_bridge_alloc_reads_the_reason_of_a_skip_wherever_it_starts() -> Result<()> {
        let no_card = [(
            "crates/t3dd_gpu/src/conformance/no_adapter.rs",
            "pub const NO_ADAPTER_AT_THE_FLOOR: &str = \"no card\";\n",
        )];
        for (line, passes) in [
            ("running 1 test", true),
            ("skipped: no card", true),
            ("test a::b ... skipped: no card", true),
            ("test a::b - should panic ... skipped: no card", true),
            ("[main] skipped: no card", true),
            ("skipped: no package", false),
            ("test a::b ... skipped: no package", false),
            ("skipped: no card but another reason", false),
            ("skipped: no package skipped: no card", false),
        ] {
            let programs = format!(
                "rustc() {{ echo 'host: x86_64-unknown-linux-gnu'; }}\ncargo() {{\n    {SEALED}    \
                 echo '{line}'\n    echo 'test result: ok. 0 passed'\n}}\n"
            );
            let (ran, _) = step_with("bridge-alloc", &no_card, &programs)?;
            assert_eq!(ran.status.success(), passes, "`{line}`: {ran:?}");
            let refused = String::from_utf8_lossy(&ran.stderr)
                .contains("a test was skipped for another reason than no card at the floor");
            assert_eq!(refused, !passes, "`{line}`: {ran:?}");
            let shown = String::from_utf8_lossy(&ran.stderr).contains(line);
            assert!(shown, "`{line}` not shown: {ran:?}");
        }
        Ok(())
    }

    /// The full check runs the tests of every feature on the workspace but the tool, through
    /// cargo-nextest, then the documentation tests with the same selection.
    #[test]
    fn the_step_test_all_features_takes_the_workspace_but_the_tool() -> Result<()> {
        let listed = r#"if [ "${3:-}" = dev.features.list ]; then
        echo --features=a/b
        return 0
    fi
"#;
        let cargo = format!("cargo() {{\n    {listed}    {SEALED}    echo \"ran $*\"\n}}\n");
        let (ran, _) = step_with("test-all-features", &[], &cargo)?;
        let said = String::from_utf8_lossy(&ran.stdout);
        assert!(ran.status.success(), "{ran:?}");
        assert!(
            said.contains(
                "ran nextest run --no-tests=warn --workspace --exclude xtask --features=a/b"
            ),
            "{said}"
        );
        assert!(
            said.contains(
                "ran test --doc --no-fail-fast --workspace --exclude xtask --features=a/b"
            ),
            "{said}"
        );
        Ok(())
    }

    /// The functions that stand for Cargo in the check of a lot: `lines` are what
    /// `dev.changed_crates.list` exports, any other command is said.
    fn lot_cargo(lines: &[&str]) -> String {
        let exported: String = lines
            .iter()
            .map(|line| format!("        echo \"{line}\"\n"))
            .collect();
        format!(
            "cargo() {{\n    if [ \"${{3:-}}\" = dev.changed_crates.list ]; then\n{exported}        \
             return 0\n    fi\n    {SEALED}    echo \"ran $*\"\n}}\n"
        )
    }

    /// The check of a lot tests the crates touched alone, compiles and analyses those that depend
    /// on them and builds the documentation of both, with the features of each list, runs a step tied
    /// to a crate touched, never one tied to a crate only reached, and says that a common file needs
    /// the full check.
    #[test]
    fn the_check_of_a_lot_tests_the_crates_touched_and_compiles_those_reached() -> Result<()> {
        let cargo = lot_cargo(&[
            "lot_scope=crates",
            "lot_base=abc",
            "full_check_reason='Cargo.lock changed'",
            "touched_crates='t3dd_alpha t3dd_math xtask'",
            "touched_libraries=t3dd_alpha",
            "touched_with_features='t3dd_alpha t3dd_math'",
            "outside_crates='README.md bench'",
            "touched_features=--features=t3dd_alpha/fast",
            "reached_crates='t3dd_alpha t3dd_beta t3dd_math t3dd_settings xtask'",
            "reached_features=--features=t3dd_alpha/fast,t3dd_beta/slow,t3dd_beta/test-support",
        ]);
        let (ran, _) = script_with(&["--lot"], &[], &cargo)?;
        let said = String::from_utf8_lossy(&ran.stdout);
        assert!(ran.status.success(), "{ran:?}");
        let reached_crates = "--package t3dd_alpha --package t3dd_beta --package t3dd_math \
                              --package t3dd_settings --package xtask";
        let reached = format!("{reached_crates} --all-targets");
        for expected in [
            "check of a lot since abc",
            "crates touched, tested: t3dd_alpha t3dd_math xtask",
            "compiled and analysed only: t3dd_beta t3dd_settings",
            "full check needed before develop: Cargo.lock changed",
            "ran fmt --all --check",
            "ran run --quiet --package conformity-check",
            "ran xtask call dev.hardcoded.check",
            &format!("ran clippy {reached}\n"),
            &format!(
                "ran clippy {reached} \
                 --features=t3dd_alpha/fast,t3dd_beta/slow,t3dd_beta/test-support\n"
            ),
            "ran nextest run --no-tests=warn --package t3dd_alpha --package t3dd_math \
             --package xtask\n",
            "ran test --doc --no-fail-fast --package t3dd_alpha --package t3dd_math --package xtask\n",
            "ran nextest run --no-tests=warn --package t3dd_alpha --package t3dd_math \
             --package xtask --features=t3dd_alpha/fast -E package(=t3dd_alpha) + \
             package(=t3dd_math)\n",
            "touch no crate, tested by no step here, in: README.md bench\n",
            // The aids of the tests of a few crates do not compile alone, without the options of
            // the aids they call: the full check documents them.
            &format!(
                "ran doc {reached_crates} --no-deps --features=t3dd_alpha/fast,t3dd_beta/slow\n"
            ),
            "== doc: passed",
            "steps left to the full check: settings-coverage deny crate-graph",
            "ran xtask call dev.math_api.check",
            "ran xtask call dev.ignored_test.run --arg package xtask",
            "command-parity: the tests of t3dd_mcp not run",
            "command-parity: the tests of t3dd_cli not run",
            "== command-parity: passed",
            "settings-no-default: not run, the change touches none of: t3dd_settings",
            "== settings-no-default: skipped",
        ] {
            assert!(said.contains(expected), "without `{expected}`: {said}");
        }
        for left_to_the_full_check in ["== release", "== test-optimized", "--arg package t3dd_mcp"]
        {
            assert!(!said.contains(left_to_the_full_check), "{said}");
        }
        Ok(())
    }

    /// A step with every feature on does not play again what the plain one did when no crate it
    /// takes has a feature.
    #[test]
    fn the_check_of_a_lot_plays_no_step_twice_for_crates_without_a_feature() -> Result<()> {
        let cargo = lot_cargo(&[
            "lot_scope=crates",
            "touched_crates=xtask",
            "reached_crates=xtask",
        ]);
        let (ran, _) = script_with(&["--lot"], &[], &cargo)?;
        let said = String::from_utf8_lossy(&ran.stdout);
        assert!(ran.status.success(), "{ran:?}");
        assert_eq!(said.matches("ran clippy").count(), 1, "{said}");
        assert_eq!(said.matches("ran nextest run").count(), 1, "{said}");
        assert!(said.contains("== clippy-all-features: skipped"), "{said}");
        assert!(said.contains("== test-all-features: skipped"), "{said}");
        assert!(!said.contains("ran test --doc"), "{said}");
        Ok(())
    }

    /// Documents alone run the conformity alone; a change that touches no crate runs the steps
    /// that read the whole repository.
    #[test]
    fn the_check_of_a_lot_of_documents_runs_the_conformity_alone() -> Result<()> {
        for (scope, played) in [
            ("documents", vec!["conformity"]),
            ("none", vec!["fmt", "conformity", "hardcoded"]),
        ] {
            let cargo = lot_cargo(&[&format!("lot_scope={scope}")]);
            let (ran, _) = script_with(&["--lot"], &[], &cargo)?;
            let said = String::from_utf8_lossy(&ran.stdout);
            assert!(ran.status.success(), "{ran:?}");
            let passed: Vec<&str> = said
                .lines()
                .filter_map(|line| line.strip_prefix(STEP_MARK)?.strip_suffix(PASSED_MARK))
                .collect();
            assert_eq!(passed, played, "{said}");
        }
        Ok(())
    }

    /// A step that is not of the check of a lot is refused before anything runs; a change that
    /// cannot be read runs no step.
    #[test]
    fn the_check_of_a_lot_refuses_a_step_of_the_full_check_and_an_unread_change() -> Result<()> {
        let (refused, _) =
            script_with(&["--lot", "release"], &[], "cargo() { echo \"ran $*\"; }\n")?;
        assert_eq!(refused.status.code(), Some(i32::from(SCRIPT_USAGE_STATUS)));
        assert!(refused.stdout.is_empty(), "{refused:?}");
        for unnamed in [&["--base="][..], &["--base"], &["--base", ""]] {
            let (refused, _) = script_with(unnamed, &[], "cargo() { echo \"ran $*\"; }\n")?;
            assert_eq!(refused.status.code(), Some(i32::from(SCRIPT_USAGE_STATUS)));
        }
        let (unread, _) = script_with(&["--lot"], &[], "cargo() { return 1; }\n")?;
        assert_eq!(unread.status.code(), Some(1));
        assert!(
            !String::from_utf8_lossy(&unread.stdout).contains(STEP_MARK),
            "{unread:?}"
        );
        assert!(
            String::from_utf8_lossy(&unread.stdout).contains("(read the change)      FAILED"),
            "{unread:?}"
        );
        Ok(())
    }

    /// Every run ends with the table of the durations: each step with its result, in its order,
    /// the seal apart, whatever failed.
    #[test]
    fn a_run_ends_with_the_duration_of_each_step() -> Result<()> {
        let cargo = format!(
            "cargo() {{\n    {SEALED}    [ \"$1\" = clippy ] && return 1\n    return 0\n}}\n"
        );
        let (ran, _) = script_with(&["fmt", "clippy", "math-api"], &[], &cargo)?;
        assert_eq!(ran.status.code(), Some(1), "{ran:?}");
        let said = String::from_utf8_lossy(&ran.stdout);
        let rows: Vec<Vec<&str>> = said
            .lines()
            .skip_while(|line| !line.starts_with("step "))
            .take_while(|line| !line.is_empty())
            .map(|line| line.split_whitespace().collect())
            .collect();
        let names: Vec<String> = rows
            .iter()
            .filter_map(|row| row.split_last())
            .map(|(_, named)| named.join(" "))
            .collect();
        assert_eq!(
            names,
            [
                "step result",
                "fmt passed",
                "(seal of the shaders) passed",
                "clippy FAILED",
                "math-api passed",
                "total",
            ],
            "{said}"
        );
        assert!(
            rows.iter()
                .skip(1)
                .all(|row| row.last().is_some_and(|last| last.parse::<u32>().is_ok())),
            "{said}"
        );
        Ok(())
    }

    /// The step `release` links the bench targets when a crate has one, and says it when none has;
    /// neither build sees the variables of the seal.
    #[test]
    fn the_step_release_links_the_bench_targets() -> Result<()> {
        for (kind, linked) in [("bench", true), ("lib", false)] {
            let cargo = format!(
                "export T3DD_TEST_SHADERS=sealed\ncargo() {{\n    if [ \"$1\" = metadata ]; then\n        \
                 echo '{{\"targets\":[{{\"kind\":[\"{kind}\"]}}]}}'\n    else\n        \
                 echo \"ran $* ${{T3DD_TEST_SHADERS:-unsealed}}\"\n    fi\n}}\n"
            );
            let (output, _) = step_with("release", &[], &cargo)?;
            let said = String::from_utf8_lossy(&output.stdout).into_owned();
            assert!(output.status.success(), "{output:?}");
            assert!(
                said.contains("ran build --workspace --release unsealed"),
                "{said}"
            );
            assert_eq!(
                said.contains("ran build --workspace --release --bench * unsealed"),
                linked,
                "{said}"
            );
        }
        Ok(())
    }

    /// The functions that stand for Cargo under the step `frame-realtime`: it lists `names` as
    /// the tests left out of a plain run, and plays any.
    fn frame_realtime_cargo(names: &[String]) -> String {
        let listed: String = names
            .iter()
            .map(|name| format!("        echo '{name}: test'\n"))
            .collect();
        format!(
            "cargo() {{\n    case \"$*\" in\n    *dev.test_shaders.generate*) echo 'export \
             T3DD_TEST_SHADERS=sealed' ;;\n    *--list*)\n{listed}        ;;\n    \
             *) echo \"played $*\" ;;\n    esac\n}}\n"
        )
    }

    /// The step `frame-realtime` plays nothing when its list is not, name for name, that of the
    /// tests Cargo lists: one of another name, as many as the marks, fails it.
    #[test]
    fn the_step_frame_realtime_compares_the_names() -> Result<()> {
        let script = bench_runner::test_support::repository_root().join(CHECK_SCRIPT);
        let text = std::fs::read_to_string(&script).map_err(Error::io(action::READ, &script))?;
        let mut names: Vec<String> = text
            .split_once("frame_realtime_tests=\"")
            .and_then(|(_, rest)| rest.split_once('"'))
            .map(|(names, _)| names.lines().map(str::to_owned).collect())
            .unwrap_or_default();
        assert!(!names.is_empty());
        let marks = "#[ignore]\n".repeat(names.len());
        let sources = [("crates/t3dd_frame/tests/cases.rs", marks.as_str())];
        let (same, _) = step_with("frame-realtime", &sources, &frame_realtime_cargo(&names))?;
        assert!(same.status.success(), "{same:?}");
        if let Some(last) = names.last_mut() {
            last.push_str("_renamed");
        }
        let (other, _) = step_with("frame-realtime", &sources, &frame_realtime_cargo(&names))?;
        assert!(!other.status.success());
        assert!(!String::from_utf8_lossy(&other.stdout).contains("played"));
        assert!(String::from_utf8_lossy(&other.stderr).contains("_renamed"));
        Ok(())
    }

    /// A script stopped during its seal leaves nothing in the temporary folder, even when a second
    /// signal comes while it removes its file.
    #[cfg(unix)]
    #[test]
    fn a_seal_stopped_twice_leaves_no_file() -> Result<()> {
        let (output, left) = step_with(
            "clippy",
            &[],
            "cargo() { kill -TERM $$; }\nrm() { kill -TERM $$; command rm \"$@\"; }\n",
        )?;
        assert!(!output.status.success());
        assert_eq!(left, ["kept"], "{output:?}");
        Ok(())
    }

    /// The lines of the script give one entry per step that ended, its tail kept.
    #[test]
    fn reads_the_steps_of_the_script() -> Result<()> {
        let lines = "\n== fmt\nformatted\n== fmt: passed\n\n== clippy\none\ntwo\nthree\n\
                     == clippy: FAILED\n\n== doc\ndoc: not run, no crate\n== doc: skipped\n\n\
                     Failed: clippy\n";
        let mut echoed = Vec::new();
        let mut heard = Vec::new();
        let steps = read_steps(lines.as_bytes(), 2, &mut echoed, &mut |step| {
            heard.push(step.name.clone());
        })?;
        let summary: Vec<(&str, bool, bool, &str)> = steps
            .iter()
            .map(|step| {
                let tail = step.log_tail.as_str();
                (step.name.as_str(), step.passed, step.skipped, tail)
            })
            .collect();
        assert_eq!(
            summary,
            [
                ("fmt", true, false, "formatted"),
                ("clippy", false, false, "two\nthree"),
                ("doc", true, true, "doc: not run, no crate"),
            ]
        );
        assert_eq!(heard, ["fmt", "clippy", "doc"]);
        assert_eq!(String::from_utf8_lossy(&echoed), lines);
        Ok(())
    }

    /// The number of lines kept is the caller's: nothing is reserved from it, and the largest
    /// keeps every line.
    #[test]
    fn keeps_any_number_of_lines_without_reserving_them() -> Result<()> {
        let lines = "== fmt\none\ntwo\n== fmt: passed\n";
        let steps = read_steps(lines.as_bytes(), usize::MAX, &mut io::sink(), &mut |_| {})?;
        assert_eq!(steps.len(), 1);
        assert_eq!(steps[0].log_tail, "one\ntwo");
        Ok(())
    }

    /// Without a step asked, the steps are the defaults the script lists, so that each event
    /// says how many there are; a word the script takes for an option or its help is refused.
    #[test]
    fn knows_the_steps_before_it_runs_them() -> Result<()> {
        let root = bench_runner::test_support::repository_root();
        let defaults = steps_to_run(root, &[], DEFAULT_STEPS_LINE)?;
        assert_eq!(defaults.first().map(String::as_str), Some("fmt"));
        assert!(defaults.iter().any(|step| step == "command-parity"));
        assert_eq!(
            listed_steps("a=1\ndefault_steps=\"fmt  clippy\"\n", DEFAULT_STEPS_LINE),
            Some(vec!["fmt".to_owned(), "clippy".to_owned()])
        );
        assert_eq!(
            listed_steps("default_steps=\"\"\n", DEFAULT_STEPS_LINE),
            None
        );
        let asked = vec!["deny".to_owned()];
        assert_eq!(steps_to_run(root, &asked, DEFAULT_STEPS_LINE)?, asked);
        for word in ["--help", "-h", "help", "--cargo-deny-install"] {
            assert!(
                matches!(
                    steps_to_run(root, &[word.to_owned()], DEFAULT_STEPS_LINE),
                    Err(Error::Usage(_))
                ),
                "{word}"
            );
        }
        Ok(())
    }

    /// The script runs through bash on every system (written here without the right to run
    /// it), and a script that ends badly after a step passed is said: its steps alone do not
    /// make the run pass.
    #[test]
    fn a_script_that_ends_badly_is_said() -> Result<()> {
        let root = crate::test_support::TemporaryDirectory::create("check-script");
        root.write(
            CHECK_SCRIPT,
            "printf '== fmt\\nformatted\\n== fmt: passed\\n'\nexit 9\n",
        );
        let run = run_steps(
            root.path(),
            &shell()?,
            &[],
            &["fmt".to_owned()],
            1,
            &mut io::sink(),
            &mut |_| {},
        )?;
        assert!(!run.succeeded);
        assert_eq!(run.steps.len(), 1);
        assert!(run.steps[0].passed);
        Ok(())
    }

    /// Bytes that are no text in what a step writes do not stop the reading of the steps.
    #[test]
    fn a_step_that_writes_bytes_that_are_no_text_is_read() -> Result<()> {
        let lines: &[u8] = b"== a\r\none \xff\xfe\n== a: passed\n";
        let steps = read_steps(lines, 1, &mut io::sink(), &mut |_| {})?;
        assert_eq!(steps.len(), 1);
        assert!(steps[0].passed);
        assert_eq!(steps[0].log_tail, "one \u{fffd}\u{fffd}");
        Ok(())
    }

    /// A shell the system could not start ran no step: the answer names none as failed.
    #[test]
    fn a_shell_not_started_is_no_failed_step() {
        let not_started = Error::Spawn {
            program: "bash".to_owned(),
            source: io::Error::from(io::ErrorKind::OutOfMemory),
        };
        assert_eq!(failure_code(&not_started), codes::INTERNAL);
        let failed = Error::Failed {
            message: "a step failed".to_owned(),
        };
        assert_eq!(failure_code(&failed), commands::STEP_FAILED);
    }

    /// Only a program that is not there, or is none, is a shell that is missing: a system out
    /// of processes, of memory or of files says nothing of the shell.
    #[test]
    fn a_system_out_of_means_is_no_missing_shell() {
        for kind in [io::ErrorKind::NotFound, io::ErrorKind::PermissionDenied] {
            assert!(cannot_run(&io::Error::from(kind)), "{kind}");
        }
        for &code in NOT_A_PROGRAM {
            assert!(cannot_run(&io::Error::from_raw_os_error(code)), "{code}");
        }
        for kind in [io::ErrorKind::OutOfMemory, io::ErrorKind::WouldBlock] {
            assert!(!cannot_run(&io::Error::from(kind)), "{kind}");
        }
        // Too many files open (Unix), or too many of them (Windows).
        let no_file_left = if cfg!(windows) { 4 } else { 24 };
        assert!(!cannot_run(&io::Error::from_raw_os_error(no_file_left)));
    }

    /// The bash of the machine the tests run on, as `dev.check.run` finds it by default.
    fn shell() -> Result<PathBuf> {
        script_shell(SHELL_AUTO, std::env::var_os("PATH").as_deref())
    }

    /// A witness script of two steps, run with the largest number of lines kept: each step
    /// ends, heard in its order, with all its lines; nothing is reserved from the number.
    #[test]
    fn a_witness_script_runs_its_steps_in_order() -> Result<()> {
        let root = crate::test_support::TemporaryDirectory::create("check-witness");
        root.write(
            CHECK_SCRIPT,
            "printf '\\n== a\\none\\n== a: passed\\n\\n== b\\ntwo\\nthree\\n== b: FAILED\\n'\n\
             exit 1\n",
        );
        let mut heard = Vec::new();
        let run = run_steps(
            root.path(),
            &shell()?,
            &[],
            &["a".to_owned(), "b".to_owned()],
            usize::MAX,
            &mut io::sink(),
            &mut |step| heard.push((step.name.clone(), step.passed)),
        )?;
        assert_eq!(heard, [("a".to_owned(), true), ("b".to_owned(), false)]);
        assert_eq!(run.steps[1].log_tail, "two\nthree");
        Ok(())
    }

    /// A `PATH` of the folders `folders`, in their order.
    fn path_of(folders: &[PathBuf]) -> Result<std::ffi::OsString> {
        std::env::join_paths(folders).map_err(|error| Error::Failed {
            message: error.to_string(),
        })
    }

    /// The file name of the bash of this system, as `auto` looks for it.
    fn bash_name() -> String {
        format!("{SHELL_PROGRAM}{}", std::env::consts::EXE_SUFFIX)
    }

    /// A file of `tree` at `relative` that the system may run, as every program of a `PATH` is, and
    /// that starts nothing: the program its first line names does not exist.
    fn dead_program(tree: &crate::test_support::TemporaryDirectory, relative: &str) -> Result<()> {
        tree.write(relative, "#!/nowhere/shell\n");
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt as _;
            let file = tree.path().join(relative);
            std::fs::set_permissions(&file, std::fs::Permissions::from_mode(0o755))
                .map_err(Error::io(crate::words::action::WRITE, &file))?;
        }
        Ok(())
    }

    /// The shell found by default is the first `bash` of the `PATH`, by its whole path, the
    /// folders before it that hold none skipped; a name without a folder is looked for the
    /// same way; a path is taken as it is; an empty value is refused as an argument.
    #[test]
    fn finds_the_first_bash_of_the_path() -> Result<()> {
        let tree = crate::test_support::TemporaryDirectory::create("check-shell");
        let name = bash_name();
        dead_program(&tree, &format!("tools/{name}"))?;
        dead_program(&tree, &format!("later/{name}"))?;
        tree.write("empty/.keep", "");
        let path = path_of(&[
            tree.path().join("empty"),
            tree.path().join("tools"),
            tree.path().join("later"),
        ])?;
        let first = tree.path().join("tools").join(&name);
        assert_eq!(script_shell(SHELL_AUTO, Some(&path))?, first);
        assert_eq!(script_shell(SHELL_PROGRAM, Some(&path))?, first);
        assert_eq!(
            script_shell("/opt/bash", Some(&path))?,
            Path::new("/opt/bash")
        );
        assert!(matches!(
            script_shell("", Some(&path)),
            Err(Error::Usage(_))
        ));
        Ok(())
    }

    /// The launcher of the Linux subsystem of Windows met in the search is skipped for the
    /// bash after it, for `auto` as for a name without a folder; alone, it leaves no bash, a
    /// refusal that says it was seen; named by its path, with its extension or without, in any
    /// case, it is refused as an argument. The bash of Git is not taken for it.
    #[test]
    fn skips_the_launcher_of_the_linux_subsystem() -> Result<()> {
        let tree = crate::test_support::TemporaryDirectory::create("check-wsl");
        let name = bash_name();
        dead_program(&tree, &format!("Windows/System32/{name}"))?;
        dead_program(&tree, &format!("Git/bin/{name}"))?;
        let system = tree.path().join("Windows").join("System32");
        let git = tree.path().join("Git").join("bin").join(&name);
        let path = path_of(&[system.clone(), tree.path().join("Git").join("bin")])?;
        assert_eq!(script_shell(SHELL_AUTO, Some(&path))?, git);
        assert_eq!(script_shell(SHELL_PROGRAM, Some(&path))?, git);
        // A `PATH` of one folder is that folder: the launcher alone.
        let alone = script_shell(SHELL_AUTO, Some(system.as_os_str()));
        assert!(
            matches!(
                &alone,
                Err(error @ Error::ShellMissing {
                    launcher_seen: true,
                    ..
                }) if error.to_string().contains("Git Bash")
                    && error.to_string().contains("dev.check.shell")
            ),
            "{alone:?}"
        );
        for launcher in [
            system.join(&name),
            PathBuf::from("C:/WINDOWS/system32/BASH.EXE"),
            PathBuf::from("C:/Windows/System32/bash"),
        ] {
            let refused = shell_setting(&launcher.to_string_lossy());
            assert!(
                matches!(&refused, Err(Error::Usage(message)) if message.contains("Git Bash") && message.contains("dev.check.shell")),
                "{refused:?}"
            );
        }
        assert!(!is_subsystem_launcher(Path::new(
            "C:/Program Files/Git/bin/bash.exe"
        )));
        Ok(())
    }

    /// A problem of the shell is never a step that failed: an empty value or the launcher
    /// named are arguments refused (status 2), no bash found is a refusal (status 3) with its
    /// reason.
    #[test]
    fn a_problem_of_the_shell_is_not_a_step_that_failed() -> Result<()> {
        let tree = crate::test_support::TemporaryDirectory::create("check-no-bash");
        tree.write("empty/.keep", "");
        let empty = tree.path().join("empty");
        let code =
            |error: &Error| crate::commands::command_error(error, commands::STEP_FAILED).code();
        for refused in [
            shell_setting(""),
            shell_setting("C:/Windows/System32/bash.exe"),
        ] {
            match refused {
                Err(error) => assert_eq!(code(&error), t3dd_command::codes::INVALID_ARGUMENTS),
                Ok(setting) => panic!("refused, not {setting:?}"),
            }
        }
        match script_shell(SHELL_AUTO, Some(empty.as_os_str())) {
            Err(error) => {
                assert_eq!(code(&error), t3dd_command::codes::UNAVAILABLE);
                assert_eq!(
                    error.answer(),
                    crate::error::Answer::Refused {
                        reason: crate::error::SHELL_MISSING
                    }
                );
            }
            Ok(program) => panic!("no bash there, not {}", program.display()),
        }
        Ok(())
    }

    /// Whether `error` is the refusal of a bash that is missing: `shell_missing`, status 3,
    /// never a step that failed.
    fn is_shell_missing(error: &Error) -> bool {
        error.answer()
            == crate::error::Answer::Refused {
                reason: crate::error::SHELL_MISSING,
            }
            && crate::commands::command_error(error, commands::STEP_FAILED).code()
                == t3dd_command::codes::UNAVAILABLE
    }

    /// A bash that does not start is a bash that is missing: one named by a path that leads
    /// nowhere, and one `auto` finds on the `PATH` that the system does not run (an empty file,
    /// without the right to run it).
    #[test]
    fn a_shell_that_does_not_start_is_missing() -> Result<()> {
        let tree = crate::test_support::TemporaryDirectory::create("check-dead-shell");
        tree.write(CHECK_SCRIPT, "printf '== fmt\\n== fmt: passed\\n'\n");
        dead_program(&tree, &format!("tools-of-path/{}", bash_name()))?;
        let nowhere = tree.path().join("nowhere").join(bash_name());
        let found = script_shell(
            SHELL_AUTO,
            Some(tree.path().join("tools-of-path").as_os_str()),
        )?;
        for shell in [nowhere, found] {
            let ran = run_steps(
                tree.path(),
                &shell,
                &[],
                &["fmt".to_owned()],
                1,
                &mut io::sink(),
                &mut |_| {},
            );
            assert!(
                matches!(&ran, Err(error @ Error::ShellNotStarted { .. }) if is_shell_missing(error)),
                "{}: {:?}",
                shell.display(),
                ran.as_ref().map(|run| run.succeeded)
            );
        }
        Ok(())
    }

    /// The launcher of the Linux subsystem of Windows is known in each folder that holds it:
    /// the system folder, its view for a program of 32 bits, the aliases of applications;
    /// whatever their case, and skipped on the `PATH` in each.
    #[test]
    fn knows_the_launcher_in_each_of_its_folders() -> Result<()> {
        for launcher in [
            "C:/Windows/System32/bash.exe",
            "C:/Windows/Sysnative/bash.exe",
            "C:/WINDOWS/SYSNATIVE/BASH",
            "C:{users}/a/AppData/Local/Microsoft/WindowsApps/bash.exe",
            "C:{users}/a/AppData/Local/Microsoft/windowsapps/Bash.Exe",
        ] {
            // The home of a user is put together at run time: no file of the repository
            // writes a local path (docs/specs/P1-coeur-du-moteur/008-modules-et-compilation/005-workspace-lot-outillage-p1.md, §15.7).
            let launcher = launcher.replace("{users}", &crate::test_support::users_folder());
            assert!(is_subsystem_launcher(Path::new(&launcher)), "{launcher}");
        }
        let tree = crate::test_support::TemporaryDirectory::create("check-wsl-folders");
        let name = bash_name();
        dead_program(&tree, &format!("Sysnative/{name}"))?;
        dead_program(&tree, &format!("WindowsApps/{name}"))?;
        dead_program(&tree, &format!("Git/bin/{name}"))?;
        let path = path_of(&[
            tree.path().join("Sysnative"),
            tree.path().join("WindowsApps"),
            tree.path().join("Git").join("bin"),
        ])?;
        assert_eq!(
            script_shell(SHELL_AUTO, Some(&path))?,
            tree.path().join("Git").join("bin").join(&name)
        );
        Ok(())
    }

    /// A script that cannot be read, or lists no default steps, comes before any work:
    /// `command.internal`, never a step that failed; a word that is not a step stays an
    /// argument refused.
    #[test]
    fn an_unreadable_script_is_internal() -> Result<()> {
        let empty = crate::test_support::TemporaryDirectory::create("check-no-script");
        let listless = crate::test_support::TemporaryDirectory::create("check-no-defaults");
        listless.write(CHECK_SCRIPT, "printf 'no list'\n");
        for root in [empty.path(), listless.path()] {
            match planned_steps(root, &CheckRunArgs::default()) {
                Err(error) => assert_eq!(error.code(), t3dd_command::codes::INTERNAL),
                Ok(steps) => panic!("no steps to read, not {steps:?}"),
            }
        }
        let help = CheckRunArgs {
            steps: vec!["--help".to_owned()],
            ..CheckRunArgs::default()
        };
        match planned_steps(empty.path(), &help) {
            Err(error) => assert_eq!(error.code(), t3dd_command::codes::INVALID_ARGUMENTS),
            Ok(steps) => panic!("refused, not {steps:?}"),
        }
        Ok(())
    }
}
