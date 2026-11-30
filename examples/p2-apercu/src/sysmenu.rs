//! The menus of the editor, always the menus of the system: built from the one table of the
//! menus (`shell::MENUS`) through `muda`, never drawn in the window. A row clicked gives the place
//! of its menu and of its row; the window plays the command of that row through the registry.
//!
//! On each system the bar is the system's own, given to it by [`attach`]: on macOS the bar of
//! menus at the top of the screen, whose menu of the application holds About, the settings (⌘,)
//! and Quit. Elsewhere the same table goes to the native bar of the window: on Windows `muda`
//! attaches it to the handle of the window, a call its authors mark as unsafe, so it belongs to the
//! boundary crate of the Win32 window and not to this file; on Linux `muda` takes a GTK window,
//! which the windows of `winit` are not, so the bar goes to the desktop through that same boundary.
//! The preview runs on macOS alone: only the first is compiled here.

use muda::accelerator::Accelerator;
use muda::{CheckMenuItem, IsMenuItem, Menu, MenuEvent, MenuItem, PredefinedMenuItem, Submenu};

use crate::command::Action;
use crate::labels::{Label, Language};
use crate::session::Editor;
use crate::shell::{MENUS, Row};

/// The bar of menus of the system, and its rows that tick.
pub(crate) struct SystemMenu {
    /// Kept alive while the bar shows it.
    _bar: Menu,
    /// The rows that tick: the place of their menu and of their row, and the row.
    ticks: Vec<(usize, usize, CheckMenuItem)>,
}

/// The identity of the row `row` of the menu `menu`.
fn id_of(menu: usize, row: usize) -> String {
    format!("{menu}.{row}")
}

/// The place of the menu and of the row an event of the bar names, if it names one.
pub(crate) fn place_of(event: &MenuEvent) -> Option<(usize, usize)> {
    let (menu, row) = event.id.0.split_once('.')?;
    Some((menu.parse().ok()?, row.parse().ok()?))
}

/// The event the system gives when `row` of the menus is clicked, if the menus hold it.
pub(crate) fn event_of(row: Row) -> Option<MenuEvent> {
    MENUS.iter().enumerate().find_map(|(menu, (_, rows))| {
        let place = rows.iter().position(|known| *known == row)?;
        Some(MenuEvent {
            id: muda::MenuId(id_of(menu, place)),
        })
    })
}

/// The shortcut the bar of the system shows and plays for `row`: those with Command alone,
/// which the system keeps for its menus.
fn accelerator(row: Row) -> Option<Accelerator> {
    let keys = match row {
        Row::Act(Action::Quit) => "CmdOrCtrl+KeyQ",
        Row::Act(Action::Settings(true)) => "CmdOrCtrl+Comma",
        Row::Act(Action::Undo) => "CmdOrCtrl+KeyZ",
        Row::Act(Action::Redo) => "CmdOrCtrl+Shift+KeyZ",
        // The shortcut of the system for the full screen.
        Row::Fullscreen => "Ctrl+Super+KeyF",
        _ => return None,
    };
    keys.parse().ok()
}

/// Gives `bar` to the system: on macOS, the bar of menus of the application.
fn attach(bar: &Menu) {
    bar.init_for_nsapp();
}

impl SystemMenu {
    /// Puts the menus in the bar of the system, in `language`, ticked as `editor` stands.
    pub(crate) fn install(
        language: Language,
        editor: &Editor,
        paused: bool,
    ) -> Result<Self, String> {
        let failed = |error: muda::Error| format!("the bar of menus of the system: {error}");
        let bar = Menu::new();
        let brand = Submenu::new(Label::Brand.text(language), true);
        brand
            .append(&PredefinedMenuItem::about(
                Some(Label::About.text(language)),
                Some(muda::AboutMetadata {
                    name: Some(Label::Brand.text(language).to_owned()),
                    version: Some(env!("CARGO_PKG_VERSION").to_owned()),
                    ..muda::AboutMetadata::default()
                }),
            ))
            .map_err(failed)?;
        brand
            .append(&PredefinedMenuItem::separator())
            .map_err(failed)?;
        // The settings, where the system keeps them: in the menu of the application (⌘,).
        let settings = Row::Act(Action::Settings(true));
        if let Some(place) = MENUS[0].1.iter().position(|row| *row == settings) {
            brand
                .append(&MenuItem::with_id(
                    id_of(0, place),
                    format!("{}…", Label::SetTitle.text(language)),
                    true,
                    accelerator(settings),
                ))
                .map_err(failed)?;
            brand
                .append(&PredefinedMenuItem::separator())
                .map_err(failed)?;
        }
        brand
            .append(&MenuItem::with_id(
                id_of(0, MENUS[0].1.len() - 1),
                Label::Quit.text(language),
                true,
                accelerator(Row::Act(Action::Quit)),
            ))
            .map_err(failed)?;
        bar.append(&brand).map_err(failed)?;
        let mut ticks = Vec::new();
        for (menu, (title, rows)) in MENUS.iter().enumerate() {
            let submenu = Submenu::new(title.text(language), true);
            for (place, row) in rows.iter().enumerate() {
                // Quit and the settings are in the menu of the application, where the system
                // keeps them.
                if matches!(*row, Row::Act(Action::Quit | Action::Settings(true))) {
                    continue;
                }
                let words = row.label().text(language);
                let item: Box<dyn IsMenuItem> = match row {
                    Row::Separator => Box::new(PredefinedMenuItem::separator()),
                    // Greyed as the editor of the style greys a row it cannot play; a heading
                    // greyed too, the system's menus having no heading of their own.
                    Row::Inert(_) | Row::Heading(_) => Box::new(MenuItem::new(words, false, None)),
                    _ => match row.ticked(editor, paused) {
                        Some(on) => {
                            let check = CheckMenuItem::with_id(
                                id_of(menu, place),
                                words,
                                true,
                                on,
                                accelerator(*row),
                            );
                            ticks.push((menu, place, check.clone()));
                            Box::new(check)
                        }
                        None => Box::new(MenuItem::with_id(
                            id_of(menu, place),
                            words,
                            true,
                            accelerator(*row),
                        )),
                    },
                };
                submenu.append(item.as_ref()).map_err(failed)?;
            }
            bar.append(&submenu).map_err(failed)?;
        }
        attach(&bar);
        Ok(Self { _bar: bar, ticks })
    }

    /// Ticks the rows as `editor` stands.
    pub(crate) fn follow(&self, editor: &Editor, paused: bool) {
        for (menu, place, check) in &self.ticks {
            if let Some(on) = MENUS[*menu].1[*place].ticked(editor, paused)
                && check.is_checked() != on
            {
                check.set_checked(on);
            }
        }
    }
}
