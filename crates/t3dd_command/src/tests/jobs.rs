//! The background jobs: band, pause and resume, checkpoints, waits.

use t3dd_base::test_support::{Lift, Outcome};

use super::*;
use crate::JOB_WAIT;
use crate::envelope::Status;
use crate::gate::{CallRequest, CallTicket};
use crate::jobs::JobState;
use crate::persist::StorageCalls;

fn start(registry: &Registry) -> Outcome<crate::ids::JobId> {
    let mut source = interface();
    let envelope = called_at_once(registry, &mut source, "demo.run", "{}")?;
    assert_eq!(envelope.status, Status::Pending, "{envelope:?}");
    envelope.job.ok_or_else(|| "a job".into())
}

#[test]
fn background_job_never_takes_frame_time() -> Outcome {
    let registry = registry()?;
    let runner = held_jobs(&registry);
    let mut track = Track::open(&registry, TrackId::MAIN)?;
    let _job = start(&registry)?;
    let report = track.step(&registry);
    assert_eq!(report.applied, 0, "a job is never applied by a boundary");
    let bands = runner.bands();
    assert_eq!(bands, [JobPriority::Background]);
    while runner.run_once(&registry) > 0 {}
    assert_eq!(drain(&registry).len(), 1);
    Ok(())
}

#[test]
fn job_pause_resume_keeps_progress() -> Outcome {
    let registry = registry()?;
    let runner = held_jobs(&registry);
    let topics = [
        registry.topic("job.paused").ok_or("job.paused")?,
        registry.topic("job.resumed").ok_or("job.resumed")?,
    ];
    registry
        .subscribe(crate::ids::SourceId::live(1), &topics)
        .ok_or("subscribed")?;
    let mut sorter = registry.event_sorter().ok_or("a sorter")?;
    // The topics of each event read so far, and the job each names.
    let mut heard = |registry: &Registry| {
        registry.sort_events(&mut sorter);
        registry
            .read_events(&topics, 0, 16)
            .events
            .iter()
            .map(|event| (event.topic, event.payload[0]))
            .collect::<Vec<_>>()
    };
    let job = start(&registry)?;
    let word = job.raw().to_word();
    runner.run_once(&registry);
    assert_eq!(registry.job_info(job).map(|info| info.stage), Some(1));
    registry.pause_job(job)?;
    assert!(
        heard(&registry).is_empty(),
        "paused only once its step answers"
    );
    runner.run_once(&registry);
    assert_eq!(
        registry.job_info(job).map(|info| info.state),
        Some(JobState::Paused)
    );
    assert_eq!(heard(&registry), [(topics[0].0, word)]);
    assert_eq!(runner.run_once(&registry), 0);
    registry.resume_job(job)?;
    assert_eq!(heard(&registry), [(topics[0].0, word), (topics[1].0, word)]);
    while runner.run_once(&registry) > 0 {}
    let info = registry.job_info(job).ok_or("kept")?;
    assert_eq!((info.state, info.stage), (JobState::Finished, 3));
    assert!(!registry.cancel_job(job)?, "an ended job does not stop");
    // Each was said once.
    assert_eq!(heard(&registry).len(), topics.len());
    Ok(())
}

/// The events of `job.paused` and `job.resumed` of a registry, by topic, as they come.
struct PauseEvents {
    topics: [crate::events::TopicId; 2],
    sorter: crate::events::EventSorter,
}

impl PauseEvents {
    fn of(registry: &Registry) -> Outcome<Self> {
        let topics = [
            registry.topic("job.paused").ok_or("job.paused")?,
            registry.topic("job.resumed").ok_or("job.resumed")?,
        ];
        registry
            .subscribe(crate::ids::SourceId::live(1), &topics)
            .ok_or("subscribed")?;
        let sorter = registry.event_sorter().ok_or("a sorter")?;
        Ok(Self { topics, sorter })
    }

    /// How many of each were said so far: paused, then resumed.
    fn counts(&mut self, registry: &Registry) -> (usize, usize) {
        registry.sort_events(&mut self.sorter);
        let events = registry.read_events(&self.topics, 0, 16).events;
        let count = |topic: crate::events::TopicId| {
            events.iter().filter(|event| event.topic == topic.0).count()
        };
        (count(self.topics[0]), count(self.topics[1]))
    }
}

#[test]
fn a_late_wake_never_says_a_pause_twice() -> Outcome {
    let registry = registry()?;
    let runner = held_jobs(&registry);
    let mut events = PauseEvents::of(&registry)?;
    let job = start(&registry)?;
    runner.run_once(&registry);
    // Paused, resumed, paused again: the job keeps its task aside, paused.
    registry.pause_job(job)?;
    runner.run_once(&registry);
    registry.resume_job(job)?;
    registry.pause_job(job)?;
    runner.run_once(&registry);
    assert_eq!(events.counts(&registry), (2, 1));
    // A wake that came late (a sleeper of before the pause, an operation of storage): it
    // takes the task up, the step sees the pause and keeps it aside again, said once.
    assert!(registry.wake_job(job));
    runner.run_once(&registry);
    assert_eq!(
        registry.job_info(job).map(|info| info.state),
        Some(JobState::Paused)
    );
    assert_eq!(events.counts(&registry), (2, 1));
    Ok(())
}

#[test]
fn a_resume_while_a_late_wake_holds_the_task_is_said() -> Outcome {
    let registry = registry()?;
    let runner = held_jobs(&registry);
    let mut events = PauseEvents::of(&registry)?;
    let job = start(&registry)?;
    runner.run_once(&registry);
    registry.pause_job(job)?;
    runner.run_once(&registry);
    assert_eq!(events.counts(&registry), (1, 0));
    // The wake takes the task up before the resume, which finds nothing aside: the step
    // that runs it says the job runs again, once, and the job runs to its end.
    assert!(registry.wake_job(job));
    registry.resume_job(job)?;
    while runner.run_once(&registry) > 0 {}
    assert_eq!(events.counts(&registry), (1, 1));
    let info = registry.job_info(job).ok_or("kept")?;
    assert_eq!((info.state, info.stage), (JobState::Finished, 3));
    Ok(())
}

#[test]
fn a_cancel_while_a_pause_is_kept_ends_the_job() -> Outcome {
    use std::sync::atomic::{AtomicBool, Ordering};
    let one = one_place();
    let registry = registry_with(&one, host(true), |_| Ok(()))?;
    let runner = held_jobs(&registry);
    let finished = [registry.topic("job.finished").ok_or("job.finished")?];
    registry
        .subscribe(crate::ids::SourceId::live(1), &finished)
        .ok_or("subscribed")?;
    let mut sorter = registry.event_sorter().ok_or("a sorter")?;
    let job = start(&registry)?;
    runner.run_once(&registry);
    // The cancel comes once the step tested it, while the step keeps the task aside for its
    // pause: it finds nothing to take, and answers that the job is cancelled.
    let answered = std::sync::Arc::new(AtomicBool::new(false));
    let said = std::sync::Arc::clone(&answered);
    registry
        .jobs
        .before_paused_kept
        .set(Box::new(move |registry, job| {
            said.store(registry.cancel_job(job).unwrap_or(false), Ordering::Relaxed);
        }))
        .map_err(|_| "a hook")?;
    registry.pause_job(job)?;
    while runner.run_once(&registry) > 0 {}
    assert!(answered.load(Ordering::Relaxed), "the cancel was answered");
    // The job ended cancelled, said once, and its place is given back to the next.
    assert_eq!(
        registry.job_info(job).map(|info| info.state),
        Some(JobState::Cancelled)
    );
    registry.sort_events(&mut sorter);
    assert_eq!(registry.read_events(&finished, 0, 16).events.len(), 1);
    let _next = start(&registry)?;
    Ok(())
}

/// A runner of the tests that keeps its jobs as `HeldJobs` does, and notes each job it is
/// told was cancelled.
struct TellingRunner {
    jobs: std::sync::Arc<HeldJobs>,
    cancelled: std::sync::Arc<std::sync::Mutex<Vec<crate::ids::JobId>>>,
}

impl BackgroundRunner for TellingRunner {
    fn spawn(&self, job: JobTask) -> Result<(), Box<crate::jobs::SpawnRefused>> {
        self.jobs.spawn(job)
    }

    fn cancelled(&self, job: crate::ids::JobId) {
        if let Ok(mut cancelled) = self.cancelled.lock() {
            cancelled.push(job);
        }
    }
}

#[test]
fn cancelled_job_tells_its_runner() -> Outcome {
    let registry = registry()?;
    let runner = std::sync::Arc::new(HeldJobs::default());
    let told = std::sync::Arc::new(std::sync::Mutex::new(Vec::new()));
    registry.set_runner(Box::new(TellingRunner {
        jobs: std::sync::Arc::clone(&runner),
        cancelled: std::sync::Arc::clone(&told),
    }));
    let told_of = || told.lock().map(|told| told.clone()).unwrap_or_default();
    let job = start(&registry)?;
    runner.run_once(&registry);
    assert!(told_of().is_empty(), "told before any cancel");
    // A cancel that succeeds tells the runner once, after the cancel is written.
    assert!(registry.cancel_job(job)?);
    assert_eq!(told_of(), [job]);
    while runner.run_once(&registry) > 0 {}
    assert_eq!(
        registry.job_info(job).map(|info| info.state),
        Some(JobState::Cancelled)
    );
    // A job over is not cancelled, and its runner is not told.
    assert!(!registry.cancel_job(job)?);
    assert_eq!(told_of(), [job]);
    // Nor for a job unknown.
    let unknown = crate::ids::JobId::from_raw(t3dd_base::RawHandle::new(
        u32::MAX,
        core::num::NonZeroU32::MAX,
    ));
    assert!(registry.cancel_job(unknown).is_err());
    assert_eq!(told_of(), [job]);
    // Nor for a job the registry kept aside: it gave its place back, and goes back to the
    // runner to end.
    let paused = start(&registry)?;
    runner.run_once(&registry);
    registry.pause_job(paused)?;
    runner.run_once(&registry);
    assert_eq!(
        registry.job_info(paused).map(|info| info.state),
        Some(JobState::Paused)
    );
    assert!(registry.cancel_job(paused)?);
    assert_eq!(told_of(), [job]);
    while runner.run_once(&registry) > 0 {}
    assert_eq!(
        registry.job_info(paused).map(|info| info.state),
        Some(JobState::Cancelled)
    );
    Ok(())
}

#[test]
fn job_resumes_from_checkpoint() -> Outcome {
    let registry = registry()?;
    let runner = held_jobs(&registry);
    let job = start(&registry)?;
    runner.run_once(&registry);
    runner.run_once(&registry);
    assert!(registry.cancel_job(job)?);
    runner.run_once(&registry);
    let checkpoints = registry.checkpoints(&mut StorageCalls::immediate(registry.storage()))?;
    assert_eq!(checkpoints.len(), 1);
    assert_eq!(checkpoints[0].stage, 2);
    assert!(!checkpoints[0].stale);
    // The form written, byte for byte: its folder named by 32 hexadecimal digits, its header
    // ended by an empty line, what follows it the state. The numbers are the witness of the
    // form on disk, written by hand so that a change of the constants is seen here.
    let relative = &checkpoints[0].path.relative;
    let token = relative.split('/').next().ok_or("a folder")?;
    assert_eq!(token.len(), 32, "{relative}");
    assert!(token.bytes().all(|byte| byte.is_ascii_hexdigit()));
    let written = StorageCalls::immediate(registry.storage())
        .read(&checkpoints[0].path)
        .map_err(|error| error.cause)?;
    let header = format!(
        "t3dd.job-checkpoint.v1\ncommand\tdemo.run\ncatalog\t{}\nproject\t{:016x}\nstage\t2\nargs\t{{}}\n\n",
        registry.fingerprint(),
        host(true).project_fingerprint
    );
    assert!(
        written.starts_with(header.as_bytes()),
        "{}",
        String::from_utf8_lossy(&written)
    );
    let mut source = interface();
    let args = format!("{{\"id\":\"{}\"}}", checkpoints[0].path.relative);
    let resumed = called_at_once(&registry, &mut source, "job.resume", &args)?;
    // It reads a file: it goes on as a job, never on the caller's thread.
    assert_eq!(resumed.status, Status::Pending, "{resumed:?}");
    while runner.run_once(&registry) > 0 {}
    let finished = drain(&registry);
    let last = finished.last().ok_or("an end")?;
    assert_eq!(
        last.result_as::<ValueResult>().map(|result| result.value),
        Some(3)
    );
    // Resumed and ended: no checkpoint is left.
    assert!(
        registry
            .checkpoints(&mut StorageCalls::immediate(registry.storage()))?
            .is_empty()
    );
    Ok(())
}

/// What the first step of the last run of `demo.run` on this thread read of its checkpoint.
fn resumed_state_read() -> Option<Vec<u8>> {
    RESUMED_STATE_READ.with(|kept| kept.borrow_mut().take())
}

#[test]
fn a_resumed_job_reads_the_state_of_its_checkpoint() -> Outcome {
    let registry = registry()?;
    let runner = held_jobs(&registry);
    let job = start(&registry)?;
    runner.run_once(&registry);
    // A fresh job reads an empty state.
    assert_eq!(resumed_state_read(), Some(Vec::new()));
    runner.run_once(&registry);
    assert!(registry.cancel_job(job)?);
    runner.run_once(&registry);
    let checkpoints = registry.checkpoints(&mut StorageCalls::immediate(registry.storage()))?;
    assert_eq!(checkpoints.len(), 1);
    assert_eq!(checkpoints[0].stage, 2);
    let mut source = interface();
    let args = format!("{{\"id\":\"{}\"}}", checkpoints[0].path.relative);
    called_at_once(&registry, &mut source, "job.resume", &args)?;
    while runner.run_once(&registry) > 0 {}
    // Its first step resumed reads the state its stage 2 confided, byte for byte.
    assert_eq!(resumed_state_read(), Some(vec![2]));
    Ok(())
}

#[test]
fn job_checkpoint_stale_refused() -> Outcome {
    let storage = crate::persist::MemoryStorage::new();
    let first = registry()?;
    let runner = held_jobs(&first);
    let job = start(&first)?;
    runner.run_once(&first);
    first.cancel_job(job)?;
    runner.run_once(&first);
    let mut files = StorageCalls::immediate(first.storage());
    let path = first.checkpoints(&mut files)?[0].path.clone();
    let copied = files.read(&path).map_err(|error| error.cause)?;
    storage.write(&path, &copied).map_err(|error| error.cause)?;
    // Another catalogue: the checkpoint is stale.
    let other = registry_on_storage(
        Box::new(storage),
        &settings(),
        &[&DEMO_SET_OF, &super::gate_extra::EXTRA],
    )?;
    let other_runner = held_jobs(&other);
    let mut source = interface();
    let pending = called_at_once(
        &other,
        &mut source,
        "job.resume",
        &format!("{{\"id\":\"{}\"}}", path.relative),
    )?;
    assert_eq!(pending.status, Status::Pending);
    while other_runner.run_once(&other) > 0 {}
    let refused = drain(&other);
    assert_eq!(
        refused.last().and_then(|envelope| envelope.error_code()),
        Some(crate::codes::CHECKPOINT_STALE)
    );
    Ok(())
}

#[test]
fn no_wait_when_caller_may_not_wait() -> Outcome {
    for (may_wait, waits) in [(false, 0), (true, 1)] {
        let registry = registry_with(&settings(), host(may_wait), |_| Ok(()))?;
        let runner = held_jobs(&registry);
        let job = start(&registry)?;
        let mut source = interface();
        let answer = called_at_once(
            &registry,
            &mut source,
            JOB_WAIT,
            &format!("{{\"id\":\"{job}\",\"wait_ms\":500}}"),
        )?;
        assert!(answer.to_json(&registry).contains("\"state\":\"running\""));
        assert_eq!(source.waits.len(), waits);
        while runner.run_once(&registry) > 0 {}
        // The endpoint takes the end out (its result kept), then serves the waits.
        let _ = drain(&registry);
        assert_eq!(registry.service_waits(&mut source).len(), waits);
    }
    Ok(())
}

#[test]
fn job_without_runner_fails() -> Outcome {
    let registry = registry()?;
    let mut source = interface();
    let refused = registry.call(&mut source, CallRequest::json("demo.run", "{}"));
    assert!(
        matches!(refused, CallTicket::Ready(envelope) if envelope.error_code() == Some(crate::codes::UNAVAILABLE))
    );
    Ok(())
}

/// A job whose every step panics.
fn faulty_run(
    _raw: &dyn Reflect,
    _out: &mut dyn Reflect,
    _ctx: &mut JobCtx<'_>,
) -> Result<JobStep, CommandError> {
    panic!("a handler of a job of the test panics")
}

static FAULTY_RUN: CommandDecl = CommandDecl::new(
    "demo.fault.run",
    "Run a job whose every step panics.",
    desc!(crate::commands::NoArgs),
    desc!(ValueResult),
    Entry::Background {
        effect: crate::decl::Effect::Control,
        run: faulty_run,
    },
)
.examples(ONE)
.plan(plan)
.job(JobPriority::Background, crate::decl::Resumable::None);

static FAULTY_SET: CommandSet = CommandSet {
    module: Some(ModuleName("demo")),
    commands: &[&FAULTY_RUN],
    topics: &[],
};

#[test]
fn a_panicking_handler_tells_its_runner_once() -> Outcome {
    let registry = registry_with(&settings(), host(true), |builder| {
        builder.add_set(&FAULTY_SET)
    })?;
    let runner = held_jobs(&registry);
    let mut source = interface();
    let pending = called_at_once(&registry, &mut source, "demo.fault.run", "{}")?;
    assert_eq!(pending.status, Status::Pending, "{pending:?}");
    assert_eq!(runner.run_once(&registry), 1);
    let answers = drain(&registry);
    assert_eq!(
        answers
            .iter()
            .filter(|answer| answer.invocation == pending.invocation)
            .map(|answer| (answer.status, answer.error_code()))
            .collect::<Vec<_>>(),
        [(Status::Failed, Some(crate::codes::INTERNAL))]
    );
    assert_eq!(runner.panics(), 1, "the runner is told of the panic once");
    // A job that does not panic, run to its end: the runner hears nothing more.
    let _job = start(&registry)?;
    while runner.run_once(&registry) > 0 {}
    assert_eq!(drain(&registry).len(), 1);
    assert_eq!(
        runner.panics(),
        1,
        "a step that does not panic tells nothing"
    );
    Ok(())
}

/// A runner of the tests that keeps its jobs as `HeldJobs` does, and counts each method the
/// registry calls.
struct EveryMethodCounted {
    jobs: std::sync::Arc<HeldJobs>,
    spawned: std::sync::atomic::AtomicUsize,
    cancelled: std::sync::atomic::AtomicUsize,
    panicked: std::sync::atomic::AtomicUsize,
    stopping: std::sync::atomic::AtomicUsize,
}

impl BackgroundRunner for EveryMethodCounted {
    fn spawn(&self, job: JobTask) -> Result<(), Box<crate::jobs::SpawnRefused>> {
        self.spawned
            .fetch_add(1, std::sync::atomic::Ordering::Relaxed);
        self.jobs.spawn(job)
    }

    fn cancelled(&self, _job: crate::ids::JobId) {
        self.cancelled
            .fetch_add(1, std::sync::atomic::Ordering::Relaxed);
    }

    fn handler_panicked(&self) {
        self.panicked
            .fetch_add(1, std::sync::atomic::Ordering::Relaxed);
    }

    fn refused_for_stop(&self, _error: &CommandError) -> bool {
        self.stopping
            .fetch_add(1, std::sync::atomic::Ordering::Relaxed);
        true
    }
}

#[test]
fn an_arc_relays_every_method_of_its_runner() -> Outcome {
    let registry = registry_with(&settings(), host(true), |builder| {
        builder.add_set(&FAULTY_SET)
    })?;
    let jobs = std::sync::Arc::new(HeldJobs::default());
    let counted = std::sync::Arc::new(EveryMethodCounted {
        jobs: std::sync::Arc::clone(&jobs),
        spawned: std::sync::atomic::AtomicUsize::new(0),
        cancelled: std::sync::atomic::AtomicUsize::new(0),
        panicked: std::sync::atomic::AtomicUsize::new(0),
        stopping: std::sync::atomic::AtomicUsize::new(0),
    });
    // The registry holds the runner behind an `Arc`, the test the same runner.
    registry.set_runner(Box::new(std::sync::Arc::clone(&counted)));
    let job = start(&registry)?;
    jobs.run_once(&registry);
    assert!(registry.cancel_job(job)?);
    while jobs.run_once(&registry) > 0 {}
    let mut source = interface();
    called_at_once(&registry, &mut source, "demo.fault.run", "{}")?;
    while jobs.run_once(&registry) > 0 {}
    let count =
        |calls: &std::sync::atomic::AtomicUsize| calls.load(std::sync::atomic::Ordering::Relaxed);
    // Each method reaches the runner held, those with a body by default too.
    assert_eq!(count(&counted.spawned), 2);
    assert_eq!(count(&counted.cancelled), 1);
    assert_eq!(count(&counted.panicked), 1);
    let refusal = CommandError::new(crate::codes::UNAVAILABLE, t3dd_base::message!("a refusal"));
    assert!(
        <std::sync::Arc<EveryMethodCounted> as BackgroundRunner>::refused_for_stop(
            &counted, &refusal
        )
    );
    assert_eq!(count(&counted.stopping), 1);
    Ok(())
}

