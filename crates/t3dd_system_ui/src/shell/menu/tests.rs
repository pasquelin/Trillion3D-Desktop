//! The menus followed over a double of the system, which says what it was asked.

use std::cell::RefCell;
use std::rc::Rc;
use std::sync::Arc;

use t3dd_base::Nanos;
use t3dd_base::sync::MutexThroughPoison;
use t3dd_base::test_support::allocations_of;
use t3dd_math::Rect;
use t3dd_platform::{
    HeaderWindow, HeaderWindows, KeyModifiers, KeyPlace, LogicalKey, NativeWindowId, PlatformEvent,
    PublishOutcome, WindowId, WindowPart, WindowPartWriter, WindowPartZone,
};

use super::line::{AppMenuShape, MenusBridge, MenusLine};
use crate::asked::Awaited as _;
use crate::menu::tests::{Heard, ask, row, shared, window};
use crate::menu::{
    ContextMenuState, MenuChoice, MenuFrom, MenuOrigin, MenuRow, MenuRowKind, MenuRows, MenuShared,
    MenuTold,
};
use crate::settings::{AppMenuLayout, Values};
use crate::shell::SystemPart;
use crate::shell::alert::tests::StillWindow;
use crate::state::Shared;

/// What the system of the tests was asked, and what it answers.
#[derive(Default)]
struct System {
    /// The rows of the bar at each writing of it.
    bars: Vec<Option<usize>>,
    /// Whether the menus of the application open over a window; those opened: how many rows of the
    /// application, whether those of the window are there, the place.
    over_windows: bool,
    apps: Vec<(Option<usize>, bool, [f64; 2])>,
    /// The menus the input was told of.
    menus: usize,
    /// A box of the system holds the window.
    held: bool,
    /// The window holds the pointer in place.
    holds_pointer: bool,
    /// The places of the menus opened.
    opened: Vec<[f64; 2]>,
    let_go: usize,
    /// Whether the person chooses a row of the menu opened, and whether the system names it at once.
    chooses: bool,
    names_late: bool,
    clicks: Vec<(MenuFrom, u32)>,
    no_window: bool,
    /// Whether the motions of the mouse are not heard.
    deaf: bool,
    /// Whether a person has a menu of the bar open.
    bar_open: bool,
    /// The window that is not there is asked, and not made yet.
    unmade: bool,
}

#[derive(Clone, Default)]
struct Double(Rc<RefCell<System>>);

impl MenusBridge for Double {
    fn bar_open(&self) -> bool {
        self.0.borrow().bar_open
    }
    fn show_bar(&mut self, rows: Option<&MenuRows>) -> bool {
        self.0.borrow_mut().bars.push(rows.map(|rows| rows.len()));
        rows.is_some()
    }
    fn open(
        &mut self,
        request: u64,
        _: &dyn HeaderWindow,
        at_px: [f64; 2],
        rows: &[MenuRow],
    ) -> bool {
        let mut system = self.0.borrow_mut();
        system.opened.push(at_px);
        assert!(system.deaf, "no motion is heard under a menu");
        if system.chooses && !system.names_late {
            system.clicks.push((MenuFrom::Context(request), rows[0].id));
        }
        system.chooses
    }
    fn opens_app(&self) -> bool {
        self.0.borrow().over_windows
    }
    fn open_app(&mut self, _: &dyn HeaderWindow, shape: &AppMenuShape<'_>) {
        let mut system = self.0.borrow_mut();
        let rows = shape.rows.map(<[MenuRow]>::len);
        system.apps.push((rows, shape.of_window, shape.at_px));
        assert!(system.deaf, "no motion is heard under a menu");
        if system.chooses {
            system.clicks.push((MenuFrom::Bar, 2));
        }
    }
    fn let_go(&mut self) {
        self.0.borrow_mut().let_go += 1;
    }
    fn clicked(&mut self) -> Option<(MenuFrom, u32)> {
        self.0.borrow_mut().clicks.pop()
    }
}

