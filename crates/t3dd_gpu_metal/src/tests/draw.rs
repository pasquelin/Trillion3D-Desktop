//! Tests of the drawing and the compute of the realization through the layer (spec
//! `331-carte-graphique-metal-dessin-et-calcul` point 16; `151-gpu-decision-062-a-reprendre.md`
//! line 8 (c) and (d)): the device, the package of sealed test shaders read through the layer, and
//! the passes that draw and dispatch, which the sealed tests (`sealed_tests`) share; the check of
//! the declared accesses of the copies, which needs no shader; and the test of the allocations of
//! the drawing, run by the step `bridge-alloc`, outside `sealed_tests` so that no test runs twice
//! (`057-workspace-decision-049-validation.md` point 6 (c)).

use core::time::Duration;
use std::time::Instant;

use t3dd_base::test_support::TEST_WAIT_LIMIT;
use t3dd_gpu::conformance::{
    NO_TEST_SHADERS, SealedKernel, SealedRead, SealedShaders, TEST_SHADERS_VARIABLE, service_point,
};
use t3dd_gpu::{
    AccessMask, BackgroundRegion, BackgroundSubmit, BufferCopy, BufferId, BufferRange, BufferRef,
    BufferUsage, ColorAttachment, CommandTape, DeclaredAccess, DepthAttachment, DeviceObject,
    DeviceOptions, DrawArgs, GpuDevice, GpuError, GpuValidateSettings, LoadAction, MemoryKind,
    MetalApi, ObjectBackend as _, PassHeader, PassRecorder, PassRegion, PipelineDesc, PipelineId,
    PipelineState, QueueRole, ReadOutcome, ReadSource, RenderPassDesc, SkipReason, StageMask,
    StoreAction, SyncCut, TextureFormat, TextureId, TextureRegion, TextureUsage, ViewDesc,
    ViewResource,
};

use super::{
    AFTER_COLOUR, AFTER_COPY, Card, EXTENT, READ_SLOT_BYTES, READ_SLOTS, WARM_ROUNDS, account,
    buffer_desc, metal, name, open, reach, served_until,
};

/// Fixed (test): both paths of Metal, played in turn; a path the adapter does not take is said
/// skipped by `open`.
pub(crate) const BOTH_PATHS: [MetalApi; 2] = [MetalApi::Metal4, MetalApi::Metal3];

/// Fixed (test): the format of the targets of colour.
pub(crate) const COLOUR: TextureFormat = TextureFormat::Rgba8Unorm;

/// Fixed (test): the format of the targets of depth.
pub(crate) const DEPTH: TextureFormat = TextureFormat::Depth32Float;

/// Fixed (test): a colour the triangle is drawn in, and the texel it gives in [`COLOUR`], within
/// one step of rounding.
pub(crate) const TRIANGLE: ([f32; 4], [u8; 4]) = ([0.25, 0.5, 0.75, 1.0], [64, 128, 191, 255]);

/// Fixed (test): the clear of the targets of colour: black, opaque.
pub(crate) const BLACK: ([f32; 4], [u8; 4]) = ([0.0, 0.0, 0.0, 1.0], [0, 0, 0, 255]);

/// Fixed (test): the clear of the targets of depth, the farthest.
const FARTHEST: [f32; 4] = [1.0, 0.0, 0.0, 0.0];

/// Fixed (test): one triangle, one instance.
pub(crate) const ONE_TRIANGLE: DrawArgs = DrawArgs {
    vertex_count: 3,
    instance_count: 1,
    first_vertex: 0,
    first_instance: 0,
};

/// Fixed (test): the two triangles of the pair, one instance.
pub(crate) const TWO_TRIANGLES: DrawArgs = DrawArgs {
    vertex_count: 6,
    ..ONE_TRIANGLE
};

/// Fixed (format): the bytes of the arguments of one draw, four words.
pub(crate) const ONE_DRAW_BYTES: u64 = 16;

