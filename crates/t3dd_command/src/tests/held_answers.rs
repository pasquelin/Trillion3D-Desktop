//! What the holder of the boundary of a track lends its handlers, and the answers they hold
//! (docs/specs/P1-coeur-du-moteur/007-commandes-et-pilotage/005-commandes-la-porte-unique-et-l-enveloppe.md, §3.7.1): a module of test,
//! `holder`, reaches a cell the test lends as the loop lends the cell of control of a track, and
//! holds the answer of a call that the test gives later at the boundary.

use t3dd_base::test_support::Outcome;

use super::*;
use crate::boundary::{HeldCall, HeldEnd, HeldOutcome};
use crate::codes;
use crate::envelope::Status;
use crate::gate::CallRequest;
use crate::ids::InvocationId;

/// Fixed (test): the places of the cell of the test for the receipts of the calls held, past
/// every place a test opens.
const RECEIPTS: usize = 3;

/// Fixed (test): the places of answers held the loop asks for each of its tracks. Its one
/// source will be the loop's, in `t3dd_frame`, once `frame-L6b` opens its tracks holding answers
/// (docs/specs/P1-coeur-du-moteur/007-commandes-et-pilotage/005-commandes-la-porte-unique-et-l-enveloppe.md §3.7.1); until then this number stands for it here and as
/// `LOOP_HELD_PLACES` in the tests of `t3dd_mcp` (`tests/gate_host.rs`).
const LOOP_PLACES: usize = 2;

/// Fixed (test): the summary of the plan of `holder.cell.set` when the cell is lent to it.
const PLANNED_WITH_THE_CELL: &str = "the cell lent would be marked";

/// Fixed (test): the summary of the plan of `holder.cell.set` without a cell.
const PLANNED_WITHOUT_A_CELL: &str = "no cell lent to mark";

/// Fixed (test): what the handler of `holder.answer.wait` writes in its result before it holds
/// it, kept with the call held.
const LEFT_BY_THE_HANDLER: i64 = 1;

/// Fixed (test): the value the end of a call held writes in its result.
const WRITTEN_AT_THE_END: i64 = 42;

/// What the test lends the handlers of its track: as the cell of control of the loop, a state
/// the handlers know the type of.
#[derive(Default)]
struct ControlCell {
    /// How many times `holder.cell.set` reached it.
    marks: u32,
    /// The receipts of the calls held, in their order.
    held: [Option<HeldCall>; RECEIPTS],
    /// Whether `holder.slice.wait` fails at its second run, after holding at its first.
    fail_when_run_again: bool,
}

impl ControlCell {
    /// The receipts, in their order.
    fn receipts(&self) -> Vec<HeldCall> {
        self.held.iter().flatten().copied().collect()
    }
}

/// What a command of `holder` answers without a cell lent.
fn no_cell() -> CommandError {
    CommandError::new(
        codes::UNAVAILABLE,
        t3dd_base::message!("no cell lent to this call"),
    )
}

/// The cell lent to the call of `ctx`.
fn cell_of<'c>(ctx: &'c mut ControlCtx<'_>) -> Result<&'c mut ControlCell, CommandError> {
    ctx.owner_state()
        .and_then(|state| state.downcast_mut::<ControlCell>())
        .ok_or_else(no_cell)
}

/// Marks the cell lent.
fn holder_mark(
    _raw: &dyn Reflect,
    _out: &mut dyn Reflect,
    ctx: &mut ControlCtx<'_>,
) -> HandlerResult {
    cell_of(ctx)?.marks += 1;
    Ok(Applied::Done)
}

/// The plan of `holder.cell.set`: whether the cell is lent to it.
fn holder_plan(_raw: &dyn Reflect, ctx: &mut ObserveCtx<'_>) -> Result<Plan, CommandError> {
    let lent = ctx
        .owner_state()
        .is_some_and(|state| state.is::<ControlCell>());
    Ok(Plan {
        summary: if lent {
            PLANNED_WITH_THE_CELL
        } else {
            PLANNED_WITHOUT_A_CELL
        }
        .to_owned(),
        ..Plan::default()
    })
}

/// Reaches its files first, then marks the cell lent: at a boundary, it goes on as a job.
fn holder_load(
    _raw: &dyn Reflect,
    _out: &mut dyn Reflect,
    ctx: &mut ControlCtx<'_>,
) -> HandlerResult {
    ctx.site.files()?;
    cell_of(ctx)?.marks += 1;
    Ok(Applied::Done)
}

/// Says whether a cell is lent to the reader.
fn holder_seen(
    _raw: &dyn Reflect,
    out: &mut dyn Reflect,
    ctx: &mut ObserveCtx<'_>,
) -> HandlerResult {
    let seen = value_as_mut::<ValueResult>(out).ok_or_else(crate::gate::internal)?;
    seen.value = i64::from(ctx.owner_state().is_some());
    Ok(Applied::Done)
}

/// Holds the answer of the call, its receipt kept in the cell lent; a value left in its result.
fn holder_hold(
    _raw: &dyn Reflect,
    out: &mut dyn Reflect,
    ctx: &mut ControlCtx<'_>,
) -> HandlerResult {
    let held = ctx.site().hold_answer()?;
    value_as_mut::<ValueResult>(out)
        .ok_or_else(crate::gate::internal)?
        .value = LEFT_BY_THE_HANDLER;
    let place = cell_of(ctx)?
        .held
        .iter_mut()
        .find(|place| place.is_none())
        .ok_or_else(crate::gate::internal)?;
    *place = Some(held);
    Ok(Applied::Pending)
}

/// Holds the answer of a call at the gate, where no call is held.
fn holder_hold_now(
    _raw: &dyn Reflect,
    _out: &mut dyn Reflect,
    ctx: &mut ControlCtx<'_>,
) -> HandlerResult {
    ctx.site().hold_answer()?;
    Ok(Applied::Pending)
}

static HOLDER_MARK: CommandDecl = CommandDecl::new(
    "holder.cell.set",
    "Mark the cell lent to the call.",
    desc!(crate::commands::NoArgs),
    desc!(crate::commands::NoResult),
    Entry::Control(holder_mark),
)
.examples(ONE)
.plan(holder_plan);

static HOLDER_SEEN_AT_TWO: CommandDecl = CommandDecl::new(
    "holder.lent.get",
    "Say whether a cell is lent to the call, read at node 2.",
    desc!(crate::commands::NoArgs),
    desc!(ValueResult),
    Entry::Observe(holder_seen),
)
.examples(ONE);

static HOLDER_LOAD: CommandDecl = CommandDecl::new(
    "holder.file.load",
    "Reach its files, then mark the cell lent to the call.",
    desc!(crate::commands::NoArgs),
    desc!(crate::commands::NoResult),
    Entry::Control(holder_load),
)
.examples(ONE)
.plan(plan);

static HOLDER_MARK_SHARED: CommandDecl = CommandDecl::new(
    "holder.shared.set",
    "Mark the cell lent to the call, from what every track shares.",
    desc!(crate::commands::NoArgs),
    desc!(crate::commands::NoResult),
    Entry::Control(holder_mark),
)
.examples(ONE)
.plan(plan)
.global();

static HOLDER_SEEN: CommandDecl = CommandDecl::new(
    "holder.cell.get",
    "Say whether a cell is lent to the call.",
    desc!(crate::commands::NoArgs),
    desc!(ValueResult),
    Entry::Observe(holder_seen),
)
.phase(Phase::Immediate)
.examples(ONE);

static HOLDER_HOLD: CommandDecl = CommandDecl::new(
    "holder.answer.wait",
    "Hold the answer of the call until the test gives it.",
    desc!(crate::commands::NoArgs),
    desc!(ValueResult),
    Entry::Control(holder_hold),
)
.examples(ONE)
.plan(plan);

