//! The global queues (§3.6): what the threads that do not participate post, and what
//! overflows a local queue. A `BoundedQueue` of t3dd_collections each, of a capacity fixed
//! at start; full, a post is refused or run on the spot, by the rule of the poster and the
//! band, never lost and never waited for.
//!
//! One queue per band, and six more shelves that keep apart what only one family may take: the
//! background work that frame workers take between two runs (§3.13), the blocking tasks of the two
//! service bands, taken by the service family only and capped by `task.service.max_blocking`
//! (§3.10), the work a person waits for — the steps of the jobs of the commands declared
//! `interactive` and of the jobs of the engine of priority `Interactive`, the tasks posted
//! `TaskTraits::waited` —, taken first by the waited workers of the service family (amendment 42),
//! on two shelves (amendment 51): the blocking work, which holds a place of that cap, and the rest,
//! which holds none; and the indivisible steps (amendment 70, `001-socle-du-moteur-et-reglages/amendements/086-les-choix-du-lot-core-travail-de-fond-une-etagere-reservee.md`), taken by
//! the workers of service, or, without any, by an attached participant while no run is open. A
//! worker that may not take a task never pops it, so nothing is ever put back.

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
    /// Blocking work a person waits for (amendment 42 point 5): a step of a blocking job of a
    /// command declared `interactive` or of a blocking job of the engine of priority
    /// `Interactive`, a blocking task posted `TaskTraits::waited`. Taken by a waited worker while
    /// one is free, by the other workers of service otherwise; each holds a place of
    /// `task.service.max_blocking`.
    Waited,
    /// The same work when it does not block: taken the same way, in turn with the blocking one,
    /// and holding no place of `task.service.max_blocking` — a write to the disk that holds the cap
    /// never delays it.
    WaitedUncapped,
    /// The steps of the jobs in steps declared indivisible (`JobTraits::indivisible`): a step
    /// that does not give way. Taken by the workers of service at any time; without any, by an
    /// attached participant while no run of a frame band is open; never by a frame worker.
    Indivisible,
    /// The steps of the jobs declared « preparation » (`JobTraits::preparation`: indivisible, not
    /// blocking — a creation of a pipeline): taken as the indivisible steps are, and, while a
    /// window of preparation is open, by the helpers of preparation; every taker within the bound
    /// of memory (`005-ordonnanceur-de-taches/amendements/072-la-fenetre-de-preparation-et-les-fils-de-preparation.md`).
    Preparation,
    /// The steps of preparation a person waits for (`Interactive`) while helpers may take them:
    /// taken first by the waited workers, then as the shelf of preparation, every taker within
    /// the bound of memory (`005-ordonnanceur-de-taches/amendements/076-ce-que-le-code-de-taches-pret-de-preparation-precise-de-15.md` point 2) — the helpers add width, they
    /// take nothing from the waited workers.
    PreparationWaited,
}

/// The place of the shelf of steps, after those of the bands.
const STEPS_AT: usize = Band::COUNT;
/// The place of the shelf of the blocking tasks of service.
const BLOCKING_AT: usize = STEPS_AT + 1;
/// The place of the shelf of the deferred blocking tasks.
const DEFERRED_BLOCKING_AT: usize = BLOCKING_AT + 1;
/// The place of the shelf of the blocking waited steps.
const WAITED_AT: usize = DEFERRED_BLOCKING_AT + 1;
/// The place of the shelf of the waited steps that do not block.
const WAITED_UNCAPPED_AT: usize = WAITED_AT + 1;
/// The place of the shelf of the indivisible steps.
const INDIVISIBLE_AT: usize = WAITED_UNCAPPED_AT + 1;
/// The place of the shelf of the steps of preparation.
const PREPARATION_AT: usize = INDIVISIBLE_AT + 1;
/// The place of the shelf of the steps of preparation a person waits for.
const PREPARATION_WAITED_AT: usize = PREPARATION_AT + 1;

impl Shelf {
    /// The shelves.
    const COUNT: usize = PREPARATION_WAITED_AT + 1;

    /// The shelf of work a person waits for: the one under the cap of the blocking tasks when
    /// it blocks, the other otherwise.
    #[inline]
    pub(crate) fn waited(blocking: bool) -> Self {
        if blocking {
            Self::Waited
        } else {
            Self::WaitedUncapped
        }
    }

    /// Whether it is one of the two shelves of work a person waits for.
    #[inline]
    pub(crate) fn is_waited(self) -> bool {
        matches!(self, Self::Waited | Self::WaitedUncapped)
    }

    /// Its place.
    #[inline]
    fn index(self) -> usize {
        match self {
            Self::Band(band) => band.rank(),
            Self::DeferredForFrame => STEPS_AT,
            Self::Blocking(Band::Deferred) => DEFERRED_BLOCKING_AT,
            Self::Blocking(_) => BLOCKING_AT,
            Self::Waited => WAITED_AT,
            Self::WaitedUncapped => WAITED_UNCAPPED_AT,
            Self::Indivisible => INDIVISIBLE_AT,
            Self::Preparation => PREPARATION_AT,
            Self::PreparationWaited => PREPARATION_WAITED_AT,
        }
    }

