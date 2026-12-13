//! A local source that receives its answers apart (docs/design/commandes.md, amendment 82 part
//! B, points 7 to 13): the places of its answers taken at the gate, its queue reached by the
//! number of the source, its events, its counts in `command.status`.

use std::sync::Arc;
use std::sync::atomic::{AtomicU32, AtomicUsize, Ordering};

use t3dd_base::test_support::Outcome;

use super::endpoint_waits::CountedWakes;
use super::global_service::{CountingWaker, count_service_wakes, queued, wakes_of};
use super::*;
use crate::codes;
use crate::decl::{Ending, EndingAnswer, EndingDecl, TopicDecl};
use crate::endpoint::{Grants, LocalSource};
use crate::envelope::Status;
use crate::events::EventRecord;
use crate::gate::{CallRequest, CallTicket};
use crate::ids::{AuthorKind, CallOrigin, InvocationId, SourceId};
use crate::settings::{CommandSettingsChanged, names};

// --- A command whose end may be an event --------------------------------------------------------

/// The places of answers its source held while the handler of `gi.ender` ran.
static PLACES_SEEN: AtomicU32 = AtomicU32::new(0);

/// How the end of `gi.ender` is read: never noted, so never asked.
struct NoEnd;

impl EndingAnswer for NoEnd {
    fn answered(&self, _registry: &Registry, _ending: &Ending) -> bool {
        false
    }

    fn answer(
        &self,
        _registry: &Registry,
        _ending: &Ending,
        _event: Option<&EventRecord>,
        _result: &mut dyn Reflect,
    ) -> HandlerResult {
        Ok(Applied::Done)
    }

    fn ended(&self, _registry: &Registry, _ending: &Ending) {}
}

static NO_END: NoEnd = NoEnd;

static GI_ENDING: EndingDecl = EndingDecl {
    done: "gi.ender.done",
    failed: None,
    answer: &NO_END,
    after_pending: "gi.ender.get_outcome",
};

/// Answers at once, after it read the places of answers its own source holds.
fn gi_ender(_raw: &dyn Reflect, _out: &mut dyn Reflect, ctx: &mut ControlCtx<'_>) -> HandlerResult {
    let registry = ctx.registry();
    let held = registry
        .local_place_of(ctx.site().invocation().source)
        .map_or(0, crate::registry::LocalPlace::held);
    PLACES_SEEN.store(held, Ordering::Release);
    Ok(Applied::Done)
}

/// The arguments of `gi.ender.get_outcome`.
#[crate::command_args]
#[reflect(name = "gi.ender_outcome_args", default)]
#[derive(Clone, Debug, Default, PartialEq)]
pub struct EnderOutcomeArgs {
    /// The number of the invocation.
    pub invocation: u64,
}

fn gi_ender_outcome(
    _raw: &dyn Reflect,
    _out: &mut dyn Reflect,
    _ctx: &mut ObserveCtx<'_>,
) -> HandlerResult {
    Ok(Applied::Done)
}

static GI_ENDER: CommandDecl = CommandDecl::new(
    "gi.ender.run",
    "Answer at once, though its end may be an event.",
    desc!(crate::commands::NoArgs),
    desc!(crate::commands::NoResult),
    Entry::Control(gi_ender),
)
.phase(Phase::Immediate)
.global()
.examples(&[Example {
    args: "{}",
    result: None,
}])
.plan(plan)
.ending(&GI_ENDING);

static GI_ENDER_OUTCOME: CommandDecl = CommandDecl::new(
    "gi.ender.get_outcome",
    "Read the outcome of a run of test again.",
    desc!(EnderOutcomeArgs),
    desc!(crate::commands::NoResult),
    Entry::Observe(gi_ender_outcome),
)
.phase(Phase::Immediate)
.examples(&[Example {
    args: "{\"invocation\":\"1\"}",
    result: None,
}]);

static GI_ENDER_DONE: TopicDecl = TopicDecl {
    name: "gi.ender.done",
    summary: "A run of test is applied.",
    payload: desc!(ValueResult),
};

static LOCAL_B_SET: CommandSet = CommandSet {
    module: Some(ModuleName("gi")),
    commands: &[&GI_SET, &GI_ENDER, &GI_ENDER_OUTCOME],
    topics: &[&GI_ENDER_DONE],
};

// --- The aids of these tests ----------------------------------------------------------------------

/// The settings of these tests, changed by `change`.
pub(super) fn values_with(
    change: impl FnOnce(&mut CommandSettingsValues),
) -> CommandSettingsValues {
    let mut values = settings();
    change(&mut values);
    values
}

/// A registry of the foundation, the module `demo` and the commands of these tests.
fn local_registry(values: &CommandSettingsValues) -> Outcome<Registry> {
    Ok(registry_past_bounds(values, host(true), |builder| {
        builder.add_set(&LOCAL_B_SET).map(|_| ())
    })?)
}

/// A local source of the interface of a person, woken by a count of its wakes.
fn open_local(registry: &Registry) -> Outcome<(LocalSource, Arc<AtomicUsize>)> {
    let wakes = Arc::new(AtomicUsize::new(0));
    let source = registry.open_local_source(
        CallOrigin::Local,
        Grants::interface(),
        (AuthorKind::Person, 0),
        Box::new(CountingWaker(Arc::clone(&wakes))),
    )?;
    Ok((source, wakes))
}

/// The places of answers `source` holds now.
fn places_held(registry: &Registry, source: &LocalSource) -> u32 {
    registry
        .local_place_of(source.id())
        .map_or(u32::MAX, crate::registry::LocalPlace::held)
}

/// Every answer `source` has now.
#[expect(
    clippy::vec_box,
    reason = "the box of a call moves between the queues and tables, never copied nor freed on the frame"
)]
fn answers_of(registry: &Registry, source: &mut LocalSource) -> Vec<Box<Envelope>> {
    core::iter::from_fn(|| source.next_answer(registry)).collect()
}

/// A call of `demo.set` to `value`, queued for the boundary of its track.
fn queued_set(registry: &Registry, source: &mut LocalSource, value: i64) -> Outcome<InvocationId> {
    queued(source.call(
        registry,
        CallRequest::json("demo.set", &format!("{{\"value\":{value}}}")),
    ))
}

/// An answer of no place for the source `source`: what a path that did not reserve would send.
fn unplaced(source: SourceId, seq: u32) -> Box<Envelope> {
    let mut envelope = Box::new(Envelope::new(
        InvocationId { source, seq },
        TrackId::MAIN,
        CallOrigin::Local,
        crate::ids::Author::FIRST_PERSON,
    ));
    envelope.status = Status::Done;
    envelope
}

// --- The tests --------------------------------------------------------------------------------

#[test]
fn a_local_source_gets_its_answers_while_the_link_reads_the_shared_queue() -> Outcome {
    let registry = local_registry(&settings())?;
    let mut track = Track::open(&registry, TrackId::MAIN)?;
    let (mut local, _) = open_local(&registry)?;
    let mut link = linked_agent(7);
    let mut mine = Vec::new();
    for value in 1..=3 {
        mine.push(queued_set(&registry, &mut local, value)?);
    }
    for value in 4..=5 {
        let CallTicket::Queued(_) = registry.call(
            &mut link,
            CallRequest::json("demo.set", &format!("{{\"value\":{value}}}")),
        ) else {
            return Err("the call of the link is queued".into());
        };
    }
    track.step(&registry);
    // The link takes the shared queue: only its own answers are there.
    let shared = drain(&registry);
    assert_eq!(shared.len(), 2);
    assert!(
        shared
            .iter()
            .all(|envelope| envelope.invocation.source == link.id())
    );
    // Each answer of the local source came to it, in order, none lost.
    let answers = answers_of(&registry, &mut local);
    let came: Vec<InvocationId> = answers.iter().map(|envelope| envelope.invocation).collect();
    assert_eq!(came, mine);
    assert!(
        answers
            .iter()
            .all(|envelope| envelope.status == Status::Done)
    );
    assert_eq!(places_held(&registry, &local), 0);
    local.close(&registry)?;
    Ok(())
}

#[test]
fn a_local_source_past_its_answer_places_is_busy() -> Outcome {
    let capacity = crate::settings::bounds::LOCAL_ANSWERS_CAPACITY_LEAST;
    let registry = local_registry(&values_with(|values| {
        values.local_answers_capacity = capacity;
    }))?;
    let mut track = Track::open(&registry, TrackId::MAIN)?;
    let (mut local, _) = open_local(&registry)?;
    for value in 0..i64::from(capacity) {
        queued_set(&registry, &mut local, value)?;
    }
    let inbound = registry.track(TrackId::MAIN).ok_or("the main track")?;
    let deposited = inbound.inbound.len();
    let CallTicket::Ready(refused) =
        local.call(&registry, CallRequest::json("demo.set", "{\"value\":9}"))
    else {
        return Err("the call past the places is refused at once".into());
    };
    assert_eq!(refused.error_code(), Some(codes::BUSY), "{refused:?}");
    assert_eq!(inbound.inbound.len(), deposited, "nothing deposited");
    assert_eq!(places_held(&registry, &local), capacity);
    // A place given back lets another pass.
    track.step(&registry);
    assert!(local.next_answer(&registry).is_some());
    assert_eq!(places_held(&registry, &local), capacity - 1);
    queued_set(&registry, &mut local, 10)?;
    local.close(&registry)?;
    Ok(())
}

