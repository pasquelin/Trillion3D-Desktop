//! The stop signals of the system, as the tool reads them
//! (`docs/specs/P1-coeur-du-moteur/001-socle-du-moteur-et-reglages/023-core-transport-par-processus.md`
//! point 14): the facade asks the stop of the host on its stop signals, but its stop waits for the
//! server of the tool to return, and the server may wait for a call. The tool reads the same
//! signals beside the facade (`signal-hook` keeps every action registered for a signal) and closes
//! its gates: a call that waits is answered cut, a relayed call is cut, the server returns, the
//! host stops, and the transports of the federated calls stop the whole tree of each with the
//! registry.
//!
//! The signals are those the facade listens to (`t3dd_engine::stop_signals_listened`): `SIGTERM`,
//! and `SIGINT` and `SIGHUP` unless the launcher of the program ignores them (`nohup`, a command
//! in the background), so that a signal the launcher ignores stays ignored by the tool too.
//!
//! Under Windows, the facade reads the events of the console by `ctrlc`, which takes one handler
//! per process: the tool reads none there yet (a demand to `docs/specs/P1-coeur-du-moteur/001-socle-du-moteur-et-reglages/001-core-sommaire-et-validation.md`: a way for a server of the
//! host to learn that its host stops), and no watch is made. Whatever the system, once the stop of
//! the host returns to the program, the tool ends what its server still waits for
//! (`ToolContext::stop`): a stop it did not hear (`engine.stop`, a signal under Windows) ends it
//! too, a call in flight then answered cut.

/// What closes the tool when a stop signal comes: given once, at the first signal.
pub(crate) type OnStop = Box<dyn FnOnce() + Send>;

/// The watch of the stop signals; ended when dropped.
#[cfg(unix)]
pub(crate) struct StopWatch {
    handle: signal_hook::iterator::Handle,
    thread: Option<std::thread::JoinHandle<()>>,
}

/// No watch where the tool reads no signal of its own: none is ever made.
#[cfg(not(unix))]
pub(crate) enum StopWatch {}

/// Fixed (format): the name of the thread that waits for a stop signal.
#[cfg(unix)]
const STOP_THREAD: &str = "t3dd-cli-stop";

/// Watches the stop signals while the returned watch lives: `close` is called at the first.
/// `None` when no signal is watched (the facade listens to none, or the system refuses): the call
/// then goes on unwatched.
#[cfg(unix)]
pub(crate) fn on_stop_signal(close: OnStop) -> Option<StopWatch> {
    let listened = t3dd_engine::stop_signals_listened();
    if listened.is_empty() {
        return None;
    }
    let mut signals = signal_hook::iterator::Signals::new(&listened).ok()?;
    let handle = signals.handle();
    let thread = std::thread::Builder::new()
        .name(STOP_THREAD.to_owned())
        .spawn(move || {
            if signals.forever().next().is_some() {
                close();
            }
        });
    match thread {
        Ok(thread) => Some(StopWatch {
            handle,
            thread: Some(thread),
        }),
        Err(_) => {
            handle.close();
            None
        }
    }
}

/// No watch where the tool reads no signal of its own.
#[cfg(not(unix))]
pub(crate) fn on_stop_signal(_close: OnStop) -> Option<StopWatch> {
    None
}

#[cfg(unix)]
impl Drop for StopWatch {
    fn drop(&mut self) {
        self.handle.close();
        if let Some(thread) = self.thread.take() {
            let _ended = thread.join();
        }
    }
}
