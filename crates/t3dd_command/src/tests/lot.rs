//! The end of the lot: batches, the call by name, scripts as commands, the asynchronous
//! storage, the end of a job applied at a boundary, the sliced undo, the events of the
//! registry, and the named tests of the plan of tests.

use std::sync::Arc;

use super::*;
use crate::codes;
use crate::decl::Effect;
use crate::endpoint::Grants;
use crate::envelope::Status;
use crate::events::TopicId;
use crate::gate::{CallRequest, CallTicket};
use crate::history::StepSink;
use crate::ids::{
    Author, AuthorId, AuthorKind, CallOrigin, InvocationId, SourceId, StepGroup, StepScope,
};
use crate::jobs::JobState;
use crate::persist::{
    MemoryStorage, StorageBackend, StorageError, StorageLock, StorageOp, StoragePath,
    StorageResult, StorageStart, StorageTicket, StorageWake,
};

fn runner_of(registry: &Registry) -> Arc<RecordingRunner> {
    let runner = Arc::new(RecordingRunner::default());
    registry.set_runner(Box::new(SharedRunner(Arc::clone(&runner))));
    runner
}

fn doc() -> DocumentId {
    DocumentId::from_raw(t3dd_base::RawHandle::new(0, core::num::NonZeroU32::MIN))
}

fn open_doc(track: &mut Track, value: i64) -> Result<(), Box<dyn std::error::Error>> {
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

/// Calls `name` and runs boundaries until its envelope comes back.
fn call_on_track(
    registry: &Registry,
    track: &mut Track,
    source: &mut CallSource,
    request: CallRequest<'_>,
) -> Result<Box<Envelope>, Box<dyn std::error::Error>> {
    match registry.call(source, request) {
        CallTicket::Ready(envelope) => Ok(envelope),
        CallTicket::Queued(invocation) => {
            for _ in 0..4 {
                track.step(registry);
                if let Some(envelope) = drain(registry)
                    .into_iter()
                    .find(|envelope| envelope.invocation == invocation)
                {
                    return Ok(envelope);
                }
            }
            Err("no envelope".into())
        }
    }
}

// --- Batches ---------------------------------------------------------------------------

#[test]
fn atomic_batch_rolls_back() -> Outcome {
    let registry = registry()?;
    let mut track = Track::open(&registry, MAIN)?;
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
        CallRequest::json("command.run_batch", steps),
    )?;
    assert_eq!(envelope.status, Status::Failed, "{envelope:?}");
    assert_eq!(doc_value(&mut track), Some(1));
    assert_eq!(
        track.history.steps(doc()).map(|(steps, _)| steps.len()),
        Some(0)
    );
    Ok(())
}

#[test]
fn batch_cites_earlier_step_and_returns_only_requested() -> Outcome {
    let registry = registry()?;
    let mut track = Track::open(&registry, MAIN)?;
    open_doc(&mut track, 0)?;
    let mut source = interface();
    let steps = r#"{"return":[1],"steps":[
        {"name":"demo.set","args":{"value":4}},
        {"name":"demo.set_value","args":{"document":"0v1","value":{"$step":0,"pointer":"/value"}}}]}"#;
    let envelope = call_on_track(
        &registry,
        &mut track,
        &mut source,
        CallRequest::json("command.run_batch", steps),
    )?;
    assert_eq!(envelope.status, Status::Done, "{envelope:?}");
    let result = envelope
        .result_as::<crate::batch::BatchResult>()
        .ok_or("a result")?;
    assert_eq!(result.applied, 2);
    assert_eq!(result.steps.len(), 1);
    assert_eq!(result.steps[0].step, 1);
    assert_eq!(doc_value(&mut track), Some(4));
    // Both steps of the document are one group: undone together.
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

