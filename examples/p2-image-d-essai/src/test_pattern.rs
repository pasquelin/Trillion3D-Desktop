//! The test pattern of the engine, written once (DEC-265): its texels, the part a render pass
//! clears, and its drawing on a device by one submission off the image. The example
//! `p2-image-d-essai` writes it to a file or shows it in a window; `p2-fenetre` gives it to the
//! outputs of its windows (`docs/design/presentation.md` amendment 25 line 5).

use t3dd_alloc::declare_account;
use t3dd_gpu::{
    AccessMask, BackgroundSubmit, BufferTexels, ColorAttachment, DeviceObject, GpuDevice, GpuError,
    LoadAction, MemoryKind, PassHeader, PassRegion, QueueRole, RenderPassDesc, StageMask,
    StoreAction, SyncCut, TextureCopy, TextureDesc, TextureFormat, TextureId, TextureRegion,
    TextureUsage,
};

/// What drawing the test pattern gives back: a failure is said by its message.
pub type Outcome<T = ()> = Result<T, Box<dyn std::error::Error>>;

/// Fixed (format): the bytes of a texel of `rgba8_unorm`.
pub const TEXEL_BYTES: u32 = 4;
/// Fixed (format): the colour the cleared part of the test pattern takes, linear.
const CLEAR_COLOUR: [f32; 4] = [0.0, 0.0, 0.0, 1.0];
/// Fixed (format): the side of a cell of the checker of the blue channel, in texels.
const CHECKER_CELL: u32 = 8;
/// Fixed (structure): the cleared part is the middle of the image, a half of each side.
const CLEARED_SHARE: u32 = 2;
/// Fixed (math): the margins around a part centred on a side, one on each end.
const CENTRED_MARGINS: u32 = 2;
/// Fixed (structure): the colours the checker of the blue channel alternates.
const CHECKER_COLOURS: u32 = 2;
/// Fixed (format): the place of the red in a texel of `rgba8_unorm`, the first.
const RED_AT: usize = 0;
/// Fixed (format): the place of the blue in a texel of `rgba8_unorm`, which `bgra8_unorm` swaps
/// with the red.
const BLUE_AT: usize = 2;
/// Fixed (format): the place of the green in a texel of `rgba8_unorm` and `bgra8_unorm`.
const GREEN_AT: usize = 1;
/// Fixed (format): the place of the alpha in a texel of `rgba8_unorm` and `bgra8_unorm`, the last.
const ALPHA_AT: usize = 3;
/// Fixed (structure): the sides of an image, its width then its height.
const SIDES: usize = 2;
/// The width and the height of an image, in texels.
pub type Extent = [u32; SIDES];

/// A place in an image, in texels from its top left corner: a type of its own, so that a size
/// never passes for a place.
#[derive(Clone, Copy)]
pub struct Corner {
    /// Texels from the left side.
    pub x: u32,
    /// Texels from the top side.
    pub y: u32,
}
/// Fixed (structure): the number of the pass that sends the test pattern into the image, the
/// first of the passes of the example.
const UPLOAD_PASS: u32 = 1;
/// Fixed (structure): the number of the pass that clears a part, after the upload.
const CLEAR_PASS: u32 = 2;
/// Fixed (structure): the number of the pass that copies the cleared part into the image, the
/// last.
const COPY_PASS: u32 = 3;

/// Fixed (structure): a copy that reads what a render pass wrote waits for its colour output.
const CLEARED_THEN_COPIED: SyncCut = SyncCut::Stages {
    before: StageMask::COLOR_OUTPUT,
    after: StageMask::COPY,
    before_access: AccessMask::COLOR_WRITE,
    after_access: AccessMask::COPY_READ,
};

/// Fixed (structure): a copy that writes where a copy wrote waits for it.
const COPIED_THEN_COPIED: SyncCut = SyncCut::Stages {
    before: StageMask::COPY,
    after: StageMask::COPY,
    before_access: AccessMask::COPY_WRITE,
    after_access: AccessMask::COPY_WRITE,
};

/// What a drawing of the test pattern made: the image it draws; the cleared part the copy reads,
/// to give back once the card reached the submission; and the submission, done or queued behind
/// a held token.
#[derive(Debug)]
pub struct PatternSubmitted {
    /// The texture the test pattern is drawn into.
    pub image: TextureId,
    /// The cleared part, read by the copy into the image.
    pub cleared: TextureId,
    /// The submission.
    pub submitted: BackgroundSubmit,
}

