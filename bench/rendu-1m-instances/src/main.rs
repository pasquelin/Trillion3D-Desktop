//! The command of the bench `rendu-1m-instances`: what an image of a million instances costs, how
//! that cost follows the instances and the views, and what each fine test of the meshlets gives
//! (README.md of the bench).
//!
//! From the root of the repository, the shaders of a shipped build written and the key of the machine
//! exported first:
//!
//! ```text
//! cargo run -p t3dd_cli -- shader_build run --args '{"profile":"dev"}'
//! eval "$(cargo xtask call dev.test_shaders.generate --result-text shell_exports)"
//! cargo run --locked --manifest-path bench/rendu-1m-instances/Cargo.toml --target-dir target/bench/rendu-1m-instances -- [--trial] [--output <file>]
//! ```
//!
//! The machine side (lock, refusals, pause, wait, conditions, result file) is `bench-runner`'s. This
//! command does what is the bench's own: it reads its settings before anything is built
//! (`settings.rs`), builds the measured program (`timed/`) at the CPU level of the machine, launches
//! it once per case and per run in an order drawn at each round, and reads its figures against the
//! thresholds (`cases.rs`).

mod cases;
// The words both sides write, one file for both.
#[path = "../timed/src/fields.rs"]
mod fields;
mod settings;

use bench_runner::{Bench, Context, SplitMix64, Stop, TimedBuild, TimedProgram};
use serde_json::{Map, Value, json};
use std::path::{Path, PathBuf};
use std::process::ExitCode;

/// The packages whose version the result writes.
const RECORDED_PACKAGES: [&str; 1] = ["serde_json"];

/// The measured program.
const TIMED_BUILD: TimedProgram<'static> =
    bench_runner::timed_program!("timed", &RECORDED_PACKAGES);

/// The folder of the projects the engine opens, one a case, in the raw folder of the run.
const PROJECT_FOLDER: &str = "project";

#[derive(Default)]
struct MillionInstances {
    settings: Option<Value>,
    built: TimedBuild,
}

fn main() -> ExitCode {
    bench_runner::main(&mut MillionInstances::default())
}

/// What this run does not measure, each said and why.
fn not_measured_here() -> Vec<Value> {
    vec![
        bench_runner::case_not_measured(
            "the time of each pass on the card",
            "`gpu.timing.get` gives them, and this bench does not read them yet (#319)",
        ),
        bench_runner::case_not_measured(
            "the image shown in a window",
            "the cadence of a screen would hide the one of the card: no window is opened",
        ),
        bench_runner::case_not_measured(
            "instances that move",
            "the scene is frozen: this bench reads the cost of the elimination and of the drawing",
        ),
    ]
}

/// Writes under `raw` the project of the case `name`, launched with `params`: the shaders of
/// `packages`, a device without a window, the images a new graph may lose, the tests of the meshlets
/// the case asks. Its folder.
fn write_project(raw: &Path, packages: &Path, name: &str, params: &Value) -> Result<PathBuf, Stop> {
    let failed = |error: std::io::Error| Stop::Failed(format!("the project of the scene: {error}"));
    let project = raw.join(PROJECT_FOLDER).join(name);
    let folder = project.join("settings");
    std::fs::create_dir_all(&folder).map_err(failed)?;
    let text = project_text(packages, params);
    std::fs::write(folder.join("project.toml"), text).map_err(failed)?;
    Ok(project)
}

/// The settings of the project whose shaders are in `packages`, for a case of `params`.
fn project_text(packages: &Path, params: &Value) -> String {
    // A string of JSON is a string of TOML.
    let packages = json!(packages.to_string_lossy());
    format!(
        "format = \"t3dd.settings.v1\"\n\n[values]\n\"gpu.headless\" = \"offscreen\"\n\
         \"shader.package.dir\" = {packages}\n\
         \"render_graph.trial.lost_images\" = {}\n\
         \"render.cull.backface_cone\" = {}\n\
         \"render.cull.small_meshlets\" = {}\n",
        params[settings::LOST_IMAGES],
        params[cases::CONE],
        params[cases::SIZE_TEST],
    )
}

