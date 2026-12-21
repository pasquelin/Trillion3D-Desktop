//! The events: subscriptions bound to their connection, a cursor per subscription, gaps
//! said to every reader, and each topic of the foundation emitted where its fact happens.

use super::*;
use crate::codes;
use crate::decl::Effect;
use crate::endpoint::Grants;
use crate::envelope::Status;
use crate::events::{SubscriptionId, TopicId};
use crate::gate::CallRequest;
use crate::ids::{AuthorKind, CallOrigin, InvocationId, SourceId};
use crate::settings::names;
use crate::{COMMAND_LIST, EVENT_READ, EVENT_SUBSCRIBE, EVENT_UNSUBSCRIBE, RUN_BATCH};
use t3dd_base::test_support::Outcome;

fn topic(registry: &Registry, name: &str) -> Outcome<TopicId> {
    registry.topic(name).ok_or_else(|| name.into())
}

/// The topic `job.finished` and a sorter of the events, in that order.
fn finished_and_sorter(registry: &Registry) -> Outcome<(TopicId, crate::events::EventSorter)> {
    let finished = topic(registry, "job.finished")?;
    let sorter = registry.event_sorter().ok_or("a sorter")?;
    Ok((finished, sorter))
}

/// `source` subscribed directly to `job.finished`: the topic, a sorter of the events, and the
/// subscription.
fn subscribed_to_finished(
    registry: &Registry,
    source: SourceId,
) -> Outcome<(TopicId, crate::events::EventSorter, SubscriptionId)> {
    let ([finished], id, sorter) = subscribed(registry, source, ["job.finished"])?;
    Ok((finished, sorter, id))
}

/// The events of `topic` sorted and readable now.
fn read_all(
    registry: &Registry,
    sorter: &mut crate::events::EventSorter,
    topic: TopicId,
) -> Vec<crate::events::EventRecord> {
    registry.sort_events(sorter);
    registry.read_events(&[topic], 0, 1024).events
}

#[test]
fn subscriptions_given_back_at_the_end_of_their_connection() -> Outcome {
    let registry = registry()?;
    let finished = topic(&registry, "job.finished")?;
    let max = settings().event_max_subscriptions;
    let mut sources: Vec<CallSource> = (0..max)
        .map(|number| {
            CallSource::new(
                10 + number,
                CallOrigin::Link,
                Grants::NONE.grant(Effect::Observe).grant(Effect::Control),
                (AuthorKind::Agent, number),
                false,
            )
        })
        .collect();
    for source in &mut sources {
        subscribe_by_call(&registry, source, FINISHED_TOPICS)?;
    }
    // The topic is full: one more is refused.
    assert!(
        registry
            .subscribe(SourceId::live(999), &[finished])
            .is_none()
    );
    // The connections close: their subscriptions go with them.
    for source in &mut sources {
        registry.end_source(source);
    }
    assert!(
        !registry.emit(
            finished,
            TrackId::MAIN,
            TickIndex(0),
            InvocationId::NONE,
            [0; 6]
        ),
        "nobody reads: nothing built"
    );
    let again = registry
        .subscribe(SourceId::live(999), &[finished])
        .ok_or("a place again")?;
    // A subscription is its connection's: another cannot end it.
    assert!(registry.unsubscribe(SourceId::live(998), again).is_err());
    registry.unsubscribe(SourceId::live(999), again)?;
    // In a batch, played at once on the caller's thread and with no connection to bind a
    // subscription to: refused before any step.
    let mut track = Track::open(&registry, TrackId::MAIN)?;
    let mut source = interface();
    let batch = call_on_track(
        &registry,
        &mut track,
        &mut source,
        CallRequest::json(
            RUN_BATCH,
            r#"{"steps":[{"name":"event.subscribe","args":{"topics":["job.finished"]}}]}"#,
        ),
    )?;
    assert_eq!(
        batch.error_code(),
        Some(crate::codes::INVALID_ARGUMENTS),
        "{batch:?}"
    );
    assert!(source.subscriptions.is_empty());
    assert!(
        !registry.emit(
            finished,
            TrackId::MAIN,
            TickIndex(1),
            InvocationId::NONE,
            [0; 6]
        ),
        "the batch left no reader: nothing built"
    );
    Ok(())
}

/// Emits `count` events of `topic`, sorted by `every` at a time.
fn emit_sorted(
    registry: &Registry,
    sorter: &mut crate::events::EventSorter,
    topic: TopicId,
    count: u64,
    every: u64,
) {
    for word in 0..count {
        registry.emit(
            topic,
            TrackId::MAIN,
            TickIndex(word),
            InvocationId::NONE,
            [word; 6],
        );
        if (word + 1) % every == 0 {
            registry.sort_events(sorter);
        }
    }
    registry.sort_events(sorter);
}

/// Everything a subscription reads, events and gaps, until it reads nothing more.
fn drain_subscription(
    registry: &Registry,
    source: SourceId,
    id: SubscriptionId,
) -> Result<(u64, u64), CommandError> {
    let (mut events, mut gaps) = (0, 0);
    loop {
        let read = registry.read_subscription(source, id, 16)?;
        let lost: u64 = read.gaps.iter().map(|(_, lost)| lost).sum();
        if read.events.is_empty() && lost == 0 {
            return Ok((events, gaps));
        }
        events += u64::try_from(read.events.len()).unwrap_or(u64::MAX);
        gaps += lost;
    }
}

