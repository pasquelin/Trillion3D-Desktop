//! What follows the tables asked, at each turn of the main thread: the bar written when its table
//! changes, a menu of the right click opened when one is asked, the rows chosen said.
//!
//! At rest a turn reads two pointers and, while a menu of ours lives, the empty queue of the clicks of
//! `muda`: no call to the system, no allocation, no wake asked.

use std::sync::Arc;
use std::time::Instant;

use t3dd_base::Nanos;
use t3dd_math::PAIR_PARTS;
use t3dd_platform::{HeaderWindow, HeaderWindows, WindowId};

use crate::menu::{MenuFrom, MenuOrigin, MenuRow, MenuRows, MenuShared};
use crate::shell::SystemPart;
use crate::state::Shared;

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
}

impl SystemPart for MenusLine {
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
        let mut unmade = false;
        let left = &mut self.left;
        let again = &mut self.again;
        let asked = self.menus.take_asked(|asked| {
            // The hiding was asked before the menu: a turn that starts now applies it first.
            if asked.after_surfaces && left.replace(asked.request) != Some(asked.request) {
                *again = Some(now);
                return true;
            }
            // Read before the window is looked for: it may be made between the two.
            unmade = windows.asked(asked.window) && windows.window(asked.window).is_none();
            unmade
        });
        if unmade && self.again.is_none() {
            self.again = Some(self.shared.next_look(now));
        }
        if let Some(asked) = asked {
            let _zone = t3dd_profiling::cpu_zone!("system_ui.menu.open");
            self.bridge.let_go();
            windows.hear_motions(false);
            // A window closed since shows nothing.
            let chosen = windows.window(asked.window).is_some_and(|window| {
                let opened = Instant::now();
                let chosen = self
                    .bridge
                    .open(asked.request, window, asked.at_px, &asked.rows);
                self.menus.add_held(opened.elapsed());
                chosen
            });
            windows.hear_motions(true);
            self.say_choices(now);
            if !chosen {
                self.menus.dismiss(asked.request);
            }
            self.unnamed = Some(asked.request);
            // What other threads asked meanwhile woke the loop of the menu, not ours.
            self.again = Some(now);
        }
        if let Some(request) = self.unnamed
            && !self.menus.pending(request)
        {
            self.bridge.let_go();
            self.unnamed = None;
        }
    }

    /// Nothing is attached to the window: a menu open holds the main thread, which says a window is
    /// about to close only once the menu is closed. One asked over it is dismissed at the next turn.
    fn closing(&mut self, _: WindowId) {}

    fn due(&self) -> Option<Nanos> {
        self.again
    }

    fn ended(&self) -> bool {
        self.ended
    }
}
