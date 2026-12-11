//! A bench of `bench/` run by the tool (`dev.bench.run`), with the settings of its machine side
//! resolved: the default, the project file of the repository, then the call.
//!
//! A bench reads the settings of its machine side from its variables, `T3DD_BENCH_*`
//! (`bench_runner::SETTINGS`). Run by hand, it reads only them, and a value of the project file
//! would not reach it. Run here, it is given every one of them, each as the settings
//! `dev.bench.*` resolve it for the call. A variable of the machine side set in the environment
//! is refused before (2), by the command and its dry run alike
//! (`crate::settings::refuse_machine_variables`): the tool gives each of them, and the one set
//! would have no effect, said by no one. Then, in order:
//!
//! 1. refuses (2) a name that is not a bench of `bench/`: a folder of its own, named as the
//!    folder is, whose program (`src/main.rs`) runs through the machine side of the benches
//!    (`bench-runner`);
//! 2. refuses (3, `machine_locked`) when another bench holds the lock of the machine, before
//!    anything is built: a build beside a measure would weigh on it. Only looked at, never held
//!    (`bench_runner::machine_free`): the bench takes the lock itself when it starts, and refuses
//!    then when another took it meanwhile, so that one bench at a time runs on the machine;
//! 3. builds and runs the bench as its own record of how it is launched writes it, from the root
//!    of the repository (`cargo run --locked --manifest-path bench/<name>/Cargo.toml
//!    --target-dir target/bench/<name> --`), with `--trial` and `--output` when asked, and its
//!    variables. What it writes on either stream goes to the progress of the call;
//! 4. answers with the exit status of the bench, the one set of the tooling: 0 measured, or the
//!    trial ran; 1 it failed, or set its result aside; 2 it did not understand its command line
//!    or a setting; 3 refused, the reason at the end of the last line the bench said of itself
//!    (`<name>: …`).

use std::ffi::OsStr;
use std::fs;
use std::io::{self, BufRead, Write};
use std::path::{Component, Path, PathBuf};
use std::process::{Command, ExitStatus, Stdio};

use conformity_check::layout::BENCH_FOLDER;
use conformity_check::toml_document::Document;

use crate::error::{EXIT_FAILURE, EXIT_REFUSED, EXIT_USAGE, Error, Result};
use crate::process;
use crate::workspace::MANIFEST;

/// The command a bench run is: it starts each line of its progress, and names it in a refusal.
pub const RUN_COMMAND: &str = "dev.bench.run";

/// The argument of `dev.bench.run` that names the bench.
const BENCH_ARGUMENT: &str = "bench";

/// The argument of `dev.bench.run` that names the file of its result.
pub const OUTPUT_ARGUMENT: &str = "output";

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
/// panicked, at the head of a panic (its default hook: `thread '<name>' panicked at <place>:`,
/// then the message on the lines below).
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
}

/// Where a bench run takes the machine, and what builds and runs the bench.
pub struct Seat<'a> {
    /// The lock of the machine: `bench_runner::machine_lock()`, but for a test, which must never
    /// look at the machine's.
    pub lock: &'a Path,
    /// The Cargo that builds and runs the bench.
    pub cargo: &'a OsStr,
}

/// The launch of a bench: the words that follow Cargo, from the root of the repository, and the
/// variables it is given.
pub struct Launch<'a> {
    /// The words that follow `cargo`.
    words: Vec<String>,
    /// The variables of the machine side, each with its value: those of the run asked.
    variables: &'a [(&'static str, String)],
}

impl Launch<'_> {
    /// The launch as a line a shell runs from the root of the repository: its variables, then
    /// Cargo and its words, each written for a shell as a result writes a replay, the personal
    /// paths hidden as a result hides them.
    pub fn line(&self) -> String {
        let mut line = String::new();
        for (variable, value) in self.variables {
            line.push_str(variable);
            line.push('=');
            line.push_str(&bench_runner::shell_word(value));
            line.push(' ');
        }
        line.push_str(&process::replay_line(&self.words));
        crate::provenance::hidden_personal(&line)
    }
}

/// The launch `asked` asks for, from the folder of the call `start`, in the repository whose
/// root is `root`; refused (2) a name that is not a bench of `bench/`. What a run and its dry run
/// refuse alike.
pub fn launch<'a>(asked: &'a Asked, start: &Path, root: &Path) -> Result<Launch<'a>> {
    let folder = bench_folder(root, &asked.bench)?;
    let shown = |path: &Path| path.display().to_string();
    let mut words: Vec<String> = RUN_WORDS.iter().map(|word| (*word).to_owned()).collect();
    words.extend([
        MANIFEST_OPTION.to_owned(),
        shown(&folder.join(MANIFEST)),
        TARGET_OPTION.to_owned(),
        shown(&Path::new(BENCH_TARGET).join(&asked.bench)),
        BENCH_WORDS.to_owned(),
    ]);
    if asked.trial {
        words.push(bench_runner::TRIAL_OPTION.to_owned());
    }
    if let Some(output) = &asked.output {
        // The bench reads it from the root, where it runs: from the root when it lies under it.
        let output = start.join(output);
        words.push(bench_runner::OUTPUT_OPTION.to_owned());
        words.push(shown(output.strip_prefix(root).unwrap_or(&output)));
    }
    Ok(Launch {
        words,
        variables: &asked.machine,
    })
}

