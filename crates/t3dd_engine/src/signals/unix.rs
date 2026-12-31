//! The stop signals on the systems of the Unix family: `SIGTERM`, `SIGINT`, `SIGHUP`, heard by
//! `signal-hook`, whose handler only raises the mark of the signal and writes one byte in a pipe
//! the thread of the signals reads (no allocation, no lock, what a handler may do). `SIGHUP` or
//! `SIGINT` ignored by the launcher (`nohup`, a command started in the background by a shell
//! without a terminal) stays ignored: their disposition is read once, before any handler of the
//! engine. `SIGTERM` is always listened to, so that a supervisor can stop the engine in order.

use std::io;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex, OnceLock};
use std::thread::JoinHandle;

use t3dd_base::sync::MutexThroughPoison;

use signal_hook::SigId;
use signal_hook::consts::{SIGHUP, SIGINT, SIGTERM};
use signal_hook::iterator::{Handle, Signals};

use super::{SignalOutcome, SignalRoute};

/// The stop signals the engine always listens to, even ignored by the launcher, so that a
/// supervisor stops the engine in order (`docs/specs/P1-coeur-du-moteur/001-socle-du-moteur-et-reglages/001-core-sommaire-et-validation.md`).
const ALWAYS_LISTENED: &[i32] = &[SIGTERM];

/// The stop signals the engine listens to unless the launcher ignores them, as Go does by default
/// (`docs/specs/P1-coeur-du-moteur/001-socle-du-moteur-et-reglages/001-core-sommaire-et-validation.md`).
const LISTENED_UNLESS_IGNORED: &[i32] = &[SIGINT, SIGHUP];

/// Fixed (format): what the journal says the host listens to.
pub(super) const LISTENED: &str =
    "SIGTERM, and SIGINT and SIGHUP unless the launcher of the program ignores them";

/// Fixed (format): the name of the thread of the signals, outside the scheduler (`docs/specs/P1-coeur-du-moteur/001-socle-du-moteur-et-reglages/001-core-sommaire-et-validation.md`):
/// it outlives the stop of the scheduler.
const THREAD_NAME: &str = "t3dd-stop-signals";

/// Fixed (format): what a shell adds to the number of the signal that ended a process, the code
/// a forced exit takes.
const SHELL_SIGNAL_BASE: i32 = 128;