#[test]
fn a_refused_deposit_gives_its_places_back() -> Outcome {
    let registry = local_registry(&values_with(least_queues))?;
    let _track = Track::open(&registry, TrackId::MAIN)?;
    let (mut local, _) = open_local(&registry)?;
    let mut link = linked_agent(7);
    // The queue of the track filled by the link.
    while let CallTicket::Queued(_) =
        registry.call(&mut link, CallRequest::json("demo.set", "{\"value\":1}"))
    {}
    let CallTicket::Ready(refused) =
        local.call(&registry, CallRequest::json("demo.set", "{\"value\":2}"))
    else {
        return Err("the deposit is refused".into());
    };
    assert_eq!(refused.error_code(), Some(codes::BUSY), "{refused:?}");
    assert_eq!(places_held(&registry, &local), 0, "the places came back");
    local.close(&registry)?;
    Ok(())
}

#[test]
fn a_joined_call_holds_no_place() -> Outcome {
    let registry = local_registry(&settings())?;
    let mut track = Track::open(&registry, TrackId::MAIN)?;
    let (mut local, _) = open_local(&registry)?;
    local.source.keep_request_keys(8, 1 << 20);
    let request = || CallRequest::json("demo.set", "{\"value\":3}").key("joined-key");
    let CallTicket::Queued(first) = local.call(&registry, request()) else {
        return Err("the first call is queued".into());
    };
    assert_eq!(places_held(&registry, &local), 1);
    let CallTicket::Queued(joined) = local.call(&registry, request()) else {
        return Err("the second call joins the first".into());
    };
    assert_eq!(joined, first);
    assert_eq!(
        places_held(&registry, &local),
        1,
        "the joined call took none"
    );
    track.step(&registry);
    let answers = answers_of(&registry, &mut local);
    assert_eq!(answers.len(), 1);
    assert_eq!(places_held(&registry, &local), 0);
    local.close(&registry)?;
    Ok(())
}

#[test]
fn a_job_end_has_its_place() -> Outcome {
    let registry = local_registry(&settings())?;
    let runner = held_jobs(&registry);
    let (mut local, _) = open_local(&registry)?;
    let CallTicket::Ready(pending) = local.call(&registry, CallRequest::json("demo.run", "{}"))
    else {
        return Err("the job answers `pending` at once".into());
    };
    assert_eq!(pending.status, Status::Pending, "{pending:?}");
    let job = pending.job.ok_or("the job of the call")?;
    // The `pending` given at once gave its place back: the end of the job keeps one.
    assert_eq!(places_held(&registry, &local), 1);
    runner.finish(&registry);
    assert!(drain(&registry).is_empty(), "nothing in the shared queue");
    let ends = answers_of(&registry, &mut local);
    assert_eq!(ends.len(), 1);
    assert_eq!(ends[0].job, Some(job));
    assert_eq!(ends[0].status, Status::Done, "{:?}", ends[0]);
    assert_eq!(
        places_held(&registry, &local),
        0,
        "two places taken, two given back"
    );
    local.close(&registry)?;
    Ok(())
}

#[test]
fn a_local_job_end_is_kept_for_job_status() -> Outcome {
    let registry = local_registry(&settings())?;
    let runner = held_jobs(&registry);
    let endpoint = Arc::new(AtomicU32::new(0));
    assert!(registry.set_waker(Box::new(CountedWakes(Arc::clone(&endpoint)))));
    let (mut local, _) = open_local(&registry)?;
    let pending = local
        .call(&registry, CallRequest::json("demo.run", "{}"))
        .ready()
        .ok_or("at once")?;
    let job = pending.job.ok_or("the job of the call")?;
    // Another source, served by the endpoint, waits for the end of the job.
    let mut other = interface();
    let waiting = registry
        .call(
            &mut other,
            CallRequest::json("job.wait", &format!("{{\"id\":\"{job}\",\"wait_ms\":500}}")),
        )
        .ready()
        .ok_or("now")?;
    assert_eq!(waiting.status, Status::Pending, "{waiting:?}");
    assert_eq!(other.waits.len(), 1, "its wait is registered");
    runner.finish(&registry);
    assert!(
        registry.job_outcome(job).is_none(),
        "kept when its source takes it"
    );
    assert!(registry.service_waits(&mut other).is_empty(), "nothing yet");
    let woken = endpoint.load(Ordering::SeqCst);
    let end = local.next_answer(&registry).ok_or("the end of the job")?;
    assert_eq!(end.job, Some(job));
    assert!(
        registry.job_outcome(job).is_some(),
        "kept for job.status and job.wait"
    );
    assert!(
        endpoint.load(Ordering::SeqCst) > woken,
        "the endpoint is woken for the waits of its sources"
    );
    // The wait of the other source is answered by the end the local source took.
    let answered = registry.service_waits(&mut other);
    assert_eq!(answered.len(), 1, "the wait answered");
    assert!(other.waits.is_empty());
    // And `job.status` reads it.
    let status = registry
        .call(
            &mut other,
            CallRequest::json("job.status", &format!("{{\"id\":\"{job}\"}}")),
        )
        .ready()
        .ok_or("at once")?;
    assert_eq!(status.status, Status::Done, "{status:?}");
    local.close(&registry)?;
    Ok(())
}

#[test]
fn a_refused_or_expired_confirmation_has_its_place() -> Outcome {
    for refused in [true, false] {
        // Refused by a person; or, a confirmation of no time, expired at the first look.
        let registry = local_registry(&values_with(|values| {
            if !refused {
                values.confirmation_ttl_ms = 0;
            }
        }))?;
        let _track = Track::open(&registry, TrackId::MAIN)?;
        let (mut local, _) = open_local(&registry)?;
        let CallTicket::Ready(asked) =
            local.call(&registry, CallRequest::json("demo.remove", "{}"))
        else {
            return Err("a person is asked at once".into());
        };
        assert_eq!(
            asked.error_code(),
            Some(codes::NEEDS_CONFIRMATION),
            "{asked:?}"
        );
        assert_eq!(
            places_held(&registry, &local),
            1,
            "the place of what follows"
        );
        if refused {
            let token = registry
                .confirmations
                .waiting(registry.clock.now().0)
                .first()
                .map(|parked| parked.token)
                .ok_or("a confirmation waits")?;
            registry.reject(token)?;
        } else {
            registry.expire_confirmations();
        }
        assert!(drain(&registry).is_empty(), "nothing in the shared queue");
        let late = local
            .next_answer(&registry)
            .ok_or("the answer that follows")?;
        let code = if refused {
            codes::CANCELLED
        } else {
            codes::CONFIRMATION_EXPIRED
        };
        assert_eq!(late.error_code(), Some(code), "{late:?}");
        assert_eq!(places_held(&registry, &local), 0);
        local.close(&registry)?;
    }
    Ok(())
}

#[test]
fn a_command_that_may_end_on_an_event_takes_its_place() -> Outcome {
    let registry = local_registry(&settings())?;
    let (mut local, _) = open_local(&registry)?;
    let answer = local
        .call(&registry, CallRequest::json("gi.ender.run", "{}"))
        .ready()
        .ok_or("answered at once")?;
    assert_eq!(answer.status, Status::Done, "{answer:?}");
    assert_eq!(
        PLACES_SEEN.load(Ordering::Acquire),
        2,
        "its answer and the second one its end may give"
    );
    assert_eq!(places_held(&registry, &local), 0, "both given back at once");
    local.close(&registry)?;
    Ok(())
}

#[test]
fn an_unplaced_answer_is_kept_and_counted() -> Outcome {
    let registry = local_registry(&settings())?;
    let mut track = Track::open(&registry, TrackId::MAIN)?;
    let (mut local, _) = open_local(&registry)?;
    let placed = queued_set(&registry, &mut local, 1)?;
    registry.send_out(unplaced(local.id(), 99));
    track.step(&registry);
    let slot = registry.local_place_of(local.id()).ok_or("its place")?;
    assert_eq!(slot.unplaced.load(Ordering::Relaxed), 1);
    let came: Vec<u32> = answers_of(&registry, &mut local)
        .iter()
        .map(|envelope| envelope.invocation.seq)
        .collect();
    // The queue first, then its overflow.
    assert_eq!(came, [placed.seq, 99]);
    assert_eq!(
        registry
            .counters
            .local_answers_dropped
            .load(Ordering::Relaxed),
        0
    );
    local.close(&registry)?;
    Ok(())
}

