//! The proof of the reference backend: its table of native objects, its counters, and the
//! rule of its releases. It has no batch open yet, so a release waits only on the counters: an
//! object retired is released once every native queue reached the value it had submitted when
//! the object was marked, and once no other object names it. A view and a sampler are
//! released in two calls: the first writes the neutral value into the case and reads the
//! counters again, the next one, once they are reached, destroys the object.
//!
//! Every slot is a few atomics asked of the allocator at zero at the opening, never written
//! there: a word at zero is a free slot of generation 1 (the word holds the generation less
//! one), and a case at zero holds the neutral texture (a case holds its value inverted). Its
//! ranks come from a stock that writes nothing at its making; a slot whose generation reached
//! its end is never given back. Nothing allocates afterwards and no lock is taken.

use core::num::NonZeroU32;
use core::sync::atomic::{AtomicU32, AtomicU64, Ordering};

use t3dd_alloc::{ZeroedRefused, zeroed_atomics_u32, zeroed_atomics_u64};
use t3dd_collections::RankStock;

use crate::backend::objects::{
    CreateRequest, Footprint, MemoryReading, NativePlacement, NativeQueue, NativeSlot,
    NativeTableReading, NativeWait, NotYet, Released, ResourceDesc,
};
use crate::binding::ViewResource;
use crate::memory::kinds::{BufferUsage, MemoryKind, TextureUsage};
use crate::model::error::GpuError;
use crate::model::handles::{BindIndex, SamplerIndex};
use crate::retire::widen;
use crate::settings::memory::ObjectSizes;

/// Fixed (structure): where the state of a slot starts in its word, after the generation.
const STATE_SHIFT: u32 = 32;
/// Fixed (structure): where the kind of a slot starts in its word.
const KIND_SHIFT: u32 = 40;
/// Fixed (structure): where the kind of memory of a slot starts in its word.
const MEMORY_SHIFT: u32 = 48;
/// Fixed (structure): the mask of a field of a byte of a word.
const BYTE_MASK: u64 = 0xff;

/// Fixed (format): the case that holds the neutral texture: every case of the table at the
/// opening, and the case of a texture view once released.
const NEUTRAL_TEXTURE_CASE: u64 = u64::MAX;
/// Fixed (format): the case that holds the address of the neutral buffer: the case of a
/// buffer view once released.
const NEUTRAL_BUFFER_CASE: u64 = u64::MAX - 1;

/// The state of a slot.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
enum SlotState {
    Free,
    Live,
    /// Retiring, its counters being read.
    Marking,
    /// Retiring, its counters read.
    Retiring,
    /// A view or a sampler whose case holds the neutral value, its counters read again.
    Nulled,
}

t3dd_base::define_choice_table!(pub(crate) SlotState {
    Free,
    Live,
    Marking,
    Retiring,
    Nulled
} read wide);

/// What a slot names in the table of a device.
#[derive(Clone, Copy, Debug)]
enum Found {
    /// Of this device and of its generation, not free: its rank and its word.
    Here(usize, Word),
    /// Of another device: never read here.
    OtherDevice,
    /// Of this device and of another generation, or free: released already.
    Gone,
}

/// The kind of a native object.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
enum NativeKind {
    Heap,
    Buffer,
    Texture,
    BufferView,
    TextureView,
    Sampler,
    /// A pipeline: its bytes are those of its artifacts, what the reference holds in place of a
    /// binary of the driver; no memory of the budget.
    Pipeline,
}

t3dd_base::define_choice_table!(pub(crate) NativeKind {
    Heap,
    Buffer,
    Texture,
    BufferView,
    TextureView,
    Sampler,
    Pipeline
} read wide);

impl NativeKind {
    const fn has_case(self) -> bool {
        matches!(self, Self::BufferView | Self::TextureView | Self::Sampler)
    }

    /// Whether an object of this kind holds memory: a heap, a buffer or a texture.
    const fn holds_memory(self) -> bool {
        matches!(self, Self::Heap | Self::Buffer | Self::Texture)
    }
}

/// The word of a slot: generation, state, kind and kind of memory.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
struct Word {
    generation: u32,
    state: SlotState,
    kind: NativeKind,
    memory: MemoryKind,
}

