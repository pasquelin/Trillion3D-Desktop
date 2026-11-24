//! A series of the build-time measure (`dev.build_time.run_series`, run until the commands of
//! the tooling as `cargo xtask build-time series`): one measure, run alone on a quiet machine,
//! its result written with the conditions it ran in.
//!
//! The machine side is the one of the benches (`bench_runner`): the lock of the machine, the
//! refusals, the wait for a quiet machine, the conditions before and after, the personal
//! paths hidden, one result never written over a file. The series times its builds itself,
//! in this process: the measure runs between the conditions read before and after. In order:
//!
//! 1. reads its arguments and the settings of the machine side, and checks the measure as the
//!    measure checks itself (its workspace, its crate, its build directory, its seed); refuses
//!    (2) what it does not understand, and a variable of the machine side set in the
//!    environment (the series reads its options alone), before any lock, any wait and any
//!    file written;
//! 2. refuses (3) a file of the series that exists already, and a folder of results git sees
//!    (neither ignored nor outside the repository): a measure copies the tree as git sees it,
//!    and a result there would be copied into the next one;
//! 3. takes the lock of the machine, and refuses when another bench, a compiler (unless
//!    allowed) runs, or when the tree has changes (out of a trial);
//! 4. waits for a quiet machine (no pause before: no build comes before the wait, the build
//!    that primes the measure is in it), then refuses again what step 3 refuses;
//! 5. reads the conditions, runs the measure, reads the conditions again;
//! 6. reads the commit, the tree and the programs again: what changed sets the result aside;
//! 7. writes one result, `<name>.json` (`t3dd.bench-run.v1`, the result of the measure,
//!    `t3dd.build-time.v2`, in it), and what the measure said, `<name>.log`, both with the
//!    personal paths hidden. A result set aside goes to `<name>.failed.json`.
//!
//! Exit status: 0 measured; 1 the measure failed, or its result was set aside; 2 a command line
//! or a setting not understood, or a path that cannot be hidden in a result (the home
//! directory, the user's name, the folder of the results: not text, or holding a character a
//! JSON text escapes); 3 refused, the reason at the end of the message. A series
//! stopped by a signal gives no status of its own: the system's, and the lock of the machine
//! is released by the system.

use std::ffi::OsStr;
use std::fs;
use std::io::{self, Write};
use std::path::{Path, PathBuf};
use std::time::Instant;

use bench_runner::serde_json;
use bench_runner::{About, MachineSettings, Reason, Session, Stop, Written, refused};

use super::Options;
use crate::cli;
use crate::error::{Error, Result};
use crate::json::Value;
use crate::process;

/// The bench the series is: its folder under `bench/`, and its name in a result.
const BENCH: &str = "temps-de-build";

/// Where the files of a series go by default, relative to the root of the repository, in a
/// folder of the date: ignored by git, so that no measure copies them.
const DEFAULT_RESULTS: &str = "bench/resultats/brut/temps-de-build";

/// The target directory a replay names when a measure failed before saying its own: the one
/// of a workspace that sets none.
const FALLBACK_TARGET: &str = "target";

/// The extensions of the files of a series: its result, what the measure said, its result set
/// aside, its result kept when it could not be written.
const RESULT_EXTENSION: &str = "json";
const LOG_EXTENSION: &str = "log";
const FAILED_EXTENSION: &str = "failed.json";
const UNWRITTEN_EXTENSION: &str = "unwritten.json";

