//! The table of the native objects of a device, as the layer names them (`docs/specs/P2-fenetre-carte-graphique-et-affichage/010-carte-graphique/008-gpu-duree-de-vie-rendre-apres-le-co.md`
//! §3.12): one cell per slot, its generation, its marks of retirement and of the first step of a
//! release, and the object of the boundary it holds.
//!
//! The boundary keeps its slots to itself: the layer receives a slot of this table, and an
//! encoding finds the slot of the boundary through it, by one multiplication, two indexed reads
//! and one `OnceLock::get`, one comparison of generation and one load of the cell, without a
//! lock, a division or an allocation. A cell is written off the image only (a creation, a
//! release at the service point).
//!
//! Its capacity and its ranks are fixed at the opening, never grown nor moved; its cells are made
//! by chunks of `gpu.objects.table_chunk_slots` (`docs/specs/P2-fenetre-carte-graphique-et-affichage/010-carte-graphique/001-gpu-sommaire-et-validation.md` line 9 (b),
//! `docs/specs/P2-fenetre-carte-graphique-et-affichage/010-carte-graphique/001-gpu-sommaire-et-validation.md` line 5; the boundary's own table is flat since amendment 26 line 4 (e) and
//! DEC-306, `docs/specs/P2-fenetre-carte-graphique-et-affichage/010-carte-graphique/001-gpu-sommaire-et-validation.md`): the directory of the
//! chunks and the first chunk at the opening, its cells on the free stack. A creation that finds
//! the free stack empty takes a whole chunk by one atomic update bounded at the chunks of the
//! directory, given up when the free stack is no longer empty (each taker its own index, never
//! two on one), makes it, publishes it (`OnceLock::set`, never contended), chains its cells but
//! one on the free stack in one compare-and-swap and keeps that one: no thread waits for another.
//! A creation that finds every chunk taken reads the free stack again and takes from it if it is
//! no longer empty. The one refusal while a cell is left: every chunk taken, the free stack empty
//! when read again, and chunks taken by other creations not chained yet, at most one by each
//! other creation under way: at most (creations at once − 1) chunks of free cells, only when the
//! table is nearly full.

use core::num::NonZeroUsize;
use core::sync::atomic::{AtomicBool, AtomicU8, AtomicU32, AtomicU64, AtomicUsize, Ordering};
use std::sync::{Arc, Mutex, OnceLock};

use arc_swap::ArcSwapOption;
use t3dd_base::{pair_of_word, word_of_pair};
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
    /// A sampler written into a case of the table of samplers.
    Sampler {
        /// Its slot in the boundary.
        slot: bridge::NativeSlot,
    },
    /// A placement heap and its one placer (not `Sync`), behind a lock of its own: placements
    /// and the release of the heap are creations and service points, off the image, and two
    /// placements into one heap wait for each other instead of being refused; the release takes
    /// it by `try_lock` alone, never waiting (`docs/specs/P2-fenetre-carte-graphique-et-affichage/010-carte-graphique/001-gpu-sommaire-et-validation.md` line 7).
    Heap {
        /// The placer, `None` once the heap is given back.
        creator: Mutex<Option<bridge::HeapCreator>>,
        /// The bytes Metal made for it, kept once at its making, before its cell is published:
        /// read without its placer.
        bytes: u64,
    },
    /// A pipeline of render or of compute (spec `331-carte-graphique-metal-dessin-et-calcul` point
    /// 4): its object in the boundary, and how a pass poses it.
    Pipeline {
        /// Its slot in the boundary.
        slot: bridge::NativeSlot,
        /// What its pose sets besides its object.
        pose: crate::pipeline::PipelinePose,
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
            Self::Buffer { slot, .. }
            | Self::Texture { slot, .. }
            | Self::View { slot }
            | Self::Sampler { slot }
            | Self::Pipeline { slot, .. } => Some(*slot),
            Self::Ring { ring, .. } => Some(ring.ring.slot()),
            Self::Heap { .. } => None,
        }
    }

    /// Whether its release goes in two calls, the first writing the neutral value into its case.
    pub(crate) fn two_steps(&self) -> bool {
        matches!(self, Self::View { .. } | Self::Sampler { .. })
    }
}

/// Fixed (structure): a cell whose object is live, not retired.
const LIVE: u8 = 0;
/// Fixed (structure): a cell whose retirement is being marked: the boundary has not said yes yet.
const MARKING: u8 = 1;
/// Fixed (structure): a cell whose retirement the boundary took: its release may be tried.
const RETIRED: u8 = 2;

