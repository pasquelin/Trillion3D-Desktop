//! What the window of the projects holds: the way to the other windows, the projects opened before,
//! those to make and to open, the project of example. It shows when no project is open, and when it is
//! asked; the frame of every window lays it out and gives it its events ([`super::View`]).
//!
//! What it asks is played by commands alone ([`ProjectAsk`]). Whether a folder is still there is read
//! off the loop.

use std::sync::mpsc::Receiver;

use t3dd_controls::canvas::Canvas;
use t3dd_controls::icons::Icon;
use t3dd_controls::text::Text;
use t3dd_controls::widgets::{
    Answer, Button, ButtonKind, ButtonState, Cells, Column, Cursor, EmptyState, Entries, Event,
    FieldFace, FieldKind, FootButton, FootRole, Intent, Key, Level, Look, Menu, MenuEntry,
    MenuItem, NavList, StopId, StopRole, Table, TableIntent, TextField, WindowFrame, WindowPlaces,
    WindowStop, draw_field_name, holds,
};

use super::{Asked, FIELD, FIELD_BYTES, KINDS, field_takes};
use crate::app::Wake;
use crate::command::Action;
use crate::desk::WakeSender;
use crate::labels::{self, Label, Language};
use crate::sample_data::PageId;
use crate::session::WindowKind;
use crate::theme;
use crate::ui::Rect;

/// Fixed (structure): the state is the first column a narrow window drops.
const STATE_DROPS: u8 = 2;

/// Fixed (structure): the group of the buttons of the page, each by its place in [`BUTTONS`].
const BUTTON_GROUP: usize = 6;
/// Fixed (structure): the list of the projects.
pub(super) const LIST: StopId = StopId::new(7, 0);

/// Fixed (structure): the buttons of the page: three beside the search, two for the example.
const BUTTON_COUNT: usize = 5;
/// Fixed (structure): the place of the button that makes a project.
pub(super) const NEW: usize = 0;
/// Fixed (structure): the place of the button that opens a folder.
const BROWSE: usize = 1;
/// Fixed (structure): the place of the button that clones a repository.
const CLONE: usize = 2;
/// Fixed (structure): the place of the button that opens the project of example.
const EXAMPLE: usize = 3;
/// Fixed (structure): the place of the button that hides it.
const HIDE_EXAMPLE: usize = 4;
/// Fixed (structure): the words, the kind and the glyph of each button of the page.
const BUTTONS: [(Label, ButtonKind, Option<Icon>); BUTTON_COUNT] = [
    (
        Label::ProjectCreate,
        ButtonKind::Project,
        Some(Icon::FolderPlus),
    ),
    (
        Label::ProjectOpen,
        ButtonKind::Neutral,
        Some(Icon::FolderOpen),
    ),
    (Label::ProjectClone, ButtonKind::Neutral, None),
    (
        Label::ProjectExample,
        ButtonKind::Neutral,
        Some(Icon::Folder),
    ),
    (Label::ProjectExampleHide, ButtonKind::Neutral, None),
];

/// Fixed (structure): the lines of the column: the projects, then the ways to the other windows.
const WAYS: usize = 5;
/// Fixed (structure): the line of the column of what the engine does not have yet.
const LEARN: usize = 3;
/// Fixed (structure): the glyph and the words of each line of the column, and the command it plays.
const COLUMN: [(Icon, Label, Option<Action>); WAYS] = [
    (Icon::FolderStack, Label::ProjectsTitle, None),
    (
        Icon::Picture,
        Label::ProjectsCustomize,
        Some(Action::SettingsPage(PageId::Appearance)),
    ),
    (
        Icon::Cube,
        Label::ModulesTitle,
        Some(Action::Window(WindowKind::Modules, true)),
    ),
    (Icon::Bulb, Label::MenuLearn, None),
    (
        Icon::Settings,
        Label::SetTitle,
        Some(Action::Settings(true)),
    ),
];

/// Fixed (structure): the columns of the list: the name, the folder, what is wrong with it.
const COLUMNS: usize = 3;

/// Fixed (format): the name of the work that looks whether the folders of the projects are there.
const FOLDERS_LOOKER: &str = "projects-looker";

