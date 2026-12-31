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

/// A texture of `extent` texels of `rgba8_unorm` made with `usage`, holding `texels`,
/// sent through a background region of `device` and copied off the image.
pub(crate) fn texture_holding(
    device: &GpuDevice,
    extent: [u32; 2],
    usage: TextureUsage,
    texels: &[u8],
) -> TextureId {
    let mut leased = lease(device);
    texture_sent(device, &mut leased, extent, usage, texels)
}

/// The lease of the background region of `device`, opened by a service point.
pub(crate) fn lease(device: &GpuDevice) -> BackgroundRegion<'_> {
    service_point(device);
    device
        .begin_background_region()
        .unwrap_or_else(|error| panic!("a lease: {error}"))
}

/// A texture of `extent` texels of `rgba8_unorm` made with `usage`, holding `texels`,
/// sent through the lease `leased` of `device` and copied off the image on the main queue.
pub(crate) fn texture_sent(
    device: &GpuDevice,
    leased: &mut BackgroundRegion<'_>,
    extent: [u32; 2],
    usage: TextureUsage,
    texels: &[u8],
) -> TextureId {
    let texture = texture_of(device, extent, usage.with(TextureUsage::COPY_DESTINATION));
    let header = PassHeader::main(1, leased.pass_region());
    let tape = copy_tape(device, &header, |pass| {
        pass.upload_texels(texels, texture, extent, TextureFormat::Rgba8Unorm)
            .unwrap_or_else(|error| panic!("an upload: {error}"));
    });
    let sent = device.submit_background(QueueRole::Main, &[&tape], &[], Some(leased));
    assert!(
        matches!(sent, Ok(BackgroundSubmit::Submitted(_))),
        "{sent:?}"
    );
    texture
}

/// A texture of `width` × `height` texels of `rgba8_unorm` made with `usage` on `device`.
pub(crate) fn texture_of(
    device: &GpuDevice,
    [width, height]: [u32; 2],
    usage: TextureUsage,
) -> TextureId {
    device
        .create_texture(
            &TextureDesc {
                width,
                height,
                usage,
                ..texture_desc(1)
            },
            None,
        )
        .unwrap_or_else(|error| panic!("a texture: {error}"))
}

/// The bytes the passes under `header` took from the upload ring of `device`, as of each call.
fn taken_of<'a>(device: &'a GpuDevice, header: &PassHeader) -> impl Fn() -> u64 + use<'a> {
    let region = header.region.index();
    move || {
        device
            .backend_ref()
            .upload_taken(region)
            .unwrap_or_else(|error| panic!("the bytes taken: {error}"))
    }
}

/// The whole of `object` on `device` (a buffer whole, or mip 0, layer 0 of a texture), read
/// back tight.
fn read_whole(device: &GpuDevice, object: DeviceObject) -> Vec<u8> {
    read_tight(device, whole_of(device, object), later())
        .unwrap_or_else(|error| panic!("a read: {error:?}"))
}

/// What a read of the whole of `object` on `device` takes (a buffer whole, or mip 0, layer 0
/// of a texture), under no bound.
fn whole_of(device: &GpuDevice, object: DeviceObject) -> ReadWhat {
    read_of(device, object, ReadPart::FIRST_LEVEL, u64::MAX)
        .unwrap_or_else(|error| panic!("what to read: {error}"))
}

/// The instant a read of the tests waits until: the deadline of a step of the tests of the
/// watcher, which the reference reaches at the end of each submission, and which stays under
/// `gpu.wait.max_ms`.
fn later() -> Instant {
    Instant::now() + crate::test_support::TEST_DEVICE_WAIT_LIMIT
}

/// The texels of the PNG `file`, an image of `extent` texels of red, green, blue and alpha of eight
/// bits.
fn texels_of(file: Vec<u8>, extent: (u32, u32)) -> Vec<u8> {
    let decoder = png::Decoder::new(std::io::Cursor::new(file));
    let mut reader = decoder
        .read_info()
        .unwrap_or_else(|error| panic!("a PNG file: {error}"));
    let info = reader.info();
    assert_eq!((info.width, info.height), extent);
    assert_eq!(info.color_type, png::ColorType::Rgba);
    assert_eq!(info.bit_depth, png::BitDepth::Eight);
    let mut read = vec![0; reader.output_buffer_size().unwrap_or(0)];
    let frame = reader
        .next_frame(&mut read)
        .unwrap_or_else(|error| panic!("its image: {error}"));
    read.truncate(frame.buffer_size());
    read
}