/// A second command that holds its answer as `holder.answer.wait` does: calls of both, held in
/// turn, take spares of each other.
static HOLDER_HOLD_OTHER: CommandDecl = CommandDecl::new(
    "holder.reply.wait",
    "Hold the answer of the call until the test gives it, a second command.",
    desc!(crate::commands::NoArgs),
    desc!(ValueResult),
    Entry::Control(holder_hold),
)
.examples(ONE)
.plan(plan);

static HOLDER_HOLD_NOW: CommandDecl = CommandDecl::new(
    "holder.answer.wait_now",
    "Hold the answer of the call at the gate.",
    desc!(crate::commands::NoArgs),
    desc!(crate::commands::NoResult),
    Entry::Control(holder_hold_now),
)
.phase(Phase::Immediate)
.examples(ONE)
.plan(plan);

/// Holds the answer of the call over two runs: at its first, it holds and asks to run again; at
/// its second, it holds again. Both receipts kept in the cell lent.
fn holder_hold_twice(
    _raw: &dyn Reflect,
    _out: &mut dyn Reflect,
    ctx: &mut EditCtx<'_>,
) -> HandlerResult {
    let fails = ctx
        .site()
        .owner_state
        .as_deref()
        .and_then(|state| state.downcast_ref::<ControlCell>())
        .is_some_and(|cell| cell.marks > 0 && cell.fail_when_run_again);
    if fails {
        return Err(CommandError::new(
            codes::UNAVAILABLE,
            t3dd_base::message!("failed by the test at its second run"),
        ));
    }
    let held = ctx.site().hold_answer()?;
    let cell = ctx
        .site()
        .owner_state
        .as_deref_mut()
        .and_then(|state| state.downcast_mut::<ControlCell>())
        .ok_or_else(no_cell)?;
    let place = cell
        .held
        .iter_mut()
        .find(|place| place.is_none())
        .ok_or_else(crate::gate::internal)?;
    *place = Some(held);
    let first = cell.marks == 0;
    cell.marks += 1;
    if first {
        ctx.again();
    }
    Ok(Applied::Pending)
}

/// Holds the answer of the call, then fails.
fn holder_hold_then_fail(
    _raw: &dyn Reflect,
    _out: &mut dyn Reflect,
    ctx: &mut ControlCtx<'_>,
) -> HandlerResult {
    ctx.site().hold_answer()?;
    Err(CommandError::new(
        codes::UNAVAILABLE,
        t3dd_base::message!("failed by the test after holding"),
    ))
}

static HOLDER_HOLD_TWICE: CommandDecl = CommandDecl::new(
    "holder.slice.wait",
    "Hold the answer of the call over two runs.",
    desc!(crate::commands::NoArgs),
    desc!(crate::commands::NoResult),
    Entry::Edit(holder_hold_twice),
)
.examples(ONE)
.plan(plan)
.undo(crate::decl::UndoKind::Step)
.takes_several_boundaries(true);

static HOLDER_HOLD_THEN_FAIL: CommandDecl = CommandDecl::new(
    "holder.failure.wait",
    "Hold the answer of the call, then fail.",
    desc!(crate::commands::NoArgs),
    desc!(crate::commands::NoResult),
    Entry::Control(holder_hold_then_fail),
)
.examples(ONE)
.plan(plan);

static HOLDER_SET: CommandSet = CommandSet {
    module: Some(ModuleName("holder")),
    commands: &[
        &HOLDER_MARK,
        &HOLDER_LOAD,
        &HOLDER_MARK_SHARED,
        &HOLDER_SEEN_AT_TWO,
        &HOLDER_SEEN,
        &HOLDER_HOLD,
        &HOLDER_HOLD_OTHER,
        &HOLDER_HOLD_NOW,
        &HOLDER_HOLD_TWICE,
        &HOLDER_HOLD_THEN_FAIL,
    ],
    topics: &[],
};

static HOLDER_DIRECTORY: &[KnownModule] = &[KnownModule {
    name: ModuleName("holder"),
    extra_domains: &[],
    hosts: HostSet::ALL,
}];

/// A registry of the foundation and of `holder`.
fn holder_registry() -> Outcome<Registry> {
    holder_registry_of(&settings())
}

/// A registry of the foundation and of `holder`, of `values`.
fn holder_registry_of(values: &CommandSettingsValues) -> Outcome<Registry> {
    let mut builder = RegistryBuilder::new(HOLDER_DIRECTORY, values, host(true));
    builder.add_set(&crate::commands::CORE_SET)?;
    builder.add_set(&HOLDER_SET)?;
    Ok(builder.freeze()?)
}

/// Queues a call of `name` for the boundary of the main track: its invocation.
fn queued(registry: &Registry, source: &mut CallSource, name: &str) -> Outcome<InvocationId> {
    Ok(crate::test_support::queued(
        registry.call(source, CallRequest::json(name, "{}")),
    ))
}

/// The value of the result of `envelope`.
fn value_of(envelope: &Envelope) -> Outcome<i64> {
    Ok(envelope
        .result_as::<ValueResult>()
        .ok_or("a value in the result")?
        .value)
}

/// Writes [`WRITTEN_AT_THE_END`] into a result of `ValueResult`.
fn write_the_end(result: &mut dyn Reflect) {
    if let Some(result) = value_as_mut::<ValueResult>(result) {
        result.value = WRITTEN_AT_THE_END;
    }
}

/// What a test holds of its track: the track, the cell it lends, the source of its calls and
/// the answers it took.
struct Held {
    track: Track,
    cell: ControlCell,
    source: CallSource,
    answers: KeptAnswers,
}

impl Held {
    /// The main track of `registry`, opened with `places` places for answers held.
    fn open(registry: &Registry, places: usize) -> Outcome<Self> {
        Ok(Self {
            track: Track::open_holding(registry, TrackId::MAIN, places)?,
            cell: ControlCell::default(),
            source: interface(),
            answers: KeptAnswers::default(),
        })
    }

    /// One step lending the cell.
    fn step(&mut self, registry: &Registry) {
        self.track.step_lending(registry, &mut self.cell);
    }

    /// Gives the end `outcome` of `held` at the step the next boundary plays.
    fn give(
        &mut self,
        registry: &Registry,
        held: HeldCall,
        outcome: HeldOutcome,
    ) -> Result<(), CommandError> {
        let tick = TickIndex(self.track.tick);
        self.track.commands.answer_held(
            registry,
            tick,
            held,
            HeldEnd {
                outcome,
                write: &mut write_the_end,
            },
        )
    }

    /// A call of `holder.answer.wait` held at the next boundary: its `pending` and its receipt.
    fn held_call(&mut self, registry: &Registry) -> Outcome<(Box<Envelope>, HeldCall)> {
        let invocation = queued(registry, &mut self.source, "holder.answer.wait")?;
        let before = self.cell.receipts().len();
        self.step(registry);
        let pending = self.answers.take(registry, invocation).ok_or(NO_ANSWER)?;
        let held = *self
            .cell
            .receipts()
            .get(before)
            .ok_or("the receipt of the call")?;
        Ok((pending, held))
    }

    /// The final answer of `invocation`.
    fn final_answer(
        &mut self,
        registry: &Registry,
        invocation: InvocationId,
    ) -> Outcome<Box<Envelope>> {
        Ok(self
            .answers
            .take_final(registry, invocation)
            .ok_or(NO_ANSWER)?)
    }
}

