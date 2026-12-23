//! The tests of the realization that read the package of sealed test shaders
//! (`docs/specs/P2-fenetre-carte-graphique-et-affichage/010-carte-graphique/001-gpu-sommaire-et-validation.md` line 8 (c) and (d); spec
//! `331-carte-graphique-metal-dessin-et-calcul` point 16): each runs on Metal 4 and Metal 3, is
//! ignored by the plain run of the tests, and is run by the step `sealed-draw` of `tools/check.sh`,
//! one at a time, with the package the tooling sealed and the key of the build it is signed by
//! (`057-workspace-decision-049-validation.md` point 6). Without the package each says
//! `skipped:`, which fails that step; a package named and unreadable fails the test.

use std::sync::Arc;
use std::time::Instant;

use t3dd_base::test_support::TEST_WAIT_LIMIT;
use t3dd_gpu::conformance::{
    CaseComparison, CaseFailure, CaseOutcome, ConformanceCase, SealedKernel, WRITE_ID_PUSH_BYTES,
    open_reference, play, service_point,
};
use t3dd_gpu::{
    AccessMask, BufferCopy, BufferId, BufferRange, BufferRef, BufferUsage,
    COMPUTE_PIPELINE_OUTSIDE_ITS_PASS, CommandTape, CompareOp, DRAW_ARGS_BYTES, DepthAttachment,
    DepthState, DeviceOptions, DrawArgs, GpuDevice, GpuError, GpuHandleSettings, ImageTape,
    MemoryKind, MetalApi, PassHeader, PassRecorder, PassRegion, PipelineId, PipelineState,
    QueueRole, RENDER_PIPELINE_OUTSIDE_ITS_PASS, ReadOutcome, ReadTicket, ReadbackRing,
    RegionOutcome, RenderPassDesc, ResourceState, SkipReason, StageMask, StoreAction, SyncCut,
    TextureDesc, TextureFormat, TextureId, TextureUsage, UploadSpan, ViewDesc, ViewResource,
};

use super::draw::{
    AFTER_COMPUTE, BLACK, COLOUR, COLOUR_TO_DRAWS, DEPTH, DISPATCH_BYTES, DrawCard, ONE_TRIANGLE,
    TRIANGLE, TWO_TRIANGLES, case_of, cleared, compute_tape, copies_tape, depth_cleared,
    float_bytes, kernel_bytes, lease_of, range, read_buffer_tape, ready_pipeline, render_tape,
    sealed_shaders, upload_into, view_case, words_of,
};
use super::{
    AFTER_COLOUR, EXTENT, FIRST, FOLDED_ROUNDS, FOLDED_SIDE, Folded, SECOND, account, all_texels,
    buffer_desc, encode_alone, images, name, open, paths, read_ticket, run_tapes, served_until,
};

// What a shader reads through a sampler.
mod samplers;

/// Fixed (test): a red the triangle is drawn in, and the texel it gives.
const RED: ([f32; 4], [u8; 4]) = ([1.0, 0.0, 0.0, 1.0], [255, 0, 0, 255]);
/// Fixed (test): the texel of the nearer triangle of the pair, red.
const NEAR: [u8; 4] = RED.1;
/// Fixed (test): the texel of the farther triangle of the pair, green.
const FAR: [u8; 4] = [0, 255, 0, 255];

/// The test of depth of the pair: the nearer passes, and writes its depth.
const NEAREST: DepthState = DepthState {
    compare: CompareOp::Less,
    write: true,
};

/// `depth_state_follows_its_pipeline` (`docs/specs/P2-fenetre-carte-graphique-et-affichage/010-carte-graphique/001-gpu-sommaire-et-validation.md` line 8 (a) and (d);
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
    for api in paths() {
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
        // Each pass: the pipelines posed in turn, the texel its target holds, and why.
        let passes: [(&[PipelineId], [u8; 4], &str); 4] = [
            (&[tested], NEAR, "the test of depth keeps the nearest"),
            (&[untested], FAR, "without a test, the last drawn"),
            (
                &[tested, untested],
                FAR,
                "the pipeline without a test, posed second, draws over all",
            ),
            (
                &[untested, tested],
                NEAR,
                "the pipeline with the test, posed second, keeps the nearest",
            ),
        ];
        let tapes: Vec<CommandTape> = passes
            .iter()
            .zip(targets.iter().zip(depths))
            .map(|((order, _, _), (target, depth))| {
                draw.render(
                    PassRegion::without(),
                    (&[cleared(*target, BLACK.0)], Some(depth_cleared(depth))),
                    |pass| {
                        for pipeline in *order {
                            assert_eq!(pass.set_pipeline(*pipeline), Ok(()));
                            pass.draw(&TWO_TRIANGLES);
                        }
                    },
                )
            })
            .collect();
        draw.card.run(&tapes.iter().collect::<Vec<_>>());
        for (target, (_, texel, said)) in targets.iter().zip(passes) {
            assert!(
                all_texels(&draw.texels(*target), texel, 1),
                "{api:?}: {said}"
            );
        }
    }
}

/// Fixed (test): the second triangle of the pair, the farther.
const SECOND_TRIANGLE: DrawArgs = DrawArgs {
    first_vertex: ONE_TRIANGLE.vertex_count,
    ..ONE_TRIANGLE
};

/// The tape of a pass that stores the farthest in `depth`: what a later pass reads there if it
/// loads a depth no part of it stored.
fn farthest_stored(draw: &DrawCard, depth: TextureId) -> CommandTape {
    let stored = DepthAttachment {
        store: StoreAction::Store,
        ..depth_cleared(depth)
    };
    draw.render(PassRegion::without(), (&[], Some(stored)), |_| {})
}

