//! The machine side of a bench: everything a run does that does not depend on what the bench
//! measures.
//!
//! A bench implements [`Bench`] and calls [`main`] from its own binary. [`main`] then:
//!
//! 1. reads the command line (`[--trial] [--output <file>]`) and the settings, its own and the
//!    bench's ([`Bench::settings`]): a setting not understood stops the run before anything
//!    is built;
//! 2. finds the root of the repository from the bench's manifest, not from the current folder;
//! 3. takes the lock of the machine, one bench at a time, or refuses;
//! 4. refuses when the build-time tool runs, when a compiler or Cargo runs (unless
//!    `T3DD_BENCH_ALLOW_COMPILERS=1`; its own launcher excepted), or when the working tree has
//!    changes (a measure is taken on a commit, read here);
//! 5. builds the bench ([`Bench::build`]), pauses to let the chip cool, waits for a quiet
//!    machine (the total load of the other programs under a limit, or the longest wait spent),
//!    then checks the refusals of step 4 again;
//! 6. reads the conditions of the machine, runs the bench ([`Bench::run`], which may read them
//!    again between its parts through [`Machine::conditions`]), reads them again;
//! 7. reads the commit and the tree again: changed, the result is set aside as a failure;
//! 8. writes one JSON, never over an existing file: machine, OS, commit, command, date,
//!    settings, whether the machine was at rest and why not, conditions before and after, and
//!    the bench's result, with the home directory and the user's name hidden.
//!
//! A trial (`--trial`) proves that a bench runs; it is not a measure. It does not pause nor
//! wait, accepts a working tree with changes and a compiler running (its result lists them),
//! says `"trial": true`, and refuses to write under `bench/resultats/` but in
//! `bench/resultats/brut/`.
//!
//! Settings, each an environment variable; unset, it takes its default; set but not
//! understood, the run stops (exit status 2):
//!
//! | Variable | Default | Meaning |
//! |----------|---------|---------|
//! | `T3DD_BENCH_LOAD_LIMIT_PERCENT` | 400 | total load of the other programs under which the run starts, in percent of one core |
//! | `T3DD_BENCH_WAIT_LIMIT_SECONDS` | 600 | longest wait for that |
//! | `T3DD_BENCH_POLL_SECONDS` | 10 | pause between two looks at the load (at least 1) |
//! | `T3DD_BENCH_COOLDOWN_SECONDS` | 60 | pause after the build, before the wait |
//! | `T3DD_BENCH_ALLOW_COMPILERS` | 0 | 1: a compiler or Cargo running does not stop a measure (DEC-103); written in the result |
//! | `T3DD_BENCH_COMPILERS` | `rustc,cargo,clippy-driver` | programs that stop a measure unless allowed |
//! | `T3DD_BENCH_TOOLS` | `xtask` | programs that always stop a run: another bench |
//! | `T3DD_BENCH_LISTED_PROCESSES` | 7 | busiest programs written in the conditions |
//!
//! Exit status: 0 measured; 1 the bench failed; 2 a command line or a setting not understood;
//! 3 refused; 4 the load of the machine cannot be read.

use serde_json::{Map, Value, json};
use std::collections::{HashMap, HashSet};
use std::fs::{self, File, OpenOptions, TryLockError};
use std::io::Write as _;
use std::path::{Component, Path, PathBuf};
use std::process::{Child, Command, ExitCode, Stdio};
use std::time::{Duration, Instant};
use std::{env, thread};

/// What a run gives the bench.
pub struct Context {
    /// Root of the repository, found from the bench's manifest.
    pub root: PathBuf,
    /// Folder of the raw outputs of this run, under `bench/resultats/brut/`, ignored by git.
    pub raw: PathBuf,
    /// Whether this run is a trial, not a measure.
    pub trial: bool,
    /// The machine, to read its conditions between the parts of a run.
    pub machine: Machine,
}

/// One bench: what it measures is its own; the machine side is [`main`]'s.
pub trait Bench {
    /// Name of the bench, its folder under `bench/`.
    fn name(&self) -> &'static str;
    /// Result file of a measure, relative to the root of the repository.
    fn default_output(&self) -> &'static str;
    /// The command that launches the bench from the root of the repository, before its
    /// arguments: written in the result.
    fn launch(&self) -> &'static str;
    /// The folder of the bench's manifest (`env!("CARGO_MANIFEST_DIR")`): the root of the
    /// repository is the one that holds it.
    fn manifest_dir(&self) -> &'static str;
    /// Reads and checks the bench's own settings, before the lock and the build; returns them
    /// as the result writes them.
    fn settings(&mut self, root: &Path, trial: bool) -> Result<Value, Stop>;
    /// Builds what the bench runs. A compiler may run here: the machine is not measured yet.
    fn build(&mut self, context: &Context) -> Result<(), Stop>;
    /// Runs the measure, and returns its result.
    fn run(&mut self, context: &Context) -> Result<Value, Stop>;
}

