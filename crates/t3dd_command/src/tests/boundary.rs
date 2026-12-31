//! The boundary: order, budget, waiting table, reads, global commands, allocations.

use super::*;
use crate::codes;
use crate::envelope::Status;
use crate::gate::{CallRequest, CallTicket};
use crate::history::StepSink;
use crate::settings::CommandSettingsChanged;
use t3dd_base::test_support::{Outcome, allocations_of};

static WORLD_SET: CommandDecl = CommandDecl::new(
    "gi.set",
    "Set the value every track shares.",
    desc!(ValueArgs),
    desc!(ValueResult),
    Entry::Control(super::gi_set),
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

/// Queues `demo.set` with the values 1 to `last` on the main track as a person, each call
/// checked queued.
fn queue_main_sets(registry: &Registry, last: u32) {
    let mut source = interface();
    for value in 1..=last {
        let ticket = registry.call(
            &mut source,
            CallRequest::json("demo.set", &format!("{{\"value\":{value}}}")).on(TrackId::MAIN),
        );
        assert!(matches!(ticket, CallTicket::Queued(_)), "{value}");
    }
}

#[test]
fn deferred_call_returns_envelope() -> Outcome {
    let registry = registry()?;
    let mut track = Track::open(&registry, TrackId::MAIN)?;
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
    let mut track = Track::open(&registry, TrackId::MAIN)?;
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
    let mut track = Track::open(&registry, TrackId::MAIN)?;
    queue_main_sets(&registry, 40);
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
    let _track = Track::open(&registry, TrackId::MAIN)?;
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

/// The value of `key` anywhere in `value`.
fn find_key<'a>(value: &'a serde_json::Value, key: &str) -> Option<&'a serde_json::Value> {
    match value {
        serde_json::Value::Object(map) => map
            .get(key)
            .or_else(|| map.values().find_map(|inner| find_key(inner, key))),
        serde_json::Value::Array(items) => items.iter().find_map(|inner| find_key(inner, key)),
        _ => None,
    }
}

/// Fills the queue of the main track past its capacity: the delay the call refused with
/// `busy` advises, in milliseconds.
fn busy_delay(registry: &Registry, source: &mut CallSource, capacity: u32) -> Outcome<u64> {
    let mut busy = None;
    for value in 0..=capacity {
        if let CallTicket::Ready(envelope) = registry.call(
            source,
            CallRequest::json("demo.set", &format!("{{\"value\":{value}}}")),
        ) {
            busy = Some(envelope);
        }
    }
    let busy = busy.ok_or("the call past the capacity is refused")?;
    assert_eq!(busy.error_code(), Some(codes::BUSY));
    let json: serde_json::Value = serde_json::from_str(&busy.to_json(registry))?;
    find_key(&json, "retry_after_ms")
        .and_then(|delay| {
            delay
                .as_u64()
                .or_else(|| delay.as_str().and_then(|text| text.parse().ok()))
        })
        .ok_or_else(|| format!("a delay in {json}").into())
}

#[test]
fn busy_delay_follows_its_setting() -> Outcome {
    let capacity = 16;
    let mut values = settings();
    values.inbound_capacity = capacity;
    let registry = registry_with(&values, host(true), |_| Ok(()))?;
    let mut track = Track::open(&registry, TrackId::MAIN)?;
    let mut source = interface();
    // The delay a budget advises, by the rule of the code: what this proves is that the
    // boundary publishes the budget of its track, and the gate says it.
    let delay_of = BoundaryBudget::retry_after_ms;
    // Before its first boundary, a track advises the delay of a new track: the default, at
    // the rate of a new track.
    assert_eq!(
        busy_delay(&registry, &mut source, capacity)?,
        delay_of(BoundaryBudget::with_defaults(STEP_NS))
    );
    // Three steps advised, by the version applied to the world of the track: from its next
    // boundary on.
    track.budget.busy_retry_permille = 3000;
    track.step(&registry);
    drain(&registry);
    assert_eq!(
        busy_delay(&registry, &mut source, capacity)?,
        delay_of(track.budget)
    );
    assert_ne!(
        delay_of(track.budget),
        delay_of(BoundaryBudget::with_defaults(STEP_NS))
    );
    // Half a step, on a track whose steps are twice as long: the rate is the track's.
    track.budget.busy_retry_permille = 500;
    track.budget.step_ns = 2 * STEP_NS;
    track.step(&registry);
    drain(&registry);
    assert_eq!(
        busy_delay(&registry, &mut source, capacity)?,
        delay_of(track.budget)
    );
    Ok(())
}

#[test]
fn the_boundary_report_gives_the_deadline_of_its_reads() -> Outcome {
    let registry = registry()?;
    let mut track = Track::open(&registry, TrackId::MAIN)?;
    // A budget without limit: the reads have no deadline.
    assert_eq!(track.budget.budget_ns(), None);
    assert_eq!(track.step(&registry).reads_deadline, Nanos(u64::MAX));
    // A budget: its end, from the instant the boundary began.
    track.budget = BoundaryBudget::with_defaults(STEP_NS);
    let budget_ns = track.budget.budget_ns().ok_or("a budget with a limit")?;
    let before = registry.clock.now().0;
    let deadline = track.step(&registry).reads_deadline.0;
    let after = registry.clock.now().0;
    assert!(
        (before + budget_ns..=after + budget_ns).contains(&deadline),
        "{before} + {budget_ns} <= {deadline} <= {after} + {budget_ns}"
    );
    Ok(())
}

#[test]
fn track_opened_again_keeps_the_places_of_its_queue() -> Outcome {
    use crate::settings::bounds::INBOUND_CAPACITY_LEAST;
    use core::sync::atomic::Ordering;
    let first = 2 * INBOUND_CAPACITY_LEAST;
    let mut values = settings();
    values.inbound_capacity = first;
    let registry = registry_with(&values, host(true), |_| Ok(()))?;
    let mut track = Track::open(&registry, TrackId::MAIN)?;
    let queue_places = || registry.track(TrackId::MAIN).map(|main| main.places);
    let places = queue_places().ok_or("the queue of the main track")?;
    assert_eq!(u32::try_from(places.get())?, first);
    // Closed, the setting changed smaller then larger, opened again: the queue it keeps is
    // the one of its first opening, and so are the places its tables are sized by (the
    // full queue below is taken in one boundary).
    for changed in [INBOUND_CAPACITY_LEAST, 2 * first] {
        registry.close_track(TrackId::MAIN);
        registry
            .live
            .inbound_capacity
            .store(changed, Ordering::Relaxed);
        track.commands = registry.open_track(TrackId::MAIN, &track.limits)?;
        assert_eq!(queue_places(), Some(places), "after {changed}");
    }
    track.world = TestWorld::new(&track.limits, &track.commands);
    // A full queue: every call taken, none lost, none refused.
    queue_main_sets(&registry, first);
    track.step(&registry);
    let answers = drain(&registry);
    assert_eq!(answers.len(), places.get());
    assert!(
        answers.iter().all(|answer| answer.status == Status::Done),
        "{answers:?}"
    );
    Ok(())
}

