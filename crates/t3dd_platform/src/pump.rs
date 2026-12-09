//! The loop of the system's events, on the main thread (`docs/design/presentation.md` §3.6, §3.7,
//! §4; 16.17 (n) (3); `core.md` amendment 46 point 10): the code every realisation shares. It
//! receives each event, dated at its receipt, and writes it into the ring of the window or into
//! the table; between two turns it applies the requests of the other threads, reads the displays
//! again when an event may have changed them, and keeps the turns asked for the windows, the
//! nearest in one field. It runs no task of the engine: the main thread is attached in the role
//! `Main` and its inbox stays empty.
//!
//! **Nothing at rest**: no request, no turn asked, no event, no wake of the loop; no clock read.
//!
//! **One loop per engine, the lives of the module after it** (`presentation.md` amendment 22): the
//! loop keeps the main thread for the life of the engine; a module switched off closes its
//! windows through it, and a module switched on again hands it the state of its new life (its
//! table, its ring, its settings) by the link of the loop, which it takes at its next turn.

use core::num::NonZeroUsize;
use core::sync::atomic::Ordering;
use std::sync::Arc;

use t3dd_base::{MonotonicClock, Nanos, PERMILLE};
use t3dd_input::{InputKind, ProducerRing};
use t3dd_module::{EngineEnd, FactOutbox, OfferLease, TopicEmitter};
use t3dd_settings::FactValue;
use t3dd_tasks::{AttachedThread, DedicatedClass};

use crate::backend::{
    NativeWindowId, NativeWindows, PAIR, PlatformEvent, PumpHost, WheelUnit, WindowBackend,
    WindowError,
};
use crate::client::{PumpShared, Request, Sizes, WindowChange, WindowClient, WindowId, WindowSpec};
use crate::display::{DisplayChanges, DisplayKeeper};
use crate::facts;
use crate::settings::ClosePolicy;
use crate::translate::Translator;
use crate::window::{Described, SlotState, WindowTable, compact, flag, index_of};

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
/// it tells through, and its settings.
pub(crate) struct LifeState {
    pub(crate) client: WindowClient,
    pub(crate) producers: PumpProducers,
    pub(crate) outlets: PumpOutlets,
    pub(crate) settings: WindowSettings,
}