impl Bench for MillionInstances {
    bench_runner::bench_identity! {
        default_output: bench_runner::result_file!("P3"),
        programs: &[TIMED_BUILD.program],
    }

    fn settings(&mut self, root: &Path, trial: bool) -> Result<Value, Stop> {
        let read = settings::read(&bench_runner::setting_text, root, trial)?;
        self.settings = Some(read.clone());
        TimedBuild::with_build_environment(read)
    }

    fn build(&mut self, context: &Context) -> Result<(), Stop> {
        self.built.build_at_machine_level(&TIMED_BUILD, context)
    }

    fn run(&mut self, context: &Context) -> Result<Value, Stop> {
        let settings = bench_runner::read_before(&self.settings, bench_runner::THE_SETTINGS)?;
        let packages = settings::packages(&context.root);
        let launches = cases::CASES
            .iter()
            .map(|case| {
                let params = case.params(settings);
                let project = write_project(&context.raw, &packages, case.name, &params)?;
                Ok((params, project))
            })
            .collect::<Result<Vec<_>, Stop>>()?;
        let mut order = SplitMix64::new(settings[settings::SEED].as_u64().unwrap_or_default());
        let mut turns: Vec<usize> = (0..launches.len()).collect();
        let mut runs = vec![Vec::new(); turns.len()];
        for _ in 0..settings[settings::RUNS].as_u64().unwrap_or_default() {
            order.shuffle(&mut turns);
            for &rank in &turns {
                let (params, project) = &launches[rank];
                let mut command =
                    std::process::Command::new(TIMED_BUILD.program_path(&context.root));
                // A shipped game opens the project of its working folder, and refuses one as an argument.
                command
                    .args([bench_runner::PARAMS, &params.to_string()])
                    .current_dir(project);
                let before = context.machine.conditions();
                let read = bench_runner::printed_json(TIMED_BUILD.program, &mut command)?;
                let after = context.machine.conditions();
                let mut run = read["result"].clone();
                run["machine_not_at_rest"] =
                    json!(context.not_at_rest_around(bench_runner::THE_LAUNCH, &before, &after));
                runs[rank].push(run);
            }
        }
        let read: Map<String, Value> = cases::CASES
            .iter()
            .zip(&launches)
            .zip(&runs)
            .map(|((case, (params, _)), runs)| {
                let value = json!({
                    "params": params,
                    "together": cases::together(runs),
                    "runs": runs,
                });
                (case.name.to_owned(), value)
            })
            .collect();
        self.built.result_with(json!({
            "noise_rule": bench_runner::noise_rule_text(),
            "verdict": cases::verdict(&read, settings),
            "cases": read,
            bench_runner::DESIGNED_NOT_MEASURED_HERE: not_measured_here(),
            "conditions_after": context.machine.conditions(),
        }))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use bench_runner::PINNED_RELEASE;
    use bench_runner::test_support::pinned_profile_mismatch;

    /// The measured program is built with the profile of the engine. Fault: a profile changed on one
    /// side, a bench of other code.
    #[test]
    fn the_pinned_profile_is_the_one_of_the_timed_program() {
        let manifest = include_str!("../timed/Cargo.toml");
        assert_eq!(
            pinned_profile_mismatch(manifest, "release", &PINNED_RELEASE),
            None
        );
    }

    /// The project names the shaders by a text TOML reads, opens a device without a window, and has the
    /// tests of its case. Faults: a quote of the path that ends the text; a scene without a card; the
    /// cone given for the size.
    #[test]
    fn the_project_names_the_shaders() {
        let text = project_text(
            Path::new("a \"b\"/release"),
            &json!({
                settings::LOST_IMAGES: 60, cases::CONE: false, cases::SIZE_TEST: true,
            }),
        );
        assert!(text.contains("\"shader.package.dir\" = \"a \\\"b\\\"/release\"\n"));
        assert!(text.contains("\"gpu.headless\" = \"offscreen\"\n"));
        assert!(text.contains("\"render_graph.trial.lost_images\" = 60\n"));
        assert!(text.contains("\"render.cull.backface_cone\" = false\n"));
        assert!(text.contains("\"render.cull.small_meshlets\" = true\n"));
    }
}
