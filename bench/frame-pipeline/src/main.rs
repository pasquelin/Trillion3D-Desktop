//! The command of the bench `frame-pipeline`: what the conductor of the frame loop pays for a graph
//! replaced while it runs (README.md of the bench;
//! docs/specs/P1-coeur-du-moteur/002-boucle-d-image/008-api-publique.md, F1.11 and F1.15).
//!
//! From the root of the repository:
//!
//! ```text
//! cargo run --locked --manifest-path bench/frame-pipeline/Cargo.toml --target-dir target/bench/frame-pipeline -- [--trial] [--output <file>]
//! ```
//!
//! The machine side (lock, refusals, pause, wait, conditions, result file) is `bench-runner`'s.
//! This command reads and checks every setting before anything is built (`settings.rs`), builds the
//! measured program (`timed/`) once at the CPU level of the machine, runs it, and reads its figures
//! against the rules (`rules.rs`).

// The names both sides write, one file for both.
#[path = "../timed/src/fields.rs"]
mod fields;
mod rules;
mod settings;

use bench_runner::{Bench, Context, Stop, TimedBuild, TimedProgram, VariantOutput};
use serde_json::{Value, json};
use settings::Settings;
use std::path::Path;
use std::process::ExitCode;

/// The measured program, its folders and the packages its result records.
const TIMED_BUILD: TimedProgram<'static> =
    bench_runner::timed_program!("timed", &["crossbeam-deque", "crossbeam-queue"]);

/// The result file: its published name with the defaults, another with other graphs.
static OUTPUT: VariantOutput = VariantOutput::new(bench_runner::result_file!("P1"));

#[derive(Default)]
struct FramePipeline {
    settings: Option<Settings>,
    built: TimedBuild,
}

fn main() -> ExitCode {
    bench_runner::main(&mut FramePipeline::default())
}

impl Bench for FramePipeline {
    bench_runner::bench_identity! {
        variant_output: OUTPUT,
        programs: &[TIMED_BUILD.program],
    }

    fn settings(&mut self, _root: &Path, trial: bool) -> Result<Value, Stop> {
        let settings = settings::read(trial)?;
        OUTPUT.name(&settings.variant());
        self.settings = Some(settings);
        TimedBuild::with_build_environment(settings.written())
    }

    fn build(&mut self, context: &Context) -> Result<(), Stop> {
        self.built.build_at_machine_level(&TIMED_BUILD, context)
    }

    fn run(&mut self, context: &Context) -> Result<Value, Stop> {
        let settings = bench_runner::read_before(&self.settings, bench_runner::THE_SETTINGS)?;
        let read = bench_runner::printed_json(
            TIMED_BUILD.program,
            &mut TIMED_BUILD.part_command(
                &context.root,
                fields::GRAPH_REPLACED,
                &settings.params(),
            ),
        )?;
        let result = &read["result"];
        self.built.result_with(json!({
            "graph_replaced": {
                "result": result,
                "rules": rules::read(result, settings.exchange_most_ns),
                "conditions_after": context.machine.conditions(),
            },
        }))
    }
}

#[cfg(test)]
mod tests {
    use bench_runner::PINNED_RELEASE;
    use bench_runner::test_support::pinned_profile_mismatch;

    #[test]
    fn the_pinned_profile_is_the_one_of_the_measured_program() {
        let manifest = include_str!("../timed/Cargo.toml");
        assert_eq!(
            pinned_profile_mismatch(manifest, "release", &PINNED_RELEASE),
            None
        );
    }
}
