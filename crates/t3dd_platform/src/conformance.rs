//! The conformance suite of the loop (`docs/specs/P2-fenetre-carte-graphique-et-affichage/011-affichage-a-l-ecran-et-latence/023-presentation-la-latence-mesuree-marqueurs-er.md` §3.20; 16.17 (n) (3)):
//! what every realisation of `WindowBackend` plays, behind an
//! option the tests alone turn on, absent from a shipped game. It reads only what the contract
//! gives — `next_turn_due`, the clock of the engine, the windows of the system asked and the
//! records of the ring of the window — and, from inside the crate, the passages due the writer of
//! the tests counts.
//!
//! It holds the reference realisation (`ReferenceBackend`): a loop on the calling thread that
//! sleeps until the nearest turn asked or a wake, takes the requests at the end of each passage,
//! then reads the turn again; a return of its sleep that neither a wake nor a time reached caused
//! is no passage. The windows of the system it makes are numbers, their operations written down
//! with the thread that made them (`NativeLog`).

use core::num::NonZeroUsize;
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::mpsc::{Receiver, Sender, channel};
use std::sync::{Arc, Mutex};
use std::thread::Thread;
use std::time::Duration;

use t3dd_base::sync::MutexThroughPoison;
use t3dd_base::{NanoDuration, Nanos};
use t3dd_math::PAIR_PARTS;

use crate::backend::{
    LoopWaker, NativeCreated, NativeWindowId, NativeWindows, PlatformEvent, PumpHost,
    WindowBackend, WindowError,
};
use crate::client::{
    LoopLink, PumpShared, Sizes, WindowChange, WindowClient, WindowMode, WindowPlace, WindowSpec,
};
use crate::display::{DisplayInfo, DisplayKey, DisplayReadOutcome, DisplaySource, DisplayTable};
use crate::drawn_buttons::WindowEdge;
use crate::event_line::WindowFrame;
use crate::header::HeaderWindow;
use crate::keepalive::WindowKeepAlive;
use crate::keys::LogicalKey;

/// A client of a loop of the tests: `windows` slots, `requests` places, `displays` displays,
/// `title_bytes` bytes of title, on a link of its own.
pub fn test_client(
    windows: NonZeroUsize,
    requests: NonZeroUsize,
    displays: NonZeroUsize,
    title_bytes: NonZeroUsize,
) -> WindowClient {
    let sizes = Sizes {
        windows,
        requests,
        displays,
        title_bytes,
    };
    WindowClient {
        shared: Arc::new(PumpShared::new(sizes, Arc::new(LoopLink::new()))),
    }
}

/// Makes every read of the displays of `client` cross a write of the main thread (`held`), or ends
/// it: a reader is given the previous list, or none, and told the read is stale.
pub fn hold_display_writes(client: &WindowClient, held: bool) {
    client.shared.displays.hold_writes_for_tests(held);
}

/// Asks the loop of `client` to leave, as the facade does once the engine stopped.
pub fn ask_leave(client: &WindowClient) {
    client.shared.link.ask_leave();
}

/// Declares the state of the module `window` among `types`: for a test of a module that reaches
/// the windows (`window_client`) without the module `window` in its host.
pub fn declare_window_state(types: &mut t3dd_ecs::TypeRegistry) {
    types.declare_resources(&crate::commands::WINDOW_RESOURCES);
}

/// Places the state of the module `window` over `client` in `world`, as its installation does.
///
/// # Errors
///
/// What the world refused.
pub fn place_window_state(
    world: &mut t3dd_ecs::World,
    client: &WindowClient,
) -> Result<(), t3dd_ecs::EcsError> {
    let base = crate::settings::WindowBaseSettings::default();
    world
        .insert_resource(crate::commands::WindowState::new(client.clone(), &base))
        .map(drop)
}

/// Asks the loop of `client` to close every window, as the stop of the module does
/// (`module.disable window`).
pub fn ask_close_all(client: &WindowClient) {
    client.shared.ask_close_all();
}

/// What the reference realisation did with a window of the system, and on which thread.
#[derive(Clone, PartialEq, Debug)]
pub enum NativeOp {
    /// Created.
    Created(NativeWindowId),
    /// Created as a child of the second.
    CreatedOver(NativeWindowId, NativeWindowId),
    /// Changed.
    Changed(NativeWindowId, WindowChange),
    /// Put over the second, whose child it is from now on.
    PutOver(NativeWindowId, NativeWindowId),
    /// Destroyed.
    Destroyed(NativeWindowId),
    /// Dragged by the pointer.
    Dragged(NativeWindowId),
    /// Resized by this edge with the pointer.
    EdgeDragged(NativeWindowId, WindowEdge),
    /// Its menu opened there.
    MenuOpened(NativeWindowId, [f64; PAIR_PARTS]),
    /// Put under every other window.
    Lowered(NativeWindowId),
    /// The holders of the window as it was destroyed: the realisation's alone when every surface
    /// gave its hold back first.
    HeldAtDestruction(NativeWindowId, u32),
}

/// A window of the system of the reference realisation: no handle, which its surfaces of the
/// reference of the graphics card never read.
pub(crate) struct NoHandles;

impl raw_window_handle::HasWindowHandle for NoHandles {
    fn window_handle(
        &self,
    ) -> Result<raw_window_handle::WindowHandle<'_>, raw_window_handle::HandleError> {
        Err(raw_window_handle::HandleError::Unavailable)
    }
}

impl raw_window_handle::HasDisplayHandle for NoHandles {
    fn display_handle(
        &self,
    ) -> Result<raw_window_handle::DisplayHandle<'_>, raw_window_handle::HandleError> {
        Err(raw_window_handle::HandleError::Unavailable)
    }
}

/// The operations on the windows of the system, each with the thread that made it.
#[derive(Clone, Default)]
pub struct NativeLog(Arc<Mutex<Vec<(NativeOp, std::thread::ThreadId)>>>);

impl NativeLog {
    /// Writes `op`, made on the calling thread.
    fn write(&self, op: NativeOp) {
        self.0.locked().push((op, std::thread::current().id()));
    }

    /// The operations written so far.
    pub fn ops(&self) -> Vec<(NativeOp, std::thread::ThreadId)> {
        self.0.locked().clone()
    }
}

/// The windows of the system of the reference realisation: numbers, the displays given, and the
/// scale the system gives every window.
pub struct ReferenceNatives {
    next: u64,
    log: NativeLog,
    displays: Vec<DisplayInfo>,
    /// The scale every window is given.
    pub scale: f64,
    /// Whether the system refuses every change asked of a window.
    pub refuses_changes: bool,
    /// Whether the system refuses every window asked.
    pub refuses_creations: bool,
    /// Whether the system says a window minimised as it makes it; `None`, it does not say.
    pub created_minimized: Option<bool>,
    /// Whether the system says every window out of sight when it is asked; `None`, it does not say.
    pub occluded: Option<bool>,
    /// Whether the system does nothing of a window asked minimised, and says nothing of it: some
    /// managers of windows of Linux.
    pub ignores_minimizing: bool,
    /// Whether the next window created takes the identity of the last one destroyed.
    reuses_ids: bool,
    /// Whether only the line of the headers changes the window a child is over, as under Windows.
    leaves_owners: bool,
    /// That identity, not taken again yet.
    freed: Option<NativeWindowId>,
    /// Where each window is, which gives the display it is on.
    places: Vec<Place>,
    /// The display the system gives every window, whatever its place, when set.
    pub gives_display: Option<DisplayKey>,
    /// Whether the system has a menu of a window.
    pub has_menu: bool,
    /// Whether it opens that menu as the button comes up.
    pub menu_on_release: bool,
    /// Whether a program that lends its windows answers the button of their header that closes.
    pub lender_closes: bool,
    /// Where the system answers that the pointer is, in any window; none, and it does not say.
    pub pointer_px: Option<[f64; PAIR_PARTS]>,
    /// Called as the loop asks the display of a window, which it does while it opens one.
    #[cfg(test)]
    as_display_is_asked: Option<Box<dyn FnMut()>>,
}

/// Where a window of the reference realisation is, and its hold.
struct Place {
    id: NativeWindowId,
    hold: WindowKeepAlive,
    position_px: [i32; PAIR_PARTS],
    size_px: [u32; PAIR_PARTS],
    minimized: bool,
    maximized: bool,
    full_screen: bool,
    /// As `ReferenceNatives::pointer_px`, when the window was last lent.
    pointer_px: Option<[f64; PAIR_PARTS]>,
}

/// The window as the service of the headers reads it: no handle, at the scale of one.
impl HeaderWindow for Place {
    fn handle(&self) -> Option<raw_window_handle::WindowHandle<'_>> {
        None
    }

    fn scale(&self) -> f64 {
        1.0
    }

    fn full_screen(&self) -> bool {
        self.full_screen
    }

    fn maximized(&self) -> bool {
        self.maximized
    }

    fn display(&self) -> Option<DisplayKey> {
        None
    }

    fn size_px(&self) -> Option<[u32; PAIR_PARTS]> {
        Some(self.size_px)
    }

    fn pointer_px(&self) -> Option<[f64; PAIR_PARTS]> {
        self.pointer_px
    }
}

impl ReferenceNatives {
    /// Windows written into `log`, on the displays `displays`, at the scale of one.
    pub fn new(log: NativeLog, displays: Vec<DisplayInfo>) -> Self {
        Self {
            next: 1,
            log,
            displays,
            scale: 1.0,
            refuses_changes: false,
            refuses_creations: false,
            created_minimized: None,
            occluded: None,
            ignores_minimizing: false,
            reuses_ids: false,
            leaves_owners: false,
            freed: None,
            places: Vec::new(),
            gives_display: None,
            has_menu: true,
            menu_on_release: false,
            lender_closes: false,
            pointer_px: None,
            #[cfg(test)]
            as_display_is_asked: None,
        }
    }

    /// Notes that the system moved the window `id` to `position_px`, as an event of the system
    /// says it: the display it gives it follows.
    pub fn moved(&mut self, id: NativeWindowId, position_px: [i32; PAIR_PARTS]) {
        if let Some(place) = self.places.iter_mut().find(|place| place.id == id) {
            place.position_px = position_px;
        }
    }

    /// Gives `displays` as the displays of the system from now on.
    pub fn set_displays(&mut self, displays: Vec<DisplayInfo>) {
        self.displays = displays;
    }
}

impl NativeWindows for ReferenceNatives {
    fn create(
        &mut self,
        spec: &WindowSpec,
        parent: Option<NativeWindowId>,
    ) -> Result<NativeCreated, WindowError> {
        if self.refuses_creations {
            return Err(WindowError::new(
                crate::codes::SYSTEM_REFUSED,
                t3dd_base::message!("the reference system refuses every window"),
            ));
        }
        let id = self.freed.take().unwrap_or_else(|| {
            let id = NativeWindowId(self.next);
            self.next += 1;
            id
        });
        self.log.write(match parent {
            Some(parent) => NativeOp::CreatedOver(id, parent),
            None => NativeOp::Created(id),
        });
        self.places.push(Place {
            id,
            hold: WindowKeepAlive::new(Arc::new(NoHandles)),
            position_px: [0, 0],
            size_px: spec.size_px.unwrap_or_default(),
            minimized: self.created_minimized == Some(true),
            maximized: false,
            full_screen: spec.mode != WindowMode::Windowed,
            pointer_px: None,
        });
        Ok(NativeCreated {
            id,
            size_px: spec.size_px.unwrap_or_default(),
            position_px: [0, 0],
            scale: self.scale,
            minimized: self.created_minimized,
            own_close: false,
        })
    }

    fn change(&mut self, id: NativeWindowId, change: &WindowChange) -> Result<(), WindowError> {
        if self.refuses_changes {
            return Err(WindowError::new(
                crate::codes::SYSTEM_REFUSED,
                t3dd_base::message!("the reference system refuses every change"),
            ));
        }
        if let Some(place) = self.places.iter_mut().find(|place| place.id == id) {
            match change {
                WindowChange::Position(position_px) => place.position_px = *position_px,
                WindowChange::Size(size_px) => place.size_px = *size_px,
                WindowChange::Minimized(on) => place.minimized = *on && !self.ignores_minimizing,
                WindowChange::Maximized(on) => place.maximized = *on,
                WindowChange::Mode(mode) => {
                    place.full_screen = *mode != WindowMode::Windowed;
                }
                _ => {}
            }
        }
        self.log.write(NativeOp::Changed(id, change.clone()));
        Ok(())
    }

    /// By itself, or by the line of the headers alone (`leaves_owners`).
    fn put_over(&mut self, id: NativeWindowId, parent: NativeWindowId, tied: bool) -> bool {
        let over = tied || !self.leaves_owners;
        if over {
            self.log.write(NativeOp::PutOver(id, parent));
        }
        over
    }

    fn destroy(&mut self, id: NativeWindowId) {
        if let Some(place) = self.places.iter().find(|place| place.id == id) {
            self.log
                .write(NativeOp::HeldAtDestruction(id, place.hold.holders()));
        }
        self.log.write(NativeOp::Destroyed(id));
        self.places.retain(|place| place.id != id);
        self.freed = self.reuses_ids.then_some(id);
    }

    fn keep_alive(&mut self, id: NativeWindowId) -> Option<WindowKeepAlive> {
        self.places
            .iter()
            .find(|place| place.id == id)
            .map(|place| place.hold.clone())
    }

    fn display_of(&mut self, id: NativeWindowId) -> Option<DisplayKey> {
        #[cfg(test)]
        if let Some(asked) = &mut self.as_display_is_asked {
            asked();
        }
        if self.gives_display.is_some() {
            return self.gives_display;
        }
        let place = self.places.iter().find(|place| place.id == id)?;
        let centre = crate::window::centre_of(place.position_px, place.size_px);
        self.displays
            .iter()
            .find(|display| crate::window::DisplayBounds::of(display).holds(centre))
            .map(|display| display.key)
    }

    fn occluded(&mut self, _id: NativeWindowId) -> Option<bool> {
        self.occluded
    }

    fn minimized(&mut self, id: NativeWindowId) -> Option<bool> {
        let place = self.places.iter().find(|place| place.id == id)?;
        Some(place.minimized)
    }

    fn header_window(&mut self, id: NativeWindowId) -> Option<&dyn HeaderWindow> {
        let place = self.places.iter_mut().find(|place| place.id == id)?;
        place.pointer_px = self.pointer_px;
        Some(place)
    }

    /// No motion is heard of a system here.
    fn hear_motions(&mut self, _on: bool) {}

    /// A window without a frame: its two corners are one.
    fn frame_of(&mut self, id: NativeWindowId) -> Option<WindowFrame> {
        self.places
            .iter()
            .find(|place| place.id == id)
            .map(|place| WindowFrame {
                inner_px: place.position_px,
                outer_px: place.position_px,
                outer_size_px: place.size_px,
            })
    }

    fn place_of(&mut self, id: NativeWindowId) -> Option<WindowPlace> {
        let display = self.display_of(id)?;
        let [left, top] = self
            .displays
            .iter()
            .find(|known| known.key == display)?
            .position_px;
        let [x, y] = self.places.iter().find(|place| place.id == id)?.position_px;
        Some(WindowPlace::OnDisplay {
            display,
            at_px: [x - left, y - top],
        })
    }

    fn drag(&mut self, id: NativeWindowId) -> Result<(), WindowError> {
        self.log.write(NativeOp::Dragged(id));
        Ok(())
    }

    fn drag_edge(&mut self, id: NativeWindowId, edge: WindowEdge) -> Result<(), WindowError> {
        self.log.write(NativeOp::EdgeDragged(id, edge));
        Ok(())
    }

    fn window_menu(
        &mut self,
        id: NativeWindowId,
        at_px: [f64; PAIR_PARTS],
    ) -> Result<(), WindowError> {
        if !self.has_menu {
            return Err(WindowError::new(
                crate::codes::MENU_UNAVAILABLE,
                t3dd_base::message!("the reference system has no menu of a window"),
            ));
        }
        self.log.write(NativeOp::MenuOpened(id, at_px));
        Ok(())
    }

    fn header_closes(&mut self, _: NativeWindowId) -> bool {
        self.lender_closes
    }

    fn lower(&mut self, id: NativeWindowId) -> Result<(), WindowError> {
        self.log.write(NativeOp::Lowered(id));
        Ok(())
    }

    fn window_menu_on_release(&self) -> bool {
        self.menu_on_release
    }

    fn displays(&mut self) -> &mut dyn DisplaySource {
        self
    }
}

impl DisplaySource for ReferenceNatives {
    fn read(&mut self, out: &mut DisplayTable) -> DisplayReadOutcome {
        out.clear();
        for display in &self.displays {
            out.push(*display);
        }
        if self.displays.is_empty() {
            DisplayReadOutcome::NoDisplay
        } else {
            DisplayReadOutcome::Read
        }
    }

    fn notifies_changes(&self) -> bool {
        false
    }

    fn reads(&self) -> crate::display::DisplayReads {
        crate::display::DisplayReads::default()
    }
}

/// Fixed (format): the size of the display of the tests, a common display, in pixels.
const ONE_DISPLAY_SIZE_PX: [u32; PAIR_PARTS] = [1920, 1080];

/// A display of `ONE_DISPLAY_SIZE_PX` at the origin of the desktop, its key 1: the display of the
/// tests.
pub fn one_display() -> DisplayInfo {
    DisplayInfo {
        key: DisplayKey(1),
        name: None,
        position_px: [0, 0],
        size_px: ONE_DISPLAY_SIZE_PX,
        scale: 1.0,
        nominal: None,
        variable_range: None,
        hdr: crate::display::HdrCaps::default(),
    }
}

/// What wakes the reference loop: an unpark of its thread, its wakes counted, which tells a
/// return of its sleep the engine caused from one the system gave of itself.
pub struct ThreadWaker {
    thread: Thread,
    wakes: AtomicU64,
}

impl LoopWaker for ThreadWaker {
    fn wake(&self) {
        self.wakes.fetch_add(1, Ordering::SeqCst);
        self.thread.unpark();
    }
}

/// An event the test hands the reference loop.
#[derive(Clone, PartialEq, Debug)]
pub enum OwnedEvent {
    /// A key.
    Key {
        /// The window.
        window: NativeWindowId,
        /// Its usage.
        code: u16,
        /// Pressed or released.
        down: bool,
        /// Written by the system itself.
        synthetic: bool,
    },
    /// A focus.
    Focus {
        /// The window.
        window: NativeWindowId,
        /// Whether it has it.
        focused: bool,
    },
    /// A size the system gives a window, as it says it after a change asked of it.
    Resized {
        /// The window.
        window: NativeWindowId,
        /// Its inner size, in pixels.
        size_px: [u32; PAIR_PARTS],
    },
    /// The system takes the surfaces back.
    Suspended,
    /// The system gives the surfaces back.
    Resumed,
    /// The displays the system gives from now on, notified as the system notifies them: read again
    /// in the same passage.
    Displays(Vec<DisplayInfo>),
    /// The system moved a window, as its event says it: the display it gives the window follows.
    Moved {
        /// The window.
        window: NativeWindowId,
        /// Its position on the desktop, in pixels.
        position_px: [i32; PAIR_PARTS],
    },
    /// The system asks a window drawn again: what covered it went.
    RedrawRequested {
        /// The window.
        window: NativeWindowId,
    },
}

/// The reference realisation of the loop: on the thread that made it.
pub struct ReferenceBackend {
    waker: Arc<ThreadWaker>,
    events: Receiver<OwnedEvent>,
    natives: ReferenceNatives,
    /// The passages of the loop the engine caused: a wake, a time reached, the first.
    passages: Arc<AtomicU64>,
}

