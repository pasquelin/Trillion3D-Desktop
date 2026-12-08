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

use bench_runner::pair::{Fields, Pair, Run};
use bench_runner::{Bench, Context, Stop, VariantOutput};
use copies::{FRAME, TIMED_PROGRAM};
use serde_json::{Map, Value, json};
use settings::{ENCODING_SHAPES, SHAPE_PATHS, Settings};
use std::path::Path;
use std::process::ExitCode;

/// The command that launches the bench from the root of the repository, before its arguments,
/// as the result writes it to be played again: the versions of the lock file, never others.
const LAUNCH: &str = "cargo run --locked --manifest-path bench/gpu-encodage-copies/Cargo.toml --target-dir target/bench/gpu-encodage-copies --";
/// The programs the bench runs and measures, as `ps` names them.
const MEASURED_PROGRAMS: &[&str] = &[TIMED_PROGRAM];

/// The result file: `bench/resultats/P2/gpu-encodage-copies.json` with the defaults; otherwise
/// named after the shapes played and the settings that change the figures
/// (`settings::read`, `variant`).
static OUTPUT: VariantOutput = VariantOutput::new("bench/resultats/P2/gpu-encodage-copies.json");

struct GpuCopies {
    settings: Option<Settings>,
    environment: Map<String, Value>,
    /// The two builds: their copies and their run folder, removed when dropped.
    pair: Pair,
}

impl Default for GpuCopies {
    fn default() -> Self {
        GpuCopies {
            settings: None,
            environment: Map::new(),
            pair: Pair::new(&FRAME),
        }
    }
}

fn main() -> ExitCode {
    bench_runner::main(&mut GpuCopies::default())
}

/// What the design names that this run does not measure (DEC-142, DEC-148), each said and why.
fn designed_not_measured_here() -> Vec<Value> {
    vec![
        json!({
            "case": "the attachments of a render pass (line 1 (c), the reading of `is_ready` of \
                     the bridge)",
            "status": "not measured",
            "why": "the paths encode passes of copies only, as the design names the bench (copies \
                    of buffer and copies of rows); a pass of rendering asks a pipeline and its \
                    shaders, which the bench does not build",
        }),
        json!({
            "case": "the reads of back, the fills and the copies of texture to texture or to \
                     buffer",
            "status": "not measured",
            "why": "the design names two commands for this bench; each other command finds its \
                    resources by the same `named`, `buffer` and `texture` of the realization",
        }),
        json!({
            "case": "an encoding in several parts on the threads of the machine",
            "status": "not measured by default",
            "why": "one part by default, the cost per command without the threads of a machine \
                    (DEC-148); a run sets T3DD_GPU_COPIES_PARTS, named apart",
        }),
        json!({
            "case": "another backend than Metal (Vulkan, D3D12)",
            "status": "not measured",
            "why": "the lines measured are the realization of Metal and its boundary; the other \
                    backends are designed without being measured on this machine (DEC-142)",
        }),
        json!({
            "case": "the latency or the cadence of the display",
            "status": "not measured",
            "why": "a turn of the surface reads the time of the processor in the layer (the calls \
                    of link_update, the acquisition and the present); the cadence of the screen \
                    paces the turns outside every time read",
        }),
    ]
}

impl Bench for GpuCopies {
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
        self.environment = Pair::build_environment()?;
        OUTPUT.name(&s.variant);
        let mut written = s.written();
        written["build_environment"] = json!(self.environment);
        self.settings = Some(s);
        Ok(written)
    }

    fn build(&mut self, context: &Context) -> Result<(), Stop> {
        let s = bench_runner::read_before(&self.settings)?;
        self.pair.build(&context.root, &s.session)
    }

    fn run(&mut self, context: &Context) -> Result<Value, Stop> {
        let s = bench_runner::read_before(&self.settings)?;
        let words = rules::words();
        let run = Run {
            executions: s.executions,
            params: &s.params,
            paths: &s.paths,
            rule: rules::RULE,
            control: &s.control,
            words: &words,
            launch_fields: rules::LAUNCH_FIELDS,
            bench_commit: &s.session.bench_commit,
            noise_rule: rules::noise_rule(),
        };
        let encoding: Vec<&str> = SHAPE_PATHS
            .iter()
            .filter(|(shape, path)| {
                ENCODING_SHAPES.contains(shape) && s.paths.iter().any(|p| p == path)
            })
            .map(|(_, path)| *path)
            .collect();
        let commands = s.commands_per_image;
        self.pair.run(context, &run, &|launches, _| Fields {
            after_paths: vec![(
                "per_command",
                rules::per_command(launches, &encoding, commands),
            )],
            after_builds: vec![("pinned_profile", json!(bench_runner::PINNED_GAME_RELEASE))],
            last: vec![(
                "designed_not_measured_here",
                json!(designed_not_measured_here()),
            )],
            ..Fields::default()
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The command the result writes to be played again is the one the card plays, the
    /// versions of the lock file pinned (`--locked`), with every launch of the card.
    #[test]
    fn the_command_played_again_is_the_card_s_locked_one() {
        assert_eq!(Bench::launch(&GpuCopies::default()), LAUNCH);
        assert!(LAUNCH.starts_with("cargo run --locked "), "{LAUNCH}");
        let card = include_str!("../README.md");
        let played = card.matches("cargo run").count();
        assert!(played > 0);
        assert_eq!(card.matches(LAUNCH).count(), played, "{LAUNCH}");
    }

    /// The shapes and paths the command reads are those the measured program plays.
    #[test]
    fn the_paths_read_are_those_of_the_measured_program() {
        let program = include_str!("../timed/src/setup.rs");
        for (shape, path) in SHAPE_PATHS {
            assert!(program.contains(&format!("\"{shape}\"")), "{shape}");
            assert!(program.contains(&format!("\"{path}\"")), "{path}");
        }
    }
}
