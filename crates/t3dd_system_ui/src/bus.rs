//! The bus of the session of Linux, as the boxes of files and the notifications reach the desktop: the
//! connection made in a bounded time, whether the bus has a service, and why one does not answer.

use core::time::Duration;
use std::io::ErrorKind;
use std::sync::Arc;

use zbus::Connection;
use zbus::connection::Builder;
use zbus::fdo::{self, DBusProxy};
use zbus::names::WellKnownName;

use crate::sleeper::{Sleeper, ended_within};

/// Why a service of the desktop did not do what it was asked.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(crate) enum BusRefusal {
    /// Nobody serves it, it could not start, or it has no such part.
    Absent,
    /// It did not answer in time.
    Silent,
    /// It refused.
    Refused,
}

/// The connection to `bus`, made `within`, as each question it asks then is answered; none once `over`,
/// read again after each wake of `sleeper`.
///
/// `zbus` bounds the questions alone: a bus that takes the connection and never speaks would hold it for
/// ever. Polled out of `zbus::block_on`, a connection is read by a thread of `zbus`, one for the process.
pub(crate) fn connection(
    bus: Builder<'_>,
    sleeper: &Sleeper,
    over: impl Fn() -> bool,
    within: Duration,
) -> Option<zbus::Result<Connection>> {
    let made = sleeper.unless(over, bus.method_timeout(within).build());
    ended_within(within, made).unwrap_or_else(|| {
        let late = std::io::Error::from(ErrorKind::TimedOut);
        Some(Err(zbus::Error::InputOutput(Arc::new(late))))
    })
}

/// Whether a program has the name `service` on `connection`, or the bus may start one; starts none.
pub(crate) async fn is_named(connection: &Connection, service: &str) -> fdo::Result<bool> {
    let bus = DBusProxy::new(connection).await?;
    let name = WellKnownName::try_from(service)?;
    if bus.name_has_owner(name.into()).await? {
        return Ok(true);
    }
    let startable = bus.list_activatable_names().await?;
    Ok(startable.iter().any(|name| name.as_str() == service))
}

/// Why a service did not answer, by the error the bus gave.
pub(crate) fn refusal_of(error: &zbus::Error) -> BusRefusal {
    match error {
        zbus::Error::InputOutput(error) if error.kind() == ErrorKind::TimedOut => {
            BusRefusal::Silent
        }
        zbus::Error::FDO(error) => match **error {
            fdo::Error::ZBus(ref error) => refusal_of(error),
            fdo::Error::NoReply(_) | fdo::Error::Timeout(_) | fdo::Error::TimedOut(_) => {
                BusRefusal::Silent
            }
            fdo::Error::ServiceUnknown(_)
            | fdo::Error::NameHasNoOwner(_)
            | fdo::Error::UnknownObject(_)
            | fdo::Error::UnknownInterface(_)
            | fdo::Error::UnknownMethod(_)
            | fdo::Error::SpawnExecFailed(_)
            | fdo::Error::SpawnChildExited(_)
            | fdo::Error::SpawnChildSignaled(_)
            | fdo::Error::SpawnFailed(_)
            | fdo::Error::SpawnServiceNotFound(_) => BusRefusal::Absent,
            _ => BusRefusal::Refused,
        },
        _ => BusRefusal::Refused,
    }
}

#[cfg(test)]
mod tests {
    use t3dd_base::test_support::{TEST_PAUSE, TEST_WAIT_LIMIT};

    use super::*;

    /// A service that is not here, one that does not answer and one that refuses are told apart.
    #[test]
    fn each_refusal_of_the_bus_has_its_name() {
        let of = |error| refusal_of(&zbus::Error::FDO(Box::new(error)));
        let why = String::new;
        for absent in [
            fdo::Error::ServiceUnknown(why()),
            fdo::Error::UnknownInterface(why()),
            fdo::Error::SpawnChildExited(why()),
        ] {
            assert_eq!(of(absent), BusRefusal::Absent);
        }
        let late = std::io::Error::from(ErrorKind::TimedOut);
        let late = zbus::Error::InputOutput(Arc::new(late));
        assert_eq!(refusal_of(&late), BusRefusal::Silent);
        assert_eq!(of(fdo::Error::ZBus(late)), BusRefusal::Silent);
        assert_eq!(of(fdo::Error::AccessDenied(why())), BusRefusal::Refused);
    }

    /// A bus that takes the connection and never speaks holds nothing for ever: the delay of a question
    /// is that of the connection too.
    /// Fault seen failing: the connection made without a delay.
    #[test]
    fn a_bus_that_never_speaks_is_given_up() {
        let place = std::env::temp_dir().join(format!("t3dd-silent-bus-{}", std::process::id()));
        let _left = std::fs::remove_file(&place);
        let bus = std::os::unix::net::UnixListener::bind(&place)
            .unwrap_or_else(|error| panic!("the bus: {error}"));
        let address = format!("unix:path={}", place.display());
        let (says, heard) = std::sync::mpsc::channel();
        std::thread::spawn(move || {
            let session = Builder::address(address.as_str());
            let made = connection(session, &Sleeper::default(), || false, TEST_PAUSE);
            let why = made.map(|made| made.err().map(|error| refusal_of(&error)));
            let _heard = says.send(why);
        });
        let why = heard.recv_timeout(TEST_WAIT_LIMIT);
        drop(bus);
        let _gone = std::fs::remove_file(&place);
        assert_eq!(why, Ok(Some(Some(BusRefusal::Silent))), "given up in time");
    }
}
