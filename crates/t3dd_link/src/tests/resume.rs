//! A call that writes is called again with its key after a cut, and never applies twice: the
//! answer that comes after the source was taken back is kept under its key, and a call again
//! before the first call ended joins it. A key keeps only what was done: never a refusal worth
//! retrying nor a dry run. Each call of `probe.text.run` is a job the test holds, so that the
//! count of jobs given is the count of calls applied.

use std::net::Shutdown;

use t3dd_command::MAIN_TRACK;

use super::*;

/// Fixed (structure): the key of request of the call of these tests.
const KEY: &str = "k-resume";

/// Fixed (structure): the length of an answer far larger than the buffers of a connection.
const LARGER_THAN_THE_BUFFERS: u32 = 1 << 20;

/// The length of a text just past the least bound of a message, which the buffers of a
/// connection still hold whole.
const PAST_THE_LEAST: u64 = crate::MESSAGE_BYTES_LEAST + crate::MESSAGE_BYTES_LEAST / 16;

/// Writes after `out` the call `id` of `name` with `args`, under the key of these tests, waiting
/// for its job.
fn push_keyed_call(out: &mut Vec<u8>, id: u64, name: &str, args: &str) {
    push_call_with(out, id, name, args, |call| {
        call.request_key = Some(KEY);
        call.wait_ms = WAITS_FOR_ITS_JOB_MS;
    });
}

