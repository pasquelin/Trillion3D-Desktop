use crate::encode::tests::copy_tape;
use core::sync::atomic::Ordering;
use core::time::Duration;
use std::time::Instant;

use super::*;
use crate::backend::DeviceOptions;
use crate::backend::objects::NativeWait;
use crate::memory::kinds::TextureDesc;
use crate::memory::upload_ring::BackgroundRegion;
use crate::retire::tests::{buffer_with, device, reference, texture_desc};
use crate::settings::watch::{GpuReadbackSettings, WatchOptions};
use crate::submit::tests::service_point;

/// A texture of `width` × `height` texels of `rgba8_unorm` made with `usage`, holding `texels`,
/// sent through a background region of `device` and copied off the image.
fn texture_holding(
    device: &GpuDevice,
    extent: [u32; 2],
    usage: TextureUsage,
    texels: &[u8],
) -> TextureId {
    service_point(device);
    let mut leased = device
        .begin_background_region()
        .unwrap_or_else(|error| panic!("a lease: {error}"));
    texture_sent(device, &mut leased, extent, usage, texels)
}

/// A texture of `width` × `height` texels of `rgba8_unorm` made with `usage`, holding `texels`,
/// sent through the lease `leased` of `device` and copied off the image on the main queue.
pub(crate) fn texture_sent(
    device: &GpuDevice,
    leased: &mut BackgroundRegion<'_>,
    [width, height]: [u32; 2],
    usage: TextureUsage,
    texels: &[u8],
) -> TextureId {
    let texture = device
        .create_texture(
            &TextureDesc {
                width,
                height,
                usage: usage.with(TextureUsage::COPY_DESTINATION),
                ..texture_desc(1)
            },
            None,
        )
        .unwrap_or_else(|error| panic!("a texture: {error}"));
    let header = PassHeader::main(1, leased.pass_region());
    let tape = copy_tape(device, &header, |pass| {
        pass.upload_texels(texels, texture, [width, height], TextureFormat::Rgba8Unorm)
            .unwrap_or_else(|error| panic!("an upload: {error}"));
    });
    let sent = device.submit_background(QueueRole::Main, &[&tape], &[], Some(leased));
    assert!(
        matches!(sent, Ok(BackgroundSubmit::Submitted(_))),
        "{sent:?}"
    );
    texture
}

/// The instant a read of the tests waits until: the deadline of a step of the tests of the
/// watcher, which the reference reaches at the end of each submission, and which stays under
/// `gpu.wait.max_ms`.
fn later() -> Instant {
    Instant::now() + crate::test_support::TEST_DEVICE_WAIT_LIMIT
}

#[test]
fn a_texture_export_writes_its_rows_tight() {
    let device = device(&DeviceOptions::default());
    // A pattern of 3 × 2 texels of four bytes: rows of twelve bytes, fewer than the step of a
    // copy, so that a case holds them apart.
    let pattern: Vec<u8> = (1..=24).collect();
    let texture = texture_holding(&device, [3, 2], TextureUsage::COPY_SOURCE, &pattern);
    let step = device.read_row_step();
    assert!(step > 12, "the rows of the case are apart: {step}");
    let (file, extent) = texture_png(&device, texture, (0, 0), later())
        .unwrap_or_else(|error| panic!("an export: {error:?}"));
    assert_eq!(extent, [3, 2]);
    let decoder = png::Decoder::new(std::io::Cursor::new(file));
    let mut reader = decoder
        .read_info()
        .unwrap_or_else(|error| panic!("a PNG file: {error}"));
    let info = reader.info();
    assert_eq!((info.width, info.height), (3, 2));
    assert_eq!(info.color_type, png::ColorType::Rgba);
    assert_eq!(info.bit_depth, png::BitDepth::Eight);
    let mut read = vec![0; reader.output_buffer_size().unwrap_or(0)];
    let frame = reader
        .next_frame(&mut read)
        .unwrap_or_else(|error| panic!("its image: {error}"));
    read.truncate(frame.buffer_size());
    assert_eq!(read[..12], pattern[..12], "the first row");
    assert_eq!(read[12..], pattern[12..], "the second row, right after it");
}

