//! The background jobs: band, pause and resume, checkpoints, waits.

use super::*;
use crate::envelope::Status;
use crate::gate::{CallRequest, CallTicket};
use crate::jobs::JobState;
use crate::persist::StorageCalls;

fn shared_runner(registry: &Registry) -> std::sync::Arc<RecordingRunner> {
    let runner = std::sync::Arc::new(RecordingRunner::default());
    registry.set_runner(Box::new(SharedRunner(std::sync::Arc::clone(&runner))));
    runner
}

fn start(registry: &Registry) -> Result<crate::ids::JobId, Box<dyn std::error::Error>> {
    let mut source = interface();
    let envelope = registry
        .call(&mut source, CallRequest::json("demo.run", "{}"))
        .ready()
        .ok_or("pending now")?;
    assert_eq!(envelope.status, Status::Pending, "{envelope:?}");
    envelope.job.ok_or_else(|| "a job".into())
}

#[test]
fn background_job_never_takes_frame_time() -> Outcome {
    let registry = registry()?;
    let runner = shared_runner(&registry);
    let mut track = Track::open(&registry, MAIN)?;
    let _job = start(&registry)?;
    let report = track.step(&registry);
    assert_eq!(report.applied, 0, "a job is never applied by a boundary");
    let bands = runner
        .bands
        .lock()
        .map(|bands| bands.clone())
        .unwrap_or_default();
    assert_eq!(bands, [JobPriority::Background]);
    while runner.run_once(&registry) > 0 {}
    assert_eq!(drain(&registry).len(), 1);
    Ok(())
}

#[test]
fn job_pause_resume_keeps_progress() -> Outcome {
    let registry = registry()?;
    let runner = shared_runner(&registry);
    let job = start(&registry)?;
    runner.run_once(&registry);
    assert_eq!(registry.job_info(job).map(|info| info.stage), Some(1));
    registry.pause_job(job)?;
    runner.run_once(&registry);
    assert_eq!(
        registry.job_info(job).map(|info| info.state),
        Some(JobState::Paused)
    );
    assert_eq!(runner.run_once(&registry), 0);
    registry.resume_job(job)?;
    while runner.run_once(&registry) > 0 {}
    let info = registry.job_info(job).ok_or("kept")?;
    assert_eq!((info.state, info.stage), (JobState::Finished, 3));
    assert!(!registry.cancel_job(job)?, "an ended job does not stop");
    Ok(())
}