#[test]
fn tracks_boundaries_share_nothing() -> Outcome {
    let registry = registry_with(&settings(), host(true), |builder| {
        builder.add_set(&WORLD_SET_OF).map(|_| ())
    })?;
    let mut first = Track::open(&registry, TrackId::MAIN)?;
    let mut second = Track::open(&registry, TrackId::from_raw(1))?;
    let mut source = interface();
    let _ = registry.call(
        &mut source,
        CallRequest::json("demo.set", "{\"value\":1}").on(TrackId::MAIN),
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
    assert_eq!(registry.calls(TrackId::MAIN).len(), 1);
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
    let mut lent = TestWorld::lent(&first.limits);
    let report = crate::boundary::apply_global_writes(
        &registry,
        crate::boundary::GlobalInput {
            lent: &mut lent,
            steps: &mut first.history,
            tick: TickIndex(1),
            waiting: &mut waiting,
            ids: &mut first.commands.ids,
            record: registry.open_global_record().as_mut(),
            budget: None,
        },
    );
    assert_eq!(report.applied, 1);
    assert_eq!(
        (lent.value, first.world.value, second.world.value),
        (7, 1, 2)
    );
    assert!(
        KeptAnswers::default()
            .take(&registry, invocation)
            .is_some_and(|envelope| envelope.status == Status::Done)
    );
    Ok(())
}

#[test]
fn budget_defers_and_keeps_order() -> Outcome {
    let registry = registry()?;
    let mut track = Track::open(&registry, TrackId::MAIN)?;
    track.budget = BoundaryBudget {
        budget_permille: 1,
        ..BoundaryBudget::with_defaults(1)
    };
    queue_main_sets(&registry, 5);
    let report = track.step(&registry);
    assert_eq!(report.applied, 1);
    assert_eq!(report.deferred_by_budget, 4);
    assert_eq!(track.world.value, 1);
    for _ in 0..4 {
        track.step(&registry);
    }
    assert_eq!(track.world.value, 5);
    let ticks: Vec<u64> = registry
        .calls(TrackId::MAIN)
        .iter()
        .map(|call| call.tick)
        .collect();
    assert_eq!(ticks, [0, 1, 2, 3, 4]);
    Ok(())
}

#[test]
fn settings_applied_next_boundary() -> Outcome {
    let registry = registry()?;
    let mut track = Track::open(&registry, TrackId::MAIN)?;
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
    let changed = CommandSettingsChanged::NONE.with(crate::settings::SettingField::HistoryMaxSteps);
    let refused = registry.apply_settings(&values, &changed);
    assert_eq!(refused, CommandSettingsChanged::NONE);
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
    let mut track = Track::open(&registry, TrackId::MAIN)?;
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
        let counted = allocations_of!(|| {
            track.step(&registry);
        });
        assert_eq!(counted, 0, "round {round}");
        boxes.extend(drain(&registry));
    }
    // An empty boundary does nothing either.
    let counted = allocations_of!(|| {
        track.step(&registry);
    });
    assert_eq!(counted, 0);
    assert_eq!(boxes.len(), 64);
    Ok(())
}

/// Opens a document of test on `track`, at the value 0.
fn open_document(track: &mut Track) -> Outcome<crate::ids::DocumentId> {
    open_document_at(track, 0)
}