/// Why a run stopped, and its exit status.
pub enum Stop {
    /// 2: a command line or a setting not understood.
    Usage(String),
    /// 3: the run refuses to start or to go on.
    Refused(String),
    /// 4: the load of the machine cannot be read.
    Load(String),
    /// 1: the bench failed.
    Failed(String),
}

impl Stop {
    /// The exit status of the process for this stop.
    fn code(&self) -> u8 {
        match self {
            Stop::Failed(_) => 1,
            Stop::Usage(_) => 2,
            Stop::Refused(_) => 3,
            Stop::Load(_) => 4,
        }
    }

    /// What stopped the run.
    fn message(&self) -> &str {
        match self {
            Stop::Usage(m) | Stop::Refused(m) | Stop::Load(m) | Stop::Failed(m) => m,
        }
    }
}

/// The lock of the machine, shared by every bench of this library: a file locked by the
/// system (`File::try_lock`), released when the process ends, however it ends. Its path is
/// fixed, not a setting: two benches given different paths would not exclude each other.
const LOCK: &str = "/tmp/t3dd-bench.flock";

/// The lock folder of the build-time bench of P0 (`bench/temps-de-build/measure.sh`). This
/// library refuses while it is held by a running process. The other way round, that script
/// refuses while `cargo` runs, and a bench of this library runs under `cargo run` for all its
/// run.
const BUILD_TIME_LOCK: &str = "/tmp/t3dd-build-time-bench.lock";

/// The results of the benches, relative to the root of the repository.
const RESULTS: &str = "bench/resultats";
/// Their raw outputs, under [`RESULTS`], ignored by git.
const RAW: &str = "brut";

/// Variables that would point git at another repository or another index: removed from every
/// git command. The list is the one `git rev-parse --local-env-vars` prints (git 2.54), the
/// same as in `xtask/src/process.rs`: refresh both together.
const GIT_REDIRECTING_VARIABLES: [&str; 15] = [
    "GIT_ALTERNATE_OBJECT_DIRECTORIES",
    "GIT_CONFIG",
    "GIT_CONFIG_PARAMETERS",
    "GIT_CONFIG_COUNT",
    "GIT_OBJECT_DIRECTORY",
    "GIT_DIR",
    "GIT_WORK_TREE",
    "GIT_IMPLICIT_WORK_TREE",
    "GIT_GRAFT_FILE",
    "GIT_INDEX_FILE",
    "GIT_NO_REPLACE_OBJECTS",
    "GIT_REPLACE_REF_BASE",
    "GIT_PREFIX",
    "GIT_SHALLOW_FILE",
    "GIT_COMMON_DIR",
];

const DEFAULT_LOAD_LIMIT_PERCENT: u64 = 400;
const DEFAULT_WAIT_LIMIT_SECONDS: u64 = 600;
const DEFAULT_POLL_SECONDS: u64 = 10;
const LEAST_POLL_SECONDS: u64 = 1;
const DEFAULT_COOLDOWN_SECONDS: u64 = 60;
const DEFAULT_COMPILERS: &str = "rustc,cargo,clippy-driver";
const DEFAULT_TOOLS: &str = "xtask";
const DEFAULT_LISTED_PROCESSES: u64 = 7;

/// Runs `bench` with the machine side around it; the exit status of the process.
pub fn main(bench: &mut dyn Bench) -> ExitCode {
    match drive(bench) {
        Ok(()) => ExitCode::SUCCESS,
        Err(stop) => {
            eprintln!("{}: {}", bench.name(), hide_personal(stop.message()));
            ExitCode::from(stop.code())
        }
    }
}

/// The settings of the machine side, as read.
struct Settings {
    load_limit: u64,
    wait_limit: u64,
    poll: u64,
    cooldown: u64,
    allow_compilers: bool,
    compilers: Vec<String>,
    tools: Vec<String>,
    listed: usize,
}

/// The text of the setting `name`, `None` when it is unset.
pub fn setting_text(name: &str) -> Result<Option<String>, Stop> {
    match env::var(name) {
        Err(env::VarError::NotPresent) => Ok(None),
        Ok(value) => Ok(Some(value)),
        Err(env::VarError::NotUnicode(_)) => Err(Stop::Usage(format!("{name} is not text"))),
    }
}

