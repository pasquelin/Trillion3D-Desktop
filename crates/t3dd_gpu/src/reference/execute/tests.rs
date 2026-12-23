use std::sync::Arc;

use t3dd_base::test_support::{Draws, TEST_WAIT_LIMIT, until_within};

use super::*;
use crate::backend::DeviceOptions;
use crate::backend::objects::{NativePlacement, ObjectBackend};
use crate::backend::submit::{
    COPY_OFF_THE_PITCH, COPY_OFF_THE_STEP_FROM_TEXTURE, COPY_OFF_THE_STEP_TO_TEXTURE,
    COPY_WITHOUT_DESTINATION_USE, COPY_WITHOUT_SOURCE_USE, FILL_WITHOUT_DESTINATION_USE,
};
use crate::binding::{ViewDesc, ViewResource};
use crate::conformance::{every_word_is, whole};
use crate::device::GpuDevice;
use crate::encode::ImageTape;
use crate::encode::tests::{at_the_case_floor, images, kept_back, lend_all};
use crate::memory::kinds::{BufferDesc, DeviceObject, MemoryKind, TextureDesc};
use crate::model::handles::{BindIndex, BufferId, TextureId};
use crate::pipeline::tests::render_pipeline;
use crate::queue::QueueRole;
use crate::readback::{ReadOutcome, ReadSource};
use crate::retire::tests::{
    buffer_desc, buffer_with, device, heap_desc, reference, serve_ring_steps, texture_desc,
};
use crate::settings::memory::{OBJECTS_LOWEST, RESOURCE_SLOTS_LOWEST, SAMPLER_SLOTS_LOWEST};
use crate::tape::cut::{AccessMask, StageMask};
use crate::tape::format::{
    BufferCopy, BufferRange, BufferRef, BufferTexels, ColorAttachment, DRAW_ARGS_BYTES, DrawArgs,
    IndirectBatch, RenderPassDesc, StoreAction, TextureCopy, TextureRegion,
};
use crate::tape::kept::KeptTape;
use crate::tape::kept::tests::resubmit;
use crate::tape::recorder::{DeclaredAccess, PassHeader, PassRegion};

/// Fixed (test): the deadline of a wait that times out.
const DEADLINE: Duration = Duration::from_millis(60);
/// Fixed (test): the main native queue of the reference.
const MAIN: NativeQueue = NativeQueue(0);
/// Fixed (format): the step between two records of the arguments of a draw, packed.
const DRAW_ARGS_STRIDE: u32 = t3dd_base::saturated_u32_of(DRAW_ARGS_BYTES);
/// The header of a pass of these tests, on the main queue, region 0 of the upload ring.
const HEADER: PassHeader<'static> = PassHeader::main(3, PassRegion::image(0));

/// A batch of a generation past, given back after its case was taken again, leaves the case
/// to its new holder (`docs/specs/P2-fenetre-carte-graphique-et-affichage/010-carte-graphique/001-gpu-sommaire-et-validation.md` (c2)): what two batches naming one
/// case in one submission meet when a worker takes the case between their two give backs. A
/// batch opens a case and gives it back; a second takes it again, the case given back last;
/// the first is given back once more: the case stays filled at the generation of the second,
/// off its stack, and a third batch takes another. Fault seen failing: the give back that
/// compares no generation.
#[test]
fn a_stale_give_back_leaves_the_case_to_its_new_holder() {
    let device = device(&DeviceOptions::default());
    let reference = reference(&device);
    let execution = &reference.execution;
    let open = |batch: &mut NativeBatch| {
        let report = reference.encode(&[], &device.handles(), 0, HeadCuts::NONE, batch);
        assert_eq!(report.refused, None);
        batch
            .named()
            .unwrap_or_else(|| panic!("a batch names its case"))
    };
    let mut first = NativeBatch::empty(BatchKind::Image, MAIN);
    let (case, generation, _) = open(&mut first);
    execution.give_back(case, generation);
    let mut again = NativeBatch::empty(BatchKind::Image, MAIN);
    let (retaken, holding, _) = open(&mut again);
    assert_eq!(retaken, case, "the case given back last, taken again");
    execution.give_back(case, generation);
    let held = execution
        .case(case)
        .map(|held| (held.filled, held.generation));
    assert_eq!(
        held,
        Some((true, holding)),
        "the case left to its new holder"
    );
    let mut third = NativeBatch::empty(BatchKind::Image, MAIN);
    let (other, ..) = open(&mut third);
    assert_ne!(other, case, "the case held is not on its stack");
    let mut list = BatchList::with_capacity(2);
    assert!(list.push(again).is_ok() && list.push(third).is_ok());
    assert_eq!(reference.discard(&mut list), Ok(()));
}

/// A buffer of `bytes` bytes on `device`, a source and a target of copies.
fn buffer(device: &GpuDevice, bytes: u64) -> BufferId {
    buffer_with(device, bytes, BufferUsage::COPY_SOURCE)
}

/// The native object of `word` on `device`.
fn slot_of(device: &GpuDevice, word: HandleWord) -> NativeSlot {
    match device.handles().resolve(word) {
        Resolved::Live(slot) => slot,
        other => panic!("a live object: {other:?}"),
    }
}

/// The content of the object `word` names on `device`.
fn content_of(device: &GpuDevice, word: HandleWord) -> Vec<u8> {
    let slot = slot_of(device, word);
    let mut read = Vec::new();
    assert!(reference(device).read_content(slot, &mut |bytes| read = bytes.to_vec()));
    read
}

/// The content of `buffer` on `device`.
fn content(device: &GpuDevice, buffer: BufferId) -> Vec<u8> {
    content_of(device, HandleWord::of(HandleKind::Buffer, buffer.raw()))
}

/// The content of `texture` on `device`.
fn texture_content(device: &GpuDevice, texture: TextureId) -> Vec<u8> {
    content_of(device, HandleWord::of(HandleKind::Texture, texture.raw()))
}