/// Opens the document of test of rank `rank` on `track`, at the value 0.
fn open_document_at(track: &mut Track, rank: u32) -> Outcome<crate::ids::DocumentId> {
    let document = crate::ids::DocumentId::from_raw(t3dd_base::test_support::handle_at(rank));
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
    let mut track = Track::open(&registry, TrackId::MAIN)?;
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
    let mut track = Track::open(&registry, TrackId::MAIN)?;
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

#[test]
fn play_quota_on_64_bits_is_the_quota_on_128() {
    use crate::boundary::play_quota;
    use t3dd_base::NS_PER_SECOND;
    // The rule on 128 bits, where no product of a rate and a step overflows.
    let wide = |rate: u32, step_ns: u64| {
        t3dd_base::saturated_u32_of_u128(
            (u128::from(rate) * u128::from(step_ns))
                .div_ceil(u128::from(NS_PER_SECOND))
                .max(1),
        )
    };
    let per_tick = crate::play::PLAY_MAX_PER_TICK_MOST;
    // Each factor at its least, at a rate of the tests, at the most its type holds; and the
    // steps around the first product past 64 bits, for each rate.
    let rates = [1, 2, 240, u32::from(u16::MAX), u32::MAX - 1, u32::MAX];
    for rate in rates {
        let edge = u64::MAX / u64::from(rate);
        for step_ns in [
            0,
            1,
            STEP_NS,
            NS_PER_SECOND,
            edge - 1,
            edge,
            edge.saturating_add(1),
            u64::MAX - 1,
            u64::MAX,
        ] {
            assert_eq!(
                play_quota(rate, step_ns, per_tick),
                wide(rate, step_ns),
                "{rate} × {step_ns}"
            );
        }
    }
    // No declared rate: the quota of a step, whatever the step.
    assert_eq!(play_quota(0, u64::MAX, per_tick), per_tick);
}

/// A track closed for good — its track removed — answers every call still in its queue with
/// `command.unavailable` (its track closed, `docs/specs/P1-coeur-du-moteur/007-commandes-et-pilotage/006-commandes-securite.md` §3.9.2), nothing
/// left without an answer
/// (`docs/specs/P1-coeur-du-moteur/002-boucle-d-image/004-point-de-service-et-publication.md`
/// A46.8).
#[test]
fn a_track_closed_for_good_answers_every_call_it_holds() -> Outcome {
    let registry = registry()?;
    let track = Track::open(&registry, TrackId::MAIN)?;
    queue_main_sets(&registry, 3);
    assert!(
        drain(&registry).is_empty(),
        "the calls wait for the boundary"
    );
    registry.close_track_for_good(track.commands, None);
    let answers = drain(&registry);
    assert_eq!(answers.len(), 3, "{answers:?}");
    assert!(
        answers.iter().all(|answer| answer.status == Status::Failed
            && answer.error.as_ref().map(CommandError::code) == Some(codes::UNAVAILABLE)),
        "{answers:?}"
    );
    Ok(())
}

/// Closing a track answers each call still in its queue with `command.unavailable`, at once,
/// never played (`docs/specs/P1-coeur-du-moteur/007-commandes-et-pilotage/006-commandes-securite.md` §3.9.2).
#[test]
fn closing_a_track_answers_its_queued_calls() -> Outcome {
    let registry = registry()?;
    let _track = Track::open(&registry, TrackId::MAIN)?;
    queue_main_sets(&registry, 3);
    assert!(registry.close_track(TrackId::MAIN));
    let answers = drain(&registry);
    assert_eq!(answers.len(), 3, "{answers:?}");
    assert!(
        answers.iter().all(|answer| answer.status == Status::Failed
            && answer.error.as_ref().map(CommandError::code) == Some(codes::UNAVAILABLE)
            && answer.applied_at_tick.is_none()),
        "{answers:?}"
    );
    Ok(())
}

/// The reads of a track closed for good still pending answer that no track is open, never left
/// without an answer
/// (`docs/specs/P1-coeur-du-moteur/002-boucle-d-image/004-point-de-service-et-publication.md`
/// A46.8).
#[test]
fn a_read_left_at_the_closing_is_answered() -> Outcome {
    let registry = registry()?;
    let mut track = Track::open(&registry, TrackId::MAIN)?;
    let mut source = interface();
    let _ = registry.call(
        &mut source,
        CallRequest::json("demo.get", "{}").on(TrackId::MAIN),
    );
    assert_eq!(track.step_leaving_reads(&registry).reads, 1);
    assert!(drain(&registry).is_empty(), "the read waits for node 2");
    let Track {
        commands,
        mut world,
        ..
    } = track;
    let reads = world.resource::<BoundaryReads>().map(|reads| &*reads);
    registry.close_track_for_good(commands, reads);
    let answers = drain(&registry);
    assert_eq!(answers.len(), 1, "{answers:?}");
    assert!(
        answers
            .iter()
            .all(|answer| answer.error.as_ref().map(CommandError::code) == Some(codes::NOT_FOUND)),
        "{answers:?}"
    );
    Ok(())
}

/// A call admitted for a generation of the table of a track is never pushed in another: the
/// deposit refuses it when the table is closed or born again at its place since, before it
/// enters the queue (`Registry::deposit`, `Deposit::Gone`).
#[test]
fn a_deposit_is_refused_in_another_generation() -> Outcome {
    let registry = registry()?;
    let first = Track::open(&registry, TrackId::MAIN)?;
    let past = first.commands.generation();
    registry.close_track_for_good(first.commands, None);
    let _second = Track::open(&registry, TrackId::MAIN)?;
    let inbound = registry
        .tracks
        .get(usize::from(TrackId::MAIN.to_raw()))
        .ok_or("the place of the main track")?;
    let before = inbound.inbound.len();
    assert!(matches!(
        registry.deposit(inbound, TrackId::MAIN, past, filler()),
        Err(crate::boundary::Deposit::Gone(_))
    ));
    assert_eq!(inbound.inbound.len(), before, "never pushed");
    Ok(())
}

/// A call of a past generation found in the queue of a track born at its place — one pushed as
/// the track was born again — is never played by it: its boundary answers it that its track
/// closed (`command.unavailable`), its world untouched.
#[test]
fn a_call_of_a_past_generation_is_never_played() -> Outcome {
    let registry = registry()?;
    let first = Track::open(&registry, TrackId::MAIN)?;
    let past = first.commands.generation();
    registry.close_track_for_good(first.commands, None);
    let mut second = Track::open(&registry, TrackId::MAIN)?;
    let mut source = interface();
    let ticket = registry.call(
        &mut source,
        CallRequest::json("demo.set", "{\"value\":5}").on(TrackId::MAIN),
    );
    assert!(matches!(ticket, CallTicket::Queued(_)));
    let inbound = registry.track(TrackId::MAIN).ok_or("the main track")?;
    let mut call = inbound.inbound.pop().ok_or("the call in the queue")?;
    call.generation = past;
    assert!(inbound.inbound.push(call).is_ok());
    second.step(&registry);
    assert_eq!(second.world.value, 0, "never played");
    let answers = drain(&registry);
    assert!(
        answers
            .iter()
            .all(|answer| answer.error.as_ref().map(CommandError::code)
                == Some(codes::UNAVAILABLE)
                && answer.applied_at_tick.is_none()),
        "{answers:?}"
    );
    assert_eq!(answers.len(), 1);
    Ok(())
}

/// A closing made late in the name of a generation of the table of a track never closes the
/// table of a track born at its place, however the two interleave: generation and state are one
/// word, closed by one exchange (`TrackInbound::state`). Played 10 000 times on two threads: one
/// closes the table in the generation it read before, as the leavings of a track removed do;
/// the other removes the track and opens it again, as a birth at its place does.
#[test]
fn a_late_closing_never_closes_the_table_born_at_its_place() -> Outcome {
    let registry = registry()?;
    let track = Track::open(&registry, TrackId::MAIN)?;
    let limits = track.limits;
    let mut generation = track.commands.generation();
    drop(track);
    let gate = std::sync::Barrier::new(2);
    for _ in 0..10_000 {
        let read = generation;
        std::thread::scope(|scope| {
            let late = scope.spawn(|| {
                gate.wait();
                registry.close_track_of(TrackId::MAIN, read)
            });
            gate.wait();
            let _refused = registry.close_track(TrackId::MAIN);
            let reopened = registry.open_track(TrackId::MAIN, &limits);
            let _late = late.join();
            match reopened {
                Ok(commands) => generation = commands.generation(),
                Err(error) => panic!("opened again: {error:?}"),
            }
        });
        assert!(
            registry.track(TrackId::MAIN).is_some(),
            "the table born in generation {generation} stays open"
        );
    }
    Ok(())
}

/// The leavings of a track removed, its table closed in its generation, empty its queue only
/// once a track born at its place opened and received a call: that call is played by the track
/// born, never answered by the emptying of the generation before (`Registry::answer_left`). Two
/// threads: one closes the track removed for good, paused between the closing of its table and
/// the emptying of its queue, as its leavings off the frame may be; the other opens the track
/// born meanwhile and sends it a call.
#[test]
fn the_leavings_of_a_track_removed_never_answer_a_call_of_the_track_born() -> Outcome {
    let registry = registry()?;
    let track = Track::open(&registry, TrackId::MAIN)?;
    let mut source = interface();
    for _ in 0..3 {
        let left = registry.call(
            &mut source,
            CallRequest::json("demo.set", "{\"value\":0}").on(TrackId::MAIN),
        );
        assert!(matches!(left, CallTicket::Queued(_)));
    }
    // The calls refused at the removal, the queue left to its leavings.
    assert!(registry.close_track_of(TrackId::MAIN, track.commands.generation()));
    let leavings = track.commands;
    let reached = std::sync::Arc::new(std::sync::Barrier::new(2));
    let go = std::sync::Arc::new(std::sync::Barrier::new(2));
    let shared = &registry;
    let (born, sent) = std::thread::scope(|scope| {
        let (reached_late, go_late) = (std::sync::Arc::clone(&reached), std::sync::Arc::clone(&go));
        let late = scope.spawn(move || {
            crate::boundary::BEFORE_EMPTYING.with(|pause| {
                *pause.borrow_mut() = Some(Box::new(move || {
                    reached_late.wait();
                    go_late.wait();
                }));
            });
            shared.close_track_for_good(leavings, None);
        });
        reached.wait();
        let born = Track::open(&registry, TrackId::MAIN);
        let sent = registry.call(
            &mut source,
            CallRequest::json("demo.set", "{\"value\":7}").on(TrackId::MAIN),
        );
        go.wait();
        let _late = late.join();
        (born, sent)
    });
    let mut born = born?;
    assert!(matches!(sent, CallTicket::Queued(_)));
    born.step(&registry);
    assert_eq!(born.world.value, 7, "the call of the track born played");
    let answers = drain(&registry);
    assert_eq!(answers.len(), 4, "{answers:?}");
    assert_eq!(
        answers
            .iter()
            .filter(
                |answer| answer.error.as_ref().map(CommandError::code) == Some(codes::UNAVAILABLE)
            )
            .count(),
        3,
        "the calls left answered that their track closed: {answers:?}"
    );
    Ok(())
}

/// A call deposited while its track is closed for good is answered once, whichever of the two
/// comes first: the deposit, which reads the state again after its push and answers what is left
/// when it finds the table closed, or the closing, which empties the queue (`Registry::deposit`).
/// Played 10 000 times on two threads, the answers counted before any opening.
#[test]
fn a_deposit_against_a_closing_for_good_is_answered_once() -> Outcome {
    let registry = registry()?;
    let mut source = interface();
    let gate = std::sync::Barrier::new(2);
    for round in 0..10_000_u32 {
        let track = Track::open(&registry, TrackId::MAIN)?;
        let commands = track.commands;
        let sent = std::thread::scope(|scope| {
            let closing = scope.spawn(|| {
                gate.wait();
                registry.close_track_for_good(commands, None);
            });
            gate.wait();
            let sent = registry.call(
                &mut source,
                CallRequest::json("demo.set", "{\"value\":1}").on(TrackId::MAIN),
            );
            let _closing = closing.join();
            sent
        });
        let answers = drain(&registry);
        match sent {
            // Deposited: answered once, that its track closed.
            CallTicket::Queued(invocation) => {
                let its: Vec<_> = answers
                    .iter()
                    .filter(|answer| answer.invocation == invocation)
                    .collect();
                assert_eq!(its.len(), 1, "round {round}: {answers:?}");
                assert_eq!(
                    its[0].error.as_ref().map(CommandError::code),
                    Some(codes::UNAVAILABLE),
                    "round {round}"
                );
            }
            // Refused at the gate, the table closed first: answered at once.
            CallTicket::Ready(answer) => {
                assert_eq!(answer.status, Status::Failed, "round {round}");
                assert!(answers.is_empty(), "round {round}: {answers:?}");
            }
        }
    }
    Ok(())
}

/// A call admitted while its track is open, pushed only after the track was closed for good and
/// its queue emptied, is answered all the same, once, by its deposit: it reads the state again
/// after its push and answers what is left (`Registry::deposit`). Two threads: one deposits,
/// paused between its admission and its push; the other closes the track for good meanwhile.
#[test]
fn a_deposit_pushed_after_the_emptying_answers_what_it_left() -> Outcome {
    let registry = registry()?;
    let track = Track::open(&registry, TrackId::MAIN)?;
    let commands = track.commands;
    let admitted = std::sync::Arc::new(std::sync::Barrier::new(2));
    let go = std::sync::Arc::new(std::sync::Barrier::new(2));
    let shared = &registry;
    let sent = std::thread::scope(|scope| {
        let (admitted_late, go_late) =
            (std::sync::Arc::clone(&admitted), std::sync::Arc::clone(&go));
        let deposit = scope.spawn(move || {
            crate::boundary::BEFORE_PUSH.with(|pause| {
                *pause.borrow_mut() = Some(Box::new(move || {
                    admitted_late.wait();
                    go_late.wait();
                }));
            });
            shared.call(
                &mut interface(),
                CallRequest::json("demo.set", "{\"value\":1}").on(TrackId::MAIN),
            )
        });
        admitted.wait();
        registry.close_track_for_good(commands, None);
        go.wait();
        deposit.join()
    });
    let sent = sent.map_err(|_| "the thread that deposits")?;
    let CallTicket::Queued(invocation) = sent else {
        return Err("admitted while the track was open".into());
    };
    let answers = drain(&registry);
    assert_eq!(answers.len(), 1, "{answers:?}");
    assert_eq!(answers[0].invocation, invocation);
    assert_eq!(
        answers[0].error.as_ref().map(CommandError::code),
        Some(codes::UNAVAILABLE)
    );
    Ok(())
}

/// An answer sent while the overflow of the outbound queue holds any goes behind it, room in the
/// queue or not: the endpoint reads the answers in the order they were sent.
#[test]
fn answers_sent_past_a_full_queue_keep_their_order() -> Outcome {
    let mut values = settings();
    values.outbound_capacity = crate::settings::bounds::OUTBOUND_CAPACITY_LEAST;
    let registry = registry_with(&values, host(true), |_| Ok(()))?;
    let room = values.outbound_capacity;
    // The queue full, the last one into the overflow.
    for seq in 0..=room {
        registry.send_out(numbered(1, seq));
    }
    // The endpoint takes one: room in the queue, the overflow still holding one.
    let first = registry.take_outbound().ok_or("an answer")?;
    assert_eq!(first.invocation.seq, 0);
    registry.send_out(numbered(1, room + 1));
    let order: Vec<u32> = core::iter::from_fn(|| registry.take_outbound())
        .map(|envelope| envelope.invocation.seq)
        .collect();
    assert_eq!(order, (1..=room + 1).collect::<Vec<_>>());
    Ok(())
}

/// A burst of dry runs is judged under the budget of the boundary as calls are: the first
/// passes, the next ones wait in `deferred` for the next boundaries, however long their plans.
#[test]
fn dry_runs_keep_the_budget_of_the_boundary() -> Outcome {
    let registry = registry_with(&settings(), host(true), |_| Ok(()))?;
    let mut track = Track::open(&registry, TrackId::MAIN)?;
    // A budget the first call spends: each further one waits.
    track.budget = crate::settings::BoundaryBudget {
        budget_permille: 1,
        ..crate::settings::BoundaryBudget::with_defaults(1)
    };
    let mut source = interface();
    let burst = 4_u32;
    for value in 0..burst {
        let args = format!("{{\"value\":{value}}}");
        let request = CallRequest::json("demo.set", &args).dry_run();
        let CallTicket::Queued(_) = registry.call(&mut source, request) else {
            return Err("a dry run is queued for the boundary".into());
        };
    }
    let report = track.step(&registry);
    assert_eq!(report.applied, 1, "{report:?}");
    assert_eq!(report.deferred_by_budget, burst - 1, "{report:?}");
    Ok(())
}

/// Fixed (test): the arguments that name the document of test `open_document` opens.
const DOCUMENT: &str = r#"{"document":"0v1"}"#;

/// Fixed (test): the objects of the long edit and of the long undo of the tests of the deadline,
/// more than a budget of a few reads of the clock lets through.
const OBJECTS: i64 = 100;

/// Goes over the objects until `past` says the budget is spent: how many it did.
fn objects_done(past: impl Fn() -> bool) -> i64 {
    (0..OBJECTS)
        .take_while(|_| !past())
        .fold(0, |done, _| done + 1)
}

/// The document the arguments of an edit name.
fn document_named(raw: &dyn t3dd_reflect::Reflect) -> Result<crate::ids::DocumentId, CommandError> {
    let named = &value_as::<EditArgs>(raw)
        .ok_or_else(crate::gate::internal)?
        .document;
    crate::ids::DocumentId::parse(named).map_err(|_| crate::history::unknown_document())
}

/// Writes `value` in the document the arguments `raw` name, a revision later.
fn write_in_document(
    raw: &dyn t3dd_reflect::Reflect,
    ctx: &mut EditCtx<'_>,
    value: impl FnOnce(i64) -> i64,
) -> HandlerResult {
    let document = document_named(raw)?;
    ctx.with_module_state::<OpenDocuments, _>(|documents| {
        let written = test_document(
            documents
                .get_mut(document)
                .ok_or_else(crate::history::unknown_document)?,
        )?;
        written.value = value(written.value);
        written.revision += 1;
        Ok(Applied::Done)
    })?
}

/// Edits objects until the deadline, and writes in its document how many it did.
fn long_edit(
    raw: &dyn t3dd_reflect::Reflect,
    out: &mut dyn t3dd_reflect::Reflect,
    ctx: &mut EditCtx<'_>,
) -> HandlerResult {
    let done = objects_done(|| ctx.past_deadline());
    value_as_mut::<ValueResult>(out)
        .ok_or_else(crate::gate::internal)?
        .value = done;
    write_in_document(raw, ctx, |_| done)
}

/// Fixed (test): the runs of the edit that asks to run again, though it says it ends at one
/// boundary.
const AGAIN_RUNS: i64 = 3;

/// Adds one to its document and counts its runs in its result, then asks to run again at the
/// next boundary until it ran `AGAIN_RUNS` times, though it says it ends at one.
fn again_edit(
    raw: &dyn t3dd_reflect::Reflect,
    out: &mut dyn t3dd_reflect::Reflect,
    ctx: &mut EditCtx<'_>,
) -> HandlerResult {
    let runs = &mut value_as_mut::<ValueResult>(out)
        .ok_or_else(crate::gate::internal)?
        .value;
    *runs += 1;
    let more = *runs < AGAIN_RUNS;
    let applied = write_in_document(raw, ctx, |value| value + 1)?;
    if more {
        ctx.again();
    }
    Ok(applied)
}

/// Adds one to its document, then asks to run again, for ever, though it says it ends at one
/// boundary.
fn forever_edit(
    raw: &dyn t3dd_reflect::Reflect,
    _out: &mut dyn t3dd_reflect::Reflect,
    ctx: &mut EditCtx<'_>,
) -> HandlerResult {
    let applied = write_in_document(raw, ctx, |value| value + 1)?;
    ctx.again();
    Ok(applied)
}

/// An edit of a document under the name `name`, by `handler`.
const fn edit_of_document(name: &'static str, handler: crate::decl::EditFn) -> CommandDecl {
    CommandDecl::new(
        name,
        "Edit the document of test.",
        desc!(EditArgs),
        desc!(ValueResult),
        Entry::Edit(handler),
    )
    .plan(plan)
    .undo(crate::decl::UndoKind::Step)
    .examples(&[Example {
        args: DOCUMENT,
        result: None,
    }])
}

/// The long edit, said to take several boundaries.
static LONG_EDIT: CommandDecl =
    edit_of_document("demo.long.set_many_objects", long_edit).takes_several_boundaries(true);

/// The same edit, said to end at one boundary all the same.
static UNSAID_LONG_EDIT: CommandDecl =
    edit_of_document("demo.unsaid.set", long_edit).takes_several_boundaries(false);

/// An edit said to end at one boundary that asks to run again all the same.
static UNSAID_AGAIN_EDIT: CommandDecl =
    edit_of_document("demo.again.set", again_edit).takes_several_boundaries(false);

/// An edit said to end at one boundary that asks to run again for ever.
static UNSAID_FOREVER_EDIT: CommandDecl =
    edit_of_document("demo.forever.set", forever_edit).takes_several_boundaries(false);

/// An edit whose undo fails.
static STUCK_EDIT: CommandDecl =
    edit_of_document("demo.stuck.set", stuck_edit).takes_several_boundaries(false);

/// An edit whose step announces the KiB it is given.
static WEIGHTED_EDIT: CommandDecl =
    edit_of_document("demo.weighted.set", weighted_edit).takes_several_boundaries(false);

/// The same edit, whose handler panics once its step is recorded.
static BROKEN_EDIT: CommandDecl =
    edit_of_document("demo.broken.set", broken_edit).takes_several_boundaries(false);

static LONG_SET_OF: CommandSet = CommandSet {
    module: Some(ModuleName("demo")),
    commands: &[
        &LONG_EDIT,
        &UNSAID_LONG_EDIT,
        &UNSAID_AGAIN_EDIT,
        &UNSAID_FOREVER_EDIT,
        &STUCK_EDIT,
        &WEIGHTED_EDIT,
        &BROKEN_EDIT,
    ],
    topics: &[],
};

/// A step of many objects, whose undo leaves in the document how many it did.
struct LongStep;

impl crate::history::UndoEntry for LongStep {
    fn label(&self) -> &'static str {
        "demo.long.set_many_objects"
    }
    fn bytes(&self) -> usize {
        0
    }
    fn keys(&self) -> &[crate::history::ChangeKey] {
        &[]
    }
    fn takes_several_boundaries(&self) -> bool {
        true
    }
    fn revert(
        &self,
        target: &mut dyn crate::history::DocumentAccess,
        ctx: &mut crate::history::UndoCtx<'_>,
    ) -> Result<crate::history::UndoProgress, CommandError> {
        test_document(target)?.value = objects_done(|| ctx.past_deadline());
        Ok(crate::history::UndoProgress::Done)
    }
    fn reapply(
        &self,
        target: &mut dyn crate::history::DocumentAccess,
        ctx: &mut crate::history::UndoCtx<'_>,
    ) -> Result<crate::history::UndoProgress, CommandError> {
        self.revert(target, ctx)
    }
    fn absorb(&mut self, _next: &dyn crate::history::UndoEntry) -> bool {
        false
    }
    fn as_any(&self) -> &dyn core::any::Any {
        self
    }
}

