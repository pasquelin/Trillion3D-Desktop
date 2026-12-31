//! The objects of an open device and their lifetime: a destroyed object is given back only
//! after the counters of every queue passed it. `t3dd_gpu` keeps the order (whom to ask,
//! when); the realization keeps the proof (a native object the GPU may still see is never
//! released, whatever this layer does).
//!
//! **The handles.** Each kind of object has a table of slots reserved at the opening
//! (`gpu.objects.*`): per slot, one word of state (its generation and whether it is live or
//! retiring), the native slot of the realization, and a count of the objects that name it.
//! Both arrays are asked of the allocator at zero, never written at the opening: a word at zero
//! is a free slot of generation 1, which the word holds less one. A free slot is taken from a
//! stock of ranks without a lock (a rank given back first, else a fresh one, never taken
//! before); a slot whose generation reached its end is never given back. The frame reads a
//! handle by one acquire load of its word, one acquire load of its native slot and one relaxed
//! of its device, one relaxed load of its word again, no fence, and never takes a lock.
//!
//! **The order.** `destroy` takes a place, marks the handle retiring (a second destruction is
//! refused), tells the realization, which notes its proof, and only then puts the request in
//! the queue of retirements, without a lock; refused by the realization, the mark is undone and
//! the place given back. The service point asks the realization to release the requests at the
//! head, in their order, until the first refusal: what it pays is the objects released, plus
//! one refusal. Two kinds of request do not hold the head, so that nothing waits behind them
//! for good. A view or a sampler, whose release takes two calls (the neutral value written
//! into its case, then the object destroyed), waits aside, tried again at each service point:
//! it leaves at most two service points after its epoch closes. A resource or a heap still
//! named by a live view or a placed resource waits on its dependants in no queue at all, so
//! that it costs nothing per service point however long it is kept: the release of its last
//! dependant puts it back aside, one push. A pipeline given back (`release_pipeline`) takes the
//! same road as a buffer: its native object retired at once, released at the head of the queue
//! once the card passed every submission that may have bound it, never in an image.
//!
//! **Who asks the service point.** On the device of a module, a destruction accepted asks the
//! service of the module, and so does a service point that moved a request forward (an object
//! released, a case nulled) while some wait: at most two asks per request. One that moved
//! nothing asks nothing, so that no service point turns in a loop on what waits for the card.
//!
//! **The places.** Each request takes one place of `gpu.retire.capacity` at its destruction
//! and keeps it until it leaves, wherever it waits; a destruction that finds no place is
//! refused at once (`gpu.retire_full`). Both queues hold as many requests as there are
//! places, so no push into them is ever refused, and an object put back aside is never lost.
//! Destroying a resource never destroys its views: their owner does, so that a case a shader
//! indexes never changes under it.

use core::num::{NonZeroU32, NonZeroUsize};
use core::sync::atomic::{AtomicU32, AtomicU64, Ordering};
use core::time::Duration;
use std::sync::Mutex;
use std::time::Instant;

use t3dd_alloc::MemoryAccount;
use t3dd_alloc::{ZeroedRefused, zeroed_atomics_u64};
use t3dd_base::sync::MutexThroughPoison;
use t3dd_base::{NS_PER_MS, NanoDuration, RawHandle};
use t3dd_collections::{BoundedQueue, NameId, RankStock};
use t3dd_journal::journal;
use t3dd_module::ServiceRequester;

use crate::GpuHandleSettings;
use crate::backend::objects::{EpochHold, NativeSlot, NotYet, Released};
use crate::backend::{DeviceBackend, DeviceOptions};
use crate::binding::{SamplerDesc, ViewResource};
use crate::device::GpuDevice;
use crate::memory::budget::{BudgetChange, MemoryBudget, MemoryPressure};
use crate::memory::heap::{HeapBlocks, TrimReport, account_and_name};
use crate::memory::kinds::{
    BufferDesc, BufferUsage, DeviceObject, MemoryKind, TextureFormat, TextureUsage,
};
use crate::memory::suballoc::Range;
use crate::memory::upload_ring::UploadRing;
use crate::model::capability::GpuCapabilities;
use crate::model::error::GpuError;
use crate::model::handles::{HeapId, PipelineId};
use crate::module::GPU_CHANNEL;
use crate::pipeline::state::ReleaseStep;
use crate::queue::QueueMap;
use crate::settings::memory::{
    GpuTableSettings, OBJECTS_HIGHEST, ObjectSizes, RESOURCE_SLOTS_HIGHEST, dedicated_min_rule,
};

/// Fixed (structure): where the state of a slot starts in its word, after its generation.
const STATE_SHIFT: u32 = u32::BITS;
/// Fixed (structure): the bits of the state, once shifted.
const STATE_MASK: u64 = 0b11;
/// Fixed (structure): where the count of the dependants starts in the word, after the state.
const COUNT_SHIFT: u32 = STATE_SHIFT + STATE_MASK.count_ones();
/// Fixed (structure): the most dependants the word of a slot counts.
const COUNT_MAX: u64 = u64::MAX >> COUNT_SHIFT;
/// Fixed (structure): the state of a free slot.
const FREE: u64 = 0;
/// Fixed (structure): the state of a live slot.
const LIVE: u64 = 1;
/// Fixed (structure): the state of a retiring slot.
const RETIRING: u64 = 2;
/// Fixed (structure): the state of a retiring slot that waits on its dependants, in no queue.
const AWAITING_DEPENDANTS: u64 = 3;

// The count of a word never overflows: an object is named at most by every view of the
// resource table, or by every buffer and texture placed in a heap, all at their highest bounds. No
// table bounds the uses of a sampler: `take_dependant` refuses the one past the end.
const _: () = assert!(
    RESOURCE_SLOTS_HIGHEST as u64 <= COUNT_MAX
        && OBJECTS_HIGHEST as u64 + OBJECTS_HIGHEST as u64 <= COUNT_MAX
);

/// Fixed (format): the readings of the epochs `gpu.status` says: the time held, the batches
/// open, those of the background, and the epochs said.
pub(crate) const EPOCH_READINGS: usize = 4;

/// Fixed (format): the account of the upload ring, and the name of its buffer.
const UPLOAD_ACCOUNT: &str = "gpu.upload_ring";

/// Where the memory of a resource is.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(crate) enum Backing {
    /// An allocation of its own.
    Own,
    /// At an offset of a heap its owner made.
    Placed {
        /// The heap.
        heap: HeapId,
        /// The offset.
        offset: u64,
    },
    /// A range of a block of the device.
    Block(Range),
}

/// What the tables of buffers and of textures keep alike, for the commands and the release.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(crate) struct ResourceInfo {
    /// Its bytes.
    pub(crate) bytes: u64,
    /// Its kind of memory.
    pub(crate) kind: MemoryKind,
    /// The account of the module that asked it.
    pub(crate) account: MemoryAccount,
    /// Its name.
    pub(crate) name: NameId,
    /// Where its memory is.
    pub(crate) backing: Backing,
    /// What the engine took for it: the footprint the API gives for an allocation of its own,
    /// nothing for a resource in a heap (the heap counts). Its release gives back the same.
    pub(crate) taken: u64,
}

/// What a slot of a table of resources keeps, the part every resource has read alike: by the
/// release, which gives its memory back, and by the commands.
pub(crate) trait KeptResource: Copy {
    /// The part every resource keeps: a copy, made at a release or at a command, never in a
    /// frame.
    fn resource(&self) -> ResourceInfo;
}

/// What the table of buffers keeps of a buffer: the common part whole, and its uses. The
/// common part is kept whole: laid flat, its free byte would not hold the uses, and the slot
/// would weigh the same.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(crate) struct BufferInfo {
    /// The common part.
    pub(crate) resource: ResourceInfo,
    /// Its uses, as given at its creation.
    pub(crate) usage: BufferUsage,
}

impl KeptResource for BufferInfo {
    fn resource(&self) -> ResourceInfo {
        self.resource
    }
}

