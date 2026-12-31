//! The end of the lot: batches, the call by name, scripts as commands, the asynchronous
//! storage, the end of a job applied at a boundary, the sliced undo, the events of the
//! registry, and the named tests of the plan of tests.

use std::sync::Arc;
use t3dd_base::test_support::{Outcome, handle_at};

use super::global_service::wakes_of;
use super::*;
use crate::codes;
use crate::decl::Effect;
use crate::endpoint::Grants;
use crate::envelope::Status;
use crate::events::TopicId;
use crate::gate::{CallRequest, CallTicket};
use crate::history::StepSink;
use crate::ids::{AuthorKind, CallOrigin, InvocationId, SourceId, StepGroup, StepScope};
use crate::jobs::JobState;
use crate::persist::{MemoryStorage, StoragePath};
use crate::{
    CALL_BY_NAME, COMMAND_LIST, EVENT_READ, EVENT_SUBSCRIBE, JOB_CANCEL, JOB_WAIT, RUN_BATCH,
};

fn doc() -> DocumentId {
    DocumentId::from_raw(handle_at(0))
}

fn open_doc(track: &mut Track, value: i64) -> Outcome {
    track
        .world
        .resource::<OpenDocuments>()
        .ok_or("documents")?
        .open(doc(), Box::new(TestDocument { value, revision: 0 }));
    Ok(())
}

fn doc_value(track: &mut Track) -> Option<i64> {
    let documents = track.world.resource::<OpenDocuments>()?;
    let access = documents.get_mut(doc())?;
    access
        .as_any_mut()
        .downcast_mut::<TestDocument>()
        .map(|document| document.value)
}

/// An agent's source granted reads only.
fn reader() -> CallSource {
    CallSource::new(
        7,
        CallOrigin::Local,
        Grants::NONE.grant(Effect::Observe),
        (AuthorKind::Agent, 1),
        false,
    )
}

// --- Batches ---------------------------------------------------------------------------

#[test]
fn atomic_batch_rolls_back() -> Outcome {
    let registry = registry()?;
    let mut track = Track::open(&registry, TrackId::MAIN)?;
    open_doc(&mut track, 1)?;
    let mut source = interface();
    let steps = r#"{"atomic":true,"steps":[
        {"name":"demo.set_value","args":{"document":"0v1","value":5}},
        {"name":"demo.set_value","args":{"document":"0v1","value":7}},
        {"name":"demo.set_value","args":{"document":"9v9","value":8}}]}"#;
    let envelope = call_on_track(
        &registry,
        &mut track,
        &mut source,
        CallRequest::json(RUN_BATCH, steps),
    )?;
    assert_eq!(envelope.status, Status::Failed, "{envelope:?}");
    assert_eq!(doc_value(&mut track), Some(1));
    assert_eq!(
        track.history.steps(doc()).map(|(steps, _)| steps.len()),
        Some(0)
    );
    Ok(())
}

/// `history.list` and `history.get` read the history as steps of a batch, all or nothing or not:
/// the step the batch recorded before them included.
#[test]
fn a_batch_reads_the_history_of_its_document() -> Outcome {
    for atomic in [false, true] {
        let registry = registry()?;
        let mut track = Track::open(&registry, TrackId::MAIN)?;
        open_doc(&mut track, 1)?;
        let mut source = interface();
        let steps = format!(
            r#"{{"atomic":{atomic},"steps":[
            {{"name":"demo.set_value","args":{{"document":"0v1","value":5}}}},
            {{"name":"history.list","args":{{"document":"0v1"}}}},
            {{"name":"history.get","args":{{"document":"0v1","step":1}}}}]}}"#
        );
        let envelope = call_on_track(
            &registry,
            &mut track,
            &mut source,
            CallRequest::json(RUN_BATCH, &steps),
        )?;
        assert_eq!(envelope.status, Status::Done, "{envelope:?}");
        let result = envelope
            .result_as::<crate::batch::BatchResult>()
            .ok_or("a result")?;
        for read in &result.steps[1..] {
            assert_eq!(read.status, "done", "{atomic}: {read:?}");
            let page: serde_json::Value = serde_json::from_str(&read.result)?;
            let listed: Vec<_> = page["steps"]
                .as_array()
                .ok_or("the steps")?
                .iter()
                .map(|step| (step["step"].as_u64(), step["applied"].as_bool()))
                .collect();
            assert_eq!(listed, [(Some(1), Some(true))], "{atomic}: {read:?}");
        }
        assert_eq!(doc_value(&mut track), Some(5));
    }
    Ok(())
}

/// A batch all or nothing put back leaves what could be redone, and the state saved there; one
/// that ends well drops it, as any new edit does.
#[test]
fn a_batch_put_back_keeps_what_could_be_redone() -> Outcome {
    for fails in [true, false] {
        let registry = registry()?;
        let mut track = Track::open(&registry, TrackId::MAIN)?;
        open_doc(&mut track, 1)?;
        let mut source = interface();
        let mut play = |track: &mut Track, name: &str, args: &str| {
            call_on_track(&registry, track, &mut source, CallRequest::json(name, args))
        };
        for value in [5, 7] {
            // Each the end of its own gesture: two steps, not one that goes on.
            let args = format!(r#"{{"document":"0v1","value":{value},"phase":"end"}}"#);
            play(&mut track, "demo.set_value", &args)?;
        }
        track.history.mark_saved(doc());
        play(&mut track, "history.undo", r#"{"document":"0v1"}"#)?;
        assert_eq!(doc_value(&mut track), Some(5));
        let bytes = track.history.bytes(doc());
        // The last step names a document that is not open, when the batch must fail.
        let last = if fails { "9v9" } else { "0v1" };
        let batch = format!(
            r#"{{"atomic":true,"steps":[
            {{"name":"demo.set_value","args":{{"document":"0v1","value":8}}}},
            {{"name":"demo.set_value","args":{{"document":"0v1","value":9}}}},
            {{"name":"demo.set_value","args":{{"document":"{last}","value":10}}}}]}}"#
        );
        let answer = play(&mut track, RUN_BATCH, &batch)?;
        let redone = play(&mut track, "history.redo", r#"{"document":"0v1"}"#)?;
        if fails {
            assert_eq!(answer.status, Status::Failed, "{answer:?}");
            assert_eq!(redone.status, Status::Done, "{redone:?}");
            assert_eq!(doc_value(&mut track), Some(7), "the step undone is redone");
            assert_eq!(track.history.bytes(doc()), bytes, "the same steps held");
            assert!(track.history.is_clean(doc()), "back at the state saved");
        } else {
            assert_eq!(answer.status, Status::Done, "{answer:?}");
            assert_eq!(redone.status, Status::Unchanged, "{redone:?}");
            assert_eq!(doc_value(&mut track), Some(10));
        }
    }
    Ok(())
}

#[test]
fn batch_cites_earlier_step_and_returns_only_requested() -> Outcome {
    let registry = registry()?;
    let mut track = Track::open(&registry, TrackId::MAIN)?;
    open_doc(&mut track, 0)?;
    let mut source = interface();
    let steps = r#"{"return":[1],"steps":[
        {"name":"demo.set","args":{"value":4}},
        {"name":"demo.set_value","args":{"document":"0v1","value":{"$step":0,"pointer":"/value"}}}]}"#;
    let envelope = call_on_track(
        &registry,
        &mut track,
        &mut source,
        CallRequest::json(RUN_BATCH, steps),
    )?;
    assert_eq!(envelope.status, Status::Done, "{envelope:?}");
    let result = envelope
        .result_as::<crate::batch::BatchResult>()
        .ok_or("a result")?;
    assert_eq!(result.applied, 2);
    assert_eq!(result.steps.len(), 1);
    assert_eq!(result.steps[0].step, 1);
    assert_eq!(doc_value(&mut track), Some(4));
    // The step the batch made in the document carries the group of the batch: undone by
    // `history.undo {group}`, in every document the batch touched.
    let undo = format!("{{\"document\":\"0v1\",\"group\":{}}}", result.group);
    let undone = call_on_track(
        &registry,
        &mut track,
        &mut source,
        CallRequest::json("history.undo", &undo),
    )?;
    assert_eq!(undone.status, Status::Done, "{undone:?}");
    assert_eq!(doc_value(&mut track), Some(0));
    Ok(())
}

/// The refusal of the batch `steps` by the gate.
fn refused_batch(registry: &Registry, steps: &str) -> Outcome<String> {
    let refused = called_at_once(registry, &mut interface(), RUN_BATCH, steps)?;
    assert_eq!(refused.status, Status::Failed, "{refused:?}");
    Ok(format!(
        "{}: {}",
        refused.error_code_text().ok_or("a code")?,
        refused.error_text().ok_or("a reason")?
    ))
}

