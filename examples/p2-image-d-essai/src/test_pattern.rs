//! The test pattern of the engine, written once (DEC-265): its texels, the part a render pass
//! clears, its drawing on a device by one submission off the image, and the settings of a
//! drawing. The example `p2-image-d-essai` writes it to a file or shows it in a window;
//! `p2-fenetre` gives it to the outputs of its windows (`docs/design/presentation.md`
//! amendment 25 line 5, `docs/design/gpu.md` amendment 59).

use t3dd_alloc::declare_account;
use t3dd_base::{HostKind, HostSet, ModuleName};
use t3dd_gpu::{
    AccessMask, BackgroundSubmit, ColorAttachment, DeviceObject, GpuDevice, GpuError, LoadAction,
    PassHeader, PassRegion, QueueRole, RenderPassDesc, StageMask, StoreAction, SyncCut,
    TextureCopy, TextureDesc, TextureFormat, TextureId, TextureRegion, TextureUsage,
};
use t3dd_module::{InitialState, LoadFingerprint, ModuleDefinition, PresentModule};
use t3dd_reflect::Reflect;
use t3dd_settings::Settings;

/// Fixed (structure): the load fingerprint of a module of the lists of the examples, written by
/// hand until the generated list of a game takes the module of its own crate (lot
/// `projet-module-du-jeu`).
const NO_FINGERPRINT: LoadFingerprint = LoadFingerprint {
    toolchain: [0; t3dd_module::FINGERPRINT_PART_BYTES],
    build_options: [0; t3dd_module::FINGERPRINT_PART_BYTES],
    api_catalog: [0; t3dd_module::FINGERPRINT_PART_BYTES],
};

/// Fixed (structure): on at the launch, in development and shipped alike.
const ALWAYS_ON: InitialState = InitialState {
    development: true,
    shipped: true,
};

/// The entry of `module` in the lists of the examples, named `name`, requiring `requires`, on
/// the hosts `hosts`: no other domain of commands, no fact needed, switched without the scope
/// `admin`, on at the launch (`ALWAYS_ON`), never reloaded, its fingerprint empty
/// (`NO_FINGERPRINT`). Only what changes between the entries is given.
#[must_use]
pub const fn example_module(
    name: ModuleName,
    requires: &'static [&'static str],
    hosts: HostSet,
    module: &'static dyn ModuleDefinition,
) -> PresentModule {
    PresentModule {
        name,
        extra_domains: &[],
        requires,
        hosts,
        switch_needs_admin: false,
        needs: &[],
        initial_state: ALWAYS_ON,
        module,
        reloadable: false,
        fingerprint: NO_FINGERPRINT,
    }
}

/// The module `gpu` in the lists of the examples of the test pattern, never reloaded.
pub static GPU: PresentModule = example_module(
    t3dd_gpu::MODULE_NAME,
    &[],
    HostSet::of(&[HostKind::Game, HostKind::Editor, HostKind::Tool]),
    &t3dd_gpu_module::MODULE,
);

/// What drawing the test pattern gives back: a failure is said by its message.
pub type Outcome<T = ()> = Result<T, Box<dyn std::error::Error>>;

/// Fixed (format): the account the textures of the test pattern are counted under.
pub const PATTERN_ACCOUNT: &str = "example.test_pattern";
/// Fixed (format): the name of the textures of the test pattern.
const PATTERN_NAME: &str = "test_pattern";