/// The loop given the main thread.
pub struct WindowPump {
    /// The attachment of the main thread, held for the life of the loop.
    _attached: Option<AttachedThread>,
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
            _attached: attached,
            backend,
            core: PumpCore::new(life, clock),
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
    /// leave as it starts (`core.md` amendment 46 point 10 (d)). A loop that leaves on a fault
    /// says so on its link: every client refuses then (`window.loop_failed`).
    ///
    /// # Errors
    ///
    /// What made the loop leave on a fault.
    pub fn run(self, end: &dyn EngineEnd) -> Result<(), WindowError> {
        let Self {
            _attached,
            backend,
            mut core,
        } = self;
        let link = Arc::clone(&core.shared.link);
        // The waker set, a fence, then the request to leave read: one of the two sides sees the
        // other (`LoopLink::ask_leave` stores, fences, then reads the waker).
        let _set = link.waker.set(backend.waker());
        core::sync::atomic::fence(Ordering::SeqCst);
        if link.leave.load(Ordering::SeqCst) {
            return Ok(());
        }
        let mut host = RunningHost {
            core: &mut core,
            end,
        };
        let ran = backend.run(&mut host);
        core.finish();
        drop(_attached);
        if ran.is_err() {
            link.failed.store(true, Ordering::Release);
        }
        ran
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
            #[cfg(any(test, all(feature = "conformance", debug_assertions)))]
            turn_writer: None,
            #[cfg(any(test, all(feature = "conformance", debug_assertions)))]
            due: Vec::with_capacity(settings.max.get()),
            shared,
        }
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
        // The state of a life replaced; that of the loop (its writer of turns) kept.
        #[cfg(any(test, all(feature = "conformance", debug_assertions)))]
        let writer = self.turn_writer.take();
        *self = Self::new(*next, self.clock);
        #[cfg(any(test, all(feature = "conformance", debug_assertions)))]
        {
            self.turn_writer = writer;
        }
        // The waker of the loop is the link's, which the new life shares: nothing to set.
    }

    /// Emits the event `topic` of the window `id`.
    fn tell(&self, topic: facts::Topic, id: WindowId, second: u64) {
        if let Some(emitter) = self.outlets.topics.get(topic.rank()) {
            emitter.emit(facts::window_words(id, second));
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

    /// An event of the system.
    fn event(&mut self, event: &PlatformEvent<'_>, at: Nanos, end: &dyn EngineEnd) {
        if !self.ended {
            self.start();
        }
        match *event {
            PlatformEvent::Key {
                window,
                code,
                down,
                repeat,
                synthetic,
            } => {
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
            PlatformEvent::Focus { window, focused } => self.focus(window, focused, at),
            PlatformEvent::Resized {
                window,
                size_px,
                minimized,
            } => {
                if let Some((slot, id)) = self.describe(window, |described| {
                    described.size_px = size_px;
                    // The state the system gives; a size of nothing where it gives none.
                    let minimized = minimized.unwrap_or(size_px == [0, 0]);
                    set_flag(&mut described.flags, flag::MINIMIZED, minimized);
                }) {
                    self.tell(facts::Topic::Resized, id, facts::pair(size_px));
                    self.note_place(slot);
                }
            }
            PlatformEvent::ScaleChanged { window, scale } => {
                self.describe(window, |described| described.scale = scale);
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
                        facts::pair(position_px.map(i32::cast_unsigned)),
                    );
                    self.note_place(slot);
                }
            }
            PlatformEvent::Occluded {
                window,
                occluded,
                minimized,
            } => {
                if let Some((_, id)) = self.describe(window, |described| {
                    set_flag(&mut described.flags, flag::OCCLUDED, occluded);
                    // Minimised only: an occlusion that ends says nothing of the state.
                    if minimized == Some(true) {
                        described.flags |= flag::MINIMIZED;
                    }
                }) {
                    self.tell(facts::Topic::OcclusionChanged, id, u64::from(occluded));
                }
                if !occluded {
                    self.displays_dirty = true;
                }
            }
            PlatformEvent::CloseRequested { window } => {
                if let Some((_, id)) = self.table.find(window) {
                    self.tell(facts::Topic::CloseRequested, id, 0);
                }
                // The engine stops in order while the loop goes on serving: its windows close by
                // the stop of the module, through this loop; never a wait here.
                if self.shared.close_stops.load(Ordering::Relaxed) {
                    end.ask_stop();
                }
            }
            PlatformEvent::Suspended | PlatformEvent::Resumed => {
                // The surfaces are the presentation's (presentation-L1): no surface yet.
            }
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

    /// A window took or lost the focus (amendment 8 point 44): its table updated, then the bit of
    /// the focus of the process written, then, for a loss, `focus_lost`.
    fn focus(&mut self, native: NativeWindowId, focused: bool, at: Nanos) {
        let Some((slot, id)) = self.table.find(native) else {
            return;
        };
        let any = self.table.set_focus(slot, focused);
        if let Some(described) = self.table.described_mut(slot) {
            self.shared.board.describe(slot, described, None);
        }
        let lost = (!focused).then(|| compact(id));
        self.translator.focus(self.producers.ring(), any, lost, at);
        self.tell(facts::Topic::FocusChanged, id, u64::from(focused));
    }

    /// The next life first, then the requests of the other threads, then (a) and (b) of the order
    /// of a passage.
    fn requests(&mut self, out: &mut dyn NativeWindows) {
        self.take_next_life(out);
        // A life ended before its first turn (its start cancelled) attaches nothing on the ring
        // it gives back.
        if !self.ended && !self.shared.close_all.load(Ordering::Relaxed) {
            self.start();
        }
        // Lowered before the queue is read, by an exchange, never a plain store, so that no
        // request is left without a wake. A client pushes, then raises the flag by an exchange.
        // If its raise comes after this lowering, it reads the flag down and wakes the loop
        // again. If it comes before, this exchange reads it (an exchange reads the last value
        // written) and acquires what the client wrote before, its request comprised, which the
        // reads of the queue below then see. No fence: on the machines of the engine an exchange
        // costs what a sequentially consistent store costs.
        let _raised = self.shared.wake_posted.swap(false, Ordering::SeqCst);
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
        self.tell(
            facts::Topic::WindowDisplayChanged,
            id,
            on_display.map_or(0, |key| key.0),
        );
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
    fn initial_size(&self) -> Option<[u32; PAIR]> {
        let display = self.displays.kept().first()?;
        let permille = u64::from(self.shared.size_permille.load(Ordering::Relaxed));
        let share =
            |side: u32| u32::try_from(u64::from(side) * permille / PERMILLE).unwrap_or(side);
        Some(display.size_px.map(share))
    }

    /// Creates the window `id`, its slot reserved by its client; what the system gave it is what
    /// the commands read.
    fn create(&mut self, id: WindowId, mut spec: WindowSpec, out: &mut dyn NativeWindows) {
        if self.displays_dirty {
            self.reread_displays(out);
        }
        // No display, or a display named that the list does not have: refused before anything
        // is taken from the list, the slot freed, its handle read as stale from now on.
        let refused =
            self.displays.kept().is_empty() || !spec.mode.names_one_of(self.displays.kept());
        let made = if refused {
            Err(())
        } else {
            if spec.size_px.is_none() {
                spec.size_px = self.initial_size();
            }
            out.create(&spec).map_err(drop)
        };
        match made {
            Ok(created)
                if self
                    .shared
                    .board
                    .move_state(id, SlotState::Asked, SlotState::Open) =>
            {
                let mut flags = flag::VISIBLE;
                set_flag(&mut flags, flag::IME, spec.ime);
                set_flag(&mut flags, flag::DECORATED, spec.decorations);
                let mut described = Described {
                    size_px: created.size_px,
                    position_px: created.position_px,
                    scale: created.scale,
                    flags,
                    holders: 1,
                    ..Described::default()
                };
                set_flag(
                    &mut described.flags,
                    flag::MINIMIZED,
                    created.minimized.unwrap_or(created.size_px == [0, 0]),
                );
                described.set_mode(spec.mode);
                let slot = index_of(id);
                self.table.open(id, created.id, described);
                let key = out.display_of(created.id);
                self.table.set_display(slot, key, self.displays.kept());
                if let Some(described) = self.table.described_mut(slot) {
                    self.shared
                        .board
                        .describe(slot, described, Some(&spec.title));
                }
                self.tell(facts::Topic::Created, id, 0);
            }
            Ok(created) => out.destroy(created.id),
            Err(()) => {
                self.shared.counts.refused.fetch_add(1, Ordering::Relaxed);
                self.shared.board.free(id);
            }
        }
    }

    /// Changes the window `id`, every change of one request in order; what the system did comes
    /// back by its events.
    fn change(&mut self, id: WindowId, changes: &[WindowChange], out: &mut dyn NativeWindows) {
        let Some((slot, native)) = self.table.native_of(id) else {
            return;
        };
        let Some(described) = self.table.described_mut(slot) else {
            return;
        };
        // Every change applied to one description, written to the board once when the system
        // took one, then told.
        let mut applied = false;
        let mut title = None;
        let mut visible = None;
        let mut mode_changed = false;
        for change in changes {
            // A mode on a display the list does not have is refused here: never written as done.
            if let WindowChange::Mode(mode) = change
                && !mode.names_one_of(self.displays.kept())
            {
                continue;
            }
            if out.change(native, change).is_err() {
                continue;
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
                    set_flag(&mut described.flags, flag::VISIBLE, *on);
                    visible = Some(*on);
                }
                WindowChange::Minimized(on) => {
                    set_flag(&mut described.flags, flag::MINIMIZED, *on);
                }
                WindowChange::Maximized(on) => {
                    set_flag(&mut described.flags, flag::MAXIMIZED, *on);
                }
                WindowChange::Mode(mode) => {
                    described.set_mode(*mode);
                    mode_changed = true;
                }
                WindowChange::Size(_)
                | WindowChange::Position(_)
                | WindowChange::Focus
                | WindowChange::Attention(_) => {}
            }
        }
        if applied {
            self.shared.board.describe(slot, described, title);
        }
        if let Some(on) = visible {
            self.tell(facts::Topic::VisibilityChanged, id, u64::from(on));
        }
        if mode_changed {
            self.tell(facts::Topic::ModeChanged, id, 0);
        }
    }

    /// Closes the window `id`: its surface first (the presentation's, from `presentation-L1`),
    /// then its window of the system, destroyed on this thread; its slot freed under a new
    /// generation.
    fn close(&mut self, id: WindowId, out: &mut dyn NativeWindows) {
        if !self
            .shared
            .board
            .move_state(id, SlotState::Open, SlotState::Closing)
        {
            return;
        }
        let was_focused = self.table.is_focused(id);
        if let Some(native) = self.table.close(id) {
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
    }

    /// Closes every window: the module `window` stops. Nothing allocated: one window after the
    /// other, in the order of the slots.
    fn close_all(&mut self, out: &mut dyn NativeWindows) {
        while let Some(id) = self.table.first_open() {
            self.close(id, out);
            // A window the board no longer says open: its window of the system destroyed all the
            // same, never left behind, never looped on.
            if let Some(native) = self.table.close(id) {
                out.destroy(native);
            }
        }
    }
}

/// Applies the settings of a life the loop reads on the board it shares with the commands.
pub(crate) fn apply_settings(shared: &PumpShared, settings: &WindowSettings) {
    shared.displays.set_read_retries(settings.read_retries);
    shared.apply_base(settings.close_policy, settings.initial_size_permille);
    shared.set_pixels_per_line(settings.pixels_per_line);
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

impl PumpHost for RunningHost<'_> {
    fn on_event(&mut self, event: &PlatformEvent<'_>, received: Nanos) {
        self.core.event(event, received, self.end);
    }

    fn take_requests(&mut self, out: &mut dyn NativeWindows) {
        self.core.requests(out);
    }

    fn next_turn_due(&self) -> Option<Nanos> {
        self.core.table.nearest()
    }

    fn now(&self) -> Nanos {
        self.core.clock.now()
    }

    fn leave_asked(&self) -> bool {
        self.core.shared.link.leave.load(Ordering::Acquire)
    }

    fn exiting(&mut self, out: &mut dyn NativeWindows) {
        self.core.close_all(out);
        self.core.finish();
        // A loop that never returns (iOS): the stop of the engine is waited for here, once the
        // windows are closed on this thread. Elsewhere the loop returns, and the facade stops the
        // engine after it.
        #[cfg(target_os = "ios")]
        self.end.stop_and_wait();
    }
}
