//! The stop signals of the system (`docs/specs/P1-coeur-du-moteur/001-socle-du-moteur-et-reglages/001-core-sommaire-et-validation.md`): `SIGTERM`, `SIGINT` and
//! `SIGHUP` on the systems of the Unix family, the console events under Windows. A signal while
//! no stop goes on asks the stop in order, as `engine.stop` does; a signal while a stop goes on —
//! asked by a signal, by `engine.stop` or by a panic, or already under way — ends the process once
//! `engine.stop.second_signal_exit_ms` has passed, unless the stop ended first. The stop of a host one
//! signal asked is bounded too: past `engine.stop.first_signal_exit_ms`, the process ends the same way,
//! for a supervisor sends one signal, and a call of the system may hold the stop (request 170); the
//! files of the player keep the whole of `engine.stop.user_files_budget_ms` all the same.
//!
//! What the system calls when a signal comes only raises a mark and wakes a thread, without an
//! allocation or a lock — the library of each system does that part, `signal-hook` on Unix,
//! `ctrlc` under Windows —; the thread woken asks the stop through the request of the host
//! ([`StopAsk`]), which tells the conductor or wakes the loop of a host without a track. The
//! watch lives from the start of the host to the end of its stop, past the stop of its
//! scheduler, so that a stop that hangs anywhere can be ended by a signal during the stop.
//!
//! A program that outlives its engine (an editor) holds a watch of its own beside, for its whole life
//! ([`ProgramStopWatch`]): the same signals, the same delays, its own order to close.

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

#[cfg(all(test, any(unix, windows)))]
mod tests;

/// The stop signals the facade listens to in this process (`docs/specs/P1-coeur-du-moteur/001-socle-du-moteur-et-reglages/001-core-sommaire-et-validation.md`):
/// `SIGTERM`, and `SIGINT` and `SIGHUP` unless the launcher of the program ignores them,
/// read once at the first listening; none before a host listened. What a server of a program that
/// hears the same signals beside the facade listens to, so that a signal the launcher ignores
/// stays ignored (the tool `t3dd`, `docs/specs/P1-coeur-du-moteur/007-commandes-et-pilotage/001-commandes-sommaire-et-validation.md`).
#[cfg(unix)]
pub fn stop_signals_listened() -> Vec<i32> {
    unix::listened()
}

use std::sync::{Arc, Condvar, Mutex, Weak};

use t3dd_base::NanoDuration;
use t3dd_base::sync::{CondvarThroughPoison, MutexThroughPoison};
use t3dd_command::Registry;

use crate::settings::foundation::StopSettings;

/// Fixed (format): the name of the thread that writes the last records of the journal before a
/// forced exit, awaited `engine.stop.last_drain_ms` at most.
#[cfg(any(unix, windows))]
const LAST_DRAIN_THREAD: &str = "t3dd-stop-last-drain";

/// What a stop signal led to.
#[cfg(any(unix, windows))]
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum SignalOutcome {
    /// No stop went on: the stop in order is asked.
    #[cfg(any(unix, test))]
    StopAsked,
    /// A stop went on, and it ended within the delay, or it holds nothing: nothing more to do.
    StopEnded,
    /// A stop went on, and it did not end within the delay: the process ends now.
    ExitNow,
}

/// Fixed (format): the name of the thread that bounds a stop one signal asked.
#[cfg(any(unix, windows))]
const BOUND_THREAD: &str = "t3dd-stop-bound";

/// What asks a stop: whether this call asked it, false while a stop goes on.
type AskStop = Box<dyn FnMut() -> bool + Send>;

/// Whether a stop asked still waits to be taken by the end of a run, and how many runs ended; none
/// once the registry is gone.
#[cfg(any(unix, windows))]
type StopState = Box<dyn Fn() -> Option<(bool, u64)> + Send + Sync>;

/// The stop of a host, as it began.
#[cfg(any(unix, windows))]
struct Begun {
    /// How many runs had ended.
    runs: u64,
    /// Until when it may write the files of the player.
    files_until: std::time::Instant,
}

/// The programs that outlive their engine and listen for themselves: while one does, the bound of a
/// stop one signal asked ends nothing, for the program may be asking a person about its changes.
#[cfg(any(unix, windows))]
static PROGRAMS: std::sync::atomic::AtomicUsize = std::sync::atomic::AtomicUsize::new(0);