#[test]
fn a_closed_local_source_drops_its_late_answers() -> Outcome {
    let registry = local_registry(&settings())?;
    let mut track = Track::open(&registry, TrackId::MAIN)?;
    let (mut local, _) = open_local(&registry)?;
    queued_set(&registry, &mut local, 1)?;
    let number = local.id();
    local.close(&registry)?;
    // The place serves another source, of the next generation.
    let (mut next, _) = open_local(&registry)?;
    assert_eq!(next.id(), number);
    track.step(&registry);
    assert_eq!(
        registry.counters.local_answers_late.load(Ordering::Relaxed),
        1
    );
    assert!(
        next.next_answer(&registry).is_none(),
        "never given to the next holder"
    );
    assert!(drain(&registry).is_empty());
    assert_eq!(places_held(&registry, &next), 0);
    next.close(&registry)?;
    Ok(())
}

#[test]
fn the_local_sources_are_full_at_sources_max() -> Outcome {
    let registry = local_registry(&values_with(|values| values.local_sources_max = 2))?;
    let (first, _) = open_local(&registry)?;
    let (second, _) = open_local(&registry)?;
    let refused = registry
        .open_local_source(
            CallOrigin::Local,
            Grants::interface(),
            (AuthorKind::Person, 0),
            Box::new(CountingWaker(Arc::new(AtomicUsize::new(0)))),
        )
        .err()
        .ok_or("refused")?;
    assert_eq!(refused.code(), codes::LIMIT_EXCEEDED);
    let details = format!("{:?}", refused.0);
    assert!(
        details.contains(names::COMMAND_LOCAL_SOURCES_MAX) && details.contains('2'),
        "{details}"
    );
    // A place given back lets another open.
    first.close(&registry)?;
    let (third, _) = open_local(&registry)?;
    second.close(&registry)?;
    third.close(&registry)?;
    Ok(())
}

#[test]
fn command_status_lists_each_local_source() -> Outcome {
    let registry = local_registry(&settings())?;
    let _track = Track::open(&registry, TrackId::MAIN)?;
    let (kept, _) = open_local(&registry)?;
    let (mut gone, _) = open_local(&registry)?;
    queued_set(&registry, &mut gone, 1)?;
    gone.close(&registry)?;
    let (mut busy, _) = open_local(&registry)?;
    busy.reserve_envelopes(&registry)?;
    queued_set(&registry, &mut busy, 2)?;
    let page = registry
        .call(&mut interface(), CallRequest::json("command.status", "{}"))
        .ready()
        .ok_or("at once")?;
    let page: serde_json::Value = serde_json::from_str(&page.to_json(&registry))?;
    let listed = page
        .pointer("/result/local_sources")
        .and_then(serde_json::Value::as_array)
        .ok_or("the list of the local sources")?;
    let numbers: Vec<u64> = listed
        .iter()
        .filter_map(|entry| entry.get("source").and_then(serde_json::Value::as_u64))
        .collect();
    assert_eq!(
        numbers,
        [u64::from(kept.id().number), u64::from(busy.id().number)],
        "{listed:?}"
    );
    let last = listed.last().ok_or("the last source")?;
    assert_eq!(
        last.get("origin").and_then(serde_json::Value::as_str),
        Some("local")
    );
    let number = |field: &str| {
        last.get(field).and_then(|value| {
            value
                .as_u64()
                .or_else(|| value.as_str().and_then(|text| text.parse().ok()))
        })
    };
    assert_eq!(number("answers_in_flight"), Some(1), "{last:?}");
    assert_eq!(number("answers_unplaced"), Some(0), "{last:?}");
    assert_eq!(number("reserve_misses"), Some(1), "{last:?}");
    kept.close(&registry)?;
    busy.close(&registry)?;
    Ok(())
}

#[test]
fn the_whole_local_path_allocates_nothing() -> Outcome {
    let registry = local_registry(&settings())?;
    let service = count_service_wakes(&registry);
    let mut track = Track::open(&registry, TrackId::MAIN)?;
    // This thread holds the track and reads the source.
    let own = Arc::new(AtomicUsize::new(0));
    assert!(registry.set_track_waker(TrackId::MAIN, Box::new(CountingWaker(Arc::clone(&own)))));
    let (mut local, wakes) = open_local(&registry)?;
    local.reserve_envelopes(&registry)?;
    // Its first read says which thread reads it.
    assert!(local.next_answer(&registry).is_none());
    let mut args = ValueArgs { value: 0 };
    for round in 0..1000 {
        args.value = round;
        let counted = allocation_counter::measure(|| {
            let ticket = local.call(&registry, CallRequest::lent("demo.set", &args));
            if !matches!(ticket, CallTicket::Queued(_)) {
                return;
            }
            track.step(&registry);
            if let Some(answer) = local.next_answer(&registry) {
                local.give_back(answer);
            }
        })
        .count_total;
        if round >= 8 {
            assert_eq!(counted, 0, "round {round}");
        }
    }
    assert_eq!(track.world.value, 999);
    // The holder's own deposits and answers wake nobody.
    assert_eq!(own.load(Ordering::SeqCst), 0);
    assert_eq!(wakes.load(Ordering::SeqCst), 0);
    assert_eq!(wakes_of(&service), 0);
    assert_eq!(places_held(&registry, &local), 0);
    local.close(&registry)?;
    Ok(())
}

#[test]
fn a_replay_answer_goes_to_its_script_not_to_a_local_place() -> Outcome {
    let registry = local_registry(&settings())?;
    let runner = held_jobs(&registry);
    let mut track = Track::open(&registry, TrackId::MAIN)?;
    let (mut local, _) = open_local(&registry)?;
    for value in 1..=3 {
        queued_set(&registry, &mut local, value)?;
        track.step(&registry);
        assert!(local.next_answer(&registry).is_some());
    }
    let script = local
        .call(&registry, CallRequest::json("session.export_script", "{}"))
        .ready()
        .and_then(|envelope| {
            envelope
                .result_as::<crate::scripts::ExportResult>()
                .map(|result| result.script.clone())
        })
        .ok_or("a script")?;
    track.world.value = 0;
    // A replay by `script.run`: its calls come from the source of its run (`REPLAYED_SOURCE`),
    // never the number of the local source; their answers go to the box of the script, never to
    // the local place.
    let replay = serde_json::json!({"script": script, "timing": "asap"}).to_string();
    let pending = registry
        .call(&mut interface(), CallRequest::json("script.run", &replay))
        .ready()
        .ok_or("now")?;
    assert_eq!(pending.status, Status::Pending, "{pending:?}");
    let (report, _) =
        super::lot::run_until_answered(&registry, &runner, &mut track, pending.invocation, 400);
    let report = report.ok_or("a report")?;
    let lines = report
        .result_as::<crate::scripts::ScriptReport>()
        .ok_or("the report")?;
    assert_eq!(lines.status, "done", "{report:?}");
    assert_eq!(lines.lines.len(), 3);
    assert_eq!(track.world.value, 3, "the replay ran");
    assert!(
        local.next_answer(&registry).is_none(),
        "nothing came to the local place"
    );
    let slot = registry.local_place_of(local.id()).ok_or("its place")?;
    assert_eq!(slot.unplaced.load(Ordering::Relaxed), 0);
    assert_eq!(
        registry.counters.local_answers_late.load(Ordering::Relaxed),
        0
    );
    // A replay names its calls by the source of its run; a game action keeps the number of the
    // source it recorded in its stamp. An answer of a run that bore the number of the local
    // source would still go to the outbound queue, which hands it to its script: `run` is read
    // before the range of the number.
    let replayed = SourceId::replay(pending.invocation.source.run.max(1), local.id());
    registry.send_out(unplaced(replayed, 9));
    assert!(local.next_answer(&registry).is_none());
    let shared = drain(&registry);
    assert!(
        shared
            .iter()
            .any(|envelope| envelope.invocation.source == replayed),
        "through the queue scripts are fed from"
    );
    local.close(&registry)?;
    Ok(())
}

