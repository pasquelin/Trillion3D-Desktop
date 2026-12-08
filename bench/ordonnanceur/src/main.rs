//! The command of the bench `ordonnanceur`: a part of the scheduler — the fire of a timer, the wait
//! of the conductor on its inbox, a batch of a node of fine grain, a burst taken from a global
//! shelf, a task posted then taken back (`parts.rs`) — measured on the crate `t3dd_tasks` of a head
//! against that of its reference, and the rule that decides on the figures (README.md of the
//! bench; docs/design/ordonnanceur.md, amendment 34, point 30; amendment 40 points 5 and 6;
//! amendment 43 point 3).
//!
//! From the root of the repository, the head named:
//!
//! ```text
//! T3DD_ORDONNANCEUR_HEAD=<revision> cargo run --locked --manifest-path bench/ordonnanceur/Cargo.toml --target-dir target/bench/ordonnanceur -- [--trial] [--output <file>]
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
mod parts;
mod rules;
mod settings;

use bench_runner::{
    Bench, Context, CpuLevel, RunFolder, Stop, VariantOutput, machine_cpu, output_of, text_in,
};
use copies::{Build, TIMED_PROGRAM, WorkCopy};
use parts::Part;
use rules::Launch;
use serde_json::{Map, Value, json};
use settings::Settings;
use std::path::Path;
use std::process::{Command, ExitCode};

/// The command that launches the bench from the root of the repository, before its arguments,
/// as the result writes it to be played again: the versions of the lock file, never others.
const LAUNCH: &str = "cargo run --locked --manifest-path bench/ordonnanceur/Cargo.toml --target-dir target/bench/ordonnanceur --";
/// The programs the bench runs and measures, as `ps` names them.
const MEASURED_PROGRAMS: &[&str] = &[TIMED_PROGRAM];
/// Where the CPU level of the builds is read, written in the result with it.
const CPU_READ_IN: &str =
    "the folder of the measured program in the copy of the reference (its toolchain)";
/// The name of the run folder in the bench's own folder: this, then the number of the process.
const RUN_PREFIX: &str = "run-";
/// The file that marks a run folder of this bench: only such a folder is removed as left over.
const RUN_MARKER: &str = ".ordonnanceur-run";

/// The result file of each part, in the order of `Part::ALL`: its published file with the
/// defaults (`bench/resultats/P1/ordonnanceur-tir.json` for `fire`); otherwise named after the
/// paths played and the settings that change the figures (`settings::variant_parts`).
static OUTPUTS: [VariantOutput; Part::ALL.len()] = [
    VariantOutput::new(Part::Fire.published()),
    VariantOutput::new(Part::Bound.published()),
    VariantOutput::new(Part::Grain.published()),
    VariantOutput::new(Part::Steal.published()),
    VariantOutput::new(Part::Retake.published()),
];

/// The result file of the part `part`.
fn result_file_of(part: Part) -> &'static VariantOutput {
    match part {
        Part::Fire => &OUTPUTS[0],
        Part::Bound => &OUTPUTS[1],
        Part::Grain => &OUTPUTS[2],
        Part::Steal => &OUTPUTS[3],
        Part::Retake => &OUTPUTS[4],
    }
}

#[derive(Default)]
struct Ordonnanceur {
    settings: Option<Settings>,
    environment: Map<String, Value>,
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

/// The machines the design names that this run does not measure (DEC-142, DEC-148), each said
/// blocked here and why. `arch` is that of the machine read, so that the same bench run on one
/// of them leaves it out.
fn designed_not_measured_here(arch: &str, part: Part) -> Vec<Value> {
    let mut blocked = Vec::new();
    if arch != "x86_64" {
        blocked.push(json!({
            "machine": "x86-64",
            "status": "blocked here",
            "why": "not this machine's architecture; the same bench, run on an x86-64 machine, \
                    measures it (docs/design/ordonnanceur.md, amendment 34, point 31)",
        }));
    }
    if let Some(why) = part.not_measured() {
        blocked.push(json!({
            "case": part.name(),
            "status": "not measured",
            "why": why,
        }));
    }
    blocked
}

impl Ordonnanceur {
    fn read_settings(&self) -> Result<&Settings, Stop> {
        bench_runner::read_before(&self.settings)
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
        bench_runner::json_of(&format!("launch {rank}"), &printed)
    }
}

impl Bench for Ordonnanceur {
    fn name(&self) -> &'static str {
        rules::BENCH
    }

