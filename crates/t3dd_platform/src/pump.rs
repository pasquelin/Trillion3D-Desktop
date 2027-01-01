//! The loop of the system's events, on the main thread
//! (`docs/specs/P2-fenetre-carte-graphique-et-affichage/011-affichage-a-l-ecran-et-latence/017-presentation-les-fils-qui-recoit-qui-presente.md`
//! §3.6, §3.7, §4; 16.17 (n) (3)): the code every realisation shares. It receives each event, dated
//! at its receipt, and writes it into the ring of the window or into the table; between two turns
//! it applies the requests of the other threads, reads the displays again when an event may have
//! changed them, and keeps the turns asked for the windows, the nearest in one field. It runs no
//! task of the engine: the main thread is attached in the role `Main` and its inbox stays empty.
//!
//! **Nothing at rest**: no request, no turn asked, no event, no wake of the loop; no clock read.
//!
//! **One loop per engine, the lives of the module after it** (`docs/specs/P2-fenetre-carte-graphique-et-affichage/011-affichage-a-l-ecran-et-latence/001-mires-sommaire-et-validation.md`): the
//! loop keeps the main thread for the life of the engine; a module switched off closes its
//! windows through it, and a module switched on again hands it the state of its new life (its
//! table, its ring, its settings) by the link of the loop, which it takes at its next turn.

use core::num::NonZeroUsize;
use core::sync::atomic::Ordering;
use std::sync::Arc;

use t3dd_base::{EngineError, HasErrorCode, MonotonicClock, NanoDuration, Nanos, PERMILLE};
use t3dd_input::{InputKind, ProducerRing, TouchPhase};
use t3dd_math::PAIR_PARTS;
use t3dd_module::{EngineEnd, FactOutbox, ModuleOpener, OfferLease, TopicEmitter};
use t3dd_settings::FactValue;
use t3dd_tasks::{AttachedThread, DedicatedClass, TaskError};

use crate::backend::{
    LoopWaker, NativeWindowId, NativeWindows, PlatformEvent, PumpHost, WheelUnit, WindowBackend,
    WindowError,
};
use crate::client::{
    LINES_AT_ONCE, PumpShared, Request, Sizes, WindowChange, WindowClient, WindowId, WindowMode,
    WindowPlace, WindowSpec, child_unavailable, header_conflict, life_ended, no_display,
    parent_gone, unknown_display,
};
use crate::cursor::CursorIcon;
use crate::display::{DisplayChanges, DisplayKeeper, DisplayKey};
use crate::event_line::{EventLine, EventWindows, WindowFrame};
use crate::facts;
use crate::header::{
    HeaderLine, HeaderMoment, HeaderPress, HeaderWindow, HeaderWindows, WindowHeader,
};
use crate::keepalive::WindowKeepAlive;
use crate::line::{LineWindows, ReleaseWait, SurfaceLine, SurfaceState, WindowNotice};
use crate::settings::{ClosePolicy, WindowModeKind};
use crate::translate::Translator;
use crate::window::{Described, SlotState, WindowTable, compact, flag, index_of};

/// What the header under the pointer holds of it: there is one pointer.
#[derive(Clone, Copy, Debug, Default)]
struct OverHeader {
    /// Where it was last said, and in which window.
    at_px: Option<(NativeWindowId, [f64; PAIR_PARTS])>,
    /// Whether that window moved or changed its size since: the pointer that rests is elsewhere in it,
    /// and the system does not say so.
    window_moved: bool,
    /// The window whose cursor its header holds, and which.
    cursor: Option<(NativeWindowId, CursorIcon)>,
    /// The window whose menu opens as the button comes up.
    menu_due: Option<NativeWindowId>,
    /// The window whose header took the press of the second button.
    second_taken: Option<NativeWindowId>,
    /// The window whose header took the press of the middle button.
    middle_taken: Option<NativeWindowId>,
    /// The finger whose touch a header took, and in which window.
    finger: Option<(NativeWindowId, u64)>,
    /// The window its header puts under the pointer, which waits for it before the drag.
    put_under: Option<NativeWindowId>,
}

impl OverHeader {
    /// The cursor the header of `window` holds.
    fn cursor_of(&self, window: NativeWindowId) -> Option<CursorIcon> {
        self.cursor
            .filter(|(of, _)| *of == window)
            .map(|(_, icon)| icon)
    }

    /// Takes note of `event`, when it moves or resizes the window under the pointer.
    fn note(&mut self, event: &PlatformEvent<'_>) {
        if let PlatformEvent::Resized { window, .. } | PlatformEvent::Moved { window, .. } = event {
            self.window_moved |= self.at_px.is_some_and(|(of, _)| of == *window);
        }
    }

    /// Nothing is held any more of `window`, which goes.
    fn forget(&mut self, window: NativeWindowId) {
        self.at_px = self.at_px.filter(|(of, _)| *of != window);
        self.cursor = self.cursor.filter(|(of, _)| *of != window);
        self.menu_due = self.menu_due.filter(|of| *of != window);
        self.second_taken = self.second_taken.filter(|of| *of != window);
        self.middle_taken = self.middle_taken.filter(|of| *of != window);
        self.finger = self.finger.filter(|(of, _)| *of != window);
        self.put_under = self.put_under.filter(|of| *of != window);
    }

    /// Where the pointer is in `window`; its corner when that was never said.
    fn at_in(&self, window: NativeWindowId) -> [f64; PAIR_PARTS] {
        self.at_px
            .filter(|(of, _)| *of == window)
            .map_or([0.0; PAIR_PARTS], |(_, at)| at)
    }
}

/// The values of the settings the loop is made with (§9).
#[derive(Clone, Copy, PartialEq, Debug)]
pub struct WindowSettings {
    /// `window.pump_class`: the class of the main thread.
    pub pump_class: DedicatedClass,
    /// `window.max`.
    pub max: NonZeroUsize,
    /// `window.request_capacity`.
    pub request_capacity: NonZeroUsize,
    /// `window.display.max`.
    pub display_max: NonZeroUsize,
    /// `window.title_max_bytes`.
    pub title_max_bytes: NonZeroUsize,
    /// `window.display.read_retries`.
    pub read_retries: u32,
    /// `window.close_policy`.
    pub close_policy: ClosePolicy,
    /// `window.initial_size_permille`.
    pub initial_size_permille: u16,
    /// `window.scroll.pixels_per_line`.
    pub pixels_per_line: f32,
    /// `window.notice_capacity`.
    pub notice_capacity: u32,
    /// `window.surface_release_warn_ms`.
    pub surface_release_warn_ms: u32,
    /// `window.display.poll_ms`.
    pub display_poll_ms: u32,
}

impl WindowSettings {
    /// The sizes of the state of a life.
    pub(crate) fn sizes(&self) -> Sizes {
        Sizes {
            windows: self.max,
            requests: self.request_capacity,
            displays: self.display_max,
            title_bytes: self.title_max_bytes,
        }
    }
}

/// The ring of the window the loop writes: the lease of the offer of the module `input`, held for
/// the life of the loop and given back as it drops, or, in the tests, a ring of their own.
enum RingHold {
    Lease(OfferLease),
    #[cfg(any(test, all(feature = "conformance", debug_assertions)))]
    Ring(Box<ProducerRing>),
}

/// The producers the loop writes: the ring of the window, when the module `input` gave one.
pub struct PumpProducers {
    window: Option<RingHold>,
}

impl PumpProducers {
    /// No ring: the events of the input are not written.
    pub fn none() -> Self {
        Self { window: None }
    }

    /// The lease of the ring of the window, offered by the module `input` (`window_ring`).
    pub fn of_lease(lease: OfferLease) -> Self {
        Self {
            window: Some(RingHold::Lease(lease)),
        }
    }

    /// A ring of the tests.
    #[cfg(any(test, all(feature = "conformance", debug_assertions)))]
    pub fn of_ring(ring: ProducerRing) -> Self {
        Self {
            window: Some(RingHold::Ring(Box::new(ring))),
        }
    }

    /// The ring: the value of the lease converted, a test of its type.
    fn ring(&mut self) -> Option<&mut ProducerRing> {
        match self.window.as_mut()? {
            RingHold::Lease(lease) => lease.value_mut().downcast_mut::<ProducerRing>(),
            #[cfg(any(test, all(feature = "conformance", debug_assertions)))]
            RingHold::Ring(ring) => Some(ring),
        }
    }
}

/// What the loop tells the rest of the engine through: the facts of the displays, and the events
/// of the windows. Each absent in a test that does not read it.
#[derive(Default)]
pub struct PumpOutlets {
    /// The outbox of the facts `display.*`.
    pub facts: Option<FactOutbox>,
    /// The emitters of the events of the windows, in the order of `facts::TOPICS`.
    pub topics: Vec<TopicEmitter>,
}

/// The state a life of the module hands the loop: its table and queue (`client`), its ring, what
/// it tells through, its settings, and the opener of the life, by which a loop not attached yet
/// attaches the main thread (none in the tests that drive a loop by hand).
pub(crate) struct LifeState {
    pub(crate) opener: Option<ModuleOpener>,
    pub(crate) client: WindowClient,
    pub(crate) producers: PumpProducers,
    pub(crate) outlets: PumpOutlets,
    pub(crate) settings: WindowSettings,
}

impl LifeState {
    /// Attaches the main thread, the thread of the caller, by the opener of the life, at the
    /// class of its settings, and notes the class posed: none where the life has ended
    /// (`task.owner_revoked`), where the scheduler stops (`task.stopping`: a stop, never a
    /// fault), or where the life has no opener.
    ///
    /// # Errors
    ///
    /// The refusal of the scheduler for another cause (`task.too_many_threads`…).
    pub(crate) fn attach_main_thread(&self) -> Result<Option<AttachedThread>, EngineError> {
        let Some(opener) = &self.opener else {
            return Ok(None);
        };
        match opener.attach_main_thread(
            self.settings.pump_class,
            t3dd_tasks::CoreOccupancy::Sleeping,
        ) {
            Ok(attached) => {
                self.client.shared.link.note_main_class(
                    self.settings.pump_class.class(),
                    t3dd_topology::current_thread_class(),
                );
                Ok(Some(attached))
            }
            Err(TaskError::OwnerRevoked | TaskError::Stopping) => Ok(None),
            Err(error) => Err(EngineError::new(error.code(), attach_refused())),
        }
    }
}

/// The refusal of the attachment of the main thread.
fn attach_refused() -> t3dd_base::ErrorMessage {
    t3dd_base::message!(
        "the loop of the windows could not attach the main thread to the scheduler; its code says why";
        hint = t3dd_base::joined_text!(
            "raise ",
            t3dd_tasks::TaskSettings::ATTACHED_PARTICIPANTS_MAX_NAME,
            ", or read the journal"
        )
    )
}

/// What the loop of the system that serves the module does: what wakes it, and what its system
/// does of a child window and of a window hidden. Read once of its realisation
/// ([`WindowBackend`]); kept by a program that runs that loop itself, for each engine it serves.
#[derive(Clone)]
pub struct LoopTraits {
    waker: Arc<dyn LoopWaker>,
    floats_children: bool,
    hides_windows: bool,
    takes_close_away: bool,
}

impl LoopTraits {
    /// Those of the loop of `backend`.
    pub fn of(backend: &dyn WindowBackend) -> Self {
        Self {
            waker: backend.waker(),
            floats_children: backend.floats_children(),
            hides_windows: backend.hides_windows(),
            takes_close_away: backend.takes_close_away(),
        }
    }

    /// What wakes that loop, from any thread.
    pub fn waker(&self) -> Arc<dyn LoopWaker> {
        Arc::clone(&self.waker)
    }
}

/// The loop given the main thread.
pub struct WindowPump {
    backend: Box<dyn WindowBackend>,
    core: PumpCore,
}

