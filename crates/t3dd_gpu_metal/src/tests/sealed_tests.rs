//! The tests of the realization that read the package of sealed test shaders
//! (`151-gpu-decision-062-a-reprendre.md` line 8 (c) and (d); spec
//! `331-carte-graphique-metal-dessin-et-calcul` point 16): each runs on Metal 4 and Metal 3, is
//! ignored by the plain run of the tests, and is run by the step `sealed-draw` of `tools/check.sh`,
//! one at a time, with the package the tooling sealed and the key of the build it is signed by
//! (`057-workspace-decision-049-validation.md` point 6). Without the package each says
//! `skipped:`, which fails that step; a package named and unreadable fails the test.

use std::sync::Arc;
use std::time::Instant;

use t3dd_base::test_support::TEST_WAIT_LIMIT;
use t3dd_gpu::conformance::{
    CaseComparison, CaseFailure, CaseOutcome, ConformanceCase, SealedKernel, open_reference, play,
    service_point,
};
use t3dd_gpu::{
    AccessMask, BufferCopy, BufferId, BufferUsage, CommandTape, CompareOp, DepthState,
    DeviceOptions, GpuDevice, GpuError, MemoryKind, ObjectBackend as _, PassRegion, PipelineId,
    PipelineState, QueueRole, ReadSource, ReadTicket, RegionOutcome, ResourceState, SkipReason,
    StageMask, SyncCut, TextureRegion,
};

use super::draw::{
    AFTER_COMPUTE, BLACK, BOTH_PATHS, COLOUR, DEPTH, DISPATCH_BYTES, DrawCard, ONE_DRAW_BYTES,
    ONE_TRIANGLE, TRIANGLE, TWO_TRIANGLES, cleared, compute_tape, copies_tape, depth_cleared,
    float_bytes, kernel_bytes, lease_of, near_texels, range, render_tape, sealed_shaders,
    submit_leased, upload_into, view_case, words_of,
};
use super::{
    AFTER_COLOUR, EXTENT, FIRST, FOLDED_ROUNDS, Folded, SECOND, account, all_texels, buffer_desc,
    metal, name, open, reach, served_until,
};

/// Fixed (test): the texel of the nearer triangle of the pair, red.
const NEAR: [u8; 4] = [255, 0, 0, 255];
/// Fixed (test): the texel of the farther triangle of the pair, green.
const FAR: [u8; 4] = [0, 255, 0, 255];

/// Fixed (test): a red the triangle is drawn in, and the texel it gives.
const RED: ([f32; 4], [u8; 4]) = ([1.0, 0.0, 0.0, 1.0], [255, 0, 0, 255]);

/// The test of depth of the pair: the nearer passes, and writes its depth.
const NEAREST: DepthState = DepthState {
    compare: CompareOp::Less,
    write: true,
};

/// `depth_state_follows_its_pipeline` (`151-gpu-decision-062-a-reprendre.md` line 8 (a) and (d);
/// spec `331-carte-graphique-metal-dessin-et-calcul` point 5): the state of depth is made with its
/// pipeline, from its fixed state, and posed with it. The pair of triangles covers the target, red
/// at a depth of 0.25 drawn first, green at 0.75 after; each pass clears its target of depth to the
/// farthest. A pass with the pipeline that keeps the nearest gives red; with the one that tests
/// nothing, green. In one pass, the one that keeps the nearest then the one that tests nothing
/// gives green, the second drawn over all; the one that tests nothing then the one that keeps the
/// nearest gives red. On each path. Fault seen failing: the state of depth of the first pipeline
/// posed kept for the next ones.
#[test]
#[ignore = "run by the step sealed-draw of tools/check.sh, with the sealed test shaders"]
fn depth_state_follows_its_pipeline() {
    for api in BOTH_PATHS {
        let Some(mut draw) = DrawCard::open(api) else {
            continue;
        };
        let targets = [(); 4].map(|()| draw.target());
        let depths = [(); 4].map(|()| draw.depth_target());
        draw.card.settle();
        let pair = |depth| {
            let desc = draw
                .shaders
                .depth_pair((COLOUR, DEPTH), depth, name(), account());
            draw.pipeline(&desc)
        };
        let (tested, untested) = (pair(Some(NEAREST)), pair(None));
        let orders = [
            vec![tested],
            vec![untested],
            vec![tested, untested],
            vec![untested, tested],
        ];
        let tapes: Vec<CommandTape> = orders
            .iter()
            .zip(targets.iter().zip(depths))
            .map(|(order, (target, depth))| {
                draw.render(
                    PassRegion::without(),
                    (&[cleared(*target, BLACK.0)], Some(depth_cleared(depth))),
                    |pass| {
                        for pipeline in order {
                            assert_eq!(pass.set_pipeline(*pipeline), Ok(()));
                            pass.draw(&TWO_TRIANGLES);
                        }
                    },
                )
            })
            .collect();
        draw.card.run(&tapes.iter().collect::<Vec<_>>());
        for (target, (texel, said)) in targets.iter().zip([
            (NEAR, "the test of depth keeps the nearest"),
            (FAR, "without a test, the last drawn"),
            (
                FAR,
                "the pipeline without a test, posed second, draws over all",
            ),
            (
                NEAR,
                "the pipeline with the test, posed second, keeps the nearest",
            ),
        ]) {
            assert!(near_texels(&draw.texels(*target), texel), "{api:?}: {said}");
        }
    }
}

