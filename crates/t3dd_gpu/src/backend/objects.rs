//! The part of the contract of a backend that makes, retires and releases the native objects
//! of a device, and reads its counters and its memory. `t3dd_gpu` keeps the order (whom to ask,
//! when); the realization keeps the proof (a native object the GPU may still see is never
//! released). Every method is one indirect call of the one trait object of the device.

use t3dd_base::NanoDuration;
pub use t3dd_gpu_words::{Footprint, RegionOutcome};

use crate::binding::{SamplerDesc, ViewDesc};
use crate::memory::kinds::{BufferDesc, HeapDesc, TextureDesc};
use crate::memory::upload_bytes::UploadBytes;
use crate::model::error::GpuError;
use crate::model::handles::{BindIndex, SamplerIndex};

/// A native object of a realization: its rank in the realization's table, its generation
/// there, and the device that made it. Only the realization reads its parts.
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
pub struct NativeSlot {
    rank: u32,
    generation: u32,
    device: u32,
}

impl NativeSlot {
    /// The slot `rank` of the generation `generation`, of the device `device` (the low bits of
    /// the realization's own identifier of the device).
    pub const fn new(rank: u32, generation: u32, device: u32) -> Self {
        Self {
            rank,
            generation,
            device,
        }
    }

    /// Its rank in the table of the realization.
    pub const fn rank(self) -> u32 {
        self.rank
    }

    /// Its generation: changed at each release of the rank.
    pub const fn generation(self) -> u32 {
        self.generation
    }

    /// The device that made it.
    pub const fn device(self) -> u32 {
        self.device
    }
}

/// A native queue of a device: its index among the queues the device opened, checked by the
/// realization against their count.
#[derive(Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord, Debug)]
pub struct NativeQueue(pub u32);

/// A release refused for now: the GPU may still see the object, or another object still
/// names it. Nothing was released; ask again at a later service point.
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
pub struct NotYet;

/// What a release did, so that the service point knows it moved a request forward.
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
pub enum Released {
    /// The object is destroyed, or was already: its slot may be taken again.
    Gone,
    /// The neutral value is written into the case of a view or a sampler: the object waits
    /// for a second call, once the counters read at this writing are reached. Never said of
    /// an object that has no case.
    Nulled,
}

/// Where a native resource is placed: a native heap and an offset in it.
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
pub struct NativePlacement {
    /// The heap.
    pub heap: NativeSlot,
    /// The offset, in bytes: a multiple of the alignment the footprint gives.
    pub offset: u64,
}

/// What a device is asked to make.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum CreateRequest<'a> {
    /// A heap.
    Heap(&'a HeapDesc),
    /// A buffer, placed or of its own allocation.
    Buffer {
        /// What it is.
        desc: &'a BufferDesc,
        /// Where it is placed; `None`: an allocation of its own.
        at: Option<NativePlacement>,
        /// The mark of the upload ring: the processor writes it by slices, so the GPU never
        /// does. Only the upload ring of the device sets it; a marked buffer that asks a use
        /// the GPU writes by is refused (`gpu.usage_mismatch`).
        upload_ring: bool,
    },
    /// A texture, placed or of its own allocation.
    Texture {
        /// What it is.
        desc: &'a TextureDesc,
        /// Where it is placed; `None`: an allocation of its own.
        at: Option<NativePlacement>,
    },
    /// A view, written by the realization itself into its case of the resource table; it
    /// keeps its resource alive until it is released.
    View {
        /// What it is.
        desc: &'a ViewDesc,
        /// The resource it names.
        resource: NativeSlot,
        /// Its case: taken from the free cases, never occupied.
        case: BindIndex,
    },
    /// A view a shader reads one region of the upload ring by, written by the realization into its
    /// case of the resource table: never writable, the GPU only reads the ring. It keeps the buffer
    /// of the ring alive until it is released, in two calls, as any view.
    UploadView {
        /// The buffer of the ring, made with the mark of the upload ring and resident.
        ring: NativeSlot,
        /// The first byte of the region, a multiple of `GpuLimits::buffer_view_align_bytes`.
        offset: u64,
        /// The bytes of the region, at most `GpuLimits::buffer_view_bytes`.
        bytes: u64,
        /// Its case: taken from the free cases, never occupied.
        case: BindIndex,
    },
    /// A sampler, written by the realization into its case of the sampler table.
    Sampler {
        /// What it is.
        desc: &'a SamplerDesc,
        /// Its case.
        case: SamplerIndex,
    },
}

