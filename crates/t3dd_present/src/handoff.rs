//! The line of the main thread of the module `present`
//! (`docs/specs/P2-fenetre-carte-graphique-et-affichage/011-affichage-a-l-ecran-et-latence/017-presentation-les-fils-qui-recoit-qui-presente.md`
//! §3.6, §3.7): registered once with the loop of the windows, kept by the host from one life of the
//! module to the next, so that the case of the loan of a window outlives the thread that presents
//! on it — two surfaces never live on one window.
//!
//! At each batch of requests, on the main thread, it applies the loans: a surface made for a
//! window (its hold of the window cloned, `create_surface` on this thread, under Apple with its
//! token), the size of a layer set (`resize_layer`), a surface given up destroyed here, before the
//! main thread lets the window go. It routes the notices of each window to the ring of its thread
//! of presentation, and asks an image of the stage of a window exposed, resized or moved to
//! another display. Before a window closes, it takes its surface back and destroys it, waiting
//! for the thread that presents, whose turns are bounded, said past
//! `window.surface_release_warn_ms`.

use core::sync::atomic::{AtomicBool, AtomicU8, AtomicU16, AtomicU32, AtomicU64, Ordering, fence};
use std::sync::{Arc, Mutex, OnceLock};
use std::thread;
use std::time::{Duration, Instant};

use t3dd_base::sync::MutexThroughPoison;

use raw_window_handle::{
    DisplayHandle, HandleError, HasDisplayHandle, HasWindowHandle, WindowHandle,
};
use t3dd_collections::NameId;
use t3dd_frame::conductor::{ImageRequestHandle, OutputId};
use t3dd_gpu::{
    GpuDevice, GpuError, GpuSurface, ImageAccess, MainThreadToken, SurfaceDesc, SurfaceFormat,
    SurfaceTarget, SurfaceWindow,
};
use t3dd_module::ServiceRequester;
use t3dd_platform::{
    LineWindows, NoticeRing, ReleaseWait, SurfaceLine, SurfaceState, WindowId, WindowKeepAlive,
    WindowNotice,
};

use crate::loan::{LoanAsk, LoanState, SurfaceLoan, Waiter};
use crate::source::WindowLink;
use crate::thread::SDR_PREFERENCE;

/// The hold of the window a surface owns: the shared hold of the window module, which the
/// surface lets go as it ends.
struct SurfaceHold(WindowKeepAlive);

impl HasWindowHandle for SurfaceHold {
    fn window_handle(&self) -> Result<WindowHandle<'_>, HandleError> {
        self.0.window_handle()
    }
}

impl HasDisplayHandle for SurfaceHold {
    fn display_handle(&self) -> Result<DisplayHandle<'_>, HandleError> {
        self.0.display_handle()
    }
}

impl SurfaceWindow for SurfaceHold {}

/// The thread a surface of a window is made, resized and destroyed on (§3.6, §3.7).
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
pub enum SurfaceThread {
    /// The main thread, by the case of the loan: the system asks it (the layers of Apple); a
    /// window closes once its thread of presentation deposited its surface, which the main
    /// thread destroys.
    Main,
    /// The thread of presentation itself, which makes its surface from the hold of the window
    /// the line parks in its entry, resizes it and destroys it; the case of the loan says who
    /// holds one, so that two never live on one window; a window closes without a wait, « closing »
    /// until the surface is gone.
    Presenter,
}

impl SurfaceThread {
    /// Fixed (structure), by the target, the choice made at the build: the main thread under the
    /// systems of Apple, whose layers live on it; the thread of presentation everywhere else.
    /// Both paths are built on every target and tried by the tests on the reference.
    pub const OF_THE_TARGET: Self = if cfg!(target_vendor = "apple") {
        Self::Main
    } else {
        Self::Presenter
    };
}

/// Which card drives the display of a window, read on the main thread when its surface is made
/// (`docs/specs/P2-fenetre-carte-graphique-et-affichage/011-affichage-a-l-ecran-et-latence/018-presentation-la-fenetre.md` §3.8, `docs/specs/P2-fenetre-carte-graphique-et-affichage/011-affichage-a-l-ecran-et-latence/001-mires-sommaire-et-validation.md`): the display the system gives the window,
/// by the identifier the system gives the display, asked of the device of the surface
/// (`GpuDevice::drives_display`), which the window and the card each read on their side.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
#[repr(u8)]
pub enum DisplayCard {
    /// No surface made yet.
    Unread,
    /// The device of the surface drives it.
    ThisDevice,
    /// Another card drives it: the images cross from one card to the other.
    AnotherCard,
    /// The card cannot say which displays it drives.
    NotSaid,
    /// The window is on no display of the list.
    NoDisplay,
}

t3dd_base::define_choice_table!(pub(crate) DisplayCard {
    Unread,
    ThisDevice,
    AnotherCard,
    NotSaid,
    NoDisplay
} read byte);

impl DisplayCard {
    /// Its name, as `present.status` says it.
    pub const fn name(self) -> &'static str {
        match self {
            Self::Unread => "unread",
            Self::ThisDevice => "this_device",
            Self::AnotherCard => "another_card",
            Self::NotSaid => "not_said",
            Self::NoDisplay => "no_display",
        }
    }

    /// The card of the display `on`, as `device` answers it.
    pub(crate) fn read(
        device: &t3dd_gpu::GpuDevice,
        on: Option<t3dd_platform::DisplayKey>,
    ) -> Self {
        match on.map(|display| device.drives_display(display)) {
            None => Self::NoDisplay,
            Some(None) => Self::NotSaid,
            Some(Some(true)) => Self::ThisDevice,
            Some(Some(false)) => Self::AnotherCard,
        }
    }
}

/// Fixed (structure): the state written for the commands that no state of a surface is, so that
/// the next batch writes the state and the holders again (`WindowEntry::holders_changed`).
const UNWRITTEN: u8 = u8::MAX;