/// Fixed (test): why the undo of `StuckStep` fails.
const STUCK: &str = "the undo is stuck";

/// Adds one to its document, in a step whose undo fails.
fn stuck_edit(
    raw: &dyn t3dd_reflect::Reflect,
    _out: &mut dyn t3dd_reflect::Reflect,
    ctx: &mut EditCtx<'_>,
) -> HandlerResult {
    let applied = write_in_document(raw, ctx, |value| value + 1)?;
    ctx.record_step(document_named(raw)?, Box::new(StuckStep))?;
    Ok(applied)
}

/// A step whose undo and redo fail.
struct StuckStep;

impl crate::history::UndoEntry for StuckStep {
    fn label(&self) -> &'static str {
        "demo.stuck.set"
    }
    fn bytes(&self) -> usize {
        0
    }
    fn keys(&self) -> &[crate::history::ChangeKey] {
        &[]
    }
    fn takes_several_boundaries(&self) -> bool {
        false
    }
    fn revert(
        &self,
        _target: &mut dyn crate::history::DocumentAccess,
        _ctx: &mut crate::history::UndoCtx<'_>,
    ) -> Result<crate::history::UndoProgress, CommandError> {
        Err(crate::error::built(codes::STEP_FAILED, STUCK.to_owned()))
    }
    fn reapply(
        &self,
        target: &mut dyn crate::history::DocumentAccess,
        ctx: &mut crate::history::UndoCtx<'_>,
    ) -> Result<crate::history::UndoProgress, CommandError> {
        self.revert(target, ctx)
    }
    fn absorb(&mut self, _next: &dyn crate::history::UndoEntry) -> bool {
        false
    }
    fn as_any(&self) -> &dyn core::any::Any {
        self
    }
}

