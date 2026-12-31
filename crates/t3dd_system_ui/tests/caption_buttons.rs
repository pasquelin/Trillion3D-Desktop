//! The header of a real window under Windows, without the harness: the buttons of the interface, then
//! those Windows draws itself, moved over and pressed by the pointer of the system; the menu of the
//! application behind its icon, with each
//! (`docs/specs/P2-fenetre-carte-graphique-et-affichage/403-fenetre-en-tete/001-fenetre-en-tete.md`,
//! `docs/specs/P2-fenetre-carte-graphique-et-affichage/404-fenetre-menu-natif/001-fenetre-menu-natif.md`).
//!
//! **Run only when asked**: it takes the pointer. Leave the mouse alone meanwhile:
//!
//! ```text
//! $env:T3DD_WINDOW_LOOP_TESTS = "1"; cargo test -p t3dd_system_ui --test caption_buttons
//! ```

/// The `main` of a program of one test of a window, shared by such programs.
#[macro_use]
#[path = "../../t3dd_platform/tests/common/one_test_on_main.rs"]
mod one_test_on_main;

#[cfg(all(debug_assertions, windows))]
#[path = "common/hosted.rs"]
mod hosted;

/// The name of the one test of the binary.
const NAME: &str = "caption_buttons";

#[cfg(all(debug_assertions, windows))]
mod real_window {
    use core::sync::atomic::Ordering;
    use core::time::Duration;
    use std::error::Error;

    use t3dd_base::test_support::{TEST_PAUSE, until_within};
    use t3dd_base::{HostKind, HostSet};
    use t3dd_math::{PAIR_PARTS, Rect};
    use t3dd_module::{PresentModule, Switch, SwitchSense};
    use t3dd_platform::test_support::outcome::Ran;
    use t3dd_platform::test_support::{WINDOW_LOOP_NOT_ASKED, window_loop_tests_asked};
    use t3dd_platform::winit_backend::WinitBackend;
    use t3dd_platform::{
        SystemButtonsRow, WindowButton, WindowChange, WindowClient, WindowHeader, WindowId,
        WindowMode, WindowPart, WindowPartZone,
    };
    use t3dd_system_ui::{
        HeaderClick, HeaderSettings, InterfaceBecause, MenuChoice, MenuFrom, MenuOrigin, SystemUi,
        system_ui,
    };
    use t3dd_win32_bridge::test_support::{Hand, Key, MouseButton, menu_open, menu_rows};

    use crate::hosted::{CLOSES_ASKED, Hosted, args, client, run_loop};

    type Done<T> = Result<T, Box<dyn Error + Send + Sync>>;

    static SYSTEM_UI: PresentModule = PresentModule::new(
        t3dd_system_ui::MODULE_NAME,
        &[],
        HostSet::of(&[HostKind::Game]),
        &t3dd_system_ui::MODULE,
    );

    const ROW: SystemButtonsRow = SystemButtonsRow {
        top_pt: 0.0,
        height_pt: 40.0,
        left_pt: 12.0,
    };

    /// Fixed (test): the longest wait for one step, short: a fault is said while its cause is near.
    const STEP: Duration = Duration::from_secs(10);
    /// Fixed (test): between two moves of the hand.
    const PAUSE: Duration = Duration::from_millis(60);
    /// Fixed (test): how long the pointer rests, for a leave said by mistake to come.
    const REST: Duration = Duration::from_millis(400);
    /// Fixed (test): how far a drag goes, in pixels, and by how many moves.
    const DRAG_PX: f64 = 60.0;
    const DRAG_MOVES: u32 = 6;

    /// Fixed (format): the parts of a window, as Windows numbers them.
    const CONTENT: usize = 1;
    const MINIMIZES: usize = 8;
    const MAXIMIZES: usize = 9;
    const CLOSES: usize = 20;

    /// The icon of the header, in points of the window.
    const ICON_PT: [f64; 4] = [48.0, 6.0, 28.0, 28.0];

