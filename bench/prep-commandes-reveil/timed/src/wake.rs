//! The candidates: how the frame thread (the waker) tells the thread of the entry point (the
//! receiver) that a result waits. Each receiver runs in its own thread, in the class of the
//! entry point; it notes, at each wake, the time since the waker issued it, just before its call.
//!
//! - A1: `Thread::unpark`, the receiver in `park`;
//! - B1: `mio::Waker::wake`, the receiver in `Poll::poll`;
//! - C1: one byte written to a non-blocking socket of a pair (`WouldBlock` ignored), the other
//!   end registered in a `tokio` `current_thread` runtime, the receiver waiting until it is
//!   readable, then emptying it;
//! - C2: `tokio::sync::Notify::notify_one`, the receiver in `notified().await`;
//! - C3: `tokio::sync::mpsc` bounded, `try_send` of a token, the receiver in `recv().await`;
//! - T: no wake; the receiver looks at a counter every poll interval.
//!
//! Back from its wait, a receiver first looks whether it is told to end (the wake that ends it
//! is no wake of the series); then reads the wake's number and the clock (its latency), empties
//! what its candidate queues (C1, C3), and only then says it saw the wake: the waker sends the
//! next one after that, so that no wake is emptied unseen.

use bench_runner::whole_nanos;
use prep_commandes_probe::set_class;
use serde_json::Value;
use std::io::{ErrorKind, Write};
use std::os::unix::net::UnixStream;
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::thread::{self, JoinHandle, Thread};
use std::time::{Duration, Instant};

/// The candidates, by the names of the demand.
pub const CANDIDATES: [&str; 6] = ["A1", "B1", "C1", "C2", "C3", "T"];

/// The pause between two looks at whether the receiver is set up: short beside the setting up
/// of a runtime, outside every timed region.
const READY_LOOK: Duration = Duration::from_micros(50);

/// The pause between two wakes that end a receiver: long enough for a receiver that waits to
/// come back and see the stop, outside every timed region.
const FINISH_RETRY: Duration = Duration::from_micros(200);

/// The buffer C1's receiver empties its socket into: the waker writes one byte per wake, and a
/// wake is seen only once the previous one is, so one read of this size empties it.
const DRAIN_BYTES: usize = 256;

/// A value alone on its cache line (128 bytes: the line of the measuring machine's cores), so
/// that the waker writing one does not slow the receiver reading another.
#[repr(align(128))]
struct Line(AtomicU64);

/// What the waker and the receiver share.
pub struct Shared {
    /// Number of the last wake the waker issued.
    issued: Line,
    /// When the waker issued that wake, just before its call, in ns from `base`.
    sent_at: Line,
    /// Number of the last wake the receiver saw.
    seen: Line,
    stop: AtomicBool,
    /// Set by the receiver once it is set up, just before its first wait.
    ready: AtomicBool,
    base: Instant,
}

impl Shared {
    pub fn new() -> Arc<Self> {
        Arc::new(Self {
            issued: Line(AtomicU64::new(0)),
            sent_at: Line(AtomicU64::new(0)),
            seen: Line(AtomicU64::new(0)),
            stop: AtomicBool::new(false),
            ready: AtomicBool::new(false),
            base: Instant::now(),
        })
    }

    fn now(&self) -> u64 {
        whole_nanos(self.base.elapsed())
    }

    /// The waker's side, before its call: when the wake is issued, and its number.
    pub fn issue(&self, number: u64, at: Instant) {
        self.sent_at.0.store(
            whole_nanos(at.saturating_duration_since(self.base)),
            Ordering::Relaxed,
        );
        self.issued.0.store(number, Ordering::Release);
    }

    /// The number of the last wake the receiver saw.
    pub fn seen(&self) -> u64 {
        self.seen.0.load(Ordering::Acquire)
    }

    /// Tells the receiver to end at its next wake.
    pub fn stop(&self) {
        self.stop.store(true, Ordering::Release);
    }

