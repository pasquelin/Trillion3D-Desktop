//! The command of the preparatory bench `prep-pistes`: what evaluating curves costs per image
//! when their time is in whole ticks of a rational rate, against float seconds, and whether the
//! keys come back bit for bit from the text of a document (README.md of the bench; demand:
//! `docs/plan/P1-bancs-preparatoires/scene.md`, « Banc neuf — `bench/prep-pistes/` »).
//!
//! From the root of the repository:
//!
//! ```text
//! cargo run --manifest-path bench/prep-pistes/Cargo.toml --target-dir target/bench/prep-pistes -- [--trial] [--output <file>]
//! ```
//!
//! The machine side (lock, refusals, pause, wait, conditions, result file) is `bench-runner`'s.
//! This command does what is the bench's own: it reads and checks every setting before anything
//! is built (`settings.rs`, the table in README.md); it refuses an environment that would change
//! the build behind its level and profile; it builds the timed program (`timed/`) for the host
//! and at the CPU level of the machine, both read on it (`bench_runner::machine_cpu`), with the
//! release profile restated by `--config`, and checks what it was compiled for; it runs the parts
//! in turn, reading the conditions of the machine after each; then it reads the figures against
//! the demand's rules (`rules.rs`).
//!
//! What this machine cannot measure is written and blocked, with its reason, in the result
//! (DEC-142, DEC-148): the part `wasm` builds the timed program for WebAssembly and runs it under
//! a runner, and is blocked when the target's standard library or the runner is missing; another
//! architecture is measured by the same command on a host of it.

mod machine;
mod rules;
mod settings;

use bench_runner::{
    Bench, Context, CpuLevel, Stop, VariantOutput, command_line, machine_cpu, output_of, text_in,
};
use serde_json::{Map, Value, json};
use settings::Settings;
use std::path::{Path, PathBuf};
use std::process::{Command, ExitCode};

/// The folder of the timed program, relative to the root, and its build folders.
const TIMED: &str = "bench/prep-pistes/timed";
const TIMED_TO_ROOT: &str = "../../..";
const BUILD_FOLDER: &str = "target/bench/prep-pistes-timed";
const WASM_BUILD_FOLDER: &str = "target/bench/prep-pistes-timed-wasm";
const PROGRAM: &str = "prep-pistes-timed";
/// Where the CPU level of the build is read, written in the result with it.
const CPU_READ_IN: &str = "the folder of the timed program (its toolchain)";
/// The architecture a WebAssembly build says it was compiled for.
const WASM_ARCH: &str = "wasm32";
/// What a missing program of the part `wasm` is: software, not hardware.
const MISSING_SOFTWARE: &str = "software missing, no hardware";
/// What the part `wasm` is where it is blocked.
const WASM_NEVER_RUN: &str = "the part was never compiled nor run here";
/// The installer of the default runner, `wasmtime` (its official script); the bench never runs it.
const WASMTIME_INSTALL: &str = "curl https://wasmtime.dev/install.sh -sSf | bash";

/// The part on the graphics card (DEC-142): designed, blocked, written in the result.
const GPU_BLOCKED_BY: &str = "no graphics layer in the engine before P2; the evaluation on the \
     GPU is P6b";
const GPU_WOULD_MEASURE: &str = "the same evaluation on the graphics card: the 10^5 curves of 10 \
     keys of a case in buffers of the GPU, one invocation of a compute shader per curve and per \
     image, the image's instant given once per dispatch; the time in whole ticks (64-bit integers \
     where the device has them, otherwise ticks rescaled on the CPU to 32 bits from the start of \
     the sequence) against f32 seconds (f64 only where the device has it); the time of a dispatch \
     by the GPU's timestamps, median and interquartile range over the samples, with the noise \
     rule of bench_runner; the values read back once, out of the time, against the CPU's; the \
     form of the time according to open question 5 of the sheet";
const GPU_PLATFORMS: &str = "Metal (macOS, iOS), Vulkan (Linux, Android, Windows), Direct3D 12 \
     (Windows, Xbox), the console's interface (PlayStation), WebGPU (export web, P8b): each \
     through the GPU layer of P2, never a library of this bench";

/// A program the part `wasm` lacks: why it is missing, and the command that would install it,
/// which the bench never runs.
struct Missing {
    why: String,
    install: String,
}

