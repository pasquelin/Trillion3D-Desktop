//! The lifetime of the objects of a device on the reference backend: nothing is given back
//! before every queue passed it, a view keeps its resource, a heap its placed resources, and a
//! case holds the neutral value of its sort before it is taken again.

use t3dd_alloc::declare_account;
use t3dd_collections::intern;

use crate::backend::DeviceOptions;
use crate::backend::objects::NativeQueue;
use crate::binding::{SamplerDesc, ViewDesc, ViewResource};
use crate::device::GpuDevice;
use crate::memory::budget::MemoryPressure;
use crate::memory::kinds::{
    BufferDesc, BufferUsage, DeviceObject, HeapDesc, MemoryKind, Placement, TextureDesc,
    TextureFormat, TextureUsage,
};
use crate::model::error::GpuError;
use crate::model::handles::AdapterId;
use crate::model::identity::{AdapterKind, ApiFamily, FloorVerdict};
use crate::queue::QueueRole;
use crate::reference::{
    ALL_LINKS, CaseContent, ReferenceBackend, ReferenceDevice, simulated_adapter, simulated_profile,
};
use crate::settings::base::{GpuPathSettings, GpuQueueSettings, PathSettingValues, QueueChoice};
use crate::system::GpuSystem;

/// A device of the reference backend on a simulated adapter of Vulkan's column.
fn device(options: &DeviceOptions) -> GpuDevice {
    let adapter = simulated_adapter(
        AdapterId(1),
        AdapterKind::Discrete,
        FloorVerdict::Meets,
        simulated_profile(ApiFamily::Vulkan, ALL_LINKS),
    )
    .unwrap_or_else(|error| panic!("the name of an adapter is interned: {error:?}"));
    let mut system = GpuSystem::new(Box::new(ReferenceBackend::new(vec![adapter])), None)
        .unwrap_or_else(|error| panic!("the reference backend lists its adapter: {error}"));
    system
        .open(AdapterId(1), options)
        .unwrap_or_else(|error| panic!("the device opens: {error}"))
}

/// Options whose compute queue is native: four native queues.
fn every_queue_native() -> DeviceOptions {
    let queue = GpuQueueSettings {
        compute: QueueChoice::Native,
        ..GpuQueueSettings::default()
    };
    let force = GpuPathSettings::default().force;
    let paths = PathSettingValues {
        queue: &queue,
        tile: Default::default(),
        mesh: Default::default(),
        rays: Default::default(),
        indirect_max_level: None,
        force: &force,
    }
    .forces()
    .unwrap_or_else(|capability| panic!("{capability} takes the value written"));
    DeviceOptions {
        paths,
        ..DeviceOptions::default()
    }
}

/// The realization of `device`.
fn reference(device: &GpuDevice) -> &ReferenceDevice {
    device
        .realization()
        .downcast_ref()
        .unwrap_or_else(|| panic!("a device of the reference backend"))
}

/// A buffer of `bytes` of device memory, read and written by shaders.
fn buffer_desc(bytes: u64) -> BufferDesc {
    BufferDesc {
        bytes,
        kind: MemoryKind::Device,
        usage: BufferUsage::SHADER_READ
            .with(BufferUsage::SHADER_WRITE)
            .with(BufferUsage::COPY_DESTINATION),
        account: declare_account("test.gpu").unwrap_or_else(|_| panic!("an account")),
        name: intern("test").unwrap_or_else(|_| panic!("a name")),
    }
}

/// A texture of `side` × `side` texels.
fn texture_desc(side: u32) -> TextureDesc {
    TextureDesc {
        width: side,
        height: side,
        mips: 1,
        layers: 1,
        samples: 1,
        format: TextureFormat::Rgba8Unorm,
        usage: TextureUsage::SHADER_READ,
        kind: MemoryKind::Device,
        account: declare_account("test.gpu").unwrap_or_else(|_| panic!("an account")),
        name: intern("test").unwrap_or_else(|_| panic!("a name")),
    }
}

/// Submits nothing on every native queue of `device`: the values each signals.
fn submit_everywhere(device: &GpuDevice) -> Vec<(NativeQueue, u64)> {
    let queues = device.queues();
    (0..queues.native_count())
        .map(|queue| {
            let queue = NativeQueue(queue);
            (queue, reference(device).simulate_submission(queue))
        })
        .collect()
}