/// What a series is asked to do.
#[derive(Debug, PartialEq, Eq)]
pub struct SeriesOptions {
    /// The name of the series: the name of its files.
    pub name: String,
    /// The measure it runs; its output is the series' own.
    pub measure: Options,
    /// The folder of its files, as given; `None` for the default.
    pub results_dir: Option<PathBuf>,
    /// Whether it is a trial: it proves the series runs, it is not a measure.
    pub trial: bool,
    /// The settings of the machine side given, by their variables (`bench_runner::SETTINGS`).
    pub machine: Vec<(&'static str, String)>,
}

impl SeriesOptions {
    /// The settings of the machine side this series reads: those given, the defaults for the
    /// others.
    pub fn machine_settings(&self) -> std::result::Result<MachineSettings, Stop> {
        MachineSettings::read(&|name: &str| {
            Ok(self
                .machine
                .iter()
                .find(|(variable, _)| *variable == name)
                .map(|(_, value)| value.clone()))
        })
    }
}

/// Where a series takes the machine, and what runs its builds.
pub struct Seat<'a> {
    /// The lock of the machine: `bench_runner::machine_lock()`, but for a test, which must never
    /// hold the machine.
    pub lock: &'a Path,
    /// The Cargo that runs the measured builds.
    pub cargo: &'a OsStr,
    /// Whether a variable is set in the environment of the series: the process's. A test gives
    /// an empty one, so that a `T3DD_BENCH_*` variable exported on its machine does not make
    /// the series refuse.
    pub is_set: &'a dyn Fn(&str) -> bool,
}

/// The files of a series.
struct Files {
    folder: PathBuf,
    result: PathBuf,
    log: PathBuf,
    failed: PathBuf,
    unwritten: PathBuf,
}

impl Files {
    fn in_folder(folder: PathBuf, name: &str) -> Self {
        let file = |extension: &str| folder.join(format!("{name}.{extension}"));
        Self {
            result: file(RESULT_EXTENSION),
            log: file(LOG_EXTENSION),
            failed: file(FAILED_EXTENSION),
            unwritten: file(UNWRITTEN_EXTENSION),
            folder,
        }
    }
}