    fn stopped(&self) -> bool {
        self.stop.load(Ordering::Acquire)
    }

    /// The receiver is set up.
    fn set_ready(&self) {
        self.ready.store(true, Ordering::Release);
    }

    /// Waits until the receiver is set up (its runtime built, its buffers made): what it
    /// allocates for that is not counted with the wakes. An error once `timeout` has passed, or
    /// as soon as the receiver has ended (its own error is given by [`finish`]).
    pub fn wait_ready(
        &self,
        receiver: &JoinHandle<Result<Seen, String>>,
        timeout: Duration,
    ) -> Result<(), String> {
        let start = Instant::now();
        while !self.ready.load(Ordering::Acquire) {
            if receiver.is_finished() {
                return Err("the receiver ended before it was set up".into());
            }
            if start.elapsed() > timeout {
                return Err(format!("the receiver was not set up within {timeout:?}"));
            }
            thread::sleep(READY_LOOK);
        }
        Ok(())
    }
}

/// What a receiver saw.
#[derive(Default)]
pub struct Seen {
    /// Latency of each wake after the first `warmup`, in ns.
    pub latencies: Vec<u64>,
    /// Returns from the wait with no new wake (spurious, or a poll that found nothing).
    pub empty: u64,
    /// The class of the receiver's thread, as `gdt-cpus` says it applied it.
    pub class: Value,
    last: u64,
    warmup: u64,
}

impl Seen {
    fn with(capacity: u64, warmup: u64) -> Self {
        Self {
            latencies: Vec::with_capacity(usize::try_from(capacity).unwrap_or(0)),
            warmup,
            ..Self::default()
        }
    }

    /// The receiver's side, at each return from its wait: the wake's number first, then the
    /// clock, and the wake's latency when it is new.
    fn take(&mut self, shared: &Shared) {
        self.take_with(shared, || shared.now());
    }

    /// [`Self::take`], the clock given. The number is read before the clock: a wake issued
    /// between the two reads is left for the next return, never timed by a clock read before
    /// it was issued (a latency below zero, read as none).
    #[inline]
    fn take_with(&mut self, shared: &Shared, clock: impl FnOnce() -> u64) {
        let issued = shared.issued.0.load(Ordering::Acquire);
        let now = clock();
        if issued > self.last {
            let sent = shared.sent_at.0.load(Ordering::Relaxed);
            if issued > self.warmup && self.latencies.len() < self.latencies.capacity() {
                self.latencies.push(now.saturating_sub(sent));
            }
            self.last = issued;
        } else {
            self.empty += 1;
        }
    }

    /// Says the receiver saw the last wake taken: once what the candidate queued is emptied,
    /// so that the next wake cannot be emptied with it.
    fn acknowledge(&self, shared: &Shared) {
        shared.seen.0.store(self.last, Ordering::Release);
    }
}

/// The waker's side of a candidate.
pub enum Waker {
    Unpark(Thread),
    Mio(mio::Waker),
    Socket(UnixStream),
    Notify(Arc<tokio::sync::Notify>),
    Channel(tokio::sync::mpsc::Sender<()>),
    Poll,
}

impl Waker {
    /// Wakes the receiver; false when the wake could not be given (a full socket or channel,
    /// an error of the system).
    pub fn wake(&self) -> bool {
        match self {
            Self::Unpark(thread) => {
                thread.unpark();
                true
            }
            Self::Mio(waker) => waker.wake().is_ok(),
            // `WouldBlock`: the socket is full, a wake waits already.
            Self::Socket(stream) => (&*stream).write(&[1]).is_ok(),
            Self::Notify(notify) => {
                notify.notify_one();
                true
            }
            Self::Channel(sender) => sender.try_send(()).is_ok(),
            Self::Poll => true,
        }
    }

    /// Whether the waker has no call of its own (T): the issue of a wake is then all it does,
    /// and what is timed as its call.
    pub fn is_issue_alone(&self) -> bool {
        matches!(self, Self::Poll)
    }
}