#[test]
fn an_opening_waits_for_a_place_held_a_moment() -> Outcome {
    let registry = local_registry(&values_with(|values| values.local_sources_max = 1))?;
    let slot = registry.local_places.get(0).ok_or("its place")?;
    let free = slot.state.load(Ordering::Acquire);
    let asked = std::sync::atomic::AtomicBool::new(false);
    let opened = std::thread::scope(|scope| {
        // The sorting holds the place a moment, as it ends what a source let go left.
        slot.state
            .store(free | crate::registry::PLACE_OPENING, Ordering::Release);
        scope.spawn(|| {
            while !asked.load(Ordering::Acquire) {
                std::thread::yield_now();
            }
            for _ in 0..1000 {
                std::thread::yield_now();
            }
            slot.state.store(free, Ordering::Release);
        });
        asked.store(true, Ordering::Release);
        open_local(&registry)
    });
    let (local, _) = opened.map_err(|error| format!("refused while held a moment: {error}"))?;
    local.close(&registry)?;
    Ok(())
}

#[test]
fn a_source_let_go_has_its_leftovers_ended_at_the_next_sorting() -> Outcome {
    let registry = local_registry(&settings())?;
    let _track = Track::open(&registry, TrackId::MAIN)?;
    let mut sorter = registry.event_sorter().ok_or("the sorter")?;
    let topic = registry.topic("job.finished").ok_or("the topic")?;
    let (mut local, _) = open_local(&registry)?;
    registry
        .subscribe(local.id(), &[topic])
        .ok_or("a subscription")?;
    let CallTicket::Ready(asked) = local.call(&registry, CallRequest::json("demo.remove", "{}"))
    else {
        return Err("a person is asked".into());
    };
    assert_eq!(asked.error_code(), Some(codes::NEEDS_CONFIRMATION));
    drop(local);
    // No opening of the place: the next sorting of events ends what it left.
    registry.sort_events(&mut sorter);
    assert_eq!(registry.subscribers(topic), 0, "its subscription ended");
    assert_eq!(
        registry.confirmations.count(registry.clock.now().0),
        0,
        "its call waiting for a person ended"
    );
    assert_eq!(registry.local_places.left.load(Ordering::Acquire), 0);
    Ok(())
}

#[test]
fn send_out_finds_a_local_place_without_a_walk() -> Outcome {
    let most = crate::settings::bounds::LOCAL_SOURCES_MAX_MOST;
    let registry = local_registry(&values_with(|values| values.local_sources_max = most))?;
    let mut sources = Vec::new();
    for _ in 0..most {
        sources.push(open_local(&registry)?.0);
    }
    let last = sources.last_mut().ok_or("the last place")?;
    registry.send_out(unplaced(last.id(), 1));
    let reads: Vec<u64> = registry
        .local_places
        .iter()
        .map(|slot| slot.state_reads.load(Ordering::Relaxed))
        .collect();
    let mut expected = vec![0; reads.len()];
    if let Some(read) = expected.last_mut() {
        *read = 1;
    }
    assert_eq!(reads, expected, "one generation read, of its place only");
    assert!(last.next_answer(&registry).is_some());
    for source in sources {
        source.close(&registry)?;
    }
    Ok(())
}

#[test]
fn an_event_of_a_local_subscription_wakes_its_source() -> Outcome {
    let registry = local_registry(&settings())?;
    let endpoint = Arc::new(AtomicU32::new(0));
    assert!(registry.set_waker(Box::new(CountedWakes(Arc::clone(&endpoint)))));
    let mut sorter = registry.event_sorter().ok_or("the sorter")?;
    let topic = registry.topic("job.finished").ok_or("the topic")?;
    let (local, wakes) = open_local(&registry)?;
    registry
        .subscribe(local.id(), &[topic])
        .ok_or("a subscription")?;
    // Emitted and sorted on another thread than the one that reads the source.
    let sort = |registry: &Registry, sorter: &mut crate::events::EventSorter| {
        std::thread::scope(|scope| {
            scope
                .spawn(|| {
                    registry.emit(
                        topic,
                        TrackId::MAIN,
                        TickIndex(0),
                        InvocationId::NONE,
                        [0; 6],
                    );
                    registry.sort_events(sorter);
                })
                .join()
                .map_err(|_| "the sorter panicked")
        })
    };
    sort(&registry, &mut sorter)?;
    assert_eq!(wakes.load(Ordering::SeqCst), 1, "the source is woken");
    assert_eq!(endpoint.load(Ordering::SeqCst), 0, "the endpoint is not");
    // A subscription of a connection too: the endpoint for it.
    registry
        .subscribe(SourceId::live(9), &[topic])
        .ok_or("a subscription")?;
    sort(&registry, &mut sorter)?;
    assert_eq!(endpoint.load(Ordering::SeqCst), 1);
    local.close(&registry)?;
    // Its subscriptions went with it: it is woken no more.
    sort(&registry, &mut sorter)?;
    assert_eq!(wakes.load(Ordering::SeqCst), 1);
    Ok(())
}

#[test]
fn a_local_source_of_another_registry_is_refused() -> Outcome {
    let registry = local_registry(&settings())?;
    let other = local_registry(&settings())?;
    let (mut local, _) = open_local(&registry)?;
    let refused = local
        .call(&other, CallRequest::json("demo.set", "{\"value\":1}"))
        .ready()
        .ok_or("refused at once")?;
    assert_eq!(refused.error_code(), Some(codes::INVALID_STATE));
    // A loop that empties it with the other registry ends at once.
    assert!(local.next_answer(&other).is_none());
    let made = local
        .reserve_envelopes(&other)
        .err()
        .ok_or("refused before the setting is read")?;
    assert_eq!(made.code(), codes::INVALID_STATE);
    // Refused with the other registry, the place is given back all the same, at its drop.
    let closed = local.close(&other).err().ok_or("refused")?;
    assert_eq!(closed.code(), codes::INVALID_STATE);
    let (again, _) = open_local(&registry)?;
    again.close(&registry)?;
    Ok(())
}

/// The state a prepared command of test hands on to its job.
struct Kept;

fn gi_kept_prepare(
    _raw: &dyn Reflect,
    _out: &mut dyn Reflect,
    _ctx: &mut ControlCtx<'_>,
) -> Result<crate::decl::Prepared, CommandError> {
    Ok(crate::decl::Prepared::Job(Box::new(Kept)))
}

fn gi_kept(
    _raw: &dyn Reflect,
    _out: &mut dyn Reflect,
    ctx: &mut crate::context::PersistCtx<'_>,
) -> HandlerResult {
    ctx.handed().ok_or_else(crate::gate::internal)?;
    Ok(Applied::Done)
}

/// A prepared command of test: its job starts from node S2, its `pending` given first.
static GI_KEPT: CommandDecl = CommandDecl::new(
    "gi.kept.save",
    "Save with a state its preparation hands on.",
    desc!(crate::commands::NoArgs),
    desc!(crate::commands::NoResult),
    Entry::Persist(gi_kept),
)
.examples(&[Example {
    args: "{}",
    result: None,
}])
.plan(plan)
.global()
.prepared_at_boundary(gi_kept_prepare);

static PREPARED_SET: CommandSet = CommandSet {
    module: Some(ModuleName("gi")),
    commands: &[&GI_KEPT],
    topics: &[],
};

#[test]
fn a_prepared_job_of_a_local_source_never_waits_for_the_link_s_queue() -> Outcome {
    let registry = registry_past_bounds(&values_with(least_queues), host(true), |builder| {
        builder.add_set(&PREPARED_SET).map(|_| ())
    })?;
    let _runner = held_jobs(&registry);
    let mut track = Track::open(&registry, TrackId::MAIN)?;
    let limits = PlayLimits::with_rules(STEPS_NONZERO);
    let mut global = registry.open_global().ok_or("a range of identities")?;
    let mut lent = TestWorld::lent(&limits);
    let mut steps = HistoryStore::new(HistoryBounds {
        max_steps: 1000,
        max_bytes: 1 << 20,
    });
    let (mut local, _) = open_local(&registry)?;
    // The queue the link reads is full: nobody reads it.
    while registry.outbound.push(filler()).is_ok() {}
    queued(local.call(&registry, CallRequest::json("gi.kept.save", "{}")))?;
    track.step(&registry);
    crate::boundary::apply_global_writes(
        &registry,
        global.input(&mut lent, &mut steps, TickIndex(0), None, None),
    );
    assert!(
        registry.held_starts.is_empty(),
        "its start is never held for the link"
    );
    let pending = local.next_answer(&registry).ok_or("its `pending` came")?;
    assert_eq!(pending.status, Status::Pending, "{pending:?}");
    local.close(&registry)?;
    Ok(())
}

