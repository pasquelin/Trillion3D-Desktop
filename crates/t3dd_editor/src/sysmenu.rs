//! The menus of the editor, always the menus of the system: built from the one table of the
//! menus (`shell::MENUS`) through `muda`, never drawn in the window. A row clicked gives the place
//! of its menu, of its row and, in a row that hangs to the right, of its own row; the window
//! plays the command of that row through the registry.
//!
//! On each system the bar is the system's own, given to it by [`attach`]: on macOS the bar of
//! menus at the top of the screen, whose menu of the application holds About and Quit. Elsewhere
//! the same table goes to the native bar of the window: on Windows `muda` attaches it to the
//! handle of the window, a call its authors mark as unsafe, so it belongs to the boundary crate of
//! the Win32 window and not to this file; on Linux `muda` takes a GTK window, which the windows of
//! the engine are not, so the bar goes to the desktop through that same boundary. The editor runs on
//! macOS alone: only the first is compiled here.

use muda::accelerator::{Accelerator, KeyAccelerator, Modifiers};
use muda::{
    CheckMenuItem, IconMenuItem, IsMenuItem, Menu, MenuEvent, MenuItem, PredefinedMenuItem, Submenu,
};

use crate::calibrator::{MENU, MenuRow};
use crate::command::{self, Combination, Shortcuts};
use crate::documents::{document_tile, held};
use crate::labels::{Label, Language};
use crate::sample_data::DOCUMENT_COUNT;
use crate::session::Editor;
use crate::shell::{Line, MENUS, Row};
use crate::theme;
use t3dd_controls::canvas::Pixel;
use t3dd_controls::icons::Icon;

/// Fixed (standard): the keys a field of text edits with on macOS (cut, copy, paste, all): the bar never holds them, neither
/// for their rows while the engine plays none of them nor for a row a shortcut of the session
/// gives one of them, so that they reach the field that has the keyboard.
const FIELD_KEYS: [&str; 4] = ["Meta+KeyX", "Meta+KeyC", "Meta+KeyV", "Meta+KeyA"];

/// A row of the bar that ticks: the row of the table it is, its item, and what it shows.
type Tick = (&'static Line, CheckMenuItem, Shown);

/// A row of the bar whose action the shortcuts of the session play: the row of the table it is,
/// its item, and the shortcut it shows ([`held_accelerator`]), written again only when it changes.
type Played = (&'static Line, RowItem, Option<KeyAccelerator>);

/// A row of the bar that holds the keys the table writes beside it ([`accelerator`]): its item and
/// those keys, which it shows while the bar holds its keys ([`SystemMenu::hold_keys`]).
type Fixed = (RowItem, Accelerator);

/// A row of the bar that plays an action: the row of the table it is, its item, and whether it is
/// shown active, written again only when the action finds work or none
/// ([`command::Action::has_work`]).
type Live = (&'static Line, RowItem, bool);

/// The item of a row of the bar that holds keys: a row that ticks or not.
#[derive(Clone)]
enum RowItem {
    Plain(MenuItem),
    Check(CheckMenuItem),
}

impl RowItem {
    /// Shows it active, or greyed.
    fn enable(&self, on: bool) {
        match self {
            Self::Plain(item) => item.set_enabled(on),
            Self::Check(check) => check.set_enabled(on),
        }
    }

    /// Gives it the shortcut `keys`, read by the sign its key types (none: no shortcut).
    fn hold(&self, keys: Option<KeyAccelerator>) -> Result<(), muda::Error> {
        match self {
            Self::Plain(item) => item.set_key_accelerator(keys),
            Self::Check(check) => check.set_key_accelerator(keys),
        }
    }

    /// Gives it the shortcut `keys`, read at its place on the keyboard (none: no shortcut).
    fn hold_fixed(&self, keys: Option<Accelerator>) -> Result<(), muda::Error> {
        match self {
            Self::Plain(item) => item.set_accelerator(keys),
            Self::Check(check) => check.set_accelerator(keys),
        }
    }
}

/// What to write to a row that shows `shown` so that it shows `wanted` (the keys a row the session
/// plays is to hold, none while a capture of a shortcut waits; whether a row is active): none to
/// write when it shows it already; then shown.
fn to_write<T: Clone + PartialEq>(shown: &mut T, wanted: T) -> Option<T> {
    (*shown != wanted).then(|| {
        shown.clone_from(&wanted);
        wanted
    })
}

/// What a row that ticks shows: its tick as last written (none when not known: the system ticks
/// a row by itself when it is clicked), and whether its words say its panel is in a window of its
/// own. The item is written only when the editor stands otherwise: never asked, never written
/// again at each image.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
struct Shown {
    tick: Option<bool>,
    apart: bool,
}

impl Shown {
    /// The tick to write for a row the editor ticks `on`, if it is not the one shown; then shown.
    fn tick_to_write(&mut self, on: bool) -> Option<bool> {
        (self.tick != Some(on)).then(|| {
            self.tick = Some(on);
            on
        })
    }
}

/// The bar of menus of the system, its rows that tick, File › Recent documents and File › Recent
/// projects.
pub(crate) struct SystemMenu {
    /// Kept alive while the bar shows it.
    _bar: Menu,
    /// The language of its words.
    language: Language,
    /// The rows that tick.
    ticks: Vec<Tick>,
    /// The rows that play an action, greyed while it has nothing to do.
    live: Vec<Live>,
    /// The rows whose action the shortcuts of the session play.
    played: Vec<Played>,
    /// The rows that hold the keys the table writes beside them.
    fixed: Vec<Fixed>,
    /// Whether its rows hold their keys: not while a capture of a shortcut waits, which then
    /// takes every combination ([`Self::hold_keys`]).
    holding: bool,
    /// The version of the shortcuts of the session its rows hold: those of [`Self::played`] are
    /// read again once they change ([`Self::follow`]).
    shortcuts: u64,
    /// The pixels of a point of the screen: the pictures of its rows are drawn at it.
    scale: f64,
    /// File › Recent documents, once built.
    recent: Option<RecentMenu>,
    /// File › Recent projects, once built.
    projects: Option<ProjectsMenu>,
    /// The rows of Tools › Debug that may be greyed, once built: each row, its item and whether it
    /// shows active.
    debug: Vec<(MenuRow, MenuItem, bool)>,
}

/// File › Recent projects in the bar: its submenu, the place of its row in the table (its menu,
/// its row), and the folders it lists, the most recent first: its rows are written again only
/// when what is kept of them changes.
struct ProjectsMenu {
    submenu: Submenu,
    at: (usize, usize),
    shown: Vec<String>,
}

/// File › Recent documents in the bar: its submenu, the place of its row in the table (its menu,
/// its row), and the documents it lists, by their places in [`crate::sample_data::DOCUMENTS`]:
/// its rows are written again only when they change.
struct RecentMenu {
    submenu: Submenu,
    at: (usize, usize),
    shown: ([usize; DOCUMENT_COUNT], usize),
}

/// A row of File › Recent documents: its identity, its words, and the glyph and the tint of the
/// kind of its document; the greyed row that says there is none has no glyph and plays nothing.
#[derive(Debug, PartialEq)]
struct RecentRow {
    id: String,
    words: String,
    kind: Option<(Icon, Pixel)>,
}

/// The rows of File › Recent documents at `at` (its menu, its row), in `language`, for the
/// documents `recent`, by their places in [`crate::sample_data::DOCUMENTS`], the most recent
/// first: a row each, its identity naming its document; or, with none, one greyed row that says
/// so.
fn recent_rows(at: (usize, usize), recent: &[usize], language: Language) -> Vec<RecentRow> {
    let mut rows: Vec<RecentRow> = recent
        .iter()
        .filter_map(|document| {
            let tile = document_tile(*document)?;
            Some(RecentRow {
                id: id_of(at.0, at.1, Some(*document)),
                words: tile.title.to_owned(),
                kind: Some(tile.kind),
            })
        })
        .collect();
    none_row(&mut rows, at, Label::RecentNone.text(language));
    rows
}

/// With no row in `rows`, one greyed row at `at` that says so in `words`: the one writing of a
/// list of recent rows left empty.
fn none_row(rows: &mut Vec<RecentRow>, at: (usize, usize), words: &str) {
    if rows.is_empty() {
        rows.push(RecentRow {
            id: format!("{}.none", id_of(at.0, at.1, None)),
            words: words.to_owned(),
            kind: None,
        });
    }
}

/// The rows of File › Recent projects at `at` (its menu, its row), in `language`, for the folders
/// `projects`, the most recent first: a row each, named by the name of its folder (and, when
/// another has the same name, by the folder it lies in too), its identity naming its rank; or,
/// with none, one greyed row that says so.
fn project_rows(at: (usize, usize), projects: &[String], language: Language) -> Vec<RecentRow> {
    let name_of = |folder: &str| {
        std::path::Path::new(folder).file_name().map_or_else(
            || folder.to_owned(),
            |name| name.to_string_lossy().into_owned(),
        )
    };
    let mut rows: Vec<RecentRow> = projects
        .iter()
        .enumerate()
        .map(|(rank, folder)| {
            let name = name_of(folder);
            let twice = projects
                .iter()
                .filter(|other| name_of(other) == name)
                .nth(1)
                .is_some();
            let parent = std::path::Path::new(folder).parent();
            let words = match parent.filter(|_| twice) {
                Some(parent) => format!("{name} — {}", parent.display()),
                None => name,
            };
            RecentRow {
                id: id_of(at.0, at.1, Some(rank)),
                words,
                kind: Some((Icon::Folder, theme::chart().muted)),
            }
        })
        .collect();
    none_row(&mut rows, at, Label::RecentProjectsNone.text(language));
    rows
}

/// The pixels of the picture of a row of a menu of the system, red, green, blue and alpha, and
/// its side: `icon` in `tint` at the middle of a clear square of
/// [`theme::SYSTEM_MENU_PICTURE`] points, at `scale` pixels a point.
fn picture_pixels((icon, tint): (Icon, Pixel), scale: f64) -> (Vec<u8>, u32) {
    let side = theme::px(theme::SYSTEM_MENU_PICTURE, scale);
    let glyph = theme::px(theme::chart().icon_small, scale);
    t3dd_controls::widgets::Glyph::picture(icon, tint, (side, glyph))
}

/// Puts `rows` in `submenu`, each with the picture of its kind at `scale`; the greyed one alone.
fn fill_recent(submenu: &Submenu, rows: &[RecentRow], scale: f64) -> Result<(), muda::Error> {
    for row in rows {
        match row.kind {
            Some(kind) => {
                let (pixels, side) = picture_pixels(kind, scale);
                let picture = muda::Icon::from_rgba(pixels, side, side).ok();
                let words = row.words.as_str();
                let item = IconMenuItem::with_id(row.id.as_str(), words, true, picture, None);
                submenu.append(&item)?;
            }
            None => {
                let item = MenuItem::with_id(row.id.as_str(), row.words.as_str(), false, None);
                submenu.append(&item)?;
            }
        }
    }
    Ok(())
}

/// The action a row of Tools › Debug clicked plays, if `event` names one that plays.
pub(crate) fn debug_of(event: &MenuEvent) -> Option<command::Action> {
    let (line, place) = hung_of(event)?;
    (line.row == Row::Debug)
        .then(|| MENU.get(place).and_then(|row| row.action()))
        .flatten()
}

/// The document a row of File › Recent documents clicked opens again, by its place in
/// [`crate::sample_data::DOCUMENTS`], if `event` names one.
pub(crate) fn recent_of(event: &MenuEvent) -> Option<usize> {
    let (line, document) = hung_of(event)?;
    (line.row == Row::Recent && document < DOCUMENT_COUNT).then_some(document)
}

/// The folder a row of File › Recent projects clicked names, if `event` names one, as the menu
/// listed it (`shown`): not the project kept at that rank now, which a project opened since moves.
fn project_clicked<'a>(shown: &'a [String], event: &MenuEvent) -> Option<&'a str> {
    let (line, rank) = hung_of(event)?;
    (line.row == Row::RecentProjects)
        .then(|| shown.get(rank).map(String::as_str))
        .flatten()
}

/// The place an event of the bar names: its menu, its row, and the row within it if it hangs:
/// **the one reading** of an identity ([`id_of`] writes it). None for an identity of another
/// form (the greyed row that says a list is empty).
fn place_of(event: &MenuEvent) -> Option<(usize, usize, Option<usize>)> {
    let mut parts = event.id.0.split('.');
    let menu = parts.next()?.parse().ok()?;
    let row = parts.next()?.parse().ok()?;
    let within = match parts.next() {
        None => None,
        Some(within) => Some(within.parse().ok()?),
    };
    Some((menu, row, within))
}

/// The row of the table an event of the bar names and the row hung from it, if it names both.
fn hung_of(event: &MenuEvent) -> Option<(&'static Line, usize)> {
    let (menu, row, within) = place_of(event)?;
    Some((MENUS.get(menu)?.1.get(row)?, within?))
}

/// Whether the row `line` has anything to do as `editor` stands: a row that plays an action while
/// that action finds work (charte §7.1: greyed otherwise); any other row that plays, always.
fn has_work(line: &Line, editor: &Editor) -> bool {
    match line.row {
        Row::Act(action) => action.has_work(editor),
        _ => true,
    }
}

/// Whether the row `line` names a panel in a window of its own, as `editor` stands.
fn apart(line: &Line, editor: &Editor) -> bool {
    matches!(line.row, Row::Panel(panel) if editor.kept().layout.window(panel).is_some())
}

/// The identity of the row at `place`: the menu, the row, and the row within it if it hangs.
fn id_of(menu: usize, row: usize, within: Option<usize>) -> String {
    match within {
        Some(within) => format!("{menu}.{row}.{within}"),
        None => format!("{menu}.{row}"),
    }
}

/// The row of the table an event of the bar names, if it names one.
pub(crate) fn line_of(event: &MenuEvent) -> Option<&'static Line> {
    let (menu, row, within) = place_of(event)?;
    let line = MENUS.get(menu)?.1.get(row)?;
    match (within, line.row) {
        (None, _) => Some(line),
        (Some(within), Row::Sub(lines)) => lines.get(within),
        (Some(_), _) => None,
    }
}

