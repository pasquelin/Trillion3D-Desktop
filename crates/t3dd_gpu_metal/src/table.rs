//! The table of the native objects of a device, as the layer names them (`docs/design/gpu.md`
//! §3.12): one cell per slot, its generation, its marks of retirement and of the first step of a
//! release, and the object of the boundary it holds.
//!
//! The boundary keeps its slots to itself: the layer receives a slot of this table, and an
//! encoding finds the slot of the boundary through it, by one indexed read, one comparison of
//! generation and one load of the cell, without a lock and without an allocation. A cell is
//! written off the image only (a creation, a release at the service point).

use core::sync::atomic::{AtomicBool, AtomicU8, AtomicU32, Ordering};
use std::sync::{Arc, Mutex, OnceLock};

use arc_swap::ArcSwapOption;
use crossbeam_queue::SegQueue;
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
    },
    /// A buffer of the upload ring, with the regions the boundary cuts it in.
    Ring {
        /// The ring.
        ring: Arc<bridge::UploadRing>,
        /// The bytes of its buffer and the uses it was made with.
        shape: BufferShape,
    },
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
            Self::Ring { ring, .. } => Some(ring.slot()),
            Self::Heap { .. } => None,
        }
    }

    /// Whether its release goes in two calls, the first writing the neutral value into its case.
    pub(crate) fn two_steps(&self) -> bool {
        matches!(self, Self::View { .. })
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
}

/// Fixed (structure): the cells of a chunk of the table, made together the first time a creation
/// takes one of them, so that a table pays at its opening and at its end for the chunks it used,
/// never for its capacity.
const CHUNK_CELLS: u32 = 256;

/// The table of the native objects of one device.
#[derive(Debug)]
pub(crate) struct ObjectTable {
    /// The tag of the device the slots carry.
    device: u32,
    /// The cells it may hold.
    capacity: u32,
    /// Its chunks, each made by the first creation that takes one of its cells.
    chunks: Box<[OnceLock<Box<[ObjectCell]>>]>,
    /// The cells never taken yet start at this rank.
    unused: AtomicU32,
    /// The cells given back, taken first by a creation.
    free: SegQueue<u32>,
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
    /// A table of `capacity` cells for the device tagged `device`, none made yet. Off the image.
    pub(crate) fn new(device: u32, capacity: u32) -> Self {
        Self {
            device,
            capacity,
            chunks: (0..capacity.div_ceil(CHUNK_CELLS))
                .map(|_| OnceLock::new())
                .collect(),
            unused: AtomicU32::new(0),
            free: SegQueue::new(),
        }
    }

    /// The cell `rank`, if its chunk was made: two indexed reads.
    #[inline]
    fn at(&self, rank: u32) -> Option<&ObjectCell> {
        self.chunks
            .get(widen(rank / CHUNK_CELLS))?
            .get()?
            .get(widen(rank % CHUNK_CELLS))
    }

    /// Takes a free cell for an object about to be made: its rank, or `None` when no cell is
    /// free, which the caller says by the table of the kind it makes. Off the image.
    pub(crate) fn reserve(&self) -> Option<u32> {
        if let Some(rank) = self.free.pop() {
            return Some(rank);
        }
        self.unused
            .try_update(Ordering::AcqRel, Ordering::Acquire, |next| {
                (next < self.capacity).then_some(next + 1)
            })
            .ok()
    }

    /// Gives back the cell `rank` taken by [`Self::reserve`] for an object the boundary refused.
    pub(crate) fn unreserve(&self, rank: u32) {
        self.free.push(rank);
    }

    /// Puts `object` into the cell `rank` taken by [`Self::reserve`]: its slot.
    pub(crate) fn fill(&self, rank: u32, object: Native) -> NativeSlot {
        let chunk = self.chunks.get(widen(rank / CHUNK_CELLS)).map(|chunk| {
            chunk.get_or_init(|| {
                (0..CHUNK_CELLS)
                    .map(|_| ObjectCell {
                        generation: AtomicU32::new(1),
                        retiring: AtomicU8::new(LIVE),
                        stepped: AtomicBool::new(false),
                        object: ArcSwapOption::empty(),
                    })
                    .collect()
            })
        });
        let cell = chunk.and_then(|chunk| chunk.get(widen(rank % CHUNK_CELLS)));
        let generation = cell.map_or(0, |cell| {
            cell.retiring.store(LIVE, Ordering::Relaxed);
            cell.stepped.store(false, Ordering::Relaxed);
            cell.object.store(Some(Arc::new(object)));
            // `Acquire`: read after the cell was given back by the release that moved it on.
            cell.generation.load(Ordering::Acquire)
        });
        NativeSlot::new(rank, generation, self.device)
    }

    /// The object of `slot`: one indexed read, one load of the cell between two comparisons of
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
        self.free.push(slot.rank());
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

#[cfg(test)]
mod tests {
    use core::sync::atomic::AtomicBool;
    use core::time::Duration;
    use std::time::Instant;

    use super::*;

    /// How long the cell is given back and taken again under the reads.
    const TURNS_FOR: Duration = Duration::from_millis(300);

    /// An object that names nothing of the boundary.
    fn heap() -> Native {
        Native::Heap {
            creator: Mutex::new(None),
        }
    }

    #[test]
    fn a_cell_taken_again_is_never_read_as_its_old_slot() {
        let table = ObjectTable::new(1, 1);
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