/// `a_cut_between_two_draws_keeps_what_they_drew` (spec
/// `331-carte-graphique-metal-dessin-et-calcul` point 20): a cut between two draws of a render pass
/// ends the pass and opens it again, what it posed posed again. The nearer triangle, the cut, then
/// the farther one, behind the test of depth, the depth not stored by the pass: the nearer stays,
/// so that the colour and the depth went from one part to the next. The memory of the depth holds the
/// farthest beforehand, stored by a pass of its own: a depth not stored at the cut reads so, and the
/// farther is drawn. Pushed data posed before the
/// cut reaches the draw after it. Nothing is skipped, and the texels are those of the same pass
/// without the cut. On each path. Fault seen failing: the targets cleared again, the farther drawn;
/// the pushed data not posed again; the depth not stored by the first part.
#[test]
#[ignore = "run by the step sealed-draw of tools/check.sh, with the sealed test shaders"]
fn a_cut_between_two_draws_keeps_what_they_drew() {
    for api in paths() {
        let Some(mut draw) = DrawCard::open(api) else {
            continue;
        };
        let cuts: [&[SyncCut]; 2] = [&[], &[COLOUR_TO_DRAWS]];
        let (pairs, pushed) = (cuts.map(|_| draw.target()), cuts.map(|_| draw.target()));
        let depths = cuts.map(|_| draw.depth_target());
        draw.card.settle();
        let farthest = depths.map(|depth| farthest_stored(&draw, depth));
        draw.card.run(&farthest.iter().collect::<Vec<_>>());
        let pair = draw.pipeline(&draw.shaders.depth_pair(
            (COLOUR, DEPTH),
            Some(NEAREST),
            name(),
            account(),
        ));
        let triangle = draw.triangle();
        let lease = draw.lease();
        let region = lease.pass_region();
        let mut tapes = Vec::new();
        for ((cut, depth), (pair_target, pushed_target)) in
            cuts.iter().zip(depths).zip(pairs.iter().zip(&pushed))
        {
            tapes.push(draw.render(
                region,
                (
                    &[cleared(*pair_target, BLACK.0)],
                    Some(depth_cleared(depth)),
                ),
                |pass| {
                    assert_eq!(pass.set_pipeline(pair), Ok(()));
                    pass.draw(&ONE_TRIANGLE);
                    pass.cuts(cut);
                    pass.draw(&SECOND_TRIANGLE);
                },
            ));
            tapes.push(draw.render(
                region,
                (&[cleared(*pushed_target, BLACK.0)], None),
                |pass| {
                    assert_eq!(pass.set_pipeline(triangle), Ok(()));
                    assert_eq!(pass.push_data(&float_bytes(TRIANGLE.0)), Ok(()));
                    pass.draw(&ONE_TRIANGLE);
                    assert_eq!(pass.push_data(&float_bytes(RED.0)), Ok(()));
                    pass.cuts(cut);
                    pass.draw(&ONE_TRIANGLE);
                },
            ));
        }
        let tapes: Vec<&CommandTape> = tapes.iter().collect();
        let report = encode_alone(draw.device(), &tapes);
        assert_eq!(
            report.skipped,
            [0; SkipReason::COUNT],
            "{api:?}: {report:?}"
        );
        draw.submit(&tapes, lease);
        for (cut, (pair_target, pushed_target)) in cuts.iter().zip(pairs.iter().zip(&pushed)) {
            assert!(
                all_texels(&draw.texels(*pair_target), NEAR, 1),
                "{api:?}: the nearer stays, cuts: {}",
                cut.len()
            );
            assert!(
                all_texels(&draw.texels(*pushed_target), RED.1, 1),
                "{api:?}: the data pushed last, cuts: {}",
                cut.len()
            );
        }
    }
}

/// `a_pass_in_three_tapes_is_one_pass` (spec
/// `331-carte-graphique-metal-dessin-et-calcul` point 20): a render pass recorded in three tapes, the
/// first suspending it, the second resuming and suspending it, the third resuming it, encoded in one
/// batch on each path, with and without a cut between two draws of the second. The nearer triangle
/// drawn by one tape, the farther by the two others, behind the test of depth, the depth not stored
/// by the pass and its memory holding the farthest beforehand: the nearer stays whichever tape drew
/// it, so that each tape drew, and the colour and the depth went from each to the next. Fault seen
/// failing: the tapes suspended and resumed in one command buffer, which the validation of Metal 4
/// refuses, the nearer of the first tape lost.
#[test]
#[ignore = "run by the step sealed-draw of tools/check.sh, with the sealed test shaders"]
fn a_pass_in_three_tapes_is_one_pass() {
    /// Fixed (test): the tapes of the pass.
    const TAPES: usize = 3;
    for api in paths() {
        let Some(mut draw) = DrawCard::open(api) else {
            continue;
        };
        let cases: Vec<(usize, bool)> = (0..TAPES)
            .flat_map(|near| [(near, false), (near, true)])
            .collect();
        let targets: Vec<_> = cases
            .iter()
            .map(|_| (draw.target(), draw.depth_target()))
            .collect();
        draw.card.settle();
        let pair = draw.pipeline(&draw.shaders.depth_pair(
            (COLOUR, DEPTH),
            Some(NEAREST),
            name(),
            account(),
        ));
        for ((near, cut), (target, depth)) in cases.into_iter().zip(targets) {
            let farthest = farthest_stored(&draw, depth);
            draw.card.run(&[&farthest]);
            let tapes: Vec<CommandTape> = (0..TAPES)
                .map(|rank| {
                    let pass = RenderPassDesc {
                        colors: &[cleared(target, BLACK.0)],
                        depth: Some(depth_cleared(depth)),
                        resumes: rank > 0,
                        suspends: rank + 1 < TAPES,
                    };
                    let header = PassHeader::on(1, QueueRole::Main, PassRegion::without());
                    let triangle = if rank == near {
                        ONE_TRIANGLE
                    } else {
                        SECOND_TRIANGLE
                    };
                    draw.device()
                        .begin_render(&pass, &header)
                        .and_then(|mut recorder| {
                            assert_eq!(recorder.set_pipeline(pair), Ok(()));
                            recorder.draw(&triangle);
                            if cut && rank == 1 {
                                recorder.cuts(&[COLOUR_TO_DRAWS]);
                                recorder.draw(&SECOND_TRIANGLE);
                            }
                            recorder.finish()
                        })
                        .unwrap_or_else(|error| panic!("a tape of the pass: {error:?}"))
                })
                .collect();
            let tapes: Vec<&CommandTape> = tapes.iter().collect();
            let report = encode_alone(draw.device(), &tapes);
            assert_eq!(
                report.skipped,
                [0; SkipReason::COUNT],
                "{api:?}, near {near}, cut {cut}: {report:?}"
            );
            draw.card.run(&tapes);
            assert!(
                all_texels(&draw.texels(target), NEAR, 1),
                "{api:?}: the nearer, of tape {near}, stays, cut: {cut}"
            );
        }
    }
}

/// `push_data_reaches_the_shader` ((d); spec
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
    for api in paths() {
        let Some(mut draw) = DrawCard::open(api) else {
            continue;
        };
        let (first, second) = (draw.target(), draw.target());
        let written = draw
            .card
            .buffer(BufferUsage::SHADER_WRITE.with(BufferUsage::COPY_SOURCE));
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
            all_texels(&draw.texels(first), RED.1, 1),
            "{api:?}: the first draw reads its colour"
        );
        assert!(
            all_texels(&draw.texels(second), TRIANGLE.1, 1),
            "{api:?}: the last draw reads the colour pushed last"
        );
        assert_eq!(
            draw.card.buffer_words(AFTER_COMPUTE, written, 4),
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
        let report = encode_alone(draw.device(), &[&without]);
        assert_eq!(
            (report.skipped[SkipReason::Faulty.rank()], report.first_skip),
            (
                1,
                Some(GpuError::UsageMismatch {
                    what: "an upload in a pass without a region"
                })
            ),
            "{api:?}: pushed data without a region"
        );
    }
}