/// One cell of the table.
#[derive(Debug)]
struct ObjectCell {
    /// The live generation of the slot; it moves on when the object is given back.
    generation: AtomicU32,
    /// Its retirement: [`LIVE`], [`MARKING`] while the boundary is asked, [`RETIRED`] once it
    /// took it; back to [`LIVE`] by the release that gives the object back.
    retiring: AtomicU8,
    /// Set once the first step of a release in two steps is made.
    stepped: AtomicBool,
    /// The object, `None` while the cell is free.
    object: ArcSwapOption<Native>,
    /// The next free cell under this one on the free stack, or [`NO_RANK`].
    next_free: AtomicU32,
}

impl ObjectCell {
    /// A cell never taken, `next_free` under it on the free stack.
    fn vacant(next_free: u32) -> Self {
        Self {
            generation: AtomicU32::new(1),
            retiring: AtomicU8::new(LIVE),
            stepped: AtomicBool::new(false),
            object: ArcSwapOption::empty(),
            next_free: AtomicU32::new(next_free),
        }
    }
}

/// Fixed (structure): the rank of no cell, the bottom of the free stack. A table's capacity stays
/// below it.
const NO_RANK: u32 = u32::MAX;

/// How a rank finds its chunk and its place in it without a division on the path of an image:
/// `rank / cells` is `⌊rank × ⌈2^64 / cells⌉ / 2^64⌋` for every rank of 32 bits and every count of
/// cells from 1 to 2^32 inclusive (Lemire, Kaser and Kurz, « Faster remainder by direct
/// computation », 2019, theorem 1, with F = 64 and N = 32), as the table of the boundary finds
/// its own.
#[derive(Debug, Clone, Copy)]
struct ChunkSplit {
    /// The cells of a chunk.
    cells: u64,
    /// `⌈2^64 / cells⌉`, made once at the opening.
    inverse: u128,
}

impl ChunkSplit {
    /// The split for chunks of `cells` cells.
    fn new(cells: NonZeroUsize) -> Self {
        let cells = u64::try_from(cells.get()).unwrap_or(u64::MAX);
        Self {
            cells,
            inverse: (1_u128 << u64::BITS).div_ceil(u128::from(cells)),
        }
    }

    /// The chunk of `rank` and its place in it: one multiplication of 64 bits by 65, one
    /// multiplication and one subtraction.
    #[inline]
    fn split(self, rank: u32) -> (usize, usize) {
        let chunk = u64::try_from((u128::from(rank) * self.inverse) >> u64::BITS).unwrap_or(0);
        let within = u64::from(rank) - chunk * self.cells;
        (wide(chunk), wide(within))
    }
}

/// What a creation that found the free stack empty got from [`ObjectTable::make_chunk`].
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Making {
    /// A chunk taken, made and chained: its first rank, the caller's.
    Made(u32),
    /// A chunk is left, but the free stack is no longer empty: take from it.
    StackRefilled,
    /// Every chunk is taken.
    NoneLeft,
}

/// The table of the native objects of one device.
#[derive(Debug)]
pub(crate) struct ObjectTable {
    /// The tag of the device the slots carry.
    device: u32,
    /// The cells it may hold: fixed at the opening, never grown.
    capacity: u32,
    /// The cells of a chunk, and how a rank finds its chunk; the last chunk holds what is left of
    /// the capacity.
    split: ChunkSplit,
    /// The directory of the chunks, one place each, made at the opening; a chunk once made, never
    /// moved nor let go before the table.
    chunks: Box<[OnceLock<Box<[ObjectCell]>>]>,
    /// The chunks taken by a making: their index given once each.
    chunks_taken: AtomicUsize,
    /// The free stack: tag and rank of its top.
    free: AtomicU64,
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
    /// A table of `capacity` cells for the device tagged `device`, made by chunks of
    /// `chunk_cells` (`gpu.objects.table_chunk_slots`; one chunk for the whole table when it is
    /// the larger): its directory and its first chunk now, the next ones by the creations that
    /// need them. A capacity past what a rank counts is held below [`NO_RANK`]. Off the image.
    pub(crate) fn new(device: u32, capacity: u32, chunk_cells: NonZeroUsize) -> Self {
        let capacity = capacity.min(NO_RANK - 1);
        let chunk_cells = NonZeroUsize::new(chunk_cells.get().min(wide(u64::from(capacity))))
            .unwrap_or(NonZeroUsize::MIN);
        let table = Self {
            device,
            capacity,
            split: ChunkSplit::new(chunk_cells),
            chunks: (0..wide(u64::from(capacity)).div_ceil(chunk_cells.get()))
                .map(|_| OnceLock::new())
                .collect(),
            chunks_taken: AtomicUsize::new(0),
            free: AtomicU64::new(word_of_pair([0, NO_RANK])),
        };
        // The first chunk, its first rank given back to the stack: the table opens with every
        // cell of its first chunk free.
        if let Making::Made(first) = table.make_chunk() {
            table.push(first);
        }
        table
    }

