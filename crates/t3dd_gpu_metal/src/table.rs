//! The table of the native objects of a device, as the layer names them (`docs/design/gpu.md`
//! §3.12): one cell per slot, its generation, its marks of retirement and of the first step of a
//! release, and the object of the boundary it holds.
//!
//! The boundary keeps its slots to itself: the layer receives a slot of this table, and an
//! encoding finds the slot of the boundary through it, by one indexed read, one comparison of
//! generation and one load of the cell, without a lock, a division or an allocation. A cell is
//! written off the image only (a creation, a release at the service point).
//!
//! Its capacity and its ranks are fixed at the opening, never grown nor moved, and it is flat, as
//! the table of the boundary is (`docs/design/gpu.md` amendment 26 line 4 (e)): its words are
//! arrays of atomics asked of the allocator at zero (a cell at zero is free, of generation 1, the
//! generation being held less one), its free ranks a `RankStock` (nothing pushed at the opening,
//! no refusal while a rank is free at the instant of the refusal), its objects a flat array of
//! `ArcSwapOption` written empty at the opening, the one part that follows the capacity. The
//! closing lets go of the objects of the ranks served only (`docs/plan/decisions.md` DEC-288).

use core::mem::ManuallyDrop;
use core::sync::atomic::{AtomicBool, AtomicU32, Ordering};
use std::sync::{Arc, Mutex};

use arc_swap::ArcSwapOption;
use t3dd_alloc::{ZeroedRefused, zeroed_atomics_u32};
use t3dd_collections::RankStock;
use t3dd_gpu::{
    BufferUsage, EXTENT_AXES, GpuError, MemoryKind, NativeSlot, TextureFormat, TextureUsage,
};
use t3dd_metal_bridge as bridge;

/// What a cell of the table holds.
#[derive(Debug)]
pub(crate) enum Native {
    /// A buffer.
    Buffer {
        /// Its slot in the boundary.
        slot: bridge::NativeSlot,
        /// Its bytes and the uses it was made with.
        shape: BufferShape,
    },
    /// A 2D texture of one level, one layer and one sample.
    Texture {
        /// Its slot in the boundary.
        slot: bridge::NativeSlot,
        /// Its width and its height, in texels.
        extent: [u32; EXTENT_AXES],
        /// Its format.
        format: TextureFormat,
        /// The uses it was made with.
        usage: TextureUsage,
        /// The memory it lives in, which a copy of rows into it checks.
        kind: MemoryKind,
    },
    /// A view written into a case of the table of resources.
    View {
        /// Its slot in the boundary.
        slot: bridge::NativeSlot,
    },
    /// A placement heap and its one placer (not `Sync`), behind a lock of its own: placements
    /// and the release of the heap are creations and service points, off the image, and two
    /// placements into one heap wait for each other instead of being refused; the release takes
    /// it by `try_lock` alone, never waiting (`docs/design/gpu.md` amendment 21 line 7).
    Heap {
        /// The placer, `None` once the heap is given back.
        creator: Mutex<Option<bridge::HeapCreator>>,
        /// The bytes Metal made for it, kept once at its making, before its cell is published:
        /// read without its placer.
        bytes: u64,
    },
    /// A buffer of the upload ring, with the regions the boundary cuts it in.
    Ring {
        /// The ring, and whether it was switched out.
        ring: Arc<HeldUpload>,
        /// The bytes of its buffer and the uses it was made with.
        shape: BufferShape,
    },
}

/// An upload ring of the device, and its mark of a ring switched out: retired then, it never
/// opens again, and a switch back to it is refused before the ring in use is retired.
#[derive(Debug)]
pub(crate) struct HeldUpload {
    /// The ring of the boundary.
    pub(crate) ring: bridge::UploadRing,
    /// Set once the ring is retired by a switch to another; written and read by the switches
    /// alone, at the service point.
    pub(crate) retired: AtomicBool,
}

impl HeldUpload {
    /// The ring `ring`, never retired yet.
    pub(crate) const fn new(ring: bridge::UploadRing) -> Self {
        Self {
            ring,
            retired: AtomicBool::new(false),
        }
    }
}

