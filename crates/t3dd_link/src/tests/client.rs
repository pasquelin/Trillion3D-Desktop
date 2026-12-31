//! The client against a host played by the test: a read that runs out of time before an answer
//! keeps the connection, one that runs out within an answer breaks it, never reading a false
//! message; an attach to a host that never welcomes gives up.

use std::sync::mpsc;
use t3dd_base::test_support::Outcome;

use super::*;

/// Fixed (structure): how long a read of these tests waits for a host that, by the test's own
/// word, sends nothing meanwhile: its end is certain, never a race.
const SILENT_READ: Duration = Duration::from_millis(10);

/// Fixed (structure): the length of the envelope of the answers of the played host.
const ENVELOPE_BYTES: usize = 64;

/// Fixed (structure): the length of a name of a client past what the two buffers of a socket
/// hold together.
const GREETING_PAST_THE_SOCKETS: usize = 1 << 20;

/// Writes after `out` an answer to the call `id`, its envelope of `ENVELOPE_BYTES` bytes.
fn push_answer(out: &mut Vec<u8>, id: u64) {
    let mut answer = wire::start_answer(out, id);
    let body = answer.body();
    body.resize(body.len() + ENVELOPE_BYTES, b' ');
    assert!(answer.end(u64::MAX));
}

#[test]
fn a_read_that_runs_out_within_an_answer_breaks_the_link() -> Outcome {
    let played = PlayedHost::new("runs-out", LinkSettings::default().max_message_bytes)?;
    let (tell, told) = mpsc::channel::<()>();
    let (sent, heard) = mpsc::channel::<()>();
    let host = played.serve(move |stream| {
        welcome(stream)?;
        // Silent until the test says, then a whole answer.
        told.recv().map_err(std::io::Error::other)?;
        let mut whole = Vec::new();
        push_answer(&mut whole, 0);
        send_raw(stream, &whole)?;
        // Then the first half of an answer, and silence.
        told.recv().map_err(std::io::Error::other)?;
        let mut half = Vec::new();
        push_answer(&mut half, 1);
        half.truncate(half.len() / 2);
        send_raw(stream, &half)?;
        sent.send(()).map_err(std::io::Error::other)?;
        ended(stream)
    });
    let mut client = played.attach(&ClientIdentity::default())?;
    // No answer begun within the time of a read: said so, and the connection goes on.
    client.set_read_timeout(Some(SILENT_READ))?;
    assert!(matches!(client.receive(), Err(LinkError::TimedOut)));
    client.set_read_timeout(Some(READ_GUARD))?;
    tell.send(())?;
    assert_eq!(client.receive()?.id, Some(0));
    // An answer that stops halfway: the link is broken, never a message read from its middle.
    tell.send(())?;
    heard.recv()?;
    client.set_read_timeout(Some(SILENT_READ))?;
    assert!(matches!(client.receive(), Err(LinkError::Interrupted)));
    // The client closed the connection: the host reads its end while the client still lives.
    assert!(host.join().map_err(|_| "the played host panicked")??);
    drop(client);
    Ok(())
}

#[test]
fn a_busy_refusal_before_the_greeting_is_written_is_read() -> Outcome {
    let played = PlayedHost::new("busy", LinkSettings::default().max_message_bytes)?;
    // A host whose every place is taken: it refuses at once, and closes, reading nothing.
    let host = played.serve_unread(|stream| {
        let mut refusal = Vec::new();
        wire::write_refused(&mut refusal, None, "command.busy", "every place is taken");
        send_raw(stream, &refusal)?;
        Ok(true)
    });
    // A greeting longer than what the sockets hold: its write fails once the host is gone, and
    // what the host said is read all the same.
    let identity = ClientIdentity {
        client: "c".repeat(GREETING_PAST_THE_SOCKETS),
        ..ClientIdentity::default()
    };
    let attached = played.attach(&identity);
    assert!(host.join().map_err(|_| "the played host panicked")??);
    assert!(
        matches!(&attached, Err(LinkError::Refused { code, .. }) if code == "command.busy"),
        "{attached:?}"
    );
    Ok(())
}

/// A host that refused and closed before the client bounds its attach — which some systems
/// then refuse — is read all the same: the client hears the refusal, never waiting.
#[test]
fn a_busy_refusal_of_a_host_gone_before_the_bound_is_read() -> Outcome {
    let (client_side, mut host_side) = UnixStream::pair()?;
    let mut refusal = Vec::new();
    wire::write_refused(&mut refusal, None, "command.busy", "every place is taken");
    send_raw(&mut host_side, &refusal)?;
    drop(host_side);
    let identity = ClientIdentity {
        wait: Some(READ_GUARD),
        ..ClientIdentity::default()
    };
    let attached = LinkClient::greet_on(client_side, &[], &identity);
    assert!(
        matches!(&attached, Err(LinkError::Refused { code, .. }) if code == "command.busy"),
        "{attached:?}"
    );
    Ok(())
}

