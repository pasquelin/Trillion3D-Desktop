use core::time::Duration;
use std::time::Instant;

use super::*;
use crate::backend::DeviceOptions;
use crate::memory::kinds::TextureDesc;
use crate::memory::upload_ring::BackgroundRegion;
use crate::retire::tests::{device, texture_desc};
use crate::settings::watch::{GpuReadbackSettings, WatchOptions};
use crate::submit::tests::service_point;
use crate::tape::format::{BufferTexels, TextureCopy};

/// Fixed (structure): how long a read of the tests may wait; the reference reaches its values
/// at the end of each submission.
const TEST_WAIT: Duration = Duration::from_secs(5);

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
    let header = PassHeader {
        pass: 1,
        queue: QueueRole::Main,
        region: leased.pass_region(),
        accesses: &[],
    };
    let mut pass = device
        .begin_copy(&header)
        .unwrap_or_else(|error| panic!("a pass: {error}"));
    let range = pass
        .upload(texels.len(), &mut |bytes| {
            assert!(bytes.write(0, texels).is_ok());
        })
        .unwrap_or_else(|error| panic!("an upload: {error}"));
    pass.copy_texture(&TextureCopy::BufferToTexture {
        from: BufferTexels {
            range,
            row_bytes: width * 4,
        },
        to: TextureRegion {
            texture,
            mip: 0,
            layer: 0,
            x: 0,
            y: 0,
        },
        extent: [width, height],
    });
    let tape = pass
        .finish()
        .unwrap_or_else(|error| panic!("a tape: {error}"));
    let sent = device.submit_background(QueueRole::Main, &[&tape], &[], Some(leased));
    assert!(
        matches!(sent, Ok(BackgroundSubmit::Submitted(_))),
        "{sent:?}"
    );
    texture
}

/// The instant a read of the tests waits until.
fn later() -> Instant {
    Instant::now() + TEST_WAIT
}

#[test]
fn a_texture_export_writes_its_rows_tight() {
    let device = device(&DeviceOptions::default());
    // A pattern of 3 × 2 texels of four bytes: rows of twelve bytes, fewer than the step of a
    // copy, so that a case holds them apart.
    let pattern: Vec<u8> = (1..=24).collect();
    let texture = texture_holding(&device, [3, 2], TextureUsage::COPY_SOURCE, &pattern);
    let align = u64::from(device.capabilities().profile().limits.upload_align_bytes);
    assert!(align > 12, "the rows of the case are apart: {align}");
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

#[test]
fn a_read_without_copy_source_is_refused_by_name() {
    // One place of ring, held: a read that made a ring would be refused for the table instead.
    let device = device(&DeviceOptions {
        watch: WatchOptions {
            readback: GpuReadbackSettings { max_rings: 1 },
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
