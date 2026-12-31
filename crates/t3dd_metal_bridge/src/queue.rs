//! The timelines of the native queues and their submission tokens (`docs/specs/P2-fenetre-carte-graphique-et-affichage/010-carte-graphique/005-gpu-files-compteurs-coupures-de-sync.md` §3.9,
//! §3.11; invariant 6 of §10; P73, P74 and P75 of the audit).
//!
//! Each native queue has a counter of 64 bits that only grows: the value its last submission
//! signals. The boundary holds it and gives the next value to the submission itself, never the
//! caller (P73). A wait is taken only towards a value already submitted on its queue (P74). A
//! native queue is submitted to only by the holder of its token (P75, invariant 6): a box of one
//! place, taken by a pop and given back by a push, which holds the array of the addresses of the
//! command buffers one call of Metal 4 commits (P72). A submission that finds the box empty is
//! refused, never made. The array is reserved at the opening, at `gpu.pools.max_per_queue` places
//! under Metal 4, and never grows: only a submission takes the token out. Each queue has as many
//! places ([`PoolPlace`]) as its array: each is held by a command pool and by each set of its
//! parts, past the pool, and a pool has one batch open at a time, so a submission never has more
//! batches than places.
//!
//! **The marks of the commit feedback (Metal 4).** Each place is an index in the table of the
//! queue's marks ([`FeedbackMark`]), made at the opening: two counters, the value **armed** by the
//! last commit made with the options of the place's parts, written just before that commit, and
//! the value **returned**, copied from the armed one by the block Metal calls once it is done with
//! that commit. Parts reopen once the mark their last submission noted returned their value: the
//! value the GPU reached says the GPU is done, not that Metal is done giving the memory of the
//! command buffer back to its allocator. A place is taken again only free and with no feedback
//! awaited.
//!
//! The native queues themselves ([`QueueObject`]): Metal 4 command queues, or Metal 3 command
//! queues, chosen at the opening; `objc2-metal` marks both `Send` and `Sync`, and Metal says
//! command queues are safe between threads ("in general, command queues are thread-safe",
//! Metal programming guide, read). The values the GPU reached are read from their shared
//! events (`crate::event`).
//!
//! Under Metal 3, each native queue has one fence, owned with it by the device (§3.9, "Les
//! coupures sous Metal"): every pass of every batch of the queue updates it as it ends, and a cut
//! makes the pass after it wait for it, so that a cut orders everything encoded before it on the
//! queue, in its batch and in the batches before. `objc2-metal` marks the fence `Send` and `Sync`
//! (Apple declares it `Sendable`).

use core::sync::atomic::{AtomicBool, AtomicU32, AtomicU64, Ordering};
use std::sync::{Arc, OnceLock};

use crossbeam_queue::ArrayQueue;
use objc2::rc::Retained;
use objc2::runtime::ProtocolObject;
use objc2_metal::{MTL4CommandQueue, MTLCommandQueue, MTLDevice, MTLFence, MTLResidencySet};

use crate::commit_times::CommitLog;
use crate::{BridgeError, WatchBell, keep_forever};

/// The path of the API a device was opened on.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ApiPath {
    /// Metal 4: its command queues, allocators, command buffers; the family `Metal4`.
    Metal4,
    /// Metal 3: its command queues and command buffers.
    Metal3,
}

/// A native queue.
#[derive(Debug)]
pub(crate) enum QueueObject {
    /// A command queue of Metal 4.
    Metal4(Retained<ProtocolObject<dyn MTL4CommandQueue>>),
    /// A command queue of Metal 3, and the fence its passes update and its cuts wait for.
    Metal3 {
        /// The command queue.
        queue: Retained<ProtocolObject<dyn MTLCommandQueue>>,
        /// The fence of the queue (P139).
        fence: Retained<ProtocolObject<dyn MTLFence>>,
    },
}

impl QueueObject {
    /// A native queue of the path `api`, with the residency set of the device set on it once;
    /// under Metal 3, its fence. The path of Metal 4 reaches here only on an adapter that takes
    /// it, so on a system that has its messages (`objc2::available!`, read at the list of the
    /// adapters and at the opening).
    pub(crate) fn new(
        device: &ProtocolObject<dyn MTLDevice>,
        api: ApiPath,
        residency: &ProtocolObject<dyn MTLResidencySet>,
    ) -> Result<Self, BridgeError> {
        match api {
            ApiPath::Metal4 => {
                let queue = device
                    .newMTL4CommandQueue()
                    .ok_or(BridgeError::NativeRefused)?;
                queue.addResidencySet(residency);
                Ok(Self::Metal4(queue))
            }
            ApiPath::Metal3 => {
                let queue = device.newCommandQueue().ok_or(BridgeError::NativeRefused)?;
                queue.addResidencySet(residency);
                let fence = device.newFence().ok_or(BridgeError::NativeRefused)?;
                Ok(Self::Metal3 { queue, fence })
            }
        }
    }
}

