//! The stop signals on the systems of the Unix family: `SIGTERM`, `SIGINT`, `SIGHUP`, heard by
//! `signal-hook`, whose handler only raises the mark of the signal and writes one byte in a pipe
//! the thread of the signals reads (no allocation, no lock, what a handler may do).

use std::io;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, OnceLock};
use std::thread::JoinHandle;

use signal_hook::consts::{SIGHUP, SIGINT, SIGTERM};
use signal_hook::iterator::{Handle, Signals};

use super::{SignalOutcome, SignalRoute};

/// Fixed (format): the stop signals listened to.
const STOP_SIGNALS: [i32; 3] = [SIGTERM, SIGINT, SIGHUP];

/// Fixed (format): what the journal says the host listens to.
pub(super) const LISTENED: &str = "SIGTERM, SIGINT and SIGHUP";

/// Fixed (format): the name of the thread of the signals, outside the scheduler (`core.md`
/// amendment 52): it outlives the stop of the scheduler.
const THREAD_NAME: &str = "t3dd-stop-signals";

/// Fixed (format): what a shell adds to the number of the signal that ended a process, the code
/// a forced exit takes.
const SHELL_SIGNAL_BASE: i32 = 128;

/// The mark that gives back the system's default to the stop signals while no host listens:
/// raised, a stop signal ends the process as if nothing had been registered. Registered once
/// per process; none when the system refused it.
static NO_HOST_LISTENS: OnceLock<Option<Arc<AtomicBool>>> = OnceLock::new();

/// The thread of the signals and what closes its listening.
pub(super) struct Listener {
    handle: Handle,
    thread: Option<JoinHandle<()>>,
    no_host: Option<Arc<AtomicBool>>,
}

/// Listens to the stop signals for `route`, on a thread of its own.
pub(super) fn listen(route: Arc<SignalRoute>) -> io::Result<Listener> {
    let no_host = NO_HOST_LISTENS.get_or_init(default_while_no_host).clone();
    let mut signals = Signals::new(STOP_SIGNALS)?;
    let handle = signals.handle();
    let spawned = std::thread::Builder::new()
        .name(THREAD_NAME.to_owned())
        .spawn(move || {
            for signal in signals.forever() {
                if route.on_signal(name(signal)) == SignalOutcome::ExitNow {
                    super::exit_now(SHELL_SIGNAL_BASE.saturating_add(signal));
                }
            }
        });
    let thread = match spawned {
        Ok(thread) => thread,
        Err(refused) => {
            handle.close();
            return Err(refused);
        }
    };
    if let Some(no_host) = &no_host {
        no_host.store(false, Ordering::SeqCst);
    }
    Ok(Listener {
        handle,
        thread: Some(thread),
        no_host,
    })
}

impl Drop for Listener {
    fn drop(&mut self) {
        // The system's default first: a signal from now on ends the process, the host being
        // done; then the listening closed, the thread ended, its registrations let go.
        if let Some(no_host) = &self.no_host {
            no_host.store(true, Ordering::SeqCst);
        }
        self.handle.close();
        if let Some(thread) = self.thread.take() {
            let _ended = thread.join();
        }
    }
}

/// Registers, once per process, the system's default for each stop signal while the mark is
/// raised; none, the mark kept down for good, when the system refuses one.
fn default_while_no_host() -> Option<Arc<AtomicBool>> {
    let no_host = Arc::new(AtomicBool::new(true));
    for signal in STOP_SIGNALS {
        if let Err(refused) =
            signal_hook::flag::register_conditional_default(signal, Arc::clone(&no_host))
        {
            no_host.store(false, Ordering::SeqCst);
            t3dd_journal::journal!(
                warn,
                "engine",
                "the default of {} is not given back once the host stops: {}",
                name(signal),
                refused.to_string()
            );
            return None;
        }
    }
    Some(no_host)
}

/// The name of a stop signal, as the journal says it.
fn name(signal: i32) -> &'static str {
    match signal {
        SIGTERM => "SIGTERM",
        SIGINT => "SIGINT",
        SIGHUP => "SIGHUP",
        _ => "a stop signal",
    }
}