/// Runs the series `series` of the workspace that holds `start`, on the seat `seat`; gives the
/// file of its result. What it says goes to `progress`, and into its log.
pub fn run(
    series: &SeriesOptions,
    start: &Path,
    seat: &Seat,
    progress: &mut dyn Write,
) -> Result<PathBuf> {
    // 1. The settings and the measure, before any lock: nothing held, nothing written.
    refuse_bench_variables(seat.is_set)?;
    let settings = series.machine_settings()?;
    let machine_written = settings.written();
    let root = process::repository_root(start).map_err(|error| {
        Error::Usage(format!(
            "cannot find the repository of the workspace: {error}"
        ))
    })?;
    // A refusal of the options exits with status 2 (`Error::exit_status`).
    let planned = super::check(&series.measure, start)?;

    // 2. The files of the series: none yet, in a folder git does not see.
    let folder = match &series.results_dir {
        Some(given) => start.join(given),
        None => root.join(DEFAULT_RESULTS).join(bench_runner::utc_stamp()?),
    };
    bench_runner::check_maskable()?;
    if folder
        .to_str()
        .is_none_or(|text| text.contains(bench_runner::unmaskable))
    {
        return Err(Error::Usage(format!(
            "the folder of the results, {}, cannot be written in a result: it must be text, \
             without a line break, a quote or a backslash",
            folder.display()
        )));
    }
    let resolved = bench_runner::resolved(&folder).map_err(Error::Usage)?;
    let files = Files::in_folder(resolved.folder.clone(), &series.name);
    let written = [&files.result, &files.log, &files.failed];
    for file in written {
        if file.exists() {
            return Err(refused(
                Reason::ResultExists,
                format!("the series exists already: {}", file.display()),
            )
            .into());
        }
    }
    if bench_runner::in_repository(&root, &files.folder) && !all_ignored(&root, &written) {
        return Err(refused(
            Reason::ResultsDirSeenByGit,
            format!(
                "git sees the folder of the results, {}: a measure copies the tree as git sees \
                 it, and would copy them; write them in a folder git ignores, or outside the \
                 repository",
                files.folder.display()
            ),
        )
        .into());
    }

    // 3 and 4. The machine, alone and quiet.
    let session = Session::open(&root, series.trial, settings, &[], seat.lock)?;
    announce(progress, "the machine is held; waiting for it to be quiet")?;
    let settled = session.settle()?;
    fs::create_dir_all(&files.folder).map_err(Error::io("create directory", &files.folder))?;

    // 5. The measure, in this process.
    let mut journal = Vec::new();
    let mut answer = Vec::new();
    let measured = Instant::now();
    let outcome = {
        let mut both = Both {
            shown: progress,
            kept: &mut journal,
        };
        super::run_planned(planned, &series.measure, seat.cargo, &mut answer, &mut both)
    };
    let run_seconds = measured.elapsed().as_secs_f64();
    let journal = bench_runner::hide_personal(&String::from_utf8_lossy(&journal));
    // A log that cannot be written does not cost the result: it is said once the result is.
    let log_problem = bench_runner::write_new(&files.log, &journal).err();

    // 6 and 7. The result, with the conditions.
    let build_directory = outcome
        .as_ref()
        .ok()
        .and_then(|result| result.get("parameters")?.get("build_directory")?.as_str())
        .map(str::to_owned)
        .unwrap_or_else(|| {
            // A measure that failed before its result: the directory as given, or the default
            // one under the usual target directory.
            series.measure.build_directory.as_deref().map_or_else(
                || format!("{FALLBACK_TARGET}/{}", super::DEFAULT_BUILD_SUBDIRECTORY),
                |directory| directory.display().to_string(),
            )
        });
    let shown_folder = files
        .folder
        .strip_prefix(&root)
        .unwrap_or(&files.folder)
        .display()
        .to_string();
    let result = outcome
        .map_err(|error| Stop::Failed(error.to_string()))
        .and_then(|result| result_json(&result));
    let about = About {
        bench: BENCH,
        command: cli::series_replay_command(
            series,
            &machine_written,
            &build_directory,
            // The default folder is not written: the replay takes one of a new date.
            series.results_dir.as_ref().map(|_| shown_folder.as_str()),
            std::env::home_dir().as_deref(),
        ),
        measured_programs: &[],
        bench_settings: serde_json::json!({
            "series": series.name,
            "measure": series.measure.measure.name(),
            "results_dir": shown_folder,
        }),
    };
    let written = session
        .finish(settled, run_seconds, result, about)
        .write(&Written {
            output: &files.result,
            failed: &files.failed,
            unwritten: &files.unwritten,
            who: BENCH,
        })?;
    match log_problem {
        None => Ok(written),
        Some(problem) => Err(Error::Failed {
            message: format!(
                "the result is written in {}, but not the log: {problem}",
                written.display()
            ),
        }),
    }
}

/// The file of a result `written`, as the answer of a series names it: relative to the root of
/// the repository `root` when it lies under it (under either name of the root, as given or
/// resolved), its personal paths hidden otherwise. Never the home directory of the user.
pub fn shown_result(written: &Path, root: &Path) -> String {
    let resolved_root = fs::canonicalize(root).ok();
    let inside = [Some(root), resolved_root.as_deref()]
        .into_iter()
        .flatten()
        .find_map(|root| written.strip_prefix(root).ok());
    match inside {
        Some(relative) => relative.display().to_string(),
        // The home as the system gives it too, where no variable names it (Windows).
        None => crate::provenance::without_home(
            &bench_runner::hide_personal(&written.display().to_string()),
            std::env::home_dir().as_deref(),
        ),
    }
}

/// Refuses (2) a variable of the machine side that a series reads, set in the environment
/// (`is_set` says whether one is): a series reads its settings from its options alone, and a
/// variable would be taken for one. The message names the option that replaces it. The
/// variable of the pause after builds, which a series does not make, is left alone.
fn refuse_bench_variables(is_set: &dyn Fn(&str) -> bool) -> Result<()> {
    let set: Vec<String> = bench_runner::SETTINGS
        .iter()
        .filter(|setting| is_set(setting.variable))
        .filter_map(|setting| {
            cli::series_machine_option(setting)
                .map(|option| format!("{} (give {option})", setting.variable))
        })
        .collect();
    if set.is_empty() {
        return Ok(());
    }
    Err(Error::Usage(format!(
        "a series reads the settings of the machine from its options, not from the \
         environment; unset {}",
        set.join(", ")
    )))
}