/// Fixed (structure): the native objects of a queue of Metal 3: the queue and its fence.
const METAL3_QUEUE_OBJECTS: usize = 2;

impl QueueObject {
    /// Keeps the queue, and its fence under Metal 3, until the end of the process (P4): the
    /// objects kept.
    pub(crate) fn keep(&self) -> usize {
        match self {
            Self::Metal4(queue) => {
                keep_forever(queue);
                1
            }
            Self::Metal3 { queue, fence } => {
                keep_forever(queue);
                keep_forever(fence);
                METAL3_QUEUE_OBJECTS
            }
        }
    }
}

/// Fixed (format): the value of a queue on which nothing was ever submitted; the GPU has
/// reached it already, and the first submission signals the value after it.
pub(crate) const NOTHING_SUBMITTED: u64 = 0;

/// The values of the timelines the boundary reads: what was submitted, and what the GPU
/// reached.
///
/// The device implements it from its queues and their shared events; the epochs and the
/// readback slots read it at the service point and when a slot is taken.
pub(crate) trait TimelineValues {
    /// The value the last submission of `queue` signals once done.
    fn submitted(&self, queue: NativeQueue) -> u64;
    /// The value the GPU reached on `queue`.
    fn completed(&self, queue: NativeQueue) -> u64;
}

/// A native queue of a device, by its index; only the device makes one
/// ([`crate::BridgeDevice::queue`]), checked against the count of the device's queues.
///
/// It carries no device identity: an index of another device can only name one of this device's
/// own queues, which is a wrong wait, never an invalid call (`docs/specs/P2-fenetre-carte-graphique-et-affichage/010-carte-graphique/016-gpu-api-publique.md` §4).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct NativeQueue(usize);

impl NativeQueue {
    /// The queue of index `index`, for the boundary's own walks over the queues of a device
    /// (`0..count`); the caller's only way to make one is [`crate::BridgeDevice::queue`].
    #[inline]
    pub(crate) fn from_index(index: usize) -> Self {
        Self(index)
    }

    /// The index of the queue among the device's queues.
    #[inline]
    pub fn index(self) -> usize {
        self.0
    }
}

/// A point of a timeline: a queue and a value on it.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct NativeWait {
    /// The queue.
    pub queue: NativeQueue,
    /// The value awaited on it.
    pub value: u64,
}

/// Fixed (structure): the places of the box of a submission token: one, the token itself.
const TOKEN_PLACES: usize = 1;

/// The timeline and the token of one native queue.
#[derive(Debug)]
struct QueueTimeline {
    /// The value the last submission signals. Written by the token's holder alone, after the
    /// native call.
    submitted: AtomicU64,
    /// The box of the token: empty while a submitter holds it. What it holds is the array of the
    /// addresses of one commit of Metal 4, reserved at the opening at the bound of the pools of
    /// the queue, never grown.
    token: ArrayQueue<Vec<usize>>,
    /// The marks of the places of the command pools of the queue, one per place (Metal 4; none
    /// under Metal 3).
    marks: FeedbackMarks,
    /// The commits of Metal 4 made on the queue, for the tests.
    #[cfg(test)]
    commits: AtomicU64,
}

/// The timelines of the native queues of a device, reserved at the opening.
#[derive(Debug)]
pub(crate) struct QueueTimelines {
    queues: Box<[QueueTimeline]>,
}

/// Fixed (structure): the alignment of a mark of the commit feedback, in bytes: the largest cache
/// line known (128 on `aarch64`; two lines of 64 bytes on `x86_64`, loaded by pairs), so that the
/// writes of one place, by its submitter and by the thread Metal calls its block on, never evict
/// the line of another place. Too large costs room, never correctness.
const MARK_ALIGNMENT_BYTES: usize = 128;

