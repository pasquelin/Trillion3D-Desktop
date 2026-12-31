//! Tests of the drawing and the compute of the realization through the layer (spec
//! `331-carte-graphique-metal-dessin-et-calcul` point 16): the device, the package of sealed test
//! shaders read through the layer, and the passes that draw and dispatch, which the sealed tests
//! (`sealed_tests`) share; the check of the declared accesses of the copies, which needs no shader;
//! and the test of the allocations of the drawing, run by the step `bridge-alloc`, outside
//! `sealed_tests` so that no test runs twice
//! (`docs/specs/P1-coeur-du-moteur/008-modules-et-compilation/amendements/048-le-sceau-des-shaders-d-essai-dev-test-shaders-seal-la-cle.md`
//! point 6 (c)).

use std::time::Instant;

use t3dd_base::test_support::TEST_WAIT_LIMIT;
use t3dd_gpu::conformance::{
    KERNEL_PUSH_BYTES, NO_TEST_SHADERS, SealedKernel, SealedRead, SealedShaders,
    TEST_SHADERS_VARIABLE, TRIANGLE_PUSH_BYTES, service_point,
};
use t3dd_gpu::{
    AccessMask, BackgroundRegion, BackgroundSubmit, BufferCopy, BufferId, BufferRange, BufferRef,
    BufferUsage, COPY_INSIDE_RENDER_PASS, ColorAttachment, CommandTape, DRAW_ARGS_BYTES,
    DRAW_WITHOUT_PIPELINE, DeclaredAccess, DepthAttachment, DeviceObject, DeviceOptions, DrawArgs,
    GpuDevice, GpuError, GpuTapeSettings, GpuUploadSettings, GpuValidateSettings, INDIRECT_ALIGN,
    IndirectBatch, LoadAction, MetalApi, PassHeader, PassKinds, PassRecorder, PassRegion,
    PipelineDesc, PipelineId, PipelineState, QueueRole, ReadOutcome, ReadSource, ReadTicket,
    ReadbackRing, RenderPassDesc, SkipReason, StageMask, StoreAction, SyncCut, TextureFormat,
    TextureId, TextureRegion, TextureUsage, ViewDesc, ViewResource,
};

use crate::encode_draw::{CONTINUED, ENTRIES, REFUSE_REOPENING, SPLITS};

use super::{
    AFTER_COLOUR, AFTER_COPY, Card, SECOND, WARM_ROUNDS, account, all_texels, encode_alone, name,
    paths, reach, run_tapes, served_until, settle_service_points,
};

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

/// Fixed (format): the bytes of the arguments of a dispatch, three words.
pub(crate) const DISPATCH_BYTES: u64 = 12;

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

/// The words of `floats`, as a block of pushed data lays them.
pub(crate) fn float_bytes(floats: [f32; 4]) -> [u8; TRIANGLE_PUSH_BYTES as usize] {
    let mut bytes = [0; TRIANGLE_PUSH_BYTES as usize];
    for (into, float) in bytes.chunks_mut(4).zip(floats) {
        into.copy_from_slice(&float.to_le_bytes());
    }
    bytes
}

