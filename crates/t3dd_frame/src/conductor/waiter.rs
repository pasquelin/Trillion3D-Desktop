//! How the conductor sleeps and how it is woken (`docs/specs/P1-coeur-du-moteur/002-boucle-d-image/002-architecture-conducteur-et-lots.md` §3.5, §3.16 point 7):
//! the handle that wakes it, the waiters, and the precision of their wakes.

use core::num::NonZeroUsize;
use std::sync::Arc;
#[cfg(target_vendor = "apple")]
use std::sync::OnceLock;
use std::sync::atomic::{AtomicBool, AtomicU8, AtomicU32, AtomicUsize, Ordering};
use std::task::{Wake, Waker};
use std::thread::Thread;

use t3dd_base::{MonotonicClock, NanoDuration, Nanos, PERMILLE};

/// Why the conductor's wait returned.
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
pub enum WakeCause {
    /// Its deadline passed.
    Deadline,
    /// It was woken before: a lot that asked for it ended, a command came, a source beat;
    /// or the system woke it for nothing, which costs one empty cycle.
    Woken,
}

/// How the conductor waits: the value of `frame.wait.method`, read in `frame.status`.
#[derive(
    Clone,
    Copy,
    PartialEq,
    Eq,
    Hash,
    Debug,
    Default,
    t3dd_settings::SettingChoice,
    t3dd_reflect::Reflect,
)]
#[reflect(name = "frame.wait_method_choice")]
#[setting_choice(table, read, byte, wide, crate)]
pub enum WaitMethod {
    /// A park of the thread until the deadline (`ParkWaiter`): what the rule of the setting
    /// gives where the system is not known.
    #[default]
    Park,
    /// A park until a margin before the deadline, then a spin (`ParkWaiter` with a margin).
    ParkThenSpin,
    /// Helpers sleep to the deadline and wake the conductor, which parks without a deadline
    /// (`HelperSleepWaiter`): the safe fallback of Windows.
    HelperSleep,
    /// A futex wait with an absolute deadline on the monotonic clock of the system
    /// (`FutexDeadlineWaiter`): Linux and Android.
    FutexDeadline,
    /// A timer of the kernel asked without the margin the system gives itself
    /// (`StrictTimerWaiter`): the systems of Apple.
    StrictTimer,
}

/// What the conductor's waits are worth: the lateness of its wakes past their deadline, at
/// the 99th and 99.9th centiles of a sliding window, and how it waits. A wake late moves the
/// start of a step, never what it computes.
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
pub struct WaitPrecision {
    /// The lateness at the 99th centile, in nanoseconds, rounded up to its class.
    pub p99_ns: u64,
    /// The lateness at the 99.9th centile, in nanoseconds, rounded up to its class.
    pub p999_ns: u64,
    /// How it waits.
    pub method: WaitMethod,
    /// The wakes at a deadline in the window.
    pub samples: u32,
}

/// The handle that wakes the conductor: lock-free, it never allocates. A wake sets the flag
/// of the conductor, then moves only what the wait in force sleeps on: under Linux and Android,
/// the futex word while a futex wait is in force, under the systems of Apple, the queue of events
/// while a strict wait is (a system call only when the conductor sleeps on it); otherwise, it
/// unparks its thread. One store, one read of the method, one action.
///
/// Every wake of the conductor goes through its handle: the waits of the engine sleep on a
/// flag of their own, on the word or on the queue, which only a handle moves, so that an unpark of the
/// conductor's thread from anywhere else ends no wait. Every wait of a conductor is made over
/// one handle, whatever its method (`FrameWaitSettings::make_waiter_over`): a wait that replaces
/// another at a boundary keeps the handles already given out, and a wake not yet taken.
#[derive(Clone, Debug)]
pub struct WakeHandle {
    target: Arc<WakeTarget>,
}