#[test]
fn slow_readers_each_see_their_gap() -> Outcome {
    let mut values = settings();
    values.event_ring_capacity = 64;
    let registry = registry_with(&values, host(true), |_| Ok(()))?;
    let (finished, mut sorter, first) = subscribed_to_finished(&registry, SourceId::live(1))?;
    let second = registry
        .subscribe(SourceId::live(2), &[finished])
        .ok_or("subscribed")?;
    // Sorted in passes of 32: nothing lost in the queue, the ring turns over.
    emit_sorted(&registry, &mut sorter, finished, 200, 32);
    for (source, id) in [(SourceId::live(1), first), (SourceId::live(2), second)] {
        let (events, gaps) = drain_subscription(&registry, source, id)?;
        assert!(gaps > 0, "a slow reader sees its gap");
        assert_eq!(events + gaps, 200, "nothing lost unsaid");
    }
    Ok(())
}

#[test]
fn reader_on_another_thread_loses_nothing_unsaid() -> Outcome {
    let mut values = settings();
    values.event_ring_capacity = 64;
    let registry = registry_with(&values, host(true), |_| Ok(()))?;
    let source = SourceId::live(1);
    let (finished, mut sorter, id) = subscribed_to_finished(&registry, source)?;
    let total = 2000;
    let done = core::sync::atomic::AtomicBool::new(false);
    let (events, gaps) = std::thread::scope(|scope| {
        let reader = scope.spawn(|| {
            let (mut events, mut gaps) = (0_u64, 0_u64);
            let mut last = 0;
            loop {
                let finished_writing = done.load(core::sync::atomic::Ordering::Acquire);
                let Ok(read) = registry.read_subscription(source, id, 16) else {
                    return (events, gaps);
                };
                // Read in the order of their numbers, never one twice.
                for event in &read.events {
                    assert!(event.seq > last);
                    last = event.seq;
                }
                events += u64::try_from(read.events.len()).unwrap_or(u64::MAX);
                gaps += read.gaps.iter().map(|(_, lost)| lost).sum::<u64>();
                if finished_writing && read.events.is_empty() && read.gaps.is_empty() {
                    return (events, gaps);
                }
            }
        });
        emit_sorted(&registry, &mut sorter, finished, total, 8);
        done.store(true, core::sync::atomic::Ordering::Release);
        reader.join().unwrap_or((0, 0))
    });
    assert_eq!(events + gaps, total, "{events} read, {gaps} said lost");
    Ok(())
}

#[test]
fn command_applied_emitted() -> Outcome {
    let registry = registry()?;
    let ([applied], _, mut sorter) = subscribed(&registry, SourceId::live(1), ["command.applied"])?;
    let mut track = Track::open(&registry, TrackId::MAIN)?;
    let mut source = interface();
    call_on_track(
        &registry,
        &mut track,
        &mut source,
        CallRequest::json("demo.set", "{\"value\":3}"),
    )?;
    let events = read_all(&registry, &mut sorter, applied);
    let set = registry.find("demo.set").ok_or("declared")?;
    assert!(
        events
            .iter()
            .any(|event| event.payload[0] == u64::from(set.0)
                && event.payload[1] == Status::Done as u64),
        "{events:?}"
    );
    Ok(())
}

#[test]
fn catalog_changed_emitted() -> Outcome {
    let old = registry()?;
    let ([changed], _, mut sorter) =
        subscribed(&old, SourceId::live(1), ["command.catalog_changed"])?;
    let mut builder = RegistryBuilder::new(DIRECTORY, &settings(), host(true));
    builder.after(&old);
    builder.add_set(&crate::commands::CORE_SET)?;
    builder.add_set(&DEMO_SET_OF)?;
    builder.add_set(&gate_extra::EXTRA)?;
    let new = builder.freeze()?;
    old.announce_replacement(&new);
    let events = read_all(&old, &mut sorter, changed);
    assert_eq!(events.len(), 1);
    assert_eq!(events[0].payload[1], new.generation());
    Ok(())
}

#[test]
fn confirmation_requested_and_resolved_emitted() -> Outcome {
    let registry = registry()?;
    let ([requested, resolved], _, mut sorter) = subscribed(
        &registry,
        SourceId::live(1),
        ["confirmation.requested", "confirmation.resolved"],
    )?;
    let _track = Track::open(&registry, TrackId::MAIN)?;
    let mut agent = CallSource::new(
        2,
        CallOrigin::Link,
        Grants::NONE
            .grant(Effect::Observe)
            .under_confirmation(Effect::Destroy),
        (AuthorKind::Agent, 1),
        false,
    );
    let mut person = interface();
    for (word, approve) in [(1, "confirmation.approve"), (0, "confirmation.reject")] {
        let asked = called_at_once(&registry, &mut agent, "demo.remove", "{}")?;
        assert_eq!(asked.error_code(), Some(codes::NEEDS_CONFIRMATION));
        let token = registry
            .confirmations
            .waiting(0)
            .first()
            .map(|parked| parked.token)
            .ok_or("parked")?;
        registry.call(
            &mut person,
            CallRequest::json(approve, &format!("{{\"token\":\"{token:x}\"}}")),
        );
        registry.service_waits(&mut agent);
        let asked_events = read_all(&registry, &mut sorter, requested);
        assert!(asked_events.iter().any(|event| event.payload[0] == token));
        let said = registry.read_events(&[resolved], 0, 64).events;
        assert!(
            said.iter()
                .any(|event| event.payload[0] == token && event.payload[1] == word),
            "{approve}: {said:?}"
        );
    }
    Ok(())
}

