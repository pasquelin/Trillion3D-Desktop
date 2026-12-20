//! The depots of loading (`007-commandes-et-pilotage/005-commandes-la-porte-unique-et-l-enveloppe.md` point 3): a bounded box, by name
//! declared, where a module posts values another takes at its service point, neither depending on
//! the other.
//!
//! A depot holds lock-free bounded queues (`BoundedQueue`, several posters, one taker), one per
//! number of places a start of its taker asked (`module.loading_depot_slots`), each made once and
//! taken again by a later start of the same size: the one in use is the one the last start chose,
//! which may be an older queue than the last made. Every value carries the life of the taker it
//! was posted for, and a taker drops a value of an earlier life. A new life of the taker is
//! published only once no take of an earlier life is under way — a grace period, as a reader of a
//! shared value is waited for before what it reads changes, here deferred to a later service point
//! rather than waited for —, so a take never sees a value of a later life, and never destroys one.
//! A post wakes the taker; a post that finds the box full gives the value back, raises its flag,
//! then tries once more: facing a take (a pop, then a look at the flags), one of the two sees the
//! other, so a poster that kept a value is always woken once room comes back. Nothing allocates
//! on the way of a value but its box, made by the poster at its service point.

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
    /// Its queues, one per number of places a start of its taker asked, each made once: the one
    /// in use is the one the last start chose (`current`), an older one when its size came back.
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
    /// The takes under way (`LoadingDepotIntake::take`): a new life of the taker waits for none.
    takes_in: AtomicU32,
    /// The life of a start of the taker that waits for the takes under way, 0 for none; its
    /// places in `owed_slots`, written before it. Written by the host alone.
    owed_life: AtomicU32,
    /// The places of the start owed.
    owed_slots: AtomicUsize,
    /// Whether a post whose life of the taker ended under it left its value in a queue: the host
    /// drops it at its next service point (`drop_late`).
    left_late: AtomicBool,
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
            takes_in: AtomicU32::new(0),
            owed_life: AtomicU32::new(0),
            owed_slots: AtomicUsize::new(0),
            left_late: AtomicBool::new(false),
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

    /// The life `instance` of its taker starts, with `slots` places, at its installation, by the
    /// host, off every image: whether it started. While a take of an earlier life is under way,
    /// the start is owed — noted, then the takes read: facing a take that ends (its count lowered,
    /// then the start owed read), one of the two sees the other — and `finish_owed` makes it at a
    /// later service point, which the last take asks. Started, a queue made for as many places at
    /// an earlier start is taken again, another made otherwise; every value of an earlier life left
    /// is dropped through `drop_left`; then the life is published, from which the posters post for
    /// it.
    pub(crate) fn start_taker(
        &self,
        instance: u32,
        slots: NonZeroUsize,
        drop_left: &mut dyn FnMut(Box<dyn Any + Send>),
    ) -> bool {
        self.owed_slots.store(slots.get(), Ordering::SeqCst);
        self.owed_life.store(instance, Ordering::SeqCst);
        if self.takes_in.load(Ordering::SeqCst) != 0 {
            return false;
        }
        self.owed_life.store(0, Ordering::SeqCst);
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
        true
    }

    /// Makes the start owed, when one is and no take is under way any more: whether it started.
    pub(crate) fn finish_owed(&self, drop_left: &mut dyn FnMut(Box<dyn Any + Send>)) -> bool {
        let instance = self.owed_life.load(Ordering::SeqCst);
        let slots = NonZeroUsize::new(self.owed_slots.load(Ordering::SeqCst));
        match slots {
            Some(slots) if instance != 0 => self.start_taker(instance, slots, drop_left),
            _ => false,
        }
    }

    /// Whether a start of the taker is owed.
    pub(crate) fn start_is_owed(&self) -> bool {
        self.owed_life.load(Ordering::SeqCst) != 0
    }

    /// The life `instance` of its taker ended: the posters see no taker any more, and the values
    /// left are dropped through `drop_left`; a start of that life still owed is forgotten.
    pub(crate) fn end_taker(&self, instance: u32, drop_left: &mut dyn FnMut(Box<dyn Any + Send>)) {
        let _forgotten =
            self.owed_life
                .compare_exchange(instance, 0, Ordering::SeqCst, Ordering::SeqCst);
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

    /// Posts `value` for the life `life` of its taker, read before, in `queue`, for its poster of
    /// rank `poster`: the value given back when the queue is full, else whether the host must drop
    /// what the post left (`drop_late`). The value pushed, then the life read again — sequentially
    /// consistent, facing the host that ends the life, then empties the queues (`end_taker`) —:
    /// either the host pops the value, or this post sees the life ended and says it.
    fn post_for(
        &self,
        poster: usize,
        life: u32,
        queue: &BoundedQueue<Posted>,
        value: Box<dyn Any + Send>,
    ) -> Result<bool, Box<dyn Any + Send>> {
        if let Err((_, value)) = queue.push((life, value)) {
            // The flag before the second try: a take that pops after it sees the flag.
            if let Some(flag) = self.found_full.get(poster) {
                flag.store(true, Ordering::SeqCst);
            }
            self.any_full.store(true, Ordering::SeqCst);
            if let Err((_, value)) = queue.push((life, value)) {
                self.full.fetch_add(1, Ordering::Relaxed);
                return Err(value);
            }
        }
        let late = self.taker_life() != life;
        if late {
            self.left_late.store(true, Ordering::SeqCst);
        }
        Ok(late)
    }

    /// Drops through `drop_left` what the posts whose life ended under them left, when some did:
    /// by the host, which alone starts and ends the lives, at a service point. Without a taker,
    /// every queue; under a later life, the queues not in use, and `true`: a value left in the
    /// queue in use is dropped by the next take of that life, whose service the caller asks.
    pub(crate) fn drop_late(&self, drop_left: &mut dyn FnMut(Box<dyn Any + Send>)) -> bool {
        if !self.left_late.swap(false, Ordering::SeqCst) {
            return false;
        }
        let taken = self.taker_life() != 0;
        let in_use = self.queue().filter(|_| taken);
        for (_, queue) in &self.queues {
            if in_use.is_some_and(|in_use| core::ptr::eq(in_use, queue)) {
                continue;
            }
            while let Some((_, value)) = queue.pop() {
                drop_left(value);
            }
        }
        taken
    }

    /// Takes for the life `instance` of its taker: the oldest value posted for it, and whether
    /// anything left the queue — a value of an earlier life dropped included —, so that the
    /// posters that found it full are woken.
    ///
    /// One value at a time, each in a take under way: the life read first, and nothing done when
    /// it is not this one (one load: a take of a life that ended costs no more); then the count of
    /// the takes raised and the life read again — the pair the grace period of a new life rests
    /// on (`start_taker`): raised, then read, sequentially consistent, facing the host that writes
    /// the start owed, then reads the count, then publishes the life: either the host sees this
    /// take and owes the start, or this take reads a life that is not its own and takes nothing —
    /// so no value of a later life is ever in the queue it pops. One value popped, the count is
    /// lowered, and the last take of a start owed asks the service point (`on_owed`); only then is
    /// a value of an earlier life dropped (`drop_left`), so that a slow drop never holds a new
    /// life back.
    pub(crate) fn take_for(
        &self,
        instance: u32,
        drop_left: &mut dyn FnMut(Box<dyn Any + Send>),
        on_owed: &mut dyn FnMut(),
    ) -> (Option<Box<dyn Any + Send>>, bool) {
        let mut popped_any = false;
        loop {
            if self.taker_life() != instance {
                return (None, popped_any);
            }
            self.takes_in.fetch_add(1, Ordering::SeqCst);
            let popped = if self.taker_life() == instance {
                self.queue().and_then(BoundedQueue::pop)
            } else {
                None
            };
            if self.takes_in.fetch_sub(1, Ordering::SeqCst) == 1 && self.start_is_owed() {
                on_owed();
            }
            let Some((life, value)) = popped else {
                return (None, popped_any);
            };
            popped_any = true;
            if life == instance {
                return (Some(value), true);
            }
            drop_left(value);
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
    /// or no taker runs; a poster that found the box full is woken when a take makes room. A life
    /// of the taker that ends during the post drops the value, as it drops those posted before.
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
        let posted = depot.post_for(self.poster, life, queue, value);
        self.board.request_service(taker, life);
        match posted {
            Ok(late) => {
                if late {
                    self.board.loading_moved();
                }
                Ok(())
            }
            Err(value) => Err(DepotFull(value)),
        }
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
        let (taken, popped) = depot.take_for(
            self.instance,
            &mut |value| drop_caught(&self.board.counts, self.module, value),
            // The last take of a start owed asks the service point that makes it.
            &mut || self.board.loading_moved(),
        );
        // Room came back, whatever left the queue: the posters that found it full are woken.
        if popped && depot.any_full.load(Ordering::SeqCst) {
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
                crate::CHANNEL,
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
    use core::sync::atomic::Ordering;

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
        assert!(depot.start_taker(1, places(16), &mut dropped));
        assert!(depot.start_taker(2, places(32), &mut dropped));
        assert!(depot.start_taker(3, places(16), &mut dropped));
        assert_eq!(depot.queues.count(), 2);
        assert_eq!(depot.queue().map(|queue| queue.capacity()), Some(16));
    }

    /// A new life of the taker waits for a take of an earlier life under way — a thread of the
    /// earlier life kept from its core across the whole restart —: owed until that take ends,
    /// then made, so that the take never meets a value of the new life (fault planted: the new
    /// life published at once).
    #[test]
    fn a_new_life_waits_for_the_takes_under_way() {
        let depot = depot();
        let mut dropped = 0;
        assert!(depot.start_taker(1, places(16), &mut |_| dropped += 1));
        depot.takes_in.fetch_add(1, Ordering::SeqCst);
        depot.end_taker(1, &mut |_| dropped += 1);
        assert!(!depot.start_taker(2, places(16), &mut |_| dropped += 1));
        assert_eq!(
            depot.taker_life(),
            0,
            "not published while a take is under way"
        );
        assert!(depot.start_is_owed());
        assert!(!depot.finish_owed(&mut |_| dropped += 1));
        depot.takes_in.fetch_sub(1, Ordering::SeqCst);
        assert!(depot.finish_owed(&mut |_| dropped += 1));
        assert_eq!(depot.taker_life(), 2);
        assert!(!depot.start_is_owed());
        assert_eq!(dropped, 0);
    }

    /// A take that pops only a value of an earlier life says it popped, so that the posters that
    /// found the box full are woken; the value is dropped once the count of the takes is lowered,
    /// a slow drop never holding a new life back (faults planted: the room said only for a value
    /// given; the value dropped inside the take under way).
    #[test]
    fn a_take_of_a_stale_value_says_it_and_drops_it_out_of_the_count() {
        let depot = depot();
        assert!(depot.start_taker(5, places(16), &mut |_| {}));
        let pushed = depot
            .queue()
            .is_some_and(|queue| queue.push((4, Box::new(1_u64))).is_ok());
        assert!(pushed);
        let mut drops_under_way = None;
        let mut owed = 0;
        let (taken, popped) = depot.take_for(
            5,
            &mut |_| drops_under_way = Some(depot.takes_in.load(Ordering::SeqCst)),
            &mut || owed += 1,
        );
        assert!(taken.is_none());
        assert!(popped, "a value left the queue");
        assert_eq!(
            drops_under_way,
            Some(0),
            "dropped once the count was lowered"
        );
        assert_eq!(owed, 0);
    }

    /// A take of a life that is not the taker's touches nothing: neither the count nor the
    /// queue.
    #[test]
    fn a_take_of_another_life_touches_nothing() {
        let depot = depot();
        assert!(depot.start_taker(5, places(16), &mut |_| {}));
        let pushed = depot
            .queue()
            .is_some_and(|queue| queue.push((5, Box::new(1_u64))).is_ok());
        assert!(pushed);
        let (taken, popped) = depot.take_for(4, &mut |_| {}, &mut || {});
        assert!(taken.is_none() && !popped);
        assert_eq!(depot.waiting(), 1);
    }

    /// A life of the taker that ends between its reading by a post and the push leaves no value
    /// held: the post says it, and the host drops the value at its next service point (fault
    /// planted: the life not read again after the push; the value stays until the next life). Under
    /// a later life of another size, the queue not in use is emptied all the same, and the queue in
    /// use is left to its taker.
    #[test]
    fn a_value_posted_as_its_life_ends_is_dropped() {
        let depot = depot();
        let mut dropped = 0;
        assert!(depot.start_taker(1, places(16), &mut |_| dropped += 1));
        let Some(queue) = depot.queue() else {
            panic!("a taker started has its queue");
        };
        let posted = depot.post_for(0, 1, queue, Box::new(1_u64));
        assert!(
            matches!(posted, Ok(false)),
            "its life runs: nothing to drop"
        );
        assert!(!depot.drop_late(&mut |_| dropped += 1));
        depot.end_taker(1, &mut |_| dropped += 1);
        assert_eq!(
            dropped, 1,
            "the end of the life drops what was posted before"
        );
        let posted = depot.post_for(0, 1, queue, Box::new(2_u64));
        assert!(matches!(posted, Ok(true)), "its life ended under it");
        assert!(!depot.drop_late(&mut |_| dropped += 1), "no life takes");
        assert_eq!((depot.waiting(), dropped), (0, 2));
        // A later life runs, on a queue of another size.
        assert!(depot.start_taker(2, places(32), &mut |_| dropped += 1));
        let posted = depot.post_for(0, 1, queue, Box::new(3_u64));
        assert!(matches!(posted, Ok(true)));
        let Some(in_use) = depot.queue() else {
            panic!("a taker started has its queue");
        };
        assert!(matches!(
            depot.post_for(0, 2, in_use, Box::new(4_u64)),
            Ok(false)
        ));
        assert!(
            depot.drop_late(&mut |_| dropped += 1),
            "the life that runs takes its own queue"
        );
        assert_eq!((queue.len(), depot.waiting(), dropped), (0, 1, 3));
    }

    /// A start owed of a life that ended before it was made is forgotten.
    #[test]
    fn an_owed_start_of_an_ended_life_is_forgotten() {
        let depot = depot();
        depot.takes_in.fetch_add(1, Ordering::SeqCst);
        assert!(!depot.start_taker(3, places(16), &mut |_| {}));
        depot.end_taker(3, &mut |_| {});
        assert!(!depot.start_is_owed());
    }
}