/// `push_data_reaches_the_shader` (`151-gpu-decision-062-a-reprendre.md` line 8 (a) and (d); spec
/// `331-carte-graphique-metal-dessin-et-calcul` point 9): pushed data is a slice of the upload
/// ring whose address the realization poses in the table, read by the shader at its draw. Two
/// render passes of one submission: the first pushes red and draws; the second pushes red, draws,
/// then pushes the colour of the triangle and draws again over it. Each target holds the colour
/// pushed last before its last draw. Then a pass of compute pushes four words to `write_args`,
/// which writes them into a buffer: the words read back are those pushed. Pushed data in a pass
/// without a region of the upload ring is skipped at its encoding (`gpu.usage_mismatch`, counted).
/// On each path. Fault seen failing: the address of the first slice posed for every push, so that
/// the last draw reads the first colour.
#[test]
#[ignore = "run by the step sealed-draw of tools/check.sh, with the sealed test shaders"]
fn push_data_reaches_the_shader() {
    /// Fixed (test): the words pushed to the kernel.
    const WORDS: [u32; 4] = [7, 11, 13, 17];
    for api in BOTH_PATHS {
        let Some(mut draw) = DrawCard::open(api) else {
            continue;
        };
        let (first, second) = (draw.target(), draw.target());
        let written = draw.buffer(BufferUsage::SHADER_WRITE.with(BufferUsage::COPY_SOURCE));
        draw.card.settle();
        let case = draw.view(written);
        let (triangle, write_args) = (draw.triangle(), draw.kernel(SealedKernel::WriteArgs));
        let lease = draw.lease();
        let region = lease.pass_region();
        let red = draw.render(region, (&[cleared(first, BLACK.0)], None), |pass| {
            assert_eq!(pass.set_pipeline(triangle), Ok(()));
            assert_eq!(pass.push_data(&float_bytes(RED.0)), Ok(()));
            pass.draw(&ONE_TRIANGLE);
        });
        let over = draw.render(region, (&[cleared(second, BLACK.0)], None), |pass| {
            assert_eq!(pass.set_pipeline(triangle), Ok(()));
            assert_eq!(pass.push_data(&float_bytes(RED.0)), Ok(()));
            pass.draw(&ONE_TRIANGLE);
            assert_eq!(pass.push_data(&float_bytes(TRIANGLE.0)), Ok(()));
            pass.draw(&ONE_TRIANGLE);
        });
        let words = draw.compute(region, |pass| {
            assert_eq!(pass.set_pipeline(write_args), Ok(()));
            assert_eq!(pass.push_data(&kernel_bytes(WORDS, case)), Ok(()));
            pass.dispatch([1, 1, 1]);
        });
        draw.submit(&[&red, &over, &words], lease);
        assert!(
            near_texels(&draw.texels(first), RED.1),
            "{api:?}: the first draw reads its colour"
        );
        assert!(
            near_texels(&draw.texels(second), TRIANGLE.1),
            "{api:?}: the last draw reads the colour pushed last"
        );
        assert_eq!(
            draw.buffer_words(AFTER_COMPUTE, written, 4),
            WORDS,
            "{api:?}: the kernel reads its words"
        );
        // Without a region of the upload ring, nothing to push into: skipped at the encoding.
        let without = draw.render(
            PassRegion::without(),
            (&[cleared(first, BLACK.0)], None),
            |pass| {
                assert_eq!(pass.set_pipeline(triangle), Ok(()));
                assert_eq!(pass.push_data(&float_bytes(RED.0)), Ok(()));
            },
        );
        let report = metal(draw.device()).encode_report(
            &[&without],
            &draw.device().handles(),
            draw.device().queues().native(QueueRole::Main),
        );
        let _ = metal(draw.device()).service();
        assert_eq!(
            (report.skipped[SkipReason::Faulty.rank()], report.first_skip),
            (
                1,
                Some(GpuError::UsageMismatch {
                    what: "pushed data in a pass without a region of the upload ring"
                })
            ),
            "{api:?}: pushed data without a region"
        );
    }
}

