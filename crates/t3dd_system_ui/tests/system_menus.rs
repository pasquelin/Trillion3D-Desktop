//! The menus of the system, made and read back through AppKit on the main thread, without the
//! harness: no window, no menu opened
//! (`docs/specs/P2-fenetre-carte-graphique-et-affichage/404-fenetre-menu-natif/001-fenetre-menu-natif.md`).

/// The `main` of a program of one test on the main thread.
#[macro_use]
#[path = "../../t3dd_platform/tests/common/one_test_on_main.rs"]
mod one_test_on_main;

#[cfg(all(debug_assertions, target_os = "macos"))]
#[path = "common/hosted.rs"]
mod hosted;

/// The name of the one test of the binary.
const NAME: &str = "system_menus";

#[cfg(all(debug_assertions, target_os = "macos"))]
mod apple {
    use std::sync::{Arc, mpsc};

    use objc2::MainThreadMarker;
    use objc2::rc::{Retained, Weak, autoreleasepool};
    use objc2_app_kit::{
        NSApplication, NSControlStateValueOn, NSEventModifierFlags, NSMenu, NSMenuItem,
    };
    use t3dd_base::test_support::{TEST_PAUSE, TEST_WAIT_LIMIT, until_within};
    use t3dd_base::{HostKind, HostSet, Nanos};
    use t3dd_module::PresentModule;
    use t3dd_platform::conformance::{NativeLog, ReferenceBackend, one_display};
    use t3dd_platform::test_support::outcome::Ran;
    use t3dd_platform::{
        EventLine, EventWindows, PlatformEvent, WindowClient, WindowHeader, WindowId,
    };
    use t3dd_system_ui::test_support::UnopenedMenu;
    use t3dd_system_ui::{
        MenuChoice, MenuFrom, MenuOrigin, MenuPicture, MenuRow, MenuRowKind, SystemUi, system_ui,
    };

    use crate::hosted::{Hosted, args, client, run_loop};

    static SYSTEM_UI: PresentModule = PresentModule::new(
        t3dd_system_ui::MODULE_NAME,
        &[],
        HostSet::of(&[HostKind::Game]),
        &t3dd_system_ui::MODULE,
    );

    type Act = Box<dyn FnOnce() + Send>;

    /// A line of the events that does on the main thread what the test asks, one thing a turn: the
    /// menus are served between two.
    struct Hand(mpsc::Receiver<Act>);

    impl EventLine for Hand {
        fn opened(&mut self, _: WindowId, _: &mut dyn EventWindows) {}
        fn event(
            &mut self,
            _: Option<WindowId>,
            _: &PlatformEvent<'_>,
            _: Nanos,
            _: &mut dyn EventWindows,
        ) {
        }
        fn closed(&mut self, _: WindowId) {}
        fn serve(&mut self, _: &mut dyn EventWindows, _: Nanos) {
            if let Ok(act) = self.0.try_recv() {
                act();
            }
        }
        fn due(&self) -> Option<Nanos> {
            None
        }
        fn ended(&self) -> bool {
            false
        }
    }

    /// What has things done on the main thread.
    struct Desk {
        client: WindowClient,
        acts: mpsc::Sender<Act>,
    }

    impl Desk {
        fn new(client: WindowClient) -> Result<Self, String> {
            let (acts, received) = mpsc::channel();
            client
                .serve_events(Box::new(move || Box::new(Hand(received))))
                .map_err(|error| format!("the line of the events: {error:?}"))?;
            Ok(Self { client, acts })
        }

