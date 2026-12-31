//! What an endpoint makes and reads beside the gate: the envelope of a call it will not
//! answer, and the waits of a source, read without its lock.

use core::time::Duration;
use t3dd_base::test_support::{Outcome, TEST_WAIT_LIMIT};

use super::*;
use crate::envelope::Status;
use crate::gate::{CallRequest, CallTicket};
use crate::ids::InvocationId;
use crate::{CALL_BY_NAME, EVENT_READ, JOB_WAIT};

/// A wait no test outlives: bounded by `event.read_wait_max_ms`, at its default.
const LONG_WAIT_MS: u32 = crate::settings::defaults::EVENT_READ_WAIT_MAX_MS;

/// A wait whose deadline a test meets: its length decides nothing, the deadline passed is the
/// fact the test waits for.
const SHORT_WAIT_MS: u32 = 1;

/// What `fact` gives, looked for again and again until it gives something; fails, saying `what`
/// was looked for, past the bound of a wait of a test.
pub(super) fn looked_for<T>(what: &str, mut fact: impl FnMut() -> Option<T>) -> Result<T, String> {
    let mut found = None;
    // No pause but a yield of the thread between two looks.
    t3dd_base::test_support::until_within(TEST_WAIT_LIMIT, Duration::ZERO, &mut || {
        found = fact();
        found.is_some()
    });
    found.ok_or_else(|| format!("{what}: not seen within {TEST_WAIT_LIMIT:?}"))
}

/// On a new thread, made ready, the first wake of the endpoint allocates nothing: a boundary
/// answers from any worker, inside an image. (Not made ready, it allocates the node `arc-swap`
/// gives the thread, unless a thread that ended left one to take again.)
#[test]
fn a_primed_thread_wakes_without_allocating() -> Outcome {
    let registry = registry()?;
    let wakes = std::sync::Arc::new(core::sync::atomic::AtomicUsize::new(0));
    assert!(registry.set_waker(Box::new(CountingWaker(std::sync::Arc::clone(&wakes)))));
    let counted = std::thread::scope(|scope| {
        scope
            .spawn(|| {
                crate::prime_this_thread();
                t3dd_base::test_support::allocations_of!(|| registry.wake())
            })
            .join()
    });
    assert_eq!(counted.map_err(|_| "the thread panicked")?, 0);
    assert_eq!(wakes.load(core::sync::atomic::Ordering::Relaxed), 1);
    Ok(())
}

/// An endpoint closed leaves its place to the next; one closed late, or that never had the
/// place, takes the waker of no other out.
#[test]
fn a_waker_goes_with_its_guard_and_takes_no_other_out() -> Outcome {
    let registry = registry()?;
    let counted = || std::sync::Arc::new(core::sync::atomic::AtomicUsize::new(0));
    let waker = |wakes: &std::sync::Arc<core::sync::atomic::AtomicUsize>| {
        Box::new(CountingWaker(std::sync::Arc::clone(wakes)))
    };
    let woken = |wakes: &std::sync::Arc<core::sync::atomic::AtomicUsize>| {
        registry.wake();
        wakes.load(core::sync::atomic::Ordering::Relaxed)
    };
    let (first, second, third) = (counted(), counted(), counted());
    let held = registry.hold_waker(waker(&first)).ok_or("the place")?;
    assert_eq!(woken(&first), 1);
    assert!(registry.hold_waker(waker(&second)).is_none(), "taken");
    assert!(!registry.set_waker(waker(&second)), "taken");
    assert_eq!(woken(&first), 2, "a refusal takes nothing out");
    drop(held);
    assert_eq!(woken(&first), 2, "taken out");
    assert_eq!(
        std::sync::Arc::strong_count(&first),
        1,
        "the waker is let go with its guard"
    );
    let late = registry.hold_waker(waker(&second)).ok_or("the place")?;
    assert_eq!(woken(&second), 1);
    // The second out by another way, the third in: the guard of the second, dropped late,
    // leaves the third.
    registry.waker.store(None);
    assert!(registry.set_waker(waker(&third)));
    drop(late);
    assert_eq!(woken(&third), 1);
    assert_eq!(woken(&second), 1);
    Ok(())
}

/// A waker of the endpoint set on `registry`, which counts its wakes: their count.
#[track_caller]
pub(super) fn count_endpoint_wakes(
    registry: &Registry,
) -> std::sync::Arc<core::sync::atomic::AtomicUsize> {
    let wakes = std::sync::Arc::new(core::sync::atomic::AtomicUsize::new(0));
    assert!(registry.set_waker(Box::new(CountingWaker(std::sync::Arc::clone(&wakes)))));
    wakes
}

/// A read of the events of `job.finished` after the first, waiting `wait_ms` for one: what the
/// gate answers now, the call that waits.
fn read_waiting(
    registry: &Registry,
    source: &mut CallSource,
    wait_ms: u32,
) -> Outcome<Box<Envelope>> {
    let args = format!("{{\"topics\":[\"job.finished\"],\"after\":0,\"wait_ms\":{wait_ms}}}");
    match registry.call(source, CallRequest::json(EVENT_READ, &args)) {
        CallTicket::Ready(envelope) => Ok(envelope),
        CallTicket::Queued(_) => Err("a read of events answers at once".into()),
    }
}