/// `draw_on_a_pipeline_not_ready_is_refused` (`151-gpu-decision-062-a-reprendre.md` line 8 (d);
/// `shaders-et-pipelines.md` G-S2): a pipeline is posed only once ready. A creation asked before
/// the creations of the device are armed fails (`gpu.path_blocked`); one asked once they are made
/// by hand waits for its step (pending); the pose of either is refused at its recording
/// (`gpu.pipeline_not_ready`), nothing recorded. Once its step ran, the pending one is ready and
/// draws. A pipeline given back after the recording of a tape that poses it is skipped at its
/// encoding (`gpu.stale_handle`, counted), and the draw that follows draws nothing. On each path.
/// Fault seen failing: the check of the state taken out of `set_pipeline`, the pose of the pending
/// pipeline recorded.
#[test]
#[ignore = "run by the step sealed-draw of tools/check.sh, with the sealed test shaders"]
fn draw_on_a_pipeline_not_ready_is_refused() {
    for api in BOTH_PATHS {
        let Some(mut draw) = DrawCard::open(api) else {
            continue;
        };
        let target = draw.target();
        draw.card.settle();
        let desc = draw.shaders.triangle(COLOUR, name(), account());
        // Nothing armed yet: the creation fails, its pose is refused.
        let failed = draw.device().create_pipeline(&desc);
        assert!(
            matches!(
                draw.device().pipeline_state(failed),
                PipelineState::Failed {
                    error: GpuError::PathBlocked { .. }
                }
            ),
            "{api:?}: {:?}",
            draw.device().pipeline_state(failed)
        );
        // Made by hand from here on: a creation asked waits for its step.
        let ready = draw.triangle();
        let pending = draw.device().create_pipeline(&desc);
        assert_eq!(
            draw.device().pipeline_state(pending),
            PipelineState::Pending,
            "{api:?}"
        );
        let refused = draw.render(
            PassRegion::without(),
            (&[cleared(target, BLACK.0)], None),
            |pass| {
                for pipeline in [failed, pending] {
                    assert!(
                        matches!(
                            pass.set_pipeline(pipeline),
                            Err(GpuError::PipelineNotReady { .. })
                        ),
                        "{api:?}: a pipeline not ready is posed"
                    );
                }
            },
        );
        draw.card.run(&[&refused]);
        // Its step: the pending one is made, then drawn with.
        let again = draw.pipeline(&desc);
        assert_eq!(
            draw.device().pipeline_state(pending),
            PipelineState::Ready,
            "{api:?}"
        );
        let lease = draw.lease();
        let drawn = draw.render(
            lease.pass_region(),
            (&[cleared(target, BLACK.0)], None),
            |pass| {
                assert_eq!(pass.set_pipeline(pending), Ok(()));
                assert_eq!(pass.push_data(&float_bytes(TRIANGLE.0)), Ok(()));
                pass.draw(&ONE_TRIANGLE);
            },
        );
        draw.submit(&[&drawn], lease);
        assert!(
            near_texels(&draw.texels(target), TRIANGLE.1),
            "{api:?}: once ready, it draws"
        );
        // Given back after a recording: the pose is skipped at the encoding, nothing drawn.
        let lease = draw.lease();
        let stale = draw.render(
            lease.pass_region(),
            (&[cleared(target, BLACK.0)], None),
            |pass| {
                assert_eq!(pass.set_pipeline(ready), Ok(()));
                assert_eq!(pass.push_data(&float_bytes(TRIANGLE.0)), Ok(()));
                pass.draw(&ONE_TRIANGLE);
            },
        );
        assert_eq!(draw.device().release_pipeline(ready), Ok(()), "{api:?}");
        let report = metal(draw.device()).encode_report(
            &[&stale],
            &draw.device().handles(),
            draw.device().queues().native(QueueRole::Main),
        );
        let _ = metal(draw.device()).service();
        assert_eq!(
            report.skipped[SkipReason::StaleHandle.rank()],
            1,
            "{api:?}: {report:?}"
        );
        assert_eq!(
            report.first_skip,
            Some(GpuError::StaleHandle { object: "pipeline" }),
            "{api:?}"
        );
        draw.submit(&[&stale], lease);
        assert!(
            near_texels(&draw.texels(target), BLACK.1),
            "{api:?}: a draw without its pipeline draws nothing"
        );
        for pipeline in [failed, pending, again] {
            assert_eq!(draw.device().release_pipeline(pipeline), Ok(()), "{api:?}");
        }
    }
}