#[test]
fn job_wait_answers_pending_then_once() -> Outcome {
    let mut one = settings();
    one.max_waiting_calls = 1;
    let registry = registry_with(&one, host(true), |_| Ok(()))?;
    let runner = held_jobs(&registry);
    let job = start(&registry)?;
    let mut source = interface();
    let wait = format!("{{\"id\":\"{job}\",\"wait_ms\":500}}");
    let first = called_at_once(&registry, &mut source, JOB_WAIT, &wait)?;
    assert_eq!(first.status, Status::Pending, "{first:?}");
    // The table of waits is bounded by `command.max_waiting_calls`.
    let second = called_at_once(&registry, &mut source, JOB_WAIT, &wait)?;
    assert_eq!(second.error_code(), Some(crate::codes::BUSY));
    while runner.run_once(&registry) > 0 {}
    // Ended, but its result not yet kept by the endpoint: the report waits for it.
    assert!(registry.service_waits(&mut source).is_empty());
    let ended = drain(&registry);
    assert_eq!(ended.len(), 1);
    let answers = registry.service_waits(&mut source);
    assert_eq!(answers.len(), 1);
    assert_eq!(answers[0].invocation, first.invocation);
    assert!(
        answers[0]
            .to_json(&registry)
            .contains("\"state\":\"finished\"")
    );
    assert!(registry.service_waits(&mut source).is_empty(), "one answer");
    // A job started with a wait answers under its own call once it ends: its final
    // envelope, the one answer; the wait is dropped.
    let _ = drain(&registry);
    let CallTicket::Queued(invocation) =
        registry.call(&mut source, CallRequest::json("demo.run", "{}").wait(500))
    else {
        return Err("queued".into());
    };
    assert_eq!(source.waits.len(), 1);
    while runner.run_once(&registry) > 0 {}
    let ended = drain(&registry);
    assert_eq!(
        ended
            .iter()
            .filter(|answer| answer.invocation == invocation)
            .map(|answer| answer.status)
            .collect::<Vec<_>>(),
        [Status::Done]
    );
    assert!(registry.service_waits(&mut source).is_empty());
    assert!(source.waits.is_empty());
    Ok(())
}

/// The checkpoints of `demo.run` in the folder of `registry`, running jobs' included.
fn own_checkpoints(registry: &Registry) -> Outcome<Vec<crate::persist::StoragePath>> {
    let folder = crate::persist::StoragePath::new(
        crate::persist::StorageRoot::Checkpoint,
        &format!("{}/demo.run", registry.checkpoint_token),
    )
    .ok_or("a folder")?;
    Ok(StorageCalls::immediate(registry.storage())
        .list(&folder)
        .map_err(crate::persist::io)?
        .iter()
        .filter(|name| name.ends_with(".ckpt"))
        .filter_map(|name| folder.join(name))
        .collect())
}

#[test]
fn checkpoint_named_by_its_job_and_erased_at_its_end() -> Outcome {
    let registry = registry()?;
    let runner = held_jobs(&registry);
    let job = start(&registry)?;
    runner.run_once(&registry);
    // In the folder of its registry, then of its command; its birth first (the names sort
    // by age), then its job.
    let checkpoints = own_checkpoints(&registry)?;
    assert_eq!(checkpoints.len(), 1);
    let name = checkpoints[0].file_name().to_owned();
    assert!(name.ends_with(&format!("-{job}.ckpt")), "{name}");
    assert_eq!(name.find('-'), Some(16), "{name}");
    // It carries the fingerprint of the project.
    let text = StorageCalls::immediate(registry.storage())
        .read(&checkpoints[0])
        .map_err(|error| error.cause)?;
    assert!(
        String::from_utf8_lossy(&text).contains("project\t0000000000007e57"),
        "{}",
        String::from_utf8_lossy(&text)
    );
    while runner.run_once(&registry) > 0 {}
    assert!(own_checkpoints(&registry)?.is_empty(), "erased at its end");
    Ok(())
}

#[test]
fn checkpoints_bounded_by_checkpoint_kept() -> Outcome {
    let mut one = settings();
    one.job_checkpoint_kept = 1;
    let registry = registry_with(&one, host(true), |_| Ok(()))?;
    let runner = held_jobs(&registry);
    let checkpoints = |registry: &Registry| {
        own_checkpoints(registry).map(|found| {
            found
                .into_iter()
                .map(|path| path.relative)
                .collect::<Vec<_>>()
        })
    };
    let first = start(&registry)?;
    let second = start(&registry)?;
    runner.run_once(&registry);
    // Both run: neither checkpoint goes, past the bound or not.
    assert_eq!(checkpoints(&registry)?.len(), 2);
    // The first stops, its checkpoint kept to resume; the second writes again: the oldest
    // checkpoint of a job not running goes, the second's stays.
    registry.cancel_job(first)?;
    runner.run_once(&registry);
    let kept = checkpoints(&registry)?;
    assert_eq!(kept.len(), 1, "{kept:?}");
    assert!(kept[0].contains(&format!("-{second}.")), "{kept:?}");
    Ok(())
}

/// A runner that takes no job.
struct Refusing;

impl BackgroundRunner for Refusing {
    fn spawn(&self, job: JobTask) -> Result<(), Box<crate::jobs::SpawnRefused>> {
        Err(Box::new(crate::jobs::SpawnRefused {
            task: job,
            error: CommandError::new(
                crate::codes::UNAVAILABLE,
                t3dd_base::message!("the runner is stopping"),
            ),
        }))
    }
}

#[test]
fn refused_spawn_gives_its_place_back() -> Outcome {
    let one = one_place();
    let registry = registry_with(&one, host(true), |_| Ok(()))?;
    registry.set_runner(Box::new(Refusing));
    let mut source = interface();
    // Each call is told why; none finds the table full of jobs that never ran.
    for _ in 0..3 {
        let answer = called_at_once(&registry, &mut source, "demo.run", "{}")?;
        assert_eq!(
            answer.error_code(),
            Some(crate::codes::UNAVAILABLE),
            "{answer:?}"
        );
    }
    Ok(())
}

#[test]
fn pause_and_resume_racing_the_runner_lose_no_job() -> Outcome {
    let registry = registry()?;
    let runner = held_jobs(&registry);
    let job = start(&registry)?;
    std::thread::scope(|scope| {
        scope.spawn(|| {
            for _ in 0..500 {
                let _paused = registry.pause_job(job).is_ok();
                let _resumed = registry.resume_job(job).is_ok();
            }
        });
        for _ in 0..2000 {
            runner.run_once(&registry);
        }
    });
    // The racer resumed last: nothing else is asked, the job is taken again and ends, never
    // left parked.
    for _ in 0..100 {
        if runner.run_once(&registry) == 0 {
            break;
        }
    }
    let info = registry.job_info(job).ok_or("kept")?;
    assert_eq!(info.state, JobState::Finished);
    Ok(())
}

#[test]
fn ends_delivered_past_a_full_outbound_queue_are_never_lost() -> Outcome {
    let mut small = settings();
    small.outbound_capacity = 16;
    let registry = registry_with(&small, host(true), |_| Ok(()))?;
    let runner = held_jobs(&registry);
    let jobs = (0..24)
        .map(|_| start(&registry))
        .collect::<Result<Vec<_>, _>>()?;
    // The endpoint is slow: nothing read while every job ends.
    while runner.run_once(&registry) > 0 {}
    let ended = drain(&registry);
    assert_eq!(ended.len(), jobs.len());
    assert!(ended.iter().all(|envelope| envelope.status == Status::Done));
    Ok(())
}

#[test]
fn jobs_started_at_once_on_free_places_are_never_busy() -> Outcome {
    let mut two = settings();
    two.job_max_running = 2;
    two.job_finished_kept = 0;
    let registry = registry_with(&two, host(true), |_| Ok(()))?;
    let runner = held_jobs(&registry);
    for round in 0..200 {
        // Two callers at once on two free places: a place being taken by one is never
        // the other's reason to answer `busy`.
        let answers = std::thread::scope(|scope| {
            let started = [
                scope.spawn(|| start(&registry).is_ok()),
                scope.spawn(|| start(&registry).is_ok()),
            ];
            started.map(|thread| thread.join().unwrap_or(false))
        });
        assert_eq!(answers, [true, true], "round {round}");
        while runner.run_once(&registry) > 0 {}
        let _ = drain(&registry);
    }
    Ok(())
}

#[test]
fn report_of_a_place_taken_again_is_never_the_old_job() -> Outcome {
    let mut one = one_place();
    one.job_finished_kept = 0;
    let registry = registry_with(&one, host(true), |_| Ok(()))?;
    let runner = held_jobs(&registry);
    let first = start(&registry)?;
    while runner.run_once(&registry) > 0 {}
    let _ = drain(&registry);
    assert!(registry.job_outcome(first).is_some());
    // The place is taken again: the result kept is its old job's, never the new one's.
    let second = start(&registry)?;
    assert!(registry.job_outcome(first).is_none());
    assert!(registry.job_outcome(second).is_none());
    while runner.run_once(&registry) > 0 {}
    let _ = drain(&registry);
    let report = registry.job_report(second);
    assert_eq!(report.state, "finished");
    assert!(!report.result.is_empty());
    Ok(())
}

#[test]
fn checkpoint_resume_answers_its_caller_once() -> Outcome {
    let registry = registry()?;
    let runner = held_jobs(&registry);
    let job = start(&registry)?;
    runner.run_once(&registry);
    registry.cancel_job(job)?;
    while runner.run_once(&registry) > 0 {}
    let _ = drain(&registry);
    let checkpoints = registry.checkpoints(&mut StorageCalls::immediate(registry.storage()))?;
    let mut source = interface();
    let args = format!("{{\"id\":\"{}\"}}", checkpoints[0].path.relative);
    let asked = called_at_once(&registry, &mut source, "job.resume", &args)?;
    assert_eq!(asked.status, Status::Pending, "{asked:?}");
    while runner.run_once(&registry) > 0 {}
    let answers = drain(&registry);
    // One final answer, to the caller's source; none more for the call itself.
    let finals = finals_of(&answers);
    assert_eq!(finals.len(), 1, "{answers:?}");
    assert_eq!(finals[0].invocation.source, asked.invocation.source);
    assert!(
        answers
            .iter()
            .all(|answer| answer.invocation != asked.invocation)
    );
    // `job.status` of the job resumed gives its result.
    let resumed = finals[0].job.ok_or("a job")?;
    assert!(!registry.job_report(resumed).result.is_empty());
    Ok(())
}

// --- The life of a checkpoint, one test per transition ----------------------------------

/// How the storage answers in a test of the life of a checkpoint.
#[derive(Clone, Copy, Debug, PartialEq)]
enum Answers {
    /// At once.
    AtOnce,
    /// Later, each operation applied when its answer is released.
    AtRelease,
}

const BOTH: [Answers; 2] = [Answers::AtOnce, Answers::AtRelease];

/// A registry over a memory shared with the test, with `values` and more commands.
fn registry_in_memory(
    storage: &std::sync::Arc<crate::persist::MemoryStorage>,
    values: &crate::settings::CommandSettingsValues,
) -> Outcome<Registry> {
    registry_on_storage(
        Box::new(std::sync::Arc::clone(storage)),
        values,
        &[&DEMO_SET_OF, &CLOSING_SET],
    )
}

/// A storage, a registry over it, and its runner.
type Life = (
    std::sync::Arc<crate::persist::MemoryStorage>,
    Registry,
    std::sync::Arc<HeldJobs>,
);

/// A storage answering as `answers`, its locks exclusive, a registry over it and its
/// runner.
fn life(answers: Answers) -> Outcome<Life> {
    life_with(answers, &settings())
}

/// A storage answering as `answers`, its locks exclusive, a registry of `values` over it and
/// its runner.
fn life_with(answers: Answers, values: &crate::settings::CommandSettingsValues) -> Outcome<Life> {
    let storage = std::sync::Arc::new(crate::persist::MemoryStorage::new());
    storage.exclusive_locks(true);
    let registry = registry_in_memory(&storage, values)?;
    let runner = held_jobs(&registry);
    storage.answer_later(answers == Answers::AtRelease);
    storage.apply_at_release(answers == Answers::AtRelease);
    Ok((storage, registry, runner))
}

/// Every checkpoint on the storage, wherever it is.
fn checkpoint_files(storage: &crate::persist::MemoryStorage) -> Vec<crate::persist::StoragePath> {
    storage
        .snapshot()
        .into_keys()
        .filter(|path| {
            path.root == crate::persist::StorageRoot::Checkpoint && path.relative.ends_with(".ckpt")
        })
        .collect()
}

/// One round: the jobs once, the storage answered, the jobs woken; `true` when anything
/// moved.
#[expect(
    clippy::vec_box,
    reason = "the box of a call moves between the queues and tables, never copied nor freed on the frame"
)]
fn round(
    registry: &Registry,
    runner: &HeldJobs,
    storage: &crate::persist::MemoryStorage,
    answers: &mut Vec<Box<crate::envelope::Envelope>>,
) -> bool {
    let ran = runner.run_once(registry);
    let released = storage.release();
    let woken = registry.service_storage();
    answers.extend(drain(registry));
    // An operation begun by a job ended off the runner waits for the next release.
    ran > 0 || released > 0 || woken > 0 || storage.held() > 0
}

/// Rounds until nothing moves; every final answer is checked by `at_end` when it comes.
#[expect(
    clippy::vec_box,
    reason = "the box of a call moves between the queues and tables, never copied nor freed on the frame"
)]
fn settle_checking(
    registry: &Registry,
    runner: &HeldJobs,
    storage: &crate::persist::MemoryStorage,
    at_end: impl Fn(&crate::envelope::Envelope),
) -> Vec<Box<crate::envelope::Envelope>> {
    let mut answers: Vec<Box<crate::envelope::Envelope>> = Vec::new();
    for _ in 0..1024 {
        let seen = answers.len();
        let moved = round(registry, runner, storage, &mut answers);
        for answer in &answers[seen..] {
            if answer.status != Status::Pending {
                at_end(answer);
            }
        }
        if !moved {
            break;
        }
    }
    answers
}

#[expect(
    clippy::vec_box,
    reason = "the box of a call moves between the queues and tables, never copied nor freed on the frame"
)]
fn settle(
    registry: &Registry,
    runner: &HeldJobs,
    storage: &crate::persist::MemoryStorage,
) -> Vec<Box<crate::envelope::Envelope>> {
    settle_checking(registry, runner, storage, |_| {})
}

/// Rounds until nothing moves (`settle`), the one final answer of the code `code`: the answers.
#[expect(
    clippy::vec_box,
    reason = "the box of a call moves between the queues and tables, never copied nor freed on the frame"
)]
#[track_caller]
fn settle_ending(
    registry: &Registry,
    runner: &HeldJobs,
    storage: &crate::persist::MemoryStorage,
    code: t3dd_base::ErrorCode,
) -> Vec<Box<crate::envelope::Envelope>> {
    let ends = settle(registry, runner, storage);
    assert_eq!(final_codes(&ends), [Some(code)], "{ends:?}");
    ends
}

/// Rounds until a checkpoint is on the storage.
fn until_written(
    registry: &Registry,
    runner: &HeldJobs,
    storage: &crate::persist::MemoryStorage,
) -> Outcome {
    let mut answers = Vec::new();
    for _ in 0..1024 {
        if !checkpoint_files(storage).is_empty() {
            return Ok(());
        }
        if !round(registry, runner, storage, &mut answers) {
            break;
        }
    }
    if checkpoint_files(storage).is_empty() {
        return Err("no checkpoint written".into());
    }
    Ok(())
}

/// The jobs of `demo.run` the table holds.
fn renders(registry: &Registry) -> usize {
    let render = registry.find("demo.run").map_or(u32::MAX, |id| id.0);
    registry
        .jobs
        .listed()
        .filter_map(|id| registry.job_info(id))
        .filter(|info| info.command == render)
        .count()
}

/// A job of `demo.run` cancelled once its first checkpoint is written: its checkpoint.
fn left_checkpoint(
    registry: &Registry,
    runner: &HeldJobs,
    storage: &crate::persist::MemoryStorage,
) -> Outcome<crate::persist::StoragePath> {
    let job = start(registry)?;
    until_written(registry, runner, storage)?;
    registry.cancel_job(job)?;
    let _ = settle(registry, runner, storage);
    checkpoint_files(storage)
        .into_iter()
        .next()
        .ok_or_else(|| "a checkpoint".into())
}

/// Asks `job.resume` of `path` from `source`: its first answer.
fn ask_resume(
    registry: &Registry,
    source: &mut crate::endpoint::CallSource,
    path: &crate::persist::StoragePath,
) -> Outcome<Box<crate::envelope::Envelope>> {
    called_at_once(
        registry,
        source,
        "job.resume",
        &format!("{{\"id\":\"{}\"}}", path.relative),
    )
}

#[test]
fn life_written_then_erased_by_the_last_step_before_its_end() -> Outcome {
    for answers in BOTH {
        let (storage, registry, runner) = life(answers)?;
        let _ = start(&registry)?;
        until_written(&registry, &runner, &storage)?;
        // When its end comes, its checkpoint is gone already; no answer stays behind.
        let ends = settle_checking(&registry, &runner, &storage, |_| {
            assert_eq!(checkpoint_files(&storage), Vec::new(), "{answers:?}");
        });
        assert!(
            ends.iter().any(|end| end.status == Status::Done),
            "{ends:?}"
        );
        assert_eq!(storage.unanswered(), 0, "{answers:?}");
    }
    Ok(())
}

#[test]
fn life_left_by_a_cancel_to_resume() -> Outcome {
    for answers in BOTH {
        let (storage, registry, runner) = life(answers)?;
        let path = left_checkpoint(&registry, &runner, &storage)?;
        assert_eq!(checkpoint_files(&storage), [path], "{answers:?}");
        assert_eq!(storage.unanswered(), 0, "{answers:?}");
    }
    Ok(())
}

#[test]
fn life_resumed_once_then_erased() -> Outcome {
    for answers in BOTH {
        let (storage, registry, runner) = life(answers)?;
        let path = left_checkpoint(&registry, &runner, &storage)?;
        let before = renders(&registry);
        let asked = ask_resume(&registry, &mut interface(), &path)?;
        assert_eq!(asked.status, Status::Pending, "{asked:?}");
        let ends = settle(&registry, &runner, &storage);
        let finals = finals_of(&ends);
        assert_eq!(finals.len(), 1, "{answers:?}: {ends:?}");
        assert_eq!(finals[0].status, Status::Done);
        assert_eq!(renders(&registry), before + 1);
        assert_eq!(checkpoint_files(&storage), Vec::new(), "{answers:?}");
        assert_eq!(storage.unanswered(), 0, "{answers:?}");
    }
    Ok(())
}

#[test]
fn life_two_resumes_of_one_point_start_one_job() -> Outcome {
    for answers in BOTH {
        let (storage, registry, runner) = life(answers)?;
        let path = left_checkpoint(&registry, &runner, &storage)?;
        let before = renders(&registry);
        let _ = ask_resume(&registry, &mut interface(), &path)?;
        let _ = ask_resume(&registry, &mut interface(), &path)?;
        let ends = settle(&registry, &runner, &storage);
        assert_eq!(renders(&registry), before + 1, "{answers:?}: {ends:?}");
        let finals = finals_of(&ends);
        assert_eq!(finals.len(), 2, "{answers:?}: {ends:?}");
        assert_eq!(
            finals
                .iter()
                .filter(|end| end.status == Status::Done)
                .count(),
            1
        );
        assert!(finals.iter().any(|end| matches!(
            end.error_code(),
            Some(code) if code == crate::codes::NOT_FOUND || code == crate::codes::BUSY
        )));
        assert_eq!(checkpoint_files(&storage), Vec::new(), "{answers:?}");
    }
    Ok(())
}

#[test]
fn life_resume_cancelled_before_the_start_leaves_the_point() -> Outcome {
    // Between the mark and the start only when the storage answers later: at once, both
    // happen in one step.
    let (storage, registry, runner) = life(Answers::AtRelease)?;
    let path = left_checkpoint(&registry, &runner, &storage)?;
    let bytes = storage.read(&path).map_err(crate::persist::io)?;
    let before = renders(&registry);
    let asked = ask_resume(&registry, &mut interface(), &path)?;
    let resume = asked.job.ok_or("the call goes on as a job")?;
    // Its reading begun, not answered: the call is cancelled.
    runner.run_once(&registry);
    assert!(storage.unanswered() > 0);
    registry.cancel_job(resume)?;
    let _ = settle(&registry, &runner, &storage);
    assert_eq!(storage.read(&path).ok(), Some(bytes));
    assert_eq!(renders(&registry), before);
    assert_eq!(storage.unanswered(), 0);
    // The mark gone with the call: resumed now, it starts.
    let _ = ask_resume(&registry, &mut interface(), &path)?;
    let _ = settle(&registry, &runner, &storage);
    assert_eq!(renders(&registry), before + 1);
    Ok(())
}

/// A runner that refuses the jobs of the command `refused` while `refuse` is set, and runs the
/// rest.
struct RefusingRunner {
    inner: std::sync::Arc<HeldJobs>,
    refused: &'static str,
    refuse: std::sync::atomic::AtomicBool,
}

impl BackgroundRunner for RefusingRunner {
    fn spawn(&self, job: JobTask) -> Result<(), Box<crate::jobs::SpawnRefused>> {
        if job.command() == self.refused && self.refuse.load(std::sync::atomic::Ordering::Relaxed) {
            return Err(Box::new(crate::jobs::SpawnRefused {
                task: job,
                error: CommandError::new(
                    crate::codes::UNAVAILABLE,
                    t3dd_base::message!("the runner is stopping"),
                ),
            }));
        }
        self.inner.spawn(job)
    }
}

impl RefusingRunner {
    /// Refuses the jobs of its command from now on, or runs them again.
    fn set_refusing(&self, refuse: bool) {
        self.refuse
            .store(refuse, std::sync::atomic::Ordering::Relaxed);
    }
}

/// A registry in memory whose runner refuses the jobs of a command once told to.
struct RefusingSetup {
    /// Its storage.
    storage: std::sync::Arc<crate::persist::MemoryStorage>,
    /// The registry, of the settings of the tests.
    registry: Registry,
    /// The runner the jobs it does not refuse are handed to.
    inner: std::sync::Arc<HeldJobs>,
    /// The runner that refuses.
    runner: std::sync::Arc<RefusingRunner>,
}

/// A registry in memory whose runner refuses the jobs of `refused` once told to.
fn refusing_registry(refused: &'static str) -> Outcome<RefusingSetup> {
    let storage = std::sync::Arc::new(crate::persist::MemoryStorage::new());
    let registry = registry_in_memory(&storage, &settings())?;
    let inner = std::sync::Arc::new(HeldJobs::default());
    let runner = std::sync::Arc::new(RefusingRunner {
        inner: std::sync::Arc::clone(&inner),
        refused,
        refuse: std::sync::atomic::AtomicBool::new(false),
    });
    registry.set_runner(Box::new(std::sync::Arc::clone(&runner)));
    Ok(RefusingSetup {
        storage,
        registry,
        inner,
        runner,
    })
}

