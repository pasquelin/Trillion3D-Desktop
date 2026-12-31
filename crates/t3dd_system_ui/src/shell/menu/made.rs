//! The tables made into menus of the system by `muda`, the same on every system that has such menus.
//! On the thread of the windows only.

use std::collections::HashMap;

use muda::accelerator::{Accelerator, KeyAccelerator};
use muda::{
    CheckMenuItem, Icon, IconMenuItem, IsMenuItem, Menu, MenuEvent, MenuItem, PredefinedMenuItem,
    Submenu,
};

use crate::menu::{MenuFrom, MenuPicture, MenuRow, MenuRowKind};

/// Fixed (format): what the identity of our rows starts with: the bar of another owner may live in
/// the same process.
const IDENTITY: &str = "system_ui";

/// Fixed (format): the number of the bar in the identity of a row: the requests start at one.
const BAR: u64 = 0;

/// Fixed (format): what joins the parts of an identity.
const JOINT: char = '.';

/// Fixed (format): what joins the keys of a shortcut.
const KEYS_JOINT: char = '+';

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
pub(super) fn words(row: &MenuRow) -> String {
    row.words.replace('&', "&&")
}

pub(super) fn icon(picture: &MenuPicture) -> Option<Icon> {
    Icon::from_rgba(picture.rgba.to_vec(), picture.side_px, picture.side_px).ok()
}

/// A row made.
pub(super) enum Item {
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
}

/// The table `rows` of `from` made into a menu, with an item a row.
pub(super) fn made(from: MenuFrom, rows: &[MenuRow]) -> Result<(Menu, Vec<Item>), muda::Error> {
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
    Ok((menu, items))
}

/// The next row of ours chosen in a menu of the system, by the order of the clicks. Those of another
/// owner are passed over: the queue of `muda` is one for the process.
pub(super) fn next_click() -> Option<(MenuFrom, u32)> {
    std::iter::from_fn(|| MenuEvent::receiver().try_recv().ok())
        .find_map(|event| named(&event.id.0))
}

/// The menus read back from the system: a menu of Windows is made on any thread.
#[cfg(all(test, windows))]
mod tests {
    use super::*;

    fn row(id: u32, under: Option<u32>, kind: MenuRowKind, words: &str) -> MenuRow {
        MenuRow {
            id,
            under,
            kind,
            words: words.to_owned(),
            ..MenuRow::default()
        }
    }

    #[test]
    fn the_rows_read_back_from_windows_are_those_of_the_table() {
        let rows = [
            MenuRow {
                keys: Some("Ctrl+KeyS".into()),
                ..row(1, None, MenuRowKind::Action, "Save & close")
            },
            row(2, None, MenuRowKind::Tick(true), "Grid"),
            row(0, None, MenuRowKind::Separator, ""),
            row(0, None, MenuRowKind::Heading, "Recent"),
            row(3, None, MenuRowKind::Menu, "Open"),
            MenuRow {
                greyed: true,
                ..row(4, Some(3), MenuRowKind::Action, "Level")
            },
            MenuRow {
                // Windows has no sign for it in a menu: the row shows without a shortcut.
                keys: Some("Meta+KeyC".into()),
                ..row(5, None, MenuRowKind::Action, "Copy")
            },
        ];
        let (menu, items) =
            made(MenuFrom::Context(8), &rows).unwrap_or_else(|error| panic!("the menu: {error}"));
        assert_eq!(menu.items().len(), 6, "at the top");
        let [
            Item::Plain(save),
            Item::Tick(grid),
            _,
            _,
            Item::Menu(open),
            Item::Plain(level),
            Item::Plain(copy),
        ] = items.as_slice()
        else {
            panic!("an item a row, of its kind");
        };
        assert_eq!(save.text(), "Save && close", "no letter underlined");
        assert!(save.is_enabled());
        assert!(grid.is_checked());
        assert_eq!(open.items().len(), 1);
        assert_eq!(level.text(), "Level");
        assert!(!level.is_enabled());
        assert_eq!(copy.text(), "Copy");
        assert_eq!(named(&copy.id().0), Some((MenuFrom::Context(8), 5)));
    }
}