/// What the thread of presentation finds as it takes the case of its window to make a surface.
pub(crate) enum CaseTake {
    /// The case taken, with the hold of the window the line parked.
    Taken(WindowKeepAlive),
    /// No hold parked: the window closes, or the line has not served since a life presents on
    /// the window.
    NoHold,
    /// The case taken by another.
    Busy,
}

/// The entry of one window: the case of its loan, the ring of its notices, and what the stage of
/// its output asks images through, once added.
#[derive(Debug)]
pub struct WindowEntry {
    /// The case of the loan of its surface.
    pub loan: Arc<SurfaceLoan>,
    /// The ring of the notices of the window, made by the line at the capacity the loop gives.
    pub notices: OnceLock<Arc<NoticeRing>>,
    /// The gate of the device its surface is made on and the stage of its output, set by the life
    /// that presents on it: a lock taken at a point of service and on the main thread, never on
    /// a frame.
    presenting: Mutex<(Option<ImageAccess>, Option<OutputId>)>,
    /// The surfaces made for it.
    pub made: AtomicU64,
    /// The images of the layer its surface was last made with; 0 before.
    made_images: AtomicU32,
    /// Which card drives its display, read as its surface was last made (`DisplayCard` by its
    /// number).
    card: AtomicU8,
    /// The thread that presents on it now, woken when its surface is wanted back; `None` once
    /// it ended.
    presenter: Mutex<Option<std::thread::Thread>>,
    /// Whether the window is hidden from sight, written by the main thread at its notice, before
    /// it asks an image of the stage: read by the stage at each image due. It outlives an output:
    /// a new output on a hidden window starts hidden.
    occluded: AtomicBool,
    /// Whether the range of the display of the window is to be read again: the system gave the
    /// window another display (set by the line at its notice, beside the ring, so that a full ring
    /// never loses it), or a surface was made while the window could not be read. Taken by the
    /// thread of presentation at its turn.
    other_display: AtomicBool,
    /// The hold of the window the line parks for the thread of presentation to make its surface
    /// on (`SurfaceThread::Presenter`): taken by the thread as it makes the surface, which keeps
    /// it; let go by the line before the window closes. A lock taken on the main thread at a
    /// batch and by the thread as it makes its surface, never on a frame.
    hold: Mutex<Option<WindowKeepAlive>>,
    /// The state of the surface the line last wrote for the commands (`SurfaceState` by its
    /// number), under `SurfaceThread::Presenter`: written again only when it changes.
    written: AtomicU8,
    /// When a closing that does not wait began, and how long it is watched before its next
    /// warning (`window.surface_release_warn_ms`): read and written by the main thread alone, at
    /// each batch that asks the surface again; `None` while the window does not close so.
    closing_since: Mutex<Option<(Instant, Duration)>>,
    /// The display link of its surface.
    pub(crate) link: WindowLink,
}

impl WindowEntry {
    /// The entry of `window`, hidden from sight when `occluded`.
    fn new(window: WindowId, occluded: bool) -> Self {
        Self {
            loan: Arc::new(SurfaceLoan::new(window)),
            notices: OnceLock::new(),
            presenting: Mutex::new((None, None)),
            made: AtomicU64::new(0),
            made_images: AtomicU32::new(0),
            card: AtomicU8::new(DisplayCard::Unread.byte()),
            presenter: Mutex::new(None),
            occluded: AtomicBool::new(occluded),
            other_display: AtomicBool::new(false),
            hold: Mutex::new(None),
            written: AtomicU8::new(SurfaceState::None.byte()),
            closing_since: Mutex::new(None),
            link: WindowLink::default(),
        }
    }

    /// Takes the case of the loan to make the surface on the thread of presentation, with the
    /// hold of the window the line parked, both under the lock the line parks under, so that the
    /// line never parks a second hold beside the surface.
    pub(crate) fn take_case_and_hold(&self) -> CaseTake {
        let mut parked = self.hold.locked();
        if parked.is_none() {
            return CaseTake::NoHold;
        }
        if !self.loan.take_home() {
            return CaseTake::Busy;
        }
        parked.take().map_or(CaseTake::NoHold, CaseTake::Taken)
    }

    /// Lets go the hold parked for a surface to come: the window closes.
    pub(crate) fn drop_hold(&self) {
        let parked = self.hold.locked().take();
        drop(parked);
    }

    /// Gives back the case and the hold taken for a surface not made this turn: the hold parked
    /// again, unless the window closes, and the case back to `none`, under the lock the line
    /// parks under. A hold not parked again is let go before the case says `none`: a closing that
    /// reads `none` finds the main thread the window's only holder.
    pub(crate) fn give_case_and_hold_back(&self, hold: WindowKeepAlive) {
        let mut parked = self.hold.locked();
        if parked.is_none() && !self.loan.wanted_back() {
            *parked = Some(hold);
        } else {
            drop(hold);
        }
        self.loan.end_home(None);
    }

    /// Gives back the case alone, the hold let go first: the window could not be read, the loop
    /// writing it. The next batch, asked by the caller, finds no hold, parks one and wakes the
    /// thread, its write done; a hold parked again would leave it nothing to do, and the thread
    /// asleep. The holders are written again even when it parks none, the thread ended meanwhile.
    pub(crate) fn give_case_back(&self, hold: WindowKeepAlive) {
        let _parked = self.hold.locked();
        drop(hold);
        self.holders_changed();
        self.loan.end_home(None);
    }

    /// The holders of the window changed without a change of the state of its surface: a
    /// surface made on the thread of presentation holds the window now, the hold it was made from
    /// let go. A batch that wrote the state while the surface was being made read the holders of
    /// that moment, the hold taken and its clone counted: the next batch writes them again, read
    /// then. Called after the hold is let go, so that the read that follows counts it gone.
    pub(crate) fn holders_changed(&self) {
        self.written.store(UNWRITTEN, Ordering::Release);
    }