impl ReferenceBackend {
    /// The loop of the calling thread, its windows written into `log`, on `displays`; the sender
    /// of its events, and the count of its passages.
    pub fn new(
        log: NativeLog,
        displays: Vec<DisplayInfo>,
    ) -> (Self, Sender<OwnedEvent>, Arc<AtomicU64>) {
        let (send, events) = channel();
        let passages = Arc::new(AtomicU64::new(0));
        let backend = Self {
            waker: Arc::new(ThreadWaker {
                thread: std::thread::current(),
                wakes: AtomicU64::new(0),
            }),
            events,
            natives: ReferenceNatives::new(log, displays),
            passages: Arc::clone(&passages),
        };
        (backend, send, passages)
    }

    /// The same, the next window created given the identity of the last one destroyed, as a system
    /// does whose identity is an address.
    #[must_use]
    pub fn reusing_ids(mut self) -> Self {
        self.natives.reuses_ids = true;
        self
    }

    /// One passage: the events, then the requests.
    fn passage(&mut self, host: &mut dyn PumpHost) {
        self.passages.fetch_add(1, Ordering::Relaxed);
        while let Ok(event) = self.events.try_recv() {
            let now = host.now();
            match event {
                OwnedEvent::Key {
                    window,
                    code,
                    down,
                    synthetic,
                } => host.on_event(
                    &PlatformEvent::Key {
                        window,
                        code: Some(code),
                        logical: LogicalKey::Unknown,
                        down,
                        repeat: false,
                        synthetic,
                    },
                    now,
                ),
                OwnedEvent::Focus { window, focused } => {
                    host.on_event(
                        &PlatformEvent::Focus {
                            window,
                            focused,
                            minimized: None,
                        },
                        now,
                    );
                }
                OwnedEvent::Resized { window, size_px } => host.on_event(
                    &PlatformEvent::Resized {
                        window,
                        size_px,
                        minimized: None,
                        maximized: None,
                    },
                    now,
                ),
                OwnedEvent::RedrawRequested { window } => {
                    host.on_event(&PlatformEvent::RedrawRequested { window }, now);
                }
                OwnedEvent::Suspended => host.on_event(&PlatformEvent::Suspended, now),
                OwnedEvent::Resumed => host.on_event(&PlatformEvent::Resumed, now),
                OwnedEvent::Displays(displays) => {
                    self.natives.set_displays(displays);
                    host.displays_notified();
                }
                OwnedEvent::Moved {
                    window,
                    position_px,
                } => {
                    self.natives.moved(window, position_px);
                    host.on_event(
                        &PlatformEvent::Moved {
                            window,
                            position_px,
                        },
                        now,
                    );
                }
            }
        }
        // The order of a passage: the requests, then the turn read again.
        host.take_requests(&mut self.natives);
    }
}

impl WindowBackend for ReferenceBackend {
    fn waker(&self) -> Arc<dyn LoopWaker> {
        Arc::clone(&self.waker) as Arc<dyn LoopWaker>
    }

    fn floats_children(&self) -> bool {
        true
    }

    fn run(mut self: Box<Self>, host: &mut dyn PumpHost) -> Result<(), WindowError> {
        let mut seen = self.waker.wakes.load(Ordering::SeqCst);
        self.passage(host);
        loop {
            if host.leave_asked() {
                host.exiting(&mut self.natives);
                return Ok(());
            }
            let due = host.next_turn_due();
            match due {
                Some(at) => {
                    let ahead = at.0.saturating_sub(host.now().0);
                    std::thread::park_timeout(Duration::from_nanos(ahead));
                }
                None => std::thread::park(),
            }
            // A return of the sleep neither a wake nor a time reached caused is no passage.
            let wakes = self.waker.wakes.load(Ordering::SeqCst);
            let reached = due.is_some_and(|at| host.now() >= at);
            if wakes == seen && !reached {
                continue;
            }
            seen = wakes;
            self.passage(host);
        }
    }
}

/// Fixed (format): the time after a turn asked within which the suite takes its passage as come,
/// past which as never come. It tells a passage that came from one that never did, without
/// measuring a delay: shorter than `TURN_GAP`, which the suite sets itself, and long beside the
/// wake of a sleeping thread.
pub const TURN_LATE_LIMIT: NanoDuration = NanoDuration(400_000_000);

/// Fixed (format): the gap between two turns the suite asks one after the other.
pub const TURN_GAP: NanoDuration = NanoDuration(500_000_000);

/// The writer of the tests: counts the passages due, and asks the next of `remaining` turns,
/// `TURN_GAP` after each, writing when each came.
#[derive(Clone, Default)]
pub struct CountingWriter {
    /// The time each passage due came at.
    pub came: Arc<Mutex<Vec<Nanos>>>,
    /// The turns still to ask after a passage due.
    pub remaining: Arc<AtomicU64>,
}

impl crate::pump::TurnWriter for CountingWriter {
    fn served(&mut self, _window: crate::client::WindowId, now: Nanos) -> Option<Nanos> {
        self.came.locked().push(now);
        self.remaining
            .try_update(Ordering::Relaxed, Ordering::Relaxed, |left| {
                left.checked_sub(1)
            })
            .ok()?;
        Some(now.saturating_add(TURN_GAP))
    }
}

#[cfg(test)]
mod tests {
    use core::num::{NonZeroU16, NonZeroUsize};
    use core::time::Duration;
    use std::sync::atomic::{AtomicU32, Ordering};
    use std::sync::{Arc, Mutex};

    use t3dd_base::sync::MutexThroughPoison;
    use t3dd_base::test_support::{
        Outcome, TEST_WAIT_LIMIT, allocations_of, handle_at, until_within,
    };
    use t3dd_base::{MonotonicClock, Nanos};
    use t3dd_input::settings::Background;
    use t3dd_input::{
        AXIS_CODES, BUTTON_CODES, BoardShape, FocusRules, InputKind, InputRecord, InputRings,
        InputShared, ProducerKind, RecordFlags, RingSizes, StampRules, TouchPhase,
    };
    use t3dd_module::EngineEnd;
    use t3dd_tasks::DedicatedClass;

    use super::{
        CountingWriter, NativeLog, NativeOp, ReferenceBackend, ReferenceNatives, TURN_GAP,
        TURN_LATE_LIMIT,
    };
    use crate::backend::{
        LoopWaker, NativeWindowId, PlatformEvent, PumpHost, WheelUnit, WindowBackend, WindowError,
    };
    use crate::client::{
        ChildRole, ChildWindow, PumpShared, WindowChange, WindowClient, WindowId, WindowMode,
        WindowPlace, WindowPlacement, WindowRaise, WindowSpec,
    };
    use crate::cursor::{CursorIcon, CursorMode};
    use crate::display::{DisplayInfo, DisplayKey};
    use crate::drawn_buttons::WindowEdge;
    use crate::event_line::{EventLine, EventWindows, WindowFrame};
    use crate::header::{
        HeaderLine, HeaderMoment, HeaderPress, HeaderWindow, HeaderWindows, WindowHeader,
    };
    use crate::keepalive::WindowKeepAlive;
    use crate::keys::{KeyModifiers, LogicalKey, NamedKey};
    use crate::line::{LineWindows, SurfaceLine, SurfaceState, WindowNotice};
    use crate::pump::{
        LifeState, PumpCore, PumpOutlets, PumpProducers, RunningHost, WindowPump, WindowSettings,
        apply_settings,
    };
    use crate::settings::ClosePolicy;
    use crate::window::{SlotState, compact};

    /// The pause between two looks of a wait of a test.
    const LOOK_PAUSE: Duration = Duration::from_millis(1);

    /// The pixels of a line of the wheel in the tests.
    const PIXELS_PER_LINE: f32 = 16.0;

    /// Counts the requests of the loop to stop the engine.
    #[derive(Default)]
    struct CountingEnd {
        asked: AtomicU32,
    }

    impl EngineEnd for CountingEnd {
        fn ask_stop(&self) {
            self.asked.fetch_add(1, Ordering::Relaxed);
        }

        fn stop_and_wait(&self) {
            self.asked.fetch_add(1, Ordering::Relaxed);
        }
    }

    fn sized(count: usize) -> NonZeroUsize {
        NonZeroUsize::new(count).unwrap_or(NonZeroUsize::MIN)
    }

    fn settings() -> WindowSettings {
        WindowSettings {
            pump_class: DedicatedClass::Critical,
            max: sized(4),
            request_capacity: sized(16),
            display_max: sized(2),
            title_max_bytes: sized(64),
            read_retries: 4,
            close_policy: ClosePolicy::Stop,
            initial_size_permille: 750,
            pixels_per_line: PIXELS_PER_LINE,
            notice_capacity: 16,
            surface_release_warn_ms: 250,
            display_poll_ms: 2_000,
        }
    }

    fn client() -> WindowClient {
        super::test_client(sized(4), sized(16), sized(2), sized(64))
    }

    /// A display of 1920 by 1080 pixels at the origin of the desktop.
    fn display() -> DisplayInfo {
        super::one_display()
    }

    /// The rings of the input, and the ring of the window opened.
    fn rings() -> (InputRings, PumpProducers) {
        let sizes = RingSizes {
            records: sized(256),
            touch_points: NonZeroU16::new(4).unwrap_or(NonZeroU16::MIN),
        };
        let shared = Arc::new(InputShared::new(
            BoardShape {
                slots: NonZeroU16::new(16).unwrap_or(NonZeroU16::MIN),
                button_codes: NonZeroU16::new(BUTTON_CODES).unwrap_or(NonZeroU16::MIN),
                axes: NonZeroU16::new(AXIS_CODES).unwrap_or(NonZeroU16::MIN),
            },
            StampRules::new(false, 50),
            FocusRules {
                release: true,
                background: Background::Ignore,
            },
            sizes,
            0,
        ));
        let mut rings = InputRings::new(shared, sizes);
        let Some(ring) = rings.open_producer(ProducerKind::Window) else {
            panic!("the ring of the window opens");
        };
        (rings, PumpProducers::of_ring(ring))
    }

    /// Every record the boundary takes now.
    fn drained(rings: &mut InputRings) -> Vec<InputRecord> {
        let mut out = Vec::new();
        rings.drain(Nanos(u64::MAX), &mut |record| out.push(*record));
        out
    }

    fn spec() -> WindowSpec {
        WindowSpec::windowed_for_tests("test", Some([640, 480]))
    }

    /// The window of `spec` asked of `client`; fails with `what` when refused.
    #[track_caller]
    fn asked(client: &WindowClient, what: &str) -> WindowId {
        let Ok(id) = client.request_create(&spec()) else {
            panic!("{what}");
        };
        id
    }

    /// A turn of the loop `core` over `natives`, its parts given apart: a test reads the client
    /// meanwhile.
    fn turn_of(core: &mut PumpCore, end: &CountingEnd, natives: &mut ReferenceNatives) {
        RunningHost { core, end }.take_requests(natives);
    }

    /// The life of the tests: `client`, the ring of `producers`, nothing told.
    fn life(client: &WindowClient, producers: PumpProducers) -> LifeState {
        LifeState {
            opener: None,
            client: client.clone(),
            producers,
            outlets: PumpOutlets::default(),
            settings: settings(),
        }
    }

    /// A loop driven by hand, with the ring of the window.
    struct Driven {
        core: PumpCore,
        client: WindowClient,
        rings: InputRings,
        natives: ReferenceNatives,
        log: NativeLog,
        end: CountingEnd,
        clock: MonotonicClock,
        ids: Vec<WindowId>,
    }

    impl Driven {
        /// The loop, its `count` windows created, without a display.
        fn new(count: usize) -> Self {
            Self::on(count, vec![display()], 1.0)
        }

        /// The loop on `displays`, its `count` windows created at the scale `scale`.
        fn on(count: usize, displays: Vec<DisplayInfo>, scale: f64) -> Self {
            let client = client();
            apply_settings(&client.shared, &settings());
            let (rings, producers) = rings();
            let clock = MonotonicClock::start();
            let core = PumpCore::new(life(&client, producers), clock);
            let log = NativeLog::default();
            let mut natives = ReferenceNatives::new(log.clone(), displays);
            natives.scale = scale;
            let mut driven = Self {
                core,
                client,
                rings,
                natives,
                log,
                end: CountingEnd::default(),
                clock,
                ids: Vec::new(),
            };
            for _ in 0..count {
                let id = asked(&driven.client, "a window is asked");
                driven.ids.push(id);
            }
            driven.turn();
            // The attaches of the devices of the window, taken.
            drained(&mut driven.rings);
            driven
        }

        fn turn(&mut self) {
            turn_of(&mut self.core, &self.end, &mut self.natives);
        }

        /// The window of the system the loop holds under `id`.
        #[track_caller]
        fn native_of(&self, id: WindowId) -> NativeWindowId {
            let held = self.core.table.native_of(id);
            held.map_or_else(|| panic!("the window is open"), |(_, native)| native)
        }

        /// The displays read again at the next passage, asked by the client, then that passage.
        #[track_caller]
        fn reread(&mut self) {
            assert!(
                self.client.request_display_reread().is_ok(),
                "a new read of the displays is asked"
            );
            self.turn();
        }

        /// The system shows `displays` now, read again at the next passage.
        #[track_caller]
        fn shows(&mut self, displays: Vec<DisplayInfo>) {
            self.natives.set_displays(displays);
            self.reread();
        }

        fn event(&mut self, event: &PlatformEvent<'_>) {
            let now = self.clock.now();
            let mut host = RunningHost {
                core: &mut self.core,
                end: &self.end,
            };
            host.on_event(event, now);
        }

        /// The window of the system the reference realisation gave the window `at`.
        fn native(at: usize) -> NativeWindowId {
            NativeWindowId(u64::try_from(at).unwrap_or(0) + 1)
        }

        fn key(&mut self, window: usize, code: u16, down: bool, synthetic: bool) {
            self.event(&PlatformEvent::Key {
                window: Self::native(window),
                code: Some(code),
                logical: LogicalKey::Unknown,
                down,
                repeat: false,
                synthetic,
            });
        }

        fn focus(&mut self, window: usize, focused: bool) {
            self.event(&PlatformEvent::Focus {
                window: Self::native(window),
                focused,
                minimized: None,
            });
        }

        /// The reads of the displays the loop made.
        fn display_reads(&self) -> u64 {
            self.client
                .shared
                .counts
                .display_reads
                .load(Ordering::Relaxed)
        }

        /// The changes of the displays the loop published.
        fn display_changes(&self) -> u64 {
            self.client
                .shared
                .counts
                .display_changes_published
                .load(Ordering::Relaxed)
        }
    }

    /// The fronts of keys in `records`: (code, down, synthetic, window).
    fn fronts(records: &[InputRecord]) -> Vec<(u16, bool, bool, u32)> {
        records
            .iter()
            .filter(|record| record.kind == InputKind::Key)
            .map(|record| {
                (
                    record.code,
                    record.pressed().unwrap_or(false),
                    record.flags.contains(RecordFlags::SYNTHETIC),
                    record.window,
                )
            })
            .collect()
    }

    /// What the line of the headers of the tests was told, and what it answers to a press.
    #[derive(Default)]
    struct Told {
        moments: Vec<(WindowId, HeaderMoment)>,
        places: Vec<(WindowId, [i32; 2])>,
        pointer: Option<[f64; 2]>,
        press: Option<HeaderPress>,
        /// What a move of the pointer answers.
        pulled: Option<HeaderPress>,
        release: Option<HeaderPress>,
        cursor: Option<CursorIcon>,
        refused: Vec<(HeaderPress, &'static str)>,
        /// Whether a finger or the mouse presses, each time it is said.
        fingers: Vec<bool>,
        draws: bool,
        served: u32,
        leaves: bool,
        shows: bool,
        shown: Vec<WindowId>,
        ties: bool,
        tied: Vec<WindowId>,
        due: Option<Nanos>,
        ends: bool,
        /// The window a menu of the system opens over at the next turn.
        menu_over: Option<WindowId>,
    }

    /// The line of the headers of the tests: writes what it is told.
    struct TellingLine(Arc<Mutex<Told>>);

    impl HeaderLine for TellingLine {
        fn moment(&mut self, id: WindowId, moment: HeaderMoment, _: &dyn HeaderWindow, _: Nanos) {
            self.0.locked().moments.push((id, moment));
        }
        fn placed(&mut self, id: WindowId, position_px: [i32; 2]) {
            self.0.locked().places.push((id, position_px));
        }
        fn pointer(
            &mut self,
            _: WindowId,
            at_px: Option<[f64; 2]>,
            _: &dyn HeaderWindow,
        ) -> HeaderPress {
            let mut told = self.0.locked();
            told.pointer = at_px;
            told.pulled.take().unwrap_or(HeaderPress::Passed)
        }
        fn pressed(&mut self, _: WindowId, _: &dyn HeaderWindow) -> HeaderPress {
            self.0.locked().press.unwrap_or(HeaderPress::Passed)
        }
        fn draws_buttons(&self) -> bool {
            self.0.locked().draws
        }
        fn released(&mut self, _: WindowId, _: &dyn HeaderWindow) -> HeaderPress {
            self.0.locked().release.unwrap_or(HeaderPress::Passed)
        }
        fn second_pressed(&mut self, _: WindowId, _: &dyn HeaderWindow) -> HeaderPress {
            self.0.locked().press.unwrap_or(HeaderPress::Passed)
        }
        fn middle_pressed(&mut self, _: WindowId, _: &dyn HeaderWindow) -> HeaderPress {
            self.0.locked().press.unwrap_or(HeaderPress::Passed)
        }
        fn by_finger(&mut self, _: WindowId, on: bool) {
            self.0.locked().fingers.push(on);
        }
        fn cursor(&self, _: WindowId) -> Option<CursorIcon> {
            self.0.locked().cursor
        }
        fn refused(&mut self, _: WindowId, asked: HeaderPress, refusal: &WindowError) {
            self.0
                .locked()
                .refused
                .push((asked, refusal.code().as_str()));
        }
        fn leave_full_screen(&mut self, _: WindowId, _: &dyn HeaderWindow, _: Nanos) -> bool {
            self.0.locked().leaves
        }
        fn put_over(&mut self, id: WindowId, _: &dyn HeaderWindow, over: &WindowKeepAlive) -> bool {
            assert!(
                over.holders() > 1,
                "the window under it is held by the loop"
            );
            let mut told = self.0.locked();
            told.tied.push(id);
            told.ties
        }
        fn show_raised(&mut self, id: WindowId, _: &dyn HeaderWindow) -> bool {
            let mut told = self.0.locked();
            told.shown.push(id);
            told.shows
        }
        fn serve(&mut self, windows: &mut dyn HeaderWindows, _: Nanos) {
            let mut told = self.0.locked();
            told.served += 1;
            if let Some(over) = told.menu_over.take() {
                windows.menu_open(over, true);
                windows.menu_open(over, false);
            }
        }
        fn due(&self) -> Option<Nanos> {
            self.0.locked().due
        }
        fn ended(&self) -> bool {
            self.0.locked().ends
        }
    }

    /// A loop with a window of the system's header, then one of ours, the headers served.
    fn with_headers() -> (Driven, WindowId, Arc<Mutex<Told>>) {
        let mut driven = Driven::new(1);
        let told = Arc::new(Mutex::new(Told::default()));
        let line = Arc::clone(&told);
        let served = driven
            .client
            .serve_headers(Box::new(move || Box::new(TellingLine(line))));
        assert!(served.is_ok());
        let Ok(own) = driven.client.request_create(&WindowSpec {
            header: WindowHeader::Own,
            decorations: false,
            ..spec()
        }) else {
            panic!("a window whose header is ours is asked");
        };
        driven.turn();
        (driven, own, told)
    }

    /// The moments told since the last look.
    fn moments(told: &Mutex<Told>) -> Vec<(WindowId, HeaderMoment)> {
        core::mem::take(&mut told.locked().moments)
    }