#[test]
fn the_nearest_deadline_of_the_waits_reads_without_the_source() -> Outcome {
    let registry = registry()?;
    let mut source = linked_agent(4);
    // A topic something reads, so that it keeps what it is told.
    subscribe_by_call(&registry, &mut source, FINISHED_TOPICS)?;
    let nearest = source.nearest_wait();
    // No wait: nothing to wait for, no clock read.
    assert_eq!(nearest.time_left(&registry), None);
    // A long wait, then a short one: the short one's deadline is the nearest, wherever it
    // stands in the list.
    let long = read_waiting(&registry, &mut source, LONG_WAIT_MS)?;
    assert_eq!(long.status, Status::Pending, "{long:?}");
    let left = nearest.time_left(&registry).ok_or("a deadline")?;
    assert!(
        left > Duration::from_millis(u64::from(SHORT_WAIT_MS)),
        "{left:?}"
    );
    let short = read_waiting(&registry, &mut source, SHORT_WAIT_MS)?;
    assert_eq!(short.status, Status::Pending, "{short:?}");
    // Each answered `pending` now, its answer of end to come from the service of the waits;
    // a call that waits for nothing is not.
    assert!(source.answers_later(long.invocation) && source.answers_later(short.invocation));
    let at_once = called_at_once(&registry, &mut source, "command.status", "{}")?;
    assert!(!source.answers_later(at_once.invocation));
    // The short deadline passes: the time left is zero, the fact this waits for.
    looked_for("the deadline passed", || {
        (nearest.time_left(&registry) == Some(Duration::ZERO)).then_some(())
    })?;
    // Served: the short wait answers, and the long one is the nearest again.
    let answered = registry.service_waits(&mut source);
    assert_eq!(answered.len(), 1);
    assert_eq!(answered[0].invocation, short.invocation);
    assert!(!source.answers_later(short.invocation));
    let left = nearest.time_left(&registry).ok_or("the long deadline")?;
    assert!(
        left > Duration::from_millis(u64::from(SHORT_WAIT_MS)),
        "{left:?}"
    );
    // An ask made after the waits reads them too, and shares the word with the first.
    let second = source.nearest_wait();
    assert!(second.time_left(&registry).is_some());
    // An event comes: the long wait answers, and no wait is left, for either ask.
    let finished = registry.topic("job.finished").ok_or("the topic")?;
    let mut sorter = registry.event_sorter().ok_or("a sorter")?;
    registry.emit(
        finished,
        TrackId::MAIN,
        TickIndex(0),
        InvocationId::NONE,
        [0; 6],
    );
    registry.sort_events(&mut sorter);
    let answered = registry.service_waits(&mut source);
    assert_eq!(answered.len(), 1);
    assert_eq!(answered[0].invocation, long.invocation);
    assert_eq!(nearest.time_left(&registry), None);
    assert_eq!(second.time_left(&registry), None);
    Ok(())
}

#[test]
fn a_source_asked_late_reads_the_waits_it_holds() -> Outcome {
    let registry = registry()?;
    let mut source = linked_agent(5);
    let waiting = read_waiting(&registry, &mut source, LONG_WAIT_MS)?;
    assert_eq!(waiting.status, Status::Pending, "{waiting:?}");
    // Nobody asked before the wait: the word is made from the waits there.
    let nearest = source.nearest_wait();
    let left = nearest.time_left(&registry).ok_or("a deadline")?;
    assert!(
        left <= Duration::from_millis(u64::from(LONG_WAIT_MS)),
        "{left:?}"
    );
    Ok(())
}

#[test]
fn a_wait_says_whether_it_brought_the_nearest_deadline_earlier() -> Outcome {
    let registry = registry()?;
    // A source nobody watches: nothing to say.
    let mut alone = linked_agent(9);
    read_waiting(&registry, &mut alone, LONG_WAIT_MS)?;
    assert!(!alone.take_nearest_advanced());
    let mut source = linked_agent(10);
    let _nearest = source.nearest_wait();
    // From no deadline to its own: earlier; the ask clears it.
    read_waiting(&registry, &mut source, LONG_WAIT_MS)?;
    assert!(source.take_nearest_advanced());
    assert!(!source.take_nearest_advanced());
    // A wait as long, registered later: its deadline is not the nearest.
    read_waiting(&registry, &mut source, LONG_WAIT_MS)?;
    assert!(!source.take_nearest_advanced());
    // A shorter one: the nearest now.
    read_waiting(&registry, &mut source, SHORT_WAIT_MS)?;
    assert!(source.take_nearest_advanced());
    Ok(())
}

#[test]
fn a_dropped_wait_leaves_its_source_and_its_deadline() -> Outcome {
    let registry = registry()?;
    let mut source = linked_agent(11);
    // A topic something reads, so that an event would answer a wait still there.
    subscribe_by_call(&registry, &mut source, FINISHED_TOPICS)?;
    let nearest = source.nearest_wait();
    let long = read_waiting(&registry, &mut source, LONG_WAIT_MS)?;
    let short = read_waiting(&registry, &mut source, SHORT_WAIT_MS)?;
    let short_left = nearest.time_left(&registry).ok_or("a deadline")?;
    // The caller of the short one left: its wait goes, and the nearest deadline is the long one.
    source.drop_wait(short.invocation);
    assert!(!source.answers_later(short.invocation));
    assert!(source.answers_later(long.invocation));
    let left = nearest.time_left(&registry).ok_or("the long deadline")?;
    assert!(left > short_left, "{left:?} after {short_left:?}");
    // A call without a wait changes nothing.
    let at_once = called_at_once(&registry, &mut source, "command.status", "{}")?;
    source.drop_wait(at_once.invocation);
    assert!(source.answers_later(long.invocation));
    // The last one goes: no wait left, nothing ever answers them.
    source.drop_wait(long.invocation);
    assert_eq!(nearest.time_left(&registry), None);
    let finished = registry.topic("job.finished").ok_or("the topic")?;
    let mut sorter = registry.event_sorter().ok_or("a sorter")?;
    registry.emit(
        finished,
        TrackId::MAIN,
        TickIndex(0),
        InvocationId::NONE,
        [0; 6],
    );
    registry.sort_events(&mut sorter);
    assert!(registry.service_waits(&mut source).is_empty());
    Ok(())
}

