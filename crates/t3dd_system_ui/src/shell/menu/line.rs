//! What follows the tables asked, at each turn of the main thread: the bar written when its table
//! changes, a menu of the right click or that of the application opened when one is asked, the rows
//! chosen said.
//!
//! At rest a turn reads two pointers and, while a menu of ours lives, the empty queue of the clicks of
//! `muda`: no call to the system, no allocation, no wake asked.

use std::sync::Arc;
use std::time::Instant;

use t3dd_base::Nanos;
use t3dd_math::{PAIR_PARTS, Rect};
use t3dd_platform::{HeaderWindow, HeaderWindows, PlatformEvent, WindowId};

use super::keys::{KeysMenu, MenuKeys};
use crate::menu::{
    AppMenuAsk, AppMenuOpening, MenuFrom, MenuOrigin, MenuRow, MenuRows, MenuShared,
};
use crate::settings::AppMenuLayout;
use crate::shell::SystemPart;
use crate::state::Shared;

/// The menu of the application to open over a window.
#[cfg_attr(
    not(windows),
    expect(dead_code, reason = "Windows alone opens it over a window")
)]
pub(crate) struct AppMenuShape<'a> {
    pub(crate) request: u64,
    /// The rows of the application; none, and the menu is that of the window alone.
    pub(crate) rows: Option<&'a [MenuRow]>,
    /// Whether the rows of the window are there.
    pub(crate) of_window: bool,
    /// Its top left corner, in pixels of the window.
    pub(crate) at_px: [f64; PAIR_PARTS],
    /// The icon that opens it, in pixels of the window: the click there that closes the menu does not
    /// open it again.
    pub(crate) icon_px: Option<Rect>,
}

/// The calls to the system for the menus, on the main thread.
pub(crate) trait MenusBridge {
    /// Shows `rows` in the bar of the application, or gives back the bar before; whether the system
    /// shows them.
    fn show_bar(&mut self, rows: Option<&MenuRows>) -> bool;
    /// Opens `rows` over `window`, its top left corner at `at_px`, and returns once it is closed:
    /// whether a row was chosen, which [`Self::clicked`] then names, now or at a later turn.
    fn open(
        &mut self,
        request: u64,
        window: &dyn HeaderWindow,
        at_px: [f64; PAIR_PARTS],
        rows: &[MenuRow],
    ) -> bool;
    /// Whether the menus of the application open over a window, by [`Self::open_app`].
    fn opens_app(&self) -> bool {
        false
    }
    /// Opens the menu of the application over `window`, and returns once it is closed.
    /// [`Self::clicked`] then names the row of the application a person chose.
    fn open_app(&mut self, _window: &dyn HeaderWindow, _shape: &AppMenuShape<'_>) {}
    /// Lets go of the menu opened last.
    fn let_go(&mut self);
    /// The next row chosen in the menus this holds, and its menu.
    fn clicked(&mut self) -> Option<(MenuFrom, u32)>;
}

/// The menus of the main thread.
pub(crate) struct MenusLine {
    menus: Arc<MenuShared>,
    shared: Arc<Shared>,
    bridge: Box<dyn MenusBridge>,
    /// The rows given to the bar.
    shown: Option<MenuRows>,
    /// The menu closed by a choice the system has not named yet.
    unnamed: Option<u64>,
    /// The menu left to the turn after the one that saw it, which hides the surfaces it closes.
    left: Option<u64>,
    /// The turn asked: what was said while the main thread was held is served then, a menu left opens,
    /// or one whose window is not made yet is tried again.
    again: Option<Nanos>,
    keys: MenuKeys,
    /// What the keys asked since the last turn.
    keyed: Option<(WindowId, KeysMenu)>,
    /// The pointer as last said, in pixels of its window.
    pointer: Option<(WindowId, [f64; PAIR_PARTS])>,
    ended: bool,
}

impl MenusLine {
    pub(crate) fn new(
        menus: Arc<MenuShared>,
        shared: Arc<Shared>,
        bridge: Box<dyn MenusBridge>,
    ) -> Self {
        Self {
            menus,
            shared,
            bridge,
            shown: None,
            unnamed: None,
            left: None,
            again: None,
            keys: MenuKeys::default(),
            keyed: None,
            pointer: None,
            ended: false,
        }
    }

    /// Says the rows a person chose since the last turn; the interface reads them at the next one.
    fn say_choices(&mut self, now: Nanos) {
        while let Some((from, row)) = self.bridge.clicked() {
            self.menus.chosen(from, row, MenuOrigin::Person);
            self.again = Some(now);
        }
    }

    /// Asks the menu of the application the keys asked, unless the game holds the pointer or a setting
    /// leaves it the keys.
    fn ask_keyed(&mut self, windows: &dyn HeaderWindows) {
        let Some((window, asks)) = self.keyed.take() else {
            return;
        };
        let by_keys = self.shared.values.load().app_menu.by_keys;
        if by_keys && !windows.holds_pointer(window) && self.menus.bar().is_some() {
            self.menus.ask_app(AppMenuAsk {
                window,
                at_px: None,
                of_window: asks == KeysMenu::Window,
            });
        }
    }

    /// Whether the window `id` is asked, and is not made yet.
    fn unmade(windows: &mut dyn HeaderWindows, id: WindowId) -> bool {
        // Read before the window is looked for: it may be made between the two.
        windows.asked(id) && windows.window(id).is_none()
    }

