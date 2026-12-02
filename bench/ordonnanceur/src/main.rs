//! The command of the bench `ordonnanceur`: the fire of a timer of the scheduler, measured on the
//! crate `t3dd_tasks` of a head against that of its reference, and the rule that decides on the
//! figures (README.md of the bench; docs/design/ordonnanceur.md, amendment 34, point 30).
//!
//! From the root of the repository, the head named:
//!
//! ```text
//! T3DD_ORDONNANCEUR_HEAD=<revision> cargo run --manifest-path bench/ordonnanceur/Cargo.toml --target-dir target/bench/ordonnanceur -- [--trial] [--output <file>]
//! ```
//!
//! The machine side (lock, refusals, pause, wait, conditions, result file) is `bench-runner`'s.
//! This command does what is the bench's own: it reads and checks every setting before anything
//! is built (`settings.rs`, the table in README.md), the two revisions among them; it refuses an
//! environment that would change the build behind its level and profile; it makes the two
//! copies and builds the measured program in each (`copies.rs`), for the host and at the CPU
//! level of the machine, both read on it, and checks what each was compiled for; it launches the
//! two builds in turn, the order of each pair reversed from one pair to the next, reading the
//! conditions of the machine around each launch; then it reads the figures by the rule of the
//! design (`rules.rs`). The outputs of the launches go to the raw folder; the result holds what
//! the rule reads.

mod copies;
mod rules;
mod settings;

use bench_runner::{
    Bench, Context, CpuLevel, RunFolder, Stop, VariantOutput, git, machine_cpu, output_of, text_in,
};
use copies::{Build, TIMED_PROGRAM, WorkCopy};
use rules::Launch;
use serde_json::{Map, Value, json};
use settings::Settings;
use std::path::Path;
use std::process::{Command, ExitCode};

/// The programs the bench runs and measures, as `ps` names them.
const MEASURED_PROGRAMS: &[&str] = &[TIMED_PROGRAM];
/// Where the CPU level of the builds is read, written in the result with it.
const CPU_READ_IN: &str =
    "the folder of the measured program in the copy of the reference (its toolchain)";
/// The name of the run folder in the bench's own folder: this, then the number of the process.
const RUN_PREFIX: &str = "run-";
/// The file that marks a run folder of this bench: only such a folder is removed as left over.
const RUN_MARKER: &str = ".ordonnanceur-run";

/// The result file: `bench/resultats/P1/ordonnanceur-tir.json` with the defaults; otherwise
/// named after the paths played and the settings that change the figures
/// (`settings::variant_parts`).
static OUTPUT: VariantOutput = VariantOutput::new("bench/resultats/P1/ordonnanceur-tir.json");

#[derive(Default)]
struct Ordonnanceur {
    settings: Option<Settings>,
    environment: Map<String, Value>,
    /// The bench's commit: the tree of both copies.
    bench_commit: String,
    /// The run folder, which holds the two copies and their builds: removed when dropped.
    run_folder: Option<RunFolder>,
    removed_left_runs: Vec<String>,
    copies: Vec<WorkCopy>,
    toolchain: Value,
    /// The CPU level of the machine, read in `build`.
    cpu: Option<CpuLevel>,
    /// What each build was compiled for.
    compiled: Map<String, Value>,
}

fn main() -> ExitCode {
    bench_runner::main(&mut Ordonnanceur::default())
}

/// Whether the variable `name` would change what the bench builds: a variable of Cargo or of the
/// compiler, or one of the C tools that the build scripts of the engine's dependencies run.
fn changes_the_build(name: &str) -> bool {
    bench_runner::changes_a_build(name) || bench_runner::C_BUILD_VARIABLES.contains(&name)
}

/// The environment of the build: refused when it would change it, recorded otherwise.
fn build_environment() -> Result<Map<String, Value>, Stop> {
    bench_runner::build_environment(changes_the_build, bench_runner::situates_a_build).map_err(
        |changing| {
            Stop::Usage(format!(
                "these variables would change the build behind the bench's level and profile; \
                 unset them: {}",
                changing.join(", ")
            ))
        },
    )
}

/// The JSON a program printed, `what` named in the error when it is not JSON.
fn json_of(what: &str, printed: &str) -> Result<Value, Stop> {
    serde_json::from_str(printed).map_err(|e| Stop::Failed(format!("{what}: {e}")))
}