/// The description of a blocked part `wasm`, the same in `result.wasm` and in
/// `result.platforms.other_platforms.webassembly_p8b`: one line per program missing, and only
/// their installs.
fn wasm_blocked_written(missing: &[Missing], s: &Settings, cpu: &CpuLevel) -> Value {
    let blocked_by: Vec<String> = missing
        .iter()
        .map(|m| format!("{}: {MISSING_SOFTWARE}", m.why))
        .collect();
    json!({
        "status": "blocked",
        "reason": format!("{}; {WASM_NEVER_RUN}", blocked_by.join("; ")),
        "blocked_by": blocked_by,
        "never_compiled": true,
        "install_with": missing.iter().map(|m| &m.install).collect::<Vec<_>>(),
        "target": s.wasm_target,
        "runner": s.wasm_runner,
        "build_when_unblocked": replay_build(cpu, Some(&s.wasm_target)),
    })
}

/// The release profile of `timed/Cargo.toml`, given again by `--config` (a Cargo configuration
/// file would change it otherwise; `--config` comes before every file).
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
const MEASURED_PROGRAMS: &[&str] = &[PROGRAM];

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
const RECORDED_PACKAGES: [&str; 6] = [
    "toml_parser",
    "winnow",
    "memchr",
    "ryu",
    "zmij",
    "serde_json",
];

/// The result file: `bench/resultats/P1/prep-pistes.json` with the default parts; otherwise
/// named after them (`Settings::variant_parts`).
static OUTPUT: VariantOutput = VariantOutput::new("bench/resultats/P1/prep-pistes.json");

/// The part `wasm`, when asked: built and run, or blocked and why.
enum Wasm {
    Blocked(Vec<Missing>),
    Built { program: PathBuf, compiled: Value },
}

#[derive(Default)]
struct PrepPistes {
    settings: Option<Settings>,
    environment: Map<String, Value>,
    versions: Value,
    toolchain: Value,
    /// The CPU level of the machine, read in `build`.
    cpu: Option<CpuLevel>,
    compiled: Value,
    /// The part `wasm`, set in `build` when it is asked.
    wasm: Option<Wasm>,
    /// The traits of the machine, read at the start of `build` (`machine::traits`).
    traits: Value,
}