/// The mark of the commit feedback of one place of a queue of Metal 4 (§3.10).
#[derive(Debug)]
#[repr(align(128))]
pub(crate) struct FeedbackMark {
    /// Whether a command pool holds the place.
    taken: AtomicBool,
    /// The value of the last commit made with the options of the place's parts, written by the
    /// holder of the queue's token just before that commit: armed again only by the parts of the
    /// place, which reopen only once it returned.
    armed: AtomicU64,
    /// The armed value, copied by the block of the commit feedback once Metal is done with the
    /// commit: it only grows.
    returned: AtomicU64,
    /// Whether the commit armed is the last of its submission, whose feedback raises the floor
    /// of the returns of the queue: written with the armed value, before it.
    raises: AtomicBool,
    /// How many commits its submission makes, when their times are asked, 0 otherwise: written as
    /// `raises`.
    timed: AtomicU32,
    /// What the tests hold the block with (`metal4_reopen_while_feedback_is_held`).
    #[cfg(test)]
    pub(crate) hold: FeedbackHold,
    /// What the tests delay the block with, before it writes the mark
    /// (`close_waits_for_the_commit_feedback`).
    #[cfg(test)]
    pub(crate) delay: FeedbackDelay,
    /// The settings of the block before a commit armed with this mark, for the tests.
    #[cfg(test)]
    sets: AtomicU64,
    /// The calls of the block of this mark, for the tests: equal to the settings once every
    /// feedback came.
    #[cfg(test)]
    calls: AtomicU64,
}

// The attribute above cannot name the constant: the two must agree.
const _: () = assert!(align_of::<FeedbackMark>() == MARK_ALIGNMENT_BYTES);

impl FeedbackMark {
    fn new() -> Self {
        Self {
            taken: AtomicBool::new(false),
            armed: AtomicU64::new(NOTHING_SUBMITTED),
            returned: AtomicU64::new(NOTHING_SUBMITTED),
            raises: AtomicBool::new(false),
            timed: AtomicU32::new(0),
            #[cfg(test)]
            hold: FeedbackHold::default(),
            #[cfg(test)]
            delay: FeedbackDelay::default(),
            #[cfg(test)]
            sets: AtomicU64::new(0),
            #[cfg(test)]
            calls: AtomicU64::new(0),
        }
    }

    /// Counts one setting of the block, for the tests.
    #[cfg(test)]
    pub(crate) fn count_set(&self) {
        self.sets.fetch_add(1, Ordering::SeqCst);
    }

    /// Says, before the mark is armed, how many commits the submission makes when their times are
    /// asked, 0 when they are not.
    #[inline]
    pub(crate) fn time(&self, commits: u32) {
        self.timed.store(commits, Ordering::Relaxed);
    }

    /// Arms the mark with the value of the commit about to be made with the options of its parts,
    /// `last` when it is the last commit of its submission, whose feedback raises the floor of the
    /// returns of its queue. `Release` on the value, after the flag: pairs with the `Acquire` of
    /// the block, which copies it, then reads the flag.
    #[inline]
    pub(crate) fn arm(&self, value: u64, last: bool) {
        self.raises.store(last, Ordering::Relaxed);
        self.armed.store(value, Ordering::Release);
    }

    /// The work of the block of the commit feedback: Metal is done with the commit, the armed value
    /// is returned. `Acquire` on the armed value, `Release` on the returned one: what Metal did
    /// before calling the block happens before the reopening that reads it with `Acquire`. The
    /// value returned, and whether its commit was the last of its submission.
    #[inline]
    pub(crate) fn feedback_came(&self) -> (u64, bool) {
        let value = self.armed.load(Ordering::Acquire);
        let raises = self.raises.load(Ordering::Relaxed);
        self.returned.store(value, Ordering::Release);
        (value, raises)
    }

    /// The value of the commit the mark is armed with and the commits of its submission, when their
    /// times are asked; read by the block of its feedback. Not asked, two atomic reads.
    #[inline]
    pub(crate) fn times_asked(&self) -> Option<(u64, u32)> {
        let value = self.armed.load(Ordering::Acquire);
        let commits = self.timed.load(Ordering::Relaxed);
        (commits > 0).then_some((value, commits))
    }

    /// Whether Metal is done with the commits of `value` and before made with this mark's options:
    /// one atomic read.
    #[inline]
    pub(crate) fn returned(&self, value: u64) -> bool {
        self.returned.load(Ordering::Acquire) >= value
    }

    /// Whether a feedback is awaited: a commit armed the mark, and its block has not come yet.
    #[inline]
    pub(crate) fn awaits_feedback(&self) -> bool {
        self.returned.load(Ordering::Acquire) < self.armed.load(Ordering::Acquire)
    }
}

/// What a test holds the block of the commit feedback with, in the tests alone: armed, the block,
/// once it wrote its mark, counts itself entered, then waits, yielding the core, until the test
/// counts the same round reopened; past the bound of a fault, it raises "let go" and gives the
/// thread back to Metal. The thread Metal calls the block on is so held at the very instant the
/// mark turns visible.
#[cfg(test)]
#[derive(Debug, Default)]
pub(crate) struct FeedbackHold {
    /// Whether the block holds the thread it is called on.
    pub(crate) armed: AtomicBool,
    /// The calls of the block held so far.
    pub(crate) entered: AtomicU64,
    /// The rounds the test reopened the parts in, while the block was held.
    pub(crate) reopened: AtomicU64,
    /// Raised by a block that waited past the bound of a fault.
    pub(crate) let_go: AtomicBool,
}

