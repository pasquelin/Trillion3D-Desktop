//! The loop of the editor, on the main thread, in the host of the engine
//! (docs/specs/P3-rendu-3d-editeur-et-personnages/356-editeur-fenetre-principale/001-editeur-fenetre-principale.md).
//!
//! The conductor of the engine runs on a thread of its own; the main thread goes to the loop the
//! module `window` asks of its realisation ([`WINDOW`]): that of `t3dd_platform`, between which and
//! the module the editor stands ([`Hosted`]). It hears the events of its windows, makes its windows
//! and serves its turn after the requests of the module, to which it tells the state of its main
//! window. That one is the editor's, lent to the module, so that the modules that present make their
//! surface on it, on this thread; its palettes, its menus and its bubbles are children the editor
//! asks of the same loop.
//!
//! The editor outlives its engine: the module asks its loop to leave once the engine stopped, and
//! the editor goes on without it, as when its host does not start, on its own registry of commands
//! ([`crate::session::Host::go_on_alone`]); it leaves when the person closes it.

use std::cell::RefCell;
use std::sync::Arc;
use std::sync::mpsc::{Receiver, RecvTimeoutError, Sender, channel};
use std::time::{Duration, Instant};

use t3dd_base::{MonotonicClock, NanoDuration, Nanos};
use t3dd_engine::MainThreadEngine;
use t3dd_math::PAIR_PARTS;
use t3dd_platform::winit_backend::WinitBackend;
use t3dd_platform::{
    DisplayKey, DisplaySource, HeaderMoment, HeaderWindow, LoopWaker, NativeCreated,
    NativeWindowId, NativeWindows, PlatformEvent, PumpHost, WindowBackend, WindowChange,
    WindowEdge, WindowError, WindowFrame, WindowKeepAlive, WindowMode, WindowModule, WindowPlace,
    WindowSpec,
};

use super::{App, EngineWindow, JoinedHost, Wake, Woke};
use crate::desk::{Desk, LoopTurn, Pace};
use crate::input;
use crate::labels::{Label, Language};

/// The module `window` of the host of the editor: its realisation is the loop of the editor.
pub(crate) static WINDOW: WindowModule = WindowModule::new(editor_loop);

thread_local! {
    /// The loop and the editor the module takes to run them: given before the engine runs.
    static GIVEN: RefCell<Option<EditorLoop>> = const { RefCell::new(None) };
    /// The editor, once its loop left.
    static RAN: RefCell<Option<App>> = const { RefCell::new(None) };
    /// Held from the end of the loop of the editor to the end of its engine: what bounds it.
    static LAST_WAIT: RefCell<Option<Sender<()>>> = const { RefCell::new(None) };
}

/// Fixed (format): the thread that bounds the end of the engine.
const LAST_WAIT_THREAD: &str = "t3dd-editor-last-wait";

/// Fixed (structure): the code of a program ended before its engine was: not a clean end.
const NOT_ENDED: i32 = 1;

/// Bounds the end of the engine: past `bound` from now, the program ends without it, unless the
/// sender given is dropped before. The window is closed and what the person asked saved is written;
/// a task that reads a disk that does not answer would hold the program open for ever, out of sight.
fn end_within(bound: Duration) -> Option<Sender<()>> {
    let (ending, ended) = channel();
    std::thread::Builder::new()
        .name(LAST_WAIT_THREAD.to_owned())
        .spawn(move || {
            if runs_past(&ended, bound) {
                t3dd_base::say_error!(
                    "t3dd-editor: the engine did not end within {} ms: the program ends without it",
                    bound.as_millis()
                );
                t3dd_base::settle_errors(bound);
                std::process::exit(NOT_ENDED);
            }
        })
        .ok()
        .map(|_| ending)
}

/// Whether `bound` runs out before the other end of `ended` is dropped.
fn runs_past(ended: &Receiver<()>, bound: Duration) -> bool {
    ended.recv_timeout(bound) == Err(RecvTimeoutError::Timeout)
}

/// Runs `app` on the loop `backend`, `wakes` giving what other threads wake it for, until it closes:
/// by the module `window` of `engine`, which is stopped after it; alone without an engine, or when
/// the engine ended before its loop ran. The editor, to read how it ended, and what made the loop or
/// the engine fail.
pub(super) fn run(
    (backend, wakes): (WinitBackend, Receiver<Wake>),
    mut app: App,
    engine: Option<MainThreadEngine>,
) -> (Option<App>, Result<(), String>) {
    let alone = |editor: EditorLoop| {
        let ran = Box::new(editor)
            .run(&mut Alone(MonotonicClock::start()))
            .map_err(|error| format!("the loop of events: {error}"));
        (RAN.take(), ran)
    };
    app.lends_its_window = engine.is_some();
    let editor = EditorLoop {
        backend,
        app,
        wakes,
    };
    let Some(mut engine) = engine else {
        return alone(editor);
    };
    GIVEN.set(Some(editor));
    let ran = engine.run();
    let _report = engine.stop();
    LAST_WAIT.set(None);
    let ran = ran
        .map(drop)
        .map_err(|error| t3dd_engine::error_text(&error));
    match GIVEN.take() {
        // Never taken: the engine ended before its loop ran.
        Some(mut editor) => {
            editor.app.lends_its_window = false;
            // Its registry and its track ended with it: opened as without a host.
            let why = ran.err().unwrap_or_else(|| {
                let language = editor.app.options.language;
                let language = language.unwrap_or_else(Language::of_system);
                Label::EngineStopped.text(language).to_owned()
            });
            editor.app.joined = Some(JoinedHost::without_host(why, &editor.app.options));
            alone(editor)
        }
        None => (RAN.take(), ran),
    }
}