#[test]
fn retired_resource_outlives_every_queue() {
    let device = device(&every_queue_native());
    assert_eq!(device.queues().native_count(), 4);
    let small = device
        .create_buffer(&buffer_desc(4_096), None)
        .unwrap_or_else(|error| panic!("a small buffer: {error}"));
    let own = device
        .create_buffer(&buffer_desc(8 << 20), None)
        .unwrap_or_else(|error| panic!("a buffer of its own: {error}"));
    let submitted = submit_everywhere(&device);
    for buffer in [small, own] {
        device
            .destroy(DeviceObject::Buffer(buffer))
            .unwrap_or_else(|error| panic!("destroyed: {error}"));
    }
    for (rank, &(queue, value)) in submitted.iter().enumerate() {
        let report = device.serve_objects();
        assert_eq!(
            report.released, 0,
            "released before queue {rank} reached its value"
        );
        assert_eq!(report.waiting, 2);
        assert!(
            device
                .resource(DeviceObject::Buffer(small))
                .is_some_and(|entry| entry.retiring)
        );
        reference(&device).simulate_progress(queue, value);
    }
    let report = device.serve_objects();
    assert_eq!(report.released, 2, "every queue passed both");
    assert_eq!(report.waiting, 0);
    for buffer in [small, own] {
        assert_eq!(device.resource(DeviceObject::Buffer(buffer)), None);
        assert_eq!(
            device.destroy(DeviceObject::Buffer(buffer)),
            Err(GpuError::StaleHandle { object: "buffer" })
        );
    }
}

#[test]
fn double_retire_is_refused() {
    let device = device(&DeviceOptions::default());
    let buffer = device
        .create_buffer(&buffer_desc(256), None)
        .unwrap_or_else(|error| panic!("a buffer: {error}"));
    assert_eq!(device.destroy(DeviceObject::Buffer(buffer)), Ok(()));
    assert_eq!(
        device.destroy(DeviceObject::Buffer(buffer)),
        Err(GpuError::AlreadyRetiring)
    );
    assert_eq!(device.serve_objects().released, 1);
    assert_eq!(
        device.destroy(DeviceObject::Buffer(buffer)),
        Err(GpuError::StaleHandle { object: "buffer" })
    );
}

#[test]
fn null_descriptor_after_release() {
    let device = device(&DeviceOptions::default());
    let texture = device
        .create_texture(&texture_desc(16), None)
        .unwrap_or_else(|error| panic!("a texture: {error}"));
    let buffer = device
        .create_buffer(&buffer_desc(1_024), None)
        .unwrap_or_else(|error| panic!("a buffer: {error}"));
    let view = |resource| {
        device
            .create_view(&ViewDesc {
                resource,
                writable: false,
            })
            .unwrap_or_else(|error| panic!("a view: {error}"))
    };
    let texture_view = view(ViewResource::Texture(texture));
    let buffer_view = view(ViewResource::Buffer(buffer));
    let case = |index| reference(&device).resource_case(index);
    assert!(matches!(
        case(texture_view),
        Some(CaseContent::Object { .. })
    ));
    let main = device.queues().native(QueueRole::Main);
    let value = reference(&device).simulate_submission(main);
    for view in [texture_view, buffer_view] {
        device
            .destroy(DeviceObject::View(view))
            .unwrap_or_else(|error| panic!("destroyed: {error}"));
    }
    // The GPU may still read the cases: they keep their views.
    device.serve_objects();
    assert!(matches!(
        case(texture_view),
        Some(CaseContent::Object { .. })
    ));
    reference(&device).simulate_progress(main, value);
    // The neutral value of each sort is written; the case is not free yet.
    let report = device.serve_objects();
    assert_eq!(report.released, 0);
    assert_eq!(case(texture_view), Some(CaseContent::NeutralTexture));
    assert_eq!(case(buffer_view), Some(CaseContent::NeutralBuffer));
    assert_eq!(
        device.destroy(DeviceObject::View(texture_view)),
        Err(GpuError::AlreadyRetiring)
    );
    // At the next service point, the counters read at the writing of the neutral value are
    // reached: the views are released, their cases free again, still neutral.
    assert_eq!(device.serve_objects().released, 2);
    assert_eq!(case(buffer_view), Some(CaseContent::NeutralBuffer));
    assert_eq!(
        device.destroy(DeviceObject::View(texture_view)),
        Err(GpuError::StaleHandle { object: "view" })
    );
    assert_eq!(
        reference(&device).neutral_buffer_bytes(),
        DeviceOptions::default().objects.bind.neutral_buffer_bytes
    );
}

