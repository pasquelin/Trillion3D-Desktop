//! The thread of presentation of one output, `t3dd-present-<n>` (`docs/design/presentation.md`
//! §3.6, §3.7, §3.13): it owns the surface of its window, made on the main thread and lent back
//! there for the size of its layer; it takes each notice « image submitted » and presents the
//! output by a copy, at the last moment; it ends its surface through the case of the loan, the
//! main thread destroying it, whatever the cause of its end, panic included (its guard).
//!
//! Every wait here is bounded: its park by the bound of an acquisition, the acquisition by its
//! own bound. Nothing allocates in its loop once its output is made.

use std::sync::Arc;
use std::thread;
use std::time::{Duration, Instant};

use t3dd_alloc::MemoryAccount;
use t3dd_base::{FrameIndex, HasErrorCode, NanoDuration};
use t3dd_gpu::{
    AccessMask, DeviceObject, FinalStep, GpuDevice, GpuError, GpuSurface, ImageAccess, Layout,
    MemoryKind, OutputLastWrite, StageMask, TextureDesc, TextureFormat, TextureId, TextureUsage,
};
use t3dd_platform::{WindowClient, WindowNotice};

use crate::counters::{LostReason, OutputCounters};
use crate::handoff::{Handoff, WindowEntry};
use crate::loan::{LoanState, SurfaceLoan, Waiter};
use crate::stage::{ImageSubmitted, OutputShared, OutputState};

/// Fixed (standard): the format of the images of a surface in the standard range, the one every
/// API of presentation takes; the output copied into them has it too.
pub const SDR_FORMAT: TextureFormat = TextureFormat::Bgra8Unorm;

/// Fixed (structure): what the copy into the output leaves it in, which the copy of the surface
/// waits for.
pub(crate) const COPY_WRITE: OutputLastWrite = OutputLastWrite {
    layout: Layout::CopyDestination,
    stages: StageMask::COPY,
    accesses: AccessMask::COPY_WRITE,
};

/// What a thread of presentation is given as it starts.
pub struct PresentThreadParts {
    /// The output.
    pub shared: Arc<OutputShared>,
    /// The case of the loan of its window.
    pub loan: Arc<SurfaceLoan>,
    /// The gate of its device.
    pub access: ImageAccess,
    /// The entry of its window: the ring of its notices, made by the line.
    pub entry: Arc<WindowEntry>,
    /// What the module and its line share: how often the displays are read again.
    pub handoff: Arc<Handoff>,
    /// What wakes the loop of the windows after a loan.
    pub client: WindowClient,
    /// The period of the display, which bounds its waits.
    pub period: NanoDuration,
    /// `present.acquire_timeout_periods`.
    pub acquire_periods: u32,
    /// The account of the memory of its output.
    pub account: MemoryAccount,
    /// The name of its output.
    pub name: t3dd_collections::NameId,
    /// The description its surface was made with, configured again when its capabilities
    /// change.
    pub desc: Option<t3dd_gpu::SurfaceDesc>,
}

impl PresentThreadParts {
    /// The bound of one acquisition, which bounds its park too: `acquire_periods` periods of the
    /// display, at least one.
    fn acquire_bound(&self) -> NanoDuration {
        NanoDuration(
            self.period
                .0
                .saturating_mul(u64::from(self.acquire_periods.max(1))),
        )
    }
}

/// How a thread of presentation ended.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum ThreadEnd {
    /// Asked: the module stops, or the window closes.
    Asked,
    /// On an error, said by its code.
    Failed(t3dd_base::ErrorCode),
}

/// The surface a thread holds: given to the case of the loan as it drops, a panic included, so
/// that the main thread ends it.
struct SurfaceGuard {
    loan: Arc<SurfaceLoan>,
    client: WindowClient,
    surface: Option<GpuSurface>,
}

impl Drop for SurfaceGuard {
    fn drop(&mut self) {
        if self.loan.give_up(self.surface.take()) {
            self.client.wake_loop();
        }
    }
}

