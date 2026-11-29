//! The side of the measured programs that the benches of `commandes.md` share: their command
//! line, their series of samples, the load threads of the « saturated cores » variants, the
//! thread classes of `ordonnanceur.md`, the resources of the process, and the count of heap
//! allocations in the build that has it (feature `count-allocations`).
//!
//! Nothing here is timed: every helper runs before or after a timed region.

use serde_json::{Map, Value, json};
use std::collections::HashMap;
use std::hint::black_box;
use std::process::Command;
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::thread::{self, JoinHandle};
use std::time::{Duration, Instant};

/// A duration in nanoseconds, saturated (no run lasts 584 years).
pub fn nanos(duration: Duration) -> u64 {
    u64::try_from(duration.as_nanos()).unwrap_or(u64::MAX)
}

/// The command line of a measured program: a mode, then `--name value` pairs.
pub struct Args {
    mode: String,
    values: HashMap<String, String>,
}

impl Args {
    /// Reads `words` (the program's name left out): the mode first, then the pairs.
    pub fn parse(words: impl IntoIterator<Item = String>) -> Result<Self, String> {
        let mut words = words.into_iter();
        let mode = words.next().ok_or("a mode is needed")?;
        let mut values = HashMap::new();
        while let Some(word) = words.next() {
            let name = word
                .strip_prefix("--")
                .ok_or_else(|| format!("'{word}': a --name is expected"))?;
            let value = words
                .next()
                .ok_or_else(|| format!("--{name} needs a value"))?;
            values.insert(name.to_owned(), value);
        }
        Ok(Self { mode, values })
    }

    /// The mode.
    pub fn mode(&self) -> &str {
        &self.mode
    }

    /// The value of `--name`.
    pub fn text(&self, name: &str) -> Result<&str, String> {
        self.values
            .get(name)
            .map(String::as_str)
            .ok_or_else(|| format!("--{name} is needed"))
    }

    /// The value of `--name`, read as a number.
    pub fn number<T: std::str::FromStr>(&self, name: &str) -> Result<T, String> {
        let text = self.text(name)?;
        text.parse()
            .map_err(|_| format!("--{name}: cannot read '{text}'"))
    }

    /// The value of `--name`, a list separated by commas; empty when the value is `-`.
    pub fn list(&self, name: &str) -> Result<Vec<String>, String> {
        let text = self.text(name)?;
        if text == "-" {
            return Ok(Vec::new());
        }
        Ok(text.split(',').map(|s| s.trim().to_owned()).collect())
    }

    /// The value of `--name`, a list of numbers separated by commas.
    pub fn numbers<T: std::str::FromStr>(&self, name: &str) -> Result<Vec<T>, String> {
        self.list(name)?
            .iter()
            .map(|t| {
                t.parse()
                    .map_err(|_| format!("--{name}: cannot read '{t}'"))
            })
            .collect()
    }
}

/// One series of a run: its identifier, what describes it, its samples by metric, and its
/// counters. The bench's command merges the series of the same identifier over its runs.
pub struct Series {
    id: String,
    info: Map<String, Value>,
    samples: Map<String, Value>,
    counters: Map<String, Value>,
}

impl Series {
    /// An empty series.
    pub fn new(id: impl Into<String>) -> Self {
        Self {
            id: id.into(),
            info: Map::new(),
            samples: Map::new(),
            counters: Map::new(),
        }
    }

    /// Adds what describes the series (the same in every run).
    pub fn info(mut self, name: &str, value: Value) -> Self {
        self.info.insert(name.to_owned(), value);
        self
    }

    /// Adds the samples of a metric, in the unit its name says.
    pub fn samples(mut self, name: &str, values: &[u64]) -> Self {
        self.samples.insert(name.to_owned(), json!(values));
        self
    }

    /// Adds a counter, summed over the runs.
    pub fn counter(mut self, name: &str, value: u64) -> Self {
        self.counters.insert(name.to_owned(), json!(value));
        self
    }

    /// The series as the run writes it.
    pub fn to_json(&self) -> Value {
        json!({
            "id": self.id,
            "info": self.info,
            "samples": self.samples,
            "counters": self.counters,
        })
    }
}

/// Writes the output of a run.
pub fn write_output(path: &str, value: &Value) -> Result<(), String> {
    let text = serde_json::to_string(value).map_err(|e| e.to_string())?;
    std::fs::write(path, text).map_err(|e| format!("{path}: {e}"))
}

