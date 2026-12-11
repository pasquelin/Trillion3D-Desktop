//! A bench of `bench/` run by the tool (`dev.bench.run`), with the settings of its machine side
//! resolved: the default, the project file of the repository, then the call.
//!
//! A bench reads the settings of its machine side from its variables, `T3DD_BENCH_*`
//! (`bench_runner::SETTINGS`). Run by hand, it reads only them, and a value of the project file
//! would not reach it. Run here, it is given every one of them, each as the settings
//! `dev.bench.*` resolve it for the call. In order:
//!
//! 1. refuses (2) a variable of the machine side set in the environment: the tool gives each of
//!    them, and one set there would have no effect, said by no one;
//! 2. refuses (2) a name that is not a bench of `bench/`: a folder of its own, whose program
//!    (`src/main.rs`) runs through the machine side of the benches (`bench-runner`);
//! 3. refuses (3, `machine_locked`) when another bench holds the lock of the machine, before
//!    anything is built: a build beside a measure would weigh on it. Only looked at, never held:
//!    the bench takes the lock itself when it starts, and refuses then when another took it
//!    meanwhile, so that one bench at a time runs on the machine;
//! 4. builds and runs the bench as its own record of how it is launched writes it, from the root
//!    of the repository (`cargo run --locked --manifest-path bench/<name>/Cargo.toml
//!    --target-dir target/bench/<name> --`), with `--trial` and `--output` when asked, and its
//!    variables. What it writes on either stream goes to the progress of the call;
//! 5. answers with the exit status of the bench, the one set of the tooling: 0 measured; 1 it
//!    failed, or set its result aside; 2 it did not understand its command line or a setting; 3
//!    refused, the reason at the end of its last line.

use std::ffi::OsStr;
use std::fs::{self, OpenOptions, TryLockError};
use std::io::{self, BufRead, BufReader, Write};
use std::path::{Path, PathBuf};
use std::process::{Command, ExitStatus, Stdio};

use conformity_check::layout::BENCH_FOLDER;
use conformity_check::toml_document::Document;

use crate::error::{EXIT_FAILURE, EXIT_REFUSED, EXIT_USAGE, Error, Result};
use crate::process;
use crate::workspace::MANIFEST;

/// The command a bench run is: it starts each line of its progress.
pub const RUN_COMMAND: &str = "dev.bench.run";

/// The argument of `dev.bench.run` that names the bench.
pub const BENCH_ARGUMENT: &str = "bench";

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

/// The option of a bench that makes its run a trial (`bench_runner::main`).
const TRIAL_OPTION: &str = "--trial";

/// The option of a bench that names the file of its result (`bench_runner::main`).
const OUTPUT_OPTION: &str = "--output";

/// What a bench run is asked to do.
#[derive(Debug, PartialEq, Eq)]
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
    /// Whether a variable is set in the environment of the call: the process's. A test gives an
    /// empty one, so that a `T3DD_BENCH_*` variable exported on its machine does not make the run
    /// refuse.
    pub is_set: &'a dyn Fn(&str) -> bool,
}

/// The launch of a bench: the words that follow Cargo, from the root of the repository, and the
/// variables it is given.
#[derive(Debug, PartialEq, Eq)]
pub struct Launch {
    /// The words that follow `cargo`.
    pub words: Vec<String>,
    /// The variables of the machine side, each with its value.
    pub variables: Vec<(&'static str, String)>,
}

impl Launch {
    /// The launch as a line a shell runs from the root of the repository: its variables, then
    /// Cargo and its words, each quoted when it needs it.
    pub fn line(&self) -> String {
        let mut line = String::new();
        for (variable, value) in &self.variables {
            line.push_str(variable);
            line.push('=');
            line.push_str(&bench_runner::quote(value));
            line.push(' ');
        }
        line.push_str(process::CARGO_PROGRAM);
        for word in &self.words {
            line.push(' ');
            line.push_str(&bench_runner::quote(word));
        }
        line
    }
}

/// The launch `asked` asks for, from the folder of the call `start`, in the repository whose
/// root is `root`; refused (2) a name that is not a bench of `bench/`. What a run and its dry run
/// refuse alike.
pub fn launch(asked: &Asked, start: &Path, root: &Path) -> Result<Launch> {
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
        words.push(TRIAL_OPTION.to_owned());
    }
    if let Some(output) = &asked.output {
        // The bench reads it from the root, where it runs: from the root when it lies under it.
        let output = start.join(output);
        words.push(OUTPUT_OPTION.to_owned());
        words.push(shown(output.strip_prefix(root).unwrap_or(&output)));
    }
    Ok(Launch {
        words,
        variables: asked.machine.clone(),
    })
}