    #[test]
    fn a_header_of_ours_is_refused_until_it_is_served() {
        let driven = Driven::new(0);
        let own = WindowSpec {
            header: WindowHeader::Own,
            ..spec()
        };
        let code = || {
            driven
                .client
                .request_create(&own)
                .map_err(|error| error.code())
        };
        assert_eq!(code(), Err(crate::codes::HEADER_NEEDS_SYSTEM_UI));
        driven.client.headers_unavailable();
        assert_eq!(code(), Err(crate::codes::HEADER_UNAVAILABLE));
        driven.client.headers_absent();
        assert_eq!(code(), Err(crate::codes::HEADER_NEEDS_SYSTEM_UI));
        assert!(driven.client.request_create(&spec()).is_ok());
    }

    #[test]
    fn the_line_of_the_headers_is_told_the_windows_of_ours_alone() {
        let (mut driven, own, told) = with_headers();
        assert_eq!(moments(&told), [(own, HeaderMoment::Opened)]);
        let view = driven.client.window(own).map(|view| view.header);
        assert_eq!(view, Ok(WindowHeader::Own));
        let mut host = RunningHost {
            core: &mut driven.core,
            end: &driven.end,
        };
        // The window 0 has the header of the system: nothing of it is told.
        for window in [Driven::native(0), Driven::native(1)] {
            host.header_moment(&mut driven.natives, window, HeaderMoment::Changed);
        }
        host.header_pointer(&mut driven.natives, Driven::native(0), Some([1.0, 2.0]));
        assert_eq!(told.locked().pointer, None);
        host.header_pointer(&mut driven.natives, Driven::native(1), Some([1.0, 2.0]));
        assert_eq!(told.locked().pointer, Some([1.0, 2.0]));
        assert_eq!(moments(&told), [(own, HeaderMoment::Changed)]);
        assert!(driven.client.request_destroy(own).is_ok());
        driven.turn();
        assert_eq!(moments(&told), [(own, HeaderMoment::Closing)]);
        // What the line attached to a window goes before it, whoever draws its header.
        let system = driven.ids[0];
        assert!(driven.client.request_destroy(system).is_ok());
        driven.turn();
        assert_eq!(moments(&told), [(system, HeaderMoment::Closing)]);
    }

    #[test]
    fn a_press_a_header_takes_drags_maximises_or_minimises() {
        let (mut driven, own, told) = with_headers();
        let press = |driven: &mut Driven, asked| {
            told.locked().press = Some(asked);
            let mut host = RunningHost {
                core: &mut driven.core,
                end: &driven.end,
            };
            host.header_pressed(&mut driven.natives, Driven::native(1))
        };
        assert!(!press(&mut driven, HeaderPress::Passed));
        assert!(press(&mut driven, HeaderPress::Taken));
        assert!(press(&mut driven, HeaderPress::Drag));
        // A pointer held in place is not over the header.
        let hold = |driven: &mut Driven, mode| {
            let asked = driven
                .client
                .request_changes(own, &[WindowChange::Cursor(mode)]);
            assert!(asked.is_ok());
            driven.turn();
        };
        hold(&mut driven, CursorMode::Locked);
        assert!(!press(&mut driven, HeaderPress::Taken));
        hold(&mut driven, CursorMode::Visible);
        let dragged = NativeOp::Dragged(Driven::native(1));
        assert!(driven.log.ops().iter().any(|(op, _)| *op == dragged));
        let maximized = |driven: &Driven| driven.client.window(own).map(|view| view.maximized).ok();
        assert!(press(&mut driven, HeaderPress::ToggleMaximized));
        assert_eq!(maximized(&driven), Some(true));
        assert!(press(&mut driven, HeaderPress::ToggleMaximized));
        assert_eq!(maximized(&driven), Some(false));
        assert!(press(&mut driven, HeaderPress::Minimize));
        let minimized = driven.client.window(own).map(|view| view.minimized);
        assert_eq!(minimized, Ok(true));
    }

    /// A press pulled far enough: the window is put back under the point the pointer holds, then the
    /// system drags it. Fault posed: the answer to a move of the pointer not read → no window moves.
    #[test]
    fn a_header_pulled_by_the_pointer_is_dragged_from_its_place() {
        let (mut driven, _, told) = with_headers();
        told.locked().pulled = Some(HeaderPress::DragFrom([40, 30]));
        let mut host = RunningHost {
            core: &mut driven.core,
            end: &driven.end,
        };
        let native = Driven::native(1);
        for _ in 0..2 {
            host.header_pointer(&mut driven.natives, native, Some([1.0, 2.0]));
        }
        let ops = ops_of(&driven, |op| {
            let moved = *op == NativeOp::Changed(native, WindowChange::Position([40, 30]));
            let dragged = *op == NativeOp::Dragged(native);
            (moved || dragged).then_some(dragged)
        });
        assert_eq!(ops, [false, true], "put at its place, then dragged, once");
    }

    /// A window put under the pointer that pulls it says its pointer again once it is there, which
    /// nothing else tells of one that rests. Fault posed: the move not followed → no drag begins.
    #[test]
    fn a_window_put_under_the_pointer_says_the_pointer_again() {
        let (mut driven, _, told) = with_headers();
        let native = Driven::native(1);
        told.locked().pulled = Some(HeaderPress::MoveTo([40, 30]));
        RunningHost {
            core: &mut driven.core,
            end: &driven.end,
        }
        .header_pointer(&mut driven.natives, native, Some([1.0, 2.0]));
        told.locked().pulled = Some(HeaderPress::Drag);
        driven.turn();
        assert!(told.locked().pulled.is_some(), "not there yet");
        for left in [40, 50] {
            told.locked().pulled = Some(HeaderPress::Drag);
            driven.event(&PlatformEvent::Moved {
                window: native,
                position_px: [left, 30],
            });
            driven.turn();
        }
        let ops = ops_of(&driven, |op| {
            let put = *op == NativeOp::Changed(native, WindowChange::Position([40, 30]));
            let dragged = *op == NativeOp::Dragged(native);
            (put || dragged).then_some(dragged)
        });
        assert_eq!(ops, [false, true], "put there, then dragged, once");
    }

    /// The operations of the window whose header is ours that `take` keeps, in order.
    fn ops_of<T>(driven: &Driven, take: impl Fn(&NativeOp) -> Option<T>) -> Vec<T> {
        driven
            .log
            .ops()
            .iter()
            .filter_map(|(op, _)| take(op))
            .collect()
    }

    /// Fault posed: the release not told to the line, the button of close never closes.
    #[test]
    fn a_header_that_draws_its_buttons_closes_resizes_and_leaves_the_full_screen() {
        let (mut driven, own, told) = with_headers();
        let window = Driven::native(1);
        told.locked().press = Some(HeaderPress::Resize(WindowEdge::SouthEast));
        let mut host = RunningHost {
            core: &mut driven.core,
            end: &driven.end,
        };
        assert!(host.header_pressed(&mut driven.natives, window));
        told.locked().release = Some(HeaderPress::Close);
        host.header_released(&mut driven.natives, window);
        // The program is asked, and may refuse: the window is there still.
        assert_eq!(driven.end.asked.load(Ordering::Relaxed), 1);
        // Lent by a program that answers its close itself: the module is asked nothing.
        driven.natives.lender_closes = true;
        host.header_released(&mut driven.natives, window);
        assert_eq!(driven.end.asked.load(Ordering::Relaxed), 1);
        assert!(driven.client.window(own).is_ok());
        let edges = ops_of(&driven, |op| match op {
            NativeOp::EdgeDragged(id, edge) => Some((*id, *edge)),
            _ => None,
        });
        assert_eq!(edges, [(window, WindowEdge::SouthEast)]);
        let full = WindowChange::Mode(WindowMode::Borderless { display: None });
        assert!(driven.client.request_changes(own, &[full]).is_ok());
        driven.turn();
        told.locked().release = Some(HeaderPress::LeaveFullScreen);
        let mut host = RunningHost {
            core: &mut driven.core,
            end: &driven.end,
        };
        host.header_released(&mut driven.natives, window);
        let left = NativeOp::Changed(window, WindowChange::Mode(WindowMode::Windowed));
        assert!(driven.log.ops().iter().any(|(op, _)| *op == left));
    }

    /// Down where the system takes it then, up where the window pressed holds the pointer until
    /// then; a system without one is told to the line. Fault posed: the menu opened at once under
    /// X11 → the second look is red.
    #[test]
    fn the_menu_of_a_window_opens_when_the_system_can_take_the_pointer() {
        let (mut driven, _, told) = with_headers();
        let window = Driven::native(1);
        told.locked().press = Some(HeaderPress::WindowMenu);
        let menus = |driven: &Driven| {
            ops_of(driven, |op| match op {
                NativeOp::MenuOpened(id, at) => Some((*id, *at)),
                _ => None,
            })
        };
        let second = |driven: &mut Driven, down| {
            let mut host = RunningHost {
                core: &mut driven.core,
                end: &driven.end,
            };
            host.header_pointer(&mut driven.natives, window, Some([30.0, 12.0]));
            host.header_second(&mut driven.natives, window, down)
        };
        assert!(second(&mut driven, true));
        assert_eq!(menus(&driven), [(window, [30.0, 12.0])]);
        assert!(
            second(&mut driven, false),
            "its release goes to no one either"
        );
        assert!(
            !second(&mut driven, false),
            "a release of another press does"
        );
        driven.natives.menu_on_release = true;
        assert!(second(&mut driven, true));
        assert_eq!(menus(&driven).len(), 1, "not while the button is held");
        assert!(second(&mut driven, false));
        assert_eq!(menus(&driven).len(), 2);
        driven.natives.has_menu = false;
        assert!(second(&mut driven, true));
        assert!(second(&mut driven, false));
        let refused = (HeaderPress::WindowMenu, "window.menu_unavailable");
        assert_eq!(told.locked().refused, [refused]);
    }

    /// The middle button puts the window under the others where its header says so, and its release goes to
    /// no one. Fault posed: the action not handed to the system → nothing is lowered.
    #[test]
    fn the_middle_button_asks_what_the_header_says() {
        let (mut driven, _, told) = with_headers();
        let window = Driven::native(1);
        let middle = |driven: &mut Driven, down| {
            RunningHost {
                core: &mut driven.core,
                end: &driven.end,
            }
            .header_middle(&mut driven.natives, window, down)
        };
        assert!(!middle(&mut driven, true), "left to the interface");
        assert!(!middle(&mut driven, false));
        told.locked().press = Some(HeaderPress::Lower);
        assert!(middle(&mut driven, true));
        assert!(middle(&mut driven, false));
        let lowered = ops_of(&driven, |op| {
            (*op == NativeOp::Lowered(window)).then_some(())
        });
        assert_eq!(lowered.len(), 1);
    }

    /// A finger the header takes presses, pulls the window after it and releases, out of the hands of the
    /// game; a second one, or one the header leaves, is the game's. Faults posed: the place last said told
    /// again as the window moved → the window runs away from the finger; a touch taken back by the system
    /// released where it was → a button acts.
    #[test]
    fn a_finger_presses_and_pulls_the_header() {
        let (mut driven, _, told) = with_headers();
        let window = Driven::native(1);
        let touch = |driven: &mut Driven, finger, phase, at| {
            RunningHost {
                core: &mut driven.core,
                end: &driven.end,
            }
            .header_touch(&mut driven.natives, window, finger, phase, at)
        };
        const AT: [f64; 2] = [30.0, 12.0];
        assert!(!touch(&mut driven, 1, TouchPhase::Start, AT), "content");
        assert!(!touch(&mut driven, 1, TouchPhase::End, AT));
        assert_eq!(core::mem::take(&mut told.locked().fingers), [true, false]);
        told.locked().press = Some(HeaderPress::Taken);
        assert!(touch(&mut driven, 1, TouchPhase::Start, AT));
        assert_eq!(told.locked().pointer, Some(AT));
        assert!(!touch(&mut driven, 2, TouchPhase::Start, AT), "the second");
        told.locked().pulled = Some(HeaderPress::MoveTo([40, 30]));
        assert!(touch(&mut driven, 1, TouchPhase::Move, [50.0, 12.0]));
        driven.event(&PlatformEvent::Moved {
            window,
            position_px: [40, 30],
        });
        told.locked().pulled = Some(HeaderPress::MoveTo([60, 30]));
        driven.turn();
        assert!(told.locked().pulled.take().is_some(), "said by no one else");
        told.locked().release = Some(HeaderPress::Close);
        assert!(touch(&mut driven, 1, TouchPhase::End, AT));
        assert_eq!(driven.end.asked.load(Ordering::Relaxed), 1);
        assert_eq!(told.locked().fingers, [true, false]);
        assert_eq!(told.locked().pointer, None, "nothing under it any more");
        told.locked().release = None;
        assert!(touch(&mut driven, 3, TouchPhase::Start, AT));
        assert!(touch(&mut driven, 3, TouchPhase::Cancel, AT));
        assert!(!touch(&mut driven, 3, TouchPhase::Move, AT), "it is gone");
        let moved = ops_of(&driven, |op| match op {
            NativeOp::Changed(id, WindowChange::Position(at)) if *id == window => Some(*at),
            _ => None,
        });
        assert_eq!(moved, [[40, 30]], "once for one move");
    }

    /// Fault posed: the icon asked meanwhile sent to the system → the cursor of the edge is lost.
    #[test]
    fn an_edge_holds_the_cursor_and_gives_back_the_one_asked() {
        let (mut driven, own, told) = with_headers();
        let window = Driven::native(1);
        let icons = |driven: &Driven| {
            ops_of(driven, |op| match op {
                NativeOp::Changed(id, WindowChange::CursorIcon(icon)) if *id == window => {
                    Some(*icon)
                }
                _ => None,
            })
        };
        let over = |driven: &mut Driven, cursor| {
            told.locked().cursor = cursor;
            let mut host = RunningHost {
                core: &mut driven.core,
                end: &driven.end,
            };
            host.header_pointer(&mut driven.natives, window, Some([1.0, 1.0]));
        };
        over(&mut driven, None);
        assert_eq!(icons(&driven), []);
        over(&mut driven, Some(CursorIcon::NwseResize));
        over(&mut driven, Some(CursorIcon::NwseResize));
        assert_eq!(icons(&driven), [CursorIcon::NwseResize], "asked once");
        let text = WindowChange::CursorIcon(CursorIcon::Text);
        assert!(driven.client.request_changes(own, &[text]).is_ok());
        driven.turn();
        assert_eq!(icons(&driven).len(), 1, "the edge keeps it");
        over(&mut driven, None);
        assert_eq!(icons(&driven), [CursorIcon::NwseResize, CursorIcon::Text]);
    }

    /// A window maximised under a pointer that rests: the system says nothing of that pointer, and the
    /// place last said is one of the window as it was. Fault posed: the place last said kept → the
    /// press acts on what was there before.
    #[test]
    fn a_press_after_the_window_moved_acts_where_the_pointer_is_now() {
        let (mut driven, own, told) = with_headers();
        let window = Driven::native(1);
        let mut host = RunningHost {
            core: &mut driven.core,
            end: &driven.end,
        };
        driven.natives.pointer_px = Some([50.0, 9.0]);
        host.header_pointer(&mut driven.natives, window, Some([630.0, 9.0]));
        let _taken = host.header_pressed(&mut driven.natives, window);
        assert_eq!(told.locked().pointer, Some([630.0, 9.0]), "not asked");
        let position_px = [40, 40];
        for moved in [
            PlatformEvent::Moved {
                window,
                position_px,
            },
            PlatformEvent::Resized {
                window,
                size_px: [900, 700],
                minimized: None,
                maximized: None,
            },
        ] {
            host.header_pointer(&mut driven.natives, window, Some([630.0, 9.0]));
            host.on_event(&moved, Nanos(0));
            let _taken = host.header_pressed(&mut driven.natives, window);
            assert_eq!(told.locked().pointer, Some([50.0, 9.0]), "{moved:?}");
        }
        let place = told.locked().places.last().copied();
        assert_eq!(
            place,
            Some((own, position_px)),
            "its header knows its place"
        );
        // Another window that moves changes nothing; a system that does not say leaves the last word.
        host.header_pointer(&mut driven.natives, window, Some([630.0, 9.0]));
        let other = Driven::native(0);
        host.on_event(
            &PlatformEvent::Moved {
                window: other,
                position_px,
            },
            Nanos(0),
        );
        let _taken = host.header_pressed(&mut driven.natives, window);
        assert_eq!(told.locked().pointer, Some([630.0, 9.0]));
        driven.natives.pointer_px = None;
        host.on_event(
            &PlatformEvent::Moved {
                window,
                position_px,
            },
            Nanos(0),
        );
        let _taken = host.header_pressed(&mut driven.natives, window);
        assert_eq!(told.locked().pointer, Some([630.0, 9.0]));
    }

    /// The module switched off while a window without a frame is open: the person can still move and
    /// close it. Fault posed: no frame given back → red; the cursor of an edge kept → the last look.
    #[test]
    fn a_window_takes_the_frame_of_the_system_back_when_its_buttons_go() {
        let (mut driven, own, told) = with_headers();
        let window = Driven::native(1);
        let frames = |driven: &Driven| {
            ops_of(driven, |op| match op {
                NativeOp::Changed(id, WindowChange::Decorations(on)) => Some((*id, *on)),
                _ => None,
            })
        };
        told.locked().draws = true;
        told.locked().cursor = Some(CursorIcon::EwResize);
        RunningHost {
            core: &mut driven.core,
            end: &driven.end,
        }
        .header_pointer(&mut driven.natives, window, Some([1.0, 90.0]));
        told.locked().ends = true;
        driven.turn();
        assert_eq!(frames(&driven), [(window, true)], "its header ours alone");
        let text = WindowChange::CursorIcon(CursorIcon::Text);
        assert!(driven.client.request_changes(own, &[text]).is_ok());
        driven.turn();
        let icons = ops_of(&driven, |op| match op {
            NativeOp::Changed(_, WindowChange::CursorIcon(icon)) => Some(*icon),
            _ => None,
        });
        assert_eq!(
            icons,
            [CursorIcon::EwResize, CursorIcon::Default, CursorIcon::Text]
        );
        // The module on again: its line draws the buttons again.
        told.locked().ends = false;
        driven.event(&PlatformEvent::Moved {
            window,
            position_px: [30, 40],
        });
        told.locked().places.clear();
        let line = Arc::clone(&told);
        let served = driven
            .client
            .serve_headers(Box::new(move || Box::new(TellingLine(line))));
        assert!(served.is_ok());
        driven.turn();
        assert_eq!(frames(&driven), [(window, true), (window, false)]);
        let places = told.locked().places.clone();
        assert!(places.contains(&(own, [30, 40])), "{places:?}");
    }

    /// Fault posed: the frame given back whatever ended the line → a window shows it as it closes.
    #[test]
    fn a_window_shows_no_frame_of_the_system_as_the_engine_ends() {
        let (mut driven, _own, told) = with_headers();
        told.locked().draws = true;
        let window = Driven::native(1);
        driven.event(&PlatformEvent::CloseRequested { window });
        assert_eq!(driven.end.asked.load(Ordering::Relaxed), 1);
        told.locked().ends = true;
        driven.turn();
        let frames = ops_of(&driven, |op| {
            matches!(op, NativeOp::Changed(_, WindowChange::Decorations(_))).then_some(())
        });
        assert!(frames.is_empty(), "{frames:?}");
    }

