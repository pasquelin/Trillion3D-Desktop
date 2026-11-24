//! The boundary: order, budget, waiting table, reads, global commands, allocations.

use super::*;
use crate::codes;
use crate::envelope::Status;
use crate::gate::{CallRequest, CallTicket};
use crate::settings::CommandSettingsChanged;

/// A global command: applied in the service lot, on what it lends.
fn world_set(raw: &dyn Reflect, out: &mut dyn Reflect, ctx: &mut ControlCtx<'_>) -> HandlerResult {
    let value = value_as::<ValueArgs>(raw)
        .ok_or_else(crate::gate::internal)?
        .value;
    let world = world_of(ctx.world()?)?;
    world.value = value;
    value_as_mut::<ValueResult>(out)
        .ok_or_else(crate::gate::internal)?
        .value = value;
    Ok(Applied::Done)
}

static WORLD_SET: CommandDecl = CommandDecl::new(
    "gi.set",
    "Set the value every track shares.",
    desc!(ValueArgs),
    desc!(ValueResult),
    Entry::Control(world_set),
)
.examples(&[Example {
    args: "{\"value\":1}",
    result: None,
}])
.plan(plan)
.global();

static WORLD_SET_OF: CommandSet = CommandSet {
    module: Some(ModuleName("gi")),
    commands: &[&WORLD_SET],
    topics: &[],
};

#[test]
fn deferred_call_returns_envelope() -> Outcome {
    let registry = registry()?;
    let mut track = Track::open(&registry, MAIN)?;
    let mut source = interface();
    let CallTicket::Queued(invocation) =
        registry.call(&mut source, CallRequest::json("demo.set", "{\"value\":5}"))
    else {
        return Err("queued for the boundary".into());
    };
    assert!(drain(&registry).is_empty());
    track.step(&registry);
    let delivered = drain(&registry);
    assert_eq!(delivered.len(), 1);
    assert_eq!(delivered[0].invocation, invocation);
    assert_eq!(delivered[0].status, Status::Done);
    assert_eq!(delivered[0].applied_at_tick, Some(TickIndex(0)));
    let json = delivered[0].to_json(&registry);
    // An integer of 64 bits whose range keeps under 2⁵³ is a number.
    assert!(json.contains("\"value\":5"), "{json}");
    // Writing the same value again is `unchanged`.
    let _ = registry.call(&mut source, CallRequest::json("demo.set", "{\"value\":5}"));
    track.step(&registry);
    assert_eq!(drain(&registry)[0].status, Status::Unchanged);
    Ok(())
}

#[test]
fn reads_see_the_writes_of_their_step() -> Outcome {
    let registry = registry()?;
    let mut track = Track::open(&registry, MAIN)?;
    let mut source = interface();
    let _ = registry.call(&mut source, CallRequest::json("demo.set", "{\"value\":8}"));
    let _ = registry.call(&mut source, CallRequest::json("demo.get", "{}"));
    let report = track.step(&registry);
    assert_eq!(report.reads, 1);
    let delivered = drain(&registry);
    let read = delivered
        .iter()
        .find(|envelope| {
            envelope
                .command
                .and_then(|id| registry.decl(id))
                .is_some_and(|decl| decl.name == "demo.get")
        })
        .ok_or("the read")?;
    assert_eq!(
        read.result_as::<ValueResult>().map(|result| result.value),
        Some(8)
    );
    // A dry run is planned on the world, applies nothing.
    let _ = registry.call(
        &mut source,
        CallRequest::json("demo.set", "{\"value\":9}").dry_run(),
    );
    track.step(&registry);
    let planned = drain(&registry);
    assert!(planned[0].dry_run && planned[0].result_as::<Plan>().is_some());
    assert_eq!(track.world.value, 8);
    Ok(())
}

