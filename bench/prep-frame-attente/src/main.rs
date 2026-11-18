//! The command of the preparatory bench `prep-frame-attente`: how the frame conductor waits for
//! a deadline on macOS, what its wake by another thread costs, what a sleeping process costs,
//! and the memory throughput of the processor (README.md of the bench).
//!
//! From the root of the repository:
//!
//! ```text
//! cargo run --manifest-path bench/prep-frame-attente/Cargo.toml --target-dir target/bench/prep-frame-attente -- [--trial] [--output <file>]
//! ```
//!
//! The machine side (lock, refusals, pause, wait, conditions, result file) is `bench-runner`'s.
//! This command does what is the bench's own: it reads and checks every setting before
//! anything is built (`settings.rs`, the table in README.md); it refuses an environment that
//! would change the build behind its level and profile; it builds the timed program (`timed/`)
//! once, at the CPU level of the repository and with the release profile restated by
//! `--config`, and checks what it was compiled for; it runs the parts in turn (part A once per
//! load, part C once per period, watched by `top`), reading the conditions of the machine after
//! each launch; then it reads the figures against the demand's rules (`rules.rs`). With a class
//! on the waiting thread of part A, it reads part A against a published result run without
//! one (the baseline), and names its result after the variant (`Settings::output`).

mod rules;
mod settings;

use bench_runner::{Bench, Context, Stop, command_line, output_of, text_in};
use serde_json::{Map, Value, json};
use settings::Settings;
use std::io::{BufRead, BufReader, Write};
use std::path::{Path, PathBuf};
use std::process::{Child, ChildStdin, ChildStdout, Command, ExitCode, Stdio};
use std::sync::OnceLock;
use std::time::Duration;

/// The folder of the timed program, relative to the root, and the build folder.
const TIMED: &str = "bench/prep-frame-attente/timed";
const TIMED_TO_ROOT: &str = "../../..";
const BUILD_FOLDER: &str = "target/bench/prep-frame-attente-timed";
/// The CPU level of the repository (`.cargo/config.toml`), which the demand asks for. The rule
/// of the measuring machine (`docs/regles/08-machine-de-reference.md`) names `apple-m2` for the
/// benches: a question to the demand's author, written in the README (« Protocole », Build).
const CPU: &str = "apple-m1";

/// The release profile of `timed/Cargo.toml`, given again by `--config` (see the same list in
/// `bench/prep-maths`: a Cargo configuration file would change it otherwise).
const PINNED_PROFILE: [&str; 7] = [
    "profile.release.opt-level=3",
    "profile.release.lto=\"fat\"",
    "profile.release.codegen-units=1",
    "profile.release.panic=\"abort\"",
    "profile.release.debug-assertions=false",
    "profile.release.overflow-checks=false",
    "profile.release.incremental=false",
];

/// The program the bench runs and measures, as `ps` names it.
const MEASURED_PROGRAMS: &[&str] = &["prep-frame-attente-timed"];

// The three lists below come from `xtask/src/provenance.rs`, as in `bench/prep-maths`: a test
// (`the_variable_lists_follow_xtask`) reads that file and fails when they part.

/// Variables that change a build behind the `--config` and the profile the bench gives.
const BUILD_CHANGING_VARIABLES: [&str; 7] = [
    "RUSTFLAGS",
    "CARGO_ENCODED_RUSTFLAGS",
    "RUSTC",
    "RUSTC_WRAPPER",
    "RUSTC_WORKSPACE_WRAPPER",
    "RUSTC_BOOTSTRAP",
    "CARGO_INCREMENTAL",
];
const BUILD_CHANGING_PREFIXES: [&str; 4] = [
    "CARGO_BUILD_",
    "CARGO_PROFILE_",
    "CARGO_TARGET_",
    "CARGO_UNSTABLE_",
];
/// Variables recorded with the build, when set.
const RECORDED_VARIABLES: [&str; 6] = [
    "CARGO_HOME",
    "DEVELOPER_DIR",
    "MACOSX_DEPLOYMENT_TARGET",
    "SDKROOT",
    "RUSTUP_TOOLCHAIN",
    "CI",
];