impl Word {
    /// The word, its generation held less one: a word at zero is a free slot of generation 1.
    fn pack(self) -> u64 {
        u64::from(self.generation.wrapping_sub(1))
            | self.state.wide_word() << STATE_SHIFT
            | self.kind.wide_word() << KIND_SHIFT
            | self.memory.wide_word() << MEMORY_SHIFT
    }

    /// The word `pack` wrote. `pack` is the one writer of these words and puts the rank of a
    /// variant in each byte: a byte no variant has is a broken invariant, which stops here
    /// rather than read as a variant (a live case read free would be given back twice).
    fn unpack(word: u64) -> Self {
        let byte = |shift: u32| (word >> shift) & BYTE_MASK;
        let (Some(state), Some(kind), Some(memory)) = (
            SlotState::from_wide_word(byte(STATE_SHIFT)),
            NativeKind::from_wide_word(byte(KIND_SHIFT)),
            MemoryKind::from_wide_word(byte(MEMORY_SHIFT)),
        ) else {
            panic!("a word of a case is written by `pack` alone, a rank in each byte: {word:#x}");
        };
        Self {
            generation: t3dd_base::low_half(word).wrapping_add(1),
            state,
            kind,
            memory,
        }
    }
}

/// What a case of a table of the reference backend holds.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum CaseContent {
    /// The neutral texture: a case never served, or the case of a texture view (or of a
    /// sampler) released.
    NeutralTexture,
    /// The address of the neutral buffer: the case of a buffer view released.
    NeutralBuffer,
    /// A view, or a sampler: the rank and the generation of its native object.
    Object {
        /// Its rank.
        rank: u32,
        /// Its generation.
        generation: u32,
    },
}

/// Fixed (structure): the buffers of the upload ring of a device: its own, and the one a
/// change of its size makes while the first still lives.
const UPLOAD_RING_BUFFERS: u32 = 2;

/// The table of native objects of a device of the reference backend, its counters and its
/// cases.
pub(super) struct ReferenceObjects {
    device: u32,
    queues: usize,
    submitted: Box<[AtomicU64]>,
    completed: Box<[AtomicU64]>,
    words: Box<[AtomicU64]>,
    bytes: Box<[AtomicU64]>,
    usage: Box<[AtomicU32]>,
    dependants: Box<[AtomicU32]>,
    /// The rank + 1 of the object each slot names, 0 for none.
    names: Box<[AtomicU32]>,
    /// The case of each view and sampler.
    cases: Box<[AtomicU32]>,
    /// Per slot, the value each native queue had submitted when it was marked or nulled.
    snapshots: Box<[AtomicU64]>,
    /// Which slots are free.
    ranks: RankStock,
    /// The cases of the resource table, each holding its value inverted: a case at zero holds
    /// the neutral texture.
    resource_cases: Box<[AtomicU64]>,
    /// The cases of the sampler table, inverted alike.
    sampler_cases: Box<[AtomicU64]>,
    neutral_buffer_bytes: u32,
    budget: AtomicU64,
    used: AtomicU64,
    /// The slots whose generation reached its end, never given back: `spent_slots` of
    /// `native_table`.
    spent: AtomicU64,
}

impl core::fmt::Debug for ReferenceObjects {
    fn fmt(&self, f: &mut core::fmt::Formatter<'_>) -> core::fmt::Result {
        f.debug_struct("ReferenceObjects")
            .field("device", &self.device)
            .field("queues", &self.queues)
            .field("slots", &self.words.len())
            .finish_non_exhaustive()
    }
}

/// The refusal of the memory of the table, said as the layer says it.
fn refused(refused: ZeroedRefused) -> GpuError {
    GpuError::ProcessorMemoryRefused {
        what: "the table of the native objects of the reference backend",
        bytes: refused.bytes,
    }
}

/// A slice of `count` atomics at zero, asked of the allocator at zero.
fn atomics(count: usize) -> Result<Box<[AtomicU64]>, GpuError> {
    zeroed_atomics_u64(count).map_err(refused)
}

/// A slice of `count` 32-bit atomics at zero, asked of the allocator at zero.
fn atomics32(count: usize) -> Result<Box<[AtomicU32]>, GpuError> {
    zeroed_atomics_u32(count).map_err(refused)
}

