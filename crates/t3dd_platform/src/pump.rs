//! The loop of the system's events, on the main thread (`docs/design/presentation.md` §3.6, §3.7,
//! §4; 16.17 (n) (3); `core.md` amendment 46 point 10): the code every realisation shares. It
//! receives each event, dated at its receipt, and writes it into the ring of the window or into
//! the table; between two turns it applies the requests of the other threads, reads the displays
//! again when an event may have changed them, and keeps the turns asked for the windows, the
//! nearest in one field. It runs no task of the engine: the main thread is attached in the role
//! `Main` and its inbox stays empty.
//!
//! **Nothing at rest**: no request, no turn asked, no event, no wake of the loop; no clock read.

use core::num::NonZeroUsize;
use core::sync::atomic::Ordering;
use std::sync::Arc;

use t3dd_base::{MonotonicClock, Nanos};
use t3dd_input::{InputKind, ProducerRing};
use t3dd_module::{EngineEnd, FactOutbox, OfferLease, TopicEmitter};
use t3dd_settings::FactValue;
use t3dd_tasks::{AttachedThread, DedicatedClass};

use crate::backend::{
    NativeWindowId, NativeWindows, PAIR, PlatformEvent, PumpHost, PumpReport, WindowBackend,
    WindowError,
};
use crate::client::{
    PumpShared, Request, WindowChange, WindowClient, WindowId, WindowMode, WindowSpec,
};
use crate::display::{DisplayChanges, DisplayKeeper};
use crate::facts;
use crate::settings::ClosePolicy;
use crate::translate::Translator;
use crate::window::{Described, SlotState, WindowTable, compact, flag};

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
    /// `window.display.read_retries`.
    pub read_retries: u32,
    /// `window.close_policy`.
    pub close_policy: ClosePolicy,
    /// `window.initial_size_permille`.
    pub initial_size_permille: u16,
}

/// The ring of the window the loop writes: the lease of the offer of the module `input`, held for
/// the life of the loop and given back as it drops, or, in the tests, a ring of their own.
enum RingHold {
    Lease(OfferLease),
    #[cfg(any(test, feature = "conformance"))]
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
    #[cfg(any(test, feature = "conformance"))]
    pub fn of_ring(ring: ProducerRing) -> Self {
        Self {
            window: Some(RingHold::Ring(Box::new(ring))),
        }
    }

    /// The ring: the value of the lease converted, a test of its type.
    fn ring(&mut self) -> Option<&mut ProducerRing> {
        match self.window.as_mut()? {
            RingHold::Lease(lease) => lease.value_mut().downcast_mut::<ProducerRing>(),
            #[cfg(any(test, feature = "conformance"))]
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
    /// # Errors
    ///
    /// None today: a realisation that cannot run refuses in its own constructor.
    pub fn new(
        attached: Option<AttachedThread>,
        backend: Box<dyn WindowBackend>,
        producers: PumpProducers,
        client: &WindowClient,
        outlets: PumpOutlets,
        settings: &WindowSettings,
        clock: MonotonicClock,
    ) -> Result<WindowPump, WindowError> {
        Ok(Self {
            _attached: attached,
            backend,
            core: PumpCore::new(
                Arc::clone(&client.shared),
                producers,
                outlets,
                settings,
                clock,
            ),
        })
    }

    /// Puts the writer of the tests in place of the line of the hook of the main thread (16.17
    /// (n) (3)): behind the option of the tests only.
    #[cfg(any(test, feature = "conformance"))]
    pub fn write_turns_with(&mut self, writer: crate::conformance::CountingWriter) {
        self.core.turn_writer = Some(Box::new(writer));
    }

    /// Runs the loop until the engine asks it to leave, or the system ends it; `end` stops the
    /// engine from the loop (a window closed under `window.close_policy = stop`). Returns when the
    /// loop leaves; never on iOS and the Web, whose callback of exit closes the windows and waits
    /// for the stop of the engine. A request to leave received before the loop starts makes it
    /// leave as it starts (`core.md` amendment 46 point 10 (d)).
    ///
    /// # Errors
    ///
    /// What made the loop leave on a fault.
    pub fn run(self, end: &dyn EngineEnd) -> Result<PumpReport, WindowError> {
        let Self {
            _attached,
            backend,
            mut core,
        } = self;
        // The waker set before the request to leave is read: one of the two sides sees the other.
        let _set = core.shared.waker.set(backend.waker());
        if core.shared.leave.load(Ordering::SeqCst) {
            return Ok(core.report);
        }
        let mut host = RunningHost {
            core: &mut core,
            end,
        };
        let report = backend.run(&mut host)?;
        drop(_attached);
        Ok(report)
    }
}

/// The writer of the tests in place of the line of the hook of the main thread (16.17 (n) (3)):
/// called at (b) of the order of a passage for each window marked due; it counts those passages
/// itself, and gives the next time to ask, as a hook would.
#[cfg(any(test, feature = "conformance"))]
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
    /// Whether the devices of the window are attached and the displays read: the first passage.
    started: bool,
    report: PumpReport,
    #[cfg(any(test, feature = "conformance"))]
    pub(crate) turn_writer: Option<Box<dyn TurnWriter>>,
    #[cfg(any(test, feature = "conformance"))]
    due: Vec<WindowId>,
}

impl PumpCore {
    pub(crate) fn new(
        shared: Arc<PumpShared>,
        producers: PumpProducers,
        outlets: PumpOutlets,
        settings: &WindowSettings,
        clock: MonotonicClock,
    ) -> Self {
        shared.displays.set_read_retries(settings.read_retries);
        shared.close_stops.store(
            settings.close_policy == ClosePolicy::Stop,
            Ordering::Relaxed,
        );
        shared
            .size_permille
            .store(u32::from(settings.initial_size_permille), Ordering::Relaxed);
        Self {
            table: WindowTable::new(settings.max),
            displays: DisplayKeeper::new(settings.display_max),
            clock,
            producers,
            translator: Translator::attach(None, Nanos(0)),
            outlets,
            displays_dirty: true,
            started: false,
            report: PumpReport::default(),
            #[cfg(any(test, feature = "conformance"))]
            turn_writer: None,
            #[cfg(any(test, feature = "conformance"))]
            due: Vec::with_capacity(settings.max.get()),
            shared,
        }
    }