/// Runs the thread of presentation until it is asked to stop (`stop`), its window closes, or an
/// error ends it.
pub fn run(parts: &PresentThreadParts, stop: &dyn Fn() -> bool) -> ThreadEnd {
    let shared = &parts.shared;
    shared.set_thread(thread::current());
    parts.entry.presented_by(thread::current());
    // Declared before the guard of the surface, dropped after it: the surface goes to the main
    // thread first, then the output and the state, on a panic too.
    let mut ending = OutputEnding {
        parts,
        end: ThreadEnd::Failed(crate::codes::THREAD_PANICKED),
    };
    let mut guard = SurfaceGuard {
        loan: Arc::clone(&parts.loan),
        client: parts.client.clone(),
        surface: None,
    };
    let mut size: Option<[u32; crate::PAIR]> = None;
    let mut asked_size: Option<[u32; crate::PAIR]> = None;
    let mut last_read = Instant::now();
    let mut lent_while_waiting = false;
    let bound = Duration::from_nanos(parts.acquire_bound().0);
    let end = loop {
        if stop() || parts.loan.wanted_back() {
            break ThreadEnd::Asked;
        }
        if guard.surface.is_none()
            && let Err(code) = take_surface(parts, &mut guard, &mut size)
        {
            break ThreadEnd::Failed(code);
        }
        let notices = parts.entry.notices.get();
        while let Some(notice) = notices.and_then(|ring| ring.pop()) {
            match notice {
                WindowNotice::Resized { size_px, .. } => asked_size = Some(size_px),
                WindowNotice::Occluded { occluded, .. } => shared.set_occluded(occluded),
                _ => {}
            }
        }
        if let Some(surface) = guard.surface.take() {
            match asked_size.take() {
                // A size of nothing is never asked of the card: the output waits for a size.
                Some(asked) if Some(asked) != size && asked.iter().all(|side| *side > 0) => {
                    size = Some(asked);
                    // The notices waiting stay in their ring: presented at the return, late.
                    lent_while_waiting = shared.in_flight.waiting() > 0;
                    parts.loan.lend_for_resize(surface, asked);
                    parts.client.wake_loop();
                }
                _ => guard.surface = Some(surface),
            }
        }
        if let Some(surface) = guard.surface.as_mut() {
            if shared.take_reread() {
                reread(parts, surface);
            }
            while let Some(notice) = shared.next_notice() {
                let presented = present_one(parts, surface, notice);
                if lent_while_waiting && presented.is_some() {
                    OutputCounters::count(&shared.counters.loan_delayed);
                }
                shared.in_flight.notice_handled(presented);
            }
            lent_while_waiting = false;
            // While it presents, the displays are read again where no notice of the system says
            // a display plugged (`window.display.poll_ms`); never at rest.
            let poll = Duration::from_millis(parts.handoff.display_poll_ms());
            if !poll.is_zero() && last_read.elapsed() >= poll {
                last_read = Instant::now();
                let _ = parts.client.request_display_reread();
            }
        }
        thread::park_timeout(bound);
    };
    ending.end = end;
    drop(guard);
    end
}

/// What a thread leaves behind as it ends, whatever ends it, a panic included: its output
/// destroyed, its state written (`failed` unless the thread ended asked). Dropped after the guard
/// of its surface, declared before it.
struct OutputEnding<'a> {
    parts: &'a PresentThreadParts,
    /// How the thread ended: a panic leaves it `Failed`.
    end: ThreadEnd,
}

impl Drop for OutputEnding<'_> {
    fn drop(&mut self) {
        let shared = &self.parts.shared;
        if let Some((output, _)) = shared.output()
            && let Some(device) = self.parts.access.enter()
        {
            let _ = device.destroy(DeviceObject::Texture(output));
        }
        shared.set_output(None);
        shared.set_state(match self.end {
            ThreadEnd::Asked => OutputState::Ended,
            ThreadEnd::Failed(_) => OutputState::Failed,
        });
    }
}

/// Takes the surface of the window: asks its creation once the case says `none`, takes it back
/// once made, makes the output at its size. Never waits.
fn take_surface(
    parts: &PresentThreadParts,
    guard: &mut SurfaceGuard,
    size: &mut Option<[u32; crate::PAIR]>,
) -> Result<(), t3dd_base::ErrorCode> {
    let shared = &parts.shared;
    let loan = &parts.loan;
    match loan.state() {
        LoanState::None => {
            if loan.ask_create() {
                shared.set_state(OutputState::Creating);
                parts.client.wake_loop();
            }
        }
        LoanState::Returned => {
            let Some(surface) = loan.take_back() else {
                return if loan.creation_failed() {
                    Err(crate::codes::SURFACE_REFUSED)
                } else {
                    Ok(())
                };
            };
            // In the guard before any step that may fail: a failure gives it to the main thread,
            // which ends it there, never on this thread.
            let surface = guard.surface.insert(surface);
            let device = parts
                .access
                .enter()
                .ok_or(t3dd_gpu::codes::DEVICE_UNWATCHED)?;
            // Back from a resize of its layer: the chain follows at the size asked, off the
            // image, never waiting for the card (the chain before retires).
            if let Some(asked) = *size
                && asked != surface.extent()
            {
                surface
                    .recreate(&device, asked)
                    .map_err(|error| error.code())?;
            }
            let extent = surface.extent();
            *size = Some(extent);
            if parts.shared.output().is_none_or(|(_, made)| made != extent) {
                make_output(parts, &device, extent).map_err(|error| error.code())?;
            }
            shared.set_state(OutputState::Running);
        }
        LoanState::ToDestroy | LoanState::Orphan => {
            // An older surface of the window not destroyed yet: never two on one window.
            shared.set_state(OutputState::Releasing);
            loan.wait_with(Waiter::Presenter, thread::current());
        }
        LoanState::Lent | LoanState::Home => {}
    }
    Ok(())
}