/// Fixed (format): what a signal does to a host, as the journal says it.
const HOST_STOPS: &str = "the engine stops in order, as engine.stop does";

/// Fixed (format): what a signal does to a program that outlives its engine, as the journal says it.
const PROGRAM_CLOSES: &str = "the program closes in order";

/// What the stop signals of the system do to a host, or to a program that outlives it, whatever the
/// system: shared by the watch and by the thread that hears the signals.
struct SignalRoute {
    /// What asks the stop; let go once the stop has begun, so that the thread of the signals never
    /// holds the registry of a host while the stop ends it on the thread of the facade. Locked from
    /// the reading of the registry to the end of the request, so that the stop that begins waits for
    /// a request on its way.
    ask: Mutex<AskStop>,
    /// What the stop asked does, as the journal says it.
    #[cfg(any(unix, windows))]
    does: &'static str,
    /// The state of the stop asked; none for a program that outlives its engine, whose close no bound
    /// ends.
    #[cfg(any(unix, windows))]
    state: Option<StopState>,
    /// `engine.stop.first_signal_exit_ms`, read at the start of the host; 0 for no bound.
    #[cfg(any(unix, windows))]
    bound_ms: u32,
    /// Set once the stop of the host has begun.
    #[cfg(any(unix, windows))]
    begun: std::sync::OnceLock<Begun>,
    /// `engine.stop.second_signal_exit_ms`, read at the start of the host.
    #[cfg(any(unix, windows))]
    exit_after_ms: u32,
    /// `engine.stop.last_drain_ms`, read at the start of the host.
    #[cfg(any(unix, windows))]
    last_drain_ms: u32,
    /// Whether the stop of the host has ended.
    ended: Mutex<bool>,
    /// Told when the stop of the host ends.
    end_told: Condvar,
}

impl SignalRoute {
    /// The route of the host whose registry is `commands`, as `settings` (`engine.stop.*`) say: a
    /// signal asks nothing while a request waits, whoever made it.
    fn of_host(commands: Weak<Registry>, settings: &StopSettings) -> Self {
        #[cfg(any(unix, windows))]
        let state = {
            let commands = Weak::clone(&commands);
            move || {
                let registry = commands.upgrade()?;
                t3dd_command::published::<crate::engine_commands::StopAsk>(&registry)
                    .map(|ask| (ask.waits(), ask.runs_ended()))
            }
        };
        let ask = move || {
            commands.upgrade().is_some_and(|registry| {
                t3dd_command::published::<crate::engine_commands::StopAsk>(&registry)
                    .is_some_and(|ask| ask.ask(crate::ExitCause::Asked))
            })
        };
        Self {
            #[cfg(any(unix, windows))]
            state: Some(Box::new(state)),
            ..Self::new((Box::new(ask), HOST_STOPS), settings)
        }
    }

    /// The route of a program that `tell` asks to close, once, as `settings` (`engine.stop.*`) say.
    fn of_program(tell: Box<dyn FnOnce() + Send>, settings: &StopSettings) -> Self {
        let mut tell = Some(tell);
        let ask = move || tell.take().map(|tell| tell()).is_some();
        Self::new((Box::new(ask), PROGRAM_CLOSES), settings)
    }