/// The packages whose version and licence the result writes.
const RECORDED_PACKAGES: [&str; 8] = [
    "spin_sleep",
    "cpu-time",
    "libc",
    "serde_json",
    "serde_core",
    "gdt-cpus",
    "objc2",
    "objc2-foundation",
];

/// The result file of a measure, named from the settings once they are read
/// (`Settings::output`): `bench-runner` asks for it after them.
static OUTPUT: OnceLock<String> = OnceLock::new();

#[derive(Default)]
struct PrepFrame {
    settings: Option<Settings>,
    environment: Map<String, Value>,
    versions: Value,
    toolchain: Value,
    compiled: Value,
    /// What part A is read against when its waiting thread has a class (`read_baseline`).
    baseline: Value,
}

fn main() -> ExitCode {
    bench_runner::main(&mut PrepFrame::default())
}

/// The environment of the build: refused when it would change it, recorded otherwise.
fn build_environment() -> Result<Map<String, Value>, Stop> {
    let variables = std::env::vars_os().filter_map(|(name, value)| {
        Some((
            name.into_string().ok()?,
            value.to_string_lossy().into_owned(),
        ))
    });
    sort_environment(variables).map_err(|changing| {
        Stop::Usage(format!(
            "these variables would change the build behind the bench's level and profile; unset \
             them: {}",
            changing.join(", ")
        ))
    })
}

/// The variables to record, or the names of those that would change a build, sorted.
fn sort_environment(
    variables: impl IntoIterator<Item = (String, String)>,
) -> Result<Map<String, Value>, Vec<String>> {
    let mut changing = Vec::new();
    let mut recorded = Map::new();
    for (name, value) in variables {
        if BUILD_CHANGING_VARIABLES.contains(&name.as_str())
            || BUILD_CHANGING_PREFIXES.iter().any(|p| name.starts_with(p))
        {
            changing.push(name);
        } else if RECORDED_VARIABLES.contains(&name.as_str()) {
            recorded.insert(name, json!(value));
        }
    }
    if changing.is_empty() {
        Ok(recorded)
    } else {
        changing.sort();
        Err(changing)
    }
}

/// The arguments of the build, run in the folder of the timed program.
fn build_args() -> Vec<String> {
    let mut args = vec![
        "build".to_owned(),
        "--release".to_owned(),
        "--locked".to_owned(),
        "--target-dir".to_owned(),
        format!("{TIMED_TO_ROOT}/{BUILD_FOLDER}"),
        "--config".to_owned(),
        format!("target.aarch64-apple-darwin.rustflags=[\"-C\",\"target-cpu={CPU}\"]"),
    ];
    for setting in PINNED_PROFILE {
        args.extend(["--config".to_owned(), setting.to_owned()]);
    }
    args
}

/// The build, as a line that runs again from the root of the repository.
fn replay_build() -> String {
    let mut words = vec!["cargo".to_owned()];
    words.extend(build_args());
    format!("(cd {TIMED} && {})", command_line(&words))
}

fn program(root: &Path) -> PathBuf {
    root.join(BUILD_FOLDER)
        .join("release/prep-frame-attente-timed")
}

/// Whether the build is the one asked for: the level of the repository (no extension of the
/// M2), no debug assertions, and the factor of the noise rule the command publishes.
fn built_as_asked(compiled: &Value) -> bool {
    let features = &compiled["target_features"];
    features["bf16"] == json!(false)
        && features["i8mm"] == json!(false)
        && features["neon"] == json!(true)
        && compiled["debug_assertions"] == json!(false)
        && compiled["noise_iqrs"] == json!(rules::NOISE_IQRS)
}

impl PrepFrame {
    fn read_settings(&self) -> Result<&Settings, Stop> {
        self.settings
            .as_ref()
            .ok_or_else(|| Stop::Failed("the settings were not read".into()))
    }

