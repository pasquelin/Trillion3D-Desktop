//! The loop of the editor, on the main thread, and the engine it serves
//! (docs/specs/P3-rendu-3d-editeur-et-personnages/356-editeur-fenetre-principale/001-editeur-fenetre-principale.md).
//!
//! The editor runs the loop of the system itself, from its opening to its close: a system gives a
//! program one such loop, and its windows live in it. The conductor of the engine runs on a thread
//! of its own; the loop its module `window` gives the main thread is not run, it is served at each
//! turn of the editor's ([`EngineTurns`]), after the events of its windows. The windows are the
//! editor's, lent to the module ([`LentWindows`]), so that the modules that present make their
//! surface on the main one, on this thread, and that `window.list` says them all.
//!
//! The editor outlives its engine: once one stopped, the editor goes on without it, as when its host
//! does not start, on its own registry of commands ([`crate::session::Host::go_on_alone`]), or serves
//! the engine of another project ([`super::engine_change`]). It leaves when the person closes it.

use std::sync::Arc;
use std::sync::mpsc::{Receiver, RecvTimeoutError, Sender, channel};
use std::time::{Duration, Instant};

use t3dd_base::{MonotonicClock, NanoDuration, Nanos};
use t3dd_engine::MainThreadEngine;
use t3dd_math::PAIR_PARTS;
use t3dd_module::EngineEnd as _;
use t3dd_platform::settings::WindowBaseSettings;
use t3dd_platform::winit_backend::WinitBackend;
use t3dd_platform::{
    HeaderMoment, LoopTraits, LoopWaker, NativeWindowId, NativeWindows, PlatformEvent, PumpHost,
    ServedPump, WindowBackend, WindowClient, WindowError, WindowModule,
};

use super::lent_windows::{LentWindows, refused};
use super::{App, EngineWindow, Wake, Woke};
use crate::desk::{Desk, LoopTurn, Pace};
use crate::input;

/// The module `window` of the host of the editor: the loop it gives the main thread is served by the
/// editor's, never run.
pub(crate) static WINDOW: WindowModule = WindowModule::new(editor_loop);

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
                t3dd_base::settle_lines(bound);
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
/// it serves `engine` meanwhile, then those of the projects opened after, the last one stopped after
/// it. The editor, to read how it ended, and what made the loop or the last engine fail.
pub(super) fn run(
    (backend, wakes): (WinitBackend, Receiver<Wake>),
    mut app: App,
    engine: Option<MainThreadEngine>,
) -> (App, Result<(), String>) {
    app.lends_its_window = engine.is_some();
    let module = Module::new(LoopTraits::of(&backend), engine);
    let mut hosted = Hosted::new(&mut app, module, wakes);
    let ran = Box::new(backend)
        .run(&mut hosted)
        .map_err(|error| format!("the loop of events: {error}"));
    let ended = hosted.module.finish();
    drop(hosted);
    (app, ran.and(ended))
}

/// The loop the module `window` is given: never asked for, the editor serving the module in its own.
fn editor_loop() -> Result<Box<dyn WindowBackend>, WindowError> {
    #[cfg(test)]
    if let Some(given) = tests::GIVEN_LOOP.take() {
        return Ok(given);
    }
    Err(refused("the editor runs the loop of the system itself"))
}

/// An engine, served at the turns of the loop of the editor: the loop its module `window` gave the
/// main thread, served until it leaves, then the end of the engine, never waited for.
struct EngineTurns {
    engine: MainThreadEngine,
    pump: Option<ServedPump>,
}

impl EngineTurns {
    /// Runs the conductor of `engine`, which wakes the loop by `waker` when it needs a turn.
    fn begin(mut engine: MainThreadEngine, waker: Arc<dyn LoopWaker>) -> Self {
        engine.begin(Box::new(move || waker.wake()));
        Self { engine, pump: None }
    }

    /// Serves the loop the module gave, on that of `traits`, when one waits.
    fn follow(&mut self, traits: &LoopTraits) {
        if self.pump.is_some() {
            return;
        }
        if let Some(run) = self.engine.take_loop() {
            match ServedPump::begin(run, traits) {
                Ok(pump) => self.pump = pump,
                Err(why) => self.engine.loop_left(Err(why)),
            }
        }
    }