#[test]
fn life_resume_refused_by_the_runner_leaves_the_point() -> Outcome {
    for answers in BOTH {
        // The one job of a resume is the job of its call: the runner refuses that one.
        let RefusingSetup {
            storage,
            registry,
            inner,
            runner,
        } = refusing_registry("job.resume")?;
        storage.answer_later(answers == Answers::AtRelease);
        storage.apply_at_release(answers == Answers::AtRelease);
        let path = left_checkpoint(&registry, &inner, &storage)?;
        let bytes = storage.read(&path).map_err(crate::persist::io)?;
        runner.set_refusing(true);
        // The call answers the refusal of the runner; nothing was marked nor read.
        let refused = ask_resume(&registry, &mut interface(), &path)?;
        assert_eq!(
            refused.error_code(),
            Some(crate::codes::UNAVAILABLE),
            "{answers:?}: {refused:?}"
        );
        let ends = settle(&registry, &inner, &storage);
        assert!(
            ends.iter().all(|end| end.status == Status::Pending),
            "{answers:?}: {ends:?}"
        );
        assert!(!registry.holds_point(&path), "{answers:?}");
        assert_eq!(storage.read(&path).ok(), Some(bytes), "{answers:?}");
        assert_eq!(storage.unanswered(), 0, "{answers:?}");
        // Allowed, it starts.
        runner.set_refusing(false);
        let before = renders(&registry);
        let _ = ask_resume(&registry, &mut interface(), &path)?;
        let _ = settle(&registry, &inner, &storage);
        assert_eq!(renders(&registry), before + 1, "{answers:?}");
    }
    Ok(())
}

/// A job of one stage that writes a checkpoint, its end applied at a boundary.
fn closing_run(
    _raw: &dyn Reflect,
    out: &mut dyn Reflect,
    ctx: &mut JobCtx<'_>,
) -> Result<JobStep, CommandError> {
    value_as_mut::<ValueResult>(out)
        .ok_or_else(crate::gate::internal)?
        .value = 5;
    ctx.checkpoint(1, &[1])?;
    Ok(JobStep::Done)
}

static CLOSING_RUN: CommandDecl = CommandDecl::new(
    "ck.run",
    "Make a value in a job that writes a checkpoint, applied at a boundary.",
    desc!(crate::commands::NoArgs),
    desc!(ValueResult),
    Entry::Background {
        effect: crate::decl::Effect::Edit,
        run: closing_run,
    },
)
.examples(ONE)
.plan(plan)
.job(JobPriority::Background, crate::decl::Resumable::Checkpoint)
.applied_at_boundary(done_apply);
/// A job that writes its checkpoint `value` times, a stage each, then ends.
fn points_run(
    raw: &dyn Reflect,
    out: &mut dyn Reflect,
    ctx: &mut JobCtx<'_>,
) -> Result<JobStep, CommandError> {
    let stages = value_as::<ValueArgs>(raw)
        .ok_or_else(crate::gate::internal)?
        .value;
    let result = value_as_mut::<ValueResult>(out).ok_or_else(crate::gate::internal)?;
    // Its result changed only once its checkpoint is written: a step run again writes the
    // same.
    let stage = u32::try_from(result.value + 1).unwrap_or(0);
    ctx.checkpoint(stage, &[])?;
    result.value += 1;
    Ok(if result.value >= stages {
        JobStep::Done
    } else {
        JobStep::Continue
    })
}

static CLOSING_POINTS: CommandDecl = CommandDecl::new(
    "ck.points.generate",
    "Write a checkpoint as many times as asked, then end.",
    desc!(ValueArgs),
    desc!(ValueResult),
    Entry::Background {
        effect: crate::decl::Effect::Control,
        run: points_run,
    },
)
.examples(&[Example {
    args: "{\"value\":2}",
    result: None,
}])
.plan(plan)
.job(JobPriority::Background, crate::decl::Resumable::Checkpoint);

static CLOSING_SET: CommandSet = CommandSet {
    module: Some(ModuleName("ck")),
    commands: &[&CLOSING_RUN, &CLOSING_POINTS],
    topics: &[],
};

#[test]
fn life_end_applied_at_a_boundary_erases_the_point_before_it_is_posted() -> Outcome {
    for answers in BOTH {
        let (storage, registry, runner) = life(answers)?;
        let mut track = Track::open(&registry, TrackId::MAIN)?;
        let asked = called_at_once(&registry, &mut interface(), "ck.run", "{}")?;
        assert_eq!(asked.status, Status::Pending, "{asked:?}");
        // The job runs and posts its end: its checkpoint is gone before.
        let _ = settle(&registry, &runner, &storage);
        assert_eq!(checkpoint_files(&storage), Vec::new(), "{answers:?}");
        track.step(&registry);
        let ends = drain(&registry);
        assert!(
            ends.iter().any(|end| end.status == Status::Done),
            "{answers:?}: {ends:?}"
        );
        assert_eq!(storage.unanswered(), 0, "{answers:?}");
    }
    Ok(())
}

#[test]
fn life_folder_of_a_registry_alive_untouched_of_a_dead_one_adopted() -> Outcome {
    let storage = std::sync::Arc::new(crate::persist::MemoryStorage::new());
    storage.exclusive_locks(true);
    let first = registry_in_memory(&storage, &settings())?;
    let first_runner = held_jobs(&first);
    let second = registry_in_memory(&storage, &settings())?;
    let second_runner = held_jobs(&second);
    let path = left_checkpoint(&first, &first_runner, &storage)?;
    let resumable = |registry: &Registry| {
        registry
            .checkpoints(&mut StorageCalls::immediate(registry.storage()))
            .map(|found| found.len())
    };
    // The first lives: its folder is neither listed nor resumed by the second.
    assert_eq!(resumable(&second)?, 0);
    let busy = ask_resume(&second, &mut interface(), &path)?;
    let busy = if busy.status == Status::Pending {
        settle(&second, &second_runner, &storage)
            .into_iter()
            .find(|end| end.status != Status::Pending)
            .ok_or("an end")?
    } else {
        busy
    };
    assert_eq!(busy.error_code(), Some(crate::codes::BUSY), "{busy:?}");
    assert_eq!(checkpoint_files(&storage), core::slice::from_ref(&path));
    // The first dies: the second adopts its folder, lists and resumes its point, then
    // erases the lock of the folder, empty.
    drop(first);
    assert_eq!(resumable(&second)?, 1);
    let _ = ask_resume(&second, &mut interface(), &path)?;
    let ends = settle(&second, &second_runner, &storage);
    assert!(
        ends.iter().any(|end| end.status == Status::Done),
        "{ends:?}"
    );
    assert_eq!(checkpoint_files(&storage), Vec::new());
    let locks: Vec<_> = storage
        .snapshot()
        .into_keys()
        .filter(|file| {
            file.root == crate::persist::StorageRoot::Checkpoint && file.relative.ends_with(".lock")
        })
        .collect();
    assert_eq!(locks.len(), 1, "only the second's own: {locks:?}");
    Ok(())
}

#[test]
fn cancel_of_a_parked_job_touches_no_storage() -> Outcome {
    for answers in BOTH {
        let (storage, registry, runner) = life(answers)?;
        let job = start(&registry)?;
        until_written(&registry, &runner, &storage)?;
        // Parked: on its storage answering later, or paused.
        if answers == Answers::AtOnce {
            registry.pause_job(job)?;
            runner.run_once(&registry);
        } else {
            runner.run_once(&registry);
        }
        let begun = storage.begun();
        assert!(registry.cancel_job(job)?);
        assert_eq!(
            storage.begun(),
            begun,
            "{answers:?}: nothing on the caller's thread"
        );
        let _ = settle(&registry, &runner, &storage);
        assert_eq!(
            registry.job_info(job).map(|info| info.state),
            Some(JobState::Cancelled)
        );
        assert_eq!(storage.unanswered(), 0, "{answers:?}");
    }
    Ok(())
}

#[test]
fn cancelled_job_waiting_on_its_storage_waits_for_its_answer() -> Outcome {
    let (storage, registry, runner) = life(Answers::AtRelease)?;
    let job = start(&registry)?;
    until_written(&registry, &runner, &storage)?;
    // Parked on its storage, which answers later; cancelled, its last step parks on the
    // answer it waits for.
    runner.run_once(&registry);
    assert!(registry.cancel_job(job)?);
    runner.run_once(&registry);
    // Nothing to run before the storage answers: the job is woken by it, never taken up at
    // each keeping.
    assert_eq!(runner.run_once(&registry), 0);
    assert!(
        !registry
            .job_info(job)
            .is_some_and(|info| info.state.is_over())
    );
    let _ = settle(&registry, &runner, &storage);
    assert_eq!(
        registry.job_info(job).map(|info| info.state),
        Some(JobState::Cancelled)
    );
    Ok(())
}

#[test]
fn reserved_place_is_hidden_until_its_start() -> Outcome {
    let registry = registry()?;
    let _runner = held_jobs(&registry);
    let place = registry.reserve_job(TrackId::MAIN)?;
    let id = place.id();
    // Neither listed nor known: a job that never started is not shown.
    assert!(registry.job_info(id).is_none());
    assert!(registry.jobs.listed().all(|listed| listed != id));
    let status = called_at_once(
        &registry,
        &mut interface(),
        "job.status",
        &format!("{{\"id\":\"{id}\"}}"),
    )?;
    assert!(
        status.error_code().is_some()
            || status
                .result_as::<crate::commands::JobReport>()
                .is_some_and(|report| report.state == "unknown"),
        "{status:?}"
    );
    // Given back, the place serves another job.
    registry.free_reserved_place(place);
    let job = start(&registry)?;
    assert!(registry.job_info(job).is_some());
    Ok(())
}

// --- The folder of a registry on the disk ---------------------------------------------

/// A job of three stages that writes a checkpoint at each, of another command.
static CLOSING_RENDER: CommandDecl = CommandDecl::new(
    "ck.export",
    "Render three images, a checkpoint at each.",
    desc!(crate::commands::NoArgs),
    desc!(ValueResult),
    Entry::Background {
        effect: crate::decl::Effect::Control,
        run: demo_render,
    },
)
.examples(ONE)
.plan(plan)
.job(JobPriority::Background, crate::decl::Resumable::Checkpoint);

/// A folder of the tests on the disk, and the roots of a storage in it.
fn disk(
    name: &str,
) -> (
    TestFolder,
    Vec<(crate::persist::StorageRoot, std::path::PathBuf)>,
) {
    use crate::persist::StorageRoot;
    let folder = TestFolder::new(&format!("t3dd-{name}"));
    let roots = vec![
        (StorageRoot::Project, folder.path().join("project")),
        (StorageRoot::Backup, folder.path().join("backup")),
        (StorageRoot::Checkpoint, folder.path().join("jobs")),
    ];
    (folder, roots)
}