fn main() -> ExitCode {
    bench_runner::main(&mut PrepPistes::default())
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

/// The arguments of the build for the host at the level of `cpu`, or for the WebAssembly target
/// `wasm` (no CPU level: the runner compiles the module for its machine), run in the folder of
/// the timed program.
fn build_args(cpu: &CpuLevel, wasm: Option<&str>) -> Vec<String> {
    let folder = if wasm.is_some() {
        WASM_BUILD_FOLDER
    } else {
        BUILD_FOLDER
    };
    let mut args = vec![
        "build".to_owned(),
        "--release".to_owned(),
        "--locked".to_owned(),
        "--target-dir".to_owned(),
        format!("{TIMED_TO_ROOT}/{folder}"),
    ];
    match wasm {
        Some(target) => args.extend(["--target".to_owned(), target.to_owned()]),
        None => args.extend(["--config".to_owned(), cpu.rustflags_config()]),
    }
    for setting in PINNED_PROFILE {
        args.extend(["--config".to_owned(), setting.to_owned()]);
    }
    args
}

/// A build, as a line that runs again from the root of the repository.
fn replay_build(cpu: &CpuLevel, wasm: Option<&str>) -> String {
    let mut words = vec!["cargo".to_owned()];
    words.extend(build_args(cpu, wasm));
    format!("(cd {TIMED} && {})", command_line(&words))
}

fn program(root: &Path) -> PathBuf {
    root.join(BUILD_FOLDER).join("release").join(PROGRAM)
}

fn wasm_program(root: &Path, target: &str) -> PathBuf {
    root.join(WASM_BUILD_FOLDER)
        .join(target)
        .join("release")
        .join(format!("{PROGRAM}.wasm"))
}

/// Whether the build is the one asked for, or why not: the check every bench shares
/// (`CpuLevel::check_described`), then its own: no debug assertions.
fn built_as_asked(compiled: &Value, cpu: &CpuLevel) -> Result<(), String> {
    cpu.check_described(compiled)?;
    no_debug_assertions(compiled)
}

fn no_debug_assertions(compiled: &Value) -> Result<(), String> {
    if compiled["debug_assertions"].as_bool() != Some(false) {
        return Err("built with debug assertions".to_owned());
    }
    Ok(())
}

/// What `result.cpu_level` writes: the level read and its gap, and whether the check of the
/// build tells native from the compiler's default (the features the timed program reports that
/// native sets otherwise than the default).
fn cpu_level_written(compiled: &Value, cpu: &CpuLevel) -> Value {
    let names = compiled["target_features"]
        .as_object()
        .into_iter()
        .flat_map(|f| f.keys().map(String::as_str));
    let differing = cpu.differing_from_default(names);
    let mut written = cpu.written(CPU_READ_IN);
    written["level_checked_against_default"] = json!(!differing.is_empty());
    written["features_differing_from_default"] = json!(differing);
    written
}

/// A program named by the runner setting, found as the system would: a path as given, otherwise
/// in the folders of `PATH`.
fn found(program: &str) -> bool {
    if program.contains('/') {
        return Path::new(program).is_file();
    }
    std::env::var_os("PATH")
        .is_some_and(|paths| std::env::split_paths(&paths).any(|dir| dir.join(program).is_file()))
}

/// Why the part `wasm` cannot run here, if it cannot: the standard library of the target not
/// installed for the bench's toolchain, the runner not found.
fn wasm_blocked(timed: &Path, s: &Settings) -> Vec<Missing> {
    let mut missing = Vec::new();
    let target = &s.wasm_target;
    let installed = text_in(
        timed,
        "rustc",
        &["--print", "target-libdir", "--target", target],
    )
    .ok()
    .and_then(|dir| std::fs::read_dir(dir.trim()).ok())
    .is_some_and(|mut entries| {
        entries.any(|e| e.is_ok_and(|e| e.file_name().to_string_lossy().starts_with("libstd-")))
    });
    if !installed {
        missing.push(Missing {
            why: format!(
                "the standard library of {target} is not installed for the bench's toolchain"
            ),
            // In the folder of the timed program: its rust-toolchain.toml names the toolchain.
            install: format!("(cd {TIMED} && rustup target add {target})"),
        });
    }
    let runner = &s.wasm_runner[0];
    if !found(runner) {
        missing.push(Missing {
            why: format!("the runner '{runner}' (T3DD_PREP_PISTES_WASM_RUNNER) is not found"),
            install: if s.wasm_runner_is_default() {
                WASMTIME_INSTALL.to_owned()
            } else {
                format!("install {runner}")
            },
        });
    }
    missing
}

/// A failure on the file `path`, said with the file and its cause.
fn failed_on<E: std::fmt::Display>(path: &Path) -> impl FnOnce(E) -> Stop + '_ {
    move |e| Stop::Failed(format!("{}: {e}", path.display()))
}

/// Runs `command`, its output in the raw folder under `name`; the build's log on failure.
fn run_build(context: &Context, command: &mut Command, name: &str) -> Result<(), Stop> {
    let output = command
        .output()
        .map_err(|e| Stop::Failed(format!("cargo: {e}")))?;
    let log = context.raw.join(format!("{name}.log"));
    let mut text = output.stdout;
    text.extend(output.stderr);
    std::fs::write(&log, &text).map_err(failed_on(&log))?;
    if !output.status.success() {
        return Err(Stop::Failed(format!(
            "the build {name} failed; its log: {}",
            log.display()
        )));
    }
    Ok(())
}

/// The standard output of `command` (`bench_runner::output_of`), read as JSON.
fn json_of(command: &mut Command, what: &str) -> Result<Value, Stop> {
    let text = output_of(what, command).map_err(Stop::Failed)?;
    serde_json::from_str(&text).map_err(|e| Stop::Failed(format!("{what}: {e}")))
}

/// The WebAssembly build `program` under the runner of the settings, its arguments to add.
fn under_runner(s: &Settings, program: &Path) -> Command {
    let mut command = Command::new(&s.wasm_runner[0]);
    command.args(&s.wasm_runner[1..]).arg(program);
    command
}

/// The period of an image of `rate`, in ns.
fn period_ns(rate: &str) -> f64 {
    let (num, den) = settings::rate(rate).unwrap_or((1, 1));
    // Two u32: exact in an f64.
    1e9 * den as f64 / num as f64
}

