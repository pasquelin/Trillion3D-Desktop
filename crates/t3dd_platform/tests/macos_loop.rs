//! What the engine adds to winit under macOS, checked in the real loop of the engine
//! (`t3dd_platform::winit_backend`), on the main thread: the loop is made once per process, hence one
//! program and one run for these facts. The program is made as the editor: it runs the loop itself, its
//! window outlives the two engines it serves one after the other, and it protects nothing.
//!
//! - The sight of a window is read of the system at any time, not only told as it changes
//!   (`docs/specs/P2-fenetre-carte-graphique-et-affichage/011-affichage-a-l-ecran-et-latence/011-presentation-sommaire-et-validation.md` §3.7).
//! - A window the system zooms by itself is said maximised, then given back.
//! - A window already covered by another, then minimised, is said minimised, then given back (request 256
//!   and request 368). macOS may not tell it: it does when its animation brings the window in sight an instant,
//!   else the loop reads it at each turn.
//! - The key after a text chosen by the mouse is heard (the same spec, §3.9.1): winit loses it, its
//!   method of input left as if a key had just been taken.
//! - The end of the loop leaves alive a window another owner holds
//!   (`docs/specs/P2-fenetre-carte-graphique-et-affichage/404-fenetre-menu-natif/001-fenetre-menu-natif.md`):
//!   winit closes every window of the application as its loop ends, and the close of a window made by
//!   code releases it. AppKit holds such windows itself: the glass of a menu, under macOS 27. Until
//!   then nothing is held back: once both engines ended, the loop going on, a close still frees.
//!
//! Faults seen failing: each addition taken out of `winit_backend`, but the read of a window minimised:
//! where macOS tells it, this program passes without the read, whose rule the test of
//! `minimized_untold` proves without a window. And the closes kept from releasing as an engine ends, the
//! loop going on.
//!
//! **Run only when asked**: it shows a window. To run it, on a machine with a screen:
//!
//! ```text
//! T3DD_WINDOW_LOOP_TESTS=1 cargo test -p t3dd_platform --test macos_loop
//! ```

/// The `main` of a program of one test of a window, shared by such programs.
#[cfg(target_os = "macos")]
#[macro_use]
#[path = "common/one_test_on_main.rs"]
mod one_test_on_main;

/// The host of the modules of an engine, shared with the tests of the module.
#[cfg(all(debug_assertions, target_os = "macos"))]
#[path = "common/hosted_module.rs"]
mod hosted_module;

/// The name of the one test of the binary.
#[cfg(target_os = "macos")]
const NAME: &str = "the_loop_of_macos_reads_the_sight_hears_every_key_and_frees_no_window";

#[cfg(all(debug_assertions, target_os = "macos"))]
mod apple {
    use core::time::Duration;
    use std::sync::mpsc::{Receiver, Sender, channel};
    use std::thread::JoinHandle;

    use objc2::rc::autoreleasepool;
    use objc2_app_kit::{NSEvent, NSEventModifierFlags, NSEventType};
    use objc2_foundation::{NSPoint, NSString};
    use raw_window_handle::HasWindowHandle as _;
    use t3dd_base::test_support::{Outcome, TEST_PAUSE, TEST_WAIT_LIMIT, until_within};
    use t3dd_base::{HostKind, HostSet, MonotonicClock, NanoDuration, Nanos};
    use t3dd_ecs::test_support::test_world;
    use t3dd_math::PAIR_PARTS;
    use t3dd_metal_bridge::main_thread;
    use t3dd_metal_bridge::test_kit::{HeldWindow, choose_in_a_composition, view_for_tests};
    use t3dd_module::test_support::types_of;
    use t3dd_module::{EngineEnd, MainThreadLoop, ModuleState, PresentModule, ServiceContext};
    use t3dd_platform::backend::{NativeWindowId, PumpHost, WindowBackend};
    use t3dd_platform::test_support::outcome::Ran;
    use t3dd_platform::test_support::{WINDOW_LOOP_NOT_ASKED, window_loop_tests_asked};
    use t3dd_platform::winit_backend::WinitBackend;
    use t3dd_platform::{
        HeaderMoment, KeyPlace, LoopTraits, NativeWindows, PlatformEvent, ServedPump, WindowChange,
        WindowHeader, WindowMode, WindowPlacement, WindowSpec, window_client,
    };