/// A registry over the files of `roots`, with the command sets `sets`.
fn on_disk(
    roots: &[(crate::persist::StorageRoot, std::path::PathBuf)],
    sets: &[&'static CommandSet],
) -> Outcome<Registry> {
    on_disk_with(roots, sets, &settings())
}

/// A registry over the files of `roots`, with the command sets `sets` and the settings
/// `values`.
fn on_disk_with(
    roots: &[(crate::persist::StorageRoot, std::path::PathBuf)],
    sets: &[&'static CommandSet],
    values: &CommandSettingsValues,
) -> Outcome<Registry> {
    registry_on_storage(
        Box::new(crate::persist::NativeFiles::new(roots.to_vec())),
        values,
        sets,
    )
}

/// The names of the files at the root of the checkpoints.
fn root_files(roots: &[(crate::persist::StorageRoot, std::path::PathBuf)]) -> Outcome<Vec<String>> {
    let root = roots
        .iter()
        .find(|(root, _)| *root == crate::persist::StorageRoot::Checkpoint)
        .map(|(_, path)| path.clone())
        .ok_or("a root")?;
    let mut names = Vec::new();
    for entry in std::fs::read_dir(root)? {
        let entry = entry?;
        if entry.file_type()?.is_file() {
            names.push(entry.file_name().to_string_lossy().into_owned());
        }
    }
    Ok(names)
}

/// Runs a job of `command` on `registry` once its first checkpoint is written, cancels it:
/// its checkpoint left, by its path.
fn left_on_disk(
    registry: &Registry,
    runner: &HeldJobs,
    command: &str,
) -> Outcome<crate::persist::StoragePath> {
    let job = ask_job(registry, command, "{}")?;
    runner.run_once(registry);
    registry.cancel_job(job)?;
    while runner.run_once(registry) > 0 {}
    let _ = drain(registry);
    registry
        .checkpoints(&mut StorageCalls::immediate(registry.storage()))?
        .into_iter()
        .map(|checkpoint| checkpoint.path)
        .find(|path| path.relative.contains(&format!("/{command}/")))
        .ok_or_else(|| "a checkpoint".into())
}

/// A registry on `roots` leaves a checkpoint of `demo.run` there, then dies, its runner first:
/// the path of the point and the name of the lock file of its folder.
fn left_by_a_dead_owner(
    roots: &[(crate::persist::StorageRoot, std::path::PathBuf)],
) -> Outcome<(crate::persist::StoragePath, String)> {
    let owner = on_disk(roots, &[&DEMO_SET_OF])?;
    let owner_runner = held_jobs(&owner);
    let path = left_on_disk(&owner, &owner_runner, "demo.run")?;
    let owner_lock = format!("{}.lock", owner.checkpoint_token);
    drop(owner_runner);
    drop(owner);
    Ok((path, owner_lock))
}

#[test]
fn disk_two_first_checkpoints_in_one_command_folder_at_once_never_fail() -> Outcome {
    // The lock of the folder is the freeze's; what two first checkpoints still share is the
    // making of the folder of their command, at once.
    for _ in 0..100 {
        let (_folder, roots) = disk("first-two");
        let registry = on_disk(&roots, &[&DEMO_SET_OF])?;
        let runner = held_jobs(&registry);
        let jobs = [start(&registry)?, start(&registry)?];
        let tasks = runner.take_all();
        assert_eq!(tasks.len(), 2);
        // Their first steps at once, each writing the first checkpoint of the registry.
        std::thread::scope(|scope| {
            for task in tasks {
                let registry = &registry;
                scope.spawn(move || {
                    let _ = registry.step_job(task);
                });
            }
        });
        for job in jobs {
            assert_ne!(
                registry.job_info(job).map(|info| info.state),
                Some(JobState::Failed)
            );
        }
    }
    Ok(())
}

#[test]
fn disk_a_living_owner_is_never_adopted() -> Outcome {
    for _ in 0..100 {
        let (_folder, roots) = disk("living");
        let owner = on_disk(&roots, &[&DEMO_SET_OF])?;
        let owner_runner = held_jobs(&owner);
        let reader = on_disk(&roots, &[&DEMO_SET_OF])?;
        let reader_runner = held_jobs(&reader);
        let job = start(&owner)?;
        let done = std::sync::atomic::AtomicBool::new(false);
        // The owner writes its first checkpoint while the other lists the folders.
        std::thread::scope(|scope| {
            scope.spawn(|| {
                // Raised as the owner's run ends, or panics: the reader stops.
                let _done = Lift::releasing(&done);
                owner_runner.run_once(&owner);
            });
            scope.spawn(|| {
                while !done.load(std::sync::atomic::Ordering::Acquire) {
                    let _ = reader.checkpoints(&mut StorageCalls::immediate(reader.storage()));
                }
            });
        });
        assert_eq!(
            owner.job_info(job).map(|info| info.state),
            Some(JobState::Running)
        );
        // Still the owner's: the other resumes nothing of it.
        owner.cancel_job(job)?;
        while owner_runner.run_once(&owner) > 0 {}
        let path = owner
            .checkpoints(&mut StorageCalls::immediate(owner.storage()))?
            .first()
            .map(|checkpoint| checkpoint.path.clone())
            .ok_or("a checkpoint")?;
        let asked = called_at_once(
            &reader,
            &mut interface(),
            "job.resume",
            &format!("{{\"id\":\"{}\"}}", path.relative),
        )?;
        while reader_runner.run_once(&reader) > 0 {}
        let ends = drain(&reader);
        let end = ends
            .iter()
            .find(|end| end.status != Status::Pending)
            .map_or(asked.error_code(), |end| end.error_code());
        assert_eq!(end, Some(crate::codes::BUSY), "{ends:?}");
    }
    Ok(())
}

#[test]
fn disk_a_dead_folder_adopted_resumed_given_back() -> Outcome {
    let (_folder, roots) = disk("dead");
    let (path, owner_lock) = left_by_a_dead_owner(&roots)?;
    let heir = on_disk(&roots, &[&DEMO_SET_OF])?;
    let heir_runner = held_jobs(&heir);
    // Listed without being adopted: its lock file stays, free.
    let listed = heir.checkpoints(&mut StorageCalls::immediate(heir.storage()))?;
    assert_eq!(listed.len(), 1);
    assert!(root_files(&roots)?.contains(&owner_lock));
    // Resumed: adopted for the time of the resume, its point erased, then given back with
    // its lock file, the folder empty.
    let _ = called_at_once(
        &heir,
        &mut interface(),
        "job.resume",
        &format!("{{\"id\":\"{}\"}}", path.relative),
    )?;
    while heir_runner.run_once(&heir) > 0 {}
    let ends = drain(&heir);
    assert!(
        ends.iter().any(|end| end.status == Status::Done),
        "{ends:?}"
    );
    assert!(!root_files(&roots)?.contains(&owner_lock));
    assert!(
        heir.checkpoints(&mut StorageCalls::immediate(heir.storage()))?
            .is_empty()
    );
    Ok(())
}

#[test]
fn a_panicking_resume_gives_its_point_its_place_and_its_folder_back() -> Outcome {
    use crate::jobs::ResumePanic;
    // One place, the one a resume runs with: the job of the call `job.resume` becomes the job
    // resumed. A place lost by the panic, the next resume is refused `busy` at once.
    let one = one_place();
    for at in [ResumePanic::AfterRead, ResumePanic::InArgs] {
        let (_folder, roots) = disk("resume-panics");
        let (path, owner_lock) = left_by_a_dead_owner(&roots)?;
        let heir = on_disk_with(&roots, &[&DEMO_SET_OF], &one)?;
        let runner = held_jobs(&heir);
        let resume = format!("{{\"id\":\"{}\"}}", path.relative);
        let ask = || called_at_once(&heir, &mut interface(), "job.resume", &resume);
        // The resume panics once, at `at`: its call is answered `internal`, the runner told.
        let asked = ask()?;
        heir.jobs.panic_once_at(at);
        while runner.run_once(&heir) > 0 {}
        let answers = drain(&heir);
        assert_eq!(
            answers
                .iter()
                .filter(|answer| answer.invocation == asked.invocation)
                .map(|answer| (answer.status, answer.error_code()))
                .collect::<Vec<_>>(),
            [(Status::Failed, Some(crate::codes::INTERNAL))],
            "{at:?}: {answers:?}"
        );
        assert_eq!(runner.panics(), 1, "{at:?}");
        // The end of the failed job gave the folder adopted back, in memory: its lock is free,
        // its files stay, the point with them, to resume.
        let lock =
            crate::persist::StoragePath::new(crate::persist::StorageRoot::Checkpoint, &owner_lock)
                .ok_or("a path")?;
        assert!(
            heir.storage()
                .try_lock(&lock)
                .is_ok_and(|taken| taken.is_some()),
            "{at:?}: the folder adopted is still held"
        );
        assert!(root_files(&roots)?.contains(&owner_lock), "{at:?}");
        // The same resume again: its point unmarked and its place given back, it starts the
        // job, which ends done; the point erased, the folder adopted given back with its lock.
        let again = ask()?;
        while runner.run_once(&heir) > 0 {}
        let ends = drain(&heir);
        assert!(
            again.error_code().is_none() && ends.iter().all(|end| end.error_code().is_none()),
            "{at:?}: {again:?} {ends:?}"
        );
        assert!(
            ends.iter().any(|end| end.status == Status::Done),
            "{at:?}: {ends:?}"
        );
        assert!(
            heir.checkpoints(&mut StorageCalls::immediate(heir.storage()))?
                .is_empty(),
            "{at:?}"
        );
        assert!(!root_files(&roots)?.contains(&owner_lock), "{at:?}");
    }
    Ok(())
}

#[test]
fn disk_a_registry_without_a_command_never_takes_a_folder_for_empty() -> Outcome {
    static RENDER_ONLY: CommandSet = CommandSet {
        module: Some(ModuleName("ck")),
        commands: &[&CLOSING_RENDER],
        topics: &[],
    };
    let (_folder, roots) = disk("partial");
    let owner = on_disk(&roots, &[&DEMO_SET_OF, &RENDER_ONLY])?;
    let owner_runner = held_jobs(&owner);
    let _demo = left_on_disk(&owner, &owner_runner, "demo.run")?;
    let export = left_on_disk(&owner, &owner_runner, "ck.export")?;
    let owner_lock = format!("{}.lock", owner.checkpoint_token);
    drop(owner_runner);
    drop(owner);
    // A registry with no command that writes checkpoints lists the folders: it finds
    // nothing of its own there, and never takes the folder for empty.
    let blind = on_disk(&roots, &[])?;
    assert!(
        blind
            .checkpoints(&mut StorageCalls::immediate(blind.storage()))?
            .is_empty()
    );
    assert!(
        root_files(&roots)?.contains(&owner_lock),
        "{:?}",
        root_files(&roots)?
    );
    // A registry that knows `ck.export` only lists the folder: it reads, adopts nothing,
    // erases nothing; the folder still holds a point of `demo.run`, its lock file stays.
    let partial = on_disk(&roots, &[&RENDER_ONLY])?;
    let listed = partial.checkpoints(&mut StorageCalls::immediate(partial.storage()))?;
    assert!(
        listed.iter().any(|found| found.path == export),
        "{listed:?}"
    );
    assert!(
        root_files(&roots)?.contains(&owner_lock),
        "{:?}",
        root_files(&roots)?
    );
    // A registry that knows both resumes both: the folder empty, its lock file goes.
    let heir = on_disk(&roots, &[&DEMO_SET_OF, &RENDER_ONLY])?;
    let heir_runner = held_jobs(&heir);
    for path in heir.checkpoints(&mut StorageCalls::immediate(heir.storage()))? {
        let _ = called_at_once(
            &heir,
            &mut interface(),
            "job.resume",
            &format!("{{\"id\":\"{}\"}}", path.path.relative),
        )?;
        while heir_runner.run_once(&heir) > 0 {}
        let _ = drain(&heir);
        // One point left after the first: the lock file stays until the last.
    }
    assert!(!root_files(&roots)?.contains(&owner_lock));
    Ok(())
}

#[test]
fn disk_a_registry_without_points_makes_only_its_lock() -> Outcome {
    let (_folder, roots) = disk("none");
    let registry = on_disk(&roots, &[&DEMO_SET_OF])?;
    assert_eq!(
        root_files(&roots)?,
        [format!("{}.lock", registry.checkpoint_token)]
    );
    Ok(())
}

#[test]
fn a_point_resumed_that_cannot_be_erased_stays_marked_and_says_so() -> Outcome {
    let (storage, registry, runner) = life(Answers::AtOnce)?;
    let path = left_checkpoint(&registry, &runner, &storage)?;
    storage.fail_removes(true);
    let asked = ask_resume(&registry, &mut interface(), &path)?;
    let resume = asked.job.ok_or("the call goes on as a job")?;
    let _ = settle(&registry, &runner, &storage);
    storage.fail_removes(false);
    // The call says it; the point stays, marked: never resumed again by this registry.
    let outcome = registry.job_outcome(resume).ok_or("its outcome")?;
    assert!(
        outcome.warnings.codes().contains(&crate::codes::IO_FAILED),
        "{outcome:?}"
    );
    assert!(checkpoint_files(&storage).contains(&path));
    let again = ask_resume(&registry, &mut interface(), &path)?;
    let ends = settle(&registry, &runner, &storage);
    let end = ends
        .iter()
        .find(|end| end.status != Status::Pending)
        .map_or(again.error_code(), |end| end.error_code());
    assert_eq!(end, Some(crate::codes::BUSY), "{ends:?}");
    Ok(())
}

#[test]
fn resume_of_a_path_not_a_checkpoint_is_refused_before_any_file() -> Outcome {
    let (storage, registry, _runner) = life(Answers::AtOnce)?;
    let token = "0123456789abcdef0123456789abcdef";
    let begun = storage.begun();
    for path in [
        "x".to_owned(),
        "../demo.run/x.ckpt".to_owned(),
        format!("{token}/demo.run/x.txt"),
        format!("{token}/no.such/x.ckpt"),
        format!("{token}/demo.run/.ckpt"),
        format!("{token}x/demo.run/x.ckpt"),
        format!("{token}/demo.run/x.ckpt/y"),
    ] {
        let refused = called_at_once(
            &registry,
            &mut interface(),
            "job.resume",
            &format!("{{\"id\":\"{path}\"}}"),
        )?;
        assert_eq!(
            refused.error_code(),
            Some(crate::codes::INVALID_ARGUMENTS),
            "{path}: {refused:?}"
        );
    }
    assert_eq!(storage.begun(), begun);
    Ok(())
}

// --- The sixth pass: one hold, harvests, a point gone, a folder given back -------------

/// The folder of a dead registry with `points` points of `demo.run`: their paths.
fn dead_folder(
    storage: &std::sync::Arc<crate::persist::MemoryStorage>,
    points: usize,
) -> Outcome<Vec<crate::persist::StoragePath>> {
    let owner = registry_in_memory(storage, &settings())?;
    let owner_runner = held_jobs(&owner);
    let jobs = (0..points)
        .map(|_| start(&owner))
        .collect::<Result<Vec<_>, _>>()?;
    // Each writes its first point, then is cancelled: its point left.
    owner_runner.run_once(&owner);
    for job in jobs {
        owner.cancel_job(job)?;
    }
    let _ = settle(&owner, &owner_runner, storage);
    let paths: Vec<_> = checkpoint_files(storage)
        .into_iter()
        .filter(|path| path.relative.starts_with(&owner.checkpoint_token))
        .collect();
    drop(owner_runner);
    drop(owner);
    Ok(paths)
}

/// The lock file of the folder `token`.
fn lock_of(token: &str) -> Outcome<crate::persist::StoragePath> {
    crate::persist::StoragePath::new(
        crate::persist::StorageRoot::Checkpoint,
        &format!("{token}.lock"),
    )
    .ok_or_else(|| "a path".into())
}

/// Whether the lock of `path` is free now: taken and given back at once, as another
/// registry that adopts its folder would take it.
fn free_now(storage: &crate::persist::MemoryStorage, path: &crate::persist::StoragePath) -> bool {
    use crate::persist::StorageBackend;
    storage.try_lock(path).is_ok_and(|lock| lock.is_some())
}

/// The folder of a dead registry on a storage in memory whose locks exclude, and the registry
/// that inherits it.
struct Inherited {
    /// The storage, its locks exclusive.
    storage: std::sync::Arc<crate::persist::MemoryStorage>,
    /// The points of `demo.run` the dead registry left.
    dead: Vec<crate::persist::StoragePath>,
    /// The lock file of the folder of the first.
    lock: crate::persist::StoragePath,
    /// The registry that inherits the folder, of the settings of the tests.
    heir: Registry,
    /// Its runner.
    runner: std::sync::Arc<HeldJobs>,
}

/// A dead registry's folder of `points` points (`dead_folder`) and its heir.
fn inherited(points: usize) -> Outcome<Inherited> {
    let storage = std::sync::Arc::new(crate::persist::MemoryStorage::new());
    storage.exclusive_locks(true);
    let dead = dead_folder(&storage, points)?;
    let lock = lock_of(&crate::jobs::folder_token(&dead[0]))?;
    let heir = registry_in_memory(&storage, &settings())?;
    let runner = held_jobs(&heir);
    Ok(Inherited {
        storage,
        dead,
        lock,
        heir,
        runner,
    })
}

/// How long the side that gives a folder back is waited for while a claim stands between
/// the adoption and the mark. With the claim in one hold of the table, that side waits on
/// the table and never ends meanwhile: this wait always runs to its end. Split in two
/// holds, it ends at once.
const GAP_WAIT: std::time::Duration = std::time::Duration::from_millis(300);

#[test]
fn adoption_and_mark_in_one_hold_resume_each_point_once() -> Outcome {
    let Inherited {
        storage,
        dead: paths,
        lock,
        heir,
        runner,
    } = inherited(1)?;
    let token = crate::jobs::folder_token(&paths[0]);
    storage.answer_later(true);
    storage.apply_at_release(true);
    // Between the adoption of the folder and the mark of its point, the claim says so and
    // waits until it is told to go on.
    let (at_gap, gap_seen) = std::sync::mpsc::channel::<()>();
    let (gap_done, at_done) = std::sync::mpsc::channel::<()>();
    let at_done = std::sync::Mutex::new(at_done);
    heir.checkpoint_folders
        .lock()
        .map_err(|_| "the table")?
        .between_adoption_and_mark = Some(Box::new(move || {
        let _ = at_gap.send(());
        let _ = at_done.lock().map(|done| done.recv());
    }));
    let _ = ask_resume(&heir, &mut interface(), &paths[0])?;
    let tasks = runner.take_all();
    let freed = std::thread::scope(|scope| -> Outcome<bool> {
        let claim = scope.spawn(|| {
            for task in tasks {
                let _ = heir.step_job(task);
            }
        });
        // Of this scope: on a machine so loaded that the claim is not there in time, the test
        // ends in failure and the claim, told nothing more, goes on.
        let gap_done = gap_done;
        gap_seen.recv_timeout(t3dd_base::test_support::TEST_WAIT_LIMIT)?;
        // The end of another resume of this registry gives the folder back at that moment,
        // on its own thread: only once nothing of it is marked.
        let (given, given_seen) = std::sync::mpsc::channel::<()>();
        let (heir, token) = (&heir, &token);
        let giving = scope.spawn(move || {
            heir.leave_adopted(Some(token), None);
            let _ = given.send(());
        });
        let _ = given_seen.recv_timeout(GAP_WAIT);
        // Another registry tries the lock, never blocked by the table.
        let free = free_now(&storage, &lock);
        let _ = gap_done.send(());
        claim.join().map_err(|_| "the claim")?;
        giving.join().map_err(|_| "the giving back")?;
        Ok(free)
    })?;
    assert!(
        !freed,
        "the folder was given back between its adoption and the mark of its point"
    );
    heir.checkpoint_folders
        .lock()
        .map_err(|_| "the table")?
        .between_adoption_and_mark = None;
    let ends = settle(&heir, &runner, &storage);
    assert!(
        ends.iter().any(|end| end.status == Status::Done),
        "{ends:?}"
    );
    assert_eq!(renders(&heir), 1);
    Ok(())
}

/// While a call gives a folder back, its lock out of the table, a claim of a point of it is
/// marked, never refused by the lock its own registry holds.
#[test]
fn a_claim_while_the_folder_is_given_back_is_never_busy() -> Outcome {
    let Inherited {
        storage,
        dead: paths,
        lock,
        heir,
        ..
    } = inherited(2)?;
    let token = crate::jobs::folder_token(&paths[0]);
    heir.claim_for_resume(&paths[0])?;
    heir.unmark_resuming(&paths[0]);
    let leaving = heir.adoption_to_give_back(&token, false).ok_or("adopted")?;
    assert!(
        heir.adoption_to_give_back(&token, false).is_none(),
        "one call at a time gives a folder back"
    );
    heir.claim_for_resume(&paths[1])?;
    drop(leaving);
    assert!(!free_now(&storage, &lock), "adopted for the second claim");
    heir.unmark_resuming(&paths[1]);
    heir.leave_adopted(Some(&token), None);
    assert!(free_now(&storage, &lock));
    Ok(())
}

/// The points of a folder this registry adopted may be resumed: they are listed, save the one
/// a resume holds.
#[test]
fn the_points_left_of_an_adopted_folder_are_listed() -> Outcome {
    let Inherited {
        dead: paths, heir, ..
    } = inherited(2)?;
    heir.claim_for_resume(&paths[0])?;
    let listed = heir.checkpoints(&mut StorageCalls::immediate(heir.storage()))?;
    let listed: Vec<_> = listed.into_iter().map(|point| point.path).collect();
    assert_eq!(listed, [paths[1].clone()]);
    Ok(())
}

/// A storage that answers later is asked nothing by the freeze nor by the end of a registry:
/// nobody takes its answers. A point written by an operation still under way at that end stays
/// in a folder whose lock file says it: the next registry finds it.
#[test]
fn a_registry_ended_during_a_write_leaves_its_point_to_the_next() -> Outcome {
    let storage = std::sync::Arc::new(crate::persist::MemoryStorage::new());
    storage.exclusive_locks(true);
    storage.answer_later(true);
    let owner = registry_in_memory(&storage, &settings())?;
    let begun = storage.begun();
    let runner = held_jobs(&owner);
    let _ = start(&owner)?;
    // Up to the first point in the storage, its answer not given.
    for _ in 0..1024 {
        if !checkpoint_files(&storage).is_empty() {
            break;
        }
        storage.release();
        let _ = owner.service_storage();
        runner.run_once(&owner);
    }
    let points = checkpoint_files(&storage);
    assert_eq!(points.len(), 1);
    let lock = lock_of(&owner.checkpoint_token)?;
    let before = storage.begun();
    assert!(before > begun);
    drop(runner);
    drop(owner);
    assert_eq!(storage.begun(), before, "nothing asked that nobody reads");
    assert!(storage.snapshot().contains_key(&lock));
    assert!(free_now(&storage, &lock));
    storage.answer_later(false);
    let heir = registry_in_memory(&storage, &settings())?;
    let listed = heir.checkpoints(&mut StorageCalls::immediate(heir.storage()))?;
    assert_eq!(listed.len(), 1);
    assert_eq!(listed[0].path, points[0]);
    Ok(())
}

/// On a storage that answers later, the end of a registry leaves its empty folder and its lock
/// file; the services of the next registry opened there erase them, with no checkpoint written,
/// and leave those of another registry that lives.
#[test]
fn the_next_opening_harvests_a_storage_that_answers_later() -> Outcome {
    let storage = std::sync::Arc::new(crate::persist::MemoryStorage::new());
    storage.exclusive_locks(true);
    storage.answer_later(true);
    let gone = lock_of(&registry_in_memory(&storage, &settings())?.checkpoint_token)?;
    assert!(storage.snapshot().contains_key(&gone), "left by its end");
    let neighbour = registry_in_memory(&storage, &settings())?;
    let lives = lock_of(&neighbour.checkpoint_token)?;
    let next = registry_in_memory(&storage, &settings())?;
    let own = lock_of(&next.checkpoint_token)?;
    for _ in 0..64 {
        next.service_storage();
        storage.release();
    }
    let left = storage.snapshot();
    assert!(!left.contains_key(&gone), "harvested");
    assert!(left.contains_key(&own), "its own stays");
    assert!(
        left.contains_key(&lives),
        "that of a registry that lives stays"
    );
    // Ended: the services after it ask nothing more.
    let begun = storage.begun();
    next.service_storage();
    assert_eq!(storage.begun(), begun);
    Ok(())
}

/// The freeze on a storage that answers later begins nothing.
#[test]
fn a_freeze_asks_nothing_of_a_storage_that_answers_later() -> Outcome {
    let storage = std::sync::Arc::new(crate::persist::MemoryStorage::new());
    storage.answer_later(true);
    let begun = storage.begun();
    let _registry = registry_in_memory(&storage, &settings())?;
    assert_eq!(storage.begun(), begun);
    Ok(())
}

#[test]
fn disk_registries_ended_leave_nothing_and_a_death_at_freeze_is_harvested() -> Outcome {
    let (_folder, roots) = disk("ended");
    for _ in 0..5 {
        let registry = on_disk(&roots, &[&DEMO_SET_OF])?;
        let runner = held_jobs(&registry);
        // One of them writes and erases a point: its folders exist, then go.
        let _ = start(&registry)?;
        while runner.run_once(&registry) > 0 {}
        let _ = drain(&registry);
    }
    let jobs = roots
        .iter()
        .find(|(root, _)| *root == crate::persist::StorageRoot::Checkpoint)
        .map(|(_, path)| path.clone())
        .ok_or("a root")?;
    let left = |jobs: &std::path::Path| -> Result<Vec<String>, std::io::Error> {
        let mut names = Vec::new();
        if let Ok(entries) = std::fs::read_dir(jobs) {
            for entry in entries {
                names.push(entry?.file_name().to_string_lossy().into_owned());
            }
        }
        Ok(names)
    };
    assert_eq!(left(&jobs)?, Vec::<String>::new());
    // A death at a freeze leaves a file made aside, a death later a free lock file of an
    // empty folder: the next freeze harvests both.
    let dead = "0123456789abcdef0123456789abcdef";
    std::fs::create_dir_all(jobs.join(dead))?;
    std::fs::write(jobs.join(format!("{dead}.lock")), b"")?;
    std::fs::write(
        jobs.join(format!("{dead}.lock.fedcba9876543210fedcba9876543210.new")),
        b"",
    )?;
    let registry = on_disk(&roots, &[&DEMO_SET_OF])?;
    assert_eq!(
        left(&jobs)?,
        [format!("{}.lock", registry.checkpoint_token)]
    );
    Ok(())
}

/// A storage that erases a checkpoint at the moment its reading begins, as a resume of
/// another registry would between a listing and its reading.
struct VanishingReads;

impl spied_storage::StorageSpy for VanishingReads {
    fn begin(
        &self,
        storage: &crate::persist::MemoryStorage,
        op: &crate::persist::StorageOp<'_>,
    ) -> Option<crate::persist::StorageStart> {
        if let crate::persist::StorageOp::Read(path) = op
            && path.relative.ends_with(".ckpt")
        {
            let _gone = storage.remove(path);
        }
        None
    }
}

#[test]
fn a_point_gone_between_its_listing_and_its_reading_is_skipped() -> Outcome {
    let storage = std::sync::Arc::new(crate::persist::MemoryStorage::new());
    let _paths = dead_folder(&storage, 1)?;
    let reader = registry_on_storage(
        Box::new(spied_storage::Spied {
            inner: std::sync::Arc::clone(&storage),
            spy: VanishingReads,
        }),
        &settings(),
        &[&DEMO_SET_OF],
    )?;
    let listed = reader.checkpoints(&mut StorageCalls::immediate(reader.storage()))?;
    assert!(listed.is_empty(), "{listed:?}");
    Ok(())
}

#[test]
fn an_adopted_folder_waiting_on_the_storage_stays_adopted_until_given_back() -> Outcome {
    for answers in BOTH {
        let Inherited {
            storage,
            dead: paths,
            lock,
            heir,
            runner,
        } = inherited(1)?;
        let token = crate::jobs::folder_token(&paths[0]);
        storage.answer_later(answers == Answers::AtRelease);
        storage.apply_at_release(answers == Answers::AtRelease);
        let call = ask_resume(&heir, &mut interface(), &paths[0])?
            .job
            .ok_or("the call goes on as a job")?;
        let mut ends = Vec::new();
        for _ in 0..1024 {
            let moved = round(&heir, &runner, &storage, &mut ends);
            // While the job runs and its folder is not given back yet (its lock file, erased
            // last, still there), its giving back waiting on the storage included, another
            // registry that would adopt it is refused its lock. The job of the call is the job
            // resumed: it runs on after the folder is given back.
            if heir
                .job_info(call)
                .is_some_and(|info| !info.state.is_over())
                && storage.snapshot().contains_key(&lock)
            {
                assert!(
                    !free_now(&storage, &lock),
                    "{answers:?}: the folder freed while its resume runs"
                );
            }
            if !moved {
                break;
            }
        }
        assert!(
            ends.iter().any(|end| end.status == Status::Done),
            "{answers:?}: {ends:?}"
        );
        // The folder empty, given back: its lock file gone.
        let locks: Vec<_> = storage
            .snapshot()
            .into_keys()
            .filter(|file| file.relative == format!("{token}.lock"))
            .collect();
        assert_eq!(locks, Vec::new(), "{answers:?}");
    }
    Ok(())
}

#[test]
fn a_folder_that_cannot_be_given_back_is_a_warning_never_the_error_of_the_call() -> Outcome {
    let storage = std::sync::Arc::new(crate::persist::MemoryStorage::new());
    let paths = dead_folder(&storage, 1)?;
    let heir = registry_in_memory(&storage, &settings())?;
    let runner = held_jobs(&heir);
    storage.fail_removes_ending(Some(".lock"));
    let asked = ask_resume(&heir, &mut interface(), &paths[0])?;
    let resume = asked.job.ok_or("the call goes on as a job")?;
    let ends = settle(&heir, &runner, &storage);
    storage.fail_removes_ending(None);
    assert!(
        ends.iter().any(|end| end.status == Status::Done),
        "{ends:?}"
    );
    let outcome = heir.job_outcome(resume).ok_or("its outcome")?;
    assert_ne!(outcome.status, Status::Failed, "{outcome:?}");
    assert!(
        outcome.warnings.codes().contains(&crate::codes::IO_FAILED),
        "{outcome:?}"
    );
    Ok(())
}

#[test]
fn housekeeping_never_erases_a_point_a_resume_holds() -> Outcome {
    let storage = std::sync::Arc::new(crate::persist::MemoryStorage::new());
    let mut one = settings();
    one.job_checkpoint_kept = 1;
    let registry = registry_in_memory(&storage, &one)?;
    let runner = held_jobs(&registry);
    let path = left_checkpoint(&registry, &runner, &storage)?;
    // The resume holds the point, its reading waiting.
    storage.answer_later(true);
    storage.apply_at_release(true);
    let _ = ask_resume(&registry, &mut interface(), &path)?;
    runner.run_once(&registry);
    assert!(storage.unanswered() > 0);
    // A housekeeping forced meanwhile, at once: another job writes its first point and
    // keeps the folder at one.
    storage.answer_later(false);
    let _ = start(&registry)?;
    runner.run_once(&registry);
    assert!(
        checkpoint_files(&storage).contains(&path),
        "the housekeeping erased the point a resume holds"
    );
    let ends = settle(&registry, &runner, &storage);
    let resumed = finals_of(&ends);
    assert!(
        resumed.iter().all(|end| end.error_code().is_none()),
        "{ends:?}"
    );
    assert_eq!(storage.unanswered(), 0, "{ends:?}");
    Ok(())
}

#[test]
fn a_job_refused_after_a_wake_ends_through_its_last_step() -> Outcome {
    let RefusingSetup {
        storage,
        registry,
        inner,
        runner,
    } = refusing_registry("demo.run")?;
    // Its first checkpoint written, its next step waits on the storage.
    let job = start(&registry)?;
    until_written(&registry, &inner, &storage)?;
    storage.answer_later(true);
    storage.apply_at_release(true);
    inner.run_once(&registry);
    // Woken, the runner refuses it: it ends through its last step, by its log.
    runner.set_refusing(true);
    let _ = settle(&registry, &inner, &storage);
    assert_eq!(
        registry.job_info(job).map(|info| info.state),
        Some(JobState::Failed)
    );
    assert_eq!(checkpoint_files(&storage), Vec::new());
    assert_eq!(storage.unanswered(), 0);
    Ok(())
}

#[test]
fn disk_an_owner_frozen_while_others_list_and_resume_is_never_adopted() -> Outcome {
    for _ in 0..50 {
        let (_folder, roots) = disk("frozen");
        let other = on_disk(&roots, &[&DEMO_SET_OF])?;
        let other_runner = held_jobs(&other);
        let done = std::sync::atomic::AtomicBool::new(false);
        std::thread::scope(|scope| -> Outcome {
            let owner_side = scope.spawn(|| -> Result<Registry, String> {
                // Raised as the owner's side ends, by its end, a failure or a panic: the other
                // side stops listing.
                let owner_done = Lift::releasing(&done);
                let owner = on_disk(&roots, &[&DEMO_SET_OF]).map_err(|error| error.to_string())?;
                let owner_runner = held_jobs(&owner);
                let job = start(&owner).map_err(|error| error.to_string())?;
                owner_runner.run_once(&owner);
                owner.cancel_job(job).map_err(|error| error.to_string())?;
                while owner_runner.run_once(&owner) > 0 {}
                let _ = drain(&owner);
                drop(owner_done);
                Ok(owner)
            });
            // Meanwhile the other lists the folders and resumes what it finds.
            while !done.load(std::sync::atomic::Ordering::Acquire) {
                if let Ok(found) = other.checkpoints(&mut StorageCalls::immediate(other.storage()))
                {
                    for checkpoint in found {
                        let _ = ask_resume(&other, &mut interface(), &checkpoint.path);
                        while other_runner.run_once(&other) > 0 {}
                        let _ = drain(&other);
                    }
                }
            }
            let owner = owner_side.join().map_err(|_| "the owner's side")??;
            // The owner lives: nothing of it was resumed by the other.
            assert_eq!(renders(&other), 0);
            assert_eq!(
                owner
                    .checkpoints(&mut StorageCalls::immediate(owner.storage()))?
                    .len(),
                1
            );
            Ok(())
        })?;
    }
    Ok(())
}

// --- The seventh pass: runs again read again, harvests read first, no copies ----------

/// Asks `command` with `args`: its job.
fn ask_job(registry: &Registry, command: &str, args: &str) -> Outcome<crate::ids::JobId> {
    Ok(called_at_once(registry, &mut interface(), command, args)?
        .job
        .ok_or("a job")?)
}

#[test]
fn a_housekeeping_run_again_reads_again_and_a_dead_point_stays() -> Outcome {
    for answers in BOTH {
        for old_point in [false, true] {
            let storage = std::sync::Arc::new(crate::persist::MemoryStorage::new());
            storage.exclusive_locks(true);
            let mut values = settings();
            if old_point {
                values.job_checkpoint_kept = 1;
            }
            let registry = registry_in_memory(&storage, &values)?;
            let runner = held_jobs(&registry);
            // A point of its own the housekeeping of the next chooses, its erasing waiting.
            let old = if old_point {
                Some(left_checkpoint(&registry, &runner, &storage)?)
            } else {
                None
            };
            // A dead folder made after its freeze: its housekeeping visits it.
            let dead = dead_folder(&storage, 1)?;
            let lock = lock_of(&crate::jobs::folder_token(&dead[0]))?;
            storage.answer_later(answers == Answers::AtRelease);
            storage.apply_at_release(answers == Answers::AtRelease);
            let job = start(&registry)?;
            let ends = settle(&registry, &runner, &storage);
            let case = format!("{answers:?}, old point {old_point}");
            assert_eq!(
                registry.job_info(job).map(|info| info.state),
                Some(JobState::Finished),
                "{case}: {ends:?}"
            );
            assert!(checkpoint_files(&storage).contains(&dead[0]), "{case}");
            assert!(storage.snapshot().contains_key(&lock), "{case}");
            if let Some(old) = old {
                assert!(!checkpoint_files(&storage).contains(&old), "{case}");
            }
            assert_eq!(storage.unanswered(), 0, "{case}");
        }
    }
    Ok(())
}

/// The operations a job of `ck.points.generate` asks of the storage for each of its
/// `points` points, one step each, the storage answering at once.
fn point_costs(
    registry: &Registry,
    runner: &HeldJobs,
    storage: &crate::persist::MemoryStorage,
    points: u32,
) -> Outcome<Vec<u64>> {
    let job = ask_job(
        registry,
        "ck.points.generate",
        &format!("{{\"value\":{points}}}"),
    )?;
    let mut costs = Vec::new();
    for _ in 0..points {
        let begun = storage.begun();
        runner.run_once(registry);
        costs.push(storage.begun() - begun);
    }
    let _ = drain(registry);
    assert_eq!(
        registry.job_info(job).map(|info| info.state),
        Some(JobState::Finished)
    );
    Ok(costs)
}

#[test]
fn a_dead_folder_with_points_is_read_once_and_never_locked() -> Outcome {
    for answers in BOTH {
        let storage = std::sync::Arc::new(crate::persist::MemoryStorage::new());
        storage.exclusive_locks(true);
        let registry = registry_in_memory(&storage, &settings())?;
        let runner = held_jobs(&registry);
        // Dead after the freeze: the first housekeeping finds it.
        let dead = dead_folder(&storage, 2)?;
        let lock = lock_of(&crate::jobs::folder_token(&dead[0]))?;
        storage.answer_later(answers == Answers::AtRelease);
        storage.apply_at_release(answers == Answers::AtRelease);
        let before = storage.locks_tried();
        let job = ask_job(&registry, "ck.points.generate", "{\"value\":10}")?;
        let mut ends = Vec::new();
        let mut probes = 0;
        for _ in 0..4096 {
            // Another registry that adopts the dead folder now takes its lock: never
            // refused.
            probes += 1;
            assert!(
                free_now(&storage, &lock),
                "{answers:?}: the dead folder locked by a housekeeping"
            );
            if !round(&registry, &runner, &storage, &mut ends) {
                break;
            }
        }
        assert_eq!(
            registry.job_info(job).map(|info| info.state),
            Some(JobState::Finished),
            "{answers:?}: {ends:?}"
        );
        // Ten points written, not one lock tried by the registry: only the probes.
        assert_eq!(storage.locks_tried() - before, probes, "{answers:?}");
        for point in &dead {
            assert!(checkpoint_files(&storage).contains(point), "{answers:?}");
        }
    }
    // Read by the first housekeeping only: each point after costs the same, less.
    let storage = std::sync::Arc::new(crate::persist::MemoryStorage::new());
    storage.exclusive_locks(true);
    let registry = registry_in_memory(&storage, &settings())?;
    let runner = held_jobs(&registry);
    let _dead = dead_folder(&storage, 2)?;
    let before = storage.locks_tried();
    let costs = point_costs(&registry, &runner, &storage, 10)?;
    assert_eq!(storage.locks_tried(), before);
    assert!(costs[0] > costs[1], "{costs:?}");
    // The last step erases the point as well.
    let middle = &costs[1..costs.len() - 1];
    assert!(middle.iter().all(|cost| *cost == costs[1]), "{costs:?}");
    Ok(())
}

#[test]
fn a_living_neighbour_is_tried_once() -> Outcome {
    let storage = std::sync::Arc::new(crate::persist::MemoryStorage::new());
    storage.exclusive_locks(true);
    let registry = registry_in_memory(&storage, &settings())?;
    let runner = held_jobs(&registry);
    // A neighbour that lives, with no point, frozen after: its lock is held.
    let _neighbour = registry_in_memory(&storage, &settings())?;
    let before = storage.locks_tried();
    let costs = point_costs(&registry, &runner, &storage, 10)?;
    // Its lock tried by the first housekeeping only; each point after costs the same, less.
    assert_eq!(storage.locks_tried() - before, 1);
    assert!(costs[0] > costs[1], "{costs:?}");
    // The last step erases the point as well.
    let middle = &costs[1..costs.len() - 1];
    assert!(middle.iter().all(|cost| *cost == costs[1]), "{costs:?}");
    Ok(())
}

/// A storage that watches what is asked of it: the readings of checkpoints, the writings of
/// resume records, the listings of the folder of `ck.points.generate`, the `sync` of each
/// locked write; and that fails its tries of locks on demand.
struct Watching {
    point_reads: std::sync::atomic::AtomicUsize,
    records: std::sync::atomic::AtomicUsize,
    point_lists: std::sync::atomic::AtomicUsize,
    syncs: std::sync::Mutex<Vec<bool>>,
    fail_locks: std::sync::atomic::AtomicBool,
}

impl Watching {
    fn over(
        inner: &std::sync::Arc<crate::persist::MemoryStorage>,
    ) -> std::sync::Arc<spied_storage::Spied<Self>> {
        std::sync::Arc::new(spied_storage::Spied {
            inner: std::sync::Arc::clone(inner),
            spy: Self {
                point_reads: std::sync::atomic::AtomicUsize::new(0),
                records: std::sync::atomic::AtomicUsize::new(0),
                point_lists: std::sync::atomic::AtomicUsize::new(0),
                syncs: std::sync::Mutex::new(Vec::new()),
                fail_locks: std::sync::atomic::AtomicBool::new(false),
            },
        })
    }

    fn syncs(&self) -> Vec<bool> {
        self.syncs
            .lock()
            .map(|syncs| syncs.clone())
            .unwrap_or_default()
    }
}

impl spied_storage::StorageSpy for Watching {
    fn begin(
        &self,
        _storage: &crate::persist::MemoryStorage,
        op: &crate::persist::StorageOp<'_>,
    ) -> Option<crate::persist::StorageStart> {
        use std::sync::atomic::Ordering::Relaxed;
        match op {
            crate::persist::StorageOp::Read(path) if path.relative.ends_with(".ckpt") => {
                self.point_reads.fetch_add(1, Relaxed);
            }
            crate::persist::StorageOp::Write { path, .. }
                if path.relative.starts_with("pending/") =>
            {
                self.records.fetch_add(1, Relaxed);
            }
            crate::persist::StorageOp::List(folder)
                if folder.relative.ends_with("/ck.points.generate") =>
            {
                self.point_lists.fetch_add(1, Relaxed);
            }
            _ => {}
        }
        None
    }

    fn lock(
        &self,
        asked: spied_storage::LockAsked<'_>,
    ) -> Result<(), crate::persist::StorageError> {
        match asked {
            spied_storage::LockAsked::Try(path)
                if self.fail_locks.load(std::sync::atomic::Ordering::Relaxed) =>
            {
                return Err(crate::persist::StorageError {
                    path: path.to_text(),
                    cause: "failure of test".to_owned(),
                    not_found: false,
                    waiting: false,
                    keeps_no_lock: false,
                });
            }
            spied_storage::LockAsked::Write { sync, .. } => {
                if let Ok(mut syncs) = self.syncs.lock() {
                    syncs.push(sync);
                }
            }
            _ => {}
        }
        Ok(())
    }
}

/// A registry over a watching storage.
fn watched_registry(
    watching: &std::sync::Arc<spied_storage::Spied<Watching>>,
) -> Outcome<Registry> {
    registry_on_storage(
        Box::new(std::sync::Arc::clone(watching)),
        &settings(),
        &[&DEMO_SET_OF, &CLOSING_SET],
    )
}

#[test]
fn a_point_is_written_without_record_nor_reading_the_previous_one() -> Outcome {
    let storage = std::sync::Arc::new(crate::persist::MemoryStorage::new());
    let watching = Watching::over(&storage);
    let registry = watched_registry(&watching)?;
    let runner = held_jobs(&registry);
    let costs = point_costs(&registry, &runner, &storage, 10)?;
    use std::sync::atomic::Ordering::Relaxed;
    assert_eq!(watching.spy.point_reads.load(Relaxed), 0);
    assert_eq!(watching.spy.records.load(Relaxed), 0);
    // Its folder listed once per point: the same operations for each.
    assert_eq!(watching.spy.point_lists.load(Relaxed), 10);
    let middle = &costs[..costs.len() - 1];
    assert!(middle.iter().all(|cost| *cost == costs[0]), "{costs:?}");
    Ok(())
}

#[test]
fn a_write_asks_the_storage_its_sync() -> Outcome {
    let file = crate::persist::StoragePath::new(crate::persist::StorageRoot::Project, "a.toml")
        .ok_or("a path")?;
    for sync in [
        crate::settings::PersistSync::None,
        crate::settings::PersistSync::Full,
    ] {
        for keeps_copies in [false, true] {
            let storage = std::sync::Arc::new(crate::persist::MemoryStorage::new());
            let watching = Watching::over(&storage);
            let options = crate::persist::PersistOptions {
                sync,
                backups_kept: 5,
                keeps_copies,
                cut: None,
            };
            for bytes in [&b"one"[..], &b"two"[..]] {
                crate::persist::replace_files(
                    &mut StorageCalls::immediate(watching.as_ref()),
                    &[crate::persist::FileWrite { path: &file, bytes }],
                    &options,
                )?;
            }
            let syncs = watching.spy.syncs();
            assert!(!syncs.is_empty());
            assert!(
                syncs
                    .iter()
                    .all(|asked| *asked == (sync == crate::settings::PersistSync::Full)),
                "{sync:?}, copies {keeps_copies}: {syncs:?}"
            );
        }
    }
    Ok(())
}

#[test]
fn a_dead_folder_kept_for_another_file_is_tried_once() -> Outcome {
    let storage = std::sync::Arc::new(crate::persist::MemoryStorage::new());
    storage.exclusive_locks(true);
    let registry = registry_in_memory(&storage, &settings())?;
    let runner = held_jobs(&registry);
    // Dead after the freeze, with no point and a file of another kind.
    let dead = "0123456789abcdef0123456789abcdef";
    storage
        .write(&lock_of(dead)?, b"")
        .map_err(crate::persist::io)?;
    storage
        .write(
            &crate::persist::StoragePath::new(
                crate::persist::StorageRoot::Checkpoint,
                &format!("{dead}/demo.run/notes.txt"),
            )
            .ok_or("a path")?,
            b"kept",
        )
        .map_err(crate::persist::io)?;
    let before = storage.locks_tried();
    let costs = point_costs(&registry, &runner, &storage, 10)?;
    // Its lock tried by the first housekeeping only, the folder kept; each point after
    // costs the same, less.
    assert_eq!(storage.locks_tried() - before, 1);
    assert!(storage.snapshot().contains_key(&lock_of(dead)?));
    assert!(costs[0] > costs[1], "{costs:?}");
    let middle = &costs[1..costs.len() - 1];
    assert!(middle.iter().all(|cost| *cost == costs[1]), "{costs:?}");
    Ok(())
}

/// A job of `ck.points.generate` of three points: its first step run with `first` set,
/// the others after `first` cleared.
fn three_points_after(registry: &Registry, runner: &HeldJobs, set: &dyn Fn(bool)) -> Outcome {
    let job = ask_job(registry, "ck.points.generate", "{\"value\":3}")?;
    set(true);
    runner.run_once(registry);
    set(false);
    while runner.run_once(registry) > 0 {}
    let _ = drain(registry);
    assert_eq!(
        registry.job_info(job).map(|info| info.state),
        Some(JobState::Finished)
    );
    Ok(())
}

#[test]
fn a_try_of_a_lock_that_fails_is_tried_again() -> Outcome {
    let storage = std::sync::Arc::new(crate::persist::MemoryStorage::new());
    storage.exclusive_locks(true);
    let watching = Watching::over(&storage);
    let registry = watched_registry(&watching)?;
    let runner = held_jobs(&registry);
    // Dead after the freeze, empty: only its lock file.
    let lock = lock_of("0123456789abcdef0123456789abcdef")?;
    storage.write(&lock, b"").map_err(crate::persist::io)?;
    // The first housekeeping cannot try its lock; the next harvests it.
    three_points_after(&registry, &runner, &|fail| {
        watching
            .spy
            .fail_locks
            .store(fail, std::sync::atomic::Ordering::Relaxed);
    })?;
    assert!(!storage.snapshot().contains_key(&lock));
    Ok(())
}

#[test]
fn an_erasing_that_fails_is_tried_again() -> Outcome {
    let storage = std::sync::Arc::new(crate::persist::MemoryStorage::new());
    storage.exclusive_locks(true);
    let registry = registry_in_memory(&storage, &settings())?;
    let runner = held_jobs(&registry);
    // Dead after the freeze, with only the temporary of a write cut halfway.
    let dead = "0123456789abcdef0123456789abcdef";
    let lock = lock_of(dead)?;
    storage.write(&lock, b"").map_err(crate::persist::io)?;
    storage
        .write(
            &crate::persist::StoragePath::new(
                crate::persist::StorageRoot::Checkpoint,
                &format!("{dead}/demo.run/.1-1.ckpt.b0-1.t3dd-writing"),
            )
            .ok_or("a path")?,
            b"half",
        )
        .map_err(crate::persist::io)?;
    // The first housekeeping cannot erase the temporary; the next harvests the folder.
    three_points_after(&registry, &runner, &|fail| {
        storage.fail_removes_ending(fail.then_some("t3dd-writing"));
    })?;
    assert!(!storage.snapshot().contains_key(&lock));
    Ok(())
}

#[test]
fn a_checkpoint_keeps_no_copy() -> Outcome {
    for answers in BOTH {
        let (storage, registry, runner) = life(answers)?;
        let job = ask_job(&registry, "ck.points.generate", "{\"value\":5}")?;
        let ends = settle(&registry, &runner, &storage);
        assert_eq!(
            registry.job_info(job).map(|info| info.state),
            Some(JobState::Finished),
            "{answers:?}: {ends:?}"
        );
        let copies: Vec<_> = storage
            .snapshot()
            .into_keys()
            .filter(|path| {
                path.root == crate::persist::StorageRoot::Backup
                    && path.relative.starts_with("copies/")
                    && path.relative.contains(".ckpt")
            })
            .collect();
        assert_eq!(copies, Vec::new(), "{answers:?}");
    }
    Ok(())
}

/// One round with the steps of the job `last` run after all the others; `true` when
/// anything moved.
#[expect(
    clippy::vec_box,
    reason = "the box of a call moves between the queues and tables, never copied nor freed on the frame"
)]
fn round_with_last(
    registry: &Registry,
    runner: &HeldJobs,
    storage: &crate::persist::MemoryStorage,
    last: crate::ids::JobId,
    answers: &mut Vec<Box<crate::envelope::Envelope>>,
) -> bool {
    round_probing(registry, runner, storage, last, answers, &mut || {})
}

