//! A client that reads slowly, or not at all: what the endpoint holds for it stays about one
//! answer, and it is cut only when it takes nothing for `link.write_timeout_ms`. The deadlines
//! are reached by the clock of the test, never waited for.

use std::io::Read as _;
use std::sync::atomic::AtomicUsize;

use super::*;

/// Fixed (structure): the length of the text of an answer, far larger than the buffers of a
/// connection.
const ANSWER_TEXT_BYTES: u32 = 64 * 1024;

/// Fixed (structure): the calls a client that reads nothing sends at once.
const CALLS_UNREAD: u64 = 16;

/// The settings of a connection whose buffers are the least the setting admits.
fn small_buffers(write_timeout_ms: u32) -> LinkSettings {
    LinkSettings {
        write_timeout_ms,
        socket_buffer_bytes: crate::SOCKET_BUFFER_LEAST,
        ..LinkSettings::default()
    }
}

/// A greeting, then `calls` calls of a text of `bytes` bytes.
fn greeting_and_texts(token: &SessionToken, calls: u64, bytes: u32) -> Vec<u8> {
    let mut messages = hello(token);
    let args = format!(r#"{{"bytes":{bytes}}}"#);
    for id in 0..calls {
        push_call(&mut messages, id, "probe.text.get", &args);
    }
    messages
}

/// Writes `sent` to `raw`, then reads the welcome and `answers` answers, on a thread of its own
/// while the endpoint turns at `start`, which the thread wakes once done: the length of the
/// longest answer. A message longer than the buffers is written while the endpoint reads it.
fn read_while_turning(
    stepped: &mut Stepped,
    raw: &UnixStream,
    sent: Vec<u8>,
    answers: u64,
    start: Instant,
) -> Result<usize, Box<dyn Error>> {
    let read = Arc::new(AtomicUsize::new(0));
    let longest = Arc::new(AtomicUsize::new(0));
    let reader = {
        let (read, longest) = (Arc::clone(&read), Arc::clone(&longest));
        let mut raw = raw.try_clone()?;
        let waker = stepped.endpoint.handle().outbound_waker();
        std::thread::spawn(move || -> std::io::Result<()> {
            send_raw(&mut raw, &sent)?;
            read_raw(&mut raw)?;
            for _ in 0..answers {
                longest.fetch_max(read_raw(&mut raw)?.len(), Ordering::Relaxed);
                read.fetch_add(1, Ordering::Relaxed);
            }
            waker.wake();
            Ok(())
        })
    };
    let all = usize::try_from(answers)?;
    stepped.turn_until(start, |_| read.load(Ordering::Relaxed) == all)?;
    reader.join().map_err(|_| "the reader panicked")??;
    Ok(longest.load(Ordering::Relaxed))
}

#[test]
fn a_long_message_gives_back_its_room() -> Outcome {
    let settings = small_buffers(60_000);
    let room = usize::try_from(settings.socket_buffer_bytes)?;
    let (registry, _jobs) = probe::registry()?;
    let mut stepped = Stepped::open_on(registry, settings)?;
    let raw = stepped.raw()?;
    // A call whose arguments, and whose answer, are far longer than the room kept.
    let long = usize::try_from(16 * ANSWER_TEXT_BYTES)?;
    let mut messages = hello(&stepped.token);
    let args = format!(r#"{{"bytes":{long}{}}}"#, " ".repeat(long));
    push_call(&mut messages, 1, "probe.text.get", &args);
    let start = Instant::now();
    assert!(read_while_turning(&mut stepped, &raw, messages, 1, start)? > long);
    // Read, answered and written: what each took past the room is given back.
    let (inbox, outbox) = (
        stepped.endpoint.largest_inbox(),
        stepped.endpoint.largest_outbox(),
    );
    assert!(
        inbox <= room && outbox <= room,
        "{inbox} and {outbox} bytes held for {room}"
    );
    Ok(())
}

#[test]
fn a_client_that_reads_nothing_holds_one_answer() -> Outcome {
    let settings = small_buffers(60_000);
    let unread = Duration::from_millis(u64::from(settings.write_timeout_ms));
    let (registry, _jobs) = probe::registry()?;
    let mut stepped = Stepped::open_on(registry, settings)?;
    let mut raw = stepped.raw()?;
    send_raw(
        &mut raw,
        &greeting_and_texts(&stepped.token, CALLS_UNREAD, ANSWER_TEXT_BYTES),
    )?;
    // Blocked: an answer waits unread, its deadline the bound of the setting.
    let start = Instant::now();
    stepped.turn_until(start, |endpoint| {
        endpoint.next_timeout(start) == Some(unread)
    })?;
    let held = stepped.endpoint.largest_unsent();
    // Every answer read, none lost: while its client read nothing, the endpoint held no more
    // than about one answer.
    let answer = read_while_turning(&mut stepped, &raw, Vec::new(), CALLS_UNREAD, start)?;
    assert!(
        held <= 2 * answer,
        "{held} bytes held for answers of {answer}"
    );
    assert_eq!(stepped.endpoint.handle().status().cut_slow, 0);
    drop(raw);
    Ok(())
}

#[test]
fn a_client_that_reads_slowly_is_not_cut() -> Outcome {
    let settings = small_buffers(10);
    let unread = Duration::from_millis(u64::from(settings.write_timeout_ms));
    let (registry, _jobs) = probe::registry()?;
    let mut stepped = Stepped::open_on(registry, settings)?;
    let mut raw = stepped.raw()?;
    send_raw(
        &mut raw,
        &greeting_and_texts(&stepped.token, 1, 16 * ANSWER_TEXT_BYTES),
    )?;
    let start = Instant::now();
    stepped.turn_until(start, |endpoint| {
        endpoint.next_timeout(start) == Some(unread)
    })?;
    // The client takes a part, then the bound passes: the endpoint writes on, and counts from
    // the last byte taken.
    let mut part = vec![0_u8; usize::try_from(ANSWER_TEXT_BYTES)?];
    let took = raw.read(&mut part)?;
    assert!(took > 0);
    let later = start + unread;
    stepped.turn_until(later, |endpoint| {
        endpoint.next_timeout(later) == Some(unread) || endpoint.handle().status().cut_slow > 0
    })?;
    let status = stepped.endpoint.handle().status();
    assert_eq!((status.cut_slow, status.open), (0, 1));
    // Nothing more taken for the bound: cut.
    stepped.turn_now(later + unread)?;
    let status = stepped.endpoint.handle().status();
    assert_eq!((status.cut_slow, status.open), (1, 0));
    Ok(())
}
