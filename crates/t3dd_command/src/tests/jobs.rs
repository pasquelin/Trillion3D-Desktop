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
