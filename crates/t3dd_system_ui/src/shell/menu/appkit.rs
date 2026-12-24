//! The calls of AppKit for the menus: the tables made into menus of the system by `muda`, whose menu
//! at a point goes through the boundary crate (`t3dd_metal_bridge`). Main thread only.
//!
//! **No `unsafe`.** `muda` opens a menu over a view by an unsafe call, from the address of the view.
//! Here the menu is asked back of AppKit instead: it takes the place of the main menu, which AppKit
//! gives as an object, then the main menu is put back, all within one turn, before anything is
//! drawn.

use std::cell::RefCell;
use std::collections::HashMap;

use dispatch2::DispatchQueue;
use muda::accelerator::{Accelerator, KeyAccelerator};
use muda::{
    CheckMenuItem, Icon, IconMenuItem, IsMenuItem, Menu, MenuEvent, MenuItem, PredefinedMenuItem,
    Submenu,
};
use objc2::MainThreadMarker;
use objc2::rc::Retained;
use objc2_app_kit::{NSApplication, NSMenu};
use t3dd_math::PAIR_PARTS;
use t3dd_metal_bridge::{main_thread, pop_up_menu};
use t3dd_platform::HeaderWindow;

use super::line::MenusBridge;
use crate::menu::{MenuFrom, MenuPicture, MenuRow, MenuRowKind, MenuRows};

/// Fixed (format): what the identity of our rows starts with: the bar of another owner may live in
/// the same process.
const IDENTITY: &str = "system_ui";

/// Fixed (format): the number of the bar in the identity of a row: the requests start at one.
const BAR: u64 = 0;

/// Fixed (format): what joins the parts of an identity.
const JOINT: char = '.';

/// Fixed (format): what joins the keys of a shortcut.
const KEYS_JOINT: char = '+';

thread_local! {
    /// The menu open now, and its request: what closes it runs on the main thread, held by it.
    static OPEN: RefCell<Option<(u64, Retained<NSMenu>)>> = const { RefCell::new(None) };
}

/// Closes the menu of `request` if it is the one open: asked from any thread, done by the main one,
/// whose queue goes on while a menu holds it.
pub(crate) fn close(request: u64) {
    DispatchQueue::main().exec_async(move || {
        OPEN.with_borrow(|open| {
            if let Some((_, menu)) = open.as_ref().filter(|(id, _)| *id == request) {
                menu.cancelTracking();
            }
        });
    });
}

/// A shortcut, by the place of its key or by the sign it types.
enum Keys {
    Place(Accelerator),
    Sign(KeyAccelerator),
}

impl Keys {
    fn read(keys: &str) -> Option<Self> {
        let key = keys.rsplit(KEYS_JOINT).next()?.trim();
        if key.chars().nth(1).is_none() {
            keys.parse().ok().map(Self::Sign)
        } else {
            keys.parse().ok().map(Self::Place)
        }
    }
}

/// Whether `keys` is a shortcut.
pub(crate) fn keys_read(keys: &str) -> bool {
    Keys::read(keys).is_some()
}

/// The identity of the row `row` of `from`.
fn identity(from: MenuFrom, row: u32) -> String {
    let menu = match from {
        MenuFrom::Bar => BAR,
        MenuFrom::Context(request) => request,
    };
    format!("{IDENTITY}{JOINT}{menu}{JOINT}{row}")
}

/// The row an identity names; none for one of another owner.
fn named(identity: &str) -> Option<(MenuFrom, u32)> {
    let rest = identity.strip_prefix(IDENTITY)?.strip_prefix(JOINT)?;
    let (menu, row) = rest.split_once(JOINT)?;
    let from = match menu.parse().ok()? {
        BAR => MenuFrom::Bar,
        request => MenuFrom::Context(request),
    };
    Some((from, row.parse().ok()?))
}

/// The words of a row, where `muda` reads `&` as the mark of a letter.
fn words(row: &MenuRow) -> String {
    row.words.replace('&', "&&")
}

fn icon(picture: &MenuPicture) -> Option<Icon> {
    Icon::from_rgba(picture.rgba.to_vec(), picture.side_px, picture.side_px).ok()
}

