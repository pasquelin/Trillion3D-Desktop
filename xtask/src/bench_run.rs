//! A bench of `bench/` run by the tool (`dev.bench.run`), with the settings of its machine side
//! resolved: the default, the project file of the repository, then the call.
//!
//! A bench reads the settings of its machine side from its variables, `T3DD_BENCH_*`
//! (`bench_runner::SETTINGS`). Run by hand, it reads only them, and a value of the project file
//! would not reach it. Run here, it is given every one of them, each as the settings
//! `dev.bench.*` resolve it for the call, and the variables of its own the call gives
//! (`variables`). A variable of the machine side set in the environment is refused before (2), by
//! the command and its dry run alike (`crate::settings::refuse_machine_variables`): the tool
//! gives each of them, and the one set would have no effect, said by no one. Then, in order:
//!
//! 1. refuses (2) a name that is not a bench of `bench/`: a folder of its own, named as the
//!    folder is, whose program (`src/main.rs`) runs through the machine side of the benches
//!    (`bench-runner`);
//! 2. refuses (3, `machine_locked`) when another bench holds the lock of the machine, before
//!    anything is built: a build beside a measure would weigh on it. Only looked at, never held
//!    (`bench_runner::machine_free`): the bench takes the lock itself when it starts, and refuses
//!    then when another took it meanwhile, so that one bench at a time runs on the machine;
//! 3. builds and runs the bench as its own record of how it is launched writes it
//!    ([`launch_text`]), from the root of the repository, with `--trial` and `--output` when
//!    asked, and its variables. What it writes on either stream goes to the progress of the
//!    call, never to the standard output of the tool, which is its answer;
//! 4. answers with the exit status of the bench, the one set of the tooling: 0 measured, or the
//!    trial ran, and the file of its result its last line names; 1 it failed, or set its result
//!    aside; 2 it did not understand its command line or a setting; 3 refused, the reason at the
//!    end of what the bench said of itself last (`<name>: …`).

use std::collections::VecDeque;
use std::fs;
use std::io::{self, BufRead, Write};
use std::num::NonZeroUsize;
use std::path::{Component, Path, PathBuf};
use std::process::{Command, ExitStatus, Stdio};

use conformity_check::layout::BENCH_FOLDER;
use conformity_check::toml_document::Document;

use crate::error::{EXIT_FAILURE, EXIT_REFUSED, EXIT_USAGE, Error, Result};
use crate::process::{self, EndOfReading, Surroundings};
use crate::workspace::MANIFEST;

/// The command a bench run is: it starts each line of its progress, and names it in a refusal.
pub const RUN_COMMAND: &str = "dev.bench.run";

/// The argument of `dev.bench.run` that names the bench.
const BENCH_ARGUMENT: &str = "bench";

/// The argument of `dev.bench.run` that names the file of its result.
pub const OUTPUT_ARGUMENT: &str = "output";

/// The argument of `dev.bench.run` that gives the bench variables of its own, `NAME=value`.
const VARIABLES_ARGUMENT: &str = "variables";

/// What stands between the name and the value of a variable the call gives.
const NAME_AND_VALUE: char = '=';

/// The prefix of the variables of the machine side of the benches (`bench_runner::SETTINGS`):
/// each is a setting with its argument, never a variable the call gives.
const MACHINE_VARIABLE_PREFIX: &str = "T3DD_BENCH_";

/// The quotes and the escape a value given to a bench may not hold, beside the characters of
/// control (a line break among them): a result writes each of them escaped in its JSON, where a
/// personal path in the value could no longer be hidden, and the line of the run would not read
/// the value back as one word.
const REFUSED_IN_A_VALUE: &[char] = &['\'', '"', '\\'];

/// Where each bench builds, under the root of the repository: `target/bench/<name>`, the folder
/// each bench writes in its own record of how it is launched.
const BENCH_TARGET: &str = "target/bench";

/// The program of a bench, relative to its folder: a folder of `bench/` without it is a library
/// the benches share.
const PROGRAM_SOURCE: &str = "src/main.rs";

/// The package of the machine side of the benches: a program that does not depend on it does
/// not read the settings this command gives.
const MACHINE_SIDE: &str = "bench-runner";

/// The words of Cargo that build and run a bench, the lock file of its project kept as it is: a
/// run that changed it would change the tree the bench measures on.
const RUN_WORDS: &[&str] = &["run", "--locked"];

/// The option of Cargo that names the manifest of the bench.
const MANIFEST_OPTION: &str = "--manifest-path";

/// The option of Cargo that names the folder of the build.
const TARGET_OPTION: &str = "--target-dir";

/// What ends the words of Cargo and starts those of the bench.
const BENCH_WORDS: &str = "--";

/// What the standard library writes after the name of a thread that panics, before where it
/// panicked, at the head of a panic: its default hook writes `thread '<name>' panicked at
/// <place>:`, then the message on the lines below, then a note. The standard library does not
/// promise that form (<https://doc.rust-lang.org/std/panic/fn.set_hook.html>, read on 2026-12-11,
/// says only that the default hook prints to the error stream) and may change it: a panic not
/// found by it is then said by the last line that is not a note, as any other end.
const PANICKED_AT: &str = " panicked at ";

/// What starts a line the standard library or Cargo adds as a note after what went wrong (the
/// note of a panic on how to show its backtrace): never what went wrong.
const NOTE_HEAD: &str = "note: ";