/// The bytes of a buffer and the uses it was made with, which an encoding checks a copy by
/// before the boundary is asked.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) struct BufferShape {
    /// Its bytes.
    pub(crate) bytes: u64,
    /// The uses it was made with.
    pub(crate) usage: BufferUsage,
}

impl Native {
    /// The slot of the boundary that a retirement or a release names; `None` for a heap, which
    /// the service point gives back through its placer.
    pub(crate) fn bridge_slot(&self) -> Option<bridge::NativeSlot> {
        match self {
            Self::Buffer { slot, .. } | Self::Texture { slot, .. } | Self::View { slot } => {
                Some(*slot)
            }
            Self::Ring { ring, .. } => Some(ring.ring.slot()),
            Self::Heap { .. } => None,
        }
    }

    /// Whether its release goes in two calls, the first writing the neutral value into its case.
    pub(crate) fn two_steps(&self) -> bool {
        matches!(self, Self::View { .. })
    }
}

/// Fixed (structure): a cell whose object is live, not retired; the zero of a cell never taken.
const LIVE: u32 = 0;
/// Fixed (structure): a cell whose retirement is being marked: the boundary has not said yes yet.
const MARKING: u32 = 1;
/// Fixed (structure): a cell whose retirement the boundary took: its release may be tried.
const RETIRED: u32 = 2;

/// Fixed (structure): the mark of a cell whose first step of a release in two steps is made; not
/// made is the zero of a cell never taken.
const STEPPED: u32 = 1;

/// Fixed (structure): the generation held of a cell whose generations are spent: the generation 0
/// (held less one), which no slot carries, so that every slot of it is stale.
const SPENT: u32 = u32::MAX;

/// The generation held in a cell: the generation less one, so that a cell at zero is of
/// generation 1.
#[inline]
fn held_generation(generation: u32) -> u32 {
    generation.wrapping_sub(1)
}

/// The generation of a cell from what it holds: an addition, no load.
#[inline]
fn generation_held(held: u32) -> u32 {
    held.wrapping_add(1)
}

/// The table of the native objects of one device: per cell, its generation, its marks and its
/// object, each in a flat array indexed by the rank.
pub(crate) struct ObjectTable {
    /// The tag of the device the slots carry.
    device: u32,
    /// Per cell: its live generation less one; it moves on when the object is given back. Made at
    /// zero by the allocator: a cell never taken is of generation 1.
    generations: Box<[AtomicU32]>,
    /// Per cell: its retirement, [`LIVE`], [`MARKING`] while the boundary is asked, [`RETIRED`]
    /// once it took it; back to [`LIVE`] by the release that gives the object back. Made at zero.
    retiring: Box<[AtomicU32]>,
    /// Per cell: [`STEPPED`] once the first step of a release in two steps is made. Made at zero.
    stepped: Box<[AtomicU32]>,
    /// Per cell: the object, `None` while the cell is free; written empty at the opening. Never
    /// dropped by the array: the closing takes the object out of the ranks served only (see
    /// `Drop`); a place never served holds nothing, and so leaves nothing behind.
    objects: Box<[ManuallyDrop<ArcSwapOption<Native>>]>,
    /// Which cells are free: a fresh rank was never written by anyone, its zeros come from the
    /// allocation, made before the table is shared.
    ranks: RankStock,
}

impl core::fmt::Debug for ObjectTable {
    fn fmt(&self, formatter: &mut core::fmt::Formatter<'_>) -> core::fmt::Result {
        formatter
            .debug_struct("ObjectTable")
            .field("device", &self.device)
            .field("capacity", &self.generations.len())
            .field("ranks", &self.ranks)
            .finish_non_exhaustive()
    }
}

/// What a resolution of a slot found.
pub(crate) enum Found {
    /// The object lives.
    Live(arc_swap::Guard<Option<Arc<Native>>>),
    /// The slot is of another device.
    OtherDevice,
    /// The slot is of another generation, or the cell is free.
    Stale,
}