#[test]
fn outbound_full_keeps_envelopes() -> Outcome {
    let mut values = settings();
    values.outbound_capacity = 16;
    let registry = registry_with(&values, host(true), |_| Ok(()))?;
    let mut track = Track::open(&registry, MAIN)?;
    let mut source = interface();
    for value in 1..=40 {
        let _ = registry.call(
            &mut source,
            CallRequest::json("demo.set", &format!("{{\"value\":{value}}}")),
        );
    }
    track.step(&registry);
    assert_eq!(track.commands.waiting(), 24);
    let mut delivered = drain(&registry).len();
    for _ in 0..4 {
        track.step(&registry);
        delivered += drain(&registry).len();
    }
    assert_eq!(delivered, 40);
    assert_eq!(track.commands.waiting(), 0);
    Ok(())
}

#[test]
fn full_inbound_queue_answers_busy() -> Outcome {
    let mut values = settings();
    values.inbound_capacity = 16;
    let registry = registry_with(&values, host(true), |_| Ok(()))?;
    let _track = Track::open(&registry, MAIN)?;
    let mut source = interface();
    let mut busy = None;
    for value in 0..17 {
        if let CallTicket::Ready(envelope) = registry.call(
            &mut source,
            CallRequest::json("demo.set", &format!("{{\"value\":{value}}}")),
        ) {
            busy = Some(envelope);
        }
    }
    let busy = busy.ok_or("the seventeenth is refused")?;
    assert_eq!(busy.error_code(), Some(codes::BUSY));
    assert!(busy.to_json(&registry).contains("retry_after_ms"));
    Ok(())
}

#[test]
fn tracks_boundaries_share_nothing() -> Outcome {
    let registry = registry_with(&settings(), host(true), |builder| {
        builder.add_set(&WORLD_SET_OF).map(|_| ())
    })?;
    let mut first = Track::open(&registry, MAIN)?;
    let mut second = Track::open(&registry, TrackId::from_raw(1))?;
    let mut source = interface();
    let _ = registry.call(
        &mut source,
        CallRequest::json("demo.set", "{\"value\":1}").on(MAIN),
    );
    let _ = registry.call(
        &mut source,
        CallRequest::json("demo.set", "{\"value\":2}").on(TrackId::from_raw(1)),
    );
    std::thread::scope(|scope| {
        let registry = &registry;
        scope.spawn(|| first.step(registry));
        scope.spawn(|| second.step(registry));
    });
    assert_eq!((first.world.value, second.world.value), (1, 2));
    assert_eq!(registry.calls(MAIN).len(), 1);
    assert_eq!(registry.calls(TrackId::from_raw(1)).len(), 1);
    assert_eq!(drain(&registry).len(), 2);
    // A global command is accepted at the boundary of the main track, never applied by a
    // boundary of a track, and applied in the service lot on what it lends.
    let mut waiting = VecDeque::new();
    let CallTicket::Queued(invocation) = registry.call(
        &mut source,
        CallRequest::json("gi.set", "{\"value\":7}").on(TrackId::from_raw(1)),
    ) else {
        return Err("queued".into());
    };
    let reports = std::thread::scope(|scope| {
        let registry = &registry;
        let one = scope.spawn(|| first.step(registry));
        let two = scope.spawn(|| second.step(registry));
        (one.join().ok(), two.join().ok())
    });
    assert_eq!(
        (
            reports.0.map(|report| report.applied),
            reports.1.map(|report| report.applied)
        ),
        (Some(0), Some(0))
    );
    assert_eq!((first.world.value, second.world.value), (1, 2));
    let mut lent = TestWorld::new(&first.limits, 16);
    let report = crate::boundary::apply_global_writes(
        &registry,
        crate::boundary::GlobalInput {
            lent: &mut lent,
            steps: &mut first.history,
            tick: TickIndex(1),
            waiting: &mut waiting,
            ids: &mut first.commands.ids,
            record: &mut registry.open_global_record(),
            deadline: t3dd_base::Nanos(u64::MAX),
        },
    );
    assert_eq!(report.applied, 1);
    assert_eq!(
        (lent.value, first.world.value, second.world.value),
        (7, 1, 2)
    );
    assert!(
        drain(&registry)
            .iter()
            .any(|envelope| envelope.invocation == invocation && envelope.status == Status::Done)
    );
    Ok(())
}