/// What a wake reaches: the conductor's thread, its flag, and the word a futex wait sleeps on.
#[derive(Debug)]
struct WakeTarget {
    /// The thread, unparked after its flag is set: a wait that loops on its flag tells a wake
    /// from a token left, or taken, by any other park of the same thread (`ParkWaiter`, the
    /// waiter with helpers).
    thread: Thread,
    /// Set by a wake, taken by a wait that parks.
    woken: Arc<AtomicBool>,
    /// The word of a futex wait (Linux, Android), moved by a wake while a futex wait is in
    /// force.
    #[cfg(any(target_os = "linux", target_os = "android"))]
    word: Arc<super::futex::FutexWord>,
    /// Whether the wait in force sleeps on the word (Linux, Android): set by each wait when it
    /// is made, read by each wake.
    #[cfg(any(target_os = "linux", target_os = "android"))]
    by_futex: AtomicBool,
    /// The queue of events a strict wait sleeps on (Apple), opened by the first one.
    #[cfg(target_vendor = "apple")]
    queue: OnceLock<super::strict_timer::WakeQueue>,
    /// Whether the wait in force sleeps on the queue (Apple): set by each wait when it is made,
    /// read by each wake.
    #[cfg(target_vendor = "apple")]
    by_queue: AtomicBool,
}

impl WakeTarget {
    /// Wakes the wait in force: the flag first, then the method of the wait read, then only
    /// what that wait sleeps on — the word of a futex wait, the queue of a strict wait, or the
    /// thread.
    ///
    /// No wake is lost while a new wait replaces the one in force: the new wait writes its
    /// method, then reads what it sleeps on — the flag before a park or a sleep on the queue, the
    /// count then the flag for a futex wait (`FutexDeadlineWaiter::over`) —, all in the one order of `SeqCst`. A
    /// wake that read the old method stored its flag before that read, so before the method
    /// was written, so before the new wait reads the flag: the new wait sees the flag and
    /// returns at once. A wake that read the new method moves what the new wait sleeps on.
    #[inline]
    fn wake_now(&self) {
        self.woken.store(true, Ordering::SeqCst);
        #[cfg(any(target_os = "linux", target_os = "android"))]
        if self.by_futex.load(Ordering::SeqCst) {
            self.word.wake();
            return;
        }
        #[cfg(target_vendor = "apple")]
        if self.by_queue.load(Ordering::SeqCst)
            && let Some(queue) = self.queue.get()
        {
            queue.wake();
            return;
        }
        self.thread.unpark();
    }
}

impl Wake for WakeTarget {
    fn wake(self: Arc<Self>) {
        self.wake_now();
    }

    fn wake_by_ref(self: &Arc<Self>) {
        self.wake_now();
    }
}

impl WakeHandle {
    /// The handle of the thread that calls it: made on the conductor's thread.
    pub fn of_current_thread() -> Self {
        Self::of_flagged_thread(Arc::new(AtomicBool::new(false)))
    }

    /// The handle of the calling thread, which sets `woken` before it unparks the thread.
    pub(crate) fn of_flagged_thread(woken: Arc<AtomicBool>) -> Self {
        Self {
            target: Arc::new(WakeTarget {
                thread: std::thread::current(),
                woken,
                #[cfg(any(target_os = "linux", target_os = "android"))]
                word: Arc::default(),
                #[cfg(any(target_os = "linux", target_os = "android"))]
                by_futex: AtomicBool::new(false),
                #[cfg(target_vendor = "apple")]
                queue: OnceLock::new(),
                #[cfg(target_vendor = "apple")]
                by_queue: AtomicBool::new(false),
            }),
        }
    }