#[test]
fn batch_checks_each_step_against_the_caller() -> Outcome {
    let registry = registry()?;
    let _track = Track::open(&registry, MAIN)?;
    let mut reader = CallSource::new(
        7,
        CallOrigin::Local,
        Grants::NONE.grant(Effect::Observe),
        (AuthorKind::Agent, 1),
        false,
    );
    let refused = registry
        .call(
            &mut reader,
            CallRequest::json(
                "command.run_batch",
                r#"{"steps":[{"name":"demo.set","args":{"value":1}}]}"#,
            ),
        )
        .ready()
        .ok_or("refused now")?;
    assert_eq!(refused.error_code(), Some(codes::PERMISSION_DENIED));
    let accepted = registry.call(
        &mut reader,
        CallRequest::json(
            "command.run_batch",
            r#"{"steps":[{"name":"demo.get","args":{}}]}"#,
        ),
    );
    assert!(
        matches!(accepted, CallTicket::Queued(_)),
        "{:?}",
        accepted.ready()
    );
    Ok(())
}

#[test]
fn command_call_runs_the_named_command() -> Outcome {
    let registry = registry()?;
    let mut source = interface();
    let envelope = registry
        .call(
            &mut source,
            CallRequest::json(
                "command.call",
                r#"{"name":"command.list","args":{"domain":"job"}}"#,
            ),
        )
        .ready()
        .ok_or("now")?;
    assert_eq!(envelope.status, Status::Done);
    assert_eq!(envelope.command, registry.find("command.list"));
    let mut reader = CallSource::new(
        7,
        CallOrigin::Local,
        Grants::NONE.grant(Effect::Observe),
        (AuthorKind::Agent, 1),
        false,
    );
    let refused = registry
        .call(
            &mut reader,
            CallRequest::json("command.call", r#"{"name":"demo.set","args":{"value":1}}"#),
        )
        .ready()
        .ok_or("refused now")?;
    assert_eq!(refused.error_code(), Some(codes::PERMISSION_DENIED));
    Ok(())
}

// --- Storage ---------------------------------------------------------------------------

/// A storage shared between the registry and the test.
struct SharedStorage(Arc<MemoryStorage>);

impl StorageBackend for SharedStorage {
    fn begin(&self, op: StorageOp<'_>, wake: StorageWake) -> StorageStart {
        self.0.begin(op, wake)
    }
    fn take(&self, ticket: StorageTicket) -> Option<StorageResult> {
        self.0.take(ticket)
    }
    fn woken(&self, out: &mut dyn FnMut(StorageWake)) {
        self.0.woken(out);
    }
    fn answers_at_once(&self) -> bool {
        self.0.answers_at_once()
    }
    fn try_lock(&self, path: &StoragePath) -> Result<Option<StorageLock>, StorageError> {
        self.0.try_lock(path)
    }
}

fn registry_on(storage: &Arc<MemoryStorage>) -> Result<Registry, Box<dyn std::error::Error>> {
    let mut builder = RegistryBuilder::new(DIRECTORY, &settings(), host(true));
    builder.with_storage(Box::new(SharedStorage(Arc::clone(storage))));
    builder.add_set(&crate::commands::CORE_SET)?;
    builder.add_set(&DEMO_SET_OF)?;
    builder.add_set(&PROBE_SET)?;
    Ok(builder.freeze()?)
}

#[test]
fn storage_never_blocks_a_frame_thread() -> Outcome {
    let storage = Arc::new(MemoryStorage::new());
    let registry = registry_on(&storage)?;
    let runner = runner_of(&registry);
    let mut track = Track::open(&registry, MAIN)?;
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

#[test]
fn export_script_writes_its_path_through_a_job() -> Outcome {
    let storage = Arc::new(MemoryStorage::new());
    let registry = registry_on(&storage)?;
    let runner = runner_of(&registry);
    let mut track = Track::open(&registry, MAIN)?;
    let mut source = interface();
    call_on_track(
        &registry,
        &mut track,
        &mut source,
        CallRequest::json("demo.set", r#"{"value":3}"#),
    )?;
    let exported = registry
        .call(
            &mut source,
            CallRequest::json("session.export_script", r#"{"path":"project:calls.t3dds"}"#),
        )
        .ready()
        .ok_or("now")?;
    assert_eq!(exported.status, Status::Done, "{exported:?}");
    while runner.run_once(&registry) > 0 {}
    let path = StoragePath::parse("project:calls.t3dds").ok_or("a path")?;
    let text = String::from_utf8(storage.read(&path).map_err(|error| error.cause)?)?;
    assert!(text.contains("demo.set"), "{text}");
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

reflected_struct! {
    /// A move that names a file.
    pub struct PathMove = "gi.path_move" {
        /// A file.
        pub sound: String [.with_flags(FieldFlags::PATH)],
    }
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
    let runner = runner_of(&registry);
    let mut track = Track::open(&registry, MAIN)?;
    let mut source = interface();
    let pending = registry
        .call(&mut source, CallRequest::json("gi.run", "{}"))
        .ready()
        .ok_or("now")?;
    let job = pending.job.ok_or("a job")?;
    runner.run_once(&registry);
    // The task is over; the job is not: its end waits for the boundary, too late to cancel.
    assert_eq!(
        registry.job_info(job).map(|info| info.state),
        Some(JobState::Finishing)
    );
    let cancel = registry
        .call(
            &mut source,
            CallRequest::json("job.cancel", &format!("{{\"id\":\"{job}\"}}")),
        )
        .ready()
        .ok_or("now")?;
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
    fn revert(
        &self,
        target: &mut dyn DocumentAccess,
        ctx: &mut UndoCtx,
    ) -> Result<UndoProgress, CommandError> {
        let document = target
            .as_any_mut()
            .downcast_mut::<TestDocument>()
            .ok_or_else(crate::gate::internal)?;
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
        _ctx: &mut UndoCtx,
    ) -> Result<UndoProgress, CommandError> {
        let document = target
            .as_any_mut()
            .downcast_mut::<TestDocument>()
            .ok_or_else(crate::gate::internal)?;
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

fn scope_of(seq: u32) -> StepScope {
    StepScope {
        invocation: InvocationId {
            source: SourceId::live(1),
            seq,
        },
        group: StepGroup::Call,
        label: "demo.set_value",
        author: Author {
            kind: AuthorKind::Person,
            id: AuthorId(0),
        },
    }
}

#[test]
fn undo_goes_on_over_two_boundaries_as_one_step() -> Outcome {
    let registry = registry()?;
    let mut track = Track::open(&registry, MAIN)?;
    open_doc(&mut track, 10)?;
    track.history.record(
        &scope_of(1),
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
    track.step(&registry);
    assert_eq!(doc_value(&mut track), Some(5));
    assert!(drain(&registry).is_empty());
    // A new step waits for the end of the undo.
    assert!(track.history.is_sliced(doc()));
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

// --- Events ----------------------------------------------------------------------------------

fn topics(registry: &Registry, names: &[&str]) -> Result<Vec<TopicId>, Box<dyn std::error::Error>> {
    names
        .iter()
        .map(|name| registry.topic(name).ok_or_else(|| (*name).into()))
        .collect()
}

#[test]
fn history_and_job_events_are_emitted() -> Outcome {
    let mut small = settings();
    small.history_max_steps = 1;
    let registry = registry_with(&small, host(true), |_| Ok(()))?;
    let runner = runner_of(&registry);
    let wanted = topics(
        &registry,
        &[
            "history.changed",
            "history.trimmed",
            "job.progress",
            "job.finished",
        ],
    )?;
    registry.subscribe(&wanted).ok_or("subscribed")?;
    let mut sorter = registry.event_sorter().ok_or("a sorter")?;
    let mut track = Track::open(&registry, MAIN)?;
    track.history.set_bounds(HistoryBounds {
        max_steps: 1,
        max_bytes: 1 << 20,
    });
    open_doc(&mut track, 0)?;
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
    let runner = runner_of(&registry);
    let mut track = Track::open(&registry, MAIN)?;
    let mut source = interface();
    for value in [3, 4] {
        call_on_track(
            &registry,
            &mut track,
            &mut source,
            CallRequest::json("demo.set", &format!("{{\"value\":{value}}}")),
        )?;
    }
    let script = registry
        .call(
            &mut source,
            CallRequest::json("session.export_script", "{}"),
        )
        .ready()
        .and_then(|envelope| {
            envelope
                .result_as::<crate::scripts::ExportResult>()
                .map(|result| result.script.clone())
        })
        .ok_or("a script")?;
    track.world.value = 0;
    let args = serde_json::json!({"script": script, "timing": "asap"}).to_string();
    let pending = registry
        .call(&mut source, CallRequest::json("script.run", &args))
        .ready()
        .ok_or("now")?;
    assert_eq!(pending.status, Status::Pending, "{pending:?}");
    let mut report = None;
    for _ in 0..16 {
        runner.run_once(&registry);
        track.step(&registry);
        for envelope in drain(&registry) {
            if envelope.invocation == pending.invocation && envelope.status != Status::Pending {
                report = Some(envelope);
            }
        }
        if report.is_some() {
            break;
        }
    }
    let report = report.ok_or("a report")?;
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
    let _runner = runner_of(&registry);
    let mut source = interface();
    let first = registry
        .call(&mut source, CallRequest::json("demo.run", "{}"))
        .ready()
        .ok_or("now")?;
    assert_eq!(first.status, Status::Pending);
    let second = registry
        .call(&mut source, CallRequest::json("demo.run", "{}"))
        .ready()
        .ok_or("now")?;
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
    let describe_errors = |name: &str| -> Result<Vec<String>, Box<dyn std::error::Error>> {
        let describe: serde_json::Value = serde_json::from_slice(registry.describe(name)?)?;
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
    // Every answer carries a code: a refusal of each kind.
    let mut source = interface();
    for (name, args) in [
        ("demo.nothing", "{}"),
        ("demo.set", "{\"value\":\"x\"}"),
        ("job.status", "{\"id\":\"9v9\"}"),
    ] {
        let envelope = registry
            .call(&mut source, CallRequest::json(name, args))
            .ready()
            .ok_or("now")?;
        let code = envelope.error_code().ok_or("a code")?;
        assert!(
            codes::ALL.contains(&&code),
            "{name}: {} is not declared",
            code.as_str()
        );
    }
    Ok(())
}

#[test]
fn effect_matches_reach() -> Outcome {
    let registry = registry()?;
    for decl in registry.decls() {
        assert_eq!(decl.effect(), decl.entry.effect(), "{}", decl.name);
        let describe: serde_json::Value = serde_json::from_slice(registry.describe(decl.name)?)?;
        let hints = &describe["hints"];
        assert_eq!(
            hints["readOnlyHint"].as_bool(),
            Some(decl.effect() == Effect::Observe),
            "{}",
            decl.name
        );
        assert_eq!(
            hints["destructiveHint"].as_bool(),
            Some(decl.effect() == Effect::Destroy),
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
            "command.list",
            &[
                "{\"limit\":10}",
                "{\"limit\":-1}",
                "{\"domain\":\"job\",\"available_only\":true}",
            ],
        ),
    ];
    for (name, inputs) in cases {
        let describe: serde_json::Value = serde_json::from_slice(registry.describe(name)?)?;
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
    let refused = registry
        .call(
            &mut source,
            CallRequest::value("demo.set", Box::new(WideArgs { seed: 1, small: 2 })),
        )
        .ready()
        .ok_or("now")?;
    assert_eq!(refused.error_code(), Some(codes::INVALID_ARGUMENTS));
    Ok(())
}

#[test]
fn write_returns_effective_state() -> Outcome {
    let registry = registry()?;
    let mut track = Track::open(&registry, MAIN)?;
    let mut source = interface();
    for (status, value) in [(Status::Done, 5), (Status::Unchanged, 5)] {
        let envelope = call_on_track(
            &registry,
            &mut track,
            &mut source,
            CallRequest::json("demo.set", "{\"value\":5}"),
        )?;
        assert_eq!(envelope.status, status);
        assert_eq!(
            envelope
                .result_as::<ValueResult>()
                .map(|result| result.value),
            Some(value)
        );
    }
    assert_eq!(track.world.value, 5);
    Ok(())
}

#[test]
fn noop_pushes_no_step() -> Outcome {
    let registry = registry()?;
    let mut track = Track::open(&registry, MAIN)?;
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
    let _runner = runner_of(&registry);
    let mut source = interface();
    let job = registry
        .call(&mut source, CallRequest::json("demo.run", "{}"))
        .ready()
        .and_then(|envelope| envelope.job)
        .ok_or("a job")?;
    let answer = registry
        .call(
            &mut source,
            CallRequest::json("job.wait", &format!("{{\"id\":\"{job}\",\"wait_ms\":0}}")),
        )
        .ready()
        .ok_or("now")?;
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
    let answer = first
        .call(
            &mut source,
            CallRequest::json("command.get_catalog", "{\"fingerprint_only\":true}"),
        )
        .ready()
        .ok_or("now")?;
    assert!(
        answer
            .to_json(&first)
            .contains(&first.fingerprint().to_string())
    );
    Ok(())
}

#[test]
fn gesture_expires() -> Outcome {
    let mut short = settings();
    short.gesture_max_duration_ms = 1;
    let registry = registry_with(&short, host(true), |_| Ok(()))?;
    let mut track = Track::open(&registry, MAIN)?;
    open_doc(&mut track, 0)?;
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
    Ok(())
}

#[test]
fn agent_call_during_gesture_is_own_step() -> Outcome {
    let registry = registry()?;
    let mut track = Track::open(&registry, MAIN)?;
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
    // The person's drag is one step; the agent's call is its own.
    assert_eq!(
        track.history.steps(doc()).map(|(steps, _)| steps.len()),
        Some(3)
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
    let mut track = Track::open(&registry, MAIN)?;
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
            track: MAIN,
            budget: track.budget,
            play_limits: track.limits,
            commands: &mut track.commands,
        },
    );
    let ranged = crate::boundary::boundary_read_count(&track.world);
    assert_eq!(ranged, 2);
    let late = crate::boundary::play_boundary_reads(&registry, &track.world, 0..ranged, Nanos(0));
    assert_eq!((late.played, late.left), (0, 2));
    assert!(drain(&registry).is_empty());
    let next =
        crate::boundary::play_boundary_reads(&registry, &track.world, 0..ranged, Nanos(u64::MAX));
    assert_eq!(next.played, 2);
    assert_eq!(drain(&registry).len(), 2);
    Ok(())
}

#[test]
fn boundary_order_is_total() -> Outcome {
    let registry = registry()?;
    let mut track = Track::open(&registry, MAIN)?;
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
    let calls = registry.calls(MAIN);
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
    let _track = Track::open(&registry, MAIN)?;
    let mut source = interface();
    for _ in 0..17 {
        registry.call(&mut source, CallRequest::json("demo.set", "{\"value\":1}"));
    }
    let status = registry
        .call(&mut source, CallRequest::json("command.status", "{}"))
        .ready()
        .ok_or("now")?;
    let json: serde_json::Value = serde_json::from_str(&status.to_json(&registry))?;
    assert_eq!(json["result"]["busy_refusals"], "1", "{json}");
    Ok(())
}

#[test]
fn no_hardcoded_text() -> Outcome {
    let registry = registry()?;
    for decl in registry.decls() {
        // A title is a key of text, never a sentence written in the code.
        if !decl.title.is_empty() {
            assert!(
                decl.title.bytes().all(|byte| byte.is_ascii_lowercase()
                    || byte.is_ascii_digit()
                    || byte == b'.'
                    || byte == b'_'),
                "{}: {}",
                decl.name,
                decl.title
            );
        }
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
    let listed = registry
        .call(
            &mut source,
            CallRequest::json("command.list", "{\"domain\":\"gi\"}"),
        )
        .ready()
        .ok_or("now")?;
    let page = listed
        .result_as::<crate::commands::ListResult>()
        .ok_or("a page")?;
    let entry = page
        .commands
        .iter()
        .find(|entry| entry.name == "gi.get")
        .ok_or("listed")?;
    assert!(!entry.available);
    let refused = registry
        .call(&mut source, CallRequest::json("gi.get", "{}"))
        .ready()
        .ok_or("now")?;
    let error = refused.error.as_ref().ok_or("refused")?;
    assert_eq!(
        entry.reason,
        format!("{}: {}", error.code().as_str(), error.0)
    );
    Ok(())
}

// --- The gaps closed before the review -----------------------------------------------------

#[test]
fn nested_args_are_objects_never_texts() -> Outcome {
    let registry = registry()?;
    let _track = Track::open(&registry, MAIN)?;
    let mut source = interface();
    for (name, args) in [
        ("command.call", r#"{"name":"command.list","args":"{}"}"#),
        (
            "command.run_batch",
            r#"{"steps":[{"name":"command.list","args":"{}"}]}"#,
        ),
    ] {
        let refused = registry
            .call(&mut source, CallRequest::json(name, args))
            .ready()
            .ok_or("refused now")?;
        assert_eq!(
            refused.error_code(),
            Some(codes::INVALID_ARGUMENTS),
            "{name}"
        );
    }
    let call: serde_json::Value = serde_json::from_slice(registry.describe("command.call")?)?;
    assert_eq!(call["input_schema"]["properties"]["args"]["type"], "object");
    let batch: serde_json::Value = serde_json::from_slice(registry.describe("command.run_batch")?)?;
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
) -> Result<String, Box<dyn std::error::Error>> {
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
    registry
        .call(source, CallRequest::json("session.export_script", "{}"))
        .ready()
        .and_then(|envelope| {
            envelope
                .result_as::<crate::scripts::ExportResult>()
                .map(|result| result.script.clone())
        })
        .ok_or_else(|| "a script".into())
}

#[test]
fn recorded_script_sleeps_until_its_next_line() -> Outcome {
    let registry = registry()?;
    let runner = runner_of(&registry);
    let mut track = Track::open(&registry, MAIN)?;
    let mut source = interface();
    let script = recorded_script(&registry, &mut track, &mut source)?;
    track.world.value = 0;
    let args = serde_json::json!({"script": script, "timing": "recorded"}).to_string();
    let pending = registry
        .call(&mut source, CallRequest::json("script.run", &args))
        .ready()
        .ok_or("now")?;
    let mut turns = 0;
    let mut report = None;
    for _ in 0..20 {
        turns += runner.run_once(&registry);
        track.step(&registry);
        for envelope in drain(&registry) {
            if envelope.invocation == pending.invocation && envelope.status != Status::Pending {
                report = Some(envelope);
            }
        }
        if report.is_some() {
            break;
        }
    }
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
    let runner = runner_of(&registry);
    let mut track = Track::open(&registry, MAIN)?;
    let mut source = interface();
    let script = recorded_script(&registry, &mut track, &mut source)?;
    let args = serde_json::json!({"script": script, "timing": "recorded"}).to_string();
    let job = registry
        .call(&mut source, CallRequest::json("script.run", &args))
        .ready()
        .and_then(|envelope| envelope.job)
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
    let runner = runner_of(&registry);
    let mut track = Track::open(&registry, MAIN)?;
    let mut source = interface();
    let job = registry
        .call(&mut source, CallRequest::json("gi.export", "{}"))
        .ready()
        .and_then(|envelope| envelope.job)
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
    let _runner = runner_of(&registry);
    let mut source = interface();
    for _ in 0..2 {
        registry.call(&mut source, CallRequest::json("demo.run", "{}"));
    }
    let list = |args: &str| -> Result<crate::commands::JobList, Box<dyn std::error::Error>> {
        let mut source = interface();
        registry
            .call(&mut source, CallRequest::json("job.list", args))
            .ready()
            .and_then(|envelope| envelope.result_as::<crate::commands::JobList>().cloned())
            .ok_or_else(|| "a list".into())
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