/// The shape of a texture given at its creation, each field at the width of its description:
/// what the creation passes and what `TextureInfo::shape` gives back, never a field of a slot.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(crate) struct TextureShape {
    /// Its width in texels.
    pub(crate) width: u32,
    /// Its height in texels.
    pub(crate) height: u32,
    /// Its levels of detail.
    pub(crate) mips: u32,
    /// Its layers.
    pub(crate) layers: u32,
    /// Its samples per texel.
    pub(crate) samples: u32,
    /// Its uses.
    pub(crate) usage: TextureUsage,
    /// Its format.
    pub(crate) format: TextureFormat,
}

/// What the table of textures keeps of a texture: the fields of the common part and those of
/// its shape side by side, flat, so that the shape takes the free byte of the common part and
/// no rounding of its own.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(crate) struct TextureInfo {
    bytes: u64,
    taken: u64,
    backing: Backing,
    name: NameId,
    account: MemoryAccount,
    kind: MemoryKind,
    width: u32,
    height: u32,
    mips: u32,
    layers: u32,
    samples: u32,
    usage: TextureUsage,
    format: TextureFormat,
}

impl TextureInfo {
    /// The slot of a texture of `resource` and of `shape`.
    pub(crate) fn new(resource: ResourceInfo, shape: TextureShape) -> Self {
        Self {
            bytes: resource.bytes,
            taken: resource.taken,
            backing: resource.backing,
            name: resource.name,
            account: resource.account,
            kind: resource.kind,
            width: shape.width,
            height: shape.height,
            mips: shape.mips,
            layers: shape.layers,
            samples: shape.samples,
            usage: shape.usage,
            format: shape.format,
        }
    }

    /// Its shape, as given at its creation.
    pub(crate) fn shape(&self) -> TextureShape {
        TextureShape {
            width: self.width,
            height: self.height,
            mips: self.mips,
            layers: self.layers,
            samples: self.samples,
            usage: self.usage,
            format: self.format,
        }
    }
}

impl KeptResource for TextureInfo {
    fn resource(&self) -> ResourceInfo {
        ResourceInfo {
            bytes: self.bytes,
            kind: self.kind,
            account: self.account,
            name: self.name,
            backing: self.backing,
            taken: self.taken,
        }
    }
}

/// What a table keeps of a heap.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(crate) struct HeapInfo {
    /// Its bytes, as asked: the bound of its placements, the same on every realization.
    pub(crate) bytes: u64,
    /// The bytes the API made of it, taken from the budget at its creation and given back as
    /// they are at its release.
    pub(crate) taken: u64,
    /// The kind of memory of what is placed in it.
    pub(crate) kind: MemoryKind,
    /// The account of the module that asked it.
    pub(crate) account: MemoryAccount,
    /// Its name.
    pub(crate) name: NameId,
    /// The number of the block, for a block of the device's own.
    pub(crate) block: Option<u32>,
}

/// What a table keeps of a view: the resource it names, which it keeps alive.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(crate) struct ViewInfo {
    pub(crate) resource: ViewResource,
}

/// The table of the handles of one kind of object.
pub(crate) struct ObjectSlots<I> {
    table: &'static str,
    setting: &'static str,
    /// Per slot, one word: its generation less one, its state, and the count of the live
    /// objects that name it (the views of a resource, the resources placed in a heap). Every
    /// change of the state or of the count is one compare-exchange on this word, at its
    /// generation, so that a dependant never reaches the next occupant of a slot taken again.
    /// Made at zero by the allocator: a word at zero is a free slot of generation 1.
    words: Box<[AtomicU64]>,
    /// Per slot: the rank and the generation of its native slot. Made at zero by the allocator.
    natives: Box<[AtomicU64]>,
    /// The device of the native slots.
    device: AtomicU32,
    /// Which slots are free: a fresh slot was never written by anyone, its zeros come from the
    /// allocation, made before the table is shared.
    ranks: RankStock,
    /// The slots whose generation reached its end, never given back: `retire.exhausted_slots`.
    exhausted: AtomicU32,
    /// What the commands read, written at a creation and at a release, never in a frame.
    info: Mutex<Vec<Option<I>>>,
    /// For the tests: what the reading of a slot for the commands runs between its first read
    /// of the word of a slot held and the lock of the information.
    #[cfg(test)]
    pub(crate) after_word: Option<fn(&ObjectSlots<I>, u32)>,
}

#[cfg(test)]
thread_local! {
    /// For the tests: the locks of the information of a table this thread took.
    pub(crate) static INFO_LOCKS: core::cell::Cell<u32> = const { core::cell::Cell::new(0) };
}

/// The word of a slot of `generation`, in `state`, named by `count` live objects: the
/// generation held less one, so that a word at zero is a free slot of generation 1.
fn word_of(generation: u32, state: u64, count: u64) -> u64 {
    u64::from(generation.wrapping_sub(1)) | state << STATE_SHIFT | count << COUNT_SHIFT
}

/// The generation in a word: the field plus one, an addition and no load.
fn generation_of(word: u64) -> u32 {
    t3dd_base::low_half(word).wrapping_add(1)
}

/// The state in a word.
fn state_of(word: u64) -> u64 {
    word >> STATE_SHIFT & STATE_MASK
}

/// The count of the dependants in a word.
fn count_of(word: u64) -> u64 {
    word >> COUNT_SHIFT
}

/// A count of dependants as the commands show it.
fn narrow(count: u64) -> u32 {
    t3dd_base::saturated_u32_of(count)
}

/// A count or an index of 32 bits as an index of the arrays.
pub(crate) fn widen(index: u32) -> usize {
    usize::try_from(index).unwrap_or(usize::MAX)
}

impl<I: Copy> ObjectSlots<I> {
    /// The table of `table`, of `capacity` slots set by `setting`: its arrays asked of the
    /// allocator at zero, nothing written that follows the capacity.
    ///
    /// # Errors
    ///
    /// `gpu.processor_memory_refused` when the allocator refuses an array, said in the journal.
    pub(crate) fn new(
        table: &'static str,
        setting: &'static str,
        capacity: u32,
    ) -> Result<Self, GpuError> {
        let slots = widen(capacity);
        let refused = |refused: ZeroedRefused| {
            journal!(
                warn,
                GPU_CHANNEL,
                "the table of {} was refused {} bytes of processor memory at zero",
                table,
                refused.bytes
            );
            GpuError::ProcessorMemoryRefused {
                what: "a table of handles",
                bytes: refused.bytes,
            }
        };
        Ok(Self {
            table,
            setting,
            words: zeroed_atomics_u64(slots).map_err(refused)?,
            natives: zeroed_atomics_u64(slots).map_err(refused)?,
            device: AtomicU32::new(0),
            ranks: RankStock::new(capacity).map_err(refused)?,
            exhausted: AtomicU32::new(0),
            info: Mutex::new(Vec::with_capacity(slots)),
            #[cfg(test)]
            after_word: None,
        })
    }

    /// Its slots.
    pub(crate) fn capacity(&self) -> u32 {
        t3dd_base::saturated_u32(self.words.len())
    }

    /// The slots held, or being made: those taken less those exhausted, which are neither held
    /// nor free. The two counts are read at two instants: a reading, never a decision.
    pub(crate) fn held_count(&self) -> u32 {
        self.ranks.held().saturating_sub(self.exhausted_count())
    }

    /// The slots whose generation reached its end, never served again.
    pub(crate) fn exhausted_count(&self) -> u32 {
        // Relaxed: a count shown, never a proof.
        self.exhausted.load(Ordering::Relaxed)
    }

    /// The slots ever taken once: a slot never taken costs nothing.
    #[cfg(test)]
    pub(crate) fn fresh_taken(&self) -> u32 {
        self.ranks.fresh_taken()
    }