/// `a_half_float_image_is_exported_and_says_what_it_clamped` (G-R3.10): a texture of half floats
/// is written as the function of sRGB encodes its linear colour, its alpha linear; a texel past 1,
/// under 0 or not a number is bounded, counted once whatever its channels; an integer texture is
/// refused by its name. Faults seen failing: the function of sRGB left out, 0.5 written 128; the
/// channels bounded counted in place of the texels.
#[test]
fn a_half_float_image_is_exported_and_says_what_it_clamped() {
    use t3dd_math::half::to_half;

    /// Fixed (test): the texels, linear, and what the file holds of each: sRGB of 0.5 is 0.7354
    /// (IEC 61966-2-1), 188 of 255.
    const TEXELS: [([f32; 4], [u8; 4]); 4] = [
        ([0.0, 0.5, 1.0, 0.5], [0, 188, 255, 128]),
        ([4.0, 9.0, 0.5, 1.0], [255, 255, 188, 255]),
        ([-1.0, 0.0, 0.0, 1.0], [0, 0, 0, 255]),
        ([f32::NAN, 1.0, 1.0, 1.0], [0, 255, 255, 255]),
    ];
    let device = device(&DeviceOptions::default());
    let extent = [2, 2];
    let made = |format| {
        device
            .create_texture(
                &TextureDesc {
                    width: extent[0],
                    height: extent[1],
                    format,
                    usage: TextureUsage::COPY_SOURCE.with(TextureUsage::COPY_DESTINATION),
                    ..texture_desc(1)
                },
                None,
            )
            .unwrap_or_else(|error| panic!("a texture: {error}"))
    };
    let texture = made(TextureFormat::Rgba16Float);
    let halves: Vec<u8> = TEXELS
        .iter()
        .flat_map(|(linear, _)| linear)
        .flat_map(|channel| to_half(*channel).to_le_bytes())
        .collect();
    let mut leased = lease(&device);
    let tape = copy_tape(
        &device,
        &PassHeader::main(1, leased.pass_region()),
        |pass| {
            pass.upload_texels(&halves, texture, extent, TextureFormat::Rgba16Float)
                .unwrap_or_else(|error| panic!("an upload: {error}"));
        },
    );
    let sent = device.submit_background(QueueRole::Main, &[&tape], &[], Some(&mut leased));
    assert!(
        matches!(sent, Ok(BackgroundSubmit::Submitted(_))),
        "{sent:?}"
    );
    let (file, size, clamped) = texture_png(&device, texture, ReadPart::FIRST_LEVEL, later())
        .unwrap_or_else(|error| panic!("an export: {error:?}"));
    assert_eq!((size, clamped), (extent, 3), "one texel of four kept whole");
    let expected: Vec<u8> = TEXELS.iter().flat_map(|(_, held)| *held).collect();
    assert_eq!(texels_of(file, (2, 2)), expected);
    // Every bit of an integer: no PNG file of eight bits holds it.
    let integers = made(TextureFormat::R32Uint);
    let refused = texture_png(&device, integers, ReadPart::FIRST_LEVEL, later())
        .err()
        .map(|error| error.0.code);
    assert_eq!(
        refused,
        Some(crate::model::error::codes::INVALID_DESCRIPTION)
    );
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
    let (file, extent, clamped) = texture_png(&device, texture, ReadPart::FIRST_LEVEL, later())
        .unwrap_or_else(|error| panic!("an export: {error:?}"));
    assert_eq!((extent, clamped), ([3, 2], 0));
    let read = texels_of(file, (3, 2));
    assert_eq!(read[..12], pattern[..12], "the first row");
    assert_eq!(read[12..], pattern[12..], "the second row, right after it");
}

