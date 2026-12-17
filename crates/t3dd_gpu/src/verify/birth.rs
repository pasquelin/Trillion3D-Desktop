//! The facts of each buffer and texture as its creation writes them for the verifier
//! (`docs/design/gpu.md` amendment 79 line 3): its levels and layers, its heap and its range
//! when placed, read by the verifier at its first sight of the object without the lock of the
//! table of the objects, by a sequence of its generation.

use core::sync::atomic::{AtomicU64, Ordering, fence};

use atomic_refcell::AtomicRefCell;

use t3dd_alloc::{ZeroedRefused, zeroed_atomics_u64};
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

/// Fixed (structure): the words of the facts of the occupant of one slot of a table of objects,
/// by their rank: the generation of its occupant, written last, 0 while its facts are written
/// ([`GENERATION`]); its levels in the low half and its layers in the high half ([`SHAPE`]); its
/// heap, its rank plus one, 0 when not placed ([`HEAP`]); its offset ([`OFFSET`]) and its bytes
/// ([`BYTES`]).
const BIRTH_WORDS: usize = 5;
const GENERATION: usize = 0;
const SHAPE: usize = 1;
const HEAP: usize = 2;
const OFFSET: usize = 3;
const BYTES: usize = 4;

/// The facts of the buffers and of the textures of a device, [`BIRTH_WORDS`] words per slot of
/// their tables, asked of the allocator at zero (a slot of generation 0 holds nothing): a page is
/// given once a slot of it is written, so that their reservation follows nothing of the capacity
/// (`docs/design/gpu.md` amendment 20 line 9 (b)).
#[derive(Debug)]
struct Tables {
    buffers: Box<[AtomicU64]>,
    textures: Box<[AtomicU64]>,
}

impl Tables {
    /// The tables of `buffers` and `textures` slots.
    fn of(buffers: usize, textures: usize) -> Result<Self, GpuError> {
        let words = |count: usize| {
            zeroed_atomics_u64(count.saturating_mul(BIRTH_WORDS)).map_err(
                |refused: ZeroedRefused| GpuError::ProcessorMemoryRefused {
                    what: "the facts of the objects the strict verifier reads",
                    bytes: refused.bytes,
                },
            )
        };
        Ok(Self {
            buffers: words(buffers)?,
            textures: words(textures)?,
        })
    }

    /// The words of the slot of `object` and its generation; `None` for neither a buffer nor a
    /// texture.
    fn slot_of(&self, object: DeviceObject) -> Option<(&[AtomicU64; BIRTH_WORDS], u32)> {
        let (texture, raw) = buffer_or_texture(object)?;
        let table = if texture {
            &self.textures
        } else {
            &self.buffers
        };
        let first = usize::try_from(raw.index())
            .ok()?
            .checked_mul(BIRTH_WORDS)?;
        let birth = table
            .get(first..first.checked_add(BIRTH_WORDS)?)?
            .try_into()
            .ok()?;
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
    ///
    /// # Errors
    ///
    /// `gpu.processor_memory_refused` when the allocator refuses their memory.
    pub(crate) fn new(buffers: usize, textures: usize) -> Result<Self, GpuError> {
        Ok(Self {
            tables: AtomicRefCell::new(Tables::of(buffers, textures)?),
        })
    }

    /// Reserves the facts of `buffers` buffers and `textures` textures in place of those held,
    /// none given back by zeros: at a service point, off the frame. `Ok(false)` while a creation
    /// or a judgement reads them: nothing changed, the service point asks again. The facts held
    /// before are forgotten: an object made before is unknown.
    ///
    /// # Errors
    ///
    /// `gpu.processor_memory_refused` when the allocator refuses their memory: nothing changed.
    pub(crate) fn reserve(&self, buffers: usize, textures: usize) -> Result<bool, GpuError> {
        let Ok(mut tables) = self.tables.try_borrow_mut() else {
            return Ok(false);
        };
        *tables = Tables::of(buffers, textures)?;
        Ok(true)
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
        birth[GENERATION].store(0, Ordering::Relaxed);
        // Release: the stores below come after the store of 0 for whoever sees one of them.
        fence(Ordering::Release);
        birth[SHAPE].store(
            t3dd_base::word_of_halves(facts.mips, facts.layers),
            Ordering::Relaxed,
        );
        let (heap, offset, bytes) = facts.placed.map_or((0, 0, 0), |(heap, offset, bytes)| {
            (heap.saturating_add(1), offset, bytes)
        });
        birth[HEAP].store(u64::from(heap), Ordering::Relaxed);
        birth[OFFSET].store(offset, Ordering::Relaxed);
        birth[BYTES].store(bytes, Ordering::Relaxed);
        // Release: whoever reads this generation (acquire) reads the facts above.
        birth[GENERATION].store(u64::from(generation), Ordering::Release);
    }

    /// The facts of `object`, when its slot holds them for its generation: `None` when its
    /// slot was taken again (the object gone), or written while read, or never written.
    pub(crate) fn read(&self, object: DeviceObject) -> Option<Facts> {
        let tables = self.tables.try_borrow().ok()?;
        let (birth, generation) = tables.slot_of(object)?;
        let generation = u64::from(generation);
        // Acquire: the facts written before this generation are seen below.
        if birth[GENERATION].load(Ordering::Acquire) != generation {
            return None;
        }
        let shape = birth[SHAPE].load(Ordering::Relaxed);
        let heap = u32::try_from(birth[HEAP].load(Ordering::Relaxed)).ok()?;
        let offset = birth[OFFSET].load(Ordering::Relaxed);
        let bytes = birth[BYTES].load(Ordering::Relaxed);
        // Acquire: a writer whose facts were read above wrote its 0 before them, which the
        // load below sees.
        fence(Ordering::Acquire);
        if birth[GENERATION].load(Ordering::Relaxed) != generation {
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