    /// The wait made over this handle sleeps on the futex word (`true`) or parks the thread
    /// (`false`): each wake moves only that from now on. Written by each wait when it is made,
    /// on the conductor's thread, before the wait reads what it sleeps on (`wake_now`).
    ///
    /// Any wait that replaces a futex wait — a park, the helpers, or another futex wait, whose
    /// count read anew would take such a wake for seen — raises the flag itself: at most one
    /// empty cycle, at the change of wait only. A wake under the futex wait stores the flag,
    /// then moves the count; the futex wait, at each return, reads the count then takes the
    /// flag (`FutexDeadlineWaiter::take_wakes`). A wake whose flag it took before its count
    /// moved is left in the word alone, which the futex wait would have seen at its next wait,
    /// but a park never reads, and a new futex wait reads as seen. The exchange below happens
    /// after the last return of the futex
    /// wait, on the same thread: every such wake read the old method before it, so it stored its
    /// flag before it too; raising the flag after the exchange covers it, whatever the futex
    /// wait took. A wake that reads the new method sets the flag and unparks the thread.
    #[cfg(any(target_os = "linux", target_os = "android"))]
    pub(crate) fn sleeps_on_futex(&self, futex: bool) {
        let was = self.target.by_futex.swap(futex, Ordering::SeqCst);
        if was {
            self.target.woken.store(true, Ordering::SeqCst);
        }
    }

    /// The wait made over this handle sleeps on the queue of events, opened if no strict wait did
    /// before: each wake moves only that from now on. Written on the conductor's thread, before the
    /// wait reads the flag (`wake_now`), the one thing that says a wake: none is left in the queue.
    ///
    /// # Errors
    ///
    /// The system refused the queue: the wait in force goes on being woken as before.
    #[cfg(target_vendor = "apple")]
    pub(crate) fn sleep_on_queue(&self) -> std::io::Result<()> {
        if self.target.queue.get().is_none() {
            let queue = super::strict_timer::WakeQueue::open()?;
            // Made on the conductor's thread alone: never set twice.
            let _ = self.target.queue.set(queue);
        }
        self.target.by_queue.store(true, Ordering::SeqCst);
        Ok(())
    }

    /// The wait made over this handle parks the thread: each wake unparks it from now on.
    #[cfg(target_vendor = "apple")]
    pub(crate) fn sleep_on_thread(&self) {
        self.target.by_queue.store(false, Ordering::SeqCst);
    }

    /// The queue of events a strict wait sleeps on, once one opened it.
    #[cfg(target_vendor = "apple")]
    pub(crate) fn queue(&self) -> Option<&super::strict_timer::WakeQueue> {
        self.target.queue.get()
    }

    /// The thread the handle unparks: the conductor's, which the helpers of a wait wake.
    #[cfg(not(all(target_arch = "wasm32", target_os = "unknown")))]
    pub(crate) fn thread(&self) -> &Thread {
        &self.target.thread
    }

    /// The flag a wake sets, which a wait that parks takes.
    pub(crate) fn woken(&self) -> &Arc<AtomicBool> {
        &self.target.woken
    }

    /// Whether `other` wakes the same wait: made from the same handle.
    pub(crate) fn same_as(&self, other: &Self) -> bool {
        Arc::ptr_eq(&self.target, &other.target)
    }

    /// The word a wake moves, which a futex wait sleeps on.
    #[cfg(any(target_os = "linux", target_os = "android"))]
    pub(crate) fn futex_word(&self) -> &Arc<super::futex::FutexWord> {
        &self.target.word
    }

    /// Wakes the conductor; a wake that comes while it is awake makes its next wait return
    /// at once, so that no wake is lost.
    #[inline]
    pub fn wake(&self) {
        self.target.wake_now();
    }

    /// The handle as a `Waker`, for the journal, which wakes the loop at rest: one count of
    /// a shared pointer, no allocation.
    pub fn to_waker(&self) -> Waker {
        Waker::from(Arc::clone(&self.target))
    }
}