impl PrepPistes {
    fn read_settings(&self) -> Result<&Settings, Stop> {
        self.settings
            .as_ref()
            .ok_or_else(|| Stop::Failed("the settings were not read".into()))
    }

    fn cpu(&self) -> Result<&CpuLevel, Stop> {
        self.cpu
            .as_ref()
            .ok_or_else(|| Stop::Failed("the CPU level was not read".into()))
    }

    /// Runs `part` of the native build with `params`; its output in the raw folder under `part`.
    fn run_part(&self, context: &Context, part: &str, params: &Value) -> Result<Value, Stop> {
        let output = context.raw.join(format!("{part}.json"));
        let status = Command::new(program(&context.root))
            .args(["--part", part, "--params", &params.to_string(), "--output"])
            .arg(&output)
            .status()
            .map_err(|e| Stop::Failed(format!("{PROGRAM}: {e}")))?;
        if !status.success() {
            return Err(Stop::Failed(format!("the part {part} failed ({status})")));
        }
        let text = std::fs::read_to_string(&output).map_err(failed_on(&output))?;
        let mut read: Value = serde_json::from_str(&text).map_err(failed_on(&output))?;
        built_as_asked(&read["compiled"], self.cpu()?).map_err(|why| {
            Stop::Failed(format!(
                "the part {part} ran a build other than asked: {why}"
            ))
        })?;
        Ok(read["result"].take())
    }

    /// The part `wasm`: the part `evaluate` of the WebAssembly build under the runner, or why
    /// it is blocked; `period_ns`, the period of an image.
    fn run_wasm(&self, context: &Context, s: &Settings, period_ns: f64) -> Result<Value, Stop> {
        let cpu = self.cpu()?;
        match &self.wasm {
            None => Ok(Value::Null),
            Some(Wasm::Blocked(missing)) => Ok(wasm_blocked_written(missing, s, cpu)),
            Some(Wasm::Built { program, compiled }) => {
                let mut runner = under_runner(s, program);
                runner.args([
                    "--part",
                    "evaluate",
                    "--params",
                    &s.evaluate().to_string(),
                    "--output",
                    "-",
                ]);
                let mut read = json_of(&mut runner, "the part evaluate under the runner")?;
                let raw = context.raw.join("wasm-evaluate.json");
                std::fs::write(&raw, read.to_string()).map_err(failed_on(&raw))?;
                Ok(json!({
                    "status": "measured",
                    "target": s.wasm_target,
                    "runner": s.wasm_runner,
                    "build": replay_build(cpu, Some(&s.wasm_target)),
                    "compiled": compiled,
                    "evaluate": rules::evaluate(&read["result"].take(), period_ns),
                }))
            }
        }
    }
}