/// What a bench run is asked to do.
#[derive(Debug)]
pub struct Asked {
    /// The bench: the name of its folder under `bench/`.
    pub bench: String,
    /// Whether it is a trial: it proves the bench runs, it is not a measure.
    pub trial: bool,
    /// The file of its result, relative to the folder of the call; the bench's own when absent.
    pub output: Option<PathBuf>,
    /// Every setting of the machine side, as its variable holds it, by its variable
    /// (`bench_runner::SETTINGS`).
    pub machine: Vec<(&'static str, String)>,
    /// The variables of its own the call gives the bench, each a name and its value
    /// ([`given_variables`]).
    pub variables: Vec<(String, String)>,
    /// The most lines of what was said a run keeps for its answer
    /// (`dev.build_time.failed_log_lines`, at least one): the end of a long output, never all
    /// of it.
    pub kept_lines: NonZeroUsize,
    /// How the run looks whether the bench ended, how long it waits for the mark of its end and
    /// how long it still reads its error stream past it (`dev.bench.end_look_ms`,
    /// `dev.bench.end_mark_wait_ms`, `dev.bench.read_after_end_ms`): a program the bench left
    /// running, which holds the stream, never holds the run.
    pub end: EndOfReading,
}

/// The variables the call gives a bench, `NAME=value` each, as names and values; refused (2) a
/// word with no `=`, an empty name, a name that is not `T3DD_` then capitals, digits and `_`, a
/// variable of the machine side (its setting has its own argument, named; compared without
/// minding the case, as Windows reads variables), and a value that holds a quote (`'`, `"`), a
/// backslash or a character of control, a line break among them ([`REFUSED_IN_A_VALUE`]: the
/// result would write it escaped in its JSON, where its personal paths could no longer be
/// hidden, and the line of the run would not read it back as one value).
pub fn given_variables(words: &[String]) -> Result<Vec<(String, String)>> {
    words
        .iter()
        .map(|word| {
            let refused = |why: String| {
                Err(Error::Usage(format!(
                    "`{VARIABLES_ARGUMENT}` holds `{word}`: {why}"
                )))
            };
            let Some((name, value)) = word.split_once(NAME_AND_VALUE) else {
                return refused(format!("a variable is written NAME{NAME_AND_VALUE}value"));
            };
            if name.is_empty() {
                return refused("its name is empty".to_owned());
            }
            let machine = name
                .get(..MACHINE_VARIABLE_PREFIX.len())
                .is_some_and(|head| head.eq_ignore_ascii_case(MACHINE_VARIABLE_PREFIX));
            if machine {
                let argument = bench_runner::SETTINGS
                    .iter()
                    .find(|setting| setting.variable.eq_ignore_ascii_case(name))
                    .map_or_else(
                        || "no setting of the machine side reads it".to_owned(),
                        |setting| format!("give the argument {} instead", setting.key),
                    );
                return refused(format!(
                    "{MACHINE_VARIABLE_PREFIX}* is a setting of the machine side, given by the \
                     tool: {argument}"
                ));
            }
            // The prefix of the variables of the engine, those a result records: the only names
            // the call gives a bench, so that none changes how the bench is built or found
            // (`RUSTFLAGS`, `PATH`, `CARGO_*`, `DYLD_*`…).
            let plain = name
                .strip_prefix(bench_runner::OWN_VARIABLE_PREFIX)
                .is_some_and(|rest| {
                    rest.chars()
                        .all(|c| c.is_ascii_uppercase() || c.is_ascii_digit() || c == '_')
                });
            if !plain {
                return refused(format!(
                    "the name of a variable of a bench is {} then capitals, digits and _",
                    bench_runner::OWN_VARIABLE_PREFIX
                ));
            }
            if value.contains(REFUSED_IN_A_VALUE) || value.contains(char::is_control) {
                return refused(
                    "its value holds a quote, a backslash or a character of control (a line \
                     break among them): the result would write it escaped in its JSON, where its \
                     personal paths could no longer be hidden, and the line of the run would not \
                     read it back as one value"
                        .to_owned(),
                );
            }
            Ok((name.to_owned(), value.to_owned()))
        })
        .collect()
}

/// The words of Cargo, from the root of the repository, that build and run the bench `bench`,
/// before the words of the bench.
/// Written with `/` on every system, as the benches write their launch: Cargo takes it on
/// Windows too.
fn base_words(bench: &str) -> Vec<String> {
    let mut words: Vec<String> = RUN_WORDS.iter().map(|word| (*word).to_owned()).collect();
    words.extend([
        MANIFEST_OPTION.to_owned(),
        format!("{BENCH_FOLDER}/{bench}/{MANIFEST}"),
        TARGET_OPTION.to_owned(),
        format!("{BENCH_TARGET}/{bench}"),
        BENCH_WORDS.to_owned(),
    ]);
    words
}

/// How the tool launches the bench `bench`, from the root of the repository, before the words of
/// the bench: the line each bench writes as its own record of how it is launched (the
/// `launch()` of its program), which `dev.bench.check` holds it to.
pub fn launch_text(bench: &str) -> String {
    let mut line = process::CARGO_PROGRAM.to_owned();
    for word in base_words(bench) {
        line.push(' ');
        line.push_str(&word);
    }
    line
}

/// The launch of a bench: the words that follow Cargo, from the root of the repository, and the
/// variables it is given.
pub struct Launch<'a> {
    /// The words that follow `cargo`, but the file of the result.
    words: Vec<String>,
    /// The file of the result, when the call names one: as the bench reads it, then as a line
    /// that replays writes it (`bench_runner::output_word`).
    output: Option<(String, String)>,
    /// The variables of the machine side, each with its value: those of the run asked.
    machine: &'a [(&'static str, String)],
    /// The variables of its own the call gives the bench.
    variables: &'a [(String, String)],
}

impl Launch<'_> {
    /// Every variable the bench is given: those of the machine side, then its own.
    fn all_variables(&self) -> impl Iterator<Item = (&str, &str)> {
        self.machine
            .iter()
            .map(|(name, value)| (*name, value.as_str()))
            .chain(
                self.variables
                    .iter()
                    .map(|(name, value)| (name.as_str(), value.as_str())),
            )
    }

    /// The launch as a line a shell replays from the root of the repository: its variables,
    /// then Cargo and its words, each written for a shell as a result writes a replay. The
    /// personal paths of the variables are hidden as a result hides them; the file of the result
    /// is written from `"$HOME"` or the temporary folder of the system, so that it replays.
    pub fn line(&self) -> String {
        let mut line = String::new();
        for (name, value) in self.all_variables() {
            // The value alone is hidden, once written as a shell word (quoted whole when it holds
            // a personal path): never a name, and never a mask a shell would read.
            line.push_str(name);
            line.push(NAME_AND_VALUE);
            line.push_str(&crate::provenance::hidden_personal(
                &bench_runner::shell_word(value),
            ));
            line.push(' ');
        }
        line.push_str(&process::replay_line(&self.words));
        if let Some((_, word)) = &self.output {
            // Written to replay (`bench_runner::output_word`), never hidden after: hiding a
            // user's name inside it would change the file the line names.
            line.push(' ');
            line.push_str(bench_runner::OUTPUT_OPTION);
            line.push(' ');
            line.push_str(word);
        }
        line
    }

    /// The words that follow `cargo`, the file of the result last when the call names one.
    fn all_words(&self) -> impl Iterator<Item = &str> {
        let output = self.output.as_ref().map(|(file, _)| file.as_str());
        self.words
            .iter()
            .map(String::as_str)
            .chain(output.map(|_| bench_runner::OUTPUT_OPTION))
            .chain(output)
    }
}

/// The launch `asked` asks for, from the folder of the call `start`, in the repository whose
/// root is `root`; refused (2) a name that is not a bench of `bench/`. What a run and its dry run
/// refuse alike.
pub fn launch<'a>(asked: &'a Asked, start: &Path, root: &Path) -> Result<Launch<'a>> {
    check_bench(root, &asked.bench)?;
    let mut words = base_words(&asked.bench);
    if asked.trial {
        words.push(bench_runner::TRIAL_OPTION.to_owned());
    }
    let output = asked.output.as_ref().map(|output| {
        // The bench reads it from the root, where it runs: from the root when it lies under it.
        let output = start.join(output);
        (
            output
                .strip_prefix(root)
                .unwrap_or(&output)
                .display()
                .to_string(),
            bench_runner::output_word(&output, root, std::env::home_dir().as_deref()),
        )
    });
    Ok(Launch {
        words,
        output,
        machine: &asked.machine,
        variables: &asked.variables,
    })
}

