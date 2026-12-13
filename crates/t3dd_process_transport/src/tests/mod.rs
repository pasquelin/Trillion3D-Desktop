//! The tests of the transport (docs/design/core.md, amendment 74, point 16). They go through a real
//! registry (`t3dd_command`, options `federation` and `test-support`): the provider is declared by
//! `provider_declaration`, its answers and its progress read from the registry; the program of the
//! provider is this test binary, launched again in a role (`roles`). The states awaited are
//! conditions (a file written, a lock let go by a process that ended), never durations.

mod bounds;
mod calls;
mod lines;
pub(crate) mod probe;
mod review;
mod roles;
mod tree;
#[cfg(unix)]
mod wait;

use core::num::NonZeroU32;
use core::sync::atomic::{AtomicU32, AtomicU64, Ordering};
use std::fs::{self, File, TryLockError};
use std::path::{Path, PathBuf};
use std::sync::{Arc, Condvar, Mutex, MutexGuard};
use std::thread;
use std::time::{Duration, Instant};

use t3dd_command::test_support::{HeldJobs, KeptAnswers, TEST_LISTENER, answered_now};
use t3dd_command::{
    AuthorKind, CORE_SET, CallOrigin, CallRequest, CallSource, CommandSettingsValues, Envelope,
    FEDERATION_SET, Grants, HostFacts, JobId, Registry, RegistryBuilder, ServiceWaker, Status,
};

use crate::{CallSettings, LaunchDescription, LaunchSource, locked, provider_declaration};
use probe::Probe;

// The allocator that counts every allocation of the process (`reading_a_line_allocates_nothing`).
t3dd_alloc::install_counting_allocator!();

/// What a test gives back: an error fails it, with its text.
pub(crate) type Outcome<T = ()> = Result<T, Box<dyn std::error::Error>>;

/// Fixed (test): the longest a test waits for a state before it fails.
pub(crate) const TEST_WAIT_LIMIT: Duration = Duration::from_secs(60);

/// Fixed (test): the pause of a test that looks again at a state of the system.
pub(crate) const STATE_LOOK: Duration = Duration::from_millis(5);

/// Fixed (test): how long a test looks whether something that must not happen happens.
pub(crate) const QUIET_LOOK: Duration = Duration::from_millis(300);

/// Fixed (test): the domains of the provider of the tests.
const DEV: &[&str] = &["dev"];

/// Fixed (test): the arguments of `command.provider.enable` for the provider of the tests.
const DEV_PROVIDER: &str = r#"{"provider":"dev"}"#;

/// Fixed (test): the setting of the deadline the provider of the tests names.
pub(crate) const CALL_WAIT_SETTING: &str = "trial.call_wait_ms";

/// Fixed (test): the deadline of a call of the tests, long beside any launch.
const CALL_WAIT: Duration = Duration::from_secs(120);

/// Fixed (test): the end of the error stream kept by the tests.
const ERROR_TAIL_BYTES: u32 = 4_096;

/// Fixed (test): the pause before a frozen child is looked at again, in the tests.
const STOPPED_LOOK: Duration = Duration::from_millis(10);

/// Fixed (test): the capacity of the queue of the tests.
const QUEUE_CAPACITY: NonZeroU32 = not_nil(64);

/// Fixed (test): the longest event line of the tests.
const EVENT_LINE_BYTES: NonZeroU32 = not_nil(4_096);

/// `value`, not nil; the least not nil for 0.
const fn not_nil(value: u32) -> NonZeroU32 {
    match NonZeroU32::new(value) {
        Some(value) => value,
        None => NonZeroU32::MIN,
    }
}

/// The trials made so far by this process: the folder of each.
static TRIALS: AtomicU64 = AtomicU64::new(0);

/// What the provider of a trial says of its launch and of its calls, changed by the test.
pub(crate) struct TrialLaunch {
    /// The description, or why there is none.
    pub(crate) description: Result<LaunchDescription, String>,
    /// The settings of a call.
    pub(crate) settings: CallSettings,
    /// The readings of the description.
    pub(crate) describes: u64,
    /// The next reading of the settings by the waiting thread panics, as the code of a host may.
    pub(crate) panic_in_wait: bool,
}

