//! The grouped wait of the ends of many leaders, by one thread, without polling
//! (docs/design/core.md, amendment 90, point 8 (f)), written once:
//!
//! - **Linux**: a descriptor of each leader (`pidfd_open`), readable once the leader ended, all
//!   awaited by one `epoll` with the nearest deadline for a delay;
//! - **the other Unix systems**: `SIGCHLD`, whose handler (`signal-hook`, `low_level::pipe`)
//!   writes one byte on a pair of sockets, awaited by `poll`; after such a byte, the thread asks
//!   each leader in flight, by a wait without reaping that never blocks, whether it ended.
//!
//! The same pair carries the nudges of the callers (a launch put in the table, the end said by a
//! thread of a launch, the destruction), each one byte [`NUDGE_BYTE`] that the byte of the
//! handler never is: a nudge makes the thread look at the launches its table names alone, so a
//! burst of launches costs one look per launch; the byte written after a leader is put in the table
//! makes the thread look at it, so an end that came before is never lost. A launcher that ignores
//! `SIGCHLD` (its children would be reaped by the system) falls back to a thread per launch, as a
//! Linux without descriptors of processes does: [`wait_end_blocking`].

use core::sync::atomic::{AtomicBool, Ordering};
use std::io::{self, Read, Write};
use std::os::unix::net::UnixStream;
use std::time::Duration;

use rustix::event::Timespec;
use rustix::process::{Pid, WaitId, WaitIdOptions, waitid};

/// How the ends are seen.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum EndWay {
    /// By the one thread: `pidfd` and `epoll` (Linux), `SIGCHLD` and `poll` (the others).
    Grouped,
    /// By a thread per launch, blocked on a wait without reaping: the launcher ignores `SIGCHLD`,
    /// or its handler could not be put.
    ThreadPerRun,
}

/// What woke the thread.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct Woken {
    /// Every leader in flight is to be asked: a byte of `SIGCHLD` came (the other Unix systems
    /// than Linux), or the wait was refused.
    pub(crate) every: bool,
    /// Nothing was read: no byte on the pair, no leader ready (a delay that passed); for the tests.
    #[cfg(test)]
    pub(crate) quiet: bool,
}

/// Fixed (format): the byte of a nudge of the callers; the handler of `SIGCHLD` writes another.
const NUDGE_BYTE: u8 = b'n';

/// Fixed (structure): the bytes read from the pair at once; it holds bytes that only wake.
const DRAIN_BYTES: usize = 64;

/// Fixed (structure): the key of the pair among the keys of `epoll`, which are the places of the
/// launches (numbers below `u32::MAX`).
#[cfg(target_os = "linux")]
const PAIR_KEY: u64 = u64::MAX;

/// Fixed (structure): the events read by one wait of `epoll`; more wait for the next round.
#[cfg(target_os = "linux")]
const EVENTS_AT_ONCE: usize = 64;

/// The buffer of the events of one wait, made once by the thread that waits ([`event_buffer`]):
/// under Linux, the events of `epoll`; nothing elsewhere.
#[cfg(target_os = "linux")]
pub(crate) type EventBuffer = Vec<rustix::event::epoll::Event>;

/// The buffer of the events of one wait, made once by the thread that waits ([`event_buffer`]):
/// under Linux, the events of `epoll`; nothing elsewhere.
#[cfg(not(target_os = "linux"))]
pub(crate) type EventBuffer = ();

/// The buffer of the events of one wait: its one allocation, on the thread that waits.
pub(crate) fn event_buffer() -> EventBuffer {
    #[cfg(target_os = "linux")]
    {
        Vec::with_capacity(EVENTS_AT_ONCE)
    }
}

/// The side of the grouped wait the callers share: the nudge, the way, and under Linux the
/// `epoll` the descriptors of the leaders are put in.
pub(crate) struct EndSignals {
    /// The write end of the pair, not blocking.
    nudge: UnixStream,
    /// A nudge is written and not read yet: one byte per round of the thread, however many
    /// callers nudge.
    nudge_pending: AtomicBool,
    /// How the ends are seen.
    way: EndWay,
    /// The `epoll` of the descriptors of the leaders and of the pair.
    #[cfg(target_os = "linux")]
    epoll: std::os::fd::OwnedFd,
}

/// What the thread holds: the read end of the pair, and what it put on `SIGCHLD`, taken back at
/// its destruction.
pub(crate) struct EndListener {
    /// The read end of the pair, not blocking.
    read: UnixStream,
    /// What was put on `SIGCHLD`.
    #[cfg(not(target_os = "linux"))]
    signal: Option<signal_hook::SigId>,
}

/// The watch of one leader: under Linux its descriptor, in the `epoll`; nothing elsewhere.
pub(crate) struct Watch {
    /// The descriptor of the leader.
    #[cfg(target_os = "linux")]
    pidfd: std::os::fd::OwnedFd,
}

