//! The machine side of a bench: everything a run does that does not depend on what the bench
//! measures.
//!
//! A bench implements [`Bench`] (its name, where its result goes, how it builds, how it runs)
//! and calls [`main`] from its own binary. [`main`] then:
//!
//! 1. reads the command line: `[--trial] [--output <file>]`;
//! 2. takes the lock of the machine, one bench at a time, or refuses;
//! 3. refuses when a compiler, Cargo or the build-time tool runs (its own launcher excepted),
//!    or when the working tree has changes (a measure is taken on a commit);
//! 4. builds the bench ([`Bench::build`]);
//! 5. waits for a quiet machine: the total load of the other programs under a limit, or the
//!    longest wait spent; then checks the refusals of step 3 again;
//! 6. reads the conditions of the machine, runs the bench ([`Bench::run`]), reads them again;
//! 7. writes one JSON: machine, OS, commit, command, date, settings, conditions before and
//!    after, and the bench's own result, with the home directory and the user's name hidden.
//!
//! A trial (`--trial`) proves that a bench runs; it is not a measure. It does not wait, accepts
//! a working tree with changes and a compiler running (its result lists them), says
//! `"trial": true` in its result, and refuses to write under `bench/resultats/` but in
//! `bench/resultats/brut/`.
//!
//! Settings, each an environment variable holding a whole number; unset, it takes its default;
//! set but not a whole number, it is refused:
//!
//! | Variable | Default | Meaning |
//! |----------|---------|---------|
//! | `T3DD_BENCH_LOAD_LIMIT_PERCENT` | 400 | total load of the other programs under which the run starts, in percent of one core |
//! | `T3DD_BENCH_WAIT_LIMIT_SECONDS` | 600 | longest wait for that |
//! | `T3DD_BENCH_POLL_SECONDS` | 10 | pause between two looks at the load |
//!
//! Exit status: 0 measured; 1 the bench failed; 2 a command line or a setting not understood;
//! 3 refused; 4 the load of the machine cannot be read.

use serde_json::{Value, json};
use std::collections::{HashMap, HashSet};
use std::path::{Path, PathBuf};
use std::process::{Command, ExitCode};
use std::time::{Duration, Instant};
use std::{env, fs, thread};

/// What a run gives the bench.
pub struct Context {
    /// Root of the repository.
    pub root: PathBuf,
    /// Folder of the raw outputs of this run, under `bench/resultats/brut/`, ignored by git.
    pub raw: PathBuf,
    /// Whether this run is a trial, not a measure.
    pub trial: bool,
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
    /// Builds what the bench runs. A compiler may run here: the machine is not measured yet.
    fn build(&mut self, context: &Context) -> Result<(), String>;
    /// Runs the measure on a quiet machine, and returns its result.
    fn run(&mut self, context: &Context) -> Result<Value, String>;
}

/// Why a run stopped.
enum Stop {
    Usage(String),
    Refused(String),
    Load(String),
    Failed(String),
}

/// The lock of the machine: one folder holding the process number of the run that holds it,
/// created at once or not at all. Shared by every bench of this library.
const LOCK: &str = "/tmp/t3dd-bench.lock";

/// The lock of the build-time bench of P0, which runs on the same machine.
const OTHER_LOCKS: [&str; 1] = ["/tmp/t3dd-build-time-bench.lock"];

/// Programs that make a run refuse to start: a compiler, Cargo, or the build-time tool.
const BUSY: [&str; 4] = ["rustc", "cargo", "clippy-driver", "xtask"];

/// Number of the busiest processes written in the conditions.
const LISTED_PROCESSES: usize = 7;

const DEFAULT_LOAD_LIMIT_PERCENT: u64 = 400;
const DEFAULT_WAIT_LIMIT_SECONDS: u64 = 600;
const DEFAULT_POLL_SECONDS: u64 = 10;

/// Runs `bench` with the machine side around it; the exit status of the process.
pub fn main(bench: &mut dyn Bench) -> ExitCode {
    match drive(bench) {
        Ok(()) => ExitCode::SUCCESS,
        Err(stop) => {
            let (code, message) = match stop {
                Stop::Failed(m) => (1, m),
                Stop::Usage(m) => (2, m),
                Stop::Refused(m) => (3, m),
                Stop::Load(m) => (4, m),
            };
            eprintln!("{}: {}", bench.name(), hide_personal(&message));
            ExitCode::from(code)
        }
    }
}

