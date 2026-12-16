//! The part of the command of a bench of two builds that every such bench plays the same way,
//! written once (README.md, « Le cadre à deux bâtis »): the settings the frame reads kept, the
//! environment of the builds read and written with them, the result file named after the
//! variant; the two builds; the run of the measure. A bench gives its settings as read
//! ([`PairSettings`]), its rule ([`Rules`]) and its own fields ([`super::Fields`]), and keeps of
//! its `impl Bench` only its names and those three calls.

use serde_json::{Value, json};
use std::path::Path;

use super::{Control, Fields, Launch, Pair, Run, Session, TickRule, Words, noise_rule};
use crate::{Context, CpuLevel, Stop, THE_SETTINGS, VariantOutput, read_before};

/// The settings of a run that the frame uses, as a bench read them.
pub struct PairSettings {
    /// The bench's commit, the head, the reference and the work folder.
    pub session: Session,
    /// The launches of each build.
    pub executions: u64,
    /// The paths played, in the order the measured program plays them.
    pub paths: Vec<String>,
    /// The control of the session: this run, or the one a measure read.
    pub control: Control,
    /// What each launch of the measured program is given (`--params`), but the changes of the
    /// clock, which the machine side reads.
    pub params: Value,
    /// The result file's name beyond the published one (`variant_parts`).
    pub variant: Vec<String>,
    /// The settings as the result writes them.
    pub written: Value,
}

/// The rule of a bench: how the step of a path is read, its words, the fields each launch writes
/// of each path, what the text of its rule says of its own.
pub struct Rules {
    /// How the step of a path is read.
    pub rule: TickRule,
    /// The words of its issues.
    pub words: Words,
    /// What each launch writes of each path ([`Launch::written`]).
    pub launch_fields: &'static [&'static str],
    /// What the bench's rule says of its own (how the step of a path is given), which the noise
    /// rule as the result writes it holds between the common text and the reading of the two
    /// builds ([`noise_rule`]).
    pub own_rule: &'static str,
}

/// The command of a bench of two builds: its settings once read, and its two builds.
pub struct PairCommand {
    settings: Option<PairSettings>,
    pair: Pair,
}

impl PairCommand {
    /// The command of the bench of `frame`, nothing read yet.
    pub fn new(frame: &'static super::Frame) -> PairCommand {
        PairCommand {
            settings: None,
            pair: Pair::new(frame),
        }
    }

    /// Keeps the settings `read`, names the result file `output` after their variant, and gives
    /// them as the result writes them, with the environment of the builds, read once before the
    /// lock and refused when it would change the build (`Pair::build_environment`).
    ///
    /// # Errors
    ///
    /// The environment refused.
    pub fn settings(
        &mut self,
        mut read: PairSettings,
        output: &VariantOutput,
    ) -> Result<Value, Stop> {
        let environment = Pair::build_environment()?;
        output.name(&read.variant);
        // Taken: the command keeps what the frame uses, and the result writes this.
        let mut written = core::mem::take(&mut read.written);
        written["build_environment"] = json!(environment);
        self.settings = Some(read);
        Ok(written)
    }

    /// The settings kept, once read.
    pub fn read(&self) -> Option<&PairSettings> {
        self.settings.as_ref()
    }

    /// Makes and builds the two copies of the session read (`Pair::build`).
    ///
    /// # Errors
    ///
    /// The settings not read, or what `Pair::build` refused.
    pub fn build(&mut self, root: &Path) -> Result<(), Stop> {
        let s = read_before(&self.settings, THE_SETTINGS)?;
        self.pair.build(root, &s.session)
    }

    /// Runs the measure of the session read by `rules` (`Pair::run`), the bench adding `own`.
    ///
    /// # Errors
    ///
    /// The settings not read, or what `Pair::run` refused.
    pub fn run(
        &self,
        context: &Context,
        rules: &Rules,
        own: &dyn Fn(&[Launch], &CpuLevel) -> Fields,
    ) -> Result<Value, Stop> {
        let s = read_before(&self.settings, THE_SETTINGS)?;
        let run = Run {
            executions: s.executions,
            params: &s.params,
            paths: &s.paths,
            rule: rules.rule,
            control: &s.control,
            words: &rules.words,
            launch_fields: rules.launch_fields,
            bench_commit: &s.session.bench_commit,
            noise_rule: noise_rule(rules.own_rule),
        };
        self.pair.run(context, &run, own)
    }
}