/// What a case stores for `value`: its inverse, so that a case at zero holds the neutral
/// texture.
const fn stored(value: u64) -> u64 {
    !value
}

impl ReferenceObjects {
    /// The table of device `device`, of `queues` native queues, sized by `sizes` and by
    /// `max_rings` rings of reading back, its budget `budget`: every slot and every case asked
    /// of the allocator at zero, nothing written that follows the capacity.
    ///
    /// # Errors
    ///
    /// `gpu.processor_memory_refused` when the allocator refuses an array.
    pub(super) fn new(
        device: u32,
        queues: u32,
        sizes: &ObjectSizes,
        max_rings: NonZeroU32,
        budget: u64,
    ) -> Result<Self, GpuError> {
        // One slot per object every table of the layer holds, the pipelines included, and those
        // no table counts: the buffers of the upload ring and the rings of reading back. A table
        // of the layer is full before this one.
        let capacity = [
            sizes.max_buffers,
            sizes.max_textures,
            sizes.max_heaps,
            sizes.resource_slots,
            sizes.sampler_slots,
            sizes.max_pipelines,
            UPLOAD_RING_BUFFERS,
            max_rings.get(),
        ]
        .into_iter()
        .fold(0_u32, u32::saturating_add);
        let slots = widen(capacity);
        let queues = widen(queues).max(1);
        Ok(Self {
            device,
            queues,
            submitted: atomics(queues)?,
            completed: atomics(queues)?,
            words: atomics(slots)?,
            bytes: atomics(slots)?,
            usage: atomics32(slots)?,
            dependants: atomics32(slots)?,
            names: atomics32(slots)?,
            cases: atomics32(slots)?,
            snapshots: atomics(slots.saturating_mul(queues))?,
            ranks: RankStock::new(capacity).map_err(refused)?,
            resource_cases: atomics(widen(sizes.resource_slots))?,
            sampler_cases: atomics(widen(sizes.sampler_slots))?,
            neutral_buffer_bytes: sizes.neutral_buffer_bytes,
            budget: AtomicU64::new(budget),
            used: AtomicU64::new(0),
            spent: AtomicU64::new(0),
        })
    }

    /// The slots ever taken once: a slot never taken costs nothing.
    #[cfg(test)]
    pub(super) fn fresh_taken(&self) -> u32 {
        self.ranks.fresh_taken()
    }

    /// Its slots: the ranks the shapes and the contents of the execution count too.
    pub(super) fn capacity(&self) -> u32 {
        t3dd_base::saturated_u32(self.words.len())
    }

    /// What `slot` names in this table: its rank and its word when it is of this device and
    /// of its generation; another device's; or gone.
    fn find(&self, slot: NativeSlot) -> Found {
        if slot.device() != self.device {
            return Found::OtherDevice;
        }
        let rank = widen(slot.rank());
        let Some(cell) = self.words.get(rank) else {
            return Found::Gone;
        };
        let word = Word::unpack(cell.load(Ordering::SeqCst));
        if word.generation == slot.generation() && word.state != SlotState::Free {
            Found::Here(rank, word)
        } else {
            Found::Gone
        }
    }

    /// The live object `slot` and its word, or `gpu.wrong_device` for an object of another
    /// device, `gpu.stale_handle` for one of another generation.
    fn live(&self, slot: NativeSlot, object: &'static str) -> Result<(usize, Word), GpuError> {
        match self.find(slot) {
            Found::Here(rank, word) if word.state == SlotState::Live => Ok((rank, word)),
            Found::Here(..) => Err(GpuError::UseAfterDestroy { object }),
            Found::OtherDevice => Err(GpuError::WrongDevice { object }),
            Found::Gone => Err(GpuError::StaleHandle { object }),
        }
    }

