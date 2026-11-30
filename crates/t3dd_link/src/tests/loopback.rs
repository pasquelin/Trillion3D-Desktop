//! The loopback of TCP: the path of a system without a socket of the Unix domain in the
//! loop, tried here by `link.local_transport = tcp`. It listens on the machine alone.

use std::net::Ipv4Addr;

use super::*;
use crate::LocalTransport;

/// The settings of the loopback alone.
fn loopback() -> LinkSettings {
    LinkSettings {
        local_transport: LocalTransport::Tcp,
        ..LinkSettings::default()
    }
}

#[test]
fn a_greeted_client_calls_over_the_loopback() -> Outcome {
    let served = serve(loopback())?;
    assert!(matches!(
        served.announcement.transport,
        AnnouncedTransport::Tcp(_)
    ));
    // The token is asked here too.
    let wrong = SessionToken::draw()?;
    assert!(matches!(
        LinkClient::attach(&served.announcement, &wrong),
        Err(LinkError::Refused { code, .. }) if code == "command.permission_denied"
    ));
    let mut client = served.client()?;
    let envelope = client.call(&ClientCall::new("session.info", "{}"))?;
    assert!(
        text(&envelope)?.contains("\"status\":\"done\""),
        "{}",
        text(&envelope)?
    );
    assert_eq!(served.handle.status().open, 1);
    Ok(())
}

#[test]
fn the_loopback_listens_on_127_0_0_1_only() -> Outcome {
    let stepped = Stepped::open(loopback())?;
    let address = stepped
        .endpoint
        .loopback_address()
        .ok_or("the endpoint listens on the loopback")?;
    assert_eq!(address.ip(), Ipv4Addr::LOCALHOST);
    assert_ne!(address.port(), 0);
    assert_eq!(
        stepped.endpoint.announcement().transport,
        AnnouncedTransport::Tcp(address.port())
    );
    Ok(())
}

#[test]
fn the_loopback_writes_without_delay() -> Outcome {
    let mut stepped = Stepped::open(loopback())?;
    let announcement = stepped.endpoint.announcement().clone();
    let token = stepped.token.clone();
    // The client attaches on a thread of its own while the test turns the endpoint.
    let client = std::thread::spawn(move || LinkClient::attach(&announcement, &token));
    let start = Instant::now();
    stepped.turn_until(start, |endpoint| endpoint.greeted() == 1)?;
    let client = client.join().map_err(|_| "the client panicked")??;
    assert!(client.sends_at_once());
    assert_eq!(stepped.endpoint.loopback_sending_at_once(), 1);
    Ok(())
}