/// How many waits of events count themselves on `topic`.
fn waits_on(registry: &Registry, topic: crate::events::TopicId) -> u32 {
    registry.events.waited[usize::from(topic.0)].load(core::sync::atomic::Ordering::SeqCst)
}

/// The sorter wakes the endpoint when a topic it numbered a record of is read: by a live
/// subscription (docs/specs/P1-coeur-du-moteur/007-commandes-et-pilotage/005-commandes-la-porte-unique-et-l-enveloppe.md, §3.7.3), or by a wait of events; a pass
/// that numbers nothing, or numbers a record of a topic no one reads any more, wakes no one.
/// Fault posed: the wake for the waits alone → a subscription is never woken for.
#[test]
fn the_sorter_wakes_the_endpoint_for_a_topic_read_or_waited_on() -> Outcome {
    let registry = registry()?;
    let wakes = count_endpoint_wakes(&registry);
    let woken = || wakes.load(core::sync::atomic::Ordering::SeqCst);
    let finished = registry.topic("job.finished").ok_or("the topic")?;
    let progress = registry.topic("job.progress").ok_or("the other topic")?;
    let reader = crate::ids::SourceId::live(99);
    let mut sorter = registry.event_sorter().ok_or("a sorter")?;
    let emit = |topic| {
        registry.emit(
            topic,
            TrackId::MAIN,
            TickIndex(0),
            InvocationId::NONE,
            [0; 6],
        )
    };
    // A record of `topic` emitted while a subscription reads it, that subscription ended before
    // the pass: the record waits in the queue of a topic no one reads any more.
    let emitted_then_left = |topic| -> Outcome {
        let id = registry.subscribe(reader, &[topic]).ok_or("a reader")?;
        assert!(emit(topic));
        registry
            .unsubscribe(reader, id)
            .map_err(|error| error.to_string())?;
        Ok(())
    };
    // A subscription reads `job.finished`, no one waits: a pass that numbers its record wakes
    // the endpoint, once.
    let kept = registry.subscribe(reader, &[finished]).ok_or("a reader")?;
    assert!(emit(finished));
    registry.sort_events(&mut sorter);
    assert_eq!(woken(), 1, "a subscription is woken for");
    // A pass that numbers nothing wakes no one.
    registry.sort_events(&mut sorter);
    assert_eq!(woken(), 1, "a pass of nothing woke the endpoint");
    registry
        .unsubscribe(reader, kept)
        .map_err(|error| error.to_string())?;
    // A record of a topic no one reads any more, no one waits: no wake.
    emitted_then_left(finished)?;
    registry.sort_events(&mut sorter);
    assert_eq!(woken(), 1, "a topic no one reads woke the endpoint");
    // A read waits on `job.finished`, after what is there: counted while it lives.
    let mut source = linked_agent(12);
    let args = format!(
        "{{\"topics\":[\"job.finished\"],\"after\":{},\"wait_ms\":{LONG_WAIT_MS}}}",
        registry.events_level()
    );
    let waiting = called_at_once(&registry, &mut source, EVENT_READ, &args)?;
    assert_eq!(waiting.status, Status::Pending, "{waiting:?}");
    assert_eq!(
        (waits_on(&registry, finished), waits_on(&registry, progress)),
        (1, 0)
    );
    assert_eq!(woken(), 1);
    // A record of another topic, read by no one, wakes no one; one of its topic, read by no
    // subscription, wakes the endpoint for the wait, once.
    emitted_then_left(progress)?;
    registry.sort_events(&mut sorter);
    assert_eq!(woken(), 1, "a topic no one waits on woke the endpoint");
    emitted_then_left(finished)?;
    registry.sort_events(&mut sorter);
    assert_eq!(woken(), 2, "a wait is woken for");
    // Answered, it counts itself no more: the next pass wakes no one.
    let answered = registry.service_waits(&mut source);
    assert_eq!(answered.len(), 1);
    assert_eq!(waits_on(&registry, finished), 0);
    emitted_then_left(finished)?;
    registry.sort_events(&mut sorter);
    assert_eq!(woken(), 2, "a wait answered woke the endpoint");
    // Dropped, or gone with its source, a wait counts itself no more either.
    let after = format!(
        "{{\"topics\":[\"job.finished\"],\"after\":{},\"wait_ms\":{LONG_WAIT_MS}}}",
        registry.events_level()
    );
    let dropped = called_at_once(&registry, &mut source, EVENT_READ, &after)?;
    called_at_once(&registry, &mut source, EVENT_READ, &after)?;
    assert_eq!(waits_on(&registry, finished), 2);
    source.drop_wait(dropped.invocation);
    assert_eq!(waits_on(&registry, finished), 1);
    // Dropped twice, it gives its count back once.
    source.drop_wait(dropped.invocation);
    assert_eq!(waits_on(&registry, finished), 1);
    registry.end_source(&mut source);
    assert_eq!(waits_on(&registry, finished), 0);
    // A source let go without its end gives back the counts of its waits.
    let mut left = linked_agent(14);
    called_at_once(&registry, &mut left, EVENT_READ, &after)?;
    assert_eq!(waits_on(&registry, finished), 1);
    drop(left);
    assert_eq!(waits_on(&registry, finished), 0);
    Ok(())
}

#[test]
fn a_dropped_wait_takes_its_mark_of_an_earlier_deadline_with_it() -> Outcome {
    let registry = registry()?;
    let mut source = linked_agent(16);
    let _nearest = source.nearest_wait();
    // A long wait held, its mark taken by its endpoint.
    read_waiting(&registry, &mut source, LONG_WAIT_MS)?;
    assert!(source.take_nearest_advanced());
    // A shorter one brings the deadline earlier, then leaves before its endpoint took the mark
    // (refused at the gate, or its caller gone): the mark goes with it.
    let short = read_waiting(&registry, &mut source, SHORT_WAIT_MS)?;
    source.drop_wait(short.invocation);
    // The next wait, later than the one left, brings nothing earlier.
    read_waiting(&registry, &mut source, LONG_WAIT_MS)?;
    assert!(!source.take_nearest_advanced());
    Ok(())
}

