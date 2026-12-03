//! No allocation once warm (§6, C-2) on the path of an image: its tapes recorded, one reading a
//! buffer back into a case of a ring; encoded by blocks on the frame workers of the scheduler
//! (`NativeEncodeTask`), then submitted (`SubmitTask`); the value of the main queue waited for;
//! the case read and taken. The counting allocator of t3dd_alloc sees every allocation of the
//! process, the workers' too; one test in this program, so that no other test allocates while
//! its window is open.

use std::sync::Arc;

use t3dd_alloc::counting::AllocationWindow;
use t3dd_alloc::declare_account;
use t3dd_base::{ModuleName, NanoDuration};
use t3dd_collections::intern;
use t3dd_gpu::reference::{ALL_LINKS, ReferenceBackend, simulated_adapter, simulated_profile};
use t3dd_gpu::{
    AdapterId, AdapterKind, ApiFamily, BufferDesc, BufferId, BufferRange, BufferRef, BufferUsage,
    DeviceOptions, FloorVerdict, GpuDevice, GpuSystem, ImageTape, ImageTapes, MemoryKind,
    NativeEncodeTask, PassHeader, PassRegion, QueueRole, ReadOutcome, ReadSource, ReadTicket,
    ReadbackRing, SubmitTask, TimelinePoint,
};
use t3dd_tasks::{
    AttachedRole, AttachedThread, Band, Choice, CoreOccupancy, Count, ExclusiveTask, GraphSlot,
    GraphSpec, NativeThreads, NodeKind, NodeSpec, RunWait, Scheduler, SchedulerConfig, VersionBase,
};
use t3dd_topology::{CpuTopology, LevelDescription, TopologyDescription};

t3dd_alloc::install_counting_allocator!();

/// Fixed (test): the images run before the window opens, per case of image of a queue, so that
/// what is made once is made: each case of the realization keeps the room of its batch from one
/// use to the next, and the cases are taken in turn.
const WARM_ROUNDS_PER_CASE: u32 = 2;
/// Fixed (test): the images run with the window open.
const COUNTED_ROUNDS: u32 = 16;
/// Fixed (test): the tapes of an image, more than the frame workers, so that the encoding is
/// cut in several blocks.
const TAPES: u32 = 6;
/// Fixed (test): the frame workers that encode.
const FRAME_WORKERS: u32 = 2;
/// Fixed (test): the bytes of a word the tapes fill, and the case reads back.
const WORD_BYTES: u64 = 4;
/// Fixed (test): the bound of the wait for the value of an image, far past what the reference
/// takes.
const WAIT: NanoDuration = NanoDuration(1_000_000_000);

/// The graph of an image of one device on a scheduler of its own: its encoding by blocks on the
/// frame workers, then its submission, run from the thread of the test.
struct Images {
    me: AttachedThread,
    slot: GraphSlot,
    // Dropped last: the thread attached and the graph go before it.
    _scheduler: Scheduler,
}

impl Images {
    /// The graph of the images of `device`.
    fn new(device: &Arc<GpuDevice>) -> Self {
        let description = TopologyDescription::of_levels(
            vec![LevelDescription::cores("Performance", 4)],
            128,
            16_384,
        );
        let topology = CpuTopology::from_description(&description)
            .unwrap_or_else(|error| panic!("a topology: {error}"));
        let config = SchedulerConfig {
            frame_workers: Count::Set(FRAME_WORKERS),
            service_workers: Count::Set(1),
            max_participants: Count::Set(FRAME_WORKERS + 2),
            service_helps_frame: Choice::Off,
            ..SchedulerConfig::default()
        };
        let scheduler = Scheduler::start_with(&config, &topology, Box::new(NativeThreads))
            .unwrap_or_else(|error| panic!("a scheduler: {error}"));
        let me = scheduler
            .attach_current_thread(AttachedRole::Participant("test"), CoreOccupancy::Sleeping)
            .unwrap_or_else(|error| panic!("attached: {error}"));
        let module = ModuleName("gpu");
        let submit: Box<dyn ExclusiveTask> = Box::new(SubmitTask::new(device));
        let spec = GraphSpec::new(
            "image",
            vec![
                NodeSpec::new(
                    "encode",
                    module,
                    NodeKind::Parallel(Box::new(NativeEncodeTask::new(device))),
                ),
                NodeSpec::new("submit", module, NodeKind::Exclusive(submit)),
            ],
        );
        let slot = scheduler
            .reserve_graph_slot()
            .unwrap_or_else(|error| panic!("a slot: {error}"));
        let compiled = scheduler
            .compile_graph(spec)
            .unwrap_or_else(|error| panic!("compiled: {error}"));
        let Ok(bound) = compiled.bind(&mut ()) else {
            panic!("the graph of an image is bound");
        };
        if let Err(refused) = scheduler.install_graph(slot, bound) {
            panic!("installed: {}", refused.error);
        }
        Self {
            me,
            slot,
            _scheduler: scheduler,
        }
    }