    /// Fault posed: the cursor of an edge kept as its window goes → the next window that is given the
    /// same number refuses its own cursor.
    #[test]
    fn a_window_closed_gives_back_the_cursor_of_its_edge() {
        let (mut driven, own, told) = with_headers();
        let window = Driven::native(1);
        told.locked().cursor = Some(CursorIcon::EwResize);
        RunningHost {
            core: &mut driven.core,
            end: &driven.end,
        }
        .header_pointer(&mut driven.natives, window, Some([1.0, 90.0]));
        assert!(driven.client.request_destroy(own).is_ok());
        driven.turn();
        assert!(driven.client.window(own).is_err());
        driven.natives.next = window.0;
        let Ok(next) = driven.client.request_create(&spec()) else {
            panic!("a second window is asked");
        };
        driven.turn();
        let text = WindowChange::CursorIcon(CursorIcon::Text);
        assert!(driven.client.request_changes(next, &[text]).is_ok());
        driven.turn();
        let icons = ops_of(&driven, |op| match op {
            NativeOp::Changed(_, WindowChange::CursorIcon(icon)) => Some(*icon),
            _ => None,
        });
        assert_eq!(icons, [CursorIcon::EwResize, CursorIcon::Text]);
    }

    #[test]
    fn the_line_of_the_headers_leaves_the_full_screen_itself() {
        let (mut driven, own, told) = with_headers();
        let mut ask = |mode| {
            assert!(
                driven
                    .client
                    .request_changes(own, &[WindowChange::Mode(mode)])
                    .is_ok()
            );
            driven.turn();
            let change = NativeOp::Changed(Driven::native(1), WindowChange::Mode(mode));
            driven
                .log
                .ops()
                .iter()
                .filter(|(op, _)| *op == change)
                .count()
        };
        let _ = moments(&told);
        assert_eq!(ask(WindowMode::Borderless { display: None }), 1);
        assert_eq!(
            moments(&told),
            [
                (own, HeaderMoment::FullScreenAsked { exclusive: false }),
                (own, HeaderMoment::Changed)
            ]
        );
        told.locked().leaves = true;
        assert_eq!(ask(WindowMode::Windowed), 0);
        told.locked().leaves = false;
        assert_eq!(ask(WindowMode::Windowed), 1);
        // The system layer alone gives the display of an exclusive full screen back.
        told.locked().leaves = true;
        let _ = moments(&told);
        assert_eq!(ask(WindowMode::Exclusive { display: None }), 1);
        let asked = HeaderMoment::FullScreenAsked { exclusive: true };
        assert_eq!(moments(&told).first(), Some(&(own, asked)));
        assert_eq!(ask(WindowMode::Windowed), 2);
        assert_eq!(
            moments(&told),
            [
                (own, HeaderMoment::FullScreenLeft),
                (own, HeaderMoment::Changed)
            ]
        );
    }

    #[test]
    fn a_header_of_ours_never_reaches_the_frame_of_the_system() {
        let (mut driven, own, _) = with_headers();
        for on in [true, false] {
            let change = WindowChange::Decorations(on);
            let asked = driven
                .client
                .request_changes(own, core::slice::from_ref(&change));
            assert!(asked.is_ok());
            driven.turn();
            let sent = NativeOp::Changed(Driven::native(1), change);
            assert!(driven.log.ops().iter().all(|(op, _)| *op != sent));
            let framed = driven.client.window(own).map(|view| view.decorations);
            assert_eq!(framed.ok(), Some(false));
        }
    }

    #[test]
    fn the_line_of_the_headers_wakes_the_loop_and_is_let_go_once_ended() {
        let (mut driven, _, told) = with_headers();
        let due = |driven: &mut Driven| {
            RunningHost {
                core: &mut driven.core,
                end: &driven.end,
            }
            .next_turn_due()
        };
        assert_eq!(due(&mut driven), None);
        told.locked().due = Some(Nanos(7));
        assert_eq!(due(&mut driven), Some(Nanos(7)));
        told.locked().ends = true;
        driven.turn();
        assert_eq!(due(&mut driven), None);
        let served = told.locked().served;
        driven.turn();
        assert_eq!(told.locked().served, served);
    }

    /// What the line of the events of the tests was told, by words, and what it answers.
    #[derive(Default)]
    struct Received {
        said: Vec<String>,
        frame: Option<WindowFrame>,
        frame_at_event: Option<WindowFrame>,
        place: Option<WindowPlace>,
        moves: u32,
        due: Option<Nanos>,
        ends: bool,
        /// Whether an event is only counted, so that the path of the loop is measured alone.
        counts: bool,
        counted: u32,
        /// What the line does at its next `serve`, as another thread would then.
        at_serve: Option<Box<dyn FnOnce(WindowClient) + Send>>,
    }

    /// The line of the events of the tests: writes what it is told; a move only counted.
    struct ReceivingLine {
        received: Arc<Mutex<Received>>,
        ids: Vec<WindowId>,
    }

    impl ReceivingLine {
        /// The rank `id` opened at, in words.
        fn rank(&self, id: WindowId) -> String {
            self.ids
                .iter()
                .position(|known| *known == id)
                .map_or("unknown".to_owned(), |rank| rank.to_string())
        }
    }

    impl EventLine for ReceivingLine {
        fn opened(&mut self, window: WindowId, windows: &mut dyn EventWindows) {
            self.ids.push(window);
            assert!(windows.size_of(window).is_some(), "the table holds it");
            let said = format!("opened {}", self.rank(window));
            self.received.locked().said.push(said);
        }
        fn event(
            &mut self,
            window: Option<WindowId>,
            event: &PlatformEvent<'_>,
            _: Nanos,
            windows: &mut dyn EventWindows,
        ) {
            let mut received = self.received.locked();
            if received.counts {
                received.counted += 1;
                return;
            }
            let said = match *event {
                PlatformEvent::PointerMoved { .. } => {
                    received.moves += 1;
                    received.frame_at_event = window.and_then(|id| windows.frame_of(id));
                    return;
                }
                PlatformEvent::Key {
                    code,
                    logical,
                    synthetic,
                    ..
                } => format!("key {code:?} {logical:?} {synthetic}"),
                PlatformEvent::Text { text, .. } => format!("text {text}"),
                PlatformEvent::Composition { text, cursor, .. } => {
                    format!("composes {text} {cursor:?}")
                }
                PlatformEvent::Modifiers { held, .. } => {
                    format!("held {}", held.holds(KeyModifiers::SHIFT))
                }
                PlatformEvent::Resized { size_px, .. } => {
                    let kept = window.and_then(|id| windows.size_of(id));
                    format!("resized {}", kept.is_some_and(|(kept, _)| kept == size_px))
                }
                _ => "another".to_owned(),
            };
            received.said.push(said);
        }
        fn closed(&mut self, window: WindowId) {
            let said = format!("closed {}", self.rank(window));
            self.received.locked().said.push(said);
        }
        fn serve(&mut self, windows: &mut dyn EventWindows, _: Nanos) {
            let first = self.ids.first().copied();
            let mut received = self.received.locked();
            received.frame = first.and_then(|id| windows.frame_of(id));
            received.place = first.and_then(|id| windows.place_of(id));
            if let Some(act) = received.at_serve.take() {
                act(windows.client());
            }
        }
        fn due(&self) -> Option<Nanos> {
            self.received.locked().due
        }
        fn ended(&self) -> bool {
            self.received.locked().ends
        }
    }

    /// A loop of `count` windows, its events handed to a line of the tests.
    fn with_events(count: usize) -> (Driven, Arc<Mutex<Received>>) {
        let mut driven = Driven::new(count);
        let received = Arc::new(Mutex::new(Received::default()));
        let given = Arc::clone(&received);
        let served = driven.client.serve_events(Box::new(move || {
            Box::new(ReceivingLine {
                received: given,
                ids: Vec::with_capacity(4),
            })
        }));
        assert!(served.is_ok());
        driven.turn();
        (driven, received)
    }

    /// What the line was told since the last look.
    fn said(received: &Mutex<Received>) -> Vec<String> {
        core::mem::take(&mut received.locked().said)
    }

    /// The spec of a child of `parent` of the role `role`.
    fn child_spec(parent: WindowId, role: ChildRole) -> WindowSpec {
        WindowSpec {
            placement: WindowPlacement {
                child: Some(ChildWindow { parent, role }),
                ..WindowPlacement::default()
            },
            ..spec()
        }
    }

    /// The client of a next life of the module, on the link of `driven`, at the settings of the tests.
    fn next_client(driven: &Driven) -> WindowClient {
        let link = Arc::clone(&driven.client.shared.link);
        let next = WindowClient {
            shared: Arc::new(PumpShared::new(settings().sizes(), link)),
        };
        apply_settings(&next.shared, &settings());
        next
    }

    /// A child of `parent` of the role `role`, asked and created.
    #[track_caller]
    fn child_of(driven: &mut Driven, parent: WindowId, role: ChildRole) -> WindowId {
        let asked = driven.client.request_create(&child_spec(parent, role));
        let Ok(child) = asked else {
            panic!("a child is asked");
        };
        driven.turn();
        child
    }

    /// The windows of the system destroyed, in their order.
    fn destroyed(driven: &Driven) -> Vec<NativeWindowId> {
        let ops = driven.log.ops();
        ops.iter()
            .filter_map(|(op, _)| match op {
                NativeOp::Destroyed(id) => Some(*id),
                _ => None,
            })
            .collect()
    }

    /// The meaning of a key, the text composed and the keys held reach the line, in their order,
    /// the table written before it is told; the rings receive the same key by its place.
    #[test]
    fn the_line_of_the_events_receives_what_the_system_gives() {
        let (mut driven, received) = with_events(1);
        assert_eq!(said(&received), ["opened 0"]);
        let window = Driven::native(0);
        driven.focus(0, true);
        let _ = said(&received);
        driven.event(&PlatformEvent::Modifiers {
            window,
            held: KeyModifiers::SHIFT,
        });
        // The key right of the tabulation of a French keyboard, with Shift.
        driven.event(&PlatformEvent::Key {
            window,
            code: Some(0x14),
            logical: LogicalKey::Sign("A"),
            down: true,
            repeat: false,
            synthetic: false,
        });
        driven.event(&PlatformEvent::Text { window, text: "A" });
        driven.event(&PlatformEvent::Composition {
            window,
            text: "^",
            cursor: Some([0, 1]),
        });
        driven.event(&PlatformEvent::Resized {
            window,
            size_px: [800, 600],
            minimized: None,
            maximized: None,
        });
        assert_eq!(
            said(&received),
            [
                "held true",
                "key Some(20) Sign(\"A\") false",
                "text A",
                "composes ^ Some([0, 1])",
                "resized true",
            ]
        );
        assert_eq!(fronts(&drained(&mut driven.rings)).len(), 1);
    }

    /// A key without a place reaches the interface by its name, and no ring.
    #[test]
    fn a_key_without_a_place_reaches_the_line_alone() {
        let (mut driven, received) = with_events(1);
        driven.focus(0, true);
        let _ = said(&received);
        driven.event(&PlatformEvent::Key {
            window: Driven::native(0),
            code: None,
            logical: LogicalKey::Named(NamedKey::Enter),
            down: true,
            repeat: false,
            synthetic: false,
        });
        assert_eq!(said(&received), ["key None Named(Enter) false"]);
        assert!(fronts(&drained(&mut driven.rings)).is_empty());
    }

    #[test]
    fn the_place_of_the_pointer_is_told_unless_the_cursor_is_locked() {
        let (mut driven, received) = with_events(1);
        let moved = PlatformEvent::PointerMoved {
            window: Driven::native(0),
            position_px: [-3.0, 20.5],
        };
        let counted = allocations_of!(|| {
            for _ in 0..100 {
                driven.event(&moved);
            }
        });
        assert_eq!(counted, 0, "a move of the pointer allocates nothing");
        assert_eq!(received.locked().moves, 100);
        assert!(
            drained(&mut driven.rings).is_empty(),
            "no record of the input"
        );
        let id = driven.ids[0];
        let locked = [WindowChange::Cursor(CursorMode::Locked)];
        assert!(driven.client.request_changes(id, &locked).is_ok());
        driven.turn();
        driven.event(&moved);
        assert_eq!(received.locked().moves, 100, "locked, it is nowhere");
    }

    /// Every event of the keyboard: a key held and repeated, one without a place, the keys held, the
    /// text typed and the text composed.
    #[test]
    fn a_key_handed_to_the_line_allocates_nothing() {
        const ROUNDS: u32 = 20;
        let (mut driven, received) = with_events(1);
        driven.focus(0, true);
        received.locked().counts = true;
        let window = Driven::native(0);
        let key = |code, down, repeat| PlatformEvent::Key {
            window,
            code,
            logical: LogicalKey::Sign("a"),
            down,
            repeat,
            synthetic: false,
        };
        let held = |held| PlatformEvent::Modifiers { window, held };
        let events = [
            held(KeyModifiers::SHIFT),
            key(Some(0x14), true, false),
            key(Some(0x14), true, true),
            key(Some(0x14), false, false),
            key(None, true, false),
            key(None, false, false),
            PlatformEvent::Text { window, text: "a" },
            PlatformEvent::Composition {
                window,
                text: "^",
                cursor: Some([0, 1]),
            },
            held(KeyModifiers::NONE),
        ];
        let counted = allocations_of!(|| {
            for _ in 0..ROUNDS {
                for event in &events {
                    driven.event(event);
                }
            }
        });
        assert_eq!(counted, 0, "an event of the keyboard allocates nothing");
        let given = u32::try_from(events.len()).unwrap_or(0) * ROUNDS;
        assert_eq!(received.locked().counted, given, "each reached the line");
    }

    /// What another thread hands the line while it is served, the loop awake already, wakes the loop
    /// again: else it would sleep on it.
    #[test]
    fn a_wake_asked_while_the_line_is_served_is_kept() {
        let (mut driven, received) = with_events(1);
        driven.turn();
        let raised = |driven: &Driven| driven.client.shared.wake_posted.load(Ordering::SeqCst);
        assert!(!raised(&driven));
        driven.client.wake_loop();
        received.locked().at_serve = Some(Box::new(|client| client.wake_loop()));
        driven.turn();
        assert!(
            raised(&driven),
            "the second wake is not taken for the first"
        );
        driven.turn();
        assert!(!raised(&driven));
    }

    /// The line outlives a life of the module: the client lent to it is the one of the life served.
    #[test]
    fn the_line_of_the_events_asks_its_windows_of_the_life_served() {
        let (mut driven, received) = with_events(1);
        let next = next_client(&driven);
        let handed = Box::new(life(&next, PumpProducers::none()));
        driven.client.shared.link.hand_next(handed);
        let _ = said(&received);
        received.locked().at_serve = Some(Box::new(|client| {
            assert!(client.request_create(&spec()).is_ok());
        }));
        driven.turn();
        // Each life numbers its handles from the start: the window opened has the handle of the one
        // closed, and the board of the next life holds it.
        assert_eq!(said(&received), ["closed 0", "opened 0"]);
        assert!(next.window(driven.ids[0]).is_ok_and(|view| view.created));
    }

    /// The line outlives a life that ended: a window it asks then would open without a module to
    /// close it.
    #[test]
    fn a_window_the_line_asks_of_a_life_ended_is_refused() {
        let (mut driven, received) = with_events(1);
        driven.client.shared.ask_close_all();
        driven.turn();
        let _ = said(&received);
        received.locked().at_serve = Some(Box::new(|client| {
            assert!(client.request_create(&spec()).is_ok(), "not known yet");
        }));
        driven.turn();
        assert_eq!(said(&received), ["closed unknown"]);
    }

    /// A menu asked before the loop runs, on a system that floats none: refused as the loop takes it.
    #[test]
    fn a_menu_asked_before_the_loop_knows_its_system_is_refused_by_it() {
        let (mut driven, received) = with_events(1);
        let _ = said(&received);
        let menu = child_spec(driven.ids[0], ChildRole::Menu);
        let asked = driven.client.request_create(&menu);
        assert!(asked.is_ok(), "nothing said the system yet");
        let link = &driven.client.shared.link;
        link.no_floating.store(true, Ordering::Release);
        driven.turn();
        assert_eq!(said(&received), ["closed unknown"]);
    }

    /// The place of a window on the desktop is read of the system at the end of a passage, never at
    /// an event.
    #[test]
    fn the_frame_of_a_window_is_lent_at_the_end_of_a_passage() {
        let (mut driven, received) = with_events(1);
        driven.natives.moved(Driven::native(0), [30, 40]);
        driven.event(&PlatformEvent::PointerMoved {
            window: Driven::native(0),
            position_px: [1.0, 1.0],
        });
        assert_eq!(received.locked().frame_at_event, None);
        driven.turn();
        let frame = received.locked().frame;
        assert_eq!(frame.map(|frame| frame.inner_px), Some([30, 40]));
        let on_display = WindowPlace::OnDisplay {
            display: display().key,
            at_px: [30, 40],
        };
        assert_eq!(received.locked().place, Some(on_display));
    }

    #[test]
    fn the_line_of_the_events_wakes_the_loop_and_is_let_go_once_ended() {
        let (mut driven, received) = with_events(1);
        let due = |driven: &mut Driven| {
            RunningHost {
                core: &mut driven.core,
                end: &driven.end,
            }
            .next_turn_due()
        };
        assert_eq!(due(&mut driven), None);
        received.locked().due = Some(Nanos(7));
        assert_eq!(due(&mut driven), Some(Nanos(7)));
        received.locked().ends = true;
        driven.turn();
        assert_eq!(due(&mut driven), None);
        let _ = said(&received);
        driven.focus(0, true);
        assert!(said(&received).is_empty());
    }

    /// A child goes before its parent, a child of that child before it, whatever their slots.
    #[test]
    fn a_child_closes_before_its_parent() {
        let (mut driven, received) = with_events(1);
        let parent = driven.ids[0];
        let palette = child_of(&mut driven, parent, ChildRole::Palette);
        let _menu = child_of(&mut driven, palette, ChildRole::Menu);
        let native = Driven::native;
        for (child, over) in [(1, 0), (2, 1)] {
            let op = NativeOp::CreatedOver(native(child), native(over));
            assert!(driven.log.ops().iter().any(|(done, _)| *done == op));
        }
        let framed = driven.client.window(palette).map(|view| view.decorations);
        assert_eq!(framed, Ok(true));
        let _ = said(&received);
        assert!(driven.client.request_destroy(parent).is_ok());
        driven.turn();
        assert_eq!(destroyed(&driven), [native(2), native(1), native(0)]);
        assert_eq!(said(&received), ["closed 2", "closed 1", "closed 0"]);
    }

    /// A window read as created is read with its description, at any moment of its opening: a
    /// client reads it here as the loop asks its display. Fault seen failing: the window opened
    /// before it is described (read as created, hidden and without a size, and nothing said it
    /// visible after: its output waited for ever).
    #[test]
    fn a_window_read_as_created_is_described() {
        let mut driven = Driven::new(0);
        let id = asked(&driven.client, "a window is asked");
        let (client, seen) = (driven.client.clone(), Arc::new(Mutex::new(Vec::new())));
        let reads = Arc::clone(&seen);
        driven.natives.as_display_is_asked =
            Some(Box::new(move || reads.locked().push(client.window(id))));
        driven.turn();
        seen.locked().push(driven.client.window(id));
        let seen: Vec<_> = seen
            .locked()
            .iter()
            .flatten()
            .map(|view| (view.created, view.occluded, view.size_px))
            .collect();
        assert!(seen.len() > 1, "read while it opens: {seen:?}");
        for (created, occluded, size_px) in &seen {
            assert!(
                !created || (!occluded && *size_px == [640, 480]),
                "{seen:?}"
            );
        }
        assert_eq!(seen.last(), Some(&(true, false, [640, 480])));
    }

    /// A surface that holds a child keeps its parent too, until it is gone.
    #[test]
    fn a_parent_waits_for_the_surface_of_its_child() {
        let mut driven = Driven::new(1);
        let parent = driven.ids[0];
        let child = child_of(&mut driven, parent, ChildRole::Palette);
        let held = Arc::new(Mutex::new(Some(child)));
        let line = HoldsOne(Arc::clone(&held));
        assert!(driven.client.register_line(Box::new(line)).is_ok());
        driven.turn();
        assert!(driven.client.request_destroy(parent).is_ok());
        driven.turn();
        assert!(destroyed(&driven).is_empty(), "both wait");
        *held.locked() = None;
        driven.turn();
        assert_eq!(destroyed(&driven), [Driven::native(1), Driven::native(0)]);
    }

