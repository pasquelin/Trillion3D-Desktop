//! The header of a real window whose buttons the interface draws, under X11, without the harness: the
//! pointer is moved and pressed by the server itself (the extension XTEST), a manager of windows
//! answers, and the desktop is played by a portal of the test on the bus of the session
//! (`docs/specs/P2-fenetre-carte-graphique-et-affichage/403-fenetre-en-tete/001-fenetre-en-tete.md`).
//!
//! **Run only when asked**: it takes the pointer, and the name of the portal of the settings on the
//! bus. To run it without a screen, with a manager of windows (`xfwm4`, `openbox`):
//!
//! ```text
//! T3DD_WINDOW_LOOP_TESTS=1 dbus-run-session -- xvfb-run --auto-servernum \
//!     sh -c 'xfwm4 & cargo test -p t3dd_system_ui --test drawn_header'
//! ```

/// The `main` of a program of one test of a window, shared by such programs.
#[macro_use]
#[path = "../../t3dd_platform/tests/common/one_test_on_main.rs"]
mod one_test_on_main;

#[cfg(all(debug_assertions, target_os = "linux"))]
#[path = "common/hosted.rs"]
mod hosted;

/// The name of the one test of the binary.
const NAME: &str = "drawn_header";

#[cfg(all(debug_assertions, target_os = "linux"))]
mod x11 {
    use core::sync::atomic::{AtomicBool, Ordering};
    use std::error::Error;

    use t3dd_base::test_support::{TEST_PAUSE, TEST_WAIT_LIMIT, until_within};
    use t3dd_base::{HostKind, HostSet};
    use t3dd_math::{PAIR_PARTS, Rect};
    use t3dd_module::{PresentModule, Switch, SwitchSense};
    use t3dd_platform::test_support::outcome::Ran;
    use t3dd_platform::test_support::{WINDOW_LOOP_NOT_ASKED, window_loop_tests_asked};
    use t3dd_platform::winit_backend::WinitBackend;
    use t3dd_platform::{
        HeaderSide, SystemButtonsRow, WindowButton, WindowChange, WindowClient, WindowHeader,
        WindowId, WindowPart, WindowPartZone,
    };
    use t3dd_system_ui::{DrawnButtons, SystemUi, system_ui};
    use x11rb::connection::Connection as _;
    use x11rb::protocol::xproto::{
        AtomEnum, BUTTON_PRESS_EVENT, BUTTON_RELEASE_EVENT, ConnectionExt as _, KEY_PRESS_EVENT,
        KEY_RELEASE_EVENT, MOTION_NOTIFY_EVENT, MapState,
    };
    use x11rb::protocol::xtest::ConnectionExt as _;
    use x11rb::rust_connection::RustConnection;

    use crate::hosted::{CLOSES_ASKED, Hosted, args, client, run_loop};

    type Done<T> = Result<T, Box<dyn Error + Send + Sync>>;

    static SYSTEM_UI: PresentModule = PresentModule::new(
        t3dd_system_ui::MODULE_NAME,
        &[],
        HostSet::of(&[HostKind::Game]),
        &t3dd_system_ui::MODULE,
    );

    const ROW: SystemButtonsRow = SystemButtonsRow {
        top_pt: 8.0,
        height_pt: 28.0,
        left_pt: 12.0,
    };

    /// Fixed (test): the names of the portal the module reads.
    const SERVICE: &str = "org.freedesktop.portal.Desktop";
    const OBJECT: &str = "/org/freedesktop/portal/desktop";
    const INTERFACE: &str = "org.freedesktop.portal.Settings";
    const SHARED: &str = "org.freedesktop.appearance";
    const PLACEMENT: &str = "button-placement";
    const GNOME: &str = "org.gnome.desktop.wm.preferences";
    const DOUBLE_CLICK: &str = "action-double-click-titlebar";

    /// Fixed (test): the command that says what the desktop chose.
    const DESKTOP: &str = "system_ui.desktop.get";