/// What the module `window` calls on the main thread to have its loop.
fn editor_loop() -> Result<Box<dyn WindowBackend>, WindowError> {
    #[cfg(test)]
    if let Some(given) = tests::GIVEN_LOOP.take() {
        return Ok(given);
    }
    let editor = GIVEN
        .take()
        .ok_or_else(|| refused("the loop of the editor runs once"))?;
    Ok(Box::new(editor))
}

/// The refusal of the editor of what is asked of its windows.
fn refused(why: &str) -> WindowError {
    WindowError::new(
        t3dd_platform::codes::SYSTEM_REFUSED,
        t3dd_base::message!("the editor holds its windows: {why}", why = why.to_owned()),
    )
}

/// The loop of the editor, as the module `window` runs it.
struct EditorLoop {
    backend: WinitBackend,
    app: App,
    wakes: Receiver<Wake>,
}

impl WindowBackend for EditorLoop {
    fn waker(&self) -> Arc<dyn LoopWaker> {
        self.backend.waker()
    }

    /// Not through the module, to which the editor lends its main window alone: it asks its
    /// palettes, its menus and its bubbles of the loop itself.
    fn floats_children(&self) -> bool {
        false
    }

    fn run(self: Box<Self>, host: &mut dyn PumpHost) -> Result<(), WindowError> {
        let Self {
            backend,
            mut app,
            wakes,
        } = *self;
        let ran = Box::new(backend).run(&mut Hosted {
            app: &mut app,
            host,
            desk: Desk::default(),
            wakes,
            lent: None,
            engine_gone: false,
            opens: false,
            leaves: false,
            pace: Pace::Rest,
            wait: Wait::Opening,
            begun: false,
            drawn: Vec::new(),
        });
        RAN.set(Some(app));
        ran
    }
}

/// The loop of the editor without an engine: no module is served.
struct Alone(MonotonicClock);

impl PumpHost for Alone {
    fn on_event(&mut self, _: &PlatformEvent<'_>, _: Nanos) {}

    fn take_requests(&mut self, _: &mut dyn NativeWindows) {}

    fn header_moment(&mut self, _: &mut dyn NativeWindows, _: NativeWindowId, _: HeaderMoment) {}

    fn header_pointer(
        &mut self,
        _: &mut dyn NativeWindows,
        _: NativeWindowId,
        _: Option<[f64; PAIR_PARTS]>,
    ) {
    }

    fn header_pressed(&mut self, _: &mut dyn NativeWindows, _: NativeWindowId) -> bool {
        false
    }

    fn header_released(&mut self, _: &mut dyn NativeWindows, _: NativeWindowId) {}

    fn header_second(&mut self, _: &mut dyn NativeWindows, _: NativeWindowId, _: bool) -> bool {
        false
    }

    fn displays_notified(&mut self) {}

    fn next_turn_due(&self) -> Option<Nanos> {
        None
    }

    fn now(&self) -> Nanos {
        self.0.now()
    }

    fn leave_asked(&self) -> bool {
        false
    }

    fn exiting(&mut self, _: &mut dyn NativeWindows) {}
}

/// How the loop waits since the turn before.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
enum Wait {
    /// There was none.
    Opening,
    /// It does not: images are asked one after another.
    Again,
    /// Until then, or an event.
    Until(Nanos),
    /// Until an event, a wake or an image asked of a window.
    Event,
}

/// The editor between its loop and the module `window`.
struct Hosted<'a> {
    app: &'a mut App,
    host: &'a mut dyn PumpHost,
    /// The windows of the system the editor holds.
    desk: Desk,
    wakes: Receiver<Wake>,
    /// The main window of the editor, once the module holds it.
    lent: Option<NativeWindowId>,
    /// Whether the engine was seen stopped.
    engine_gone: bool,
    /// Whether the system said the windows can be made: the editor opens at the end of the turn.
    opens: bool,
    /// Whether the editor leaves.
    leaves: bool,
    /// How the editor waits, as it last said.
    pace: Pace,
    wait: Wait,
    /// Whether the turn under way was told to the editor.
    begun: bool,
    /// The windows an image is asked of, the room kept from a turn to the next.
    drawn: Vec<NativeWindowId>,
}