impl HeaderWindows for Double {
    fn window(&mut self, _: WindowId) -> Option<&dyn HeaderWindow> {
        if self.0.borrow().no_window {
            return None;
        }
        Some(&StillWindow)
    }
    fn asked(&self, _: WindowId) -> bool {
        self.0.borrow().unmade
    }
    fn holds_pointer(&self, _: WindowId) -> bool {
        self.0.borrow().holds_pointer
    }
    fn menu_open(&mut self, _: WindowId, open: bool) {
        let mut system = self.0.borrow_mut();
        system.deaf = open;
        system.menus += usize::from(open);
    }
}

/// The line over the double.
struct Tried {
    line: MenusLine,
    system: Double,
    menus: Arc<MenuShared>,
    shared: Arc<Shared>,
    told: Heard<MenuTold>,
    closed: Heard<u64>,
}

impl Tried {
    fn new() -> Self {
        let (menus, told, closed) = shared(4);
        let system = Double::default();
        let over = system.clone();
        let shared = Arc::new(Shared::new(1, Values::default()));
        Self {
            line: MenusLine::new(
                Arc::clone(&menus),
                Arc::clone(&shared),
                Box::new(system.clone()),
                Box::new(move |_| over.0.borrow().held),
            ),
            system,
            menus,
            shared,
            told,
            closed,
        }
    }

    /// The menus of the application open over a window: File, and Save in it.
    fn over_windows() -> Self {
        let tried = Self::new();
        tried.system(|system| system.over_windows = true);
        let rows = vec![
            row(1, None, MenuRowKind::Menu),
            row(2, Some(1), MenuRowKind::Action),
        ];
        tried.menus.ask_bar(Some(Arc::new(rows)));
        tried
    }

    /// The menus of the application opened since the last call.
    fn apps(&mut self) -> Vec<(Option<usize>, bool, [f64; 2])> {
        self.serve();
        core::mem::take(&mut self.system.0.borrow_mut().apps)
    }

    fn chosen(&self, change: impl FnOnce(&mut Values)) {
        let mut values = Values::clone(&self.shared.values.load());
        change(&mut values);
        self.shared.values.store(Arc::new(values));
    }

    fn key(&mut self, key: KeyPlace, down: bool) {
        let event = PlatformEvent::Key {
            window: NativeWindowId(1),
            code: Some(key.usage()),
            logical: LogicalKey::Unknown,
            down,
            repeat: false,
            synthetic: false,
        };
        self.line.event(Some(window()), &event);
    }

    fn modifiers(&mut self, held: KeyModifiers) {
        let native = NativeWindowId(1);
        let event = PlatformEvent::Modifiers {
            window: native,
            held,
        };
        self.line.event(Some(window()), &event);
    }

    /// The key `key` pressed then let go.
    fn taps(&mut self, key: KeyPlace) {
        for down in [true, false] {
            self.key(key, down);
        }
    }

    fn serve(&mut self) {
        self.serve_at(5);
    }

    fn serve_at(&mut self, now: u64) {
        self.line.serve(&mut self.system.clone(), Nanos(now));
    }

    fn system(&self, change: impl FnOnce(&mut System)) {
        change(&mut self.system.0.borrow_mut());
    }
}

/// Fixed (test): the pointer, and the icon of the header.
const POINTER: [f64; 2] = [300.0, 12.0];
const ICON: Rect = Rect {
    left: 8.0,
    top: 6.0,
    width: 28.0,
    height: 28.0,
};

/// The time a menu of the bar stays open is counted once it closes, and that time alone.
#[test]
fn the_time_of_a_menu_of_the_bar_is_counted() {
    let mut tried = Tried::new();
    let ms = 1_000_000;
    tried.serve_at(10 * ms);
    for (open, at) in [(true, 20), (true, 45), (false, 60), (false, 90)] {
        tried.system(|system| system.bar_open = open);
        tried.serve_at(at * ms);
    }
    assert_eq!(tried.menus.held_ms(), 40);
}