/// Whether a test pattern of `[width, height]` fits a texture whose sides are at most `side`
/// and a background region of `region` bytes, checked before it is made.
pub fn size_fits([width, height]: Extent, side: u32, region: u64) -> Result<(), String> {
    if width > side || height > side {
        return Err(format!(
            "a test pattern of {width}x{height} passes the largest side of a texture of the device, {side}"
        ));
    }
    let bytes = u64::from(width)
        .checked_mul(u64::from(height))
        .and_then(|texels| texels.checked_mul(u64::from(TEXEL_BYTES)));
    if bytes.is_none_or(|bytes| bytes > region) {
        return Err(format!(
            "a test pattern of {width}x{height} passes what a background region of the upload ring holds, \
             {region} bytes (gpu.upload.bytes_per_image)"
        ));
    }
    Ok(())
}

/// The texels of the test pattern of `size` in `format`: `bgra8_unorm` has the red and the blue
/// of `rgba8_unorm` in each other's place.
/// Written in one pass, the buffer of its whole size made once.
pub fn test_pattern_in([width, height]: Extent, format: TextureFormat) -> Vec<u8> {
    let (red_at, blue_at) = if format == TextureFormat::Bgra8Unorm {
        (BLUE_AT, RED_AT)
    } else {
        (RED_AT, BLUE_AT)
    };
    let ramp = |at: u32, side: u32| {
        let last = u64::from(side.saturating_sub(1).max(1));
        u8::try_from(u64::from(at) * u64::from(u8::MAX) / last).unwrap_or(u8::MAX)
    };
    let texels = usize::try_from(u64::from(width) * u64::from(height)).unwrap_or(0);
    let mut bytes = vec![0; texels.saturating_mul(TEXEL_BYTES as usize)];
    let (whole, _) = bytes.as_chunks_mut::<{ TEXEL_BYTES as usize }>();
    let places = (0..height).flat_map(|y| (0..width).map(move |x| (x, y)));
    for (texel, (x, y)) in whole.iter_mut().zip(places) {
        let checker = ((x / CHECKER_CELL) + (y / CHECKER_CELL)).is_multiple_of(CHECKER_COLOURS);
        texel[red_at] = ramp(x, width);
        texel[GREEN_AT] = ramp(y, height);
        texel[blue_at] = if checker { u8::MAX } else { 0 };
        texel[ALPHA_AT] = u8::MAX;
    }
    bytes
}

/// The part of an image of `[width, height]` the render pass clears: its corner and its size.
pub fn cleared_part([width, height]: Extent) -> (Corner, Extent) {
    let size = [
        (width / CLEARED_SHARE).max(1),
        (height / CLEARED_SHARE).max(1),
    ];
    let corner = Corner {
        x: (width - size[0]) / CENTRED_MARGINS,
        y: (height - size[1]) / CENTRED_MARGINS,
    };
    (corner, size)
}

/// The textures a drawing made so far, given back to their device when the drawing stops on a
/// refusal before it gives them: a refused submission leaves them read by nothing.
struct Made<'d> {
    device: &'d GpuDevice,
    /// The image, once made.
    image: Option<TextureId>,
    /// Its cleared part, once made.
    cleared: Option<TextureId>,
}

impl Drop for Made<'_> {
    fn drop(&mut self) {
        for texture in [self.image.take(), self.cleared.take()]
            .into_iter()
            .flatten()
        {
            // Refused (the queue of retirements full), it stays until the device closes.
            let _ = self.device.destroy(DeviceObject::Texture(texture));
        }
    }
}

