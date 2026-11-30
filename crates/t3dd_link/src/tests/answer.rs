//! `link.max_message_bytes` bounds the messages both ways: an answer past it is not written,
//! and says that its call ran; a client reads no message past the bound it was announced.

use std::os::unix::net::UnixListener;

use super::*;

/// Fixed (structure): a bound of a message far under the whole catalogue of the foundation,
/// over every other message of these tests.
const SMALL_BOUND: u64 = 4096;

/// The settings whose bound of a message is small.
fn small() -> LinkSettings {
    LinkSettings {
        max_message_bytes: SMALL_BOUND,
        ..LinkSettings::default()
    }
}

/// A call of the whole catalogue: its answer passes the small bound.
fn whole_catalogue(request_key: Option<&str>) -> ClientCall<'_> {
    ClientCall {
        request_key,
        ..ClientCall::new("command.get_catalog", r#"{"format":"full"}"#)
    }
}

#[test]
fn an_answer_past_the_bound_says_the_call_ran() -> Outcome {
    let served = serve(small())?;
    let mut client = served.client()?;
    let refused = |outcome: Result<Vec<u8>, LinkError>| match outcome {
        Err(LinkError::Refused { code, message }) => {
            code == "link.answer_too_large" && message.contains("applied")
        }
        _ => false,
    };
    assert!(refused(client.call(&whole_catalogue(Some("k-1")))));
    // Called again with its key: the same refusal, from the result kept.
    assert!(refused(client.call(&whole_catalogue(Some("k-1")))));
    // The connection goes on.
    client.call(&ClientCall::new("command.status", "{}"))?;
    Ok(())
}

#[test]
fn an_answer_past_the_bound_leaves_a_small_buffer() -> Outcome {
    let mut stepped = Stepped::open(small())?;
    let mut raw = stepped.raw()?;
    let mut messages = hello(&stepped.token);
    let header = CallHeader {
        id: 1,
        name: "command.get_catalog".to_owned(),
        track: None,
        dry_run: false,
        wait_ms: 0,
        request_key: None,
    };
    assert!(wire::write_call(
        &mut messages,
        &header,
        r#"{"format":"full"}"#,
        u64::MAX
    ));
    send_raw(&mut raw, &messages)?;
    let start = Instant::now();
    stepped.turn_until(start, |endpoint| endpoint.greeted() == 1)?;
    // The room of the answer taken back: no more than the bound and the head of an answer.
    let mut scratch = Vec::new();
    let mut answer = wire::start_answer(&mut scratch, header.id);
    answer.body();
    let room = usize::try_from(SMALL_BOUND)? + answer.head_bytes();
    let held = stepped.endpoint.largest_outbox();
    assert!(held <= room, "{held} bytes held for a bound of {room}");
    assert!(matches!(
        wire::read_to_client(&read_raw(&mut raw)?)?,
        ToClient::Welcome { .. }
    ));
    assert!(matches!(
        wire::read_to_client(&read_raw(&mut raw)?)?,
        ToClient::Refused { id: Some(1), code, .. } if code == "link.answer_too_large"
    ));
    Ok(())
}

#[test]
fn the_client_refuses_a_message_past_the_announced_bound() -> Outcome {
    let scratch = Scratch::new("bound")?;
    let socket = scratch.0.join("h.sock");
    let listener = UnixListener::bind(&socket)?;
    let token = SessionToken::draw()?;
    let announcement = HostAnnouncement {
        wire: WIRE.to_owned(),
        pid: std::process::id(),
        host: "game".to_owned(),
        project: "demo".to_owned(),
        transport: AnnouncedTransport::Unix(socket),
        token_file: scratch.0.join("h.token"),
        max_message_bytes: SMALL_BOUND,
    };
    // A host that welcomes, then announces a message past the bound, and reads what follows.
    let host = std::thread::spawn(move || -> std::io::Result<usize> {
        let (mut stream, _) = listener.accept()?;
        stream.set_read_timeout(Some(READ_GUARD))?;
        read_raw(&mut stream)?;
        let mut out = Vec::new();
        wire::write_welcome(&mut out, 1, false, 1);
        wire::prefix(
            &mut out,
            u32::try_from(SMALL_BOUND + 1).map_err(std::io::Error::other)?,
        );
        send_raw(&mut stream, &out)?;
        let mut rest = Vec::new();
        stream.read_to_end(&mut rest)
    });
    let mut client = LinkClient::attach(&announcement, &token)?;
    client.set_read_timeout(Some(READ_GUARD))?;
    assert!(matches!(
        client.receive(),
        Err(LinkError::TooLarge { bytes, most })
            if bytes == SMALL_BOUND + 1 && most == SMALL_BOUND
    ));
    // The client closed the connection while it still lives: the host reads the end.
    let read = host.join().map_err(|_| "the host of the test panicked")??;
    assert_eq!(read, 0);
    drop(client);
    Ok(())
}