    use super::hosted_module::{ask_leave, given_loop, prepared_listening, serve_until, stop};

    /// Fixed (test): the time between two turns of the loop.
    const TURN: NanoDuration = NanoDuration::from_millis(10);
    /// Fixed (test): how long one fact may take on a loaded machine: the bound of a fault.
    const FACT_LIMIT: NanoDuration = NanoDuration::from_duration(Duration::from_secs(10));
    /// Fixed (test): the size of the window, in pixels.
    const SIZE: [u32; PAIR_PARTS] = [320, 200];
    /// Fixed (test): where the window is put to be covered, and how far the cover goes past it, in pixels.
    const COVERED_AT: [i32; PAIR_PARTS] = [300, 300];
    const COVER_MARGIN: u32 = 100;
    /// The text composed, then the one chosen in the list, neither of which a key writes.
    const COMPOSED: &str = "かんじ";
    const CHOSEN: &str = "漢字";
    /// The character of the key pressed after the choice, and its number under macOS.
    const KEY: (&str, u16) = ("a", 0);

    /// The engines the program serves, one after the other, by the title of the window each opens.
    const ENGINES: [&str; 2] = ["the first engine", "the second engine"];

    /// The module of the windows, as an engine hosts it.
    static P_WINDOW: PresentModule = PresentModule::new(
        t3dd_platform::MODULE_NAME,
        &[t3dd_input::MODULE_NAME.0],
        HostSet::of(&[HostKind::Game]),
        &t3dd_platform::MODULE,
    );

    /// Stops nothing: no window of the test stops its engine.
    struct NoEnd;

    impl EngineEnd for NoEnd {
        fn ask_stop(&self) {}

        fn stop_and_wait(&self) {}
    }

    /// The program as each engine sees it: where it gives its loop, and where it hears that the service
    /// left, without an error or not.
    struct ToProgram {
        gives: Sender<Box<dyn MainThreadLoop>>,
        left: Receiver<bool>,
    }

    /// Starts each engine in turn, waits for a window of its own, then stops it.
    fn run_engines(program: &ToProgram) -> Result<(), String> {
        for title in ENGINES {
            run_engine(program, title).map_err(|why| format!("{title}: {why}"))?;
        }
        Ok(())
    }

    fn run_engine(program: &ToProgram, title: &str) -> Outcome {
        let (mut host, given, asker, scheduler, _commands) =
            prepared_listening(&P_WINDOW, true, true)?;
        let mut world = test_world(types_of(&host))?;
        let mut ctx = ServiceContext::main(&mut world);
        let name = t3dd_platform::MODULE_NAME.0;
        if !serve_until(&mut host, &mut ctx, name, ModuleState::On) {
            return Err("its module never starts".into());
        }
        let run = given_loop(&given)?;
        program.gives.send(run).map_err(|_| "the program is gone")?;
        let client = window_client(ctx.world).ok_or("no client of the windows")?;
        let id = client
            .request_create(&spec(title))
            .map_err(|refused| refused.to_string())?;
        if !until_within(TEST_WAIT_LIMIT, TEST_PAUSE, &mut || {
            client.window(id).is_ok_and(|view| view.created)
        }) {
            return Err("its window never opens".into());
        }
        ask_leave(asker)?;
        if !program.left.recv_timeout(TEST_WAIT_LIMIT)? {
            return Err("its service left on an error".into());
        }
        stop(&mut host, &mut ctx, scheduler);
        Ok(())
    }

    /// What the test waits for, in order.
    #[derive(Clone, Copy, Debug, PartialEq, Eq)]
    enum Step {
        /// The window made.
        Made,
        /// The window shown is read in sight.
        InSight,
        /// Zoomed by the system, it is said maximised.
        Zoomed,
        /// Given back by the system, it is said maximised no more.
        GivenBack,
        /// Under another window, it is read out of sight.
        Covered,
        /// Minimised there, it is said so.
        Minimized,
        /// Given back, it is said minimised no more.
        Restored,
        /// Hidden, it is read out of sight.
        OutOfSight,
        /// The text chosen comes.
        Chosen,
        /// The key pressed after it comes.
        KeyHeard,
        /// Both engines were served, then ended.
        EnginesServed,
        /// The loop leaves.
        Leaves,
    }

