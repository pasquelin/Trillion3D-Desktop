//! The tests of the transport
//! (`docs/specs/P1-coeur-du-moteur/001-socle-du-moteur-et-reglages/023-core-transport-par-processus.md`
//! point 16). They go through a real registry (`t3dd_command`, options `federation` and
//! `test-support`): the provider is declared by `provider_declaration`, its answers and its
//! progress read from the registry; the program of the provider is this test binary, launched again
//! in a role (`roles`). The states awaited are conditions (a file written, a lock let go by a
//! process that ended), never durations. The tests of the one-shot launches (`runs`, option `runs`)
//! take the same roles and the same aids; those of the search in the path (`path_search`) need no
//! option. Each file of tests carries its option.

#[cfg(feature = "provider")]
mod bounds;
#[cfg(feature = "provider")]
mod calls;
#[cfg(all(unix, feature = "held"))]
mod held;
#[cfg(feature = "provider")]
mod lines;
mod path_search;
#[cfg(feature = "provider")]
pub(crate) mod probe;
#[cfg(feature = "provider")]
mod review;
#[cfg(any(feature = "provider", feature = "runs"))]
mod roles;
#[cfg(all(feature = "runs", any(unix, windows)))]
pub(crate) mod runs;
#[cfg(feature = "provider")]
mod tree;
#[cfg(all(unix, feature = "provider"))]
mod wait;

#[cfg(feature = "provider")]
use core::num::NonZeroU32;
#[cfg(feature = "provider")]
use core::sync::atomic::AtomicU32;
use core::sync::atomic::{AtomicU64, Ordering};
#[cfg(any(feature = "provider", feature = "runs"))]
use std::ffi::OsString;
use std::fs;
#[cfg(any(feature = "provider", feature = "runs"))]
use std::fs::{File, TryLockError};
#[cfg(any(feature = "provider", feature = "runs"))]
use std::path::Path;
use std::path::PathBuf;
#[cfg(any(feature = "provider", feature = "runs"))]
use std::process::{Command, Stdio};
#[cfg(feature = "provider")]
use std::sync::MutexGuard;
#[cfg(any(feature = "provider", feature = "runs"))]
use std::sync::{Arc, Condvar, Mutex};
#[cfg(any(feature = "provider", feature = "runs", all(unix, feature = "held")))]
use std::thread;
#[cfg(any(feature = "provider", feature = "runs", all(unix, feature = "held")))]
use std::time::Duration;
#[cfg(any(feature = "provider", feature = "runs", all(unix, feature = "held")))]
use std::time::Instant;

#[cfg(any(feature = "provider", feature = "runs"))]
use t3dd_base::sync::{CondvarThroughPoison, MutexThroughPoison};
#[cfg(any(feature = "provider", feature = "runs"))]
use t3dd_command::ServiceWaker;
#[cfg(any(feature = "provider", feature = "runs"))]
use t3dd_command::grammar::{ARGS_OPTION, CALL_ENTRY};
#[cfg(feature = "provider")]
use t3dd_command::test_support::{Heard, HeldJobs, KeptAnswers, TEST_LISTENER, answered_now};
#[cfg(feature = "provider")]
use t3dd_command::{
    AuthorKind, CORE_SET, CallOrigin, CallRequest, CallSource, CommandSettingsValues, Envelope,
    FEDERATION_SET, Grants, HostFacts, JobId, Registry, RegistryBuilder, Status,
};

#[cfg(feature = "provider")]
use crate::{CallSettings, LaunchDescription, LaunchSource, provider_declaration};
#[cfg(feature = "provider")]
use probe::Probe;

// The allocator that counts every allocation of the process (`reading_a_line_allocates_nothing`).
t3dd_alloc::install_counting_allocator!();

/// What a test gives back: an error fails it, with its text.
pub(crate) type Outcome<T = ()> = Result<T, Box<dyn std::error::Error>>;

#[cfg(any(feature = "provider", feature = "runs", all(unix, feature = "held")))]
/// Fixed (test): the longest a test waits for a state before it fails.
pub(crate) const TEST_WAIT_LIMIT: Duration = Duration::from_secs(60);

#[cfg(any(feature = "provider", feature = "runs", all(unix, feature = "held")))]
/// Fixed (test): the pause of a test that looks again at a state of the system.
pub(crate) const STATE_LOOK: Duration = Duration::from_millis(5);

#[cfg(feature = "provider")]
/// Fixed (test): how long a test looks whether something that must not happen happens.
pub(crate) const QUIET_LOOK: Duration = Duration::from_millis(300);