/// `a_copy_in_a_pass_of_compute_keeps_its_pipeline_and_its_data` (spec
/// `331-carte-graphique-metal-dessin-et-calcul` point 8): a copy in a tape of compute ends its pass
/// of compute at the boundary; the next dispatch opens it again, its declaration armed again, the
/// pipeline and the pushed data of the tape posed again. A tape of compute pushes four words to
/// `write_args` and dispatches; a fill then writes zeros over the buffer; a last dispatch, with
/// neither a pipeline nor data posed after the fill, writes the words again. Nothing skipped. On
/// each path. Fault seen failing: the pass kept open after the fill, the last dispatch skipped and
/// the buffer left at zero.
#[test]
#[ignore = "run by the step sealed-draw of tools/check.sh, with the sealed test shaders"]
fn a_copy_in_a_pass_of_compute_keeps_its_pipeline_and_its_data() {
    /// Fixed (test): the words pushed to the kernel.
    const WORDS: [u32; 4] = [19, 23, 29, 31];
    /// The writes of the kernel made visible to the fill that follows.
    const BEFORE_FILL: SyncCut = SyncCut::Stages {
        before: StageMask::COMPUTE,
        after: StageMask::COPY,
        before_access: AccessMask::SHADER_WRITE,
        after_access: AccessMask::COPY_WRITE,
    };
    /// The fill made visible to the kernel that follows.
    const AFTER_FILL: SyncCut = SyncCut::Stages {
        before: StageMask::COPY,
        after: StageMask::COMPUTE,
        before_access: AccessMask::COPY_WRITE,
        after_access: AccessMask::SHADER_WRITE,
    };
    for api in paths() {
        let Some(mut draw) = DrawCard::open(api) else {
            continue;
        };
        let written = draw.card.buffer(
            BufferUsage::SHADER_WRITE
                .with(BufferUsage::COPY_SOURCE)
                .with(BufferUsage::COPY_DESTINATION),
        );
        draw.card.settle();
        let case = draw.view(written);
        let write_args = draw.kernel(SealedKernel::WriteArgs);
        let lease = draw.lease();
        let region = lease.pass_region();
        let tape = draw.compute(region, |pass| {
            assert_eq!(pass.set_pipeline(write_args), Ok(()));
            assert_eq!(pass.push_data(&kernel_bytes(WORDS, case)), Ok(()));
            pass.dispatch([1, 1, 1]);
            pass.cuts(&[BEFORE_FILL]);
            pass.fill_buffer(range(written, 0, DISPATCH_BYTES + 4), 0);
            pass.cuts(&[AFTER_FILL]);
            pass.dispatch([1, 1, 1]);
        });
        let report = encode_alone(draw.device(), &[&tape]);
        assert_eq!(
            report.skipped,
            [0; SkipReason::COUNT],
            "{api:?}: {report:?}"
        );
        draw.submit(&[&tape], lease);
        assert_eq!(
            draw.card.buffer_words(AFTER_COMPUTE, written, 4),
            WORDS,
            "{api:?}: the dispatch after the fill writes the words again"
        );
    }
}

/// `pipelines_hold_their_own_bound` (spec `331-carte-graphique-metal-dessin-et-calcul` point 4):
/// `gpu.objects.max_pipelines` bounds the pipelines alone; the states of depth they share have
/// their own room. At the lowest bound, a pipeline that tests depth, then pipelines of the
/// triangle up to the bound, are all made; one more is refused by `gpu.table_full`, naming the
/// setting. Once one is given back and the service point gave its object back, one more is made.
/// On each path. Fault seen failing: the state of depth counted with the pipelines, the last one
/// within the bound refused by the boundary as a case of a full table.
#[test]
#[ignore = "run by the step sealed-draw of tools/check.sh, with the sealed test shaders"]
fn pipelines_hold_their_own_bound() {
    let most = *GpuHandleSettings::MAX_PIPELINES_RANGE.start();
    for api in paths() {
        let mut options = DeviceOptions {
            metal_api: api,
            ..DeviceOptions::default()
        };
        options.objects.objects.max_pipelines = most;
        let Some(draw) = DrawCard::with(options) else {
            continue;
        };
        let device = draw.device();
        let tested = draw
            .shaders
            .depth_pair((COLOUR, DEPTH), Some(NEAREST), name(), account());
        let mut made = vec![draw.pipeline(&tested)];
        while made.len() < most as usize {
            made.push(draw.triangle());
        }
        let past = device.create_pipeline_now(&draw.shaders.triangle(COLOUR, name(), account()));
        assert_eq!(
            device.pipeline_state(past),
            PipelineState::Failed {
                error: GpuError::TableFull {
                    table: "pipelines",
                    capacity: most,
                    setting: GpuHandleSettings::MAX_PIPELINES_NAME,
                }
            },
            "{api:?}"
        );
        // A pipeline given back makes room again, once the service point gave its object back.
        let given = made.pop().unwrap_or_else(|| panic!("a pipeline made"));
        assert_eq!(device.release_pipeline(given), Ok(()));
        served_until(
            || device.serve_objects(),
            "a pipeline given back makes room",
            || {
                let again =
                    device.create_pipeline_now(&draw.shaders.triangle(COLOUR, name(), account()));
                device.pipeline_state(again) == PipelineState::Ready
            },
        );
    }
}