/// A row made.
enum Item {
    Plain(MenuItem),
    Pictured(IconMenuItem),
    Tick(CheckMenuItem),
    Menu(Submenu),
    /// A separator or a heading: never written again.
    Fixed(PredefinedMenuItem),
}

impl Item {
    fn new(from: MenuFrom, row: &MenuRow) -> Self {
        let (id, words, enabled) = (identity(from, row.id), words(row), !row.greyed);
        match row.kind {
            MenuRowKind::Action => match &row.picture {
                Some(picture) => Self::Pictured(IconMenuItem::with_id(
                    id,
                    words,
                    enabled,
                    icon(picture),
                    None,
                )),
                None => Self::Plain(MenuItem::with_id(id, words, enabled, None)),
            },
            MenuRowKind::Tick(on) => {
                Self::Tick(CheckMenuItem::with_id(id, words, enabled, on, None))
            }
            MenuRowKind::Separator => Self::Fixed(PredefinedMenuItem::separator()),
            MenuRowKind::Heading => Self::Fixed(PredefinedMenuItem::section_header(&words)),
            MenuRowKind::Menu | MenuRowKind::WindowMenu | MenuRowKind::HelpMenu => {
                Self::Menu(Submenu::with_id(id, words, enabled))
            }
        }
    }

    fn item(&self) -> &dyn IsMenuItem {
        match self {
            Self::Plain(item) => item,
            Self::Pictured(item) => item,
            Self::Tick(item) => item,
            Self::Menu(item) => item,
            Self::Fixed(item) => item,
        }
    }

    /// Gives it the shortcut `keys`. A key the system has no sign for shows no shortcut: the
    /// row is chosen all the same.
    fn hold(&self, keys: Keys) {
        let _no_sign = match (self, keys) {
            (Self::Plain(item), Keys::Place(place)) => item.set_accelerator(Some(place)),
            (Self::Plain(item), Keys::Sign(sign)) => item.set_key_accelerator(Some(sign)),
            (Self::Pictured(item), Keys::Place(place)) => item.set_accelerator(Some(place)),
            (Self::Pictured(item), Keys::Sign(sign)) => item.set_key_accelerator(Some(sign)),
            (Self::Tick(item), Keys::Place(place)) => item.set_accelerator(Some(place)),
            (Self::Tick(item), Keys::Sign(sign)) => item.set_key_accelerator(Some(sign)),
            (Self::Menu(_) | Self::Fixed(_), _) => Ok(()),
        };
    }

    /// Writes what `row` says and `before` did not.
    fn write(&self, before: &MenuRow, row: &MenuRow) {
        if before.words != row.words {
            let words = words(row);
            match self {
                Self::Plain(item) => item.set_text(words),
                Self::Pictured(item) => item.set_text(words),
                Self::Tick(item) => item.set_text(words),
                Self::Menu(item) => item.set_text(words),
                Self::Fixed(_) => {}
            }
        }
        if before.greyed != row.greyed {
            let enabled = !row.greyed;
            match self {
                Self::Plain(item) => item.set_enabled(enabled),
                Self::Pictured(item) => item.set_enabled(enabled),
                Self::Tick(item) => item.set_enabled(enabled),
                Self::Menu(item) => item.set_enabled(enabled),
                Self::Fixed(_) => {}
            }
        }
        if before.kind != row.kind {
            self.tick(row);
        }
        if before.picture != row.picture
            && let (Self::Pictured(item), Some(picture)) = (self, &row.picture)
        {
            item.set_icon(icon(picture));
        }
    }

    /// Shows the tick `row` says.
    fn tick(&self, row: &MenuRow) {
        if let (Self::Tick(item), MenuRowKind::Tick(on)) = (self, row.kind) {
            item.set_checked(on);
        }
    }
}

