//! The module `probe` of the tests: a call whose answer comes later, from a job the test steps
//! itself, and a call whose answer has the length the test asks.

use std::collections::VecDeque;
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::{Arc, Mutex, PoisonError};

use t3dd_base::{HostKind, HostSet, KnownModule, ModuleName};
use t3dd_command::{
    BackgroundRunner, JobPoll, JobTask, Registry, RegistryBuilder, SpawnRefused, command_args,
    command_result, command_set,
};

use super::{command_settings, host};

/// The arguments of the calls of `probe`.
#[command_args]
#[reflect(name = "probe.args", default)]
#[derive(Clone, Debug, Default, PartialEq)]
pub struct ProbeArgs {
    /// The length of the text given back.
    pub bytes: u32,
}

/// What the calls of `probe` give back.
#[command_result]
#[reflect(name = "probe.text", default)]
#[derive(Clone, Debug, Default, PartialEq)]
pub struct ProbeText {
    /// A text of the length asked.
    pub text: String,
}

/// The module `probe`.
#[command_set(module = "probe")]
pub mod commands {
    use t3dd_command::{CommandError, JobCtx, JobStep, ObserveCtx};

    use super::{ProbeArgs, ProbeText, text_of};

    /// Give back a text of the length asked, at once.
    #[command(name = "probe.text.get", effect = observe, phase = immediate,
              example(args = r#"{"bytes": 1}"#))]
    fn now(args: &ProbeArgs, _ctx: &ObserveCtx<'_>) -> Result<ProbeText, CommandError> {
        Ok(ProbeText {
            text: text_of(args.bytes),
        })
    }

    /// Give back a text of the length asked, from a job the test steps.
    #[command(name = "probe.text.run", effect = observe, phase = background,
              example(args = r#"{"bytes": 1}"#))]
    fn later(
        args: &ProbeArgs,
        result: &mut ProbeText,
        _ctx: &mut JobCtx<'_>,
    ) -> Result<JobStep, CommandError> {
        result.text = text_of(args.bytes);
        Ok(JobStep::Done)
    }
}

/// The letter a text of the tests is made of.
const LETTER: char = 'a';

/// A text of `bytes` letters.
fn text_of(bytes: u32) -> String {
    core::iter::repeat_n(LETTER, usize::try_from(bytes).unwrap_or(0)).collect()
}

/// The modules the registry of the tests knows.
static DIRECTORY: &[KnownModule] = &[KnownModule {
    name: ModuleName("probe"),
    extra_domains: &[],
    hosts: HostSet::of(&HostKind::ALL),
}];

/// The runner of the jobs of the tests: it keeps each job for the test to step, and counts the
/// jobs it was given — each one a call applied.
#[derive(Default)]
pub(super) struct HeldJobs {
    held: Mutex<VecDeque<JobTask>>,
    given: AtomicUsize,
}

impl HeldJobs {
    /// The jobs given so far.
    pub(super) fn given(&self) -> usize {
        self.given.load(Ordering::Relaxed)
    }

    /// Steps every job held to its end; their envelopes go to the outbound queue.
    pub(super) fn finish(&self, registry: &Registry) {
        let mut held =
            std::mem::take(&mut *self.held.lock().unwrap_or_else(PoisonError::into_inner));
        while let Some(task) = held.pop_front() {
            if let JobPoll::Continue(task) = registry.step_job(task) {
                held.push_back(task);
            }
        }
    }
}

/// The runner the registry holds, sharing the jobs with the test.
struct SharedJobs(Arc<HeldJobs>);

impl BackgroundRunner for SharedJobs {
    fn spawn(&self, job: JobTask) -> Result<(), Box<SpawnRefused>> {
        self.0.given.fetch_add(1, Ordering::Relaxed);
        self.0
            .held
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .push_back(job);
        Ok(())
    }
}

/// A registry of the foundation and of `probe`, its jobs held for the test.
pub(super) fn registry() -> Result<(Arc<Registry>, Arc<HeldJobs>), Box<dyn std::error::Error>> {
    let mut builder = RegistryBuilder::new(DIRECTORY, &command_settings(), host());
    builder.add_set(&t3dd_command::CORE_SET)?;
    builder.add_set(&commands::SET)?;
    let registry = Arc::new(builder.freeze()?);
    let jobs = Arc::new(HeldJobs::default());
    if !registry.set_runner(Box::new(SharedJobs(Arc::clone(&jobs)))) {
        return Err("the registry of the test has a runner already".into());
    }
    Ok((registry, jobs))
}
