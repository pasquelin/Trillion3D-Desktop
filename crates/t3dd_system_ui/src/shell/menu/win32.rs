//! The menus of Windows, made of the table (`made`), opened by the boundary crate (`t3dd_win32_bridge`):
//! that of the right click, and that of the application, which opens over a window with the menu Windows
//! gives it. On the thread of the windows only.

use std::sync::Arc;

use muda::Menu;
use t3dd_math::PAIR_PARTS;
use t3dd_platform::HeaderWindow;
use t3dd_win32_bridge::{
    BoxOwner, WindowMenuState, drop_press_in, pop_up_menu, pop_up_window_menu,
};

use super::line::{AppMenuShape, MenusBridge};
use super::made::{made, next_click};
use crate::menu::{MenuFrom, MenuRow, MenuRows};
use crate::shell::door::ModalDoor;

/// The menus of Windows.
pub(crate) struct Win32Menus {
    door: Arc<ModalDoor>,
    /// The menu opened last, kept until its choice is named.
    open: Option<Menu>,
}

impl Win32Menus {
    /// Those `door` closes.
    pub(crate) fn new(door: Arc<ModalDoor>) -> Self {
        Self { door, open: None }
    }

    /// Opens the menu of `rows` over the window `owner` by `open`, closed from any thread by its
    /// `request`: whether a row was chosen.
    fn opens(
        &mut self,
        (request, from): (u64, MenuFrom),
        owner: Option<BoxOwner>,
        rows: &[MenuRow],
        open: impl FnOnce(&Menu) -> bool,
    ) -> bool {
        let Some(owner) = owner else {
            return false;
        };
        let Ok((menu, _)) = made(from, rows) else {
            return false;
        };
        // A message refused leaves the menu to the person: nothing else closes it from here.
        let closes = Box::new(move || {
            let _taken = owner.close_menu();
        });
        if !self.door.opens(request, closes) {
            return false;
        }
        let chosen = open(self.open.insert(menu));
        self.door.shut();
        chosen
    }
}

impl MenusBridge for Win32Menus {
    /// The table is made into a menu each time it opens: there is nothing to write before.
    fn show_bar(&mut self, rows: Option<&MenuRows>) -> bool {
        rows.is_some()
    }

    fn open(
        &mut self,
        request: u64,
        window: &dyn HeaderWindow,
        at_px: [f64; PAIR_PARTS],
        rows: &[MenuRow],
    ) -> bool {
        window.handle().is_some_and(|handle| {
            let from = MenuFrom::Context(request);
            self.opens((request, from), BoxOwner::of(&handle), rows, |menu| {
                pop_up_menu(&handle, menu, at_px)
            })
        })
    }

    fn opens_app(&self) -> bool {
        true
    }

    fn open_app(&mut self, window: &dyn HeaderWindow, shape: &AppMenuShape<'_>) {
        let Some(handle) = window.handle() else {
            return;
        };
        let state = WindowMenuState {
            maximized: window.maximized(),
            full_screen: window.full_screen(),
            resizable: window.resizable(),
        };
        let rows = shape.rows.unwrap_or_default();
        let chosen = self.opens(
            (shape.request, MenuFrom::Bar),
            BoxOwner::of(&handle),
            rows,
            |menu| {
                if shape.of_window {
                    pop_up_window_menu(&handle, menu, shape.at_px, state)
                } else {
                    pop_up_menu(&handle, menu, shape.at_px)
                }
            },
        );
        if let Some(icon) = shape.icon_px.filter(|_| !chosen) {
            drop_press_in(&handle, icon);
        }
    }

    fn let_go(&mut self) {
        self.open = None;
    }

    fn clicked(&mut self) -> Option<(MenuFrom, u32)> {
        // The queue of `muda` is one for the process: read only while a menu of ours lives.
        self.open.as_ref()?;
        next_click()
    }
}