/// `drawing_cases_agree_under_both_paths` (`151-gpu-decision-062-a-reprendre.md` line 8 (d)): the
/// cases of the conformance suite that draw or dispatch agree with the reference under Metal 4 and
/// Metal 3, each played with the package: `one_indirect_draw_reads_its_arguments`. A case that
/// says it has nothing to draw with fails here, where the package is read.
#[test]
#[ignore = "run by the step sealed-draw of tools/check.sh, with the sealed test shaders"]
fn drawing_cases_agree_under_both_paths() {
    let reference = open_reference().unwrap_or_else(|error| panic!("the reference: {error:?}"));
    for api in BOTH_PATHS {
        let Some(device) = open(&DeviceOptions {
            metal_api: api,
            ..DeviceOptions::default()
        }) else {
            continue;
        };
        if sealed_shaders(&device).is_none() {
            continue;
        }
        let case = ConformanceCase::OneIndirectDraw;
        // Played again while the pools of the background run short: they come back once the card
        // let them go, and a refusal counted grows the reservoir at the next service point.
        let deadline = Instant::now() + TEST_WAIT_LIMIT;
        let played = loop {
            match play(&device, case, TEST_WAIT_LIMIT) {
                CaseOutcome::Failed(CaseFailure {
                    refusal: Some(GpuError::PoolExhausted { .. }),
                    ..
                }) if Instant::now() < deadline => {
                    let _ = service_point(&device);
                    std::thread::yield_now();
                }
                played => break played,
            }
        };
        let comparison = CaseComparison {
            case,
            played,
            reference: play(&reference, case, TEST_WAIT_LIMIT),
        };
        assert!(
            matches!(comparison.played, CaseOutcome::Played { .. }) && comparison.agrees(),
            "{api:?}: {} agrees with the reference: {comparison:?}",
            case.name()
        );
    }
}

/// Fixed (test): the side of the grid of groups the kernel that marks runs in the case (d) of the
/// folded queue: large, so that a write the wait does not order is still running when the copy
/// that waits starts.
const MARKED_SIDE: u32 = 1024;

/// The copies written made visible to the render pass that follows: its reading of indirect
/// arguments and its writes of colour wait for them.
const COPY_TO_DRAW: SyncCut = SyncCut::Stages {
    before: StageMask::COPY,
    after: StageMask::INDIRECT.with(StageMask::COLOR_OUTPUT),
    before_access: AccessMask::COPY_WRITE,
    after_access: AccessMask::INDIRECT_READ.with(AccessMask::COLOR_WRITE),
};

/// What the cases of compute of the folded queue add to its device: their pipelines, and the
/// buffers they write.
struct FoldedCompute {
    triangle: PipelineId,
    write_args: PipelineId,
    mark_groups: PipelineId,
    /// The marks of the groups, one word a group of the grid, and the case of its view.
    marks: (BufferId, u32),
    /// The arguments of a dispatch or of a draw, written by a copy or by a kernel, and the case
    /// of its view.
    args: (BufferId, u32),
    /// The arguments copied into `args` in case (e).
    source: BufferId,
}

impl FoldedCompute {
    /// Fixed (test): the bytes of the marks.
    const MARKS_BYTES: u64 = MARKED_SIDE as u64 * MARKED_SIDE as u64 * 4;

    /// The pipelines and the buffers on the device of `folded`; `None`, said, without the package.
    fn open(folded: &Folded) -> Option<Self> {
        let device: &GpuDevice = &folded.device;
        let shaders = sealed_shaders(device)?;
        let made = |desc| {
            let id = device.create_pipeline_now(&desc);
            assert_eq!(device.pipeline_state(id), PipelineState::Ready);
            id
        };
        let triangle = made(shaders.triangle(COLOUR, name(), account()));
        let write_args = made(shaders.kernel(SealedKernel::WriteArgs, name(), account()));
        let mark_groups = made(shaders.kernel(SealedKernel::MarkGroups, name(), account()));
        let written = BufferUsage::SHADER_WRITE
            .with(BufferUsage::INDIRECT)
            .with(BufferUsage::COPY_SOURCE)
            .with(BufferUsage::COPY_DESTINATION);
        let resident = |bytes| {
            let buffer = device
                .create_buffer(&buffer_desc(bytes, MemoryKind::Device, written), None)
                .unwrap_or_else(|error| panic!("a buffer: {error:?}"));
            served_until(
                || device.serve_objects(),
                "the buffer becomes resident",
                || device.buffer_state(buffer) == ResourceState::Ready,
            );
            buffer
        };
        let (marks, args, source) = (
            resident(Self::MARKS_BYTES),
            resident(ONE_DRAW_BYTES),
            resident(ONE_DRAW_BYTES),
        );
        Some(Self {
            triangle,
            write_args,
            mark_groups,
            marks: (marks, view_case(device, marks)),
            args: (args, view_case(device, args)),
            source,
        })
    }