/// Fixed (structure): the buttons of the foot.
const FOOT_COUNT: usize = 4;
/// The lines of the menu of a project.
pub(crate) type MenuLines = [MenuEntry<'static>; FOOT_COUNT];
/// Fixed (structure): the buttons of the foot: what each does to the project chosen. The menu of a
/// project has the same, the last one first.
const FOOT: [(FootRole, Label, ButtonKind); FOOT_COUNT] = [
    (FootRole::Aside, Label::ProjectForget, ButtonKind::Neutral),
    (FootRole::Cancel, Label::ProjectReveal, ButtonKind::Neutral),
    (
        FootRole::Apply,
        Label::ProjectOpenWindow,
        ButtonKind::Neutral,
    ),
    (FootRole::Act, Label::ProjectOpenChosen, ButtonKind::Primary),
];

/// What the window of the projects asks, of the project of a folder or of none.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) enum ProjectAsk {
    /// Show the page that makes one.
    New,
    /// Make the project of this name in this folder, then open it.
    Create { name: String, folder: String },
    /// Choose the folder a new project goes in.
    Place,
    /// Opens it, as the person set it when another is open.
    Open(String),
    /// Opens it in a window of its own.
    OpenInWindow(String),
    /// Shows its folder in the program of the files of the system.
    Reveal(String),
    /// Takes it off the list: no file goes.
    Forget(String),
    /// Asks the box of the system for a folder.
    Browse,
    /// Hides the project of example.
    HideExample,
}

/// A project of the list.
#[derive(Debug, Clone, PartialEq, Eq)]
struct Line {
    name: String,
    folder: String,
    gone: bool,
}

/// The lines shown, as the table reads them.
struct Lines<'a> {
    lines: &'a [Line],
    shown: &'a [usize],
    gone: &'static str,
}

impl Lines<'_> {
    fn line(&self, row: usize) -> Option<&Line> {
        self.lines.get(*self.shown.get(row)?)
    }
}

impl Cells for Lines<'_> {
    fn rows(&self) -> usize {
        self.shown.len()
    }

    fn cell(&self, row: usize, column: usize) -> &str {
        let Some(line) = self.line(row) else {
            return "";
        };
        match column {
            0 => &line.name,
            1 => &line.folder,
            _ if line.gone => self.gone,
            _ => "",
        }
    }

    fn glyph(&self, _row: usize) -> Option<Icon> {
        Some(Icon::Folder)
    }

    fn greyed(&self, row: usize) -> bool {
        self.line(row).is_some_and(|line| line.gone)
    }
}

/// Where the parts of the page lie in its content.
#[derive(Debug, Clone, Copy, Default)]
pub(super) struct Parts {
    pub(super) search: Rect,
    pub(super) list: Rect,
    pub(super) buttons: [Rect; BUTTON_COUNT],
}

/// What a pointer moved may change of what the page shows.
#[derive(Debug, Clone, Copy, PartialEq)]
pub(super) struct Face {
    nav: (NavList, usize),
    search: FieldFace,
    table: Table,
    buttons: [ButtonState; BUTTON_COUNT],
}

/// What the window shows of the projects.
#[derive(Debug, Default, Clone, PartialEq, Eq)]
pub(crate) struct ProjectsShown {
    /// The folders of the projects opened before, the most recent first.
    pub(crate) folders: Vec<String>,
    /// Whether the project of example is offered.
    pub(crate) example: bool,
    /// Whether no project is open: Escape then leaves the window open.
    pub(crate) alone: bool,
}

/// The page and the state of its controls.
#[derive(Debug)]
pub(super) struct ProjectsPage {
    nav: NavList,
    /// The line of the column the keys are on: Enter goes where it leads.
    way: usize,
    pub(super) search: TextField,
    table: Table,
    /// The menu of the project chosen, open at a right click on its line.
    menu: Menu,
    buttons: [ButtonState; BUTTON_COUNT],
    lines: Vec<Line>,
    /// The lines the search finds, by their places in `lines`.
    shown: Vec<usize>,
    /// What it followed last.
    followed: ProjectsShown,
    /// The program and its version, at the head of the column.
    version: String,
    /// What wakes the loop once the folders are looked at; none where no loop runs.
    wake: Option<WakeSender>,
    /// The look under way at the folders of the list, and which.
    looking: Option<(Receiver<Vec<bool>>, Vec<String>)>,
}

impl ProjectsPage {
    /// Fixed (structure): the parts an event of the pointer may touch.
    pub(super) const PARTS: &[StopId] = &[KINDS, FIELD, StopId::new(BUTTON_GROUP, 0), LIST];

    /// The page as it opens, no project known yet, the loop woken by `wake`.
    pub(super) fn open(version: String, wake: Option<WakeSender>) -> Self {
        let mut buttons = [ButtonState::default(); BUTTON_COUNT];
        // The engine clones no repository yet.
        buttons[CLONE].set_disabled(true);
        Self {
            nav: NavList::default().with_greyed(LEARN),
            way: 0,
            search: TextField::new(FieldKind::Search, "", FIELD_BYTES),
            table: Table::default(),
            menu: Menu::default(),
            buttons,
            lines: Vec::new(),
            shown: Vec::new(),
            followed: ProjectsShown::default(),
            version,
            wake,
            looking: None,
        }
    }