#[cfg(test)]
impl FeedbackHold {
    /// Holds the calling thread, if armed, until the test reopened the parts of this round.
    fn hold_here(&self) {
        if !self.armed.load(Ordering::Acquire) {
            return;
        }
        let round = self.entered.fetch_add(1, Ordering::AcqRel) + 1;
        let start = std::time::Instant::now();
        while self.reopened.load(Ordering::Acquire) < round {
            if start.elapsed() >= crate::common::FAULT_DELAY {
                self.let_go.store(true, Ordering::Release);
                return;
            }
            std::thread::yield_now();
        }
    }
}

/// What a test delays the block of the commit feedback with, in the tests alone: armed, the block,
/// before it writes its mark, waits, yielding the core, until the test lets it go, or past the
/// bound of a fault. The mark so stays awaited once the GPU is done.
#[cfg(test)]
#[derive(Debug, Default)]
pub(crate) struct FeedbackDelay {
    /// Whether the block waits before it writes its mark.
    pub(crate) armed: AtomicBool,
    /// Raised by the test: the block writes its mark.
    pub(crate) let_go: AtomicBool,
    /// Raised by the wait of the destruction of the device when it reads this mark awaited.
    pub(crate) seen_awaited: AtomicBool,
}

#[cfg(test)]
impl FeedbackDelay {
    /// Delays the calling thread, if armed, until the test lets it go.
    fn delay_here(&self) {
        let start = std::time::Instant::now();
        while self.armed.load(Ordering::Acquire)
            && !self.let_go.load(Ordering::Acquire)
            && start.elapsed() < crate::common::FAULT_DELAY
        {
            std::thread::yield_now();
        }
    }
}

/// The block of the commit feedback of the parts of place `index` of a queue: its mark returned,
/// nothing else (in the tests, delayed before, or held after, if its test asks). It reads its mark
/// by `get`: no panic on the thread of Metal.
pub(crate) fn feedback_block_work(marks: &FeedbackMarks, index: usize) {
    if let Some(mark) = marks.get(index) {
        #[cfg(test)]
        mark.delay.delay_here();
        // Counted before the mark is returned: a test that saw the mark returned sees the call.
        #[cfg(test)]
        mark.calls.fetch_add(1, Ordering::SeqCst);
        let (value, raises) = mark.feedback_came();
        if raises {
            marks.raise_floor(value);
        }
        #[cfg(test)]
        mark.hold.hold_here();
    }
}

/// Fixed (structure): no value awaited at the return of a commit.
const NOTHING_AWAITED: u64 = u64::MAX;

/// The table of the marks of one queue, its floor of the returns, and the value its watcher
/// awaits at a return: shared by the queue's timeline, the places of its pools and the blocks of
/// their parts.
#[derive(Debug)]
pub(crate) struct MarkTable {
    marks: Box<[FeedbackMark]>,
    /// The floor of the returns: the highest value whose submission Metal is done with, raised by
    /// the feedback of the last commit of each submission (`fetch_max`, `SeqCst`), and by it
    /// alone. Under Metal 4, the queue reaches a value for the layer only once this floor does.
    floor: AtomicU64,
    /// The value the watcher of the realization awaits at a return: the lowest its event reached
    /// and its floor not yet; `NOTHING_AWAITED` when nothing waits. Written by that watcher alone,
    /// read by the blocks, both `SeqCst`.
    awaited: AtomicU64,
    /// The bell of the watcher, which a return rings when it raises the floor to the value
    /// awaited: set once the watcher is made.
    bell: OnceLock<WatchBell>,
    /// The commits of the queue whose times are asked and not read yet, under both paths.
    pub(crate) commits: CommitLog,
}

impl core::ops::Deref for MarkTable {
    type Target = [FeedbackMark];

    fn deref(&self) -> &[FeedbackMark] {
        &self.marks
    }
}

impl MarkTable {
    /// A table of `places` marks, its floor at nothing submitted, nothing awaited.
    fn new(places: usize) -> Self {
        Self {
            marks: (0..places).map(|_| FeedbackMark::new()).collect(),
            floor: AtomicU64::new(NOTHING_SUBMITTED),
            awaited: AtomicU64::new(NOTHING_AWAITED),
            bell: OnceLock::new(),
            commits: CommitLog::default(),
        }
    }