/// The result of the measure, as the result of the series holds it.
fn result_json(result: &Value) -> std::result::Result<serde_json::Value, Stop> {
    serde_json::from_str(&result.to_pretty_string())
        .map_err(|error| Stop::Failed(format!("the result of the measure: {error}")))
}

/// Whether git ignores every one of `files`, under the root of the repository `root`: one
/// command, which names each path it ignores on a line of its own.
fn all_ignored(root: &Path, files: &[&PathBuf]) -> bool {
    process::lenient_output(process::git(root).args(["check-ignore", "--"]).args(files))
        .is_some_and(|ignored| ignored.lines().count() == files.len())
}

/// Writes one line of the series on `progress`.
fn announce(progress: &mut dyn Write, line: &str) -> Result<()> {
    writeln!(progress, "{}: {line}", cli::SERIES_COMMAND)
        .map_err(Error::io("write", "the progress stream"))
}

/// What the measure says, shown as it comes and kept for the log of the series.
struct Both<'a> {
    shown: &'a mut dyn Write,
    kept: &'a mut Vec<u8>,
}

impl Write for Both<'_> {
    fn write(&mut self, bytes: &[u8]) -> io::Result<usize> {
        self.kept.extend_from_slice(bytes);
        self.shown.write_all(bytes)?;
        Ok(bytes.len())
    }

    fn flush(&mut self) -> io::Result<()> {
        self.shown.flush()
    }
}

#[cfg(test)]
mod variables {
    use super::*;

    /// The answer of a series names its result from the root, or hidden: never the home.
    #[test]
    fn the_result_is_named_from_the_root_or_hidden() {
        let root = std::env::temp_dir().join("t3dd-shown-root");
        let under = root.join("bench").join("r.json");
        assert_eq!(
            Path::new(&shown_result(&under, &root)),
            Path::new("bench").join("r.json")
        );
        let elsewhere = std::env::temp_dir().join("elsewhere").join("r.json");
        let shown = shown_result(&elsewhere, &root);
        assert!(shown.starts_with("<temp>"), "{shown}");
        if let Some(home) = std::env::home_dir().filter(|home| home.parent().is_some()) {
            let in_home = shown_result(&home.join("r.json"), &root);
            assert!(!in_home.contains(&home.display().to_string()), "{in_home}");
        }
    }

    #[test]
    fn a_variable_of_the_machine_side_is_refused_with_its_option() {
        assert!(refuse_bench_variables(&|_| false).is_ok());
        let refused = refuse_bench_variables(&|name| {
            name == bench_runner::POLL.variable || name == bench_runner::COOLDOWN.variable
        });
        let Err(Error::Usage(message)) = refused else {
            panic!("a variable set is refused (2): {refused:?}");
        };
        assert!(
            message.contains("T3DD_BENCH_POLL_SECONDS (give --poll-seconds)"),
            "{message}"
        );
        // The pause after builds, which a series does not make, is not its setting: left alone.
        assert!(
            !message.contains("T3DD_BENCH_COOLDOWN_SECONDS"),
            "{message}"
        );
        assert!(refuse_bench_variables(&|name| name == bench_runner::COOLDOWN.variable).is_ok());
    }
}

#[cfg(all(test, unix))]
mod tests {
    //! A series of the small workspace of the tests, end to end, with a Cargo that records
    //! what it receives before it runs the real one, a lock of the machine of its own (a test
    //! never holds the machine), and each exit status provoked once.

    use std::fs::{File, OpenOptions};
    use std::os::unix::fs::PermissionsExt as _;

    use super::*;
    use crate::build_time::Measure;
    use crate::build_time::fixture::{LEAF_SOURCE, fixture, options};
    use crate::error::{EXIT_FAILURE, EXIT_REFUSED, EXIT_USAGE};
    use crate::test_support::TemporaryDirectory;

