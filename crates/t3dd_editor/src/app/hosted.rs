//! The loop of the editor run by the module `window`, on the main thread, in the host of the engine
//! (docs/specs/P3-rendu-3d-editeur-et-personnages/356-editeur-fenetre-principale/001-editeur-fenetre-principale.md).
//!
//! The conductor of the engine runs on a thread of its own; the main thread goes to the loop the
//! module `window` asks of its realisation ([`WINDOW`]), which is the loop of the editor: its events
//! go to the editor as before, those of its main window to the module too, whose requests are
//! served at the end of each passage. The main window is the editor's, lent to the module, so that
//! the modules that present make their surface on it, on this thread.
//!
//! The editor outlives its engine: the module asks its loop to leave once the engine stopped, and
//! the editor goes on without it, as when its host does not start; it leaves when the person closes
//! it.

use std::cell::RefCell;
use std::sync::Arc;
use std::time::{Duration, Instant};

use t3dd_engine::MainThreadEngine;
use t3dd_platform::winit_backend::{key_of, read_displays};
use t3dd_platform::{
    DisplayKey, DisplayReadOutcome, DisplayReads, DisplaySource, DisplayTable, HeaderWindow,
    LoopWaker, NativeCreated, NativeWindowId, NativeWindows, PlatformEvent, PumpHost,
    WindowBackend, WindowChange, WindowError, WindowFrame, WindowKeepAlive, WindowMode,
    WindowModule, WindowPlace, WindowSpec,
};
use winit::application::ApplicationHandler;
use winit::event::{ElementState, MouseButton, StartCause, WindowEvent};
use winit::event_loop::{ActiveEventLoop, ControlFlow, EventLoop, EventLoopProxy};
use winit::window::{Fullscreen, Window, WindowId};

use super::{App, Wake};
use crate::own_header::{self, MainWindow};

/// The module `window` of the host of the editor: its realisation is the loop of the editor.
pub(crate) static WINDOW: WindowModule = WindowModule::new(editor_loop);

thread_local! {
    /// The loop and the editor the module takes to run them: given before the engine runs.
    static GIVEN: RefCell<Option<(EventLoop<Wake>, App)>> = const { RefCell::new(None) };
    /// The editor, once its loop left.
    static RAN: RefCell<Option<App>> = const { RefCell::new(None) };
}