/// An atomic batch whose rollback stops at a document it cannot put back says the step of the
/// batch at fault and why, why the rollback stopped, and each document it leaves with steps of
/// the batch: the one that failed and those after it, never one put back; then to undo them by
/// hand. Faults caught: the documents left not named, so that a person does not know what to undo;
/// the step at fault not said.
#[test]
fn a_batch_not_put_back_whole_names_its_step_and_the_documents_left() -> Outcome {
    let registry = registry_with(&settings(), host(true), |builder| {
        builder.add_set(&LONG_SET_OF).map(|_| ())
    })?;
    let mut track = Track::open(&registry, TrackId::MAIN)?;
    let documents: Vec<crate::ids::DocumentId> = (0..3)
        .map(|index| crate::ids::DocumentId::from_raw(t3dd_base::test_support::handle_at(index)))
        .collect();
    for document in &documents {
        let open = track.world.resource::<OpenDocuments>().ok_or("documents")?;
        open.open(
            *document,
            Box::new(TestDocument {
                value: 0,
                revision: 0,
            }),
        );
    }
    let [first, stuck, last] = documents[..] else {
        return Err("three documents".into());
    };
    let set = |document: &str| {
        format!(r#"{{"name":"demo.set_value","args":{{"document":"{document}","value":5}}}}"#)
    };
    let steps = format!(
        r#"{{"atomic":true,"steps":[{},{{"name":"demo.stuck.set","args":{{"document":"{stuck}"}}}},{},{}]}}"#,
        set(&first.to_string()),
        set(&last.to_string()),
        // A document that is not open: the step at fault.
        set("9v9"),
    );
    let request = CallRequest::json(crate::RUN_BATCH, &steps);
    let answer = call_on_track(&registry, &mut track, &mut interface(), request)?;
    assert_eq!(answer.status, Status::Failed, "{answer:?}");
    let said = answer.error_text().ok_or("a reason")?;
    assert!(
        said.starts_with("step 3: ") && said.contains("no open document of that handle"),
        "the step at fault and why: {said}"
    );
    assert!(said.contains(STUCK), "why the rollback stopped: {said}");
    let (_, left) = said
        .split_once("steps of the batch still applied:")
        .ok_or_else(|| format!("the documents left: {said}"))?;
    for document in [stuck, last] {
        assert!(
            left.contains(&format!("document {document} down to step 1")),
            "{document} is left: {said}"
        );
    }
    assert!(
        !said.contains(&format!("document {first}")),
        "{first} is put back: {said}"
    );
    // What it says is what the documents hold.
    let open = track.world.resource::<OpenDocuments>().ok_or("documents")?;
    for (document, value) in [(first, 0), (stuck, 1), (last, 5)] {
        let access = open.get_mut(document).ok_or("the document")?;
        assert_eq!(test_document(access)?.value, value, "{document}");
    }
    Ok(())
}

/// Adds one to its document, in a step of its own that announces as many KiB as the value given.
fn weighted_edit(
    raw: &dyn t3dd_reflect::Reflect,
    _out: &mut dyn t3dd_reflect::Reflect,
    ctx: &mut EditCtx<'_>,
) -> HandlerResult {
    let applied = write_in_document(raw, ctx, |value| value + 1)?;
    let args = value_as::<EditArgs>(raw).ok_or_else(crate::gate::internal)?;
    let kib = usize::try_from(args.value).map_err(|_| crate::gate::internal())?;
    let bytes = kib * 1024;
    ctx.record_step(document_named(raw)?, Box::new(WeightedStep { bytes }))?;
    Ok(applied)
}

/// Records its step as `weighted_edit` does, then panics.
fn broken_edit(
    raw: &dyn t3dd_reflect::Reflect,
    out: &mut dyn t3dd_reflect::Reflect,
    ctx: &mut EditCtx<'_>,
) -> HandlerResult {
    weighted_edit(raw, out, ctx)?;
    panic!("a handler of the test panics")
}

/// A step that added one to its document, `bytes` announced; it absorbs no other.
struct WeightedStep {
    bytes: usize,
}

impl crate::history::UndoEntry for WeightedStep {
    fn label(&self) -> &'static str {
        "demo.weighted.set"
    }
    fn bytes(&self) -> usize {
        self.bytes
    }
    fn keys(&self) -> &[crate::history::ChangeKey] {
        &[]
    }
    fn takes_several_boundaries(&self) -> bool {
        false
    }
    fn revert(
        &self,
        target: &mut dyn crate::history::DocumentAccess,
        _ctx: &mut crate::history::UndoCtx<'_>,
    ) -> Result<crate::history::UndoProgress, CommandError> {
        test_document(target)?.value -= 1;
        Ok(crate::history::UndoProgress::Done)
    }
    fn reapply(
        &self,
        target: &mut dyn crate::history::DocumentAccess,
        _ctx: &mut crate::history::UndoCtx<'_>,
    ) -> Result<crate::history::UndoProgress, CommandError> {
        test_document(target)?.value += 1;
        Ok(crate::history::UndoProgress::Done)
    }
    fn absorb(&mut self, _next: &dyn crate::history::UndoEntry) -> bool {
        false
    }
    fn as_any(&self) -> &dyn core::any::Any {
        self
    }
}