#[test]
fn owner_state_reaches_the_handler() -> Outcome {
    let registry = holder_registry()?;
    let mut held = Held::open(&registry, 0)?;
    // A call of a surface, at the boundary that lends the cell.
    let call = queued(&registry, &mut held.source, "holder.cell.set")?;
    held.step(&registry);
    let answer = held.final_answer(&registry, call)?;
    assert_eq!(answer.status, Status::Done, "{answer:?}");
    assert_eq!(held.cell.marks, 1);
    // A command a system sent, drained before the boundary with the same cell.
    let tick = TickIndex(held.track.tick);
    let mut result = crate::commands::NoResult::default();
    let track = &mut held.track;
    crate::boundary::run_sent_erased(
        &HOLDER_MARK,
        &crate::commands::NoArgs::default(),
        &mut result,
        &mut track.world,
        &mut track.commands.sent_calls(
            &registry,
            tick,
            TrackId::MAIN,
            &mut track.history,
            Some(&mut held.cell),
        ),
    );
    assert_eq!(held.cell.marks, 2);
    Ok(())
}

#[test]
fn a_dry_run_reads_the_owner_state() -> Outcome {
    let registry = holder_registry()?;
    let mut held = Held::open(&registry, 0)?;
    // Judged at the boundary that lends the cell: its plan reads it, and nothing is marked.
    let call = crate::test_support::queued(registry.call(
        &mut held.source,
        CallRequest::json("holder.cell.set", "{}").dry_run(),
    ));
    held.step(&registry);
    let answer = held.final_answer(&registry, call)?;
    let plan = answer.result_as::<Plan>().ok_or("a plan")?;
    assert_eq!(plan.summary, PLANNED_WITH_THE_CELL, "{answer:?}");
    assert_eq!(held.cell.marks, 0);
    Ok(())
}

#[test]
fn owner_state_absent_off_the_boundary() -> Outcome {
    let registry = holder_registry()?;
    let jobs = held_jobs(&registry);
    let mut held = Held::open(&registry, LOOP_PLACES)?;
    // At the gate: nothing lent.
    let read = called_at_once(&registry, &mut held.source, "holder.cell.get", "{}")?;
    assert_eq!(value_of(&read)?, 0, "{read:?}");
    // At a boundary whose holder lends nothing: the command finds no cell.
    let call = queued(&registry, &mut held.source, "holder.cell.set")?;
    held.track.step(&registry);
    let answer = held.final_answer(&registry, call)?;
    assert_eq!(answer.error_code(), Some(codes::UNAVAILABLE), "{answer:?}");
    // No answer is held at the gate.
    let refused = called_at_once(&registry, &mut held.source, "holder.answer.wait_now", "{}")?;
    assert_eq!(
        refused.error_code(),
        Some(codes::UNAVAILABLE),
        "{refused:?}"
    );
    // A read at node 2, after the boundary that lends the cell: none.
    let call = queued(&registry, &mut held.source, "holder.lent.get")?;
    held.step(&registry);
    let read = held.final_answer(&registry, call)?;
    assert_eq!(value_of(&read)?, 0, "{read:?}");
    // In a job: a call that reaches its files at the boundary that lends the cell goes on as a
    // job, its handler run again there, without the cell.
    let call = queued(&registry, &mut held.source, "holder.file.load")?;
    held.step(&registry);
    jobs.finish(&registry);
    let answer = held.final_answer(&registry, call)?;
    assert_eq!(answer.error_code(), Some(codes::UNAVAILABLE), "{answer:?}");
    // At node S2: a global call, handed on by the boundary that lends the cell.
    let call = queued(&registry, &mut held.source, "holder.shared.set")?;
    held.step(&registry);
    let mut lent = TestWorld::lent(&held.track.limits);
    let mut waiting = VecDeque::new();
    crate::boundary::apply_global_writes(
        &registry,
        crate::boundary::GlobalInput {
            lent: &mut lent,
            steps: &mut held.track.history,
            tick: TickIndex(held.track.tick),
            waiting: &mut waiting,
            ids: &mut held.track.commands.ids,
            record: None,
            budget: None,
        },
    );
    let answer = held.final_answer(&registry, call)?;
    assert_eq!(answer.error_code(), Some(codes::UNAVAILABLE), "{answer:?}");
    // In a batch, at the boundary that lends the cell: its steps find none.
    let call = crate::test_support::queued(registry.call(
        &mut held.source,
        CallRequest::json(
            crate::batch::RUN_BATCH,
            r#"{"return":[0],"steps":[{"name":"holder.cell.set","args":{}}]}"#,
        ),
    ));
    held.step(&registry);
    let answer = held.final_answer(&registry, call)?;
    let batch = answer
        .result_as::<crate::batch::BatchResult>()
        .ok_or("the result of the batch")?;
    let step = batch.steps.first().ok_or("its step")?;
    assert_eq!(step.error, codes::UNAVAILABLE.as_str(), "{answer:?}");
    assert_eq!(held.cell.marks, 0, "no cell reached off the boundary");
    Ok(())
}

#[test]
fn held_answer_goes_pending_then_done() -> Outcome {
    let registry = holder_registry()?;
    let mut held = Held::open(&registry, LOOP_PLACES)?;
    let (pending, receipt) = held.held_call(&registry)?;
    // Its `pending`, marked that its answer follows, says no step applied.
    assert_eq!(pending.status, Status::Pending, "{pending:?}");
    assert!(pending.answer_follows);
    assert_eq!(pending.applied_at_tick, None);
    // Two boundaries later, its holder gives it: done, the result left by the handler written by
    // the end, applied at the step of the end.
    held.step(&registry);
    held.step(&registry);
    let tick = TickIndex(held.track.tick);
    held.give(&registry, receipt, HeldOutcome::Done)?;
    let done = held.final_answer(&registry, pending.invocation)?;
    assert_eq!(done.status, Status::Done, "{done:?}");
    assert_eq!(value_of(&done)?, WRITTEN_AT_THE_END);
    assert_eq!(done.applied_at_tick, Some(tick));
    assert!(!done.answer_follows);
    // A failure is the end's own error.
    let (pending, receipt) = held.held_call(&registry)?;
    let refused = CommandError::new(
        codes::UNAVAILABLE,
        t3dd_base::message!("refused by the test"),
    );
    held.give(&registry, receipt, HeldOutcome::Failed(refused))?;
    let failed = held.final_answer(&registry, pending.invocation)?;
    assert_eq!(failed.error_code(), Some(codes::UNAVAILABLE), "{failed:?}");
    Ok(())
}

#[test]
fn held_answer_keeps_what_the_handler_left() -> Outcome {
    let registry = holder_registry()?;
    let mut held = Held::open(&registry, LOOP_PLACES)?;
    let (pending, receipt) = held.held_call(&registry)?;
    // An end that writes nothing: the result is the one the handler left.
    let tick = TickIndex(held.track.tick);
    held.track.commands.answer_held(
        &registry,
        tick,
        receipt,
        HeldEnd {
            outcome: HeldOutcome::Done,
            write: &mut |_| {},
        },
    )?;
    let done = held.final_answer(&registry, pending.invocation)?;
    assert_eq!(value_of(&done)?, LEFT_BY_THE_HANDLER);
    Ok(())
}

#[test]
fn held_answer_is_recorded_at_its_rank() -> Outcome {
    let registry = holder_registry()?;
    let mut held = Held::open(&registry, LOOP_PLACES)?;
    let (pending, receipt) = held.held_call(&registry)?;
    // Its end given at the next step, before the boundary that applies another call: the end
    // ranks first, the call after it.
    let other = queued(&registry, &mut held.source, "holder.cell.set")?;
    let tick = held.track.tick;
    held.give(&registry, receipt, HeldOutcome::Unchanged)?;
    held.step(&registry);
    let records = registry.calls(TrackId::MAIN);
    let of = |invocation: InvocationId| -> Vec<(u64, u32, u8)> {
        records
            .iter()
            .filter(|entry| entry.seq == invocation.seq)
            .map(|entry| (entry.tick, entry.rank, entry.status))
            .collect()
    };
    assert_eq!(
        of(pending.invocation),
        [
            (tick - 1, 0, Status::Pending as u8),
            (tick, 0, Status::Unchanged as u8)
        ]
    );
    assert_eq!(of(other), [(tick, 1, Status::Done as u8)]);
    let ended = held.final_answer(&registry, pending.invocation)?;
    assert_eq!(ended.status, Status::Unchanged, "{ended:?}");
    Ok(())
}