#[cfg(feature = "provider")]
/// Fixed (test): the domains of the provider of the tests.
const DEV: &[&str] = &["dev"];

#[cfg(feature = "provider")]
/// Fixed (test): the arguments of `command.provider.enable` for the provider of the tests.
const DEV_PROVIDER: &str = r#"{"provider":"dev"}"#;

#[cfg(feature = "provider")]
/// Fixed (test): the setting of the deadline the provider of the tests names.
pub(crate) const CALL_WAIT_SETTING: &str = "trial.call_wait_ms";

#[cfg(feature = "provider")]
/// Fixed (test): the deadline of a call of the tests, long beside any launch.
const CALL_WAIT: Duration = Duration::from_secs(120);

#[cfg(feature = "provider")]
/// Fixed (test): the end of the error stream kept by the tests.
const ERROR_TAIL_BYTES: u32 = 4_096;

#[cfg(feature = "provider")]
/// Fixed (test): the pause before a frozen child is looked at again, in the tests.
const STOPPED_LOOK: Duration = Duration::from_millis(10);

#[cfg(feature = "provider")]
/// Fixed (test): the capacity of the queue of the tests.
const QUEUE_CAPACITY: NonZeroU32 = not_nil(64);

#[cfg(feature = "provider")]
/// Fixed (test): the longest event line of the tests.
const EVENT_LINE_BYTES: NonZeroU32 = not_nil(4_096);

#[cfg(feature = "provider")]
/// `value`, not nil; the least not nil for 0.
const fn not_nil(value: u32) -> NonZeroU32 {
    match NonZeroU32::new(value) {
        Some(value) => value,
        None => NonZeroU32::MIN,
    }
}

/// The trials made so far by this process: the folder of each.
static TRIALS: AtomicU64 = AtomicU64::new(0);

#[cfg(feature = "provider")]
/// What the provider of a trial says of its launch and of its calls, changed by the test.
pub(crate) struct TrialLaunch {
    /// The description, or why there is none.
    pub(crate) description: Result<LaunchDescription, String>,
    /// The settings of a call.
    pub(crate) settings: CallSettings,
    /// The readings of the description.
    pub(crate) describes: u64,
}

#[cfg(feature = "provider")]
/// The source of the launch of a trial.
struct TrialSource(Arc<Mutex<TrialLaunch>>);

#[cfg(feature = "provider")]
impl LaunchSource for TrialSource {
    fn describe(&self) -> Result<LaunchDescription, String> {
        let mut launch = self.0.locked();
        launch.describes += 1;
        launch.description.clone()
    }

    fn call_settings(&self) -> CallSettings {
        self.0.locked().settings
    }
}

#[cfg(any(feature = "provider", feature = "runs"))]
/// The wake of the service of a trial: a count, and a condition the test waits on.
#[derive(Default)]
pub(crate) struct TrialWake {
    count: Mutex<u64>,
    woken: Condvar,
}

#[cfg(any(feature = "provider", feature = "runs"))]
impl TrialWake {
    /// One wake more, told to every waiter.
    pub(crate) fn wake(&self) {
        *self.count.locked() += 1;
        self.woken.notify_all();
    }

    /// The wakes so far.
    fn count(&self) -> u64 {
        *self.count.locked()
    }

    /// Waits for a wake past `seen`, until `deadline`: whether one came.
    fn wait_past(&self, seen: u64, deadline: Instant) -> bool {
        let mut count = self.count.locked();
        while *count == seen {
            let left = deadline.saturating_duration_since(Instant::now());
            if left.is_zero() {
                return false;
            }
            count = self.woken.wait_timeout_locked(count, left).0;
        }
        true
    }
}

#[cfg(any(feature = "provider", feature = "runs"))]
/// The wake the registry holds.
struct WakeOf(Arc<TrialWake>);

#[cfg(any(feature = "provider", feature = "runs"))]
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

#[cfg(any(feature = "provider", feature = "runs"))]
impl TrialDir {
    /// Waits until the process `name` of the trial is ready.
    pub(crate) fn ready(&self, name: &str) -> Outcome {
        let ready = self.0.join(format!("{name}.ready"));
        wait_until(&format!("{name} is ready"), || ready.exists())
    }

    /// Waits until the process `name` of the trial ended: its lock let go.
    pub(crate) fn ended(&self, name: &str) -> Outcome {
        let lock = self.0.join(format!("{name}.lock"));
        wait_until(&format!("{name} ended"), || !holds(&lock))
    }

    /// Whether the process `name` of the trial lives: its lock held.
    pub(crate) fn lives(&self, name: &str) -> bool {
        holds(&self.0.join(format!("{name}.lock")))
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

#[cfg(feature = "provider")]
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

#[cfg(feature = "provider")]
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
        self.launch.locked()
    }