/// What the process sets up once, before the first host listens: the stop signals the engine
/// listens to, and the mark that gives those the launcher did not ignore back the system's
/// default while no host listens.
struct ProcessSignals {
    /// The stop signals the engine listens to: `SIGTERM`, and those the launcher did not ignore.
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

/// Listens to the stop signals for `route`, on a thread of its own. The host is counted, and the
/// system's default put down, before the signals are registered: no signal ends the process while
/// the host takes them; a refusal counts the host out again.
pub(super) fn listen(route: Arc<SignalRoute>) -> io::Result<Listener> {
    let process = PROCESS.get_or_init(set_up_the_process);
    host_listens(process);
    let registered = Signals::new(&process.listened);
    let mut signals = match registered {
        Ok(signals) => signals,
        Err(refused) => {
            host_leaves();
            return Err(refused);
        }
    };
    let handle = signals.handle();
    let spawned = std::thread::Builder::new()
        .name(THREAD_NAME.to_owned())
        .spawn(move || {
            for signal in signals.forever() {
                let code = SHELL_SIGNAL_BASE.saturating_add(signal);
                let runs = route.runs_ended();
                match route.on_signal(name(signal)) {
                    SignalOutcome::StopAsked => route.bound_the_stop(name(signal), runs, code),
                    SignalOutcome::StopEnded => {}
                    SignalOutcome::ExitNow => route.exit_now(code),
                }
            }
        });
    let thread = match spawned {
        Ok(thread) => thread,
        Err(refused) => {
            handle.close();
            host_leaves();
            return Err(refused);
        }
    };
    Ok(Listener {
        handle,
        thread: Some(thread),
    })
}

/// The stop signals the engine listens to in this process, as the first listening read them:
/// `SIGTERM`, and `SIGINT` and `SIGHUP` unless the launcher ignores them; none before a host
/// listened.
pub(super) fn listened() -> Vec<i32> {
    PROCESS
        .get()
        .map(|process| process.listened.clone())
        .unwrap_or_default()
}

/// A host listens: counted, and the system's default put down.
fn host_listens(process: &ProcessSignals) {
    let mut hosts = LISTENING_HOSTS.locked();
    *hosts = hosts.saturating_add(1);
    if let Some(no_host) = &process.no_host {
        no_host.store(false, Ordering::SeqCst);
    }
}

/// A host no longer listens: counted out, and the system's default given back once none does.
fn host_leaves() {
    let mut hosts = LISTENING_HOSTS.locked();
    *hosts = hosts.saturating_sub(1);
    if *hosts == 0
        && let Some(no_host) = PROCESS.get().and_then(|process| process.no_host.as_ref())
    {
        no_host.store(true, Ordering::SeqCst);
    }
}

impl Drop for Listener {
    fn drop(&mut self) {
        // The system's default first, once no other host listens: a signal from now on ends the
        // process; then the listening closed, the thread ended, its registrations let go.
        host_leaves();
        self.handle.close();
        if let Some(thread) = self.thread.take() {
            let _ended = thread.join();
        }
    }
}

/// Reads whether the launcher ignores each stop signal, before any handler of the engine is
/// installed: `SIGINT` and `SIGHUP` ignored stay ignored; `SIGTERM` ignored is listened to all
/// the same, but its default is not given back once the last host stops, so that it is ignored
/// again rather than ending the process. Then registers, for the signals not ignored at the
/// launch, the system's default while the mark is raised; when the system refuses one, the
/// registrations made are taken back and no default is given back.
fn set_up_the_process() -> ProcessSignals {
    let mut listened = Vec::with_capacity(ALWAYS_LISTENED.len() + LISTENED_UNLESS_IGNORED.len());
    let mut default_back = Vec::with_capacity(listened.capacity());
    for &signal in ALWAYS_LISTENED {
        listened.push(signal);
        if ignored_at_launch(signal) {
            t3dd_journal::journal!(
                info,
                crate::CHANNEL,
                "{} is ignored by the launcher of the program: the engine listens to it, and leaves it ignored once it stops",
                name(signal)
            );
        } else {
            default_back.push(signal);
        }
    }
    for &signal in LISTENED_UNLESS_IGNORED {
        if ignored_at_launch(signal) {
            t3dd_journal::journal!(
                info,
                crate::CHANNEL,
                "{} is ignored by the launcher of the program: it stays ignored",
                name(signal)
            );
        } else {
            listened.push(signal);
            default_back.push(signal);
        }
    }
    let mark = Arc::new(AtomicBool::new(true));
    let mut registered: Vec<SigId> = Vec::with_capacity(default_back.len());
    for &signal in &default_back {
        match signal_hook::flag::register_conditional_default(signal, Arc::clone(&mark)) {
            Ok(id) => registered.push(id),
            Err(refused) => {
                for id in registered {
                    let _taken_back = signal_hook::low_level::unregister(id);
                }
                t3dd_journal::journal!(
                    warn,
                    crate::CHANNEL,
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
    }
    ProcessSignals {
        listened,
        no_host: Some(mark),
    }
}

/// Whether the launcher ignores `signal`; a disposition the system does not give is said in the
/// journal and taken as not ignored, the engine listening to the signal.
fn ignored_at_launch(signal: i32) -> bool {
    t3dd_unix_signal_disposition::is_ignored(signal).unwrap_or_else(|refused| {
        t3dd_journal::journal!(
            warn,
            crate::CHANNEL,
            "the disposition of {} is not read, the engine listens to it: {}",
            name(signal),
            refused.to_string()
        );
        false
    })
}

/// The name of a stop signal, as the journal says it.
fn name(signal: i32) -> &'static str {
    signal_hook::low_level::signal_name(signal).unwrap_or("a stop signal")
}