/// A child process of the measured program (a server, a relay), killed and waited for when
/// dropped.
pub struct Spawned {
    child: std::process::Child,
    /// What the child wrote after `ready ` once it listened.
    pub ready: String,
}

impl Spawned {
    /// This program started again with `args`, its output in a pipe, its input as given.
    fn spawn(args: &[String], input: std::process::Stdio) -> Result<std::process::Child, String> {
        let program = std::env::current_exe().map_err(|e| format!("current_exe: {e}"))?;
        Command::new(program)
            .args(args)
            .stdin(input)
            .stdout(std::process::Stdio::piped())
            .spawn()
            .map_err(|e| format!("{}: {e}", args.join(" ")))
    }

    /// Starts this program again with `args`, and waits for its line `ready <text>`.
    pub fn start(args: &[String]) -> Result<Self, String> {
        use std::io::BufRead;
        let mut child = Self::spawn(args, std::process::Stdio::null())?;
        let mut line = String::new();
        let read = match child.stdout.take() {
            Some(out) => std::io::BufReader::new(out).read_line(&mut line),
            None => Ok(0),
        };
        let ready = line.trim().strip_prefix("ready ").map(str::to_owned);
        match (read, ready) {
            (Ok(_), Some(ready)) => Ok(Self { child, ready }),
            (read, _) => {
                let _ = child.kill();
                let _ = child.wait();
                Err(format!(
                    "{} did not get ready ({read:?}, '{}')",
                    args.join(" "),
                    line.trim()
                ))
            }
        }
    }

    /// Starts this program again with `args`, its input and its output in pipes, given back;
    /// without waiting for a line (a server over standard input and output).
    pub fn piped(
        args: &[String],
    ) -> Result<(Self, std::process::ChildStdin, std::process::ChildStdout), String> {
        let mut child = Self::spawn(args, std::process::Stdio::piped())?;
        match (child.stdin.take(), child.stdout.take()) {
            (Some(input), Some(output)) => Ok((
                Self {
                    child,
                    ready: String::new(),
                },
                input,
                output,
            )),
            _ => {
                let _ = child.kill();
                let _ = child.wait();
                Err(format!("{}: no pipes", args.join(" ")))
            }
        }
    }

    /// Waits for the child to end; its status.
    pub fn wait(&mut self) -> Result<std::process::ExitStatus, String> {
        self.child.wait().map_err(|e| format!("wait: {e}"))
    }
}

impl Drop for Spawned {
    fn drop(&mut self) {
        let _ = self.child.kill();
        let _ = self.child.wait();
    }
}

/// The number of logical cores the system gives this process.
pub fn logical_cores() -> usize {
    thread::available_parallelism().map_or(1, usize::from)
}

/// Rounds of the load loop between two looks at the stop flag: a few microseconds.
const ROUNDS_PER_LOOK: u32 = 4096;

/// Load threads that occupy cores with pure computation: an arithmetic chain on registers, no
/// allocation, no memory shared but the stop flag, no system call. Default class (the class a
/// thread of the process gets when it sets none): the « normal priority » of the demand.
pub struct Load {
    stop: Arc<AtomicBool>,
    threads: Vec<JoinHandle<u64>>,
}

impl Load {
    /// Starts `count` load threads.
    pub fn start(count: usize) -> Result<Self, String> {
        let stop = Arc::new(AtomicBool::new(false));
        let mut threads = Vec::with_capacity(count);
        for k in 0..count {
            let stop = Arc::clone(&stop);
            let seed = k as u64 + 1;
            let thread = thread::Builder::new()
                .name(format!("load-{k}"))
                .spawn(move || compute_until(&stop, seed))
                .map_err(|e| format!("load thread: {e}"))?;
            threads.push(thread);
        }
        Ok(Self { stop, threads })
    }

    /// Stops the load threads and waits for them.
    pub fn stop(self) -> Result<(), String> {
        self.stop.store(true, Ordering::Relaxed);
        for thread in self.threads {
            black_box(thread.join().map_err(|_| "a load thread panicked")?);
        }
        Ok(())
    }
}

/// One round of arithmetic: a linear congruential step and a shift mix (Knuth's MMIX
/// constants), so that the compiler can neither fold nor vectorise the chain.
fn round(x: u64) -> u64 {
    let x = x
        .wrapping_mul(6_364_136_223_846_793_005)
        .wrapping_add(1_442_695_040_888_963_407);
    x ^ (x >> 29)
}