    fn info(&self) -> std::sync::MutexGuard<'_, Vec<Option<I>>> {
        #[cfg(test)]
        INFO_LOCKS.with(|count| count.set(count.get() + 1));
        self.info.locked()
    }

    /// Takes a free slot, or `gpu.table_full`.
    pub(crate) fn take(&self) -> Result<u32, GpuError> {
        self.ranks.take().ok_or(GpuError::TableFull {
            table: self.table,
            capacity: self.capacity(),
            setting: self.setting,
        })
    }

    /// Gives back a slot taken and never published, its generation unchanged.
    pub(crate) fn put_back(&self, index: u32) {
        self.ranks.give_back(index);
    }

    /// Publishes the slot `index`, live, for `native` and `info`: its handle.
    pub(crate) fn publish(&self, index: u32, native: NativeSlot, info: I) -> RawHandle {
        let slot = widen(index);
        {
            let mut infos = self.info();
            if infos.len() <= slot {
                infos.resize_with(slot + 1, || None);
            }
            infos[slot] = Some(info);
        }
        // Relaxed: the device is published by the release store of the word below, and read
        // after an acquire load of it.
        self.device.store(native.device(), Ordering::Relaxed);
        // Release: a reader of an old handle whose acquire load sees this native slot then
        // sees the word of the slot past its generation (`live`): the release of the slot by
        // the former occupant wrote that word before it gave the slot back to the stock of
        // ranks, whose release push happens before the acquire pop of this thread that took
        // it. The word below publishes the slot to every other reader.
        self.natives[slot].store(
            t3dd_base::word_of_halves(native.rank(), native.generation()),
            Ordering::Release,
        );
        // Relaxed: the slot is this thread's alone since its take from the stock of ranks.
        let generation = generation_of(self.words[slot].load(Ordering::Relaxed));
        // Release: whoever reads the word live (acquire) sees the native slot and the
        // information written above.
        self.words[slot].store(word_of(generation, LIVE, 0), Ordering::Release);
        RawHandle::new(
            index,
            NonZeroU32::new(generation).unwrap_or(NonZeroU32::MIN),
        )
    }

    /// The native slot of the slot `slot`.
    fn native(&self, slot: usize) -> NativeSlot {
        // Relaxed: read after an acquire load of the word of the slot, which its publication
        // wrote last (release).
        self.unpack(self.natives[slot].load(Ordering::Relaxed))
    }

    /// The native slot of the slot `slot`, read for `live`: the acquire load that orders the
    /// second load of the word after it.
    #[inline]
    fn native_acquired(&self, slot: usize) -> NativeSlot {
        // Acquire: a native slot of a next occupant read here was stored with release after
        // the word of the slot left this generation; the load of the word that follows sees
        // it left.
        self.unpack(self.natives[slot].load(Ordering::Acquire))
    }

    /// The native slot `packed` holds, on the device of the table.
    #[inline]
    fn unpack(&self, packed: u64) -> NativeSlot {
        NativeSlot::new(
            t3dd_base::low_half(packed),
            t3dd_base::high_half(packed),
            self.device.load(Ordering::Relaxed),
        )
    }

    /// The word of the slot of `handle`, and the slot, when it is of its generation.
    fn word(&self, handle: RawHandle) -> Option<(usize, u64)> {
        let slot = widen(handle.index());
        // Acquire: a word read live shows the native slot and the information its
        // publication wrote before it (release).
        let word = self.words.get(slot)?.load(Ordering::Acquire);
        (generation_of(word) == handle.generation().get()).then_some((slot, word))
    }

    /// The refusal of `handle` for a word that is not live: `gpu.use_after_destroy` while it
    /// retires, `gpu.stale_handle` once it is gone.
    fn not_live(word: Option<(usize, u64)>, object: &'static str) -> GpuError {
        match word.map(|(_, word)| state_of(word)) {
            Some(RETIRING | AWAITING_DEPENDANTS) => GpuError::UseAfterDestroy { object },
            _ => GpuError::StaleHandle { object },
        }
    }

    /// The live object of `handle`, its index and its native slot: one acquire load of its
    /// word, one acquire load of its native slot and one relaxed of its device, then one
    /// relaxed load of the word again, and no fence: a slot given back and taken again between
    /// the two loads of the word is refused, never read for the next occupant.
    /// `gpu.use_after_destroy` while it retires, `gpu.stale_handle` once it is gone.
    ///
    /// Why no fence is needed: the native slot of a next occupant is stored with release,
    /// after the release of this generation wrote the word past it and gave the slot back to
    /// the stock of ranks, whose push (a compare-exchange with release) happens before the pop
    /// that takes it (a compare-exchange with acquire). An acquire load that reads that native
    /// slot synchronizes with its store, so the release of this generation happens before it,
    /// and before the second load of the word, which then reads the generation changed, by the
    /// coherence of one atomic: the handle is refused. A read-modify-write of the word (the
    /// count of its dependants) continues the release sequence of the store it changes. These
    /// three rules of the language alone hold it, on any machine.
    #[inline]
    pub(crate) fn live(
        &self,
        handle: RawHandle,
        object: &'static str,
    ) -> Result<(u32, NativeSlot), GpuError> {
        match self.word(handle) {
            Some((slot, word)) if state_of(word) == LIVE => {
                let native = self.native_acquired(slot);
                self.confirm(slot, word, native, object)
                    .map(|native| (handle.index(), native))
            }
            found => Err(Self::not_live(found, object)),
        }
    }

    /// `native`, read for the word `word` of the slot `slot`, when the slot is still live at
    /// that generation (its count of dependants may have changed): the second step of `live`.
    #[inline]
    fn confirm(
        &self,
        slot: usize,
        word: u64,
        native: NativeSlot,
        object: &'static str,
    ) -> Result<NativeSlot, GpuError> {
        // Relaxed: ordered after the acquire load of the native slot, which a next occupant's
        // native slot read there makes see the word left this generation (`live`).
        let again = self.words[slot].load(Ordering::Relaxed);
        if generation_of(again) != generation_of(word) {
            return Err(GpuError::StaleHandle { object });
        }
        if state_of(again) == LIVE {
            Ok(native)
        } else {
            Err(Self::not_live(Some((slot, again)), object))
        }
    }

    /// Changes the word of the slot of `handle` by `change`, at its generation, until the
    /// exchange holds or `change` refuses: the word before the change, or the refusal.
    /// Acquire and release on success: a dependant taken sees the publication of what it
    /// names, and a state written here is seen with everything done before it.
    fn update(
        &self,
        handle: RawHandle,
        mut change: impl FnMut(u64) -> Option<u64>,
    ) -> Result<u64, Option<u64>> {
        let Some(cell) = self.words.get(widen(handle.index())) else {
            return Err(None);
        };
        let generation = handle.generation().get();
        cell.try_update(Ordering::AcqRel, Ordering::Acquire, |word| {
            if generation_of(word) == generation {
                change(word)
            } else {
                None
            }
        })
        .map_err(Some)
    }

    /// Marks the object of `handle` retiring, its dependants kept: its native slot. Refused
    /// when it is gone or retiring already; nothing is marked then.
    pub(crate) fn mark(
        &self,
        handle: RawHandle,
        object: &'static str,
    ) -> Result<NativeSlot, GpuError> {
        let generation = handle.generation().get();
        self.update(handle, |word| {
            (state_of(word) == LIVE).then(|| word_of(generation, RETIRING, count_of(word)))
        })
        .map(|_| self.native(widen(handle.index())))
        .map_err(|word| Self::not_marked(word, generation, object))
    }

    /// The refusal of a mark at `generation`, for the word found: `gpu.already_retiring` for an
    /// object destroyed already, `gpu.stale_handle` for one gone.
    fn not_marked(word: Option<u64>, generation: u32, object: &'static str) -> GpuError {
        match word {
            Some(word) if generation_of(word) == generation => GpuError::AlreadyRetiring,
            _ => GpuError::StaleHandle { object },
        }
    }

    /// Gives back one use of the object of `handle`, whose dependants are the uses past its first
    /// one (`share`): `None` while another use is left, the object live; its native slot once this
    /// was the last one, the object marked retiring in the same exchange, so that no use is ever
    /// taken on an object that leaves. Refused as `mark` is.
    pub(crate) fn leave(
        &self,
        handle: RawHandle,
        object: &'static str,
    ) -> Result<Option<NativeSlot>, GpuError> {
        let generation = handle.generation().get();
        self.update(handle, |word| {
            (state_of(word) == LIVE).then(|| match count_of(word).checked_sub(1) {
                Some(left) => word_of(generation, LIVE, left),
                None => word_of(generation, RETIRING, 0),
            })
        })
        .map(|before| (count_of(before) == 0).then(|| self.native(widen(handle.index()))))
        .map_err(|word| Self::not_marked(word, generation, object))
    }

    /// Undoes the mark of the object of `handle`, refused by the realization before its
    /// request entered the queue: live again, its dependants kept. One compare-exchange at its
    /// generation.
    pub(crate) fn unmark(&self, handle: RawHandle) {
        let generation = handle.generation().get();
        let _ = self.update(handle, |word| {
            (state_of(word) == RETIRING).then(|| word_of(generation, LIVE, count_of(word)))
        });
    }

    /// Takes one dependant on the live object of `handle`, before anything that names it is
    /// made: its index and its native slot. Refused, nothing taken, when it retires
    /// (`gpu.use_after_destroy`) or is gone (`gpu.stale_handle`).
    pub(crate) fn take_dependant(
        &self,
        handle: RawHandle,
        object: &'static str,
    ) -> Result<(u32, NativeSlot), GpuError> {
        let generation = handle.generation().get();
        match self.update(handle, |word| {
            // The count at its end is refused, never carried out of the word.
            (state_of(word) == LIVE && count_of(word) < COUNT_MAX)
                .then(|| word_of(generation, LIVE, count_of(word) + 1))
        }) {
            Ok(_) => Ok((handle.index(), self.native(widen(handle.index())))),
            Err(word) => Err(Self::not_live(
                word.map(|word| (widen(handle.index()), word))
                    .filter(|(_, word)| generation_of(*word) == generation),
                object,
            )),
        }
    }

    /// Gives back one dependant of the object of `handle`, at its generation: true when it
    /// was the last one of an object parked on its dependants, which is retiring again in the
    /// same exchange and must be put back into a queue.
    pub(crate) fn drop_dependant(&self, handle: RawHandle) -> bool {
        let generation = handle.generation().get();
        let before = self.update(handle, |word| {
            let count = count_of(word).checked_sub(1)?;
            let state = match state_of(word) {
                AWAITING_DEPENDANTS if count == 0 => RETIRING,
                state => state,
            };
            Some(word_of(generation, state, count))
        });
        matches!(before, Ok(word) if state_of(word) == AWAITING_DEPENDANTS && count_of(word) == 1)
    }

    /// Parks the retiring object of `handle`, named by a dependant, out of every queue: true
    /// when it waits now, and the departure of its last dependant puts it back; false when
    /// no dependant names it, and it may be released at once. One exchange on its word, which
    /// its dependants change too, so that one of the two always sees the other.
    pub(crate) fn park(&self, handle: RawHandle) -> bool {
        let generation = handle.generation().get();
        self.update(handle, |word| {
            (state_of(word) == RETIRING && count_of(word) != 0)
                .then(|| word_of(generation, AWAITING_DEPENDANTS, count_of(word)))
        })
        .is_ok()
    }

    /// The native slot of the retiring object of `handle`, and its dependants.
    pub(crate) fn retiring(&self, handle: RawHandle) -> Option<(NativeSlot, u32)> {
        match self.word(handle) {
            Some((slot, word)) if state_of(word) == RETIRING => {
                Some((self.native(slot), narrow(count_of(word))))
            }
            _ => None,
        }
    }

    /// Frees the retiring slot of `handle`, released by the realization: its generation
    /// changes, so that no handle of before names its next occupant. A slot whose generation
    /// reached its end is never given back: exhausted, counted, never set to 1 again, so that
    /// a stale handle never names a next occupant. What it kept.
    pub(crate) fn release(&self, handle: RawHandle) -> Option<I> {
        let slot = widen(handle.index());
        let kept = self.info().get_mut(slot).and_then(Option::take);
        let generation = handle.generation().get();
        let next = generation.checked_add(1);
        // Release: the next occupant, published after its take from the stock of ranks,
        // follows the reading of what this one kept. The free word is written before the slot
        // goes back to the stock, never after: a command that reads the word again under the
        // lock of the information (`held_at`, `native_held_at`) then never reads the word of
        // this occupant with the information of the next.
        self.words[slot].store(
            word_of(next.unwrap_or(generation), FREE, 0),
            Ordering::Release,
        );
        if next.is_some() {
            self.put_back(handle.index());
        } else {
            // Relaxed: a count shown, never a proof.
            self.exhausted.fetch_add(1, Ordering::Relaxed);
        }
        kept
    }

    /// What the slot `index` holds, live or retiring: read by the commands, off the frame, by
    /// `reading` (a free slot skipped without the lock).
    pub(crate) fn held_at(&self, index: u32) -> Option<Held<I>> {
        let (word, native, info) = self.reading(index, |info| *info)?;
        Some(Held {
            handle: RawHandle::new(index, NonZeroU32::new(generation_of(word))?),
            retiring: state_of(word) != LIVE,
            dependants: narrow(count_of(word)),
            native,
            info,
        })
    }

    /// The native slot of what the slot `index` holds, live or retiring: read by the commands,
    /// off the frame, by `reading`, its information never copied.
    pub(crate) fn native_held_at(&self, index: u32) -> Option<NativeSlot> {
        self.reading(index, |_| ()).map(|(_, native, ())| native)
    }

    /// The slot `index` read for a command, off the frame: its word, its native slot and what
    /// `read` takes of its information, all of one occupant; none for a slot free, or whose
    /// information is taken out already.
    ///
    /// A first read of the word, without the lock, skips a free slot alone: nothing of the
    /// answer comes from it. For a slot held, the word is read again under the lock of the
    /// information, and the answer is made of that second read only: `release` takes the
    /// information out under that lock before it writes the free word, then gives the slot
    /// back to the stock of ranks, from which only the next creation takes it; `publish` writes
    /// the information of the next occupant under that lock before its live word. A word and an
    /// information read under the lock are therefore those of one occupant.
    fn reading<R>(&self, index: u32, read: impl FnOnce(&I) -> R) -> Option<(u64, NativeSlot, R)> {
        let slot = widen(index);
        let cell = self.words.get(slot)?;
        // Relaxed: this read decides only to skip a free slot, and orders no other read. A slot
        // whose publication happens before the call (the task that made it joined before node
        // S2, or the handle the client received before the command) is read live here or later,
        // by the coherence of one atomic; one published concurrently may be missed, like a
        // resource born during the walk.
        if state_of(cell.load(Ordering::Relaxed)) == FREE {
            return None;
        }
        #[cfg(test)]
        if let Some(step) = self.after_word {
            step(self, index);
        }
        let infos = self.info();
        // Acquire: the information of a slot read held was written before its publication.
        let word = cell.load(Ordering::Acquire);
        if state_of(word) == FREE {
            return None;
        }
        let read = read(infos.get(slot)?.as_ref()?);
        let native = self.native(slot);
        drop(infos);
        Some((word, native, read))
    }
}