/// The folder of the bench `name`, relative to the root `root`: refused (2) a name that is not
/// one plain folder name, a name the folders of `bench/` do not hold as it is written (a system
/// that does not tell capitals apart would find the folder, and the bench would build in a
/// second folder of its own), a folder that holds no project, a library, and a program that does
/// not run through the machine side.
fn bench_folder(root: &Path, name: &str) -> Result<PathBuf> {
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
    Ok(folder)
}

/// Whether the project in `folder`, its manifest `manifest`, is a bench: a program
/// (`src/main.rs`) that depends on the machine side of the benches, which reads the settings
/// [`run`] gives and says its lines as `<name>: …`. What `dev.bench.run` runs, and the projects
/// whose name `dev.bench.check` compares to their folder.
pub fn runs_through_the_machine_side(folder: &Path, manifest: &Document) -> bool {
    folder.join(PROGRAM_SOURCE).is_file() && depends_on_the_machine_side(manifest)
}

/// Whether the manifest `manifest` makes its package depend on the machine side of the benches.
fn depends_on_the_machine_side(manifest: &Document) -> bool {
    manifest.holds(&["dependencies", MACHINE_SIDE])
}

/// Where the run `asked` writes its result, as the words of its launch `launch` name it: the
/// file given; for a trial given none, the file of its raw folder, the date of the run in its
/// place; otherwise the bench's own file, under the results of the benches.
pub fn result_place(asked: &Asked, launch: &Launch<'_>) -> String {
    let given = launch
        .words
        .iter()
        .position(|word| word == bench_runner::OUTPUT_OPTION)
        .and_then(|at| launch.words.get(at + 1));
    match given {
        Some(file) => crate::provenance::hidden_personal(file),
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

/// Runs the bench `asked` from the folder of the call `start`, in the repository whose root is
/// `root`, on the seat `seat`; gives the line it ran. What the bench says goes to `progress`.
pub fn run(
    asked: &Asked,
    start: &Path,
    root: &Path,
    seat: &Seat,
    progress: &mut dyn Write,
) -> Result<String> {
    let launch = launch(asked, start, root)?;
    bench_runner::machine_free(seat.lock)?;
    let line = launch.line();
    process::say(progress, &format!("{RUN_COMMAND}: runs {line}"))?;
    let mut command = Command::new(seat.cargo);
    command
        .args(&launch.words)
        .envs(launch.variables.iter().map(|(name, value)| (*name, value)))
        .current_dir(root)
        // The standard output of the tool is its answer: what the bench prints goes beside its
        // progress.
        .stdout(Stdio::from(io::stderr()));
    let head = format!("{}{}", asked.bench, bench_runner::AFTER_THE_NAME);
    let (said, status) =
        process::run_reading_errors(&mut command, |lines| pass_on(lines, &head, progress))?;
    outcome(&asked.bench, status, &said)?;
    Ok(line)
}

/// What a bench run keeps of what was said, each part ended by the end of the output.
struct Said {
    /// What the bench said of itself last: from the last line that starts with its name
    /// ([`bench_runner::AFTER_THE_NAME`]) to the end, its lines kept, for a message of the bench
    /// may run over several (the changes of a tree, one a line, before the reason of a refusal).
    of_the_bench: Option<String>,
    /// How the run ended: from the last line the bench said of itself or the last head of a
    /// panic ([`PANICKED_AT`]), whichever came last, to the end, the notes left out
    /// ([`NOTE_HEAD`]); when there is neither, the last line that is not a note.
    ending: String,
}

/// Writes each line of `lines` on `progress` as it comes; keeps what the bench said of itself
/// last, after `head`, and how the run ended ([`Said`]). Empty lines are written, never kept.
fn pass_on(mut lines: impl BufRead, head: &str, progress: &mut dyn Write) -> Result<Said> {
    let mut line = Vec::new();
    let mut said = Said {
        of_the_bench: None,
        ending: String::new(),
    };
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
        let text = String::from_utf8_lossy(&line);
        let text = text.trim_end();
        if text.is_empty() {
            continue;
        }
        let of_the_bench = text.starts_with(head);
        if of_the_bench {
            text.clone_into(said.of_the_bench.get_or_insert_default());
        } else if let Some(kept) = &mut said.of_the_bench {
            kept.push('\n');
            kept.push_str(text);
        }
        if of_the_bench || text.contains(PANICKED_AT) {
            text.clone_into(&mut said.ending);
            ending_started = true;
        } else if !text.starts_with(NOTE_HEAD) {
            if ending_started {
                said.ending.push('\n');
                said.ending.push_str(text);
            } else {
                text.clone_into(&mut said.ending);
            }
        }
    }
}

/// The answer of the bench `bench` that ended with `status`, after saying `said`: its exit
/// status kept. A usage error and a refusal are the bench's own, said by what it said of itself
/// last, the reason of a refusal at its end; any other end (a failure, a panic, Cargo that failed
/// before the bench ran, a signal) is said by how the run ended.
fn outcome(bench: &str, status: ExitStatus, said: &Said) -> Result<()> {
    let own = said.of_the_bench.as_deref().unwrap_or(&said.ending);
    let how = match status.code() {
        _ if status.success() => return Ok(()),
        Some(code) if code == i32::from(EXIT_USAGE) => {
            return Err(Error::Usage(format!(
                "the bench {bench} did not understand its command line or a setting: {own}"
            )));
        }
        Some(code) if code == i32::from(EXIT_REFUSED) => {
            return Err(Error::Refused {
                message: own.to_owned(),
            });
        }
        Some(code) if code == i32::from(EXIT_FAILURE) => {
            "failed, or set its result aside".to_owned()
        }
        Some(code) => format!("ended with the status {code}"),
        None => "was stopped by a signal".to_owned(),
    };
    Err(Error::Failed {
        message: format!("the bench {bench} {how}: {}", said.ending),
    })
}

#[cfg(all(test, unix))]
mod tests {
    //! A bench run end to end, with a Cargo that writes what it receives (its words and the
    //! variables of the machine side) and ends as it is told, a lock of the machine of its own (a
    //! test never looks at the machine's), and each exit status provoked once, each by a script
    //! of its own.

    use std::fs::File;

    use super::*;
    use crate::error::Answer;
    use crate::settings::{MachineGiven, PROJECT_FILE, Session, machine_values, resolve};
    use crate::test_support::{TemporaryDirectory, executable_script};

    /// Where the fake Cargo writes what it receives.
    const RECORD: &str = "received.txt";

    /// The bench of the tests.
    const BENCH: &str = "tiny";

    /// The lock of the machine of the tests, in their folder of tools.
    const LOCK: &str = "machine.flock";

    /// A repository that holds the bench of the tests, a library, and a program that does not
    /// run through the machine side.
    fn repository() -> Result<TemporaryDirectory> {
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

    /// A Cargo named `name` that writes its words, then the variables of the machine side it
    /// sees, in `RECORD`, says each line of `said` on its error stream, and ends with `status`.
    fn fake_cargo(
        folder: &TemporaryDirectory,
        name: &str,
        said: &[&str],
        status: u8,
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
                "printf '%s\\n' \"$*\" > '{record}'\nenv | grep '^T3DD_BENCH_' | sort >> '{record}'\ncat '{}' >&2\nexit {status}\n",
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
            bench: BENCH.to_owned(),
            trial,
            output: None,
            machine: machine_values(&resolved, bench_runner::SETTINGS)?,
        })
    }

    /// Runs `asked` in `root` with the Cargo `cargo` and the lock of `tools`.
    fn run_with(
        asked: &Asked,
        root: &TemporaryDirectory,
        tools: &TemporaryDirectory,
        cargo: &Path,
    ) -> Result<String> {
        let lock = tools.path().join(LOCK);
        let seat = Seat {
            lock: &lock,
            cargo: cargo.as_os_str(),
        };
        run(asked, root.path(), root.path(), &seat, &mut io::sink())
    }

    /// A value the project file writes reaches the bench run, by its variable: the pause after
    /// the builds and the changes of the clock, which no command gave a bench before; the call
    /// goes over the project; every other setting of the machine side is given its default.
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
        let cargo = fake_cargo(&tools, "cargo", &["tiny: measured"], 0)?;
        let line = run_with(&asked(&root, &given, true)?, &root, &tools, &cargo)?;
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
        ] {
            assert!(variables.contains(&expected), "{expected}: {variables:?}");
        }
        assert_eq!(
            variables.len(),
            bench_runner::SETTINGS.len(),
            "{variables:?}"
        );
        assert!(line.contains("T3DD_BENCH_COOLDOWN_SECONDS=7 "), "{line}");
        assert!(line.ends_with("-- --trial"), "{line}");
        Ok(())
    }

    /// One bench at a time: another that holds the lock of the machine makes the run refuse,
    /// `machine_locked`, before anything is built.
    #[test]
    fn a_run_refuses_while_another_bench_holds_the_machine() -> Result<()> {
        let root = repository()?;
        let tools = TemporaryDirectory::create("bench-run-tools")?;
        let lock = tools.path().join(LOCK);
        let held = File::create(&lock).map_err(Error::io("create", &lock))?;
        held.try_lock().map_err(|error| Error::Failed {
            message: error.to_string(),
        })?;
        let cargo = fake_cargo(&tools, "cargo", &["tiny: measured"], 0)?;
        let asked = asked(&root, &MachineGiven::default(), true)?;
        let refused = run_with(&asked, &root, &tools, &cargo);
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
        // Released, the machine is free again: the lock seen free is not kept by the tool.
        // Unlocked before it is closed: a process another test starts at that moment shares the
        // open file until it runs its program, and closing alone would leave the lock held.
        held.unlock().map_err(Error::io("unlock", &lock))?;
        drop(held);
        for _ in 0..2 {
            run_with(&asked, &root, &tools, &cargo)?;
        }
        Ok(())
    }

    /// The exit status of the bench is the answer of the run: a refusal with the reason the last
    /// line the bench said of itself ends with, whatever comes after it, a usage error, a
    /// failure, and Cargo failing before the bench ran, said by its last line.
    #[test]
    fn the_exit_status_of_the_bench_is_the_answer() -> Result<()> {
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
        // Each: what is said, the status, the answer, what the answer keeps and leaves out.
        for (name, said, status, answer, kept, left_out) in [
            (
                "refused",
                &["tiny: waiting for a quiet machine", refused_tree.as_str()][..],
                EXIT_REFUSED,
                Answer::Refused {
                    reason: "tree_changed",
                },
                &["has changes", "?? notes.txt (tree_changed)"][..],
                &["waiting"][..],
            ),
            (
                "usage",
                &["tiny: unknown argument '-x'; usage: [--trial] [--output <file>]"][..],
                EXIT_USAGE,
                Answer::Invalid,
                &["unknown argument"][..],
                &["building"][..],
            ),
            (
                "failed",
                &["tiny: the run failed"][..],
                EXIT_FAILURE,
                Answer::Failed,
                &["tiny: the run failed"][..],
                &["building"][..],
            ),
            (
                "not-built",
                &["error: could not compile `tiny` (bin \"tiny\") due to 1 previous error"][..],
                101,
                Answer::Failed,
                &["could not compile"][..],
                &["building"][..],
            ),
            // A line of progress of the bench, then a panic: the panic is what is said, without
            // its note.
            (
                "panicked",
                &["tiny: building the timed program", panic][..],
                101,
                Answer::Failed,
                &["panicked at src/main.rs:4:5:", "found no core"][..],
                &["RUST_BACKTRACE", "building the timed program"][..],
            ),
        ] {
            let cargo = fake_cargo(&tools, name, said, status)?;
            let error = run_with(&asked, &root, &tools, &cargo).err();
            assert_eq!(error.as_ref().map(Error::answer), Some(answer), "{name}");
            let message = error.map(|error| error.to_string()).unwrap_or_default();
            for part in kept {
                assert!(message.contains(part), "{name}: {part} in {message}");
            }
            for part in left_out {
                assert!(!message.contains(part), "{name}: {part} in {message}");
            }
        }
        Ok(())
    }

    /// A repository without `bench/` holds no bench: refused as such (2), not a failure.
    #[test]
    fn a_repository_without_benches_runs_none() -> Result<()> {
        let root = TemporaryDirectory::create("bench-run-none")?;
        let asked = Asked {
            bench: BENCH.to_owned(),
            trial: false,
            output: None,
            machine: Vec::new(),
        };
        let refused = launch(&asked, root.path(), root.path()).err();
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
        let mut asked = asked(&root, &MachineGiven::default(), true)?;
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
        let base = |bench: &str| Asked {
            bench: bench.to_owned(),
            trial: false,
            output: None,
            machine: Vec::new(),
        };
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
            launched.words.last().map(String::as_str),
            Some("bench/result.json")
        );
        Ok(())
    }

    /// The line of a run hides the home directory, as a result does.
    #[test]
    fn the_line_of_a_run_hides_the_home_directory() -> Result<()> {
        let Some(home) = std::env::home_dir().filter(|home| home.parent().is_some()) else {
            return Ok(());
        };
        let root = repository()?;
        let asked = Asked {
            output: Some(home.join("result.json")),
            ..asked(&root, &MachineGiven::default(), true)?
        };
        let line = launch(&asked, root.path(), root.path())?.line();
        assert!(!line.contains(&home.display().to_string()), "{line}");
        assert!(line.contains("<home>"), "{line}");
        Ok(())
    }
}
