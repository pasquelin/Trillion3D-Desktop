//! The thread of presentation of one output, `t3dd-present-<n>` (`docs/specs/P2-fenetre-carte-graphique-et-affichage/011-affichage-a-l-ecran-et-latence/017-presentation-les-fils-qui-recoit-qui-presente.md`
//! §3.6, §3.7, §3.13): it owns the surface of its window, made on the main thread and lent back
//! there for the size of its layer; it takes each notice « image submitted » and presents the
//! output by a copy, at the last moment; it ends its surface through the case of the loan, the
//! main thread destroying it, whatever the cause of its end, panic included (its guard).
//!
//! Every wait here is bounded: its park by `present.rest_wake_ms`, a net under the wakes (every
//! cause of work wakes it: an image submitted, a notice of its window, a surface given back, a
//! stop), the acquisition by its own bound. Nothing allocates in its loop once its output is made;
//! a read of the capabilities, asked by a command, is off the image.

use core::sync::atomic::Ordering;
use std::sync::Arc;
use std::thread;
use std::time::{Duration, Instant};

use t3dd_alloc::MemoryAccount;
use t3dd_base::{FrameIndex, HasErrorCode, NanoDuration};
use t3dd_gpu::{
    DeviceObject, FinalStep, GpuDevice, GpuError, GpuSurface, ImageAccess, PresentMode,
    SurfaceColorSpace, SurfaceDesc, SurfaceFormat, TextureDesc, TextureFormat, TextureId,
    TextureUsage,
};
use t3dd_module::{ServiceRequester, TopicEmitter};
use t3dd_platform::{DisplayInfo, HdrCaps, WindowClient, WindowNotice};
use t3dd_tasks::DedicatedClass;

use crate::counters::{LostReason, OutputCounters};
use crate::handoff::{CaseTake, DisplayCard, Handoff, SurfaceThread, WindowEntry};
use crate::loan::{LoanState, SurfaceLoan, Waiter};
use crate::settings::{ModeChoice, ModeReason, ResolvedMode};
use crate::source::{ClockState, LinkSettings, Missing, SignalWatch};
use crate::stage::{DrawnOutput, ImageSubmitted, OutputShared, OutputState};

/// Fixed (structure): the formats of the standard range an output asks of the surface of its
/// window, in the order it prefers them (`docs/specs/P2-fenetre-carte-graphique-et-affichage/011-affichage-a-l-ecran-et-latence/022-presentation-le-rythme-des-images.md` §3.13): 8-bit BGRA in
/// sRGB, the order of the pixels a layer of Metal takes by default; then 8-bit RGBA in sRGB,
/// which some chains give without the first. The surface is made with the first one it carries,
/// and made again with another when a read of its capabilities finds it no longer carried; the
/// output copied into it takes the same. The formats of a high range come with the profiles of
/// `present.hdr.profile` (`presentation-L3`).
pub(crate) const SDR_PREFERENCE: [SurfaceFormat; 2] = [
    SurfaceFormat {
        format: TextureFormat::Bgra8Unorm,
        color_space: SurfaceColorSpace::Srgb,
    },
    SurfaceFormat {
        format: TextureFormat::Rgba8Unorm,
        color_space: SurfaceColorSpace::Srgb,
    },
];

/// The format of the standard range the output takes among `announced`: the first of
/// `SDR_PREFERENCE` carried; `None` when none is.
pub(crate) fn sdr_format_of(announced: &[SurfaceFormat]) -> Option<SurfaceFormat> {
    SDR_PREFERENCE
        .into_iter()
        .find(|format| announced.contains(format))
}

/// Sets on `surface` of `device` the mode `choice` (`present.mode`) resolves to among the modes it
/// carries, off the image (§3.13): by `set_present_mode`, or, where the API changes no mode so,
/// by a configuration that keeps the rest. What is in service then: a mode the surface refused
/// leaves the one before, said not carried. `signal`: whether the signal of the display is read.
pub(crate) fn apply_mode(
    surface: &mut GpuSurface,
    device: &GpuDevice,
    handoff: &Handoff,
    (choice, signal): (ModeChoice, bool),
) -> ResolvedMode {
    let resolved = choice.resolve(surface.present_modes(), signal);
    // By a change of mode where the API takes one, else by a configuration that keeps the
    // rest; both refused, the mode before stays in service, said.
    let desc = SurfaceDesc {
        images: None,
        present_mode: Some(resolved.surface),
        ..handoff.surface_desc(surface.extent(), surface.format())
    };
    if surface.present_mode() != resolved.surface
        && surface.set_present_mode(resolved.surface).is_err()
        && surface.configure(device, &desc).is_err()
    {
        OutputCounters::count(&handoff.modes_refused);
    }
    // What the card says is in service, never what was asked.
    let serving = surface.present_mode();
    if serving == resolved.surface {
        resolved
    } else {
        ResolvedMode {
            mode: ModeChoice::serving(serving),
            surface: serving,
            reason: ModeReason::NotCarried,
        }
    }
}

/// What a thread of presentation is given as it starts.
pub struct PresentThreadParts {
    /// The output.
    pub shared: Arc<OutputShared>,
    /// The clock of the engine: when an image was handed over, for who follows the images.
    pub clock: t3dd_base::MonotonicClock,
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
    /// The account of the memory of its output.
    pub account: MemoryAccount,
    /// The name of its output.
    pub name: t3dd_collections::NameId,
    /// What says `present.hdr_changed`; `None` where no module emits it (the tests).
    pub hdr_changed: Option<TopicEmitter>,
    /// What says `present.mode_changed`; `None` where no module emits it (the tests).
    pub mode_changed: Option<TopicEmitter>,
    /// What asks the service of the life the thread belongs to, without a lock: a surface made
    /// with a value of `present.layer_images` that waits; `None` where no module runs it (the
    /// tests).
    pub service: Option<ServiceRequester>,
}

impl PresentThreadParts {
    /// The bound of one acquisition: `present.acquire_timeout_periods` periods of the display, at
    /// least one, both read at each use.
    pub(crate) fn acquire_bound(&self) -> NanoDuration {
        self.periods(self.shared.acquire_periods())
    }