    /// A line whose surface holds the window named, until it is taken out.
    struct HoldsOne(Arc<Mutex<Option<WindowId>>>);

    impl SurfaceLine for HoldsOne {
        fn serve(&mut self, _: &mut dyn LineWindows) {}
        fn notice(&mut self, _: WindowNotice, _: &mut dyn LineWindows) {}
        fn displays_changed(&mut self, _: &mut dyn LineWindows) {}
        fn release(
            &mut self,
            window: WindowId,
            _: &mut dyn LineWindows,
            _: crate::line::ReleaseWait,
        ) -> bool {
            *self.0.locked() != Some(window)
        }
        fn ended(&self) -> bool {
            false
        }
    }

    #[test]
    fn a_child_is_refused_without_its_parent_or_where_the_system_floats_none() {
        let (mut driven, received) = with_events(1);
        let parent = driven.ids[0];
        let asked = |driven: &Driven, role| {
            driven
                .client
                .request_create(&child_spec(parent, role))
                .map_err(|error| error.code())
        };
        driven
            .client
            .shared
            .link
            .no_floating
            .store(true, Ordering::Release);
        for role in [ChildRole::Menu, ChildRole::Tooltip] {
            assert_eq!(
                asked(&driven, role),
                Err(crate::codes::CHILD_UNAVAILABLE),
                "{role:?}"
            );
        }
        // A palette is a window as another there; its parent gone in the same turn, it never opens.
        assert!(driven.client.request_destroy(parent).is_ok());
        assert!(asked(&driven, ChildRole::Palette).is_ok());
        let _ = said(&received);
        driven.turn();
        assert_eq!(said(&received), ["closed 0", "closed unknown"]);
        assert_eq!(
            asked(&driven, ChildRole::Palette),
            Err(crate::codes::STALE_HANDLE)
        );
    }

    #[test]
    fn winit_synthetic_keys_are_ignored() {
        let mut driven = Driven::new(1);
        driven.focus(0, true);
        driven.key(0, 0x04, true, true);
        driven.key(0, 0x04, false, true);
        assert!(fronts(&drained(&mut driven.rings)).is_empty());
        assert_eq!(
            driven
                .client
                .shared
                .counts
                .synthetic_keys
                .load(Ordering::Relaxed),
            2
        );
        // A key of the player passes.
        driven.key(0, 0x04, true, false);
        assert_eq!(fronts(&drained(&mut driven.rings)).len(), 1);
    }

    #[test]
    fn pump_event_path_allocates_nothing() {
        // The events of the input, a loss and a gain of the focus, a move and a resize within the
        // display, and a passage without a request: nothing allocated on the main thread.
        let mut driven = Driven::on(1, vec![display()], 1.0);
        driven.focus(0, true);
        let window = Driven::native(0);
        for round in 0..4_u32 {
            let counted = allocations_of!(|| {
                driven.key(0, 0x04, true, false);
                driven.key(0, 0x04, false, false);
                driven.key(0, 0x04, true, true);
                driven.event(&PlatformEvent::MouseButton {
                    window,
                    button: 0,
                    down: true,
                });
                driven.event(&PlatformEvent::Motion { delta: [1.0, -1.0] });
                driven.event(&PlatformEvent::Wheel {
                    window,
                    delta: [0.0, 32.0],
                    unit: WheelUnit::Pixels,
                });
                driven.event(&PlatformEvent::Text { window, text: "a" });
                driven.event(&PlatformEvent::Moved {
                    window,
                    position_px: [10, 10],
                });
                driven.event(&PlatformEvent::Resized {
                    window,
                    size_px: [800, 600],
                    minimized: None,
                    maximized: None,
                });
                driven.focus(0, false);
                driven.focus(0, true);
                driven.turn();
            });
            assert_eq!(counted, 0, "round {round}");
            drained(&mut driven.rings);
        }
    }

    /// A line that writes `none` on its windows at each batch, as a line that ends a surface
    /// does, and counts the surfaces given back.
    struct WritesNone {
        windows: Vec<WindowId>,
        restored: Arc<AtomicU32>,
    }

    impl SurfaceLine for WritesNone {
        fn serve(&mut self, windows: &mut dyn LineWindows) {
            for window in &self.windows {
                windows.set_surface(*window, SurfaceState::None);
            }
        }
        fn notice(&mut self, notice: WindowNotice, _windows: &mut dyn LineWindows) {
            if matches!(notice, WindowNotice::SurfaceRestored { .. }) {
                self.restored.fetch_add(1, Ordering::Relaxed);
            }
        }
        fn displays_changed(&mut self, _windows: &mut dyn LineWindows) {}
        fn release(
            &mut self,
            _window: WindowId,
            _windows: &mut dyn LineWindows,
            _wait: crate::line::ReleaseWait,
        ) -> bool {
            true
        }
        fn ended(&self) -> bool {
            false
        }
    }

    /// The system takes the surfaces back, a line writes `none` on the window meanwhile, then the
    /// system gives them back: the window is told, once. Fault seen failing: the surface given
    /// back only to a window whose state says `revoked` (written over by `none`, never told).
    #[test]
    fn a_surface_taken_back_is_given_back_whatever_a_line_wrote() {
        let mut driven = Driven::new(1);
        let restored = Arc::new(AtomicU32::new(0));
        let _ = driven.client.register_line(Box::new(WritesNone {
            windows: driven.ids.clone(),
            restored: Arc::clone(&restored),
        }));
        driven.turn();
        driven.event(&PlatformEvent::Suspended);
        driven.turn();
        driven.event(&PlatformEvent::Resumed);
        driven.event(&PlatformEvent::Resumed);
        assert_eq!(restored.load(Ordering::Relaxed), 1, "given back once");
    }

    /// A line that keeps the notices it is told of a creation, of a hiding and of a surface taken
    /// back or given back, and, when `holds`, says a surface of its own still holds each window it
    /// is asked to release.
    struct HearsWindows {
        heard: Arc<Mutex<Vec<WindowNotice>>>,
        holds: bool,
    }

    impl HearsWindows {
        /// A line that holds nothing, and what it hears.
        fn new() -> (Self, Arc<Mutex<Vec<WindowNotice>>>) {
            let heard = Arc::new(Mutex::new(Vec::new()));
            let line = Self {
                heard: Arc::clone(&heard),
                holds: false,
            };
            (line, heard)
        }
    }

    impl SurfaceLine for HearsWindows {
        fn serve(&mut self, _windows: &mut dyn LineWindows) {}
        fn notice(&mut self, notice: WindowNotice, _windows: &mut dyn LineWindows) {
            if matches!(
                notice,
                WindowNotice::Created { .. }
                    | WindowNotice::Occluded { .. }
                    | WindowNotice::Exposed { .. }
                    | WindowNotice::SurfaceRevoked { .. }
                    | WindowNotice::SurfaceRestored { .. }
            ) {
                self.heard.locked().push(notice);
            }
        }
        fn displays_changed(&mut self, _windows: &mut dyn LineWindows) {}
        fn release(
            &mut self,
            _window: WindowId,
            _windows: &mut dyn LineWindows,
            _wait: crate::line::ReleaseWait,
        ) -> bool {
            !self.holds
        }
        fn ended(&self) -> bool {
            false
        }
    }

    /// What `heard` holds, taken.
    fn heard_of(heard: &Mutex<Vec<WindowNotice>>) -> Vec<WindowNotice> {
        core::mem::take(&mut *heard.locked())
    }

    /// `line` registered with the loop of `driven`, then taken by its next batch.
    fn registered(driven: &mut Driven, line: HearsWindows) {
        assert!(
            driven.client.register_line(Box::new(line)).is_ok(),
            "the line is registered"
        );
        driven.turn();
    }

    /// A line registered once its window is open — its module read the window still asked just
    /// before the loop opened it and told the lines it had — is told that window created as the
    /// loop takes it, then a window created after, once. Fault seen failing, the module `present`
    /// switched on as the example opens its window under load: a line taken after the notice
    /// never hears of the window, and its module never makes its output.
    #[test]
    fn a_line_registered_late_is_told_the_windows_open() {
        let mut driven = Driven::new(1);
        let (line, heard) = HearsWindows::new();
        registered(&mut driven, line);
        let second = asked(&driven.client, "a second window is asked");
        driven.turn();
        assert_eq!(
            heard_of(&heard),
            vec![
                WindowNotice::Created { id: driven.ids[0] },
                WindowNotice::Created { id: second },
            ]
        );
    }

    /// A line registered while a window is « closing » (another line still holds its surface) is
    /// never told it created: only the windows open. Fault seen failing: every window of the
    /// table told, the one that closes comprised.
    #[test]
    fn a_line_registered_late_is_not_told_a_window_closing() {
        let mut driven = Driven::new(2);
        let (mut holder, _) = HearsWindows::new();
        holder.holds = true;
        registered(&mut driven, holder);
        assert!(driven.client.request_destroy(driven.ids[0]).is_ok());
        driven.turn();
        let (line, heard) = HearsWindows::new();
        registered(&mut driven, line);
        assert_eq!(
            heard_of(&heard),
            vec![WindowNotice::Created { id: driven.ids[1] }]
        );
    }

    /// A line registered while the system holds the surfaces back is told each window created,
    /// then its surface taken back: the state of a line there from the start. Fault seen failing:
    /// `Created` alone, the line believes the surface given.
    #[test]
    fn a_line_registered_late_is_told_a_surface_taken_back() {
        let mut driven = Driven::new(1);
        driven.event(&PlatformEvent::Suspended);
        let (line, heard) = HearsWindows::new();
        registered(&mut driven, line);
        let id = driven.ids[0];
        assert_eq!(
            heard_of(&heard),
            vec![
                WindowNotice::Created { id },
                WindowNotice::SurfaceRevoked { id },
            ]
        );
    }

    /// A window created while the system holds the surfaces back has its surface taken back too,
    /// told after its creation, and given back at `Resumed` as the others. Fault seen failing: the
    /// window created told without its surface taken back, and never given back.
    #[test]
    fn a_window_created_while_suspended_has_its_surface_taken_back() {
        let mut driven = Driven::new(0);
        let (line, heard) = HearsWindows::new();
        registered(&mut driven, line);
        driven.event(&PlatformEvent::Suspended);
        let id = asked(&driven.client, "a window is asked");
        driven.turn();
        assert_eq!(
            heard_of(&heard),
            vec![
                WindowNotice::Created { id },
                WindowNotice::SurfaceRevoked { id },
            ]
        );
        driven.event(&PlatformEvent::Resumed);
        assert_eq!(
            heard_of(&heard),
            vec![WindowNotice::SurfaceRestored { id }],
            "given back at Resumed"
        );
    }

    /// A hidden child whose surface was taken back is raised over another window: its surface is
    /// given back, it goes with its new parent and no more with the first. It has its size and its
    /// place again on the display it is put on, before it is seen. Faults seen failing: the parent
    /// kept as it was, the child closed with the window that raised it first; the size and the place
    /// asked once.
    #[test]
    fn a_child_raised_again_goes_with_its_new_parent() {
        let mut driven = Driven::new(2);
        let (first, second) = (driven.ids[0], driven.ids[1]);
        let list = child_of(&mut driven, first, ChildRole::Menu);
        let (line, heard) = HearsWindows::new();
        registered(&mut driven, line);
        let _ = heard_of(&heard);
        let away = [WindowChange::Visible(false), WindowChange::Surface(false)];
        assert!(driven.client.request_changes(list, &away).is_ok());
        driven.turn();
        let raise = WindowRaise {
            over: second,
            passes_pointer: false,
            size_px: [120, 80],
            place: WindowPlace::Desktop([10, 20]),
        };
        assert!(driven.client.request_raise(list, raise).is_ok());
        driven.turn();
        let (revoked, restored) = (
            WindowNotice::SurfaceRevoked { id: list },
            WindowNotice::SurfaceRestored { id: list },
        );
        let mut told = heard_of(&heard);
        told.retain(|notice| !matches!(notice, WindowNotice::Occluded { .. }));
        assert_eq!(told, [revoked, restored]);
        let changes: Vec<WindowChange> = (driven.log.ops().iter())
            .filter_map(|(op, _)| match op {
                NativeOp::Changed(id, change) if *id == Driven::native(2) => Some(change.clone()),
                _ => None,
            })
            .collect();
        let last = [
            WindowChange::Place(raise.place),
            WindowChange::Size(raise.size_px),
            WindowChange::Place(raise.place),
            WindowChange::Visible(true),
        ];
        assert!(changes.ends_with(&last), "{changes:?}");
        assert!(driven.client.request_destroy(first).is_ok());
        driven.turn();
        assert_eq!(destroyed(&driven), [Driven::native(0)]);
        assert!(driven.client.request_destroy(second).is_ok());
        driven.turn();
        let all = [Driven::native(0), Driven::native(2), Driven::native(1)];
        assert_eq!(destroyed(&driven), all);
    }

    /// The line shows a child raised again, and the system layer then does not, which would give it the
    /// focus; a window shown by a request of its own is the system layer's. Fault seen failing: the
    /// child shown by both.
    #[test]
    fn a_child_raised_again_is_shown_by_the_line() {
        for shows in [true, false] {
            let (mut driven, own, told) = with_headers();
            told.locked().shows = shows;
            let list = child_of(&mut driven, own, ChildRole::Menu);
            let shown = |driven: &Driven| {
                let ops = driven.log.ops();
                ops.iter()
                    .filter(|(op, _)| {
                        matches!(op, NativeOp::Changed(_, WindowChange::Visible(true)))
                    })
                    .count()
            };
            for on in [false, true, false] {
                let change = [WindowChange::Visible(on)];
                assert!(driven.client.request_changes(list, &change).is_ok());
                driven.turn();
            }
            assert_eq!((shown(&driven), told.locked().shown.len()), (1, 0));
            let raise = WindowRaise {
                over: own,
                passes_pointer: false,
                size_px: [120, 80],
                place: WindowPlace::Desktop([10, 20]),
            };
            assert!(driven.client.request_raise(list, raise).is_ok());
            driven.turn();
            assert_eq!(told.locked().shown, [list]);
            assert_eq!(shown(&driven), if shows { 1 } else { 2 });
            assert!(driven.client.window(list).is_ok_and(|view| view.visible));
        }
    }

    /// Where the system ties a child to its parent, the line changes the parent: the child then goes with
    /// the new one. Refused, it goes with the first, as the system does. Fault seen failing: the line
    /// not asked.
    #[test]
    fn a_child_raised_again_is_tied_to_its_new_parent_by_the_line() {
        for ties in [true, false] {
            let (mut driven, first, told) = with_headers();
            driven.natives.leaves_owners = true;
            told.locked().ties = ties;
            let second = asked(&driven.client, "a second window");
            driven.turn();
            let list = child_of(&mut driven, first, ChildRole::Menu);
            assert!(told.locked().tied.is_empty(), "made over it already");
            let raise = WindowRaise {
                over: second,
                passes_pointer: false,
                size_px: [120, 80],
                place: WindowPlace::Desktop([10, 20]),
            };
            assert!(driven.client.request_raise(list, raise).is_ok());
            driven.turn();
            assert_eq!(told.locked().tied, [list]);
            assert!(driven.client.request_destroy(first).is_ok());
            driven.turn();
            assert_eq!(driven.client.window(list).is_ok(), ties);
        }
    }

    #[test]
    fn focus_loss_releases_held_keys() {
        let mut driven = Driven::new(1);
        let window = compact(driven.ids[0]);
        driven.focus(0, true);
        driven.key(0, 0x04, true, false);
        driven.key(0, 0x05, true, false);
        drained(&mut driven.rings);
        driven.focus(0, false);
        let released = fronts(&drained(&mut driven.rings));
        assert_eq!(
            released,
            vec![(0x04, false, true, window), (0x05, false, true, window)]
        );
    }

    /// The menu keeps the release of a key held as it opens: without this one, the game would believe it
    /// held long after. The window keeps the focus: a press after the menu is written.
    /// Fault posed: nothing released: red, and the press after is lost too.
    #[test]
    fn a_menu_of_the_system_releases_the_keys_held() {
        let (mut driven, own, told) = with_headers();
        driven.focus(0, true);
        driven.key(0, 0x1A, true, false);
        drained(&mut driven.rings);
        told.locked().menu_over = Some(own);
        driven.turn();
        driven.key(0, 0x1A, true, false);
        assert_eq!(
            fronts(&drained(&mut driven.rings)),
            vec![
                (0x1A, false, true, compact(own)),
                (0x1A, true, false, compact(driven.ids[0])),
            ]
        );
    }

    /// A menu of the system holds the main thread, where the system tells no change of sight: a covered
    /// window may come in sight meanwhile, so it draws until the menu closes; what the system says then
    /// is believed again. One minimised, whose return is told by nothing else, stays hidden.
    /// Fault seen failing: the last word of the system believed while the menu is open (the window comes
    /// in sight, and draws nothing).
    #[test]
    fn a_covered_window_draws_while_a_menu_is_open() {
        for (after, left_hidden) in [(Some(true), true), (Some(false), false), (None, true)] {
            let (mut driven, own, told) = with_headers();
            let id = driven.ids[0];
            for (window, minimized) in [(0, false), (1, true)] {
                driven.event(&PlatformEvent::Occluded {
                    window: Driven::native(window),
                    occluded: true,
                    minimized: Some(minimized),
                });
            }
            let (line, heard) = HearsWindows::new();
            registered(&mut driven, line);
            let _created = heard_of(&heard);
            driven.natives.occluded = after;
            told.locked().menu_over = Some(own);
            driven.turn();
            let notice = |occluded| WindowNotice::Occluded { id, occluded };
            let mut notices = vec![notice(false)];
            notices.extend(left_hidden.then(|| notice(true)));
            assert_eq!(heard_of(&heard), notices, "{after:?}");
            assert!(
                driven
                    .client
                    .window(id)
                    .is_ok_and(|view| view.occluded == left_hidden)
            );
            assert!(driven.client.window(own).is_ok_and(|view| view.occluded));
        }
    }

    #[test]
    fn focus_order_between_two_windows_keeps_presses() {
        // The system tells the new window's gain before the old one's loss, or after: either way
        // a window keeps the focus, and a press after both is written.
        for gain_first in [true, false] {
            let mut driven = Driven::new(2);
            driven.focus(0, true);
            if gain_first {
                driven.focus(1, true);
                driven.focus(0, false);
            } else {
                driven.focus(0, false);
                driven.focus(1, true);
            }
            drained(&mut driven.rings);
            driven.key(1, 0x06, true, false);
            assert_eq!(
                fronts(&drained(&mut driven.rings)),
                vec![(0x06, true, false, compact(driven.ids[1]))],
                "gain first: {gain_first}"
            );
        }
    }

    #[test]
    fn window_conformance() {
        // At a loss of the focus: the bit of the focus written before `focus_lost`, so that the
        // releases are written and no press passes after; the releases carry the window.
        let mut driven = Driven::new(1);
        let window = compact(driven.ids[0]);
        driven.focus(0, true);
        driven.key(0, 0x07, true, false);
        driven.focus(0, false);
        driven.key(0, 0x08, true, false);
        driven.key(0, 0x07, false, false);
        let records = fronts(&drained(&mut driven.rings));
        assert_eq!(records.first(), Some(&(0x07, true, false, window)));
        assert_eq!(records.get(1), Some(&(0x07, false, true, window)));
        assert!(records.iter().all(|front| front.0 != 0x08));
        // Back with the focus, a press is written again.
        driven.focus(0, true);
        driven.key(0, 0x08, true, false);
        assert!(fronts(&drained(&mut driven.rings)).contains(&(0x08, true, false, window)));
    }

