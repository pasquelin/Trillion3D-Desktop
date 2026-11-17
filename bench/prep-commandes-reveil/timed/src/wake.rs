//! The candidates: how the frame thread (the waker) tells the thread of the entry point (the
//! receiver) that a result waits. Each receiver runs in its own thread, in the class of the
//! entry point; it notes, at each wake, the time since the waker began its call.
//!
//! - A1: `Thread::unpark`, the receiver in `park`;
//! - B1: `mio::Waker::wake`, the receiver in `Poll::poll`;
//! - C1: one byte written to a non-blocking socket of a pair (`WouldBlock` ignored), the other
//!   end registered in a `tokio` `current_thread` runtime, the receiver waiting until it is
//!   readable, then emptying it;
//! - C2: `tokio::sync::Notify::notify_one`, the receiver in `notified().await`;
//! - C3: `tokio::sync::mpsc` bounded, `try_send` of a token, the receiver in `recv().await`;
//! - T: no wake; the receiver looks at a counter every poll interval.

use prep_commandes_probe::{nanos, set_class};
use std::io::{ErrorKind, Write};
use std::os::unix::net::UnixStream;
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::thread::{self, JoinHandle, Thread};
use std::time::{Duration, Instant};

/// The candidates, by the names of the demand.
pub const CANDIDATES: [&str; 6] = ["A1", "B1", "C1", "C2", "C3", "T"];

/// The form a candidate belongs to.
pub fn form_of(candidate: &str) -> &'static str {
    match candidate {
        "A1" => "A",
        "B1" => "B",
        "C1" | "C2" | "C3" => "C",
        _ => "none",
    }
}

/// A value alone on its cache line (128 bytes: the line of the reference machine's cores), so
/// that the waker writing one does not slow the receiver reading another.
#[repr(align(128))]
struct Line(AtomicU64);