#[test]
fn an_unplaced_answer_of_an_ended_generation_is_not_the_next_holder_s() -> Outcome {
    let registry = local_registry(&values_with(|values| values.local_sources_max = 1))?;
    let (first, _) = open_local(&registry)?;
    let (_, generation) = first.source.local.ok_or("its place")?;
    let mut late = unplaced(first.id(), 7);
    late.local_generation = generation;
    first.close(&registry)?;
    let (mut next, wakes) = open_local(&registry)?;
    registry.send_out(late);
    assert_eq!(
        wakes.load(Ordering::SeqCst),
        0,
        "the next holder is not woken for it"
    );
    let slot = registry.local_place_of(next.id()).ok_or("its place")?;
    assert_eq!(
        slot.unplaced.load(Ordering::Relaxed),
        0,
        "nor keeps it in its overflow"
    );
    assert!(
        next.next_answer(&registry).is_none(),
        "never the next holder's"
    );
    assert_eq!(
        registry.counters.local_answers_late.load(Ordering::Relaxed),
        1
    );
    next.close(&registry)?;
    Ok(())
}

#[test]
fn a_late_answer_gives_its_places_back_to_its_generation() -> Outcome {
    let registry = local_registry(&settings())?;
    let mut track = Track::open(&registry, TrackId::MAIN)?;
    let (mut local, _) = open_local(&registry)?;
    queued_set(&registry, &mut local, 1)?;
    let place = local.id();
    // Closed with its call in flight: the count of its generation still holds its place.
    registry.end_source(&mut local.source);
    let (index, generation) = local.source.local.ok_or("its place")?;
    let slot = registry.local_places.get(index).ok_or("its place")?;
    slot.close_in(generation);
    assert!(!slot.is_held());
    track.step(&registry);
    let slot = registry.local_place_of(place).ok_or("its place")?;
    assert_eq!(slot.held(), 0, "the late answer gave its place back");
    assert_eq!(
        registry.counters.local_answers_late.load(Ordering::Relaxed),
        1
    );
    Ok(())
}

#[test]
fn the_first_answer_sent_on_the_opening_thread_wakes_its_reader() -> Outcome {
    let registry = local_registry(&settings())?;
    let (local, wakes) = std::thread::scope(|scope| {
        scope
            .spawn(|| -> Result<_, String> {
                let (local, wakes) = open_local(&registry).map_err(|error| error.to_string())?;
                registry.send_out(unplaced(local.id(), 1));
                Ok((local, wakes))
            })
            .join()
    })
    .map_err(|_| "the opening thread panicked")??;
    assert_eq!(
        wakes.load(Ordering::SeqCst),
        1,
        "the reader, another thread, is woken"
    );
    local.close(&registry)?;
    Ok(())
}

#[test]
fn a_local_source_let_go_gives_its_place_back() -> Outcome {
    let registry = local_registry(&values_with(|values| values.local_sources_max = 1))?;
    let (local, wakes) = open_local(&registry)?;
    let number = local.id();
    drop(local);
    // Its wake went with it.
    registry.send_out(unplaced(number, 1));
    assert_eq!(wakes.load(Ordering::SeqCst), 0);
    let (again, _) = open_local(&registry)?;
    assert_eq!(again.id(), number, "the place serves again");
    again.close(&registry)?;
    Ok(())
}

#[test]
fn a_close_counts_the_answers_never_read() -> Outcome {
    let registry = local_registry(&settings())?;
    let mut track = Track::open(&registry, TrackId::MAIN)?;
    let (mut local, _) = open_local(&registry)?;
    for value in 0..3 {
        queued_set(&registry, &mut local, value)?;
    }
    track.step(&registry);
    local.close(&registry)?;
    let page = registry
        .call(&mut interface(), CallRequest::json("command.status", "{}"))
        .ready()
        .ok_or("at once")?;
    let page: serde_json::Value = serde_json::from_str(&page.to_json(&registry))?;
    let unread = page
        .pointer("/result/local_answers_unread")
        .and_then(|value| {
            value
                .as_u64()
                .or_else(|| value.as_str().and_then(|text| text.parse().ok()))
        });
    assert_eq!(unread, Some(3), "{page}");
    Ok(())
}

#[test]
fn answers_are_never_lost_while_other_places_open() -> Outcome {
    const ROUNDS: usize = 2000;
    let registry = local_registry(&values_with(|values| values.local_sources_max = 3))?;
    let (mut reader, _) = open_local(&registry)?;
    let number = reader.id();
    let stop = std::sync::atomic::AtomicBool::new(false);
    std::thread::scope(|scope| -> Outcome {
        // Two threads open and close the other places without end.
        for _ in 0..2 {
            scope.spawn(|| {
                while !stop.load(Ordering::Relaxed) {
                    if let Ok((other, _)) = open_local(&registry) {
                        let _ = other.close(&registry);
                    }
                }
            });
        }
        let mut got = 0;
        for seq in 0..ROUNDS {
            registry.send_out(unplaced(number, u32::try_from(seq)?));
            got += answers_of(&registry, &mut reader).len();
        }
        stop.store(true, Ordering::Relaxed);
        assert_eq!(got, ROUNDS, "every answer came");
        Ok(())
    })?;
    assert_eq!(
        registry.counters.local_answers_late.load(Ordering::Relaxed),
        0
    );
    reader.close(&registry)?;
    Ok(())
}

/// The answers of every kind the registry counted as let go: late, never read, dropped.
fn let_go(registry: &Registry) -> u64 {
    registry.counters.local_answers_late.load(Ordering::Relaxed)
        + registry
            .counters
            .local_answers_unread
            .load(Ordering::Relaxed)
        + registry
            .counters
            .local_answers_dropped
            .load(Ordering::Relaxed)
}

/// Raises its flag when dropped: a thread of a test that loops on it stops however the test
/// ends.
struct StopOnDrop<'a>(&'a std::sync::atomic::AtomicBool);

impl Drop for StopOnDrop<'_> {
    fn drop(&mut self) {
        self.0.store(true, Ordering::Relaxed);
    }
}

/// An answer of `source` of the generation `generation`, pushed straight into the queue of its
/// place as a sender of that generation, late, would have.
fn pushed_late(registry: &Registry, source: SourceId, generation: u64, seq: u32) -> Outcome {
    let slot = registry.local_place_of(source).ok_or("its place")?;
    let files = slot.files.load_full().ok_or("its queues")?;
    let mut answer = unplaced(source, seq);
    answer.local_generation = generation;
    files
        .answers
        .push(answer)
        .map_err(|_| "a case of the queue")?;
    Ok(())
}

#[test]
fn a_late_answer_read_gives_no_place_of_the_next_generation_back() -> Outcome {
    let registry = local_registry(&values_with(|values| values.local_sources_max = 1))?;
    let _track = Track::open(&registry, TrackId::MAIN)?;
    let (first, _) = open_local(&registry)?;
    let (_, before) = first.source.local.ok_or("its place")?;
    first.close(&registry)?;
    let (mut next, _) = open_local(&registry)?;
    queued_set(&registry, &mut next, 1)?;
    pushed_late(&registry, next.id(), before, 9)?;
    assert!(
        next.next_answer(&registry).is_none(),
        "the late answer is not its"
    );
    let slot = registry.local_place_of(next.id()).ok_or("its place")?;
    assert_eq!(
        slot.held(),
        1,
        "the place of its call in flight stays taken"
    );
    next.close(&registry)?;
    Ok(())
}

#[test]
fn a_close_lets_go_only_its_own_answers_as_never_read() -> Outcome {
    let registry = local_registry(&settings())?;
    let (local, _) = open_local(&registry)?;
    let (_, generation) = local.source.local.ok_or("its place")?;
    pushed_late(&registry, local.id(), generation, 1)?;
    pushed_late(&registry, local.id(), generation + 1, 2)?;
    local.close(&registry)?;
    assert_eq!(
        registry
            .counters
            .local_answers_unread
            .load(Ordering::Relaxed),
        1
    );
    assert_eq!(
        registry.counters.local_answers_late.load(Ordering::Relaxed),
        1
    );
    Ok(())
}

#[test]
fn queues_a_source_let_go_left_lose_no_answer_pushed_while_an_opening_takes_them() -> Outcome {
    let least = crate::settings::bounds::LOCAL_ANSWERS_CAPACITY_LEAST;
    let registry = local_registry(&values_with(|values| {
        values.local_sources_max = 1;
        values.local_answers_capacity = least;
    }))?;
    let (first, _) = open_local(&registry)?;
    let number = first.id();
    let (_, before) = first.source.local.ok_or("its place")?;
    // Let go without its close: its queues stay in the place, where a sender may hold them.
    drop(first);
    let slot = registry.local_place_of(number).ok_or("its place")?;
    let old = slot.files.load_full().ok_or("its queues")?;
    let old_capacity = old.answers.capacity();
    registry.apply_settings(
        &values_with(|values| {
            values.local_sources_max = 1;
            values.local_answers_capacity = least * 2;
        }),
        &CommandSettingsChanged::ALL,
    );
    let stop = std::sync::atomic::AtomicBool::new(false);
    let stopped = &stop;
    let (next, _) = std::thread::scope(|scope| {
        let _stops = StopOnDrop(stopped);
        // A sender of the generation before holds the queues left in the place across the
        // opening, which takes them out and makes larger ones: it pushes once they are taken,
        // then lets them go; the opening waits for it, and counts the answer never read.
        scope.spawn(move || {
            while !stopped.load(Ordering::Relaxed)
                && slot
                    .files
                    .load_full()
                    .is_some_and(|now| std::sync::Arc::ptr_eq(&now, &old))
            {
                std::thread::yield_now();
            }
            let mut answer = unplaced(number, 1);
            answer.local_generation = before;
            let _ = old.answers.push(answer);
        });
        open_local(&registry)
    })?;
    assert_eq!(
        registry
            .counters
            .local_answers_unread
            .load(Ordering::Relaxed),
        1,
        "the answer pushed in the old queues counted"
    );
    // Other queues than those taken out (whose memory may since serve again): larger ones.
    let made = slot.files.load_full().ok_or("its queues")?;
    assert!(
        made.answers.capacity() > old_capacity,
        "the queues are made again"
    );
    assert_eq!(made.answers.capacity(), usize::try_from(least * 2)?);
    drop(made);
    next.close(&registry)?;
    Ok(())
}