/// The settings of the machine side, as read.
struct Settings {
    load_limit: u64,
    wait_limit: u64,
    poll: u64,
}

fn setting(name: &str, default: u64) -> Result<u64, Stop> {
    match env::var(name) {
        Err(env::VarError::NotPresent) => Ok(default),
        Ok(value) => value
            .parse()
            .map_err(|_| Stop::Usage(format!("{name} must be a whole number, not '{value}'"))),
        Err(env::VarError::NotUnicode(_)) => Err(Stop::Usage(format!("{name} is not text"))),
    }
}

fn drive(bench: &mut dyn Bench) -> Result<(), Stop> {
    let args: Vec<String> = env::args().skip(1).collect();
    let (mut trial, mut output) = (false, None);
    let mut words = args.iter();
    while let Some(word) = words.next() {
        match word.as_str() {
            "--trial" => trial = true,
            "--output" => output = words.next().cloned(),
            other => {
                return Err(Stop::Usage(format!(
                    "unknown argument '{other}'; usage: [--trial] [--output <file>]"
                )));
            }
        }
    }
    let settings = Settings {
        load_limit: setting("T3DD_BENCH_LOAD_LIMIT_PERCENT", DEFAULT_LOAD_LIMIT_PERCENT)?,
        wait_limit: setting("T3DD_BENCH_WAIT_LIMIT_SECONDS", DEFAULT_WAIT_LIMIT_SECONDS)?,
        poll: setting("T3DD_BENCH_POLL_SECONDS", DEFAULT_POLL_SECONDS)?.max(1),
    };
    let root = PathBuf::from(text("git", &["rev-parse", "--show-toplevel"]).map_err(Stop::Usage)?);
    let output = match output {
        Some(given) => env::current_dir()
            .map_err(|e| Stop::Usage(e.to_string()))?
            .join(given),
        None => root.join(bench.default_output()),
    };
    check_output(&root, &output, trial)?;

    let _lock = Lock::take()?;
    let ancestors = ancestors();
    refuse_unless_alone(&root, trial, &ancestors)?;

    let stamp = text("date", &["-u", "+%Y%m%dT%H%M%SZ"]).map_err(Stop::Failed)?;
    let raw = root
        .join("bench/resultats/brut")
        .join(bench.name())
        .join(&stamp);
    fs::create_dir_all(&raw).map_err(|e| Stop::Failed(format!("{}: {e}", raw.display())))?;
    let context = Context {
        root: root.clone(),
        raw,
        trial,
    };
    let started = Instant::now();
    bench.build(&context).map_err(Stop::Failed)?;

    let wait = wait_for_quiet(&settings, trial)?;
    refuse_unless_alone(&root, trial, &ancestors)?;

    let busy_before = busy(&ancestors);
    let before = conditions();
    let date = text("date", &["-u", "+%Y-%m-%dT%H:%M:%SZ"]).map_err(Stop::Failed)?;
    let measured = Instant::now();
    let result = bench.run(&context);
    let run_seconds = measured.elapsed().as_secs_f64();
    let after = conditions();
    let busy_after = busy(&ancestors);

    let t3dd: serde_json::Map<String, Value> = env::vars()
        .filter(|(name, _)| name.starts_with("T3DD_"))
        .map(|(name, value)| (name, Value::String(value)))
        .collect();
    let envelope = json!({
        "bench": bench.name(),
        "trial": trial,
        "date_utc": date,
        "commit": text_in(&root, "git", &["rev-parse", "HEAD"]).unwrap_or_default(),
        "tree_clean": tree_changes(&root).is_empty(),
        "command": format!("{} {}", bench.launch(), args.join(" ")),
        "environment": t3dd,
        "machine": machine(),
        "settings": {
            "load_limit_percent": settings.load_limit,
            "wait_limit_seconds": settings.wait_limit,
            "poll_seconds": settings.poll,
        },
        "wait": wait,
        "conditions": { "before": before, "after": after },
        "compiler_or_cargo_running": { "before": busy_before, "after": busy_after },
        "seconds": { "build_and_wait": measured.duration_since(started).as_secs_f64(), "run": run_seconds },
        "result": match &result { Ok(value) => value.clone(), Err(message) => json!({ "error": message }) },
    });
    let written = hide_personal(
        &serde_json::to_string_pretty(&envelope).map_err(|e| Stop::Failed(e.to_string()))?,
    );
    let target = if result.is_ok() {
        output
    } else {
        context.raw.join("failed.json")
    };
    if let Some(folder) = target.parent() {
        fs::create_dir_all(folder)
            .map_err(|e| Stop::Failed(format!("{}: {e}", folder.display())))?;
    }
    fs::write(&target, written + "\n")
        .map_err(|e| Stop::Failed(format!("{}: {e}", target.display())))?;
    eprintln!(
        "{}: wrote {}",
        bench.name(),
        hide_personal(&target.display().to_string())
    );
    result.map(|_| ()).map_err(|m| {
        Stop::Failed(format!(
            "{m} (what was read: {})",
            hide_personal(&target.display().to_string())
        ))
    })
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
    let results = root.join("bench/resultats");
    if trial && output.starts_with(&results) && !output.starts_with(results.join("brut")) {
        return Err(Stop::Refused(format!(
            "a trial is not a measure: write it outside bench/resultats/ or in bench/resultats/brut/, not {}",
            output.display()
        )));
    }
    Ok(())
}