/// Runs `app` on `event_loop` until it closes: by the module `window` of `engine`, which is stopped
/// after it; alone without an engine, or when the engine ended before its loop ran. The editor, to
/// read how it ended, and what made the loop or the engine fail.
pub(super) fn run(
    mut app: App,
    event_loop: EventLoop<Wake>,
    engine: Option<MainThreadEngine>,
) -> (Option<App>, Result<(), String>) {
    let alone = |mut app: App, event_loop: EventLoop<Wake>| {
        let ran = event_loop
            .run_app(&mut app)
            .map_err(|error| format!("the loop of events: {error}"));
        (Some(app), ran)
    };
    let Some(mut engine) = engine else {
        return alone(app, event_loop);
    };
    app.lends_its_window = true;
    GIVEN.set(Some((event_loop, app)));
    let ran = engine.run();
    let _report = engine.stop();
    let ran = ran
        .map(drop)
        .map_err(|error| t3dd_engine::error_text(&error));
    match GIVEN.take() {
        // Never taken: the engine ended before its loop ran.
        Some((event_loop, mut app)) => {
            if let Err(why) = &ran {
                t3dd_base::say_error!("t3dd-editor: the editor opens without the engine: {why}");
            }
            app.lends_its_window = false;
            alone(app, event_loop)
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
    let (event_loop, app) = GIVEN
        .take()
        .ok_or_else(|| refused("the loop of the editor runs once"))?;
    let waker = Arc::new(LoopWake(event_loop.create_proxy()));
    Ok(Box::new(EditorLoop {
        event_loop,
        app,
        waker,
    }))
}

/// The refusal of the editor of what is asked of its windows.
fn refused(why: &str) -> WindowError {
    WindowError::new(
        t3dd_platform::codes::SYSTEM_REFUSED,
        t3dd_base::message!("the editor holds its windows: {why}", why = why.to_owned()),
    )
}

/// What wakes the loop of the editor for the module.
struct LoopWake(EventLoopProxy<Wake>);

impl LoopWaker for LoopWake {
    fn wake(&self) {
        // Refused once the loop left: nothing is left to serve.
        let _ = self.0.send_event(Wake::Pump);
    }
}

/// The loop of the editor, as the module `window` runs it.
struct EditorLoop {
    event_loop: EventLoop<Wake>,
    app: App,
    waker: Arc<LoopWake>,
}

impl WindowBackend for EditorLoop {
    fn waker(&self) -> Arc<dyn LoopWaker> {
        Arc::clone(&self.waker) as Arc<dyn LoopWaker>
    }

    /// Not through the module: the editor opens its palettes, its menus and its bubbles itself.
    fn floats_children(&self) -> bool {
        false
    }

    fn run(self: Box<Self>, host: &mut dyn PumpHost) -> Result<(), WindowError> {
        let Self {
            event_loop,
            mut app,
            waker: _,
        } = *self;
        let ran = event_loop.run_app(&mut Hosted {
            app: &mut app,
            host,
            lent: None,
            engine_gone: false,
        });
        RAN.set(Some(app));
        ran.map_err(|error| {
            WindowError::new(
                t3dd_platform::codes::LOOP_FAILED,
                t3dd_base::message!(
                    "the loop of the editor left on a fault: {error}",
                    error = error.to_string()
                ),
            )
        })
    }
}

/// The editor and the module `window`, served by one loop.
struct Hosted<'a> {
    app: &'a mut App,
    host: &'a mut dyn PumpHost,
    /// The main window of the editor, once the module holds it.
    lent: Option<Lent>,
    /// Whether the engine was seen stopped.
    engine_gone: bool,
}

impl Hosted<'_> {
    /// Tells the module what `event` changes of the window it holds, and its header the moment, the
    /// pointer or the press it is; the editor is told whether the header took the press.
    fn tell(&mut self, event_loop: &ActiveEventLoop, id: WindowId, event: &WindowEvent) {
        if self.lent.as_ref().is_none_or(|lent| lent.0.id() != id) {
            return;
        }
        let window = native(id);
        if let Some(event) = state_of(window, event) {
            let now = self.host.now();
            self.host.on_event(&event, now);
        }
        if !self.app.header_hears(event) {
            return;
        }
        let moment = own_header::moment_of(event);
        if moment.is_some() {
            // The row of its new scale first.
            self.app.ask_header_row();
        }
        let natives = &mut Natives {
            event_loop,
            app: &mut *self.app,
            lent: &mut self.lent,
        };
        match event {
            WindowEvent::CursorMoved { position, .. } => {
                self.host
                    .header_pointer(natives, window, Some([position.x, position.y]));
            }
            WindowEvent::CursorLeft { .. } => self.host.header_pointer(natives, window, None),
            WindowEvent::MouseInput {
                state: ElementState::Pressed,
                button: MouseButton::Left,
                ..
            } => {
                let taken = self.host.header_pressed(natives, window);
                if let Some(running) = self.app.running.as_mut() {
                    running.own_header.press(taken);
                }
            }
            _ => {
                if let Some(moment) = moment {
                    self.host.header_moment(natives, window, moment);
                }
            }
        }
    }
}

impl ApplicationHandler<Wake> for Hosted<'_> {
    fn new_events(&mut self, event_loop: &ActiveEventLoop, cause: StartCause) {
        self.app.new_events(event_loop, cause);
    }

    fn resumed(&mut self, event_loop: &ActiveEventLoop) {
        let now = self.host.now();
        self.host.on_event(&PlatformEvent::Resumed, now);
        self.app.resumed(event_loop);
    }

    fn suspended(&mut self, event_loop: &ActiveEventLoop) {
        let now = self.host.now();
        self.host.on_event(&PlatformEvent::Suspended, now);
        self.app.suspended(event_loop);
    }

    fn user_event(&mut self, event_loop: &ActiveEventLoop, wake: Wake) {
        self.app.user_event(event_loop, wake);
    }

    fn window_event(&mut self, event_loop: &ActiveEventLoop, id: WindowId, event: WindowEvent) {
        self.tell(event_loop, id, &event);
        self.app.window_event(event_loop, id, event);
    }

    /// The requests of the module first, then the turn of the editor, which says how the loop
    /// waits; the next turn of the module read last, and only sooner than the editor's.
    fn about_to_wait(&mut self, event_loop: &ActiveEventLoop) {
        self.host.take_requests(&mut Natives {
            event_loop,
            app: &mut *self.app,
            lent: &mut self.lent,
        });
        if !self.engine_gone && self.host.leave_asked() {
            self.engine_gone = true;
            t3dd_base::say_error!("t3dd-editor: the engine stopped: the editor goes on without it");
        }
        self.app.about_to_wait(event_loop);
        if let Some(due) = self.host.next_turn_due() {
            let ahead = Duration::from_nanos(due.0.saturating_sub(self.host.now().0));
            let flow = sooner(event_loop.control_flow(), Instant::now() + ahead);
            event_loop.set_control_flow(flow);
        }
    }

    /// The editor closes first, its files written while the engine still serves; then the module
    /// lets go of the window, which the surfaces made on it kept open until here.
    fn exiting(&mut self, event_loop: &ActiveEventLoop) {
        self.app.exiting(event_loop);
        self.host.exiting(&mut Natives {
            event_loop,
            app: &mut *self.app,
            lent: &mut self.lent,
        });
    }
}