#[test]
fn the_end_of_a_job_sent_while_its_source_closes_is_kept_for_job_status() -> Outcome {
    let registry = local_registry(&settings())?;
    let runner = held_jobs(&registry);
    let (mut local, _) = open_local(&registry)?;
    let pending = local
        .call(&registry, CallRequest::json("demo.run", "{}"))
        .ready()
        .ok_or("at once")?;
    let job = pending.job.ok_or("the job of the call")?;
    runner.finish(&registry);
    let slot = registry.local_place_of(local.id()).ok_or("its place")?;
    let files = slot.files.load_full().ok_or("its queues")?;
    // The end of the job taken back out of its queue, never read: a sender about to push it.
    let end = files.answers.pop().ok_or("the end of the job")?;
    assert!(registry.job_outcome(job).is_none());
    let stop = std::sync::atomic::AtomicBool::new(false);
    std::thread::scope(|scope| {
        let _stops = StopOnDrop(&stop);
        // It holds the queues across the close, and pushes once the close took them, or closed.
        let sender = scope.spawn(|| {
            while !stop.load(Ordering::Relaxed) && slot.files.load().is_some() && slot.is_held() {
                std::thread::yield_now();
            }
            let _ = files.answers.push(end);
            drop(files);
        });
        local.close(&registry).map_err(|_| "the close refused")?;
        sender.join().map_err(|_| "the sender panicked")
    })?;
    assert!(
        registry.job_outcome(job).is_some(),
        "the end of the job is kept, never left in a queue nobody reads"
    );
    Ok(())
}

/// A wake that blocks until it is let go, or until the bound of a wait of the tests: whether it
/// was let go in time.
struct BlockingWaker {
    entered: Arc<std::sync::atomic::AtomicBool>,
    released: Arc<std::sync::atomic::AtomicBool>,
    in_time: Arc<std::sync::atomic::AtomicBool>,
}

impl crate::registry::ServiceWaker for BlockingWaker {
    fn wake(&self) {
        self.entered.store(true, Ordering::SeqCst);
        let began = std::time::Instant::now();
        while !self.released.load(Ordering::SeqCst)
            && began.elapsed() < t3dd_base::test_support::TEST_WAIT_LIMIT
        {
            std::thread::yield_now();
        }
        self.in_time
            .store(self.released.load(Ordering::SeqCst), Ordering::SeqCst);
    }
}

#[test]
fn a_close_never_waits_for_the_wake_of_a_sender() -> Outcome {
    let registry = local_registry(&settings())?;
    let flag = || Arc::new(std::sync::atomic::AtomicBool::new(false));
    let (entered, released, in_time) = (flag(), flag(), flag());
    let local = registry.open_local_source(
        CallOrigin::Local,
        Grants::interface(),
        (AuthorKind::Person, 0),
        Box::new(BlockingWaker {
            entered: Arc::clone(&entered),
            released: Arc::clone(&released),
            in_time: Arc::clone(&in_time),
        }),
    )?;
    let number = local.id();
    std::thread::scope(|scope| {
        // A sender whose wake blocks: the close goes on all the same.
        let sender = scope.spawn(|| registry.send_out(unplaced(number, 1)));
        let began = std::time::Instant::now();
        while !entered.load(Ordering::SeqCst)
            && began.elapsed() < t3dd_base::test_support::TEST_WAIT_LIMIT
        {
            std::thread::yield_now();
        }
        assert!(
            entered.load(Ordering::SeqCst),
            "the sender wakes its source"
        );
        local.close(&registry).map_err(|_| "the close refused")?;
        released.store(true, Ordering::SeqCst);
        sender.join().map_err(|_| "the sender panicked")
    })?;
    assert!(
        in_time.load(Ordering::SeqCst),
        "the close waited for a wake in progress"
    );
    Ok(())
}

#[test]
fn an_opening_after_a_close_ends_nothing_of_the_number() -> Outcome {
    let registry = local_registry(&values_with(|values| values.local_sources_max = 1))?;
    let topic = registry.topic("job.finished").ok_or("the topic")?;
    let (first, _) = open_local(&registry)?;
    let number = first.id();
    first.close(&registry)?;
    // A subscription made under the number once the source closed is no subscription of it.
    registry
        .subscribe(number, &[topic])
        .ok_or("a subscription")?;
    let (next, _) = open_local(&registry)?;
    assert_eq!(
        registry.subscribers(topic),
        1,
        "only a source let go has its leftovers ended"
    );
    next.close(&registry)?;
    Ok(())
}

#[test]
fn a_source_let_go_while_its_place_reopens_leaves_no_subscription() -> Outcome {
    const ROUNDS: u32 = 400;
    let registry = local_registry(&values_with(|values| values.local_sources_max = 1))?;
    let topic = registry.topic("job.finished").ok_or("the topic")?;
    for round in 0..ROUNDS {
        let (local, _) = open_local(&registry)?;
        registry
            .subscribe(local.id(), &[topic])
            .ok_or("a subscription")?;
        // Let go on another thread while this one opens the place again as soon as it can.
        let next = std::thread::scope(|scope| {
            scope.spawn(move || drop(local));
            let began = std::time::Instant::now();
            loop {
                if let Ok((next, _)) = open_local(&registry) {
                    return Ok(next);
                }
                if began.elapsed() >= t3dd_base::test_support::TEST_WAIT_LIMIT {
                    return Err("the place was never given back");
                }
                std::thread::yield_now();
            }
        })?;
        assert_eq!(
            registry.subscribers(topic),
            0,
            "round {round}: no subscription inherited"
        );
        next.close(&registry)?;
    }
    Ok(())
}

#[test]
fn an_unplaced_answer_crossing_an_opening_wakes_the_next_source() -> Outcome {
    let registry = Arc::new(local_registry(&values_with(|values| {
        values.local_sources_max = 1;
    }))?);
    let (before, _) = open_local(&registry)?;
    let number = before.id();
    let next = std::rc::Rc::new(core::cell::RefCell::new(None));
    // Between its read of the state (the source before, open) and its read of the queues, the
    // source closes and the place opens again for another, which takes the queues back: the
    // answer, of no generation, lands in the queues the next source reads.
    let reopen = {
        let (registry, next) = (Arc::clone(&registry), std::rc::Rc::clone(&next));
        let mut before = Some(before);
        move || {
            if let Some(before) = before.take() {
                let _ = before.close(&registry);
                *next.borrow_mut() = open_local(&registry).ok();
            }
        }
    };
    crate::boundary::BEFORE_LOCAL_FILES.with(|pause| *pause.borrow_mut() = Some(Box::new(reopen)));
    registry.send_out(unplaced(number, 1));
    crate::boundary::BEFORE_LOCAL_FILES.with(|pause| pause.borrow_mut().take());
    let (mut next, wakes) = next.borrow_mut().take().ok_or("the place opened again")?;
    assert_eq!(
        wakes.load(Ordering::SeqCst),
        1,
        "the source now open is woken"
    );
    let slot = registry.local_place_of(number).ok_or("its place")?;
    assert_eq!(
        slot.unplaced.load(Ordering::Relaxed),
        1,
        "counted for the source now open, whose answer it is"
    );
    let answer = next
        .next_answer(&registry)
        .ok_or("the answer is in its queues")?;
    assert_eq!(answer.invocation.seq, 1);
    next.close(&registry)?;
    Ok(())
}