    /// Runs one launch of the timed program; its summary.
    fn run_part(
        &self,
        context: &Context,
        part: &str,
        name: &str,
        params: &Value,
    ) -> Result<Value, Stop> {
        let output = context.raw.join(format!("{name}.json"));
        let raw = context.raw.join(format!("{name}-samples.json"));
        let status = Command::new(program(&context.root))
            .args(["--part", part, "--params", &params.to_string(), "--output"])
            .arg(&output)
            .arg("--raw")
            .arg(&raw)
            .status()
            .map_err(|e| Stop::Failed(format!("prep-frame-attente-timed: {e}")))?;
        if !status.success() {
            return Err(Stop::Failed(format!("the part {name} failed ({status})")));
        }
        let text = std::fs::read_to_string(&output)
            .map_err(|e| Stop::Failed(format!("{}: {e}", output.display())))?;
        let read: Value = serde_json::from_str(&text).map_err(|e| Stop::Failed(e.to_string()))?;
        Ok(json!({
            "launch": name,
            "result": read["result"],
            "conditions_after": context.machine.conditions(),
        }))
    }
}

/// The published result part A is read against, at `path` from the root: its commit, whether
/// the machine was at rest, the class of its waiting thread (none posed when it does not say),
/// and its launches of part A. Refused when it cannot be read, has no part A, or ran in the
/// class asked now: the reading would compare nothing.
fn read_baseline(root: &Path, path: &str, class: &str) -> Result<Value, Stop> {
    let file = root.join(path);
    let text = std::fs::read_to_string(&file).map_err(|e| {
        Stop::Usage(format!(
            "T3DD_PREP_FRAME_A_BASELINE: {}: {e}",
            file.display()
        ))
    })?;
    let read: Value = serde_json::from_str(&text)
        .map_err(|e| Stop::Usage(format!("T3DD_PREP_FRAME_A_BASELINE: {path}: {e}")))?;
    baseline_of(path, &read, class)
}

/// [`read_baseline`], on a result already parsed.
fn baseline_of(path: &str, read: &Value, class: &str) -> Result<Value, Stop> {
    let launches = read["result"]["a"].as_array().filter(|a| !a.is_empty());
    let Some(launches) = launches else {
        return Err(Stop::Usage(format!(
            "T3DD_PREP_FRAME_A_BASELINE: {path} has no part A"
        )));
    };
    let theirs = read["bench_settings"]["a"]["conductor_class"]
        .as_str()
        .unwrap_or(settings::DEFAULT_CONDUCTOR_CLASS);
    if theirs == class {
        return Err(Stop::Usage(format!(
            "T3DD_PREP_FRAME_A_BASELINE: {path} ran its waiting thread in the class {class} too"
        )));
    }
    Ok(json!({
        "path": path,
        "commit": read["commit"],
        "date_utc": read["date_utc"],
        "machine_at_rest": read["machine_at_rest"],
        "conductor_class": theirs,
        "a": launches,
    }))
}

/// One line from the sleeper, which must be `word` (or anything when `word` is empty).
fn hear(from: &mut BufReader<ChildStdout>, word: &str) -> Result<String, Stop> {
    let mut line = String::new();
    from.read_line(&mut line)
        .map_err(|e| Stop::Failed(format!("the sleeper: {e}")))?;
    let line = line.trim().to_owned();
    if !word.is_empty() && line != word {
        return Err(Stop::Failed(format!(
            "the sleeper said '{line}', not '{word}'"
        )));
    }
    Ok(line)
}

fn tell(to: &mut ChildStdin, word: &str) -> Result<(), Stop> {
    writeln!(to, "{word}")
        .and_then(|()| to.flush())
        .map_err(|e| Stop::Failed(format!("the sleeper: {e}")))
}

/// Part C for one period: the sleeper started, counted from `start` to `stop`, watched by
/// `top` in between.
fn sleeper(context: &Context, s: &Settings, period_ns: u64) -> Result<Value, Stop> {
    let mut child = Command::new(program(&context.root))
        .args([
            "--part",
            "sleeper",
            "--params",
            &json!({ "period_ns": period_ns }).to_string(),
        ])
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .spawn()
        .map_err(|e| Stop::Failed(format!("the sleeper: {e}")))?;
    let watched = watch(context, s, period_ns, &mut child);
    // Ended in every case: a sleeper with no deadline never ends by itself.
    let _ = child.kill();
    let _ = child.wait();
    // Read once the sleeper is gone, so that the conditions do not see it as a measured program
    // still running.
    let mut watched = watched?;
    watched["conditions_after"] = context.machine.conditions();
    Ok(watched)
}