/// A tape of a pass of copies on `device`, what `record` writes.
fn tape(
    device: &GpuDevice,
    record: impl FnOnce(&mut crate::tape::recorder::PassRecorder<'_>),
) -> CommandTape {
    crate::encode::tests::copy_tape(device, &HEADER, record)
}

/// Encodes `tapes` into a new batch of `kind` on the main queue: the batch and the report.
fn encoded(
    device: &GpuDevice,
    tapes: &[&CommandTape],
    kind: BatchKind,
) -> (NativeBatch, EncodeReport) {
    crate::retire::tests::encoded_on(device, MAIN, kind, tapes)
}

/// Submits `batch` alone on the main queue.
fn submitted(device: &GpuDevice, batch: NativeBatch) -> Result<u64, GpuError> {
    crate::retire::tests::submitted_on(device, MAIN, batch)
}

/// Encodes and submits `tapes` on the main queue: the report of the encoding.
fn run(device: &GpuDevice, tapes: &[&CommandTape]) -> EncodeReport {
    let (batch, report) = encoded(device, tapes, BatchKind::Image);
    assert_eq!(report.refused, None);
    let value = submitted(device, batch);
    assert!(value.is_ok(), "{value:?}");
    report
}

#[test]
fn the_reference_wait_any_times_out_only_at_its_deadline() {
    let device = device(&DeviceOptions::default());
    let reference = reference(&device);
    let reached = reference.simulate_submission(MAIN);
    reference.simulate_progress(MAIN, reached);
    let armed = [NativeWait {
        queue: MAIN,
        value: reached,
    }];
    assert_eq!(
        reference.wait_any(&armed, NanoDuration(0)),
        WaitOutcome::Reached
    );
    let beyond = reference.simulate_submission(MAIN);
    let armed = [NativeWait {
        queue: MAIN,
        value: beyond,
    }];
    // A wake given beforehand: a wake without cause of the sleep that follows.
    thread::current().unpark();
    let timeout = NanoDuration::from_duration(DEADLINE);
    let started = Instant::now();
    assert_eq!(reference.wait_any(&armed, timeout), WaitOutcome::TimedOut);
    assert!(
        started.elapsed() >= DEADLINE,
        "timed out after {:?}, before its deadline",
        started.elapsed()
    );
}

/// Waits until a waiter is in the box of `reference`, at most `TEST_WAIT_LIMIT`.
fn in_the_box(reference: &ReferenceDevice) {
    let came = until_within(TEST_WAIT_LIMIT, Duration::ZERO, &mut || {
        !reference.execution.waiter.is_empty()
    });
    assert!(came, "the waiter is in the box");
}

#[test]
fn a_value_reached_wakes_the_wait() {
    let device = device(&DeviceOptions::default());
    let reference = reference(&device);
    let value = reference.simulate_submission(MAIN);
    let armed = [NativeWait { queue: MAIN, value }];
    let patience = NanoDuration::from_duration(TEST_WAIT_LIMIT);
    let started = Instant::now();
    let outcome = thread::scope(|scope| {
        let waiting = scope.spawn(|| reference.wait_any(&armed, patience));
        // The value is reached once the waiter is in the box, never before: only its wake
        // can end the wait before its deadline.
        in_the_box(reference);
        reference.simulate_progress(MAIN, value);
        waiting.join()
    });
    assert!(matches!(outcome, Ok(WaitOutcome::Reached)));
    assert!(
        started.elapsed() < TEST_WAIT_LIMIT,
        "woken by the value reached"
    );
}

/// Fixed (test): the deadline of a wait a cut ends.
const CUT_DEADLINE: Duration = TEST_WAIT_LIMIT;
/// Fixed (test): the time within which a cut ends a wait.
const CUT_WITHIN: Duration = Duration::from_secs(1);

#[test]
fn a_cut_wait_returns_at_once() {
    let device = device(&DeviceOptions::default());
    let reference = reference(&device);
    // A value never reached, a deadline of a minute, cut from another thread once the waiter
    // is in the box.
    let never = reference.simulate_submission(MAIN);
    let armed = [NativeWait {
        queue: MAIN,
        value: never,
    }];
    let timeout = NanoDuration::from_duration(CUT_DEADLINE);
    let started = Instant::now();
    let outcome = thread::scope(|scope| {
        let waiting = scope.spawn(|| reference.wait_any(&armed, timeout));
        in_the_box(reference);
        reference.cut_wait();
        waiting.join()
    });
    assert!(matches!(outcome, Ok(WaitOutcome::Cut)), "{outcome:?}");
    assert!(started.elapsed() < CUT_WITHIN, "{:?}", started.elapsed());
    // A cut made with no wait in progress: the next wait, and each one after, returns at once.
    let device = self::device(&DeviceOptions::default());
    let reference = self::reference(&device);
    let never = reference.simulate_submission(MAIN);
    let armed = [NativeWait {
        queue: MAIN,
        value: never,
    }];
    reference.cut_wait();
    let started = Instant::now();
    for _ in 0..2 {
        assert_eq!(reference.wait_any(&armed, timeout), WaitOutcome::Cut);
    }
    assert!(started.elapsed() < CUT_WITHIN, "{:?}", started.elapsed());
}

#[test]
fn a_woken_wait_returns_once_and_is_not_final() {
    let device = device(&DeviceOptions::default());
    let reference = reference(&device);
    let never = reference.simulate_submission(MAIN);
    let armed = [NativeWait {
        queue: MAIN,
        value: never,
    }];
    let long = NanoDuration::from_duration(CUT_DEADLINE);
    let short = NanoDuration::from_duration(DEADLINE);
    // A wake posed while no wait is in progress is kept: the next wait returns at once, once.
    reference.wake_wait();
    let started = Instant::now();
    assert_eq!(reference.wait_any(&armed, long), WaitOutcome::Woken);
    assert!(started.elapsed() < CUT_WITHIN, "{:?}", started.elapsed());
    assert_eq!(reference.wait_any(&armed, short), WaitOutcome::TimedOut);
    // A wake posed during a wait ends it at once, and the wait after it still waits for its
    // value: not final, unlike a cut.
    let started = Instant::now();
    let outcome = thread::scope(|scope| {
        let waiting = scope.spawn(|| reference.wait_any(&armed, long));
        in_the_box(reference);
        reference.wake_wait();
        waiting.join()
    });
    assert!(matches!(outcome, Ok(WaitOutcome::Woken)), "{outcome:?}");
    assert!(started.elapsed() < CUT_WITHIN, "{:?}", started.elapsed());
    reference.simulate_progress(MAIN, never);
    assert_eq!(reference.wait_any(&armed, long), WaitOutcome::Reached);
    // A wait that ends on its value takes a wake posed with it: the wait after it waits.
    reference.wake_wait();
    assert_eq!(reference.wait_any(&armed, long), WaitOutcome::Reached);
    let later = reference.simulate_submission(MAIN);
    let armed = [NativeWait {
        queue: MAIN,
        value: later,
    }];
    assert_eq!(reference.wait_any(&armed, short), WaitOutcome::TimedOut);
    // A cut goes before a wake posed with it.
    reference.wake_wait();
    reference.cut_wait();
    assert_eq!(reference.wait_any(&armed, long), WaitOutcome::Cut);
}

#[test]
fn a_buffer_fill_writes_every_word() {
    let device = device(&DeviceOptions::default());
    let target = buffer(&device, 64);
    let fill = tape(&device, |pass| {
        pass.fill_buffer(whole(target, 64), 0xA5C3_0F1E)
    });
    let report = run(&device, &[&fill]);
    assert_eq!(report.commands, 1);
    let read = content(&device, target);
    assert_eq!(read.len(), 64);
    assert!(every_word_is(&read, 0xA5C3_0F1E_u32));
}

#[test]
fn a_misaligned_fill_is_skipped_and_counted() {
    let device = device(&DeviceOptions::default());
    let target = buffer(&device, 64);
    let range = BufferRange {
        offset: 2,
        bytes: 8,
        ..whole(target, 64)
    };
    let fill = tape(&device, |pass| pass.fill_buffer(range, u32::MAX));
    let report = run(&device, &[&fill]);
    assert_eq!(report.commands, 0);
    assert_eq!(report.skipped[SkipReason::Faulty.rank()], 1);
    assert!(matches!(
        report.first_skip,
        Some(GpuError::OutOfBounds { .. })
    ));
    assert!(content(&device, target).iter().all(|byte| *byte == 0));
}

#[test]
fn an_upload_reaches_the_reference_as_written() {
    let device = device(&DeviceOptions::default());
    assert!(device.begin_upload_region(0).is_ok());
    let target = buffer(&device, 260);
    let written: [u8; 256] = core::array::from_fn(|at| u8::try_from(at * 7 % 251 + 1).unwrap_or(0));
    let copy = tape(&device, |pass| {
        let from = pass
            .upload(written.len(), &mut |bytes| {
                assert!(bytes.write(0, &written).is_ok());
            })
            .unwrap_or_else(|error| panic!("an upload: {error}"));
        pass.copy_buffer(&BufferCopy {
            from,
            to: target,
            to_offset: 4,
        });
    });
    assert_eq!(run(&device, &[&copy]).commands, 1);
    let read = content(&device, target);
    assert_eq!(read[..4], [0; 4]);
    assert_eq!(read[4..], written);
}

/// `a_pass_that_declares_its_accesses_copies_from_the_upload_ring`: the ring is no resource a pass
/// can declare; the copy from it runs, its destination alone declared, and the same copy towards a
/// buffer not declared is skipped. Faults: the ring asked in the declaration; a copy from the ring
/// that writes anywhere.
#[test]
fn a_pass_that_declares_its_accesses_copies_from_the_upload_ring() {
    let device = device(&DeviceOptions::default());
    assert!(device.begin_upload_region(0).is_ok());
    let (target, other) = (buffer(&device, 16), buffer(&device, 16));
    let written: [u8; 16] = core::array::from_fn(|at| u8::try_from(at + 1).unwrap_or(0));
    let accesses = [DeclaredAccess {
        resource: DeviceObject::Buffer(target),
        stages: StageMask::COPY,
        accesses: AccessMask::COPY_WRITE,
        writes: true,
    }];
    let header = PassHeader {
        accesses: &accesses,
        ..HEADER
    };
    let copy = crate::encode::tests::copy_tape(&device, &header, |pass| {
        let from = pass
            .upload(written.len(), &mut |bytes| {
                assert!(bytes.write(0, &written).is_ok());
            })
            .unwrap_or_else(|error| panic!("an upload: {error}"));
        for to in [target, other] {
            pass.copy_buffer(&BufferCopy {
                from,
                to,
                to_offset: 0,
            });
        }
    });
    let report = run(&device, &[&copy]);
    assert_eq!(report.commands, 1);
    assert_eq!(report.skipped[SkipReason::Faulty.rank()], 1);
    assert_eq!(
        report.first_skip,
        Some(GpuError::AccessUndeclared {
            resource: Some(DeviceObject::Buffer(other))
        })
    );
    assert_eq!(content(&device, target), written);
    assert!(content(&device, other).iter().all(|byte| *byte == 0));
}

/// A texture of 3 × 2 texels of four bytes on `device`, a source and a destination of copies.
fn copied_texture(device: &GpuDevice) -> TextureId {
    crate::commands::read::tests::texture_of(
        device,
        [3, 2],
        TextureUsage::COPY_SOURCE.with(TextureUsage::COPY_DESTINATION),
    )
}

/// The bytes of 3 × 2 texels of four bytes, rising from 1: each byte tells its place.
fn rising_texels() -> [u8; 24] {
    core::array::from_fn(|at| u8::try_from(at + 1).unwrap_or(0))
}

#[test]
fn a_texture_copy_follows_the_shape_its_creation_gave() {
    let device = device(&DeviceOptions::default());
    assert!(device.begin_upload_region(0).is_ok());
    let texture = copied_texture(&device);
    // Rows of 16 bytes in the buffer read back, 12 of texels each.
    let target = buffer(&device, 32);
    let texels = rising_texels();
    let at_origin = TextureRegion::corner(texture);
    let copy = tape(&device, |pass| {
        let from = pass
            .upload(texels.len(), &mut |bytes| {
                assert!(bytes.write(0, &texels).is_ok());
            })
            .unwrap_or_else(|error| panic!("an upload: {error}"));
        pass.copy_texture(&TextureCopy::BufferToTexture {
            from: BufferTexels {
                range: from,
                row_bytes: 12,
            },
            to: at_origin,
            extent: [3, 2],
        });
        pass.copy_texture(&TextureCopy::TextureToBuffer {
            from: at_origin,
            to: BufferTexels {
                range: whole(target, 32),
                row_bytes: 16,
            },
            extent: [3, 2],
        });
    });
    assert_eq!(run(&device, &[&copy]).commands, 2);
    let read = content(&device, target);
    assert_eq!(read[..12], texels[..12]);
    assert_eq!(read[12..16], [0; 4]);
    assert_eq!(read[16..28], texels[12..]);
}

#[test]
fn a_transient_target_lives_through_its_pass() {
    let device = device(&DeviceOptions::default());
    let desc = TextureDesc {
        usage: TextureUsage::RENDER_TARGET.with(TextureUsage::TRANSIENT),
        kind: MemoryKind::Device,
        ..texture_desc(4)
    };
    let texture = device
        .create_texture(&desc, None)
        .unwrap_or_else(|error| panic!("a transient texture: {error}"));
    let target = TextureRegion::corner(texture);
    let pass = |load, store| {
        let colors = [ColorAttachment {
            target,
            load,
            store,
        }];
        let recorder = device
            .begin_render(
                &RenderPassDesc {
                    colors: &colors,
                    depth: None,
                    resumes: false,
                    suspends: false,
                },
                &HEADER,
            )
            .unwrap_or_else(|error| panic!("a render pass: {error}"));
        recorder
            .finish()
            .unwrap_or_else(|error| panic!("a tape: {error}"))
    };
    // Cleared, then thrown away: no refusal, the clear executed.
    let lives = pass(
        LoadAction::Clear([1.0, 0.0, 0.0, 1.0]),
        StoreAction::DontCare,
    );
    let report = run(&device, &[&lives]);
    assert_eq!(report.commands, 1);
    assert_eq!(report.first_skip, None);
    assert!(every_word_is(
        &texture_content(&device, texture),
        u32::from_le_bytes([255, 0, 0, 255])
    ));
}

#[test]
fn indirect_batch_count_from_gpu() {
    let device = device(&DeviceOptions::default());
    // Room for four records of four words; the batch reads two at most.
    let args = buffer_with(&device, 64, BufferUsage::INDIRECT);
    let count = buffer_with(&device, 16, BufferUsage::INDIRECT);
    let colors = discarded_target(&device);
    let pass = render_pass(&colors);
    let pipeline = render_pipeline(&device);
    let draws = device
        .begin_render(&pass, &HEADER)
        .and_then(|mut recorder| {
            recorder.set_pipeline(pipeline)?;
            recorder.draw_indirect(&IndirectBatch {
                args: whole(args, 64),
                count: whole(count, 4),
                max_count: 2,
                stride: DRAW_ARGS_STRIDE,
            });
            recorder.finish()
        })
        .unwrap_or_else(|error| panic!("a pass of indirect draws: {error}"));
    // The count the card writes, in the same batch, before the draws: read at the execution.
    let writes = |value| tape(&device, |pass| pass.fill_buffer(whole(count, 16), value));
    let three = writes(3);
    let report = run(&device, &[&three, &draws]);
    assert_eq!(report.commands, 4);
    assert_eq!(
        reference(&device).indirect_draws(),
        2,
        "never past its most"
    );
    let one = writes(1);
    run(&device, &[&one, &draws]);
    assert_eq!(reference(&device).indirect_draws(), 3);
    // A batch whose records do not hold its most: skipped and counted at its encoding.
    let past = device
        .begin_render(&pass, &HEADER)
        .and_then(|mut recorder| {
            recorder.set_pipeline(pipeline)?;
            recorder.draw_indirect(&IndirectBatch {
                args: whole(args, 64),
                count: whole(count, 4),
                max_count: 5,
                stride: DRAW_ARGS_STRIDE,
            });
            recorder.finish()
        })
        .unwrap_or_else(|error| panic!("a pass of indirect draws: {error}"));
    let report = run(&device, &[&past]);
    assert_eq!(report.skipped[SkipReason::Faulty.rank()], 1);
    assert_eq!(reference(&device).indirect_draws(), 3);
}

/// `one_indirect_draw_reads_its_arguments` on the reference (`docs/specs/P2-fenetre-carte-graphique-et-affichage/010-carte-graphique/001-gpu-sommaire-et-validation.md`
/// line 8 (b)): one draw whose four words the card wrote in the same batch, read at its execution;
/// a draw of no vertex draws nothing; a range off its word, a range shorter than four words and a
/// buffer without the use `INDIRECT` are skipped and counted at the encoding, nothing drawn. Fault
/// seen failing: the vertices read from the second word, the draw of no vertex is counted.
#[test]
fn one_indirect_draw_reads_its_arguments() {
    let device = device(&DeviceOptions::default());
    let args = buffer_with(
        &device,
        32,
        BufferUsage::INDIRECT.with(BufferUsage::COPY_DESTINATION),
    );
    let plain = buffer(&device, 32);
    let colors = discarded_target(&device);
    let pass = render_pass(&colors);
    let pipeline = render_pipeline(&device);
    let draws = |ranges: &[BufferRange]| {
        device
            .begin_render(&pass, &HEADER)
            .and_then(|mut recorder| {
                recorder.set_pipeline(pipeline)?;
                for range in ranges {
                    recorder.draw_one_indirect(*range);
                }
                recorder.finish()
            })
            .unwrap_or_else(|error| panic!("a pass of one indirect draw: {error}"))
    };
    let at = |buffer, offset, bytes| BufferRange {
        buffer: BufferRef::Buffer(buffer),
        offset,
        bytes,
    };
    // Three vertices of one instance at the start, nothing at 16.
    let written = tape(&device, |pass| {
        pass.fill_buffer(at(args, 0, 32), 0);
        pass.fill_buffer(at(args, 0, 4), 3);
        pass.fill_buffer(at(args, 4, 4), 1);
    });
    let one = draws(&[at(args, 0, 16), at(args, 16, 16)]);
    let report = run(&device, &[&written, &one]);
    assert_eq!(report.skipped, [0; SkipReason::COUNT]);
    assert_eq!(
        reference(&device).indirect_draws(),
        1,
        "the draw of no vertex draws nothing"
    );
    let refused = draws(&[at(args, 2, 16), at(args, 16, 12), at(plain, 0, 16)]);
    let report = run(&device, &[&refused]);
    assert_eq!(report.skipped[SkipReason::Faulty.rank()], 3);
    assert_eq!(reference(&device).indirect_draws(), 1);
}

/// `a_draw_without_a_pipeline_is_skipped` (spec `331-carte-graphique-metal-dessin-et-calcul`
/// point 12), as Metal skips it: in a render pass with no pipeline posed, every draw is skipped
/// and counted `Faulty`, nothing drawn; outside a render pass too, a pipeline posed or not. Fault
/// seen failing: the draws taken without a pipeline, the indirect ones drawn.
#[test]
fn a_draw_without_a_pipeline_is_skipped() {
    let device = device(&DeviceOptions::default());
    let args = buffer_with(&device, 32, BufferUsage::INDIRECT);
    let count = buffer_with(&device, 16, BufferUsage::INDIRECT);
    let colors = discarded_target(&device);
    let pass = render_pass(&colors);
    let draw_all = |recorder: &mut crate::tape::recorder::PassRecorder<'_>| {
        recorder.draw(&DrawArgs {
            vertex_count: 3,
            instance_count: 1,
            first_vertex: 0,
            first_instance: 0,
        });
        recorder.draw_indirect(&IndirectBatch {
            args: whole(args, 32),
            count: whole(count, 4),
            max_count: 2,
            stride: DRAW_ARGS_STRIDE,
        });
        recorder.draw_one_indirect(whole(args, 16));
    };
    let unposed = device
        .begin_render(&pass, &HEADER)
        .and_then(|mut recorder| {
            draw_all(&mut recorder);
            recorder.finish()
        })
        .unwrap_or_else(|error| panic!("a render pass: {error}"));
    let filled = tape(&device, |pass| {
        pass.fill_buffer(whole(args, 32), 1);
        pass.fill_buffer(whole(count, 16), 1);
    });
    let report = run(&device, &[&filled, &unposed]);
    assert_eq!(report.skipped[SkipReason::Faulty.rank()], 3);
    assert_eq!(report.commands, 3, "the fills and the opening of the pass");
    assert_eq!(reference(&device).indirect_draws(), 0);
    // Outside a render pass: a pass of copies and a pass of compute, a pipeline posed there.
    let pipeline = render_pipeline(&device);
    let copies = tape(&device, |pass| draw_all(pass));
    let compute = device
        .begin_compute(&HEADER)
        .and_then(|mut recorder| {
            recorder.set_pipeline(pipeline)?;
            draw_all(&mut recorder);
            recorder.finish()
        })
        .unwrap_or_else(|error| panic!("a pass of compute: {error}"));
    let report = run(&device, &[&copies, &compute]);
    // The three draws of each pass, and the render pipeline posed in the pass of compute.
    assert_eq!(report.skipped[SkipReason::Faulty.rank()], 7);
    assert_eq!(reference(&device).indirect_draws(), 0);
}

/// `a_batch_of_draws_without_a_pipeline_is_refused_by_its_pipeline_first` (spec
/// `331-carte-graphique-metal-dessin-et-calcul` point 12): a batch of draws that no realization
/// encodes yet checks its pipeline first, as Metal does, so that a batch without a pipeline is
/// skipped by the same refusal on both, whatever its arguments. Fault seen failing: the reference
/// refused the batch off its word first (`gpu.out_of_bounds`).
#[test]
fn a_batch_of_draws_without_a_pipeline_is_refused_by_its_pipeline_first() {
    let device = device(&DeviceOptions::default());
    let args = buffer_with(&device, 32, BufferUsage::INDIRECT);
    let count = buffer_with(&device, 16, BufferUsage::INDIRECT);
    let colors = discarded_target(&device);
    let pass = render_pass(&colors);
    let unposed = device
        .begin_render(&pass, &HEADER)
        .and_then(|mut recorder| {
            recorder.draw_indirect(&IndirectBatch {
                args: BufferRange {
                    buffer: BufferRef::Buffer(args),
                    offset: 2,
                    bytes: 16,
                },
                count: whole(count, 4),
                max_count: 1,
                stride: DRAW_ARGS_STRIDE,
            });
            recorder.finish()
        })
        .unwrap_or_else(|error| panic!("a render pass: {error}"));
    let report = run(&device, &[&unposed]);
    assert_eq!(
        (report.skipped[SkipReason::Faulty.rank()], report.first_skip),
        (1, Some(crate::DRAW_WITHOUT_PIPELINE)),
        "{report:?}"
    );
}

/// `a_cut_inside_a_render_pass_is_encoded` (spec `331-carte-graphique-metal-dessin-et-calcul`
/// point 20): the reference executes the draws in their order; a cut inside a render pass, whether
/// it holds back the draws left in it or the passes after, is encoded, as Metal does. Fault seen
/// failing: the cut that holds back the draws skipped by its path.
#[test]
fn a_cut_inside_a_render_pass_is_encoded() {
    use crate::tape::cut::SyncCut;
    let device = device(&DeviceOptions::default());
    let colors = discarded_target(&device);
    let pass = render_pass(&colors);
    for after in [StageMask::COPY, StageMask::FRAGMENT] {
        let with_cut = device
            .begin_render(&pass, &HEADER)
            .and_then(|mut recorder| {
                recorder.cuts(&[SyncCut::Stages {
                    before: StageMask::COLOR_OUTPUT,
                    after,
                    before_access: AccessMask::COLOR_WRITE,
                    after_access: AccessMask::ALL,
                }]);
                recorder.finish()
            })
            .unwrap_or_else(|error| panic!("a render pass: {error}"));
        let report = run(&device, &[&with_cut]);
        assert_eq!(
            (report.commands, report.skipped),
            (2, [0; SkipReason::COUNT]),
            "{report:?}"
        );
    }
}