/// A whole-number setting, at least `least`.
pub fn whole_setting(name: &str, default: u64, least: u64) -> Result<u64, Stop> {
    let value = match setting_text(name)? {
        None => default,
        Some(text) => text
            .parse()
            .map_err(|_| Stop::Usage(format!("{name} must be a whole number, not '{text}'")))?,
    };
    if value < least {
        return Err(Stop::Usage(format!(
            "{name} must be at least {least}, not {value}"
        )));
    }
    Ok(value)
}

/// A list setting: names separated by commas, none empty.
fn list_setting(name: &str, default: &str) -> Result<Vec<String>, Stop> {
    let text = setting_text(name)?.unwrap_or_else(|| default.to_owned());
    let names: Vec<String> = text.split(',').map(|n| n.trim().to_owned()).collect();
    if names.iter().any(String::is_empty) {
        return Err(Stop::Usage(format!(
            "{name} must be names separated by commas, not '{text}'"
        )));
    }
    Ok(names)
}

impl Settings {
    fn read() -> Result<Self, Stop> {
        let allow_compilers = match setting_text("T3DD_BENCH_ALLOW_COMPILERS")?.as_deref() {
            None | Some("0") => false,
            Some("1") => true,
            Some(other) => {
                return Err(Stop::Usage(format!(
                    "T3DD_BENCH_ALLOW_COMPILERS must be 0 or 1, not '{other}'"
                )));
            }
        };
        Ok(Settings {
            load_limit: whole_setting(
                "T3DD_BENCH_LOAD_LIMIT_PERCENT",
                DEFAULT_LOAD_LIMIT_PERCENT,
                0,
            )?,
            wait_limit: whole_setting(
                "T3DD_BENCH_WAIT_LIMIT_SECONDS",
                DEFAULT_WAIT_LIMIT_SECONDS,
                0,
            )?,
            poll: whole_setting(
                "T3DD_BENCH_POLL_SECONDS",
                DEFAULT_POLL_SECONDS,
                LEAST_POLL_SECONDS,
            )?,
            cooldown: whole_setting("T3DD_BENCH_COOLDOWN_SECONDS", DEFAULT_COOLDOWN_SECONDS, 0)?,
            allow_compilers,
            compilers: list_setting("T3DD_BENCH_COMPILERS", DEFAULT_COMPILERS)?,
            tools: list_setting("T3DD_BENCH_TOOLS", DEFAULT_TOOLS)?,
            listed: whole_setting("T3DD_BENCH_LISTED_PROCESSES", DEFAULT_LISTED_PROCESSES, 0)?
                as usize,
        })
    }

    fn to_json(&self) -> Value {
        json!({
            "load_limit_percent": self.load_limit,
            "wait_limit_seconds": self.wait_limit,
            "poll_seconds": self.poll,
            "cooldown_seconds": self.cooldown,
            "allow_compilers": self.allow_compilers,
            "compilers": self.compilers,
            "tools": self.tools,
            "listed_processes": self.listed,
        })
    }
}

/// The command line: `--trial`, `--output <file>`.
fn arguments(args: &[String]) -> Result<(bool, Option<String>), Stop> {
    let usage = "usage: [--trial] [--output <file>]";
    let (mut trial, mut output) = (false, None);
    let mut words = args.iter();
    while let Some(word) = words.next() {
        match word.as_str() {
            "--trial" => trial = true,
            "--output" => match words.next() {
                Some(file) if !file.is_empty() && !file.starts_with("--") => {
                    output = Some(file.clone());
                }
                _ => return Err(Stop::Usage(format!("--output needs a file; {usage}"))),
            },
            other => return Err(Stop::Usage(format!("unknown argument '{other}'; {usage}"))),
        }
    }
    Ok((trial, output))
}