    /// Whether the module, asked to leave, was let go of: its windows closed through `out`.
    fn leave_when_asked(&mut self, out: &mut dyn NativeWindows) -> bool {
        let Some(pump) = self.pump.take_if(|pump| pump.leave_asked()) else {
            return false;
        };
        self.engine.loop_left(pump.leave(out));
        true
    }

    /// What made the engine fail, if anything did; its end waited for when it is not over.
    fn fault(self) -> Option<String> {
        let ended = self.engine.finish_run();
        ended.err().map(|error| t3dd_engine::error_text(&error))
    }
}

/// What the loop of the editor serves: the engine of the project open, if one runs, and the clock of
/// the loop while none does.
pub(super) struct Module {
    turns: Option<EngineTurns>,
    traits: LoopTraits,
    clock: MonotonicClock,
    /// Why the last engine did not end well, until another takes its place.
    fault: Option<String>,
    /// Held from the end of the loop of the editor to the end of its engine: what bounds it.
    last_wait: Option<Sender<()>>,
}

impl Module {
    pub(super) fn new(traits: LoopTraits, engine: Option<MainThreadEngine>) -> Self {
        let mut module = Self {
            turns: None,
            traits,
            clock: MonotonicClock::start(),
            fault: None,
            last_wait: None,
        };
        module.serve_engine(engine);
        module
    }

    /// Serves `engine` from now on; the one before is over.
    pub(super) fn serve_engine(&mut self, engine: Option<MainThreadEngine>) {
        self.fault = None;
        self.turns = engine.map(|engine| EngineTurns::begin(engine, self.traits.waker()));
    }

    /// Whether no engine runs: one that is over is let go of, its fault kept, once its module was
    /// ([`Self::leave_when_asked`]), which closes its windows.
    pub(super) fn is_over(&mut self) -> bool {
        if let Some(turns) = self
            .turns
            .take_if(|turns| turns.pump.is_none() && turns.engine.over())
        {
            self.fault = turns.fault();
            crate::own_header::let_go();
        }
        self.turns.is_none()
    }

    /// Asks the engine to stop: nothing is waited for.
    pub(super) fn ask_stop(&self) {
        if let Some(turns) = &self.turns {
            turns.engine.ask_stop();
        }
    }

    /// Waits for the end of the engine once the loop of the editor ended, within the bound put as it
    /// closed; what made the last one fail.
    pub(super) fn finish(&mut self) -> Result<(), String> {
        if let Some(turns) = self.turns.take() {
            self.fault = turns.fault();
        }
        self.last_wait = None;
        self.fault.take().map_or(Ok(()), Err)
    }

    /// Takes the loop the module `window` gave, when one waits.
    pub(super) fn follow(&mut self) {
        if let Some(turns) = self.turns.as_mut() {
            turns.follow(&self.traits);
        }
    }

    /// Whether the module, asked to leave, was let go of: its windows closed through `out`.
    pub(super) fn leave_when_asked(&mut self, out: &mut dyn NativeWindows) -> bool {
        self.turns
            .as_mut()
            .is_some_and(|turns| turns.leave_when_asked(out))
    }

    /// Lets go of the module as the loop of the editor ends, its windows closed through `out`, and
    /// asks its engine to stop.
    pub(super) fn leave(&mut self, out: &mut dyn NativeWindows) {
        let Some(turns) = self.turns.as_mut() else {
            return;
        };
        match turns.pump.take() {
            Some(pump) => turns.engine.loop_left(pump.leave(out)),
            None => turns.engine.ask_stop(),
        }
    }

    /// Plays `act` on the module served, if one is.
    pub(super) fn serve<R>(&mut self, act: impl FnOnce(&mut dyn PumpHost) -> R) -> Option<R> {
        let EngineTurns { engine, pump } = self.turns.as_mut()?;
        let pump = pump.as_mut()?;
        Some(act(&mut pump.serve(&*engine)))
    }

    /// The module served, if one is, to read it.
    fn pump(&self) -> Option<&ServedPump> {
        self.turns.as_ref()?.pump.as_ref()
    }