/// `a_texture_read_sizes_its_case_on_the_step_of_the_rows` (`docs/design/gpu.md` amendment 29
/// line 2 (c)): under a profile whose rows step past the slices of the upload ring (that of
/// WebGPU, its slices on the step of a copy to a texture as every realization's), the case of
/// the ring of a read holds the rows at the step the recording aligns them on, and the read of a
/// texture passes. Fault seen failing: the case sized on `upload_align` alone, the recording
/// refuses `a read back past the bytes of a case`.
#[test]
fn a_texture_read_sizes_its_case_on_the_step_of_the_rows() {
    use crate::retire::tests::{STEPPED_ROWS_TEXEL_STEPS, device_with_uploads_on_texel_steps};

    let device =
        device_with_uploads_on_texel_steps(STEPPED_ROWS_TEXEL_STEPS, &DeviceOptions::default());
    assert_ne!(
        device.read_row_step(),
        device.upload_align(),
        "the rows step past the slices of the ring"
    );
    let texture = device
        .create_texture(
            &TextureDesc {
                width: 3,
                height: 2,
                usage: TextureUsage::COPY_SOURCE,
                ..texture_desc(1)
            },
            None,
        )
        .unwrap_or_else(|error| panic!("a texture: {error}"));
    let what = read_of(
        &device,
        DeviceObject::Texture(texture),
        ReadPart::Whole { mip: 0, layer: 0 },
        u64::MAX,
    )
    .unwrap_or_else(|error| panic!("what to read: {error}"));
    let read =
        read_tight(&device, what, later()).unwrap_or_else(|error| panic!("a read: {error:?}"));
    assert_eq!(read.len(), 3 * 2 * 4, "its rows read tight");
}

/// `PassRecorder::upload_texels` (`docs/design/gpu.md` amendment 59 line 4): under a profile
/// whose rows of a copy step on 256 bytes (that of WebGPU, and of Direct3D 12 without
/// unrestricted pitches), the packed rows are set apart on that step in the ring, and the texture
/// holds them as given. Fault seen failing: the rows sent packed, the copy skipped off the pitch.
#[test]
fn texels_sent_follow_the_step_of_the_rows() {
    use crate::retire::tests::{STEPPED_ROWS_TEXEL_STEPS, device_with_uploads_on_texel_steps};

    let device =
        device_with_uploads_on_texel_steps(STEPPED_ROWS_TEXEL_STEPS, &DeviceOptions::default());
    // Rows of twelve bytes, short of the step of the rows.
    let pattern: Vec<u8> = (1..=24).collect();
    let texture = texture_holding(&device, [3, 2], TextureUsage::COPY_SOURCE, &pattern);
    let what = read_of(
        &device,
        DeviceObject::Texture(texture),
        ReadPart::Whole { mip: 0, layer: 0 },
        u64::MAX,
    )
    .unwrap_or_else(|error| panic!("what to read: {error}"));
    let read =
        read_tight(&device, what, later()).unwrap_or_else(|error| panic!("a read: {error:?}"));
    assert_eq!(read, pattern, "the rows sent apart, read back as given");
}

/// `PassRecorder::upload_texels` (`docs/design/gpu.md` amendment 59 line 4): texels short of
/// their extent, past it, or an extent of no width or no height, are refused by
/// `gpu.out_of_bounds` before anything is taken from the ring; the bytes the extent asks
/// (`GpuDevice::texels_upload_bytes`) are those an upload of the right length takes.
#[test]
fn texels_refused_take_nothing_from_the_ring() {
    let device = device(&DeviceOptions::default());
    service_point(&device);
    let leased = device
        .begin_background_region()
        .unwrap_or_else(|error| panic!("a lease: {error}"));
    let texture = device
        .create_texture(
            &TextureDesc {
                width: 3,
                height: 2,
                usage: TextureUsage::COPY_DESTINATION,
                ..texture_desc(1)
            },
            None,
        )
        .unwrap_or_else(|error| panic!("a texture: {error}"));
    let header = PassHeader::main(1, leased.pass_region());
    let (region, _) = header.region.parts();
    let taken = || {
        device
            .backend_ref()
            .upload_taken(region)
            .unwrap_or_else(|error| panic!("the bytes taken: {error}"))
    };
    let format = TextureFormat::Rgba8Unorm;
    let whole: Vec<u8> = (1..=25).collect();
    let before = taken();
    let _tape = copy_tape(&device, &header, |pass| {
        for (case, texels, extent) in [
            ("short", &whole[..23], [3, 2]),
            ("long", &whole[..], [3, 2]),
            ("no width", &whole[..0], [0, 2]),
            ("no height", &whole[..0], [3, 0]),
        ] {
            assert!(
                matches!(
                    pass.upload_texels(texels, texture, extent, format),
                    Err(GpuError::OutOfBounds { .. })
                ),
                "{case}"
            );
        }
        assert_eq!(taken(), before, "nothing taken for a refusal");
        assert_eq!(
            pass.upload_texels(&whole[..24], texture, [3, 2], format),
            Ok(())
        );
    });
    assert_eq!(
        Some(taken() - before),
        device.texels_upload_bytes([3, 2], format),
        "the bytes of the extent taken"
    );
    assert_eq!(device.texels_upload_bytes([0, 2], format), None);
}