fn drive(bench: &mut dyn Bench) -> Result<(), Stop> {
    let args: Vec<String> = env::args().skip(1).collect();
    let (trial, given_output) = arguments(&args)?;
    let settings = Settings::read()?;
    let root = PathBuf::from(
        git(
            Path::new(bench.manifest_dir()),
            &["rev-parse", "--show-toplevel"],
        )
        .map_err(|e| Stop::Usage(format!("cannot find the repository of the bench: {e}")))?,
    );
    let bench_settings = bench.settings(&root, trial)?;
    let output = match given_output {
        Some(given) => normalized(
            &env::current_dir()
                .map_err(|e| Stop::Usage(e.to_string()))?
                .join(given),
        ),
        None => root.join(bench.default_output()),
    };
    check_output(&root, &output, trial)?;

    let (_lock, lock_note) = Lock::take()?;
    let listing = processes()
        .map_err(|e| Stop::Load(format!("cannot read the processes of the machine: {e}")))?;
    let machine = Machine {
        ancestors: ancestors(&listing),
        compilers: settings.compilers.clone(),
        tools: settings.tools.clone(),
        listed: settings.listed,
    };
    let tree_start = tree_changes(&root);
    refuse_unless_alone(
        trial,
        settings.allow_compilers,
        &machine.running(&listing),
        &tree_start,
    )?;
    let commit = git(&root, &["rev-parse", "HEAD"]).map_err(Stop::Failed)?;

    let stamp = text("date", &["-u", "+%Y%m%dT%H%M%SZ"]).map_err(Stop::Failed)?;
    let raw = root.join(RESULTS).join(RAW).join(bench.name()).join(&stamp);
    fs::create_dir_all(&raw).map_err(|e| Stop::Failed(format!("{}: {e}", raw.display())))?;
    let context = Context {
        root: root.clone(),
        raw,
        trial,
        machine,
    };
    let started = Instant::now();
    bench.build(&context)?;

    if !trial {
        thread::sleep(Duration::from_secs(settings.cooldown));
    }
    let wait = wait_for_quiet(&settings, trial)?;
    let (before, running_before) = context.machine.read();
    refuse_unless_alone(
        trial,
        settings.allow_compilers,
        &running_before,
        &tree_changes(&root),
    )?;

    let date = text("date", &["-u", "+%Y-%m-%dT%H:%M:%SZ"]).map_err(Stop::Failed)?;
    let measured = Instant::now();
    let result = bench.run(&context);
    let run_seconds = measured.elapsed().as_secs_f64();
    let (after, running_after) = context.machine.read();
    let (compilers_before, compilers_after) = (running_before.compilers, running_after.compilers);

    // The commit and the tree, read again: a measure is of the commit read at the start.
    let commit_end = git(&root, &["rev-parse", "HEAD"]).unwrap_or_else(|e| e);
    let tree_end = tree_changes(&root);
    let mut integrity = Vec::new();
    if commit_end != commit {
        integrity.push(format!(
            "the commit changed during the run: {commit} then {commit_end}"
        ));
    }
    if !trial && !tree_end.is_empty() {
        integrity.push("the working tree changed during the run".to_owned());
    }

    let load_after = after["load_percent"].as_u64();
    let mut not_at_rest = Vec::new();
    if trial {
        not_at_rest.push("a trial does not wait for a quiet machine".to_owned());
    }
    if !wait.quiet {
        not_at_rest.push(format!(
            "the load was {} % when the run started, over the limit of {} %",
            wait.load_at_start, settings.load_limit
        ));
    }
    if !compilers_before.is_empty() || !compilers_after.is_empty() {
        not_at_rest.push("a compiler or Cargo ran before or after the run".to_owned());
    }
    if load_after.is_none_or(|load| load >= settings.load_limit) {
        not_at_rest.push(format!(
            "the load after the run was {}, the limit {} %",
            after["load_percent"], settings.load_limit
        ));
    }

    let t3dd: Map<String, Value> = env::vars_os()
        .filter_map(|(name, value)| {
            let name = name.into_string().ok()?;
            name.starts_with("T3DD_")
                .then(|| (name, Value::String(value.to_string_lossy().into_owned())))
        })
        .collect();
    let (result, error) = match result {
        Ok(value) => (value, None),
        Err(stop) => (json!({ "error": stop.message() }), Some(stop)),
    };
    let envelope = json!({
        "bench": bench.name(),
        "trial": trial,
        "machine_at_rest": not_at_rest.is_empty(),
        "not_at_rest_because": not_at_rest,
        "date_utc": date,
        "commit": commit,
        "tree_changes": { "start": tree_start, "end": tree_end },
        "integrity_problems": integrity,
        "command": format!("{} {}", bench.launch(), command_line(&args)),
        "environment": t3dd,
        "machine": machine_facts(),
        "settings": settings.to_json(),
        "bench_settings": bench_settings,
        "lock": lock_note,
        "wait": wait.to_json(),
        "conditions": { "before": before, "after": after },
        "compiler_or_cargo_running": { "before": compilers_before, "after": compilers_after },
        "seconds": {
            "build_cooldown_and_wait": measured.duration_since(started).as_secs_f64(),
            "run": run_seconds,
        },
        "result": result,
    });
    let written = hide_personal(
        &serde_json::to_string_pretty(&envelope).map_err(|e| Stop::Failed(e.to_string()))?,
    ) + "\n";
    let set_aside = error.is_some() || !integrity.is_empty();
    let target = if set_aside {
        context.raw.join("failed.json")
    } else {
        output
    };
    if let Err(problem) = write_new(&target, &written) {
        let kept = context.raw.join("unwritten.json");
        let _kept = write_new(&kept, &written);
        return Err(Stop::Failed(format!(
            "{problem}; the result is kept in {}",
            kept.display()
        )));
    }
    let shown = hide_personal(&target.display().to_string());
    eprintln!("{}: wrote {shown}", bench.name());
    if !not_at_rest.is_empty() {
        eprintln!(
            "{}: warning: the machine was not at rest: {}",
            bench.name(),
            not_at_rest.join("; ")
        );
    }
    match (error, integrity.is_empty()) {
        (Some(stop), _) => Err(stop),
        (None, false) => Err(Stop::Failed(format!(
            "{} (what was read: {shown})",
            integrity.join("; ")
        ))),
        (None, true) => Ok(()),
    }
}