/// `a_pipeline_outside_its_pass_is_skipped` on Metal (spec
/// `331-carte-graphique-metal-dessin-et-calcul` point 12), as on the reference: a pipeline of
/// compute posed in a render pass, a render pipeline in a pass of compute, and either in a pass of
/// copies are skipped and counted `Faulty` (`gpu.usage_mismatch`, one message each, the
/// reference's); the pipeline of its own sort is posed. On each path. Fault seen failing: the
/// pipeline of compute in a render pass given to the boundary, refused by it
/// (`gpu.invalid_description`).
#[test]
#[ignore = "run by the step sealed-draw of tools/check.sh, with the sealed test shaders"]
fn a_pipeline_outside_its_pass_is_skipped() {
    for api in paths() {
        let Some(mut draw) = DrawCard::open(api) else {
            continue;
        };
        let target = draw.target();
        draw.card.settle();
        let (triangle, kernel) = (draw.triangle(), draw.kernel(SealedKernel::WriteArgs));
        let misused = |what| Some(GpuError::UsageMismatch { what });
        let render = draw.render(
            PassRegion::without(),
            (&[cleared(target, BLACK.0)], None),
            |pass| {
                assert_eq!(pass.set_pipeline(triangle), Ok(()));
                assert_eq!(pass.set_pipeline(kernel), Ok(()));
            },
        );
        let report = encode_alone(draw.device(), &[&render]);
        assert_eq!(
            (report.skipped[SkipReason::Faulty.rank()], report.first_skip),
            (1, misused(COMPUTE_PIPELINE_OUTSIDE_ITS_PASS)),
            "{api:?}: {report:?}"
        );
        let compute = draw.compute(PassRegion::without(), |pass| {
            assert_eq!(pass.set_pipeline(kernel), Ok(()));
            assert_eq!(pass.set_pipeline(triangle), Ok(()));
        });
        let report = encode_alone(draw.device(), &[&compute]);
        assert_eq!(
            (report.skipped[SkipReason::Faulty.rank()], report.first_skip),
            (1, misused(RENDER_PIPELINE_OUTSIDE_ITS_PASS)),
            "{api:?}: {report:?}"
        );
        let copies = copies_tape(
            draw.device(),
            QueueRole::Main,
            PassRegion::without(),
            |pass| {
                assert_eq!(pass.set_pipeline(triangle), Ok(()));
                assert_eq!(pass.set_pipeline(kernel), Ok(()));
            },
        );
        let report = encode_alone(draw.device(), &[&copies]);
        assert_eq!(
            report.skipped[SkipReason::Faulty.rank()],
            2,
            "{api:?}: {report:?}"
        );
    }
}

/// `draw_on_a_pipeline_not_ready_is_refused` (`docs/specs/P2-fenetre-carte-graphique-et-affichage/010-carte-graphique/001-gpu-sommaire-et-validation.md` line 8 (d);
/// `docs/specs/P3-rendu-3d-editeur-et-personnages/013-shaders-et-pipelines/001-shaders-et-pipelines-sommaire-et-validation.md` G-S2): a pipeline is posed only once ready. A creation asked before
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
    for api in paths() {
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
            all_texels(&draw.texels(target), TRIANGLE.1, 1),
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
        let report = encode_alone(draw.device(), &[&stale]);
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
            all_texels(&draw.texels(target), BLACK.1, 1),
            "{api:?}: a draw without its pipeline draws nothing"
        );
        for pipeline in [failed, pending, again] {
            assert_eq!(draw.device().release_pipeline(pipeline), Ok(()), "{api:?}");
        }
    }
}

/// `drawing_cases_agree_under_both_paths` (`docs/specs/P2-fenetre-carte-graphique-et-affichage/010-carte-graphique/001-gpu-sommaire-et-validation.md` line 8 (d)): the
/// cases of the conformance suite that draw or dispatch agree with the reference under Metal 4 and
/// Metal 3, each played with the package: `one_indirect_draw_reads_its_arguments`. A case that
/// says it has nothing to draw with fails here, where the package is read.
#[test]
#[ignore = "run by the step sealed-draw of tools/check.sh, with the sealed test shaders"]
fn drawing_cases_agree_under_both_paths() {
    let case = ConformanceCase::OneIndirectDraw;
    let reference = open_reference().unwrap_or_else(|error| panic!("the reference: {error:?}"));
    // The reference does not depend on the path: played once.
    let reference = play(&reference, case, TEST_WAIT_LIMIT);
    for api in paths() {
        let Some(device) = sealed_device(api) else {
            continue;
        };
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
            reference,
        };
        assert!(
            matches!(comparison.played, CaseOutcome::Played { .. }) && comparison.agrees(),
            "{api:?}: {} agrees with the reference: {comparison:?}",
            case.name()
        );
    }
}

/// The device of `api` when it reads the package; `None`, said skipped, without the path or the
/// package.
fn sealed_device(api: MetalApi) -> Option<GpuDevice> {
    let device = open(&DeviceOptions {
        metal_api: api,
        ..DeviceOptions::default()
    })?;
    sealed_shaders(&device).map(|_| device)
}

/// Fixed (test): the side of the grid of groups the kernel that marks runs in the case (d) of the
/// folded queue: large, so that a write the wait does not order is still running when the copy
/// that waits starts.
const MARKED_SIDE: u32 = 1024;

/// What the cases of compute of the folded queue add to its device: their pipelines, and the
/// buffers they write.
struct FoldedCompute {
    triangle: PipelineId,
    mark_groups: PipelineId,
    read_texels: PipelineId,
    /// The marks of the groups, one word a group of the grid, and the case of its view.
    marks: (BufferId, u32),
    /// The arguments of a dispatch, written by a copy.
    args: BufferId,
    /// The arguments copied into `args` in case (e), and the bytes the leading copy of case (f)
    /// copies.
    source: BufferId,
    /// The texture the render pass of case (f) draws and its compute reads, and the case of its
    /// view.
    drawn: (TextureId, u32),
    /// What the compute of case (f) read, one word a texel, and the case of its view.
    read: (BufferId, u32),
}

impl FoldedCompute {
    /// Fixed (test): the bytes of the marks.
    const MARKS_BYTES: u64 = MARKED_SIDE as u64 * MARKED_SIDE as u64 * 4;
    /// Fixed (test): the bytes of what the compute of case (f) reads, one word a texel of the
    /// corner of [`EXTENT`].
    const READ_BYTES: u64 = EXTENT[0] as u64 * EXTENT[1] as u64 * 4;

    /// The pipelines and the buffers on the device of `folded`; `None`, said, without the package.
    fn open(folded: &Folded) -> Option<Self> {
        let device: &GpuDevice = &folded.device;
        let shaders = sealed_shaders(device)?;
        let made = |desc| ready_pipeline(device, &desc);
        let triangle = made(shaders.triangle(COLOUR, name(), account()));
        let mark_groups = made(shaders.kernel(SealedKernel::MarkGroups, name(), account()));
        let read_texels = made(shaders.kernel(SealedKernel::ReadTexels, name(), account()));
        let written = BufferUsage::SHADER_WRITE
            .with(BufferUsage::INDIRECT)
            .with(BufferUsage::COPY_SOURCE)
            .with(BufferUsage::COPY_DESTINATION);
        let [marks, args, source, read] = [
            Self::MARKS_BYTES,
            DRAW_ARGS_BYTES,
            DRAW_ARGS_BYTES,
            Self::READ_BYTES,
        ]
        .map(|bytes| {
            device
                .create_buffer(&buffer_desc(bytes, MemoryKind::Device, written), None)
                .unwrap_or_else(|error| panic!("a buffer: {error:?}"))
        });
        served_until(
            || device.serve_objects(),
            "the buffers become resident",
            || {
                [marks, args, source, read]
                    .iter()
                    .all(|buffer| device.buffer_state(*buffer) == ResourceState::Ready)
            },
        );
        let drawn = device
            .create_texture(
                &TextureDesc::one_level(
                    [FOLDED_SIDE, FOLDED_SIDE],
                    COLOUR,
                    TextureUsage::RENDER_TARGET.with(TextureUsage::SHADER_READ),
                    account(),
                    name(),
                ),
                None,
            )
            .unwrap_or_else(|error| panic!("a texture: {error:?}"));
        let seen = ViewDesc {
            resource: ViewResource::Texture(drawn),
            writable: false,
        };
        Some(Self {
            triangle,
            mark_groups,
            read_texels,
            marks: (marks, view_case(device, marks)),
            args,
            source,
            drawn: (drawn, case_of(device, seen)),
            read: (read, view_case(device, read)),
        })
    }