    fn default_output(&self) -> &'static str {
        let part = self.settings.as_ref().map_or(Part::DEFAULT, |s| s.part);
        result_file_of(part).get()
    }

    fn launch(&self) -> &'static str {
        LAUNCH
    }

    fn manifest_dir(&self) -> &'static str {
        env!("CARGO_MANIFEST_DIR")
    }

    fn programs(&self) -> &'static [&'static str] {
        MEASURED_PROGRAMS
    }

    fn settings(&mut self, root: &Path, trial: bool) -> Result<Value, Stop> {
        let s = settings::read(root, trial)?;
        self.environment = bench_runner::build_environment_or_stop(
            changes_the_build,
            bench_runner::situates_a_build,
            "the build behind the bench's level and profile",
        )?;
        result_file_of(s.part).name(&s.variant);
        let mut written = s.written();
        written["build_environment"] = json!(self.environment);
        self.settings = Some(s);
        Ok(written)
    }

    fn build(&mut self, context: &Context) -> Result<(), Stop> {
        let root = &context.root;
        let s = self.read_settings()?;
        let (work, head, reference, bench_commit) = (
            s.work.clone(),
            s.head.clone(),
            s.reference.clone(),
            s.bench_commit.clone(),
        );
        // Read again under the machine's lock, which the envelope's commit is read under.
        settings::still_the_bench_commit(&bench_commit, &settings::bench_commit(root)?)?;
        // The run folder in the bench's own folder: marked, removed at the end whatever happens;
        // the run folders an interrupted run left, removed first.
        let (folder, removed) =
            RunFolder::make_marked(&work, RUN_PREFIX, RUN_MARKER, rules::BENCH)?;
        let run = folder.path().to_path_buf();
        self.removed_left_runs = removed;
        self.run_folder = Some(folder);
        for &build in Build::BOTH {
            let commit = match build {
                Build::Reference => &reference.commit,
                Build::Head => &head.commit,
            };
            eprintln!(
                "ordonnanceur: the copy of the {}, {TIMED_PROGRAM} at {} and {} at {commit}",
                build.name(),
                bench_commit,
                copies::TASKS_CRATE
            );
            let copy = copies::make(root, &bench_commit, build, commit, run.join(build.name()))?;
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
            let compiled = bench_runner::json_of("--describe", &described)?;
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
        let mut params = s.params.clone();
        params["clock_step_changes"] = json!(context.settings.clock_step_changes());
        let paths = &s.paths;
        let mut launches = Vec::new();
        let mut order = Build::BOTH.to_vec();
        let mut before = context.machine.conditions();
        let mut rank = 0;
        for _ in 0..s.executions {
            for &build in &order {
                let output = self.launch(context, rank, build, &params)?;
                let after = context.machine.conditions();
                let not_at_rest = context.not_at_rest_around("the launch", &before, &after);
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
            .map(|path| rules::read_path(&launches, path))
            .collect();
        let decision = rules::decide(s.part, &read, &launches, &s.control);
        let contrasts = rules::contrasts(&s.part.contrasts(paths), &launches);
        let cpu = self
            .cpu
            .as_ref()
            .ok_or_else(|| Stop::Failed("the CPU level was not read".into()))?;
        let written: Vec<Value> = launches.iter().map(|l| l.written(paths)).collect();
        Ok(json!({
            "decision": decision,
            "part": s.part.name(),
            "paths": read,
            "contrasts": contrasts,
            "noise_rule": rules::noise_rule(),
            "clock_step_ns": step,
            "bench_commit": s.bench_commit,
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
            "scheduler_config": rules::scheduler_configs(&launches),
            "launches": written,
            "designed_not_measured_here": designed_not_measured_here(&cpu.arch, s.part),
        }))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The command the result writes to be played again is the one the card plays, the
    /// versions of the lock file pinned (`--locked`), with every launch of the card.
    #[test]
    fn the_command_played_again_is_the_card_s_locked_one() {
        assert_eq!(Bench::launch(&Ordonnanceur::default()), LAUNCH);
        assert!(LAUNCH.starts_with("cargo run --locked "), "{LAUNCH}");
        let card = include_str!("../README.md");
        let played = card.matches("cargo run").count();
        assert_eq!(card.matches(LAUNCH).count(), played, "{LAUNCH}");
    }

    /// Each part has its result file, the published one of the part with the defaults.
    #[test]
    fn each_part_has_its_result_file() {
        for part in Part::ALL {
            assert_eq!(result_file_of(part).get(), part.published());
        }
    }

    #[test]
    fn only_another_architecture_is_said_blocked() {
        assert_eq!(designed_not_measured_here("aarch64", Part::Fire).len(), 1);
        assert!(designed_not_measured_here("x86_64", Part::Fire).is_empty());
        // The rule of the last batches on is said not measured for grain.
        assert_eq!(designed_not_measured_here("x86_64", Part::Grain).len(), 1);
    }
}