#[test]
fn job_resumes_from_checkpoint() -> Outcome {
    let registry = registry()?;
    let runner = shared_runner(&registry);
    let job = start(&registry)?;
    runner.run_once(&registry);
    runner.run_once(&registry);
    assert!(registry.cancel_job(job)?);
    runner.run_once(&registry);
    let checkpoints = registry.checkpoints(&mut StorageCalls::immediate(registry.storage()))?;
    assert_eq!(checkpoints.len(), 1);
    assert_eq!(checkpoints[0].stage, 2);
    assert!(!checkpoints[0].stale);
    let mut source = interface();
    let args = format!("{{\"id\":\"{}\"}}", checkpoints[0].path.relative);
    let resumed = registry
        .call(&mut source, CallRequest::json("job.resume", &args))
        .ready()
        .ok_or("now")?;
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

#[test]
fn job_checkpoint_stale_refused() -> Outcome {
    let storage = crate::persist::MemoryStorage::new();
    let first = registry()?;
    let runner = shared_runner(&first);
    let job = start(&first)?;
    runner.run_once(&first);
    first.cancel_job(job)?;
    runner.run_once(&first);
    let mut files = StorageCalls::immediate(first.storage());
    let path = first.checkpoints(&mut files)?[0].path.clone();
    let copied = files.read(&path).map_err(|error| error.cause)?;
    storage.write(&path, &copied).map_err(|error| error.cause)?;
    // Another catalogue: the checkpoint is stale.
    let mut builder = RegistryBuilder::new(DIRECTORY, &settings(), host(true));
    builder.with_storage(Box::new(storage));
    builder.add_set(&DEMO_SET_OF)?;
    builder.add_set(&crate::commands::CORE_SET)?;
    builder.add_set(&super::gate_extra::EXTRA)?;
    let other = builder.freeze()?;
    let other_runner = shared_runner(&other);
    let mut source = interface();
    let pending = other
        .call(
            &mut source,
            CallRequest::json("job.resume", &format!("{{\"id\":\"{}\"}}", path.relative)),
        )
        .ready()
        .ok_or("now")?;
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
        let runner = shared_runner(&registry);
        let job = start(&registry)?;
        let mut source = interface();
        let answer = registry
            .call(
                &mut source,
                CallRequest::json("job.wait", &format!("{{\"id\":\"{job}\",\"wait_ms\":500}}")),
            )
            .ready()
            .ok_or("now")?;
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

#[test]
fn job_wait_answers_pending_then_once() -> Outcome {
    let mut one = settings();
    one.max_waiting_calls = 1;
    let registry = registry_with(&one, host(true), |_| Ok(()))?;
    let runner = shared_runner(&registry);
    let job = start(&registry)?;
    let mut source = interface();
    let wait = format!("{{\"id\":\"{job}\",\"wait_ms\":500}}");
    let first = registry
        .call(&mut source, CallRequest::json("job.wait", &wait))
        .ready()
        .ok_or("now")?;
    assert_eq!(first.status, Status::Pending, "{first:?}");
    // The table of waits is bounded by `link.max_waiting_calls`.
    let second = registry
        .call(&mut source, CallRequest::json("job.wait", &wait))
        .ready()
        .ok_or("now")?;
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

#[test]
fn checkpoint_named_by_its_job_and_erased_at_its_end() -> Outcome {
    let registry = registry()?;
    let runner = shared_runner(&registry);
    let job = start(&registry)?;
    runner.run_once(&registry);
    let mut files = StorageCalls::immediate(registry.storage());
    let checkpoints = registry.checkpoints(&mut files)?;
    assert_eq!(checkpoints.len(), 1);
    let name = checkpoints[0].path.file_name().to_owned();
    // Its birth first (the names sort by age), then the token of the process and the job.
    let own = format!("-{:032x}-{job}.", crate::persist::process_token());
    assert!(name.contains(&own), "{name}");
    assert_eq!(name.find('-'), Some(16), "{name}");
    // It carries the fingerprint of the project.
    let text = files
        .read(&checkpoints[0].path)
        .map_err(|error| error.cause)?;
    assert!(
        String::from_utf8_lossy(&text).contains("project\t0000000000007e57"),
        "{}",
        String::from_utf8_lossy(&text)
    );
    while runner.run_once(&registry) > 0 {}
    assert!(
        registry.checkpoints(&mut files)?.is_empty(),
        "erased at its end"
    );
    Ok(())
}

#[test]
fn checkpoints_bounded_by_checkpoint_kept() -> Outcome {
    let mut one = settings();
    one.job_checkpoint_kept = 1;
    let registry = registry_with(&one, host(true), |_| Ok(()))?;
    let runner = shared_runner(&registry);
    let checkpoints = |registry: &Registry| {
        registry
            .checkpoints(&mut StorageCalls::immediate(registry.storage()))
            .map(|found| {
                found
                    .into_iter()
                    .map(|checkpoint| checkpoint.path.relative)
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
    let mut one = settings();
    one.job_max_running = 1;
    let registry = registry_with(&one, host(true), |_| Ok(()))?;
    registry.set_runner(Box::new(Refusing));
    let mut source = interface();
    // Each call is told why; none finds the table full of jobs that never ran.
    for _ in 0..3 {
        let answer = registry
            .call(&mut source, CallRequest::json("demo.run", "{}"))
            .ready()
            .ok_or("now")?;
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
    let runner = shared_runner(&registry);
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
    let runner = shared_runner(&registry);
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
    let runner = shared_runner(&registry);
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
    let mut one = settings();
    one.job_max_running = 1;
    one.job_finished_kept = 0;
    let registry = registry_with(&one, host(true), |_| Ok(()))?;
    let runner = shared_runner(&registry);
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
    let runner = shared_runner(&registry);
    let job = start(&registry)?;
    runner.run_once(&registry);
    registry.cancel_job(job)?;
    while runner.run_once(&registry) > 0 {}
    let _ = drain(&registry);
    let checkpoints = registry.checkpoints(&mut StorageCalls::immediate(registry.storage()))?;
    let mut source = interface();
    let args = format!("{{\"id\":\"{}\"}}", checkpoints[0].path.relative);
    let asked = registry
        .call(&mut source, CallRequest::json("job.resume", &args))
        .ready()
        .ok_or("now")?;
    assert_eq!(asked.status, Status::Pending, "{asked:?}");
    while runner.run_once(&registry) > 0 {}
    let answers = drain(&registry);
    // One final answer, to the caller's source; none more for the call itself.
    let finals: Vec<_> = answers
        .iter()
        .filter(|answer| answer.status != Status::Pending)
        .collect();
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

/// A registry over `storage`, keeping `kept` checkpoints: two over one storage are two
/// processes on one disk.
fn registry_over(
    storage: Box<dyn crate::persist::StorageBackend>,
    kept: u32,
) -> Result<Registry, Box<dyn std::error::Error>> {
    let mut values = settings();
    values.job_checkpoint_kept = kept;
    let mut builder = RegistryBuilder::new(DIRECTORY, &values, host(true));
    builder.with_storage(storage);
    builder.add_set(&crate::commands::CORE_SET)?;
    builder.add_set(&DEMO_SET_OF)?;
    Ok(builder.freeze()?)
}

/// Two processes on one storage: the job of the first writes its checkpoint twice and still
/// runs; the second runs a job to its end, then writes past the bound of one.
fn running_checkpoint_survives(first: &Registry, second: &Registry) -> Outcome {
    let (first_runner, second_runner) = (shared_runner(first), shared_runner(second));
    let running = start(first)?;
    // Two of its three steps: its checkpoint written twice, and read again by the second
    // write, its lock held all along.
    first_runner.run_once(first);
    first_runner.run_once(first);
    assert_eq!(
        first.job_info(running).map(|info| info.state),
        Some(JobState::Running)
    );
    let before = first.checkpoints(&mut StorageCalls::immediate(first.storage()))?;
    assert_eq!(before.len(), 1);
    // The other process runs a job to its end (its place keeps the number of the first
    // process's job, ended there), then writes past the bound of one: the checkpoint of the
    // job still running elsewhere is locked, and stays.
    let _ = start(second)?;
    while second_runner.run_once(second) > 0 {}
    let _ = start(second)?;
    second_runner.run_once(second);
    let after = second.checkpoints(&mut StorageCalls::immediate(second.storage()))?;
    assert_eq!(after.len(), 2, "{after:?}");
    assert!(after.iter().any(|found| found.path == before[0].path));
    assert!(first.cancel_job(running)?);
    Ok(())
}

#[test]
fn checkpoint_of_a_running_job_is_never_erased_by_another_process() -> Outcome {
    use crate::persist::StorageRoot;
    // On the disk of this machine.
    let folder = TestFolder(std::env::temp_dir().join(format!(
        "t3dd-checkpoints-{}-{}",
        std::process::id(),
        crate::persist::process_token() % 1_000_000
    )));
    let roots = || {
        vec![
            (StorageRoot::Project, folder.0.join("project")),
            (StorageRoot::Backup, folder.0.join("backup")),
            (StorageRoot::Checkpoint, folder.0.join("jobs")),
        ]
    };
    running_checkpoint_survives(
        &registry_over(Box::new(crate::persist::NativeFiles::new(roots())), 1)?,
        &registry_over(Box::new(crate::persist::NativeFiles::new(roots())), 1)?,
    )?;
    // Under locks that forbid reading the file they hold, as some systems take them.
    let storage = std::sync::Arc::new(crate::persist::MemoryStorage::new());
    storage.exclusive_locks(true);
    running_checkpoint_survives(
        &registry_over(Box::new(SharedStorage(std::sync::Arc::clone(&storage))), 1)?,
        &registry_over(Box::new(SharedStorage(std::sync::Arc::clone(&storage))), 1)?,
    )
}

/// A registry over a memory shared with the test, with `values`.
fn registry_in_memory(
    storage: &std::sync::Arc<crate::persist::MemoryStorage>,
    values: &crate::settings::CommandSettingsValues,
) -> Result<Registry, Box<dyn std::error::Error>> {
    let mut builder = RegistryBuilder::new(DIRECTORY, values, host(true));
    builder.with_storage(Box::new(SharedStorage(std::sync::Arc::clone(storage))));
    builder.add_set(&crate::commands::CORE_SET)?;
    builder.add_set(&DEMO_SET_OF)?;
    Ok(builder.freeze()?)
}

/// The names of the files the checkpoints of `demo.run` leave.
fn checkpoint_files(storage: &crate::persist::MemoryStorage) -> Vec<String> {
    crate::persist::StoragePath::new(crate::persist::StorageRoot::Checkpoint, "demo.run")
        .and_then(|folder| storage.list(&folder).ok())
        .unwrap_or_default()
}

/// Asks `job.resume` of `path`, its job run to its end: the final answer.
fn resume_and_run(
    registry: &Registry,
    runner: &RecordingRunner,
    path: &str,
) -> Result<Box<crate::envelope::Envelope>, Box<dyn std::error::Error>> {
    let mut source = interface();
    let asked = registry
        .call(
            &mut source,
            CallRequest::json("job.resume", &format!("{{\"id\":\"{path}\"}}")),
        )
        .ready()
        .ok_or("now")?;
    if asked.status != Status::Pending {
        return Ok(asked);
    }
    let mut answers = Vec::new();
    while runner.run_once(registry) > 0 {
        answers.extend(drain(registry));
    }
    answers.extend(drain(registry));
    answers
        .into_iter()
        .rev()
        .find(|answer| answer.status != Status::Pending)
        .ok_or_else(|| "an answer".into())
}

/// A job of `demo.run` cancelled after its first step: its checkpoint, by its path.
fn cancelled_checkpoint(
    registry: &Registry,
    runner: &RecordingRunner,
) -> Result<String, Box<dyn std::error::Error>> {
    let job = start(registry)?;
    runner.run_once(registry);
    registry.cancel_job(job)?;
    while runner.run_once(registry) > 0 {}
    let _ = drain(registry);
    let found = registry.checkpoints(&mut StorageCalls::immediate(registry.storage()))?;
    Ok(found.first().ok_or("a checkpoint")?.path.relative.clone())
}

#[test]
fn resume_on_a_full_table_is_busy_and_keeps_its_checkpoint() -> Outcome {
    let storage = std::sync::Arc::new(crate::persist::MemoryStorage::new());
    // Two places: one for a job that runs, one for the call that resumes.
    let mut two = settings();
    two.job_max_running = 2;
    let registry = registry_in_memory(&storage, &two)?;
    let runner = shared_runner(&registry);
    let path = cancelled_checkpoint(&registry, &runner)?;
    // The table full (a job paused keeps its place): the resume is busy, and the
    // checkpoint stays.
    let running = start(&registry)?;
    registry.pause_job(running)?;
    let busy = resume_and_run(&registry, &runner, &path)?;
    assert_eq!(busy.error_code(), Some(crate::codes::BUSY), "{busy:?}");
    let files = checkpoint_files(&storage);
    assert!(
        files.iter().any(|name| path.ends_with(name.as_str())),
        "{files:?}"
    );
    // A place free again, it resumes.
    registry.resume_job(running)?;
    while runner.run_once(&registry) > 0 {}
    let _ = drain(&registry);
    assert!(
        registry
            .job_info(running)
            .is_some_and(|info| info.state.is_over())
    );
    let resumed = resume_and_run(&registry, &runner, &path)?;
    assert_eq!(resumed.error_code(), None, "{resumed:?}");
    Ok(())
}

#[test]
fn lock_of_a_checkpoint_never_outlives_its_job() -> Outcome {
    let storage = std::sync::Arc::new(crate::persist::MemoryStorage::new());
    let registry = registry_in_memory(&storage, &settings())?;
    let runner = shared_runner(&registry);
    // Its first checkpoint cannot be written (its lock can): the job fails, no file stays.
    storage.fail_writes_after(1);
    let _ = start(&registry)?;
    while runner.run_once(&registry) > 0 {}
    let _ = drain(&registry);
    storage.fail_writes_after(0);
    assert_eq!(checkpoint_files(&storage), Vec::<String>::new());
    // To its end: nothing stays.
    let _ = start(&registry)?;
    while runner.run_once(&registry) > 0 {}
    let _ = drain(&registry);
    assert_eq!(checkpoint_files(&storage), Vec::<String>::new());
    // Cancelled, then resumed to its end: nothing stays.
    let path = cancelled_checkpoint(&registry, &runner)?;
    assert_eq!(checkpoint_files(&storage).len(), 2);
    let resumed = resume_and_run(&registry, &runner, &path)?;
    assert_eq!(resumed.error_code(), None, "{resumed:?}");
    assert_eq!(checkpoint_files(&storage), Vec::<String>::new());
    // A lock left alone (a process cut before its checkpoint): the housekeeping of the next
    // checkpoint erases it; that job's end leaves nothing.
    let folder =
        crate::persist::StoragePath::new(crate::persist::StorageRoot::Checkpoint, "demo.run")
            .ok_or("a folder")?;
    let stray = folder
        .join("0000000000000001-00000000000000000000000000000001-9v9.ckpt.lock")
        .ok_or("a lock")?;
    storage.write(&stray, &[]).map_err(crate::persist::io)?;
    let _ = start(&registry)?;
    while runner.run_once(&registry) > 0 {}
    let _ = drain(&registry);
    assert_eq!(checkpoint_files(&storage), Vec::<String>::new());
    Ok(())
}

#[test]
fn resume_of_a_checkpoint_whose_job_lives_is_busy() -> Outcome {
    let storage = std::sync::Arc::new(crate::persist::MemoryStorage::new());
    storage.exclusive_locks(true);
    let first = registry_in_memory(&storage, &settings())?;
    let second = registry_in_memory(&storage, &settings())?;
    let (first_runner, second_runner) = (shared_runner(&first), shared_runner(&second));
    let running = start(&first)?;
    first_runner.run_once(&first);
    // Paused, its job lives and holds its checkpoint; the runner leaves it.
    first.pause_job(running)?;
    let found = first.checkpoints(&mut StorageCalls::immediate(first.storage()))?;
    let path = found.first().ok_or("a checkpoint")?.path.relative.clone();
    // In the same process, and in another: its job lives, the resume is busy, nothing goes.
    for (registry, runner) in [(&first, &first_runner), (&second, &second_runner)] {
        let busy = resume_and_run(registry, runner, &path)?;
        assert_eq!(busy.error_code(), Some(crate::codes::BUSY), "{busy:?}");
        assert_eq!(checkpoint_files(&storage).len(), 2);
    }
    assert!(
        first
            .job_info(running)
            .is_some_and(|info| !info.state.is_over())
    );
    assert!(first.cancel_job(running)?);
    Ok(())
}

/// A runner that refuses the jobs of `demo.run` while `refuse` is set, and runs the rest.
struct RefusingRenders {
    inner: std::sync::Arc<RecordingRunner>,
    refuse: std::sync::atomic::AtomicBool,
}

impl BackgroundRunner for RefusingRenders {
    fn spawn(&self, job: JobTask) -> Result<(), Box<crate::jobs::SpawnRefused>> {
        if job.command() == "demo.run" && self.refuse.load(std::sync::atomic::Ordering::Relaxed) {
            return Err(Box::new(crate::jobs::SpawnRefused {
                task: job,
                error: CommandError::new(
                    crate::codes::UNAVAILABLE,
                    t3dd_base::message!("the runner is stopping"),
                ),
            }));
        }
        SharedRunner(std::sync::Arc::clone(&self.inner)).spawn(job)
    }
}

/// The refusing runner, shared with the test.
struct SharedRefusing(std::sync::Arc<RefusingRenders>);

impl BackgroundRunner for SharedRefusing {
    fn spawn(&self, job: JobTask) -> Result<(), Box<crate::jobs::SpawnRefused>> {
        self.0.spawn(job)
    }
}

// --- The life of a checkpoint, one test per transition, at once and answering later -------

/// Runs one round: the jobs once, the storage answered, the jobs woken.
#[expect(
    clippy::vec_box,
    reason = "the box of a call moves between the queues and tables, never copied nor freed on the frame"
)]
fn round(
    registry: &Registry,
    runner: &RecordingRunner,
    storage: &crate::persist::MemoryStorage,
    answers: &mut Vec<Box<crate::envelope::Envelope>>,
) -> bool {
    let ran = runner.run_once(registry);
    let released = storage.release();
    let woken = registry.service_storage();
    answers.extend(drain(registry));
    ran > 0 || released > 0 || woken > 0
}

/// Runs rounds until nothing moves: every answer given.
#[expect(
    clippy::vec_box,
    reason = "the box of a call moves between the queues and tables, never copied nor freed on the frame"
)]
fn settle(
    registry: &Registry,
    runner: &RecordingRunner,
    storage: &crate::persist::MemoryStorage,
) -> Vec<Box<crate::envelope::Envelope>> {
    let mut answers = Vec::new();
    for _ in 0..1024 {
        if !round(registry, runner, storage, &mut answers) {
            break;
        }
    }
    answers
}

/// Runs rounds until `seen` holds of the files of `demo.run`.
#[expect(
    clippy::vec_box,
    reason = "the box of a call moves between the queues and tables, never copied nor freed on the frame"
)]
fn until(
    registry: &Registry,
    runner: &RecordingRunner,
    storage: &crate::persist::MemoryStorage,
    seen: impl Fn(&[String]) -> bool,
) -> Result<Vec<Box<crate::envelope::Envelope>>, Box<dyn std::error::Error>> {
    let mut answers = Vec::new();
    for _ in 0..1024 {
        if seen(&checkpoint_files(storage)) {
            return Ok(answers);
        }
        if !round(registry, runner, storage, &mut answers) {
            break;
        }
    }
    if seen(&checkpoint_files(storage)) {
        return Ok(answers);
    }
    Err(format!("never seen: {:?}", checkpoint_files(storage)).into())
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

/// A storage, a registry over it, and its runner.
type Life = (
    std::sync::Arc<crate::persist::MemoryStorage>,
    Registry,
    std::sync::Arc<RecordingRunner>,
);

/// A storage at once or answering later, its locks exclusive, and a registry over it.
fn life(later: bool) -> Result<Life, Box<dyn std::error::Error>> {
    let storage = std::sync::Arc::new(crate::persist::MemoryStorage::new());
    storage.exclusive_locks(true);
    let registry = registry_in_memory(&storage, &settings())?;
    let runner = shared_runner(&registry);
    storage.answer_later(later);
    Ok((storage, registry, runner))
}

/// A job of `demo.run` cancelled once its first checkpoint is written: the path of it.
fn left_checkpoint(
    registry: &Registry,
    runner: &RecordingRunner,
    storage: &crate::persist::MemoryStorage,
) -> Result<String, Box<dyn std::error::Error>> {
    let job = start(registry)?;
    until(registry, runner, storage, |files| {
        files.iter().any(|name| name.ends_with(".ckpt"))
    })?;
    registry.cancel_job(job)?;
    let _ = settle(registry, runner, storage);
    let name = checkpoint_files(storage)
        .into_iter()
        .find(|name| name.ends_with(".ckpt"))
        .ok_or("a checkpoint")?;
    Ok(format!("demo.run/{name}"))
}

/// Asks `job.resume` of `path` from `source`.
fn ask_resume(
    registry: &Registry,
    source: &mut crate::endpoint::CallSource,
    path: &str,
) -> Result<Box<crate::envelope::Envelope>, Box<dyn std::error::Error>> {
    registry
        .call(
            source,
            CallRequest::json("job.resume", &format!("{{\"id\":\"{path}\"}}")),
        )
        .ready()
        .ok_or_else(|| "now".into())
}

#[test]
fn life_written_locked_then_erased_at_the_end() -> Outcome {
    for later in [false, true] {
        let (storage, registry, runner) = life(later)?;
        let _ = start(&registry)?;
        // Locked before its first checkpoint, then written next to its lock.
        until(&registry, &runner, &storage, |files| {
            files.iter().any(|name| name.ends_with(".ckpt"))
        })?;
        let files = checkpoint_files(&storage);
        assert_eq!(files.len(), 2, "{files:?}");
        assert!(files.iter().any(|name| name.ends_with(".ckpt.lock")));
        // At its end: nothing stays.
        let answers = settle(&registry, &runner, &storage);
        assert!(answers.iter().any(|answer| answer.status == Status::Done));
        assert_eq!(
            checkpoint_files(&storage),
            Vec::<String>::new(),
            "later {later}"
        );
    }
    Ok(())
}

#[test]
fn life_left_by_a_cancel_with_its_lock_free() -> Outcome {
    for later in [false, true] {
        let (storage, registry, runner) = life(later)?;
        let path = left_checkpoint(&registry, &runner, &storage)?;
        let lock = crate::persist::StoragePath::new(
            crate::persist::StorageRoot::Checkpoint,
            &format!("{path}.lock"),
        )
        .ok_or("a path")?;
        assert_eq!(checkpoint_files(&storage).len(), 2);
        assert!(
            crate::persist::StorageBackend::try_lock(&*storage, &lock)
                .map_err(crate::persist::io)?
                .is_some(),
            "later {later}"
        );
    }
    Ok(())
}

#[test]
fn life_taken_started_once_then_erased() -> Outcome {
    for later in [false, true] {
        let (storage, registry, runner) = life(later)?;
        let path = left_checkpoint(&registry, &runner, &storage)?;
        let before = renders(&registry);
        let mut source = interface();
        let asked = ask_resume(&registry, &mut source, &path)?;
        assert_eq!(asked.status, Status::Pending, "{asked:?}");
        let answers = settle(&registry, &runner, &storage);
        let finals: Vec<_> = answers
            .iter()
            .filter(|answer| answer.status != Status::Pending)
            .collect();
        assert_eq!(finals.len(), 1, "later {later}: {answers:?}");
        assert_eq!(finals[0].status, Status::Done);
        assert_eq!(renders(&registry), before + 1);
        assert_eq!(
            checkpoint_files(&storage),
            Vec::<String>::new(),
            "later {later}"
        );
    }
    Ok(())
}

#[test]
fn life_two_resumes_at_once_start_one_job() -> Outcome {
    for later in [false, true] {
        let (storage, registry, runner) = life(later)?;
        let path = left_checkpoint(&registry, &runner, &storage)?;
        let before = renders(&registry);
        let (mut first, mut second) = (interface(), interface());
        let _ = ask_resume(&registry, &mut first, &path)?;
        let _ = ask_resume(&registry, &mut second, &path)?;
        let answers = settle(&registry, &runner, &storage);
        // One job, one success; the other finds nothing, or the lock held.
        assert_eq!(renders(&registry), before + 1, "later {later}: {answers:?}");
        let finals: Vec<_> = answers
            .iter()
            .filter(|answer| answer.status != Status::Pending)
            .collect();
        assert_eq!(finals.len(), 2, "later {later}: {answers:?}");
        assert_eq!(
            finals
                .iter()
                .filter(|answer| answer.status == Status::Done)
                .count(),
            1
        );
        assert!(finals.iter().any(|answer| matches!(
            answer.error_code(),
            Some(code) if code == crate::codes::NOT_FOUND || code == crate::codes::BUSY
        )));
        assert_eq!(
            checkpoint_files(&storage),
            Vec::<String>::new(),
            "later {later}"
        );
    }
    Ok(())
}

#[test]
fn life_given_back_when_the_resume_is_cancelled_before_the_start() -> Outcome {
    // Between the take and the start only when the storage answers later: at once, both
    // happen in one step.
    let (storage, registry, runner) = life(true)?;
    let path = left_checkpoint(&registry, &runner, &storage)?;
    let before = renders(&registry);
    let mut source = interface();
    let asked = ask_resume(&registry, &mut source, &path)?;
    let resume = asked.job.ok_or("the call goes on as a job")?;
    // Taken, its reading not yet answered: the call is cancelled.
    let mut answers = Vec::new();
    for _ in 0..1024 {
        if checkpoint_files(&storage)
            .iter()
            .any(|name| name.contains(".taken-"))
        {
            break;
        }
        let _ = round(&registry, &runner, &storage, &mut answers);
    }
    assert!(
        checkpoint_files(&storage)
            .iter()
            .any(|name| name.contains(".taken-")),
        "{:?}",
        checkpoint_files(&storage)
    );
    registry.cancel_job(resume)?;
    let _ = settle(&registry, &runner, &storage);
    // The point is back, its job never started.
    let files = checkpoint_files(&storage);
    assert!(
        files.iter().any(|name| path.ends_with(name.as_str())),
        "{files:?}"
    );
    assert!(
        !files.iter().any(|name| name.contains(".taken-")),
        "{files:?}"
    );
    assert_eq!(renders(&registry), before);
    Ok(())
}

#[test]
fn life_given_back_when_the_runner_refuses() -> Outcome {
    for later in [false, true] {
        let storage = std::sync::Arc::new(crate::persist::MemoryStorage::new());
        let registry = registry_in_memory(&storage, &settings())?;
        let inner = std::sync::Arc::new(RecordingRunner::default());
        let runner = std::sync::Arc::new(RefusingRenders {
            inner: std::sync::Arc::clone(&inner),
            refuse: std::sync::atomic::AtomicBool::new(false),
        });
        registry.set_runner(Box::new(SharedRefusing(std::sync::Arc::clone(&runner))));
        storage.answer_later(later);
        let path = left_checkpoint(&registry, &inner, &storage)?;
        let file = crate::persist::StoragePath::new(crate::persist::StorageRoot::Checkpoint, &path)
            .ok_or("a path")?;
        let bytes = storage.read(&file).map_err(crate::persist::io)?;
        runner
            .refuse
            .store(true, std::sync::atomic::Ordering::Relaxed);
        let mut source = interface();
        let _ = ask_resume(&registry, &mut source, &path)?;
        let answers = settle(&registry, &inner, &storage);
        let finals: Vec<_> = answers
            .iter()
            .filter(|answer| answer.status != Status::Pending)
            .collect();
        assert_eq!(finals.len(), 1, "later {later}: {answers:?}");
        assert_eq!(finals[0].error_code(), Some(crate::codes::UNAVAILABLE));
        assert_eq!(storage.read(&file).ok(), Some(bytes), "later {later}");
        assert!(
            !checkpoint_files(&storage)
                .iter()
                .any(|name| name.contains(".taken-"))
        );
    }
    Ok(())
}

#[test]
fn life_housekeeping_during_the_first_write_of_another_job_breaks_nothing() -> Outcome {
    // Locks that hold nothing (as a system without them): only the rules keep a living
    // lock.
    let storage = std::sync::Arc::new(crate::persist::MemoryStorage::new());
    let mut one = settings();
    one.job_checkpoint_kept = 1;
    let registry = registry_in_memory(&storage, &one)?;
    let runner = shared_runner(&registry);
    // A job takes its lock, its first checkpoint waits on the storage.
    storage.answer_later(true);
    let slow = start(&registry)?;
    runner.run_once(&registry);
    let locks = checkpoint_files(&storage);
    assert_eq!(locks.len(), 1, "{locks:?}");
    // Another job writes its checkpoint meanwhile, and keeps the folder.
    storage.answer_later(false);
    let quick = start(&registry)?;
    runner.run_once(&registry);
    let files = checkpoint_files(&storage);
    assert!(files.contains(&locks[0]), "{files:?}");
    // Both run to their end, nothing failed, nothing stays.
    let answers = settle(&registry, &runner, &storage);
    for job in [slow, quick] {
        assert_eq!(
            registry.job_info(job).map(|info| info.state),
            Some(JobState::Finished),
            "{answers:?}"
        );
    }
    assert!(
        answers
            .iter()
            .all(|answer| answer.error_code().is_none() && answer.warnings.codes().is_empty()),
        "{answers:?}"
    );
    assert_eq!(checkpoint_files(&storage), Vec::<String>::new());
    Ok(())
}

#[test]
fn life_abandoned_files_tidied_after_the_grace() -> Outcome {
    for later in [false, true] {
        let (storage, registry, runner) = life(later)?;
        let folder =
            crate::persist::StoragePath::new(crate::persist::StorageRoot::Checkpoint, "demo.run")
                .ok_or("a folder")?;
        let now = t3dd_base::UtcClock::now().0;
        let foreign = 7_u128;
        let name = |born: i64, job: &str| format!("{born:016x}-{foreign:032x}-{job}.ckpt");
        let write = |file: String| -> Outcome {
            let path = folder.join(&file).ok_or("a path")?;
            storage.write(&path, b"").map_err(crate::persist::io)?;
            Ok(())
        };
        // A lock alone, old: its process gone. A lock alone, young: maybe about to be taken.
        write(format!("{}.lock", name(1, "1v1")))?;
        write(format!("{}.lock", name(now, "2v1")))?;
        // A point taken by a process gone, its lock free.
        let taken = name(2, "3v1");
        write(format!("{taken}.lock"))?;
        write(format!("{taken}.taken-{foreign:032x}"))?;
        // A job writes a checkpoint: the housekeeping runs.
        let _ = start(&registry)?;
        let _ = settle(&registry, &runner, &storage);
        let files = checkpoint_files(&storage);
        assert!(
            !files.contains(&format!("{}.lock", name(1, "1v1"))),
            "later {later}: {files:?}"
        );
        assert!(
            files.contains(&format!("{}.lock", name(now, "2v1"))),
            "{files:?}"
        );
        assert!(files.contains(&taken), "{files:?}");
        assert!(
            !files.iter().any(|file| file.contains(".taken-")),
            "{files:?}"
        );
    }
    Ok(())
}

#[test]
fn reserved_place_is_hidden_until_its_start() -> Outcome {
    let registry = registry()?;
    let _runner = shared_runner(&registry);
    let place = registry.reserve_job()?;
    let id = place.id();
    // Neither listed nor known: a job that never started is not shown.
    assert!(registry.job_info(id).is_none());
    assert!(registry.jobs.listed().all(|listed| listed != id));
    let mut source = interface();
    let status = registry
        .call(
            &mut source,
            CallRequest::json("job.status", &format!("{{\"id\":\"{id}\"}}")),
        )
        .ready()
        .ok_or("at once")?;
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