    /// The first passage: the devices of the window attached on its ring.
    fn start(&mut self) {
        if self.started {
            return;
        }
        self.started = true;
        let now = self.clock.now();
        self.translator = Translator::attach(self.producers.ring(), now);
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
        let written = *described;
        self.shared.board.describe(slot, &written);
        Some((slot, id))
    }

    /// An event of the system.
    fn event(&mut self, event: &PlatformEvent<'_>, at: Nanos, end: &dyn EngineEnd) {
        self.start();
        self.report.events += 1;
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
            PlatformEvent::Wheel { window, delta } => {
                let window = self.compact_of(window);
                self.translator
                    .motion(self.producers.ring(), window, InputKind::Wheel, delta, at);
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
            PlatformEvent::Resized { window, size_px } => {
                if let Some((_, id)) = self.describe(window, |described| {
                    described.size_px = size_px;
                    if size_px == [0, 0] {
                        described.flags |= flag::MINIMIZED;
                    }
                }) {
                    self.tell(facts::Topic::Resized, id, facts::pair(size_px));
                }
                self.displays_dirty = true;
            }
            PlatformEvent::ScaleChanged { window, scale } => {
                self.describe(window, |described| described.scale = scale);
                self.displays_dirty = true;
            }
            PlatformEvent::Moved {
                window,
                position_px,
            } => {
                if let Some((_, id)) =
                    self.describe(window, |described| described.position_px = position_px)
                {
                    self.tell(
                        facts::Topic::Moved,
                        id,
                        facts::pair(position_px.map(i32::cast_unsigned)),
                    );
                }
                self.displays_dirty = true;
            }
            PlatformEvent::Occluded { window, occluded } => {
                if let Some((_, id)) = self.describe(window, |described| {
                    if occluded {
                        described.flags |= flag::OCCLUDED;
                    } else {
                        described.flags &= !flag::OCCLUDED;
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
            let written = *described;
            self.shared.board.describe(slot, &written);
        }
        let lost = (!focused).then(|| compact(id));
        self.translator.focus(self.producers.ring(), any, lost, at);
        self.tell(facts::Topic::FocusChanged, id, u64::from(focused));
    }

    /// The requests of the other threads, then (a) and (b) of the order of a passage.
    fn requests(&mut self, out: &mut dyn NativeWindows) {
        self.start();
        // Lowered before the queue is read: a request pushed while it is read wakes the loop
        // again.
        self.shared.wake_posted.store(false, Ordering::Release);
        let mut applied = false;
        while let Some(request) = self.shared.requests.pop() {
            applied = true;
            match request {
                Request::Create { id, spec } => self.create(id, &spec, out),
                Request::Change { id, change } => self.change(id, &change, out),
                Request::Destroy { id } => self.close(id, out),
                Request::RereadDisplays => self.displays_dirty = true,
                #[cfg(any(test, feature = "conformance"))]
                Request::AskTurn { id, at } => self.table.ask_turn_at(id, Some(at)),
            }
        }
        if self.shared.close_all.swap(false, Ordering::AcqRel) {
            applied = true;
            self.close_all(out);
        }
        if applied {
            self.report.request_turns += 1;
            self.shared
                .counts
                .request_turns
                .fetch_add(1, Ordering::Relaxed);
        }
        if self.displays_dirty {
            self.displays_dirty = false;
            let changes = self.displays.reread(out.displays(), &self.shared.displays);
            if changes.any() {
                self.publish_displays(changes);
            }
        }
        // (a): the clock read only when a turn is kept.
        if self.table.nearest().is_some() {
            let now = self.clock.now();
            self.table.mark_due(now);
            // (b): the line of the hook — here, the writer of the tests.
            #[cfg(any(test, feature = "conformance"))]
            self.serve_due(now);
        }
    }

    /// (b) of the order of a passage, by the writer of the tests.
    #[cfg(any(test, feature = "conformance"))]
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
        let kept = self.displays.kept();
        if let Some(outbox) = &self.outlets.facts {
            for (name, value) in facts::display_facts(kept) {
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
            |side: u32| u32::try_from(u64::from(side) * permille / facts::PERMILLE).unwrap_or(side);
        Some(display.size_px.map(share))
    }

    /// Creates the window `id`, its slot reserved by its client.
    fn create(&mut self, id: WindowId, spec: &WindowSpec, out: &mut dyn NativeWindows) {
        if self.displays.kept().is_empty() && self.displays_dirty {
            self.displays_dirty = false;
            self.displays.reread(out.displays(), &self.shared.displays);
        }
        let mut spec = *spec;
        if spec.size_px.is_none() {
            spec.size_px = self.initial_size();
        }
        match out.create(&spec) {
            Ok(native)
                if self
                    .shared
                    .board
                    .move_state(id, SlotState::Asked, SlotState::Open) =>
            {
                let mut flags = flag::VISIBLE;
                if spec.ime {
                    flags |= flag::IME;
                }
                if !matches!(spec.mode, WindowMode::Windowed) {
                    flags |= flag::BORDERLESS;
                }
                let described = Described {
                    title: Some(spec.title),
                    size_px: spec.size_px.unwrap_or_default(),
                    scale: 1.0,
                    flags,
                    holders: 1,
                    ..Described::default()
                };
                self.table.open(id, native, described);
                if let Ok(slot) = usize::try_from(id.raw().index()) {
                    self.shared.board.describe(slot, &described);
                }
                self.tell(facts::Topic::Created, id, 0);
            }
            Ok(native) => out.destroy(native),
            Err(_refused) => {
                self.shared.counts.refused.fetch_add(1, Ordering::Relaxed);
                self.shared.board.free(id);
            }
        }
    }

    /// Changes the window `id`; what the system did comes back by its events.
    fn change(&mut self, id: WindowId, change: &WindowChange, out: &mut dyn NativeWindows) {
        let Some(native) = self.table.native_of(id) else {
            return;
        };
        if out.change(native, change).is_err() {
            return;
        }
        self.describe(native, |described| match *change {
            WindowChange::Title(title) => described.title = Some(title),
            WindowChange::Cursor(mode) => described.cursor = mode,
            WindowChange::Ime(on) => set_flag(&mut described.flags, flag::IME, on),
            WindowChange::Visible(on) => set_flag(&mut described.flags, flag::VISIBLE, on),
            WindowChange::Minimized(on) => set_flag(&mut described.flags, flag::MINIMIZED, on),
            WindowChange::Maximized(on) => set_flag(&mut described.flags, flag::MAXIMIZED, on),
            WindowChange::Mode(mode) => set_flag(
                &mut described.flags,
                flag::BORDERLESS,
                !matches!(mode, WindowMode::Windowed),
            ),
            WindowChange::Size(_)
            | WindowChange::Position(_)
            | WindowChange::Decorations(_)
            | WindowChange::Focus
            | WindowChange::Attention(_) => {}
        });
        match *change {
            WindowChange::Visible(on) => {
                self.tell(facts::Topic::VisibilityChanged, id, u64::from(on))
            }
            WindowChange::Mode(_) => self.tell(facts::Topic::ModeChanged, id, 0),
            _ => {}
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

    /// Closes every window: the module `window` stops.
    fn close_all(&mut self, out: &mut dyn NativeWindows) {
        let mut open = Vec::with_capacity(self.table_len());
        open.extend(self.table.open_ids());
        for id in open {
            self.close(id, out);
        }
    }

    /// The slots of the table.
    fn table_len(&self) -> usize {
        self.shared.board.len()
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
        self.core.shared.leave.load(Ordering::Acquire)
    }

    fn exiting(&mut self, out: &mut dyn NativeWindows) {
        self.core.close_all(out);
        // A loop that never returns (iOS, the Web): the stop of the engine is waited for here,
        // once the windows are closed on this thread. Elsewhere the loop returns, and the facade
        // stops the engine after it.
        #[cfg(target_os = "ios")]
        self.end.stop_and_wait();
    }
}