impl ObjectTable {
    /// A table of `capacity` cells for the device tagged `device`, all free: its words asked of
    /// the allocator at zero, its stock of ranks with nothing pushed, its objects written empty.
    /// A capacity past what a rank counts is held below `u32::MAX`. Off the image.
    ///
    /// # Errors
    ///
    /// `gpu.processor_memory_refused` when the allocator refuses an array of the table.
    pub(crate) fn new(device: u32, capacity: u32) -> Result<Self, GpuError> {
        let capacity = capacity.min(u32::MAX - 1);
        let cells = widen(capacity);
        let refused = |refused: ZeroedRefused| GpuError::ProcessorMemoryRefused {
            what: "the table of the native objects of the realization of Metal",
            bytes: refused.bytes,
        };
        Ok(Self {
            device,
            generations: zeroed_atomics_u32(cells).map_err(refused)?,
            retiring: zeroed_atomics_u32(cells).map_err(refused)?,
            stepped: zeroed_atomics_u32(cells).map_err(refused)?,
            objects: (0..cells)
                .map(|_| ManuallyDrop::new(ArcSwapOption::empty()))
                .collect(),
            ranks: RankStock::new(capacity).map_err(refused)?,
        })
    }

    /// The index of the cell `rank`, if inside the table: one comparison with the capacity, no
    /// read of the memory of the table. Every array of the table holds the capacity: an index it
    /// gives is inside each of them.
    #[inline]
    fn index(&self, rank: u32) -> Option<usize> {
        #[cfg(all(test, debug_assertions))]
        tests::count_place_lookup();
        let index = widen(rank);
        (index < self.generations.len()).then_some(index)
    }

    /// The generation of the cell at `index`. `Acquire`: read after the cell was given back by the
    /// release that moved it on.
    #[inline]
    fn generation(&self, index: usize) -> u32 {
        generation_held(self.generations[index].load(Ordering::Acquire))
    }

    /// Takes a free cell for an object about to be made: the last one given back, else a fresh
    /// one; `None` only when every cell is held at the instant of the refusal, which the caller
    /// says by the table of the kind it makes. Off the image.
    pub(crate) fn reserve(&self) -> Option<u32> {
        self.ranks.take()
    }

    /// Gives back the cell `rank` taken by [`Self::reserve`] for an object the boundary refused.
    pub(crate) fn unreserve(&self, rank: u32) {
        self.ranks.give_back(rank);
    }

    /// Puts `object` into the cell `rank` taken by [`Self::reserve`]: its slot.
    pub(crate) fn fill(&self, rank: u32, object: Native) -> NativeSlot {
        let generation = self.index(rank).map_or(0, |index| {
            self.retiring[index].store(LIVE, Ordering::Relaxed);
            self.stepped[index].store(0, Ordering::Relaxed);
            self.objects[index].store(Some(Arc::new(object)));
            self.generation(index)
        });
        NativeSlot::new(rank, generation, self.device)
    }

    /// The object of `slot`: its cell found by one indexed read, one load of the cell between two
    /// comparisons of its generation, so that a cell given back and taken again between the first
    /// comparison and the load is never read as the object of `slot`.
    #[inline]
    pub(crate) fn find(&self, slot: NativeSlot) -> Found {
        if slot.device() != self.device {
            return Found::OtherDevice;
        }
        let Some(index) = self.index(slot.rank()) else {
            return Found::Stale;
        };
        if self.generation(index) != slot.generation() {
            return Found::Stale;
        }
        let object = self.objects[index].load();
        // `Acquire`: an object stored by a creation after a release is read with the generation
        // that release moved on.
        if object.is_none() || self.generation(index) != slot.generation() {
            return Found::Stale;
        }
        Found::Live(object)
    }

    /// The object of `slot`, or the refusal the contract names.
    pub(crate) fn live(
        &self,
        slot: NativeSlot,
        object: &'static str,
    ) -> Result<arc_swap::Guard<Option<Arc<Native>>>, GpuError> {
        match self.find(slot) {
            Found::Live(native) => Ok(native),
            Found::OtherDevice => Err(GpuError::WrongDevice { object }),
            Found::Stale => Err(GpuError::StaleHandle { object }),
        }
    }

