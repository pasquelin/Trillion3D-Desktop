//! Tests of the cases of image on the card of the machine (`docs/design/gpu.md` amendment 20
//! line 3, amendment 21 line 8 (e)): the reserves taken before the recording, a case back after
//! a panic, no spare taken in steady state, the cases grown with the workers, and the reserves of
//! a queue within `gpu.pools.max_per_queue` on both paths.

use core::sync::atomic::Ordering;
use std::panic::{AssertUnwindSafe, catch_unwind};
use std::sync::Arc;
use std::time::Instant;

use t3dd_base::{HasErrorCode, ModuleName};
use t3dd_gpu::{
    BufferId, BufferRange, BufferRef, BufferUsage, DeviceObject, DeviceOptions, GpuDevice,
    ImageTape, MemoryKind, MetalApi, NativeEncodeTask, ObjectBackend, PassHeader, PassRegion,
    QueueRole, ReadOutcome, ReadSource, ReadTicket, ReadbackRing, ResourceState, ServiceNote,
    SubmitBackend, SubmitTask,
};
use t3dd_tasks::{
    AttachedRole, AttachedThread, Band, Choice, CoreOccupancy, Count, ExclusiveTask, GraphSlot,
    GraphSpec, NativeThreads, NodeKind, NodeSpec, RunWait, Scheduler, SchedulerConfig, VersionBase,
};
use t3dd_topology::{CpuTopology, LevelDescription, TopologyDescription};

use crate::table::widen;
use t3dd_metal_bridge as bridge;

use crate::tests::{PATIENCE, buffer_desc, metal, open};

/// The bytes of the buffer an image fills: enough that the card is still at it when the next
/// image claims its cases, and that the feedback of an image, which frees its reserve after its
/// value is reached, comes within the time of the next one, the validation of Metal on (a fill
/// of 256 MiB, about a millisecond on a recent card).
const LONG_FILL_BYTES: u64 = 256 << 20;
/// The bytes of the buffer an image writes its rank into, read back.
const MARK_BYTES: u64 = 4;
/// The images of the steady state, over every region of image.
const STEADY_IMAGES: u32 = 100;
/// The images a test keeps in flight: one fewer than the regions, as the rhythm of the images
/// does.
const KEPT_IN_FLIGHT: u64 = 2;
/// The images of the test of the epochs, one object retired by each.
const RETIRING_IMAGES: u32 = 60;
/// The requests a service point may leave waiting under load: those of the images in flight,
/// the one just submitted, and the one whose value the card reached since the snapshot of the
/// epochs.
const WAITING_AT_MOST: u32 = 4;
/// The cases of image a device opens with when it grows them.
const FEW_CASES: u32 = 1;
/// The parts the workers ask when they grow from half as many.
const GROWN_PARTS: u32 = 4;
/// The parts the workers ask after a growth refused, then made.
const MOST_PARTS: u32 = 6;

/// The word whose four bytes are `byte`, as a fill writes it.
const fn word_of(byte: u8) -> u32 {
    u32::from_le_bytes([byte; 4])
}

/// A scheduler of one worker of frame, whose service never helps the frame, running the graph of
/// an image of one device: its encoding, then its submission.
struct Images {
    me: AttachedThread,
    slot: GraphSlot,
    // Dropped last: the thread attached and the graph go before it.
    _scheduler: Scheduler,
}