    /// Writes the state `now` of the surface of the window for the commands, when it changed.
    fn write_surface(&self, windows: &mut dyn LineWindows, now: SurfaceState) {
        if self.written.swap(now.byte(), Ordering::AcqRel) != now.byte() {
            windows.set_surface(self.loan.window(), now);
        }
    }

    /// Notes the surface made by the thread of presentation of the window: its images, the card
    /// of its display `card`.
    pub(crate) fn note_made(&self, images: u32, card: DisplayCard) {
        self.made.fetch_add(1, Ordering::Relaxed);
        self.made_images.store(images, Ordering::Relaxed);
        self.card.store(card.byte(), Ordering::Relaxed);
    }

    /// The images of the layer its surface was last made with; 0 before any.
    pub(crate) fn made_images(&self) -> u32 {
        // Written before the case gives the surface back, which orders it.
        self.made_images.load(Ordering::Relaxed)
    }

    /// Writes whether the window is hidden from sight, as the main thread does at the notice of the
    /// system, for the tests.
    #[cfg(test)]
    pub(crate) fn hide_for_tests(&self, hidden: bool) {
        self.occluded.store(hidden, Ordering::Release);
    }

    /// Whether the window is hidden from sight, as the main thread last wrote it.
    pub(crate) fn occluded(&self) -> bool {
        self.occluded.load(Ordering::Acquire)
    }

    /// Asks the thread of presentation to read the range of the display of the window again.
    pub(crate) fn note_other_display(&self) {
        self.other_display.store(true, Ordering::Release);
    }

    /// Whether the range of the display of the window is to be read again, the ask lowered.
    pub(crate) fn take_other_display(&self) -> bool {
        // A plain load first: the exchange, which writes the line, only when the flag is up.
        self.other_display.load(Ordering::Relaxed)
            && self.other_display.swap(false, Ordering::AcqRel)
    }

    /// Sets the device of the surface of the window and the stage of its output, by the life
    /// that presents on it; `None` clears them.
    pub fn present_with(&self, access: Option<ImageAccess>, stage: Option<OutputId>) {
        *self.presenting.locked() = (access, stage);
    }

    /// The thread that presents on the window from now on: off the image, as it starts.
    pub fn presented_by(&self, thread: std::thread::Thread) {
        *self.presenter.locked() = Some(thread);
    }

    /// The thread `ended` no longer presents on the window, as it ends: no hold is parked for
    /// it any more. A thread that started since keeps its place.
    pub(crate) fn presenter_ended(&self, ended: std::thread::ThreadId) {
        let mut presenter = self.presenter.locked();
        if presenter
            .as_ref()
            .is_some_and(|thread| thread.id() == ended)
        {
            *presenter = None;
        }
    }

    /// Whether a thread presents on the window now.
    fn presenter_runs(&self) -> bool {
        self.presenter.locked().is_some()
    }

    /// Wakes the thread that presents on the window, if any.
    fn wake_presenter(&self) {
        if let Some(thread) = &*self.presenter.locked() {
            thread.unpark();
        }
    }

    /// Which card drives its display, read as its surface was last made.
    pub fn display_card(&self) -> DisplayCard {
        DisplayCard::from_byte(self.card.load(Ordering::Relaxed)).unwrap_or(DisplayCard::Unread)
    }

    /// Whether a life presents on the window: its access to the device set, read without a
    /// clone.
    fn is_presented(&self) -> bool {
        self.presenting.locked().0.is_some()
    }

    /// The gate of the device of its surface.
    pub(crate) fn access(&self) -> Option<ImageAccess> {
        self.presenting.locked().0.clone()
    }

    /// The stage of its output.
    fn stage(&self) -> Option<OutputId> {
        self.presenting.locked().1
    }
}

/// What the module and its line share, kept by the host from one life of the module to the next.
#[derive(Debug)]
pub struct Handoff {
    /// The windows a life presents on, or presented on. A lock taken by the module at its point
    /// of service and by the line at a batch of requests: never on a frame.
    entries: Mutex<Vec<Arc<WindowEntry>>>,
    /// What the module asks images through.
    requests: OnceLock<ImageRequestHandle>,
    /// What asks the service of the module: a window created, a surface given up.
    service: Mutex<Option<ServiceRequester>>,
    /// `present.layer_images`, as the life last applied it.
    layer_images: AtomicU32,
    /// Whether a value of `present.layer_images` waits for the surfaces and is not said yet:
    /// each surface made then asks the service of the module, which looks whether all are.
    layer_awaited: AtomicBool,
    /// The class the threads of presentation hold (`present.thread_class`, by its rank): the
    /// value that waits for the threads if one does, else the one that runs; a thread that holds
    /// another poses it on itself at a turn without an image waiting (`docs/specs/P2-fenetre-carte-graphique-et-affichage/011-affichage-a-l-ecran-et-latence/001-mires-sommaire-et-validation.md`).
    thread_class: AtomicU16,
    /// Whether a value of `present.thread_class` waits for the threads and is not said yet: each
    /// thread that poses it then asks the service of the module, which looks whether all hold it.
    class_awaited: AtomicBool,
    /// The name of the surfaces.
    name: NameId,
    /// Whether the line is registered with the loop.
    registered: AtomicBool,
    /// The waits for a surface past `window.surface_release_warn_ms`, said.
    pub slow_releases: AtomicU64,
    /// The modes `present.mode` resolved to that a surface refused, both by a change of mode and
    /// by a configuration: the mode before kept, said `not_carried_by_the_surface`.
    pub modes_refused: AtomicU64,
    /// `window.display.poll_ms`, as the loop last gave it.
    poll_ms: AtomicU64,
    /// The source through which the module poses its own commands (`present.output.run` after a
    /// failure), made at the first: a lock taken at a point of service only.
    caller: Mutex<Option<Caller>>,
    /// Whether every surface is refused, as a card that refuses them: for the tests.
    #[cfg(test)]
    pub(crate) refuse_surfaces: AtomicBool,
    /// The thread the surfaces are made, resized and destroyed on.
    surface_thread: SurfaceThread,
}