/// The event the system gives when `row` of the menus is clicked, if the menus hold it.
#[cfg(any(test, feature = "self-test"))]
pub(crate) fn event_of(row: Row) -> Option<MenuEvent> {
    MENUS.iter().enumerate().find_map(|(menu, (_, lines))| {
        lines.iter().enumerate().find_map(|(place, line)| {
            let within = match line.row {
                Row::Sub(hung) => Some(hung.iter().position(|one| one.row == row)?),
                known if known == row => None,
                _ => return None,
            };
            Some(MenuEvent {
                id: muda::MenuId(id_of(menu, place, within)),
            })
        })
    })
}

/// Whether the shortcuts of the session play the action of `line`: the bar gives it their keys,
/// never those of the table ([`held_accelerator`]).
fn session_plays(line: &Line) -> bool {
    matches!(line.row, Row::Act(action) if command::plays(action))
}

/// The shortcut the bar of the system shows and plays for `line`, from the keys the table writes
/// beside it: those held with Command, which the system keeps for its menus; a key alone, or with
/// Option, Shift or Control only, stays the window's, where a field of text types it. None for a
/// row whose action the shortcuts of the session play ([`held_accelerator`]).
fn accelerator(line: &Line) -> Option<Accelerator> {
    if session_plays(line) {
        return None;
    }
    if !line.keys.split('+').any(|part| part == "Meta") || FIELD_KEYS.contains(&line.keys) {
        return None;
    }
    line.keys.parse().ok()
}

/// The combination the keys `keys` of the table write (`Shift+Meta+KeyS`), as a capture reads it;
/// none with Control held, which no combination holds, or for a key it does not read.
fn table_combination(keys: &str) -> Option<Combination> {
    let mut parts = keys.split('+');
    let key = parts.next_back()?;
    let mut mods = t3dd_controls::widgets::Mods::NONE;
    for part in parts {
        mods = match part {
            "Shift" => mods.with_shift(true),
            "Meta" => mods.with_command(true),
            "Alt" => mods.with_alt(true),
            _ => return None,
        };
    }
    let key = match command::place_sign(key) {
        Some(sign) => t3dd_controls::widgets::Key::Letter(sign),
        None => command::key_named(key)?,
    };
    Some((key, mods))
}