/// Fixed (format): the bytes of the arguments of a dispatch, three words.
pub(crate) const DISPATCH_BYTES: u64 = 12;

/// Fixed (test): the bytes of the buffers of arguments and of marks.
const ARGS_BYTES: u64 = 256;

/// The writes of the compute shaders made visible to the copies that follow.
pub(crate) const AFTER_COMPUTE: SyncCut = SyncCut::Stages {
    before: StageMask::COMPUTE,
    after: StageMask::COPY,
    before_access: AccessMask::SHADER_WRITE,
    after_access: AccessMask::COPY_READ,
};

/// The writes of the compute shaders made visible to the reading of indirect arguments.
pub(crate) const COMPUTE_TO_INDIRECT: SyncCut = SyncCut::Stages {
    before: StageMask::COMPUTE,
    after: StageMask::INDIRECT,
    before_access: AccessMask::SHADER_WRITE,
    after_access: AccessMask::INDIRECT_READ,
};

/// The copies written made visible to the compute shaders and to the reading of indirect
/// arguments that follow.
pub(crate) const COPY_TO_COMPUTE: SyncCut = SyncCut::Stages {
    before: StageMask::COPY,
    after: StageMask::COMPUTE.with(StageMask::INDIRECT),
    before_access: AccessMask::COPY_WRITE,
    after_access: AccessMask::SHADER_WRITE
        .with(AccessMask::SHADER_READ)
        .with(AccessMask::INDIRECT_READ),
};

/// The words of `floats`, as a block of pushed data lays them.
pub(crate) fn float_bytes(floats: [f32; 4]) -> [u8; 16] {
    let mut bytes = [0; 16];
    for (into, float) in bytes.chunks_mut(4).zip(floats) {
        into.copy_from_slice(&float.to_le_bytes());
    }
    bytes
}

/// The block of pushed data of a kernel: four words and the case of the buffer it writes, padded
/// to the block of the kernels.
pub(crate) fn kernel_bytes(words: [u32; 4], case: u32) -> [u8; 32] {
    let mut bytes = [0; 32];
    for (into, word) in bytes.chunks_mut(4).zip(words.into_iter().chain([case])) {
        into.copy_from_slice(&word.to_le_bytes());
    }
    bytes
}

/// The words of `bytes`, little-endian.
pub(crate) fn words_of(bytes: &[u8]) -> Vec<u32> {
    bytes
        .as_chunks::<4>()
        .0
        .iter()
        .map(|word| u32::from_le_bytes(*word))
        .collect()
}

/// Whether `read` holds the texels of a texture of [`EXTENT`], each `texel` within one step of
/// rounding.
pub(crate) fn near_texels(read: &[u8], texel: [u8; 4]) -> bool {
    let texels = usize::try_from(EXTENT[0] * EXTENT[1]).unwrap_or(0);
    read.len() == texels * texel.len()
        && read.chunks(texel.len()).all(|seen| {
            seen.iter()
                .zip(texel)
                .all(|(got, want)| got.abs_diff(want) <= 1)
        })
}

/// A device of Metal on one path, with what a draw needs: a ring of reading back, the upload ring
/// made, and the package of sealed test shaders, verified by the device.
pub(crate) struct DrawCard {
    pub(crate) card: Card,
    pub(crate) shaders: SealedShaders,
    pub(crate) api: MetalApi,
}

/// The package of `device`: `None`, said "skipped", without the variable or under another key;
/// a package asked for and unreadable fails the test, so that no test of the package passes
/// without having run (the test of the allocations included).
pub(crate) fn sealed_shaders(device: &GpuDevice) -> Option<SealedShaders> {
    match SealedShaders::read(device) {
        SealedRead::Read(shaders) => Some(shaders),
        SealedRead::Absent | SealedRead::OtherKey => {
            eprintln!("skipped: {NO_TEST_SHADERS}");
            None
        }
        SealedRead::Unreadable { what } => {
            panic!("{TEST_SHADERS_VARIABLE} names a package whose {what} is unreadable")
        }
    }
}