#[test]
fn table_update_needs_no_heap_copy() {
    let device = device(&DeviceOptions::default());
    let texture = device
        .create_texture(&texture_desc(4), None)
        .unwrap_or_else(|error| panic!("a texture: {error}"));
    let make = || {
        device
            .create_view(&ViewDesc {
                resource: ViewResource::Texture(texture),
                writable: false,
            })
            .unwrap_or_else(|error| panic!("a view: {error}"))
    };
    let in_flight = make();
    // A batch that reads the first case is in flight.
    let main = device.queues().native(QueueRole::Main);
    reference(&device).simulate_submission(main);
    let slots = device.objects.sizes.resource_slots;
    let before: Vec<_> = (0..slots)
        .map(|index| reference(&device).resource_case(crate::model::handles::BindIndex(index)))
        .collect();
    let written = make();
    let after: Vec<_> = (0..slots)
        .map(|index| reference(&device).resource_case(crate::model::handles::BindIndex(index)))
        .collect();
    let changed: Vec<_> = (0..slots)
        .filter(|&index| before[index as usize] != after[index as usize])
        .collect();
    assert_eq!(changed, vec![written.0], "only the case written changes");
    assert_ne!(written, in_flight);
    assert_eq!(
        reference(&device).resource_case(in_flight),
        before[in_flight.0 as usize]
    );
}

#[test]
fn view_keeps_its_resource_and_heap_its_placed_resources() {
    let device = device(&DeviceOptions::default());
    let heap = device
        .create_heap(&HeapDesc {
            bytes: 1 << 20,
            kind: MemoryKind::Device,
            account: declare_account("test.gpu").unwrap_or_else(|_| panic!("an account")),
            name: intern("test").unwrap_or_else(|_| panic!("a name")),
        })
        .unwrap_or_else(|error| panic!("a heap: {error}"));
    let placed = device
        .create_buffer(&buffer_desc(4_096), Some(Placement { heap, offset: 0 }))
        .unwrap_or_else(|error| panic!("a placed buffer: {error}"));
    let view = device
        .create_view(&ViewDesc {
            resource: ViewResource::Buffer(placed),
            writable: true,
        })
        .unwrap_or_else(|error| panic!("a view: {error}"));
    device
        .destroy(DeviceObject::Heap(heap))
        .unwrap_or_else(|error| panic!("heap destroyed: {error}"));
    device
        .destroy(DeviceObject::Buffer(placed))
        .unwrap_or_else(|error| panic!("buffer destroyed: {error}"));
    for _ in 0..4 {
        device.serve_objects();
    }
    let entry = device
        .resource(DeviceObject::Buffer(placed))
        .unwrap_or_else(|| panic!("the buffer is kept by its view"));
    assert!(entry.retiring);
    assert_eq!(entry.held_by, 1);
    assert_eq!(entry.placement, Some(Placement { heap, offset: 0 }));
    assert!(device.resource(DeviceObject::Heap(heap)).is_some());
    device
        .destroy(DeviceObject::View(view))
        .unwrap_or_else(|error| panic!("view destroyed: {error}"));
    let mut released = 0;
    for _ in 0..4 {
        released += device.serve_objects().released;
    }
    assert_eq!(released, 3, "the view, then the buffer, then the heap");
    assert_eq!(device.resource(DeviceObject::Heap(heap)), None);
}

#[test]
fn small_resources_share_a_block_and_large_ones_have_their_own() {
    let device = device(&DeviceOptions::default());
    let first = device
        .create_buffer(&buffer_desc(4_096), None)
        .unwrap_or_else(|error| panic!("a buffer: {error}"));
    let second = device
        .create_texture(&texture_desc(32), None)
        .unwrap_or_else(|error| panic!("a texture: {error}"));
    let large = device
        .create_buffer(&buffer_desc(8 << 20), None)
        .unwrap_or_else(|error| panic!("a large buffer: {error}"));
    let placement = |object| device.resource(object).and_then(|entry| entry.placement);
    let (Some(first), Some(second)) = (
        placement(DeviceObject::Buffer(first)),
        placement(DeviceObject::Texture(second)),
    ) else {
        panic!("both are in a block");
    };
    assert_eq!(first.heap, second.heap);
    assert_ne!(first.offset, second.offset);
    assert_eq!(placement(DeviceObject::Buffer(large)), None);
    let report = device.memory_report();
    assert_eq!(report.blocks, 1);
    assert_eq!(report.buffers, 2);
}