    /// Starts marking `slot` retiring, before the boundary is asked: refused for a slot already
    /// retiring or being marked (`gpu.already_retiring`).
    pub(crate) fn mark_retiring(&self, slot: NativeSlot) -> Result<(), GpuError> {
        let index = self.cell(slot)?;
        self.retiring[index]
            .compare_exchange(LIVE, MARKING, Ordering::AcqRel, Ordering::Acquire)
            .map_err(|_| GpuError::AlreadyRetiring)?;
        // The cell given back and taken again since the comparison: the mark is the new
        // object's, taken off.
        if self.generation(index) != slot.generation() {
            self.retiring[index].store(LIVE, Ordering::Release);
            return Err(GpuError::StaleHandle { object: "a slot" });
        }
        Ok(())
    }

    /// Ends the marking of `slot`: retired once the boundary took its retirement (`taken`), live
    /// again after a refusal.
    pub(crate) fn end_marking(&self, slot: NativeSlot, taken: bool) {
        if let Ok(index) = self.cell(slot) {
            self.retiring[index].store(if taken { RETIRED } else { LIVE }, Ordering::Release);
        }
    }

    /// Whether the retirement of `slot` is taken: a slot still being marked is not.
    pub(crate) fn is_retiring(&self, slot: NativeSlot) -> bool {
        self.cell(slot).is_ok_and(|index| {
            self.retiring[index].load(Ordering::Acquire) == RETIRED
                && self.generation(index) == slot.generation()
        })
    }

    /// Notes that the first step of the release of `slot` was made: whether this call noted it.
    pub(crate) fn note_first_step(&self, slot: NativeSlot) -> bool {
        self.cell(slot)
            .is_ok_and(|index| self.stepped[index].swap(STEPPED, Ordering::AcqRel) != STEPPED)
    }

    /// Gives the cell of `slot` back: its object let go, its generation moved on, the cell free.
    /// A cell whose generations are spent is never given back: it holds the generation no slot
    /// carries, so that a stale slot never names a next occupant. At the service point.
    pub(crate) fn remove(&self, slot: NativeSlot) {
        let Ok(index) = self.cell(slot) else {
            return;
        };
        self.objects[index].store(None);
        self.retiring[index].store(LIVE, Ordering::Relaxed);
        self.stepped[index].store(0, Ordering::Relaxed);
        // `Release`: the object let go before a resolution can see the new generation; the next
        // taker of the rank, `Acquire` in the stock, sees it too.
        match slot.generation().checked_add(1) {
            Some(next) => {
                self.generations[index].store(held_generation(next), Ordering::Release);
                self.ranks.give_back(slot.rank());
            }
            None => self.generations[index].store(SPENT, Ordering::Release),
        }
    }

    /// The index of the cell of `slot`, of this device and of its generation.
    fn cell(&self, slot: NativeSlot) -> Result<usize, GpuError> {
        if slot.device() != self.device {
            return Err(GpuError::WrongDevice { object: "a slot" });
        }
        let index = self
            .index(slot.rank())
            .ok_or(GpuError::StaleHandle { object: "a slot" })?;
        if self.generation(index) != slot.generation() {
            return Err(GpuError::StaleHandle { object: "a slot" });
        }
        Ok(index)
    }
}

impl Drop for ObjectTable {
    /// Lets go of the objects the table still holds, in the ranks served only: a fresh rank never
    /// taken never held an object, and its place, empty, owns nothing; the array then gives its
    /// memory back without visiting it (`ManuallyDrop` has no destructor to run). A visit of
    /// every place would pay, for each, the readers' check of `arc-swap`, even on an empty one:
    /// the bulk of a closing at the defaults (`docs/plan/decisions.md` DEC-288).
    fn drop(&mut self) {
        let served = widen(self.ranks.fresh_taken());
        for place in &self.objects[..served] {
            drop(place.swap(None));
        }
    }
}

/// A `u32` as an index: never truncated on the targets of Metal, whose pointers have 64 bits.
#[inline]
pub(crate) fn widen(value: u32) -> usize {
    usize::try_from(value).unwrap_or(usize::MAX)
}

#[cfg(test)]
mod tests {
    use core::cell::Cell;
    use core::sync::atomic::{AtomicBool, AtomicUsize};
    use core::time::Duration;
    use std::time::Instant;

    use super::*;

    /// How long the cell is given back and taken again under the reads.
    const TURNS_FOR: Duration = Duration::from_millis(300);
    /// The threads that create together.
    const CREATORS: usize = 8;
    /// The cells of the table the creators fill together.
    const RACED_CELLS: u32 = 128;
    /// The times the creators fill a table together.
    const RACES: usize = 2_000;