fn watch(
    context: &Context,
    s: &Settings,
    period_ns: u64,
    child: &mut Child,
) -> Result<Value, Stop> {
    let (Some(mut input), Some(output)) = (child.stdin.take(), child.stdout.take()) else {
        return Err(Stop::Failed("the sleeper has no pipes".into()));
    };
    let mut output = BufReader::new(output);
    hear(&mut output, "ready")?;
    std::thread::sleep(Duration::from_secs(s.c_settle_s));
    tell(&mut input, "start")?;
    hear(&mut output, "started")?;
    let samples = s.c_seconds / s.c_top_interval_s + 1;
    let top = output_of(
        "top",
        Command::new("top").args([
            "-l",
            &samples.to_string(),
            "-s",
            &s.c_top_interval_s.to_string(),
            "-c",
            "e",
            "-pid",
            &child.id().to_string(),
            "-stats",
            TOP_STATS,
        ]),
    )
    .map_err(Stop::Failed)?;
    tell(&mut input, "stop")?;
    let said: Value =
        serde_json::from_str(&hear(&mut output, "")?).map_err(|e| Stop::Failed(e.to_string()))?;
    let name = if period_ns == 0 {
        "c-none".to_owned()
    } else {
        format!("c-{period_ns}")
    };
    let top_file = context.raw.join(format!("{name}-top.txt"));
    std::fs::write(&top_file, &top)
        .map_err(|e| Stop::Failed(format!("{}: {e}", top_file.display())))?;
    let seen = read_top(&top, child.id(), s.c_top_interval_s);
    Ok(json!({
        "launch": name,
        "period_ns": period_ns,
        "sleeper": said,
        "top": seen,
    }))
}

/// The order `0..count`, shuffled from `seed`: SplitMix64 and Fisher-Yates, as `Rng::order` of
/// the timed program (`timed/src/stats.rs`, another crate).
fn shuffled(count: usize, seed: u64) -> Vec<usize> {
    let mut state = seed;
    let mut next = || {
        state = state.wrapping_add(0x9E37_79B9_7F4A_7C15);
        let mut z = state;
        z = (z ^ (z >> 30)).wrapping_mul(0xBF58_476D_1CE4_E5B9);
        z = (z ^ (z >> 27)).wrapping_mul(0x94D0_49BB_1331_11EB);
        z ^ (z >> 31)
    };
    let mut order: Vec<usize> = (0..count).collect();
    for i in (1..count).rev() {
        // `i + 1` fits in a u64, and the remainder is at most `i`: no loss either way.
        let j = (next() % (i as u64 + 1)) as usize;
        order.swap(i, j);
    }
    order
}

/// The columns asked of `top`; `read_top` reads them by these names.
const TOP_STATS: &str = "pid,cpu,csw,idlew,instrs,cycles";

const SECONDS_PER_DAY: u64 = 86_400;

/// `HH:MM:SS` in seconds of the day.
fn seconds_of_day(time: &str) -> Option<u64> {
    let parts: Vec<u64> = time
        .split(':')
        .map(|p| p.parse().ok())
        .collect::<Option<_>>()?;
    match parts[..] {
        [h, m, s] if h < 24 && m < 60 && s < 61 => Some(h * 3600 + m * 60 + s),
        _ => None,
    }
}

/// A count as `top` prints it: a number, perhaps with a unit (K, M, G: thousands, millions,
/// billions) and a `+` or `-` that marks a change since the last sample.
fn top_count(word: &str) -> Option<f64> {
    let word = word.trim_end_matches(['+', '-']);
    let (digits, scale) = match word.chars().last()? {
        'K' => (&word[..word.len() - 1], 1e3),
        'M' => (&word[..word.len() - 1], 1e6),
        'G' => (&word[..word.len() - 1], 1e9),
        _ => (word, 1.0),
    };
    digits.parse::<f64>().ok().map(|v| v * scale)
}