impl Bench for PrepPistes {
    fn name(&self) -> &'static str {
        "prep-pistes"
    }

    fn default_output(&self) -> &'static str {
        OUTPUT.get()
    }

    fn launch(&self) -> &'static str {
        "cargo run --manifest-path bench/prep-pistes/Cargo.toml --target-dir target/bench/prep-pistes --"
    }

    fn manifest_dir(&self) -> &'static str {
        env!("CARGO_MANIFEST_DIR")
    }

    fn programs(&self) -> &'static [&'static str] {
        MEASURED_PROGRAMS
    }

    fn settings(&mut self, _root: &Path, trial: bool) -> Result<Value, Stop> {
        let s = settings::read(trial)?;
        self.environment = build_environment()?;
        OUTPUT.name(&s.variant_parts());
        let mut written = s.written();
        written["build_environment"] = json!(self.environment);
        self.settings = Some(s);
        Ok(written)
    }

    fn build(&mut self, context: &Context) -> Result<(), Stop> {
        // The traits of the machine, read at the start: written to read the figures, they refuse
        // nothing.
        self.traits = machine::traits();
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
        // The WebAssembly build first, when the part is asked and not blocked: a build or a check
        // that fails stops the run before anything is measured, never after the native parts.
        let s = self.read_settings()?;
        let wasm = if !s.runs("wasm") {
            None
        } else {
            let missing = wasm_blocked(&timed, s);
            Some(if missing.is_empty() {
                let target = &s.wasm_target;
                eprintln!("prep-pistes: building the timed program for {target}");
                run_build(
                    context,
                    Command::new("cargo")
                        .args(build_args(&cpu, Some(target)))
                        .current_dir(&timed),
                    "build-wasm",
                )?;
                let wasm = wasm_program(&context.root, target);
                let compiled = json_of(
                    under_runner(s, &wasm).arg("--describe"),
                    "the WebAssembly build under the runner",
                )?;
                if compiled["target_arch"] != WASM_ARCH {
                    return Err(Stop::Failed(format!(
                        "the WebAssembly build says {compiled}, not {WASM_ARCH}"
                    )));
                }
                no_debug_assertions(&compiled).map_err(Stop::Failed)?;
                Wasm::Built {
                    program: wasm,
                    compiled,
                }
            } else {
                let why: Vec<&str> = missing.iter().map(|m| m.why.as_str()).collect();
                eprintln!("prep-pistes: the part wasm is blocked: {}", why.join("; "));
                Wasm::Blocked(missing)
            })
        };
        eprintln!(
            "prep-pistes: building the timed program for {} at the CPU level of the machine, {}",
            cpu.host, cpu.level
        );
        run_build(
            context,
            Command::new("cargo")
                .args(build_args(&cpu, None))
                .current_dir(&timed),
            "build",
        )?;
        let compiled = json_of(
            Command::new(program(&context.root)).arg("--describe"),
            PROGRAM,
        )?;
        if let Err(why) = built_as_asked(&compiled, &cpu) {
            return Err(Stop::Failed(format!(
                "the build is not the one asked for (host {}, level {}): {why}; it was compiled \
                 for {compiled}",
                cpu.host, cpu.level
            )));
        }
        self.wasm = wasm;
        self.compiled = compiled;
        self.cpu = Some(cpu);
        Ok(())
    }

    fn run(&mut self, context: &Context) -> Result<Value, Stop> {
        let s = self.read_settings()?;
        let period = period_ns(&s.frame_rate);
        let (mut evaluate, mut roundtrip, mut wasm) = (Value::Null, Value::Null, Value::Null);
        let mut conditions = Map::new();
        if s.runs("evaluate") {
            eprintln!("prep-pistes: part evaluate");
            evaluate = rules::evaluate(&self.run_part(context, "evaluate", &s.evaluate())?, period);
            conditions.insert("evaluate".into(), context.machine.conditions());
        }
        if s.runs("roundtrip") {
            eprintln!("prep-pistes: part roundtrip");
            roundtrip = rules::roundtrip(&self.run_part(context, "roundtrip", &s.roundtrip())?);
            conditions.insert("roundtrip".into(), context.machine.conditions());
        }
        if s.runs("wasm") {
            wasm = self.run_wasm(context, s, period)?;
            conditions.insert("wasm".into(), context.machine.conditions());
        }
        let cpu = self.cpu()?;
        let x86_64 = if cpu.arch == "x86_64" {
            json!({ "status": "measured here", "reason": "this host is x86-64" })
        } else {
            json!({
                "status": "not measured here",
                "reason": format!(
                    "the host is {}; the same command measures it on an x86-64 Mac (the machine \
                     side of bench/shared reads its conditions with macOS programs: pmset, \
                     notifyutil, sysctl); a run under emulation is not a measure",
                    cpu.arch
                ),
            })
        };
        let webassembly = match &self.wasm {
            None => {
                json!({ "status": "not asked", "reason": "T3DD_PREP_PISTES_PARTS has no wasm" })
            }
            Some(Wasm::Blocked(missing)) => wasm_blocked_written(missing, s, cpu),
            Some(Wasm::Built { .. }) => json!({ "status": "measured here", "reason": "part wasm" }),
        };
        Ok(json!({
            "toolchain": self.toolchain,
            "resolved_versions": self.versions,
            "cpu_level": cpu_level_written(&self.compiled, cpu),
            "build": replay_build(cpu, None),
            "compiled": self.compiled,
            "noise_rule": rules::noise_rule(),
            "evaluate": evaluate,
            "roundtrip": roundtrip,
            "wasm": wasm,
            "conditions_after_each_part": conditions,
            "machine_traits": self.traits,
            "platforms": {
                "measured_here": { "host": cpu.host, "arch": cpu.arch, "level": cpu.level },
                "other_platforms": {
                    "x86_64": x86_64,
                    "webassembly_p8b": webassembly,
                    "gpu_p6b": {
                        "status": "blocked",
                        "reason": GPU_BLOCKED_BY,
                        "would_measure": GPU_WOULD_MEASURE,
                        "platforms": GPU_PLATFORMS,
                    },
                },
            },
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
    fn both_projects_take_the_toolchain_of_the_root_and_refuse_an_unused_dependency() {
        let toolchain = include_str!("../../../rust-toolchain.toml");
        let channel = toolchain
            .lines()
            .find_map(|l| l.trim().strip_prefix("channel = "))
            .map(|c| c.trim_matches('"'))
            .unwrap_or("");
        // `1.100.0` gives `1.100`, the form of `rust-version`.
        let minor: Vec<&str> = channel.split('.').take(2).collect();
        assert_eq!(minor.len(), 2, "{channel}");
        let rust_version = format!("\nrust-version = \"{}\"\n", minor.join("."));
        for (name, manifest) in [
            ("Cargo.toml", include_str!("../Cargo.toml")),
            ("timed/Cargo.toml", include_str!("../timed/Cargo.toml")),
        ] {
            assert!(manifest.contains(&rust_version), "{name}: {rust_version}");
            assert!(
                manifest
                    .lines()
                    .any(|l| l.trim() == "unused_dependencies = \"deny\""),
                "{name}"
            );
        }
    }

    fn level(host: &str, lvl: &str, arch: &str, features: &[&str]) -> CpuLevel {
        CpuLevel {
            version: String::new(),
            host: host.to_owned(),
            level: lvl.to_owned(),
            arch: arch.to_owned(),
            features: features.iter().map(|f| (*f).to_owned()).collect(),
            level_features: features.iter().map(|f| (*f).to_owned()).collect(),
            default_features: Vec::new(),
        }
    }

    /// The level applies to the host read; a WebAssembly build names its target and no level.
    #[test]
    fn the_build_lines_carry_the_level_for_the_host_or_the_target() {
        let m2 = level("aarch64-apple-darwin", "apple-m2", "aarch64", &["neon"]);
        let line = replay_build(&m2, None);
        assert!(line.starts_with("(cd bench/prep-pistes/timed && cargo build"));
        assert!(line.contains(
            "'target.\"aarch64-apple-darwin\".rustflags=[\"-C\",\"target-cpu=apple-m2\"]'"
        ));
        let linux = level("x86_64-unknown-linux-gnu", "znver4", "x86_64", &["avx2"]);
        assert!(replay_build(&linux, None).contains("target-cpu=znver4"));
        let wasm = replay_build(&m2, Some("wasm32-wasip1"));
        assert!(wasm.contains("--target wasm32-wasip1"));
        assert!(!wasm.contains("target-cpu"));
        assert!(wasm.contains(WASM_BUILD_FOLDER));
        assert_eq!(
            TIMED_TO_ROOT.split('/').count(),
            Path::new(TIMED).components().count()
        );
    }

    #[test]
    fn a_build_is_checked_by_the_common_check_then_its_own() {
        let m2 = level(
            "aarch64-apple-darwin",
            "apple-m2",
            "aarch64",
            &["bf16", "i8mm", "neon"],
        );
        let described = |debug: bool| {
            json!({
                "target_arch": "aarch64",
                "debug_assertions": debug,
                "target_features": { "neon": true, "bf16": true, "i8mm": true, "avx2": false, "simd128": false },
            })
        };
        assert!(built_as_asked(&described(false), &m2).is_ok());
        assert_eq!(
            built_as_asked(&described(true), &m2),
            Err("built with debug assertions".to_owned())
        );
        let other =
            json!({ "target_arch": "x86_64", "debug_assertions": false, "target_features": {} });
        assert!(built_as_asked(&other, &m2).is_err());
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
    fn a_runner_is_found_by_path_or_in_the_folders_of_path() {
        assert!(!found("t3dd-no-such-runner"));
        assert!(!found("/t3dd/no/such/runner"));
        // The compiler that builds this test is a program in a folder of PATH or named by path.
        let rustc = std::env::var("RUSTC").unwrap_or_else(|_| "rustc".to_owned());
        assert!(found(&rustc) || found("rustc"));
    }

    #[test]
    fn the_period_of_an_image_is_read_from_its_rate() {
        assert_eq!(period_ns("120"), 1e9 / 120.0);
        assert_eq!(period_ns("24000/1001"), 1e9 * 1001.0 / 24000.0);
    }
}