#[test]
fn budget_defers_and_keeps_order() -> Outcome {
    let registry = registry()?;
    let mut track = Track::open(&registry, MAIN)?;
    track.budget = BoundaryBudget {
        budget_permille: 1,
        ..BoundaryBudget::with_defaults(1)
    };
    let mut source = interface();
    for value in 1..=5 {
        let _ = registry.call(
            &mut source,
            CallRequest::json("demo.set", &format!("{{\"value\":{value}}}")),
        );
    }
    let report = track.step(&registry);
    assert_eq!(report.applied, 1);
    assert_eq!(report.deferred_by_budget, 4);
    assert_eq!(track.world.value, 1);
    for _ in 0..4 {
        track.step(&registry);
    }
    assert_eq!(track.world.value, 5);
    let ticks: Vec<u64> = registry.calls(MAIN).iter().map(|call| call.tick).collect();
    assert_eq!(ticks, [0, 1, 2, 3, 4]);
    Ok(())
}

#[test]
fn settings_applied_next_boundary() -> Outcome {
    let registry = registry()?;
    let mut track = Track::open(&registry, MAIN)?;
    let document = open_document(&mut track)?;
    let mut source = interface();
    let edit =
        |value: i64| format!("{{\"document\":\"{document}\",\"value\":{value},\"phase\":\"end\"}}");
    for value in 1..=3 {
        let _ = registry.call(
            &mut source,
            CallRequest::json("demo.set_value", &edit(value)),
        );
        track.step(&registry);
    }
    let steps = |track: &mut Track| track.history.steps(document).map(|(steps, _)| steps.len());
    assert_eq!(steps(&mut track), Some(3));
    // `history.max_steps` applied by the service lot: in force from the next boundary,
    // from the value applied, nothing given by hand.
    let mut values = settings();
    values.history_max_steps = 1;
    let changed =
        CommandSettingsChanged::default().with(crate::settings::SettingField::HistoryMaxSteps);
    let refused = registry.apply_settings(&values, &changed);
    assert_eq!(refused, CommandSettingsChanged::default());
    assert_eq!(
        steps(&mut track),
        Some(3),
        "nothing moves before a boundary"
    );
    let _ = registry.call(&mut source, CallRequest::json("demo.set_value", &edit(4)));
    track.step(&registry);
    assert_eq!(steps(&mut track), Some(1));
    Ok(())
}

#[test]
fn boundary_allocates_nothing() -> Outcome {
    let registry = registry()?;
    let mut track = Track::open(&registry, MAIN)?;
    let mut source = interface();
    // Warm: the ring of the record is made at the first call.
    let _ = registry.call(&mut source, CallRequest::json("demo.set", "{\"value\":1}"));
    track.step(&registry);
    let _ = drain(&registry);
    let mut boxes = Vec::new();
    for round in 0..64 {
        let _ = registry.call(
            &mut source,
            CallRequest::json("demo.set", &format!("{{\"value\":{}}}", round + 2)),
        );
        let counted = allocation_counter::measure(|| {
            track.step(&registry);
        })
        .count_total;
        assert_eq!(counted, 0, "round {round}");
        boxes.extend(drain(&registry));
    }
    // An empty boundary does nothing either.
    let counted = allocation_counter::measure(|| {
        track.step(&registry);
    })
    .count_total;
    assert_eq!(counted, 0);
    assert_eq!(boxes.len(), 64);
    Ok(())
}

