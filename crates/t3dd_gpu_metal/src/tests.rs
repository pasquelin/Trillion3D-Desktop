//! Tests of the realization on the card of the machine: what reaches the card through the layer
//! and is seen only in the bytes read back, and what the layer cannot show from outside (the
//! rings let go, the service point held, a retirement being marked, the upload ring switched
//! under a slice).

use core::sync::atomic::{AtomicU32, Ordering};
use core::time::Duration;
use std::sync::{Arc, Barrier};
use std::time::Instant;

use t3dd_alloc::{MemoryAccount, declare_account};
use t3dd_base::NanoDuration;
use t3dd_base::sync::MutexThroughPoison;
use t3dd_base::test_support::TEST_WAIT_LIMIT;
use t3dd_collections::{NameId, intern};
use t3dd_gpu::conformance::{NO_ADAPTER_AT_THE_FLOOR, auto_adapter, distinct_samplers};
use t3dd_gpu::test_images::TestImages;
use t3dd_gpu::{
    AccessMask, BackgroundRegion, BackgroundSubmit, BlockReason, BufferCopy, BufferDesc, BufferId,
    BufferRange, BufferRef, BufferTexels, BufferUsage, COPY_OVERLAPPING,
    COPY_WITHOUT_DESTINATION_USE, COPY_WITHOUT_SOURCE_USE, ColorAttachment, CommandTape,
    CreateRequest, DeviceObject, DeviceOptions, EncodeReport, GpuDevice, GpuError,
    GpuHandleSettings, GpuPoolSettings, GpuTableSettings, HandleKind, HandleWord, HeapDesc,
    LoadAction, MemoryKind, MetalApi, NativePlacement, NativeQueue, NativeSlot, NativeWait, NotYet,
    OUTSIDE_ITS_RESOURCE, ObjectBackend, PassHeader, PassRecorder, PassRegion, PathState,
    QueueRole, ReadOutcome, ReadSource, ReadTicket, ReadbackRing, RegionOutcome, Released,
    ResourceDesc, ResourceState, SAMPLER_SLOTS_LOWEST, SKIPPED_OUTSIDE_ITS_RESOURCE, SkipReason,
    StageMask, StoreAction, SubmitBackend, SyncCut, Technique, TextureCopy, TextureDesc,
    TextureFormat, TextureId, TextureRegion, TextureUsage, WaitOutcome,
};

use t3dd_metal_bridge as bridge;
use t3dd_tasks::SchedulerConfig;
use t3dd_topology::test_support::one_level_machine;

use crate::device::MetalDevice;
use crate::table::{BufferShape, Found, Native};

// Bounds of time on the card, the brake of the boundary built with the debug assertions alone
// (`docs/specs/P2-fenetre-carte-graphique-et-affichage/010-carte-graphique/001-gpu-sommaire-et-validation.md` line 6).
#[cfg(debug_assertions)]
mod stop_in_slices;
// The drawing and the compute through the layer: the aids the sealed tests share, the check of the
// declared accesses, the test of the allocations of the drawing.
mod draw;
use draw::{cleared, copies_tape, render_tape};
// The tests that need the sealed test shaders, run by the step `sealed-draw`.
mod sealed_tests;
// The times of the card: the ranges of timing written, read back and calibrated.
mod timing;

/// The texels of the textures: a row of 16 bytes in `rgba8_unorm`.
const EXTENT: [u32; 2] = [4, 4];
/// The bytes of a row of the textures.
const ROW_BYTES: u32 = 16;
/// The bytes of the buffers of the copies.
const BUFFER_BYTES: u64 = 256;
/// The cases of a ring of reading back, and the bytes of each.
const READ_SLOTS: u32 = 4;
/// See [`READ_SLOTS`].
const READ_SLOT_BYTES: u64 = 4096;
/// The colour of a first clear, and its texels in `rgba8_unorm`.
const FIRST: ([f32; 4], [u8; 4]) = ([1.0, 0.0, 1.0, 1.0], [255, 0, 255, 255]);
/// The colour of a second clear.
const SECOND: [f32; 4] = [0.0, 1.0, 0.0, 1.0];
/// The deadline of a wait a cut or a wake from another thread ends: the bound of a wait of a
/// test (`TEST_WAIT_LIMIT`), far past what the test allows the end to take.
const CUT_DEADLINE: Duration = TEST_WAIT_LIMIT;
/// The deadline of a wait for a value never submitted.
const SHORT_DEADLINE: Duration = Duration::from_millis(20);
/// How soon a notification ends a wait, its scheduling included: far before its deadline.
const WOKEN_WITHIN: Duration = Duration::from_secs(1);
/// The rounds that warm the pools before the round counted.
const WARM_ROUNDS: usize = 8;
/// The bytes of a slice of the upload ring written by the test of the allocations.
const UPLOAD_BYTES: u64 = 64;
/// How long service points give the pool of a round back.
const SETTLE: Duration = Duration::from_millis(20);

/// The writes of colour made visible to the copies that follow.
const AFTER_COLOUR: SyncCut = SyncCut::Stages {
    before: StageMask::COLOR_OUTPUT,
    after: StageMask::COPY,
    before_access: AccessMask::COLOR_WRITE,
    after_access: AccessMask::COPY_READ.with(AccessMask::COPY_WRITE),
};
/// The copies written made visible to the copies that follow.
pub(crate) const AFTER_COPY: SyncCut = SyncCut::Stages {
    before: StageMask::COPY,
    after: StageMask::COPY,
    before_access: AccessMask::COPY_WRITE,
    after_access: AccessMask::COPY_READ.with(AccessMask::COPY_WRITE),
};

/// `chosen`, the adapter `auto` chose, or `None` when no adapter of this machine meets the floor,
/// said on the error output as the tests of the boundary say it: a test of the card is then
/// skipped, never failed (`docs/specs/P2-fenetre-carte-graphique-et-affichage/010-carte-graphique/001-gpu-sommaire-et-validation.md` line 2 (b)).
fn skipped_without_card<T>(chosen: Result<T, GpuError>) -> Option<T> {
    match chosen {
        Ok(chosen) => Some(chosen),
        Err(GpuError::NoUsableAdapter { .. }) => {
            eprintln!("skipped: {NO_ADAPTER_AT_THE_FLOOR}");
            None
        }
        Err(error) => panic!("the adapters of Metal are listed and one is chosen: {error:?}"),
    }
}

/// Whether the adapter `adapter` of `system` takes Metal 4.
fn takes_metal4(system: &t3dd_gpu::GpuSystem, adapter: t3dd_gpu::AdapterId) -> bool {
    system
        .adapters()
        .iter()
        .any(|listed| listed.id == adapter && listed.driver.api == t3dd_gpu::GpuApiLevel::Metal4)
}

/// The paths of Metal the adapter `auto` chooses takes, played in turn by a test of each path:
/// Metal 4 where it takes it, then Metal 3, every Mac at the floor alike (`AGENTS.md`, DEC-148).
/// None, said "skipped", on a machine without an adapter at the floor.
pub(crate) fn paths() -> Vec<MetalApi> {
    let Some((system, adapter)) = skipped_without_card(auto_adapter(&crate::REALIZATION)) else {
        return Vec::new();
    };
    if takes_metal4(&system, adapter) {
        vec![MetalApi::Metal4, MetalApi::Metal3]
    } else {
        vec![MetalApi::Metal3]
    }
}

/// A device of Metal on the adapter `auto` chooses, opened with `options`; `None`, said
/// "skipped", on a machine without an adapter at the floor. Metal 4 asked of an adapter that does
/// not take it is no fault of the machine: `None`, said without the mark of a skip, so that a step
/// that refuses a skip passes on every Mac at the floor ([`paths`] never asks it).
pub(crate) fn open(options: &DeviceOptions) -> Option<GpuDevice> {
    let (mut system, adapter) = skipped_without_card(auto_adapter(&crate::REALIZATION))?;
    if options.metal_api == MetalApi::Metal4 && !takes_metal4(&system, adapter) {
        eprintln!("not played: no Metal 4 on this adapter");
        return None;
    }
    let opened = system.open(adapter, options);
    Some(opened.unwrap_or_else(|error| panic!("a device of Metal opens: {error:?}")))
}

/// The realization under `device`.
pub(crate) fn metal(device: &GpuDevice) -> &MetalDevice {
    device
        .realization()
        .downcast_ref()
        .unwrap_or_else(|| panic!("the realization is Metal"))
}

/// Waits until the card reached `value` on `role` of `device`, at most [`TEST_WAIT_LIMIT`].
pub(crate) fn reach(device: &GpuDevice, role: QueueRole, value: u64) {
    let deadline = Instant::now() + TEST_WAIT_LIMIT;
    while device.completed(role) < value {
        assert!(
            Instant::now() < deadline,
            "the card reaches {value} on {role:?}"
        );
        std::thread::yield_now();
    }
}

/// Passes of `pass` (a service point of a device, of its memory) until `done`, a pass before each
/// look, at most [`TEST_WAIT_LIMIT`]; past it, the test fails on `what`. A loop of its own: the
/// tests of the crate are built also under the profile `bridge-alloc`, where
/// `t3dd_base::test_support::until_within` (behind the debug assertions) is not there.
pub(crate) fn served_until<R>(
    mut pass: impl FnMut() -> R,
    what: &str,
    mut done: impl FnMut() -> bool,
) {
    let deadline = Instant::now() + TEST_WAIT_LIMIT;
    loop {
        let _ = pass();
        if done() {
            return;
        }
        assert!(Instant::now() < deadline, "{what}");
        std::thread::yield_now();
    }
}

/// `tapes` submitted in the background on `role` after `waits`, with the region `lease` if any, a
/// service point while the pools of the background run short, at most [`TEST_WAIT_LIMIT`]: the
/// value of the submission.
fn submit_in_background(
    device: &GpuDevice,
    role: QueueRole,
    tapes: &[&CommandTape],
    waits: &[t3dd_gpu::TimelinePoint],
    mut lease: Option<&mut BackgroundRegion<'_>>,
) -> u64 {
    let deadline = Instant::now() + TEST_WAIT_LIMIT;
    let submitted = loop {
        match device.submit_background(role, tapes, waits, lease.as_deref_mut()) {
            Err(GpuError::PoolExhausted { .. }) if Instant::now() < deadline => {
                let _ = device.serve_objects();
                std::thread::yield_now();
            }
            submitted => break submitted,
        }
    };
    let Ok(BackgroundSubmit::Submitted(point)) = submitted else {
        panic!("the tapes are submitted on {role:?}: {submitted:?}");
    };
    point.value
}

/// Submits `tapes` in the background on the main queue of `device`, with the region `lease` if
/// any, given back once submitted, and waits for their value.
fn run_tapes(device: &GpuDevice, tapes: &[&CommandTape], mut lease: Option<BackgroundRegion<'_>>) {
    let value = submit_in_background(device, QueueRole::Main, tapes, &[], lease.as_mut());
    drop(lease);
    reach(device, QueueRole::Main, value);
    let _ = device.serve_objects();
}

/// The report of `tapes`, encoded alone into a background batch of the main queue of `device` and
/// thrown away; the pool of that batch back to its reservoir after.
fn encode_alone(device: &GpuDevice, tapes: &[&CommandTape]) -> EncodeReport {
    let metal = metal(device);
    let report = metal.encode_report(
        tapes,
        &device.handles(),
        device.queues().native(QueueRole::Main),
    );
    let _ = metal.service();
    report
}

/// What `ticket` of `ring` gives once its writer is done, at most [`TEST_WAIT_LIMIT`], and the
/// bytes it read.
pub(crate) fn read_ticket(
    device: &GpuDevice,
    ring: &ReadbackRing,
    mut ticket: ReadTicket,
) -> (ReadOutcome, Vec<u8>) {
    let deadline = Instant::now() + TEST_WAIT_LIMIT;
    loop {
        let mut read = Vec::new();
        let outcome = ring.try_take(device, ticket, &mut |bytes| read = bytes.to_vec());
        match outcome {
            Ok(ReadOutcome::NotYet(again)) if Instant::now() < deadline => ticket = again,
            Ok(outcome) => return (outcome, read),
            Err(refused) => panic!("a reading is taken: {:?}", refused.error),
        }
        std::thread::yield_now();
    }
}

/// The description of a buffer of `bytes` for `usage`.
pub(crate) fn buffer_desc(bytes: u64, kind: MemoryKind, usage: BufferUsage) -> BufferDesc {
    BufferDesc {
        bytes,
        kind,
        usage,
        account: account(),
        name: name(),
    }
}

/// The account of the objects of these tests.
fn account() -> MemoryAccount {
    declare_account("test.metal_realization")
        .unwrap_or_else(|error| panic!("an account: {error:?}"))
}

/// The name of the objects of these tests.
pub(crate) fn name() -> NameId {
    intern("metal_realization").unwrap_or_else(|error| panic!("a name: {error:?}"))
}

/// The description of a texture of [`EXTENT`] in `format` for `usage`.
fn texture_desc(format: TextureFormat, usage: TextureUsage) -> TextureDesc {
    TextureDesc::one_level(EXTENT, format, usage, account(), name())
}

/// Fixed (structure): the cores of the machine the images of the tests run on.
const IMAGE_CORES: u16 = 2;

/// The graph of the images of `device` on one worker of frame and one of service, which never
/// helps the frame: its encoding, then its submission.
pub(crate) fn images(device: &Arc<GpuDevice>) -> TestImages {
    let config = SchedulerConfig::for_tests(1, 1);
    TestImages::new(device, &one_level_machine(IMAGE_CORES), &config, true)
}

/// A device, a ring of reading back, and the objects made, resident before a batch names them.
struct Card {
    device: GpuDevice,
    ring: ReadbackRing,
    textures: Vec<TextureId>,
    buffers: Vec<BufferId>,
}

/// Service points of `device` for [`SETTLE`]: the pool of a round given back. The service point of
/// the module, played outside it: the upload ring made and its background regions opened.
fn settle_service_points(device: &GpuDevice) {
    let settled = Instant::now();
    while settled.elapsed() < SETTLE {
        let _ = t3dd_gpu::conformance::service_point(device);
        std::thread::yield_now();
    }
}

impl Card {
    /// `None`, said "skipped", on a machine without an adapter at the floor.
    fn open() -> Option<Self> {
        Self::with(&DeviceOptions::default())
    }

    /// The device of `options`; `None`, said, without an adapter at the floor or without the path.
    fn with(options: &DeviceOptions) -> Option<Self> {
        let device = open(options)?;
        let ring = device
            .create_readback_ring(READ_SLOTS, READ_SLOT_BYTES)
            .unwrap_or_else(|error| panic!("a ring of reading back: {error:?}"));
        Some(Self {
            device,
            ring,
            textures: Vec::new(),
            buffers: Vec::new(),
        })
    }

    fn texture(&mut self, format: TextureFormat, usage: TextureUsage) -> TextureId {
        let desc = texture_desc(format, usage);
        let texture = self
            .device
            .create_texture(&desc, None)
            .unwrap_or_else(|error| panic!("a texture: {error:?}"));
        self.textures.push(texture);
        texture
    }

    fn buffer(&mut self, usage: BufferUsage) -> BufferId {
        let desc = buffer_desc(BUFFER_BYTES, MemoryKind::Device, usage);
        let buffer = self
            .device
            .create_buffer(&desc, None)
            .unwrap_or_else(|error| panic!("a buffer: {error:?}"));
        self.buffers.push(buffer);
        buffer
    }

    /// Service points until every object made is resident.
    fn settle(&self) {
        served_until(
            || self.device.serve_objects(),
            "the objects become resident",
            || {
                self.textures
                    .iter()
                    .all(|texture| self.device.texture_state(*texture) == ResourceState::Ready)
                    && self
                        .buffers
                        .iter()
                        .all(|buffer| self.device.buffer_state(*buffer) == ResourceState::Ready)
            },
        );
    }

    /// A render pass on `colors`, with nothing in it.
    fn render(&self, colors: &[ColorAttachment]) -> CommandTape {
        render_tape(
            &self.device,
            QueueRole::Main,
            PassRegion::without(),
            (colors, None),
            |_| {},
        )
    }

    /// A pass of copies: `cut` first, then `copy` if any, then a read back of `texture` taken as
    /// `format`: the tape and the ticket.
    fn read_texture(
        &self,
        cut: SyncCut,
        copy: Option<&TextureCopy>,
        texture: TextureId,
        format: TextureFormat,
    ) -> (CommandTape, ReadTicket) {
        let mut pass = self
            .device
            .begin_copy(&PassHeader::main(2, PassRegion::without()))
            .unwrap_or_else(|error| panic!("a pass of copies: {error:?}"));
        pass.cuts(&[cut]);
        if let Some(copy) = copy {
            pass.copy_texture(copy);
            pass.cuts(&[AFTER_COPY]);
        }
        let ticket = pass
            .read_back(
                &self.ring,
                ReadSource::Texture {
                    from: TextureRegion::corner(texture),
                    extent: EXTENT,
                    format,
                },
            )
            .unwrap_or_else(|error| panic!("a read back: {error:?}"));
        let tape = pass
            .finish()
            .unwrap_or_else(|error| panic!("a pass ends: {error:?}"));
        (tape, ticket)
    }