    /// Raises the floor to `value`, then reads the value awaited: rings the bell of the watcher
    /// when it lies above the floor before and at most the floor now. The watcher writes the
    /// value, then reads the floor; this raises the floor, then reads the value; all `SeqCst`: one
    /// of the two sees the other, and no wake is lost. One `fetch_max` and one read.
    fn raise_floor(&self, value: u64) {
        let before = self.floor.fetch_max(value, Ordering::SeqCst);
        let awaited = self.awaited.load(Ordering::SeqCst);
        if before < awaited
            && awaited <= value.max(before)
            && let Some(bell) = self.bell.get()
        {
            bell.ring();
        }
    }

    /// The floor of the returns: `None` without marks (Metal 3, which has no feedback).
    #[inline]
    fn floor(&self) -> Option<u64> {
        (!self.marks.is_empty()).then(|| self.floor.load(Ordering::SeqCst))
    }
}

/// The table of the marks of one queue, shared by the queue's timeline, the places of its pools
/// and the blocks of their parts.
pub(crate) type FeedbackMarks = Arc<MarkTable>;

/// The place of a command pool among the places of its queue (Metal 4): an index in the table of
/// the queue's marks. The pool and each set of its parts hold it (an `Arc`, counted once per pool
/// and once per set of parts, off the image): it is given back once, when the last of them dies,
/// so that no other parts arm its mark while parts of this pool live, even past the pool. One
/// store.
#[derive(Debug)]
pub(crate) struct PoolPlace {
    marks: FeedbackMarks,
    index: usize,
}

impl PoolPlace {
    /// The index of the place in the table of its queue's marks.
    #[inline]
    pub(crate) fn index(&self) -> usize {
        self.index
    }

    /// The table of its queue's marks.
    #[inline]
    pub(crate) fn marks(&self) -> &FeedbackMarks {
        &self.marks
    }

    /// The mark of the place.
    #[inline]
    pub(crate) fn mark(&self) -> Option<&FeedbackMark> {
        self.marks.get(self.index)
    }
}

impl Drop for PoolPlace {
    /// `Release`: pairs with the `Acquire` of the next taking of the place, which then reads the
    /// mark as this pool's parts left it.
    fn drop(&mut self) {
        if let Some(mark) = self.mark() {
            mark.taken.store(false, Ordering::Release);
        }
    }
}

impl QueueTimelines {
    /// The timelines of `count` native queues, none submitted yet, the array of each token
    /// reserved at `max_pools` places, and as many marks of the commit feedback
    /// (`gpu.pools.max_per_queue`; zero under Metal 3, which has neither). Allocates once, at the
    /// opening of the device.
    pub(crate) fn new(count: usize, max_pools: usize) -> Self {
        let queues = (0..count)
            .map(|_| {
                let token = ArrayQueue::new(TOKEN_PLACES);
                // The box is empty and of one place: the push holds.
                let _ = token.push(Vec::with_capacity(max_pools));
                QueueTimeline {
                    submitted: AtomicU64::new(NOTHING_SUBMITTED),
                    token,
                    marks: Arc::new(MarkTable::new(max_pools)),
                    #[cfg(test)]
                    commits: AtomicU64::new(0),
                }
            })
            .collect();
        Self { queues }
    }

    /// Gives `bell` to the table of the marks of each queue of Metal 4: a return that raises the
    /// floor to the value the watcher awaits rings it. Metal 3 has no return: nothing is given.
    /// Once, at the opening.
    pub(crate) fn ring_with(&self, bell: &WatchBell) {
        for timeline in self
            .queues
            .iter()
            .filter(|timeline| !timeline.marks.is_empty())
        {
            let _ = timeline.marks.bell.set(bell.clone());
        }
    }

    /// The floor of the returns of `queue`: `None` under Metal 3, or past the device's queues.
    #[inline]
    pub(crate) fn floor(&self, queue: NativeQueue) -> Option<u64> {
        self.queues
            .get(queue.0)
            .and_then(|timeline| timeline.marks.floor())
    }

    /// The commits of `queue` whose times are asked; `None` past the device's queues.
    pub(crate) fn commit_log(&self, queue: NativeQueue) -> Option<&CommitLog> {
        self.queues
            .get(queue.0)
            .map(|timeline| &timeline.marks.commits)
    }

    /// Those of every queue.
    pub(crate) fn commit_logs(&self) -> impl Iterator<Item = &CommitLog> {
        self.queues.iter().map(|timeline| &timeline.marks.commits)
    }