    /// The cell `rank`, once its chunk is made: one multiplication, two indexed reads and one
    /// `OnceLock::get`.
    #[inline]
    fn at(&self, rank: u32) -> Option<&ObjectCell> {
        let (chunk, within) = self.split.split(rank);
        self.chunks.get(chunk)?.get()?.get(within)
    }

    /// Takes the next chunk, if one is left and the free stack is still empty, read again just
    /// before each try of the update (each taker its own index, never two on one), makes it,
    /// publishes it, chains every rank of it but the first on the free stack in one
    /// compare-and-swap, and gives that first rank. Off the image: one allocation, of a chunk. No
    /// thread waits for another.
    fn make_chunk(&self) -> Making {
        let count = self.chunks.len();
        // Tests only: where a test stops this thread to order a race; nothing in the delivered
        // code.
        #[cfg(test)]
        tests::before_taking();
        let taking = self
            .chunks_taken
            .try_update(Ordering::Relaxed, Ordering::Relaxed, |taken| {
                let stack_empty = pair_of_word(self.free.load(Ordering::Relaxed))[1] == NO_RANK;
                (taken < count && stack_empty).then_some(taken + 1)
            });
        let index = match taking {
            Ok(index) => index,
            Err(taken) if taken < count => return Making::StackRefilled,
            Err(_) => return Making::NoneLeft,
        };
        let cells = u32::try_from(self.split.cells).unwrap_or(NO_RANK);
        let first = u32::try_from(index)
            .unwrap_or(NO_RANK)
            .saturating_mul(cells);
        let last = first
            .saturating_add(cells.min(self.capacity - first))
            .saturating_sub(1);
        let chunk: Box<[ObjectCell]> = (first..=last)
            .map(|rank| {
                ObjectCell::vacant(if rank > first && rank < last {
                    rank + 1
                } else {
                    NO_RANK
                })
            })
            .collect();
        // The index is this caller's alone: the place is empty, `set` never fails. It publishes
        // the chunk with `Release`, before any rank of it is pushed.
        let published = self.chunks.get(index).map(|place| place.set(chunk));
        if !matches!(published, Some(Ok(()))) {
            unreachable!("a chunk index is given once, within the directory");
        }
        if last > first {
            self.push_chain(first + 1, last);
        }
        Making::Made(first)
    }

    /// Takes a free cell for an object about to be made: the top of the free stack; the stack
    /// empty, the first rank of the next chunk, made here. Every chunk taken, it reads the stack
    /// again and takes from it if another creation chained a chunk since; `None` only if it is
    /// still empty, which the caller says by the table of the kind it makes (at most (creations at
    /// once − 1) chunks of free cells are then left, see the module). Off the image.
    ///
    /// `Acquire` on the reading and the swap: they pair with the `Release` of the swap that put
    /// the rank on the stack, so that its link to the next cell, written before, is seen, and so
    /// that its chunk, published before, is seen.
    pub(crate) fn reserve(&self) -> Option<u32> {
        let mut top = self.free.load(Ordering::Acquire);
        loop {
            let [tag, rank] = pair_of_word(top);
            if rank == NO_RANK {
                match self.make_chunk() {
                    Making::Made(first) => return Some(first),
                    Making::StackRefilled => top = self.free.load(Ordering::Acquire),
                    Making::NoneLeft => {
                        top = self.free.load(Ordering::Acquire);
                        if pair_of_word(top)[1] == NO_RANK {
                            return None;
                        }
                    }
                }
                continue;
            }
            let next = self
                .at(rank)
                .map_or(NO_RANK, |cell| cell.next_free.load(Ordering::Relaxed));
            match self.free.compare_exchange_weak(
                top,
                word_of_pair([tag.wrapping_add(1), next]),
                Ordering::Acquire,
                Ordering::Acquire,
            ) {
                Ok(_) => return Some(rank),
                Err(now) => top = now,
            }
        }
    }