    thread_local! {
        /// The places of cells this thread looked up by their rank (`ObjectTable::index`).
        static PLACE_LOOKUPS: Cell<u64> = const { Cell::new(0) };
    }

    /// Counts one look-up of the place of a cell on this thread. Under the debug assertions only:
    /// the measures, run without them, read the table as a game shipped does.
    #[cfg(debug_assertions)]
    pub(super) fn count_place_lookup() {
        PLACE_LOOKUPS.with(|count| count.set(count.get() + 1));
    }

    /// A table of `capacity` cells, of the device tagged 1.
    fn table(capacity: u32) -> ObjectTable {
        ObjectTable::new(1, capacity).unwrap_or_else(|error| panic!("a table: {error}"))
    }

    /// Takes a cell and fills it: its slot.
    fn make(table: &ObjectTable) -> Option<NativeSlot> {
        table.reserve().map(|rank| table.fill(rank, heap()))
    }

    /// `the_metal_table_reads_a_name_by_one_indexed_read` (`docs/design/gpu.md` amendment 26 line
    /// 4 (e)): the read of a name looks up the place of its cell once, by its rank, with no
    /// directory between: one indexed read into each array, none dependent on another. Fault seen
    /// failing: a directory of chunks put back in front of the place (a second look-up by the
    /// rank of the chunk), two look-ups per name.
    #[cfg(debug_assertions)]
    #[test]
    fn the_metal_table_reads_a_name_by_one_indexed_read() {
        /// The names read.
        const NAMES: u32 = 64;
        let table = table(NAMES);
        let names: Vec<NativeSlot> = (0..NAMES).filter_map(|_| make(&table)).collect();
        let before = PLACE_LOOKUPS.with(Cell::get);
        for &name in &names {
            assert!(table.live(name, "a buffer").is_ok());
        }
        let lookups = PLACE_LOOKUPS.with(Cell::get) - before;
        assert_eq!(
            lookups,
            u64::from(NAMES),
            "one look-up of the place per name read"
        );
    }

    /// `the_table_takes_nothing_at_the_opening` (`docs/design/gpu.md` amendment 26 line 4 (e)): at
    /// the opening, no rank is served; after a run of creations, as many; a cell given back is
    /// taken again first, without a fresh rank, at its next generation; four threads that create
    /// together take distinct ranks; a creation past the capacity is refused. Fault seen failing:
    /// every rank pushed on the stock at the opening (the fresh ranks all served).
    #[test]
    fn the_table_takes_nothing_at_the_opening() {
        /// The capacity of the table.
        const CAPACITY: u32 = 1_024;
        /// The creations made one by one.
        const MADE: u32 = 257;
        /// The threads that create together, and the creations of each.
        const THREADS: usize = 4;
        const EACH: usize = 64;
        let table = table(CAPACITY);
        assert_eq!(
            table.ranks.fresh_taken(),
            0,
            "nothing served at the opening"
        );
        let mut slots: Vec<NativeSlot> = (0..MADE).filter_map(|_| make(&table)).collect();
        assert_eq!(table.ranks.fresh_taken(), MADE);
        let given = slots.swap_remove(widen(MADE / 2));
        table.remove(given);
        let again = make(&table).unwrap_or_else(|| panic!("a cell is free"));
        assert_eq!(
            again.rank(),
            given.rank(),
            "the rank given back taken first"
        );
        assert_eq!(again.generation(), given.generation() + 1);
        assert_eq!(table.ranks.fresh_taken(), MADE, "no fresh rank for it");
        slots.push(again);
        let mut ranks: Vec<u32> = slots.iter().map(|slot| slot.rank()).collect();
        let raced: Vec<u32> = std::thread::scope(|scope| {
            let makers: Vec<_> = (0..THREADS)
                .map(|_| {
                    scope.spawn(|| {
                        (0..EACH)
                            .filter_map(|_| table.reserve())
                            .collect::<Vec<_>>()
                    })
                })
                .collect();
            makers
                .into_iter()
                .flat_map(|maker| maker.join().unwrap_or_default())
                .collect()
        });
        ranks.extend(raced);
        ranks.extend(core::iter::from_fn(|| table.reserve()));
        ranks.sort_unstable();
        assert_eq!(ranks, (0..CAPACITY).collect::<Vec<_>>(), "each rank once");
        assert_eq!(table.reserve(), None, "past the capacity");
    }