    /// Changes the description of the launch with `change`; why there is none, if none.
    /// `change` runs while the launch is locked: it must not lock it again (a `change` that
    /// calls [`Self::launch`] or `change_description` would wait for ever).
    pub(crate) fn change_description(
        &self,
        change: impl FnOnce(&mut LaunchDescription),
    ) -> Outcome {
        change(
            self.launch()
                .description
                .as_mut()
                .map_err(|reason| reason.clone())?,
        );
        Ok(())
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

    /// The catalogue read, then `dev.trial.run` called in the role `role`, the process named
    /// `child`, the `job.progress` events heard from before the call: what hears them, and the
    /// `pending` of the call.
    pub(crate) fn heard_call(&mut self, role: &str) -> Outcome<(Heard, Box<Envelope>)> {
        self.enabled()?;
        let heard = Heard::of(&self.registry, &["job.progress"])?;
        let pending = self.call(role, "child")?;
        Ok((heard, pending))
    }

    /// The stages of the `job.progress` events heard for `pending` since the last reading.
    pub(crate) fn stages(&self, heard: &mut Heard, pending: &Envelope) -> Outcome<Vec<(u64, u64)>> {
        let job = pending.job.ok_or("no job")?.raw().to_word();
        Ok(heard
            .since(&self.registry, 64)
            .into_iter()
            .filter(|(_, words)| words[0] == job)
            .map(|(_, words)| (words[1], words[2]))
            .collect())
    }

    /// The final answer of `pending`, which must be done, its answers served: the stages heard
    /// for it since the last reading.
    #[track_caller]
    pub(crate) fn done_stages(
        &mut self,
        heard: &mut Heard,
        pending: &Envelope,
    ) -> Outcome<Vec<(u64, u64)>> {
        let done = self.answer(pending)?;
        assert_eq!(done.status, Status::Done, "{done:?}");
        self.serve();
        self.stages(heard, pending)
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

    /// The number of the process `name` of the trial.
    #[cfg(unix)]
    pub(crate) fn number(&self, name: &str) -> Outcome<i32> {
        Ok(fs::read_to_string(self.dir.0.join(format!("{name}.pid")))?
            .trim()
            .parse()?)
    }
}

#[cfg(feature = "provider")]
/// The sources of the calls made so far by this process, counted down below the number of the
/// listener of the tests, never among those the registry gives (`take_source_number`, from 1 up).
static SOURCES: AtomicU32 = AtomicU32::new(0);

#[cfg(feature = "provider")]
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

#[cfg(feature = "provider")]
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

#[cfg(any(feature = "provider", feature = "runs"))]
/// The words that launch this test binary again in the role `role`, in the folder `dir`, the
/// process named `name`: the lead of the plain provider, then a call of `dev.trial.run`.
pub(crate) fn role_words(role: &str, dir: &Path, name: &str) -> Vec<OsString> {
    let mut words = roles::lead("plain");
    words.extend([CALL_ENTRY, roles::TRIAL_COMMAND, ARGS_OPTION].map(OsString::from));
    words.push(roles::args_of(role, dir, name).into());
    words
}

#[cfg(any(feature = "provider", feature = "runs"))]
/// The launch of this test binary in the role `role` ([`role_words`]), its input and its output
/// streams null, its error stream left to the caller.
pub(crate) fn role_command(role: &str, dir: &Path, name: &str) -> Outcome<Command> {
    let mut command = Command::new(std::env::current_exe()?);
    command
        .args(role_words(role, dir, name))
        .stdin(Stdio::null())
        .stdout(Stdio::null());
    Ok(command)
}

#[cfg(any(feature = "provider", feature = "runs"))]
/// Whether a process holds the lock `lock`.
fn holds(lock: &Path) -> bool {
    File::open(lock).is_ok_and(|file| looks_held(&file))
}

#[cfg(any(feature = "provider", feature = "runs"))]
/// Whether a process holds the lock of the open file `file`. The look takes the lock shared,
/// never alone: a process of the trials holds it alone (`roles::mark`), and a launch by another
/// thread of this program copies the descriptor of a look for a moment, until its exec. A look
/// that took the lock alone would leave it held that moment, and the next look would read a
/// process that ended as living; a shared one held a moment stops no other look.
pub(crate) fn looks_held(file: &File) -> bool {
    matches!(file.try_lock_shared(), Err(TryLockError::WouldBlock))
}

#[cfg(any(feature = "provider", feature = "runs", all(unix, feature = "held")))]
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