/// The source of the launch of a trial.
struct TrialSource(Arc<Mutex<TrialLaunch>>);

impl LaunchSource for TrialSource {
    fn describe(&self) -> Result<LaunchDescription, String> {
        let mut launch = locked(&self.0);
        launch.describes += 1;
        launch.description.clone()
    }

    fn call_settings(&self) -> CallSettings {
        let mut launch = locked(&self.0);
        if launch.panic_in_wait && thread::current().name() == Some("provider-wait") {
            launch.panic_in_wait = false;
            drop(launch);
            panic!("the settings of a call panic in the waiting thread, as a test asks");
        }
        launch.settings
    }
}

/// The wake of the service of a trial: a count, and a condition the test waits on.
#[derive(Default)]
pub(crate) struct TrialWake {
    count: Mutex<u64>,
    woken: Condvar,
}

impl TrialWake {
    /// One wake more, told to every waiter.
    pub(crate) fn wake(&self) {
        *locked(&self.count) += 1;
        self.woken.notify_all();
    }

    /// The wakes so far.
    fn count(&self) -> u64 {
        *locked(&self.count)
    }

    /// Waits for a wake past `seen`, until `deadline`: whether one came.
    fn wait_past(&self, seen: u64, deadline: Instant) -> bool {
        let mut count = locked(&self.count);
        while *count == seen {
            let left = deadline.saturating_duration_since(Instant::now());
            if left.is_zero() {
                return false;
            }
            count = self
                .woken
                .wait_timeout(count, left)
                .map_or_else(|poisoned| poisoned.into_inner().0, |(count, _)| count);
        }
        true
    }
}

/// The wake the registry holds.
struct WakeOf(Arc<TrialWake>);

impl ServiceWaker for WakeOf {
    fn wake(&self) {
        self.0.wake();
    }
}

/// The folder of a trial, removed with it.
pub(crate) struct TrialDir(pub(crate) PathBuf);

impl TrialDir {
    /// A folder of its own under the temporary folder of the system.
    fn made() -> Outcome<Self> {
        let path = std::env::temp_dir()
            .join("t3dd-transport-trials")
            .join(format!(
                "{}-{}",
                std::process::id(),
                TRIALS.fetch_add(1, Ordering::Relaxed)
            ));
        fs::create_dir_all(&path)?;
        Ok(Self(path))
    }
}

impl Drop for TrialDir {
    fn drop(&mut self) {
        let _removed = fs::remove_dir_all(&self.0);
        // The folder of the trials, once the last trial of every process left it.
        if let Some(trials) = self.0.parent() {
            let _emptied = fs::remove_dir(trials);
        }
    }
}

/// A trial: a registry with the federation, the provider `dev` served by a transport whose
/// program is this test binary in the variant of the trial.
pub(crate) struct Trial {
    /// The registry, which holds the transport: let go first.
    pub(crate) registry: Registry,
    /// The jobs of the registry, stepped by the test.
    pub(crate) jobs: Arc<HeldJobs>,
    /// The wake of the service.
    wake: Arc<TrialWake>,
    /// What the threads of the transport did.
    pub(crate) probe: Arc<Probe>,
    /// What the provider says of its launch, changed by the test.
    pub(crate) launch: Arc<Mutex<TrialLaunch>>,
    /// The answers taken out and not asked for yet.
    answers: KeptAnswers,
    /// The folder of the trial, removed last.
    pub(crate) dir: TrialDir,
}

impl Trial {
    /// A trial of the variant `variant` of the provider, on the settings of the commands of the
    /// tests.
    pub(crate) fn of(variant: &str) -> Outcome<Self> {
        Self::with(variant, t3dd_command::test_support::test_command_settings())
    }

