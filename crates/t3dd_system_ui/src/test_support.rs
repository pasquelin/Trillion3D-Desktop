//! What the tests on the main thread look at without opening a menu, an alert or a box of files.

use objc2::rc::Retained;
use objc2_app_kit::{NSAlert, NSMenu, NSSavePanel};

use crate::alert::AlertRequest;
use crate::file_dialog::FileDialogRequest;
use crate::menu::{MenuFrom, MenuRow};
use crate::shell::menu::appkit::AppKitMenus;
use crate::shell::menu::line::MenusBridge as _;

/// The menu of the right click a test made, never opened.
pub struct UnopenedMenu {
    menus: AppKitMenus,
    /// The menu, as AppKit holds it.
    pub native: Retained<NSMenu>,
}

impl core::fmt::Debug for UnopenedMenu {
    fn fmt(&self, f: &mut core::fmt::Formatter<'_>) -> core::fmt::Result {
        f.debug_struct("UnopenedMenu").finish_non_exhaustive()
    }
}

impl UnopenedMenu {
    /// The menu of `request`, made of `rows` as a right click makes it; none off the main thread.
    pub fn new(request: u64, rows: &[MenuRow]) -> Option<Self> {
        let main = t3dd_metal_bridge::main_thread().ok()?;
        let mut menus = AppKitMenus::default();
        let native = menus.make(request, rows, main)?;
        Some(Self { menus, native })
    }

    /// The next row chosen in it.
    pub fn clicked(&mut self) -> Option<(MenuFrom, u32)> {
        self.menus.clicked()
    }
}

/// The alert of the system `alert` asks, as it is shown, but not shown; none off the main thread.
pub fn unshown_alert(alert: &AlertRequest) -> Option<Retained<NSAlert>> {
    let main = t3dd_metal_bridge::main_thread().ok()?;
    Some(crate::shell::alert::appkit::made(alert, main))
}

/// The box of the system `dialog` asks, as it is shown, but not shown; none off the main thread.
pub fn unshown_file_dialog(dialog: &FileDialogRequest) -> Option<Retained<NSSavePanel>> {
    let main = t3dd_metal_bridge::main_thread().ok()?;
    Some(crate::shell::file_dialog::appkit::made(dialog, main))
}