/// The row of the menus that keeps `combination`, if one does: a row the session does not play
/// whose keys write it: held with Command, the bar holds them by itself, or a field of text edits
/// with them ([`FIELD_KEYS`]); without, they are the keys a row the engine cannot play yet keeps
/// for itself (R pivots, S scales, M snaps), which no other action ever plays. A shortcut of the
/// session is never given it: the system would play that row, or the field, and never the
/// shortcut; or the key would play another thing than its row says.
pub(crate) fn kept_by_bar(combination: Combination) -> Option<&'static Line> {
    static KEPT: std::sync::OnceLock<Vec<(Combination, &'static Line)>> =
        std::sync::OnceLock::new();
    let kept = KEPT.get_or_init(|| {
        MENUS
            .iter()
            .flat_map(|&(_, lines)| lines.iter())
            .flat_map(|line| match line.row {
                Row::Sub(hung) => hung,
                _ => std::slice::from_ref(line),
            })
            .filter(|line| !session_plays(line))
            .filter_map(|line| Some((table_combination(line.keys)?, line)))
            .collect()
    });
    kept.iter()
        .find(|(keeps, _)| *keeps == combination)
        .map(|(_, line)| *line)
}

/// The shortcut the bar of the system shows and plays for `line`, a row whose action the
/// shortcuts of the session play: the first of its combinations held with Command, by the sign
/// its key types, as a capture reads it, but one another row of the bar keeps ([`kept_by_bar`]:
/// its own keys, or those a field of text edits with), which a file of an earlier version may
/// give it, so that no combination stands on two rows; none when it holds none (any other stays
/// the window's).
fn held_accelerator(line: &Line, shortcuts: &Shortcuts) -> Option<KeyAccelerator> {
    let Row::Act(action) = line.row else {
        return None;
    };
    let (key, mods) = shortcuts
        .combinations(action)
        .into_iter()
        .flatten()
        .find(|combination| {
            combination.1.command
                && kept_by_bar(*combination).is_none()
                && !FIELD_KEYS
                    .iter()
                    .any(|keys| table_combination(keys) == Some(*combination))
        })?;
    let mut held = Modifiers::META;
    held.set(Modifiers::SHIFT, mods.shift);
    held.set(Modifiers::ALT, mods.alt);
    let key = match key {
        t3dd_controls::widgets::Key::Letter(letter) => {
            muda::accelerator::Key::Character(letter.into())
        }
        t3dd_controls::widgets::Key::Space => muda::accelerator::Key::Character(" ".into()),
        named => format!("{:?}", command::named_key(named)?).parse().ok()?,
    };
    Some(KeyAccelerator::new(held, key))
}

/// Gives `bar` to the system: on macOS, the bar of menus of the application.
fn attach(bar: &Menu) {
    bar.init_for_nsapp();
}

/// What the bar is built from: its language, the editor its ticks follow, the shortcuts of the
/// session its rows hold, the documents of the project opened last (File › Recent documents), the
/// pixels of a point of the screen.
#[derive(Clone, Copy)]
pub(crate) struct MenuState<'a> {
    pub(crate) language: Language,
    pub(crate) editor: &'a Editor,
    pub(crate) shortcuts: &'a Shortcuts,
    pub(crate) recent: &'a [usize],
    /// The projects opened, as File › Recent projects lists them
    /// ([`crate::session::Session::recent_projects_shown`]).
    pub(crate) projects: &'a [String],
    /// Whether the panel of measures is shown over the view.
    pub(crate) measures: bool,
    pub(crate) scale: f64,
}

/// What [`SystemMenu::install`] keeps of the items it builds: the rows that tick, those whose
/// action the shortcuts of the session play, those that hold the keys of the table, File › Recent
/// documents.
#[derive(Default)]
struct Kept {
    ticks: Vec<Tick>,
    live: Vec<Live>,
    played: Vec<Played>,
    fixed: Vec<Fixed>,
    recent: Option<RecentMenu>,
    projects: Option<ProjectsMenu>,
    debug: Vec<(MenuRow, MenuItem, bool)>,
}

impl Kept {
    /// Keeps `item`, the item of `line`, among the rows that hold keys: those the session plays
    /// with the keys of `shortcuts`, given now to the item made with none, only when there are
    /// some; and those the table writes keys beside, `fixed` ([`accelerator`]), which the item
    /// holds already.
    fn keys_of(
        &mut self,
        (line, item): (&'static Line, RowItem),
        fixed: Option<Accelerator>,
        shortcuts: &Shortcuts,
    ) -> Result<(), muda::Error> {
        if session_plays(line) {
            let shown = held_accelerator(line, shortcuts);
            if shown.is_some() {
                item.hold(shown.clone())?;
            }
            self.played.push((line, item, shown));
        } else if let Some(keys) = fixed {
            self.fixed.push((item, keys));
        }
        Ok(())
    }
}

/// The item of the bar for `line`, at `place`, as `state` stands; the rows that tick, those that
/// hold keys and File › Recent documents kept in `kept`.
fn item_of(
    line: &'static Line,
    (menu, row, within): (usize, usize, Option<usize>),
    state: MenuState<'_>,
    kept: &mut Kept,
) -> Result<Box<dyn IsMenuItem>, muda::Error> {
    let (language, editor) = (state.language, state.editor);
    let words = line.text_now(language, editor);
    let id = id_of(menu, row, within);
    let fixed = accelerator(line);
    let (item, keyed): (Box<dyn IsMenuItem>, RowItem) = match line.row {
        Row::Separator => return Ok(Box::new(PredefinedMenuItem::separator())),
        // Greyed as the editor of the style greys a row it cannot play; a heading greyed too,
        // the system's menus having no heading of their own.
        Row::Inert | Row::Heading => {
            let plain = MenuItem::with_id(id, words, false, fixed);
            (Box::new(plain.clone()), RowItem::Plain(plain))
        }
        Row::Switch(on) => {
            let check = CheckMenuItem::with_id(id, words, false, on, fixed);
            (Box::new(check.clone()), RowItem::Check(check))
        }
        Row::Sub(lines) => {
            let hung = Submenu::new(words, true);
            for (place, one) in lines.iter().enumerate() {
                let item = item_of(one, (menu, row, Some(place)), state, kept)?;
                hung.append(item.as_ref())?;
            }
            return Ok(Box::new(hung));
        }
        // The documents opened last, as the welcome lists them: same order, glyph and tint.
        Row::Recent => {
            let hung = Submenu::new(words, true);
            let rows = recent_rows((menu, row), state.recent, language);
            fill_recent(&hung, &rows, state.scale)?;
            kept.recent = Some(RecentMenu {
                submenu: hung.clone(),
                at: (menu, row),
                shown: held(state.recent),
            });
            return Ok(Box::new(hung));
        }
        // The calibrator, a heading per family and a row per test scene, the test images; a row
        // that cannot play greyed, saying why in its words.
        Row::Debug => {
            let hung = Submenu::new(words, true);
            let calibrator = &editor.kept().calibrator;
            for (place, debug) in MENU.iter().enumerate() {
                if *debug == MenuRow::Rule {
                    hung.append(&PredefinedMenuItem::separator())?;
                    continue;
                }
                let enabled = debug.enabled(calibrator);
                let item = MenuItem::with_id(
                    id_of(menu, row, Some(place)),
                    debug.words(language),
                    enabled,
                    None,
                );
                hung.append(&item)?;
                kept.debug.push((*debug, item, enabled));
            }
            return Ok(Box::new(hung));
        }
        // The projects opened, the most recent first, by the names of their folders.
        Row::RecentProjects => {
            let hung = Submenu::new(words, true);
            let rows = project_rows((menu, row), state.projects, language);
            fill_recent(&hung, &rows, state.scale)?;
            kept.projects = Some(ProjectsMenu {
                submenu: hung.clone(),
                at: (menu, row),
                shown: state.projects.to_vec(),
            });
            return Ok(Box::new(hung));
        }
        _ => {
            let enabled = has_work(line, editor);
            // The settings say the tick of the panel of measures, the editor every other.
            let ticked = match line.row {
                Row::Measures => Some(state.measures),
                row => row.ticked(editor),
            };
            let (item, keyed): (Box<dyn IsMenuItem>, RowItem) = match ticked {
                Some(on) => {
                    let check = CheckMenuItem::with_id(id, words, enabled, on, fixed);
                    let shown = Shown {
                        tick: Some(on),
                        apart: apart(line, editor),
                    };
                    kept.ticks.push((line, check.clone(), shown));
                    (Box::new(check.clone()), RowItem::Check(check))
                }
                None => {
                    let plain = MenuItem::with_id(id, words, enabled, fixed);
                    (Box::new(plain.clone()), RowItem::Plain(plain))
                }
            };
            if matches!(line.row, Row::Act(_)) {
                kept.live.push((line, keyed.clone(), enabled));
            }
            (item, keyed)
        }
    };
    kept.keys_of((line, keyed), fixed, state.shortcuts)?;
    Ok(item)
}

impl SystemMenu {
    /// Puts the menus in the bar of the system, as `state` stands, its rows holding their keys.
    pub(crate) fn install(state: MenuState<'_>) -> Result<Self, String> {
        let failed = |error: muda::Error| format!("the bar of menus of the system: {error}");
        let bar = Menu::new();
        let mut kept = Kept::default();
        for (menu, (title, lines)) in MENUS.iter().enumerate() {
            let submenu = Submenu::new(title.text(state.language), true);
            for (row, line) in lines.iter().enumerate() {
                let item = item_of(line, (menu, row, None), state, &mut kept).map_err(failed)?;
                submenu.append(item.as_ref()).map_err(failed)?;
            }
            bar.append(&submenu).map_err(failed)?;
        }
        attach(&bar);
        Ok(Self {
            _bar: bar,
            language: state.language,
            ticks: kept.ticks,
            live: kept.live,
            played: kept.played,
            fixed: kept.fixed,
            holding: true,
            shortcuts: state.shortcuts.version(),
            scale: state.scale,
            recent: kept.recent,
            projects: kept.projects,
            debug: kept.debug,
        })
    }