impl DrawCard {
    /// The device of `api` with `options`; `None`, said, without an adapter at the floor, without
    /// the path, or without the package.
    pub(crate) fn open_with(api: MetalApi, options: DeviceOptions) -> Option<Self> {
        let device = open(&DeviceOptions {
            metal_api: api,
            ..options
        })?;
        let shaders = sealed_shaders(&device)?;
        let ring = device
            .create_readback_ring(READ_SLOTS, READ_SLOT_BYTES)
            .unwrap_or_else(|error| panic!("a ring of reading back: {error:?}"));
        let card = Card {
            device,
            ring,
            textures: Vec::new(),
            buffers: Vec::new(),
        };
        // The service point of the module, played outside it: the upload ring made and its
        // background regions opened.
        served_until(
            || service_point(&card.device),
            "the upload ring is made",
            || {
                card.device.upload_ring().background_regions() > 0
                    && card.ring.is_ready(&card.device)
            },
        );
        Some(Self { card, shaders, api })
    }

    /// The device of `api` with the options by default.
    pub(crate) fn open(api: MetalApi) -> Option<Self> {
        Self::open_with(api, DeviceOptions::default())
    }

    /// The device.
    pub(crate) fn device(&self) -> &GpuDevice {
        &self.card.device
    }

    /// The pipeline `desc` describes, made now on the thread of the test: ready.
    pub(crate) fn pipeline(&self, desc: &PipelineDesc<'_>) -> PipelineId {
        let id = self.device().create_pipeline_now(desc);
        assert_eq!(
            self.device().pipeline_state(id),
            PipelineState::Ready,
            "{:?}: a pipeline is made",
            self.api
        );
        id
    }

    /// The pipeline of the triangle, for a target of [`COLOUR`].
    pub(crate) fn triangle(&self) -> PipelineId {
        self.pipeline(&self.shaders.triangle(COLOUR, name(), account()))
    }

    /// The pipeline of `kernel`.
    pub(crate) fn kernel(&self, kernel: SealedKernel) -> PipelineId {
        self.pipeline(&self.shaders.kernel(kernel, name(), account()))
    }

    /// A target of colour of [`EXTENT`], read back by a copy.
    pub(crate) fn target(&mut self) -> TextureId {
        self.card.texture(
            COLOUR,
            TextureUsage::RENDER_TARGET.with(TextureUsage::COPY_SOURCE),
        )
    }

    /// A target of depth of [`EXTENT`].
    pub(crate) fn depth_target(&mut self) -> TextureId {
        self.card.texture(DEPTH, TextureUsage::RENDER_TARGET)
    }

    /// A buffer of [`ARGS_BYTES`] of `usage`.
    pub(crate) fn buffer(&mut self, usage: BufferUsage) -> BufferId {
        self.sized_buffer(ARGS_BYTES, usage)
    }

    /// A buffer of `bytes` of `usage`.
    pub(crate) fn sized_buffer(&mut self, bytes: u64, usage: BufferUsage) -> BufferId {
        let buffer = self
            .card
            .device
            .create_buffer(&buffer_desc(bytes, MemoryKind::Device, usage), None)
            .unwrap_or_else(|error| panic!("a buffer: {error:?}"));
        self.card.buffers.push(buffer);
        buffer
    }

    /// The case of a view a shader writes `buffer` through, once `buffer` is resident.
    pub(crate) fn view(&self, buffer: BufferId) -> u32 {
        view_case(self.device(), buffer)
    }