    /// Gives back the cell `rank` taken by [`Self::reserve`] for an object the boundary refused.
    pub(crate) fn unreserve(&self, rank: u32) {
        self.push(rank);
    }

    /// Puts `rank` on top of the free stack.
    fn push(&self, rank: u32) {
        self.push_chain(rank, rank);
    }

    /// Puts the chain of ranks from `head` to `tail`, linked by their `next_free`, on top of the
    /// free stack, in one compare-and-swap. `Release` on the swap: the links written before are
    /// seen by the next taker; `Relaxed` on the reading, which only builds the last link.
    fn push_chain(&self, head: u32, tail: u32) {
        let Some(tail) = self.at(tail) else {
            return;
        };
        let mut top = self.free.load(Ordering::Relaxed);
        loop {
            let [tag, below] = pair_of_word(top);
            tail.next_free.store(below, Ordering::Relaxed);
            match self.free.compare_exchange_weak(
                top,
                word_of_pair([tag.wrapping_add(1), head]),
                Ordering::Release,
                Ordering::Relaxed,
            ) {
                Ok(_) => return,
                Err(now) => top = now,
            }
        }
    }

    /// Puts `object` into the cell `rank` taken by [`Self::reserve`]: its slot.
    pub(crate) fn fill(&self, rank: u32, object: Native) -> NativeSlot {
        let generation = self.at(rank).map_or(0, |cell| {
            cell.retiring.store(LIVE, Ordering::Relaxed);
            cell.stepped.store(false, Ordering::Relaxed);
            cell.object.store(Some(Arc::new(object)));
            // `Acquire`: read after the cell was given back by the release that moved it on.
            cell.generation.load(Ordering::Acquire)
        });
        NativeSlot::new(rank, generation, self.device)
    }

    /// The object of `slot`: its cell found, one load of the cell between two comparisons of
    /// its generation, so that a cell given back and taken again between the first comparison
    /// and the load is never read as the object of `slot`.
    #[inline]
    pub(crate) fn find(&self, slot: NativeSlot) -> Found {
        if slot.device() != self.device {
            return Found::OtherDevice;
        }
        let Some(cell) = self.at(slot.rank()) else {
            return Found::Stale;
        };
        if cell.generation.load(Ordering::Acquire) != slot.generation() {
            return Found::Stale;
        }
        let object = cell.object.load();
        // `Acquire`: an object stored by a creation after a release is read with the generation
        // that release moved on.
        if object.is_none() || cell.generation.load(Ordering::Acquire) != slot.generation() {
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
        let cell = self.cell(slot)?;
        cell.retiring
            .compare_exchange(LIVE, MARKING, Ordering::AcqRel, Ordering::Acquire)
            .map_err(|_| GpuError::AlreadyRetiring)?;
        // The cell given back and taken again since the comparison: the mark is the new
        // object's, taken off.
        if cell.generation.load(Ordering::Acquire) != slot.generation() {
            cell.retiring.store(LIVE, Ordering::Release);
            return Err(GpuError::StaleHandle { object: "a slot" });
        }
        Ok(())
    }

    /// Ends the marking of `slot`: retired once the boundary took its retirement (`taken`), live
    /// again after a refusal.
    pub(crate) fn end_marking(&self, slot: NativeSlot, taken: bool) {
        if let Ok(cell) = self.cell(slot) {
            cell.retiring
                .store(if taken { RETIRED } else { LIVE }, Ordering::Release);
        }
    }

    /// Whether the retirement of `slot` is taken: a slot still being marked is not.
    pub(crate) fn is_retiring(&self, slot: NativeSlot) -> bool {
        self.cell(slot).is_ok_and(|cell| {
            cell.retiring.load(Ordering::Acquire) == RETIRED
                && cell.generation.load(Ordering::Acquire) == slot.generation()
        })
    }

    /// Notes that the first step of the release of `slot` was made: whether this call noted it.
    pub(crate) fn note_first_step(&self, slot: NativeSlot) -> bool {
        self.cell(slot)
            .is_ok_and(|cell| !cell.stepped.swap(true, Ordering::AcqRel))
    }

    /// Gives the cell of `slot` back: its object let go, its generation moved on, the cell free.
    /// At the service point.
    pub(crate) fn remove(&self, slot: NativeSlot) {
        let Ok(cell) = self.cell(slot) else {
            return;
        };
        cell.object.store(None);
        // `Release`: the object let go before a resolution can see the new generation.
        cell.generation.fetch_add(1, Ordering::Release);
        cell.retiring.store(LIVE, Ordering::Relaxed);
        cell.stepped.store(false, Ordering::Relaxed);
        self.push(slot.rank());
    }

    /// The cell of `slot`, of this device and of its generation.
    fn cell(&self, slot: NativeSlot) -> Result<&ObjectCell, GpuError> {
        if slot.device() != self.device {
            return Err(GpuError::WrongDevice { object: "a slot" });
        }
        let cell = self
            .at(slot.rank())
            .ok_or(GpuError::StaleHandle { object: "a slot" })?;
        if cell.generation.load(Ordering::Acquire) != slot.generation() {
            return Err(GpuError::StaleHandle { object: "a slot" });
        }
        Ok(cell)
    }
}

/// A `u32` as an index: never truncated on the targets of Metal, whose pointers have 64 bits.
#[inline]
pub(crate) fn widen(value: u32) -> usize {
    usize::try_from(value).unwrap_or(usize::MAX)
}

/// A `u64` as an index: never truncated on the targets of Metal, whose pointers have 64 bits.
#[inline]
fn wide(value: u64) -> usize {
    usize::try_from(value).unwrap_or(usize::MAX)
}

#[cfg(test)]
mod tests {
    use core::cell::RefCell;
    use core::sync::atomic::AtomicBool;
    use core::time::Duration;
    use std::sync::{Barrier, mpsc};
    use std::time::Instant;