    /// Where the fake Cargo writes the commands it receives, one a line.
    const RECORD: &str = "received.txt";

    /// A Cargo that writes its arguments in `RECORD`, then runs the real one.
    fn recording_cargo(folder: &TemporaryDirectory) -> Result<PathBuf> {
        let real = process::cargo_program();
        let record = folder.path().join(RECORD);
        let script = format!(
            "#!/bin/sh\nprintf '%s\\n' \"$*\" >> '{}'\nexec '{}' \"$@\"\n",
            record.display(),
            real.to_string_lossy()
        );
        folder.write("cargo", &script)?;
        let cargo = folder.path().join("cargo");
        fs::set_permissions(&cargo, fs::Permissions::from_mode(0o755))
            .map_err(Error::io("make executable", &cargo))?;
        Ok(cargo)
    }

    /// A series named `name` of the measure `measure`, its files in `results`: no wait, a
    /// compiler beside it allowed (other builds run on the machine of a test), and no program
    /// that would make it refuse as another bench.
    fn series(name: &str, measure: Measure, results: &Path) -> SeriesOptions {
        SeriesOptions {
            name: name.to_owned(),
            measure: options(measure),
            results_dir: Some(results.to_path_buf()),
            trial: false,
            machine: vec![
                ("T3DD_BENCH_WAIT_LIMIT_SECONDS", "0".to_owned()),
                ("T3DD_BENCH_ALLOW_COMPILERS", "1".to_owned()),
                ("T3DD_BENCH_TOOLS", "xtask-test-no-such-bench".to_owned()),
            ],
        }
    }

    /// Runs `series` of the workspace `workspace` on the seat of the test.
    fn run_in(
        series: &SeriesOptions,
        workspace: &TemporaryDirectory,
        tools: &TemporaryDirectory,
        cargo: &Path,
    ) -> Result<PathBuf> {
        let lock = tools.path().join("machine.flock");
        // An empty environment: a `T3DD_BENCH_*` variable exported on the machine of the test
        // does not make the series refuse.
        let seat = Seat {
            lock: &lock,
            cargo: cargo.as_os_str(),
            is_set: &|_| false,
        };
        run(series, workspace.path(), &seat, &mut Vec::new())
    }

    fn json_of(file: &Path) -> Result<serde_json::Value> {
        let text = fs::read_to_string(file).map_err(Error::io("read", file))?;
        serde_json::from_str(&text).map_err(|error| Error::Failed {
            message: error.to_string(),
        })
    }

    fn status(result: &Result<PathBuf>) -> u8 {
        result.as_ref().map_or_else(Error::exit_status, |_| 0)
    }

    fn refused_for(result: &Result<PathBuf>, why: &str) -> bool {
        matches!(result, Err(Error::Refused { message }) if message.ends_with(&format!("({why})")))
    }

