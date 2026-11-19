//! The command of the preparatory bench `prep-temps-rationnel`: what a rational rate costs per
//! step against a whole one, whether it drifts over a day, and whether the timecode with dropped
//! numbers makes its round trip (README.md of the bench).
//!
//! From the root of the repository:
//!
//! ```text
//! cargo run --manifest-path bench/prep-temps-rationnel/Cargo.toml --target-dir target/bench/prep-temps-rationnel -- [--trial] [--output <file>]
//! ```
//!
//! The machine side (lock, refusals, pause, wait, conditions, result file) is `bench-runner`'s.
//! This command does what is the bench's own: it reads and checks every setting before anything
//! is built (`settings.rs`, the table in README.md); it refuses an environment that would change
//! the build behind its level and profile; it builds the timed program (`timed/`) once, for the
//! host and at the CPU level of the machine, both read on it (`bench_runner::machine_cpu`), with
//! the release profile restated by `--config`, and checks what it was compiled for against the
//! architecture and the features of that level; it runs the parts in turn, one launch each,
//! reading the conditions of the machine after each; then it reads the figures against the
//! demand's rule (`rules.rs`). Nothing is written but the result.

mod rules;
mod settings;
// The placement of the groups of T1, one source with the timed program: a setting that would
// leave 64 bits there is refused here, before the lock and the build.
#[path = "../timed/src/span.rs"]
mod span;

use bench_runner::{
    Bench, Context, CpuLevel, Stop, VariantOutput, command_line, machine_cpu, output_of, text_in,
};
use serde_json::{Map, Value, json};
use settings::Settings;
use std::path::{Path, PathBuf};
use std::process::{Command, ExitCode};

/// The folder of the timed program, relative to the root, and the build folder.
const TIMED: &str = "bench/prep-temps-rationnel/timed";
const TIMED_TO_ROOT: &str = "../../..";
const BUILD_FOLDER: &str = "target/bench/prep-temps-rationnel-timed";
/// The timed program, as `ps` names it.
const TIMED_PROGRAM: &str = "prep-temps-rationnel-timed";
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

/// The programs the bench runs and measures, as `ps` names them.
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
const RECORDED_PACKAGES: [&str; 2] = ["serde_json", "serde_core"];

/// The parts of the demand and the part of the timed program that runs each.
const PART_PROGRAMS: [(&str, &str); 3] = [("T1", "cost"), ("T2", "drift"), ("T3", "timecode")];

/// The result file: `bench/resultats/P1/prep-temps-rationnel.json` with every part; otherwise
/// named after the parts run and the coverage settings that differ from their defaults
/// (`settings::variant_parts`).
static OUTPUT: VariantOutput = VariantOutput::new("bench/resultats/P1/prep-temps-rationnel.json");

#[derive(Default)]
struct PrepTime {
    settings: Option<Settings>,
    environment: Map<String, Value>,
    versions: Value,
    toolchain: Value,
    /// The CPU level of the machine, read in `build`.
    cpu: Option<CpuLevel>,
    compiled: Value,
}