impl<I: Copy + PartialEq> ObjectSlots<I> {
    /// The live object made with `info`, one more use taken on it (its count of dependants);
    /// `None` when no live object has it: one that retires is never taken again. The caller lets
    /// one creation at a time run, so that two equal ones never both find none. Off the frame:
    /// the information walked under its lock, up to the highest slot ever taken. No allocation.
    pub(crate) fn share(&self, info: &I, object: &'static str) -> Option<RawHandle> {
        self.info()
            .iter()
            .zip(&self.words)
            .zip(0..)
            .filter(|((held, _), _)| held.as_ref() == Some(info))
            .find_map(|((_, word), index)| {
                // Acquire: a word read live shows what its publication wrote. A slot that changes
                // meanwhile is refused below, by its generation or its state.
                let generation = generation_of(word.load(Ordering::Acquire));
                let handle = RawHandle::new(index, NonZeroU32::new(generation)?);
                self.take_dependant(handle, object).ok().map(|_| handle)
            })
    }
}

/// What a slot holds, as the commands read it.
#[derive(Clone, Copy, Debug)]
pub(crate) struct Held<I> {
    /// The handle of the object.
    pub(crate) handle: RawHandle,
    /// Whether it retires.
    pub(crate) retiring: bool,
    /// The live objects that name it.
    pub(crate) dependants: u32,
    /// Its native slot, as its publication wrote it.
    pub(crate) native: NativeSlot,
    /// What its table keeps.
    pub(crate) info: I,
}