#[test]
fn held_answer_given_once() -> Outcome {
    let registry = holder_registry()?;
    let mut held = Held::open(&registry, LOOP_PLACES)?;
    let (pending, receipt) = held.held_call(&registry)?;
    held.give(&registry, receipt, HeldOutcome::Done)?;
    // A second end of the same receipt, and a receipt never given, fail: nothing goes out.
    let again = held.give(&registry, receipt, HeldOutcome::Done);
    assert_eq!(again.map_err(|error| error.code()), Err(codes::INTERNAL));
    let never = HeldCall::new(InvocationId::NONE, 0);
    let unknown = held.give(&registry, never, HeldOutcome::Done);
    assert_eq!(unknown.map_err(|error| error.code()), Err(codes::INTERNAL));
    let ends = held
        .answers
        .take_all(&registry)
        .iter()
        .filter(|envelope| envelope.invocation == pending.invocation)
        .count();
    assert_eq!(ends, 1);
    Ok(())
}

#[test]
fn held_answer_unavailable_without_places() -> Outcome {
    let registry = holder_registry()?;
    // A track opened without a place never holds an answer: unavailable, not worth retrying.
    let mut bare = Held::open(&registry, 0)?;
    let refused = queued(&registry, &mut bare.source, "holder.answer.wait")?;
    bare.step(&registry);
    let refused = bare.final_answer(&registry, refused)?;
    assert_eq!(
        refused.error_code(),
        Some(codes::UNAVAILABLE),
        "{refused:?}"
    );
    assert!(!refused.to_json(&registry).contains("retry_after_ms"));
    Ok(())
}

#[test]
fn held_places_follow_the_opener() -> Outcome {
    let registry = holder_registry()?;
    // Opened with the places of the loop: as many held, the next refused, busy and worth
    // retrying, until one ends.
    let mut held = Held::open(&registry, LOOP_PLACES)?;
    for _ in 0..LOOP_PLACES {
        let (pending, _) = held.held_call(&registry)?;
        assert_eq!(pending.status, Status::Pending, "{pending:?}");
    }
    let past = queued(&registry, &mut held.source, "holder.answer.wait")?;
    held.step(&registry);
    let past = held.final_answer(&registry, past)?;
    assert_eq!(past.error_code(), Some(codes::BUSY), "{past:?}");
    assert!(past.to_json(&registry).contains("retry_after_ms"));
    let first = *held.cell.receipts().first().ok_or("a receipt")?;
    held.give(&registry, first, HeldOutcome::Done)?;
    let (pending, _) = held.held_call(&registry)?;
    assert_eq!(pending.status, Status::Pending, "{pending:?}");
    Ok(())
}

/// Fixed (test): the calls held and given, one after the other, that the count of the
/// boundary watches past the first.
const HELD_ROUNDS: usize = 8;

#[test]
fn held_answer_allocates_nothing() -> Outcome {
    let registry = holder_registry()?;
    let mut held = Held::open(&registry, LOOP_PLACES)?;
    // Warmed: a call held and given once, so that the rings and queues are made.
    let (_, receipt) = held.held_call(&registry)?;
    held.give(&registry, receipt, HeldOutcome::Done)?;
    held.answers.take_all(&registry);
    held.cell.held = [None; RECEIPTS];
    // A boundary without an answer held: nothing.
    let idle = allocation_counter::measure(|| held.step(&registry)).count_total;
    assert_eq!(idle, 0);
    for round in 0..HELD_ROUNDS {
        // The gate makes the spare of the call, off the count, as a caller does off the frame.
        let invocation = queued(&registry, &mut held.source, "holder.answer.wait")?;
        // The boundary that holds the call hands it over to that spare: nothing.
        let holding = allocation_counter::measure(|| held.step(&registry)).count_total;
        assert_eq!(holding, 0, "round {round}");
        // Its end: nothing.
        let receipt = *held.cell.receipts().first().ok_or("the receipt")?;
        let mut given = Ok(());
        let ending = allocation_counter::measure(|| {
            given = held.give(&registry, receipt, HeldOutcome::Done);
        })
        .count_total;
        given?;
        assert_eq!(ending, 0, "round {round}");
        let done = held.final_answer(&registry, invocation)?;
        assert_eq!(done.status, Status::Done, "{done:?}");
        assert_eq!(value_of(&done)?, WRITTEN_AT_THE_END);
        held.answers.take_all(&registry);
        held.cell.held = [None; RECEIPTS];
    }
    Ok(())
}

/// A call held with a key of request: the boundary that holds it copies its key into the room
/// of a key of its spare, and its end goes, neither allocating nor freeing, at every round.
/// Both answers carry the key.
#[test]
fn a_held_call_with_a_key_neither_allocates_nor_frees_at_the_boundary() -> Outcome {
    let registry = holder_registry()?;
    let mut held = Held::open(&registry, LOOP_PLACES)?;
    // Warmed: a call held and given once, so that the rings and queues are made.
    let (_, receipt) = held.held_call(&registry)?;
    held.give(&registry, receipt, HeldOutcome::Done)?;
    held.answers.take_all(&registry);
    held.cell.held = [None; RECEIPTS];
    // A key a round, made before: a key of request names one call.
    let keys: Vec<String> = (0..HELD_ROUNDS)
        .map(|round| format!("held-call-{round}"))
        .collect();
    for (round, key) in keys.iter().enumerate() {
        // The gate makes the spare of the call, off the count, as a caller does off the frame.
        let request = CallRequest::json("holder.answer.wait", "{}").key(key);
        let invocation = crate::test_support::queued(registry.call(&mut held.source, request));
        let holding = allocation_counter::measure(|| held.step(&registry));
        let pending = held.answers.take(&registry, invocation).ok_or(NO_ANSWER)?;
        let receipt = *held.cell.receipts().first().ok_or("the receipt")?;
        let mut given = Ok(());
        let ending = allocation_counter::measure(|| {
            given = held.give(&registry, receipt, HeldOutcome::Done);
        });
        given?;
        // A free shows as a count of allocations still held below zero.
        for (at, counted) in [("holding", holding), ("ending", ending)] {
            assert_eq!(
                (counted.count_total, counted.count_current),
                (0, 0),
                "{at}, round {round}"
            );
        }
        let done = held.final_answer(&registry, invocation)?;
        assert_eq!(pending.status, Status::Pending, "{pending:?}");
        assert_eq!(done.status, Status::Done, "{done:?}");
        assert_eq!(pending.request_key.as_deref(), Some(key.as_str()));
        assert_eq!(done.request_key.as_deref(), Some(key.as_str()));
        held.answers.take_all(&registry);
        held.cell.held = [None; RECEIPTS];
    }
    Ok(())
}

/// Two gates that top up the spares of a track at once: the second tops up whole while the
/// first makes its spare. No spare made is let go, and the queue holds those wanted.
#[test]
fn two_gates_that_top_up_at_once_let_no_spare_go() -> Outcome {
    let places = core::num::NonZeroUsize::new(LOOP_PLACES).ok_or("places")?;
    let spares = crate::boundary::SpareEnvelopes::new(places);
    let made = core::cell::Cell::new(0_usize);
    let make = || {
        made.set(made.get() + 1);
        Box::new(Envelope::spare())
    };
    let mut first = true;
    spares.fill(LOOP_PLACES, || {
        if core::mem::take(&mut first) {
            spares.fill(LOOP_PLACES, make);
        }
        make()
    });
    assert_eq!(spares.len(), LOOP_PLACES);
    assert_eq!(made.get(), LOOP_PLACES);
    Ok(())
}