impl WindowPump {
    /// The loop on the main thread `attached`, run by `backend`, writing `producers`, sharing its
    /// table with `client`, telling through `outlets`, at `settings`: made on the main thread, the
    /// realisation's own loop made already (winit needs that thread).
    ///
    /// The settings applied to the board of `client` here; the module applies those of each of
    /// its lives as it prepares it.
    ///
    /// # Errors
    ///
    /// None today: a realisation that cannot run refuses in its own constructor.
    #[cfg(any(test, all(feature = "conformance", debug_assertions)))]
    pub fn new(
        attached: Option<AttachedThread>,
        backend: Box<dyn WindowBackend>,
        producers: PumpProducers,
        client: &WindowClient,
        outlets: PumpOutlets,
        settings: &WindowSettings,
        clock: MonotonicClock,
    ) -> Result<WindowPump, WindowError> {
        apply_settings(&client.shared, settings);
        Ok(Self::of_life(
            attached,
            backend,
            LifeState {
                opener: None,
                client: client.clone(),
                producers,
                outlets,
                settings: *settings,
            },
            clock,
        ))
    }

    /// The loop of the life `life`, whose settings its preparation applied already.
    pub(crate) fn of_life(
        attached: Option<AttachedThread>,
        backend: Box<dyn WindowBackend>,
        life: LifeState,
        clock: MonotonicClock,
    ) -> Self {
        Self {
            backend,
            core: PumpCore::attached_by(attached, life, clock),
        }
    }

    /// Puts the writer of the tests in place of the line of the hook of the main thread (16.17
    /// (n) (3)): behind the option of the tests only.
    #[cfg(any(test, all(feature = "conformance", debug_assertions)))]
    pub fn write_turns_with(&mut self, writer: crate::conformance::CountingWriter) {
        self.core.turn_writer = Some(Box::new(writer));
    }

    /// Runs the loop until the engine asks it to leave, or the system ends it; `end` stops the
    /// engine from the loop (a window closed under `window.close_policy = stop`). Returns when the
    /// loop leaves; never on iOS, whose callback of exit closes the windows and waits
    /// for the stop of the engine. A request to leave received before the loop starts makes it
    /// leave as it starts. A loop that leaves on a fault says so on its link: every client refuses
    /// then (`window.loop_failed`).
    ///
    /// # Errors
    ///
    /// What made the loop leave on a fault: its realisation, or the main thread refused by the
    /// life that would have attached it.
    pub fn run(self, end: &dyn EngineEnd) -> Result<(), WindowError> {
        let Self { backend, mut core } = self;
        if !core.begins_on(&LoopTraits::of(&*backend)) {
            return Ok(());
        }
        let mut host = RunningHost {
            core: &mut core,
            end,
        };
        let ran = backend.run(&mut host);
        core.left(ran)
    }
}

/// The writer of the tests in place of the line of the hook of the main thread (16.17 (n) (3)):
/// called at (b) of the order of a passage for each window marked due; it counts those passages
/// itself, and gives the next time to ask, as a hook would.
#[cfg(any(test, all(feature = "conformance", debug_assertions)))]
pub(crate) trait TurnWriter {
    /// The turn of `window` came at `now`: the next time to ask for it, or none.
    fn served(&mut self, window: WindowId, now: Nanos) -> Option<Nanos>;
}

/// The state of the loop, on the main thread.
pub(crate) struct PumpCore {
    /// The attachment of the main thread, the loop's across its lives: none until a life that
    /// lives attaches it (`docs/specs/P2-fenetre-carte-graphique-et-affichage/011-affichage-a-l-ecran-et-latence/001-mires-sommaire-et-validation.md`).
    attached: Option<AttachedThread>,
    /// The refusal of the attachment by a next life, for another cause than its end: the loop
    /// leaves on it.
    fault: Option<WindowError>,
    pub(crate) shared: Arc<PumpShared>,
    pub(crate) table: WindowTable,
    displays: DisplayKeeper,
    clock: MonotonicClock,
    producers: PumpProducers,
    translator: Translator,
    outlets: PumpOutlets,
    /// Whether an event may have changed the displays since they were last read.
    displays_dirty: bool,
    /// Whether the devices of the window are attached on the ring of this life.
    started: bool,
    /// Whether this life ended (its windows closed, its ring given back): it starts no more.
    ended: bool,
    /// The lines of the main thread registered (`SurfaceLine`), kept from one life to the next;
    /// reserved at `LINES_HELD` places.
    lines: Vec<Box<dyn SurfaceLine>>,
    /// The line that serves the headers the interface draws, kept from one life to the next; none,
    /// and a window costs a test.
    header: Option<Box<dyn HeaderLine>>,
    /// What the header under the pointer holds of it.
    over_header: OverHeader,
    /// Whether the close of a window asked the engine to stop.
    stop_asked: bool,
    /// The line of the events, kept from one life to the next; none, and an event costs a test.
    events: Option<Box<dyn EventLine>>,
    /// The parent of the window of each slot, when it is a child: closed after it. One place per
    /// slot, reserved with the table.
    parents: Vec<Option<WindowId>>,
    /// Whether the system took back the surface of the window of each slot and has not given it
    /// back: the loop's own word, which no state a line writes ever clears. One place per slot,
    /// reserved with the table.
    taken_back: Vec<bool>,
    /// Whether the system holds the surfaces back (`Suspended` without `Resumed` since): a window
    /// created meanwhile has its surface taken back from its creation, as those open then.
    suspended: bool,
    /// Since when the window of each slot is « closing »: its surface asked back and not gone yet;
    /// destroyed at the batch where every line says no surface holds it; `None` while it does not
    /// close so. One place per slot, reserved with the table.
    closing: Vec<Option<Nanos>>,
    /// The windows « closing » now: the slots of `closing` set.
    closings: usize,
    /// The soonest moment the sight of a window is read again of the system (`Described::sight`).
    pub(crate) sight_due: Option<Nanos>,
    #[cfg(any(test, all(feature = "conformance", debug_assertions)))]
    pub(crate) turn_writer: Option<Box<dyn TurnWriter>>,
    #[cfg(any(test, all(feature = "conformance", debug_assertions)))]
    due: Vec<WindowId>,
}

impl PumpCore {
    /// The loop of the life `life`, on the clock of the engine `clock`. Its settings are on its
    /// board already: applied by its preparation, then by their changes, never brought back
    /// here.
    pub(crate) fn new(life: LifeState, clock: MonotonicClock) -> Self {
        let LifeState {
            opener: _,
            client,
            producers,
            outlets,
            settings,
        } = life;
        let shared = client.shared;
        Self {
            table: WindowTable::new(settings.max),
            displays: DisplayKeeper::new(settings.display_max),
            clock,
            producers,
            translator: Translator::none(),
            outlets,
            displays_dirty: true,
            started: false,
            ended: false,
            attached: None,
            fault: None,
            lines: Vec::with_capacity(LINES_HELD),
            header: None,
            over_header: OverHeader::default(),
            stop_asked: false,
            events: None,
            parents: vec![None; settings.max.get()],
            taken_back: vec![false; settings.max.get()],
            suspended: false,
            closing: vec![None; settings.max.get()],
            closings: 0,
            sight_due: None,
            #[cfg(any(test, all(feature = "conformance", debug_assertions)))]
            turn_writer: None,
            #[cfg(any(test, all(feature = "conformance", debug_assertions)))]
            due: Vec::with_capacity(settings.max.get()),
            shared,
        }
    }

    /// The loop of the life `life`, on the main thread `attached`.
    pub(crate) fn attached_by(
        attached: Option<AttachedThread>,
        life: LifeState,
        clock: MonotonicClock,
    ) -> Self {
        let mut core = Self::new(life, clock);
        core.attached = attached;
        core
    }

    /// Links this state to the loop of the system that is `traits`, about to serve it; false when
    /// the loop was asked to leave before it served anything.
    pub(crate) fn begins_on(&self, traits: &LoopTraits) -> bool {
        let link = &self.shared.link;
        link.no_floating
            .store(!traits.floats_children, Ordering::Release);
        link.no_hiding
            .store(!traits.hides_windows, Ordering::Release);
        link.close_stays
            .store(!traits.takes_close_away, Ordering::Release);
        // The waker set, a fence, then the request to leave read: one of the two sides sees the
        // other (`LoopLink::ask_leave` stores, fences, then reads the waker).
        let _set = link.waker.set(Arc::clone(&traits.waker));
        core::sync::atomic::fence(Ordering::SeqCst);
        !link.leave.load(Ordering::SeqCst)
    }

    /// The end of the service, the loop of the system having ended on `ran`: the devices detached,
    /// the main thread given back, every life left in the link dropped; the fault of the loop, or
    /// of an attachment a next life was refused, said to every client.
    pub(crate) fn left(mut self, ran: Result<(), WindowError>) -> Result<(), WindowError> {
        self.finish();
        drop(self.attached.take());
        let link = Arc::clone(&self.shared.link);
        link.leave_for_good();
        let ran = match self.fault.take() {
            Some(fault) => ran.and(Err(fault)),
            None => ran,
        };
        if ran.is_err() {
            link.failed.store(true, Ordering::Release);
        }
        ran
    }

    /// The nearest turn a window, a window that closes, the header or the line of the events asks.
    pub(crate) fn next_turn_due(&self) -> Option<Nanos> {
        let header = self.header.as_ref().and_then(|line| line.due());
        let events = self.events.as_ref().and_then(|line| line.due());
        [
            self.table.nearest(),
            self.closing_due(),
            self.sight_due,
            header,
            events,
        ]
        .into_iter()
        .flatten()
        .min()
    }

    /// The clock of the engine, read now.
    pub(crate) fn now(&self) -> Nanos {
        self.clock.now()
    }

    /// What asks windows of the life served.
    pub(crate) fn client(&self) -> WindowClient {
        WindowClient {
            shared: Arc::clone(&self.shared),
        }
    }

    /// Whether the loop is asked to leave.
    pub(crate) fn leave_asked(&self) -> bool {
        self.shared.link.leave.load(Ordering::Acquire)
    }

    /// Closes every window, then detaches the devices: what the loop does before it leaves.
    pub(crate) fn close_and_finish(&mut self, out: &mut dyn NativeWindows) {
        self.close_all(out);
        self.finish();
    }

    /// The first passage of a life: the devices of the window attached on its ring.
    fn start(&mut self) {
        if self.started {
            return;
        }
        self.started = true;
        let now = self.clock.now();
        self.translator = Translator::attach(self.producers.ring(), now);
    }

    /// The end of the loop, or of a life: the devices of the window detached from its ring.
    fn finish(&mut self) {
        if !self.started {
            return;
        }
        self.started = false;
        let now = self.clock.now();
        self.translator.detach(self.producers.ring(), now);
        self.translator = Translator::none();
    }

    /// The end of the loop, for the tests that drive it by hand.
    #[cfg(test)]
    pub(crate) fn finish_for_tests(&mut self) {
        self.finish();
    }

    /// Takes the state of a next life of the module, handed by the link, when one waits: the
    /// windows of the life before closed (its stop asked it already; a window left is closed
    /// here), its devices detached and its ring given back, then the new table, queue, ring and
    /// settings. One pop of an empty queue when none waits.
    fn take_next_life(&mut self, out: &mut dyn NativeWindows) {
        let Some(next) = self.shared.link.next.pop() else {
            return;
        };
        self.close_all(out);
        self.finish();
        // The attachment is the loop's, kept across its lives; a loop whose first life ended
        // before it ran attaches by the first life it is handed that lives.
        let mut attached = self.attached.take();
        let mut fault = self.fault.take();
        if attached.is_none() && fault.is_none() {
            match next.attach_main_thread() {
                Ok(by_life) => attached = by_life,
                Err(refused) => {
                    fault = Some(WindowError(refused));
                    // Said at once, never at the return of the loop of the system, which never
                    // comes on iOS: every client refuses from now on.
                    self.shared.link.failed.store(true, Ordering::Release);
                    self.shared.link.ask_leave();
                }
            }
        }
        // The state of a life replaced; that of the loop (its writer of turns) kept.
        #[cfg(any(test, all(feature = "conformance", debug_assertions)))]
        let writer = self.turn_writer.take();
        let lines = core::mem::take(&mut self.lines);
        let header = self.header.take();
        let events = self.events.take();
        *self = Self::new(*next, self.clock);
        self.lines = lines;
        self.header = header;
        self.events = events;
        self.attached = attached;
        #[cfg(any(test, all(feature = "conformance", debug_assertions)))]
        {
            self.turn_writer = writer;
        }
        // A life the loop could not attach by serves nothing: ended at once, its ring given back
        // unattached, its requests never served (`requests` reads no more), so that no window
        // of it is ever made.
        if fault.is_some() {
            self.producers = PumpProducers::none();
            self.ended = true;
        }
        self.fault = fault;
        // The waker of the loop is the link's, which the new life shares: nothing to set.
    }

