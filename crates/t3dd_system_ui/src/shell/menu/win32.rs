//! The menu of the right click of Windows, made of the table (`made`), opened by the boundary crate
//! (`t3dd_win32_bridge`). On the thread of the windows only. The bar of menus is not served here.

use std::sync::Arc;

use muda::Menu;
use t3dd_math::PAIR_PARTS;
use t3dd_platform::HeaderWindow;
use t3dd_win32_bridge::{BoxOwner, pop_up_menu};

use super::line::MenusBridge;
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
}

impl MenusBridge for Win32Menus {
    fn show_bar(&mut self, _: Option<&MenuRows>) -> bool {
        false
    }

    fn open(
        &mut self,
        request: u64,
        window: &dyn HeaderWindow,
        at_px: [f64; PAIR_PARTS],
        rows: &[MenuRow],
    ) -> bool {
        let Some(handle) = window.handle() else {
            return false;
        };
        let Some(owner) = BoxOwner::of(&handle) else {
            return false;
        };
        let Ok((menu, _)) = made(MenuFrom::Context(request), rows) else {
            return false;
        };
        // A message refused leaves the menu to the person: nothing else closes it from here.
        let closes = Box::new(move || {
            let _taken = owner.close_menu();
        });
        if !self.door.opens(request, closes) {
            return false;
        }
        let chosen = pop_up_menu(&handle, self.open.insert(menu), at_px);
        self.door.shut();
        chosen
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
