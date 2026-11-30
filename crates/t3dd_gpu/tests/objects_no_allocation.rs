//! No allocation once warm (C-2): making resources in a block and of their own allocation, a
//! heap of its owner and a buffer placed in it, writing cases of both tables, taking slices of
//! the upload ring at their exact bytes, writing a buffer of ranges, destroying everything and
//! releasing it at the service point (the texture, destroyed with its view, and the heap,
//! destroyed before the buffer placed in it, each waiting out of every queue and put back when
//! what names it leaves) allocate nothing on any thread of the process. The counting allocator
//! of t3dd_alloc sees every allocation of the process; one test in this program, so that no
//! other test allocates while its window is open.

use core::mem::MaybeUninit;

use t3dd_alloc::counting::AllocationWindow;
use t3dd_alloc::{MemoryAccount, declare_account};
use t3dd_collections::{NameId, intern};
use t3dd_gpu::reference::{
    ALL_LINKS, ReferenceBackend, ReferenceDevice, simulated_adapter, simulated_profile,
};
use t3dd_gpu::{
    AdapterId, AdapterKind, ApiFamily, BufferDesc, BufferUsage, DeviceObject, DeviceOptions,
    FloorVerdict, GpuDevice, GpuSystem, HeapDesc, MemoryKind, Placement, QueueRole, SamplerDesc,
    TextureDesc, TextureFormat, TextureUsage, TimelinePoint, ViewDesc, ViewResource,
};

t3dd_alloc::install_counting_allocator!();

/// Rounds of warm-up.
const WARM_ROUNDS: u32 = 8;
/// Rounds counted, once warm.
const COUNTED_ROUNDS: u32 = 64;
/// Service points that release what a round destroyed: a view takes two, and the texture it
/// names one more.
const SERVICE_POINTS: u32 = 4;

/// One round: everything made, under `account` and `name`, used, destroyed and released.
fn round(
    device: &GpuDevice,
    ranges: &mut t3dd_gpu::RangeBuffer,
    round: u32,
    account: MemoryAccount,
    name: NameId,
) {
    let buffer = |bytes| BufferDesc {
        bytes,
        kind: MemoryKind::Device,
        usage: BufferUsage::SHADER_READ.with(BufferUsage::COPY_DESTINATION),
        account,
        name,
    };
    let small = device
        .create_buffer(&buffer(4_096), None)
        .unwrap_or_else(|error| panic!("a small buffer: {error}"));
    let own = device
        .create_buffer(&buffer(8 << 20), None)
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
                account,
                name,
            },
            None,
        )
        .unwrap_or_else(|error| panic!("a texture: {error}"));
    let view = device
        .create_view(&ViewDesc {
            resource: ViewResource::Texture(texture),
            writable: false,
        })
        .unwrap_or_else(|error| panic!("a view: {error}"));
    // A heap of its owner, a buffer placed in it: its dependant taken on the heap, which is
    // destroyed first and waits on the buffer.
    let heap = device
        .create_heap(&HeapDesc {
            bytes: 1 << 20,
            kind: MemoryKind::Device,
            account,
            name,
        })
        .unwrap_or_else(|error| panic!("a heap: {error}"));
    let placed = device
        .create_buffer(&buffer(4_096), Some(Placement { heap, offset: 0 }))
        .unwrap_or_else(|error| panic!("a placed buffer: {error}"));
    let sampler = device
        .create_sampler(&SamplerDesc::default())
        .unwrap_or_else(|error| panic!("a sampler: {error}"));
    // Each path the round counts is taken: a size the rule of the device moves would leave
    // one out loudly, never in silence. Reading an entry allocates nothing.
    let placement = |object| device.resource(object).and_then(|entry| entry.placement);
    assert_eq!(
        placement(DeviceObject::Buffer(own)),
        None,
        "an allocation of its own"
    );
    assert!(
        placement(DeviceObject::Buffer(small)).is_some(),
        "in a block"
    );
    assert!(
        placement(DeviceObject::Texture(texture)).is_some(),
        "in a block"
    );
    assert_eq!(
        placement(DeviceObject::Buffer(placed)).map(|at| at.heap),
        Some(heap),
        "in the heap of its owner"
    );
    let realization: &ReferenceDevice = device
        .realization()
        .downcast_ref()
        .unwrap_or_else(|| panic!("a device of the reference backend"));
    let main = device.queues().native(QueueRole::Main);
    let ring = device.upload_ring();
    let region = round % ring.regions();
    device
        .begin_upload_region(region)
        .unwrap_or_else(|error| panic!("a region: {error}"));
    let byte = u8::try_from(round % u32::from(u8::MAX)).unwrap_or(0);
    let chunk = device
        .take_upload_chunk(region, 256, &mut |slice| {
            slice.fill(MaybeUninit::new(byte));
        })
        .unwrap_or_else(|error| panic!("a chunk: {error}"));
    ring.check_rewrite(region, chunk.offset, 256)
        .unwrap_or_else(|error| panic!("a rewrite: {error}"));
    let value = realization.simulate_submission(main);
    ring.seal(
        region,
        TimelinePoint {
            role: QueueRole::Main,
            value,
        },
    )
    .unwrap_or_else(|error| panic!("sealed: {error}"));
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
            Ok(())
        })
        .unwrap_or_else(|error| panic!("sent: {error}"));
    ranges
        .give_range(range)
        .unwrap_or_else(|error| panic!("given back: {error}"));
    for object in [
        DeviceObject::Heap(heap),
        DeviceObject::Buffer(placed),
        DeviceObject::View(view),
        DeviceObject::Sampler(sampler),
        DeviceObject::Texture(texture),
        DeviceObject::Buffer(small),
        DeviceObject::Buffer(own),
    ] {
        device
            .destroy(object)
            .unwrap_or_else(|error| panic!("destroyed: {error}"));
    }
    realization.simulate_progress(main, value);
    let mut released = 0;
    for _ in 0..SERVICE_POINTS {
        released += device.serve_objects().released;
    }
    assert_eq!(released, 7, "everything destroyed is released");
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
    let mut system = GpuSystem::new(Box::new(ReferenceBackend::new(vec![adapter])), None)
        .unwrap_or_else(|error| panic!("the reference backend lists its adapter: {error}"));
    let device = system
        .open(AdapterId(1), &DeviceOptions::default())
        .unwrap_or_else(|error| panic!("the device opens: {error}"));
    let account = declare_account("test.gpu").unwrap_or_else(|_| panic!("an account"));
    let name = intern("test").unwrap_or_else(|_| panic!("a name"));
    let mut ranges = device
        .create_range_buffer(
            &BufferDesc {
                bytes: 4_096,
                kind: MemoryKind::Device,
                usage: BufferUsage::COPY_DESTINATION,
                account,
                name,
            },
            8,
        )
        .unwrap_or_else(|error| panic!("a buffer of ranges: {error}"));
    for index in 0..WARM_ROUNDS {
        round(&device, &mut ranges, index, account, name);
    }
    let window = AllocationWindow::open(&COUNTING_ALLOCATOR);
    for index in 0..COUNTED_ROUNDS {
        round(&device, &mut ranges, WARM_ROUNDS + index, account, name);
    }
    assert_eq!(window.allocated_bytes(), 0, "bytes allocated once warm");
}