/// Whether `name` is a bench of the repository whose root is `root`: refused (2) a name that is not
/// one plain folder name, a name the folders of `bench/` do not hold as it is written (a system
/// that does not tell capitals apart would find the folder, and the bench would build in a
/// second folder of its own), a folder that holds no project, a library, and a program that does
/// not run through the machine side.
fn check_bench(root: &Path, name: &str) -> Result<()> {
    let mut parts = Path::new(name).components();
    let plain = matches!(
        (parts.next(), parts.next()),
        (Some(Component::Normal(part)), None) if part == name
    );
    if !plain {
        return Err(Error::Usage(format!(
            "`{BENCH_ARGUMENT}` is the name of a folder of {BENCH_FOLDER}/, without a separator: \
             `{name}` is not"
        )));
    }
    let not_a_bench = |why: &str| {
        Error::Usage(format!(
            "`{name}` is not a bench of {BENCH_FOLDER}/: {why} (the build-time bench runs by \
             `dev.build_time.run_series`)"
        ))
    };
    let benches = root.join(BENCH_FOLDER);
    let entries = match fs::read_dir(&benches) {
        Ok(entries) => entries,
        Err(error) if error.kind() == io::ErrorKind::NotFound => {
            return Err(not_a_bench(&format!(
                "the repository has no {BENCH_FOLDER}/"
            )));
        }
        Err(error) => return Err(Error::io("read directory", &benches)(error)),
    };
    let mut held = false;
    for entry in entries {
        let entry = entry.map_err(Error::io("read directory", &benches))?;
        if entry.file_name() == name {
            held = true;
            break;
        }
    }
    if !held {
        return Err(not_a_bench("no folder of that name, written as it is"));
    }
    let folder = Path::new(BENCH_FOLDER).join(name);
    let manifest = root.join(&folder).join(MANIFEST);
    let text = match fs::read_to_string(&manifest) {
        Ok(text) => text,
        Err(error) if error.kind() == io::ErrorKind::NotFound => {
            return Err(not_a_bench(&format!(
                "{} has no {MANIFEST}",
                folder.display()
            )));
        }
        Err(error) => return Err(Error::io("read", &manifest)(error)),
    };
    let read = Document::read(&text)
        .map_err(|error| not_a_bench(&format!("its {MANIFEST} does not read, {error}")))?;
    if !root.join(&folder).join(PROGRAM_SOURCE).is_file() {
        return Err(not_a_bench(&format!(
            "it has no program ({PROGRAM_SOURCE}), it is a library the benches share"
        )));
    }
    if !depends_on_the_machine_side(&read) {
        return Err(not_a_bench(&format!(
            "its program does not run through the machine side of the benches (no dependency on \
             {MACHINE_SIDE})"
        )));
    }
    Ok(())
}

/// Whether the project in `folder`, its manifest `manifest`, is a bench: a program
/// (`src/main.rs`) that depends on the machine side of the benches, which reads the settings
/// [`run`] gives and says its lines as `<name>: …`. What `dev.bench.run` runs, and the projects
/// `dev.bench.check` holds to their name and their launch.
pub fn runs_through_the_machine_side(folder: &Path, manifest: &Document) -> bool {
    folder.join(PROGRAM_SOURCE).is_file() && depends_on_the_machine_side(manifest)
}

/// Whether the manifest `manifest` makes its package depend on the machine side of the benches.
fn depends_on_the_machine_side(manifest: &Document) -> bool {
    manifest.holds(&["dependencies", MACHINE_SIDE])
}

/// Where the run `asked` writes its result, as its launch `launch` names it: the file given;
/// for a trial given none, the file of its raw folder, the date of the run in its place;
/// otherwise the bench's own file, under the results of the benches.
pub fn result_place(asked: &Asked, launch: &Launch<'_>) -> String {
    match &launch.output {
        Some((_, file)) => file.clone(),
        None if asked.trial => format!(
            "{}/{}/{}/{}/{}",
            bench_runner::RESULTS,
            bench_runner::RAW,
            asked.bench,
            crate::settings::DATE_PLACE,
            bench_runner::TRIAL_OUTPUT
        ),
        None => format!(
            "the result file of the bench, under {}/",
            bench_runner::RESULTS
        ),
    }
}

/// What a bench run says as it goes, besides its lines.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum RunEvent {
    /// The machine was seen free: the bench is built and runs.
    Started {
        /// Whether it is a trial.
        trial: bool,
    },
    /// The run of the bench ended, however it ended: every start has its end.
    Ended(Ending),
}

/// How the run of a bench ended, as its event says it.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Ending {
    /// The bench exited with this status.
    Exited(i32),
    /// A signal stopped it: it has no status.
    Signalled,
    /// Its end is not known: Cargo did not start, its output could not be read or passed on,
    /// or it could not be waited for.
    Unknown,
}

/// The status the event of the end of a run gives a bench stopped by a signal, which has none.
const STOPPED_BY_A_SIGNAL: u64 = u64::MAX;

/// The status the event of the end of a run gives a run whose end is not known
/// ([`Ending::Unknown`]).
const END_UNKNOWN: u64 = u64::MAX - 1;

impl Ending {
    /// The ending of a run that ended with `status`.
    fn of(status: ExitStatus) -> Self {
        status.code().map_or(Self::Signalled, Self::Exited)
    }

    /// The status of the event: the exit status as the system writes it on 32 bits (a negative
    /// status of Windows, such as an exception, as its unsigned value), [`STOPPED_BY_A_SIGNAL`],
    /// or [`END_UNKNOWN`].
    pub fn word(self) -> u64 {
        match self {
            // Same width: the bits of the status, read unsigned.
            Self::Exited(code) => u64::from(code.cast_unsigned()),
            Self::Signalled => STOPPED_BY_A_SIGNAL,
            Self::Unknown => END_UNKNOWN,
        }
    }
}

/// What a bench run that ended well gives.
#[derive(Debug, PartialEq, Eq)]
pub struct Ran {
    /// The line it ran ([`Launch::line`]).
    pub line: String,
    /// The file of the result, as the last line of the bench names it
    /// (`bench_runner::RESULT_HEAD`); `None` when no line names one.
    pub result: Option<String>,
    /// Whether the mark of the end of the bench did not come within
    /// `dev.bench.end_mark_wait_ms`: its last lines may be missing.
    pub mark_missed: bool,
}