/// How a loop that waits as `flow` says waits when it must turn at `due` too.
fn sooner(flow: ControlFlow, due: Instant) -> ControlFlow {
    match flow {
        ControlFlow::Poll => ControlFlow::Poll,
        ControlFlow::Wait => ControlFlow::WaitUntil(due),
        ControlFlow::WaitUntil(at) => ControlFlow::WaitUntil(at.min(due)),
    }
}

/// The number the module knows the window `id` by.
fn native(id: WindowId) -> NativeWindowId {
    NativeWindowId(u64::from(id))
}

/// What `event` changes of the state of `window`, as the module reads it: its size, its scale, its
/// place, its focus, whether it is seen. Its keys, its pointer and its closing stay the editor's.
fn state_of(window: NativeWindowId, event: &WindowEvent) -> Option<PlatformEvent<'static>> {
    Some(match event {
        WindowEvent::Resized(size) => PlatformEvent::Resized {
            window,
            size_px: [size.width, size.height],
            minimized: Some(size.width == 0 && size.height == 0),
        },
        WindowEvent::ScaleFactorChanged { scale_factor, .. } => PlatformEvent::ScaleChanged {
            window,
            scale: *scale_factor,
        },
        WindowEvent::Moved(at) => PlatformEvent::Moved {
            window,
            position_px: [at.x, at.y],
        },
        WindowEvent::Focused(focused) => PlatformEvent::Focus {
            window,
            focused: *focused,
        },
        WindowEvent::Occluded(occluded) => PlatformEvent::Occluded {
            window,
            occluded: *occluded,
            minimized: None,
        },
        _ => return None,
    })
}

/// The main window of the editor, as the module holds it.
struct Lent(Arc<Window>);

impl HeaderWindow for Lent {
    fn handle(&self) -> Option<raw_window_handle::WindowHandle<'_>> {
        use raw_window_handle::HasWindowHandle as _;
        self.0.window_handle().ok()
    }

    fn scale(&self) -> f64 {
        MainWindow(&self.0).scale()
    }

    fn full_screen(&self) -> bool {
        MainWindow(&self.0).full_screen()
    }

    fn maximized(&self) -> bool {
        MainWindow(&self.0).maximized()
    }

    fn display(&self) -> Option<DisplayKey> {
        MainWindow(&self.0).display()
    }
}

/// The windows of the editor, lent to the module for the length of a call: its main window alone.
struct Natives<'a> {
    event_loop: &'a ActiveEventLoop,
    app: &'a mut App,
    lent: &'a mut Option<Lent>,
}

impl Natives<'_> {
    /// The main window, when it is the one the module knows by `id`.
    fn lent(&self, id: NativeWindowId) -> Option<&Arc<Window>> {
        self.lent
            .as_ref()
            .map(|lent| &lent.0)
            .filter(|window| native(window.id()) == id)
    }
}