    /// Fixed (test): the buttons of the pointer, and the key Escape of the keyboard of the server.
    const MAIN_BUTTON: u8 = 1;
    const SECOND_BUTTON: u8 = 3;
    const ESCAPE: u8 = 9;

    /// Fixed (test): how far a drag goes, in pixels, and by how many moves.
    const DRAG_PX: i16 = 60;
    const DRAG_MOVES: i16 = 6;

    /// Fixed (test): between two moves of the button of a double click; the whole stays within the
    /// time of a double click.
    const CLICK_PAUSE: core::time::Duration = core::time::Duration::from_millis(60);

    /// The two ends of a header, as the portal says them.
    type Ends = (Vec<String>, Vec<String>);

    fn ends(left: &[&str], right: &[&str]) -> Ends {
        let names = |end: &[&str]| end.iter().map(|&name| name.to_owned()).collect();
        (names(left), names(right))
    }

    /// The portal of the settings, played.
    #[derive(Default)]
    struct Portal {
        /// Whether it was asked dark or light.
        asked: AtomicBool,
    }

    #[zbus::interface(name = "org.freedesktop.portal.Settings")]
    impl Portal {
        fn read_one(&self, group: &str, key: &str) -> zbus::fdo::Result<zbus::OwnedVariant> {
            let value = match (group, key) {
                (SHARED, PLACEMENT) => {
                    zbus::Variant::from(ends(&["close"], &["minimize", "maximize"]))
                }
                // Busy as it comes: this key alone has no answer the first time.
                (SHARED, "color-scheme") if !self.asked.swap(true, Ordering::Relaxed) => {
                    return Err(zbus::fdo::Error::Failed("busy".to_owned()));
                }
                (SHARED, "color-scheme") => zbus::Variant::from(1_u32),
                (GNOME, DOUBLE_CLICK) => zbus::Variant::from("minimize"),
                (GNOME, "action-right-click-titlebar") => zbus::Variant::from("menu"),
                _ => zbus::Variant::from("appmenu:close"),
            };
            zbus::OwnedVariant::try_from(value)
                .map_err(|error| zbus::fdo::Error::Failed(error.to_string()))
        }
    }

    /// The portal on the bus of the session; served by a thread of zbus while it is held.
    fn portal() -> Done<zbus::Connection> {
        let made = zbus::connection::Builder::session()
            .name(SERVICE)
            .serve_at(OBJECT, Portal::default())
            .build();
        Ok(zbus::block_on(made)?)
    }

    /// Says that the choice `key` of `group` is now `value`.
    fn says(
        portal: &zbus::Connection,
        group: &str,
        key: &str,
        value: zbus::Variant<'_>,
    ) -> Done<()> {
        let none: Option<&str> = None;
        let changed = (group, key, value);
        zbus::block_on(portal.emit_signal(none, OBJECT, INTERFACE, "SettingChanged", &changed))?;
        Ok(())
    }

    /// The server, as the hand of a person.
    struct Hand {
        x11: RustConnection,
        root: u32,
        window: u32,
    }

    impl Hand {
        /// The hand over the one window the manager lists.
        fn new() -> Done<Self> {
            let (x11, screen) = x11rb::connect(None)?;
            let root = x11.setup().roots[screen].root;
            let list = x11.intern_atom(false, b"_NET_CLIENT_LIST")?.reply()?.atom;
            let mut window = None;
            until_within(TEST_WAIT_LIMIT, TEST_PAUSE, &mut || {
                window = words(&x11, root, list).and_then(|windows| windows.first().copied());
                window.is_some()
            });
            let window = window.ok_or("the manager of the windows lists none")?;
            Ok(Self { x11, root, window })
        }

        /// The corner of the window on the screen, and its size.
        fn frame(&self) -> Done<([i16; PAIR_PARTS], [u16; PAIR_PARTS])> {
            let size = self.x11.get_geometry(self.window)?.reply()?;
            let at = self
                .x11
                .translate_coordinates(self.window, self.root, 0, 0)?
                .reply()?;
            Ok(([at.dst_x, at.dst_y], [size.width, size.height]))
        }