#[test]
fn gesture_closed_emitted() -> Outcome {
    let registry = registry()?;
    let ([closed], _, mut sorter) = subscribed(&registry, SourceId::live(1), ["gesture.closed"])?;
    let mut track = Track::open(&registry, TrackId::MAIN)?;
    let mut source = interface();
    let opened = call_on_track(
        &registry,
        &mut track,
        &mut source,
        CallRequest::json("gesture.open", r#"{"label":"paint"}"#),
    )?;
    let id = opened
        .result_as::<crate::commands::GestureList>()
        .map(|list| list.opened)
        .ok_or("a gesture")?;
    call_on_track(
        &registry,
        &mut track,
        &mut source,
        CallRequest::json("gesture.close", &format!("{{\"id\":{id}}}")),
    )?;
    let events = read_all(&registry, &mut sorter, closed);
    assert!(
        events
            .iter()
            .any(|event| event.payload[0] == id
                && event.payload[1] == crate::boundary::GESTURE_CLOSED),
        "{events:?}"
    );
    Ok(())
}

#[test]
fn players_added_and_removed_emitted() -> Outcome {
    let registry = registry()?;
    let ([added, removed], _, mut sorter) = subscribed(
        &registry,
        SourceId::live(1),
        ["play.player.added", "play.player.removed"],
    )?;
    let mut track = Track::open(&registry, TrackId::MAIN)?;
    let mut source = interface();
    let player = call_on_track(
        &registry,
        &mut track,
        &mut source,
        CallRequest::json("play.player.add", r#"{"player":0}"#),
    )?
    .result_as::<crate::commands::PlayerList>()
    .map(|list| list.player)
    .ok_or("a player")?;
    call_on_track(
        &registry,
        &mut track,
        &mut source,
        CallRequest::json("play.player.remove", &format!("{{\"player\":{player}}}")),
    )?;
    let joined = read_all(&registry, &mut sorter, added);
    assert!(
        joined
            .iter()
            .any(|event| event.payload[1] == u64::from(player))
    );
    let left = registry.read_events(&[removed], 0, 64).events;
    assert!(
        left.iter()
            .any(|event| event.payload[1] == u64::from(player))
    );
    Ok(())
}

#[test]
fn event_gap_emitted() -> Outcome {
    let mut values = settings();
    values.event_ring_capacity = 64;
    let registry = registry_with(&values, host(true), |_| Ok(()))?;
    let ([finished, gap], _, mut sorter) =
        subscribed(&registry, SourceId::live(1), ["job.finished", "event.gap"])?;
    // More than the queue holds, sorted once: the rest is lost, and said.
    for word in 0..200 {
        registry.emit(
            finished,
            TrackId::MAIN,
            TickIndex(word),
            InvocationId::NONE,
            [word; 6],
        );
    }
    registry.sort_events(&mut sorter);
    let events = read_all(&registry, &mut sorter, gap);
    assert!(
        events
            .iter()
            .any(|event| event.payload[0] == u64::from(finished.0) && event.payload[1] > 0),
        "{events:?}"
    );
    Ok(())
}

#[test]
fn last_given_back_to_event_read_is_accepted() -> Outcome {
    let registry = registry()?;
    let (finished, mut sorter) = finished_and_sorter(&registry)?;
    let mut source = interface();
    subscribe_by_call(&registry, &mut source, FINISHED_TOPICS)?;
    for word in 0..3 {
        registry.emit(
            finished,
            TrackId::MAIN,
            TickIndex(word),
            InvocationId::NONE,
            [word; 6],
        );
    }
    registry.sort_events(&mut sorter);
    let read = |source: &mut CallSource, after: u64| {
        called_at_once(
            &registry,
            source,
            EVENT_READ,
            &format!("{{\"topics\":[\"job.finished\"],\"after\":{after}}}"),
        )
    };
    let first = read(&mut source, 0)?;
    let page = first
        .result_as::<crate::commands::EventPage>()
        .cloned()
        .ok_or("a page")?;
    assert_eq!(page.events.len(), 3);
    // The number given back is a JSON number in its range: read again, it is accepted.
    let json: serde_json::Value = serde_json::from_str(&first.to_json(&registry))?;
    assert!(json["result"]["last"].is_u64(), "{json}");
    let again = read(&mut source, page.last)?;
    assert_eq!(again.status, Status::Done, "{again:?}");
    assert_eq!(
        again
            .result_as::<crate::commands::EventPage>()
            .map(|page| page.events.len()),
        Some(0)
    );
    Ok(())
}

#[test]
fn a_loss_is_told_once_and_a_wait_sleeps_until_something_comes() -> Outcome {
    let mut values = settings();
    values.event_ring_capacity = 64;
    let registry = registry_with(&values, host(true), |_| Ok(()))?;
    let (finished, mut sorter) = finished_and_sorter(&registry)?;
    let mut source = interface();
    subscribe_by_call(&registry, &mut source, FINISHED_TOPICS)?;
    // The queue overflows once.
    for word in 0..200 {
        registry.emit(
            finished,
            TrackId::MAIN,
            TickIndex(word),
            InvocationId::NONE,
            [word; 6],
        );
    }
    registry.sort_events(&mut sorter);
    let read = |source: &mut CallSource, after: u64, wait: u32| {
        called_at_once(
            &registry,
            source,
            EVENT_READ,
            &format!("{{\"topics\":[\"job.finished\"],\"after\":{after},\"wait_ms\":{wait}}}"),
        )
    };
    let first = read(&mut source, 0, 0)?;
    let page = first
        .result_as::<crate::commands::EventPage>()
        .cloned()
        .ok_or("a page")?;
    // The 136 the queue lost, and the first event the mark of them pushed out of the ring.
    assert_eq!(
        page.gaps,
        ["job.finished: 136", "job.finished: 1"],
        "{page:?}"
    );
    assert_eq!(page.events.len(), 63);
    // Read again from where it stopped, with a wait: the loss is not told again, and
    // nothing new wakes it.
    let waiting = read(&mut source, page.last, 1000)?;
    assert_eq!(waiting.status, Status::Pending, "{waiting:?}");
    assert!(registry.service_waits(&mut source).is_empty());
    // An event comes: the wait answers it, alone, without the old gap.
    registry.emit(
        finished,
        TrackId::MAIN,
        TickIndex(500),
        InvocationId::NONE,
        [7; 6],
    );
    registry.sort_events(&mut sorter);
    let answers = registry.service_waits(&mut source);
    assert_eq!(answers.len(), 1);
    let page = answers[0]
        .result_as::<crate::commands::EventPage>()
        .ok_or("a page")?;
    assert_eq!((page.events.len(), page.gaps.len()), (1, 0), "{page:?}");
    Ok(())
}

#[test]
fn a_burst_past_the_ring_between_two_reads_is_counted_exactly() -> Outcome {
    let mut values = settings();
    values.event_ring_capacity = 16;
    let registry = registry_past_bounds(&values, host(true), |_| Ok(()))?;
    let (finished, mut sorter) = finished_and_sorter(&registry)?;
    let burst = |count: u64, sorter: &mut crate::events::EventSorter| {
        for word in 0..count {
            registry.emit(
                finished,
                TrackId::MAIN,
                TickIndex(word),
                InvocationId::NONE,
                [word; 6],
            );
        }
        registry.sort_events(sorter);
    };
    // Losses from before a subscription are never its own: 24 lost before it is born.
    registry
        .subscribe(SourceId::live(9), &[finished])
        .ok_or("subscribed")?;
    burst(40, &mut sorter);
    let source = SourceId::live(1);
    let id = registry
        .subscribe(source, &[finished])
        .ok_or("subscribed")?;
    assert_eq!(drain_subscription(&registry, source, id)?, (0, 0));
    let before = registry.read_events(&[finished], 0, 1000).last;
    // A burst of 100 between two reads: the queue keeps 16 and loses 84, the ring keeps 16
    // of the 17 records sorted (16 events and the mark of the 84).
    burst(100, &mut sorter);
    let (events, gaps) = drain_subscription(&registry, source, id)?;
    assert_eq!((events, gaps), (15, 85));
    // A reader by number, from where it stood: the same count.
    let read = registry.read_events(&[finished], before, 1000);
    let lost: u64 = read.gaps.iter().map(|(_, lost)| lost).sum();
    assert_eq!((read.events.len(), lost), (15, 85), "{read:?}");
    // Read again from its last: nothing told twice.
    let again = registry.read_events(&[finished], read.last, 1000);
    assert!(
        again.events.is_empty() && again.gaps.is_empty(),
        "{again:?}"
    );
    Ok(())
}

#[test]
fn end_of_a_connection_takes_its_confirmations_away_approved_ones_too() -> Outcome {
    let mut two = settings();
    two.confirmation_max_pending = 2;
    let registry = registry_with(&two, host(true), |_| Ok(()))?;
    let agent_of = |number| {
        CallSource::new(
            number,
            CallOrigin::Link,
            Grants::NONE
                .grant(Effect::Observe)
                .under_confirmation(Effect::Destroy),
            (AuthorKind::Agent, 1),
            false,
        )
    };
    let park = |agent: &mut CallSource| -> Outcome {
        let asked = called_at_once(&registry, agent, "demo.remove", "{}")?;
        assert_eq!(
            asked.error_code(),
            Some(codes::NEEDS_CONFIRMATION),
            "{asked:?}"
        );
        Ok(())
    };
    let mut agent = agent_of(2);
    park(&mut agent)?;
    park(&mut agent)?;
    // A person approves one: it waits for its source.
    let token = registry
        .confirmations
        .waiting(0)
        .first()
        .map(|parked| parked.token)
        .ok_or("parked")?;
    let mut person = interface();
    let approved = called_at_once(
        &registry,
        &mut person,
        "confirmation.approve",
        &format!("{{\"token\":\"{token:x}\"}}"),
    )?;
    assert_eq!(approved.status, Status::Done, "{approved:?}");
    assert_eq!(registry.confirmations.count(0), 1);
    // The connection ends: both places are free again.
    registry.end_source(&mut agent);
    assert_eq!(registry.confirmations.count(0), 0);
    let mut other = agent_of(3);
    park(&mut other)?;
    park(&mut other)?;
    assert_eq!(registry.confirmations.count(0), 2);
    Ok(())
}

#[test]
fn a_mark_of_losses_pushed_out_of_the_ring_is_never_an_event_lost() -> Outcome {
    let mut values = settings();
    values.event_ring_capacity = 16;
    let registry = registry_past_bounds(&values, host(true), |_| Ok(()))?;
    let source = SourceId::live(1);
    let (finished, mut sorter, id) = subscribed_to_finished(&registry, source)?;
    let burst = |count: u64, sorter: &mut crate::events::EventSorter| {
        for word in 0..count {
            registry.emit(
                finished,
                TrackId::MAIN,
                TickIndex(word),
                InvocationId::NONE,
                [word; 6],
            );
        }
        registry.sort_events(sorter);
    };
    // A burst loses 4 (a mark of them); 16 more push that mark out of the ring; a second
    // burst loses 4 more (a second mark).
    burst(20, &mut sorter);
    emit_sorted(&registry, &mut sorter, finished, 16, 16);
    burst(20, &mut sorter);
    let (events, gaps) = drain_subscription(&registry, source, id)?;
    assert_eq!(events + gaps, 56, "{events} read, {gaps} said lost");
    Ok(())
}

#[test]
fn event_read_newest_gives_the_last_events() -> Outcome {
    let registry = registry()?;
    let (finished, mut sorter) = finished_and_sorter(&registry)?;
    let progress = topic(&registry, "job.progress")?;
    let mut source = interface();
    for topics in [FINISHED_TOPICS, r#"{"topics":["job.progress"]}"#] {
        subscribe_by_call(&registry, &mut source, topics)?;
    }
    let page_of = |source: &mut CallSource, args: &str| -> Outcome<crate::commands::EventPage> {
        Ok(called_at_once(&registry, source, EVENT_READ, args)?
            .result_as::<crate::commands::EventPage>()
            .cloned()
            .ok_or("a page")?)
    };
    // No event yet: an empty page, at the level 0.
    let empty = page_of(&mut source, r#"{"topics":["job.finished"],"newest":true}"#)?;
    assert!(empty.events.is_empty());
    assert_eq!(empty.last, 0);
    // Rings longer than the page: the newest of both topics, in their order (one sort a
    // publication, so that the numbers alternate between the topics).
    for word in 0..10 {
        let topic = if word % 2 == 0 { finished } else { progress };
        registry.emit(
            topic,
            TrackId::MAIN,
            TickIndex(word),
            InvocationId::NONE,
            [word; 6],
        );
        registry.sort_events(&mut sorter);
    }
    let both = r#"{"topics":["job.finished","job.progress"],"newest":true,"limit":4}"#;
    let newest = page_of(&mut source, both)?;
    let ticks: Vec<u64> = newest.events.iter().map(|event| event.tick).collect();
    assert_eq!(ticks, [6, 7, 8, 9]);
    let seqs: Vec<u64> = newest.events.iter().map(|event| event.seq).collect();
    assert!(seqs.is_sorted(), "{seqs:?}");
    assert_eq!(Some(newest.last), seqs.last().copied());
    // One topic alone: its newest only.
    let one = page_of(
        &mut source,
        r#"{"topics":["job.finished"],"newest":true,"limit":4}"#,
    )?;
    let ticks: Vec<u64> = one.events.iter().map(|event| event.tick).collect();
    assert_eq!(ticks, [2, 4, 6, 8]);
    // Never with a subscription.
    let refused = called_at_once(
        &registry,
        &mut source,
        EVENT_READ,
        r#"{"subscription":1,"newest":true}"#,
    )?;
    assert_eq!(
        refused.error_code(),
        Some(codes::INVALID_ARGUMENTS),
        "{refused:?}"
    );
    Ok(())
}

#[test]
fn event_read_newest_counts_no_mark_of_losses() -> Outcome {
    let mut values = settings();
    values.event_ring_capacity = 16;
    let registry = registry_past_bounds(&values, host(true), |_| Ok(()))?;
    let (finished, mut sorter, _) = subscribed_to_finished(&registry, SourceId::live(1))?;
    // A burst past the queue loses some (a mark of them), then a few more events.
    emit_sorted(&registry, &mut sorter, finished, 20, 20);
    emit_sorted(&registry, &mut sorter, finished, 4, 4);
    let limit = 8;
    let read = registry.read_newest(&[finished], limit);
    assert_eq!(read.events.len(), limit, "{:?}", read.events);
    assert_eq!(read.events.last().map(|event| event.seq), Some(read.last));
    Ok(())
}

/// The source `number` of an agent of the link granted `observe` alone, as MCP grants one by
/// default: every other class waits for a person.
fn observer(number: u32) -> CallSource {
    CallSource::new(
        number,
        CallOrigin::Link,
        Grants::NONE
            .grant(Effect::Observe)
            .under_confirmation(Effect::Control),
        (AuthorKind::Agent, number),
        false,
    )
}

/// The number of the subscription `envelope` answers.
fn subscription_of(envelope: &crate::envelope::Envelope) -> Outcome<u64> {
    Ok(envelope
        .result_as::<crate::commands::SubscriptionResult>()
        .ok_or("a subscription")?
        .subscription)
}

/// `event.subscribe` and `event.unsubscribe` are of the class `observe` (docs/specs/P1-coeur-du-moteur/007-commandes-et-pilotage/007-commandes-les-trois-surfaces.md
/// , §3.12.2, DEC-244), as `command.list` says: an agent granted
/// `observe` alone subscribes for its own reading without a person, and ends its subscription.
/// Fault posed: either declared `control` → `command.list` says `control`, and the call waits for
/// a person (`command.needs_confirmation`).
#[test]
fn an_observe_connection_subscribes_for_itself() -> Outcome {
    let registry = registry()?;
    let finished = topic(&registry, "job.finished")?;
    let mut agent = observer(2);
    let listed = called_at_once(&registry, &mut agent, COMMAND_LIST, r#"{"domain":"event"}"#)?;
    let page = listed
        .result_as::<crate::commands::ListResult>()
        .ok_or("a page of the index")?;
    for name in [EVENT_SUBSCRIBE, EVENT_UNSUBSCRIBE] {
        let entry = page
            .commands
            .iter()
            .find(|entry| entry.name == name)
            .ok_or(name)?;
        assert_eq!(entry.effect, "observe", "{name}: {entry:?}");
    }
    let subscribed = called_at_once(&registry, &mut agent, EVENT_SUBSCRIBE, FINISHED_TOPICS)?;
    assert_eq!(subscribed.status, Status::Done, "{subscribed:?}");
    let number = subscription_of(&subscribed)?;
    assert_eq!(agent.subscriptions, [SubscriptionId(number)]);
    assert!(
        registry.emit(
            finished,
            TrackId::MAIN,
            TickIndex(0),
            InvocationId::NONE,
            [0; 6]
        ),
        "the subscribed topic keeps its events"
    );
    let ended = called_at_once(
        &registry,
        &mut agent,
        EVENT_UNSUBSCRIBE,
        &format!("{{\"subscription\":{number}}}"),
    )?;
    assert_eq!(ended.status, Status::Done, "{ended:?}");
    assert!(agent.subscriptions.is_empty());
    assert!(
        !registry.emit(
            finished,
            TrackId::MAIN,
            TickIndex(1),
            InvocationId::NONE,
            [0; 6]
        ),
        "nobody reads: nothing built"
    );
    Ok(())
}

/// A connection of `observe` ends only its own subscriptions: the number of another one is
/// refused as an unknown one, and the subscription stays (docs/specs/P1-coeur-du-moteur/007-commandes-et-pilotage/007-commandes-les-trois-surfaces.md §3.12.2). Fault posed:
/// `event.unsubscribe` ends any number → the other connection's subscription goes.
#[test]
fn unsubscribe_of_another_connection_is_refused() -> Outcome {
    let registry = registry()?;
    let finished = topic(&registry, "job.finished")?;
    let (mut owner, mut other) = (observer(2), observer(3));
    let subscribed = called_at_once(&registry, &mut owner, EVENT_SUBSCRIBE, FINISHED_TOPICS)?;
    let number = subscription_of(&subscribed)?;
    let of_owner = format!("{{\"subscription\":{number}}}");
    let unknown = format!("{{\"subscription\":{}}}", number.saturating_add(1000));
    for args in [of_owner, unknown] {
        let refused = called_at_once(&registry, &mut other, EVENT_UNSUBSCRIBE, &args)?;
        assert_eq!(
            refused.error_code(),
            Some(codes::NOT_FOUND),
            "{args}: {refused:?}"
        );
    }
    assert_eq!(owner.subscriptions, [SubscriptionId(number)]);
    assert!(
        registry.emit(
            finished,
            TrackId::MAIN,
            TickIndex(0),
            InvocationId::NONE,
            [0; 6]
        ),
        "the owner's subscription stays"
    );
    Ok(())
}

/// The hints of MCP of the two commands say what each does, whatever their class `observe`:
/// a subscription opens a state of its connection, so neither is read only; `event.subscribe`
/// opens one more at each call, `event.unsubscribe` ends only the state its connection opened,
/// once, and is never destructive, as no observation is (docs/specs/P1-coeur-du-moteur/007-commandes-et-pilotage/005-commandes-la-porte-unique-et-l-enveloppe.md, §3.7.3, after §3.9.2). Fault posed: hints read from the class
/// alone → both `readOnlyHint: true`, `idempotentHint: true`.
#[test]
fn the_hints_of_a_subscription_say_what_it_does() -> Outcome {
    let registry = registry()?;
    for (name, read_only, destructive, idempotent) in [
        (EVENT_SUBSCRIBE, false, false, false),
        (EVENT_UNSUBSCRIBE, false, false, true),
        (EVENT_READ, true, false, true),
    ] {
        let described: serde_json::Value = serde_json::from_slice(&registry.describe(name)?)?;
        assert_eq!(
            described["hints"],
            serde_json::json!({
                "readOnlyHint": read_only,
                "destructiveHint": destructive,
                "idempotentHint": idempotent,
                "openWorldHint": false,
            }),
            "{name}"
        );
        assert_eq!(described["effect"], "observe", "{name}");
    }
    Ok(())
}

/// One connection holds `event.max_source_subscriptions` subscriptions at most: one more is
/// refused `command.limit_exceeded`, naming the setting and its value; another connection still
/// subscribes, and a place given back is taken again (docs/specs/P1-coeur-du-moteur/007-commandes-et-pilotage/005-commandes-la-porte-unique-et-l-enveloppe.md §3.7.3). Fault posed: no bound by
/// connection → one connection of `observe` fills every place of a topic alone.
#[test]
fn a_connection_holds_its_own_bound_of_subscriptions() -> Outcome {
    let mut values = settings();
    values.event_max_source_subscriptions = 2;
    let registry = registry_with(&values, host(true), |_| Ok(()))?;
    let finished = topic(&registry, "job.finished")?;
    let (mut greedy, mut other) = (observer(2), observer(3));
    let mut numbers = Vec::new();
    for _ in 0..2 {
        let subscribed = called_at_once(&registry, &mut greedy, EVENT_SUBSCRIBE, FINISHED_TOPICS)?;
        numbers.push(subscription_of(&subscribed)?);
    }
    let refused = called_at_once(&registry, &mut greedy, EVENT_SUBSCRIBE, FINISHED_TOPICS)?;
    let said = refused.error.as_ref().ok_or("an error")?.0.to_string();
    assert_eq!(refused.error_code(), Some(codes::LIMIT_EXCEEDED), "{said}");
    assert!(
        said.contains("holds 2 subscriptions")
            && said.contains("event.max_source_subscriptions allows 2"),
        "{said}"
    );
    assert_eq!(registry.subscribers(finished), 2);
    subscribe_by_call(&registry, &mut other, FINISHED_TOPICS)?;
    let ended = called_at_once(
        &registry,
        &mut greedy,
        EVENT_UNSUBSCRIBE,
        &format!("{{\"subscription\":{}}}", numbers[0]),
    )?;
    assert_eq!(ended.status, Status::Done, "{ended:?}");
    subscribe_by_call(&registry, &mut greedy, FINISHED_TOPICS)?;
    Ok(())
}

/// A subscription names one topic at least: `topics: []` is refused, by the call and by its dry
/// run, and nothing is taken (docs/specs/P1-coeur-du-moteur/007-commandes-et-pilotage/005-commandes-la-porte-unique-et-l-enveloppe.md §3.7.3). Fault posed: an empty list accepted → a
/// subscription of no topic, which no bound of a topic counts.
#[test]
fn a_subscription_of_no_topic_is_refused() -> Outcome {
    let registry = registry()?;
    let mut agent = observer(2);
    let refused = called_at_once(&registry, &mut agent, EVENT_SUBSCRIBE, r#"{"topics":[]}"#)?;
    assert_eq!(
        refused.error_code(),
        Some(codes::INVALID_ARGUMENTS),
        "{refused:?}"
    );
    assert!(agent.subscriptions.is_empty());
    // Its dry run refuses it alike.
    let planned = request_at_once(
        &registry,
        &mut agent,
        CallRequest::json(EVENT_SUBSCRIBE, r#"{"topics":[]}"#).dry_run(),
    )?;
    assert_eq!(
        planned.error_code(),
        Some(codes::INVALID_ARGUMENTS),
        "{planned:?}"
    );
    Ok(())
}

/// A topic named twice in one call is checked and counted once (docs/specs/P1-coeur-du-moteur/007-commandes-et-pilotage/005-commandes-la-porte-unique-et-l-enveloppe.md §3.7.3). Fault posed:
/// each name counted → one subscription takes two places of its topic.
#[test]
fn a_topic_named_twice_is_counted_once() -> Outcome {
    let registry = registry()?;
    let finished = topic(&registry, "job.finished")?;
    let mut agent = observer(2);
    let subscribed = called_at_once(
        &registry,
        &mut agent,
        EVENT_SUBSCRIBE,
        r#"{"topics":["job.finished","job.finished"]}"#,
    )?;
    assert_eq!(subscribed.status, Status::Done, "{subscribed:?}");
    assert_eq!(registry.subscribers(finished), 1);
    let number = subscription_of(&subscribed)?;
    let ended = called_at_once(
        &registry,
        &mut agent,
        EVENT_UNSUBSCRIBE,
        &format!("{{\"subscription\":{number}}}"),
    )?;
    assert_eq!(ended.status, Status::Done, "{ended:?}");
    assert_eq!(registry.subscribers(finished), 0);
    Ok(())
}

/// The refusal of a subscription says what its own check read, whatever the settings become
/// after: never a setting read again.
#[test]
fn a_refused_subscription_says_what_its_check_read() -> Outcome {
    use crate::events::SubscribeRefusal;
    let mut values = settings();
    values.event_max_subscriptions = 1;
    let registry = registry_with(&values, host(true), |_| Ok(()))?;
    let (free, full) = (
        topic(&registry, "job.progress")?,
        topic(&registry, "job.finished")?,
    );
    let asked =
        |topics: &[crate::events::TopicId]| registry.subscribe_as(SourceId::live(9), None, topics);
    assert!(asked(&[full]).is_ok());
    assert_eq!(
        asked(&[free, full]),
        Err(SubscribeRefusal::Full {
            topic: full,
            max: 1
        })
    );
    assert_eq!(registry.subscribers(free), 0, "refused whole");
    Ok(())
}

/// Fault posed: the answer of a refused subscription reads the setting again → a setting raised
/// meanwhile makes it say a bound that never refused it.
#[test]
fn a_setting_changed_after_a_refusal_does_not_change_what_it_says() -> Outcome {
    let mut values = settings();
    values.event_max_subscriptions = 1;
    let registry = std::sync::Arc::new(registry_with(&values, host(true), |_| Ok(()))?);
    let mut first = observer(2);
    subscribe_by_call(&registry, &mut first, FINISHED_TOPICS)?;
    let raise = {
        let registry = std::sync::Arc::clone(&registry);
        move || {
            values.event_max_subscriptions = 5;
            registry.apply_settings(&values, &crate::settings::CommandSettingsChanged::ALL);
        }
    };
    let pause = &crate::boundary::AFTER_SUBSCRIPTION_REFUSED;
    pause.with(|pause| *pause.borrow_mut() = Some(Box::new(raise)));
    let refused = called_at_once(
        &registry,
        &mut observer(3),
        EVENT_SUBSCRIBE,
        FINISHED_TOPICS,
    );
    pause.with(|pause| pause.borrow_mut().take());
    let refused = refused?;
    let json: serde_json::Value = serde_json::from_str(&refused.to_json(&registry))?;
    let said = &json["error"]["details"];
    assert_eq!(said["most"], 1, "{json}");
    assert_eq!(said["topic"], "job.finished", "{json}");
    Ok(())
}

/// A subscription the host ended itself is no longer counted in the bound of its connection.
#[test]
fn a_subscription_ended_by_the_host_leaves_its_place_to_the_connection() -> Outcome {
    let mut values = settings();
    values.event_max_source_subscriptions = 1;
    let registry = registry_with(&values, host(true), |_| Ok(()))?;
    let mut agent = observer(2);
    subscribe_by_call(&registry, &mut agent, FINISHED_TOPICS)?;
    let first = agent.subscriptions[0];
    registry.unsubscribe(agent.id(), first)?;
    subscribe_by_call(&registry, &mut agent, FINISHED_TOPICS)?;
    assert_eq!(agent.subscriptions.len(), 1);
    assert_ne!(agent.subscriptions[0], first);
    Ok(())
}

/// A connection dropped by its host without its end keeps no place of a topic: the next
/// subscription gives its own back, and those of no other.
#[test]
fn a_source_dropped_without_its_end_keeps_no_subscription() -> Outcome {
    let mut values = settings();
    values.event_max_subscriptions = 2;
    let registry = registry_with(&values, host(true), |_| Ok(()))?;
    let finished = topic(&registry, "job.finished")?;
    let (mut kept, mut dropped) = (observer(2), observer(3));
    subscribe_by_call(&registry, &mut kept, FINISHED_TOPICS)?;
    subscribe_by_call(&registry, &mut dropped, FINISHED_TOPICS)?;
    assert_eq!(registry.subscribers(finished), 2);
    drop(dropped);
    subscribe_by_call(&registry, &mut observer(4), FINISHED_TOPICS)?;
    assert_eq!(registry.subscribers(finished), 2);
    registry.end_source(&mut kept);
    assert_eq!(registry.subscribers(finished), 1);
    Ok(())
}

/// A subscription refused at a bound names the setting that refused it and its value in the
/// details of its envelope, for the places of a topic (`event.max_subscriptions`) as for those
/// of a connection (`event.max_source_subscriptions`): a surface says which bound to raise
/// without reading a text (MCP refuses it `-32602`, docs/specs/P1-coeur-du-moteur/007-commandes-et-pilotage/007-commandes-les-trois-surfaces.md §3.12.2). Fault posed: the
/// refusal of a full topic says no setting → the server of MCP cannot name it.
#[test]
fn a_subscription_refused_at_a_bound_names_its_setting() -> Outcome {
    let details = |registry: &Registry, refused: &crate::envelope::Envelope| {
        let json: serde_json::Value = serde_json::from_str(&refused.to_json(registry))?;
        Outcome::<serde_json::Value>::Ok(json["error"]["details"].clone())
    };
    let registry = registry()?;
    let finished = topic(&registry, "job.finished")?;
    let max = settings().event_max_subscriptions;
    for _ in 0..max {
        registry
            .subscribe(SourceId::live(999), &[finished])
            .ok_or("a place")?;
    }
    let mut agent = observer(2);
    let refused = called_at_once(&registry, &mut agent, EVENT_SUBSCRIBE, FINISHED_TOPICS)?;
    assert_eq!(
        refused.error_code(),
        Some(codes::LIMIT_EXCEEDED),
        "{refused:?}"
    );
    let said = details(&registry, &refused)?;
    assert_eq!(said["setting"], names::EVENT_MAX_SUBSCRIPTIONS, "{said}");
    assert_eq!(said["most"], max, "{said}");
    assert_eq!(said["topic"], "job.finished", "{said}");
    let text = refused.error.as_ref().ok_or("an error")?.0.to_string();
    assert!(text.contains("job.finished"), "{text}");
    let mut values = settings();
    values.event_max_source_subscriptions = 1;
    let registry = registry_with(&values, host(true), |_| Ok(()))?;
    let mut agent = observer(2);
    subscribe_by_call(&registry, &mut agent, FINISHED_TOPICS)?;
    let refused = called_at_once(&registry, &mut agent, EVENT_SUBSCRIBE, FINISHED_TOPICS)?;
    let said = details(&registry, &refused)?;
    assert_eq!(
        said["setting"],
        names::EVENT_MAX_SOURCE_SUBSCRIPTIONS,
        "{said}"
    );
    assert_eq!(said["most"], 1, "{said}");
    assert_eq!(said["held"], 1, "{said}");
    Ok(())
}