#[test]
fn a_held_read_of_events_reads_again_only_past_where_it_looked() -> Outcome {
    let registry = registry()?;
    let finished = registry.topic("job.finished").ok_or("the topic")?;
    let progress = registry.topic("job.progress").ok_or("the other topic")?;
    registry
        .subscribe(crate::ids::SourceId::live(99), &[finished, progress])
        .ok_or("another reader")?;
    let mut sorter = registry.event_sorter().ok_or("a sorter")?;
    let mut publish = |topic| {
        registry.emit(
            topic,
            TrackId::MAIN,
            TickIndex(0),
            InvocationId::NONE,
            [0; 6],
        );
        registry.sort_events(&mut sorter);
    };
    // A read of `job.finished` that waits, after what is there.
    let mut source = linked_agent(15);
    let args = format!(
        "{{\"topics\":[\"job.finished\"],\"after\":{},\"wait_ms\":{LONG_WAIT_MS}}}",
        registry.events_level()
    );
    let waiting = called_at_once(&registry, &mut source, EVENT_READ, &args)?;
    assert_eq!(waiting.status, Status::Pending, "{waiting:?}");
    let reads = || {
        registry
            .events
            .reads_after
            .load(core::sync::atomic::Ordering::Relaxed)
    };
    // Another topic moves the level: one look, which finds nothing, and keeps how far it went.
    publish(progress);
    let before = reads();
    assert!(registry.service_waits(&mut source).is_empty());
    assert_eq!(reads(), before + 1);
    // Nothing numbered since: the next services look at nothing.
    assert!(registry.service_waits(&mut source).is_empty());
    assert!(registry.service_waits(&mut source).is_empty());
    assert_eq!(reads(), before + 1);
    // Its topic: the answer is the page of its event, as ever.
    publish(finished);
    let answered = registry.service_waits(&mut source);
    assert_eq!(answered.len(), 1);
    assert_eq!(answered[0].invocation, waiting.invocation);
    let answer: serde_json::Value = serde_json::from_str(&answered[0].to_json(&registry))?;
    assert_eq!(
        answer["result"]["events"].as_array().map(Vec::len),
        Some(1),
        "{answer}"
    );
    Ok(())
}

#[test]
fn a_wait_of_events_counted_after_the_pass_that_numbered_its_event_wakes_the_endpoint() -> Outcome {
    let registry = registry()?;
    let wakes = count_endpoint_wakes(&registry);
    let finished = registry.topic("job.finished").ok_or("the topic")?;
    let reader = crate::ids::SourceId::live(99);
    let read = registry
        .subscribe(reader, &[finished])
        .ok_or("another reader")?;
    let mut sorter = registry.event_sorter().ok_or("a sorter")?;
    // The pass numbers an event, its reader gone and no wait counted yet: it wakes no one.
    let after = registry.events_level();
    registry.emit(
        finished,
        TrackId::MAIN,
        TickIndex(0),
        InvocationId::NONE,
        [0; 6],
    );
    registry
        .unsubscribe(reader, read)
        .map_err(|error| error.to_string())?;
    registry.sort_events(&mut sorter);
    assert_eq!(wakes.load(core::sync::atomic::Ordering::SeqCst), 0);
    // A wait read before that pass, counted after it: it sees the event, and wakes the
    // endpoint itself.
    let mut source = linked_agent(13);
    let on = crate::jobs::WaitOn::Events {
        topics: vec![finished],
        after,
        limit: 1,
        looked: after,
    };
    let deadline = u64::MAX;
    assert!(registry.register_wait(&mut source, InvocationId::NONE, deadline, on));
    assert_eq!(wakes.load(core::sync::atomic::Ordering::SeqCst), 1);
    // A wait whose read went up to that pass already looks at nothing before it: no wake, even
    // though its number to read after is older.
    let on = crate::jobs::WaitOn::Events {
        topics: vec![finished],
        after,
        limit: 1,
        looked: registry.events_level(),
    };
    assert!(registry.register_wait(&mut source, InvocationId::NONE, deadline, on));
    assert_eq!(wakes.load(core::sync::atomic::Ordering::SeqCst), 1);
    // A pass that numbers nothing wakes no one.
    registry.sort_events(&mut sorter);
    assert_eq!(wakes.load(core::sync::atomic::Ordering::SeqCst), 1);
    Ok(())
}

/// A read that waits gets the event it waits for when no one subscribed to its topic, and leaves no
/// reader behind it. Fault seen failing: the wait counted for the wake of the endpoint and not among
/// the readers of its topic, the event never written, the wait asleep until its deadline (request 151).
#[test]
fn a_read_that_waits_is_a_reader_of_its_topics() -> Outcome {
    let registry = registry()?;
    let finished = registry.topic("job.finished").ok_or("the topic")?;
    let mut sorter = registry.event_sorter().ok_or("a sorter")?;
    let mut source = linked_agent(19);
    let emitted = |word: u64| {
        registry.emit(
            finished,
            TrackId::MAIN,
            TickIndex(0),
            InvocationId::NONE,
            [word; 6],
        )
    };
    assert!(!emitted(1), "nobody reads the topic");
    let read = read_waiting(&registry, &mut source, LONG_WAIT_MS)?;
    assert_eq!(read.status, Status::Pending, "the read waits");
    assert!(emitted(2), "the read that waits is a reader");
    registry.sort_events(&mut sorter);
    let answered = registry.service_waits(&mut source);
    let [envelope] = answered.as_slice() else {
        return Err(format!("one answer: {answered:?}").into());
    };
    let page = envelope
        .result_as::<crate::commands::EventPage>()
        .ok_or("a page")?;
    let words: Vec<u64> = page.events.iter().map(|event| event.payload[0]).collect();
    assert_eq!(words, [2]);
    assert!(!emitted(3), "the wait answered is a reader no more");
    Ok(())
}