/// The folder of the bench `name`, relative to the root `root`: refused (2) a name with a
/// separator, a folder that holds no project, a library, and a program that does not run
/// through the machine side.
fn bench_folder(root: &Path, name: &str) -> Result<PathBuf> {
    if name.is_empty() || name.contains(std::path::is_separator) || name == "." || name == ".." {
        return Err(Error::Usage(format!(
            "`{BENCH_ARGUMENT}` is the name of a folder of {BENCH_FOLDER}/, without a separator: \
             `{name}` is not"
        )));
    }
    let folder = Path::new(BENCH_FOLDER).join(name);
    let not_a_bench = |why: &str| {
        Error::Usage(format!(
            "`{name}` is not a bench of {BENCH_FOLDER}/: {why} (the build-time bench runs by \
             `dev.build_time.run_series`)"
        ))
    };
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
    if !root.join(&folder).join(PROGRAM_SOURCE).is_file() {
        return Err(not_a_bench(&format!(
            "it has no program ({PROGRAM_SOURCE}), it is a library the benches share"
        )));
    }
    let read = Document::read(&text)
        .map_err(|error| not_a_bench(&format!("its {MANIFEST} does not read, {error}")))?;
    if !read.holds(&["dependencies", MACHINE_SIDE]) {
        return Err(not_a_bench(&format!(
            "its program does not run through the machine side of the benches (no dependency on \
             {MACHINE_SIDE})"
        )));
    }
    Ok(folder)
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
    refuse_bench_variables(seat.is_set)?;
    let launch = launch(asked, start, root)?;
    refuse_a_held_machine(seat.lock)?;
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
    let (last, status) = run_saying(&mut command, progress)?;
    outcome(&asked.bench, status, &last)?;
    Ok(line)
}

/// Runs `command` to its end, its standard input closed and its error stream written on
/// `progress` line by line as it comes: its last line that is not empty, and its status. When
/// the progress cannot be written, the command is stopped and waited for before the error: a
/// bench never runs on behind the tool.
fn run_saying(command: &mut Command, progress: &mut dyn Write) -> Result<(String, ExitStatus)> {
    let mut child = command
        .stdin(Stdio::null())
        .stderr(Stdio::piped())
        .spawn()
        .map_err(process::spawn_error(command))?;
    let mut last = String::new();
    let said = match child.stderr.take() {
        Some(stream) => {
            let mut lines = BufReader::new(stream);
            let mut line = Vec::new();
            loop {
                line.clear();
                match lines.read_until(b'\n', &mut line) {
                    Ok(0) => break Ok(()),
                    Ok(_) => {}
                    Err(error) => {
                        break Err(Error::io("read", "the error stream of the bench")(error));
                    }
                }
                if let Err(error) = progress.write_all(&line) {
                    break Err(Error::io("write", "the progress stream")(error));
                }
                let text = String::from_utf8_lossy(&line);
                if !text.trim().is_empty() {
                    text.trim_end().clone_into(&mut last);
                }
            }
        }
        None => Err(Error::Failed {
            message: format!(
                "{} gave no error stream to read",
                process::describe(command)
            ),
        }),
    };
    if let Err(error) = said {
        // Stopped or already ended, the bench is waited for; the error read is the one said.
        let _stopped = child.kill().is_ok();
        let _waited = child.wait().is_ok();
        return Err(error);
    }
    let status = child
        .wait()
        .map_err(Error::io("wait for", process::describe(command)))?;
    Ok((last, status))
}

