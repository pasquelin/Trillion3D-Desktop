//! The stop signals of the system, as the tool reads them (`core.md` amendment 74 point 14): the
//! facade asks the stop of the host on `SIGINT`, `SIGTERM` and `SIGHUP`, but its stop waits for the
//! server of the tool to return, and the server may wait for a call. The tool reads the same
//! signals beside the facade (`signal-hook` keeps every action registered for a signal), and closes
//! its gates: a call that waits is answered cut, the server returns, the host stops, and the
//! transports of the federated calls stop the whole tree of each with the registry.
//!
//! Under Windows, the facade reads the events of the console by `ctrlc`, which takes one handler
//! per process: the tool reads none there yet (a demand to `core.md`: a way for a server of the
//! host to learn that its host stops).

/// What closes the tool when a stop signal comes: given once, at the first signal.
pub(crate) type OnStop = Box<dyn FnOnce() + Send>;

/// The watch of the stop signals; ended when dropped.
pub(crate) struct StopWatch {
    #[cfg(unix)]
    handle: signal_hook::iterator::Handle,
    #[cfg(unix)]
    thread: Option<std::thread::JoinHandle<()>>,
}

/// Fixed (format): the name of the thread that waits for a stop signal.
#[cfg(unix)]
const STOP_THREAD: &str = "t3dd-cli-stop";

/// Watches the stop signals while the returned watch lives: `close` is called at the first.
/// `None` when the signals cannot be watched (the call then goes on unwatched).
#[cfg(unix)]
pub(crate) fn on_stop_signal(close: OnStop) -> Option<StopWatch> {
    use signal_hook::consts::{SIGHUP, SIGINT, SIGTERM};
    let mut signals = signal_hook::iterator::Signals::new([SIGINT, SIGTERM, SIGHUP]).ok()?;
    let handle = signals.handle();
    let thread = std::thread::Builder::new()
        .name(STOP_THREAD.to_owned())
        .spawn(move || {
            if signals.forever().next().is_some() {
                close();
            }
        })
        .ok()?;
    Some(StopWatch {
        handle,
        thread: Some(thread),
    })
}

/// No watch where the tool reads no signal of its own.
#[cfg(not(unix))]
pub(crate) fn on_stop_signal(_close: OnStop) -> Option<StopWatch> {
    None
}

impl Drop for StopWatch {
    fn drop(&mut self) {
        #[cfg(unix)]
        {
            self.handle.close();
            if let Some(thread) = self.thread.take() {
                let _ended = thread.join();
            }
        }
    }
}