/// Fixed (test): the most steps the history keeps in the tests of a batch past its bounds.
const FEW_STEPS: u32 = 2;

/// What a batch past the bounds of the history left.
struct PastBounds {
    answer: Box<Envelope>,
    /// The value of the document.
    value: i64,
    /// The numbers of the steps its history holds.
    held: Vec<u64>,
    /// How many steps each `history.trimmed` said left.
    left: Vec<u64>,
}

/// A document at `FEW_STEPS`, its history full; then a batch all or nothing of one step per
/// weight of `weights`, in KiB, and of a step at fault when `fails`.
fn batch_past_the_bounds(weights: &[u64], fails: bool) -> Outcome<PastBounds> {
    let mut values = settings();
    values.history_max_steps = FEW_STEPS;
    values.history_max_bytes = crate::settings::bounds::HISTORY_MAX_BYTES_LEAST;
    let registry = registry_with(&values, host(true), |builder| {
        builder.add_set(&LONG_SET_OF).map(|_| ())
    })?;
    let mut track = Track::open(&registry, TrackId::MAIN)?;
    let document = open_document(&mut track)?;
    let set = |document: &str, kib: u64| {
        format!(
            r#"{{"name":"demo.weighted.set","args":{{"document":"{document}","value":{kib}}}}}"#
        )
    };
    // One caller: each of its calls has its own number, which the rollback knows it by.
    let mut source = interface();
    for _ in 0..FEW_STEPS {
        let args = format!(r#"{{"document":"{document}","value":1}}"#);
        let request = CallRequest::json("demo.weighted.set", &args);
        let done = call_on_track(&registry, &mut track, &mut source, request)?;
        assert_eq!(done.status, Status::Done, "{done:?}");
    }
    let topic = registry.topic("history.trimmed").ok_or("a topic")?;
    registry
        .subscribe(crate::ids::SourceId::live(1), &[topic])
        .ok_or("subscribed")?;
    let mut sorter = registry.event_sorter().ok_or("a sorter")?;
    let mut steps: Vec<String> = weights
        .iter()
        .map(|kib| set(&document.to_string(), *kib))
        .collect();
    if fails {
        // A document that is not open: the step at fault.
        steps.push(set("9v9", 1));
    }
    let batch = format!(r#"{{"atomic":true,"steps":[{}]}}"#, steps.join(","));
    let request = CallRequest::json(crate::RUN_BATCH, &batch);
    let answer = call_on_track(&registry, &mut track, &mut source, request)?;
    let open = track.world.resource::<OpenDocuments>().ok_or("documents")?;
    let value = test_document(open.get_mut(document).ok_or("the document")?)?.value;
    let (held, _) = track.history.steps(document).ok_or("a history")?;
    let held = held.iter().map(|step| step.number.0).collect();
    registry.sort_events(&mut sorter);
    let left = registry
        .read_events(&[topic], 0, 16)
        .events
        .iter()
        .map(|event| event.payload[1])
        .collect();
    Ok(PastBounds {
        answer,
        value,
        held,
        left,
    })
}

/// A batch all or nothing of more steps than the history keeps, whose last step fails, is put
/// back whole, and the steps before it are all still there: nothing leaves the history while the
/// batch runs. Fault seen failing: its first steps left under `history.max_steps`, so the
/// rollback left their values in the document and answered as if all were back.
#[test]
fn a_batch_past_the_bound_of_steps_is_put_back_whole() -> Outcome {
    let PastBounds {
        answer,
        value,
        held,
        left,
    } = batch_past_the_bounds(&[1; 5], true)?;
    assert_eq!(answer.status, Status::Failed, "{answer:?}");
    let said = answer.error_text().ok_or("a reason")?;
    assert!(said.starts_with("step 5: "), "the step at fault: {said}");
    assert_eq!(value, 2, "every step of the batch is undone: {said}");
    assert_eq!(held, [1, 2], "the steps before the batch stay");
    assert!(left.is_empty(), "nothing left: {left:?}");
    Ok(())
}

/// A batch all or nothing that ends well brings its history back under its bound, and says once
/// what left. Faults it would catch: the steps kept for the rollback never let go; their leaving
/// not said.
#[test]
fn a_batch_past_the_bound_of_steps_is_trimmed_at_its_end() -> Outcome {
    let PastBounds {
        answer,
        value,
        held,
        left,
    } = batch_past_the_bounds(&[1; 5], false)?;
    assert_eq!(answer.status, Status::Done, "{answer:?}");
    assert_eq!(value, 7);
    assert_eq!(held, [6, 7], "the newest steps stay");
    assert_eq!(left, [5], "said once, with every step that left");
    Ok(())
}

/// The steps of a batch all or nothing pass `history.max_bytes` in one document: the memory stays
/// bounded, so the batch fails at the step that passes it, is put back whole, and names the
/// setting. A step heavier than the bound by itself is kept alone, as out of a batch. Faults seen
/// failing: the first steps left under the bound, and the batch done; it would also catch the
/// step that passes the bound left in the document.
#[test]
fn a_batch_past_the_bound_of_bytes_fails_and_is_put_back_whole() -> Outcome {
    let bound = crate::settings::bounds::HISTORY_MAX_BYTES_LEAST / 1024;
    let PastBounds {
        answer,
        value,
        held,
        left,
    } = batch_past_the_bounds(&[bound / 2, bound / 2, 1, 1], false)?;
    assert_eq!(answer.status, Status::Failed, "{answer:?}");
    assert_eq!(answer.error_code(), Some(codes::LIMIT_EXCEEDED));
    let said = answer.error_text().ok_or("a reason")?;
    assert!(
        said.starts_with("step 2: ") && said.contains("history.max_bytes"),
        "the step that passes the bound, and the setting: {said}"
    );
    assert_eq!(value, 2, "every step of the batch is undone: {said}");
    assert_eq!(held, [1, 2], "the steps before the batch stay");
    assert!(left.is_empty(), "nothing left: {left:?}");
    let PastBounds {
        answer,
        value,
        held,
        ..
    } = batch_past_the_bounds(&[bound + 1], false)?;
    assert_eq!(answer.status, Status::Done, "{answer:?}");
    assert_eq!(value, 3);
    assert_eq!(held, [3], "a step heavier than the bound is kept alone");
    Ok(())
}

/// A batch all or nothing whose handler panicked past `history.max_bytes` leaves nothing to the
/// next batch, not all or nothing: that one ends well, and the next step recorded brings the
/// history back under its bound. Fault caught: the next batch judged by the bytes of the one that
/// panicked, so refused though it edits another document.
#[test]
fn a_batch_that_panicked_does_not_fail_the_next_one() -> Outcome {
    let mut values = settings();
    values.history_max_bytes = crate::settings::bounds::HISTORY_MAX_BYTES_LEAST;
    let registry = registry_with(&values, host(true), |builder| {
        builder.add_set(&LONG_SET_OF).map(|_| ())
    })?;
    let mut track = Track::open(&registry, TrackId::MAIN)?;
    let document = open_document(&mut track)?;
    let mut source = interface();
    let half = values.history_max_bytes / 1024 / 2;
    let set = |name: &str, kib: u64| {
        format!(r#"{{"name":"{name}","args":{{"document":"{document}","value":{kib}}}}}"#)
    };
    let steps = [
        set("demo.weighted.set", half),
        set("demo.broken.set", half + 1),
    ];
    let batch = format!(r#"{{"atomic":true,"steps":[{}]}}"#, steps.join(","));
    let played = std::panic::catch_unwind(core::panic::AssertUnwindSafe(|| {
        let request = CallRequest::json(crate::RUN_BATCH, &batch);
        call_on_track(&registry, &mut track, &mut source, request)
    }));
    assert!(played.is_err(), "the handler panics");
    let other = open_document_at(&mut track, 1)?;
    let batch = format!(
        r#"{{"steps":[{{"name":"demo.weighted.set","args":{{"document":"{other}","value":1}}}}]}}"#
    );
    let request = CallRequest::json(crate::RUN_BATCH, &batch);
    let next = call_on_track(&registry, &mut track, &mut source, request)?;
    assert_eq!(next.status, Status::Done, "{next:?}");
    assert_eq!(next.result_text("status"), Some("done"), "{next:?}");
    let args = format!(r#"{{"document":"{document}","value":1}}"#);
    let request = CallRequest::json("demo.weighted.set", &args);
    let done = call_on_track(&registry, &mut track, &mut source, request)?;
    assert_eq!(done.status, Status::Done, "{done:?}");
    let (held, _) = track.history.steps(document).ok_or("a history")?;
    let held: Vec<u64> = held.iter().map(|step| step.number.0).collect();
    assert_eq!(held, [2, 3], "back under the bound");
    Ok(())
}

/// Plays `call` on a track at a budget of a few reads of the clock, each read a step later, then
/// without a budget: what `done` reads after each. The objects done, stopped by the deadline when
/// `stops`, then all of them.
fn assert_stops_at_the_deadline(
    call: (&str, &str),
    stops: bool,
    mut done: impl FnMut(&mut Track, &Envelope) -> Outcome<i64>,
) -> Outcome {
    let registry = registry_with(&settings(), host(true), |builder| {
        builder.add_set(&LONG_SET_OF).map(|_| ())
    })?;
    let mut track = Track::open(&registry, TrackId::MAIN)?;
    let document = open_document(&mut track)?;
    let step = crate::boundary::BOUNDARY_CLOCK_TEST_STEP_NS;
    let unlimited = track.budget;
    let limited = BoundaryBudget {
        budget_permille: 1000,
        step_ns: step * 10,
        ..unlimited
    };
    registry
        .boundary_clock_advance
        .store(step, core::sync::atomic::Ordering::Relaxed);
    for (budget, all) in [(limited, false), (unlimited, true)] {
        track.budget = budget;
        track.history.record(
            &crate::tests::history::scope(1, crate::ids::StepGroup::Call),
            document,
            Box::new(LongStep),
        )?;
        if call.0 == "history.redo" {
            let documents = track.world.resource::<OpenDocuments>().ok_or("documents")?;
            let call = crate::history::UndoCall::at(TickIndex(0));
            track
                .history
                .undo(document, crate::history::UndoRequest::Last, documents, call)?;
        }
        let request = CallRequest::json(call.0, call.1);
        let answer = call_on_track(&registry, &mut track, &mut interface(), request)?;
        assert_eq!(answer.status, Status::Done, "{answer:?}");
        let done = done(&mut track, &answer)?;
        if all || !stops {
            assert_eq!(done, OBJECTS, "no deadline");
        } else {
            assert!(
                (1..OBJECTS).contains(&done),
                "{done} objects, then it stops"
            );
        }
    }
    Ok(())
}

/// An edit reads that the budget of its boundary is spent; without a budget, never. A step of a
/// batch, which ends at the boundary of the batch, never reads it: an edit said to end at one
/// boundary that reads it all the same runs to its end. Faults caught: the deadline not handed to
/// the call; handed to a step of a batch, which would stop halfway, then be refused for going on,
/// its effect left.
#[test]
fn edit_reads_the_deadline_of_its_boundary() -> Outcome {
    assert_stops_at_the_deadline(
        ("demo.long.set_many_objects", DOCUMENT),
        true,
        |_, answer| Ok(answer.result_as::<ValueResult>().ok_or("a result")?.value),
    )?;
    let steps = format!(r#"{{"steps":[{{"name":"demo.unsaid.set","args":{DOCUMENT}}}]}}"#);
    assert_stops_at_the_deadline(("command.run_batch", &steps), false, |_, answer| {
        let result = answer
            .result_as::<crate::batch::BatchResult>()
            .ok_or("a result")?;
        let step = &result.steps[0].result;
        Ok(serde_json::from_str::<serde_json::Value>(step)?["value"]
            .as_i64()
            .ok_or("a value")?)
    })
}

/// An undo and a redo read that the budget of their boundary is spent; without a budget, never.
/// Fault caught: the deadline not handed to the entry.
#[test]
fn undo_reads_the_deadline_of_its_boundary() -> Outcome {
    for name in ["history.undo", "history.redo"] {
        assert_stops_at_the_deadline((name, r#"{"document":"0v1"}"#), true, |track, _| {
            let documents = track.world.resource::<OpenDocuments>().ok_or("documents")?;
            let document = crate::ids::DocumentId::from_raw(t3dd_base::test_support::handle_at(0));
            let access = documents.get_mut(document).ok_or("the document")?;
            Ok(test_document(access)?.value)
        })?;
    }
    Ok(())
}

/// A batch refuses an edit said to take several boundaries before any effect, all or nothing or
/// not, and says to call it alone, its long name whole; a short edit stays a step of the same
/// batch, and an atomic batch is refused before its first step. Faults caught: the long edit run
/// in the boundary of the batch, to its end or stopped halfway, its writes left in the document;
/// its name cut in the answer; the steps of an atomic batch applied, then undone.
#[test]
fn a_batch_refuses_a_long_edit_before_any_effect() -> Outcome {
    let registry = registry_with(&settings(), host(true), |builder| {
        builder.add_set(&LONG_SET_OF).map(|_| ())
    })?;
    let mut track = Track::open(&registry, TrackId::MAIN)?;
    let document = open_document(&mut track)?;
    let mut source = interface();
    // The value and the revision of the document.
    let read = |track: &mut Track| -> Outcome<(i64, crate::ids::Revision)> {
        let documents = track.world.resource::<OpenDocuments>().ok_or("documents")?;
        let access = documents.get_mut(document).ok_or("the document")?;
        let revision = access.revision();
        Ok((test_document(access)?.value, revision))
    };
    let long = format!(r#"{{"name":"demo.long.set_many_objects","args":{DOCUMENT}}}"#);
    let short = |value: i64| {
        format!(r#"{{"name":"demo.set_value","args":{{"document":"{document}","value":{value}}}}}"#)
    };
    let (_, first) = read(&mut track)?;
    let steps = format!(r#"{{"steps":[{},{long}]}}"#, short(3));
    let request = CallRequest::json(crate::RUN_BATCH, &steps);
    let answer = call_on_track(&registry, &mut track, &mut source, request)?;
    let result = answer
        .result_as::<crate::batch::BatchResult>()
        .ok_or("a result")?;
    assert_eq!(result.status, "partial", "{result:?}");
    assert_eq!(result.steps[0].status, "done", "{result:?}");
    assert_eq!(result.steps[1].status, "failed", "{result:?}");
    assert_eq!(
        result.steps[1].message,
        crate::envelope::message_text(&crate::batch::too_long_in_batch(
            "demo.long.set_many_objects",
            "demo.long.set_many_objects"
        )),
        "the one text of the refusal, the long name whole"
    );
    let (value, before) = read(&mut track)?;
    assert_eq!(
        value, 3,
        "the short edit is a step, the long one wrote nothing"
    );
    assert_eq!(
        before,
        crate::ids::Revision(first.0 + 1),
        "the revision of the short step alone"
    );
    let steps = format!(r#"{{"atomic":true,"steps":[{},{long}]}}"#, short(4));
    let request = CallRequest::json(crate::RUN_BATCH, &steps);
    let answer = call_on_track(&registry, &mut track, &mut source, request)?;
    assert_eq!(answer.status, Status::Failed, "{answer:?}");
    let said = answer.error_text().ok_or("a reason")?;
    assert!(
        said.contains("call demo.long.set_many_objects alone, out of the batch"),
        "{said}"
    );
    assert_eq!(
        read(&mut track)?,
        (3, before),
        "all or nothing, refused before the first step"
    );
    Ok(())
}

/// An edit said to end at one boundary that asks to run again all the same, as a step of a batch:
/// the step runs again at once, in the boundary of the batch, on the result of the run before; one
/// that asks for ever stops after `history.max_slices` runs. A debug build then says the
/// declaration false, with the runs asked. The answer of the step is that of `run_while_asked`
/// (`a_step_runs_again_while_asked_up_to_its_bound`): a debug build never gives it here. Faults
/// caught: the runs after the first lost; a result started over at each run; a loop with no end; a
/// false declaration not said. Only a debug build says it, so the test runs only there.
#[cfg(debug_assertions)]
#[test]
fn a_short_edit_that_asks_again_ends_in_its_batch() -> Outcome {
    let most = crate::settings::bounds::HISTORY_MAX_SLICES_LEAST;
    for (name, runs, asked) in [
        ("demo.again.set", AGAIN_RUNS, AGAIN_RUNS - 1),
        ("demo.forever.set", i64::from(most), i64::from(most)),
    ] {
        let (value, said) = asks_again_in_a_batch(name, most)?;
        assert_eq!(value, runs, "{name}: every run, in the call of the batch");
        assert_eq!(
            said,
            format!(
                "{name} says takes_several_boundaries = false, yet asked to run again {asked} times in a step of a batch"
            )
        );
    }
    Ok(())
}

/// Plays `name` as the one step of a batch on a track of its own, at `history.max_slices` `most`,
/// in a debug build: the value of its document after, and what the build says of its false
/// declaration.
#[cfg(debug_assertions)]
fn asks_again_in_a_batch(name: &str, most: u32) -> Outcome<(i64, String)> {
    let values = crate::settings::CommandSettingsValues {
        history_max_slices: most,
        ..settings()
    };
    let registry = registry_with(&values, host(true), |builder| {
        builder.add_set(&LONG_SET_OF).map(|_| ())
    })?;
    let mut track = Track::open(&registry, TrackId::MAIN)?;
    let document = open_document(&mut track)?;
    let steps = format!(r#"{{"steps":[{{"name":"{name}","args":{DOCUMENT}}}]}}"#);
    let request = CallRequest::json(crate::RUN_BATCH, &steps);
    let played = std::panic::catch_unwind(core::panic::AssertUnwindSafe(|| {
        call_on_track(&registry, &mut track, &mut interface(), request)
    }));
    let panic = played
        .err()
        .ok_or("a debug build says the declaration false")?;
    let said = panic.downcast_ref::<String>().cloned().ok_or("a message")?;
    let documents = track.world.resource::<OpenDocuments>().ok_or("documents")?;
    let access = documents.get_mut(document).ok_or("the document")?;
    Ok((test_document(access)?.value, said))
}

/// The loop of a step of a batch over an edit that asks to run again: run again as long as it
/// asks, its last outcome given; past the bound, failed (`history.step_failed`) after `most` runs;
/// an error never run again; the bound read only when asked. Faults caught: a run asked lost; a
/// run past the bound, or one short of it; an error run again; the step failed in another code.
#[test]
fn a_step_runs_again_while_asked_up_to_its_bound() -> Outcome {
    let most: u32 = 5;
    for (asks, ran, failed) in [(0, 1, false), (2, 3, false), (u32::MAX, most, true)] {
        let (mut calls, read) = (0_u32, core::cell::Cell::new(false));
        let (outcome, runs) = crate::batch::run_while_asked(
            || {
                calls += 1;
                (Ok(crate::decl::Applied::Done), calls <= asks)
            },
            || {
                read.set(true);
                most
            },
            crate::history::StepPlace::Batch,
        );
        assert_eq!(calls, ran, "{asks} asked");
        assert_eq!(runs, ran - u32::from(!failed), "{asks} asked");
        assert_eq!(read.get(), asks > 0, "{asks} asked");
        match outcome {
            Err(error) if failed => assert_eq!(error.code(), codes::STEP_FAILED),
            Ok(applied) if !failed => assert_eq!(applied, crate::decl::Applied::Done),
            other => return Err(format!("{asks} asked: {other:?}").into()),
        }
    }
    let mut calls = 0_u32;
    let (outcome, runs) = crate::batch::run_while_asked(
        || {
            calls += 1;
            (Err(crate::gate::internal()), true)
        },
        || most,
        crate::history::StepPlace::Batch,
    );
    assert_eq!((calls, runs), (1, 0), "an error ends the step");
    assert!(outcome.is_err());
    Ok(())
}
