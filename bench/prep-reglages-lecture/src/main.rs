//! The command of the preparatory bench `prep-reglages-lecture`: what reading a setting costs in
//! a hot loop, through a field of the published copy, against a local value, an atomic load, a
//! read lock and `arc-swap` (README.md of the bench).
//!
//! From the root of the repository:
//!
//! ```text
//! cargo run --manifest-path bench/prep-reglages-lecture/Cargo.toml --target-dir target/bench/prep-reglages-lecture -- [--trial] [--output <file>]
//! ```
//!
//! The machine side (lock, refusals, pause, wait, conditions, result file) is `bench-runner`'s.
//! This command does what is the bench's own: it reads and checks every setting before anything
//! is built (`settings.rs`, the table in README.md), the levels of the cores among them; it
//! refuses an environment that would change the build behind its level and profile; it builds
//! the timed program (`timed/`) once, for the host and at the CPU level of the machine, both read
//! on it (`bench_runner::machine_cpu`), with the release profile restated by `--config`, and
//! checks what it was compiled for; it runs it once per count of readers, reading the conditions
//! of the machine after each launch; then it reads the figures against the demand's rule
//! (`rules.rs`).

mod rules;
mod settings;

use bench_runner::{
    Bench, Context, CpuLevel, Stop, VariantOutput, command_line, machine_cpu, output_of, text_in,
};
use serde_json::{Map, Value, json};
use settings::{Settings, Topology};
use std::collections::VecDeque;
use std::io::{BufRead, BufReader, Read};
use std::path::{Path, PathBuf};
use std::process::{Command, ExitCode, Stdio};

/// The folder of the timed program, relative to the root, and the build folder.
const TIMED: &str = "bench/prep-reglages-lecture/timed";
const TIMED_TO_ROOT: &str = "../../..";
const BUILD_FOLDER: &str = "target/bench/prep-reglages-lecture-timed";
/// Where the CPU level of the build is read, written in the result with it.
const CPU_READ_IN: &str = "the folder of the timed program (its toolchain)";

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

/// The program the bench runs and measures, as Cargo builds it and `ps` names it.
const TIMED_PROGRAM: &str = "prep-reglages-lecture-timed";
const MEASURED_PROGRAMS: &[&str] = &[TIMED_PROGRAM];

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
const RECORDED_PACKAGES: [&str; 4] = [
    "arc-swap",
    "allocation-counter",
    "rustversion",
    "serde_json",
];

/// The architectures the engine targets (DEC-148): those the machine is not are designed and
/// not measured here.
const TARGETED_ARCHITECTURES: [&str; 2] = ["aarch64", "x86_64"];

/// The result file: `bench/resultats/P1/prep-reglages-lecture.json` with the defaults; otherwise
/// named after the variant (`Settings::variant_parts`).
static OUTPUT: VariantOutput = VariantOutput::new("bench/resultats/P1/prep-reglages-lecture.json");

#[derive(Default)]
struct PrepReading {
    settings: Option<Settings>,
    environment: Map<String, Value>,
    versions: Value,
    toolchain: Value,
    /// The CPU level of the machine, read in `build`.
    cpu: Option<CpuLevel>,
    compiled: Value,
}

