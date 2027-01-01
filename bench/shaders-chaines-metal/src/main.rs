//! The command of the bench `shaders-chaines-metal`: the speed on the card of the programs each
//! way from Slang to Metal gives, the same shaders for each, and the rule that chooses the way of
//! the engine (README.md of the bench).
//!
//! From the root of the repository, the key of the machine exported first:
//!
//! ```text
//! eval "$(cargo xtask call dev.test_shaders.generate --result-text shell_exports)"
//! cargo run --locked --manifest-path bench/shaders-chaines-metal/Cargo.toml --target-dir target/bench/shaders-chaines-metal -- [--trial] [--output <file>]
//! ```
//!
//! The machine side (lock, refusals, pause, wait, conditions, result file) is `bench-runner`'s.
//! This command does what is the bench's own: it reads its settings before anything is built
//! (`settings.rs`), builds the measured program (`timed/`) at the CPU level of the machine, runs
//! it once, every way in it in rounds, and reads its figures against the rule (`rules.rs`).

// The words both sides write, one file for both.
#[path = "../timed/src/fields.rs"]
mod fields;
mod rules;
mod settings;

use bench_runner::{Bench, Context, Stop, TimedBuild, TimedProgram};
use serde_json::{Value, json};
use std::path::Path;
use std::process::ExitCode;

/// The packages whose version the result writes.
const RECORDED_PACKAGES: [&str; 1] = ["serde_json"];

/// The measured program.
const TIMED_BUILD: TimedProgram<'static> =
    bench_runner::timed_program!("timed", &RECORDED_PACKAGES);

/// The folder of the packages, in the raw folder of the run.
const WORK_FOLDER: &str = "packages";

#[derive(Default)]
struct ShaderChains {
    settings: Option<Value>,
    built: TimedBuild,
}

fn main() -> ExitCode {
    bench_runner::main(&mut ShaderChains::default())
}

/// What this run does not measure, each said and why.
fn not_measured_here() -> Vec<Value> {
    vec![
        bench_runner::case_not_measured(
            "the way through DXIL and the converter of Apple",
            "its compiler waits for the decision of the maintainer",
        ),
        bench_runner::case_not_measured(
            &format!(
                "the time of `{}`, the shader that reads a texture",
                fields::COMPILED_CASE
            ),
            "it is compiled only: a way that refuses it is not admitted, and the reading itself \
             is a call of Metal, the same by every way",
        ),
        bench_runner::case_not_measured(
            "the clock of the card",
            "a sample is read by the processor, from the deposit of a submission to its end seen; \
             the result gives beside the time of a submission that computes nearly nothing",
        ),
    ]
}

impl Bench for ShaderChains {
    bench_runner::bench_identity! {
        default_output: bench_runner::result_file!("P3"),
        programs: &[TIMED_BUILD.program],
    }

    fn settings(&mut self, _root: &Path, trial: bool) -> Result<Value, Stop> {
        let read = settings::read(&bench_runner::setting_text, trial)?;
        self.settings = Some(read.clone());
        TimedBuild::with_build_environment(read)
    }

    fn build(&mut self, context: &Context) -> Result<(), Stop> {
        self.built.build_at_machine_level(&TIMED_BUILD, context)
    }

    fn run(&mut self, context: &Context) -> Result<Value, Stop> {
        let settings = bench_runner::read_before(&self.settings, bench_runner::THE_SETTINGS)?;
        let mut params = settings.clone();
        // The paths of this machine: given to the program, never written in the result.
        params[fields::ROOT] = json!(context.root);
        params[fields::WORK] = json!(context.raw.join(WORK_FOLDER));
        let mut command = std::process::Command::new(TIMED_BUILD.program_path(&context.root));
        command.args([bench_runner::PARAMS, &params.to_string()]);
        let read = bench_runner::printed_json(TIMED_BUILD.program, &mut command)?;
        let result = &read["result"];
        let ways = result[fields::WAYS]
            .as_array()
            .ok_or_else(|| Stop::Failed("the measured program gave no way".to_owned()))?;
        let gap = settings[settings::GAP_PERMILLE]
            .as_f64()
            .unwrap_or_default();
        self.built.result_with(json!({
            "noise_rule": bench_runner::noise_rule_text(),
            "verdict": rules::read(ways, gap),
            fields::WAYS: ways,
            fields::EMPTY: result[fields::EMPTY],
            bench_runner::DESIGNED_NOT_MEASURED_HERE: not_measured_here(),
            "conditions_after": context.machine.conditions(),
        }))
    }
}

#[cfg(test)]
mod tests {
    use bench_runner::PINNED_RELEASE;
    use bench_runner::test_support::pinned_profile_mismatch;

    /// The measured program is built with the profile of the engine. Fault: a profile changed on
    /// one side, a bench of other code.
    #[test]
    fn the_pinned_profile_is_the_one_of_the_timed_program() {
        let manifest = include_str!("../timed/Cargo.toml");
        assert_eq!(
            pinned_profile_mismatch(manifest, "release", &PINNED_RELEASE),
            None
        );
    }
}
