//! The console events under Windows: Ctrl+C, Ctrl+Break and the close of the console, heard by
//! `ctrlc`, whose handler only releases a count the thread of the library waits on; that thread
//! then runs the routes of the hosts that listen. The library installs its handler and its thread
//! once per process: each host adds its route to the list, and takes it back at the end of its
//! stop; with no route left, an event ends the process as the system would.
//!
//! The close of the console asks the stop as the other events do, but the system ends the
//! process as soon as the handler returns, which the library does at once: the stop is not
//! awaited there (`docs/specs/P1-coeur-du-moteur/001-socle-du-moteur-et-reglages/001-core-sommaire-et-validation.md` says what a handler that waits needs).

use std::io;
use std::sync::{Arc, Mutex, OnceLock};

use t3dd_base::sync::MutexThroughPoison;

use super::{SignalOutcome, SignalRoute};

/// Fixed (format): what the journal says the host listens to.
pub(super) const LISTENED: &str = "Ctrl+C, Ctrl+Break and the close of the console";

/// Fixed (format): the name of a console event, which the library does not tell apart.
const CONSOLE_EVENT: &str = "a console event (Ctrl+C, Ctrl+Break or the close of the console)";

/// Fixed (format): the code the system gives a console program ended by Ctrl+C, the code a
/// forced exit takes, and a console event while no host listens.
const CONSOLE_INTERRUPT_EXIT: i32 = 0xC000_013A_u32.cast_signed();

/// The routes of the hosts that listen.
static ROUTES: Mutex<Vec<Arc<SignalRoute>>> = Mutex::new(Vec::new());

/// Whether the library installed its handler, once per process: the refusal, in words.
static INSTALLED: OnceLock<Result<(), String>> = OnceLock::new();

/// The route of a host in the list, taken back at the end of its stop.
pub(super) struct Listener(Arc<SignalRoute>);

/// Listens to the console events for `route`.
pub(super) fn listen(route: Arc<SignalRoute>) -> io::Result<Listener> {
    INSTALLED
        .get_or_init(|| {
            ctrlc::try_set_handler(on_console_event).map_err(|refused| refused.to_string())
        })
        .clone()
        .map_err(io::Error::other)?;
    ROUTES.locked().push(Arc::clone(&route));
    Ok(Listener(route))
}

impl Drop for Listener {
    fn drop(&mut self) {
        ROUTES.locked().retain(|route| !Arc::ptr_eq(route, &self.0));
    }
}

/// A console event, on the thread of the library: every host that listens asks its stop first,
/// so that none waits behind another; then only the hosts whose stop already went on wait for its
/// end, and the first whose delay passes ends the process. When no host listens, the system's
/// default: the process ends.
fn on_console_event() {
    let routes = ROUTES.locked().clone();
    if routes.is_empty() {
        std::process::exit(CONSOLE_INTERRUPT_EXIT);
    }
    let during_a_stop: Vec<&Arc<SignalRoute>> = routes
        .iter()
        .filter(|route| {
            let runs = route.runs_ended();
            let asked = route.ask_or_note(CONSOLE_EVENT);
            if asked {
                route.bound_the_stop(CONSOLE_EVENT, runs, CONSOLE_INTERRUPT_EXIT);
            }
            !asked
        })
        .collect();
    for route in during_a_stop {
        if route.wait_for_the_end(CONSOLE_EVENT) == SignalOutcome::ExitNow {
            route.exit_now(CONSOLE_INTERRUPT_EXIT);
        }
    }
}