    /// Ticks the row of the panel of measures as it is `shown`, which the settings say and not the
    /// editor ([`Self::follow`]): written only when it shows otherwise.
    pub(crate) fn follow_measures(&mut self, shown: bool) {
        for (line, check, ticked) in &mut self.ticks {
            if line.row == Row::Measures
                && let Some(on) = ticked.tick_to_write(shown)
            {
                check.set_checked(on);
            }
        }
    }

    /// The folder a row of File › Recent projects clicked names, as the menu lists it, if
    /// `event` names one.
    pub(crate) fn recent_project(&self, event: &MenuEvent) -> Option<&str> {
        project_clicked(&self.projects.as_ref()?.shown, event)
    }

    /// Its rows hold their keys (`holding`), or none while a capture of a shortcut waits: the
    /// system plays the keys of its menus before the window, and the capture is to take every
    /// combination, one a row holds too. The rows the session plays hold the keys of
    /// `shortcuts`. Nothing is written when it holds them already as asked.
    pub(crate) fn hold_keys(&mut self, holding: bool, shortcuts: &Shortcuts) {
        if holding == self.holding {
            return;
        }
        self.holding = holding;
        for (item, keys) in &self.fixed {
            if let Err(error) = item.hold_fixed(holding.then_some(*keys)) {
                t3dd_base::say_error!("t3dd-editor: a shortcut of the bar of menus: {error}");
            }
        }
        self.write_played(shortcuts);
    }

    /// Gives the rows the session plays the keys of `shortcuts`, none while a capture waits: only
    /// the rows that show otherwise are written.
    fn write_played(&mut self, shortcuts: &Shortcuts) {
        self.shortcuts = shortcuts.version();
        for (line, item, shown) in &mut self.played {
            // None held while a capture waits: its keys are not read for nothing.
            let keys = self
                .holding
                .then(|| held_accelerator(line, shortcuts))
                .flatten();
            if let Some(write) = to_write(shown, keys)
                && let Err(error) = item.hold(write)
            {
                t3dd_base::say_error!("t3dd-editor: a shortcut of the bar of menus: {error}");
            }
        }
    }

    /// Ticks the rows as `editor` stands, greys the rows whose action has nothing to do and makes
    /// active again those that have, words anew the row of a panel that went into a window of its
    /// own or came back, gives the rows the session plays the keys of `shortcuts` once they
    /// changed, and lists again in File › Recent documents the documents `recent` once they
    /// changed: only the rows that show otherwise are written, none asked to the system.
    pub(crate) fn follow(
        &mut self,
        (editor, shortcuts): (&Editor, &Shortcuts),
        (recent, projects): (&[usize], &[String]),
    ) {
        for (line, item, shown) in &mut self.live {
            if let Some(on) = to_write(shown, has_work(line, editor)) {
                item.enable(on);
            }
        }
        let calibrator = &editor.kept().calibrator;
        for (debug, item, shown) in &mut self.debug {
            if let Some(on) = to_write(shown, debug.enabled(calibrator)) {
                item.set_enabled(on);
            }
        }
        if self.shortcuts != shortcuts.version() {
            self.write_played(shortcuts);
        }
        let now = held(recent);
        if let Some(menu) = self.recent.as_mut()
            && menu.shown != now
        {
            while menu.submenu.remove_at(0).is_some() {}
            let rows = recent_rows(menu.at, recent, self.language);
            if let Err(error) = fill_recent(&menu.submenu, &rows, self.scale) {
                t3dd_base::say_error!(
                    "t3dd-editor: the recent documents of the bar of menus: {error}"
                );
            }
            menu.shown = now;
        }
        if let Some(menu) = self.projects.as_mut()
            && menu.shown != projects
        {
            while menu.submenu.remove_at(0).is_some() {}
            let rows = project_rows(menu.at, projects, self.language);
            if let Err(error) = fill_recent(&menu.submenu, &rows, self.scale) {
                t3dd_base::say_error!(
                    "t3dd-editor: the recent projects of the bar of menus: {error}"
                );
            }
            menu.shown.clear();
            menu.shown.extend_from_slice(projects);
        }
        for (line, check, shown) in &mut self.ticks {
            let ticked = line.row.ticked(editor);
            if let Some(on) = ticked.and_then(|on| shown.tick_to_write(on)) {
                check.set_checked(on);
            }
            let now = apart(line, editor);
            if now != shown.apart {
                shown.apart = now;
                check.set_text(line.text_now(self.language, editor));
            }
        }
    }