#[test]
fn a_wait_of_events_that_registers_keeps_the_level_it_read() -> Outcome {
    let registry = registry()?;
    let wakes = count_endpoint_wakes(&registry);
    let finished = registry.topic("job.finished").ok_or("the topic")?;
    let progress = registry.topic("job.progress").ok_or("the other topic")?;
    let reader = crate::ids::SourceId::live(99);
    let read = registry
        .subscribe(reader, &[finished, progress])
        .ok_or("another reader")?;
    let mut sorter = registry.event_sorter().ok_or("a sorter")?;
    // The read of a wait of `job.finished` stops here; the sorter then numbers another topic,
    // its reader gone, before the wait registers.
    let after = registry.events_level();
    registry.emit(
        progress,
        TrackId::MAIN,
        TickIndex(0),
        InvocationId::NONE,
        [0; 6],
    );
    registry
        .unsubscribe(reader, read)
        .map_err(|error| error.to_string())?;
    registry.sort_events(&mut sorter);
    let reads = || {
        registry
            .events
            .reads_after
            .load(core::sync::atomic::Ordering::Relaxed)
    };
    let before = reads();
    let mut source = linked_agent(17);
    let on = crate::jobs::WaitOn::Events {
        topics: vec![finished],
        after,
        limit: 1,
        looked: after,
    };
    assert!(registry.register_wait(&mut source, InvocationId::NONE, u64::MAX, on));
    // It looks once past its read, finds nothing, and wakes no one.
    assert_eq!(reads(), before + 1);
    assert_eq!(wakes.load(core::sync::atomic::Ordering::SeqCst), 0);
    // The next service reads nothing again: the wait kept how far it looked.
    assert!(registry.service_waits(&mut source).is_empty());
    assert_eq!(reads(), before + 1);
    Ok(())
}

#[test]
fn a_link_interrupted_envelope_reads_by_the_schema_of_the_envelopes() -> Outcome {
    let registry = registry()?;
    let mut source = linked_agent(3);
    let schema = crate::schema::envelope_schema(serde_json::json!({"type": "object"}));
    let validator = jsonschema::validator_for(&schema).map_err(|error| error.to_string())?;
    // Of a call numbered by the gate, and of a call that had no number yet.
    for invocation in [source.next_invocation(), InvocationId::NONE] {
        let envelope = Envelope::link_interrupted(invocation);
        assert_eq!(envelope.status, Status::Failed);
        assert_eq!(envelope.invocation, invocation);
        let written: serde_json::Value = serde_json::from_str(&envelope.to_json(&registry))?;
        let faults: Vec<String> = validator
            .iter_errors(&written)
            .map(|error| format!("{error} at {}", error.instance_path()))
            .collect();
        assert!(faults.is_empty(), "{faults:#?}\n{written}");
        assert_eq!(written["status"], "failed", "{written}");
        assert_eq!(written["error"]["code"], "link.interrupted", "{written}");
        assert_eq!(written["error"]["retryable"], true, "{written}");
        assert_eq!(
            written["invocation"]["id"],
            invocation.to_string(),
            "{written}"
        );
    }
    // A code of the grammar of the codes, and none this crate owns: the module `link` does.
    assert!(t3dd_base::is_valid_error_code("link.interrupted"));
    assert!(
        crate::codes::ALL
            .iter()
            .all(|code| code.as_str() != "link.interrupted")
    );
    Ok(())
}

#[test]
fn a_pending_that_announces_its_answer_of_end_carries_the_mark() -> Outcome {
    // One wait at most for the source: the second is refused.
    let mut one = settings();
    one.max_waiting_calls = crate::settings::bounds::MAX_WAITING_CALLS_LEAST;
    let registry = registry_with(&one, host(true), |_| Ok(()))?;
    let mut source = linked_agent(6);
    let schema = crate::schema::envelope_schema(serde_json::json!({"type": "object"}));
    let validator = jsonschema::validator_for(&schema).map_err(|error| error.to_string())?;
    let written = |envelope: &Envelope| -> Result<serde_json::Value, serde_json::Error> {
        serde_json::from_str(&envelope.to_json(&registry))
    };
    // A read that waits: `pending`, its answer of end to come, said by the mark.
    let waiting = read_waiting(&registry, &mut source, SHORT_WAIT_MS)?;
    assert_eq!(waiting.status, Status::Pending, "{waiting:?}");
    assert!(waiting.answer_follows);
    let json = written(&waiting)?;
    assert_eq!(json["answer_follows"], true, "{json}");
    assert!(validator.is_valid(&json), "{json}");
    // A wait refused, and a read that does not wait: no mark, and no member: read as before.
    for answer in [
        read_waiting(&registry, &mut source, SHORT_WAIT_MS)?,
        read_waiting(&registry, &mut source, 0)?,
    ] {
        assert!(!answer.answer_follows, "{answer:?}");
        let json = written(&answer)?;
        assert!(json.get("answer_follows").is_none(), "{json}");
        assert!(validator.is_valid(&json), "{json}");
    }
    // The answer of end itself announces nothing more.
    let answered = looked_for("the deadline passed", || {
        let answered = registry.service_waits(&mut source);
        (!answered.is_empty()).then_some(answered)
    })?;
    assert_eq!(answered[0].invocation, waiting.invocation);
    assert!(!answered[0].answer_follows);
    assert!(written(&answered[0])?.get("answer_follows").is_none());
    Ok(())
}

