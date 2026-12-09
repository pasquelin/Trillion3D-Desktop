//! The command of the bench `ordonnanceur`: a part of the scheduler — the fire of a timer, the wait
//! of the conductor on its inbox, a batch of a node of fine grain, a burst taken from a global
//! shelf, a task posted then taken back, the end of a task of the reserve (`parts.rs`) — measured
//! on the crate `t3dd_tasks` of a head against that of its reference, and the rule that decides on
//! the figures (README.md of the bench; docs/design/ordonnanceur.md, amendment 34, points 30 and
//! 34; amendment 40 points 5 and 6; amendment 43 point 3).
//!
//! From the root of the repository, the head named:
//!
//! ```text
//! T3DD_ORDONNANCEUR_HEAD=<revision> cargo run --locked --manifest-path bench/ordonnanceur/Cargo.toml --target-dir target/bench/ordonnanceur -- [--trial] [--output <file>]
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
mod parts;
mod rules;
mod settings;

use bench_runner::pair::{Fields, PairCommand, Rules};
use bench_runner::{Bench, Context, Stop, VariantOutput};
use copies::{FRAME, TIMED_PROGRAM};
use parts::Part;
use serde_json::{Value, json};
use std::path::Path;
use std::process::ExitCode;

/// The command that launches the bench from the root of the repository, before its arguments,
/// as the result writes it to be played again: the versions of the lock file, never others.
const LAUNCH: &str = "cargo run --locked --manifest-path bench/ordonnanceur/Cargo.toml --target-dir target/bench/ordonnanceur --";
/// The programs the bench runs and measures, as `ps` names them.
const MEASURED_PROGRAMS: &[&str] = &[TIMED_PROGRAM];

/// The result file of each part, in the order of `Part::ALL`: its published file with the
/// defaults (`bench/resultats/P1/ordonnanceur-tir.json` for `fire`); otherwise named after the
/// paths played and the settings that change the figures (`settings::variant_parts`).
static OUTPUTS: [VariantOutput; Part::ALL.len()] = [
    VariantOutput::new(Part::Fire.published()),
    VariantOutput::new(Part::Bound.published()),
    VariantOutput::new(Part::Grain.published()),
    VariantOutput::new(Part::Steal.published()),
    VariantOutput::new(Part::Retake.published()),
    VariantOutput::new(Part::TaskEnd.published()),
];

/// The result file of the part `part`.
fn result_file_of(part: Part) -> &'static VariantOutput {
    match part {
        Part::Fire => &OUTPUTS[0],
        Part::Bound => &OUTPUTS[1],
        Part::Grain => &OUTPUTS[2],
        Part::Steal => &OUTPUTS[3],
        Part::Retake => &OUTPUTS[4],
        Part::TaskEnd => &OUTPUTS[5],
    }
}

struct Ordonnanceur {
    /// The settings read and the two builds, the frame's.
    command: PairCommand,
    /// The part played, read with the settings.
    part: Option<Part>,
}

impl Default for Ordonnanceur {
    fn default() -> Self {
        Ordonnanceur {
            command: PairCommand::new(&FRAME),
            part: None,
        }
    }
}

fn main() -> ExitCode {
    bench_runner::main(&mut Ordonnanceur::default())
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

impl Bench for Ordonnanceur {
    fn name(&self) -> &'static str {
        FRAME.bench
    }

    fn default_output(&self) -> &'static str {
        result_file_of(self.part.unwrap_or(Part::DEFAULT)).get()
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
        let read = settings::read(root, trial)?;
        self.part = Some(read.part);
        self.command
            .settings(read.common, result_file_of(read.part))
    }

    fn build(&mut self, context: &Context) -> Result<(), Stop> {
        self.command.build(&context.root)
    }

    fn run(&mut self, context: &Context) -> Result<Value, Stop> {
        let part = bench_runner::read_before(&self.part)?.to_owned();
        let paths: &[String] = self.command.read().map_or(&[], |s| s.paths.as_slice());
        let rules = Rules {
            rule: rules::RULE,
            words: rules::words(part),
            launch_fields: rules::LAUNCH_FIELDS,
            noise_rule: rules::noise_rule(),
        };
        let pairs = part.contrasts(paths);
        self.command.run(context, &rules, &|launches, cpu| Fields {
            after_decision: vec![("part", json!(part.name()))],
            after_paths: vec![("contrasts", json!(rules::contrasts(&pairs, launches)))],
            after_builds: vec![("scheduler_config", rules::scheduler_configs(launches))],
            last: vec![(
                "designed_not_measured_here",
                json!(designed_not_measured_here(&cpu.arch, part)),
            )],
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