    /// Records the pass of copies `record` fills, submits it in the background, and waits.
    fn background(device: &GpuDevice, record: impl FnOnce(&mut t3dd_gpu::PassRecorder<'_>)) {
        let mut lease = lease_of(device);
        let tape = copies_tape(device, QueueRole::Main, lease.pass_region(), record);
        let value = submit_leased(device, &[&tape], &mut lease);
        drop(lease);
        reach(device, QueueRole::Main, value);
        let _ = device.serve_objects();
    }

    /// Writes `words` at the start of `buffer`, in the background, and waits.
    fn write(device: &GpuDevice, buffer: BufferId, words: &[u32]) {
        let bytes: Vec<u8> = words.iter().flat_map(|word| word.to_le_bytes()).collect();
        Self::background(device, |pass| upload_into(pass, buffer, 0, &bytes));
    }

    /// Zeroes `bytes` bytes of `buffer`, in the background, and waits.
    fn zero(device: &GpuDevice, buffer: BufferId, bytes: u64) {
        Self::background(device, |pass| pass.fill_buffer(range(buffer, 0, bytes), 0));
    }

    /// Opens the region of the image of the upload ring for the next image: service points of
    /// the module, played outside it, until the card reached the image before.
    fn open_region(device: &GpuDevice) {
        served_until(
            || service_point(device),
            "the region of the image of the upload ring opens",
            || device.begin_upload_region(0) == Ok(RegionOutcome::Opened),
        );
    }

    /// A pass of copies of the main queue that reads `words` words of `buffer` from `offset`
    /// back, after `cuts`; its ticket.
    fn read_words(
        folded: &Folded,
        cuts: &[SyncCut],
        (buffer, offset, words): (BufferId, u64, u64),
    ) -> (CommandTape, ReadTicket) {
        let mut ticket = None;
        let tape = copies_tape(
            &folded.device,
            QueueRole::Main,
            PassRegion::without(),
            |pass| {
                pass.cuts(cuts);
                ticket = pass
                    .read_back(
                        &folded.ring,
                        ReadSource::Buffer(range(buffer, offset, words * 4)),
                    )
                    .ok();
            },
        );
        (tape, ticket.unwrap_or_else(|| panic!("a ticket")))
    }
}

/// The cases of compute of `folded_queue_wait_orders_the_tape_that_waits` (`docs/design/gpu.md`
/// amendment 27 line 1 (g), amendment 28 line 4; `151-gpu-decision-062-a-reprendre.md` line 8 (d):
/// they go with the dispatches, written by this lot), on the card, Metal 4 and Metal 3, the
/// compute queue folded on the main one, `Main` waiting for the submission of `Compute` of the
/// image, its tapes pushed first; the cases of render and copy, (a) to (c), stay in the test of
/// that name in `tests.rs`, which needs no package. (d) A write by compute read by a copy of the
/// tape that waits: the queue waited for marks each group of a grid of [`MARKED_SIDE`] squared
/// groups; the copy reads the last mark back. (e) A write by a copy read by a compute: the queue
/// waited for copies a large texture, then the arguments of a dispatch into a buffer; the tape that
/// waits dispatches the kernel that marks by those arguments, then reads its marks back. (f) The
/// tape that waits begins with a copy followed by a compute, after a render pass of the queue
/// waited for: the render pass draws the triangle by the arguments of one draw it reads from a
/// buffer; the compute of the tape that waits writes zeros over them; the triangle is drawn. Every
/// value read back is right, round after round. Case (f) orders a write after a read: the kernels
/// of the package read no texture, so the read by a compute of what a render pass wrote, which
/// amendment 28 line 4 names, is not played here (spec
/// `331-carte-graphique-metal-dessin-et-calcul` point 17). Faults seen failing: the mark of the
/// wait ignored by the realization, case (d) reads a mark not written; the cut at the head reduced
/// to the stage of the copy, case (e) dispatches by arguments not written. Case (f) showed neither
/// on the card it was written on (the compute ran after the render pass all the same); it stays,
/// for a card that runs them otherwise.
#[test]
#[ignore = "run by the step sealed-draw of tools/check.sh, with the sealed test shaders"]
fn folded_queue_wait_orders_the_tape_that_waits() {
    /// Fixed (test): the arguments of a dispatch of two groups along each axis.
    const DISPATCH: [u32; 4] = [2, 2, 2, 0];
    /// Fixed (test): the arguments of one triangle, one instance.
    const DRAW: [u32; 4] = [3, 1, 0, 0];
    /// Fixed (test): the colour the shared texture is cleared to before case (f).
    const OTHER: [f32; 4] = [0.0, 0.0, 1.0, 1.0];
    for api in BOTH_PATHS {
        let Some(mut folded) = Folded::open(api) else {
            continue;
        };
        let Some(compute) = FoldedCompute::open(&folded) else {
            continue;
        };
        let device = Arc::clone(&folded.device);
        let ((marks, marks_case), (args, args_case)) = (compute.marks, compute.args);
        let image = PassRegion::image(0);
        for round in 0..FOLDED_ROUNDS {
            // (d) A write by compute read by a copy.
            FoldedCompute::zero(&device, marks, FoldedCompute::MARKS_BYTES);
            FoldedCompute::open_region(&device);
            let marked = compute_tape(&device, QueueRole::Compute, image, |pass| {
                assert_eq!(pass.set_pipeline(compute.mark_groups), Ok(()));
                let words = kernel_bytes([MARKED_SIDE, 0, 0, 0], marks_case);
                assert_eq!(pass.push_data(&words), Ok(()));
                pass.dispatch([MARKED_SIDE, MARKED_SIDE, 1]);
            });
            let last = FoldedCompute::MARKS_BYTES - 4;
            let (read, ticket) = FoldedCompute::read_words(&folded, &[], (marks, last, 1));
            let read = folded.image(vec![read], vec![marked], ticket);
            assert_eq!(
                words_of(&read),
                [1],
                "{api:?} {round} (d): the copy reads what the compute waited for wrote"
            );
            // (e) A write by a copy read by a compute.
            FoldedCompute::zero(&device, marks, FoldedCompute::MARKS_BYTES);
            FoldedCompute::zero(&device, args, ONE_DRAW_BYTES);
            FoldedCompute::write(&device, compute.source, &DISPATCH);
            folded.prepare(SECOND, FIRST.0);
            FoldedCompute::open_region(&device);
            let (large, source) = (folded.source_copy(), compute.source);
            let copied = copies_tape(&device, QueueRole::Compute, image, |pass| {
                pass.copy_texture(&large);
                pass.copy_buffer(&BufferCopy {
                    from: range(source, 0, DISPATCH_BYTES),
                    to: args,
                    to_offset: 0,
                });
            });
            let dispatched = compute_tape(&device, QueueRole::Main, image, |pass| {
                assert_eq!(pass.set_pipeline(compute.mark_groups), Ok(()));
                let words = kernel_bytes([DISPATCH[0], 0, 0, 0], marks_case);
                assert_eq!(pass.push_data(&words), Ok(()));
                pass.dispatch_indirect(range(args, 0, DISPATCH_BYTES));
            });
            let (read, ticket) =
                FoldedCompute::read_words(&folded, &[AFTER_COMPUTE], (marks, 0, 5));
            let read = folded.image(vec![dispatched, read], vec![copied], ticket);
            assert_eq!(
                words_of(&read),
                [1, 1, 1, 1, 0],
                "{api:?} {round} (e): the compute reads the arguments the copy waited for wrote"
            );
            // (f) A copy, then a compute, after a render pass of the queue waited for.
            FoldedCompute::write(&device, args, &DRAW);
            folded.prepare(OTHER, OTHER);
            FoldedCompute::open_region(&device);
            let (small, source) = (folded.small, compute.source);
            let large = folded.source_copy();
            let slow = copies_tape(&device, QueueRole::Compute, image, |pass| {
                pass.copy_texture(&large);
                // At the end of the pass: a cut is refused inside a pass of drawing.
                pass.cuts(&[COPY_TO_DRAW]);
            });
            let drawn = render_tape(
                &device,
                QueueRole::Compute,
                image,
                (&[cleared(small, OTHER)], None),
                |pass| {
                    assert_eq!(pass.set_pipeline(compute.triangle), Ok(()));
                    assert_eq!(pass.push_data(&float_bytes(FIRST.0)), Ok(()));
                    pass.draw_one_indirect(range(args, 0, ONE_DRAW_BYTES));
                },
            );
            let leading = copies_tape(&device, QueueRole::Main, image, |pass| {
                pass.copy_buffer(&BufferCopy {
                    from: range(source, 0, ONE_DRAW_BYTES),
                    to: marks,
                    to_offset: 0,
                });
            });
            let overwritten = compute_tape(&device, QueueRole::Main, image, |pass| {
                assert_eq!(pass.set_pipeline(compute.write_args), Ok(()));
                assert_eq!(pass.push_data(&kernel_bytes([0; 4], args_case)), Ok(()));
                pass.dispatch([1, 1, 1]);
            });
            let mut ticket = None;
            let read = copies_tape(&device, QueueRole::Main, PassRegion::without(), |pass| {
                pass.cuts(&[AFTER_COLOUR]);
                ticket = pass
                    .read_back(
                        &folded.ring,
                        ReadSource::Texture {
                            from: TextureRegion::corner(small),
                            extent: EXTENT,
                            format: COLOUR,
                        },
                    )
                    .ok();
            });
            let ticket = ticket.unwrap_or_else(|| panic!("a ticket"));
            let texels = folded.image(vec![leading, overwritten, read], vec![slow, drawn], ticket);
            assert!(
                all_texels(&texels, FIRST.1),
                "{api:?} {round} (f): the compute after the leading copy waits for the render pass"
            );
        }
    }
}

/// `pipeline_is_made_off_the_workers_of_the_image` (`151-gpu-decision-062-a-reprendre.md` line 8
/// (a) and (d); spec `331-carte-graphique-metal-dessin-et-calcul` point 1): with the module `gpu`
/// installed by a host, on Metal 4 and Metal 3, a pipeline asked from the thread of the test is
/// made by a work of the module on a worker of the service family, never on a worker of the frame
/// nor on the thread that asked; it becomes ready. Under the debug assertions alone, the barrier
/// of the aids of the host of the modules. Fault seen failing: the creation made at once on the
/// thread that asks, as `create_pipeline_now` does.
#[cfg(debug_assertions)]
#[test]
#[ignore = "run by the step sealed-draw of tools/check.sh, with the sealed test shaders"]
fn pipeline_is_made_off_the_workers_of_the_image() {
    use t3dd_base::sync::MutexThroughPoison;
    use t3dd_gpu::{GpuMetalSettings, module_device};
    use t3dd_module::ModuleState;
    use t3dd_settings::SettingSetValue;
    use t3dd_tasks::Scheduler;
    use t3dd_tasks::test_support::{WorkerRole, worker_role_of};
    use t3dd_topology::test_support::{TEST_CORES, one_level_machine};

    use crate::pipeline::MADE_ON;

    for api in BOTH_PATHS {
        // The path and the package, read on a device of the test first, said skipped as every
        // test of the realization says it.
        {
            let Some(device) = open(&DeviceOptions {
                metal_api: api,
                ..DeviceOptions::default()
            }) else {
                continue;
            };
            if sealed_shaders(&device).is_none() {
                continue;
            }
        }
        let scheduler = Scheduler::start(
            &t3dd_tasks::test_support::test_config(),
            &one_level_machine(TEST_CORES),
        )
        .unwrap_or_else(|error| panic!("the scheduler: {error}"));
        let settings: Vec<Box<dyn SettingSetValue>> = vec![Box::new(GpuMetalSettings { api })];
        let (mut host, mut world) = hosted::prepared(&scheduler, &settings)
            .unwrap_or_else(|error| panic!("{api:?}: {error}"));
        assert_eq!(hosted::serve(&mut host, &mut world).failed, 0, "{api:?}");
        assert_eq!(
            host.board().state_of("gpu"),
            Some(ModuleState::On),
            "{api:?}"
        );
        let device = module_device(&world)
            .and_then(|weak| weak.upgrade())
            .unwrap_or_else(|| panic!("{api:?}: the module opened its device"));
        let shaders = sealed_shaders(&device)
            .unwrap_or_else(|| panic!("{api:?}: the package, read before, is read again"));
        let made_here = t3dd_collections::intern("made_off_the_workers_of_the_image")
            .unwrap_or_else(|error| panic!("a name: {error:?}"));
        let id = device.create_pipeline(&shaders.triangle(COLOUR, made_here, account()));
        let deadline = Instant::now() + TEST_WAIT_LIMIT;
        while device.pipeline_state(id) == PipelineState::Pending {
            assert!(Instant::now() < deadline, "{api:?}: the pipeline is made");
            let _ = hosted::serve(&mut host, &mut world);
            std::thread::yield_now();
        }
        assert_eq!(device.pipeline_state(id), PipelineState::Ready, "{api:?}");
        let here = std::thread::current().name().map(String::from);
        let threads: Vec<Option<String>> = MADE_ON
            .locked()
            .iter()
            .filter(|(name, _)| *name == made_here)
            .map(|(_, thread)| thread.clone())
            .collect();
        assert!(!threads.is_empty(), "{api:?}: the realization made it");
        for thread in threads {
            assert_ne!(thread, here, "{api:?}: never on the thread that asks");
            let role = thread.as_deref().and_then(worker_role_of);
            assert!(
                role.is_some_and(WorkerRole::of_service_family),
                "{api:?}: made on a worker of service, not on {thread:?}"
            );
        }
        MADE_ON.locked().retain(|(name, _)| *name != made_here);
        assert_eq!(device.release_pipeline(id), Ok(()), "{api:?}");
        drop(device);
        hosted::stop(&mut host, &mut world);
    }
}

/// The module `gpu` on the realization of Metal alone, installed by a host of the modules for
/// `pipeline_is_made_off_the_workers_of_the_image`, as `tests/present_host/mod.rs` installs it for
/// the tests of the crate's programs, which this library cannot name.
#[cfg(debug_assertions)]
mod hosted {
    use std::sync::Arc;

