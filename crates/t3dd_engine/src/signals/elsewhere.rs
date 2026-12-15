//! A system that sends no stop signal to a program (the Web): nothing is listened to.

use std::io;
use std::sync::Arc;

use super::SignalRoute;

/// Fixed (format): what the journal says the host listens to.
pub(super) const LISTENED: &str = "none";

/// Nothing listens.
pub(super) struct Listener;

/// Refuses: this system sends no stop signal.
pub(super) fn listen(_route: Arc<SignalRoute>) -> io::Result<Listener> {
    Err(io::Error::new(
        io::ErrorKind::Unsupported,
        "this system sends no stop signal to a program",
    ))
}