    /// The menus of the application of the test.
    const MENUS: &str = "{\"rows\":[{\"id\":1,\"kind\":\"menu\",\"words\":\"File\"},\
        {\"id\":2,\"under\":1,\"words\":\"Save\"},{\"id\":3,\"kind\":\"menu\",\"words\":\"Edit\"},\
        {\"id\":4,\"under\":3,\"words\":\"Copy\"}]}";
    /// Fixed (format): the rows Windows gives the menu of a window, the line comprised: restore, move,
    /// resize, minimise, maximise, a line, close; and the place of the one that moves.
    const OF_WINDOW: usize = 7;
    const MOVES: usize = 1;

    /// Waits until `held`, or says `what` with what was read last.
    fn waits<T: core::fmt::Debug>(
        what: &str,
        read: impl Fn() -> T,
        held: impl Fn(&T) -> bool,
    ) -> Done<T> {
        let came = until_within(STEP, TEST_PAUSE, &mut || held(&read()));
        let last = read();
        eprintln!("{what}: {last:?}");
        if came {
            Ok(last)
        } else {
            Err(format!("{what}: {last:?}").into())
        }
    }

    /// The answer of `ask`, asked again while the loop writes what it reads (`window.busy`).
    fn once_free<T, E: core::fmt::Display>(ask: impl Fn() -> Result<T, E>) -> Done<T> {
        let mut answer = ask();
        until_within(STEP, TEST_PAUSE, &mut || {
            if answer.is_err() {
                answer = ask();
            }
            answer.is_ok()
        });
        answer.map_err(|error| error.to_string().into())
    }