/// How the conductor sleeps, so that the work package of presentation may replace it.
pub trait ConductorWaiter: Send {
    /// Sleeps until `deadline`, or without end; returns earlier when woken. A spurious
    /// return is allowed: it costs one empty cycle.
    fn wait_until(&mut self, deadline: Option<Nanos>) -> WakeCause;
    /// The handle that wakes it.
    fn wake_handle(&self) -> WakeHandle;
    /// The lateness of its wakes past their deadlines, and how it waits.
    fn precision(&self) -> WaitPrecision;
    /// The reading end of the lateness of its wakes, and how it waits: what the board of the
    /// state of the loop shares, so that a command computes the centiles, never a cycle.
    fn lateness(&self) -> LatenessReader;
    /// Its window of lateness, which a wait that replaces it at a boundary takes over, so that
    /// the board of the state of the loop goes on reading the same window; none by default: the
    /// wait that replaces it then keeps its own.
    fn window_mut(&mut self) -> Option<&mut LatenessWindow> {
        None
    }
}

/// Fixed (format): the classes of the lateness of a wake, four per power of two, so that a
/// class covers at most a quarter of its value: the resolution `WaitPrecision` reports, not
/// a behaviour. The centiles it gives are rounded up to the top of their class, and the
/// range covers every `u64`.
const CLASSES_PER_OCTAVE_BITS: u32 = 2;
/// The classes of an octave: four.
const CLASSES_PER_OCTAVE: u64 = 1 << CLASSES_PER_OCTAVE_BITS;
/// The classes of the lateness: four below four nanoseconds, then four for each octave of the
/// leading bit, from the third bit to the last: 252, the last reached by `u64::MAX`.
const CLASSES: usize =
    ((u64::BITS - CLASSES_PER_OCTAVE_BITS + 1) as usize) << CLASSES_PER_OCTAVE_BITS;

/// Fixed (format): the centile `WaitPrecision::p99_ns` reports, 99 %, in thousandths.
const P99_PERMILLE: u64 = 990;
/// Fixed (format): the centile `WaitPrecision::p999_ns` reports, 99.9 %, in thousandths.
const P999_PERMILLE: u64 = 999;

/// The class of `value`: its octave, then its two bits below the leading one.
#[inline]
fn class_of(value: u64) -> usize {
    if value < CLASSES_PER_OCTAVE {
        // The values below four have classes of their own.
        return usize::try_from(value).unwrap_or(0);
    }
    let octave = u64::BITS - 1 - value.leading_zeros();
    let shift = octave - CLASSES_PER_OCTAVE_BITS;
    let sub = (value >> shift) & (CLASSES_PER_OCTAVE - 1);
    let class = (u64::from(octave - CLASSES_PER_OCTAVE_BITS + 1) << CLASSES_PER_OCTAVE_BITS) + sub;
    usize::try_from(class).unwrap_or(CLASSES - 1)
}

/// The largest value of `class`: what a centile in it is rounded up to.
#[inline]
fn class_top(class: usize) -> u64 {
    // The top class ends at `u64::MAX`; any other, at the first value of the next, less one.
    let next = class + 1;
    if next >= CLASSES {
        return u64::MAX;
    }
    let next = u64::try_from(next).unwrap_or(u64::MAX);
    if next < CLASSES_PER_OCTAVE {
        return next - 1;
    }
    // The first value of class `next`: its leading bit and its two bits below; the shift is at
    // most 61 below the top class, so nothing overflows.
    let shift = (next >> CLASSES_PER_OCTAVE_BITS) - 1;
    ((CLASSES_PER_OCTAVE + (next & (CLASSES_PER_OCTAVE - 1))) << shift) - 1
}

/// What a window of lateness counts: how many wakes it holds, and how many fall in each class.
/// Written by plain relaxed stores of the waiter alone, read without a lock from any thread.
#[derive(Debug)]
struct LatenessCounts {
    filled: AtomicUsize,
    classes: [AtomicU32; CLASSES],
    /// The rank of the method of the wait that writes the window now: a wait that replaces
    /// another takes its window over, and says its own method.
    method: AtomicU8,
}

impl LatenessCounts {
    /// Nothing counted.
    fn new() -> Self {
        Self {
            filled: AtomicUsize::new(0),
            classes: [const { AtomicU32::new(0) }; CLASSES],
            method: AtomicU8::new(WaitMethod::Park.byte()),
        }
    }

