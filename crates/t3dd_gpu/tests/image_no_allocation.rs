//! No allocation once warm (§6, C-2) on the path of an image: its tapes recorded, one reading a
//! buffer back into a case of a ring; encoded by blocks on the frame workers of the scheduler
//! (`NativeEncodeTask`), then submitted (`SubmitTask`); the value of the main queue waited for;
//! the case read and taken; the objects served, as the module serves them each image. Warmed by
//! as few images as the cases of the upload ring and of the ring of reading back ask, never by a
//! round of every batch case of the realization: the cases an image takes are those the images
//! before it warmed (`docs/specs/P2-fenetre-carte-graphique-et-affichage/010-carte-graphique/001-gpu-sommaire-et-validation.md`). The counting allocator of t3dd_alloc
//! sees every allocation of the process, the workers' too; one test in this program, so that no
//! other test allocates while its window is open. Each tape declares its access to the buffer and
//! begins with the cut of the copies, the strict verifier on: the declared entry of each list is
//! filled and judged inside the window (`docs/specs/P2-fenetre-carte-graphique-et-affichage/010-carte-graphique/001-gpu-sommaire-et-validation.md`, the test
//! `verifier_allocates_nothing_once_warm`). A second buffer, made before the warming and declared
//! by none of its images, is declared by the first image of the window: the verifier sees it for
//! the first time there, its place taken in the room reserved.

/// The `main` of the programs whose windows count every allocation, included by path: the standard
/// harness allocates on its own thread while a test runs.
#[path = "../../t3dd_base/tests/common/window_tests.rs"]
mod window_tests;

#[path = "common/adapter.rs"]
mod adapter;
use adapter::vulkan_adapter;

use std::process::ExitCode;
use std::sync::Arc;

use t3dd_alloc::counting::AllocationWindow;
use t3dd_alloc::declare_account;
use t3dd_collections::intern;
use t3dd_gpu::reference::ReferenceBackend;
use t3dd_gpu::test_images::TestImages;
use t3dd_gpu::{
    AccessMask, AdapterId, BufferDesc, BufferId, BufferRange, BufferRef, BufferUsage,
    DeclaredAccess, DeviceObject, DeviceOptions, GpuDevice, GpuSystem, ImageTape, ImageTapes,
    MemoryKind, PassHeader, PassRegion, QueueRole, ReadOutcome, ReadSource, ReadTicket,
    ReadbackRing, StageMask, SyncCut, TimelinePoint,
};
use t3dd_tasks::SchedulerConfig;
use t3dd_topology::test_support::one_level_machine;

t3dd_alloc::install_counting_allocator!();

/// Fixed (test): the images run before the window opens, per region of the upload ring or case of
/// the ring of reading back, whichever are more, so that what is made once is made: each region,
/// and each case of the ring of reading back, used twice. Far fewer than the batch cases of the
/// realization (`gpu.images_in_flight_capacity` × `gpu.pools.max_per_queue` per queue): a round
/// of every case before the window would hide a case taken cold once warm.
const WARM_ROUNDS_PER_REGION: u32 = 2;
/// Fixed (test): the cases of the ring of reading back.
const READBACK_CASES: u32 = 2;
/// Fixed (test): the images run with the window open.
const COUNTED_ROUNDS: u32 = 16;
/// Fixed (test): the tapes of an image, more than the frame workers, so that the encoding is
/// cut in several blocks.
const TAPES: u32 = 6;
/// Fixed (test): the frame workers that encode.
const FRAME_WORKERS: u32 = 2;
/// Fixed (test): the bytes of a word the tapes fill, and the case reads back.
const WORD_BYTES: u64 = 4;

/// What one image of the test holds: its buffer, its ring of reading back, its tapes.
struct Round {
    each: BufferId,
    /// A buffer declared once, by the next image, then by none.
    late: Option<BufferId>,
    ring: ReadbackRing,
    tapes: Option<ImageTapes>,
    region: u32,
    /// The value the last image submitted on the main queue.
    submitted: u64,
}

