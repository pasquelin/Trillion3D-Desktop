//! The cases of the surfaces off screen (§3.20): an image of a surface is not a resource the
//! layer reads back, so these cases compare outcomes, not bytes: each writes what it saw as a
//! few bytes, whose footprint the suite compares with the reference's.

use core::num::NonZeroU32;
use std::time::Instant;

use t3dd_base::{FrameIndex, HasErrorCode, NanoDuration};

use crate::backend::surface::{
    FinalPath, FinalStep, OutputLastWrite, PresentMode, PresentedTime, SurfaceColorSpace,
    SurfaceDesc, SurfaceTarget,
};
use crate::conformance::cuts::layout;
use crate::conformance::{CaseFailure, CaseOutcome, Stage, footprint};
use crate::memory::kinds::{TextureFormat, TextureUsage};
use crate::model::error::GpuError;
use crate::model::handles::TextureId;
use crate::queue::QueueRole;
use crate::retire::widen;
use crate::surface::{GpuSurface, SurfaceImage};
use crate::tape::cut::{AccessMask, Layout, StageMask};
use crate::tape::format::{
    ColorAttachment, EXTENT_AXES, LoadAction, RenderPassDesc, StoreAction, TextureRegion,
};

/// Fixed (format): the side of the surfaces and outputs of the cases, in pixels.
const SIDE: u32 = 8;
/// Fixed (format): the side of an output of another size than the surfaces, in pixels.
const OTHER_SIDE: u32 = 4;
/// Fixed (format): the format of the surfaces of the cases, which every API announces.
const FORMAT: TextureFormat = TextureFormat::Bgra8Unorm;
/// Fixed (format): the colour the outputs are cleared to.
const CLEAR_COLOUR: [f32; 4] = [0.0, 1.0, 0.0, 1.0];
/// Fixed (format): the images of a chain a case asks.
const CHAIN_IMAGES: u32 = 3;
/// Fixed (format): the presents of the case of the times.
const PRESENTS: u64 = 4;

/// The description of a surface of the cases.
fn desc(stage: &Stage<'_>) -> SurfaceDesc {
    square_desc(stage.name, SIDE, FORMAT)
}

/// A square surface named `name`, `side` pixels a side, of `format` in sRGB, opaque, presented
/// by a copy, with the counts and the mode of the device: the surface of the cases and of the
/// tests.
pub(crate) fn square_desc(
    name: t3dd_collections::NameId,
    side: u32,
    format: TextureFormat,
) -> SurfaceDesc {
    SurfaceDesc {
        name,
        extent: [side, side],
        format,
        color_space: SurfaceColorSpace::Srgb,
        extended_range: false,
        opaque: true,
        wants: FinalPath::Copy,
        images: None,
        present_mode: None,
    }
}

/// A surface off screen of the stage.
fn surface(stage: &Stage<'_>, desc: &SurfaceDesc) -> Result<GpuSurface, CaseFailure> {
    stage
        .device
        .create_surface(SurfaceTarget::Offscreen, desc)
        .map_err(|error| CaseFailure::refused("a surface off screen is made", error))
}

/// Fixed (format): the final step of the presents of the cases: on `copy`, from an output last
/// written as a colour attachment by its clear, left in that layout; the present orders its copy
/// after it.
const COPIED: FinalStep<'static> = FinalStep::Copy {
    last_write: OutputLastWrite {
        layout: Layout::ColorTarget,
        stages: StageMask::COLOR_OUTPUT,
        accesses: AccessMask::COLOR_WRITE,
    },
};