    /// Notes `value` as the value the watcher awaits at a return on `queue`
    /// (`NOTHING_AWAITED`: none). `SeqCst`, then the watcher reads the floor again.
    #[inline]
    pub(crate) fn await_return(&self, queue: NativeQueue, value: u64) {
        if let Some(timeline) = self.queues.get(queue.0) {
            timeline.marks.awaited.store(value, Ordering::SeqCst);
        }
    }

    /// The number of native queues.
    #[inline]
    pub(crate) fn count(&self) -> usize {
        self.queues.len()
    }

    /// The queue of index `index`, refused past the device's queues (`gpu.unknown_queue`).
    #[inline]
    pub(crate) fn queue(&self, index: usize) -> Result<NativeQueue, BridgeError> {
        if index < self.queues.len() {
            Ok(NativeQueue(index))
        } else {
            Err(BridgeError::UnknownQueue)
        }
    }

    /// The value the last submission of `queue` signals.
    ///
    /// `Acquire`: it pairs with the `Release` of [`SubmitToken::record`], so that what the
    /// submitter did before recording (the native submission) happens before what the reader
    /// does after reading.
    ///
    /// A queue past this device's (an index of another device) has had nothing submitted.
    #[inline]
    pub(crate) fn submitted(&self, queue: NativeQueue) -> u64 {
        self.queues
            .get(queue.0)
            .map_or(NOTHING_SUBMITTED, |timeline| {
                timeline.submitted.load(Ordering::Acquire)
            })
    }

    /// Checks a wait before it is given to the native call (P74): its queue is one of this
    /// device's, and its value is already submitted on it (`gpu.wait_not_submitted`). Two
    /// comparisons. The limit of the distance between two values that Vulkan has (P74, V) has
    /// no counterpart found for the shared events of Metal: not verified (§13.3).
    #[inline]
    pub(crate) fn check_wait(&self, wait: NativeWait) -> Result<(), BridgeError> {
        self.queue(wait.queue.0)?;
        if wait.value > self.submitted(wait.queue) {
            return Err(BridgeError::WaitNotSubmitted);
        }
        Ok(())
    }