/// `text` into a file that does not exist yet: never over a file that appeared meanwhile.
fn write_new(target: &Path, text: &str) -> Result<(), String> {
    if let Some(folder) = target.parent() {
        fs::create_dir_all(folder).map_err(|e| format!("{}: {e}", folder.display()))?;
    }
    let mut file = OpenOptions::new()
        .write(true)
        .create_new(true)
        .open(target)
        .map_err(|e| format!("{}: {e}", target.display()))?;
    file.write_all(text.as_bytes())
        .map_err(|e| format!("{}: {e}", target.display()))
}

/// `path` without its `.` and `..`, read as written (an absolute path).
fn normalized(path: &Path) -> PathBuf {
    let mut out = PathBuf::new();
    for component in path.components() {
        match component {
            Component::CurDir => {}
            Component::ParentDir => {
                out.pop();
            }
            other => out.push(other),
        }
    }
    out
}

/// A measure goes anywhere but over an existing file; a trial nowhere under `bench/resultats/`
/// but in `brut/`, so that no trial is ever taken for a measure.
fn check_output(root: &Path, output: &Path, trial: bool) -> Result<(), Stop> {
    if output.exists() {
        return Err(Stop::Refused(format!(
            "the result exists already: {}",
            output.display()
        )));
    }
    let results = root.join(RESULTS);
    if trial && output.starts_with(&results) && !output.starts_with(results.join(RAW)) {
        return Err(Stop::Refused(format!(
            "a trial is not a measure: write it outside {RESULTS}/ or in {RESULTS}/{RAW}/, not {}",
            output.display()
        )));
    }
    Ok(())
}

/// The lock of the machine, held while this value lives, and by the system until the process
/// ends.
struct Lock {
    _file: File,
}

impl Lock {
    /// The lock, and a note when the build-time bench left its lock behind.
    fn take() -> Result<(Lock, Option<String>), Stop> {
        let mut note = None;
        if Path::new(BUILD_TIME_LOCK).exists() {
            let holder =
                fs::read_to_string(Path::new(BUILD_TIME_LOCK).join("pid")).unwrap_or_default();
            let holder = holder.trim();
            if !holder.is_empty() && text("ps", &["-p", holder]).is_ok() {
                return Err(Stop::Refused(format!(
                    "the build-time bench holds its lock ({BUILD_TIME_LOCK}), process {holder}"
                )));
            }
            note = Some(format!(
                "the lock of the build-time bench ({BUILD_TIME_LOCK}) was left by a process that \
                 no longer runs ({}): not a bench running, ignored",
                if holder.is_empty() { "unknown" } else { holder }
            ));
        }
        let mut file = OpenOptions::new()
            .read(true)
            .write(true)
            .create(true)
            .truncate(false)
            .open(LOCK)
            .map_err(|e| Stop::Failed(format!("{LOCK}: {e}")))?;
        match file.try_lock() {
            Ok(()) => {}
            Err(TryLockError::WouldBlock) => {
                let holder = fs::read_to_string(LOCK).unwrap_or_default();
                return Err(Stop::Refused(format!(
                    "another bench holds the lock of the machine ({LOCK}), process {}",
                    holder.trim()
                )));
            }
            Err(TryLockError::Error(e)) => return Err(Stop::Failed(format!("{LOCK}: {e}"))),
        }
        file.set_len(0)
            .and_then(|()| file.write_all(std::process::id().to_string().as_bytes()))
            .map_err(|e| Stop::Failed(format!("{LOCK}: {e}")))?;
        Ok((Lock { _file: file }, note))
    }
}

/// One process as `ps` lists it.
struct Process {
    pid: u32,
    ppid: u32,
    /// Its `%cpu`: a decaying average over up to a minute, in percent of one core.
    cpu: f64,
    program: String,
}