    /// The host that plays the steps of the test.
    struct Steps {
        clock: MonotonicClock,
        step: Step,
        since: Nanos,
        window: Option<NativeWindowId>,
        /// Whether the system last said it maximised, since it was zoomed.
        maximized: Option<bool>,
        /// Whether the loop last said it minimised.
        minimized: Option<bool>,
        /// What the key right of the tabulation types, as the loop said it at its first turn: `q` on an
        /// American keyboard, `a` on a French one.
        typed: Option<char>,
        /// The window put over it.
        cover: Option<NativeWindowId>,
        chosen: bool,
        key_heard: bool,
        fault: Option<String>,
        traits: LoopTraits,
        /// The engine served now.
        pump: Option<ServedPump>,
        loops: Receiver<Box<dyn MainThreadLoop>>,
        left: Sender<bool>,
        /// Given to the thread of the engines as it starts.
        to_engines: Option<ToProgram>,
        engines: Option<JoinHandle<Result<(), String>>>,
        /// The window another owner holds.
        held: HeldWindow,
    }

    impl Steps {
        fn new(traits: LoopTraits, held: HeldWindow) -> Self {
            let clock = MonotonicClock::start();
            let (gives, loops) = channel();
            let (left, has_left) = channel();
            Self {
                traits,
                pump: None,
                loops,
                left,
                to_engines: Some(ToProgram {
                    gives,
                    left: has_left,
                }),
                engines: None,
                held,
                since: clock.now(),
                clock,
                step: Step::Made,
                window: None,
                maximized: None,
                minimized: None,
                typed: None,
                cover: None,
                chosen: false,
                key_heard: false,
                fault: None,
            }
        }

        fn goes_to(&mut self, step: Step) {
            self.step = step;
            self.since = self.clock.now();
        }

        /// One turn: whether the fact of the step came, what follows it asked.
        fn turn(&mut self, natives: &mut dyn NativeWindows) -> Result<(), String> {
            let Some(id) = self.window else {
                let made = natives
                    .create(&spec("macos_loop"), None)
                    .map_err(|error| error.to_string())?;
                self.window = Some(made.id);
                println!("made, out of sight: {:?}", natives.occluded(made.id));
                self.goes_to(Step::InSight);
                return Ok(());
            };
            let show = |natives: &mut dyn NativeWindows, on| {
                natives
                    .change(id, &WindowChange::Visible(on))
                    .map_err(|error| error.to_string())
            };
            match self.step {
                Step::InSight if natives.occluded(id) == Some(false) => {
                    self.zooms(natives)?;
                    self.goes_to(Step::Zoomed);
                }
                Step::Zoomed if self.maximized == Some(true) => {
                    self.zooms(natives)?;
                    self.goes_to(Step::GivenBack);
                }
                Step::GivenBack if self.maximized == Some(false) => {
                    self.cover = Some(cover(natives, id)?);
                    self.goes_to(Step::Covered);
                }
                Step::Covered if natives.occluded(id) == Some(true) => {
                    self.minimized = None;
                    minimise(natives, id, true)?;
                    self.goes_to(Step::Minimized);
                }
                Step::Minimized if self.minimized == Some(true) => {
                    minimise(natives, id, false)?;
                    self.goes_to(Step::Restored);
                }
                Step::Restored if self.minimized == Some(false) => {
                    if let Some(cover) = self.cover.take() {
                        natives.destroy(cover);
                    }
                    show(natives, false)?;
                    self.goes_to(Step::OutOfSight);
                }
                Step::OutOfSight if natives.occluded(id) == Some(true) => {
                    show(natives, true)?;
                    self.view_of(natives, |view| {
                        choose_in_a_composition(view, COMPOSED, CHOSEN);
                    })?;
                    self.goes_to(Step::Chosen);
                }
                Step::Chosen if self.chosen => {
                    self.goes_to(Step::KeyHeard);
                }
                // A turn after the text came: a person takes far longer.
                Step::KeyHeard if !self.key_heard => {
                    if self.clock.now().0 - self.since.0 < TURN.0 {
                        return Ok(());
                    }
                    let key = key_down().ok_or("no event of a key is made")?;
                    self.view_of(natives, |view| view.keyDown(&key))?;
                    self.key_heard = true;
                }
                Step::EnginesServed => {
                    let Some(engines) = self.engines.take_if(|engines| engines.is_finished())
                    else {
                        // The thread bounds its own waits.
                        self.since = self.clock.now();
                        return Ok(());
                    };
                    let ran = engines.join();
                    ran.unwrap_or_else(|_| Err("the thread of the engines panicked".to_owned()))?;
                    // The window of the program outlived both.
                    if natives.keep_alive(id).is_none() {
                        return Err("the window of the program went with an engine".to_owned());
                    }
                    if !self.held.freed_by_its_close() {
                        return Err("an engine that ended kept a close from freeing".to_owned());
                    }
                    self.goes_to(Step::Leaves);
                }
                _ => {}
            }
            if self.clock.now().0 - self.since.0 > FACT_LIMIT.0 {
                return Err(format!("{:?} never came", self.step));
            }
            Ok(())
        }