    /// Records the pass of copies `record` fills, submits it in the background, and waits.
    fn background(device: &GpuDevice, record: impl FnOnce(&mut t3dd_gpu::PassRecorder<'_>)) {
        let lease = lease_of(device);
        let tape = copies_tape(device, QueueRole::Main, lease.pass_region(), record);
        run_tapes(device, &[&tape], Some(lease));
    }

    /// Writes `words` at the start of `buffer`, in the background, and waits.
    fn write(device: &GpuDevice, buffer: BufferId, words: &[u32]) {
        let bytes: Vec<u8> = words.iter().flat_map(|word| word.to_le_bytes()).collect();
        Self::background(device, |pass| upload_into(pass, buffer, 0, &bytes));
    }

    /// Zeroes the first `bytes` bytes of each of `buffers`, in one pass in the background, and
    /// waits.
    fn zero(device: &GpuDevice, buffers: &[(BufferId, u64)]) {
        Self::background(device, |pass| {
            for (buffer, bytes) in buffers {
                pass.fill_buffer(range(*buffer, 0, *bytes), 0);
            }
        });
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
        read_buffer_tape(
            &folded.device,
            &folded.ring,
            cuts,
            range(buffer, offset, words * 4),
        )
    }
}

/// The cases of compute of `folded_queue_wait_orders_the_tape_that_waits`
/// (`docs/specs/P2-fenetre-carte-graphique-et-affichage/010-carte-graphique/001-gpu-sommaire-et-validation.md` line 1 (g), `docs/specs/P2-fenetre-carte-graphique-et-affichage/010-carte-graphique/001-gpu-sommaire-et-validation.md` line 4;
/// `docs/specs/P2-fenetre-carte-graphique-et-affichage/010-carte-graphique/001-gpu-sommaire-et-validation.md` line 8 (d):
/// they go with the dispatches, written by this lot), on the card, Metal 4 and Metal 3, the
/// compute queue folded on the main one, `Main` waiting for the submission of `Compute` of the
/// image, its tapes pushed first; the cases of render and copy, (a) to (c), stay in the test of
/// that name in `tests.rs`, which needs no package. (d) A write by compute read by a copy of the
/// tape that waits: the queue waited for marks each group of a grid of [`MARKED_SIDE`] squared
/// groups; the copy reads the last mark back. (e) A write by a copy read by a compute: the queue
/// waited for copies a large texture, then the arguments of a dispatch into a buffer; the tape that
/// waits dispatches the kernel that marks by those arguments, then reads its marks back. (f) The
/// tape that waits begins with a copy followed by a compute that reads what a render pass of the
/// queue waited for drew: the render pass draws the triangle over a large texture many times; the
/// kernel `read_texels` reads the corner of that texture (spec
/// `331-carte-graphique-metal-dessin-et-calcul` point 17). Every value read back is right, round
/// after round. Faults seen failing: the mark of the wait ignored by the realization, case (d)
/// reads a mark not written and case (f) a texel not drawn; the cut at the head reduced to the
/// stage of the copy, case (e) dispatches by arguments not written and case (f) reads a texel not
/// drawn.
#[test]
#[ignore = "run by the step sealed-draw of tools/check.sh, with the sealed test shaders"]
fn folded_queue_wait_orders_the_tape_that_waits() {
    /// Fixed (test): the arguments of a dispatch of two groups along each axis.
    const DISPATCH: [u32; 4] = [2, 2, 2, 0];
    /// Fixed (test): the colour the texture of case (f) is cleared to, red at 0.
    const OTHER: [f32; 4] = [0.0, 0.0, 1.0, 1.0];
    /// Fixed (test): the times the render pass of case (f) draws its whole target over, so that
    /// a read the wait does not order runs before the pass ends.
    const OVERDRAWS: u32 = 64;
    for api in paths() {
        let Some(mut folded) = Folded::open(api) else {
            continue;
        };
        let Some(compute) = FoldedCompute::open(&folded) else {
            continue;
        };
        let device = Arc::clone(&folded.device);
        let ((marks, marks_case), args) = (compute.marks, compute.args);
        let image = PassRegion::image(0);
        // Read alone, by the copies of (e) and (f): written once.
        FoldedCompute::write(&device, compute.source, &DISPATCH);
        for round in 0..FOLDED_ROUNDS {
            // (d) A write by compute read by a copy; the buffer case (f) reads into zeroed too.
            FoldedCompute::zero(
                &device,
                &[
                    (marks, FoldedCompute::MARKS_BYTES),
                    (compute.read.0, FoldedCompute::READ_BYTES),
                ],
            );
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
            FoldedCompute::zero(
                &device,
                &[(marks, FoldedCompute::MARKS_BYTES), (args, DRAW_ARGS_BYTES)],
            );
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
            // (f) A copy, then a compute that reads what a render pass of the queue waited for
            // drew.
            let (drawn, drawn_case) = compute.drawn;
            let (read, read_case) = compute.read;
            run_tapes(
                &device,
                &[&folded.clear(QueueRole::Main, drawn, OTHER)],
                None,
            );
            FoldedCompute::open_region(&device);
            let overdrawn = DrawArgs {
                instance_count: OVERDRAWS,
                ..ONE_TRIANGLE
            };
            let painted = render_tape(
                &device,
                QueueRole::Compute,
                image,
                (&[cleared(drawn, OTHER)], None),
                |pass| {
                    assert_eq!(pass.set_pipeline(compute.triangle), Ok(()));
                    assert_eq!(pass.push_data(&float_bytes(FIRST.0)), Ok(()));
                    pass.draw(&overdrawn);
                },
            );
            let leading = copies_tape(&device, QueueRole::Main, image, |pass| {
                pass.copy_buffer(&BufferCopy {
                    from: range(compute.source, 0, DRAW_ARGS_BYTES),
                    to: marks,
                    to_offset: 0,
                });
            });
            let seen = compute_tape(&device, QueueRole::Main, image, |pass| {
                assert_eq!(pass.set_pipeline(compute.read_texels), Ok(()));
                let words = kernel_bytes([EXTENT[0], drawn_case, 0, 0], read_case);
                assert_eq!(pass.push_data(&words), Ok(()));
                pass.dispatch([EXTENT[0], EXTENT[1], 1]);
            });
            let words = EXTENT[0] * EXTENT[1];
            let (back, ticket) =
                FoldedCompute::read_words(&folded, &[AFTER_COMPUTE], (read, 0, u64::from(words)));
            let read = folded.image(vec![leading, seen, back], vec![painted], ticket);
            assert!(
                words_of(&read)
                    .iter()
                    .all(|red| *red == u32::from(FIRST.1[0])),
                "{api:?} {round} (f): the compute after the leading copy reads what the render \
                 pass waited for drew: {:?}",
                words_of(&read)
            );
        }
    }
}

/// Fixed (test): the words a kernel copies out of the upload ring.
const SPAN_WORDS: u32 = 16;
/// Fixed (test): the bytes of those words.
const SPAN_BYTES: usize = SPAN_WORDS as usize * 4;

/// The words number `rank` of these tests writes into the upload ring: none zero, no two ranks
/// alike.
fn span_pattern(rank: u32) -> Vec<u32> {
    (1..=SPAN_WORDS)
        .map(|word| rank * SPAN_WORDS + word)
        .collect()
}

/// The bytes of `words`, as the ring holds them.
fn bytes_of(words: &[u32]) -> Vec<u8> {
    words.iter().flat_map(|word| word.to_le_bytes()).collect()
}

/// What the tests of the reading of the upload ring play on: a device whose images run, the kernel
/// that copies out of the ring, the one that keeps the card busy, and the buffer they write.
struct SpanStage {
    device: Arc<GpuDevice>,
    images: t3dd_gpu::test_images::TestImages,
    ring: ReadbackRing,
    read_span: PipelineId,
    mark_groups: PipelineId,
    /// The words copied, and the case of its view.
    copied: (BufferId, u32),
    /// The marks of the groups, and the case of its view.
    marks: (BufferId, u32),
}

impl SpanStage {
    /// The stage of `api`; `None`, said, without the path or the package.
    fn open(api: MetalApi) -> Option<Self> {
        let device = Arc::new(open(&DeviceOptions {
            metal_api: api,
            ..DeviceOptions::default()
        })?);
        let shaders = sealed_shaders(&device)?;
        let kernel = |kernel| ready_pipeline(&device, &shaders.kernel(kernel, name(), account()));
        let (read_span, mark_groups) = (
            kernel(SealedKernel::ReadSpan),
            kernel(SealedKernel::MarkGroups),
        );
        let written = BufferUsage::SHADER_WRITE.with(BufferUsage::COPY_SOURCE);
        let [copied, marks] =
            [u64::from(SPAN_WORDS) * 4, FoldedCompute::MARKS_BYTES].map(|bytes| {
                device
                    .create_buffer(&buffer_desc(bytes, MemoryKind::Device, written), None)
                    .unwrap_or_else(|error| panic!("a buffer: {error:?}"))
            });
        let ring = device
            .create_readback_ring(1, u64::from(SPAN_WORDS) * 4)
            .unwrap_or_else(|error| panic!("a ring of reading back: {error:?}"));
        served_until(
            || service_point(&device),
            "the objects become resident and the upload ring is read",
            || ring.is_ready(&device) && device.upload_ring().is_readable(),
        );
        let images = images(&device);
        Some(Self {
            images,
            ring,
            read_span,
            mark_groups,
            copied: (copied, view_case(&device, copied)),
            marks: (marks, view_case(&device, marks)),
            device,
        })
    }