fn main() -> ExitCode {
    bench_runner::main(&mut PrepReading::default())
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

/// The arguments of the build for the host and at the level of `cpu`, run in the folder of the
/// timed program.
fn build_args(cpu: &CpuLevel) -> Vec<String> {
    let mut args = vec![
        "build".to_owned(),
        "--release".to_owned(),
        "--locked".to_owned(),
        "--target-dir".to_owned(),
        format!("{TIMED_TO_ROOT}/{BUILD_FOLDER}"),
        "--config".to_owned(),
        cpu.rustflags_config(),
    ];
    for setting in PINNED_PROFILE {
        args.extend(["--config".to_owned(), setting.to_owned()]);
    }
    args
}

/// The build for the host and at the level of `cpu`, as a line that runs again from the root
/// of the repository.
fn replay_build(cpu: &CpuLevel) -> String {
    let mut words = vec!["cargo".to_owned()];
    words.extend(build_args(cpu));
    format!("(cd {TIMED} && {})", command_line(&words))
}

fn program(root: &Path) -> PathBuf {
    root.join(BUILD_FOLDER).join("release").join(TIMED_PROGRAM)
}

/// Whether the build is the one asked for, or why not: the check every bench shares
/// (`CpuLevel::check_described`), then its own: no debug assertions.
fn built_as_asked(compiled: &Value, cpu: &CpuLevel) -> Result<(), String> {
    cpu.check_described(compiled)?;
    if compiled["debug_assertions"].as_bool() != Some(false) {
        return Err("built with debug assertions".to_owned());
    }
    Ok(())
}

/// What `result.cpu_level` writes: the level read and its gap ([`CpuLevel::written`]), and the
/// features the timed program reports that native sets otherwise than the compiler's default,
/// through which alone the check tells the level from the default.
fn cpu_level_written(compiled: &Value, cpu: &CpuLevel) -> Value {
    let reported = compiled["target_features"].as_object();
    let names = reported
        .into_iter()
        .flat_map(|f| f.keys().map(String::as_str));
    let differing = cpu.differing_from_default(names);
    let mut written = cpu.written(CPU_READ_IN);
    written["level_checked_against_default"] = json!(!differing.is_empty());
    written["features_differing_from_default"] = json!(differing);
    written
}

/// `count` logical processors in words, one said in the singular.
fn logical_processors(count: u64) -> String {
    if count == 1 {
        "1 logical processor".to_owned()
    } else {
        format!("{count} logical processors")
    }
}

/// What this run did not measure (DEC-142, DEC-148): written in the bench, and said here as not
/// measured, never as measured. The architectures the engine targets that the machine is not
/// (the bench runs unchanged on a Mac of that architecture; on another system, the machine side
/// of `bench/shared` reads tools of macOS, a limit named in the text); more readers than the
/// most this run launched, in the words of how the cores were read (a fastest level read, or
/// every logical processor when the levels were not), with what this machine could still launch.
fn designed_not_measured(arch: &str, most_readers: u64, topology: &Topology) -> Value {
    let mut entries: Vec<Value> = TARGETED_ARCHITECTURES
        .iter()
        .filter(|a| **a != arch)
        .map(|a| {
            json!({
                "what": format!("the same series on {a}"),
                "measured": false,
                "why": format!(
                    "this machine is {arch}; the order of memory differs there (the published \
                     copy depends on no order, the atomic rivals do): the bench builds and runs \
                     unchanged on a {a} Mac; on another system, the machine side of bench/shared \
                     reads tools of macOS (sysctl, pmset, notifyutil) that it would first have to \
                     read otherwise; no {a} machine has run it"
                ),
            })
        })
        .collect();
    let cores = if topology.levels_read {
        format!(
            "the fastest level read on this machine has {} (of {} in all)",
            logical_processors(topology.fastest),
            topology.logical
        )
    } else {
        let verb = if topology.logical == 1 {
            "counts"
        } else {
            "count"
        };
        format!(
            "the levels of the cores were not read on this machine: its {} {verb} as one level",
            logical_processors(topology.logical)
        )
    };
    let readers = if most_readers == 1 {
        "reader"
    } else {
        "readers"
    };
    let all = logical_processors(topology.logical);
    // What this machine could still launch, by setting the counts: up to all its logical
    // processors, those past its fastest level on its other cores.
    let room = if most_readers < topology.logical {
        let past_the_level = if topology.levels_read && topology.fastest < topology.logical {
            " (the readers past its fastest level then run on its other cores)"
        } else {
            ""
        };
        format!(
            "; this machine can launch more, up to its {all}, by setting \
             T3DD_PREP_REGLAGES_LECTURE_READERS{past_the_level}"
        )
    } else {
        String::new()
    };
    entries.push(json!({
        "what": format!("more than {most_readers} {readers}"),
        "measured": false,
        "why": format!(
            "this run launched {most_readers} {readers} at most; {cores}; by default the counts \
             follow that level (T3DD_PREP_REGLAGES_LECTURE_READERS=auto){room}; past its {all}, \
             a machine with more measures them"
        ),
    }));
    json!(entries)
}

/// Whether the cache line of the machine, read at the start (`bench_settings.topology`), fits
/// in the alignment the timed program gives each source (`--describe`, `own_line_bytes`); or why
/// not: a line wider, a line not read, or no alignment reported. The way of `prep-memoire`
/// (`lines_hold`): a source sharing a line with another, or with the lock of R1, would time the
/// traffic of that line instead of the read.
fn lines_hold(machine_line: &Result<u64, String>, compiled: &Value) -> Result<(), String> {
    let line = line_read(machine_line)?;
    match compiled["own_line_bytes"].as_u64() {
        Some(own) if line <= own => Ok(()),
        Some(own) => Err(format!(
            "the cache line of this machine is {line} bytes, wider than the {own} the timed \
             program aligns each source to: two sources would share a line"
        )),
        None => Err(format!(
            "the timed program reports no alignment of its sources ({})",
            compiled["own_line_bytes"]
        )),
    }
}

/// The cache line of the machine, or why it could not be read, in the words of the refusal:
/// the check the settings make before the lock and the build, and the first of [`lines_hold`].
fn line_read(machine_line: &Result<u64, String>) -> Result<u64, String> {
    machine_line
        .as_ref()
        .copied()
        .map_err(|why| format!("the cache line of this machine could not be read: {why}"))
}

/// The last lines of the error output of a launch kept for the message of a failure: enough for
/// the error itself and the series it stopped in (the program writes one line per series and
/// one per error), short enough for a message. Part of the message, not of the measure.
const KEPT_ERROR_LINES: usize = 20;

/// Copies the error output of a launch to the terminal, line by line as it comes, until the
/// program closes it; keeps its last [`KEPT_ERROR_LINES`] lines.
fn relay_error_output(from: impl Read) -> Vec<String> {
    let mut kept = VecDeque::with_capacity(KEPT_ERROR_LINES);
    for line in BufReader::new(from).lines().map_while(Result::ok) {
        eprintln!("{line}");
        if kept.len() == KEPT_ERROR_LINES {
            kept.pop_front();
        }
        kept.push_back(line);
    }
    kept.into()
}

impl PrepReading {
    fn read_settings(&self) -> Result<&Settings, Stop> {
        self.settings
            .as_ref()
            .ok_or_else(|| Stop::Failed("the settings were not read".into()))
    }

    /// Runs one launch of the timed program, for `readers` readers; its summary. What the program
    /// says on its error output goes on to the terminal as it comes, and the end of it, kept,
    /// into the message of a failed launch (the result set aside keeps it).
    fn run_readers(&self, context: &Context, s: &Settings, readers: u64) -> Result<Value, Stop> {
        let name = format!("readers-{readers}");
        let output = context.raw.join(format!("{name}.json"));
        let raw = context.raw.join(format!("{name}-passes.json"));
        eprintln!("prep-reglages-lecture: {readers} readers");
        let not_run = |e: std::io::Error| Stop::Failed(format!("{TIMED_PROGRAM}: {e}"));
        let mut child = Command::new(program(&context.root))
            .args(["--params", &s.params(readers).to_string(), "--output"])
            .arg(&output)
            .arg("--raw")
            .arg(&raw)
            .stderr(Stdio::piped())
            .spawn()
            .map_err(not_run)?;
        let tail = child
            .stderr
            .take()
            .map(relay_error_output)
            .unwrap_or_default();
        let status = child.wait().map_err(not_run)?;
        if !status.success() {
            return Err(Stop::Failed(format!(
                "the launch {name} failed ({status}); the end of its error output:\n{}",
                tail.join("\n")
            )));
        }
        let text = std::fs::read_to_string(&output)
            .map_err(|e| Stop::Failed(format!("{}: {e}", output.display())))?;
        let mut read: Value = serde_json::from_str(&text)
            .map_err(|e| Stop::Failed(format!("{}: {e}", output.display())))?;
        Ok(json!({
            "launch": name,
            "readers": readers,
            "result": read["result"].take(),
            "conditions_after": context.machine.conditions(),
        }))
    }
}

impl Bench for PrepReading {
    fn name(&self) -> &'static str {
        "prep-reglages-lecture"
    }

    fn default_output(&self) -> &'static str {
        OUTPUT.get()
    }

    fn launch(&self) -> &'static str {
        "cargo run --manifest-path bench/prep-reglages-lecture/Cargo.toml --target-dir target/bench/prep-reglages-lecture --"
    }

    fn manifest_dir(&self) -> &'static str {
        env!("CARGO_MANIFEST_DIR")
    }

    fn programs(&self) -> &'static [&'static str] {
        MEASURED_PROGRAMS
    }

    fn settings(&mut self, _root: &Path, trial: bool) -> Result<Value, Stop> {
        let s = settings::read(trial)?;
        // A cache line not read is refused here, before the lock and the build: nothing to wait
        // for. A line wider than the alignment needs the build's word (`--describe`), below.
        line_read(&s.topology.cache_line).map_err(Stop::Usage)?;
        self.environment = build_environment()?;
        OUTPUT.name(&s.variant_parts());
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
        let metadata: Value = serde_json::from_str(&metadata)
            .map_err(|e| Stop::Failed(format!("cargo metadata: {e}")))?;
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
        let cpu = machine_cpu(&timed).map_err(Stop::Failed)?;
        self.toolchain = json!({
            "rustc": cpu.version,
            "cargo": text_in(&timed, "cargo", &["-V"]).map_err(Stop::Failed)?,
        });
        eprintln!(
            "prep-reglages-lecture: building the timed program for {} at the CPU level of the \
             machine, {}",
            cpu.host, cpu.level
        );
        let output = Command::new("cargo")
            .args(build_args(&cpu))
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
            TIMED_PROGRAM,
            Command::new(program(&context.root)).arg("--describe"),
        )
        .map_err(Stop::Failed)?;
        let compiled: Value = serde_json::from_str(&described)
            .map_err(|e| Stop::Failed(format!("--describe: {e}")))?;
        if let Err(why) = built_as_asked(&compiled, &cpu) {
            return Err(Stop::Failed(format!(
                "the build is not the one asked for (host {}, level {}): {why}; it was compiled \
                 for {compiled}",
                cpu.host, cpu.level
            )));
        }
        // A cache line wider than the alignment of the sources: refused here, before any measure,
        // as `prep-memoire` does (a line not read was refused with the settings).
        let machine_line = &self.read_settings()?.topology.cache_line;
        lines_hold(machine_line, &compiled).map_err(Stop::Usage)?;
        self.compiled = compiled;
        self.cpu = Some(cpu);
        Ok(())
    }

    fn run(&mut self, context: &Context) -> Result<Value, Stop> {
        let s = self.read_settings()?;
        let launches = s
            .readers
            .iter()
            .map(|&readers| self.run_readers(context, s, readers))
            .collect::<Result<Vec<_>, _>>()?;
        let cpu = self
            .cpu
            .as_ref()
            .ok_or_else(|| Stop::Failed("the CPU level was not read".into()))?;
        // The counts are sorted (`settings.rs`, `auto_readers` and `readers_in`): the last is the
        // most.
        let most_readers = *s
            .readers
            .last()
            .ok_or_else(|| Stop::Failed("no count of readers was launched".into()))?;
        Ok(json!({
            "toolchain": self.toolchain,
            "resolved_versions": self.versions,
            "cpu_level": cpu_level_written(&self.compiled, cpu),
            "build": replay_build(cpu),
            "compiled": self.compiled,
            "noise_rule": rules::noise_rule(),
            "readings": rules::read(&launches),
            "designed_not_measured": designed_not_measured(&cpu.arch, most_readers, &s.topology),
            "launches": launches,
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

    fn level(host: &str, name: &str, arch: &str, features: &[&str]) -> CpuLevel {
        CpuLevel {
            version: String::new(),
            host: host.to_owned(),
            level: name.to_owned(),
            arch: arch.to_owned(),
            features: features.iter().map(|f| (*f).to_owned()).collect(),
            level_features: features.iter().map(|f| (*f).to_owned()).collect(),
            default_features: vec!["neon".to_owned()],
        }
    }

    /// The level applies to the host read: on an x86-64 Linux host, the key is that host's.
    #[test]
    fn the_build_line_carries_the_level_for_the_host_read() {
        let m2 = level("aarch64-apple-darwin", "apple-m2", "aarch64", &["neon"]);
        let line = replay_build(&m2);
        assert!(line.starts_with("(cd bench/prep-reglages-lecture/timed && cargo build"));
        assert!(line.contains(
            "'target.\"aarch64-apple-darwin\".rustflags=[\"-C\",\"target-cpu=apple-m2\"]'"
        ));
        let linux = level("x86_64-unknown-linux-gnu", "znver4", "x86_64", &["avx2"]);
        assert!(!replay_build(&linux).contains("aarch64"));
        assert_eq!(
            TIMED_TO_ROOT.split('/').count(),
            Path::new(TIMED).components().count()
        );
    }

    fn described(arch: &str, on: &[&str], debug: bool) -> Value {
        let names = ["neon", "bf16", "i8mm", "rcpc", "lse", "sse2", "avx2"];
        let features: Map<String, Value> = names
            .iter()
            .map(|n| ((*n).to_owned(), json!(on.contains(n))))
            .collect();
        json!({ "target_arch": arch, "target_features": features, "debug_assertions": debug })
    }

    /// The build is checked by the common check, then by this bench's own: no debug assertions.
    #[test]
    fn a_build_is_checked_by_the_common_check_then_its_own() {
        let m2 = level(
            "aarch64-apple-darwin",
            "apple-m2",
            "aarch64",
            &["bf16", "i8mm", "lse", "neon", "rcpc"],
        );
        let m2_build = ["neon", "bf16", "i8mm", "rcpc", "lse"];
        assert!(built_as_asked(&described("aarch64", &m2_build, false), &m2).is_ok());
        let missing = described("aarch64", &["neon"], false);
        assert_eq!(built_as_asked(&missing, &m2), m2.check_described(&missing));
        assert!(built_as_asked(&missing, &m2).is_err());
        let debug = described("aarch64", &m2_build, true);
        assert_eq!(
            built_as_asked(&debug, &m2),
            Err("built with debug assertions".to_owned())
        );
        let written = cpu_level_written(&described("aarch64", &m2_build, false), &m2);
        assert_eq!(written["level_checked_against_default"], json!(true));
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

    /// A topology of `logical` logical processors, `fastest` of them in the fastest level, its
    /// levels read or not; a line of 128 bytes, a page of 16 Kio.
    fn topology(logical: u64, fastest: u64, levels_read: bool) -> Topology {
        Topology {
            logical,
            fastest,
            read_with: String::new(),
            levels_read,
            cache_line: Ok(128),
            cache_line_read_with: "",
            caches: Value::Null,
            page: Ok(16_384),
        }
    }

    /// What the run did not measure is listed, never as measured: the other architecture, on a
    /// Mac of it, the limit of the machine side named; more readers than the most launched (past
    /// them, not past the level read), in the words of how the cores were read, with what this
    /// machine could still launch; one reader and one logical processor said in the singular.
    #[test]
    fn what_this_machine_cannot_measure_is_said() {
        let read = topology(12, 8, true);
        let here = designed_not_measured("aarch64", 8, &read);
        let entries = here.as_array().cloned().unwrap_or_default();
        assert_eq!(entries.len(), 2);
        assert!(entries.iter().all(|e| e["measured"] == json!(false)));
        assert_eq!(entries[0]["what"], json!("the same series on x86_64"));
        assert!(
            entries[0]["why"]
                .as_str()
                .is_some_and(|w| w.contains("runs unchanged on a x86_64 Mac")
                    && w.contains("reads tools of macOS"))
        );
        assert_eq!(entries[1]["what"], json!("more than 8 readers"));
        // Eight of twelve launched: this machine can launch up to its twelve.
        assert!(entries[1]["why"].as_str().is_some_and(|w| w.contains(
            "this machine can launch more, up to its 12 logical processors, by setting \
             T3DD_PREP_REGLAGES_LECTURE_READERS (the readers past its fastest level then run on \
             its other cores); past its 12 logical processors, a machine with more measures them"
        )));
        // Sixteen readers launched: the entry starts past them, not past the level; no room left.
        let set = designed_not_measured("x86_64", 16, &read);
        assert_eq!(set[0]["what"], json!("the same series on aarch64"));
        assert_eq!(set[1]["what"], json!("more than 16 readers"));
        assert!(set[1]["why"].as_str().is_some_and(
            |w| w.contains("the fastest level read") && !w.contains("can launch more")
        ));
        // One reader launched: in the singular.
        let one = designed_not_measured("aarch64", 1, &read);
        assert_eq!(one[1]["what"], json!("more than 1 reader"));
        assert!(
            one[1]["why"]
                .as_str()
                .is_some_and(|w| w.starts_with("this run launched 1 reader at most;"))
        );
        // One logical processor: in the singular, read or not.
        assert_eq!(logical_processors(1), "1 logical processor");
        assert_eq!(logical_processors(12), "12 logical processors");
        let why = designed_not_measured("aarch64", 1, &topology(1, 1, false))[1]["why"].clone();
        assert!(
            why.as_str()
                .is_some_and(|w| w.contains("its 1 logical processor counts as one level")),
            "{why}"
        );
        // Levels not read: no word of a level read, nor of cores past it.
        let why = designed_not_measured("aarch64", 4, &topology(12, 12, false))[1]["why"].clone();
        assert!(
            why.as_str().is_some_and(|w| w.contains("were not read")
                && !w.contains("level read")
                && !w.contains("past its fastest level")),
            "{why}"
        );
    }

    /// The way of `prep-memoire`: a line no wider than the alignment holds; a wider one, or one
    /// not read, or no alignment reported, is refused, the cause in the words.
    #[test]
    fn a_cache_line_wider_than_the_alignment_or_unread_is_refused() {
        let aligned = json!({ "own_line_bytes": 128 });
        assert!(lines_hold(&Ok(128), &aligned).is_ok());
        assert!(lines_hold(&Ok(64), &aligned).is_ok());
        assert!(
            lines_hold(&Ok(256), &aligned)
                .err()
                .is_some_and(|why| why.contains("256 bytes, wider than the 128"))
        );
        let unread = Err("gdt-cpus read no cache line".to_owned());
        assert!(
            lines_hold(&unread, &aligned)
                .err()
                .is_some_and(|why| why.contains("gdt-cpus read no cache line"))
        );
        assert!(lines_hold(&Ok(128), &json!({})).is_err());
        // The check of the settings, before the lock and the build: the same words.
        assert_eq!(line_read(&Ok(128)), Ok(128));
        assert_eq!(
            line_read(&unread).err(),
            lines_hold(&unread, &aligned).err()
        );
    }
}