    /// One wake more in the class `class`: a relaxed load and store, the writer alone writes.
    #[inline]
    fn count_in(&self, class: usize) {
        self.recount(class, |count| count.saturating_add(1));
    }

    /// One wake less in the class `class`.
    #[inline]
    fn count_out(&self, class: usize) {
        self.recount(class, |count| count.saturating_sub(1));
    }

    /// The count of the class `class` changed by `change`: a relaxed load and store, the writer
    /// alone writes.
    #[inline]
    fn recount(&self, class: usize, change: impl FnOnce(u32) -> u32) {
        if let Some(count) = self.classes.get(class) {
            count.store(change(count.load(Ordering::Relaxed)), Ordering::Relaxed);
        }
    }

    /// The precision the counts give, for `method`: the centiles the design names, 99 and
    /// 99.9, in thousandths, over the counts read once each.
    fn precision(&self, method: WaitMethod) -> WaitPrecision {
        let mut classes = [0_u32; CLASSES];
        for (read, count) in classes.iter_mut().zip(&self.classes) {
            *read = count.load(Ordering::Relaxed);
        }
        WaitPrecision {
            p99_ns: centile(&classes, P99_PERMILLE),
            p999_ns: centile(&classes, P999_PERMILLE),
            method,
            samples: t3dd_base::saturated_u32(self.filled.load(Ordering::Relaxed)),
        }
    }
}

/// The lateness at the `permille`-th thousandth of the wakes counted in `classes`, rounded up
/// to its class; 0 when none is.
fn centile(classes: &[u32; CLASSES], permille: u64) -> u64 {
    let total: u64 = classes.iter().map(|&count| u64::from(count)).sum();
    if total == 0 {
        return 0;
    }
    let rank = (total * permille).div_ceil(PERMILLE).max(1);
    let mut seen = 0_u64;
    for (class, &count) in classes.iter().enumerate() {
        seen += u64::from(count);
        if seen >= rank {
            return class_top(class);
        }
    }
    u64::MAX
}

/// The lateness of the last wakes at a deadline: a ring of `window` values reserved once,
/// and a histogram of fixed classes over them, so that a centile is read in a constant time
/// and nothing is allocated per wake. Its fill and its histogram are shared with a reader.
///
/// A waiter written outside this crate keeps one: it makes it when it is made, calls
/// `outcome` when each of its waits returns, gives `reader` from `ConductorWaiter::lateness`
/// and `precision` from `ConductorWaiter::precision`, so that the state of the loop says the
/// precision of its wakes.
#[derive(Debug)]
pub struct LatenessWindow {
    values: Vec<u64>,
    next: usize,
    counts: Arc<LatenessCounts>,
}

impl LatenessWindow {
    /// A window of `window` wakes, never none, by its type: `frame.wait.precision_window`.
    #[inline]
    pub fn new(window: NonZeroUsize) -> Self {
        Self {
            values: vec![0; window.get()],
            next: 0,
            counts: Arc::new(LatenessCounts::new()),
        }
    }

    /// Says why a wait returned at `after`: at its `deadline`, whose lateness it records, or
    /// woken before.
    #[inline]
    pub fn outcome(&mut self, after: Nanos, deadline: Option<Nanos>) -> WakeCause {
        match deadline {
            Some(deadline) if after >= deadline => {
                self.record(after.0 - deadline.0);
                WakeCause::Deadline
            }
            _ => WakeCause::Woken,
        }
    }