    /// Gives `open` the window `id`, the motions of the mouse not heard meanwhile and the time counted:
    /// what it answers. A window closed since shows nothing.
    fn holding(
        &mut self,
        windows: &mut dyn HeaderWindows,
        id: WindowId,
        open: impl FnOnce(&mut Self, &dyn HeaderWindow) -> bool,
    ) -> bool {
        windows.hear_motions(false);
        let done = windows.window(id).is_some_and(|window| {
            let opened = Instant::now();
            let done = open(self, window);
            self.menus.add_held(opened.elapsed());
            done
        });
        windows.hear_motions(true);
        done
    }

    /// Opens the menu of the application, `app`, until it closes.
    fn open_app(&mut self, windows: &mut dyn HeaderWindows, app: AppMenuOpening, now: Nanos) {
        let _zone = t3dd_profiling::cpu_zone!("system_ui.app_menu.open");
        self.bridge.let_go();
        let AppMenuAsk {
            window,
            at_px,
            of_window,
        } = app.ask;
        let rows = self.menus.bar();
        let whole = self.shared.values.load().app_menu.layout == AppMenuLayout::WindowMenu;
        self.holding(windows, window, |line, lent| {
            let (under_icon, icon_px) = line.shared.app_menu_place(window, lent.scale());
            let shape = AppMenuShape {
                request: app.request,
                rows: rows
                    .as_ref()
                    .filter(|_| whole || !of_window)
                    .map(|rows| rows.as_slice()),
                of_window: whole || of_window || rows.is_none(),
                at_px: at_px.unwrap_or(under_icon),
                icon_px,
            };
            line.bridge.open_app(lent, &shape);
            true
        });
        self.menus.app_closed(app.request);
        self.say_choices(now);
        self.bridge.let_go();
        self.again = Some(now);
    }
}

// Nothing is attached to a window that closes: a menu open holds the main thread, which says a window is
// about to close only once the menu is closed. One asked over it is dismissed at the next turn.
impl SystemPart for MenusLine {
    fn event(&mut self, window: Option<WindowId>, event: &PlatformEvent<'_>) {
        if !self.bridge.opens_app() {
            return;
        }
        if let (Some(window), PlatformEvent::PointerMoved { position_px, .. }) = (window, event) {
            self.pointer = Some((window, *position_px));
        }
        if let Some(asked) = self.keys.hear(window, event) {
            self.keyed = Some(asked);
        }
    }

    fn window_menu(&mut self, id: WindowId, second_click: bool) -> bool {
        if !self.bridge.opens_app() {
            return false;
        }
        let at_px = self.pointer.filter(|(of, _)| *of == id).map(|(_, at)| at);
        self.menus.ask_app(AppMenuAsk {
            window: id,
            at_px: at_px.filter(|_| second_click),
            of_window: second_click,
        });
        true
    }

    fn serve(&mut self, windows: &mut dyn HeaderWindows, now: Nanos) {
        self.again = None;
        if self.menus.ended() {
            // The clicks nobody reads any more: the module started again would take them for its own.
            while self.bridge.clicked().is_some() {}
            if self.shown.take().is_some() {
                self.bridge.show_bar(None);
                self.menus.say_bar_shown(None);
            }
            self.bridge.let_go();
            self.ended = true;
            return;
        }
        self.say_choices(now);
        if !self.menus.bar_is(self.shown.as_ref()) {
            self.shown = self.menus.bar();
            let shows = self.bridge.show_bar(self.shown.as_ref());
            self.menus
                .say_bar_shown(self.shown.clone().filter(|_| shows));
        }
        self.ask_keyed(windows);
        let mut unmade = false;
        let left = &mut self.left;
        let again = &mut self.again;
        let asked = self.menus.take_asked(|asked| {
            // The hiding was asked before the menu: a turn that starts now applies it first.
            if asked.after_surfaces && left.replace(asked.request) != Some(asked.request) {
                *again = Some(now);
                return true;
            }
            unmade = Self::unmade(windows, asked.window);
            unmade
        });
        let app = self.menus.take_app(|asked| {
            unmade = Self::unmade(windows, asked.window);
            unmade
        });
        if unmade && self.again.is_none() {
            self.again = Some(self.shared.next_look(now));
        }
        if let Some(asked) = asked {
            let _zone = t3dd_profiling::cpu_zone!("system_ui.menu.open");
            self.bridge.let_go();
            let chosen = self.holding(windows, asked.window, |line, window| {
                line.bridge
                    .open(asked.request, window, asked.at_px, &asked.rows)
            });
            self.say_choices(now);
            if !chosen {
                self.menus.dismiss(asked.request);
            }
            self.unnamed = Some(asked.request);
            // What other threads asked meanwhile woke the loop of the menu, not ours.
            self.again = Some(now);
        }
        if let Some(app) = app {
            self.open_app(windows, app, now);
        }
        if let Some(request) = self.unnamed
            && !self.menus.pending(request)
        {
            self.bridge.let_go();
            self.unnamed = None;
        }
    }

    fn due(&self) -> Option<Nanos> {
        self.again
    }

    fn ended(&self) -> bool {
        self.ended
    }
}