/// What a receiver is given.
pub struct Receiving {
    pub class: String,
    pub capacity: u64,
    pub warmup: u64,
    pub poll_interval: Duration,
    pub channel_capacity: usize,
}

/// A receiver started: its waker, and its thread.
pub struct Started {
    pub waker: Waker,
    pub thread: JoinHandle<Result<Seen, String>>,
}

/// Spawns the thread of a receiver, its class posed before its body, and noted in what it saw.
fn spawn_receiver(
    name: &str,
    class: String,
    body: impl FnOnce() -> Result<Seen, String> + Send + 'static,
) -> Result<JoinHandle<Result<Seen, String>>, String> {
    thread::Builder::new()
        .name(name.to_owned())
        .spawn(move || {
            let applied = set_class(&class)?;
            let mut seen = body()?;
            seen.class = applied;
            Ok(seen)
        })
        .map_err(|e| format!("{name}: {e}"))
}

/// Starts the receiver of `candidate`, in its own thread, its class posed first.
pub fn start(candidate: &str, shared: &Arc<Shared>, r: &Receiving) -> Result<Started, String> {
    let shared = Arc::clone(shared);
    let (capacity, warmup) = (r.capacity, r.warmup);
    match candidate {
        "A1" => {
            let thread = spawn_receiver("receiver-a1", r.class.clone(), move || {
                let mut seen = Seen::with(capacity, warmup);
                shared.set_ready();
                loop {
                    thread::park();
                    if shared.stopped() {
                        return Ok(seen);
                    }
                    seen.take(&shared);
                    seen.acknowledge(&shared);
                }
            })?;
            let waker = Waker::Unpark(thread.thread().clone());
            Ok(Started { waker, thread })
        }
        "B1" => {
            const WAKE: mio::Token = mio::Token(0);
            let mut poll = mio::Poll::new().map_err(|e| format!("poll: {e}"))?;
            let waker =
                mio::Waker::new(poll.registry(), WAKE).map_err(|e| format!("waker: {e}"))?;
            let thread = spawn_receiver("receiver-b1", r.class.clone(), move || {
                // The waker is the only source registered: a wait returns one event at most.
                let mut events = mio::Events::with_capacity(1);
                let mut seen = Seen::with(capacity, warmup);
                shared.set_ready();
                loop {
                    match poll.poll(&mut events, None) {
                        Ok(()) => {}
                        Err(e) if e.kind() == ErrorKind::Interrupted => continue,
                        Err(e) => return Err(format!("poll: {e}")),
                    }
                    if shared.stopped() {
                        return Ok(seen);
                    }
                    seen.take(&shared);
                    seen.acknowledge(&shared);
                }
            })?;
            Ok(Started {
                waker: Waker::Mio(waker),
                thread,
            })
        }
        "C1" => {
            let (ours, theirs) = UnixStream::pair().map_err(|e| format!("pair: {e}"))?;
            ours.set_nonblocking(true)
                .and_then(|()| theirs.set_nonblocking(true))
                .map_err(|e| format!("non-blocking: {e}"))?;
            let thread = spawn_receiver("receiver-c1", r.class.clone(), move || {
                runtime()?.block_on(async move {
                    let stream = tokio::net::UnixStream::from_std(theirs)
                        .map_err(|e| format!("register: {e}"))?;
                    let mut seen = Seen::with(capacity, warmup);
                    let mut sink = [0u8; DRAIN_BYTES];
                    shared.set_ready();
                    loop {
                        stream
                            .readable()
                            .await
                            .map_err(|e| format!("readable: {e}"))?;
                        if shared.stopped() {
                            return Ok(seen);
                        }
                        seen.take(&shared);
                        loop {
                            match stream.try_read(&mut sink) {
                                Ok(0) => return Ok(seen),
                                Ok(_) => {}
                                Err(e) if e.kind() == ErrorKind::WouldBlock => break,
                                Err(e) => return Err(format!("read: {e}")),
                            }
                        }
                        seen.acknowledge(&shared);
                    }
                })
            })?;
            Ok(Started {
                waker: Waker::Socket(ours),
                thread,
            })
        }
        "C2" => {
            let notify = Arc::new(tokio::sync::Notify::new());
            let theirs = Arc::clone(&notify);
            let thread = spawn_receiver("receiver-c2", r.class.clone(), move || {
                runtime()?.block_on(async move {
                    let mut seen = Seen::with(capacity, warmup);
                    shared.set_ready();
                    loop {
                        theirs.notified().await;
                        if shared.stopped() {
                            return Ok(seen);
                        }
                        seen.take(&shared);
                        seen.acknowledge(&shared);
                    }
                })
            })?;
            Ok(Started {
                waker: Waker::Notify(notify),
                thread,
            })
        }
        "C3" => {
            let (sender, mut receiver) = tokio::sync::mpsc::channel(r.channel_capacity.max(1));
            let thread = spawn_receiver("receiver-c3", r.class.clone(), move || {
                runtime()?.block_on(async move {
                    let mut seen = Seen::with(capacity, warmup);
                    shared.set_ready();
                    loop {
                        if receiver.recv().await.is_none() || shared.stopped() {
                            return Ok(seen);
                        }
                        seen.take(&shared);
                        while receiver.try_recv().is_ok() {}
                        seen.acknowledge(&shared);
                    }
                })
            })?;
            Ok(Started {
                waker: Waker::Channel(sender),
                thread,
            })
        }
        "T" => {
            let interval = r.poll_interval;
            let thread = spawn_receiver("receiver-t", r.class.clone(), move || {
                let mut seen = Seen::with(capacity, warmup);
                shared.set_ready();
                loop {
                    thread::sleep(interval);
                    if shared.stopped() {
                        return Ok(seen);
                    }
                    seen.take(&shared);
                    seen.acknowledge(&shared);
                }
            })?;
            Ok(Started {
                waker: Waker::Poll,
                thread,
            })
        }
        other => Err(format!("unknown candidate '{other}'")),
    }
}