/// A gate that tops up while the boundary takes the one spare of a track: it finds the place
/// free, so the next call held finds a spare too; nothing made is let go, nothing is counted
/// twice.
#[test]
fn a_gate_that_tops_up_within_a_take_leaves_a_spare() -> Outcome {
    let spares = crate::boundary::SpareEnvelopes::new(core::num::NonZeroUsize::MIN);
    let wanted = core::num::NonZeroUsize::MIN.get();
    spares.fill(wanted, || Box::new(Envelope::spare()));
    spares
        .in_take
        .set(|spares| {
            spares.fill(core::num::NonZeroUsize::MIN.get(), || {
                Box::new(Envelope::spare())
            });
        })
        .map_err(|_| "the hook")?;
    assert!(spares.take().is_some(), "the spare filled first");
    assert_eq!(
        spares.len(),
        wanted,
        "the spare of the gate within the take"
    );
    assert!(
        spares.take().is_some(),
        "the next take finds the spare of the gate"
    );
    // The gate tops up again within this take: its spare waits for the take after.
    assert_eq!(spares.len(), wanted);
    // Nothing counted more than the queue holds: the gates fill nothing past it.
    spares.fill(wanted, || Box::new(Envelope::spare()));
    assert_eq!(spares.len(), wanted);
    Ok(())
}

/// A take while a gate counted a spare it has not pushed yet: the take finds nothing and leaves
/// the place counted, so the gate's spare enters the queue and no gate makes one more.
#[test]
fn a_take_before_the_push_keeps_the_place_counted() -> Outcome {
    let spares = crate::boundary::SpareEnvelopes::new(core::num::NonZeroUsize::MIN);
    let wanted = core::num::NonZeroUsize::MIN.get();
    let made = core::cell::Cell::new(0_usize);
    let make = || {
        made.set(made.get() + 1);
        Box::new(Envelope::spare())
    };
    spares.fill(wanted, || {
        assert!(spares.take().is_none(), "no spare in the queue yet");
        make()
    });
    assert_eq!(spares.len(), wanted);
    spares.fill(wanted, make);
    assert_eq!(made.get(), wanted, "the place stayed counted");
    assert!(spares.take().is_some());
    assert!(spares.take().is_none());
    Ok(())
}

#[test]
fn held_places_have_their_spares_from_the_opening() -> Outcome {
    let registry = holder_registry()?;
    let _held = Held::open(&registry, LOOP_PLACES)?;
    let inbound = registry.track(TrackId::MAIN).ok_or("the main track")?;
    let spares = inbound.spare_envelopes.load_full().ok_or("the spares")?;
    assert_eq!(spares.len(), LOOP_PLACES);
    Ok(())
}

/// Each opening has spares of its own, as many as its places: the boundary of the table before
/// and that of the table after take at once without either finding the queue of the other, and a
/// table opened with more places has more spares, one with none none.
#[test]
fn each_opening_has_its_own_spares() -> Outcome {
    let registry = holder_registry()?;
    let limits = PlayLimits::with_rules(STEPS_NONZERO);
    let before = registry.open_track_holding(TrackId::MAIN, &limits, 1)?;
    let after = registry.open_track_holding(TrackId::MAIN, &limits, LOOP_PLACES + 1)?;
    let (old, new) = (
        before.spares.as_ref().ok_or("the spares before")?,
        after.spares.as_ref().ok_or("the spares after")?,
    );
    assert_eq!((old.len(), new.len()), (1, LOOP_PLACES + 1));
    assert!(old.take().is_some());
    assert_eq!(new.len(), LOOP_PLACES + 1, "a take of the table before");
    let inbound = registry.track(TrackId::MAIN).ok_or("the main track")?;
    inbound.top_up_spares(None, None);
    assert_eq!((old.len(), new.len()), (0, LOOP_PLACES + 1));
    // As many places as the table, not as the queue of the track.
    assert!(new.places() < inbound.places.get());
    let none = registry.open_track(TrackId::MAIN, &limits)?;
    assert!(none.spares.is_none() && inbound.spare_envelopes.load().is_none());
    Ok(())
}

/// The rounds of `holds_without_allocating` before its count: the reserve of the source
/// fills, one envelope a round; each envelope made meanwhile passes once more and takes its
/// boxes; the spares of the opening go.
const WARMING_ROUNDS: usize =
    2 * crate::settings::defaults::LOCAL_ENVELOPE_RESERVE as usize + LOOP_PLACES + 2;

/// The whole path of a call held, for a local source that gives its envelopes back as a
/// window does: the gate, which tops up the spare from the reserve of the source; the
/// boundary that holds the call; its end; the give back of its `pending` and of its end.
/// Nothing, once warmed.
#[test]
fn a_source_that_gives_back_holds_without_allocating() -> Outcome {
    holds_without_allocating(false, false)
}

/// The same, each call with a key of request of its own: the gate copies the key into the room
/// of a key of the envelope the source gave back, and the give back brings that room back.
#[test]
fn a_source_that_gives_back_copies_its_keys_without_allocating() -> Outcome {
    holds_without_allocating(false, true)
}

/// The same, a call that holds nothing after each call held, as a window sends a setting
/// between two steps: the spare never costs that call its envelope.
#[test]
fn a_call_between_two_held_allocates_nothing() -> Outcome {
    holds_without_allocating(true, false)
}

/// Calls held from a local source that gives back, each followed by a `holder.cell.set` when
/// `mixed`, each with a key of request of its own when `keyed`: nothing allocated nor freed once warmed.
fn holds_without_allocating(mixed: bool, keyed: bool) -> Outcome {
    let registry = holder_registry()?;
    let mut held = Held::open(&registry, LOOP_PLACES)?;
    let (mut local, _) = super::local_source::open_local(&registry)?;
    local.reserve_envelopes(&registry)?;
    // Its first read says which thread reads it.
    assert!(local.next_answer(&registry).is_none());
    let args = crate::commands::NoArgs {};
    // A key a round, made before: a key of request names one call. The source keeps none.
    let keys: Vec<String> = (0..WARMING_ROUNDS + HELD_ROUNDS)
        .map(|round| format!("held-call-{round}"))
        .collect();
    for (round, key) in keys.iter().enumerate() {
        let mut outcome: Outcome = Ok(());
        let counted = allocation_counter::measure(|| {
            outcome = (|| {
                let mut request = CallRequest::lent("holder.answer.wait", &args);
                if keyed {
                    request = request.key(key);
                }
                let ticket = local.call(&registry, request);
                let crate::gate::CallTicket::Queued(invocation) = ticket else {
                    return Err("the call queued".into());
                };
                held.step(&registry);
                let pending = local.next_answer(&registry).ok_or(NO_ANSWER)?;
                // The receipt read in place: `receipts` collects.
                let receipt = held.cell.held.iter().flatten().next().copied();
                let receipt = receipt.ok_or("the receipt")?;
                held.give(&registry, receipt, HeldOutcome::Done)?;
                let done = local.next_answer(&registry).ok_or(NO_ANSWER)?;
                if pending.status != Status::Pending
                    || done.status != Status::Done
                    || done.invocation != invocation
                {
                    return Err("the pending, then the end of the call".into());
                }
                let key = keyed.then_some(key.as_str());
                if pending.request_key.as_deref() != key || done.request_key.as_deref() != key {
                    return Err("both answers carry the key of the call".into());
                }
                local.give_back(pending);
                local.give_back(done);
                held.cell.held = [None; RECEIPTS];
                if mixed {
                    let ticket = local.call(&registry, CallRequest::lent("holder.cell.set", &args));
                    if !matches!(ticket, crate::gate::CallTicket::Queued(_)) {
                        return Err("the call between queued".into());
                    }
                    held.step(&registry);
                    let between = local.next_answer(&registry).ok_or(NO_ANSWER)?;
                    local.give_back(between);
                }
                Ok(())
            })();
        });
        outcome?;
        if round >= WARMING_ROUNDS {
            assert_eq!(
                (counted.count_total, counted.count_current),
                (0, 0),
                "round {round}"
            );
        }
    }
    local.close(&registry)?;
    Ok(())
}