    /// The route whose stop `ask` asks, which does what `does` says, as `settings` say.
    fn new((ask, does): (AskStop, &'static str), settings: &StopSettings) -> Self {
        #[cfg(not(any(unix, windows)))]
        let _unread = (does, settings);
        Self {
            ask: Mutex::new(ask),
            #[cfg(any(unix, windows))]
            does,
            #[cfg(any(unix, windows))]
            state: None,
            #[cfg(any(unix, windows))]
            bound_ms: settings.first_signal_exit_ms,
            #[cfg(any(unix, windows))]
            begun: std::sync::OnceLock::new(),
            #[cfg(any(unix, windows))]
            exit_after_ms: settings.second_signal_exit_ms,
            #[cfg(any(unix, windows))]
            last_drain_ms: settings.last_drain_ms,
            ended: Mutex::new(false),
            end_told: Condvar::new(),
        }
    }

    /// The stop has begun: a signal from now on asks nothing of the registry, which it no longer
    /// holds, and counts as one during a stop. The stop writes the files of the player for
    /// `files_budget` at most: the bound of a stop one signal asked never cuts them short.
    fn stop_asking(&self, files_budget: NanoDuration) {
        let mut ask = self.ask.locked();
        *ask = Box::new(|| false);
        #[cfg(any(unix, windows))]
        {
            let now = std::time::Instant::now();
            let until = now.checked_add(std::time::Duration::from_nanos(files_budget.0));
            let _ = self.begun.set(Begun {
                runs: self
                    .state
                    .as_ref()
                    .and_then(|state| state())
                    .map_or(0, |(_, runs)| runs),
                files_until: until.unwrap_or(now),
            });
        }
        #[cfg(not(any(unix, windows)))]
        let _ = files_budget;
    }

    /// The stop of the host has ended: a signal waiting for it returns at once.
    fn end(&self) {
        *self.ended.locked() = true;
        self.end_told.notify_all();
    }
}

#[cfg(any(unix, windows))]
impl SignalRoute {
    /// What the stop signal `signal` does. While no stop goes on, it asks the stop in order. While
    /// a stop goes on — a request not yet taken by the end of a run, whoever made it, or a stop
    /// under way —, it waits for the end of the stop, `engine.stop.second_signal_exit_ms` at
    /// most, and says whether the process must end now. Called on the thread that hears the
    /// signals, never by the system's handler: it may write the journal and wait.
    #[cfg(any(unix, test))]
    fn on_signal(&self, signal: &str) -> SignalOutcome {
        if self.ask_or_note(signal) {
            return SignalOutcome::StopAsked;
        }
        self.wait_for_the_end(signal)
    }

    /// The state of the stop asked; none once the stop has begun. Under the lock of the request, as
    /// `ask_stop`: the registry never ends on this thread.
    fn state_before_the_stop(&self) -> Option<(bool, u64)> {
        let _ask = self.ask.locked();
        if self.begun.get().is_some() {
            return None;
        }
        self.state.as_ref().and_then(|state| state())
    }

    /// How many runs of the host ended, read before a signal asks its stop.
    fn runs_ended(&self) -> u64 {
        self.state_before_the_stop().map_or(0, |(_, runs)| runs)
    }

    /// Bounds, on a thread of its own, the stop the signal `signal` just asked, `runs` runs ended: once
    /// `engine.stop.first_signal_exit_ms` has passed, the process ends with `code` if that stop has
    /// not ended. Nothing for a program that outlives its engine, nor at 0.
    fn bound_the_stop(self: &Arc<Self>, signal: &'static str, runs: u64, code: i32) {
        if self.state.is_none() || self.bound_ms == 0 {
            return;
        }
        let route = Arc::clone(self);
        let spawned = std::thread::Builder::new()
            .name(BOUND_THREAD.to_owned())
            .spawn(move || {
                if route.wait_past_the_bound(signal, runs) == SignalOutcome::ExitNow {
                    route.exit_now(code);
                }
            });
        if let Err(refused) = spawned {
            t3dd_journal::journal!(
                warn,
                crate::CHANNEL,
                "the stop is not bounded, the system gives no thread for it: another signal ends it: {}",
                refused.to_string()
            );
        }
    }