    #[test]
    fn a_series_runs_end_to_end_and_writes_its_files() -> Result<()> {
        let workspace = fixture("series")?;
        let tools = TemporaryDirectory::create("series-tools")?;
        let results = TemporaryDirectory::create("series-results")?;
        let cargo = recording_cargo(&tools)?;
        let asked = series("moteur-no-change", Measure::NoChange, results.path());

        // 0: measured, its two files written.
        let written = run_in(&asked, &workspace, &tools, &cargo);
        assert_eq!(status(&written), 0, "{written:?}");
        let result = json_of(&results.path().join("moteur-no-change.json"))?;
        // The file written, as the system resolves the folder of the results.
        assert!(
            written
                .as_ref()
                .is_ok_and(|file| file.ends_with("moteur-no-change.json") && file.is_file()),
            "{written:?}"
        );
        assert_eq!(result["format"], "t3dd.bench-run.v1");
        assert_eq!(result["bench"], "temps-de-build");
        assert_eq!(result["trial"], false);
        assert_eq!(result["result"]["format"], "t3dd.build-time.v2");
        assert_eq!(result["result"]["measure"], "no-change");
        assert_eq!(result["settings"]["wait_limit_seconds"], 0);
        assert_eq!(result["settings"]["load_limit_setting"], "auto");
        assert!(result["conditions"]["before"].is_object());
        assert!(
            result["integrity_problems"]
                .as_array()
                .is_some_and(Vec::is_empty)
        );
        // The command runs the same series again, the measure spelled out.
        let command = result["command"].as_str().unwrap_or_default();
        assert!(
            command.starts_with("cargo xtask build-time series moteur-no-change no-change "),
            "{command}"
        );
        assert!(command.contains("--allow-compilers"), "{command}");
        // The log holds what the measure said; the fake Cargo, what it received.
        let log = results.read("moteur-no-change.log")?;
        assert!(log.contains("trial 1/1"), "{log}");
        let received = tools.read(RECORD)?;
        assert!(
            received.lines().any(
                |line| line.starts_with("build --profile dev --manifest-path")
                    && line.contains("--color never")
            ),
            "{received}"
        );
        assert!(!results.path().join("moteur-no-change.failed.json").exists());

        // 3: the series exists already; nothing is written over it.
        let again = run_in(&asked, &workspace, &tools, &cargo);
        assert_eq!(status(&again), EXIT_REFUSED);
        assert!(refused_for(&again, "result_exists"), "{again:?}");
        Ok(())
    }

    #[test]
    fn a_series_refuses_what_it_cannot_measure() -> Result<()> {
        let workspace = fixture("series-refused")?;
        let tools = TemporaryDirectory::create("series-refused-tools")?;
        let cargo = recording_cargo(&tools)?;

        // 3: a folder of results git sees, inside the workspace: refused, nothing made.
        let seen = workspace.path().join("results");
        let asked = series("s", Measure::NoChange, &seen);
        let refused = run_in(&asked, &workspace, &tools, &cargo);
        assert!(
            refused_for(&refused, "results_dir_seen_by_git"),
            "{refused:?}"
        );
        assert!(!seen.exists());

        // 3: the lock of the machine held by another run.
        let results = TemporaryDirectory::create("series-refused-results")?;
        let lock = tools.path().join("machine.flock");
        let held = OpenOptions::new()
            .create(true)
            .truncate(false)
            .write(true)
            .open(&lock)
            .map_err(Error::io("open", &lock))?;
        held.try_lock().map_err(|_| Error::Failed {
            message: "the lock of the test cannot be taken".to_owned(),
        })?;
        let asked = series("s", Measure::NoChange, results.path());
        let locked = run_in(&asked, &workspace, &tools, &cargo);
        assert!(refused_for(&locked, "machine_locked"), "{locked:?}");
        File::unlock(&held).map_err(Error::io("unlock", &lock))?;
        drop(held);

        // 3: a working tree with changes, out of a trial.
        workspace.write(
            "crates/leaf/src/lib.rs",
            &format!("{LEAF_SOURCE}// Changed.\n"),
        )?;
        let changed = run_in(&asked, &workspace, &tools, &cargo);
        assert!(refused_for(&changed, "tree_changed"), "{changed:?}");

        // 2: a setting not understood, before any lock.
        let mut wrong = series("s", Measure::NoChange, results.path());
        wrong
            .machine
            .push(("T3DD_BENCH_POLL_SECONDS", "0".to_owned()));
        let usage = run_in(&wrong, &workspace, &tools, &cargo);
        assert_eq!(status(&usage), EXIT_USAGE, "{usage:?}");

        // 2: a variable of the machine side in the environment the seat gives.
        let lock = tools.path().join("machine.flock");
        let exported = Seat {
            lock: &lock,
            cargo: cargo.as_os_str(),
            is_set: &|name| name == bench_runner::POLL.variable,
        };
        let asked = series("s", Measure::NoChange, results.path());
        let from_environment = run(&asked, workspace.path(), &exported, &mut Vec::new());
        assert!(
            matches!(&from_environment, Err(Error::Usage(message)) if message.contains("--poll-seconds")),
            "{from_environment:?}"
        );

        // 2: what the measure refuses from its options, refused before the lock, which
        // another run holds here: no wait, and no build directory made.
        let held = OpenOptions::new()
            .create(true)
            .truncate(false)
            .write(true)
            .open(&lock)
            .map_err(Error::io("open", &lock))?;
        held.try_lock().map_err(|_| Error::Failed {
            message: "the lock of the test cannot be taken".to_owned(),
        })?;
        let mut no_crate = series("s", Measure::Incremental, results.path());
        no_crate.measure.modified_crate = "nope".to_owned();
        let unknown = run_in(&no_crate, &workspace, &tools, &cargo);
        assert_eq!(status(&unknown), EXIT_USAGE, "{unknown:?}");
        let wrapper_given = ["RUSTC_WRAPPER", "CARGO_BUILD_RUSTC_WRAPPER"]
            .iter()
            .any(|variable| std::env::var_os(variable).is_some());
        if !wrapper_given {
            let mut no_wrapper = series("s", Measure::FreshTree, results.path());
            no_wrapper.measure.seed = crate::build_time::Seed::Wrapper;
            let refused = run_in(&no_wrapper, &workspace, &tools, &cargo);
            assert_eq!(status(&refused), EXIT_USAGE, "{refused:?}");
        }
        File::unlock(&held).map_err(Error::io("unlock", &lock))?;
        drop(held);
        assert!(!workspace.path().join("target/xtask").exists());

        // Nothing of a refused series is left.
        let left: Vec<_> = fs::read_dir(results.path())
            .map_err(Error::io("read directory", results.path()))?
            .collect();
        assert!(left.is_empty(), "{left:?}");
        Ok(())
    }