    fn client(&self) -> Option<WindowClient> {
        self.pump().map(ServedPump::client)
    }

    /// `window.sight_settle_ms` of the engine served, its default when none is.
    fn sight_settle(&self) -> NanoDuration {
        self.client().map_or_else(
            || {
                let settles = WindowBaseSettings::default().sight_settle_ms;
                NanoDuration::from_millis(u64::from(settles))
            },
            |client| client.sight_settle(),
        )
    }

    fn next_turn_due(&self) -> Option<Nanos> {
        self.pump().and_then(ServedPump::next_turn_due)
    }

    /// The clock of the module served, else of the loop.
    pub(super) fn now(&self) -> Nanos {
        self.pump()
            .map_or_else(|| self.clock.now(), ServedPump::now)
    }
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
    module: Module,
    /// The windows of the system the editor holds.
    desk: Desk,
    wakes: Receiver<Wake>,
    /// Those windows, as the module `window` holds them.
    windows: LentWindows,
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

impl<'a> Hosted<'a> {
    fn new(app: &'a mut App, module: Module, wakes: Receiver<Wake>) -> Self {
        Self {
            app,
            module,
            desk: Desk::default(),
            wakes,
            windows: LentWindows::default(),
            engine_gone: false,
            opens: false,
            leaves: false,
            pace: Pace::Rest,
            wait: Wait::Opening,
            begun: false,
            drawn: Vec::new(),
        }
    }
}

impl Hosted<'_> {
    /// Tells the editor once that a turn begins, and what woke it.
    fn begin(&mut self) {
        if std::mem::replace(&mut self.begun, true) {
            return;
        }
        let woke = woke_by(self.wait, self.module.now());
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

    /// Plays `act` on the module, if one is served, the windows of the editor lent to it over those
    /// of the system `out`.
    fn lending<R>(
        &mut self,
        out: &mut dyn NativeWindows,
        act: impl FnOnce(&mut dyn PumpHost, &mut dyn NativeWindows) -> R,
    ) -> Option<R> {
        // Kept once the editor closed: the module lets go of its window after.
        if let Some(running) = self.app.running.as_ref() {
            self.windows.set_main(running.window.id());
        }
        let mut lending = self.windows.lending(&self.desk, out);
        self.module.serve(|host| act(host, &mut lending))
    }

    /// A press the header of `window` took, given to the editor as a whole click on its ground.
    fn header_clicked(&mut self, window: NativeWindowId) {
        for event in click_on(window) {
            self.turn(None, |app, turn| app.window_event(turn, window, &event));
        }
    }

    /// The button that closes, used in the header of `window`: as that of the system, the editor asks
    /// what to save.
    fn close_by_header(&mut self, window: NativeWindowId) {
        if self.windows.take_close_used() {
            let asked = PlatformEvent::CloseRequested { window };
            self.turn(None, |app, turn| app.window_event(turn, window, &asked));
        }
    }

    /// Lets go of the module once it asked to leave: its windows are the editor's alone again.
    fn leave_module(&mut self, out: &mut dyn NativeWindows) {
        let left = {
            let mut lending = self.windows.lending(&self.desk, out);
            self.module.leave_when_asked(&mut lending)
        };
        if left {
            self.windows = LentWindows::default();
        }
    }

    /// Follows the engine: one that stopped by itself leaves the editor alone, one asked to leave
    /// for another project is stopped, and the next one is served once it started.
    fn follow_engine(&mut self) {
        // Its track closes first, and its loop is asked to leave once all is stopped, a disk read
        // under way comprised: the editor waits for neither.
        let over = self.module.is_over();
        if !self.engine_gone {
            let running = self.app.running.as_ref();
            let left = running.is_some_and(|running| running.host.left_by_engine());
            let ended = over && self.app.lends_its_window;
            if left || ended {
                self.engine_gone = true;
                self.app.go_on_alone();
            }
        }
        if self.app.leave_for_another() {
            self.engine_gone = true;
            self.module.ask_stop();
        }
        if let Some(engine) = self.app.follow_change(over) {
            self.engine_gone = false;
            self.app.lends_its_window = engine.is_some();
            self.windows = LentWindows::default();
            self.module.serve_engine(engine);
            // A loop it gave before it was served woke nobody.
            self.module.follow();
        }
    }

    /// Tells the module the windows of the editor as this turn left them.
    fn lend(&mut self) {
        if self.engine_gone {
            return;
        }
        let (Some(client), Some(running)) = (self.module.client(), self.app.running.as_mut())
        else {
            return;
        };
        let main = running.engine_window.as_ref().and_then(EngineWindow::id);
        let refused = self.windows.follow(&self.desk, &client, main);
        running.note_not_lent(refused);
        if running.serve_system_tip(|window| self.windows.identity(window, main?).ok()) {
            client.wake_loop();
        }
    }
}

impl PumpHost for Hosted<'_> {
    /// The editor hears every event; the module the state of the window it holds.
    fn on_event(&mut self, event: &PlatformEvent<'_>, received: Nanos) {
        self.begin();
        self.desk.note(event);
        if let PlatformEvent::KeySigns { signs } = event {
            self.app.take_key_signs(signs);
        }
        let Some(window) = event.window() else {
            if let PlatformEvent::Motion {
                delta: [across, down],
            } = event
            {
                self.app.mouse_moved((*across, *down));
            }
            // Never the raw motion of the mouse: the module is told the state of the window alone.
            if matches!(event, PlatformEvent::Resumed | PlatformEvent::Suspended) {
                self.opens |= *event == PlatformEvent::Resumed;
                self.module.serve(|host| host.on_event(event, received));
            }
            return;
        };
        if self.windows.holds(window) && says_the_state(event) {
            self.module.serve(|host| host.on_event(event, received));
        }
        self.turn(None, |app, turn| app.window_event(turn, window, event));
    }