/// Every process, from one `ps` read in the C locale.
fn processes() -> Result<Vec<Process>, String> {
    let listing = output_of(
        "ps",
        Command::new("ps")
            .args(["-Ao", "pid=,ppid=,%cpu=,comm="])
            .env("LC_ALL", "C"),
    )?;
    listing
        .lines()
        .filter(|line| !line.trim().is_empty())
        .map(|line| {
            let mut fields = line.split_whitespace();
            let (Some(Ok(pid)), Some(Ok(ppid)), Some(Ok(cpu))) = (
                fields.next().map(str::parse::<u32>),
                fields.next().map(str::parse::<u32>),
                fields.next().map(str::parse::<f64>),
            ) else {
                return Err(format!("cannot read the processes (read '{line}')"));
            };
            let program = fields.collect::<Vec<_>>().join(" ");
            Ok(Process {
                pid,
                ppid,
                cpu,
                program,
            })
        })
        .collect()
}

/// This process and the ones that launched it: the `cargo run` of the bench is not a build
/// that would disturb it.
fn ancestors(listing: &[Process]) -> HashSet<u32> {
    let parents: HashMap<u32, u32> = listing.iter().map(|p| (p.pid, p.ppid)).collect();
    let mut chain = HashSet::new();
    let mut pid = std::process::id();
    while pid > 1 && chain.insert(pid) {
        pid = parents.get(&pid).copied().unwrap_or(0);
    }
    chain
}

/// The programs of `listing` named in `names`, launchers of this run excepted.
fn running(listing: &[Process], ancestors: &HashSet<u32>, names: &[String]) -> Vec<String> {
    listing
        .iter()
        .filter(|p| {
            let name = p.program.rsplit('/').next().unwrap_or(&p.program);
            !ancestors.contains(&p.pid) && names.iter().any(|n| n == name)
        })
        .map(|p| format!("{} {}", p.pid, p.program))
        .collect()
}

/// The files of the working tree with changes, as `git status --porcelain` lists them.
fn tree_changes(root: &Path) -> Vec<String> {
    match git(root, &["status", "--porcelain"]) {
        Ok(text) => text.lines().map(str::to_owned).collect(),
        Err(error) => vec![format!("unreadable: {error}")],
    }
}

/// A trial goes on and its result lists what ran; a measure refuses when another bench runs,
/// when a compiler runs and is not allowed, or when the tree has changes.
fn refuse_unless_alone(
    trial: bool,
    allow_compilers: bool,
    running: &Running,
    changes: &[String],
) -> Result<(), Stop> {
    if !running.tools.is_empty() {
        return Err(Stop::Refused(format!(
            "the build-time tool or another bench is running; one bench at a time: {}",
            running.tools.join(", ")
        )));
    }
    if trial {
        return Ok(());
    }
    if !running.compilers.is_empty() && !allow_compilers {
        return Err(Stop::Refused(format!(
            "a compiler or Cargo is running: {}; to measure all the same (DEC-103), set \
             T3DD_BENCH_ALLOW_COMPILERS=1",
            running.compilers.join(", ")
        )));
    }
    if !changes.is_empty() {
        return Err(Stop::Refused(format!(
            "the working tree has changes; a measure is taken on a commit:\n{}",
            changes.join("\n")
        )));
    }
    Ok(())
}

/// The total load of the other programs in `listing`, in percent of one core: the sum of their
/// `%cpu`, as `ps` gives it on macOS (a decaying average over up to a minute, behind the
/// machine).
fn load(listing: &[Process]) -> u64 {
    let me = std::process::id();
    let sum: f64 = listing.iter().filter(|p| p.pid != me).map(|p| p.cpu).sum();
    // A sum of non-negative shares, truncated to a whole percent as the limit is written.
    sum as u64
}

/// What the wait for a quiet machine saw.
struct Wait {
    waited_seconds: u64,
    load_at_start: u64,
    quiet: bool,
}

impl Wait {
    fn to_json(&self) -> Value {
        json!({
            "waited_seconds": self.waited_seconds,
            "load_percent_at_start": self.load_at_start,
            "quiet": self.quiet,
        })
    }
}

/// Waits for the load under its limit, at most the longest wait; a trial does not wait.
fn wait_for_quiet(settings: &Settings, trial: bool) -> Result<Wait, Stop> {
    let read = || {
        processes()
            .map(|listing| load(&listing))
            .map_err(|e| Stop::Load(format!("cannot read the load of the machine: {e}")))
    };
    let mut waited = 0;
    let mut load = read()?;
    while !trial && load >= settings.load_limit && waited < settings.wait_limit {
        thread::sleep(Duration::from_secs(settings.poll));
        waited += settings.poll;
        load = read()?;
    }
    Ok(Wait {
        waited_seconds: waited,
        load_at_start: load,
        quiet: load < settings.load_limit,
    })
}

/// The programs running that make a run refuse, launchers of this run excepted.
struct Running {
    /// Compilers and Cargo: they stop a measure unless allowed.
    compilers: Vec<String>,
    /// The build-time tool or another bench: they always stop a run.
    tools: Vec<String>,
}