    /// Takes a free slot for an object of `kind` in `memory`, of `bytes`, of `usage`, naming
    /// `names`, in the case `case` for a view or a sampler, and publishes it live.
    fn take(
        &self,
        kind: NativeKind,
        memory: MemoryKind,
        bytes: u64,
        usage: u32,
        names: Option<usize>,
        case: u32,
    ) -> Result<NativeSlot, GpuError> {
        let Some(rank) = self.ranks.take() else {
            // Never reached through the layer, whose tables are full first.
            return Err(GpuError::TableFull {
                table: "native objects of the reference backend",
                capacity: t3dd_base::saturated_u32(self.words.len()),
                setting: "gpu.objects.*",
            });
        };
        let index = widen(rank);
        let generation = Word::unpack(self.words[index].load(Ordering::SeqCst)).generation;
        self.bytes[index].store(bytes, Ordering::Relaxed);
        self.usage[index].store(usage, Ordering::Relaxed);
        self.dependants[index].store(0, Ordering::Relaxed);
        let named = names.map_or(0, |named| {
            self.dependants[named].fetch_add(1, Ordering::SeqCst);
            u32::try_from(named).map_or(0, |named| named + 1)
        });
        self.names[index].store(named, Ordering::Relaxed);
        self.cases[index].store(case, Ordering::Relaxed);
        if names.is_none() && kind.holds_memory() {
            self.used.fetch_add(bytes, Ordering::Relaxed);
        }
        let word = Word {
            generation,
            state: SlotState::Live,
            kind,
            memory,
        };
        self.words[index].store(word.pack(), Ordering::SeqCst);
        Ok(NativeSlot::new(rank, generation, self.device))
    }

    /// The placement `at` checked for a resource of `memory` and `footprint`: a live heap of
    /// this device, of the same kind of memory, the resource inside it at an aligned offset.
    fn placed(
        &self,
        at: NativePlacement,
        memory: MemoryKind,
        footprint: Footprint,
    ) -> Result<usize, GpuError> {
        let (heap, word) = self.live(at.heap, "heap")?;
        if word.kind != NativeKind::Heap || word.memory != memory {
            return Err(GpuError::InvalidDescription {
                reason: "a resource is placed in a heap of its own kind of memory",
            });
        }
        let inside = at
            .offset
            .checked_add(footprint.bytes)
            .is_some_and(|end| end <= self.bytes[heap].load(Ordering::Relaxed));
        if !at.offset.is_multiple_of(footprint.align) || !inside {
            return Err(GpuError::OutOfBounds {
                what: "a placement in its heap",
            });
        }
        Ok(heap)
    }