/// Calls of two commands held in turn, from a local source that gives back: the spare of each
/// is one of the other command, the one the track held last (`EnvelopeReserve::spare`). The
/// boundary that holds each, and the end it gives, neither allocate nor free, once warmed.
#[test]
fn two_commands_held_in_turn_neither_allocate_nor_free_at_the_boundary() -> Outcome {
    let registry = holder_registry()?;
    // One place: the spare the boundary takes is the one the gate of the call made.
    let mut held = Held::open(&registry, 1)?;
    let (mut local, _) = super::local_source::open_local(&registry)?;
    local.reserve_envelopes(&registry)?;
    // Its first read says which thread reads it.
    assert!(local.next_answer(&registry).is_none());
    let args = crate::commands::NoArgs {};
    for round in 0..WARMING_ROUNDS + HELD_ROUNDS {
        let name = if round % 2 == 0 {
            "holder.answer.wait"
        } else {
            "holder.reply.wait"
        };
        let ticket = local.call(&registry, CallRequest::lent(name, &args));
        let crate::gate::CallTicket::Queued(invocation) = ticket else {
            return Err("the call queued".into());
        };
        let holding = allocation_counter::measure(|| held.step(&registry));
        let pending = local.next_answer(&registry).ok_or(NO_ANSWER)?;
        let receipt = held.cell.held.iter().flatten().next().copied();
        let receipt = receipt.ok_or("the receipt")?;
        let mut given = Ok(());
        let ending = allocation_counter::measure(|| {
            given = held.give(&registry, receipt, HeldOutcome::Done);
        });
        given?;
        let done = local.next_answer(&registry).ok_or(NO_ANSWER)?;
        if pending.status != Status::Pending
            || done.status != Status::Done
            || done.invocation != invocation
        {
            return Err("the pending, then the end of the call".into());
        }
        local.give_back(pending);
        local.give_back(done);
        held.cell.held = [None; RECEIPTS];
        if round >= WARMING_ROUNDS {
            // A free shows as a count of allocations still held below zero.
            for (at, counted) in [("holding", holding), ("ending", ending)] {
                assert_eq!(
                    (counted.count_total, counted.count_current),
                    (0, 0),
                    "{at}, round {round}"
                );
            }
        }
    }
    local.close(&registry)?;
    Ok(())
}

#[test]
fn a_track_without_places_makes_no_spare() -> Outcome {
    let registry = holder_registry()?;
    let _held = Held::open(&registry, 0)?;
    let inbound = registry.track(TrackId::MAIN).ok_or("the main track")?;
    assert!(inbound.spare_envelopes.load().is_none());
    inbound.top_up_spares(None, None);
    assert!(inbound.spare_envelopes.load().is_none());
    Ok(())
}

#[test]
fn a_held_answer_without_a_spare_still_holds() -> Outcome {
    let registry = holder_registry()?;
    let mut held = Held::open(&registry, LOOP_PLACES)?;
    let invocation = queued(&registry, &mut held.source, "holder.answer.wait")?;
    // Every spare taken, as calls held past those the gate topped up for would leave them.
    let spares = held.track.commands.spares.clone().ok_or("the spares")?;
    while spares.take().is_some() {}
    held.step(&registry);
    let pending = held.answers.take(&registry, invocation).ok_or(NO_ANSWER)?;
    assert_eq!(pending.status, Status::Pending, "{pending:?}");
    let receipt = *held.cell.receipts().first().ok_or("the receipt")?;
    held.give(&registry, receipt, HeldOutcome::Done)?;
    let done = held.final_answer(&registry, invocation)?;
    assert_eq!(value_of(&done)?, WRITTEN_AT_THE_END);
    Ok(())
}

#[test]
fn a_closed_track_answers_the_answers_it_held() -> Outcome {
    let registry = holder_registry()?;
    let mut held = Held::open(&registry, LOOP_PLACES)?;
    let (pending, _) = held.held_call(&registry)?;
    registry.close_track_for_good(held.track.commands, None);
    let ended = held
        .answers
        .take_final(&registry, pending.invocation)
        .ok_or("the call held answered")?;
    assert_eq!(ended.error_code(), Some(codes::CANCELLED), "{ended:?}");
    Ok(())
}

#[test]
fn held_places_are_bounded_by_the_queue() -> Outcome {
    let values = settings();
    let registry = holder_registry_of(&values)?;
    let queue = usize::try_from(values.inbound_capacity)?;
    let limits = PlayLimits::with_rules(STEPS_NONZERO);
    // More places than the queue holds calls, or a count past every sum: refused, nothing open.
    for asked in [queue + 1, usize::MAX] {
        let refused = registry.open_track_holding(TrackId::MAIN, &limits, asked);
        assert_eq!(
            refused.err().map(|error| error.code()),
            Some(codes::INVALID_ARGUMENTS)
        );
        assert!(!registry.close_track(TrackId::MAIN), "a track left open");
    }
    // As many as the queue: open.
    let track = registry.open_track_holding(TrackId::MAIN, &limits, queue)?;
    registry.close_track_for_good(track, None);
    Ok(())
}

/// A track of `holder` whose outbound queue holds the least it may: what the tests of the order
/// of the answers fill.
fn with_small_outbound() -> Outcome<(Registry, usize)> {
    let mut values = settings();
    values.outbound_capacity = crate::settings::bounds::OUTBOUND_CAPACITY_LEAST;
    Ok((
        holder_registry_of(&values)?,
        usize::try_from(values.outbound_capacity)?,
    ))
}

/// Puts `answers` answers in the outbound queue at the next boundary, then holds a call there,
/// `waiting` answers of the boundary left waiting for room: the call and its receipt.
fn held_behind_answers(
    registry: &Registry,
    held: &mut Held,
    answers: usize,
    waiting: usize,
) -> Outcome<(InvocationId, HeldCall)> {
    for _ in 0..answers {
        queued(registry, &mut held.source, "holder.cell.set")?;
    }
    let invocation = queued(registry, &mut held.source, "holder.answer.wait")?;
    held.step(registry);
    assert_eq!(
        held.track.commands.waiting(),
        waiting,
        "the answers left waiting for room"
    );
    let receipt = *held.cell.receipts().first().ok_or("the receipt")?;
    Ok((invocation, receipt))
}

/// Fills the outbound queue of `room` places at the next boundary, then holds a call, whose
/// `pending` waits for room: the call and its receipt.
fn held_behind_a_full_queue(
    registry: &Registry,
    held: &mut Held,
    room: usize,
) -> Outcome<(InvocationId, HeldCall)> {
    held_behind_answers(registry, held, room, 1)
}

/// Holds a call at the next boundary, whose answers, its `pending` last, fill the outbound queue
/// of `room` places to the brim, nothing waiting: the call and its receipt.
fn held_to_the_brim(
    registry: &Registry,
    held: &mut Held,
    room: usize,
) -> Outcome<(InvocationId, HeldCall)> {
    held_behind_answers(registry, held, room.saturating_sub(1), 0)
}

/// The statuses of the answers of `invocation` among `out`, in their order.
fn statuses_of(out: &[Box<Envelope>], invocation: InvocationId) -> Vec<Status> {
    out.iter()
        .filter(|envelope| envelope.invocation == invocation)
        .map(|envelope| envelope.status)
        .collect()
}