    /// Emits the event `topic` of the window `id`.
    fn tell(&self, topic: facts::Topic, id: WindowId, second: u64) {
        tell(&self.outlets, topic, id, second);
    }

    /// Takes the lines registered since the last batch, within the places reserved; a line past
    /// them waits in the link for the next batch. Each line taken is first told the state of the
    /// windows open, as a line there from the start was: `Created` for each, then
    /// `SurfaceRevoked` for one whose surface the system holds back; never a window « closing ».
    /// Its module may have read a window still asked just before the loop opened it and told the
    /// lines it had, which this one was not yet among. A window told twice is one the line knows
    /// already. Off the steady state: once per line, one look per slot.
    fn take_lines(&mut self) {
        while self.lines.len() < self.lines.capacity()
            && let Some(mut line) = self.shared.link.lines.pop()
        {
            let mut view = LineView {
                table: &mut self.table,
                shared: &self.shared,
                outlets: &self.outlets,
                out: None,
            };
            for slot in 0..view.table.len() {
                let Some((_, id)) = view.table.open_at(slot) else {
                    continue;
                };
                if self.closing.get(slot).copied().flatten().is_some() {
                    continue;
                }
                line.notice(WindowNotice::Created { id }, &mut view);
                if self.taken_back.get(slot).copied().unwrap_or(false) {
                    line.notice(WindowNotice::SurfaceRevoked { id }, &mut view);
                }
            }
            self.lines.push(line);
        }
    }

    /// Calls `call` for each line, the loop's state lent through a view; the lines that ended
    /// are let go after. Nothing allocated.
    fn with_lines(
        &mut self,
        out: Option<&mut (dyn NativeWindows + '_)>,
        call: impl FnMut(&mut dyn SurfaceLine, &mut dyn LineWindows),
    ) {
        let mut view = LineView {
            table: &mut self.table,
            shared: &self.shared,
            outlets: &self.outlets,
            out,
        };
        each_line(&mut self.lines, &mut view, call);
    }

    /// Gives `notice` to each line.
    fn notify_lines(&mut self, notice: WindowNotice) {
        self.with_lines(None, |line, view| line.notice(notice, view));
    }

    /// Tells the facts and the lines whether the window `id` is hidden from sight now.
    fn tell_hidden(&mut self, id: WindowId, hidden: bool) {
        self.sight().tell(id, hidden);
    }

    /// The sight of the windows of the loop.
    fn sight(&mut self) -> Sight<'_> {
        Sight {
            table: &mut self.table,
            shared: &self.shared,
            outlets: &self.outlets,
            lines: &mut self.lines,
        }
    }