/// One round with the steps of the job `last` run after all the others, `probe` called
/// between; `true` when anything moved.
#[expect(
    clippy::vec_box,
    reason = "the box of a call moves between the queues and tables, never copied nor freed on the frame"
)]
fn round_probing(
    registry: &Registry,
    runner: &HeldJobs,
    storage: &crate::persist::MemoryStorage,
    last: crate::ids::JobId,
    answers: &mut Vec<Box<crate::envelope::Envelope>>,
    probe: &mut dyn FnMut(),
) -> bool {
    let mut taken = runner.take_all();
    taken.sort_by_key(|task| task.id() == last);
    let ran = taken.len();
    let mut probed = false;
    for task in taken {
        if task.id() == last && !probed {
            probe();
            probed = true;
        }
        if let JobPoll::Continue(task) = registry.step_job(task) {
            runner.hold(task);
        }
    }
    if !probed {
        probe();
    }
    let released = storage.release();
    let woken = registry.service_storage();
    answers.extend(drain(registry));
    ran > 0 || released > 0 || woken > 0 || storage.held() > 0
}

#[test]
fn a_resume_giving_its_folder_back_claims_nothing_again() -> Outcome {
    let Inherited {
        storage,
        dead,
        lock,
        heir,
        runner,
    } = inherited(1)?;
    storage.answer_later(true);
    storage.apply_at_release(true);
    let _ = ask_resume(&heir, &mut interface(), &dead[0])?;
    let mut answers = Vec::new();
    // Until its job started and its point erased; one round more: its mark given back, the
    // folder giving back waits on the storage.
    for _ in 0..64 {
        if !checkpoint_files(&storage).contains(&dead[0]) {
            break;
        }
        round(&heir, &runner, &storage, &mut answers);
    }
    assert!(!checkpoint_files(&storage).contains(&dead[0]));
    round(&heir, &runner, &storage, &mut answers);
    assert!(
        answers
            .iter()
            .all(|answer| answer.status == Status::Pending),
        "{answers:?}"
    );
    // A second resume of the same point marks it, its reading waiting; the first runs
    // again before it, the mark held.
    let second = ask_resume(&heir, &mut interface(), &dead[0])?
        .job
        .ok_or("the call goes on as a job")?;
    for _ in 0..1024 {
        if !round_with_last(&heir, &runner, &storage, second, &mut answers) {
            break;
        }
    }
    // The first answers that its job started; the second, that the point is gone: neither
    // is told the point is held.
    let ends = finals_of(&answers);
    assert!(
        ends.iter()
            .all(|end| end.error_code() != Some(crate::codes::BUSY)),
        "{ends:?}"
    );
    assert!(
        ends.iter()
            .any(|end| end.status == Status::Done && end.job.is_some()),
        "{ends:?}"
    );
    assert_eq!(renders(&heir), 1);
    // The first gave the folder back to its end, by the same operations at each run: the
    // folder empty, its lock file gone, free; no answer left with the storage.
    assert!(!storage.snapshot().contains_key(&lock));
    assert!(free_now(&storage, &lock));
    assert_eq!(storage.unanswered(), 0);
    Ok(())
}

#[test]
fn disk_a_harvest_erases_a_cut_write_and_keeps_a_folder_with_another_file() -> Outcome {
    let (_folder, roots) = disk("leftovers");
    let jobs = roots
        .iter()
        .find(|(root, _)| *root == crate::persist::StorageRoot::Checkpoint)
        .map(|(_, path)| path.clone())
        .ok_or("a root")?;
    // A folder left with only the temporary of a write cut halfway; another with a file of
    // another kind.
    let cut = "0123456789abcdef0123456789abcdef";
    let other = "fedcba9876543210fedcba9876543210";
    std::fs::create_dir_all(jobs.join(cut).join("demo.run"))?;
    std::fs::write(
        jobs.join(cut)
            .join("demo.run")
            .join(".1-1.ckpt.b0-1.t3dd-writing"),
        b"half",
    )?;
    std::fs::write(jobs.join(format!("{cut}.lock")), b"")?;
    std::fs::create_dir_all(jobs.join(other).join("demo.run"))?;
    std::fs::write(jobs.join(other).join("demo.run").join("notes.txt"), b"kept")?;
    std::fs::write(jobs.join(format!("{other}.lock")), b"")?;
    let registry = on_disk(&roots, &[&DEMO_SET_OF])?;
    let mut left = root_files(&roots)?;
    left.sort();
    let mut expected = vec![
        format!("{}.lock", registry.checkpoint_token),
        format!("{other}.lock"),
    ];
    expected.sort();
    assert_eq!(left, expected);
    assert!(!jobs.join(cut).exists());
    assert!(jobs.join(other).join("demo.run").join("notes.txt").exists());
    Ok(())
}