/// The source through which the module poses its own commands.
struct Caller(t3dd_command::CallSource);

impl core::fmt::Debug for Caller {
    fn fmt(&self, f: &mut core::fmt::Formatter<'_>) -> core::fmt::Result {
        f.debug_struct("Caller").finish_non_exhaustive()
    }
}

impl Handoff {
    /// The handoff of the module, its surfaces named `name`, on the thread of the target.
    pub fn new(name: NameId) -> Self {
        Self::with_surface_thread(name, SurfaceThread::OF_THE_TARGET)
    }

    /// The handoff of the module, its surfaces named `name`, made on `surface_thread`: the tests
    /// play both paths on any target.
    pub(crate) fn with_surface_thread(name: NameId, surface_thread: SurfaceThread) -> Self {
        Self {
            entries: Mutex::new(Vec::new()),
            requests: OnceLock::new(),
            service: Mutex::new(None),
            layer_images: AtomicU32::new(
                crate::settings::LayerImagesChoice::default()
                    .images(crate::settings::InFlightChoice::default().most_images()),
            ),
            layer_awaited: AtomicBool::new(false),
            thread_class: AtomicU16::new(crate::settings::class_rank(
                crate::settings::PresentBaseSettings::default().thread_class,
            )),
            class_awaited: AtomicBool::new(false),
            name,
            registered: AtomicBool::new(false),
            slow_releases: AtomicU64::new(0),
            modes_refused: AtomicU64::new(0),
            poll_ms: AtomicU64::new(0),
            caller: Mutex::new(None),
            #[cfg(test)]
            refuse_surfaces: AtomicBool::new(false),
            surface_thread,
        }
    }

    /// The entry of `window`, made when it has none: off the image.
    /// `occluded` is whether the window is hidden as its description says it now: a notice of it
    /// that came before the entry is not lost. `None` when it does not say, the loop writing it: no
    /// entry is made, which an older word could leave hidden for ever.
    pub fn entry(
        &self,
        window: WindowId,
        occluded: &dyn Fn() -> Option<bool>,
    ) -> Option<Arc<WindowEntry>> {
        let mut entries = self.entries.locked();
        if let Some(entry) = entries.iter().find(|entry| entry.loan.window() == window) {
            return Some(Arc::clone(entry));
        }
        // Read under the lock the line takes to find an entry: the loop writes the description
        // before it gives the notice to the line, so a notice either finds the entry or was
        // written before this read; never lost between them.
        let entry = Arc::new(WindowEntry::new(window, occluded()?));
        entries.push(Arc::clone(&entry));
        Some(entry)
    }

    /// The entry of `window`, `hidden` or not as it is made.
    #[cfg(test)]
    pub(crate) fn entry_for_tests(&self, window: WindowId, hidden: bool) -> Arc<WindowEntry> {
        self.entry(window, &|| Some(hidden))
            .unwrap_or_else(|| panic!("an entry"))
    }

    /// The entry of `window`, if it has one.
    fn find(&self, window: WindowId) -> Option<Arc<WindowEntry>> {
        self.entries
            .locked()
            .iter()
            .find(|entry| entry.loan.window() == window)
            .map(Arc::clone)
    }

    /// Lets go the entries of the windows no longer open whose surface went.
    pub fn forget_closed(&self, open: &[WindowId]) {
        self.entries.locked().retain(|entry| {
            open.contains(&entry.loan.window()) || entry.loan.state() != LoanState::None
        });
    }

    /// Sets what the life asks images and its service through, and `present.layer_images`.
    pub fn serve_with(
        &self,
        requests: Option<ImageRequestHandle>,
        service: ServiceRequester,
        layer_images: u32,
    ) {
        if let Some(requests) = requests {
            let _ = self.requests.set(requests);
        }
        *self.service.locked() = Some(service);
        self.set_layer_images(layer_images);
    }

    /// `present.layer_images` for the surfaces made from now on: a surface made with other
    /// images is made again by its thread at its next turn without an image waiting.
    pub fn set_layer_images(&self, layer_images: u32) {
        self.layer_images.store(layer_images, Ordering::Relaxed);
    }

    /// Says whether a value of `present.layer_images` waits for the surfaces, not said yet.
    pub(crate) fn set_layer_awaited(&self, awaited: bool) {
        self.layer_awaited.store(awaited, Ordering::Release);
    }

    /// Whether a value of `present.layer_images` waits for the surfaces, not said yet: for the
    /// tests.
    #[cfg(test)]
    pub(crate) fn layer_awaited(&self) -> bool {
        self.layer_awaited.load(Ordering::Acquire)
    }

    /// A surface was made with `images` images in its layer: when a value of
    /// `present.layer_images` waits for the surfaces and this is its number, the service of the
    /// module is asked through `service`, the requester of the life the thread belongs to, which
    /// looks whether every surface is made with it: without a lock. A fence and one atomic load
    /// otherwise, as a surface is made, off the image. Without a requester (a thread of the
    /// tests, without a module), nothing is asked.
    pub(crate) fn surface_made_with(&self, images: u32, service: Option<&ServiceRequester>) {
        // Pairs with the fence of the module (`every_running_output_holds`): the images of the
        // surface were written before, the wait of a value is read after; the module, the other
        // way round. One of the two sees the other's write: never both the old one.
        fence(Ordering::SeqCst);
        if self.layer_awaited.load(Ordering::Acquire)
            && images == self.layer_images()
            && let Some(service) = service
        {
            service.request();
        }
    }