/// Whether the items of `before` can be written into those of `rows`: the same rows, in the same
/// order, of the same kinds, a heading of the same words. The shortcuts too: `muda` never takes one
/// away from an item made.
fn same_shape(before: &[MenuRow], rows: &[MenuRow]) -> bool {
    let same = |(before, row): (&MenuRow, &MenuRow)| {
        let kind = |row: &MenuRow| match row.kind {
            MenuRowKind::Tick(_) => MenuRowKind::Tick(false),
            kind => kind,
        };
        before.id == row.id
            && before.under == row.under
            && kind(before) == kind(row)
            && before.keys == row.keys
            && before.picture.is_some() == row.picture.is_some()
            && (row.kind != MenuRowKind::Heading || before.words == row.words)
    };
    before.len() == rows.len() && before.iter().zip(rows).all(same)
}

/// A table made into a menu, an item a row.
struct Built {
    menu: Menu,
    items: Vec<Item>,
}

impl Built {
    fn new(from: MenuFrom, rows: &[MenuRow]) -> Result<Self, muda::Error> {
        let menu = Menu::new();
        let mut items: Vec<Item> = Vec::with_capacity(rows.len());
        let mut menus: HashMap<u32, usize> = HashMap::new();
        for row in rows {
            let item = Item::new(from, row);
            let above = row.under.and_then(|under| items.get(*menus.get(&under)?));
            match above {
                Some(Item::Menu(above)) => above.append(item.item())?,
                _ => menu.append(item.item())?,
            }
            // Once it is in its menu: `muda` refuses there a row that holds a key without a sign,
            // and the whole menu with it.
            if let Some(keys) = row.keys.as_deref().and_then(Keys::read) {
                item.hold(keys);
            }
            if row.kind.holds_rows() {
                menus.insert(row.id, items.len());
            }
            items.push(item);
        }
        Ok(Self { menu, items })
    }

    /// The menu as AppKit holds it: see the head of this file.
    fn native(&self, main: MainThreadMarker) -> Option<Retained<NSMenu>> {
        let application = NSApplication::sharedApplication(main);
        let shown = application.mainMenu();
        self.menu.init_for_nsapp();
        let native = application.mainMenu();
        application.setMainMenu(shown.as_deref());
        native
    }
}

/// The bar of the application, shown.
struct Bar {
    rows: MenuRows,
    built: Built,
    native: Option<Retained<NSMenu>>,
}

/// The menus the system had before ours, to give back.
struct Before {
    main: Option<Retained<NSMenu>>,
    windows: Option<Retained<NSMenu>>,
    help: Option<Retained<NSMenu>>,
}

/// The menus of the application, in AppKit.
#[derive(Default)]
pub(crate) struct AppKitMenus {
    bar: Option<Bar>,
    before: Option<Before>,
    /// The menu opened last, kept until its choice is named.
    open: Option<Built>,
}

impl AppKitMenus {
    /// Makes the menu of `request` and keeps it: as AppKit holds it, not shown.
    pub(crate) fn make(
        &mut self,
        request: u64,
        rows: &[MenuRow],
        main: MainThreadMarker,
    ) -> Option<Retained<NSMenu>> {
        let built = Built::new(MenuFrom::Context(request), rows).ok()?;
        let native = built.native(main);
        self.open = Some(built);
        native
    }

    /// Whether the bar of `application` is ours: another owner may put its own at any time.
    fn holds(&self, application: &NSApplication) -> bool {
        let ours = self.bar.as_ref().and_then(|bar| bar.native.as_ref());
        ours.is_some_and(|ours| {
            let shown = application.mainMenu();
            shown.is_some_and(|shown| Retained::as_ptr(&shown) == Retained::as_ptr(ours))
        })
    }

    /// The menus of `application`, the bar of another owner in it. That owner may have put its bar
    /// alone: a menu of ours still in its place is not one to give back. The one before it is, when
    /// that bar has it.
    fn before_of(&self, application: &NSApplication) -> Before {
        let main = application.mainMenu();
        let ours = self.bar.as_ref().and_then(|bar| bar.native.as_ref());
        // Not found, the place is below zero.
        let has = |bar: Option<&Retained<NSMenu>>, menu: &Retained<NSMenu>| {
            bar.is_some_and(|bar| bar.indexOfItemWithSubmenu(Some(menu)) >= 0)
        };
        let theirs = |now: Option<Retained<NSMenu>>, was: Option<&Retained<NSMenu>>| {
            if now.as_ref().is_some_and(|now| has(ours, now)) {
                was.filter(|was| has(main.as_ref(), was)).cloned()
            } else {
                now
            }
        };
        let was = self.before.as_ref();
        let windows = theirs(
            application.windowsMenu(),
            was.and_then(|was| was.windows.as_ref()),
        );
        let help = theirs(
            application.helpMenu(),
            was.and_then(|was| was.help.as_ref()),
        );
        Before {
            main,
            windows,
            help,
        }
    }