impl Hosted<'_> {
    /// Tells the editor once that a turn begins, and what woke it.
    fn begin(&mut self) {
        if std::mem::replace(&mut self.begun, true) {
            return;
        }
        let woke = woke_by(self.wait, self.host.now());
        self.app.turn_begins(woke);
    }

    /// Plays `act` on the editor in a turn that lends it `natives`; at an event, none.
    fn turn(
        &mut self,
        natives: Option<&mut dyn NativeWindows>,
        act: impl FnOnce(&mut App, &LoopTurn<'_>),
    ) {
        let turn = match natives {
            Some(natives) => LoopTurn::lending(&self.desk, natives),
            None => LoopTurn::at_event(&self.desk),
        };
        act(&mut *self.app, &turn);
        let (leaves, pace) = turn.end();
        self.leaves |= leaves;
        if let Some(pace) = pace {
            self.pace = pace;
        }
    }
}

impl PumpHost for Hosted<'_> {
    /// The editor hears every event; the module the state of the window it holds.
    fn on_event(&mut self, event: &PlatformEvent<'_>, received: Nanos) {
        self.begin();
        self.desk.note(event);
        let Some(window) = event.window() else {
            // Never the raw motion of the mouse: the module is told the state of the window alone.
            if matches!(event, PlatformEvent::Resumed | PlatformEvent::Suspended) {
                self.opens |= *event == PlatformEvent::Resumed;
                self.host.on_event(event, received);
            }
            return;
        };
        if self.lent == Some(window) && says_the_state(event) {
            self.host.on_event(event, received);
        }
        self.turn(None, |app, turn| app.window_event(turn, window, event));
    }

    /// What came since the turn before first, then the images asked, the requests of the module and
    /// the turn of the editor, which says how the loop waits; what the editor asked of its windows
    /// done last, and the next turn of the module read then.
    fn take_requests(&mut self, out: &mut dyn NativeWindows) {
        self.begin();
        for id in self.desk.refresh(out) {
            self.turn(Some(&mut *out), |app, turn| app.window_moved(turn, id));
        }
        while let Ok(wake) = self.wakes.try_recv() {
            self.app.take_wake(wake);
        }
        let mut drawn = std::mem::take(&mut self.drawn);
        self.desk.take_redraws(&mut drawn);
        for window in drawn.drain(..) {
            let asked = PlatformEvent::RedrawRequested { window };
            self.turn(Some(&mut *out), |app, turn| {
                app.window_event(turn, window, &asked);
            });
        }
        self.drawn = drawn;
        let held = self
            .app
            .running
            .as_ref()
            .and_then(|running| running.engine_window.as_ref())
            .is_some_and(|window| window.id().is_some());
        self.host.take_requests(&mut Lending {
            natives: &mut *out,
            app: &mut *self.app,
            lent: &mut self.lent,
        });
        if let Some(running) = self.app.running.as_mut() {
            running.follow_lent(held, self.lent.is_some());
        }
        // Its track closes first, and its loop is asked to leave once all is stopped, a disk read
        // under way comprised: the editor waits for neither.
        let left = || {
            let running = self.app.running.as_ref();
            running.is_some_and(|running| running.host.left_by_engine())
        };
        if !self.engine_gone && (self.host.leave_asked() || left()) {
            self.engine_gone = true;
            self.app.go_on_alone();
        }
        if std::mem::take(&mut self.opens) {
            self.turn(Some(&mut *out), App::resumed);
        }
        if !self.leaves {
            self.turn(Some(&mut *out), App::about_to_wait);
        }
        self.desk.apply(out);
        self.wait = wait_of(
            self.pace,
            self.desk.redraws(),
            (self.host.now(), Instant::now()),
            self.host.next_turn_due(),
        );
        self.begun = false;
    }

    /// The row of the buttons at its new scale first, then the module.
    fn header_moment(
        &mut self,
        out: &mut dyn NativeWindows,
        window: NativeWindowId,
        moment: HeaderMoment,
    ) {
        if self.lent == Some(window) {
            self.app.ask_header_row();
            self.host.header_moment(
                &mut Lending {
                    natives: out,
                    app: &mut *self.app,
                    lent: &mut self.lent,
                },
                window,
                moment,
            );
        }
    }

    fn header_pointer(
        &mut self,
        out: &mut dyn NativeWindows,
        window: NativeWindowId,
        at_px: Option<[f64; PAIR_PARTS]>,
    ) {
        if self.lent == Some(window) && self.app.header_hears_pointer() {
            self.host.header_pointer(
                &mut Lending {
                    natives: out,
                    app: &mut *self.app,
                    lent: &mut self.lent,
                },
                window,
                at_px,
            );
        }
    }

    /// A press the header takes is a whole click on its ground for the editor (it closes a menu,
    /// ends an edit): the system keeps the release of the button that drags a window.
    fn header_pressed(&mut self, out: &mut dyn NativeWindows, window: NativeWindowId) -> bool {
        self.begin();
        let hears = self.app.header_hears_press();
        let served = hears
            && self.lent == Some(window)
            && self.host.header_pressed(
                &mut Lending {
                    natives: &mut *out,
                    app: &mut *self.app,
                    lent: &mut self.lent,
                },
                window,
            );
        let taken = served || (hears && self.app.drag_by_header(out, window));
        if taken {
            for event in click_on(window) {
                self.turn(None, |app, turn| app.window_event(turn, window, &event));
            }
        }
        taken
    }

    fn header_released(&mut self, out: &mut dyn NativeWindows, window: NativeWindowId) {
        if self.lent == Some(window) {
            self.host.header_released(
                &mut Lending {
                    natives: out,
                    app: &mut *self.app,
                    lent: &mut self.lent,
                },
                window,
            );
        }
    }

    fn header_second(
        &mut self,
        out: &mut dyn NativeWindows,
        window: NativeWindowId,
        down: bool,
    ) -> bool {
        self.lent == Some(window)
            && self.host.header_second(
                &mut Lending {
                    natives: out,
                    app: &mut *self.app,
                    lent: &mut self.lent,
                },
                window,
                down,
            )
    }

    fn displays_notified(&mut self) {
        self.host.displays_notified();
    }

    fn next_turn_due(&self) -> Option<Nanos> {
        match self.wait {
            Wait::Until(due) => Some(due),
            Wait::Again => Some(self.now()),
            Wait::Event if self.desk.redraws() => Some(self.now()),
            Wait::Opening | Wait::Event => None,
        }
    }

    fn now(&self) -> Nanos {
        self.host.now()
    }

    /// The editor alone leaves: the module that asks it stopped, and the editor goes on.
    fn leave_asked(&self) -> bool {
        self.leaves
    }

    /// The editor closes first, its files written while the engine still serves; then the module
    /// lets go of the window, which the surfaces made on it kept open until here.
    fn exiting(&mut self, out: &mut dyn NativeWindows) {
        self.turn(Some(&mut *out), App::exiting);
        if self.app.lends_its_window {
            let bound = self.app.end_bound.unwrap_or_else(|| {
                crate::engine_host::stop_bound((None, Some(self.app.options.host_stop_margin_ms())))
            });
            LAST_WAIT.set(end_within(bound));
        }
        self.host.exiting(&mut Lending {
            natives: &mut *out,
            app: &mut *self.app,
            lent: &mut self.lent,
        });
        self.desk.apply(out);
    }
}