    /// `a_table_refuses_no_creation_while_a_cell_is_left` (`docs/design/gpu.md` amendment 24 line
    /// 5, closed by amendment 26 line 4 (e)): eight threads fill a table together without a
    /// barrier, each giving back the cell it takes once before it keeps the next, two thousand
    /// times: each is refused only once every cell is taken, none is left at the refusals, and
    /// each rank is given once. Fault seen failing: a cell given back that does not go back to
    /// the stock (cells left at the refusals).
    #[test]
    fn a_table_refuses_no_creation_while_a_cell_is_left() {
        for race in 0..RACES {
            let table = table(RACED_CELLS);
            let refusals = AtomicUsize::new(0);
            let mut ranks: Vec<u32> = std::thread::scope(|scope| {
                let creators: Vec<_> = (0..CREATORS)
                    .map(|_| {
                        scope.spawn(|| {
                            let mut taken = Vec::new();
                            while let Some(first) = table.reserve() {
                                table.unreserve(first);
                                let Some(kept) = table.reserve() else {
                                    break;
                                };
                                taken.push(kept);
                            }
                            refusals.fetch_add(1, Ordering::Relaxed);
                            taken
                        })
                    })
                    .collect();
                creators
                    .into_iter()
                    .flat_map(|creator| creator.join().unwrap_or_default())
                    .collect()
            });
            ranks.sort_unstable();
            assert_eq!(
                ranks,
                (0..RACED_CELLS).collect::<Vec<_>>(),
                "race {race}: every cell taken at the refusals, each once"
            );
            assert_eq!(refusals.into_inner(), CREATORS);
        }
    }

    /// `an_exhausted_cell_is_never_taken_again` (`docs/design/gpu.md` amendment 26 line 4 (d) and
    /// (e)): a cell at its last generation, given back, is never taken again, and its slots are
    /// all stale, the last one too. Fault seen failing: the generation moved back to 1 and the
    /// cell given back (taken again).
    #[test]
    fn an_exhausted_cell_is_never_taken_again() {
        let table = table(1);
        let rank = table.reserve().unwrap_or_else(|| panic!("a cell is free"));
        table.generations[0].store(held_generation(u32::MAX), Ordering::Release);
        let last = table.fill(rank, heap());
        assert_eq!(last.generation(), u32::MAX);
        assert!(table.live(last, "a heap").is_ok());
        table.remove(last);
        assert_eq!(
            table.reserve(),
            None,
            "the exhausted cell never taken again"
        );
        assert!(matches!(table.find(last), Found::Stale));
        assert!(matches!(table.find(NativeSlot::new(0, 1, 1)), Found::Stale));
    }

    /// `the_closing_lets_go_of_the_objects_of_the_ranks_served` (DEC-288): a table closed with
    /// objects still held lets go of each once, and of nothing else; the ranks never served hold
    /// nothing to let go. Fault seen failing: the closing that visits no place (the objects still
    /// held kept forever).
    #[test]
    fn the_closing_lets_go_of_the_objects_of_the_ranks_served() {
        let table = table(64);
        let slots: Vec<NativeSlot> = (0..8).filter_map(|_| make(&table)).collect();
        let objects: Vec<Arc<Native>> = slots
            .iter()
            .filter_map(|&slot| match table.find(slot) {
                Found::Live(held) => held.as_ref().map(Arc::clone),
                _ => None,
            })
            .collect();
        assert_eq!(objects.len(), slots.len());
        table.remove(slots[1]);
        assert_eq!(Arc::strong_count(&objects[1]), 1);
        assert!(
            objects
                .iter()
                .enumerate()
                .all(|(index, object)| index == 1 || Arc::strong_count(object) == 2)
        );
        drop(table);
        assert!(
            objects.iter().all(|object| Arc::strong_count(object) == 1),
            "every object held let go once by the closing"
        );
    }