    /// Calls `call` for the line of the events, when there is one, the loop's state lent through a
    /// view. Nothing allocated: the line taken out and put back.
    fn with_events(
        &mut self,
        out: Option<&mut (dyn NativeWindows + '_)>,
        call: impl FnOnce(&mut dyn EventLine, &mut dyn EventWindows),
    ) {
        let Some(mut line) = self.events.take() else {
            return;
        };
        let mut view = LineView {
            table: &mut self.table,
            shared: &self.shared,
            outlets: &self.outlets,
            out,
        };
        call(line.as_mut(), &mut view);
        self.events = Some(line);
    }

    /// Takes the line of the events registered since the last batch, if one, the windows open told
    /// to it, never one « closing »; then serves the line there is, let go once it ended.
    fn serve_events(&mut self, out: &mut dyn NativeWindows) {
        if let Some(maker) = self.shared.link.event_makers.pop() {
            self.events = Some(maker());
            for slot in 0..self.table.len() {
                if let Some((_, id)) = self.table.open_at(slot)
                    && self.closing.get(slot).copied().flatten().is_none()
                {
                    self.with_events(Some(&mut *out), |line, view| line.opened(id, view));
                }
            }
        }
        if self.events.is_none() {
            return;
        }
        let now = self.clock.now();
        self.with_events(Some(out), |line, view| line.serve(view, now));
        if self.events.as_ref().is_some_and(|line| line.ended()) {
            self.events = None;
        }
    }

    /// Hands `event` to the line of the events, when there is one: the table holds it already. The
    /// place of a pointer locked is nowhere: never told.
    fn hand_event(&mut self, event: &PlatformEvent<'_>, at: Nanos) {
        if self.events.is_none() {
            return;
        }
        let found = event.window().and_then(|native| self.table.find(native));
        if let (PlatformEvent::PointerMoved { .. }, Some((slot, _))) = (event, found)
            && self.table.holds_pointer(slot)
        {
            return;
        }
        let window = found.map(|(_, id)| id);
        self.with_events(None, |line, view| line.event(window, event, at, view));
    }

    /// The window `native` when its header is the interface's and a line serves it: its handle, the
    /// line, and the window lent to it. Without a line, one test.
    fn header_of<'a>(
        &'a mut self,
        out: &'a mut (dyn NativeWindows + '_),
        native: NativeWindowId,
    ) -> Option<(
        WindowId,
        &'a mut (dyn HeaderLine + 'static),
        &'a dyn HeaderWindow,
    )> {
        let line = self.header.as_deref_mut()?;
        let (slot, id) = self.table.find(native)?;
        if self.table.described(slot)?.flags & flag::OWN_HEADER == 0 {
            return None;
        }
        Some((id, line, out.header_window(native)?))
    }

    /// The moment `moment` of the window `native`, told to the line of the headers when it serves
    /// that window.
    fn header_moment(
        &mut self,
        out: &mut dyn NativeWindows,
        native: NativeWindowId,
        moment: HeaderMoment,
    ) {
        let clock = self.clock;
        let Some((id, line, window)) = self.header_of(out, native) else {
            return;
        };
        line.moment(id, moment, window, clock.now());
        // An edge may have gone from under a pointer that rests.
        let cursor = line.cursor(id);
        self.follow_header_cursor(out, native, cursor);
        if moment == HeaderMoment::Opened
            && let Some((slot, _)) = self.table.find(native)
            && let Some(position_px) = self.table.described(slot).map(|window| window.position_px)
        {
            self.with_header(|line| line.placed(id, position_px));
        }
    }

    /// The pointer of the window `native`, told to the line of the headers when it serves that
    /// window. Nothing allocated.
    fn header_pointer(
        &mut self,
        out: &mut dyn NativeWindows,
        native: NativeWindowId,
        at_px: Option<[f64; PAIR_PARTS]>,
    ) {
        let Some((id, line, window)) = self.header_of(out, native) else {
            return;
        };
        let asked = line.pointer(id, at_px, window);
        let cursor = line.cursor(id);
        self.over_header.at_px = at_px.map(|at| (native, at));
        self.over_header.window_moved = false;
        self.follow_header_cursor(out, native, cursor);
        self.header_does(out, (native, id), asked, false);
    }

    /// Tells the header of the window `native` where the pointer is now, when that window moved under
    /// it since it was last said: a button used then would act on what was there before.
    fn find_pointer(&mut self, out: &mut dyn NativeWindows, native: NativeWindowId) {
        let Some((of, said)) = self.over_header.at_px else {
            return;
        };
        // A finger says its own place, each time: the window goes with it.
        if of != native || !self.over_header.window_moved || self.over_header.finger.is_some() {
            return;
        }
        let now = out
            .header_window(native)
            .and_then(|window| window.pointer_px());
        self.header_pointer(out, native, Some(now.unwrap_or(said)));
    }

    /// Gives the window `native` the cursor its header wants, `wanted`, or the one the interface
    /// asked once the header wants none; nothing asked of the system while it is the same.
    fn follow_header_cursor(
        &mut self,
        out: &mut dyn NativeWindows,
        native: NativeWindowId,
        wanted: Option<CursorIcon>,
    ) {
        if self.over_header.cursor_of(native) == wanted {
            return;
        }
        let asked = self
            .table
            .find(native)
            .and_then(|(slot, _)| self.table.described(slot))
            .map_or(CursorIcon::Default, |window| window.cursor_icon);
        // Refused, the cursor stays as it was: asked again at the next move.
        if out.header_cursor(native, wanted, asked).is_ok() {
            self.over_header.cursor = wanted.map(|icon| (native, icon));
        }
    }

    /// What `ask` says a button asks of the header of the window `native`, then done
    /// ([`Self::header_does`]).
    fn header_asked(
        &mut self,
        out: &mut dyn NativeWindows,
        native: NativeWindowId,
        ask: impl FnOnce(&mut dyn HeaderLine, WindowId, &dyn HeaderWindow) -> HeaderPress,
    ) -> HeaderPress {
        // A pointer held in place is nowhere over the header: its presses are the game's.
        let found = self.table.find(native);
        if found.is_some_and(|(slot, _)| self.table.holds_pointer(slot)) {
            return HeaderPress::Passed;
        }
        self.find_pointer(out, native);
        let Some((id, line, window)) = self.header_of(out, native) else {
            return HeaderPress::Passed;
        };
        let asked = ask(line, id, window);
        // Read for the one that needs it: under X11 each read waits for the server.
        let maximized = asked == HeaderPress::ToggleMaximized && window.maximized();
        self.header_does(out, (native, id), asked, maximized);
        asked
    }

    /// Does what the header of a window asks; a refusal of the system told to the line, the press
    /// staying the header's. A close is left to the caller, which holds the end of the engine.
    fn header_does(
        &mut self,
        out: &mut dyn NativeWindows,
        (native, id): (NativeWindowId, WindowId),
        asked: HeaderPress,
        maximized: bool,
    ) {
        let done = match asked {
            HeaderPress::Passed | HeaderPress::Taken | HeaderPress::Close => return,
            HeaderPress::Drag => out.drag(native),
            HeaderPress::DragFrom(place_px) => {
                // Refused, as where the system hides the places, the window is dragged from where it is.
                let _refused = out.change(native, &WindowChange::Position(place_px));
                out.drag(native)
            }
            HeaderPress::MoveTo(place_px) => {
                // Under a finger, the next move says the place again.
                if self.over_header.finger.is_none() {
                    self.over_header.put_under = Some(native);
                }
                out.change(native, &WindowChange::Position(place_px))
            }
            HeaderPress::Resize(edge) => out.drag_edge(native, edge),
            HeaderPress::Lower => out.lower(native),
            HeaderPress::WindowMenu if out.window_menu_on_release() => {
                self.over_header.menu_due = Some(native);
                return;
            }
            HeaderPress::WindowMenu => out.window_menu(native, self.over_header.at_in(native)),
            HeaderPress::ToggleMaximized => {
                self.change(id, &[WindowChange::Maximized(!maximized)], out);
                return;
            }
            HeaderPress::Minimize => {
                self.change(id, &[WindowChange::Minimized(true)], out);
                return;
            }
            HeaderPress::LeaveFullScreen => {
                self.change(id, &[WindowChange::Mode(WindowMode::Windowed)], out);
                return;
            }
        };
        self.tell_refused(id, asked, done);
    }

    /// Tells the line of the headers a refusal of what the header of `id` asked.
    fn tell_refused(&mut self, id: WindowId, asked: HeaderPress, done: Result<(), WindowError>) {
        if let Err(refusal) = done {
            self.with_header(|line| line.refused(id, asked, &refusal));
        }
    }

    /// Opens the menu of the window `native` that waited for its button to come up.
    fn open_menu_due(&mut self, out: &mut dyn NativeWindows, native: NativeWindowId) {
        if self.over_header.menu_due.take() != Some(native) {
            return;
        }
        if let Some((_, id)) = self.table.find(native) {
            let done = out.window_menu(native, self.over_header.at_in(native));
            self.tell_refused(id, HeaderPress::WindowMenu, done);
        }
    }

    /// The press of the main button in the window `native`: what its header asks of it.
    fn header_pressed(
        &mut self,
        out: &mut dyn NativeWindows,
        native: NativeWindowId,
    ) -> HeaderPress {
        self.header_asked(out, native, |line, id, window| line.pressed(id, window))
    }

    /// The main button came up in the window `native`, whose header took its press.
    fn header_released(
        &mut self,
        out: &mut dyn NativeWindows,
        native: NativeWindowId,
    ) -> HeaderPress {
        self.open_menu_due(out, native);
        self.header_asked(out, native, |line, id, window| line.released(id, window))
    }

    /// The second button went down in the window `native`, or came up: whether its header has it.
    fn header_second(
        &mut self,
        out: &mut dyn NativeWindows,
        native: NativeWindowId,
        down: bool,
    ) -> bool {
        if !down {
            self.open_menu_due(out, native);
            return self.over_header.second_taken.take() == Some(native);
        }
        let asked = self.header_asked(out, native, |line, id, window| {
            line.second_pressed(id, window)
        });
        let taken = asked != HeaderPress::Passed;
        self.over_header.second_taken = taken.then_some(native);
        taken
    }

    /// The middle button went down in the window `native`, or came up: whether its header has it.
    fn header_middle(
        &mut self,
        out: &mut dyn NativeWindows,
        native: NativeWindowId,
        down: bool,
    ) -> bool {
        if !down {
            self.open_menu_due(out, native);
            return self.over_header.middle_taken.take() == Some(native);
        }
        let asked = self.header_asked(out, native, |line, id, window| {
            line.middle_pressed(id, window)
        });
        let taken = asked != HeaderPress::Passed;
        self.over_header.middle_taken = taken.then_some(native);
        taken
    }

    /// A touch of the window `native` by `finger`, at `at_px`: whether its header has it, and what it
    /// asks as the touch ends. The first finger the header takes is the only one it hears until it goes.
    fn header_touch(
        &mut self,
        out: &mut dyn NativeWindows,
        native: NativeWindowId,
        finger: u64,
        phase: TouchPhase,
        at_px: [f64; PAIR_PARTS],
    ) -> (bool, HeaderPress) {
        const NOT_OURS: (bool, HeaderPress) = (false, HeaderPress::Passed);
        const HELD: (bool, HeaderPress) = (true, HeaderPress::Taken);
        let held = self.over_header.finger == Some((native, finger));
        match phase {
            TouchPhase::Start => {
                if self.over_header.finger.is_some() || self.header_of(out, native).is_none() {
                    return NOT_OURS;
                }
                let found = self.table.find(native);
                self.over_header.finger = Some((native, finger));
                if let Some((_, id)) = found {
                    self.with_header(|line| line.by_finger(id, true));
                }
                self.header_pointer(out, native, Some(at_px));
                let asked = self.header_pressed(out, native);
                if asked == HeaderPress::Passed {
                    self.finger_gone(out, native);
                    return NOT_OURS;
                }
                (true, asked)
            }
            _ if !held => NOT_OURS,
            TouchPhase::Move => {
                self.header_pointer(out, native, Some(at_px));
                HELD
            }
            TouchPhase::End | TouchPhase::Cancel => {
                // One the system takes back presses nothing: its release is out of every button.
                let at_px = (phase == TouchPhase::End).then_some(at_px);
                self.header_pointer(out, native, at_px);
                let asked = self.header_released(out, native);
                self.finger_gone(out, native);
                (true, asked)
            }
        }
    }

    /// No finger is over the header of the window `native` any more: nothing is under the pointer.
    fn finger_gone(&mut self, out: &mut dyn NativeWindows, native: NativeWindowId) {
        self.header_pointer(out, native, None);
        self.over_header.finger = None;
        if let Some((_, id)) = self.table.find(native) {
            self.with_header(|line| line.by_finger(id, false));
        }
    }

    /// Takes the line of the headers registered since the last batch, if one: the one before
    /// served once more, so that it gives back what it holds, then let go; the windows open whose
    /// header is the interface's told to the new one.
    fn take_header_line(&mut self, out: &mut dyn NativeWindows) {
        let Some(maker) = self.shared.link.header_makers.pop() else {
            return;
        };
        self.serve_header(out);
        let line = maker();
        if line.draws_buttons() {
            self.frame_own_windows(out, false);
        }
        self.header = Some(line);
        for slot in 0..self.table.len() {
            if let Some((native, id)) = self.table.open_at(slot) {
                self.with_header(|line| line.opened(id));
                self.header_moment(out, native, HeaderMoment::Opened);
            }
        }
    }

    /// Calls `call` for the line of the headers, when there is one.
    fn with_header(&mut self, call: impl FnOnce(&mut dyn HeaderLine)) {
        if let Some(line) = self.header.as_deref_mut() {
            call(line);
        }
    }

    /// The line of the headers served, then let go once it ended. A window its header put under the
    /// pointer, and that moved since, first says its pointer again: nothing tells one that rests.
    fn serve_header(&mut self, out: &mut dyn NativeWindows) {
        if let Some(native) = self.over_header.put_under
            && self.over_header.window_moved
        {
            self.over_header.put_under = None;
            self.find_pointer(out, native);
        }
        let Some(line) = self.header.as_mut() else {
            return;
        };
        let now = self.clock.now();
        line.serve(
            &mut HeaderView {
                table: &mut self.table,
                shared: &self.shared,
                outlets: &self.outlets,
                lines: &mut self.lines,
                out,
                producers: &mut self.producers,
                translator: &mut self.translator,
                now,
            },
            now,
        );
        if !line.ended() {
            return;
        }
        let drew = line.draws_buttons();
        self.header = None;
        // The cursor of an edge goes back to the one the interface asked.
        if let Some((native, _)) = self.over_header.cursor {
            self.follow_header_cursor(out, native, None);
        }
        self.over_header = OverHeader::default();
        // The engine that ends closes these windows next: no frame shown for that instant.
        if drew && !self.stop_asked {
            self.frame_own_windows(out, true);
        }
    }

    /// Gives the frame of the system to the windows whose header is the interface's, or takes it off:
    /// with no line to answer their buttons, the person could neither move nor close them.
    fn frame_own_windows(&self, out: &mut dyn NativeWindows, framed: bool) {
        for slot in 0..self.table.len() {
            let own = self
                .table
                .described(slot)
                .is_some_and(|window| window.flags & flag::OWN_HEADER != 0);
            if own && let Some((native, _)) = self.table.open_at(slot) {
                // Refused, the window stays as it is: nothing else to ask.
                let _refused = out.header_frame(native, framed);
            }
        }
    }

    /// The description of the window `native` changed by `change`, written for the commands, and
    /// the slot and the handle of the window.
    fn describe(
        &mut self,
        native: NativeWindowId,
        change: impl FnOnce(&mut Described),
    ) -> Option<(usize, WindowId)> {
        let (slot, id) = self.table.find(native)?;
        let described = self.table.described_mut(slot)?;
        change(described);
        self.shared.board.describe(slot, described, None);
        Some((slot, id))
    }

    /// An event of the system: written into its ring or applied to the table, then handed to the
    /// line of the events.
    fn event(&mut self, event: &PlatformEvent<'_>, at: Nanos, end: &dyn EngineEnd) {
        if !self.ended {
            self.start();
        }
        self.apply(event, at, end);
        self.over_header.note(event);
        if let Some(line) = self.header.as_deref_mut() {
            let window = event.window().and_then(|native| self.table.find(native));
            line.event(window.map(|(_, id)| id), event);
        }
        self.hand_event(event, at);
    }

    /// Writes `event` into its ring, or applies it to the table of the windows.
    fn apply(&mut self, event: &PlatformEvent<'_>, at: Nanos, end: &dyn EngineEnd) {
        match *event {
            PlatformEvent::Key {
                window,
                code,
                logical: _,
                down,
                repeat,
                synthetic,
            } => {
                // A key without a place has no code to be written under.
                if let Some(code) = code {
                    let window = self.compact_of(window);
                    self.translator.key(
                        self.producers.ring(),
                        window,
                        code,
                        down,
                        repeat,
                        synthetic,
                        at,
                    );
                }
                if synthetic {
                    self.shared
                        .counts
                        .synthetic_keys
                        .fetch_add(1, Ordering::Relaxed);
                }
            }
            PlatformEvent::MouseButton {
                window,
                button,
                down,
            } => {
                let window = self.compact_of(window);
                self.translator
                    .mouse_button(self.producers.ring(), window, button, down, at);
            }
            PlatformEvent::Motion { delta } => self.translator.motion(
                self.producers.ring(),
                t3dd_input::NO_WINDOW,
                InputKind::Relative,
                delta,
                at,
            ),
            PlatformEvent::Wheel {
                window,
                delta,
                unit,
            } => {
                let found = self.table.find(window);
                let lines = match unit {
                    WheelUnit::Lines => delta,
                    WheelUnit::Pixels => {
                        // The setting counts pixels at the scale of one; the system gives them
                        // at the scale of the window, kept by the table.
                        let scale = found.map_or(1.0, |(slot, _)| self.table.scale_of(slot));
                        let per_line = f64::from(self.shared.pixels_per_line()) * scale;
                        delta.map(|pixels| pixels / per_line)
                    }
                };
                let window = found.map_or(t3dd_input::NO_WINDOW, |(_, id)| compact(id));
                self.translator
                    .motion(self.producers.ring(), window, InputKind::Wheel, lines, at);
            }
            PlatformEvent::Text { window, text } => {
                let window = self.compact_of(window);
                self.translator
                    .text(self.producers.ring(), window, text, at);
            }
            PlatformEvent::Touch {
                window,
                finger,
                phase,
                position,
                pressure,
            } => {
                let window = self.compact_of(window);
                self.translator.touch(
                    self.producers.ring(),
                    window,
                    finger,
                    phase,
                    position,
                    pressure,
                    at,
                );
            }
            PlatformEvent::Focus {
                window,
                focused,
                minimized,
            } => self.focus(window, focused && minimized != Some(true), focused, at),
            PlatformEvent::Resized {
                window,
                size_px,
                minimized,
                maximized,
            } => {
                let (mut was_hidden, mut hidden) = (false, false);
                if let Some((slot, id)) = self.describe(window, |described| {
                    was_hidden = flag::hidden(described.flags);
                    described.size_px = size_px;
                    // The state the system gives; a size of nothing where it gives none.
                    let minimized = minimized.unwrap_or(size_px == [0, 0]);
                    set_flag(&mut described.flags, flag::MINIMIZED, minimized);
                    if let Some(maximized) = maximized {
                        set_flag(&mut described.flags, flag::MAXIMIZED, maximized);
                    }
                    hidden = flag::hidden(described.flags);
                }) {
                    self.tell(facts::Topic::Resized, id, t3dd_base::word_of_pair(size_px));
                    self.note_place(slot);
                    let scale = self.table.scale_of(slot);
                    self.notify_lines(WindowNotice::Resized { id, size_px, scale });
                    // Windows says a window minimised, then given back, by its size alone.
                    if hidden != was_hidden {
                        self.tell_hidden(id, hidden);
                    }
                }
            }
            PlatformEvent::Maximized { window, maximized } => {
                self.describe(window, |described| {
                    set_flag(&mut described.flags, flag::MAXIMIZED, maximized);
                });
            }
            PlatformEvent::Minimized { window, minimized } => {
                let (mut was_hidden, mut hidden) = (false, false);
                if let Some((_, id)) = self.describe(window, |described| {
                    was_hidden = flag::hidden(described.flags);
                    set_flag(&mut described.flags, flag::MINIMIZED, minimized);
                    hidden = flag::hidden(described.flags);
                }) && hidden != was_hidden
                {
                    self.tell_hidden(id, hidden);
                }
            }
            PlatformEvent::RedrawRequested { window } => {
                // One out of sight is drawn as it comes back.
                if let Some((slot, id)) = self.table.find(window)
                    && let Some(described) = self.table.described(slot)
                    && !flag::hidden(described.flags)
                {
                    self.notify_lines(WindowNotice::Exposed { id });
                }
            }
            PlatformEvent::ScaleChanged { window, scale } => {
                if let Some((slot, id)) = self.describe(window, |described| described.scale = scale)
                    && let Some(described) = self.table.described(slot)
                {
                    let size_px = described.size_px;
                    self.notify_lines(WindowNotice::Resized { id, size_px, scale });
                }
                self.displays_dirty = true;
            }
            PlatformEvent::Moved {
                window,
                position_px,
            } => {
                if let Some((slot, id)) =
                    self.describe(window, |described| described.position_px = position_px)
                {
                    self.tell(
                        facts::Topic::Moved,
                        id,
                        t3dd_base::word_of_pair(position_px.map(i32::cast_unsigned)),
                    );
                    self.note_place(slot);
                    self.with_header(|line| line.placed(id, position_px));
                    self.notify_lines(WindowNotice::Moved { id });
                }
            }
            PlatformEvent::Occluded {
                window,
                occluded,
                minimized,
            } => {
                let mut hidden = occluded;
                if let Some((_, id)) = self.describe(window, |described| {
                    set_flag(&mut described.flags, flag::OCCLUDED, occluded);
                    // Kept where the system does not say it: an occlusion alone says nothing of it.
                    // One in sight is not minimised, though the system may say so as it opens.
                    if let Some(minimized) = minimized {
                        set_flag(&mut described.flags, flag::MINIMIZED, minimized && occluded);
                    }
                    hidden = flag::hidden(described.flags);
                }) {
                    self.tell_hidden(id, hidden);
                }
                if !occluded {
                    self.displays_dirty = true;
                }
            }
            PlatformEvent::CloseRequested { window } if self.close_refused(window) => {}
            PlatformEvent::CloseRequested { window } => {
                if let Some((_, id)) = self.table.find(window) {
                    self.tell(facts::Topic::CloseRequested, id, 0);
                    self.notify_lines(WindowNotice::CloseRequested { id });
                }
                // The engine stops in order while the loop goes on serving: its windows close by
                // the stop of the module, through this loop; never a wait here.
                if self.shared.close_stops.load(Ordering::Relaxed) {
                    self.stop_asked = true;
                    end.ask_stop();
                }
            }
            // The system takes the surfaces back (Android in the background): each goes before
            // the callback returns, the window kept; it gives them back at `Resumed`.
            PlatformEvent::Suspended => self.revoke_surfaces(true),
            // An interface's alone: no record of the input says them, nothing of the table changes.
            PlatformEvent::Modifiers { .. }
            | PlatformEvent::KeySigns { .. }
            | PlatformEvent::Composition { .. }
            | PlatformEvent::PointerMoved { .. }
            | PlatformEvent::PointerLeft { .. }
            | PlatformEvent::AppearanceChanged { .. }
            | PlatformEvent::FileDropped { .. } => {}
            PlatformEvent::Resumed => self.revoke_surfaces(false),
        }
    }

    /// Whether the project takes the button that closes from `window`, and the system left it there.
    fn close_refused(&mut self, window: NativeWindowId) -> bool {
        let shared = &self.shared;
        shared.link.close_stays.load(Ordering::Acquire)
            && !shared.line_values.rights().close
            && self.table.find(window).is_some_and(|(_, id)| {
                let parent = self.parents.get(index_of(id)).copied().flatten();
                parent.is_none()
            })
    }

    /// The system took back (`revoked`) or gave back the surfaces of every window open: each line
    /// told, a surface taken back released before the call returns, its state written. Given
    /// back, only the windows whose surface was taken are told, and `window.surface_restored` is
    /// said for them alone, once: read from the loop's own word, never from the state a line
    /// wrote (a line that ends a surface writes `none` over `revoked`).
    fn revoke_surfaces(&mut self, revoked: bool) {
        self.suspended = revoked;
        for slot in 0..self.table.len() {
            if let Some((_, id)) = self.table.open_at(slot) {
                self.revoke_surface(slot, id, revoked);
            }
        }
    }

    /// The surface of the window `id` of `slot` taken back (`revoked`) or given back.
    fn revoke_surface(&mut self, slot: usize, id: WindowId, revoked: bool) {
        let Some(taken) = self.taken_back.get_mut(slot) else {
            return;
        };
        let was_revoked = core::mem::replace(taken, revoked);
        if revoked {
            self.with_lines(None, |line, view| {
                line.notice(WindowNotice::SurfaceRevoked { id }, view);
                // Before the callback returns: the system may free the window after it.
                line.release(id, view, ReleaseWait::UntilReleased);
                view.set_surface(id, SurfaceState::Revoked);
            });
        } else if was_revoked {
            self.with_lines(None, |line, view| {
                view.set_surface(id, SurfaceState::None);
                line.notice(WindowNotice::SurfaceRestored { id }, view);
            });
            tell(&self.outlets, facts::Topic::SurfaceRestored, id, 0);
        }
    }

    /// The child `id` of `slot` put over `parent` from now on; nothing for a window that would be over
    /// itself, or where the system refuses.
    fn put_over(&mut self, id: WindowId, parent: WindowId, out: &mut dyn NativeWindows) {
        let mut under = Some(parent);
        while let Some(window) = under {
            if window == id {
                return;
            }
            under = self.parents.get(index_of(window)).copied().flatten();
        }
        let native = self.table.native_of(id).map(|(_, native)| native);
        let (Some(native), Some(over)) = (native, self.open_native(parent)) else {
            return;
        };
        let tied = self.header.as_mut().is_some_and(|line| {
            let held = out.keep_alive(over);
            held.zip(out.header_window(native))
                .is_some_and(|(over, window)| line.put_over(id, window, &over))
        });
        if out.put_over(native, over, tied)
            && let Some(kept) = self.parents.get_mut(index_of(id))
        {
            *kept = Some(parent);
        }
    }

    /// The displays are read again only when the window of `slot` changed display, by the list
    /// kept: a move or a resize within one display, or out of every display, reads nothing of
    /// the system.
    fn note_place(&mut self, slot: usize) {
        if self.table.changed_display(slot, self.displays.kept()) {
            self.displays_dirty = true;
        }
    }

    /// The compact form of the window `native` in a record; `NO_WINDOW` for an unknown one.
    fn compact_of(&mut self, native: NativeWindowId) -> u32 {
        self.table
            .find(native)
            .map_or(t3dd_input::NO_WINDOW, |(_, id)| compact(id))
    }

    /// A window took or lost the focus: its table updated, then the bit of
    /// the focus of the process written, then, for a loss, `focus_lost`.
    /// A window that has the focus, and that the system does not say minimised, is `given_back`: its
    /// lines are told it is in sight when it was not. Wayland says neither that a window is minimised
    /// nor its return, and X11 may say the return late: the focus alone tells it.
    fn focus(&mut self, native: NativeWindowId, given_back: bool, focused: bool, at: Nanos) {
        let Some((slot, id)) = self.table.find(native) else {
            return;
        };
        let any = self.table.set_focus(slot, focused);
        let mut in_sight = false;
        if let Some(described) = self.table.described_mut(slot) {
            if given_back {
                let was_hidden = flag::hidden(described.flags);
                set_flag(&mut described.flags, flag::MINIMIZED, false);
                in_sight = was_hidden && !flag::hidden(described.flags);
            }
            self.shared.board.describe(slot, described, None);
        }
        let lost = (!focused).then(|| compact(id));
        self.translator.focus(self.producers.ring(), any, lost, at);
        self.tell(facts::Topic::FocusChanged, id, u64::from(focused));
        self.notify_lines(WindowNotice::Focus { id, focused });
        if in_sight {
            self.tell_hidden(id, false);
        }
    }

    /// The next life first, then the requests of the other threads, then (a) and (b) of the order
    /// of a passage.
    fn requests(&mut self, out: &mut dyn NativeWindows) {
        self.take_next_life(out);
        // The loop leaves on a fault: nothing more is served.
        if self.fault.is_some() {
            return;
        }
        // Lowered before a line is served and before the queue is read, by an exchange, never a plain
        // store, so that nothing handed to a line, nor any request, is left without a wake. Another
        // thread writes, then raises the flag by an exchange. If its raise comes after this
        // lowering, it reads the flag down and wakes the loop again. If it comes before, this
        // exchange reads it (an exchange reads the last value written) and acquires what that thread
        // wrote before, its request comprised, which the lines and the reads of the queue below then
        // see. No fence: on the machines of the engine an exchange costs what a sequentially
        // consistent store costs.
        let _raised = self.shared.wake_posted.swap(false, Ordering::SeqCst);
        // The lines first: a surface lent comes back, or goes, before a request closes its window.
        self.take_lines();
        self.with_lines(Some(&mut *out), |line, view| line.serve(view));
        self.serve_events(out);
        // The windows « closing » whose surfaces went since: destroyed now.
        self.finish_closings(out);
        self.settle_sight(out);
        // A life ended before its first turn (its start cancelled) attaches nothing on the ring
        // it gives back.
        if !self.ended && !self.shared.close_all.load(Ordering::Relaxed) {
            self.start();
        }
        // A start blocked for want of a display waits, or a life running finds none: the
        // displays are read at each passage the system gives, none being told otherwise under
        // winit; never a timer. A life ended reads nothing more for it.
        if self.shared.link.awaits_display() || (self.started && self.displays.kept().is_empty()) {
            self.displays_dirty = true;
        }
        let mut applied = false;
        while let Some(request) = self.shared.requests.pop() {
            applied = true;
            match request {
                Request::Create { id, spec } => {
                    self.create(id, spec, out);
                    self.shared.board.done_pending(id);
                }
                Request::Change { id, changes } => {
                    self.change(id, &changes, out);
                    self.shared.board.done_pending(id);
                }
                Request::Raise { id, raise } => {
                    self.change(id, &raise.changes(), out);
                    self.shared.board.done_pending(id);
                }
                Request::Destroy { id } => self.close(id, out),
                Request::RereadDisplays => self.displays_dirty = true,
                #[cfg(any(test, all(feature = "conformance", debug_assertions)))]
                Request::AskTurn { id, at } => self.table.ask_turn_at(id, Some(at)),
            }
        }
        // A load first: the exchange, which writes the line, only when the flag is up. The life
        // of the module ends: its windows closed, its devices detached, and its ring given back
        // to the module `input`, so that a next life takes it again.
        if self.shared.close_all.load(Ordering::Relaxed)
            && self.shared.close_all.swap(false, Ordering::AcqRel)
        {
            applied = true;
            self.close_all(out);
            self.finish();
            self.producers = PumpProducers::none();
            self.ended = true;
        }
        if applied {
            self.shared
                .counts
                .request_turns
                .fetch_add(1, Ordering::Relaxed);
        }
        if self.displays_dirty {
            self.reread_displays(out);
        }
        self.take_header_line(out);
        self.serve_header(out);
        // (a): the clock read only when a turn is kept.
        if self.table.nearest().is_some() {
            let now = self.clock.now();
            self.table.mark_due(now);
            // (b): the line of the hook — here, the writer of the tests.
            #[cfg(any(test, all(feature = "conformance", debug_assertions)))]
            self.serve_due(now);
        }
    }

    /// Reads the displays again: the bounds of the display of each window noted, and, when the
    /// list changed, the facts `display.*` and the events of the displays published.
    fn reread_displays(&mut self, out: &mut dyn NativeWindows) {
        self.displays_dirty = false;
        let changes = self.displays.reread(out.displays(), &self.shared.displays);
        // What the read found, then its count: a reader of the count, then of what was found,
        // reads this read or a later one, never an earlier.
        self.shared
            .counts
            .note_last_read(changes.added, changes.removed, changes.changed);
        self.shared
            .counts
            .display_reads
            .fetch_add(1, Ordering::Release);
        let changed = changes.any();
        if changed {
            self.publish_displays(changes);
        }
        let any_display = !self.displays.kept().is_empty();
        // Nothing changed and no display: no window has one to note, nothing to look at.
        if changed || any_display {
            for slot in 0..self.table.len() {
                self.note_display_of(slot, out);
            }
        }
        // The lines told once the windows are: a line that reads the list then reads each window
        // on the display the system gives it now.
        if changes.tells_lines {
            self.with_lines(None, |line, view| line.displays_changed(view));
        }
        self.shared.link.note_displays(any_display);
    }

    /// Notes the display the system gives the window of `slot`, written and told when it changed.
    fn note_display_of(&mut self, slot: usize, out: &mut dyn NativeWindows) {
        let Some((native, id)) = self.table.open_at(slot) else {
            return;
        };
        let key = out.display_of(native);
        if !self.table.set_display(slot, key, self.displays.kept()) {
            return;
        }
        let on_display = match self.table.described_mut(slot) {
            Some(described) => {
                self.shared.board.describe(slot, described, None);
                described.on_display
            }
            None => return,
        };
        let display = on_display.unwrap_or(DisplayKey(0));
        self.tell(facts::Topic::WindowDisplayChanged, id, display.0);
        self.notify_lines(WindowNotice::DisplayChanged { id, display });
        self.header_moment(out, native, HeaderMoment::Changed);
    }

    /// (b) of the order of a passage, by the writer of the tests.
    #[cfg(any(test, all(feature = "conformance", debug_assertions)))]
    fn serve_due(&mut self, now: Nanos) {
        let mut due = core::mem::take(&mut self.due);
        due.clear();
        self.table.take_due(&mut due);
        if let Some(writer) = self.turn_writer.as_mut() {
            for id in &due {
                let next = writer.served(*id, now);
                self.table.ask_turn_at(*id, next);
            }
        }
        self.due = due;
    }

    /// The facts `display.*` and the events of the displays, after a change.
    fn publish_displays(&self, changes: DisplayChanges) {
        self.shared
            .counts
            .display_changes_published
            .fetch_add(1, Ordering::Relaxed);
        let kept = self.displays.kept();
        if let Some(outbox) = &self.outlets.facts {
            for (name, value) in facts::display_facts(kept, self.displays.reads()) {
                // A refusal of the outbox (the life of the module ended) changes nothing here.
                let _refused = outbox.publish(name, value.unwrap_or(FactValue::Absent));
            }
        }
        for (topic, count) in [
            (facts::Topic::DisplayAdded, changes.added),
            (facts::Topic::DisplayRemoved, changes.removed),
            (facts::Topic::DisplayChanged, changes.changed),
        ] {
            if count > 0
                && let Some(emitter) = self.outlets.topics.get(topic.rank())
            {
                emitter.emit(facts::count_words(count, kept.len()));
            }
        }
    }

    /// The size a window is created with when none is given: `window.initial_size_permille` of
    /// the first display; the system's choice when no display is read.
    fn initial_size(&self) -> Option<[u32; PAIR_PARTS]> {
        let display = self.displays.kept().first()?;
        let permille = u64::from(self.shared.size_permille.load(Ordering::Relaxed));
        let share =
            |side: u32| u32::try_from(u64::from(side) * permille / PERMILLE).unwrap_or(side);
        Some(display.size_px.map(share))
    }

    /// Reads again the sight of each window once it settled: the system tells no change for a window it
    /// held out of sight from its start.
    fn settle_sight(&mut self, out: &mut dyn NativeWindows) {
        let now = self.clock.now();
        if self.sight_due.is_none_or(|due| now < due) {
            return;
        }
        self.sight().read_again(out, SightRead::Settled(now));
        self.sight_due = (0..self.table.len())
            .filter(|slot| self.table.open_at(*slot).is_some())
            .filter_map(|slot| self.table.described(slot)?.sight.due())
            .min();
    }

    /// Creates the window `id`, its slot reserved by its client; what the system gave it is what
    /// the commands read.
    fn create(&mut self, id: WindowId, mut spec: WindowSpec, out: &mut dyn NativeWindows) {
        if self.displays_dirty {
            self.reread_displays(out);
        }
        // Refused before anything is taken from the list, the slot freed, its handle read as stale from
        // now on, with the reason.
        let parent = spec.placement.child.map(|child| child.parent);
        let native_parent = parent.and_then(|parent| self.open_native(parent));
        let floats = spec.placement.floats();
        let refused = if self.ended {
            // A life ended opens nothing more: its line, still served, may ask.
            Some(life_ended())
        } else if self.displays.kept().is_empty() {
            Some(no_display())
        } else if !spec.mode.names_one_of(self.displays.kept()) {
            Some(unknown_display())
        } else if parent.is_some() != native_parent.is_some() {
            // It went, or closes, since the child was asked.
            Some(parent_gone())
        } else if floats && self.shared.link.no_floating.load(Ordering::Acquire) {
            // Asked before the loop knew its system.
            Some(child_unavailable())
        } else {
            None
        };
        let made = match refused {
            Some(refused) => Err(refused),
            None => {
                if spec.size_px.is_none() {
                    spec.size_px = self.initial_size();
                }
                out.create(&spec, native_parent)
            }
        };
        match made {
            // The main thread alone moves a window asked: still so as it opens below.
            Ok(created) if self.shared.board.state_of(id) == Some(SlotState::Asked) => {
                let mut flags = 0;
                set_flag(&mut flags, flag::VISIBLE, spec.placement.visible);
                set_flag(&mut flags, flag::IME, spec.ime);
                let own_header = spec.header == WindowHeader::Own;
                set_flag(
                    &mut flags,
                    flag::DECORATED,
                    spec.decorations && !own_header && !floats,
                );
                set_flag(&mut flags, flag::OWN_HEADER, own_header);
                set_flag(&mut flags, flag::OWN_SURFACE, spec.placement.own_surface);
                let own_close = spec.placement.own_close || created.own_close;
                set_flag(&mut flags, flag::OWN_CLOSE, own_close);
                let mut described = Described {
                    size_px: created.size_px,
                    position_px: created.position_px,
                    scale: created.scale,
                    flags,
                    least_size_px: spec.placement.least_size_px,
                    holders: 1,
                    ..Described::default()
                };
                set_flag(
                    &mut described.flags,
                    flag::MINIMIZED,
                    created.minimized.unwrap_or(created.size_px == [0, 0]),
                );
                if spec.placement.visible {
                    let again = sight_again_at(self.clock, &self.shared);
                    sight_of_shown(out, created.id, &mut described, again);
                    self.sight_due = sooner(self.sight_due, described.sight.due());
                }
                described.set_mode(spec.mode);
                let slot = index_of(id);
                self.table.open(id, created.id, described);
                if let Some(kept) = self.parents.get_mut(slot) {
                    *kept = parent;
                }
                let key = out.display_of(created.id);
                self.table.set_display(slot, key, self.displays.kept());
                if let Some(described) = self.table.described_mut(slot) {
                    self.shared
                        .board
                        .describe(slot, described, Some(&spec.title));
                }
                // Once described: a client that reads it as created reads what it is. Nothing says it
                // again after, and one read before as hidden would stay so.
                self.shared
                    .board
                    .move_state(id, SlotState::Asked, SlotState::Open);
                self.tell(facts::Topic::Created, id, 0);
                self.notify_lines(WindowNotice::Created { id });
                self.with_events(Some(&mut *out), |line, view| line.opened(id, view));
                self.with_header(|line| line.opened(id));
                self.header_moment(out, created.id, HeaderMoment::Opened);
                // Created while the system holds the surfaces back: its surface is held back
                // too, as those of the windows open at `Suspended`, and given back at `Resumed`.
                if self.suspended
                    && let Some(taken) = self.taken_back.get_mut(slot)
                {
                    *taken = true;
                    self.with_lines(None, |line, view| {
                        line.notice(WindowNotice::SurfaceRevoked { id }, view);
                        view.set_surface(id, SurfaceState::Revoked);
                    });
                }
            }
            Ok(created) => {
                out.destroy(created.id);
                self.with_events(None, |line, _| line.closed(id));
            }
            Err(refused) => {
                self.shared.counts.refused.fetch_add(1, Ordering::Relaxed);
                self.shared.board.refuse_creation(id, &refused);
                self.shared.board.free(id);
                self.tell(facts::Topic::CreateRefused, id, 0);
                self.with_header(|line| line.closed(id));
                self.with_events(None, |line, _| line.closed(id));
            }
        }
    }

    /// Changes the window `id`, every change of one request in order; what the system did comes
    /// back by its events, and what was refused is kept with its reason for the commands
    /// (`WindowBoard::refuse`), then told once.
    fn change(&mut self, id: WindowId, changes: &[WindowChange], out: &mut dyn NativeWindows) {
        let Some((slot, native)) = self.table.native_of(id) else {
            return;
        };
        let mut raised = false;
        for change in changes {
            match change {
                WindowChange::Over(parent) => {
                    raised = true;
                    self.put_over(id, *parent, out);
                }
                // The surfaces the system holds back stay so until it gives them back.
                WindowChange::Surface(held) if !(*held && self.suspended) => {
                    self.revoke_surface(slot, id, !held);
                }
                _ => {}
            }
        }
        let Some(described) = self.table.described_mut(slot) else {
            return;
        };
        // Every change applied to one description, written to the board once when the system
        // took one, then told.
        let own_header = described.flags & flag::OWN_HEADER != 0;
        let was_hidden = flag::hidden(described.flags);
        let mut applied = false;
        let mut refused: u32 = 0;
        let mut refuse = |change: &WindowChange, error: &WindowError| {
            self.shared.board.refuse(id, change.name(), error);
            refused += 1;
        };
        let mut title = None;
        let mut visible = None;
        let mut mode_changed = false;
        for change in changes {
            // A mode on a display the list does not have is refused here: never written as done.
            if let WindowChange::Mode(mode) = change
                && !mode.names_one_of(self.displays.kept())
            {
                refuse(change, &unknown_display());
                continue;
            }
            if matches!(change, WindowChange::Over(_) | WindowChange::Surface(_)) {
                continue;
            }
            // A header of the interface's leaves the window no frame to give or to take.
            if own_header && matches!(change, WindowChange::Decorations(_)) {
                refuse(change, &header_conflict());
                continue;
            }
            // The full screen of a window whose header is the interface's: left by the line that
            // holds its head, when it sees to it. An exclusive one is left by the system layer
            // alone, which gives the display back.
            let left_by_line = own_header
                && *change == WindowChange::Mode(WindowMode::Windowed)
                && described.mode != WindowModeKind::Exclusive
                && self.header.as_mut().is_some_and(|line| {
                    out.header_window(native)
                        .is_some_and(|window| line.leave_full_screen(id, window, self.clock.now()))
                });
            let was_full = own_header
                && out
                    .header_window(native)
                    .is_some_and(|window| window.full_screen());
            // A child raised again never takes the focus of its parent.
            let shown_by_line = raised
                && *change == WindowChange::Visible(true)
                && self.header.as_mut().is_some_and(|line| {
                    out.header_window(native)
                        .is_some_and(|window| line.show_raised(id, window))
                });
            // Over an edge of the header, the cursor is the header's: the one asked now is given back
            // once the pointer leaves it.
            let kept_by_header = matches!(change, WindowChange::CursorIcon(_))
                && self.over_header.cursor_of(native).is_some();
            let done = left_by_line || shown_by_line || kept_by_header;
            if !done && let Err(error) = out.change(native, change) {
                refuse(change, &error);
                continue;
            }
            self.shared.board.took(id, change.name());
            let full_screen = match change {
                WindowChange::Mode(WindowMode::Windowed) => {
                    (was_full && !left_by_line).then_some(HeaderMoment::FullScreenLeft)
                }
                WindowChange::Mode(mode) => Some(HeaderMoment::FullScreenAsked {
                    exclusive: matches!(mode, WindowMode::Exclusive { .. }),
                }),
                _ => None,
            };
            if own_header
                && let Some(moment) = full_screen
                && let Some(line) = self.header.as_mut()
                && let Some(window) = out.header_window(native)
            {
                line.moment(id, moment, window, self.clock.now());
            }
            applied = true;
            match change {
                WindowChange::Title(text) => title = Some(&**text),
                WindowChange::Cursor(mode) => described.cursor = *mode,
                WindowChange::CursorIcon(icon) => described.cursor_icon = *icon,
                WindowChange::Ime(on) => set_flag(&mut described.flags, flag::IME, *on),
                WindowChange::Decorations(on) => {
                    set_flag(&mut described.flags, flag::DECORATED, *on);
                }
                WindowChange::Visible(on) => {
                    // What the system shows, never what was asked.
                    let shown = *on
                        || (described.flags & flag::VISIBLE != 0
                            && self.shared.link.no_hiding.load(Ordering::Acquire));
                    let was_shown = described.flags & flag::VISIBLE != 0;
                    set_flag(&mut described.flags, flag::VISIBLE, shown);
                    if shown && !was_shown {
                        let again = sight_again_at(self.clock, &self.shared);
                        sight_of_shown(out, native, described, again);
                        self.sight_due = sooner(self.sight_due, described.sight.due());
                    }
                    visible = Some(shown);
                }
                WindowChange::Minimized(on) => {
                    set_flag(&mut described.flags, flag::MINIMIZED, *on);
                    if *on {
                        // A manager of windows may do nothing of it, and say nothing: read again.
                        let again = sight_again_at(self.clock, &self.shared);
                        described.sight.ask_again(again);
                        self.sight_due = sooner(self.sight_due, described.sight.due());
                    }
                }
                WindowChange::Maximized(on) => {
                    set_flag(&mut described.flags, flag::MAXIMIZED, *on);
                }
                WindowChange::Mode(mode) => {
                    described.set_mode(*mode);
                    mode_changed = true;
                }
                WindowChange::LeastSize(least) => described.least_size_px = *least,
                WindowChange::CompositionArea {
                    position_px,
                    size_px,
                } => described.composition_area = Some((*position_px, *size_px)),
                WindowChange::DocumentEdited(on) => {
                    set_flag(&mut described.flags, flag::DOCUMENT_EDITED, *on);
                }
                WindowChange::Size(_)
                | WindowChange::Position(_)
                | WindowChange::Focus
                | WindowChange::Attention(_)
                | WindowChange::Place(_)
                | WindowChange::PassesPointer(_)
                | WindowChange::Over(_)
                | WindowChange::Surface(_) => {}
            }
        }
        let hidden = flag::hidden(described.flags);
        if applied {
            self.shared.board.describe(slot, described, title);
        }
        // The system may lay its title bar out again; a size it changes comes by its event.
        if title.is_some() || mode_changed {
            self.header_moment(out, native, HeaderMoment::Changed);
        }
        if let Some(on) = visible {
            self.tell(facts::Topic::VisibilityChanged, id, u64::from(on));
        }
        // Told here, never left to the system, which may have nothing to say (`flag::hidden`).
        if hidden != was_hidden {
            self.tell_hidden(id, hidden);
        }
        if mode_changed {
            self.tell(facts::Topic::ModeChanged, id, 0);
        }
        if refused != 0 {
            self.tell(facts::Topic::ChangeRefused, id, u64::from(refused));
        }
    }

    /// Closes the window `id`: its surface first (the presentation's, from `presentation-L1`),
    /// then its window of the system, destroyed on this thread; its slot freed under a new
    /// generation. The closing begins without a wait (`ReleaseWait::Begin`): while a surface still
    /// holds the window, it stays « closing », and the batches that follow destroy it once every
    /// line says none does (`finish_closings`).
    fn close(&mut self, id: WindowId, out: &mut dyn NativeWindows) {
        self.close_as(id, out, ReleaseWait::Begin);
    }

    /// Closes the window `id`, its surface given back as `wait` says.
    fn close_as(&mut self, id: WindowId, out: &mut dyn NativeWindows, wait: ReleaseWait) {
        if !self
            .shared
            .board
            .move_state(id, SlotState::Open, SlotState::Closing)
        {
            return;
        }
        // Its slot starts a next window with its surface not taken.
        if let Some((slot, _)) = self.table.native_of(id)
            && let Some(taken) = self.taken_back.get_mut(slot)
        {
            *taken = false;
        }
        // Its children first: a system may destroy them with it (Windows), their surfaces on them.
        for slot in 0..self.parents.len() {
            if self.is_child_at(slot, id)
                && let Some((_, child)) = self.table.open_at(slot)
            {
                self.close_as(child, out, wait);
            }
        }
        // Its surface goes first: the window of the system is destroyed after, on this thread,
        // its last holder.
        if self.release_surfaces(id, out, wait) && self.child_of(id).is_none() {
            self.destroy_window(id, out);
        } else if let Some((slot, _)) = self.table.native_of(id) {
            self.set_closing(slot, true);
        }
    }

    /// The window of the system of `id`, open and not « closing ».
    fn open_native(&self, id: WindowId) -> Option<NativeWindowId> {
        let (slot, native) = self.table.native_of(id)?;
        let closing = self.closing.get(slot).copied().flatten().is_some();
        (!closing).then_some(native)
    }

    /// Whether the window of `slot` is a child of `id`.
    fn is_child_at(&self, slot: usize, id: WindowId) -> bool {
        self.parents.get(slot).copied().flatten() == Some(id)
    }

    /// The first child of `id` not destroyed yet.
    fn child_of(&self, id: WindowId) -> Option<WindowId> {
        let slot = (0..self.parents.len()).find(|&slot| self.is_child_at(slot, id))?;
        self.table.open_at(slot).map(|(_, child)| child)
    }

    /// Asks every line to give back the surface of `id` as `wait` says: whether none holds the
    /// window now.
    fn release_surfaces(
        &mut self,
        id: WindowId,
        out: &mut dyn NativeWindows,
        wait: ReleaseWait,
    ) -> bool {
        let mut gone = true;
        self.with_lines(Some(out), |line, view| {
            gone &= line.release(id, view, wait);
        });
        gone
    }

    /// The windows « closing » whose surfaces every line says gone: destroyed now. Nothing looked
    /// at when none closes.
    fn finish_closings(&mut self, out: &mut dyn NativeWindows) {
        // A parent goes once its last child went, whatever their slots: looked at again while one
        // goes.
        while self.closings > 0 {
            let before = self.closings;
            self.finish_closings_once(out);
            if self.closings == before {
                return;
            }
        }
    }

    /// One look at each window « closing »: destroyed when no surface holds it and no child is left.
    fn finish_closings_once(&mut self, out: &mut dyn NativeWindows) {
        for slot in 0..self.closing.len() {
            if self.closing.get(slot).copied().flatten().is_none() {
                continue;
            }
            let Some((_, id)) = self.table.open_at(slot) else {
                self.set_closing(slot, false);
                continue;
            };
            if self.release_surfaces(id, out, ReleaseWait::Begin) && self.child_of(id).is_none() {
                self.set_closing(slot, false);
                self.destroy_window(id, out);
            }
        }
    }

    /// Writes whether the window of `slot` is « closing », since now when it starts.
    fn set_closing(&mut self, slot: usize, on: bool) {
        let now = self.clock.now();
        if let Some(closing) = self.closing.get_mut(slot)
            && closing.is_some() != on
        {
            if on {
                *closing = Some(now);
                self.closings += 1;
            } else {
                *closing = None;
                self.closings -= 1;
            }
        }
    }

    /// The next warning of a slow closing (`window.surface_release_warn_ms` after its start, then
    /// after each warning), the earliest of the windows « closing »: a passage then, so that the
    /// lines say a surface slow to go even when nothing else wakes the loop. `None` when none
    /// closes, or with no warning asked (0).
    fn closing_due(&self) -> Option<Nanos> {
        if self.closings == 0 {
            return None;
        }
        let warn = NanoDuration::from_millis(u64::from(
            self.shared
                .line_values
                .release_warn_ms
                .load(Ordering::Relaxed),
        ))
        .0;
        if warn == 0 {
            return None;
        }
        let now = self.clock.now().0;
        self.closing
            .iter()
            .flatten()
            .map(|since| {
                let warnings = now.saturating_sub(since.0) / warn + 1;
                Nanos(since.0.saturating_add(warnings.saturating_mul(warn)))
            })
            .min()
    }

    /// Destroys the window of the system of `id`, no surface holding it, on this thread; its slot
    /// freed under a new generation; said.
    fn destroy_window(&mut self, id: WindowId, out: &mut dyn NativeWindows) {
        let was_focused = self.table.is_focused(id);
        if let Some((slot, native)) = self.table.native_of(id) {
            // Every window, its header ours or not: the line may have attached something else to it.
            if let Some(line) = self.header.as_deref_mut()
                && let Some(window) = out.header_window(native)
            {
                line.moment(id, HeaderMoment::Closing, window, self.clock.now());
            }
            if let Some(parent) = self.parents.get_mut(slot) {
                *parent = None;
            }
        }
        if let Some(native) = self.table.close(id) {
            // The system may give its number to the next window.
            self.over_header.forget(native);
            out.destroy(native);
        }
        self.shared.board.free(id);
        if was_focused {
            let any = self.table.any_focused();
            let now = self.clock.now();
            self.translator
                .focus(self.producers.ring(), any, Some(compact(id)), now);
        }
        self.tell(facts::Topic::Destroyed, id, 0);
        self.notify_lines(WindowNotice::Destroyed { id });
        self.with_header(|line| line.closed(id));
        self.with_events(None, |line, _| line.closed(id));
    }

    /// Closes every window: the module `window` stops. Nothing allocated: one window after the
    /// other, in the order of the slots.
    fn close_all(&mut self, out: &mut dyn NativeWindows) {
        // The life of the loop ends in this turn: every surface goes before it returns.
        while let Some(id) = self.table.first_open() {
            self.close_now(id, out);
        }
    }

    /// Closes the window `id` in this turn, its children first.
    fn close_now(&mut self, id: WindowId, out: &mut dyn NativeWindows) {
        while let Some(child) = self.child_of(id) {
            self.close_now(child, out);
        }
        self.close_as(id, out, ReleaseWait::UntilReleased);
        // A window the board no longer says open (one « closing » comprised): its surface
        // first, then its window of the system, destroyed as any other (its slot freed,
        // `window.destroyed` said, the lines told), never left behind, never looped on.
        if let Some((slot, _)) = self.table.native_of(id) {
            self.release_surfaces(id, out, ReleaseWait::UntilReleased);
            self.set_closing(slot, false);
            self.destroy_window(id, out);
        }
    }
}