/// The lock of the machine, removed when the run ends, whatever ends it but a kill: an
/// interrupted run leaves it, and the next one says how to remove it.
struct Lock;

impl Lock {
    fn take() -> Result<Self, Stop> {
        for other in OTHER_LOCKS {
            if Path::new(other).exists() {
                return Err(Stop::Refused(format!(
                    "the build-time bench holds its lock ({other})"
                )));
            }
        }
        if let Err(error) = fs::create_dir(LOCK) {
            let holder = fs::read_to_string(Path::new(LOCK).join("pid")).unwrap_or_default();
            let holder = holder.trim();
            let alive = !holder.is_empty()
                && Command::new("ps")
                    .args(["-p", holder])
                    .output()
                    .is_ok_and(|o| o.status.success());
            return Err(Stop::Refused(if alive {
                format!("another bench holds the lock of the machine ({LOCK}), process {holder}")
            } else {
                format!(
                    "the lock of the machine ({LOCK}) was left by an interrupted run (process {}, \
                     no longer running; {error}); once sure no bench runs, remove it with: rm -r {LOCK}",
                    if holder.is_empty() { "unknown" } else { holder }
                )
            }));
        }
        let lock = Lock;
        fs::write(Path::new(LOCK).join("pid"), std::process::id().to_string())
            .map_err(|e| Stop::Refused(format!("{LOCK}: {e}")))?;
        Ok(lock)
    }
}

impl Drop for Lock {
    fn drop(&mut self) {
        let _removed = fs::remove_dir_all(LOCK);
    }
}

/// Every process as `ps` lists it: number, parent, name of its program.
fn processes() -> Vec<(u32, u32, String)> {
    let listing = text("ps", &["-Ao", "pid=,ppid=,comm="]).unwrap_or_default();
    listing
        .lines()
        .filter_map(|line| {
            let mut fields = line.split_whitespace();
            let pid = fields.next()?.parse().ok()?;
            let ppid = fields.next()?.parse().ok()?;
            let program = fields.collect::<Vec<_>>().join(" ");
            Some((pid, ppid, program))
        })
        .collect()
}

/// This process and the ones that launched it: the `cargo run` of the bench is not a build
/// that would disturb it.
fn ancestors() -> HashSet<u32> {
    let parents: HashMap<u32, u32> = processes()
        .into_iter()
        .map(|(pid, ppid, _)| (pid, ppid))
        .collect();
    let mut chain = HashSet::new();
    let mut pid = std::process::id();
    while pid > 1 && chain.insert(pid) {
        pid = parents.get(&pid).copied().unwrap_or(0);
    }
    chain
}

/// The compilers, Cargo and build-time tools running, launchers of this run excepted.
fn busy(ancestors: &HashSet<u32>) -> Vec<String> {
    processes()
        .into_iter()
        .filter(|(pid, _, program)| {
            let name = program.rsplit('/').next().unwrap_or(program);
            !ancestors.contains(pid) && BUSY.contains(&name)
        })
        .map(|(pid, _, program)| format!("{pid} {program}"))
        .collect()
}

fn tree_changes(root: &Path) -> String {
    text_in(root, "git", &["status", "--porcelain"]).unwrap_or_else(|e| e)
}