/// Writes after `out` the call `id` of `probe.text.run` with the key of these tests.
fn push_keyed(out: &mut Vec<u8>, id: u64) {
    push_keyed_call(out, id, "probe.text.run", r#"{"bytes":1}"#);
}

/// A client sends `sent`, its greeting and its calls, then its last byte while a call still
/// waits, which keeps its connection open for the answer: its socket, and the number of its
/// source.
fn left_while_waiting(
    stepped: &mut Stepped,
    start: Instant,
    sent: &[u8],
) -> Result<(UnixStream, u32), Box<dyn Error>> {
    let mut first = stepped.raw()?;
    send_raw(&mut first, sent)?;
    first.shutdown(Shutdown::Write)?;
    stepped.turn_until(start, |endpoint| endpoint.inputs_ended() == 1)?;
    let (source, _) = welcomed(&mut first)?;
    Ok((first, source))
}

/// A new connection that takes `source` back, `then` sent in the same write as its greeting:
/// taken at once with it. Its welcome read; the connection it took the source from is closed.
fn taken_back(
    stepped: &mut Stepped,
    start: Instant,
    source: u32,
    then: &[u8],
) -> Result<UnixStream, Box<dyn Error>> {
    let mut back = stepped.raw()?;
    let mut sent = hello_with(&stepped.token, Some(source));
    sent.extend_from_slice(then);
    send_raw(&mut back, &sent)?;
    stepped.turn_until(start, |endpoint| {
        endpoint.greeted() == 1 && endpoint.inputs_ended() == 0
    })?;
    assert_eq!(welcomed(&mut back)?, (source, true));
    Ok(back)
}

/// The next message of `stream`: the call it answers, and its envelope, or the code and the
/// text of its refusal.
fn answered(stream: &mut UnixStream) -> Result<(Option<u64>, String), Box<dyn Error>> {
    answer_of(&read_raw(stream)?)
}

/// Ends every job held, then turns until `stream` has something to read.
fn finish_then_read(
    stepped: &mut Stepped,
    registry: &Registry,
    jobs: &probe::HeldJobs,
    start: Instant,
    stream: &UnixStream,
) -> Outcome {
    jobs.finish(registry);
    stepped.turn_now(start)?;
    stepped.turn_until(start, |_| readable(stream))
}

#[test]
fn a_call_again_after_a_resume_finds_the_answer_that_came_late() -> Outcome {
    let settings = small_buffers(10);
    let unread = Duration::from_millis(u64::from(settings.write_timeout_ms));
    let (registry, jobs) = probe::registry()?;
    let mut stepped = Stepped::open_on(Arc::clone(&registry), settings)?;
    let start = Instant::now();
    // A call held by its job, its answer to come; then an answer the client never reads, which
    // cuts it.
    let mut first = stepped.raw()?;
    let mut messages = hello(&stepped.token);
    push_keyed(&mut messages, 1);
    push_call(
        &mut messages,
        2,
        "probe.text.get",
        &format!(r#"{{"bytes":{LARGER_THAN_THE_BUFFERS}}}"#),
    );
    send_raw(&mut first, &messages)?;
    stepped.turn_until(start, |endpoint| {
        endpoint.next_timeout(start) == Some(unread)
    })?;
    assert_eq!(jobs.given(), 1);
    stepped.turn_now(start + unread)?;
    let status = stepped.endpoint.handle().status();
    assert_eq!((status.cut_slow, status.open), (1, 0));
    let (source, _) = welcomed(&mut first)?;
    // A new connection takes the source back; then the answer of the job comes.
    let mut back = taken_back(&mut stepped, start, source, &[])?;
    jobs.finish(&registry);
    stepped.turn_now(start)?;
    // Called again with its key: the answer kept, never a second job.
    let mut again = Vec::new();
    push_keyed(&mut again, 3);
    send_raw(&mut back, &again)?;
    stepped.turn_until(start, |_| readable(&back) || jobs.given() > 1)?;
    assert_eq!(jobs.given(), 1);
    let (id, envelope) = answered(&mut back)?;
    assert_eq!(id, Some(3));
    assert!(envelope.contains("\"status\":\"done\""), "{envelope}");
    assert_eq!(stepped.endpoint.handle().status().unclaimed, 0);
    Ok(())
}

#[test]
fn a_resume_while_the_old_connection_waits_takes_its_source() -> Outcome {
    let (registry, jobs) = probe::registry()?;
    let mut stepped = Stepped::open_on(Arc::clone(&registry), LinkSettings::default())?;
    let start = Instant::now();
    // A call held by its job; the client sends its last byte while the call still waits.
    let mut sent = hello(&stepped.token);
    push_keyed(&mut sent, 1);
    let (mut first, source) = left_while_waiting(&mut stepped, start, &sent)?;
    assert_eq!(jobs.given(), 1);
    // The client comes back: its source is taken back, and the connection it left closed.
    let mut back = taken_back(&mut stepped, start, source, &[])?;
    assert_eq!(stepped.endpoint.handle().status().open, 1);
    assert!(ended(&mut first)?);
    // The answer of the job comes; called again with its key, the call never applies twice.
    jobs.finish(&registry);
    stepped.turn_now(start)?;
    let mut again = Vec::new();
    push_keyed(&mut again, 2);
    send_raw(&mut back, &again)?;
    stepped.turn_until(start, |_| readable(&back) || jobs.given() > 1)?;
    assert_eq!(jobs.given(), 1);
    assert_eq!(answered(&mut back)?.0, Some(2));
    Ok(())
}

#[test]
fn a_call_again_before_the_end_of_the_first_runs_it_once() -> Outcome {
    let (registry, jobs) = probe::registry()?;
    let mut stepped = Stepped::open_on(Arc::clone(&registry), LinkSettings::default())?;
    let start = Instant::now();
    let mut sent = hello(&stepped.token);
    push_keyed(&mut sent, 1);
    let (_first, source) = left_while_waiting(&mut stepped, start, &sent)?;
    assert_eq!(jobs.given(), 1);
    // Taken back, then called again while the first call still runs, then a quick call.
    let mut then = Vec::new();
    push_keyed(&mut then, 2);
    push_call(&mut then, 3, "command.status", "{}");
    let mut back = taken_back(&mut stepped, start, source, &then)?;
    // The quick call answered: the call again was taken before it, and joined the first.
    assert_eq!(answered(&mut back)?.0, Some(3));
    assert_eq!(jobs.given(), 1);
    // The job ends: the call again gets its answer, once.
    finish_then_read(&mut stepped, &registry, &jobs, start, &back)?;
    let (id, envelope) = answered(&mut back)?;
    assert_eq!(id, Some(2));
    assert!(envelope.contains("\"status\":\"done\""), "{envelope}");
    stepped.turn_now(start)?;
    assert!(!readable(&back));
    assert_eq!(jobs.given(), 1);
    assert_eq!(stepped.endpoint.handle().status().unclaimed, 0);
    Ok(())
}

/// Whether `envelope` is the refusal of a call again whose call already waits on its
/// connection: `busy`, worth retrying after the delay it says.
fn busy_again(envelope: &str) -> bool {
    envelope.contains(r#""code":"command.busy""#)
        && envelope.contains(r#""retryable":true"#)
        && envelope.contains("already waits on this connection")
        && envelope.contains(r#""retry_after_ms":"#)
}

#[test]
fn two_calls_again_with_one_key_one_waits_the_other_is_busy() -> Outcome {
    let (registry, jobs) = probe::registry()?;
    let mut stepped = Stepped::open_on(Arc::clone(&registry), LinkSettings::default())?;
    let start = Instant::now();
    let mut sent = hello(&stepped.token);
    push_keyed(&mut sent, 1);
    let (_first, source) = left_while_waiting(&mut stepped, start, &sent)?;
    let mut then = Vec::new();
    push_keyed(&mut then, 2);
    push_keyed(&mut then, 3);
    push_call(&mut then, 4, "command.status", "{}");
    let mut back = taken_back(&mut stepped, start, source, &then)?;
    // The first call again waits; the second is refused at once, before the quick call.
    let (id, refused) = answered(&mut back)?;
    assert_eq!(id, Some(3));
    assert!(busy_again(&refused), "{refused}");
    assert_eq!(answered(&mut back)?.0, Some(4));
    // The job ends: its answer is written once, to the call that waits.
    finish_then_read(&mut stepped, &registry, &jobs, start, &back)?;
    let (id, envelope) = answered(&mut back)?;
    assert_eq!(id, Some(2));
    assert!(envelope.contains("\"status\":\"done\""), "{envelope}");
    stepped.turn_now(start)?;
    assert!(!readable(&back));
    assert_eq!(jobs.given(), 1);
    Ok(())
}

#[test]
fn a_call_again_while_the_first_waits_on_its_connection_is_busy() -> Outcome {
    let (registry, jobs) = probe::registry()?;
    let mut stepped = Stepped::open_on(Arc::clone(&registry), LinkSettings::default())?;
    let start = Instant::now();
    let mut raw = stepped.raw()?;
    let mut sent = hello(&stepped.token);
    push_keyed(&mut sent, 1);
    send_raw(&mut raw, &sent)?;
    stepped.turn_until(start, |_| jobs.given() == 1)?;
    welcomed(&mut raw)?;
    // Called again, twice, while the first waits on this connection: refused each time, its key
    // still in flight, nothing run again.
    for id in [2, 3] {
        let mut again = Vec::new();
        push_keyed(&mut again, id);
        send_raw(&mut raw, &again)?;
        stepped.turn_until(start, |_| readable(&raw) || jobs.given() > 1)?;
        let (answered_id, refused) = answered(&mut raw)?;
        assert_eq!(answered_id, Some(id));
        assert!(busy_again(&refused), "{refused}");
        assert_eq!(jobs.given(), 1);
    }
    // The first answered; called again after, the answer kept.
    finish_then_read(&mut stepped, &registry, &jobs, start, &raw)?;
    let (id, first) = answered(&mut raw)?;
    assert_eq!(id, Some(1));
    assert!(first.contains("\"status\":\"done\""), "{first}");
    let mut after = Vec::new();
    push_keyed(&mut after, 4);
    send_raw(&mut raw, &after)?;
    stepped.turn_until(start, |_| readable(&raw) || jobs.given() > 1)?;
    let (id, kept) = answered(&mut raw)?;
    assert_eq!(id, Some(4));
    assert_eq!(kept, first);
    assert_eq!(jobs.given(), 1);
    Ok(())
}

#[test]
fn ten_thousand_calls_again_of_one_key_hold_one_wait() -> Outcome {
    // Fixed (structure): the calls again a client sends without waiting for their answers.
    const AGAIN: u64 = 10_000;
    let (registry, jobs) = probe::registry()?;
    let mut stepped = Stepped::open_on(Arc::clone(&registry), LinkSettings::default())?;
    let start = Instant::now();
    let raw = stepped.raw()?;
    let mut sent = hello(&stepped.token);
    push_keyed(&mut sent, 0);
    for id in 1..=AGAIN {
        push_keyed(&mut sent, id);
    }
    // Written at once, and read while the endpoint turns: each call again is refused, and the
    // calls that wait on the connection never pass one.
    let most = std::cell::Cell::new(0);
    let refused = while_turning_watched(
        &mut stepped,
        &raw,
        start,
        move |raw| {
            send_raw(raw, &sent)?;
            read_raw(raw)?;
            let mut refused = 0_u64;
            for _ in 0..AGAIN {
                let message = read_raw(raw)?;
                refused += u64::from(busy_again(&String::from_utf8_lossy(&message)));
            }
            Ok(refused)
        },
        |endpoint| most.set(most.get().max(endpoint.most_calls_waiting())),
    )?;
    assert_eq!(refused, AGAIN);
    assert_eq!(most.get(), 1);
    assert_eq!(jobs.given(), 1);
    // The job ends: one answer goes, to the first call, and nothing after it.
    finish_then_read(&mut stepped, &registry, &jobs, start, &raw)?;
    let mut raw = raw;
    assert_eq!(answered(&mut raw)?.0, Some(0));
    stepped.turn_now(start)?;
    assert!(!readable(&raw));
    Ok(())
}

/// Writes after `out` the call `id` of `command.call` naming `probe.text.run`, waiting for its
/// job, the key of these tests in its arguments, and in its header too when `in_header`.
fn push_by_name(out: &mut Vec<u8>, id: u64, in_header: bool) {
    let args = format!(r#"{{"name":"probe.text.run","args":{{"bytes":1}},"request_key":"{KEY}"}}"#);
    push_call_with(out, id, t3dd_command::CALL_BY_NAME, &args, |call| {
        call.wait_ms = WAITS_FOR_ITS_JOB_MS;
        call.request_key = in_header.then_some(KEY);
    });
}

/// A call by name under the key of these tests, carried as `in_header` says, called again while
/// the first waits on its connection: refused `busy` at once, whatever carries its key; the
/// command runs once, one call waits, and its answer goes once, to the first.
fn a_call_by_name_again_is_busy(in_header: bool) -> Outcome {
    let (registry, jobs) = probe::registry()?;
    let mut stepped = Stepped::open_on(Arc::clone(&registry), LinkSettings::default())?;
    let start = Instant::now();
    let mut raw = stepped.raw()?;
    let mut sent = hello(&stepped.token);
    push_by_name(&mut sent, 1, in_header);
    send_raw(&mut raw, &sent)?;
    stepped.turn_until(start, |_| jobs.given() == 1)?;
    welcomed(&mut raw)?;
    // Called again, then a quick call: the call again is answered first, refused.
    let mut again = Vec::new();
    push_by_name(&mut again, 2, in_header);
    push_call(&mut again, 3, "command.status", "{}");
    send_raw(&mut raw, &again)?;
    stepped.turn_until(start, |_| readable(&raw) || jobs.given() > 1)?;
    let (id, refused) = answered(&mut raw)?;
    assert_eq!(id, Some(2), "{refused}");
    assert!(busy_again(&refused), "{refused}");
    stepped.turn_until(start, |_| readable(&raw))?;
    assert_eq!(answered(&mut raw)?.0, Some(3));
    assert_eq!(stepped.endpoint.most_calls_waiting(), 1);
    assert_eq!(jobs.given(), 1);
    // The job ends: its answer goes once, to the first call.
    finish_then_read(&mut stepped, &registry, &jobs, start, &raw)?;
    let (id, envelope) = answered(&mut raw)?;
    assert_eq!(id, Some(1));
    assert!(envelope.contains("\"status\":\"done\""), "{envelope}");
    stepped.turn_now(start)?;
    assert!(!readable(&raw));
    assert_eq!(jobs.given(), 1);
    Ok(())
}

#[test]
fn a_call_by_name_again_with_its_inner_key_is_busy() -> Outcome {
    a_call_by_name_again_is_busy(false)
}

#[test]
fn a_call_again_with_both_keys_equal_is_busy() -> Outcome {
    a_call_by_name_again_is_busy(true)
}

#[test]
fn a_boundary_call_again_after_a_resume_is_applied_once() -> Outcome {
    let main = MAIN_TRACK.to_raw();
    let (registry, _main, _other) = two_tracks(main + 1)?;
    let mut stepped = Stepped::open_on(registry, LinkSettings::default())?;
    let start = Instant::now();
    // A game action queued for the boundary of its track, its answer to come with it.
    let mut sent = hello(&stepped.token);
    push_keyed_call(&mut sent, 1, "probe.step.run", r#"{"bytes":1}"#);
    let (_first, source) = left_while_waiting(&mut stepped, start, &sent)?;
    let mut then = Vec::new();
    push_keyed_call(&mut then, 2, "probe.step.run", r#"{"bytes":1}"#);
    push_call(&mut then, 3, "command.status", "{}");
    let mut back = taken_back(&mut stepped, start, source, &then)?;
    assert_eq!(answered(&mut back)?.0, Some(3));
    // Called again before the boundary: queued once, one place of its queue taken.
    assert_eq!(
        places_left(&mut stepped, start, main)?,
        u64::from(TRACK_PLACES) - 1
    );
    Ok(())
}

#[test]
fn a_busy_call_again_with_its_key_runs() -> Outcome {
    let mut settings = command_settings();
    settings.job_max_running = t3dd_command::settings::bounds::JOB_MAX_RUNNING_LEAST;
    let (registry, jobs) = probe::registry_with(&settings)?;
    let mut stepped = Stepped::open_on(Arc::clone(&registry), LinkSettings::default())?;
    let start = Instant::now();
    let mut raw = stepped.raw()?;
    // The one place of a job taken, the call under the key is refused, worth retrying.
    let mut sent = hello(&stepped.token);
    push_call_with(&mut sent, 1, "probe.text.run", r#"{"bytes":1}"#, |call| {
        call.wait_ms = WAITS_FOR_ITS_JOB_MS;
    });
    push_keyed(&mut sent, 2);
    send_raw(&mut raw, &sent)?;
    stepped.turn_until(start, |endpoint| endpoint.greeted() == 1)?;
    welcomed(&mut raw)?;
    let (id, refused) = answered(&mut raw)?;
    assert_eq!(id, Some(2));
    assert!(refused.contains(r#""code":"command.busy""#), "{refused}");
    finish_then_read(&mut stepped, &registry, &jobs, start, &raw)?;
    assert_eq!(answered(&mut raw)?.0, Some(1));
    // Called again as the refusal advises, with its key: it runs.
    let mut again = Vec::new();
    push_keyed(&mut again, 3);
    send_raw(&mut raw, &again)?;
    stepped.turn_until(start, |_| jobs.given() == 2 || readable(&raw))?;
    assert_eq!(jobs.given(), 2);
    finish_then_read(&mut stepped, &registry, &jobs, start, &raw)?;
    let (id, envelope) = answered(&mut raw)?;
    assert_eq!(id, Some(3));
    assert!(envelope.contains("\"status\":\"done\""), "{envelope}");
    Ok(())
}

#[test]
fn a_dry_run_then_the_call_with_one_key_applies() -> Outcome {
    let (registry, jobs) = probe::registry()?;
    let mut stepped = Stepped::open_on(Arc::clone(&registry), LinkSettings::default())?;
    let start = Instant::now();
    let mut raw = stepped.raw()?;
    let mut sent = hello(&stepped.token);
    push_call_with(&mut sent, 1, "probe.text.run", r#"{"bytes":1}"#, |call| {
        call.request_key = Some(KEY);
        call.dry_run = true;
    });
    send_raw(&mut raw, &sent)?;
    stepped.turn_until(start, |endpoint| endpoint.greeted() == 1)?;
    welcomed(&mut raw)?;
    assert_eq!(answered(&mut raw)?.0, Some(1));
    assert_eq!(jobs.given(), 0);
    // The call itself under the key of its dry run: applied.
    let mut call = Vec::new();
    push_keyed(&mut call, 2);
    send_raw(&mut raw, &call)?;
    stepped.turn_until(start, |_| jobs.given() > 0 || readable(&raw))?;
    assert_eq!(jobs.given(), 1);
    Ok(())
}

#[test]
fn a_late_answer_past_the_bound_is_kept_as_its_refusal() -> Outcome {
    let settings = LinkSettings {
        max_message_bytes: crate::MESSAGE_BYTES_LEAST,
        ..LinkSettings::default()
    };
    let (registry, jobs) = least_kept_registry()?;
    let mut stepped = Stepped::open_on(Arc::clone(&registry), settings)?;
    let start = Instant::now();
    // A call whose answer passes the bound of a message, which comes after the cut.
    let mut sent = hello(&stepped.token);
    let args = format!(r#"{{"bytes":{PAST_THE_LEAST}}}"#);
    push_keyed_call(&mut sent, 1, "probe.text.run", &args);
    let (_first, source) = left_while_waiting(&mut stepped, start, &sent)?;
    let mut back = taken_back(&mut stepped, start, source, &[])?;
    jobs.finish(&registry);
    stepped.turn_now(start)?;
    // Kept as its refusal, within what a key keeps: called again, said applied, never run.
    let mut again = Vec::new();
    push_keyed_call(&mut again, 2, "probe.text.run", &args);
    send_raw(&mut back, &again)?;
    stepped.turn_until(start, |_| readable(&back) || jobs.given() > 1)?;
    let (id, refused) = answered(&mut back)?;
    assert_eq!(id, Some(2));
    assert!(
        refused.starts_with("command.answer_too_large")
            && refused.contains(&advised_under(crate::MESSAGE_BYTES_LEAST)),
        "{refused}"
    );
    assert_eq!(jobs.given(), 1);
    Ok(())
}

#[test]
fn an_answer_past_the_bytes_of_the_keys_is_kept_as_its_refusal() -> Outcome {
    let (registry, jobs) = least_kept_registry()?;
    let mut stepped = Stepped::open_on(Arc::clone(&registry), LinkSettings::default())?;
    let start = Instant::now();
    let mut raw = stepped.raw()?;
    let mut sent = hello(&stepped.token);
    let args = format!(r#"{{"bytes":{PAST_THE_LEAST}}}"#);
    push_keyed_call(&mut sent, 1, "probe.text.run", &args);
    send_raw(&mut raw, &sent)?;
    stepped.turn_until(start, |_| jobs.given() == 1)?;
    welcomed(&mut raw)?;
    // Written whole, under the bound of a message, read while the endpoint writes it.
    jobs.finish(&registry);
    stepped.turn_now(start)?;
    let (id, envelope) = answer_of(&while_turning(&mut stepped, &raw, start, read_raw)?)?;
    assert_eq!(id, Some(1));
    assert!(envelope.contains("\"status\":\"done\""));
    // Past what a key keeps: kept as its refusal, said again, never run again.
    let mut again = Vec::new();
    push_keyed_call(&mut again, 2, "probe.text.run", &args);
    send_raw(&mut raw, &again)?;
    stepped.turn_until(start, |_| readable(&raw) || jobs.given() > 1)?;
    let (id, refused) = answered(&mut raw)?;
    assert_eq!(id, Some(2));
    assert!(
        refused.starts_with("command.answer_too_large") && refused.contains("do not call it again"),
        "{refused}"
    );
    assert_eq!(jobs.given(), 1);
    Ok(())
}

#[test]
fn an_answer_that_cannot_be_written_frees_no_key() -> Outcome {
    let (registry, jobs) = probe::registry()?;
    let mut stepped = Stepped::open_on(Arc::clone(&registry), LinkSettings::default())?;
    let start = Instant::now();
    let mut raw = stepped.raw()?;
    let mut sent = hello(&stepped.token);
    push_keyed_call(&mut sent, 1, "probe.number.run", r#"{"bytes":1}"#);
    send_raw(&mut raw, &sent)?;
    stepped.turn_until(start, |_| jobs.given() == 1)?;
    welcomed(&mut raw)?;
    finish_then_read(&mut stepped, &registry, &jobs, start, &raw)?;
    let (id, refused) = answered(&mut raw)?;
    assert_eq!(id, Some(1));
    assert!(refused.starts_with("command.io_failed"), "{refused}");
    // Called again with its key: the same refusal, from what the key kept; nothing runs again.
    let mut again = Vec::new();
    push_keyed_call(&mut again, 2, "probe.number.run", r#"{"bytes":1}"#);
    send_raw(&mut raw, &again)?;
    stepped.turn_until(start, |_| readable(&raw) || jobs.given() > 1)?;
    let (id, refused) = answered(&mut raw)?;
    assert_eq!(id, Some(2));
    assert!(refused.starts_with("command.io_failed"), "{refused}");
    assert_eq!(jobs.given(), 1);
    Ok(())
}

#[test]
fn a_late_answer_past_both_bounds_keeps_the_one_text() -> Outcome {
    // A key keeps less than a message holds, and the answer passes both.
    let settings = LinkSettings {
        max_message_bytes: PAST_THE_LEAST,
        ..LinkSettings::default()
    };
    let (registry, jobs) = least_kept_registry()?;
    let mut stepped = Stepped::open_on(Arc::clone(&registry), settings)?;
    let start = Instant::now();
    let mut sent = hello(&stepped.token);
    let args = format!(r#"{{"bytes":{PAST_THE_LEAST}}}"#);
    push_keyed_call(&mut sent, 1, "probe.text.run", &args);
    let (_first, source) = left_while_waiting(&mut stepped, start, &sent)?;
    let mut back = taken_back(&mut stepped, start, source, &[])?;
    jobs.finish(&registry);
    stepped.turn_now(start)?;
    // Called again: the one text, which advises the lower bound, never a read again that would
    // pass one.
    let mut again = Vec::new();
    push_keyed_call(&mut again, 2, "probe.text.run", &args);
    send_raw(&mut back, &again)?;
    stepped.turn_until(start, |_| readable(&back) || jobs.given() > 1)?;
    let (id, refused) = answered(&mut back)?;
    assert_eq!(id, Some(2));
    assert!(
        refused.starts_with("command.answer_too_large")
            && refused.contains(&advised_under(crate::MESSAGE_BYTES_LEAST)),
        "{refused}"
    );
    assert_eq!(jobs.given(), 1);
    Ok(())
}

/// What the refusal of an answer too long advises: a read again in parts under `most` bytes,
/// the lower bound of the endpoint.
fn advised_under(most: u64) -> String {
    format!("in parts smaller than {most} bytes")
}

/// A registry whose keys of request keep the least bytes (`command.request_keys_bytes`): an
/// answer past them is kept as a refusal.
fn least_kept_registry() -> Result<(Arc<Registry>, Arc<probe::HeldJobs>), Box<dyn Error>> {
    probe::registry_with(&t3dd_command::CommandSettingsValues {
        request_keys_bytes: t3dd_command::settings::bounds::REQUEST_KEYS_BYTES_LEAST,
        ..command_settings()
    })
}

/// Writes after `out` the call `id` of `probe.number.run` under the key of these tests, its
/// text past what a key keeps: an answer that cannot be written, whose writing passes the bytes
/// a key keeps before it fails.
fn push_unwritable(out: &mut Vec<u8>, id: u64) {
    push_keyed_call(
        out,
        id,
        "probe.number.run",
        &format!(r#"{{"bytes":{PAST_THE_LEAST}}}"#),
    );
}

/// Writes after `out` the quick call `id` under the key `key`.
fn push_quick(out: &mut Vec<u8>, id: u64, key: &'static str) {
    push_call_with(out, id, "probe.text.get", r#"{"bytes":1}"#, |call| {
        call.request_key = Some(key);
    });
}

#[test]
fn an_answer_that_cannot_be_written_is_kept_as_a_short_refusal() -> Outcome {
    let (registry, jobs) = least_kept_registry()?;
    let mut stepped = Stepped::open_on(Arc::clone(&registry), LinkSettings::default())?;
    let start = Instant::now();
    let mut raw = stepped.raw()?;
    // A quick call kept under its key, then a call whose answer cannot be written.
    let mut sent = hello(&stepped.token);
    push_quick(&mut sent, 1, "other");
    push_unwritable(&mut sent, 2);
    send_raw(&mut raw, &sent)?;
    stepped.turn_until(start, |_| jobs.given() == 1)?;
    welcomed(&mut raw)?;
    let quick = read_raw(&mut raw)?;
    finish_then_read(&mut stepped, &registry, &jobs, start, &raw)?;
    let (id, refused) = answered(&mut raw)?;
    assert_eq!(id, Some(2));
    assert!(refused.starts_with("command.io_failed"), "{refused}");
    // Called again: the short refusal kept, nothing run again; the other key kept too.
    let mut again = Vec::new();
    push_unwritable(&mut again, 3);
    push_quick(&mut again, 4, "other");
    send_raw(&mut raw, &again)?;
    stepped.turn_until(start, |_| readable(&raw) || jobs.given() > 1)?;
    let (id, refused) = answered(&mut raw)?;
    assert_eq!(id, Some(3));
    assert!(
        refused.starts_with("command.io_failed") && refused.contains("do not call it again"),
        "{refused}"
    );
    assert_eq!(jobs.given(), 1);
    stepped.turn_until(start, |_| readable(&raw))?;
    let (id, kept) = answered(&mut raw)?;
    assert_eq!(id, Some(4));
    assert_eq!(Some(kept), answer_of(&quick)?.1.into());
    Ok(())
}

#[test]
fn an_answer_that_cannot_be_written_after_a_cut_is_kept_as_a_short_refusal() -> Outcome {
    let (registry, jobs) = least_kept_registry()?;
    let mut stepped = Stepped::open_on(Arc::clone(&registry), LinkSettings::default())?;
    let start = Instant::now();
    // Its text within the bounds: its measure, which stops at the lower bound, reaches the
    // number that cannot be written.
    let mut sent = hello(&stepped.token);
    push_keyed_call(&mut sent, 1, "probe.number.run", r#"{"bytes":1}"#);
    let (_first, source) = left_while_waiting(&mut stepped, start, &sent)?;
    let mut back = taken_back(&mut stepped, start, source, &[])?;
    // Its answer comes after the cut, no call waiting for it: kept as its short refusal.
    jobs.finish(&registry);
    stepped.turn_now(start)?;
    let mut again = Vec::new();
    push_keyed_call(&mut again, 2, "probe.number.run", r#"{"bytes":1}"#);
    send_raw(&mut back, &again)?;
    stepped.turn_until(start, |_| readable(&back) || jobs.given() > 1)?;
    let (id, refused) = answered(&mut back)?;
    assert_eq!(id, Some(2));
    assert!(refused.starts_with("command.io_failed"), "{refused}");
    assert_eq!(jobs.given(), 1);
    Ok(())
}

/// Whether `envelope` is an answer `pending` without error, that names `job` to follow.
fn pending_with(envelope: &str, job: t3dd_command::JobId) -> Result<bool, Box<dyn Error>> {
    let mut text = [0_u8; t3dd_base::RAW_HANDLE_TEXT_BYTES];
    let bytes = job.write_text(&mut text);
    let job = std::str::from_utf8(&text[..bytes])?;
    Ok(envelope.contains("\"status\":\"pending\"")
        && envelope.contains("\"error\":null")
        && envelope.contains(&format!("\"job\":\"{job}\"")))
}

/// A call under the key of these tests whose job runs, answered first by a `pending` that
/// carries `partial`, its result so far, which cannot be kept whole: its caller reads `pending`
/// and the job, never a refusal, and so does a call again before the end; once the job ends, a
/// call again reads its end, and nothing ran twice.
fn a_pending_answer_gives_way_to_its_end(
    settings: LinkSettings,
    partial: Box<dyn t3dd_reflect::Reflect>,
) -> Outcome {
    let (registry, jobs) = least_kept_registry()?;
    let mut stepped = Stepped::open_on(Arc::clone(&registry), settings)?;
    let start = Instant::now();
    let mut raw = stepped.raw()?;
    let mut sent = hello(&stepped.token);
    push_keyed(&mut sent, 1);
    send_raw(&mut raw, &sent)?;
    stepped.turn_until(start, |_| jobs.given() == 1)?;
    welcomed(&mut raw)?;
    // Its `pending` at the deadline of its wait, with its result so far, then read.
    let job = jobs.first().ok_or("the job of the call is held")?;
    let mut pending = t3dd_command::Envelope::link_interrupted(t3dd_command::InvocationId::NONE);
    pending.status = t3dd_command::Status::Pending;
    pending.error = None;
    pending.job = Some(job);
    pending.result = Some(partial);
    pending.request_key = Some(KEY.to_owned());
    stepped.endpoint.route_to_the_call_that_waits(pending);
    stepped.turn_now(start)?;
    let (id, first) = answer_of(&while_turning(&mut stepped, &raw, start, read_raw)?)?;
    assert_eq!(id, Some(1));
    assert!(pending_with(&first, job)?, "{first}");
    // Called again while it runs: `pending`, and the job to follow.
    let mut again = Vec::new();
    push_keyed(&mut again, 2);
    send_raw(&mut raw, &again)?;
    stepped.turn_until(start, |_| readable(&raw) || jobs.given() > 1)?;
    let (id, kept) = answered(&mut raw)?;
    assert_eq!(id, Some(2));
    assert!(pending_with(&kept, job)?, "{kept}");
    // The job ends: its end replaces the `pending` kept.
    jobs.finish(&registry);
    stepped.turn_now(start)?;
    let mut after = Vec::new();
    push_keyed(&mut after, 3);
    send_raw(&mut raw, &after)?;
    stepped.turn_until(start, |_| readable(&raw) || jobs.given() > 1)?;
    let (id, end) = answered(&mut raw)?;
    assert_eq!(id, Some(3));
    assert!(end.contains("\"status\":\"done\""), "{end}");
    assert_eq!(jobs.given(), 1);
    Ok(())
}

#[test]
fn a_pending_answer_that_cannot_be_kept_gives_way_to_its_end() -> Outcome {
    a_pending_answer_gives_way_to_its_end(
        LinkSettings::default(),
        Box::new(probe::ProbeNumber {
            text: String::new(),
            value: f64::NAN,
        }),
    )
}

#[test]
fn a_pending_answer_too_long_to_send_gives_its_job() -> Outcome {
    let settings = LinkSettings {
        max_message_bytes: crate::MESSAGE_BYTES_LEAST,
        ..LinkSettings::default()
    };
    a_pending_answer_gives_way_to_its_end(
        settings,
        Box::new(probe::ProbeText {
            text: "a".repeat(usize::try_from(PAST_THE_LEAST)?),
        }),
    )
}

#[test]
fn a_pending_answer_past_the_bytes_of_the_keys_gives_way_to_its_end() -> Outcome {
    a_pending_answer_gives_way_to_its_end(
        LinkSettings::default(),
        Box::new(probe::ProbeText {
            text: "a".repeat(usize::try_from(PAST_THE_LEAST)?),
        }),
    )
}

#[test]
fn a_parked_call_again_after_a_cut_asks_a_person_again() -> Outcome {
    let (registry, _jobs) = probe::registry()?;
    let mut stepped = Stepped::open_on(Arc::clone(&registry), LinkSettings::default())?;
    let start = Instant::now();
    // A call that waits for a person, under a key; its client goes once told so.
    let mut first = stepped.raw()?;
    let mut sent = hello(&stepped.token);
    push_keyed_call(&mut sent, 1, "probe.text.remove", r#"{"bytes":1}"#);
    send_raw(&mut first, &sent)?;
    first.shutdown(Shutdown::Write)?;
    stepped.turn_until(start, |endpoint| {
        let status = endpoint.handle().status();
        status.accepted == 1 && status.open == 0
    })?;
    let (source, _) = welcomed(&mut first)?;
    let (id, asked) = answered(&mut first)?;
    assert_eq!(id, Some(1));
    assert!(asked.contains("command.needs_confirmation"), "{asked}");
    // Its source taken back, called again under the key: answered, a person asked again.
    let mut again = Vec::new();
    push_keyed_call(&mut again, 2, "probe.text.remove", r#"{"bytes":1}"#);
    let mut back = taken_back(&mut stepped, start, source, &again)?;
    stepped.turn_until(start, |_| readable(&back))?;
    let (id, asked) = answered(&mut back)?;
    assert_eq!(id, Some(2));
    assert!(asked.contains("command.needs_confirmation"), "{asked}");
    Ok(())
}

#[test]
fn a_joined_call_hears_the_expiry_of_its_parked_call_at_its_hour() -> Outcome {
    // The shortest time a person has to confirm, as its setting declares it.
    let mut settings = command_settings();
    settings.confirmation_ttl_ms = t3dd_command::settings::bounds::CONFIRMATION_TTL_MS_LEAST;
    let (registry, _jobs) = probe::registry_with(&settings)?;
    let served = serve_with(registry, LinkSettings::default(), |_| {})?;
    let mut client = served.client()?;
    let remove = ClientCall {
        request_key: Some(KEY),
        ..ClientCall::new("probe.text.remove", r#"{"bytes":1}"#)
    };
    let asked = client.call(&remove)?;
    assert!(
        text(&asked)?.contains("command.needs_confirmation"),
        "{}",
        text(&asked)?
    );
    // Called again without a cut, nothing else happening, waiting longer than a person has: it
    // joins the call parked, and hears its expiry at its hour.
    let joined = client.call(&ClientCall {
        wait_ms: WAITS_FOR_ITS_JOB_MS,
        ..remove
    })?;
    assert!(
        text(&joined)?.contains("command.confirmation_expired"),
        "{}",
        text(&joined)?
    );
    // Its key let go: a call again asks a person again, with a new token.
    let again = client.call(&remove)?;
    assert!(
        text(&again)?.contains("command.needs_confirmation"),
        "{}",
        text(&again)?
    );
    assert_ne!(again, asked);
    Ok(())
}

#[test]
fn a_joined_call_waits_its_own_bound_then_hears_its_first_runs_still() -> Outcome {
    // Fixed (structure): a wait far shorter than the time a person has to confirm.
    const SHORT_WAIT_MS: u32 = 20;
    let (registry, _jobs) = probe::registry()?;
    let served = serve_with(Arc::clone(&registry), LinkSettings::default(), |_| {})?;
    let mut client = served.client()?;
    let remove = ClientCall {
        request_key: Some(KEY),
        ..ClientCall::new("probe.text.remove", r#"{"bytes":1}"#)
    };
    let asked = client.call(&remove)?;
    assert!(
        text(&asked)?.contains("command.needs_confirmation"),
        "{}",
        text(&asked)?
    );
    // Called again with a wait of its own, which nobody answers: it waits it, then hears that its
    // first call runs still, worth retrying after the delay `busy` advises.
    let advised = format!(" in {} ms ", registry.retry_after_ms(MAIN_TRACK));
    let runs_still = |answer: &[u8]| -> Result<bool, Box<dyn Error>> {
        let answer = text(answer)?;
        Ok(answer.contains(r#""code":"command.timeout""#)
            && answer.contains(r#""retryable":true"#)
            && answer.contains("the first call of this key runs still")
            && answer.contains(&advised))
    };
    let started = Instant::now();
    let bounded = client.call(&ClientCall {
        wait_ms: SHORT_WAIT_MS,
        ..remove
    })?;
    assert!(started.elapsed() >= Duration::from_millis(u64::from(SHORT_WAIT_MS)));
    assert!(runs_still(&bounded)?, "{}", text(&bounded)?);
    // Called again with no wait: answered at once, the same way, never asking a person again.
    let at_once = client.call(&remove)?;
    assert!(runs_still(&at_once)?, "{}", text(&at_once)?);
    Ok(())
}

#[test]
fn a_joined_call_by_name_waits_the_bound_of_its_arguments() -> Outcome {
    // Fixed (structure): a wait far shorter than the time a person has to confirm, far longer
    // than an answer given at once.
    const ARGS_WAIT_MS: u32 = 200;
    let (registry, _jobs) = probe::registry()?;
    let served = serve_with(Arc::clone(&registry), LinkSettings::default(), |_| {})?;
    let mut client = served.client()?;
    // The key and the wait in the arguments of the call by name; none in its header.
    let args = format!(
        r#"{{"name":"probe.text.remove","args":{{"bytes":1}},"request_key":"{KEY}","wait_ms":{ARGS_WAIT_MS}}}"#
    );
    let by_name = ClientCall::new(t3dd_command::CALL_BY_NAME, &args);
    let asked = client.call(&by_name)?;
    assert!(
        text(&asked)?.contains("command.needs_confirmation"),
        "{}",
        text(&asked)?
    );
    // Called again the same way: it joins the call parked, waits the bound of its arguments,
    // then hears that its first call runs still.
    let started = Instant::now();
    let joined = client.call(&by_name)?;
    assert!(started.elapsed() >= Duration::from_millis(u64::from(ARGS_WAIT_MS)));
    let joined = text(&joined)?;
    assert!(
        joined.contains(r#""code":"command.timeout""#)
            && joined.contains("the first call of this key runs still"),
        "{joined}"
    );
    Ok(())
}

#[test]
fn a_joined_call_by_name_waits_the_longer_of_its_two_waits() -> Outcome {
    // Fixed (structure): a wait in the header far shorter than that of the arguments, which is
    // far shorter than the time a person has to confirm.
    const HEADER_WAIT_MS: u32 = 1;
    const ARGS_WAIT_MS: u32 = 200;
    let (registry, _jobs) = probe::registry()?;
    let served = serve_with(Arc::clone(&registry), LinkSettings::default(), |_| {})?;
    let mut client = served.client()?;
    let args = format!(
        r#"{{"name":"probe.text.remove","args":{{"bytes":1}},"request_key":"{KEY}","wait_ms":{ARGS_WAIT_MS}}}"#
    );
    let by_name = ClientCall {
        wait_ms: HEADER_WAIT_MS,
        ..ClientCall::new(t3dd_command::CALL_BY_NAME, &args)
    };
    let asked = client.call(&by_name)?;
    assert!(
        text(&asked)?.contains("command.needs_confirmation"),
        "{}",
        text(&asked)?
    );
    // Called again the same way: it waits the longer wait, that of its arguments, as the gate
    // reads it.
    let started = Instant::now();
    let joined = client.call(&by_name)?;
    assert!(started.elapsed() >= Duration::from_millis(u64::from(ARGS_WAIT_MS)));
    assert!(
        text(&joined)?.contains(r#""code":"command.timeout""#),
        "{}",
        text(&joined)?
    );
    Ok(())
}

/// Every refusal the keys of request make (`busy` of a call again, the `timeout` of a call again
/// joined, the short refusals kept in the place of an answer) is taken from `t3dd_command`, where
/// each is written once, as `t3dd_mcp` takes it: none is written again in the code of the link.
#[test]
fn each_refusal_of_a_key_is_written_once() -> Outcome {
    let sources = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("src");
    let again = t3dd_command::test_support::refusals_written_again(&sources)?;
    assert!(again.is_empty(), "{again:?}");
    Ok(())
}

#[test]
fn a_long_key_over_the_link_is_refused() -> Outcome {
    let (registry, jobs) = probe::registry()?;
    let served = serve_with(Arc::clone(&registry), LinkSettings::default(), |_| {})?;
    let mut client = served.client()?;
    let longest = usize::try_from(t3dd_command::REQUEST_KEY_MAX_BYTES)?;
    let key = "k".repeat(longest + 1);
    let keyed = ClientCall {
        request_key: Some(&key),
        wait_ms: WAITS_FOR_ITS_JOB_MS,
        ..ClientCall::new("probe.text.run", r#"{"bytes":1}"#)
    };
    let refused = client.call(&keyed)?;
    assert!(
        text(&refused)?.contains("command.invalid_arguments"),
        "{}",
        text(&refused)?
    );
    // Refused at the gate: nothing ran, and the refusal does not carry the key back.
    assert!(!text(&refused)?.contains(&key));
    assert_eq!(jobs.given(), 0);
    Ok(())
}

#[test]
fn the_sources_kept_follow_the_places_set_while_serving() -> Outcome {
    let opened = LinkSettings::default();
    let mut stepped = Stepped::open(opened.clone())?;
    let start = Instant::now();
    // Three clients greet, then go: their sources are kept for their keys.
    let clients = (0..3)
        .map(|_| {
            let mut stream = stepped.raw()?;
            send_raw(&mut stream, &hello(&stepped.token))?;
            Ok(stream)
        })
        .collect::<Result<Vec<_>, Box<dyn Error>>>()?;
    stepped.turn_until(start, |endpoint| endpoint.greeted() == 3)?;
    drop(clients);
    stepped.turn_until(start, |endpoint| endpoint.handle().status().open == 0)?;
    assert_eq!(stepped.endpoint.sources_kept(), 3);
    // Fewer places set while it serves: the oldest sources kept past them are forgotten at once.
    let fewer = LinkSettings {
        max_connections: 1,
        ..opened
    };
    assert!(stepped.endpoint.handle().set_live(&fewer));
    stepped.turn_until(start, |endpoint| endpoint.hot_changes_read() == 1)?;
    assert_eq!(stepped.endpoint.sources_kept(), 1);
    Ok(())
}