    /// The class the threads of presentation hold from now on, by its rank (`class_rank`): each
    /// thread that holds another poses it at its next turn without an image waiting.
    pub(crate) fn set_thread_class(&self, rank: u16) {
        self.thread_class.store(rank, Ordering::Release);
    }

    /// The class the threads of presentation hold, by its rank: one load, at each turn of a
    /// thread.
    pub(crate) fn thread_class_rank(&self) -> u16 {
        self.thread_class.load(Ordering::Acquire)
    }

    /// Says whether a value of `present.thread_class` waits for the threads, not said yet.
    pub(crate) fn set_class_awaited(&self, awaited: bool) {
        self.class_awaited.store(awaited, Ordering::Release);
    }

    /// A thread posed the class of rank `rank` on itself: when a value of `present.thread_class`
    /// waits for the threads and this is its class, the service of the module is asked through
    /// `service`, which looks whether every thread holds it; without a lock, off the image. As
    /// `surface_made_with`, a fence pairs with the module's
    /// (`Life::every_running_output_holds`): the thread wrote its class before, reads the wait
    /// after; the module the other way round.
    pub(crate) fn class_posed_with(&self, rank: u16, service: Option<&ServiceRequester>) {
        fence(Ordering::SeqCst);
        if self.class_awaited.load(Ordering::Acquire)
            && rank == self.thread_class_rank()
            && let Some(service) = service
        {
            service.request();
        }
    }

    /// The thread the surfaces are made, resized and destroyed on.
    pub(crate) fn surface_thread(&self) -> SurfaceThread {
        self.surface_thread
    }

    /// The images of the layer a surface is made with now.
    pub(crate) fn layer_images(&self) -> u32 {
        self.layer_images.load(Ordering::Relaxed)
    }

    /// `window.display.poll_ms`, as the loop last gave it; 0 before.
    pub fn display_poll_ms(&self) -> u64 {
        self.poll_ms.load(Ordering::Relaxed)
    }

    /// The description a surface of a window is made with, at `extent`, of `format`: the images
    /// of its layer `present.layer_images` gives, its mode left to the realization, set after.
    pub fn surface_desc(&self, extent: [u32; crate::PAIR], format: SurfaceFormat) -> SurfaceDesc {
        SurfaceDesc {
            color_space: format.color_space,
            images: core::num::NonZeroU32::new(self.layer_images.load(Ordering::Relaxed)),
            ..SurfaceDesc::copied(self.name, extent, format.format)
        }
    }

    /// Runs `call` with the source through which the module poses its own commands, made once
    /// for the life of the engine (its number taken once from `commands`): off the image, at a
    /// point of service. `false` when no number is left.
    pub(crate) fn with_caller(
        &self,
        commands: &t3dd_command::Registry,
        call: impl FnOnce(&mut t3dd_command::CallSource) -> bool,
    ) -> bool {
        let mut caller = self.caller.locked();
        if caller.is_none() {
            *caller = commands.take_source_number().map(|number| {
                Caller(t3dd_command::CallSource::new(
                    number,
                    t3dd_command::CallOrigin::System,
                    t3dd_command::Grants::NONE.grant(t3dd_command::Effect::Control),
                    (t3dd_command::AuthorKind::Person, 0),
                    false,
                ))
            });
        }
        caller.as_mut().is_some_and(|caller| call(&mut caller.0))
    }

    /// Whether `source` is the source through which the module poses its own commands: read off
    /// the image, as a command applies.
    pub(crate) fn is_own_source(&self, source: t3dd_command::SourceId) -> bool {
        self.caller
            .locked()
            .as_ref()
            .is_some_and(|caller| caller.0.id() == source)
    }

    /// Whether the caller is the one to register the line, marking it so by one exchange: only
    /// the first caller is; `registration_failed` lets the next one try again.
    pub fn register_once(&self) -> bool {
        self.registered
            .compare_exchange(false, true, Ordering::AcqRel, Ordering::Acquire)
            .is_ok()
    }

    /// The registration of the line was refused: the next point of service tries again.
    pub fn registration_failed(&self) {
        self.registered.store(false, Ordering::Release);
    }

    /// Says the surface of `window` still there `started` its closing began, once past
    /// `next_warning`, which moves on by `warn`: counted, and said by the loop
    /// (`window.surface_release_slow`).
    fn say_slow(
        &self,
        window: WindowId,
        windows: &mut dyn LineWindows,
        started: Instant,
        next_warning: &mut Duration,
        warn: Duration,
    ) {
        let waited = started.elapsed();
        if waited >= *next_warning {
            *next_warning = next_warning.saturating_add(warn);
            self.slow_releases.fetch_add(1, Ordering::Relaxed);
            windows.release_slow(
                window,
                u64::try_from(waited.as_millis()).unwrap_or(u64::MAX),
            );
        }
    }

    /// Asks the service of the module.
    fn ask_service(&self) {
        if let Some(service) = &*self.service.locked() {
            service.request();
        }
    }