/// `a_draw_of_nothing_begins_no_draw_of_its_pass` (spec
/// `331-carte-graphique-metal-dessin-et-calcul` point 20): a draw of no vertex, then a cut, then a
/// draw: the cut still orders the whole pass, its clears included, as the strict verifier reads its
/// border, and no draw splits the pass. Fault seen failing: the draw of nothing counted as the first
/// draw, the pass split and its clears left unordered.
#[test]
fn a_draw_of_nothing_begins_no_draw_of_its_pass() {
    use crate::tape::cut::{PassKinds, SyncCut};
    let device = device(&DeviceOptions::default());
    let colors = discarded_target(&device);
    let nothing = DrawArgs {
        vertex_count: 0,
        instance_count: 1,
        first_vertex: 0,
        first_instance: 0,
    };
    let tape = device
        .begin_render(&render_pass(&colors), &HEADER)
        .and_then(|mut recorder| {
            recorder.draw(&nothing);
            recorder.cuts(&[SyncCut::Stages {
                before: StageMask::COPY,
                after: StageMask::COLOR_OUTPUT,
                before_access: AccessMask::COPY_WRITE,
                after_access: AccessMask::COLOR_WRITE,
            }]);
            recorder.draw(&DrawArgs {
                vertex_count: 3,
                ..nothing
            });
            recorder.finish()
        })
        .unwrap_or_else(|error| panic!("a render pass: {error}"));
    let cuts = tape.cuts_inside();
    assert_eq!((cuts.entry(), cuts.splits()), (PassKinds::COPY, 0));
}

/// `a_cut_left_to_the_next_tape_of_a_pass_is_said` (spec
/// `331-carte-graphique-metal-dessin-et-calcul` point 20): a cut recorded after the last draw of a
/// tape that suspends its render pass holds back draws of the next tape, which no realization
/// orders: it is said by its path and counted, never lost in silence; without the suspension, nothing
/// is skipped. Fault seen failing: the cut encoded, its order lost unsaid.
#[test]
fn a_cut_left_to_the_next_tape_of_a_pass_is_said() {
    use crate::tape::cut::SyncCut;
    let device = device(&DeviceOptions::default());
    let colors = discarded_target(&device);
    for suspends in [false, true] {
        let tape = device
            .begin_render(
                &RenderPassDesc {
                    suspends,
                    ..render_pass(&colors)
                },
                &HEADER,
            )
            .and_then(|mut recorder| {
                recorder.draw(&DrawArgs {
                    vertex_count: 3,
                    instance_count: 1,
                    first_vertex: 0,
                    first_instance: 0,
                });
                recorder.cuts(&[SyncCut::Stages {
                    before: StageMask::COLOR_OUTPUT,
                    after: StageMask::FRAGMENT,
                    before_access: AccessMask::COLOR_WRITE,
                    after_access: AccessMask::SHADER_READ,
                }]);
                recorder.finish()
            })
            .unwrap_or_else(|error| panic!("a render pass: {error}"));
        let report = run(&device, &[&tape]);
        assert_eq!(
            report.skipped[SkipReason::PathBlocked.rank()],
            u32::from(suspends),
            "{report:?}"
        );
    }
}

/// `pushed_data_takes_its_slice_as_on_a_realization` (spec
/// `331-carte-graphique-metal-dessin-et-calcul` point 9): the reference takes the slice of the
/// pushed data of a tape at its encoding by the path of the layer, as Metal does. A pass without a
/// region and a lease given back before the encoding skip their pushed data
/// (`gpu.usage_mismatch`, the refusals of the layer); a lease held takes it. Fault seen failing:
/// the reference took every block, whatever its region.
#[test]
fn pushed_data_takes_its_slice_as_on_a_realization() {
    let device = device(&DeviceOptions::default());
    let pushes = |region: PassRegion| {
        device
            .begin_compute(&PassHeader::main(3, region))
            .and_then(|mut recorder| {
                recorder.push_data(&[7; 16])?;
                recorder.finish()
            })
            .unwrap_or_else(|error| panic!("a pass of compute: {error}"))
    };
    // A region given back waits for its value: each service point may free it.
    let lease = || {
        let deadline = Instant::now() + TEST_WAIT_LIMIT;
        loop {
            match device.begin_background_region() {
                Ok(lease) => return lease,
                Err(GpuError::UploadRegionBusy { .. }) if Instant::now() < deadline => {
                    let _ = crate::conformance::service_point(&device);
                }
                Err(error) => panic!("a background region: {error}"),
            }
        }
    };
    let report = run(&device, &[&pushes(PassRegion::without())]);
    assert_eq!(
        (report.commands, report.first_skip),
        (
            0,
            Some(GpuError::UsageMismatch {
                what: "an upload in a pass without a region"
            })
        ),
        "{report:?}"
    );
    let spent = pushes(lease().pass_region());
    let report = run(&device, &[&spent]);
    assert_eq!(
        (report.commands, report.first_skip),
        (
            0,
            Some(GpuError::UsageMismatch {
                what: "an upload into a lease spent"
            })
        ),
        "{report:?}"
    );
    let held = lease();
    let report = run(&device, &[&pushes(held.pass_region())]);
    assert_eq!(
        (report.commands, report.skipped),
        (1, [0; SkipReason::COUNT]),
        "{report:?}"
    );
}

/// `a_pipeline_outside_its_pass_is_skipped` (spec `331-carte-graphique-metal-dessin-et-calcul`
/// point 12): the reference knows the sort of each pipeline, as a realization does. A pipeline of
/// compute posed in a render pass, a render pipeline in a pass of compute, and either in a pass of
/// copies are skipped and counted `Faulty` (`gpu.usage_mismatch`); the pipeline of its own sort is
/// posed. A draw after a pipeline of compute in a render pass is not skipped: the render pipeline
/// posed before it stays. Fault seen failing: the sort not read, every pipeline posed in every pass.
#[test]
fn a_pipeline_outside_its_pass_is_skipped() {
    use crate::backend::submit::{
        COMPUTE_PIPELINE_OUTSIDE_ITS_PASS, RENDER_PIPELINE_OUTSIDE_ITS_PASS,
    };
    use crate::pipeline::tests::compute_pipeline;
    let device = device(&DeviceOptions::default());
    let (render, compute) = (render_pipeline(&device), compute_pipeline(&device));
    let args = buffer_with(&device, 16, BufferUsage::INDIRECT);
    let colors = discarded_target(&device);
    let pass = render_pass(&colors);
    let filled = tape(&device, |pass| {
        pass.fill_buffer(whole(args, 16), 0);
        pass.cuts(&[crate::tape::cut::SyncCut::Stages {
            before: StageMask::COPY,
            after: StageMask::ALL,
            before_access: AccessMask::COPY_WRITE,
            after_access: AccessMask::ALL,
        }]);
    });
    let drawn = device
        .begin_render(&pass, &HEADER)
        .and_then(|mut recorder| {
            recorder.set_pipeline(render)?;
            recorder.set_pipeline(compute)?;
            recorder.draw_one_indirect(whole(args, 16));
            recorder.finish()
        })
        .unwrap_or_else(|error| panic!("a render pass: {error}"));
    let report = run(&device, &[&filled, &drawn]);
    assert_eq!(
        (report.skipped[SkipReason::Faulty.rank()], report.first_skip),
        (
            1,
            Some(GpuError::UsageMismatch {
                what: COMPUTE_PIPELINE_OUTSIDE_ITS_PASS
            })
        ),
        "{report:?}"
    );
    let computed = device
        .begin_compute(&HEADER)
        .and_then(|mut recorder| {
            recorder.set_pipeline(compute)?;
            recorder.set_pipeline(render)?;
            recorder.finish()
        })
        .unwrap_or_else(|error| panic!("a pass of compute: {error}"));
    let report = run(&device, &[&computed]);
    assert_eq!(
        (report.skipped[SkipReason::Faulty.rank()], report.first_skip),
        (
            1,
            Some(GpuError::UsageMismatch {
                what: RENDER_PIPELINE_OUTSIDE_ITS_PASS
            })
        ),
        "{report:?}"
    );
    let copies = tape(&device, |pass| {
        // Recorded: the recording does not read the sort of a pipeline.
        let _ = pass.set_pipeline(render);
        let _ = pass.set_pipeline(compute);
    });
    let report = run(&device, &[&copies]);
    assert_eq!(report.skipped[SkipReason::Faulty.rank()], 2, "{report:?}");
}

/// `a_copy_inside_a_render_pass_is_skipped` (spec `331-carte-graphique-metal-dessin-et-calcul`
/// point 8): a render pass holds draws alone, on every realization. A fill, a copy and a read back
/// recorded in a render pass are skipped and counted `Faulty` (`gpu.usage_mismatch`), nothing
/// written; the read back reads never written. Fault seen failing: the three run, the buffer
/// filled and read.
#[test]
fn a_copy_inside_a_render_pass_is_skipped() {
    use crate::backend::submit::COPY_INSIDE_RENDER_PASS;
    let device = device(&DeviceOptions::default());
    let (source, target) = (buffer(&device, 16), buffer(&device, 16));
    let ring = device
        .create_readback_ring(1, 16)
        .unwrap_or_else(|error| panic!("a ring: {error}"));
    let seed = tape(&device, |pass| {
        pass.fill_buffer(whole(source, 16), 5);
        pass.fill_buffer(whole(target, 16), 3);
    });
    run(&device, &[&seed]);
    let colors = discarded_target(&device);
    let pass = render_pass(&colors);
    let mut ticket = None;
    let render = device
        .begin_render(&pass, &HEADER)
        .and_then(|mut recorder| {
            recorder.fill_buffer(whole(target, 16), 9);
            recorder.copy_buffer(&BufferCopy {
                from: whole(source, 16),
                to: target,
                to_offset: 0,
            });
            ticket = Some(recorder.read_back(&ring, ReadSource::Buffer(whole(source, 16)))?);
            recorder.finish()
        })
        .unwrap_or_else(|error| panic!("a render pass: {error}"));
    let report = run(&device, &[&render]);
    assert_eq!(
        (report.skipped[SkipReason::Faulty.rank()], report.first_skip),
        (
            3,
            Some(GpuError::UsageMismatch {
                what: COPY_INSIDE_RENDER_PASS
            })
        ),
        "{report:?}"
    );
    let ticket = ticket.unwrap_or_else(|| panic!("a ticket"));
    assert_eq!(
        ring.try_take(&device, ticket, &mut |_| ()),
        Ok(ReadOutcome::Unwritten)
    );
    let bytes = content(&device, target);
    assert!(every_word_is(&bytes, 3_u32), "nothing written: {bytes:?}");
}

#[test]
fn a_clear_of_half_floats_writes_each_channel_on_sixteen_bits() {
    let colour = [1.0, -2.0, 0.5, 0.0];
    let (texel, used) = clear_texel(TextureFormat::Rgba16Float, colour);
    assert_eq!(used, 8);
    let halves: Vec<u16> = texel[..used]
        .as_chunks::<2>()
        .0
        .iter()
        .map(|pair| u16::from_le_bytes(*pair))
        .collect();
    assert_eq!(halves, [0x3C00, 0xC000, 0x3800, 0]);
    // Eight bits a channel, clamped and rounded; blue first where the format says so.
    let (texel, used) = clear_texel(TextureFormat::Bgra8Unorm, [1.0, 0.5, 2.0, -1.0]);
    assert_eq!(texel[..used], [255, 128, 255, 0]);
}

#[test]
fn the_cases_of_the_images_refused_say_their_own_capacity() {
    // The fewest cases a device opens with: the places of one part beside the reservoirs.
    let device = device(&at_the_case_floor(DeviceOptions::default(), 1));
    let target = buffer(&device, 16);
    let fill = tape(&device, |pass| pass.fill_buffer(whole(target, 16), 7));
    let mut held = Vec::new();
    let refused = loop {
        let (batch, report) = encoded(&device, &[&fill], BatchKind::Image);
        if let Some(refused) = report.refused {
            break refused;
        }
        held.push(batch);
    };
    let taken = t3dd_base::saturated_u32(held.len());
    assert!(taken > 1, "a case per image in flight");
    assert!(
        matches!(
            refused,
            GpuError::TableFull { capacity, setting, .. }
                if capacity == taken && setting.contains(crate::GpuFlightSettings::IMAGES_IN_FLIGHT_CAPACITY_NAME)
        ),
        "{refused:?}"
    );
    let mut list = BatchList::with_capacity(held.len());
    for batch in held {
        assert!(list.push(batch).is_ok());
    }
    assert_eq!(reference(&device).discard(&mut list), Ok(()));
}

#[test]
fn a_discarded_batch_frees_its_case() {
    let options = at_the_case_floor(DeviceOptions::default(), 1);
    let cases = options.tapes.pools.max_per_queue;
    let device = device(&options);
    let target = buffer(&device, 16);
    let fill = tape(&device, |pass| pass.fill_buffer(whole(target, 16), 7));
    let (batch, report) = encoded(&device, &[&fill], BatchKind::Background);
    assert_eq!(report.refused, None);
    // Its background reserve, the one of the reservoir at its floor, is held: a second batch
    // is refused before it takes a case.
    let (mut second, refused) = encoded(&device, &[&fill], BatchKind::Background);
    assert!(matches!(
        refused.refused,
        Some(GpuError::PoolExhausted {
            reservoir: "background",
            ..
        })
    ));
    assert!(second.is_empty());
    let mut list = BatchList::with_capacity(1);
    assert!(list.push(batch).is_ok());
    assert_eq!(reference(&device).discard(&mut list), Ok(()));
    // Never executed; its case encodes the next one.
    assert!(content(&device, target).iter().all(|byte| *byte == 0));
    // Past the cases of the queue, each batch encoded then discarded: a case lost by a discard
    // would refuse one of them.
    for turn in 0..=cases {
        let (batch, report) = encoded(&device, &[&fill], BatchKind::Background);
        assert_eq!(report.refused, None, "turn {turn} of {cases} cases");
        let mut list = BatchList::with_capacity(1);
        assert!(list.push(batch).is_ok());
        assert_eq!(reference(&device).discard(&mut list), Ok(()));
    }
    assert!(content(&device, target).iter().all(|byte| *byte == 0));
    let report =
        reference(&device).encode(&[&fill], &device.handles(), 0, HeadCuts::NONE, &mut second);
    assert_eq!(report.refused, None);
    assert!(submitted(&device, second).is_ok());
    assert!(every_word_is(&content(&device, target), 7_u32));
}