/// Removes the run folders an interrupted run of this bench left in its own folder `own`: this
/// bench holds the machine's lock, so no other run of it is going on. Only a folder that holds
/// the marker of a run is removed.
fn remove_left_runs(own: &Path) -> Result<Vec<String>, Stop> {
    let mut removed = Vec::new();
    let Ok(entries) = std::fs::read_dir(own) else {
        return Ok(removed);
    };
    for entry in entries.flatten() {
        let name = entry.file_name().to_string_lossy().into_owned();
        let path = entry.path();
        if name.starts_with(RUN_PREFIX) && path.join(RUN_MARKER).is_file() {
            std::fs::remove_dir_all(&path)
                .map_err(|e| Stop::Failed(format!("{}: {e}", path.display())))?;
            removed.push(name);
        }
    }
    Ok(removed)
}

/// Why the machine was not at rest around a launch, by the limits of the machine side in force
/// (`bench/shared/README.md`): its load, its thermal pressure, a compiler or another bench
/// running, before or after; a trial never is. A thermal pressure the system does not give is
/// not read and does not count, as for the run.
fn not_at_rest(
    trial: bool,
    load_limit: u64,
    thermal_limit: u64,
    readings: &[(&str, &Value)],
) -> Vec<String> {
    let mut because = Vec::new();
    if trial {
        because.push("a trial does not wait for a quiet machine".to_owned());
    }
    for &(when, conditions) in readings {
        match conditions["load_percent"].as_u64() {
            None => because.push(format!("the load {when} the launch was not read")),
            Some(load) if load >= load_limit => because.push(format!(
                "the load {when} the launch was {load} %, the limit {load_limit} %"
            )),
            Some(_) => {}
        }
        match (
            conditions["thermal_pressure_level"].as_u64(),
            conditions["thermal_pressure_unread"].as_str(),
        ) {
            (Some(level), _) if level <= thermal_limit => {}
            (None, Some(_)) => {}
            (None, None) => because.push(format!(
                "the thermal pressure {when} the launch could not be read"
            )),
            (Some(level), _) => because.push(format!(
                "the thermal pressure {when} the launch was {level}, over the limit of \
                 {thermal_limit}"
            )),
        }
        for key in ["compilers_running", "benches_or_measured_programs_running"] {
            let running = &conditions[key];
            if running.as_array().is_none_or(|r| !r.is_empty()) {
                because.push(format!("{key} {when} the launch: {running}"));
            }
        }
    }
    because
}

/// The machines the design names that this run does not measure (DEC-142, DEC-148), each said
/// blocked here and why. `arch` is that of the machine read, so that the same bench run on one
/// of them leaves it out.
fn designed_not_measured_here(arch: &str) -> Vec<Value> {
    let mut blocked = Vec::new();
    if arch != "x86_64" {
        blocked.push(json!({
            "machine": "x86-64",
            "status": "blocked here",
            "why": "not this machine's architecture; the same bench, run on an x86-64 machine, \
                    measures it (docs/design/ordonnanceur.md, amendment 34, point 31)",
        }));
    }
    blocked
}

impl Ordonnanceur {
    fn read_settings(&self) -> Result<&Settings, Stop> {
        self.settings
            .as_ref()
            .ok_or_else(|| Stop::Failed("the settings were not read".into()))
    }

    fn copy_of(&self, build: Build) -> Result<&WorkCopy, Stop> {
        self.copies
            .iter()
            .find(|c| c.build == build)
            .ok_or_else(|| Stop::Failed(format!("no copy of the {}", build.name())))
    }

    /// One launch of the build `build`: its output, also written to the raw folder.
    fn launch(
        &self,
        context: &Context,
        rank: u64,
        build: Build,
        params: &Value,
    ) -> Result<Value, Stop> {
        eprintln!("ordonnanceur: launch {rank}, the {}", build.name());
        let copy = self.copy_of(build)?;
        let printed = output_of(
            TIMED_PROGRAM,
            Command::new(copy.program()).args(["--params", &params.to_string()]),
        )
        .map_err(Stop::Failed)?;
        let raw = context
            .raw
            .join(format!("launch-{rank}-{}.json", build.name()));
        std::fs::create_dir_all(&context.raw)
            .and_then(|()| std::fs::write(&raw, &printed))
            .map_err(|e| Stop::Failed(format!("{}: {e}", raw.display())))?;
        json_of(&format!("launch {rank}"), &printed)
    }
}