fn main() -> ExitCode {
    bench_runner::main(&mut PrepTime::default())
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

/// The JSON a program printed, `what` named in the error when it is not JSON.
fn json_of(what: &str, printed: &str) -> Result<Value, Stop> {
    serde_json::from_str(printed).map_err(|e| Stop::Failed(format!("{what}: {e}")))
}

/// Whether the build is the one asked for, or why not: the check every bench shares
/// (`CpuLevel::check_described`), then this bench's own: no debug assertions.
fn built_as_asked(compiled: &Value, cpu: &CpuLevel) -> Result<(), String> {
    cpu.check_described(compiled)?;
    if compiled["debug_assertions"].as_bool() != Some(false) {
        return Err("built with debug assertions".to_owned());
    }
    Ok(())
}

/// Of the features the timed program reports, those native (the level read plus its gap) sets
/// otherwise than the compiler's default: the check of the build tells the level from the
/// default through these only.
fn reported_differing_from_default(compiled: &Value, cpu: &CpuLevel) -> Vec<String> {
    let reported = compiled["target_features"].as_object();
    let names = reported
        .into_iter()
        .flat_map(|f| f.keys().map(String::as_str));
    cpu.differing_from_default(names)
}

/// What `result.cpu_level` writes: the level read and its gap, and whether the check of the build
/// tells native from the compiler's default, through which features.
fn cpu_level_written(compiled: &Value, cpu: &CpuLevel) -> Value {
    let differing = reported_differing_from_default(compiled, cpu);
    let mut written = cpu.written(CPU_READ_IN);
    written["level_checked_against_default"] = json!(!differing.is_empty());
    written["features_differing_from_default"] = json!(differing);
    written
}

/// The machines the demand names that this run does not measure (DEC-142, DEC-148), each said
/// blocked here and why: their figures come only from this bench run on them. `arch` and `os`
/// are those of the machine read, so that the same bench run on one of them leaves it out.
fn designed_not_measured_here(arch: &str, os: &str) -> Vec<Value> {
    let mut blocked = Vec::new();
    if arch != "x86_64" {
        blocked.push(json!({
            "machine": "x86-64",
            "status": "blocked here",
            "why": "not this machine's architecture; the same bench, run on an x86-64 machine, \
                    measures it (its 128-bit division also goes through a function of the \
                    compiler's library, of another cost)",
        }));
    }
    if !matches!(os, "android" | "ios") {
        blocked.push(json!({
            "machine": "the slower cores of a phone (Android, iOS)",
            "status": "blocked here",
            "why": "no phone here; the timed program, built for the phone and run on it, \
                    measures it",
        }));
    }
    blocked.push(json!({
        "machine": "wasm32, the web export (P8b)",
        "status": "blocked here",
        "why": "this bench builds no web target and has no runner for one; the cost there is \
                measured with the web export, P8b",
    }));
    blocked
}

impl PrepTime {
    fn read_settings(&self) -> Result<&Settings, Stop> {
        self.settings
            .as_ref()
            .ok_or_else(|| Stop::Failed("the settings were not read".into()))
    }
}

/// One launch of the timed program for the part `part` of the demand: its result, and the
/// conditions of the machine read after it.
fn run_part(context: &Context, part: &str, params: &Value) -> Result<Value, Stop> {
    let Some((_, timed_part)) = PART_PROGRAMS.iter().find(|(p, _)| *p == part) else {
        return Err(Stop::Failed(format!("unknown part '{part}'")));
    };
    eprintln!("prep-temps-rationnel: part {part}");
    let printed = output_of(
        TIMED_PROGRAM,
        Command::new(program(&context.root)).args([
            "--part",
            timed_part,
            "--params",
            &params.to_string(),
        ]),
    )
    .map_err(Stop::Failed)?;
    let read = json_of(&format!("part {part}"), &printed)?;
    Ok(json!({
        "part": part,
        "result": read["result"],
        "conditions_after": context.machine.conditions(),
    }))
}

impl Bench for PrepTime {
    fn name(&self) -> &'static str {
        "prep-temps-rationnel"
    }

    fn default_output(&self) -> &'static str {
        OUTPUT.get()
    }

    fn launch(&self) -> &'static str {
        "cargo run --manifest-path bench/prep-temps-rationnel/Cargo.toml --target-dir target/bench/prep-temps-rationnel --"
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
        OUTPUT.name(&settings::variant_parts(&s.parts, &s.coverage));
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
        let metadata = json_of("cargo metadata", &metadata)?;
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
            "prep-temps-rationnel: building the timed program for {} at the CPU level of the \
             machine, {}",
            cpu.host, cpu.level
        );
        output_of(
            "cargo",
            Command::new("cargo")
                .args(build_args(&cpu))
                .current_dir(&timed),
        )
        .map_err(|e| Stop::Failed(format!("the build failed: {e}")))?;
        let described = output_of(
            TIMED_PROGRAM,
            Command::new(program(&context.root)).arg("--describe"),
        )
        .map_err(Stop::Failed)?;
        let compiled = json_of("--describe", &described)?;
        if let Err(why) = built_as_asked(&compiled, &cpu) {
            return Err(Stop::Failed(format!(
                "the build is not the one asked for (host {}, level {}): {why}; it was compiled \
                 for {compiled}",
                cpu.host, cpu.level
            )));
        }
        // Said, not refused: on a machine whose level is the default, the build is right.
        if reported_differing_from_default(&compiled, &cpu).is_empty() {
            eprintln!(
                "prep-temps-rationnel: the check cannot tell native (the level {} plus its gap) \
                 from the default: no reported feature differs",
                cpu.level
            );
        }
        self.compiled = compiled;
        self.cpu = Some(cpu);
        Ok(())
    }

    fn run(&mut self, context: &Context) -> Result<Value, Stop> {
        let s = self.read_settings()?;
        let mut ran: Map<String, Value> = Map::new();
        for part in &s.parts {
            let params = match part.as_str() {
                "T1" => &s.t1,
                "T2" => &s.t2,
                _ => &s.t3,
            };
            ran.insert(part.to_lowercase(), run_part(context, part, params)?);
        }
        let result_of = |part: &str| ran.get(part).map(|r| &r["result"]);
        let rules = rules::read(result_of("t1"), result_of("t2"), result_of("t3"));
        let cpu = self
            .cpu
            .as_ref()
            .ok_or_else(|| Stop::Failed("the CPU level was not read".into()))?;
        Ok(json!({
            "toolchain": self.toolchain,
            "resolved_versions": self.versions,
            "cpu_level": cpu_level_written(&self.compiled, cpu),
            "build": replay_build(cpu),
            "compiled": self.compiled,
            "noise_rule": rules::noise_rule(),
            "rules": rules,
            "designed_not_measured_here": designed_not_measured_here(&cpu.arch, std::env::consts::OS),
            "t1": ran.get("t1"),
            "t2": ran.get("t2"),
            "t3": ran.get("t3"),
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

    /// Every part of the demand has its part of the timed program (the families of T1 are one
    /// list, `span.rs`, shared by both).
    #[test]
    fn every_part_has_its_part_of_the_timed_program() {
        assert_eq!(
            PART_PROGRAMS.map(|(p, _)| p),
            settings::PARTS,
            "every part of the demand has its part of the timed program"
        );
    }

    fn level(host: &str, level: &str, arch: &str, features: &[&str]) -> CpuLevel {
        CpuLevel {
            version: String::new(),
            host: host.to_owned(),
            level: level.to_owned(),
            arch: arch.to_owned(),
            features: features.iter().map(|f| (*f).to_owned()).collect(),
            level_features: features.iter().map(|f| (*f).to_owned()).collect(),
            default_features: Vec::new(),
        }
    }

    /// The level applies to the host read: on an x86-64 Linux host, the key is that host's.
    #[test]
    fn the_build_line_carries_the_level_for_the_host_read() {
        let m2 = level("aarch64-apple-darwin", "apple-m2", "aarch64", &["neon"]);
        let line = replay_build(&m2);
        assert!(line.starts_with("(cd bench/prep-temps-rationnel/timed && cargo build"));
        assert!(line.contains(
            "'target.\"aarch64-apple-darwin\".rustflags=[\"-C\",\"target-cpu=apple-m2\"]'"
        ));
        let linux = level("x86_64-unknown-linux-gnu", "znver4", "x86_64", &["avx2"]);
        let line = replay_build(&linux);
        assert!(line.contains(
            "'target.\"x86_64-unknown-linux-gnu\".rustflags=[\"-C\",\"target-cpu=znver4\"]'"
        ));
        assert!(!line.contains("aarch64"));
        assert_eq!(
            TIMED_TO_ROOT.split('/').count(),
            Path::new(TIMED).components().count()
        );
    }

    /// What `--describe` says: the reported features of both architectures, those named on.
    fn described(arch: &str, on: &[&str], debug: bool) -> Value {
        let names = [
            "neon", "bf16", "i8mm", "sse2", "sse4.2", "avx2", "fma", "avx512f",
        ];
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
            &["bf16", "i8mm", "neon"],
        );
        let m2_build = ["neon", "bf16", "i8mm"];
        assert!(built_as_asked(&described("aarch64", &m2_build, false), &m2).is_ok());
        let missing = described("aarch64", &["neon"], false);
        assert_eq!(built_as_asked(&missing, &m2), m2.check_described(&missing));
        assert!(built_as_asked(&missing, &m2).is_err());
        let debug = described("aarch64", &m2_build, true);
        assert!(m2.check_described(&debug).is_ok());
        assert_eq!(
            built_as_asked(&debug, &m2),
            Err("built with debug assertions".to_owned())
        );
        let check = cpu_level_written(&described("aarch64", &m2_build, false), &m2);
        assert_eq!(check["level_checked_against_default"], json!(true));
    }

    /// Every machine the demand names but this one is said blocked: the web export always.
    #[test]
    fn the_machines_not_measured_here_are_said_blocked() {
        let named = |arch: &str, os: &str| -> Vec<String> {
            designed_not_measured_here(arch, os)
                .iter()
                .map(|b| b["machine"].as_str().unwrap_or("").to_owned())
                .collect()
        };
        assert_eq!(named("aarch64", "macos").len(), 3);
        assert!(!named("x86_64", "linux").iter().any(|m| m == "x86-64"));
        assert_eq!(named("aarch64", "android").len(), 2);
        assert!(
            named("x86_64", "android")
                .iter()
                .all(|m| m.starts_with("wasm32"))
        );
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
}