/// The icon opens the menus of the application with those of the window, under it; a second click opens
/// the same at the pointer. By the setting, the icon opens the first alone and the second click the
/// others. Faults posed: the place of the icon not read, the setting not read: red.
#[test]
fn the_icon_and_the_second_click_open_the_menu_the_setting_says() {
    let mut tried = Tried::over_windows();
    let mut writer = WindowPartWriter::new(core::num::NonZeroUsize::MIN.saturating_add(1), 4);
    tried.shared.say_parts(window(), Arc::clone(writer.cell()));
    let zone = WindowPartZone {
        part: WindowPart::WindowMenu,
        rect_px: ICON,
    };
    assert_eq!(writer.publish(&[zone]), PublishOutcome::Published);
    let under_icon = [8.0, 34.0];
    for (layout, by_icon, by_second_click) in [
        (AppMenuLayout::WindowMenu, (Some(2), true), (Some(2), true)),
        (AppMenuLayout::MenuButton, (Some(2), false), (None, true)),
    ] {
        tried.chosen(|values| values.app_menu.layout = layout);
        assert!(tried.line.window_menu(window(), None));
        assert_eq!(tried.apps(), [(by_icon.0, by_icon.1, under_icon)]);
        assert!(tried.line.window_menu(window(), Some(POINTER)));
        assert_eq!(
            tried.apps(),
            [(by_second_click.0, by_second_click.1, POINTER)]
        );
        assert!(tried.apps().is_empty(), "opened once");
    }
}

/// Without menus of the application, the icon opens the menu of the window alone, and the keys are the
/// game's; a system that has a bar leaves all of it to the loop.
#[test]
fn without_menus_of_the_application_the_icon_opens_that_of_the_window() {
    let mut tried = Tried::over_windows();
    tried.menus.ask_bar(None);
    tried.chosen(|values| values.app_menu.layout = AppMenuLayout::MenuButton);
    assert!(tried.line.window_menu(window(), None));
    assert_eq!(tried.apps(), [(None, true, [0.0, 0.0])]);
    tried.taps(KeyPlace::F10);
    assert!(tried.apps().is_empty());
    let mut tried = Tried::over_windows();
    tried.system(|system| system.over_windows = false);
    assert!(!tried.line.window_menu(window(), None));
    tried.taps(KeyPlace::F10);
    assert!(tried.apps().is_empty());
}

/// Faults posed: the setting not read, the pointer held not looked at: red.
#[test]
fn the_keys_open_it_unless_the_game_has_them() {
    let mut tried = Tried::over_windows();
    tried.taps(KeyPlace::AltLeft);
    assert_eq!(tried.apps(), [(Some(2), true, [0.0, 0.0])]);
    tried.system(|system| system.holds_pointer = true);
    tried.taps(KeyPlace::AltLeft);
    assert!(tried.apps().is_empty(), "the game holds the pointer");
    tried.system(|system| system.holds_pointer = false);
    assert!(tried.apps().is_empty(), "nor later");
    // An alert was asked, and does not show yet. Fault seen failing: the menu opened before it.
    tried.system(|system| system.held = true);
    tried.taps(KeyPlace::AltLeft);
    assert!(tried.line.window_menu(window(), None), "the click is taken");
    assert!(tried.apps().is_empty(), "a box holds the window");
    tried.system(|system| system.held = false);
    tried.chosen(|values| values.app_menu.by_keys = false);
    tried.taps(KeyPlace::AltLeft);
    assert!(tried.apps().is_empty(), "the setting leaves them");
}

/// The program changes its table while the menu is open: a row greyed or gone since says nothing. Faults
/// seen failing: the row of the table before said, and after the table was taken away.
#[test]
fn a_row_the_table_lost_meanwhile_is_not_chosen() {
    let mut tried = Tried::over_windows();
    let greyed = MenuRow {
        greyed: true,
        ..row(2, None, MenuRowKind::Action)
    };
    for table in [Some(Arc::new(vec![greyed])), None] {
        tried.menus.ask_bar(table);
        tried.system(|system| system.clicks.push((MenuFrom::Bar, 2)));
        tried.serve();
        assert!(tried.told.locked().is_empty());
    }
    tried
        .menus
        .ask_bar(Some(Arc::new(vec![row(2, None, MenuRowKind::Action)])));
    tried.system(|system| system.clicks.push((MenuFrom::Bar, 2)));
    tried.serve();
    assert_eq!(tried.told.locked().len(), 1);
}