impl Images {
    fn new(device: &Arc<GpuDevice>) -> Self {
        let description = TopologyDescription::of_levels(
            vec![LevelDescription::cores("Performance", 2)],
            128,
            16_384,
        );
        let topology = CpuTopology::from_description(&description)
            .unwrap_or_else(|error| panic!("a topology: {error}"));
        let config = SchedulerConfig {
            frame_workers: Count::Set(1),
            service_workers: Count::Set(1),
            max_participants: Count::Set(2),
            service_helps_frame: Choice::Off,
            stack_bytes_frame: 256 << 10,
            stack_bytes_service: 256 << 10,
            arena_initial_bytes: Some(64 << 10),
            ..SchedulerConfig::default()
        };
        let scheduler = Scheduler::start_with(&config, &topology, Box::new(NativeThreads))
            .unwrap_or_else(|error| panic!("a scheduler: {error}"));
        let me = scheduler
            .attach_current_thread(AttachedRole::Participant("test"), CoreOccupancy::Sleeping)
            .unwrap_or_else(|error| panic!("attached: {error}"));
        let module = ModuleName("gpu");
        let submit: Box<dyn ExclusiveTask> = Box::new(SubmitTask::new(device));
        let nodes = vec![
            NodeSpec::new(
                "encode",
                module,
                NodeKind::Parallel(Box::new(NativeEncodeTask::new(device))),
            ),
            NodeSpec::new("submit", module, NodeKind::Exclusive(submit)),
        ];
        let slot = scheduler
            .reserve_graph_slot()
            .unwrap_or_else(|error| panic!("a slot: {error}"));
        let compiled = scheduler
            .compile_graph(GraphSpec::new("image", nodes))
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

/// A device of Metal shared with the nodes of its images, its buffers and its ring of reading
/// back.
struct Card {
    device: Arc<GpuDevice>,
    ring: ReadbackRing,
    long: BufferId,
    mark: BufferId,
    images: Images,
}

impl Card {
    /// `None`, said "skipped", on a machine without an adapter at the floor.
    fn open(options: &DeviceOptions) -> Option<Self> {
        let device = Arc::new(open(options)?);
        let ring = device
            .create_readback_ring(1, MARK_BYTES)
            .unwrap_or_else(|error| panic!("a ring of reading back: {error:?}"));
        let make = |bytes, usage| {
            device
                .create_buffer(&buffer_desc(bytes, MemoryKind::Device, usage), None)
                .unwrap_or_else(|error| panic!("a buffer: {error:?}"))
        };
        let long = make(LONG_FILL_BYTES, BufferUsage::COPY_DESTINATION);
        let mark = make(
            MARK_BYTES,
            BufferUsage::COPY_DESTINATION.with(BufferUsage::COPY_SOURCE),
        );
        // A service point at least: the ring of reading back becomes resident there.
        let deadline = Instant::now() + PATIENCE;
        loop {
            let _ = device.serve_objects();
            if [long, mark]
                .iter()
                .all(|buffer| device.buffer_state(*buffer) == ResourceState::Ready)
            {
                break;
            }
            assert!(Instant::now() < deadline, "the buffers become resident");
            std::thread::yield_now();
        }
        let images = Images::new(&device);
        Some(Self {
            device,
            ring,
            long,
            mark,
            images,
        })
    }

    /// The tape of an image: the long fill, then `value` written into each byte of the mark
    /// (Metal fills by a byte), read back when `read`.
    fn tape(&self, value: u8, read: bool) -> (ImageTape, Option<ReadTicket>) {
        let value = word_of(value);
        let header = PassHeader {
            pass: 1,
            queue: QueueRole::Main,
            region: PassRegion::without(),
            accesses: &[],
        };
        let mut pass = self
            .device
            .begin_copy(&header)
            .unwrap_or_else(|error| panic!("a pass: {error:?}"));
        pass.fill_buffer(
            BufferRange {
                buffer: BufferRef::Buffer(self.long),
                offset: 0,
                bytes: LONG_FILL_BYTES,
            },
            value,
        );
        let mark = BufferRange {
            buffer: BufferRef::Buffer(self.mark),
            offset: 0,
            bytes: MARK_BYTES,
        };
        pass.fill_buffer(mark, value);
        let ticket = read.then(|| {
            pass.cuts(&[crate::tests::AFTER_COPY]);
            pass.read_back(&self.ring, ReadSource::Buffer(mark))
                .unwrap_or_else(|error| panic!("a read back: {error:?}"))
        });
        let tape = pass
            .finish()
            .unwrap_or_else(|error| panic!("a pass ends: {error:?}"));
        (ImageTape::Recorded(tape), ticket)
    }

    /// One image of region `region`: its cases claimed, then its tape encoded and submitted.
    /// The ticket of its mark when `read`.
    fn image(&mut self, region: u32, value: u8, read: bool) -> Option<ReadTicket> {
        assert_eq!(
            self.device.claim_image_cases(region),
            Ok(()),
            "the cases of region {region} are claimed"
        );
        self.run(value, read)
    }

    /// The tape of an image encoded and submitted, its cases claimed already.
    fn run(&mut self, value: u8, read: bool) -> Option<ReadTicket> {
        let (tape, ticket) = self.tape(value, read);
        self.submit(tape);
        ticket
    }

    /// `tape` encoded and submitted as an image, its cases claimed already.
    fn submit(&mut self, tape: ImageTape) {
        let mut tapes = self.device.new_image_tapes();
        assert!(tapes.push(tape).is_ok(), "a tape of the image");
        assert!(
            self.device.lend_image_tapes(tapes).is_ok(),
            "the tapes lent"
        );
        self.images.run();
        assert!(
            self.device.take_back_image_tapes().is_some(),
            "the tapes taken back"
        );
    }

    /// The word `ticket` read back, once its image is done.
    fn read(&self, mut ticket: ReadTicket) -> u32 {
        let deadline = Instant::now() + PATIENCE;
        loop {
            let mut word = [0; 4];
            let outcome = self.ring.try_take(&self.device, ticket, &mut |bytes| {
                word.copy_from_slice(bytes.get(..4).unwrap_or(&[0; 4]));
            });
            match outcome {
                Ok(ReadOutcome::NotYet(again)) if Instant::now() < deadline => ticket = again,
                Ok(ReadOutcome::Ready) => return u32::from_le_bytes(word),
                Ok(outcome) => panic!("the mark of the image is read: {outcome:?}"),
                Err(refused) => panic!("a reading is taken: {:?}", refused.error),
            }
            std::thread::yield_now();
        }
    }

    /// Waits until the card reached `value` on the main queue.
    fn reach(&self, value: u64) {
        let deadline = Instant::now() + PATIENCE;
        while self.device.completed(QueueRole::Main) < value {
            assert!(Instant::now() < deadline, "the card reaches {value}");
            std::thread::yield_now();
        }
    }
}

/// `image_pools_are_taken_before_the_recording` (amendment 20 line 3): a case of region r whose
/// reserve a batch in flight holds is exchanged at `claim_image_cases`, without an allocation;
/// the image then encodes into the reserve it received and reaches the card. The count of the
/// allocations holds without debug assertions only (`objc2` checks every message under them,
/// which allocates), so the test runs in the step `bridge-alloc` of `tools/check.sh`.
#[test]
#[ignore = "run by the step bridge-alloc of tools/check.sh, without debug assertions"]
fn image_pools_are_taken_before_the_recording() {
    if cfg!(debug_assertions) {
        panic!(
            "objc2 checks every message under debug assertions, which allocates: run under the profile bridge-alloc"
        );
    }
    let Some(mut card) = Card::open(&DeviceOptions::default()) else {
        return;
    };
    // Warmed: each region's reserve has opened a batch once.
    for region in 0..metal(&card.device).image_cases.regions {
        let value = u8::try_from(region + 1).unwrap_or(u8::MAX);
        let region = u32::try_from(region).unwrap_or(u32::MAX);
        if let Some(ticket) = card.image(region, value, true) {
            assert_eq!(card.read(ticket), word_of(value));
        }
        let _ = card.device.serve_objects();
    }
    // The long fill holds the reserve of region 0 in flight while the same region is claimed
    // again.
    let _ = card.image(0, 7, false);
    let mut claimed = None;
    let counted = allocation_counter::measure(|| {
        claimed = Some(card.device.claim_image_cases(0));
    });
    assert_eq!(claimed, Some(Ok(())), "the busy reserve is exchanged");
    assert_eq!(counted.count_total, 0, "the allocations of the claim");
    let ticket = card.run(8, true);
    let Some(ticket) = ticket else {
        panic!("a ticket of the mark");
    };
    assert_eq!(
        card.read(ticket),
        word_of(8),
        "the image encoded in the reserve received"
    );
}

/// `an_image_case_comes_back_after_a_panic` (amendment 20 line 3): a panic while the guard holds
/// the reserve of a case puts it back, and the next image of its region takes it.
#[test]
fn an_image_case_comes_back_after_a_panic() {
    let Some(device) = open(&DeviceOptions::default()) else {
        return;
    };
    let metal = metal(&device);
    let panicked = catch_unwind(AssertUnwindSafe(|| {
        let _held = metal
            .image_cases
            .take(0, 0, 0)
            .unwrap_or_else(|error| panic!("the case is full: {error:?}"));
        panic!("a fault while the reserve is out");
    }));
    assert!(panicked.is_err(), "the panic is caught");
    assert_eq!(
        metal.reserve_image_pools(0, 1),
        Ok(1),
        "the case of region 0 holds its reserve again"
    );
}

/// `steady_state_never_takes_a_spare` (amendment 20 line 3): a hundred images over every region,
/// two in flight, the service point at each: no reserve of the reservoirs is ever asked, which
/// their lowest sizes make seen at the first, and no image is skipped.
#[test]
fn steady_state_never_takes_a_spare() {
    let mut options = DeviceOptions::default();
    let pools = &mut options.tapes.pools;
    (pools.spare, pools.background, pools.max_growth_factor) = (1, 1, 1);
    let Some(mut card) = Card::open(&options) else {
        return;
    };
    let regions = u32::try_from(metal(&card.device).image_cases.regions).unwrap_or(u32::MAX);
    let first = card.device.completed(QueueRole::Main);
    for image in 0..STEADY_IMAGES {
        // The rhythm of the images: the image `KEPT_IN_FLIGHT` before is done.
        card.reach((first + u64::from(image) + 1).saturating_sub(KEPT_IN_FLIGHT));
        let _ = card.image(image % regions, 0, false);
        let _ = card.device.serve_objects();
    }
    card.reach(first + u64::from(STEADY_IMAGES));
    let counts = metal(&card.device).bridge().pool_counts();
    assert_eq!(
        (
            counts.spare_refused,
            counts.background_refused,
            counts.grown
        ),
        (0, 0, 0),
        "no reserve of a reservoir asked: {counts:?}"
    );
}

/// `image_cases_grow_with_the_workers` (amendment 20 line 3): a device opened for two parts,
/// asked four by the plan, takes two, and four from the image after the next service point.
#[test]
fn image_cases_grow_with_the_workers() {
    let mut options = DeviceOptions::default();
    let images = options.objects.flight.images_in_flight_capacity;
    let pools = &mut options.tapes.pools;
    pools.image_cases = GROWN_PARTS / 2;
    // The places of the parts grown, beside those the defaults hold.
    pools.max_per_queue += GROWN_PARTS * images;
    assert!(
        options
            .image_case_bound()
            .is_ok_and(|bound| bound.get() >= GROWN_PARTS),
        "a bound that holds the parts grown"
    );
    let Some(device) = open(&options) else {
        return;
    };
    let metal = metal(&device);
    assert_eq!(
        metal.reserve_image_pools(0, GROWN_PARTS),
        Ok(GROWN_PARTS / 2),
        "the parts made"
    );
    let _ = device.serve_objects();
    assert_eq!(
        metal.reserve_image_pools(1, GROWN_PARTS),
        Ok(GROWN_PARTS),
        "the parts the workers asked, two images later"
    );
}

/// `a_refused_growth_is_said_and_not_retried` (`docs/design/gpu.md` amendment 25 line 4): a growth
/// refused at a service point is returned once, the parts made kept; it is not tried again at the
/// next service points, until a native object is destroyed or more parts are wanted. Faults seen
/// failing: the growth tried at each service point; the destruction not followed, the growth never
/// tried again.
#[test]
fn a_refused_growth_is_said_and_not_retried() {
    let mut options = DeviceOptions::default();
    let images = options.objects.flight.images_in_flight_capacity;
    let pools = &mut options.tapes.pools;
    pools.image_cases = GROWN_PARTS / 2;
    pools.max_per_queue += MOST_PARTS * images;
    assert!(
        options
            .image_case_bound()
            .is_ok_and(|bound| bound.get() >= MOST_PARTS),
        "a bound that holds the parts grown"
    );
    let Some(device) = open(&options) else {
        return;
    };
    let metal = metal(&device);
    let cases = &metal.image_cases;
    let made = || cases.made.load(Ordering::Relaxed);
    let _ = metal.reserve_image_pools(0, GROWN_PARTS);
    cases.refuse_next.store(true, Ordering::Relaxed);
    let refused = metal.service().growth_refused;
    assert_eq!(
        refused.map(|refused| (refused.wanted, refused.error.code().as_str())),
        Some((GROWN_PARTS, "gpu.table_full")),
    );
    assert_eq!(made(), GROWN_PARTS / 2, "the parts made kept");
    // Nothing changed: never tried again.
    let counts = metal.bridge().pool_counts();
    for _ in 0..3 {
        let _ = metal.reserve_image_pools(0, GROWN_PARTS);
        assert_eq!(metal.service(), ServiceNote::default());
        assert_eq!(made(), GROWN_PARTS / 2);
        assert_eq!(metal.bridge().pool_counts(), counts);
    }
    // A native object destroyed: tried again, and made.
    let buffer = device
        .create_buffer(
            &buffer_desc(
                MARK_BYTES,
                MemoryKind::Device,
                BufferUsage::COPY_DESTINATION,
            ),
            None,
        )
        .unwrap_or_else(|error| panic!("a buffer: {error:?}"));
    assert_eq!(device.destroy(DeviceObject::Buffer(buffer)), Ok(()));
    let start = Instant::now();
    while device.resource(DeviceObject::Buffer(buffer)).is_some() && start.elapsed() < PATIENCE {
        let _ = device.serve_objects();
    }
    assert_eq!(metal.service(), ServiceNote::default());
    assert_eq!(made(), GROWN_PARTS, "tried again after the destruction");
    // More parts wanted: made at the next service point.
    let _ = metal.reserve_image_pools(1, MOST_PARTS);
    assert_eq!(metal.service(), ServiceNote::default());
    assert_eq!(made(), MOST_PARTS);
}

/// `reserves_stay_within_max_per_queue_on_both_paths` (amendment 21 line 8 (e), amendment 23):
/// on Metal 4 and on Metal 3 forced, the cases grown to their bound B, asked past it, keep the
/// reserves of a queue (the cases, the reservoirs at their whole growth and the reserves of the
/// surfaces) within `gpu.pools.max_per_queue`.
#[test]
fn reserves_stay_within_max_per_queue_on_both_paths() {
    for api in [MetalApi::Metal4, MetalApi::Metal3] {
        let mut options = DeviceOptions {
            metal_api: api,
            ..DeviceOptions::default()
        };
        options.tapes.pools.image_cases = FEW_CASES;
        let Some(device) = open(&options) else {
            return;
        };
        let bound = options
            .image_case_bound()
            .unwrap_or_else(|error| panic!("the bound of the cases: {error:?}"));
        let pools = options
            .tapes
            .pool_counts()
            .unwrap_or_else(|error| panic!("the sizes of the pools: {error:?}"));
        let surfaces = options
            .surfaces
            .max_surfaces()
            .unwrap_or_else(|error| panic!("the surfaces: {error:?}"));
        let metal = metal(&device);
        let cases = &metal.image_cases;
        // Asked past the bound, twice, a service point after each: the growth stops at B.
        let past = bound.get() * 2;
        for _ in 0..2 {
            let _ = metal.reserve_image_pools(0, past);
            let _ = device.serve_objects();
        }
        assert_eq!(
            metal.reserve_image_pools(0, past),
            Ok(bound.get()),
            "{api:?}: the cases grown to B"
        );
        let regions = u64::try_from(cases.regions).unwrap_or(u64::MAX);
        let made = u64::from(cases.made.load(core::sync::atomic::Ordering::Relaxed));
        let reservoirs = (u64::from(pools.spare.get()) + u64::from(pools.background.get()))
            * u64::from(pools.max_growth_factor.get());
        let alive = made * regions + reservoirs + u64::from(surfaces.get()) * regions;
        assert!(
            alive <= u64::from(pools.max_per_queue.get()),
            "{api:?}: {alive} reserves of a queue past gpu.pools.max_per_queue {}",
            pools.max_per_queue
        );
        assert_eq!(widen(bound.get()), cases.bound, "{api:?}: the cells of B");
    }
}

/// `epoch_advances_every_service_point_under_load` (`docs/design/gpu.md` §3.12, amendment 20 line
/// 12): images encoded on the workers of a scheduler, one object retired by each, two in flight,
/// a service point after each: the requests left waiting never pass those of the images in
/// flight, and every object is given back once the card reached the last. Fault seen failing:
/// the epochs of the boundary never served, every request stays waiting.
#[test]
fn epoch_advances_every_service_point_under_load() {
    let Some(mut card) = Card::open(&DeviceOptions::default()) else {
        return;
    };
    let regions = u32::try_from(metal(&card.device).image_cases.regions).unwrap_or(u32::MAX);
    let retired: Vec<BufferId> = (0..RETIRING_IMAGES)
        .map(|_| {
            card.device
                .create_buffer(
                    &buffer_desc(
                        MARK_BYTES,
                        MemoryKind::Device,
                        BufferUsage::COPY_DESTINATION,
                    ),
                    None,
                )
                .unwrap_or_else(|error| panic!("a buffer: {error:?}"))
        })
        .collect();
    let deadline = Instant::now() + PATIENCE;
    while retired
        .iter()
        .any(|buffer| card.device.buffer_state(*buffer) != ResourceState::Ready)
    {
        assert!(Instant::now() < deadline, "the buffers become resident");
        let _ = card.device.serve_objects();
        std::thread::yield_now();
    }
    let first = card.device.completed(QueueRole::Main);
    let mut released = 0;
    for (image, buffer) in (0..RETIRING_IMAGES).zip(&retired) {
        card.reach((first + u64::from(image) + 1).saturating_sub(KEPT_IN_FLIGHT));
        assert_eq!(card.device.claim_image_cases(image % regions), Ok(()));
        let header = PassHeader {
            pass: 1,
            queue: QueueRole::Main,
            region: PassRegion::without(),
            accesses: &[],
        };
        let mut pass = card
            .device
            .begin_copy(&header)
            .unwrap_or_else(|error| panic!("a pass: {error:?}"));
        pass.fill_buffer(
            BufferRange {
                buffer: BufferRef::Buffer(card.long),
                offset: 0,
                bytes: LONG_FILL_BYTES,
            },
            0,
        );
        pass.fill_buffer(
            BufferRange {
                buffer: BufferRef::Buffer(*buffer),
                offset: 0,
                bytes: MARK_BYTES,
            },
            0,
        );
        let tape = pass
            .finish()
            .unwrap_or_else(|error| panic!("a pass ends: {error:?}"));
        card.submit(ImageTape::Recorded(tape));
        assert_eq!(
            card.device.destroy(DeviceObject::Buffer(*buffer)),
            Ok(()),
            "the object of image {image} retired"
        );
        let report = card.device.serve_objects();
        released += report.released;
        assert!(
            report.waiting <= WAITING_AT_MOST,
            "image {image}: {} requests waiting",
            report.waiting
        );
    }
    card.reach(first + u64::from(RETIRING_IMAGES));
    let deadline = Instant::now() + PATIENCE;
    while released < RETIRING_IMAGES {
        assert!(
            Instant::now() < deadline,
            "{released} objects given back of {RETIRING_IMAGES}"
        );
        released += card.device.serve_objects().released;
        std::thread::yield_now();
    }
}

/// The delay of an epoch of an image in `leaked_guard_stalls_and_is_reported`, in milliseconds.
const LEAK_STALL_MS: u32 = 10;
/// How long images pass after the guard is forgotten.
const LEAK_WINDOW: core::time::Duration = core::time::Duration::from_millis(50);

/// `leaked_guard_stalls_and_is_reported` (`docs/design/gpu.md` amendment 10 line 222 (1),
/// amendment 26 line 2): the layer open under Metal, `gpu.epoch.stall_ms` at 10, a batch of an
/// image opened and its guard kept out of it (never submitted), no destruction, then images for 50 ms with a service
/// point after each: the layer says the epoch held once, by one batch, of the delay of an image;
/// then a buffer destroyed is never given back. Fault seen failing: the note of the realization
/// left empty, nothing said.
#[test]
fn leaked_guard_stalls_and_is_reported() {
    let mut options = DeviceOptions::default();
    options.watch.epoch.stall_ms = LEAK_STALL_MS;
    let Some(mut card) = Card::open(&options) else {
        return;
    };
    let realization = metal(&card.device);
    let regions = u32::try_from(realization.image_cases.regions).unwrap_or(u32::MAX);
    let queue = realization
        .bridge()
        .queue(0)
        .unwrap_or_else(|error| panic!("the main queue: {error:?}"));
    let mut pool = realization
        .bridge()
        .create_pool(queue)
        .unwrap_or_else(|error| panic!("a pool: {error:?}"));
    let leaked = realization
        .bridge()
        .open_batch(&mut pool, bridge::BatchKind::Frame)
        .unwrap_or_else(|error| panic!("a batch: {error:?}"));
    // The guard is kept out of its batch: never submitted nor let go until the end of the test.
    let first = card.device.completed(QueueRole::Main);
    let began = Instant::now();
    let mut said = Vec::new();
    let mut image = 0_u32;
    while began.elapsed() < LEAK_WINDOW {
        card.reach((first + u64::from(image) + 1).saturating_sub(KEPT_IN_FLIGHT));
        let _ = card.image(image % regions, 0, false);
        said.extend(card.device.serve_objects().epoch_stalled);
        image += 1;
    }
    assert_eq!(said.len(), 1, "the epoch held said once: {said:?}");
    assert_eq!(said[0].open_batches, 1);
    assert_eq!(said[0].open_background, 0, "the delay of an image");
    let buffer = card
        .device
        .create_buffer(
            &buffer_desc(
                MARK_BYTES,
                MemoryKind::Device,
                BufferUsage::COPY_DESTINATION,
            ),
            None,
        )
        .unwrap_or_else(|error| panic!("a buffer: {error:?}"));
    assert_eq!(card.device.destroy(DeviceObject::Buffer(buffer)), Ok(()));
    card.reach(first + u64::from(image));
    for _ in 0..RETIRING_IMAGES {
        assert_eq!(
            card.device.serve_objects().released,
            0,
            "nothing given back early"
        );
    }
    drop((leaked, pool));
}

/// The hold the realization reads from the boundary (`docs/design/gpu.md` amendment 26 line 2
/// (c)): held by batches open; none when the ring of the snapshots is full without a batch open,
/// the card late, which `gpu.device.hung` says.
#[test]
fn a_full_ring_of_snapshots_without_a_batch_is_not_a_hold() {
    let report = |open_batches, snapshots_full| bridge::ServiceReport {
        epoch: 7,
        reached: 5,
        advanced: false,
        snapshots_full,
        blocked_since: Some(Instant::now()),
        open_batches,
        open_background: 0,
    };
    assert_eq!(crate::memory::epochs_held_of(report(0, true)), None);
    assert_eq!(crate::memory::epochs_held_of(report(1, true)), None);
    assert_eq!(
        crate::memory::epochs_held_of(report(1, false)).map(|hold| hold.epoch),
        Some(7)
    );
}