    /// Holds the line of the main thread at its next batch while the guard lives, for the tests of the
    /// signal of the display, on the systems of Apple alone.
    #[cfg(all(test, target_vendor = "apple"))]
    pub(crate) fn hold_line_for_tests(&self) -> impl Sized + '_ {
        self.entries.locked()
    }

    /// Makes the surface of `entry` on the main thread: its hold of the window cloned, at the size
    /// of the window. `None` when it cannot be made now, the reason said by the case.
    fn make_surface(
        &self,
        entry: &WindowEntry,
        windows: &mut dyn LineWindows,
    ) -> Option<GpuSurface> {
        let window = entry.loan.window();
        let access = entry.access()?;
        let device = access.enter()?;
        let (size, _) = windows.size_of(window)?;
        let (mut surface, images) =
            self.make_window_surface(&device, size, || windows.keep_alive(window))?;
        // With its surface, on this thread: the display wakes the thread that presents on it.
        if let Some(main) = MainThreadToken::new(&device) {
            let presenter = entry.presenter.locked().clone();
            entry.link.make(&mut surface, presenter, main);
        }
        // The card of its display, read as the surface is made: the identifier of the display the
        // system gives the window, asked of the device, which reads it on its side.
        entry.note_made(
            images,
            DisplayCard::read(&device, windows.display_of(window)),
        );
        Some(surface)
    }

    /// Makes a surface of a window of `size` on `device`, its hold of the window given by `hold`
    /// at each try: of the first format of the standard range the surface carries, in the order
    /// the output prefers them (`SDR_PREFERENCE`); its thread of presentation sets `present.mode`
    /// on it before its first image. The surface and the images of its layer asked; `None` when
    /// no format is carried or the card refused. Off the image.
    pub(crate) fn make_window_surface(
        &self,
        device: &GpuDevice,
        size: [u32; crate::PAIR],
        mut hold: impl FnMut() -> Option<WindowKeepAlive>,
    ) -> Option<(GpuSurface, u32)> {
        #[cfg(test)]
        if self.refuse_surfaces.load(Ordering::Acquire) {
            return None;
        }
        for format in SDR_PREFERENCE {
            let desc = self.surface_desc(size, format);
            let target = SurfaceTarget::Window(Box::new(SurfaceHold(hold()?)));
            match device.create_surface(target, &desc) {
                Ok(surface) => {
                    let images = desc.images.map_or(0, core::num::NonZeroU32::get);
                    return Some((surface, images));
                }
                // A format the surface does not carry: the next one.
                Err(GpuError::InvalidDescription { .. }) => {}
                Err(_) => return None,
            }
        }
        None
    }

    /// Sets the display link of `entry` to what its thread of presentation wants: two loads when
    /// nothing changed.
    fn follow_link(entry: &WindowEntry) {
        if entry.link.pending().is_some()
            && let Some(access) = entry.access()
            && let Some(device) = access.enter()
            && let Some(main) = MainThreadToken::new(&device)
        {
            entry.link.apply(main);
        }
    }

    /// Applies the loan of `entry`: a surface given up destroyed, a surface made, a layer
    /// resized. Whether its window keeps no surface now.
    fn apply(&self, entry: &WindowEntry, windows: &mut dyn LineWindows) -> bool {
        if self.surface_thread == SurfaceThread::Presenter {
            return Self::follow_presenter(entry, windows);
        }
        let window = entry.loan.window();
        let loan = &entry.loan;
        // Back to `none`, a surface ended or an orphan case without one: the state says it.
        if loan.destroy_held() {
            entry.link.end();
            windows.set_surface(window, SurfaceState::None);
        }
        if loan.state() == LoanState::Lent {
            match loan.ask() {
                LoanAsk::Create => {
                    // A window of no size waits for one; one wanted back is never made.
                    let wanted_back = loan.wanted_back();
                    let sized = windows
                        .size_of(window)
                        .is_some_and(|(size, _)| size.iter().all(|side| *side > 0));
                    if !wanted_back && !sized {
                        windows.set_surface(window, SurfaceState::Creating);
                    } else {
                        let made = if wanted_back {
                            None
                        } else {
                            self.make_surface(entry, windows)
                        };
                        let made_one = made.is_some();
                        // An orphan case ends the surface made at once: `none` then.
                        let orphan = loan.give_back(made);
                        if orphan {
                            entry.link.end();
                        }
                        let state = if made_one && !orphan {
                            SurfaceState::Presenting
                        } else {
                            SurfaceState::None
                        };
                        windows.set_surface(window, state);
                        // Its thread takes the surface at once, never at the end of its sleep.
                        entry.wake_presenter();
                    }
                }
                LoanAsk::Resize => {
                    if let Some(mut surface) = loan.take_lent() {
                        let access = entry.access();
                        let token = access
                            .as_ref()
                            .and_then(ImageAccess::enter)
                            .and_then(|device| MainThreadToken::new(&device));
                        if let Some(token) = token {
                            let _ = surface.resize_layer(loan.asked_extent(), token);
                        }
                        if loan.give_back(Some(surface)) {
                            entry.link.end();
                            windows.set_surface(window, SurfaceState::None);
                        }
                        entry.wake_presenter();
                    }
                }
            }
        }
        loan.state() == LoanState::None
    }
}

impl Handoff {
    /// Under `SurfaceThread::Presenter`, at a batch: parks a hold of the window for its thread of
    /// presentation when it has no surface and none is parked (the window not closing), wakes the
    /// thread, and writes the state of the surface for the commands when it changed. Whether the
    /// window keeps no surface now.
    fn follow_presenter(entry: &WindowEntry, windows: &mut dyn LineWindows) -> bool {
        let window = entry.loan.window();
        let wanted_back = entry.loan.wanted_back();
        // Parked only while a thread of a life presents on the window, the case empty: a module
        // stopped, or an output failed whose thread ended, holds nothing of it, and a surface made
        // is the window's one holder beside the main thread.
        let presented = entry.is_presented() && entry.presenter_runs();
        let held_before;
        let held_now;
        // The case read once, under the lock the thread takes it under: the state written for
        // the commands is the one the hold followed.
        let state;
        {
            let mut hold = entry.hold.locked();
            state = entry.loan.state();
            held_before = hold.is_some();
            if state == LoanState::None && !wanted_back && presented {
                if hold.is_none() {
                    *hold = windows.keep_alive(window);
                }
            } else {
                *hold = None;
            }
            held_now = hold.is_some();
        }
        let now = match state {
            LoanState::None => SurfaceState::None,
            _ if wanted_back => SurfaceState::Releasing,
            LoanState::Home => SurfaceState::Presenting,
            _ => SurfaceState::Creating,
        };
        // Written again when the hold parked changed too: the holders the commands read follow.
        if held_now != held_before {
            entry.written.store(now.byte(), Ordering::Release);
            windows.set_surface(window, now);
        } else {
            entry.write_surface(windows, now);
        }
        // After the write: the thread woken reads the window, and crosses it less often.
        if held_now && !held_before {
            entry.wake_presenter();
        }
        state == LoanState::None
    }
}