    /// Records in `pass` the copy of [`SPAN_WORDS`] words of the ring at `span` into the buffer of
    /// the stage.
    fn copy_span(&self, pass: &mut PassRecorder<'_>, span: UploadSpan) {
        assert_eq!(pass.set_pipeline(self.read_span), Ok(()));
        let words = kernel_bytes([span.offset, span.index.0, 0, 0], self.copied.1);
        assert_eq!(pass.push_data(&words), Ok(()));
        pass.dispatch([SPAN_WORDS, 1, 1]);
    }

    /// Uploads `words` in `pass`, after a slice of another size so that they never lie at the start
    /// of the region, and records their copy by the kernel.
    fn upload_and_copy(&self, pass: &mut PassRecorder<'_>, words: &[u32]) {
        let before = pass.upload(SPAN_BYTES / 2, &mut |slice| {
            let _ = slice.fill(0, SPAN_BYTES / 2, 0xEE);
        });
        assert!(before.is_ok(), "{before:?}");
        let range = pass
            .upload(SPAN_BYTES, &mut |slice| {
                // The slice holds exactly the bytes asked: the write is never refused.
                let _ = slice.write(0, &bytes_of(words));
            })
            .unwrap_or_else(|error| panic!("an upload: {error:?}"));
        let span = pass
            .upload_span(&range)
            .unwrap_or_else(|error| panic!("a span: {error:?}"));
        assert_ne!(span.offset, 0);
        self.copy_span(pass, span);
    }

    /// Opens the image region `region`: service points until the card reached its image before.
    fn open_region(&self, region: u32) {
        served_until(
            || service_point(&self.device),
            "the region of the image of the upload ring opens",
            || self.device.begin_upload_region(region) == Ok(RegionOutcome::Opened),
        );
    }

    /// The tape that reads the words copied back, and its ticket.
    fn read_copied(&self) -> (CommandTape, ReadTicket) {
        read_buffer_tape(
            &self.device,
            &self.ring,
            &[AFTER_COMPUTE],
            range(self.copied.0, 0, u64::from(SPAN_WORDS) * 4),
        )
    }

    /// Submits `tapes` as the image of the region `region`, without waiting for the card.
    fn submit_image(&mut self, region: u32, tapes: Vec<CommandTape>) {
        assert_eq!(self.device.claim_image_cases(region), Ok(()));
        let mut lent = self.device.new_image_tapes();
        for tape in tapes {
            assert!(lent.push(ImageTape::Recorded(tape)).is_ok());
        }
        assert!(self.device.lend_image_tapes(lent).is_ok());
        self.images.run();
        assert!(self.device.take_back_image_tapes().is_some());
    }