    #[test]
    fn window_visibility_requests_reach_the_system() {
        let mut driven = Driven::new(1);
        let id = driven.ids[0];
        let changes = [
            WindowChange::Visible(false),
            WindowChange::Minimized(true),
            WindowChange::Maximized(true),
            WindowChange::Focus,
            WindowChange::Visible(true),
        ];
        assert!(driven.client.request_changes(id, &changes).is_ok());
        driven.turn();
        let native = Driven::native(0);
        let reached = driven
            .log
            .ops()
            .into_iter()
            .filter(|(op, _)| matches!(op, NativeOp::Changed(at, _) if *at == native))
            .count();
        assert_eq!(reached, 5);
        let Ok(view) = driven.client.window(id) else {
            panic!("the window is read");
        };
        assert!(view.visible && view.minimized && view.maximized);
    }

    /// A window the engine hides or minimises is hidden from sight at once, and its lines are told,
    /// the system saying nothing: a window made behind a locked screen is out of sight for the
    /// system from its start, which then has no change to say. Shown again, its lines are told too.
    /// Fault seen failing: the hiding read from the events of the system alone (the lines hear
    /// nothing, the window is said in sight, and its output goes on drawing every image).
    #[test]
    fn a_window_hidden_by_a_command_is_out_of_sight_without_the_system() {
        let mut driven = Driven::new(1);
        let id = driven.ids[0];
        let (line, heard) = HearsWindows::new();
        registered(&mut driven, line);
        let _created = heard_of(&heard);
        let mut asks = |change: WindowChange, hidden: bool, told: bool| {
            let asked = format!("{change:?}");
            assert!(driven.client.request_changes(id, &[change]).is_ok());
            driven.turn();
            assert!(
                driven
                    .client
                    .window(id)
                    .is_ok_and(|view| view.occluded == hidden),
                "{asked}"
            );
            let notices = told.then_some(WindowNotice::Occluded {
                id,
                occluded: hidden,
            });
            assert_eq!(heard_of(&heard), Vec::from_iter(notices), "{asked}");
        };
        asks(WindowChange::Visible(false), true, true);
        // Out of sight already: nothing more to say, and still hidden while one reason holds.
        asks(WindowChange::Minimized(true), true, false);
        asks(WindowChange::Visible(true), true, false);
        asks(WindowChange::Minimized(false), false, true);
    }

    /// The system asks a window drawn again, as X11 does without a compositor once what covered it
    /// goes: its lines are told, once each time, of that window alone; never one out of sight, whose
    /// return is told by itself. Fault seen failing: the request left to the interface alone.
    #[test]
    fn a_window_the_system_asks_drawn_is_told_exposed() {
        let mut driven = Driven::new(2);
        let id = driven.ids[1];
        let (line, heard) = HearsWindows::new();
        registered(&mut driven, line);
        let _created = heard_of(&heard);
        let asked = PlatformEvent::RedrawRequested {
            window: Driven::native(1),
        };
        driven.event(&asked);
        assert_eq!(heard_of(&heard), vec![WindowNotice::Exposed { id }]);
        let hide = [WindowChange::Visible(false)];
        assert!(driven.client.request_changes(id, &hide).is_ok());
        driven.turn();
        let _hidden = heard_of(&heard);
        driven.event(&asked);
        assert_eq!(heard_of(&heard), vec![], "out of sight");
    }

    /// A window minimised by a command, then given back by the person where the system does not say
    /// it (Wayland, or X11 late): the focus it takes says it back in sight, once; not where the system
    /// still says it minimised. Faults to see failing: the focus changing nothing of it (its output
    /// never draws again); every focus told as a return (an image drawn at each).
    #[test]
    fn a_window_that_takes_the_focus_is_not_minimised() {
        for minimized in [None, Some(false)] {
            let mut driven = Driven::new(1);
            let (id, window) = (driven.ids[0], Driven::native(0));
            let (line, heard) = HearsWindows::new();
            registered(&mut driven, line);
            let minimize = [WindowChange::Minimized(true)];
            assert!(driven.client.request_changes(id, &minimize).is_ok());
            driven.turn();
            let _hidden = heard_of(&heard);
            let shown = WindowNotice::Occluded {
                id,
                occluded: false,
            };
            for (focused, minimized, told) in [
                (false, minimized, vec![]),
                (true, Some(true), vec![]),
                (true, minimized, vec![shown]),
                (true, minimized, vec![]),
            ] {
                driven.event(&PlatformEvent::Focus {
                    window,
                    focused,
                    minimized,
                });
                assert_eq!(heard_of(&heard), told, "{focused}, {minimized:?}");
            }
            assert!(
                driven
                    .client
                    .window(id)
                    .is_ok_and(|view| !view.minimized && !view.occluded)
            );
        }
    }

    /// Windows says a window minimised by a size of nothing, then given back by its size: its lines
    /// are told both times, once each. Fault to see failing: only the size told.
    #[test]
    fn a_window_minimised_by_its_size_alone_is_told_hidden() {
        let mut driven = Driven::new(1);
        let (id, window) = (driven.ids[0], Driven::native(0));
        let (line, heard) = HearsWindows::new();
        registered(&mut driven, line);
        let _created = heard_of(&heard);
        for (size_px, occluded) in [([0, 0], true), ([640, 480], false)] {
            for _ in 0..2 {
                driven.event(&PlatformEvent::Resized {
                    window,
                    size_px,
                    minimized: None,
                    maximized: None,
                });
            }
            assert_eq!(
                heard_of(&heard),
                vec![WindowNotice::Occluded { id, occluded }]
            );
        }
    }

    /// Where the system hides no window (Wayland), one that a request hides stays on the screen: it
    /// is said shown, and goes on drawing. Fault to see failing: the request alone believed (the
    /// window stays on the screen, still).
    #[test]
    fn a_window_the_system_cannot_hide_stays_in_sight() {
        let mut driven = Driven::new(1);
        let id = driven.ids[0];
        driven
            .client
            .shared
            .link
            .no_hiding
            .store(true, Ordering::Release);
        let hide = [WindowChange::Visible(false)];
        assert!(driven.client.request_changes(id, &hide).is_ok());
        driven.turn();
        assert!(
            driven
                .client
                .window(id)
                .is_ok_and(|view| view.visible && !view.occluded)
        );
    }

    #[test]
    fn the_changes_of_one_command_take_one_place_of_the_queue() {
        let driven = Driven::new(1);
        let id = driven.ids[0];
        let changes = [
            WindowChange::Title("one".into()),
            WindowChange::Visible(false),
            WindowChange::Size([10, 10]),
        ];
        assert!(driven.client.request_changes(id, &changes).is_ok());
        assert_eq!(driven.client.shared.requests.len(), 1);
    }

    #[test]
    fn stale_window_handle_refused_by_the_client() {
        let mut driven = Driven::new(1);
        let id = driven.ids[0];
        assert!(driven.client.request_destroy(id).is_ok());
        driven.turn();
        let refused = driven.client.request_changes(id, &[WindowChange::Focus]);
        assert_eq!(
            refused.map_err(|error| error.code()),
            Err(crate::codes::STALE_HANDLE)
        );
    }

    #[test]
    fn a_window_created_shows_what_the_system_gave_it() {
        // The scale and the size of the window are the system's, never one and the size asked.
        let driven = Driven::on(1, vec![display()], 2.0);
        let Ok(view) = driven.client.window(driven.ids[0]) else {
            panic!("the window is read");
        };
        assert_eq!(view.scale, 2.0);
        assert_eq!(view.size_px, [640, 480]);
        assert_eq!(view.title, "test");
        assert!(view.decorations);
    }

    #[test]
    fn the_displays_read_at_the_start_are_published() {
        // The first read of the displays, made to size the first window, publishes them as any
        // change does: the facts and the events are never lost at the start.
        let driven = Driven::on(1, vec![display()], 1.0);
        assert_eq!(driven.display_reads(), 1);
        assert_eq!(driven.display_changes(), 1);
    }

    #[test]
    fn a_window_minimised_then_given_back_is_no_longer_minimised() {
        let mut driven = Driven::new(1);
        let window = Driven::native(0);
        driven.event(&PlatformEvent::Resized {
            window,
            size_px: [0, 0],
            minimized: None,
            maximized: None,
        });
        assert!(
            driven
                .client
                .window(driven.ids[0])
                .is_ok_and(|view| view.minimized)
        );
        driven.event(&PlatformEvent::Resized {
            window,
            size_px: [640, 480],
            minimized: None,
            maximized: None,
        });
        assert!(
            driven
                .client
                .window(driven.ids[0])
                .is_ok_and(|view| !view.minimized)
        );
    }

    /// A window the manager maximises, or gives back, says so with nothing asked by the engine, by its
    /// size or by the word of the system apart (X11); a size that says nothing of it leaves the last
    /// word. Fault seen failing: the state asked alone kept (the window maximised by the system said
    /// as it was).
    #[test]
    fn a_window_the_system_maximises_is_said_maximised() {
        let mut driven = Driven::new(1);
        let (id, window) = (driven.ids[0], Driven::native(0));
        let sized = |maximized| PlatformEvent::Resized {
            window,
            size_px: [640, 480],
            minimized: None,
            maximized,
        };
        let apart = |maximized| PlatformEvent::Maximized { window, maximized };
        for (event, maximized) in [
            (apart(true), true),
            (sized(None), true),
            (apart(false), false),
            (sized(Some(true)), true),
            (sized(Some(false)), false),
        ] {
            driven.event(&event);
            assert!(
                driven
                    .client
                    .window(id)
                    .is_ok_and(|view| view.maximized == maximized),
                "{event:?}"
            );
        }
    }

    #[test]
    fn the_displays_are_read_again_only_when_a_window_leaves_its_display() {
        let mut driven = Driven::on(1, vec![display()], 1.0);
        let window = Driven::native(0);
        let before = driven.display_reads();
        // Within its display: no read of the system.
        driven.event(&PlatformEvent::Moved {
            window,
            position_px: [300, 200],
        });
        driven.event(&PlatformEvent::Resized {
            window,
            size_px: [800, 600],
            minimized: None,
            maximized: None,
        });
        driven.turn();
        assert_eq!(driven.display_reads(), before);
        // Out of it: read again.
        driven.event(&PlatformEvent::Moved {
            window,
            position_px: [3_000, 200],
        });
        driven.turn();
        assert_eq!(driven.display_reads(), before + 1);
        // A change of scale reads them again too.
        driven.event(&PlatformEvent::ScaleChanged { window, scale: 2.0 });
        driven.turn();
        assert_eq!(driven.display_reads(), before + 2);
    }

    #[test]
    fn a_wheel_in_pixels_is_written_in_lines() {
        assert_eq!(wheel_of_48_pixels(1.0), vec![[0.0, 3.0]]);
    }

    /// The wheels written for a scroll of 48 pixels of the system, on a window at `scale`.
    fn wheel_of_48_pixels(scale: f64) -> Vec<[f64; 2]> {
        let mut driven = Driven::on(1, vec![display()], scale);
        driven.focus(0, true);
        drained(&mut driven.rings);
        driven.event(&PlatformEvent::Wheel {
            window: Driven::native(0),
            delta: [0.0, 48.0],
            unit: WheelUnit::Pixels,
        });
        drained(&mut driven.rings)
            .iter()
            .filter(|record| record.kind == InputKind::Wheel)
            .filter_map(InputRecord::motion_delta)
            .collect()
    }

    #[test]
    fn a_text_is_written_without_its_characters_of_control() {
        let mut driven = Driven::new(1);
        driven.focus(0, true);
        drained(&mut driven.rings);
        driven.event(&PlatformEvent::Text {
            window: Driven::native(0),
            text: "a\u{8}b\r",
        });
        let texts: Vec<String> = drained(&mut driven.rings)
            .iter()
            .filter_map(|record| record.text().map(str::to_owned))
            .collect();
        assert_eq!(texts, vec!["a".to_owned(), "b".to_owned()]);
    }

    #[test]
    fn the_devices_of_the_window_are_detached_when_the_loop_ends() {
        let mut driven = Driven::new(1);
        driven.core.finish_for_tests();
        let detached = drained(&mut driven.rings)
            .iter()
            .filter(|record| record.kind == InputKind::Detach)
            .count();
        assert_eq!(detached, 3);
    }

    #[test]
    fn a_window_destroyed_frees_its_slot_and_its_focus() {
        let mut driven = Driven::new(1);
        let window = compact(driven.ids[0]);
        driven.focus(0, true);
        driven.key(0, 0x04, true, false);
        drained(&mut driven.rings);
        assert!(driven.client.request_destroy(driven.ids[0]).is_ok());
        driven.turn();
        let mut views = Vec::new();
        assert_eq!(driven.client.windows(&mut views), 0);
        assert!(views.is_empty());
        // The focus released: no window holds it, and the key held is released, for the window.
        assert!(!driven.core.table.any_focused());
        assert_eq!(
            fronts(&drained(&mut driven.rings)),
            vec![(0x04, false, true, window)]
        );
    }

    #[test]
    fn a_wheel_in_pixels_counts_its_lines_at_the_scale_of_the_window() {
        // The setting counts the pixels of a line at the scale of one: at the scale of two, a line
        // is twice as many pixels of the system.
        assert_eq!(wheel_of_48_pixels(2.0), vec![[0.0, 1.5]]);
    }

    #[test]
    fn a_window_minimised_is_what_the_system_says_whatever_its_size() {
        let mut driven = Driven::new(1);
        let window = Driven::native(0);
        let minimized = |driven: &Driven| {
            driven
                .client
                .window(driven.ids[0])
                .is_ok_and(|view| view.minimized)
        };
        // The system says minimised, the size kept.
        driven.event(&PlatformEvent::Resized {
            window,
            size_px: [640, 480],
            minimized: Some(true),
            maximized: None,
        });
        assert!(minimized(&driven));
        // The system says it given back, the size nothing.
        driven.event(&PlatformEvent::Resized {
            window,
            size_px: [0, 0],
            minimized: Some(false),
            maximized: None,
        });
        assert!(!minimized(&driven));
        // Told with the occlusion too.
        driven.event(&PlatformEvent::Occluded {
            window,
            occluded: true,
            minimized: Some(true),
        });
        assert!(minimized(&driven));
        // An occlusion that ends where the system does not say the state: still minimised.
        driven.event(&PlatformEvent::Occluded {
            window,
            occluded: false,
            minimized: None,
        });
        assert!(minimized(&driven));
        // Given back by the person, its size kept: the system says it in sight and not minimised.
        // Fault seen failing: minimised never cleared by an occlusion (the window stays said
        // hidden, and its output draws nothing until its size changes).
        driven.event(&PlatformEvent::Occluded {
            window,
            occluded: false,
            minimized: Some(false),
        });
        assert!(!minimized(&driven));
    }

    /// A window covered by another, then minimised, then given back under it: its commands say so, and its
    /// sight is not told again. Fault seen failing: the event not taken.
    #[test]
    fn a_window_minimised_while_covered_is_said_minimised() {
        let mut driven = Driven::new(1);
        let window = Driven::native(0);
        driven.event(&PlatformEvent::Occluded {
            window,
            occluded: true,
            minimized: Some(false),
        });
        for minimized in [true, false] {
            driven.event(&PlatformEvent::Minimized { window, minimized });
            assert!(
                driven
                    .client
                    .window(driven.ids[0])
                    .is_ok_and(|view| view.minimized == minimized && view.occluded)
            );
        }
    }

    /// Fault seen by reading, not run: the flag kept, the output of the window waits for ever.
    #[test]
    fn a_window_in_sight_is_not_minimised_though_the_system_still_says_it() {
        let mut driven = Driven::new(1);
        let window = Driven::native(0);
        let mut told = |occluded, minimized| {
            driven.event(&PlatformEvent::Occluded {
                window,
                occluded,
                minimized,
            });
            driven
                .client
                .window(driven.ids[0])
                .is_ok_and(|view| view.minimized)
        };
        assert!(told(true, Some(true)));
        // A system that says nothing changes nothing.
        assert!(told(false, None));
        // As it opens again.
        assert!(!told(false, Some(true)));
        // Covered by another window, never minimised.
        assert!(!told(true, Some(false)));
    }

    #[test]
    fn a_window_that_goes_on_moving_off_every_display_reads_them_once() {
        let mut driven = Driven::on(1, vec![display()], 1.0);
        let window = Driven::native(0);
        let before = driven.display_reads();
        let to = |driven: &mut Driven, position_px: [i32; 2]| {
            driven.natives.moved(window, position_px);
            driven.event(&PlatformEvent::Moved {
                window,
                position_px,
            });
            driven.turn();
        };
        // Out of its display: read once.
        to(&mut driven, [3_000, 200]);
        assert_eq!(driven.display_reads(), before + 1);
        // On no display, moving on: nothing read.
        for x in [3_100, 3_200, 3_300] {
            to(&mut driven, [x, 200]);
        }
        assert_eq!(driven.display_reads(), before + 1);
        // Back on a display of the list: read again.
        to(&mut driven, [300, 200]);
        assert_eq!(driven.display_reads(), before + 2);
    }

    #[test]
    fn a_life_taken_late_keeps_the_settings_changed_since_its_preparation() {
        let mut driven = Driven::new(0);
        // Prepared at the settings of the tests, then changed before the loop takes it.
        let next = next_client(&driven);
        next.shared.set_pixels_per_line(8.0);
        driven
            .client
            .shared
            .link
            .hand_next(Box::new(life(&next, PumpProducers::none())));
        let id = asked(&next, "a window is asked of the next life");
        driven.turn();
        assert!(next.window(id).is_ok_and(|view| view.created));
        assert_eq!(next.shared.pixels_per_line(), 8.0);
    }

    /// What was refused of a request is read with its reason once the request no longer waits, until
    /// the same change is taken; the next window of the slot has nothing of it. Faults posed: the
    /// refusal let go of → the list is empty; a change taken not told → its refusal stays; the slot
    /// freed with its refusals → the next window shows them.
    #[test]
    fn a_change_refused_is_said_with_its_reason() {
        let mut driven = Driven::new(1);
        let id = driven.ids[0];
        let state = crate::commands::WindowState::new(
            driven.client.clone(),
            &crate::settings::WindowBaseSettings::default(),
        );
        // Whether a request waits, and the changes refused.
        let read = |id| {
            let Ok(view) = driven.client.window(id) else {
                panic!("the window is read");
            };
            let entry = state.entry(view);
            let refused: Vec<_> = entry
                .refused
                .into_iter()
                .map(|refused| (refused.change, refused.code, refused.message))
                .collect();
            (entry.waiting, refused)
        };
        let said = |change: &str| {
            (
                change.to_owned(),
                crate::codes::SYSTEM_REFUSED.as_str().to_owned(),
                "the reference system refuses every change".to_owned(),
            )
        };
        let ask = |changes: &[WindowChange]| {
            assert!(driven.client.request_changes(id, changes).is_ok());
        };
        assert_eq!(read(id), (false, vec![]));
        ask(&[WindowChange::Title("a".into()), WindowChange::Size([9, 9])]);
        assert_eq!(read(id), (true, vec![]), "asked, not served yet");
        driven.natives.refuses_changes = true;
        turn_of(&mut driven.core, &driven.end, &mut driven.natives);
        assert_eq!(read(id), (false, vec![said("title"), said("size_px")]));
        driven.natives.refuses_changes = false;
        ask(&[WindowChange::Title("a".into())]);
        turn_of(&mut driven.core, &driven.end, &mut driven.natives);
        assert_eq!(read(id), (false, vec![said("size_px")]), "one taken");
        assert!(driven.client.request_destroy(id).is_ok());
        turn_of(&mut driven.core, &driven.end, &mut driven.natives);
        let next = asked(&driven.client, "a window is asked in the slot freed");
        assert_eq!(next.raw().index(), id.raw().index());
        assert_eq!(read(next), (true, vec![]));
    }