/// Runs the bench `asked` from the folder of the call `start`, in the repository whose root is
/// `root`, with the Cargo and the lock of the machine of `around`: what the bench says goes to
/// `progress`, its start and its end to `events`.
pub fn run(
    asked: &Asked,
    start: &Path,
    root: &Path,
    around: &Surroundings,
    progress: &mut dyn Write,
    events: &mut dyn FnMut(RunEvent),
) -> Result<Ran> {
    let launch = launch(asked, start, root)?;
    bench_runner::machine_free(&around.machine_lock)?;
    let line = launch.line();
    process::say(progress, &format!("{RUN_COMMAND}: runs {line}"))?;
    let mut command = Command::new(&around.cargo);
    command
        .args(launch.all_words())
        .envs(launch.all_variables())
        .current_dir(root)
        // The standard output of the tool is its answer: what the bench prints goes beside its
        // progress.
        .stdout(Stdio::from(io::stderr()));
    events(RunEvent::Started { trial: asked.trial });
    let head = format!("{}{}", asked.bench, bench_runner::AFTER_THE_NAME);
    let read = process::run_reading_errors(&mut command, asked.end, |lines| {
        pass_on(lines, &head, asked.kept_lines, progress)
    });
    // The end is said whatever happened since the start, the run that could not end well too.
    events(RunEvent::Ended(match &read {
        Ok(read) => Ending::of(read.status),
        Err(_) => Ending::Unknown,
    }));
    let process::ReadErrors {
        read: said,
        status,
        mark_missed,
    } = read?;
    if mark_missed {
        process::say(
            progress,
            &format!(
                "warning: the end of what the bench wrote was not seen within {} ms \
                 (dev.bench.end_mark_wait_ms): its last lines may be missing",
                asked.end.mark_wait.as_millis()
            ),
        )?;
    }
    outcome(&asked.bench, status, &said)?;
    Ok(Ran {
        line,
        result: said.result,
        mark_missed,
    })
}

/// The last lines of a part of what was said, at most a number of them.
#[derive(Debug, Default)]
struct Tail {
    lines: VecDeque<String>,
}

impl Tail {
    /// Starts the tail again at `line`, the text of a line it held kept for it.
    fn restart(&mut self, line: &str) {
        self.lines.truncate(1);
        let mut kept = self.lines.pop_front().unwrap_or_default();
        kept.clear();
        kept.push_str(line);
        self.lines.push_back(kept);
    }

    /// Adds `line`, the first one left out when it holds `most` already, its text kept for it.
    fn push(&mut self, line: &str, most: NonZeroUsize) {
        let mut kept = if self.lines.len() >= most.get() {
            self.lines.pop_front().unwrap_or_default()
        } else {
            String::new()
        };
        kept.clear();
        kept.push_str(line);
        self.lines.push_back(kept);
    }

    /// The lines, one a line.
    fn text(&self) -> String {
        let mut text = String::new();
        for line in &self.lines {
            if !text.is_empty() {
                text.push('\n');
            }
            text.push_str(line);
        }
        text
    }
}

/// What a bench run keeps of what was said, each part ended by the end of the output, and of its
/// last lines only ([`Asked::kept_lines`]).
#[derive(Debug, Default)]
struct Said {
    /// What the bench said of itself last: from the last line that starts with its name
    /// ([`bench_runner::AFTER_THE_NAME`]) to the end, for a message of the bench may run over
    /// several lines (the changes of a tree, one a line, before the reason of a refusal).
    of_the_bench: Option<Tail>,
    /// How the run ended: from the last line the bench said of itself or the last head of a
    /// panic ([`PANICKED_AT`]), whichever came last, to the end, the notes left out
    /// ([`NOTE_HEAD`]); when there is neither, the last line that is not a note.
    ending: Tail,
    /// The file of the result, as the last line of the bench that names one names it.
    result: Option<String>,
}

/// Writes each line of `lines` on `progress` as it comes; keeps what the bench said of itself
/// last, after `head`, how the run ended, at most `most` lines of each, and the file of its
/// result ([`Said`]). Empty lines are written, never kept.
fn pass_on(
    mut lines: impl BufRead,
    head: &str,
    most: NonZeroUsize,
    progress: &mut dyn Write,
) -> Result<Said> {
    let mut line = Vec::new();
    let mut said = Said::default();
    // Whether `ending` started at a line of the bench or at a panic: the lines after it are then
    // added to it, not put in its place.
    let mut ending_started = false;
    loop {
        line.clear();
        let read = lines
            .read_until(b'\n', &mut line)
            .map_err(Error::io("read", "the error stream of the bench"))?;
        if read == 0 {
            return Ok(said);
        }
        progress
            .write_all(&line)
            .map_err(Error::io("write", "the progress stream"))?;
        let whole = String::from_utf8_lossy(&line);
        // The file of a result is the line as it is, but its end: a name may end with a space.
        let ended = whole.trim_end_matches(['\n', '\r']);
        let text = whole.trim_end();
        if text.is_empty() {
            continue;
        }
        let of_the_bench = text.starts_with(head);
        if let Some(file) = ended
            .strip_prefix(head)
            .and_then(|said| said.strip_prefix(bench_runner::RESULT_HEAD))
        {
            said.result = Some(file.to_owned());
        }
        if of_the_bench {
            said.of_the_bench.get_or_insert_default().restart(text);
        } else if let Some(kept) = &mut said.of_the_bench {
            kept.push(text, most);
        }
        if of_the_bench || text.contains(PANICKED_AT) {
            said.ending.restart(text);
            ending_started = true;
        } else if !text.starts_with(NOTE_HEAD) {
            if ending_started {
                said.ending.push(text, most);
            } else {
                said.ending.restart(text);
            }
        }
    }
}

/// The answer of the bench `bench` that ended with `status`, after saying `said`: its exit
/// status kept. A usage error and a refusal are the bench's own, said by what it said of itself
/// last, the reason of a refusal at its end; any other end (a failure, a panic, Cargo that failed
/// before the bench ran, a signal) is said by how the run ended.
fn outcome(bench: &str, status: ExitStatus, said: &Said) -> Result<()> {
    let own = || said.of_the_bench.as_ref().unwrap_or(&said.ending).text();
    let how = match status.code() {
        _ if status.success() => return Ok(()),
        Some(code) if code == i32::from(EXIT_USAGE) => {
            return Err(Error::Usage(format!(
                "the bench {bench} did not understand its command line or a setting: {}",
                own()
            )));
        }
        Some(code) if code == i32::from(EXIT_REFUSED) => {
            return Err(Error::Refused { message: own() });
        }
        Some(code) if code == i32::from(EXIT_FAILURE) => {
            "failed, or set its result aside".to_owned()
        }
        Some(code) => format!("ended with the status {code}"),
        None => "was stopped by a signal".to_owned(),
    };
    Err(Error::Failed {
        message: format!("the bench {bench} {how}: {}", said.ending.text()),
    })
}

/// The tests that need no shell: on every system.
#[cfg(test)]
mod tests {
    use std::io::Cursor;
    use std::time::Duration;

    use super::*;
    use crate::test_support::TemporaryDirectory;

    /// The bench of the tests.
    pub(super) const BENCH: &str = "tiny";

