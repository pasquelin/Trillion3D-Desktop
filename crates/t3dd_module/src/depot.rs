//! The depots of loading (`docs/design/core.md` amendment 90 point 3): a bounded box, by name
//! declared, where a module posts values another takes at its service point, neither depending on
//! the other.
//!
//! A depot holds a lock-free bounded queue (`BoundedQueue`, several posters, one taker), made at
//! the start of its taker with `module.loading_depot_slots` places, and kept for its next starts
//! while that setting does not change; every value carries the life of the taker it was posted
//! for, and a taker drops a value of an earlier life. A post wakes the taker; a post that finds the
//! box full gives the value back, raises its flag, then tries once more: facing a take (a pop, then
//! a look at the flags), one of the two sees the other, so a poster that kept a value is always
//! woken once room comes back. Nothing allocates on the way of a value but its box, made by the
//! poster at its service point.

use core::any::Any;
use core::num::NonZeroUsize;
use core::sync::atomic::{AtomicBool, AtomicU32, AtomicU64, AtomicUsize, Ordering};
use std::sync::Arc;

use t3dd_base::{EngineError, ErrorCode, ModuleName};
use t3dd_collections::BoundedQueue;

use crate::codes;
use crate::host::{ModuleBoard, drop_caught};

/// Setting default (module.loading_depot_slots): one shape compiled per output and per variant
/// kept, a few tens per loading, with a margin of ten.
pub const DEFAULT_LOADING_DEPOT_SLOTS: u32 = 256;
/// The default of module.loading_depot_slots as a count of places, when the registry is not
/// lent or gives a value no place count holds.
pub(crate) const DEFAULT_LOADING_DEPOT_SLOTS_NZ: NonZeroUsize =
    match NonZeroUsize::new(DEFAULT_LOADING_DEPOT_SLOTS as usize) {
        Some(slots) => slots,
        None => NonZeroUsize::MIN,
    };
/// Setting bound (module.loading_depot_slots): the fewest places a depot holds.
pub const LOADING_DEPOT_SLOTS_LEAST: u32 = 16;
/// Setting bound (module.loading_depot_slots): the most places a depot holds.
pub const LOADING_DEPOT_SLOTS_MOST: u32 = 65_536;

/// A value posted, with the life of the taker it was posted for.
type Posted = (u32, Box<dyn Any + Send>);

/// One depot declared, on the board.
pub(crate) struct Depot {
    /// Its name.
    pub(crate) name: &'static str,
    /// The place of the module that takes from it, if one declared it.
    pub(crate) taker: Option<usize>,
    /// The places of the modules that post in it.
    pub(crate) posters: Box<[usize]>,
    /// The life of its taker that takes, 0 for none.
    taker_life: AtomicU32,
    /// Its queues, one per number of places a start of its taker asked: the last made is the one
    /// in use, `current`.
    queues: boxcar::Vec<BoundedQueue<Posted>>,
    /// The rank of the queue in use, plus one; 0 before the first start of its taker.
    current: AtomicUsize,
    /// For each poster, whether it found the box full since the last take that woke it.
    found_full: Box<[AtomicBool]>,
    /// Whether a poster found the box full: one load at each take.
    any_full: AtomicBool,
    /// The posts given back.
    full: AtomicU64,
    /// The values of a foreign type its taker refused.
    foreign: AtomicU64,
}

impl core::fmt::Debug for Depot {
    fn fmt(&self, f: &mut core::fmt::Formatter<'_>) -> core::fmt::Result {
        f.debug_struct("Depot")
            .field("name", &self.name)
            .field("taker", &self.taker)
            .field("posters", &self.posters)
            .finish_non_exhaustive()
    }
}

impl Depot {
    /// The depot `name`, taken by the module at `taker` and posted in by those at `posters`.
    pub(crate) fn new(name: &'static str, taker: Option<usize>, posters: Box<[usize]>) -> Self {
        let found_full = posters.iter().map(|_| AtomicBool::new(false)).collect();
        Self {
            name,
            taker,
            posters,
            taker_life: AtomicU32::new(0),
            queues: boxcar::Vec::new(),
            current: AtomicUsize::new(0),
            found_full,
            any_full: AtomicBool::new(false),
            full: AtomicU64::new(0),
            foreign: AtomicU64::new(0),
        }
    }