/// The machine a run measures on, and what it watches there.
pub struct Machine {
    ancestors: HashSet<u32>,
    compilers: Vec<String>,
    tools: Vec<String>,
    listed: usize,
}

impl Machine {
    /// The conditions of the machine now: load (by `ps`, and the averages of `vm.loadavg`),
    /// thermal pressure, power, energy mode, busiest programs, compilers and benches running.
    pub fn conditions(&self) -> Value {
        self.read().0
    }

    /// The programs of `listing` that make a run refuse.
    fn running(&self, listing: &[Process]) -> Running {
        Running {
            compilers: running(listing, &self.ancestors, &self.compilers),
            tools: running(listing, &self.ancestors, &self.tools),
        }
    }

    /// The conditions, and the programs running that make a run refuse.
    fn read(&self) -> (Value, Running) {
        let pmset = |args: &[&str]| start("pmset", Command::new("pmset").args(args));
        let (energy, power, thermal) = (
            pmset(&["-g"]),
            pmset(&["-g", "batt"]),
            pmset(&["-g", "therm"]),
        );
        let pressure = start(
            "notifyutil",
            Command::new("notifyutil").args(["-g", "com.apple.system.thermalpressurelevel"]),
        );
        let averages = start("sysctl", Command::new("sysctl").args(["-n", "vm.loadavg"]));
        let listing = processes();
        let lines = |result: Result<String, String>| -> Value {
            match result {
                Ok(out) => out.lines().map(str::to_owned).collect(),
                Err(error) => json!({ "error": error }),
            }
        };
        let energy = collect("pmset", energy).map(|all| {
            all.lines()
                .filter(|line| line.to_lowercase().contains("powermode"))
                .collect::<Vec<_>>()
                .join("\n")
        });
        let (load_percent, busiest, running) = match &listing {
            Ok(all) => {
                // Only the busiest few are sorted: the listing holds every process.
                let busiest_first = |a: &&Process, b: &&Process| b.cpu.total_cmp(&a.cpu);
                let mut busiest: Vec<&Process> = all.iter().collect();
                if self.listed < busiest.len() {
                    busiest.select_nth_unstable_by(self.listed, busiest_first);
                    busiest.truncate(self.listed);
                }
                busiest.sort_by(busiest_first);
                let busiest: Value = busiest
                    .iter()
                    .map(|p| format!("{:.1} {}", p.cpu, p.program))
                    .collect();
                (json!(load(all)), busiest, self.running(all))
            }
            // Unread, the programs running are not known to be none: a measure refuses.
            Err(error) => (
                Value::Null,
                json!({ "error": error }),
                Running {
                    compilers: vec![format!("unknown: {error}")],
                    tools: vec![format!("unknown: {error}")],
                },
            ),
        };
        let conditions = json!({
            "load_percent": load_percent,
            "load_averages_1_5_15_minutes": collect("sysctl", averages).map(|t| load_averages(&t)).unwrap_or(Value::Null),
            "thermal_pressure_level": collect("notifyutil", pressure).ok().and_then(|t| t.split_whitespace().last().and_then(|v| v.parse::<u64>().ok())),
            "power": lines(collect("pmset", power)),
            "energy_mode": lines(energy),
            "thermal": lines(collect("pmset", thermal)),
            "busiest_processes": busiest,
            "compilers_running": running.compilers,
            "benches_running": running.tools,
        });
        (conditions, running)
    }
}

/// The three numbers of `vm.loadavg` (`{ 1.23 4.56 7.89 }`).
fn load_averages(text: &str) -> Value {
    text.split_whitespace()
        .filter_map(|word| word.parse::<f64>().ok())
        .collect()
}

fn machine_facts() -> Value {
    let sysctl = |key: &str| text("sysctl", &["-n", key]).unwrap_or_else(|e| e);
    let sw = |flag: &str| text("sw_vers", &[flag]).unwrap_or_else(|e| e);
    json!({
        "model": sysctl("hw.model"),
        "chip": sysctl("machdep.cpu.brand_string"),
        "performance_cores": sysctl("hw.perflevel0.physicalcpu"),
        "efficiency_cores": sysctl("hw.perflevel1.physicalcpu"),
        "memory_bytes": sysctl("hw.memsize"),
        "os": { "name": sw("-productName"), "version": sw("-productVersion"), "build": sw("-buildVersion") },
    })
}

/// git in `folder`, with no optional lock (it never takes `index.lock`, never rewrites the
/// index: another session's `git add` or `git commit` there is not disturbed), and none of the
/// variables that would point it elsewhere.
pub fn git(folder: &Path, args: &[&str]) -> Result<String, String> {
    let mut command = Command::new("git");
    for variable in GIT_REDIRECTING_VARIABLES {
        command.env_remove(variable);
    }
    command
        .arg("--no-optional-locks")
        .args(args)
        .current_dir(folder);
    output_of("git", &mut command)
}

