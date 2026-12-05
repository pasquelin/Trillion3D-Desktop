//! No allocation once warm (C-2): making resources in a block and of their own allocation, a
//! heap of its owner and a buffer placed in it, views of a texture and of a buffer, writing
//! cases of both tables, reading handles live, retiring and gone, taking slices of the upload
//! ring at their exact bytes and one it refuses, a region sealed that does not open yet,
//! writing a buffer of ranges, destroying everything, destructions refused, and releasing it at
//! the service point: a request at the head that waits, the heap (destroyed before the buffer
//! placed in it), the texture and the buffer (each destroyed before its view) parked out of
//! every queue and put back when what names them leaves, and, every other round, a critical
//! pressure that gives back the block a round emptied, which the next one opens again; a range
//! the region does not hold whole, sent in pieces, a range given back and written, a placement
//! in a block refused, a `retire` the realization refuses, and a service point that finds
//! another running, through a realization that wraps the reference backend. None of
//! it allocates on any thread of the process. The counting allocator of t3dd_alloc sees every
//! allocation of the process; one test in this program, so that no other test allocates while
//! its window is open.

use core::any::Any;
use core::sync::atomic::{AtomicBool, AtomicU32, Ordering};
use std::sync::{Arc, OnceLock, Weak};

use t3dd_alloc::counting::AllocationWindow;
use t3dd_alloc::{MemoryAccount, declare_account};
use t3dd_base::NanoDuration;
use t3dd_collections::{NameId, intern};
use t3dd_gpu::reference::{
    ALL_LINKS, ReferenceBackend, ReferenceDevice, simulated_adapter, simulated_profile,
};
use t3dd_gpu::{
    AdapterId, AdapterKind, ApiFamily, BatchList, BufferDesc, BufferUsage, CommandTape,
    CreateRequest, DeviceBackend, DeviceObject, DeviceOptions, DeviceSurfaceBackend, EncodeReport,
    FinalPath, FloorVerdict, Footprint, GpuAdapterInfo, GpuBackend, GpuCapabilities, GpuDevice,
    GpuError, GpuSystem, HandleTable, HeadCuts, HeapDesc, KeptBatch, KeptStale, MemoryKind,
    MemoryPressure, MemoryReading, NativeBatch, NativeQueue, NativeSlot, NativeWait, NotYet,
    ObjectBackend, Placement, QueueRole, RangeBuffer, ReadRingId, RegionOutcome, Released,
    ReserveCount, ResourceDesc, ResourceState, SamplerDesc, ServiceNote, SlotRead, SubmitBackend,
    SurfaceBackend, SurfaceDesc, SurfaceMaking, SurfaceTarget, TextureDesc, TextureFormat,
    TextureUsage, TimelinePoint, TrimReport, UploadBytes, ViewDesc, ViewResource, WaitOutcome,
};

t3dd_alloc::install_counting_allocator!();

/// The device of the program, which the realization below serves again from inside a service
/// point.
static DEVICE: OnceLock<Weak<GpuDevice>> = OnceLock::new();
/// Whether the next `retire` of the realization below is refused.
static REFUSE_RETIRE: AtomicBool = AtomicBool::new(false);
/// The service points asked from inside another, which found it running.
static NESTED: AtomicU32 = AtomicU32::new(0);

/// The reference backend, wrapped: its devices are those of the wrapper below.
struct Wrapped(ReferenceBackend);

impl GpuBackend for Wrapped {
    fn adapters(&mut self) -> Result<Vec<GpuAdapterInfo>, GpuError> {
        self.0.adapters()
    }

    fn open(
        &mut self,
        adapter: AdapterId,
        capabilities: &GpuCapabilities,
        options: &DeviceOptions,
    ) -> Result<Box<dyn DeviceBackend>, GpuError> {
        Ok(Box::new(WrappedDevice(self.0.open(
            adapter,
            capabilities,
            options,
        )?)))
    }

    fn as_any(&self) -> &dyn Any {
        self
    }
}

