//! The global queues (§3.6): what the threads that do not participate post, and what
//! overflows a local queue. A `BoundedQueue` of t3dd_collections each, of a capacity fixed
//! at start; full, a post is refused or run on the spot, by the rule of the poster and the
//! band, never lost and never waited for.
//!
//! One queue per band, and three more shelves that keep apart what only one family may
//! take: the background work that frame workers take between two runs (§3.13), and the
//! blocking tasks of the two service bands, taken by the service family only and capped by
//! `task.service.max_blocking` (§3.10): a worker that may not take a task never pops it,
//! so nothing is ever put back.

use core::num::NonZeroUsize;

use t3dd_collections::BoundedQueue;

use super::band::Band;
use super::task_ref::TaskRef;

/// A global shelf.
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
pub(crate) enum Shelf {
    /// The queue of a band.
    Band(Band),
    /// Background work for the frame workers, between two runs (`TaskTraits::family` =
    /// `Some(Family::Frame)`).
    DeferredForFrame,
    /// A blocking task of the band `Service` or `Deferred`.
    Blocking(Band),
}

/// The place of the shelf of steps, after those of the bands.
const STEPS_AT: usize = Band::COUNT;
/// The place of the shelf of the blocking tasks of service.
const BLOCKING_AT: usize = STEPS_AT + 1;
/// The place of the shelf of the deferred blocking tasks.
const DEFERRED_BLOCKING_AT: usize = BLOCKING_AT + 1;

impl Shelf {
    /// The shelves.
    const COUNT: usize = DEFERRED_BLOCKING_AT + 1;

    /// Its place.
    #[inline]
    fn index(self) -> usize {
        match self {
            Self::Band(band) => band.index(),
            Self::DeferredForFrame => STEPS_AT,
            Self::Blocking(Band::Deferred) => DEFERRED_BLOCKING_AT,
            Self::Blocking(_) => BLOCKING_AT,
        }
    }

    /// The band its tasks run in.
    #[inline]
    pub(crate) fn band(self) -> Band {
        match self {
            Self::Band(band) => band,
            Self::DeferredForFrame | Self::Blocking(Band::Deferred) => Band::Deferred,
            Self::Blocking(_) => Band::Service,
        }
    }
}

/// The global shelves.
pub(crate) struct GlobalQueues {
    shelves: [BoundedQueue<u64>; Shelf::COUNT],
}

impl GlobalQueues {
    /// Shelves of `slots` slots each, all reserved now.
    pub(crate) fn new(slots: NonZeroUsize) -> Self {
        Self {
            shelves: core::array::from_fn(|_| BoundedQueue::new(slots)),
        }
    }

    /// Posts `task` on `shelf`; full, the task comes back.
    #[inline]
    pub(crate) fn push(&self, shelf: Shelf, task: TaskRef) -> Result<(), TaskRef> {
        self.shelves[shelf.index()]
            .push(task.to_bits())
            .map_err(TaskRef::from_bits)
    }

    /// Takes the oldest task of `shelf`. An empty shelf is seen by a look first, two reads in
    /// the total order of the queue, where a take from an empty queue pays a full barrier: a
    /// worker that steals looks at shelves most often empty.
    #[inline]
    pub(crate) fn pop(&self, shelf: Shelf) -> Option<TaskRef> {
        let queue = &self.shelves[shelf.index()];
        if queue.is_empty() {
            return None;
        }
        queue.pop().map(TaskRef::from_bits)
    }

    /// The tasks `shelf` holds now.
    #[inline]
    pub(crate) fn len(&self, shelf: Shelf) -> usize {
        self.shelves[shelf.index()].len()
    }

    /// Whether `shelf` holds no task now: fewer reads than its length (lot L5, amendment 25
    /// point 18).
    #[inline]
    pub(crate) fn is_empty(&self, shelf: Shelf) -> bool {
        self.shelves[shelf.index()].is_empty()
    }

    /// The slots of each shelf.
    pub(crate) fn capacity(&self) -> usize {
        self.shelves[0].capacity()
    }
}

#[cfg(test)]
mod tests {
    use core::num::NonZeroUsize;

    use super::{Band, GlobalQueues, Shelf, TaskRef};

    #[test]
    fn shelves_are_apart_and_bounded() {
        let queues = GlobalQueues::new(NonZeroUsize::MIN);
        assert_eq!(queues.capacity(), 1);
        let shelves = [
            Shelf::Band(Band::Urgent),
            Shelf::Band(Band::Frame),
            Shelf::Band(Band::Service),
            Shelf::Band(Band::Deferred),
            Shelf::DeferredForFrame,
            Shelf::Blocking(Band::Service),
            Shelf::Blocking(Band::Deferred),
        ];
        for (at, shelf) in shelves.iter().enumerate() {
            let slot = u32::try_from(at).unwrap_or(0);
            assert_eq!(queues.push(*shelf, TaskRef::pooled(slot)), Ok(()));
            assert!(queues.push(*shelf, TaskRef::pooled(99)).is_err());
            assert_eq!(queues.len(*shelf), 1);
        }
        for (at, shelf) in shelves.iter().enumerate() {
            let slot = u32::try_from(at).unwrap_or(0);
            assert_eq!(queues.pop(*shelf), Some(TaskRef::pooled(slot)));
        }
        assert_eq!(Shelf::Blocking(Band::Service).band(), Band::Service);
        assert_eq!(Shelf::DeferredForFrame.band(), Band::Deferred);
    }
}