/// The window pulled by its header with Alt held asks no menu; a menu opened with Alt held, which takes
/// its release, leaves F10 as it was. Faults posed: the press of the header not heard, the keys kept
/// through a menu, Alt+Space not heard: red.
#[test]
fn the_header_and_a_menu_let_go_of_the_keys_held() {
    let mut tried = Tried::over_windows();
    tried.key(KeyPlace::AltLeft, true);
    tried.line.pressed(window());
    tried.key(KeyPlace::AltLeft, false);
    assert!(tried.apps().is_empty(), "pulled by the header");
    tried.key(KeyPlace::AltLeft, true);
    ask(&tried.menus);
    tried.serve();
    tried.taps(KeyPlace::F10);
    assert_eq!(tried.apps().len(), 1, "after a menu");
    // Windows opens the menu of Alt+Space by itself, and takes both releases.
    let menus = tried.system.0.borrow().menus;
    tried.modifiers(KeyModifiers::ALT);
    tried.key(KeyPlace::AltLeft, true);
    tried.key(KeyPlace::Space, true);
    assert!(tried.apps().is_empty());
    assert_eq!(
        tried.system.0.borrow().menus,
        menus + 1,
        "the keys released"
    );
    tried.modifiers(KeyModifiers::NONE);
    tried.taps(KeyPlace::F10);
    assert_eq!(tried.apps().len(), 1, "after a menu of Windows");
}

/// A row chosen by a person is said as one of the bar; a command that closes the menu open, or chooses a
/// row of it, closes it on the screen. Faults posed: the menu left open by a choice of a command: red.
#[test]
fn the_menu_of_the_application_says_its_choice_and_closes_by_command() {
    let mut tried = Tried::over_windows();
    tried.system(|system| system.chooses = true);
    tried.line.window_menu(window(), None);
    assert_eq!(tried.apps().len(), 1);
    let choice = |origin| {
        MenuTold::Chosen(MenuChoice {
            from: MenuFrom::Bar,
            row: 2,
            origin,
        })
    };
    let person = choice(MenuOrigin::Person);
    assert_eq!(*tried.told.locked(), [MenuTold::AppAsked, person]);
    assert_eq!(tried.menus.app(), None);
    assert_eq!(
        tried.line.due(),
        Some(Nanos(5)),
        "a turn for what was asked"
    );

    // Open on the screen, the main thread held by it.
    for by_choice in [false, true] {
        tried.line.window_menu(window(), None);
        let open = tried.menus.take_app(|_| false);
        let request = open.unwrap_or_else(|| panic!("asked")).request;
        if by_choice {
            tried.menus.chosen(MenuFrom::Bar, 2, MenuOrigin::Command);
        } else {
            tried.menus.close_app();
        }
        assert_eq!(tried.closed.locked().pop(), Some(request));
        assert_eq!(tried.menus.app(), None);
    }
    // Asked, then closed before the main thread opens it.
    tried.line.window_menu(window(), None);
    tried.menus.close_app();
    assert!(tried.closed.locked().is_empty(), "nothing on the screen");
    assert!(tried.apps().is_empty());
}

/// One menu at a time: the one of the right click closes that of the application, and the reverse.
#[test]
fn one_menu_is_open_over_the_windows() {
    let mut tried = Tried::over_windows();
    let request = ask(&tried.menus);
    tried.line.window_menu(window(), None);
    assert!(!tried.menus.pending(request));
    assert_eq!(tried.apps().len(), 1);
    assert!(tried.system.0.borrow().opened.is_empty());
    tried.line.window_menu(window(), None);
    ask(&tried.menus);
    assert!(tried.apps().is_empty());
    assert_eq!(tried.system.0.borrow().opened.len(), 1);
}