/// What `top` saw of the process `pid`: its samples, and per second, from the first sample to
/// the last, the context switches and the idle wakeups (counts since the process began, in
/// the absolute mode `-c e`).
fn read_top(text: &str, pid: u32, interval_s: u64) -> Value {
    let names: Vec<&str> = TOP_STATS.split(',').collect();
    let pid = pid.to_string();
    // Each sample: the clock line top printed before it (`2026/11/17 15:15:27`), in seconds of
    // the day, and the row of the process.
    let mut clock: Option<u64> = None;
    let mut times: Vec<Option<u64>> = Vec::new();
    let mut rows: Vec<Vec<Option<f64>>> = Vec::new();
    for line in text.lines() {
        let words: Vec<&str> = line.split_whitespace().collect();
        if let [date, time] = words[..]
            && date.len() == 10
            && date.chars().filter(|c| *c == '/').count() == 2
        {
            clock = seconds_of_day(time).or(clock);
        } else if words.first() == Some(&pid.as_str()) {
            times.push(clock);
            rows.push(words.iter().map(|w| top_count(w)).collect());
        }
    }
    let column = |name: &str| -> Vec<Option<f64>> {
        let k = names.iter().position(|n| *n == name).unwrap_or(usize::MAX);
        rows.iter().map(|r| r.get(k).copied().flatten()).collect()
    };
    // From the clock lines when both ends have one (to the second), from the interval asked
    // for otherwise (top's first interval runs longer than the others).
    let (span, span_from) = match (
        times.first().copied().flatten(),
        times.last().copied().flatten(),
    ) {
        (Some(first), Some(last)) if rows.len() > 1 => (
            (last + SECONDS_PER_DAY - first) % SECONDS_PER_DAY,
            "clock lines",
        ),
        _ => (rows.len().saturating_sub(1) as u64 * interval_s, "interval"),
    };
    let span = span as f64;
    let (csw, idlew) = (column("csw"), column("idlew"));
    let per_second = |values: &[Option<f64>]| -> Value {
        match (
            values.first().copied().flatten(),
            values.last().copied().flatten(),
        ) {
            (Some(first), Some(last)) if span > 0.0 => json!((last - first) / span),
            _ => Value::Null,
        }
    };
    json!({
        "samples": rows.len(),
        "span_seconds": span,
        "span_from": span_from,
        "context_switches_per_second": per_second(&csw),
        "idle_wakeups_per_second": per_second(&idlew),
        "cpu_percent": column("cpu"),
        "csw": csw,
        "idlew": idlew,
        "instrs": column("instrs"),
        "cycles": column("cycles"),
    })
}