    use super::*;

    /// How long the cell is given back and taken again under the reads.
    const TURNS_FOR: Duration = Duration::from_millis(300);
    /// The cells of a chunk of the small tables of these tests.
    const SMALL_CHUNK: NonZeroUsize = NonZeroUsize::MIN.saturating_add(1);
    /// The cells of a chunk of a table of the default size, as `gpu.objects.table_chunk_slots`
    /// may be.
    const CHUNK: NonZeroUsize = NonZeroUsize::MIN.saturating_add(63);
    /// The threads that create together.
    const CREATORS: usize = 8;
    /// The chunks of the table the creators fill together.
    const RACED_CHUNKS: u32 = 64;
    /// The times the creators fill a table together.
    const RACES: usize = 2_000;

    thread_local! {
        /// What this thread runs before it takes a chunk, set by a test that orders a race.
        static BEFORE_TAKING: RefCell<Option<Box<dyn FnMut()>>> = const { RefCell::new(None) };
    }

    /// Runs the stop set on this thread, if any, before a chunk is taken.
    pub(super) fn before_taking() {
        BEFORE_TAKING.with_borrow_mut(|stop| {
            if let Some(stop) = stop {
                stop();
            }
        });
    }

    /// The chunks of `table` made.
    fn chunks_made(table: &ObjectTable) -> usize {
        table
            .chunks
            .iter()
            .filter(|chunk| chunk.get().is_some())
            .count()
    }

    /// `the_table_makes_its_chunks_on_demand` (`docs/specs/P2-fenetre-carte-graphique-et-affichage/010-carte-graphique/001-gpu-sommaire-et-validation.md` line 9 (b)): one
    /// chunk at the opening; two after a chunk and one more creations; four threads that create
    /// together across the limit of a chunk get distinct ranks; a creation past the last chunk is
    /// refused. Fault seen failing: every chunk made at the opening.
    #[test]
    fn the_table_makes_its_chunks_on_demand() {
        let cells = t3dd_base::saturated_u32(CHUNK.get());
        let table = ObjectTable::new(1, 4 * cells, CHUNK);
        assert_eq!(chunks_made(&table), 1, "at the opening");
        let mut ranks: Vec<u32> = (0..=cells).filter_map(|_| table.reserve()).collect();
        assert_eq!(
            chunks_made(&table),
            2,
            "after a chunk and one more creations"
        );
        let start = Barrier::new(4);
        let raced: Vec<u32> = std::thread::scope(|scope| {
            let creators: Vec<_> = (0..4)
                .map(|_| {
                    scope.spawn(|| {
                        start.wait();
                        (0..cells / 2)
                            .filter_map(|_| table.reserve())
                            .collect::<Vec<_>>()
                    })
                })
                .collect();
            creators
                .into_iter()
                .flat_map(|creator| creator.join().unwrap_or_default())
                .collect()
        });
        ranks.extend(raced);
        ranks.extend(core::iter::from_fn(|| table.reserve()));
        ranks.sort_unstable();
        assert_eq!(ranks, (0..4 * cells).collect::<Vec<_>>(), "each rank once");
        assert_eq!(table.reserve(), None, "past the last chunk");
    }

