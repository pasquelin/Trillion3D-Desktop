//! The console events under Windows: Ctrl+C, Ctrl+Break and the close of the console, heard by
//! `ctrlc`, whose handler only releases a count the thread of the library waits on; that thread
//! then runs the route of the host. The library installs its handler and its thread once per
//! process: each host puts its route in their place, and takes it back at the end of its stop.
//!
//! The close of the console asks the stop as the other events do, but the system ends the
//! process as soon as the handler returns, which the library does at once: the stop is not
//! awaited there (`core.md` amendment 52 says what a handler that waits needs).

use std::io;
use std::sync::{Arc, Mutex, OnceLock};

use super::{SignalOutcome, SignalRoute, lock};

/// Fixed (format): what the journal says the host listens to.
pub(super) const LISTENED: &str = "Ctrl+C, Ctrl+Break and the close of the console";

/// Fixed (format): the name of a console event, which the library does not tell apart.
const CONSOLE_EVENT: &str = "a console event (Ctrl+C, Ctrl+Break or the close of the console)";

/// Fixed (format): the code the system gives a console program ended by Ctrl+C, the code a
/// forced exit takes, and a console event while no host listens.
const CONSOLE_INTERRUPT_EXIT: i32 = 0xC000_013A_u32.cast_signed();

/// The route of the host that listens, if one does.
static ROUTE: Mutex<Option<Arc<SignalRoute>>> = Mutex::new(None);

/// Whether the library installed its handler, once per process: the refusal, in words.
static INSTALLED: OnceLock<Result<(), String>> = OnceLock::new();

/// The place of the route of the host, emptied at the end of its stop.
pub(super) struct Listener;

/// Listens to the console events for `route`.
pub(super) fn listen(route: Arc<SignalRoute>) -> io::Result<Listener> {
    INSTALLED
        .get_or_init(|| {
            ctrlc::try_set_handler(on_console_event).map_err(|refused| refused.to_string())
        })
        .clone()
        .map_err(io::Error::other)?;
    *lock(&ROUTE) = Some(route);
    Ok(Listener)
}

impl Drop for Listener {
    fn drop(&mut self) {
        *lock(&ROUTE) = None;
    }
}

/// A console event, on the thread of the library: the route of the host that listens, or, when
/// none does, the system's default, the process ended.
fn on_console_event() {
    let route = lock(&ROUTE).clone();
    let Some(route) = route else {
        std::process::exit(CONSOLE_INTERRUPT_EXIT);
    };
    if route.on_signal(CONSOLE_EVENT) == SignalOutcome::ExitNow {
        super::exit_now(CONSOLE_INTERRUPT_EXIT);
    }
}