/// A resource whose footprint in a heap is asked.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum ResourceDesc<'a> {
    /// A buffer.
    Buffer(&'a BufferDesc),
    /// A texture.
    Texture(&'a TextureDesc),
    /// A heap: what the API makes for its bytes.
    Heap(&'a HeapDesc),
}

/// What a service point did that the layer says: one refusal, one hold of the epochs and
/// whether it made a resource ready, returned by value.
#[must_use]
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct ServiceNote {
    /// The growth of the reserves of image tried at this service point and refused.
    pub growth_refused: Option<GrowthRefusal>,
    /// The epochs have not advanced at this service point, held at `epoch` for `held` by the
    /// batches open; `None` when they advanced, when nothing was read at this service point, and
    /// for a realization that keeps no epochs. `None` never says a hold ended.
    pub epochs_held: Option<EpochHold>,
    /// This service point made ready at least one resource a pass of an image may name (a
    /// buffer or a texture of the table of objects), which a caller read `AwaitingResidency`
    /// before; a ring of reading back, a heap or a region of upload never sets it. False for a
    /// realization whose resources are ready at their creation.
    pub made_ready: bool,
}

/// The epochs of a realization held back by batches open (`docs/specs/P2-fenetre-carte-graphique-et-affichage/010-carte-graphique/008-gpu-duree-de-vie-rendre-apres-le-co.md` §3.12 point 3,
/// `docs/specs/P2-fenetre-carte-graphique-et-affichage/010-carte-graphique/001-gpu-sommaire-et-validation.md` line 2): since `held`, measured by the realization from the instant it saw them
/// stop, they have not advanced past `epoch`.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct EpochHold {
    /// The epoch held.
    pub epoch: u64,
    /// How long it has been held.
    pub held: NanoDuration,
    /// The batches open that hold it.
    pub open_batches: u64,
    /// Those of them that are background batches.
    pub open_background: u64,
}

impl EpochHold {
    /// Whether a batch of an image is among those that hold it: its delay is then the one of an
    /// image, else the one of the background.
    pub const fn by_an_image(&self) -> bool {
        self.open_batches > self.open_background
    }
}

/// A growth of the reserves of image refused at a service point.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct GrowthRefusal {
    /// The parts wanted.
    pub wanted: u32,
    /// The refusal of the API, by its code.
    pub error: GpuError,
}

/// The memory of the device as the system reads it now.
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
pub struct MemoryReading {
    /// The memory the system lets the engine keep resident, in bytes.
    pub budget_bytes: u64,
    /// What the process holds of it, in bytes; `None` while the system does not say it, never
    /// a zero that would pass for a reading. What the engine took, it counts itself.
    pub used_bytes: Option<u64>,
}

/// The table of the native objects of the device, as the realization reads it now: the reading of
/// `gpu.status` (`native_table`). A snapshot, read when it is asked, off the image.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Default)]
pub struct NativeTableReading {
    /// The slots of the table: its capacity.
    pub slots: u64,
    /// The slots whose generations are spent: never given back, they serve no more.
    pub spent_slots: u64,
    /// The epoch the device reached, every object retired at it or before given back at the
    /// next release; `None` for a realization that keeps no epochs.
    pub reached_epoch: Option<u64>,
}

/// A wait on a native queue of this device: until the GPU reaches `value` on `queue`. The
/// realization checks the queue against its count and the value against what was submitted
/// there.
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
pub struct NativeWait {
    /// The queue.
    pub queue: NativeQueue,
    /// The value.
    pub value: u64,
}