    /// The report of a pass of copies that `record` fills, encoded alone into a background batch
    /// of the main queue and thrown away; the pool of that batch back to its reservoir after.
    fn encode_alone(&self, record: impl FnOnce(&mut PassRecorder<'_>)) -> EncodeReport {
        let tape = copies_tape(&self.device, QueueRole::Main, PassRegion::without(), record);
        encode_alone(&self.device, &[&tape])
    }

    /// Submits `tapes` in the background on the main queue, and waits for their value.
    fn run(&self, tapes: &[&CommandTape]) {
        run_tapes(&self.device, tapes, None);
    }

    /// What `ticket` gives once its writer is done, and the bytes it read.
    fn read(&self, ticket: ReadTicket) -> (ReadOutcome, Vec<u8>) {
        read_ticket(&self.device, &self.ring, ticket)
    }
}

/// Whether `read` holds the texels of a texture of [`EXTENT`], each `texel` within `step` steps of
/// rounding (0: exactly).
fn all_texels(read: &[u8], texel: [u8; 4], step: u8) -> bool {
    let texels = usize::try_from(EXTENT[0] * EXTENT[1]).unwrap_or(0);
    read.len() == texels * texel.len()
        && read.chunks(texel.len()).all(|seen| {
            seen.iter()
                .zip(texel)
                .all(|(got, want)| got.abs_diff(want) <= step)
        })
}

#[test]
fn a_read_back_skipped_reads_unwritten() {
    let Some(mut card) = Card::open() else {
        return;
    };
    let bgra = card.texture(
        TextureFormat::Bgra8Unorm,
        TextureUsage::RENDER_TARGET.with(TextureUsage::COPY_SOURCE),
    );
    card.settle();
    let clear = card.render(&[ColorAttachment {
        target: TextureRegion::corner(bgra),
        load: LoadAction::Clear(FIRST.0),
        store: StoreAction::Store,
    }]);
    // Read as another format than its own: skipped, never read with its channels swapped.
    let (reads, ticket) = card.read_texture(AFTER_COLOUR, None, bgra, TextureFormat::Rgba8Unorm);
    let (abandoned, given_up) =
        card.read_texture(AFTER_COLOUR, None, bgra, TextureFormat::Rgba8Unorm);
    card.run(&[&clear, &reads, &abandoned]);
    // The tapes live on: the answer is the realization's, not the one of a tape ended.
    let (outcome, read) = card.read(ticket);
    assert_eq!(outcome, ReadOutcome::Unwritten, "{read:?}");
    // Its mark is given once: the case is free again.
    assert_eq!(card.ring.abandon(&card.device, given_up), Ok(()));
    drop((reads, abandoned));
}

/// `readback_slots_start_on_the_texture_copy_step` (`docs/specs/P2-fenetre-carte-graphique-et-affichage/010-carte-graphique/001-gpu-sommaire-et-validation.md` line 2):
/// on the card, a ring of three cases a texel past a row of a reading, then a reading of one texel
/// into each: each arrives, the boundary refusing a copy from a texture into a case that starts
/// off the step of its offset. Fault seen failing: the step of the cases of the boundary at 4, the
/// second case starts at a row and a texel and its reading is never written.
#[test]
fn readback_slots_start_on_the_texture_copy_step() {
    /// Fixed (test): the cases of the ring.
    const SLOTS: usize = 3;
    let Some(mut card) = Card::open() else {
        return;
    };
    let format = TextureFormat::Rgba8Unorm;
    let texel = format.texel_bytes();
    let texture = card.texture(
        format,
        TextureUsage::RENDER_TARGET.with(TextureUsage::COPY_SOURCE),
    );
    card.settle();
    let limits = card.device.capabilities().profile().limits;
    // The rows of a reading under Metal: on the copy step alone, its rows on the texel.
    assert_eq!(limits.copy_row_pitch_align_bytes, 1);
    // The step of the rows of a reading, as the recording computes it from the public limits:
    // the least common multiple of the step of the slices of the upload ring and of the step of
    // the rows of a copy of texels, each one at least.
    let row = texel.next_multiple_of(t3dd_math::integer::steps_multiple(
        limits.upload_align_bytes.max(1),
        limits.copy_row_pitch_align_bytes.max(1),
    ));
    let ring = card
        .device
        .create_readback_ring(SLOTS as u32, row + texel)
        .unwrap_or_else(|error| panic!("a ring of reading back: {error:?}"));
    served_until(
        || card.device.serve_objects(),
        "the ring becomes resident",
        || ring.is_ready(&card.device),
    );
    let clear = card.render(&[ColorAttachment {
        target: TextureRegion::corner(texture),
        load: LoadAction::Clear(FIRST.0),
        store: StoreAction::Store,
    }]);
    let mut tickets = Vec::with_capacity(SLOTS);
    let reads = copies_tape(
        &card.device,
        QueueRole::Main,
        PassRegion::without(),
        |pass| {
            pass.cuts(&[AFTER_COLOUR]);
            for _ in 0..SLOTS {
                let ticket = pass
                    .read_back(
                        &ring,
                        ReadSource::Texture {
                            from: TextureRegion::corner(texture),
                            extent: [1, 1],
                            format,
                        },
                    )
                    .unwrap_or_else(|error| panic!("a read back: {error:?}"));
                tickets.push(ticket);
            }
        },
    );
    card.run(&[&clear, &reads]);
    for (slot, ticket) in tickets.into_iter().enumerate() {
        let (outcome, read) = read_ticket(&card.device, &ring, ticket);
        assert_eq!(outcome, ReadOutcome::Ready, "the case {slot}");
        assert_eq!(read.get(..4), Some(&FIRST.1[..]), "the case {slot}");
    }
}

/// A pass that clears a target already cleared, then names `refused`, which refuses the whole
/// pass: the target keeps its first clear.
fn a_refused_pass_clears_nothing(refused_format: TextureFormat, refused_usage: TextureUsage) {
    let Some(mut card) = Card::open() else {
        return;
    };
    let cleared = card.texture(
        TextureFormat::Rgba8Unorm,
        TextureUsage::RENDER_TARGET.with(TextureUsage::COPY_SOURCE),
    );
    let refused = card.texture(refused_format, refused_usage);
    card.settle();
    let first = card.render(&[ColorAttachment {
        target: TextureRegion::corner(cleared),
        load: LoadAction::Clear(FIRST.0),
        store: StoreAction::Store,
    }]);
    let second = card.render(&[
        ColorAttachment {
            target: TextureRegion::corner(cleared),
            load: LoadAction::Clear(SECOND),
            store: StoreAction::Store,
        },
        ColorAttachment {
            target: TextureRegion::corner(refused),
            load: LoadAction::Clear(SECOND),
            store: StoreAction::Store,
        },
    ]);
    let (reads, ticket) = card.read_texture(AFTER_COLOUR, None, cleared, TextureFormat::Rgba8Unorm);
    card.run(&[&first, &second, &reads]);
    let (outcome, read) = card.read(ticket);
    assert_eq!(outcome, ReadOutcome::Ready);
    assert!(
        all_texels(&read, FIRST.1, 0),
        "the first clear stays: {read:?}"
    );
}

/// `a_pass_past_the_colour_targets_clears_nothing` (P40; `docs/specs/P2-fenetre-carte-graphique-et-affichage/010-carte-graphique/001-gpu-sommaire-et-validation.md` line
/// 4): a pass of nine colour attachments, the first eight valid, is a fault, and none of them is
/// cleared, read back. Fault posed: the bound taken away, the first eight cleared, the test
/// fails.
#[test]
fn a_pass_past_the_colour_targets_clears_nothing() {
    let Some(mut card) = Card::open() else {
        return;
    };
    let usage = TextureUsage::RENDER_TARGET.with(TextureUsage::COPY_SOURCE);
    let targets: Vec<TextureId> = (0..=bridge::APPLE_COLOR_TARGETS_PER_PASS)
        .map(|_| card.texture(TextureFormat::Rgba8Unorm, usage))
        .collect();
    card.settle();
    let attachment = |texture: &TextureId, colour: [f32; 4]| ColorAttachment {
        target: TextureRegion::corner(*texture),
        load: LoadAction::Clear(colour),
        store: StoreAction::Store,
    };
    let first = card.render(&[attachment(&targets[0], FIRST.0)]);
    let nine: Vec<ColorAttachment> = targets
        .iter()
        .map(|texture| attachment(texture, SECOND))
        .collect();
    let past = card.render(&nine);
    let metal = metal(&card.device);
    let report = metal.encode_report(
        &[&past],
        &card.device.handles(),
        card.device.queues().native(QueueRole::Main),
    );
    assert!(
        matches!(report.first_skip, Some(GpuError::OutOfBounds { .. })),
        "{report:?}"
    );
    let (reads, ticket) =
        card.read_texture(AFTER_COLOUR, None, targets[0], TextureFormat::Rgba8Unorm);
    card.run(&[&first, &past, &reads]);
    let (outcome, read) = card.read(ticket);
    assert_eq!(outcome, ReadOutcome::Ready);
    assert!(
        all_texels(&read, FIRST.1, 0),
        "nothing is cleared: {read:?}"
    );
}

/// `a_row_step_past_the_largest_side_is_a_fault_before_a_blocked_path` (P53; `docs/specs/P2-fenetre-carte-graphique-et-affichage/010-carte-graphique/001-gpu-sommaire-et-validation.md`
/// `docs/specs/P2-fenetre-carte-graphique-et-affichage/010-carte-graphique/001-gpu-sommaire-et-validation.md` line 5): a copy of rows into a texture of depth, a path blocked, whose step is a
/// texel past a row of the largest side, is a fault `gpu.out_of_bounds`, not the path blocked.
/// Fault posed: the check taken away, or the limit left at the widest number, the copy says
/// `gpu.path_blocked`, the test fails.
#[test]
fn a_row_step_past_the_largest_side_is_a_fault_before_a_blocked_path() {
    let Some(mut card) = Card::open() else {
        return;
    };
    let side = card
        .device
        .capabilities()
        .profile()
        .limits
        .max_texture_2d_side;
    assert!(side < u32::MAX, "the largest side is read: {side}");
    let texel = TextureFormat::Depth32Float.texel_bytes();
    let usage = TextureUsage::RENDER_TARGET.with(TextureUsage::COPY_DESTINATION);
    let depth = card.texture(TextureFormat::Depth32Float, usage);
    let step = t3dd_base::saturated_u32_of((u64::from(side) + 1) * texel);
    let bytes = u64::from(step) * u64::from(EXTENT[1]);
    let desc = buffer_desc(bytes, MemoryKind::Device, BufferUsage::COPY_SOURCE);
    let rows = card
        .device
        .create_buffer(&desc, None)
        .unwrap_or_else(|error| panic!("a buffer: {error:?}"));
    card.buffers.push(rows);
    card.settle();
    let copy = TextureCopy::BufferToTexture {
        from: BufferTexels {
            range: BufferRange {
                buffer: BufferRef::Buffer(rows),
                offset: 0,
                bytes,
            },
            row_bytes: step,
        },
        to: TextureRegion::corner(depth),
        extent: EXTENT,
    };
    let report = card.encode_alone(|pass| pass.copy_texture(&copy));
    assert!(
        report.skipped[SkipReason::Faulty.rank()] == 1
            && matches!(report.first_skip, Some(GpuError::OutOfBounds { .. })),
        "{report:?}"
    );
}

/// `the_copies_of_a_depth_texture_are_blocked_under_metal` (`docs/specs/P2-fenetre-carte-graphique-et-affichage/010-carte-graphique/001-gpu-sommaire-et-validation.md`
/// line 6): on the card, `depth_texture_copy` and `depth_texture_read` are blocked, not carried,
/// until `metal-L2`. Fault posed: a lack taken out of `links_of`, its state taken, the test fails.
#[test]
fn the_copies_of_a_depth_texture_are_blocked_under_metal() {
    let Some(device) = open(&DeviceOptions::default()) else {
        return;
    };
    for technique in [Technique::DepthTextureCopy, Technique::DepthTextureRead] {
        assert_eq!(
            device.capabilities().path(technique),
            PathState::Blocked(BlockReason::NotCarried),
            "{}",
            technique.name()
        );
    }
}

#[test]
fn a_render_pass_refused_clears_nothing() {
    // Its second attachment is not a target.
    a_refused_pass_clears_nothing(TextureFormat::Rgba8Unorm, TextureUsage::COPY_SOURCE);
}

#[test]
fn a_colour_attachment_of_a_depth_format_clears_nothing() {
    // Its second attachment is a target, of a format no colour is written to.
    a_refused_pass_clears_nothing(TextureFormat::Depth32Float, TextureUsage::RENDER_TARGET);
}

#[test]
fn a_copy_into_a_texture_reads_only_its_declared_rows() {
    let Some(mut card) = Card::open() else {
        return;
    };
    let texture = card.texture(
        TextureFormat::Rgba8Unorm,
        TextureUsage::RENDER_TARGET
            .with(TextureUsage::COPY_SOURCE)
            .with(TextureUsage::COPY_DESTINATION),
    );
    let rows = card.buffer(BufferUsage::COPY_SOURCE);
    card.settle();
    let first = card.render(&[ColorAttachment {
        target: TextureRegion::corner(texture),
        load: LoadAction::Clear(FIRST.0),
        store: StoreAction::Store,
    }]);
    // One byte short of its last row: the buffer holds it, the range declared does not.
    let tight = u64::from(EXTENT[1]) * u64::from(ROW_BYTES);
    let copy = TextureCopy::BufferToTexture {
        from: BufferTexels {
            range: BufferRange {
                buffer: BufferRef::Buffer(rows),
                offset: 0,
                bytes: tight - 1,
            },
            row_bytes: ROW_BYTES,
        },
        to: TextureRegion::corner(texture),
        extent: EXTENT,
    };
    let (reads, ticket) = card.read_texture(
        AFTER_COLOUR,
        Some(&copy),
        texture,
        TextureFormat::Rgba8Unorm,
    );
    card.run(&[&first, &reads]);
    let (outcome, read) = card.read(ticket);
    assert_eq!(outcome, ReadOutcome::Ready);
    assert!(
        all_texels(&read, FIRST.1, 0),
        "the copy is skipped: {read:?}"
    );
}

#[test]
fn a_copy_into_a_part_of_a_texture_checks_its_rows_first() {
    let Some(mut card) = Card::open() else {
        return;
    };
    let texture = card.texture(TextureFormat::Rgba8Unorm, TextureUsage::COPY_DESTINATION);
    let unwritable = card.texture(TextureFormat::Rgba8Unorm, TextureUsage::COPY_SOURCE);
    let mut shared = texture_desc(TextureFormat::Rgba8Unorm, TextureUsage::COPY_DESTINATION);
    shared.kind = MemoryKind::Upload;
    let uploaded = card
        .device
        .create_texture(&shared, None)
        .unwrap_or_else(|error| panic!("a texture in upload memory: {error:?}"));
    card.textures.push(uploaded);
    let rows = card.buffer(BufferUsage::COPY_SOURCE);
    let unreadable = card.buffer(BufferUsage::COPY_DESTINATION);
    card.settle();
    // A part of a texture, which the boundary does not copy yet: everything the layer checks
    // first is a fault, not a path blocked.
    let part = [EXTENT[0] / 2, EXTENT[1] / 2];
    let row = u64::from(part[0]) * TextureFormat::Rgba8Unorm.texel_bytes();
    let needed = u64::from(part[1] - 1) * u64::from(ROW_BYTES) + row;
    let skip_of = |buffer: BufferId, offset: u64, bytes: u64, row_bytes: u32, into: TextureId| {
        let copy = TextureCopy::BufferToTexture {
            from: BufferTexels {
                range: BufferRange {
                    buffer: BufferRef::Buffer(buffer),
                    offset,
                    bytes,
                },
                row_bytes,
            },
            to: TextureRegion::corner(into),
            extent: part,
        };
        let report = card.encode_alone(|pass| pass.copy_texture(&copy));
        assert_eq!(report.skipped[SkipReason::Faulty.rank()], 1, "{report:?}");
        report.first_skip
    };
    // A range one byte short of its last row.
    let short = skip_of(rows, 0, needed - 1, ROW_BYTES, texture);
    assert!(
        matches!(short, Some(GpuError::OutOfBounds { .. })),
        "{short:?}"
    );
    // A range long enough that ends past its buffer.
    let past = skip_of(rows, BUFFER_BYTES - needed + 1, needed, ROW_BYTES, texture);
    assert!(
        matches!(past, Some(GpuError::OutOfBounds { .. })),
        "{past:?}"
    );
    // Rows that start or step off a texel, inside their buffer: outside, as the boundary has it.
    let off_texel = skip_of(rows, 1, needed, ROW_BYTES, texture);
    assert!(
        matches!(off_texel, Some(GpuError::OutOfBounds { .. })),
        "{off_texel:?}"
    );
    let pitch = ROW_BYTES + 1;
    let stepped = u64::from(part[1] - 1) * u64::from(pitch) + row;
    let off_step = skip_of(rows, 0, stepped, pitch, texture);
    assert!(
        matches!(off_step, Some(GpuError::OutOfBounds { .. })),
        "{off_step:?}"
    );
    // A buffer a copy may not read, a texture a copy may not write, a texture in upload memory.
    for (buffer, into) in [(unreadable, texture), (rows, unwritable), (rows, uploaded)] {
        let refused = skip_of(buffer, 0, needed, ROW_BYTES, into);
        assert!(
            matches!(refused, Some(GpuError::UsageMismatch { .. })),
            "{refused:?}"
        );
    }
}

/// `a_copy_of_rows_into_a_depth_texture_is_a_blocked_path` (`docs/specs/P2-fenetre-carte-graphique-et-affichage/010-carte-graphique/001-gpu-sommaire-et-validation.md`
/// line 6, `docs/specs/P2-fenetre-carte-graphique-et-affichage/010-carte-graphique/001-gpu-sommaire-et-validation.md` line 6): a copy of rows into a texture of depth is a path blocked named
/// `depth_texture_copy`; a copy out of one, into a buffer, a slot or another texture of depth, a
/// path blocked named `depth_texture_read`; each only once its faults are checked: the same copy
/// without its use is a fault. Fault posed: the depth refused by `copy_uses`, the first copy
/// returns a fault, the test fails.
#[test]
fn a_copy_of_rows_into_a_depth_texture_is_a_blocked_path() {
    let Some(mut card) = Card::open() else {
        return;
    };
    // A texture of depth is made as a target, as the boundary takes it.
    let target = TextureUsage::RENDER_TARGET;
    let both = target
        .with(TextureUsage::COPY_DESTINATION)
        .with(TextureUsage::COPY_SOURCE);
    let depth = card.texture(TextureFormat::Depth32Float, both);
    let other = card.texture(TextureFormat::Depth32Float, both);
    let unwritable = card.texture(
        TextureFormat::Depth32Float,
        target.with(TextureUsage::COPY_SOURCE),
    );
    let unreadable = card.texture(
        TextureFormat::Depth32Float,
        target.with(TextureUsage::COPY_DESTINATION),
    );
    let rows = card.buffer(BufferUsage::COPY_SOURCE.with(BufferUsage::COPY_DESTINATION));
    card.settle();
    let texels = BufferTexels {
        range: BufferRange {
            buffer: BufferRef::Buffer(rows),
            offset: 0,
            bytes: u64::from(EXTENT[1]) * u64::from(ROW_BYTES),
        },
        row_bytes: ROW_BYTES,
    };
    let copy = |copy: TextureCopy| card.encode_alone(|pass| pass.copy_texture(&copy));
    let copy_into = |into: TextureId| {
        copy(TextureCopy::BufferToTexture {
            from: texels,
            to: TextureRegion::corner(into),
            extent: EXTENT,
        })
    };
    let copy_out = |from: TextureId| {
        copy(TextureCopy::TextureToBuffer {
            from: TextureRegion::corner(from),
            to: texels,
            extent: EXTENT,
        })
    };
    let copy_between = |from: TextureId| {
        copy(TextureCopy::TextureToTexture {
            from: TextureRegion::corner(from),
            to: TextureRegion::corner(other),
            extent: EXTENT,
        })
    };
    let read_of = |from: TextureId| {
        let mut ticket = None;
        let report = card.encode_alone(|pass| {
            ticket = pass
                .read_back(
                    &card.ring,
                    ReadSource::Texture {
                        from: TextureRegion::corner(from),
                        extent: EXTENT,
                        format: TextureFormat::Depth32Float,
                    },
                )
                .ok();
        });
        // The slot was never written: given up, free for the next read.
        let ticket = ticket.unwrap_or_else(|| panic!("a read of a texture of depth is recorded"));
        assert_eq!(card.ring.abandon(&card.device, ticket), Ok(()));
        report
    };
    let blocked = |report: &EncodeReport, named: &str| {
        report.skipped[SkipReason::PathBlocked.rank()] == 1
            && matches!(
                report.first_skip,
                Some(GpuError::PathBlocked { capability, .. }) if capability == named
            )
    };
    let faulty = |report: &EncodeReport| {
        report.skipped[SkipReason::Faulty.rank()] == 1
            && matches!(report.first_skip, Some(GpuError::UsageMismatch { .. }))
    };
    // Every fault checked first: a path blocked only once the copy is right.
    let rows_in = copy_into(depth);
    assert!(blocked(&rows_in, "depth_texture_copy"), "{rows_in:?}");
    let not_written = copy_into(unwritable);
    assert!(faulty(&not_written), "{not_written:?}");
    for (made, refused) in [
        (read_of(depth), read_of(unreadable)),
        (copy_out(depth), copy_out(unreadable)),
        (copy_between(depth), copy_between(unreadable)),
    ] {
        assert!(blocked(&made, "depth_texture_read"), "{made:?}");
        assert!(faulty(&refused), "{refused:?}");
    }
}

/// A read of a texture with several faults says the first in the order of the reference: its
/// region, its use `copy_source`, its format. Fault posed: the format checked first, and the test
/// falls. The two checks of the encoding that come after (the step of the rows, the case of the
/// ring) are out of reach of a tape recorded: the recording computes the step and checks the
/// case (`docs/specs/P2-fenetre-carte-graphique-et-affichage/010-carte-graphique/001-gpu-sommaire-et-validation.md` line 9 (d)); the encoding keeps them as a defense.
#[test]
fn a_read_of_a_texture_says_its_faults_in_the_order_of_the_reference() {
    let Some(mut card) = Card::open() else {
        return;
    };
    let unreadable = card.texture(TextureFormat::Rgba8Unorm, TextureUsage::RENDER_TARGET);
    let readable = card.texture(
        TextureFormat::Rgba8Unorm,
        TextureUsage::RENDER_TARGET.with(TextureUsage::COPY_SOURCE),
    );
    card.settle();
    // Each read declares a format of the same texel that is not its texture's.
    let first_fault = |from: TextureId, extent: [u32; 2]| {
        let mut ticket = None;
        let report = card.encode_alone(|pass| {
            ticket = pass
                .read_back(
                    &card.ring,
                    ReadSource::Texture {
                        from: TextureRegion::corner(from),
                        extent,
                        format: TextureFormat::Bgra8Unorm,
                    },
                )
                .ok();
        });
        // The slot was never written: given up, free for the next read.
        let ticket = ticket.unwrap_or_else(|| panic!("a read of a texture is recorded"));
        assert_eq!(card.ring.abandon(&card.device, ticket), Ok(()));
        assert_eq!(report.skipped[SkipReason::Faulty.rank()], 1, "{report:?}");
        report.first_skip
    };
    let past = [EXTENT[0] + 1, EXTENT[1]];
    let outside = first_fault(unreadable, past);
    assert!(
        matches!(outside, Some(GpuError::OutOfBounds { .. })),
        "the region first: {outside:?}"
    );
    let unused = first_fault(unreadable, EXTENT);
    assert_eq!(
        unused,
        Some(COPY_WITHOUT_SOURCE_USE),
        "the use before the format, as the reference says it"
    );
    let other = first_fault(readable, EXTENT);
    assert!(
        matches!(other, Some(GpuError::InvalidDescription { .. })),
        "the format: {other:?}"
    );
}

/// A handle of a buffer read where its command names a texture, and a handle of a texture read
/// where it names a buffer, are each skipped at fault by the refusal of the reference, a range or
/// a place outside its resource (`OUTSIDE_ITS_RESOURCE`); each read as its command names it
/// holds. Fault seen failing: a misuse of the layer in its own words (`gpu.usage_mismatch`), as
/// Metal answered before `docs/specs/P2-fenetre-carte-graphique-et-affichage/010-carte-graphique/001-gpu-sommaire-et-validation.md` line 2 bis.
#[test]
fn a_handle_of_another_sort_is_refused_as_on_the_reference() {
    let Some(mut card) = Card::open() else {
        return;
    };
    let buffer = card.buffer(BufferUsage::COPY_SOURCE);
    let texture = card.texture(TextureFormat::Rgba8Unorm, TextureUsage::COPY_SOURCE);
    card.settle();
    let word = |kind, raw: t3dd_base::RawHandle| HandleWord {
        kind,
        index: raw.index(),
        generation: raw.generation().get(),
    };
    let of_buffer = word(HandleKind::Buffer, buffer.raw());
    let of_texture = word(HandleKind::Texture, texture.raw());
    let metal = metal(&card.device);
    let handles = card.device.handles();
    assert_eq!(
        metal.other_sort_refusals(&handles, of_buffer, of_texture),
        [Some(SKIPPED_OUTSIDE_ITS_RESOURCE); 2],
        "a buffer where a texture is named, then a texture where a buffer is named"
    );
    assert_eq!(
        metal.other_sort_refusals(&handles, of_texture, of_buffer),
        [None; 2],
        "each handle read as its command names it"
    );
}

/// A read back of a buffer without `COPY_SOURCE` is skipped at fault by the refusal of the
/// reference, checked before the boundary; the same read of a buffer that may be copied from is
/// encoded. Fault seen failing: the read handed to the boundary unchecked, which skipped it too
/// but said its fault in its own words, after the case was taken, not in the order of the
/// reference.
#[test]
fn a_read_of_a_buffer_without_copy_source_is_skipped_as_on_the_reference() {
    let Some(mut card) = Card::open() else {
        return;
    };
    let unreadable = card.buffer(BufferUsage::COPY_DESTINATION);
    let readable = card.buffer(BufferUsage::COPY_SOURCE.with(BufferUsage::COPY_DESTINATION));
    card.settle();
    let read = |buffer: BufferId| {
        let mut ticket = None;
        let report = card.encode_alone(|pass| {
            ticket = pass
                .read_back(
                    &card.ring,
                    ReadSource::Buffer(BufferRange {
                        buffer: BufferRef::Buffer(buffer),
                        offset: 0,
                        bytes: BUFFER_BYTES,
                    }),
                )
                .ok();
        });
        let ticket = ticket.unwrap_or_else(|| panic!("a read of a buffer is recorded"));
        assert_eq!(card.ring.abandon(&card.device, ticket), Ok(()));
        report
    };
    let refused = read(unreadable);
    assert_eq!(refused.skipped[SkipReason::Faulty.rank()], 1, "{refused:?}");
    assert_eq!(refused.first_skip, Some(COPY_WITHOUT_SOURCE_USE));
    let encoded = read(readable);
    assert_eq!(encoded.first_skip, None, "{encoded:?}");
    assert_eq!(encoded.commands, 1, "{encoded:?}");
}

/// `a_skipped_read_leaves_a_case_its_old_writer_holds_unmarked` (spec
/// `331-carte-graphique-metal-dessin-et-calcul` point 10), as the reference marks it: a ring of one
/// case; a read encoded into a batch not yet thrown away, then given up, its case back to the layer
/// while its writer still holds it at the boundary; the next read of that case, skipped by its own
/// checks, encoded meanwhile. Once the old writer lets the case go, its ticket waits for the end of
/// its tape, as on the reference, and reads `Unwritten` only then. Fault seen failing: the mark set
/// whatever holds the case, the ticket read `Unwritten` at once.
#[test]
fn a_skipped_read_leaves_a_case_its_old_writer_holds_unmarked() {
    // One batch of the background more, open with the first, and its places on each queue.
    let mut options = DeviceOptions::default();
    let pools = &mut options.tapes.pools;
    pools.background = pools.background.saturating_add(1);
    pools.max_per_queue = pools.max_per_queue.saturating_add(pools.max_growth_factor);
    let Some(mut card) = Card::with(&options) else {
        return;
    };
    let unreadable = card.buffer(BufferUsage::COPY_DESTINATION);
    let readable = card.buffer(BufferUsage::COPY_SOURCE.with(BufferUsage::COPY_DESTINATION));
    card.settle();
    let ring = card
        .device
        .create_readback_ring(1, READ_SLOT_BYTES)
        .unwrap_or_else(|error| panic!("a ring of one case: {error:?}"));
    served_until(
        || card.device.serve_objects(),
        "the ring becomes ready",
        || ring.is_ready(&card.device),
    );
    let read_tape = |buffer: BufferId| {
        let mut ticket = None;
        let tape = copies_tape(
            &card.device,
            QueueRole::Main,
            PassRegion::without(),
            |pass| {
                ticket = pass
                    .read_back(
                        &ring,
                        ReadSource::Buffer(BufferRange {
                            buffer: BufferRef::Buffer(buffer),
                            offset: 0,
                            bytes: BUFFER_BYTES,
                        }),
                    )
                    .ok();
            },
        );
        (
            tape,
            ticket.unwrap_or_else(|| panic!("a read back is recorded")),
        )
    };
    let (first, given_up) = read_tape(readable);
    let metal = metal(&card.device);
    let handles = card.device.handles();
    let queue = card.device.queues().native(QueueRole::Main);
    let mut skipped = None;
    let held = metal.encode_report_holding(&[&first], &handles, queue, || {
        assert_eq!(ring.abandon(&card.device, given_up), Ok(()));
        let (second, ticket) = read_tape(unreadable);
        let report = metal.encode_report(&[&second], &handles, queue);
        skipped = Some((second, ticket, report));
    });
    assert_eq!(held.commands, 1, "{held:?}");
    let Some((second, ticket, report)) = skipped else {
        panic!("the second read is encoded while the first batch holds the case");
    };
    assert_eq!(
        report.first_skip,
        Some(COPY_WITHOUT_SOURCE_USE),
        "{report:?}"
    );
    // Not marked: the ticket waits for the end of its tape, then reads as never written.
    let Ok(ReadOutcome::NotYet(ticket)) = ring.try_take(&card.device, ticket, &mut |_| {}) else {
        panic!("a case without a mark waits for the end of its tape");
    };
    drop(second);
    assert_eq!(
        ring.try_take(&card.device, ticket, &mut |_| {}),
        Ok(ReadOutcome::Unwritten)
    );
}

/// A copy between buffers is checked before the boundary, by the checks of the reference and in
/// its order: the range read inside its buffer, the range written inside its buffer, the use of
/// the source, the use of the destination, the two ranges apart in one buffer; each refused by
/// the refusal of the reference, a copy that holds encoded. Fault seen failing: the copy handed
/// to the boundary unchecked, its faults said in the boundary's own words.
#[test]
fn a_copy_between_buffers_is_refused_as_on_the_reference() {
    let Some(mut card) = Card::open() else {
        return;
    };
    let both = BufferUsage::COPY_SOURCE.with(BufferUsage::COPY_DESTINATION);
    let unreadable = card.buffer(BufferUsage::COPY_DESTINATION);
    let unwritable = card.buffer(BufferUsage::COPY_SOURCE);
    let either = card.buffer(both);
    let other = card.buffer(both);
    card.settle();
    let half = BUFFER_BYTES / 2;
    let copy = |from: BufferId, offset: u64, bytes: u64, (to, to_offset): (BufferId, u64)| {
        card.encode_alone(|pass| {
            pass.copy_buffer(&BufferCopy {
                from: BufferRange {
                    buffer: BufferRef::Buffer(from),
                    offset,
                    bytes,
                },
                to,
                to_offset,
            });
        })
    };
    let refusals = [
        // The range read first, before any use.
        (
            copy(unreadable, half, BUFFER_BYTES, (unwritable, 0)),
            OUTSIDE_ITS_RESOURCE,
        ),
        // The range written, before any use.
        (
            copy(unreadable, 0, half, (unwritable, half + 1)),
            OUTSIDE_ITS_RESOURCE,
        ),
        // The source, before the destination.
        (
            copy(unreadable, 0, half, (unwritable, 0)),
            COPY_WITHOUT_SOURCE_USE,
        ),
        (
            copy(either, 0, half, (unwritable, 0)),
            COPY_WITHOUT_DESTINATION_USE,
        ),
        (copy(either, 0, half, (either, half / 2)), COPY_OVERLAPPING),
    ];
    for (at, (report, refusal)) in refusals.iter().enumerate() {
        assert_eq!(
            report.skipped[SkipReason::Faulty.rank()],
            1,
            "{at}: {report:?}"
        );
        assert_eq!(report.first_skip, Some(*refusal), "{at}");
    }
    for apart in [
        copy(either, 0, half, (either, half)),
        copy(either, 0, half, (other, half)),
    ] {
        assert_eq!(apart.first_skip, None, "{apart:?}");
        assert_eq!(apart.commands, 1, "{apart:?}");
    }
}

#[test]
fn rings_let_go_keep_their_rank_until_their_buffer_is_given_back() {
    let Some(device) = open(&DeviceOptions::default()) else {
        return;
    };
    let metal = metal(&device);
    let mut released = 0_usize;
    for _ in 0..2 {
        let mut made = Vec::new();
        while let Ok(ring) = metal.create_readback_ring(1, READ_SLOT_BYTES) {
            made.push(ring);
        }
        for ring in made {
            assert_eq!(metal.release_readback_ring(ring), Ok(()));
            released += 1;
        }
        // Every ring let go waits for its buffer to be given back: none is lost.
        assert_eq!(metal.rings.pending(), released);
    }
    assert!(released > 0, "a ring is made");
    // Their buffers given back by the service points, their ranks are free again.
    served_until(
        || metal.service(),
        "the buffers are given back",
        || metal.rings.pending() == 0,
    );
    assert!(metal.create_readback_ring(1, READ_SLOT_BYTES).is_ok());
}

/// A slot of a buffer of `bytes` made on `metal` for `usage`, of its own allocation.
fn native_buffer(metal: &MetalDevice, bytes: u64, usage: BufferUsage) -> NativeSlot {
    let desc = buffer_desc(bytes, MemoryKind::Device, usage);
    metal
        .create(&CreateRequest::Buffer {
            desc: &desc,
            at: None,
            upload_ring: false,
        })
        .unwrap_or_else(|error| panic!("a buffer: {error:?}"))
}

#[test]
fn the_upload_ring_switches_only_without_a_live_slice() {
    let Some(device) = open(&DeviceOptions::default()) else {
        return;
    };
    let metal = metal(&device);
    let regions = u64::try_from(metal.upload_regions.get()).unwrap_or(u64::MAX);
    let desc = buffer_desc(
        regions * READ_SLOT_BYTES,
        MemoryKind::Upload,
        BufferUsage::COPY_SOURCE,
    );
    let new_ring = metal
        .create(&CreateRequest::Buffer {
            desc: &desc,
            at: None,
            upload_ring: true,
        })
        .unwrap_or_else(|error| panic!("an upload ring: {error:?}"));
    assert_eq!(metal.open_upload_region(0, None), Ok(RegionOutcome::Opened));
    let (alive, done) = (Barrier::new(2), Barrier::new(2));
    let under_the_slice = std::thread::scope(|scope| {
        let writer = scope.spawn(|| {
            metal.upload_write(0, 16, &mut |_| {
                alive.wait();
                done.wait();
            })
        });
        alive.wait();
        let switched = metal.switch_upload_ring(new_ring);
        done.wait();
        assert!(writer.join().is_ok_and(|written| written.is_ok()));
        switched
    });
    // Nothing changed under the live slice.
    assert_eq!(under_the_slice, Ok(RegionOutcome::NotYet));
    assert!(metal.upload_taken(0).is_ok_and(|taken| taken >= 16));
    // The slice ended: the ring changes, its regions closed and never submitted.
    assert_eq!(
        metal.switch_upload_ring(new_ring),
        Ok(RegionOutcome::Opened)
    );
    assert_eq!(metal.upload_taken(0), Ok(0));
    // A region closed is not a region full.
    assert!(matches!(
        metal.upload_write(0, 1, &mut |_| {}),
        Err(GpuError::UsageMismatch { .. })
    ));
    assert_eq!(metal.open_upload_region(0, None), Ok(RegionOutcome::Opened));
    assert!(metal.upload_write(0, 1, &mut |_| {}).is_ok());
}

/// A ring switched out is retired and never opens again: a switch back to it is refused by
/// `gpu.usage_mismatch`, nothing changed, and the ring in use still gives its slices, as the
/// reference refuses it. Fault seen failing: the retired ring switched to, every region of it
/// refused from then on.
#[test]
fn a_switch_back_to_a_retired_ring_is_refused() {
    let Some(device) = open(&DeviceOptions::default()) else {
        return;
    };
    let metal = metal(&device);
    let regions = u64::try_from(metal.upload_regions.get()).unwrap_or(u64::MAX);
    let desc = buffer_desc(
        regions * READ_SLOT_BYTES,
        MemoryKind::Upload,
        BufferUsage::COPY_SOURCE,
    );
    let make = || {
        metal
            .create(&CreateRequest::Buffer {
                desc: &desc,
                at: None,
                upload_ring: true,
            })
            .unwrap_or_else(|error| panic!("an upload ring: {error:?}"))
    };
    let (first, second) = (make(), make());
    assert_eq!(metal.switch_upload_ring(first), Ok(RegionOutcome::Opened));
    assert_eq!(metal.switch_upload_ring(second), Ok(RegionOutcome::Opened));
    assert!(
        matches!(
            metal.switch_upload_ring(first),
            Err(GpuError::UsageMismatch { .. })
        ),
        "a ring retired is never switched to"
    );
    assert_eq!(metal.open_upload_region(0, None), Ok(RegionOutcome::Opened));
    assert!(metal.upload_write(0, 1, &mut |_| {}).is_ok());
}

/// `a_heap_footprint_is_what_metal_makes` (`docs/specs/P2-fenetre-carte-graphique-et-affichage/010-carte-graphique/001-gpu-sommaire-et-validation.md` line 8 (d), amendment
/// 25 line 1), through the layer: for heaps of one byte, a page less one, a page more one and
/// 64 MiB more one, the footprint is the bytes Metal made, the budget takes them and gets them back
/// at the release, and no heap is made past its footprint. Fault seen failing: the footprint
/// without its rounding.
#[test]
fn a_heap_footprint_is_what_metal_makes() {
    let Some(device) = open(&DeviceOptions::default()) else {
        return;
    };
    let metal = metal(&device);
    let page = metal.bridge().heap_round_bytes();
    for bytes in [1, page - 1, page + 1, (64 << 20) + 1] {
        let desc = heap_desc(bytes);
        let footprint = metal
            .footprint(ResourceDesc::Heap(&desc))
            .unwrap_or_else(|error| panic!("the footprint of a heap: {error:?}"));
        let before = device.memory_status().taken_bytes;
        let heap = device
            .create_heap(&desc)
            .unwrap_or_else(|error| panic!("a heap of {bytes} bytes: {error:?}"));
        let made = device
            .resource(DeviceObject::Heap(heap))
            .and_then(|entry| entry.taken_bytes);
        assert_eq!(made, Some(footprint.bytes), "{bytes} bytes asked");
        assert_eq!(device.memory_status().taken_bytes, before + footprint.bytes);
        assert_eq!(device.destroy(DeviceObject::Heap(heap)), Ok(()));
        served_until(
            || device.serve_objects(),
            "the heap is given back",
            || device.resource(DeviceObject::Heap(heap)).is_none(),
        );
        assert_eq!(device.memory_status().taken_bytes, before, "given back");
    }
    assert_eq!(device.memory_report().heaps_past_footprint, 0);
}

/// The description of a heap of `bytes`.
fn heap_desc(bytes: u64) -> HeapDesc {
    HeapDesc {
        bytes,
        kind: MemoryKind::Device,
        account: account(),
        name: name(),
    }
}

/// `a_heap_creation_sleeps_while_the_service_point_is_held` (`docs/specs/P2-fenetre-carte-graphique-et-affichage/010-carte-graphique/001-gpu-sommaire-et-validation.md`
/// line 7): a thread holds the service point for 200 ms, another makes a heap: the heap is made
/// at most two slices after the point comes back, and the time a loaded machine takes to run a
/// thread woken; the wait turns at most once per slice of the time it really waited, and twice
/// more. Fault posed: the wait that yields instead of sleeping, thousands of turns, the test
/// fails.
#[test]
fn a_heap_creation_sleeps_while_the_service_point_is_held() {
    const HELD: Duration = Duration::from_millis(200);
    /// The time a machine under the load of the whole suite may take to run a thread woken, past
    /// the slices of its wait: a wait that slept through the point given back (the whole of
    /// `HELD` again, or more) still shows.
    const WAKE_SLACK: Duration = Duration::from_millis(50);
    let Some(device) = open(&DeviceOptions::default()) else {
        return;
    };
    let metal = metal(&device);
    let desc = heap_desc(BUFFER_BYTES * 256);
    let slice = Duration::from_micros(metal.watch.slice_us());
    let held = metal.hold_service_point();
    assert!(held.point.is_some(), "the test holds the service point");
    let (made, given_back) = std::thread::scope(|scope| {
        let maker = scope.spawn(|| {
            crate::memory::SERVICE_WAIT_TURNS.with(|turns| turns.set(0));
            let started = Instant::now();
            let made = metal.create(&CreateRequest::Heap(&desc));
            let turns = crate::memory::SERVICE_WAIT_TURNS.with(core::cell::Cell::get);
            (made, started, Instant::now(), turns)
        });
        std::thread::sleep(HELD);
        let given_back = Instant::now();
        drop(held);
        (maker.join(), given_back)
    });
    let Ok((made, started, at, turns)) = made else {
        panic!("the maker ends");
    };
    assert!(made.is_ok(), "the heap is made: {made:?}");
    let late = at.checked_duration_since(given_back);
    assert!(
        late.is_some_and(|late| late <= slice * 2 + WAKE_SLACK),
        "made within two slices of the point given back: {late:?}"
    );
    // Counted on the time the maker really waited: a machine that runs it late makes it turn
    // fewer times, never more.
    let waited = at.saturating_duration_since(started);
    let most = t3dd_base::saturated_u32_of_u128(waited.as_micros() / slice.as_micros().max(1))
        .saturating_add(2);
    assert!(
        turns <= most,
        "the wait turns {turns} times in {waited:?}, at most {most}"
    );
}

/// `a_heap_dropped_before_its_residency_comes_back` (`docs/specs/P2-fenetre-carte-graphique-et-affichage/010-carte-graphique/001-gpu-sommaire-et-validation.md` line 1):
/// a panic between the making of a heap and its residency gives the heap back to its device at
/// once, its count of heaps with it: every heap of `gpu.objects.max_heaps` is made after. Fault
/// posed: the guard taken away, the heap counted for ever, the last creation refused by
/// `gpu.table_full`, the test fails.
#[test]
fn a_heap_dropped_before_its_residency_comes_back() {
    const HEAPS: u32 = 64;
    let mut options = DeviceOptions::default();
    options.objects.objects.max_heaps = Some(HEAPS);
    let Some(device) = open(&options) else {
        return;
    };
    let metal = metal(&device);
    let desc = heap_desc(BUFFER_BYTES * 256);
    let made = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
        crate::memory::PANIC_BEFORE_RESIDENCY.with(|posed| posed.set(true));
        metal.create(&CreateRequest::Heap(&desc))
    }));
    assert!(made.is_err(), "the panic posed came");
    for made in 0..HEAPS {
        let heap = metal.create(&CreateRequest::Heap(&desc));
        assert!(heap.is_ok(), "the heap {made} is made: {heap:?}");
    }
}