#[test]
fn a_bar_is_written_once_for_a_table_and_given_back() {
    let mut tried = Tried::new();
    tried.serve();
    assert!(tried.system.0.borrow().bars.is_empty(), "nothing asked");
    let rows = Arc::new(vec![row(1, None, MenuRowKind::Menu)]);
    tried.menus.ask_bar(Some(Arc::clone(&rows)));
    assert!(!tried.menus.bar_shown());
    tried.serve();
    tried.serve();
    assert!(tried.menus.bar_shown());
    tried
        .menus
        .ask_bar(Some(Arc::new(vec![row(2, None, MenuRowKind::Menu)])));
    assert!(!tried.menus.bar_shown(), "another table, not shown yet");
    tried.serve();
    assert!(tried.menus.bar_shown());
    tried.menus.ask_bar(None);
    tried.serve();
    assert!(!tried.menus.bar_shown());
    assert_eq!(tried.system.0.borrow().bars, [Some(1), Some(1), None]);
}

#[test]
fn a_menu_at_rest_calls_nothing_and_allocates_nothing() {
    let mut tried = Tried::new();
    let rows = Arc::new(vec![row(1, None, MenuRowKind::Menu)]);
    tried.menus.ask_bar(Some(rows));
    tried.serve();
    let mut windows = tried.system.clone();
    let counted = allocations_of!(|| {
        for _ in 0..100 {
            tried.line.serve(&mut windows, Nanos(5));
        }
    });
    assert_eq!(counted, 0);
    assert_eq!(tried.line.due(), None, "no turn asked");
    assert_eq!(tried.system.0.borrow().bars.len(), 1);
}

#[test]
fn a_menu_opens_where_asked_and_its_choice_is_said_once() {
    let mut tried = Tried::new();
    tried.system(|system| system.chooses = true);
    let request = ask(&tried.menus);
    tried.serve();
    assert_eq!(tried.system.0.borrow().opened, [[20.0, 40.0]]);
    let choice = MenuChoice {
        from: MenuFrom::Context(request),
        row: 7,
        origin: MenuOrigin::Person,
    };
    assert_eq!(*tried.told.locked(), [MenuTold::Chosen(choice)]);
    assert!(!tried.menus.pending(request));
    // What was asked while the menu held the main thread is served at a turn asked at once.
    assert_eq!(tried.line.due(), Some(Nanos(5)));
    tried.serve();
    assert_eq!(tried.line.due(), None);
    assert_eq!(tried.system.0.borrow().opened.len(), 1);
}

/// Heard while the menu holds the main thread, they would all reach the game at its end.
#[test]
fn the_motions_of_the_mouse_are_not_heard_under_a_menu_alone() {
    for no_window in [false, true] {
        let mut tried = Tried::new();
        tried.system(|system| system.no_window = no_window);
        ask(&tried.menus);
        tried.serve();
        let system = tried.system.0.borrow();
        assert_eq!(system.opened.is_empty(), no_window);
        assert!(!system.deaf, "heard again");
    }
}

#[test]
fn a_choice_named_late_is_said_and_never_taken_for_a_dismissal() {
    let mut tried = Tried::new();
    tried.system(|system| (system.chooses, system.names_late) = (true, true));
    let request = ask(&tried.menus);
    tried.serve();
    assert!(tried.menus.pending(request));
    let kept = tried.system.0.borrow().let_go;
    tried.serve();
    assert_eq!(
        tried.system.0.borrow().let_go,
        kept,
        "the menu is kept until its choice"
    );
    tried.system(|system| system.clicks.push((MenuFrom::Context(request), 7)));
    tried.serve();
    assert_eq!(
        tried.menus.waited(request, core::time::Duration::ZERO),
        Some(ContextMenuState::Chosen(7))
    );
    assert_eq!(tried.system.0.borrow().let_go, kept + 1);
}