#[test]
fn held_end_never_passes_its_pending() -> Outcome {
    let (registry, room) = with_small_outbound()?;
    let mut held = Held::open(&registry, LOOP_PLACES)?;
    let (invocation, receipt) = held_behind_a_full_queue(&registry, &mut held, room)?;
    // The queue emptied by its endpoint, its end given before the next boundary: the pending
    // goes first.
    let first = held.answers.take_all(&registry);
    assert!(statuses_of(&first, invocation).is_empty(), "{first:?}");
    held.give(&registry, receipt, HeldOutcome::Done)?;
    assert_eq!(held.track.commands.waiting(), 0);
    let out = held.answers.take_all(&registry);
    assert_eq!(
        statuses_of(&out, invocation),
        [Status::Pending, Status::Done]
    );
    Ok(())
}

#[test]
fn held_end_left_waiting_asks_a_lot() -> Outcome {
    // A boundary whose answers, its pending last, fill the outbound queue to the brim: nothing
    // waits, the track asks for nothing.
    let (registry, wakes, mut held, invocation, receipt) = full_after_hold()?;
    // Its end given while the track rests and the queue is full: it waits for room, and asks a
    // lot when room comes.
    held.give(&registry, receipt, HeldOutcome::Done)?;
    assert_eq!(held.track.commands.waiting(), 1);
    let before = wakes.load(core::sync::atomic::Ordering::SeqCst);
    let mut taken = held.answers.take_all(&registry);
    assert!(
        wakes.load(core::sync::atomic::Ordering::SeqCst) > before,
        "the end left waiting asked no lot"
    );
    // The lot it asked gives it.
    held.step(&registry);
    taken.extend(held.answers.take_all(&registry));
    assert_eq!(
        statuses_of(&taken, invocation),
        [Status::Pending, Status::Done]
    );
    Ok(())
}

#[test]
fn a_closed_track_sends_what_waited_before_it_cancels() -> Outcome {
    let (registry, room) = with_small_outbound()?;
    let mut held = Held::open(&registry, LOOP_PLACES)?;
    let (invocation, _) = held_behind_a_full_queue(&registry, &mut held, room)?;
    registry.close_track_for_good(held.track.commands, None);
    let out = held.answers.take_all(&registry);
    assert_eq!(
        statuses_of(&out, invocation),
        [Status::Pending, Status::Failed]
    );
    let ended = out
        .iter()
        .rfind(|envelope| envelope.invocation == invocation)
        .ok_or(NO_ANSWER)?;
    assert_eq!(ended.error_code(), Some(codes::CANCELLED), "{ended:?}");
    Ok(())
}

#[test]
fn held_answer_keeps_its_place_when_run_again() -> Outcome {
    let registry = holder_registry()?;
    let mut held = Held::open(&registry, 1)?;
    held.source
        .set_grants(crate::endpoint::Grants::interface().grant_all());
    let invocation = queued(&registry, &mut held.source, "holder.slice.wait")?;
    // Its first run holds and runs again at the next boundary, which finds the same place. Its
    // place, taken, holds no call yet: the boundary counts it once, with the calls run again.
    held.step(&registry);
    assert_eq!(held.cell.marks, 1);
    assert_eq!(held.track.commands.answers_held(), 0);
    held.step(&registry);
    assert_eq!(held.cell.marks, 2);
    let receipts = held.cell.receipts();
    assert_eq!(receipts.len(), 2);
    assert_eq!(receipts.first(), receipts.get(1));
    let pending = held.answers.take(&registry, invocation).ok_or(NO_ANSWER)?;
    assert_eq!(pending.status, Status::Pending, "{pending:?}");
    assert_eq!(held.track.commands.answers_held(), 1);
    let receipt = *receipts.first().ok_or("the receipt")?;
    held.give(&registry, receipt, HeldOutcome::Done)?;
    let done = held.final_answer(&registry, invocation)?;
    assert_eq!(done.status, Status::Done, "{done:?}");
    // The one place free again: another call holds.
    held.cell = ControlCell::default();
    let (pending, _) = held.held_call(&registry)?;
    assert_eq!(pending.status, Status::Pending, "{pending:?}");
    Ok(())
}

#[test]
fn a_failed_handler_gives_its_place_back() -> Outcome {
    let registry = holder_registry()?;
    let mut held = Held::open(&registry, 1)?;
    for _ in 0..2 {
        let failed = queued(&registry, &mut held.source, "holder.failure.wait")?;
        held.step(&registry);
        let failed = held.final_answer(&registry, failed)?;
        assert_eq!(failed.error_code(), Some(codes::UNAVAILABLE), "{failed:?}");
    }
    // The one place is free: a call holds.
    let (pending, _) = held.held_call(&registry)?;
    assert_eq!(pending.status, Status::Pending, "{pending:?}");
    Ok(())
}

#[test]
fn a_call_run_again_that_fails_gives_its_place_back() -> Outcome {
    let registry = holder_registry()?;
    let mut held = Held::open(&registry, 1)?;
    held.source
        .set_grants(crate::endpoint::Grants::interface().grant_all());
    held.cell.fail_when_run_again = true;
    let invocation = queued(&registry, &mut held.source, "holder.slice.wait")?;
    // Its first run takes the one place; its second fails, and the envelope going out gives it
    // back.
    held.step(&registry);
    held.step(&registry);
    let failed = held.final_answer(&registry, invocation)?;
    assert_eq!(failed.error_code(), Some(codes::UNAVAILABLE), "{failed:?}");
    held.cell = ControlCell::default();
    let (pending, _) = held.held_call(&registry)?;
    assert_eq!(pending.status, Status::Pending, "{pending:?}");
    Ok(())
}

#[test]
fn held_end_on_a_track_of_its_own_wake_asks_a_lot() -> Outcome {
    let (registry, room) = with_small_outbound()?;
    let mut held = Held::open(&registry, LOOP_PLACES)?;
    // This thread holds the track: its own wake is called from any other.
    let own = std::sync::Arc::new(core::sync::atomic::AtomicUsize::new(0));
    assert!(registry.set_track_waker(
        TrackId::MAIN,
        Box::new(CountingWaker(std::sync::Arc::clone(&own)))
    ));
    let (invocation, receipt) = held_to_the_brim(&registry, &mut held, room)?;
    // Its end given on the thread of the track, the queue full: it waits, and the take of an
    // envelope by the endpoint, on its own thread, wakes the track.
    held.give(&registry, receipt, HeldOutcome::Done)?;
    assert_eq!(held.track.commands.waiting(), 1);
    let before = own.load(core::sync::atomic::Ordering::SeqCst);
    let mut taken = std::thread::scope(|scope| {
        scope
            .spawn(|| KeptAnswers::default().take_all(&registry))
            .join()
    })
    .map_err(|_| "the thread of the endpoint")?;
    assert!(
        own.load(core::sync::atomic::Ordering::SeqCst) > before,
        "the end left waiting woke no lot of its track"
    );
    held.step(&registry);
    taken.extend(held.answers.take_all(&registry));
    assert_eq!(
        statuses_of(&taken, invocation),
        [Status::Pending, Status::Done]
    );
    Ok(())
}

/// A track of `holder` whose outbound queue is full after a boundary that held a call, its
/// `pending` the last to fit, nothing waiting: the registry shared, the counted wakes of the
/// service, the test's hold on the track, the call and its receipt.
type FullAfterHold = (
    std::sync::Arc<Registry>,
    std::sync::Arc<core::sync::atomic::AtomicUsize>,
    Held,
    InvocationId,
    HeldCall,
);

