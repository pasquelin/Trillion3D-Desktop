//! No allocation once warm (§6) on a turn of a surface of presentation on the path `copy`:
//! `link_update`, `acquire`, `present`, `counters`, `presented_times`, and an image let go
//! taken back at the next turn. The counting allocator of t3dd_alloc sees every allocation of
//! the process; one test in this program, so that no other test allocates while its window is
//! open.

use t3dd_alloc::counting::AllocationWindow;
use t3dd_alloc::declare_account;
use t3dd_base::{FrameIndex, NanoDuration};
use t3dd_collections::intern;
use t3dd_gpu::reference::{ALL_LINKS, ReferenceBackend, simulated_adapter, simulated_profile};
use t3dd_gpu::{
    AccessMask, AdapterId, AdapterKind, ApiFamily, DeviceOptions, FinalPath, FinalStep,
    FloorVerdict, GpuDevice, GpuSurface, GpuSystem, Layout, MemoryKind, OutputLastWrite, StageMask,
    SurfaceColorSpace, SurfaceDesc, SurfaceTarget, TextureDesc, TextureFormat, TextureId,
    TextureUsage,
};

t3dd_alloc::install_counting_allocator!();

/// Fixed (test): the side of the surface and of its output, in pixels.
const SIDE: u32 = 4;
/// Fixed (test): the turns run before the window opens, per background case of the main queue
/// of the reference, so that each case, taken in turn by the presents, was used and its lock
/// made.
const WARM_TURNS_PER_CASE: u64 = 2;
/// Fixed (test): the turns run with the window open.
const COUNTED_TURNS: u64 = 128;
/// Fixed (test): an image is let go without a present every this many turns.
const LET_GO_EVERY: u64 = 4;
/// Fixed (test): a delay of acquisition the reference never waits for.
const NO_WAIT: NanoDuration = NanoDuration(0);
/// Fixed (test): the final step of the presents, on `copy`: the output is never written (the
/// test reads only what is allocated), so its layout is the one it was made in, without a stage
/// or an access to wait for.
const COPIED: FinalStep<'static> = FinalStep::Copy {
    last_write: OutputLastWrite {
        layout: Layout::Undefined,
        stages: StageMask(0),
        accesses: AccessMask(0),
    },
};

/// One turn of `surface` of `device` at the number `frame`: the update of the link, an image
/// acquired and presented from `output`, the counts and the times read; every fourth turn, an
/// image acquired and let go first, taken back by the next acquisition.
fn turn(surface: &mut GpuSurface, device: &GpuDevice, output: TextureId, frame: u64) {
    assert!(surface.link_update().is_none());
    if frame.is_multiple_of(LET_GO_EVERY) {
        let let_go = surface.acquire(device, NO_WAIT);
        assert!(matches!(let_go, Ok(Some(_))));
    }
    let image = surface
        .acquire(device, NO_WAIT)
        .unwrap_or_else(|error| panic!("an acquisition: {error}"))
        .unwrap_or_else(|| panic!("an image free"));
    let ticket = surface
        .present(device, FrameIndex(frame), output, image, COPIED, None)
        .unwrap_or_else(|error| panic!("a present: {error}"));
    assert_eq!(ticket.frame, FrameIndex(frame));
    let counters = surface.counters();
    assert_eq!(counters.missed_acquisitions, 0);
    assert!(surface.presented_times().len() <= usize::try_from(frame + 1).unwrap_or(0));
}

#[test]
fn a_present_turn_allocates_nothing() {
    let adapter = simulated_adapter(
        AdapterId(1),
        AdapterKind::Discrete,
        FloorVerdict::Meets,
        simulated_profile(ApiFamily::Vulkan, ALL_LINKS),
    )
    .unwrap_or_else(|error| panic!("the name of an adapter is interned: {error:?}"));
    let mut system = GpuSystem::new(Box::new(ReferenceBackend::new(vec![adapter])), None)
        .unwrap_or_else(|error| panic!("the reference backend lists its adapter: {error}"));
    let options = DeviceOptions::default();
    let device = system
        .open(AdapterId(1), &options)
        .unwrap_or_else(|error| panic!("the device opens: {error}"));
    let account = declare_account("test.gpu").unwrap_or_else(|_| panic!("an account"));
    let name = intern("test").unwrap_or_else(|_| panic!("a name"));
    let output = device
        .create_texture(
            &TextureDesc {
                width: SIDE,
                height: SIDE,
                mips: 1,
                layers: 1,
                samples: 1,
                format: TextureFormat::Rgba8Unorm,
                usage: TextureUsage::COPY_SOURCE,
                kind: MemoryKind::Device,
                account,
                name,
            },
            None,
        )
        .unwrap_or_else(|error| panic!("an output: {error}"));
    let desc = SurfaceDesc {
        name,
        extent: [SIDE, SIDE],
        format: TextureFormat::Rgba8Unorm,
        color_space: SurfaceColorSpace::Srgb,
        extended_range: false,
        opaque: true,
        wants: FinalPath::Copy,
        images: None,
        present_mode: None,
    };
    let mut surface = device
        .create_surface(SurfaceTarget::Offscreen, &desc)
        .unwrap_or_else(|error| panic!("a surface: {error}"));
    // The background cases of a queue: `gpu.pools.max_per_queue`.
    let warm = WARM_TURNS_PER_CASE * u64::from(options.tapes.pools.max_per_queue);
    for frame in 0..warm {
        turn(&mut surface, &device, output, frame);
    }
    let window = AllocationWindow::open(&COUNTING_ALLOCATOR);
    for frame in warm..warm + COUNTED_TURNS {
        turn(&mut surface, &device, output, frame);
    }
    assert_eq!(window.allocated_bytes(), 0, "bytes allocated once warm");
}