    /// What a command asks of the least size, of the area of the composition and of the mark of the
    /// document reaches the system, and reads back; the place it had, from its display, is what
    /// takes a place back. Fault seen failing: none of the three written on the board.
    #[test]
    fn the_changes_of_the_interface_read_back() {
        let mut driven = Driven::new(1);
        let id = driven.ids[0];
        let state = crate::commands::WindowState::new(
            driven.client.clone(),
            &crate::settings::WindowBaseSettings::default(),
        );
        let place = WindowChange::Place(crate::client::WindowPlace::Desktop([3, 4]));
        let changes = [
            WindowChange::LeastSize(Some([320, 200])),
            WindowChange::CompositionArea {
                position_px: [-4, 5],
                size_px: [6, 7],
            },
            WindowChange::DocumentEdited(true),
            place,
        ];
        let Ok((view, waits)) = state.view_for_set(id) else {
            panic!("the window is read");
        };
        let before = state.checked_set(&view, waits, &changes).ok();
        assert!(before.is_some_and(|before| {
            before.place.as_deref() == Some("on_display")
                && before.place_px == Some(vec![0, 0])
                && before.place_display.is_some()
        }));
        assert!(driven.client.request_changes(id, &changes).is_ok());
        driven.turn();
        let reached = driven.log.ops();
        let reached = |change: &WindowChange| {
            let asked = NativeOp::Changed(Driven::native(0), change.clone());
            reached.iter().any(|(op, _)| *op == asked)
        };
        assert!(changes.iter().all(reached), "each asked of the system");
        assert!(driven.client.window(id).is_ok_and(|view| {
            view.least_size_px == Some([320, 200])
                && view.composition_area == Some(([-4, 5], [6, 7]))
                && view.document_edited
        }));
    }

    /// A window that could not be made is read with the reason, the one of the system or of the loop, as
    /// a change refused is, and still once its slot holds another; one closed after it was made has
    /// none. Fault seen failing: the refusal of the system let go of → every reason is « no longer
    /// exists ».
    #[test]
    fn a_window_never_made_says_why() {
        let mut driven = Driven::new(1);
        let id = driven.ids[0];
        let why = |driven: &Driven, id| match driven.client.window(id) {
            Err(error) if error.code() == crate::codes::STALE_HANDLE => error.0.message.to_string(),
            other => panic!("a window that is not: {other:?}"),
        };
        driven.natives.refuses_creations = true;
        let by_system = asked(&driven.client, "a window is asked");
        driven.turn();
        driven.natives.refuses_creations = false;
        let made = asked(&driven.client, "another is asked in its slot");
        assert_eq!(made.raw().index(), by_system.raw().index());
        driven.turn();
        assert!(driven.client.window(made).is_ok_and(|view| view.created));
        assert_eq!(
            why(&driven, by_system),
            "this window was not created (window.system_refused): \
             the reference system refuses every window"
        );
        // Its parent closes just before it, in the same turn.
        assert!(driven.client.request_destroy(id).is_ok());
        let palette = child_spec(id, ChildRole::Palette);
        let orphan = driven.client.request_create(&palette);
        // Asked before the loop knew that its system floats none.
        let menu = child_spec(made, ChildRole::Menu);
        let menu = driven.client.request_create(&menu);
        let (Ok(orphan), Ok(menu)) = (orphan, menu) else {
            panic!("a palette and a menu are asked");
        };
        let link = &driven.client.shared.link;
        link.no_floating.store(true, Ordering::Release);
        driven.turn();
        assert_eq!(
            why(&driven, id),
            "this window no longer exists; window.list says which exist"
        );
        assert!(why(&driven, orphan).contains("(window.stale_handle)"));
        assert!(why(&driven, menu).contains("(window.child_unavailable)"));
    }

    #[test]
    fn a_cursor_the_system_refuses_leaves_the_mode_in_force() {
        let mut driven = Driven::new(1);
        let id = driven.ids[0];
        driven.natives.refuses_changes = true;
        assert!(
            driven
                .client
                .request_changes(id, &[WindowChange::Cursor(CursorMode::Locked)])
                .is_ok()
        );
        driven.turn();
        assert!(
            driven
                .client
                .window(id)
                .is_ok_and(|view| view.cursor == CursorMode::Visible)
        );
        driven.natives.refuses_changes = false;
        assert!(
            driven
                .client
                .request_changes(id, &[WindowChange::Cursor(CursorMode::Locked)])
                .is_ok()
        );
        driven.turn();
        assert!(
            driven
                .client
                .window(id)
                .is_ok_and(|view| view.cursor == CursorMode::Locked)
        );
    }

    #[test]
    fn the_shape_of_the_cursor_reaches_the_system_and_reads_back() {
        let mut driven = Driven::new(1);
        let id = driven.ids[0];
        let shape = WindowChange::CursorIcon(crate::cursor::CursorIcon::Text);
        assert!(
            driven
                .client
                .request_changes(id, core::slice::from_ref(&shape))
                .is_ok()
        );
        driven.turn();
        assert!(
            driven
                .log
                .ops()
                .iter()
                .any(|(op, _)| *op == NativeOp::Changed(Driven::native(0), shape.clone()))
        );
        assert!(
            driven
                .client
                .window(id)
                .is_ok_and(|view| view.cursor_icon == crate::cursor::CursorIcon::Text)
        );
    }

    #[test]
    fn without_a_display_a_window_is_refused_and_a_start_waits_for_one() {
        let mut driven = Driven::on(0, Vec::new(), 1.0);
        // The first read found none: a window asked now is refused by its name.
        assert_eq!(
            driven
                .client
                .request_create(&spec())
                .map_err(|error| error.code()),
            Err(crate::codes::NO_DISPLAY)
        );
        // A start waits for a display; the loop reads the displays at each passage meanwhile.
        let started = Arc::new(core::sync::atomic::AtomicBool::new(false));
        let told = Arc::clone(&started);
        assert!(
            driven
                .client
                .shared
                .link
                .wait_for_display(Box::new(move || {
                    told.store(true, Ordering::SeqCst);
                }))
                .is_some()
        );
        driven.turn();
        assert!(!started.load(Ordering::SeqCst));
        driven.natives.set_displays(vec![display()]);
        driven.turn();
        assert!(started.load(Ordering::SeqCst), "the start is asked again");
        assert!(driven.client.request_create(&spec()).is_ok());
    }

    #[test]
    fn a_window_asked_before_the_first_read_without_a_display_is_refused() {
        let client = client();
        let id = asked(&client, "the displays are not read yet: asked");
        let mut driven = Driven::on(0, Vec::new(), 1.0);
        driven.client = client.clone();
        let (_rings, producers) = rings();
        driven.core = PumpCore::new(life(&client, producers), driven.clock);
        driven.turn();
        assert_eq!(
            client.window(id).map_err(|error| error.code()),
            Err(crate::codes::STALE_HANDLE)
        );
        assert_eq!(client.shared.counts.refused.load(Ordering::Relaxed), 1);
    }

    #[test]
    fn a_list_goes_on_from_its_cursor_within_its_limit() {
        let driven = Driven::new(3);
        let mut views = Vec::new();
        let next = driven.client.windows_from(0, 2, &mut views);
        assert_eq!(views.len(), 2);
        assert_eq!(next, Some(2));
        let next = driven.client.windows_from(2, 2, &mut views);
        assert_eq!(views.len(), 1);
        assert_eq!(next, None);
    }

    #[test]
    fn an_older_guard_dropped_late_leaves_the_newer_wait_for_a_display() {
        let link = crate::client::LoopLink::new();
        link.note_displays(false);
        let Some(older) = link.wait_for_display(Box::new(|| {})) else {
            panic!("the first start waits");
        };
        let Some(newer) = link.wait_for_display(Box::new(|| {})) else {
            panic!("the next start waits");
        };
        // The guard of the older start, dropped after the newer one waits: the wait stays.
        link.forget_display_waiter(older);
        assert!(link.awaits_display());
        link.forget_display_waiter(newer);
        assert!(!link.awaits_display());
    }

    /// A window the loop writes as the list is read is said, never left out in silence: the
    /// whole list counts it skipped, and a page ends before it, its slot the next cursor; the
    /// write over, it is read whole. Fault seen failing: the window skipped in silence (no count,
    /// the page going on past it, without a next cursor).
    #[test]
    fn a_window_the_loop_writes_as_the_list_is_read_is_said_not_left_out() {
        let driven = Driven::new(3);
        let ids = driven.ids.clone();
        driven.client.shared.board.hold_write_for_tests(ids[1]);
        let mut views = Vec::new();
        assert_eq!(driven.client.windows(&mut views), 1, "one window skipped");
        let read: Vec<WindowId> = views.iter().map(|view| view.id).collect();
        assert_eq!(read, vec![ids[0], ids[2]]);
        assert_eq!(driven.client.windows_from(0, 3, &mut views), Some(1));
        assert_eq!(views.len(), 1, "the page ends before the window written");
        assert_eq!(driven.client.windows_from(1, 3, &mut views), Some(1));
        assert!(views.is_empty(), "a page from it waits for it");
        // The write over (the sequence number even again): every window read.
        driven.client.shared.board.hold_write_for_tests(ids[1]);
        assert_eq!(driven.client.windows(&mut views), 0);
        assert_eq!(views.len(), 3);
        assert_eq!(driven.client.windows_from(1, 3, &mut views), None);
        assert_eq!(views.len(), 2);
    }

    /// `window.status` counts a window the loop is writing as it reads the list: three windows,
    /// one of them held in writing, are three. Fault seen failing: the window skipped left out of
    /// the count (two).
    #[test]
    fn the_status_counts_a_window_the_loop_is_writing() {
        let driven = Driven::new(3);
        let state = crate::commands::window::WindowState::new(
            driven.client.clone(),
            &crate::settings::WindowBaseSettings::default(),
        );
        driven
            .client
            .shared
            .board
            .hold_write_for_tests(driven.ids[1]);
        let windows = state.status().windows;
        driven
            .client
            .shared
            .board
            .hold_write_for_tests(driven.ids[1]);
        assert_eq!(windows, 3);
    }

    /// A window the loop destroys as the list is read is never counted skipped: its slot written
    /// while it closes, then while it is emptied, reads as no window, the count and the pages
    /// untouched. Fault seen failing: every read that crossed a write said busy, whatever the
    /// state of the slot (a window gone counted, a page stopped before it).
    #[test]
    fn a_window_the_loop_destroys_as_the_list_is_read_is_not_counted_skipped() {
        let driven = Driven::new(3);
        let ids = driven.ids.clone();
        let board = &driven.client.shared.board;
        assert!(board.move_state(ids[1], SlotState::Open, SlotState::Closing));
        board.hold_write_for_tests(ids[1]);
        let mut views = Vec::new();
        assert_eq!(driven.client.windows(&mut views), 0, "closing: no window");
        assert_eq!(views.len(), 2);
        assert_eq!(driven.client.windows_from(0, 3, &mut views), None);
        assert_eq!(views.len(), 2);
        // Its slot emptied while the write is still under way.
        board.free(ids[1]);
        assert_eq!(driven.client.windows(&mut views), 0, "freed: no window");
        assert_eq!(views.len(), 2);
    }

    /// A line that counts the changes of the displays it is told.
    struct CountsDisplays(Arc<AtomicU32>);

    impl SurfaceLine for CountsDisplays {
        fn serve(&mut self, _windows: &mut dyn LineWindows) {}
        fn notice(&mut self, _notice: WindowNotice, _windows: &mut dyn LineWindows) {}
        fn displays_changed(&mut self, _windows: &mut dyn LineWindows) {
            self.0.fetch_add(1, Ordering::Relaxed);
        }
        fn release(
            &mut self,
            _window: WindowId,
            _windows: &mut dyn LineWindows,
            _wait: crate::line::ReleaseWait,
        ) -> bool {
            true
        }
        fn ended(&self) -> bool {
            false
        }
    }

    /// The loop with one window, a line counting the changes of the displays it is told
    /// registered and its first passage made: the loop, the count, and the version of the list of
    /// the displays then.
    #[track_caller]
    fn counting_displays() -> (Driven, Arc<AtomicU32>, u64) {
        let mut driven = Driven::new(1);
        let told = Arc::new(AtomicU32::new(0));
        assert!(
            driven
                .client
                .register_line(Box::new(CountsDisplays(Arc::clone(&told))))
                .is_ok()
        );
        driven.turn();
        let version = driven.client.displays().version();
        (driven, told, version)
    }

    /// A display whose cadence changes, its window staying on it, raises the version of the list
    /// and is told to each line, once; a read that finds the same list raises nothing and tells
    /// nothing; a display plugged in is told the same way. Faults seen failing: no version raised
    /// (a reader that keeps the version never reads the new cadence); no line told (the module
    /// that presents is not served for it).
    #[test]
    fn a_display_that_changes_its_cadence_raises_the_version_and_tells_the_lines() {
        let (mut driven, told, before) = counting_displays();
        // The same list read again: nothing raised, nothing told.
        driven.reread();
        assert_eq!(driven.client.displays().version(), before);
        assert_eq!(told.load(Ordering::Relaxed), 0);
        // The same display, at 120 Hz now (a cadence the person changed).
        let faster = DisplayInfo {
            nominal: Some(t3dd_base::Rate::whole(120)),
            ..display()
        };
        driven.shows(vec![faster]);
        let after = driven.client.displays().version();
        assert_ne!(after, before, "the version raised");
        assert_eq!(told.load(Ordering::Relaxed), 1, "the line told once");
        let mut displays = Vec::new();
        driven.client.displays().read(&mut displays);
        assert_eq!(displays[0].nominal, Some(t3dd_base::Rate::whole(120)));
        let Ok(view) = driven.client.window(driven.ids[0]) else {
            panic!("the window is read");
        };
        assert_eq!(
            view.on_display,
            Some(display().key),
            "the window stays on its display"
        );
        // A second display plugged in.
        let second = DisplayInfo {
            key: DisplayKey(2),
            ..display()
        };
        driven.shows(vec![faster, second]);
        assert_ne!(driven.client.displays().version(), after);
        assert_eq!(told.load(Ordering::Relaxed), 2);
    }

    /// The headroom of the high range now, alone changed (the brightness set by the person or the
    /// system), raises the version, which the threads that present follow (the profile read again
    /// at each change of display or of headroom), and tells no line: the module is served only
    /// for a change past the brightness. A headroom the system gives as not a number, read again
    /// the same, changes nothing. Faults seen failing: a change of the headroom alone left out (no
    /// version); a line told for the brightness alone; the values compared as numbers (a headroom
    /// not a number a change at each read).
    #[test]
    fn the_headroom_now_alone_raises_the_version_and_one_not_a_number_does_not() {
        let (mut driven, told, before) = counting_displays();
        let brighter = DisplayInfo {
            hdr: crate::display::HdrCaps {
                current_headroom: Some(2.0),
                ..display().hdr
            },
            ..display()
        };
        driven.shows(vec![brighter]);
        let after = driven.client.displays().version();
        assert_ne!(after, before, "the version raised");
        assert_eq!(
            told.load(Ordering::Relaxed),
            0,
            "no line told for the brightness"
        );
        let mut displays = Vec::new();
        driven.client.displays().read(&mut displays);
        assert_eq!(displays[0].hdr.current_headroom, Some(2.0), "written");
        // A headroom not a number, read twice: one change, then none.
        let unknown = DisplayInfo {
            hdr: crate::display::HdrCaps {
                current_headroom: Some(f32::NAN),
                ..brighter.hdr
            },
            ..brighter
        };
        driven.shows(vec![unknown]);
        let unknown_at = driven.client.displays().version();
        assert_ne!(unknown_at, after);
        driven.reread();
        assert_eq!(
            driven.client.displays().version(),
            unknown_at,
            "the same value"
        );
        assert_eq!(told.load(Ordering::Relaxed), 0);
        // The peak read: a change past the brightness, told.
        let peaked = DisplayInfo {
            hdr: crate::display::HdrCaps {
                peak_nits: Some(1_000.0),
                ..unknown.hdr
            },
            ..unknown
        };
        driven.shows(vec![peaked]);
        assert_eq!(
            told.load(Ordering::Relaxed),
            1,
            "the line told for the peak"
        );
    }

    #[test]
    fn a_list_full_at_its_last_window_has_no_next_cursor() {
        let driven = Driven::new(2);
        let mut views = Vec::new();
        assert_eq!(driven.client.windows_from(0, 2, &mut views), None);
        assert_eq!(views.len(), 2);
    }

    #[test]
    fn the_counts_of_the_last_read_keep_together() {
        let counts = crate::client::PumpCounts::default();
        counts.note_last_read(3, 2, 1);
        let last = counts.last_read();
        assert_eq!((last.added, last.removed, last.changed), (3, 2, 1));
    }

    #[test]
    fn a_window_sliding_on_its_display_reads_nothing_whatever_display_the_system_names() {
        // Two displays side by side; the system names the second for a window whose centre is on
        // the first: its moves within the first read nothing, and the key published is the
        // system's.
        let second = DisplayInfo {
            key: DisplayKey(2),
            position_px: [1920, 0],
            ..display()
        };
        let mut driven = Driven::on(0, vec![display(), second], 1.0);
        driven.natives.gives_display = Some(DisplayKey(2));
        let id = asked(&driven.client, "a window is asked");
        driven.turn();
        assert!(
            driven
                .client
                .window(id)
                .is_ok_and(|view| view.on_display == Some(DisplayKey(2)))
        );
        let before = driven.display_reads();
        for x in [10, 40, 80, 120] {
            driven.event(&PlatformEvent::Moved {
                window: Driven::native(0),
                position_px: [x, 10],
            });
            driven.turn();
        }
        assert_eq!(driven.display_reads(), before);
    }

    #[test]
    fn a_life_running_without_a_display_reads_them_at_each_passage_until_it_ends() {
        let mut driven = Driven::on(0, Vec::new(), 1.0);
        let first = driven.display_reads();
        driven.turn();
        driven.turn();
        assert_eq!(driven.display_reads(), first + 2, "read at each passage");
        // A display back: the life takes windows again, by itself.
        driven.natives.set_displays(vec![display()]);
        driven.turn();
        assert!(driven.client.request_create(&spec()).is_ok());
        // Gone again, read, then the life ends: nothing read for it any more.
        driven.shows(Vec::new());
        driven.client.shared.ask_close_all();
        driven.turn();
        let ended = driven.display_reads();
        driven.turn();
        driven.turn();
        assert_eq!(driven.display_reads(), ended);
    }

    #[test]
    fn a_window_says_the_display_the_system_gives_it() {
        let mut driven = Driven::on(1, vec![display()], 1.0);
        let id = driven.ids[0];
        let window = Driven::native(0);
        assert!(
            driven
                .client
                .window(id)
                .is_ok_and(|view| view.on_display == Some(DisplayKey(1)))
        );
        driven.natives.moved(window, [3_000, 200]);
        driven.event(&PlatformEvent::Moved {
            window,
            position_px: [3_000, 200],
        });
        driven.turn();
        assert!(
            driven
                .client
                .window(id)
                .is_ok_and(|view| view.on_display.is_none())
        );
    }

    #[test]
    fn a_mode_on_a_display_the_list_does_not_have_is_never_written() {
        let mut driven = Driven::new(1);
        let id = driven.ids[0];
        let elsewhere = WindowChange::Mode(WindowMode::Exclusive {
            display: Some(DisplayKey(9)),
        });
        assert!(
            driven
                .client
                .request_changes(id, core::slice::from_ref(&elsewhere))
                .is_ok()
        );
        driven.turn();
        assert!(
            driven
                .client
                .window(id)
                .is_ok_and(|view| view.mode == WindowMode::Windowed)
        );
        assert!(
            !driven
                .log
                .ops()
                .iter()
                .any(|(op, _)| *op == NativeOp::Changed(Driven::native(0), elsewhere.clone()))
        );
        // Created on it: refused, the handle stale.
        let Ok(asked) = driven.client.request_create(&WindowSpec {
            mode: WindowMode::Borderless {
                display: Some(DisplayKey(9)),
            },
            ..spec()
        }) else {
            panic!("a window is asked");
        };
        driven.turn();
        assert_eq!(
            driven.client.window(asked).map_err(|error| error.code()),
            Err(crate::codes::STALE_HANDLE)
        );
    }