    /// The window of the test, the module that serves it, and the hand over it.
    struct Tried<'a> {
        client: &'a WindowClient,
        ui: SystemUi,
        window: WindowId,
        hand: Hand,
        scale: f64,
    }

    impl Tried<'_> {
        /// The middle of `button`, in pixels: of the interface, or one of the thirds of those of Windows.
        fn middle(&self, button: WindowButton) -> Done<[f64; PAIR_PARTS]> {
            let state = self.ui.buttons(self.window);
            if let Some(drawn) = state.drawn {
                let mut buttons = drawn.buttons.iter().flatten();
                let one = buttons.find(|one| one.button == button);
                let rect = one.ok_or("this button is not drawn")?.rect_pt;
                return Ok(rect.centre().map(|part| part * state.scale));
            }
            let whole = state.rect_px().ok_or("no buttons")?;
            let sixths = match button {
                WindowButton::Minimize => 1.0,
                WindowButton::Maximize => 3.0,
                WindowButton::Close => 5.0,
            };
            let left = whole.left + whole.width * sixths / 6.0;
            Ok([left, whole.centre()[1]])
        }

        /// Puts the pointer at `at_px`; one pixel aside first, for a move that is one.
        fn goes(&self, at_px: [f64; PAIR_PARTS]) -> Done<()> {
            for aside in [1.0, 0.0] {
                if !self.hand.moves([at_px[0] + aside, at_px[1]]) {
                    return Err("the pointer does not move".into());
                }
                std::thread::sleep(PAUSE);
            }
            Ok(())
        }

        fn presses(&self, button: MouseButton, down: bool) -> Done<()> {
            let taken = self.hand.button(button, down);
            std::thread::sleep(PAUSE);
            taken.then_some(()).ok_or_else(|| "no press taken".into())
        }

        fn clicks(&self, button: WindowButton) -> Done<()> {
            self.goes(self.middle(button)?)?;
            self.presses(MouseButton::Main, true)?;
            self.presses(MouseButton::Main, false)
        }

        /// Presses at `at_px`, goes [`DRAG_PX`] further both ways, and lets go.
        fn drags(&self, at_px: [f64; PAIR_PARTS]) -> Done<()> {
            self.goes(at_px)?;
            let from = self.hand.frame().ok_or("a window")?;
            self.presses(MouseButton::Main, true)?;
            for step in 1..=DRAG_MOVES {
                let away = DRAG_PX * f64::from(step) / f64::from(DRAG_MOVES);
                let now = self.hand.frame().ok_or("a window")?;
                // The point is one of the screen, the window moving under the pointer.
                let at = [
                    from.left - now.left + at_px[0] + away,
                    from.top - now.top + at_px[1] + away,
                ];
                let _moved = self.hand.moves(at);
                std::thread::sleep(PAUSE);
            }
            self.presses(MouseButton::Main, false)
        }

        fn maximized(&self) -> bool {
            self.client
                .window(self.window)
                .is_ok_and(|view| view.maximized)
        }

        /// Maximised by the button that does, then given back by it.
        fn maximizes_and_back(&self, whose: &str) -> Done<()> {
            let before = self.hand.frame();
            for wanted in [true, false] {
                self.clicks(WindowButton::Maximize)?;
                waits(whose, || self.maximized(), |now| *now == wanted)?;
                std::thread::sleep(REST);
            }
            waits(
                "the place given back",
                || self.hand.frame(),
                |now| *now == before,
            )?;
            Ok(())
        }

        fn change(&self, change: WindowChange) -> Done<()> {
            once_free(|| {
                self.client
                    .request_changes(self.window, core::slice::from_ref(&change))
            })?;
            Ok(())
        }

        /// The buttons of the interface, and the parts of the header around them.
        fn the_interface_draws(&self) -> Done<()> {
            let drawn = || self.ui.buttons(self.window).drawn;
            waits(
                "the buttons of the interface",
                || self.ui.buttons(self.window).interface_because,
                |because| *because == Some(InterfaceBecause::ImageOpaque),
            )?;
            let maximize = self.middle(WindowButton::Maximize)?;
            let head = [200.0 * self.scale, 20.0 * self.scale];
            waits(
                "Windows is told the button that maximises, and it alone",
                || {
                    let close = self.middle(WindowButton::Close).ok();
                    [Some(maximize), close, Some(head)]
                        .map(|at| at.and_then(|at| self.hand.part_said(at)))
                },
                |said| *said == [Some(MAXIMIZES), Some(CONTENT), Some(CONTENT)],
            )?;
            self.goes(maximize)?;
            std::thread::sleep(REST);
            waits("the pointer over it, at rest", drawn, |drawn| {
                drawn.is_some_and(|drawn| drawn.hovered == Some(WindowButton::Maximize))
            })?;
            self.goes([head[0], 200.0 * self.scale])?;
            waits("the pointer gone", drawn, |drawn| {
                drawn.is_some_and(|drawn| drawn.hovered.is_none())
            })?;
            // Straight out of the window from the button: the last word is of that button.
            self.goes(maximize)?;
            waits("back over it", drawn, |drawn| {
                drawn.is_some_and(|drawn| drawn.hovered == Some(WindowButton::Maximize))
            })?;
            self.goes([maximize[0], -40.0])?;
            waits("out of the window", drawn, |drawn| {
                drawn.is_some_and(|drawn| drawn.hovered.is_none())
            })?;
            // Pressed, then let go elsewhere: nothing.
            self.goes(maximize)?;
            self.presses(MouseButton::Main, true)?;
            waits("held down", drawn, |drawn| {
                drawn.is_some_and(|drawn| drawn.pressed == Some(WindowButton::Maximize))
            })?;
            self.goes(head)?;
            self.presses(MouseButton::Main, false)?;
            std::thread::sleep(REST);
            if self.maximized() {
                return Err("a press let go elsewhere maximised the window".into());
            }
            self.maximizes_and_back("maximised by our button, and back")
        }

        /// Windows takes its buttons while the pointer is over ours that maximises; the pointer leaves the
        /// window, then ours come back: none is under it. Fault posed: the leave of our button read only
        /// while ours are drawn → the last look is red.
        fn the_pointer_is_followed_through_a_change(&self) -> Done<()> {
            let hovered = || self.ui.buttons(self.window).drawn.map(|it| it.hovered);
            let maximize = self.middle(WindowButton::Maximize)?;
            self.goes(maximize)?;
            waits("over ours", hovered, |over| {
                *over == Some(Some(WindowButton::Maximize))
            })?;
            once_free(|| self.ui.say_image_lets_through(self.window, true))?;
            waits("Windows has them", hovered, Option::is_none)?;
            self.goes([maximize[0], -40.0])?;
            std::thread::sleep(REST);
            once_free(|| self.ui.say_image_lets_through(self.window, false))?;
            waits("ours again, the pointer gone", hovered, |over| {
                *over == Some(None)
            })?;
            Ok(())
        }

        /// The window moved, resized, and maximised by two presses, by its header; its menu.
        fn the_header_answers(&self, head: [f64; PAIR_PARTS]) -> Done<()> {
            let from = self.hand.frame().ok_or("a window")?;
            self.drags(head)?;
            waits(
                "moved by its header",
                || self.hand.frame(),
                |now| {
                    now.is_some_and(|now| {
                        now.left > from.left && now.top > from.top && now.width == from.width
                    })
                },
            )?;
            std::thread::sleep(Duration::from_millis(600));
            let from = self.hand.frame().ok_or("a window")?;
            self.drags([from.width - 3.0, from.height - 3.0])?;
            waits(
                "resized by its corner",
                || self.hand.frame(),
                |now| now.is_some_and(|now| now.width > from.width && now.height > from.height),
            )?;
            for wanted in [true, false] {
                std::thread::sleep(Duration::from_millis(600));
                self.goes(head)?;
                for down in [true, false, true, false] {
                    self.presses(MouseButton::Main, down)?;
                }
                waits("two presses", || self.maximized(), |now| *now == wanted)?;
            }
            self.goes(head)?;
            self.presses(MouseButton::Second, true)?;
            self.presses(MouseButton::Second, false)?;
            waits("the menu of the window", menu_open, |open| *open)?;
            // A press on the content closes it, and goes nowhere else.
            self.goes([head[0], 300.0 * self.scale])?;
            self.presses(MouseButton::Main, true)?;
            self.presses(MouseButton::Main, false)?;
            waits("the menu closed", menu_open, |open| !*open)?;
            Ok(())
        }

        /// The sign of the button that closes is drawn in the middle of its third of `place`, where the
        /// interface draws nothing: more than one colour. One pixel in two, a read being slow.
        fn signs_drawn(&self, what: &str, place: Rect) -> Done<()> {
            let [middle, half] = [place.left + place.width * 5.0 / 6.0, 6.0];
            let sign = Rect {
                left: middle - half,
                top: place.centre()[1] - half,
                width: 2.0 * half,
                height: 2.0 * half,
            };
            waits(
                what,
                || {
                    let mut seen = self.hand.colours(sign, 2);
                    seen.sort_unstable();
                    seen.dedup();
                    seen.len()
                },
                |colours| *colours > 1,
            )?;
            Ok(())
        }

        /// The buttons of Windows, in the same header, once the image lets them be seen.
        fn windows_draws(&self) -> Done<()> {
            let place = self.ui.buttons(self.window).rect_px();
            once_free(|| self.ui.say_image_lets_through(self.window, true))?;
            let state = waits(
                "the buttons of Windows",
                || self.ui.buttons(self.window),
                |state| state.drawn.is_none() && state.rect_px().is_some(),
            )?;
            let there = state.rect_px().ok_or("the buttons of Windows")?;
            let frame = self.hand.frame().ok_or("a window")?;
            if !(there.left > frame.width / 2.0 && there.right() <= frame.width && there.top >= 0.0)
            {
                return Err(format!("not at the end of the header: {there:?}, {place:?}").into());
            }
            let parts = || {
                [
                    WindowButton::Minimize,
                    WindowButton::Maximize,
                    WindowButton::Close,
                ]
                .map(|button| {
                    let at = self.middle(button).ok()?;
                    self.hand.part_said(at)
                })
            };
            let whole = |said: &[Option<usize>; 3]| {
                *said == [Some(MINIMIZES), Some(MAXIMIZES), Some(CLOSES)]
            };
            waits("the parts Windows says of its buttons", parts, whole)?;
            self.change(WindowChange::Maximized(true))?;
            let maximized = waits(
                "the window maximised",
                || self.ui.buttons(self.window).rect_px(),
                // Whole inside the content, whose top is the one of the screen.
                |now| now.is_some_and(|now| now.right() > there.right() && now.top >= 0.0),
            )?;
            waits("their parts there", parts, whole)?;
            let place = maximized.ok_or("a place")?;
            self.goes([200.0, 300.0])?;
            self.signs_drawn("the sign that closes, there", place)?;
            self.change(WindowChange::Maximized(false))?;
            waits(
                "the window as it was",
                || self.ui.buttons(self.window).rect_px(),
                |now| *now == Some(there),
            )?;
            self.goes([200.0, 200.0])?;
            self.signs_drawn("the sign that closes", there)?;
            self.maximizes_and_back("maximised by the button of Windows, and back")?;
            self.clicks(WindowButton::Minimize)?;
            let minimized = || {
                let view = self.client.window(self.window);
                view.is_ok_and(|view| view.minimized)
            };
            waits("minimised by the button of Windows", minimized, |now| *now)?;
            self.change(WindowChange::Minimized(false))?;
            waits("back on the screen", minimized, |now| !*now)?;
            self.hand.brings_forward();
            std::thread::sleep(REST);
            Ok(())
        }

        fn taps(&self, keys: &[Key]) -> Done<()> {
            for key in keys {
                for down in [true, false] {
                    if !self.hand.key(*key, down, false) {
                        return Err(format!("the window takes no key: {key:?}").into());
                    }
                }
                std::thread::sleep(PAUSE);
            }
            Ok(())
        }

        fn chooses(&self, row: u32, origin: MenuOrigin) -> Done<()> {
            let mut came = None;
            until_within(STEP, TEST_PAUSE, &mut || {
                came = self.ui.next_menu_choice();
                came.is_some()
            });
            let from = MenuFrom::Bar;
            let wanted = MenuChoice { from, row, origin };
            (came == Some(wanted))
                .then_some(())
                .ok_or_else(|| format!("{came:?} instead of {wanted:?}").into())
        }

        /// The menu open, whole: the menus of the application, a line, the rows of the window.
        fn menu_whole(&self, what: &str) -> Done<Vec<(String, bool)>> {
            waits(what, menu_rows, |rows| {
                let words: Vec<&str> = rows.iter().map(|(words, _)| words.as_str()).collect();
                words.starts_with(&["File", "Edit", ""]) && rows.len() == 3 + OF_WINDOW
            })
        }

        /// The menu closed, and still so after a rest: nothing opens it again.
        fn menu_closed(&self, what: &str) -> Done<()> {
            waits(what, menu_open, |open| !*open)?;
            std::thread::sleep(REST);
            if menu_open() {
                return Err(format!("{what}: open again").into());
            }
            Ok(())
        }

        /// The menu of the application, closed when the test fails: open, it would hold the main thread,
        /// and the test would never end.
        fn the_menu_of_the_application(&self, hosted: &mut Hosted) -> Done<()> {
            let done = self.the_menu_answers(hosted);
            if done.is_err() && menu_open() {
                let _closed = self.taps(&[Key::Escape; 3]);
            }
            done
        }

        /// By its icon, by the keys, by commands; its rows and those of the window chosen by a person.
        fn the_menu_answers(&self, hosted: &mut Hosted) -> Done<()> {
            hosted.call("system_ui.app_menu.set", MENUS);
            waits(
                "the menus shown",
                || self.ui.app_menu_shown(),
                |shown| *shown,
            )?;
            let icon = Rect::of(ICON_PT.map(|part| part * self.scale)).centre();
            let clicks = || -> Done<()> {
                self.goes(icon)?;
                self.presses(MouseButton::Main, true)?;
                self.presses(MouseButton::Main, false)
            };
            clicks()?;
            self.menu_whole("by its icon")?;
            let said = hosted.call("system_ui.app_menu.get", "{}");
            if !said.contains("\"open_in\":\"") {
                return Err(said.into());
            }
            // File, its first row, then that row.
            self.taps(&[Key::Down, Key::Enter, Key::Enter])?;
            self.chooses(2, MenuOrigin::Person)?;
            self.menu_closed("chosen")?;

            clicks()?;
            self.menu_whole("by its icon again")?;
            std::thread::sleep(REST);
            clicks()?;
            self.menu_closed("by a second click on the icon")?;

            let over = args(self.window, "");
            hosted.call("system_ui.app_menu.open", &over);
            self.menu_whole("by a command")?;
            hosted.call("system_ui.app_menu.close", "{}");
            self.menu_closed("closed by a command")?;
            hosted.call("system_ui.app_menu.open", &over);
            self.menu_whole("by a command again")?;
            hosted.call("system_ui.menu.simulate", "{\"row\":4}");
            self.chooses(4, MenuOrigin::Command)?;
            self.menu_closed("closed by the choice of a command")?;

            for key in [Key::Alt, Key::F10] {
                self.taps(&[key])?;
                self.menu_whole(&format!("by {key:?}"))?;
                hosted.call("system_ui.app_menu.close", "{}");
                self.menu_closed("closed")?;
            }
            let with_alt = |key: Key| {
                for (key, down, with_alt) in [
                    (Key::Alt, true, true),
                    (key, true, true),
                    (key, false, true),
                    (Key::Alt, false, false),
                ] {
                    let _taken = self.hand.key(key, down, with_alt);
                    // Windows posts the sign of a key once the key is read: before the next one, as
                    // under a hand.
                    std::thread::sleep(PAUSE);
                }
            };
            // Windows opens this one by itself: the menu of the window alone.
            with_alt(Key::Space);
            waits("by Alt+Space", menu_rows, |rows| rows.len() == OF_WINDOW)?;
            self.taps(&[Key::Escape])?;
            self.menu_closed("closed by the keyboard")?;
            with_alt(Key::W);
            std::thread::sleep(REST);
            if menu_open() {
                return Err("Alt with a letter opened the menu".into());
            }

            // The rows of Windows act: from the end, the one that closes, then the one that maximises.
            hosted.call("system_ui.app_menu.open", &over);
            let rows = self.menu_whole("to maximise")?;
            if rows[3 + MOVES].1 {
                return Err(format!("a window that does not move: {rows:?}").into());
            }
            self.taps(&[Key::Up, Key::Up, Key::Enter])?;
            waits("maximised by its menu", || self.maximized(), |now| *now)?;
            hosted.call("system_ui.app_menu.open", &over);
            let rows = self.menu_whole("to give back")?;
            if !rows[3 + MOVES].1 {
                return Err(format!("a window maximised that moves: {rows:?}").into());
            }
            self.taps(&[Key::Down, Key::Down, Key::Down, Key::Enter])?;
            waits("given back by its menu", || self.maximized(), |now| !*now)?;

            // Taken away: the menu of the window has nothing of ours left.
            hosted.call("system_ui.app_menu.set", "{}");
            waits(
                "the menus gone",
                || self.ui.app_menu_shown(),
                |shown| !*shown,
            )?;
            clicks()?;
            waits("the menu of the window alone", menu_rows, |rows| {
                rows.len() == OF_WINDOW
            })?;
            clicks()?;
            waits("closed", menu_open, |open| !*open)?;
            std::thread::sleep(REST);
            Ok(())
        }

        /// In full screen, the interface draws them; Windows draws its own again after it.
        fn full_screen_and_back(&self) -> Done<()> {
            let because = || self.ui.buttons(self.window).interface_because;
            self.change(WindowChange::Mode(WindowMode::Borderless { display: None }))?;
            waits("in full screen", because, |because| {
                *because == Some(InterfaceBecause::FullScreen)
            })?;
            self.change(WindowChange::Mode(WindowMode::Windowed))?;
            waits("out of it", because, Option::is_none)?;
            std::thread::sleep(REST);
            Ok(())
        }
    }

    impl Tried<'_> {
        /// The middle button on the header of the window maximised puts it under the other one, where it
        /// stays: `winit` maximises it again at each change of its level, which does not bring it back.
        fn goes_under_maximized(&self, head: [f64; PAIR_PARTS]) -> Done<()> {
            self.change(WindowChange::Maximized(true))?;
            waits("maximised", || self.maximized(), |now| *now)?;
            self.hand.brings_forward();
            self.hand.uncovers();
            waits("over the other", || self.hand.over_another(), |over| *over)?;
            self.goes(head)?;
            self.presses(MouseButton::Middle, true)?;
            self.presses(MouseButton::Middle, false)?;
            waits(
                "under the other",
                || self.hand.over_another(),
                |over| !*over,
            )?;
            std::thread::sleep(REST);
            if self.hand.over_another() || !self.maximized() {
                return Err("the window put under the others came back".into());
            }
            self.change(WindowChange::Maximized(false))?;
            waits("its size again", || self.maximized(), |now| !*now)?;
            self.hand.brings_forward();
            self.hand.uncovers();
            std::thread::sleep(REST);
            Ok(())
        }
    }

    fn drive(client: &WindowClient) -> Done<()> {
        let mut hosted = Hosted::new(
            &SYSTEM_UI,
            client.clone(),
            &[Box::new(HeaderSettings {
                middle_click: HeaderClick::Lower,
                ..HeaderSettings::default()
            })],
        );
        let window = hosted.window(WindowHeader::Own);
        let ui = system_ui(&hosted.world).ok_or("the module runs")?;
        let _before = once_free(|| ui.set_row(window, Some(ROW)))?;
        let scale = once_free(|| client.window(window))?.scale;
        let mut parts = once_free(|| ui.part_writer(window))?;
        let _published = parts.publish(&[
            WindowPartZone {
                part: WindowPart::Drag,
                rect_px: Rect {
                    left: 0.0,
                    top: 0.0,
                    width: 4096.0,
                    height: 40.0 * scale,
                },
            },
            WindowPartZone {
                part: WindowPart::WindowMenu,
                rect_px: Rect::of(ICON_PT.map(|part| part * scale)),
            },
        ]);
        let hand = Hand::over_title("header").ok_or("the window of the test")?;
        let mut tried = Tried {
            client,
            ui,
            window,
            hand,
            scale,
        };
        tried.change(WindowChange::Position([60, 60]))?;
        hand.brings_forward();
        std::thread::sleep(REST);
        let head = [200.0 * scale, 20.0 * scale];

        tried.the_interface_draws()?;
        tried.the_pointer_is_followed_through_a_change()?;
        tried.the_header_answers(head)?;
        tried.the_menu_of_the_application(&mut hosted)?;
        tried.windows_draws()?;
        tried.the_header_answers(head)?;
        tried.the_menu_of_the_application(&mut hosted)?;
        tried.full_screen_and_back()?;
        let said = hosted.call("system_ui.buttons.get", &args(window, ""));
        eprintln!("{said}");
        if !said.contains("\"interface_because\":null") {
            return Err(said.into());
        }
        let _other = hosted.window(WindowHeader::System);
        tried.goes_under_maximized(head)?;

        // The module off: the title bar of the system, by which the person closes the window; on again,
        // our header alone.
        for (sense, framed) in [
            (SwitchSense::Off { cascade: false }, true),
            (SwitchSense::On, false),
        ] {
            let switch = Switch {
                sense,
                admin: true,
                invocation: 0,
            };
            let board = hosted.host.board();
            let _asked = board
                .request(t3dd_system_ui::MODULE_NAME.0, switch)
                .map_err(|error| error.to_string())?;
            hosted.serves_until("the module switched", |hosted| {
                system_ui(&hosted.world).is_none() == framed
            });
            waits(
                "the title bar of the system",
                || {
                    let content = client.window(window).ok()?.size_px[1];
                    Some(hand.frame()?.height - f64::from(content))
                },
                |bar| bar.is_some_and(|bar| (bar > 20.0) == framed),
            )?;
        }

        // Closed by the button of Windows: the program is asked, once.
        tried.ui = system_ui(&hosted.world).ok_or("the module runs again")?;
        let _before = once_free(|| tried.ui.set_row(window, Some(ROW)))?;
        once_free(|| tried.ui.say_image_lets_through(window, true))?;
        waits(
            "the buttons of Windows again",
            || tried.ui.buttons(window),
            |state| state.drawn.is_none() && state.rect_pt.is_some(),
        )?;
        tried.clicks(WindowButton::Close)?;
        waits(
            "the close asked",
            || CLOSES_ASKED.load(Ordering::Relaxed),
            |asked| *asked == 1,
        )?;
        Ok(())
    }

    pub(crate) fn run() -> Ran {
        if !window_loop_tests_asked() {
            return Ok(Some(WINDOW_LOOP_NOT_ASKED));
        }
        let backend = WinitBackend::new()
            .map_err(|refused| format!("the loop of winit is refused: {refused}"))?;
        let client = client();
        let driven = client.clone();
        // `Hosted` asks the loop to leave as it drops, a panic included.
        let driver = std::thread::spawn(move || drive(&driven).map_err(|error| error.to_string()));
        run_loop(&client, Box::new(backend));
        driver
            .join()
            .unwrap_or_else(|_| Err("the driver panicked".to_owned()))
            .map(|()| None)
    }
}

one_test_on_main!(NAME, all(debug_assertions, windows), real_window::run);