    /// A trial series of each measure, end to end: not a measure, a proof that each runs.
    #[test]
    fn a_trial_series_of_each_measure_runs() -> Result<()> {
        let workspace = fixture("series-each")?;
        let tools = TemporaryDirectory::create("series-each-tools")?;
        let results = TemporaryDirectory::create("series-each-results")?;
        let cargo = recording_cargo(&tools)?;
        for measure in Measure::ALL {
            let mut asked = series(measure.name(), measure, results.path());
            asked.trial = true;
            let written = run_in(&asked, &workspace, &tools, &cargo);
            assert_eq!(status(&written), 0, "{}: {written:?}", measure.name());
            let result = json_of(&results.path().join(format!("{}.json", measure.name())))?;
            assert_eq!(result["trial"], true, "{}", measure.name());
            assert_eq!(result["result"]["measure"], measure.name());
            assert!(
                result["not_at_rest_because"]
                    .as_array()
                    .is_some_and(|reasons| !reasons.is_empty()),
                "a trial is never at rest"
            );
        }
        Ok(())
    }

    #[test]
    fn a_measure_that_fails_sets_its_series_aside() -> Result<()> {
        let workspace = fixture("series-failed")?;
        let tools = TemporaryDirectory::create("series-failed-tools")?;
        let results = TemporaryDirectory::create("series-failed-results")?;
        let cargo = recording_cargo(&tools)?;
        let broken = "//! Leaf.\n\n/// Broken.\npub fn broken() -> u32 {\n    not_defined\n}\n";
        workspace.write("crates/leaf/src/lib.rs", broken)?;
        // A trial accepts the tree with changes; the measure fails on it.
        let mut asked = series("broken", Measure::Cold, results.path());
        asked.trial = true;
        let failed = run_in(&asked, &workspace, &tools, &cargo);
        assert_eq!(status(&failed), EXIT_FAILURE, "{failed:?}");
        let set_aside = json_of(&results.path().join("broken.failed.json"))?;
        assert_eq!(set_aside["trial"], true);
        assert!(
            set_aside["result"]["error"]
                .as_str()
                .is_some_and(|error| error.contains("cargo build")),
            "{set_aside}"
        );
        assert!(!results.path().join("broken.json").exists());
        assert!(results.read("broken.log")?.contains("the measure stopped"));
        Ok(())
    }
}