    /// A trial of the variant `variant`, on the settings of the commands `values`.
    pub(crate) fn with(variant: &str, values: CommandSettingsValues) -> Outcome<Self> {
        let dir = TrialDir::made()?;
        let mut builder = RegistryBuilder::new(&[], &values, HostFacts::for_tests());
        builder.add_set(&CORE_SET)?;
        builder.add_set(&FEDERATION_SET)?;
        let registry = builder.freeze()?;
        let jobs = Arc::new(HeldJobs::default());
        registry.set_runner(Box::new(Arc::clone(&jobs)));
        let wake = Arc::new(TrialWake::default());
        let launch = Arc::new(Mutex::new(TrialLaunch {
            description: Ok(description(variant, &dir.0)?),
            settings: CallSettings {
                call_wait: CALL_WAIT,
                call_wait_setting: CALL_WAIT_SETTING,
                error_tail_bytes: ERROR_TAIL_BYTES,
                stopped_look: STOPPED_LOOK,
            },
            describes: 0,
            panic_in_wait: false,
        }));
        let declared = provider_declaration(
            "dev",
            DEV,
            Box::new(TrialSource(Arc::clone(&launch))),
            Box::new(WakeOf(Arc::clone(&wake))),
        );
        let probe = Probe::last().ok_or("the transport made no probe")?;
        registry.declare_provider(declared)?;
        Ok(Self {
            registry,
            jobs,
            wake,
            probe,
            launch,
            answers: KeptAnswers::default(),
            dir,
        })
    }

    /// The folder of the trial.
    pub(crate) fn dir(&self) -> &Path {
        &self.dir.0
    }

    /// What the provider says of its launch, locked for a change.
    pub(crate) fn launch(&self) -> MutexGuard<'_, TrialLaunch> {
        locked(&self.launch)
    }

    /// Calls `name` with `args` as a person at a terminal ([`person`]): the envelope given at once,
    /// its job stepped once (a federated call is handed to the transport).
    pub(crate) fn ask(&mut self, name: &str, args: &str) -> Outcome<Box<Envelope>> {
        let envelope = answered_now(&self.registry, &mut person(), CallRequest::json(name, args))?;
        self.jobs.run_once(&self.registry);
        Ok(envelope)
    }

    /// Reads the catalogue of the provider: the final answer of `command.provider.enable`.
    pub(crate) fn enable(&mut self) -> Outcome<Box<Envelope>> {
        let pending = self.ask("command.provider.enable", DEV_PROVIDER)?;
        if pending.status != Status::Pending {
            return Ok(pending);
        }
        self.answer(&pending)
    }

    /// Reads the catalogue, which must be inscribed.
    pub(crate) fn enabled(&mut self) -> Outcome {
        let answer = self.enable()?;
        if answer.status == Status::Failed {
            return Err(format!("the provider is not enabled: {answer:?}").into());
        }
        Ok(())
    }

    /// Disables the provider: its transport closed, every call it holds stopped.
    pub(crate) fn disable(&mut self) -> Outcome {
        let disabled = self.ask("command.provider.disable", DEV_PROVIDER)?;
        if disabled.status == Status::Pending {
            self.answer(&disabled)?;
        }
        Ok(())
    }

    /// Calls `dev.trial.run` in the role `role`, the process named `name`: its `pending`.
    pub(crate) fn call(&mut self, role: &str, name: &str) -> Outcome<Box<Envelope>> {
        let args = roles::args_of(role, &self.dir.0, name);
        let pending = self.ask(roles::TRIAL_COMMAND, &args)?;
        if pending.status != Status::Pending {
            return Err(format!("the call answered at once: {pending:?}").into());
        }
        Ok(pending)
    }

    /// Serves the answers of the provider until the final answer of `pending` comes.
    pub(crate) fn answer(&mut self, pending: &Envelope) -> Outcome<Box<Envelope>> {
        let deadline = Instant::now() + TEST_WAIT_LIMIT;
        loop {
            let seen = self.wake.count();
            self.serve();
            if let Some(answer) = self.answers.take_final(&self.registry, pending.invocation) {
                return Ok(answer);
            }
            if !self.wake.wait_past(seen, deadline) {
                return Err("no answer came before the limit of the test".into());
            }
        }
    }

    /// Takes the answers of the provider up: the pass of service, then the steps of the jobs.
    pub(crate) fn serve(&self) {
        self.registry.service_providers();
        self.jobs.run_once(&self.registry);
    }

    /// Waits for a wake of the service past `seen`: whether one came before the limit.
    pub(crate) fn wait_wake(&self, seen: u64) -> bool {
        self.wake.wait_past(seen, Instant::now() + TEST_WAIT_LIMIT)
    }

    /// The wakes of the service so far.
    pub(crate) fn wakes(&self) -> u64 {
        self.wake.count()
    }

    /// The detail `key` of the error of `envelope`: its text, or its JSON when it is no text.
    pub(crate) fn detail(&self, envelope: &Envelope, key: &str) -> String {
        let json = t3dd_command::test_support::envelope_json(&self.registry, envelope);
        let detail = &json["error"]["details"][key];
        detail
            .as_str()
            .map_or_else(|| detail.to_string(), str::to_owned)
    }

    /// Cancels the job of `pending`.
    pub(crate) fn cancel(&self, pending: &Envelope) -> Outcome {
        let job: JobId = pending.job.ok_or("no job")?;
        self.registry.cancel_job(job)?;
        Ok(())
    }

    /// Waits until the process `name` of the trial is ready.
    pub(crate) fn ready(&self, name: &str) -> Outcome {
        let ready = self.dir.0.join(format!("{name}.ready"));
        wait_until(&format!("{name} is ready"), || ready.exists())
    }

    /// Waits until the process `name` of the trial ended: its lock let go.
    pub(crate) fn ended(&self, name: &str) -> Outcome {
        let lock = self.dir.0.join(format!("{name}.lock"));
        wait_until(&format!("{name} ended"), || !holds(&lock))
    }

    /// Whether the process `name` of the trial lives: its lock held.
    pub(crate) fn lives(&self, name: &str) -> bool {
        holds(&self.dir.0.join(format!("{name}.lock")))
    }

    /// The number of the process `name` of the trial.
    #[cfg(unix)]
    pub(crate) fn number(&self, name: &str) -> Outcome<i32> {
        Ok(fs::read_to_string(self.dir.0.join(format!("{name}.pid")))?
            .trim()
            .parse()?)
    }
}