/// A host that answers then closes before the client bounds its reads — which macOS then refuses as
/// an input not valid — is read all the same, whether the attach was bounded or not; then the
/// connection is said cut, and a wait of zero stays an error of the caller. Fault this test is made to
/// see: the refusal of macOS given as it came, « bounding a read: Invalid argument ».
#[test]
fn an_answer_of_a_host_gone_before_the_bound_is_read_then_the_link_is_cut() -> Outcome {
    for wait in [None, Some(READ_GUARD)] {
        let (client_side, mut host_side) = UnixStream::pair()?;
        let mut said = Vec::new();
        wire::write_welcome(&mut said, 1, false, 1, None);
        push_answer(&mut said, 0);
        send_raw(&mut host_side, &said)?;
        drop(host_side);
        let identity = ClientIdentity {
            wait,
            ..ClientIdentity::default()
        };
        let mut client = LinkClient::greet_on(client_side, &[], &identity)?;
        let answer = client.answer_within(0, READ_GUARD);
        assert!(answer.is_ok(), "{wait:?}: {answer:?}");
        let cut = client.answer_within(1, READ_GUARD);
        assert!(
            matches!(cut, Err(LinkError::Interrupted)),
            "{wait:?}: {cut:?}"
        );
        let zero = client.set_read_timeout(Some(Duration::ZERO));
        assert!(
            matches!(&zero, Err(LinkError::Io { error, .. })
                if error.kind() == std::io::ErrorKind::InvalidInput),
            "{wait:?}: {zero:?}"
        );
    }
    Ok(())
}

/// A wait of zero is refused before any connection, on the socket of the Unix domain as over
/// TCP: the same error, of reaching the host.
#[test]
fn a_wait_of_zero_is_refused_before_the_connection() -> Outcome {
    let played = PlayedHost::new("zero-wait", LinkSettings::default().max_message_bytes)?;
    let identity = ClientIdentity {
        wait: Some(Duration::ZERO),
        ..ClientIdentity::default()
    };
    let attached = played.attach(&identity);
    assert!(
        matches!(
            &attached,
            Err(LinkError::Io { what: "reaching the host", error })
                if error.kind() == std::io::ErrorKind::InvalidInput
        ),
        "{attached:?}"
    );
    Ok(())
}

/// Only a bound refused as an input not valid, with a wait that is not zero, is read as a host
/// gone; a wait of zero, or any other refusal, is an error of the attach.
#[test]
fn only_a_bound_refused_on_a_closed_socket_is_read_as_a_host_gone() {
    use std::io::{Error as IoError, ErrorKind};

    use crate::client::closed_by_its_host;

    let wait = Duration::from_millis(1);
    let not_valid = IoError::from(ErrorKind::InvalidInput);
    assert!(closed_by_its_host(Some(wait), &not_valid));
    assert!(closed_by_its_host(None, &not_valid));
    assert!(!closed_by_its_host(Some(Duration::ZERO), &not_valid));
    for other in [
        ErrorKind::PermissionDenied,
        ErrorKind::OutOfMemory,
        ErrorKind::Other,
    ] {
        assert!(!closed_by_its_host(Some(wait), &IoError::from(other)));
    }
}

#[test]
fn an_attach_to_a_host_that_never_welcomes_gives_up() -> Outcome {
    let played = PlayedHost::new("silent", LinkSettings::default().max_message_bytes)?;
    // A host that reads the greeting, then says nothing until the client goes.
    let host = played.serve(ended);
    let identity = ClientIdentity {
        wait: Some(SILENT_READ),
        ..ClientIdentity::default()
    };
    let attached = played.attach(&identity);
    assert!(
        matches!(attached, Err(LinkError::NotWelcomed)),
        "{attached:?}"
    );
    assert!(host.join().map_err(|_| "the played host panicked")??);
    Ok(())
}

/// A call that waits for an answer the host never sends ends `Interrupted` as soon as another
/// thread cuts its connection: what the tool `t3dd` does to its relayed calls when it stops.
#[test]
fn a_connection_cut_from_another_thread_ends_the_call_that_waits() -> Outcome {
    let played = PlayedHost::new("cut", LinkSettings::default().max_message_bytes)?;
    let host = played.serve(|stream| {
        welcome(stream)?;
        ended(stream)
    });
    let mut client = played.attach(&ClientIdentity::default())?;
    client.set_read_timeout(Some(READ_GUARD))?;
    let cutter = client.cutter()?;
    let waiting = std::thread::spawn(move || client.call(&ClientCall::new("a.b.get", "{}")));
    cutter.cut();
    let ended_call = waiting.join().map_err(|_| "the thread of the call fell")?;
    assert!(
        matches!(ended_call, Err(LinkError::Interrupted)),
        "{ended_call:?}"
    );
    // The played host reads to the end of the connection, whatever the call left in it.
    let _read = host.join().map_err(|_| "the played host fell")??;
    Ok(())
}