    /// A repository that holds the bench of the tests, a library, and a program that does not
    /// run through the machine side.
    pub(super) fn repository() -> Result<TemporaryDirectory> {
        let root = TemporaryDirectory::create("bench-run")?;
        let runner = "[dependencies]\nbench-runner = { path = \"../shared\" }\n";
        root.write(
            &format!("bench/{BENCH}/{MANIFEST}"),
            &crate::test_support::package_manifest(BENCH, runner),
        )?;
        root.write(&format!("bench/{BENCH}/{PROGRAM_SOURCE}"), "fn main() {}\n")?;
        root.write(
            &format!("bench/library/{MANIFEST}"),
            &crate::test_support::package_manifest("library", runner),
        )?;
        root.write("bench/library/src/lib.rs", "\n")?;
        root.write(
            &format!("bench/alone/{MANIFEST}"),
            &crate::test_support::package_manifest("alone", ""),
        )?;
        root.write(&format!("bench/alone/{PROGRAM_SOURCE}"), "fn main() {}\n")?;
        Ok(root)
    }

    /// A run of the bench of the tests, asked with no setting and no variable.
    pub(super) fn base(bench: &str) -> Asked {
        Asked {
            bench: bench.to_owned(),
            trial: false,
            output: None,
            machine: Vec::new(),
            variables: Vec::new(),
            kept_lines: NonZeroUsize::MIN,
            end: END,
        }
    }

    /// How the runs of the tests look at their bench, and read once it ended.
    pub(super) const END: EndOfReading = EndOfReading {
        look_every: Duration::from_millis(20),
        after_end: Duration::from_millis(300),
        mark_wait: Duration::from_secs(30),
    };

    /// What `pass_on` keeps of `text`, at most `most` lines of each part.
    fn kept(text: &str, most: usize) -> Result<Said> {
        let most = NonZeroUsize::new(most).unwrap_or(NonZeroUsize::MIN);
        pass_on(Cursor::new(text), "tiny: ", most, &mut io::sink())
    }

    /// What the bench said of itself last runs to the end of its output, over several lines; a
    /// panic is kept from its head, without its note; at most the last lines asked of each; the
    /// file of the result named by its line.
    #[test]
    fn a_run_keeps_the_last_of_what_was_said() -> Result<()> {
        let refusal =
            "tiny: waiting\ntiny: the tree has changes:\n M a.rs\n?? b.txt (tree_changed)\n";
        let said = kept(refusal, 10)?;
        assert_eq!(
            said.of_the_bench.as_ref().map(Tail::text).as_deref(),
            Some("tiny: the tree has changes:\n M a.rs\n?? b.txt (tree_changed)")
        );
        let panic = "tiny: building\nthread 'main' panicked at src/main.rs:4:5:\nno core\nnote: \
                     run with `RUST_BACKTRACE=1` environment variable to display a backtrace\n";
        assert_eq!(
            kept(panic, 10)?.ending.text(),
            "thread 'main' panicked at src/main.rs:4:5:\nno core"
        );
        // At most two lines: the end, the reason with it.
        assert_eq!(
            kept(refusal, 2)?
                .of_the_bench
                .as_ref()
                .map(Tail::text)
                .as_deref(),
            Some(" M a.rs\n?? b.txt (tree_changed)")
        );
        // No line of the bench nor panic: the last line that is not a note.
        assert_eq!(
            kept("error: could not compile\nnote: see above\n", 10)?
                .ending
                .text(),
            "error: could not compile"
        );
        // The file of the result as its line writes it, the shell word of the bench, but the
        // line break: a space at the end of the name is its own.
        let root = Path::new(BENCH_TARGET);
        let word = bench_runner::output_word(&root.join("x .json "), root, None);
        let ended = kept(
            &format!(
                "tiny: wrote x\ntiny: {}{word}\r\n",
                bench_runner::RESULT_HEAD
            ),
            10,
        )?;
        assert_eq!(ended.result.as_deref(), Some(word.as_str()));
        assert!(word.ends_with(" '"), "{word}");
        Ok(())
    }

    /// The variables of a bench are `NAME=value`, `T3DD_` then capitals, digits and `_`: those
    /// the three benches that need one read are; a variable of the machine side is refused with
    /// the argument of its setting, whatever its case; an empty name, no `=`, another name (one
    /// that changes a build or where programs are found, a name in small letters), and a value
    /// with a quote, a backslash or a character of control are refused too.
    #[test]
    fn the_variables_of_a_bench_are_its_own() -> Result<()> {
        let words =
            |list: &[&str]| -> Vec<String> { list.iter().map(|word| (*word).to_owned()).collect() };
        assert_eq!(
            given_variables(&words(&[
                "T3DD_GPU_PLAN_HEAD=abc=d",
                "T3DD_GPU_COPIES_HEAD=",
                "T3DD_ORDONNANCEUR_PART=tir",
                "T3DD_ORDONNANCEUR_HEAD=main~2"
            ]))?
            .len(),
            4
        );
        let cooldown = format!("{}=7", bench_runner::COOLDOWN.variable);
        let small = cooldown.to_ascii_lowercase();
        for (word, said) in [
            (cooldown.as_str(), "give the argument cooldown_seconds"),
            (small.as_str(), "give the argument cooldown_seconds"),
            ("T3DD_BENCH_ABSENT=1", "no setting of the machine side"),
            ("=1", "its name is empty"),
            ("NAME", "NAME=value"),
            ("RUSTFLAGS=-Copt-level=0", "capitals, digits and _"),
            ("PATH=/tmp", "capitals, digits and _"),
            ("DYLD_INSERT_LIBRARIES=x", "capitals, digits and _"),
            ("T3DD_head=x", "capitals, digits and _"),
            ("T3DD_A B=x", "capitals, digits and _"),
            ("T3DD_A=a\nb", "line"),
            ("T3DD_A=a\tb", "control"),
            ("T3DD_A=a\u{7}b", "control"),
            ("T3DD_A=it's", "escaped in its JSON"),
            ("T3DD_A=say \"x\"", "escaped in its JSON"),
            ("T3DD_A=a\\b", "escaped in its JSON"),
        ] {
            let refused = given_variables(&words(&[word]));
            assert!(
                matches!(&refused, Err(Error::Usage(message)) if message.contains(said)),
                "{word}: {refused:?}"
            );
        }
        Ok(())
    }

    /// The launch the tool writes for a bench is the one the benches write for themselves.
    #[test]
    fn the_launch_of_a_bench_is_the_tool_s() {
        assert_eq!(
            launch_text("prep-ecs"),
            "cargo run --locked --manifest-path bench/prep-ecs/Cargo.toml --target-dir \
             target/bench/prep-ecs --"
        );
    }

    /// A repository without `bench/` holds no bench: refused as such (2), not a failure.
    #[test]
    fn a_repository_without_benches_runs_none() -> Result<()> {
        let root = TemporaryDirectory::create("bench-run-none")?;
        let refused = launch(&base(BENCH), root.path(), root.path()).err();
        assert!(
            matches!(&refused, Some(Error::Usage(message)) if message.contains("not a bench")),
            "{refused:?}"
        );
        Ok(())
    }

