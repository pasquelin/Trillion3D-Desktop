//! The facts of each buffer and texture as its creation writes them for the verifier
//! (`docs/design/gpu.md` amendment 79 line 3): its levels and layers, its heap and its range
//! when placed, read by the verifier at its first sight of the object without the lock of the
//! table of the objects, by a sequence of its generation.

use core::sync::atomic::{AtomicU32, AtomicU64, Ordering, fence};

use atomic_refcell::AtomicRefCell;

use t3dd_base::RawHandle;

use crate::memory::kinds::DeviceObject;
use crate::model::error::GpuError;
use crate::retire::Backing;

/// The facts of an object, as the verifier reads them.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(crate) struct Facts {
    /// Its levels and its layers; one each for a buffer.
    pub(crate) mips: u32,
    pub(crate) layers: u32,
    /// Its heap, by rank, its offset and its bytes, when placed.
    pub(crate) placed: Option<(u32, u64, u64)>,
}

impl Facts {
    /// The facts of no object.
    pub(crate) const NONE: Self = Self {
        mips: 0,
        layers: 0,
        placed: None,
    };

    /// Where the making `made` placed its resource: its heap, by rank, and its offset; `None`
    /// for a resource of its own allocation or refused.
    pub(crate) fn placement_of<N>(
        made: &Result<(N, Backing, u64), GpuError>,
    ) -> Option<(u32, u64)> {
        match made {
            Ok((_, Backing::Placed { heap, offset }, _)) => Some((heap.raw().index(), *offset)),
            _ => None,
        }
    }

    /// The facts of a resource of `mips` levels and `layers` layers at `placement`
    /// (`placement_of`): placed, its range of the bytes `bytes` reads, what it takes in the
    /// heap; else none, `bytes` not read.
    pub(crate) fn of(
        placement: Option<(u32, u64)>,
        bytes: impl FnOnce() -> u64,
        (mips, layers): (u32, u32),
    ) -> Self {
        Self {
            mips,
            layers,
            placed: placement.map(|(heap, offset)| (heap, offset, bytes())),
        }
    }
}

/// The facts of the occupant of one slot of a table of objects.
#[derive(Debug, Default)]
struct Birth {
    /// The generation of its occupant, written last; 0 while its facts are written.
    generation: AtomicU32,
    /// Its levels (low half) and its layers (high half).
    shape: AtomicU64,
    /// Its heap, its rank plus one; 0 when not placed.
    heap: AtomicU32,
    offset: AtomicU64,
    bytes: AtomicU64,
}

/// The facts of the buffers and of the textures of a device, one per slot of their tables.
#[derive(Debug)]
struct Tables {
    buffers: Box<[Birth]>,
    textures: Box<[Birth]>,
}

impl Tables {
    /// The tables of `buffers` and `textures` slots.
    fn of(buffers: usize, textures: usize) -> Self {
        let slots =
            |count: usize| -> Box<[Birth]> { (0..count).map(|_| Birth::default()).collect() };
        Self {
            buffers: slots(buffers),
            textures: slots(textures),
        }
    }

    /// The slot of `object` and its generation; `None` for neither a buffer nor a texture.
    fn slot_of(&self, object: DeviceObject) -> Option<(&Birth, u32)> {
        let (texture, raw) = buffer_or_texture(object)?;
        let table = if texture {
            &self.textures
        } else {
            &self.buffers
        };
        let birth = table.get(usize::try_from(raw.index()).ok()?)?;
        Some((birth, raw.generation().get()))
    }
}

/// The facts of the objects of a device, reserved while the verifier tracks (nothing
/// otherwise): reserved and given back at a service point, read and written by shared borrows,
/// each a few atomics.
#[derive(Debug)]
pub(crate) struct Births {
    tables: AtomicRefCell<Tables>,
}

impl Births {
    /// The facts of `buffers` buffers and `textures` textures: none for a verifier that does not
    /// track, which reserves none.
    pub(crate) fn new(buffers: usize, textures: usize) -> Self {
        Self {
            tables: AtomicRefCell::new(Tables::of(buffers, textures)),
        }
    }

    /// Reserves the facts of `buffers` buffers and `textures` textures in place of those held,
    /// none given back by zeros: at a service point, off the frame. `false` while a creation or
    /// a judgement reads them: nothing changed, the service point asks again. The facts held
    /// before are forgotten: an object made before is unknown.
    pub(crate) fn reserve(&self, buffers: usize, textures: usize) -> bool {
        let Ok(mut tables) = self.tables.try_borrow_mut() else {
            return false;
        };
        *tables = Tables::of(buffers, textures);
        true
    }

    /// Writes the facts of `object`, just made: called by the thread that made it, whose slot
    /// is its alone since it took it from the stock of ranks. Nothing when nothing is reserved,
    /// or while a service point changes the reservation (the object is then unknown): `facts`
    /// read only when they are kept.
    pub(crate) fn write(&self, object: DeviceObject, facts: impl FnOnce() -> Facts) {
        let Ok(tables) = self.tables.try_borrow() else {
            return;
        };
        let Some((birth, generation)) = tables.slot_of(object) else {
            return;
        };
        let facts = facts();
        // The sequence opened: a reader that reads the facts below reads 0 again after them.
        birth.generation.store(0, Ordering::Relaxed);
        // Release: the stores below come after the store of 0 for whoever sees one of them.
        fence(Ordering::Release);
        birth.shape.store(
            t3dd_base::word_of_halves(facts.mips, facts.layers),
            Ordering::Relaxed,
        );
        let (heap, offset, bytes) = facts.placed.map_or((0, 0, 0), |(heap, offset, bytes)| {
            (heap.saturating_add(1), offset, bytes)
        });
        birth.heap.store(heap, Ordering::Relaxed);
        birth.offset.store(offset, Ordering::Relaxed);
        birth.bytes.store(bytes, Ordering::Relaxed);
        // Release: whoever reads this generation (acquire) reads the facts above.
        birth.generation.store(generation, Ordering::Release);
    }

    /// The facts of `object`, when its slot holds them for its generation: `None` when its
    /// slot was taken again (the object gone), or written while read, or never written.
    pub(crate) fn read(&self, object: DeviceObject) -> Option<Facts> {
        let tables = self.tables.try_borrow().ok()?;
        let (birth, generation) = tables.slot_of(object)?;
        // Acquire: the facts written before this generation are seen below.
        if birth.generation.load(Ordering::Acquire) != generation {
            return None;
        }
        let shape = birth.shape.load(Ordering::Relaxed);
        let heap = birth.heap.load(Ordering::Relaxed);
        let offset = birth.offset.load(Ordering::Relaxed);
        let bytes = birth.bytes.load(Ordering::Relaxed);
        // Acquire: a writer whose facts were read above wrote its 0 before them, which the
        // load below sees.
        fence(Ordering::Acquire);
        if birth.generation.load(Ordering::Relaxed) != generation {
            return None;
        }
        Some(Facts {
            mips: t3dd_base::low_half(shape),
            layers: t3dd_base::high_half(shape),
            placed: heap.checked_sub(1).map(|heap| (heap, offset, bytes)),
        })
    }
}

/// Whether `object` is a texture, and its handle; `None` for neither a buffer nor a texture.
pub(crate) fn buffer_or_texture(object: DeviceObject) -> Option<(bool, RawHandle)> {
    match object {
        DeviceObject::Buffer(id) => Some((false, id.raw())),
        DeviceObject::Texture(id) => Some((true, id.raw())),
        DeviceObject::Heap(_) | DeviceObject::View(_) | DeviceObject::Sampler(_) => None,
    }
}