    /// Records a wake `late_ns` past its deadline; the oldest leaves the window. One or two
    /// relaxed stores of a class, one of the fill until the window is full.
    #[inline]
    pub fn record(&mut self, late_ns: u64) {
        let window = self.values.len();
        let filled = self.counts.filled.load(Ordering::Relaxed);
        if filled == window {
            if let Some(old) = self.values.get(self.next).copied() {
                self.counts.count_out(class_of(old));
            }
        } else {
            self.counts.filled.store(filled + 1, Ordering::Relaxed);
        }
        if let Some(slot) = self.values.get_mut(self.next) {
            *slot = late_ns;
        }
        self.counts.count_in(class_of(late_ns));
        // Back to the start past the end: a comparison, not a division per wake.
        let next = self.next + 1;
        self.next = if next == window { 0 } else { next };
    }

    /// The precision the window gives, for a waiter that waits by `method`: the centiles 99
    /// and 99.9 of the wakes it holds, computed on the calling thread, with their count. What
    /// a waiter gives from `ConductorWaiter::precision`.
    #[inline]
    pub fn precision(&self, method: WaitMethod) -> WaitPrecision {
        self.counts.precision(method)
    }

    /// The reading end of the window, for a waiter that waits by `method`, which every reader
    /// of the window says from now on.
    #[inline]
    pub fn reader(&self, method: WaitMethod) -> LatenessReader {
        self.counts.method.store(method.byte(), Ordering::Relaxed);
        LatenessReader {
            counts: Arc::clone(&self.counts),
        }
    }
}

/// The reading end of the lateness of the wakes of a waiter, and how it waits: cloned at will,
/// read from any thread without a lock. The centiles are computed by who reads them.
#[derive(Clone, Debug)]
pub struct LatenessReader {
    counts: Arc<LatenessCounts>,
}

impl LatenessReader {
    /// How the waiter that writes the window waits.
    pub(crate) fn method(&self) -> WaitMethod {
        WaitMethod::from_byte(self.counts.method.load(Ordering::Relaxed)).unwrap_or_default()
    }

    /// The precision of the wakes now: the centiles computed on the calling thread.
    pub(crate) fn precision(&self) -> WaitPrecision {
        self.counts.precision(self.method())
    }
}

/// The wait of P1 on every platform but Windows and Xbox: a park of the conductor's thread
/// until the deadline (`std::thread::park_timeout`; under macOS, a semaphore of libdispatch
/// with a relative delay: no lock, no allocation, no yield of the core), woken by an unpark.
/// With a margin (`frame.wait.spin_margin_us`, 0 by default), it parks until the margin
/// before the deadline, then spins to it.
///
/// It sleeps on a flag of its own, which its handle sets before the unpark: it takes the flag
/// just before it parks and at each return of a park, and only a flag set ends the wait as
/// woken. A token of the thread left or taken by another park of the same thread (a lock or a
/// one-time initialisation of the standard library, which park the thread under macOS; a
/// library) neither ends a wait for nothing nor loses a wake; an unpark of the thread that does
/// not go through its handle ends no wait.
#[derive(Debug)]
pub struct ParkWaiter {
    clock: MonotonicClock,
    handle: WakeHandle,
    /// Set by a wake through `handle`, taken by the wait.
    woken: Arc<AtomicBool>,
    spin_margin_ns: u64,
    window: LatenessWindow,
}

impl ParkWaiter {
    /// A waiter for the calling thread, which must be the conductor's: `clock` is the
    /// engine's, `spin_margin` the value of `frame.wait.spin_margin_us`, `window` the wakes
    /// its precision is measured over, never none, by its type:
    ///
    /// ```compile_fail,E0308
    /// let clock = t3dd_base::MonotonicClock::start();
    /// let waiter =
    ///     t3dd_frame::conductor::ParkWaiter::new(clock, t3dd_base::NanoDuration(0), 0);
    /// ```
    pub fn new(clock: MonotonicClock, spin_margin: NanoDuration, window: NonZeroUsize) -> Self {
        Self::over(WakeHandle::of_current_thread(), clock, spin_margin, window)
    }