/// What woke the loop at `now`, that waited as `wait`.
fn woke_by(wait: Wait, now: Nanos) -> Woke {
    match wait {
        Wait::Opening => Woke::Opening,
        Wait::Again => Woke::Again,
        Wait::Until(due) if now >= due => Woke::Time,
        Wait::Until(_) | Wait::Event => Woke::Event,
    }
}

/// How the loop waits for an editor that waits as `pace`, an image of one of its windows asked
/// (`drawn`), and a module whose next turn is `module`: the sooner of the two, `clock` reading the
/// same moment on the clock of the engine and on the system's.
fn wait_of(pace: Pace, drawn: bool, (now, clock): (Nanos, Instant), module: Option<Nanos>) -> Wait {
    let own = match pace {
        Pace::Again => return Wait::Again,
        _ if drawn => return Wait::Event,
        Pace::Rest => None,
        Pace::Until(at) => {
            let ahead = NanoDuration::from_duration(at.saturating_duration_since(clock));
            Some(now.saturating_add(ahead))
        }
    };
    own.into_iter()
        .chain(module)
        .min()
        .map_or(Wait::Event, Wait::Until)
}

/// Whether the module reads `event` of the window it holds: its size, its scale, its place, its
/// focus, whether it is seen. Its keys, its pointer and its closing stay the editor's.
fn says_the_state(event: &PlatformEvent<'_>) -> bool {
    matches!(
        event,
        PlatformEvent::Resized { .. }
            | PlatformEvent::ScaleChanged { .. }
            | PlatformEvent::Moved { .. }
            | PlatformEvent::Focus { .. }
            | PlatformEvent::Occluded { .. }
    )
}

/// The press and the release of the main button on `window`.
fn click_on(window: NativeWindowId) -> [PlatformEvent<'static>; PAIR_PARTS] {
    [true, false].map(|down| PlatformEvent::MouseButton {
        window,
        button: input::LEFT_BUTTON,
        down,
    })
}