/// The objects of a device: made, retired, released after the counters, and read. No method
/// has a body of its own: a realization that forgets one does not compile.
///
/// What every realization holds, so that the layer stays right whatever it runs on: each
/// method says it below. And when the realization is dropped, it gives back every native
/// object it still holds, released or not, once the single wait of the closing is done; only
/// what that wait counts kept survives the device. The layer never gives back an object still
/// live at the closing (the ring, the blocks, the objects their owners hold): the drop does.
pub trait ObjectBackend: Send + Sync {
    /// Makes a native object; a view or a sampler is written into its case by the realization
    /// itself, which refuses an occupied case. Off the frame, or at the service point. A
    /// resource placed in a heap keeps that heap alive until the resource is released, as a
    /// view keeps its resource.
    ///
    /// # Errors
    ///
    /// What the description or the API refused, by its code: nothing is made, no case
    /// written, no dependant taken, nothing to give back.
    fn create(&self, request: &CreateRequest<'_>) -> Result<NativeSlot, GpuError>;

    /// Marks `slot` retiring: a batch encoded from now on that names it is refused. It notes
    /// now, on every native queue of the device, the last value submitted there: the slot is
    /// released only once each queue reached its own. From any thread; the layer calls it
    /// before the request enters its queue.
    ///
    /// # Errors
    ///
    /// `gpu.wrong_device` for a slot of another device; `gpu.stale_handle` for one of another
    /// generation; `gpu.already_retiring` for a slot already retiring: nothing is marked and
    /// nothing noted.
    fn retire(&self, slot: NativeSlot) -> Result<(), GpuError>;

    /// Releases `slot`, retired, once every queue reached the value `retire` noted on it and
    /// no other object names the slot. A view or a sampler is released in two calls: the
    /// first writes the neutral value into its case and gives `Released::Nulled`, a later one
    /// destroys the object and gives `Released::Gone`. Every other object is destroyed in one
    /// call, `Released::Gone`. At the service point, in the order of the retirements. A slot of
    /// another device or of another generation gives `Released::Gone` and nothing is done.
    ///
    /// # Errors
    ///
    /// `NotYet` while the proof is missing, and for a slot whose `retire` has not returned
    /// `Ok` (live, or being marked): nothing is released.
    fn release(&self, slot: NativeSlot) -> Result<Released, NotYet>;

    /// Once per service point, before the releases: moves the proof of the releases forward
    /// without ever waiting for the GPU; it reads only what the GPU has already reached. It
    /// also frees the abandoned cases of reading back whose writer is done, never waiting.
    ///
    /// A growth of the reserves of image refused is returned once per number of parts wanted,
    /// and tried again only when more parts are wanted or a native object was destroyed since;
    /// never at each service point.
    ///
    /// `epochs_held`: the epochs have not advanced at this service point, held at `epoch` for
    /// `held` by the batches open; `None` when they advanced, when nothing was read at this
    /// service point, and for a realization that keeps no epochs.
    fn service(&self) -> ServiceNote;

    /// Whether `slot` is resident, so that a batch may name it: one load of its word of state.
    fn is_ready(&self, slot: NativeSlot) -> bool;

    /// The highest value the GPU reached on `queue`: one atomic load.
    fn completed(&self, queue: NativeQueue) -> u64;

    /// What `resource` takes in a heap: off the frame, before it is placed.
    ///
    /// # Errors
    ///
    /// What the description refused, by its code.
    fn footprint(&self, resource: ResourceDesc<'_>) -> Result<Footprint, GpuError>;

    /// The bytes the API made for the heap `heap`, at least those asked: off the image, after
    /// its `create`; a reading of the table.
    ///
    /// # Errors
    ///
    /// `gpu.wrong_device` for a slot of another device; `gpu.stale_handle` for one of another
    /// generation; `gpu.usage_mismatch` for a slot that is not a heap.
    fn heap_bytes(&self, heap: NativeSlot) -> Result<u64, GpuError>;

    /// The budget of the memory and its use, read now: at the service point.
    fn memory(&self) -> MemoryReading;

    /// Opens `region` of the upload ring once `after` is reached (`None`: a region never
    /// submitted) and no slice of its turn before is alive, its position back at zero;
    /// otherwise `NotYet`, nothing changed, nothing waited. With `None`, a region already open
    /// gives `Opened`, its position and its slices kept. At the service point, or by the thread
    /// of the image that holds `region`: two threads never open one region at once, but may open two
    /// different ones; the realization stays sound whoever calls it.
    ///
    /// # Errors
    ///
    /// `gpu.out_of_bounds` for a region or a queue the device has not; a wait on a value not
    /// submitted, by its code.
    fn open_upload_region(
        &self,
        region: u32,
        after: Option<NativeWait>,
    ) -> Result<RegionOutcome, GpuError>;

    /// Takes a slice of `bytes` of the open region `region`, lends it to `write` for the time
    /// of the call, gives it back, and returns its offset in the ring's buffer, a multiple of
    /// `GpuLimits::upload_align_bytes` of its own profile. Two slices never overlap, and a
    /// region never opens again while one of its slices is alive. `write` receives the slice
    /// as an `UploadBytes`, which writes only initialized bytes (a realization wraps its mapped
    /// memory by `UploadBytes::mapped`). `write` never calls the ring again: a slice is lent
    /// for the time of the call only. From any thread, without a lock on the path of an
    /// image, nothing per byte.
    ///
    /// # Errors
    ///
    /// `gpu.upload_full` with the bytes asked and those left, the position unchanged and
    /// `write` not called; `gpu.usage_mismatch` for a region not open; `gpu.out_of_bounds`.
    fn upload_write(
        &self,
        region: u32,
        bytes: u64,
        write: &mut dyn FnMut(&mut UploadBytes<'_>),
    ) -> Result<u64, GpuError>;

    /// The bytes taken in the current turn of `region`, padding included: one atomic load. At
    /// the service point, or by the thread of the image that opens `region`.
    ///
    /// # Errors
    ///
    /// `gpu.out_of_bounds` for a region the ring has not.
    fn upload_taken(&self, region: u32) -> Result<u64, GpuError>;

    /// Whether no slice of the current ring is alive: what [`Self::switch_upload_ring`] asks to
    /// open, read before the layer makes the new buffer, so that none is made that could not
    /// serve. The switch alone decides: a slice taken meanwhile still makes it say `NotYet`. At
    /// the service point: one atomic load per region, nothing changed.
    fn upload_idle(&self) -> bool;

    /// Takes its slices from `ring` from now on: a buffer the layer just made by `create`,
    /// with the mark of the upload ring, of the regions times the bytes of a region. `Opened`:
    /// every region of `ring` is closed and never submitted (each opens by
    /// `open_upload_region(region, None)`); the old ring gives no slice any more and keeps its
    /// memory until its native object is released. `NotYet`: a slice of the current ring is
    /// alive, nothing changed. At the service point only, by one thread; the realization stays
    /// sound whoever calls it.
    ///
    /// # Errors
    ///
    /// `gpu.usage_mismatch` for a buffer without the mark of the upload ring, and for the ring it
    /// takes its slices from already: a ring left never serves again, and the one in use is never
    /// switched to; nothing changed. `gpu.stale_handle`.
    fn switch_upload_ring(&self, ring: NativeSlot) -> Result<RegionOutcome, GpuError>;

    /// Its table of native objects now: its slots, those whose generations are spent, and the
    /// epoch reached where it keeps epochs. A few atomic loads, without allocation, off the
    /// image: `gpu.status` reads it when it is called.
    fn native_table(&self) -> NativeTableReading;

    /// The word its boundary names the live object `slot` by in a declared entry, resolved once,
    /// when the entry is filled (`docs/specs/P2-fenetre-carte-graphique-et-affichage/010-carte-graphique/001-gpu-sommaire-et-validation.md`): the boundary reads the
    /// object again by its generation as it judges, so a word of an object gone since is refused
    /// there. 0 for a realization whose boundary judges nothing, or an object it has no word for.
    fn boundary_word(&self, _slot: NativeSlot) -> u64 {
        0
    }
}