#[test]
fn a_range_given_back_is_taken_before_a_new_block() {
    let device = device(&DeviceOptions::default());
    let block = device.objects.sizes.block_bytes;
    let quarter = block / 4;
    let make = || {
        device
            .create_buffer(&buffer_desc(quarter), None)
            .unwrap_or_else(|error| panic!("a buffer: {error}"))
    };
    let first: Vec<_> = (0..4).map(|_| make()).collect();
    let spill = make();
    // The first block is full: the next goes to the second, which has room.
    make();
    assert_eq!(device.memory_report().blocks, 2);
    device
        .destroy(DeviceObject::Buffer(first[1]))
        .unwrap_or_else(|error| panic!("destroyed: {error}"));
    assert_eq!(device.serve_objects().released, 1);
    let again = make();
    assert_eq!(device.memory_report().blocks, 2, "no third block");
    let heap_of = |buffer| {
        device
            .resource(DeviceObject::Buffer(buffer))
            .and_then(|entry| entry.placement)
            .map(|placement| placement.heap)
    };
    assert_eq!(heap_of(again), heap_of(first[0]));
    assert_ne!(heap_of(spill), heap_of(first[0]));
}

#[test]
fn memory_pressure_trims() {
    let device = device(&DeviceOptions::default());
    let realization = reference(&device);
    let buffers: Vec<_> = (0..8)
        .map(|_| {
            device
                .create_buffer(&buffer_desc(64 << 10), None)
                .unwrap_or_else(|error| panic!("a buffer: {error}"))
        })
        .collect();
    let used = device.backend_ref().memory().used_bytes;
    // Between the two thresholds: a warning.
    realization.set_budget(used * 1_000 / 900);
    let report = device.serve_objects();
    assert_eq!(report.budget.pressure, Some(MemoryPressure::Warning));
    assert_eq!(report.trimmed_bytes, 0);
    for buffer in buffers {
        device
            .destroy(DeviceObject::Buffer(buffer))
            .unwrap_or_else(|error| panic!("destroyed: {error}"));
    }
    assert_eq!(device.serve_objects().released, 8);
    // Past the critical threshold: the empty block is given back.
    realization.set_budget(used);
    let report = device.serve_objects();
    assert_eq!(report.budget.pressure, Some(MemoryPressure::Critical));
    assert_eq!(report.trimmed_bytes, device.objects.sizes.block_bytes);
    // No queue holds the block: it is released by the same service point.
    assert_eq!(report.released, 1, "the block retires and is released");
    assert_eq!(report.waiting, 0);
    assert_eq!(device.memory_report().blocks, 0);
    assert!(device.backend_ref().memory().used_bytes < used);
}

#[test]
fn folded_queue_keeps_semantics() {
    use crate::queue::QueueService;
    use crate::queue::timeline::TimelinePoint;
    let folded = device(&DeviceOptions::default());
    let native = device(&every_queue_native());
    assert_eq!(
        folded.queues().service(QueueRole::Compute),
        QueueService::Folded(QueueRole::Main)
    );
    assert_eq!(
        folded.queues().native(QueueRole::Compute),
        folded.queues().native(QueueRole::Main)
    );
    assert_eq!(
        native.queues().service(QueueRole::Compute),
        QueueService::Native
    );
    assert_ne!(
        native.queues().native(QueueRole::Compute),
        native.queues().native(QueueRole::Main)
    );
    // The same work on both: two submissions of the compute queue, reached one by one.
    let mut seen = Vec::new();
    for device in [&folded, &native] {
        let queue = device.queues().native(QueueRole::Compute);
        let realization = reference(device);
        let first = TimelinePoint {
            role: QueueRole::Compute,
            value: realization.simulate_submission(queue),
        };
        // Work of the main queue between the two: on the same native queue once folded.
        realization.simulate_submission(device.queues().native(QueueRole::Main));
        let second = TimelinePoint {
            role: QueueRole::Compute,
            value: realization.simulate_submission(queue),
        };
        let mut reached = vec![(device.reached(first), device.reached(second))];
        realization.simulate_progress(queue, first.value);
        reached.push((device.reached(first), device.reached(second)));
        realization.simulate_progress(queue, second.value);
        reached.push((device.reached(first), device.reached(second)));
        assert!(device.completed(QueueRole::Compute) >= second.value);
        seen.push(reached);
    }
    assert_eq!(seen[0], seen[1]);
    assert_eq!(seen[0], vec![(false, false), (true, false), (true, true)]);
}