    /// Runs the graph of one image, to its end.
    fn run(&mut self) {
        let ticket = self
            .me
            .run_graph(self.slot, Band::Frame, VersionBase(0))
            .unwrap_or_else(|error| panic!("a run: {error}"));
        loop {
            match self.me.wait(ticket) {
                Ok(RunWait::Finished(_)) => break,
                Ok(RunWait::NotYet) => {}
                Err(error) => panic!("a wait: {error}"),
            }
        }
    }
}

/// What one image of the test holds: its buffer, its ring of reading back, its tapes.
struct Round {
    each: BufferId,
    ring: ReadbackRing,
    tapes: Option<ImageTapes>,
    region: u32,
    /// The value the last image submitted on the main queue.
    submitted: u64,
}

/// One image on `device`: its tapes recorded, the last reading a word back; encoded and
/// submitted by `images`; its value waited for; its case taken. The tapes are dropped after,
/// and their room kept for the next image.
fn image(device: &GpuDevice, images: &mut Images, round: &mut Round) {
    let mut tapes = round
        .tapes
        .take()
        .unwrap_or_else(|| panic!("the tapes of the image"));
    let mut ticket: Option<ReadTicket> = None;
    for rank in 0..TAPES {
        let header = PassHeader {
            pass: rank + 1,
            queue: QueueRole::Main,
            region: PassRegion::without(),
            accesses: &[],
        };
        let mut pass = device
            .begin_copy(&header)
            .unwrap_or_else(|error| panic!("a pass: {error}"));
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
    let point = TimelinePoint {
        role: QueueRole::Main,
        value: submitted,
    };
    assert_eq!(device.wait_until(point, WAIT), Ok(()));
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

#[test]
fn image_without_allocation() {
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
    let device = Arc::new(
        system
            .open(AdapterId(1), &options)
            .unwrap_or_else(|error| panic!("the device opens: {error}")),
    );
    // The cases of image of a queue: `gpu.pools.max_per_queue` per image in flight.
    let cases = options
        .objects
        .flight
        .images_in_flight_capacity
        .saturating_mul(options.tapes.pools.max_per_queue);
    let each = device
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
        .unwrap_or_else(|error| panic!("a buffer: {error}"));
    let mut round = Round {
        each,
        ring: device
            .create_readback_ring(2, WORD_BYTES)
            .unwrap_or_else(|error| panic!("a ring: {error}")),
        tapes: Some(device.new_image_tapes()),
        region: 0,
        submitted: 0,
    };
    let mut images = Images::new(&device);
    for _ in 0..cases.saturating_mul(WARM_ROUNDS_PER_CASE) {
        image(&device, &mut images, &mut round);
    }
    let window = AllocationWindow::open(&COUNTING_ALLOCATOR);
    for _ in 0..COUNTED_ROUNDS {
        image(&device, &mut images, &mut round);
    }
    assert_eq!(window.allocated_bytes(), 0, "bytes allocated once warm");
    drop(images);
    assert_eq!(device.release_readback_ring(&round.ring), Ok(()));
}