    /// Fixed (test): the names `the_time_of_reading_a_name` reads in one run.
    const NAME_READS: usize = 1_000_000;
    /// Fixed (test): the runs of `the_time_of_reading_a_name` whose median it says.
    const NAME_READ_RUNS: usize = 20;
    /// Fixed (test): the names `the_time_of_reading_a_name` reads in turn, and the cells left to
    /// the thread that makes and gives back beside it.
    const NAME_READ_CELLS: u32 = 1_024;

    /// The time of reading a name in the image (`ObjectTable::live`, `docs/design/gpu.md`
    /// amendment 26 line 4 (e)): a million reads, the median of twenty runs, alone and with a
    /// thread that makes and gives back in a loop on other cells of the same table. Said on the
    /// error output, for the report of the lot. Measured without debug assertions, by hand:
    /// `cargo test --profile bridge-alloc -p t3dd_gpu_metal --lib -- --ignored the_time_of_reading_a_name --nocapture`.
    #[test]
    #[ignore = "a measure, run by hand without debug assertions"]
    fn the_time_of_reading_a_name() {
        let table = table(2 * NAME_READ_CELLS);
        let names: Vec<NativeSlot> = (0..NAME_READ_CELLS)
            .filter_map(|_| table.reserve().map(|rank| table.fill(rank, heap())))
            .collect();
        let run = || {
            let mut times: Vec<Duration> = (0..NAME_READ_RUNS)
                .map(|_| {
                    let began = Instant::now();
                    for read in 0..NAME_READS {
                        let name = names[read % names.len()];
                        let found = table.live(core::hint::black_box(name), "buffer");
                        core::hint::black_box(found.is_ok());
                    }
                    began.elapsed()
                })
                .collect();
            times.sort_unstable();
            let quartile = |part: usize| times[(NAME_READ_RUNS - 1) * part / 4];
            (quartile(2), quartile(3).saturating_sub(quartile(1)))
        };
        let (alone, alone_range) = run();
        let stop = AtomicBool::new(false);
        let (churned, churned_range) = std::thread::scope(|scope| {
            scope.spawn(|| {
                while !stop.load(Ordering::Relaxed) {
                    if let Some(rank) = table.reserve() {
                        let slot = table.fill(rank, heap());
                        table.remove(slot);
                    }
                }
            });
            let times = run();
            stop.store(true, Ordering::Relaxed);
            times
        });
        eprintln!(
            "a million names read: {alone:?} alone (range {alone_range:?}), {churned:?} beside a \
             thread that makes and gives back (range {churned_range:?})"
        );
    }

    /// An object that names nothing of the boundary.
    fn heap() -> Native {
        Native::Heap {
            creator: Mutex::new(None),
            bytes: 0,
        }
    }

    #[test]
    fn a_cell_taken_again_is_never_read_as_its_old_slot() {
        let table = table(1);
        // The slot made last and its object, kept so that its place is never a new object's.
        let latest: ArcSwapOption<(NativeSlot, Arc<Native>)> = ArcSwapOption::empty();
        let make = || {
            let rank = table.reserve()?;
            let slot = table.fill(rank, heap());
            let Found::Live(held) = table.find(slot) else {
                return None;
            };
            let object = held.as_ref().map(Arc::clone)?;
            latest.store(Some(Arc::new((slot, object))));
            Some(slot)
        };
        let Some(mut slot) = make() else {
            panic!("a cell is free");
        };
        let done = AtomicBool::new(false);
        let wrong = std::thread::scope(|scope| {
            scope.spawn(|| {
                let start = Instant::now();
                while start.elapsed() < TURNS_FOR {
                    table.remove(slot);
                    let Some(made) = make() else {
                        break;
                    };
                    slot = made;
                }
                done.store(true, Ordering::Release);
            });
            let mut wrong = 0_u64;
            while !done.load(Ordering::Acquire) {
                let Some(seen) = latest.load_full() else {
                    continue;
                };
                let (slot, object) = &*seen;
                if let Found::Live(found) = table.find(*slot) {
                    let same = found
                        .as_ref()
                        .is_some_and(|found| Arc::ptr_eq(found, object));
                    wrong += u64::from(!same);
                }
            }
            wrong
        });
        assert_eq!(wrong, 0, "reads of an old slot that found a new object");
    }
}