/// Opens the grouped wait: the pair, and the way the ends are seen. `sigchld_ignored` says the
/// launcher ignores `SIGCHLD` (or that it could not be read): the ends are then seen by a thread
/// per launch, and nothing is put on `SIGCHLD`. The third value is why the handler of `SIGCHLD`
/// could not be put, when the ends fall back to a thread per launch for that reason.
///
/// # Errors
///
/// The pair, or under Linux the `epoll`, refused by the system.
pub(crate) fn open(
    sigchld_ignored: bool,
) -> io::Result<(EndSignals, EndListener, Option<io::Error>)> {
    let (read, nudge) = UnixStream::pair()?;
    read.set_nonblocking(true)?;
    nudge.set_nonblocking(true)?;
    let way = if sigchld_ignored {
        EndWay::ThreadPerRun
    } else {
        EndWay::Grouped
    };
    #[cfg(target_os = "linux")]
    {
        use rustix::event::epoll;
        let epoll_fd = epoll::create(epoll::CreateFlags::CLOEXEC)?;
        epoll::add(
            &epoll_fd,
            &read,
            epoll::EventData::new_u64(PAIR_KEY),
            epoll::EventFlags::IN,
        )?;
        Ok((
            EndSignals {
                nudge,
                nudge_pending: AtomicBool::new(false),
                way,
                epoll: epoll_fd,
            },
            EndListener { read },
            None,
        ))
    }
    #[cfg(not(target_os = "linux"))]
    {
        let (signal, refused) = match way {
            EndWay::Grouped => match nudge.try_clone().and_then(|write| {
                signal_hook::low_level::pipe::register(signal_hook::consts::SIGCHLD, write)
            }) {
                Ok(signal) => (Some(signal), None),
                Err(error) => (None, Some(error)),
            },
            EndWay::ThreadPerRun => (None, None),
        };
        let way = if signal.is_some() {
            EndWay::Grouped
        } else {
            EndWay::ThreadPerRun
        };
        Ok((
            EndSignals {
                nudge,
                nudge_pending: AtomicBool::new(false),
                way,
            },
            EndListener { read, signal },
            refused,
        ))
    }
}

impl EndSignals {
    /// How the ends are seen.
    pub(crate) fn way(&self) -> EndWay {
        self.way
    }

    /// Makes the thread look again at the launches its table names: one byte on the pair. A full
    /// pair wakes it already.
    pub(crate) fn nudge(&self) {
        // A nudge not read yet wakes the thread already; it reads the table after it lowers the
        // mark, so what this caller wrote there before is seen.
        if !self.nudge_pending.swap(true, Ordering::AcqRel) {
            let _written = (&self.nudge).write(&[NUDGE_BYTE]);
        }
    }

    /// Watches the end of the leader `pid`, at the place `key`: under Linux, its descriptor put in
    /// the `epoll`; nothing elsewhere, `SIGCHLD` saying every end.
    ///
    /// # Errors
    ///
    /// Under Linux, a descriptor refused (a system older than 5.3): the launch is then watched by
    /// a thread of its own.
    pub(crate) fn watch(&self, key: u32, pid: Pid) -> io::Result<Watch> {
        #[cfg(target_os = "linux")]
        {
            use rustix::event::epoll;
            let pidfd = rustix::process::pidfd_open(pid, rustix::process::PidfdFlags::empty())?;
            epoll::add(
                &self.epoll,
                &pidfd,
                epoll::EventData::new_u64(u64::from(key)),
                epoll::EventFlags::IN,
            )?;
            Ok(Watch { pidfd })
        }
        #[cfg(not(target_os = "linux"))]
        {
            let _unwatched = (key, pid);
            Ok(Watch {})
        }
    }

    /// Stops watching: under Linux, the descriptor taken out of the `epoll`, then closed.
    pub(crate) fn unwatch(&self, watch: Watch) {
        #[cfg(target_os = "linux")]
        {
            // A refusal changes nothing: closing the descriptor takes it out of the `epoll` too.
            let _deleted = rustix::event::epoll::delete(&self.epoll, &watch.pidfd);
        }
        #[cfg(not(target_os = "linux"))]
        let Watch {} = watch;
    }
}

