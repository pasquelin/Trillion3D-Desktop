//! The command of the bench `gpu-plan`: the plan of an image of the crate `t3dd_gpu`
//! (`ImageWork::plan`) and the calls of its parts, measured on the crate of a head against that of
//! its reference, and the rule that decides on the figures (README.md of the bench;
//! docs/design/gpu.md, amendment 34, lines 7 and 8).
//!
//! From the root of the repository, the head named:
//!
//! ```text
//! T3DD_GPU_PLAN_HEAD=<revision> cargo run --locked --manifest-path bench/gpu-plan/Cargo.toml --target-dir target/bench/gpu-plan -- [--trial] [--output <file>]
//! ```
//!
//! The machine side (lock, refusals, pause, wait, conditions, result file) is `bench-runner`'s,
//! and so is the frame of the two builds (`bench_runner::pair`): the two copies of the repository
//! where the crate measured alone changes, their builds at the CPU level of the machine and what
//! each was compiled for, the launches in turn with the conditions of the machine around each, the
//! control « A against A », the noise rule and the issues. This command does what is the bench's
//! own: it reads and checks every setting before anything is built (`settings.rs`, the table in
//! README.md); it refuses an environment that would change the build behind its level and
//! profile; it names its crate, its measured program, its pinned profile and the panic strategy a
//! build is described with, if any (`copies.rs`); it reads its paths and says its issues in its
//! words (`rules.rs`). The outputs of the launches go to the raw folder; the result holds what the
//! rule reads.

mod copies;
mod rules;
mod settings;

use bench_runner::pair::{self, Commits, Pair};
use bench_runner::{Bench, Context, Stop, VariantOutput};
use copies::{FRAME, TIMED_PROGRAM};
use serde_json::{Map, Value, json};
use settings::Settings;
use std::path::Path;
use std::process::ExitCode;

/// The command that launches the bench from the root of the repository, before its arguments,
/// as the result writes it to be played again: the versions of the lock file, never others.
const LAUNCH: &str = "cargo run --locked --manifest-path bench/gpu-plan/Cargo.toml --target-dir target/bench/gpu-plan --";
/// The programs the bench runs and measures, as `ps` names them.
const MEASURED_PROGRAMS: &[&str] = &[TIMED_PROGRAM];

/// The result file: `bench/resultats/P2/gpu-plan.json` with the defaults; otherwise named after
/// the shapes played and the settings that change the figures (`settings::variant_parts`).
static OUTPUT: VariantOutput = VariantOutput::new("bench/resultats/P2/gpu-plan.json");

struct GpuPlan {
    settings: Option<Settings>,
    environment: Map<String, Value>,
    /// The two builds: their copies and their run folder, removed when dropped.
    pair: Pair,
}

impl Default for GpuPlan {
    fn default() -> Self {
        GpuPlan {
            settings: None,
            environment: Map::new(),
            pair: Pair::new(&FRAME),
        }
    }
}

fn main() -> ExitCode {
    bench_runner::main(&mut GpuPlan::default())
}

/// Whether the variable `name` would change what the bench builds: a variable of Cargo or of the
/// compiler, or one of the C tools that the build scripts of the engine's dependencies run.
fn changes_the_build(name: &str) -> bool {
    bench_runner::changes_a_build(name) || bench_runner::C_BUILD_VARIABLES.contains(&name)
}

/// What the design names that this run does not measure (DEC-142, DEC-148), each said and why.
fn designed_not_measured_here() -> Vec<Value> {
    vec![
        json!({
            "case": "a kept form chosen",
            "status": "not measured",
            "why": "forms are made at the service point of the module alone, which no public call \
                    of t3dd_gpu reaches outside the module; the bands kept here have their part \
                    and their form asked, never made, and the reads of line 8 are the same \
                    instructions whether the form is chosen or not (README.md)",
        }),
        json!({
            "case": "the plan under a realization of a card",
            "status": "not measured",
            "why": "the plan is the same code above every backend, measured on the reference \
                    backend; a realization changes the parts and the submission, not the plan",
        }),
    ]
}

impl Bench for GpuPlan {
    fn name(&self) -> &'static str {
        FRAME.bench
    }

    fn default_output(&self) -> &'static str {
        OUTPUT.get()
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
        OUTPUT.name(&s.variant);
        let mut written = s.written();
        written["build_environment"] = json!(self.environment);
        self.settings = Some(s);
        Ok(written)
    }

    fn build(&mut self, context: &Context) -> Result<(), Stop> {
        let s = bench_runner::read_before(&self.settings)?;
        let commits = Commits {
            bench: &s.bench_commit,
            head: &s.head.commit,
            reference: &s.reference.commit,
        };
        self.pair.build(&context.root, &s.work, &commits)
    }

    fn run(&mut self, context: &Context) -> Result<Value, Stop> {
        let s = bench_runner::read_before(&self.settings)?;
        let mut params = s.params.clone();
        params["clock_step_changes"] = json!(context.settings.clock_step_changes());
        let paths = &s.paths;
        let launches = self.pair.launches(context, s.executions, &params)?;
        let read: Vec<Value> = paths
            .iter()
            .map(|path| rules::read_path(&launches, path))
            .collect();
        let decision = rules::decide(&read, &launches, &s.control);
        let written: Vec<Value> = launches
            .iter()
            .map(|l| l.written(paths, rules::LAUNCH_FIELDS))
            .collect();
        let mut result = Map::new();
        for (key, value) in [
            ("decision", decision),
            ("paths", json!(read)),
            ("noise_rule", json!(rules::noise_rule())),
            ("clock_step_ns", json!(pair::largest_step(&launches))),
            ("bench_commit", json!(s.bench_commit)),
        ] {
            result.insert(key.to_owned(), value);
        }
        // `copies`, `toolchain`, `cpu_level`, `build`, `profile`, `compiled`, `launch_order`.
        self.pair.write(&mut result)?;
        for (key, value) in [
            ("pinned_profile", json!(bench_runner::PINNED_RELEASE)),
            ("launches", json!(written)),
            (
                "designed_not_measured_here",
                json!(designed_not_measured_here()),
            ),
        ] {
            result.insert(key.to_owned(), value);
        }
        Ok(Value::Object(result))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The command the result writes to be played again is the one the card plays, the
    /// versions of the lock file pinned (`--locked`), with every launch of the card.
    #[test]
    fn the_command_played_again_is_the_card_s_locked_one() {
        assert_eq!(Bench::launch(&GpuPlan::default()), LAUNCH);
        assert!(LAUNCH.starts_with("cargo run --locked "), "{LAUNCH}");
        let card = include_str!("../README.md");
        let played = card.matches("cargo run").count();
        assert!(played > 0);
        assert_eq!(card.matches(LAUNCH).count(), played, "{LAUNCH}");
    }

    /// The paths the command reads are those the measured program prints.
    #[test]
    fn the_paths_read_are_those_of_the_measured_program() {
        let program = include_str!("../timed/src/image.rs");
        for shape in settings::SHAPE_NAMES {
            assert!(program.contains(&format!("=> \"{shape}\"")), "{shape}");
        }
        for stage in settings::STAGES {
            assert!(program.contains(&format!("path(\"{stage}\"")), "{stage}");
        }
    }
}
