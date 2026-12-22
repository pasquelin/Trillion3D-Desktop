//! A host of a unit test: its files in memory, its own, so that nothing of the person running the
//! tests is read or written and no test leaves its storage to another; one host at a time in the
//! process, the hosts sharing the globals of the foundation.

use std::cell::RefCell;
use std::path::PathBuf;
use std::sync::{Arc, Mutex, MutexGuard};

use t3dd_base::sync::MutexThroughPoison;
use t3dd_base::{HostKind, HostProfile};
use t3dd_command::{MemoryStorage, StorageBackend, StorageRoot};
use t3dd_settings::test_support::{project_path, put_text};

use crate::boot::{HostLaunch, ProgramCommands, RunningHost, start_on};
use crate::settings::memory::MemoryPressureSettings;
use crate::test_support::user_fact_arguments;

/// Never two hosts together.
pub(crate) static ONE_AT_A_TIME: Mutex<()> = Mutex::new(());

/// A host of a unit test, alone in the process while it lives. Its fields drop in their order:
/// the host first, the hold on the process last, a test that fails included.
pub(crate) struct TestHost {
    /// The host.
    pub(crate) host: RunningHost,
    /// Its files, which the test may make answer later or fail.
    pub(crate) files: Arc<MemoryStorage>,
    /// The hold on the process.
    _alone: MutexGuard<'static, ()>,
}

thread_local! {
    /// The files of the host the test of this thread starts.
    static FILES: RefCell<Option<Arc<MemoryStorage>>> = const { RefCell::new(None) };
}

/// The storage of the host of the test of this thread, on any roots.
fn files_of_the_test(_roots: Vec<(StorageRoot, PathBuf)>) -> Box<dyn StorageBackend> {
    let files = FILES
        .with(|files| files.borrow().clone())
        .unwrap_or_default();
    Box::new(files)
}

/// A host of the kind `tool` on a project in memory, its three folders of the user given, with
/// `more` arguments; the reading of the pressure off unless `more` turns it on. It waits for
/// the host of another test to end.
pub(crate) fn host(more: &[&str]) -> TestHost {
    host_of(ProgramCommands::NONE, more)
}

/// `host`, whose program adds `program`.
pub(crate) fn host_of(program: ProgramCommands, more: &[&str]) -> TestHost {
    host_started(program, MemoryStorage::new(), more)
}

/// `host`, its project holding `settings`: the path of each file in the project, and its text.
pub(crate) fn host_on_project(settings: &[(&str, &str)], more: &[&str]) -> TestHost {
    host_of_project(ProgramCommands::NONE, settings, more)
}

/// `host_on_project`, whose program adds `program`.
pub(crate) fn host_of_project(
    program: ProgramCommands,
    settings: &[(&str, &str)],
    more: &[&str],
) -> TestHost {
    let files = MemoryStorage::new();
    for (path, text) in settings {
        put_text(&files, &project_path(path), text);
    }
    host_started(program, files, more)
}

/// A host on `files`, whose program adds `program`.
fn host_started(program: ProgramCommands, files: MemoryStorage, more: &[&str]) -> TestHost {
    let alone = ONE_AT_A_TIME.locked();
    let files = Arc::new(files);
    FILES.with(|held| *held.borrow_mut() = Some(Arc::clone(&files)));
    let mut arguments = vec![String::from("--project=/t3dd-test/project")];
    arguments.extend(user_fact_arguments(std::path::Path::new("/t3dd-test")));
    arguments.push(String::from(t3dd_base::joined_text!(
        t3dd_settings::file::SET_FLAG,
        "=",
        MemoryPressureSettings::POLL_INTERVAL_MS_NAME,
        "=0"
    )));
    arguments.extend(more.iter().map(|argument| (*argument).to_owned()));
    let launch = HostLaunch {
        kind: HostKind::Tool,
        profile: HostProfile::Headless,
        arguments,
        sets: &[],
        program,
    };
    match start_on(launch, None, files_of_the_test) {
        Ok(host) => TestHost {
            host,
            files,
            _alone: alone,
        },
        Err(error) => panic!("the host starts: {}", crate::error_text(&error)),
    }
}