#[test]
fn the_service_point_comes_back_after_a_panic_that_held_it() {
    let Some(device) = open(&DeviceOptions::default()) else {
        return;
    };
    let metal = metal(&device);
    let held = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
        metal.wait_with_service_point(|_| panic!("a panic while the service point is held"));
    }));
    assert!(held.is_err());
    assert_eq!(metal.service.len(), 1, "the service point is back");
}

/// The buffer of the tests of placements into a heap, of `BUFFER_BYTES` copied from, and the step
/// between two of them in a heap of `metal`: its footprint rounded up to its alignment.
fn placed_buffer_step(metal: &MetalDevice) -> (BufferDesc, u64) {
    let desc = buffer_desc(BUFFER_BYTES, MemoryKind::Device, BufferUsage::COPY_SOURCE);
    let room = metal
        .footprint(ResourceDesc::Buffer(&desc))
        .unwrap_or_else(|error| panic!("a footprint: {error:?}"));
    (desc, room.bytes.next_multiple_of(room.align.max(1)))
}

/// Fault posed: the lock of the placer replaced by a take that refuses while the placer is held;
/// one of the two placements is refused, and the test falls.
#[test]
fn two_placements_into_one_heap_both_land() {
    const PER_THREAD: u64 = 100;
    let Some(device) = open(&DeviceOptions::default()) else {
        return;
    };
    let metal = metal(&device);
    let (desc, step) = placed_buffer_step(metal);
    let heap = metal
        .create(&CreateRequest::Heap(&heap_desc(step * PER_THREAD * 2)))
        .unwrap_or_else(|error| panic!("a heap: {error:?}"));
    let placed = std::thread::scope(|scope| {
        let threads = [0, 1].map(|thread| {
            scope.spawn(move || {
                (0..PER_THREAD)
                    .map(|at| {
                        metal.create(&CreateRequest::Buffer {
                            desc: &desc,
                            at: Some(NativePlacement {
                                heap,
                                offset: (at * 2 + thread) * step,
                            }),
                            upload_ring: false,
                        })
                    })
                    .filter(Result::is_err)
                    .count()
            })
        });
        threads.map(|thread| thread.join().unwrap_or(usize::MAX))
    });
    assert_eq!(placed, [0, 0], "placements refused, by thread");
}