/// The line of the main thread of the module `present`, registered with the loop.
pub struct PresentLine {
    handoff: Arc<Handoff>,
    /// The entries of this batch, reserved once: the lock is held only to copy them.
    batch: Vec<Arc<WindowEntry>>,
}

impl PresentLine {
    /// The line over `handoff`.
    pub fn new(handoff: Arc<Handoff>) -> Self {
        Self {
            handoff,
            batch: Vec::new(),
        }
    }

    /// Copies the entries into the batch: the lock held only for the copy.
    fn take_batch(&mut self) {
        self.batch.clear();
        self.batch
            .extend(self.handoff.entries.locked().iter().map(Arc::clone));
    }
}

impl SurfaceLine for PresentLine {
    fn serve(&mut self, windows: &mut dyn LineWindows) {
        self.take_batch();
        self.handoff
            .poll_ms
            .store(windows.display_poll_ms(), Ordering::Relaxed);
        let capacity = windows.notice_capacity();
        for entry in &self.batch {
            let _ = entry
                .notices
                .get_or_init(|| Arc::new(NoticeRing::new(capacity)));
            self.handoff.apply(entry, windows);
            Handoff::follow_link(entry);
        }
        self.batch.clear();
    }

    fn notice(&mut self, notice: WindowNotice, windows: &mut dyn LineWindows) {
        let window = notice.window();
        if matches!(notice, WindowNotice::Created { .. }) {
            // A window to present on: the module serves, then makes its output.
            self.handoff.ask_service();
            return;
        }
        let Some(entry) = self.handoff.find(window) else {
            return;
        };
        // Whether it is hidden, written here before the image is asked below: the stage reads it
        // as it is asked. From the description, hidden or minimised, which a size changes too
        // (a window only minimised, opened again by a size, is shown again).
        let hidden = match notice {
            WindowNotice::Occluded { occluded, .. } => {
                Some(windows.hidden_of(window).unwrap_or(occluded))
            }
            WindowNotice::Resized { .. } => windows.hidden_of(window),
            _ => None,
        };
        let hiding_changed =
            hidden.is_some_and(|hidden| entry.occluded.swap(hidden, Ordering::AcqRel) != hidden);
        // Its thread stops the signal of the display, or starts it again.
        if hiding_changed {
            entry.wake_presenter();
        }
        // Another display: a flag beside the ring, never lost to a full ring.
        if matches!(notice, WindowNotice::DisplayChanged { .. }) {
            entry.note_other_display();
        }
        // The ring carries what its thread reads: never a hiding (written above), an exposure, a move or
        // another display (the flag).
        if !matches!(
            notice,
            WindowNotice::Occluded { .. }
                | WindowNotice::Exposed { .. }
                | WindowNotice::Moved { .. }
                | WindowNotice::DisplayChanged { .. }
        ) && let Some(ring) = entry.notices.get()
        {
            ring.push(notice);
            // A size, the one notice its thread acts on: read now, never at the end of its sleep.
            if matches!(notice, WindowNotice::Resized { .. }) {
                entry.wake_presenter();
            }
        }
        if matches!(notice, WindowNotice::SurfaceRestored { .. }) {
            entry.loan.restore();
        }
        // A return in sight, an exposure, a size or a scale, another display, a surface given back: an
        // image of the stage of the window, at once.
        let asks_image = match notice {
            WindowNotice::Occluded { occluded, .. } => !occluded,
            WindowNotice::Resized { .. }
            | WindowNotice::Exposed { .. }
            | WindowNotice::DisplayChanged { .. }
            | WindowNotice::SurfaceRestored { .. } => true,
            _ => false,
        };
        if asks_image
            && let (Some(requests), Some(stage)) = (self.handoff.requests.get(), entry.stage())
        {
            requests.request(stage);
        }
        // A window gone, a surface given back, another display, whose cadence the period of its
        // output takes at the next point of service, or a window hidden or shown again, whose share
        // of the images in flight goes to the others or comes back.
        if hiding_changed
            || matches!(
                notice,
                WindowNotice::Destroyed { .. }
                    | WindowNotice::SurfaceRestored { .. }
                    | WindowNotice::DisplayChanged { .. }
            )
        {
            self.handoff.ask_service();
        }
    }

    /// The displays changed past the brightness (a cadence, a range, a display plugged in or
    /// out): the module is served, where it reads the list of the displays for the cadence of its
    /// outputs (`docs/specs/P2-fenetre-carte-graphique-et-affichage/011-affichage-a-l-ecran-et-latence/001-mires-sommaire-et-validation.md`). Each thread of presentation sees the version of
    /// the list move at its next turn, before any image it presents, and reads the high range of
    /// its display again (`hdr_of`) then.
    fn displays_changed(&mut self, _windows: &mut dyn LineWindows) {
        self.handoff.ask_service();
    }