fn compute_until(stop: &AtomicBool, seed: u64) -> u64 {
    let mut x = seed;
    while !stop.load(Ordering::Relaxed) {
        for _ in 0..ROUNDS_PER_LOOK {
            x = round(x);
        }
        x = black_box(x);
    }
    x
}

/// Five of the six thread classes of `ordonnanceur.md`, each posed by one level of `gdt-cpus`
/// (its table §3.4), or `unset`: the thread keeps the class it was born with. The sixth,
/// `FixedRealtime`, is left out: it takes the thread out of the classes for good, and the
/// design never makes it a default.
pub const CLASSES: [&str; 6] = ["critical", "prompt", "standard", "economy", "idle", "unset"];

/// Whether `name` is a class this module poses.
pub fn is_class(name: &str) -> bool {
    CLASSES.contains(&name)
}

/// Poses the class `name` on the calling thread; what `gdt-cpus` says it applied.
pub fn set_class(name: &str) -> Result<Value, String> {
    use gdt_cpus::ThreadPriority as P;
    let level = match name {
        "critical" => P::Highest,
        "prompt" => P::Normal,
        "standard" => P::BelowNormal,
        "economy" => P::Lowest,
        "idle" => P::Background,
        "unset" => return Ok(json!({ "class": "unset" })),
        _ => return Err(format!("unknown thread class '{name}'")),
    };
    let applied = gdt_cpus::set_thread_priority(level).map_err(|e| format!("{name}: {e}"))?;
    Ok(json!({ "class": name, "applied": format!("{applied:?}") }))
}

/// The resources the process has used so far (`getrusage`).
#[derive(Clone, Copy, Default, Debug, PartialEq, Eq)]
pub struct Usage {
    /// CPU time in user mode, in ns (microsecond resolution).
    pub user_ns: u64,
    /// CPU time in the system, in ns (microsecond resolution).
    pub system_ns: u64,
    /// Voluntary context switches (the thread waited).
    pub voluntary_switches: u64,
    /// Involuntary context switches (the thread was preempted).
    pub involuntary_switches: u64,
}

impl Usage {
    /// The resources of the process now.
    pub fn now() -> Result<Self, String> {
        use nix::sys::resource::{UsageWho, getrusage};
        let usage = getrusage(UsageWho::RUSAGE_SELF).map_err(|e| format!("getrusage: {e}"))?;
        let ns = |t: nix::sys::time::TimeVal| {
            u64::try_from(t.tv_sec()).unwrap_or(0) * 1_000_000_000
                + u64::try_from(t.tv_usec()).unwrap_or(0) * 1_000
        };
        Ok(Self {
            user_ns: ns(usage.user_time()),
            system_ns: ns(usage.system_time()),
            voluntary_switches: u64::try_from(usage.voluntary_context_switches()).unwrap_or(0),
            involuntary_switches: u64::try_from(usage.involuntary_context_switches()).unwrap_or(0),
        })
    }

    /// What was used between `earlier` and `self`.
    pub fn since(&self, earlier: &Self) -> Self {
        Self {
            user_ns: self.user_ns.saturating_sub(earlier.user_ns),
            system_ns: self.system_ns.saturating_sub(earlier.system_ns),
            voluntary_switches: self
                .voluntary_switches
                .saturating_sub(earlier.voluntary_switches),
            involuntary_switches: self
                .involuntary_switches
                .saturating_sub(earlier.involuntary_switches),
        }
    }

    /// From four whole numbers, in the order of the fields.
    pub fn from_array(values: [u64; 4]) -> Self {
        Self {
            user_ns: values[0],
            system_ns: values[1],
            voluntary_switches: values[2],
            involuntary_switches: values[3],
        }
    }
}

/// The number of threads of process `pid`, as `ps -M` lists them (one line per thread, after
/// a header).
pub fn thread_count(pid: u32) -> Result<u64, String> {
    let output = Command::new("ps")
        .args(["-M", "-p", &pid.to_string()])
        .env("LC_ALL", "C")
        .output()
        .map_err(|e| format!("ps: {e}"))?;
    if !output.status.success() {
        return Err(format!("ps -M: {}", output.status));
    }
    let lines = String::from_utf8_lossy(&output.stdout)
        .lines()
        .filter(|l| !l.trim().is_empty())
        .count();
    Ok(lines.saturating_sub(1) as u64)
}