    /// The words `ticket` reads back once the card wrote them.
    fn words(&self, ticket: ReadTicket) -> Vec<u32> {
        let (outcome, read) = read_ticket(&self.device, &self.ring, ticket);
        assert_eq!(outcome, ReadOutcome::Ready, "the words copied");
        words_of(&read)
    }
}

/// `a_shader_reads_what_the_ring_was_given` (G-R3.2, G-R3.3): a kernel copies a slice of the upload
/// ring into a buffer, by the case of the view of its region and the offset in it; the words read
/// back are those written, in each region of the images and in the background region, the slice
/// never at the start of its region. On each path. Fault seen failing: the offset counted from the
/// start of the ring, right in the first region alone.
#[test]
#[ignore = "run by the step sealed-draw of tools/check.sh, with the sealed test shaders"]
fn a_shader_reads_what_the_ring_was_given() {
    for api in paths() {
        let Some(mut stage) = SpanStage::open(api) else {
            continue;
        };
        let device = Arc::clone(&stage.device);
        let regions = device.upload_ring().regions();
        assert!(regions > 1, "{api:?}: more regions than the first");
        for region in 0..regions {
            stage.open_region(region);
            let pattern = span_pattern(region);
            let copy = compute_tape(
                &device,
                QueueRole::Main,
                PassRegion::image(region),
                |pass| stage.upload_and_copy(pass, &pattern),
            );
            let (read, ticket) = stage.read_copied();
            stage.submit_image(region, vec![copy, read]);
            assert_eq!(stage.words(ticket), pattern, "{api:?}: the region {region}");
        }
        let pattern = span_pattern(regions);
        let lease = lease_of(&device);
        let copy = compute_tape(&device, QueueRole::Main, lease.pass_region(), |pass| {
            stage.upload_and_copy(pass, &pattern);
        });
        let (read, ticket) = stage.read_copied();
        run_tapes(&device, &[&copy, &read], Some(lease));
        assert_eq!(
            stage.words(ticket),
            pattern,
            "{api:?}: the background region"
        );
    }
}

/// `a_block_rewritten_before_the_submission_reaches_the_shader` (G-R3.7): the pass that reads a block
/// is recorded, its span taken, on a first value; the block is written again before the submission,
/// and the shader reads the last value, as the camera the lock writes last. The block is held lent
/// while the pass is recorded: the one way a slice is written twice. On each path. Fault seen
/// failing: the view made on a copy of the block, the first value read.
#[test]
#[ignore = "run by the step sealed-draw of tools/check.sh, with the sealed test shaders"]
fn a_block_rewritten_before_the_submission_reaches_the_shader() {
    for api in paths() {
        let Some(stage) = SpanStage::open(api) else {
            continue;
        };
        let device = &stage.device;
        let lease = lease_of(device);
        let region = lease.pass_region();
        // The first slice of a region just leased lies at its start.
        let start = u64::from(region.index()) * device.upload_ring().region_bytes();
        let (first, last) = (span_pattern(1), span_pattern(2));
        let mut copy = None;
        let head = copies_tape(device, QueueRole::Main, region, |pass| {
            let block = pass
                .upload(SPAN_BYTES, &mut |slice| {
                    let _ = slice.write(0, &bytes_of(&first));
                    copy = Some(compute_tape(device, QueueRole::Main, region, |pass| {
                        let span = pass
                            .upload_span(&BufferRange {
                                buffer: BufferRef::Upload,
                                offset: start,
                                bytes: SPAN_BYTES as u64,
                            })
                            .unwrap_or_else(|error| panic!("a span: {error:?}"));
                        stage.copy_span(pass, span);
                    }));
                    let _ = slice.write(0, &bytes_of(&last));
                })
                .unwrap_or_else(|error| panic!("an upload: {error:?}"));
            assert_eq!(block.offset, start, "{api:?}");
        });
        let copy = copy.unwrap_or_else(|| panic!("the pass that reads the block"));
        let (read, ticket) = stage.read_copied();
        run_tapes(device, &[&head, &copy, &read], Some(lease));
        assert_eq!(stage.words(ticket), last, "{api:?}: the last value written");
    }
}

/// `a_ring_that_grows_keeps_what_the_images_in_flight_read` (G-R3.4, G-R3.5): an image keeps the card
/// busy, then copies a slice of the ring by its span; while it runs, the ring grows, its views written
/// into the other cases; the image reads its own words, of the buffer that left, and the next image
/// reads those written into the new one. Round after round, each growth larger than the one
/// before, until the ring grew three times under an image the card had not ended: a round it
/// ended too soon keeps it busy twice as long the next time. On each path. Fault seen failing: one
/// set of cases, which the image in flight holds: the ring never grows.
#[test]
#[ignore = "run by the step sealed-draw of tools/check.sh, with the sealed test shaders"]
fn a_ring_that_grows_keeps_what_the_images_in_flight_read() {
    /// Fixed (test): the growths of the ring under an image in flight.
    const GROWTHS: u32 = 3;
    /// Fixed (test): the most rounds played to see them.
    const ROUNDS: u32 = 12;
    /// Fixed (test): the times the card marks the whole grid before the copy, at the first round.
    const BUSY: usize = 64;
    /// Fixed (test): the service points that give back the buffer the ring left, the card idle: its
    /// views emptied, then gone with it, and one more that finds nothing. The ring grows again only
    /// after: without them, it would wait for the next image to end.
    const RETURN_POINTS: usize = 4;
    for api in paths() {
        let Some(mut stage) = SpanStage::open(api) else {
            continue;
        };
        let device = Arc::clone(&stage.device);
        let (mut round, mut in_flight, mut marked) = (0, 0, BUSY);
        while in_flight < GROWTHS {
            assert!(
                round < ROUNDS,
                "{api:?}: {in_flight} growths under an image"
            );
            stage.open_region(0);
            let pattern = span_pattern(round);
            let busy = compute_tape(&device, QueueRole::Main, PassRegion::image(0), |pass| {
                assert_eq!(pass.set_pipeline(stage.mark_groups), Ok(()));
                let words = kernel_bytes([MARKED_SIDE, 0, 0, 0], stage.marks.1);
                assert_eq!(pass.push_data(&words), Ok(()));
                for _ in 0..marked {
                    pass.dispatch([MARKED_SIDE, MARKED_SIDE, 1]);
                    pass.cuts(&[SyncCut::Stages {
                        before: StageMask::COMPUTE,
                        after: StageMask::COMPUTE,
                        before_access: AccessMask::SHADER_WRITE,
                        after_access: AccessMask::SHADER_WRITE,
                    }]);
                }
                stage.upload_and_copy(pass, &pattern);
            });
            let (read, ticket) = stage.read_copied();
            stage.submit_image(0, vec![busy, read]);
            // A slice larger than a region, refused: the ring wants to grow, the image in flight.
            let ring = device.upload_ring();
            let (set, switched) = (ring.region_bytes(), ring.switched());
            let lease = lease_of(&device);
            let past = usize::try_from(set).unwrap_or(usize::MAX - 1) + 1;
            let _ = copies_tape(&device, QueueRole::Main, lease.pass_region(), |pass| {
                assert!(matches!(
                    pass.upload(past, &mut |_| {}),
                    Err(GpuError::UploadFull { .. })
                ));
            });
            drop(lease);
            // The other regions open ahead of their images, unused: they do not hold the change.
            for region in 1..ring.regions() {
                assert_eq!(
                    device.begin_upload_region(region),
                    Ok(RegionOutcome::Opened)
                );
            }
            served_until(
                || service_point(&device),
                "the ring grows",
                || ring.switched() > switched,
            );
            assert!(ring.region_bytes() > set, "{api:?}");
            // Read once, the ring just switched: not written yet, the image ran under the change.
            let mut read = Vec::new();
            let read = match stage.ring.try_take(&device, ticket, &mut |bytes| {
                read = words_of(bytes);
            }) {
                Ok(ReadOutcome::NotYet(ticket)) => {
                    in_flight += 1;
                    stage.words(ticket)
                }
                Ok(ReadOutcome::Ready) => {
                    marked *= 2;
                    read
                }
                other => panic!("{api:?} {round}: {other:?}"),
            };
            assert_eq!(
                read, pattern,
                "{api:?} {round}: the image in flight reads the buffer that left"
            );
            // The next image, in the new buffer.
            stage.open_region(0);
            let after = span_pattern(ROUNDS + round);
            let copy = compute_tape(&device, QueueRole::Main, PassRegion::image(0), |pass| {
                stage.upload_and_copy(pass, &after);
            });
            let (read, ticket) = stage.read_copied();
            stage.submit_image(0, vec![copy, read]);
            assert_eq!(
                stage.words(ticket),
                after,
                "{api:?} {round}: the new buffer"
            );
            for _ in 0..RETURN_POINTS {
                assert!(service_point(&device).is_ok(), "{api:?} {round}");
            }
            round += 1;
        }
        assert_eq!(device.upload_ring().switch_refused(), 0, "{api:?}");
    }
}

/// `an_integer_target_holds_every_bit` (G-R3.9): a triangle writes a word given by its pushed data
/// into a target of `r32_uint`; each texel read back is that word to the bit: past 2^24, where a
/// float skips integers, a pattern that is not a number, which a card may change in a float, every
/// bit, and none. On each path. Fault seen failing: the format made in `R32Float`, refused by the
/// pipeline or changed on its way.
#[test]
#[ignore = "run by the step sealed-draw of tools/check.sh, with the sealed test shaders"]
fn an_integer_target_holds_every_bit() {
    /// Fixed (test): the words written: 2^24 + 1; a signalling pattern "not a number"; all; none.
    const WORDS: [u32; 4] = [(1 << 24) + 1, 0x7FA0_0001, u32::MAX, 0];
    for api in paths() {
        let Some(mut draw) = DrawCard::open(api) else {
            continue;
        };
        let targets = WORDS.map(|_| {
            draw.card.texture(
                TextureFormat::R32Uint,
                TextureUsage::RENDER_TARGET
                    .with(TextureUsage::SHADER_READ)
                    .with(TextureUsage::COPY_SOURCE),
            )
        });
        draw.card.settle();
        let write_id = draw.pipeline(&draw.shaders.write_id(name(), account()));
        let lease = draw.lease();
        let region = lease.pass_region();
        let tapes = WORDS.iter().zip(targets).map(|(word, target)| {
            let mut push = [0; WRITE_ID_PUSH_BYTES as usize];
            push[..4].copy_from_slice(&word.to_le_bytes());
            draw.render(region, (&[cleared(target, [0.0; 4])], None), |pass| {
                assert_eq!(pass.set_pipeline(write_id), Ok(()));
                assert_eq!(pass.push_data(&push), Ok(()));
                pass.draw(&ONE_TRIANGLE);
            })
        });
        let tapes: Vec<CommandTape> = tapes.collect();
        let tapes: Vec<&CommandTape> = tapes.iter().collect();
        let report = encode_alone(draw.device(), &tapes);
        assert_eq!(
            report.skipped,
            [0; SkipReason::COUNT],
            "{api:?}: {report:?}"
        );
        draw.submit(&tapes, lease);
        for (word, target) in WORDS.iter().zip(targets) {
            let (tape, ticket) =
                draw.card
                    .read_texture(AFTER_COLOUR, None, target, TextureFormat::R32Uint);
            draw.card.run(&[&tape]);
            let (outcome, read) = draw.card.read(ticket);
            assert_eq!(outcome, ReadOutcome::Ready, "{api:?}");
            assert_eq!(
                words_of(&read),
                vec![*word; (EXTENT[0] * EXTENT[1]) as usize],
                "{api:?}: {word:#x} to the bit"
            );
        }
    }
}

/// `pipeline_is_made_off_the_workers_of_the_image` (`docs/specs/P2-fenetre-carte-graphique-et-affichage/010-carte-graphique/001-gpu-sommaire-et-validation.md` line 8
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

