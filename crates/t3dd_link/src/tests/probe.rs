//! The module `probe` of the tests: a call whose answer comes later, from a job the test steps
//! itself; a call whose answer has the length the test asks; a call whose answer cannot be
//! written; a call that waits for a person; a game action, queued for the boundary of its track.

use std::collections::VecDeque;
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::{Arc, Mutex, PoisonError};

use t3dd_base::{HostKind, HostSet, KnownModule, ModuleName};
use t3dd_command::{
    BackgroundRunner, CommandSettingsValues, JobId, JobPoll, JobTask, Registry, RegistryBuilder,
    SpawnRefused, command_args, command_result, command_set,
};

use t3dd_settings::commands::{SETTING_COMMANDS, SettingsCatalog};

use super::command_settings;
use t3dd_command::test_support::test_host;

/// The arguments of the calls of `probe`.
#[command_args]
#[reflect(name = "probe.args", default)]
#[derive(Clone, Copy, Debug, Default, PartialEq)]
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

/// What the call of `probe` whose answer cannot be written gives back.
#[command_result]
#[reflect(name = "probe.number", default)]
#[derive(Clone, Debug, Default, PartialEq)]
pub struct ProbeNumber {
    /// A text of the length asked, written before the number.
    pub text: String,
    /// A number that is not finite: it has no text in JSON.
    pub value: f64,
}

/// The module `probe`.
#[command_set(module = "probe")]
pub mod commands {
    use t3dd_command::{
        CommandError, DestroyCtx, JobCtx, JobStep, NoResult, ObserveCtx, Plan, PlayCtx,
    };

    use super::{ProbeArgs, ProbeNumber, ProbeText, text_of};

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

    /// Give back a text of the length asked, then a number that is not finite, from a job the
    /// test steps.
    #[command(name = "probe.number.run", effect = observe, phase = background,
              example(args = r#"{"bytes": 1}"#))]
    fn not_finite(
        args: &ProbeArgs,
        result: &mut ProbeNumber,
        _ctx: &mut JobCtx<'_>,
    ) -> Result<JobStep, CommandError> {
        result.text = text_of(args.bytes);
        result.value = f64::NAN;
        Ok(JobStep::Done)
    }

    /// Remove nothing, as a command that waits for a person.
    #[command(name = "probe.text.remove", effect = destroy,
              example(args = r#"{"bytes": 1}"#))]
    fn remove(_args: &ProbeArgs, _ctx: &mut DestroyCtx<'_>) -> Result<NoResult, CommandError> {
        Ok(NoResult::default())
    }

    /// What `probe.text.remove` would change: nothing.
    #[plan]
    fn remove_plan(_args: &ProbeArgs, _ctx: &ObserveCtx<'_>) -> Result<Plan, CommandError> {
        Ok(Plan::default())
    }

    /// Do nothing, as a game action queued for the boundary of its track.
    #[command(name = "probe.step.run", play = input, alloc_free,
              example(args = r#"{"bytes": 1}"#))]
    fn step(_args: ProbeArgs, _ctx: &mut PlayCtx<'_>) -> Result<NoResult, CommandError> {
        Ok(NoResult::default())
    }

    /// What `probe.step.run` would change: nothing.
    #[plan]
    fn step_plan(_args: &ProbeArgs, _ctx: &ObserveCtx<'_>) -> Result<Plan, CommandError> {
        Ok(Plan::default())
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
        self.given.load(Ordering::Acquire)
    }

    /// The job held first, when one is.
    pub(super) fn first(&self) -> Option<JobId> {
        self.held
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .front()
            .map(JobTask::id)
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
        // Held before it is counted: a test that sees it given, on another thread, finds it to
        // step.
        self.0
            .held
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .push_back(job);
        self.0.given.fetch_add(1, Ordering::Release);
        Ok(())
    }
}

/// A registry of the foundation and of `probe`, its jobs held for the test.
pub(super) fn registry() -> Result<(Arc<Registry>, Arc<HeldJobs>), Box<dyn std::error::Error>> {
    registry_with(&command_settings())
}

/// [`registry`], with the settings of the commands `settings`.
pub(super) fn registry_with(
    settings: &CommandSettingsValues,
) -> Result<(Arc<Registry>, Arc<HeldJobs>), Box<dyn std::error::Error>> {
    registry_built(settings, |_| Ok(()))
}

/// [`registry`], with the commands `setting.*` over `catalog`, the catalogue of the settings of
/// the host, published as the facade publishes it.
pub(super) fn registry_of_settings(
    catalog: SettingsCatalog,
) -> Result<(Arc<Registry>, Arc<HeldJobs>), Box<dyn std::error::Error>> {
    registry_built(&command_settings(), |builder| {
        builder.add_set(&SETTING_COMMANDS)?;
        builder.publish(Box::new(catalog))?;
        Ok(())
    })
}

/// A registry of the foundation, of `probe` and of what `more` adds, with `settings`, its jobs
/// held for the test.
fn registry_built(
    settings: &CommandSettingsValues,
    more: impl FnOnce(&mut RegistryBuilder) -> Result<(), Box<dyn std::error::Error>>,
) -> Result<(Arc<Registry>, Arc<HeldJobs>), Box<dyn std::error::Error>> {
    let mut builder = RegistryBuilder::new(DIRECTORY, settings, test_host());
    builder.add_set(&t3dd_command::CORE_SET)?;
    builder.add_set(&commands::SET)?;
    more(&mut builder)?;
    let registry = Arc::new(builder.freeze()?);
    let jobs = Arc::new(HeldJobs::default());
    if !registry.set_runner(Box::new(SharedJobs(Arc::clone(&jobs)))) {
        return Err("the registry of the test has a runner already".into());
    }
    Ok((registry, jobs))
}