    /// A background region of the upload ring leased now, service points while none is ready.
    pub(crate) fn lease(&self) -> BackgroundRegion<'_> {
        lease_of(self.device())
    }

    /// The tape of a render pass on `colors` and `depth`, its uploads in `region`, what `record`
    /// writes.
    pub(crate) fn render(
        &self,
        region: PassRegion,
        (colors, depth): (&[ColorAttachment], Option<DepthAttachment>),
        record: impl FnOnce(&mut PassRecorder<'_>),
    ) -> CommandTape {
        render_tape(
            self.device(),
            QueueRole::Main,
            region,
            (colors, depth),
            record,
        )
    }

    /// The tape of a pass of compute, its uploads in `region`, what `record` writes.
    pub(crate) fn compute(
        &self,
        region: PassRegion,
        record: impl FnOnce(&mut PassRecorder<'_>),
    ) -> CommandTape {
        compute_tape(self.device(), QueueRole::Main, region, record)
    }

    /// Submits `tapes` in the background on the main queue with the region `lease`, and waits for
    /// the card.
    pub(crate) fn submit(&self, tapes: &[&CommandTape], mut lease: BackgroundRegion<'_>) {
        let value = submit_leased(self.device(), tapes, &mut lease);
        reach(self.device(), QueueRole::Main, value);
        let _ = self.device().serve_objects();
    }

    /// The texels of the corner of [`EXTENT`] of `texture`, after its writes of colour.
    pub(crate) fn texels(&self, texture: TextureId) -> Vec<u8> {
        let (tape, ticket) = self.card.read_texture(AFTER_COLOUR, None, texture, COLOUR);
        self.card.run(&[&tape]);
        let (outcome, read) = self.card.read(ticket);
        assert_eq!(outcome, ReadOutcome::Ready, "{:?}: the texels", self.api);
        read
    }

    /// The first `words` words of `buffer`, after `cut`.
    pub(crate) fn buffer_words(&self, cut: SyncCut, buffer: BufferId, words: u64) -> Vec<u32> {
        let (tape, ticket) = read_buffer_tape(&self.card, QueueRole::Main, cut, (buffer, 0, words));
        self.card.run(&[&tape]);
        let (outcome, read) = self.card.read(ticket);
        assert_eq!(outcome, ReadOutcome::Ready, "{:?}: the words", self.api);
        words_of(&read)
    }
}

/// The case of a view a shader writes `buffer` through, made once `buffer` is resident.
pub(crate) fn view_case(device: &GpuDevice, buffer: BufferId) -> u32 {
    let view = ViewDesc {
        resource: ViewResource::Buffer(buffer),
        writable: true,
    };
    let deadline = Instant::now() + TEST_WAIT_LIMIT;
    loop {
        match device.create_view(&view) {
            Ok(view) => return view.index().0,
            Err(GpuError::NotResidentYet) if Instant::now() < deadline => {
                let _ = device.serve_objects();
                std::thread::yield_now();
            }
            Err(error) => panic!("a view: {error:?}"),
        }
    }
}

/// A background region of the upload ring of `device` leased now, service points while none is
/// ready, at most [`TEST_WAIT_LIMIT`].
pub(crate) fn lease_of(device: &GpuDevice) -> BackgroundRegion<'_> {
    let deadline = Instant::now() + TEST_WAIT_LIMIT;
    loop {
        match device.begin_background_region() {
            Ok(lease) => return lease,
            Err(GpuError::UploadRegionBusy { .. }) if Instant::now() < deadline => {
                let _ = service_point(device);
                std::thread::yield_now();
            }
            Err(error) => panic!("a background region: {error:?}"),
        }
    }
}

/// `tapes` submitted in the background on the main queue with `lease`, while the pools of the
/// background run short, at most [`TEST_WAIT_LIMIT`]: the value of the submission.
pub(crate) fn submit_leased(
    device: &GpuDevice,
    tapes: &[&CommandTape],
    lease: &mut BackgroundRegion<'_>,
) -> u64 {
    let deadline = Instant::now() + TEST_WAIT_LIMIT;
    let submitted = loop {
        match device.submit_background(QueueRole::Main, tapes, &[], Some(&mut *lease)) {
            Err(GpuError::PoolExhausted { .. }) if Instant::now() < deadline => {
                let _ = device.serve_objects();
                std::thread::yield_now();
            }
            submitted => break submitted,
        }
    };
    let Ok(BackgroundSubmit::Submitted(point)) = submitted else {
        panic!("the tapes are submitted: {submitted:?}");
    };
    point.value
}