/// Opens a document of test on `track`, at the value 0.
fn open_document(track: &mut Track) -> Result<crate::ids::DocumentId, Box<dyn std::error::Error>> {
    let document =
        crate::ids::DocumentId::from_raw(t3dd_base::RawHandle::new(0, core::num::NonZeroU32::MIN));
    track
        .world
        .resource::<OpenDocuments>()
        .ok_or("documents")?
        .open(
            document,
            Box::new(TestDocument {
                value: 0,
                revision: 0,
            }),
        );
    Ok(document)
}

#[test]
fn gesture_command_is_one_step() -> Outcome {
    let registry = registry()?;
    let mut track = Track::open(&registry, MAIN)?;
    let document = open_document(&mut track)?;
    let mut source = interface();
    let call = |phase: &str, value: i64| {
        format!("{{\"document\":\"{document}\",\"value\":{value},\"phase\":\"{phase}\"}}")
    };
    let _ = registry.call(
        &mut source,
        CallRequest::json("demo.set_value", &call("begin", 1)),
    );
    for value in 2..102 {
        let _ = registry.call(
            &mut source,
            CallRequest::json("demo.set_value", &call("update", value)),
        );
    }
    let _ = registry.call(
        &mut source,
        CallRequest::json("demo.set_value", &call("end", 102)),
    );
    track.step(&registry);
    let delivered = drain(&registry);
    assert!(
        delivered
            .iter()
            .all(|envelope| envelope.status == Status::Done),
        "{:?}",
        delivered.first()
    );
    let (steps, applied) = track.history.steps(document).ok_or("a history")?;
    assert_eq!((steps.len(), applied), (1, 1));
    // Undo goes back to before the gesture in one step.
    let _ = registry.call(
        &mut source,
        CallRequest::json("history.undo", &format!("{{\"document\":\"{document}\"}}")),
    );
    track.step(&registry);
    let undone = drain(&registry);
    assert_eq!(undone[0].status, Status::Done, "{:?}", undone[0]);
    let value = track
        .world
        .resource::<OpenDocuments>()
        .and_then(|documents| documents.get_mut(document))
        .and_then(|access| access.as_any_mut().downcast_mut::<TestDocument>())
        .map(|test| test.value);
    assert_eq!(value, Some(0));
    // `history.list` reads the history at node 1.
    let _ = registry.call(
        &mut source,
        CallRequest::json("history.list", &format!("{{\"document\":\"{document}\"}}")),
    );
    track.step(&registry);
    let listed = drain(&registry);
    assert!(
        listed[0].to_json(&registry).contains("\"applied\":false"),
        "{:?}",
        listed[0]
    );
    Ok(())
}

#[test]
fn two_calls_same_objects_two_steps_and_selective_blocked() -> Outcome {
    let registry = registry()?;
    let mut track = Track::open(&registry, MAIN)?;
    let document = open_document(&mut track)?;
    let mut agent = interface();
    for value in [1, 2] {
        let _ = registry.call(
            &mut agent,
            CallRequest::json(
                "demo.set_value",
                &format!("{{\"document\":\"{document}\",\"value\":{value},\"phase\":\"end\"}}"),
            ),
        );
        track.step(&registry);
    }
    let _ = drain(&registry);
    // Two calls on the same object, each a gesture closed by its own `end`: two steps.
    let (steps, _) = track.history.steps(document).ok_or("a history")?;
    assert_eq!(steps.len(), 2);
    let first = steps[0].number.0;
    let _ = registry.call(
        &mut agent,
        CallRequest::json(
            "history.undo",
            &format!("{{\"document\":\"{document}\",\"author\":\"someone\"}}"),
        ),
    );
    track.step(&registry);
    assert_eq!(
        drain(&registry)[0].error_code(),
        Some(codes::SELECTIVE_UNDO_BLOCKED)
    );
    let _ = registry.call(
        &mut agent,
        CallRequest::json(
            "history.undo",
            &format!("{{\"document\":\"{document}\",\"step\":{first},\"cascade\":true}}"),
        ),
    );
    track.step(&registry);
    assert_eq!(drain(&registry)[0].status, Status::Done);
    Ok(())
}