/// The state of energy of a machine in its low power mode.
pub(crate) fn saving() -> t3dd_topology::EnergyState {
    t3dd_topology::EnergyState {
        low_power: Some(true),
        ..t3dd_topology::EnergyState::unread("a test")
    }
}

/// The commands of the tests of the stop: two jobs.
#[t3dd_command::command_set]
pub(crate) mod trial_commands {
    use t3dd_command::{
        CommandError, EditCtx, JobCtx, JobStep, NoArgs, NoResult, ObserveCtx, Plan,
    };

    /// Wait for something that never comes, until the job is cancelled.
    #[command(name = "session.trial.wait", effect = observe, phase = background, scope = global,
              example(args = "{}"))]
    fn trial_wait(
        _args: &NoArgs,
        _out: &mut NoResult,
        ctx: &mut JobCtx<'_>,
    ) -> Result<JobStep, CommandError> {
        ctx.sleep();
        Ok(JobStep::Continue)
    }

    /// End at once, the end applied by a lot of service.
    #[command(name = "session.trial.run", effect = persist, phase = background, scope = global,
              applied_at_boundary = trial_run_apply, example(args = "{}"))]
    fn trial_run(
        _args: &NoArgs,
        _out: &mut NoResult,
        _ctx: &mut JobCtx<'_>,
    ) -> Result<JobStep, CommandError> {
        Ok(JobStep::Done)
    }

    fn trial_run_apply(
        _args: &NoArgs,
        _out: &mut NoResult,
        _ctx: &mut EditCtx<'_>,
    ) -> Result<JobStep, CommandError> {
        Ok(JobStep::Done)
    }

    /// What `session.trial.run` would do.
    #[plan]
    fn trial_run_plan(_args: &NoArgs, _ctx: &ObserveCtx<'_>) -> Result<Plan, CommandError> {
        Ok(Plan::default())
    }
}

/// A program that adds the commands of the tests of the stop.
pub(crate) const TRIAL_PROGRAM: ProgramCommands = ProgramCommands {
    sets: &[&trial_commands::SET],
    ..ProgramCommands::NONE
};

/// Starts the job of the command `name` on `commands` and waits, no lot run meanwhile, until it
/// is in `state`.
#[track_caller]
pub(crate) fn trial_job(
    commands: &t3dd_command::Registry,
    name: &str,
    state: t3dd_command::JobState,
) -> t3dd_command::JobId {
    let mut source = t3dd_command::test_support::interface_person();
    let answer = commands
        .call(&mut source, t3dd_command::CallRequest::json(name, "{}"))
        .ready();
    let Some(job) = answer.as_ref().and_then(|envelope| envelope.job) else {
        panic!("{name} starts a job: {answer:?}");
    };
    let reached = t3dd_base::test_support::until_within(
        t3dd_base::test_support::TEST_WAIT_LIMIT,
        t3dd_base::test_support::TEST_PAUSE,
        &mut || commands.job_info(job).map(|info| info.state) == Some(state),
    );
    assert!(reached, "{name}: {:?}", commands.job_info(job));
    job
}

/// How many times `job.finished` told the end of `job`, and the state it is in.
pub(crate) fn end_told(
    heard: &mut t3dd_command::test_support::Heard,
    commands: &t3dd_command::Registry,
    job: t3dd_command::JobId,
) -> (usize, Option<t3dd_command::JobState>) {
    /// Fixed (test): more ends than the tests start jobs.
    const ENDS_READ: usize = 16;
    let word = job.raw().to_word();
    let told = heard.all(commands, ENDS_READ);
    let ends = told
        .iter()
        .filter(|(_, payload)| payload[0] == word)
        .count();
    (ends, commands.job_info(job).map(|info| info.state))
}