    pub(super) fn face(&self) -> Face {
        Face {
            nav: (self.nav, self.way),
            search: self.search.face(),
            table: self.table,
            buttons: self.buttons,
        }
    }

    pub(super) fn set_version(&mut self, version: String) {
        self.version = version;
    }

    /// Whether the project of example is offered: its line takes room.
    pub(super) fn offers_example(&self) -> bool {
        self.followed.example
    }

    /// Whether no project is open.
    pub(super) fn alone(&self) -> bool {
        self.followed.alone
    }

    /// Empties the search: whether it held words.
    pub(super) fn empties_search(&mut self) -> bool {
        let held = !self.search.text().is_empty();
        if held {
            let chosen = self.chosen().map(|line| line.folder.clone());
            self.search.set("");
            self.find(chosen.as_deref());
        }
        held
    }

    pub(super) fn lingers(&self) -> bool {
        self.nav.lingers() || self.table.lingers()
    }

    /// Shows `shown`: whether it changed. The folders of a list that changed are looked at again.
    pub(super) fn follow(&mut self, shown: &ProjectsShown) -> bool {
        if self.followed == *shown {
            return false;
        }
        let listed = self.followed.folders != shown.folders;
        self.followed.clone_from(shown);
        if listed {
            let chosen = self.chosen().map(|line| line.folder.clone());
            let gone = |folder: &String| {
                let known = self.lines.iter().find(|line| line.folder == *folder);
                known.is_some_and(|line| line.gone)
            };
            self.lines = shown
                .folders
                .iter()
                .map(|folder| Line {
                    name: crate::command::commands::project_name(folder),
                    folder: folder.clone(),
                    gone: gone(folder),
                })
                .collect();
            self.find(chosen.as_deref());
            self.look_at_folders();
        }
        true
    }

    /// Looks off the loop whether the folders of the list are there. One look at a time: a list that
    /// changed meanwhile is looked at once the look under way ended.
    fn look_at_folders(&mut self) {
        if self.looking.is_some() || self.lines.is_empty() {
            return;
        }
        let folders: Vec<String> = self.lines.iter().map(|line| line.folder.clone()).collect();
        let (read, wake) = (folders.clone(), self.wake.clone());
        let wake = move || {
            if let Some(wake) = &wake {
                wake.send(Wake::FoldersRead);
            }
        };
        let look = move || {
            let gone = |folder: &String| !std::path::Path::new(folder).is_dir();
            read.iter().map(gone).collect()
        };
        match crate::answering::start(FOLDERS_LOOKER, wake, look) {
            Ok(answered) => self.looking = Some((answered, folders)),
            Err(error) => {
                t3dd_base::say_error!("t3dd-editor: the folders of the projects: {error}");
            }
        }
    }

    /// Takes the look under way at the folders, if it ended: whether what is shown changed.
    pub(super) fn take_look(&mut self) -> bool {
        let Some((gone, folders)) = crate::answering::taken(&mut self.looking) else {
            return false;
        };
        let Ok(gone) = gone else {
            return false;
        };
        let mut changed = false;
        for (folder, gone) in folders.iter().zip(gone) {
            for line in self.lines.iter_mut().filter(|line| line.folder == *folder) {
                changed |= line.gone != gone;
                line.gone = gone;
            }
        }
        let listed = self.lines.iter().map(|line| &line.folder);
        if !listed.eq(folders.iter()) {
            self.look_at_folders();
        }
        changed
    }

    /// The folders of the list that are gone.
    pub(super) fn gone(&self) -> impl Iterator<Item = &str> {
        let gone = self.lines.iter().filter(|line| line.gone);
        gone.map(|line| line.folder.as_str())
    }

    /// Lists the projects whose name or folder holds the words searched, the one of the folder
    /// `chosen` still chosen when it is among them, else the first.
    fn find(&mut self, chosen: Option<&str>) {
        // The project its menu is of may be another line, or none.
        self.close_menu();
        let searched = self.search.text();
        self.shown.clear();
        self.shown
            .extend(self.lines.iter().enumerate().filter_map(|(place, line)| {
                (holds(&line.name, searched) || holds(&line.folder, searched)).then_some(place)
            }));
        let place = |folder: &str| {
            let mut shown = self.shown.iter();
            shown.position(|place| self.lines[*place].folder == folder)
        };
        let first = (!self.shown.is_empty()).then_some(0);
        self.table.chosen = chosen.and_then(place).or(first);
    }