/// A resume of the point `path` on `heir` run until its point is erased and one round more:
/// its folder giving back waits on the storage. Its call.
#[expect(
    clippy::vec_box,
    reason = "the box of a call moves between the queues and tables, never copied nor freed on the frame"
)]
fn until_giving_back(
    heir: &Registry,
    runner: &HeldJobs,
    storage: &crate::persist::MemoryStorage,
    path: &crate::persist::StoragePath,
    answers: &mut Vec<Box<crate::envelope::Envelope>>,
) -> Outcome<crate::ids::JobId> {
    let call = ask_resume(heir, &mut interface(), path)?
        .job
        .ok_or("the call goes on as a job")?;
    for _ in 0..64 {
        if !checkpoint_files(storage).contains(path) {
            break;
        }
        round(heir, runner, storage, answers);
    }
    assert!(!checkpoint_files(storage).contains(path));
    round(heir, runner, storage, answers);
    assert!(storage.unanswered() > 0);
    Ok(call)
}

#[test]
fn a_resume_cancelled_while_its_folder_giving_back_waits_gives_it_back() -> Outcome {
    let Inherited {
        storage,
        dead,
        lock,
        heir,
        runner,
    } = inherited(1)?;
    storage.answer_later(true);
    storage.apply_at_release(true);
    let mut answers = Vec::new();
    let call = until_giving_back(&heir, &runner, &storage, &dead[0], &mut answers)?;
    assert!(!free_now(&storage, &lock));
    // Cancelled during the wait: at its end, the folder is given back, no answer left.
    heir.cancel_job(call)?;
    let _ = settle(&heir, &runner, &storage);
    assert!(free_now(&storage, &lock));
    assert_eq!(storage.unanswered(), 0);
    Ok(())
}

#[test]
fn a_folder_given_back_stays_adopted_while_another_resume_holds_a_point_of_it() -> Outcome {
    let Inherited {
        storage,
        dead,
        lock,
        heir,
        runner,
    } = inherited(2)?;
    storage.answer_later(true);
    storage.apply_at_release(true);
    let mut answers = Vec::new();
    let _first = until_giving_back(&heir, &runner, &storage, &dead[0], &mut answers)?;
    // A second resume of the other point marks it, its reading waiting; the first ends
    // its giving back meanwhile.
    let second = ask_resume(&heir, &mut interface(), &dead[1])?
        .job
        .ok_or("the call goes on as a job")?;
    let mut seen_held = 0;
    for _ in 0..1024 {
        let mut probe = || {
            if heir.holds_point(&dead[1]) {
                seen_held += 1;
                assert!(
                    !free_now(&storage, &lock),
                    "the folder given back while a resume holds a point of it"
                );
            }
        };
        if !round_probing(&heir, &runner, &storage, second, &mut answers, &mut probe) {
            break;
        }
    }
    assert!(seen_held > 0);
    let ends = finals_of(&answers);
    assert!(
        ends.iter().all(|end| end.error_code().is_none()),
        "{ends:?}"
    );
    assert_eq!(renders(&heir), 2);
    assert!(free_now(&storage, &lock));
    assert_eq!(storage.unanswered(), 0);
    Ok(())
}

// --- One place for a resume (docs/specs/P1-coeur-du-moteur/007-commandes-et-pilotage/005-commandes-la-porte-unique-et-l-enveloppe.md §3.7.3) ------------

/// The settings of the tests with one place for the jobs: `job.max_running` at 1.
fn one_place() -> crate::settings::CommandSettingsValues {
    let mut one = settings();
    one.job_max_running = 1;
    one
}

/// The final answers among `answers`: those that are not `pending`.
fn finals_of(answers: &[Box<crate::envelope::Envelope>]) -> Vec<&crate::envelope::Envelope> {
    answers
        .iter()
        .filter(|answer| answer.status != Status::Pending)
        .map(AsRef::as_ref)
        .collect()
}

/// The statuses of the final answers among `answers`.
fn final_statuses(answers: &[Box<crate::envelope::Envelope>]) -> Vec<Status> {
    finals_of(answers).iter().map(|end| end.status).collect()
}

/// The error codes of the final answers among `answers`.
fn final_codes(answers: &[Box<crate::envelope::Envelope>]) -> Vec<Option<t3dd_base::ErrorCode>> {
    finals_of(answers)
        .iter()
        .map(|end| end.error_code())
        .collect()
}

/// Asks again to resume from `path`, gone with its mark: the call ends `not_found`, never
/// `busy`.
fn assert_resumed_not_found(
    registry: &Registry,
    runner: &HeldJobs,
    storage: &crate::persist::MemoryStorage,
    path: &crate::persist::StoragePath,
) -> Outcome {
    let _ = ask_resume(registry, &mut interface(), path)?;
    let _ = settle_ending(registry, runner, storage, crate::codes::NOT_FOUND);
    Ok(())
}

/// The command of rank `name` of `registry`.
fn rank_of(registry: &Registry, name: &str) -> Outcome<u32> {
    registry
        .find(name)
        .map(|id| id.0)
        .ok_or_else(|| format!("no command {name}").into())
}

/// The `job.finished` heard of the job `job` since the listening began: their invocations, as
/// a record writes them, and their state words.
fn finished_of(
    registry: &Registry,
    heard: &mut (Vec<crate::events::TopicId>, crate::events::EventSorter),
    job: crate::ids::JobId,
) -> Vec<((u64, u32), u64)> {
    let (topics, sorter) = heard;
    registry.sort_events(sorter);
    let read = registry.read_events(topics, 0, 256);
    read.events
        .iter()
        .filter(|event| event.payload[0] == job.raw().to_word())
        .map(|event| (event.invocation, event.payload[1]))
        .collect()
}

/// The invocation of `envelope`, as a record writes it.
fn invocation_word(envelope: &crate::envelope::Envelope) -> (u64, u32) {
    (
        envelope.invocation.source.to_word(),
        envelope.invocation.seq,
    )
}

/// A job of `ck.run` cancelled once its checkpoint is written and its answer still awaited:
/// its point, left. The storage answers at once again after.
fn left_closing_run(
    registry: &Registry,
    runner: &HeldJobs,
    storage: &crate::persist::MemoryStorage,
) -> Outcome<crate::persist::StoragePath> {
    // Each operation applied at once, answered later.
    storage.answer_later(true);
    let job = ask_job(registry, "ck.run", "{}")?;
    for _ in 0..64 {
        runner.run_once(registry);
        if checkpoint_files(storage)
            .iter()
            .any(|path| path.relative.contains("/ck.run/"))
        {
            break;
        }
        storage.release();
        registry.service_storage();
    }
    registry.cancel_job(job)?;
    let _ = settle(registry, runner, storage);
    storage.answer_later(false);
    checkpoint_files(storage)
        .into_iter()
        .find(|path| path.relative.contains("/ck.run/"))
        .ok_or_else(|| "a checkpoint of ck.run".into())
}

#[test]
fn a_resume_runs_with_one_place() -> Outcome {
    for answers in BOTH {
        let (storage, registry, runner) = life_with(answers, &one_place())?;
        let path = left_checkpoint(&registry, &runner, &storage)?;
        let asked = ask_resume(&registry, &mut interface(), &path)?;
        assert_eq!(asked.status, Status::Pending, "{answers:?}: {asked:?}");
        let ends = settle(&registry, &runner, &storage);
        assert_eq!(
            final_statuses(&ends),
            [Status::Done],
            "{answers:?}: {ends:?}"
        );
        assert_eq!(checkpoint_files(&storage), Vec::new(), "{answers:?}");
        assert_eq!(storage.unanswered(), 0, "{answers:?}");
    }
    Ok(())
}

#[test]
fn a_resume_answers_busy_while_the_one_place_is_taken() -> Outcome {
    let (storage, registry, runner) = life_with(Answers::AtOnce, &one_place())?;
    let path = left_checkpoint(&registry, &runner, &storage)?;
    // Another job holds the one place.
    let other = start(&registry)?;
    let begun = storage.begun();
    let refused = ask_resume(&registry, &mut interface(), &path)?;
    // `busy`, with the delay of its track, as any command that opens a job; the point neither
    // marked nor read.
    assert_eq!(
        refused.error,
        Some(registry.busy(TrackId::MAIN)),
        "{refused:?}"
    );
    assert_eq!(storage.begun(), begun);
    assert!(!registry.holds_point(&path));
    // The other job over, the same resume starts and ends.
    registry.cancel_job(other)?;
    let _ = settle(&registry, &runner, &storage);
    let asked = ask_resume(&registry, &mut interface(), &path)?;
    assert_eq!(asked.status, Status::Pending, "{asked:?}");
    let ends = settle(&registry, &runner, &storage);
    assert_eq!(final_statuses(&ends), [Status::Done], "{ends:?}");
    assert_eq!(checkpoint_files(&storage), Vec::new());
    Ok(())
}

#[test]
fn a_resumed_job_keeps_the_number_of_its_call() -> Outcome {
    let (storage, registry, runner) = life(Answers::AtOnce)?;
    let path = left_checkpoint(&registry, &runner, &storage)?;
    let stage = registry
        .checkpoints(&mut StorageCalls::immediate(registry.storage()))?
        .into_iter()
        .find(|checkpoint| checkpoint.path == path)
        .map(|checkpoint| checkpoint.stage)
        .ok_or("the point listed")?;
    let mut heard = crate::test_support::listen(
        &registry,
        &["job.finished"],
        crate::test_support::TEST_LISTENER,
    )?;
    let mut source = interface();
    let asked = ask_resume(&registry, &mut source, &path)?;
    let job = asked.job.ok_or("the call goes on as a job")?;
    // The step of the call reads the point: the job shows the command resumed and the stage
    // of the point at once, before the first step of the command.
    runner.run_once(&registry);
    let info = registry.job_info(job).ok_or("the job")?;
    assert_eq!(info.command, rank_of(&registry, "demo.run")?);
    assert_eq!(info.stage, stage);
    assert!(!info.state.is_over());
    assert!(registry.job_report(job).command.contains("demo.run"));
    // A wait on the number of the answer waits for the end of the job resumed.
    let wait = called_at_once(
        &registry,
        &mut source,
        JOB_WAIT,
        &format!("{{\"id\":\"{job}\",\"wait_ms\":500}}"),
    )?;
    assert_eq!(wait.status, Status::Pending, "{wait:?}");
    let ends = settle(&registry, &runner, &storage);
    let finals = finals_of(&ends);
    assert_eq!(finals.len(), 1, "{ends:?}");
    assert_eq!(finals[0].status, Status::Done);
    assert_eq!(finals[0].job, Some(job));
    assert_ne!(finals[0].invocation, asked.invocation);
    let waited = registry.service_waits(&mut source);
    assert_eq!(waited.len(), 1);
    assert_eq!(waited[0].invocation, wait.invocation);
    assert!(
        waited[0]
            .to_json(&registry)
            .contains("\"state\":\"finished\"")
    );
    // Its end kept under the number; one `job.finished`, under the invocation of the job
    // resumed.
    assert!(!registry.job_report(job).result.is_empty());
    assert_eq!(
        finished_of(&registry, &mut heard, job),
        [(
            invocation_word(finals[0]),
            u64::from(JobState::Finished.byte())
        )]
    );
    Ok(())
}

#[test]
fn a_resume_runs_on_the_band_of_its_command() -> Outcome {
    let (storage, registry, runner) = life(Answers::AtOnce)?;
    let path = left_checkpoint(&registry, &runner, &storage)?;
    let given = runner.given();
    let _ = ask_resume(&registry, &mut interface(), &path)?;
    // The job of the call goes to the runner on the band of `demo.run`, from its start.
    assert_eq!(
        runner.bands().get(given..),
        Some(&[JobPriority::Background][..])
    );
    Ok(())
}

#[test]
fn a_resume_clears_its_point_in_a_pass_of_its_own() -> Outcome {
    let (storage, registry, runner) = life(Answers::AtOnce)?;
    // A point of `ck.points.generate` left at its stage 1: its folder this registry's own,
    // no folder adopted to give back.
    let first = ask_job(&registry, "ck.points.generate", "{\"value\":2}")?;
    runner.run_once(&registry);
    registry.cancel_job(first)?;
    let _ = settle(&registry, &runner, &storage);
    let old = checkpoint_files(&storage);
    assert_eq!(old.len(), 1);
    // The storage answers later: the first write of the command waits, then the erasing.
    storage.answer_later(true);
    let job = ask_resume(&registry, &mut interface(), &old[0])?
        .job
        .ok_or("the call goes on as a job")?;
    let mut answers = Vec::new();
    let mut files = Vec::new();
    for _ in 0..1024 {
        files = checkpoint_files(&storage);
        if files.iter().any(|path| *path != old[0]) {
            break;
        }
        runner.run_once(&registry);
        storage.release();
        registry.service_storage();
        answers.extend(drain(&registry));
    }
    // The first step of the command wrote its point, stage 1 again, under the name of the job
    // resumed; the old point is still there: new written, then old erased.
    assert_eq!(files.len(), 2, "{files:?}");
    assert!(files.contains(&old[0]), "{files:?}");
    assert!(
        files
            .iter()
            .any(|path| path.relative.ends_with(&format!("-{job}.ckpt"))),
        "{files:?}"
    );
    // The erasing, in a pass of its own, its answer never given to an operation of the
    // command: the command ends `done`, with the value 2, no point left.
    answers.extend(settle(&registry, &runner, &storage));
    let finals = finals_of(&answers);
    assert_eq!(finals.len(), 1, "{answers:?}");
    assert_eq!(finals[0].status, Status::Done, "{answers:?}");
    assert_eq!(
        finals[0]
            .result_as::<ValueResult>()
            .map(|result| result.value),
        Some(2)
    );
    assert_eq!(checkpoint_files(&storage), Vec::new());
    assert_eq!(storage.unanswered(), 0);
    Ok(())
}

#[test]
fn a_resume_cancelled_before_its_point_goes_keeps_it() -> Outcome {
    let Inherited {
        storage,
        dead,
        lock,
        heir,
        runner,
    } = inherited(1)?;
    let bytes = storage.read(&dead[0]).map_err(crate::persist::io)?;
    let job = ask_resume(&heir, &mut interface(), &dead[0])?
        .job
        .ok_or("the call goes on as a job")?;
    // The step of the call: the point read, the job taken up; cancelled before the pass that
    // erases the point.
    runner.run_once(&heir);
    assert_eq!(
        heir.job_info(job).map(|info| info.command),
        Some(rank_of(&heir, "demo.run")?)
    );
    heir.cancel_job(job)?;
    let _ = settle_ending(&heir, &runner, &storage, crate::codes::CANCELLED);
    // The point stays, unmarked; its folder given back.
    assert_eq!(storage.read(&dead[0]).ok(), Some(bytes));
    assert!(!heir.holds_point(&dead[0]));
    assert!(free_now(&storage, &lock));
    // A new resume starts and ends.
    let _ = ask_resume(&heir, &mut interface(), &dead[0])?;
    let ends = settle(&heir, &runner, &storage);
    assert_eq!(final_statuses(&ends), [Status::Done], "{ends:?}");
    assert!(!checkpoint_files(&storage).contains(&dead[0]));
    Ok(())
}

#[test]
fn a_resume_cancelled_while_its_point_goes_erases_it() -> Outcome {
    let Inherited {
        storage,
        dead,
        lock,
        heir,
        runner,
    } = inherited(1)?;
    let mut heard =
        crate::test_support::listen(&heir, &["job.finished"], crate::test_support::TEST_LISTENER)?;
    let job = ask_resume(&heir, &mut interface(), &dead[0])?
        .job
        .ok_or("the call goes on as a job")?;
    // The step of the call, then the first step of the command: its first point written.
    runner.run_once(&heir);
    runner.run_once(&heir);
    let new = own_point(&storage, &heir).ok_or("the first point of the job resumed")?;
    // The pass that erases the old point: its one operation held by the storage.
    storage.answer_later(true);
    storage.apply_at_release(true);
    runner.run_once(&heir);
    assert_eq!(storage.held(), 1);
    heir.cancel_job(job)?;
    let ends = settle_ending(&heir, &runner, &storage, crate::codes::CANCELLED);
    let finals = finals_of(&ends);
    // The erasing ended first: the old point is gone, the folder given back, nothing left
    // with the storage, one `job.finished`; the new point stays, to resume, as any cancel
    // leaves it.
    assert!(!checkpoint_files(&storage).contains(&dead[0]));
    assert!(checkpoint_files(&storage).contains(&new));
    assert!(free_now(&storage, &lock));
    assert_eq!(storage.unanswered(), 0);
    assert_eq!(
        finished_of(&heir, &mut heard, job),
        [(
            invocation_word(finals[0]),
            u64::from(JobState::Cancelled.byte())
        )]
    );
    // Its mark gone: the same path is not found, never held.
    storage.answer_later(false);
    storage.apply_at_release(false);
    assert_resumed_not_found(&heir, &runner, &storage, &dead[0])?;
    Ok(())
}

#[test]
fn a_panic_while_a_resume_clears_its_point_gives_its_place_back() -> Outcome {
    use crate::jobs::ResumePanic;
    let (_folder, roots) = disk("clearing-panics");
    let (path, owner_lock) = left_by_a_dead_owner(&roots)?;
    let heir = on_disk_with(&roots, &[&DEMO_SET_OF], &one_place())?;
    let runner = held_jobs(&heir);
    let resume = format!("{{\"id\":\"{}\"}}", path.relative);
    let ask = || called_at_once(&heir, &mut interface(), "job.resume", &resume);
    let job = ask()?.job.ok_or("the call goes on as a job")?;
    heir.jobs.panic_once_at(ResumePanic::InClearing);
    while runner.run_once(&heir) > 0 {}
    let answers = drain(&heir);
    let failed: Vec<_> = answers
        .iter()
        .filter(|answer| answer.job == Some(job) && answer.status != Status::Pending)
        .collect();
    assert_eq!(
        failed
            .iter()
            .map(|answer| (answer.status, answer.error_code()))
            .collect::<Vec<_>>(),
        [(Status::Failed, Some(crate::codes::INTERNAL))],
        "{answers:?}"
    );
    // The answer names the erasing of the point, never the handler of the command.
    let said = failed[0].to_json(&heir);
    assert!(
        said.contains("the erasing of the resumed checkpoint"),
        "{said}"
    );
    assert!(!said.contains("the handler"), "{said}");
    assert_eq!(runner.panics(), 1);
    // The point stays, unmarked; the folder adopted given back, its lock free.
    assert!(!heir.holds_point(&path));
    assert!(
        heir.checkpoints(&mut StorageCalls::immediate(heir.storage()))?
            .iter()
            .any(|checkpoint| checkpoint.path == path)
    );
    let lock =
        crate::persist::StoragePath::new(crate::persist::StorageRoot::Checkpoint, &owner_lock)
            .ok_or("a path")?;
    assert!(
        heir.storage()
            .try_lock(&lock)
            .is_ok_and(|taken| taken.is_some())
    );
    // The one place back: the same resume starts and ends; the point erased, the folder gone.
    let again = ask()?;
    assert_eq!(again.status, Status::Pending, "{again:?}");
    while runner.run_once(&heir) > 0 {}
    let ends = drain(&heir);
    assert_eq!(final_statuses(&ends), [Status::Done], "{ends:?}");
    assert!(
        heir.checkpoints(&mut StorageCalls::immediate(heir.storage()))?
            .is_empty()
    );
    assert!(!root_files(&roots)?.contains(&owner_lock));
    Ok(())
}

/// A job that writes a checkpoint at each step, and panics when it starts again from one.
fn panics_resumed_run(
    _raw: &dyn Reflect,
    _out: &mut dyn Reflect,
    ctx: &mut JobCtx<'_>,
) -> Result<JobStep, CommandError> {
    assert!(
        ctx.resumed_stage() == 0,
        "a job of the test panics as it starts again from its checkpoint"
    );
    ctx.checkpoint(1, &[])?;
    Ok(JobStep::Continue)
}

static PANICS_RESUMED: CommandDecl = CommandDecl::new(
    "ck.faulty.run",
    "Write a checkpoint at each step; panic when started again from one.",
    desc!(crate::commands::NoArgs),
    desc!(ValueResult),
    Entry::Background {
        effect: crate::decl::Effect::Control,
        run: panics_resumed_run,
    },
)
.examples(ONE)
.plan(plan)
.job(JobPriority::Background, crate::decl::Resumable::Checkpoint);

static PANICS_RESUMED_SET: CommandSet = CommandSet {
    module: Some(ModuleName("ck")),
    commands: &[
        &PANICS_RESUMED,
        &ENDS_RESUMED,
        &CARELESS_RESUMED,
        &RESTING_RESUMED,
        &DROWSY_RESUMED,
        &NAPPING,
    ],
    topics: &[],
};

#[test]
fn a_panicking_resumed_command_gives_its_one_place_back() -> Outcome {
    let LeftPoint {
        storage,
        registry,
        runner,
        old: path,
    } = left_of_with("ck.faulty.run", &one_place())?;
    let job = ask_resume(&registry, &mut interface(), &path)?
        .job
        .ok_or("the call goes on as a job")?;
    let ends = settle(&registry, &runner, &storage);
    assert_eq!(
        finals_of(&ends)
            .iter()
            .map(|end| (end.job, end.error_code()))
            .collect::<Vec<_>>(),
        [(Some(job), Some(crate::codes::INTERNAL))],
        "{ends:?}"
    );
    assert_eq!(runner.panics(), 1);
    // The job failed without a point of its own: its old point erased at its end, its mark
    // given back.
    assert!(!checkpoint_files(&storage).contains(&path));
    assert_resumed_not_found(&registry, &runner, &storage, &path)?;
    // The one place back: another job starts.
    let _ = start(&registry)?;
    Ok(())
}

#[test]
fn a_resumed_command_applied_at_a_boundary_ends_once() -> Outcome {
    let (storage, registry, runner) = life_with(Answers::AtOnce, &one_place())?;
    let mut track = Track::open(&registry, TrackId::MAIN)?;
    let path = left_closing_run(&registry, &runner, &storage)?;
    let mut heard = crate::test_support::listen(
        &registry,
        &["job.finished"],
        crate::test_support::TEST_LISTENER,
    )?;
    let job = ask_resume(&registry, &mut interface(), &path)?
        .job
        .ok_or("the call goes on as a job")?;
    let mut ends = settle(&registry, &runner, &storage);
    track.step(&registry);
    ends.extend(drain(&registry));
    let finals = finals_of(&ends);
    assert_eq!(
        finals
            .iter()
            .map(|end| (end.job, end.status))
            .collect::<Vec<_>>(),
        [(Some(job), Status::Done)],
        "{ends:?}"
    );
    assert_eq!(
        finished_of(&registry, &mut heard, job),
        [(
            invocation_word(finals[0]),
            u64::from(JobState::Finished.byte())
        )]
    );
    // The point erased, its mark given back: the same path is not found, never held.
    assert_eq!(checkpoint_files(&storage), Vec::new());
    assert_resumed_not_found(&registry, &runner, &storage, &path)?;
    // The one place back: another job starts.
    let _ = start(&registry)?;
    Ok(())
}