/// What the waker and the receiver share.
pub struct Shared {
    /// Number of the last wake the waker issued.
    issued: Line,
    /// When the waker began the call of that wake, in ns from `base`.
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
        nanos(self.base.elapsed())
    }

    /// The waker's side, before its call: when the call begins, and the number of the wake.
    pub fn issue(&self, number: u64, at: Instant) {
        self.sent_at.0.store(
            nanos(at.saturating_duration_since(self.base)),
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
    /// allocates for that is not counted with the wakes.
    pub fn wait_ready(&self) {
        while !self.ready.load(Ordering::Acquire) {
            thread::sleep(Duration::from_micros(50));
        }
    }
}

/// What a receiver saw.
#[derive(Default)]
pub struct Seen {
    /// Latency of each wake after the first `warmup`, in ns.
    pub latencies: Vec<u64>,
    /// Returns from the wait with no new wake (spurious, or a poll that found nothing).
    pub empty: u64,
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

    /// The receiver's side, at each return from its wait: the clock first, then the wake.
    fn take(&mut self, shared: &Shared) {
        let now = shared.now();
        let issued = shared.issued.0.load(Ordering::Acquire);
        if issued > self.last {
            let sent = shared.sent_at.0.load(Ordering::Relaxed);
            if issued > self.warmup && self.latencies.len() < self.latencies.capacity() {
                self.latencies.push(now.saturating_sub(sent));
            }
            self.last = issued;
            shared.seen.0.store(issued, Ordering::Release);
        } else {
            self.empty += 1;
        }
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
    pub waker: Arc<Waker>,
    pub thread: JoinHandle<Result<Seen, String>>,
}

/// Starts the receiver of `candidate`, in its own thread, its class posed first.
pub fn start(candidate: &str, shared: &Arc<Shared>, r: &Receiving) -> Result<Started, String> {
    let shared = Arc::clone(shared);
    let (class, capacity, warmup) = (r.class.clone(), r.capacity, r.warmup);
    let spawn = |name: &str, body: Box<dyn FnOnce() -> Result<Seen, String> + Send>| {
        thread::Builder::new()
            .name(name.to_owned())
            .spawn(move || {
                set_class(&class)?;
                body()
            })
            .map_err(|e| format!("{name}: {e}"))
    };
    match candidate {
        "A1" => {
            let thread = spawn(
                "receiver-a1",
                Box::new(move || {
                    let mut seen = Seen::with(capacity, warmup);
                    shared.set_ready();
                    while !shared.stopped() {
                        thread::park();
                        seen.take(&shared);
                    }
                    Ok(seen)
                }),
            )?;
            let waker = Arc::new(Waker::Unpark(thread.thread().clone()));
            Ok(Started { waker, thread })
        }
        "B1" => {
            const WAKE: mio::Token = mio::Token(0);
            let mut poll = mio::Poll::new().map_err(|e| format!("poll: {e}"))?;
            let waker =
                mio::Waker::new(poll.registry(), WAKE).map_err(|e| format!("waker: {e}"))?;
            let thread = spawn(
                "receiver-b1",
                Box::new(move || {
                    let mut events = mio::Events::with_capacity(1);
                    let mut seen = Seen::with(capacity, warmup);
                    shared.set_ready();
                    while !shared.stopped() {
                        match poll.poll(&mut events, None) {
                            Ok(()) => seen.take(&shared),
                            Err(e) if e.kind() == ErrorKind::Interrupted => {}
                            Err(e) => return Err(format!("poll: {e}")),
                        }
                    }
                    Ok(seen)
                }),
            )?;
            Ok(Started {
                waker: Arc::new(Waker::Mio(waker)),
                thread,
            })
        }
        "C1" => {
            let (ours, theirs) = UnixStream::pair().map_err(|e| format!("pair: {e}"))?;
            ours.set_nonblocking(true)
                .and_then(|()| theirs.set_nonblocking(true))
                .map_err(|e| format!("non-blocking: {e}"))?;
            let thread = spawn(
                "receiver-c1",
                Box::new(move || {
                    runtime()?.block_on(async move {
                        let stream = tokio::net::UnixStream::from_std(theirs)
                            .map_err(|e| format!("register: {e}"))?;
                        let mut seen = Seen::with(capacity, warmup);
                        let mut sink = [0u8; 256];
                        shared.set_ready();
                        while !shared.stopped() {
                            stream
                                .readable()
                                .await
                                .map_err(|e| format!("readable: {e}"))?;
                            seen.take(&shared);
                            loop {
                                match stream.try_read(&mut sink) {
                                    Ok(0) => return Ok(seen),
                                    Ok(_) => {}
                                    Err(e) if e.kind() == ErrorKind::WouldBlock => break,
                                    Err(e) => return Err(format!("read: {e}")),
                                }
                            }
                        }
                        Ok(seen)
                    })
                }),
            )?;
            Ok(Started {
                waker: Arc::new(Waker::Socket(ours)),
                thread,
            })
        }
        "C2" => {
            let notify = Arc::new(tokio::sync::Notify::new());
            let theirs = Arc::clone(&notify);
            let thread = spawn(
                "receiver-c2",
                Box::new(move || {
                    runtime()?.block_on(async move {
                        let mut seen = Seen::with(capacity, warmup);
                        shared.set_ready();
                        while !shared.stopped() {
                            theirs.notified().await;
                            seen.take(&shared);
                        }
                        Ok(seen)
                    })
                }),
            )?;
            Ok(Started {
                waker: Arc::new(Waker::Notify(notify)),
                thread,
            })
        }
        "C3" => {
            let (sender, mut receiver) = tokio::sync::mpsc::channel(r.channel_capacity.max(1));
            let thread = spawn(
                "receiver-c3",
                Box::new(move || {
                    runtime()?.block_on(async move {
                        let mut seen = Seen::with(capacity, warmup);
                        shared.set_ready();
                        while !shared.stopped() {
                            if receiver.recv().await.is_none() {
                                break;
                            }
                            seen.take(&shared);
                            while receiver.try_recv().is_ok() {}
                        }
                        Ok(seen)
                    })
                }),
            )?;
            Ok(Started {
                waker: Arc::new(Waker::Channel(sender)),
                thread,
            })
        }
        "T" => {
            let interval = r.poll_interval;
            let thread = spawn(
                "receiver-t",
                Box::new(move || {
                    let mut seen = Seen::with(capacity, warmup);
                    shared.set_ready();
                    while !shared.stopped() {
                        thread::sleep(interval);
                        seen.take(&shared);
                    }
                    Ok(seen)
                }),
            )?;
            Ok(Started {
                waker: Arc::new(Waker::Poll),
                thread,
            })
        }
        other => Err(format!("unknown candidate '{other}'")),
    }
}

/// The `current_thread` runtime of the entry point in form C: it creates no thread.
fn runtime() -> Result<tokio::runtime::Runtime, String> {
    tokio::runtime::Builder::new_current_thread()
        .enable_all()
        .build()
        .map_err(|e| format!("runtime: {e}"))
}

/// Ends a receiver: tells it to stop, wakes it until it has ended (a wake that finds no
/// receiver waiting is kept by every candidate but T, which looks by itself), and gives what it
/// saw.
pub fn finish(started: Started, shared: &Shared) -> Result<Seen, String> {
    shared.stop();
    while !started.thread.is_finished() {
        started.waker.wake();
        thread::sleep(Duration::from_micros(200));
    }
    started
        .thread
        .join()
        .map_err(|_| "a receiver panicked".to_owned())?
}