        fn fake(&self, kind: u8, detail: u8, [x, y]: [i16; PAIR_PARTS]) -> Done<()> {
            self.x11
                .xtest_fake_input(kind, detail, 0, self.root, x, y, 0)?
                .check()?;
            Ok(())
        }

        /// The point `at_px` of the window, on the screen.
        fn there(&self, at_px: [f64; PAIR_PARTS]) -> Done<[i16; PAIR_PARTS]> {
            let (corner, _) = self.frame()?;
            Ok([
                corner[0] + at_px[0].round() as i16,
                corner[1] + at_px[1].round() as i16,
            ])
        }

        fn moves(&self, at_px: [f64; PAIR_PARTS]) -> Done<()> {
            self.fake(MOTION_NOTIFY_EVENT, 0, self.there(at_px)?)
        }

        /// Puts the pointer over `button`, aimed again at each look: a size the manager gave may not
        /// have come to the module yet. One pixel aside every other time: a pointer already there makes
        /// no event.
        fn goes_over(
            &self,
            ui: &SystemUi,
            window: WindowId,
            button: WindowButton,
            what: &str,
        ) -> Done<()> {
            let mut aside = 0.0;
            let came = until_within(TEST_WAIT_LIMIT, TEST_PAUSE, &mut || {
                aside = 1.0 - aside;
                let there =
                    middle(ui, window, button).and_then(|[x, y]| self.moves([x + aside, y]));
                std::thread::sleep(TEST_PAUSE);
                there.is_ok()
                    && ui
                        .buttons(window)
                        .drawn
                        .is_some_and(|drawn| drawn.hovered == Some(button))
            });
            let last = ui.buttons(window);
            eprintln!("{what}: {last:?}");
            if came {
                Ok(())
            } else {
                Err(format!("{what}: {last:?}").into())
            }
        }

        /// Puts the pointer at `at_px`, away from the buttons, once the module follows it again: a
        /// manager that just let the pointer go may still keep a move for itself.
        fn rests_at(&self, ui: &SystemUi, window: WindowId, at_px: [f64; PAIR_PARTS]) -> Done<()> {
            self.goes_over(ui, window, WindowButton::Close, "the pointer followed")?;
            self.moves(at_px)?;
            waits(
                "the pointer away",
                || ui.buttons(window).drawn,
                |drawn| drawn.is_some_and(|drawn| drawn.hovered.is_none()),
            )?;
            Ok(())
        }

        fn button(&self, button: u8, down: bool) -> Done<()> {
            let kind = if down {
                BUTTON_PRESS_EVENT
            } else {
                BUTTON_RELEASE_EVENT
            };
            self.fake(kind, button, [0, 0])
        }

        /// Presses at `at_px`, where the pointer rests, goes [`DRAG_PX`] further both ways, and lets
        /// go; the manager has the time to take the pointer.
        fn drags(&self, at_px: [f64; PAIR_PARTS]) -> Done<()> {
            let [x, y] = self.there(at_px)?;
            self.button(MAIN_BUTTON, true)?;
            for step in 1..=DRAG_MOVES {
                std::thread::sleep(core::time::Duration::from_millis(100));
                let away = DRAG_PX / DRAG_MOVES * step;
                self.fake(MOTION_NOTIFY_EVENT, 0, [x + away, y + away])?;
            }
            std::thread::sleep(core::time::Duration::from_millis(100));
            self.button(MAIN_BUTTON, false)
        }

        /// Clicks twice where the pointer rests; the manager has the time to take the pointer and to
        /// give it back.
        fn double_clicks(&self) -> Done<()> {
            for down in [true, false, true, false] {
                self.button(MAIN_BUTTON, down)?;
                std::thread::sleep(CLICK_PAUSE);
            }
            Ok(())
        }