/// The test pattern `pattern` of `size` in `format` drawn on `device`: a lease of a background
/// region, then two textures of `format`, the pattern sent and copied into the first, the second
/// cleared in a render pass and copied into the middle of the first; submitted off the image on
/// the main queue with the lease, never waited for. `None` when every background region is busy,
/// nothing made.
///
/// # Errors
///
/// What the device refused: an account or a name it could not take, a texture, a pass or the
/// submission; the textures it made are given back first.
pub fn submit_test_pattern(
    device: &GpuDevice,
    pattern: &[u8],
    (size, format): (Extent, TextureFormat),
) -> Outcome<Option<PatternSubmitted>> {
    let mut leased = match device.begin_background_region() {
        Ok(leased) => leased,
        Err(GpuError::UploadRegionBusy { .. }) => return Ok(None),
        Err(error) => return Err(error.into()),
    };
    let (corner, part) = cleared_part(size);
    let account = declare_account("example.test_pattern")?;
    let name = t3dd_collections::intern("test_pattern")?;
    let described = |[width, height]: Extent, usage| TextureDesc {
        width,
        height,
        mips: 1,
        layers: 1,
        samples: 1,
        format,
        usage,
        kind: MemoryKind::Device,
        account,
        name,
    };
    // Every refusal from here on gives the textures made back, before it is said.
    let mut made = Made {
        device,
        image: None,
        cleared: None,
    };
    let image = device.create_texture(
        &described(
            size,
            TextureUsage::COPY_SOURCE.with(TextureUsage::COPY_DESTINATION),
        ),
        None,
    )?;
    made.image = Some(image);
    let cleared = device.create_texture(
        &described(
            part,
            TextureUsage::RENDER_TARGET.with(TextureUsage::COPY_SOURCE),
        ),
        None,
    )?;
    made.cleared = Some(cleared);
    // The test pattern sent and copied into the image.
    let mut sent = device.begin_copy(&PassHeader {
        pass: UPLOAD_PASS,
        queue: QueueRole::Main,
        region: leased.pass_region(),
        accesses: &[],
    })?;
    let range = sent.upload(pattern.len(), &mut |bytes| {
        // The slice is as long as asked: written whole.
        let _ = bytes.write(0, pattern);
    })?;
    sent.copy_texture(&TextureCopy::BufferToTexture {
        from: BufferTexels {
            range,
            row_bytes: size[0]
                .checked_mul(TEXEL_BYTES)
                .ok_or("a row of the test pattern passes four gigabytes")?,
        },
        to: TextureRegion::corner(image),
        extent: size,
    });
    let sent = sent.finish()?;
    // A part cleared, then copied into the middle of the image.
    let colors = [ColorAttachment {
        target: TextureRegion::corner(cleared),
        load: LoadAction::Clear(CLEAR_COLOUR),
        store: StoreAction::Store,
    }];
    let clear = device
        .begin_render(
            &RenderPassDesc {
                colors: &colors,
                depth: None,
                resumes: false,
                suspends: false,
            },
            &PassHeader {
                pass: CLEAR_PASS,
                queue: QueueRole::Main,
                region: PassRegion::without(),
                accesses: &[],
            },
        )?
        .finish()?;
    let mut copied = device.begin_copy(&PassHeader {
        pass: COPY_PASS,
        queue: QueueRole::Main,
        region: PassRegion::without(),
        accesses: &[],
    })?;
    // The copy waits for the clear of the part and for the copy of the pattern into the image,
    // which it writes over: a backend that runs passes side by side (Metal) orders them so.
    copied.cuts(&[CLEARED_THEN_COPIED, COPIED_THEN_COPIED]);
    copied.copy_texture(&TextureCopy::TextureToTexture {
        from: TextureRegion::corner(cleared),
        to: TextureRegion {
            x: corner.x,
            y: corner.y,
            ..TextureRegion::corner(image)
        },
        extent: part,
    });
    let copied = copied.finish()?;
    let submitted = device.submit_background(
        QueueRole::Main,
        &[&sent, &clear, &copied],
        &[],
        Some(&mut leased),
    )?;
    // Submitted: they go to the caller, who gives them back once the card is past them.
    (made.image, made.cleared) = (None, None);
    Ok(Some(PatternSubmitted {
        image,
        cleared,
        submitted,
    }))
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Fixed (structure): a test pattern small enough to run fast, its two sides apart, and of
    /// more than one cell of the checker each.
    const SIZE: [u32; 2] = [48, 32];

    #[test]
    fn a_size_the_device_cannot_take_is_refused_before_the_pattern() {
        // A pattern of 4 × 4 texels takes 64 bytes.
        assert_eq!(size_fits([4, 4], 4, 64), Ok(()));
        assert!(size_fits([5, 1], 4, 64).is_err(), "a side past the texture");
        assert!(size_fits([4, 4], 4, 63).is_err(), "past the region");
        // Past what 64 bits count: refused, never wrapped.
        assert!(size_fits([u32::MAX, u32::MAX], u32::MAX, u64::MAX).is_err());
    }

    /// The test pattern in `bgra8_unorm` has its red and its blue in each other's place, and is the
    /// same in `rgba8_unorm`. Fault posed: no swap, seen failing.
    #[test]
    fn the_pattern_follows_its_format() {
        let rgba = test_pattern_in(SIZE, TextureFormat::Rgba8Unorm);
        let bgra = test_pattern_in(SIZE, TextureFormat::Bgra8Unorm);
        let (texels, _) = rgba.as_chunks::<4>();
        let (swapped, _) = bgra.as_chunks::<4>();
        for (&[red, green, blue, alpha], to) in texels.iter().zip(swapped) {
            assert_eq!(&[blue, green, red, alpha], to);
        }
    }
}
