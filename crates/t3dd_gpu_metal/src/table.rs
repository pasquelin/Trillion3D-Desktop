//! The table of the native objects of a device, as the layer names them (`docs/design/gpu.md`
//! §3.12): one cell per slot, its generation, its marks of retirement and of the first step of a
//! release, and the object of the boundary it holds.
//!
//! The boundary keeps its slots to itself: the layer receives a slot of this table, and an
//! encoding finds the slot of the boundary through it, by one indexed read, one comparison of
//! generation and one load of the cell, without a lock and without an allocation. A cell is
//! written off the image only (a creation, a release at the service point).

use core::sync::atomic::{AtomicBool, AtomicU32, Ordering};
use std::sync::{Arc, OnceLock};

use arc_swap::ArcSwapOption;
use crossbeam_queue::{ArrayQueue, SegQueue};
use t3dd_gpu::{GpuError, NativeSlot, TextureFormat};
use t3dd_metal_bridge as bridge;

/// What a cell of the table holds.
#[derive(Debug)]
pub(crate) enum Native {
    /// A buffer.
    Buffer {
        /// Its slot in the boundary.
        slot: bridge::NativeSlot,
    },
    /// A 2D texture of one level, one layer and one sample.
    Texture {
        /// Its slot in the boundary.
        slot: bridge::NativeSlot,
        /// Its width and its height, in texels.
        extent: [u32; 2],
        /// Its format.
        format: TextureFormat,
    },
    /// A view written into a case of the table of resources.
    View {
        /// Its slot in the boundary.
        slot: bridge::NativeSlot,
    },
    /// A placement heap: its one placer, taken and given back by possession (it is not `Sync`).
    Heap {
        /// The placer, absent while a placement or the release holds it.
        creator: Box<ArrayQueue<bridge::HeapCreator>>,
    },
    /// A buffer of the upload ring, with the regions the boundary cuts it in.
    Ring {
        /// The ring.
        ring: Arc<bridge::UploadRing>,
    },
}

impl Native {
    /// The slot of the boundary that a retirement or a release names; `None` for a heap, which
    /// the service point gives back through its placer.
    pub(crate) fn bridge_slot(&self) -> Option<bridge::NativeSlot> {
        match self {
            Self::Buffer { slot } | Self::Texture { slot, .. } | Self::View { slot } => Some(*slot),
            Self::Ring { ring } => Some(ring.slot()),
            Self::Heap { .. } => None,
        }
    }

    /// Whether its release goes in two calls, the first writing the neutral value into its case.
    fn two_steps(&self) -> bool {
        matches!(self, Self::View { .. })
    }
}

/// One cell of the table.
#[derive(Debug)]
struct ObjectCell {
    /// The live generation of the slot; it moves on when the object is given back.
    generation: AtomicU32,
    /// Set by the retirement, cleared by the release that gives the object back.
    retiring: AtomicBool,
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

    /// Takes a free cell for an object about to be made: its rank. Off the image.
    ///
    /// # Errors
    ///
    /// `gpu.table_full` when no cell is free.
    pub(crate) fn reserve(&self) -> Result<u32, GpuError> {
        if let Some(rank) = self.free.pop() {
            return Ok(rank);
        }
        let full = GpuError::TableFull {
            table: "native objects",
            capacity: self.capacity,
            setting: "gpu.objects.max_buffers",
        };
        self.unused
            .try_update(Ordering::AcqRel, Ordering::Acquire, |next| {
                (next < self.capacity).then_some(next + 1)
            })
            .map_err(|_| full)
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
                        retiring: AtomicBool::new(false),
                        stepped: AtomicBool::new(false),
                        object: ArcSwapOption::empty(),
                    })
                    .collect()
            })
        });
        let cell = chunk.and_then(|chunk| chunk.get(widen(rank % CHUNK_CELLS)));
        let generation = cell.map_or(0, |cell| {
            cell.retiring.store(false, Ordering::Relaxed);
            cell.stepped.store(false, Ordering::Relaxed);
            cell.object.store(Some(Arc::new(object)));
            // `Acquire`: read after the cell was given back by the release that moved it on.
            cell.generation.load(Ordering::Acquire)
        });
        NativeSlot::new(rank, generation, self.device)
    }

    /// The object of `slot`: one indexed read, one comparison, one load of the cell.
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
        if object.is_none() {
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

    /// Marks `slot` retiring: refused for a slot already retiring (`gpu.already_retiring`).
    pub(crate) fn mark_retiring(&self, slot: NativeSlot) -> Result<(), GpuError> {
        let cell = self.cell(slot)?;
        if cell.retiring.swap(true, Ordering::AcqRel) {
            return Err(GpuError::AlreadyRetiring);
        }
        Ok(())
    }

    /// Takes the mark of retirement off `slot`, after a retirement the boundary refused.
    pub(crate) fn unmark_retiring(&self, slot: NativeSlot) {
        if let Ok(cell) = self.cell(slot) {
            cell.retiring.store(false, Ordering::Release);
        }
    }

    /// Whether `slot` is retiring.
    pub(crate) fn is_retiring(&self, slot: NativeSlot) -> bool {
        self.cell(slot)
            .is_ok_and(|cell| cell.retiring.load(Ordering::Acquire))
    }

    /// Notes that the first step of the release of `slot` was made: whether this call noted it.
    pub(crate) fn note_first_step(&self, slot: NativeSlot) -> bool {
        self.cell(slot)
            .is_ok_and(|cell| !cell.stepped.swap(true, Ordering::AcqRel))
    }

    /// Whether the object of `slot` is released in two calls.
    pub(crate) fn two_steps(&self, slot: NativeSlot) -> bool {
        matches!(self.find(slot), Found::Live(native) if native.as_deref().is_some_and(Native::two_steps))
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
        cell.retiring.store(false, Ordering::Relaxed);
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