        /// What `act` gives on the main thread; the loop turns once more after it.
        fn on_main<T: Send + 'static>(
            &self,
            act: impl FnOnce(MainThreadMarker) -> T + Send + 'static,
        ) -> Result<T, String> {
            let (give, given) = mpsc::channel();
            let act = move || {
                if let Some(main) = MainThreadMarker::new() {
                    let _heard = give.send(act(main));
                }
            };
            self.acts
                .send(Box::new(act))
                .map_err(|_| "the loop is gone".to_owned())?;
            self.client.wake_loop();
            let gave = given
                .recv_timeout(TEST_WAIT_LIMIT)
                .map_err(|error| format!("the main thread: {error}"))?;
            self.client.wake_loop();
            Ok(gave)
        }
    }

    /// A row as AppKit shows it.
    #[derive(PartialEq, Debug)]
    struct Seen {
        words: String,
        separator: bool,
        enabled: bool,
        ticked: bool,
        keys: String,
        shift: bool,
        pictured: bool,
        under: Vec<Seen>,
    }

    impl Seen {
        fn of(item: &NSMenuItem) -> Self {
            Self {
                words: item.title().to_string(),
                separator: item.isSeparatorItem(),
                enabled: item.isEnabled(),
                ticked: item.state() == NSControlStateValueOn,
                keys: item.keyEquivalent().to_string(),
                shift: item
                    .keyEquivalentModifierMask()
                    .contains(NSEventModifierFlags::Shift),
                pictured: item.image().is_some(),
                under: item.submenu().map(|menu| seen(&menu)).unwrap_or_default(),
            }
        }
    }

    fn items(menu: &NSMenu) -> Vec<Retained<NSMenuItem>> {
        (0..menu.numberOfItems())
            .filter_map(|at| menu.itemAtIndex(at))
            .collect()
    }

    fn seen(menu: &NSMenu) -> Vec<Seen> {
        items(menu).iter().map(|item| Seen::of(item)).collect()
    }

    /// The bar the system shows, and whether the menus of the windows and of the help are in it.
    fn bar(main: MainThreadMarker) -> (Vec<Seen>, [bool; 2]) {
        let application = NSApplication::sharedApplication(main);
        let Some(shown) = application.mainMenu() else {
            return Default::default();
        };
        let under = |menu: Option<Retained<NSMenu>>| {
            menu.is_some_and(|menu| {
                let held = |item: &Retained<NSMenuItem>| {
                    let under = item.submenu();
                    under.is_some_and(|under| Retained::as_ptr(&under) == Retained::as_ptr(&menu))
                };
                items(&shown).iter().any(held)
            })
        };
        let named = [
            under(application.windowsMenu()),
            under(application.helpMenu()),
        ];
        (seen(&shown), named)
    }

    fn row(id: u32, under: Option<u32>, kind: MenuRowKind, words: &str) -> MenuRow {
        MenuRow {
            id,
            under,
            kind,
            words: words.to_owned(),
            ..MenuRow::default()
        }
    }

    /// The rows under « File », the same in the bar and in a menu of the right click.
    fn file(under: Option<u32>) -> Vec<MenuRow> {
        vec![
            MenuRow {
                keys: Some("Shift+Meta+KeyS".into()),
                ..row(11, under, MenuRowKind::Action, "Save & close")
            },
            row(12, under, MenuRowKind::Tick(true), "Grid"),
            row(0, under, MenuRowKind::Separator, ""),
            row(0, under, MenuRowKind::Heading, "Recent"),
            MenuRow {
                greyed: true,
                ..row(13, under, MenuRowKind::Action, "Print")
            },
            // A shortcut the system has no sign for: the row shows none, and the menu is made.
            MenuRow {
                picture: Some(MenuPicture {
                    side_px: 2,
                    rgba: Arc::from([255; 16]),
                }),
                keys: Some("Meta+CapsLock".into()),
                ..row(14, under, MenuRowKind::Action, "Pictured")
            },
            row(15, under, MenuRowKind::Menu, "More"),
            row(16, Some(15), MenuRowKind::Action, "Deep"),
        ]
    }

    fn table() -> Vec<MenuRow> {
        let mut rows = vec![
            row(1, None, MenuRowKind::Menu, "App"),
            row(2, Some(1), MenuRowKind::Action, "About"),
            row(10, None, MenuRowKind::Menu, "File"),
        ];
        rows.extend(file(Some(10)));
        rows.extend([
            row(20, None, MenuRowKind::WindowMenu, "Window"),
            row(21, Some(20), MenuRowKind::Action, "Minimize"),
            row(30, None, MenuRowKind::HelpMenu, "Help"),
            row(31, Some(30), MenuRowKind::Action, "Manual"),
        ]);
        rows
    }

    /// Checks that `shown` is [`file`], as AppKit shows it.
    fn check_file(shown: &[Seen]) -> Result<(), String> {
        let words: Vec<&str> = shown.iter().map(|row| row.words.as_str()).collect();
        let wanted = [
            "Save & close",
            "Grid",
            "",
            "Recent",
            "Print",
            "Pictured",
            "More",
        ];
        let right = words == wanted
            && shown[0].keys.eq_ignore_ascii_case("s")
            && shown[0].shift
            && shown[0].enabled
            && !shown[0].ticked
            && shown[1].ticked
            && shown[2].separator
            && !shown[4].enabled
            && shown[5].pictured
            && shown[5].keys.is_empty()
            && !shown[0].pictured
            && shown[6]
                .under
                .first()
                .is_some_and(|row| row.words == "Deep");
        right.then_some(()).ok_or_else(|| format!("{shown:#?}"))
    }

    fn until(what: &str, mut done: impl FnMut() -> bool) -> Result<(), String> {
        until_within(TEST_WAIT_LIMIT, TEST_PAUSE, &mut || done())
            .then_some(())
            .ok_or_else(|| what.to_owned())
    }

    /// Asks `rows` in the bar, and waits for the turn that follows them.
    fn ask(desk: &Desk, ui: &SystemUi, rows: Option<Vec<MenuRow>>) -> Result<(), String> {
        let shows = rows.is_some();
        ui.set_app_menu(rows)
            .map_err(|error| format!("{error:?}"))?;
        until("the bar follows", || ui.app_menu_shown() == shows)?;
        // None is said at once: the turn of the first act serves it, over before the second.
        desk.on_main(|_| ())?;
        desk.on_main(|_| ())
    }

    /// Chooses the row at `at` of « File », as the system does for a person.
    fn click(desk: &Desk, at: isize) -> Result<(), String> {
        desk.on_main(move |main| {
            let shown = NSApplication::sharedApplication(main).mainMenu();
            let file = shown
                .and_then(|shown| shown.itemAtIndex(1))
                .and_then(|item| item.submenu());
            if let Some(file) = file {
                file.performActionForItemAtIndex(at);
            }
        })
    }

    /// The next row chosen, once it comes.
    fn choice(ui: &SystemUi) -> Result<MenuChoice, String> {
        let mut came = None;
        until("the choice comes", || {
            came = ui.next_menu_choice();
            came.is_some()
        })?;
        came.ok_or_else(|| "a choice".to_owned())
    }

    fn drive(client: WindowClient) -> Result<(), String> {
        let mut hosted = Hosted::new(&SYSTEM_UI, client.clone());
        let ui = system_ui(&hosted.world).ok_or("the module runs")?;
        let desk = Desk::new(client)?;
        // The bar another owner had: what must come back.
        let theirs = put_theirs(&desk)?;

        ask(&desk, &ui, Some(table()))?;
        let (shown, named) = desk.on_main(bar)?;
        let tops: Vec<&str> = shown.iter().map(|row| row.words.as_str()).collect();
        if tops != ["App", "File", "Window", "Help"] || named != [true, true] {
            return Err(format!("the bar: {tops:?}, windows and help {named:?}"));
        }
        check_file(&shown[1].under)?;

        chosen(&desk, &ui)?;
        written(&desk, &ui)?;
        taken_back(&desk, &ui, &theirs)?;
        beside(&desk)?;
        let_go(&desk)?;
        over_nothing(&mut hosted)?;

        ask(&desk, &ui, None)?;
        let back = desk.on_main(bar)?;
        if back != theirs {
            return Err(format!("the bar of before does not come back: {back:?}"));
        }
        Ok(())
    }

    /// Puts the bar of another owner: what it shows.
    fn put_theirs(desk: &Desk) -> Result<(Vec<Seen>, [bool; 2]), String> {
        desk.on_main(|main| {
            let theirs = NSMenu::new(main);
            theirs.addItem(&NSMenuItem::separatorItem(main));
            NSApplication::sharedApplication(main).setMainMenu(Some(&theirs));
        })?;
        desk.on_main(bar)
    }

    /// Puts the bar of another owner over ours, and checks that it shows as `theirs`.
    fn put_again(desk: &Desk, theirs: &(Vec<Seen>, [bool; 2])) -> Result<(), String> {
        (put_theirs(desk)? == *theirs)
            .then_some(())
            .ok_or_else(|| "the bar of the other owner is not put".to_owned())
    }

    /// Whether AppKit holds a menu of the help. That of the windows says nothing: AppKit never lets
    /// its place go empty.
    fn helped(desk: &Desk) -> Result<bool, String> {
        desk.on_main(|main| {
            let application = NSApplication::sharedApplication(main);
            application.helpMenu().is_some()
        })
    }

    /// Another owner puts its bar over ours: a table of the same shape shows ours again, without the
    /// menu of the help it does not have, and none gives back that bar.
    fn taken_back(
        desk: &Desk,
        ui: &SystemUi,
        theirs: &(Vec<Seen>, [bool; 2]),
    ) -> Result<(), String> {
        // The menu of the help of ours is still in its place as the other bar comes: none is asked
        // at once, then after a table.
        for shown_again in [false, true] {
            ask(desk, ui, Some(table()))?;
            put_again(desk, theirs)?;
            if shown_again {
                ask(desk, ui, Some(table()))?;
            }
            ask(desk, ui, None)?;
            if desk.on_main(bar)? != *theirs || helped(desk)? {
                return Err(format!(
                    "the menu of the help of ours stays with the bar given back, shown again: {shown_again}"
                ));
            }
        }

        ask(desk, ui, Some(table()))?;
        let rows = vec![row(1, None, MenuRowKind::Menu, "App")];
        ask(desk, ui, Some(rows.clone()))?;
        if helped(desk)? {
            return Err("the menu of the help taken away keeps its place".to_owned());
        }
        put_again(desk, theirs)?;
        ask(desk, ui, Some(rows))?;
        let (shown, _) = desk.on_main(bar)?;
        if shown.first().is_none_or(|row| row.words != "App") {
            return Err(format!("our bar does not come back: {shown:?}"));
        }
        ask(desk, ui, None)?;
        let back = desk.on_main(bar)?;
        if back != *theirs {
            return Err(format!("the bar of the other owner is lost: {back:?}"));
        }
        ask(desk, ui, Some(table()))
    }

    /// The rows chosen in the bar come once each, in order, by a person; the tick stays the table's.
    fn chosen(desk: &Desk, ui: &SystemUi) -> Result<(), String> {
        for (at, row) in [(0, 11), (1, 12)] {
            click(desk, at)?;
            let came = choice(ui)?;
            let wanted = MenuChoice {
                from: MenuFrom::Bar,
                row,
                origin: MenuOrigin::Person,
            };
            if came != wanted {
                return Err(format!("{came:?} instead of {wanted:?}"));
            }
        }
        desk.on_main(|_| ())?;
        let (shown, _) = desk.on_main(bar)?;
        if !shown[1].under[1].ticked {
            return Err("the system changed the tick of the table".to_owned());
        }
        Ok(())
    }

    /// A table of the same shape is written in the menus in place, one of another shape makes new ones.
    fn written(desk: &Desk, ui: &SystemUi) -> Result<(), String> {
        let place = |desk: &Desk| {
            desk.on_main(|main| {
                NSApplication::sharedApplication(main)
                    .mainMenu()
                    .map(|menu| Retained::as_ptr(&menu).addr())
            })
        };
        let before = place(desk)?;
        let mut rows = table();
        rows[3].words = "Save all".into();
        rows[4].kind = MenuRowKind::Tick(false);
        rows[7].greyed = false;
        ask(desk, ui, Some(rows.clone()))?;
        let (shown, _) = desk.on_main(bar)?;
        let file = &shown[1].under;
        if place(desk)? != before
            || file[0].words != "Save all"
            || file[1].ticked
            || !file[4].enabled
        {
            return Err(format!("the rows are not written in place: {file:#?}"));
        }
        rows.pop();
        rows[3].keys = None;
        ask(desk, ui, Some(rows))?;
        let (shown, _) = desk.on_main(bar)?;
        if place(desk)? == before
            || !shown[3].under.is_empty()
            || !shown[1].under[0].keys.is_empty()
        {
            return Err(format!(
                "the row or the shortcut taken away stays: {shown:#?}"
            ));
        }
        Ok(())
    }

    /// A menu of the right click is made of the same table, names its choice, and leaves the bar.
    fn beside(desk: &Desk) -> Result<(), String> {
        let before = desk.on_main(bar)?;
        let made = desk.on_main(|_| {
            let mut menu = UnopenedMenu::new(5, &file(None))?;
            let shown = seen(&menu.native);
            menu.native.performActionForItemAtIndex(0);
            Some((shown, menu.clicked()))
        })?;
        let (shown, clicked) = made.ok_or("the menu is made")?;
        check_file(&shown)?;
        if clicked != Some((MenuFrom::Context(5), 11)) {
            return Err(format!("the choice in the menu: {clicked:?}"));
        }
        if desk.on_main(bar)? != before {
            return Err("the menu of the right click changed the bar".to_owned());
        }
        Ok(())
    }

    /// A menu of the right click let go leaves nothing in memory: neither the menu, nor its rows, nor
    /// the menu under one of them. One is made at each right click. Fault seen failing: a menu kept.
    fn let_go(desk: &Desk) -> Result<(), String> {
        let left = desk.on_main(|_| {
            let (menus, rows) = autoreleasepool(|_| {
                let menu = UnopenedMenu::new(6, &file(None))?;
                let rows = items(&menu.native);
                let mut menus = vec![Weak::from_retained(&menu.native)];
                menus.extend(
                    rows.iter()
                        .filter_map(|row| Some(Weak::from_retained(&row.submenu()?))),
                );
                let rows: Vec<_> = rows.iter().map(|row| Weak::from_retained(row)).collect();
                Some((menus, rows))
            })?;
            let menus_left = menus.iter().filter(|menu| menu.load().is_some()).count();
            let rows_left = rows.iter().filter(|row| row.load().is_some()).count();
            Some(([menus.len(), rows.len()], [menus_left, rows_left]))
        })?;
        if left != Some(([2, 7], [0, 0])) {
            return Err(format!("made, then left once let go: {left:?}"));
        }
        Ok(())
    }

    /// A window the system does not show opens no menu: the answer says so, on the main thread too.
    fn over_nothing(hosted: &mut Hosted) -> Result<(), String> {
        let window = hosted.window(WindowHeader::System);
        let rows = ",\"rows\":[{\"id\":1,\"words\":\"Copy\"}]";
        hosted.call("system_ui.context_menu.create", &args(window, rows));
        let waited = hosted.call(
            "system_ui.context_menu.wait",
            "{\"request\":\"1\",\"timeout_ms\":5000}",
        );
        waited
            .contains("\"state\":\"dismissed\"")
            .then_some(())
            .ok_or(waited)
    }

    pub(crate) fn run() -> Ran {
        let client = client();
        let driven = client.clone();
        // `Hosted` asks the loop to leave as it drops, a panic included.
        let driver = std::thread::spawn(move || drive(driven));
        let (backend, _events, _passages) =
            ReferenceBackend::new(NativeLog::default(), vec![one_display()]);
        run_loop(&client, Box::new(backend));
        driver
            .join()
            .unwrap_or_else(|_| Err("the driver panicked".to_owned()))
            .map(|()| None)
    }
}

one_test_on_main!(NAME, all(debug_assertions, target_os = "macos"), apple::run);