/// The windows of the system lent to the module for the length of a call: the main window of the
/// editor alone.
struct Lending<'a> {
    natives: &'a mut dyn NativeWindows,
    app: &'a mut App,
    lent: &'a mut Option<NativeWindowId>,
}

impl Lending<'_> {
    /// The main window, when it is the one the module knows by `id`.
    fn lent(&self, id: NativeWindowId) -> Option<NativeWindowId> {
        self.lent.filter(|lent| *lent == id)
    }
}

impl NativeWindows for Lending<'_> {
    /// The main window of the editor, which it asks once open ([`super::engine_window`]); it holds
    /// it at one place at a time.
    fn create(
        &mut self,
        spec: &WindowSpec,
        _: Option<NativeWindowId>,
    ) -> Result<NativeCreated, WindowError> {
        if self.lent.is_some() || !EngineWindow::asks_it(spec) {
            return Err(refused("it lends its main window alone"));
        }
        let created = self
            .app
            .running
            .as_ref()
            .map(|running| running.window.created())
            .ok_or_else(|| refused("its main window is not open"))?;
        *self.lent = Some(created.id);
        Ok(created)
    }

    /// What its header asks: the full screen, the size of the screen, the window put away. The rest
    /// (its title, its size, its place) is the editor's own.
    fn change(&mut self, id: NativeWindowId, change: &WindowChange) -> Result<(), WindowError> {
        let id = self.lent(id).ok_or_else(|| refused("this is not one"))?;
        match change {
            WindowChange::Mode(WindowMode::Windowed | WindowMode::Borderless { display: None })
            | WindowChange::Maximized(_)
            | WindowChange::Minimized(_) => self.natives.change(id, change),
            _ => Err(refused("its own commands change them")),
        }
    }

    /// The module lets go of the window, which stays open: the editor alone closes it.
    fn destroy(&mut self, id: NativeWindowId) {
        if self.lent(id).is_none() {
            return;
        }
        *self.lent = None;
        if let Some(window) = self
            .app
            .running
            .as_mut()
            .and_then(|running| running.engine_window.as_mut())
        {
            window.let_go();
        }
    }

    fn keep_alive(&mut self, id: NativeWindowId) -> Option<WindowKeepAlive> {
        let id = self.lent(id)?;
        self.natives.keep_alive(id)
    }

    fn display_of(&mut self, id: NativeWindowId) -> Option<DisplayKey> {
        let id = self.lent(id)?;
        self.natives.display_of(id)
    }

    fn header_window(&mut self, id: NativeWindowId) -> Option<&dyn HeaderWindow> {
        let id = self.lent(id)?;
        self.natives.header_window(id)
    }

    fn hear_motions(&mut self, on: bool) {
        self.natives.hear_motions(on);
    }

    fn frame_of(&mut self, id: NativeWindowId) -> Option<WindowFrame> {
        let id = self.lent(id)?;
        self.natives.frame_of(id)
    }

    fn place_of(&mut self, id: NativeWindowId) -> Option<WindowPlace> {
        let id = self.lent(id)?;
        self.natives.place_of(id)
    }

    fn drag(&mut self, id: NativeWindowId) -> Result<(), WindowError> {
        let id = self.lent(id).ok_or_else(|| refused("this is not one"))?;
        self.natives.drag(id)
    }

    fn drag_edge(&mut self, id: NativeWindowId, edge: WindowEdge) -> Result<(), WindowError> {
        let id = self.lent(id).ok_or_else(|| refused("this is not one"))?;
        self.natives.drag_edge(id, edge)
    }

    fn window_menu(
        &mut self,
        id: NativeWindowId,
        at_px: [f64; PAIR_PARTS],
    ) -> Result<(), WindowError> {
        let id = self.lent(id).ok_or_else(|| refused("this is not one"))?;
        self.natives.window_menu(id, at_px)
    }

    fn window_menu_on_release(&self) -> bool {
        self.natives.window_menu_on_release()
    }

    fn displays(&mut self) -> &mut dyn DisplaySource {
        self.natives.displays()
    }
}

#[cfg(test)]
pub(crate) mod tests {
    use super::*;
    use crate::app::{EventsLog, first_host_bound};
    use crate::command::Action;
    use crate::engine_host::{
        EDITOR_BESIDE, EngineHostLink, HostStart, HostWake, Served, arguments,
    };
    use crate::engine_settings::EngineSettings;
    use crate::session::{Host, StepRate};
    use crate::swarm::{BASE_ENTITIES, Swarm};
    use crate::test_kit::{box_made, chosen, host_turn, played, until};
    use t3dd_base::test_support::TEST_WAIT_LIMIT;
    use t3dd_platform::conformance::{NativeLog, ReferenceBackend, one_display};

    thread_local! {
        /// The loop a test gives the module in place of the one of the editor, on its thread.
        pub(super) static GIVEN_LOOP: RefCell<Option<Box<dyn WindowBackend>>> =
            const { RefCell::new(None) };
    }