/// Fault posed: the release of the heap that takes the lock of its placer by `lock` instead of
/// `try_lock`; the release waits for the placement, past its deadline, and the test falls.
#[test]
fn a_heap_retire_never_waits_for_a_placement() {
    let Some(device) = open(&DeviceOptions::default()) else {
        return;
    };
    let metal = metal(&device);
    let heap = metal
        .create(&CreateRequest::Heap(&heap_desc(BUFFER_BYTES * 256)))
        .unwrap_or_else(|error| panic!("a heap: {error:?}"));
    assert_eq!(metal.retire(heap), Ok(()));
    let Found::Live(held) = metal.objects().find(heap) else {
        panic!("the heap is live");
    };
    let Some(Native::Heap { creator, .. }) = held.as_deref() else {
        panic!("the object is a heap");
    };
    // A placement in progress, held in the lock of the placer by this thread.
    let placing = creator.locked();
    let (said, heard) = std::sync::mpsc::channel();
    let released = std::thread::scope(|scope| {
        scope.spawn(|| {
            let _ = said.send(metal.release(heap));
        });
        let released = heard.recv_timeout(TEST_WAIT_LIMIT);
        // The placement ends: a release that waited for it ends too.
        drop(placing);
        released
    });
    assert_eq!(released, Ok(Err(NotYet)), "the release comes again at once");
    drop(held);
    // The placement ended, the heap is given back at a service point.
    served_until(
        || metal.service(),
        "the heap is given back",
        || metal.release(heap) == Ok(Released::Gone),
    );
}

#[test]
fn a_placement_into_a_full_table_names_its_kind() {
    let mut options = DeviceOptions::default();
    let buffers = 64;
    options.objects.objects.max_buffers = Some(buffers);
    let Some(device) = open(&options) else {
        return;
    };
    let metal = metal(&device);
    let (desc, step) = placed_buffer_step(metal);
    let places = u64::from(buffers) + 1;
    let heap = metal
        .create(&CreateRequest::Heap(&heap_desc(step * places)))
        .unwrap_or_else(|error| panic!("a heap: {error:?}"));
    let full = (0..places)
        .map(|at| {
            metal.create(&CreateRequest::Buffer {
                desc: &desc,
                at: Some(NativePlacement {
                    heap,
                    offset: at * step,
                }),
                upload_ring: false,
            })
        })
        .find_map(Result::err);
    assert_eq!(
        full,
        Some(GpuError::TableFull {
            table: "buffers",
            capacity: buffers,
            setting: GpuHandleSettings::MAX_BUFFERS_NAME,
        })
    );
}

#[test]
fn a_release_waits_for_the_retirement_the_boundary_took() {
    let Some(device) = open(&DeviceOptions::default()) else {
        return;
    };
    let metal = metal(&device);
    let slot = native_buffer(metal, BUFFER_BYTES, BufferUsage::COPY_SOURCE);
    // The retirement is being marked: the boundary is not asked yet.
    assert_eq!(metal.objects().mark_retiring(slot), Ok(()));
    assert_eq!(metal.release(slot), Err(NotYet));
    assert!(matches!(metal.objects().find(slot), Found::Live(_)));
    metal.objects().end_marking(slot, false);
    assert_eq!(metal.retire(slot), Ok(()));
    served_until(
        || metal.service(),
        "the buffer is given back",
        || metal.release(slot) == Ok(Released::Gone),
    );
}

/// Releases `slot`, retired, at service points until it is gone: the slot of the boundary it
/// held, given back.
fn release_to_the_end(metal: &MetalDevice, slot: NativeSlot) -> bridge::NativeSlot {
    let Found::Live(held) = metal.objects().find(slot) else {
        panic!("the object is live");
    };
    let Some(native) = held.as_deref().and_then(Native::bridge_slot) else {
        panic!("the object has a slot of the boundary");
    };
    drop(held);
    assert_eq!(metal.retire(slot), Ok(()));
    served_until(
        || metal.service(),
        "the object is given back",
        || metal.release(slot) == Ok(Released::Gone),
    );
    native
}

#[test]
fn an_object_the_boundary_gave_back_already_is_gone() {
    let Some(device) = open(&DeviceOptions::default()) else {
        return;
    };
    let metal = metal(&device);
    let first = native_buffer(metal, BUFFER_BYTES, BufferUsage::COPY_SOURCE);
    let given_back = release_to_the_end(metal, first);
    // A cell that still names it, retired: the boundary refuses it as stale, and it is gone.
    let Some(rank) = metal.objects().reserve() else {
        panic!("a cell is free");
    };
    let stale = metal.objects().fill(
        rank,
        Native::Buffer {
            slot: given_back,
            shape: BufferShape {
                bytes: BUFFER_BYTES,
                usage: BufferUsage::COPY_SOURCE,
            },
        },
    );
    assert_eq!(metal.objects().mark_retiring(stale), Ok(()));
    metal.objects().end_marking(stale, true);
    assert_eq!(metal.release(stale), Ok(Released::Gone));
    assert!(matches!(metal.objects().find(stale), Found::Stale));
    // The same for the buffer of a ring let go: its rank is free again.
    assert!(metal.rings.hold_back(given_back));
    let _ = metal.service();
    assert_eq!(metal.rings.pending(), 0);
    // A buffer the boundary did not retire stays held back, its rank with it.
    let live = metal
        .bridge()
        .create_buffer(&bridge::BufferDesc {
            bytes: BUFFER_BYTES,
            kind: bridge::MemoryKind::Device,
            usage: bridge::BufferUsage::COPY_SOURCE,
            upload_ring: false,
        })
        .unwrap_or_else(|error| panic!("a buffer of the boundary: {error:?}"));
    assert!(metal.rings.hold_back(live));
    let _ = metal.service();
    assert_eq!(metal.rings.pending(), 1);
    // Retired, it is given back at a service point, and nothing is left held back.
    assert_eq!(metal.bridge().retire(live), Ok(()));
    served_until(
        || metal.service(),
        "the buffer is given back",
        || metal.rings.pending() == 0,
    );
}

#[test]
fn refusals_say_what_only_their_caller_knows() {
    let mut options = DeviceOptions::default();
    let textures = 64;
    options.objects.objects.max_textures = Some(textures);
    let Some(device) = open(&options) else {
        return;
    };
    let metal = metal(&device);
    // A queue the device has not.
    let unknown = NativeWait {
        queue: NativeQueue(u32::MAX),
        value: 1,
    };
    assert!(matches!(
        metal.open_upload_region(0, Some(unknown)),
        Err(GpuError::OutOfBounds { .. })
    ));
    // A value past the last one submitted: both said.
    let queue = device.queues().native(QueueRole::Main);
    let submitted = metal
        .native_queue(queue)
        .map_or(0, |native| metal.bridge().submitted(native));
    let past = submitted + 1_000;
    let refused = metal.open_upload_region(0, Some(NativeWait { queue, value: past }));
    assert_eq!(
        refused,
        Err(GpuError::WaitNotSubmitted {
            value: past,
            submitted,
        })
    );
    // The table of its kind, its size and its setting.
    let desc = texture_desc(TextureFormat::Rgba8Unorm, TextureUsage::COPY_SOURCE);
    let full = (0..=textures)
        .map(|_| {
            metal.create(&CreateRequest::Texture {
                desc: &desc,
                at: None,
            })
        })
        .find_map(Result::err);
    assert_eq!(
        full,
        Some(GpuError::TableFull {
            table: "textures",
            capacity: textures,
            setting: GpuHandleSettings::MAX_TEXTURES_NAME,
        })
    );
}