impl NativeWindows for Natives<'_> {
    /// The main window of the editor, which it asks once open ([`super::engine_window`]); it holds
    /// it at one place at a time.
    fn create(
        &mut self,
        _: &WindowSpec,
        _: Option<NativeWindowId>,
    ) -> Result<NativeCreated, WindowError> {
        if self.lent.is_some() {
            return Err(refused("it lends its main window alone"));
        }
        let window = self
            .app
            .running
            .as_ref()
            .map(|running| Arc::clone(&running.window))
            .ok_or_else(|| refused("its main window is not open"))?;
        let size = window.inner_size();
        let position = window.outer_position().unwrap_or_default();
        let created = NativeCreated {
            id: native(window.id()),
            size_px: [size.width, size.height],
            position_px: [position.x, position.y],
            scale: window.scale_factor(),
            minimized: window.is_minimized(),
        };
        *self.lent = Some(Lent(window));
        Ok(created)
    }

    /// What its header asks: the full screen, the size of the screen, the window put away. The rest
    /// (its title, its size, its place) is the editor's own.
    fn change(&mut self, id: NativeWindowId, change: &WindowChange) -> Result<(), WindowError> {
        let window = self.lent(id).ok_or_else(|| refused("this is not one"))?;
        match change {
            WindowChange::Mode(WindowMode::Windowed) => window.set_fullscreen(None),
            WindowChange::Mode(WindowMode::Borderless { display: None }) => {
                window.set_fullscreen(Some(Fullscreen::Borderless(None)));
            }
            WindowChange::Maximized(on) => window.set_maximized(*on),
            WindowChange::Minimized(on) => window.set_minimized(*on),
            _ => return Err(refused("its own commands change them")),
        }
        Ok(())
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
        let window = Arc::clone(self.lent(id)?);
        Some(WindowKeepAlive::new(window))
    }

    fn display_of(&mut self, id: NativeWindowId) -> Option<DisplayKey> {
        self.lent(id)?
            .current_monitor()
            .map(|monitor| key_of(&monitor))
    }

    fn header_window(&mut self, id: NativeWindowId) -> Option<&dyn HeaderWindow> {
        self.lent
            .as_ref()
            .filter(|lent| native(lent.0.id()) == id)
            .map(|lent| lent as &dyn HeaderWindow)
    }

    fn frame_of(&mut self, id: NativeWindowId) -> Option<WindowFrame> {
        let window = self.lent(id)?;
        let (inner, outer) = (window.inner_position().ok()?, window.outer_position().ok()?);
        let size = window.outer_size();
        Some(WindowFrame {
            inner_px: [inner.x, inner.y],
            outer_px: [outer.x, outer.y],
            outer_size_px: [size.width, size.height],
        })
    }

    fn place_of(&mut self, id: NativeWindowId) -> Option<WindowPlace> {
        let window = self.lent(id)?;
        // Where the system puts it meanwhile is no place to open it at again.
        if window.is_minimized() == Some(true)
            || window.is_maximized()
            || window.fullscreen().is_some()
        {
            return None;
        }
        let (monitor, outer) = (window.current_monitor()?, window.outer_position().ok()?);
        let from = monitor.position();
        Some(WindowPlace::OnDisplay {
            display: key_of(&monitor),
            at_px: [
                outer.x.saturating_sub(from.x),
                outer.y.saturating_sub(from.y),
            ],
        })
    }

    fn drag(&mut self, id: NativeWindowId) -> Result<(), WindowError> {
        let window = self.lent(id).ok_or_else(|| refused("this is not one"))?;
        window
            .drag_window()
            .map_err(|why| refused(&format!("the window is not dragged: {why}")))
    }

    fn displays(&mut self) -> &mut dyn DisplaySource {
        self
    }
}

impl DisplaySource for Natives<'_> {
    fn read(&mut self, out: &mut DisplayTable) -> DisplayReadOutcome {
        read_displays(self.event_loop, out)
    }

    fn notifies_changes(&self) -> bool {
        false
    }

    fn reads(&self) -> DisplayReads {
        DisplayReads::default()
    }
}

#[cfg(test)]
pub(crate) mod tests {
    use super::*;
    use crate::app::EngineWindow;
    use crate::engine_host::{
        EDITOR_BESIDE, EngineHostLink, HostStart, HostWake, Served, arguments,
    };
    use crate::test_kit::{host_turn, until};
    use t3dd_base::test_support::TEST_WAIT_LIMIT;
    use t3dd_platform::conformance::{NativeLog, ReferenceBackend, one_display};
    use winit::dpi::{PhysicalPosition, PhysicalSize};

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

    /// Fixed (test): the window of these tests.
    const WINDOW_ID: NativeWindowId = NativeWindowId(7);

    /// The loop wakes at the sooner of the turn of the module and of the editor's, and never waits
    /// while the editor asks for images. Fault posed: the turn of the module put in place of the
    /// editor's → a due of the editor missed.
    #[test]
    fn the_loop_waits_for_the_sooner_turn() {
        let now = Instant::now();
        let (soon, late) = (now + Duration::from_millis(1), now + Duration::from_secs(1));
        assert_eq!(sooner(ControlFlow::Poll, soon), ControlFlow::Poll);
        assert_eq!(
            sooner(ControlFlow::Wait, late),
            ControlFlow::WaitUntil(late)
        );
        for (editor, module) in [(soon, late), (late, soon)] {
            assert_eq!(
                sooner(ControlFlow::WaitUntil(editor), module),
                ControlFlow::WaitUntil(soon)
            );
        }
    }

    /// The module is told the state of the window, never the closing of it, which the editor may
    /// refuse. Fault posed: `CloseRequested` told → the module closes a window that asks to save.
    #[test]
    fn the_module_reads_the_state_of_the_window_alone() {
        let resized = state_of(
            WINDOW_ID,
            &WindowEvent::Resized(PhysicalSize::new(640, 480)),
        );
        assert_eq!(
            resized,
            Some(PlatformEvent::Resized {
                window: WINDOW_ID,
                size_px: [640, 480],
                minimized: Some(false),
            })
        );
        let moved = state_of(WINDOW_ID, &WindowEvent::Moved(PhysicalPosition::new(-3, 5)));
        assert_eq!(
            moved,
            Some(PlatformEvent::Moved {
                window: WINDOW_ID,
                position_px: [-3, 5],
            })
        );
        assert_eq!(state_of(WINDOW_ID, &WindowEvent::CloseRequested), None);
        assert_eq!(state_of(WINDOW_ID, &WindowEvent::RedrawRequested), None);
    }
}