/// Applies the settings of a life the loop reads on the board it shares with the commands.
pub(crate) fn apply_settings(shared: &PumpShared, settings: &WindowSettings) {
    shared.displays.set_read_retries(settings.read_retries);
    shared.apply_base(settings.close_policy, settings.initial_size_permille);
    shared.set_pixels_per_line(settings.pixels_per_line);
    shared.line_values.apply(
        settings.notice_capacity,
        settings.surface_release_warn_ms,
        settings.display_poll_ms,
    );
}

/// Fixed (structure): the holders of a window no surface holds: the main thread alone.
const MAIN_THREAD_ALONE: u32 = 1;

/// Fixed (structure): the lines the loop holds: the one of a life of the module that presents
/// ending, and the one of its next life, and as many waiting to be taken.
const LINES_HELD: usize = LINES_AT_ONCE.get() * 2;

/// Emits the event `topic` of the window `id` through `outlets`.
fn tell(outlets: &PumpOutlets, topic: facts::Topic, id: WindowId, second: u64) {
    if let Some(emitter) = outlets.topics.get(topic.rank()) {
        emitter.emit(facts::window_words(id, second));
    }
}

/// What the loop lends a line on the main thread (`LineWindows`).
struct LineView<'a, 'w> {
    table: &'a mut WindowTable,
    shared: &'a Arc<PumpShared>,
    outlets: &'a PumpOutlets,
    /// The windows of the system, lent at a batch of requests and at a closing; absent at an
    /// event.
    out: Option<&'a mut (dyn NativeWindows + 'w)>,
}