/// `a_refusal_without_its_caller_names_no_value` (`docs/specs/P2-fenetre-carte-graphique-et-affichage/010-carte-graphique/001-gpu-sommaire-et-validation.md` line 9 (a)): a
/// full table, an unknown queue and an exhausted reservoir refused by the boundary are said
/// without a size, a rank or a table when no call says them, and with them by the call that
/// knows them. Fault posed: `refusal` saying a full table with a size made up, the test falls.
#[test]
fn a_refusal_without_its_caller_names_no_value() {
    use bridge::BridgeError as B;
    // A full table, an unknown queue, a reservoir exhausted: without the call that met them, no
    // size, no rank and no table is known, and none is made up.
    for error in [B::TableFull, B::UnknownQueue, B::PoolExhausted] {
        let said = crate::device::refusal(error);
        assert!(
            !matches!(
                said,
                GpuError::TableFull { .. }
                    | GpuError::UnknownQueue { .. }
                    | GpuError::PoolExhausted { .. }
            ),
            "{error:?} is said {said:?}"
        );
    }
    // The pools of a queue say them, as they know them.
    let Some(device) = open(&DeviceOptions::default()) else {
        return;
    };
    let metal = metal(&device);
    let queue = device.queues().native(QueueRole::Main);
    assert_eq!(
        metal.pool_refusal(queue, B::TableFull),
        GpuError::TableFull {
            table: "command pools of a native queue",
            capacity: metal.pools_per_queue.get(),
            setting: GpuPoolSettings::MAX_PER_QUEUE_NAME,
        }
    );
    assert_eq!(
        metal.pool_refusal(queue, B::UnknownQueue),
        GpuError::UnknownQueue { queue: queue.0 }
    );
}

#[test]
fn a_wait_refused_names_the_one_furthest_past_its_queue_or_none() {
    let Some(card) = Card::open() else {
        return;
    };
    let empty = card
        .device
        .begin_copy(&PassHeader::main(2, PassRegion::without()))
        .and_then(|pass| pass.finish())
        .unwrap_or_else(|error| panic!("a pass of copies: {error:?}"));
    card.run(&[&empty]);
    let metal = metal(&card.device);
    let native = metal
        .native_queue(card.device.queues().native(QueueRole::Main))
        .unwrap_or_else(|error| panic!("the main queue: {error:?}"));
    let other = metal
        .queues
        .iter()
        .copied()
        .find(|queue| *queue != native)
        .unwrap_or_else(|| panic!("a second native queue"));
    let submitted = metal.bridge().submitted(native);
    let other_submitted = metal.bridge().submitted(other);
    assert!(submitted > 0, "a value is submitted");
    let wait = |queue, value| bridge::NativeWait { queue, value };
    // Of the waits past their queues, on two queues, the one furthest past its own is said,
    // though it stands between the two others.
    let furthest = other_submitted + 3;
    let near = submitted + 2;
    assert_eq!(
        metal.wait_refusal(
            bridge::BridgeError::WaitNotSubmitted,
            &[
                wait(native, submitted + 1),
                wait(other, furthest),
                wait(native, near),
            ],
        ),
        GpuError::WaitNotSubmitted {
            value: furthest,
            submitted: other_submitted,
        }
    );
    // Submitted between the refusal of the boundary and the reading of its queue: no wait read
    // is the cause, none is named, and no value is said.
    let refused = metal.wait_refusal(
        bridge::BridgeError::WaitNotSubmitted,
        &[wait(native, submitted), wait(other, other_submitted)],
    );
    assert!(
        matches!(refused, GpuError::InvalidDescription { .. }),
        "{refused:?}"
    );
}

/// A panic of the submission of Metal gives the place of its queue back: the next submissions leave
/// and the card reaches them, round after round. Fault seen failing: the scratch of the queue lost
/// with the panic, the queue busy for ever (issue 111).
#[test]
fn a_panic_of_a_submission_gives_its_queue_back() {
    // More rounds than the pools of a queue.
    const ROUNDS: u32 = 40;
    let Some(device) = open(&DeviceOptions::default()) else {
        return;
    };
    let submit = || submit_in_background(&device, QueueRole::Main, &[], &[], None);
    for _ in 0..ROUNDS {
        let panics = &metal(&device).batches().panics_next;
        panics.store(true, core::sync::atomic::Ordering::Release);
        assert!(std::panic::catch_unwind(core::panic::AssertUnwindSafe(submit)).is_err());
        reach(&device, QueueRole::Main, submit());
        let _ = device.serve_objects();
    }
}

/// A value reached is said at once, even with no time left; a value never submitted lets the
/// deadline pass, and never before it, though each piece of the wait is far shorter. Faults
/// posed: the deadline read before the values, or a piece ended taken for the deadline; the test
/// falls.
#[test]
fn a_wait_is_reached_at_once_and_times_out_never_before_its_deadline() {
    let Some(device) = open(&DeviceOptions::default()) else {
        return;
    };
    let metal = metal(&device);
    let queue = device.queues().native(QueueRole::Main);
    let value = submit_in_background(&device, QueueRole::Main, &[], &[], None);
    reach(&device, QueueRole::Main, value);
    let deadline = Instant::now() + TEST_WAIT_LIMIT;
    let reached = metal.wait_any(&[NativeWait { queue, value }], NanoDuration(0));
    assert_eq!(
        reached,
        WaitOutcome::Reached,
        "a value reached is said at once"
    );
    // A wake a submission posed ends a wait first: the wait is taken again, measured from its
    // own start.
    let never = [NativeWait {
        queue,
        value: value + 1_000,
    }];
    let short = NanoDuration::from_duration(SHORT_DEADLINE);
    let (late, took) = loop {
        let start = Instant::now();
        let outcome = metal.wait_any(&never, short);
        if outcome != WaitOutcome::Woken || Instant::now() >= deadline {
            break (outcome, start.elapsed());
        }
    };
    assert!(
        late == WaitOutcome::TimedOut && took >= SHORT_DEADLINE,
        "the deadline passes, never before: {late:?} after {took:?}"
    );
}

/// The watch of `device` waiting on its main queue for a value never reached, a deadline of a
/// minute, while this thread poses `pose` once the watch thread holds the watcher: the outcome
/// and the time from the pose to the end of the wait.
fn posed_from_another_thread(
    metal: &MetalDevice,
    armed: &[NativeWait],
    pose: &(dyn Fn() + Sync),
) -> (WaitOutcome, Option<Duration>) {
    let long = NanoDuration::from_duration(CUT_DEADLINE);
    let ended = std::thread::scope(|scope| {
        let waiter = scope.spawn(|| {
            let outcome = metal.wait_any(armed, long);
            (outcome, Instant::now())
        });
        let in_the_box = Instant::now() + TEST_WAIT_LIMIT;
        while !metal.watch.is_waiting() {
            assert!(Instant::now() < in_the_box, "the watch thread waits");
            std::thread::yield_now();
        }
        let posed = Instant::now();
        pose();
        waiter
            .join()
            .map(|(outcome, at)| (outcome, at.checked_duration_since(posed)))
    });
    ended.unwrap_or_else(|_| panic!("the watch thread ends"))
}

/// A wait for a value never submitted on the main queue of `device`.
fn never_reached(device: &GpuDevice) -> [NativeWait; 1] {
    [NativeWait {
        queue: device.queues().native(QueueRole::Main),
        value: u64::MAX,
    }]
}

/// `a_cut_wait_returns_at_once` (`docs/specs/P2-fenetre-carte-graphique-et-affichage/010-carte-graphique/001-gpu-sommaire-et-validation.md` line 8 (c)), the form of the
/// reference: a deadline of a minute, cut from another thread: `Cut` within a second; a cut with
/// no wait in progress: the next wait, and each one after, returns `Cut` at once. Fault posed: a
/// cut the wait does not read (its mark posed without the bell, or never read), the wait lasts
/// its minute, the test fails.
#[test]
fn a_cut_wait_returns_at_once() {
    let Some(device) = open(&DeviceOptions::default()) else {
        return;
    };
    let metal = metal(&device);
    let armed = never_reached(&device);
    let (outcome, took) = posed_from_another_thread(metal, &armed, &|| metal.cut_wait());
    assert!(
        outcome == WaitOutcome::Cut && took.is_some_and(|took| took < WOKEN_WITHIN),
        "a cut ends the wait at once: {outcome:?} after {took:?}"
    );
    let Some(device) = open(&DeviceOptions::default()) else {
        return;
    };
    let metal = self::metal(&device);
    let armed = never_reached(&device);
    let long = NanoDuration::from_duration(CUT_DEADLINE);
    metal.cut_wait();
    let started = Instant::now();
    for _ in 0..2 {
        assert_eq!(metal.wait_any(&armed, long), WaitOutcome::Cut);
    }
    assert!(started.elapsed() < WOKEN_WITHIN, "{:?}", started.elapsed());
}

/// `a_wake_wait_returns_at_once` (`docs/specs/P2-fenetre-carte-graphique-et-affichage/010-carte-graphique/001-gpu-sommaire-et-validation.md` line 8 (c)): a wake from
/// another thread ends a wait of a minute: `Woken` within a second; a wake with no wait in
/// progress: the one next wait returns `Woken`, the one after waits for its deadline. Fault
/// posed: the wake kept after it is read, the second wait returns `Woken`, the test fails.
#[test]
fn a_wake_wait_returns_at_once() {
    let Some(device) = open(&DeviceOptions::default()) else {
        return;
    };
    let metal = metal(&device);
    let armed = never_reached(&device);
    let (outcome, took) = posed_from_another_thread(metal, &armed, &|| metal.wake_wait());
    assert!(
        outcome == WaitOutcome::Woken && took.is_some_and(|took| took < WOKEN_WITHIN),
        "a wake ends the wait at once: {outcome:?} after {took:?}"
    );
    // On a device of its own, whose watcher this thread binds.
    let Some(device) = open(&DeviceOptions::default()) else {
        return;
    };
    let metal = self::metal(&device);
    let armed = never_reached(&device);
    let short = NanoDuration::from_duration(SHORT_DEADLINE);
    metal.wake_wait();
    assert_eq!(metal.wait_any(&armed, short), WaitOutcome::Woken);
    let started = Instant::now();
    assert_eq!(metal.wait_any(&armed, short), WaitOutcome::TimedOut);
    assert!(
        started.elapsed() >= SHORT_DEADLINE,
        "{:?}",
        started.elapsed()
    );
}

/// `a_second_waiter_arms_then_the_bound_thread_takes_its_notification` (`docs/specs/P2-fenetre-carte-graphique-et-affichage/010-carte-graphique/001-gpu-sommaire-et-validation.md`
/// `docs/specs/P2-fenetre-carte-graphique-et-affichage/010-carte-graphique/001-gpu-sommaire-et-validation.md` line 10 (c)): the watcher bound to this thread, a wait from another thread reads
/// the values, arms the notification of the next value of the main queue, then is refused at its
/// sleep: `Woken` at once, its notification armed. Once that value is reached, the notification
/// wakes the bound thread, which takes it and arms its own value, the one after, again; that one
/// reached too, no notification is left in flight at the close. Faults posed, seen failing: the
/// refusal read as a deadline passed (`TimedOut`); the notification taken by the bound thread
/// kept armed.
#[test]
fn a_second_waiter_arms_then_the_bound_thread_takes_its_notification() {
    let Some(device) = open(&DeviceOptions::default()) else {
        return;
    };
    let metal = metal(&device);
    let watch = &metal.watch;
    let main = device.queues().native(QueueRole::Main);
    let native = metal
        .native_queue(main)
        .unwrap_or_else(|error| panic!("a native queue: {error:?}"));
    let submitted = metal.bridge().submitted(native);
    let next = [NativeWait {
        queue: main,
        value: submitted + 1,
    }];
    let after = [NativeWait {
        queue: main,
        value: submitted + 2,
    }];
    let short = NanoDuration::from_duration(SHORT_DEADLINE);
    // This thread sleeps once, and is the bound one: a wake left by the opening is taken first.
    let deadline = Instant::now() + TEST_WAIT_LIMIT;
    while watch.wait_any(metal, &after, short) != WaitOutcome::TimedOut {
        assert!(Instant::now() < deadline, "the bound thread sleeps");
    }
    assert_eq!(watch.armed_at(main), Some(after[0].value));
    let long = NanoDuration::from_duration(CUT_DEADLINE);
    let (outcome, took) = std::thread::scope(|scope| {
        scope
            .spawn(|| {
                let started = Instant::now();
                (watch.wait_any(metal, &next, long), started.elapsed())
            })
            .join()
            .unwrap_or_else(|_| panic!("the second waiter ends"))
    });
    assert!(
        outcome == WaitOutcome::Woken && took < WOKEN_WITHIN,
        "the second waiter is refused at its sleep: {outcome:?} after {took:?}"
    );
    assert_eq!(
        watch.armed_at(main),
        Some(next[0].value),
        "the second waiter armed its value"
    );
    let value = submit_in_background(&device, QueueRole::Main, &[], &[], None);
    assert_eq!(value, next[0].value, "the value armed is submitted");
    reach(&device, QueueRole::Main, value);
    let started = Instant::now();
    while watch.armed_at(main) != Some(after[0].value) {
        assert!(
            started.elapsed() < WOKEN_WITHIN,
            "the bound thread takes the notification: armed at {:?}",
            watch.armed_at(main)
        );
        let _ = watch.wait_any(metal, &after, short);
    }
    // The value of the bound thread reached: nothing left in flight at the close.
    let value = submit_in_background(&device, QueueRole::Main, &[], &[], None);
    reach(&device, QueueRole::Main, value);
}

/// The copy queue wakes the watch while the main queue is still short of its value: one
/// notification armed per queue, the first reached wakes it. In `notify`, the wait sleeps in one
/// piece to its deadline, so nothing but a notification ends it before. Fault posed: only the
/// first queue of the list armed; the wait sleeps to its deadline, and the test falls.
#[test]
fn metal_watch_wakes_on_first_queue() {
    let Some(device) = open(&DeviceOptions::default()) else {
        return;
    };
    let metal = metal(&device);
    let queues = device.queues();
    let (main, copy) = (
        queues.native(QueueRole::Main),
        queues.native(QueueRole::Copy),
    );
    assert_ne!(main, copy, "the copy queue has a native queue of its own");
    let native = |queue| {
        metal
            .native_queue(queue)
            .unwrap_or_else(|error| panic!("a native queue: {error:?}"))
    };
    let submitted = |queue| metal.bridge().submitted(native(queue));
    // The main queue waits for a value never submitted during the test; the copy queue for the
    // value of its next submission.
    let never = submitted(main) + 1_000;
    let next_copy = submitted(copy) + 1;
    let armed = [
        NativeWait {
            queue: main,
            value: never,
        },
        NativeWait {
            queue: copy,
            value: next_copy,
        },
    ];
    let watch = &metal.watch;
    let deadline = NanoDuration::from_duration(TEST_WAIT_LIMIT);
    let ready = Barrier::new(2);
    let (ended, posed, value) = std::thread::scope(|scope| {
        let waiter = scope.spawn(|| {
            ready.wait();
            // The wake the submission poses ends a wait first: the wait is taken again.
            loop {
                let outcome = watch.wait_any(metal, &armed, deadline);
                if outcome != WaitOutcome::Woken {
                    break (outcome, Instant::now());
                }
            }
        });
        ready.wait();
        // The value is submitted once the notification of the copy queue is armed.
        let armed_by = Instant::now() + TEST_WAIT_LIMIT;
        while watch.armed_at(copy) != Some(next_copy) {
            assert!(Instant::now() < armed_by, "the copy queue is armed");
            std::thread::yield_now();
        }
        let posed = Instant::now();
        let value = match device.submit_background(QueueRole::Copy, &[], &[], None) {
            Ok(BackgroundSubmit::Submitted(point)) => point.value,
            other => panic!("the copy queue submits: {other:?}"),
        };
        (waiter.join(), posed, value)
    });
    assert_eq!(value, next_copy, "the value armed is the one submitted");
    let Ok((outcome, at)) = ended else {
        panic!("the watch thread ends");
    };
    let took = at.checked_duration_since(posed);
    assert!(
        outcome == WaitOutcome::Reached && took.is_some_and(|took| took < WOKEN_WITHIN),
        "the copy queue wakes the watch: {outcome:?} after {took:?}"
    );
    assert!(
        metal.bridge().completed(native(main)) < never,
        "the main queue is still short of its value"
    );
}