/// The settings `test_pattern.*` of a drawing of the test pattern, declared once: the module of
/// `p2-fenetre` declares them, and `p2-image-d-essai` takes their defaults for its options.
#[derive(Clone, Debug, PartialEq, Settings, Reflect)]
#[reflect(name = "test_pattern.settings", version = 1, default)]
#[settings(domain = "test_pattern", group = none)]
pub struct TestPatternSettings {
    /// The width of the test pattern drawn without a window.
    #[reflect(range(1..=16_384), unit = "px")]
    #[setting(default = 256, machine = none,
              origin = "reasoning: a test pattern small enough to read at a glance, of more than one cell of its checker a side",
              sources = "project, platform, user, session", writer = author,
              takes_effect = reload(module, reason = "the test pattern is drawn once the module starts"))]
    pub headless_width: u32,

    /// The height of the test pattern drawn without a window.
    #[reflect(range(1..=16_384), unit = "px")]
    #[setting(default = 256, machine = none,
              origin = "reasoning: a test pattern small enough to read at a glance, of more than one cell of its checker a side",
              sources = "project, platform, user, session", writer = author,
              takes_effect = reload(module, reason = "the test pattern is drawn once the module starts"))]
    pub headless_height: u32,

    /// The longest wait of the thread of drawing: for the card to reach a test pattern, for its
    /// submission to leave, or for a test pattern to be read no more at the end of the thread;
    /// its longest sleep, the longest gap between two tries of a drawing that fails, and the gap
    /// between two looks of the module for `present` while it is absent.
    #[reflect(range(1..=60_000), unit = "ms")]
    #[setting(default = 5_000, machine = none,
              origin = "reasoning: the bound of each wait of a drawing, under the default of gpu.wait.max_ms",
              sources = "project, platform, user, session", writer = author,
              takes_effect = reload(module, reason = "the thread of drawing reads it when it starts"))]
    pub wait_ms: u32,

    /// The slice of a wait of the thread of drawing, between two looks at a stop asked, at a
    /// submission queued behind a held token, or at background regions all busy; the first gap
    /// before a drawing that failed is tried again, and between two looks at a test pattern to
    /// give back.
    #[reflect(range(1..=1_000), unit = "ms")]
    #[setting(default = 1, machine = none,
              origin = "reasoning: a millisecond, never a spin of a core",
              sources = "project, platform, user, session", writer = author,
              takes_effect = reload(module, reason = "the thread of drawing reads it when it starts"))]
    pub look_pause_ms: u32,
}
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
/// The bytes of a texel of the formats the test pattern is written in, `rgba8_unorm` and
/// `bgra8_unorm`, read from the format, as the length the texels are walked by.
const RGBA8_TEXEL: usize = TextureFormat::Rgba8Unorm.texel_bytes() as usize;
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

/// Whether a test pattern of `size` in `format` fits a texture of `device` and a background
/// region of its upload ring, checked before it is made: a pattern past either would be made,
/// then refused.
///
/// # Errors
///
/// What it passes, said.
pub fn size_fits_device(
    device: &GpuDevice,
    size: Extent,
    format: TextureFormat,
) -> Result<(), String> {
    size_fits(
        size,
        device.capabilities().profile().limits.max_texture_2d_side,
        device.texels_upload_bytes(size, format),
        device.upload_ring().region_bytes(),
    )
}