#[test]
fn rewrite_before_submit_refused_after_submission() {
    use crate::memory::upload_ring::RegionOutcome;
    use crate::queue::timeline::TimelinePoint;
    let device = device(&DeviceOptions::default());
    let ring = device.upload_ring();
    let main = device.queues().native(QueueRole::Main);
    assert_eq!(
        ring.begin_region(0, device.completed(QueueRole::Main)),
        Ok(RegionOutcome::Opened)
    );
    let chunk = ring
        .take_chunk(0, 100)
        .unwrap_or_else(|error| panic!("a chunk: {error}"));
    assert_eq!(chunk.bytes, device.objects.sizes.upload_chunk_bytes);
    assert_eq!(ring.check_rewrite(0, chunk.offset, 100), Ok(()));
    assert!(matches!(
        ring.check_rewrite(0, chunk.offset + chunk.bytes, 1),
        Err(GpuError::OutOfBounds { .. })
    ));
    let submitted = TimelinePoint {
        role: QueueRole::Main,
        value: reference(&device).simulate_submission(main),
    };
    ring.seal(0, submitted)
        .unwrap_or_else(|error| panic!("sealed: {error}"));
    assert_eq!(
        ring.check_rewrite(0, chunk.offset, 100),
        Err(GpuError::RegionSubmitted)
    );
    // The region opens again only once the GPU reached its image.
    assert_eq!(
        ring.begin_region(0, device.completed(QueueRole::Main)),
        Ok(RegionOutcome::NotYet)
    );
    reference(&device).simulate_progress(main, submitted.value);
    assert_eq!(
        ring.begin_region(0, device.completed(QueueRole::Main)),
        Ok(RegionOutcome::Opened)
    );
}

#[test]
fn a_full_region_refuses_and_keeps_its_position() {
    let device = device(&DeviceOptions::default());
    let ring = device.upload_ring();
    ring.begin_region(1, 0)
        .unwrap_or_else(|error| panic!("opened: {error}"));
    let whole = ring.region_bytes();
    let first = ring
        .take_chunk(1, whole - 1)
        .unwrap_or_else(|error| panic!("a chunk: {error}"));
    assert_eq!(first.offset, whole);
    assert_eq!(
        ring.take_chunk(1, 2),
        Err(GpuError::UploadFull { asked: 2, left: 1 })
    );
    assert_eq!(ring.refused(), 1);
    assert_eq!(
        ring.take_chunk(0, 1),
        Err(GpuError::UsageMismatch {
            what: "a chunk of a region not open"
        })
    );
}

#[test]
fn range_buffer_sends_only_changes() {
    let device = device(&DeviceOptions::default());
    let mut ranges = device
        .create_range_buffer(&buffer_desc(4_096), 8)
        .unwrap_or_else(|error| panic!("a buffer of ranges: {error}"));
    let range = ranges
        .take_range(256, 16)
        .unwrap_or_else(|| panic!("a range"));
    // A range taken is sent whole once.
    assert_eq!(ranges.pending_bytes(), 256);
    let mut sent = Vec::new();
    ranges.send(&mut |offset, bytes| sent.push((offset, bytes.len())));
    assert_eq!(sent, vec![(range.offset(), 256)]);
    // The same bytes again: nothing to send.
    ranges
        .write(range, 0, &[0; 64])
        .unwrap_or_else(|error| panic!("written: {error}"));
    assert_eq!(ranges.pending_bytes(), 0);
    // One byte changed: one byte to send.
    let mut bytes = [0_u8; 64];
    bytes[10] = 7;
    ranges
        .write(range, 0, &bytes)
        .unwrap_or_else(|error| panic!("written: {error}"));
    assert_eq!(ranges.pending_bytes(), 1);
    sent.clear();
    ranges.send(&mut |offset, bytes| sent.push((offset, bytes.to_vec().len())));
    assert_eq!(sent, vec![(range.offset() + 10, 1)]);
    assert_eq!(ranges.pending_bytes(), 0);
    assert!(matches!(
        ranges.write(range, 250, &[1; 10]),
        Err(GpuError::OutOfBounds { .. })
    ));
}

#[test]
fn buffer_view_on_a_retiring_buffer_is_refused_and_takes_nothing() {
    let device = device(&DeviceOptions::default());
    let buffer = device
        .create_buffer(&buffer_desc(256), None)
        .unwrap_or_else(|error| panic!("a buffer: {error}"));
    device
        .destroy(DeviceObject::Buffer(buffer))
        .unwrap_or_else(|error| panic!("destroyed: {error}"));
    let held = device.objects.views.held_count();
    assert_eq!(
        device.create_view(&ViewDesc {
            resource: ViewResource::Buffer(buffer),
            writable: false,
        }),
        Err(GpuError::UseAfterDestroy { object: "buffer" })
    );
    assert_eq!(device.objects.views.held_count(), held);
    let sampler = device
        .create_sampler(&SamplerDesc::default())
        .unwrap_or_else(|error| panic!("a sampler: {error}"));
    assert!(matches!(
        reference(&device).sampler_case(sampler),
        Some(CaseContent::Object { .. })
    ));
}