#[test]
fn a_menu_without_a_choice_or_without_a_window_is_dismissed() {
    for no_window in [false, true] {
        let mut tried = Tried::new();
        tried.system(|system| system.no_window = no_window);
        let request = ask(&tried.menus);
        tried.serve();
        assert_eq!(*tried.told.locked(), [MenuTold::Dismissed(request)]);
        assert_eq!(
            tried.system.0.borrow().opened.len(),
            usize::from(!no_window)
        );
    }
}

/// A menu asked over a window the loop has not made yet waits for it, instead of closing without a
/// choice; closed meanwhile, it asks no other turn.
#[test]
fn a_menu_waits_for_a_window_that_is_not_made_yet() {
    for closed in [false, true] {
        let mut tried = Tried::new();
        tried.system(|system| (system.no_window, system.unmade) = (true, true));
        let request = ask(&tried.menus);
        tried.serve();
        assert!(tried.menus.pending(request));
        assert!(tried.told.locked().is_empty());
        let due = tried.line.due().unwrap_or_else(|| panic!("another turn"));
        assert!(due > Nanos(5), "not at once");
        if closed {
            tried.menus.dismiss(request);
        } else {
            tried.system(|system| (system.no_window, system.unmade) = (false, false));
        }
        tried.serve_at(due.0);
        assert_eq!(
            tried.system.0.borrow().opened.len(),
            usize::from(!closed),
            "opened once its window is made"
        );
        assert_eq!(*tried.told.locked(), [MenuTold::Dismissed(request)]);
        tried.serve_at(due.0);
        assert_eq!(tried.line.due(), None);
    }
}

/// The surfaces a menu closes are hidden by a turn that starts after their closing: the menu, which
/// holds the main thread, opens at that turn, never at the one that first sees it.
#[test]
fn a_menu_opens_once_the_surfaces_it_closes_are_hidden() {
    let mut tried = Tried::new();
    let rows = Arc::new(vec![row(7, None, MenuRowKind::Action)]);
    tried.menus.ask(window(), [20.0, 40.0], rows, 1, true);
    tried.serve();
    assert!(tried.system.0.borrow().opened.is_empty());
    assert_eq!(tried.line.due(), Some(Nanos(5)), "at once");
    tried.serve();
    assert_eq!(tried.system.0.borrow().opened.len(), 1);
}

/// The loop of the windows leaves without a last turn of the line: the bar before comes back all the
/// same, once, and a line served to its end gives it back no second time. Fault posed: nothing given
/// back as the line goes, the bar of the program stays: red.
#[test]
fn a_line_let_go_gives_the_bar_back_once() {
    for served_to_its_end in [false, true] {
        let mut tried = Tried::new();
        tried
            .menus
            .ask_bar(Some(Arc::new(vec![row(1, None, MenuRowKind::Menu)])));
        tried.serve();
        tried.menus.end();
        if served_to_its_end {
            tried.serve();
        }
        let Tried {
            line,
            system,
            menus,
            ..
        } = tried;
        drop(line);
        assert_eq!(
            system.0.borrow().bars,
            [Some(1), None],
            "served to its end: {served_to_its_end}"
        );
        assert!(!menus.bar_shown());
    }
}

#[test]
fn the_end_gives_the_bar_back_and_closes_the_menu() {
    let mut tried = Tried::new();
    tried
        .menus
        .ask_bar(Some(Arc::new(vec![row(1, None, MenuRowKind::Menu)])));
    tried.serve();
    let request = ask(&tried.menus);
    tried.system(|system| system.clicks.push((MenuFrom::Bar, 1)));
    tried.menus.end();
    tried.serve();
    assert!(tried.line.ended());
    assert!(!tried.menus.bar_shown(), "a service kept says it too");
    assert_eq!(tried.system.0.borrow().bars, [Some(1), None]);
    assert!(tried.system.0.borrow().opened.is_empty());
    assert!(tried.system.0.borrow().clicks.is_empty(), "no click stays");
    assert_eq!(*tried.told.locked(), [MenuTold::Dismissed(request)]);
}