/// Whether a test pattern of `[width, height]`, of one texel a side at least, fits a texture
/// whose sides are at most `side`, and its upload, `sent` bytes in the ring with each row on the
/// step of the rows of a copy (`GpuDevice::texels_upload_bytes`, `None` past what it counts), a
/// background region of `region` bytes.
fn size_fits(
    [width, height]: Extent,
    side: u32,
    sent: Option<u64>,
    region: u64,
) -> Result<(), String> {
    if width == 0 || height == 0 {
        return Err(format!(
            "a test pattern of {width}x{height} is empty: each side takes one texel at least"
        ));
    }
    if width > side || height > side {
        return Err(format!(
            "a test pattern of {width}x{height} passes the largest side of a texture of the device, {side}"
        ));
    }
    if sent.is_none_or(|bytes| bytes > region) {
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
    let mut bytes = vec![0; texels.saturating_mul(RGBA8_TEXEL)];
    let (whole, _) = bytes.as_chunks_mut::<RGBA8_TEXEL>();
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
    let account = declare_account(PATTERN_ACCOUNT)?;
    let name = t3dd_collections::intern(PATTERN_NAME)?;
    let described =
        |extent: Extent, usage| TextureDesc::one_level(extent, format, usage, account, name);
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
    sent.upload_texels(pattern, image, size, format)?;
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
    use t3dd_gpu::conformance::{open_reference, service_point};
    use t3dd_gpu::{MemoryGroup, MemoryGrouping};

    /// Fixed (structure): a test pattern small enough to run fast, its two sides apart, and of
    /// more than one cell of the checker each.
    const SIZE: [u32; 2] = [48, 32];

    #[test]
    fn a_size_the_device_cannot_take_is_refused_before_the_pattern() {
        // A pattern of 4 × 4 texels whose upload takes 64 bytes.
        assert_eq!(size_fits([4, 4], 4, Some(64), 64), Ok(()));
        assert!(
            size_fits([5, 1], 4, Some(20), 64).is_err(),
            "a side past the texture"
        );
        assert!(
            size_fits([4, 4], 4, Some(64), 63).is_err(),
            "past the region"
        );
        // Past what the upload counts: refused, never wrapped.
        assert!(size_fits([u32::MAX, u32::MAX], u32::MAX, None, u64::MAX).is_err());
        // Empty, said so before the region, whose count is missing for it.
        for empty in [[0, 4], [4, 0]] {
            assert!(
                size_fits(empty, 4, None, 64).is_err_and(|said| said.contains("is empty")),
                "an empty test pattern said empty"
            );
        }
    }

    /// The test pattern in `bgra8_unorm` has its red and its blue in each other's place, and is the
    /// same in `rgba8_unorm`. Fault posed: no swap, seen failing.
    #[test]
    fn the_pattern_follows_its_format() {
        let rgba = test_pattern_in(SIZE, TextureFormat::Rgba8Unorm);
        let bgra = test_pattern_in(SIZE, TextureFormat::Bgra8Unorm);
        let (texels, _) = rgba.as_chunks::<RGBA8_TEXEL>();
        let (swapped, _) = bgra.as_chunks::<RGBA8_TEXEL>();
        for (&[red, green, blue, alpha], to) in texels.iter().zip(swapped) {
            assert_eq!(&[blue, green, red, alpha], to);
        }
    }

    /// The bytes the textures of the test pattern hold on `device`.
    fn pattern_bytes(device: &GpuDevice) -> u64 {
        let Ok(account) = declare_account(PATTERN_ACCOUNT) else {
            return u64::MAX;
        };
        let mut groups = Vec::new();
        device.memory_by(MemoryGrouping::Account, &mut groups);
        groups
            .iter()
            .filter_map(|group| match group {
                MemoryGroup::Account(held, bytes) if *held == account => Some(*bytes),
                _ => None,
            })
            .sum()
    }

    /// A drawing whose pass is refused after its textures are made gives them back: none is left
    /// held. The refusal posed: a pattern longer than the texels of its size, which its upload
    /// refuses once both textures are made. Fault posed: the textures not given back on a
    /// refusal, seen failing (the bytes of two textures left held).
    #[test]
    fn a_refused_drawing_gives_its_textures_back() -> Outcome {
        let device = open_reference()?;
        // The background regions open at a service point.
        service_point(&device)?;
        let format = TextureFormat::Rgba8Unorm;
        let mut pattern = test_pattern_in(SIZE, format);
        pattern.extend_from_slice(&[0; RGBA8_TEXEL]);
        assert!(
            submit_test_pattern(&device, &pattern, (SIZE, format)).is_err(),
            "a pattern past its size is refused"
        );
        // The textures given back are freed at a service point.
        service_point(&device)?;
        service_point(&device)?;
        assert_eq!(
            pattern_bytes(&device),
            0,
            "no texture of the refused drawing left held"
        );
        Ok(())
    }
}