/// An output of `extent`, `format` and `usage` cleared as a colour attachment, left in that
/// layout: the present cuts it for its copy.
fn output(
    stage: &mut Stage<'_>,
    extent: [u32; EXTENT_AXES],
    format: TextureFormat,
    usage: TextureUsage,
) -> Result<TextureId, CaseFailure> {
    let target = stage.texture(extent, format, usage.with(TextureUsage::RENDER_TARGET))?;
    let colors = [ColorAttachment {
        target: TextureRegion::corner(target),
        load: LoadAction::Clear(CLEAR_COLOUR),
        store: StoreAction::Store,
    }];
    let pass = RenderPassDesc {
        colors: &colors,
        depth: None,
        resumes: false,
        suspends: false,
    };
    let prepare = stage.copies(QueueRole::Main, |pass| {
        pass.cuts(&[layout(target, Layout::Undefined, Layout::ColorTarget)]);
        Ok(())
    })?;
    let clear = stage.render(&pass, |_| {})?;
    let value = stage.run(QueueRole::Main, &[&prepare, &clear])?;
    stage.reach(QueueRole::Main, value)?;
    Ok(target)
}

/// An image acquired by `surface`, waited for at most until the deadline of the case.
fn acquired(stage: &Stage<'_>, surface: &mut GpuSurface) -> Result<SurfaceImage, CaseFailure> {
    let left = stage.deadline.saturating_duration_since(Instant::now());
    surface
        .acquire(stage.device, NanoDuration::from_duration(left))
        .map_err(|error| CaseFailure::refused("an image is acquired", error))?
        .ok_or(CaseFailure::because("an image is free"))
}

/// The outcome of the bytes `seen`.
fn seen(seen: &[u8]) -> CaseOutcome {
    CaseOutcome::Played {
        footprint: footprint(seen),
    }
}

/// The byte an outcome writes for `refusal`: the first byte of its code's footprint, so that
/// two codes write two bytes.
fn code_byte(refusal: Result<(), GpuError>) -> u8 {
    refusal.err().map_or(0, |error| {
        footprint(error.code().as_str().as_bytes()).to_le_bytes()[0]
    })
}

/// Whether `times` say one time per present of the numbers `1..=frame`, each at its number: the
/// newest at `frame`, each one before it a number lower, none past `frame` of them.
fn times_up_to(times: &[PresentedTime], frame: u64) -> bool {
    let at_most = usize::try_from(frame).is_ok_and(|frame| times.len() <= frame);
    let numbers = times.iter().rev().map(|time| time.frame.0);
    at_most
        && !times.is_empty()
        && numbers
            .zip((1..=frame).rev())
            .all(|(seen, wanted)| seen == wanted)
}

/// Acquires and presents a cleared output `PRESENTS` times: each ticket at its number, and one
/// time per present, at that number, read at the start of the next turn (and after the last).
pub(super) fn presents_with_its_times(stage: &mut Stage<'_>) -> Result<CaseOutcome, CaseFailure> {
    let target = output(stage, [SIDE, SIDE], FORMAT, TextureUsage::COPY_SOURCE)?;
    let mut surface = surface(stage, &desc(stage))?;
    let mut outcome = Vec::new();
    for frame in 1..=PRESENTS {
        // The start of a turn: the times of the presents before it read.
        let _ = surface.link_update();
        if frame > 1 {
            outcome.push(u8::from(times_up_to(surface.presented_times(), frame - 1)));
        }
        let image = acquired(stage, &mut surface)?;
        let ticket = surface
            .present(stage.device, FrameIndex(frame), target, image, COPIED, None)
            .map_err(|error| CaseFailure::refused("an image is presented", error))?;
        outcome.push(u8::from(ticket.frame == FrameIndex(frame)));
        stage.reach(QueueRole::Main, ticket.point.value)?;
    }
    let _ = surface.link_update();
    outcome.push(u8::from(times_up_to(surface.presented_times(), PRESENTS)));
    Ok(seen(&outcome))
}