    /// Where a run writes its result: the file given; the raw folder of a trial given none, its
    /// date in its place; the bench's own file otherwise.
    #[test]
    fn a_run_says_where_its_result_goes() -> Result<()> {
        let root = repository()?;
        let mut asked = Asked {
            trial: true,
            ..base(BENCH)
        };
        let raw = format!(
            "{}/{}/{BENCH}/<date>/{}",
            bench_runner::RESULTS,
            bench_runner::RAW,
            bench_runner::TRIAL_OUTPUT
        );
        assert_eq!(
            result_place(&asked, &launch(&asked, root.path(), root.path())?),
            raw
        );
        asked.output = Some(PathBuf::from("bench/resultats/brut/mine.json"));
        assert_eq!(
            result_place(&asked, &launch(&asked, root.path(), root.path())?),
            "bench/resultats/brut/mine.json"
        );
        asked.output = None;
        asked.trial = false;
        let own = result_place(&asked, &launch(&asked, root.path(), root.path())?);
        assert!(own.contains(bench_runner::RESULTS), "{own}");
        Ok(())
    }

    /// A name that is not a bench of `bench/` is refused: a path, a name that is not the one the
    /// folder holds, a folder without a project, a library, a program that does not run through
    /// the machine side; the output is given from the root.
    #[test]
    fn only_a_bench_of_the_folder_runs() -> Result<()> {
        let root = repository()?;
        for refused in [
            "", ".", "..", "./tiny", "tiny/", "tiny/src", "/tiny", "TINY", "absent", "library",
            "alone",
        ] {
            assert!(
                matches!(
                    launch(&base(refused), root.path(), root.path()),
                    Err(Error::Usage(_))
                ),
                "{refused}"
            );
        }
        let with_output = Asked {
            output: Some(PathBuf::from("result.json")),
            ..base(BENCH)
        };
        let launched = launch(&with_output, &root.path().join("bench"), root.path())?;
        assert_eq!(
            launched.all_words().last().map(PathBuf::from),
            Some(PathBuf::from(format!("{BENCH_FOLDER}/result.json")))
        );
        Ok(())
    }

    /// The status of the event of the end: the exit status read unsigned on 32 bits (a status
    /// of Windows such as an exception, negative as a signed number, is its unsigned value), and
    /// a value of its own for a signal and for an end not known.
    #[test]
    fn the_end_of_a_run_says_its_status() {
        assert_eq!(Ending::Exited(3).word(), 3);
        assert_eq!(Ending::Exited(-1_073_741_819).word(), 0xC000_0005);
        assert_eq!(Ending::Signalled.word(), STOPPED_BY_A_SIGNAL);
        assert_eq!(Ending::Unknown.word(), END_UNKNOWN);
        assert_ne!(STOPPED_BY_A_SIGNAL, END_UNKNOWN);
    }

    /// A run whose Cargo does not start says its start, then its end, not known, and fails.
    #[test]
    fn every_start_has_its_end() -> Result<()> {
        let root = repository()?;
        let tools = TemporaryDirectory::create("bench-run-absent")?;
        let around =
            crate::test_support::surroundings(&tools, &tools.path().join("no-such-cargo"), |_| {
                false
            });
        let mut seen = Vec::new();
        let ran = run(
            &base(BENCH),
            root.path(),
            root.path(),
            &around,
            &mut io::sink(),
            &mut |event| seen.push(event),
        );
        assert!(ran.is_err(), "{ran:?}");
        assert_eq!(
            seen,
            [
                RunEvent::Started { trial: false },
                RunEvent::Ended(Ending::Unknown)
            ]
        );
        Ok(())
    }
}

/// A bench run end to end, with a Cargo that writes what it receives (its words and the
/// variables it is given) and ends as it is told, a lock of the machine of its own (a test never
/// looks at the machine's), and each end provoked once, each by a script of its own.
#[cfg(all(test, unix))]
mod shell_tests {
    use std::fs::File;
    use std::time::Duration;

    use super::tests::{BENCH, base, repository};
    use super::*;
    use crate::error::Answer;
    use crate::settings::{MachineGiven, PROJECT_FILE, Session, machine_values, resolve};
    use crate::test_support::{
        StopsWhenDropped, TemporaryDirectory, executable_script, process_exists, within,
    };

    /// Where the fake Cargo writes what it receives.
    const RECORD: &str = "received.txt";

    /// A Cargo named `name` that writes its words, then the variables `T3DD_*` it sees, in
    /// `RECORD`, says each line of `said` on its error stream and `out` on its output, then ends
    /// as `end` says (`exit 0`, `kill -KILL $$`).
    fn fake_cargo(
        folder: &TemporaryDirectory,
        name: &str,
        said: &[&str],
        end: &str,
    ) -> Result<PathBuf> {
        let record = folder.path().join(RECORD);
        let record = record.display();
        // What it says, as it is, read from a file of its own: no quoting of the shell to mind.
        let said_file = format!("{name}.said");
        folder.write(&said_file, &format!("building\n{}\n", said.join("\n")))?;
        let said_file = folder.path().join(said_file);
        executable_script(
            folder,
            name,
            &format!(
                "printf '%s\\n' \"$*\" > '{record}'\nenv | grep '^T3DD_' | sort >> '{record}'\necho 'printed on its output'\ncat '{}' >&2\n{end}\n",
                said_file.display()
            ),
        )
    }

    /// The run `given` asks for in the repository `root`, its settings resolved as a call
    /// resolves them: the default, the project file, then the call.
    fn asked(root: &TemporaryDirectory, given: &MachineGiven<'_>, trial: bool) -> Result<Asked> {
        let mut session = Session::new();
        given.give(&mut session)?;
        let resolved = resolve(root.path(), &session).map_err(|error| Error::Failed {
            message: format!("{error:?}"),
        })?;
        Ok(Asked {
            trial,
            machine: machine_values(&resolved, bench_runner::SETTINGS)?,
            kept_lines: NonZeroUsize::new(20).unwrap_or(NonZeroUsize::MIN),
            ..base(BENCH)
        })
    }

    /// Runs `asked` in `root` with the Cargo `cargo` and the lock of `tools`; what it ran, and
    /// its events.
    fn run_with(
        asked: &Asked,
        root: &TemporaryDirectory,
        tools: &TemporaryDirectory,
        cargo: &Path,
    ) -> (Result<Ran>, Vec<RunEvent>) {
        let mut seen = Vec::new();
        let ran = run(
            asked,
            root.path(),
            root.path(),
            &crate::test_support::surroundings(tools, cargo, |_| false),
            &mut io::sink(),
            &mut |event| seen.push(event),
        );
        (ran, seen)
    }