#[test]
fn a_batch_of_another_generation_is_refused() {
    // The batches after the discard, each discarded in turn, come back to the same case.
    let options = at_the_case_floor(DeviceOptions::default(), 1);
    let cases = options.tapes.pools.max_per_queue;
    let device = device(&options);
    let target = buffer(&device, 16);
    let fill = tape(&device, |pass| pass.fill_buffer(whole(target, 16), 9));
    let (mut batch, _) = encoded(&device, &[&fill], BatchKind::Background);
    let Some((case, generation, owner)) = batch.take() else {
        panic!("an encoded batch is filled");
    };
    assert!(batch.fill(case, generation, owner).is_ok());
    let mut list = BatchList::with_capacity(1);
    assert!(list.push(batch).is_ok());
    assert_eq!(reference(&device).discard(&mut list), Ok(()));
    let mut turns = 0;
    let next = loop {
        let (next, report) = encoded(&device, &[&fill], BatchKind::Background);
        assert_eq!(report.refused, None);
        if next.named().map(|(at, ..)| at) == Some(case) {
            break next;
        }
        turns += 1;
        assert!(
            turns < cases,
            "every case comes back within the cases of the queue"
        );
        let mut list = BatchList::with_capacity(1);
        assert!(list.push(next).is_ok());
        assert_eq!(reference(&device).discard(&mut list), Ok(()));
    };
    // A copy of the old handle, after the discard: refused before anything, nothing executed,
    // the batch of the case left whole.
    let mut copy = NativeBatch::empty(BatchKind::Background, MAIN);
    assert!(copy.fill(case, generation, owner).is_ok());
    let mut list = BatchList::with_capacity(1);
    assert!(list.push(copy).is_ok());
    assert!(matches!(
        reference(&device).submit(MAIN, &mut list, &[]),
        Err(GpuError::StaleHandle { .. })
    ));
    assert!(content(&device, target).iter().all(|byte| *byte == 0));
    assert!(submitted(&device, next).is_ok());
    assert!(every_word_is(&content(&device, target), 9_u32));
}

#[test]
fn an_object_released_after_encoding_is_skipped_at_submit() {
    let device = device(&DeviceOptions::default());
    let reference = reference(&device);
    reference.hold_queue(MAIN, true);
    let source = buffer(&device, 16);
    let target = buffer(&device, 16);
    let seed = tape(&device, |pass| {
        pass.fill_buffer(whole(source, 16), 5);
        pass.fill_buffer(whole(target, 16), 3);
    });
    run(&device, &[&seed]);
    let value = reference.objects.completed(MAIN);
    let copy = tape(&device, |pass| {
        pass.copy_buffer(&BufferCopy {
            from: whole(source, 16),
            to: target,
            to_offset: 0,
        });
    });
    let (batch, report) = encoded(&device, &[&copy], BatchKind::Image);
    assert_eq!(report.commands, 1);
    // The source destroyed, then given back at a service point.
    assert!(device.destroy(DeviceObject::Buffer(source)).is_ok());
    let submitted_value = reference.simulate_submission(MAIN);
    reference.simulate_progress(MAIN, submitted_value);
    device.serve_objects();
    assert!(reference.objects.completed(MAIN) > value);
    assert!(submitted(&device, batch).is_ok());
    assert_eq!(reference.skipped_at_submit(), 1);
    assert!(every_word_is(&content(&device, target), 3_u32));
}

/// A render pass on `device` that clears each of `targets` to red and stores it.
fn cleared_pass(device: &GpuDevice, targets: &[TextureId]) -> CommandTape {
    let colors: Vec<ColorAttachment> = targets
        .iter()
        .map(|&texture| ColorAttachment {
            target: TextureRegion::corner(texture),
            load: LoadAction::Clear([1.0, 0.0, 0.0, 1.0]),
            store: StoreAction::Store,
        })
        .collect();
    device
        .begin_render(
            &RenderPassDesc {
                colors: &colors,
                depth: None,
                resumes: false,
                suspends: false,
            },
            &HEADER,
        )
        .and_then(crate::tape::recorder::PassRecorder::finish)
        .unwrap_or_else(|error| panic!("a render pass: {error}"))
}

#[test]
fn a_pass_whose_target_is_released_after_encoding_clears_none() {
    let device = device(&DeviceOptions::default());
    let reference = reference(&device);
    let target = || {
        device
            .create_texture(
                &TextureDesc {
                    usage: TextureUsage::RENDER_TARGET.with(TextureUsage::COPY_SOURCE),
                    ..texture_desc(4)
                },
                None,
            )
            .unwrap_or_else(|error| panic!("a target: {error}"))
    };
    let (kept, released) = (target(), target());
    let pass = cleared_pass(&device, &[kept, released]);
    let (batch, report) = encoded(&device, &[&pass], BatchKind::Image);
    assert_eq!(report.commands, 1);
    // Its second target destroyed, then given back at a service point, before the submission.
    assert!(device.destroy(DeviceObject::Texture(released)).is_ok());
    let value = reference.simulate_submission(MAIN);
    reference.simulate_progress(MAIN, value);
    device.serve_objects();
    assert!(submitted(&device, batch).is_ok());
    assert_eq!(reference.skipped_at_submit(), 1);
    assert!(
        texture_content(&device, kept).iter().all(|byte| *byte == 0),
        "the pass skipped whole: never half cleared"
    );
}

/// A buffer of `bytes` bytes on `device`, filled with the word 5 by a tape run on it.
fn filled_buffer(device: &GpuDevice, bytes: u64) -> BufferId {
    let filled = buffer(device, bytes);
    let fill = tape(device, |pass| pass.fill_buffer(whole(filled, bytes), 5));
    run(device, &[&fill]);
    filled
}

#[test]
fn the_bytes_of_an_object_given_back_are_freed() {
    let device = device(&DeviceOptions::default());
    let reference = reference(&device);
    let bytes = 4096;
    let source = filled_buffer(&device, bytes);
    let rank = slot_of(&device, HandleWord::of(HandleKind::Buffer, source.raw())).rank();
    let held = |rank| {
        reference
            .execution
            .content(rank)
            .map_or(0, |content| content.bytes.capacity())
    };
    assert!(held(rank) >= 4096, "its bytes held while it lives");
    assert!(device.destroy(DeviceObject::Buffer(source)).is_ok());
    device.serve_objects();
    assert_eq!(held(rank), 0, "its bytes given back with it");
}

#[test]
fn a_release_keeps_the_bytes_a_later_occupant_wrote() {
    let device = device(&DeviceOptions::default());
    let reference = reference(&device);
    let bytes = 4096;
    let source = filled_buffer(&device, bytes);
    let slot = slot_of(&device, HandleWord::of(HandleKind::Buffer, source.raw()));
    // Its rank taken again and written by a later occupant before the release of the first
    // gives its bytes back: those bytes stay.
    let later = slot.generation().wrapping_add(1);
    let len = usize::try_from(bytes).unwrap_or(usize::MAX);
    reference
        .execution
        .content(slot.rank())
        .unwrap_or_else(|| panic!("the content of its rank"))
        .of(later, bytes)
        .fill(7);
    reference.execution.forget_content(slot);
    assert!(
        reference
            .execution
            .contents
            .get(widen(slot.rank()))
            .is_some_and(|cell| cell.used.load(Ordering::Relaxed)),
        "its bytes given back at the release of their occupant"
    );
    let content = reference
        .execution
        .content(slot.rank())
        .unwrap_or_else(|| panic!("the content of its rank"));
    assert_eq!(content.generation, later);
    assert_eq!(
        content.bytes,
        vec![7; len],
        "the later occupant's bytes kept"
    );
}

#[test]
fn a_multisampled_target_is_a_path_the_reference_blocks() {
    let device = device(&DeviceOptions::default());
    let target = device
        .create_texture(
            &TextureDesc {
                usage: TextureUsage::RENDER_TARGET,
                samples: 4,
                ..texture_desc(4)
            },
            None,
        )
        .unwrap_or_else(|error| panic!("a multisampled target: {error}"));
    let pass = cleared_pass(&device, &[target]);
    let report = run(&device, &[&pass]);
    assert_eq!(report.skipped[SkipReason::PathBlocked.rank()], 1);
    assert_eq!(
        report.skipped[SkipReason::Faulty.rank()],
        0,
        "never at fault"
    );
    assert!(matches!(
        report.first_skip,
        Some(GpuError::PathBlocked { .. })
    ));
}

#[test]
fn a_read_back_of_an_object_released_after_encoding_is_never_said_ready() {
    let device = device(&DeviceOptions::default());
    let reference = reference(&device);
    let source = buffer(&device, 16);
    let ring = device
        .create_readback_ring(1, 16)
        .unwrap_or_else(|error| panic!("a ring: {error}"));
    // The case written once with the source, so that old bytes would read as a copy.
    let seed = tape(&device, |pass| pass.fill_buffer(whole(source, 16), 5));
    run(&device, &[&seed]);
    let mut ticket = None;
    let read = tape(&device, |pass| {
        ticket = pass
            .read_back(&ring, ReadSource::Buffer(whole(source, 16)))
            .ok();
    });
    run(&device, &[&read]);
    let first = ticket.take().unwrap_or_else(|| panic!("a ticket"));
    assert_eq!(
        ring.try_take(&device, first, &mut |_| ()),
        Ok(ReadOutcome::Ready)
    );
    let read = tape(&device, |pass| {
        ticket = pass
            .read_back(&ring, ReadSource::Buffer(whole(source, 16)))
            .ok();
    });
    let (batch, report) = encoded(&device, &[&read], BatchKind::Image);
    assert_eq!(report.commands, 1);
    // The source destroyed, then given back at a service point, before the submission.
    assert!(device.destroy(DeviceObject::Buffer(source)).is_ok());
    let value = reference.simulate_submission(MAIN);
    reference.simulate_progress(MAIN, value);
    device.serve_objects();
    assert!(submitted(&device, batch).is_ok());
    assert_eq!(reference.skipped_at_submit(), 1);
    let second = ticket.unwrap_or_else(|| panic!("a ticket"));
    assert_eq!(
        ring.try_take(&device, second, &mut |_| ()),
        Ok(ReadOutcome::Unwritten),
        "its copy never happened: never ready with the bytes before it"
    );
}

/// A texture of 4 × 4 texels of `usage` on `device`.
fn texture(device: &GpuDevice, usage: TextureUsage) -> TextureId {
    let desc = TextureDesc {
        usage,
        ..texture_desc(4)
    };
    device
        .create_texture(&desc, None)
        .unwrap_or_else(|error| panic!("a texture: {error}"))
}

/// One color target of `device`, neither loaded nor stored.
fn discarded_target(device: &GpuDevice) -> [ColorAttachment; 1] {
    [ColorAttachment {
        target: TextureRegion::corner(texture(device, TextureUsage::RENDER_TARGET)),
        load: LoadAction::DontCare,
        store: StoreAction::DontCare,
    }]
}

/// A render pass on `colors`, without depth, neither resumed nor suspended.
const fn render_pass(colors: &[ColorAttachment]) -> RenderPassDesc<'_> {
    RenderPassDesc {
        colors,
        depth: None,
        resumes: false,
        suspends: false,
    }
}

#[test]
fn a_copy_without_its_usages_is_skipped_and_counted() {
    let device = device(&DeviceOptions::default());
    assert!(device.begin_upload_region(0).is_ok());
    // Without `COPY_SOURCE`, filled with 5; with it, filled with 5; a target, filled with 3.
    let plain = device
        .create_buffer(&buffer_desc(16), None)
        .unwrap_or_else(|error| panic!("a buffer: {error}"));
    let (source, target) = (buffer(&device, 16), buffer(&device, 16));
    // Without `COPY_DESTINATION`.
    let unwritable = device
        .create_buffer(
            &BufferDesc {
                usage: BufferUsage::COPY_SOURCE,
                ..buffer_desc(16)
            },
            None,
        )
        .unwrap_or_else(|error| panic!("a buffer: {error}"));
    let sealed = texture(&device, TextureUsage::SHADER_READ);
    let unreadable = texture(&device, TextureUsage::COPY_DESTINATION);
    let seed = tape(&device, |pass| {
        pass.fill_buffer(whole(plain, 16), 5);
        pass.fill_buffer(whole(source, 16), 5);
        pass.fill_buffer(whole(target, 16), 3);
    });
    assert_eq!(run(&device, &[&seed]).commands, 3);
    let ring = device
        .create_readback_ring(1, 16)
        .unwrap_or_else(|error| panic!("a ring: {error}"));
    let mut ticket = None;
    let copies = [
        tape(&device, |pass| {
            pass.copy_buffer(&BufferCopy {
                from: whole(plain, 16),
                to: target,
                to_offset: 0,
            });
        }),
        tape(&device, |pass| {
            pass.copy_buffer(&BufferCopy {
                from: whole(source, 16),
                to: unwritable,
                to_offset: 0,
            });
        }),
        tape(&device, |pass| {
            let from = pass
                .upload(16, &mut |bytes| assert!(bytes.write(0, &[7; 16]).is_ok()))
                .unwrap_or_else(|error| panic!("an upload: {error}"));
            pass.copy_texture(&TextureCopy::BufferToTexture {
                from: BufferTexels {
                    range: from,
                    row_bytes: 16,
                },
                to: TextureRegion::corner(sealed),
                extent: [4, 1],
            });
        }),
        tape(&device, |pass| {
            pass.copy_texture(&TextureCopy::TextureToBuffer {
                from: TextureRegion::corner(unreadable),
                to: BufferTexels {
                    range: whole(target, 16),
                    row_bytes: 16,
                },
                extent: [4, 1],
            });
        }),
        tape(&device, |pass| {
            ticket = pass
                .read_back(&ring, ReadSource::Buffer(whole(plain, 16)))
                .ok();
        }),
    ];
    for (at, copy) in copies.iter().enumerate() {
        let report = run(&device, &[copy]);
        assert_eq!(report.commands, 0, "copy {at} skipped: {report:?}");
        assert_eq!(report.skipped[SkipReason::Faulty.rank()], 1, "copy {at}");
        assert!(
            matches!(report.first_skip, Some(GpuError::UsageMismatch { .. })),
            "copy {at}: {report:?}"
        );
    }
    assert!(every_word_is(&content(&device, target), 3_u32));
    assert!(content(&device, unwritable).iter().all(|byte| *byte == 0));
    assert!(
        texture_content(&device, sealed)
            .iter()
            .all(|byte| *byte == 0)
    );
    let ticket = ticket.unwrap_or_else(|| panic!("a ticket"));
    assert_eq!(
        reference(&device).read_slot(ring.id(), ticket.slot(), &mut |_| ()),
        Ok(SlotRead::Unwritten),
        "its case never written"
    );
}