    /// The host of the editor started beside the conductor on the project of `folder`, with the
    /// facts and the arguments `more`.
    fn beside(folder: &crate::test_kit::HostTestFolder, more: &[&str]) -> (EngineHostLink, Served) {
        let mut given = folder.facts();
        given.extend(more.iter().map(|word| (*word).to_owned()));
        HostStart::begin(
            arguments(&folder.project(), &[], &given),
            (TEST_WAIT_LIMIT, TEST_WAIT_LIMIT),
            &crate::engine_settings::FOLLOWED,
            (HostWake::new(), EDITOR_BESIDE),
        )
        .join(TEST_WAIT_LIMIT)
        .unwrap_or_else(|absent| panic!("the host starts: {}", absent.why))
    }

    /// What `act` gives on the side of the editor, on a thread of its own, once the module `window`
    /// holds the main window under a header of the editor's, in a host started with `more`: this
    /// thread runs the loop meanwhile, as the main one does. The host then stopped, no thread left.
    pub(crate) fn beside_the_conductor<T: Send + 'static>(
        more: &[&str],
        act: impl FnOnce(&mut EngineHostLink, t3dd_platform::WindowId) -> T + Send + 'static,
    ) -> T {
        let mut turn = host_turn();
        let folder = turn.alone();
        let (mut link, mut served) = beside(&folder, more);
        let mut engine = served
            .engine
            .take()
            .unwrap_or_else(|| panic!("the conductor runs on a thread of its own"));
        let opener = served
            .track
            .take()
            .unwrap_or_else(|| panic!("the editor opens its track"));
        let (backend, _events, _passages) =
            ReferenceBackend::new(NativeLog::default(), vec![one_display()]);
        GIVEN_LOOP.set(Some(Box::new(backend)));
        let editor = std::thread::spawn(move || {
            let limits = crate::session::track_limits_of_any_rate()?;
            let (registry, held) = opener.open(&limits, link.wake())?;
            let track = registry.program_track();
            let mut window = EngineWindow::new(link.source_beside()?, true);
            let mut refused = Vec::new();
            let _came = until(|| {
                refused.extend(window.follow());
                window.id().is_some()
            });
            // The loop is asked to leave even when `act` fails: this thread waits for it.
            let acted = window.id().map(|id| {
                std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| act(&mut link, id)))
            });
            // This host ends here, its folder with it: nothing to put back for another test.
            link.keep_what_a_test_wrote();
            drop(window);
            held.close();
            // Its source outlives the call: closed once the engine stopped.
            let (commands, mut stops) = link.source_beside()?;
            let _asked = stops.call(
                &commands,
                t3dd_command::CallRequest::json("engine.stop", "{}"),
            );
            let ended = link.stop_within(TEST_WAIT_LIMIT);
            Ok::<_, String>((track, acted, refused, ended, (commands, stops)))
        });
        let ran = engine.run();
        let seen = editor
            .join()
            .unwrap_or_else(|_| panic!("the thread of the editor ends"));
        let report = engine.stop();
        drop(served);
        assert!(ran.is_ok(), "the loop ran: {:?}", ran.err());
        let (track, acted, refused, ended, (commands, stops)) =
            seen.unwrap_or_else(|why| panic!("{why}"));
        let _closed = stops.close(&commands);
        assert!(track.is_some_and(|track| track != t3dd_base::TrackId::MAIN));
        assert!(ended, "the bridge ends");
        assert_eq!(report.stop.map(|stop| stop.threads_left), Some(0));
        match acted {
            Some(Ok(given)) => given,
            Some(Err(failed)) => std::panic::resume_unwind(failed),
            None => panic!("the module holds the window: {refused:?}"),
        }
    }

    /// The editor and the conductor in one host: the main thread runs the loop the module `window`
    /// was given, the module holds the main window the editor asks, and the editor holds its own
    /// track meanwhile; the stop leaves no thread. The commands of the header answer for that
    /// window. Faults posed: the window asked once only, before the module runs → never held; the
    /// track of the editor left the main one → the start refused; `system_ui` declared alone → its
    /// commands unknown.
    #[test]
    fn the_module_window_holds_the_main_window_beside_the_conductor() {
        let answers = beside_the_conductor(&[], |link, window| {
            let of_window = format!(r#"{{"window":"{window}"}}"#);
            let (commands, mut source) = link.source_beside()?;
            let answers = [
                ("system_ui.status", "{}"),
                ("system_ui.buttons.get", of_window.as_str()),
                ("system_ui.buttons.set", of_window.as_str()),
                ("system_ui.header.get", of_window.as_str()),
            ]
            .map(|(name, args)| {
                let ticket = source.call(&commands, t3dd_command::CallRequest::json(name, args));
                let mut answer = match ticket {
                    t3dd_command::CallTicket::Ready(envelope) => Some(envelope),
                    t3dd_command::CallTicket::Queued(_) => None,
                };
                let _came = until(|| {
                    if answer.is_none() {
                        answer = source.next_answer(&commands);
                    }
                    answer.is_some()
                });
                (
                    name,
                    answer.map(|envelope| envelope.error.map(|why| why.to_string())),
                )
            });
            let _closed = source.close(&commands);
            Ok::<_, String>(answers)
        });
        for (name, answer) in answers.unwrap_or_else(|why| panic!("{why}")) {
            assert_eq!(answer, Some(None), "{name} answers");
        }
    }

    /// With the module `window` switched off at the start, the editor has a host that serves its
    /// settings alone, whose main track it holds: it runs its own loop. Fault posed: the engine
    /// given all the same → the loop of the editor never runs.
    #[test]
    fn without_the_module_window_the_host_serves_the_settings_alone() {
        let mut turn = host_turn();
        let folder = turn.alone();
        let (link, served) = beside(&folder, &["--set=module.window.initial_state=off"]);
        assert!(served.engine.is_none());
        assert!(served.track.is_some());
        assert!(link.stop_within(TEST_WAIT_LIMIT));
    }

    /// The engine stops under the editor open: the call that waited is answered, the world and what
    /// is not saved stay, and the commands of the editor, its saving and its closing among them, are
    /// played again, on its own registry. Fault posed: the registry of the engine kept → every
    /// command refused, the window never closed.
    #[test]
    fn the_editor_plays_its_commands_once_its_engine_stopped() {
        const RATE_HZ: u32 = 60;
        let mut turn = host_turn();
        let folder = turn.alone();
        // The folder of the time of a session, where the entry point opens.
        let facts = folder.facts_with_runtime();
        let runtime: Vec<&str> = facts.last().map(String::as_str).into_iter().collect();
        let (mut link, mut served) = beside(&folder, &runtime);
        let (Some(engine), Some(opener)) = (served.engine.take(), served.track.take()) else {
            panic!("the editor is beside a conductor");
        };
        let settings = EngineSettings::of_host(Arc::clone(&served.follows));
        let swarm = Swarm::new(BASE_ENTITIES, Some(RATE_HZ))
            .unwrap_or_else(|error| panic!("a world: {error}"));
        let rate = StepRate {
            hz: RATE_HZ,
            follows_assumed: false,
        };
        let (mut host, mut session) =
            Host::open(swarm, (rate, settings), Some(opener), link.wake())
                .unwrap_or_else(|why| panic!("the session takes the track: {why}"));
        let made = box_made(&mut host, &mut session);
        assert!(host.play(Action::CreateBox, false).1.is_none(), "it waits");
        assert!(until(|| link.wake().link_open()), "a terminal reaches it");
        assert!(!host.left_by_engine());
        let _report = engine.stop();
        assert!(host.left_by_engine());
        link.leave_engine();
        assert!(until(|| !link.wake().link_open()), "no terminal any more");
        assert!(
            host.play(Action::CreateBox, false).1.is_some(),
            "the registry left refuses every command"
        );
        let alone = match host.leave_engine(link.wake()) {
            Ok(Some(alone)) => alone,
            Ok(None) => panic!("the track of the engine was held"),
            Err(why) => panic!("the editor makes its registry: {why}"),
        };
        let waited = host.answer().and_then(|envelope| envelope.error_code());
        assert_eq!(waited, Some(t3dd_command::codes::UNAVAILABLE));
        host.go_on_alone(&mut session, alone);
        assert_eq!(chosen(&session), made, "the world stays");
        assert!(session.editor.history.unsaved(), "what is to save too");
        assert_eq!(
            played(&mut host, &mut session, Action::CreateBox),
            Some(t3dd_command::Status::Done)
        );
        assert!(
            matches!(host.leave_engine(link.wake()), Ok(None)),
            "left once"
        );
        drop((host, session, served));
        assert!(link.stop_within(TEST_WAIT_LIMIT), "the bridge ends");
    }

    /// A first host on another project than the one of the editor, whose engine waits for the loop to
    /// run, answers no call: the next one starts without waiting for an answer. Fault posed: its
    /// budget asked all the same → the whole wait spent at the launch.
    #[test]
    fn an_engine_not_run_yet_is_asked_nothing_before_another_starts() {
        let mut turn = host_turn();
        let folder = turn.alone();
        let (link, mut served) = beside(&folder, &[]);
        let mut joined = JoinedHost {
            settings: EngineSettings::of_host(Arc::clone(&served.follows)),
            link: Some(link),
            end: None,
            track: served.track.take(),
            engine: served.engine.take(),
        };
        assert!(joined.engine.is_some(), "beside a conductor");
        let asked = Instant::now();
        let bound = first_host_bound(&mut joined, TEST_WAIT_LIMIT, &mut EventsLog::off());
        assert!(asked.elapsed() < TEST_WAIT_LIMIT, "nothing waited for");
        assert!(bound > Duration::ZERO);
        drop(served);
        let ended = joined
            .link
            .is_some_and(|link| link.stop_within(TEST_WAIT_LIMIT));
        assert!(ended, "the bridge ends");
        drop(joined.engine);
    }

    /// The module lets go of the window (a program destroys it): the editor asks it again at its next
    /// look. Fault posed: asked only once a module starts → the header served no more.
    #[test]
    fn a_window_let_go_is_asked_again() {
        let ids = beside_the_conductor(&[], |link, _| {
            let mut window = EngineWindow::new(link.source_beside()?, true);
            let mut held = || {
                let _came = until(|| {
                    let _why = window.follow();
                    window.id().is_some()
                });
                let id = window.id();
                window.let_go();
                id
            };
            Ok::<_, String>([held(), held()])
        });
        let [first, again] = ids.unwrap_or_else(|why| panic!("{why}"));
        assert!(first.is_some() && again.is_some(), "{first:?} {again:?}");
        assert_ne!(first, again);
    }

    /// The end of the engine is bounded: past it, the program ends; an engine ended before lets the
    /// wait go. Fault posed: no bound → a disk that does not answer keeps the program open.
    #[test]
    fn the_end_of_the_engine_is_bounded() {
        let (ending, ended) = channel();
        assert!(runs_past(&ended, Duration::ZERO), "still ending");
        drop(ending);
        assert!(!runs_past(&ended, TEST_WAIT_LIMIT), "ended");
    }

    /// Fixed (test): the window of these tests.
    const WINDOW_ID: NativeWindowId = NativeWindowId(7);

    /// The loop wakes at the sooner of the turn of the module and of the editor's, and never waits
    /// while the editor asks for images; it says what woke it. Fault posed: the turn of the module
    /// put in place of the editor's → a due of the editor missed.
    #[test]
    fn the_loop_waits_for_the_sooner_turn() {
        let (now, clock) = (Nanos(1_000), Instant::now());
        let (soon, late) = (Duration::from_nanos(1), Duration::from_nanos(5));
        let at = |ahead: Duration| now.saturating_add(NanoDuration::from_duration(ahead));
        let wait = |pace, module| wait_of(pace, false, (now, clock), module);
        assert_eq!(wait(Pace::Again, Some(at(soon))), Wait::Again);
        assert_eq!(wait(Pace::Rest, None), Wait::Event);
        assert_eq!(wait(Pace::Rest, Some(at(late))), Wait::Until(at(late)));
        for (editor, module) in [(soon, late), (late, soon)] {
            assert_eq!(
                wait(Pace::Until(clock + editor), Some(at(module))),
                Wait::Until(at(soon))
            );
        }
        let drawn = wait_of(Pace::Rest, true, (now, clock), Some(at(late)));
        assert_eq!(drawn, Wait::Event);
        assert_eq!(woke_by(Wait::Until(at(soon)), now), Woke::Event);
        assert_eq!(woke_by(Wait::Until(at(soon)), at(soon)), Woke::Time);
        assert_eq!(woke_by(Wait::Again, now), Woke::Again);
    }

    /// The module is told the state of the window, never the closing of it, which the editor may
    /// refuse, nor its keys. Faults posed: `CloseRequested` told → the module closes a window that
    /// asks to save; `Occluded` kept → a window given back stays hidden, and draws nothing.
    #[test]
    fn the_module_reads_the_state_of_the_window_alone() {
        let window = WINDOW_ID;
        for told in [
            PlatformEvent::Resized {
                window,
                size_px: [640, 480],
                minimized: Some(false),
            },
            PlatformEvent::Moved {
                window,
                position_px: [-3, 5],
            },
            PlatformEvent::Focus {
                window,
                focused: true,
                minimized: Some(false),
            },
            PlatformEvent::Occluded {
                window,
                occluded: false,
                minimized: Some(false),
            },
        ] {
            assert!(says_the_state(&told), "{told:?}");
        }
        let [press, release] = click_on(window);
        for kept in [
            PlatformEvent::CloseRequested { window },
            PlatformEvent::RedrawRequested { window },
            press,
            release,
        ] {
            assert!(!says_the_state(&kept), "{kept:?}");
        }
    }

    /// A press the header keeps is a press then a release for the editor: nothing stays held. Fault
    /// posed: the press alone → the button held once the window was dragged.
    #[test]
    fn a_press_the_header_keeps_is_a_whole_click_for_the_editor() {
        let held = click_on(WINDOW_ID).map(|event| match event {
            PlatformEvent::MouseButton { button, down, .. } => (button, down),
            _ => panic!("a button: {event:?}"),
        });
        assert_eq!(
            held,
            [(input::LEFT_BUTTON, true), (input::LEFT_BUTTON, false)]
        );
    }
}