/// The cost of reading the clock twice around nothing, in ns: the floor of every timed call.
pub fn clock_read_ns(tries: u32) -> u64 {
    let mut samples: Vec<u64> = (0..tries)
        .map(|_| {
            let a = Instant::now();
            nanos(black_box(Instant::now()) - a)
        })
        .collect();
    samples.sort_unstable();
    samples.get(samples.len() / 2).copied().unwrap_or(0)
}

/// Heap allocations of the whole process so far: allocations, reallocations, bytes allocated.
#[derive(Clone, Copy, Default, Debug, PartialEq, Eq)]
pub struct Allocations {
    /// Calls to allocate.
    pub allocations: u64,
    /// Calls to reallocate.
    pub reallocations: u64,
    /// Bytes allocated.
    pub bytes: u64,
}

impl Allocations {
    /// What happened between `earlier` and `self`.
    pub fn since(&self, earlier: &Self) -> Self {
        Self {
            allocations: self.allocations.saturating_sub(earlier.allocations),
            reallocations: self.reallocations.saturating_sub(earlier.reallocations),
            bytes: self.bytes.saturating_sub(earlier.bytes),
        }
    }
}

#[cfg(feature = "count-allocations")]
mod counting {
    use stats_alloc::{INSTRUMENTED_SYSTEM, StatsAlloc};
    use std::alloc::System;

    #[global_allocator]
    static GLOBAL: &StatsAlloc<System> = &INSTRUMENTED_SYSTEM;

    pub fn now() -> Option<super::Allocations> {
        let s = GLOBAL.stats();
        Some(super::Allocations {
            allocations: s.allocations as u64,
            reallocations: s.reallocations as u64,
            bytes: s.bytes_allocated as u64,
        })
    }
}

#[cfg(not(feature = "count-allocations"))]
mod counting {
    pub fn now() -> Option<super::Allocations> {
        None
    }
}

/// Whether this build counts allocations.
pub const COUNTS_ALLOCATIONS: bool = cfg!(feature = "count-allocations");

/// The allocations of the whole process so far (every thread); `None` in a build that does not
/// count.
pub fn allocations() -> Option<Allocations> {
    counting::now()
}

/// Pairs of readings by which [`describe`] finds the cost of reading the clock, a median. Not a
/// setting: it describes the clock, as the changes by which [`describe`] finds its step do
/// (`bench_runner::DEFAULT_CLOCK_STEP_CHANGES`).
const CLOCK_READ_TRIES: u32 = 10_000;

/// The extensions [`describe`] reports, a few of each architecture the engine targets: the
/// command checks that each is on exactly when the level read turns it on, and that one at
/// least is on. The one list: the tests of the command read it from this source.
pub const TARGET_FEATURES: [&str; 8] = [
    "neon", "bf16", "i8mm", "sse2", "sse4.2", "avx2", "fma", "avx512f",
];

/// Whether this build has the extension `name` on; `None` for a name not in
/// [`TARGET_FEATURES`]. `cfg!` takes a literal name only, hence one arm per name.
fn target_feature_on(name: &str) -> Option<bool> {
    match name {
        "neon" => Some(cfg!(target_feature = "neon")),
        "bf16" => Some(cfg!(target_feature = "bf16")),
        "i8mm" => Some(cfg!(target_feature = "i8mm")),
        "sse2" => Some(cfg!(target_feature = "sse2")),
        "sse4.2" => Some(cfg!(target_feature = "sse4.2")),
        "avx2" => Some(cfg!(target_feature = "avx2")),
        "fma" => Some(cfg!(target_feature = "fma")),
        "avx512f" => Some(cfg!(target_feature = "avx512f")),
        _ => None,
    }
}

/// What a measured program says of itself: its build, the clock it reads, the machine's
/// logical cores.
pub fn describe() -> Value {
    let features: Map<String, Value> = TARGET_FEATURES
        .iter()
        .filter_map(|name| Some(((*name).to_owned(), json!(target_feature_on(name)?))))
        .collect();
    let mut described = json!({
        "debug_assertions": cfg!(debug_assertions),
        "counts_allocations": COUNTS_ALLOCATIONS,
        "target_arch": std::env::consts::ARCH,
        "target_features": features,
        "clock_read_ns": clock_read_ns(CLOCK_READ_TRIES),
        "logical_cores": logical_cores(),
        "pid": std::process::id(),
    });
    let changes = bench_runner::clock_step_changes();
    if let Err(message) = &changes {
        eprintln!("{message}");
    }
    if let Some(fields) = described.as_object_mut() {
        fields.extend(clock_fields(changes, bench_runner::clock_step_ns));
    }
    described
}