impl<I: KeptResource> Held<I> {
    /// The same, with the part every resource keeps alone.
    pub(crate) fn common(self) -> Held<ResourceInfo> {
        Held {
            handle: self.handle,
            retiring: self.retiring,
            dependants: self.dependants,
            native: self.native,
            info: self.info.resource(),
        }
    }
}

/// The kind of a request of retirement.
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
pub(crate) enum RetiredKind {
    Buffer,
    Texture,
    Heap,
    View,
    Sampler,
    /// A pipeline given back: its handle is that of its slot as it reads "released".
    Pipeline,
}

/// A request of retirement: the kind of the object and its handle.
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
struct Retired {
    kind: RetiredKind,
    handle: RawHandle,
}

/// What one try of a release gave.
enum Attempt {
    /// Released, or gone already.
    Released,
    /// The neutral value written into the case of a view or a sampler: tried again aside,
    /// once the counters read at this writing are reached.
    Nulled,
    /// Not yet, and it holds nothing behind it: tried again aside.
    Aside,
    /// Named by a dependant: parked out of every queue until the last one leaves.
    Parked,
    /// Not yet: the head waits.
    Waiting,
}

/// What a service point did.
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug, Default)]
pub struct ServiceReport {
    /// The objects released.
    pub released: u32,
    /// The cases of views and samplers whose neutral value this service point wrote: each
    /// object waits for one more release.
    pub nulled: u32,
    /// The requests still waiting. A service point that moved one forward (`released` or
    /// `nulled`) while some wait asks the next one itself, on the device of a module; one that
    /// moved nothing asks nothing: what waits only for the card is asked again by what sees the
    /// card reach it.
    pub waiting: u32,
    /// What the reading of the budget changed.
    pub budget: BudgetChange,
    /// The empty blocks given back under a critical pressure, and those whose destruction was
    /// refused. No event says it yet: it is read here.
    pub trim: TrimReport,
    /// The epoch held past its delay that this service point says, once per epoch: the service
    /// of the module emits `gpu.epoch_stalled` for it.
    pub epoch_stalled: Option<EpochHold>,
}

/// The part of a device that holds its objects, made once at the opening.
pub(crate) struct DeviceObjects {
    /// Its logical queues and the native queues under them.
    pub(crate) queues: QueueMap,
    /// The sizes it opened with.
    pub(crate) sizes: ObjectSizes,
    /// Its buffers.
    pub(crate) buffers: ObjectSlots<BufferInfo>,
    /// Its textures.
    pub(crate) textures: ObjectSlots<TextureInfo>,
    /// Its heaps, the blocks of its own included.
    pub(crate) heaps: ObjectSlots<HeapInfo>,
    /// Its views, by their case in the resource table; the cases of the views of the upload ring are
    /// taken there at the opening and never published.
    pub(crate) views: ObjectSlots<ViewInfo>,
    /// Its samplers, by their case in the sampler table: one live object per description, whose
    /// dependants are its uses past the first.
    pub(crate) samplers: ObjectSlots<SamplerDesc>,
    /// Held by the creation of a sampler, one at a time, off the frame: two equal descriptions
    /// asked together take one case. A destruction never takes it.
    pub(crate) sampler_creation: Mutex<()>,
    /// The blocks it makes itself.
    pub(crate) blocks: HeapBlocks,
    /// Its budget and its pressure.
    pub(crate) budget: MemoryBudget,
    /// Its upload ring.
    pub(crate) upload: UploadRing,
    /// `gpu.heap.dedicated_min_bytes`, which takes effect at once.
    dedicated_min: AtomicU64,
    /// The requests of retirement, in their order.
    retiring: BoundedQueue<Retired>,
    /// The requests that wait without holding the head, tried again at each service point.
    aside: BoundedQueue<Retired>,
    /// The places of `gpu.retire.capacity` taken: one per request, from its destruction until
    /// it leaves, wherever it waits.
    places: AtomicU32,
    /// The buffers and textures parked on their views: `retire.waiting_on_views`.
    waiting_on_views: AtomicU32,
    /// The requests still waiting at the end of the last service point: what a service point
    /// asked while another runs answers.
    last_waiting: AtomicU32,
    /// The request at the head that waits; its lock is held for a whole service point, one at
    /// a time.
    held: Mutex<Option<Retired>>,
    /// `gpu.epoch.stall_ms`, which takes effect at once.
    stall_ms: AtomicU32,
    /// `gpu.epoch.background_stall_ms`, which takes effect at once.
    background_stall_ms: AtomicU32,
    /// The last epoch said held, plus one; 0 for none. Never set back: the epochs only rise.
    epoch_said: AtomicU64,
    /// The epochs said by `gpu.epoch_stalled` since the opening: `epochs.stalls`.
    epoch_stalls: AtomicU64,
    /// How long the epochs had been held at the last service point that read them, in
    /// nanoseconds, 0 when they advanced: `epochs.held_ms`.
    epochs_held_ns: AtomicU64,
    /// The batches open that held them then: `epochs.open_batches`.
    epochs_open: AtomicU64,
    /// Those of them that are background batches: `epochs.open_background`.
    epochs_open_background: AtomicU64,
    /// What asks the service of the module whose device this is: none for a device opened
    /// outside a module, whose owner serves it itself; its watcher holds a copy.
    pub(crate) requester: Option<ServiceRequester>,
}

impl DeviceObjects {
    /// The objects of a device opened with `capabilities` and `options` on `backend`: every
    /// table and queue reserved now.
    pub(crate) fn new(
        capabilities: &GpuCapabilities,
        options: &DeviceOptions,
        backend: &dyn DeviceBackend,
    ) -> Result<Self, GpuError> {
        let sizes = options.objects.sizes(capabilities.profile())?;
        say_card_limited(&sizes);
        let (account, name) = account_and_name(UPLOAD_ACCOUNT)?;
        let ring = BufferDesc {
            bytes: 0,
            kind: MemoryKind::Upload,
            usage: BufferUsage::NONE,
            account,
            name,
        };
        let requests = NonZeroUsize::new(widen(sizes.retire_capacity)).unwrap_or(NonZeroUsize::MIN);
        let views = ObjectSlots::new(
            "views",
            GpuTableSettings::RESOURCE_SLOTS_NAME,
            sizes.resource_slots,
        )?;
        // The cases of its views first: a table too small for them refuses the opening.
        let limits = &capabilities.profile().limits;
        let upload = UploadRing::new(backend, (&sizes, limits), ring, &views)?;
        let budget = MemoryBudget::new(
            capabilities.profile().memory.budget_bytes,
            &options.objects.memory,
        );
        budget.take(upload.taken());
        Ok(Self {
            queues: QueueMap::of(capabilities),
            buffers: ObjectSlots::new(
                "buffers",
                GpuHandleSettings::MAX_BUFFERS_NAME,
                sizes.max_buffers,
            )?,
            textures: ObjectSlots::new(
                "textures",
                GpuHandleSettings::MAX_TEXTURES_NAME,
                sizes.max_textures,
            )?,
            heaps: ObjectSlots::new("heaps", GpuHandleSettings::MAX_HEAPS_NAME, sizes.max_heaps)?,
            views,
            samplers: ObjectSlots::new(
                "samplers",
                GpuTableSettings::SAMPLER_SLOTS_NAME,
                sizes.sampler_slots,
            )?,
            sampler_creation: Mutex::new(()),
            blocks: HeapBlocks::new(&sizes)?,
            budget,
            upload,
            dedicated_min: AtomicU64::new(sizes.dedicated_min_bytes),
            retiring: BoundedQueue::new(requests),
            aside: BoundedQueue::new(requests),
            places: AtomicU32::new(0),
            waiting_on_views: AtomicU32::new(0),
            last_waiting: AtomicU32::new(0),
            held: Mutex::new(None),
            stall_ms: AtomicU32::new(options.watch.stall_ms()?),
            background_stall_ms: AtomicU32::new(options.watch.background_stall_ms()?),
            epoch_said: AtomicU64::new(0),
            epoch_stalls: AtomicU64::new(0),
            epochs_held_ns: AtomicU64::new(0),
            epochs_open: AtomicU64::new(0),
            epochs_open_background: AtomicU64::new(0),
            requester: None,
            sizes,
        })
    }