/// A source of an agent whose destructions wait for a person.
fn confirmed_agent(number: u32) -> CallSource {
    CallSource::new(
        number,
        crate::ids::CallOrigin::Link,
        crate::endpoint::Grants::NONE
            .grant(crate::decl::Effect::Observe)
            .under_confirmation(crate::decl::Effect::Destroy),
        (crate::ids::AuthorKind::Agent, 1),
        false,
    )
}

#[test]
fn the_approved_calls_are_counted_until_their_source_takes_them() -> Outcome {
    let registry = registry()?;
    let (mut first, mut second) = (confirmed_agent(7), confirmed_agent(8));
    // Two calls of the first source parked, one of the second.
    let park = |agent: &mut CallSource| -> Outcome {
        let asked = called_at_once(&registry, agent, "demo.remove", "{}")?;
        assert_eq!(asked.error_code(), Some(crate::codes::NEEDS_CONFIRMATION));
        Ok(())
    };
    park(&mut first)?;
    park(&mut first)?;
    park(&mut second)?;
    let tokens: Vec<u64> = registry
        .confirmations
        .waiting(0)
        .iter()
        .map(|parked| parked.token)
        .collect();
    assert_eq!(tokens.len(), 3);
    // Parked, none approved: nothing to take.
    assert_eq!(registry.approved_calls_to_take(), 0);
    let mut person = interface();
    let mut answer = |name: &str, token: u64| {
        called_at_once(
            &registry,
            &mut person,
            name,
            &format!("{{\"token\":\"{token:x}\"}}"),
        )
    };
    for token in &tokens {
        let approved = answer("confirmation.approve", *token)?;
        assert_eq!(approved.status, Status::Done, "{approved:?}");
    }
    assert_eq!(registry.approved_calls_to_take(), 3);
    // Approved again, or refused once approved: nothing changes.
    for name in ["confirmation.approve", "confirmation.reject"] {
        assert!(answer(name, tokens[0]).is_ok_and(|refused| refused.error_code().is_some()));
    }
    assert_eq!(registry.approved_calls_to_take(), 3);
    // The first source takes its two calls again; the second ends without taking its own.
    let _taken = registry.service_waits(&mut first);
    assert_eq!(registry.approved_calls_to_take(), 1);
    registry.end_source(&mut second);
    assert_eq!(registry.approved_calls_to_take(), 0);
    // An approved call let go by a smaller table is no longer to take either.
    park(&mut first)?;
    let token = registry
        .confirmations
        .waiting(0)
        .first()
        .map(|parked| parked.token)
        .ok_or("parked")?;
    assert!(answer("confirmation.approve", token).is_ok());
    assert_eq!(registry.approved_calls_to_take(), 1);
    let mut let_go = Vec::new();
    registry.confirmations.resize(0, &mut let_go);
    assert_eq!(let_go.len(), 1);
    assert_eq!(registry.approved_calls_to_take(), 0);
    Ok(())
}

#[test]
fn a_marked_answer_keeps_its_key_in_flight_and_its_end_is_kept() -> Outcome {
    let registry = registry()?;
    let mut source = linked_agent(11);
    source.keep_request_keys(1, u64::MAX);
    let args = format!("{{\"topics\":[\"job.finished\"],\"after\":0,\"wait_ms\":{SHORT_WAIT_MS}}}");
    let call = || CallRequest::json(EVENT_READ, &args).key("again");
    let first = request_at_once(&registry, &mut source, call())?;
    assert!(first.answer_follows, "{first:?}");
    source.remember(&first, 0);
    // Called again while its wait holds: it joins the first call, and reads nothing.
    assert!(matches!(
        registry.call(&mut source, call()),
        CallTicket::Queued(joined) if joined == first.invocation
    ));
    // The answer of end, its deadline passed, carries the key of its call: kept, and given to a
    // call again, without the mark.
    let end = end_of(&registry, &mut source, first.invocation)?;
    assert_eq!(end.request_key, first.request_key);
    source.remember(&end, 0);
    let again = request_at_once(&registry, &mut source, call())?;
    assert_eq!(
        (again.invocation, again.status),
        (first.invocation, Status::Done)
    );
    assert!(!again.answer_follows, "{again:?}");
    Ok(())
}

/// The answer of end of the call `invocation` of `source`, once a service of its waits gives it:
/// an answer that announces another is handed to `source` on the way, as its host does.
fn end_of(
    registry: &Registry,
    source: &mut CallSource,
    invocation: InvocationId,
) -> Result<Box<Envelope>, String> {
    looked_for("the end of the read", || {
        let answered = registry.service_waits(source);
        for marked in answered.iter().filter(|answered| answered.answer_follows) {
            source.remember(marked, 0);
        }
        answered
            .into_iter()
            .find(|answered| answered.invocation == invocation && !answered.answer_follows)
    })
}

/// The arguments of a read of `job.finished` after the first, waiting a short while.
fn short_read_args() -> String {
    format!("{{\"topics\":[\"job.finished\"],\"after\":0,\"wait_ms\":{SHORT_WAIT_MS}}}")
}

/// Whether `ticket` gives back the page kept of `first`: done, under its invocation.
fn kept_page_of(ticket: CallTicket, first: InvocationId) -> bool {
    ticket
        .ready()
        .is_some_and(|kept| kept.invocation == first && kept.status == Status::Done)
}

