//! The cases of the surfaces off screen (§3.20): an image of a surface is not a resource the
//! layer reads back, so these cases compare outcomes, not bytes: each writes what it saw as a
//! few bytes, whose footprint the suite compares with the reference's.

use core::num::NonZeroU32;
use std::time::Instant;

use t3dd_base::{FrameIndex, HasErrorCode, NanoDuration};

use crate::backend::surface::{
    FinalStep, OutputLastWrite, PresentMode, PresentedTime, SurfaceDesc, SurfaceTarget,
};
use crate::conformance::copies::cleared_target;
use crate::conformance::{CaseFailure, CaseOutcome, Stage, footprint};
use crate::memory::kinds::{TextureFormat, TextureUsage};
use crate::model::error::GpuError;
use crate::model::handles::TextureId;
use crate::queue::QueueRole;
use crate::surface::{GpuSurface, SurfaceImage};
use crate::tape::format::{CHANNELS, EXTENT_AXES};

/// Fixed (format): the side of the surfaces and outputs of the cases, in pixels.
const SIDE: u32 = 8;
/// Fixed (format): the side of an output of another size than the surfaces, in pixels.
const OTHER_SIDE: u32 = 4;
/// Fixed (format): the format of the surfaces of the cases, which every API announces.
const FORMAT: TextureFormat = TextureFormat::Bgra8Unorm;
/// Fixed (format): the colour the outputs are cleared to.
const CLEAR_COLOUR: [f32; CHANNELS] = [0.0, 1.0, 0.0, 1.0];
/// Fixed (format): the images of a chain a case asks.
const CHAIN_IMAGES: u32 = 3;
/// Fixed (format): the presents of the case of the times.
const PRESENTS: u64 = 4;

/// The description of a surface of the cases.
fn desc(stage: &Stage<'_>) -> SurfaceDesc {
    SurfaceDesc::copied(stage.name, [SIDE, SIDE], FORMAT)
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
    last_write: OutputLastWrite::COLOR_WRITE,
};