/// A measure refuses; a trial goes on, and its result lists what ran.
fn refuse_unless_alone(root: &Path, trial: bool, ancestors: &HashSet<u32>) -> Result<(), Stop> {
    let running = busy(ancestors);
    if !trial && !running.is_empty() {
        return Err(Stop::Refused(format!(
            "a compiler, Cargo or the build-time tool is running; a bench runs alone: {}",
            running.join(", ")
        )));
    }
    let changes = tree_changes(root);
    if !trial && !changes.is_empty() {
        return Err(Stop::Refused(format!(
            "the working tree has changes; a measure is taken on a commit:\n{changes}"
        )));
    }
    Ok(())
}

/// The total load of the other programs, in percent of one core: the sum of their `%cpu`, as
/// `ps` gives it on macOS (a decaying average over up to a minute, behind the machine), read in
/// the C locale.
fn total_load() -> Result<u64, Stop> {
    let output = Command::new("ps")
        .args(["-Ao", "pid=,%cpu="])
        .env("LC_ALL", "C")
        .output()
        .map_err(|e| Stop::Load(format!("cannot read the load of the machine: {e}")))?;
    let me = std::process::id();
    let mut sum = 0.0;
    for line in String::from_utf8_lossy(&output.stdout).lines() {
        let mut fields = line.split_whitespace();
        let (Some(pid), Some(cpu)) = (fields.next(), fields.next()) else {
            continue;
        };
        let (Ok(pid), Ok(cpu)) = (pid.parse::<u32>(), cpu.parse::<f64>()) else {
            return Err(Stop::Load(format!(
                "cannot read the load of the machine (read '{line}')"
            )));
        };
        if pid != me {
            sum += cpu;
        }
    }
    // A sum of non-negative shares, truncated to a whole percent as the limit is written.
    Ok(sum as u64)
}

/// Waits for the load under its limit, at most the longest wait; a trial does not wait.
fn wait_for_quiet(settings: &Settings, trial: bool) -> Result<Value, Stop> {
    let mut waited = 0;
    let mut load = total_load()?;
    while !trial && load >= settings.load_limit && waited < settings.wait_limit {
        thread::sleep(Duration::from_secs(settings.poll));
        waited += settings.poll;
        load = total_load()?;
    }
    Ok(json!({
        "waited_seconds": waited,
        "load_percent_at_start": load,
        "quiet": load < settings.load_limit,
        "skipped_for_a_trial": trial,
    }))
}

/// The conditions of the machine: load, power, energy mode, thermal notes, busiest programs.
fn conditions() -> Value {
    let lines = |result: Result<String, String>| -> Value {
        match result {
            Ok(out) => out.lines().map(str::to_owned).collect(),
            Err(error) => json!({ "error": error }),
        }
    };
    let energy = text("pmset", &["-g"]).map(|all| {
        all.lines()
            .filter(|line| line.to_lowercase().contains("powermode"))
            .collect::<Vec<_>>()
            .join("\n")
    });
    let busiest = text_env("ps", &["-Ao", "%cpu,comm", "-r"], ("LC_ALL", "C")).map(|all| {
        all.lines()
            .take(LISTED_PROCESSES + 1)
            .collect::<Vec<_>>()
            .join("\n")
    });
    json!({
        "load_percent": total_load().ok(),
        "power": lines(text("pmset", &["-g", "batt"])),
        "energy_mode": lines(energy),
        "thermal": lines(text("pmset", &["-g", "therm"])),
        "busiest_processes": lines(busiest),
    })
}

fn machine() -> Value {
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

/// What `program` prints, trimmed; its error, when it cannot run or fails.
pub fn text(program: &str, args: &[&str]) -> Result<String, String> {
    finish(program, Command::new(program).args(args))
}

/// [`text`], run in `folder`.
pub fn text_in(folder: &Path, program: &str, args: &[&str]) -> Result<String, String> {
    finish(
        program,
        Command::new(program).args(args).current_dir(folder),
    )
}

fn text_env(program: &str, args: &[&str], (key, value): (&str, &str)) -> Result<String, String> {
    finish(program, Command::new(program).args(args).env(key, value))
}

fn finish(program: &str, command: &mut Command) -> Result<String, String> {
    let output = command.output().map_err(|e| format!("{program}: {e}"))?;
    if !output.status.success() {
        return Err(format!(
            "{program}: {}: {}",
            output.status,
            String::from_utf8_lossy(&output.stderr).trim()
        ));
    }
    Ok(String::from_utf8_lossy(&output.stdout).trim().to_owned())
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