    /// The life of its taker that takes, 0 for none: one atomic load.
    pub(crate) fn taker_life(&self) -> u32 {
        self.taker_life.load(Ordering::SeqCst)
    }

    /// The queue in use.
    fn queue(&self) -> Option<&BoundedQueue<Posted>> {
        let current = self.current.load(Ordering::SeqCst);
        self.queues.get(current.checked_sub(1)?)
    }

    /// The life `instance` of its taker starts, with `slots` places: a queue made for as many
    /// places, at an earlier start, is taken again, another made otherwise; every value of an earlier life left is dropped
    /// through `drop_left`; then the life is published, from which the posters post for it. At the
    /// start of its taker, by the host: off every image.
    pub(crate) fn start_taker(
        &self,
        instance: u32,
        slots: NonZeroUsize,
        drop_left: &mut dyn FnMut(Box<dyn Any + Send>),
    ) {
        // A queue of as many places, made for an earlier start, is taken again: a size that comes
        // back never makes another.
        let rank = self
            .queues
            .iter()
            .find(|(_, queue)| queue.capacity() == slots.get())
            .map_or_else(
                || self.queues.push(BoundedQueue::new(slots)),
                |(rank, _)| rank,
            );
        self.current.store(rank.saturating_add(1), Ordering::SeqCst);
        self.drop_every_left(drop_left);
        self.taker_life.store(instance, Ordering::SeqCst);
    }

    /// The life `instance` of its taker ended: the posters see no taker any more, and the values
    /// left are dropped through `drop_left`.
    pub(crate) fn end_taker(&self, instance: u32, drop_left: &mut dyn FnMut(Box<dyn Any + Send>)) {
        if self
            .taker_life
            .compare_exchange(instance, 0, Ordering::SeqCst, Ordering::SeqCst)
            .is_ok()
        {
            self.drop_every_left(drop_left);
        }
    }

    /// Drops through `drop_left` every value of every queue, by the host, between two lives of the
    /// taker: no value of an earlier life stays held.
    pub(crate) fn drop_every_left(&self, drop_left: &mut dyn FnMut(Box<dyn Any + Send>)) {
        for (_, queue) in &self.queues {
            while let Some((_, value)) = queue.pop() {
                drop_left(value);
            }
        }
    }

    /// The oldest value posted for the life `instance` of its taker: a value of an earlier life
    /// is dropped through `drop_left`; a value of a later life — the taker started again while
    /// this life takes — is put back for it, and nothing is taken: never destroyed by a life it
    /// was not posted for (lives only grow). `None` when none waits.
    fn pop_for(
        &self,
        instance: u32,
        drop_left: &mut dyn FnMut(Box<dyn Any + Send>),
    ) -> Option<Box<dyn Any + Send>> {
        let queue = self.queue()?;
        loop {
            let (life, value) = queue.pop()?;
            if life == instance {
                return Some(value);
            }
            if life < instance {
                drop_left(value);
                continue;
            }
            // Put back for its life; a queue filled meanwhile drops it, its poster posting it
            // again at the change of life it reads.
            if let Err((_, value)) = queue.push((life, value)) {
                drop_left(value);
            }
            return None;
        }
    }

    /// The values waiting in the queue in use.
    pub(crate) fn waiting(&self) -> usize {
        self.queue().map_or(0, BoundedQueue::len)
    }

    /// The posts given back.
    pub(crate) fn full_count(&self) -> u64 {
        self.full.load(Ordering::Relaxed)
    }

    /// The values of a foreign type refused.
    pub(crate) fn foreign_count(&self) -> u64 {
        self.foreign.load(Ordering::Relaxed)
    }
}

/// A value a depot gave back, full or without a taker: the poster keeps it and posts it again at
/// its next service point, never lost (`module.loading_depot_full`).
pub struct DepotFull(pub Box<dyn Any + Send>);

impl DepotFull {
    /// Its code: `module.loading_depot_full`.
    pub const fn code(&self) -> ErrorCode {
        codes::LOADING_DEPOT_FULL
    }
}

impl core::fmt::Debug for DepotFull {
    fn fmt(&self, f: &mut core::fmt::Formatter<'_>) -> core::fmt::Result {
        f.debug_tuple("DepotFull").finish_non_exhaustive()
    }
}