    /// Takes a place of `gpu.retire.capacity` for a request, before anything is marked: given
    /// back once the request left its queue, or at once when it is refused. Acquire and release
    /// order the steps of the queue between the two threads.
    ///
    /// # Errors
    ///
    /// `gpu.retire_full` when every place is held.
    fn take_place(&self) -> Result<(), GpuError> {
        let capacity = self.sizes.retire_capacity;
        self.places
            .try_update(Ordering::AcqRel, Ordering::Acquire, |held| {
                (held < capacity).then_some(held + 1)
            })
            .map(drop)
            .map_err(|_| GpuError::RetireFull { capacity })
    }

    /// Gives back the place of a request refused, as its take: acquire and release order the
    /// place between the threads.
    fn give_place_back(&self) {
        self.places.fetch_sub(1, Ordering::AcqRel);
    }

    /// Puts `request` aside, into the place it kept: the queue holds every place, it never
    /// refuses.
    fn put_aside(&self, request: Retired) {
        let _ = self.aside.push(request);
    }

    /// Asks the service of the module of the device, when it is one's: three atomic operations,
    /// and a wake only when nothing was asked yet. No allocation, no lock. Every path that
    /// queues a request of retirement, or puts one back aside, outside a service point calls it
    /// after the request is in, never before, so that the service it runs sees the request.
    pub(crate) fn ask_service(&self) {
        if let Some(requester) = &self.requester {
            requester.request();
        }
    }

    /// `gpu.epoch.stall_ms` as it holds now.
    pub(crate) fn stall_ms(&self) -> u32 {
        // Relaxed: a value of a setting, read alone.
        self.stall_ms.load(Ordering::Relaxed)
    }

    /// From this size on, a resource has an allocation of its own.
    pub(crate) fn dedicated_min_bytes(&self) -> u64 {
        // Relaxed: a value of a setting, read alone; it orders nothing.
        self.dedicated_min.load(Ordering::Relaxed)
    }

    /// One object that named the object of `kind` and `handle` is released: an object parked
    /// on its dependants whose last one this was goes back aside, into the place it kept, and
    /// asks the service of the module, which gives it back. Outside a service point (a creation
    /// refused, which gives its dependant back), that ask is the only one; inside one, it falls
    /// with the ask of the service point for what is left, on the same word, and runs no lot
    /// more. From any thread; one atomic subtraction, and for the last one of a parked object
    /// one push and the three atomic operations of the ask.
    pub(crate) fn dependant_left(&self, kind: RetiredKind, handle: RawHandle) {
        let returned = match kind {
            RetiredKind::Buffer => self.buffers.drop_dependant(handle),
            RetiredKind::Texture => self.textures.drop_dependant(handle),
            RetiredKind::Heap => self.heaps.drop_dependant(handle),
            RetiredKind::View | RetiredKind::Sampler | RetiredKind::Pipeline => false,
        };
        if returned {
            if kind != RetiredKind::Heap {
                // Relaxed: a count shown; it came in before the parking whose exchange this
                // departure followed, so it never goes under zero.
                self.waiting_on_views.fetch_sub(1, Ordering::Relaxed);
            }
            self.put_aside(Retired { kind, handle });
            self.ask_service();
        }
    }
}

/// Says in the journal each table the limit of the card brought under the size asked, by its
/// setting or by its rule: once per opening, off the frame.
fn say_card_limited(sizes: &ObjectSizes) {
    let limited = [
        (
            GpuTableSettings::RESOURCE_SLOTS.name(),
            sizes.card_limited.resource_slots,
            sizes.resource_slots,
        ),
        (
            GpuTableSettings::SAMPLER_SLOTS.name(),
            sizes.card_limited.sampler_slots,
            sizes.sampler_slots,
        ),
    ];
    for (key, asked, limit) in limited {
        if let Some(asked) = asked {
            journal!(
                warn,
                GPU_CHANNEL,
                "{} asks {} cases; the card holds {}, the table takes them",
                key,
                asked,
                limit
            );
        }
    }
}

/// The kind and the handle of the resource a view names.
pub(crate) fn retired_of(resource: ViewResource) -> (RetiredKind, RawHandle) {
    match resource {
        ViewResource::Buffer(buffer) => (RetiredKind::Buffer, buffer.raw()),
        ViewResource::Texture(texture) => (RetiredKind::Texture, texture.raw()),
    }
}

impl GpuDevice {
    /// Gives the device what asks the service of its module, once, just after its opening and
    /// before it is shared: from then on a destruction asks it, so does a service point that
    /// moved a request forward while some wait, and so does every other path that queues a
    /// request or puts one back aside outside a service point (an object parked on its
    /// dependants given back by a creation refused, a block its first range refused). A device
    /// opened outside a module has none; its owner serves it itself.
    pub(crate) fn set_service_requester(&mut self, requester: ServiceRequester) {
        self.objects.requester = Some(requester);
    }

    /// The buffers and textures retiring that wait on their views, at no cost per service
    /// point: `retire.waiting_on_views` of `gpu.status`. One atomic load.
    pub fn waiting_on_views(&self) -> u32 {
        // Relaxed: a count shown, never a proof.
        self.objects.waiting_on_views.load(Ordering::Relaxed)
    }

    /// The cases of names of its tables exhausted since the opening, their generation at its
    /// end, which serve no more: `retire.exhausted_slots` of `gpu.status`. Five atomic loads.
    pub fn exhausted_slots(&self) -> u32 {
        let objects = &self.objects;
        [
            objects.buffers.exhausted_count(),
            objects.textures.exhausted_count(),
            objects.heaps.exhausted_count(),
            objects.views.exhausted_count(),
            objects.samplers.exhausted_count(),
        ]
        .into_iter()
        .fold(0, u32::saturating_add)
    }

    /// Takes `gpu.epoch.stall_ms` and `gpu.epoch.background_stall_ms`, which take effect at once:
    /// the next service point compares the epochs held to them, and the watcher brings its
    /// deadline of service within the first from its next turn. Values from the registry, within
    /// their ranges.
    pub(crate) fn set_epoch_delays(&self, stall_ms: u32, background_stall_ms: u32) {
        let objects = &self.objects;
        // Relaxed: values of settings, each read alone.
        objects.stall_ms.store(stall_ms, Ordering::Relaxed);
        objects
            .background_stall_ms
            .store(background_stall_ms, Ordering::Relaxed);
        self.watch.set_stall_ms(stall_ms);
    }

    /// The epochs as the last service point that read them found them, for `gpu.status`: how long
    /// they had been held, in milliseconds (0 when they advanced or nothing was read), the
    /// batches open that held them, those of the background, and the epochs said by
    /// `gpu.epoch_stalled` since the opening. Four atomic loads.
    pub(crate) fn epoch_reading(&self) -> [u64; EPOCH_READINGS] {
        let objects = &self.objects;
        // Relaxed: counts shown, never a proof.
        [
            objects.epochs_held_ns.load(Ordering::Relaxed) / NS_PER_MS,
            objects.epochs_open.load(Ordering::Relaxed),
            objects.epochs_open_background.load(Ordering::Relaxed),
            objects.epoch_stalls.load(Ordering::Relaxed),
        ]
    }