    /// The band its tasks run in.
    #[inline]
    pub(crate) fn band(self) -> Band {
        match self {
            Self::Band(band) => band,
            Self::DeferredForFrame
            | Self::Blocking(Band::Deferred)
            | Self::Indivisible
            | Self::Preparation
            | Self::PreparationWaited => Band::Deferred,
            Self::Blocking(_) | Self::Waited | Self::WaitedUncapped => Band::Service,
        }
    }
}

/// The global shelves.
pub(crate) struct GlobalQueues {
    shelves: [BoundedQueue<u64>; Shelf::COUNT],
}

impl GlobalQueues {
    /// Shelves of `slots` slots each, but the two shelves of the waited steps, of `waited_slots`
    /// each, and the shelves of the indivisible steps and the two of the steps of preparation —
    /// of no person, and a person waits for —, of `indivisible_slots` each: the places of the
    /// table of the jobs, one token per place at a time; all reserved now.
    pub(crate) fn new(
        slots: NonZeroUsize,
        waited_slots: NonZeroUsize,
        indivisible_slots: NonZeroUsize,
    ) -> Self {
        Self {
            shelves: core::array::from_fn(|at| {
                BoundedQueue::new(
                    if at == INDIVISIBLE_AT || at == PREPARATION_AT || at == PREPARATION_WAITED_AT {
                        indivisible_slots
                    } else if at == WAITED_AT || at == WAITED_UNCAPPED_AT {
                        waited_slots
                    } else {
                        slots
                    },
                )
            }),
        }
    }

    /// Posts `task` on `shelf`; full, the task comes back.
    #[inline]
    pub(crate) fn push(&self, shelf: Shelf, task: TaskRef) -> Result<(), TaskRef> {
        self.shelves[shelf.index()]
            .push(task.to_bits())
            .map_err(TaskRef::from_bits)
    }

    /// Takes the oldest task of `shelf`.
    #[inline]
    pub(crate) fn pop(&self, shelf: Shelf) -> Option<TaskRef> {
        self.shelves[shelf.index()].pop().map(TaskRef::from_bits)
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

    /// The slots of each shelf but the two shelves of the waited steps.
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
        let queues = GlobalQueues::new(NonZeroUsize::MIN, NonZeroUsize::MIN, NonZeroUsize::MIN);
        assert_eq!(queues.capacity(), 1);
        let shelves = [
            Shelf::Band(Band::Urgent),
            Shelf::Band(Band::Frame),
            Shelf::Band(Band::Service),
            Shelf::Band(Band::Deferred),
            Shelf::DeferredForFrame,
            Shelf::Blocking(Band::Service),
            Shelf::Blocking(Band::Deferred),
            Shelf::Waited,
            Shelf::WaitedUncapped,
            Shelf::Indivisible,
            Shelf::Preparation,
            Shelf::PreparationWaited,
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
        assert_eq!(Shelf::Waited.band(), Band::Service);
        assert_eq!(Shelf::WaitedUncapped.band(), Band::Service);
        assert_eq!(Shelf::Indivisible.band(), Band::Deferred);
        assert_eq!(Shelf::waited(true), Shelf::Waited);
        assert_eq!(Shelf::waited(false), Shelf::WaitedUncapped);
    }

    /// The two shelves of the waited steps and the shelf of the indivisible steps have their own
    /// capacity.
    #[test]
    fn the_waited_shelves_have_their_own_capacity() {
        let two = NonZeroUsize::new(2).unwrap_or(NonZeroUsize::MIN);
        let queues = GlobalQueues::new(NonZeroUsize::MIN, two, two);
        for shelf in [
            Shelf::Waited,
            Shelf::WaitedUncapped,
            Shelf::Indivisible,
            Shelf::Preparation,
            Shelf::PreparationWaited,
        ] {
            assert_eq!(queues.push(shelf, TaskRef::pooled(1)), Ok(()));
            assert_eq!(queues.push(shelf, TaskRef::pooled(2)), Ok(()));
            assert!(queues.push(shelf, TaskRef::pooled(3)).is_err());
            assert_eq!(queues.len(shelf), 2);
        }
    }

    /// The shelf of the steps of preparation a person waits for holds a token per place of the
    /// table of the jobs, as the other shelves of preparation, never the room of the waited
    /// shelves (amendment 76, round 5 point 10). Fault planted: its size taken from its rank,
    /// after the waited shelves, two slots where four places post.
    #[test]
    fn the_waited_preparation_shelf_holds_a_token_per_place() {
        let two = NonZeroUsize::new(2).unwrap_or(NonZeroUsize::MIN);
        let four = NonZeroUsize::new(4).unwrap_or(NonZeroUsize::MIN);
        let queues = GlobalQueues::new(NonZeroUsize::MIN, two, four);
        for slot in 0..4 {
            assert_eq!(
                queues.push(Shelf::PreparationWaited, TaskRef::pooled(slot)),
                Ok(()),
                "token {slot}"
            );
        }
    }
}