    /// The same, woken by `handle`, the conductor's, and its flag: a wake given to it and not
    /// yet taken ends its first wait.
    pub(crate) fn over(
        handle: WakeHandle,
        clock: MonotonicClock,
        spin_margin: NanoDuration,
        window: NonZeroUsize,
    ) -> Self {
        // From now on a wake unparks the thread; the flag is read by the first wait, after.
        #[cfg(any(target_os = "linux", target_os = "android"))]
        handle.sleeps_on_futex(false);
        #[cfg(target_vendor = "apple")]
        handle.sleep_on_thread();
        Self {
            clock,
            woken: Arc::clone(handle.woken()),
            handle,
            spin_margin_ns: spin_margin.0,
            window: LatenessWindow::new(window),
        }
    }

    /// The waiter of the conductor, for the programs of tests: a waiter woken by `handle`, which
    /// the conductors a test makes one after the other on one board share.
    #[cfg(any(test, all(feature = "test-support", debug_assertions)))]
    pub fn woken_by(
        handle: WakeHandle,
        clock: MonotonicClock,
        spin_margin: NanoDuration,
        window: NonZeroUsize,
    ) -> Self {
        Self::over(handle, clock, spin_margin, window)
    }

    fn method(&self) -> WaitMethod {
        if self.spin_margin_ns == 0 {
            WaitMethod::Park
        } else {
            WaitMethod::ParkThenSpin
        }
    }
}

impl ConductorWaiter for ParkWaiter {
    fn wait_until(&mut self, deadline: Option<Nanos>) -> WakeCause {
        let Some(deadline) = deadline else {
            // The flag taken just before each park, nothing else between the two: a return
            // without it is another park's token, and parks again.
            while !self.woken.swap(false, Ordering::SeqCst) {
                std::thread::park();
            }
            return WakeCause::Woken;
        };
        let now = self.clock.now();
        if now >= deadline {
            // No wait took place: nothing to measure
            // (`docs/specs/P1-coeur-du-moteur/002-boucle-d-image/002-architecture-conducteur-et-lots.md`
            // A9.8).
            return WakeCause::Deadline;
        }
        let margin_start = Nanos(deadline.0.saturating_sub(self.spin_margin_ns));
        let mut after = now;
        if margin_start > now {
            if self.woken.swap(false, Ordering::SeqCst) {
                // Woken while awake: back at once.
                return WakeCause::Woken;
            }
            loop {
                std::thread::park_timeout(core::time::Duration::from_nanos(
                    margin_start.0 - after.0,
                ));
                after = self.clock.now();
                if self.woken.swap(false, Ordering::SeqCst) {
                    // Woken: back at once.
                    return WakeCause::Woken;
                }
                if after >= margin_start {
                    break;
                }
                // A return without the flag before the margin: a token of another park of the
                // thread, or a return of the system for nothing; parked again for the rest.
            }
        }
        // Inside the margin, it spins to the deadline without reading the flag. A wake that
        // comes during the spin stays in the flag and makes the next wait return at once: it
        // is served at most one margin late.
        while after < deadline {
            core::hint::spin_loop();
            after = self.clock.now();
        }
        self.window.outcome(after, Some(deadline))
    }

    fn wake_handle(&self) -> WakeHandle {
        self.handle.clone()
    }

    fn precision(&self) -> WaitPrecision {
        self.window.precision(self.method())
    }

    fn lateness(&self) -> LatenessReader {
        self.window.reader(self.method())
    }