    /// The line chosen.
    fn chosen(&self) -> Option<&Line> {
        self.lines.get(*self.shown.get(self.table.chosen?)?)
    }

    /// Why what the button `role` of the foot does cannot be done to the project chosen: of one whose
    /// folder is gone, nothing but to take it off the list.
    fn why_waits(&self, role: FootRole) -> Option<Label> {
        match self.chosen() {
            None => Some(Label::ProjectChooseFirst),
            Some(line) if line.gone && role != FootRole::Aside => Some(Label::ProjectGone),
            Some(_) => None,
        }
    }

    /// Greys the buttons of the foot that have nothing to act on.
    pub(super) fn follow_foot(&self, frame: &mut WindowFrame) {
        for role in FootRole::ALL {
            frame.set_waiting(role, self.why_waits(role).is_some());
        }
    }

    /// The menu of the project chosen and its lines in `language`, while it is open: what the
    /// buttons of the foot do, a line that waits saying why.
    pub(super) fn menu(&self, language: Language) -> Option<(&Menu, MenuLines)> {
        self.menu
            .is_open()
            .then(|| (&self.menu, self.menu_lines(language)))
    }

    fn menu_lines(&self, language: Language) -> MenuLines {
        let mut buttons = FOOT.iter().rev();
        std::array::from_fn(|_| {
            let Some((role, label, _)) = buttons.next() else {
                return MenuEntry::Separator;
            };
            let why = self.why_waits(*role);
            MenuEntry::Item(MenuItem {
                disabled: why.is_some(),
                tip: why.map_or("", |why| why.text(language)),
                ..MenuItem::new(label.text(language))
            })
        })
    }

    pub(super) fn close_menu(&mut self) {
        let _ = self.menu.close();
    }

    /// Gives the menu open `event`, of its own surface when that one is given with its size, else of
    /// the window: what the line chosen asks.
    pub(super) fn play_menu(
        &mut self,
        event: Event<'_>,
        surface: Option<(&Look, (i64, i64))>,
        language: Language,
    ) -> Option<Asked> {
        let lines = self.menu_lines(language);
        let lines = Entries(&lines);
        let intent = match surface {
            Some((look, size)) => {
                let at = (Level::List, event);
                self.menu.event_surface(at, look, &lines, size)
            }
            None => self.menu.event_opener(event, &lines),
        };
        let Intent::Chosen(line) = intent else {
            return None;
        };
        let (role, ..) = FOOT.iter().rev().nth(line)?;
        self.foot_asks(*role)
    }

    /// The buttons of the foot, in `language`: each acts on the project chosen.
    pub(super) fn foot(language: Language) -> [FootButton<'static>; FOOT_COUNT] {
        FOOT.map(|(role, label, kind)| FootButton {
            role,
            words: label.text(language),
            glyph: None,
            kind,
        })
    }

    /// Where its parts lie in `content`, in `language`.
    pub(super) fn parts(
        &self,
        (text, look): (&Text, &Look),
        content: Rect,
        language: Language,
    ) -> Parts {
        let mut parts = Parts::default();
        let width = |button: usize| {
            let (label, kind, glyph) = BUTTONS[button];
            Button::width_with(text, look, (label.text(language), kind, glyph))
        };
        let (line, under) = content.split_top(look.control);
        let mut end = line.right();
        for button in [CLONE, BROWSE, NEW] {
            let rect = Rect::new(end - width(button), line.y, width(button), line.h);
            parts.buttons[button] = rect;
            end = rect.x - look.gap;
        }
        parts.search = Rect::new(line.x, line.y, (end - line.x).max(0), line.h);
        let mut list = under.split_top(look.gap).1;
        if self.offers_example() {
            let y = content.bottom() - look.control;
            let example = Rect::new(content.x, y, width(EXAMPLE), look.control);
            parts.buttons[EXAMPLE] = example;
            parts.buttons[HIDE_EXAMPLE] = Rect::new(
                example.right() + look.gap,
                y,
                width(HIDE_EXAMPLE),
                look.control,
            );
            list.h = (y - look.gap - list.y).max(0);
        }
        parts.list = list;
        parts
    }