    /// Weighs the hold of the epochs a service point read
    /// (`docs/specs/P2-fenetre-carte-graphique-et-affichage/010-carte-graphique/018-gpu-reglages.md`
    /// §9, "Réglages"): its delay is `gpu.epoch.stall_ms` while a batch of an image is open, else
    /// `gpu.epoch.background_stall_ms`; held past it, an epoch never said is said once, and given
    /// back; held within it, the watcher asks the service at the instant it passes. A note without
    /// a hold changes nothing but the reading. No allocation, no lock.
    fn weigh_epoch_hold(&self, hold: Option<EpochHold>) -> Option<EpochHold> {
        let objects = &self.objects;
        // Relaxed: counts shown, never a proof.
        objects
            .epochs_held_ns
            .store(hold.map_or(0, |hold| hold.held.0), Ordering::Relaxed);
        objects
            .epochs_open
            .store(hold.map_or(0, |hold| hold.open_batches), Ordering::Relaxed);
        objects.epochs_open_background.store(
            hold.map_or(0, |hold| hold.open_background),
            Ordering::Relaxed,
        );
        let hold = hold?;
        let delay_ms = if hold.by_an_image() {
            objects.stall_ms()
        } else {
            // Relaxed: a value of a setting, read alone.
            objects.background_stall_ms.load(Ordering::Relaxed)
        };
        let delay = NanoDuration::from_millis(u64::from(delay_ms)).0;
        if hold.held.0 > delay {
            let said = hold.epoch.saturating_add(1);
            // Relaxed: one service point at a time reads and writes it, under the lock of the
            // head; `fetch_max` keeps it from ever going back.
            if objects.epoch_said.fetch_max(said, Ordering::Relaxed) < said {
                objects.epoch_stalls.fetch_add(1, Ordering::Relaxed);
                return Some(hold);
            }
            return None;
        }
        let left = Duration::from_nanos(delay - hold.held.0);
        let now = Instant::now();
        if let Some(at) = now.checked_add(left) {
            self.watch.ask_service_at(at, self.backend_ref());
        }
        None
    }

    /// Its upload ring.
    pub fn upload_ring(&self) -> &UploadRing {
        &self.objects.upload
    }

    /// Takes `gpu.heap.dedicated_min_bytes` and `gpu.heap.dedicated_min_permille`, which take
    /// effect at once: the first empty, the rule, the share `permille` of a block.
    ///
    /// # Errors
    ///
    /// `gpu.setting_out_of_range` for a value or a share outside the bounds of its
    /// declaration, which a code that does not go through the registry alone can give:
    /// nothing changed.
    pub fn set_dedicated_min_bytes(
        &self,
        value: Option<u64>,
        permille: u32,
    ) -> Result<(), GpuError> {
        let objects = &self.objects;
        let bytes = dedicated_min_rule(value, permille, objects.sizes.block_bytes)?;
        // Relaxed: a value of a setting, read alone by the next creation.
        objects.dedicated_min.store(bytes, Ordering::Relaxed);
        Ok(())
    }

    /// Destroys `object`, from any thread: its handle is refused from now on, and the object is
    /// given back at a service point once every queue passed it. Its views are not destroyed:
    /// a resource still named waits on them, at no cost per service point. In this order: its
    /// place is taken, its word marked, the realization told (`retire`), and only then its
    /// request enters the queue of retirements, so that no service point asks the release of
    /// an object the realization has not marked. Accepted, it asks the service of the module of
    /// the device, when it is one's. A sampler asked several times leaves at the last of its
    /// destructions: each one before gives a use back and nothing else, its handle still live.
    /// No lock, no allocation: one compare-exchange for its place, one on the word of its handle,
    /// one indirect call, one push, and the three atomic operations of the ask, with a wake only
    /// when nothing was asked yet.
    ///
    /// # Errors
    ///
    /// `gpu.stale_handle` for an object gone, `gpu.already_retiring` for one destroyed already
    /// (nothing marked); `gpu.retire_full` when the queue of retirements is full (nothing
    /// marked: destroy it again after the next service point, or raise `gpu.retire.capacity`);
    /// what the realization refused: the mark undone and the place given back, the object
    /// live, nothing queued; `gpu.usage_mismatch` for a block of the device's own heaps, which
    /// the device gives back itself (nothing changed).
    pub fn destroy(&self, object: DeviceObject) -> Result<(), GpuError> {
        if let DeviceObject::Heap(heap) = object {
            let objects = &self.objects;
            let live = || {
                objects
                    .heaps
                    .word(heap.raw())
                    .is_some_and(|(_, word)| state_of(word) == LIVE)
            };
            // The word first (acquire), then the flag (acquire), then the word again if the
            // flag is raised. The flag read is that of this generation, or of a later one. A
            // later one was stored (release) after the take of the slot, which follows its
            // return, so reading it makes the return happen before the word read again: that
            // read sees the slot past this generation, and the mark refuses it by its name.
            // A flag lowered refuses nothing: the mark judges by the generation.
            if live() {
                #[cfg(test)]
                objects.blocks.between_word_and_flag.run(self);
                if objects.blocks.is_block_for_destroy(heap.raw().index()) && live() {
                    return Err(GpuError::UsageMismatch {
                        what: "a destruction of a block of the device's own",
                    });
                }
            }
        }
        if self.retire_object(object)? {
            // Accepted: the service of the module gives it back once every queue passed it.
            self.objects.ask_service();
        }
        Ok(())
    }

    /// Destroys `object` as `destroy` does, a block of the device's own heaps included: what
    /// the device calls itself when it gives a block back. True when the object leaves; false for
    /// a sampler another use still holds, which stays live, nothing queued.
    pub(crate) fn retire_object(&self, object: DeviceObject) -> Result<bool, GpuError> {
        let objects = &self.objects;
        objects.take_place()?;
        let (kind, handle, marked) = match object {
            DeviceObject::Buffer(id) => (
                RetiredKind::Buffer,
                id.raw(),
                objects.buffers.mark(id.raw(), "buffer"),
            ),
            DeviceObject::Texture(id) => (
                RetiredKind::Texture,
                id.raw(),
                objects.textures.mark(id.raw(), "texture"),
            ),
            DeviceObject::Heap(id) => (
                RetiredKind::Heap,
                id.raw(),
                objects.heaps.mark(id.raw(), "heap"),
            ),
            DeviceObject::View(id) => (
                RetiredKind::View,
                id.raw(),
                objects.views.mark(id.raw(), "view"),
            ),
            DeviceObject::Sampler(id) => {
                let left = objects.samplers.leave(id.raw(), "sampler").transpose();
                let Some(marked) = left else {
                    objects.give_place_back();
                    return Ok(false);
                };
                (RetiredKind::Sampler, id.raw(), marked)
            }
        };
        let refused = match marked {
            Ok(native) => match self.backend_ref().retire(native) {
                Ok(()) => {
                    // It holds a place: the queue holds every place, it never refuses.
                    let _ = objects.retiring.push(Retired { kind, handle });
                    return Ok(true);
                }
                Err(error) => {
                    match object {
                        DeviceObject::Buffer(_) => objects.buffers.unmark(handle),
                        DeviceObject::Texture(_) => objects.textures.unmark(handle),
                        DeviceObject::Heap(_) => objects.heaps.unmark(handle),
                        DeviceObject::View(_) => objects.views.unmark(handle),
                        DeviceObject::Sampler(_) => objects.samplers.unmark(handle),
                    }
                    error
                }
            },
            Err(error) => error,
        };
        objects.give_place_back();
        Err(refused)
    }

    /// Gives the pipeline `id` back
    /// (`docs/specs/P2-fenetre-carte-graphique-et-affichage/010-carte-graphique/009-gpu-lectures-gpu-vers-processeur-ex.md`
    /// §3.14): its slot reads "released" at once, its generation advanced, so that every handle of
    /// before is `gpu.stale_handle`; its native object is given back by the queue of the
    /// retirements, after the last submission that may bind it, as a buffer is, never in the middle
    /// of an image, and its memory leaves its account then. The order is that of `destroy`: a place
    /// of `gpu.retire.capacity` taken first, then the mark and the retirement by the realization,
    /// then the request queued. A pipeline whose creation failed holds no native object: freed at
    /// once. Off the image.
    ///
    /// # Errors
    ///
    /// `gpu.pipeline_in_use` while its creation runs or while a pipeline held names it as a
    /// fallback; `gpu.stale_handle` for a handle no slot holds; `gpu.retire_full` when the queue
    /// of the retirements is full; what the realization refused. Nothing changed then.
    pub fn release_pipeline(&self, id: PipelineId) -> Result<(), GpuError> {
        let objects = &self.objects;
        objects.take_place()?;
        let released = self
            .pipelines
            .shared
            .table
            .release(id, |native| self.backend_ref().retire(native));
        match released {
            Ok(ReleaseStep::Retiring(handle)) => {
                // It holds a place: the queue holds every place, it never refuses.
                let _ = objects.retiring.push(Retired {
                    kind: RetiredKind::Pipeline,
                    handle,
                });
                // Queued first, then said and the service asked, so that the service point it
                // runs sees the request.
                self.say_given_back();
                Ok(())
            }
            Ok(ReleaseStep::Freed) => {
                // No native object: the place is not used, the slot free already.
                objects.give_place_back();
                self.say_given_back();
                Ok(())
            }
            // Refused: the place is not used.
            Err(refused) => {
                objects.give_place_back();
                Err(refused)
            }
        }
    }