        /// Serves the engine that runs now, as the editor does.
        fn serve_engine(&mut self, natives: &mut dyn NativeWindows) -> Result<(), String> {
            if let Ok(run) = self.loops.try_recv() {
                self.pump = ServedPump::begin(run, &self.traits).map_err(|why| why.to_string())?;
            }
            if let Some(pump) = self.pump.as_mut() {
                pump.serve(&NoEnd).take_requests(natives);
            }
            if let Some(pump) = self.pump.take_if(|pump| pump.leave_asked()) {
                let left = pump.leave(natives).is_ok();
                self.left
                    .send(left)
                    .map_err(|_| "the thread of the engines is gone".to_owned())?;
            }
            Ok(())
        }

        /// Zooms the window, or gives it back, as a double click on its header does: no command asks it.
        fn zooms(&mut self, natives: &mut dyn NativeWindows) -> Result<(), String> {
            self.maximized = None;
            self.view_of(natives, |view| {
                if let Some(window) = view.window() {
                    window.zoom(None);
                }
            })
        }

        /// Gives the view of the window to `call`.
        fn view_of(
            &self,
            natives: &mut dyn NativeWindows,
            call: impl FnOnce(&objc2_app_kit::NSView),
        ) -> Result<(), String> {
            let hold = self
                .window
                .and_then(|id| natives.keep_alive(id))
                .ok_or("the window is open")?;
            let handle = hold.window_handle().map_err(|error| error.to_string())?;
            let view = view_for_tests(&handle).map_err(|error| error.to_string())?;
            autoreleasepool(|_| call(view));
            Ok(())
        }
    }

    /// Asks the window `id` minimised (`on`), or given back.
    fn minimise(
        natives: &mut dyn NativeWindows,
        id: NativeWindowId,
        on: bool,
    ) -> Result<(), String> {
        natives
            .change(id, &WindowChange::Minimized(on))
            .map_err(|error| error.to_string())
    }

    /// A window put over the window `id`, past each of its sides by [`COVER_MARGIN`]: the round corners
    /// and the bar of title of the cover, which let what is under them be seen, lie outside of it.
    fn cover(
        natives: &mut dyn NativeWindows,
        id: NativeWindowId,
    ) -> Result<NativeWindowId, String> {
        // Away from the bar of menus, over which no window goes.
        natives
            .change(id, &WindowChange::Position(COVERED_AT))
            .map_err(|error| error.to_string())?;
        let frame = natives.frame_of(id).ok_or("the window has no frame")?;
        let made = natives
            .create(&spec("the cover"), None)
            .map_err(|error| error.to_string())?;
        let size_px = frame.outer_size_px.map(|side| side + 2 * COVER_MARGIN);
        let margin = COVER_MARGIN.cast_signed();
        for change in [
            WindowChange::Size(size_px),
            WindowChange::Position(frame.outer_px.map(|at| at - margin)),
            WindowChange::Focus,
        ] {
            natives
                .change(made.id, &change)
                .map_err(|error| error.to_string())?;
        }
        println!("covered: {frame:?} by {:?}", natives.frame_of(made.id));
        Ok(made.id)
    }

    /// A window of the test: shown, the method of input open.
    fn spec(title: &str) -> WindowSpec {
        WindowSpec {
            title: title.into(),
            size_px: Some(SIZE),
            mode: WindowMode::Windowed,
            decorations: true,
            header: WindowHeader::default(),
            ime: true,
            placement: WindowPlacement::default(),
        }
    }