#[test]
fn a_resume_of_a_point_under_another_command_is_refused() -> Outcome {
    let (storage, registry, runner) = life(Answers::AtOnce)?;
    let path = left_closing_run(&registry, &runner, &storage)?;
    // The point of `ck.run`, copied under the path of `ck.points.generate`.
    let bytes = storage.read(&path).map_err(crate::persist::io)?;
    let copy = crate::persist::StoragePath::new(
        crate::persist::StorageRoot::Checkpoint,
        &path.relative.replace("/ck.run/", "/ck.points.generate/"),
    )
    .ok_or("a path")?;
    storage.write(&copy, &bytes).map_err(crate::persist::io)?;
    let _ = ask_resume(&registry, &mut interface(), &copy)?;
    // Refused; `ck.run` made no step: no result of its own.
    let ends = settle_ending(
        &registry,
        &runner,
        &storage,
        crate::codes::INVALID_ARGUMENTS,
    );
    assert!(
        ends.iter().all(|end| end
            .result_as::<ValueResult>()
            .is_none_or(|result| result.value != 5)),
        "{ends:?}"
    );
    // The point stays, unmarked.
    assert_eq!(storage.read(&copy).ok(), Some(bytes));
    assert!(!registry.holds_point(&copy));
    Ok(())
}

// --- New written, then old erased (docs/specs/P1-coeur-du-moteur/007-commandes-et-pilotage/005-commandes-la-porte-unique-et-l-enveloppe.md §3.7.1) ---------------

/// A job that writes a checkpoint and goes on; started again from one, it ends at once,
/// without a point of its own.
fn ends_resumed_run(
    _raw: &dyn Reflect,
    out: &mut dyn Reflect,
    ctx: &mut JobCtx<'_>,
) -> Result<JobStep, CommandError> {
    if ctx.resumed_stage() > 0 {
        value_as_mut::<ValueResult>(out)
            .ok_or_else(crate::gate::internal)?
            .value = 7;
        return Ok(JobStep::Done);
    }
    ctx.checkpoint(1, &[])?;
    Ok(JobStep::Continue)
}

static ENDS_RESUMED: CommandDecl = CommandDecl::new(
    "ck.once.run",
    "Write a checkpoint at each step; end at once when started again from one.",
    desc!(crate::commands::NoArgs),
    desc!(ValueResult),
    Entry::Background {
        effect: crate::decl::Effect::Control,
        run: ends_resumed_run,
    },
)
.examples(ONE)
.plan(plan)
.job(JobPriority::Background, crate::decl::Resumable::Checkpoint);

/// Step by step until the temporary of the first point of the job `registry` resumed is
/// written and its renaming held by the storage: the point is on its way to the disk.
/// `false` when that moment never comes.
fn until_renaming_held(
    storage: &crate::persist::MemoryStorage,
    registry: &Registry,
    runner: &HeldJobs,
) -> bool {
    let token = &registry.checkpoint_token;
    for _ in 0..256 {
        runner.run_once(registry);
        let temporary = storage.snapshot().into_keys().any(|path| {
            path.relative.starts_with(token.as_str()) && path.relative.ends_with("t3dd-writing")
        });
        if temporary && own_point(storage, registry).is_none() && storage.held() == 1 {
            return true;
        }
        storage.release();
        registry.service_storage();
    }
    false
}

/// The point of a job in the folder of `registry`: the point a job resumed wrote.
fn own_point(
    storage: &crate::persist::MemoryStorage,
    registry: &Registry,
) -> Option<crate::persist::StoragePath> {
    checkpoint_files(storage)
        .into_iter()
        .find(|path| path.relative.starts_with(&registry.checkpoint_token))
}

/// A dead folder with one point of `demo.run`, a registry over the same storage that resumes
/// it, and the step of its call run: the job taken up, its old point kept.
#[expect(
    clippy::type_complexity,
    reason = "the storage, the point, the heir, its runner and the job: what each test reads"
)]
fn taken_up() -> Outcome<(
    std::sync::Arc<crate::persist::MemoryStorage>,
    crate::persist::StoragePath,
    Registry,
    std::sync::Arc<HeldJobs>,
    crate::ids::JobId,
)> {
    let Inherited {
        storage,
        dead,
        heir,
        runner,
        ..
    } = inherited(1)?;
    let old = dead.into_iter().next().ok_or("a point")?;
    let job = ask_resume(&heir, &mut interface(), &old)?
        .job
        .ok_or("the call goes on as a job")?;
    runner.run_once(&heir);
    assert_eq!(
        heir.job_info(job).map(|info| info.command),
        Some(rank_of(&heir, "demo.run")?)
    );
    Ok((storage, old, heir, runner, job))
}

#[test]
fn a_cancel_before_the_first_point_of_a_resume_keeps_the_old() -> Outcome {
    let (storage, old, heir, runner, job) = taken_up()?;
    let bytes = storage.read(&old).map_err(crate::persist::io)?;
    // The next pass begins, its first operation held by the storage: no point of its own yet.
    storage.answer_later(true);
    storage.apply_at_release(true);
    runner.run_once(&heir);
    assert_eq!(storage.held(), 1);
    heir.cancel_job(job)?;
    let _ = settle_ending(&heir, &runner, &storage, crate::codes::CANCELLED);
    // The old point stays, whole and unmarked; the job wrote none of its own.
    assert_eq!(storage.read(&old).ok(), Some(bytes));
    assert_eq!(checkpoint_files(&storage), core::slice::from_ref(&old));
    assert!(!heir.holds_point(&old));
    // Resumed again, the work goes on from it.
    storage.answer_later(false);
    storage.apply_at_release(false);
    let _ = ask_resume(&heir, &mut interface(), &old)?;
    let ends = settle(&heir, &runner, &storage);
    assert_eq!(final_statuses(&ends), [Status::Done], "{ends:?}");
    Ok(())
}

#[test]
fn a_death_before_the_first_point_of_a_resume_keeps_the_old() -> Outcome {
    let (storage, old, heir, runner, _job) = taken_up()?;
    // The next pass begins, its first operation applied by the storage; then the process
    // dies, before any other pass.
    storage.answer_later(true);
    storage.apply_at_release(true);
    runner.run_once(&heir);
    assert_eq!(storage.held(), 1);
    storage.release();
    drop(runner);
    drop(heir);
    storage.answer_later(false);
    storage.apply_at_release(false);
    // The old point is there, alone: another registry resumes it, the work goes on from it.
    assert_eq!(checkpoint_files(&storage), core::slice::from_ref(&old));
    let next = registry_in_memory(&storage, &settings())?;
    let next_runner = held_jobs(&next);
    let _ = ask_resume(&next, &mut interface(), &old)?;
    let ends = settle(&next, &next_runner, &storage);
    assert_eq!(final_statuses(&ends), [Status::Done], "{ends:?}");
    assert_eq!(checkpoint_files(&storage), Vec::new());
    Ok(())
}

#[test]
fn a_resume_erases_its_old_point_in_a_pass_of_its_own_after_its_first_new() -> Outcome {
    let (storage, old, heir, runner, _job) = taken_up()?;
    // The first step of the command: its point written, the old one still there.
    runner.run_once(&heir);
    let new = own_point(&storage, &heir).ok_or("the first point of the job resumed")?;
    assert!(checkpoint_files(&storage).contains(&old));
    // Read as the disk holds it: the folder of the heir is locked for its life.
    let first = storage
        .snapshot()
        .get(&new)
        .cloned()
        .ok_or("the new point")?;
    // The next pass erases the old point, and only that: the new one is not written again.
    runner.run_once(&heir);
    assert!(!checkpoint_files(&storage).contains(&old));
    assert!(!heir.holds_point(&old));
    assert_eq!(storage.snapshot().get(&new), Some(&first));
    // The pass after runs the next step of the command, which writes its point again.
    runner.run_once(&heir);
    assert_ne!(storage.snapshot().get(&new), Some(&first));
    let ends = settle(&heir, &runner, &storage);
    assert_eq!(final_statuses(&ends), [Status::Done], "{ends:?}");
    assert_eq!(checkpoint_files(&storage), Vec::new());
    Ok(())
}

#[test]
fn a_resume_without_a_point_of_its_own_erases_the_old_at_its_end() -> Outcome {
    let LeftPoint {
        storage,
        registry,
        runner,
        old,
    } = left_of("ck.once.run")?;
    let job = ask_resume(&registry, &mut interface(), &old)?
        .job
        .ok_or("the call goes on as a job")?;
    // The step of the call, then the one step of the command, which ends without a point:
    // the old point is still there, the job not over.
    runner.run_once(&registry);
    runner.run_once(&registry);
    assert!(checkpoint_files(&storage).contains(&old));
    assert!(
        registry
            .job_info(job)
            .is_some_and(|info| !info.state.is_over())
    );
    // Its end erases it, in a pass of its own, then answers.
    let ends = settle(&registry, &runner, &storage);
    let finals = finals_of(&ends);
    assert_eq!(
        finals
            .iter()
            .map(|end| (
                end.status,
                end.result_as::<ValueResult>().map(|result| result.value)
            ))
            .collect::<Vec<_>>(),
        [(Status::Done, Some(7))],
        "{ends:?}"
    );
    assert_eq!(checkpoint_files(&storage), Vec::new());
    assert!(!registry.holds_point(&old));
    Ok(())
}

// --- The second round of review: a durable first point, the count, a cancel, a sleep, a stop

/// A job that writes a checkpoint and goes on; started again from one, it writes its point
/// and swallows a failure of that write, and goes on.
fn careless_resumed_run(
    _raw: &dyn Reflect,
    out: &mut dyn Reflect,
    ctx: &mut JobCtx<'_>,
) -> Result<JobStep, CommandError> {
    if ctx.resumed_stage() == 0 {
        ctx.checkpoint(1, &[])?;
        return Ok(JobStep::Continue);
    }
    let failed = ctx.checkpoint(2, &[]).is_err();
    value_as_mut::<ValueResult>(out)
        .ok_or_else(crate::gate::internal)?
        .value = i64::from(failed);
    Ok(JobStep::Continue)
}

static CARELESS_RESUMED: CommandDecl = CommandDecl::new(
    "ck.careless.run",
    "Write a checkpoint at each step; started again, swallow a failed write and go on.",
    desc!(crate::commands::NoArgs),
    desc!(ValueResult),
    Entry::Background {
        effect: crate::decl::Effect::Control,
        run: careless_resumed_run,
    },
)
.examples(ONE)
.plan(plan)
.job(JobPriority::Background, crate::decl::Resumable::Checkpoint);

/// A job that writes a checkpoint and goes on; started again from one, it writes its point
/// and sleeps until a wake, then ends.
fn resting_resumed_run(
    _raw: &dyn Reflect,
    out: &mut dyn Reflect,
    ctx: &mut JobCtx<'_>,
) -> Result<JobStep, CommandError> {
    if ctx.resumed_stage() == 0 {
        ctx.checkpoint(1, &[])?;
        return Ok(JobStep::Continue);
    }
    let result = value_as_mut::<ValueResult>(out).ok_or_else(crate::gate::internal)?;
    if result.value > 0 {
        return Ok(JobStep::Done);
    }
    ctx.checkpoint(2, &[])?;
    result.value = 1;
    ctx.sleep();
    Ok(JobStep::Continue)
}

static RESTING_RESUMED: CommandDecl = CommandDecl::new(
    "ck.rest.run",
    "Write a checkpoint at each step; started again, write one and sleep until a wake.",
    desc!(crate::commands::NoArgs),
    desc!(ValueResult),
    Entry::Background {
        effect: crate::decl::Effect::Control,
        run: resting_resumed_run,
    },
)
.examples(ONE)
.plan(plan)
.job(JobPriority::Background, crate::decl::Resumable::Checkpoint);

/// A point left on a storage, and the registry that left it.
struct LeftPoint {
    storage: std::sync::Arc<crate::persist::MemoryStorage>,
    registry: Registry,
    runner: std::sync::Arc<HeldJobs>,
    old: crate::persist::StoragePath,
}

/// A storage, a registry with the commands of the second round over it, its runner, and the
/// point left by a job of `command` cancelled after its first step.
fn left_of(command: &str) -> Outcome<LeftPoint> {
    left_of_with(command, &settings())
}

/// As `left_of`, the registry of `values`.
fn left_of_with(
    command: &str,
    values: &crate::settings::CommandSettingsValues,
) -> Outcome<LeftPoint> {
    let (storage, registry) = second_round_registry(values)?;
    let runner = held_jobs(&registry);
    left_by(storage, registry, runner, command)
}

/// A storage in memory whose locks exclude, and a registry of `values` over it with the
/// commands of the second round.
fn second_round_registry(
    values: &crate::settings::CommandSettingsValues,
) -> Outcome<(std::sync::Arc<crate::persist::MemoryStorage>, Registry)> {
    let storage = std::sync::Arc::new(crate::persist::MemoryStorage::new());
    storage.exclusive_locks(true);
    let registry = registry_on_storage(
        Box::new(std::sync::Arc::clone(&storage)),
        values,
        &[&DEMO_SET_OF, &PANICS_RESUMED_SET],
    )?;
    Ok((storage, registry))
}

/// The point left on `storage` by a job of `command` that `runner` runs on `registry`,
/// cancelled after its first step.
fn left_by(
    storage: std::sync::Arc<crate::persist::MemoryStorage>,
    registry: Registry,
    runner: std::sync::Arc<HeldJobs>,
    command: &str,
) -> Outcome<LeftPoint> {
    let first = ask_job(&registry, command, "{}")?;
    runner.run_once(&registry);
    registry.cancel_job(first)?;
    let _ = settle(&registry, &runner, &storage);
    let old = checkpoint_files(&storage)
        .into_iter()
        .next()
        .ok_or("a checkpoint")?;
    Ok(LeftPoint {
        storage,
        registry,
        runner,
        old,
    })
}

/// As many jobs as the folder keeps points (`job.checkpoint_kept` of the settings of the
/// tests), each cancelled after its first point: their points.
fn points_up_to_the_bound(
    registry: &Registry,
    runner: &HeldJobs,
    storage: &crate::persist::MemoryStorage,
) -> Outcome<Vec<crate::persist::StoragePath>> {
    let kept = usize::try_from(settings().job_checkpoint_kept)?;
    let jobs = (0..kept)
        .map(|_| start(registry))
        .collect::<Result<Vec<_>, _>>()?;
    runner.run_once(registry);
    for job in jobs {
        registry.cancel_job(job)?;
    }
    let _ = settle(registry, runner, storage);
    let points = checkpoint_files(storage);
    assert_eq!(points.len(), kept);
    Ok(points)
}

#[test]
fn the_first_new_point_of_a_resume_erases_no_point_of_another_job() -> Outcome {
    let (storage, registry, runner) = life(Answers::AtOnce)?;
    // As many points as the folder keeps, each of a job over.
    let points = points_up_to_the_bound(&registry, &runner, &storage)?;
    // One resumed: at its first point of its own, in the same folder, the points of the other
    // jobs all stay; the old point is erased after.
    let resumed = points.last().cloned().ok_or("a point")?;
    let others: Vec<_> = points
        .iter()
        .filter(|path| **path != resumed)
        .cloned()
        .collect();
    let job = ask_resume(&registry, &mut interface(), &resumed)?
        .job
        .ok_or("the call goes on as a job")?;
    runner.run_once(&registry);
    runner.run_once(&registry);
    let now = checkpoint_files(&storage);
    assert!(
        now.iter()
            .any(|path| path.relative.ends_with(&format!("-{job}.ckpt"))),
        "{now:?}"
    );
    for other in &others {
        assert!(now.contains(other), "{other:?} erased: {now:?}");
    }
    runner.run_once(&registry);
    let after = checkpoint_files(&storage);
    assert!(!after.contains(&resumed), "{after:?}");
    for other in &others {
        assert!(after.contains(other), "{other:?} erased: {after:?}");
    }
    Ok(())
}

#[test]
fn a_first_point_whose_write_failed_keeps_the_old() -> Outcome {
    let LeftPoint {
        storage,
        registry,
        runner,
        old,
    } = left_of("ck.careless.run")?;
    // Every write fails from now: one write let through, the next ones refused.
    storage.fail_writes_after(1);
    let spare = crate::persist::StoragePath::new(crate::persist::StorageRoot::Project, "spare")
        .ok_or("a path")?;
    storage.write(&spare, b"").map_err(crate::persist::io)?;
    let job = ask_resume(&registry, &mut interface(), &old)?
        .job
        .ok_or("the call goes on as a job")?;
    // The step of the call, then two steps of the command, each swallowing its failed write:
    // no point of its own is durable, the old one stays, marked.
    runner.run_once(&registry);
    runner.run_once(&registry);
    runner.run_once(&registry);
    assert!(checkpoint_files(&storage).contains(&old));
    assert!(registry.holds_point(&old));
    // Cancelled, the old point stays, to resume.
    registry.cancel_job(job)?;
    let _ = settle(&registry, &runner, &storage);
    assert!(checkpoint_files(&storage).contains(&old));
    assert!(!registry.holds_point(&old));
    Ok(())
}

#[test]
fn a_cancel_while_the_first_new_point_goes_to_disk_leaves_one_point() -> Outcome {
    let (storage, old, heir, runner, job) = taken_up()?;
    storage.answer_later(true);
    storage.apply_at_release(true);
    assert!(until_renaming_held(&storage, &heir, &runner));
    heir.cancel_job(job)?;
    let _ = settle_ending(&heir, &runner, &storage, crate::codes::CANCELLED);
    // The point of its own reached the disk: the old one is gone, one point left.
    let new = own_point(&storage, &heir).ok_or("the point of the job resumed")?;
    assert_eq!(checkpoint_files(&storage), [new]);
    assert!(!heir.holds_point(&old));
    assert_eq!(storage.unanswered(), 0);
    Ok(())
}

#[test]
fn a_resume_that_sleeps_after_its_first_point_erases_the_old_first() -> Outcome {
    let (
        LeftPoint {
            storage,
            registry,
            runner,
            old,
        },
        job,
    ) = asleep_after_first_point()?;
    // The next pass erases the old point, then the job sleeps.
    runner.run_once(&registry);
    assert!(!checkpoint_files(&storage).contains(&old));
    assert!(own_point(&storage, &registry).is_some());
    assert_eq!(runner.held(), 0, "asleep, kept aside");
    assert!(
        registry
            .job_info(job)
            .is_some_and(|info| !info.state.is_over())
    );
    // Its wake takes it up: it ends.
    assert!(registry.wake_job(job));
    let ends = settle(&registry, &runner, &storage);
    assert_eq!(final_statuses(&ends), [Status::Done], "{ends:?}");
    assert_eq!(checkpoint_files(&storage), Vec::new());
    Ok(())
}

/// A runner that refuses every job once it stops, as the scheduler does when the engine
/// stops, with a code of its own that says so, and runs the others.
struct StoppingRunner {
    inner: std::sync::Arc<HeldJobs>,
    stops: std::sync::atomic::AtomicBool,
    /// Its refusals say a stop (`unavailable`); lowered, they say a full table (`busy`).
    says_stop: std::sync::atomic::AtomicBool,
}

impl BackgroundRunner for StoppingRunner {
    fn spawn(&self, job: JobTask) -> Result<(), Box<crate::jobs::SpawnRefused>> {
        if self.stops.load(std::sync::atomic::Ordering::Relaxed) {
            let code = if self.says_stop.load(std::sync::atomic::Ordering::Relaxed) {
                crate::codes::UNAVAILABLE
            } else {
                crate::codes::BUSY
            };
            return Err(Box::new(crate::jobs::SpawnRefused {
                task: job,
                error: CommandError::new(code, t3dd_base::message!("the scheduler refuses")),
            }));
        }
        self.inner.spawn(job)
    }

    fn refused_for_stop(&self, error: &CommandError) -> bool {
        error.code() == crate::codes::UNAVAILABLE
    }
}

/// A runner of the tests that stops on demand, set on `registry`.
fn stopping_runner(registry: &Registry) -> std::sync::Arc<StoppingRunner> {
    let runner = std::sync::Arc::new(StoppingRunner {
        inner: std::sync::Arc::new(HeldJobs::default()),
        stops: std::sync::atomic::AtomicBool::new(false),
        says_stop: std::sync::atomic::AtomicBool::new(true),
    });
    registry.set_runner(Box::new(std::sync::Arc::clone(&runner)));
    runner
}

impl StoppingRunner {
    /// Refuses every job from now on.
    fn stop(&self) {
        self.stops.store(true, std::sync::atomic::Ordering::Relaxed);
    }

    /// Whether its refusals say a stop (`unavailable`) or a full table (`busy`).
    fn set_says_stop(&self, says_stop: bool) {
        self.says_stop
            .store(says_stop, std::sync::atomic::Ordering::Relaxed);
    }
}

/// A job with its first point written on a storage in memory whose locks exclude, its next
/// step kept aside on the storage when its runner, which stops on demand and whose refusals
/// say a stop as `says_stop` tells, stops: refused, it settles. The storage, the registry,
/// the job and its point.
fn refused_on_its_storage(
    says_stop: bool,
) -> Outcome<(
    std::sync::Arc<crate::persist::MemoryStorage>,
    Registry,
    crate::ids::JobId,
    crate::persist::StoragePath,
)> {
    let storage = std::sync::Arc::new(crate::persist::MemoryStorage::new());
    storage.exclusive_locks(true);
    let registry = registry_in_memory(&storage, &settings())?;
    let runner = stopping_runner(&registry);
    runner.set_says_stop(says_stop);
    let job = start(&registry)?;
    until_written(&registry, &runner.inner, &storage)?;
    let point = checkpoint_files(&storage)
        .into_iter()
        .next()
        .ok_or("its point")?;
    storage.answer_later(true);
    storage.apply_at_release(true);
    runner.inner.run_once(&registry);
    runner.stop();
    let _ = settle(&registry, &runner.inner, &storage);
    Ok((storage, registry, job, point))
}