impl EndListener {
    /// Waits for an end, a nudge, or `timeout` (none: no delay), then empties the pair. Under
    /// Linux, `ready` receives the places whose leader is readable in the `epoll` of `signals`,
    /// read into `events`; under the other systems, every leader in flight is to be asked after a
    /// byte of `SIGCHLD` (`Woken::every`). An interruption by a signal counts for a wake.
    ///
    /// # Errors
    ///
    /// The wait refused by the system.
    pub(crate) fn wait(
        &mut self,
        signals: &EndSignals,
        events: &mut EventBuffer,
        timeout: Option<Duration>,
        ready: &mut Vec<u32>,
    ) -> io::Result<Woken> {
        ready.clear();
        let timeout = timeout
            .map(Timespec::try_from)
            .transpose()
            .map_err(|_| io::Error::new(io::ErrorKind::InvalidInput, "a delay past the clock"))?;
        #[cfg(target_os = "linux")]
        {
            use rustix::event::epoll;
            events.clear();
            match epoll::wait(
                &signals.epoll,
                rustix::buffer::spare_capacity(events),
                timeout.as_ref(),
            ) {
                Ok(_) | Err(rustix::io::Errno::INTR) => {}
                Err(error) => return Err(error.into()),
            }
            for event in events.iter() {
                let key = event.data.u64();
                if key != PAIR_KEY {
                    ready.push(u32::try_from(key).unwrap_or(u32::MAX));
                }
            }
            let (_signalled, nudged) = self.drain(signals);
            #[cfg(not(test))]
            let _nudged = nudged;
            Ok(Woken {
                every: false,
                #[cfg(test)]
                quiet: !nudged && ready.is_empty(),
            })
        }
        #[cfg(not(target_os = "linux"))]
        {
            use rustix::event::{PollFd, PollFlags, poll};
            let _no_events = events;
            let mut fds = [PollFd::new(&self.read, PollFlags::IN)];
            match poll(&mut fds, timeout.as_ref()) {
                Ok(_) | Err(rustix::io::Errno::INTR) => {}
                Err(error) => return Err(error.into()),
            }
            // A nudge alone asks the launches the table names; a byte of `SIGCHLD`, every one.
            let (signalled, nudged) = self.drain(signals);
            #[cfg(not(test))]
            let _nudged = nudged;
            Ok(Woken {
                every: signalled && signals.way == EndWay::Grouped,
                #[cfg(test)]
                quiet: !signalled && !nudged,
            })
        }
    }

    /// A second handle of the read end of the pair, for the tests: it reads the end of the pair
    /// once every write end, the one of the handler on `SIGCHLD` among them, is closed.
    #[cfg(test)]
    pub(crate) fn pair_read(&self) -> io::Result<UnixStream> {
        self.read.try_clone()
    }

    /// Empties the pair, before the leaders are asked: a `SIGCHLD` that comes after is a byte
    /// more, never lost. Whether a byte of the handler came, and whether a nudge came.
    fn drain(&mut self, signals: &EndSignals) -> (bool, bool) {
        // Lowered before the bytes are read: a nudge after it writes a byte more, never lost.
        signals.nudge_pending.store(false, Ordering::Release);
        let mut bytes = [0_u8; DRAIN_BYTES];
        let (mut signalled, mut nudged) = (false, false);
        while let Ok(read) = self.read.read(&mut bytes) {
            for &byte in bytes.get(..read).unwrap_or_default() {
                if byte == NUDGE_BYTE {
                    nudged = true;
                } else {
                    signalled = true;
                }
            }
            if read < DRAIN_BYTES {
                break;
            }
        }
        (signalled, nudged)
    }
}

impl Drop for EndListener {
    fn drop(&mut self) {
        // What was put on `SIGCHLD` is taken back before the pair closes: its write end, held by
        // the handler, closes with it.
        #[cfg(not(target_os = "linux"))]
        if let Some(signal) = self.signal.take() {
            let _taken_back = signal_hook::low_level::unregister(signal);
        }
    }
}

/// The end of the leader `pid`, asked without reaping and without blocking: `None` while it runs
/// (a leader frozen by a signal is not ended). A wait refused by the system (the leader reaped by
/// another, `ECHILD`) counts for an end, its error kept: nothing is sent to a number that may be
/// another's.
pub(crate) fn leader_end(pid: Pid) -> Option<io::Result<()>> {
    let answer = rustix::io::retry_on_intr(|| {
        waitid(
            WaitId::Pid(pid),
            WaitIdOptions::EXITED | WaitIdOptions::NOWAIT | WaitIdOptions::NOHANG,
        )
    });
    match answer {
        Ok(status) => status
            .is_some_and(|status| is_end(&status))
            .then_some(Ok(())),
        Err(error) => Some(Err(error.into())),
    }
}

/// Waits for the end of the leader `pid` without reaping it, blocked: the wait of a thread per
/// launch. A system that answers such a wait for a leader frozen by a signal (macOS) has that
/// freeze taken (a wait for a stop, without `NOWAIT`, which reaps nothing), so that the next wait
/// sleeps until its next change: no pause, no poll. Not the wait of the transport
/// (`wait_number_unreaped`), which keeps its pause `stopped_look`, a setting of its callers.
///
/// # Errors
///
/// The wait refused by the system.
pub(crate) fn wait_end_blocking(pid: Pid) -> io::Result<()> {
    loop {
        let answer = rustix::io::retry_on_intr(|| {
            waitid(
                WaitId::Pid(pid),
                WaitIdOptions::EXITED | WaitIdOptions::NOWAIT,
            )
        })?;
        if answer.is_some_and(|status| is_end(&status)) {
            return Ok(());
        }
        let _freeze_taken = rustix::io::retry_on_intr(|| {
            waitid(
                WaitId::Pid(pid),
                WaitIdOptions::STOPPED | WaitIdOptions::NOHANG,
            )
        });
    }
}

/// Whether an answer of a wait without reaping is an end: the leader exited, was killed or dumped;
/// a leader frozen by a signal, which macOS answers too, is not ended.
fn is_end(status: &rustix::process::WaitIdStatus) -> bool {
    status.exited() || status.killed() || status.dumped()
}