#[test]
fn a_texture_read_takes_its_format_from_its_caller() {
    let device = device(&DeviceOptions::default());
    assert!(device.begin_upload_region(0).is_ok());
    let texture = copied_texture(&device);
    let texels = rising_texels();
    let from = TextureRegion::corner(texture);
    let step = device.read_row_step();
    let row = 12_u64.next_multiple_of(step);
    // A case holds the rows of the wider format too: the read declared wrong is recorded.
    let ring = device
        .create_readback_ring(2, 2 * 24_u64.next_multiple_of(step))
        .unwrap_or_else(|error| panic!("a ring: {error}"));
    let read = |format| ReadSource::Texture {
        from,
        extent: [3, 2],
        format,
    };
    let (mut right, mut wrong) = (None, None);
    let copy = tape(&device, |pass| {
        let upload = pass
            .upload(texels.len(), &mut |bytes| {
                assert!(bytes.write(0, &texels).is_ok());
            })
            .unwrap_or_else(|error| panic!("an upload: {error}"));
        pass.copy_texture(&TextureCopy::BufferToTexture {
            from: BufferTexels {
                range: upload,
                row_bytes: 12,
            },
            to: from,
            extent: [3, 2],
        });
        right = pass.read_back(&ring, read(TextureFormat::Rgba8Unorm)).ok();
        wrong = pass.read_back(&ring, read(TextureFormat::Rgba16Float)).ok();
    });
    let right = right.unwrap_or_else(|| panic!("a ticket"));
    assert_eq!(
        right.row_bytes(),
        row,
        "the width times 4, rounded to the step"
    );
    let report = run(&device, &[&copy]);
    assert_eq!(report.commands, 2, "{report:?}");
    assert_eq!(report.skipped[SkipReason::Faulty.rank()], 1);
    assert!(matches!(
        report.first_skip,
        Some(GpuError::InvalidDescription { .. })
    ));
    let mut bytes = Vec::new();
    assert_eq!(
        ring.try_take(&device, right, &mut |case| bytes = case.to_vec()),
        Ok(ReadOutcome::Ready)
    );
    let at = usize::try_from(row).unwrap_or(usize::MAX);
    assert_eq!(bytes[..12], texels[..12], "the first row");
    assert_eq!(
        bytes[at..at + 12],
        texels[12..],
        "the second row, a row further"
    );
    let wrong = wrong.unwrap_or_else(|| panic!("a ticket"));
    assert_eq!(
        ring.try_take(&device, wrong, &mut |_| ()),
        Ok(ReadOutcome::Unwritten)
    );
}

#[test]
fn a_held_token_refuses_before_anything() {
    let device = device(&DeviceOptions::default());
    let target = buffer(&device, 16);
    let fill = tape(&device, |pass| pass.fill_buffer(whole(target, 16), 1));
    let (batch, _) = encoded(&device, &[&fill], BatchKind::Image);
    let reference = reference(&device);
    reference.hold_token(MAIN, true);
    let mut list = BatchList::with_capacity(1);
    assert!(list.push(batch).is_ok());
    assert_eq!(
        reference.submit(MAIN, &mut list, &[]),
        Err(GpuError::QueueBusy)
    );
    assert_eq!(list.as_slice().len(), 1, "the list is left as it was");
    reference.hold_token(MAIN, false);
    assert!(reference.submit(MAIN, &mut list, &[]).is_ok());
    assert!(every_word_is(&content(&device, target), 1_u32));
}

/// A kept copy of the whole of `source` into `target`, both of 16 bytes, its native form made.
fn kept_copy(device: &GpuDevice, source: BufferId, target: BufferId) -> KeptTape {
    let copy = tape(device, |pass| {
        pass.copy_buffer(&BufferCopy {
            from: whole(source, 16),
            to: target,
            to_offset: 0,
        });
    });
    let kept = copy.keep().unwrap_or_else(|error| panic!("kept: {error}"));
    assert!(kept.ask_form(device), "its form is asked");
    device.serve_kept_forms();
    assert!(
        kept.form_guard().is_some(),
        "its form is made at the service point"
    );
    kept
}

/// Resubmits the form of `kept` on the main queue: verified, then submitted alone in a list.
fn resubmitted(device: &GpuDevice, kept: &KeptTape) -> Result<u64, KeptStale> {
    let form = kept.form_guard().unwrap_or_else(|| panic!("a native form"));
    resubmit(device, MAIN, &form)
}

/// Fixed (test): the buffers made at most until a native rank given back is made again, more
/// than the native ranks of a device of the smallest tables.
const RANKS_TRIED: usize = 4_096;

/// The options of a device whose tables, of the layer and of the handles of the buffers, the
/// textures and the heaps, are the smallest the settings allow.
fn smallest_tables() -> DeviceOptions {
    let mut options = DeviceOptions::default();
    options.objects.table.resource_slots = Some(RESOURCE_SLOTS_LOWEST);
    options.objects.table.sampler_slots = Some(SAMPLER_SLOTS_LOWEST);
    let handles = &mut options.objects.objects;
    handles.max_buffers = Some(OBJECTS_LOWEST);
    handles.max_textures = Some(OBJECTS_LOWEST);
    handles.max_heaps = Some(OBJECTS_LOWEST);
    options
}

#[test]
fn every_ring_has_its_native_object_once_the_tables_of_the_layer_are_full() {
    let mut options = smallest_tables();
    options.objects.objects.max_pipelines = OBJECTS_LOWEST;
    let device = device(&options);
    let reference = reference(&device);
    let objects = &device.objects;
    // The native objects of the pipelines are slots of the same table (`docs/specs/P2-fenetre-carte-graphique-et-affichage/010-carte-graphique/001-gpu-sommaire-et-validation.md` line 2).
    let room = [
        (objects.buffers.capacity(), objects.buffers.held_count()),
        (objects.textures.capacity(), objects.textures.held_count()),
        (objects.heaps.capacity(), objects.heaps.held_count()),
        // The cases of the upload ring hold no native view before the first service point.
        (objects.views.capacity(), 0),
        (objects.samplers.capacity(), objects.samplers.held_count()),
        (objects.sizes.max_pipelines, 0),
    ]
    .into_iter()
    .map(|(capacity, held)| capacity - held)
    .sum::<u32>();
    // The tables of the layer filled, each object a native one.
    let desc = buffer_desc(16);
    let native = || {
        reference.create(&CreateRequest::Buffer {
            desc: &desc,
            at: None,
            upload_ring: false,
        })
    };
    for _ in 0..room {
        assert!(native().is_ok());
    }
    // Every ring of reading back still has its native object, and so has the buffer a change
    // of size of the upload ring makes while the first lives.
    let rings = options
        .watch
        .max_rings()
        .unwrap_or_else(|error| panic!("{error}"));
    let made: Vec<_> = (0..rings.get())
        .map(|_| device.create_readback_ring(1, 16))
        .collect();
    let refused = made.iter().filter(|ring| ring.is_err()).count();
    assert_eq!(refused, 0, "rings refused");
    assert!(native().is_ok(), "the second buffer of the upload ring");
    assert!(
        matches!(native(), Err(GpuError::TableFull { .. })),
        "nothing more"
    );
    assert_eq!(
        reference.execution.kept_base,
        reference.objects.capacity(),
        "the ranks of the shapes are those of the native table"
    );
}

#[test]
fn kept_tape_after_destroy_is_not_resubmitted() {
    // The smallest tables, so that the native ranks, taken in turn, come round soon.
    let options = smallest_tables();
    let device = device(&options);
    let source = buffer(&device, 16);
    let target = buffer(&device, 16);
    let native_rank = |buffer: BufferId| {
        slot_of(&device, HandleWord::of(HandleKind::Buffer, buffer.raw())).rank()
    };
    let rank = native_rank(source);
    run(
        &device,
        &[&tape(&device, |pass| {
            pass.fill_buffer(whole(source, 16), 7)
        })],
    );
    let kept = kept_copy(&device, source, target);
    assert!(resubmitted(&device, &kept).is_ok());
    assert!(every_word_is(&content(&device, target), 7_u32));
    run(
        &device,
        &[&tape(&device, |pass| {
            pass.fill_buffer(whole(target, 16), 2)
        })],
    );
    // The source retiring, not released yet: the form is refused before anything runs.
    assert!(device.destroy(DeviceObject::Buffer(source)).is_ok());
    assert_eq!(resubmitted(&device, &kept), Err(KeptStale::Stale));
    assert!(every_word_is(&content(&device, target), 2_u32));
    // Its tape encoded anew: the command at fault is skipped and said.
    let (batch, report) = encoded(&device, &[kept.tape()], BatchKind::Image);
    assert_eq!(report.commands, 0);
    assert_eq!(report.skipped[SkipReason::UseAfterDestroy.rank()], 1);
    assert!(submitted(&device, batch).is_ok());
    assert!(every_word_is(&content(&device, target), 2_u32));
    // The native rank of the source given back, then made again: a form that names its new
    // occupant is received, never stale.
    drop(kept);
    for _ in 0..2 {
        let _ = device.serve_objects();
        device.serve_kept_forms();
    }
    assert_eq!(
        device.resource(DeviceObject::Buffer(source)),
        None,
        "given back"
    );
    // Buffers made, each given back, until one takes the native rank of the source again,
    // whose mark of retirement names the source.
    let mut tried = 0;
    let again = loop {
        let again = buffer(&device, 16);
        if native_rank(again) == rank {
            break again;
        }
        assert!(device.destroy(DeviceObject::Buffer(again)).is_ok());
        for _ in 0..2 {
            let _ = device.serve_objects();
        }
        tried += 1;
        assert!(
            tried < RANKS_TRIED,
            "the native rank of the source made again"
        );
    };
    let kept = kept_copy(&device, again, target);
    assert!(resubmitted(&device, &kept).is_ok());
}

#[test]
fn a_stale_kept_form_goes_through_retirement() {
    let mut options = DeviceOptions::default();
    options.tapes.kept.max_tapes = 1;
    let device = device(&options);
    let reference = reference(&device);
    let source = buffer(&device, 16);
    let target = buffer(&device, 16);
    let kept = kept_copy(&device, source, target);
    reference.hold_queue(MAIN, true);
    let last = resubmitted(&device, &kept).unwrap_or_else(|stale| panic!("{stale:?}"));
    assert!(reference.objects.completed(MAIN) < last);
    assert!(device.destroy(DeviceObject::Buffer(source)).is_ok());
    assert_eq!(resubmitted(&device, &kept), Err(KeptStale::Stale));
    // The tape let go: the last hold on its part lets its form go into the retreat.
    drop(kept);
    // Another form finds no case while the one in retreat waits for its last value.
    let other = tape(&device, |pass| pass.fill_buffer(whole(target, 16), 1));
    let main = device.objects.queues.native(QueueRole::Main);
    device.serve_kept_forms();
    assert!(matches!(
        reference.encode_kept(&other, &device.handles(), main),
        Err(GpuError::TableFull { .. })
    ));
    reference.simulate_progress(MAIN, last);
    device.serve_kept_forms();
    let made = reference.encode_kept(&other, &device.handles(), main);
    assert!(made.is_ok(), "{made:?}");
    stale_at_the_plan_in_an_image();
}

/// The end of `a_stale_kept_form_goes_through_retirement`, in an image: a form found stale at
/// the plan has its tape encoded at its place, and is given back after the value of its last
/// resubmission.
fn stale_at_the_plan_in_an_image() {
    let device = Arc::new(device(&DeviceOptions::default()));
    let reference = reference(&device);
    let mut images = images(&device, 1, true);
    let (x, y, z) = (
        buffer(&device, 16),
        buffer(&device, 16),
        buffer(&device, 16),
    );
    let fill = |target, value| {
        ImageTape::Recorded(tape(&device, |pass| {
            pass.fill_buffer(whole(target, 16), value);
        }))
    };
    // The form copies X into Y and fills Z, between a fill of X with 1 and one with 2.
    let copy = tape(&device, |pass| {
        pass.copy_buffer(&BufferCopy {
            from: whole(x, 16),
            to: y,
            to_offset: 0,
        });
        pass.fill_buffer(whole(z, 16), 3);
    });
    let kept = copy.keep().unwrap_or_else(|error| panic!("kept: {error}"));
    assert!(kept.ask_form(&device));
    device.serve_kept_forms();
    assert!(kept.form_guard().is_some(), "its form made");
    reference.hold_queue(MAIN, true);
    lend_all(&device, vec![fill(x, 1), ImageTape::Kept(kept), fill(x, 2)]);
    images.run();
    assert_eq!(device.image.kept_reencoded(), 0, "resubmitted");
    assert!(every_word_is(&content(&device, y), 1_u32));
    let last = device.last_submitted(MAIN);
    // Z destroyed: the next plan finds the form stale, its tape encoded at its place.
    let kept = kept_back(&device);
    assert!(device.destroy(DeviceObject::Buffer(z)).is_ok());
    lend_all(
        &device,
        vec![fill(y, 0), fill(x, 1), ImageTape::Kept(kept), fill(x, 2)],
    );
    images.run();
    assert_eq!(device.image.kept_reencoded(), 1, "encoded, not resubmitted");
    assert_eq!(
        device.image.skipped()[SkipReason::UseAfterDestroy.rank()],
        1,
        "the fill of Z skipped"
    );
    assert!(
        every_word_is(&content(&device, y), 1_u32),
        "the tape ran at its place"
    );
    let kept = kept_back(&device);
    // The form in retreat until its queue reached the value of its last resubmission.
    device.serve_kept_forms();
    assert_eq!(device.kept_forms_in_retreat(), 1, "not before its value");
    reference.simulate_progress(MAIN, last);
    device.serve_kept_forms();
    assert_eq!(device.kept_forms_in_retreat(), 0, "given back after it");
    drop(kept);
}

#[test]
fn the_reference_carries_every_method() {
    let device = device(&DeviceOptions::default());
    let reference = reference(&device);
    let target = buffer(&device, 16);
    let fill = tape(&device, |pass| pass.fill_buffer(whole(target, 16), 4));
    let main = device.objects.queues.native(QueueRole::Main);
    let not_carried = |error: &GpuError| matches!(error, GpuError::PathBlocked { .. });
    let (batch, report) = encoded(&device, &[&fill], BatchKind::Image);
    assert!(report.refused.is_none(), "encode: {report:?}");
    let made = reference.encode_kept(&fill, &device.handles(), main);
    assert!(made.is_ok(), "encode_kept: {made:?}");
    let value = submitted(&device, batch);
    assert!(value.is_ok(), "submit: {value:?}");
    // A head cut received: the reference runs in order and counts it, nothing more.
    let mut batch = NativeBatch::empty(BatchKind::Image, main);
    let report = reference.encode(
        &[&fill],
        &device.handles(),
        0,
        HeadCuts::AT_HEAD,
        &mut batch,
    );
    assert!(
        report.refused.is_none(),
        "encode with a head cut: {report:?}"
    );
    assert_eq!(reference.head_cuts_received(), 1, "the mark counted");
    let mut list = BatchList::with_capacity(1);
    assert!(list.push(batch).is_ok());
    let discarded = reference.discard(&mut list);
    assert!(discarded.is_ok(), "discard: {discarded:?}");
    if let Ok(kept) = &made {
        let again = reference.verify_kept(main, kept);
        assert!(again.is_ok(), "verify_kept: {again:?}");
    }
    let armed = [NativeWait {
        queue: MAIN,
        value: reference.objects.completed(MAIN),
    }];
    assert_eq!(
        reference.wait_any(&armed, NanoDuration(0)),
        WaitOutcome::Reached
    );
    let ring = reference.create_readback_ring(1, 16);
    assert!(ring.is_ok(), "create_readback_ring: {ring:?}");
    if let Ok(ring) = ring {
        assert!(
            reference.ring_ready(ring),
            "ring_ready: ready at its creation"
        );
        let read = reference.read_slot(ring, 0, &mut |_| {});
        assert!(
            !read.as_ref().is_err_and(not_carried),
            "read_slot: {read:?}"
        );
        let abandoned = reference.abandon_slot(ring, 0);
        assert!(
            !abandoned.as_ref().is_err_and(not_carried),
            "abandon_slot: {abandoned:?}"
        );
        let released = reference.release_readback_ring(ring);
        assert!(released.is_ok(), "release_readback_ring: {released:?}");
        assert!(
            !reference.ring_ready(ring),
            "a ring given back is not ready"
        );
    }
    let reserves = reference.count_background_reserves(main);
    assert_eq!(
        reserves.free, reserves.places,
        "count_background_reserves: every reserve back at rest"
    );
    assert!(reserves.places > 0, "count_background_reserves: its places");
    let other = NativeQueue(main.0 + 1);
    assert_eq!(
        reference.count_background_reserves(other),
        ReserveCount { free: 0, places: 0 },
        "count_background_reserves: no reservoir on another queue"
    );
    // The sixteenth method of the objects: its table, without epochs.
    let table = reference.native_table();
    assert_eq!(
        (table.slots, table.reached_epoch),
        (u64::from(reference.objects.capacity()), None),
        "native_table: {table:?}"
    );
}