    /// What came since the turn before first, then the images asked, the requests of the module and
    /// the turn of the editor, which says how the loop waits; what the editor asked of its windows
    /// done last, and the next turn of the module read then.
    fn take_requests(&mut self, out: &mut dyn NativeWindows) {
        self.begin();
        let settles = self.module.sight_settle();
        self.desk.settle_sight(&mut *out, settles);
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
        self.module.follow();
        self.lending(&mut *out, |host, lent| host.take_requests(lent));
        let (windows, desk) = (&mut self.windows, &self.desk);
        self.module.serve(|host| windows.tell_focus(desk, host));
        let refused = self.windows.served();
        if let Some(running) = self.app.running.as_mut() {
            running.note_not_lent(refused);
            if self.windows.take_main_let_go()
                && let Some(window) = running.engine_window.as_mut()
            {
                window.let_go();
            }
            running.follow_lent(held, self.windows.main_is_lent());
        }
        // A window a program destroyed closes as by its button: the editor may keep it open.
        for window in self.windows.take_destroyed(&self.desk) {
            let asked = PlatformEvent::CloseRequested { window };
            self.turn(Some(&mut *out), |app, turn| {
                app.window_event(turn, window, &asked);
            });
        }
        self.leave_module(&mut *out);
        self.follow_engine();
        if std::mem::take(&mut self.opens) {
            self.turn(Some(&mut *out), App::resumed);
        }
        if !self.leaves {
            self.turn(Some(&mut *out), App::about_to_wait);
        }
        self.desk.apply(out);
        self.desk
            .serve_boxes(out, crate::own_header::service().as_deref());
        self.lend();
        self.wait = wait_of(
            self.pace
                .no_later(self.app.change_due())
                .no_later(self.desk.sight_due())
                .no_later(self.desk.boxes_due()),
            self.desk.redraws(),
            (self.module.now(), Instant::now()),
            self.module.next_turn_due(),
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
        if self.windows.is_main(window) {
            self.app.ask_header_row();
            self.lending(out, |host, lent| host.header_moment(lent, window, moment));
        }
    }

    fn header_pointer(
        &mut self,
        out: &mut dyn NativeWindows,
        window: NativeWindowId,
        at_px: Option<[f64; PAIR_PARTS]>,
    ) {
        if self.windows.is_main(window) && self.app.header_hears_pointer() {
            self.lending(out, |host, lent| host.header_pointer(lent, window, at_px));
        }
    }

    /// A press the header takes is a whole click on its ground for the editor (it closes a menu,
    /// ends an edit): the system keeps the release of the button that drags a window.
    fn header_pressed(&mut self, out: &mut dyn NativeWindows, window: NativeWindowId) -> bool {
        self.begin();
        let hears = self.app.header_hears_press();
        let served = hears
            && self.windows.is_main(window)
            && self
                .lending(&mut *out, |host, lent| host.header_pressed(lent, window))
                .unwrap_or_default();
        let taken = served || (hears && self.app.drag_by_header(out, window));
        if taken {
            self.header_clicked(window);
        }
        self.close_by_header(window);
        taken
    }

    fn header_released(&mut self, out: &mut dyn NativeWindows, window: NativeWindowId) {
        if self.windows.is_main(window) {
            self.lending(out, |host, lent| host.header_released(lent, window));
            self.close_by_header(window);
        }
    }

    /// As [`Self::header_pressed`]: one that goes down is the header's only where a press of the main
    /// button is. Its release follows it.
    fn header_second(
        &mut self,
        out: &mut dyn NativeWindows,
        window: NativeWindowId,
        down: bool,
    ) -> bool {
        self.begin();
        let taken = second_heard(down, || self.app.header_hears_press())
            && self.windows.is_main(window)
            && self
                .lending(out, |host, lent| host.header_second(lent, window, down))
                .unwrap_or_default();
        if taken && down {
            self.header_clicked(window);
        }
        taken
    }

    fn displays_notified(&mut self) {
        self.module.serve(|host| host.displays_notified());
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
        self.module.now()
    }

    /// The editor alone leaves: the module that asks it stopped, and the editor goes on.
    fn leave_asked(&self) -> bool {
        self.leaves
    }

    /// The editor closes first, its files written while the engine still serves; then the module
    /// lets go of the window, which the surfaces made on it kept open until here.
    fn exiting(&mut self, out: &mut dyn NativeWindows) {
        self.turn(Some(&mut *out), App::exiting);
        if self.module.turns.is_some() {
            let bound = self.app.end_bound.unwrap_or_else(|| {
                crate::engine_host::stop_bound((None, Some(self.app.options.host_stop_margin_ms())))
            });
            self.module.last_wait = end_within(bound);
        }
        let mut lending = self.windows.lending(&self.desk, &mut *out);
        self.module.leave(&mut lending);
        self.desk.apply(out);
    }
}

/// Whether the header is told the second button, that goes `down` or comes up: down, where it hears a
/// press of the main one (`hears`); up always, which ends what the press began.
fn second_heard(down: bool, hears: impl FnOnce() -> bool) -> bool {
    !down || hears()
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
            | PlatformEvent::Maximized { .. }
            | PlatformEvent::Minimized { .. }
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

#[cfg(test)]
pub(crate) mod tests {
    use super::*;
    use crate::app::{EventsLog, JoinedHost, first_host_bound};
    use crate::command::Action;
    use crate::engine_host::{
        EDITOR_BESIDE, EngineHostLink, HostStart, HostWake, Served, arguments,
    };
    use crate::engine_settings::EngineSettings;
    use crate::session::{Host, StepRate};
    use crate::swarm::{BASE_ENTITIES, Swarm};
    use crate::test_kit::{box_made, chosen, host_turn, played, until};
    use t3dd_base::test_support::TEST_WAIT_LIMIT;
    use t3dd_platform::conformance::{NativeLog, ReferenceBackend, ReferenceNatives, one_display};
    use t3dd_platform::{WindowHeader, WindowMode, WindowPlacement, WindowSpec};

    thread_local! {
        /// The loop a test gives the module in place of the one of the editor, on its thread.
        pub(super) static GIVEN_LOOP: std::cell::RefCell<Option<Box<dyn WindowBackend>>> =
            const { std::cell::RefCell::new(None) };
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
        let (backend, _events, _passages) =
            ReferenceBackend::new(NativeLog::default(), vec![one_display()]);
        beside_the_conductor_on(Box::new(backend), more, act)
    }

    /// As [`beside_the_conductor`], on the loop `backend`, made on this thread.
    pub(crate) fn beside_the_conductor_on<T: Send + 'static>(
        backend: Box<dyn WindowBackend>,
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
        GIVEN_LOOP.set(Some(backend));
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

    /// What the command `name` answers `args`, called beside the source of `link`, as JSON; null when
    /// nothing came.
    pub(crate) fn answered(link: &EngineHostLink, name: &str, args: &str) -> serde_json::Value {
        let (commands, mut source) = link.source_beside().unwrap_or_else(|why| panic!("{why}"));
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
        let answer = answer.map_or(serde_json::Value::Null, |it| it.json_value(&commands));
        let _closed = source.close(&commands);
        answer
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
            [
                ("system_ui.status", "{}"),
                ("system_ui.buttons.get", of_window.as_str()),
                ("system_ui.buttons.set", of_window.as_str()),
                ("system_ui.header.get", of_window.as_str()),
            ]
            .map(|(name, args)| (name, answered(link, name, args)))
        });
        for (name, answer) in answers {
            assert!(answer["result"].is_object(), "{name} answers: {answer}");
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
            entry: served.entry.take(),
            absent: None,
            files_refused: Vec::new(),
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

    /// The editor with its window behind a locked screen: said out of sight as it is shown, it draws its
    /// first image, then nothing once the system says so again; the loop wakes for that alone. The
    /// system tells no change of it, and it draws again as soon as it tells one. Faults posed: the sight
    /// never read → images drawn without end; its time not waited for → the loop rests before it.
    #[test]
    fn a_window_out_of_sight_from_its_start_stops_drawing() {
        let options = crate::test_kit::run_options([]);
        let mut held = host_turn();
        let folder = held.alone();
        let mut app = crate::app::system_stop::tests::unopened(options, &folder);
        let mut natives = ReferenceNatives::new(NativeLog::default(), vec![one_display()]);
        natives.occluded = Some(true);
        let (backend, _events, _passages) =
            ReferenceBackend::new(NativeLog::default(), vec![one_display()]);
        let module = Module::new(LoopTraits::of(&backend), None);
        let (_asked, wakes) = channel();
        let mut hosted = Hosted::new(&mut app, module, wakes);
        let hidden = WindowSpec {
            title: "".into(),
            size_px: Some([640, 480]),
            mode: WindowMode::Windowed,
            decorations: true,
            header: WindowHeader::System,
            ime: false,
            placement: WindowPlacement {
                visible: false,
                ..WindowPlacement::default()
            },
        };
        let window = LoopTurn::lending(&hosted.desk, &mut natives)
            .create(&hidden, None)
            .unwrap_or_else(|message| panic!("{message}"));
        hosted.take_requests(&mut natives);
        assert!(hosted.desk.sight_due().is_none(), "not shown yet");

        window.set_visible(true);
        hosted.take_requests(&mut natives);
        assert!(!window.is_occluded(), "its first image waits for nothing");
        let due = hosted.desk.sight_due();
        assert!(due.is_some_and(|due| due > Instant::now()), "read later");
        assert!(
            matches!(hosted.wait, Wait::Until(_)),
            "the loop wakes for it"
        );

        hosted.desk.sight_comes_due(&mut natives);
        hosted.take_requests(&mut natives);
        assert!(window.is_occluded(), "it draws nothing");
        assert!(hosted.desk.sight_due().is_none(), "read once");

        let shown = PlatformEvent::Occluded {
            window: window.id(),
            occluded: false,
            minimized: None,
        };
        hosted.on_event(&shown, Nanos(0));
        assert!(!window.is_occluded(), "it draws again");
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
                maximized: None,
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

    /// A box of the system open, the second button no more reaches the header than the main one; its
    /// release does, for a press taken before. Fault posed: the guard left out → the menu of the window
    /// opens under a box.
    #[test]
    fn the_second_button_is_heard_where_the_main_one_is() {
        assert!(second_heard(true, || true));
        assert!(!second_heard(true, || false), "a box is open");
        assert!(second_heard(false, || panic!("not asked")));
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