/// `PassRecorder::upload_texels` (`docs/design/gpu.md` amendment 59 line 4): texels sent in a
/// render pass are refused by `gpu.usage_mismatch` before anything is taken from the ring, as
/// any copy a render pass does not hold.
#[test]
fn texels_in_a_render_pass_are_refused_by_usage() {
    use crate::tape::format::{ColorAttachment, LoadAction, RenderPassDesc, StoreAction};

    let device = device(&DeviceOptions::default());
    service_point(&device);
    let leased = device
        .begin_background_region()
        .unwrap_or_else(|error| panic!("a lease: {error}"));
    let texture = device
        .create_texture(
            &TextureDesc {
                width: 3,
                height: 2,
                usage: TextureUsage::RENDER_TARGET.with(TextureUsage::COPY_DESTINATION),
                ..texture_desc(1)
            },
            None,
        )
        .unwrap_or_else(|error| panic!("a texture: {error}"));
    let header = PassHeader::main(1, leased.pass_region());
    let (region, _) = header.region.parts();
    let taken = || {
        device
            .backend_ref()
            .upload_taken(region)
            .unwrap_or_else(|error| panic!("the bytes taken: {error}"))
    };
    let colors = [ColorAttachment {
        target: TextureRegion::corner(texture),
        load: LoadAction::Clear([0.0, 0.0, 0.0, 1.0]),
        store: StoreAction::Store,
    }];
    let format = TextureFormat::Rgba8Unorm;
    let texels: Vec<u8> = (1..=24).collect();
    let before = taken();
    let mut pass = device
        .begin_render(
            &RenderPassDesc {
                colors: &colors,
                depth: None,
                resumes: false,
                suspends: false,
            },
            &header,
        )
        .unwrap_or_else(|error| panic!("a render pass: {error}"));
    let refused = pass.upload_texels(&texels, texture, [3, 2], format);
    assert!(
        matches!(refused, Err(GpuError::UsageMismatch { .. })),
        "{refused:?}"
    );
    assert_eq!(
        refused.map_err(|error| error.code().as_str()),
        Err("gpu.usage_mismatch")
    );
    assert_eq!(taken(), before, "nothing taken for a refusal");
    assert!(pass.finish().is_ok(), "the pass still closes");
}

#[test]
fn a_read_without_copy_source_is_refused_by_name() {
    // One place of ring, held: a read that made a ring would be refused for the table instead.
    let device = device(&DeviceOptions {
        watch: WatchOptions {
            readback: GpuReadbackSettings {
                max_rings: 1,
                ..GpuReadbackSettings::default()
            },
            ..WatchOptions::default()
        },
        ..DeviceOptions::default()
    });
    let texture = texture_holding(&device, [2, 2], TextureUsage::SHADER_READ, &[7; 16]);
    let held = device
        .create_readback_ring(1, 64)
        .unwrap_or_else(|error| panic!("the ring of the test: {error}"));
    let Err(refused) = texture_png(&device, texture, (0, 0), later()) else {
        panic!("an export of a texture without copy_source is refused");
    };
    assert_eq!(refused.0.code, crate::model::error::codes::USAGE_MISMATCH);
    let text = format!("{refused:?}");
    assert!(text.contains("copy_source"), "the use named: {text}");
    assert_eq!(device.release_readback_ring(&held), Ok(()));
}

#[test]
fn a_read_past_its_bound_is_refused_before_any_ring() {
    let device = device(&DeviceOptions::default());
    let texture = texture_holding(&device, [3, 2], TextureUsage::COPY_SOURCE, &[1; 24]);
    let whole = ReadPart::Whole { mip: 0, layer: 0 };
    let object = DeviceObject::Texture(texture);
    assert!(read_of(&device, object, whole, u64::MAX).is_ok());
    assert!(matches!(
        read_of(&device, object, whole, 1),
        Err(GpuError::OutOfBounds { .. })
    ));
    let outside = ReadPart::Region {
        mip: 0,
        layer: 0,
        corner: [2, 0],
        extent: [2, 1],
    };
    assert!(matches!(
        read_of(&device, object, outside, u64::MAX),
        Err(GpuError::OutOfBounds { .. })
    ));
}