impl Bench for Ordonnanceur {
    fn name(&self) -> &'static str {
        "ordonnanceur"
    }

    fn default_output(&self) -> &'static str {
        OUTPUT.get()
    }

    fn launch(&self) -> &'static str {
        "cargo run --manifest-path bench/ordonnanceur/Cargo.toml --target-dir target/bench/ordonnanceur --"
    }

    fn manifest_dir(&self) -> &'static str {
        env!("CARGO_MANIFEST_DIR")
    }

    fn programs(&self) -> &'static [&'static str] {
        MEASURED_PROGRAMS
    }

    fn settings(&mut self, root: &Path, trial: bool) -> Result<Value, Stop> {
        let s = settings::read(root, trial)?;
        self.environment = build_environment()?;
        OUTPUT.name(&s.variant);
        let mut written = s.written();
        written["build_environment"] = json!(self.environment);
        self.settings = Some(s);
        Ok(written)
    }

    fn build(&mut self, context: &Context) -> Result<(), Stop> {
        let root = &context.root;
        let s = self.read_settings()?;
        let (work, head, reference) = (s.work.clone(), s.head.clone(), s.reference.clone());
        self.bench_commit = git(root, &["rev-parse", "--verify", "HEAD^{commit}"])
            .map_err(|e| Stop::Failed(format!("the bench's commit: {e}")))?;
        // The run folder in the bench's own folder: marked, removed at the end whatever happens;
        // the run folders an interrupted run left, removed first.
        let (folder, removed) = RunFolder::make(
            &work,
            &format!("{RUN_PREFIX}{}", std::process::id()),
            "ordonnanceur",
            remove_left_runs,
        )?;
        let marker = folder.path().join(RUN_MARKER);
        let run = folder.path().to_path_buf();
        self.removed_left_runs = removed;
        self.run_folder = Some(folder);
        std::fs::write(&marker, "")
            .map_err(|e| Stop::Failed(format!("{}: {e}", marker.display())))?;
        for &build in Build::BOTH {
            let commit = match build {
                Build::Reference => &reference.commit,
                Build::Head => &head.commit,
            };
            eprintln!(
                "ordonnanceur: the copy of the {}, {TIMED_PROGRAM} at {} and {} at {commit}",
                build.name(),
                self.bench_commit,
                copies::TASKS_CRATE
            );
            let copy = copies::make(
                root,
                &self.bench_commit,
                build,
                commit,
                run.join(build.name()),
            )?;
            self.copies.push(copy);
        }
        let first = self.copy_of(Build::Reference)?.timed();
        let cpu = machine_cpu(&first).map_err(Stop::Failed)?;
        self.toolchain = json!({
            "rustc": cpu.version,
            "cargo": text_in(&first, "cargo", &["-V"]).map_err(Stop::Failed)?,
        });
        for copy in &self.copies {
            eprintln!(
                "ordonnanceur: building the {} for {} at the CPU level of the machine, {}",
                copy.build.name(),
                cpu.host,
                cpu.level
            );
            copy.build(&cpu)?;
            let described = output_of(
                TIMED_PROGRAM,
                Command::new(copy.program()).arg("--describe"),
            )
            .map_err(Stop::Failed)?;
            let compiled = json_of("--describe", &described)?;
            if let Err(why) = copies::built_as_asked(&compiled, &cpu) {
                return Err(Stop::Failed(format!(
                    "the build of the {} is not the one asked for (host {}, level {}): {why}; it \
                     was compiled for {compiled}",
                    copy.build.name(),
                    cpu.host,
                    cpu.level
                )));
            }
            self.compiled.insert(copy.build.name().to_owned(), compiled);
        }
        self.cpu = Some(cpu);
        Ok(())
    }

    fn run(&mut self, context: &Context) -> Result<Value, Stop> {
        let s = self.read_settings()?;
        let mut params = s.fire.clone();
        params["clock_step_changes"] = json!(context.settings.clock_step_changes());
        let paths: Vec<String> = params["paths"]
            .as_array()
            .map(|p| {
                p.iter()
                    .filter_map(Value::as_str)
                    .map(str::to_owned)
                    .collect()
            })
            .unwrap_or_default();
        let mut launches = Vec::new();
        let mut order = Build::BOTH.to_vec();
        let mut before = context.machine.conditions();
        let mut rank = 0;
        for _ in 0..s.executions {
            for &build in &order {
                let output = self.launch(context, rank, build, &params)?;
                let after = context.machine.conditions();
                let not_at_rest = not_at_rest(
                    context.trial,
                    // The machine side's limits of a machine at rest, in force for this run.
                    context.settings.load_limit_percent(),
                    context.settings.thermal_pressure_limit(),
                    &[("before", &before), ("after", &after)],
                );
                launches.push(Launch {
                    rank,
                    build,
                    output,
                    not_at_rest,
                });
                before = after;
                rank += 1;
            }
            // The order of each pair reversed from one pair to the next: a slow drift of the
            // machine favours neither build.
            order.reverse();
        }
        let step = launches
            .iter()
            .filter_map(|l| l.output["result"]["clock_step_ns"].as_f64())
            .reduce(f64::max);
        let read: Vec<Value> = paths
            .iter()
            .map(|path| rules::read_path(&launches, path, step))
            .collect();
        let decision = rules::decide(&read, &launches);
        let cpu = self
            .cpu
            .as_ref()
            .ok_or_else(|| Stop::Failed("the CPU level was not read".into()))?;
        let written: Vec<Value> = launches.iter().map(|l| l.written(&paths)).collect();
        Ok(json!({
            "decision": decision,
            "paths": read,
            "noise_rule": rules::noise_rule(),
            "clock_step_ns": step,
            "bench_commit": self.bench_commit,
            "copies": {
                "made_from": "git archive of the bench's commit, then crates/t3dd_tasks put back from the commit of each build",
                "removed_left_runs": self.removed_left_runs,
            },
            "toolchain": self.toolchain,
            "cpu_level": cpu.written(CPU_READ_IN),
            "build": copies::replay_build(cpu),
            "profile": copies::PROFILE,
            "compiled": self.compiled,
            "launch_order": "the two builds in turn, the reference first, the order of each pair reversed from one pair to the next",
            "launches": written,
            "designed_not_measured_here": designed_not_measured_here(&cpu.arch),
        }))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn conditions(load: u64, thermal: Value, unread: Value) -> Value {
        json!({
            "load_percent": load,
            "thermal_pressure_level": thermal,
            "thermal_pressure_unread": unread,
            "compilers_running": [],
            "benches_or_measured_programs_running": [],
        })
    }

    /// A launch is at rest by the machine side's limits; a pressure the system does not give is
    /// not read and does not count; a compiler running, a load over the limit or a trial do.
    #[test]
    fn a_launch_is_at_rest_by_the_limits_of_the_machine_side() {
        let calm = conditions(50, json!(0), Value::Null);
        assert!(not_at_rest(false, 400, 0, &[("before", &calm), ("after", &calm)]).is_empty());
        let unread = conditions(50, Value::Null, json!("not read on windows"));
        assert!(not_at_rest(false, 400, 0, &[("before", &unread), ("after", &calm)]).is_empty());
        let failed = conditions(50, Value::Null, Value::Null);
        assert_eq!(
            not_at_rest(false, 400, 0, &[("before", &calm), ("after", &failed)]).len(),
            1
        );
        let loaded = conditions(450, json!(0), Value::Null);
        assert_eq!(
            not_at_rest(false, 400, 0, &[("before", &loaded), ("after", &calm)]).len(),
            1
        );
        let mut compiling = calm.clone();
        compiling["compilers_running"] = json!(["1 rustc"]);
        assert_eq!(
            not_at_rest(false, 400, 0, &[("before", &calm), ("after", &compiling)]).len(),
            1
        );
        assert_eq!(
            not_at_rest(true, 400, 0, &[("before", &calm), ("after", &calm)]).len(),
            1
        );
    }

    #[test]
    fn only_another_architecture_is_said_blocked() {
        assert_eq!(designed_not_measured_here("aarch64").len(), 1);
        assert!(designed_not_measured_here("x86_64").is_empty());
    }
}