/// A region alone is written, its rows tight: the image a view shows, without the margin of its
/// texture; a region past the texture is refused by its name. Fault to see failing: the region of
/// the arguments left out, the whole level asked.
#[test]
fn a_region_of_a_texture_is_exported_alone() {
    let device = device(&DeviceOptions::default());
    let pattern: Vec<u8> = (1..=24).collect();
    let texture = texture_holding(&device, [3, 2], TextureUsage::COPY_SOURCE, &pattern);
    let region = |extent| ReadPart::Region {
        mip: 0,
        layer: 0,
        corner: [0, 0],
        extent,
    };
    let asked = set::TextureExportArgs {
        region: Some(set::ExportRegion {
            width: 2,
            height: 2,
            ..set::ExportRegion::default()
        }),
        ..set::TextureExportArgs::default()
    };
    assert_eq!(set::export_part(&asked), region([2, 2]));
    assert_eq!(
        set::export_part(&set::TextureExportArgs::default()),
        ReadPart::FIRST_LEVEL
    );
    let (file, extent, _) = texture_png(&device, texture, region([2, 2]), later())
        .unwrap_or_else(|error| panic!("an export: {error:?}"));
    assert_eq!(extent, [2, 2]);
    let kept = [&pattern[..8], &pattern[12..20]].concat();
    assert_eq!(texels_of(file, (2, 2)), kept, "the third column left out");
    let refused = texture_png(&device, texture, region([4, 2]), later())
        .err()
        .map(|error| error.0.code);
    assert_eq!(refused, Some(crate::model::error::codes::OUT_OF_BOUNDS));
}

/// `a_texture_read_sizes_its_case_on_the_step_of_the_rows`: under a profile whose rows step past
/// the slices of the upload ring (that of WebGPU, its slices on the step of a copy to a texture as
/// every realization's), the case of the ring of a read holds the rows at the step the recording
/// aligns them on, and the read of a texture passes. Fault seen failing: the case sized on
/// `upload_align` alone, the recording refuses `a read back past the bytes of a case`.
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
    let texture = texture_of(&device, [3, 2], TextureUsage::COPY_SOURCE);
    let read = read_whole(&device, DeviceObject::Texture(texture));
    assert_eq!(read.len(), 3 * 2 * 4, "its rows read tight");
}

/// `PassRecorder::upload_texels`: under a profile whose rows of a copy step on 256 bytes (that of
/// WebGPU, and of Direct3D 12 without unrestricted pitches), the packed rows are set apart on that
/// step in the ring, and the texture holds them as given. Fault seen failing: the rows sent packed,
/// the copy skipped off the pitch.
#[test]
fn texels_sent_follow_the_step_of_the_rows() {
    use crate::retire::tests::{STEPPED_ROWS_TEXEL_STEPS, device_with_uploads_on_texel_steps};

    let device =
        device_with_uploads_on_texel_steps(STEPPED_ROWS_TEXEL_STEPS, &DeviceOptions::default());
    // Rows of twelve bytes, short of the step of the rows.
    let pattern: Vec<u8> = (1..=24).collect();
    let texture = texture_holding(&device, [3, 2], TextureUsage::COPY_SOURCE, &pattern);
    let read = read_whole(&device, DeviceObject::Texture(texture));
    assert_eq!(read, pattern, "the rows sent apart, read back as given");
}