#[test]
fn wrong_device_is_refused() {
    let one = device(&DeviceOptions::default());
    let other = device(&DeviceOptions::default());
    let (source, target) = (buffer(&one, 16), buffer(&one, 16));
    run(
        &one,
        &[&tape(&one, |pass| pass.fill_buffer(whole(source, 16), 7))],
    );
    let copy = tape(&one, |pass| {
        pass.copy_buffer(&BufferCopy {
            from: whole(source, 16),
            to: target,
            to_offset: 0,
        });
    });
    let value = |device: &GpuDevice| reference(device).objects.completed(MAIN);
    let before = (value(&one), value(&other));
    // A batch of the one submitted to the other: refused before anything runs, on either.
    let (batch, report) = encoded(&one, &[&copy], BatchKind::Image);
    assert_eq!(report.commands, 1);
    assert_eq!(
        submitted(&other, batch),
        Err(GpuError::WrongDevice { object: "batch" })
    );
    // A kept form of the one presented to the other: refused, by its check and by a
    // submission.
    let main = one.objects.queues.native(QueueRole::Main);
    let form = reference(&one)
        .encode_kept(&copy, &one.handles(), main)
        .unwrap_or_else(|error| panic!("a kept form: {error}"));
    assert_eq!(
        reference(&other).verify_kept(main, &form),
        Err(KeptStale::WrongDevice)
    );
    let mut list = BatchList::with_places(0, 1);
    assert!(list.push_kept(&form).is_ok());
    assert_eq!(
        reference(&other).submit(main, &mut list, &[]),
        Err(GpuError::WrongDevice {
            object: "kept form"
        })
    );
    assert_eq!(
        (value(&one), value(&other)),
        before,
        "nothing submitted on either"
    );
    assert!(
        !every_word_is(&content(&one, target), 7_u32),
        "the copy never ran"
    );
    assert!(reference(&one).verify_kept(main, &form).is_ok());
    // A native object of the one, retired on the other: refused by its name, nothing marked;
    // the object of the other at the same rank and generation stays live.
    let slot = slot_of(&one, HandleWord::of(HandleKind::Buffer, source.raw()));
    let twin_buffer = buffer(&other, 16);
    let twin = slot_of(
        &other,
        HandleWord::of(HandleKind::Buffer, twin_buffer.raw()),
    );
    assert_eq!(
        (twin.rank(), twin.generation()),
        (slot.rank(), slot.generation())
    );
    let objects = &reference(&other).objects;
    let wrong = |object| GpuError::WrongDevice { object };
    assert_eq!(objects.retire(slot), Err(wrong("native object")));
    assert_eq!(
        reference(&other).retire(form.slot()),
        Err(wrong("kept form")),
        "a kept form of the one, retired on the other"
    );
    // Its release touches nothing and says it gone: the twin keeps its shape and is written.
    assert_eq!(reference(&other).release(slot), Ok(Released::Gone));
    run(
        &other,
        &[&tape(&other, |pass| {
            pass.fill_buffer(whole(twin_buffer, 16), 5)
        })],
    );
    assert!(
        every_word_is(&content(&other, twin_buffer), 5_u32),
        "the twin is written after the release of the slot of the one"
    );
    // A placement in a heap of the one, and a view of a buffer of the one, asked of the
    // other: refused by name, nothing made.
    let heap = reference(&one)
        .objects
        .create(&CreateRequest::Heap(&heap_desc(4096)))
        .unwrap_or_else(|error| panic!("a heap: {error}"));
    let placed = buffer_desc(16);
    assert_eq!(
        objects.create(&CreateRequest::Buffer {
            desc: &placed,
            at: Some(NativePlacement { heap, offset: 0 }),
            upload_ring: false,
        }),
        Err(wrong("heap"))
    );
    let view = ViewDesc {
        resource: ViewResource::Buffer(source),
        writable: false,
    };
    assert_eq!(
        objects.create(&CreateRequest::View {
            desc: &view,
            resource: slot,
            case: BindIndex(0),
        }),
        Err(wrong("resource"))
    );
    // Nothing taken: the next object of the other takes the rank after its twin.
    let next = slot_of(
        &other,
        HandleWord::of(HandleKind::Buffer, buffer(&other, 16).raw()),
    );
    assert_eq!(next.rank(), twin.rank() + 1, "no rank taken by a refusal");
    // The twin was never marked: it retires now.
    assert_eq!(objects.retire(twin), Ok(()));
}

#[test]
fn kept_batch_after_reopen_is_refused() {
    let before = device(&DeviceOptions::default());
    let target = buffer(&before, 16);
    let fill = tape(&before, |pass| pass.fill_buffer(whole(target, 16), 3));
    let main = before.objects.queues.native(QueueRole::Main);
    let form = reference(&before)
        .encode_kept(&fill, &before.handles(), main)
        .unwrap_or_else(|error| panic!("a kept form: {error}"));
    // The device closed without giving the form back, then opened again.
    drop(before);
    let reopened = device(&DeviceOptions::default());
    // The same handle on the reopened device, holding other words: what the old form would
    // overwrite were it run.
    let again = buffer(&reopened, 16);
    assert_eq!(again, target);
    run(
        &reopened,
        &[&tape(&reopened, |pass| {
            pass.fill_buffer(whole(again, 16), 9)
        })],
    );
    let submitted_before = reference(&reopened).objects.completed(MAIN);
    assert_eq!(
        reference(&reopened).verify_kept(main, &form),
        Err(KeptStale::WrongDevice)
    );
    assert_eq!(
        resubmit(&reopened, main, &form),
        Err(KeptStale::WrongDevice)
    );
    assert_eq!(
        reference(&reopened).objects.completed(MAIN),
        submitted_before,
        "nothing submitted"
    );
    assert!(
        every_word_is(&content(&reopened, again), 9_u32),
        "nothing of the old form ran"
    );
}

#[test]
fn full_upload_grows_at_the_service_point() {
    use crate::backend::objects::RegionOutcome;
    use crate::memory::range_buffer::RangeBuffer;
    use crate::memory::upload_ring::wanted_region_bytes;
    use crate::queue::timeline::TimelinePoint;
    use crate::settings::memory::UPLOAD_BYTES_HIGHEST;

    let device = device(&DeviceOptions::default());
    let reference = reference(&device);
    let ring = device.upload_ring();
    let region = ring.region_bytes();
    let half = region / 2;
    let opening = ring.native();
    let align = device.upload_align();
    let asked = |bytes: u64| usize::try_from(bytes).unwrap_or(usize::MAX);
    // An image takes half a region, then an upload of a whole region is refused.
    assert_eq!(device.begin_upload_region(0), Ok(RegionOutcome::Opened));
    let mut refused = None;
    tape(&device, |pass| {
        assert!(pass.upload(asked(half), &mut |_| {}).is_ok());
        refused = Some(pass.upload(asked(region), &mut |_| {}));
    });
    assert!(matches!(refused, Some(Err(GpuError::UploadFull { .. }))));
    let sealed = reference.simulate_submission(MAIN);
    let point = TimelinePoint {
        role: QueueRole::Main,
        value: sealed,
    };
    assert_eq!(ring.seal(0, point), Ok(()));
    reference.simulate_progress(MAIN, sealed);
    // Work in flight on the main queue when the ring changes: the old buffer waits for it.
    let in_flight = reference.simulate_submission(MAIN);
    device.serve_objects();
    serve_ring_steps(&device, false);
    let wanted = wanted_region_bytes(half, region, 1, align, UPLOAD_BYTES_HIGHEST);
    assert!(wanted > region);
    assert_eq!(
        ring.region_bytes(),
        wanted,
        "the regions take the size wanted"
    );
    assert_ne!(ring.native(), opening);
    assert_eq!(ring.switched(), 1);
    // The old buffer is retired, not given back while a queue may still read it.
    assert!(reference.read_content(opening, &mut |_| {}));
    device.serve_upload_ring(false);
    assert!(reference.read_content(opening, &mut |_| {}));
    // Every queue passed it: the next service points give it back, after its views.
    reference.simulate_progress(MAIN, in_flight);
    serve_ring_steps(&device, false);
    assert!(!reference.read_content(opening, &mut |_| {}));
    // The upload of a whole region goes through at the next image, read from the new buffer.
    assert_eq!(device.begin_upload_region(0), Ok(RegionOutcome::Opened));
    let target = buffer(&device, region);
    let written: Vec<u8> = (0..region)
        .map(|at| u8::try_from(at % 251).unwrap_or(0))
        .collect();
    let copy = tape(&device, |pass| {
        let from = pass
            .upload(written.len(), &mut |bytes| {
                assert!(bytes.write(0, &written).is_ok());
            })
            .unwrap_or_else(|error| panic!("an upload of a whole region: {error}"));
        pass.copy_buffer(&BufferCopy {
            from,
            to: target,
            to_offset: 0,
        });
    });
    assert_eq!(run(&device, &[&copy]).commands, 1);
    assert!(
        content(&device, target) == written,
        "the copy read the new buffer"
    );
    let at = reference.simulate_submission(MAIN);
    assert_eq!(
        ring.seal(
            0,
            TimelinePoint {
                role: QueueRole::Main,
                value: at,
            }
        ),
        Ok(())
    );
    reference.simulate_progress(MAIN, at);
    // A buffer of ranges of four ranges of half a region each, sent by `send_ranges`: what
    // the region does not hold is counted once, all of it, so that the service point makes
    // one ring of the size missing, and the buffer leaves whole at the next image.
    let grown = ring.region_bytes();
    let quarter = (grown / 2).next_multiple_of(align);
    let mut ranges = device
        .create_range_buffer(&buffer_desc(8 * quarter), 8)
        .unwrap_or_else(|error| panic!("a buffer of ranges: {error}"));
    let range_align = 1 << align.trailing_zeros();
    let sent: Vec<u8> = (0..4 * quarter)
        .map(|at| u8::try_from(at % 241).unwrap_or(0))
        .collect();
    let mut placed = Vec::new();
    for bytes in sent.chunks(asked(quarter)) {
        let range = ranges
            .take_range(quarter, range_align)
            .unwrap_or_else(|| panic!("a range"));
        assert_eq!(ranges.write(range, 0, bytes), Ok(()));
        placed.push((range.offset(), bytes));
    }
    let send = |ranges: &mut RangeBuffer| {
        assert_eq!(device.begin_upload_region(0), Ok(RegionOutcome::Opened));
        let tape = tape(&device, |pass| {
            assert_eq!(pass.send_ranges(ranges), Ok(()));
        });
        run(&device, &[&tape]);
        let at = reference.simulate_submission(MAIN);
        let point = TimelinePoint {
            role: QueueRole::Main,
            value: at,
        };
        assert_eq!(ring.seal(0, point), Ok(()));
        reference.simulate_progress(MAIN, at);
    };
    send(&mut ranges);
    let waiting = ranges.pending_bytes();
    assert!(waiting > quarter, "more than the span refused waits");
    let switched = ring.switched();
    device.serve_objects();
    serve_ring_steps(&device, false);
    assert_eq!(ring.switched(), switched + 1, "one new ring");
    assert!(ring.region_bytes() >= 4 * quarter, "of the size missing");
    send(&mut ranges);
    assert_eq!(ranges.pending_bytes(), 0, "the buffer left whole");
    let received = content(&device, ranges.buffer());
    for (offset, bytes) in placed {
        let start = asked(offset);
        assert!(
            received.get(start..start + bytes.len()) == Some(bytes),
            "the range at {offset} at its place"
        );
    }
}

/// Fixed (test): the seed of the ranges drawn, so that a failure replays.
const RANGES_SEED: u64 = 0x9E37_79B9_7F4A_7C15;
/// Fixed (test): how many copies and how many fills draw their ranges.
const RANGES_DRAWN: usize = 96;
/// Fixed (test): the bytes of the buffers the ranges are drawn around.
const RANGE_BUFFER_BYTES: u64 = 64;
/// Fixed (test): one draw in this many falls near the end of the integers.
const NEAR_OVERFLOW_ONE_IN: u64 = 6;

/// An offset or a size drawn: mostly a byte from zero to twice the buffer, sometimes near the
/// end of the integers, so that an end that overflows is drawn too.
fn drawn_bound(draws: &mut Draws) -> u64 {
    let value = draws.number();
    if value.is_multiple_of(NEAR_OVERFLOW_ONE_IN) {
        u64::MAX - (value >> 8) % RANGE_BUFFER_BYTES
    } else {
        (value >> 8) % (RANGE_BUFFER_BYTES * 2 + 1)
    }
}

/// Whether `bytes` from `offset` lie in a buffer of `RANGE_BUFFER_BYTES`.
fn fits(offset: u64, bytes: u64) -> bool {
    offset
        .checked_add(bytes)
        .is_some_and(|end| end <= RANGE_BUFFER_BYTES)
}

/// The span `offset..offset + bytes` of a buffer, as indices.
fn span_of(offset: u64, bytes: u64) -> core::ops::Range<usize> {
    let start = usize::try_from(offset).unwrap_or(usize::MAX);
    start..start.saturating_add(usize::try_from(bytes).unwrap_or(usize::MAX))
}

/// Asserts that `report` says one command skipped at fault, out of bounds, and none encoded.
fn refused_out_of_bounds(report: &EncodeReport, what: &str) {
    assert_eq!(report.commands, 0, "{what}: {report:?}");
    assert_eq!(report.skipped[SkipReason::Faulty.rank()], 1, "{what}");
    assert!(
        matches!(report.first_skip, Some(GpuError::OutOfBounds { .. })),
        "{what}: {report:?}"
    );
}

