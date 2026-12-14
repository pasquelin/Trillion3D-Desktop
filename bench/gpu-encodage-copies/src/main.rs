//! The command of the bench `gpu-encodage-copies`: the encoding of copies on Metal, where each
//! resource a command names is found by its tables (`MetalDevice::named`, docs/design/gpu.md
//! amendment 34, line 1), and a turn of a surface on a window, its acquisition and its present,
//! where the times of presentation are taken (line 2 (c)); measured on the crates of a head
//! against those of its reference, and the rule that decides on the figures (README.md of the
//! bench).
//!
//! From the root of the repository, the head named:
//!
//! ```text
//! T3DD_GPU_COPIES_HEAD=<revision> cargo run --locked --manifest-path bench/gpu-encodage-copies/Cargo.toml --target-dir target/bench/gpu-encodage-copies -- [--trial] [--output <file>]
//! ```
//!
//! The machine side (lock, refusals, pause, wait, conditions, result file) is `bench-runner`'s,
//! and so is the frame of the two builds (`bench_runner::pair`): the two copies of the repository
//! where the crates measured alone change, their builds at the CPU level of the machine and what
//! each was compiled for, the launches in turn with the conditions of the machine around each, the
//! control « A against A », the noise rule and the issues. This command does what is the bench's
//! own: it reads and checks every setting before anything is built (`settings.rs`, the table in
//! README.md); it refuses an environment that would change the build behind its level and
//! profile; it names its crates, its measured program, its pinned profile and the panic strategy a
//! build is described with (`copies.rs`); it reads its paths, gives the encoding per command and
//! says its issues in its words (`rules.rs`). The outputs of the launches go to the raw folder;
//! the result holds what the rule reads.

mod copies;
mod rules;
mod settings;
// The names both sides write, one file for both.
#[path = "../timed/src/fields.rs"]
mod fields;

use bench_runner::pair::{Fields, PairCommand, Rules};
use bench_runner::{Bench, Context, Stop, VariantOutput};
use copies::{FRAME, TIMED_PROGRAM};
use serde_json::{Value, json};
use settings::{ENCODING_SHAPES, SHAPE_PATHS};
use std::path::Path;
use std::process::ExitCode;

/// The result file: `bench/resultats/P2/gpu-encodage-copies.json` with the defaults; otherwise
/// named after the shapes played and the settings that change the figures
/// (`settings::read`, `variant`).
static OUTPUT: VariantOutput = VariantOutput::new(bench_runner::result_file!("P2"));

struct GpuCopies {
    /// The settings read and the two builds, the frame's.
    command: PairCommand,
    /// The commands of an image of an encoding shape, read with the settings.
    commands_per_image: u64,
}

impl Default for GpuCopies {
    fn default() -> Self {
        GpuCopies {
            command: PairCommand::new(&FRAME),
            commands_per_image: 0,
        }
    }
}

fn main() -> ExitCode {
    bench_runner::main(&mut GpuCopies::default())
}

/// What the design names that this run does not measure (DEC-142, DEC-148), each said and why.
fn designed_not_measured_here() -> Vec<Value> {
    // Not measured by default only: a run that sets its setting measures it.
    let mut parts = bench_runner::case_not_measured(
        "an encoding in several parts on the threads of the machine",
        &format!(
            "one part by default, the cost per command without the threads of a machine \
             (DEC-148); a run sets {}, named apart",
            settings::PARTS
        ),
    );
    parts["status"] = json!("not measured by default");
    vec![
        bench_runner::case_not_measured(
            "the attachments of a render pass (line 1 (c), the reading of `is_ready` of \
                     the bridge)",
            "the paths encode passes of copies only, as the design names the bench (copies \
                    of buffer and copies of rows); a pass of rendering asks a pipeline and its \
                    shaders, which the bench does not build",
        ),
        bench_runner::case_not_measured(
            "the reads of back, the fills and the copies of texture to texture or to \
                     buffer",
            "the design names two commands for this bench; each other command finds its \
                    resources by the same `named`, `buffer` and `texture` of the realization",
        ),
        parts,
        bench_runner::case_not_measured(
            "another backend than Metal (Vulkan, D3D12)",
            "the lines measured are the realization of Metal and its boundary; the other \
                    backends are designed without being measured on this machine (DEC-142)",
        ),
        bench_runner::case_not_measured(
            "the latency or the cadence of the display",
            "a turn of the surface reads the time of the processor in the layer (the calls \
                    of link_update, the acquisition and the present); the cadence of the screen \
                    paces the turns outside every time read",
        ),
    ]
}

impl Bench for GpuCopies {
    bench_runner::bench_identity! {
        default_output: OUTPUT.get(),
        programs: &[TIMED_PROGRAM],
    }

    fn settings(&mut self, root: &Path, trial: bool) -> Result<Value, Stop> {
        let read = settings::read(root, trial)?;
        self.commands_per_image = read.commands_per_image;
        self.command.settings(read.common, &OUTPUT)
    }

    fn build(&mut self, context: &Context) -> Result<(), Stop> {
        self.command.build(&context.root)
    }

    fn run(&mut self, context: &Context) -> Result<Value, Stop> {
        let paths: &[String] = self.command.read().map_or(&[], |s| s.paths.as_slice());
        let encoding: Vec<&str> = SHAPE_PATHS
            .iter()
            .filter(|(shape, path)| {
                ENCODING_SHAPES.contains(shape) && paths.iter().any(|p| p == path)
            })
            .map(|(_, path)| *path)
            .collect();
        let commands = self.commands_per_image;
        let rules = Rules {
            rule: rules::RULE,
            words: rules::words(),
            launch_fields: rules::LAUNCH_FIELDS,
            noise_rule: rules::noise_rule(),
        };
        self.command.run(context, &rules, &|launches, _| Fields {
            after_paths: vec![(
                "per_command",
                rules::per_command(launches, &encoding, commands),
            )],
            after_builds: vec![("pinned_profile", json!(bench_runner::PINNED_GAME_RELEASE))],
            last: vec![(
                bench_runner::DESIGNED_NOT_MEASURED_HERE,
                json!(designed_not_measured_here()),
            )],
            ..Fields::default()
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The shapes and paths the command reads are those the measured program plays.
    #[test]
    fn the_paths_read_are_those_of_the_measured_program() {
        let program = include_str!("../timed/src/setup.rs");
        // Written in the program, or taken from the file both share.
        let read = |name: &str| {
            program.contains(&format!("\"{name}\""))
                || program.contains(&format!(
                    "fields::{}",
                    name.replace('-', "_").to_uppercase()
                ))
        };
        for (shape, path) in SHAPE_PATHS {
            assert!(read(shape), "{shape}");
            assert!(read(path), "{path}");
        }
    }
}