/// The block of pushed data of a kernel: four words and the case of the buffer it writes, padded
/// to the block of the kernels.
pub(crate) fn kernel_bytes(words: [u32; 4], case: u32) -> [u8; KERNEL_PUSH_BYTES as usize] {
    let mut bytes = [0; KERNEL_PUSH_BYTES as usize];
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
        SealedRead::Read(shaders) => Some(*shaders),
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
    /// The device of `api` with the options by default; `None`, said, without an adapter at the
    /// floor, without the path, or without the package.
    pub(crate) fn open(api: MetalApi) -> Option<Self> {
        Self::with(path_options(api))
    }

    /// The device of `options`; `None`, said, as [`Self::open`].
    pub(crate) fn with(options: DeviceOptions) -> Option<Self> {
        let api = options.metal_api;
        let card = Card::with(&options)?;
        let shaders = sealed_shaders(&card.device)?;
        card.wait_upload_ring();
        Some(Self { card, shaders, api })
    }

    /// The device.
    pub(crate) fn device(&self) -> &GpuDevice {
        &self.card.device
    }

    /// The pipeline `desc` describes, made now on the thread of the test: ready.
    pub(crate) fn pipeline(&self, desc: &PipelineDesc<'_>) -> PipelineId {
        ready_pipeline(self.device(), desc)
    }

    /// The pipeline of the triangle, for a target of [`COLOUR`].
    pub(crate) fn triangle(&self) -> PipelineId {
        self.pipeline(&self.shaders.triangle(COLOUR, name(), account()))
    }

    /// The pipeline of `kernel`.
    pub(crate) fn kernel(&self, kernel: SealedKernel) -> PipelineId {
        self.pipeline(&self.shaders.kernel(kernel, name(), account()))
    }

    /// A target of colour of [`EXTENT`](super::EXTENT), read back by a copy.
    pub(crate) fn target(&mut self) -> TextureId {
        self.card.texture(
            COLOUR,
            TextureUsage::RENDER_TARGET.with(TextureUsage::COPY_SOURCE),
        )
    }

    /// A target of depth of [`EXTENT`](super::EXTENT).
    pub(crate) fn depth_target(&mut self) -> TextureId {
        self.card.texture(DEPTH, TextureUsage::RENDER_TARGET)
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
    pub(crate) fn submit(&self, tapes: &[&CommandTape], lease: BackgroundRegion<'_>) {
        run_tapes(self.device(), tapes, Some(lease));
    }

    /// The texels of the corner of [`EXTENT`](super::EXTENT) of `texture`, after its writes of
    /// colour.
    pub(crate) fn texels(&self, texture: TextureId) -> Vec<u8> {
        let (tape, ticket) = self.card.read_texture(AFTER_COLOUR, None, texture, COLOUR);
        self.card.run(&[&tape]);
        let (outcome, read) = self.card.read(ticket);
        assert_eq!(outcome, ReadOutcome::Ready, "{:?}: the texels", self.api);
        read
    }
}

/// The options by default on the path `api`.
pub(crate) fn path_options(api: MetalApi) -> DeviceOptions {
    DeviceOptions {
        metal_api: api,
        ..DeviceOptions::default()
    }
}

impl Card {
    /// The device of `api` with the options by default; `None`, said, as [`Card::with`].
    pub(crate) fn on(api: MetalApi) -> Option<Self> {
        Self::with(&path_options(api))
    }

    /// Service points until the upload ring is made, its background regions opened, and the ring
    /// of reading back ready: the service point of the module, played outside it.
    pub(crate) fn wait_upload_ring(&self) {
        served_until(
            || service_point(&self.device),
            "the upload ring is made",
            || {
                self.device.upload_ring().background_regions() > 0
                    && self.ring.is_ready(&self.device)
            },
        );
    }

    /// The first `words` words of `buffer`, after `cut`.
    pub(crate) fn buffer_words(&self, cut: SyncCut, buffer: BufferId, words: u64) -> Vec<u32> {
        let (tape, ticket) = read_buffer_tape(
            &self.device,
            &self.ring,
            &[cut],
            range(buffer, 0, words * 4),
        );
        self.run(&[&tape]);
        let (outcome, read) = self.read(ticket);
        assert_eq!(outcome, ReadOutcome::Ready, "the words");
        words_of(&read)
    }
}

/// The pipeline `desc` describes, made now on `device` on the thread of the test: ready.
pub(crate) fn ready_pipeline(device: &GpuDevice, desc: &PipelineDesc<'_>) -> PipelineId {
    let id = device.create_pipeline_now(desc);
    assert_eq!(
        device.pipeline_state(id),
        PipelineState::Ready,
        "a pipeline is made"
    );
    id
}

/// The case of a view a shader writes `buffer` through, made once `buffer` is resident.
pub(crate) fn view_case(device: &GpuDevice, buffer: BufferId) -> u32 {
    case_of(
        device,
        ViewDesc {
            resource: ViewResource::Buffer(buffer),
            writable: true,
        },
    )
}

/// The case of `view`, made once its resource is resident.
pub(crate) fn case_of(device: &GpuDevice, view: ViewDesc) -> u32 {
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

/// A pass of copies of the main queue of `device` that reads `from` back into `ring`, after `cuts`:
/// the tape and its ticket.
pub(crate) fn read_buffer_tape(
    device: &GpuDevice,
    ring: &ReadbackRing,
    cuts: &[SyncCut],
    from: BufferRange,
) -> (CommandTape, ReadTicket) {
    let mut ticket = None;
    let tape = copies_tape(device, QueueRole::Main, PassRegion::without(), |pass| {
        pass.cuts(cuts);
        ticket = Some(
            pass.read_back(ring, ReadSource::Buffer(from))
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

/// `undeclared_direct_access_is_skipped` on Metal
/// (`docs/specs/P2-fenetre-carte-graphique-et-affichage/010-carte-graphique/001-gpu-sommaire-et-validation.md`
/// §3.9, "Ce que l'encodage vérifie en plus";
/// `docs/specs/P2-fenetre-carte-graphique-et-affichage/010-carte-graphique/042-gpu-suite-metal-pont-l1-frontiere-metal.md`
/// §14, lot `metal-dessin`), as on the reference: a pass that declares a source read and a target
/// written encodes its copy between them; a copy into a buffer it did not declare, and a fill of
/// the source it declared read alone, are skipped and said (`gpu.access_undeclared`, naming the
/// resource), nothing written to them. With `gpu.validate.declared_accesses` off, nothing is
/// tested. On each path. Fault seen failing: the test of the declaration taken out of the copies of
/// buffers, the copy into the buffer not declared runs.
#[test]
fn undeclared_direct_access_is_skipped() {
    /// Fixed (test): the words of the seed and of the fill, four bytes alike, as Metal fills.
    const SEED: u32 = 0x0303_0303;
    const SOURCE: u32 = 0x0505_0505;
    const FILL: u32 = 0x0909_0909;
    /// Fixed (test): the bytes filled, copied and read in each of the three buffers.
    const BYTES: u64 = 16;
    let off = || DeviceOptions {
        validate: GpuValidateSettings {
            declared_accesses: false,
            ..GpuValidateSettings::default()
        },
        ..DeviceOptions::default()
    };
    for api in paths() {
        for (options, tested) in [(DeviceOptions::default(), true), (off(), false)] {
            let Some(mut card) = Card::with(&DeviceOptions {
                metal_api: api,
                ..options
            }) else {
                continue;
            };
            let both = BufferUsage::COPY_SOURCE.with(BufferUsage::COPY_DESTINATION);
            let [source, target, other] = [(); 3].map(|()| card.buffer(both));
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
            let accesses = copy_declared(source, target);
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
                // The copies read `source` before the fill writes it.
                pass.cuts(&[AFTER_COPY]);
                pass.fill_buffer(range(source, 0, BYTES), FILL);
                pass.finish()
                    .unwrap_or_else(|error| panic!("a pass ends: {error:?}"))
            };
            let report = encode_alone(&card.device, &[&record()]);
            card.run(&[&record()]);
            let words = |buffer| card.buffer_words(AFTER_COPY, buffer, BYTES / 4);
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

/// A pass that declares its target alone copies what it uploaded there, on each path, as on the
/// reference: the upload ring is never declared. Fault to see failing: the ring tested as the other
/// resources, the copy skipped.
#[test]
fn a_pass_reads_its_own_uploads_undeclared() {
    for api in paths() {
        let Some(mut card) = Card::with(&DeviceOptions {
            metal_api: api,
            ..DeviceOptions::default()
        }) else {
            continue;
        };
        let target = card.buffer(BufferUsage::COPY_SOURCE.with(BufferUsage::COPY_DESTINATION));
        card.settle();
        let lease = lease_of(&card.device);
        let [_, written] = copy_declared(target, target);
        let accesses = [written];
        let header = PassHeader {
            accesses: &accesses,
            ..PassHeader::main(2, lease.pass_region())
        };
        let mut pass = card
            .device
            .begin_copy(&header)
            .unwrap_or_else(|error| panic!("a pass of copies: {error:?}"));
        upload_into(&mut pass, target, 0, &[7; 16]);
        let tape = pass
            .finish()
            .unwrap_or_else(|error| panic!("a pass ends: {error:?}"));
        run_tapes(&card.device, &[&tape], Some(lease));
        let words = card.buffer_words(AFTER_COPY, target, 4);
        assert_eq!(words, [0x0707_0707; 4], "{api:?}");
    }
}

/// The upload ring alone is read without being declared, on each path, as on the reference: the
/// same copy, from a buffer the pass does not declare, is refused and names that buffer. Fault to
/// see failing: every read let through as those of the ring, nothing is skipped.
#[test]
fn only_the_upload_ring_is_read_undeclared() {
    for api in paths() {
        let Some(mut card) = Card::with(&DeviceOptions {
            metal_api: api,
            ..DeviceOptions::default()
        }) else {
            continue;
        };
        let both = BufferUsage::COPY_SOURCE.with(BufferUsage::COPY_DESTINATION);
        let [source, target] = [(); 2].map(|()| card.buffer(both));
        card.settle();
        let [_, written] = copy_declared(target, target);
        let accesses = [written];
        let header = PassHeader {
            accesses: &accesses,
            ..PassHeader::main(2, PassRegion::without())
        };
        let mut pass = card
            .device
            .begin_copy(&header)
            .unwrap_or_else(|error| panic!("a pass of copies: {error:?}"));
        pass.copy_buffer(&BufferCopy {
            from: range(source, 0, 16),
            to: target,
            to_offset: 0,
        });
        let tape = pass
            .finish()
            .unwrap_or_else(|error| panic!("a pass ends: {error:?}"));
        let report = encode_alone(&card.device, &[&tape]);
        assert_eq!(report.skipped[SkipReason::Faulty.rank()], 1, "{api:?}");
        assert_eq!(
            report.first_skip,
            Some(GpuError::AccessUndeclared {
                resource: Some(DeviceObject::Buffer(source))
            }),
            "{api:?}"
        );
    }
}

/// `a_draw_without_a_pipeline_is_skipped` on Metal (spec
/// `331-carte-graphique-metal-dessin-et-calcul` point 12), as on the reference: every draw in a
/// render pass with no pipeline posed, and every draw outside a render pass, is skipped and
/// counted `Faulty` at its encoding by the one refusal the reference gives
/// (`DRAW_WITHOUT_PIPELINE`), the draws this lot does not encode included. No shader needed:
/// nothing draws. On each path. Fault seen failing: the direct draw refused by the boundary under
/// another message, the batches and the mesh draw skipped by their path.
#[test]
fn a_draw_without_a_pipeline_is_skipped() {
    for api in paths() {
        let Some(mut card) = Card::on(api) else {
            continue;
        };
        let args = card.buffer(BufferUsage::INDIRECT);
        let target = card.texture(COLOUR, TextureUsage::RENDER_TARGET);
        card.settle();
        let batch = IndirectBatch {
            args: range(args, 0, DRAW_ARGS_BYTES),
            count: range(args, 0, INDIRECT_ALIGN),
            max_count: 1,
            stride: t3dd_base::saturated_u32_of(DRAW_ARGS_BYTES),
        };
        let draw_all = |recorder: &mut PassRecorder<'_>| {
            recorder.draw(&ONE_TRIANGLE);
            recorder.draw_one_indirect(range(args, 0, DRAW_ARGS_BYTES));
            recorder.draw_indirect(&batch);
            recorder.draw_mesh([1, 1, 1]);
            recorder.draw_mesh_indirect(&batch);
        };
        let colors = [cleared(target, BLACK.0)];
        let unposed = render_tape(
            &card.device,
            QueueRole::Main,
            PassRegion::without(),
            (&colors, None),
            draw_all,
        );
        let copies = copies_tape(
            &card.device,
            QueueRole::Main,
            PassRegion::without(),
            draw_all,
        );
        let compute = compute_tape(
            &card.device,
            QueueRole::Main,
            PassRegion::without(),
            draw_all,
        );
        for (what, tape) in [
            ("a render pass", &unposed),
            ("a pass of copies", &copies),
            ("a pass of compute", &compute),
        ] {
            let report = encode_alone(&card.device, &[tape]);
            assert_eq!(
                (report.skipped[SkipReason::Faulty.rank()], report.first_skip),
                (5, Some(DRAW_WITHOUT_PIPELINE)),
                "{api:?}: {what}: {report:?}"
            );
        }
    }
}

/// The accesses of a pass of copies that reads `source` and writes `target`.
fn copy_declared(source: BufferId, target: BufferId) -> [DeclaredAccess; 2] {
    [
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
    ]
}

/// The access of a render pass that writes `target` as its colour.
fn colour_written(target: TextureId) -> DeclaredAccess {
    DeclaredAccess {
        resource: DeviceObject::Texture(target),
        stages: StageMask::COLOR_OUTPUT,
        accesses: AccessMask::COLOR_WRITE,
        writes: true,
    }
}

/// `a_declaration_lives_only_for_its_tape` (spec `331-carte-graphique-metal-dessin-et-calcul`
/// point 10): the declaration of a tape is given to the boundary just before its pass opens, so
/// that a tape whose pass never opens leaves nothing armed for the next one. A render pass that
/// declares one target and names another made without the use of a render target is skipped
/// before the boundary opens it; the render pass that follows declares nothing and opens. On each
/// path. Fault seen failing: the declaration armed at the start of the first tape kept for the
/// second, whose target it does not hold.
#[test]
fn a_declaration_lives_only_for_its_tape() {
    for api in paths() {
        let Some(mut card) = Card::on(api) else {
            continue;
        };
        let declared = card.texture(COLOUR, TextureUsage::RENDER_TARGET);
        let unattachable = card.texture(COLOUR, TextureUsage::SHADER_READ);
        let target = card.texture(COLOUR, TextureUsage::RENDER_TARGET);
        card.settle();
        let accesses = [colour_written(declared)];
        let header = PassHeader {
            accesses: &accesses,
            ..PassHeader::main(1, PassRegion::without())
        };
        let colors = [cleared(unattachable, BLACK.0)];
        let pass = RenderPassDesc {
            colors: &colors,
            depth: None,
            resumes: false,
            suspends: false,
        };
        let refused = card
            .device
            .begin_render(&pass, &header)
            .and_then(PassRecorder::finish)
            .unwrap_or_else(|error| panic!("a render pass: {error:?}"));
        let opened = card.render(&[cleared(target, BLACK.0)]);
        let report = encode_alone(&card.device, &[&refused, &opened]);
        assert_eq!(
            (report.commands, report.skipped[SkipReason::Faulty.rank()]),
            (1, 1),
            "{api:?}: {report:?}"
        );
    }
}

/// `a_declaration_past_the_place_of_its_list_skips_its_pass` on Metal (spec
/// `331-carte-graphique-metal-dessin-et-calcul` point 10): the room of a case holds the place of
/// the accesses of a list, `gpu.tape.tapes_per_image` times `gpu.validate.declared_per_pass`, which
/// its passes share. With one access a pass, a pass of copies that declares its source and its
/// target copies and fills, nothing skipped; so does a pass that declares the whole place. With one
/// access more than the place, the pass is recorded whole and skipped at its encoding, each command
/// counted `gpu.table_full`, as on the reference. On each path. Fault seen failing: the pass of two
/// accesses, past one access a pass, was skipped.
#[test]
fn a_declaration_past_the_place_of_its_list_skips_its_pass() {
    let tapes = *GpuTapeSettings::TAPES_PER_IMAGE_RANGE.start();
    let place = usize::try_from(tapes).unwrap_or(usize::MAX);
    for api in paths() {
        let mut options = DeviceOptions {
            metal_api: api,
            validate: GpuValidateSettings {
                declared_per_pass: 1,
                ..GpuValidateSettings::default()
            },
            ..DeviceOptions::default()
        };
        options.tapes.tape.tapes_per_image = tapes;
        let Some(mut card) = Card::with(&options) else {
            continue;
        };
        let both = BufferUsage::COPY_SOURCE.with(BufferUsage::COPY_DESTINATION);
        let (source, target) = (card.buffer(both), card.buffer(both));
        let others: Vec<_> = (0..place - 1).map(|_| card.buffer(both)).collect();
        card.settle();
        let [read, written] = copy_declared(source, target);
        // The source and the target, then `count` other buffers declared read.
        let declared = |count: usize| -> Vec<DeclaredAccess> {
            [read, written]
                .into_iter()
                .chain(others.iter().take(count).map(|other| DeclaredAccess {
                    resource: DeviceObject::Buffer(*other),
                    ..read
                }))
                .collect()
        };
        let copies = |accesses: &[DeclaredAccess]| {
            let header = PassHeader {
                accesses,
                ..PassHeader::main(1, PassRegion::without())
            };
            let mut recorder = card
                .device
                .begin_copy(&header)
                .unwrap_or_else(|error| panic!("a pass of copies: {error:?}"));
            recorder.copy_buffer(&BufferCopy {
                from: range(source, 0, DRAW_ARGS_BYTES),
                to: target,
                to_offset: 0,
            });
            recorder.cuts(&[AFTER_COPY]);
            recorder.fill_buffer(range(target, 0, DRAW_ARGS_BYTES), 0);
            recorder
                .finish()
                .unwrap_or_else(|error| panic!("a pass ends: {error:?}"))
        };
        for within in [0, place - 2] {
            let report = encode_alone(&card.device, &[&copies(&declared(within))]);
            assert_eq!(
                (report.commands, report.skipped),
                (3, [0; SkipReason::COUNT]),
                "{api:?} with {within} more: {report:?}"
            );
        }
        let report = encode_alone(&card.device, &[&copies(&declared(place - 1))]);
        assert_eq!(report.commands, 0, "{api:?}: {report:?}");
        assert_eq!(
            report.skipped[SkipReason::Faulty.rank()],
            3,
            "{api:?}: {report:?}"
        );
        assert!(
            matches!(
                report.first_skip,
                Some(GpuError::TableFull { capacity, .. }) if capacity == tapes
            ),
            "{api:?}: {report:?}"
        );
    }
}

/// `a_copy_inside_a_render_pass_is_skipped` on Metal (spec
/// `331-carte-graphique-metal-dessin-et-calcul` point 8), as on the reference: a render pass holds
/// draws alone. A fill, a copy and a read back recorded in a render pass are skipped and counted
/// `Faulty` (`gpu.usage_mismatch`), nothing written; the read back reads never written, its case
/// free again. On each path. Fault seen failing: the fill and the copy run, the render pass ended
/// by the boundary before them.
#[test]
fn a_copy_inside_a_render_pass_is_skipped() {
    /// Fixed (test): the words of the seeds and of the fill, four bytes alike, as Metal fills.
    const SOURCE: u32 = 0x0505_0505;
    const SEED: u32 = 0x0303_0303;
    const FILL: u32 = 0x0909_0909;
    for api in paths() {
        let Some(mut card) = Card::on(api) else {
            continue;
        };
        let both = BufferUsage::COPY_SOURCE.with(BufferUsage::COPY_DESTINATION);
        let (source, target) = (card.buffer(both), card.buffer(both));
        let colour = card.texture(COLOUR, TextureUsage::RENDER_TARGET);
        card.settle();
        let seed = copies_tape(
            &card.device,
            QueueRole::Main,
            PassRegion::without(),
            |pass| {
                pass.fill_buffer(range(source, 0, DRAW_ARGS_BYTES), SOURCE);
                pass.fill_buffer(range(target, 0, DRAW_ARGS_BYTES), SEED);
            },
        );
        card.run(&[&seed]);
        let colors = [cleared(colour, BLACK.0)];
        let record = || {
            let mut ticket = None;
            let tape = render_tape(
                &card.device,
                QueueRole::Main,
                PassRegion::without(),
                (&colors, None),
                |pass| {
                    pass.fill_buffer(range(target, 0, DRAW_ARGS_BYTES), FILL);
                    pass.copy_buffer(&BufferCopy {
                        from: range(source, 0, DRAW_ARGS_BYTES),
                        to: target,
                        to_offset: 0,
                    });
                    let read = ReadSource::Buffer(range(source, 0, DRAW_ARGS_BYTES));
                    ticket = pass.read_back(&card.ring, read).ok();
                },
            );
            (tape, ticket.unwrap_or_else(|| panic!("a ticket")))
        };
        let (alone, _) = record();
        let report = encode_alone(&card.device, &[&alone]);
        assert_eq!(
            (report.skipped[SkipReason::Faulty.rank()], report.first_skip),
            (
                3,
                Some(GpuError::UsageMismatch {
                    what: COPY_INSIDE_RENDER_PASS
                })
            ),
            "{api:?}: {report:?}"
        );
        let (render, ticket) = record();
        card.run(&[&render]);
        let (outcome, _) = card.read(ticket);
        assert_eq!(outcome, ReadOutcome::Unwritten, "{api:?}");
        let words = card.buffer_words(AFTER_COPY, target, DRAW_ARGS_BYTES / 4);
        assert!(
            words.iter().all(|word| *word == SEED),
            "{api:?}: nothing written: {words:?}"
        );
    }
}

/// `a_read_back_after_a_refused_pass_reads_unwritten` on Metal (spec
/// `331-carte-graphique-metal-dessin-et-calcul` point 10), as on the reference: a read back skipped
/// with the rest of its tape, after a render pass refused at its opening, marks its case never
/// written, so that its ticket says so and its case is free again. On each path. Fault seen
/// failing: the case of a command skipped with its tape left without its mark, the ticket never
/// answered.
#[test]
fn a_read_back_after_a_refused_pass_reads_unwritten() {
    for api in paths() {
        let Some(mut card) = Card::on(api) else {
            continue;
        };
        let source = card.buffer(BufferUsage::COPY_SOURCE);
        let unattachable = card.texture(COLOUR, TextureUsage::SHADER_READ);
        card.settle();
        let mut ticket = None;
        let refused = render_tape(
            &card.device,
            QueueRole::Main,
            PassRegion::without(),
            (&[cleared(unattachable, BLACK.0)], None),
            |pass| {
                ticket = pass
                    .read_back(
                        &card.ring,
                        ReadSource::Buffer(range(source, 0, DRAW_ARGS_BYTES)),
                    )
                    .ok();
            },
        );
        card.run(&[&refused]);
        let (outcome, _) = card.read(ticket.unwrap_or_else(|| panic!("a ticket")));
        assert_eq!(outcome, ReadOutcome::Unwritten, "{api:?}");
    }
}

/// `a_cut_splits_a_pass_for_a_draw_of_its_own_tape_alone` (spec
/// `331-carte-graphique-metal-dessin-et-calcul` point 20): a draw of nothing before the cut begins
/// no draw, so the cut splits nothing; a cut after the last draw of a tape that suspends its pass
/// holds back draws of the next tape: said by its path, counted. On each path. Fault seen failing:
/// the draw of nothing counted, one split; the cut left to the next tape unsaid.
#[test]
fn a_cut_splits_a_pass_for_a_draw_of_its_own_tape_alone() {
    /// Fixed (test): a draw of no vertex.
    const NOTHING: DrawArgs = DrawArgs {
        vertex_count: 0,
        ..ONE_TRIANGLE
    };
    for api in paths() {
        let Some(mut card) = Card::on(api) else {
            continue;
        };
        let target = card.texture(COLOUR, TextureUsage::RENDER_TARGET);
        card.settle();
        for (first, suspends, left) in [(NOTHING, false, 0), (ONE_TRIANGLE, true, 1)] {
            let pass = RenderPassDesc {
                colors: &[cleared(target, BLACK.0)],
                depth: None,
                resumes: false,
                suspends,
            };
            let header = PassHeader::on(1, QueueRole::Main, PassRegion::without());
            let tape = card
                .device
                .begin_render(&pass, &header)
                .and_then(|mut recorder| {
                    recorder.draw(&first);
                    recorder.cuts(&[COLOUR_TO_DRAWS]);
                    if !suspends {
                        recorder.draw(&ONE_TRIANGLE);
                    }
                    recorder.finish()
                })
                .unwrap_or_else(|error| panic!("a render pass: {error:?}"));
            SPLITS.take();
            let report = encode_alone(&card.device, &[&tape]);
            assert_eq!(SPLITS.take(), [], "{api:?}");
            assert_eq!(
                report.skipped[SkipReason::PathBlocked.rank()],
                left,
                "{api:?}: {report:?}"
            );
        }
    }
}

/// `the_next_part_of_a_split_pass_waits_for_the_one_before` (spec
/// `331-carte-graphique-metal-dessin-et-calcul` point 20): a cut that waits for the copies or the
/// dispatches alone, between two draws, splits the pass; the cut given to the boundary waits for the
/// render passes too, since the next part loads what the one before stores. On each path. Fault seen
/// failing: the cut given as recorded, the next part loading targets nothing ordered.
#[test]
fn the_next_part_of_a_split_pass_waits_for_the_one_before() {
    for api in paths() {
        let Some(mut card) = Card::on(api) else {
            continue;
        };
        let target = card.texture(COLOUR, TextureUsage::RENDER_TARGET);
        card.settle();
        for (before, sort) in [
            (StageMask::COPY, PassKinds::COPY),
            (StageMask::COMPUTE, PassKinds::COMPUTE),
        ] {
            let tape = render_tape(
                &card.device,
                QueueRole::Main,
                PassRegion::without(),
                (&[cleared(target, BLACK.0)], None),
                |pass| {
                    pass.draw(&ONE_TRIANGLE);
                    pass.cuts(&[SyncCut::Stages {
                        before,
                        after: StageMask::FRAGMENT,
                        before_access: AccessMask::ALL,
                        after_access: AccessMask::SHADER_READ,
                    }]);
                    pass.draw(&ONE_TRIANGLE);
                },
            );
            SPLITS.take();
            let _ = encode_alone(&card.device, &[&tape]);
            let waits = t3dd_metal_bridge::Cut {
                before: sort.with(PassKinds::RENDER),
                after: PassKinds::RENDER,
            };
            assert_eq!(SPLITS.take(), [waits], "{api:?}");
        }
    }
}

/// The tape of the part of a pass on `targets` that `resumes` and `suspends` it, recorded by
/// `record`.
pub(super) fn part_of_a_pass(
    card: &Card,
    targets: &[ColorAttachment],
    (resumes, suspends): (bool, bool),
    record: impl FnOnce(&mut PassRecorder<'_>),
) -> CommandTape {
    let pass = RenderPassDesc {
        colors: targets,
        depth: None,
        resumes,
        suspends,
    };
    let header = PassHeader::on(1, QueueRole::Main, PassRegion::without());
    let mut recorder = card
        .device
        .begin_render(&pass, &header)
        .unwrap_or_else(|error| panic!("a tape of the pass: {error:?}"));
    record(&mut recorder);
    recorder
        .finish()
        .unwrap_or_else(|error| panic!("a tape ends: {error:?}"))
}

/// `the_tapes_of_one_pass_go_on_in_it` (spec `331-carte-graphique-metal-dessin-et-calcul` point 20
/// (f), request 106): of a pass in three tapes that nothing separates, the first opens the pass of
/// the card and the two others go on in it: no cut, no second opening, so no store nor load of the
/// targets between them; a pass of one tape before it opens its own. On each path. Fault seen
/// failing: every tape ending its pass, the next ones open it again behind a cut.
#[test]
fn the_tapes_of_one_pass_go_on_in_it() {
    for api in paths() {
        let Some(mut card) = Card::on(api) else {
            continue;
        };
        let target = card.texture(COLOUR, TextureUsage::RENDER_TARGET);
        card.settle();
        let tapes = [(false, false), (false, true), (true, true), (true, false)]
            .map(|part| part_of_a_pass(&card, &[cleared(target, BLACK.0)], part, |_| {}));
        ENTRIES.take();
        CONTINUED.take();
        let report = encode_alone(&card.device, &tapes.each_ref());
        assert_eq!(report.skipped, [0; SkipReason::COUNT], "{api:?}");
        assert_eq!(ENTRIES.take(), [None, None], "{api:?}: the passes opened");
        assert_eq!(CONTINUED.take(), 2, "{api:?}: the tapes that go on");
    }
}

/// `a_tape_apart_from_its_pass_waits_for_the_one_before` (the same point): a tape that cannot go on
/// in the pass left open opens a pass of its own, behind a cut that waits for the render passes,
/// since it loads what the one before stores: a cut left after the last draw of the tape before,
/// a cut that splits its own pass, another target. On each path. Faults seen failing: no cut before
/// a tape that resumes, its image right by chance of the card; each of the three tests of
/// `shares_pass` removed in turn, the tape goes on.
#[test]
fn a_tape_apart_from_its_pass_waits_for_the_one_before() {
    for api in paths() {
        let Some(mut card) = Card::on(api) else {
            continue;
        };
        let [target, other] = [(); 2].map(|()| card.texture(COLOUR, TextureUsage::RENDER_TARGET));
        card.settle();
        let cut_after = |pass: &mut PassRecorder<'_>| {
            pass.draw(&ONE_TRIANGLE);
            pass.cuts(&[COLOUR_TO_DRAWS]);
        };
        let split = |pass: &mut PassRecorder<'_>| {
            pass.cuts(&[COLOUR_TO_DRAWS]);
            pass.draw(&ONE_TRIANGLE);
        };
        let first = |record: &dyn Fn(&mut PassRecorder<'_>)| {
            let targets = [cleared(target, BLACK.0)];
            part_of_a_pass(&card, &targets, (false, true), record)
        };
        let last = |on, record: &dyn Fn(&mut PassRecorder<'_>)| {
            part_of_a_pass(&card, &[cleared(on, BLACK.0)], (true, false), record)
        };
        for (what, tapes) in [
            ("a cut left", [first(&cut_after), last(target, &|_| {})]),
            ("a pass split", [first(&|_| {}), last(target, &split)]),
            ("another target", [first(&|_| {}), last(other, &|_| {})]),
        ] {
            ENTRIES.take();
            CONTINUED.take();
            let _ = encode_alone(&card.device, &tapes.each_ref());
            let waits = Some(t3dd_metal_bridge::Cut {
                before: PassKinds::RENDER,
                after: PassKinds::RENDER,
            });
            assert_eq!(ENTRIES.take(), [None, waits], "{api:?}: {what}");
            assert_eq!(CONTINUED.take(), 0, "{api:?}: {what}");
        }
    }
}

/// `a_split_refused_skips_the_rest_of_its_tape` (spec
/// `331-carte-graphique-metal-dessin-et-calcul` point 20): the pass not opened again, the draw that
/// asked the split and every command after it are skipped by the refusal and counted: no draw runs
/// unordered or on targets lost. The next tape is encoded. On each path. Fault seen failing: the
/// refusal not kept, the commands after it encoded or skipped for another reason.
#[test]
fn a_split_refused_skips_the_rest_of_its_tape() {
    for api in paths() {
        let Some(mut card) = Card::on(api) else {
            continue;
        };
        let target = card.texture(COLOUR, TextureUsage::RENDER_TARGET);
        card.settle();
        let tape = |record: &dyn Fn(&mut PassRecorder<'_>)| {
            render_tape(
                &card.device,
                QueueRole::Main,
                PassRegion::without(),
                (&[cleared(target, BLACK.0)], None),
                record,
            )
        };
        let split = tape(&|pass| {
            pass.draw(&ONE_TRIANGLE);
            pass.cuts(&[COLOUR_TO_DRAWS]);
            pass.draw(&ONE_TRIANGLE);
            pass.cuts(&[AFTER_COLOUR]);
            pass.draw(&ONE_TRIANGLE);
        });
        let next = tape(&|_| {});
        REFUSE_REOPENING.set(true);
        let report = encode_alone(&card.device, &[&split, &next]);
        assert!(!REFUSE_REOPENING.take(), "{api:?}: the pass was split");
        let mut skipped = [0; SkipReason::COUNT];
        // The first draw, without a pipeline; then the draw of the split, the cut and the last draw.
        skipped[SkipReason::Faulty.rank()] += 1;
        skipped[SkipReason::PathBlocked.rank()] += 3;
        assert_eq!((report.commands, report.skipped), (3, skipped), "{api:?}");
    }
}

/// The writes of colour made visible to the draws that follow.
pub(crate) const COLOUR_TO_DRAWS: SyncCut = SyncCut::Stages {
    before: StageMask::COLOR_OUTPUT,
    after: StageMask::FRAGMENT,
    before_access: AccessMask::COLOR_WRITE,
    after_access: AccessMask::SHADER_READ,
};

/// `a_cut_inside_a_render_pass_is_encoded` (spec
/// `331-carte-graphique-metal-dessin-et-calcul` point 20): the boundary writes no cut inside a
/// render pass; the realization writes it before the pass, between its two parts, or at its end. A
/// cut to the copies or to the draws, before a draw, between two draws or after the last one, is
/// encoded, nothing skipped by its path: the two draws alone, without a pipeline, are. The cut to
/// the draws splits the pass once, between the two; the cut to the copies never. On each path. Fault
/// seen failing: the cut given to the boundary inside the pass, refused by
/// `gpu.invalid_description`; the cut to the draws skipped (`gpu.path_blocked`); the second draw let
/// go without the split.
#[test]
fn a_cut_inside_a_render_pass_is_encoded() {
    for api in paths() {
        let Some(mut card) = Card::on(api) else {
            continue;
        };
        let target = card.texture(COLOUR, TextureUsage::RENDER_TARGET);
        card.settle();
        for (cut, splits) in [(AFTER_COLOUR, 0), (COLOUR_TO_DRAWS, 1)] {
            let tape = render_tape(
                &card.device,
                QueueRole::Main,
                PassRegion::without(),
                (&[cleared(target, BLACK.0)], None),
                |pass| {
                    pass.cuts(&[cut]);
                    pass.draw(&ONE_TRIANGLE);
                    pass.cuts(&[cut]);
                    pass.draw(&ONE_TRIANGLE);
                    pass.cuts(&[cut]);
                },
            );
            SPLITS.take();
            let report = encode_alone(&card.device, &[&tape]);
            assert_eq!(SPLITS.take().len(), splits, "{api:?}");
            let mut skipped = [0; SkipReason::COUNT];
            skipped[SkipReason::Faulty.rank()] = 2;
            assert_eq!(
                (report.commands, report.skipped, report.first_skip),
                (4, skipped, Some(DRAW_WITHOUT_PIPELINE)),
                "{api:?}"
            );
        }
    }
}

/// The device of `api`, its upload ring made and its background regions opened, its regions of
/// `region_bytes` bytes; `None`, said, without an adapter at the floor or the path.
fn card_with_regions(api: MetalApi, region_bytes: u64) -> Option<Card> {
    let mut options = path_options(api);
    options.objects.upload.bytes_per_image = Some(region_bytes);
    let card = Card::with(&options)?;
    card.wait_upload_ring();
    Some(card)
}

/// `pushed_data_takes_its_slice_as_an_upload` (spec `331-carte-graphique-metal-dessin-et-calcul`
/// point 9): the pushed data of a tape takes its slice at the encoding as an upload of the
/// recording does. Its region is checked by the layer: a lease given back before the encoding is
/// spent, its pushed data skipped (`gpu.usage_mismatch`). A slice refused for want of room is
/// counted to the ring, which grows from that count. With regions of the lowest size, tapes of
/// compute push until the region is full. On each path. Fault seen failing: the slice taken by
/// the boundary alone, the lease spent not seen and the refusals not counted.
#[test]
fn pushed_data_takes_its_slice_as_an_upload() {
    /// Fixed (test): the bytes of each block pushed.
    const BLOCK: [u8; 128] = [7; 128];
    /// Fixed (test): the blocks each tape pushes.
    const PER_TAPE: usize = 64;
    for api in paths() {
        let Some(card) = card_with_regions(api, *GpuUploadSettings::BYTES_PER_IMAGE_RANGE.start())
        else {
            continue;
        };
        let pushes = |region| {
            compute_tape(&card.device, QueueRole::Main, region, |pass| {
                for _ in 0..PER_TAPE {
                    assert_eq!(pass.push_data(&BLOCK), Ok(()));
                }
            })
        };
        let spent = {
            let lease = lease_of(&card.device);
            pushes(lease.pass_region())
        };
        let report = encode_alone(&card.device, &[&spent]);
        assert_eq!(
            report.first_skip,
            Some(GpuError::UsageMismatch {
                what: "an upload into a lease spent"
            }),
            "{api:?}: {report:?}"
        );
        let lease = lease_of(&card.device);
        let region = lease.pass_region();
        let bytes = u64::try_from(BLOCK.len()).unwrap_or(u64::MAX);
        let tapes: Vec<CommandTape> = (0..=card.device.upload_ring().region_bytes() / bytes)
            .step_by(PER_TAPE)
            .map(|_| pushes(region))
            .collect();
        let refused_before = card.device.upload_ring().refused();
        let report = encode_alone(&card.device, &tapes.iter().collect::<Vec<_>>());
        let full = report.skipped[SkipReason::Faulty.rank()];
        assert!(
            full > 0 && matches!(report.first_skip, Some(GpuError::UploadFull { .. })),
            "{api:?}: {report:?}"
        );
        assert_eq!(
            card.device.upload_ring().refused() - refused_before,
            u64::from(full),
            "{api:?}: each slice refused is counted"
        );
        drop(lease);
    }
}

/// `encoding_draws_allocates_nothing_once_warm`
/// (`docs/specs/P2-fenetre-carte-graphique-et-affichage/010-carte-graphique/042-gpu-suite-metal-pont-l1-frontiere-metal.md`
/// §14, lot `metal-dessin`; spec `331-carte-graphique-metal-dessin-et-calcul` point 16): once warm,
/// the submission of a round that draws allocates nothing: a pass of compute (the pose of a kernel,
/// its pushed data, a dispatch, then an indirect dispatch), then a render pass (the pose of the
/// triangle, its pushed data, a draw, an indirect draw of one draw), each encoded with none
/// skipped, submitted, the value read; the target cleared to another colour before the round
/// counted, so that the triangle read after is its own. Its pipelines are made before the count
/// opens, from the package verified for real. On each path. As the other tests of the allocations
/// of this crate, it runs without the debug assertions, in the step `bridge-alloc`, where `objc2`
/// checks no message; run with them, it falls rather than count nothing. Both passes are timed
/// (§3.21): the marks of timing allocate nothing either.
#[test]
#[ignore = "run by the step bridge-alloc of tools/check.sh, without debug assertions"]
fn encoding_draws_allocates_nothing_once_warm() {
    /// Fixed (test): the texel of [`SECOND`] in [`COLOUR`].
    const SECOND_TEXEL: [u8; 4] = [0, 255, 0, 255];
    let label = t3dd_gpu::TimingLabel(name());
    if cfg!(debug_assertions) {
        panic!(
            "objc2 checks every message under debug assertions, which allocates: run under the profile bridge-alloc"
        );
    }
    for api in paths() {
        let Some(mut draw) = DrawCard::open(api) else {
            continue;
        };
        let target = draw.target();
        let written = BufferUsage::SHADER_WRITE
            .with(BufferUsage::INDIRECT)
            .with(BufferUsage::COPY_DESTINATION);
        let (args, marks) = (draw.card.buffer(written), draw.card.buffer(written));
        draw.card.settle();
        let (args_case, marks_case) = (draw.view(args), draw.view(marks));
        let (triangle, write_args, mark_groups) = (
            draw.triangle(),
            draw.kernel(SealedKernel::WriteArgs),
            draw.kernel(SealedKernel::MarkGroups),
        );
        let record = |draw: &DrawCard, region: PassRegion| -> [CommandTape; 2] {
            let compute = draw.compute(region, |pass| {
                pass.begin_timing(label);
                assert_eq!(pass.set_pipeline(write_args), Ok(()));
                assert_eq!(
                    pass.push_data(&kernel_bytes([3, 1, 1, 0], args_case)),
                    Ok(())
                );
                pass.dispatch([1, 1, 1]);
                // The arguments written above, read by the indirect dispatch below.
                pass.cuts(&[COMPUTE_TO_INDIRECT]);
                assert_eq!(pass.set_pipeline(mark_groups), Ok(()));
                assert_eq!(
                    pass.push_data(&kernel_bytes([1, 0, 0, 0], marks_case)),
                    Ok(())
                );
                pass.dispatch_indirect(range(args, 0, DISPATCH_BYTES));
                pass.end_timing();
                // At the end of the pass: the boundary writes it at the start of the render pass
                // that reads the arguments, never inside a pass of drawing.
                pass.cuts(&[COMPUTE_TO_INDIRECT]);
            });
            let render = draw.render(region, (&[cleared(target, BLACK.0)], None), |pass| {
                pass.begin_timing(label);
                assert_eq!(pass.set_pipeline(triangle), Ok(()));
                assert_eq!(pass.push_data(&float_bytes(TRIANGLE.0)), Ok(()));
                pass.draw(&ONE_TRIANGLE);
                pass.draw_one_indirect(range(args, 0, DRAW_ARGS_BYTES));
                pass.end_timing();
            });
            [compute, render]
        };
        // Every command encoded, none skipped: what is counted below is the path itself.
        {
            let lease = draw.lease();
            let tapes = record(&draw, lease.pass_region());
            let report = encode_alone(draw.device(), &[&tapes[0], &tapes[1]]);
            assert!(
                report.skipped.iter().all(|skipped| *skipped == 0) && report.refused.is_none(),
                "{api:?}: {report:?}"
            );
        }
        // Warmed: the parts of the batches of a pool made at its first opening, the reservoir
        // grown, each pool back after its round.
        for _ in 0..WARM_ROUNDS {
            let lease = draw.lease();
            let tapes = record(&draw, lease.pass_region());
            draw.submit(&[&tapes[0], &tapes[1]], lease);
            settle_service_points(draw.device());
        }
        // The target cleared to another colour first: the triangle read after is the one of the
        // round counted, never one a round of warming drew.
        draw.card
            .run(&[&draw.card.render(&[cleared(target, SECOND)])]);
        assert!(
            all_texels(&draw.texels(target), SECOND_TEXEL, 0),
            "{api:?}: the target cleared before the round counted"
        );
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
            all_texels(&draw.texels(target), TRIANGLE.1, 1),
            "{api:?}: the round drew"
        );
    }
}