/// The windows whose header is the interface's, lent to the line of the headers.
struct HeaderView<'a, 'w> {
    table: &'a mut WindowTable,
    shared: &'a Arc<PumpShared>,
    outlets: &'a PumpOutlets,
    /// The lines told of the sight of the windows as a menu opens and closes.
    lines: &'a mut Vec<Box<dyn SurfaceLine>>,
    out: &'a mut (dyn NativeWindows + 'w),
    producers: &'a mut PumpProducers,
    translator: &'a mut Translator,
    now: Nanos,
}

impl HeaderWindows for HeaderView<'_, '_> {
    fn window(&mut self, id: WindowId) -> Option<&dyn HeaderWindow> {
        let (_, native) = self.table.native_of(id)?;
        self.out.header_window(native)
    }

    fn frame_of(&mut self, id: WindowId) -> Option<WindowFrame> {
        let (_, native) = self.table.native_of(id)?;
        self.out.frame_of(native)
    }

    fn asked(&self, id: WindowId) -> bool {
        self.shared.board.state_of(id) == Some(SlotState::Asked)
    }

    fn holds_pointer(&self, id: WindowId) -> bool {
        let native = self.table.native_of(id);
        native.is_some_and(|(slot, _)| self.table.holds_pointer(slot))
    }

    fn menu_open(&mut self, id: WindowId, open: bool) {
        if open {
            self.translator
                .release(self.producers.ring(), compact(id), self.now);
        }
        self.out.hear_motions(!open);
        Sight {
            table: self.table,
            shared: self.shared,
            outlets: self.outlets,
            lines: self.lines,
        }
        .read_again(self.out, SightRead::Menu { open });
    }
}