#[test]
fn out_of_bounds_ranges_are_refused() {
    let device = device(&DeviceOptions::default());
    let (source, target) = (
        buffer(&device, RANGE_BUFFER_BYTES),
        buffer(&device, RANGE_BUFFER_BYTES),
    );
    // Each word of the source its own value, so that a byte copied from the wrong place shows.
    let seed = tape(&device, |pass| {
        for word in 0..RANGE_BUFFER_BYTES / 4 {
            let range = BufferRange {
                offset: word * 4,
                bytes: 4,
                ..whole(source, RANGE_BUFFER_BYTES)
            };
            pass.fill_buffer(range, u32::try_from(word + 1).unwrap_or(0) * 0x0101_0101);
        }
    });
    run(&device, &[&seed]);
    let source_bytes = content(&device, source);
    let mut expected = content(&device, target);
    let mut draws = Draws::new(RANGES_SEED);
    let (mut inside, mut outside) = (0, 0);
    for at in 0..RANGES_DRAWN {
        let (offset, bytes, to_offset) = (
            drawn_bound(&mut draws),
            drawn_bound(&mut draws),
            drawn_bound(&mut draws),
        );
        let copy = tape(&device, |pass| {
            pass.copy_buffer(&BufferCopy {
                from: BufferRange {
                    offset,
                    bytes,
                    ..whole(source, RANGE_BUFFER_BYTES)
                },
                to: target,
                to_offset,
            });
        });
        let report = run(&device, &[&copy]);
        let what = format!("copy {at}: {bytes} bytes from {offset} to {to_offset}");
        if fits(offset, bytes) && fits(to_offset, bytes) {
            inside += 1;
            assert_eq!(report.commands, 1, "{what}: {report:?}");
            let copied = &source_bytes[span_of(offset, bytes)];
            expected[span_of(to_offset, bytes)].copy_from_slice(copied);
        } else {
            outside += 1;
            refused_out_of_bounds(&report, &what);
        }
        assert_eq!(content(&device, target), expected, "{what}");
        // A fill of the same range, its words aligned.
        let (offset, bytes) = (offset & !3, bytes & !3);
        let fill = tape(&device, |pass| {
            let range = BufferRange {
                offset,
                bytes,
                ..whole(target, RANGE_BUFFER_BYTES)
            };
            pass.fill_buffer(range, u32::try_from(at).unwrap_or(0));
        });
        let report = run(&device, &[&fill]);
        let what = format!("fill {at}: {bytes} bytes from {offset}");
        if fits(offset, bytes) {
            inside += 1;
            assert_eq!(report.commands, 1, "{what}: {report:?}");
            let value = u32::try_from(at).unwrap_or(0).to_le_bytes();
            for word in expected[span_of(offset, bytes)].as_chunks_mut::<4>().0 {
                *word = value;
            }
        } else {
            outside += 1;
            refused_out_of_bounds(&report, &what);
        }
        assert_eq!(content(&device, target), expected, "{what}");
    }
    assert!(inside > 0 && outside > 0, "{inside} in, {outside} out");
    // Within one buffer: two ranges that share a byte are refused, two apart are copied.
    let within = |offset, to_offset| {
        tape(&device, |pass| {
            pass.copy_buffer(&BufferCopy {
                from: BufferRange {
                    offset,
                    bytes: 16,
                    ..whole(target, RANGE_BUFFER_BYTES)
                },
                to: target,
                to_offset,
            });
        })
    };
    refused_out_of_bounds(&run(&device, &[&within(0, 8)]), "overlapping, after");
    refused_out_of_bounds(&run(&device, &[&within(8, 0)]), "overlapping, before");
    assert_eq!(content(&device, target), expected);
    assert_eq!(run(&device, &[&within(0, 16)]).commands, 1);
    expected.copy_within(0..16, 16);
    assert_eq!(content(&device, target), expected);
    // The places of a texture: past its side, past its mips, and over itself.
    let texture = texture(
        &device,
        TextureUsage::COPY_SOURCE.with(TextureUsage::COPY_DESTINATION),
    );
    let place = |mip, x| TextureRegion {
        texture,
        mip,
        layer: 0,
        x,
        y: 0,
    };
    let copy = |from, to| {
        tape(&device, |pass| {
            pass.copy_texture(&TextureCopy::TextureToTexture {
                from,
                to,
                extent: [2, 1],
            });
        })
    };
    let refused = [
        ("past its side", place(0, 3)),
        ("past its mips", place(1, 2)),
        ("over itself", place(0, 1)),
    ];
    for (what, to) in refused {
        refused_out_of_bounds(&run(&device, &[&copy(place(0, 0), to)]), what);
    }
    assert_eq!(run(&device, &[&copy(place(0, 0), place(0, 2))]).commands, 1);
}

#[test]
fn usage_mismatch_is_refused() {
    let device = device(&DeviceOptions::default());
    let made = |usage| {
        device
            .create_buffer(
                &BufferDesc {
                    usage,
                    ..buffer_desc(16)
                },
                None,
            )
            .unwrap_or_else(|error| panic!("a buffer: {error}"))
    };
    let both = BufferUsage::COPY_SOURCE.with(BufferUsage::COPY_DESTINATION);
    let (readable, writable, either) = (
        made(BufferUsage::COPY_SOURCE),
        made(BufferUsage::COPY_DESTINATION),
        made(both),
    );
    let fill = |target| tape(&device, |pass| pass.fill_buffer(whole(target, 16), 6));
    let copy = |from, to| {
        tape(&device, |pass| {
            pass.copy_buffer(&BufferCopy {
                from: whole(from, 16),
                to,
                to_offset: 0,
            });
        })
    };
    let attached = |usage| {
        let texture = texture(&device, usage);
        (texture, cleared_pass(&device, &[texture]))
    };
    // Each use, on a resource made without it: skipped, at fault, by `gpu.usage_mismatch`.
    let (unattachable, cleared_in_vain) = attached(TextureUsage::SHADER_READ);
    let refused = [
        (FILL_WITHOUT_DESTINATION_USE, fill(readable)),
        (COPY_WITHOUT_SOURCE_USE, copy(writable, either)),
        (COPY_WITHOUT_DESTINATION_USE, copy(either, readable)),
        (ATTACHMENT_WITHOUT_TARGET_USE, cleared_in_vain),
    ];
    for (refusal, tape) in &refused {
        let report = run(&device, &[tape]);
        assert_eq!(report.commands, 0, "{refusal:?}: {report:?}");
        assert_eq!(report.skipped[SkipReason::Faulty.rank()], 1, "{refusal:?}");
        assert_eq!(report.first_skip, Some(*refusal), "{report:?}");
    }
    for buffer in [readable, writable, either] {
        assert!(content(&device, buffer).iter().all(|byte| *byte == 0));
    }
    assert!(
        texture_content(&device, unattachable)
            .iter()
            .all(|byte| *byte == 0)
    );
    // The same uses, on resources made with them: encoded and executed.
    let (target, cleared) = attached(TextureUsage::RENDER_TARGET);
    for tape in [fill(writable), copy(readable, either), cleared] {
        assert_eq!(run(&device, &[&tape]).commands, 1);
    }
    assert!(every_word_is(&content(&device, writable), 6_u32));
    assert!(every_word_is(
        &texture_content(&device, target),
        u32::from_le_bytes([255, 0, 0, 255])
    ));
    // An indirect batch reads its arguments and its count only in buffers made with
    // `indirect`: without it, skipped at fault and nothing drawn; with it, executed.
    let indirect = |args_usage, count_usage| {
        let args = buffer_with(&device, 32, args_usage);
        let count = buffer_with(&device, 16, count_usage);
        let one = tape(&device, |pass| pass.fill_buffer(whole(count, 16), 1));
        let draws = indirect_draws(&device, args, count);
        let before = reference(&device).indirect_draws();
        let report = run(&device, &[&one, &draws]);
        (report, reference(&device).indirect_draws() - before)
    };
    let without = BufferUsage::COPY_SOURCE;
    for (what, args, count) in [
        ("arguments without indirect", without, BufferUsage::INDIRECT),
        ("a count without indirect", BufferUsage::INDIRECT, without),
    ] {
        let (report, drawn) = indirect(args, count);
        assert_eq!(
            report.commands, 3,
            "{what}: the fill, the pass and its pipeline only"
        );
        assert_eq!(report.skipped[SkipReason::Faulty.rank()], 1, "{what}");
        assert!(
            matches!(report.first_skip, Some(GpuError::UsageMismatch { .. })),
            "{what}: {report:?}"
        );
        assert_eq!(drawn, 0, "{what}: nothing drawn");
    }
    let (report, drawn) = indirect(BufferUsage::INDIRECT, BufferUsage::INDIRECT);
    assert_eq!(report.commands, 4, "{report:?}");
    assert_eq!(drawn, 1);
}

/// A render pass into a target of its own that poses a pipeline and draws one indirect batch, its
/// arguments in `args`, its count in the first word of `count`, at most one draw.
fn indirect_draws(device: &GpuDevice, args: BufferId, count: BufferId) -> CommandTape {
    let pipeline = render_pipeline(device);
    let target = texture(device, TextureUsage::RENDER_TARGET);
    let colors = [ColorAttachment {
        target: TextureRegion::corner(target),
        load: LoadAction::DontCare,
        store: StoreAction::DontCare,
    }];
    let pass = RenderPassDesc {
        colors: &colors,
        depth: None,
        resumes: false,
        suspends: false,
    };
    device
        .begin_render(&pass, &HEADER)
        .and_then(|mut recorder| {
            recorder.set_pipeline(pipeline)?;
            recorder.draw_indirect(&IndirectBatch {
                args: whole(args, 16),
                count: whole(count, 4),
                max_count: 1,
                stride: DRAW_ARGS_STRIDE,
            });
            recorder.finish()
        })
        .unwrap_or_else(|error| panic!("a pass of indirect draws: {error}"))
}

/// Fixed (test): the steps of the copies between a buffer and a texture under Metal, the offset
/// from a texture, the offset to a texture, the rows (`docs/specs/P2-fenetre-carte-graphique-et-affichage/010-carte-graphique/001-gpu-sommaire-et-validation.md` line 2).
const METAL_TEXEL_STEPS: [u32; 3] = [16, 1, 1];
/// Fixed (test): the bytes of the buffer of rows of these copies, past every step.
const STEPPED_ROWS_BYTES: u64 = 2048;

/// What the encoding of a copy of texels said: `None` when it encoded, the description of its
/// fault otherwise.
fn texel_copy_fault(device: &GpuDevice, copy: TextureCopy) -> Option<GpuError> {
    let copied = tape(device, |pass| pass.copy_texture(&copy));
    run(device, &[&copied]).first_skip
}

/// `the_reference_refuses_what_its_profile_refuses` (`docs/specs/P2-fenetre-carte-graphique-et-affichage/010-carte-graphique/001-gpu-sommaire-et-validation.md` line 2):
/// the reference opened at the steps of Metal, then at those of Direct3D 12 without unrestricted
/// pitches: a copy from a texture to a buffer at an offset of one texel, a copy from a buffer to
/// a texture at the same offset, a copy whose rows are a texel past a row, each refused by the
/// fault its profile names, in the order of the faults (the offset before the rows), or encoded.
/// Fault seen failing: the check on a value fixed and not read, the offset of one texel from a
/// texture encoded at the steps of Metal.
#[test]
fn the_reference_refuses_what_its_profile_refuses() {
    use crate::retire::tests::{STRICT_TEXEL_STEPS, device_with_texel_steps};

    const FROM: GpuError = COPY_OFF_THE_STEP_FROM_TEXTURE;
    const TO: GpuError = COPY_OFF_THE_STEP_TO_TEXTURE;
    const PITCH: GpuError = COPY_OFF_THE_PITCH;
    for (steps, expected) in [
        (METAL_TEXEL_STEPS, [Some(FROM), None, None, Some(FROM)]),
        (
            STRICT_TEXEL_STEPS,
            [Some(FROM), Some(TO), Some(PITCH), Some(FROM)],
        ),
    ] {
        let device = device_with_texel_steps(steps, &DeviceOptions::default());
        let usage = TextureUsage::COPY_SOURCE.with(TextureUsage::COPY_DESTINATION);
        let texture = texture(&device, usage);
        let rows = buffer(&device, STEPPED_ROWS_BYTES);
        let texel = TextureFormat::Rgba8Unorm.texel_bytes();
        let row = 4 * texel;
        let texels = |offset: u64, row_bytes: u64| BufferTexels {
            range: BufferRange {
                buffer: BufferRef::Buffer(rows),
                offset,
                bytes: STEPPED_ROWS_BYTES - offset,
            },
            row_bytes: t3dd_base::saturated_u32_of(row_bytes),
        };
        let place = TextureRegion::corner(texture);
        let copies = [
            TextureCopy::TextureToBuffer {
                from: place,
                to: texels(texel, row),
                extent: [4, 1],
            },
            TextureCopy::BufferToTexture {
                from: texels(texel, row),
                to: place,
                extent: [4, 1],
            },
            TextureCopy::TextureToBuffer {
                from: place,
                to: texels(0, row + texel),
                extent: [4, 2],
            },
            TextureCopy::TextureToBuffer {
                from: place,
                to: texels(texel, row + texel),
                extent: [4, 2],
            },
        ];
        for (at, (copy, expected)) in copies.into_iter().zip(expected).enumerate() {
            assert_eq!(
                texel_copy_fault(&device, copy),
                expected,
                "copy {at} at the steps {steps:?}"
            );
        }
    }
}

/// `readback_slots_start_on_the_texture_copy_step` (`docs/specs/P2-fenetre-carte-graphique-et-affichage/010-carte-graphique/001-gpu-sommaire-et-validation.md` line 2):
/// on the reference at its own profile, at the steps of Metal and at those of Direct3D 12
/// without unrestricted pitches, every case of a ring of cases of four bytes starts on a
/// multiple of the step of the offset of a copy from a texture. Fault seen failing: the step of
/// the cases at 4, the second case starts at 4 at the steps of Metal.
#[test]
fn readback_slots_start_on_the_texture_copy_step() {
    use crate::retire::tests::{STRICT_TEXEL_STEPS, device_with_texel_steps};

    /// Fixed (test): the cases of the ring, and their bytes, under every step.
    const SLOTS: u32 = 3;
    const SLOT_BYTES: u64 = 4;
    for steps in [[1, 1, 1], METAL_TEXEL_STEPS, STRICT_TEXEL_STEPS] {
        let device = device_with_texel_steps(steps, &DeviceOptions::default());
        let ring = device
            .create_readback_ring(SLOTS, SLOT_BYTES)
            .unwrap_or_else(|error| panic!("a ring: {error}"));
        for slot in 0..SLOTS {
            let start = reference(&device)
                .readback_slot_start(ring.id(), slot)
                .unwrap_or_else(|| panic!("the case {slot}"));
            assert!(
                start.is_multiple_of(u64::from(steps[0])),
                "the case {slot} starts at {start} at the steps {steps:?}"
            );
        }
    }
}