    /// The press of [`KEY`], as the system gives it.
    fn key_down() -> Option<objc2::rc::Retained<NSEvent>> {
        let written = NSString::from_str(KEY.0);
        NSEvent::keyEventWithType_location_modifierFlags_timestamp_windowNumber_context_characters_charactersIgnoringModifiers_isARepeat_keyCode(
            NSEventType::KeyDown,
            NSPoint::new(0.0, 0.0),
            NSEventModifierFlags::empty(),
            0.0,
            0,
            None,
            &written,
            &written,
            false,
            KEY.1,
        )
    }

    impl PumpHost for Steps {
        fn on_event(&mut self, event: &PlatformEvent<'_>, received: Nanos) {
            if let Some(pump) = self.pump.as_mut() {
                pump.serve(&NoEnd).on_event(event, received);
            }
            match event {
                PlatformEvent::Resized { maximized, .. } if maximized.is_some() => {
                    self.maximized = *maximized;
                }
                PlatformEvent::Maximized { maximized, .. } => self.maximized = Some(*maximized),
                PlatformEvent::KeySigns { signs } => self.typed = signs.sign_of(KeyPlace::KeyQ),
                PlatformEvent::Text { text, .. } if *text == CHOSEN => self.chosen = true,
                PlatformEvent::Key { down: true, .. } if self.step == Step::KeyHeard => {
                    let program = self.to_engines.take();
                    self.engines =
                        program.map(|program| std::thread::spawn(move || run_engines(&program)));
                    self.goes_to(Step::EnginesServed);
                }
                PlatformEvent::Minimized { window, minimized } if Some(*window) == self.window => {
                    println!("told in {:?}, minimised: {minimized}", self.step);
                    self.minimized = Some(*minimized);
                }
                PlatformEvent::Occluded {
                    window,
                    occluded,
                    minimized,
                } if Some(*window) == self.window => {
                    // One given back in sight may be said so by its sight alone.
                    self.minimized = minimized.or(self.minimized);
                    println!("told in {:?}, out of sight: {occluded}", self.step);
                }
                _ => {}
            }
        }

        fn take_requests(&mut self, natives: &mut dyn NativeWindows) {
            if self.step != Step::Leaves
                && let Err(fault) = self.serve_engine(natives).and_then(|()| self.turn(natives))
            {
                self.fault = Some(fault);
                self.goes_to(Step::Leaves);
            }
        }

        fn header_moment(&mut self, _: &mut dyn NativeWindows, _: NativeWindowId, _: HeaderMoment) {
        }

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
            Some(Nanos(self.clock.now().0 + TURN.0))
        }

        fn now(&self) -> Nanos {
            self.clock.now()
        }

        fn leave_asked(&self) -> bool {
            self.step == Step::Leaves
        }

        fn exiting(&mut self, natives: &mut dyn NativeWindows) {
            if let Some(id) = self.window {
                natives.destroy(id);
            }
        }
    }

    pub(crate) fn run() -> Ran {
        if !window_loop_tests_asked() {
            return Ok(Some(WINDOW_LOOP_NOT_ASKED));
        }
        let main = main_thread().map_err(|error| error.to_string())?;
        let backend = WinitBackend::behind().map_err(|error| error.to_string())?;
        let held = HeldWindow::new(main)
            .ok_or("a window made by code is no longer released by its close")?;
        let mut steps = Steps::new(LoopTraits::of(&backend), held);
        let ran = autoreleasepool(|_| Box::new(backend).run(&mut steps));
        ran.map_err(|error| error.to_string())?;
        let freed =
            (!steps.held.lives()).then(|| "the end of the loop freed a held window".to_owned());
        let unread = (!steps.typed.is_some_and(char::is_alphabetic))
            .then(|| format!("the key at Q types {:?}, no letter", steps.typed));
        // Every fault said, not the first alone.
        let faults: Vec<_> = steps.fault.into_iter().chain(freed).chain(unread).collect();
        if faults.is_empty() {
            return Ok(None);
        }
        Err(faults.join("; "))
    }
}

#[cfg(target_os = "macos")]
one_test_on_main!(NAME, debug_assertions, apple::run);

#[cfg(not(target_os = "macos"))]
fn main() {}
