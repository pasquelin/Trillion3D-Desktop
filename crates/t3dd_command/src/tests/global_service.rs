//! The state of the global commands (docs/design/commandes.md, amendment 25): a state
//! published with the registry, read by every command; the reads and the dry runs of global
//! commands at node S2, on what the lot lends, in the order of the main track.

use super::*;
use crate::codes;
use crate::envelope::Status;
use crate::gate::{CallRequest, CallTicket};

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

/// The value of the state lent, read.
fn lent_value(world: Option<&dyn WorldRead>) -> Result<i64, CommandError> {
    world
        .and_then(|world| world.as_any().downcast_ref::<TestWorld>())
        .map(|world| world.value)
        .ok_or_else(crate::context::no_world)
}

fn gi_get(_raw: &dyn Reflect, out: &mut dyn Reflect, ctx: &mut ObserveCtx<'_>) -> HandlerResult {
    let value = lent_value(ctx.world())?;
    value_as_mut::<ValueResult>(out)
        .ok_or_else(crate::gate::internal)?
        .value = value;
    Ok(Applied::Done)
}

fn gi_set(raw: &dyn Reflect, out: &mut dyn Reflect, ctx: &mut ControlCtx<'_>) -> HandlerResult {
    let value = value_as::<ValueArgs>(raw)
        .ok_or_else(crate::gate::internal)?
        .value;
    world_of(ctx.world()?)?.value = value;
    value_as_mut::<ValueResult>(out)
        .ok_or_else(crate::gate::internal)?
        .value = value;
    Ok(Applied::Done)
}

fn gi_remove(
    _raw: &dyn Reflect,
    _out: &mut dyn Reflect,
    ctx: &mut DestroyCtx<'_>,
) -> HandlerResult {
    world_of(ctx.world()?)?.value = 0;
    Ok(Applied::Done)
}

/// The plan of `gi.set`: what the value is now, read on what the lot lends, and what it
/// would become.
fn gi_set_plan(raw: &dyn Reflect, ctx: &mut ObserveCtx<'_>) -> Result<Plan, CommandError> {
    let value = value_as::<ValueArgs>(raw)
        .ok_or_else(crate::gate::internal)?
        .value;
    let now = lent_value(ctx.world())?;
    Ok(Plan {
        summary: format!("{now} to {value}"),
        ..Plan::default()
    })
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
static GI_SET: CommandDecl = CommandDecl::new(
    "gi.set",
    "Set the value every track shares.",
    desc!(ValueArgs),
    desc!(ValueResult),
    Entry::Control(gi_set),
)
.examples(&[Example {
    args: "{\"value\":1}",
    result: None,
}])
.plan(gi_set_plan)
.global();
static GI_REMOVE: CommandDecl = CommandDecl::new(
    "gi.remove",
    "Erase the value every track shares.",
    desc!(crate::commands::NoArgs),
    desc!(crate::commands::NoResult),
    Entry::Destroy(gi_remove),
)
.examples(ONE)
.plan(plan)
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

/// One lot of service: the boundary of the main track, then node S2 on `lent`.
fn service_lot(
    registry: &Registry,
    main: &mut Track,
    lent: &mut TestWorld,
    waiting: &mut VecDeque<Box<Envelope>>,
) -> BoundaryReport {
    main.step(registry);
    crate::boundary::apply_global_writes(
        registry,
        crate::boundary::GlobalInput {
            lent,
            steps: &mut main.history,
            tick: TickIndex(main.tick),
            waiting,
            ids: &mut main.commands.ids,
        },
    )
}

/// The envelope of `invocation` among `out`.
fn answer_of(
    out: &[Box<Envelope>],
    invocation: crate::ids::InvocationId,
) -> Result<&Envelope, Box<dyn std::error::Error>> {
    out.iter()
        .find(|envelope| envelope.invocation == invocation)
        .map(Box::as_ref)
        .ok_or_else(|| "no envelope for the call".into())
}

/// The invocation of a call queued for a boundary.
fn queued(ticket: CallTicket) -> Result<crate::ids::InvocationId, Box<dyn std::error::Error>> {
    match ticket {
        CallTicket::Queued(invocation) => Ok(invocation),
        CallTicket::Ready(envelope) => Err(format!("answered at once: {envelope:?}").into()),
    }
}

#[test]
fn immediate_reads_published_state() -> Outcome {
    let registry = gi_registry(Some(42))?;
    let mut source = interface();
    let envelope = registry
        .call(&mut source, CallRequest::json("gi.describe", "{}"))
        .ready()
        .ok_or("an immediate command answers at once")?;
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
    let envelope = bare
        .call(&mut source, CallRequest::json("gi.describe", "{}"))
        .ready()
        .ok_or("at once")?;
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
    let registry = gi_registry(None)?;
    let mut main = Track::open(&registry, MAIN)?;
    let mut lent = TestWorld::new(&main.limits, 16);
    lent.value = 11;
    let mut waiting = VecDeque::new();
    let mut source = interface();
    let read = queued(registry.call(&mut source, CallRequest::json("gi.get", "{}")))?;
    // The boundary of the main track hands it to the service lot: no read of a track.
    let report = main.step(&registry);
    assert_eq!((report.global, report.reads), (1, 0));
    assert!(drain(&registry).is_empty());
    let report = crate::boundary::apply_global_writes(
        &registry,
        crate::boundary::GlobalInput {
            lent: &mut lent,
            steps: &mut main.history,
            tick: TickIndex(main.tick),
            waiting: &mut waiting,
            ids: &mut main.commands.ids,
        },
    );
    assert_eq!(report.applied, 1);
    let out = drain(&registry);
    let envelope = answer_of(&out, read)?;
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
    let registry = gi_registry(None)?;
    let mut main = Track::open(&registry, MAIN)?;
    let mut lent = TestWorld::new(&main.limits, 16);
    let mut waiting = VecDeque::new();
    let mut source = interface();
    // Queued in its rank: after the write before it, before the write after it.
    let first = queued(registry.call(&mut source, CallRequest::json("gi.set", "{\"value\":5}")))?;
    let dry = queued(registry.call(
        &mut source,
        CallRequest::json("gi.set", "{\"value\":9}").dry_run(),
    ))?;
    let last = queued(registry.call(&mut source, CallRequest::json("gi.set", "{\"value\":6}")))?;
    let report = service_lot(&registry, &mut main, &mut lent, &mut waiting);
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
    let at_once = registry
        .call(
            &mut source,
            CallRequest::json("gi.describe", "{}").dry_run(),
        )
        .ready()
        .ok_or("planned at once")?;
    assert!(at_once.result_as::<Plan>().is_some());
    Ok(())
}

#[test]
fn global_order_kept_across_classes() -> Outcome {
    let registry = gi_registry(None)?;
    let mut main = Track::open(&registry, MAIN)?;
    let mut lent = TestWorld::new(&main.limits, 16);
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
    let report = service_lot(&registry, &mut main, &mut lent, &mut waiting);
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