impl Bench for PrepFrame {
    fn name(&self) -> &'static str {
        "prep-frame-attente"
    }

    fn default_output(&self) -> &'static str {
        OUTPUT
            .get()
            .map_or(settings::PUBLISHED_OUTPUT, String::as_str)
    }

    fn launch(&self) -> &'static str {
        "cargo run --manifest-path bench/prep-frame-attente/Cargo.toml --target-dir target/bench/prep-frame-attente --"
    }

    fn manifest_dir(&self) -> &'static str {
        env!("CARGO_MANIFEST_DIR")
    }

    fn programs(&self) -> &'static [&'static str] {
        MEASURED_PROGRAMS
    }

    fn settings(&mut self, root: &Path, trial: bool) -> Result<Value, Stop> {
        let s = settings::read(trial)?;
        self.environment = build_environment()?;
        if s.reads_a_baseline() {
            self.baseline = read_baseline(root, &s.baseline, &s.conductor_class)?;
        }
        OUTPUT.get_or_init(|| s.output());
        let mut written = s.written();
        written["build_environment"] = json!(self.environment);
        self.settings = Some(s);
        Ok(written)
    }

    fn build(&mut self, context: &Context) -> Result<(), Stop> {
        let timed = context.root.join(TIMED);
        let metadata = text_in(
            &timed,
            "cargo",
            &["metadata", "--format-version", "1", "--locked"],
        )
        .map_err(Stop::Failed)?;
        let metadata: Value =
            serde_json::from_str(&metadata).map_err(|e| Stop::Failed(e.to_string()))?;
        let mut versions: Vec<Value> = metadata["packages"]
            .as_array()
            .into_iter()
            .flatten()
            .filter(|p| {
                p["name"]
                    .as_str()
                    .is_some_and(|n| RECORDED_PACKAGES.contains(&n))
            })
            .map(|p| json!({ "name": p["name"], "version": p["version"], "license": p["license"] }))
            .collect();
        versions.sort_by_key(|v| v.to_string());
        self.versions = json!(versions);
        self.toolchain = json!({
            "rustc": text_in(&timed, "rustc", &["-vV"]).map_err(Stop::Failed)?,
            "cargo": text_in(&timed, "cargo", &["-V"]).map_err(Stop::Failed)?,
        });
        eprintln!("prep-frame-attente: building the timed program");
        let output = Command::new("cargo")
            .args(build_args())
            .current_dir(&timed)
            .output()
            .map_err(|e| Stop::Failed(format!("cargo: {e}")))?;
        let log = context.raw.join("build.log");
        let mut text = output.stdout;
        text.extend(output.stderr);
        std::fs::write(&log, &text).map_err(|e| Stop::Failed(format!("{}: {e}", log.display())))?;
        if !output.status.success() {
            return Err(Stop::Failed(format!(
                "the build failed; its log: {}",
                log.display()
            )));
        }
        let described = output_of(
            "prep-frame-attente-timed",
            Command::new(program(&context.root)).arg("--describe"),
        )
        .map_err(Stop::Failed)?;
        let compiled: Value =
            serde_json::from_str(&described).map_err(|e| Stop::Failed(e.to_string()))?;
        if !built_as_asked(&compiled) {
            return Err(Stop::Failed(format!(
                "the build is not the one asked for (level {CPU}, no debug assertions, noise \
                 rule at {} interquartile ranges): it was compiled for {compiled}",
                rules::NOISE_IQRS
            )));
        }
        self.compiled = compiled;
        Ok(())
    }

    fn run(&mut self, context: &Context) -> Result<Value, Stop> {
        let s = self.read_settings()?;
        let (mut a, mut b, mut c, mut d) = (Vec::new(), Value::Null, Vec::new(), Value::Null);
        for part in &s.parts {
            match part.as_str() {
                "A" => {
                    for (load, threads) in &s.loads {
                        let mut params = s.a.clone();
                        params["load"] = json!(load);
                        params["load_threads"] = json!(threads);
                        a.push(self.run_part(context, "waits", &format!("a-{load}"), &params)?);
                    }
                }
                "B" => b = self.run_part(context, "wakes", "b", &s.b)?,
                // The periods in an order drawn from the seed: the one with no deadline, which
                // every other is read against, is not always first.
                "C" => {
                    for k in shuffled(s.c_periods_ns.len(), s.seed) {
                        let period = s.c_periods_ns[k];
                        eprintln!("C: period {period} ns (0: no deadline)");
                        c.push(sleeper(context, s, period)?);
                    }
                }
                _ => d = self.run_part(context, "memory", "d", &s.d)?,
            }
        }
        let questions = rules::read(s, &a, &b, &c, &d);
        let conductor_class = rules::conductor_class(s, &a, &self.baseline);
        Ok(json!({
            "toolchain": self.toolchain,
            "resolved_versions": self.versions,
            "build": replay_build(),
            "compiled": self.compiled,
            "noise_rule": rules::noise_rule(),
            "questions": questions,
            "conductor_class": conductor_class,
            "a": a,
            "b": b,
            "c": c,
            "d": d,
        }))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// What `xtask/src/provenance.rs` records and this bench neither refuses nor records: the C
    /// tools of a build script and their flags, the jobs shared with another build tool, and
    /// Cargo's own log (the same reasons as in `bench/prep-maths`).
    const LEFT_OUT_OF_XTASK: [&str; 8] = [
        "AR",
        "CC",
        "CFLAGS",
        "CXX",
        "CXXFLAGS",
        "MAKEFLAGS",
        "CARGO_MAKEFLAGS",
        "CARGO_LOG",
    ];

    #[test]
    fn the_variable_lists_follow_xtask() {
        let path = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../xtask/src/provenance.rs");
        let source = std::fs::read_to_string(&path);
        assert!(source.is_ok(), "{}", path.display());
        let source = source.unwrap_or_default();
        let prefixes = bench_runner::listed_in_source(&source, "RECORDED_VARIABLE_PREFIXES");
        assert_eq!(
            prefixes,
            Some(BUILD_CHANGING_PREFIXES.map(str::to_owned).to_vec())
        );
        let theirs = bench_runner::listed_in_source(&source, "RECORDED_VARIABLES");
        assert!(theirs.as_ref().is_some_and(|l| l.len() > 10), "{theirs:?}");
        let theirs = theirs.unwrap_or_default();
        let ours: Vec<&str> = BUILD_CHANGING_VARIABLES
            .iter()
            .chain(&RECORDED_VARIABLES)
            .copied()
            .collect();
        for name in &ours {
            assert!(theirs.iter().any(|t| t == name), "{name} is not in xtask");
        }
        for name in &theirs {
            assert!(
                ours.contains(&name.as_str()) || LEFT_OUT_OF_XTASK.contains(&name.as_str()),
                "{name}: refuse it, record it, or leave it out with a reason"
            );
        }
    }

    #[test]
    fn the_pinned_profile_is_the_one_of_the_timed_program() {
        let manifest = include_str!("../timed/Cargo.toml");
        let release = manifest
            .split("[profile.release]")
            .nth(1)
            .and_then(|rest| rest.split("\n[").next())
            .unwrap_or("");
        let written: Vec<(&str, &str)> = release
            .lines()
            .map(|l| l.split('#').next().unwrap_or("").trim())
            .filter(|l| !l.is_empty())
            .filter_map(|l| l.split_once(" = "))
            .collect();
        assert!(written.len() >= 4, "{written:?}");
        for (key, value) in written {
            // `strip` removes the symbols once the program is built: no instruction changes.
            if key == "strip" {
                continue;
            }
            let pinned = PINNED_PROFILE
                .iter()
                .find_map(|s| s.strip_prefix(&format!("profile.release.{key}=")));
            assert_eq!(pinned, Some(value), "{key}");
        }
    }

    #[test]
    fn the_level_is_the_repository_s() {
        let config = include_str!("../../../.cargo/config.toml");
        assert!(config.contains(&format!("\"target-cpu={CPU}\"")));
        let line = replay_build();
        assert!(line.starts_with("(cd bench/prep-frame-attente/timed && cargo build"));
        assert!(line.contains(&format!("target-cpu={CPU}")));
        assert_eq!(
            TIMED_TO_ROOT.split('/').count(),
            Path::new(TIMED).components().count()
        );
    }

    #[test]
    fn a_build_is_checked_against_what_was_asked() {
        let compiled = |m2: bool, debug: bool, noise_iqrs: f64| {
            json!({
                "target_features": { "neon": true, "bf16": m2, "i8mm": m2 },
                "debug_assertions": debug,
                "noise_iqrs": noise_iqrs,
            })
        };
        let rule = rules::NOISE_IQRS;
        assert!(built_as_asked(&compiled(false, false, rule)));
        assert!(!built_as_asked(&compiled(true, false, rule)));
        assert!(!built_as_asked(&compiled(false, true, rule)));
        assert!(!built_as_asked(&compiled(false, false, rule + 1.0)));
        assert!(!built_as_asked(&json!({})));
    }

    #[test]
    fn the_environment_is_refused_or_recorded() {
        let vars = |list: &[(&str, &str)]| -> Vec<(String, String)> {
            list.iter()
                .map(|(n, v)| ((*n).to_owned(), (*v).to_owned()))
                .collect()
        };
        assert_eq!(
            sort_environment(vars(&[("SDKROOT", "/sdk"), ("PATH", "/bin")])).map(|m| m.len()),
            Ok(1)
        );
        assert_eq!(
            sort_environment(vars(&[
                ("RUSTFLAGS", ""),
                ("CARGO_PROFILE_RELEASE_LTO", "off")
            ])),
            Err(vec![
                "CARGO_PROFILE_RELEASE_LTO".to_owned(),
                "RUSTFLAGS".to_owned()
            ])
        );
    }

    #[test]
    fn a_shuffled_order_holds_every_index_once_and_follows_its_seed() {
        let mut order = shuffled(6, 20_261_117);
        assert_eq!(order, shuffled(6, 20_261_117));
        order.sort_unstable();
        assert_eq!(order, (0..6).collect::<Vec<_>>());
        assert!(shuffled(0, 1).is_empty());
    }

    #[test]
    fn top_counts_are_read_with_their_marks_and_units() {
        assert_eq!(top_count("537"), Some(537.0));
        assert_eq!(top_count("716+"), Some(716.0));
        assert_eq!(top_count("12K"), Some(12_000.0));
        assert_eq!(top_count("3M-"), Some(3_000_000.0));
        assert_eq!(top_count("0.0"), Some(0.0));
        assert_eq!(top_count("abc"), None);
    }

    #[test]
    fn top_is_read_for_its_process_only() {
        let text = "Processes: 1\n2026/11/17 23:59:57\nPID %CPU CSW IDLEW INSTRS CYCLES\n\
                    42 0.0 100 5 10 20\n2026/11/17 23:59:59\nPID %CPU CSW IDLEW INSTRS CYCLES\n\
                    42 0.1 220+ 9+ 11 21\n420 9.9 9999 9999 1 1\n2026/11/18 00:00:01\n\
                    PID %CPU CSW IDLEW INSTRS CYCLES\n42 0.0 340+ 13+ 12 22\n";
        let seen = read_top(text, 42, 1);
        assert_eq!(seen["samples"], json!(3));
        assert_eq!(seen["span_from"], json!("clock lines"));
        assert_eq!(seen["context_switches_per_second"], json!(60.0));
        assert_eq!(seen["idle_wakeups_per_second"], json!(2.0));
        let no_clock = "PID %CPU CSW\n42 0.0 100\n42 0.0 160+\n";
        assert_eq!(
            read_top(no_clock, 42, 2)["context_switches_per_second"],
            json!(30.0)
        );
        assert_eq!(seconds_of_day("01:02:03"), Some(3723));
        assert_eq!(seconds_of_day("25:00:00"), None);
    }

    #[test]
    fn a_baseline_needs_a_part_a_in_another_class() {
        let published = json!({ "commit": "abc", "machine_at_rest": true,
                                 "bench_settings": { "a": {} },
                                 "result": { "a": [{ "result": { "load": "A-repos" } }] } });
        let read = baseline_of("p.json", &published, "critical");
        assert!(
            matches!(&read, Ok(b) if b["conductor_class"] == "unset" && b["commit"] == "abc"),
            "{:?}",
            read.as_ref().err().map(|_| ())
        );
        // Run in the same class: nothing to compare.
        let mut same = published.clone();
        same["bench_settings"]["a"]["conductor_class"] = json!("critical");
        assert!(matches!(
            baseline_of("p.json", &same, "critical"),
            Err(Stop::Usage(_))
        ));
        // No part A.
        let none = json!({ "result": { "a": [] } });
        assert!(matches!(
            baseline_of("p.json", &none, "critical"),
            Err(Stop::Usage(_))
        ));
    }

    /// The published result has a part A run without a class: the default baseline reads.
    #[test]
    fn the_published_result_is_a_baseline() {
        let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("../..");
        let read = read_baseline(&root, settings::PUBLISHED_OUTPUT, "critical");
        assert!(
            matches!(&read, Ok(b) if b["a"].as_array().is_some_and(|a| a.len() == 3)),
            "{:?}",
            read.as_ref().err().map(|_| ())
        );
    }
}