/// `a_late_feedback_never_spins_the_watcher` (`docs/specs/P2-fenetre-carte-graphique-et-affichage/010-carte-graphique/001-gpu-sommaire-et-validation.md` line 6, amendment
/// 28 line 2), on Metal 4 (skipped under Metal 3, which has no return): a value submitted and
/// reached by the event of its queue, the floor of the returns held under it on the side of the
/// realization; during the hold, at most two turns of the wait, and the value awaited at a return
/// is that of the wait; once the floor is let go and the bell rung, as the return does, `Reached`
/// before half the deadline of the wait, `gpu.watch.hang_ms`. Faults seen failing: the value armed
/// again on the event (thousands of turns); the call with the value awaited taken out of the wait
/// (the value read during the hold stays none).
#[test]
fn a_late_feedback_never_spins_the_watcher() {
    /// Fixed (test): how long the floor is held while the turns are counted.
    const HOLD: Duration = Duration::from_millis(100);
    /// Fixed (test): the turns of the wait allowed during the hold.
    const MOST_TURNS: u64 = 2;
    let options = DeviceOptions::default();
    let Some(device) = open(&options) else {
        return;
    };
    let metal = metal(&device);
    if metal.bridge().api() == bridge::ApiPath::Metal3 {
        eprintln!("skipped: Metal 3 has no return of its commits");
        return;
    }
    let hang = Duration::from_millis(u64::from(
        options
            .watch
            .hang_ms()
            .unwrap_or_else(|error| panic!("gpu.watch.hang_ms: {error:?}")),
    ));
    assert!(HOLD < hang / 2, "the hold fits in the deadline");
    let queue = device.queues().native(QueueRole::Main);
    let value = submit_in_background(&device, QueueRole::Main, &[], &[], None);
    reach(&device, QueueRole::Main, value);
    let watch = &metal.watch;
    watch.hold_floor_under(value);
    let armed = [NativeWait { queue, value }];
    let never = never_reached(&device);
    let started = Barrier::new(2);
    let (during, awaited, ended, released) = std::thread::scope(|scope| {
        let waiter = scope.spawn(|| {
            // The wake of the submission and a ring left before are taken first, on this thread,
            // the one the watcher is bound to.
            let drain = NanoDuration(1_000_000);
            while metal.wait_any(&never, drain) != WaitOutcome::TimedOut {}
            watch.turns.store(0, Ordering::Relaxed);
            started.wait();
            let outcome = loop {
                let outcome = metal.wait_any(&armed, NanoDuration::from_duration(hang));
                if outcome != WaitOutcome::Woken {
                    break outcome;
                }
            };
            (outcome, Instant::now())
        });
        started.wait();
        std::thread::sleep(HOLD);
        let during = watch.turns.load(Ordering::Relaxed);
        let awaited = watch.awaited();
        let released = Instant::now();
        watch.let_the_floor_go();
        (during, awaited, waiter.join(), released)
    });
    let Ok((outcome, at)) = ended else {
        panic!("the watch thread ends");
    };
    assert!(
        during <= MOST_TURNS,
        "{during} turns of the wait while the return is late"
    );
    assert_eq!(awaited, Some(value), "the value awaited at the return");
    let took = at.checked_duration_since(released);
    assert!(
        outcome == WaitOutcome::Reached && took.is_some_and(|took| took < hang / 2),
        "the return ends the wait: {outcome:?} after {took:?}"
    );
}

/// `background_wait_on_its_own_queue_begins_with_a_cut` (`docs/specs/P2-fenetre-carte-graphique-et-affichage/010-carte-graphique/001-gpu-sommaire-et-validation.md` line
/// 1 (g), `docs/specs/P2-fenetre-carte-graphique-et-affichage/010-carte-graphique/001-gpu-sommaire-et-validation.md` line 3), on Metal 4 and on Metal 3 forced: a background submission on a
/// logical queue folded on the main queue (the main queue itself when none is), its first command
/// a copy, waiting for a value of the main queue; its first pass begins with a cut, which the
/// boundary lets the wait go for: the waits kept on their own queue stay at zero. Fault seen
/// failing: `HeadCuts::NONE` passed on the background path, the count rises to 1.
#[test]
fn background_wait_on_its_own_queue_begins_with_a_cut() {
    for api in paths() {
        let options = DeviceOptions {
            metal_api: api,
            ..DeviceOptions::default()
        };
        let Some(device) = open(&options) else {
            continue;
        };
        let queues = device.queues();
        let main = queues.native(QueueRole::Main);
        let role = [QueueRole::Compute, QueueRole::Background, QueueRole::Copy]
            .into_iter()
            .find(|role| queues.native(*role) == main)
            .unwrap_or(QueueRole::Main);
        let both = BufferUsage::COPY_SOURCE.with(BufferUsage::COPY_DESTINATION);
        let made = [(); 2].map(|()| {
            device
                .create_buffer(&buffer_desc(BUFFER_BYTES, MemoryKind::Device, both), None)
                .unwrap_or_else(|error| panic!("a buffer: {error:?}"))
        });
        served_until(
            || device.serve_objects(),
            "the buffers become resident",
            || {
                made.iter()
                    .all(|buffer| device.buffer_state(*buffer) == ResourceState::Ready)
            },
        );
        let value = submit_in_background(&device, QueueRole::Main, &[], &[], None);
        let mut pass = device
            .begin_copy(&PassHeader::on(2, role, PassRegion::without()))
            .unwrap_or_else(|error| panic!("a pass of copies: {error:?}"));
        pass.copy_buffer(&t3dd_gpu::BufferCopy {
            from: BufferRange {
                buffer: BufferRef::Buffer(made[0]),
                offset: 0,
                bytes: BUFFER_BYTES,
            },
            to: made[1],
            to_offset: 0,
        });
        let tape = pass
            .finish()
            .unwrap_or_else(|error| panic!("a pass ends: {error:?}"));
        let waits = [t3dd_gpu::TimelinePoint {
            role: QueueRole::Main,
            value,
        }];
        let copied = submit_in_background(&device, role, &[&tape], &waits, None);
        reach(&device, role, copied);
        assert_eq!(
            metal(&device).bridge().own_queue_waits_kept(),
            0,
            "{api:?}: the wait of {role:?} on its own queue let go for the cut at its head"
        );
        for buffer in made {
            assert_eq!(device.destroy(DeviceObject::Buffer(buffer)), Ok(()));
        }
    }
}

/// `export_after_a_fresh_ring_is_read_whole` (`docs/specs/P2-fenetre-carte-graphique-et-affichage/010-carte-graphique/001-gpu-sommaire-et-validation.md` line 7): a
/// hundred reads of a texture, each by a ring made fresh, recorded and submitted as soon as the
/// realization says the ring may be named (`ReadbackRing::is_ready`, its `ring_ready`), the way
/// the read of a tool does, its only waits the service points it asks while the ring is not
/// ready: every read comes back written, whole and right. Fault seen failing: `ring_ready` that
/// says true at once, a read is skipped at its encoding and comes back unwritten.
#[test]
fn export_after_a_fresh_ring_is_read_whole() {
    /// Fixed (test): the reads, each by a fresh ring.
    const READS: usize = 100;
    let Some(mut card) = Card::open() else {
        return;
    };
    let texture = card.texture(
        TextureFormat::Rgba8Unorm,
        TextureUsage::RENDER_TARGET.with(TextureUsage::COPY_SOURCE),
    );
    card.settle();
    let clear = card.render(&[ColorAttachment {
        target: TextureRegion::corner(texture),
        load: LoadAction::Clear(FIRST.0),
        store: StoreAction::Store,
    }]);
    card.run(&[&clear]);
    let mut waited = 0_usize;
    for read in 0..READS {
        let ring = card
            .device
            .create_readback_ring(1, READ_SLOT_BYTES)
            .unwrap_or_else(|error| panic!("a fresh ring: {error:?}"));
        let deadline = Instant::now() + TEST_WAIT_LIMIT;
        while !ring.is_ready(&card.device) {
            assert!(Instant::now() < deadline, "the ring becomes ready");
            waited += 1;
            let _ = card.device.serve_objects();
        }
        let mut pass = card
            .device
            .begin_copy(&PassHeader::main(2, PassRegion::without()))
            .unwrap_or_else(|error| panic!("a pass of copies: {error:?}"));
        pass.cuts(&[AFTER_COLOUR]);
        let ticket = pass
            .read_back(
                &ring,
                ReadSource::Texture {
                    from: TextureRegion::corner(texture),
                    extent: EXTENT,
                    format: TextureFormat::Rgba8Unorm,
                },
            )
            .unwrap_or_else(|error| panic!("a read back: {error:?}"));
        let tape = pass
            .finish()
            .unwrap_or_else(|error| panic!("a pass ends: {error:?}"));
        card.run(&[&tape]);
        let mut bytes = Vec::new();
        let outcome = ring.try_take(&card.device, ticket, &mut |case| bytes = case.to_vec());
        assert_eq!(outcome, Ok(ReadOutcome::Ready), "read {read} written");
        assert!(
            all_texels(&bytes, FIRST.1, 0),
            "read {read} whole and right"
        );
        assert_eq!(card.device.release_readback_ring(&ring), Ok(()));
    }
    assert!(waited > 0, "a fresh ring waits for its service point");
}

/// The bytes of the buffer `a_cut_owed_orders_the_next_image` fills: large, so that a fill the
/// cut does not order is still running when the reading of the next image starts.
const OWED_FILL_BYTES: u64 = 16 << 20;
/// The images each path of `a_cut_owed_orders_the_next_image` plays.
const OWED_ROUNDS: u8 = 32;

/// `a_cut_owed_orders_the_next_image` (`docs/specs/P2-fenetre-carte-graphique-et-affichage/010-carte-graphique/001-gpu-sommaire-et-validation.md` line 1 (g)), on the
/// card, Metal 4 and Metal 3: image N fills a large buffer, then cuts towards the copies at the
/// end of its tape; image N + 1 reads the last word of the buffer back. The word read is right,
/// thirty-two rounds, and the cuts a tape begins with the realization wrote rise by one at each
/// image N + 1, none at an image N. Fault seen failing: the cut owed ignored, the count does not
/// rise, whatever the word says (a race does not show at each run).
#[test]
fn a_cut_owed_orders_the_next_image() {
    for api in paths() {
        let options = DeviceOptions {
            metal_api: api,
            ..DeviceOptions::default()
        };
        let Some(device) = open(&options) else {
            continue;
        };
        let device = Arc::new(device);
        let desc = buffer_desc(
            OWED_FILL_BYTES,
            MemoryKind::Device,
            BufferUsage::COPY_SOURCE.with(BufferUsage::COPY_DESTINATION),
        );
        let filled = device
            .create_buffer(&desc, None)
            .unwrap_or_else(|error| panic!("a buffer: {error:?}"));
        let ring = device
            .create_readback_ring(READ_SLOTS, READ_SLOT_BYTES)
            .unwrap_or_else(|error| panic!("a ring of reading back: {error:?}"));
        served_until(
            || device.serve_objects(),
            "the objects become resident",
            || device.buffer_state(filled) == ResourceState::Ready && ring.is_ready(&device),
        );
        let mut images = images(&device);
        let head_cuts = || {
            metal(&device)
                .batches()
                .head_cuts
                .load(std::sync::atomic::Ordering::Relaxed)
        };
        let run = |images: &mut TestImages, tape: CommandTape| {
            assert_eq!(device.claim_image_cases(0), Ok(()));
            let mut lent = device.new_image_tapes();
            assert!(lent.push(t3dd_gpu::ImageTape::Recorded(tape)).is_ok());
            assert!(device.lend_image_tapes(lent).is_ok());
            let before = head_cuts();
            images.run();
            assert!(device.take_back_image_tapes().is_some());
            head_cuts() - before
        };
        for round in 1..=OWED_ROUNDS {
            // A word of four alike bytes: a fill of Metal writes it.
            let word = u32::from_ne_bytes([round; 4]);
            let fill = copies_tape(&device, QueueRole::Main, PassRegion::without(), |pass| {
                pass.fill_buffer(
                    BufferRange {
                        buffer: BufferRef::Buffer(filled),
                        offset: 0,
                        bytes: OWED_FILL_BYTES,
                    },
                    word,
                );
                pass.cuts(&[AFTER_COPY]);
            });
            assert_eq!(run(&mut images, fill), 0, "{api:?}: image N owes, unmarked");
            let mut ticket = None;
            let read = copies_tape(&device, QueueRole::Main, PassRegion::without(), |pass| {
                let last = BufferRange {
                    buffer: BufferRef::Buffer(filled),
                    offset: OWED_FILL_BYTES - 4,
                    bytes: 4,
                };
                ticket = pass.read_back(&ring, ReadSource::Buffer(last)).ok();
            });
            assert_eq!(
                run(&mut images, read),
                1,
                "{api:?}: image N + 1 begins with the cut owed"
            );
            let ticket = ticket.unwrap_or_else(|| panic!("a ticket"));
            let (outcome, bytes) = read_ticket(&device, &ring, ticket);
            assert_eq!(outcome, ReadOutcome::Ready, "{api:?}");
            assert_eq!(bytes, word.to_ne_bytes(), "{api:?}: round {round}");
            let _ = device.serve_objects();
        }
    }
}

/// The side of the textures of `folded_queue_wait_orders_the_tape_that_waits`: large, so that a
/// write the cut does not order is still running when the tape that waits starts.
const FOLDED_SIDE: u32 = 2048;
/// The images each case of `folded_queue_wait_orders_the_tape_that_waits` plays.
const FOLDED_ROUNDS: usize = 32;

/// The objects of `folded_queue_wait_orders_the_tape_that_waits`, on one device.
struct Folded {
    device: Arc<GpuDevice>,
    ring: ReadbackRing,
    /// The texture both queues write, then read back.
    shared: TextureId,
    /// The texture the queue waited for copies from.
    source: TextureId,
    /// A small texture the tape that waits copies first.
    small: TextureId,
    images: TestImages,
}

impl Folded {
    /// `None`, said "skipped", without an adapter at the floor or with the compute queue on a
    /// native queue of its own.
    fn open(api: t3dd_gpu::MetalApi) -> Option<Self> {
        let options = DeviceOptions {
            metal_api: api,
            ..DeviceOptions::default()
        };
        let device = Arc::new(open(&options)?);
        let queues = device.queues();
        if queues.native(QueueRole::Compute) != queues.native(QueueRole::Main) {
            eprintln!("skipped: the compute queue is not folded on the main one");
            return None;
        }
        let large = |usage| {
            let desc = TextureDesc {
                width: FOLDED_SIDE,
                height: FOLDED_SIDE,
                ..texture_desc(TextureFormat::Rgba8Unorm, usage)
            };
            device
                .create_texture(&desc, None)
                .unwrap_or_else(|error| panic!("a texture: {error:?}"))
        };
        let every = TextureUsage::RENDER_TARGET
            .with(TextureUsage::COPY_SOURCE)
            .with(TextureUsage::COPY_DESTINATION);
        let (shared, source) = (large(every), large(every));
        let small = device
            .create_texture(&texture_desc(TextureFormat::Rgba8Unorm, every), None)
            .unwrap_or_else(|error| panic!("a texture: {error:?}"));
        let ring = device
            .create_readback_ring(READ_SLOTS, READ_SLOT_BYTES)
            .unwrap_or_else(|error| panic!("a ring of reading back: {error:?}"));
        served_until(
            || device.serve_objects(),
            "the objects become resident",
            || {
                [shared, source, small]
                    .iter()
                    .all(|texture| device.texture_state(*texture) == ResourceState::Ready)
                    && ring.is_ready(&device)
            },
        );
        let images = images(&device);
        Some(Self {
            device,
            ring,
            shared,
            source,
            small,
            images,
        })
    }

    /// A tape on `role` that clears `texture` to `color` by a render pass.
    fn clear(&self, role: QueueRole, texture: TextureId, color: [f32; 4]) -> CommandTape {
        render_tape(
            &self.device,
            role,
            PassRegion::without(),
            (&[cleared(texture, color)], None),
            |_| {},
        )
    }