    /// The time of `count` periods of the display, read at each use.
    fn periods(&self, count: u32) -> NanoDuration {
        NanoDuration(self.shared.period().0.saturating_mul(u64::from(count)))
    }

    /// What a presentation waits at most: its acquisition (`acquire_bound`), and a queue held
    /// (`present.queue_retry_periods` periods of the display, `present.queue_retry_pause_us` between
    /// two tries), read at each use.
    pub(crate) fn bounds(&self) -> PresentBounds {
        PresentBounds {
            acquire: self.acquire_bound(),
            queue: self.periods(self.shared.queue_retry_periods()),
            queue_pause: Duration::from_micros(self.shared.queue_retry_pause_us().into()),
        }
    }

    /// The longest the thread sleeps: `present.rest_wake_ms`, read at each turn.
    fn rest_bound(&self) -> Duration {
        Duration::from_millis(u64::from(self.shared.rest_wake_ms()))
    }
}

/// What a presentation waits at most.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct PresentBounds {
    /// Its acquisition of an image of the layer.
    pub acquire: NanoDuration,
    /// A queue another thread submits on, tried again.
    pub queue: NanoDuration,
    /// The pause between two of these tries.
    pub queue_pause: Duration,
}

/// When another image is asked for one lost on its way to the screen: at once at first, so that a
/// window at rest shows its change at its next refresh; once the losses in a row lasted the longest
/// sleep of the thread (`present.rest_wake_ms`), one per such sleep. A card that refuses every image
/// never has a scene at rest drawn at each refresh for nothing.
#[derive(Default, Debug)]
pub(crate) struct LostImages {
    /// When the first and the last of the losses in a row came; `None` once an image is presented.
    row: Option<(Instant, Instant)>,
    /// When the next image is asked, the losses having lasted.
    ask_at: Option<Instant>,
}

/// Fixed (structure): the sleeps without a loss that end a row of losses. The next image of a row put
/// off comes within two: the one it waits, and the one the thread may be in as it ends.
const QUIET_RESTS: u32 = 3;

impl LostImages {
    /// An image lost at `now`: whether another is asked at once, else at the end of `rest`.
    pub(crate) fn lost(&mut self, now: Instant, rest: Duration) -> bool {
        let since = match self.row {
            Some((since, last)) if now.duration_since(last) < rest * QUIET_RESTS => since,
            _ => now,
        };
        self.row = Some((since, now));
        if now.duration_since(since) < rest {
            return true;
        }
        self.ask_at = Some(now + rest);
        false
    }

    /// An image presented: the losses are over.
    pub(crate) fn presented(&mut self) {
        *self = Self::default();
    }