    /// A pipeline was given back: its fallbacks lost a user, or its slot is free. The watchers of
    /// the ends are woken once, at the next service point of the objects, for every pipeline given
    /// back until then, so that a module retries what waited for that (a fallback to give back, a
    /// creation refused by a full table), never by a period.
    fn say_given_back(&self) {
        self.pipelines
            .shared
            .given_back
            .store(true, Ordering::Release);
        self.objects.ask_service();
    }

    /// The work of the service point on the objects: the proof moved forward, the budget read
    /// and the pressure classed (the empty blocks given back under a critical one), then the
    /// releases, the requests aside first, then the head of the queue until its first refusal.
    /// An object parked on its dependants is not read. One service point at a time: a second
    /// call meanwhile returns at once. On the device of a module, it asks the next one when it
    /// moved a request forward while some wait. No allocation.
    pub fn serve_objects(&self) -> ServiceReport {
        let objects = &self.objects;
        let Some(mut held) = objects.held.try_locked() else {
            // Another service point runs: it says what waits; until then, the last known.
            return ServiceReport {
                waiting: objects.last_waiting.load(Ordering::Relaxed),
                ..ServiceReport::default()
            };
        };
        let backend = self.backend_ref();
        let note = backend.service();
        // A resource made ready asks the next image, once per service point.
        self.ask_image_if_made_ready(note.made_ready);
        if let Some(refusal) = note.growth_refused {
            self.image.say_growth_refused(refusal);
        }
        let mut report = ServiceReport {
            budget: objects.budget.read(backend.memory()),
            epoch_stalled: self.weigh_epoch_hold(note.epochs_held),
            ..ServiceReport::default()
        };
        // Under a critical pressure, a trim only once a block became empty since the last
        // one, or one was left open: one exchange otherwise.
        if objects.budget.pressure() == MemoryPressure::Critical && objects.blocks.take_emptied() {
            report.trim = self.trim(false);
        } else if objects.blocks.take_surplus() {
            self.trim_surplus();
        }
        for _ in 0..objects.aside.len() {
            let Some(request) = objects.aside.pop() else {
                break;
            };
            match self.attempt(request) {
                Attempt::Released => report.released += 1,
                Attempt::Parked => {}
                Attempt::Nulled => {
                    report.nulled += 1;
                    objects.put_aside(request);
                }
                Attempt::Aside | Attempt::Waiting => objects.put_aside(request),
            }
        }
        while let Some(request) = held.take().or_else(|| objects.retiring.pop()) {
            match self.attempt(request) {
                Attempt::Released => report.released += 1,
                Attempt::Parked => {}
                Attempt::Nulled => {
                    report.nulled += 1;
                    objects.put_aside(request);
                }
                Attempt::Aside => objects.put_aside(request),
                Attempt::Waiting => {
                    *held = Some(request);
                    break;
                }
            }
        }
        if report.released != 0 {
            // Release: the steps of the queues done for these requests happen before a
            // destruction that takes one of their places (acquire).
            objects.places.fetch_sub(report.released, Ordering::AcqRel);
        }
        let waiting = objects.retiring.len() + objects.aside.len() + usize::from(held.is_some());
        report.waiting = t3dd_base::saturated_u32(waiting);
        // Relaxed: a count shown, never a proof of anything.
        objects
            .last_waiting
            .store(report.waiting, Ordering::Relaxed);
        // What moved forward asks the next service point for what is left: each request is
        // nulled at most once and released once, so at most two asks per request. What only
        // waits for the card asks nothing here, so that no service point turns in a loop.
        if report.released.saturating_add(report.nulled) != 0 && report.waiting != 0 {
            objects.ask_service();
        } else if report.released != 0 && objects.blocks.has_surplus() {
            // A block these releases emptied goes back at the next service point, asked here: at
            // rest, no other comes.
            objects.ask_service();
        } else if (report.released != 0 || report.trim != TrimReport::default())
            && objects.upload.holds_a_growth()
        {
            // The memory was read before these releases: the next service point reads what they left
            // for the upload ring, asked here as above.
            objects.ask_service();
        }
        // Pipelines given back since the last service point: the watchers of the ends woken once.
        let shared = &self.pipelines.shared;
        if shared.given_back.swap(false, Ordering::AcqRel) {
            shared.ends.wake_all(true);
        }
        report
    }

    /// One try of the release of `request`, out of its queue: it leaves for good when it is
    /// released.
    fn attempt(&self, request: Retired) -> Attempt {
        let objects = &self.objects;
        let handle = request.handle;
        let found = match request.kind {
            RetiredKind::Buffer => objects.buffers.retiring(handle),
            RetiredKind::Texture => objects.textures.retiring(handle),
            RetiredKind::Heap => objects.heaps.retiring(handle),
            RetiredKind::View => objects.views.retiring(handle),
            RetiredKind::Sampler => objects.samplers.retiring(handle),
            // A pipeline names nothing and nothing names it: no dependant.
            RetiredKind::Pipeline => self
                .pipelines
                .shared
                .table
                .releasing(handle)
                .map(|native| (native, 0)),
        };
        let Some((native, dependants)) = found else {
            return Attempt::Released;
        };
        if dependants != 0 {
            let resource = matches!(request.kind, RetiredKind::Buffer | RetiredKind::Texture);
            // Counted before it parks, so that the departure of its last view, which counts it
            // out, always comes after.
            if resource {
                // Relaxed: a count shown; its departure follows the exchange of the parking.
                objects.waiting_on_views.fetch_add(1, Ordering::Relaxed);
            }
            let parked = match request.kind {
                RetiredKind::Buffer => objects.buffers.park(handle),
                RetiredKind::Texture => objects.textures.park(handle),
                RetiredKind::Heap => objects.heaps.park(handle),
                RetiredKind::View | RetiredKind::Sampler | RetiredKind::Pipeline => false,
            };
            if parked {
                return Attempt::Parked;
            }
            if resource {
                objects.waiting_on_views.fetch_sub(1, Ordering::Relaxed);
            }
        }
        let case = matches!(request.kind, RetiredKind::View | RetiredKind::Sampler);
        match self.backend_ref().release(native) {
            Ok(Released::Gone) => {}
            Ok(Released::Nulled) if case => return Attempt::Nulled,
            Err(NotYet) if case => return Attempt::Aside,
            // An object without a case said nulled breaks the contract of the realization: it
            // waits at the head, never released on that word.
            Ok(Released::Nulled) | Err(NotYet) => return Attempt::Waiting,
        }
        match request.kind {
            RetiredKind::Buffer => {
                if let Some(info) = objects.buffers.release(handle) {
                    self.give_backing(info.resource());
                }
            }
            RetiredKind::Texture => {
                if let Some(info) = objects.textures.release(handle) {
                    self.give_backing(info.resource());
                }
            }
            RetiredKind::Heap => {
                if let Some(info) = objects.heaps.release(handle) {
                    objects.budget.give(info.taken);
                }
            }
            RetiredKind::View => {
                if let Some(view) = objects.views.release(handle) {
                    let (kind, resource) = retired_of(view.resource);
                    objects.dependant_left(kind, resource);
                }
            }
            RetiredKind::Sampler => {
                objects.samplers.release(handle);
            }
            RetiredKind::Pipeline => {
                self.pipelines.shared.table.released(handle);
                // Its slot free: a creation refused by a full table may be asked again, said once
                // at the end of this service point.
                self.pipelines
                    .shared
                    .given_back
                    .store(true, Ordering::Release);
            }
        }
        Attempt::Released
    }
}

#[cfg(test)]
pub(crate) mod tests;
