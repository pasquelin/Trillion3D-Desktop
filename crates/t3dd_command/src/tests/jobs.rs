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