    /// Makes what `request` asks.
    pub(super) fn create(&self, request: &CreateRequest<'_>) -> Result<NativeSlot, GpuError> {
        match *request {
            CreateRequest::Heap(desc) => {
                if desc.bytes == 0 {
                    return Err(GpuError::InvalidDescription {
                        reason: "a heap has bytes",
                    });
                }
                self.take(NativeKind::Heap, desc.kind, desc.bytes, 0, None, 0)
            }
            CreateRequest::Buffer {
                desc,
                at,
                upload_ring,
            } => {
                let footprint = self.footprint(ResourceDesc::Buffer(desc))?;
                if upload_ring {
                    if desc.kind == MemoryKind::Device || desc.kind == MemoryKind::Readback {
                        return Err(GpuError::InvalidDescription {
                            reason: "an upload ring is of a memory the processor writes",
                        });
                    }
                    if desc.usage.gpu_writes() {
                        return Err(GpuError::UsageMismatch {
                            what: "an upload ring the GPU would write",
                        });
                    }
                }
                let heap = at
                    .map(|at| self.placed(at, desc.kind, footprint))
                    .transpose()?;
                self.take(
                    NativeKind::Buffer,
                    desc.kind,
                    footprint.bytes,
                    desc.usage.bits(),
                    heap,
                    0,
                )
            }
            CreateRequest::Texture { desc, at } => {
                let footprint = self.footprint(ResourceDesc::Texture(desc))?;
                let heap = at
                    .map(|at| self.placed(at, desc.kind, footprint))
                    .transpose()?;
                self.take(
                    NativeKind::Texture,
                    desc.kind,
                    footprint.bytes,
                    desc.usage.bits(),
                    heap,
                    0,
                )
            }
            CreateRequest::View {
                desc,
                resource,
                case,
            } => {
                let (named, word) = self.live(resource, "resource")?;
                let (kind, of_kind, writes) = match desc.resource {
                    ViewResource::Buffer(_) => (
                        NativeKind::BufferView,
                        NativeKind::Buffer,
                        BufferUsage::SHADER_WRITE.bits(),
                    ),
                    ViewResource::Texture(_) => (
                        NativeKind::TextureView,
                        NativeKind::Texture,
                        TextureUsage::SHADER_WRITE.bits(),
                    ),
                };
                if word.kind != of_kind {
                    return Err(GpuError::InvalidDescription {
                        reason: "a view names a resource of its own sort",
                    });
                }
                let usage = self.usage[named].load(Ordering::Relaxed);
                if desc.writable && (usage & writes != writes || word.memory != MemoryKind::Device)
                {
                    return Err(GpuError::UsageMismatch {
                        what: "a view a shader writes through",
                    });
                }
                let cell = self.case(&self.resource_cases, case.0)?;
                self.write_case(cell, case.0, kind, word.memory, Some(named))
            }
            CreateRequest::UploadView {
                ring,
                offset,
                bytes,
                case,
            } => {
                let (named, word) = self.live(ring, "upload ring")?;
                // Its kind and its use: the reference keeps no mark of the ring in its table, a
                // buffer the processor writes and a shader reads.
                let read = BufferUsage::SHADER_READ.bits();
                if word.kind != NativeKind::Buffer
                    || !word.memory.visible_to_processor()
                    || self.usage[named].load(Ordering::Relaxed) & read != read
                {
                    return Err(GpuError::UsageMismatch {
                        what: "a view of a region of a buffer that is not an upload ring",
                    });
                }
                let inside = offset
                    .checked_add(bytes)
                    .is_some_and(|end| end <= self.bytes[named].load(Ordering::Relaxed));
                if bytes == 0 || !inside {
                    return Err(GpuError::OutOfBounds {
                        what: "a view of a region outside its upload ring",
                    });
                }
                let cell = self.case(&self.resource_cases, case.0)?;
                self.write_case(
                    cell,
                    case.0,
                    NativeKind::BufferView,
                    word.memory,
                    Some(named),
                )
            }
            CreateRequest::Sampler { case, .. } => {
                let cell = self.case(&self.sampler_cases, case.0)?;
                self.write_case(cell, case.0, NativeKind::Sampler, MemoryKind::Device, None)
            }
        }
    }

    /// Makes the native object of a pipeline whose artifacts hold `bytes`: retired and released
    /// as every other object, after the counters.
    pub(super) fn create_pipeline(&self, bytes: u64) -> Result<NativeSlot, GpuError> {
        self.take(NativeKind::Pipeline, MemoryKind::Device, bytes, 0, None, 0)
    }

    /// The bytes the pipeline `slot` holds, while it is one of this device and not given back.
    pub(super) fn pipeline_bytes(&self, slot: NativeSlot) -> Option<u64> {
        match self.find(slot) {
            Found::Here(rank, word) if word.kind == NativeKind::Pipeline => {
                Some(self.bytes[rank].load(Ordering::Relaxed))
            }
            _ => None,
        }
    }