    /// A pass of copies on `role`, recorded by `record`.
    fn copies(&self, role: QueueRole, record: impl FnOnce(&mut PassRecorder<'_>)) -> CommandTape {
        copies_tape(&self.device, role, PassRegion::without(), record)
    }

    /// The copy of the whole source into the shared texture.
    fn source_copy(&self) -> TextureCopy {
        TextureCopy::TextureToTexture {
            from: TextureRegion::corner(self.source),
            to: TextureRegion::corner(self.shared),
            extent: [FOLDED_SIDE, FOLDED_SIDE],
        }
    }

    /// A pass of copies of the main queue that reads the corner of the shared texture back,
    /// after its writes of colour; its ticket.
    fn read_shared(&self) -> (CommandTape, ReadTicket) {
        let mut ticket = None;
        let tape = self.copies(QueueRole::Main, |pass| {
            pass.cuts(&[AFTER_COLOUR, AFTER_COPY]);
            ticket = pass
                .read_back(
                    &self.ring,
                    ReadSource::Texture {
                        from: TextureRegion::corner(self.shared),
                        extent: EXTENT,
                        format: TextureFormat::Rgba8Unorm,
                    },
                )
                .ok();
        });
        (tape, ticket.unwrap_or_else(|| panic!("a ticket")))
    }

    /// Clears the shared texture to `shared` and the source to `source`, in the background, and
    /// waits for the card.
    fn prepare(&self, shared: [f32; 4], source: [f32; 4]) {
        let tapes = [
            self.clear(QueueRole::Main, self.shared, shared),
            self.clear(QueueRole::Main, self.source, source),
        ];
        run_tapes(&self.device, &[&tapes[0], &tapes[1]], None);
    }

    /// One image: the tapes of `Main` pushed first, then those of `Compute`, `Main` waiting for
    /// the submission of `Compute` of this image; the texels read back by `ticket`.
    fn image(
        &mut self,
        main: Vec<CommandTape>,
        compute: Vec<CommandTape>,
        ticket: ReadTicket,
    ) -> Vec<u8> {
        assert_eq!(self.device.claim_image_cases(0), Ok(()));
        let mut lent = self.device.new_image_tapes();
        for tape in main.into_iter().chain(compute) {
            assert!(lent.push(t3dd_gpu::ImageTape::Recorded(tape)).is_ok());
        }
        lent.wait_this_image(QueueRole::Main, QueueRole::Compute);
        assert!(self.device.lend_image_tapes(lent).is_ok());
        self.images.run();
        assert!(self.device.take_back_image_tapes().is_some());
        let (outcome, read) = read_ticket(&self.device, &self.ring, ticket);
        assert_eq!(
            outcome,
            ReadOutcome::Ready,
            "the shared texture is read back"
        );
        let _ = self.device.serve_objects();
        read
    }
}

/// `folded_queue_wait_orders_the_tape_that_waits` (`docs/specs/P2-fenetre-carte-graphique-et-affichage/010-carte-graphique/001-gpu-sommaire-et-validation.md` line 1 (g),
/// `docs/specs/P2-fenetre-carte-graphique-et-affichage/010-carte-graphique/001-gpu-sommaire-et-validation.md` line 4: render and copy here; its cases of compute, which read the sealed test
/// shaders, in the test of the same name of `sealed_tests`), on the card,
/// Metal 4 and Metal 3, the compute queue folded on the main one, `Main` waiting for the
/// submission of `Compute` of the image, its tapes pushed first: (a) render then copy, the queue
/// waited for clears the shared texture by a render pass, the tape that waits copies it; (b) copy
/// then render, the queue waited for copies into it, the tape that waits clears it by a render
/// pass of another colour, then copies it; (c) the tape that waits begins with a copy followed by
/// a render pass that clears what a render pass of the queue waited for cleared. Every colour
/// read back is right, round after round. Faults seen failing, each by the colour of case (b):
/// the mark ignored by the realization; the cut at the head reduced to the stage of the copy.
/// Case (c) alone did not show the second fault on the card it was written on (its two render
/// passes ran in their order); it stays, for a card that runs them otherwise.
#[test]
fn folded_queue_wait_orders_the_tape_that_waits() {
    const OTHER: [f32; 4] = [0.0, 0.0, 1.0, 1.0];
    for api in paths() {
        let Some(mut folded) = Folded::open(api) else {
            continue;
        };
        for round in 0..FOLDED_ROUNDS {
            // (a) Render then copy.
            folded.prepare(SECOND, OTHER);
            let (read, ticket) = folded.read_shared();
            let cleared = folded.clear(QueueRole::Compute, folded.shared, FIRST.0);
            let texels = folded.image(vec![read], vec![cleared], ticket);
            assert!(
                all_texels(&texels, FIRST.1, 0),
                "{api:?} {round} (a): the copy reads what the render pass waited for wrote"
            );
            // (b) Copy then render.
            folded.prepare(OTHER, SECOND);
            let cleared = folded.clear(QueueRole::Main, folded.shared, FIRST.0);
            let (read, ticket) = folded.read_shared();
            let copy = folded.source_copy();
            let copied = folded.copies(QueueRole::Compute, |pass| pass.copy_texture(&copy));
            let texels = folded.image(vec![cleared, read], vec![copied], ticket);
            assert!(
                all_texels(&texels, FIRST.1, 0),
                "{api:?} {round} (b): the clear of the tape that waits comes after the copy"
            );
            // (c) A copy, then a render pass, after a render pass of the queue waited for.
            folded.prepare(OTHER, OTHER);
            let (small, source) = (folded.small, folded.source);
            let leading = folded.copies(QueueRole::Main, |pass| {
                pass.copy_texture(&TextureCopy::TextureToTexture {
                    from: TextureRegion::corner(small),
                    to: TextureRegion::corner(source),
                    extent: [1, 1],
                });
            });
            let cleared = folded.clear(QueueRole::Main, folded.shared, FIRST.0);
            let (read, ticket) = folded.read_shared();
            let waited = folded.clear(QueueRole::Compute, folded.shared, SECOND);
            let texels = folded.image(vec![leading, cleared, read], vec![waited], ticket);
            assert!(
                all_texels(&texels, FIRST.1, 0),
                "{api:?} {round} (c): the render pass after the leading copy is ordered too"
            );
        }
    }
}

/// A round on the path of an image allocates nothing: a clear by a render pass, a copy between
/// buffers, a copy of rows into a texture, a read back, each encoded (none skipped, the read
/// comes back written), their submission, the value read, a wait reached; then the reading
/// taken (`read_slot`), and a region of the upload ring opened again and a slice written into it
/// (`open_upload_region`, `upload_write`; `docs/specs/P2-fenetre-carte-graphique-et-affichage/010-carte-graphique/001-gpu-sommaire-et-validation.md` line 9).
///
/// With debug assertions on, `objc2` checks the signature of every message it sends, and that
/// check allocates for a message that takes a structure (a size, an origin, a colour): what is
/// counted then is `objc2`'s, the submission's one included. As the test of the boundary, it runs
/// without them, in the step `bridge-alloc` of `tools/check.sh`, under the profile of that name
/// (`docs/specs/P2-fenetre-carte-graphique-et-affichage/010-carte-graphique/001-gpu-sommaire-et-validation.md` lines 8 (a) and 9); run with debug assertions on, it falls
/// rather than count nothing.
#[test]
#[ignore = "run by the step bridge-alloc of tools/check.sh, without debug assertions"]
fn a_background_round_allocates_nothing() {
    if cfg!(debug_assertions) {
        panic!(
            "objc2 checks every message under debug assertions, which allocates: run under the profile bridge-alloc"
        );
    }
    let Some(mut card) = Card::open() else {
        return;
    };
    let both = BufferUsage::COPY_SOURCE.with(BufferUsage::COPY_DESTINATION);
    let (first, second) = (card.buffer(both), card.buffer(both));
    let texture = card.texture(
        TextureFormat::Rgba8Unorm,
        TextureUsage::RENDER_TARGET
            .with(TextureUsage::COPY_DESTINATION)
            .with(TextureUsage::COPY_SOURCE),
    );
    card.settle();
    let whole = |buffer| BufferRange {
        buffer: BufferRef::Buffer(buffer),
        offset: 0,
        bytes: BUFFER_BYTES,
    };
    let rows = TextureCopy::BufferToTexture {
        from: BufferTexels {
            range: BufferRange {
                bytes: u64::from(EXTENT[1]) * u64::from(ROW_BYTES),
                ..whole(first)
            },
            row_bytes: ROW_BYTES,
        },
        to: TextureRegion::corner(texture),
        extent: EXTENT,
    };
    let clear = card.render(&[ColorAttachment {
        target: TextureRegion::corner(texture),
        load: LoadAction::Clear(FIRST.0),
        store: StoreAction::Store,
    }]);
    let record = |card: &Card| -> (CommandTape, ReadTicket) {
        let mut pass = card
            .device
            .begin_copy(&PassHeader::main(2, PassRegion::without()))
            .unwrap_or_else(|error| panic!("a pass of copies: {error:?}"));
        pass.copy_buffer(&t3dd_gpu::BufferCopy {
            from: whole(first),
            to: second,
            to_offset: 0,
        });
        pass.cuts(&[AFTER_COLOUR, AFTER_COPY]);
        pass.copy_texture(&rows);
        pass.cuts(&[AFTER_COPY]);
        let ticket = pass
            .read_back(
                &card.ring,
                ReadSource::Texture {
                    from: TextureRegion::corner(texture),
                    extent: EXTENT,
                    format: TextureFormat::Rgba8Unorm,
                },
            )
            .unwrap_or_else(|error| panic!("a read back: {error:?}"));
        let tape = pass
            .finish()
            .unwrap_or_else(|error| panic!("a pass ends: {error:?}"));
        (tape, ticket)
    };
    let read = |card: &Card, ticket| {
        let (outcome, _) = card.read(ticket);
        assert_eq!(outcome, ReadOutcome::Ready, "the read back is encoded");
    };
    let metal = metal(&card.device);
    let main = card.device.queues().native(QueueRole::Main);
    // Every command encoded, none skipped: what is counted below is the path itself.
    let (copies, ticket) = record(&card);
    let report = metal.encode_report(&[&clear, &copies], &card.device.handles(), main);
    assert!(
        report.skipped.iter().all(|skipped| *skipped == 0) && report.refused.is_none(),
        "{report:?}"
    );
    assert_eq!(card.ring.abandon(&card.device, ticket), Ok(()));
    // Warmed: the parts of the batches of a pool are made at its first opening, and the
    // reservoir grows at the service point after a refusal; each pool, taken in turn, comes back
    // to it after its round.
    for _ in 0..WARM_ROUNDS {
        let (copies, ticket) = record(&card);
        card.run(&[&clear, &copies]);
        read(&card, ticket);
        settle_service_points(&card.device);
    }
    let (copies, ticket) = record(&card);
    // A wait already reached, inside the count: it reads the values and never sleeps.
    let reached = [NativeWait {
        queue: main,
        value: 0,
    }];
    // The path of a submission alone: an encoding, a submission, the value read, a wait already
    // reached; the service point is off the image.
    let mut submitted = None;
    let counted = allocation_counter::measure(|| {
        submitted =
            Some(
                card.device
                    .submit_background(QueueRole::Main, &[&clear, &copies], &[], None),
            );
        let _ = card.device.completed(QueueRole::Main);
        let _ = metal.wait_any(&reached, NanoDuration(0));
    });
    let Some(Ok(BackgroundSubmit::Submitted(point))) = submitted else {
        panic!("the round is submitted: {submitted:?}");
    };
    reach(&card.device, QueueRole::Main, point.value);
    assert_eq!(counted.count_total, 0, "the allocations of a round");
    // The reading of the round, its case taken by `read_slot`.
    let deadline = Instant::now() + TEST_WAIT_LIMIT;
    let mut ticket = ticket;
    let taken = loop {
        let mut outcome = None;
        let counted = allocation_counter::measure(|| {
            outcome = Some(card.ring.try_take(&card.device, ticket, &mut |_| {}));
        });
        assert_eq!(counted.count_total, 0, "the allocations of a reading");
        match outcome {
            Some(Ok(ReadOutcome::NotYet(again))) if Instant::now() < deadline => ticket = again,
            other => break other,
        }
        std::thread::yield_now();
    };
    assert!(matches!(taken, Some(Ok(ReadOutcome::Ready))), "{taken:?}");
    // A slice of the first background region of the upload ring, open already: its opening
    // again, and a write.
    let background = metal.sizes.images_in_flight;
    let mut opened = None;
    let mut written = None;
    let counted = allocation_counter::measure(|| {
        opened = Some(metal.open_upload_region(background, None));
        written = Some(metal.upload_write(background, UPLOAD_BYTES, &mut |bytes| {
            let _ = bytes.fill(0, bytes.len(), FIRST.1[0]);
        }));
    });
    assert_eq!(opened, Some(Ok(RegionOutcome::Opened)), "the region open");
    assert!(
        matches!(written, Some(Ok(_))),
        "a slice written: {written:?}"
    );
    assert_eq!(counted.count_total, 0, "the allocations of an upload");
}

/// `a_test_without_a_card_says_skipped` (`docs/specs/P2-fenetre-carte-graphique-et-affichage/010-carte-graphique/001-gpu-sommaire-et-validation.md` line 2 (b)): an
/// adapter absent, as `auto` finds it on a machine without a card at the floor, gives `None` and
/// the line "skipped", never a panic.
#[test]
fn a_test_without_a_card_says_skipped() {
    let absent: Result<(), GpuError> = Err(GpuError::NoUsableAdapter {
        listed: 0,
        below_floor: 0,
        software_refused: 0,
    });
    assert_eq!(skipped_without_card(absent), None);
}

/// `metal_memory_says_what_the_card_holds` (`docs/specs/P2-fenetre-carte-graphique-et-affichage/010-carte-graphique/001-gpu-sommaire-et-validation.md` line 3): through the
/// layer, `gpu.memory.status` reads what the card holds under Metal; a buffer of 16 MiB of its own
/// (`gpu.heap.dedicated_min_bytes` at its low bound, its share at 1) raises it by at least 16 MiB,
/// and it comes down by as much at the latest at the service point that gives the buffer back.
/// Fault seen failing: `used_bytes` left `None`. What the card holds counts every device of the
/// process: the test is played alone, one test at a time, never beside another that makes or
/// gives back memory.
#[test]
#[ignore = "run by the step bridge-alloc of tools/check.sh: what the card holds, one test at a time"]
fn metal_memory_says_what_the_card_holds() {
    /// Fixed (test): the bytes of the buffer.
    const BYTES: u64 = 16 << 20;
    let mut options = DeviceOptions::default();
    options.objects.heap.dedicated_min_bytes = Some(64 << 10);
    options.objects.heap.dedicated_min_permille = 1;
    let Some(device) = open(&options) else {
        return;
    };
    let _ = device.serve_objects();
    let held = || {
        device
            .memory_status()
            .used_bytes
            .unwrap_or_else(|| panic!("what the card holds is read under Metal"))
    };
    let before = held();
    let buffer = device
        .create_buffer(
            &buffer_desc(BYTES, MemoryKind::Device, BufferUsage::COPY_SOURCE),
            None,
        )
        .unwrap_or_else(|error| panic!("a buffer: {error:?}"));
    let _ = device.serve_objects();
    let made = held();
    assert!(
        made >= before + BYTES,
        "held: {before} before, {made} after"
    );
    assert_eq!(device.destroy(DeviceObject::Buffer(buffer)), Ok(()));
    let deadline = Instant::now() + TEST_WAIT_LIMIT;
    while device.serve_objects().released == 0 {
        assert!(Instant::now() < deadline, "the buffer is given back");
        std::thread::yield_now();
    }
    let _ = device.serve_objects();
    let given = held();
    assert!(
        given + BYTES <= made,
        "held: {made} with the buffer, {given} after"
    );
}

/// `own_allocation_ready_is_noted_by_its_service_point` (`docs/specs/P2-fenetre-carte-graphique-et-affichage/010-carte-graphique/001-gpu-sommaire-et-validation.md` line
/// 2 (a)): a texture of its own allocation, read `AwaitingResidency`; the service point that
/// makes it ready says so (`made_ready`) and leaves it `Ready`; the next one says nothing; a ring
/// of reading back made alone says nothing either. Faults seen failing: the note never set; every
/// addition setting it.
#[test]
fn own_allocation_ready_is_noted_by_its_service_point() {
    /// Fixed (test): a side of a texture past the threshold of an allocation of its own.
    const SIDE: u32 = 256;
    let mut options = DeviceOptions::default();
    // Every texture past the low bound takes an allocation of its own.
    options.objects.heap.dedicated_min_bytes = Some(64 << 10);
    options.objects.heap.dedicated_min_permille = 1;
    let Some(device) = open(&options) else {
        return;
    };
    let backend = metal(&device);
    // What a service point before left behind.
    let _ = backend.service();
    let desc = TextureDesc {
        width: SIDE,
        height: SIDE,
        ..texture_desc(TextureFormat::Rgba8Unorm, TextureUsage::COPY_DESTINATION)
    };
    let texture = device
        .create_texture(&desc, None)
        .unwrap_or_else(|error| panic!("a texture: {error:?}"));
    assert_eq!(
        device.texture_state(texture),
        ResourceState::AwaitingResidency
    );
    assert!(
        backend.service().made_ready,
        "the service point made it ready"
    );
    assert_eq!(device.texture_state(texture), ResourceState::Ready);
    assert!(!backend.service().made_ready, "nothing new");
    let ring = backend
        .create_readback_ring(READ_SLOTS, READ_SLOT_BYTES)
        .unwrap_or_else(|error| panic!("a ring: {error:?}"));
    assert!(
        !backend.service().made_ready,
        "a ring of reading back alone"
    );
    assert!(backend.release_readback_ring(ring).is_ok());
    assert_eq!(device.destroy(DeviceObject::Texture(texture)), Ok(()));
}

/// `the_native_table_follows_the_epochs` (`docs/specs/P2-fenetre-carte-graphique-et-affichage/010-carte-graphique/001-gpu-sommaire-et-validation.md` line 9 (d)), on the
/// card: the reading of the table of the native objects (`native_table` of `gpu.status`) says the
/// capacity of the table of the boundary, its slots spent and the epoch it reached; that epoch
/// rises after a retirement and service points, and a reading says the epoch the boundary reached
/// then. Fault posed: the realization that says `Some(0)`, seen failing.
#[test]
fn the_native_table_follows_the_epochs() {
    let Some(device) = open(&DeviceOptions::default()) else {
        return;
    };
    let backend = metal(&device);
    let (slots, spent_slots) = backend.bridge().object_slots();
    let before = device.native_table();
    assert_eq!(before.slots, u64::try_from(slots).unwrap_or(u64::MAX));
    assert_eq!(before.spent_slots, spent_slots);
    let Some(epoch) = before.reached_epoch else {
        panic!("Metal keeps epochs");
    };
    let buffer = device
        .create_buffer(
            &buffer_desc(BUFFER_BYTES, MemoryKind::Device, BufferUsage::COPY_SOURCE),
            None,
        )
        .unwrap_or_else(|error| panic!("a buffer: {error:?}"));
    assert_eq!(device.destroy(DeviceObject::Buffer(buffer)), Ok(()));
    let mut reached = None;
    served_until(
        || device.serve_objects(),
        "the epoch reached rises past a retirement",
        || {
            reached = device.native_table().reached_epoch;
            reached.is_some_and(|reached| reached > epoch)
        },
    );
    // No service point since that reading: the boundary is still at its epoch.
    assert_eq!(
        reached,
        Some(backend.bridge().reached_epoch()),
        "the epoch the boundary reached"
    );
}

/// A service point refused (another caller of the epochs) made nothing ready: it says nothing,
/// and the resources it read off the count go back to it, said by the next one that serves.
/// Fault seen failing: the count taken before the service, never given back on a refusal.
#[test]
fn a_refused_service_point_leaves_its_resources_to_the_next() {
    let awaiting = AtomicU32::new(2);
    let taken = awaiting.swap(0, Ordering::SeqCst);
    assert!(
        !crate::memory::made_ready_by(&awaiting, taken, false),
        "a refused service point made nothing ready"
    );
    let taken = awaiting.swap(0, Ordering::SeqCst);
    assert_eq!(taken, 2, "the resources wait for the next service point");
    assert!(
        crate::memory::made_ready_by(&awaiting, taken, true),
        "the next one that serves says them"
    );
    assert_eq!(awaiting.load(Ordering::SeqCst), 0, "said once");
}

/// `the_realization_says_which_display_it_drives` (`docs/specs/P2-fenetre-carte-graphique-et-affichage/010-carte-graphique/001-gpu-sommaire-et-validation.md`): under
/// macOS, the device answers through the layer what the boundary asks the system, display by
/// display, rather than leaving the answer to the displays of the listing, empty under Metal: a key
/// no display has and the null display are driven by none. Fault seen failing: the realization
/// that says nothing (`None`, the layer finding no display listed).
#[test]
#[cfg(target_os = "macos")]
fn the_realization_says_which_display_it_drives() {
    let Some(device) = open(&DeviceOptions::default()) else {
        return;
    };
    for key in [0, u64::MAX] {
        assert_eq!(
            device.drives_display(t3dd_base::DisplayKey(key)),
            Some(false),
            "the display {key}"
        );
    }
}

/// The value `device` submitted last on its main queue.
fn submitted_on_main(device: &GpuDevice) -> u64 {
    device
        .queue_report()
        .iter()
        .find(|entry| entry.role == QueueRole::Main)
        .map_or(0, |entry| entry.submitted)
}

/// `default_metal_device_refuses_a_missing_cut` (`docs/specs/P2-fenetre-carte-graphique-et-affichage/010-carte-graphique/001-gpu-sommaire-et-validation.md` line 16 (a),
/// `docs/specs/P2-fenetre-carte-graphique-et-affichage/010-carte-graphique/001-gpu-sommaire-et-validation.md` line 7): a device opened with the defaults, Metal 4 and Metal 3, refuses an image
/// whose second pass reads on the main queue a buffer the first wrote without the cut of the
/// copies at its border: nothing submitted. The same image with the cut is submitted, as with the
/// cut of a range of a heap that changes of resource, which waits for everything before. The refusal
/// comes from the boundary, through `submit_declared` and the translation of the entry. Fault
/// seen failing: the entry not translated, the image without its cut is submitted.
#[test]
fn default_metal_device_refuses_a_missing_cut() {
    for api in paths() {
        let options = DeviceOptions {
            metal_api: api,
            ..DeviceOptions::default()
        };
        let Some(device) = open(&options) else {
            continue;
        };
        let device = Arc::new(device);
        let both = BufferUsage::COPY_SOURCE.with(BufferUsage::COPY_DESTINATION);
        let desc = buffer_desc(BUFFER_BYTES, MemoryKind::Device, both);
        let make = || {
            device
                .create_buffer(&desc, None)
                .unwrap_or_else(|error| panic!("a buffer: {error:?}"))
        };
        let (written, copied) = (make(), make());
        served_until(
            || device.serve_objects(),
            "the buffers become resident",
            || {
                device.buffer_state(written) == ResourceState::Ready
                    && device.buffer_state(copied) == ResourceState::Ready
            },
        );
        let whole = |buffer| BufferRange {
            buffer: BufferRef::Buffer(buffer),
            offset: 0,
            bytes: BUFFER_BYTES,
        };
        let access = |buffer, writes| t3dd_gpu::DeclaredAccess {
            resource: DeviceObject::Buffer(buffer),
            stages: StageMask::COPY,
            accesses: if writes {
                AccessMask::COPY_WRITE
            } else {
                AccessMask::COPY_READ
            },
            writes,
        };
        let pass =
            |rank: u32, accesses: &[t3dd_gpu::DeclaredAccess], cut: Option<SyncCut>, copy: bool| {
                let header = PassHeader {
                    accesses,
                    ..PassHeader::main(rank, PassRegion::without())
                };
                let mut recorder = device
                    .begin_copy(&header)
                    .unwrap_or_else(|error| panic!("a pass: {error:?}"));
                if let Some(cut) = cut {
                    recorder.cuts(&[cut]);
                }
                if copy {
                    recorder.copy_buffer(&BufferCopy {
                        from: whole(written),
                        to: copied,
                        to_offset: 0,
                    });
                } else {
                    recorder.fill_buffer(whole(written), rank);
                }
                recorder
                    .finish()
                    .unwrap_or_else(|error| panic!("a tape: {error:?}"))
            };
        let mut images = images(&device);
        let mut run = |cut: Option<SyncCut>| {
            let fill = pass(1, &[access(written, true)], cut, false);
            let read = pass(
                2,
                &[access(written, false), access(copied, true)],
                cut,
                true,
            );
            assert_eq!(device.claim_image_cases(0), Ok(()));
            let mut lent = device.new_image_tapes();
            assert!(lent.push(t3dd_gpu::ImageTape::Recorded(fill)).is_ok());
            assert!(lent.push(t3dd_gpu::ImageTape::Recorded(read)).is_ok());
            assert!(device.lend_image_tapes(lent).is_ok());
            let before = submitted_on_main(&device);
            images.run();
            assert!(device.take_back_image_tapes().is_some());
            let _ = device.serve_objects();
            submitted_on_main(&device) > before
        };
        assert!(!run(None), "{api:?}: the image without its cut is refused");
        let taken = SyncCut::Alias {
            before: None,
            after: DeviceObject::Buffer(written),
        };
        for cut in [AFTER_COPY, taken, taken] {
            assert!(
                run(Some(cut)),
                "{api:?}: the image with {cut:?} is submitted"
            );
        }
    }
}

/// The options of a device of `api` with the strict verifier on and the compute queue folded on
/// the main one by `gpu.queue.compute`, never left to the machine.
fn tracked_folded(api: t3dd_gpu::MetalApi) -> DeviceOptions {
    let queue = t3dd_gpu::GpuQueueSettings {
        compute: t3dd_gpu::QueueChoice::Fold,
        ..t3dd_gpu::GpuQueueSettings::default()
    };
    let paths = t3dd_gpu::GpuPathSettings::default();
    let values = t3dd_gpu::PathSettingValues {
        queue: &queue,
        tile: t3dd_tasks::Choice::Auto,
        mesh: t3dd_gpu::AutoOffChoice::Auto,
        rays: t3dd_gpu::AutoOffChoice::Auto,
        indirect_max_level: None,
        force: &paths.force,
    };
    let mut options = DeviceOptions {
        metal_api: api,
        paths: values
            .forces()
            .unwrap_or_else(|refused| panic!("the folding refused: {refused}")),
        ..DeviceOptions::default()
    };
    options.validate.tracking = true;
    options
}

/// `a_head_cut_counts_as_the_border_cut` and the folded side of
/// `verifier_sees_a_folded_wait_forgotten` (`docs/specs/P2-fenetre-carte-graphique-et-affichage/010-carte-graphique/001-gpu-sommaire-et-validation.md`), on the card,
/// Metal 4 and Metal 3, the verifier on and the compute queue folded by the options: the compute
/// queue fills a buffer, the main queue copies it in a tape without a cut of its own, waiting for
/// the compute queue in this image. The plan marks its head and declares the wait on the folded
/// queue (`SAME_QUEUE`): the verifier counts the cut at the head as the cut of its border and
/// the wait as the order of the two logical queues, and the boundary accepts it: the image is
/// submitted; the wait forgotten, the image is refused. Fault seen failing: the cut at the head
/// left out of the entry, the image is refused.
#[test]
fn metal_verifier_counts_the_head_cut_of_a_folded_wait() {
    for api in paths() {
        let Some(device) = open(&tracked_folded(api)) else {
            continue;
        };
        let device = Arc::new(device);
        let queues = device.queues();
        assert_eq!(
            queues.native(QueueRole::Compute),
            queues.native(QueueRole::Main),
            "{api:?}: the compute queue folded by the options"
        );
        let both = BufferUsage::COPY_SOURCE.with(BufferUsage::COPY_DESTINATION);
        let desc = buffer_desc(BUFFER_BYTES, MemoryKind::Device, both);
        let make = || {
            device
                .create_buffer(&desc, None)
                .unwrap_or_else(|error| panic!("a buffer: {error:?}"))
        };
        let (written, copied) = (make(), make());
        served_until(
            || device.serve_objects(),
            "the buffers become resident",
            || {
                device.buffer_state(written) == ResourceState::Ready
                    && device.buffer_state(copied) == ResourceState::Ready
            },
        );
        let whole = |buffer| BufferRange {
            buffer: BufferRef::Buffer(buffer),
            offset: 0,
            bytes: BUFFER_BYTES,
        };
        let access = |buffer, writes| t3dd_gpu::DeclaredAccess {
            resource: DeviceObject::Buffer(buffer),
            stages: StageMask::COPY,
            accesses: if writes {
                AccessMask::COPY_WRITE
            } else {
                AccessMask::COPY_READ
            },
            writes,
        };
        let mut images = images(&device);
        let mut run = |waits: bool| {
            let fill_header = PassHeader {
                accesses: &[access(written, true)],
                ..PassHeader::on(1, QueueRole::Compute, PassRegion::without())
            };
            let mut fill = device
                .begin_copy(&fill_header)
                .unwrap_or_else(|error| panic!("a pass: {error:?}"));
            fill.fill_buffer(whole(written), 1);
            let fill = fill
                .finish()
                .unwrap_or_else(|error| panic!("a tape: {error:?}"));
            let read_accesses = [access(written, false), access(copied, true)];
            let read_header = PassHeader {
                accesses: &read_accesses,
                ..PassHeader::main(2, PassRegion::without())
            };
            let mut read = device
                .begin_copy(&read_header)
                .unwrap_or_else(|error| panic!("a pass: {error:?}"));
            read.copy_buffer(&BufferCopy {
                from: whole(written),
                to: copied,
                to_offset: 0,
            });
            let read = read
                .finish()
                .unwrap_or_else(|error| panic!("a tape: {error:?}"));
            assert_eq!(device.claim_image_cases(0), Ok(()));
            let mut lent = device.new_image_tapes();
            assert!(lent.push(t3dd_gpu::ImageTape::Recorded(read)).is_ok());
            assert!(lent.push(t3dd_gpu::ImageTape::Recorded(fill)).is_ok());
            if waits {
                lent.wait_this_image(QueueRole::Main, QueueRole::Compute);
            }
            assert!(device.lend_image_tapes(lent).is_ok());
            let before = submitted_on_main(&device);
            images.run();
            assert!(device.take_back_image_tapes().is_some());
            let _ = device.serve_objects();
            submitted_on_main(&device) > before
        };
        assert!(run(true), "{api:?}: the wait and its cut at the head go");
        assert!(!run(false), "{api:?}: the wait forgotten, refused");
    }
}

/// `verifier_refuses_a_wrong_layout_on_metal` on the card, Metal 4 and Metal 3, the verifier on:
/// a pass whose cut moves a texture from a layout it does not have is refused before any native
/// call (`gpu.layout_mismatch`, Metal having no layouts to say it), nothing submitted; from the
/// layout it has, the image is submitted. Every access of the pass declared, the fill of its
/// buffer too, so that the refusal is that of the layout, kept in the ring of the faults. Fault
/// seen failing: the mismatch only said on Metal, the wrong layout is submitted.
// It reads the faults through the test aids of `t3dd_gpu`, built with the debug assertions
// alone (the profile `bridge-alloc` has none).
#[cfg(debug_assertions)]
#[test]
fn metal_verifier_refuses_a_wrong_layout() {
    for api in paths() {
        let Some(device) = open(&tracked_folded(api)) else {
            continue;
        };
        let device = Arc::new(device);
        let usage = TextureUsage::RENDER_TARGET
            .with(TextureUsage::COPY_SOURCE)
            .with(TextureUsage::COPY_DESTINATION)
            .with(TextureUsage::SHADER_READ);
        let texture = device
            .create_texture(&texture_desc(TextureFormat::Rgba8Unorm, usage), None)
            .unwrap_or_else(|error| panic!("a texture: {error:?}"));
        let scratch = device
            .create_buffer(
                &buffer_desc(
                    BUFFER_BYTES,
                    MemoryKind::Device,
                    BufferUsage::COPY_DESTINATION,
                ),
                None,
            )
            .unwrap_or_else(|error| panic!("a buffer: {error:?}"));
        served_until(
            || device.serve_objects(),
            "the objects become resident",
            || {
                device.texture_state(texture) == ResourceState::Ready
                    && device.buffer_state(scratch) == ResourceState::Ready
            },
        );
        let mut images = images(&device);
        let mut run = |rank: u32, from: t3dd_gpu::Layout| {
            // The fill of the scratch buffer declared too: the image refused for its layout
            // alone, never for an access its pass forgot.
            let accesses = [
                t3dd_gpu::DeclaredAccess {
                    resource: DeviceObject::Texture(texture),
                    stages: StageMask::COPY,
                    accesses: AccessMask::COPY_READ,
                    writes: false,
                },
                t3dd_gpu::DeclaredAccess {
                    resource: DeviceObject::Buffer(scratch),
                    stages: StageMask::COPY,
                    accesses: AccessMask::COPY_WRITE,
                    writes: true,
                },
            ];
            let header = PassHeader {
                accesses: &accesses,
                ..PassHeader::main(rank, PassRegion::without())
            };
            let mut pass = device
                .begin_copy(&header)
                .unwrap_or_else(|error| panic!("a pass: {error:?}"));
            pass.cuts(&[SyncCut::Layout {
                texture,
                range: t3dd_gpu::SubresourceRange::FIRST_LEVEL,
                from,
                to: t3dd_gpu::Layout::CopySource,
            }]);
            pass.fill_buffer(
                BufferRange {
                    buffer: BufferRef::Buffer(scratch),
                    offset: 0,
                    bytes: BUFFER_BYTES,
                },
                rank,
            );
            let tape = pass
                .finish()
                .unwrap_or_else(|error| panic!("a tape: {error:?}"));
            assert_eq!(device.claim_image_cases(0), Ok(()));
            let mut lent = device.new_image_tapes();
            assert!(lent.push(t3dd_gpu::ImageTape::Recorded(tape)).is_ok());
            assert!(device.lend_image_tapes(lent).is_ok());
            let before = submitted_on_main(&device);
            images.run();
            assert!(device.take_back_image_tapes().is_some());
            let _ = device.serve_objects();
            submitted_on_main(&device) > before
        };
        assert!(
            !run(1, t3dd_gpu::Layout::ColorTarget),
            "{api:?}: a layout it does not have is refused"
        );
        assert_eq!(
            t3dd_gpu::test_support::verifier_fault_codes(&device),
            Ok(vec![t3dd_gpu::codes::LAYOUT_MISMATCH]),
            "{api:?}: refused for its layout"
        );
        assert!(
            run(2, t3dd_gpu::Layout::Undefined),
            "{api:?}: from the layout it has, submitted"
        );
    }
}

/// `a_full_table_of_samplers_names_its_setting` (`docs/specs/P2-fenetre-carte-graphique-et-affichage/010-carte-graphique/003-gpu-table-des-chemins-dec-142-dec-14.md` §3.7),
/// on the card: a table of the fewest cases gives each description its case, and an equal one the
/// same case, the table full or not; the next description is refused by the size of the table and its
/// setting, nothing grown. One destroyed as often as it was asked gives its case back, and one alone,
/// once the card is past it. On each path. Faults to be seen: the case of a sampler never given back
/// by the boundary; a case per request.
#[test]
fn a_full_table_of_samplers_names_its_setting() {
    for api in paths() {
        let mut options = draw::path_options(api);
        options.objects.table.sampler_slots = Some(SAMPLER_SLOTS_LOWEST);
        let Some(device) = open(&options) else {
            continue;
        };
        let descriptions: Vec<_> = distinct_samplers().collect();
        let (held, left) = descriptions.split_at(SAMPLER_SLOTS_LOWEST as usize);
        let make = |rank: usize| device.create_sampler(&left[rank]);
        let full = Err(GpuError::TableFull {
            table: "samplers",
            capacity: SAMPLER_SLOTS_LOWEST,
            setting: GpuTableSettings::SAMPLER_SLOTS_NAME,
        });
        let every = || -> Vec<_> {
            held.iter()
                .map(|desc| device.create_sampler(desc))
                .map(|made| made.unwrap_or_else(|error| panic!("{api:?}: a sampler: {error:?}")))
                .collect()
        };
        let made = every();
        assert_eq!(make(0), full, "{api:?}");
        assert_eq!(every(), made, "{api:?}: the same samplers, in a full table");
        assert_eq!(
            device.destroy(DeviceObject::Sampler(made[0])),
            Ok(()),
            "{api:?}: a use left"
        );
        assert_eq!(
            device.destroy(DeviceObject::Sampler(made[0])),
            Ok(()),
            "{api:?}"
        );
        let mut again = make(0);
        served_until(
            || device.serve_objects(),
            "the case of a sampler destroyed is given back",
            || {
                if again.is_err() {
                    again = make(0);
                }
                again.is_ok()
            },
        );
        assert_eq!(again.map(|sampler| sampler.index()), Ok(made[0].index()));
        assert_eq!(make(1), full, "{api:?}: one case was given back");
    }
}