/// One image on `device`: its tapes recorded, the last reading a word back; encoded and
/// submitted by `images`; its value waited for; its case taken. The tapes are dropped after,
/// and their room kept for the next image.
fn image(device: &GpuDevice, images: &mut TestImages, round: &mut Round) {
    let mut tapes = round
        .tapes
        .take()
        .unwrap_or_else(|| panic!("the tapes of the image"));
    let mut ticket: Option<ReadTicket> = None;
    let copies = AccessMask::COPY_WRITE.with(AccessMask::COPY_READ);
    let written = |buffer| DeclaredAccess {
        resource: DeviceObject::Buffer(buffer),
        stages: StageMask::COPY,
        accesses: copies,
        writes: true,
    };
    let late = round.late.take();
    let both = [written(round.each), written(late.unwrap_or(round.each))];
    let accesses = if late.is_some() {
        &both[..]
    } else {
        &both[..1]
    };
    for rank in 0..TAPES {
        let header = PassHeader {
            accesses,
            ..PassHeader::main(rank + 1, PassRegion::without())
        };
        let mut pass = device
            .begin_copy(&header)
            .unwrap_or_else(|error| panic!("a pass: {error}"));
        pass.cuts(&[SyncCut::Stages {
            before: StageMask::COPY,
            after: StageMask::COPY,
            before_access: copies,
            after_access: copies,
        }]);
        let word = BufferRange {
            buffer: BufferRef::Buffer(round.each),
            offset: u64::from(rank) * WORD_BYTES,
            bytes: WORD_BYTES,
        };
        pass.fill_buffer(word, rank + 1);
        if rank + 1 == TAPES {
            ticket = Some(
                pass.read_back(&round.ring, ReadSource::Buffer(word))
                    .unwrap_or_else(|error| panic!("a read back: {error}")),
            );
        }
        let tape = pass
            .finish()
            .unwrap_or_else(|error| panic!("a tape: {error}"));
        assert!(tapes.push(ImageTape::Recorded(tape)).is_ok());
    }
    assert_eq!(device.claim_image_cases(round.region), Ok(()));
    // Sealed by the image of its turn before, which the card ended: opened again here.
    assert!(device.hold_image_region(round.region));
    round.region = (round.region + 1) % device.upload_ring().regions();
    assert!(device.lend_image_tapes(tapes).is_ok());
    images.run();
    let mut tapes = device
        .take_back_image_tapes()
        .unwrap_or_else(|| panic!("the tapes given back"));
    tapes.drain().for_each(drop);
    round.tapes = Some(tapes);
    // The value this image submitted on the main queue, waited for.
    let submitted = device
        .queue_report()
        .iter()
        .find(|entry| entry.role == QueueRole::Main)
        .map_or(0, |entry| entry.submitted);
    assert!(
        submitted > round.submitted,
        "each image submits a value of its own"
    );
    round.submitted = submitted;
    // The service point of the image, as the module runs it.
    let _ = device.serve_objects();
    let point = TimelinePoint {
        role: QueueRole::Main,
        value: submitted,
    };
    assert_eq!(
        device.wait_until(point, t3dd_gpu::test_support::TEST_DEVICE_WAIT),
        Ok(())
    );
    // The word the last tape filled, read back as it was written.
    let mut read = false;
    let ticket = ticket.unwrap_or_else(|| panic!("the ticket of the reading"));
    let outcome = round
        .ring
        .try_take(device, ticket, &mut |bytes| {
            read = bytes == TAPES.to_le_bytes();
        })
        .unwrap_or_else(|_| panic!("the case read"));
    assert!(matches!(outcome, ReadOutcome::Ready));
    assert!(read, "the word read back is the one written");
}

fn image_without_allocation() {
    let adapter = vulkan_adapter();
    let mut system = GpuSystem::new(Box::new(ReferenceBackend::new(vec![adapter])), None)
        .unwrap_or_else(|error| panic!("the reference backend lists its adapter: {error}"));
    let mut options = DeviceOptions::default();
    options.validate.tracking = true;
    let device = Arc::new(
        system
            .open(AdapterId(1), &options)
            .unwrap_or_else(|error| panic!("the device opens: {error}")),
    );
    let buffer = || {
        device
            .create_buffer(
                &BufferDesc {
                    bytes: u64::from(TAPES) * WORD_BYTES,
                    kind: MemoryKind::Device,
                    usage: BufferUsage::COPY_SOURCE.with(BufferUsage::COPY_DESTINATION),
                    account: declare_account("test.gpu").unwrap_or_else(|_| panic!("an account")),
                    name: intern("test").unwrap_or_else(|_| panic!("a name")),
                },
                None,
            )
            .unwrap_or_else(|error| panic!("a buffer: {error}"))
    };
    let (each, late) = (buffer(), buffer());
    let mut round = Round {
        each,
        late: None,
        ring: device
            .create_readback_ring(READBACK_CASES, WORD_BYTES)
            .unwrap_or_else(|error| panic!("a ring: {error}")),
        tapes: Some(device.new_image_tapes()),
        region: 0,
        submitted: 0,
    };
    // The scheduler of the tests; what it reserves at its start is made before the window opens.
    let config = SchedulerConfig::for_tests(FRAME_WORKERS, 1);
    let mut images = TestImages::new(
        &device,
        &one_level_machine(t3dd_topology::test_support::TEST_CORES),
        &config,
        true,
    );
    let warm = device
        .upload_ring()
        .regions()
        .max(READBACK_CASES)
        .saturating_mul(WARM_ROUNDS_PER_REGION);
    for _ in 0..warm {
        image(&device, &mut images, &mut round);
    }
    // Seen for the first time by the verifier in the window.
    round.late = Some(late);
    let window = AllocationWindow::open(&COUNTING_ALLOCATOR);
    for _ in 0..COUNTED_ROUNDS {
        image(&device, &mut images, &mut round);
    }
    assert_eq!(window.allocated_bytes(), 0, "bytes allocated once warm");
    drop(images);
    assert_eq!(device.release_readback_ring(&round.ring), Ok(()));
}

/// Runs the test of the program on the main thread, as the arguments choose it.
fn main() -> ExitCode {
    window_tests::run_window_tests(&[("image_without_allocation", image_without_allocation)])
}