/// The answer of the bench `bench` that ended with `status`, its last line `last`: its exit
/// status kept, the reason of a refusal read at the end of its last line.
fn outcome(bench: &str, status: ExitStatus, last: &str) -> Result<()> {
    let code = status.code();
    if status.success() {
        return Ok(());
    }
    if code == Some(i32::from(EXIT_USAGE)) {
        return Err(Error::Usage(format!(
            "the bench {bench} did not understand its command line or a setting: {last}"
        )));
    }
    if code == Some(i32::from(EXIT_REFUSED)) {
        return Err(Error::Refused {
            message: last.to_owned(),
        });
    }
    let how = match code {
        Some(code) if code == i32::from(EXIT_FAILURE) => {
            "failed, or set its result aside".to_owned()
        }
        Some(code) => format!("ended with the status {code}"),
        None => "was stopped by a signal".to_owned(),
    };
    Err(Error::Failed {
        message: format!("the bench {bench} {how}: {last}"),
    })
}

/// Refuses (2) a variable of the machine side set in the environment (`is_set` says whether one
/// is): the tool gives each of them to the bench, from the settings `dev.bench.*`, and the one
/// set would have no effect. The message names the argument that replaces each.
fn refuse_bench_variables(is_set: &dyn Fn(&str) -> bool) -> Result<()> {
    let set: Vec<String> = bench_runner::SETTINGS
        .iter()
        .filter(|setting| is_set(setting.variable))
        .map(|setting| format!("{} (give the argument {})", setting.variable, setting.key))
        .collect();
    if set.is_empty() {
        return Ok(());
    }
    Err(Error::Usage(format!(
        "{RUN_COMMAND} gives the bench the settings of the machine from its arguments and the \
         project file, not from the environment; unset {}",
        set.join(", ")
    )))
}

/// Refuses (3, `machine_locked`) when another bench holds the lock of the machine at `lock`;
/// the lock is released as soon as it is seen free: the bench takes it itself.
fn refuse_a_held_machine(lock: &Path) -> Result<()> {
    let file = OpenOptions::new()
        .read(true)
        .write(true)
        .create(true)
        .truncate(false)
        .open(lock)
        .map_err(Error::io("open", lock))?;
    match file.try_lock() {
        Ok(()) => file.unlock().map_err(Error::io("unlock", lock)),
        Err(TryLockError::WouldBlock) => Err(Error::from(bench_runner::refused(
            bench_runner::Reason::MachineLocked,
            format!(
                "another bench holds the lock of the machine ({}): nothing is built beside it",
                lock.display()
            ),
        ))),
        Err(TryLockError::Error(error)) => Err(Error::io("lock", lock)(error)),
    }
}

#[cfg(all(test, unix))]
mod tests {
    //! A bench run end to end, with a Cargo that writes what it receives (its words and the
    //! variables of the machine side) and ends as it is told, a lock of the machine of its own (a
    //! test never looks at the machine's), and each exit status provoked once.

    use std::fs::File;
    use std::os::unix::fs::PermissionsExt as _;

    use super::*;
    use crate::error::Answer;
    use crate::settings::{MachineGiven, PROJECT_FILE, Session, machine_values, resolve};
    use crate::test_support::TemporaryDirectory;

    /// Where the fake Cargo writes what it receives.
    const RECORD: &str = "received.txt";

    /// The bench of the tests.
    const BENCH: &str = "tiny";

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