    /// Waits for the end of the stop, `engine.stop.first_signal_exit_ms` at most, or longer while the
    /// stop begun may still write the files of the player (`engine.stop.user_files_budget_ms`):
    /// whether the process must end now. The signal asked the stop `runs` runs ended: it is under way
    /// while its request waits in that run, or once the host stops after it. Another run ended since,
    /// the stop is another's, and is let go; so is it while a program that outlives its engine listens.
    fn wait_past_the_bound(&self, signal: &str, runs: u64) -> SignalOutcome {
        let start = std::time::Instant::now();
        let mut wait = std::time::Duration::from_millis(u64::from(self.bound_ms));
        while !wait.is_zero() {
            let (ended, _waited) =
                self.end_told
                    .wait_timeout_while_locked(self.ended.locked(), wait, |ended| !*ended);
            if *ended {
                return SignalOutcome::StopEnded;
            }
            // The files of the player keep the whole of their time, whatever the bound.
            wait = self.begun.get().map_or(std::time::Duration::ZERO, |begun| {
                begun
                    .files_until
                    .saturating_duration_since(std::time::Instant::now())
            });
        }
        let held = match self.begun.get() {
            Some(begun) => begun.runs <= runs + 1,
            None => self
                .state_before_the_stop()
                .is_some_and(|(waits, ended)| waits && ended == runs),
        };
        if !held || PROGRAMS.load(std::sync::atomic::Ordering::SeqCst) > 0 {
            return SignalOutcome::StopEnded;
        }
        t3dd_journal::journal!(
            error,
            crate::CHANNEL,
            t3dd_base::joined_text!(
                "the stop did not end {} ms after the signal that asked it ({}): the process ends now, its stop not done (",
                StopSettings::FIRST_SIGNAL_EXIT_MS_NAME,
                ")"
            ),
            u64::try_from(start.elapsed().as_millis()).unwrap_or(u64::MAX),
            signal
        );
        SignalOutcome::ExitNow
    }

    /// The first half of `on_signal`: asks the stop in order while no stop goes on, and says
    /// whether it did; otherwise only says, in the journal, that a signal came during a stop.
    /// Under Windows, every host asks first, then waits.
    fn ask_or_note(&self, signal: &str) -> bool {
        if self.ask_stop() {
            t3dd_journal::journal!(
                warn,
                crate::CHANNEL,
                t3dd_base::joined_text!(
                    "the system asks the stop ({}): {}; another signal during the stop ends the process {} ms after it (",
                    StopSettings::SECOND_SIGNAL_EXIT_MS_NAME,
                    ")"
                ),
                signal,
                self.does,
                self.exit_after_ms
            );
            return true;
        }
        t3dd_journal::journal!(
            warn,
            crate::CHANNEL,
            "a stop signal ({}) during a stop: the process ends in {} ms if the stop has not ended",
            signal,
            self.exit_after_ms
        );
        false
    }

    /// The second half of `on_signal`, for a signal during a stop: waits for the end of the stop,
    /// `engine.stop.second_signal_exit_ms` at most; whether the process must end now.
    fn wait_for_the_end(&self, signal: &str) -> SignalOutcome {
        let wait = std::time::Duration::from_millis(u64::from(self.exit_after_ms));
        let (ended, _waited) =
            self.end_told
                .wait_timeout_while_locked(self.ended.locked(), wait, |ended| !*ended);
        if *ended {
            return SignalOutcome::StopEnded;
        }
        t3dd_journal::journal!(
            error,
            crate::CHANNEL,
            "the stop did not end {} ms after the signal ({}): the process ends now, its stop not done",
            self.exit_after_ms,
            signal
        );
        SignalOutcome::ExitNow
    }

    /// Asks the stop; whether this signal asked it: false while a request waits, whoever made it, and
    /// once the stop has begun. The lock is held until the request is raised and the hold of the
    /// registry let go: a stop that begins meanwhile waits for it, so that the registry never ends on
    /// this thread.
    fn ask_stop(&self) -> bool {
        let mut ask = self.ask.locked();
        (*ask)()
    }