    /// The case `index` of `cases`, or `gpu.out_of_bounds`.
    fn case<'c>(&self, cases: &'c [AtomicU64], index: u32) -> Result<&'c AtomicU64, GpuError> {
        cases.get(widen(index)).ok_or(GpuError::OutOfBounds {
            what: "a case of a table",
        })
    }

    /// Makes an object of `kind` and writes it into `cell`, the case `case`, refused when the
    /// case holds an object already.
    fn write_case(
        &self,
        cell: &AtomicU64,
        case: u32,
        kind: NativeKind,
        memory: MemoryKind,
        names: Option<usize>,
    ) -> Result<NativeSlot, GpuError> {
        let held = stored(cell.load(Ordering::SeqCst));
        if held != NEUTRAL_TEXTURE_CASE && held != NEUTRAL_BUFFER_CASE {
            return Err(GpuError::CaseTaken);
        }
        let slot = self.take(kind, memory, 0, 0, names, case)?;
        if cell
            .compare_exchange(
                stored(held),
                stored(case_of(slot)),
                Ordering::SeqCst,
                Ordering::SeqCst,
            )
            .is_err()
        {
            self.give_back(widen(slot.rank()));
            return Err(GpuError::CaseTaken);
        }
        Ok(slot)
    }

    /// Marks `slot` retiring, then reads the values each queue submitted.
    pub(super) fn retire(&self, slot: NativeSlot) -> Result<(), GpuError> {
        const OBJECT: &str = "native object";
        let (rank, word) = match self.find(slot) {
            Found::Here(rank, word) => (rank, word),
            Found::OtherDevice => return Err(GpuError::WrongDevice { object: OBJECT }),
            Found::Gone => return Err(GpuError::StaleHandle { object: OBJECT }),
        };
        if word.state != SlotState::Live {
            return Err(GpuError::AlreadyRetiring);
        }
        let marking = Word {
            state: SlotState::Marking,
            ..word
        };
        if self.words[rank]
            .compare_exchange(
                word.pack(),
                marking.pack(),
                Ordering::SeqCst,
                Ordering::SeqCst,
            )
            .is_err()
        {
            return Err(GpuError::AlreadyRetiring);
        }
        self.read_counters(rank);
        let retiring = Word {
            state: SlotState::Retiring,
            ..word
        };
        self.words[rank].store(retiring.pack(), Ordering::SeqCst);
        Ok(())
    }

    /// Notes, for the slot `rank`, the value each queue submitted now.
    fn read_counters(&self, rank: usize) {
        let base = rank * self.queues;
        for (queue, submitted) in self.submitted.iter().enumerate() {
            self.snapshots[base + queue].store(submitted.load(Ordering::SeqCst), Ordering::SeqCst);
        }
    }

    /// Whether every queue reached the values noted for the slot `rank`.
    fn counters_reached(&self, rank: usize) -> bool {
        let base = rank * self.queues;
        self.completed.iter().enumerate().all(|(queue, completed)| {
            completed.load(Ordering::SeqCst) >= self.snapshots[base + queue].load(Ordering::SeqCst)
        })
    }

    /// Releases `slot` when the counters and its dependants let it: what it did. A slot of
    /// another device is never touched and gives `Released::Gone`, as one of another
    /// generation does; the layer never asks it, its `retire` being refused first.
    pub(super) fn release(&self, slot: NativeSlot) -> Result<Released, NotYet> {
        let Found::Here(rank, word) = self.find(slot) else {
            // Of another device, or of another generation (released already, the rank taken
            // again): nothing to do.
            return Ok(Released::Gone);
        };
        match word.state {
            SlotState::Retiring => {
                if self.dependants[rank].load(Ordering::SeqCst) != 0 || !self.counters_reached(rank)
                {
                    return Err(NotYet);
                }
                if word.kind.has_case() {
                    self.write_neutral(rank, word.kind);
                    self.read_counters(rank);
                    let nulled = Word {
                        state: SlotState::Nulled,
                        ..word
                    };
                    self.words[rank].store(nulled.pack(), Ordering::SeqCst);
                    return Ok(Released::Nulled);
                }
                self.free(rank, word);
                Ok(Released::Gone)
            }
            SlotState::Nulled if self.counters_reached(rank) => {
                self.free(rank, word);
                Ok(Released::Gone)
            }
            SlotState::Nulled | SlotState::Live | SlotState::Marking | SlotState::Free => {
                Err(NotYet)
            }
        }
    }

    /// Writes the neutral value of the sort of `kind` into the case of the slot `rank`.
    fn write_neutral(&self, rank: usize, kind: NativeKind) {
        let (cases, neutral) = match kind {
            NativeKind::BufferView => (&self.resource_cases, NEUTRAL_BUFFER_CASE),
            NativeKind::Sampler => (&self.sampler_cases, NEUTRAL_TEXTURE_CASE),
            _ => (&self.resource_cases, NEUTRAL_TEXTURE_CASE),
        };
        if let Some(cell) = cases.get(widen(self.cases[rank].load(Ordering::Relaxed))) {
            cell.store(stored(neutral), Ordering::SeqCst);
        }
    }

    /// Frees the slot `rank`: what it names loses a dependant, its generation changes; a slot
    /// whose generation reached its end is never given back.
    fn free(&self, rank: usize, word: Word) {
        let named = self.names[rank].load(Ordering::SeqCst);
        if let Some(named) = named.checked_sub(1) {
            self.dependants[widen(named)].fetch_sub(1, Ordering::SeqCst);
        } else if word.kind.holds_memory() {
            self.used
                .fetch_sub(self.bytes[rank].load(Ordering::Relaxed), Ordering::Relaxed);
        }
        let next = word.generation.checked_add(1);
        let freed = Word {
            generation: next.unwrap_or(word.generation),
            state: SlotState::Free,
            ..word
        };
        self.words[rank].store(freed.pack(), Ordering::SeqCst);
        if next.is_some() {
            self.give_back(rank);
        } else {
            // Relaxed: a count shown by `gpu.status`, never a proof; off the image.
            self.spent.fetch_add(1, Ordering::Relaxed);
        }
    }

    /// Its table now: its capacity and its slots spent; it keeps no epochs.
    pub(super) fn native_table(&self) -> NativeTableReading {
        NativeTableReading {
            slots: u64::from(self.capacity()),
            // Relaxed: a count shown, never a proof.
            spent_slots: self.spent.load(Ordering::Relaxed),
            reached_epoch: None,
        }
    }

    /// Gives the rank back to the free slots.
    fn give_back(&self, rank: usize) {
        if let Ok(rank) = u32::try_from(rank) {
            self.ranks.give_back(rank);
        }
    }

    /// The value the GPU reached on `queue`; 0 for a queue the device has not.
    pub(super) fn completed(&self, queue: NativeQueue) -> u64 {
        self.completed
            .get(widen(queue.0))
            .map_or(0, |completed| completed.load(Ordering::Acquire))
    }

    /// What `resource` takes in a heap: what it holds, without alignment of its own.
    pub(super) fn footprint(&self, resource: ResourceDesc<'_>) -> Result<Footprint, GpuError> {
        let bytes = match resource {
            ResourceDesc::Buffer(desc) => desc.bytes,
            ResourceDesc::Heap(desc) => {
                if desc.bytes == 0 {
                    return Err(GpuError::InvalidDescription {
                        reason: "a heap has bytes",
                    });
                }
                desc.bytes
            }
            ResourceDesc::Texture(desc) => {
                if desc.width == 0
                    || desc.height == 0
                    || desc.mips == 0
                    || desc.layers == 0
                    || desc.samples == 0
                {
                    return Err(GpuError::InvalidDescription {
                        reason: "a texture has texels, levels, layers and samples",
                    });
                }
                desc.packed_bytes()
            }
        };
        if bytes == 0 {
            return Err(GpuError::InvalidDescription {
                reason: "a buffer has bytes",
            });
        }
        Ok(Footprint { bytes, align: 1 })
    }

    /// The bytes it made for the heap `heap`, live or retiring.
    ///
    /// # Errors
    ///
    /// `gpu.wrong_device`, `gpu.stale_handle`; `gpu.usage_mismatch` for an object that is not a
    /// heap.
    pub(super) fn heap_bytes(&self, heap: NativeSlot) -> Result<u64, GpuError> {
        const OBJECT: &str = "heap";
        match self.find(heap) {
            Found::Here(rank, word) if word.kind == NativeKind::Heap => {
                Ok(self.bytes[rank].load(Ordering::Relaxed))
            }
            Found::Here(..) => Err(GpuError::UsageMismatch {
                what: "the bytes of an object that is not a heap",
            }),
            Found::OtherDevice => Err(GpuError::WrongDevice { object: OBJECT }),
            Found::Gone => Err(GpuError::StaleHandle { object: OBJECT }),
        }
    }

    /// The budget and the bytes held by heaps and resources of their own allocation: what the
    /// reference backend itself allocated, always said.
    pub(super) fn memory(&self) -> MemoryReading {
        MemoryReading {
            budget_bytes: self.budget.load(Ordering::Relaxed),
            used_bytes: Some(self.used.load(Ordering::Relaxed)),
        }
    }

    /// Whether the GPU reached `wait`.
    ///
    /// # Errors
    ///
    /// `gpu.out_of_bounds` for a queue the device has not; `gpu.invalid_description` for a
    /// value not submitted on it.
    pub(super) fn reached(&self, wait: NativeWait) -> Result<bool, GpuError> {
        let index = widen(wait.queue.0);
        let (Some(submitted), Some(completed)) =
            (self.submitted.get(index), self.completed.get(index))
        else {
            return Err(GpuError::OutOfBounds {
                what: "a native queue",
            });
        };
        if wait.value > submitted.load(Ordering::SeqCst) {
            return Err(GpuError::InvalidDescription {
                reason: "a wait names a value submitted on its queue",
            });
        }
        Ok(completed.load(Ordering::Acquire) >= wait.value)
    }

    /// The next value submitted on `queue`, with no work: what a submission would signal.
    pub(super) fn simulate_submission(&self, queue: NativeQueue) -> u64 {
        self.submitted
            .get(widen(queue.0))
            .map_or(0, |submitted| submitted.fetch_add(1, Ordering::SeqCst) + 1)
    }

    /// The GPU reaches `value` on `queue`, at most what was submitted there.
    pub(super) fn simulate_progress(&self, queue: NativeQueue, value: u64) {
        let index = widen(queue.0);
        if let (Some(submitted), Some(completed)) =
            (self.submitted.get(index), self.completed.get(index))
        {
            completed.fetch_max(
                value.min(submitted.load(Ordering::SeqCst)),
                Ordering::SeqCst,
            );
        }
    }

    /// The system gives a new budget.
    pub(super) fn set_budget(&self, bytes: u64) {
        self.budget.store(bytes, Ordering::Relaxed);
    }

    /// What the case `index` of the resource table holds.
    pub(super) fn resource_case(&self, index: BindIndex) -> Option<CaseContent> {
        self.resource_cases.get(widen(index.0)).map(content_of)
    }

    /// What the case `index` of the sampler table holds.
    pub(super) fn sampler_case(&self, index: SamplerIndex) -> Option<CaseContent> {
        self.sampler_cases.get(widen(index.0)).map(content_of)
    }

    /// The bytes of the neutral buffer.
    pub(super) fn neutral_buffer_bytes(&self) -> u32 {
        self.neutral_buffer_bytes
    }
}