/// What `program` prints, trimmed; its error, when it cannot run or fails.
pub fn text(program: &str, args: &[&str]) -> Result<String, String> {
    output_of(program, Command::new(program).args(args))
}

/// [`text`], run in `folder`.
pub fn text_in(folder: &Path, program: &str, args: &[&str]) -> Result<String, String> {
    output_of(
        program,
        Command::new(program).args(args).current_dir(folder),
    )
}

/// What `command` prints, trimmed; its error, when it cannot run or fails.
pub fn output_of(program: &str, command: &mut Command) -> Result<String, String> {
    collect(program, start(program, command))
}

/// `command` started with its output captured, for [`collect`]: several can run together.
fn start(program: &str, command: &mut Command) -> Result<Child, String> {
    command
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .map_err(|e| format!("{program}: {e}"))
}

/// What a started `program` prints, trimmed; its error, when it cannot run or fails.
fn collect(program: &str, child: Result<Child, String>) -> Result<String, String> {
    let output = child?
        .wait_with_output()
        .map_err(|e| format!("{program}: {e}"))?;
    if !output.status.success() {
        return Err(format!(
            "{program}: {}: {}",
            output.status,
            String::from_utf8_lossy(&output.stderr).trim()
        ));
    }
    Ok(String::from_utf8_lossy(&output.stdout).trim().to_owned())
}

/// Punctuation a POSIX shell takes literally outside quotes, besides ASCII letters and digits:
/// a word made of them only is not quoted. The same set as `xtask/src/process.rs`, so that the
/// two tools write a command line the same way.
const SHELL_PLAIN: &str = "_-./=:,@+";

/// The words of a command line, each quoted for a POSIX shell when it needs it: the line runs
/// again as it is written.
pub fn command_line(words: &[String]) -> String {
    words.iter().map(|w| quote(w)).collect::<Vec<_>>().join(" ")
}

/// One word, quoted for a POSIX shell when it needs it.
fn quote(word: &str) -> String {
    let plain = !word.is_empty()
        && word
            .chars()
            .all(|c| c.is_ascii_alphanumeric() || SHELL_PLAIN.contains(c));
    if plain {
        return word.to_owned();
    }
    format!("'{}'", word.replace('\'', "'\\''"))
}

/// `text` with the home directory written `<home>` and the user's name `<user>`.
pub fn hide_personal(text: &str) -> String {
    let mut hidden = text.to_owned();
    if let Ok(home) = env::var("HOME")
        && !home.is_empty()
    {
        hidden = hidden.replace(&home, "<home>");
    }
    if let Ok(user) = env::var("USER")
        && !user.is_empty()
    {
        hidden = hidden.replace(&user, "<user>");
    }
    hidden
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn output_needs_a_value() {
        let words = |list: &[&str]| list.iter().map(|w| (*w).to_owned()).collect::<Vec<_>>();
        assert!(arguments(&words(&["--output"])).is_err());
        assert!(arguments(&words(&["--output", "--trial"])).is_err());
        assert!(arguments(&words(&["--output", ""])).is_err());
        assert!(matches!(
            arguments(&words(&["--trial", "--output", "x.json"])),
            Ok((true, Some(_)))
        ));
        assert!(arguments(&words(&["--other"])).is_err());
    }

    #[test]
    fn a_trial_cannot_slip_into_the_results_by_dots() {
        let root = Path::new("/r");
        let sneaky = normalized(Path::new("/r/bench/resultats/brut/../P1/x.json"));
        assert_eq!(sneaky, Path::new("/r/bench/resultats/P1/x.json"));
        assert!(check_output(root, &sneaky, true).is_err());
        assert!(
            check_output(
                root,
                &normalized(Path::new("/r/bench/resultats/brut/./x.json")),
                true
            )
            .is_ok()
        );
        assert!(check_output(root, Path::new("/elsewhere/x.json"), true).is_ok());
    }

    #[test]
    fn quoted_words_run_again() {
        assert_eq!(quote("target/x"), "target/x");
        assert_eq!(
            quote(r#"target.aarch64-apple-darwin.rustflags=["-C","target-cpu=apple-m2"]"#),
            r#"'target.aarch64-apple-darwin.rustflags=["-C","target-cpu=apple-m2"]'"#
        );
        assert_eq!(quote("it's"), r"'it'\''s'");
        assert_eq!(quote(""), "''");
    }

    #[test]
    fn load_averages_are_read() {
        assert_eq!(
            load_averages("{ 6.47 11.14 22.88 }"),
            json!([6.47, 11.14, 22.88])
        );
    }
}
