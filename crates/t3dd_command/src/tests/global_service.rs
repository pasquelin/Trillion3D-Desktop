//! The state of the global commands: a state published with the registry, read by every command;
//! the reads and the dry runs of global commands at node S2, on what the lot lends, in the order of
//! the main track; the commands prepared at S2, their job and the end applied there; the bounded
//! read of the storage.

use super::*;
use crate::codes;
use crate::decl::Prepared;
use crate::envelope::Status;
use crate::gate::{CallRequest, CallTicket};
use crate::jobs::JobState;
use crate::persist::{FileWrite, MemoryStorage, StoragePath, StorageRoot};
use t3dd_base::test_support::{Outcome, TEST_WAIT_LIMIT, allocations_of, handle_at, until_within};

/// A state a module publishes with the registry: frozen, nothing that changes.
struct FrozenLabel {
    value: i64,
}

/// Another type of state.
struct OtherState;

fn gi_describe(
    _raw: &dyn Reflect,
    out: &mut dyn Reflect,
    ctx: &mut ObserveCtx<'_>,
) -> HandlerResult {
    let label = crate::context::published::<FrozenLabel>(ctx.registry()).ok_or_else(|| {
        CommandError::new(
            codes::UNAVAILABLE,
            t3dd_base::message!("no state of the module is published"),
        )
    })?;
    value_as_mut::<ValueResult>(out)
        .ok_or_else(crate::gate::internal)?
        .value = label.value;
    Ok(Applied::Done)
}

fn gi_get(_raw: &dyn Reflect, out: &mut dyn Reflect, ctx: &mut ObserveCtx<'_>) -> HandlerResult {
    let value = lent_value(ctx.world())?;
    value_as_mut::<ValueResult>(out)
        .ok_or_else(crate::gate::internal)?
        .value = value;
    Ok(Applied::Done)
}

static GI_DESCRIBE: CommandDecl = CommandDecl::new(
    "gi.describe",
    "Read the frozen state of the module.",
    desc!(crate::commands::NoArgs),
    desc!(ValueResult),
    Entry::Observe(gi_describe),
)
.phase(Phase::Immediate)
.examples(ONE)
.global();
static GI_GET: CommandDecl = CommandDecl::new(
    "gi.get",
    "Read the value every track shares.",
    desc!(crate::commands::NoArgs),
    desc!(ValueResult),
    Entry::Observe(gi_get),
)
.examples(ONE)
.global();
static GI_REMOVE: CommandDecl = CommandDecl::new(
    "gi.remove",
    "Erase the value every track shares.",
    desc!(crate::commands::NoArgs),
    desc!(crate::commands::NoResult),
    Entry::Destroy(demo_erase),
)
.examples(ONE)
.plan(plan)
.destructive(VALUE_LOST)
.global();

static GI_SET_OF: CommandSet = CommandSet {
    module: Some(ModuleName("gi")),
    commands: &[&GI_DESCRIBE, &GI_GET, &GI_SET, &GI_REMOVE],
    topics: &[],
};

/// A registry of the module `gi`, with the state `label` published when given.
fn gi_registry(label: Option<i64>) -> Result<Registry, crate::error::RegistrationError> {
    registry_with(&settings(), host(true), |builder| {
        builder.add_set(&GI_SET_OF)?;
        if let Some(value) = label {
            builder.publish(Box::new(FrozenLabel { value }))?;
        }
        Ok(())
    })
}

/// A registry of the module `gi` with nothing published, its main track open and the world it
/// lends to node S2.
fn gi_service() -> Outcome<(Registry, Track, TestWorld)> {
    let registry = gi_registry(None)?;
    let main = Track::open(&registry, TrackId::MAIN)?;
    let lent = TestWorld::lent(&main.limits);
    Ok((registry, main, lent))
}

/// One lot of service: the boundary of the main track, then node S2 on `lent`.
fn service_lot(
    registry: &Registry,
    main: &mut Track,
    lent: &mut TestWorld,
    waiting: &mut VecDeque<Box<Envelope>>,
    record: Option<&mut t3dd_collections::SequencedRing<crate::record::CallRecordEntry>>,
) -> BoundaryReport {
    // Node S2 runs for the step the boundary played, never the next one.
    let played = TickIndex(main.tick);
    main.step(registry);
    crate::boundary::apply_global_writes(
        registry,
        crate::boundary::GlobalInput {
            lent,
            steps: &mut main.history,
            tick: played,
            waiting,
            ids: &mut main.commands.ids,
            record,
            budget: None,
        },
    )
}

/// The envelope of `invocation` among `out`.
fn answer_of(out: &[Box<Envelope>], invocation: crate::ids::InvocationId) -> Outcome<&Envelope> {
    out.iter()
        .find(|envelope| envelope.invocation == invocation)
        .map(Box::as_ref)
        .ok_or_else(|| NO_ANSWER.into())
}

/// The invocation of a call queued for a boundary.
pub(super) fn queued(ticket: CallTicket) -> Outcome<crate::ids::InvocationId> {
    match ticket {
        CallTicket::Queued(invocation) => Ok(invocation),
        CallTicket::Ready(envelope) => Err(format!("answered at once: {envelope:?}").into()),
    }
}

#[test]
fn immediate_reads_published_state() -> Outcome {
    let registry = gi_registry(Some(42))?;
    let mut source = interface();
    let envelope = called_at_once(&registry, &mut source, "gi.describe", "{}")?;
    assert_eq!(envelope.status, Status::Done, "{envelope:?}");
    assert_eq!(
        envelope
            .result_as::<ValueResult>()
            .map(|result| result.value),
        Some(42)
    );
    // Read without a lock, typed, from any thread that holds the registry.
    let read = std::thread::scope(|scope| {
        scope
            .spawn(|| crate::context::published::<FrozenLabel>(&registry).map(|label| label.value))
            .join()
            .ok()
            .flatten()
    });
    assert_eq!(read, Some(42));
    assert!(crate::context::published::<OtherState>(&registry).is_none());
    // Nothing published: the command says it cannot read it.
    let bare = gi_registry(None)?;
    let envelope = called_at_once(&bare, &mut source, "gi.describe", "{}")?;
    assert_eq!(envelope.error_code(), Some(codes::UNAVAILABLE));
    Ok(())
}

#[test]
fn second_state_of_a_type_refused() -> Outcome {
    let refused = registry_with(&settings(), host(true), |builder| {
        builder.publish(Box::new(FrozenLabel { value: 1 }))?;
        builder.publish(Box::new(OtherState))?;
        builder.publish(Box::new(FrozenLabel { value: 2 }))
    });
    assert_eq!(
        refused.err().map(|error| error.code()),
        Some(codes::NAME_DUPLICATE)
    );
    // Two types, one each: both read back.
    let registry = registry_with(&settings(), host(true), |builder| {
        builder.publish(Box::new(FrozenLabel { value: 1 }))?;
        builder.publish(Box::new(OtherState))
    })?;
    assert!(crate::context::published::<OtherState>(&registry).is_some());
    assert_eq!(
        crate::context::published::<FrozenLabel>(&registry).map(|label| label.value),
        Some(1)
    );
    Ok(())
}

#[test]
fn global_observe_runs_at_service_with_lent_state() -> Outcome {
    let (registry, mut main, mut lent) = gi_service()?;
    lent.value = 11;
    let mut waiting = VecDeque::new();
    let mut source = interface();
    let read = queued(registry.call(&mut source, CallRequest::json("gi.get", "{}")))?;
    // The boundary of the main track hands it to the service lot: no read of a track.
    let played = TickIndex(main.tick);
    let report = main.step(&registry);
    assert_eq!((report.global, report.reads), (1, 0));
    assert!(drain(&registry).is_empty());
    let report = crate::boundary::apply_global_writes(
        &registry,
        crate::boundary::GlobalInput {
            lent: &mut lent,
            steps: &mut main.history,
            tick: played,
            waiting: &mut waiting,
            ids: &mut main.commands.ids,
            record: registry.open_global_record().as_mut(),
            budget: None,
        },
    );
    assert_eq!(report.applied, 1);
    let envelope = answer_to(&mut KeptAnswers::default(), &registry, read)?;
    assert_eq!(envelope.status, Status::Done, "{envelope:?}");
    assert_eq!(
        envelope
            .result_as::<ValueResult>()
            .map(|result| result.value),
        Some(11)
    );
    Ok(())
}

#[test]
fn global_dry_run_planned_at_service() -> Outcome {
    let (registry, mut main, mut lent) = gi_service()?;
    let mut waiting = VecDeque::new();
    let mut source = interface();
    // Queued in its rank: after the write before it, before the write after it.
    let first = queued(registry.call(&mut source, CallRequest::json("gi.set", "{\"value\":5}")))?;
    let dry = queued(registry.call(
        &mut source,
        CallRequest::json("gi.set", "{\"value\":9}").dry_run(),
    ))?;
    let last = queued(registry.call(&mut source, CallRequest::json("gi.set", "{\"value\":6}")))?;
    let report = service_lot(
        &registry,
        &mut main,
        &mut lent,
        &mut waiting,
        registry.open_global_record().as_mut(),
    );
    assert_eq!(report.applied, 3);
    let out = drain(&registry);
    let plan = answer_of(&out, dry)?;
    assert!(plan.dry_run);
    assert_eq!(plan.status, Status::Done, "{plan:?}");
    assert_eq!(
        plan.result_as::<Plan>().map(|plan| plan.summary.as_str()),
        Some("5 to 9")
    );
    // Nothing changed by the dry run: the last write saw the first one only.
    assert_eq!(lent.value, 6);
    for invocation in [first, last] {
        assert_eq!(answer_of(&out, invocation)?.status, Status::Done);
    }
    // The dry run of an immediate command is still planned at once.
    let at_once = request_at_once(
        &registry,
        &mut source,
        CallRequest::json("gi.describe", "{}").dry_run(),
    )?;
    assert!(at_once.result_as::<Plan>().is_some());
    Ok(())
}

#[test]
fn the_global_pass_stops_at_the_end_of_its_budget() -> Outcome {
    let (registry, mut main, mut lent) = gi_service()?;
    let mut waiting = VecDeque::new();
    let mut source = interface();
    source.set_grants(crate::endpoint::Grants::interface().grant_all());
    for value in 0..3 {
        queued(registry.call(
            &mut source,
            CallRequest::json("gi.set", &format!("{{\"value\":{value}}}")),
        ))?;
    }
    let played = TickIndex(main.tick);
    main.step(&registry);
    // A budget spent at once: the first element begins, as at every pass; the others wait,
    // in their order, nothing lost.
    let spent = crate::boundary::apply_global_writes(
        &registry,
        crate::boundary::GlobalInput {
            lent: &mut lent,
            steps: &mut main.history,
            tick: played,
            waiting: &mut waiting,
            ids: &mut main.commands.ids,
            record: None,
            budget: Some(t3dd_base::Nanos(0)),
        },
    );
    assert_eq!(spent.applied, 1);
    assert!(registry.global_work());
    // Without a limit, the next pass takes the rest.
    let rest = service_lot(&registry, &mut main, &mut lent, &mut waiting, None);
    assert_eq!(rest.applied, 2);
    assert!(!registry.global_work());
    Ok(())
}

/// Fixed (test): how far past the start of the pass a distant end of its budget lies.
const DISTANT_END_NS: u64 = 60 * t3dd_base::NS_PER_SECOND;

/// The global pass ends at the instant given (`docs/specs/P1-coeur-du-moteur/001-socle-du-moteur-et-reglages/001-core-sommaire-et-validation.md`): an end already
/// passed, the first element alone begins; a distant end, all of them.
#[test]
fn a_global_pass_ends_at_the_instant_given() -> Outcome {
    let (registry, mut main, mut lent) = gi_service()?;
    let mut waiting = VecDeque::new();
    let mut source = interface();
    source.set_grants(crate::endpoint::Grants::interface().grant_all());
    for end in [None, Some(DISTANT_END_NS)] {
        for value in 0..3 {
            queued(registry.call(
                &mut source,
                CallRequest::json("gi.set", &format!("{{\"value\":{value}}}")),
            ))?;
        }
        let played = TickIndex(main.tick);
        main.step(&registry);
        // The end: the instant of this read, already passed when the pass begins; or far after.
        let now = registry.clock().now().0;
        let budget = t3dd_base::Nanos(end.map_or(now, |distant| now + distant));
        let report = crate::boundary::apply_global_writes(
            &registry,
            crate::boundary::GlobalInput {
                lent: &mut lent,
                steps: &mut main.history,
                tick: played,
                waiting: &mut waiting,
                ids: &mut main.commands.ids,
                record: None,
                budget: Some(budget),
            },
        );
        match end {
            None => {
                assert_eq!(report.applied, 1, "an end passed: the first alone");
                let rest = service_lot(&registry, &mut main, &mut lent, &mut waiting, None);
                assert_eq!(rest.applied, 2);
            }
            Some(_) => assert_eq!(report.applied, 3, "a distant end: all"),
        }
        assert!(!registry.global_work());
    }
    Ok(())
}

#[test]
fn global_order_kept_across_classes() -> Outcome {
    let (registry, mut main, mut lent) = gi_service()?;
    let mut waiting = VecDeque::new();
    let mut source = interface();
    // A source granted every class: a loss waits for no person here.
    source.set_grants(crate::endpoint::Grants::interface().grant_all());
    let mut call =
        |name: &str, args: &str| queued(registry.call(&mut source, CallRequest::json(name, args)));
    let order = [
        call("gi.set", "{\"value\":5}")?,
        call("gi.get", "{}")?,
        call("gi.remove", "{}")?,
        call("gi.get", "{}")?,
        call("gi.set", "{\"value\":3}")?,
        call("gi.get", "{}")?,
    ];
    let report = service_lot(
        &registry,
        &mut main,
        &mut lent,
        &mut waiting,
        registry.open_global_record().as_mut(),
    );
    assert_eq!(report.applied, 6);
    let out = drain(&registry);
    let reads: Vec<Option<i64>> = [order[1], order[3], order[5]]
        .into_iter()
        .map(|invocation| {
            answer_of(&out, invocation)
                .ok()
                .and_then(|envelope| envelope.result_as::<ValueResult>())
                .map(|result| result.value)
        })
        .collect();
    // Each read sees every command before it in the order of the main track, whatever
    // their class: a control, a loss, a control again.
    assert_eq!(reads, [Some(5), Some(0), Some(3)]);
    assert_eq!(lent.value, 3);
    Ok(())
}

/// What one end applied saw: the value, the issue of the job, and whether it was a dry run.
type Seen = (i64, JobState, bool);

/// What the lot lends to the prepared commands of test: one tool, which a preparation takes
/// and the end applied gives back, and what each end applied saw.
struct ToolSlot {
    tool: Option<u32>,
    /// What each end applied saw.
    poses: Vec<Seen>,
    /// The preparations played, each value once per time.
    prepares: Vec<i64>,
    /// The slices of the end applied in several, played so far.
    slices: u32,
    /// The values of `gi.import` whose end applied played its first slice.
    imported: Vec<i64>,
    /// Until when, on the clock of the registry, the preparation of `SLOW_TO_PREPARE` lasts.
    slow_until: u64,
    /// The count of the states `gi.save_as` hands on, dropped: one per host test.
    witnesses: &'static core::sync::atomic::AtomicUsize,
}

/// The value whose end applied goes in two slices, the first filling the global queue as
/// jobs ending on their threads would; its first slice records a step.
const SLICED: i64 = 50;
/// The value whose preparation warns.
const WARNS: i64 = 8;
/// The value whose job fails and whose end applied records a step anyway.
const FAILS_WITH_A_STEP: i64 = -2;
/// The value whose job writes, then fails.
const WRITES_THEN_FAILS: i64 = -3;
/// From this value on, the job writes nothing.
const WRITES_NOTHING: i64 = 100;
/// The value whose preparation answers `pending` alone, which no preparation may.
const ANSWERS_PENDING: i64 = 11;
/// The lots the test of an end in slices left by a full table lets the wakes bring before it
/// stops looking: one is due; more than that, a lot per wake, would run with no bound, so the
/// count stops well past one (and, times four, bounds the lots that finish the end once room
/// is made).
const LOTS_LOOKED_AT: usize = 8;
/// The value whose preparation always waits: what it needs never comes.
const WAITS_ALWAYS: i64 = 13;
/// The value whose preparation lasts until past the deadline a test wrote (`slow_until`),
/// and then waits.
const SLOW_TO_PREPARE: i64 = 17;
/// The budget a test gives the pass that the slow preparation outlasts, in nanoseconds: wide,
/// so that a busy machine still begins the retry before it ends.
const SLOW_PASS_BUDGET_NS: u64 = 500_000_000;
/// How often the slow preparation looks at the clock.
const SLOW_POLL: std::time::Duration = std::time::Duration::from_millis(1);

/// What a preparation hands on: the tool it took (none in a dry run), and the value.
struct Handed {
    tool: Option<u32>,
    value: i64,
}

/// The file the job of test writes.
fn value_file() -> Result<StoragePath, CommandError> {
    StoragePath::new(StorageRoot::Project, "gi/value.txt").ok_or_else(crate::gate::internal)
}

/// Another file the job tries to write by hand.
fn other_file() -> Result<StoragePath, CommandError> {
    StoragePath::new(StorageRoot::Project, "gi/other.txt").ok_or_else(crate::gate::internal)
}

/// The preparation: 0 answers alone; otherwise it takes the tool, or waits for it.
fn gi_write_prepare(
    raw: &dyn Reflect,
    _out: &mut dyn Reflect,
    ctx: &mut ControlCtx<'_>,
) -> Result<Prepared, CommandError> {
    let value = value_as::<ValueArgs>(raw)
        .ok_or_else(crate::gate::internal)?
        .value;
    if value == 0 {
        return Ok(Prepared::Answered(Applied::Unchanged));
    }
    if value == ANSWERS_PENDING {
        return Ok(Prepared::Answered(Applied::Pending));
    }
    if value == WARNS {
        ctx.site().warn(codes::DUPLICATE);
    }
    if value == SLOW_TO_PREPARE {
        let until = ctx.with_module_state::<ToolSlot, _>(|slot| {
            slot.prepares.push(value);
            slot.slow_until
        })?;
        // Past the deadline of its pass: the retry is cut after it.
        while ctx.site().registry().clock.now().0 <= until {
            std::thread::sleep(SLOW_POLL);
        }
        return Ok(Prepared::Later);
    }
    let dry_run = ctx.site().dry_run();
    let taken = ctx.with_module_state::<ToolSlot, _>(|slot| {
        slot.prepares.push(value);
        if value == WAITS_ALWAYS {
            return None;
        }
        if dry_run {
            // A dry run takes nothing: it checks that the tool is there.
            return slot.tool.map(|_| None);
        }
        slot.tool.take().map(Some)
    })?;
    Ok(match taken {
        None => Prepared::Later,
        Some(tool) => Prepared::Job(Box::new(Handed { tool, value })),
    })
}

/// The job: writes the value with the tool handed on; a negative value fails.
fn gi_write_run(
    _raw: &dyn Reflect,
    out: &mut dyn Reflect,
    ctx: &mut JobCtx<'_>,
) -> Result<JobStep, CommandError> {
    let handed = ctx
        .handed()
        .and_then(|handed| handed.downcast_ref::<Handed>())
        .map(|handed| handed.value)
        .ok_or_else(crate::gate::internal)?;
    let fails = || {
        CommandError::new(
            codes::IO_FAILED,
            t3dd_base::message!("the job of test fails"),
        )
    };
    if handed < 0 && handed != WRITES_THEN_FAILS {
        return Err(fails());
    }
    if handed >= WRITES_NOTHING {
        value_as_mut::<ValueResult>(out)
            .ok_or_else(crate::gate::internal)?
            .value = handed;
        return Ok(JobStep::Done);
    }
    let path = value_file()?;
    let bytes = handed.to_string();
    let written = ctx.replace_files(&[FileWrite {
        path: &path,
        bytes: bytes.as_bytes(),
    }])?;
    if handed == WRITES_THEN_FAILS {
        return Err(fails());
    }
    if written.dry_run {
        // A dry run refuses a write by hand too: nothing reaches the storage.
        let refused = ctx.storage().write(&other_file()?, b"x", false).is_err();
        if !refused {
            return Err(crate::gate::internal());
        }
    }
    value_as_mut::<ValueResult>(out)
        .ok_or_else(crate::gate::internal)?
        .value = handed;
    Ok(JobStep::Done)
}

/// The end applied: gives the tool back, whatever became of the job, and says what it saw.
fn gi_write_apply(
    raw: &dyn Reflect,
    _out: &mut dyn Reflect,
    ctx: &mut EditCtx<'_>,
) -> Result<JobStep, CommandError> {
    let value = value_as::<ValueArgs>(raw)
        .ok_or_else(crate::gate::internal)?
        .value;
    if value == SLICED {
        let first = ctx.with_module_state::<ToolSlot, _>(|slot| {
            slot.slices += 1;
            slot.slices == 1
        })?;
        if first {
            // Jobs ending on their threads fill the global queue meanwhile.
            let registry = ctx.site().registry();
            while !registry.global_queue.is_full() {
                if registry.global_queue.push(filler()).is_err() {
                    break;
                }
            }
            // A step recorded by the first slice: said by the answer after the last.
            ctx.pushed(UndoRef {
                document: DocumentId::from_raw(handle_at(0)),
                step: crate::ids::StepNumber(2),
            });
            return Ok(JobStep::Continue);
        }
    }
    if value == FAILS_WITH_A_STEP {
        // The end of a failed job may record a step too: the envelope says it.
        ctx.pushed(UndoRef {
            document: DocumentId::from_raw(handle_at(0)),
            step: crate::ids::StepNumber(1),
        });
    }
    let handed = ctx
        .take_handed()
        .and_then(|handed| handed.downcast::<Handed>().ok());
    let seen = (value, ctx.job_outcome(), ctx.dry_run());
    ctx.with_module_state::<ToolSlot, _>(|slot| {
        if let Some(tool) = handed.and_then(|handed| handed.tool) {
            slot.tool = Some(tool);
        }
        slot.poses.push(seen);
    })?;
    Ok(JobStep::Done)
}

fn gi_write_plan(raw: &dyn Reflect, _ctx: &mut ObserveCtx<'_>) -> Result<Plan, CommandError> {
    let value = value_as::<ValueArgs>(raw)
        .ok_or_else(crate::gate::internal)?
        .value;
    Ok(Plan {
        summary: format!("writes {value}"),
        ..Plan::default()
    })
}

static GI_WRITE: CommandDecl = CommandDecl::new(
    "gi.save",
    "Write the value with the tool of the module.",
    desc!(ValueArgs),
    desc!(ValueResult),
    Entry::Background {
        effect: crate::decl::Effect::Persist,
        run: gi_write_run,
    },
)
.examples(&[Example {
    args: "{\"value\":1}",
    result: None,
}])
.plan(gi_write_plan)
.job(JobPriority::Normal, Resumable::None)
.global()
.prepared_at_boundary(gi_write_prepare)
.applied_at_boundary(gi_write_apply);

/// A global job that is not prepared, whose end is applied at S2: it gives back nothing.
fn gi_run_job(
    _raw: &dyn Reflect,
    _out: &mut dyn Reflect,
    _ctx: &mut JobCtx<'_>,
) -> Result<JobStep, CommandError> {
    Ok(JobStep::Done)
}

