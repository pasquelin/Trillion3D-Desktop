//! The stop signals on the systems of the Unix family: `SIGTERM`, `SIGINT`, `SIGHUP`, heard by
//! `signal-hook`, whose handler only raises the mark of the signal and writes one byte in a pipe
//! the thread of the signals reads (no allocation, no lock, what a handler may do). A signal the
//! launcher ignores (`nohup`, a command started in the background by a shell without a
//! terminal) stays ignored: its disposition is read once, before any handler of the engine.

use std::io;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex, OnceLock};
use std::thread::JoinHandle;

use signal_hook::consts::{SIGHUP, SIGINT, SIGTERM};
use signal_hook::iterator::{Handle, Signals};

use super::{SignalOutcome, SignalRoute, lock};

/// Fixed (format): the stop signals the engine may listen to.
const STOP_SIGNALS: [i32; 3] = [SIGTERM, SIGINT, SIGHUP];

/// Fixed (format): what the journal says the host listens to.
pub(super) const LISTENED: &str =
    "SIGTERM, SIGINT and SIGHUP, but those the launcher of the program ignores";

/// Fixed (format): the name of the thread of the signals, outside the scheduler (`core.md`
/// amendment 53): it outlives the stop of the scheduler.
const THREAD_NAME: &str = "t3dd-stop-signals";

/// Fixed (format): what a shell adds to the number of the signal that ended a process, the code
/// a forced exit takes.
const SHELL_SIGNAL_BASE: i32 = 128;

/// What the process sets up once, before the first host listens: the stop signals its launcher
/// did not ignore, and the mark that gives them back the system's default while no host listens.
struct ProcessSignals {
    /// The stop signals the engine listens to: those the launcher did not ignore.
    listened: Vec<i32>,
    /// Raised, a listened signal ends the process as if nothing had been registered; none when
    /// the system refused that registration.
    no_host: Option<Arc<AtomicBool>>,
}

/// Set up once per process, at the first listening.
static PROCESS: OnceLock<ProcessSignals> = OnceLock::new();

/// The hosts that listen: the system's default comes back once none does.
static LISTENING_HOSTS: Mutex<usize> = Mutex::new(0);

/// The thread of the signals and what closes its listening.
pub(super) struct Listener {
    handle: Handle,
    thread: Option<JoinHandle<()>>,
}

/// Listens to the stop signals for `route`, on a thread of its own.
pub(super) fn listen(route: Arc<SignalRoute>) -> io::Result<Listener> {
    let process = PROCESS.get_or_init(set_up_the_process);
    let mut signals = Signals::new(&process.listened)?;
    let handle = signals.handle();
    let spawned = std::thread::Builder::new()
        .name(THREAD_NAME.to_owned())
        .spawn(move || {
            for signal in signals.forever() {
                if route.on_signal(name(signal)) == SignalOutcome::ExitNow {
                    route.exit_now(SHELL_SIGNAL_BASE.saturating_add(signal));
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
    let mut hosts = lock(&LISTENING_HOSTS);
    *hosts = hosts.saturating_add(1);
    if let Some(no_host) = &process.no_host {
        no_host.store(false, Ordering::SeqCst);
    }
    drop(hosts);
    Ok(Listener {
        handle,
        thread: Some(thread),
    })
}

impl Drop for Listener {
    fn drop(&mut self) {
        // The system's default first, once no other host listens: a signal from now on ends the
        // process; then the listening closed, the thread ended, its registrations let go.
        let mut hosts = lock(&LISTENING_HOSTS);
        *hosts = hosts.saturating_sub(1);
        if *hosts == 0
            && let Some(no_host) = PROCESS.get().and_then(|process| process.no_host.as_ref())
        {
            no_host.store(true, Ordering::SeqCst);
        }
        drop(hosts);
        self.handle.close();
        if let Some(thread) = self.thread.take() {
            let _ended = thread.join();
        }
    }
}

/// Reads which stop signals the launcher ignores, before any handler of the engine is
/// installed, then registers, for the others, the system's default while the mark is raised;
/// the mark kept down for good when the system refuses one.
fn set_up_the_process() -> ProcessSignals {
    let mut listened = Vec::with_capacity(STOP_SIGNALS.len());
    for signal in STOP_SIGNALS {
        match t3dd_unix_signal_disposition::is_ignored(signal) {
            Ok(true) => t3dd_journal::journal!(
                info,
                "engine",
                "{} is ignored by the launcher of the program: it stays ignored",
                name(signal)
            ),
            Ok(false) => listened.push(signal),
            Err(refused) => {
                t3dd_journal::journal!(
                    warn,
                    "engine",
                    "the disposition of {} is not read, the engine listens to it: {}",
                    name(signal),
                    refused.to_string()
                );
                listened.push(signal);
            }
        }
    }
    let no_host = Arc::new(AtomicBool::new(true));
    for &signal in &listened {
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
            return ProcessSignals {
                listened,
                no_host: None,
            };
        }
    }
    ProcessSignals {
        listened,
        no_host: Some(no_host),
    }
}

/// The name of a stop signal, as the journal says it.
fn name(signal: i32) -> &'static str {
    signal_hook::low_level::signal_name(signal).unwrap_or("a stop signal")
}