/// A key `$step` of the arguments of the caller is never read as a reference: escaped, it is
/// given as it is; not escaped, the gate says how to write it. A reference to a step not before
/// it, and a result asked of no step, are refused by the gate, before anything applies.
#[test]
fn a_batch_tells_a_reference_from_a_key_of_the_caller() -> Outcome {
    let registry = registry()?;
    let _track = Track::open(&registry, TrackId::MAIN)?;
    for (args, why) in [
        (
            r#"{"value":{"$step":0,"pointer":"/value","unit":"m"}}"#,
            "$$step",
        ),
        (r#"{"value":{"$step":"zero"}}"#, "$$step"),
        (r#"{"value":{"$step":0,"pointer":7}}"#, "$$step"),
        (r#"{"value":{"$step":1}}"#, "did not run before"),
    ] {
        let steps = format!(
            r#"{{"steps":[{{"name":"demo.set","args":{{"value":4}}}},{{"name":"demo.set","args":{args}}}]}}"#
        );
        let refused = refused_batch(&registry, &steps)?;
        assert!(
            refused.starts_with(codes::REF_DANGLING.as_str()) && refused.contains(why),
            "{args}: {refused}"
        );
    }
    // Escaped, the key is the caller's: the reader of the command judges it, at the gate.
    let steps = r#"{"steps":[{"name":"demo.set","args":{"value":4,"$$step":0}}]}"#;
    let refused = refused_batch(&registry, steps)?;
    assert!(
        refused.starts_with(codes::INVALID_ARGUMENTS.as_str()) && refused.contains("$step"),
        "{refused}"
    );
    let steps = r#"{"return":[0,2],"steps":[{"name":"demo.set","args":{"value":4}}]}"#;
    let refused = refused_batch(&registry, steps)?;
    assert!(refused.contains("step 2"), "{refused}");
    Ok(())
}

/// A step available on one track only.
fn off_the_main_track(ctx: &ObserveCtx<'_>) -> Result<(), CommandError> {
    if ctx.site.track == TrackId::MAIN {
        return Err(CommandError::new(
            codes::UNAVAILABLE,
            t3dd_base::message!("not on the main track"),
        ));
    }
    Ok(())
}

static PROBE_ELSEWHERE: CommandDecl = CommandDecl::new(
    "gi.get",
    "Read what is selected, off the main track.",
    desc!(crate::commands::NoArgs),
    desc!(ValueResult),
    Entry::Observe(demo_get),
)
.examples(ONE)
.available(off_the_main_track);
static ELSEWHERE_SET: CommandSet = CommandSet {
    module: Some(ModuleName("gi")),
    commands: &[&PROBE_ELSEWHERE],
    topics: &[],
};

/// The steps of a batch are available or not on the track of the batch.
#[test]
fn a_batch_reads_what_is_available_on_its_own_track() -> Outcome {
    let registry = registry_with(&settings(), host(true), |builder| {
        builder.add_set(&ELSEWHERE_SET).map(|_| ())
    })?;
    let other = TrackId::from_raw(1);
    let _main = Track::open(&registry, TrackId::MAIN)?;
    let _other = Track::open(&registry, other)?;
    let steps = r#"{"steps":[{"name":"gi.get","args":{}}]}"#;
    let refused = refused_batch(&registry, steps)?;
    assert!(
        refused.starts_with(codes::UNAVAILABLE.as_str()) && refused.contains("step 0"),
        "{refused}"
    );
    let queued = registry.call(
        &mut interface(),
        CallRequest::json(RUN_BATCH, steps).on(other),
    );
    assert!(
        matches!(queued, CallTicket::Queued(_)),
        "{:?}",
        queued.ready()
    );
    Ok(())
}

#[test]
fn batch_checks_each_step_against_the_caller() -> Outcome {
    let registry = registry()?;
    let _track = Track::open(&registry, TrackId::MAIN)?;
    let mut reader = reader();
    let refused = called_at_once(
        &registry,
        &mut reader,
        RUN_BATCH,
        r#"{"steps":[{"name":"demo.set","args":{"value":1}}]}"#,
    )?;
    assert_eq!(refused.error_code(), Some(codes::PERMISSION_DENIED));
    let accepted = registry.call(
        &mut reader,
        CallRequest::json(RUN_BATCH, r#"{"steps":[{"name":"demo.get","args":{}}]}"#),
    );
    assert!(
        matches!(accepted, CallTicket::Queued(_)),
        "{:?}",
        accepted.ready()
    );
    Ok(())
}

/// The check of a command that asks a person whatever the caller holds, and refuses the value 13.
fn asks_a_person(
    _registry: &Registry,
    args: &dyn Reflect,
    grants: Grants,
) -> Result<bool, CommandError> {
    let value = t3dd_reflect::value_as::<ValueArgs>(args).map(|args| args.value);
    if value == Some(13) {
        return Err(CommandError::new(
            codes::PERMISSION_DENIED,
            t3dd_base::message!("not this one"),
        ));
    }
    Ok(!grants.approve())
}

static PROBE_ASKING: CommandDecl = CommandDecl::new(
    "gi.set",
    "Set a value a person agrees to.",
    desc!(ValueArgs),
    desc!(ValueResult),
    Entry::Observe(demo_get),
)
.examples(ONE)
.checked_by(asks_a_person);
static ASKING_SET: CommandSet = CommandSet {
    module: Some(ModuleName("gi")),
    commands: &[&PROBE_ASKING],
    topics: &[],
};

/// The check a command declares holds for a step of a batch: what a person agrees to waits for
/// her, whether its arguments are written or come from a step before, and what it refuses is
/// refused. Fault caught: a program that plays by a batch what its own call asks a person.
#[test]
fn a_batch_asks_what_the_command_of_each_step_asks() -> Outcome {
    let registry = registry_with(&settings(), host(true), |builder| {
        builder.add_set(&ASKING_SET).map(|_| ())
    })?;
    let _track = Track::open(&registry, TrackId::MAIN)?;
    let mut program = CallSource::new(
        7,
        CallOrigin::Local,
        Grants::NONE.grant_all().grant_admin(),
        (AuthorKind::Agent, 1),
        false,
    );
    let written = r#"{"steps":[{"name":"gi.set","args":{"value":4}}]}"#;
    let cited = r#"{"steps":[{"name":"demo.get","args":{}},
        {"name":"gi.set","args":{"value":{"$step":0,"pointer":"/value"}}}]}"#;
    for steps in [written, cited] {
        let held = called_at_once(&registry, &mut program, RUN_BATCH, steps)?;
        assert_eq!(
            held.error_code(),
            Some(codes::NEEDS_CONFIRMATION),
            "{steps}"
        );
        let queued = registry.call(&mut interface(), CallRequest::json(RUN_BATCH, steps));
        assert!(matches!(queued, CallTicket::Queued(_)), "{steps}: a person");
    }
    let refused = r#"{"steps":[{"name":"gi.set","args":{"value":13}}]}"#;
    let refused = called_at_once(&registry, &mut program, RUN_BATCH, refused)?;
    assert_eq!(refused.error_code(), Some(codes::PERMISSION_DENIED));
    Ok(())
}

#[test]
fn command_call_runs_the_named_command() -> Outcome {
    let registry = registry()?;
    let mut source = interface();
    let envelope = called_at_once(
        &registry,
        &mut source,
        CALL_BY_NAME,
        r#"{"name":"command.list","args":{"domain":"job"}}"#,
    )?;
    assert_eq!(envelope.status, Status::Done);
    assert_eq!(envelope.command, registry.find(COMMAND_LIST));
    let mut reader = reader();
    let refused = called_at_once(
        &registry,
        &mut reader,
        CALL_BY_NAME,
        r#"{"name":"demo.set","args":{"value":1}}"#,
    )?;
    assert_eq!(refused.error_code(), Some(codes::PERMISSION_DENIED));
    Ok(())
}

// --- Storage ---------------------------------------------------------------------------

fn registry_on(storage: &Arc<MemoryStorage>) -> Outcome<Registry> {
    registry_on_storage(
        Box::new(Arc::clone(storage)),
        &settings(),
        &[&DEMO_SET_OF, &PROBE_SET],
    )
}

#[test]
fn storage_never_blocks_a_frame_thread() -> Outcome {
    let storage = Arc::new(MemoryStorage::new());
    let registry = registry_on(&storage)?;
    let runner = held_jobs(&registry);
    let mut track = Track::open(&registry, TrackId::MAIN)?;
    storage.answer_later(true);
    let mut source = interface();
    let ticket = registry.call(
        &mut source,
        CallRequest::json("backup.list", r#"{"path":"project:a.toml"}"#),
    );
    // The read reaches a file on the thread that runs it: it goes on as a job.
    let pending = match ticket {
        CallTicket::Ready(envelope) => vec![envelope],
        CallTicket::Queued(_) => {
            track.step(&registry);
            drain(&registry)
        }
    };
    assert_eq!(pending.len(), 1);
    assert_eq!(pending[0].status, Status::Pending, "{:?}", pending[0]);
    runner.run_once(&registry);
    assert_eq!(storage.held(), 1);
    // The slow read holds no step: the boundaries go on.
    for _ in 0..3 {
        track.step(&registry);
    }
    assert_eq!(runner.run_once(&registry), 0);
    assert!(drain(&registry).is_empty());
    storage.answer_later(false);
    assert_eq!(storage.release(), 1);
    assert_eq!(registry.service_storage(), 1);
    while runner.run_once(&registry) > 0 {}
    let done = drain(&registry);
    assert_eq!(done.len(), 1);
    assert_eq!(done[0].status, Status::Done, "{:?}", done[0]);
    Ok(())
}

/// A storage that keeps the attempts each lock it creates was given.
struct AttemptsSeen {
    attempts: Arc<Mutex<Vec<u32>>>,
}

impl spied_storage::StorageSpy for AttemptsSeen {
    fn lock(
        &self,
        asked: spied_storage::LockAsked<'_>,
    ) -> Result<(), crate::persist::StorageError> {
        if let spied_storage::LockAsked::Create { attempts, .. } = asked
            && let Ok(mut seen) = self.attempts.lock()
        {
            seen.push(attempts);
        }
        Ok(())
    }
}

#[test]
fn capacities_of_zero_never_raised_to_one_place() -> Outcome {
    use crate::settings::bounds as b;
    // Past the bounds, a table of no place is refused where it is converted, at the freeze,
    // with its key and its range, never made of one place.
    for (zero, said) in [
        (
            CommandSettingsValues {
                outbound_capacity: 0,
                ..settings()
            },
            format!(
                "`command.outbound_capacity` is 0, out of its range: {} to {}",
                b::OUTBOUND_CAPACITY_LEAST,
                b::OUTBOUND_CAPACITY_MOST
            ),
        ),
        (
            CommandSettingsValues {
                job_max_running: 0,
                ..settings()
            },
            format!(
                "`job.max_running` is 0, out of its range: {} to {}",
                b::JOB_MAX_RUNNING_LEAST,
                b::JOB_MAX_RUNNING_MOST
            ),
        ),
    ] {
        let refused = registry_past_bounds(&zero, host(true), |_| Ok(())).err();
        assert!(
            refused.is_some_and(|error| error.to_string().contains(&said)),
            "{said}"
        );
    }
    // A ring of events of no place: the subscription is refused where it converts it.
    let registry = registry_past_bounds(
        &CommandSettingsValues {
            event_ring_capacity: 0,
            ..settings()
        },
        host(true),
        |_| Ok(()),
    )?;
    let topic = registry.topic("job.paused").ok_or("job.paused")?;
    assert!(
        registry
            .subscribe(crate::ids::SourceId::live(1), &[topic])
            .is_none()
    );
    // The command says the true reason: the ring, with its key and its range.
    let refused = called_at_once(
        &registry,
        &mut interface(),
        EVENT_SUBSCRIBE,
        r#"{"topics":["job.paused"]}"#,
    )?;
    assert_eq!(
        refused.error_code(),
        Some(codes::UNAVAILABLE),
        "{refused:?}"
    );
    let said = format!(
        "`event.ring_capacity` is 0, out of its range: {} to {}",
        b::EVENT_RING_CAPACITY_LEAST,
        b::EVENT_RING_CAPACITY_MOST
    );
    assert!(refused.to_json(&registry).contains(&said), "{said}");
    Ok(())
}

#[test]
fn inbound_queue_of_zero_refused_at_the_freeze_and_at_a_track() -> Outcome {
    use crate::settings::bounds as b;
    let said = format!(
        "`command.inbound_capacity` is 0, out of its range: {} to {}",
        b::INBOUND_CAPACITY_LEAST,
        b::INBOUND_CAPACITY_MOST
    );
    // At the freeze past the bounds: refused with its key and its range.
    let refused = registry_past_bounds(
        &CommandSettingsValues {
            inbound_capacity: 0,
            ..settings()
        },
        host(true),
        |_| Ok(()),
    )
    .err();
    assert!(
        refused.is_some_and(|error| error.to_string().contains(&said)),
        "{said}"
    );
    // At the opening of a track, from a live value of 0: refused the same, nothing opened.
    let registry = registry()?;
    registry
        .live
        .inbound_capacity
        .store(0, core::sync::atomic::Ordering::Relaxed);
    let limits = PlayLimits::with_rules(STEPS_NONZERO);
    let refused = registry.open_track(TrackId::MAIN, &limits).err();
    assert_eq!(
        refused.as_ref().map(|error| error.code()),
        Some(codes::INVALID_ARGUMENTS)
    );
    assert!(
        refused.is_some_and(|error| error.to_string().contains(&said)),
        "{said}"
    );
    assert!(registry.track(TrackId::MAIN).is_none(), "nothing opened");
    // A track opened, closed, then opened again: the live value is judged at each opening,
    // the queue its place keeps changes nothing to it.
    let registry = super::registry()?;
    registry.open_track(TrackId::MAIN, &limits)?;
    registry.close_track(TrackId::MAIN);
    registry
        .live
        .inbound_capacity
        .store(0, core::sync::atomic::Ordering::Relaxed);
    let refused = registry.open_track(TrackId::MAIN, &limits).err();
    assert!(
        refused.is_some_and(|error| error.to_string().contains(&said)),
        "{said}"
    );
    assert!(
        registry.track(TrackId::MAIN).is_none(),
        "nothing opened again"
    );
    Ok(())
}

#[test]
fn values_out_of_their_range_refused_at_the_freeze() -> Outcome {
    // A value under its lower bound is refused with its range, never raised to it.
    for (low, said) in [
        (
            CommandSettingsValues {
                confirmation_max_pending: 0,
                ..settings()
            },
            format!(
                "`confirmation.max_pending` is 0, out of its range: {} to {}",
                crate::settings::bounds::CONFIRMATION_MAX_PENDING_LEAST,
                crate::settings::bounds::CONFIRMATION_MAX_PENDING_MOST
            ),
        ),
        (
            CommandSettingsValues {
                persist_backups_kept: 0,
                ..settings()
            },
            format!(
                "`persist.backups_kept` is 0, out of its range: {} to {}",
                crate::settings::bounds::PERSIST_BACKUPS_KEPT_LEAST,
                crate::settings::bounds::PERSIST_BACKUPS_KEPT_MOST
            ),
        ),
        (
            CommandSettingsValues {
                job_checkpoint_kept: 0,
                ..settings()
            },
            format!(
                "`job.checkpoint_kept` is 0, out of its range: {} to {}",
                crate::settings::bounds::JOB_CHECKPOINT_KEPT_LEAST,
                crate::settings::bounds::JOB_CHECKPOINT_KEPT_MOST
            ),
        ),
    ] {
        let refused = registry_with(&low, host(true), |_| Ok(())).err();
        assert_eq!(
            refused.as_ref().map(|error| error.code()),
            Some(codes::DECLARATION_INVALID)
        );
        assert!(
            refused.is_some_and(|error| error.to_string().contains(&said)),
            "{said}"
        );
    }
    // A host of no step is refused, never stepped once a second.
    let mut still = host(true);
    still.steps_per_second = 0;
    let refused = registry_with(&settings(), still, |_| Ok(())).err();
    assert_eq!(
        refused.map(|error| error.code()),
        Some(codes::DECLARATION_INVALID)
    );
    Ok(())
}

#[test]
fn lock_attempts_reach_the_lock() -> Outcome {
    for wanted in [9, crate::settings::defaults::PERSIST_LOCK_ATTEMPTS] {
        let attempts = Arc::new(Mutex::new(Vec::new()));
        let mut values = settings();
        values.persist_lock_attempts = wanted;
        let mut builder = RegistryBuilder::new(DIRECTORY, &values, host(true));
        builder.with_storage(Box::new(spied_storage::Spied {
            inner: Arc::new(MemoryStorage::new()),
            spy: AttemptsSeen {
                attempts: Arc::clone(&attempts),
            },
        }));
        builder.add_set(&crate::commands::CORE_SET)?;
        let _registry = builder.freeze()?;
        // The one lock the registry creates, that of its folder of checkpoints at its
        // freeze, takes the attempts set.
        let seen = attempts
            .lock()
            .map(|seen| seen.clone())
            .map_err(|_| "a lock")?;
        assert_eq!(seen, [wanted]);
    }
    Ok(())
}

#[test]
fn script_validate_reads_its_path_in_a_job() -> Outcome {
    let storage = Arc::new(MemoryStorage::new());
    let registry = registry_on(&storage)?;
    let runner = held_jobs(&registry);
    let path = StoragePath::parse("project:check.t3dds").ok_or("a path")?;
    storage
        .write(
            &path,
            script_text(&[r#"{"call":"demo.set","args":{"value":"x"}}"#]).as_bytes(),
        )
        .map_err(|error| error.cause)?;
    let mut source = interface();
    // Neither a script nor a path: refused at once.
    let refused = called_at_once(&registry, &mut source, "script.validate", "{}")?;
    assert_eq!(refused.error_code(), Some(codes::INVALID_ARGUMENTS));
    // A path: the file is read in a job, never on the caller's thread.
    let asked = called_at_once(
        &registry,
        &mut source,
        "script.validate",
        r#"{"path":"project:check.t3dds"}"#,
    )?;
    assert_eq!(asked.status, Status::Pending, "{asked:?}");
    while runner.run_once(&registry) > 0 {}
    let answers = drain(&registry);
    let ended = answers
        .iter()
        .find(|answer| answer.status != Status::Pending)
        .ok_or("the end of the job")?;
    assert_eq!(ended.status, Status::Done, "{ended:?}");
    let errors = ended
        .result_as::<crate::commands::ScriptErrors>()
        .map(|result| result.errors.clone())
        .ok_or("the errors")?;
    assert_eq!(errors.len(), 1, "{errors:?}");
    assert!(errors[0].starts_with("2: "), "{errors:?}");
    Ok(())
}

#[test]
fn script_validate_reads_a_path_only_as_script_run_does() -> Outcome {
    use crate::decl::Effect;
    use crate::endpoint::Grants;
    let storage = Arc::new(MemoryStorage::new());
    let registry = registry_on(&storage)?;
    let path = StoragePath::parse("project:check.t3dds").ok_or("a path")?;
    let script = script_text(&[]);
    storage
        .write(&path, script.as_bytes())
        .map_err(|error| error.cause)?;
    let mut observer = crate::endpoint::CallSource::new(
        2,
        crate::ids::CallOrigin::Link,
        Grants::NONE.grant(Effect::Observe),
        (crate::ids::AuthorKind::Agent, 1),
        false,
    );
    // A file of the project: refused to an observer, as `script.run` refuses it.
    for name in ["script.validate", "script.run"] {
        let refused = called_at_once(
            &registry,
            &mut observer,
            name,
            r#"{"path":"project:check.t3dds"}"#,
        )?;
        assert_eq!(
            refused.error_code(),
            Some(codes::PERMISSION_DENIED),
            "{name}: {refused:?}"
        );
    }
    // The same script given whole: checked for an observer, as before.
    let args = r#"{"script":"{\"format\":\"t3dd.script.v1\",\"seed\":\"00000000000000a1\"}\n"}"#;
    let checked = called_at_once(&registry, &mut observer, "script.validate", args)?;
    assert_eq!(checked.status, Status::Done, "{checked:?}");
    Ok(())
}

#[test]
fn export_script_writes_its_path_through_a_job() -> Outcome {
    let storage = Arc::new(MemoryStorage::new());
    let registry = registry_on(&storage)?;
    let runner = held_jobs(&registry);
    let mut track = Track::open(&registry, TrackId::MAIN)?;
    let mut source = interface();
    call_on_track(
        &registry,
        &mut track,
        &mut source,
        CallRequest::json("demo.set", r#"{"value":3}"#),
    )?;
    let exported = called_at_once(
        &registry,
        &mut source,
        "session.export_script",
        r#"{"path":"project:calls.t3dds"}"#,
    )?;
    // The call answers `pending` with its job; the job answers under its own invocation.
    assert_eq!(exported.status, Status::Pending, "{exported:?}");
    let job = exported
        .result_as::<crate::scripts::ExportResult>()
        .map(|result| result.job.clone())
        .ok_or("a job")?;
    while runner.run_once(&registry) > 0 {}
    let path = StoragePath::parse("project:calls.t3dds").ok_or("a path")?;
    let text = String::from_utf8(storage.read(&path).map_err(|error| error.cause)?)?;
    assert!(text.contains("demo.set"), "{text}");
    let answers = drain(&registry);
    // One answer per invocation: none more for the call, one for its job.
    assert!(
        answers
            .iter()
            .all(|answer| answer.invocation != exported.invocation)
    );
    let ended: Vec<_> = answers
        .iter()
        .filter(|answer| answer.job.map(|id| id.to_string()) == Some(job.clone()))
        .collect();
    assert_eq!(ended.len(), 1, "{answers:?}");
    assert_eq!(ended[0].status, Status::Done);
    assert_eq!(ended[0].invocation.source, exported.invocation.source);
    assert_ne!(ended[0].invocation, exported.invocation);
    Ok(())
}

// --- The end of a job, applied at a boundary ----------------------------------------------

fn probe_run(
    _raw: &dyn Reflect,
    out: &mut dyn Reflect,
    _ctx: &mut JobCtx<'_>,
) -> Result<JobStep, CommandError> {
    value_as_mut::<ValueResult>(out)
        .ok_or_else(crate::gate::internal)?
        .value = 9;
    Ok(JobStep::Done)
}

/// Applies the value the job made in two slices, one per boundary.
fn probe_apply(
    _raw: &dyn Reflect,
    out: &mut dyn Reflect,
    ctx: &mut EditCtx<'_>,
) -> Result<JobStep, CommandError> {
    let made = value_as_mut::<ValueResult>(out).ok_or_else(crate::gate::internal)?;
    let world = world_of(ctx.world())?;
    if world.value != made.value / 2 {
        world.value = made.value / 2;
        return Ok(JobStep::Continue);
    }
    world.value = made.value;
    Ok(JobStep::Done)
}

fn probe_unavailable(_ctx: &ObserveCtx<'_>) -> Result<(), CommandError> {
    Err(CommandError::new(
        codes::UNAVAILABLE,
        t3dd_base::message!("nothing is selected"; hint_command = "demo.set"),
    ))
}

/// A move that names a file.
#[crate::command_args]
#[reflect(name = "gi.path_move", default)]
#[derive(Clone, Debug, Default, PartialEq)]
pub struct PathMove {
    /// A file.
    #[reflect(path)]
    pub sound: String,
}

fn probe_move(_raw: &dyn Reflect, _out: &mut dyn Reflect, _ctx: &mut PlayCtx<'_>) -> HandlerResult {
    Ok(Applied::Done)
}

static PROBE_RUN: CommandDecl = CommandDecl::new(
    "gi.run",
    "Make a value in a job, applied to the world at a boundary.",
    desc!(crate::commands::NoArgs),
    desc!(ValueResult),
    Entry::Background {
        effect: crate::decl::Effect::Edit,
        run: probe_run,
    },
)
.examples(ONE)
.plan(plan)
.job(JobPriority::Background, Resumable::None)
.applied_at_boundary(probe_apply);
static PROBE_GET: CommandDecl = CommandDecl::new(
    "gi.get",
    "Read what is selected.",
    desc!(crate::commands::NoArgs),
    desc!(ValueResult),
    Entry::Observe(demo_get),
)
.phase(Phase::Immediate)
.examples(ONE)
.available(probe_unavailable);
static PROBE_EXPORT: CommandDecl = CommandDecl::new(
    "gi.export",
    "Make a value in a job, applied in the service lot.",
    desc!(crate::commands::NoArgs),
    desc!(ValueResult),
    Entry::Background {
        effect: crate::decl::Effect::Edit,
        run: probe_run,
    },
)
.examples(ONE)
.plan(plan)
.global()
.job(JobPriority::Background, Resumable::None)
.applied_at_boundary(probe_apply);
static PROBE_SET: CommandSet = CommandSet {
    module: Some(ModuleName("gi")),
    commands: &[&PROBE_RUN, &PROBE_GET, &PROBE_EXPORT],
    topics: &[],
};
static PROBE_MOVE: CommandDecl = CommandDecl::new(
    "gi.move",
    "Play a sound named by a file.",
    desc!(PathMove),
    desc!(crate::commands::NoResult),
    Entry::Play(probe_move),
)
.examples(&[Example {
    args: "{\"sound\":\"a.wav\"}",
    result: None,
}])
.plan(plan)
.alloc_free()
.play_input(0);
static PATH_PLAY_SET: CommandSet = CommandSet {
    module: Some(ModuleName("gi")),
    commands: &[&PROBE_MOVE],
    topics: &[],
};

#[test]
fn job_end_applied_at_its_boundary() -> Outcome {
    let registry = registry_with(&settings(), host(true), |builder| {
        builder.add_set(&PROBE_SET).map(|_| ())
    })?;
    let runner = held_jobs(&registry);
    let mut track = Track::open(&registry, TrackId::MAIN)?;
    let mut source = interface();
    let pending = called_at_once(&registry, &mut source, "gi.run", "{}")?;
    let job = pending.job.ok_or("a job")?;
    runner.run_once(&registry);
    // The task is over; the job is not: its end waits for the boundary, too late to cancel.
    assert_eq!(
        registry.job_info(job).map(|info| info.state),
        Some(JobState::Finishing)
    );
    let cancel = called_at_once(
        &registry,
        &mut source,
        JOB_CANCEL,
        &format!("{{\"id\":\"{job}\"}}"),
    )?;
    let report = cancel
        .result_as::<crate::commands::JobReport>()
        .ok_or("a report")?;
    assert!(!report.stopped);
    assert_eq!(report.state, "finishing");
    track.step(&registry);
    assert_eq!(track.world.value, 4);
    assert!(drain(&registry).is_empty());
    track.step(&registry);
    assert_eq!(track.world.value, 9);
    let done = drain(&registry);
    assert_eq!(done.len(), 1);
    assert_eq!(done[0].status, Status::Done, "{:?}", done[0]);
    assert_eq!(done[0].applied_at_tick, Some(TickIndex(1)));
    assert_eq!(
        registry.job_info(job).map(|info| info.state),
        Some(JobState::Finished)
    );
    Ok(())
}

// --- The sliced undo -----------------------------------------------------------------------

/// A step undone in two slices, one per boundary.
struct SlowSet {
    before: i64,
    after: i64,
}

impl UndoEntry for SlowSet {
    fn label(&self) -> &'static str {
        "demo.set_value"
    }
    fn bytes(&self) -> usize {
        16
    }
    fn keys(&self) -> &[ChangeKey] {
        &[]
    }
    fn takes_several_boundaries(&self) -> bool {
        true
    }
    fn revert(
        &self,
        target: &mut dyn DocumentAccess,
        ctx: &mut UndoCtx<'_>,
    ) -> Result<UndoProgress, CommandError> {
        let document = test_document(target)?;
        if ctx.slice == 0 {
            document.value = (self.before + self.after) / 2;
            return Ok(UndoProgress::Continue);
        }
        document.value = self.before;
        Ok(UndoProgress::Done)
    }
    fn reapply(
        &self,
        target: &mut dyn DocumentAccess,
        _ctx: &mut UndoCtx<'_>,
    ) -> Result<UndoProgress, CommandError> {
        let document = test_document(target)?;
        document.value = self.after;
        Ok(UndoProgress::Done)
    }
    fn absorb(&mut self, _next: &dyn UndoEntry) -> bool {
        false
    }
    fn as_any(&self) -> &dyn Any {
        self
    }
}

/// The main track, its document at 10 by a `SlowSet` recorded from 0, then a `history.undo` of
/// it queued by a person and begun by a boundary, halfway: the track, the person and the undo.
fn slow_undo_begun(registry: &Registry) -> Outcome<(Track, CallSource, InvocationId)> {
    let mut track = Track::open(registry, TrackId::MAIN)?;
    open_doc(&mut track, 10)?;
    track.history.record(
        &super::history::scope(1, StepGroup::Call),
        doc(),
        Box::new(SlowSet {
            before: 0,
            after: 10,
        }),
    )?;
    let mut source = interface();
    let CallTicket::Queued(invocation) = registry.call(
        &mut source,
        CallRequest::json("history.undo", r#"{"document":"0v1"}"#),
    ) else {
        return Err("queued".into());
    };
    track.step(registry);
    assert_eq!(doc_value(&mut track), Some(5));
    assert!(drain(registry).is_empty());
    Ok((track, source, invocation))
}

#[test]
fn undo_goes_on_over_two_boundaries_as_one_step() -> Outcome {
    let registry = registry()?;
    let (mut track, mut source, invocation) = slow_undo_begun(&registry)?;
    // A new step is refused until the undo ends (`INVALID_STATE`): the engine says it.
    assert!(track.history.is_sliced(doc()));
    let refused = track.history.record(
        &super::history::scope(2, StepGroup::Call),
        doc(),
        Box::new(SlowSet {
            before: 5,
            after: 6,
        }),
    );
    assert_eq!(
        refused.err().map(|error| error.code()),
        Some(codes::INVALID_STATE)
    );
    // A redo of the same document at the same boundary never takes the undo's cut: the
    // undo goes on first and ends, then the redo puts the step back, whole.
    let CallTicket::Queued(redo) = registry.call(
        &mut source,
        CallRequest::json("history.redo", r#"{"document":"0v1"}"#),
    ) else {
        return Err("queued".into());
    };
    track.step(&registry);
    let answers = drain(&registry);
    let status_of = |wanted| {
        answers
            .iter()
            .find(|answer| answer.invocation == wanted)
            .map(|answer| answer.status)
    };
    assert_eq!(
        (status_of(invocation), status_of(redo)),
        (Some(Status::Done), Some(Status::Done)),
        "{answers:?}"
    );
    assert_eq!(doc_value(&mut track), Some(10));
    assert!(!track.history.is_sliced(doc()));
    Ok(())
}

#[test]
fn sliced_undo_finishes_alone() -> Outcome {
    let registry = registry()?;
    let (mut track, _source, invocation) = slow_undo_begun(&registry)?;
    // A clear during the cut is refused: it would drop the step the undo goes on with.
    assert_eq!(
        track.history.clear(doc()).err().map(|error| error.code()),
        Some(codes::INVALID_STATE)
    );
    track.step(&registry);
    assert_eq!(doc_value(&mut track), Some(0));
    let done = drain(&registry);
    assert_eq!(done.len(), 1);
    assert_eq!(done[0].invocation, invocation);
    assert_eq!(done[0].status, Status::Done, "{:?}", done[0]);
    assert_eq!(
        track.history.steps(doc()).map(|(_, applied)| applied),
        Some(0)
    );
    Ok(())
}

/// An edit of a document from `before` to `after`, undone and redone in three slices.
struct SlowBoth {
    before: i64,
    after: i64,
    /// What it says of its length (`UndoEntry::takes_several_boundaries`), true or not.
    long: bool,
}

impl SlowBoth {
    /// An entry from `before` to `after`, said `long` or not.
    fn boxed(before: i64, after: i64, long: bool) -> Box<Self> {
        Box::new(Self {
            before,
            after,
            long,
        })
    }

    fn run(
        &self,
        target: &mut dyn DocumentAccess,
        slice: u32,
        to: i64,
    ) -> Result<UndoProgress, CommandError> {
        let document = test_document(target)?;
        document.revision += 1;
        if slice < 2 {
            document.value = self.before.midpoint(self.after);
            return Ok(UndoProgress::Continue);
        }
        document.value = to;
        Ok(UndoProgress::Done)
    }
}

impl UndoEntry for SlowBoth {
    fn label(&self) -> &'static str {
        "demo.set_value"
    }
    fn bytes(&self) -> usize {
        16
    }
    fn keys(&self) -> &[ChangeKey] {
        &[]
    }
    fn takes_several_boundaries(&self) -> bool {
        self.long
    }
    fn revert(
        &self,
        target: &mut dyn DocumentAccess,
        ctx: &mut UndoCtx<'_>,
    ) -> Result<UndoProgress, CommandError> {
        self.run(target, ctx.slice, self.before)
    }
    fn reapply(
        &self,
        target: &mut dyn DocumentAccess,
        ctx: &mut UndoCtx<'_>,
    ) -> Result<UndoProgress, CommandError> {
        self.run(target, ctx.slice, self.after)
    }
    fn absorb(&mut self, _next: &dyn UndoEntry) -> bool {
        false
    }
    fn as_any(&self) -> &dyn Any {
        self
    }
}

/// The main track with three documents, each at 10 by one step: the group 7 on the first
/// (undone at once) and the second (undone in three slices); the third, a step of its own,
/// undone in three slices too.
fn three_documents(registry: &Registry) -> Outcome<(Track, [DocumentId; 3])> {
    let mut track = Track::open(registry, TrackId::MAIN)?;
    open_doc(&mut track, 10)?;
    let ids = [0, 1, 2].map(|rank| DocumentId::from_raw(handle_at(rank)));
    for id in &ids[1..] {
        track
            .world
            .resource::<OpenDocuments>()
            .ok_or("documents")?
            .open(
                *id,
                Box::new(TestDocument {
                    value: 10,
                    revision: 0,
                }),
            );
    }
    let (before, after, long) = (0, 10, true);
    let group = super::history::scope(1, StepGroup::Batch(crate::ids::BatchId(7)));
    let alone = super::history::scope(2, StepGroup::Call);
    track
        .history
        .record(&group, ids[0], Box::new(SetValue { before, after }))?;
    track
        .history
        .record(&group, ids[1], SlowBoth::boxed(before, after, long))?;
    track
        .history
        .record(&alone, ids[2], SlowBoth::boxed(before, after, long))?;
    Ok((track, ids))
}

/// The call queued of `name` with `args`.
fn queued(
    registry: &Registry,
    source: &mut CallSource,
    name: &str,
    args: &str,
) -> Outcome<InvocationId> {
    match registry.call(source, CallRequest::json(name, args)) {
        CallTicket::Queued(invocation) => Ok(invocation),
        CallTicket::Ready(envelope) => Err(format!("{name} answered: {envelope:?}").into()),
    }
}

/// The calls answered, in their order.
fn answered(registry: &Registry) -> Vec<(InvocationId, Status)> {
    drain(registry)
        .iter()
        .map(|answer| (answer.invocation, answer.status))
        .collect()
}

/// The values of `ids`.
fn values(track: &mut Track, ids: [DocumentId; 3]) -> [Option<i64>; 3] {
    ids.map(|id| value_of(track, id))
}

/// The revisions of `ids`: one more at each slice of a `SlowBoth` and each run of a `SetValue`.
fn revisions(track: &mut Track, ids: [DocumentId; 3]) -> Outcome<[crate::ids::Revision; 3]> {
    let documents = track.world.resource::<OpenDocuments>().ok_or("documents")?;
    let mut read = [crate::ids::Revision::default(); 3];
    for (revision, id) in read.iter_mut().zip(ids) {
        *revision = documents.get_mut(id).ok_or("a document")?.revision();
    }
    Ok(read)
}

/// An undo or a redo that takes several boundaries is refused as a step of a batch before any
/// effect: no slice is run in any document, the steps before it in a cascade or a group neither.
/// The answer says to launch it alone. Fault caught: the long undo begun, or run to its end, in
/// the boundary of the batch.
#[test]
fn a_batch_refuses_a_long_undo_before_any_effect() -> Outcome {
    let registry = registry()?;
    for (name, asked) in [
        ("history.undo", r#""document":"DOC2""#),
        (
            "history.undo",
            r#""document":"DOC2","step":1,"cascade":true"#,
        ),
        ("history.undo", r#""document":"DOC0","group":7"#),
        ("history.redo", r#""document":"DOC2""#),
    ] {
        let (mut track, ids) = three_documents(&registry)?;
        let mut source = interface();
        if asked.contains("cascade") {
            let call = super::history::scope(3, StepGroup::Call);
            let (before, after) = (10, 10);
            track
                .history
                .record(&call, ids[2], Box::new(SetValue { before, after }))?;
        }
        if name == "history.redo" {
            let call = crate::history::UndoCall::at(TickIndex(0));
            let documents = track.world.resource::<OpenDocuments>().ok_or("documents")?;
            while track
                .history
                .undo(ids[2], crate::history::UndoRequest::Last, documents, call)?
                .unfinished
            {}
        }
        let before = values(&mut track, ids);
        let revisions_before = revisions(&mut track, ids)?;
        let applied = |track: &Track| ids.map(|id| track.history.steps(id).map(|(_, count)| count));
        let applied_before = applied(&track);
        let mut asked = asked.to_owned();
        for (rank, id) in ids.iter().enumerate() {
            asked = asked.replace(&format!("DOC{rank}"), &id.to_string());
        }
        let steps = format!(r#"{{"steps":[{{"name":"{name}","args":{{{asked}}}}}]}}"#);
        let request = CallRequest::json(RUN_BATCH, &steps);
        let answer = call_on_track(&registry, &mut track, &mut source, request)?;
        let result = answer
            .result_as::<crate::batch::BatchResult>()
            .ok_or("a result")?;
        assert_eq!(result.steps[0].status, "failed", "{name} {asked}");
        let said = &result.steps[0].message;
        assert!(
            said.contains("call history.undo or history.redo alone, out of the batch"),
            "{said}"
        );
        assert_eq!(
            revisions(&mut track, ids)?,
            revisions_before,
            "{name} {asked}: no slice"
        );
        assert_eq!(values(&mut track, ids), before, "{name} {asked}");
        assert_eq!(applied(&track), applied_before, "{name} {asked}");
        for id in ids {
            assert!(!track.history.is_sliced(id), "{name} {asked}: free");
        }
        let edit = format!(r#"{{"document":"{}","value":3}}"#, ids[2]);
        let request = CallRequest::json("demo.set_value", &edit);
        let answer = call_on_track(&registry, &mut track, &mut source, request)?;
        assert_eq!(answer.status, Status::Done, "{answer:?}");
        let commands = core::mem::replace(
            &mut track,
            Track::open(&crate::tests::registry()?, TrackId::MAIN)?,
        )
        .commands;
        registry.close_track_for_good(commands, None);
    }
    Ok(())
}

/// A short undo and its redo stay steps of a batch that is not all or nothing.
#[test]
fn a_batch_plays_a_short_undo() -> Outcome {
    let registry = registry()?;
    let (mut track, ids) = three_documents(&registry)?;
    let step = |name: &str| format!(r#"{{"name":"{name}","args":{{"document":"{}"}}}}"#, ids[0]);
    for (names, value) in [
        (vec!["history.undo"], 0),
        (vec!["history.redo", "history.undo", "history.redo"], 10),
    ] {
        let steps: Vec<String> = names.iter().map(|name| step(name)).collect();
        let steps = format!(r#"{{"steps":[{}]}}"#, steps.join(","));
        let request = CallRequest::json(RUN_BATCH, &steps);
        let answer = call_on_track(&registry, &mut track, &mut interface(), request)?;
        let result = answer
            .result_as::<crate::batch::BatchResult>()
            .ok_or("a result")?;
        assert_eq!(result.status, "done", "{result:?}");
        assert_eq!(value_of(&mut track, ids[0]), Some(value));
    }
    Ok(())
}

/// An undo entry said to end at one boundary that answers `Continue` all the same, undone then
/// redone as a step of a batch: it goes to its end in the boundary of the batch, every slice run,
/// the document left whole and free. Fault caught: one slice run, the document left halfway.
#[test]
fn a_batch_runs_an_undo_said_short_to_its_end() -> Outcome {
    let registry = registry()?;
    let mut track = Track::open(&registry, TrackId::MAIN)?;
    open_doc(&mut track, 10)?;
    let (before, after, long) = (0, 10, false);
    let call = super::history::scope(1, StepGroup::Call);
    track
        .history
        .record(&call, doc(), SlowBoth::boxed(before, after, long))?;
    let revision = |track: &mut Track| -> Outcome<crate::ids::Revision> {
        let documents = track.world.resource::<OpenDocuments>().ok_or("documents")?;
        Ok(documents.get_mut(doc()).ok_or("a document")?.revision())
    };
    let first = revision(&mut track)?;
    for (rank, (name, value)) in [("history.undo", before), ("history.redo", after)]
        .into_iter()
        .enumerate()
    {
        let steps = format!(
            r#"{{"steps":[{{"name":"{name}","args":{{"document":"{}"}}}}]}}"#,
            doc()
        );
        let request = CallRequest::json(RUN_BATCH, &steps);
        let answer = call_on_track(&registry, &mut track, &mut interface(), request)?;
        let result = answer
            .result_as::<crate::batch::BatchResult>()
            .ok_or("a result")?;
        assert_eq!(result.status, "done", "{name}: {result:?}");
        assert_eq!(
            value_of(&mut track, doc()),
            Some(value),
            "{name}: to its end"
        );
        // Three slices, each a revision more.
        let slices = 3 * (u64::try_from(rank)? + 1);
        assert_eq!(
            revision(&mut track)?,
            crate::ids::Revision(first.0 + slices),
            "{name}: every slice"
        );
        assert!(!track.history.is_sliced(doc()), "{name}: free");
    }
    Ok(())
}

/// An undo entry said to end at one boundary that answers `Continue` for ever: each slice moves its
/// document halfway, a revision more.
struct NeverEnds;

impl NeverEnds {
    /// The value its document holds once a slice ran.
    const HALFWAY: i64 = 5;

    fn run(target: &mut dyn DocumentAccess) -> Result<UndoProgress, CommandError> {
        let document = test_document(target)?;
        document.revision += 1;
        document.value = Self::HALFWAY;
        Ok(UndoProgress::Continue)
    }
}

impl UndoEntry for NeverEnds {
    fn label(&self) -> &'static str {
        "demo.set_value"
    }
    fn bytes(&self) -> usize {
        16
    }
    fn keys(&self) -> &[ChangeKey] {
        &[]
    }
    fn takes_several_boundaries(&self) -> bool {
        false
    }
    fn revert(
        &self,
        target: &mut dyn DocumentAccess,
        _ctx: &mut UndoCtx<'_>,
    ) -> Result<UndoProgress, CommandError> {
        Self::run(target)
    }
    fn reapply(
        &self,
        target: &mut dyn DocumentAccess,
        _ctx: &mut UndoCtx<'_>,
    ) -> Result<UndoProgress, CommandError> {
        Self::run(target)
    }
    fn absorb(&mut self, _next: &dyn UndoEntry) -> bool {
        false
    }
    fn as_any(&self) -> &dyn Any {
        self
    }
}

/// An undo entry said to end at one boundary that never ends, undone as a step of a batch that is
/// not all or nothing: its step fails (`history.step_failed`) after `history.max_slices` slices,
/// all in the boundary of the batch, in the text of a step of such a batch. Its document stays
/// halfway, its step kept, the document free. Faults caught: a loop with no end; one slice per
/// boundary; the step failed in another code or text; the step lost or its document held.
#[test]
fn a_batch_fails_an_undo_said_short_that_never_ends() -> Outcome {
    let most = crate::settings::bounds::HISTORY_MAX_SLICES_LEAST;
    let values = crate::settings::CommandSettingsValues {
        history_max_slices: most,
        ..settings()
    };
    let registry = registry_with(&values, host(true), |_| Ok(()))?;
    let mut track = Track::open(&registry, TrackId::MAIN)?;
    open_doc(&mut track, 10)?;
    let revision = |track: &mut Track| -> Outcome<crate::ids::Revision> {
        let documents = track.world.resource::<OpenDocuments>().ok_or("documents")?;
        Ok(documents.get_mut(doc()).ok_or("a document")?.revision())
    };
    let first = revision(&mut track)?;
    let call = super::history::scope(1, StepGroup::Call);
    track.history.record(&call, doc(), Box::new(NeverEnds))?;
    let steps = format!(
        r#"{{"steps":[{{"name":"history.undo","args":{{"document":"{}"}}}}]}}"#,
        doc()
    );
    let request = CallRequest::json(RUN_BATCH, &steps);
    let answer = call_on_track(&registry, &mut track, &mut interface(), request)?;
    let result = answer
        .result_as::<crate::batch::BatchResult>()
        .ok_or("a result")?;
    assert_eq!(result.status, "partial", "{result:?}");
    assert_eq!(result.steps[0].error, codes::STEP_FAILED.as_str());
    let said = crate::envelope::message_text(&crate::history::never_ends(
        most,
        crate::history::StepPlace::Batch,
    ));
    assert_eq!(result.steps[0].message, said);
    // Each slice, a revision more.
    assert_eq!(
        revision(&mut track)?,
        crate::ids::Revision(first.0 + u64::from(most)),
        "every slice, in the boundary of the batch"
    );
    assert_eq!(value_of(&mut track, doc()), Some(NeverEnds::HALFWAY));
    assert_eq!(
        track.history.steps(doc()).map(|(_, applied)| applied),
        Some(1)
    );
    assert_eq!(track.history.halves(doc()), 1, "halfway");
    assert!(!track.history.is_sliced(doc()), "free");
    Ok(())
}

/// An undo is no step of a batch all or nothing: the failure of the batch would not redo it. Run
/// dry, the batch says it too.
#[test]
fn an_atomic_batch_refuses_an_undo() -> Outcome {
    let registry = registry()?;
    for name in [
        "history.undo",
        "history.redo",
        "history.clear",
        "history.restore",
    ] {
        let steps = format!(
            r#"{{"atomic":true,"steps":[{{"name":"{name}","args":{{"document":"0v1"}}}}]}}"#
        );
        for dry_run in [false, true] {
            let request = CallRequest {
                dry_run,
                ..CallRequest::json(RUN_BATCH, &steps)
            };
            let CallTicket::Ready(refused) = registry.call(&mut interface(), request) else {
                return Err("refused at once".into());
            };
            let said = refused.error_text().ok_or("a reason")?;
            assert!(said.contains("cannot be a step of a batch"), "{said}");
        }
    }
    Ok(())
}

/// The calls that name a document whose undo goes on wait for its end and are applied in their
/// order: an edit, a batch, a read. A call on another document does not wait.
#[test]
fn calls_on_a_document_being_undone_wait_in_their_order() -> Outcome {
    let registry = registry()?;
    let (mut track, ids) = three_documents(&registry)?;
    let mut source = interface();
    let held = ids[2];
    let edit = |id: DocumentId, value| format!(r#"{{"document":"{id}","value":{value}}}"#);
    let undo = queued(
        &registry,
        &mut source,
        "history.undo",
        &format!(r#"{{"document":"{held}"}}"#),
    )?;
    let first = queued(&registry, &mut source, "demo.set_value", &edit(held, 3))?;
    let steps = format!(
        r#"{{"steps":[{{"name":"demo.set_value","args":{}}}]}}"#,
        edit(held, 4)
    );
    let batch = queued(&registry, &mut source, RUN_BATCH, &steps)?;
    let list = queued(
        &registry,
        &mut source,
        "history.list",
        &format!(r#"{{"document":"{held}"}}"#),
    )?;
    let other = queued(&registry, &mut source, "demo.set_value", &edit(ids[0], 8))?;
    track.step(&registry);
    assert_eq!(answered(&registry), [(other, Status::Done)]);
    assert_eq!(values(&mut track, ids), [Some(8), Some(10), Some(5)]);
    track.step(&registry);
    assert_eq!(answered(&registry), []);
    // One more, come meanwhile: behind those that wait.
    let last = queued(&registry, &mut source, "demo.set_value", &edit(held, 6))?;
    track.step(&registry);
    let answers = answered(&registry);
    assert_eq!(
        answers,
        [undo, first, batch, list, last].map(|call| (call, Status::Done))
    );
    assert_eq!(value_of(&mut track, held), Some(6));
    let applied = track
        .history
        .steps(held)
        .map(|(steps, count)| (steps.len(), count));
    assert_eq!(applied, Some((2, 2)), "each edit has its step");
    Ok(())
}

/// The documents of a group being undone are held together: the one already undone, and one the
/// undo has still to reach; another undo of the group waits too.
#[test]
fn calls_on_any_document_of_a_group_being_undone_wait() -> Outcome {
    let registry = registry()?;
    let (mut track, ids) = three_documents(&registry)?;
    let fourth = DocumentId::from_raw(handle_at(3));
    let document = TestDocument {
        value: 10,
        revision: 0,
    };
    let documents = track.world.resource::<OpenDocuments>().ok_or("documents")?;
    documents.open(fourth, Box::new(document));
    let group = super::history::scope(1, StepGroup::Batch(crate::ids::BatchId(7)));
    let (before, after) = (0, 10);
    track
        .history
        .record(&group, fourth, Box::new(SetValue { before, after }))?;
    let mut source = interface();
    let undo = format!(r#"{{"document":"{}","group":7}}"#, ids[0]);
    let undone = queued(&registry, &mut source, "history.undo", &undo)?;
    let mut waiting = Vec::new();
    for id in [ids[0], fourth] {
        let edit = format!(r#"{{"document":"{id}","value":3}}"#);
        waiting.push(queued(&registry, &mut source, "demo.set_value", &edit)?);
    }
    let second = format!(r#"{{"document":"{}","group":7}}"#, ids[2]);
    let second = queued(&registry, &mut source, "history.undo", &second)?;
    for _ in 0..2 {
        track.step(&registry);
        assert_eq!(answered(&registry), []);
        assert_eq!(value_of(&mut track, ids[0]), Some(0));
        assert_eq!(value_of(&mut track, fourth), Some(10));
    }
    track.step(&registry);
    let answers = answered(&registry);
    assert_eq!(answers[0], (undone, Status::Done));
    assert_eq!(answers[1], (waiting[0], Status::Done));
    assert_eq!(answers[2], (waiting[1], Status::Done));
    // Nothing of the group is left for the other undo: it says so, and undid nothing twice.
    assert_eq!(answers[3], (second, Status::Failed));
    assert_eq!(value_of(&mut track, ids[1]), Some(0));
    assert_eq!(value_of(&mut track, fourth), Some(3));
    Ok(())
}

/// An undo that fails on its way lets go the calls that wait for it.
#[test]
fn a_call_that_waits_for_an_undo_that_fails_is_applied() -> Outcome {
    let registry = registry()?;
    let mut track = Track::open(&registry, TrackId::MAIN)?;
    open_doc(&mut track, 10)?;
    let half = super::history::ByHalves {
        undo: None,
        mended: Default::default(),
    };
    let call = super::history::scope(1, StepGroup::Call);
    track.history.record(&call, doc(), Box::new(half))?;
    let mut source = interface();
    let undo = queued(
        &registry,
        &mut source,
        "history.undo",
        r#"{"document":"0v1"}"#,
    )?;
    let edit = r#"{"document":"0v1","value":3}"#;
    let edit = queued(&registry, &mut source, "demo.set_value", edit)?;
    track.step(&registry);
    assert_eq!(answered(&registry), []);
    track.step(&registry);
    assert_eq!(
        answered(&registry),
        [(undo, Status::Failed), (edit, Status::Done)]
    );
    assert_eq!(doc_value(&mut track), Some(3));
    Ok(())
}

/// Fixed (test): the slices of a long undo, one per boundary.
const LONG_UNDO: u32 = 12;

/// A step that writes nothing, undone in `LONG_UNDO` slices.
struct LongUndo;

impl UndoEntry for LongUndo {
    fn label(&self) -> &'static str {
        "demo.set_value"
    }
    fn bytes(&self) -> usize {
        16
    }
    fn keys(&self) -> &[ChangeKey] {
        &[]
    }
    fn takes_several_boundaries(&self) -> bool {
        true
    }
    fn revert(
        &self,
        _target: &mut dyn DocumentAccess,
        ctx: &mut UndoCtx<'_>,
    ) -> Result<UndoProgress, CommandError> {
        Ok(if ctx.slice + 1 < LONG_UNDO {
            UndoProgress::Continue
        } else {
            UndoProgress::Done
        })
    }
    fn reapply(
        &self,
        _target: &mut dyn DocumentAccess,
        _ctx: &mut UndoCtx<'_>,
    ) -> Result<UndoProgress, CommandError> {
        Ok(UndoProgress::Done)
    }
    fn absorb(&mut self, _next: &dyn UndoEntry) -> bool {
        false
    }
    fn as_any(&self) -> &dyn Any {
        self
    }
}

/// The main track with a long undo of the first document begun, and a second document free: the
/// track, the undo, the edits of the two documents at a value.
pub(super) fn long_undo_begun(
    registry: &Registry,
    source: &mut CallSource,
) -> Outcome<(Track, InvocationId, [DocumentId; 2])> {
    let mut track = Track::open(registry, TrackId::MAIN)?;
    open_doc(&mut track, 10)?;
    let ids = [0, 1].map(|rank| DocumentId::from_raw(handle_at(rank)));
    let free = TestDocument {
        value: 10,
        revision: 0,
    };
    let documents = track.world.resource::<OpenDocuments>().ok_or("documents")?;
    documents.open(ids[1], Box::new(free));
    let call = super::history::scope(1, StepGroup::Call);
    track.history.record(&call, ids[0], Box::new(LongUndo))?;
    let undo = format!(r#"{{"document":"{}"}}"#, ids[0]);
    let undo = queued(registry, source, "history.undo", &undo)?;
    track.step(registry);
    assert!(track.history.is_sliced(ids[0]));
    Ok((track, undo, ids))
}

/// The arguments of an edit of `id` to `value`.
fn edit_of(id: DocumentId, value: usize) -> String {
    format!(r#"{{"document":"{id}","value":{value}}}"#)
}

/// More calls on a document being undone than the queue holds: those past their share of it are
/// refused `busy`, the setting named, and a call on another document passes at its boundary. Those
/// that wait are applied in their order once the undo ends. Fault posed: no share → the calls that
/// wait fill the queue, and the gate refuses the call on the other document.
#[test]
fn the_calls_that_wait_for_a_long_undo_leave_room_for_the_others() -> Outcome {
    let places = crate::settings::bounds::INBOUND_CAPACITY_LEAST;
    let registry = registry_with(
        &crate::settings::CommandSettingsValues {
            inbound_capacity: places,
            ..settings()
        },
        host(true),
        |_| Ok(()),
    )?;
    let mut source = interface();
    let (mut track, undo, [held, free]) = long_undo_begun(&registry, &mut source)?;
    let places = usize::try_from(places)?;
    let share = track.budget.undo_wait_places(places);
    assert!(share < places);
    let mut asked = Vec::new();
    let mut refused = Vec::new();
    // The last round asks nothing: it reads what the others left in the queue.
    for round in 0..5 {
        for rank in 0..if round < 4 { places / 2 } else { 0 } {
            let edit = edit_of(held, round * places + rank);
            asked.push(queued(&registry, &mut source, "demo.set_value", &edit)?);
        }
        track.step(&registry);
        for answer in drain(&registry) {
            assert_eq!(answer.error_code(), Some(codes::BUSY), "{answer:?}");
            let said = answer.error_text().ok_or("a reason")?;
            assert!(said.contains("command.undo_wait_permille"), "{said}");
            assert_eq!(answer.applied_at_tick, None);
            refused.push(answer.invocation);
        }
    }
    assert!(asked.len() > places);
    assert_eq!(refused, asked[share..], "the first ones keep their places");
    assert!(track.history.is_sliced(held));
    let edit = edit_of(free, 8);
    let other = queued(&registry, &mut source, "demo.set_value", &edit)?;
    track.step(&registry);
    assert_eq!(answered(&registry), [(other, Status::Done)]);
    while track.history.is_sliced(held) {
        track.step(&registry);
    }
    let waited: Vec<_> = core::iter::once(undo)
        .chain(asked[..share].iter().copied())
        .map(|call| (call, Status::Done))
        .collect();
    assert_eq!(answered(&registry), waited);
    Ok(())
}

/// A job on a document, its end applied at the boundary.
static DOCUMENT_JOB: CommandDecl = CommandDecl::new(
    "gi.run",
    "Make a value of a document in a job, applied at a boundary.",
    desc!(EditArgs),
    desc!(ValueResult),
    Entry::Background {
        effect: Effect::Edit,
        run: probe_run,
    },
)
.examples(&[Example {
    args: "{\"document\":\"0v1\",\"value\":2}",
    result: None,
}])
.plan(plan)
.job(JobPriority::Background, Resumable::None)
.applied_at_boundary(probe_apply);
static DOCUMENT_JOB_SET: CommandSet = gi_set(&[&DOCUMENT_JOB], &[]);

/// The end of a job on a document being undone waits for the end of the undo however many calls
/// wait, its work being done: it is never refused. Fault posed: the end of a job counted as any
/// call → it fails `busy`, its work lost.
#[test]
fn the_end_of_a_job_waits_for_a_long_undo_past_the_share() -> Outcome {
    let places = crate::settings::bounds::INBOUND_CAPACITY_LEAST;
    let registry = registry_with(
        &crate::settings::CommandSettingsValues {
            inbound_capacity: places,
            ..settings()
        },
        host(true),
        |builder| builder.add_set(&DOCUMENT_JOB_SET).map(|_| ()),
    )?;
    let runner = held_jobs(&registry);
    let mut source = interface();
    let (mut track, undo, [held, _]) = long_undo_begun(&registry, &mut source)?;
    let job = called_at_once(&registry, &mut source, "gi.run", &edit_of(held, 2))?;
    assert_eq!(job.status, Status::Pending, "{job:?}");
    let share = track.budget.undo_wait_places(usize::try_from(places)?);
    let mut expected = vec![(undo, Status::Done)];
    for value in 0..share {
        let edit = queued(
            &registry,
            &mut source,
            "demo.set_value",
            &edit_of(held, value),
        )?;
        expected.push((edit, Status::Done));
    }
    track.step(&registry);
    // The share is full: a call more is refused, the end of the job is not.
    runner.run_once(&registry);
    let refused = queued(&registry, &mut source, "demo.set_value", &edit_of(held, 1))?;
    track.step(&registry);
    assert_eq!(answered(&registry), [(refused, Status::Failed)]);
    expected.push((job.invocation, Status::Done));
    let mut done = Vec::new();
    for _ in 0..2 * LONG_UNDO {
        track.step(&registry);
        done.extend(answered(&registry));
    }
    assert_eq!(done, expected);
    Ok(())
}

/// A long undo whose every slice spends the budget of its boundary takes turns with the calls on
/// the other documents: each goes on, and neither holds the other back. Fault posed: the undo
/// always first → no other call is applied before its end.
#[test]
fn a_long_undo_that_spends_the_budget_takes_turns_with_the_others() -> Outcome {
    let registry = registry()?;
    let mut source = interface();
    let (mut track, undo, [held, free]) = long_undo_begun(&registry, &mut source)?;
    // Spent as soon as a call is applied: one call or one slice per boundary.
    track.budget = crate::settings::BoundaryBudget {
        budget_permille: 1,
        ..crate::settings::BoundaryBudget::with_defaults(1)
    };
    let waits = queued(&registry, &mut source, "demo.set_value", &edit_of(held, 3))?;
    let mut others = Vec::new();
    let mut done = Vec::new();
    // A call on the other document every second boundary: the undo has the other half of them.
    for rank in 0..4 * usize::try_from(LONG_UNDO)? {
        if rank % 2 == 0 {
            let edit = edit_of(free, rank);
            others.push(queued(&registry, &mut source, "demo.set_value", &edit)?);
        }
        track.step(&registry);
        let applied = answered(&registry);
        if rank == 3 {
            assert!(
                done.contains(&(others[0], Status::Done)) && track.history.is_sliced(held),
                "{done:?}"
            );
        }
        done.extend(applied);
    }
    while done.len() < others.len() + 2 {
        track.step(&registry);
        let applied = answered(&registry);
        assert!(
            !applied.is_empty() || track.history.is_sliced(held),
            "{done:?}"
        );
        done.extend(applied);
    }
    let rank_of = |call| done.iter().position(|(answered, _)| *answered == call);
    assert!(done.iter().all(|(_, status)| *status == Status::Done));
    assert!(rank_of(undo) < rank_of(waits), "its order kept");
    assert!(
        rank_of(undo) < rank_of(*others.last().ok_or("a call")?),
        "the undo goes on while others come"
    );
    Ok(())
}

/// A track closed during an undo answers the calls that wait; opened again on the same
/// histories, its documents wait for no call that is over, and the abandon is announced.
#[test]
fn an_undo_abandoned_by_its_track_holds_nothing() -> Outcome {
    let registry = registry()?;
    let (changed, mut sorter, _) = subscribed_rig(&registry, ["history.changed"])?;
    let (mut track, ids) = three_documents(&registry)?;
    let mut source = interface();
    let held = ids[2];
    let undo = format!(r#"{{"document":"{held}"}}"#);
    let edit = format!(r#"{{"document":"{held}","value":3}}"#);
    let undo = queued(&registry, &mut source, "history.undo", &undo)?;
    let waits = queued(&registry, &mut source, "demo.set_value", &edit)?;
    track.step(&registry);
    assert_eq!(answered(&registry), []);
    let limits = track.limits;
    let reads = registry.close_track(TrackId::MAIN);
    assert!(reads);
    let closed = core::mem::replace(
        &mut track.commands,
        registry.open_track(TrackId::MAIN, &limits)?,
    );
    registry.close_track_for_good(closed, None);
    assert_eq!(
        answered(&registry),
        [(undo, Status::Failed), (waits, Status::Failed)]
    );
    let again = queued(&registry, &mut source, "demo.set_value", &edit)?;
    track.step(&registry);
    assert_eq!(answered(&registry), [(again, Status::Done)]);
    assert_eq!(value_of(&mut track, held), Some(3));
    registry.sort_events(&mut sorter);
    let told = registry.read_events(&changed, 0, 64).events;
    assert_eq!(
        told.first().map(|event| event.payload[0]),
        Some(held.raw().to_word())
    );
    Ok(())
}

/// A gesture closed behind an edit of its source that waits closes after it: the edit joins it.
#[test]
fn a_gesture_closes_after_its_edits_that_wait() -> Outcome {
    let registry = registry()?;
    let (mut track, ids) = three_documents(&registry)?;
    let mut source = interface();
    let held = ids[2];
    let opened = call_on_track(
        &registry,
        &mut track,
        &mut source,
        CallRequest::json("gesture.open", r#"{"label":"drag"}"#),
    )?;
    let gesture = opened
        .result_as::<crate::commands::GestureList>()
        .ok_or("the gesture")?
        .opened;
    let undo = format!(r#"{{"document":"{held}"}}"#);
    let edit = format!(r#"{{"document":"{held}","value":3}}"#);
    queued(&registry, &mut source, "history.undo", &undo)?;
    queued(&registry, &mut source, "demo.set_value", &edit)?;
    let close = format!(r#"{{"id":{gesture}}}"#);
    queued(&registry, &mut source, "gesture.close", &close)?;
    for _ in 0..3 {
        track.step(&registry);
    }
    assert_eq!(answered(&registry).len(), 3);
    let (steps, applied) = track.history.steps(held).ok_or("the history")?;
    assert_eq!(applied, 1);
    assert_eq!(
        steps[0].group,
        StepGroup::Gesture(crate::ids::GestureId(gesture))
    );
    Ok(())
}

/// A call that waits holds every document it touches, its own undo or not: a call come after it on
/// one of them is applied after it.
#[test]
fn a_call_stays_behind_one_that_waits_and_touches_its_document() -> Outcome {
    let registry = registry()?;
    let (mut track, ids) = three_documents(&registry)?;
    let mut source = interface();
    let edit = |id: DocumentId, value| format!(r#"{{"document":"{id}","value":{value}}}"#);
    // A batch, which waits for the third document, edits the first too.
    let undo = format!(r#"{{"document":"{}"}}"#, ids[2]);
    let undo = queued(&registry, &mut source, "history.undo", &undo)?;
    let steps = [ids[2], ids[0]]
        .map(|id| format!(r#"{{"name":"demo.set_value","args":{}}}"#, edit(id, 4)))
        .join(",");
    let steps = format!(r#"{{"steps":[{steps}]}}"#);
    let batch = queued(&registry, &mut source, RUN_BATCH, &steps)?;
    let after = queued(&registry, &mut source, "demo.set_value", &edit(ids[0], 8))?;
    let read = || crate::probe::counted(crate::probe::Probe::WaitingBatchRead);
    let before = read();
    for _ in 0..3 {
        track.step(&registry);
    }
    assert_eq!(read() - before, 1, "its steps read once, not at each step");
    assert_eq!(
        answered(&registry),
        [undo, batch, after].map(|call| (call, Status::Done))
    );
    assert_eq!(values(&mut track, ids), [Some(8), Some(10), Some(4)]);
    registry.close_track_for_good(track.commands, None);

    // The undo of a group, which waits for its second document, undoes the first too.
    let (mut track, ids) = three_documents(&registry)?;
    let undo = format!(r#"{{"document":"{}"}}"#, ids[1]);
    let undo = queued(&registry, &mut source, "history.undo", &undo)?;
    let group = format!(r#"{{"document":"{}","group":7}}"#, ids[2]);
    let group = queued(&registry, &mut source, "history.undo", &group)?;
    let after = queued(&registry, &mut source, "demo.set_value", &edit(ids[0], 8))?;
    for _ in 0..3 {
        track.step(&registry);
    }
    assert_eq!(
        answered(&registry),
        [undo, group, after].map(|call| (call, Status::Done))
    );
    assert_eq!(values(&mut track, ids), [Some(8), Some(0), Some(10)]);
    Ok(())
}

/// The group of the last step of `id`.
fn last_group(track: &Track, id: DocumentId) -> Outcome<StepGroup> {
    let (steps, count) = track.history.steps(id).ok_or("the history")?;
    Ok(steps[count - 1].group)
}

/// A gesture that waits to close takes none of the edits its source made after it, on any document.
#[test]
fn an_edit_after_a_gesture_that_waits_to_close_does_not_join_it() -> Outcome {
    let registry = registry()?;
    let (mut track, ids) = three_documents(&registry)?;
    let mut source = interface();
    let request = CallRequest::json("gesture.open", r#"{"label":"drag"}"#);
    let opened = call_on_track(&registry, &mut track, &mut source, request)?
        .result_as::<crate::commands::GestureList>()
        .ok_or("the gesture")?
        .opened;
    let undo = format!(r#"{{"document":"{}"}}"#, ids[2]);
    queued(&registry, &mut source, "history.undo", &undo)?;
    let edit = |id: DocumentId| format!(r#"{{"document":"{id}","value":3}}"#);
    queued(&registry, &mut source, "demo.set_value", &edit(ids[2]))?;
    let close = format!(r#"{{"id":{opened}}}"#);
    queued(&registry, &mut source, "gesture.close", &close)?;
    queued(&registry, &mut source, "demo.set_value", &edit(ids[0]))?;
    for _ in 0..3 {
        track.step(&registry);
    }
    assert_eq!(answered(&registry).len(), 4);
    let gesture = StepGroup::Gesture(crate::ids::GestureId(opened));
    assert_eq!(last_group(&track, ids[2])?, gesture);
    assert_ne!(last_group(&track, ids[0])?, gesture);
    Ok(())
}

/// The phases of a gesture of a command keep their order when one of them waits: what ends a
/// gesture closes it after the edits before, and the next one opens another.
#[test]
fn the_phases_of_a_gesture_keep_their_order_when_one_waits() -> Outcome {
    for (waits, after, together) in [("end", "begin", false), ("update", "end", true)] {
        let registry = registry()?;
        let (mut track, ids) = three_documents(&registry)?;
        let mut source = interface();
        let undo = format!(r#"{{"document":"{}"}}"#, ids[2]);
        queued(&registry, &mut source, "history.undo", &undo)?;
        for (id, phase) in [(ids[2], waits), (ids[0], after)] {
            let edit = format!(r#"{{"document":"{id}","value":3,"phase":"{phase}"}}"#);
            queued(&registry, &mut source, "demo.set_value", &edit)?;
        }
        for _ in 0..3 {
            track.step(&registry);
        }
        assert_eq!(answered(&registry).len(), 3);
        let same = last_group(&track, ids[2])? == last_group(&track, ids[0])?;
        assert_eq!(same, together, "{waits} then {after}");
        let open = track.commands.gestures.open.len();
        assert_eq!(open, usize::from(!together), "{waits} then {after}");
    }
    Ok(())
}

// --- Events ----------------------------------------------------------------------------------

/// Undoing a group that fails in its second document leaves the first undone: the error names it,
/// and `history.changed` says it, as of the one left halfway, each at its own revision. Called
/// again once the rest can be undone, the group goes on with what is left.
#[test]
fn a_group_whose_undo_fails_says_what_it_undid() -> Outcome {
    let registry = registry()?;
    let (changed, mut sorter, mut track) = subscribed_rig(&registry, ["history.changed"])?;
    let second = DocumentId::from_raw(handle_at(1));
    let revision = 40;
    track
        .world
        .resource::<OpenDocuments>()
        .ok_or("documents")?
        .open(
            second,
            Box::new(TestDocument {
                value: 10,
                revision,
            }),
        );
    let group = super::history::scope(1, StepGroup::Batch(crate::ids::BatchId(7)));
    let set = SetValue {
        before: 0,
        after: 5,
    };
    track.history.record(&group, doc(), Box::new(set))?;
    let mended = std::sync::Arc::new(core::sync::atomic::AtomicBool::new(false));
    let half = super::history::ByHalves {
        undo: None,
        mended: std::sync::Arc::clone(&mended),
    };
    track.history.record(&group, second, Box::new(half))?;
    let mut source = interface();
    let undo = || CallRequest::json("history.undo", r#"{"document":"0v1","group":7}"#);
    let CallTicket::Queued(_) = registry.call(&mut source, undo()) else {
        return Err("queued".into());
    };
    track.step(&registry);
    registry.sort_events(&mut sorter);
    assert!(
        registry.read_events(&changed, 0, 64).events.is_empty(),
        "it goes on"
    );
    track.step(&registry);
    let answers = drain(&registry);
    assert_eq!(answers[0].error_code(), Some(codes::STEP_FAILED));
    let error = answers[0].error.as_ref().ok_or("the error")?;
    let said = crate::envelope::message_text(error);
    assert!(said.contains("the rest of the step"), "{said}");
    assert!(
        said.contains(&format!("document {} down to step 1", doc())),
        "{said}"
    );
    assert!(!said.contains(&format!("document {second}")), "{said}");
    registry.sort_events(&mut sorter);
    let told: Vec<(u64, u64, u64)> = registry
        .read_events(&changed, 0, 64)
        .events
        .iter()
        .map(|event| (event.payload[0], event.payload[1], event.payload[2]))
        .collect();
    let of = |document: DocumentId, revision| (document.raw().to_word(), 1, revision);
    assert_eq!(told, [of(doc(), 1), of(second, revision + 1)]);
    let applied = |id| track.history.steps(id).map(|(_, applied)| applied);
    assert_eq!((applied(doc()), applied(second)), (Some(0), Some(1)));
    // The same call, once the rest can be undone: the second document alone.
    mended.store(true, core::sync::atomic::Ordering::Relaxed);
    let CallTicket::Queued(_) = registry.call(&mut source, undo()) else {
        return Err("queued again".into());
    };
    track.step(&registry);
    track.step(&registry);
    let answers = drain(&registry);
    assert_eq!((answers.len(), answers[0].error_code()), (1, None));
    let applied = |id| track.history.steps(id).map(|(_, applied)| applied);
    assert_eq!((applied(doc()), applied(second)), (Some(0), Some(0)));
    registry.sort_events(&mut sorter);
    let told = registry.read_events(&changed, 0, 64).events;
    let last = told.last().ok_or("the event of the rest")?;
    assert_eq!((told.len(), last.payload[0]), (3, second.raw().to_word()));
    assert_eq!(doc_value(&mut track), Some(0), "the first is undone once");
    Ok(())
}

/// An undo in cascade that fails at its second step says its document changed once, though it
/// both undid a step there and left one halfway.
#[test]
fn a_cascade_that_fails_says_its_document_once() -> Outcome {
    let registry = registry()?;
    let (changed, mut sorter, mut track) = subscribed_rig(&registry, ["history.changed"])?;
    let half = super::history::ByHalves {
        undo: None,
        mended: Default::default(),
    };
    let call = |seq| super::history::scope(seq, StepGroup::Call);
    track.history.record(&call(1), doc(), Box::new(half))?;
    let newer = SetValue {
        before: 10,
        after: 5,
    };
    track.history.record(&call(2), doc(), Box::new(newer))?;
    let undo = CallRequest::json(
        "history.undo",
        r#"{"document":"0v1","step":1,"cascade":true}"#,
    );
    let CallTicket::Queued(_) = registry.call(&mut interface(), undo) else {
        return Err("queued".into());
    };
    track.step(&registry);
    track.step(&registry);
    assert_eq!(drain(&registry)[0].error_code(), Some(codes::STEP_FAILED));
    registry.sort_events(&mut sorter);
    let told: Vec<(u64, u64)> = registry
        .read_events(&changed, 0, 64)
        .events
        .iter()
        .map(|event| (event.payload[0], event.payload[1]))
        .collect();
    assert_eq!(told, [(doc().raw().to_word(), 2)]);
    Ok(())
}

#[test]
fn history_and_job_events_are_emitted() -> Outcome {
    let mut small = settings();
    small.history_max_steps = 1;
    let registry = registry_with(&small, host(true), |_| Ok(()))?;
    let runner = held_jobs(&registry);
    let (wanted, mut sorter, mut track) = subscribed_rig(
        &registry,
        [
            "history.changed",
            "history.trimmed",
            "job.progress",
            "job.finished",
        ],
    )?;
    let mut source = interface();
    for value in [1, 2] {
        call_on_track(
            &registry,
            &mut track,
            &mut source,
            CallRequest::json(
                "demo.set_value",
                &format!("{{\"document\":\"0v1\",\"value\":{value},\"phase\":\"end\"}}"),
            ),
        )?;
    }
    call_on_track(
        &registry,
        &mut track,
        &mut source,
        CallRequest::json("history.undo", r#"{"document":"0v1"}"#),
    )?;
    registry.call(&mut source, CallRequest::json("demo.run", "{}"));
    while runner.run_once(&registry) > 0 {}
    registry.sort_events(&mut sorter);
    let read = registry.read_events(&wanted, 0, 64);
    let count = |topic: TopicId| {
        read.events
            .iter()
            .filter(|event| event.topic == topic.0)
            .count()
    };
    assert_eq!(count(wanted[0]), 1, "history.changed");
    assert_eq!(count(wanted[1]), 1, "history.trimmed");
    assert_eq!(count(wanted[2]), 3, "job.progress");
    assert_eq!(count(wanted[3]), 1, "job.finished");
    Ok(())
}

// --- Scripts -----------------------------------------------------------------------------------

#[test]
fn script_run_replays_in_a_job() -> Outcome {
    let registry = registry()?;
    let runner = held_jobs(&registry);
    let mut track = Track::open(&registry, TrackId::MAIN)?;
    let mut source = interface();
    for value in [3, 4] {
        call_on_track(
            &registry,
            &mut track,
            &mut source,
            CallRequest::json("demo.set", &format!("{{\"value\":{value}}}")),
        )?;
    }
    let script = exported_script(&registry, &mut source)?;
    track.world.value = 0;
    let report = run_script_asap(&registry, &runner, &mut track, &mut source, &script, 16)?;
    let lines = report
        .result_as::<crate::scripts::ScriptReport>()
        .ok_or("the report")?;
    assert_eq!(lines.status, "done", "{report:?}");
    assert_eq!(lines.lines.len(), 2);
    assert_eq!(track.world.value, 4);
    Ok(())
}

// --- Settings and registration ------------------------------------------------------------------

#[test]
fn job_max_running_bounds_the_jobs() -> Outcome {
    let mut one = settings();
    one.job_max_running = 1;
    let registry = registry_with(&one, host(true), |_| Ok(()))?;
    let _runner = held_jobs(&registry);
    let mut source = interface();
    let first = called_at_once(&registry, &mut source, "demo.run", "{}")?;
    assert_eq!(first.status, Status::Pending);
    let second = called_at_once(&registry, &mut source, "demo.run", "{}")?;
    assert_eq!(second.error_code(), Some(codes::BUSY));
    Ok(())
}

#[test]
fn play_input_path_flag_refused() {
    let refused = registry_with(&settings(), host(true), |builder| {
        builder.add_set(&PATH_PLAY_SET).map(|_| ())
    });
    assert_eq!(
        refused.err().map(|error| error.code()),
        Some(codes::PATH_IN_PLAY_INPUT)
    );
}

// --- The named tests of the plan --------------------------------------------------------------

#[test]
fn every_outcome_has_declared_code() -> Outcome {
    let registry = registry()?;
    let mut seen = std::collections::BTreeSet::new();
    for code in codes::ALL {
        let text = code.as_str();
        assert!(seen.insert(text), "{text} declared twice");
        let (domain, name) = text.split_once('.').ok_or("domain.name")?;
        assert!(!domain.is_empty() && !name.is_empty(), "{text}");
        assert!(
            text.bytes()
                .all(|byte| byte.is_ascii_lowercase() || byte == b'.' || byte == b'_'),
            "{text}"
        );
    }
    let describe_errors = |name: &str| -> Outcome<Vec<String>> {
        let describe: serde_json::Value = serde_json::from_slice(&registry.describe(name)?)?;
        Ok(describe["errors"]
            .as_array()
            .map(|errors| {
                errors
                    .iter()
                    .filter_map(|error| error.as_str().map(str::to_owned))
                    .collect()
            })
            .unwrap_or_default())
    };
    for decl in registry.decls() {
        let listed = describe_errors(decl.name)?;
        for code in decl.errors {
            assert!(
                listed.iter().any(|listed| listed == code.as_str()),
                "{}: {} not described",
                decl.name,
                code.as_str()
            );
        }
    }
    // Every answer carries a code its command declares: a refusal of each kind.
    let mut source = interface();
    for (name, args) in [
        ("demo.set", "{\"value\":\"x\"}"),
        ("job.status", "{\"id\":\"9v9\"}"),
        ("history.undo", "{\"document\":\"9v9\"}"),
    ] {
        let envelope = called_at_once(&registry, &mut source, name, args)?;
        let code = envelope.error_code().ok_or("a code")?;
        assert!(
            codes::GENERAL.contains(&&code)
                || describe_errors(name)?
                    .iter()
                    .any(|listed| listed == code.as_str()),
            "{name}: {} is neither general nor among its declared codes",
            code.as_str()
        );
    }
    // A code of a command's own, not a general one: found among those it declares.
    let mut track = Track::open(&registry, TrackId::MAIN)?;
    open_doc(&mut track, 0)?;
    let blocked = call_on_track(
        &registry,
        &mut track,
        &mut source,
        CallRequest::json("history.undo", r#"{"document":"0v1","author":"x"}"#),
    )?;
    let code = blocked.error_code().ok_or("a code")?;
    assert!(!codes::GENERAL.contains(&&code), "{}", code.as_str());
    assert!(
        describe_errors("history.undo")?
            .iter()
            .any(|listed| listed == code.as_str()),
        "{} not declared by history.undo",
        code.as_str()
    );
    // A name no command has: the code of the gate, declared once for all.
    let unknown = called_at_once(&registry, &mut source, "demo.nothing", "{}")?;
    assert_eq!(unknown.error_code(), Some(codes::UNKNOWN_COMMAND));
    Ok(())
}

#[test]
fn effect_matches_reach() -> Outcome {
    let registry = registry()?;
    // Each read, played with its example, changes neither the world, nor the documents and
    // their histories, nor the settings and the catalogue.
    let mut track = Track::open(&registry, TrackId::MAIN)?;
    open_doc(&mut track, 7)?;
    track.world.value = 3;
    let mut source = interface();
    let print = |track: &mut Track, registry: &Registry| {
        (
            track.world.value,
            doc_value(track),
            track
                .history
                .steps(doc())
                .map(|(steps, applied)| (steps.len(), applied)),
            registry.fingerprint(),
            registry.generation(),
            registry
                .modules()
                .map(|module| registry.module_on(module))
                .collect::<Vec<_>>(),
            crate::settings::LiveSettings::get(&registry.live.list_limit),
        )
    };
    let before = print(&mut track, &registry);
    for decl in registry.decls() {
        if !matches!(decl.entry, Entry::Observe(_)) {
            continue;
        }
        for example in decl.examples {
            let _ = call_on_track(
                &registry,
                &mut track,
                &mut source,
                CallRequest::json(decl.name, example.args),
            );
            assert_eq!(print(&mut track, &registry), before, "{}", decl.name);
        }
        // Refused, a read changes nothing either.
        let refused = call_on_track(
            &registry,
            &mut track,
            &mut source,
            CallRequest::json(decl.name, r#"{"no_such_field":1}"#),
        )?;
        assert!(
            refused.error_code().is_some(),
            "{} took an unknown field",
            decl.name
        );
        assert_eq!(
            print(&mut track, &registry),
            before,
            "{} refused",
            decl.name
        );
    }
    for decl in registry.decls() {
        assert_eq!(decl.effect(), decl.entry.effect(), "{}", decl.name);
        let describe: serde_json::Value = serde_json::from_slice(&registry.describe(decl.name)?)?;
        let hints = &describe["hints"];
        // Read only: an observation that opens or ends no state of its connection
        // (`docs/specs/P1-coeur-du-moteur/007-commandes-et-pilotage/005-commandes-la-porte-unique-et-l-enveloppe.md` §3.7.3).
        assert_eq!(
            hints["readOnlyHint"].as_bool(),
            Some(decl.effect() == Effect::Observe && !decl.connection_state),
            "{}",
            decl.name
        );
        assert_eq!(
            hints["destructiveHint"].as_bool(),
            Some(decl.effect() == Effect::Destroy || decl.destructive),
            "{}",
            decl.name
        );
        // A class that writes files reaches them in a job, never at a boundary.
        if decl.effect() == Effect::Persist {
            assert!(matches!(
                decl.entry,
                Entry::Persist(_) | Entry::Background { .. }
            ));
        }
    }
    Ok(())
}

#[test]
fn validator_agrees_with_schema() -> Outcome {
    let registry = registry()?;
    let cases: &[(&str, &[&str])] = &[
        (
            "demo.set",
            &[
                "{\"value\":1}",
                "{\"value\":2000000}",
                "{\"value\":\"1\"}",
                "{\"other\":1}",
                "{}",
            ],
        ),
        (
            "demo.read",
            &[
                "{\"seed\":\"18446744073709551615\",\"small\":3}",
                "{\"seed\":18446744073709551615}",
                "{\"seed\":\"-1\"}",
                "{\"small\":9007199254740993}",
            ],
        ),
        (
            COMMAND_LIST,
            &[
                "{\"limit\":10}",
                "{\"limit\":-1}",
                "{\"domain\":\"job\",\"available_only\":true}",
            ],
        ),
    ];
    for (name, inputs) in cases {
        let describe: serde_json::Value = serde_json::from_slice(&registry.describe(name)?)?;
        let validator = jsonschema::validator_for(&describe["input_schema"])
            .map_err(|error| error.to_string())?;
        let decl = registry
            .find(name)
            .and_then(|id| registry.decl(id))
            .ok_or("declared")?;
        for input in *inputs {
            let value: serde_json::Value = serde_json::from_str(input)?;
            let by_schema = validator.is_valid(&value);
            let by_reader = crate::gate::read_args(decl, input).is_ok();
            assert_eq!(by_schema, by_reader, "{name} {input}");
        }
    }
    Ok(())
}

#[test]
fn unconvertible_value_refused() -> Outcome {
    let registry = registry()?;
    let mut source = interface();
    // Read from JSON: a fraction, an integer past the range of its field, a text.
    for value in ["1.5", "9223372036854775808", "\"x\""] {
        let refused = called_at_once(
            &registry,
            &mut source,
            "demo.set",
            &format!("{{\"value\":{value}}}"),
        )?;
        assert_eq!(
            refused.error_code(),
            Some(codes::INVALID_ARGUMENTS),
            "{value}"
        );
    }
    let refused = request_at_once(
        &registry,
        &mut source,
        CallRequest::value("demo.set", Box::new(WideArgs { seed: 1, small: 2 })),
    )?;
    assert_eq!(refused.error_code(), Some(codes::INVALID_ARGUMENTS));
    Ok(())
}

#[test]
fn write_returns_effective_state() -> Outcome {
    let registry = registry()?;
    let mut track = Track::open(&registry, TrackId::MAIN)?;
    let mut source = interface();
    for (status, text) in [(Status::Done, "done"), (Status::Unchanged, "unchanged")] {
        let envelope = call_on_track(
            &registry,
            &mut track,
            &mut source,
            CallRequest::json("demo.set", "{\"value\":5}"),
        )?;
        assert_eq!(envelope.status, status);
        // The boundary hands the result the handler wrote, the state in force, in the
        // envelope and in its JSON, whatever the status.
        let json: serde_json::Value = serde_json::from_str(&envelope.to_json(&registry))?;
        assert_eq!(json["status"], text);
        assert_eq!(json["result"]["value"], 5);
        // The warnings lost for want of room are counted in the JSON, none here.
        assert_eq!(json["warnings_dropped"], 0);
        assert_eq!(envelope.applied_at_tick, Some(TickIndex(track.tick - 1)));
    }
    assert_eq!(track.world.value, 5);
    Ok(())
}

#[test]
fn noop_pushes_no_step() -> Outcome {
    let registry = registry()?;
    let mut track = Track::open(&registry, TrackId::MAIN)?;
    open_doc(&mut track, 0)?;
    let mut source = interface();
    for status in [Status::Done, Status::Unchanged] {
        let envelope = call_on_track(
            &registry,
            &mut track,
            &mut source,
            CallRequest::json(
                "demo.set_value",
                "{\"document\":\"0v1\",\"value\":3,\"phase\":\"end\"}",
            ),
        )?;
        assert_eq!(envelope.status, status, "{envelope:?}");
        // The boundary gives an undo reference to the call that pushed a step only.
        assert_eq!(
            envelope.undo.is_some(),
            status == Status::Done,
            "{envelope:?}"
        );
        let json: serde_json::Value = serde_json::from_str(&envelope.to_json(&registry))?;
        assert_eq!(json["undoable"], status == Status::Done);
    }
    assert_eq!(
        track.history.steps(doc()).map(|(steps, _)| steps.len()),
        Some(1)
    );
    Ok(())
}

#[test]
fn job_wait_returns_running() -> Outcome {
    let registry = registry()?;
    let _runner = held_jobs(&registry);
    let mut source = interface();
    let job = called_at_once(&registry, &mut source, "demo.run", "{}")?
        .job
        .ok_or("a job")?;
    let answer = called_at_once(
        &registry,
        &mut source,
        JOB_WAIT,
        &format!("{{\"id\":\"{job}\",\"wait_ms\":0}}"),
    )?;
    // A bounded wait is not a failure: it answers the state, to call again.
    assert_eq!(answer.status, Status::Done);
    assert_eq!(
        answer
            .result_as::<crate::commands::JobReport>()
            .map(|report| report.state.as_str()),
        Some("running")
    );
    Ok(())
}

#[test]
fn catalog_cache_by_fingerprint() -> Outcome {
    let first = registry()?;
    let second = registry()?;
    assert_eq!(first.fingerprint(), second.fingerprint());
    for _ in 0..3 {
        first.describe("demo.set")?;
        first.catalog();
    }
    assert_eq!(first.catalog_builds(), 1);
    let other = registry_with(&settings(), host(true), |builder| {
        builder.add_set(&PROBE_SET).map(|_| ())
    })?;
    assert_ne!(first.fingerprint(), other.fingerprint());
    let mut source = interface();
    let answer = called_at_once(
        &first,
        &mut source,
        "command.get_catalog",
        "{\"fingerprint_only\":true}",
    )?;
    assert!(
        answer
            .to_json(&first)
            .contains(&first.fingerprint().to_string())
    );
    Ok(())
}

/// The topics `names` read by a subscription, a sorter of the events, and the main track with
/// its document at 0.
fn subscribed_rig<const N: usize>(
    registry: &Registry,
    names: [&str; N],
) -> Outcome<([TopicId; N], crate::events::EventSorter, Track)> {
    let (wanted, _, sorter) = subscribed(registry, SourceId::live(1), names)?;
    let mut track = Track::open(registry, TrackId::MAIN)?;
    open_doc(&mut track, 0)?;
    Ok((wanted, sorter, track))
}

#[test]
fn gesture_expires() -> Outcome {
    let mut short = settings();
    short.gesture_max_duration_ms = 1;
    let registry = registry_past_bounds(&short, host(true), |_| Ok(()))?;
    let (closed, mut sorter, mut track) = subscribed_rig(&registry, ["gesture.closed"])?;
    let mut source = interface();
    call_on_track(
        &registry,
        &mut track,
        &mut source,
        CallRequest::json(
            "demo.set_value",
            "{\"document\":\"0v1\",\"value\":1,\"phase\":\"begin\"}",
        ),
    )?;
    assert_eq!(track.commands.gestures.open.len(), 1);
    std::thread::sleep(std::time::Duration::from_millis(3));
    track.step(&registry);
    assert!(track.commands.gestures.open.is_empty());
    registry.sort_events(&mut sorter);
    let said = registry.read_events(&closed, 0, 16).events;
    assert_eq!(said.len(), 1);
    assert_eq!(said[0].payload[1], crate::boundary::GESTURE_EXPIRED);
    Ok(())
}

#[test]
fn agent_call_during_gesture_is_own_step() -> Outcome {
    let registry = registry()?;
    let mut track = Track::open(&registry, TrackId::MAIN)?;
    open_doc(&mut track, 0)?;
    let mut person = interface();
    let mut agent = CallSource::new(
        9,
        CallOrigin::Local,
        Grants::NONE.grant_all(),
        (AuthorKind::Agent, 2),
        false,
    );
    let edit = |value: i64, phase: &str| {
        format!("{{\"document\":\"0v1\",\"value\":{value},\"phase\":\"{phase}\"}}")
    };
    call_on_track(
        &registry,
        &mut track,
        &mut person,
        CallRequest::json("demo.set_value", &edit(1, "begin")),
    )?;
    call_on_track(
        &registry,
        &mut track,
        &mut agent,
        CallRequest::json("demo.set_value", &edit(50, "end")),
    )?;
    call_on_track(
        &registry,
        &mut track,
        &mut person,
        CallRequest::json("demo.set_value", &edit(2, "update")),
    )?;
    call_on_track(
        &registry,
        &mut track,
        &mut person,
        CallRequest::json("demo.set_value", &edit(3, "end")),
    )?;
    // The person's drag is one step, even past the agent's call; the agent's is its own.
    assert_eq!(
        track.history.steps(doc()).map(|(steps, _)| steps.len()),
        Some(2)
    );
    let groups: Vec<StepGroup> = track
        .history
        .steps(doc())
        .map(|(steps, _)| steps.iter().map(|step| step.group).collect())
        .unwrap_or_default();
    assert_ne!(groups[0], groups[1]);
    Ok(())
}

#[test]
fn reads_over_budget_wait_next_step() -> Outcome {
    let registry = registry()?;
    let mut track = Track::open(&registry, TrackId::MAIN)?;
    let mut source = interface();
    for _ in 0..2 {
        registry.call(&mut source, CallRequest::json("demo.get", "{}"));
    }
    crate::boundary::apply_surface_writes(
        &registry,
        BoundaryInput {
            world: &mut track.world,
            steps: &mut track.history,
            tick: TickIndex(0),
            opens_step: true,
            track: TrackId::MAIN,
            budget: track.budget,
            play_limits: track.limits,
            commands: &mut track.commands,
            hook: None,
            owner_state: None,
        },
    );
    let ranged = crate::boundary::boundary_read_count(&track.world);
    assert_eq!(ranged, 2);
    // Past the deadline: the first read of the lot begins whatever it, the other waits.
    let late = crate::boundary::play_boundary_reads(&registry, &track.world, 0..ranged, Nanos(0));
    assert_eq!((late.played, late.left), (1, 1));
    assert_eq!(drain(&registry).len(), 1);
    // A range that does not start the table begins nothing past the deadline.
    let other = crate::boundary::play_boundary_reads(&registry, &track.world, 1..ranged, Nanos(0));
    assert_eq!((other.played, other.left), (0, 1));
    // The next step: its boundary keeps the read left, and plays it.
    let report = track.step(&registry);
    assert_eq!(report.applied, 0);
    assert_eq!(drain(&registry).len(), 1);
    Ok(())
}

#[test]
fn writes_that_spend_the_budget_never_starve_the_reads() -> Outcome {
    let registry = registry()?;
    let mut track = Track::open(&registry, TrackId::MAIN)?;
    // A budget of no time: the write of each boundary spends it, its deadline past when node 2
    // begins.
    track.budget = crate::settings::BoundaryBudget {
        budget_permille: 1,
        ..crate::settings::BoundaryBudget::with_defaults(1)
    };
    assert_eq!(track.budget.budget_ns(), Some(0));
    let mut source = interface();
    for value in 0..READS_UNDER_WRITES {
        let read = crate::test_support::queued(
            registry.call(&mut source, CallRequest::json("demo.get", "{}")),
        );
        crate::test_support::queued(registry.call(
            &mut source,
            CallRequest::json("demo.set", &format!("{{\"value\":{value}}}")),
        ));
        // Node 2 begins the read ranged at this boundary though the write spent its time.
        let report = track.step_within_budget(&registry);
        assert_eq!((report.applied, report.reads), (1, 1));
        assert!(
            KeptAnswers::default()
                .take(&registry, read)
                .is_some_and(|envelope| envelope.status == Status::Done),
            "the read starved behind the writes"
        );
    }
    Ok(())
}

/// Fixed (test): how many lots the writes spend the budget of, each with a read to play.
const READS_UNDER_WRITES: i64 = 3;

#[test]
fn calls_waiting_says_a_track_has_calls() -> Outcome {
    let registry = registry()?;
    let mut track = Track::open(&registry, TrackId::MAIN)?;
    assert!(!registry.calls_waiting(TrackId::MAIN));
    let mut source = interface();
    registry.call(&mut source, CallRequest::json("demo.set", "{\"value\":1}"));
    assert!(registry.calls_waiting(TrackId::MAIN));
    // Its boundary reads the call: nothing waits any more.
    track.step(&registry);
    assert!(!registry.calls_waiting(TrackId::MAIN));
    Ok(())
}

/// A registry, its runner of jobs, its main track, and the count of the wakes of its service.
type GlobalMarked = (
    Registry,
    Arc<HeldJobs>,
    Track,
    Arc<core::sync::atomic::AtomicUsize>,
);

/// A registry of the jobs of `gi`, its runner, its main track open, and the count of the wakes
/// of its service.
fn global_marked() -> Outcome<GlobalMarked> {
    let registry = registry_with(&settings(), host(true), |builder| {
        builder.add_set(&PROBE_SET).map(|_| ())
    })?;
    let runner = held_jobs(&registry);
    let track = Track::open(&registry, TrackId::MAIN)?;
    let wakes = count_service_wakes(&registry);
    Ok((registry, runner, track, wakes))
}

/// Starts the global job `gi.export` and runs it to its end, deposited for node S2.
fn end_a_global_job(registry: &Registry, runner: &HeldJobs) -> Outcome {
    let mut source = interface();
    called_at_once(registry, &mut source, "gi.export", "{}")?
        .job
        .ok_or("a job")?;
    while runner.run_once(registry) > 0 {}
    Ok(())
}

/// One pass of node S2 on the world of `track`.
fn global_pass(
    registry: &Registry,
    track: &mut Track,
    waiting: &mut std::collections::VecDeque<Box<Envelope>>,
) {
    crate::boundary::apply_global_writes(
        registry,
        crate::boundary::GlobalInput {
            lent: &mut track.world,
            steps: &mut track.history,
            tick: TickIndex(0),
            waiting,
            ids: &mut track.commands.ids,
            record: None,
            budget: None,
        },
    );
}

#[test]
fn the_global_mark_is_lowered_by_the_service_pass() -> Outcome {
    let (registry, runner, mut track, wakes) = global_marked()?;
    let mut waiting = std::collections::VecDeque::new();
    // The end of a global job raises the mark of the global work, never the one of the main
    // track: no call waits for its boundary.
    end_a_global_job(&registry, &runner)?;
    assert_eq!(wakes_of(&wakes), 1);
    assert!(
        registry
            .global_wake_asked
            .load(core::sync::atomic::Ordering::SeqCst)
    );
    assert!(!registry.calls_waiting(TrackId::MAIN));
    // The passes of node S2 serve the end, in its two slices: each lowers the mark before it
    // reads the global work, the first raises it again for the slice it leaves; the last
    // leaves it down.
    for _ in 0..4 {
        if registry.global_work() {
            global_pass(&registry, &mut track, &mut waiting);
        }
    }
    assert!(!registry.global_work());
    assert!(
        !registry
            .global_wake_asked
            .load(core::sync::atomic::Ordering::SeqCst)
    );
    let served = wakes_of(&wakes);
    assert_eq!(served, 2, "the end, then its second slice");
    // A second end raises it again, and wakes.
    end_a_global_job(&registry, &runner)?;
    assert_eq!(wakes_of(&wakes), served + 1);
    // After the beginning of a pass, room made for what waits for it raises the mark and
    // wakes.
    registry.global_pass_begins();
    let before = wakes_of(&wakes);
    registry
        .room_wanted
        .store(true, core::sync::atomic::Ordering::SeqCst);
    registry.outbound_room_made();
    assert_eq!(wakes_of(&wakes), before + 1);
    assert!(
        registry
            .global_wake_asked
            .load(core::sync::atomic::Ordering::SeqCst)
    );
    Ok(())
}

#[test]
fn one_take_for_a_track_and_node_s2_raises_the_global_mark() -> Outcome {
    let (registry, _runner, _track, wakes) = global_marked()?;
    registry.global_pass_begins();
    // A boundary of the main track and node S2 both wait for room in the outbound queue.
    let main = registry
        .tracks
        .get(usize::from(TrackId::MAIN.to_raw()))
        .ok_or("main")?;
    let (word, bit) = main.room_bit;
    registry
        .tracks_want_room
        .word(word)
        .ok_or("the word of main")?
        .raise(bit, core::sync::atomic::Ordering::SeqCst);
    registry.room_groups.raise(
        crate::registry::room_group_bit(word),
        core::sync::atomic::Ordering::SeqCst,
    );
    registry
        .room_wanted
        .store(true, core::sync::atomic::Ordering::SeqCst);
    let before = wakes_of(&wakes);
    // One take serves both: the mark of the global work is raised, so that the conductor gives
    // node S2 its pass, and the mark of the track, so that it gets its lot asleep or in pause;
    // the conductor is woken once for both.
    registry.outbound_room_made();
    assert_eq!(
        wakes_of(&wakes),
        before + 1,
        "one take wakes the conductor once"
    );
    assert!(
        registry
            .global_wake_asked
            .load(core::sync::atomic::Ordering::SeqCst)
    );
    assert!(registry.global_wake_taken());
    assert!(registry.calls_waiting(TrackId::MAIN));
    Ok(())
}

#[test]
fn a_global_mark_raised_without_work_is_lowered_by_the_conductor() -> Outcome {
    let (registry, runner, _track, wakes) = global_marked()?;
    // The mark raised with no global work (an end deposited and read by a pass before its
    // deposit raised the mark).
    registry.wake_service();
    assert_eq!(wakes_of(&wakes), 1);
    assert!(!registry.global_work());
    // The conductor finds no work: it lowers the mark.
    assert!(!registry.global_wake_taken());
    assert!(
        !registry
            .global_wake_asked
            .load(core::sync::atomic::Ordering::SeqCst)
    );
    // The next end wakes again, and the conductor takes it.
    end_a_global_job(&registry, &runner)?;
    assert_eq!(wakes_of(&wakes), 2);
    assert!(registry.global_wake_taken());
    Ok(())
}

#[test]
fn boundary_order_is_total() -> Outcome {
    let registry = registry()?;
    let mut track = Track::open(&registry, TrackId::MAIN)?;
    let mut first = interface();
    let mut second = CallSource::interface(2);
    for round in 0..3 {
        for source in [&mut first, &mut second] {
            registry.call(
                source,
                CallRequest::json("demo.set", &format!("{{\"value\":{round}}}")),
            );
        }
        track.step(&registry);
    }
    let calls = registry.calls(TrackId::MAIN);
    assert_eq!(calls.len(), 6);
    let order: Vec<(u64, u32)> = calls.iter().map(|call| (call.tick, call.rank)).collect();
    assert!(order.windows(2).all(|pair| pair[0] < pair[1]), "{order:?}");
    Ok(())
}

#[test]
fn command_status_counts() -> Outcome {
    let mut small = settings();
    small.inbound_capacity = 16;
    let registry = registry_with(&small, host(true), |_| Ok(()))?;
    let _track = Track::open(&registry, TrackId::MAIN)?;
    let mut source = interface();
    for _ in 0..17 {
        registry.call(&mut source, CallRequest::json("demo.set", "{\"value\":1}"));
    }
    let status = called_at_once(&registry, &mut source, "command.status", "{}")?;
    let json: serde_json::Value = serde_json::from_str(&status.to_json(&registry))?;
    assert_eq!(json["result"]["busy_refusals"], "1", "{json}");
    Ok(())
}

#[test]
fn no_hardcoded_text() -> Outcome {
    let registry = registry()?;
    for decl in registry.decls() {
        // A title is a key of text, never a sentence written in the code; the key exists:
        // until the tables of texts (P3b), the keys are the names of the catalogue.
        assert!(
            !decl.title.is_empty()
                && decl.title.bytes().all(|byte| byte.is_ascii_lowercase()
                    || byte.is_ascii_digit()
                    || byte == b'.'
                    || byte == b'_'),
            "{}: {}",
            decl.name,
            decl.title
        );
        assert!(
            registry.find(decl.title).is_some(),
            "{}: the key {} names no text",
            decl.name,
            decl.title
        );
        assert!(!decl.summary.is_empty(), "{}", decl.name);
    }
    Ok(())
}

#[test]
fn greying_follows_reason() -> Outcome {
    let registry = registry_with(&settings(), host(true), |builder| {
        builder.add_set(&PROBE_SET).map(|_| ())
    })?;
    let mut source = interface();
    let listed = called_at_once(&registry, &mut source, COMMAND_LIST, "{\"domain\":\"gi\"}")?;
    let page = listed
        .result_as::<crate::commands::ListResult>()
        .ok_or("a page")?;
    let entry = page
        .commands
        .iter()
        .find(|entry| entry.name == "gi.get")
        .ok_or("listed")?;
    assert!(!entry.available);
    let refused = called_at_once(&registry, &mut source, "gi.get", "{}")?;
    let error = refused.error.as_ref().ok_or("refused")?;
    assert_eq!(
        entry.reason,
        format!(
            "{}{}{}",
            error.code().as_str(),
            t3dd_base::CODE_SEPARATOR,
            error.0
        )
    );
    Ok(())
}

// --- The gaps closed before the review -----------------------------------------------------

#[test]
fn nested_args_are_objects_never_texts() -> Outcome {
    let registry = registry()?;
    let _track = Track::open(&registry, TrackId::MAIN)?;
    let mut source = interface();
    for (name, args) in [
        (CALL_BY_NAME, r#"{"name":"command.list","args":"{}"}"#),
        (
            RUN_BATCH,
            r#"{"steps":[{"name":"command.list","args":"{}"}]}"#,
        ),
    ] {
        let refused = called_at_once(&registry, &mut source, name, args)?;
        assert_eq!(
            refused.error_code(),
            Some(codes::INVALID_ARGUMENTS),
            "{name}"
        );
    }
    let call: serde_json::Value = serde_json::from_slice(&registry.describe(CALL_BY_NAME)?)?;
    assert_eq!(call["input_schema"]["properties"]["args"]["type"], "object");
    let batch: serde_json::Value = serde_json::from_slice(&registry.describe(RUN_BATCH)?)?;
    assert_eq!(
        batch["input_schema"]["properties"]["steps"]["items"]["properties"]["args"]["type"],
        "object"
    );
    Ok(())
}

/// A script of two calls, five steps apart, recorded then given back.
fn recorded_script(
    registry: &Registry,
    track: &mut Track,
    source: &mut CallSource,
) -> Outcome<String> {
    call_on_track(
        registry,
        track,
        source,
        CallRequest::json("demo.set", "{\"value\":3}"),
    )?;
    for _ in 0..5 {
        track.step(registry);
    }
    call_on_track(
        registry,
        track,
        source,
        CallRequest::json("demo.set", "{\"value\":4}"),
    )?;
    exported_script(registry, source)
}

#[test]
fn recorded_script_sleeps_until_its_next_line() -> Outcome {
    let registry = registry()?;
    let runner = held_jobs(&registry);
    let mut track = Track::open(&registry, TrackId::MAIN)?;
    let mut source = interface();
    let script = recorded_script(&registry, &mut track, &mut source)?;
    track.world.value = 0;
    let args = serde_json::json!({"script": script, "timing": "recorded"}).to_string();
    let pending = called_at_once(&registry, &mut source, "script.run", &args)?;
    // Step by step: the first line applied, the value stays 3 for the gap the record
    // kept before the second line.
    let mut values = Vec::new();
    let mut report = None;
    let mut turns = 0;
    let mut answers = KeptAnswers::default();
    for _ in 0..20 {
        turns += runner.run_once(&registry);
        track.step(&registry);
        values.push(track.world.value);
        if let Some(envelope) = answers.take_final(&registry, pending.invocation) {
            report = Some(envelope);
            break;
        }
    }
    // The second line comes at its recorded step: the five steps the record kept between
    // the two lines pass with the value of the first, never sooner.
    let first_three = values
        .iter()
        .position(|value| *value == 3)
        .ok_or("3 first")?;
    let first_four = values
        .iter()
        .position(|value| *value == 4)
        .ok_or("4 at the end")?;
    assert!(first_four - first_three >= 5, "{values:?}");
    assert!(
        values[first_three..first_four]
            .iter()
            .all(|value| *value == 3),
        "{values:?}"
    );
    let report = report.ok_or("a report")?;
    assert_eq!(
        report
            .result_as::<crate::scripts::ScriptReport>()
            .map(|report| report.status.as_str()),
        Some("done"),
        "{report:?}"
    );
    assert_eq!(track.world.value, 4);
    // Woken by an answer or by the step of a line, never a turn for nothing: far fewer
    // turns than the steps it lasted.
    assert!(turns <= 5, "{turns} turns");
    assert_eq!(registry.scripts.open_count(), 0);
    Ok(())
}

#[test]
fn cancelled_script_closes_its_inbox() -> Outcome {
    let registry = registry()?;
    let runner = held_jobs(&registry);
    let mut track = Track::open(&registry, TrackId::MAIN)?;
    let mut source = interface();
    let script = recorded_script(&registry, &mut track, &mut source)?;
    let args = serde_json::json!({"script": script, "timing": "recorded"}).to_string();
    let job = called_at_once(&registry, &mut source, "script.run", &args)?
        .job
        .ok_or("a job")?;
    runner.run_once(&registry);
    assert_eq!(registry.scripts.open_count(), 1);
    assert!(registry.cancel_job(job)?);
    while runner.run_once(&registry) > 0 {}
    track.step(&registry);
    drain(&registry);
    while runner.run_once(&registry) > 0 {}
    assert_eq!(registry.scripts.open_count(), 0);
    assert_eq!(
        registry.job_info(job).map(|info| info.state),
        Some(JobState::Cancelled)
    );
    Ok(())
}

#[test]
fn global_job_end_applied_in_the_service_lot() -> Outcome {
    let registry = registry_with(&settings(), host(true), |builder| {
        builder.add_set(&PROBE_SET).map(|_| ())
    })?;
    let runner = held_jobs(&registry);
    let mut track = Track::open(&registry, TrackId::MAIN)?;
    let mut source = interface();
    let job = called_at_once(&registry, &mut source, "gi.export", "{}")?
        .job
        .ok_or("a job")?;
    runner.run_once(&registry);
    assert_eq!(
        registry.job_info(job).map(|info| info.state),
        Some(JobState::Finishing)
    );
    assert!(!registry.cancel_job(job)?);
    let mut waiting = std::collections::VecDeque::new();
    for value in [4, 9] {
        crate::boundary::apply_global_writes(
            &registry,
            crate::boundary::GlobalInput {
                lent: &mut track.world,
                steps: &mut track.history,
                tick: TickIndex(0),
                waiting: &mut waiting,
                ids: &mut track.commands.ids,
                record: registry.open_global_record().as_mut(),
                budget: None,
            },
        );
        assert_eq!(track.world.value, value);
    }
    let done = drain(&registry);
    assert_eq!(done.len(), 1);
    assert_eq!(done[0].status, Status::Done, "{:?}", done[0]);
    assert_eq!(
        registry.job_info(job).map(|info| info.state),
        Some(JobState::Finished)
    );
    Ok(())
}

#[test]
fn job_list_filters_by_state_and_pages() -> Outcome {
    let mut paged = settings();
    paged.list_limit = 1;
    let registry = registry_with(&paged, host(true), |_| Ok(()))?;
    let _runner = held_jobs(&registry);
    let mut source = interface();
    for _ in 0..2 {
        registry.call(&mut source, CallRequest::json("demo.run", "{}"));
    }
    let list = |args: &str| -> Outcome<crate::commands::JobList> {
        let mut source = interface();
        Ok(called_at_once(&registry, &mut source, "job.list", args)?
            .result_as::<crate::commands::JobList>()
            .cloned()
            .ok_or("a list")?)
    };
    let first = list("{}")?;
    assert_eq!((first.jobs.len(), first.next_cursor), (1, 1));
    let second = list("{\"cursor\":1}")?;
    assert_eq!((second.jobs.len(), second.next_cursor), (1, 0));
    assert_ne!(first.jobs[0].id, second.jobs[0].id);
    assert!(list("{\"state\":\"finished\"}")?.jobs.is_empty());
    assert_eq!(list("{\"state\":\"running\"}")?.jobs.len(), 1);
    Ok(())
}

// --- The corrections of the first review ------------------------------------------------------

/// A drag of test on the document: `phase` and its value.
fn drag(value: i64, phase: &str) -> String {
    format!("{{\"document\":\"0v1\",\"value\":{value},\"phase\":\"{phase}\"}}")
}

#[test]
fn gesture_open_joins_the_edits_of_its_caller() -> Outcome {
    let registry = registry()?;
    let mut track = Track::open(&registry, TrackId::MAIN)?;
    open_doc(&mut track, 0)?;
    let mut source = interface();
    let opened = call_on_track(
        &registry,
        &mut track,
        &mut source,
        CallRequest::json("gesture.open", r#"{"label":"paint","document":"0v1"}"#),
    )?;
    assert_eq!(opened.status, Status::Done, "{opened:?}");
    let id = opened
        .result_as::<crate::commands::GestureList>()
        .map(|list| list.opened)
        .ok_or("a gesture")?;
    // `gesture.list` reads at once what node 1 published: the gesture, its document.
    let listed = called_at_once(&registry, &mut source, "gesture.list", "{}")?;
    let lines = listed
        .result_as::<crate::commands::GestureList>()
        .map(|list| list.gestures.clone())
        .unwrap_or_default();
    assert!(
        lines
            .iter()
            .any(|line| line.starts_with(&format!("{id} 0v1 ")) && line.ends_with("gesture.open")),
        "{lines:?}"
    );
    for value in [1, 2] {
        call_on_track(
            &registry,
            &mut track,
            &mut source,
            CallRequest::json("demo.set_value", &drag(value, "end")),
        )?;
    }
    let steps = |track: &mut Track| track.history.steps(doc()).map(|(steps, _)| steps.len());
    assert_eq!(steps(&mut track), Some(1), "one gesture, one step");
    call_on_track(
        &registry,
        &mut track,
        &mut source,
        CallRequest::json("gesture.close", &format!("{{\"id\":{id}}}")),
    )?;
    call_on_track(
        &registry,
        &mut track,
        &mut source,
        CallRequest::json("demo.set_value", &drag(3, "end")),
    )?;
    assert_eq!(steps(&mut track), Some(2));
    Ok(())
}

#[test]
fn batch_never_holds_a_confirmation_nor_in_atomic_a_step_it_cannot_undo() -> Outcome {
    let registry = registry()?;
    let mut track = Track::open(&registry, TrackId::MAIN)?;
    let mut source = interface();
    for steps in [
        r#"{"steps":[{"name":"confirmation.approve","args":{"token":"1"}}]}"#,
        r#"{"steps":[{"name":"confirmation.reject","args":{"token":"1"}}]}"#,
        r#"{"atomic":true,"steps":[{"name":"demo.set","args":{"value":1}}]}"#,
        r#"{"atomic":true,"steps":[{"name":"demo.remove","args":{}}]}"#,
    ] {
        let refused = call_on_track(
            &registry,
            &mut track,
            &mut source,
            CallRequest::json(RUN_BATCH, steps),
        )?;
        assert_eq!(
            refused.error_code(),
            Some(codes::INVALID_ARGUMENTS),
            "{steps}"
        );
    }
    assert_eq!(track.world.value, 0);
    // Not atomic, a control command is a step.
    let done = call_on_track(
        &registry,
        &mut track,
        &mut source,
        CallRequest::json(
            RUN_BATCH,
            r#"{"steps":[{"name":"demo.set","args":{"value":1}}]}"#,
        ),
    )?;
    assert_eq!(done.status, Status::Done, "{done:?}");
    assert_eq!(track.world.value, 1);
    Ok(())
}

#[test]
fn undo_of_a_gesture_by_its_group() -> Outcome {
    let registry = registry()?;
    let mut track = Track::open(&registry, TrackId::MAIN)?;
    open_doc(&mut track, 0)?;
    let mut source = interface();
    for (value, phase) in [(1, "begin"), (2, "update"), (3, "end")] {
        call_on_track(
            &registry,
            &mut track,
            &mut source,
            CallRequest::json("demo.set_value", &drag(value, phase)),
        )?;
    }
    let group = track
        .history
        .steps(doc())
        .and_then(|(steps, _)| steps.first().map(|step| step.group))
        .ok_or("a step")?;
    let StepGroup::Gesture(gesture) = group else {
        return Err(format!("{group:?}").into());
    };
    let undone = call_on_track(
        &registry,
        &mut track,
        &mut source,
        CallRequest::json(
            "history.undo",
            &format!("{{\"document\":\"0v1\",\"group\":{}}}", gesture.0),
        ),
    )?;
    assert_eq!(undone.status, Status::Done, "{undone:?}");
    assert_eq!(doc_value(&mut track), Some(0));
    Ok(())
}

#[test]
fn history_and_calls_read_by_pages() -> Outcome {
    let registry = registry()?;
    let mut track = Track::open(&registry, TrackId::MAIN)?;
    open_doc(&mut track, 0)?;
    let mut source = interface();
    for value in 1..=3 {
        call_on_track(
            &registry,
            &mut track,
            &mut source,
            CallRequest::json("demo.set_value", &drag(value, "end")),
        )?;
    }
    let page = |track: &mut Track, source: &mut CallSource, args: &str| {
        call_on_track(
            &registry,
            track,
            source,
            CallRequest::json("history.list", args),
        )
        .ok()
        .and_then(|envelope| {
            envelope
                .result_as::<crate::commands::HistoryPage>()
                .cloned()
        })
    };
    let first = page(&mut track, &mut source, r#"{"document":"0v1","limit":2}"#).ok_or("a page")?;
    assert_eq!((first.steps.len(), first.next_cursor), (2, 2));
    let rest = page(
        &mut track,
        &mut source,
        &format!(
            "{{\"document\":\"0v1\",\"limit\":2,\"cursor\":{}}}",
            first.next_cursor
        ),
    )
    .ok_or("a page")?;
    assert_eq!((rest.steps.len(), rest.next_cursor), (1, 0));
    assert_ne!(first.steps[0].step, rest.steps[0].step);
    // The record of the calls, a page at a time, read in place.
    let calls = |source: &mut CallSource, args: &str| -> Outcome<crate::commands::CallList> {
        Ok(
            called_at_once(&registry, source, "session.list_calls", args)?
                .result_as::<crate::commands::CallList>()
                .cloned()
                .ok_or("a page")?,
        )
    };
    let first = calls(&mut source, r#"{"limit":2}"#)?;
    assert_eq!(first.calls.len(), 2);
    let rest = calls(&mut source, &format!("{{\"from\":{}}}", first.next))?;
    assert!(!rest.calls.is_empty());
    assert_ne!(first.calls[0].invocation, rest.calls[0].invocation);
    assert_eq!(rest.missed, 0);
    // Every page of one call, each from the `next` of the one before: no call missing,
    // none twice.
    let mut paged = Vec::new();
    let mut from = 0;
    loop {
        let page = calls(&mut source, &format!("{{\"from\":{from},\"limit\":1}}"))?;
        if page.calls.is_empty() {
            break;
        }
        paged.extend(page.calls.into_iter().map(|call| call.invocation));
        from = page.next;
    }
    let all: Vec<String> = registry
        .calls(TrackId::MAIN)
        .iter()
        .map(|call| call.invocation().to_string())
        .collect();
    assert_eq!(paged, all);
    Ok(())
}

#[test]
fn write_resumed_emitted() -> Outcome {
    let storage = Arc::new(MemoryStorage::new());
    let registry = registry_on(&storage)?;
    let runner = held_jobs(&registry);
    let (resumed, _, mut sorter) =
        subscribed(&registry, SourceId::live(1), ["persist.write_resumed"])?;
    let mut track = Track::open(&registry, TrackId::MAIN)?;
    let file = StoragePath::parse("project:a.toml").ok_or("a path")?;
    for (bytes, cut) in [
        (&b"a1"[..], None),
        (&b"a2"[..], Some(crate::persist::CutPoint::AfterRecord)),
    ] {
        crate::persist::replace_files(
            &mut crate::persist::StorageCalls::immediate(&*storage),
            &[crate::persist::FileWrite { path: &file, bytes }],
            &crate::persist::PersistOptions {
                sync: crate::settings::PersistSync::Full,
                backups_kept: 5,
                keeps_copies: true,
                cut,
            },
        )?;
    }
    let mut source = interface();
    let pending = called_at_once(&registry, &mut source, "persist.pending.resume", "{}")?;
    let answer = run_until_answered(&registry, &runner, &mut track, pending.invocation, 8);
    assert_eq!(answer.map(|answer| answer.status), Some(Status::Done));
    registry.sort_events(&mut sorter);
    assert_eq!(registry.read_events(&resumed, 0, 16).events.len(), 1);
    assert_eq!(storage.read(&file).map_err(|error| error.cause)?, b"a2");
    Ok(())
}

/// A step that resumes an interrupted write, then asks another operation: run again when that
/// one answers later, it says the resume once.
#[test]
fn write_resumed_said_once_by_a_step_run_again() -> Outcome {
    use crate::persist::{
        CutPoint, FileWrite, PersistOptions, StorageCalls, StorageLog, StorageWake, replace_files,
    };
    let storage = Arc::new(MemoryStorage::new());
    let registry = registry_on(&storage)?;
    let (resumed, _, mut sorter) =
        subscribed(&registry, SourceId::live(1), ["persist.write_resumed"])?;
    let file = StoragePath::parse("project:a.toml").ok_or("a path")?;
    replace_files(
        &mut StorageCalls::immediate(&*storage),
        &[FileWrite {
            path: &file,
            bytes: b"a1",
        }],
        &PersistOptions {
            sync: crate::settings::PersistSync::Full,
            backups_kept: 5,
            keeps_copies: true,
            cut: Some(CutPoint::AfterRecord),
        },
    )?;
    storage.answer_later(true);
    let mut log = StorageLog::new(StorageWake::NOBODY);
    let mut warnings = crate::envelope::Warnings::default();
    let mut runs_past = 0;
    loop {
        log.rewind();
        let mut site = crate::context::CallSite::plain(
            &registry,
            TrackId::MAIN,
            TickIndex(0),
            &mut warnings,
            crate::ids::InvocationId::NONE,
            crate::endpoint::Grants::NONE,
        );
        site.files = Some(&mut log);
        let mut ctx = crate::PersistCtx { site, world: None };
        let run = ctx.replace_file(&file, b"a2").and_then(|_| {
            runs_past += 1;
            ctx.files()?.exists(&file).map_err(crate::persist::io)
        });
        if !log.is_waiting() {
            assert!(run?);
            break;
        }
        storage.release();
    }
    assert_eq!(runs_past, 2, "the step runs again past its write");
    registry.sort_events(&mut sorter);
    assert_eq!(registry.read_events(&resumed, 0, 16).events.len(), 1);
    Ok(())
}

#[test]
fn history_max_bytes_bounds_each_history() -> Outcome {
    let mut small = settings();
    small.history_max_bytes = 32;
    let registry = registry_past_bounds(&small, host(true), |_| Ok(()))?;
    let mut track = Track::open(&registry, TrackId::MAIN)?;
    open_doc(&mut track, 0)?;
    let mut source = interface();
    for value in 1..=4 {
        call_on_track(
            &registry,
            &mut track,
            &mut source,
            CallRequest::json("demo.set_value", &drag(value, "end")),
        )?;
    }
    // Steps of 16 bytes under a bound of 32: the two newest stay.
    assert_eq!(
        track.history.steps(doc()).map(|(steps, _)| steps.len()),
        Some(2)
    );
    Ok(())
}

/// A script given whole: a call refused when it runs, then a call that applies.
fn failing_then_setting() -> String {
    script_text(&[
        r#"{"call":"history.undo","args":{"document":"9v9"}}"#,
        r#"{"call":"demo.set","args":{"value":1}}"#,
    ])
}

#[test]
fn script_stop_on_error_follows_its_setting() -> Outcome {
    for (stop, status, value) in [(true, "stopped", 0), (false, "done", 1)] {
        let mut values = settings();
        values.script_stop_on_error = stop;
        let registry = registry_with(&values, host(true), |_| Ok(()))?;
        let runner = held_jobs(&registry);
        let mut track = Track::open(&registry, TrackId::MAIN)?;
        let mut source = interface();
        let report = run_script_asap(
            &registry,
            &runner,
            &mut track,
            &mut source,
            &failing_then_setting(),
            16,
        )?;
        assert_eq!(
            report
                .result_as::<crate::scripts::ScriptReport>()
                .map(|report| report.status.as_str()),
            Some(status),
            "{report:?}"
        );
        assert_eq!(track.world.value, value);
    }
    Ok(())
}

#[test]
fn event_wait_bounded_by_its_setting() -> Outcome {
    let mut values = settings();
    values.event_read_wait_max_ms = 0;
    let registry = registry_with(&values, host(true), |_| Ok(()))?;
    let mut source = interface();
    // A wait bounded to nothing answers at once, never left pending.
    let read = called_at_once(
        &registry,
        &mut source,
        EVENT_READ,
        r#"{"topics":["job.finished"],"wait_ms":1000}"#,
    )?;
    assert_eq!(read.status, Status::Done, "{read:?}");
    assert!(source.waits.is_empty());
    Ok(())
}

#[test]
fn script_read_from_a_path_keeps_the_scopes_of_its_caller() -> Outcome {
    let storage = Arc::new(MemoryStorage::new());
    let registry = registry_on(&storage)?;
    let runner = held_jobs(&registry);
    let mut track = Track::open(&registry, TrackId::MAIN)?;
    let path = StoragePath::parse("project:replay.jsonl").ok_or("a path")?;
    storage
        .write(
            &path,
            script_text(&[r#"{"call":"demo.set","args":{"value":1}}"#]).as_bytes(),
        )
        .map_err(|error| error.cause)?;
    // A caller granted `persist` only: the line of `control` is refused, never replayed.
    let mut writer = CallSource::new(
        5,
        CallOrigin::Link,
        Grants::NONE.grant(Effect::Persist),
        (AuthorKind::Agent, 1),
        false,
    );
    let pending = called_at_once(
        &registry,
        &mut writer,
        "script.run",
        r#"{"path":"project:replay.jsonl"}"#,
    )?;
    assert_eq!(pending.status, Status::Pending, "{pending:?}");
    let refused = run_until_answered(&registry, &runner, &mut track, pending.invocation, 8);
    assert_eq!(
        refused.and_then(|answer| answer.error_code()),
        Some(codes::PERMISSION_DENIED)
    );
    assert_eq!(track.world.value, 0);
    // A person granted every class replays it.
    let mut person = interface();
    let pending = called_at_once(
        &registry,
        &mut person,
        "script.run",
        r#"{"path":"project:replay.jsonl"}"#,
    )?;
    let done = run_until_answered(&registry, &runner, &mut track, pending.invocation, 16);
    assert_eq!(done.map(|answer| answer.status), Some(Status::Done));
    assert_eq!(track.world.value, 1);
    Ok(())
}

#[test]
fn no_record_of_a_track_at_a_capacity_of_zero() -> Outcome {
    let mut none = settings();
    none.session_calls_capacity = crate::settings::bounds::SESSION_CALLS_CAPACITY_LEAST;
    let registry = registry_with(&none, host(true), |_| Ok(()))?;
    let mut track = Track::open(&registry, TrackId::MAIN)?;
    // No ring: nothing is made for a record that keeps nothing.
    assert!(track.commands.record.is_none());
    let mut source = interface();
    call_on_track(
        &registry,
        &mut track,
        &mut source,
        CallRequest::json("demo.set", "{\"value\":1}"),
    )?;
    track.step(&registry);
    assert_eq!(track.world.value, 1, "the call applied");
    assert!(registry.calls(TrackId::MAIN).is_empty());
    let listed = called_at_once(&registry, &mut source, "session.list_calls", "{}")?
        .result_as::<crate::commands::CallList>()
        .map(|list| list.calls.len())
        .ok_or("a list")?;
    assert_eq!(listed, 0);
    let exported = exported_with(&registry, &mut source, "{}")?;
    let script = crate::record::Script::parse(&exported.script)?;
    assert!(
        script
            .lines
            .iter()
            .all(|line| !matches!(line, crate::record::ScriptLine::Call(_))),
        "{}",
        exported.script
    );
    assert_eq!(exported.lost_calls, 0);
    Ok(())
}

#[test]
fn export_starts_at_its_first_call_and_says_what_the_ring_lost() -> Outcome {
    let mut small = settings();
    small.session_calls_capacity = 2;
    let registry = registry_with(&small, host(true), |_| Ok(()))?;
    let mut track = Track::open(&registry, TrackId::MAIN)?;
    let mut source = interface();
    for value in 1..=4 {
        call_on_track(
            &registry,
            &mut track,
            &mut source,
            CallRequest::json("demo.set", &format!("{{\"value\":{value}}}")),
        )?;
        track.step(&registry);
    }
    let from = registry
        .calls(TrackId::MAIN)
        .last()
        .map(|call| call.tick)
        .ok_or("a call")?;
    let exported = exported_with(&registry, &mut source, &format!("{{\"from\":{from}}}"))?;
    // The ring of two calls lost the first two, older than the step asked: none in range.
    assert_eq!(exported.lost_calls, 0);
    let whole = exported_with(&registry, &mut source, "{}")?;
    // From the start, they are in range: said, never silent.
    assert_eq!(whole.lost_calls, 2);
    let script = crate::record::Script::parse(&exported.script)?;
    let ticks: Vec<Option<u64>> = script
        .lines
        .iter()
        .filter_map(|line| match line {
            crate::record::ScriptLine::Call(call) => Some(call.tick),
            crate::record::ScriptLine::Checkpoint(_) | crate::record::ScriptLine::JobEnd(_) => None,
        })
        .collect();
    // Its steps count from the first call it exports.
    assert_eq!(ticks, [Some(0)]);
    Ok(())
}

#[test]
fn script_report_keeps_a_bounded_number_of_lines() -> Outcome {
    let mut small = settings();
    small.list_limit_max = 1;
    let registry = registry_with(&small, host(true), |_| Ok(()))?;
    let runner = held_jobs(&registry);
    let mut track = Track::open(&registry, TrackId::MAIN)?;
    let mut source = interface();
    let script = &script_text(&[
        r#"{"call":"demo.set","args":{"value":1}}"#,
        r#"{"call":"demo.set","args":{"value":2}}"#,
    ]);
    let report = run_script_asap(&registry, &runner, &mut track, &mut source, script, 16)?;
    let lines = report
        .result_as::<crate::scripts::ScriptReport>()
        .ok_or("the report")?;
    assert_eq!(
        (lines.lines.len(), lines.lines_dropped),
        (1, 1),
        "{report:?}"
    );
    assert_eq!(track.world.value, 2);
    Ok(())
}

static DESTRUCTIVE_SET: CommandDecl = CommandDecl::new(
    "gi.set",
    "Set a value, said destructive.",
    desc!(ValueArgs),
    desc!(ValueResult),
    Entry::Control(demo_set),
)
.examples(&[Example {
    args: "{\"value\":1}",
    result: None,
}])
.plan(plan)
.destructive();

static DESTRUCTIVE_SET_OF: CommandSet = CommandSet {
    module: Some(ModuleName("gi")),
    commands: &[&DESTRUCTIVE_SET],
    topics: &[],
};

/// An observation said destructive: refused, as no observation is (`docs/specs/P1-coeur-du-moteur/007-commandes-et-pilotage/006-commandes-securite.md` §3.9.2), even one that keeps a state of its connection.
static DESTRUCTIVE_READ: CommandDecl = CommandDecl {
    destructive: true,
    connection_state: true,
    ..CommandDecl::new(
        "gi.get",
        "Read a value, said destructive.",
        desc!(crate::commands::NoArgs),
        desc!(crate::commands::NoResult),
        Entry::Observe(demo_get),
    )
    .examples(ONE)
};

/// A control said to keep a state of its connection: refused, the mark is an observation's
/// (`docs/specs/P1-coeur-du-moteur/007-commandes-et-pilotage/005-commandes-la-porte-unique-et-l-enveloppe.md` §3.7.3).
static CONTROL_OF_CONNECTION: CommandDecl = CommandDecl {
    connection_state: true,
    ..CommandDecl::new(
        "gi.set",
        "Set a value, said a state of its connection.",
        desc!(ValueArgs),
        desc!(ValueResult),
        Entry::Control(demo_set),
    )
    .examples(&[Example {
        args: "{\"value\":1}",
        result: None,
    }])
    .plan(plan)
};

/// A control said to take several boundaries: refused, the mark is an edit's (`docs/specs/P1-coeur-du-moteur/007-commandes-et-pilotage/005-commandes-la-porte-unique-et-l-enveloppe.md`
/// §3.7.2).
static CONTROL_OF_SEVERAL_BOUNDARIES: CommandDecl = CommandDecl::new(
    "gi.set",
    "Set a value, said to take several boundaries.",
    desc!(ValueArgs),
    desc!(ValueResult),
    Entry::Control(demo_set),
)
.examples(&[Example {
    args: "{\"value\":1}",
    result: None,
}])
.plan(plan)
.takes_several_boundaries(true);

/// An edit that does not say whether it takes several boundaries: refused, the saying has no
/// default (`005-commandes-la-porte-unique-et-l-enveloppe.md` §3.7.2).
static EDIT_UNSAID: CommandDecl = CommandDecl::new(
    "gi.set",
    "Set a value, without saying whether it takes several boundaries.",
    desc!(EditArgs),
    desc!(ValueResult),
    Entry::Edit(demo_edit),
)
.examples(ONE)
.plan(plan)
.undo(crate::decl::UndoKind::Step);

/// The marks of what a command does stand in their class: an observation is never destructive
/// (`docs/specs/P1-coeur-du-moteur/007-commandes-et-pilotage/006-commandes-securite.md` §3.9.2); elsewhere, the refusal of `destructive` off an
/// external command by `check_decl` stays until the lot `commandes-destruction-annulable`
/// (docs/specs/P1-coeur-du-moteur/007-commandes-et-pilotage/006-commandes-securite.md §3.9.2); `connection_state` stands on an observation alone; several boundaries
/// on an edit alone, and every edit says it.
#[test]
fn the_marks_of_what_a_command_does_stand_in_their_class() {
    static DESTRUCTIVE_READ_OF: CommandSet = gi_set(&[&DESTRUCTIVE_READ], &[]);
    static CONTROL_OF_CONNECTION_OF: CommandSet = gi_set(&[&CONTROL_OF_CONNECTION], &[]);
    static CONTROL_OF_SEVERAL_BOUNDARIES_OF: CommandSet =
        gi_set(&[&CONTROL_OF_SEVERAL_BOUNDARIES], &[]);
    static EDIT_UNSAID_OF: CommandSet = gi_set(&[&EDIT_UNSAID], &[]);
    for (set, said) in [
        (&DESTRUCTIVE_SET_OF, "destructive"),
        (&DESTRUCTIVE_READ_OF, "destructive"),
        (&CONTROL_OF_CONNECTION_OF, "state of its connection"),
        (
            &CONTROL_OF_SEVERAL_BOUNDARIES_OF,
            "only an edit command says whether",
        ),
        (
            &EDIT_UNSAID_OF,
            "an edit says whether it takes several boundaries",
        ),
    ] {
        let name = set.commands[0].name;
        let refused = registry_with(&settings(), host(true), |builder| {
            builder.add_set(set).map(|_| ())
        })
        .err()
        .unwrap_or_else(|| panic!("{name} admitted"));
        assert_eq!(refused.code(), codes::DECLARATION_INVALID, "{name}");
        let text = refused.to_string();
        assert!(text.contains(said), "{name}: {text}");
    }
}

/// A background job of class `effect`, its end applied at the boundary.
const fn applied_job(effect: Effect) -> CommandDecl {
    CommandDecl::new(
        "gi.run",
        "Make a value in a job, applied at a boundary.",
        desc!(crate::commands::NoArgs),
        desc!(ValueResult),
        Entry::Background {
            effect,
            run: probe_run,
        },
    )
    .examples(ONE)
    .plan(plan)
    .job(JobPriority::Background, Resumable::None)
    .applied_at_boundary(probe_apply)
}

static APPLIED_CONTROL: CommandDecl = applied_job(Effect::Control);
static APPLIED_EXTERNAL: CommandDecl = applied_job(Effect::External);
static APPLIED_EDIT: CommandDecl = applied_job(Effect::Edit);
static APPLIED_PERSIST: CommandDecl = applied_job(Effect::Persist);
static APPLIED_DESTROY: CommandDecl = applied_job(Effect::Destroy);
static APPLIED_CONTROL_SET: CommandSet = gi_set(&[&APPLIED_CONTROL], &[]);
static APPLIED_EXTERNAL_SET: CommandSet = gi_set(&[&APPLIED_EXTERNAL], &[]);
static APPLIED_EDIT_SET: CommandSet = gi_set(&[&APPLIED_EDIT], &[]);
static APPLIED_PERSIST_SET: CommandSet = gi_set(&[&APPLIED_PERSIST], &[]);
static APPLIED_DESTROY_SET: CommandSet = gi_set(&[&APPLIED_DESTROY], &[]);

/// A set of the module `gi` holding `commands` and `topics`.
const fn gi_set(
    commands: &'static [&'static CommandDecl],
    topics: &'static [&'static crate::decl::TopicDecl],
) -> CommandSet {
    CommandSet {
        module: Some(ModuleName("gi")),
        commands,
        topics,
    }
}

/// Checks that a registry given `set` is built when `accepted`, refused as an invalid
/// declaration otherwise; `label` names the set when it fails.
fn assert_set_accepted(set: &'static CommandSet, accepted: bool, label: &dyn core::fmt::Debug) {
    let answer = registry_with(&settings(), host(true), |builder| {
        builder.add_set(set).map(|_| ())
    });
    assert_eq!(
        answer.err().map(|error| error.code()),
        (!accepted).then_some(codes::DECLARATION_INVALID),
        "{label:?}"
    );
}

#[test]
fn end_applied_at_boundary_belongs_to_a_job_that_changes_a_document() {
    for (set, accepted) in [
        (&APPLIED_CONTROL_SET, false),
        (&APPLIED_EXTERNAL_SET, false),
        (&APPLIED_EDIT_SET, true),
        (&APPLIED_PERSIST_SET, true),
        (&APPLIED_DESTROY_SET, true),
    ] {
        assert_set_accepted(
            set,
            accepted,
            &set.commands.first().map(|decl| decl.effect()),
        );
    }
}

/// A topic of the module `gi`, its summary given.
const fn gi_topic(summary: &'static str) -> crate::decl::TopicDecl {
    crate::decl::TopicDecl {
        name: "gi.stepped",
        summary,
        payload: desc!(ValueResult),
    }
}

static GI_STEPPED: crate::decl::TopicDecl = gi_topic("A value stepped.");
static GI_TOPICS: CommandSet = gi_set(&[], &[&GI_STEPPED]);
static GI_TOPIC_TWICE: CommandSet = gi_set(&[], &[&GI_STEPPED, &GI_STEPPED]);

#[test]
fn topic_is_declared_once_among_the_sets() {
    let twice_in_two_sets = registry_with(&settings(), host(true), |builder| {
        builder.add_set(&GI_TOPICS)?;
        builder.add_set(&GI_TOPICS).map(|_| ())
    });
    assert_eq!(
        twice_in_two_sets.err().map(|error| error.code()),
        Some(codes::NAME_DUPLICATE)
    );
    let twice_in_one_set = registry_with(&settings(), host(true), |builder| {
        builder.add_set(&GI_TOPIC_TWICE).map(|_| ())
    });
    assert_eq!(
        twice_in_one_set.err().map(|error| error.code()),
        Some(codes::NAME_DUPLICATE)
    );
    let once = registry_with(&settings(), host(true), |builder| {
        builder.add_set(&GI_TOPICS).map(|_| ())
    });
    assert!(once.is_ok());
}

/// A summary longer than any bound of a summary the catalogue would hold.
const WORDY: &str = "A value stepped, said at such length that the line goes on past the bound of a \
                     summary, which an agent reads in the compact index of the catalogue.";
static GI_SILENT: crate::decl::TopicDecl = gi_topic("");
static GI_WORDY: crate::decl::TopicDecl = gi_topic(WORDY);
static GI_SILENT_SET: CommandSet = gi_set(&[], &[&GI_SILENT]);
static GI_WORDY_SET: CommandSet = gi_set(&[], &[&GI_WORDY]);

#[test]
fn topic_summary_is_one_line_within_its_bound() {
    assert!(WORDY.chars().count() > crate::grammar::SUMMARY_MAX_CHARS);
    for set in [&GI_SILENT_SET, &GI_WORDY_SET] {
        let answer = registry_with(&settings(), host(true), |builder| {
            builder.add_set(set).map(|_| ())
        });
        assert_eq!(
            answer.err().map(|error| error.code()),
            Some(codes::DECLARATION_INVALID)
        );
    }
}

/// Switches the module `demo` on: what a command of modules does, for a script of test.
fn debug_switch(
    _raw: &dyn Reflect,
    out: &mut dyn Reflect,
    ctx: &mut ControlCtx<'_>,
) -> HandlerResult {
    ctx.registry().set_module_on("demo", true);
    value_as_mut::<ValueResult>(out)
        .ok_or_else(crate::gate::internal)?
        .value = 1;
    Ok(Applied::Done)
}

static DEBUG_SWITCH: CommandDecl = CommandDecl::new(
    "debug.set",
    "Switch the module of test on.",
    desc!(ValueArgs),
    desc!(ValueResult),
    Entry::Control(debug_switch),
)
.examples(&[Example {
    args: "{\"value\":1}",
    result: None,
}])
.plan(plan);

static DEBUG_SET_OF: CommandSet = CommandSet {
    module: Some(ModuleName("debug")),
    commands: &[&DEBUG_SWITCH],
    topics: &[],
};

#[test]
fn script_switching_a_module_on_then_calling_it_runs() -> Outcome {
    let registry = registry_with(&settings(), host(true), |builder| {
        builder.add_set(&DEBUG_SET_OF).map(|_| ())
    })?;
    let runner = held_jobs(&registry);
    let mut track = Track::open(&registry, TrackId::MAIN)?;
    assert!(registry.set_module_on("demo", false));
    let script = &script_text(&[
        r#"{"call":"debug.set","args":{"value":1}}"#,
        r#"{"call":"demo.set","args":{"value":5}}"#,
    ]);
    let mut source = interface();
    // Before it runs, a line is checked for its class and `admin` only: the module it
    // switches on is off now, and that is not a refusal.
    let report = run_script_asap(&registry, &runner, &mut track, &mut source, script, 16)?;
    assert_eq!(
        report
            .result_as::<crate::scripts::ScriptReport>()
            .map(|report| report.status.as_str()),
        Some("done"),
        "{report:?}"
    );
    assert_eq!(track.world.value, 5);
    Ok(())
}

#[test]
fn end_of_a_gesture_command_closes_it_beside_an_explicit_gesture() -> Outcome {
    let registry = registry()?;
    let (closed, mut sorter, mut track) = subscribed_rig(&registry, ["gesture.closed"])?;
    let mut source = interface();
    // A drag begins (its own gesture), then the caller opens an explicit one.
    call_on_track(
        &registry,
        &mut track,
        &mut source,
        CallRequest::json("demo.set_value", &drag(1, "begin")),
    )?;
    call_on_track(
        &registry,
        &mut track,
        &mut source,
        CallRequest::json("gesture.open", r#"{"label":"paint"}"#),
    )?;
    assert_eq!(track.commands.gestures.open.len(), 2);
    // The drag ends: its edit joins the explicit gesture, and its own gesture closes, said.
    call_on_track(
        &registry,
        &mut track,
        &mut source,
        CallRequest::json("demo.set_value", &drag(2, "end")),
    )?;
    assert_eq!(track.commands.gestures.open.len(), 1);
    assert!(track.commands.gestures.open[0].explicit);
    registry.sort_events(&mut sorter);
    let said = registry.read_events(&closed, 0, 16).events;
    assert_eq!(said.len(), 1, "{said:?}");
    assert_eq!(said[0].payload[1], crate::boundary::GESTURE_CLOSED);
    Ok(())
}

// --- The groups of the history ---------------------------------------------------------------

/// The value of the test document `document` of `track`.
fn value_of(track: &mut Track, document: DocumentId) -> Option<i64> {
    let documents = track.world.resource::<OpenDocuments>()?;
    documents
        .get_mut(document)?
        .as_any_mut()
        .downcast_mut::<TestDocument>()
        .map(|test| test.value)
}

#[test]
fn group_undo_resumed_after_its_first_document_ends_the_one_cut() -> Outcome {
    let registry = registry()?;
    let mut track = Track::open(&registry, TrackId::MAIN)?;
    open_doc(&mut track, 10)?;
    let second = DocumentId::from_raw(handle_at(1));
    track
        .world
        .resource::<OpenDocuments>()
        .ok_or("documents")?
        .open(
            second,
            Box::new(TestDocument {
                value: 20,
                revision: 0,
            }),
        );
    // One batch on both: a quick step on the first; on the second, after a step of its own,
    // one undone in two slices.
    let number = registry
        .counters
        .groups
        .fetch_add(1, core::sync::atomic::Ordering::Relaxed)
        + 1;
    let batch = StepScope {
        group: StepGroup::Batch(crate::ids::BatchId(number)),
        ..super::history::scope(2, StepGroup::Call)
    };
    track.history.record(
        &batch,
        doc(),
        Box::new(SetValue {
            before: 0,
            after: 10,
        }),
    )?;
    track.history.record(
        &super::history::scope(1, StepGroup::Call),
        second,
        Box::new(SetValue {
            before: 0,
            after: 4,
        }),
    )?;
    track.history.record(
        &batch,
        second,
        Box::new(SlowSet {
            before: 4,
            after: 20,
        }),
    )?;
    let mut source = interface();
    let CallTicket::Queued(invocation) = registry.call(
        &mut source,
        CallRequest::json(
            "history.undo",
            &format!("{{\"document\":\"0v1\",\"group\":{number}}}"),
        ),
    ) else {
        return Err("queued".into());
    };
    track.step(&registry);
    // The first document undone, the second cut: no answer yet.
    assert_eq!(value_of(&mut track, doc()), Some(0));
    assert_eq!(value_of(&mut track, second), Some(12));
    assert!(track.history.is_sliced(second));
    assert!(drain(&registry).is_empty());
    // Nothing is taken from a document whose undo is cut, whatever the share.
    let mut trimmed = Vec::new();
    track.history.trim_to(0, &mut trimmed);
    assert_eq!(
        track.history.steps(second).map(|(steps, _)| steps.len()),
        Some(2)
    );
    // Resumed, the call finds its group in the second document, though the one it names
    // holds it applied no more, and ends it.
    track.step(&registry);
    let answer = KeptAnswers::default()
        .take(&registry, invocation)
        .ok_or("answered")?;
    assert_eq!(answer.status, Status::Done, "{answer:?}");
    assert_eq!(value_of(&mut track, second), Some(4));
    assert!(!track.history.is_sliced(second));
    Ok(())
}

#[test]
fn one_group_number_names_one_group_batch_or_gesture() -> Outcome {
    let registry = registry()?;
    let mut track = Track::open(&registry, TrackId::MAIN)?;
    open_doc(&mut track, 0)?;
    let mut source = interface();
    // A batch, then a gesture: their numbers come from one counter.
    let batch = call_on_track(
        &registry,
        &mut track,
        &mut source,
        CallRequest::json(
            RUN_BATCH,
            r#"{"steps":[{"name":"demo.set_value","args":{"document":"0v1","value":5}}]}"#,
        ),
    )?;
    let batch = batch
        .result_as::<crate::batch::BatchResult>()
        .map(|result| result.group)
        .ok_or("a batch")?;
    for (value, phase) in [(6, "begin"), (7, "end")] {
        call_on_track(
            &registry,
            &mut track,
            &mut source,
            CallRequest::json("demo.set_value", &drag(value, phase)),
        )?;
    }
    let groups: Vec<StepGroup> = track
        .history
        .steps(doc())
        .map(|(steps, _)| steps.iter().map(|step| step.group).collect())
        .unwrap_or_default();
    let [StepGroup::Batch(first), StepGroup::Gesture(gesture)] = groups[..] else {
        return Err(format!("{groups:?}").into());
    };
    assert_eq!(first.0, batch);
    assert_ne!(gesture.0, batch, "one number, one group");
    // `{"group": n}` of the gesture undoes the gesture alone.
    let undone = call_on_track(
        &registry,
        &mut track,
        &mut source,
        CallRequest::json(
            "history.undo",
            &format!("{{\"document\":\"0v1\",\"group\":{}}}", gesture.0),
        ),
    )?;
    assert_eq!(undone.status, Status::Done, "{undone:?}");
    assert_eq!(doc_value(&mut track), Some(5));
    assert_eq!(
        track.history.steps(doc()).map(|(_, applied)| applied),
        Some(1)
    );
    Ok(())
}

#[test]
fn checkpoint_resume_on_a_slow_storage_starts_one_job_and_answers_once() -> Outcome {
    let storage = Arc::new(MemoryStorage::new());
    let registry = registry_on(&storage)?;
    let runner = held_jobs(&registry);
    let mut source = interface();
    let started = called_at_once(&registry, &mut source, "demo.run", "{}")?;
    let job = started.job.ok_or("a job")?;
    runner.run_once(&registry);
    registry.cancel_job(job)?;
    while runner.run_once(&registry) > 0 {}
    let _ = drain(&registry);
    let checkpoints = registry.checkpoints(&mut crate::persist::StorageCalls::immediate(
        registry.storage(),
    ))?;
    let path = checkpoints
        .first()
        .ok_or("a checkpoint")?
        .path
        .relative
        .clone();
    let render = registry.find("demo.run").ok_or("demo.run")?.0;
    let renders = |registry: &Registry| {
        registry
            .jobs
            .listed()
            .filter_map(|id| registry.job_info(id))
            .filter(|info| info.command == render)
            .count()
    };
    let before = renders(&registry);
    // Every operation of storage answers later: the call runs again after each answer.
    storage.answer_later(true);
    let asked = called_at_once(
        &registry,
        &mut source,
        "job.resume",
        &format!("{{\"id\":\"{path}\"}}"),
    )?;
    assert_eq!(asked.status, Status::Pending, "{asked:?}");
    let mut answers = Vec::new();
    for _ in 0..64 {
        let ran = runner.run_once(&registry);
        let released = storage.release();
        let woken = registry.service_storage();
        answers.extend(drain(&registry));
        if ran == 0 && released == 0 && woken == 0 {
            break;
        }
    }
    storage.answer_later(false);
    while runner.run_once(&registry) > 0 {
        registry.service_storage();
    }
    answers.extend(drain(&registry));
    // One job started from the checkpoint, one final answer to its caller.
    assert_eq!(renders(&registry), before + 1);
    let finals = answers
        .iter()
        .filter(|answer| answer.status != Status::Pending)
        .count();
    assert_eq!(finals, 1, "{answers:?}");
    Ok(())
}

#[test]
fn batch_refuses_a_command_played_at_once() -> Outcome {
    let registry = registry()?;
    let mut track = Track::open(&registry, TrackId::MAIN)?;
    let mut source = interface();
    let refused = call_on_track(
        &registry,
        &mut track,
        &mut source,
        CallRequest::json(
            RUN_BATCH,
            r#"{"steps":[{"name":"job.status","args":{"id":"0v1"}}]}"#,
        ),
    )?;
    assert_eq!(
        refused.error_code(),
        Some(codes::INVALID_ARGUMENTS),
        "{refused:?}"
    );
    Ok(())
}

/// The phase of a gesture, its variants in another order.
#[crate::command_args]
#[reflect(name = "gi.shuffled_phase", default)]
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub enum ShuffledPhase {
    /// Feeds it.
    #[default]
    Update,
    /// Opens it.
    Begin,
    /// Closes it.
    End,
}

/// An edit whose phase of gesture is a choice in another order.
#[crate::command_args]
#[reflect(name = "gi.shuffled_edit_args", default)]
#[derive(Clone, Debug, Default, PartialEq)]
pub struct ShuffledEditArgs {
    /// The document.
    pub document: String,
    /// The phase of the gesture.
    pub phase: ShuffledPhase,
}

/// An edit whose phase of gesture is a number.
#[crate::command_args]
#[reflect(name = "gi.counted_edit_args", default)]
#[derive(Clone, Debug, Default, PartialEq)]
pub struct CountedEditArgs {
    /// The document.
    pub document: String,
    /// The phase of the gesture.
    pub phase: u32,
}

/// A gesture command of the module `gi`, its arguments given.
const fn gi_gesture(args: &'static t3dd_reflect::TypeDesc) -> CommandDecl {
    CommandDecl::new(
        "gi.set",
        "Set a value, by a gesture.",
        args,
        desc!(ValueResult),
        Entry::Edit(demo_edit),
    )
    .examples(ONE)
    .plan(plan)
    .gesture("drag")
    .undo(crate::decl::UndoKind::Step)
    .takes_several_boundaries(false)
}

static GI_SHUFFLED: CommandDecl = gi_gesture(desc!(ShuffledEditArgs));
static GI_COUNTED: CommandDecl = gi_gesture(desc!(CountedEditArgs));
static GI_IN_ORDER: CommandDecl = gi_gesture(desc!(EditArgs));
static GI_SHUFFLED_SET: CommandSet = gi_set(&[&GI_SHUFFLED], &[]);
static GI_COUNTED_SET: CommandSet = gi_set(&[&GI_COUNTED], &[]);
static GI_IN_ORDER_SET: CommandSet = gi_set(&[&GI_IN_ORDER], &[]);

#[test]
fn gesture_phase_is_begin_update_end_in_order() {
    for (set, accepted) in [
        (&GI_SHUFFLED_SET, false),
        (&GI_COUNTED_SET, false),
        (&GI_IN_ORDER_SET, true),
    ] {
        assert_set_accepted(
            set,
            accepted,
            &set.commands.first().map(|decl| decl.args.stable_name),
        );
    }
}

/// A move whose file lies in a structure of its arguments.
#[crate::command_args]
#[reflect(name = "gi.nested_path_args", default)]
#[derive(Clone, Debug, Default, PartialEq)]
pub struct NestedPathArgs {
    /// The sound, by its file.
    pub sound: PathMove,
}

/// Where a sound comes from.
#[crate::command_args]
#[reflect(name = "gi.sound_source", default)]
#[derive(Clone, Debug, Default, PartialEq)]
pub enum SoundSource {
    /// None.
    #[default]
    Silent,
    /// A file.
    File {
        /// The file.
        #[reflect(path)]
        file: String,
    },
}

/// A move whose file lies in a variant of its arguments.
#[crate::command_args]
#[reflect(name = "gi.variant_path_args", default)]
#[derive(Clone, Debug, Default, PartialEq)]
pub struct VariantPathArgs {
    /// Where the sound comes from.
    pub source: SoundSource,
}

/// A move whose files lie in a list of its arguments.
#[crate::command_args]
#[reflect(name = "gi.listed_path_args", default)]
#[derive(Clone, Debug, Default, PartialEq)]
pub struct ListedPathArgs {
    /// The sounds, each by its file.
    pub sounds: Vec<PathMove>,
}

/// A game action of the module `gi`, its arguments given.
const fn gi_move(args: &'static t3dd_reflect::TypeDesc) -> CommandDecl {
    CommandDecl::new(
        "gi.move",
        "Play a sound.",
        args,
        desc!(crate::commands::NoResult),
        Entry::Play(probe_move),
    )
    .examples(ONE)
    .plan(plan)
    .alloc_free()
    .play_input(0)
}

static NESTED_PATH_MOVE: CommandDecl = gi_move(desc!(NestedPathArgs));
static VARIANT_PATH_MOVE: CommandDecl = gi_move(desc!(VariantPathArgs));
static LISTED_PATH_MOVE: CommandDecl = gi_move(desc!(ListedPathArgs));
static NESTED_PATH_SET: CommandSet = gi_set(&[&NESTED_PATH_MOVE], &[]);
static VARIANT_PATH_SET: CommandSet = gi_set(&[&VARIANT_PATH_MOVE], &[]);
static LISTED_PATH_SET: CommandSet = gi_set(&[&LISTED_PATH_MOVE], &[]);

/// Arguments that nest without end: a list of themselves.
#[crate::command_args]
#[reflect(name = "gi.deep_args", default)]
#[derive(Clone, Debug, Default, PartialEq)]
pub struct DeepArgs {
    /// The arguments one level down.
    pub deeper: Vec<DeepArgs>,
}

static DEEP_MOVE: CommandDecl = gi_move(desc!(DeepArgs));
static DEEP_SET: CommandSet = gi_set(&[&DEEP_MOVE], &[]);

#[test]
fn play_input_nested_past_the_depth_of_types_refused() {
    // Read to the depth of the types without an end in sight: refused, never taken for an
    // action free of paths.
    let refused = registry_with(&settings(), host(true), |builder| {
        builder.add_set(&DEEP_SET).map(|_| ())
    });
    let error = refused.err();
    assert_eq!(
        error.as_ref().map(|error| error.code()),
        Some(codes::DECLARATION_INVALID)
    );
    assert!(
        error.is_some_and(|error| error.to_string().contains("types deep")),
        "the depth of the types is said"
    );
}

#[test]
fn play_input_path_refused_below_the_first_level() {
    for set in [&NESTED_PATH_SET, &VARIANT_PATH_SET, &LISTED_PATH_SET] {
        let refused = registry_with(&settings(), host(true), |builder| {
            builder.add_set(set).map(|_| ())
        });
        assert_eq!(
            refused.err().map(|error| error.code()),
            Some(codes::PATH_IN_PLAY_INPUT),
            "{:?}",
            set.commands.first().map(|decl| decl.args.stable_name)
        );
    }
}