/// An image let go without a present: the next acquisition gives the same case; the takes
/// never grow, every case of the chain acquired once each.
pub(super) fn image_let_go_comes_back(stage: &mut Stage<'_>) -> Result<CaseOutcome, CaseFailure> {
    let mut surface = surface(stage, &desc(stage))?;
    let image = acquired(stage, &mut surface)?;
    let first = image.case();
    drop(image);
    let again = acquired(stage, &mut surface)?;
    let mut taken = vec![again];
    let cases = widen(surface.case_bound());
    while taken.len() < cases {
        match surface.acquire(stage.device, NanoDuration(0)) {
            Ok(Some(image)) => taken.push(image),
            _ => break,
        }
    }
    let same = taken.first().map(SurfaceImage::case) == Some(first);
    let none_lost = taken.len() == cases;
    Ok(seen(&[u8::from(same), u8::from(none_lost)]))
}

/// An image of a chain recreated since: refused by its generation, never presented.
pub(super) fn chain_passed_is_refused(stage: &mut Stage<'_>) -> Result<CaseOutcome, CaseFailure> {
    let target = output(stage, [SIDE, SIDE], FORMAT, TextureUsage::COPY_SOURCE)?;
    let mut surface = surface(stage, &desc(stage))?;
    let image = acquired(stage, &mut surface)?;
    surface
        .recreate(stage.device, [SIDE, SIDE])
        .map_err(|error| CaseFailure::refused("the chain is recreated", error))?;
    let refused = surface
        .present(stage.device, FrameIndex(1), target, image, COPIED, None)
        .map(drop);
    Ok(seen(&[code_byte(refused)]))
}

/// Outputs without the use of a source of copies, of another format, of another size: each
/// refused by its code, the image held and taken back at the next acquisition.
pub(super) fn output_is_checked(stage: &mut Stage<'_>) -> Result<CaseOutcome, CaseFailure> {
    let no_source = output(stage, [SIDE, SIDE], FORMAT, TextureUsage::SHADER_READ)?;
    let other_format = output(
        stage,
        [SIDE, SIDE],
        TextureFormat::Rgba8Unorm,
        TextureUsage::COPY_SOURCE,
    )?;
    let other_size = output(
        stage,
        [OTHER_SIDE, OTHER_SIDE],
        FORMAT,
        TextureUsage::COPY_SOURCE,
    )?;
    let mut surface = surface(stage, &desc(stage))?;
    let mut outcome = Vec::new();
    for target in [no_source, other_format, other_size] {
        let image = acquired(stage, &mut surface)?;
        let case = image.case();
        let refused = surface
            .present(stage.device, FrameIndex(1), target, image, COPIED, None)
            .map(drop);
        outcome.push(code_byte(refused));
        let again = acquired(stage, &mut surface)?;
        outcome.push(u8::from(again.case() == case));
    }
    Ok(seen(&outcome))
}

/// A number of images and a mode asked at the creation: kept, the images and the mode in service
/// read back from the record of the surface, as the realization says them, or refused by their
/// name (`gpu.path_blocked` naming `surface_images` or `present_mode_at_creation`). Then the
/// first mode of `PresentMode::ALL` the surface does not announce, asked at a creation: refused
/// by `gpu.invalid_description`, nothing made; held without a request where no mode is missing,
/// so that the byte is the same on every realization.
pub(super) fn images_and_mode(stage: &mut Stage<'_>) -> Result<CaseOutcome, CaseFailure> {
    let mode = PresentMode::Fifo;
    let asked = SurfaceDesc {
        images: NonZeroU32::new(CHAIN_IMAGES),
        present_mode: Some(mode),
        ..desc(stage)
    };
    // The modes announced are read on the surface made, or, when the creation refused the
    // choices by their name, on a surface made without them.
    let (held, made) = match stage
        .device
        .create_surface(SurfaceTarget::Offscreen, &asked)
    {
        Ok(surface) => {
            let recorded = surface
                .snapshot()
                .map(|record| (record.images, record.mode));
            let held =
                surface.case_bound() == CHAIN_IMAGES && recorded == Some((CHAIN_IMAGES, mode));
            (held, surface)
        }
        Err(GpuError::PathBlocked { capability, .. }) => (
            capability == "surface_images" || capability == "present_mode_at_creation",
            surface(stage, &desc(stage))?,
        ),
        Err(error) => {
            return Err(CaseFailure::refused(
                "images and a mode are kept or refused by their name",
                error,
            ));
        }
    };
    let missing = PresentMode::ALL
        .into_iter()
        .find(|mode| !made.present_modes().contains(mode));
    drop(made);
    let missing_refused = missing.is_none_or(|missing| {
        let unannounced = SurfaceDesc {
            present_mode: Some(missing),
            ..desc(stage)
        };
        matches!(
            stage
                .device
                .create_surface(SurfaceTarget::Offscreen, &unannounced),
            Err(GpuError::InvalidDescription { .. })
        )
    });
    Ok(seen(&[u8::from(held), u8::from(missing_refused)]))
}