/// The posting side of one depot declared, for one life of a module
/// (`ModuleOpener::loading_depot`). `Send` and `Sync`.
pub struct LoadingDepot {
    board: Arc<ModuleBoard>,
    depot: usize,
    /// Its rank among the posters of the depot.
    poster: usize,
}

impl LoadingDepot {
    /// The posting side of the depot at `depot` on `board`, for its poster of rank `poster`.
    pub(crate) fn new(board: Arc<ModuleBoard>, depot: usize, poster: usize) -> Self {
        Self {
            board,
            depot,
            poster,
        }
    }

    /// The depot.
    fn depot(&self) -> Option<&Depot> {
        self.board.depots.get(self.depot)
    }

    /// Posts `value` for the taker that runs, then asks its service: a few atomic operations,
    /// nothing allocated. Gives the value back (`module.loading_depot_full`) when the box is full
    /// or no taker runs; a poster that found the box full is woken when a take makes room.
    ///
    /// # Errors
    ///
    /// The value given back, which the poster keeps and posts again at its next service point.
    pub fn post(&self, value: Box<dyn Any + Send>) -> Result<(), DepotFull> {
        let Some(depot) = self.depot() else {
            return Err(DepotFull(value));
        };
        let life = depot.taker_life();
        let (Some(queue), Some(taker), true) = (depot.queue(), depot.taker, life != 0) else {
            depot.full.fetch_add(1, Ordering::Relaxed);
            return Err(DepotFull(value));
        };
        let posted = match queue.push((life, value)) {
            Ok(()) => Ok(()),
            Err((_, value)) => {
                // The flag before the second try: a take that pops after it sees the flag.
                if let Some(flag) = depot.found_full.get(self.poster) {
                    flag.store(true, Ordering::SeqCst);
                }
                depot.any_full.store(true, Ordering::SeqCst);
                queue.push((life, value)).map_err(|(_, value)| {
                    depot.full.fetch_add(1, Ordering::Relaxed);
                    DepotFull(value)
                })
            }
        };
        self.board.request_service(taker, life);
        posted
    }

    /// Whether a taker runs and takes: a poster posts nothing otherwise.
    pub fn taken(&self) -> bool {
        self.depot().is_some_and(|depot| depot.taker_life() != 0)
    }

    /// The number of the life of the taker, 0 without one: it changes when the taker starts, is
    /// switched on or started again; at each change, the poster posts again every value it keeps
    /// living. One atomic load.
    pub fn taker_life(&self) -> u64 {
        self.depot()
            .map_or(0, |depot| u64::from(depot.taker_life()))
    }
}

impl core::fmt::Debug for LoadingDepot {
    fn fmt(&self, f: &mut core::fmt::Formatter<'_>) -> core::fmt::Result {
        f.debug_struct("LoadingDepot")
            .field("depot", &self.depot)
            .finish_non_exhaustive()
    }
}

/// The taking side of one depot declared, for one life of its taker
/// (`ModuleOpener::loading_depot_intake`). `Send` and `Sync`.
pub struct LoadingDepotIntake {
    board: Arc<ModuleBoard>,
    depot: usize,
    module: ModuleName,
    instance: u32,
}

impl LoadingDepotIntake {
    /// The taking side of the depot at `depot` on `board`, for the life `instance` of `module`.
    pub(crate) fn new(
        board: Arc<ModuleBoard>,
        depot: usize,
        module: ModuleName,
        instance: u32,
    ) -> Self {
        Self {
            board,
            depot,
            module,
            instance,
        }
    }

    /// The depot.
    fn depot(&self) -> Option<&Depot> {
        self.board.depots.get(self.depot)
    }

    /// Takes the oldest value posted for this life; `None` when none waits, or before the start
    /// of the life, or once it ended. A value posted for an earlier life is dropped, caught. A
    /// take that makes room asks the service of every poster that found the box full. Never a
    /// wait, nothing allocated.
    pub fn take(&self) -> Option<Box<dyn Any + Send>> {
        let depot = self.depot()?;
        if depot.taker_life() != self.instance {
            return None;
        }
        let taken = depot.pop_for(self.instance, &mut |value| {
            drop_caught(&self.board.counts, self.module, value);
        });
        if depot.any_full.load(Ordering::SeqCst) {
            self.wake_full_posters(depot);
        }
        taken
    }