#[test]
fn a_sender_that_reads_the_queues_after_a_close_finds_none() -> Outcome {
    let registry = Arc::new(local_registry(&values_with(|values| {
        values.local_sources_max = 1;
    }))?);
    let (local, _) = open_local(&registry)?;
    let number = local.id();
    let (_, generation) = local.source.local.ok_or("its place")?;
    // Between its read of the state (open) and its read of the queues, the source closes.
    let close = {
        let registry = Arc::clone(&registry);
        let mut local = Some(local);
        move || {
            if let Some(local) = local.take() {
                let _ = local.close(&registry);
            }
        }
    };
    let mut late = unplaced(number, 1);
    late.local_generation = generation;
    crate::boundary::BEFORE_LOCAL_FILES.with(|pause| *pause.borrow_mut() = Some(Box::new(close)));
    registry.send_out(late);
    crate::boundary::BEFORE_LOCAL_FILES.with(|pause| pause.borrow_mut().take());
    assert_eq!(
        registry.counters.local_answers_late.load(Ordering::Relaxed),
        1,
        "let go as late, never left in queues after the close"
    );
    let slot = registry.local_place_of(number).ok_or("its place")?;
    assert!(
        slot.files.load().is_none(),
        "a closed place keeps no queues"
    );
    let spare = slot
        .spare
        .load_full()
        .ok_or("the queues kept for the next opening")?;
    assert!(spare.answers.is_empty() && spare.overflow.is_empty());
    Ok(())
}

#[test]
fn a_close_late_in_its_end_never_gives_its_queues_to_the_next_generation() -> Outcome {
    let registry = Arc::new(local_registry(&values_with(|values| {
        values.local_sources_max = 1;
    }))?);
    let (local, _) = open_local(&registry)?;
    let number = local.id();
    let next = std::rc::Rc::new(core::cell::RefCell::new(None));
    // While the close of the source has not ended, the place opens again for another, which is
    // closing in its turn and took its queues away: the late close puts back nothing.
    let reopen = {
        let (registry, next) = (Arc::clone(&registry), std::rc::Rc::clone(&next));
        move || {
            if next.borrow().is_none() {
                *next.borrow_mut() = open_local(&registry).ok();
                if let Some(slot) = registry.local_place_of(number) {
                    slot.files.store(None);
                }
            }
        }
    };
    crate::boundary::AFTER_LOCAL_CLOSE.with(|pause| *pause.borrow_mut() = Some(Box::new(reopen)));
    local.close(&registry)?;
    crate::boundary::AFTER_LOCAL_CLOSE.with(|pause| pause.borrow_mut().take());
    let (next, _) = next.borrow_mut().take().ok_or("the place opened again")?;
    let (_, generation) = next.source.local.ok_or("its place")?;
    let slot = registry.local_place_of(number).ok_or("its place")?;
    assert!(
        slot.files.load().is_none(),
        "no queues put back in the place"
    );
    // A sender of the next generation finds no queues: its answer is counted late.
    let mut late = unplaced(number, 2);
    late.local_generation = generation;
    registry.send_out(late);
    assert_eq!(
        registry.counters.local_answers_late.load(Ordering::Relaxed),
        1
    );
    next.close(&registry)?;
    Ok(())
}

#[test]
fn a_mark_left_raised_by_the_source_before_wakes_the_next() -> Outcome {
    let registry = local_registry(&values_with(|values| values.local_sources_max = 1))?;
    let send_elsewhere = |source: SourceId| {
        std::thread::scope(|scope| {
            scope
                .spawn(|| registry.send_out(unplaced(source, 1)))
                .join()
                .map_err(|_| "the sender panicked")
        })
    };
    let (first, _) = open_local(&registry)?;
    // Its answer raises the mark, never read: it stays raised.
    send_elsewhere(first.id())?;
    first.close(&registry)?;
    let (next, wakes) = open_local(&registry)?;
    send_elsewhere(next.id())?;
    assert_eq!(wakes.load(Ordering::SeqCst), 1, "the next source is woken");
    next.close(&registry)?;
    Ok(())
}

#[test]
fn a_place_closed_and_opened_again_while_answers_come_loses_none() -> Outcome {
    const ROUNDS: u32 = 120;
    const READS: usize = 20;
    let registry = local_registry(&values_with(|values| values.local_sources_max = 1))?;
    // The generation open now, 0 between a close and an opening.
    let current = std::sync::atomic::AtomicU64::new(0);
    let stop = std::sync::atomic::AtomicBool::new(false);
    let sent = std::sync::atomic::AtomicU64::new(0);
    let mut received = 0_u64;
    std::thread::scope(|scope| -> Outcome {
        // The sender stops however this thread ends, a failed assertion too.
        let _stops = StopOnDrop(&stop);
        // A sender of answers tagged with the generation it read: one of two holds a place.
        scope.spawn(|| {
            let mut seq = 0_u32;
            while !stop.load(Ordering::Relaxed) {
                let generation = current.load(Ordering::Acquire);
                let Some(slot) = registry.local_places.get(0) else {
                    return;
                };
                if generation == 0 {
                    std::thread::yield_now();
                    continue;
                }
                seq = seq.wrapping_add(1);
                let mut answer = unplaced(SourceId::live(crate::ids::local_source_number(0)), seq);
                answer.local_generation = generation;
                if seq.is_multiple_of(2) && slot.reserve_places(generation, 1) {
                    answer.local_promised = 1;
                }
                sent.fetch_add(1, Ordering::AcqRel);
                registry.send_out(answer);
            }
        });
        for round in 0..ROUNDS {
            // The queues made again as the capacity grows, while answers of the generation
            // before may still come.
            let values = values_with(|values| {
                values.local_sources_max = 1;
                values.local_answers_capacity = 8 + round * 8;
            });
            registry.apply_settings(&values, &CommandSettingsChanged::ALL);
            // Its wakes: an answer may be read before its sender wakes, so none is counted here
            // (`a_mark_left_raised_by_the_source_before_wakes_the_next`).
            let (mut local, _) = open_local(&registry)?;
            let (_, generation) = local.source.local.ok_or("its place")?;
            current.store(generation, Ordering::Release);
            let capacity = values.local_answers_capacity;
            let mut got = 0;
            for _ in 0..READS {
                while let Some(answer) = local.next_answer(&registry) {
                    assert_eq!(answer.local_generation, generation, "never another's");
                    got += 1;
                }
                let held = registry
                    .local_place_of(local.id())
                    .map_or(0, |slot| slot.held());
                assert!(held <= capacity, "the count never wraps: {held}");
                std::thread::yield_now();
            }
            current.store(0, Ordering::Release);
            received += got;
            local.close(&registry)?;
        }
        Ok(())
    })?;
    // What came after the last close goes at the next opening.
    let (last, _) = open_local(&registry)?;
    last.close(&registry)?;
    assert_eq!(
        received + let_go(&registry),
        sent.load(Ordering::Acquire),
        "every answer read or counted"
    );
    Ok(())
}

#[test]
fn a_late_sender_waking_during_an_opening_never_leaves_the_next_source_unwoken() -> Outcome {
    const ROUNDS: u32 = 400;
    let registry = local_registry(&values_with(|values| values.local_sources_max = 1))?;
    let slot = registry.local_places.get(0).ok_or("its place")?;
    for round in 0..ROUNDS {
        let (before, _) = open_local(&registry)?;
        before.close(&registry)?;
        let stop = std::sync::atomic::AtomicBool::new(false);
        // A sender of the generation before, past its read of the state, wakes the place while
        // it opens again: it may wake the next source, never raise its mark without a wake.
        let (next, wakes) = std::thread::scope(|scope| {
            let _stops = StopOnDrop(&stop);
            scope.spawn(|| {
                while !stop.load(Ordering::Relaxed) {
                    registry.wake_local(slot);
                }
            });
            open_local(&registry)
        })?;
        // Nobody read: an answer sent now finds the mark down, or a wake given already.
        let number = next.id();
        std::thread::scope(|scope| {
            scope
                .spawn(|| registry.send_out(unplaced(number, 1)))
                .join()
        })
        .map_err(|_| "the sender panicked")?;
        assert!(
            wakes.load(Ordering::SeqCst) >= 1,
            "round {round}: the next source is woken"
        );
        next.close(&registry)?;
    }
    Ok(())
}

