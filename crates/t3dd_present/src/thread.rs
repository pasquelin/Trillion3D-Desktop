//! The thread of presentation of one output, `t3dd-present-<n>` (`docs/design/presentation.md`
//! §3.6, §3.7, §3.13): it owns the surface of its window, made on the main thread and lent back
//! there for the size of its layer; it takes each notice « image submitted » and presents the
//! output by a copy, at the last moment; it ends its surface through the case of the loan, the
//! main thread destroying it, whatever the cause of its end, panic included (its guard).
//!
//! Every wait here is bounded: its park by `present.rest_wake_ms`, a net under the wakes (every
//! cause of work wakes it: an image submitted, a notice of its window, a surface given back, a
//! stop), the acquisition by its own bound. Nothing allocates in its loop once its output is made;
//! a read of the capabilities, asked by a command, is off the image.

use std::sync::Arc;
use std::thread;
use std::time::{Duration, Instant};

use t3dd_alloc::MemoryAccount;
use t3dd_base::{FrameIndex, HasErrorCode, NanoDuration};
use t3dd_gpu::{
    AccessMask, DeviceObject, FinalStep, GpuDevice, GpuError, GpuSurface, ImageAccess, Layout,
    MemoryKind, OutputLastWrite, PresentMode, StageMask, SurfaceColorSpace, SurfaceFormat,
    TextureDesc, TextureFormat, TextureId, TextureUsage,
};
use t3dd_module::TopicEmitter;
use t3dd_platform::{DisplayInfo, HdrCaps, WindowClient, WindowNotice};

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
    /// The period of the display, which bounds its acquisitions.
    pub period: NanoDuration,
    /// The account of the memory of its output.
    pub account: MemoryAccount,
    /// The name of its output.
    pub name: t3dd_collections::NameId,
    /// The description its surface was made with, configured again when its capabilities
    /// change.
    pub desc: Option<t3dd_gpu::SurfaceDesc>,
    /// What says `present.hdr_changed`; `None` where no module emits it (the tests).
    pub hdr_changed: Option<TopicEmitter>,
}

impl PresentThreadParts {
    /// The bound of one acquisition: `present.acquire_timeout_periods` periods of the display, at
    /// least one, read at each use.
    pub(crate) fn acquire_bound(&self) -> NanoDuration {
        NanoDuration(
            self.period
                .0
                .saturating_mul(u64::from(self.shared.acquire_periods())),
        )
    }

