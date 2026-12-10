//! The stop signals of the system (`docs/design/core.md` amendment 52): `SIGTERM`, `SIGINT` and
//! `SIGHUP` on the systems of the Unix family, the console events under Windows. The first asks
//! the stop in order, as `engine.stop` does; a second one during the stop ends the process once
//! `engine.stop.second_signal_exit_ms` has passed, unless the stop ended first.
//!
//! What the system calls when a signal comes only raises a mark and wakes a thread, without an
//! allocation or a lock — the library of each system does that part, `signal-hook` on Unix,
//! `ctrlc` under Windows —; the thread woken asks the stop through the request of the host
//! ([`StopAsk`]), which tells the conductor or wakes the loop of a host without a track. The
//! watch lives from the start of the host to the end of its stop, past the stop of its
//! scheduler, so that a stop that hangs anywhere can be ended by a second signal.

#[cfg(unix)]
mod unix;
#[cfg(unix)]
use unix as system;

#[cfg(windows)]
mod windows;
#[cfg(windows)]
use windows as system;

#[cfg(not(any(unix, windows)))]
mod elsewhere;
#[cfg(not(any(unix, windows)))]
use elsewhere as system;

#[cfg(test)]
mod tests;

use std::sync::atomic::{AtomicU32, Ordering};
use std::sync::{Arc, Condvar, Mutex, MutexGuard, PoisonError, Weak};
use std::time::Duration;

use t3dd_command::Registry;

use crate::ExitCause;
use crate::engine_commands::StopAsk;
use crate::settings::foundation::StopSettings;

/// What a stop signal led to.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum SignalOutcome {
    /// The first signal: the stop in order is asked.
    StopAsked,
    /// A later signal, and the stop ended within the delay: nothing more to do.
    StopEnded,
    /// A later signal, and the stop did not end within the delay: the process ends now.
    ExitNow,
}

/// What the stop signals of the system do to a host, whatever the system: shared by the watch of
/// the host and by the thread that hears the signals.
pub(crate) struct SignalRoute {
    /// The registry of commands of the host, whose request of the stop the first signal raises;
    /// let go once the stop has begun, so that the thread of the signals never holds the
    /// registry while the stop ends it on the thread of the facade.
    commands: Mutex<Weak<Registry>>,
    /// `engine.stop.second_signal_exit_ms`, read at the start of the host.
    exit_after_ms: u32,
    /// The signals heard so far.
    heard: AtomicU32,
    /// Whether the stop of the host has ended.
    ended: Mutex<bool>,
    /// Told when the stop of the host ends.
    end_told: Condvar,
}

impl SignalRoute {
    /// The route of the host whose registry is `commands`, `exit_after_ms` the delay of
    /// `engine.stop.second_signal_exit_ms`.
    pub(crate) fn new(commands: Weak<Registry>, exit_after_ms: u32) -> Self {
        Self {
            commands: Mutex::new(commands),
            exit_after_ms,
            heard: AtomicU32::new(0),
            ended: Mutex::new(false),
            end_told: Condvar::new(),
        }
    }

    /// What the stop signal `signal` does: the first asks the stop in order; a later one waits
    /// for the end of the stop, `engine.stop.second_signal_exit_ms` at most, and says whether the
    /// process must end now. Called on the thread that hears the signals, never by the system's
    /// handler: it may write the journal and wait.
    pub(crate) fn on_signal(&self, signal: &str) -> SignalOutcome {
        if self.heard.fetch_add(1, Ordering::AcqRel) == 0 {
            t3dd_journal::journal!(
                warn,
                "engine",
                "the system asks the stop ({}): the engine stops in order, as engine.stop does; a second signal ends the process {} ms after it (engine.stop.second_signal_exit_ms)",
                signal,
                self.exit_after_ms
            );
            let commands = lock(&self.commands).upgrade();
            if let Some(ask) = commands
                .as_deref()
                .and_then(t3dd_command::published::<StopAsk>)
            {
                let _first = ask.ask(ExitCause::Asked);
            }
            return SignalOutcome::StopAsked;
        }
        t3dd_journal::journal!(
            warn,
            "engine",
            "a second stop signal ({}) during the stop: the process ends in {} ms if the stop has not ended",
            signal,
            self.exit_after_ms
        );
        let wait = Duration::from_millis(u64::from(self.exit_after_ms));
        let (ended, _waited) = self
            .end_told
            .wait_timeout_while(lock(&self.ended), wait, |ended| !*ended)
            .unwrap_or_else(PoisonError::into_inner);
        if *ended {
            return SignalOutcome::StopEnded;
        }
        t3dd_journal::journal!(
            error,
            "engine",
            "the stop did not end {} ms after the second signal ({}): the process ends now, its stop not done",
            self.exit_after_ms,
            signal
        );
        SignalOutcome::ExitNow
    }