/// The sources of the calls made so far by this process, counted down below the number of the
/// listener of the tests, never among those the registry gives (`take_source_number`, from 1 up).
static SOURCES: AtomicU32 = AtomicU32::new(0);

/// A person at a terminal of the machine, every class and `admin` granted, who has seen the
/// catalogue of today (a source made now), under a number of its own: the invocations of two
/// calls never meet, and an answer is never taken for another's.
fn person() -> CallSource {
    CallSource::new(
        TEST_LISTENER
            .number
            .saturating_sub(1)
            .saturating_sub(SOURCES.fetch_add(1, Ordering::Relaxed)),
        CallOrigin::Local,
        Grants::NONE.grant_all().grant_admin(),
        (AuthorKind::Person, 0),
        true,
    )
}

/// The description of the launch of the variant `variant` in `dir`: this test binary.
pub(crate) fn description(variant: &str, dir: &Path) -> Outcome<LaunchDescription> {
    Ok(LaunchDescription {
        program: std::env::current_exe()?,
        folder: dir.to_path_buf(),
        lead: roles::lead(variant),
        queue_capacity: QUEUE_CAPACITY,
        event_line_bytes: EVENT_LINE_BYTES,
    })
}

/// Whether a process holds the lock `lock`.
fn holds(lock: &Path) -> bool {
    File::open(lock).is_ok_and(|file| matches!(file.try_lock(), Err(TryLockError::WouldBlock)))
}

/// Waits until `holds` says the state `what` came, at most the limit of the tests.
pub(crate) fn wait_until(what: &str, mut holds: impl FnMut() -> bool) -> Outcome {
    let since = Instant::now();
    while !holds() {
        if since.elapsed() > TEST_WAIT_LIMIT {
            return Err(format!("{what}: not before the limit of the test").into());
        }
        thread::sleep(STATE_LOOK);
    }
    Ok(())
}