    /// The longest the thread sleeps: `present.rest_wake_ms`, read at each turn.
    fn rest_bound(&self) -> Duration {
        Duration::from_millis(u64::from(self.shared.rest_wake_ms()))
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
    // What the surface announced as it was made: the reference a read asked by a command
    // compares with. The list of the displays is kept here across its reads.
    let mut reference: Option<Capabilities> = None;
    let mut displays: Vec<DisplayInfo> = Vec::new();
    // Whether the surface to come is made again (its capabilities compared), not lent back.
    let mut remade = false;
    shared.set_alive(true);
    let end = loop {
        #[cfg(test)]
        shared
            .turns
            .fetch_add(1, core::sync::atomic::Ordering::Relaxed);
        if stop() || parts.loan.wanted_back() {
            break ThreadEnd::Asked;
        }
        if guard.surface.is_none()
            && let Err(code) = take_surface(
                parts,
                &mut guard,
                &mut size,
                &mut reference,
                &mut displays,
                &mut remade,
            )
        {
            break ThreadEnd::Failed(code);
        }
        let notices = parts.entry.notices.get();
        // Whether the window is hidden is written by the main thread itself, before it asks an
        // image (`WindowEntry::occluded`): only the sizes are this thread's.
        while let Some(notice) = notices.and_then(|ring| ring.pop()) {
            if let WindowNotice::Resized { size_px, .. } = notice {
                asked_size = Some(size_px);
            }
        }
        // Made with other images of its layer than those asked now (`present.images_in_flight`
        // changed): made again at a turn without an image waiting, the safe point; its
        // capabilities read again from the new one.
        let made_images = parts.entry.made_images();
        if guard.surface.is_some()
            && shared.in_flight.waiting() == 0
            && made_images != 0
            && made_images != parts.handoff.layer_images()
            && parts.loan.give_up(guard.surface.take())
        {
            // The new surface is made at the size of the window: a resize waiting is its own.
            // The reference kept, compared with what the new surface announces.
            size = None;
            remade = true;
            parts.client.wake_loop();
            // At once to the case: it waits there for the surface ended, woken by its end.
            continue;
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
            if shared.take_reread()
                && let Some(reference) = reference.as_mut()
            {
                reread(parts, surface, reference, &mut displays);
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
        thread::park_timeout(parts.rest_bound());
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
        match self.end {
            ThreadEnd::Asked => shared.set_ended(),
            ThreadEnd::Failed(_) => shared.set_state(OutputState::Failed),
        }
        shared.set_alive(false);
        // The module follows the end at its next point of service, asked now: never by a look
        // at each lot.
        shared.ask_service();
    }
}

/// Takes the surface of the window: asks its creation once the case says `none`, takes it back
/// once made, makes the output at its size, and reads what the surface announces through
/// `displays`, kept by the thread. Never waits.
fn take_surface(
    parts: &PresentThreadParts,
    guard: &mut SurfaceGuard,
    size: &mut Option<[u32; crate::PAIR]>,
    reference: &mut Option<Capabilities>,
    displays: &mut Vec<DisplayInfo>,
    remade: &mut bool,
) -> Result<(), t3dd_base::ErrorCode> {
    let shared = &parts.shared;
    let loan = &parts.loan;
    let ask_create = || {
        if loan.ask_create() {
            shared.set_state(OutputState::Creating);
            parts.client.wake_loop();
        }
    };
    match loan.state() {
        LoanState::None => ask_create(),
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
            // The images in flight held one under the images of its layer.
            shared.set_layer_images(parts.entry.made_images());
            // What the surface announces as it is made: the reference of the reads asked by
            // `present.output.reread`, taken here, off the image, before it presents; a surface
            // made again is compared with the reference kept, a change said and counted. A
            // surface back from a resize of its layer is the same surface: nothing read.
            if reference.is_none() || core::mem::take(remade) {
                let made = Capabilities::read(surface, hdr_of(parts, displays));
                made.note(shared);
                match reference.as_mut() {
                    None => *reference = Some(made),
                    Some(kept) => {
                        // A range never read is taken from the read, never a change.
                        if kept.hdr.is_none() {
                            kept.hdr = made.hdr;
                        }
                        if kept.differs(&made) {
                            kept.take(made);
                            shared.count_change();
                            if let Some(emitter) = &parts.hdr_changed {
                                let _ = emitter.emit(kept.event_words(shared.window()));
                            }
                        }
                    }
                }
            }
            shared.set_state(OutputState::Running);
        }
        LoanState::ToDestroy | LoanState::Orphan => {
            // An older surface of the window not destroyed yet: never two on one window.
            shared.set_state(OutputState::Releasing);
            // Gone meanwhile: asked at once, never after a sleep.
            if loan.wait_with(Waiter::Presenter, thread::current()) {
                ask_create();
            }
        }
        LoanState::Lent | LoanState::Home => {}
    }
    Ok(())
}

/// What a surface and the display of its window announce, read off the image
/// (`docs/design/presentation.md` §9, `present.output.reread`): its formats with their colour
/// spaces, its modes of presentation, and the high dynamic range of the display (its headroom,
/// read by the module `window`). The range is extended when a space past the standard ones is
/// announced.
#[derive(Clone, PartialEq, Debug)]
pub(crate) struct Capabilities {
    formats: Vec<SurfaceFormat>,
    modes: Vec<PresentMode>,
    /// The range of the display; `None` while it was never read (the window on no display of
    /// the list, the list read stale): filled at the first read that succeeds, never a change.
    hdr: Option<HdrCaps>,
}

impl Capabilities {
    /// What `formats` and `modes` announce, the range of the display `hdr` when read.
    pub(crate) fn of(
        formats: &[SurfaceFormat],
        modes: &[PresentMode],
        hdr: Option<HdrCaps>,
    ) -> Self {
        Self {
            formats: formats.to_vec(),
            modes: modes.to_vec(),
            hdr,
        }
    }

    /// What `surface` announces, its display's range `hdr` when read.
    fn read(surface: &GpuSurface, hdr: Option<HdrCaps>) -> Self {
        Self::of(surface.formats(), surface.present_modes(), hdr)
    }

    /// Takes what `now` announces; a range not read keeps the one before.
    fn take(&mut self, now: Self) {
        let hdr = now.hdr.or(self.hdr);
        *self = Self { hdr, ..now };
    }

    /// Whether a space past the standard range is announced.
    pub(crate) fn extended_range(&self) -> bool {
        self.formats.iter().any(|format| {
            !matches!(
                format.color_space,
                SurfaceColorSpace::Srgb | SurfaceColorSpace::DisplayP3
            )
        })
    }

    /// Whether `other` announces something else: the formats and the modes compared as sets,
    /// their order aside; the range of the display by its values.
    pub(crate) fn differs(&self, other: &Self) -> bool {
        !same_members(&self.formats, &other.formats)
            || !same_members(&self.modes, &other.modes)
            || matches!((self.hdr, other.hdr), (Some(one), Some(other)) if one != other)
    }

    /// Writes what it counts for `present.status`.
    fn note(&self, shared: &OutputShared) {
        shared.note_capabilities(
            u32::try_from(self.formats.len()).unwrap_or(u32::MAX),
            u32::try_from(self.modes.len()).unwrap_or(u32::MAX),
        );
    }

    /// The words of `present.hdr_changed` for `window`: its slot and generation, whether the range
    /// is extended, then the bits of the headroom of its display now as a 32-bit float, 0 when the
    /// display does not say it.
    fn event_words(
        &self,
        window: t3dd_platform::WindowId,
    ) -> [u64; t3dd_command::EVENT_PAYLOAD_WORDS] {
        crate::module::event_words(
            window,
            u64::from(self.extended_range()),
            self.hdr
                .and_then(|hdr| hdr.current_headroom)
                .map_or(0, |headroom| u64::from(headroom.to_bits())),
        )
    }
}

/// Whether `a` and `b` hold the same members, their order aside.
fn same_members<T: PartialEq>(a: &[T], b: &[T]) -> bool {
    a.iter().all(|one| b.contains(one)) && b.iter().all(|one| a.contains(one))
}

/// The high dynamic range of the display of the window of `parts`, as the module `window` reads
/// it, through `displays`, kept by the thread; `None` when it is not read now (the window busy or
/// on no display of the list, the list read stale): the caller keeps what it had.
fn hdr_of(parts: &PresentThreadParts, displays: &mut Vec<DisplayInfo>) -> Option<HdrCaps> {
    let on = parts
        .client
        .window(parts.shared.window())
        .ok()
        .and_then(|view| view.on_display)?;
    if parts.client.displays().read(displays) {
        return None;
    }
    displays
        .iter()
        .find(|display| display.key == on)
        .map(|display| display.hdr)
}

/// Reads the capabilities of `surface` again (`present.output.reread`), off the image, and
/// compares them with `reference`, what it announced as it was made: changed, the surface is
/// configured again with what it has, which resolves its path anew, `present.hdr_changed` is
/// said, and what was read becomes the reference; a format it no longer announces fails the
/// output's configuration, said by the code of the card at the next image.
fn reread(
    parts: &PresentThreadParts,
    surface: &mut GpuSurface,
    reference: &mut Capabilities,
    displays: &mut Vec<DisplayInfo>,
) {
    // A display not read now keeps the range of the reference: never a change made up.
    let now = Capabilities::read(surface, hdr_of(parts, displays));
    now.note(&parts.shared);
    // A range never read before is filled by the first read that succeeds: never a change.
    if reference.hdr.is_none() {
        reference.hdr = now.hdr;
    }
    let changed = now.differs(reference);
    parts.shared.count_reread(changed);
    if !changed {
        return;
    }
    if let Some(device) = parts.access.enter()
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
    reference.take(now);
    if let Some(emitter) = &parts.hdr_changed {
        let _ = emitter.emit(reference.event_words(parts.shared.window()));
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

#[cfg(test)]
mod tests {
    use super::*;

    /// A format of `space`.
    fn format(format: TextureFormat, space: SurfaceColorSpace) -> SurfaceFormat {
        SurfaceFormat {
            format,
            color_space: space,
        }
    }

    /// The capabilities read again are compared by what they hold, never by how many: a format
    /// or a space replaced by another, a mode replaced, or the headroom of the display changed is
    /// a change; the same lists in another order are not. Fault seen failing: the counts of the
    /// formats and of the modes compared (a space replaced by another, as many, not seen).
    #[test]
    fn capabilities_are_compared_by_what_they_hold() {
        let srgb = format(SDR_FORMAT, SurfaceColorSpace::Srgb);
        let p3 = format(SDR_FORMAT, SurfaceColorSpace::DisplayP3);
        let extended = format(
            TextureFormat::Rgba16Float,
            SurfaceColorSpace::ExtendedLinearSrgb,
        );
        let modes = [PresentMode::Fifo, PresentMode::Mailbox];
        let made = Capabilities::of(&[srgb, p3], &modes, Some(HdrCaps::default()));
        assert!(
            !made.differs(&Capabilities::of(
                &[p3, srgb],
                &[PresentMode::Mailbox, PresentMode::Fifo],
                Some(HdrCaps::default())
            )),
            "the same, in another order"
        );
        let replaced = Capabilities::of(&[srgb, extended], &modes, Some(HdrCaps::default()));
        assert!(made.differs(&replaced), "a space replaced, as many");
        assert!(replaced.extended_range() && !made.extended_range());
        assert!(
            made.differs(&Capabilities::of(
                &[srgb, p3],
                &[PresentMode::Fifo, PresentMode::Immediate],
                Some(HdrCaps::default())
            )),
            "a mode replaced"
        );
        let brighter = HdrCaps {
            current_headroom: Some(2.0),
            ..HdrCaps::default()
        };
        assert!(
            made.differs(&Capabilities::of(&[srgb, p3], &modes, Some(brighter))),
            "the headroom of the display changed"
        );
        let unread = Capabilities::of(&[srgb, p3], &modes, None);
        assert!(
            !unread.differs(&Capabilities::of(&[srgb, p3], &modes, Some(brighter))),
            "a range never read is no change"
        );
    }
}