    /// The row of `event` was clicked: the system ticked or unticked it by itself, so its tick is
    /// no longer known, and the next [`Self::follow`] writes it as the editor stands.
    pub(crate) fn clicked(&mut self, event: &MenuEvent) {
        if let Some(clicked) = line_of(event) {
            let ticks = self.ticks.iter_mut();
            forget_clicked(ticks.map(|(line, _, shown)| (line.row, shown)), clicked.row);
        }
    }
}

/// Forgets the tick shown of each of `ticks` (its row, what it shows) that is the row `clicked`.
fn forget_clicked<'s>(ticks: impl Iterator<Item = (Row, &'s mut Shown)>, clicked: Row) {
    for (row, shown) in ticks {
        if row == clicked {
            shown.tick = None;
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::labels::Label;
    use crate::shell::MENU_COUNT;

    /// Every line of the bar, menu by menu, those of a submenu in its place: the row that opens a
    /// submenu left out.
    fn every_line() -> impl Iterator<Item = &'static Line> {
        let menus: &'static [(Label, &[Line]); MENU_COUNT] = &MENUS;
        menus
            .iter()
            .flat_map(|(_, lines)| lines.iter())
            .flat_map(|line| match line.row {
                Row::Sub(lines) => lines.iter(),
                _ => std::slice::from_ref(line).iter(),
            })
    }

    /// The row of the bar that plays `action`, if one does.
    fn menu_line(action: crate::command::Action) -> Option<&'static Line> {
        let menus: &'static [(Label, &[Line]); MENU_COUNT] = &MENUS;
        menus
            .iter()
            .flat_map(|(_, lines)| lines.iter())
            .find(|line| line.row == Row::Act(action))
    }

    /// Each menu as the editor of the style lists it with the scene in front, in French: a rule
    /// is `—`, a heading starts with `#`, a row that hangs is indented under its parent, a
    /// greyed row ends with `(grey)`, a row the web editor has not ends with `(wanted gap)` (a
    /// wanted gap from it, said where it is written), and the keys follow in brackets, as the
    /// editor of the style writes them; those of a row that plays an action are its keys by default, place by place
    /// (removing has two: ⌫, the key every keyboard has, then ⌦; the box made has N, the editor's).
    const WEB: [&[&str]; MENU_COUNT] = [
        &[
            "À propos de Trillion3D",
            "—",
            "Raccourcis clavier",
            "—",
            "Quitter [Meta+KeyQ]",
        ],
        &[
            "Nouveau…",
            "Nouveau projet… (grey) [Alt+Meta+KeyN]",
            "Nouveau fichier",
            "  Scène (grey)",
            "  Interface (grey)",
            "  Carte de contrôles (grey)",
            "  Graphe d’animation (grey)",
            "  Séquence (grey)",
            "  Type de feuillage (grey)",
            "  Ciel (grey)",
            "  Image (grey)",
            "  Matière (grey)",
            "  Système de particules (grey)",
            "  Table de données (grey)",
            "  Couche HLOD (grey)",
            "  Avatar (grey)",
            "  Script (grey)",
            "—",
            "Ouvrir un projet… [Meta+KeyO]",
            "Ouvrir un fichier… [Shift+Meta+KeyO]",
            "Projets récents",
            "Ouvrir un dossier du disque… (grey)",
            "Documents récents",
            "Importer un projet (.zip)… (grey)",
            "—",
            "Enregistrer [Meta+KeyS]",
            "Enregistrer la scène sous… [Shift+Meta+KeyS]",
            "—",
            "Importer des fichiers… (grey) [Meta+KeyI]",
            "—",
            "Réglages [Meta+Comma]",
            "Fermer le projet",
        ],
        &[
            "Annuler [Meta+KeyZ]",
            "Rétablir [Shift+Meta+KeyZ]",
            "—",
            "Couper (grey) [Meta+KeyX]",
            "Copier (grey) [Meta+KeyC]",
            "Coller (grey) [Meta+KeyV]",
            "Dupliquer (grey) [Meta+KeyD]",
            "Grouper (grey) [Meta+KeyG]",
            "Dégrouper (grey) [Shift+Meta+KeyG]",
            "Séparer en morceaux (grey)",
            "Attacher au dernier choisi (grey) [Alt+KeyB]",
            "Poser au sol (grey) [End]",
            "Placer à la caméra (grey)",
            "Verrouiller le déplacement (grey)",
            "Supprimer [Backspace / Delete]",
            "—",
            "Tout sélectionner [Meta+KeyA]",
            "Sélectionner les enfants (grey) [Ctrl+Alt+KeyD]",
            "Sélectionner tous les descendants (grey) [Shift+Meta+KeyD]",
            "Sélectionner la même sorte (grey) [Shift+Meta+KeyA]",
            "Désélectionner [Escape]",
            "Rechercher dans le navigateur de contenu (grey) [Meta+KeyB]",
            "—",
            "Modules…",
        ],
        &[
            "# Formes",
            "Cube [KeyN]",
            "Sphère (grey)",
            "Cylindre (grey)",
            "Cône (grey)",
            "Tore (grey)",
            "Plan (grey)",
            "Capsule (grey)",
            "# Lumières",
            "Directionnelle (soleil) (grey)",
            "Ponctuelle (grey)",
            "Projecteur (grey)",
            "Rectangulaire (grey)",
            "Ambiante (grey)",
            "Ciel (hémisphère) (grey)",
            "# Jeu",
            "Départ du joueur (grey)",
            "Déclencheur (grey)",
            "Caméra (grey)",
            "Groupe (grey)",
            "# Effets visuels",
            "Effet de particules (grey)",
            "# Audio",
            "Son ambiant (grey)",
            "Volume audio (grey)",
            "# Cinématique",
            "Lecteur de séquence (grey)",
            "Rail de caméra (grey)",
            "Grue de caméra (grey)",
        ],
        &[
            "☐ Placer des acteurs",
            "☐ Détails",
            "☐ Génération",
            "☐ Organiseur",
            "☐ Qualité du rendu",
            "☐ Mode de jeu",
            "☐ Débogage du moteur",
            "☐ Navigateur de contenu",
            "☐ Bibliothèque",
            "☐ Journal de sortie",
            "☐ Problèmes",
            "☐ Historique d’annulation",
            "—",
            "Cadrer la sélection [KeyF]",
            "Point de vue",
            "  Vue de face",
            "  Vue de dos",
            "  Vue de droite",
            "  Vue de gauche",
            "  Vue de dessus",
            "  Vue de dessous",
            "☐ Marcher, pointeur capturé",
            "○ Suivre la sélection (grey) [Shift+KeyF]",
            "Piloter l’acteur (grey) [Shift+Meta+KeyP]",
            "○ Projection (grey) [KeyO]",
            "Isoler la sélection (grey) [Slash]",
            "Masquer la sélection [KeyH]",
            "Tout afficher (grey) [Alt+KeyH]",
            "Sélectionner [KeyV]",
            "Déplacer [KeyG]",
            "Pivoter [KeyR]",
            "Échelle [KeyS]",
            "○ Repère local (grey) [KeyL]",
            "☐ Magnétisme [KeyM]",
            "○ Son en temps réel (grey)",
            "○ Animations en temps réel (grey)",
            "Afficher",
            "  ○ Vue jeu (grey) [Shift+KeyG]",
            "  ○ Vue immersive (grey) [Ctrl+F11]",
            "  ☐ Agrandir la vue [Shift+Space]",
            "  ✓ Grille (grey)",
            "  ☐ Statistiques du moteur",
            "  ✓ Icônes (grey)",
            "  ✓ Volumes (grey)",
            "  ○ Boîtes englobantes (grey)",
            "  ✓ Brouillard (grey)",
            "  ✓ Post-traitement (grey)",
            "  ✓ Axes de la vue (grey)",
            "Placer un signet",
            "  Placer le signet 1 (grey) [Ctrl+Digit1]",
            "  Placer le signet 2 (grey) [Ctrl+Digit2]",
            "  Placer le signet 3 (grey) [Ctrl+Digit3]",
            "  Placer le signet 4 (grey) [Ctrl+Digit4]",
            "  Placer le signet 5 (grey) [Ctrl+Digit5]",
            "  Placer le signet 6 (grey) [Ctrl+Digit6]",
            "  Placer le signet 7 (grey) [Ctrl+Digit7]",
            "  Placer le signet 8 (grey) [Ctrl+Digit8]",
            "  Placer le signet 9 (grey) [Ctrl+Digit9]",
            "  Placer le signet 0 (grey) [Ctrl+Digit0]",
            "Aller au signet",
            "  Aller au signet 1 (grey) [Digit1]",
            "  Aller au signet 2 (grey) [Digit2]",
            "  Aller au signet 3 (grey) [Digit3]",
            "  Aller au signet 4 (grey) [Digit4]",
            "  Aller au signet 5 (grey) [Digit5]",
            "  Aller au signet 6 (grey) [Digit6]",
            "  Aller au signet 7 (grey) [Digit7]",
            "  Aller au signet 8 (grey) [Digit8]",
            "  Aller au signet 9 (grey) [Digit9]",
            "  Aller au signet 0 (grey) [Digit0]",
            "  Effacer les signets (grey)",
            "—",
            "Réinitialiser la disposition",
        ],
        &[
            "Jouer (grey) [Meta+Enter]",
            "Arrêter (grey)",
            "Vérifier les scripts (grey)",
            "—",
            "Connecter une IA (MCP)…",
            "Copier la liste des actions (grey)",
            // A wanted gap from the web editor, which has no such row (docs/specs/P2-fenetre-carte-graphique-et-affichage/011-affichage-a-l-ecran-et-latence/001-mires-sommaire-et-validation.md,
            // A1.2 A): the tools of debugging and the test scenes, as the editor
            // of reference ranks them under its menu of tools.
            "—",
            "Débogage (wanted gap)",
        ],
        &[
            "Exporter le jeu (HTML/JS)… (grey) [Shift+Meta+KeyE]",
            "Exporter le jeu dans un dossier… (grey)",
            "Exporter le projet (.zip) (grey)",
        ],
        &[
            "Apprendre Trillion3D (grey)",
            "Référence de l’API (grey)",
            "Exemples (grey)",
            "Bac à sable (grey)",
            "—",
            "Raccourcis clavier",
            "—",
            "Licences",
        ],
    ];

    /// The titles of the bar, in the order of the editor of the style.
    const TITLES: [&str; MENU_COUNT] = [
        "Trillion3D",
        "Fichier",
        "Édition",
        "Acteur",
        "Fenêtre",
        "Outils",
        "Construire",
        "Aide",
    ];

    /// The keys of `combination` as the editor of the style writes them (`Shift+Meta+KeyZ`).
    fn signature((key, mods): Combination) -> String {
        use t3dd_controls::widgets::Key;
        let mut out = String::new();
        for (held, word) in [
            (mods.shift, "Shift+"),
            (mods.alt, "Alt+"),
            (mods.command, "Meta+"),
        ] {
            if held {
                out.push_str(word);
            }
        }
        match key {
            Key::Letter(',') => out.push_str("Comma"),
            Key::Letter(digit) if digit.is_ascii_digit() => out.push_str(&format!("Digit{digit}")),
            Key::Letter(letter) => out.push_str(&format!("Key{}", letter.to_ascii_uppercase())),
            Key::Space => out.push_str("Space"),
            named => match command::named_key(named) {
                Some(name) => out.push_str(&format!("{name:?}")),
                None => panic!("{named:?} has no name on the keyboard"),
            },
        }
        out
    }

    /// The keys a row shows: those the table writes beside it, or, for a row that plays an action
    /// of the shortcuts of the session, its keys by default, place by place.
    fn shown_keys(line: &Line) -> String {
        match line.row {
            Row::Act(action) if command::plays(action) => command::defaults(action)
                .into_iter()
                .flatten()
                .map(signature)
                .collect::<Vec<_>>()
                .join(" / "),
            _ => line.keys.to_owned(),
        }
    }

    /// How the test writes `line`, `indent` before it.
    fn written(line: &Line, indent: &str, out: &mut Vec<String>) {
        let words = line.text(Language::French);
        let mut text = match line.row {
            Row::Separator => "—".to_owned(),
            Row::Heading => format!("# {words}"),
            Row::Inert => format!("{indent}{words} (grey)"),
            Row::Switch(true) => format!("{indent}✓ {words} (grey)"),
            Row::Switch(false) => format!("{indent}○ {words} (grey)"),
            Row::Debug => format!("{indent}{words} (wanted gap)"),
            Row::Measures => format!("{indent}☐ {words}"),
            _ if line
                .row
                .ticked(&Editor::new(crate::history::DEPTH))
                .is_some() =>
            {
                format!("{indent}☐ {words}")
            }
            _ => format!("{indent}{words}"),
        };
        let keys = shown_keys(line);
        if !keys.is_empty() {
            text.push_str(&format!(" [{keys}]"));
        }
        out.push(text);
        if let Row::Sub(lines) = line.row {
            for one in lines {
                written(one, "  ", out);
            }
        }
    }

    #[test]
    fn each_menu_lists_the_rows_of_the_editor_of_the_style() {
        for (menu, (title, lines)) in MENUS.iter().enumerate() {
            assert_eq!(title.text(Language::French), TITLES[menu]);
            let mut out = Vec::new();
            for line in *lines {
                written(line, "", &mut out);
            }
            assert_eq!(out, WEB[menu], "menu {}", TITLES[menu]);
        }
    }

    /// The press of the keys `signature` writes (`Shift+Meta+KeyZ`), as the window hears it: what
    /// the key types, its place on the keyboard, the keys held.
    fn press_of(
        signature: &str,
    ) -> (
        t3dd_platform::LogicalKey<'static>,
        Option<t3dd_platform::KeyPlace>,
        t3dd_platform::KeyModifiers,
    ) {
        use t3dd_platform::{KeyModifiers, KeyPlace, LogicalKey, NamedKey};
        const LETTERS: [KeyPlace; 26] = [
            KeyPlace::KeyA,
            KeyPlace::KeyB,
            KeyPlace::KeyC,
            KeyPlace::KeyD,
            KeyPlace::KeyE,
            KeyPlace::KeyF,
            KeyPlace::KeyG,
            KeyPlace::KeyH,
            KeyPlace::KeyI,
            KeyPlace::KeyJ,
            KeyPlace::KeyK,
            KeyPlace::KeyL,
            KeyPlace::KeyM,
            KeyPlace::KeyN,
            KeyPlace::KeyO,
            KeyPlace::KeyP,
            KeyPlace::KeyQ,
            KeyPlace::KeyR,
            KeyPlace::KeyS,
            KeyPlace::KeyT,
            KeyPlace::KeyU,
            KeyPlace::KeyV,
            KeyPlace::KeyW,
            KeyPlace::KeyX,
            KeyPlace::KeyY,
            KeyPlace::KeyZ,
        ];
        const DIGITS: [KeyPlace; 10] = [
            KeyPlace::Digit0,
            KeyPlace::Digit1,
            KeyPlace::Digit2,
            KeyPlace::Digit3,
            KeyPlace::Digit4,
            KeyPlace::Digit5,
            KeyPlace::Digit6,
            KeyPlace::Digit7,
            KeyPlace::Digit8,
            KeyPlace::Digit9,
        ];
        let mut parts = signature.split('+');
        let Some(key) = parts.next_back() else {
            panic!("no key in {signature}");
        };
        let mut held = KeyModifiers::NONE;
        for part in parts {
            let one = match part {
                "Shift" => KeyModifiers::SHIFT,
                "Meta" => KeyModifiers::SUPER,
                "Alt" => KeyModifiers::ALT,
                "Ctrl" => KeyModifiers::CONTROL,
                other => panic!("{other} held in {signature}"),
            };
            held = held.with(one, true);
        }
        let typed = |sign: char| {
            let sign = if held.holds(KeyModifiers::SHIFT) {
                sign.to_ascii_uppercase()
            } else {
                sign
            };
            LogicalKey::Sign(String::leak(sign.to_string()))
        };
        let named = |name, code| (LogicalKey::Named(name), Some(code), held);
        match key {
            "Escape" => named(NamedKey::Escape, KeyPlace::Escape),
            "Delete" => named(NamedKey::Delete, KeyPlace::Delete),
            "Backspace" => named(NamedKey::Backspace, KeyPlace::Backspace),
            "End" => named(NamedKey::End, KeyPlace::End),
            "Enter" => named(NamedKey::Enter, KeyPlace::Enter),
            "F11" => named(NamedKey::F11, KeyPlace::F11),
            "Space" => named(NamedKey::Space, KeyPlace::Space),
            "Comma" => (typed(','), Some(KeyPlace::Comma), held),
            "Slash" => (typed('/'), Some(KeyPlace::Slash), held),
            _ => {
                let (codes, sign, base) = match (key.strip_prefix("Key"), key.strip_prefix("Digit"))
                {
                    (Some(letter), _) => (&LETTERS[..], letter, b'A'),
                    (_, Some(digit)) => (&DIGITS[..], digit, b'0'),
                    _ => panic!("{key} is no key the test presses"),
                };
                let &[sign] = sign.as_bytes() else {
                    panic!("{key}");
                };
                let code = codes[usize::from(sign - base)];
                (
                    typed(char::from(sign).to_ascii_lowercase()),
                    Some(code),
                    held,
                )
            }
        }
    }

    /// Every key a row shows is the one that plays it: those of a row that plays an action, read
    /// from the shortcuts of the session (never written beside the row), play that action; those a
    /// row the engine cannot play yet keeps play nothing, and a shortcut of the session is never
    /// given them.
    #[test]
    fn every_key_a_row_shows_plays_that_row_and_those_a_row_keeps_play_nothing() {
        let shortcuts = Shortcuts::new();
        let mut checked = (0, 0);
        for one in every_line() {
            let words = one.text(Language::French);
            let played = match one.row {
                Row::Act(action) if command::plays(action) => Some(action),
                _ => None,
            };
            if played.is_some() {
                assert!(one.keys.is_empty(), "{words}: its keys written twice");
            }
            let keys = shown_keys(one);
            for signature in keys.split(" / ").filter(|keys| !keys.is_empty()) {
                let (key, place, held) = press_of(signature);
                let plays = shortcuts.action_of(&key, place, held);
                assert_eq!(plays, played, "{words}: {signature}");
                match played {
                    Some(_) => checked.0 += 1,
                    None => checked.1 += 1,
                }
                let Some(combination) = table_combination(signature) else {
                    continue;
                };
                let kept = kept_by_bar(combination).is_some();
                assert_eq!(kept, played.is_none(), "{words}: {signature} kept");
            }
        }
        assert!(checked.0 > 10 && checked.1 > 30, "{checked:?}");
    }

    #[test]
    fn every_key_the_bar_holds_is_read_by_the_system() {
        let mut held = 0;
        for one in every_line() {
            let played = matches!(one.row, Row::Act(action) if command::plays(action));
            if played {
                // The shortcuts of the session hold it, never the keys of the table.
                assert!(accelerator(one).is_none(), "{}", one.keys);
            } else if one.keys.split('+').any(|part| part == "Meta")
                && !FIELD_KEYS.contains(&one.keys)
            {
                assert!(accelerator(one).is_some(), "{}", one.keys);
                held += 1;
            } else {
                assert!(accelerator(one).is_none(), "{}", one.keys);
            }
        }
        assert!(held > 0);
    }

    /// A row whose action the shortcuts of the session play holds their first combination held
    /// with Command: the one captured, Shift and Option with it; none when it holds none with
    /// Command, the window then playing its keys.
    #[test]
    fn a_row_of_the_bar_holds_the_shortcut_the_session_gives_its_action() {
        use crate::command::Held;
        use t3dd_controls::widgets::{Key, Mods};
        let row = |action| menu_line(action).copied();
        let (Some(undo), Some(quit), Some(remove)) = (
            row(crate::command::Action::Undo),
            row(crate::command::Action::Quit),
            row(crate::command::Action::Remove),
        ) else {
            panic!("the rows of the undo, of quitting and of removing");
        };
        let mut shortcuts = Shortcuts::new();
        let character = |text: &str| muda::accelerator::Key::Character(text.into());
        let command_z = KeyAccelerator::new(Modifiers::META, character("z"));
        assert_eq!(held_accelerator(&undo, &shortcuts), Some(command_z));
        assert_eq!(
            held_accelerator(&quit, &shortcuts),
            Some(KeyAccelerator::new(Modifiers::META, character("q")))
        );
        assert_eq!(held_accelerator(&remove, &shortcuts), None, "no Command");
        let command = Mods::NONE.with_command(true);
        let shifted = (Key::Letter('u'), command.with_shift(true));
        assert!(shortcuts.set(crate::command::Action::Undo, 0, Held::Given(Some(shifted))));
        assert_eq!(
            held_accelerator(&undo, &shortcuts),
            Some(KeyAccelerator::new(
                Modifiers::META | Modifiers::SHIFT,
                character("u")
            ))
        );
        let alone = (Key::Letter('u'), Mods::NONE);
        assert!(shortcuts.set(crate::command::Action::Undo, 0, Held::Given(Some(alone))));
        assert_eq!(held_accelerator(&undo, &shortcuts), None, "the window's");
        let home = (Key::Home, command);
        assert!(shortcuts.set(crate::command::Action::Undo, 1, Held::Given(Some(home))));
        let named = KeyAccelerator::new(
            Modifiers::META,
            muda::accelerator::Key::Named(muda::accelerator::NamedKey::Home),
        );
        assert_eq!(held_accelerator(&undo, &shortcuts), Some(named));
    }

    /// While a capture of a shortcut waits, a row the session plays holds no key; once it ends, it
    /// holds its keys again, the keys given meanwhile included. A row is written only when what it
    /// shows changes.
    #[test]
    fn a_row_of_the_bar_holds_no_key_while_a_capture_waits() {
        let keys = Some('i');
        let mut shown = keys;
        assert_eq!(to_write(&mut shown, keys), None, "shown already");
        // While the capture waits, the row is to hold none.
        assert_eq!(to_write(&mut shown, None), Some(None), "it waits");
        assert_eq!(to_write(&mut shown, None), None);
        // Given another while the capture waits: shown once it ends.
        let given = Some('u');
        assert_eq!(to_write(&mut shown, given), Some(given), "it ended");
        assert_eq!(to_write(&mut shown, given), None);
        assert_eq!(to_write(&mut shown, None), Some(None), "emptied");
    }

    /// The rows the session does not play keep the keys the table writes beside them with
    /// Command, those of a field of text too; a row the session plays keeps none.
    #[test]
    fn a_combination_a_row_of_the_bar_keeps_names_that_row() {
        use t3dd_controls::widgets::{Key, Mods};
        let command = Mods::NONE.with_command(true);
        let kept = |key, mods| kept_by_bar((key, mods)).map(|line| line.text(Language::French));
        assert_eq!(
            kept(Key::Letter('i'), command).as_deref(),
            Some("Importer des fichiers…")
        );
        assert_eq!(kept(Key::Letter('c'), command).as_deref(), Some("Copier"));
        assert_eq!(
            kept(Key::Letter('s'), command.with_shift(true)).as_deref(),
            Some("Enregistrer la scène sous…")
        );
        assert_eq!(kept(Key::Enter, command).as_deref(), Some("Jouer"), "named");
        assert_eq!(kept(Key::Letter('z'), command), None, "the session's");
        assert_eq!(kept(Key::Letter('u'), command), None, "none holds it");
        assert_eq!(kept(Key::Letter('i'), Mods::NONE), None, "without Command");
    }

    /// A key a field of text edits with, or the keys of another row of the bar, given to a row the
    /// session plays, stay theirs: no combination stands on two rows; the bar holds the next
    /// combination of the row held with Command, or none.
    #[test]
    fn a_row_of_the_bar_never_holds_a_key_a_field_or_another_row_keeps() {
        use crate::command::{Action, Held};
        use t3dd_controls::widgets::{Key, Mods};
        let Some(remove) = menu_line(Action::Remove) else {
            panic!("the row of removing");
        };
        let command = Mods::NONE.with_command(true);
        let mut shortcuts = Shortcuts::new();
        // The keys a field of text edits with, and those of a row the session does not play
        // (Command I imports), which a file of an earlier version may give it.
        // Command A chooses all in the session, so no row keeps it, but a field still edits with it.
        for letter in ['x', 'c', 'v', 'a', 'i', 'd'] {
            let kept = (Key::Letter(letter), command);
            assert_eq!(kept_by_bar(kept).is_some(), letter != 'a', "{letter}");
            assert!(shortcuts.set(Action::Remove, 0, Held::Given(Some(kept))));
            assert_eq!(held_accelerator(remove, &shortcuts), None, "⌘{letter}");
        }
        let command_k = (Key::Letter('k'), command);
        assert_eq!(kept_by_bar(command_k), None);
        assert!(shortcuts.set(Action::Remove, 1, Held::Given(Some(command_k))));
        let character = muda::accelerator::Key::Character("k".into());
        assert_eq!(
            held_accelerator(remove, &shortcuts),
            Some(KeyAccelerator::new(Modifiers::META, character)),
            "the next held with Command"
        );
    }

    #[test]
    fn the_row_of_a_panel_in_a_window_of_its_own_says_so_and_no_other_does() {
        let mut editor = Editor::new(crate::history::DEPTH);
        let window = &MENUS[4].1;
        let row = |panel| {
            window
                .iter()
                .find(|line| line.row == Row::Panel(panel))
                .unwrap_or(&window[0])
        };
        let properties = row(crate::session::PanelId::Properties);
        assert_eq!(properties.text_now(Language::French, &editor), "Détails");
        assert!(!apart(properties, &editor));
        let frame = t3dd_math::Rect {
            left: 0.0,
            top: 0.0,
            width: 300.0,
            height: 400.0,
        };
        editor
            .kept_mut(crate::command::Writ::for_tests())
            .layout
            .detach(crate::session::PanelId::Properties, frame);
        assert!(apart(properties, &editor));
        assert_eq!(
            properties.text_now(Language::French, &editor),
            "Détails (fenêtre détachée)"
        );
        assert_eq!(
            properties.text_now(Language::English, &editor),
            "Details (Detached Window)"
        );
        // Ticked still: its icon stays on its rail; the others say nothing more.
        assert_eq!(properties.row.ticked(&editor), Some(true));
        let log = row(crate::session::PanelId::Log);
        assert_eq!(log.text_now(Language::French, &editor), "Journal de sortie");
        editor
            .kept_mut(crate::command::Writ::for_tests())
            .layout
            .attach(crate::session::PanelId::Properties);
        assert_eq!(properties.text_now(Language::French, &editor), "Détails");
    }

    #[test]
    fn a_row_clicked_names_its_row_again() {
        for row in [
            Row::Shortcuts,
            Row::Act(crate::command::Action::Undo),
            Row::Panel(crate::session::PanelId::History),
        ] {
            let named = event_of(row).and_then(|event| line_of(&event).map(|line| line.row));
            assert_eq!(named, Some(row));
        }
        // File › New file › the first kind.
        let hung = MenuEvent {
            id: muda::MenuId(id_of(1, 2, Some(0))),
        };
        assert_eq!(
            line_of(&hung).map(|line| line.words),
            Some(Label::SceneRoot)
        );
    }

    /// File › Recent projects lists the projects opened, the most recent first, by the names of
    /// their folders (two of the same name, by the folder each lies in too); a click on a row
    /// opens the folder it showed, even after another project was opened since; none says so.
    #[test]
    fn the_recent_projects_of_the_file_menu_name_their_folders_and_none_says_so() {
        let Some(at) = MENUS[1]
            .1
            .iter()
            .position(|line| line.row == Row::RecentProjects)
        else {
            panic!("File lists its recent projects");
        };
        let projects = ["/work/Castle".to_owned(), "/work/Forest".to_owned()];
        let rows = project_rows((1, at), &projects, Language::French);
        let words: Vec<&str> = rows.iter().map(|row| row.words.as_str()).collect();
        assert_eq!(words, ["Castle", "Forest"], "by the names of their folders");
        let event = |row: &RecentRow| MenuEvent {
            id: muda::MenuId(row.id.clone()),
        };
        // A third opened since the menu showed them: a click on « Forest » opens Forest.
        let kept_now = ["/work/Hut".to_owned(), "/work/Castle".to_owned()];
        assert_eq!(
            project_clicked(&projects, &event(&rows[1])),
            Some("/work/Forest")
        );
        assert_ne!(
            project_clicked(&kept_now, &event(&rows[1])),
            Some("/work/Forest"),
            "read in what is kept now, it would open another"
        );
        let none = project_rows((1, at), &[], Language::French);
        assert_eq!(none.len(), 1);
        assert_eq!(none[0].words, "Aucun projet récent");
        assert_eq!(project_clicked(&projects, &event(&none[0])), None);
        // Two of the same name: each says the folder it lies in.
        let twins = ["/work/Castle".to_owned(), "/old/Castle".to_owned()];
        let words: Vec<String> = project_rows((1, at), &twins, Language::French)
            .into_iter()
            .map(|row| row.words)
            .collect();
        assert_eq!(words, ["Castle — /work", "Castle — /old"]);
        // A row of File › Recent documents names no project.
        let Some(documents) = MENUS[1].1.iter().position(|line| line.row == Row::Recent) else {
            panic!("File lists its recent documents");
        };
        let document = MenuEvent {
            id: muda::MenuId(id_of(1, documents, Some(0))),
        };
        assert_eq!(project_clicked(&projects, &document), None);
    }

    /// File › Recent documents lists the documents opened last, the most recent first, each with
    /// the glyph and the tint of its kind, its row naming its document, which a click on it opens
    /// again; with none, one greyed row says so and opens nothing.
    #[test]
    fn the_recent_documents_of_the_file_menu_name_their_documents_and_none_says_so() {
        let Some(at) = MENUS[1].1.iter().position(|line| line.row == Row::Recent) else {
            panic!("File lists its recent documents");
        };
        let rows = recent_rows((1, at), &[1, 0], Language::French);
        let seen = rows
            .iter()
            .map(|row| (row.words.as_str(), row.kind))
            .collect::<Vec<_>>();
        assert_eq!(
            seen,
            [
                ("Stone", Some((Icon::Hexagon, theme::chart().tint_material))),
                ("Main", Some((Icon::Scene, theme::chart().tint_scene))),
            ]
        );
        let opened = |row: &RecentRow| {
            recent_of(&MenuEvent {
                id: muda::MenuId(row.id.clone()),
            })
        };
        assert_eq!(
            rows.iter().map(opened).collect::<Vec<_>>(),
            [Some(1), Some(0)]
        );
        let none = recent_rows((1, at), &[], Language::French);
        assert_eq!(none.len(), 1);
        assert_eq!(
            (none[0].words.as_str(), none[0].kind),
            ("Aucun document récent", None)
        );
        assert_eq!(opened(&none[0]), None);
        // A row of another menu names no document.
        let other = MenuEvent {
            id: muda::MenuId(id_of(1, 2, Some(1))),
        };
        assert_eq!(recent_of(&other), None);
    }

    /// The picture of a row of File › Recent documents: the glyph of its kind in its tint, at the
    /// middle of a clear square of the side the system's menus show, at the scale of the screen.
    #[test]
    fn the_picture_of_a_recent_document_is_the_glyph_of_its_kind_in_its_tint_on_clear() {
        let tint = theme::chart().tint_material;
        let (pixels, side) = picture_pixels((Icon::Hexagon, tint), 2.0);
        assert_eq!(i64::from(side), theme::px(theme::SYSTEM_MENU_PICTURE, 2.0));
        assert_eq!(pixels.len(), (side * side * 4) as usize);
        let [blue, green, red, _] = tint;
        let pixel = |x: u32, y: u32| {
            let at = ((y * side + x) * 4) as usize;
            [pixels[at], pixels[at + 1], pixels[at + 2], pixels[at + 3]]
        };
        assert_eq!(pixel(0, 0)[3], 0, "clear around the glyph");
        assert_eq!(pixel(side - 1, side - 1)[3], 0);
        let inked =
            (0..side).any(|y| (0..side).any(|x| pixel(x, y) == [red, green, blue, u8::MAX]));
        assert!(inked, "the glyph in its tint, red first");
    }

    /// A row that plays an action is greyed while it has nothing to do (nothing to undo or redo,
    /// nothing chosen, the scene not in front) and active again once it has, written only when
    /// that changes; Window › Frame and Hide the selection play their commands with something
    /// chosen; a row of a panel is always active.
    #[test]
    fn a_row_that_plays_is_greyed_while_its_action_has_nothing_to_do() {
        use crate::command::Action;
        let row = |action| {
            menu_line(action)
                .copied()
                .unwrap_or_else(|| panic!("a row plays {action:?}"))
        };
        let (undo, frame, hide) = (
            row(Action::Undo),
            row(Action::FrameChosen),
            row(Action::HideChosen),
        );
        let mut editor = Editor::new(crate::history::DEPTH);
        let mut shown = has_work(&undo, &editor);
        assert!(!shown, "nothing to undo");
        for _ in 0..10 {
            assert_eq!(to_write(&mut shown, has_work(&undo, &editor)), None);
        }
        let entity = t3dd_ecs::EntityHandle::DANGLING;
        editor
            .history
            .record(crate::history::Edit::Shown(entity, false));
        assert_eq!(to_write(&mut shown, has_work(&undo, &editor)), Some(true));
        editor.history.set_in_front(false);
        assert_eq!(to_write(&mut shown, has_work(&undo, &editor)), Some(false));
        editor.history.set_in_front(true);
        assert!(
            !has_work(&frame, &editor) && !has_work(&hide, &editor),
            "none chosen"
        );
        editor
            .kept_mut(crate::command::Writ::for_tests())
            .selection
            .choose(entity);
        assert!(has_work(&frame, &editor) && has_work(&hide, &editor));
        let panel = Line {
            row: Row::Panel(crate::session::PanelId::Log),
            ..undo
        };
        editor.history.set_in_front(false);
        assert!(has_work(&panel, &editor));
    }

    /// A row that ticks is written only when the editor stands otherwise than it shows, never at
    /// each image of a drag; once clicked (the system ticks it by itself), it is written again.
    #[test]
    fn a_row_that_ticks_is_written_only_when_the_editor_stands_otherwise() {
        let mut shown = Shown {
            tick: Some(true),
            apart: false,
        };
        for _ in 0..10 {
            assert_eq!(shown.tick_to_write(true), None, "shown already");
        }
        assert_eq!(shown.tick_to_write(false), Some(false));
        assert_eq!(shown.tick_to_write(false), None);
        // Clicked: the tick the system set is not known; written as the editor stands. Another
        // row clicked leaves it known.
        let panel = Row::Panel(crate::session::PanelId::History);
        let other = Row::Panel(crate::session::PanelId::Log);
        let Some(clicked) = event_of(panel).and_then(|event| line_of(&event)) else {
            panic!("the row of the panel is in the menus");
        };
        forget_clicked(std::iter::once((other, &mut shown)), clicked.row);
        assert_eq!(shown.tick_to_write(false), None, "another row clicked");
        forget_clicked(std::iter::once((panel, &mut shown)), clicked.row);
        assert_eq!(shown.tick_to_write(false), Some(false), "its row clicked");
    }
}