/// `PassRecorder::upload_texels`: texels short of their extent, past it, or an extent of no width
/// or no height, are refused by `gpu.out_of_bounds` before anything is taken from the ring; the
/// bytes the extent asks (`GpuDevice::texels_upload_bytes`) are those an upload of the right length
/// takes.
#[test]
fn texels_refused_take_nothing_from_the_ring() {
    let device = device(&DeviceOptions::default());
    let leased = lease(&device);
    let texture = texture_of(&device, [3, 2], TextureUsage::COPY_DESTINATION);
    let header = PassHeader::main(1, leased.pass_region());
    let taken = taken_of(&device, &header);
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

/// `PassRecorder::upload_texels`: texels sent in a render pass are refused by `gpu.usage_mismatch`
/// before anything is taken from the ring, as any copy a render pass does not hold.
#[test]
fn texels_in_a_render_pass_are_refused_by_usage() {
    use crate::tape::format::{ColorAttachment, LoadAction, RenderPassDesc, StoreAction};

    let device = device(&DeviceOptions::default());
    let leased = lease(&device);
    let texture = texture_of(
        &device,
        [3, 2],
        TextureUsage::RENDER_TARGET.with(TextureUsage::COPY_DESTINATION),
    );
    let header = PassHeader::main(1, leased.pass_region());
    let taken = taken_of(&device, &header);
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
    let Err(refused) = texture_png(&device, texture, ReadPart::FIRST_LEVEL, later()) else {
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
    let whole = ReadPart::FIRST_LEVEL;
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
    let read = read_whole(&device, DeviceObject::Buffer(buffer));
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
    read_whole(&device, DeviceObject::Buffer(buffer));
    assert_eq!(
        reference.last_waits(main, &mut waits),
        0,
        "nothing in flight on another queue: the copy waits for none"
    );
}

/// `a_read_waits_for_its_fresh_ring`: a realization that says the ring of a read not ready twice,
/// as one that makes it resident at a service point; the read waits for two service points, then
/// reads whole. Fault seen failing: the wait taken off, the copy skipped at its encoding, the read
/// says `gpu.stale_handle`.
#[test]
fn a_read_waits_for_its_fresh_ring() {
    use crate::retire::tests::device_with_rings_unready;

    let (device, unready) = device_with_rings_unready(&DeviceOptions::default());
    let buffer = buffer_with(&device, 16, BufferUsage::COPY_DESTINATION);
    let what = whole_of(&device, DeviceObject::Buffer(buffer));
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

/// An image made smaller holds the mean of each square, the last ones cut at the edges, under
/// the side asked; one that holds already comes back as it is. Faults this test is made to see: a
/// square read past the end of its row, a side longer than asked, a mean of the whole square at a
/// cut edge.
#[test]
fn an_image_made_smaller_is_the_mean_of_its_squares() {
    let texel = |value: u8| [value, value, value, 255];
    let rows: Vec<u8> = [0, 10, 20, 30, 40, 40, 40, 50, 100]
        .into_iter()
        .flat_map(texel)
        .collect();
    assert_eq!(step_to([3, 3], 2), 2);
    let (small, extent) = reduced(rows.clone(), [3, 3], 2);
    assert_eq!(extent, [2, 2]);
    assert_eq!(small, [20, 30, 45, 100].map(texel).concat());
    assert_eq!(step_to([3, 3], 3), 1);
    assert_eq!(reduced(rows.clone(), [3, 3], 1), (rows, [3, 3]));
}

/// The image of a surface past the bytes one read takes is read whole all the same, by bands, and
/// made smaller as if it came at once; the copy it is read from is given back. The bytes of one read
/// too few for the rows of one row of the result: refused by its code. Faults seen failing: the
/// image refused past the bound, as a texture is; each band read from the top of the image; a band
/// that cuts a square.
#[test]
fn an_image_past_the_bytes_of_a_read_comes_by_bands() {
    let device = device(&DeviceOptions::default());
    let extent = [3, 7];
    let texels: Vec<u8> = (0..3 * 7 * 4).collect();
    let texture = texture_holding(&device, extent, TextureUsage::COPY_SOURCE, &texels);
    let read = |side_most| {
        image_rgba(&device, texture, ReadPart::FIRST_LEVEL, side_most, later())
            .map_err(|error| error.0.code)
    };
    let whole = read(u32::MAX);
    assert_eq!(whole, Ok((texels, extent, 0)));
    let small = read(4);
    assert_eq!(small.as_ref().map(|(_, extent, _)| *extent), Ok([2, 4]));
    let live = device.objects.textures.held_count();
    // Three rows a read: bands of three rows, then of two under a step of two.
    device.watch.set_read_max_bytes(3 * device.read_row_step());
    let past = texture_rgba(&device, texture, ReadPart::FIRST_LEVEL, later());
    assert_eq!(
        past.map_err(|error| error.0.code),
        Err(crate::model::error::codes::OUT_OF_BOUNDS),
        "a texture past the bound stays refused"
    );
    assert_eq!(read(u32::MAX), whole, "the same texels, by bands");
    assert_eq!(read(4), small, "the same image made smaller, by bands");
    service_point(&device);
    assert_eq!(
        device.objects.textures.held_count(),
        live,
        "the copies given back"
    );
    // An image gone before the encoding of its copy, which the card then skips: refused, its bands
    // never read from a texture nothing wrote.
    let format = TextureFormat::Rgba8Unorm;
    let gone = texture_holding(&device, extent, TextureUsage::COPY_SOURCE, &[7; 3 * 7 * 4]);
    let from = TextureRegion::corner(gone);
    let copy = ImageCopy::of(&device, from, extent, format, later())
        .unwrap_or_else(|error| panic!("a copy: {}", error.0.code));
    assert!(device.destroy(DeviceObject::Texture(gone)).is_ok());
    assert!(copy.fill(from, extent, format, later()).is_err());
    drop(copy);
    // A square of seven rows holds in no read of three.
    assert_eq!(
        read(1).err(),
        Some(crate::model::error::codes::OUT_OF_BOUNDS)
    );
}