/// `a_read_back_row_follows_the_row_pitch` (`docs/specs/P2-fenetre-carte-graphique-et-affichage/010-carte-graphique/001-gpu-sommaire-et-validation.md` line 2): on the
/// reference at the steps of Direct3D 12 without unrestricted pitches, a reading of 3 × 2 texels
/// of `rgba8_unorm` takes rows of 256 bytes, and its second row arrives a row further. Fault seen
/// failing: the step of the rows on the copy step alone, rows of 16 bytes.
#[test]
fn a_read_back_row_follows_the_row_pitch() {
    use crate::retire::tests::{STRICT_TEXEL_STEPS, device_with_texel_steps};

    /// Fixed (test): the rows of a reading at the steps of Direct3D 12.
    const PITCH: u64 = 256;
    /// Fixed (test): the bytes of a row of three texels of `rgba8_unorm`.
    const ROW: usize = 12;
    let device = device_with_texel_steps(STRICT_TEXEL_STEPS, &DeviceOptions::default());
    assert!(device.begin_upload_region(0).is_ok());
    let texture = copied_texture(&device);
    let ring = device
        .create_readback_ring(1, 2 * PITCH)
        .unwrap_or_else(|error| panic!("a ring: {error}"));
    let rows = buffer(&device, 2 * PITCH);
    let texels: [u8; 2 * ROW] = rising_texels();
    let mut ticket = None;
    let copied = tape(&device, |pass| {
        // Each row of texels at its place in the buffer of rows, on the pitch of the copies.
        for (at, texels) in texels.chunks(ROW).enumerate() {
            let from = pass
                .upload(ROW, &mut |bytes| assert!(bytes.write(0, texels).is_ok()))
                .unwrap_or_else(|error| panic!("an upload: {error}"));
            pass.copy_buffer(&BufferCopy {
                from,
                to: rows,
                to_offset: PITCH * u64::try_from(at).unwrap_or(0),
            });
        }
        pass.copy_texture(&TextureCopy::BufferToTexture {
            from: BufferTexels {
                range: whole(rows, 2 * PITCH),
                row_bytes: t3dd_base::saturated_u32_of(PITCH),
            },
            to: TextureRegion::corner(texture),
            extent: [3, 2],
        });
        ticket = pass
            .read_back(
                &ring,
                ReadSource::Texture {
                    from: TextureRegion::corner(texture),
                    extent: [3, 2],
                    format: TextureFormat::Rgba8Unorm,
                },
            )
            .ok();
    });
    let ticket = ticket.unwrap_or_else(|| panic!("a ticket"));
    assert_eq!(ticket.row_bytes(), PITCH, "rows on the pitch of the copies");
    let report = run(&device, &[&copied]);
    assert_eq!(report.first_skip, None, "{report:?}");
    let mut bytes = Vec::new();
    assert_eq!(
        ring.try_take(&device, ticket, &mut |case| bytes = case.to_vec()),
        Ok(ReadOutcome::Ready)
    );
    let pitch = usize::try_from(PITCH).unwrap_or(usize::MAX);
    assert_eq!(bytes.get(..ROW), texels.get(..ROW), "the first row");
    assert_eq!(
        bytes.get(pitch..pitch + ROW),
        texels.get(ROW..),
        "the second row, a pitch further"
    );
}

#[test]
fn the_ring_in_use_is_refused_as_in_use_once_a_newer_one_is_marked() {
    use crate::backend::objects::RegionOutcome;

    let device = device(&DeviceOptions::default());
    let realization = reference(&device);
    let desc = BufferDesc {
        kind: MemoryKind::Upload,
        usage: BufferUsage::COPY_SOURCE,
        ..buffer_desc(1 << 16)
    };
    let ring = || {
        realization
            .create(&CreateRequest::Buffer {
                desc: &desc,
                at: None,
                upload_ring: true,
            })
            .unwrap_or_else(|error| panic!("a ring made: {error}"))
    };
    let serving = ring();
    assert_eq!(
        realization.switch_upload_ring(serving),
        Ok(RegionOutcome::Opened)
    );
    // A newer ring carries the mark, never switched to: the one in use is refused as in use,
    // as every realization says it, not as a buffer without the mark.
    let newer = ring();
    assert_eq!(
        realization.switch_upload_ring(serving),
        Err(GpuError::UsageMismatch {
            what: "a switch to the upload ring in use"
        })
    );
    assert_eq!(
        realization.switch_upload_ring(newer),
        Ok(RegionOutcome::Opened)
    );
}

/// A command with two faults, its own and an access its pass does not declare, is refused by its
/// own: the declaration is checked last, after the checks of the command. Fault seen failing: the
/// declaration checked where the buffer resolves, the copy is refused as undeclared.
#[test]
fn a_command_at_fault_is_refused_by_its_own_fault_first() {
    let device = device(&DeviceOptions::default());
    let (source, declared) = (buffer(&device, 32), buffer(&device, 16));
    let accesses = [DeclaredAccess {
        resource: DeviceObject::Buffer(declared),
        stages: StageMask::COPY,
        accesses: AccessMask::COPY_WRITE,
        writes: true,
    }];
    let header = PassHeader {
        accesses: &accesses,
        ..HEADER
    };
    // A copy of the buffer onto itself, its two ranges overlapping; the buffer not declared.
    let overlapping = crate::encode::tests::copy_tape(&device, &header, |pass| {
        pass.copy_buffer(&BufferCopy {
            from: whole(source, 16),
            to: source,
            to_offset: 8,
        });
    });
    let report = run(&device, &[&overlapping]);
    assert_eq!(report.commands, 0);
    assert_eq!(report.first_skip, Some(crate::COPY_OVERLAPPING));
}

/// A pass that declares its target alone copies what it uploaded there: the upload ring is never
/// declared (`docs/specs/P2-fenetre-carte-graphique-et-affichage/010-carte-graphique/005-gpu-files-compteurs-coupures-de-sync.md`
/// §3.9). Fault to see failing: the ring tested as the other resources, the copy skipped.
#[test]
fn a_pass_reads_its_own_uploads_undeclared() {
    let device = device(&DeviceOptions::default());
    assert!(device.begin_upload_region(0).is_ok());
    let target = buffer(&device, 16);
    let accesses = [DeclaredAccess {
        resource: DeviceObject::Buffer(target),
        stages: StageMask::COPY,
        accesses: AccessMask::COPY_WRITE,
        writes: true,
    }];
    let header = PassHeader {
        accesses: &accesses,
        ..HEADER
    };
    let copy = crate::encode::tests::copy_tape(&device, &header, |pass| {
        let from = pass
            .upload(16, &mut |bytes| assert!(bytes.write(0, &[7; 16]).is_ok()))
            .unwrap_or_else(|error| panic!("an upload: {error}"));
        pass.copy_buffer(&BufferCopy {
            from,
            to: target,
            to_offset: 0,
        });
    });
    let report = run(&device, &[&copy]);
    assert_eq!((report.commands, report.first_skip), (1, None));
    assert_eq!(content(&device, target), [7; 16]);
}

/// The upload ring alone is read without being declared: the same copy, from a buffer the pass
/// does not declare, is refused and names that buffer
/// (`docs/specs/P2-fenetre-carte-graphique-et-affichage/010-carte-graphique/005-gpu-files-compteurs-coupures-de-sync.md`
/// §3.9). Fault to see failing: every read let through as those of the ring, the copy runs.
#[test]
fn only_the_upload_ring_is_read_undeclared() {
    let device = device(&DeviceOptions::default());
    let (source, target) = (buffer(&device, 16), buffer(&device, 16));
    let accesses = [DeclaredAccess {
        resource: DeviceObject::Buffer(target),
        stages: StageMask::COPY,
        accesses: AccessMask::COPY_WRITE,
        writes: true,
    }];
    let header = PassHeader {
        accesses: &accesses,
        ..HEADER
    };
    let copy = crate::encode::tests::copy_tape(&device, &header, |pass| {
        pass.copy_buffer(&BufferCopy {
            from: whole(source, 16),
            to: target,
            to_offset: 0,
        });
    });
    let report = run(&device, &[&copy]);
    assert_eq!(report.commands, 0);
    assert_eq!(
        report.first_skip,
        Some(GpuError::AccessUndeclared {
            resource: Some(DeviceObject::Buffer(source))
        })
    );
}

/// `undeclared_direct_access_is_skipped` (`docs/specs/P2-fenetre-carte-graphique-et-affichage/010-carte-graphique/005-gpu-files-compteurs-coupures-de-sync.md` §3.9, "Ce que l'encodage vérifie
/// en plus", and §12; `docs/specs/P2-fenetre-carte-graphique-et-affichage/010-carte-graphique/001-gpu-sommaire-et-validation.md` line 222 (9) (b)), on the reference first: a pass that declares
/// a source read and a target written encodes its copy between them; a copy into a buffer it did
/// not declare, and a fill of the source it declared read alone, are skipped and said
/// (`gpu.access_undeclared`, naming the resource), nothing written to them. A pass that declares
/// nothing is not tested, nor any pass with `gpu.validate.declared_accesses` off. Fault seen
/// failing: the test of the declaration taken out of the copies of buffers, the copy into the
/// buffer not declared runs and the count falls.
#[test]
fn undeclared_direct_access_is_skipped() {
    let run_on = |options: &DeviceOptions| {
        let device = device(options);
        let (source, target, other) = (
            buffer(&device, 16),
            buffer(&device, 16),
            buffer(&device, 16),
        );
        let seed = tape(&device, |pass| {
            pass.fill_buffer(whole(source, 16), 5);
            pass.fill_buffer(whole(target, 16), 3);
            pass.fill_buffer(whole(other, 16), 3);
        });
        assert_eq!(
            run(&device, &[&seed]).commands,
            3,
            "nothing declared, nothing tested"
        );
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
            ..HEADER
        };
        let copies = crate::encode::tests::copy_tape(&device, &header, |pass| {
            pass.copy_buffer(&BufferCopy {
                from: whole(source, 16),
                to: target,
                to_offset: 0,
            });
            pass.copy_buffer(&BufferCopy {
                from: whole(source, 16),
                to: other,
                to_offset: 0,
            });
            pass.fill_buffer(whole(source, 16), 9);
        });
        let report = run(&device, &[&copies]);
        let read = |buffer| content(&device, buffer);
        (report, read(source), read(target), read(other), other)
    };
    let (report, source, target, other, named) = run_on(&DeviceOptions::default());
    assert_eq!(report.commands, 1);
    assert_eq!(report.skipped[SkipReason::Faulty.rank()], 2);
    assert_eq!(
        report.first_skip,
        Some(GpuError::AccessUndeclared {
            resource: Some(DeviceObject::Buffer(named))
        })
    );
    assert!(every_word_is(&target, 5), "the declared copy ran");
    assert!(
        every_word_is(&other, 3),
        "the copy not declared wrote nothing"
    );
    assert!(
        every_word_is(&source, 5),
        "the fill of a source read wrote nothing"
    );
    // Turned off, nothing is tested.
    let off = DeviceOptions {
        validate: crate::GpuValidateSettings {
            declared_accesses: false,
            ..crate::GpuValidateSettings::default()
        },
        ..DeviceOptions::default()
    };
    let (report, source, _, other, _) = run_on(&off);
    assert_eq!(report.commands, 3);
    assert!(every_word_is(&other, 5));
    assert!(every_word_is(&source, 9));
}

/// `a_declaration_past_the_place_of_its_list_skips_its_pass` (spec
/// `331-carte-graphique-metal-dessin-et-calcul` point 10; `docs/specs/P2-fenetre-carte-graphique-et-affichage/010-carte-graphique/001-gpu-sommaire-et-validation.md` line 8): while
/// `gpu.validate.declared_accesses` is on, the passes of a list share the place of its accesses,
/// `gpu.tape.tapes_per_image` times `gpu.validate.declared_per_pass`. A pass that declares more
/// live buffers and textures than `gpu.validate.declared_per_pass`, but no more than the place, is
/// encoded and tested whole. A pass past the place is recorded whole, then skipped at its
/// encoding, each command counted `gpu.table_full` naming the setting, as on Metal. An access of
/// an object no command names is not counted. Off, nothing is tested. Fault seen failing: the pass
/// of two accesses, past one access a pass, was skipped.
#[test]
fn a_declaration_past_the_place_of_its_list_skips_its_pass() {
    let tapes = *crate::GpuTapeSettings::TAPES_PER_IMAGE_RANGE.start();
    let place = widen(tapes);
    let run_on = |declared: bool, sources: usize| {
        let mut options = DeviceOptions::default();
        options.tapes.tape.tapes_per_image = tapes;
        options.validate.declared_per_pass = 1;
        options.validate.declared_accesses = declared;
        let device = device(&options);
        let target = buffer(&device, 16);
        let read: Vec<_> = (0..sources).map(|_| buffer(&device, 16)).collect();
        let seed = tape(&device, |pass| pass.fill_buffer(whole(target, 16), 3));
        assert_eq!(run(&device, &[&seed]).commands, 1);
        let written = DeclaredAccess {
            resource: DeviceObject::Buffer(target),
            stages: StageMask::COPY,
            accesses: AccessMask::COPY_WRITE,
            writes: true,
        };
        let heap = DeclaredAccess {
            resource: DeviceObject::Heap(crate::model::handles::HeapId::from_raw(
                t3dd_base::RawHandle::new(0, core::num::NonZeroU32::MIN),
            )),
            ..written
        };
        let accesses: Vec<_> = [written, heap]
            .into_iter()
            .chain(read.iter().map(|source| DeclaredAccess {
                resource: DeviceObject::Buffer(*source),
                accesses: AccessMask::COPY_READ,
                writes: false,
                ..written
            }))
            .collect();
        let header = PassHeader {
            accesses: &accesses,
            ..HEADER
        };
        let fill = crate::encode::tests::copy_tape(&device, &header, |pass| {
            pass.fill_buffer(whole(target, 16), 9);
        });
        let report = run(&device, &[&fill]);
        (report, content(&device, target))
    };
    let (report, target) = run_on(true, 1);
    assert_eq!(report.commands, 1, "two accesses, past one a pass: tested");
    assert!(every_word_is(&target, 9));
    let (report, target) = run_on(true, place - 1);
    assert_eq!(report.commands, 1, "the whole place, the heap not counted");
    assert!(every_word_is(&target, 9));
    let (report, target) = run_on(true, place);
    assert_eq!(report.commands, 0, "the pass past the place is skipped");
    assert_eq!(report.skipped[SkipReason::Faulty.rank()], 1);
    assert_eq!(
        report.first_skip,
        Some(GpuError::TableFull {
            table: crate::DECLARED_ACCESSES_TABLE,
            capacity: tapes,
            setting: crate::GpuValidateSettings::DECLARED_PER_PASS_NAME,
        })
    );
    assert!(every_word_is(&target, 3), "nothing written");
    let (report, target) = run_on(false, place);
    assert_eq!(report.commands, 1, "off: nothing tested");
    assert!(every_word_is(&target, 9));
}