#[test]
fn a_parked_read_with_a_key_keeps_its_page_once_approved() -> Outcome {
    let registry = registry()?;
    let mut agent = CallSource::new(
        12,
        crate::ids::CallOrigin::Link,
        crate::endpoint::Grants::NONE.under_confirmation(crate::decl::Effect::Observe),
        (crate::ids::AuthorKind::Agent, 1),
        false,
    );
    agent.keep_request_keys(1, u64::MAX);
    let args = short_read_args();
    let call = || CallRequest::json(EVENT_READ, &args).key("parked");
    let asked = request_at_once(&registry, &mut agent, call())?;
    assert_eq!(asked.error_code(), Some(crate::codes::NEEDS_CONFIRMATION));
    agent.remember(&asked, 0);
    let token = registry
        .confirmations
        .waiting(0)
        .first()
        .map(|parked| parked.token)
        .ok_or("parked")?;
    let approved = called_at_once(
        &registry,
        &mut interface(),
        "confirmation.approve",
        &format!("{{\"token\":\"{token:x}\"}}"),
    )?;
    assert_eq!(approved.status, Status::Done, "{approved:?}");
    // Taken again by its source, it reads, waits, and ends with no call of a host waiting for
    // it: its end carries its key all the same, and is kept.
    let end = end_of(&registry, &mut agent, asked.invocation)?;
    assert_eq!(end.request_key.as_deref(), Some("parked"));
    agent.remember(&end, 0);
    assert!(kept_page_of(
        registry.call(&mut agent, call()),
        asked.invocation
    ));
    Ok(())
}

#[test]
fn a_key_inside_command_call_holds_its_wait() -> Outcome {
    let registry = registry()?;
    let mut source = linked_agent(13);
    source.keep_request_keys(1, u64::MAX);
    let args = read_by_name("inside");
    let call = || CallRequest::json(CALL_BY_NAME, &args);
    let first = request_at_once(&registry, &mut source, call())?;
    assert!(first.answer_follows, "{first:?}");
    source.remember(&first, 0);
    let end = end_of(&registry, &mut source, first.invocation)?;
    assert_eq!(end.request_key.as_deref(), Some("inside"));
    source.remember(&end, 0);
    assert!(kept_page_of(
        registry.call(&mut source, call()),
        first.invocation
    ));
    Ok(())
}

#[test]
fn a_call_with_two_different_keys_is_refused() -> Outcome {
    let registry = registry()?;
    let mut source = linked_agent(14);
    source.keep_request_keys(1, u64::MAX);
    let args = read_by_name("inside");
    let refused = request_at_once(
        &registry,
        &mut source,
        CallRequest::json(CALL_BY_NAME, &args).key("outside"),
    )?;
    assert_eq!(
        refused.error_code(),
        Some(crate::codes::INVALID_ARGUMENTS),
        "{refused:?}"
    );
    assert!(refused.request_key.is_none(), "{refused:?}");
    // Nothing was noted: the same key given once runs.
    let once = request_at_once(
        &registry,
        &mut source,
        CallRequest::json(CALL_BY_NAME, &args).key("inside"),
    )?;
    assert!(once.answer_follows, "{once:?}");
    Ok(())
}

/// The arguments of `command.call` that read events under the key of request `key`.
fn read_by_name(key: &str) -> String {
    format!(
        "{{\"name\":\"event.read\",\"args\":{},\"request_key\":\"{key}\"}}",
        short_read_args()
    )
}

/// The JSON of `envelope`, as an endpoint writes it.
fn json_of(registry: &Registry, envelope: &crate::Envelope) -> Outcome<String> {
    let mut out = Vec::new();
    envelope.write_json(registry, &mut out)?;
    Ok(String::from_utf8(out)?)
}

#[test]
fn a_refused_call_by_name_names_its_field() -> Outcome {
    let registry = registry()?;
    let mut source = linked_agent(17);
    let refused = request_at_once(
        &registry,
        &mut source,
        CallRequest::json(CALL_BY_NAME, &read_by_name("inside")).key("outside"),
    )?;
    let json = json_of(&registry, &refused)?;
    assert!(json.contains("\"field\":\"/request_key\""), "{json}");
    Ok(())
}

#[test]
fn an_inner_key_past_its_bytes_is_refused_with_its_field() -> Outcome {
    let registry = registry()?;
    let mut source = linked_agent(18);
    source.keep_request_keys(1, u64::MAX);
    // Within the bound in characters the schema says, past it in bytes: two bytes each.
    let most = usize::try_from(crate::REQUEST_KEY_MAX_BYTES)?;
    let key = "é".repeat(most / "é".len() + 1);
    assert!(key.chars().count() <= most && key.len() > most);
    let refused = called_at_once(&registry, &mut source, CALL_BY_NAME, &read_by_name(&key))?;
    assert_eq!(
        refused.error_code(),
        Some(crate::codes::INVALID_ARGUMENTS),
        "{refused:?}"
    );
    let json = json_of(&registry, &refused)?;
    assert!(json.contains("\"field\":\"/request_key\""), "{json}");
    assert!(json.contains(&format!("1 to {most} bytes")), "{json}");
    // Nothing was noted: a key in its bounds runs.
    let once = called_at_once(
        &registry,
        &mut source,
        CALL_BY_NAME,
        &read_by_name("inside"),
    )?;
    assert!(once.answer_follows, "{once:?}");
    Ok(())
}

#[test]
fn a_read_of_a_source_ended_frees_its_key() -> Outcome {
    let registry = registry()?;
    let mut source = linked_agent(16);
    source.keep_request_keys(1, u64::MAX);
    let args = format!("{{\"topics\":[\"job.finished\"],\"after\":0,\"wait_ms\":{LONG_WAIT_MS}}}");
    let call = || CallRequest::json(EVENT_READ, &args).key("ended");
    let first = request_at_once(&registry, &mut source, call())?;
    assert!(first.answer_follows, "{first:?}");
    source.remember(&first, 0);
    // No call waits for a person: the key of the read goes with its wait, read in place.
    registry.end_source(&mut source);
    assert!(source.request_keys.is_empty());
    let again = request_at_once(&registry, &mut source, call())?;
    assert_ne!(again.invocation, first.invocation);
    Ok(())
}