    /// Gives back the bar the system had; the one another owner put since stays, and our menu
    /// of the help leaves its place all the same.
    fn give_back(&mut self, main: MainThreadMarker) {
        if self.bar.is_none() {
            return;
        }
        let application = NSApplication::sharedApplication(main);
        let before = if self.holds(&application) {
            self.before.take()
        } else {
            Some(self.before_of(&application))
        };
        (self.bar, self.before) = (None, None);
        if let Some(before) = before {
            application.setMainMenu(before.main.as_deref());
            application.setWindowsMenu(before.windows.as_deref());
            application.setHelpMenu(before.help.as_deref());
        }
    }
}

impl MenusBridge for AppKitMenus {
    fn show_bar(&mut self, rows: Option<&MenuRows>) -> bool {
        let Ok(main) = main_thread() else {
            return false;
        };
        let Some(rows) = rows else {
            self.give_back(main);
            return false;
        };
        let application = NSApplication::sharedApplication(main);
        let holds = self.holds(&application);
        if let Some(bar) = self
            .bar
            .as_mut()
            .filter(|bar| holds && same_shape(&bar.rows, rows))
        {
            for (item, (before, row)) in bar.built.items.iter().zip(bar.rows.iter().zip(&**rows)) {
                item.write(before, row);
            }
            bar.rows = MenuRows::clone(rows);
            return true;
        }
        let Ok(built) = Built::new(MenuFrom::Bar, rows) else {
            return false;
        };
        if !holds {
            self.before = Some(self.before_of(&application));
        }
        built.menu.init_for_nsapp();
        // A table may have no menu of the help: the one of the bar before does not keep its place.
        // AppKit never lets that of the windows go empty: nothing to ask there.
        application.setHelpMenu(None);
        for (item, row) in built.items.iter().zip(&**rows) {
            if let Item::Menu(menu) = item {
                match row.kind {
                    MenuRowKind::WindowMenu => menu.set_as_windows_menu_for_nsapp(),
                    MenuRowKind::HelpMenu => menu.set_as_help_menu_for_nsapp(),
                    _ => {}
                }
            }
        }
        self.bar = Some(Bar {
            rows: MenuRows::clone(rows),
            native: application.mainMenu(),
            built,
        });
        true
    }

    fn open(
        &mut self,
        request: u64,
        window: &dyn HeaderWindow,
        at_px: [f64; PAIR_PARTS],
        rows: &[MenuRow],
    ) -> bool {
        let (Ok(main), Some(handle)) = (main_thread(), window.handle()) else {
            return false;
        };
        let Some(menu) = self.make(request, rows, main) else {
            return false;
        };
        let at_pt = at_px.map(|at| at / window.scale());
        OPEN.set(Some((request, menu.clone())));
        let chosen = pop_up_menu(&handle, main, &menu, at_pt).unwrap_or(false);
        OPEN.set(None);
        chosen
    }

    fn let_go(&mut self) {
        self.open = None;
    }

    fn clicked(&mut self) -> Option<(MenuFrom, u32)> {
        // The queue of `muda` is one for the process: read only while menus of ours live.
        if self.bar.is_none() && self.open.is_none() {
            return None;
        }
        while let Ok(event) = MenuEvent::receiver().try_recv() {
            let Some((from, row)) = named(&event.id.0) else {
                continue;
            };
            // The system ticks a row by itself as it is chosen: the table alone says the tick.
            if let (MenuFrom::Bar, Some(bar)) = (from, &self.bar) {
                for (item, one) in bar.built.items.iter().zip(&*bar.rows) {
                    if one.id == row {
                        item.tick(one);
                    }
                }
            }
            return Some((from, row));
        }
        None
    }
}