    /// A value the project file writes reaches the bench run, by its variable: the pause after
    /// the builds and the changes of the clock, which no command gave a bench before; the call
    /// goes over the project; every other setting of the machine side is given its default; the
    /// variables of the bench's own reach it too. The run says its start and its end, and gives
    /// the file its last line names.
    #[test]
    fn a_setting_of_the_project_file_reaches_the_bench_run() -> Result<()> {
        let root = repository()?;
        let tools = TemporaryDirectory::create("bench-run-tools")?;
        root.write(
            PROJECT_FILE,
            "format = \"t3dd.settings.v1\"\n\n[values]\n\"dev.bench.cooldown_seconds\" = 7\n\"dev.bench.clock_step_changes\" = 1234\n\"dev.bench.noise_iqr_permille\" = 3000\n",
        )?;
        let given = MachineGiven {
            noise_iqr_permille: Some(1500),
            ..MachineGiven::default()
        };
        let result = format!(
            "tiny: {}bench/resultats/brut/tiny/x/trial.json",
            bench_runner::RESULT_HEAD
        );
        let cargo = fake_cargo(&tools, "cargo", &["tiny: measured", &result], "exit 0")?;
        let asked = Asked {
            variables: vec![("T3DD_GPU_PLAN_HEAD".to_owned(), "abc".to_owned())],
            ..asked(&root, &given, true)?
        };
        let (ran, events) = run_with(&asked, &root, &tools, &cargo);
        let ran = ran?;
        let received = tools.read(RECORD)?;
        let mut lines = received.lines();
        assert_eq!(
            lines.next(),
            Some(
                "run --locked --manifest-path bench/tiny/Cargo.toml --target-dir \
                 target/bench/tiny -- --trial"
            )
        );
        let variables: Vec<&str> = lines.collect();
        for expected in [
            "T3DD_BENCH_COOLDOWN_SECONDS=7",
            "T3DD_BENCH_CLOCK_STEP_CHANGES=1234",
            "T3DD_BENCH_NOISE_IQR_PERMILLE=1500",
            "T3DD_BENCH_LOAD_LIMIT_PERCENT=auto",
            "T3DD_GPU_PLAN_HEAD=abc",
        ] {
            assert!(variables.contains(&expected), "{expected}: {variables:?}");
        }
        assert_eq!(
            variables.len(),
            bench_runner::SETTINGS.len() + 1,
            "{variables:?}"
        );
        assert!(
            ran.line.contains("T3DD_BENCH_COOLDOWN_SECONDS=7 "),
            "{}",
            ran.line
        );
        assert!(ran.line.contains("T3DD_GPU_PLAN_HEAD=abc "), "{}", ran.line);
        assert!(ran.line.ends_with("-- --trial"), "{}", ran.line);
        assert_eq!(
            ran.result.as_deref(),
            Some("bench/resultats/brut/tiny/x/trial.json")
        );
        assert_eq!(
            events,
            [
                RunEvent::Started { trial: true },
                RunEvent::Ended(Ending::Exited(0))
            ]
        );
        Ok(())
    }

    /// One bench at a time: another that holds the lock of the machine makes the run refuse,
    /// `machine_locked`, before anything is built, and nothing starts.
    #[test]
    fn a_run_refuses_while_another_bench_holds_the_machine() -> Result<()> {
        let root = repository()?;
        let tools = TemporaryDirectory::create("bench-run-tools")?;
        let lock = crate::test_support::machine_lock(&tools);
        let held = File::create(&lock).map_err(Error::io("create", &lock))?;
        held.try_lock().map_err(|error| Error::Failed {
            message: error.to_string(),
        })?;
        let cargo = fake_cargo(&tools, "cargo", &["tiny: measured"], "exit 0")?;
        let asked = asked(&root, &MachineGiven::default(), true)?;
        let (refused, events) = run_with(&asked, &root, &tools, &cargo);
        assert!(
            matches!(
                refused.as_ref().map_err(Error::answer),
                Err(Answer::Refused {
                    reason: "machine_locked"
                })
            ),
            "{refused:?}"
        );
        assert!(!tools.path().join(RECORD).exists(), "nothing ran");
        assert!(events.is_empty(), "{events:?}");
        // Released, the machine is free again: the lock seen free is not kept by the tool.
        // Unlocked before it is closed: a process another test starts at that moment shares the
        // open file until it runs its program, and closing alone would leave the lock held.
        held.unlock().map_err(Error::io("unlock", &lock))?;
        drop(held);
        for _ in 0..2 {
            run_with(&asked, &root, &tools, &cargo).0?;
        }
        Ok(())
    }

    /// Fixed (test): the longest the run of the test is waited for: only the bound of a
    /// defect, below the sleep of the program left running, so that a run that waits for that
    /// program fails at once past it, not once the program ends.
    const RUN_DEFECT_WAIT: Duration = Duration::from_secs(60);

    /// Fixed (test): the bound of the mark in the test of a program left running: a few
    /// seconds, far below the bound of the run, so that a mark missed ends the run before that
    /// bound rather than holding it there. The test does not check the mark, which a loaded
    /// machine may make it miss.
    const LEFT_RUNNING_MARK_WAIT: Duration = Duration::from_secs(5);

    /// A program the bench leaves running, which holds its error stream, does not hold the run:
    /// the end of the bench decides, and the run answers once it read for its delay after it.
    ///
    /// Proved by a condition, not by a duration on the wall clock: the program still runs when
    /// the run answers, so the run did not wait for the end of the stream it holds. A bound on
    /// the time of the run also counted the start of each process, which a loaded machine
    /// stretches (M. Fowler, « Eradicating Non-Determinism in Tests »,
    /// martinfowler.com/articles/nonDeterminism.html: never a bare duration for what a
    /// condition tells).
    #[test]
    fn a_program_the_bench_leaves_running_does_not_hold_the_run() -> Result<()> {
        let root = repository()?;
        let tools = TemporaryDirectory::create("bench-run-tools")?;
        let number = tools.path().join("left-running.pid");
        // Nothing is left behind, however the test ends.
        let mut left_running = StopsWhenDropped(vec![number.clone()]);
        let cargo = fake_cargo(
            &tools,
            "cargo",
            &["tiny: measured"],
            &format!(
                "sleep {} &\necho $! > '{}'\nexit 0",
                crate::test_support::LEFT_RUNNING_SECONDS,
                number.display()
            ),
        )?;
        let asked = Asked {
            end: EndOfReading {
                mark_wait: LEFT_RUNNING_MARK_WAIT,
                ..super::tests::END
            },
            ..asked(&root, &MachineGiven::default(), true)?
        };
        let (ran, events) = within(RUN_DEFECT_WAIT, &mut left_running, || {
            run_with(&asked, &root, &tools, &cargo)
        });
        ran?;
        let left = fs::read_to_string(&number).map_err(Error::io("read", &number))?;
        assert!(
            process_exists(left.trim()),
            "the run waited for the end of the program its bench left running"
        );
        assert_eq!(events.last(), Some(&RunEvent::Ended(Ending::Exited(0))));
        Ok(())
    }

    /// Fixed (test): a bound of the mark no reading keeps: the reading checks it before it waits
    /// for anything, so the mark is always missed, whatever the load.
    const MARK_NEVER_WAITED: Duration = Duration::from_nanos(1);