    /// Takes the submission token of `queue`, without waiting: refused while another holds it
    /// (`gpu.queue_busy`), or past this device's queues (`gpu.unknown_queue`). One comparison and
    /// one pop of the box.
    ///
    /// The pop pairs with the push of the previous holder giving the token back, so that its
    /// native submission and its recorded value happen before this holder's.
    #[inline]
    pub(crate) fn take_token(&self, queue: NativeQueue) -> Result<SubmitToken<'_>, BridgeError> {
        let timeline = self.queues.get(queue.0).ok_or(BridgeError::UnknownQueue)?;
        let array = timeline.token.pop().ok_or(BridgeError::QueueBusy)?;
        Ok(SubmitToken { timeline, array })
    }

    /// The place of one more command pool of `queue` (§3.10, §3.11): the first place free and with
    /// no feedback awaited; refused when every place is taken or awaits one (`gpu.table_full`), or
    /// past this device's queues (`gpu.unknown_queue`). One compare-and-swap per place tried,
    /// bounded by the places; a creation may be refused while a place frees itself during its
    /// walk (another creation held it a moment, or its feedback came just after it was read):
    /// the caller may try again (a reservoir grows again at a later service point, once a
    /// reservation is refused again). The token is never touched. Off the image.
    pub(crate) fn take_pool_place(&self, queue: NativeQueue) -> Result<PoolPlace, BridgeError> {
        let timeline = self.queues.get(queue.0).ok_or(BridgeError::UnknownQueue)?;
        for (index, mark) in timeline.marks.iter().enumerate() {
            // Taken first, then read: `Acquire` pairs with the `Release` of the place given back,
            // so the mark is read as the last holder's parts left it, and no one arms it now.
            if mark
                .taken
                .compare_exchange(false, true, Ordering::Acquire, Ordering::Relaxed)
                .is_err()
            {
                continue;
            }
            if mark.awaits_feedback() {
                // Parts of a dead pool still in flight: their block will write this mark.
                mark.taken.store(false, Ordering::Release);
                continue;
            }
            return Ok(PoolPlace {
                marks: Arc::clone(&timeline.marks),
                index,
            });
        }
        Err(BridgeError::TableFull)
    }

    /// A count of the table of the marks of `queue`, for the tests that read a mark past the
    /// device.
    #[cfg(test)]
    pub(crate) fn marks(&self, queue: NativeQueue) -> Option<FeedbackMarks> {
        self.queues
            .get(queue.0)
            .map(|timeline| Arc::clone(&timeline.marks))
    }

    /// Whether Metal gave the feedback of every commit of `queue` up to `value`: every mark is
    /// returned, or armed past `value` (a mark is armed again only once returned). Always under
    /// Metal 3, which has no marks. The value reached says it of the last commit of a submission
    /// alone. Off the image: two atomic reads per place.
    pub(crate) fn feedback_up_to(&self, queue: NativeQueue, value: u64) -> bool {
        self.queues.get(queue.0).is_none_or(|timeline| {
            timeline.marks.iter().all(|mark| {
                let armed = mark.armed.load(Ordering::Acquire);
                armed > value || mark.returned(armed)
            })
        })
    }

    /// Whether Metal gave the feedback of every commit of every queue: no mark awaits one (none
    /// under Metal 3, which has no marks), the commits armed passing no value submitted. For the
    /// one wait of the destruction, off the image: the two atomic reads of each place's mark,
    /// stopped at the first awaited.
    pub(crate) fn all_feedback_came(&self) -> bool {
        self.queues.iter().all(|timeline| {
            timeline.marks.iter().all(|mark| {
                let awaited = mark.awaits_feedback();
                #[cfg(test)]
                if awaited {
                    mark.delay.seen_awaited.store(true, Ordering::SeqCst);
                }
                !awaited
            })
        })
    }

    /// The settings of the blocks of the commit feedback on `queue`, and their calls, for the
    /// tests: equal once every feedback came.
    #[cfg(test)]
    pub(crate) fn feedback_counts(&self, queue: NativeQueue) -> (u64, u64) {
        self.queues.get(queue.0).map_or((0, 0), |timeline| {
            timeline.marks.iter().fold((0, 0), |(sets, calls), mark| {
                (
                    sets + mark.sets.load(Ordering::SeqCst),
                    calls + mark.calls.load(Ordering::SeqCst),
                )
            })
        })
    }

    /// The mark of the place `index` of `queue`, for the tests that hold its block.
    #[cfg(test)]
    pub(crate) fn mark(&self, queue: NativeQueue, index: usize) -> Option<&FeedbackMark> {
        self.queues
            .get(queue.0)
            .and_then(|timeline| timeline.marks.get(index))
    }

    /// The commits of Metal 4 made on `queue`, for the tests.
    #[cfg(test)]
    pub(crate) fn commits(&self, queue: NativeQueue) -> u64 {
        self.queues
            .get(queue.0)
            .map_or(0, |timeline| timeline.commits.load(Ordering::Relaxed))
    }

    /// The capacity of the array of the token of `queue`, for the tests.
    #[cfg(test)]
    pub(crate) fn array_capacity(&self, queue: NativeQueue) -> usize {
        self.queues.get(queue.0).map_or(0, |timeline| {
            timeline.token.pop().map_or(0, |array| {
                let capacity = array.capacity();
                let _ = timeline.token.push(array);
                capacity
            })
        })
    }
}

/// The submission token of one native queue, held: only its holder submits to the queue, and
/// only its holder gives the value the submission signals. Given back to its box when it dies,
/// with the array it holds.
#[derive(Debug)]
pub(crate) struct SubmitToken<'q> {
    timeline: &'q QueueTimeline,
    /// The array of the addresses of the command buffers of one commit of Metal 4, empty between
    /// two commits; its capacity reserved at the opening, at the bound of the pools of the queue.
    array: Vec<usize>,
}

/// The value the next submission of a queue signals, taken from its token: the only way to
/// record a submitted value is to give this back, once.
#[derive(Debug, PartialEq, Eq)]
#[must_use = "the value must be signaled by the submission, then recorded"]
pub(crate) struct SignalValue(u64);

impl SignalValue {
    /// The value, for the native call that signals it.
    #[inline]
    pub(crate) fn value(&self) -> u64 {
        self.0
    }
}

impl SubmitToken<'_> {
    /// The value the submission made under this token signals: the next of the queue (P73).
    /// The token's holder alone writes the counter: `Relaxed` reads its own last write.
    #[inline]
    pub(crate) fn next_value(&mut self) -> SignalValue {
        SignalValue(self.timeline.submitted.load(Ordering::Relaxed) + 1)
    }

    /// Records the value the native submission signals, after the native call.
    ///
    /// `Release`: it pairs with the `Acquire` of [`QueueTimelines::submitted`]; the closing of
    /// the epoch guards of the submitted batches follows it (`docs/specs/P2-fenetre-carte-graphique-et-affichage/010-carte-graphique/008-gpu-duree-de-vie-rendre-apres-le-co.md` §3.12 point 3).
    #[inline]
    pub(crate) fn record(&mut self, value: SignalValue) {
        self.timeline.submitted.store(value.0, Ordering::Release);
    }
}

