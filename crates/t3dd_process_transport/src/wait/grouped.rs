//! The grouped wait of the ends of many leaders, by one thread, without polling
//! (docs/design/core.md, amendment 90, point 8 (f)), written once:
//!
//! - **Linux**: a descriptor of each leader (`pidfd_open`), readable once the leader ended, all
//!   awaited by one `epoll` with the nearest deadline for a delay;
//! - **the other Unix systems**: `SIGCHLD`, whose handler (`signal-hook`, `low_level::pipe`)
//!   writes one byte on a pair of sockets, awaited by `poll`; the thread then asks each leader in
//!   flight, by a wait without reaping that never blocks, whether it ended.
//!
//! The same pair carries the nudges of the callers (a launch put in the table, a cancel, the
//! destruction): the byte written after a leader is put in the table makes the thread look at it,
//! so an end that came before is never lost. A launcher that ignores `SIGCHLD` (its children would
//! be reaped by the system) falls back to a thread per launch, as a Linux without descriptors of
//! processes does: [`wait_end_blocking`].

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
    /// Every leader in flight is to be asked (the other Unix systems than Linux, after a byte).
    pub(crate) every: bool,
    /// Nothing was read: no byte on the pair, no leader ready (a delay that passed); for the tests.
    #[cfg(test)]
    pub(crate) quiet: bool,
}

/// Fixed (structure): the bytes read from the pair at once; it holds bytes that only wake.
const DRAIN_BYTES: usize = 64;

/// Fixed (structure): the key of the pair among the keys of `epoll`, which are the places of the
/// launches (numbers below `u32::MAX`).
#[cfg(target_os = "linux")]
const PAIR_KEY: u64 = u64::MAX;

/// Fixed (structure): the events read by one wait of `epoll`; more wait for the next round.
#[cfg(target_os = "linux")]
const EVENTS_AT_ONCE: usize = 64;

/// The side of the grouped wait the callers share: the nudge, the way, and under Linux the
/// `epoll` the descriptors of the leaders are put in.
pub(crate) struct EndSignals {
    /// The write end of the pair, not blocking.
    nudge: UnixStream,
    /// How the ends are seen.
    way: EndWay,
    /// The `epoll` of the descriptors of the leaders and of the pair.
    #[cfg(target_os = "linux")]
    epoll: std::os::fd::OwnedFd,
}

/// What the thread holds: the read end of the pair, the buffer of the events, and what it put on
/// `SIGCHLD`, taken back at its destruction.
pub(crate) struct EndListener {
    /// The read end of the pair, not blocking.
    read: UnixStream,
    /// The events of one wait of `epoll`.
    #[cfg(target_os = "linux")]
    events: Vec<rustix::event::epoll::Event>,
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
/// per launch, and nothing is put on `SIGCHLD`.
///
/// # Errors
///
/// The pair, or under Linux the `epoll`, refused by the system.
pub(crate) fn open(sigchld_ignored: bool) -> io::Result<(EndSignals, EndListener)> {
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
                way,
                epoll: epoll_fd,
            },
            EndListener {
                read,
                events: Vec::with_capacity(EVENTS_AT_ONCE),
            },
        ))
    }
    #[cfg(not(target_os = "linux"))]
    {
        let signal = match way {
            EndWay::Grouped => signal_hook::low_level::pipe::register(
                signal_hook::consts::SIGCHLD,
                nudge.try_clone()?,
            )
            .ok(),
            EndWay::ThreadPerRun => None,
        };
        let way = if signal.is_some() {
            EndWay::Grouped
        } else {
            EndWay::ThreadPerRun
        };
        Ok((EndSignals { nudge, way }, EndListener { read, signal }))
    }
}

impl EndSignals {
    /// How the ends are seen.
    pub(crate) fn way(&self) -> EndWay {
        self.way
    }

    /// Makes the thread look again: one byte on the pair. A full pair wakes it already.
    pub(crate) fn nudge(&self) {
        let _written = (&self.nudge).write(&[1]);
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
    /// Linux, `ready` receives the places whose leader is readable in the `epoll` of `signals`;
    /// under the other systems, every leader in flight is to be asked (`Woken::every`). An
    /// interruption by a signal counts for a wake.
    ///
    /// # Errors
    ///
    /// The wait refused by the system.
    pub(crate) fn wait(
        &mut self,
        signals: &EndSignals,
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
            self.events.clear();
            match epoll::wait(
                &signals.epoll,
                rustix::buffer::spare_capacity(&mut self.events),
                timeout.as_ref(),
            ) {
                Ok(_) | Err(rustix::io::Errno::INTR) => {}
                Err(error) => return Err(error.into()),
            }
            for event in &self.events {
                let key = event.data.u64();
                if key != PAIR_KEY {
                    ready.push(u32::try_from(key).unwrap_or(u32::MAX));
                }
            }
            let nudged = self.drain();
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
            let mut fds = [PollFd::new(&self.read, PollFlags::IN)];
            match poll(&mut fds, timeout.as_ref()) {
                Ok(_) | Err(rustix::io::Errno::INTR) => {}
                Err(error) => return Err(error.into()),
            }
            // No byte, no end: a delay that passed asks no leader.
            let nudged = self.drain();
            Ok(Woken {
                every: nudged && signals.way == EndWay::Grouped,
                #[cfg(test)]
                quiet: !nudged,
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
    /// more, never lost. Whether a byte was read.
    fn drain(&mut self) -> bool {
        let mut bytes = [0_u8; DRAIN_BYTES];
        let mut nudged = false;
        while let Ok(read) = self.read.read(&mut bytes) {
            nudged |= read > 0;
            if read < DRAIN_BYTES {
                break;
            }
        }
        nudged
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

/// Whether the leader `pid` ended, asked without reaping and without blocking: a leader frozen by
/// a signal is not ended.
///
/// # Errors
///
/// The wait refused by the system (the leader reaped by another).
pub(crate) fn leader_ended(pid: Pid) -> io::Result<bool> {
    let answer = rustix::io::retry_on_intr(|| {
        waitid(
            WaitId::Pid(pid),
            WaitIdOptions::EXITED | WaitIdOptions::NOWAIT | WaitIdOptions::NOHANG,
        )
    })?;
    Ok(answer.is_some_and(|status| is_end(&status)))
}

/// Waits for the end of the leader `pid` without reaping it, blocked: the wait of a thread per
/// launch. A system that answers such a wait for a leader frozen by a signal (macOS) has that
/// freeze taken (a wait for a stop, without `NOWAIT`, which reaps nothing), so that the next wait
/// sleeps until its next change: no pause, no poll.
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
