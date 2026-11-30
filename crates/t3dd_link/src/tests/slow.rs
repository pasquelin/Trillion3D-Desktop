//! A client that reads slowly, or not at all: what the endpoint holds for it stays about one
//! answer, and it is cut only when it takes nothing for `link.write_timeout_ms`. The deadlines
//! are reached by the clock of the test, never waited for.

use std::cell::Cell;
use std::io::Read as _;

use super::*;

/// Fixed (structure): the length of the text of an answer, far larger than the buffers of a
/// connection.
const ANSWER_TEXT_BYTES: u32 = 64 * 1024;

/// Fixed (structure): the calls a client that reads nothing sends at once.
const CALLS_UNREAD: u64 = 16;

/// A greeting, then `calls` calls of a text of `bytes` bytes.
fn greeting_and_texts(token: &SessionToken, calls: u64, bytes: u32) -> Vec<u8> {
    let mut messages = hello(token);
    let args = format!(r#"{{"bytes":{bytes}}}"#);
    for id in 0..calls {
        push_call(&mut messages, id, "probe.text.get", &args);
    }
    messages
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
fn the_buffers_of_the_system_keep_their_room() -> Outcome {
    use nix::sys::socket::{getsockopt, sockopt};

    // 0: the buffers of the system. The room kept is the buffer it holds for a socket, never
    // the least the setting asks of it.
    let settings = LinkSettings {
        socket_buffer_bytes: 0,
        ..LinkSettings::default()
    };
    let mut stepped = Stepped::open(settings)?;
    let mut raw = stepped.raw()?;
    send_raw(&mut raw, &hello(&stepped.token))?;
    let start = Instant::now();
    stepped.turn_until(start, |endpoint| endpoint.greeted() == 1)?;
    let (ours, _theirs) = UnixStream::pair()?;
    let system = u64::try_from(getsockopt(&ours, sockopt::SndBuf)?)?;
    let room = usize::try_from(system.max(crate::SOCKET_BUFFER_LEAST))?;
    assert_eq!(stepped.endpoint.largest_room(), room);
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
    let held = Cell::new(0);
    let watch = |endpoint: &Endpoint| held.set(held.get().max(endpoint.largest_unsent()));
    stepped.turn_until(start, |endpoint| {
        watch(endpoint);
        endpoint.next_timeout(start) == Some(unread)
    })?;
    // Every answer read, none lost: while its client read nothing, and at every turn while it
    // read, the endpoint held no more than one answer, and the welcome it had not taken yet.
    let answer = while_turning_watched(
        &mut stepped,
        &raw,
        start,
        |raw| {
            read_raw(raw)?;
            let mut longest = 0;
            for _ in 0..CALLS_UNREAD {
                longest = longest.max(read_raw(raw)?.len());
            }
            Ok(longest)
        },
        watch,
    )?;
    let mut welcome = Vec::new();
    wire::write_welcome(&mut welcome, u32::MAX, true, u64::MAX);
    let one = answer + wire::LENGTH_PREFIX_BYTES + welcome.len();
    assert!(
        held.get() <= one,
        "{} bytes held for one of {one}",
        held.get()
    );
    assert_eq!(stepped.endpoint.handle().status().cut_slow, 0);
    drop(raw);
    Ok(())
}

#[test]
fn a_blocked_connection_still_reads_the_next_call() -> Outcome {
    let settings = small_buffers(60_000);
    let (registry, _jobs) = probe::registry()?;
    let mut stepped = Stepped::open_on(registry, settings)?;
    let raw = stepped.raw()?;
    // A call whose answer the buffers cannot hold, then a call longer than them, both written
    // before anything is read, as a relay of several agents does: the host reads the second
    // while its answer to the first waits.
    let long = 16 * ANSWER_TEXT_BYTES;
    let mut sent = greeting_and_texts(&stepped.token, 1, long);
    let spaces = " ".repeat(usize::try_from(long)?);
    push_call(
        &mut sent,
        1,
        "probe.text.get",
        &format!(r#"{{"bytes":1}}{spaces}"#),
    );
    let start = Instant::now();
    while_turning(&mut stepped, &raw, start, move |raw| send_raw(raw, &sent))?;
    // Both answered, in order, and the client never cut.
    let answer = read_while_turning(&mut stepped, &raw, Vec::new(), 2, start)?;
    assert!(answer > usize::try_from(long)?);
    assert_eq!(stepped.endpoint.handle().status().cut_slow, 0);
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