#[test]
fn a_stop_of_the_engine_keeps_every_point_a_job_could_resume_from() -> Outcome {
    // A job with its point, kept aside on its storage when the engine stops: refused, it
    // ends as a cancel, its point kept.
    let (storage, registry, job, point) = refused_on_its_storage(true)?;
    assert_eq!(
        registry.job_info(job).map(|info| info.state),
        Some(JobState::Cancelled)
    );
    assert!(checkpoint_files(&storage).contains(&point));
    // A job resumed, its old point kept, kept aside on its storage when the engine stops:
    // refused, the old point is kept, unmarked, to resume after the relaunch.
    let storage = std::sync::Arc::new(crate::persist::MemoryStorage::new());
    storage.exclusive_locks(true);
    let dead = dead_folder(&storage, 1)?;
    let old = dead.into_iter().next().ok_or("a point")?;
    let heir = registry_in_memory(&storage, &settings())?;
    let runner = stopping_runner(&heir);
    let job = ask_resume(&heir, &mut interface(), &old)?
        .job
        .ok_or("the call goes on as a job")?;
    runner.inner.run_once(&heir);
    storage.answer_later(true);
    storage.apply_at_release(true);
    runner.inner.run_once(&heir);
    runner.stop();
    let _ = settle(&heir, &runner.inner, &storage);
    assert_eq!(
        heir.job_info(job).map(|info| info.state),
        Some(JobState::Cancelled)
    );
    assert!(checkpoint_files(&storage).contains(&old));
    assert!(!heir.holds_point(&old));
    Ok(())
}

// --- The third round of review: a job resumed that sleeps never stays kept aside for ever --

/// A job that writes a checkpoint and goes on; started again from one, it writes its point,
/// asks to sleep, and ends in the same step.
fn drowsy_resumed_run(
    _raw: &dyn Reflect,
    out: &mut dyn Reflect,
    ctx: &mut JobCtx<'_>,
) -> Result<JobStep, CommandError> {
    if ctx.resumed_stage() == 0 {
        ctx.checkpoint(1, &[])?;
        return Ok(JobStep::Continue);
    }
    ctx.checkpoint(2, &[])?;
    ctx.sleep();
    value_as_mut::<ValueResult>(out)
        .ok_or_else(crate::gate::internal)?
        .value = 3;
    Ok(JobStep::Done)
}

static DROWSY_RESUMED: CommandDecl = CommandDecl::new(
    "ck.drowsy.run",
    "Write a checkpoint at each step; started again, write one, ask to sleep and end.",
    desc!(crate::commands::NoArgs),
    desc!(ValueResult),
    Entry::Background {
        effect: crate::decl::Effect::Control,
        run: drowsy_resumed_run,
    },
)
.examples(ONE)
.plan(plan)
.job(JobPriority::Background, crate::decl::Resumable::Checkpoint);

/// A job of `ck.rest.run` resumed, the step of its call and the step of the command run: its
/// first point written, asleep, its old point to erase at the next pass.
fn asleep_after_first_point() -> Outcome<(LeftPoint, crate::ids::JobId)> {
    let left = left_of("ck.rest.run")?;
    let job = ask_resume(&left.registry, &mut interface(), &left.old)?
        .job
        .ok_or("the call goes on as a job")?;
    left.runner.run_once(&left.registry);
    left.runner.run_once(&left.registry);
    Ok((left, job))
}

#[test]
fn a_resume_that_sleeps_then_ends_is_never_kept_aside() -> Outcome {
    let LeftPoint {
        storage,
        registry,
        runner,
        old,
    } = left_of("ck.drowsy.run")?;
    let _ = ask_resume(&registry, &mut interface(), &old)?;
    // Its step writes its point, asks to sleep and ends: its old point goes, then its end
    // comes, no wake needed.
    let ends = settle(&registry, &runner, &storage);
    assert_eq!(final_statuses(&ends), [Status::Done], "{ends:?}");
    assert_eq!(checkpoint_files(&storage), Vec::new());
    Ok(())
}

#[test]
fn a_cancel_while_a_resume_erases_its_old_point_before_sleeping_ends_it() -> Outcome {
    let (left, job) = asleep_after_first_point()?;
    // Cancelled while its task is held for the pass that erases the old point: that pass
    // never keeps it aside for its sleep.
    left.registry.cancel_job(job)?;
    let _ = settle_ending(
        &left.registry,
        &left.runner,
        &left.storage,
        crate::codes::CANCELLED,
    );
    assert!(!checkpoint_files(&left.storage).contains(&left.old));
    Ok(())
}

#[test]
fn a_wake_of_its_sleep_during_the_erasing_is_never_lost() -> Outcome {
    let (left, job) = asleep_after_first_point()?;
    // The wake of its sleep comes in the middle of the pass that erases the old point.
    let set = left.registry.jobs.between_wakes_of_clearing.set(Box::new(
        move |registry: &Registry, woken| {
            if woken == job {
                let _ = registry.wake_job(job);
            }
        },
    ));
    assert!(set.is_ok());
    let ends = settle(&left.registry, &left.runner, &left.storage);
    assert_eq!(final_statuses(&ends), [Status::Done], "{ends:?}");
    Ok(())
}

#[test]
fn an_answer_of_the_storage_never_wakes_a_sleep() -> Outcome {
    let (left, job) = asleep_after_first_point()?;
    // The erasing of the old point waits on the storage, then its answer wakes the job: once
    // the erasing is done, the job sleeps on; only a wake of its sleep takes it up.
    left.storage.answer_later(true);
    left.storage.apply_at_release(true);
    let _ = settle(&left.registry, &left.runner, &left.storage);
    assert!(!checkpoint_files(&left.storage).contains(&left.old));
    assert!(
        left.registry
            .job_info(job)
            .is_some_and(|info| !info.state.is_over()),
        "a wake of the storage taken for the wake of its sleep"
    );
    assert_eq!(left.runner.held(), 0);
    left.storage.answer_later(false);
    left.storage.apply_at_release(false);
    assert!(left.registry.wake_job(job));
    let ends = settle(&left.registry, &left.runner, &left.storage);
    assert_eq!(final_statuses(&ends), [Status::Done], "{ends:?}");
    Ok(())
}

// --- The fourth round of review: a cancel at a sleep, a last step refused, the count -------

/// A job that sleeps at its first step, then ends at the next.
fn napping_run(
    _raw: &dyn Reflect,
    out: &mut dyn Reflect,
    ctx: &mut JobCtx<'_>,
) -> Result<JobStep, CommandError> {
    let result = value_as_mut::<ValueResult>(out).ok_or_else(crate::gate::internal)?;
    if result.value > 0 {
        return Ok(JobStep::Done);
    }
    result.value = 1;
    ctx.sleep();
    Ok(JobStep::Continue)
}

static NAPPING: CommandDecl = CommandDecl::new(
    "ck.nap.run",
    "Sleep until a wake at the first step, then end.",
    desc!(crate::commands::NoArgs),
    desc!(ValueResult),
    Entry::Background {
        effect: crate::decl::Effect::Control,
        run: napping_run,
    },
)
.examples(ONE)
.plan(plan)
.job(JobPriority::Background, crate::decl::Resumable::None);

/// A hook of `registry` that cancels `job` as it is about to be kept aside for its sleep.
fn cancel_before_sleep_kept(registry: &Registry, job: crate::ids::JobId) -> Outcome {
    let set = registry
        .jobs
        .before_sleep_kept
        .set(Box::new(move |registry: &Registry, kept| {
            if kept == job {
                let _ = registry.cancel_job(job);
            }
        }));
    if set.is_err() {
        return Err("a hook set already".into());
    }
    Ok(())
}

#[test]
fn a_cancel_as_a_resume_keeps_aside_for_its_sleep_ends_it() -> Outcome {
    let (left, job) = asleep_after_first_point()?;
    // The cancel comes between the read of the pass that erases the old point and its
    // keeping for the sleep: its keeping reads it again.
    cancel_before_sleep_kept(&left.registry, job)?;
    let _ = settle_ending(
        &left.registry,
        &left.runner,
        &left.storage,
        crate::codes::CANCELLED,
    );
    Ok(())
}

#[test]
fn a_cancel_as_a_step_keeps_aside_for_its_sleep_ends_it() -> Outcome {
    let storage = std::sync::Arc::new(crate::persist::MemoryStorage::new());
    let registry = registry_on_storage(
        Box::new(std::sync::Arc::clone(&storage)),
        &settings(),
        &[&DEMO_SET_OF, &PANICS_RESUMED_SET],
    )?;
    let runner = held_jobs(&registry);
    let job = ask_job(&registry, "ck.nap.run", "{}")?;
    // The same moment for a step that sleeps.
    cancel_before_sleep_kept(&registry, job)?;
    let _ = settle_ending(&registry, &runner, &storage, crate::codes::CANCELLED);
    Ok(())
}

/// What a job waited on comes between the step that asks to sleep and its keeping: the wake finds
/// nothing aside, and the keeping takes the job again. Fault: `resume_job` in place of the wake,
/// whose ask a sleep never reads: the job sleeps for ever.
#[test]
fn a_wake_as_a_step_keeps_aside_for_its_sleep_takes_it_again() -> Outcome {
    let storage = std::sync::Arc::new(crate::persist::MemoryStorage::new());
    let registry = registry_on_storage(
        Box::new(storage),
        &settings(),
        &[&DEMO_SET_OF, &PANICS_RESUMED_SET],
    )?;
    let runner = held_jobs(&registry);
    let job = ask_job(&registry, "ck.nap.run", "{}")?;
    let set = registry
        .jobs
        .before_sleep_kept
        .set(Box::new(move |registry: &Registry, kept| {
            if kept == job {
                // Nothing is aside yet.
                assert!(!registry.wake_job(job));
            }
        }));
    assert!(set.is_ok(), "no hook before");
    while runner.run_once(&registry) > 0 {}
    let info = registry.job_info(job).ok_or("kept")?;
    assert_eq!(info.state, JobState::Finished);
    Ok(())
}

/// A storage, a registry over it with the commands of the second round and a runner that
/// stops on demand, and the point left by a job of `command` cancelled after its first step.
fn left_with_stopping(command: &str) -> Outcome<(LeftPoint, std::sync::Arc<StoppingRunner>)> {
    let (storage, registry) = second_round_registry(&settings())?;
    let stopping = stopping_runner(&registry);
    let runner = std::sync::Arc::clone(&stopping.inner);
    Ok((left_by(storage, registry, runner, command)?, stopping))
}

#[test]
fn a_job_refused_in_its_last_step_ends_as_it_began() -> Outcome {
    for says_stop in [true, false] {
        let (left, stopping) = left_with_stopping("ck.once.run")?;
        stopping.set_says_stop(says_stop);
        let job = ask_resume(&left.registry, &mut interface(), &left.old)?
            .job
            .ok_or("the call goes on as a job")?;
        // The step of the call; the one step of the command, which ends: its last step begins
        // with the erasing of the old point, held by the storage.
        left.runner.run_once(&left.registry);
        left.storage.answer_later(true);
        left.storage.apply_at_release(true);
        left.runner.run_once(&left.registry);
        left.runner.run_once(&left.registry);
        assert_eq!(left.storage.held(), 1, "{says_stop}");
        // The runner refuses it then: it ends finished all the same, with its own answer, its
        // points erased; nothing is left to resume.
        stopping.stop();
        let ends = settle(&left.registry, &left.runner, &left.storage);
        assert_eq!(
            finals_of(&ends)
                .iter()
                .map(|end| (
                    end.status,
                    end.result_as::<ValueResult>().map(|result| result.value)
                ))
                .collect::<Vec<_>>(),
            [(Status::Done, Some(7))],
            "{says_stop}: {ends:?}"
        );
        assert_eq!(
            left.registry.job_info(job).map(|info| info.state),
            Some(JobState::Finished)
        );
        assert_eq!(checkpoint_files(&left.storage), Vec::new(), "{says_stop}");
        assert_eq!(left.storage.unanswered(), 0, "{says_stop}");
        // After a relaunch, nothing resumes.
        left.storage.answer_later(false);
        left.storage.apply_at_release(false);
        let relaunched = registry_in_memory(&left.storage, &settings())?;
        assert!(
            relaunched
                .checkpoints(&mut StorageCalls::immediate(relaunched.storage()))?
                .is_empty(),
            "{says_stop}"
        );
    }
    Ok(())
}

#[test]
fn points_that_could_not_be_erased_never_make_another_job_s_point_go() -> Outcome {
    let (storage, registry, runner) = life(Answers::AtOnce)?;
    // As many points as the folder keeps, each of a job over; all but one marked as points
    // that could not be erased.
    let points = points_up_to_the_bound(&registry, &runner, &storage)?;
    let (resumable, unerased) = points.split_last().ok_or("a point")?;
    for path in unerased {
        registry.mark_point_unerased(path);
    }
    // A new job writes its first point: the resumable point of the other job stays.
    let _ = start(&registry)?;
    runner.run_once(&registry);
    let now = checkpoint_files(&storage);
    assert!(now.contains(resumable), "{resumable:?} erased: {now:?}");
    Ok(())
}

#[test]
fn a_stop_is_read_from_the_code_of_the_refusal() -> Outcome {
    for (says_stop, state, kept) in [
        (true, JobState::Cancelled, true),
        (false, JobState::Failed, false),
    ] {
        // A job with its point, kept aside on its storage when the runner refuses it. The
        // runner stops either way: only the code of its refusal says whether it is a stop.
        let (storage, registry, job, point) = refused_on_its_storage(says_stop)?;
        assert_eq!(
            registry.job_info(job).map(|info| info.state),
            Some(state),
            "{says_stop}"
        );
        assert_eq!(
            checkpoint_files(&storage).contains(&point),
            kept,
            "{says_stop}"
        );
        // The answer the step waited on is taken before the end, never left with the storage.
        assert_eq!(storage.unanswered(), 0, "{says_stop}");
    }
    Ok(())
}

/// A storage that fails each look for a file (`exists`) while `fail` is up.
struct FailingLooks {
    fail: std::sync::Arc<std::sync::atomic::AtomicBool>,
}

impl spied_storage::StorageSpy for FailingLooks {
    fn begin(
        &self,
        _storage: &crate::persist::MemoryStorage,
        op: &crate::persist::StorageOp<'_>,
    ) -> Option<crate::persist::StorageStart> {
        if let crate::persist::StorageOp::Exists(path) = op
            && self.fail.load(std::sync::atomic::Ordering::Relaxed)
        {
            return Some(crate::persist::StorageStart::Ready(Err(
                crate::persist::StorageError {
                    path: path.to_string(),
                    cause: "failure of test".to_owned(),
                    not_found: false,
                    waiting: false,
                    keeps_no_lock: false,
                },
            )));
        }
        None
    }
}

#[test]
fn a_failed_look_at_the_first_point_of_a_cancel_says_so() -> Outcome {
    let storage = std::sync::Arc::new(crate::persist::MemoryStorage::new());
    storage.exclusive_locks(true);
    let dead = dead_folder(&storage, 1)?;
    let old = dead.into_iter().next().ok_or("a point")?;
    let fail = std::sync::Arc::new(std::sync::atomic::AtomicBool::new(false));
    let heir = registry_on_storage(
        Box::new(spied_storage::Spied {
            inner: std::sync::Arc::clone(&storage),
            spy: FailingLooks {
                fail: std::sync::Arc::clone(&fail),
            },
        }),
        &settings(),
        &[&DEMO_SET_OF, &CLOSING_SET],
    )?;
    let runner = held_jobs(&heir);
    let job = ask_resume(&heir, &mut interface(), &old)?
        .job
        .ok_or("the call goes on as a job")?;
    runner.run_once(&heir);
    storage.answer_later(true);
    storage.apply_at_release(true);
    assert!(until_renaming_held(&storage, &heir, &runner));
    // Cancelled while its first point goes to the disk, the look for that point fails: the
    // end says so, and the old point stays, to resume.
    fail.store(true, std::sync::atomic::Ordering::Relaxed);
    heir.cancel_job(job)?;
    let ends = settle_ending(&heir, &runner, &storage, crate::codes::CANCELLED);
    let finals = finals_of(&ends);
    assert!(
        finals[0]
            .warnings
            .codes()
            .contains(&crate::codes::IO_FAILED),
        "{:?}",
        finals[0].warnings.codes()
    );
    assert!(checkpoint_files(&storage).contains(&old));
    Ok(())
}

#[test]
fn a_paused_resume_cancelled_as_its_first_point_goes_to_disk_never_says_resumed() -> Outcome {
    let (storage, _old, heir, runner, job) = taken_up()?;
    let (topics, mut sorter) = crate::test_support::listen(
        &heir,
        &["job.paused", "job.resumed"],
        crate::test_support::TEST_LISTENER,
    )?;
    storage.answer_later(true);
    storage.apply_at_release(true);
    assert!(until_renaming_held(&storage, &heir, &runner));
    // Paused while its first point goes to the disk; cancelled as its step keeps it aside for
    // the pause: the cancel takes it up from its pause, and its end erases the old point.
    heir.jobs
        .before_paused_kept
        .set(Box::new(move |registry: &Registry, kept| {
            if kept == job {
                let _ = registry.cancel_job(job);
            }
        }))
        .map_err(|_| "a hook")?;
    heir.pause_job(job)?;
    let _ = settle_ending(&heir, &runner, &storage, crate::codes::CANCELLED);
    // Its pause is said; a job that ends never says `job.resumed`.
    heir.sort_events(&mut sorter);
    let said: Vec<_> = heir
        .read_events(&topics, 0, 16)
        .events
        .iter()
        .map(|event| event.topic)
        .collect();
    assert_eq!(said, [topics[0].0], "{said:?}");
    Ok(())
}

/// A resume asked from elsewhere — here the interface — of a job of a track whose end is applied
/// at its boundary takes the generation open of the table of its track, never 0: its end is
/// applied, never refused for a generation it never had (`Registry::job_generation_given`).
#[test]
fn life_resume_from_elsewhere_of_a_track_job_is_applied_by_its_track() -> Outcome {
    let (storage, registry, runner) = life(Answers::AtRelease)?;
    let mut track = Track::open(&registry, TrackId::MAIN)?;
    let job = ask_job(&registry, "ck.run", "{}")?;
    until_written(&registry, &runner, &storage)?;
    registry.cancel_job(job)?;
    let _ = settle(&registry, &runner, &storage);
    track.step(&registry);
    let _ = drain(&registry);
    let path = checkpoint_files(&storage)
        .into_iter()
        .next()
        .ok_or("a checkpoint left")?;
    let asked = ask_resume(&registry, &mut interface(), &path)?;
    assert_eq!(asked.status, Status::Pending, "{asked:?}");
    assert_eq!(
        asked.generation,
        track.commands.generation(),
        "the generation open, never 0"
    );
    let mut ends = settle(&registry, &runner, &storage);
    track.step(&registry);
    ends.extend(drain(&registry));
    assert!(
        ends.iter().any(|end| end.status == Status::Done
            && end.result_as::<ValueResult>().map(|result| result.value) == Some(5)),
        "{ends:?}"
    );
    Ok(())
}

/// What hears `job.finished` on `registry`, and the states it told so far.
fn ends_heard(registry: &Registry) -> Outcome<crate::test_support::Heard> {
    Ok(crate::test_support::Heard::of(registry, &["job.finished"])?)
}

/// The states `job.finished` told so far, in their order.
fn told(heard: &mut crate::test_support::Heard, registry: &Registry) -> Vec<u64> {
    /// Fixed (test): more ends than the tests start jobs.
    const ENDS_READ: usize = 16;
    let told = heard.all(registry, ENDS_READ);
    told.iter().map(|(_, payload)| payload[1]).collect()
}

/// The stop cancels a job kept aside by its pause and one its runner holds, says how many are
/// left until none is, and wakes the host at each end. Faults posed: a job paused not counted →
/// none left at the first look; no wake at the end of a job → the host sleeps to its due.
#[test]
fn the_stop_cancels_the_jobs_left_and_is_woken_by_their_ends() -> Outcome {
    let registry = registry()?;
    let runner = held_jobs(&registry);
    let _wakes = count_service_wakes(&registry);
    let mut heard = ends_heard(&registry)?;
    let paused = start(&registry)?;
    runner.run_once(&registry);
    registry.pause_job(paused)?;
    runner.run_once(&registry);
    let _running = start(&registry)?;
    assert_eq!(registry.cancel_jobs_for_the_stop(), 2);
    // The mark of the wake taken down, as a pass of the host does before it sleeps.
    registry
        .global_wake_asked
        .store(false, core::sync::atomic::Ordering::SeqCst);
    while runner.run_once(&registry) > 0 {}
    // The mark, not the count of the wakes: `job.finished` wakes too, but before its job is over.
    assert!(
        registry
            .global_wake_asked
            .load(core::sync::atomic::Ordering::SeqCst),
        "the end of a job wakes the host that waits for it"
    );
    assert_eq!(registry.cancel_jobs_for_the_stop(), 0);
    assert_eq!(registry.end_jobs_left(), 0);
    assert_eq!(
        told(&mut heard, &registry),
        [u64::from(JobState::Cancelled.byte()); 2]
    );
    Ok(())
}

/// What the runner never runs again is told cancelled by the stop: the job kept aside, the job a
/// stopped runner gives back, the job a step still holds; a step that ends after says nothing
/// more. Fault posed: the end told without its claim → the job of the late step is told twice.
#[test]
fn the_jobs_a_stopped_runner_left_are_told_cancelled_once() -> Outcome {
    let registry = registry()?;
    let runner = held_jobs(&registry);
    let mut heard = ends_heard(&registry)?;
    let paused = start(&registry)?;
    runner.run_once(&registry);
    registry.pause_job(paused)?;
    runner.run_once(&registry);
    // Held by the runner, as by a step that outlives the scheduler.
    let _held = start(&registry)?;
    assert_eq!(registry.end_jobs_left(), 2);
    let cancelled = [u64::from(JobState::Cancelled.byte()); 2];
    assert_eq!(told(&mut heard, &registry), cancelled);
    while runner.run_once(&registry) > 0 {}
    assert_eq!(told(&mut heard, &registry), cancelled);
    assert_eq!(registry.end_jobs_left(), 0);
    Ok(())
}