/// The sight of the windows, read of the system between two of its notices, and who is told of it.
struct Sight<'a> {
    table: &'a mut WindowTable,
    shared: &'a Arc<PumpShared>,
    outlets: &'a PumpOutlets,
    lines: &'a mut Vec<Box<dyn SurfaceLine>>,
}

/// Why the sight of the windows is read again.
#[derive(Clone, Copy, PartialEq, Eq)]
enum SightRead {
    /// A menu that holds the main thread opened, or closed. While it is open, the system tells no change
    /// of sight (macOS): a window that comes in sight would draw nothing until it closes. So none is held
    /// out of sight by the last word of the system, which is asked again once the menu closed.
    Menu { open: bool },
    /// The time came for the windows shown, or asked minimised, a moment before this one
    /// (`Described::sight`).
    Settled(Nanos),
}

impl Sight<'_> {
    /// Reads the sight of the windows shown that `why` names, and tells what it changes.
    fn read_again(&mut self, out: &mut (dyn NativeWindows + '_), why: SightRead) {
        for slot in 0..self.table.len() {
            let Some((native, id)) = self.table.open_at(slot) else {
                continue;
            };
            let Some(described) = self.table.described_mut(slot) else {
                continue;
            };
            let before = described.flags;
            let reads = match why {
                SightRead::Menu { open } => {
                    set_flag(&mut described.flags, flag::SIGHT_OLD, open);
                    !open
                }
                SightRead::Settled(now) => described.sight.comes_due(now),
            };
            // Held minimised only while the system says so: one it left in sight would never draw again.
            if reads
                && matches!(why, SightRead::Settled(_))
                && before & flag::MINIMIZED != 0
                && out.minimized(native) != Some(true)
            {
                set_flag(&mut described.flags, flag::MINIMIZED, false);
            }
            if reads
                && before & flag::VISIBLE != 0
                && let Some(occluded) = out.occluded(native)
            {
                set_flag(&mut described.flags, flag::OCCLUDED, occluded);
            }
            let hidden = flag::hidden(described.flags);
            if described.flags != before {
                self.shared.board.describe(slot, described, None);
            }
            if hidden != flag::hidden(before) {
                self.tell(id, hidden);
            }
        }
    }

    /// Tells the facts and the lines whether the window `id` is hidden from sight now.
    fn tell(&mut self, id: WindowId, hidden: bool) {
        let topic = facts::Topic::OcclusionChanged;
        tell(self.outlets, topic, id, u64::from(hidden));
        let mut view = LineView {
            table: self.table,
            shared: self.shared,
            outlets: self.outlets,
            out: None,
        };
        let notice = WindowNotice::Occluded {
            id,
            occluded: hidden,
        };
        each_line(self.lines, &mut view, |line, view| {
            line.notice(notice, view);
        });
    }
}

