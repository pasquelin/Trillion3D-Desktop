//! The timelines of the native queues and their submission tokens (`docs/design/gpu.md` §3.9,
//! §3.11; invariant 6 of §10; P73, P74 and P75 of the audit).
//!
//! Each native queue has a counter of 64 bits that only grows: the value its last submission
//! signals. The boundary holds it and gives the next value to the submission itself, never the
//! caller (P73). A wait is taken only towards a value already submitted on its queue (P74). A
//! native queue is submitted to only by the holder of its token (P75, invariant 6): a box of one
//! place, taken by a pop and given back by a push, which holds the array of the addresses of the
//! command buffers one call of Metal 4 commits (P72). A submission that finds the box empty is
//! refused, never made. The array has a place per command pool of the queue: it grows at each
//! creation of a pool, off the image; a creation that finds the box held by a submission owes its
//! place, taken back at the next service point, and never waits.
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

use core::sync::atomic::{AtomicU64, AtomicUsize, Ordering};

use crossbeam_queue::ArrayQueue;
use objc2::rc::Retained;
use objc2::runtime::ProtocolObject;
use objc2_metal::{MTL4CommandQueue, MTLCommandQueue, MTLDevice, MTLFence, MTLResidencySet};

use crate::{BridgeError, keep_forever};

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
    /// under Metal 3, its fence.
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
/// own queues, which is a wrong wait, never an invalid call (`docs/design/gpu.md` §4).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct NativeQueue(usize);

impl NativeQueue {
    /// The queue of index `index`, for the boundary's own walks over the queues of a device
    /// (`0..count`); the caller's only way to make one is [`QueueTimelines::queue`].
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
    /// addresses of one commit of Metal 4, its capacity a place per command pool of the queue.
    token: ArrayQueue<Vec<usize>>,
    /// The places the array owes: pools made while the box was held, taken back at the next
    /// service point.
    owed: AtomicUsize,
    /// The commits of Metal 4 made on the queue, for the tests.
    #[cfg(test)]
    commits: AtomicU64,
}

/// The timelines of the native queues of a device, reserved at the opening.
#[derive(Debug)]
pub(crate) struct QueueTimelines {
    queues: Box<[QueueTimeline]>,
}

impl QueueTimelines {
    /// The timelines of `count` native queues, none submitted yet. Allocates once, at the
    /// opening of the device.
    pub(crate) fn new(count: usize) -> Self {
        let queues = (0..count)
            .map(|_| {
                let token = ArrayQueue::new(TOKEN_PLACES);
                // The box is empty and of one place: the push holds.
                let _ = token.push(Vec::new());
                QueueTimeline {
                    submitted: AtomicU64::new(NOTHING_SUBMITTED),
                    token,
                    owed: AtomicUsize::new(0),
                    #[cfg(test)]
                    commits: AtomicU64::new(0),
                }
            })
            .collect();
        Self { queues }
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

    /// One more place in the array of the token of `queue`, for a command pool made (§3.11): taken
    /// now, with the places owed, when the box is home; owed otherwise, never waiting. Off the
    /// image: it may allocate.
    pub(crate) fn grow_array(&self, queue: NativeQueue) {
        if let Some(timeline) = self.queues.get(queue.0) {
            timeline.owed.fetch_add(1, Ordering::Relaxed);
            Self::take_owed(timeline);
        }
    }

    /// At a service point: the places each array owes, taken where its box is home; one atomic
    /// read per queue when none is owed. Off the image: it may allocate.
    pub(crate) fn take_owed_places(&self) {
        for timeline in &self.queues {
            Self::take_owed(timeline);
        }
    }

    /// Whether `queue` owes no place of its array: one atomic read.
    pub(crate) fn owes_nothing(&self, queue: NativeQueue) -> bool {
        self.queues
            .get(queue.0)
            .is_none_or(|timeline| timeline.owed.load(Ordering::Relaxed) == 0)
    }

    /// The places `timeline` owes, taken if its box is home: one pop, one growth, one push.
    fn take_owed(timeline: &QueueTimeline) {
        if timeline.owed.load(Ordering::Relaxed) == 0 {
            return;
        }
        let Some(mut array) = timeline.token.pop() else {
            return;
        };
        let owed = timeline.owed.swap(0, Ordering::Relaxed);
        // The array in its box is empty: its capacity grows by what is owed.
        array.reserve_exact(array.capacity() + owed);
        // The box was emptied by this pop, and has one place: the push holds.
        let _ = timeline.token.push(array);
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
            timeline
                .token
                .pop()
                .map_or(0, |array| {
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
    /// two commits; its capacity a place per command pool of the queue.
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
    /// the epoch guards of the submitted batches follows it (`docs/design/gpu.md` §3.12 point 3).
    #[inline]
    pub(crate) fn record(&mut self, value: SignalValue) {
        self.timeline.submitted.store(value.0, Ordering::Release);
    }
}

impl SubmitToken<'_> {
    /// The array of the addresses of one commit, empty, of a place per command pool of the queue.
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
        let _ = self
            .timeline
            .token
            .push(core::mem::take(&mut self.array));
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::test_support::Must;
    use std::sync::Barrier;

    fn timelines() -> QueueTimelines {
        QueueTimelines::new(2)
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
        let foreign = QueueTimelines::new(4).queue(3).must();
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