/// A device of the reference backend whose service asks a second service point of the device,
/// which finds the first running, and whose `retire` refuses once when asked: two paths no
/// realization of the engine takes on purpose, taken here on the thread of the program.
struct WrappedDevice(Box<dyn DeviceBackend>);

impl DeviceBackend for WrappedDevice {
    fn as_any(&self) -> &dyn Any {
        self.0.as_any()
    }

    fn set_watch_slice(&self, slice_us: u32) {
        self.0.set_watch_slice(slice_us);
    }
}

impl DeviceSurfaceBackend for WrappedDevice {
    fn create_surface(
        &self,
        target: &SurfaceTarget,
        desc: &SurfaceDesc,
        path: FinalPath,
        making: SurfaceMaking,
    ) -> Result<Box<dyn SurfaceBackend>, GpuError> {
        self.0.create_surface(target, desc, path, making)
    }

    fn on_main_thread(&self) -> bool {
        self.0.on_main_thread()
    }
}

impl SubmitBackend for WrappedDevice {
    fn encode(
        &self,
        block: &[&CommandTape],
        handles: &HandleTable<'_>,
        part: u32,
        cuts: HeadCuts,
        out: &mut NativeBatch,
    ) -> EncodeReport {
        self.0.encode(block, handles, part, cuts, out)
    }

    fn reserve_image_pools(&self, region: u32, parts: u32) -> Result<u32, GpuError> {
        self.0.reserve_image_pools(region, parts)
    }

    fn encode_kept(
        &self,
        tape: &CommandTape,
        handles: &HandleTable<'_>,
        queue: NativeQueue,
    ) -> Result<KeptBatch, GpuError> {
        self.0.encode_kept(tape, handles, queue)
    }

    fn submit(
        &self,
        queue: NativeQueue,
        batches: &mut BatchList,
        waits: &[NativeWait],
    ) -> Result<u64, GpuError> {
        self.0.submit(queue, batches, waits)
    }

    fn discard(&self, batches: &mut BatchList) -> Result<(), GpuError> {
        self.0.discard(batches)
    }

    fn verify_kept(&self, queue: NativeQueue, kept: &KeptBatch) -> Result<(), KeptStale> {
        self.0.verify_kept(queue, kept)
    }

    fn wait_any(&self, armed: &[NativeWait], timeout: NanoDuration) -> WaitOutcome {
        self.0.wait_any(armed, timeout)
    }

    fn cut_wait(&self) {
        self.0.cut_wait();
    }

    fn wake_wait(&self) {
        self.0.wake_wait();
    }

    fn create_readback_ring(&self, slots: u32, slot_bytes: u64) -> Result<ReadRingId, GpuError> {
        self.0.create_readback_ring(slots, slot_bytes)
    }

    fn release_readback_ring(&self, ring: ReadRingId) -> Result<(), GpuError> {
        self.0.release_readback_ring(ring)
    }

    fn read_slot(
        &self,
        ring: ReadRingId,
        slot: u32,
        read: &mut dyn FnMut(&[u8]),
    ) -> Result<SlotRead, GpuError> {
        self.0.read_slot(ring, slot, read)
    }

    fn abandon_slot(&self, ring: ReadRingId, slot: u32) -> Result<(), GpuError> {
        self.0.abandon_slot(ring, slot)
    }

    fn ring_ready(&self, ring: ReadRingId) -> bool {
        self.0.ring_ready(ring)
    }

    fn count_background_reserves(&self, queue: NativeQueue) -> ReserveCount {
        self.0.count_background_reserves(queue)
    }
}

impl ObjectBackend for WrappedDevice {
    fn create(&self, request: &CreateRequest<'_>) -> Result<NativeSlot, GpuError> {
        self.0.create(request)
    }

    fn retire(&self, slot: NativeSlot) -> Result<(), GpuError> {
        if REFUSE_RETIRE.swap(false, Ordering::Relaxed) {
            return Err(GpuError::NativeRefused {
                object: "a retirement",
            });
        }
        self.0.retire(slot)
    }

    fn release(&self, slot: NativeSlot) -> Result<Released, NotYet> {
        self.0.release(slot)
    }