    /// Ends the process with `code`, the stop not done: the standard error told, then the last
    /// records of the journal written and its file closed on a thread of their own, awaited
    /// `engine.stop.last_drain_ms` at most (at 0, not at all), so that a drain that hangs never
    /// holds the exit. No write here panics: a standard error that cannot be written (a terminal
    /// gone after `SIGHUP`) is passed over, here and in the drain.
    fn exit_now(&self, code: i32) -> ! {
        t3dd_base::say_error!(
            "error: the stop did not end in time after a stop signal: the program ends now"
        );
        let most = std::time::Duration::from_millis(u64::from(self.last_drain_ms));
        let until = std::time::Instant::now() + most;
        let (done, drained) = std::sync::mpsc::channel::<()>();
        let spawned = std::thread::Builder::new()
            .name(LAST_DRAIN_THREAD.to_owned())
            .spawn(move || {
                crate::stop::close_journal_file(most);
                let _sent = done.send(());
            });
        if spawned.is_ok() {
            let _drained =
                drained.recv_timeout(until.saturating_duration_since(std::time::Instant::now()));
        }
        // The program may hold its streams: their lines, those of the drain too, have what is left of
        // the same time.
        t3dd_base::settle_lines(until.saturating_duration_since(std::time::Instant::now()));
        std::process::exit(code)
    }
}

/// The watch of the stop signals of the system, held by a host from its start to the end of its
/// stop: let go, it stops listening, and the system's default comes back once no host listens.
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
        Self::watch(settings, || {
            SignalRoute::of_host(Arc::downgrade(commands), settings)
        })
    }

    /// Listens to the stop signals of the system for the route `made` gives, as `settings` say.
    fn watch(settings: &StopSettings, made: impl FnOnce() -> SignalRoute) -> Option<Self> {
        if !settings.system_signals {
            t3dd_journal::journal!(
                info,
                crate::CHANNEL,
                t3dd_base::joined_text!(
                    "the stop signals of the system are not listened to (",
                    StopSettings::SYSTEM_SIGNALS_NAME,
                    " is off): the system's default ends the process"
                )
            );
            return None;
        }
        let route = Arc::new(made());
        match system::listen(Arc::clone(&route)) {
            Ok(listener) => {
                t3dd_journal::journal!(
                    info,
                    crate::CHANNEL,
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
                    crate::CHANNEL,
                    "no stop signal of the system is listened to: {}",
                    refused.to_string()
                );
                None
            }
            Err(refused) => {
                t3dd_journal::journal!(
                    warn,
                    crate::CHANNEL,
                    "the stop signals of the system are not listened to, the system's default ends the process: {}",
                    refused.to_string()
                );
                None
            }
        }
    }

    /// The stop has begun: a signal from now on asks nothing more, and ends the process if the
    /// stop does not end within its delay.
    /// `files_budget`: how long the stop may write the files of the player
    /// (`engine.stop.user_files_budget_ms`).
    pub(crate) fn stop_asking(&self, files_budget: NanoDuration) {
        self.route.stop_asking(files_budget);
    }
}

impl Drop for SignalWatch {
    fn drop(&mut self) {
        // A signal waiting for the end of the stop returns first; then the listener stops
        // listening.
        self.route.end();
    }
}

/// The watch of the stop signals of the system held by a program that outlives its engine, for its whole
/// life: an engine that stopped, or none, leaves no signal to the default of the system, which ends the
/// program at once with what it did not save. Beside the watch of a host, which stops its engine on the
/// same signal. Let go, it stops listening, and a signal waiting for its end returns.
pub struct ProgramStopWatch {
    _watch: SignalWatch,
    _listed: ListedProgram,
}

/// A program counted among those that outlive their engine, until it drops.
struct ListedProgram;

impl ListedProgram {
    /// Counts one more.
    fn new() -> Self {
        #[cfg(any(unix, windows))]
        PROGRAMS.fetch_add(1, std::sync::atomic::Ordering::SeqCst);
        Self
    }
}

impl Drop for ListedProgram {
    fn drop(&mut self) {
        #[cfg(any(unix, windows))]
        PROGRAMS.fetch_sub(1, std::sync::atomic::Ordering::SeqCst);
    }
}

impl ProgramStopWatch {
    /// Listens as `settings` (`engine.stop.*`) say: the first signal calls `tell`, once, on the thread
    /// of the signals, for the program to close in order; one that comes after it ends the process if
    /// this watch is still held `engine.stop.second_signal_exit_ms` later. None when
    /// `engine.stop.system_signals` is off, or when the system gives no signal, as the journal says.
    pub fn start(settings: &StopSettings, tell: Box<dyn FnOnce() + Send>) -> Option<Self> {
        // Counted before it listens: no signal finds the program listening and not counted.
        let listed = ListedProgram::new();
        SignalWatch::watch(settings, || SignalRoute::of_program(tell, settings)).map(|watch| Self {
            _watch: watch,
            _listed: listed,
        })
    }
}

impl core::fmt::Debug for ProgramStopWatch {
    fn fmt(&self, f: &mut core::fmt::Formatter<'_>) -> core::fmt::Result {
        f.debug_struct("ProgramStopWatch").finish_non_exhaustive()
    }
}