#[cfg(test)]
mod tests {
    use core::time::Duration;

    use super::*;
    use crate::backend::DeviceOptions;
    use crate::conformance::{ConformanceCase, play};
    use crate::retire::tests::{SurfaceProbe, device, device_probing_surfaces};

    /// Fixed (test): the patience of a case on the reference.
    const PATIENCE: Duration = Duration::from_secs(5);
    /// Fixed (test): what an outcome writes for a step that held, `u8::from(true)`.
    const HELD: u8 = 1;

    /// What `case` sees on the reference: exactly `expected`.
    fn sees(case: ConformanceCase, expected: &[u8]) {
        let device = device(&DeviceOptions::default());
        assert_eq!(
            play(&device, case, PATIENCE),
            seen(expected),
            "{}",
            case.name()
        );
    }

    /// The byte of the refusal `error`.
    fn byte_of(error: GpuError) -> u8 {
        code_byte(Err(error))
    }

    #[test]
    fn an_offscreen_surface_presents_with_its_times() {
        // A byte per ticket, and one per reading of the times: at each turn after the first,
        // and after the last.
        let bytes = usize::try_from(2 * PRESENTS).unwrap_or(0);
        sees(
            ConformanceCase::SurfacePresentsWithItsTimes,
            &vec![HELD; bytes],
        );
    }

    #[test]
    fn an_image_let_go_comes_back() {
        sees(ConformanceCase::SurfaceImageLetGoComesBack, &[HELD, HELD]);
    }

    #[test]
    fn an_image_of_a_chain_passed_is_refused() {
        let stale = byte_of(GpuError::StaleHandle { object: "image" });
        sees(
            ConformanceCase::SurfaceImageOfAChainPassedIsRefused,
            &[stale],
        );
        assert_ne!(stale, 0);
    }

    #[test]
    fn an_output_is_checked_before_its_copy() {
        let usage = byte_of(GpuError::UsageMismatch { what: "an output" });
        let bounds = byte_of(GpuError::OutOfBounds { what: "an output" });
        assert_ne!(usage, bounds);
        sees(
            ConformanceCase::SurfaceOutputIsChecked,
            &[usage, HELD, usage, HELD, bounds, HELD],
        );
    }

    #[test]
    fn images_and_mode_kept_or_refused_by_name() {
        sees(
            ConformanceCase::SurfaceImagesAndModeAtCreation,
            &[HELD, HELD],
        );
    }

    #[test]
    fn a_mode_not_announced_is_refused_or_the_part_falls() {
        // A realization that announces `Fifo` alone, yet takes `FifoLatestReady`: the part
        // falls.
        let (device, _calls) =
            device_probing_surfaces(SurfaceProbe::FifoAnnouncedOnly, &DeviceOptions::default());
        assert_eq!(
            play(
                &device,
                ConformanceCase::SurfaceImagesAndModeAtCreation,
                PATIENCE
            ),
            seen(&[HELD, 0]),
        );
    }
}