    /// A Cargo that writes its words, then the variables of the machine side it sees, in
    /// `RECORD`, says `said` on its error stream, and ends with `status`.
    fn fake_cargo(folder: &TemporaryDirectory, said: &str, status: u8) -> Result<PathBuf> {
        let record = folder.path().join(RECORD);
        let script = format!(
            "#!/bin/sh\nprintf '%s\\n' \"$*\" > '{}'\nenv | grep '^T3DD_BENCH_' | sort >> '{}'\nprintf '%s\\n' 'building' '{said}' >&2\nexit {status}\n",
            record.display(),
            record.display(),
        );
        folder.write("cargo", &script)?;
        let cargo = folder.path().join("cargo");
        fs::set_permissions(&cargo, fs::Permissions::from_mode(0o755))
            .map_err(Error::io("make executable", &cargo))?;
        Ok(cargo)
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

    /// Runs `asked` in `root` with the Cargo `cargo` and the lock of `tools`, in an empty
    /// environment.
    fn run_with(
        asked: &Asked,
        root: &TemporaryDirectory,
        tools: &TemporaryDirectory,
        cargo: &Path,
    ) -> Result<String> {
        let lock = tools.path().join("machine.flock");
        let seat = Seat {
            lock: &lock,
            cargo: cargo.as_os_str(),
            is_set: &|_| false,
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
        let cargo = fake_cargo(&tools, "measured", 0)?;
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
        let lock = tools.path().join("machine.flock");
        let held = File::create(&lock).map_err(Error::io("create", &lock))?;
        held.try_lock().map_err(|error| Error::Failed {
            message: error.to_string(),
        })?;
        let cargo = fake_cargo(&tools, "measured", 0)?;
        let refused = run_with(
            &asked(&root, &MachineGiven::default(), true)?,
            &root,
            &tools,
            &cargo,
        );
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
        run_with(
            &asked(&root, &MachineGiven::default(), true)?,
            &root,
            &tools,
            &cargo,
        )?;
        run_with(
            &asked(&root, &MachineGiven::default(), true)?,
            &root,
            &tools,
            &cargo,
        )?;
        Ok(())
    }

    /// The exit status of the bench is the answer of the run: a refusal with the reason its last
    /// line ends with, a usage error, a failure.
    #[test]
    fn the_exit_status_of_the_bench_is_the_answer() -> Result<()> {
        let root = repository()?;
        let tools = TemporaryDirectory::create("bench-run-tools")?;
        let asked = asked(&root, &MachineGiven::default(), false)?;
        for (said, status, answer) in [
            (
                "tiny: the working tree has changes (tree_changed)",
                EXIT_REFUSED,
                Answer::Refused {
                    reason: "tree_changed",
                },
            ),
            ("tiny: unknown argument", EXIT_USAGE, Answer::Invalid),
            ("tiny: the run failed", EXIT_FAILURE, Answer::Failed),
            ("error: could not compile", 101, Answer::Failed),
        ] {
            let cargo = fake_cargo(&tools, said, status)?;
            let error = run_with(&asked, &root, &tools, &cargo).err();
            assert_eq!(error.as_ref().map(Error::answer), Some(answer), "{said}");
            assert!(
                error.is_some_and(|error| error.to_string().contains(said)),
                "{said}"
            );
        }
        Ok(())
    }

    /// A variable of the machine side set in the environment is refused, by the argument that
    /// replaces it, before anything runs.
    #[test]
    fn a_variable_of_the_machine_side_set_is_refused() -> Result<()> {
        let root = repository()?;
        let tools = TemporaryDirectory::create("bench-run-tools")?;
        let cargo = fake_cargo(&tools, "measured", 0)?;
        let lock = tools.path().join("machine.flock");
        let seat = Seat {
            lock: &lock,
            cargo: cargo.as_os_str(),
            is_set: &|name| name == bench_runner::COOLDOWN.variable,
        };
        let refused = run(
            &asked(&root, &MachineGiven::default(), true)?,
            root.path(),
            root.path(),
            &seat,
            &mut io::sink(),
        );
        assert!(
            matches!(&refused, Err(Error::Usage(message)) if message.contains("cooldown_seconds")),
            "{refused:?}"
        );
        assert!(!tools.path().join(RECORD).exists(), "nothing ran");
        Ok(())
    }

    /// A name that is not a bench of `bench/` is refused: a path, a folder without a project, a
    /// library, a program that does not run through the machine side; the output is given from
    /// the root.
    #[test]
    fn only_a_bench_of_the_folder_runs() -> Result<()> {
        let root = repository()?;
        let base = |bench: &str| Asked {
            bench: bench.to_owned(),
            trial: false,
            output: None,
            machine: Vec::new(),
        };
        for refused in ["", "..", "tiny/src", "absent", "library", "alone"] {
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
}