    use t3dd_base::{HostKind, HostSet, ModuleName, MonotonicClock, NO_MODULES, TrackId};
    use t3dd_command::test_support::test_registry_builder;
    use t3dd_command::{Capabilities, HostFacts};
    use t3dd_ecs::World;
    use t3dd_ecs::test_support::test_world;
    use t3dd_gpu::GpuModule;
    use t3dd_module::test_support::{
        self, PrepareGiven, TEST_DEDICATED_THREADS, host_values, types_of,
    };
    use t3dd_module::{
        ChangeCause, ModuleHost, PresentModule, ServeLent, ServeReport, ServiceContext,
    };
    use t3dd_settings::{FactSet, SettingSetValue};
    use t3dd_tasks::Scheduler;

    /// The module `gpu` on the realization of Metal alone.
    static MODULE: GpuModule = GpuModule::new(&[crate::REALIZATION], None);
    static PRESENT: PresentModule = PresentModule::new(
        ModuleName("gpu"),
        &[],
        HostSet::of(&[HostKind::Editor]),
        &MODULE,
    );

    /// A host of the module `gpu` alone, its commands registered, prepared on `scheduler` with
    /// `settings`, and the world of its state; or what refused, said.
    pub(super) fn prepared(
        scheduler: &Scheduler,
        settings: &[Box<dyn SettingSetValue>],
    ) -> Result<(ModuleHost, World), String> {
        let mut builder = test_registry_builder(
            NO_MODULES,
            HostFacts {
                capabilities: Capabilities::GPU,
                ..HostFacts::for_tests()
            },
        );
        let clock = MonotonicClock::start();
        let mut host = ModuleHost::declare(
            &[&PRESENT],
            NO_MODULES,
            host_values(TEST_DEDICATED_THREADS),
            clock,
        )
        .map_err(|error| format!("the host: {error}"))?;
        for (_, declared) in host.declarations() {
            for set in declared.command_sets() {
                builder
                    .add_set(set)
                    .map_err(|error| format!("the commands of the module: {error}"))?;
            }
        }
        let commands = Arc::new(
            builder
                .freeze()
                .map_err(|error| format!("the commands: {error}"))?,
        );
        let facts = FactSet::new();
        let given = PrepareGiven {
            facts: &facts,
            settings,
            clock,
        };
        test_support::prepare(&mut host, scheduler, &commands, &given, &|_| true)
            .map_err(|error| format!("the preparation: {error}"))?;
        let world = test_world(types_of(&host)).map_err(|error| format!("the world: {error}"))?;
        Ok((host, world))
    }

    /// The context of a service of the module on `world`, without a board of the outputs.
    fn context(world: &mut World) -> ServiceContext<'_> {
        ServiceContext {
            track: TrackId::MAIN,
            world,
            output: None,
        }
    }

    /// One service point of `host` on `world`.
    pub(super) fn serve(host: &mut ModuleHost, world: &mut World) -> ServeReport {
        let wanted = host.board().wanted_generation();
        host.graphs_in_force(wanted);
        host.serve(
            &mut context(world),
            ServeLent {
                settings: None,
                budget: None,
            },
        )
    }

    /// Stops every module of `host`.
    pub(super) fn stop(host: &mut ModuleHost, world: &mut World) {
        host.stop_all(&mut context(world), ChangeCause::HostStop);
    }
}