    /// Whether the image put off is asked now, once; `now` read only when one is.
    pub(crate) fn due(&mut self, now: impl FnOnce() -> Instant) -> bool {
        self.ask_at.take_if(|at| *at <= now()).is_some()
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

/// The surface a thread holds, ended as it drops, a panic included: on the main thread, given to
/// the case of the loan (`SurfaceThread::Main`), or here, the case then given back to `none`
/// (`SurfaceThread::Presenter`); the loop woken either way, which destroys the surface or
/// finishes the closing of the window.
struct SurfaceGuard {
    loan: Arc<SurfaceLoan>,
    client: WindowClient,
    surface: Option<GpuSurface>,
    on: SurfaceThread,
}

impl SurfaceGuard {
    /// Ends the surface held, as its thread of surfaces says: whether the loop has something to
    /// do for it.
    fn release(&mut self) -> bool {
        match self.on {
            SurfaceThread::Main => self.loan.give_up(self.surface.take()),
            SurfaceThread::Presenter => {
                self.loan.end_home(self.surface.take());
                true
            }
        }
    }
}

impl Drop for SurfaceGuard {
    fn drop(&mut self) {
        if self.release() {
            self.client.wake_loop();
        }
    }
}

/// Runs the thread of presentation until it is asked to stop (`stop`), its window closes, or an
/// error ends it; `pose_class` poses a class of `present.thread_class` on this thread, at a turn
/// without an image waiting, when the one asked is not the one it holds.
pub fn run(
    parts: &PresentThreadParts,
    stop: &dyn Fn() -> bool,
    pose_class: &dyn Fn(DedicatedClass),
) -> ThreadEnd {
    let shared = &parts.shared;
    shared.set_thread(thread::current());
    parts.entry.presented_by(thread::current());
    // Declared before the guard of the surface, dropped after it: the surface goes to the main
    // thread first, then the output and the state, on a panic too.
    let mut ending = OutputEnding {
        parts,
        end: ThreadEnd::Failed(crate::codes::THREAD_PANICKED),
    };
    let on = parts.handoff.surface_thread();
    let mut guard = SurfaceGuard {
        loan: Arc::clone(&parts.loan),
        client: parts.client.clone(),
        surface: None,
        on,
    };
    let mut kept = SurfaceKept::default();
    let mut asked_size: Option<[u32; crate::PAIR]> = None;
    let mut last_read = Instant::now();
    let mut lent_while_waiting = false;
    // The version of the list of the displays last looked at, and whether the range of the
    // display of the window waits to be read: one load a turn; another version, or another
    // display given the window (`WindowEntry::take_other_display`), makes it wait, and its read
    // reads the capabilities when that range changed (§3.13, the profile read again at each
    // change of display or of headroom). A read the card refused, or a device away, is tried
    // again only after `rest_bound` (`retry_at`), or at the next move of the version or of the
    // display: never at each image.
    let mut watch = RangeWatch::new(parts.client.displays().version());
    // What a read of the capabilities is written into, kept from one read to the next: its
    // lists grow to the formats and modes of the surface once, then are written in place.
    let mut scratch = Capabilities::of(&[], &[], None);
    // The mode `present.mode` named when it was last set on the surface: set again when the
    // setting changes, and on each surface taken.
    let mut mode_set: Option<(ModeChoice, bool)> = None;
    let mut signal = SignalFollower::default();
    let mut lost = LostImages::default();
    shared.set_alive(true);
    let end = loop {
        #[cfg(test)]
        shared.turns.fetch_add(1, Ordering::Relaxed);
        if stop() || parts.loan.wanted_back() {
            break ThreadEnd::Asked;
        }
        if guard.surface.is_none() {
            // Before the surface is made, with its link: what the link is to be.
            signal.set_link(parts);
            match take_surface(parts, &mut guard, &mut kept) {
                Ok(true) => {
                    mode_set = None;
                    signal.follow_new(parts);
                }
                Ok(false) => {}
                Err(code) => break ThreadEnd::Failed(code),
            }
        }
        let notices = parts.entry.notices.get();
        // Whether the window is hidden is written by the main thread itself, before it asks an
        // image (`WindowEntry::occluded`): only the sizes are this thread's.
        while let Some(notice) = notices.and_then(|ring| ring.pop()) {
            if let WindowNotice::Resized { size_px, .. } = notice {
                asked_size = Some(size_px);
            }
        }
        // A turn woken by something else than an image: no image waits at its start.
        if remake_due(parts, &mut guard, &mut kept) {
            continue;
        }
        if let Some(surface) = guard.surface.take() {
            match asked_size.take() {
                // A size of nothing is never asked of the card: the output waits for a size.
                Some(asked) if Some(asked) != kept.size && asked.iter().all(|side| *side > 0) => {
                    kept.size = Some(asked);
                    match on {
                        SurfaceThread::Main => {
                            // The notices waiting stay in their ring, answered at the return:
                            // presented late, or lost when their output was made again.
                            lent_while_waiting = shared.in_flight.waiting() > 0;
                            parts.loan.lend_for_resize(surface, asked);
                            parts.client.wake_loop();
                        }
                        // Made again here, at the size asked, off the image, never waiting for
                        // the card (the chain before retires).
                        SurfaceThread::Presenter => {
                            let surface = guard.surface.insert(surface);
                            if let Err(code) = settle(parts, surface, &mut kept) {
                                break ThreadEnd::Failed(code);
                            }
                        }
                    }
                }
                _ => guard.surface = Some(surface),
            }
        }
        if let Some(surface) = guard.surface.as_mut() {
            // Asked by `present.output.reread`, or the list of the displays written again since
            // the last look (a display, a cadence, a headroom), or another display given the
            // window: read at the same point, off the image, before the images waiting.
            let asked = shared.take_reread();
            let range_now = watch.due(parts.client.displays().version(), &parts.entry);
            if (asked || range_now)
                && let Some(reference) = kept.reference.as_mut()
            {
                let range = hdr_of(parts, &mut kept.displays);
                // The displays alone moved and the range of the window's own display is the one
                // held (another display changed): nothing more is read.
                let needed = asked || range.differs_from(reference);
                let read = if needed {
                    reread(parts, surface, reference, &mut scratch, range.caps())
                } else {
                    Ok(ReadEnd::Same)
                };
                match read {
                    // Not reachable, or the system refused to say what the surface carries: the
                    // command fails on a refusal and asks again when the device is away; a read
                    // of the displays alone waits `rest_bound`, never a failure of the output.
                    Ok(ReadEnd::DeviceAway | ReadEnd::Refused(_)) if range_now && !asked => {
                        watch.wait(parts.rest_bound());
                    }
                    Ok(ReadEnd::Refused(code)) if asked => break ThreadEnd::Failed(code),
                    Ok(ReadEnd::DeviceAway | ReadEnd::Refused(_)) => {
                        shared.rearm_reread();
                    }
                    Ok(end) => {
                        // Configured again: its mode set again among the modes read.
                        if end == ReadEnd::Configured {
                            mode_set = None;
                        }
                        // The range read (or the window on no display of the list): nothing
                        // waits. A window written by the loop, or a list read stale, waits for a
                        // next turn.
                        if range != RangeRead::NotNow {
                            watch.read();
                        }
                    }
                    // A format no longer carried, a configuration or an output refused: a
                    // failure of the output, whatever asked the read.
                    Err(code) => break ThreadEnd::Failed(code),
                }
            }
            let awaited = signal.follow(parts, surface);
            // `present.mode` set on the surface when it changed, or on a surface taken or
            // configured again, or when the signal of the display came or was lost: off the image,
            // before the images waiting.
            let choice = (shared.mode_choice(), awaited);
            if mode_set != Some(choice)
                && let Some(device) = parts.access.enter()
            {
                mode_set = Some(choice);
                let resolved = apply_mode(surface, &device, &parts.handoff, choice);
                if shared.note_mode(resolved)
                    && let Some(emitter) = &parts.mode_changed
                {
                    let _ = emitter.emit(crate::module::event_words(
                        shared.window(),
                        u64::from(resolved.mode.byte()),
                        u64::from(resolved.reason.byte()),
                    ));
                }
            }
            while signal.gives_an_image(parts)
                && let Some(notice) = shared.next_notice()
            {
                let image = notice.image.0;
                let mut hand = NoticeInHand {
                    shared,
                    presented: None,
                };
                let presented = present_one(parts, surface, notice, &mut lost);
                signal.image_taken();
                if presented.is_some() {
                    shared.events.note_presented(image, &parts.clock);
                    if lent_while_waiting {
                        OutputCounters::count(&shared.counters.loan_delayed);
                    }
                }
                hand.presented = presented;
            }
            shared.events.note_shown(surface.presented_times());
            lent_while_waiting = false;
            // While it presents, the displays are read again only where no notice of the
            // system says a display plugged (`window.display.poll_ms`, §3.8 point 4); never at
            // rest. Where a notice is read, nothing: its cost is one load a turn.
            if polls_displays(
                parts.handoff.display_poll_ms(),
                parts.client.displays().notified(),
                || last_read.elapsed(),
            ) {
                last_read = Instant::now();
                let _ = parts.client.request_display_reread();
            }
        }
        // The images waiting presented, none waits: the turns a producer wakes, an image waiting
        // at each start, never hold a remake back.
        if remake_due(parts, &mut guard, &mut kept) {
            continue;
        }
        class_due(parts, pose_class);
        if lost.due(Instant::now) {
            shared.ask_image();
        }
        signal.set_link(parts);
        thread::park_timeout(signal.sleep(parts, guard.surface.is_some()));
    };
    ending.end = end;
    drop(guard);
    end
}

/// The signal of the display of an output, as its thread of presentation follows it through the link
/// of its surface.
#[derive(Default, Debug)]
struct SignalFollower {
    watch: SignalWatch,
    /// Whether the last update, or the miss of one, lets an image leave that did not yet.
    image: bool,
    /// How many times the link was asked anew (`LinkSettings`).
    renewals: u8,
    /// Whether the window was hidden at the last turn.
    hidden: bool,
}

impl SignalFollower {
    /// Asks the main thread to set the link as the output is now: at rest, or its window hidden, it
    /// is paused, unless an image waits for the display.
    fn set_link(&self, parts: &PresentThreadParts) {
        let shared = &parts.shared;
        let settings = LinkSettings::new(
            !Self::awaited(parts),
            shared.in_flight_limit(),
            shared.period(),
            self.renewals,
        );
        if parts.entry.link.want(settings) {
            parts.client.wake_loop();
        }
    }

    /// Whether a signal of the display is awaited.
    fn awaited(parts: &PresentThreadParts) -> bool {
        let shared = &parts.shared;
        !shared.hidden_paused(&parts.entry) && (!shared.resting() || shared.in_flight.waiting() > 0)
    }

    /// Takes the path of the clock of the surface just taken: made, or back from a resize. A signal
    /// lost before stays lost until an update comes, and the misses in a row go on: a window resized
    /// without rest, its signal gone, is never frozen by it.
    fn follow_new(&mut self, parts: &PresentThreadParts) {
        self.image = false;
        let link = &parts.entry.link;
        let clock = if link.made() {
            match parts.shared.clock() {
                ClockState::SignalLost => ClockState::SignalLost,
                _ => ClockState::Signal,
            }
        } else if link.refused().is_some() {
            ClockState::LinkRefused
        } else {
            ClockState::NoSignalPath
        };
        parts.shared.set_clock(clock);
    }

    /// Reads the newest update of the link of `surface`, first of its turn, and says it to the
    /// stage; one that does not come is missed, and one image goes on without it; missed too often in
    /// a row, the path is lost: the timer takes the output until the next update, and the link is asked
    /// anew, once; and once more when the window comes back in sight, its signal still lost. Whether
    /// the signal of the display is read.
    fn follow(&mut self, parts: &PresentThreadParts, surface: &mut GpuSurface) -> bool {
        if !parts.entry.link.made() {
            return false;
        }
        let shared = &parts.shared;
        let hidden = shared.hidden_paused(&parts.entry);
        let back = core::mem::replace(&mut self.hidden, hidden) && !hidden;
        if let Some(update) = surface.link_update() {
            self.watch.restart();
            self.image = true;
            // The time first: an image due by the signal never aims at the one of a lost signal.
            shared.signal(update.target_display);
            shared.set_clock(ClockState::Signal);
        } else if shared.clock() == ClockState::Signal {
            let (bound, most) = shared.signal_bounds();
            if !Self::awaited(parts) {
                self.watch.restart();
            } else {
                match self.watch.look(Instant::now(), bound, most) {
                    Missing::NotYet => {}
                    Missing::Missed => {
                        OutputCounters::count(&shared.counters.signal_missed);
                        self.image = true;
                        shared.signal(parts.clock.now().saturating_add(shared.period()));
                    }
                    Missing::Lost => {
                        OutputCounters::count(&shared.counters.signal_missed);
                        shared.set_clock(ClockState::SignalLost);
                        self.renew_link();
                    }
                }
            }
        } else if back {
            self.renew_link();
        }
        shared.clock() == ClockState::Signal
    }

    /// Asks the link anew, at the next `set_link`.
    fn renew_link(&mut self) {
        self.renewals = self.renewals.wrapping_add(1);
    }

    /// Whether an image can be presented now: under the signal, the one its update gave, awaited;
    /// hidden, no update may come, and no image waits for one.
    fn gives_an_image(&self, parts: &PresentThreadParts) -> bool {
        self.image
            || parts.shared.clock() != ClockState::Signal
            || parts.shared.hidden_paused(&parts.entry)
    }

    /// The image of the update went with the one presented, or lost.
    fn image_taken(&mut self) {
        self.image = false;
    }

    /// How long the thread sleeps: until an awaited signal is missed, at most
    /// `present.rest_wake_ms`; at rest, or while it does not hold its surface (`held`), whose link it
    /// cannot read, nothing is awaited.
    fn sleep(&mut self, parts: &PresentThreadParts, held: bool) -> Duration {
        let shared = &parts.shared;
        let rest = parts.rest_bound();
        if !held || shared.clock() != ClockState::Signal || !Self::awaited(parts) {
            return rest;
        }
        let (bound, _) = shared.signal_bounds();
        self.watch.left(Instant::now(), bound).min(rest)
    }
}

/// Ends the surface held where it was made with other images of its layer than those asked now
/// (`present.images_in_flight` changed), at a point without an image waiting, the safe point:
/// whether it was ended. The new one is made at the size of the window (a resize waiting is its
/// own), its capabilities read again from it and compared with the reference kept; the turn goes
/// at once to the case, which waits there for the surface ended, woken by its end. No allocation.
fn remake_due(
    parts: &PresentThreadParts,
    guard: &mut SurfaceGuard,
    kept: &mut SurfaceKept,
) -> bool {
    let made_images = parts.entry.made_images();
    if guard.surface.is_some()
        && parts.shared.in_flight.waiting() == 0
        && made_images != 0
        && made_images != parts.handoff.layer_images()
        && guard.release()
    {
        kept.size = None;
        kept.remade = true;
        parts.client.wake_loop();
        return true;
    }
    false
}

/// Poses on this thread, by `pose_class`, the class of `present.thread_class` the module asks
/// (`Handoff::thread_class`) when it is not the one the thread holds, at a point without an image
/// waiting, the safe point: the thread goes on, its surface, its output and its stage kept, no
/// image lost. Then writes the class it holds, and asks the service of the module
/// when a value waits for the threads. One load and a comparison otherwise.
fn class_due(parts: &PresentThreadParts, pose_class: &dyn Fn(DedicatedClass)) {
    let asked = parts.handoff.thread_class_rank();
    if asked == parts.shared.class_posed_rank() || parts.shared.in_flight.waiting() != 0 {
        return;
    }
    pose_class(crate::settings::class_of_rank(asked));
    parts.shared.set_class_posed(asked);
    parts
        .handoff
        .class_posed_with(asked, parts.service.as_ref());
}

/// Whether a thread that presents asks the displays read again now: every `poll_ms` (0, never),
/// `since` the last ask, and only where the system gives no notice of a display plugged
/// (`notified`), which reads them itself (`docs/specs/P2-fenetre-carte-graphique-et-affichage/011-affichage-a-l-ecran-et-latence/018-presentation-la-fenetre.md` §3.8 point 4). The clock
/// is read last, only when a poll may be due.
fn polls_displays(poll_ms: u64, notified: bool, since: impl FnOnce() -> Duration) -> bool {
    let poll = Duration::from_millis(poll_ms);
    !notified && !poll.is_zero() && since() >= poll
}

/// The notice the thread presents: handled as this drops, on a panic too, so that no output of the
/// device waits for an image nobody presents any more.
struct NoticeInHand<'a> {
    shared: &'a OutputShared,
    /// What its presentation gave; `None` until then, and when it is lost.
    presented: Option<u64>,
}

impl Drop for NoticeInHand<'_> {
    fn drop(&mut self) {
        self.shared.in_flight.notice_handled(self.presented);
        self.shared.wake_held_stage();
    }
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
        shared.let_notices_go();
        // No hold of the window is parked for a thread that ended: the line lets go the one it
        // parked at its next batch, asked now.
        self.parts.entry.presenter_ended(thread::current().id());
        if self.parts.handoff.surface_thread() == SurfaceThread::Presenter {
            self.parts.client.wake_loop();
        }
        // The module follows the end at its next point of service, asked now: never by a look
        // at each lot.
        shared.ask_service();
    }
}