    #[test]
    fn a_read_of_the_displays_keeps_what_it_found() {
        let driven = Driven::on(0, vec![display()], 1.0);
        let last = driven.client.shared.counts.last_read();
        assert_eq!((last.added, last.removed, last.changed), (1, 0, 0));
    }

    #[test]
    fn a_title_read_takes_its_length_not_its_bound() {
        let driven = Driven::new(1);
        let Ok(view) = driven.client.window(driven.ids[0]) else {
            panic!("the window is read");
        };
        assert_eq!(view.title, "test");
        assert!(view.title.capacity() < settings().title_max_bytes.get());
    }

    /// A realisation whose loop leaves on a fault at once.
    struct FailingBackend;

    /// A waker that wakes nothing.
    struct NoWake;

    impl LoopWaker for NoWake {
        fn wake(&self) {}
    }

    impl WindowBackend for FailingBackend {
        fn waker(&self) -> Arc<dyn LoopWaker> {
            Arc::new(NoWake)
        }

        fn floats_children(&self) -> bool {
            true
        }

        fn run(self: Box<Self>, _host: &mut dyn PumpHost) -> Result<(), WindowError> {
            Err(crate::client::loop_failed())
        }
    }

    #[test]
    fn a_loop_that_left_on_a_fault_makes_the_clients_refuse() {
        let client = client();
        let Ok(pump) = WindowPump::new(
            None,
            Box::new(FailingBackend),
            PumpProducers::none(),
            &client,
            PumpOutlets::default(),
            &settings(),
            MonotonicClock::start(),
        ) else {
            panic!("the pump is made");
        };
        assert!(pump.run(&CountingEnd::default()).is_err());
        assert_eq!(
            client.request_create(&spec()).map_err(|error| error.code()),
            Err(crate::codes::LOOP_FAILED)
        );
        // Whatever the window named, the loop gone is said first.
        let any = WindowId::from_raw(handle_at(0));
        assert_eq!(
            client
                .request_changes(any, &[WindowChange::Focus])
                .map_err(|error| error.code()),
            Err(crate::codes::LOOP_FAILED)
        );
    }

    #[test]
    fn a_life_ended_before_its_first_turn_attaches_nothing() {
        let client = client();
        apply_settings(&client.shared, &settings());
        let (mut rings, producers) = rings();
        let mut core = PumpCore::new(life(&client, producers), MonotonicClock::start());
        client.shared.ask_close_all();
        let end = CountingEnd::default();
        let mut natives = ReferenceNatives::new(NativeLog::default(), Vec::new());
        RunningHost {
            core: &mut core,
            end: &end,
        }
        .take_requests(&mut natives);
        assert!(drained(&mut rings).is_empty());
    }

    #[test]
    fn a_window_the_system_makes_minimised_is_read_minimised() {
        let client = client();
        apply_settings(&client.shared, &settings());
        let (_rings, producers) = rings();
        let mut core = PumpCore::new(life(&client, producers), MonotonicClock::start());
        let end = CountingEnd::default();
        let mut natives = ReferenceNatives::new(NativeLog::default(), vec![display()]);
        natives.created_minimized = Some(true);
        let id = asked(&client, "a window is asked");
        RunningHost {
            core: &mut core,
            end: &end,
        }
        .take_requests(&mut natives);
        assert!(client.window(id).is_ok_and(|view| view.minimized));
    }

    /// A window the system holds out of sight from its start, behind a locked screen, is read so a moment
    /// after it is shown: the system has no change to tell. Until then it draws: the system says every
    /// window out of sight for an instant as it is shown. One said in sight at once asks no turn.
    /// Faults seen failing: the start never read (the window is said in sight, and draws every image);
    /// the word of the system from before it was shown kept (its first image waits).
    #[test]
    fn a_window_out_of_sight_from_its_start_is_read_so() {
        for visible in [true, false] {
            let mut driven = Driven::new(1);
            driven.natives.occluded = Some(true);
            let values = &driven.client.shared.line_values;
            values.set_sight_settle_ms(
                crate::settings::WindowBaseSettings::default().sight_settle_ms,
            );
            let mut asked = spec();
            asked.placement.visible = visible;
            let Ok(id) = driven.client.request_create(&asked) else {
                panic!("a window is asked");
            };
            driven.turn();
            let hidden = |driven: &Driven| driven.client.window(id).is_ok_and(|view| view.occluded);
            if !visible {
                assert!(hidden(&driven) && driven.core.sight_due.is_none());
                // As macOS does of a window it hides: said covered, until it is told in sight.
                let window = driven.native_of(id);
                driven.event(&PlatformEvent::Occluded {
                    window,
                    occluded: true,
                    minimized: Some(false),
                });
                let show = [WindowChange::Visible(true)];
                assert!(driven.client.request_changes(id, &show).is_ok());
                driven.turn();
            }
            assert!(
                !hidden(&driven),
                "its first image waits, visible: {visible}"
            );
            assert!(
                driven
                    .core
                    .sight_due
                    .is_some_and(|due| due > driven.core.now())
            );
            assert_eq!(driven.core.next_turn_due(), driven.core.sight_due);
            settled(&mut driven, id);
            driven.turn();
            assert!(hidden(&driven), "shown, visible: {visible}");
            assert!(driven.core.sight_due.is_none(), "read once");
            // The screen unlocked: the system tells it, and it draws.
            let window = driven.native_of(id);
            driven.event(&PlatformEvent::Occluded {
                window,
                occluded: false,
                minimized: Some(false),
            });
            assert!(!hidden(&driven));
        }
    }

    /// Each window shown waits its own time: others shown after it, one after the other, never put off
    /// the read of the first, which would draw for ever out of sight; nor is one just shown read before
    /// its time. Fault seen failing: one time for all, put off by each window shown.
    #[test]
    fn a_window_shown_after_never_puts_off_the_sight_of_the_first() {
        let mut driven = Driven::new(0);
        driven.natives.occluded = Some(true);
        let settle = crate::settings::WindowBaseSettings::default().sight_settle_ms;
        let values = &driven.client.shared.line_values;
        values.set_sight_settle_ms(settle);
        let first = asked(&driven.client, "a window is asked");
        driven.turn();
        let its_time = driven.core.sight_due;
        let second = asked(&driven.client, "another is asked");
        driven.turn();
        assert_eq!(driven.core.sight_due, its_time, "the soonest is kept");
        settled(&mut driven, first);
        driven.turn();
        let hidden = |driven: &Driven, id| driven.client.window(id).is_ok_and(|view| view.occluded);
        assert!(hidden(&driven, first), "read at its time");
        assert!(!hidden(&driven, second), "its own time is not come");
        let due = driven.core.sight_due;
        assert!(due.is_some_and(|due| due > driven.core.now()));
        settled(&mut driven, second);
        driven.turn();
        assert!(hidden(&driven, second) && driven.core.sight_due.is_none());
    }

    /// A window asked minimised that the system leaves in sight draws again by itself: its state is
    /// read again a moment after it was asked, once. One the system minimised stays hidden. Fault seen
    /// failing: the word of the command kept for ever, the image of the window frozen.
    #[test]
    fn a_window_the_system_does_not_minimise_draws_again() {
        for ignores in [true, false] {
            let mut driven = Driven::new(1);
            let id = driven.ids[0];
            let settle = crate::settings::WindowBaseSettings::default().sight_settle_ms;
            let values = &driven.client.shared.line_values;
            values.set_sight_settle_ms(settle);
            driven.natives.ignores_minimizing = ignores;
            let minimize = [WindowChange::Minimized(true)];
            assert!(driven.client.request_changes(id, &minimize).is_ok());
            driven.turn();
            let state = |driven: &Driven| {
                let view = driven.client.window(id);
                view.map(|view| (view.minimized, view.occluded)).ok()
            };
            assert_eq!(state(&driven), Some((true, true)), "as it was asked");
            settled(&mut driven, id);
            driven.turn();
            assert_eq!(state(&driven), Some((!ignores, !ignores)));
            assert!(driven.core.sight_due.is_none(), "read once");
        }
    }

    /// The time of the window `id` to be read again came (`window.sight_settle_ms`).
    fn settled(driven: &mut Driven, id: WindowId) {
        let slot = crate::window::index_of(id);
        let described = driven.core.table.described_mut(slot);
        let Some(due) = described.and_then(|window| window.sight.due.as_mut()) else {
            panic!("the window waits to be read again");
        };
        *due = Nanos(0);
        driven.core.sight_due = Some(Nanos(0));
    }

    /// Runs a pump with the reference realisation on a thread of its own, the main thread of the
    /// test: the thread, and the count of the passages the engine caused.
    fn running(
        client: &WindowClient,
        log: NativeLog,
        writer: Option<CountingWriter>,
        clock: MonotonicClock,
    ) -> (
        std::thread::JoinHandle<bool>,
        std::thread::ThreadId,
        Arc<std::sync::atomic::AtomicU64>,
    ) {
        let (ready_send, ready) = std::sync::mpsc::channel();
        let loop_client = client.clone();
        let main = std::thread::spawn(move || {
            let (backend, _events, passages) = ReferenceBackend::new(log, vec![display()]);
            let Ok(mut pump) = WindowPump::new(
                None,
                Box::new(backend),
                PumpProducers::none(),
                &loop_client,
                PumpOutlets::default(),
                &settings(),
                clock,
            ) else {
                panic!("the pump is made");
            };
            if let Some(writer) = writer {
                pump.write_turns_with(writer);
            }
            let _told = ready_send.send((std::thread::current().id(), passages));
            pump.run(&CountingEnd::default()).is_ok()
        });
        let Ok((id, passages)) = ready.recv() else {
            panic!("the loop starts");
        };
        (main, id, passages)
    }

    #[test]
    fn window_native_destroyed_on_main_thread() {
        // The destruction a client asks from another thread is made on the thread of the loop.
        let log = NativeLog::default();
        let client = client();
        let (main, main_id, _passages) =
            running(&client, log.clone(), None, MonotonicClock::start());
        let id = asked(&client, "a window is asked");
        assert!(until_within(TEST_WAIT_LIMIT, LOOK_PAUSE, &mut || {
            client.window(id).is_ok_and(|view| view.created)
        }));
        assert!(client.request_destroy(id).is_ok());
        assert!(until_within(TEST_WAIT_LIMIT, LOOK_PAUSE, &mut || client
            .window(id)
            .is_err()));
        super::ask_leave(&client);
        assert!(main.join().unwrap_or(false));
        let ops = log.ops();
        assert!(matches!(ops.last(), Some((NativeOp::Destroyed(_), thread)) if *thread == main_id));
    }

    #[test]
    fn a_leave_asked_before_the_loop_starts_makes_it_leave_at_once() {
        let client = client();
        super::ask_leave(&client);
        let (backend, _events, passages) = ReferenceBackend::new(NativeLog::default(), Vec::new());
        let Ok(pump) = WindowPump::new(
            None,
            Box::new(backend),
            PumpProducers::none(),
            &client,
            PumpOutlets::default(),
            &settings(),
            MonotonicClock::start(),
        ) else {
            panic!("the pump is made");
        };
        assert!(pump.run(&CountingEnd::default()).is_ok());
        assert_eq!(passages.load(Ordering::Relaxed), 0);
    }

    /// The main thread of the test of the tasks, once it runs the loop.
    static LOOP_THREAD: std::sync::OnceLock<std::thread::ThreadId> = std::sync::OnceLock::new();

    /// The tasks of the test of the tasks that ran, and those that ran on the thread of the loop.
    static TASKS_RAN: AtomicU32 = AtomicU32::new(0);
    static TASKS_ON_LOOP: AtomicU32 = AtomicU32::new(0);

    /// A task of the engine: counts where it ran.
    fn counted(_ctx: &t3dd_tasks::TaskContext<'_>, _payload: t3dd_tasks::TaskPayload) {
        if LOOP_THREAD.get() == Some(&std::thread::current().id()) {
            TASKS_ON_LOOP.fetch_add(1, Ordering::SeqCst);
        }
        TASKS_RAN.fetch_add(1, Ordering::SeqCst);
    }

    static COUNTED: t3dd_tasks::TaskKind = t3dd_tasks::TaskKind {
        name: "test.window.counted",
        run: counted,
    };

    /// Fixed (structure): the tasks the test of the tasks posts while the loop runs.
    const POSTED_TASKS: u32 = 64;

    #[test]
    fn pump_runs_no_engine_task() -> Outcome {
        // The loop attaches its thread in the role `Main`, at its class, listed while it runs and
        // gone when it leaves; tasks posted while it runs all run, none on its thread.
        let scheduler = t3dd_tasks::test_support::test_scheduler(
            &t3dd_topology::CpuTopology::given_one_level(t3dd_topology::test_support::TEST_CORES)?,
        )?;
        let opener = scheduler.task_opener();
        let client = client();
        let loop_client = client.clone();
        let (ready_send, ready) = std::sync::mpsc::channel();
        let (read_send, read_on_loop) = std::sync::mpsc::channel();
        let main = std::thread::spawn(move || {
            let _first = LOOP_THREAD.set(std::thread::current().id());
            let attached = opener
                .attach_main(
                    t3dd_topology::ThreadClass::Prompt,
                    t3dd_tasks::CoreOccupancy::Sleeping,
                )
                .ok();
            let attached_now = attached.is_some();
            // The class read back on the thread itself, as the loop of the module reads it.
            let _told = read_send.send(crate::client::class_read(
                t3dd_topology::current_thread_class(),
            ));
            let (backend, _events, _passages) =
                ReferenceBackend::new(NativeLog::default(), Vec::new());
            let Ok(pump) = WindowPump::new(
                attached,
                Box::new(backend),
                PumpProducers::none(),
                &loop_client,
                PumpOutlets::default(),
                &settings(),
                MonotonicClock::start(),
            ) else {
                panic!("the pump is made");
            };
            let _told = ready_send.send(attached_now);
            pump.run(&CountingEnd::default()).is_ok()
        });
        assert!(ready.recv()?, "the main thread is attached");
        let is_main = |record: &t3dd_tasks::ThreadRecord| {
            record.kind == t3dd_tasks::ThreadKind::Attached(t3dd_tasks::AttachedRole::Main)
        };
        // Listed at the class posed, and the class read back said.
        let listed = scheduler.thread_list();
        let Some(record) = listed.iter().find(|record| is_main(record)) else {
            return Err("the main thread is listed".into());
        };
        // A class other than the one the role takes by default: the one posed is the one listed.
        assert_eq!(record.requested, t3dd_topology::ThreadClass::Prompt);
        // Elsewhere the system gives no class of a thread (`t3dd_topology::current_thread_class`):
        // the scheduler lists what it posed, and the loop, which asks the system alone, says none.
        let read_on_loop = read_on_loop.recv()?;
        if cfg!(any(target_vendor = "apple", target_os = "android")) {
            assert_eq!(crate::client::class_read(record.read_back), read_on_loop);
        } else {
            assert!(crate::client::class_read(record.read_back).is_some());
            assert_eq!(read_on_loop, None);
        }
        for at in 0..u64::from(POSTED_TASKS) {
            scheduler.spawn_fixed(
                &COUNTED,
                t3dd_tasks::TaskPayload([at, 0, 0, 0]),
                t3dd_tasks::Band::Frame,
            )?;
        }
        assert!(until_within(TEST_WAIT_LIMIT, LOOK_PAUSE, &mut || {
            TASKS_RAN.load(Ordering::SeqCst) == POSTED_TASKS
        }));
        assert_eq!(
            TASKS_ON_LOOP.load(Ordering::SeqCst),
            0,
            "no task on the loop"
        );
        super::ask_leave(&client);
        assert!(main.join().unwrap_or(false));
        assert!(!scheduler.thread_list().iter().any(is_main));
        scheduler.stop();
        Ok(())
    }

    #[test]
    fn a_close_asked_stops_the_engine_under_the_policy_stop() {
        let mut driven = Driven::new(1);
        let window = Driven::native(0);
        driven.event(&PlatformEvent::CloseRequested { window });
        assert_eq!(driven.end.asked.load(Ordering::Relaxed), 1);
        driven
            .client
            .shared
            .close_stops
            .store(false, Ordering::Relaxed);
        driven.event(&PlatformEvent::CloseRequested { window });
        assert_eq!(driven.end.asked.load(Ordering::Relaxed), 1);
        // The stop of the module closes every window through the loop, never waiting.
        driven.client.shared.ask_close_all();
        driven.turn();
        assert!(driven.client.window(driven.ids[0]).is_err());
    }

    /// The rights the project gives reach the system at once, by a loop at rest: a change wakes it, the
    /// same ones do not. Fault posed: the loop not woken → red.
    #[test]
    fn rights_that_change_wake_the_loop() {
        let mut driven = Driven::new(1);
        let shared = Arc::clone(&driven.client.shared);
        let mut rights = crate::settings::WindowBaseSettings::default().rights();
        rights.close = false;
        for wakes in [true, false] {
            driven.turn();
            shared.apply_rights(rights);
            assert_eq!(shared.wake_posted.load(Ordering::SeqCst), wakes);
        }
    }

    /// Where the system leaves the button that closes on a window the project refuses it to (Linux),
    /// that button does nothing; elsewhere the system took it away, and what it still asks is heard.
    /// Fault posed: the right not read → red.
    #[test]
    fn a_close_the_project_refuses_does_nothing_where_its_button_stays() {
        let mut driven = Driven::new(1);
        let window = Driven::native(0);
        let mut rights = crate::settings::WindowBaseSettings::default().rights();
        rights.close = false;
        let shared = Arc::clone(&driven.client.shared);
        shared.apply_rights(rights);
        shared.link.close_stays.store(true, Ordering::Release);
        driven.event(&PlatformEvent::CloseRequested { window });
        assert_eq!(driven.end.asked.load(Ordering::Relaxed), 0);
        shared.link.close_stays.store(false, Ordering::Release);
        driven.event(&PlatformEvent::CloseRequested { window });
        assert_eq!(driven.end.asked.load(Ordering::Relaxed), 1);
    }

    #[test]
    fn pump_wakes_at_the_turn_asked_and_waits_at_rest() {
        let client = client();
        let writer = CountingWriter::default();
        writer.remaining.store(3, Ordering::Relaxed);
        let came = Arc::clone(&writer.came);
        let clock = MonotonicClock::start();
        let (main, _main_id, passages) =
            running(&client, NativeLog::default(), Some(writer), clock);
        let id = asked(&client, "a window is asked");
        let first = clock.now().saturating_add(TURN_GAP);
        assert!(client.ask_turn_for_tests(id, first).is_ok());
        assert!(
            until_within(TEST_WAIT_LIMIT, LOOK_PAUSE, &mut || {
                came.locked().len() >= 4
            }),
            "four passages due"
        );
        let times = came.locked().clone();
        let mut asked_at = first;
        for at in &times {
            assert!(*at >= asked_at, "never before its time");
            assert!(
                at.0 - asked_at.0 <= TURN_LATE_LIMIT.0,
                "within the late limit"
            );
            asked_at = at.saturating_add(TURN_GAP);
        }
        // At rest: no time kept, no passage the engine causes; a return of the sleep the system
        // gives of itself is no passage.
        let at_rest = passages.load(Ordering::Relaxed);
        std::thread::sleep(Duration::from_nanos(TURN_GAP.0));
        assert_eq!(passages.load(Ordering::Relaxed), at_rest);
        assert_eq!(came.locked().len(), 4);
        super::ask_leave(&client);
        assert!(main.join().unwrap_or(false));
    }
}