static GI_RUN: CommandDecl = CommandDecl::new(
    "gi.run",
    "Bake the module, then apply what the job made.",
    desc!(crate::commands::NoArgs),
    desc!(crate::commands::NoResult),
    Entry::Background {
        effect: crate::decl::Effect::Edit,
        run: gi_run_job,
    },
)
.examples(ONE)
.plan(plan)
.job(JobPriority::Normal, Resumable::None)
.global()
.applied_at_boundary(done_apply);

/// The end applied of `gi.import`: two slices for each value, the first left for the next pass.
fn gi_import_apply(
    raw: &dyn Reflect,
    _out: &mut dyn Reflect,
    ctx: &mut EditCtx<'_>,
) -> Result<JobStep, CommandError> {
    let value = value_as::<ValueArgs>(raw)
        .ok_or_else(crate::gate::internal)?
        .value;
    let first = ctx.with_module_state::<ToolSlot, _>(|slot| {
        let first = !slot.imported.contains(&value);
        if first {
            slot.imported.push(value);
        }
        first
    })?;
    Ok(if first {
        JobStep::Continue
    } else {
        JobStep::Done
    })
}

static GI_IMPORT: CommandDecl = CommandDecl::new(
    "gi.import",
    "Import a value, then apply it over two passes.",
    desc!(ValueArgs),
    desc!(crate::commands::NoResult),
    Entry::Background {
        effect: crate::decl::Effect::Edit,
        run: gi_run_job,
    },
)
.examples(&[Example {
    args: "{\"value\":1}",
    result: None,
}])
.plan(plan)
.job(JobPriority::Normal, Resumable::None)
.global()
.applied_at_boundary(gi_import_apply);