/// Reads the capabilities of `surface` again (`present.output.reread`), off the image: the formats
/// and the modes it announces; changed, the surface is configured again with what it has, which
/// resolves its path anew; a format it no longer announces fails the output's configuration, said
/// by the code of the card at the next image.
fn reread(parts: &PresentThreadParts, surface: &mut GpuSurface) {
    let formats = u32::try_from(surface.formats().len()).unwrap_or(u32::MAX);
    let modes = u32::try_from(surface.present_modes().len()).unwrap_or(u32::MAX);
    if parts.shared.note_capabilities(formats, modes)
        && let Some(device) = parts.access.enter()
        && let Some(desc) = parts.desc
    {
        let _ = surface.configure(
            &device,
            &t3dd_gpu::SurfaceDesc {
                extent: surface.extent(),
                ..desc
            },
        );
    }
}

/// Makes the output of `extent`, the one before given back.
fn make_output(
    parts: &PresentThreadParts,
    device: &GpuDevice,
    extent: [u32; crate::PAIR],
) -> Result<(), GpuError> {
    if let Some((before, _)) = parts.shared.output() {
        parts.shared.set_output(None);
        device.destroy(DeviceObject::Texture(before))?;
    }
    let output: TextureId = device.create_texture(
        &TextureDesc {
            width: extent[0],
            height: extent[1],
            mips: 1,
            layers: 1,
            samples: 1,
            format: SDR_FORMAT,
            usage: TextureUsage::COPY_SOURCE.with(TextureUsage::COPY_DESTINATION),
            kind: MemoryKind::Device,
            account: parts.account,
            name: parts.name,
        },
        None,
    )?;
    parts.shared.set_output(Some((output, extent)));
    Ok(())
}

/// Makes the output of `extent` for the tests, its id written into `made`.
#[cfg(test)]
pub(crate) fn make_output_for_tests(
    parts: &PresentThreadParts,
    device: &GpuDevice,
    extent: [u32; crate::PAIR],
    made: &mut Option<TextureId>,
) {
    make_output(parts, device, extent).unwrap_or_else(|error| panic!("an output: {error}"));
    *made = parts.shared.output().map(|(output, _)| output);
}

/// Presents the image of `notice` on `surface`: the value of the main queue its presentation
/// signals, or `None` when it was not presented, counted.
pub(crate) fn present_one(
    parts: &PresentThreadParts,
    surface: &mut GpuSurface,
    notice: ImageSubmitted,
) -> Option<u64> {
    let counters = &parts.shared.counters;
    #[cfg(test)]
    assert!(!parts.shared.take_panic(), "a panic asked by a test");
    if !notice.shown {
        OutputCounters::count(&counters.empty);
        return None;
    }
    let Some(device) = parts.access.enter() else {
        counters.lose(LostReason::DeviceEnded);
        return None;
    };
    let Some((output, _)) = parts.shared.output() else {
        counters.lose(LostReason::Recreating);
        return None;
    };
    present_output(
        surface,
        &device,
        notice.image,
        output,
        parts.acquire_bound(),
        counters,
    )
}

/// Presents `output` on `surface` of `device` for the image `frame`, by a copy at the last
/// moment, an acquisition bounded by `timeout`: the value of the main queue its presentation
/// signals, or `None` when it was not presented, counted in `counters`
/// (`docs/design/presentation.md` §3.7, `stale_layer_image_is_replaced_once`). An image of the
/// layer that no longer fits it (held from before a change of the layer, or made before it and
/// delivered after it) is let go by the card, counted `stale_images`, and replaced once in the
/// same turn, by one bounded acquisition: never twice; a replacement that does not fit either is
/// the image lost `Recreating`, the turn after the surface made again presenting. No allocation.
pub fn present_output(
    surface: &mut GpuSurface,
    device: &GpuDevice,
    frame: FrameIndex,
    output: TextureId,
    timeout: NanoDuration,
    counters: &OutputCounters,
) -> Option<u64> {
    let mut replaced = false;
    loop {
        let image = match surface.acquire(device, timeout) {
            Ok(Some(image)) => image,
            Ok(None) => {
                counters.lose(LostReason::AcquireTimeout);
                return None;
            }
            Err(_) => {
                counters.lose(LostReason::RejectedByApi);
                return None;
            }
        };
        match surface.present(
            device,
            frame,
            output,
            image,
            FinalStep::Copy {
                last_write: COPY_WRITE,
            },
            None,
        ) {
            Ok(ticket) => {
                OutputCounters::count(&counters.presented);
                return Some(ticket.point.value);
            }
            Err(error) if error.code() == t3dd_gpu::codes::SURFACE_IMAGE_STALE => {
                OutputCounters::count(&counters.stale_images);
                if replaced {
                    counters.lose(LostReason::Recreating);
                    return None;
                }
                replaced = true;
            }
            Err(_) => {
                counters.lose(LostReason::RejectedByApi);
                return None;
            }
        }
    }
}