        /// How thick the frame of the system is around the window: left, right, top, bottom.
        fn system_frame(&self) -> Done<Option<Vec<u32>>> {
            let name = b"_NET_FRAME_EXTENTS";
            let name = self.x11.intern_atom(false, name)?.reply()?.atom;
            Ok(words(&self.x11, self.window, name))
        }

        /// The windows shown on the screen: a menu is one more.
        fn shown(&self) -> Done<usize> {
            let mut shown = 0;
            for window in self.x11.query_tree(self.root)?.reply()?.children {
                // One gone meanwhile is not shown.
                let attributes = self.x11.get_window_attributes(window)?.reply();
                shown +=
                    usize::from(attributes.is_ok_and(|read| read.map_state == MapState::VIEWABLE));
            }
            Ok(shown)
        }

        /// Whether the manager of the windows says it opens the menu of a window.
        fn manager_has_menu(&self) -> Done<bool> {
            let atom = |name| -> Done<u32> { Ok(self.x11.intern_atom(false, name)?.reply()?.atom) };
            let (supported, menu) = (atom(b"_NET_SUPPORTED")?, atom(b"_GTK_SHOW_WINDOW_MENU")?);
            Ok(words(&self.x11, self.root, supported)
                .is_some_and(|supported| supported.contains(&menu)))
        }
    }

    /// The words of the property `name` of `window`.
    fn words(x11: &RustConnection, window: u32, name: u32) -> Option<Vec<u32>> {
        let read = x11
            .get_property(false, window, name, AtomEnum::ANY, 0, 1024)
            .ok()?
            .reply()
            .ok()?;
        read.value32().map(Iterator::collect)
    }

    /// Waits until `held`, or says `what` with what was read last.
    fn waits<T: core::fmt::Debug>(
        what: &str,
        read: impl Fn() -> T,
        held: impl Fn(&T) -> bool,
    ) -> Done<T> {
        let came = until_within(TEST_WAIT_LIMIT, TEST_PAUSE, &mut || held(&read()));
        let last = read();
        eprintln!("{what}: {last:?}");
        if came {
            Ok(last)
        } else {
            Err(format!("{what}: {last:?}").into())
        }
    }

    /// Waits until the command `name` answers `words`.
    fn says_at_last(hosted: &mut Hosted, name: &str, words: &str) -> Done<()> {
        let mut said = String::new();
        let came = until_within(TEST_WAIT_LIMIT, TEST_PAUSE, &mut || {
            said = hosted.call(name, "{}");
            said.contains(words)
        });
        if came {
            Ok(())
        } else {
            Err(format!("{words}: {said}").into())
        }
    }

    /// The answer of `ask`, asked again while the loop writes what it reads (`window.busy`).
    fn once_free<T, E: core::fmt::Display>(ask: impl Fn() -> Result<T, E>) -> Done<T> {
        let mut answer = ask();
        until_within(TEST_WAIT_LIMIT, TEST_PAUSE, &mut || {
            if answer.is_err() {
                answer = ask();
            }
            answer.is_ok()
        });
        answer.map_err(|error| error.to_string().into())
    }

    /// The buttons of the left, a colon, those of the right.
    fn layout(drawn: &DrawnButtons) -> String {
        let side = |side| {
            let on = drawn
                .buttons
                .iter()
                .flatten()
                .filter(|one| one.side == side);
            on.map(|one| one.button.name())
                .collect::<Vec<_>>()
                .join(",")
        };
        format!("{}:{}", side(HeaderSide::Left), side(HeaderSide::Right))
    }

    /// The middle of `button`, in pixels of the window.
    fn middle(ui: &SystemUi, window: WindowId, button: WindowButton) -> Done<[f64; PAIR_PARTS]> {
        let state = ui.buttons(window);
        let drawn = state.drawn.ok_or("no button drawn")?;
        let one = drawn
            .buttons
            .iter()
            .flatten()
            .find(|one| one.button == button);
        let rect = one.ok_or("this button is not drawn")?.rect_pt;
        Ok(rect.centre().map(|part| part * state.scale))
    }