    fn service(&self) -> ServiceNote {
        if let Some(device) = DEVICE.get().and_then(Weak::upgrade) {
            let nested = device.serve_objects();
            assert_eq!((nested.released, nested.trim), (0, TrimReport::default()));
            NESTED.fetch_add(1, Ordering::Relaxed);
        }
        self.0.service()
    }

    fn is_ready(&self, slot: NativeSlot) -> bool {
        self.0.is_ready(slot)
    }

    fn completed(&self, queue: NativeQueue) -> u64 {
        self.0.completed(queue)
    }

    fn footprint(&self, resource: ResourceDesc<'_>) -> Result<Footprint, GpuError> {
        self.0.footprint(resource)
    }

    fn heap_bytes(&self, heap: NativeSlot) -> Result<u64, GpuError> {
        self.0.heap_bytes(heap)
    }

    fn memory(&self) -> MemoryReading {
        self.0.memory()
    }

    fn open_upload_region(
        &self,
        region: u32,
        after: Option<NativeWait>,
    ) -> Result<RegionOutcome, GpuError> {
        self.0.open_upload_region(region, after)
    }

    fn upload_write(
        &self,
        region: u32,
        bytes: u64,
        write: &mut dyn FnMut(&mut UploadBytes<'_>),
    ) -> Result<u64, GpuError> {
        self.0.upload_write(region, bytes, write)
    }

    fn upload_taken(&self, region: u32) -> Result<u64, GpuError> {
        self.0.upload_taken(region)
    }

    fn switch_upload_ring(&self, ring: NativeSlot) -> Result<RegionOutcome, GpuError> {
        self.0.switch_upload_ring(ring)
    }
}

/// Rounds of warm-up: one, which opens the number of the block of each kind of memory, its
/// lists made the first time only; any other allocation made once would show.
const WARM_ROUNDS: u32 = 1;
/// Rounds counted, once warm.
const COUNTED_ROUNDS: u32 = 64;
/// The bytes of the range of a round that the region of its send does not hold whole.
const LARGE_RANGE_BYTES: u64 = 1_024;
/// The bytes of the small range marked after it.
const SHORT_RANGE_BYTES: u64 = 128;
/// The objects a round destroys.
const DESTROYED: u32 = 8;
/// Service points that release what a round destroyed once the GPU reached it: the requests of
/// the head and the neutral values of the views, then the views and the heap they put back,
/// then the texture and the buffer the views put back, then the trim of the block they emptied.
const SERVICE_POINTS: u32 = 4;
/// The service points of a round before the GPU reached it: one, which finds the head waiting.
const SERVICE_POINTS_BEFORE: u32 = 1;
/// The budget of a critical round: one byte, which any byte in use passes, whatever the
/// thresholds.
const CRITICAL_BUDGET_BYTES: u64 = 1;

/// What every round takes from the device, read once before the rounds.
struct Setup {
    /// The account of the objects.
    account: MemoryAccount,
    /// Their name.
    name: NameId,
    /// The budget the device listed, which a round that is not critical gives back.
    listed_budget: u64,
    /// The bytes of a block.
    block_bytes: u64,
}

/// The length of `bytes`, as a send counts it.
fn length_of(bytes: &[u8]) -> u64 {
    u64::try_from(bytes.len()).unwrap_or(u64::MAX)
}

/// One round: everything made, used, destroyed and released, under a critical pressure every
/// other round.
fn round(device: &GpuDevice, ranges: &mut RangeBuffer, round: u32, setup: &Setup) {
    let realization: &ReferenceDevice = device
        .realization()
        .downcast_ref()
        .unwrap_or_else(|| panic!("a device of the reference backend"));
    // A pressure that comes and goes.
    let critical = round.is_multiple_of(2);
    realization.set_budget(if critical {
        CRITICAL_BUDGET_BYTES
    } else {
        setup.listed_budget
    });
    let buffer = |bytes, kind| BufferDesc {
        bytes,
        kind,
        usage: BufferUsage::SHADER_READ.with(BufferUsage::COPY_DESTINATION),
        account: setup.account,
        name: setup.name,
    };
    // The one resource of its kind of memory: nothing else keeps its block, which each round
    // empties.
    let small = device
        .create_buffer(&buffer(4_096, MemoryKind::DeviceVisible), None)
        .unwrap_or_else(|error| panic!("a small buffer: {error}"));
    let own = device
        .create_buffer(&buffer(8 << 20, MemoryKind::Device), None)
        .unwrap_or_else(|error| panic!("a buffer of its own: {error}"));
    let texture = device
        .create_texture(
            &TextureDesc {
                width: 64,
                height: 64,
                mips: 1,
                layers: 1,
                samples: 1,
                format: TextureFormat::Rgba8Unorm,
                usage: TextureUsage::SHADER_READ,
                kind: MemoryKind::Device,
                account: setup.account,
                name: setup.name,
            },
            None,
        )
        .unwrap_or_else(|error| panic!("a texture: {error}"));
    let view_of = |resource| {
        device
            .create_view(&ViewDesc {
                resource,
                writable: false,
            })
            .unwrap_or_else(|error| panic!("a view: {error}"))
    };
    let view = view_of(ViewResource::Texture(texture));
    // A view of a buffer reads the readiness of its buffer too.
    let buffer_view = view_of(ViewResource::Buffer(small));
    // A heap of its owner, a buffer placed in it: its dependant taken on the heap, which is
    // destroyed first and waits on the buffer.
    let heap = device
        .create_heap(&HeapDesc {
            bytes: 1 << 20,
            kind: MemoryKind::Device,
            account: setup.account,
            name: setup.name,
        })
        .unwrap_or_else(|error| panic!("a heap: {error}"));
    let placed = device
        .create_buffer(
            &buffer(4_096, MemoryKind::Device),
            Some(Placement { heap, offset: 0 }),
        )
        .unwrap_or_else(|error| panic!("a placed buffer: {error}"));
    let sampler = device
        .create_sampler(&SamplerDesc::default())
        .unwrap_or_else(|error| panic!("a sampler: {error}"));
    // Each path the round counts is taken: a size the rule of the device moves would leave
    // one out loudly, never in silence. Reading a placement allocates nothing.
    let placement = |object| device.placement(object);
    assert_eq!(
        placement(DeviceObject::Buffer(own)),
        None,
        "an allocation of its own"
    );
    let block = placement(DeviceObject::Buffer(small))
        .unwrap_or_else(|| panic!("in a block"))
        .heap;
    assert!(
        placement(DeviceObject::Texture(texture)).is_some(),
        "in a block"
    );
    assert_eq!(
        placement(DeviceObject::Buffer(placed)).map(|at| at.heap),
        Some(heap),
        "in the heap of its owner"
    );
    // The block of the buffer is open again, whether a critical round gave it back or not.
    assert_eq!(device.memory_report().blocks, 2);
    // Handles read on the path of an image: live.
    assert_eq!(device.buffer_state(small), ResourceState::Ready);
    assert_eq!(device.texture_state(texture), ResourceState::Ready);
    assert!(matches!(
        device.destroy(DeviceObject::Heap(block)),
        Err(GpuError::UsageMismatch { .. })
    ));
    let main = device.queues().native(QueueRole::Main);
    let ring = device.upload_ring();
    let region = round % ring.regions();
    device
        .begin_upload_region(region)
        .unwrap_or_else(|error| panic!("a region: {error}"));
    let byte = u8::try_from(round % u32::from(u8::MAX)).unwrap_or(0);
    let chunk = device
        .take_upload_chunk(region, 256, &mut |slice| {
            let length = slice.len();
            assert!(slice.fill(0, length, byte).is_ok());
        })
        .unwrap_or_else(|error| panic!("a chunk: {error}"));
    ring.check_rewrite(region, chunk.offset, 256)
        .unwrap_or_else(|error| panic!("a rewrite: {error}"));
    // A slice the region cannot hold: refused, nothing lent.
    let mut lent = false;
    assert!(matches!(
        device.take_upload_chunk(region, ring.region_bytes() + 1, &mut |_| lent = true),
        Err(GpuError::UploadFull { .. })
    ));
    assert!(!lent);
    let value = realization.simulate_submission(main);
    ring.seal(
        region,
        TimelinePoint {
            role: QueueRole::Main,
            value,
        },
    )
    .unwrap_or_else(|error| panic!("sealed: {error}"));
    // Its image not reached yet: the region does not open.
    assert_eq!(
        device.begin_upload_region(region),
        Ok(RegionOutcome::NotYet)
    );
    let range = ranges
        .take_range(128, 16)
        .unwrap_or_else(|| panic!("a range"));
    ranges
        .write(range, 0, &[byte; 32])
        .unwrap_or_else(|error| panic!("written: {error}"));
    let mut sent = 0;
    ranges
        .send(&mut |_, bytes| {
            sent += bytes.len();
            Ok(length_of(bytes))
        })
        .unwrap_or_else(|error| panic!("sent: {error}"));
    // A range the region does not hold whole: it leaves in pieces, three in all, which is what
    // this program counts. The order of the pieces is proved by two unit tests of the crate,
    // `a_span_sent_inside_the_fresh_one_is_not_sent_again` and
    // `a_range_larger_than_the_region_arrives_in_pieces`.
    let large = ranges
        .take_range(LARGE_RANGE_BYTES, 16)
        .unwrap_or_else(|| panic!("a large range"));
    let short = ranges
        .take_range(SHORT_RANGE_BYTES, 16)
        .unwrap_or_else(|| panic!("a small range"));
    let mut pieces = 0;
    let mut left = LARGE_RANGE_BYTES / 2;
    ranges
        .send(&mut |_, bytes| {
            let taken = left.min(length_of(bytes));
            left -= taken;
            pieces += 1;
            Ok(taken)
        })
        .unwrap_or_else(|error| panic!("a lack of room is no refusal: {error}"));
    assert_eq!(
        ranges.pending_bytes(),
        LARGE_RANGE_BYTES / 2 + SHORT_RANGE_BYTES
    );
    // The region full, said by the callback: no byte taken, never a refusal.
    assert_eq!(
        ranges.send(&mut |_, bytes| Err(GpuError::UploadFull {
            asked: length_of(bytes),
            left: 0,
        })),
        Ok(())
    );
    ranges
        .send(&mut |_, bytes| {
            pieces += 1;
            Ok(length_of(bytes))
        })
        .unwrap_or_else(|error| panic!("sent: {error}"));
    assert_eq!((pieces, ranges.pending_bytes()), (3, 0));
    for taken in [range, large, short] {
        ranges
            .give_range(taken)
            .unwrap_or_else(|error| panic!("given back: {error}"));
    }
    // A range given back: refused by its generation, written nowhere.
    assert_eq!(
        ranges.write(range, 0, &[byte; 4]),
        Err(GpuError::StaleHandle { object: "range" })
    );
    // A placement in a block of the device's own: refused, the dependant given back.
    assert!(matches!(
        device.create_buffer(
            &buffer(4_096, MemoryKind::DeviceVisible),
            Some(Placement {
                heap: block,
                offset: 0
            }),
        ),
        Err(GpuError::UsageMismatch { .. })
    ));
    // Each resource named by another object is destroyed before what names it: each parks.
    let destroyed = [
        DeviceObject::Heap(heap),
        DeviceObject::Buffer(placed),
        DeviceObject::Texture(texture),
        DeviceObject::View(view),
        DeviceObject::Buffer(small),
        DeviceObject::View(buffer_view),
        DeviceObject::Sampler(sampler),
        DeviceObject::Buffer(own),
    ];
    assert_eq!(destroyed.len(), usize::try_from(DESTROYED).unwrap_or(0));
    // A `retire` the realization refuses: the mark undone, the place given back, the sampler
    // live, destroyed again below.
    REFUSE_RETIRE.store(true, Ordering::Relaxed);
    assert!(matches!(
        device.destroy(DeviceObject::Sampler(sampler)),
        Err(GpuError::NativeRefused { .. })
    ));
    for object in destroyed {
        device
            .destroy(object)
            .unwrap_or_else(|error| panic!("destroyed: {error}"));
    }
    assert_eq!(
        device.destroy(DeviceObject::Buffer(small)),
        Err(GpuError::AlreadyRetiring)
    );
    // Handles read on the path of an image: retiring.
    assert_eq!(device.buffer_state(small), ResourceState::AwaitingResidency);
    assert_eq!(
        device.texture_state(texture),
        ResourceState::AwaitingResidency
    );
    // Before the GPU reached the round: the heap parks on its buffer, which holds the head
    // and waits there, everything behind it with it.
    let early = device.serve_objects();
    assert_eq!((early.released, early.waiting), (0, DESTROYED - 1));
    realization.simulate_progress(main, value);
    let first = device.serve_objects();
    assert_eq!(
        device.waiting_on_views(),
        2,
        "the texture and the buffer park on their views"
    );
    let mut released = first.released;
    let mut trimmed = first.trim.given_back_bytes;
    let mut waiting = first.waiting;
    for _ in 1..SERVICE_POINTS {
        let report = device.serve_objects();
        released += report.released;
        trimmed += report.trim.given_back_bytes;
        waiting = report.waiting;
    }
    let given_back = u32::from(critical);
    assert_eq!(
        device.memory_status().pressure == MemoryPressure::Critical,
        critical
    );
    assert_eq!(
        trimmed,
        u64::from(given_back) * setup.block_bytes,
        "the block emptied, given back under a critical pressure only"
    );
    assert_eq!(
        released,
        DESTROYED + given_back,
        "everything destroyed is released, and the block given back"
    );
    assert_eq!(waiting, 0);
    assert_eq!(device.memory_report().blocks, 2 - given_back);
    // Handles read on the path of an image: gone.
    assert_eq!(device.buffer_state(small), ResourceState::AwaitingResidency);
    assert_eq!(
        device.destroy(DeviceObject::Buffer(small)),
        Err(GpuError::StaleHandle { object: "buffer" })
    );
    assert!(sent > 0);
}

#[test]
fn retire_without_allocation() {
    let adapter = simulated_adapter(
        AdapterId(1),
        AdapterKind::Discrete,
        FloorVerdict::Meets,
        simulated_profile(ApiFamily::Vulkan, ALL_LINKS),
    )
    .unwrap_or_else(|error| panic!("the name of an adapter is interned: {error:?}"));
    let backend = Wrapped(ReferenceBackend::new(vec![adapter]));
    let mut system = GpuSystem::new(Box::new(backend), None)
        .unwrap_or_else(|error| panic!("the reference backend lists its adapter: {error}"));
    let device = Arc::new(
        system
            .open(AdapterId(1), &DeviceOptions::default())
            .unwrap_or_else(|error| panic!("the device opens: {error}")),
    );
    DEVICE
        .set(Arc::downgrade(&device))
        .unwrap_or_else(|_| panic!("one device in the program"));
    let report = device.memory_report();
    let setup = Setup {
        account: declare_account("test.gpu").unwrap_or_else(|_| panic!("an account")),
        name: intern("test").unwrap_or_else(|_| panic!("a name")),
        listed_budget: report.budget_bytes,
        block_bytes: report.block_bytes,
    };
    let mut ranges = device
        .create_range_buffer(
            &BufferDesc {
                bytes: 4_096,
                kind: MemoryKind::Device,
                usage: BufferUsage::COPY_DESTINATION,
                account: setup.account,
                name: setup.name,
            },
            8,
        )
        .unwrap_or_else(|error| panic!("a buffer of ranges: {error}"));
    for index in 0..WARM_ROUNDS {
        round(&device, &mut ranges, index, &setup);
    }
    let window = AllocationWindow::open(&COUNTING_ALLOCATOR);
    for index in 0..COUNTED_ROUNDS {
        round(&device, &mut ranges, WARM_ROUNDS + index, &setup);
    }
    assert_eq!(window.allocated_bytes(), 0, "bytes allocated once warm");
    // Each service point of the rounds found the second one it asked running.
    assert_eq!(
        NESTED.load(Ordering::Relaxed),
        (WARM_ROUNDS + COUNTED_ROUNDS) * (SERVICE_POINTS_BEFORE + SERVICE_POINTS)
    );
}