    fn window_mut(&mut self) -> Option<&mut LatenessWindow> {
        Some(&mut self.window)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Fixed (test): the deadline of the wait whose wake had its token taken.
    const TOKEN_TAKEN_DEADLINE: core::time::Duration = core::time::Duration::from_secs(2);
    /// Fixed (test): how soon that wait returns woken.
    const TOKEN_TAKEN_MARGIN: core::time::Duration = core::time::Duration::from_millis(100);
    /// Fixed (test): the park that takes the token, as a lock of the standard library would.
    const TOKEN_TAKER: core::time::Duration = core::time::Duration::from_millis(5);

    /// Another thread wakes the wait by its handle; the thread of the wait then takes the token
    /// by a short park of its own (what a lock of the standard library does) and waits for a
    /// deadline two seconds away: the wake still ends it, at once (`docs/specs/P1-coeur-du-moteur/001-socle-du-moteur-et-reglages/001-core-sommaire-et-validation.md`).
    #[test]
    fn a_wake_whose_token_was_taken_still_ends_the_wait() {
        let Some(wakes) = NonZeroUsize::new(8) else {
            panic!("a window of wakes");
        };
        let clock = MonotonicClock::start();
        let mut waiter = ParkWaiter::new(clock, NanoDuration(0), wakes);
        let handle = waiter.wake_handle();
        let waker = std::thread::spawn(move || handle.wake());
        if waker.join().is_err() {
            panic!("the thread that wakes ended badly");
        }
        // The token the wake left, taken by another park of the same thread.
        std::thread::park_timeout(TOKEN_TAKER);
        let began = std::time::Instant::now();
        let deadline = Nanos(
            clock
                .now()
                .0
                .saturating_add(t3dd_base::NanoDuration::from_duration(TOKEN_TAKEN_DEADLINE).0),
        );
        let cause = waiter.wait_until(Some(deadline));
        let waited = began.elapsed();
        assert_eq!(cause, WakeCause::Woken);
        assert!(waited < TOKEN_TAKEN_MARGIN, "the wait lasted {waited:?}");
    }

    #[test]
    fn classes_cover_their_values_within_a_quarter() {
        let mut value = 0_u64;
        while value < (1 << 40) {
            let class = class_of(value);
            let top = class_top(class);
            assert!(top >= value, "{value} in class {class}, top {top}");
            assert!(top - value <= value / 3 + 1, "{value}: top {top}");
            if class > 0 {
                assert!(class_top(class - 1) < value, "{value}: below");
            }
            value = value * 9 / 8 + 1;
        }
    }

    /// Every class of the table is reached, each from its first value, the last by
    /// `u64::MAX`: the table holds not one class more.
    #[test]
    fn the_last_class_is_that_of_the_largest_lateness() {
        assert_eq!(class_of(u64::MAX), CLASSES - 1);
        let mut first = 0_u64;
        for class in 0..CLASSES {
            assert_eq!(class_of(first), class, "first value {first}");
            let top = class_top(class);
            assert_eq!(class_of(top), class, "top {top}");
            first = top.wrapping_add(1);
        }
        assert_eq!(first, 0, "the last class ends at the largest value");
    }

    #[test]
    fn window_forgets_its_oldest() {
        let Some(wakes) = NonZeroUsize::new(100) else {
            panic!("a window of wakes");
        };
        let mut window = LatenessWindow::new(wakes);
        for _ in 0..100 {
            window.record(1_000_000);
        }
        assert!(window.precision(WaitMethod::Park).p99_ns >= 1_000_000);
        for _ in 0..100 {
            window.record(10);
        }
        let precision = window.precision(WaitMethod::Park);
        assert!(precision.p99_ns < 16);
        assert_eq!(precision.samples, 100);
        // Its reader reads the same.
        assert_eq!(window.reader(WaitMethod::Park).precision(), precision);
    }

    /// The ring goes back to its start at its end, never past it nor before: each wake past
    /// the window takes the place of the oldest, and the last of the first round leaves with
    /// the last wake of the second.
    #[test]
    fn window_wraps_at_its_end() {
        let Some(wakes) = NonZeroUsize::new(3) else {
            panic!("a window of wakes");
        };
        let mut window = LatenessWindow::new(wakes);
        for _ in 0..3 {
            window.record(1_000);
        }
        for round in 1..=3 {
            window.record(1);
            let precision = window.precision(WaitMethod::Park);
            assert_eq!(precision.samples, 3);
            // The largest of the three, at the 99.9th centile.
            assert_eq!(precision.p999_ns >= 1_000, round < 3, "round {round}");
        }
    }
}