/// The value a case holds for `slot`.
fn case_of(slot: NativeSlot) -> u64 {
    t3dd_base::word_of_halves(slot.rank(), slot.generation())
}

/// What a case holds.
fn content_of(cell: &AtomicU64) -> CaseContent {
    match stored(cell.load(Ordering::SeqCst)) {
        NEUTRAL_TEXTURE_CASE => CaseContent::NeutralTexture,
        NEUTRAL_BUFFER_CASE => CaseContent::NeutralBuffer,
        held => CaseContent::Object {
            rank: t3dd_base::low_half(held),
            generation: t3dd_base::high_half(held),
        },
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::backend::DeviceOptions;
    use crate::retire::tests::{buffer_desc, device, reference};

    /// Fixed (test): the bytes of the buffer of the test.
    const BYTES: u64 = 256;

    /// `spent_slots` of `native_table` (`docs/specs/P2-fenetre-carte-graphique-et-affichage/010-carte-graphique/001-gpu-sommaire-et-validation.md` line 9 (d)): a slot
    /// led to the end of its generations, then released, is counted once and never given back.
    /// Fault seen failing: the counter never written, `spent_slots` stays 0.
    #[test]
    fn the_reference_counts_its_spent_slots() {
        let device = device(&DeviceOptions::default());
        let table = &reference(&device).objects;
        let before = table.native_table();
        assert_eq!(before.spent_slots, 0);
        assert_eq!(before.slots, u64::from(table.capacity()));
        assert_eq!(before.reached_epoch, None);
        let desc = buffer_desc(BYTES);
        let made = table
            .create(&CreateRequest::Buffer {
                desc: &desc,
                at: None,
                upload_ring: false,
            })
            .unwrap_or_else(|error| panic!("a buffer: {error}"));
        // Its word carried to its last generation, as the end of its many lives leaves it.
        let rank = widen(made.rank());
        let last = Word {
            generation: u32::MAX,
            ..Word::unpack(table.words[rank].load(Ordering::SeqCst))
        };
        table.words[rank].store(last.pack(), Ordering::SeqCst);
        let slot = NativeSlot::new(made.rank(), u32::MAX, made.device());
        assert_eq!(table.retire(slot), Ok(()));
        assert_eq!(table.release(slot), Ok(Released::Gone));
        assert_eq!(table.native_table().spent_slots, 1);
    }
}