    fn drive(client: WindowClient) -> Done<()> {
        let mut hosted = Hosted::new(&SYSTEM_UI, client.clone(), &[]);
        let window = hosted.window(WindowHeader::Own);
        let ui = system_ui(&hosted.world).ok_or("the module runs")?;
        let _before = once_free(|| ui.set_row(window, Some(ROW)))?;
        let scale = once_free(|| client.window(window))?.scale;
        let mut parts = once_free(|| ui.part_writer(window))?;
        let _published = parts.publish(&[WindowPartZone {
            part: WindowPart::Drag,
            rect_px: Rect {
                left: 0.0,
                top: 0.0,
                width: 4096.0,
                height: 44.0 * scale,
            },
        }]);
        let hand = Hand::new()?;
        let drawn = || ui.buttons(window).drawn;

        // The desktop, whose portal comes after the program, then a change of it: the key left
        // without its answer is asked again.
        says_at_last(&mut hosted, DESKTOP, "\"source\":\"refused\"")?;
        let portal = portal()?;
        waits("the layout of the desktop", drawn, |drawn| {
            drawn.is_some_and(|drawn| {
                layout(&drawn) == "close:minimize,maximize" && drawn.dark.is_none()
            })
        })?;
        let placed = ends(&[], &["minimize", "maximize", "close"]);
        says(&portal, SHARED, PLACEMENT, zbus::Variant::from(placed))?;
        waits("the layout changed", drawn, |drawn| {
            drawn.is_some_and(|drawn| {
                layout(&drawn) == ":minimize,maximize,close" && drawn.dark == Some(true)
            })
        })?;
        says_at_last(&mut hosted, DESKTOP, "\"source\":\"followed\"")?;

        // Under the pointer, then maximised and given back.
        hand.goes_over(
            &ui,
            window,
            WindowButton::Close,
            "the button under the pointer",
        )?;
        let maximized = || client.window(window).is_ok_and(|view| view.maximized);
        let (from, small) = hand.frame()?;
        for wanted in [true, false] {
            hand.goes_over(
                &ui,
                window,
                WindowButton::Maximize,
                "over the maximise button",
            )?;
            hand.button(MAIN_BUTTON, true)?;
            waits("held down", drawn, |drawn| {
                drawn.is_some_and(|drawn| drawn.pressed == Some(WindowButton::Maximize))
            })?;
            hand.button(MAIN_BUTTON, false)?;
            waits("maximised, or given back", maximized, |now| *now == wanted)?;
            waits("the button that gives back", drawn, |drawn| {
                drawn.is_some_and(|drawn| drawn.restores == wanted)
            })?;
        }
        waits(
            "the place and the size given back",
            || hand.frame().ok(),
            |frame| *frame == Some((from, small)),
        )?;

        // Clicked twice: the first press starts a move, for which the manager takes the pointer, and
        // often the focus.
        let head = [200.0 * scale, 22.0 * scale];
        let maximise = zbus::Variant::from("toggle-maximize");
        says(&portal, GNOME, DOUBLE_CLICK, maximise)?;
        says_at_last(&mut hosted, DESKTOP, "\"double_click_used\":\"maximize\"")?;
        for wanted in [true, false] {
            hand.rests_at(&ui, window, head)?;
            hand.double_clicks()?;
            waits("clicked twice", maximized, |now| *now == wanted)?;
            waits("its buttons after two clicks", drawn, |drawn| {
                drawn.is_some_and(|drawn| drawn.restores == wanted)
            })?;
        }
        waits(
            "given back by two clicks",
            || hand.frame().ok(),
            |frame| *frame == Some((from, small)),
        )?;

        // Moved by its header, resized by its corner: the manager of the windows does both.
        hand.rests_at(&ui, window, head)?;
        hand.drags(head)?;
        waits(
            "moved",
            || hand.frame().ok(),
            |frame| {
                frame.is_some_and(|(at, size)| at[0] > from[0] && at[1] > from[1] && size == small)
            },
        )?;
        let corner = small.map(|side| f64::from(side) - 2.0);
        hand.rests_at(&ui, window, corner)?;
        hand.drags(corner)?;
        waits(
            "resized",
            || hand.frame().ok(),
            |frame| frame.is_some_and(|(_, size)| size[0] > small[0] && size[1] > small[1]),
        )?;

        // Put by the program under a pointer that rests on the content: the press is on the header
        // that came there, which the system did not say.
        hand.rests_at(&ui, window, [head[0], 100.0 * scale])?;
        let (at, size) = hand.frame()?;
        let down = (100.0 * scale - head[1]).round() as i16;
        let under = [at[0], at[1] + down];
        let place = WindowChange::Position(under.map(i32::from));
        once_free(|| client.request_changes(window, core::slice::from_ref(&place)))?;
        waits(
            "put under the pointer",
            || {
                let said = client.window(window).map(|view| view.position_px).ok();
                (hand.frame().ok(), said)
            },
            |seen| *seen == (Some((under, size)), Some(under.map(i32::from))),
        )?;
        hand.drags(head)?;
        waits(
            "moved from under a pointer that rested",
            || hand.frame().ok(),
            |frame| *frame == Some((under.map(|part| part + DRAG_PX), size)),
        )?;

        // The menu of the window, or its refusal said.
        let has_menu = hand.manager_has_menu()?;
        let before = hand.shown()?;
        hand.rests_at(&ui, window, head)?;
        // Held as a hand holds it: the button that is down keeps the pointer from the manager.
        hand.button(SECOND_BUTTON, true)?;
        std::thread::sleep(CLICK_PAUSE);
        hand.button(SECOND_BUTTON, false)?;
        if has_menu {
            waits(
                "the menu",
                || hand.shown().ok(),
                |now| now.is_some_and(|now| now > before),
            )?;
            hand.fake(KEY_PRESS_EVENT, ESCAPE, [0, 0])?;
            hand.fake(KEY_RELEASE_EVENT, ESCAPE, [0, 0])?;
            waits(
                "the menu gone",
                || hand.shown().ok(),
                |now| *now == Some(before),
            )?;
        } else {
            says_at_last(&mut hosted, "system_ui.status", "window.menu_unavailable")?;
        }
        eprintln!("the manager of the windows has a menu: {has_menu}");

        // The module off: the window has the frame of the system, by which the person closes it; on
        // again, it has our buttons alone.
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
                "the frame of the system",
                || hand.system_frame().ok().flatten(),
                |frame| {
                    frame
                        .as_ref()
                        .is_some_and(|sides| (sides.get(2) > Some(&0)) == framed)
                },
            )?;
            if framed && ui.buttons(window).drawn.is_some() {
                return Err("the module that stopped draws no button".into());
            }
        }

        // Closed: the program is asked, once.
        let ui = system_ui(&hosted.world).ok_or("the module runs again")?;
        let _before = once_free(|| ui.set_row(window, Some(ROW)))?;
        hand.goes_over(&ui, window, WindowButton::Close, "over the close button")?;
        hand.button(MAIN_BUTTON, true)?;
        hand.button(MAIN_BUTTON, false)?;
        waits(
            "the close asked",
            || CLOSES_ASKED.load(Ordering::Relaxed),
            |asked| *asked == 1,
        )?;
        eprintln!(
            "{}",
            hosted.call("system_ui.buttons.get", &args(window, ""))
        );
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
        let driver = std::thread::spawn(move || drive(driven).map_err(|error| error.to_string()));
        run_loop(&client, Box::new(backend));
        driver
            .join()
            .unwrap_or_else(|_| Err("the driver panicked".to_owned()))
            .map(|()| None)
    }
}

one_test_on_main!(NAME, all(debug_assertions, target_os = "linux"), x11::run);