    fn release(
        &mut self,
        window: WindowId,
        windows: &mut dyn LineWindows,
        wait: ReleaseWait,
    ) -> bool {
        let Some(entry) = self.handoff.find(window) else {
            return true;
        };
        entry.loan.want_back();
        // The hold parked for a surface to come goes first: only the main thread and a surface
        // ever hold the window.
        entry.drop_hold();
        // Its thread gives its surface up at its next turn: woken now, never waited for a bound.
        entry.wake_presenter();
        if entry.loan.state() != LoanState::None {
            windows.set_surface(window, SurfaceState::Releasing);
        }
        // Where the thread ends its surface itself, a closing never waits: « closing » until the
        // surface is gone, asked again at the next batches.
        let waits = wait == ReleaseWait::UntilReleased
            || self.handoff.surface_thread == SurfaceThread::Main;
        let warn = Duration::from_millis(windows.release_warn_ms());
        if !waits {
            let gone = self.handoff.apply(&entry, windows);
            let mut since = entry.closing_since.locked();
            if gone {
                *since = None;
                drop(since);
                entry.write_surface(windows, SurfaceState::None);
                self.handoff.ask_service();
            } else {
                // Watched from the first ask, at each batch that asks again: a surface still
                // there past the warning is said, the closing going on.
                let (started, next_warning) = since.get_or_insert((Instant::now(), warn));
                self.handoff
                    .say_slow(window, windows, *started, next_warning, warn);
            }
            return gone;
        }
        let started = Instant::now();
        let mut next_warning = warn;
        let me = thread::current();
        loop {
            if self.handoff.apply(&entry, windows) {
                break;
            }
            // Woken by the deposit of the thread that presents; bounded by the warning, said,
            // and the wait goes on without a cut.
            if entry.loan.wait_with(Waiter::Closer, me.clone()) {
                continue;
            }
            thread::park_timeout(warn);
            self.handoff
                .say_slow(window, windows, started, &mut next_warning, warn);
        }
        entry
            .written
            .store(SurfaceState::None.byte(), Ordering::Release);
        windows.set_surface(window, SurfaceState::None);
        self.handoff.ask_service();
        true
    }

    fn ended(&self) -> bool {
        // Kept for the life of the engine: the cases of the loans outlive the lives of the
        // module.
        false
    }
}

#[cfg(test)]
mod tests {
    use core::num::NonZeroUsize;

    use t3dd_base::test_support::handle_at;
    use t3dd_platform::DisplayKey;

    use super::*;
    use crate::tests::test_name;

    /// The windows of the loop as a line sees them, none open: the notices alone are played;
    /// whether a window is hidden, as its description says it, `hidden`.
    struct NoWindows {
        hidden: Option<bool>,
    }

    impl LineWindows for NoWindows {
        fn keep_alive(&mut self, _window: WindowId) -> Option<WindowKeepAlive> {
            None
        }
        fn size_of(&self, _window: WindowId) -> Option<([u32; crate::PAIR], f64)> {
            None
        }
        fn display_of(&self, _window: WindowId) -> Option<DisplayKey> {
            None
        }
        fn hidden_of(&self, _window: WindowId) -> Option<bool> {
            self.hidden
        }
        fn set_surface(&mut self, _window: WindowId, _state: SurfaceState) {}
        fn release_slow(&mut self, _window: WindowId, _waited_ms: u64) {}
        fn release_warn_ms(&self) -> u64 {
            0
        }
        fn notice_capacity(&self) -> NonZeroUsize {
            NonZeroUsize::MIN
        }
        fn display_poll_ms(&self) -> u64 {
            0
        }
    }

    /// A window hidden then shown again: the line writes whether it is hidden itself, before it
    /// asks an image of its stage, so that the stage asked sees it visible; no thread of
    /// presentation needs to run for it. Fault seen failing: the visibility written by the thread
    /// of presentation as it reads its notices (the image asked at the return finds the window
    /// still hidden, none is due, and the output stays frozen).
    #[test]
    fn a_window_shown_again_is_visible_before_its_image_is_asked() {
        let handoff = Arc::new(Handoff::new(test_name()));
        let id = WindowId::from_raw(handle_at(0));
        let entry = handoff.entry_for_tests(id, false);
        let mut line = PresentLine::new(Arc::clone(&handoff));
        let mut windows = NoWindows { hidden: None };
        line.serve(&mut windows);
        line.notice(WindowNotice::Occluded { id, occluded: true }, &mut windows);
        assert!(entry.occluded(), "hidden");
        line.notice(
            WindowNotice::Occluded {
                id,
                occluded: false,
            },
            &mut windows,
        );
        assert!(!entry.occluded(), "visible as its image is asked");
    }

    /// A window the loop writes as its entry is to be made has none yet: the next look makes it, by
    /// what the window is then. Fault seen failing: the entry made by an older word (hidden, the
    /// notice that shows the window gone by before it: its output waits for ever).
    #[test]
    fn a_window_being_written_has_no_entry_yet() {
        let handoff = Handoff::new(test_name());
        let id = WindowId::from_raw(handle_at(0));
        assert!(handoff.entry(id, &|| None).is_none(), "being written");
        assert!(handoff.find(id).is_none(), "nothing kept");
        let entry = handoff.entry(id, &|| Some(false));
        assert!(entry.is_some_and(|entry| !entry.occluded()), "read whole");
    }

    /// A window only minimised, opened again by a size the system gives: its description no
    /// longer says it hidden, and the line writes it visible before the image is asked. Fault
    /// seen failing: whether it is hidden written by the notices of occlusion alone (minimised,
    /// then opened by a size, it stays hidden, frozen under `pause`).
    #[test]
    fn a_window_opened_again_by_a_size_is_visible() {
        let handoff = Arc::new(Handoff::new(test_name()));
        let id = WindowId::from_raw(handle_at(0));
        let entry = handoff.entry_for_tests(id, true);
        let mut line = PresentLine::new(Arc::clone(&handoff));
        let mut windows = NoWindows {
            hidden: Some(false),
        };
        line.serve(&mut windows);
        assert!(entry.occluded(), "minimised as the entry is made");
        line.notice(
            WindowNotice::Resized {
                id,
                size_px: [1, 1],
                scale: 1.0,
            },
            &mut windows,
        );
        assert!(!entry.occluded(), "visible once opened again");
    }
}