/// What the thread keeps of the surfaces of its window from one to the next: the size of the
/// output, what the surface announced as it was made (the reference a read asked by a command
/// compares with), the list of the displays kept across its reads, and whether the surface to
/// come is made again (its capabilities compared), not lent back.
#[derive(Default)]
struct SurfaceKept {
    size: Option<[u32; crate::PAIR]>,
    reference: Option<Capabilities>,
    displays: Vec<DisplayInfo>,
    remade: bool,
}

/// Takes the surface of the window: asks its creation once the case says `none`, takes it back
/// once made, makes the output at its size and in its format, and reads what the surface
/// announces through `displays`, kept by the thread. Never waits. Whether a surface was taken.
fn take_surface(
    parts: &PresentThreadParts,
    guard: &mut SurfaceGuard,
    kept: &mut SurfaceKept,
) -> Result<bool, t3dd_base::ErrorCode> {
    let shared = &parts.shared;
    let loan = &parts.loan;
    let ask_create = || {
        if loan.ask_create() {
            shared.set_state(OutputState::Creating);
            parts.client.wake_loop();
        }
    };
    if parts.handoff.surface_thread() == SurfaceThread::Presenter {
        return make_here(parts, guard, kept);
    }
    match loan.state() {
        LoanState::None => ask_create(),
        LoanState::Returned => {
            let Some(surface) = loan.take_back() else {
                return if loan.creation_failed() {
                    Err(crate::codes::SURFACE_REFUSED)
                } else {
                    Ok(false)
                };
            };
            // In the guard before any step that may fail: a failure gives it to the main thread,
            // which ends it there, never on this thread.
            let surface = guard.surface.insert(surface);
            settle(parts, surface, kept)?;
            return Ok(true);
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
    Ok(false)
}

/// Makes the surface of the window on this thread (`SurfaceThread::Presenter`): once the case
/// says `none`, taken by an exchange to `home`, from the hold of the window the line parked and at
/// the size the window has, then settles it (`settle`). An older surface of the window still held
/// by a thread that ends: waits for it, woken by its end, never two on one window. Never waits
/// otherwise; nothing made while the window closes, before the line parked a hold, or while the
/// window has no size. Whether a surface was made.
///
/// # Errors
///
/// `present.surface_refused` when the card made none; what settling it refused.
fn make_here(
    parts: &PresentThreadParts,
    guard: &mut SurfaceGuard,
    kept: &mut SurfaceKept,
) -> Result<bool, t3dd_base::ErrorCode> {
    let shared = &parts.shared;
    let loan = &parts.loan;
    // An older surface of the window, held by a thread that ends: never two on one window; woken
    // by its end, or made at once when it went meanwhile.
    if loan.state() != LoanState::None {
        shared.set_state(OutputState::Releasing);
        if !loan.wait_with(Waiter::Presenter, thread::current()) {
            return Ok(false);
        }
    }
    if loan.wanted_back() {
        return Ok(false);
    }
    shared.set_state(OutputState::Creating);
    // The case, with the hold of the window the line parks at its batch, which then wakes this
    // thread.
    let hold = match parts.entry.take_case_and_hold() {
        CaseTake::Taken(hold) => hold,
        // The batch that parks it is asked now: the loop may rest, nothing else asking one.
        CaseTake::NoHold => {
            parts.client.wake_loop();
            return Ok(false);
        }
        CaseTake::Busy => return Ok(false),
    };
    let window = match parts.client.window(shared.window()) {
        // Written by the loop now: read again once its next batch, asked here, wakes this thread,
        // never at the end of its sleep.
        Err(error) if error.code() == t3dd_platform::codes::BUSY => {
            parts.entry.give_case_back(hold);
            parts.client.wake_loop();
            return Ok(false);
        }
        read => read.ok(),
    };
    let sized = window
        .as_ref()
        .filter(|view| view.size_px.iter().all(|side| *side > 0));
    let (Some(view), Some(device)) = (sized, parts.access.enter()) else {
        // No size yet (its notice wakes this thread), or no device: both back for the next turn.
        parts.entry.give_case_and_hold_back(hold);
        return Ok(false);
    };
    // A clone of the hold for each format tried, the one taken let go once made: the main thread
    // and the surface hold the window then.
    let made = parts
        .handoff
        .make_window_surface(&device, view.size_px, || Some(hold.clone()));
    drop(hold);
    // The surface holds the window now, the hold taken let go: the holders the line wrote while
    // it was made are written again at its next batch.
    parts.entry.holders_changed();
    let Some((surface, images)) = made else {
        loan.end_home(None);
        return Err(crate::codes::SURFACE_REFUSED);
    };
    parts
        .entry
        .note_made(images, DisplayCard::read(&device, view.on_display));
    drop(device);
    let surface = guard.surface.insert(surface);
    settle(parts, surface, kept)?;
    // The line writes `presenting` for the commands at its next batch.
    parts.client.wake_loop();
    Ok(true)
}

/// Settles a surface taken: made again at the size asked (back from a resize), the output made
/// at its size and in its format, the images in flight held under the images of its layer, its
/// capabilities read as the reference of `present.output.reread` when it is made or made again;
/// then the output runs. Off the image, never waiting for the card.
fn settle(
    parts: &PresentThreadParts,
    surface: &mut GpuSurface,
    kept: &mut SurfaceKept,
) -> Result<(), t3dd_base::ErrorCode> {
    let shared = &parts.shared;
    let device = parts
        .access
        .enter()
        .ok_or(t3dd_gpu::codes::DEVICE_UNWATCHED)?;
    // Back from a resize of its layer: the chain follows at the size asked, off the image, never
    // waiting for the card (the chain before retires).
    if let Some(asked) = kept.size
        && asked != surface.extent()
    {
        surface
            .recreate(&device, asked)
            .map_err(|error| error.code())?;
    }
    let extent = surface.extent();
    kept.size = Some(extent);
    let format = surface.format().format;
    if parts.shared.output().is_none_or(|(_, made)| made != extent)
        || parts.shared.output_format() != Some(format)
    {
        make_output(parts, &device, extent, format).map_err(|error| error.code())?;
    }
    // The images in flight held one under the images of its layer.
    let made_images = parts.entry.made_images();
    shared.set_layer_images(made_images);
    // Made with a value of `present.layer_images` that waits: the module looks whether every
    // surface is.
    parts
        .handoff
        .surface_made_with(made_images, parts.service.as_ref());
    // What the surface announces as it is made: the reference of the reads asked by
    // `present.output.reread`, taken here, off the image, before it presents; a surface made
    // again is compared with the reference kept, a change said and counted. A surface back from
    // a resize of its layer is the same surface: nothing read.
    if kept.reference.is_none() || core::mem::take(&mut kept.remade) {
        let range = hdr_of(parts, &mut kept.displays);
        // Not read now (a new window the loop writes): read at a next turn.
        if range == RangeRead::NotNow {
            parts.entry.note_other_display();
        }
        let mut made = Capabilities::read(surface, range.caps());
        made.note(shared);
        match kept.reference.as_mut() {
            None => kept.reference = Some(made),
            Some(reference) => {
                // A range never read is taken from the read, never a change.
                if reference.hdr.is_none() {
                    reference.hdr = made.hdr;
                }
                if reference.differs(&made) {
                    reference.take_from(&mut made);
                    shared.count_reread(true);
                    say_hdr_changed(parts, reference);
                }
            }
        }
    }
    // Made, or made again: it shows nothing drawn for it, and at rest nothing else asks an image.
    shared.ask_image();
    shared.set_state(OutputState::Running);
    Ok(())
}

/// What a surface and the display of its window announce, read off the image
/// (`docs/specs/P2-fenetre-carte-graphique-et-affichage/011-affichage-a-l-ecran-et-latence/026-presentation-surface-de-commande.md` §9, `present.output.reread`): its formats with their colour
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

    /// Writes what `surface` announces into its lists, kept: no allocation once they hold as many
    /// formats and modes as the surface; the range of its display `hdr` when read.
    fn read_from(&mut self, surface: &GpuSurface, hdr: Option<HdrCaps>) {
        self.formats.clear();
        self.formats.extend_from_slice(surface.formats());
        self.modes.clear();
        self.modes.extend_from_slice(surface.present_modes());
        self.hdr = hdr;
    }

    /// Takes what `now` announces by exchanging their lists, `now` left with the lists before to
    /// write into next; a range not read keeps the one before.
    fn take_from(&mut self, now: &mut Self) {
        core::mem::swap(&mut self.formats, &mut now.formats);
        core::mem::swap(&mut self.modes, &mut now.modes);
        self.hdr = now.hdr.or(self.hdr);
    }

    /// Whether `other` announces the same formats and modes, compared as sets, their order aside.
    fn same_set(&self, other: &Self) -> bool {
        same_members(&self.formats, &other.formats) && same_members(&self.modes, &other.modes)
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
        !self.same_set(other) || self.range_differs(other)
    }

    /// Whether both say the range of the display and `other` says another, compared by its bits
    /// (`HdrCaps::same_as`): a range not read is never a change.
    fn range_differs(&self, other: &Self) -> bool {
        matches!((self.hdr, other.hdr), (Some(one), Some(other)) if !one.same_as(&other))
    }

    /// Writes what it counts for `present.status`.
    fn note(&self, shared: &OutputShared) {
        shared.note_capabilities(
            t3dd_base::saturated_u32(self.formats.len()),
            t3dd_base::saturated_u32(self.modes.len()),
        );
    }

    /// The words of `present.hdr_changed` for `window`: its slot and generation, whether the range
    /// is extended, then the bits of the headroom of its display now as a 32-bit float, 0 when the
    /// display does not say it.
    fn event_words(&self, window: t3dd_platform::WindowId) -> t3dd_command::EventPayload {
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

/// What the thread of presentation watches of the display of its window: the version of the list
/// of the displays it last looked at, whether a read of the range of its display waits, and the
/// instant before which a refused read is not tried again.
#[derive(Debug)]
pub(crate) struct RangeWatch {
    seen: u64,
    due: bool,
    retry_at: Option<Instant>,
}

impl RangeWatch {
    /// A watch that has seen the version `version`, nothing waiting.
    pub(crate) fn new(version: u64) -> Self {
        Self {
            seen: version,
            due: false,
            retry_at: None,
        }
    }

    /// Whether the range is to be read now, the list at `version`: another version, or another
    /// display given the window by `entry`, makes a read wait, the two looked at together (one
    /// read for both, the flag never left for a next turn); a read refused waits its delay, which
    /// only another change shortens. One load at rest, and the flag exchanged only when a plain
    /// load sees it raised.
    pub(crate) fn due(&mut self, version: u64, entry: &crate::handoff::WindowEntry) -> bool {
        let moved = version != self.seen;
        let other = entry.take_other_display();
        if moved | other {
            self.seen = version;
            self.due = true;
            self.retry_at = None;
        }
        self.due && self.retry_at.is_none_or(|at| Instant::now() >= at)
    }

    /// The range read: nothing waits.
    pub(crate) fn read(&mut self) {
        self.due = false;
    }

    /// The read refused: tried again after `rest`, or at the next change.
    pub(crate) fn wait(&mut self, rest: Duration) {
        self.retry_at = Some(Instant::now() + rest);
    }
}

/// How the high dynamic range of the display of a window was read.
#[derive(Clone, Copy, PartialEq, Debug)]
pub(crate) enum RangeRead {
    /// The range of the display the system gives the window.
    Read(HdrCaps),
    /// The window is on no display of the list, or gone: nothing to follow until it moves.
    NoDisplay,
    /// Not read now (the window written by the loop as it was read, the list read stale): read
    /// again at a next turn.
    NotNow,
}

impl RangeRead {
    /// Whether the range read differs from the one `reference` holds, by its bits, or `reference`
    /// holds none: what makes the capabilities read again.
    pub(crate) fn differs_from(self, reference: &Capabilities) -> bool {
        matches!(self, Self::Read(now) if reference.hdr.is_none_or(|kept| !now.same_as(&kept)))
    }

    /// The range read, when one was.
    pub(crate) fn caps(self) -> Option<HdrCaps> {
        match self {
            Self::Read(hdr) => Some(hdr),
            Self::NoDisplay | Self::NotNow => None,
        }
    }
}

/// The high dynamic range of the display of the window of `parts`, as the module `window` reads
/// it, through `displays`, kept by the thread: the display of the window read alone, without its
/// title, and the list into `displays`, which allocates nothing once it holds the displays.
pub(crate) fn hdr_of(parts: &PresentThreadParts, displays: &mut Vec<DisplayInfo>) -> RangeRead {
    let on = match parts.client.window_display(parts.shared.window()) {
        Ok(on) => on,
        Err(error) if error.code() == t3dd_platform::codes::BUSY => return RangeRead::NotNow,
        Err(_) => return RangeRead::NoDisplay,
    };
    let Some(on) = on else {
        return RangeRead::NoDisplay;
    };
    if parts.client.displays().read(displays) {
        return RangeRead::NotNow;
    }
    displays
        .iter()
        .find(|display| display.key == on)
        .map_or(RangeRead::NoDisplay, |display| RangeRead::Read(display.hdr))
}

/// What a read of the capabilities did.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(crate) enum ReadEnd {
    /// Nothing changed.
    Same,
    /// Only the range of the display changed (its brightness, or another display of the same
    /// formats): taken and said, the surface kept as it is.
    RangeChanged,
    /// The formats or the modes changed: the surface configured again.
    Configured,
    /// The device not reachable now: nothing read.
    DeviceAway,
    /// The system refused to say what the surface carries (its code): nothing read.
    Refused(t3dd_base::ErrorCode),
}

/// Reads the capabilities of `surface` again, off the image: asks the system again what the
/// surface carries (`GpuSurface::reread_capabilities`), written into `scratch`, kept by the
/// thread, then compares it with `reference`, what it announced as it was made. Only the range
/// of the display changed (`hdr`, compared by its bits): the reference takes it, the change is
/// counted and `present.hdr_changed` said, the surface kept as it is. The formats or the modes
/// changed: the surface is configured again with the first format of the standard range it still
/// carries (`SDR_PREFERENCE`), its output made again in that format when it changes, its mode set
/// again at the next turn, `present.hdr_changed` said, and what was read becomes the reference.
///
/// # Errors
///
/// What the card refused of the configuration or of the output; `present.format_not_carried`
/// when the surface carries no format of the standard range. A refused read is no error
/// (`ReadEnd::Refused`): the caller decides what it costs.
pub(crate) fn reread(
    parts: &PresentThreadParts,
    surface: &mut GpuSurface,
    reference: &mut Capabilities,
    scratch: &mut Capabilities,
    hdr: Option<HdrCaps>,
) -> Result<ReadEnd, t3dd_base::ErrorCode> {
    let Some(device) = parts.access.enter() else {
        return Ok(ReadEnd::DeviceAway);
    };
    #[cfg(test)]
    parts.shared.read_attempts.fetch_add(1, Ordering::Relaxed);
    #[cfg(test)]
    let fault = parts.shared.read_fault();
    #[cfg(test)]
    if fault == crate::stage::ReadFault::Refused {
        return Ok(ReadEnd::Refused(t3dd_gpu::codes::DEVICE_UNWATCHED));
    }
    if let Err(error) = surface.reread_capabilities(&device) {
        return Ok(ReadEnd::Refused(error.code()));
    }
    // A display not read now keeps the range of the reference: never a change made up.
    scratch.read_from(surface, hdr);
    #[cfg(test)]
    if fault == crate::stage::ReadFault::NoStandardFormat {
        scratch.formats.clear();
    }
    scratch.note(&parts.shared);
    // A range never read before is filled by the first read that succeeds: never a change.
    if reference.hdr.is_none() {
        reference.hdr = scratch.hdr;
    }
    let same_set = reference.same_set(scratch);
    let range_moved = scratch.range_differs(reference);
    parts.shared.count_reread(!same_set || range_moved);
    if same_set {
        if !range_moved {
            return Ok(ReadEnd::Same);
        }
        reference.hdr = scratch.hdr;
        say_hdr_changed(parts, reference);
        return Ok(ReadEnd::RangeChanged);
    }
    let format = sdr_format_of(&scratch.formats).ok_or(crate::codes::FORMAT_NOT_CARRIED)?;
    let extent = surface.extent();
    // The mode left to the realization here, set again at the next turn among the modes read.
    let desc = SurfaceDesc {
        images: None,
        ..parts.handoff.surface_desc(extent, format)
    };
    #[cfg(test)]
    parts.shared.configures.fetch_add(1, Ordering::Relaxed);
    surface
        .configure(&device, &desc)
        .map_err(|error| error.code())?;
    if parts.shared.output_format() != Some(format.format) {
        make_output(parts, &device, extent, format.format).map_err(|error| error.code())?;
    }
    reference.take_from(scratch);
    say_hdr_changed(parts, reference);
    // Configured again, it shows nothing drawn for it (`settle`).
    parts.shared.ask_image();
    Ok(ReadEnd::Configured)
}

/// Says `present.hdr_changed` for the window of `parts`, with what `now` announces.
fn say_hdr_changed(parts: &PresentThreadParts, now: &Capabilities) {
    if let Some(emitter) = &parts.hdr_changed {
        let _ = emitter.emit(now.event_words(parts.shared.window()));
    }
}

/// Makes the output of `extent` in `format`, the format of the surface it is copied into, the one
/// before given back.
fn make_output(
    parts: &PresentThreadParts,
    device: &GpuDevice,
    extent: [u32; crate::PAIR],
    format: TextureFormat,
) -> Result<(), GpuError> {
    if let Some((before, _)) = parts.shared.output() {
        parts.shared.set_output(None);
        device.destroy(DeviceObject::Texture(before))?;
    }
    let output: TextureId = device.create_texture(
        &TextureDesc::one_level(
            extent,
            format,
            // Filled by the copy of the image shown, or drawn by a final pass.
            TextureUsage::COPY_SOURCE
                .with(TextureUsage::COPY_DESTINATION)
                .with(TextureUsage::RENDER_TARGET),
            parts.account,
            parts.name,
        ),
        None,
    )?;
    parts.shared.set_output(Some((output, extent, format)));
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
    make_output(parts, device, extent, SDR_PREFERENCE[0].format)
        .unwrap_or_else(|error| panic!("an output: {error}"));
    *made = parts.shared.output().map(|(output, _)| output);
}

/// Presents the image of `notice` on `surface`: the value of the main queue its presentation
/// signals, or `None` when it was not presented, counted; another image is then asked in its place,
/// as `lost` says.
pub(crate) fn present_one(
    parts: &PresentThreadParts,
    surface: &mut GpuSurface,
    notice: ImageSubmitted,
    lost: &mut LostImages,
) -> Option<u64> {
    let counters = &parts.shared.counters;
    #[cfg(test)]
    assert!(!parts.shared.take_panic(), "a panic asked by a test");
    let Some(drawn) = notice.shown else {
        OutputCounters::count(&counters.empty);
        return None;
    };
    let Some(device) = parts.access.enter() else {
        counters.lose(LostReason::DeviceEnded);
        return None;
    };
    // Made again since (a resize, another format): the output there now has received nothing, and
    // the one drawn into does not have the size of the surface.
    let presented = if parts.shared.output().map(|(output, _)| output) != Some(drawn.texture) {
        counters.lose(LostReason::Recreating);
        None
    } else {
        present_output(
            surface,
            &device,
            notice.image,
            drawn,
            parts.bounds(),
            counters,
        )
    };
    let shared = &parts.shared;
    let again = if presented.is_some() {
        counters.note_presented(notice.stage, notice.image.0);
        lost.presented();
        // The stage first: a new one never comes with a number of the one before.
        let stage = shared.stage.load(Ordering::Acquire);
        let begun = (stage, shared.image.load(Ordering::Relaxed));
        shared
            .painted
            .presented(drawn.texture, (notice.stage, notice.image.0), begun)
    } else {
        // At rest nothing else would, and the window would keep what it showed. The one place an
        // image lost here is asked again, whether a pass or the painter of the window drew it.
        lost.lost(Instant::now(), parts.rest_bound())
    };
    if again {
        shared.ask_image();
    }
    presented
}

/// Presents `output` on `surface` of `device` for the image `frame`, by a copy at the last
/// moment that starts from what its graph left it in, its waits bounded by `bounds`: the
/// value of the main queue its presentation signals, or `None` when it was not presented, counted
/// in `counters`
/// (`docs/specs/P2-fenetre-carte-graphique-et-affichage/011-affichage-a-l-ecran-et-latence/018-presentation-la-fenetre.md`
/// §3.7, `stale_layer_image_is_replaced_once`). An image of the layer that no longer fits it (held
/// from before a change of the layer, or made before it and delivered after it) is let go by the
/// card, counted `stale_images`, and replaced once in the same turn, by one bounded acquisition:
/// never twice; a replacement that does not fit either is the image lost `Recreating`, the turn
/// after the surface made again presenting. A queue another thread submits on refuses the
/// presentation, and the surface keeps the image: acquired again at once and tried again, until
/// the bound of the queue. No allocation.
pub fn present_output(
    surface: &mut GpuSurface,
    device: &GpuDevice,
    frame: FrameIndex,
    output: DrawnOutput,
    bounds: PresentBounds,
    counters: &OutputCounters,
) -> Option<u64> {
    let mut replaced = false;
    let mut held_since: Option<Instant> = None;
    let queue_bound = Duration::from_nanos(bounds.queue.0);
    loop {
        let image = match surface.acquire(device, bounds.acquire) {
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
            output.texture,
            image,
            FinalStep::Copy {
                last_write: output.left,
            },
            None,
        ) {
            Ok(ticket) => {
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
            Err(GpuError::QueueBusy)
                if held_since.get_or_insert_with(Instant::now).elapsed() < queue_bound =>
            {
                // A sleep, never a park: a park would take the wake of a stop or of a notice.
                thread::sleep(bounds.queue_pause);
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
        let srgb = format(TextureFormat::Bgra8Unorm, SurfaceColorSpace::Srgb);
        let p3 = format(TextureFormat::Bgra8Unorm, SurfaceColorSpace::DisplayP3);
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

    /// A thread that presents asks the displays read again every `window.display.poll_ms`, only
    /// where the system gives no notice of a display plugged; never with the poll at 0. Fault seen
    /// failing: the notice of the system not read (a poll where the system says the displays).
    #[test]
    fn the_displays_are_polled_only_without_a_notice_of_the_system() {
        let poll_ms = 2_000;
        let due = Duration::from_millis(poll_ms);
        let early = due.saturating_sub(Duration::from_millis(1));
        assert!(polls_displays(poll_ms, false, || due), "due, no notice");
        assert!(!polls_displays(poll_ms, false, || early), "not due");
        assert!(
            !polls_displays(poll_ms, true, || due),
            "the system says them"
        );
        assert!(!polls_displays(0, false, || due), "no poll asked");
    }
}