    /// Asks the service of each poster that found the box full.
    fn wake_full_posters(&self, depot: &Depot) {
        depot.any_full.store(false, Ordering::SeqCst);
        for (flag, &place) in depot.found_full.iter().zip(depot.posters.iter()) {
            if flag.swap(false, Ordering::SeqCst) {
                self.board.request_living_service(place);
            }
        }
    }

    /// Refuses `value`, of a type other than the one this taker waits for: counted, said in the
    /// journal with the name of the depot (`module.loading_payload_foreign`), and dropped, caught.
    pub fn refuse_foreign(&self, value: Box<dyn Any + Send>) {
        if let Some(depot) = self.depot() {
            depot.foreign.fetch_add(1, Ordering::Relaxed);
            t3dd_journal::journal!(
                warn,
                "module",
                "the module {} refused a value of a foreign type from the depot {} ({})",
                self.module.0,
                depot.name,
                codes::LOADING_PAYLOAD_FOREIGN.as_str()
            );
        }
        drop_caught(&self.board.counts, self.module, value);
    }
}

impl core::fmt::Debug for LoadingDepotIntake {
    fn fmt(&self, f: &mut core::fmt::Formatter<'_>) -> core::fmt::Result {
        f.debug_struct("LoadingDepotIntake")
            .field("depot", &self.depot)
            .field("instance", &self.instance)
            .finish_non_exhaustive()
    }
}

/// The refusal of a side of the depot `name` the module `module` did not declare:
/// `module.loading_depot_undeclared`.
pub(crate) fn undeclared(module: ModuleName, name: &str, side: &str) -> EngineError {
    EngineError::new(
        codes::LOADING_DEPOT_UNDECLARED,
        t3dd_base::message!(
            "the module {module} does not declare that it {side} the depot of loading {name}",
            module = module.0,
            side = side,
            name = name;
            hint = "declare it in the step declare of the module"
        ),
    )
}

#[cfg(test)]
mod tests {
    use core::any::Any;
    use core::num::NonZeroUsize;

    use super::Depot;

    /// A depot of the tests, taken by the place 0, posted in by the place 1.
    fn depot() -> Depot {
        Depot::new("test.depot", Some(0), Box::new([1]))
    }

    /// `n` places.
    fn places(n: usize) -> NonZeroUsize {
        NonZeroUsize::new(n).unwrap_or(NonZeroUsize::MIN)
    }

    /// A size that comes back takes again the queue made for it: three starts of sizes A, B, A
    /// make two queues (fault planted: a queue made at each change of size; three).
    #[test]
    fn a_size_that_comes_back_takes_its_queue_again() {
        let depot = depot();
        let mut dropped = |_: Box<dyn Any + Send>| {};
        depot.start_taker(1, places(16), &mut dropped);
        depot.start_taker(2, places(32), &mut dropped);
        depot.start_taker(3, places(16), &mut dropped);
        assert_eq!(depot.queues.count(), 2);
        assert_eq!(depot.queue().map(|queue| queue.capacity()), Some(16));
    }

    /// A value posted for a later life of the taker is never destroyed by an earlier life that
    /// takes: it is put back, and the later life takes it; a value of an earlier life is dropped
    /// (fault planted: every value of another life dropped).
    #[test]
    fn a_value_of_a_later_life_is_put_back() {
        let depot = depot();
        let mut dropped = 0;
        depot.start_taker(5, places(16), &mut |_| {});
        let queue = depot.queue();
        assert!(queue.is_some_and(|queue| queue.push((4, Box::new(1_u64))).is_ok()));
        assert!(queue.is_some_and(|queue| queue.push((6, Box::new(2_u64))).is_ok()));
        assert!(depot.pop_for(5, &mut |_| dropped += 1).is_none());
        assert_eq!(dropped, 1, "the value of the earlier life");
        let later = depot.pop_for(6, &mut |_| dropped += 1);
        assert_eq!(
            later
                .and_then(|value| value.downcast::<u64>().ok())
                .map(|value| *value),
            Some(2)
        );
        assert_eq!(dropped, 1);
    }
}