impl SubmitToken<'_> {
    /// The array of the addresses of one commit, empty, of a place per command pool the queue may
    /// have alive.
    #[inline]
    pub(crate) fn array(&mut self) -> &mut Vec<usize> {
        &mut self.array
    }

    /// A commit of Metal 4 made under the token, counted for the tests.
    #[cfg(test)]
    pub(crate) fn count_commit(&mut self) {
        self.timeline.commits.fetch_add(1, Ordering::Relaxed);
    }

    /// A commit of Metal 4 made under the token: counted for the tests alone.
    #[cfg(not(test))]
    #[inline]
    pub(crate) fn count_commit(&mut self) {}
}

impl Drop for SubmitToken<'_> {
    /// Gives the token back to its box, with its array, emptied: the push pairs with the pop of
    /// the next holder, which sees this one's submission. The box was emptied by this token's pop
    /// and has one place: the push holds.
    fn drop(&mut self) {
        self.array.clear();
        let _ = self.timeline.token.push(core::mem::take(&mut self.array));
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::test_support::Must;
    use std::sync::Barrier;

    fn timelines() -> QueueTimelines {
        QueueTimelines::new(2, 0)
    }

    #[test]
    fn a_submission_signals_the_next_value_of_its_queue() {
        let timelines = timelines();
        let queue = timelines.queue(0).must();
        for expected in 1..=3 {
            let mut token = timelines.take_token(queue).must();
            let value = token.next_value();
            assert_eq!(value.value(), expected);
            token.record(value);
        }
        assert_eq!(timelines.submitted(queue), 3);
        let other = timelines.queue(1).must();
        assert_eq!(timelines.submitted(other), NOTHING_SUBMITTED);
    }

    #[test]
    fn a_held_token_refuses_a_second_submitter() {
        let timelines = timelines();
        let queue = timelines.queue(0).must();
        let held = timelines.take_token(queue).must();
        assert_eq!(
            timelines.take_token(queue).map(|_| ()),
            Err(BridgeError::QueueBusy)
        );
        // Another queue has its own token.
        assert!(timelines.take_token(timelines.queue(1).must()).is_ok());
        drop(held);
        assert!(timelines.take_token(queue).is_ok());
    }

    #[test]
    fn waits_are_taken_only_towards_submitted_values() {
        let timelines = timelines();
        let queue = timelines.queue(0).must();
        assert_eq!(
            timelines.check_wait(NativeWait { queue, value: 1 }),
            Err(BridgeError::WaitNotSubmitted)
        );
        let mut token = timelines.take_token(queue).must();
        let value = token.next_value();
        token.record(value);
        drop(token);
        assert_eq!(timelines.check_wait(NativeWait { queue, value: 1 }), Ok(()));
        assert_eq!(timelines.check_wait(NativeWait { queue, value: 0 }), Ok(()));
        assert_eq!(timelines.queue(2), Err(BridgeError::UnknownQueue));
        let foreign = QueueTimelines::new(4, 0).queue(3).must();
        assert_eq!(
            timelines.check_wait(NativeWait {
                queue: foreign,
                value: 0
            }),
            Err(BridgeError::UnknownQueue)
        );
    }

    /// `concurrent_submit_uses_token`: submitters on real threads, many rounds each; every value
    /// is signaled once, in order, and the count of values is the count of submissions.
    #[test]
    fn concurrent_submit_uses_token() {
        const THREADS: usize = 4;
        const ROUNDS: u64 = 2_000;
        let timelines = timelines();
        let queue = timelines.queue(0).must();
        let start = Barrier::new(THREADS);
        // Each submitter counts its own submissions, and checks under the token that the value
        // it signals is the one after the last recorded.
        let made: u64 = std::thread::scope(|scope| {
            let workers: Vec<_> = (0..THREADS)
                .map(|_| {
                    scope.spawn(|| {
                        start.wait();
                        let began = std::time::Instant::now();
                        let mut made = 0;
                        while made < ROUNDS {
                            assert!(
                                began.elapsed() < crate::common::FAULT_DELAY,
                                "the token never came"
                            );
                            let Ok(mut token) = timelines.take_token(queue) else {
                                std::hint::spin_loop();
                                continue;
                            };
                            let before = timelines.submitted(queue);
                            let value = token.next_value();
                            assert_eq!(value.value(), before + 1);
                            token.record(value);
                            made += 1;
                        }
                        made
                    })
                })
                .collect();
            workers.into_iter().map(|worker| worker.join().must()).sum()
        });
        assert_eq!(timelines.submitted(queue), made);
    }
}