#[test]
fn a_read_waits_for_every_queue() {
    let device = device(&DeviceOptions::default());
    let queues = device.queues();
    let (main, copy) = (
        queues.native(QueueRole::Main),
        queues.native(QueueRole::Copy),
    );
    assert_ne!(main, copy, "the reference has a queue of copies of its own");
    // A buffer written by a submission of the queue of copies, still in flight: the card holds
    // that queue.
    let buffer = buffer_with(&device, 64, BufferUsage::COPY_SOURCE);
    let reference = reference(&device);
    reference.hold_queue(copy, true);
    let header = PassHeader::on(1, QueueRole::Copy, PassRegion::without());
    let tape = copy_tape(&device, &header, |pass| {
        pass.fill_buffer(
            BufferRange {
                buffer: BufferRef::Buffer(buffer),
                offset: 0,
                bytes: 64,
            },
            0x0102_0304,
        );
    });
    let Ok(BackgroundSubmit::Submitted(written)) =
        device.submit_background(QueueRole::Copy, &[&tape], &[], None)
    else {
        panic!("the write is submitted");
    };
    assert!(!device.reached(written), "the queue of copies is held");
    // The copy of the read waits for the value of the queue of copies.
    let what = read_of(
        &device,
        DeviceObject::Buffer(buffer),
        ReadPart::Whole { mip: 0, layer: 0 },
        u64::MAX,
    )
    .unwrap_or_else(|error| panic!("what to read: {error}"));
    let read =
        read_tight(&device, what, later()).unwrap_or_else(|error| panic!("a read: {error:?}"));
    let mut waits = [NativeWait {
        queue: main,
        value: 0,
    }; QueueRole::COUNT];
    let count = reference.last_waits(main, &mut waits);
    assert_eq!(
        waits.get(..count),
        Some(
            &[NativeWait {
                queue: copy,
                value: written.value,
            }][..]
        ),
        "the copy of the read waits for the queue of copies"
    );
    // The reference runs a submission as it comes and orders no queue after another: it held
    // only the counter of the queue of copies, and the read had its bytes before that queue was
    // let go. The order is proved by the waits noted above, not by the bytes, which say only
    // that the copy read what the write wrote.
    assert_eq!(read.len(), 64);
    assert!(
        read.as_chunks::<4>()
            .0
            .iter()
            .all(|word| *word == 0x0102_0304_u32.to_le_bytes()),
        "the bytes written"
    );
    // The queue of copies let go and its value reached: a read after it waits for no queue.
    reference.hold_queue(copy, false);
    reference.simulate_progress(copy, written.value);
    assert!(device.reached(written));
    let what = read_of(
        &device,
        DeviceObject::Buffer(buffer),
        ReadPart::Whole { mip: 0, layer: 0 },
        u64::MAX,
    )
    .unwrap_or_else(|error| panic!("what to read: {error}"));
    read_tight(&device, what, later()).unwrap_or_else(|error| panic!("a read: {error:?}"));
    assert_eq!(
        reference.last_waits(main, &mut waits),
        0,
        "nothing in flight on another queue: the copy waits for none"
    );
}

/// `a_read_waits_for_its_fresh_ring` (`docs/design/gpu.md` amendment 27 line 7): a realization
/// that says the ring of a read not ready twice, as one that makes it resident at a service
/// point; the read waits for two service points, then reads whole. Fault seen failing: the wait
/// taken off, the copy skipped at its encoding, the read says `gpu.stale_handle`.
#[test]
fn a_read_waits_for_its_fresh_ring() {
    use crate::retire::tests::device_with_rings_unready;

    let (device, unready) = device_with_rings_unready(&DeviceOptions::default());
    let buffer = buffer_with(&device, 16, BufferUsage::COPY_DESTINATION);
    let what = read_of(
        &device,
        DeviceObject::Buffer(buffer),
        ReadPart::Whole { mip: 0, layer: 0 },
        u64::MAX,
    )
    .unwrap_or_else(|error| panic!("what to read: {error}"));
    unready.store(2, Ordering::SeqCst);
    // The host of the module, serving on its own thread while the read waits.
    let done = core::sync::atomic::AtomicBool::new(false);
    let read = std::thread::scope(|scope| {
        // The host stops serving as the guard falls, whatever way the test ends.
        let served = t3dd_base::test_support::Lift::releasing(&done);
        scope.spawn(|| {
            while !done.load(Ordering::SeqCst) {
                service_point(&device);
                std::thread::sleep(Duration::from_millis(1));
            }
        });
        let read = read_tight(&device, what, later());
        drop(served);
        read
    })
    .unwrap_or_else(|error| panic!("a read: {error:?}"));
    assert_eq!(read.len(), 16, "read whole");
    assert_eq!(unready.load(Ordering::SeqCst), 0, "asked twice, then ready");
}
