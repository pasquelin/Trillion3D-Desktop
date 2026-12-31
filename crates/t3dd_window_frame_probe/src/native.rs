//! One run: the window opened, the images presented one by one, what the system said of each.

use crate::device::{Device, Shown, place_buttons};
use crate::window::{Window, failed, size_of_u32};
use crate::{Image, ProbeError, Request, Run, Surface};
use windows::Win32::Foundation::HWND;
use windows::Win32::Graphics::Dwm::{DWM_TIMING_INFO, DwmFlush, DwmGetCompositionTimingInfo};
use windows::Win32::System::Performance::{QueryPerformanceCounter, QueryPerformanceFrequency};

/// Fixed (math): the milliseconds in one second.
const MS_PER_SECOND: i64 = 1000;

/// Opens the window of `request`, presents its images, closes the window.
pub fn run(request: &Request) -> Result<Run, ProbeError> {
    let window = Window::open(request, request.surface != Surface::Window)?;
    let (mut device, mut facts) = Device::new(request, &window)?;
    window.show();
    window.pump();
    facts.caption_buttons = window.caption_buttons();
    place_buttons(request, &mut device, facts.caption_buttons)?;
    let refresh_ticks = refresh_ticks()?;
    let mut presented: Vec<(u32, Image)> = Vec::new();
    let total = request.warmup.saturating_add(request.images);
    for number in 0..total {
        device.wait()?;
        window.pump();
        note(device.shown(), &mut presented, refresh_ticks);
        let buffer = device.draw(number)?;
        let clock = clock()?;
        let count = device.present(buffer)?;
        let shown = device.shown();
        presented.push((
            count,
            Image {
                presented: clock,
                shown: None,
                waiting: shown.as_ref().map(|shown| count.wrapping_sub(shown.image)),
                mode: None,
            },
        ));
        note(shown, &mut presented, refresh_ticks);
    }
    // The images still on their way: the documentation asks for `DwmFlush` where the card shows
    // them without the processor.
    for _ in 0..=request.buffers.saturating_add(request.frame_latency) {
        // SAFETY: the call takes nothing.
        unsafe { DwmFlush() }.map_err(failed("DwmFlush"))?;
        note(device.shown(), &mut presented, refresh_ticks);
    }
    let unread = presented
        .iter()
        .all(|(_, image)| image.shown.is_none())
        .then(|| device.unread());
    let mut seen = Vec::new();
    let mut cut_short = None;
    for number in total..total.saturating_add(request.looked_for) {
        match look_for(&window, &mut device, number, request.wait_limit_ms) {
            Ok(ticks) => seen.push(ticks),
            Err(error) => {
                // The images presented before keep their delays, when the system said any; a part
                // of a reading is none.
                if unread.is_some() {
                    return Err(error);
                }
                seen.clear();
                cut_short = Some(error);
                break;
            }
        }
    }
    let picture = match request.picture.then(|| window.picture()).transpose() {
        Ok(picture) => picture,
        Err(error) => {
            cut_short.get_or_insert(error);
            None
        }
    };
    drop(device);
    drop(window);
    Ok(Run {
        facts,
        images: presented
            .into_iter()
            .skip(request.warmup as usize)
            .map(|(_, image)| image)
            .collect(),
        seen,
        cut_short,
        unread,
        ticks_per_second: ticks_per_second()?,
        refresh_ticks,
        picture,
    })
}

/// Presents image `number` once the image before is on the screen, then reads the screen until its
/// middle changes; the ticks it took. Every image starts just after the screen changed, so two forms
/// are read at the same point of a refresh.
fn look_for(
    window: &Window,
    device: &mut Device,
    number: u32,
    limit_ms: u32,
) -> Result<i64, ProbeError> {
    device.wait()?;
    window.pump();
    let buffer = device.draw(number)?;
    let before = window.middle()?;
    let limit = ticks_per_second()?.saturating_mul(i64::from(limit_ms)) / MS_PER_SECOND;
    let presented = clock()?;
    device.present(buffer)?;
    loop {
        let changed = window.middle()? != before;
        let took = clock()? - presented;
        if changed {
            return Ok(took);
        }
        if took > limit {
            return Err(ProbeError {
                step: "the look at the screen",
                message: format!("image {number} not seen after {limit_ms} ms"),
            });
        }
    }
}

/// Writes what the system said of the last image shown on that image, the first time.
fn note(shown: Option<Shown>, presented: &mut [(u32, Image)], refresh_ticks: u64) {
    let Some(shown) = shown else {
        return;
    };
    let found = presented
        .iter_mut()
        .rev()
        .find(|(count, _)| *count == shown.image);
    if let Some((_, image)) = found
        && image.shown.is_none()
    {
        image.shown = shown
            .refreshes_since
            .map(|since| u64::from(since).saturating_mul(refresh_ticks))
            .and_then(|since| i64::try_from(since).ok())
            .and_then(|since| shown.clock.checked_sub(since));
        image.mode = shown.mode;
    }
}

/// The clock of the system, in ticks.
fn clock() -> Result<i64, ProbeError> {
    let mut ticks = 0;
    // SAFETY: `ticks` lives through the call.
    unsafe { QueryPerformanceCounter(&raw mut ticks) }
        .map_err(failed("QueryPerformanceCounter"))?;
    Ok(ticks)
}

/// The ticks of the clock in one second.
fn ticks_per_second() -> Result<i64, ProbeError> {
    let mut ticks = 0;
    // SAFETY: `ticks` lives through the call.
    unsafe { QueryPerformanceFrequency(&raw mut ticks) }
        .map_err(failed("QueryPerformanceFrequency"))?;
    Ok(ticks)
}

/// The ticks between two refreshes, as the compositor says them.
fn refresh_ticks() -> Result<u64, ProbeError> {
    let mut timing = DWM_TIMING_INFO {
        cbSize: size_of_u32::<DWM_TIMING_INFO>(),
        ..Default::default()
    };
    // SAFETY: no window asks for the whole desktop; `timing` says its size and lives through the
    // call.
    unsafe { DwmGetCompositionTimingInfo(HWND::default(), &raw mut timing) }
        .map_err(failed("DwmGetCompositionTimingInfo"))?;
    Ok(timing.qpcRefreshPeriod)
}