    /// A mark of the end missed is said: by the field of the result, and by a warning on the
    /// progress stream that names the setting. Missed always, by a bound the reading passes
    /// before it waits; whether the lines of the bench still come is not checked, the reading
    /// past the mark being bounded by the grace.
    #[test]
    fn a_missed_mark_is_said_in_the_result_and_the_progress() -> Result<()> {
        let root = repository()?;
        let tools = TemporaryDirectory::create("bench-run-tools")?;
        let cargo = fake_cargo(&tools, "cargo", &["tiny: measured"], "exit 0")?;
        let asked = Asked {
            end: EndOfReading {
                mark_wait: MARK_NEVER_WAITED,
                ..super::tests::END
            },
            ..asked(&root, &MachineGiven::default(), true)?
        };
        let mut progress = Vec::new();
        let ran = run(
            &asked,
            root.path(),
            root.path(),
            &crate::test_support::surroundings(&tools, &cargo, |_| false),
            &mut progress,
            &mut |_| {},
        )?;
        assert!(ran.mark_missed);
        let said = String::from_utf8_lossy(&progress);
        assert!(
            said.contains("warning: ") && said.contains("dev.bench.end_mark_wait_ms"),
            "{said}"
        );
        Ok(())
    }

    /// With no grace after the end, what the bench wrote before it ended is still given: its
    /// last line names the file of its result. Read up to the mark of the end, whatever the
    /// load of the machine (the order of the worst case is proved in `process`).
    #[test]
    fn nothing_read_before_the_end_is_lost() -> Result<()> {
        let root = repository()?;
        let tools = TemporaryDirectory::create("bench-run-tools")?;
        let result = format!("tiny: {}bench/x.json", bench_runner::RESULT_HEAD);
        let cargo = fake_cargo(&tools, "cargo", &["tiny: measured", &result], "exit 0")?;
        let asked = Asked {
            end: EndOfReading {
                after_end: Duration::ZERO,
                ..super::tests::END
            },
            ..asked(&root, &MachineGiven::default(), true)?
        };
        let (ran, _) = run_with(&asked, &root, &tools, &cargo);
        assert_eq!(ran?.result.as_deref(), Some("bench/x.json"));
        Ok(())
    }

    /// The end of the bench is the answer of the run: a refusal with the reason at the end of
    /// what the bench said of itself last, over several lines; a usage error; a failure; Cargo
    /// failing before the bench ran; a panic, said from its head without its note; a signal.
    /// What the bench prints on its output never reaches what the run keeps.
    #[test]
    fn the_end_of_the_bench_is_the_answer() -> Result<()> {
        let root = repository()?;
        let tools = TemporaryDirectory::create("bench-run-tools")?;
        let asked = asked(&root, &MachineGiven::default(), false)?;
        // A refusal as the machine side of the benches writes it: over several lines, the
        // changes of the tree one a line, the reason at the end.
        let refused_tree = format!(
            "{BENCH}{}{}",
            bench_runner::AFTER_THE_NAME,
            bench_runner::refused(
                bench_runner::Reason::TreeChanged,
                "the working tree has changes; a measure is taken on a commit:\n M \
                 bench/tiny/src/main.rs\n?? notes.txt"
                    .to_owned(),
            )
            .message()
        );
        // A panic as the standard library writes it: where, the message, then its note.
        let panic = "thread 'main' panicked at src/main.rs:4:5:\nthe timed program found no \
                     core\nnote: run with `RUST_BACKTRACE=1` environment variable to display a \
                     backtrace";
        let exit = |status: u8| format!("exit {status}");
        // Each: what is said, how it ends, the answer, what the answer keeps and leaves out.
        for (name, said, end, answer, kept, left_out) in [
            (
                "refused",
                &["tiny: waiting for a quiet machine", refused_tree.as_str()][..],
                exit(EXIT_REFUSED),
                Answer::Refused {
                    reason: "tree_changed",
                },
                &["has changes", "?? notes.txt (tree_changed)"][..],
                &["waiting", "printed on its output"][..],
            ),
            (
                "usage",
                &["tiny: unknown argument '-x'; usage: [--trial] [--output <file>]"][..],
                exit(EXIT_USAGE),
                Answer::Invalid,
                &["unknown argument"][..],
                &["building"][..],
            ),
            (
                "failed",
                &["tiny: the run failed"][..],
                exit(EXIT_FAILURE),
                Answer::Failed,
                &["tiny: the run failed"][..],
                &["building"][..],
            ),
            (
                "not-built",
                &["error: could not compile `tiny` (bin \"tiny\") due to 1 previous error"][..],
                exit(101),
                Answer::Failed,
                &["could not compile"][..],
                &["building"][..],
            ),
            // A line of progress of the bench, then a panic: the panic is what is said, without
            // its note.
            (
                "panicked",
                &["tiny: building the timed program", panic][..],
                exit(101),
                Answer::Failed,
                &["panicked at src/main.rs:4:5:", "found no core"][..],
                &["RUST_BACKTRACE", "building the timed program"][..],
            ),
            (
                "signalled",
                &["tiny: measuring"][..],
                "kill -KILL $$".to_owned(),
                Answer::Failed,
                &["stopped by a signal", "tiny: measuring"][..],
                &["building"][..],
            ),
        ] {
            let cargo = fake_cargo(&tools, name, said, &end)?;
            let (ran, events) = run_with(&asked, &root, &tools, &cargo);
            let error = ran.err();
            assert_eq!(error.as_ref().map(Error::answer), Some(answer), "{name}");
            let message = error.map(|error| error.to_string()).unwrap_or_default();
            for part in kept {
                assert!(message.contains(part), "{name}: {part} in {message}");
            }
            for part in left_out {
                assert!(!message.contains(part), "{name}: {part} in {message}");
            }
            assert!(
                matches!(events.last(), Some(RunEvent::Ended { .. })),
                "{name}: {events:?}"
            );
        }
        Ok(())
    }

    /// The line of a run hides the home directory, as a result does, and replays: the file of
    /// the result is written from `"$HOME"`, which a shell reads back as the file given.
    #[test]
    fn the_line_of_a_run_replays_without_the_home_directory() -> Result<()> {
        let Some(home) = std::env::home_dir().filter(|home| home.parent().is_some()) else {
            return Ok(());
        };
        let root = repository()?;
        let file = home.join("result of a run.json");
        let asked = Asked {
            output: Some(file.clone()),
            trial: true,
            ..base(BENCH)
        };
        let line = launch(&asked, root.path(), root.path())?.line();
        assert!(!line.contains(&home.display().to_string()), "{line}");
        let word = line
            .split_once(&format!("{} ", bench_runner::OUTPUT_OPTION))
            .map(|(_, word)| word)
            .ok_or_else(|| Error::Failed {
                message: format!("no file of a result in {line}"),
            })?;
        let replayed = process::capture(
            Command::new("sh")
                .arg("-c")
                .arg(format!("printf '%s' {word}"))
                .env("HOME", &home),
        )?;
        assert_eq!(PathBuf::from(replayed), file);
        Ok(())
    }
}