#[test]
fn a_source_let_go_leaves_nothing_to_the_next() -> Outcome {
    let registry = local_registry(&values_with(|values| values.local_sources_max = 1))?;
    let mut track = Track::open(&registry, TrackId::MAIN)?;
    let topic = registry.topic("job.finished").ok_or("the topic")?;
    let (mut local, _) = open_local(&registry)?;
    registry
        .subscribe(local.id(), &[topic])
        .ok_or("a subscription")?;
    queued_set(&registry, &mut local, 1)?;
    queued_set(&registry, &mut local, 2)?;
    let CallTicket::Ready(asked) = local.call(&registry, CallRequest::json("demo.remove", "{}"))
    else {
        return Err("a person is asked".into());
    };
    assert_eq!(asked.error_code(), Some(codes::NEEDS_CONFIRMATION));
    track.step(&registry);
    drop(local);
    let (next, _) = open_local(&registry)?;
    assert_eq!(registry.subscribers(topic), 0, "no subscription inherited");
    assert_eq!(
        registry.confirmations.count(registry.clock.now().0),
        0,
        "no call waiting for a person inherited"
    );
    assert_eq!(
        registry
            .counters
            .local_answers_unread
            .load(Ordering::Relaxed),
        2,
        "its answers counted never read"
    );
    next.close(&registry)?;
    let page = registry
        .call(&mut interface(), CallRequest::json("command.status", "{}"))
        .ready()
        .ok_or("at once")?;
    let page: serde_json::Value = serde_json::from_str(&page.to_json(&registry))?;
    assert!(
        page.pointer("/result/local_answers_late").is_some()
            && page.pointer("/result/local_answers_dropped").is_some(),
        "{page}"
    );
    Ok(())
}

#[test]
fn the_overflow_follows_a_smaller_capacity() -> Outcome {
    let least = crate::settings::bounds::LOCAL_ANSWERS_CAPACITY_LEAST;
    let registry = local_registry(&values_with(|values| {
        values.local_sources_max = 1;
        values.local_answers_capacity = least * 2;
    }))?;
    let (first, _) = open_local(&registry)?;
    first.close(&registry)?;
    let smaller = values_with(|values| {
        values.local_sources_max = 1;
        values.local_answers_capacity = least;
    });
    registry.apply_settings(&smaller, &CommandSettingsChanged::ALL);
    let (local, _) = open_local(&registry)?;
    // The queues are made again at the smaller capacity, as the setting says.
    let made = registry
        .local_place_of(local.id())
        .and_then(|slot| slot.files.load_full())
        .ok_or("its queues")?;
    assert_eq!(made.answers.capacity(), usize::try_from(least)?);
    drop(made);
    for seq in 0..=least {
        registry.send_out(unplaced(local.id(), seq));
    }
    let slot = registry.local_place_of(local.id()).ok_or("its place")?;
    assert_eq!(slot.unplaced.load(Ordering::Relaxed), u64::from(least));
    assert_eq!(
        registry
            .counters
            .local_answers_dropped
            .load(Ordering::Relaxed),
        1
    );
    local.close(&registry)?;
    Ok(())
}

#[test]
fn the_endpoint_is_woken_for_the_subscriptions_of_the_other_sources_only() -> Outcome {
    let registry = local_registry(&settings())?;
    let endpoint = Arc::new(AtomicU32::new(0));
    assert!(registry.set_waker(Box::new(CountedWakes(Arc::clone(&endpoint)))));
    let mut sorter = registry.event_sorter().ok_or("the sorter")?;
    let topic = registry.topic("job.finished").ok_or("the topic")?;
    let mut sort = |registry: &Registry| {
        registry.emit(
            topic,
            TrackId::MAIN,
            TickIndex(0),
            InvocationId::NONE,
            [0; 6],
        );
        registry.sort_events(&mut sorter);
    };
    let (local, _) = open_local(&registry)?;
    let other = SourceId::live(9);
    let theirs = registry
        .subscribe(other, &[topic])
        .ok_or("a subscription")?;
    let mine = registry
        .subscribe(local.id(), &[topic])
        .ok_or("a subscription")?;
    // The local subscription goes: the other still wakes the endpoint.
    registry.unsubscribe(local.id(), mine)?;
    sort(&registry);
    assert_eq!(endpoint.load(Ordering::SeqCst), 1);
    // The other goes, a local one stays: the endpoint is woken no more.
    registry
        .subscribe(local.id(), &[topic])
        .ok_or("a subscription")?;
    registry.unsubscribe(other, theirs)?;
    sort(&registry);
    assert_eq!(endpoint.load(Ordering::SeqCst), 1);
    assert_eq!(
        registry.events.remote_subscriptions[usize::from(topic.0)].load(Ordering::SeqCst),
        0
    );
    local.close(&registry)?;
    Ok(())
}

// --- The model of the places, every interleaving ----------------------------------------------

impl crate::registry::PlaceCount for loom::sync::atomic::AtomicU64 {
    fn load(&self, order: Ordering) -> u64 {
        loom::sync::atomic::AtomicU64::load(self, order)
    }

    fn compare_exchange_weak(
        &self,
        current: u64,
        new: u64,
        success: Ordering,
        failure: Ordering,
    ) -> Result<u64, u64> {
        loom::sync::atomic::AtomicU64::compare_exchange_weak(self, current, new, success, failure)
    }
}

/// The places of the model: a call of two answers and a call of one hold them all.
const MODEL_PLACES: u32 = 3;

/// The generation of the model.
const MODEL_GENERATION: u64 = 1;

/// The count of places a word of the model holds.
fn model_count(taken: &loom::sync::atomic::AtomicU64) -> u32 {
    crate::registry::taken_count(taken.load(Ordering::Acquire))
}

/// A caller of the model: the gate takes the places of a call of `answers` answers, then sends
/// them one after the other, each into the case its place keeps. Each send finds the queue with
/// a free case. Whether the gate took its places.
fn model_caller(
    taken: &loom::sync::atomic::AtomicU64,
    queue: &loom::sync::atomic::AtomicU32,
    answers: u32,
) -> bool {
    if !crate::registry::take_places(taken, MODEL_GENERATION, MODEL_PLACES, answers) {
        return false;
    }
    for _ in 0..answers {
        let held = queue.fetch_add(1, Ordering::AcqRel);
        assert!(held < MODEL_PLACES, "a send found the queue full");
    }
    true
}

/// A read of the model, its one reader: takes one answer when the queue holds one, giving its
/// place back.
fn model_read(taken: &loom::sync::atomic::AtomicU64, queue: &loom::sync::atomic::AtomicU32) -> u32 {
    if queue.load(Ordering::Acquire) == 0 {
        return 0;
    }
    queue.fetch_sub(1, Ordering::AcqRel);
    crate::registry::give_places(taken, MODEL_GENERATION, 1);
    1
}

#[test]
fn loom_local_places_never_overflow() {
    let mut model = loom::model::Builder::new();
    model.preemption_bound = Some(3);
    model.check(|| {
        use loom::sync::Arc as ModelArc;
        use loom::sync::atomic::{AtomicU32 as ModelU32, AtomicU64 as ModelU64};
        let taken = ModelArc::new(ModelU64::new(crate::registry::taken_word(
            MODEL_GENERATION,
            0,
        )));
        let queue = ModelArc::new(ModelU32::new(0));
        // A call of two answers, a reader of one, and a call of two answers more on this thread:
        // the second call finds room only once the read gave a place back.
        let caller = {
            let (taken, queue) = (ModelArc::clone(&taken), ModelArc::clone(&queue));
            loom::thread::spawn(move || model_caller(&taken, &queue, 2))
        };
        let reader = {
            let (taken, queue) = (ModelArc::clone(&taken), ModelArc::clone(&queue));
            loom::thread::spawn(move || model_read(&taken, &queue))
        };
        let here = model_caller(&taken, &queue, 2);
        let there = caller.join().unwrap_or(false);
        let mut read = reader.join().unwrap_or(0);
        assert!(here || there, "one call at least has its places");
        // Every answer read at last gives its place back: none leaks.
        while model_read(&taken, &queue) > 0 {
            read += 1;
        }
        assert_eq!(read, 2 * (u32::from(here) + u32::from(there)));
        assert_eq!(model_count(&taken), 0);
    });
}

#[test]
fn loom_a_place_given_back_late_never_lands_in_the_next_generation() {
    loom::model(|| {
        use loom::sync::Arc as ModelArc;
        use loom::sync::atomic::AtomicU64 as ModelU64;
        let next = MODEL_GENERATION + 1;
        let taken = ModelArc::new(ModelU64::new(crate::registry::taken_word(
            MODEL_GENERATION,
            1,
        )));
        // An answer of the generation that ends gives its place back, late.
        let late = {
            let taken = ModelArc::clone(&taken);
            loom::thread::spawn(move || {
                crate::registry::give_places(&*taken, MODEL_GENERATION, 1);
            })
        };
        // The next opening counts from zero, and a call of it takes one place.
        taken.swap(crate::registry::taken_word(next, 0), Ordering::AcqRel);
        assert!(crate::registry::take_places(&*taken, next, MODEL_PLACES, 1));
        late.join().unwrap_or(());
        assert_eq!(
            taken.load(Ordering::Acquire),
            crate::registry::taken_word(next, 1),
            "the place of the call of the next generation stays taken"
        );
        // Never below zero.
        crate::registry::give_places(&*taken, next, 2);
        assert_eq!(model_count(&taken), 1);
    });
}