    /// `a_table_refuses_no_creation_while_a_chunk_is_left` (`docs/specs/P2-fenetre-carte-graphique-et-affichage/010-carte-graphique/001-gpu-sommaire-et-validation.md` line 5), without a
    /// barrier: eight threads fill a table of chunks of two cells together, two thousand times; a
    /// refusal is admitted only once every chunk is taken and at most seven chunks of cells are
    /// left (eight threads − 1); each rank once. Faults seen failing: a creation refused while the
    /// stack filled again and chunks are left; a chunk made whose ranks are never chained.
    #[test]
    fn a_table_refuses_no_creation_while_a_chunk_is_left() {
        let cells = t3dd_base::saturated_u32(SMALL_CHUNK.get());
        let capacity = RACED_CHUNKS * cells;
        let most_left = t3dd_base::saturated_u32(CREATORS - 1) * cells;
        for _ in 0..RACES {
            let table = ObjectTable::new(1, capacity, SMALL_CHUNK);
            let refusals = AtomicU32::new(0);
            let mut ranks: Vec<u32> = std::thread::scope(|scope| {
                let creators: Vec<_> = (0..CREATORS)
                    .map(|_| {
                        scope.spawn(|| {
                            let mut taken = Vec::new();
                            while let Some(rank) = table.reserve() {
                                taken.push(rank);
                            }
                            let all_taken =
                                table.chunks_taken.load(Ordering::Relaxed) == table.chunks.len();
                            assert!(all_taken, "a refusal while a chunk is left");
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
            let taken = t3dd_base::saturated_u32(ranks.len());
            assert!(
                capacity - taken <= most_left,
                "{} cells left at the refusals",
                capacity - taken
            );
            ranks.extend(core::iter::from_fn(|| table.reserve()));
            ranks.sort_unstable();
            assert_eq!(ranks, (0..capacity).collect::<Vec<_>>(), "each rank once");
            assert_eq!(refusals.into_inner(), u32::try_from(CREATORS).unwrap_or(0));
        }
    }

    /// `a_creation_takes_a_chunk_chained_while_it_found_none_left` (`docs/specs/P2-fenetre-carte-graphique-et-affichage/010-carte-graphique/001-gpu-sommaire-et-validation.md` line 5): the race
    /// played in order on a table of two chunks of two cells, the first taken: a creation finds
    /// the free stack empty and stops before taking a chunk; another takes the last chunk and
    /// chains it; the first resumes, finds every chunk taken, reads the free stack again and
    /// takes the cell chained. Fault seen failing: the free stack not read again.
    #[test]
    fn a_creation_takes_a_chunk_chained_while_it_found_none_left() {
        let cells = t3dd_base::saturated_u32(SMALL_CHUNK.get());
        let table = ObjectTable::new(1, 2 * cells, SMALL_CHUNK);
        let first: Vec<u32> = (0..cells).filter_map(|_| table.reserve()).collect();
        assert_eq!(first, [0, 1]);
        let (stopped, on_stop) = mpsc::channel::<()>();
        let (resume, on_resume) = mpsc::channel::<()>();
        let taken = std::thread::scope(|scope| {
            let late = scope.spawn(|| {
                let mut once = Some((stopped, on_resume));
                BEFORE_TAKING.with_borrow_mut(|stop| {
                    *stop = Some(Box::new(move || {
                        if let Some((stopped, on_resume)) = once.take() {
                            let _ = stopped.send(());
                            let _ = on_resume.recv();
                        }
                    }));
                });
                table.reserve()
            });
            assert!(on_stop.recv().is_ok(), "the first creation stops");
            assert_eq!(table.reserve(), Some(2), "the other takes the last chunk");
            assert!(resume.send(()).is_ok());
            late.join().unwrap_or_default()
        });
        assert_eq!(taken, Some(3), "the cell chained since");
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
        let table = ObjectTable::new(1, 1, NonZeroUsize::MIN);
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