/// Calls `call` for each line, `view` lent; the lines that ended are let go after.
fn each_line(
    lines: &mut Vec<Box<dyn SurfaceLine>>,
    view: &mut LineView<'_, '_>,
    mut call: impl FnMut(&mut dyn SurfaceLine, &mut dyn LineWindows),
) {
    for line in lines.iter_mut() {
        call(line.as_mut(), view);
    }
    lines.retain(|line| !line.ended());
}

/// The sooner of two moments, when there is one.
fn sooner(one: Option<Nanos>, other: Option<Nanos>) -> Option<Nanos> {
    one.into_iter().chain(other).min()
}

/// When the sight of a window shown now is read again (`window.sight_settle_ms`).
fn sight_again_at(clock: MonotonicClock, shared: &PumpShared) -> Nanos {
    clock
        .now()
        .saturating_add(shared.line_values.sight_settle())
}

/// The sight of the window `native` just shown (`SettlingSight::shown`), asked again at `again`.
fn sight_of_shown(
    out: &mut dyn NativeWindows,
    native: NativeWindowId,
    described: &mut Described,
    again: Nanos,
) {
    if described.sight.shown(out, native, again) {
        set_flag(&mut described.flags, flag::OCCLUDED, false);
    }
}

impl EventWindows for LineView<'_, '_> {
    fn client(&self) -> WindowClient {
        WindowClient {
            shared: Arc::clone(self.shared),
        }
    }

    fn frame_of(&mut self, window: WindowId) -> Option<WindowFrame> {
        let (_, native) = self.table.native_of(window)?;
        self.out.as_mut()?.frame_of(native)
    }

    fn place_of(&mut self, window: WindowId) -> Option<WindowPlace> {
        let (_, native) = self.table.native_of(window)?;
        self.out.as_mut()?.place_of(native)
    }
}

impl LineWindows for LineView<'_, '_> {
    fn keep_alive(&mut self, window: WindowId) -> Option<WindowKeepAlive> {
        let (_, native) = self.table.native_of(window)?;
        self.out.as_mut()?.keep_alive(native)
    }

    fn size_of(&self, window: WindowId) -> Option<([u32; PAIR_PARTS], f64)> {
        let (slot, _) = self.table.native_of(window)?;
        self.table
            .described(slot)
            .map(|described| (described.size_px, described.scale))
    }

    fn display_of(&self, window: WindowId) -> Option<DisplayKey> {
        let (slot, _) = self.table.native_of(window)?;
        self.table.described(slot)?.on_display
    }

    fn hidden_of(&self, window: WindowId) -> Option<bool> {
        let (slot, _) = self.table.native_of(window)?;
        let flags = self.table.described(slot)?.flags;
        Some(flag::hidden(flags))
    }

    fn set_surface(&mut self, window: WindowId, state: SurfaceState) {
        let Some((slot, native)) = self.table.native_of(window) else {
            return;
        };
        // The holders read through a hold of the window, itself counted, then let go.
        let holders = self
            .out
            .as_mut()
            .and_then(|out| out.keep_alive(native))
            .map(|hold| hold.holders().saturating_sub(1));
        let Some(described) = self.table.described_mut(slot) else {
            return;
        };
        let before = described.surface;
        // Without the windows of the system (at an event), the holders are not read: a window
        // that no surface holds has the main thread alone; another keeps the count read last.
        let holders = holders.unwrap_or(match state {
            SurfaceState::None | SurfaceState::Revoked => MAIN_THREAD_ALONE,
            SurfaceState::Creating | SurfaceState::Presenting | SurfaceState::Releasing => {
                described.holders
            }
        });
        // Nothing changed (a window without a size yet, asked again at each batch): the board
        // is not written again.
        if before == state && described.holders == holders {
            return;
        }
        described.surface = state;
        described.holders = holders;
        self.shared.board.describe(slot, described, None);
        // Restored is said by the system giving the surfaces back alone (`revoke_surfaces`):
        // a window closed while its surface was taken is never said restored.
        let revoked = SurfaceState::Revoked;
        if state == revoked && before != revoked {
            tell(self.outlets, facts::Topic::SurfaceRevoked, window, 0);
        }
    }

    fn release_slow(&mut self, window: WindowId, waited_ms: u64) {
        // A fault to fix, never a race allowed (§3.7): said to the journal and as an event; the
        // wait goes on.
        t3dd_journal::journal!(
            warn,
            crate::module::WINDOW_CHANNEL,
            "the surface of the window {} still holds it {} ms after its closing began: the wait goes on",
            window.raw(),
            waited_ms
        );
        tell(
            self.outlets,
            facts::Topic::SurfaceReleaseSlow,
            window,
            waited_ms,
        );
    }

    fn release_warn_ms(&self) -> u64 {
        u64::from(
            self.shared
                .line_values
                .release_warn_ms
                .load(Ordering::Relaxed),
        )
    }

    fn notice_capacity(&self) -> NonZeroUsize {
        let capacity = self
            .shared
            .line_values
            .notice_capacity
            .load(Ordering::Relaxed);
        usize::try_from(capacity)
            .ok()
            .and_then(NonZeroUsize::new)
            .unwrap_or(NonZeroUsize::MIN)
    }

    fn display_poll_ms(&self) -> u64 {
        u64::from(self.shared.line_values.poll_ms.load(Ordering::Relaxed))
    }
}

/// Sets or clears `bit` in `flags`.
fn set_flag(flags: &mut u32, bit: u32, on: bool) {
    if on {
        *flags |= bit;
    } else {
        *flags &= !bit;
    }
}

/// The loop as its realisation sees it while it runs: its state, and what stops the engine.
pub(crate) struct RunningHost<'a> {
    pub(crate) core: &'a mut PumpCore,
    pub(crate) end: &'a dyn EngineEnd,
}

impl RunningHost<'_> {
    /// Asks the close of `window` when its header asked it: the event the button of a system makes,
    /// unless who lent the window by `out` answers it.
    fn closed_by_header(
        &mut self,
        out: &mut dyn NativeWindows,
        window: NativeWindowId,
        asked: HeaderPress,
    ) {
        if asked == HeaderPress::Close && !out.header_closes(window) {
            let now = self.core.clock.now();
            self.core
                .event(&PlatformEvent::CloseRequested { window }, now, self.end);
        }
    }
}

impl PumpHost for RunningHost<'_> {
    fn on_event(&mut self, event: &PlatformEvent<'_>, received: Nanos) {
        self.core.event(event, received, self.end);
    }

    fn take_requests(&mut self, out: &mut dyn NativeWindows) {
        self.core.requests(out);
    }

    fn header_moment(
        &mut self,
        out: &mut dyn NativeWindows,
        window: NativeWindowId,
        moment: HeaderMoment,
    ) {
        self.core.header_moment(out, window, moment);
    }

    fn header_pointer(
        &mut self,
        out: &mut dyn NativeWindows,
        window: NativeWindowId,
        at_px: Option<[f64; PAIR_PARTS]>,
    ) {
        self.core.header_pointer(out, window, at_px);
    }

    fn header_pressed(&mut self, out: &mut dyn NativeWindows, window: NativeWindowId) -> bool {
        let asked = self.core.header_pressed(out, window);
        self.closed_by_header(out, window, asked);
        asked != HeaderPress::Passed
    }

    fn header_released(&mut self, out: &mut dyn NativeWindows, window: NativeWindowId) {
        let asked = self.core.header_released(out, window);
        self.closed_by_header(out, window, asked);
    }

    fn header_second(
        &mut self,
        out: &mut dyn NativeWindows,
        window: NativeWindowId,
        down: bool,
    ) -> bool {
        self.core.header_second(out, window, down)
    }

    fn header_middle(
        &mut self,
        out: &mut dyn NativeWindows,
        window: NativeWindowId,
        down: bool,
    ) -> bool {
        self.core.header_middle(out, window, down)
    }

    fn header_touch(
        &mut self,
        out: &mut dyn NativeWindows,
        window: NativeWindowId,
        finger: u64,
        phase: TouchPhase,
        at_px: [f64; PAIR_PARTS],
    ) -> bool {
        let (taken, asked) = self.core.header_touch(out, window, finger, phase, at_px);
        self.closed_by_header(out, window, asked);
        taken
    }

    fn displays_notified(&mut self) {
        self.core.displays_dirty = true;
    }

    fn next_turn_due(&self) -> Option<Nanos> {
        self.core.next_turn_due()
    }

    fn now(&self) -> Nanos {
        self.core.now()
    }

    fn client(&self) -> Option<WindowClient> {
        Some(self.core.client())
    }

    fn leave_asked(&self) -> bool {
        self.core.leave_asked()
    }

    fn exiting(&mut self, out: &mut dyn NativeWindows) {
        self.core.close_and_finish(out);
        // A loop that never returns (iOS): the stop of the engine is waited for here, once the
        // windows are closed on this thread. Elsewhere the loop returns, and the facade stops the
        // engine after it.
        #[cfg(target_os = "ios")]
        self.end.stop_and_wait();
    }
}