/// [`FullAfterHold`], made.
fn full_after_hold() -> Outcome<FullAfterHold> {
    let (registry, room) = with_small_outbound()?;
    let registry = std::sync::Arc::new(registry);
    let wakes = count_service_wakes(&registry);
    let mut held = Held::open(&registry, LOOP_PLACES)?;
    let (invocation, receipt) = held_to_the_brim(&registry, &mut held, room)?;
    Ok((registry, wakes, held, invocation, receipt))
}

/// Gives the end of `receipt`, the endpoint taking one envelope between the first put out of
/// what waits and the ask for room: what it took.
#[expect(
    clippy::vec_box,
    reason = "the boxes come from the outbound queue and go to the test as they are"
)]
fn give_with_room_made_meanwhile(
    registry: &std::sync::Arc<Registry>,
    held: &mut Held,
    receipt: HeldCall,
) -> Outcome<Vec<Box<Envelope>>> {
    let taken = std::rc::Rc::new(core::cell::RefCell::new(Vec::new()));
    let (endpoint, into) = (std::sync::Arc::clone(registry), std::rc::Rc::clone(&taken));
    crate::boundary::BEFORE_ASKING_ROOM.with(|pause| {
        *pause.borrow_mut() = Some(Box::new(move || {
            into.borrow_mut().extend(endpoint.take_outbound());
        }));
    });
    let given = held.give(registry, receipt, HeldOutcome::Done);
    crate::boundary::BEFORE_ASKING_ROOM.with(|pause| *pause.borrow_mut() = None);
    given?;
    assert_eq!(taken.borrow().len(), 1, "the endpoint took an envelope");
    Ok(taken.take())
}

#[test]
fn held_end_goes_out_when_room_comes_before_its_ask() -> Outcome {
    let (registry, wakes, mut held, invocation, receipt) = full_after_hold()?;
    let before = wakes.load(core::sync::atomic::Ordering::SeqCst);
    let mut taken = give_with_room_made_meanwhile(&registry, &mut held, receipt)?;
    // Room came between its first put out and its ask: the end went out there, and no lot was
    // asked, nothing else of the track waiting.
    assert_eq!(held.track.commands.waiting(), 0);
    assert_eq!(wakes.load(core::sync::atomic::Ordering::SeqCst), before);
    taken.extend(held.answers.take_all(&registry));
    assert_eq!(
        statuses_of(&taken, invocation),
        [Status::Pending, Status::Done]
    );
    Ok(())
}

#[test]
fn room_come_for_an_end_keeps_the_wake_of_its_track() -> Outcome {
    let (registry, wakes, mut held, _, receipt) = full_after_hold()?;
    // A call left in the queue of the track, its mark lowered as by a boundary that read it
    // and left it: the bit of room, lowered by the end, was also its way to a lot.
    queued(&registry, &mut held.source, "holder.cell.set")?;
    let inbound = registry.track(TrackId::MAIN).ok_or("the main track")?;
    registry.calls_about_to_be_read(inbound);
    let before = wakes.load(core::sync::atomic::Ordering::SeqCst);
    give_with_room_made_meanwhile(&registry, &mut held, receipt)?;
    assert_eq!(held.track.commands.waiting(), 0);
    assert!(
        wakes.load(core::sync::atomic::Ordering::SeqCst) > before,
        "the wake of the call left in the queue was lost"
    );
    Ok(())
}

#[test]
fn room_come_for_an_end_raises_the_mark_on_the_thread_of_its_track() -> Outcome {
    let (registry, _, mut held, _, receipt) = full_after_hold()?;
    // This thread holds the track, of its own wake: no wake is called here, its mark alone
    // tells its boundary.
    let own = std::sync::Arc::new(core::sync::atomic::AtomicUsize::new(0));
    assert!(registry.set_track_waker(
        TrackId::MAIN,
        Box::new(CountingWaker(std::sync::Arc::clone(&own)))
    ));
    queued(&registry, &mut held.source, "holder.cell.set")?;
    let inbound = registry.track(TrackId::MAIN).ok_or("the main track")?;
    registry.calls_about_to_be_read(inbound);
    give_with_room_made_meanwhile(&registry, &mut held, receipt)?;
    assert_eq!(held.track.commands.waiting(), 0);
    assert!(
        inbound
            .wake_asked
            .load(core::sync::atomic::Ordering::SeqCst),
        "the call left in the queue lost its lot"
    );
    assert_eq!(own.load(core::sync::atomic::Ordering::SeqCst), 0);
    Ok(())
}

#[test]
fn a_replay_takes_the_final_answer_of_a_call_held() -> Outcome {
    let registry = holder_registry()?;
    let mut held = Held::open(&registry, LOOP_PLACES)?;
    let grants = crate::Grants::interface().grant_all();
    let line = r#"{"call":"holder.answer.wait","args":{},"track":0,"tick":0}"#;
    let mut run = replay_of(REPLAY_RUN, &[line], grants)?;
    let _ = run.submit_due(&registry, TickIndex(held.track.tick));
    // The boundary holds the call: its `pending`, whose answer follows, is not the result of the
    // line, which still waits.
    held.step(&registry);
    for envelope in drain(&registry) {
        assert!(run.collect(&registry, &envelope), "{envelope:?}");
    }
    assert!(run.results().is_empty(), "{:?}", run.results());
    assert!(run.answers_awaited());
    assert!(!run.is_done());
    // Its holder gives its end: the final answer is the result of the line.
    let receipt = *held
        .cell
        .receipts()
        .first()
        .ok_or("the receipt of the call")?;
    held.give(&registry, receipt, HeldOutcome::Done)?;
    for envelope in drain(&registry) {
        assert!(run.collect(&registry, &envelope), "{envelope:?}");
    }
    assert!(run.is_done());
    let results = run.results();
    assert_eq!(results.len(), 1, "{results:?}");
    let line = &results[0];
    assert_eq!(line.status, Status::Done, "{line:?}");
    let envelope: serde_json::Value = serde_json::from_str(&line.envelope)?;
    assert_eq!(
        envelope["result"]["value"], WRITTEN_AT_THE_END,
        "{envelope}"
    );
    run.end(&registry);
    Ok(())
}

/// Replays `line`, a wait the gate leaves on the source of the replay, which never serves it:
/// the replay lets the wait go, its `pending` is the result of the line, and the replay ends.
fn assert_replay_lets_go_of_its_wait(registry: &Registry, line: &str) -> Outcome {
    let grants = crate::Grants::interface().grant_all();
    let mut run = replay_of(REPLAY_RUN, &[line], grants)?;
    let _ = run.submit_due(registry, TickIndex(0));
    assert!(run.is_done());
    assert!(!run.answers_awaited());
    let results = run.results();
    assert_eq!(results.len(), 1, "{results:?}");
    assert_eq!(results[0].status, Status::Pending, "{:?}", results[0]);
    // It announces no other answer.
    let envelope: serde_json::Value = serde_json::from_str(&results[0].envelope)?;
    assert!(envelope.get("answer_follows").is_none(), "{envelope}");
    run.end(registry);
    Ok(())
}

#[test]
fn a_replay_never_waits_for_a_wait_of_its_own_source() -> Outcome {
    let registry = registry()?;
    // A read of events that waits for one.
    assert_replay_lets_go_of_its_wait(&registry, &event_wait_line())
}

#[test]
fn a_replay_never_waits_for_a_job_wait_of_its_own_source() -> Outcome {
    let registry = registry()?;
    // A job that never ends here: its runner is held.
    let _runner = held_jobs(&registry);
    let started = super::called_at_once(&registry, &mut interface(), "demo.run", "{}")?;
    let job = started.job.ok_or("a job")?;
    // A wait for that job.
    let line = format!(
        r#"{{"call":"{wait}","args":{{"id":"{job}","wait_ms":{EVENT_WAIT_MS}}},"track":0,"tick":0}}"#,
        wait = crate::JOB_WAIT
    );
    assert_replay_lets_go_of_its_wait(&registry, &line)
}
