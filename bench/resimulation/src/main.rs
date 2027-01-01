//! The command of the bench `resimulation`: what a track pays to go back and play its steps again
//! (README.md of the bench;
//! docs/specs/P1-coeur-du-moteur/002-boucle-d-image/011-plan-de-tests-et-mesures.md, « rafales,
//! mesurées »).
//!
//! From the root of the repository:
//!
//! ```text
//! cargo run --locked --manifest-path bench/resimulation/Cargo.toml --target-dir target/bench/resimulation -- [--trial] [--output <file>]
//! ```
//!
//! The machine side (lock, refusals, pause, wait, conditions, result file) is `bench-runner`'s.
//! This command reads and checks every setting before anything is built (`settings.rs`), builds the
//! measured program (`timed/`) once at the CPU level of the machine, runs it, and reads its figures
//! against the rule (`rules.rs`).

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

/// The result file: its published name with the defaults, another with another load.
static OUTPUT: VariantOutput = VariantOutput::new(bench_runner::result_file!("P1"));

#[derive(Default)]
struct Resimulation {
    settings: Option<Settings>,
    built: TimedBuild,
}

fn main() -> ExitCode {
    bench_runner::main(&mut Resimulation::default())
}

impl Bench for Resimulation {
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
            &mut TIMED_BUILD.part_command(&context.root, fields::BURSTS, &settings.params()),
        )?;
        let result = &read["result"];
        self.built.result_with(json!({
            "bursts": {
                "result": result,
                "rules": rules::read(result, &settings),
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