    for api in paths() {
        // The path and the package, read on a device of the test first, said skipped as every
        // test of the realization says it.
        if sealed_device(api).is_none() {
            continue;
        }
        let scheduler = Scheduler::start(
            &t3dd_tasks::test_support::test_config(),
            &one_level_machine(TEST_CORES),
        )
        .unwrap_or_else(|error| panic!("the scheduler: {error}"));
        let settings: Vec<Box<dyn SettingSetValue>> = vec![Box::new(GpuMetalSettings { api })];
        let (mut host, mut world) = present_host::prepared_present_host(&scheduler, &settings)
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
        served_until(
            || hosted::serve(&mut host, &mut world),
            "the pipeline is made",
            || device.pipeline_state(id) != PipelineState::Pending,
        );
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
/// `pipeline_is_made_off_the_workers_of_the_image`: the host the tests of the crate's programs
/// share, the same file.
#[cfg(debug_assertions)]
#[path = "../../tests/present_host/mod.rs"]
mod present_host;

/// The service of the host of [`present_host`].
#[cfg(debug_assertions)]
mod hosted {
    use t3dd_ecs::World;
    use t3dd_module::{ChangeCause, ModuleHost, ServeLent, ServeReport, ServiceContext};

    /// One service point of `host` on `world`.
    pub(super) fn serve(host: &mut ModuleHost, world: &mut World) -> ServeReport {
        let wanted = host.board().wanted_generation();
        host.graphs_in_force(wanted);
        host.serve(
            &mut ServiceContext::main(world),
            ServeLent {
                settings: None,
                budget: None,
            },
        )
    }

    /// Stops every module of `host`.
    pub(super) fn stop(host: &mut ModuleHost, world: &mut World) {
        host.stop_all(&mut ServiceContext::main(world), ChangeCause::HostStop);
    }
}