    /// The stop has begun: a signal from now on asks nothing of the registry, which it no longer
    /// holds.
    fn stop_asking(&self) {
        *lock(&self.commands) = Weak::new();
    }

    /// The stop of the host has ended: a signal waiting for it returns at once.
    fn end(&self) {
        *lock(&self.ended) = true;
        self.end_told.notify_all();
    }
}

/// The watch of the stop signals of the system, held by a host from its start to the end of its
/// stop: let go, it stops listening, and the system's default comes back.
pub(crate) struct SignalWatch {
    route: Arc<SignalRoute>,
    /// What hears the signals: the thread of the signals on Unix, the place of the route the
    /// console events reach under Windows.
    _listener: system::Listener,
}

impl SignalWatch {
    /// Listens to the stop signals of the system for the host whose registry is `commands`, as
    /// `settings` (`engine.stop.*`) say; none when `engine.stop.system_signals` is off, or when
    /// the system gives none or refuses to give them, as the journal says.
    pub(crate) fn start(commands: &Arc<Registry>, settings: &StopSettings) -> Option<Self> {
        if !settings.system_signals {
            t3dd_journal::journal!(
                info,
                "engine",
                "the stop signals of the system are not listened to (engine.stop.system_signals is off): the system's default ends the process"
            );
            return None;
        }
        let route = Arc::new(SignalRoute::new(
            Arc::downgrade(commands),
            settings.second_signal_exit_ms,
        ));
        match system::listen(Arc::clone(&route)) {
            Ok(listener) => {
                t3dd_journal::journal!(
                    info,
                    "engine",
                    "the stop signals of the system ask the stop in order: {}",
                    system::LISTENED
                );
                Some(Self {
                    route,
                    _listener: listener,
                })
            }
            Err(refused) if refused.kind() == std::io::ErrorKind::Unsupported => {
                t3dd_journal::journal!(
                    info,
                    "engine",
                    "no stop signal of the system is listened to: {}",
                    refused.to_string()
                );
                None
            }
            Err(refused) => {
                t3dd_journal::journal!(
                    warn,
                    "engine",
                    "the stop signals of the system are not listened to, the system's default ends the process: {}",
                    refused.to_string()
                );
                None
            }
        }
    }

    /// The stop has begun: a signal from now on asks nothing more, and a second one may still
    /// end the process.
    pub(crate) fn stop_asking(&self) {
        self.route.stop_asking();
    }
}

impl Drop for SignalWatch {
    fn drop(&mut self) {
        // A second signal waiting for the end of the stop returns first; then the listener stops
        // listening.
        self.route.end();
    }
}

/// Ends the process at once with `code`, the stop not done: the last records of the journal
/// written first, and the standard error told.
fn exit_now(code: i32) -> ! {
    crate::stop::close_journal_file();
    eprintln!("error: the engine did not stop in time after a second stop signal: it ends now");
    std::process::exit(code)
}

/// `mutex` locked, whatever a panic left in it: what it guards stays whole.
fn lock<T>(mutex: &Mutex<T>) -> MutexGuard<'_, T> {
    mutex.lock().unwrap_or_else(PoisonError::into_inner)
}