    /// The columns of the list.
    fn columns(look: &Look, language: Language) -> [Column<'static>; COLUMNS] {
        let [folder, state] = theme::chart().project_columns;
        let column = |title: &'static str, points: f64, drops| Column {
            title,
            width: theme::px(points, look.scale),
            drops,
            numeric: false,
        };
        [
            column(Label::ColumnName.text(language), 0.0, 0),
            column(Label::ColumnFolder.text(language), folder, 1),
            column("", state, STATE_DROPS),
        ]
    }

    /// The lines of the column in `language`.
    fn ways(language: Language) -> [Answer<'static>; WAYS] {
        COLUMN.map(|(icon, label, _)| (Some(icon), label.text(language)))
    }

    /// Adds its parts to `add`, in the order Tab walks them.
    pub(super) fn stops(
        &self,
        places: &WindowPlaces,
        parts: &Parts,
        mut add: impl FnMut(WindowStop),
    ) {
        let stop = |id, role, rect, enabled| WindowStop {
            id,
            role,
            rect,
            enabled,
            scrolls: false,
        };
        add(stop(KINDS, StopRole::List, places.list, true));
        add(stop(FIELD, StopRole::Field, parts.search, true));
        for (place, (state, rect)) in self.buttons.iter().zip(parts.buttons).enumerate() {
            if place == EXAMPLE {
                add(stop(LIST, StopRole::List, parts.list, true));
            }
            if rect.w > 0 {
                let id = StopId::new(BUTTON_GROUP, place);
                add(stop(id, StopRole::Button, rect, !state.disabled()));
            }
        }
    }

    /// Plays `event` on the part `id` (any button for the buttons): what it asks.
    pub(super) fn play_at(
        &mut self,
        (id, event): (StopId, Event<'_>),
        (text, look): (&Text, &Look),
        (places, parts): (&WindowPlaces, &Parts),
        language: Language,
    ) -> Option<Asked> {
        if id == KINDS {
            let ways = Self::ways(language);
            let list = (&ways[..], self.way);
            let chosen = self.nav.event(event, look, places.list, list);
            let way = match (chosen, event) {
                // The arrows walk the lines, Enter goes.
                (Intent::Chosen(way), Event::Key(..)) => {
                    self.way = way;
                    return None;
                }
                (Intent::Chosen(way), _) => way,
                (_, Event::Key(Key::Enter, _)) => self.way,
                _ => return None,
            };
            self.way = 0;
            return COLUMN.get(way)?.2.map(Asked::Call);
        }
        if id == FIELD {
            if field_takes(event)
                && self.search.event(event, parts.search, look, text) == Intent::Edited
            {
                let chosen = self.chosen().map(|line| line.folder.clone());
                self.find(chosen.as_deref());
            }
            return None;
        }
        if id == LIST {
            if let Event::Secondary(point, _) = event {
                let count = self.shown.len();
                if let Some(row) = self.table.row_at(look, parts.list, count, point) {
                    self.table.chosen = Some(row);
                    self.menu
                        .open_at((point.0.round() as i64, point.1.round() as i64));
                }
                return None;
            }
            let columns = Self::columns(look, language);
            let lines = Lines {
                lines: &self.lines,
                shown: &self.shown,
                gone: "",
            };
            let asked = self
                .table
                .event(event, look, parts.list, (&columns, &lines));
            return match asked {
                TableIntent::Open(_) => self.foot_asks(FootRole::Act),
                TableIntent::Sort(_) | TableIntent::Choose(_) | TableIntent::None => None,
            };
        }
        let mut pressed = None;
        for (place, (state, rect)) in self.buttons.iter_mut().zip(parts.buttons).enumerate() {
            if rect.w > 0 && state.event(event, rect) == Intent::Pressed {
                pressed = Some(place);
            }
        }
        Some(match pressed? {
            NEW => Asked::Project(ProjectAsk::New),
            BROWSE => Asked::Project(ProjectAsk::Browse),
            EXAMPLE => {
                let folder = crate::args::SAMPLE_PROJECT.to_owned();
                Asked::Project(ProjectAsk::Open(folder))
            }
            HIDE_EXAMPLE => Asked::Project(ProjectAsk::HideExample),
            _ => return None,
        })
    }

    /// What the button `role` of the foot asks of the project chosen, when it can be done.
    pub(super) fn foot_asks(&self, role: FootRole) -> Option<Asked> {
        if self.why_waits(role).is_some() {
            return None;
        }
        let folder = self.chosen()?.folder.clone();
        Some(Asked::Project(match role {
            FootRole::Act => ProjectAsk::Open(folder),
            FootRole::Apply => ProjectAsk::OpenInWindow(folder),
            FootRole::Cancel => ProjectAsk::Reveal(folder),
            FootRole::Aside => ProjectAsk::Forget(folder),
        }))
    }

    /// Why the greyed part at `point` waits, and where it lies.
    pub(super) fn why_greyed(
        &self,
        look: &Look,
        (places, parts): (&WindowPlaces, &Parts),
        point: (f32, f32),
    ) -> Option<(Rect, Label)> {
        if let Some(role) = WindowFrame::foot_at(places, point) {
            return Some((places.button(role), self.why_waits(role)?));
        }
        let learn = self.nav.line_rect(look, places.list, (WAYS, LEARN));
        let waits = [learn, parts.buttons[CLONE]]
            .into_iter()
            .find(|rect| rect.contains(point));
        waits.map(|rect| (rect, Label::NotYet))
    }

    /// What the pointer looks like over `point`.
    pub(super) fn cursor_at(
        &self,
        look: &Look,
        (places, parts): (&WindowPlaces, &Parts),
        point: (f32, f32),
    ) -> Cursor {
        if places.list.contains(point) {
            return self.nav.cursor_at(look, places.list, WAYS, point);
        }
        if parts.search.contains(point) {
            return self.search.cursor();
        }
        if parts.list.contains(point) {
            return self.table.cursor();
        }
        let mut buttons = self.buttons.iter().zip(parts.buttons);
        let over = buttons.find(|(_, rect)| rect.contains(point));
        over.map_or(Cursor::Default, |(state, _)| state.cursor())
    }

    /// Draws the page into `canvas`.
    pub(super) fn draw(
        &mut self,
        canvas: &mut Canvas,
        (text, look): (&Text, &Look),
        (places, parts): (&WindowPlaces, &Parts),
        language: Language,
    ) {
        let top = places.top;
        let height = text.line_height(look.form_style);
        let at = (top.x, top.centred_y(height));
        draw_field_name(canvas, (text, look), (at, top.w), &self.version);
        let ways = Self::ways(language);
        self.nav.draw_tinted(
            canvas,
            (text, look),
            places.list,
            (&ways, self.way),
            (&[], &[]),
        );
        let words = Label::ProjectsSearch.text(language);
        self.search.draw(canvas, text, look, parts.search, words);
        if self.shown.is_empty() {
            let words = Label::ProjectsNone.text(language);
            let empty = (Icon::FolderSearch, words, None);
            EmptyState::draw(canvas, text, look, parts.list, empty);
        } else {
            let columns = Self::columns(look, language);
            let lines = Lines {
                lines: &self.lines,
                shown: &self.shown,
                gone: Label::ProjectGone.text(language),
            };
            self.table
                .draw(canvas, text, look, parts.list, (&columns, &lines));
        }
        for ((state, rect), button) in self.buttons.iter().zip(parts.buttons).zip(BUTTONS) {
            if rect.w > 0 {
                let (label, kind, glyph) = button;
                let words = (label.text(language), kind, glyph);
                Button::draw_with(canvas, (text, look), rect, words, state);
            }
        }
    }

    /// Chooses in the list `id` the line that says `words`: the folder or the name of a project; a line
    /// of the column, where Enter goes.
    pub(super) fn choose(&mut self, id: StopId, words: &str, language: Language) -> bool {
        if id == KINDS {
            let ways = Self::ways(language);
            let found = ways.iter().position(|(_, way)| *way == words);
            self.way = found.unwrap_or(self.way);
            return found.is_some();
        }
        if id != LIST {
            return false;
        }
        let says = |place: &usize| {
            let line = &self.lines[*place];
            line.folder == words || line.name == words
        };
        let found = self.shown.iter().position(says);
        self.close_menu();
        self.table.chosen = found.or(self.table.chosen);
        found.is_some()
    }

    /// The words of the lines of the list `id`, given to `add`.
    pub(super) fn choices(&self, id: StopId, language: Language, mut add: impl FnMut(&str)) {
        if id == KINDS {
            for (_, way) in Self::ways(language) {
                add(way);
            }
        } else if id == LIST {
            for place in &self.shown {
                add(&self.lines[*place].folder);
            }
        }
    }

    /// The name of the part `id` and what it holds, in words.
    pub(super) fn part_words(&self, id: StopId, language: Language) -> (&str, &str) {
        if id.group == BUTTON_GROUP {
            let words = BUTTONS.get(id.item).map(|(label, ..)| label.text(language));
            return (words.unwrap_or_default(), "");
        }
        if id.group == StopId::FOOT {
            let role = FootRole::ALL.get(id.item);
            let button = FOOT.iter().find(|(known, ..)| Some(known) == role);
            return (button.map_or("", |(_, label, _)| label.text(language)), "");
        }
        match id {
            FIELD => (Label::ProjectsSearch.text(language), self.search.text()),
            LIST => {
                let folder = self.chosen().map_or("", |line| line.folder.as_str());
                (Label::ProjectsTitle.text(language), folder)
            }
            _ => (labels::PROGRAM_NAME, COLUMN[self.way].1.text(language)),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::test_kit::until;
    use t3dd_controls::widgets::Mods;

    /// The page showing the projects of `folders`, the project of example offered.
    fn page(folders: &[&str]) -> ProjectsPage {
        let mut page = ProjectsPage::open(String::new(), None);
        let folders = folders.iter().map(|folder| (*folder).to_owned()).collect();
        assert!(page.follow(&ProjectsShown {
            folders,
            example: true,
            alone: true,
        }));
        page
    }

    /// The foot of `page`: whether each button is greyed, in the order of [`FootRole::ALL`].
    fn greyed(page: &ProjectsPage) -> [bool; FOOT_COUNT] {
        let mut frame = WindowFrame::WINDOW;
        page.follow_foot(&mut frame);
        FootRole::ALL.map(|role| frame.button(role).disabled())
    }

    /// A folder no longer there stays in the list, greyed: nothing but taking it off is offered.
    /// Faults posed: the line that goes by itself; a project opened from a folder that is not there.
    #[test]
    fn a_project_whose_folder_is_gone_stays_greyed_and_can_only_leave_the_list() {
        let there = env!("CARGO_MANIFEST_DIR");
        let gone = "/no/such/folder/of/a/project";
        let mut page = page(&[there, gone]);
        assert!(until(|| page.take_look()), "the folders are looked at");
        assert_eq!(page.gone().collect::<Vec<_>>(), [gone]);
        assert_eq!(page.shown.len(), 2, "both shown");
        assert_eq!(greyed(&page), [false; FOOT_COUNT], "the first is there");
        assert!(page.choose(LIST, gone, Language::English));
        assert_eq!(greyed(&page), [false, true, true, true]);
        assert_eq!(page.foot_asks(FootRole::Act), None);
        let forget = Asked::Project(ProjectAsk::Forget(gone.to_owned()));
        assert_eq!(page.foot_asks(FootRole::Aside), Some(forget));
    }

    /// The search keeps the projects whose name or folder holds its words; the one chosen stays
    /// chosen while it is among them. Fault posed: the choice left on another line → Open opens the
    /// wrong project.
    #[test]
    fn the_search_keeps_the_project_chosen_while_it_finds_it() {
        let mut page = page(&["/games/castle", "/games/attic", "/work/castle"]);
        assert!(page.choose(LIST, "/work/castle", Language::English));
        let (text, look) = (crate::test_kit::loaded(), crate::test_kit::look(1.0));
        let setup = (&text, &look);
        let (places, parts) = (WindowPlaces::default(), Parts::default());
        for (typed, found, chosen) in [
            ("castle", 2, Some("/work/castle")),
            ("attic", 1, Some("/games/attic")),
            ("nothing", 0, None),
        ] {
            page.search.start_selected();
            let event = (FIELD, Event::Text(typed));
            let _ = page.play_at(event, setup, (&places, &parts), Language::English);
            assert_eq!(page.shown.len(), found, "{typed}");
            let line = page.chosen().map(|line| line.folder.as_str());
            assert_eq!(line, chosen, "{typed}");
        }
        assert_eq!(greyed(&page), [true; FOOT_COUNT], "nothing to act on");
    }

    /// Enter on the project chosen opens it, and every part of the page has words for a program.
    #[test]
    fn the_keys_open_the_project_chosen() {
        let mut page = page(&["/games/castle", "/games/attic"]);
        let (text, look) = (crate::test_kit::loaded(), crate::test_kit::look(1.0));
        let setup = (&text, &look);
        let content = Rect::new(0, 0, 900, 600);
        let places = WindowPlaces::default();
        let parts = page.parts(setup, content, Language::English);
        let mut asked = None;
        for key in [Key::Down, Key::Enter] {
            let event = (LIST, Event::Key(key, Mods::NONE));
            asked = page.play_at(event, setup, (&places, &parts), Language::English);
        }
        let attic = ProjectAsk::Open("/games/attic".to_owned());
        assert_eq!(asked, Some(Asked::Project(attic)));
        let mut stops = Vec::new();
        page.stops(&places, &parts, |stop| stops.push(stop.id));
        for id in stops {
            assert!(!page.part_words(id, Language::English).0.is_empty(), "{id}");
        }
    }

    /// A right click on a line opens the menu of its project: what the buttons of the foot do, the
    /// first to open it. A line chosen acts on that project; of one whose folder is gone, each line but
    /// the last waits and says why; under the lines nothing opens. The keys walk it, Escape closes it
    /// alone. Faults posed: the row under the pointer not chosen → the menu acts on another project;
    /// the reason left out → a grey line that explains nothing.
    #[test]
    fn a_right_click_on_a_project_opens_its_menu() {
        let there = env!("CARGO_MANIFEST_DIR");
        let gone = "/no/such/folder/of/a/project";
        let mut page = page(&[there, gone]);
        assert!(until(|| page.take_look()), "the folders are looked at");
        let (text, look) = (crate::test_kit::loaded(), crate::test_kit::look(1.0));
        let (setup, language) = ((&text, &look), Language::English);
        let places = WindowPlaces::default();
        let parts = page.parts(setup, Rect::new(0, 0, 900, 600), language);
        let row = |page: &ProjectsPage, row: usize| {
            let mut y = parts.list.y;
            let x = parts.list.x + look.gap;
            while page
                .table
                .row_at(&look, parts.list, 2, (x as f32, y as f32))
                != Some(row)
            {
                y += 1;
                assert!(y < parts.list.bottom(), "a row {row}");
            }
            (x as f32, (y + 1) as f32)
        };
        let press = |page: &mut ProjectsPage, point| {
            let event = (LIST, Event::Secondary(point, Mods::NONE));
            assert_eq!(
                page.play_at(event, setup, (&places, &parts), language),
                None
            );
        };
        let key = |page: &mut ProjectsPage, key| {
            page.play_menu(Event::Key(key, Mods::NONE), None, language)
        };
        let under = (parts.list.x as f32, (parts.list.bottom() - 1) as f32);
        press(&mut page, under);
        assert!(page.menu(language).is_none(), "no project there");

        let second = row(&page, 1);
        press(&mut page, second);
        assert_eq!(page.chosen().map(|line| line.folder.as_str()), Some(gone));
        let Some((_, lines)) = page.menu(language) else {
            panic!("the menu open");
        };
        let said = lines.map(|line| match line {
            MenuEntry::Item(item) => (item.label, item.tip),
            _ => ("", ""),
        });
        let why = Label::ProjectGone.text(language);
        let words = [
            Label::ProjectOpenChosen,
            Label::ProjectOpenWindow,
            Label::ProjectReveal,
            Label::ProjectForget,
        ];
        let words = words.map(|label| label.text(language));
        let wanted = [
            (words[0], why),
            (words[1], why),
            (words[2], why),
            (words[3], ""),
        ];
        assert_eq!(said, wanted);
        assert_eq!(key(&mut page, Key::Escape), None);
        assert!(page.menu(language).is_none(), "closed");

        let first = row(&page, 0);
        press(&mut page, first);
        assert_eq!(key(&mut page, Key::Down), None);
        let open = Asked::Project(ProjectAsk::Open(there.to_owned()));
        assert_eq!(key(&mut page, Key::Enter), Some(open));
        assert!(page.menu(language).is_none(), "closed by its choice");
    }

    /// What the page offers and cannot do yet is greyed and says it: to learn, to clone. Fault posed:
    /// one left without its bubble → a grey button nobody understands.
    #[test]
    fn what_the_page_cannot_do_yet_says_it() {
        let page = page(&["/games/castle"]);
        let (text, look) = (crate::test_kit::loaded(), crate::test_kit::look(1.0));
        let content = Rect::new(200, 0, 900, 600);
        let places = WindowPlaces {
            list: Rect::new(0, 0, 200, 600),
            ..WindowPlaces::default()
        };
        let parts = page.parts((&text, &look), content, Language::English);
        let learn = page.nav.line_rect(&look, places.list, (WAYS, LEARN));
        for rect in [learn, parts.buttons[CLONE]] {
            let said = page.why_greyed(&look, (&places, &parts), rect.middle());
            assert_eq!(said, Some((rect, Label::NotYet)));
        }
        assert!(COLUMN[LEARN].2.is_none() && page.buttons[CLONE].disabled());
    }

    /// The example hidden takes no room: the list goes down to the foot.
    #[test]
    fn the_project_of_example_hidden_leaves_its_room_to_the_list() {
        let mut page = page(&["/games/castle"]);
        let (text, look) = (crate::test_kit::loaded(), crate::test_kit::look(1.0));
        let content = Rect::new(0, 0, 900, 600);
        let parts = page.parts((&text, &look), content, Language::English);
        assert!(parts.buttons[EXAMPLE].w > 0 && parts.list.bottom() < parts.buttons[EXAMPLE].y);
        let mut shown = page.followed.clone();
        shown.example = false;
        assert!(page.follow(&shown) && !page.follow(&shown));
        let parts = page.parts((&text, &look), content, Language::English);
        assert_eq!(parts.buttons[EXAMPLE].w, 0);
        assert_eq!(parts.list.bottom(), content.bottom());
    }
}