/// The state handed on by `gi.save_as`: counts its own end.
struct Witness(&'static core::sync::atomic::AtomicUsize);

impl Drop for Witness {
    fn drop(&mut self) {
        self.0.fetch_add(1, core::sync::atomic::Ordering::SeqCst);
    }
}

/// How many states handed on by `gi.save_as` were dropped.
static WITNESSES_DROPPED: core::sync::atomic::AtomicUsize = core::sync::atomic::AtomicUsize::new(0);

fn gi_keep_prepare(
    _raw: &dyn Reflect,
    _out: &mut dyn Reflect,
    ctx: &mut ControlCtx<'_>,
) -> Result<Prepared, CommandError> {
    let witnesses = ctx.with_module_state::<ToolSlot, _>(|slot| slot.witnesses)?;
    Ok(Prepared::Job(Box::new(Witness(witnesses))))
}

/// How many states handed on by `gi.save_as` were dropped, in the host without a runner.
static WITNESSES_DROPPED_UNSTARTED: core::sync::atomic::AtomicUsize =
    core::sync::atomic::AtomicUsize::new(0);

fn gi_keep(
    _raw: &dyn Reflect,
    _out: &mut dyn Reflect,
    ctx: &mut crate::context::PersistCtx<'_>,
) -> HandlerResult {
    if ctx.handed().is_none() {
        return Err(crate::gate::internal());
    }
    Ok(Applied::Done)
}

static GI_KEEP: CommandDecl = CommandDecl::new(
    "gi.save_as",
    "Save the module with a state its preparation hands on.",
    desc!(crate::commands::NoArgs),
    desc!(crate::commands::NoResult),
    Entry::Persist(gi_keep),
)
.examples(ONE)
.plan(plan)
.global()
.prepared_at_boundary(gi_keep_prepare);

static GI_WRITE_SET: CommandSet = CommandSet {
    module: Some(ModuleName("gi")),
    commands: &[&GI_WRITE, &GI_RUN, &GI_KEEP, &GI_IMPORT],
    topics: &[],
};

/// A host of the prepared commands: the registry, its runner and storage, the main track,
/// what the lot lends with its tool.
struct Prepared3 {
    registry: Registry,
    runner: std::sync::Arc<HeldJobs>,
    storage: std::sync::Arc<MemoryStorage>,
    main: Track,
    lent: TestWorld,
    waiting: VecDeque<Box<Envelope>>,
    source: CallSource,
    /// The record of the global commands, opened once.
    record: Option<t3dd_collections::SequencedRing<crate::record::CallRecordEntry>>,
}

impl Prepared3 {
    fn new() -> Outcome<Self> {
        Self::with(&settings(), true, &WITNESSES_DROPPED)
    }

    /// A host with these settings, a runner of jobs or none, and the counter of the states
    /// `gi.save_as` hands on.
    fn with(
        settings: &crate::settings::CommandSettingsValues,
        runs_jobs: bool,
        witnesses: &'static core::sync::atomic::AtomicUsize,
    ) -> Outcome<Self> {
        let storage = std::sync::Arc::new(MemoryStorage::new());
        let shared = std::sync::Arc::clone(&storage);
        let registry = registry_past_bounds(settings, host(true), |builder| {
            builder.with_storage(Box::new(shared));
            builder.add_set(&GI_WRITE_SET)
        })?;
        let runner = std::sync::Arc::new(HeldJobs::default());
        if runs_jobs {
            registry.set_runner(Box::new(std::sync::Arc::clone(&runner)));
        }
        let main = Track::open(&registry, TrackId::MAIN)?;
        let mut lent = TestWorld::lent(&main.limits);
        lent.resources.resources.push(Box::new(ToolSlot {
            tool: Some(7),
            poses: Vec::new(),
            prepares: Vec::new(),
            slices: 0,
            imported: Vec::new(),
            slow_until: 0,
            witnesses,
        }));
        let mut source = interface();
        source.set_grants(crate::endpoint::Grants::interface().grant_all());
        let record = registry.open_global_record();
        Ok(Self {
            record,
            registry,
            runner,
            storage,
            main,
            lent,
            waiting: VecDeque::new(),
            source,
        })
    }

    /// Calls `gi.save` with `value`, queued for the main track.
    fn save(&mut self, value: i64, dry_run: bool) -> Outcome<crate::ids::InvocationId> {
        let args = format!("{{\"value\":{value}}}");
        let request = CallRequest::json("gi.save", &args);
        let request = if dry_run { request.dry_run() } else { request };
        queued(self.registry.call(&mut self.source, request))
    }

    /// One lot of service.
    fn lot(&mut self) -> BoundaryReport {
        service_lot(
            &self.registry,
            &mut self.main,
            &mut self.lent,
            &mut self.waiting,
            self.record.as_mut(),
        )
    }

    /// The budget of the boundary of the main track spent by a first call, queued: the
    /// boundary leaves the calls queued after it.
    fn spend_the_budget_first(&mut self) -> Outcome {
        self.main.budget = BoundaryBudget {
            budget_permille: 1,
            ..BoundaryBudget::with_defaults(1)
        };
        queued(self.registry.call(
            &mut self.source,
            CallRequest::json("demo.set", "{\"value\":3}"),
        ))?;
        Ok(())
    }

    /// One lot of service whose budget is spent before node S2 begins.
    fn late_lot(&mut self) -> BoundaryReport {
        let played = TickIndex(self.main.tick);
        self.main.step(&self.registry);
        let (registry, input) = self.input(played, Some(t3dd_base::Nanos(0)));
        crate::boundary::apply_global_writes(registry, input)
    }

    /// The registry, and what a pass of node S2 takes for the step `tick`, its budget ending
    /// at `budget`.
    fn input(
        &mut self,
        tick: TickIndex,
        budget: Option<t3dd_base::Nanos>,
    ) -> (&Registry, crate::boundary::GlobalInput<'_>) {
        (
            &self.registry,
            crate::boundary::GlobalInput {
                lent: &mut self.lent,
                steps: &mut self.main.history,
                tick,
                waiting: &mut self.waiting,
                ids: &mut self.main.commands.ids,
                record: self.record.as_mut(),
                budget,
            },
        )
    }

    /// The tool, and what the ends applied saw.
    fn slot(&mut self) -> Result<(Option<u32>, Vec<Seen>), CommandError> {
        let slot = self
            .lent
            .resource::<ToolSlot>()
            .ok_or_else(crate::gate::internal)?;
        Ok((slot.tool, slot.poses.clone()))
    }

    /// The jobs waiting in the runner.
    fn jobs(&self) -> usize {
        self.runner.held()
    }

    /// The preparations played so far, by value.
    fn prepares(&mut self) -> Result<Vec<i64>, CommandError> {
        self.lent
            .resource::<ToolSlot>()
            .map(|slot| slot.prepares.clone())
            .ok_or_else(crate::gate::internal)
    }
}

#[test]
fn prepared_resumable_from_a_checkpoint_refused() {
    static RESUMABLE: CommandDecl = CommandDecl::new(
        "gi.save",
        "Write the value, resumable from a checkpoint.",
        desc!(ValueArgs),
        desc!(ValueResult),
        Entry::Background {
            effect: crate::decl::Effect::Persist,
            run: gi_write_run,
        },
    )
    .examples(ONE)
    .plan(gi_write_plan)
    .job(JobPriority::Normal, Resumable::Checkpoint)
    .global()
    .prepared_at_boundary(gi_write_prepare)
    .applied_at_boundary(gi_write_apply);
    static RESUMABLE_SET: CommandSet = CommandSet {
        module: Some(ModuleName("gi")),
        commands: &[&RESUMABLE],
        topics: &[],
    };
    // A resume from a checkpoint would skip the preparation: what it hands on lives in memory.
    let refused = registry_with(&settings(), host(true), |builder| {
        builder.add_set(&RESUMABLE_SET)
    });
    assert_eq!(
        refused.err().map(|error| error.code()),
        Some(codes::DECLARATION_INVALID)
    );
}

#[test]
fn pose_of_a_job_not_prepared_retries_nothing() -> Outcome {
    let mut host = Prepared3::new()?;
    let mut answers = KeptAnswers::default();
    let holder = host.save(1, false)?;
    let waiter = host.save(2, false)?;
    host.lot();
    assert_eq!(
        answer_to(&mut answers, &host.registry, holder)?.status,
        Status::Pending
    );
    assert_eq!(host.registry.later.len(), 1);
    // Lots where no end applied gives anything back: the waiting one is not prepared again.
    host.lot();
    host.lot();
    // A global job that is not prepared ends, and its end is applied at S2; the holder's
    // job, set aside, does not run yet.
    let holding = host.runner.take_first().ok_or("the holder's job")?;
    let ticket = host
        .registry
        .call(&mut host.source, CallRequest::json("gi.run", "{}"));
    assert!(matches!(ticket, CallTicket::Ready(_)));
    host.runner.run_once(&host.registry);
    host.lot();
    host.runner.hold(holding);
    // The waiting one was prepared once, when it came: nothing gave the tool back since.
    assert_eq!(host.prepares()?, [1, 2]);
    assert!(answers.take(&host.registry, waiter).is_none());
    // The holder's end gives it back: the waiting one is prepared once more, and takes it.
    host.runner.run_once(&host.registry);
    host.lot();
    assert_eq!(host.prepares()?, [1, 2, 2]);
    assert_eq!(
        answer_to(&mut answers, &host.registry, waiter)?.status,
        Status::Pending
    );
    Ok(())
}

#[test]
fn waiting_caller_gets_the_final_answer_of_a_prepared_command() -> Outcome {
    let mut host = Prepared3::new()?;
    let mut answers = KeptAnswers::default();
    // A caller that waits: one answer, the final one, once the job is over and its end
    // applied; never `pending` then a second answer.
    let request = CallRequest::json("gi.save", "{\"value\":4}").wait(60_000);
    let call = queued(host.registry.call(&mut host.source, request))?;
    host.lot();
    assert!(answers.take(&host.registry, call).is_none());
    assert!(host.registry.service_waits(&mut host.source).is_empty());
    host.runner.run_once(&host.registry);
    host.lot();
    let done = answer_to(&mut answers, &host.registry, call)?;
    assert_eq!(done.status, Status::Done, "{done:?}");
    assert!(host.registry.service_waits(&mut host.source).is_empty());
    // Past its deadline, the caller hears `pending` and the job, then the final answer.
    let request = CallRequest::json("gi.save", "{\"value\":6}").wait(1);
    let late = queued(host.registry.call(&mut host.source, request))?;
    host.lot();
    assert!(answers.take(&host.registry, late).is_none());
    std::thread::sleep(std::time::Duration::from_millis(5));
    let answered = host.registry.service_waits(&mut host.source);
    let pending = answer_of(&answered, late)?;
    assert_eq!(pending.status, Status::Pending);
    assert!(pending.job.is_some());
    host.runner.run_once(&host.registry);
    host.lot();
    assert_eq!(
        answer_to(&mut answers, &host.registry, late)?.status,
        Status::Done
    );
    Ok(())
}

#[test]
fn pose_in_slices_survives_a_full_global_queue() -> Outcome {
    let mut host = Prepared3::new()?;
    let call = host.save(SLICED, false)?;
    host.lot();
    drain(&host.registry);
    host.runner.run_once(&host.registry);
    // Its first slice: the global queue fills meanwhile, the end goes on at the next pass.
    host.lot();
    assert!(host.registry.global_queue.is_full());
    host.lot();
    let done = answer_to(&mut KeptAnswers::default(), &host.registry, call)?;
    assert_eq!(done.status, Status::Done);
    // The step its first slice recorded is said by the answer after the last.
    assert!(done.undo.is_some(), "{done:?}");
    // Never lost: the tool is back.
    assert_eq!(host.slot()?.0, Some(7));
    Ok(())
}

#[test]
fn handed_state_released_once_the_call_is_over() -> Outcome {
    let mut host = Prepared3::new()?;
    let before = WITNESSES_DROPPED.load(core::sync::atomic::Ordering::SeqCst);
    let ticket = host
        .registry
        .call(&mut host.source, CallRequest::json("gi.save_as", "{}"));
    let call = queued(ticket)?;
    host.lot();
    drain(&host.registry);
    host.runner.run_once(&host.registry);
    // Delivered, not yet read: what the preparation handed on is gone already.
    assert_eq!(
        WITNESSES_DROPPED.load(core::sync::atomic::Ordering::SeqCst),
        before + 1
    );
    assert_eq!(
        answer_to(&mut KeptAnswers::default(), &host.registry, call)?.status,
        Status::Done
    );
    Ok(())
}

#[test]
fn failed_job_keeps_the_step_its_end_recorded() -> Outcome {
    let mut host = Prepared3::new()?;
    let call = host.save(FAILS_WITH_A_STEP, false)?;
    host.lot();
    drain(&host.registry);
    host.runner.run_once(&host.registry);
    host.lot();
    let failed = answer_to(&mut KeptAnswers::default(), &host.registry, call)?;
    assert_eq!(failed.status, Status::Failed);
    assert!(failed.undo.is_some(), "{failed:?}");
    Ok(())
}

#[test]
fn dry_run_plan_says_a_job_starts_even_without_a_file() -> Outcome {
    let mut host = Prepared3::new()?;
    let call = host.save(WRITES_NOTHING, true)?;
    host.lot();
    drain(&host.registry);
    host.runner.run_once(&host.registry);
    host.lot();
    let plan = answer_to(&mut KeptAnswers::default(), &host.registry, call)?
        .result_as::<Plan>()
        .ok_or("a plan")?
        .clone();
    assert!(plan.changes.is_empty());
    assert!(plan.starts_job, "{plan:?}");
    Ok(())
}

#[test]
fn dry_run_plan_leaves_out_the_files_of_a_failed_step() -> Outcome {
    let mut host = Prepared3::new()?;
    let call = host.save(WRITES_THEN_FAILS, true)?;
    host.lot();
    drain(&host.registry);
    host.runner.run_once(&host.registry);
    host.lot();
    let answer = answer_to(&mut KeptAnswers::default(), &host.registry, call)?;
    assert_eq!(answer.status, Status::Failed);
    let plan = answer.result_as::<Plan>().ok_or("a plan")?;
    assert!(plan.changes.is_empty(), "{plan:?}");
    assert_eq!(plan.bytes_written, 0);
    Ok(())
}

#[test]
fn applied_says_its_phase_and_counts_its_rank_by_phase() -> Outcome {
    let mut host = Prepared3::new()?;
    let applied = host
        .registry
        .topic("command.applied")
        .ok_or("command.applied")?;
    host.registry
        .subscribe(crate::ids::SourceId::live(1), &[applied])
        .ok_or("subscribed")?;
    let mut sorter = host.registry.event_sorter().ok_or("a sorter")?;
    // At the boundary of the main track, then at S2, in one lot.
    let _ = host.registry.call(
        &mut host.source,
        CallRequest::json("demo.set", "{\"value\":3}"),
    );
    host.save(0, false)?;
    host.lot();
    host.registry.sort_events(&mut sorter);
    let events = host.registry.read_events(&[applied], 0, 1024).events;
    let word = |name: &str| -> Outcome<u64> {
        Ok(u64::from(host.registry.find(name).ok_or("declared")?.0))
    };
    let (set, save) = (word("demo.set")?, word("gi.save")?);
    let phase_of = |command: u64| {
        events
            .iter()
            .find(|event| event.payload[0] == command)
            .map(|event| (event.payload[2], event.payload[3]))
    };
    // Each first in its phase: the same rank, told apart by the phase.
    assert_eq!(
        phase_of(set),
        Some((0, crate::boundary::APPLIED_AT_BOUNDARY))
    );
    assert_eq!(
        phase_of(save),
        Some((0, crate::boundary::APPLIED_AT_SERVICE))
    );
    Ok(())
}

#[test]
fn prepared_answered_starts_no_job() -> Outcome {
    let mut host = Prepared3::new()?;
    let call = host.save(0, false)?;
    host.lot();
    let envelope = answer_to(&mut KeptAnswers::default(), &host.registry, call)?;
    assert_eq!(envelope.status, Status::Unchanged, "{envelope:?}");
    assert_eq!(envelope.job, None);
    assert_eq!(host.jobs(), 0);
    assert_eq!(host.runner.given(), 0);
    assert_eq!(host.slot()?, (Some(7), Vec::new()));
    Ok(())
}

#[test]
fn prepared_job_hands_state_to_its_apply() -> Outcome {
    let mut host = Prepared3::new()?;
    let mut answers = KeptAnswers::default();
    let call = host.save(5, false)?;
    // At S2: prepared, the tool taken, the job started from there; the caller hears pending.
    host.lot();
    let pending = answer_to(&mut answers, &host.registry, call)?;
    assert_eq!(pending.status, Status::Pending, "{pending:?}");
    let job = pending.job.ok_or("a job")?;
    assert_eq!(host.jobs(), 1);
    assert_eq!(host.slot()?.0, None);
    // The job writes with what was handed on; its end waits for S2.
    host.runner.run_once(&host.registry);
    assert_eq!(
        host.registry.job_info(job).map(|info| info.state),
        Some(JobState::Finishing)
    );
    host.lot();
    let done = answer_to(&mut answers, &host.registry, call)?;
    assert_eq!(done.status, Status::Done, "{done:?}");
    assert_eq!(
        done.result_as::<ValueResult>().map(|result| result.value),
        Some(5)
    );
    assert_eq!(
        host.registry.job_info(job).map(|info| info.state),
        Some(JobState::Finished)
    );
    // The end applied took the tool back.
    assert_eq!(
        host.slot()?,
        (Some(7), vec![(5, JobState::Finished, false)])
    );
    assert_eq!(
        host.storage
            .read(&value_file()?)
            .map_err(crate::persist::io)?,
        b"5"
    );
    Ok(())
}

#[test]
fn prepared_apply_runs_when_its_job_fails() -> Outcome {
    let mut host = Prepared3::new()?;
    let mut answers = KeptAnswers::default();
    // A job that fails.
    let failing = host.save(-1, false)?;
    host.lot();
    let job = answer_to(&mut answers, &host.registry, failing)?
        .job
        .ok_or("a job")?;
    host.runner.run_once(&host.registry);
    host.lot();
    let failed = answer_to(&mut answers, &host.registry, failing)?;
    assert_eq!(failed.status, Status::Failed);
    assert_eq!(failed.error_code(), Some(codes::IO_FAILED));
    assert_eq!(
        host.registry.job_info(job).map(|info| info.state),
        Some(JobState::Failed)
    );
    assert_eq!(host.slot()?, (Some(7), vec![(-1, JobState::Failed, false)]));
    // A job cancelled before it ran.
    let cancelled = host.save(3, false)?;
    host.lot();
    let job = answer_to(&mut answers, &host.registry, cancelled)?
        .job
        .ok_or("a job")?;
    assert_eq!(host.registry.cancel_job(job).ok(), Some(true));
    host.runner.run_once(&host.registry);
    host.lot();
    let stopped = answer_to(&mut answers, &host.registry, cancelled)?;
    assert_eq!(stopped.error_code(), Some(codes::CANCELLED));
    assert_eq!(
        host.registry.job_info(job).map(|info| info.state),
        Some(JobState::Cancelled)
    );
    let (tool, poses) = host.slot()?;
    assert_eq!(tool, Some(7));
    assert_eq!(poses.last(), Some(&(3, JobState::Cancelled, false)));
    // Nothing written by either.
    assert!(!host.storage.exists(&value_file()?));
    Ok(())
}

/// A job that failed before the stop of the host, its end not applied by a lot, is told failed
/// with its own error, never cancelled. Fault posed: every end left cancelled → the error of the
/// storage is lost.
#[test]
fn a_failure_not_applied_at_the_stop_stays_a_failure() -> Outcome {
    let mut host = Prepared3::new()?;
    let mut answers = KeptAnswers::default();
    let failing = host.save(-1, false)?;
    host.lot();
    let job = answer_to(&mut answers, &host.registry, failing)?
        .job
        .ok_or("a job")?;
    host.runner.run_once(&host.registry);
    assert_eq!(host.registry.end_jobs_left(), 1);
    let failed = answer_to(&mut answers, &host.registry, failing)?;
    assert_eq!(failed.error_code(), Some(codes::IO_FAILED));
    assert_eq!(
        host.registry.job_info(job).map(|info| info.state),
        Some(JobState::Failed)
    );
    Ok(())
}

#[test]
fn prepared_later_waits_without_a_lot_and_keeps_order() -> Outcome {
    let mut host = Prepared3::new()?;
    let first = host.save(1, false)?;
    let second = host.save(2, false)?;
    let third = host.save(3, false)?;
    host.lot();
    let out = drain(&host.registry);
    assert_eq!(answer_of(&out, first)?.status, Status::Pending);
    // The two others wait for the tool: no answer, and nothing that makes a lot run.
    assert!(answer_of(&out, second).is_err() && answer_of(&out, third).is_err());
    assert_eq!(host.registry.later.len(), 2);
    assert!(host.registry.global_queue.is_empty());
    assert!(
        host.registry
            .track(TrackId::MAIN)
            .is_some_and(|inbound| inbound.inbound.is_empty())
    );
    // A lot that nothing changed: they wait still, in their order.
    host.lot();
    assert!(drain(&host.registry).is_empty());
    assert_eq!(host.registry.later.len(), 2);
    // The first job ends; a newer call comes before the lot that applies its end.
    host.runner.run_once(&host.registry);
    let fourth = host.save(4, false)?;
    host.lot();
    let out = drain(&host.registry);
    assert_eq!(answer_of(&out, first)?.status, Status::Done);
    // Right after the end applied, the oldest waiting one takes the tool; the newer waits
    // behind the older.
    assert_eq!(answer_of(&out, second)?.status, Status::Pending);
    assert!(answer_of(&out, third).is_err() && answer_of(&out, fourth).is_err());
    assert_eq!(host.registry.later.len(), 2);
    for _ in 0..3 {
        host.runner.run_once(&host.registry);
        host.lot();
    }
    let (tool, poses) = host.slot()?;
    assert_eq!(tool, Some(7));
    let order: Vec<i64> = poses.iter().map(|(value, _, _)| *value).collect();
    assert_eq!(order, [1, 2, 3, 4]);
    assert!(host.registry.later.is_empty());
    Ok(())
}

#[test]
fn dry_run_job_writes_no_file() -> Outcome {
    let mut host = Prepared3::new()?;
    let mut answers = KeptAnswers::default();
    let before = host.storage.snapshot();
    let call = host.save(9, true)?;
    host.lot();
    let pending = answer_to(&mut answers, &host.registry, call)?;
    assert_eq!(pending.status, Status::Pending, "{pending:?}");
    // A dry run takes nothing: the tool stays.
    assert_eq!(host.slot()?.0, Some(7));
    host.runner.run_once(&host.registry);
    host.lot();
    let answer = answer_to(&mut answers, &host.registry, call)?;
    assert!(answer.dry_run);
    assert_eq!(answer.status, Status::Done, "{answer:?}");
    let plan = answer.result_as::<Plan>().ok_or("the answer is a plan")?;
    assert_eq!(plan.summary, "writes 9");
    assert_eq!(
        plan.changes,
        [format!("writes {} (1 bytes)", value_file()?)]
    );
    assert_eq!(plan.bytes_written, 1);
    assert!(plan.starts_job);
    // Nothing written, by `replace_files` nor by hand; the end applied knew the dry run.
    assert_eq!(host.storage.snapshot(), before);
    assert_eq!(host.slot()?, (Some(7), vec![(9, JobState::Finished, true)]));
    Ok(())
}

/// Settings with `change` made.
fn settings_with(
    change: impl FnOnce(&mut crate::settings::CommandSettingsValues),
) -> crate::settings::CommandSettingsValues {
    let mut values = settings();
    change(&mut values);
    values
}

/// A registry of the foundation and the module `demo`, its queues at their least.
fn least_queues_registry() -> Result<Registry, crate::error::RegistrationError> {
    registry_with(&settings_with(least_queues), host(true), |_| Ok(()))
}

#[test]
fn deadline_before_the_job_starts_names_no_job() -> Outcome {
    let mut host = Prepared3::new()?;
    let mut answers = KeptAnswers::default();
    // The tool is held: the next call waits at S2, its job not started.
    host.save(1, false)?;
    let request = CallRequest::json("gi.save", "{\"value\":2}").wait(1);
    let call = queued(host.registry.call(&mut host.source, request))?;
    host.lot();
    assert_eq!(host.registry.later.len(), 1);
    std::thread::sleep(std::time::Duration::from_millis(5));
    let answered = host.registry.service_waits(&mut host.source);
    let pending = answer_of(&answered, call)?;
    assert_eq!(pending.status, Status::Pending);
    // No number of a job that does not exist: `job.status` and `job.cancel` are never fooled.
    assert_eq!(pending.job, None, "{pending:?}");
    drain(&host.registry);
    // The tool comes back: its job starts after the deadline, and a second `pending` tells
    // the caller the job.
    host.runner.run_once(&host.registry);
    host.lot();
    let told = answer_to(&mut answers, &host.registry, call)?;
    assert_eq!(told.status, Status::Pending, "{told:?}");
    let job = told.job.ok_or("the job, told")?;
    // Then the end, which the job tells as `job.wait` and `job.status` read it.
    host.runner.run_once(&host.registry);
    host.lot();
    let done = answer_to(&mut answers, &host.registry, call)?.status;
    assert_eq!(done, Status::Done);
    assert_eq!(host.registry.job_report(job).state, "finished");
    // Never a `pending` after the final answer.
    assert!(host.registry.service_waits(&mut host.source).is_empty());
    Ok(())
}

#[test]
fn refused_at_the_gate_leaves_no_wait() -> Outcome {
    let mut host = Prepared3::with(
        &settings_with(|values| {
            values.inbound_capacity = crate::settings::bounds::INBOUND_CAPACITY_LEAST;
            values.max_waiting_calls = crate::settings::bounds::MAX_WAITING_CALLS_LEAST;
        }),
        true,
        &WITNESSES_DROPPED,
    )?;
    // The queue of the main track is full, at its least places: the waiting call is refused
    // at once.
    for value in 0..crate::settings::bounds::INBOUND_CAPACITY_LEAST {
        host.save(i64::from(value), false)?;
    }
    let request = CallRequest::json("gi.save", "{\"value\":-1}").wait(60_000);
    let refused = request_at_once(&host.registry, &mut host.source, request)?;
    assert_eq!(refused.error_code(), Some(codes::BUSY));
    assert!(host.source.waits.is_empty(), "{:?}", host.source.waits);
    // Its place among the waits is free for the next call that waits.
    host.lot();
    let request = CallRequest::json("gi.save", "{\"value\":3}").wait(60_000);
    let third = queued(host.registry.call(&mut host.source, request))?;
    assert_eq!(host.source.waits.len(), 1);
    assert_eq!(host.source.waits[0].invocation, third);
    Ok(())
}

#[test]
fn oldest_call_takes_the_last_place_of_job() -> Outcome {
    let mut host = Prepared3::with(
        &settings_with(|values| values.job_max_running = 1),
        true,
        &WITNESSES_DROPPED,
    )?;
    // One place of job: the call that came first takes it at S2, whether the later one
    // waits or not.
    let first = host.save(1, false)?;
    let request = CallRequest::json("gi.save", "{\"value\":2}").wait(60_000);
    let second = queued(host.registry.call(&mut host.source, request))?;
    host.lot();
    let out = drain(&host.registry);
    let started = answer_of(&out, first)?;
    assert_eq!(started.status, Status::Pending, "{started:?}");
    assert!(started.job.is_some());
    assert!(answer_of(&out, second).is_err());
    assert_eq!(host.registry.later.len(), 1);
    // Then the second, once the first gave the tool and its place back.
    host.runner.run_once(&host.registry);
    host.lot();
    host.runner.run_once(&host.registry);
    host.lot();
    assert_eq!(
        answer_to(&mut KeptAnswers::default(), &host.registry, second)?.status,
        Status::Done
    );
    Ok(())
}

#[test]
fn preparation_warnings_reach_the_final_answer() -> Outcome {
    let mut host = Prepared3::new()?;
    let args = format!("{{\"value\":{WARNS}}}");
    let request = CallRequest::json("gi.save", &args).wait(60_000);
    let call = queued(host.registry.call(&mut host.source, request))?;
    host.lot();
    host.runner.run_once(&host.registry);
    host.lot();
    let done = answer_to(&mut KeptAnswers::default(), &host.registry, call)?;
    assert_eq!(done.status, Status::Done);
    assert!(
        done.warnings.codes().contains(&codes::DUPLICATE),
        "{:?}",
        done.warnings
    );
    Ok(())
}

#[test]
fn handed_state_released_when_the_job_cannot_start() -> Outcome {
    // No runner of jobs: the job of `gi.save_as` cannot start, and it has no end applied.
    let mut host = Prepared3::with(&settings(), false, &WITNESSES_DROPPED_UNSTARTED)?;
    let before = WITNESSES_DROPPED_UNSTARTED.load(core::sync::atomic::Ordering::SeqCst);
    let call = queued(
        host.registry
            .call(&mut host.source, CallRequest::json("gi.save_as", "{}")),
    )?;
    host.lot();
    // Answered and not yet read: what the preparation handed on is gone already.
    assert_eq!(
        WITNESSES_DROPPED_UNSTARTED.load(core::sync::atomic::Ordering::SeqCst),
        before + 1
    );
    assert_eq!(
        answer_to(&mut KeptAnswers::default(), &host.registry, call)?.status,
        Status::Failed
    );
    Ok(())
}

/// A job of test: the word of its handle in a wait.
fn some_job() -> crate::ids::JobId {
    crate::ids::JobId::from_raw(handle_at(3))
}

#[test]
fn wait_on_a_prepared_command_decides_each_change_once() {
    use crate::jobs::{AtDeadline, PreparedWait};
    // The call ends before the deadline: nothing at the deadline.
    let wait = PreparedWait::new();
    wait.finished();
    assert_eq!(wait.at_deadline(), AtDeadline::Nothing);
    // The deadline before the job: `pending` without a job, then the start says it came late.
    let wait = PreparedWait::new();
    assert_eq!(wait.at_deadline(), AtDeadline::Pending(None));
    assert!(!wait.started(some_job()));
    assert_eq!(wait.at_deadline(), AtDeadline::Nothing);
    // The job first: the deadline names it, once.
    let wait = PreparedWait::new();
    assert!(wait.started(some_job()));
    assert_eq!(wait.at_deadline(), AtDeadline::Pending(Some(some_job())));
    assert_eq!(wait.at_deadline(), AtDeadline::Nothing);
    // The job, then the end: nothing at the deadline.
    let wait = PreparedWait::new();
    assert!(wait.started(some_job()));
    wait.finished();
    assert_eq!(wait.at_deadline(), AtDeadline::Nothing);
}

#[test]
fn deadline_racing_the_end_never_answers_after_it() -> Outcome {
    use crate::jobs::{AtDeadline, PreparedWait};
    use core::sync::atomic::{AtomicBool, Ordering};
    // Node S2 ends the call (its final envelope goes out after), while the caller's deadline
    // passes, on two threads, again and again: a `pending` decided once the final envelope
    // was out would be one after the final answer.
    const ROUNDS: usize = 2_000;
    for _ in 0..ROUNDS {
        let wait = PreparedWait::new();
        let final_out = AtomicBool::new(false);
        let (ended_before, decided) = std::thread::scope(|scope| {
            let caller = scope.spawn(|| {
                let ended_before = final_out.load(Ordering::SeqCst);
                (ended_before, wait.at_deadline())
            });
            wait.finished();
            final_out.store(true, Ordering::SeqCst);
            caller.join()
        })
        .map_err(|_| "the caller's thread ends")?;
        if let AtDeadline::Pending(job) = decided {
            assert!(!ended_before, "a `pending` after the final answer");
            assert_eq!(job, None);
        }
        // Whatever the order, once the call ended no later deadline answers.
        assert_eq!(wait.at_deadline(), AtDeadline::Nothing);
    }
    Ok(())
}

/// An edit applied over two boundaries, recording its step at the first only.
fn gi_slice_set(
    _raw: &dyn Reflect,
    _out: &mut dyn Reflect,
    ctx: &mut EditCtx<'_>,
) -> HandlerResult {
    let world = world_of(ctx.world())?;
    if world.value == 0 {
        world.value = 1;
        ctx.pushed(UndoRef {
            document: DocumentId::from_raw(handle_at(0)),
            step: crate::ids::StepNumber(3),
        });
        ctx.again();
    }
    Ok(Applied::Done)
}

static GI_SLICE_SET: CommandDecl = CommandDecl::new(
    "gi.slice.set",
    "Set the value over two boundaries.",
    desc!(crate::commands::NoArgs),
    desc!(crate::commands::NoResult),
    Entry::Edit(gi_slice_set),
)
.examples(ONE)
.plan(plan)
.undo(crate::decl::UndoKind::Step)
.takes_several_boundaries(true);

static GI_SLICE_SET_OF: CommandSet = CommandSet {
    module: Some(ModuleName("gi")),
    commands: &[&GI_SLICE_SET],
    topics: &[],
};

#[test]
fn step_of_a_first_run_at_a_boundary_is_said_by_the_answer() -> Outcome {
    let registry = registry_with(&settings(), host(true), |builder| {
        builder.add_set(&GI_SLICE_SET_OF)
    })?;
    let mut track = Track::open(&registry, TrackId::MAIN)?;
    let mut source = interface();
    source.set_grants(crate::endpoint::Grants::interface().grant_all());
    let envelope = call_on_track(
        &registry,
        &mut track,
        &mut source,
        CallRequest::json("gi.slice.set", "{}"),
    )?;
    assert_eq!(envelope.status, Status::Done, "{envelope:?}");
    assert!(envelope.undo.is_some(), "{envelope:?}");
    Ok(())
}

/// The answers of `call` among `out`, in their order: the status, and whether a job is named.
fn answers_of(out: &[Box<Envelope>], call: crate::ids::InvocationId) -> Vec<(Status, bool)> {
    out.iter()
        .filter(|envelope| envelope.invocation == call)
        .map(|envelope| (envelope.status, envelope.job.is_some()))
        .collect()
}

/// A host whose outbound queue has a single place.
fn host_with_one_place_out(
    witnesses: &'static core::sync::atomic::AtomicUsize,
) -> Outcome<Prepared3> {
    Prepared3::with(
        &settings_with(|values| values.outbound_capacity = 1),
        true,
        witnesses,
    )
}

#[test]
fn second_pending_goes_out_before_the_final_answer() -> Outcome {
    let mut host = host_with_one_place_out(&WITNESSES_DROPPED)?;
    // The tool is held: the waiting call waits at S2, and its deadline passes before its
    // job starts.
    host.save(1, false)?;
    let request = CallRequest::json("gi.save", "{\"value\":2}").wait(1);
    let call = queued(host.registry.call(&mut host.source, request))?;
    host.lot();
    drain(&host.registry);
    std::thread::sleep(std::time::Duration::from_millis(5));
    let first = host.registry.service_waits(&mut host.source);
    assert_eq!(answer_of(&first, call)?.job, None);
    // The holder's end takes the one place of the outbound queue as the waiting call's job
    // would start; the reader then takes it, and the place is free again.
    host.runner.run_once(&host.registry);
    host.lot();
    host.registry.take_outbound().ok_or("the holder's end")?;
    let mut answers = Vec::new();
    for _ in 0..2 {
        host.runner.run_once(&host.registry);
        host.lot();
        answers.extend(answers_of(&drain(&host.registry), call));
    }
    // `pending` with its job, then the final answer: never the other way round.
    assert_eq!(answers, [(Status::Pending, true), (Status::Done, true)]);
    assert!(host.registry.later.is_empty() && host.registry.held_starts.is_empty());
    Ok(())
}

/// How many states handed on by `gi.save_as` were dropped, in the host whose outbound queue
/// has a single place.
static WITNESSES_DROPPED_HELD: core::sync::atomic::AtomicUsize =
    core::sync::atomic::AtomicUsize::new(0);

#[test]
fn prepared_job_starts_once_its_pending_is_out() -> Outcome {
    let mut host = host_with_one_place_out(&WITNESSES_DROPPED_HELD)?;
    // The one place of the outbound queue is taken when S2 would start the job.
    host.registry
        .outbound
        .push(filler())
        .map_err(|_| "a place out")?;
    let call = queued(
        host.registry
            .call(&mut host.source, CallRequest::json("gi.save_as", "{}")),
    )?;
    host.lot();
    // Its job waits for room for its `pending`, with what its preparation handed on.
    assert_eq!(host.jobs(), 0);
    assert_eq!(host.registry.held_starts.len(), 1);
    assert_eq!(
        WITNESSES_DROPPED_HELD.load(core::sync::atomic::Ordering::SeqCst),
        0
    );
    let mut answers = Vec::new();
    for _ in 0..3 {
        host.runner.run_once(&host.registry);
        answers.extend(answers_of(&drain(&host.registry), call));
        host.lot();
    }
    // Its job ends with no end applied: its answer leaves from the job's thread, and still
    // comes after its `pending`.
    assert_eq!(answers, [(Status::Pending, true), (Status::Done, true)]);
    assert_eq!(
        WITNESSES_DROPPED_HELD.load(core::sync::atomic::Ordering::SeqCst),
        1
    );
    Ok(())
}

#[test]
fn deadline_during_the_end_applied_names_the_job() -> Outcome {
    let mut host = Prepared3::new()?;
    let args = format!("{{\"value\":{SLICED}}}");
    let request = CallRequest::json("gi.save", &args).wait(1);
    let call = queued(host.registry.call(&mut host.source, request))?;
    let mut answers = KeptAnswers::default();
    // The job starts before the deadline: the caller follows it.
    host.lot();
    assert!(answers.take(&host.registry, call).is_none());
    // The job is over; its end applied goes on over two passes, past the deadline.
    host.runner.run_once(&host.registry);
    host.lot();
    std::thread::sleep(std::time::Duration::from_millis(5));
    let answered = host.registry.service_waits(&mut host.source);
    let pending = answer_of(&answered, call)?;
    assert_eq!(pending.status, Status::Pending);
    let job = pending.job.ok_or("the job, told at the deadline")?;
    host.lot();
    let done = answer_to(&mut answers, &host.registry, call)?;
    assert_eq!(done.status, Status::Done);
    assert_eq!(done.job, Some(job));
    assert!(host.registry.service_waits(&mut host.source).is_empty());
    Ok(())
}

#[test]
fn preparation_answering_pending_alone_is_refused() -> Outcome {
    let mut host = Prepared3::new()?;
    let call = host.save(ANSWERS_PENDING, false)?;
    host.lot();
    let refused = answer_to(&mut KeptAnswers::default(), &host.registry, call)?;
    assert_eq!(refused.status, Status::Failed, "{refused:?}");
    assert_eq!(refused.error_code(), Some(codes::PREPARED_ANSWER_INVALID));
    assert_eq!(host.jobs(), 0);
    assert!(host.registry.later.is_empty());
    Ok(())
}

#[test]
fn unknown_command_in_the_global_queue_is_answered() -> Outcome {
    let mut host = Prepared3::new()?;
    let call = crate::ids::InvocationId {
        source: crate::ids::SourceId::live(9),
        seq: 1,
    };
    let stray = Box::new(Envelope::new(
        call,
        TrackId::MAIN,
        crate::ids::CallOrigin::Local,
        crate::ids::Author::FIRST_PERSON,
    ));
    host.registry
        .global_queue
        .push(stray)
        .map_err(|_| "a place")?;
    host.lot();
    assert_eq!(
        answer_to(&mut KeptAnswers::default(), &host.registry, call)?.error_code(),
        Some(codes::INTERNAL)
    );
    Ok(())
}

/// The one place of the outbound queue, taken.
fn fill_the_place_out(host: &Prepared3) -> Outcome {
    host.registry
        .outbound
        .push(filler())
        .map_err(|_| "a place out")?;
    Ok(())
}

/// The conductor of test: it runs the service lot only when the registry says global work
/// waits, as the frame loop does; whether it ran.
fn conduct(host: &mut Prepared3) -> bool {
    if !host.registry.global_work() {
        return false;
    }
    host.lot();
    true
}

/// How many times the conductor was woken.
pub(super) fn wakes_of(wakes: &core::sync::atomic::AtomicUsize) -> usize {
    wakes.load(core::sync::atomic::Ordering::SeqCst)
}

#[test]
fn deposit_wakes_the_service() -> Outcome {
    let places = crate::settings::bounds::INBOUND_CAPACITY_LEAST;
    let registry = registry_with(
        &settings_with(|values| values.inbound_capacity = places),
        host(true),
        |builder| builder.add_set(&GI_SET_OF).map(|_| ()),
    )?;
    let mut main = Track::open(&registry, TrackId::MAIN)?;
    let other = TrackId::from_raw(1);
    let _other = Track::open(&registry, other)?;
    let wakes = count_service_wakes(&registry);
    let mut source = interface();
    let mut set = |value: u32, track: TrackId, name: &str| {
        registry.call(
            &mut source,
            CallRequest::json(name, &format!("{{\"value\":{value}}}")).on(track),
        )
    };
    // A call of a track other than the main one.
    queued(set(0, other, "demo.set"))?;
    assert_eq!(wakes_of(&wakes), 1);
    // A call of the main track: its queue is read apart, its wake is its own.
    queued(set(1, TrackId::MAIN, "demo.set"))?;
    assert_eq!(wakes_of(&wakes), 2);
    // The boundary of the main track reads its queue.
    main.step(&registry);
    // A global command, called on another track: it enters the queue of the main track.
    queued(set(2, other, "gi.set"))?;
    assert_eq!(wakes_of(&wakes), 3);
    main.step(&registry);
    // The queue of the main track filled after a read: one wake for all its calls.
    for value in 0..places {
        queued(set(value, TrackId::MAIN, "demo.set"))?;
    }
    assert_eq!(wakes_of(&wakes), 4);
    // The mark lowered as before a read, the queue full: a call refused wakes nobody.
    registry.calls_about_to_be_read(registry.track(TrackId::MAIN).ok_or("the main track")?);
    let refused = set(0, TrackId::MAIN, "demo.set")
        .ready()
        .ok_or("the call past the capacity is answered at once")?;
    assert_eq!(refused.error_code(), Some(codes::BUSY));
    assert_eq!(wakes_of(&wakes), 4);
    Ok(())
}

#[test]
fn deposits_between_two_reads_wake_once() -> Outcome {
    let registry = registry()?;
    let mut main = Track::open(&registry, TrackId::MAIN)?;
    let wakes = count_service_wakes(&registry);
    let mut source = interface();
    let mut deposit = |value: u32| {
        queued(registry.call(
            &mut source,
            CallRequest::json("demo.set", &format!("{{\"value\":{value}}}")),
        ))
    };
    // Several deposits between two reads of the queue: one wake.
    for value in 0..3 {
        deposit(value)?;
    }
    assert_eq!(wakes_of(&wakes), 1);
    // The boundary reads the queue: a deposit after it wakes again, once.
    main.step(&registry);
    for value in 3..6 {
        deposit(value)?;
    }
    assert_eq!(wakes_of(&wakes), 2);
    main.step(&registry);
    // The mark lowered by that step, a read about to begin again with nothing deposited
    // changes nothing: the next deposit wakes once, and the next step reads it.
    registry.calls_about_to_be_read(registry.track(TrackId::MAIN).ok_or("the main track")?);
    deposit(6)?;
    assert_eq!(wakes_of(&wakes), 3);
    assert_eq!(main.step(&registry).applied, 1);
    Ok(())
}

/// A waker of the tests that notes, when it is called, how many calls wait in the queue of
/// the main track and in the global queue.
struct QueueReadingWaker {
    registry: std::sync::Weak<Registry>,
    seen: std::sync::Arc<std::sync::Mutex<Vec<(usize, usize)>>>,
}

impl crate::registry::ServiceWaker for QueueReadingWaker {
    fn wake(&self) {
        let held = self.registry.upgrade().map(|registry| {
            (
                registry
                    .track(TrackId::MAIN)
                    .map_or(0, |main| main.inbound.len()),
                registry.global_queue.len(),
            )
        });
        if let (Some(held), Ok(mut seen)) = (held, self.seen.lock()) {
            seen.push(held);
        }
    }
}

/// A job of its track whose end is applied at the boundary of the track.
static GI_TRACK_RUN: CommandDecl = CommandDecl::new(
    "gi.track.run",
    "Run a job of its track, then apply what it made at its boundary.",
    desc!(crate::commands::NoArgs),
    desc!(crate::commands::NoResult),
    Entry::Background {
        effect: crate::decl::Effect::Edit,
        run: gi_run_job,
    },
)
.examples(ONE)
.plan(plan)
.job(JobPriority::Normal, Resumable::None)
.applied_at_boundary(done_apply);

/// A job of its track whose end is applied at the boundary of the track in two slices.
static GI_TRACK_IMPORT: CommandDecl = CommandDecl::new(
    "gi.track.import",
    "Import a value on its track, then apply it over two boundaries.",
    desc!(ValueArgs),
    desc!(crate::commands::NoResult),
    Entry::Background {
        effect: crate::decl::Effect::Edit,
        run: gi_run_job,
    },
)
.examples(&[Example {
    args: "{\"value\":1}",
    result: None,
}])
.plan(plan)
.job(JobPriority::Normal, Resumable::None)
.applied_at_boundary(gi_import_apply);

/// The jobs whose ends enter a queue: of their track, or the global one.
static GI_ENDS_SET: CommandSet = CommandSet {
    module: Some(ModuleName("gi")),
    commands: &[&GI_RUN, &GI_TRACK_RUN, &GI_TRACK_IMPORT],
    topics: &[],
};

/// A registry of the jobs whose ends enter a queue, run by the runner of the tests.
fn ends_registry() -> Outcome<(Registry, std::sync::Arc<HeldJobs>)> {
    let registry = registry_with(&settings(), host(true), |builder| {
        builder.add_set(&GI_ENDS_SET)
    })?;
    let runner = held_jobs(&registry);
    Ok((registry, runner))
}

/// Starts the job of `name`: its envelope says it is pending. Its job.
fn start_job(
    registry: &Registry,
    source: &mut CallSource,
    name: &str,
) -> Outcome<crate::ids::JobId> {
    let started = called_at_once(registry, source, name, "{}")?;
    assert_eq!(started.status, Status::Pending, "{started:?}");
    Ok(started.job.ok_or("a job")?)
}

#[test]
fn the_call_is_queued_before_the_wake() -> Outcome {
    let (registry, runner) = ends_registry()?;
    let registry = std::sync::Arc::new(registry);
    let mut main = Track::open(&registry, TrackId::MAIN)?;
    let seen = std::sync::Arc::new(std::sync::Mutex::new(Vec::new()));
    registry.set_service_waker(Box::new(QueueReadingWaker {
        registry: std::sync::Arc::downgrade(&registry),
        seen: std::sync::Arc::clone(&seen),
    }));
    let seen_now = || seen.lock().map(|seen| seen.clone()).unwrap_or_default();
    let mut source = interface();
    // The gate: the call is in the queue of the main track when the wake goes.
    queued(registry.call(&mut source, CallRequest::json("demo.set", "{\"value\":1}")))?;
    assert_eq!(seen_now(), [(1, 0)]);
    main.step(&registry);
    // The end of a job of the main track: in that queue when the wake goes.
    start_job(&registry, &mut source, "gi.track.run")?;
    while runner.run_once(&registry) > 0 {}
    assert_eq!(seen_now(), [(1, 0), (1, 0)]);
    main.step(&registry);
    // The end of a global job: in the global queue when the wake goes.
    start_job(&registry, &mut source, "gi.run")?;
    while runner.run_once(&registry) > 0 {}
    assert_eq!(seen_now(), [(1, 0), (1, 0), (0, 1)]);
    Ok(())
}

#[test]
fn a_track_job_end_wakes_the_service() -> Outcome {
    let (registry, runner) = ends_registry()?;
    let _main = Track::open(&registry, TrackId::MAIN)?;
    let wakes = count_service_wakes(&registry);
    let mut source = interface();
    // Starting the job deposits nothing.
    start_job(&registry, &mut source, "gi.track.run")?;
    assert_eq!(wakes_of(&wakes), 0);
    // Its end enters the queue of its track, the main one, and wakes the service.
    while runner.run_once(&registry) > 0 {}
    assert_eq!(
        registry.track(TrackId::MAIN).map(|main| main.inbound.len()),
        Some(1)
    );
    assert_eq!(wakes_of(&wakes), 1);
    Ok(())
}

#[test]
fn a_global_job_end_left_by_a_full_queue_comes_back_at_rest() -> Outcome {
    let (registry, runner) = ends_registry()?;
    let mut main = Track::open(&registry, TrackId::MAIN)?;
    let mut lent = TestWorld::lent(&main.limits);
    let mut waiting = VecDeque::new();
    let mut source = interface();
    start_job(&registry, &mut source, "gi.run")?;
    // The global queue full when the job ends.
    while registry.global_queue.push(filler()).is_ok() {}
    let wakes = count_service_wakes(&registry);
    while runner.run_once(&registry) > 0 {}
    // The service is asked for it at once, nothing else coming.
    assert_eq!(wakes_of(&wakes), 1);
    // The lot it asked for applies the end and answers the call.
    service_lot(&registry, &mut main, &mut lent, &mut waiting, None);
    let out = drain(&registry);
    assert!(
        out.iter()
            .any(|envelope| envelope.job.is_some() && envelope.status == Status::Done),
        "{out:?}"
    );
    Ok(())
}

#[test]
fn a_reopened_track_starts_with_its_mark_down() -> Outcome {
    let registry = registry()?;
    let _main = Track::open(&registry, TrackId::MAIN)?;
    let wakes = count_service_wakes(&registry);
    let mut source = interface();
    let mut deposit =
        || queued(registry.call(&mut source, CallRequest::json("demo.set", "{\"value\":1}")));
    // A deposit raises the mark; the track closes before any read of its queue.
    deposit()?;
    assert_eq!(wakes_of(&wakes), 1);
    registry.close_track(TrackId::MAIN);
    // Opened again, its new boundary owes nothing: the first deposit wakes.
    let _reopened = Track::open(&registry, TrackId::MAIN)?;
    deposit()?;
    assert_eq!(wakes_of(&wakes), 2);
    Ok(())
}

#[test]
fn ends_of_global_jobs_wake_once_without_a_main_track() -> Outcome {
    let (registry, runner) = ends_registry()?;
    let wakes = count_service_wakes(&registry);
    let mut source = interface();
    // No place for the main track: the ends of global jobs wake the service all the same,
    // through the mark of the global work, which needs no track: once between two passes.
    for _ in 0..2 {
        start_job(&registry, &mut source, "gi.run")?;
        while runner.run_once(&registry) > 0 {}
    }
    assert_eq!(registry.global_queue.len(), 2);
    assert_eq!(wakes_of(&wakes), 1);
    Ok(())
}

#[test]
fn a_track_never_opened_wakes_as_is() -> Outcome {
    let registry = registry()?;
    let wakes = count_service_wakes(&registry);
    // A track whose place was never opened has no mark that a boundary would lower: each wake
    // through it goes as it is.
    let never_opened = TrackId::from_raw(7);
    assert!(
        registry
            .tracks
            .get(usize::from(never_opened.to_raw()))
            .is_none()
    );
    registry.wake_service_on(never_opened);
    registry.wake_service_on(never_opened);
    assert_eq!(wakes_of(&wakes), 2);
    Ok(())
}

/// Fills the outbound queue with envelopes that only take a place.
fn fill_the_outbound_queue(registry: &Registry) {
    while registry.outbound.push(filler()).is_ok() {}
}

#[test]
fn calls_left_by_a_boundary_ask_for_the_service_again() -> Outcome {
    let places = crate::settings::bounds::INBOUND_CAPACITY_LEAST;
    let registry = least_queues_registry()?;
    let mut main = Track::open(&registry, TrackId::MAIN)?;
    let wakes = count_service_wakes(&registry);
    let mut source = interface();
    let mut call =
        |name: &str, args: &str| queued(registry.call(&mut source, CallRequest::json(name, args)));
    // Calls cut by the budget: the boundary asks for the next lot itself, until none is left.
    let unbounded = main.budget;
    main.budget = BoundaryBudget {
        budget_permille: 1,
        ..BoundaryBudget::with_defaults(1)
    };
    for _ in 0..3 {
        call("demo.set", "{\"value\":1}")?;
    }
    assert_eq!(wakes_of(&wakes), 1);
    assert_eq!(main.step(&registry).applied, 1);
    assert_eq!(wakes_of(&wakes), 2);
    main.step(&registry);
    assert_eq!(wakes_of(&wakes), 3);
    main.step(&registry);
    assert_eq!(wakes_of(&wakes), 3, "nothing left, nothing asked");
    main.budget = unbounded;
    // An answer waiting for room in the outbound queue: only a take frees it, and that take
    // wakes the service, once.
    fill_the_outbound_queue(&registry);
    call("demo.set", "{\"value\":2}")?;
    assert_eq!(wakes_of(&wakes), 4);
    main.step(&registry);
    assert_eq!(
        wakes_of(&wakes),
        4,
        "the outbound queue full, no lot can go on"
    );
    registry.take_outbound().ok_or("an envelope out")?;
    assert_eq!(wakes_of(&wakes), 5);
    registry.take_outbound().ok_or("an envelope out")?;
    assert_eq!(
        wakes_of(&wakes),
        5,
        "one wake for the one boundary that asked"
    );
    main.step(&registry);
    assert_eq!(wakes_of(&wakes), 5);
    drain(&registry);
    // Calls left because the reads given to node 2 hold every place: node 2 plays them in
    // the step, and the boundary asks for the next lot.
    for _ in 0..places {
        call("demo.get", "{}")?;
    }
    assert_eq!(wakes_of(&wakes), 6);
    main.step_leaving_reads(&registry);
    call("demo.set", "{\"value\":3}")?;
    assert_eq!(wakes_of(&wakes), 7);
    main.step_leaving_reads(&registry);
    assert_eq!(wakes_of(&wakes), 8);
    main.step(&registry);
    assert_eq!(wakes_of(&wakes), 9);
    main.step(&registry);
    assert_eq!(wakes_of(&wakes), 9);
    assert_eq!(main.world.value, 3);
    Ok(())
}

/// Runs a lot for each wake not served yet, as a host that sleeps between its lots: how many
/// ran, at most `most`.
fn lots_while_woken(
    registry: &Registry,
    main: &mut Track,
    wakes: &core::sync::atomic::AtomicUsize,
    served: &mut usize,
    most: usize,
) -> usize {
    let mut lots = 0;
    while *served < wakes_of(wakes) && lots < most {
        *served = wakes_of(wakes);
        main.step(registry);
        lots += 1;
    }
    lots
}

#[test]
fn a_table_kept_full_runs_no_lot_until_it_is_freed() -> Outcome {
    let registry = least_queues_registry()?;
    let mut main = Track::open(&registry, TrackId::MAIN)?;
    let wakes = count_service_wakes(&registry);
    let mut source = interface();
    let most = usize::try_from(crate::settings::bounds::OUTBOUND_CAPACITY_LEAST)?;
    let mut served = 0;
    fill_the_outbound_queue(&registry);
    for value in 0..3 {
        queued(registry.call(
            &mut source,
            CallRequest::json("demo.set", &format!("{{\"value\":{value}}}")),
        ))?;
    }
    // One lot for the deposits; its answers wait for room: no lot more.
    assert_eq!(
        lots_while_woken(&registry, &mut main, &wakes, &mut served, most),
        1
    );
    assert_eq!(
        lots_while_woken(&registry, &mut main, &wakes, &mut served, most),
        0
    );
    // Each envelope taken frees one place: one lot, which puts one answer out.
    for _ in 0..3 {
        registry.take_outbound().ok_or("an envelope out")?;
        assert_eq!(
            lots_while_woken(&registry, &mut main, &wakes, &mut served, most),
            1
        );
        assert_eq!(
            lots_while_woken(&registry, &mut main, &wakes, &mut served, most),
            0
        );
    }
    Ok(())
}

/// A call that reads, deposited on `track`.
fn read_on(
    registry: &Registry,
    source: &mut CallSource,
    track: TrackId,
) -> Outcome<crate::ids::InvocationId> {
    queued(registry.call(source, CallRequest::json("demo.get", "{}").on(track)))
}

/// The track `id` opened, a counting waker of the service, and two reads deposited then
/// given by node 1 to node 2, which has not played them: their deposits woke once.
fn two_reads_for_node_2(
    registry: &Registry,
    id: TrackId,
) -> Outcome<(
    Track,
    std::sync::Arc<core::sync::atomic::AtomicUsize>,
    CallSource,
)> {
    let mut track = Track::open(registry, id)?;
    let wakes = count_service_wakes(registry);
    let mut source = interface();
    for _ in 0..2 {
        read_on(registry, &mut source, id)?;
    }
    track.step_leaving_reads(registry);
    assert_eq!(wakes_of(&wakes), 1);
    Ok((track, wakes, source))
}

/// Node 2 of `track`, its deadline past before its first read: it begins that one only.
fn reads_played_late(registry: &Registry, track: &Track) -> crate::boundary::ReadReport {
    let reads = crate::boundary::boundary_read_count(&track.world);
    crate::boundary::play_boundary_reads(registry, &track.world, 0..reads, Nanos(0))
}

#[test]
fn reads_left_by_node_2_at_its_deadline_ask_for_the_service_again() -> Outcome {
    let registry = registry()?;
    let (mut main, wakes, _) = two_reads_for_node_2(&registry, TrackId::MAIN)?;
    // Its deadline past before the first: node 2 begins the first whatever it, leaves the
    // second, and asks for the next lot.
    let report = reads_played_late(&registry, &main);
    assert_eq!((report.played, report.left), (1, 1));
    assert_eq!(wakes_of(&wakes), 2);
    assert_eq!(drain(&registry).len(), 1);
    // The next lot plays it; nothing left, nothing asked.
    main.step(&registry);
    assert_eq!(drain(&registry).len(), 1);
    assert_eq!(wakes_of(&wakes), 2);
    Ok(())
}

#[test]
fn node_2_wakes_through_the_mark_of_its_track() -> Outcome {
    let registry = registry()?;
    let other = TrackId::from_raw(1);
    let (mut second, wakes, mut source) = two_reads_for_node_2(&registry, other)?;
    // Its deadline past before the first read, node 2 asks through the mark of its track,
    // which its boundary lowered: a call before the next lot finds the wake asked.
    reads_played_late(&registry, &second);
    let asked = wakes_of(&wakes);
    read_on(&registry, &mut source, other)?;
    assert_eq!(wakes_of(&wakes), asked);
    // The next boundary lowers the mark; a call after it asks a wake, and node 2, which
    // begins one of the two reads it holds and leaves the other, finds it asked: no wake more.
    second.step_leaving_reads(&registry);
    read_on(&registry, &mut source, other)?;
    assert_eq!(wakes_of(&wakes), asked + 1);
    let report = reads_played_late(&registry, &second);
    assert_eq!((report.played, report.left), (1, 1));
    assert_eq!(wakes_of(&wakes), asked + 1);
    Ok(())
}

#[test]
fn reads_finished_without_room_wait_for_a_take() -> Outcome {
    let registry = least_queues_registry()?;
    let mut main = Track::open(&registry, TrackId::MAIN)?;
    let wakes = count_service_wakes(&registry);
    let mut source = interface();
    let most = usize::try_from(crate::settings::bounds::OUTBOUND_CAPACITY_LEAST)?;
    let mut served = 0;
    fill_the_outbound_queue(&registry);
    let read = queued(registry.call(&mut source, CallRequest::json("demo.get", "{}")))?;
    // One lot: node 2 plays the read, its answer finds no room; no lot more until a take.
    assert_eq!(
        lots_while_woken(&registry, &mut main, &wakes, &mut served, most),
        1
    );
    assert_eq!(
        lots_while_woken(&registry, &mut main, &wakes, &mut served, most),
        0
    );
    registry.take_outbound().ok_or("an envelope out")?;
    assert_eq!(
        lots_while_woken(&registry, &mut main, &wakes, &mut served, most),
        1
    );
    assert_eq!(
        lots_while_woken(&registry, &mut main, &wakes, &mut served, most),
        0
    );
    assert!(KeptAnswers::default().take(&registry, read).is_some());
    Ok(())
}

#[test]
fn a_take_wakes_the_track_whose_answers_wait_for_room() -> Outcome {
    let registry = least_queues_registry()?;
    let mut main = Track::open(&registry, TrackId::MAIN)?;
    let other = TrackId::from_raw(1);
    let _other = Track::open(&registry, other)?;
    let wakes = count_service_wakes(&registry);
    let mut source = interface();
    fill_the_outbound_queue(&registry);
    let write =
        queued(registry.call(&mut source, CallRequest::json("demo.set", r#"{"value":3}"#)))?;
    // Its boundary plays the write; the answer finds no room and waits in the table of the
    // track, which asks for nothing: a track that would sleep sleeps.
    main.step(&registry);
    let asked = wakes_of(&wakes);
    assert!(!registry.calls_waiting(TrackId::MAIN));
    // A take frees a place: the mark of the track that waits is raised, the conductor woken
    // once, and the other track left alone.
    registry.take_outbound().ok_or("an envelope out")?;
    assert_eq!(wakes_of(&wakes), asked + 1);
    assert!(registry.calls_waiting(TrackId::MAIN));
    assert!(!registry.calls_waiting(other));
    // The next take finds no track that waits: no wake.
    registry.take_outbound().ok_or("an envelope out")?;
    assert_eq!(wakes_of(&wakes), asked + 1);
    // The lot that mark brings puts the answer out.
    main.step(&registry);
    assert!(KeptAnswers::default().take(&registry, write).is_some());
    Ok(())
}

#[test]
fn a_take_raises_the_mark_of_a_waiting_track_without_a_waker() -> Outcome {
    let registry = least_queues_registry()?;
    let mut main = Track::open(&registry, TrackId::MAIN)?;
    let other = TrackId::from_raw(1);
    let _other = Track::open(&registry, other)?;
    let mut source = interface();
    fill_the_outbound_queue(&registry);
    let write =
        queued(registry.call(&mut source, CallRequest::json("demo.set", r#"{"value":3}"#)))?;
    main.step(&registry);
    assert!(!registry.calls_waiting(TrackId::MAIN));
    // No waker: the host reads the marks itself, and the take raises the mark of the track that
    // waits all the same.
    registry.take_outbound().ok_or("an envelope out")?;
    assert!(registry.calls_waiting(TrackId::MAIN));
    assert!(!registry.calls_waiting(other));
    main.step(&registry);
    assert!(KeptAnswers::default().take(&registry, write).is_some());
    Ok(())
}

#[test]
fn a_take_visits_only_the_tracks_whose_bit_is_up() -> Outcome {
    let registry = least_queues_registry()?;
    let _main = Track::open(&registry, TrackId::MAIN)?;
    let near = TrackId::from_raw(1);
    let _near = Track::open(&registry, near)?;
    // In the second word of the bits.
    let far = TrackId::from_raw(65);
    let mut far_track = Track::open(&registry, far)?;
    let mut source = interface();
    fill_the_outbound_queue(&registry);
    let request = CallRequest {
        track: Some(far),
        ..CallRequest::json("demo.set", r#"{"value":3}"#)
    };
    queued(registry.call(&mut source, request))?;
    far_track.step(&registry);
    // One take visits the one track that waits, never the others.
    let visits = crate::probe::counted(crate::probe::Probe::RoomVisit);
    registry.take_outbound().ok_or("an envelope out")?;
    assert_eq!(
        crate::probe::counted(crate::probe::Probe::RoomVisit),
        visits + 1
    );
    assert!(registry.calls_waiting(far));
    assert!(!registry.calls_waiting(TrackId::MAIN));
    assert!(!registry.calls_waiting(near));
    // Its bit is down: the next take visits nothing.
    registry.take_outbound().ok_or("an envelope out")?;
    assert_eq!(
        crate::probe::counted(crate::probe::Probe::RoomVisit),
        visits + 1
    );
    // A track closed while its answers wait keeps no bit: no take visits it.
    fill_the_outbound_queue(&registry);
    let request = CallRequest {
        track: Some(far),
        ..CallRequest::json("demo.set", r#"{"value":4}"#)
    };
    queued(registry.call(&mut source, request))?;
    far_track.step(&registry);
    registry.close_track(far);
    registry.take_outbound().ok_or("an envelope out")?;
    assert_eq!(
        crate::probe::counted(crate::probe::Probe::RoomVisit),
        visits + 1
    );
    Ok(())
}

#[test]
fn a_take_reads_one_word_while_no_track_waits() -> Outcome {
    let registry = least_queues_registry()?;
    // The highest number of a track: its bit in the last word.
    let last = TrackId::from_raw(u16::MAX);
    let mut last_track = Track::open(&registry, last)?;
    let mut source = interface();
    fill_the_outbound_queue(&registry);
    let request = CallRequest {
        track: Some(last),
        ..CallRequest::json("demo.set", r#"{"value":3}"#)
    };
    queued(registry.call(&mut source, request))?;
    last_track.step(&registry);
    // The take that finds it waiting visits it.
    let visits = crate::probe::counted(crate::probe::Probe::RoomVisit);
    registry.take_outbound().ok_or("an envelope out")?;
    assert_eq!(
        crate::probe::counted(crate::probe::Probe::RoomVisit),
        visits + 1
    );
    // It waits no more: each take reads one word.
    for _ in 0..2 {
        let read = crate::probe::counted(crate::probe::Probe::RoomWordRead);
        registry.take_outbound().ok_or("an envelope out")?;
        assert_eq!(
            crate::probe::counted(crate::probe::Probe::RoomWordRead),
            read + 1
        );
    }
    Ok(())
}

/// A take that wakes a track whose answers wait for room (the word of groups, the words
/// raised, the mark of the track), and the boundaries that raise then lower the flag of its
/// full table: nothing allocated once warm.
#[test]
fn a_take_and_a_full_table_allocate_nothing() -> Outcome {
    let places = crate::settings::bounds::INBOUND_CAPACITY_LEAST;
    let registry = least_queues_registry()?;
    let mut main = Track::open(&registry, TrackId::MAIN)?;
    let wakes = count_service_wakes(&registry);
    let mut source = interface();
    let table_full = || {
        registry
            .tracks
            .get(usize::from(TrackId::MAIN.to_raw()))
            .is_some_and(|inbound| {
                inbound
                    .table_full
                    .load(core::sync::atomic::Ordering::Relaxed)
            })
    };
    let calls: Vec<String> = (0..places)
        .map(|value| format!("{{\"value\":{value}}}"))
        .collect();
    // The first round warms what the path makes once; the next ones are counted.
    for round in 0..8 {
        fill_the_outbound_queue(&registry);
        for args in &calls {
            queued(registry.call(&mut source, CallRequest::json("demo.set", args)))?;
        }
        // The boundary plays every call; their answers find no room: its table full.
        let raised = allocations_of!(|| {
            main.step(&registry);
        });
        assert!(table_full());
        assert!(!registry.calls_waiting(TrackId::MAIN));
        // A take frees a place: the track that waits is woken.
        let asked = wakes_of(&wakes);
        let mut taken = None;
        let take = allocations_of!(|| {
            taken = registry.take_outbound();
        });
        taken.ok_or("an envelope out")?;
        assert_eq!(wakes_of(&wakes), asked + 1);
        assert!(registry.calls_waiting(TrackId::MAIN));
        // Its boundary puts an answer out: its table no longer full, the flag comes down.
        let lowered = allocations_of!(|| {
            main.step(&registry);
        });
        assert!(!table_full());
        // Every answer out before the next round.
        for _ in 0..(2 * places) {
            let _ = drain(&registry);
            if !registry.calls_waiting(TrackId::MAIN) {
                break;
            }
            main.step(&registry);
        }
        let _ = drain(&registry);
        assert!(!registry.calls_waiting(TrackId::MAIN));
        if round > 0 {
            assert_eq!((raised, take, lowered), (0, 0, 0), "round {round}");
        }
    }
    Ok(())
}

#[test]
fn calls_behind_a_full_table_wait_for_a_take() -> Outcome {
    let places = crate::settings::bounds::INBOUND_CAPACITY_LEAST;
    let registry = least_queues_registry()?;
    let mut main = Track::open(&registry, TrackId::MAIN)?;
    let wakes = count_service_wakes(&registry);
    let mut source = interface();
    fill_the_outbound_queue(&registry);
    let mut call = |value: u32| {
        queued(registry.call(
            &mut source,
            CallRequest::json("demo.set", &format!("{{\"value\":{value}}}")),
        ))
    };
    // A table of calls whose answers all wait for room in the outbound queue: full.
    let mut calls = Vec::new();
    for value in 0..places {
        calls.push(call(value)?);
    }
    main.step(&registry);
    assert!(!registry.calls_waiting(TrackId::MAIN));
    // The calls that come behind it cannot be read: they ask for no lot, keep the track
    // neither awake nor in a lot of no step.
    let asked = wakes_of(&wakes);
    for value in 0..places {
        calls.push(call(value)?);
    }
    assert_eq!(wakes_of(&wakes), asked, "a call behind a full table wakes");
    assert!(
        !registry.calls_waiting(TrackId::MAIN),
        "a call behind a full table keeps the track awake"
    );
    // Each take frees a place: it wakes the track, whose lot puts an answer out and reads a
    // call; every answer comes out, in the order of the calls.
    let mut answered = Vec::new();
    for _ in 0..(2 * places * places) {
        if answered.len() == calls.len() {
            break;
        }
        let Some(envelope) = registry.take_outbound() else {
            break;
        };
        if calls.contains(&envelope.invocation) {
            answered.push(envelope.invocation);
        }
        if registry.calls_waiting(TrackId::MAIN) {
            main.step(&registry);
        }
    }
    assert_eq!(answered, calls);
    assert!(!registry.calls_waiting(TrackId::MAIN));
    Ok(())
}

#[test]
fn reads_behind_a_full_table_wait_for_a_take() -> Outcome {
    let places = crate::settings::bounds::INBOUND_CAPACITY_LEAST;
    let registry = least_queues_registry()?;
    let mut main = Track::open(&registry, TrackId::MAIN)?;
    let mut source = interface();
    fill_the_outbound_queue(&registry);
    // A table of reads whose answers find no room, then as many reads behind it.
    let mut reads = Vec::new();
    for _ in 0..places {
        reads.push(read_on(&registry, &mut source, TrackId::MAIN)?);
    }
    main.step(&registry);
    for _ in 0..places {
        reads.push(read_on(&registry, &mut source, TrackId::MAIN)?);
    }
    // The lot that finds the answers of the table waiting sees it full.
    main.step(&registry);
    assert!(!registry.calls_waiting(TrackId::MAIN));
    // Each take frees a place: one lot puts an answer out and reads one read, which fills the
    // table again; no lot more until the next take.
    let mut answered = Vec::new();
    for _ in 0..(4 * places * places) {
        if answered.len() == reads.len() {
            break;
        }
        let Some(envelope) = registry.take_outbound() else {
            break;
        };
        if reads.contains(&envelope.invocation) {
            answered.push(envelope.invocation);
        }
        if registry.calls_waiting(TrackId::MAIN) {
            main.step(&registry);
            assert!(
                !registry.calls_waiting(TrackId::MAIN),
                "a lot for nothing between two takes"
            );
        }
    }
    assert_eq!(answered, reads);
    Ok(())
}

#[test]
fn a_global_pass_cut_by_its_deadline_asks_for_the_service_again() -> Outcome {
    let mut host = Prepared3::new()?;
    let wakes = count_service_wakes(&host.registry);
    for value in 1..=3 {
        host.save(value, false)?;
    }
    assert_eq!(wakes_of(&wakes), 1);
    // Past its deadline, the pass begins the first and leaves the two others in the queue:
    // it asks for the next lot.
    let report = host.late_lot();
    assert_eq!(report.deferred_by_budget, 2);
    assert_eq!(wakes_of(&wakes), 2);
    // That lot takes them; nothing left by the budget, nothing asked.
    let report = host.lot();
    assert_eq!(report.deferred_by_budget, 0);
    assert_eq!(wakes_of(&wakes), 2);
    Ok(())
}

#[test]
fn a_retry_cut_by_the_deadline_asks_for_the_service_again() -> Outcome {
    let mut host = Prepared3::new()?;
    host.save(1, false)?;
    host.save(2, false)?;
    host.lot();
    assert_eq!(host.registry.later.len(), 1);
    let wakes = count_service_wakes(&host.registry);
    // The holder's end enters the global queue, and wakes.
    host.runner.run_once(&host.registry);
    assert_eq!(wakes_of(&wakes), 1);
    // Past its deadline, the pass applies the end, its one element: the retry it made due is
    // cut, and the pass asks for the next lot.
    host.late_lot();
    assert!(
        host.registry
            .retry_carried
            .load(core::sync::atomic::Ordering::SeqCst)
    );
    assert_eq!(wakes_of(&wakes), 2);
    // That lot goes on with the retry; nothing left, nothing asked.
    host.lot();
    assert_eq!(host.prepares()?, [1, 2, 2]);
    assert_eq!(wakes_of(&wakes), 2);
    Ok(())
}

#[test]
fn a_command_held_at_the_head_for_room_is_asked_for_by_a_take() -> Outcome {
    let (mut host, _) = a_newer_one_to_hold_at_the_head()?;
    let wakes = count_service_wakes(&host.registry);
    host.lot();
    assert_eq!(host.registry.global_front.len(), 1);
    assert_eq!(wakes_of(&wakes), 0, "no place, no lot");
    // A take makes room: the service is woken for it, once.
    host.registry.take_outbound().ok_or("an envelope out")?;
    assert_eq!(wakes_of(&wakes), 1);
    host.registry.take_outbound().ok_or("an envelope out")?;
    assert_eq!(wakes_of(&wakes), 1);
    Ok(())
}

/// A hook of test that plays `during` once, at the first game action of a boundary: after
/// the beginning of the boundary and its read of the queue, before its end.
struct DuringABoundary<F: FnMut()> {
    during: F,
    done: bool,
}

impl<F: FnMut() + Send> crate::play::BoundaryHook for DuringABoundary<F> {
    fn before_input(
        &mut self,
        _stamp: &crate::play::PlayStamp,
        _command: crate::decl::CommandId,
    ) -> Result<(), CommandError> {
        if !core::mem::replace(&mut self.done, true) {
            (self.during)();
        }
        Ok(())
    }

    fn after_input(
        &mut self,
        _stamp: &crate::play::PlayStamp,
        _command: crate::decl::CommandId,
        _args: &dyn crate::decl::PlayArgs,
    ) {
    }

    fn player_change(
        &mut self,
        _call: crate::ids::InvocationId,
        _change: &crate::play::PlayerChange,
    ) -> Result<crate::play::ChangeRoute, CommandError> {
        Ok(crate::play::ChangeRoute::Here)
    }
}

/// The ends that wait for room in the queue of `track`.
fn ends_waiting_room(registry: &Registry, track: TrackId) -> usize {
    registry
        .track(track)
        .map_or(0, |inbound| inbound.ends_waiting_room.len())
}

/// The queue of the main track filled, then one turn of `runner`: the end of the job it runs
/// finds no room and sleeps, listed in the ends that wait for room. The place of the main track.
#[track_caller]
fn end_asleep_the_queue_full<'a>(
    registry: &'a Registry,
    runner: &HeldJobs,
) -> Outcome<&'a crate::registry::TrackInbound> {
    let inbound = registry.track(TrackId::MAIN).ok_or("the main track")?;
    while inbound.inbound.push(filler()).is_ok() {}
    runner.run_once(registry);
    assert_eq!(
        (ends_waiting_room(registry, TrackId::MAIN), runner.held()),
        (1, 0)
    );
    Ok(inbound)
}

/// The job and the state of each `job.finished` heard by `heard`, at most 4.
fn finished_words(heard: &mut crate::test_support::Heard, registry: &Registry) -> Vec<(u64, u64)> {
    heard
        .all(registry, 4)
        .into_iter()
        .map(|(_, words)| (words[0], words[1]))
        .collect()
}

#[test]
fn a_track_job_end_left_by_a_full_queue_comes_back_at_rest() -> Outcome {
    let (registry, runner) = ends_registry()?;
    let mut main = Track::open(&registry, TrackId::MAIN)?;
    let mut source = interface();
    // A first action, so that the next one is admitted at once.
    moved(&registry, &mut source, 0)?;
    main.step(&registry);
    drain(&registry);
    start_job(&registry, &mut source, "gi.track.run")?;
    moved(&registry, &mut source, 1)?;
    // Under the boundary, the end of the job finds the queue full and sleeps; a read that
    // follows makes room: the end of the boundary takes the job up again.
    let mut hook = DuringABoundary {
        during: || {
            let Some(main) = registry.track(TrackId::MAIN) else {
                return;
            };
            while main.inbound.push(filler()).is_ok() {}
            runner.run_once(&registry);
            while main.inbound.pop().is_some() {}
        },
        done: false,
    };
    main.step_with(&registry, Some(&mut hook));
    assert!(hook.done);
    drain(&registry);
    // Its step runs, its end enters the queue, and the next boundary answers the call.
    assert_eq!(runner.run_once(&registry), 1);
    main.step(&registry);
    let out = drain(&registry);
    assert!(
        out.iter()
            .any(|envelope| envelope.job.is_some() && envelope.status == Status::Done),
        "{out:?}"
    );
    Ok(())
}

/// What it keeps: the boundary of a track neither wakes nor keeps the ends of another, and
/// the end of the boundary of their own track wakes them. It does not play the interleaving
/// of two ends of boundaries on two threads, which only a hook inside that end could:
/// what keeps that one is that a single place empties the list of a track, the end of its
/// own boundary (`Registry::wake_ends_waiting_room`, and its proof).
#[test]
fn two_boundaries_at_once_lose_no_job_end() -> Outcome {
    let (registry, runner) = ends_registry()?;
    let mut main = Track::open(&registry, TrackId::MAIN)?;
    let other = TrackId::from_raw(1);
    let mut second = Track::open(&registry, other)?;
    let mut source = interface();
    moved(&registry, &mut source, 0)?;
    main.step(&registry);
    drain(&registry);
    // The end of a job of the main track finds its queue full, behind a game action: it
    // sleeps in the list of the main track.
    start_job(&registry, &mut source, "gi.track.run")?;
    moved(&registry, &mut source, 1)?;
    end_asleep_the_queue_full(&registry, &runner)?;
    // Under the boundary of the main track, after its read made room, the boundary of the
    // other track runs whole, its queue with room: it takes nothing out of the list of the
    // main track, which only the end of its own boundary empties.
    let seen = std::sync::Mutex::new((0, 0));
    let mut hook = DuringABoundary {
        during: || {
            second.step(&registry);
            if let Ok(mut seen) = seen.lock() {
                *seen = (ends_waiting_room(&registry, TrackId::MAIN), runner.held());
            }
        },
        done: false,
    };
    main.step_with(&registry, Some(&mut hook));
    assert!(hook.done);
    assert_eq!(
        seen.lock().map(|seen| *seen).ok(),
        Some((1, 0)),
        "the other track left the job alone"
    );
    // The end of the boundary of the main track wakes it.
    assert_eq!(ends_waiting_room(&registry, TrackId::MAIN), 0);
    assert_eq!(runner.held(), 1);
    Ok(())
}

#[test]
fn a_script_asleep_costs_the_end_of_a_boundary_nothing() -> Outcome {
    let registry = registry()?;
    let runner = held_jobs(&registry);
    let mut main = Track::open(&registry, TrackId::MAIN)?;
    let mut source = interface();
    moved(&registry, &mut source, 0)?;
    main.step(&registry);
    drain(&registry);
    // A job kept aside by the registry, as a script that waits for its next line is.
    let job = start_job(&registry, &mut source, "demo.run")?;
    runner.run_once(&registry);
    registry.pause_job(job)?;
    runner.run_once(&registry);
    assert_eq!(runner.held(), 0);
    // Under the boundary of a step, it falls asleep until that step: the end of the
    // boundary does not look at it.
    moved(&registry, &mut source, 1)?;
    let step = TickIndex(main.tick);
    let mut hook = DuringABoundary {
        during: || {
            registry.sleep_until(job, TrackId::MAIN, step);
        },
        done: false,
    };
    main.step_with(&registry, Some(&mut hook));
    assert!(hook.done);
    assert_eq!(runner.held(), 0, "the end of the boundary looked at it");
    // The beginning of the next boundary wakes it, as before.
    main.step(&registry);
    assert_eq!(runner.held(), 1);
    Ok(())
}

#[test]
fn a_job_asleep_is_listed_once() -> Outcome {
    let (registry, runner) = ends_registry()?;
    let mut main = Track::open(&registry, TrackId::MAIN)?;
    let mut source = interface();
    let job = start_job(&registry, &mut source, "gi.track.run")?;
    // Its end finds the queue of the main track full: listed, asleep.
    let inbound = end_asleep_the_queue_full(&registry, &runner)?;
    // Taken up before any boundary (as when it saw room, then lost it), it finds the queue
    // full again: not listed twice, asleep again, no worker turning for nothing.
    assert!(registry.wake_job(job));
    assert_eq!(runner.run_once(&registry), 1);
    assert_eq!(
        (ends_waiting_room(&registry, TrackId::MAIN), runner.held()),
        (1, 0)
    );
    // The boundary reads the queue: its end takes the one entry out, and wakes the job.
    main.step(&registry);
    assert_eq!(
        (ends_waiting_room(&registry, TrackId::MAIN), runner.held()),
        (0, 1)
    );
    // Out of the list, it lists itself again when it finds the queue full again.
    while inbound.inbound.push(filler()).is_ok() {}
    runner.run_once(&registry);
    assert_eq!(
        (ends_waiting_room(&registry, TrackId::MAIN), runner.held()),
        (1, 0)
    );
    Ok(())
}

#[test]
fn slices_of_the_step_before_leave_calls_asked_for_again() -> Outcome {
    let registry = registry_with(&settings_with(least_queues), host(true), |builder| {
        builder.add_set(&GI_ENDS_SET)
    })?;
    let runner = held_jobs(&registry);
    let mut main = Track::open(&registry, TrackId::MAIN)?;
    main.world.resources.resources.push(Box::new(ToolSlot {
        tool: None,
        poses: Vec::new(),
        prepares: Vec::new(),
        slices: 0,
        imported: Vec::new(),
        slow_until: 0,
        witnesses: &WITNESSES_UNCOUNTED,
    }));
    let wakes = count_service_wakes(&registry);
    let mut source = interface();
    let started = called_at_once(&registry, &mut source, "gi.track.import", "{\"value\":1}")?;
    assert_eq!(started.status, Status::Pending);
    while runner.run_once(&registry) > 0 {}
    // Step N: the first slice of the end, carried to the next step.
    main.step(&registry);
    // Behind it, the queue filled.
    let places = crate::settings::bounds::INBOUND_CAPACITY_LEAST;
    for value in 0..places {
        queued(registry.call(
            &mut source,
            CallRequest::json("demo.set", &format!("{{\"value\":{value}}}")),
        ))?;
    }
    let before = wakes_of(&wakes);
    // Step N + 1: the slice takes a place of the tables, the read leaves one call in the
    // queue, the slice ends; nothing carried, no answer waiting: the boundary asks again.
    main.step(&registry);
    assert_eq!(
        registry.track(TrackId::MAIN).map(|main| main.inbound.len()),
        Some(1)
    );
    assert_eq!(wakes_of(&wakes), before + 1);
    // The next step reads it; nothing left, nothing asked.
    main.step(&registry);
    assert_eq!(wakes_of(&wakes), before + 1);
    Ok(())
}

#[test]
fn calls_carried_by_the_budget_ask_for_the_service_again() -> Outcome {
    let registry = registry_with(&settings_with(least_queues), host(true), |builder| {
        builder.add_set(&GI_SET_OF).map(|_| ())
    })?;
    let mut main = Track::open(&registry, TrackId::MAIN)?;
    main.budget = BoundaryBudget {
        budget_permille: 1,
        ..BoundaryBudget::with_defaults(1)
    };
    let wakes = count_service_wakes(&registry);
    let mut source = interface();
    let mut call =
        |name: &str, args: &str| queued(registry.call(&mut source, CallRequest::json(name, args)));
    // Step N: a write past the budget; the global commands behind it are carried.
    call("demo.set", "{\"value\":1}")?;
    let carried = 2;
    for _ in 0..carried {
        call("gi.set", "{\"value\":2}")?;
    }
    let report = main.step(&registry);
    assert_eq!(report.deferred_by_budget, carried);
    let after_n = wakes_of(&wakes);
    // Behind them, the queue filled with global commands; the wake is asked already.
    let places = crate::settings::bounds::INBOUND_CAPACITY_LEAST;
    for _ in 0..places {
        call("gi.set", "{\"value\":3}")?;
    }
    assert_eq!(wakes_of(&wakes), after_n);
    // Step N + 1: the calls carried hold places, the read leaves as many in the queue, and
    // every call goes to node S2, none applied: the boundary asks again.
    let report = main.step(&registry);
    assert_eq!((report.applied, report.global), (0, places));
    assert_eq!(
        registry.track(TrackId::MAIN).map(|main| main.inbound.len()),
        Some(usize::try_from(carried)?)
    );
    assert_eq!(wakes_of(&wakes), after_n + 1);
    Ok(())
}

#[test]
fn a_boundary_that_held_nothing_looks_at_nothing_at_its_end() -> Outcome {
    let registry = registry()?;
    let mut main = Track::open(&registry, TrackId::MAIN)?;
    let wakes = count_service_wakes(&registry);
    let mut source = interface();
    let mut late = interface();
    queued(registry.call(&mut source, CallRequest::json("demo.set", "{\"value\":1}")))?;
    moved(&registry, &mut source, 1)?;
    assert_eq!(wakes_of(&wakes), 1);
    // Under the boundary, after its read: a call comes and asks a wake; then its mark is
    // forced down, so that a look at it at the end of the boundary would wake once more.
    let mut hook = DuringABoundary {
        during: || {
            let _ = registry.call(&mut late, CallRequest::json("demo.set", "{\"value\":2}"));
            if let Some(main) = registry.track(TrackId::MAIN) {
                main.wake_asked
                    .store(false, core::sync::atomic::Ordering::Relaxed);
            }
        },
        done: false,
    };
    // It held nothing before its read and applies a call, a call left in its queue: its end
    // passes no barrier and reads no mark, which the count of wakes shows. It does not show
    // that the end takes no look at the queue: only a count inside that end could.
    let report = main.step_with(&registry, Some(&mut hook));
    assert!(hook.done);
    assert_eq!(report.applied, 1);
    assert_eq!(
        registry.track(TrackId::MAIN).map(|main| main.inbound.len()),
        Some(1)
    );
    assert_eq!(wakes_of(&wakes), 2);
    Ok(())
}

#[test]
fn deposit_without_waker_costs_nothing() -> Outcome {
    let registry = registry()?;
    let _main = Track::open(&registry, TrackId::MAIN)?;
    let decl = registry
        .find("demo.set")
        .and_then(|command| registry.decl(command))
        .ok_or("demo.set")?;
    // The allocations of one deposit in the queue of the main track, its envelope made
    // before.
    let deposit = || {
        let envelope = filler();
        let mut queued = false;
        let allocations = allocations_of!(|| {
            queued = matches!(
                registry.dispatch(envelope, decl, None, 0),
                CallTicket::Queued(_)
            );
        });
        (queued, allocations)
    };
    assert_eq!(deposit(), (true, 0), "without a waker");
    let wakes = count_service_wakes(&registry);
    assert_eq!(deposit(), (true, 0), "with a waker");
    assert_eq!(wakes_of(&wakes), 1);
    // A wake asked already: the next deposit reads the mark and goes.
    assert_eq!(deposit(), (true, 0), "with a wake asked");
    assert_eq!(wakes_of(&wakes), 1);
    Ok(())
}

#[test]
fn prepared_job_is_known_before_its_number_is_given() -> Outcome {
    let mut host = Prepared3::new()?;
    let call = queued(
        host.registry
            .call(&mut host.source, CallRequest::json("gi.save_as", "{}")),
    )?;
    // The boundary of the main track hands it to S2; S2 readies its job.
    host.main.step(&host.registry);
    let mut envelope = host.registry.global_queue.pop().ok_or("the call at S2")?;
    assert_eq!(envelope.invocation, call);
    let ready = host
        .registry
        .ready_prepared(&mut envelope, &GI_KEEP)
        .ok_or("readied")?;
    // Readied, before its number is given to a wait or a `pending` goes out: `job.status`
    // and `job.wait` know it.
    let job = envelope.job.ok_or("its number")?;
    assert_eq!(
        host.registry.job_info(job).map(|info| info.state),
        Some(JobState::Running)
    );
    assert_eq!(host.registry.job_report(job).state, "running");
    assert!(host.registry.launch_prepared(ready).is_ok());
    Ok(())
}

#[test]
fn deadline_of_a_follower_names_a_job_it_knows() -> Outcome {
    let mut host = Prepared3::new()?;
    let request = CallRequest::json("gi.save_as", "{}").wait(1);
    let call = queued(host.registry.call(&mut host.source, request))?;
    host.lot();
    std::thread::sleep(std::time::Duration::from_millis(5));
    let answered = host.registry.service_waits(&mut host.source);
    let job = answer_of(&answered, call)?.job.ok_or("the job, told")?;
    assert_eq!(
        host.registry.job_info(job).map(|info| info.state),
        Some(JobState::Running)
    );
    Ok(())
}

#[test]
fn pass_with_a_start_held_allocates_nothing() -> Outcome {
    let mut host = host_with_one_place_out(&WITNESSES_UNCOUNTED)?;
    fill_the_place_out(&host)?;
    let ticket = host
        .registry
        .call(&mut host.source, CallRequest::json("gi.save_as", "{}"));
    let call = queued(ticket)?;
    host.lot();
    assert_eq!(host.registry.held_starts.len(), 1);
    // The outbound queue stays full: each pass reads its room and makes nothing again.
    host.lot();
    for round in 0..8 {
        let counted = allocations_of!(|| {
            host.lot();
        });
        assert_eq!(counted, 0, "round {round}");
    }
    assert_eq!(host.registry.held_starts.len(), 1);
    // Then, room made, its `pending` goes out and its job runs.
    drain(&host.registry);
    host.lot();
    host.runner.run_once(&host.registry);
    let answers = answers_of(&drain(&host.registry), call);
    assert_eq!(answers, [(Status::Pending, true), (Status::Done, true)]);
    Ok(())
}

#[test]
fn room_made_brings_the_service_lot_for_a_start_held() -> Outcome {
    let mut host = host_with_one_place_out(&WITNESSES_UNCOUNTED)?;
    let wakes = count_service_wakes(&host.registry);
    fill_the_place_out(&host)?;
    let ticket = host
        .registry
        .call(&mut host.source, CallRequest::json("gi.save_as", "{}"));
    let call = queued(ticket)?;
    // The call deposited woke the service once.
    assert_eq!(wakes_of(&wakes), 1);
    // The boundary of the main track hands the call to S2: its job waits for room.
    host.lot();
    assert_eq!(host.registry.held_starts.len(), 1);
    // The queue full, nothing to do: no lot, no wake.
    assert!(!conduct(&mut host));
    assert_eq!(wakes_of(&wakes), 1);
    // The reader takes an envelope: the conductor is woken, once, and runs the lot.
    host.registry.take_outbound().ok_or("the filler")?;
    assert_eq!(wakes_of(&wakes), 2);
    assert!(conduct(&mut host));
    let mut answers = answers_of(&drain(&host.registry), call);
    host.runner.run_once(&host.registry);
    answers.extend(answers_of(&drain(&host.registry), call));
    assert_eq!(answers, [(Status::Pending, true), (Status::Done, true)]);
    assert!(!conduct(&mut host));
    Ok(())
}

#[test]
fn end_in_slices_brings_the_service_lot_until_it_is_over() -> Outcome {
    let mut host = Prepared3::new()?;
    let wakes = count_service_wakes(&host.registry);
    let call = host.save(SLICED, false)?;
    let mut answers = KeptAnswers::default();
    // The call deposited woke the service once.
    assert_eq!(wakes_of(&wakes), 1);
    host.lot();
    assert_eq!(
        answer_to(&mut answers, &host.registry, call)?.status,
        Status::Pending
    );
    assert!(!conduct(&mut host));
    // The job ends: its end enters the global queue, and the conductor is woken.
    host.runner.run_once(&host.registry);
    assert_eq!(wakes_of(&wakes), 2);
    // No lot run by hand: the conductor runs one for the end, its first slice.
    assert!(conduct(&mut host));
    // What the first slice put in the global queue taken away: the slice that goes on is
    // work by itself.
    while host.registry.global_queue.pop().is_some() {}
    assert!(conduct(&mut host));
    assert!(!conduct(&mut host));
    let done = answer_to(&mut answers, &host.registry, call)?.status;
    assert_eq!(done, Status::Done);
    assert_eq!(host.slot()?.0, Some(7));
    Ok(())
}

#[test]
fn each_slice_of_an_end_is_counted_by_its_pass() -> Outcome {
    let mut host = Prepared3::new()?;
    let call = host.save(SLICED, false)?;
    // The preparation and the start of the job: no end applied; its answer « pending » read.
    assert_eq!(host.lot().slices, 0);
    drain(&host.registry);
    host.runner.run_once(&host.registry);
    // The first slice: the call is not answered yet, the pass did something all the same.
    let first = host.lot();
    assert_eq!(first.slices, 1, "{first:?}");
    while host.registry.global_queue.pop().is_some() {}
    // The last slice ends the call: counted once more.
    assert_eq!(host.lot().slices, 1);
    assert_eq!(
        answer_to(&mut KeptAnswers::default(), &host.registry, call)?.status,
        Status::Done
    );
    // Nothing left: a pass of no end counts none.
    assert_eq!(host.lot().slices, 0);
    Ok(())
}

#[test]
fn global_work_says_only_what_node_s2_can_do() -> Outcome {
    let mut host = Prepared3::new()?;
    assert!(!host.registry.global_work());
    // A command waiting for what a job holds is no work.
    host.save(1, false)?;
    host.save(2, false)?;
    host.lot();
    assert_eq!(host.registry.later.len(), 1);
    assert!(!host.registry.global_work());
    // A call handed to S2 by the boundary is.
    host.save(0, false)?;
    host.main.step(&host.registry);
    assert!(host.registry.global_work());
    host.lot();
    assert!(!host.registry.global_work());
    // An end of a job entered the global queue is.
    host.runner.run_once(&host.registry);
    assert!(host.registry.global_work());
    Ok(())
}

#[test]
fn global_calls_written_once_to_the_global_record() -> Outcome {
    let mut host = Prepared3::new()?;
    let answered = host.save(0, false)?;
    let started = host.save(5, false)?;
    host.lot();
    host.runner.run_once(&host.registry);
    host.lot();
    let page = host.registry.global_calls_page(0, usize::MAX);
    let calls: Vec<_> = page
        .calls
        .iter()
        .map(|call| (call.invocation(), call.rank, call.job_end))
        .collect();
    // One entry per call, the prepared one at its start, not again as a call at its end, which
    // enters as the end of its job; each with its rank in its pass.
    assert_eq!(
        calls,
        [
            (answered, 0, false),
            (started, 1, false),
            (started, 0, true)
        ]
    );
    assert_eq!(page.missed, 0);
    // A track's record keeps none of them.
    assert!(host.registry.calls(TrackId::MAIN).is_empty());
    Ok(())
}

#[test]
fn past_the_deadline_node_s2_leaves_the_calls_for_the_next_pass() -> Outcome {
    let mut host = Prepared3::new()?;
    let calls = [
        host.save(0, false)?,
        host.save(0, false)?,
        host.save(0, false)?,
    ];
    // Each pass past its deadline still begins one call, the oldest; the others wait at the
    // head of the queue, nothing lost.
    let report = host.late_lot();
    assert_eq!((report.applied, report.deferred_by_budget), (1, 2));
    assert_eq!(host.registry.global_queue.len(), 2);
    assert!(host.registry.global_work());
    let report = host.late_lot();
    assert_eq!((report.applied, report.deferred_by_budget), (1, 1));
    // Each call left is counted once, however many passes it waits.
    assert_eq!(deferred(&host.registry), 2);
    host.lot();
    let out = drain(&host.registry);
    let order: Vec<_> = out.iter().map(|envelope| envelope.invocation).collect();
    assert_eq!(order, calls);
    assert!(!host.registry.global_work());
    // Three passes, each with its number in the record: rank 0 in each, told apart by it.
    let recorded = global_record(&host.registry);
    assert_eq!(recorded.len(), 3);
    assert!(recorded.iter().all(|(_, rank, _)| *rank == 0));
    assert!(recorded.windows(2).all(|pair| pair[0].2 + 1 == pair[1].2));
    Ok(())
}

/// What `command.status` reads of the calls left by a budget.
fn deferred(registry: &Registry) -> u64 {
    registry
        .counters
        .deferred_by_budget
        .load(core::sync::atomic::Ordering::Relaxed)
}

/// What `command.status` reads of the calls left for want of a place for their answers.
fn deferred_by_room(registry: &Registry) -> u64 {
    registry
        .counters
        .deferred_by_room
        .load(core::sync::atomic::Ordering::Relaxed)
}

#[test]
fn subscribers_read_by_the_identity_of_a_topic() -> Outcome {
    let host = Prepared3::new()?;
    let applied = host
        .registry
        .topic("command.applied")
        .ok_or("command.applied")?;
    assert_eq!(host.registry.subscribers(applied), 0);
    host.registry
        .subscribe(crate::ids::SourceId::live(1), &[applied])
        .ok_or("subscribed")?;
    assert_eq!(host.registry.subscribers(applied), 1);
    assert_eq!(
        host.registry.subscribers(crate::events::TopicId(u16::MAX)),
        0
    );
    Ok(())
}

/// The states handed on by `gi.save_as` in the hosts of tests that do not count them.
static WITNESSES_UNCOUNTED: core::sync::atomic::AtomicUsize =
    core::sync::atomic::AtomicUsize::new(0);

/// A runner of jobs that takes none.
struct RefusingRunner;

impl crate::jobs::BackgroundRunner for RefusingRunner {
    fn spawn(&self, task: crate::jobs::JobTask) -> Result<(), Box<crate::jobs::SpawnRefused>> {
        Err(Box::new(crate::jobs::SpawnRefused {
            task,
            error: CommandError::new(
                codes::BUSY,
                t3dd_base::message!("the runner of test takes no job"),
            ),
        }))
    }
}

/// How many states handed on by `gi.save_as` were dropped, in the hosts whose runner takes
/// no job.
static WITNESSES_DROPPED_REFUSED: core::sync::atomic::AtomicUsize =
    core::sync::atomic::AtomicUsize::new(0);

#[test]
fn runner_refusal_after_the_pending_ends_the_call() -> Outcome {
    let mut host = Prepared3::with(
        &settings_with(|values| values.job_max_running = 1),
        false,
        &WITNESSES_DROPPED_REFUSED,
    )?;
    host.registry.set_runner(Box::new(RefusingRunner));
    // Its `pending` is out when the runner refuses: then its end applied, failed.
    let call = host.save(5, false)?;
    host.lot();
    let answers = answers_of(&drain(&host.registry), call);
    assert_eq!(answers, [(Status::Pending, true), (Status::Failed, false)]);
    // The tool is back, the end saw the failure, the place is free.
    assert_eq!(host.slot()?, (Some(7), vec![(5, JobState::Failed, false)]));
    let place = host
        .registry
        .reserve_job(TrackId::MAIN)
        .map_err(|_| "a place")?;
    host.registry.free_reserved_place(place);
    // A caller that follows the job hears the failure alone, and the state handed on is
    // let go once.
    let before = WITNESSES_DROPPED_REFUSED.load(core::sync::atomic::Ordering::SeqCst);
    let request = CallRequest::json("gi.save_as", "{}").wait(60_000);
    let followed = queued(host.registry.call(&mut host.source, request))?;
    host.lot();
    let answers = answers_of(&drain(&host.registry), followed);
    assert_eq!(answers, [(Status::Failed, false)]);
    assert!(host.registry.service_waits(&mut host.source).is_empty());
    assert!(host.source.waits.is_empty());
    assert_eq!(
        WITNESSES_DROPPED_REFUSED.load(core::sync::atomic::Ordering::SeqCst),
        before + 1
    );
    let place = host
        .registry
        .reserve_job(TrackId::MAIN)
        .map_err(|_| "a place")?;
    host.registry.free_reserved_place(place);
    Ok(())
}

#[test]
fn start_held_keeps_its_one_place_and_gives_it_back() -> Outcome {
    let mut host = Prepared3::with(
        &settings_with(|values| {
            values.outbound_capacity = 1;
            values.job_max_running = 1;
        }),
        true,
        &WITNESSES_UNCOUNTED,
    )?;
    fill_the_place_out(&host)?;
    let first = queued(
        host.registry
            .call(&mut host.source, CallRequest::json("gi.save_as", "{}")),
    )?;
    host.lot();
    // Held, its place counts: no other job starts meanwhile.
    assert_eq!(host.registry.held_starts.len(), 1);
    assert!(host.registry.reserve_job(TrackId::MAIN).is_err());
    host.registry.take_outbound().ok_or("the filler")?;
    assert!(conduct(&mut host));
    host.runner.run_once(&host.registry);
    let answers = answers_of(&drain(&host.registry), first);
    assert_eq!(answers, [(Status::Pending, true), (Status::Done, true)]);
    // Over, its one place is free: the next call starts its job.
    let second = queued(
        host.registry
            .call(&mut host.source, CallRequest::json("gi.save_as", "{}")),
    )?;
    host.lot();
    let pending = answers_of(&drain(&host.registry), second);
    assert_eq!(pending, [(Status::Pending, true)]);
    Ok(())
}

/// The invocations of the record of the global commands, with their rank and pass: the calls,
/// not the ends of their jobs.
fn global_record(registry: &Registry) -> Vec<(crate::ids::InvocationId, u32, u64)> {
    registry
        .global_calls_page(0, usize::MAX)
        .calls
        .iter()
        .filter(|call| !call.job_end)
        .map(|call| (call.invocation(), call.rank, call.pass))
        .collect()
}

#[test]
fn global_calls_left_by_the_boundary_budget_are_recorded_once() -> Outcome {
    let mut host = Prepared3::new()?;
    // A budget spent by the first call: the boundary of the main track leaves the others.
    host.spend_the_budget_first()?;
    let answered = host.save(0, false)?;
    let started = host.save(5, false)?;
    let report = host.main.step(&host.registry);
    assert_eq!((report.applied, report.global), (1, 0));
    host.lot();
    host.runner.run_once(&host.registry);
    host.lot();
    // Each once: the answered one, the prepared one at its preparation, not at its end.
    let recorded: Vec<_> = global_record(&host.registry)
        .into_iter()
        .map(|(invocation, _, _)| invocation)
        .collect();
    assert_eq!(recorded, [answered, started]);
    Ok(())
}

#[test]
fn start_held_is_recorded_at_its_preparation() -> Outcome {
    let mut host = host_with_one_place_out(&WITNESSES_UNCOUNTED)?;
    fill_the_place_out(&host)?;
    let held = queued(
        host.registry
            .call(&mut host.source, CallRequest::json("gi.save_as", "{}")),
    )?;
    let newer = host.save(0, false)?;
    host.lot();
    assert_eq!(host.registry.held_starts.len(), 1);
    // In their order of arrival, ranks 0 then 1, in one pass, though the held one's
    // `pending` has not gone out.
    let recorded = global_record(&host.registry);
    let pass = recorded.first().map_or(0, |(_, _, pass)| *pass);
    assert!(pass > 0);
    assert_eq!(recorded, [(held, 0, pass), (newer, 1, pass)]);
    // Its `pending` out later, it is not recorded again.
    drain(&host.registry);
    host.lot();
    host.runner.run_once(&host.registry);
    host.lot();
    assert_eq!(global_record(&host.registry).len(), 2);
    Ok(())
}

#[test]
fn preparations_due_past_the_deadline_come_first_at_the_next_pass() -> Outcome {
    let mut host = Prepared3::new()?;
    host.save(1, false)?;
    let waiting = host.save(2, false)?;
    host.lot();
    assert_eq!(host.registry.later.len(), 1);
    // The holder's end, then a newer call, in the global queue.
    host.runner.run_once(&host.registry);
    let newer = host.save(3, false)?;
    // Past its deadline, S2 applies the end, the one element of the pass: the preparation
    // it made due and the newer call wait, both left by the budget.
    let report = host.late_lot();
    assert_eq!(report.deferred_by_budget, 2);
    assert!(
        host.registry
            .retry_carried
            .load(core::sync::atomic::Ordering::SeqCst)
    );
    assert!(host.registry.global_work());
    assert_eq!(host.prepares()?, [1, 2]);
    // At the next pass, past its deadline too, the one that waited takes the tool first: the
    // newer one waits at the head of the global queue; each counted once, the newer one and
    // the retry the first pass left.
    let report = host.late_lot();
    assert_eq!(report.deferred_by_budget, 1);
    assert_eq!(host.prepares()?, [1, 2, 2]);
    assert_eq!(deferred(&host.registry), 2);
    let out = drain(&host.registry);
    assert_eq!(answer_of(&out, waiting)?.status, Status::Pending);
    assert!(answer_of(&out, newer).is_err());
    // Then the newer one, which finds the tool taken.
    host.late_lot();
    assert_eq!(host.prepares()?, [1, 2, 2, 3]);
    assert_eq!(host.registry.later.len(), 1);
    Ok(())
}

#[test]
fn newer_prepared_command_waits_for_a_retry_the_deadline_cut() -> Outcome {
    let mut host = Prepared3::new()?;
    host.save(1, false)?;
    host.save(SLOW_TO_PREPARE, false)?;
    let waiting = host.save(2, false)?;
    host.lot();
    assert_eq!(host.registry.later.len(), 2);
    // The holder's end, then a newer prepared command, in a pass whose budget ends while the
    // retry before the newer one prepares its first command: the retry is cut there.
    host.runner.run_once(&host.registry);
    let newer = host.save(3, false)?;
    let played = TickIndex(host.main.tick);
    host.main.step(&host.registry);
    // The preparation lasts past the end of the budget, given from the start of the pass.
    let start = host.registry.clock.now().0;
    host.lent
        .resource::<ToolSlot>()
        .ok_or("the tool slot")?
        .slow_until = start + 2 * SLOW_PASS_BUDGET_NS;
    let budget = t3dd_base::Nanos(start + SLOW_PASS_BUDGET_NS);
    let (registry, input) = host.input(played, Some(budget));
    crate::boundary::apply_global_writes(registry, input);
    // The newer one waits at the head of the global queue, behind the retry.
    assert_eq!(host.prepares()?, [1, SLOW_TO_PREPARE, 2, SLOW_TO_PREPARE]);
    assert_eq!(host.registry.global_front.len(), 1);
    assert!(host.registry.global_work());
    host.late_lot();
    host.late_lot();
    // In their order of arrival, whatever the budget: 2 takes the tool, 3 waits for it.
    assert_eq!(
        host.prepares()?,
        [1, SLOW_TO_PREPARE, 2, SLOW_TO_PREPARE, 2, 3]
    );
    // Waiting at the head over two passes, the newer one is counted once, as is the retry
    // the deadline cut.
    assert_eq!(deferred(&host.registry), 2);
    let out = drain(&host.registry);
    assert_eq!(answer_of(&out, waiting)?.status, Status::Pending);
    assert!(answer_of(&out, newer).is_err());
    assert!(!host.registry.global_work());
    Ok(())
}

#[test]
fn retry_due_again_is_no_cut() -> Outcome {
    let mut host = Prepared3::with(
        &settings_with(|values| values.outbound_capacity = 1),
        false,
        &WITNESSES_UNCOUNTED,
    )?;
    // Every job refused: an end applied in the retry itself gives the tool back again.
    host.registry.set_runner(Box::new(RefusingRunner));
    // The holder's job waits for room for its `pending`, the tool with it; a caller that
    // follows its job waits for the tool.
    fill_the_place_out(&host)?;
    host.save(1, false)?;
    let request = CallRequest::json("gi.save", "{\"value\":2}").wait(60_000);
    let follower = queued(host.registry.call(&mut host.source, request))?;
    host.lot();
    assert_eq!(
        (host.registry.held_starts.len(), host.registry.later.len()),
        (1, 1)
    );
    // Room made, and a newer prepared command, with budget: the holder starts, is refused,
    // gives the tool back; the follower takes it, is refused, gives it back during the retry.
    host.registry.take_outbound().ok_or("the filler")?;
    let newer = host.save(3, false)?;
    let report = host.lot();
    // No cut: the newer one is prepared in the same pass, nothing left by the budget.
    assert_eq!(report.deferred_by_budget, 0);
    assert_eq!(deferred(&host.registry), 0);
    assert!(host.registry.global_front.is_empty());
    assert_eq!(host.prepares()?, [1, 2, 2, 3]);
    // Each applied in this pass: the follower with its failure, the newer one at its start.
    let pass = host.registry.global_calls_page(0, usize::MAX).calls;
    let last_pass = pass.last().map_or(0, |entry| entry.pass);
    let applied: Vec<_> = pass
        .iter()
        .filter(|entry| entry.pass == last_pass)
        .map(|entry| (entry.invocation(), entry.status))
        .collect();
    assert!(
        applied.contains(&(follower, Status::Failed as u8)),
        "{applied:?}"
    );
    assert!(
        applied.contains(&(newer, Status::Pending as u8)),
        "{applied:?}"
    );
    Ok(())
}

#[test]
fn retry_cut_by_the_deadline_goes_on_where_it_stopped() -> Outcome {
    let mut host = Prepared3::new()?;
    host.save(1, false)?;
    // The first one that waits never finds what it waits for; the second waits for the tool.
    host.save(WAITS_ALWAYS, false)?;
    let second = host.save(2, false)?;
    host.lot();
    assert_eq!(host.registry.later.len(), 2);
    host.runner.run_once(&host.registry);
    // Each pass past its deadline: the end; then the first one prepared again; then the
    // second, the first passed over, not prepared again.
    for _ in 0..3 {
        host.late_lot();
    }
    assert_eq!(host.prepares()?, [1, WAITS_ALWAYS, 2, WAITS_ALWAYS, 2]);
    assert_eq!(
        answer_to(&mut KeptAnswers::default(), &host.registry, second)?.status,
        Status::Pending
    );
    // Nothing more to do: no lot after that.
    assert!(!host.registry.global_work());
    host.late_lot();
    assert_eq!(host.prepares()?.len(), 5);
    Ok(())
}

#[test]
fn preparation_refused_at_its_start_is_recorded_with_its_failure() -> Outcome {
    let mut host = Prepared3::with(
        &settings_with(|values| values.job_max_running = 1),
        true,
        &WITNESSES_UNCOUNTED,
    )?;
    let applied = host
        .registry
        .topic("command.applied")
        .ok_or("command.applied")?;
    host.registry
        .subscribe(crate::ids::SourceId::live(1), &[applied])
        .ok_or("subscribed")?;
    let mut sorter = host.registry.event_sorter().ok_or("a sorter")?;
    // The one place of job taken by the first call: the second is refused when S2 starts it.
    let call = |host: &mut Prepared3| {
        queued(
            host.registry
                .call(&mut host.source, CallRequest::json("gi.save_as", "{}")),
        )
    };
    let first = call(&mut host)?;
    let second = call(&mut host)?;
    let report = host.lot();
    assert_eq!(report.applied, 2);
    assert_eq!(
        answer_to(&mut KeptAnswers::default(), &host.registry, second)?.error_code(),
        Some(codes::BUSY)
    );
    // Recorded once each, the refused one with its failure.
    let statuses: Vec<_> = host
        .registry
        .global_calls_page(0, usize::MAX)
        .calls
        .iter()
        .map(|entry| (entry.invocation(), entry.status))
        .collect();
    assert_eq!(
        statuses,
        [
            (first, Status::Pending as u8),
            (second, Status::Failed as u8)
        ]
    );
    // One `command.applied` per call.
    host.registry.sort_events(&mut sorter);
    let events = host.registry.read_events(&[applied], 0, 1024).events;
    let of = |invocation: crate::ids::InvocationId| {
        events
            .iter()
            .filter(|event| event.invocation == (invocation.source.to_word(), invocation.seq))
            .count()
    };
    assert_eq!((of(first), of(second)), (1, 1));
    Ok(())
}

#[test]
fn list_calls_refuses_a_track_with_the_global_record() -> Outcome {
    let mut host = Prepared3::new()?;
    let refused = called_at_once(
        &host.registry,
        &mut host.source,
        "session.list_calls",
        r#"{"scope":"global","track":0}"#,
    )?;
    assert_eq!(refused.error_code(), Some(codes::INVALID_ARGUMENTS));
    Ok(())
}

#[test]
fn ends_and_starts_left_two_passes_are_counted_once() -> Outcome {
    // Three ends applied in slices: two passes past their deadline each leave the others.
    let mut host = Prepared3::new()?;
    for value in 1..=3 {
        let args = format!("{{\"value\":{value}}}");
        called_at_once(&host.registry, &mut host.source, "gi.import", &args)?;
    }
    host.runner.run_once(&host.registry);
    host.lot();
    assert_eq!(host.registry.poses.len(), 3);
    assert_eq!(host.late_lot().deferred_by_budget, 2);
    assert_eq!(host.late_lot().deferred_by_budget, 1);
    assert_eq!(deferred(&host.registry), 2);
    // Three starts held for room, room made for all, then left by two passes past their
    // deadline: counted once, under their first wait, for want of a place.
    let mut host = Prepared3::with(
        &settings_with(|values| values.outbound_capacity = 3),
        true,
        &WITNESSES_UNCOUNTED,
    )?;
    for _ in 0..3 {
        fill_the_place_out(&host)?;
        queued(
            host.registry
                .call(&mut host.source, CallRequest::json("gi.save_as", "{}")),
        )?;
    }
    host.lot();
    assert_eq!(host.registry.held_starts.len(), 3);
    drain(&host.registry);
    assert_eq!(host.late_lot().deferred_by_budget, 2);
    assert_eq!(host.late_lot().deferred_by_budget, 1);
    assert_eq!(
        (deferred(&host.registry), deferred_by_room(&host.registry)),
        (0, 3)
    );
    Ok(())
}

#[test]
fn ends_in_slices_left_by_the_deadline_go_on_in_their_order() -> Outcome {
    let mut host = Prepared3::new()?;
    let import = |host: &mut Prepared3, value: i64| {
        let args = format!("{{\"value\":{value}}}");
        called_at_once(&host.registry, &mut host.source, "gi.import", &args)
            .map(|envelope| envelope.invocation)
    };
    let first = import(&mut host, 1)?;
    let second = import(&mut host, 2)?;
    drain(&host.registry);
    host.runner.run_once(&host.registry);
    // Both first slices; then, past the deadline, the first end goes on, the second waits.
    host.lot();
    assert_eq!(host.registry.poses.len(), 2);
    let report = host.late_lot();
    assert_eq!((report.applied, report.deferred_by_budget), (1, 1));
    assert_eq!(host.registry.poses.len(), 1);
    assert!(host.registry.global_work());
    host.lot();
    assert!(host.registry.poses.is_empty());
    assert_eq!(deferred(&host.registry), 1);
    let out = drain(&host.registry);
    let order: Vec<_> = out.iter().map(|envelope| envelope.invocation).collect();
    assert_eq!(order, [first, second]);
    Ok(())
}

#[test]
fn start_held_left_by_the_deadline_with_room_brings_the_next_pass() -> Outcome {
    let mut host = Prepared3::with(
        &settings_with(|values| values.outbound_capacity = 2),
        true,
        &WITNESSES_UNCOUNTED,
    )?;
    let wakes = count_service_wakes(&host.registry);
    fill_the_place_out(&host)?;
    fill_the_place_out(&host)?;
    let call = |host: &mut Prepared3| {
        queued(
            host.registry
                .call(&mut host.source, CallRequest::json("gi.save_as", "{}")),
        )
    };
    let first = call(&mut host)?;
    let second = call(&mut host)?;
    // The two calls deposited before a read of the queue woke the service once.
    assert_eq!(wakes_of(&wakes), 1);
    host.lot();
    assert_eq!(host.registry.held_starts.len(), 2);
    // Room for both: the reader wakes the conductor once.
    host.registry.take_outbound().ok_or("a filler")?;
    host.registry.take_outbound().ok_or("a filler")?;
    assert_eq!(wakes_of(&wakes), 2);
    // Past the deadline, the first start goes, the second waits with room left for it: the
    // pass says so itself, one wake.
    let report = host.late_lot();
    assert_eq!(report.deferred_by_budget, 1);
    assert_eq!(host.registry.held_starts.len(), 1);
    assert_eq!(wakes_of(&wakes), 3);
    assert!(conduct(&mut host));
    assert!(host.registry.held_starts.is_empty());
    let out = drain(&host.registry);
    let order: Vec<_> = out.iter().map(|envelope| envelope.invocation).collect();
    assert_eq!(order, [first, second]);
    Ok(())
}

#[test]
fn room_made_falls_when_nothing_waits() -> Outcome {
    let host = Prepared3::new()?;
    // Room made during a pass that leaves nothing waiting: no lot for it.
    host.registry
        .room_made
        .store(true, core::sync::atomic::Ordering::SeqCst);
    crate::boundary::wait_for_room(&host.registry, 0);
    assert!(!host.registry.global_work());
    Ok(())
}

#[test]
fn an_end_in_slices_left_by_a_full_table_runs_no_lot_until_room_is_made() -> Outcome {
    let mut host = Prepared3::with(&settings_with(least_queues), true, &WITNESSES_DROPPED)?;
    let wakes = count_service_wakes(&host.registry);
    let call = host.save(SLICED, false)?;
    host.lot();
    drain(&host.registry);
    host.runner.run_once(&host.registry);
    // Its first slice: the end goes on in the list of the ends in slices.
    host.lot();
    while host.registry.global_queue.pop().is_some() {}
    assert!(!host.registry.poses.is_empty());
    // The client reads no more: the outbound queue and the waiting table of node S2 full.
    fill_the_outbound_queue(&host.registry);
    while host.waiting.len() < host.registry.global_queue.capacity() {
        host.waiting.push_back(filler());
    }
    // The lots the wakes bring: the one asked already, then none while nothing is read.
    let most = LOTS_LOOKED_AT;
    let mut served = 0;
    let mut lots = 0;
    while served < wakes_of(&wakes) && lots < most {
        served = wakes_of(&wakes);
        host.lot();
        lots += 1;
    }
    assert_eq!(lots, 1, "a lot for nothing at each wake");
    assert!(!host.registry.poses.is_empty());
    // A take makes room: the service is woken, and the end goes on.
    host.registry.take_outbound().ok_or("an envelope out")?;
    assert!(wakes_of(&wakes) > served);
    let mut answers = KeptAnswers::default();
    let mut done = None;
    for _ in 0..most * 4 {
        host.lot();
        if let Some(answer) = answers.take(&host.registry, call) {
            done = Some(answer.status);
            break;
        }
    }
    assert_eq!(done, Some(Status::Done));
    Ok(())
}

#[test]
fn envelopes_passed_on_and_starts_spawned_are_counted() -> Outcome {
    let mut host = Prepared3::with(
        &settings_with(|values| values.outbound_capacity = 2),
        true,
        &WITNESSES_UNCOUNTED,
    )?;
    // An envelope left waiting, given to the outbound queue at the start of the pass.
    host.waiting.push_back(filler());
    let report = host.lot();
    assert_eq!(
        (report.applied, report.slices, report.passed_on),
        (0, 0, 1),
        "{report:?}"
    );
    drain(&host.registry);
    // A start held for want of room for its `pending`, spawned once room is made.
    fill_the_place_out(&host)?;
    fill_the_place_out(&host)?;
    queued(
        host.registry
            .call(&mut host.source, CallRequest::json("gi.save_as", "{}")),
    )?;
    host.lot();
    assert_eq!(host.registry.held_starts.len(), 1);
    host.registry.take_outbound().ok_or("a filler")?;
    let report = host.lot();
    assert!(host.registry.held_starts.is_empty());
    assert_eq!(
        (report.applied, report.slices, report.passed_on),
        (0, 0, 1),
        "{report:?}"
    );
    Ok(())
}

#[test]
fn no_global_record_at_a_capacity_of_zero() -> Outcome {
    let mut host = Prepared3::with(
        &settings_with(|values| {
            values.session_calls_capacity = crate::settings::bounds::SESSION_CALLS_CAPACITY_LEAST;
        }),
        true,
        &WITNESSES_DROPPED,
    )?;
    // No ring: nothing is made for a record that keeps nothing, nor lent to node S2.
    assert!(host.record.is_none());
    assert!(host.registry.open_global_record().is_none());
    host.save(0, false)?;
    let report = host.lot();
    // The global command applied, and nothing of it is read.
    assert_eq!(report.applied, 1, "{report:?}");
    assert!(
        host.registry
            .global_calls_page(0, usize::MAX)
            .calls
            .is_empty()
    );
    let global = called_at_once(
        &host.registry,
        &mut host.source,
        "session.list_calls",
        r#"{"scope":"global"}"#,
    )?
    .result_as::<crate::commands::CallList>()
    .cloned()
    .ok_or("a page")?;
    assert!(global.calls.is_empty());
    Ok(())
}

#[test]
fn list_calls_reads_the_global_record() -> Outcome {
    let mut host = Prepared3::new()?;
    let answered = host.save(0, false)?;
    host.lot();
    let read = |host: &mut Prepared3, args: &str| -> Outcome<crate::commands::CallList> {
        let envelope =
            called_at_once(&host.registry, &mut host.source, "session.list_calls", args)?;
        Ok(envelope
            .result_as::<crate::commands::CallList>()
            .cloned()
            .ok_or("a page")?)
    };
    let global = read(&mut host, r#"{"scope":"global"}"#)?;
    let names: Vec<_> = global
        .calls
        .iter()
        .map(|call| (call.invocation.clone(), call.name.clone(), call.pass > 0))
        .collect();
    assert_eq!(names, [(answered.to_string(), "gi.save".to_owned(), true)]);
    // A track by default: the global command is not there.
    let track = read(&mut host, "{}")?;
    assert!(
        track
            .calls
            .iter()
            .all(|call| call.invocation != answered.to_string() && call.pass == 0)
    );
    Ok(())
}

/// A session on the main track and the global commands of the module `gi`: the boundary of
/// a step, then node S2 for the step it began (`GlobalInput::tick`), the record of the
/// global commands kept across the lots.
struct GlobalSession {
    registry: Registry,
    main: Track,
    lent: TestWorld,
    waiting: VecDeque<Box<Envelope>>,
    record: Option<t3dd_collections::SequencedRing<crate::record::CallRecordEntry>>,
}

/// What a replay gives: each line with its status and its result, then the values of the
/// track and of what the lot lends.
type Replayed = (Vec<(usize, Status, serde_json::Value)>, i64, i64);

impl GlobalSession {
    fn new() -> Outcome<Self> {
        let (registry, main, lent) = gi_service()?;
        let record = registry.open_global_record();
        Ok(Self {
            registry,
            main,
            lent,
            waiting: VecDeque::new(),
            record,
        })
    }

    /// One lot of service: the boundary of the next step, then node S2 for that step; the
    /// answers given back.
    #[expect(
        clippy::vec_box,
        reason = "the box of a call moves between the queues and tables, never copied"
    )]
    fn lot(&mut self) -> Vec<Box<Envelope>> {
        service_lot(
            &self.registry,
            &mut self.main,
            &mut self.lent,
            &mut self.waiting,
            self.record.as_mut(),
        );
        drain(&self.registry)
    }

    /// Replays `script` from its first step until it is done.
    fn replay(&mut self, script: crate::record::Script) -> Outcome<Replayed> {
        let mut run =
            crate::record::ScriptRun::new(script, 1, crate::endpoint::Grants::interface(), true);
        for _ in 0..32 {
            if run.is_done() {
                break;
            }
            let _checkpoint = run.submit_due(&self.registry, TickIndex(self.main.tick));
            for envelope in self.lot() {
                run.collect(&self.registry, &envelope);
            }
        }
        assert!(
            run.is_done() && run.stopped().is_none(),
            "{:?}",
            run.stopped()
        );
        let mut results = Vec::new();
        for line in run.results() {
            let envelope: serde_json::Value = serde_json::from_str(&line.envelope)?;
            results.push((line.line, line.status, envelope["result"].clone()));
        }
        Ok((results, self.main.world.value, self.lent.value))
    }
}

#[test]
fn exported_session_with_global_calls_replays_alike() -> Outcome {
    let mut session = GlobalSession::new()?;
    let mut source = interface();
    // Two calls of the track and a global call (a value the whole host shares, as a setting)
    // accepted at the same boundary, then a call of the track again three steps later. The
    // global call, of the rank 0 of its pass, applies after the second call of the track.
    for (calls, then) in [
        (
            &[
                ("demo.set", "{\"value\":3}"),
                ("gi.set", "{\"value\":7}"),
                ("demo.set", "{\"value\":5}"),
            ][..],
            2,
        ),
        (&[("demo.set", "{\"value\":4}")][..], 0),
    ] {
        let mut invocations = Vec::new();
        for (name, args) in calls {
            invocations.push(queued(
                session
                    .registry
                    .call(&mut source, CallRequest::json(name, args)),
            )?);
        }
        let answers = session.lot();
        for invocation in invocations {
            assert_eq!(answer_of(&answers, invocation)?.status, Status::Done);
        }
        for _ in 0..then {
            session.lot();
        }
    }
    let exported = exported_with(&session.registry, &mut source, "{}")?;
    assert_eq!(exported.lost_calls, 0);
    let script = crate::record::Script::parse(&exported.script)?;
    // The global call is in the script at the step of the boundary that accepted it, after
    // the calls that boundary applied: the pass of node S2 orders it, not its rank.
    let lines: Vec<(String, Option<u64>)> = script
        .lines
        .iter()
        .filter_map(|line| match line {
            crate::record::ScriptLine::Call(call) => Some((call.name.clone(), call.tick)),
            crate::record::ScriptLine::Checkpoint(_) | crate::record::ScriptLine::JobEnd(_) => None,
        })
        .collect();
    assert_eq!(
        lines,
        [
            ("demo.set".to_owned(), Some(0)),
            ("demo.set".to_owned(), Some(0)),
            ("gi.set".to_owned(), Some(0)),
            ("demo.set".to_owned(), Some(3)),
        ]
    );
    // The export of another track leaves the global call aside, and says so.
    let left = exported_with(&session.registry, &mut source, "{\"track\":1}")?.global_calls_left;
    assert_eq!(left, 1);
    // Replayed twice, on two hosts born alike: the same results, the same state as the
    // session that was exported.
    let first = GlobalSession::new()?.replay(script.clone())?;
    let second = GlobalSession::new()?.replay(script)?;
    assert_eq!(first, second);
    assert_eq!(
        (first.1, first.2),
        (session.main.world.value, session.lent.value)
    );
    assert_eq!((first.1, first.2), (4, 7));
    assert_eq!(first.0.len(), lines.len());
    assert!(first.0.iter().all(|(_, status, _)| *status == Status::Done));
    Ok(())
}

/// A global line holds the main track at the step after its own until it is answered, and the line
/// of a track behind it is not given before: what the global line changes falls at the step it did
/// when recorded. Faults posed: the track held at the next line alone → it runs past that step and
/// the change comes late; the line behind given at once → it is applied before the change.
#[test]
fn a_global_line_holds_the_main_track_until_it_is_answered() -> Outcome {
    let mut session = GlobalSession::new()?;
    let mut run = super::replay_of(
        1,
        &[
            r#"{"call":"gi.set","args":{"value":7},"track":0,"tick":1}"#,
            r#"{"call":"demo.set","args":{"value":5},"track":0,"tick":4}"#,
        ],
        crate::endpoint::Grants::interface(),
    )?
    .holding_main();
    let _ = run.submit_due(&session.registry, TickIndex(0));
    assert!(session.lot().is_empty());
    let _ = run.submit_due(&session.registry, TickIndex(1));
    assert_eq!(run.main_hold(&session.registry), Some(TickIndex(2)));
    // A turn at the step of the second line, the first not answered: nothing is given.
    let _ = run.submit_due(&session.registry, TickIndex(4));
    assert_eq!(run.main_hold(&session.registry), Some(TickIndex(2)));
    let answers = session.lot();
    assert_eq!(answers.len(), 1, "the global line alone");
    assert_eq!((session.lent.value, session.main.world.value), (7, 0));
    for envelope in answers {
        run.collect(&session.registry, &envelope);
    }
    assert_eq!(run.main_hold(&session.registry), Some(TickIndex(4)));
    run.end(&session.registry);
    Ok(())
}

/// Fixed (test): a track that lives beside the main one.
const BESIDE: TrackId = TrackId::from_raw(1);

/// The export of a session says at which step of its own another track applied the version a global
/// command made, and its text reads back the same. Fault posed: the steps noted left out of the
/// export → a replay lets that track take the version at any step.
#[test]
fn an_export_says_where_another_track_applied_a_version() -> Outcome {
    let mut session = GlobalSession::new()?;
    let mut source = interface();
    queued(
        session
            .registry
            .call(&mut source, CallRequest::json("gi.set", "{\"value\":7}")),
    )?;
    session.lot();
    // The pass of that lot closes the version 4, which the track beside applies at its step 6.
    session.registry.note_version_closed(4);
    session
        .registry
        .note_version_applied(TrackId::MAIN, 4, TickIndex(1));
    session
        .registry
        .note_version_applied(BESIDE, 4, TickIndex(6));
    let exported = exported_with(&session.registry, &mut source, "{}")?.script;
    assert!(exported.contains(r#""applied":{"1":6}"#), "{exported}");
    let script = crate::record::Script::parse(&exported)?;
    assert_eq!(script.to_text(), exported);
    Ok(())
}

/// A replay holds another track at the step it applied the next version at, one version at a time:
/// the line of the second version waits for the answer of the first. Fault posed: both given at
/// once → the track is held for the first alone, and takes the second there too. The step held dates
/// a version only while the line that makes it is not answered. Fault posed: it always does → a
/// setting a person writes during the replay waits for the step of a later line.
#[test]
fn a_replay_holds_another_track_for_one_version_at_a_time() -> Outcome {
    let mut session = GlobalSession::new()?;
    let _beside = Track::open(&session.registry, BESIDE)?;
    let line = |value: i64, at: u64| {
        format!(
            r#"{{"call":"gi.set","args":{{"value":{value}}},"track":0,"tick":0,"applied":{{"1":{at}}}}}"#
        )
    };
    let mut run = super::replay_of(
        1,
        &[&line(7, 6), &line(8, 9)],
        crate::endpoint::Grants::interface(),
    )?
    .holding_main();
    for (value, at) in [(7, 6), (8, 9)] {
        assert_eq!(
            run.track_holds(),
            Some(&[(BESIDE, at)][..]),
            "held for the version {value}"
        );
        let held = Some(TickIndex(at));
        crate::test_support::hold_for_replay(&session.registry, BESIDE, held);
        assert_eq!(session.registry.version_hold(BESIDE), None, "not given");
        let _ = run.submit_due(&session.registry, TickIndex(session.main.tick));
        assert_eq!(session.registry.version_hold(BESIDE), held, "given");
        let answers = session.lot();
        assert_eq!(answers.len(), 1, "one line given");
        assert_eq!(session.lent.value, value);
        for envelope in answers {
            run.collect(&session.registry, &envelope);
        }
        assert!(run.track_holds_moved(), "answered");
        assert_eq!(session.registry.version_hold(BESIDE), None, "answered");
    }
    assert_eq!(run.track_holds(), Some(&[][..]));
    assert!(run.is_done(), "{:?}", run.results());
    run.end(&session.registry);
    Ok(())
}

/// The line of a version waits for a person: the step held dates no version until she approves it, then
/// that of the line. Fault posed: the line counted as given while it waits → a setting a person writes
/// meanwhile waits for the step of that line.
#[test]
fn a_version_that_waits_for_a_person_dates_no_other() -> Outcome {
    let mut session = GlobalSession::new()?;
    let _beside = Track::open(&session.registry, BESIDE)?;
    let line = r#"{"call":"gi.set","args":{"value":7},"track":0,"tick":0,"applied":{"1":6}}"#;
    let effect = session
        .registry
        .find("gi.set")
        .and_then(|id| session.registry.decl(id))
        .ok_or("gi.set")?
        .effect();
    let grants = crate::endpoint::Grants::interface().under_confirmation(effect);
    let mut run = super::replay_of(1, &[line], grants)?.holding_main();
    let _ = run.track_holds();
    let held = Some(TickIndex(6));
    crate::test_support::hold_for_replay(&session.registry, BESIDE, held);
    let _ = run.submit_due(&session.registry, TickIndex(session.main.tick));
    let (token, _) = run.waits_for_person().ok_or("the replay waits")?;
    run.take_approved(&session.registry);
    assert_eq!(session.registry.version_hold(BESIDE), None, "asked");
    let approved = super::called_at_once(
        &session.registry,
        &mut interface(),
        "confirmation.approve",
        &format!("{{\"token\":\"{token:x}\"}}"),
    )?;
    assert_eq!(approved.status, Status::Done, "{approved:?}");
    run.take_approved(&session.registry);
    assert_eq!(session.registry.version_hold(BESIDE), held, "given");
    for envelope in session.lot() {
        run.collect(&session.registry, &envelope);
    }
    assert_eq!(session.registry.version_hold(BESIDE), None, "answered");
    assert_eq!(session.lent.value, 7);
    assert!(run.is_done(), "{:?}", run.results());
    run.end(&session.registry);
    Ok(())
}

/// The lines a replay counts late for one version, given at the step 0 of the main track and applied
/// at the step 6 of the track beside in the session: `beside` steps of that track, then `main` steps
/// of the main one, are played before its answer is read.
fn late_with(beside: u64, main: u64) -> Outcome<u32> {
    let mut session = GlobalSession::new()?;
    let mut track = Track::open(&session.registry, BESIDE)?;
    let line = r#"{"call":"gi.set","args":{"value":7},"track":0,"tick":0,"applied":{"1":6}}"#;
    let mut run =
        super::replay_of(1, &[line], crate::endpoint::Grants::interface())?.holding_main();
    let _ = run.track_holds();
    let _ = run.submit_due(&session.registry, TickIndex(session.main.tick));
    for _ in 0..beside {
        track.step(&session.registry);
    }
    let answers = session.lot();
    assert_eq!(answers.len(), 1, "one answer");
    for _ in 0..main {
        session.main.step(&session.registry);
    }
    for envelope in answers {
        run.collect(&session.registry, &envelope);
    }
    assert!(run.is_done(), "{:?}", run.results());
    run.end(&session.registry);
    Ok(run.lines_late())
}

/// A track that played past the step of a version before the version came, `script.hold_max_ms`
/// passed, makes the line of that version late, and the report counts it once. Fault posed: only the
/// lines given late counted → 0, and nothing says the replay is not exact.
#[test]
fn a_version_a_track_takes_past_its_step_counts_its_line_late() -> Outcome {
    assert_eq!(late_with(6, 0)?, 0, "each at its step");
    assert_eq!(late_with(7, 0)?, 1, "the track beside past it");
    assert_eq!(late_with(6, 1)?, 1, "the main track past it");
    assert_eq!(late_with(7, 1)?, 1, "both, one line");
    Ok(())
}

/// A host whose next lot holds a newer prepared command at the head of the global queue for
/// want of a place for its answer: the end of a job that gives the tool back, then a prepared
/// command that answers at once, behind them a command waiting for a retry; the outbound
/// queue full, the waiting table two places from its reserve, what the end applied writes
/// reserved. The end takes a place and makes the retry due, the retry takes the last. With
/// the calls of the holder, of the retried one and of the newer one.
fn a_newer_one_to_hold_at_the_head() -> Outcome<(Prepared3, [crate::ids::InvocationId; 3])> {
    let settings = settings_with(least_queues);
    let mut host = Prepared3::with(&settings, true, &WITNESSES_DROPPED)?;
    let room = host.registry.global_queue.capacity();
    host.waiting = VecDeque::with_capacity(room);
    let holder = host.save(1, false)?;
    host.lot();
    drain(&host.registry);
    host.runner.run_once(&host.registry);
    let newer = host.save(0, false)?;
    host.main.step(&host.registry);
    let waits = numbered(90, 1);
    let retried = waits.invocation;
    host.registry.later.push(waits).map_err(|_| "a place")?;
    fill_the_outbound_queue(&host.registry);
    while host.waiting.len() + 2 < room {
        host.waiting.push_back(filler());
    }
    host.lent
        .resource::<ToolSlot>()
        .ok_or("the slot")?
        .poses
        .reserve(room);
    Ok((host, [holder, retried, newer]))
}

#[test]
fn prepared_command_keeps_the_bound_of_the_waiting_table() -> Outcome {
    let (mut host, [holder, retried, newer]) = a_newer_one_to_hold_at_the_head()?;
    let room = host.registry.global_queue.capacity();
    // The end takes a place and makes the retry due; the newer one finds a place, then the
    // retry takes the last: the newer one waits at the head of the queue.
    let counted = allocations_of!(|| {
        host.lot();
    });
    assert_eq!(counted, 0, "the table never grows past its reserve");
    assert!(host.waiting.len() <= room);
    assert_eq!(host.registry.global_front.len(), 1, "the newer one waits");
    // Room made: everything answers, the retry the end made due before the newer one.
    let mut answers = Vec::new();
    for _ in 0..3 {
        answers.extend(drain(&host.registry));
        host.lot();
    }
    answers.extend(drain(&host.registry));
    let seen: Vec<crate::ids::InvocationId> = answers
        .iter()
        .map(|envelope| envelope.invocation)
        .filter(|invocation| [holder, retried, newer].contains(invocation))
        .collect();
    assert_eq!(seen, [holder, retried, newer]);
    Ok(())
}

#[test]
fn start_held_again_is_counted_once() -> Outcome {
    let settings = settings_with(|values| {
        values.inbound_capacity = crate::settings::bounds::INBOUND_CAPACITY_LEAST;
        values.outbound_capacity = 1;
    });
    let mut host = Prepared3::with(&settings, true, &WITNESSES_UNCOUNTED)?;
    let room = host.registry.global_queue.capacity();
    host.waiting = VecDeque::with_capacity(room);
    // The one place out taken: the start of the prepared command is held, and counted.
    fill_the_place_out(&host)?;
    queued(
        host.registry
            .call(&mut host.source, CallRequest::json("gi.save_as", "{}")),
    )?;
    host.lot();
    assert_eq!(host.registry.held_starts.len(), 1);
    assert_eq!(deferred_by_room(&host.registry), 1);
    // The table at its reserve, the place out made again. The start is tried: emptying the
    // table takes the place first, its `pending` finds none, and it goes back to its list.
    while host.waiting.len() < room {
        host.waiting.push_back(filler());
    }
    host.registry.take_outbound().ok_or("a place made")?;
    let played = TickIndex(host.main.tick);
    let (registry, input) = host.input(played, None);
    let mut pass = crate::boundary::ServicePass::start(registry, input, false);
    pass.restart_held();
    pass.count_left();
    assert_eq!(host.registry.held_starts.len(), 1, "held again");
    // A pass with the outbound queue full leaves it again: still counted once.
    host.lot();
    assert_eq!(host.registry.held_starts.len(), 1);
    assert_eq!(deferred_by_room(&host.registry), 1);
    Ok(())
}

#[test]
fn start_left_then_served_in_one_pass_is_not_counted_again() -> Outcome {
    let mut host = host_with_one_place_out(&WITNESSES_UNCOUNTED)?;
    // The holder takes the tool and its job starts; the second waits for the tool.
    host.save(1, false)?;
    host.save(2, false)?;
    host.lot();
    assert_eq!(host.registry.later.len(), 1);
    drain(&host.registry);
    // The holder's end gives the tool back in a pass whose one place out is taken: the
    // second, prepared again after the last try of the starts held, is held there, and
    // counted at the end of the pass, for want of a place.
    host.runner.run_once(&host.registry);
    fill_the_place_out(&host)?;
    let report = host.lot();
    assert_eq!(host.registry.held_starts.len(), 1);
    assert_eq!(report.deferred_by_room, 1);
    assert_eq!(deferred_by_room(&host.registry), 1);
    // A pass begins with the place out taken and leaves the start; a reader takes an answer,
    // and the same pass serves it: it waited no pass more, nothing more is counted.
    let played = TickIndex(host.main.tick);
    let (registry, input) = host.input(played, None);
    let mut pass = crate::boundary::ServicePass::start(registry, input, false);
    pass.restart_held();
    registry.take_outbound().ok_or("a place made")?;
    pass.restart_held();
    pass.count_left();
    assert!(host.registry.held_starts.is_empty());
    assert_eq!(
        (deferred(&host.registry), deferred_by_room(&host.registry)),
        (0, 1)
    );
    Ok(())
}

/// A runner of test that keeps the jobs for `run_once`, then refuses each once told to.
struct RefusingOnceTold {
    keeps: std::sync::Arc<HeldJobs>,
    refuses: std::sync::Arc<core::sync::atomic::AtomicBool>,
}

impl crate::jobs::BackgroundRunner for RefusingOnceTold {
    fn spawn(&self, task: crate::jobs::JobTask) -> Result<(), Box<crate::jobs::SpawnRefused>> {
        if self.refuses.load(core::sync::atomic::Ordering::SeqCst) {
            crate::jobs::BackgroundRunner::spawn(&RefusingRunner, task)
        } else {
            self.keeps.spawn(task)
        }
    }
}

#[test]
fn retry_that_changes_the_order_counts_each_wait_once() -> Outcome {
    let mut host = Prepared3::with(&settings(), false, &WITNESSES_UNCOUNTED)?;
    let refuses = std::sync::Arc::new(core::sync::atomic::AtomicBool::new(false));
    host.registry.set_runner(Box::new(RefusingOnceTold {
        keeps: std::sync::Arc::clone(&host.runner),
        refuses: std::sync::Arc::clone(&refuses),
    }));
    // A budget spent by the first call: the boundary of the main track leaves the four
    // global calls, each counted there once, and marked.
    let budget = host.main.budget;
    host.spend_the_budget_first()?;
    host.save(1, false)?;
    host.save(WAITS_ALWAYS, false)?;
    host.save(2, false)?;
    host.save(3, false)?;
    host.main.step(&host.registry);
    assert_eq!(deferred(&host.registry), 4);
    host.main.budget = budget;
    // The holder takes the tool; the three others wait for a retry, each entering its list
    // without the mark the track gave it: nothing is counted at S2 yet.
    host.lot();
    assert_eq!(host.registry.later.len(), 3);
    assert_eq!(deferred(&host.registry), 4);
    // The holder's end, the one element of a pass past its deadline, makes the retry due:
    // the deadline cuts it before the three, each counted.
    host.runner.run_once(&host.registry);
    host.late_lot();
    assert_eq!(deferred(&host.registry), 7);
    // The retry goes on: the first, prepared again, waits anew behind the two others, left
    // again; no new wait left.
    host.late_lot();
    assert_eq!(deferred(&host.registry), 7);
    // Every job refused: the next takes the tool, and the end of its refused job gives it
    // back. The retry, due again from the first, puts the last behind the one prepared
    // again, and the deadline cuts it before both: only that one waits anew.
    refuses.store(true, core::sync::atomic::Ordering::SeqCst);
    host.late_lot();
    assert_eq!(host.prepares()?, [1, WAITS_ALWAYS, 2, 3, WAITS_ALWAYS, 2]);
    assert_eq!(deferred(&host.registry), 8);
    Ok(())
}

/// Says whether its caller holds the scope `admin`, as the context of the command reads it:
/// 1 when it does.
fn gi_grants(_raw: &dyn Reflect, out: &mut dyn Reflect, ctx: &mut ControlCtx<'_>) -> HandlerResult {
    value_as_mut::<ValueResult>(out)
        .ok_or_else(crate::gate::internal)?
        .value = i64::from(ctx.caller_grants().admin());
    Ok(Applied::Done)
}

/// A global command applied at node S2, which reads the scopes of its caller there.
static GI_GRANTS: CommandDecl = CommandDecl::new(
    "gi.read",
    "Say whether the caller holds the scope admin.",
    desc!(crate::commands::NoArgs),
    desc!(ValueResult),
    Entry::Control(gi_grants),
)
.examples(ONE)
.plan(plan)
.global();

static GI_GRANTS_SET: CommandSet = CommandSet {
    module: Some(ModuleName("gi")),
    commands: &[&GI_GRANTS],
    topics: &[],
};

#[test]
fn caller_grants_survive_until_the_boundary() -> Outcome {
    let registry = registry_with(&settings(), host(true), |builder| {
        builder.add_set(&GI_GRANTS_SET)
    })?;
    let mut main = Track::open(&registry, TrackId::MAIN)?;
    let mut lent = TestWorld::lent(&main.limits);
    let mut waiting = VecDeque::new();
    let source = |number, grants: crate::endpoint::Grants| {
        CallSource::new(
            number,
            crate::ids::CallOrigin::Link,
            grants,
            (crate::ids::AuthorKind::Agent, 1),
            false,
        )
    };
    let every = crate::endpoint::Grants::NONE.grant_all();
    let mut admin = source(2, every.grant_admin());
    let mut plain = source(3, every);
    let by_admin = queued(registry.call(&mut admin, CallRequest::json("gi.read", "{}")))?;
    let by_plain = queued(registry.call(&mut plain, CallRequest::json("gi.read", "{}")))?;
    // Applied two lots later, without their sources: each reads the scopes of its caller.
    service_lot(&registry, &mut main, &mut lent, &mut waiting, None);
    service_lot(&registry, &mut main, &mut lent, &mut waiting, None);
    let out = drain(&registry);
    let admin_of = |invocation| -> Outcome<Option<i64>> {
        Ok(answer_of(&out, invocation)?
            .result_as::<ValueResult>()
            .map(|result| result.value))
    };
    assert_eq!(admin_of(by_admin)?, Some(1));
    assert_eq!(admin_of(by_plain)?, Some(0));
    Ok(())
}

/// The end of a job left in the queue of a track closed for good ends its job: its place
/// leaves the running jobs, as at a boundary (`job_applied`), never kept running for ever.
#[test]
fn a_job_end_left_at_the_closing_ends_its_job() -> Outcome {
    let (registry, runner) = ends_registry()?;
    let main = Track::open(&registry, TrackId::MAIN)?;
    let mut source = interface();
    let job = start_job(&registry, &mut source, "gi.track.run")?;
    // Its end enters the queue of the track.
    runner.run_once(&registry);
    let running = registry.job_info(job).map(|info| info.state);
    registry.close_track_for_good(main.commands, None);
    let ended = registry.job_info(job).map(|info| info.state);
    assert_ne!(ended, running, "the job ended");
    assert!(
        ended.is_none() || ended == Some(JobState::Failed),
        "{running:?} -> {ended:?}"
    );
    Ok(())
}

/// The end of a job that waited for room in the queue of a track closed for good is woken by
/// the closing, and ends that no track is open, never asleep for ever.
#[test]
fn a_job_end_waiting_room_ends_at_the_closing() -> Outcome {
    let (registry, runner) = ends_registry()?;
    let main = Track::open(&registry, TrackId::MAIN)?;
    let mut source = interface();
    let job = start_job(&registry, &mut source, "gi.track.run")?;
    let inbound = end_asleep_the_queue_full(&registry, &runner)?;
    // Read before the closing: once closed, the track is no longer found open.
    let room = &inbound.ends_waiting_room;
    registry.close_track_for_good(main.commands, None);
    assert!(room.is_empty(), "taken out of the list");
    assert_eq!(runner.held(), 1, "woken by the closing");
    runner.run_once(&registry);
    let answers = drain(&registry);
    assert!(
        answers.iter().any(|answer| answer.job == Some(job)
            && answer.error.as_ref().map(CommandError::code) == Some(codes::NOT_FOUND)),
        "{answers:?}"
    );
    Ok(())
}

/// Every end that waits for room in the queue of a track is woken at the closing for good, the
/// queue full or not: none sleeps for ever (`Registry::wake_every_end_waiting_room`). A queue
/// full as the closing wakes them — refilled after it was emptied — is made by hand.
#[test]
fn every_end_waiting_room_is_woken_the_queue_full() -> Outcome {
    let (registry, runner) = ends_registry()?;
    let _main = Track::open(&registry, TrackId::MAIN)?;
    let mut source = interface();
    start_job(&registry, &mut source, "gi.track.run")?;
    let inbound = end_asleep_the_queue_full(&registry, &runner)?;
    registry.wake_every_end_waiting_room(inbound);
    assert_eq!(runner.held(), 1, "woken, the queue full");
    assert_eq!(ends_waiting_room(&registry, TrackId::MAIN), 0);
    Ok(())
}

/// The end of a job that waits in the queue of its track, which no boundary plays any more at the
/// stop, is told cancelled; a job that had failed is told failed, with its own error, the closing
/// of its track included. Faults posed: the tables closed first → a job done is told failed, its
/// track closed; the error of the closing in place of its own → the cause is lost.
#[test]
fn the_end_left_in_the_queue_of_a_track_says_what_it_was() -> Outcome {
    for (failed, closed, state, code) in [
        (false, false, JobState::Cancelled, codes::CANCELLED),
        (true, false, JobState::Failed, codes::INTERNAL),
        (true, true, JobState::Failed, codes::INTERNAL),
    ] {
        let (registry, runner) = ends_registry()?;
        let _main = Track::open(&registry, TrackId::MAIN)?;
        let mut source = interface();
        let job = start_job(&registry, &mut source, "gi.track.run")?;
        while runner.run_once(&registry) > 0 {}
        let inbound = registry.track(TrackId::MAIN).ok_or("the main track")?;
        if failed {
            let mut end = inbound.inbound.pop().ok_or("the end of the job")?;
            end.fail(crate::gate::internal());
            assert!(inbound.inbound.push(end).is_ok());
        }
        if closed {
            assert!(registry.close_track(TrackId::MAIN));
        }
        let _left = registry.end_jobs_left();
        assert_eq!(registry.job_info(job).map(|info| info.state), Some(state));
        let told = core::iter::from_fn(|| registry.take_outbound())
            .find(|envelope| envelope.job == Some(job))
            .ok_or("the end of the job is answered")?;
        assert_eq!(told.error_code(), Some(code), "{told:?}");
    }
    Ok(())
}

/// A host that stops closes the table of every track but the main one, whatever their numbers: the
/// one that follows the main track, one past numbers never opened, both. Fault posed: the numbers
/// counted from the tracks opened → the track past a number never opened stays open, and the stop
/// waits its whole due for the end of a job of that track.
#[test]
fn the_stop_closes_every_other_track_whatever_its_number() -> Outcome {
    /// Fixed (test): the track that follows the main one, and one past numbers never opened.
    const NEXT: TrackId = TrackId::from_raw(1);
    const FAR: TrackId = TrackId::from_raw(4);
    for others in [&[NEXT][..], &[FAR], &[NEXT, FAR]] {
        let (registry, _runner) = ends_registry()?;
        let _main = Track::open(&registry, TrackId::MAIN)?;
        // Held to the end of the case: only the stop closes them.
        let mut held = Vec::new();
        for other in others {
            held.push(Track::open(&registry, *other)?);
            assert!(registry.track(*other).is_some(), "{other:?} is open");
        }
        registry.close_every_other_track();
        for other in others {
            assert!(registry.track(*other).is_none(), "{other:?} in {others:?}");
        }
        assert!(registry.track(TrackId::MAIN).is_some(), "{others:?}");
    }
    Ok(())
}

/// The table of a track closed by itself, its boundary never played again (the stop of the host),
/// wakes the end that waits for room in its queue. Fault posed: no wake → the job sleeps, and the
/// stop waits for it until its due.
#[test]
fn closing_a_track_wakes_the_end_waiting_room() -> Outcome {
    let (registry, runner) = ends_registry()?;
    let _main = Track::open(&registry, TrackId::MAIN)?;
    let mut source = interface();
    start_job(&registry, &mut source, "gi.track.run")?;
    let _inbound = end_asleep_the_queue_full(&registry, &runner)?;
    assert!(registry.close_track(TrackId::MAIN));
    assert_eq!(runner.held(), 1, "woken");
    assert_eq!(ends_waiting_room(&registry, TrackId::MAIN), 0);
    Ok(())
}

/// The end of a job whose command the registry no longer finds is ended all the same: failed,
/// its place among the running jobs given back (a second job starts under a bound of one), and
/// `job.finished` said with the state failed (`fail_and_finish`).
#[test]
fn a_job_end_without_its_command_ends_its_job() -> Outcome {
    let (registry, runner) = ends_registry()?;
    let mut main = Track::open(&registry, TrackId::MAIN)?;
    let mut heard = crate::test_support::Heard::of(&registry, &["job.finished"])?;
    registry
        .live
        .job_max_running
        .store(1, std::sync::atomic::Ordering::Relaxed);
    let mut source = interface();
    let job = start_job(&registry, &mut source, "gi.track.run")?;
    runner.run_once(&registry);
    let inbound = registry.track(TrackId::MAIN).ok_or("the main track")?;
    let mut end = inbound.inbound.pop().ok_or("its end in the queue")?;
    end.command = None;
    assert!(inbound.inbound.push(end).is_ok());
    main.step(&registry);
    assert_eq!(
        registry.job_info(job).map(|info| info.state),
        Some(JobState::Failed)
    );
    let finished = finished_words(&mut heard, &registry);
    assert_eq!(
        finished,
        vec![(job.raw().to_word(), u64::from(JobState::Failed.byte()))],
        "job.finished said, failed"
    );
    // Its place given back: under a bound of one running job, another starts.
    let again = called_at_once(&registry, &mut source, "gi.track.run", "{}")?;
    assert_eq!(again.status, Status::Pending, "{again:?}");
    Ok(())
}

/// The end of a job a track removed started is never applied to the track born at its place:
/// it entered the queue of the place in a later generation, and ends with its job, the world of
/// the track born untouched
/// (`docs/specs/P1-coeur-du-moteur/002-boucle-d-image/002-architecture-conducteur-et-lots.md`
/// A46.10).
#[test]
fn a_job_end_of_a_track_removed_is_never_applied_to_the_track_born_at_its_place() -> Outcome {
    let (registry, runner) = ends_registry()?;
    let main = Track::open(&registry, TrackId::MAIN)?;
    let mut source = interface();
    let job = start_job(&registry, &mut source, "gi.track.run")?;
    // The track removed, its job not run yet; a track born at its place.
    registry.close_track_for_good(main.commands, None);
    let mut born = Track::open(&registry, TrackId::MAIN)?;
    // The job ends now: its end enters the queue of the place.
    runner.run_once(&registry);
    born.step(&registry);
    assert_eq!(
        registry.job_info(job).map(|info| info.state),
        Some(JobState::Failed),
        "never applied by the track born"
    );
    let answers = drain(&registry);
    assert!(
        answers.iter().any(|answer| answer.job == Some(job)
            && answer.error.as_ref().map(CommandError::code) == Some(codes::NOT_FOUND)),
        "{answers:?}"
    );
    Ok(())
}

/// The end of a job a track started, coming after the track was removed, born again and removed
/// again, is answered all the same: the job fails, its place given back, `job.finished` said
/// (`Registry::deposit`, `Deposit::Gone`).
#[test]
fn a_late_job_end_after_two_removals_is_answered() -> Outcome {
    let (registry, runner) = ends_registry()?;
    let mut heard = crate::test_support::Heard::of(&registry, &["job.finished"])?;
    registry
        .live
        .job_max_running
        .store(1, std::sync::atomic::Ordering::Relaxed);
    let first = Track::open(&registry, TrackId::MAIN)?;
    let mut source = interface();
    let job = start_job(&registry, &mut source, "gi.track.run")?;
    registry.close_track_for_good(first.commands, None);
    let second = Track::open(&registry, TrackId::MAIN)?;
    registry.close_track_for_good(second.commands, None);
    runner.run_once(&registry);
    assert_eq!(
        registry.job_info(job).map(|info| info.state),
        Some(JobState::Failed)
    );
    let answers = drain(&registry);
    assert!(
        answers.iter().any(|answer| answer.job == Some(job)
            && answer.error.as_ref().map(CommandError::code) == Some(codes::NOT_FOUND)),
        "{answers:?}"
    );
    let finished = finished_words(&mut heard, &registry);
    assert_eq!(
        finished,
        vec![(job.raw().to_word(), u64::from(JobState::Failed.byte()))]
    );
    // Its place given back: a third table opens, and a job of it starts under a bound of one.
    let _third = Track::open(&registry, TrackId::MAIN)?;
    let again = called_at_once(&registry, &mut source, "gi.track.run", "{}")?;
    assert_eq!(again.status, Status::Pending, "{again:?}");
    Ok(())
}

/// A job asked of a track whose table is not open — removed, to be born again — belongs to the
/// next generation of its table: the track born at its place applies its end, never a later one,
/// and its generation is never 0.
#[test]
fn a_job_of_a_track_not_open_belongs_to_its_next_table() -> Outcome {
    let (registry, runner) = ends_registry()?;
    let main = Track::open(&registry, TrackId::MAIN)?;
    let removed = main.commands.generation();
    registry.close_track_for_good(main.commands, None);
    let mut source = interface();
    let job = start_job(&registry, &mut source, "gi.track.run")?;
    let mut born = Track::open(&registry, TrackId::MAIN)?;
    assert_eq!(born.commands.generation(), removed + 1);
    runner.run_once(&registry);
    born.step(&registry);
    assert_eq!(
        registry.job_info(job).map(|info| info.state),
        Some(JobState::Finished),
        "applied by the track born"
    );
    Ok(())
}

/// A call a track admitted keeps the generation it was admitted in: going on as a job while the
/// table of its track closes in that generation, it is refused that no track is open, and the
/// place it took is given back (`Registry::job_generation_given`).
#[test]
fn a_call_of_a_track_closed_since_never_goes_on_as_a_job() -> Outcome {
    let (registry, _runner) = ends_registry()?;
    registry
        .live
        .job_max_running
        .store(1, std::sync::atomic::Ordering::Relaxed);
    let main = Track::open(&registry, TrackId::MAIN)?;
    let mut source = interface();
    let ticket = registry.call(
        &mut source,
        CallRequest::json("demo.set", "{\"value\":5}").on(TrackId::MAIN),
    );
    assert!(matches!(ticket, CallTicket::Queued(_)));
    let inbound = registry.track(TrackId::MAIN).ok_or("the main track")?;
    let mut call = inbound.inbound.pop().ok_or("the call in the queue")?;
    assert_eq!(
        call.generation,
        main.commands.generation(),
        "admitted in it"
    );
    // The table closes in its generation while its boundary plays the call, which goes on as a
    // job.
    assert!(registry.close_track(TrackId::MAIN));
    registry.continue_as_job(&mut call, &DEMO_SET);
    assert_eq!(call.status, Status::Failed, "{call:?}");
    assert_eq!(call.job, None);
    assert_eq!(
        call.error.as_ref().map(CommandError::code),
        Some(codes::NOT_FOUND)
    );
    // Its place given back: under a bound of one running job, another starts.
    let again = called_at_once(&registry, &mut source, "gi.run", "{}")?;
    assert_eq!(again.status, Status::Pending, "{again:?}");
    registry.close_track_for_good(main.commands, None);
    Ok(())
}

/// A job asked from elsewhere while the table of its track opens belongs to the generation that
/// opening opens, never to a later one: the calls left are answered under the generation closed,
/// then the next opens in one exchange (`open_inbound`), so its end is applied by the track born.
#[test]
fn a_job_from_elsewhere_during_an_opening_is_applied_by_the_track_born() -> Outcome {
    let (registry, runner) = ends_registry()?;
    let first = Track::open(&registry, TrackId::MAIN)?;
    let removed = first.commands.generation();
    assert!(registry.close_track_of(TrackId::MAIN, removed));
    let inbound = registry
        .tracks
        .get(usize::from(TrackId::MAIN.to_raw()))
        .ok_or("the place of the main track")?;
    // An emptying of the leavings under way holds the opening before it opens.
    inbound
        .answering
        .fetch_add(1, std::sync::atomic::Ordering::SeqCst);
    let (born, job) = std::thread::scope(|scope| {
        let asked = scope.spawn(|| {
            // Bounded: an opening that never comes fails the test (no job), never holds it.
            let opening = until_within(TEST_WAIT_LIMIT, core::time::Duration::ZERO, &mut || {
                inbound.opening.load(std::sync::atomic::Ordering::SeqCst)
            });
            let job = opening
                .then(|| {
                    called_at_once(&registry, &mut interface(), "gi.track.run", "{}")
                        .ok()
                        .and_then(|envelope| envelope.job)
                })
                .flatten();
            inbound
                .answering
                .fetch_sub(1, std::sync::atomic::Ordering::SeqCst);
            job
        });
        let born = Track::open(&registry, TrackId::MAIN);
        (born, asked.join())
    });
    let mut born = born?;
    let job = job.map_err(|_| "the thread that asks")?.ok_or("a job")?;
    assert_eq!(born.commands.generation(), removed + 1);
    runner.run_once(&registry);
    born.step(&registry);
    assert_eq!(
        registry.job_info(job).map(|info| info.state),
        Some(JobState::Finished),
        "applied by the track born"
    );
    registry.close_track_for_good(first.commands, None);
    Ok(())
}