/// An output of `extent`, `format` and `usage` cleared as a colour attachment, left in that
/// layout: the present cuts it for its copy.
fn output(
    stage: &mut Stage<'_>,
    extent: [u32; EXTENT_AXES],
    format: TextureFormat,
    usage: TextureUsage,
) -> Result<TextureId, CaseFailure> {
    let (target, prepare, clear) = cleared_target(stage, extent, format, usage, CLEAR_COLOUR)?;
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

/// Whether `surface` says one time per present of the numbers `1..=frame`, each at its number,
/// before the deadline of the case. The reading starts again until then: the system of a chain
/// gives a time when it has it, not at a turn the contract names.
fn says_its_times(stage: &Stage<'_>, surface: &mut GpuSurface, frame: u64) -> bool {
    loop {
        // The start of a turn: the times come since the last one read.
        let _ = surface.link_update();
        if times_up_to(surface.presented_times(), frame) {
            return true;
        }
        if Instant::now() >= stage.deadline {
            return false;
        }
        std::thread::yield_now();
    }
}

/// Acquires and presents a cleared output `PRESENTS` times: each ticket at its number, and one
/// time per present, at that number, read before the next present (and after the last).
pub(super) fn presents_with_its_times(stage: &mut Stage<'_>) -> Result<CaseOutcome, CaseFailure> {
    let target = output(stage, [SIDE, SIDE], FORMAT, TextureUsage::COPY_SOURCE)?;
    let mut surface = surface(stage, &desc(stage))?;
    let mut outcome = Vec::new();
    for frame in 1..=PRESENTS {
        if frame > 1 {
            outcome.push(u8::from(says_its_times(stage, &mut surface, frame - 1)));
        }
        let image = acquired(stage, &mut surface)?;
        let ticket = surface
            .present(stage.device, FrameIndex(frame), target, image, COPIED, None)
            .map_err(|error| CaseFailure::refused("an image is presented", error))?;
        outcome.push(u8::from(ticket.frame == FrameIndex(frame)));
        stage.reach(QueueRole::Main, ticket.point.value)?;
    }
    outcome.push(u8::from(says_its_times(stage, &mut surface, PRESENTS)));
    Ok(seen(&outcome))
}

/// An image let go without a present: the next acquisition gives the same case, and the takes
/// never grow: let go once more than the chain has cases, each acquisition still gives it. Never
/// two images held at once: an API may refuse more than the images its chain leaves to the
/// application (Vulkan: those past `minImageCount`), and `case_bound` is there a bound, not a count.
pub(super) fn image_let_go_comes_back(stage: &mut Stage<'_>) -> Result<CaseOutcome, CaseFailure> {
    let mut surface = surface(stage, &desc(stage))?;
    let image = acquired(stage, &mut surface)?;
    let first = image.case();
    drop(image);
    let mut same = true;
    let mut none_lost = true;
    for _ in 0..=surface.case_bound() {
        match surface.acquire(stage.device, NanoDuration(0)) {
            Ok(Some(image)) => same &= image.case() == first,
            _ => none_lost = false,
        }
    }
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
    use super::*;
    use crate::backend::DeviceOptions;
    use crate::conformance::{ConformanceCase, play};
    use crate::retire::tests::{SurfaceProbe, device, device_probing_surfaces};
    use crate::test_support::TEST_DEVICE_WAIT_LIMIT;

    /// Fixed (test): what an outcome writes for a step that held, `u8::from(true)`.
    const HELD: u8 = 1;

    /// What `case` sees on the reference: exactly `expected`.
    fn sees(case: ConformanceCase, expected: &[u8]) {
        let device = device(&DeviceOptions::default());
        assert_eq!(
            play(&device, case, TEST_DEVICE_WAIT_LIMIT),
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

    /// On the reference, whose chain leaves every image to the application: an image let go, then
    /// every case of the chain held at once, each once, and none after them.
    #[test]
    fn every_case_of_the_chain_is_held_at_once_after_an_image_let_go() {
        let device = device(&DeviceOptions::default());
        let mut surface = crate::surface::tests::surface(&device);
        let mut take = || surface.acquire(&device, NanoDuration(0)).ok().flatten();
        drop(take());
        let held: Vec<SurfaceImage> = core::iter::from_fn(&mut take).take(16).collect();
        let mut cases: Vec<u32> = held.iter().map(SurfaceImage::case).collect();
        cases.sort_unstable();
        let every: Vec<u32> = (0..surface.case_bound()).collect();
        assert_eq!(cases, every, "every case once");
    }

    /// On the reference, a time is said at the first turn after its submission, with no other
    /// reading: what the case of the suite does not ask of every realization.
    #[test]
    fn the_reference_says_a_time_at_the_first_turn_after_its_present() {
        use crate::surface::tests::{acquired, output, presented, surface};

        let device = device(&DeviceOptions::default());
        let mut made = surface(&device);
        for frame in 1..=PRESENTS {
            let target = output(&device, 1);
            let image = acquired(&mut made, &device);
            presented(&mut made, &device, frame, target, image);
            let _ = made.link_update();
            assert!(times_up_to(made.presented_times(), frame), "at {frame}");
        }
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
                TEST_DEVICE_WAIT_LIMIT
            ),
            seen(&[HELD, 0]),
        );
    }

    /// A realization that leaves one image at a time to the application, and says a time a turn
    /// later than the reference, holds the contract: the two cases pass on it as on the
    /// reference. Faults seen failing: every case of the chain asked at once; a time asked at the
    /// first turn after its present.
    #[test]
    fn a_chain_that_spares_its_images_and_its_times_passes() {
        let (device, _calls) =
            device_probing_surfaces(SurfaceProbe::Sparing, &DeviceOptions::default());
        for case in [
            ConformanceCase::SurfaceImageLetGoComesBack,
            ConformanceCase::SurfacePresentsWithItsTimes,
        ] {
            let reference = play(
                &self::device(&DeviceOptions::default()),
                case,
                TEST_DEVICE_WAIT_LIMIT,
            );
            let spared = play(&device, case, TEST_DEVICE_WAIT_LIMIT);
            assert_eq!(spared, reference, "{}", case.name());
        }
    }
}