/// The tape of a render pass on `role` of `device`.
pub(crate) fn render_tape(
    device: &GpuDevice,
    role: QueueRole,
    region: PassRegion,
    (colors, depth): (&[ColorAttachment], Option<DepthAttachment>),
    record: impl FnOnce(&mut PassRecorder<'_>),
) -> CommandTape {
    let pass = RenderPassDesc {
        colors,
        depth,
        resumes: false,
        suspends: false,
    };
    let mut recorder = device
        .begin_render(&pass, &PassHeader::on(1, role, region))
        .unwrap_or_else(|error| panic!("a render pass: {error:?}"));
    record(&mut recorder);
    recorder
        .finish()
        .unwrap_or_else(|error| panic!("a pass ends: {error:?}"))
}

/// The tape of a pass of compute on `role` of `device`.
pub(crate) fn compute_tape(
    device: &GpuDevice,
    role: QueueRole,
    region: PassRegion,
    record: impl FnOnce(&mut PassRecorder<'_>),
) -> CommandTape {
    let mut recorder = device
        .begin_compute(&PassHeader::on(3, role, region))
        .unwrap_or_else(|error| panic!("a pass of compute: {error:?}"));
    record(&mut recorder);
    recorder
        .finish()
        .unwrap_or_else(|error| panic!("a pass ends: {error:?}"))
}

/// The tape of a pass of copies on `role` of `device`.
pub(crate) fn copies_tape(
    device: &GpuDevice,
    role: QueueRole,
    region: PassRegion,
    record: impl FnOnce(&mut PassRecorder<'_>),
) -> CommandTape {
    let mut recorder = device
        .begin_copy(&PassHeader::on(2, role, region))
        .unwrap_or_else(|error| panic!("a pass of copies: {error:?}"));
    record(&mut recorder);
    recorder
        .finish()
        .unwrap_or_else(|error| panic!("a pass ends: {error:?}"))
}

/// A pass of copies on `role` of `card` that reads back `words` words of `buffer` from `offset`,
/// after `cut`: the tape and its ticket.
pub(crate) fn read_buffer_tape(
    card: &Card,
    role: QueueRole,
    cut: SyncCut,
    (buffer, offset, words): (BufferId, u64, u64),
) -> (CommandTape, t3dd_gpu::ReadTicket) {
    let mut ticket = None;
    let tape = copies_tape(&card.device, role, PassRegion::without(), |pass| {
        pass.cuts(&[cut]);
        ticket = Some(
            pass.read_back(
                &card.ring,
                ReadSource::Buffer(BufferRange {
                    buffer: BufferRef::Buffer(buffer),
                    offset,
                    bytes: words * 4,
                }),
            )
            .unwrap_or_else(|error| panic!("a read back: {error:?}")),
        );
    });
    (tape, ticket.unwrap_or_else(|| panic!("a ticket")))
}

/// Uploads `bytes` in `pass` and copies them to `buffer` at `offset`.
pub(crate) fn upload_into(
    pass: &mut PassRecorder<'_>,
    buffer: BufferId,
    offset: u64,
    bytes: &[u8],
) {
    let from = pass
        .upload(bytes.len(), &mut |slice| {
            // The slice holds exactly the bytes asked: the write is never refused.
            let _ = slice.write(0, bytes);
        })
        .unwrap_or_else(|error| panic!("an upload: {error:?}"));
    pass.copy_buffer(&BufferCopy {
        from,
        to: buffer,
        to_offset: offset,
    });
}

/// The attachment of colour of `target`, cleared to `clear`, stored.
pub(crate) const fn cleared(target: TextureId, clear: [f32; 4]) -> ColorAttachment {
    ColorAttachment {
        target: TextureRegion::corner(target),
        load: LoadAction::Clear(clear),
        store: StoreAction::Store,
    }
}

/// The attachment of depth of `target`, cleared to the farthest, not stored.
pub(crate) const fn depth_cleared(target: TextureId) -> DepthAttachment {
    DepthAttachment {
        target: TextureRegion::corner(target),
        load: LoadAction::Clear(FARTHEST),
        store: StoreAction::DontCare,
    }
}

/// The range of `bytes` bytes of `buffer` from `offset`.
pub(crate) const fn range(buffer: BufferId, offset: u64, bytes: u64) -> BufferRange {
    BufferRange {
        buffer: BufferRef::Buffer(buffer),
        offset,
        bytes,
    }
}

/// `undeclared_direct_access_is_skipped` on Metal (`gpu.md` §3.9, "Ce que l'encodage vérifie en
/// plus"; amendment 10 line 222 (9) (b); `151-gpu-decision-062-a-reprendre.md` line 8 (d)), as on
/// the reference: a pass that declares a source read and a target written encodes its copy
/// between them; a copy into a buffer it did not declare, and a fill of the source it declared
/// read alone, are skipped and said (`gpu.access_undeclared`, naming the resource), nothing
/// written to them. With `gpu.validate.declared_accesses` off, nothing is tested. On each path.
/// Fault seen failing: the test of the declaration taken out of the copies of buffers, the copy
/// into the buffer not declared runs.
#[test]
fn undeclared_direct_access_is_skipped() {
    /// Fixed (test): the words of the seed and of the fill, four bytes alike, as Metal fills.
    const SEED: u32 = 0x0303_0303;
    const SOURCE: u32 = 0x0505_0505;
    const FILL: u32 = 0x0909_0909;
    /// Fixed (test): the bytes of the three buffers.
    const BYTES: u64 = 16;
    let off = || DeviceOptions {
        validate: GpuValidateSettings {
            declared_accesses: false,
            ..GpuValidateSettings::default()
        },
        ..DeviceOptions::default()
    };
    for api in BOTH_PATHS {
        for (options, tested) in [(DeviceOptions::default(), true), (off(), false)] {
            let Some(device) = open(&DeviceOptions {
                metal_api: api,
                ..options
            }) else {
                continue;
            };
            let ring = device
                .create_readback_ring(READ_SLOTS, READ_SLOT_BYTES)
                .unwrap_or_else(|error| panic!("a ring of reading back: {error:?}"));
            let mut card = Card {
                device,
                ring,
                textures: Vec::new(),
                buffers: Vec::new(),
            };
            let both = BufferUsage::COPY_SOURCE.with(BufferUsage::COPY_DESTINATION);
            let [source, target, other] = [(); 3].map(|()| {
                let buffer = card
                    .device
                    .create_buffer(&buffer_desc(BYTES, MemoryKind::Device, both), None)
                    .unwrap_or_else(|error| panic!("a buffer: {error:?}"));
                card.buffers.push(buffer);
                buffer
            });
            card.settle();
            let seed = copies_tape(
                &card.device,
                QueueRole::Main,
                PassRegion::without(),
                |pass| {
                    pass.fill_buffer(range(source, 0, BYTES), SOURCE);
                    pass.fill_buffer(range(target, 0, BYTES), SEED);
                    pass.fill_buffer(range(other, 0, BYTES), SEED);
                },
            );
            card.run(&[&seed]);
            let accesses = [
                DeclaredAccess {
                    resource: DeviceObject::Buffer(source),
                    stages: StageMask::COPY,
                    accesses: AccessMask::COPY_READ,
                    writes: false,
                },
                DeclaredAccess {
                    resource: DeviceObject::Buffer(target),
                    stages: StageMask::COPY,
                    accesses: AccessMask::COPY_WRITE,
                    writes: true,
                },
            ];
            let header = PassHeader {
                accesses: &accesses,
                ..PassHeader::main(2, PassRegion::without())
            };
            let record = || {
                let mut pass = card
                    .device
                    .begin_copy(&header)
                    .unwrap_or_else(|error| panic!("a pass of copies: {error:?}"));
                pass.cuts(&[AFTER_COPY]);
                pass.copy_buffer(&BufferCopy {
                    from: range(source, 0, BYTES),
                    to: target,
                    to_offset: 0,
                });
                pass.copy_buffer(&BufferCopy {
                    from: range(source, 0, BYTES),
                    to: other,
                    to_offset: 0,
                });
                pass.fill_buffer(range(source, 0, BYTES), FILL);
                pass.finish()
                    .unwrap_or_else(|error| panic!("a pass ends: {error:?}"))
            };
            let report = metal(&card.device).encode_report(
                &[&record()],
                &card.device.handles(),
                card.device.queues().native(QueueRole::Main),
            );
            let _ = metal(&card.device).service();
            card.run(&[&record()]);
            let words = |buffer| {
                let (tape, ticket) =
                    read_buffer_tape(&card, QueueRole::Main, AFTER_COPY, (buffer, 0, BYTES / 4));
                card.run(&[&tape]);
                let (outcome, read) = card.read(ticket);
                assert_eq!(outcome, ReadOutcome::Ready);
                words_of(&read)
            };
            let every = |seen: Vec<u32>, word| seen.iter().all(|seen| *seen == word);
            if tested {
                assert_eq!(report.skipped[SkipReason::Faulty.rank()], 2, "{api:?}");
                assert_eq!(
                    report.first_skip,
                    Some(GpuError::AccessUndeclared {
                        resource: Some(DeviceObject::Buffer(other))
                    }),
                    "{api:?}"
                );
                assert!(
                    every(words(target), SOURCE),
                    "{api:?}: the declared copy ran"
                );
                assert!(
                    every(words(other), SEED),
                    "{api:?}: the copy not declared wrote nothing"
                );
                assert!(
                    every(words(source), SOURCE),
                    "{api:?}: the fill of a source read wrote nothing"
                );
            } else {
                assert_eq!(report.skipped, [0; SkipReason::COUNT], "{api:?}: off");
                assert!(every(words(other), SOURCE), "{api:?}: off, the copy ran");
                assert!(every(words(source), FILL), "{api:?}: off, the fill ran");
            }
        }
    }
}

/// Fixed (test): the service points between two rounds of the test of the allocations.
const SETTLE: Duration = Duration::from_millis(20);

/// `encoding_draws_allocates_nothing_once_warm` (`151-gpu-decision-062-a-reprendre.md` line 8 (d);
/// spec `331-carte-graphique-metal-dessin-et-calcul` point 16): once warm, the submission of a
/// round that draws allocates nothing: a pass of compute (the pose of a kernel, its pushed data,
/// a dispatch, then an indirect dispatch), then a render pass (the pose of the triangle, its pushed
/// data, a draw, an indirect draw of one draw), each encoded with none skipped, submitted, the
/// value read. Its pipelines are made before the count opens, from the package verified for real
/// (`151-gpu-decision-062-a-reprendre.md` line 7). On each path. As the other tests of the
/// allocations of this crate, it runs without the debug assertions, in the step `bridge-alloc`,
/// where `objc2` checks no message; run with them, it falls rather than count nothing.
#[test]
#[ignore = "run by the step bridge-alloc of tools/check.sh, without debug assertions"]
fn encoding_draws_allocates_nothing_once_warm() {
    if cfg!(debug_assertions) {
        panic!(
            "objc2 checks every message under debug assertions, which allocates: run under the profile bridge-alloc"
        );
    }
    for api in BOTH_PATHS {
        let Some(mut draw) = DrawCard::open(api) else {
            continue;
        };
        let target = draw.target();
        let written = BufferUsage::SHADER_WRITE
            .with(BufferUsage::INDIRECT)
            .with(BufferUsage::COPY_DESTINATION);
        let (args, marks) = (draw.buffer(written), draw.buffer(written));
        draw.card.settle();
        let (args_case, marks_case) = (draw.view(args), draw.view(marks));
        let (triangle, write_args, mark_groups) = (
            draw.triangle(),
            draw.kernel(SealedKernel::WriteArgs),
            draw.kernel(SealedKernel::MarkGroups),
        );
        let record = |draw: &DrawCard, region: PassRegion| -> [CommandTape; 2] {
            let compute = draw.compute(region, |pass| {
                let posed = pass.set_pipeline(write_args);
                assert_eq!(posed, Ok(()));
                let pushed = pass.push_data(&kernel_bytes([3, 1, 1, 0], args_case));
                assert_eq!(pushed, Ok(()));
                pass.dispatch([1, 1, 1]);
                let posed = pass.set_pipeline(mark_groups);
                assert_eq!(posed, Ok(()));
                let pushed = pass.push_data(&kernel_bytes([1, 0, 0, 0], marks_case));
                assert_eq!(pushed, Ok(()));
                pass.dispatch_indirect(range(args, 0, DISPATCH_BYTES));
            });
            let render = draw.render(region, (&[cleared(target, BLACK.0)], None), |pass| {
                pass.cuts(&[COMPUTE_TO_INDIRECT]);
                let posed = pass.set_pipeline(triangle);
                assert_eq!(posed, Ok(()));
                let pushed = pass.push_data(&float_bytes(TRIANGLE.0));
                assert_eq!(pushed, Ok(()));
                pass.draw(&ONE_TRIANGLE);
                pass.draw_one_indirect(range(args, 0, ONE_DRAW_BYTES));
            });
            [compute, render]
        };
        // Every command encoded, none skipped: what is counted below is the path itself.
        {
            let lease = draw.lease();
            let tapes = record(&draw, lease.pass_region());
            let report = metal(draw.device()).encode_report(
                &[&tapes[0], &tapes[1]],
                &draw.device().handles(),
                draw.device().queues().native(QueueRole::Main),
            );
            assert!(
                report.skipped.iter().all(|skipped| *skipped == 0) && report.refused.is_none(),
                "{api:?}: {report:?}"
            );
            drop(lease);
            let _ = metal(draw.device()).service();
        }
        // Warmed: the parts of the batches of a pool made at its first opening, the reservoir
        // grown, each pool back after its round.
        for _ in 0..WARM_ROUNDS {
            let lease = draw.lease();
            let tapes = record(&draw, lease.pass_region());
            draw.submit(&[&tapes[0], &tapes[1]], lease);
            let settled = Instant::now();
            while settled.elapsed() < SETTLE {
                let _ = service_point(draw.device());
                std::thread::yield_now();
            }
        }
        let mut lease = draw.lease();
        let tapes = record(&draw, lease.pass_region());
        let mut submitted = None;
        let counted = allocation_counter::measure(|| {
            submitted = Some(draw.device().submit_background(
                QueueRole::Main,
                &[&tapes[0], &tapes[1]],
                &[],
                Some(&mut lease),
            ));
            let _ = draw.device().completed(QueueRole::Main);
        });
        let Some(Ok(BackgroundSubmit::Submitted(point))) = submitted else {
            panic!("{api:?}: the round is submitted: {submitted:?}");
        };
        reach(draw.device(), QueueRole::Main, point.value);
        assert_eq!(
            counted.count_total, 0,
            "{api:?}: the allocations of a round"
        );
        assert!(
            near_texels(&draw.texels(target), TRIANGLE.1),
            "{api:?}: the round drew"
        );
    }
}