/// The `current_thread` runtime of the entry point in form C: it creates no thread. The sockets
/// alone, as the echo server's form C: no timer is used, and an enabled one is looked at on
/// every wait.
fn runtime() -> Result<tokio::runtime::Runtime, String> {
    tokio::runtime::Builder::new_current_thread()
        .enable_io()
        .build()
        .map_err(|e| format!("runtime: {e}"))
}

/// Ends a receiver: tells it to stop, wakes it until it has ended (a wake that finds no
/// receiver waiting is kept by every candidate but T, which looks by itself), and gives what it
/// saw, or its error.
pub fn finish(started: Started, shared: &Shared) -> Result<Seen, String> {
    shared.stop();
    while !started.thread.is_finished() {
        started.waker.wake();
        thread::sleep(FINISH_RETRY);
    }
    started
        .thread
        .join()
        .map_err(|_| "a receiver panicked".to_owned())?
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A wake issued while the receiver reads the clock (between its two reads) is not timed
    /// by that clock: it is left for the next return, which gives it its latency.
    #[test]
    fn a_wake_issued_during_the_reads_is_timed_at_the_next_return() {
        let shared = Shared::new();
        let mut seen = Seen::with(4, 0);
        seen.take_with(&shared, || {
            shared.issue(1, Instant::now());
            shared.now()
        });
        assert!(seen.latencies.is_empty());
        assert_eq!(seen.empty, 1);
        assert_eq!(seen.last, 0);
        thread::sleep(Duration::from_millis(1));
        seen.take(&shared);
        assert_eq!(seen.last, 1);
        assert_eq!(seen.latencies.len(), 1);
        assert!(seen.latencies.first().is_some_and(|ns| *ns >= 1_000_000));
    }
}