/// The field of the step of the clock, in nanoseconds.
const CLOCK_RESOLUTION: &str = "clock_resolution_ns";

/// The field that says why the changes of the clock read for its step were refused.
const CLOCK_STEP_CHANGES_REFUSED: &str = "clock_step_changes_refused";

/// The fields of the step of the clock: the step `step` reads in the changes the setting gave,
/// `null` when the clock gives none; a value the variable of the setting holds wrongly is said
/// in [`CLOCK_STEP_CHANGES_REFUSED`], never taken for a clock without a step.
fn clock_fields(
    changes: Result<u64, String>,
    step: impl Fn(u64) -> Option<f64>,
) -> Vec<(String, Value)> {
    match changes {
        Ok(changes) => vec![(CLOCK_RESOLUTION.to_owned(), json!(step(changes)))],
        Err(message) => vec![
            (CLOCK_RESOLUTION.to_owned(), Value::Null),
            (CLOCK_STEP_CHANGES_REFUSED.to_owned(), json!(message)),
        ],
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Every listed extension has its arm, and `describe` reports each of them.
    #[test]
    fn every_listed_feature_is_described() {
        assert!(
            TARGET_FEATURES
                .iter()
                .all(|f| target_feature_on(f).is_some())
        );
        assert_eq!(target_feature_on("not-a-feature"), None);
        let described = describe();
        let reported = described["target_features"].as_object();
        assert!(reported.is_some_and(|r| r.len() == TARGET_FEATURES.len()));
        assert!(
            TARGET_FEATURES
                .iter()
                .all(|f| described["target_features"][*f].is_boolean())
        );
    }

    /// The step of the clock is published from the changes the setting gave; a value of the
    /// setting refused is said, beside a step that is not read.
    #[test]
    fn a_wrong_value_of_the_changes_of_the_clock_is_said() {
        let read = clock_fields(Ok(4), |changes| Some(changes as f64));
        assert_eq!(read, [(CLOCK_RESOLUTION.to_owned(), json!(4.0))]);
        let message = "T3DD_BENCH_CLOCK_STEP_CHANGES must be at least 1, not 0";
        let refused = clock_fields(Err(message.to_owned()), |_| Some(1.0));
        assert_eq!(
            refused,
            [
                (CLOCK_RESOLUTION.to_owned(), Value::Null),
                (CLOCK_STEP_CHANGES_REFUSED.to_owned(), json!(message)),
            ]
        );
    }

    #[test]
    fn arguments_are_read() {
        let words = ["run", "--n", "3", "--list", "a,b", "--none", "-"];
        let args = Args::parse(words.iter().map(|w| (*w).to_owned()));
        assert!(args.is_ok());
        let Ok(args) = args else { return };
        assert_eq!(args.mode(), "run");
        assert_eq!(args.number::<u32>("n"), Ok(3));
        assert_eq!(args.list("list"), Ok(vec!["a".to_owned(), "b".to_owned()]));
        assert_eq!(args.list("none"), Ok(Vec::new()));
        assert!(args.text("absent").is_err());
        assert!(Args::parse(["run", "--n"].iter().map(|w| (*w).to_owned())).is_err());
        assert!(Args::parse(["run", "n"].iter().map(|w| (*w).to_owned())).is_err());
    }

    #[test]
    fn a_load_stops_when_told() {
        let load = Load::start(2);
        assert!(load.is_ok());
        if let Ok(load) = load {
            assert!(load.stop().is_ok());
        }
    }

    #[test]
    fn the_resources_and_the_threads_are_read() {
        let usage = Usage::now();
        assert!(usage.is_ok());
        let threads = thread_count(std::process::id());
        assert!(threads.is_ok_and(|n| n >= 1));
        let a = Usage::from_array([5, 6, 7, 8]);
        let fields = Usage {
            user_ns: 5,
            system_ns: 6,
            voluntary_switches: 7,
            involuntary_switches: 8,
        };
        assert_eq!(a, fields);
        assert_eq!(
            a.since(&Usage::from_array([1, 1, 1, 9])),
            Usage::from_array([4, 5, 6, 0])
        );
    }

    #[test]
    fn classes_are_known_or_refused() {
        assert!(set_class("unset").is_ok());
        assert!(set_class("nonsense").is_err());
        assert!(is_class("economy"));
    }
}