#[test]
fn a_dropped_wait_frees_its_key() -> Outcome {
    let registry = registry()?;
    let mut source = linked_agent(15);
    source.keep_request_keys(1, u64::MAX);
    let args = format!("{{\"topics\":[\"job.finished\"],\"after\":0,\"wait_ms\":{LONG_WAIT_MS}}}");
    let call = || CallRequest::json(EVENT_READ, &args).key("dropped");
    let first = request_at_once(&registry, &mut source, call())?;
    assert!(first.answer_follows, "{first:?}");
    source.remember(&first, 0);
    // Its caller left: nothing answers it any more, and its key goes with its wait.
    source.drop_wait(first.invocation);
    let again = request_at_once(&registry, &mut source, call())?;
    assert_ne!(again.invocation, first.invocation);
    assert!(again.answer_follows, "{again:?}");
    Ok(())
}

/// Whether the table of `source` keeps `envelope`.
fn keeps(source: &CallSource, envelope: &Envelope) -> bool {
    source
        .key_taking(envelope)
        .is_some_and(crate::endpoint::KeyTaking::keeps)
}

#[test]
fn key_taking_says_whether_the_table_keeps_an_answer() -> Outcome {
    let registry = registry()?;
    let mut source = interface();
    source.keep_request_keys(8, u64::MAX);
    let call = || CallRequest::json("demo.read", r#"{"seed":"1","small":2}"#).key("read");
    // A dry run: its key is never noted, its plan never kept.
    let planned = request_at_once(&registry, &mut source, call().dry_run())?;
    assert!(!keeps(&source, &planned));
    assert!(source.key_taking(&planned).is_none());
    // A refusal of the gate (arguments wrong): nothing noted.
    let wrong = CallRequest::json("demo.read", r#"{"seed":1}"#).key("wrong");
    let refused = request_at_once(&registry, &mut source, wrong)?;
    assert!(refused.error.is_some());
    assert!(!keeps(&source, &refused));
    // The call: its key in flight, its answer kept; read once, applied without a second search.
    let first = request_at_once(&registry, &mut source, call())?;
    let taken = source.key_taking(&first).ok_or("the key in flight")?;
    assert!(taken.keeps());
    assert!(keeps(&source, &first));
    source.remember_taken(taken, &first, 0);
    // Kept: nothing more to keep of it, nor of the copy given again.
    assert!(!keeps(&source, &first));
    let again = request_at_once(&registry, &mut source, call())?;
    assert_eq!(again.invocation, first.invocation);
    assert!(!keeps(&source, &again));
    Ok(())
}

/// The names of the fields of `command.call` a host reads before the gate are those of its
/// arguments, written once.
#[test]
fn the_fields_a_host_reads_of_a_call_by_name_are_its_own() {
    let desc = <crate::batch::CallByNameArgs as t3dd_reflect::Reflected>::TYPE_DESC;
    assert!(
        desc.field_rank(crate::batch::CALL_BY_NAME_KEY_FIELD)
            .is_some()
    );
    assert!(
        desc.field_rank(crate::batch::CALL_BY_NAME_WAIT_FIELD)
            .is_some()
    );
}

/// The wait a call by name asks is read alone from its arguments, whatever comes around it:
/// nothing for another command, for arguments without it, or for arguments that are no object.
#[test]
fn the_wait_of_a_call_by_name_is_read_alone_for_every_host() {
    let by_name = |args: &str| crate::batch::call_by_name_wait_ms(crate::batch::CALL_BY_NAME, args);
    assert_eq!(
        by_name(r#"{"name":"a.b.get","args":{"wait_ms":9},"request_key":"k","wait_ms":40}"#),
        40
    );
    assert_eq!(by_name(r#"{"name":"a.b.get","request_key":"k"}"#), 0);
    assert_eq!(by_name(r#"{"wait_ms":null}"#), 0);
    assert_eq!(by_name("[40]"), 0);
    assert_eq!(
        crate::batch::call_by_name_wait_ms(JOB_WAIT, r#"{"wait_ms":40}"#),
        0
    );
}

/// An answer measured past what the table now keeps (its bounds lowered since its host read
/// them) keeps its key as its short refusal, never let go: a call again never applies it again.
#[test]
fn an_answer_past_the_bound_of_its_table_keeps_its_key_as_its_refusal() -> Outcome {
    // Fixed (structure): the bytes the table keeps, and those an answer was measured at.
    const KEPT: u64 = 64;
    let registry = registry()?;
    let mut source = interface();
    source.keep_request_keys(8, KEPT);
    let call = || CallRequest::json("demo.read", r#"{"seed":"1","small":2}"#).key("lowered");
    let first = request_at_once(&registry, &mut source, call())?;
    source.remember(&first, KEPT + 1);
    let again = request_at_once(&registry, &mut source, call())?;
    assert_eq!(again.invocation, first.invocation);
    assert_eq!(
        again.error_code(),
        Some(crate::codes::ANSWER_TOO_LARGE),
        "{again:?}"
    );
    Ok(())
}

/// The interface keeps no key of request unless its host gives its answers to `remember`: a key
/// it notes would never leave the table, and every call again would join a call answered long
/// ago.
#[test]
fn a_source_that_gives_no_answer_to_remember_keeps_no_key() -> Outcome {
    let registry = registry()?;
    let mut source = interface();
    let call = || CallRequest::json("demo.read", r#"{"seed":"1","small":2}"#).key("never");
    let first = request_at_once(&registry, &mut source, call())?;
    let again = request_at_once(&registry, &mut source, call())?;
    assert_ne!(again.invocation, first.invocation);
    assert!(source.request_keys.is_empty());
    // A source of a host that remembers follows the settings.
    source.follow_request_key_settings();
    let _noted = request_at_once(&registry, &mut source, call())?;
    assert_eq!(source.request_keys.len(), 1);
    Ok(())
}
