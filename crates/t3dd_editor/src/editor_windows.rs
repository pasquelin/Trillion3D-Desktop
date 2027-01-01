//! The windows of the editor besides the main one and the settings (DEC-275): the modules of the
//! engine (Edit › Modules…), a new document (File › New…), the licences (Help › Licences) and the
//! projects ([`projects`]). Each
//! is a window of the system of its own ([`Pane::open`]), laid and driven by the frame every window
//! shares (`WindowFrame`: its head, its column, its page, its foot, the keys); it opens centred over the main window, asked
//! again it comes to the front, never a second one; its button of the system and Escape close it.
//! What it holds is made of the components alone: the legends, a search, the lines of a module
//! with their switch, a list of categories, a field, tiles, buttons, a table.
//!
//! A window draws only when what it shows changed; at rest it asks nothing. What it holds of
//! words (its captions) is written when it opens, never at an image.

mod new_project;
mod projects;

use std::sync::mpsc::Receiver;

use t3dd_metal_bridge::MainThreadMarker;

use crate::app::Wake;
use crate::asks::Question;
use crate::command::Action;
use crate::desk::{LoopTurn, SystemWindow, WakeSender};
use crate::labels::{self, Label, Language};
use crate::panes::{Pane, PaneKind, Place};
use crate::presenter::Gpu;
use crate::sample_data::{
    LICENCES, MODULE_COUNT, MODULES, NEW_KIND_COUNT, NEW_KINDS, NEW_PROJECT, NEW_SEQUENCE,
    NEW_TILES_MOST, NewKind,
};
use crate::session::WindowKind;
use crate::theme;
use crate::ui::Rect;
use crate::window_said::WindowSaid;
use new_project::NewProjectPage;
use projects::ProjectsPage;
pub(crate) use projects::{MenuLines, ProjectAsk, ProjectsShown};
use t3dd_controls::canvas::{Canvas, Pixel};
use t3dd_controls::icons::Icon;
use t3dd_controls::text::Text;
use t3dd_controls::widgets::{
    self, AboutCard, AboutWords, Button, ButtonKind, ButtonState, Cells, Column, ColumnSpec,
    Cursor, EmptyState, Event, FieldFace, FieldKind, FileNameField, FolderColumns, FolderTree,
    FootButton, FootRole, FootSpec, FrameSpec, Intent, Key, Look, Mods, NavList, Order, PageSpec,
    RadioList, Round, Scroller, StopId, StopRole, Table, TableIntent, TextField, TileIntent,
    TileLay, TileSpec, Tiles, Toggle, WindowButton, WindowFrame, WindowKey, WindowPlaces,
    WindowStop,
};

/// Fixed (structure): the first room of the words of a search and of a name, in bytes: it grows
/// past it.
const FIELD_BYTES: usize = 64;

/// The button that makes a project, at the head of the column of the kinds: its own kind, as the
/// web editor's.
const PROJECT_BUTTON: ButtonKind = ButtonKind::Project;

/// The glyph before the words of the buttons that make a project and a folder: a new folder, as
/// the web editor's.
const NEW_GLYPH: Icon = Icon::FolderPlus;

/// What reads the folders in a folder off the loop, where the disk may be slow or far, one at a
/// time; then it wakes the loop, which takes what it read. A window closed never waits for it.
#[derive(Debug, Clone)]
struct Reader {
    /// What reads the folders in a folder: the disk's.
    read: fn(&std::path::Path) -> Vec<String>,
    /// What wakes the loop once a folder is read (none where no loop runs).
    wake: Option<WakeSender>,
}

impl Reader {
    /// What reads the disk, the loop woken through `wake` once a folder is read.
    fn of_disk(wake: &WakeSender) -> Self {
        Self {
            read: crate::panels::folders_in,
            wake: Some(wake.clone()),
        }
    }
}

/// Fixed (format): the name of the work that reads the folders in a folder.
const FOLDER_READER: &str = "folder-reader";

/// A folder asked: the number of the ask, and the folder's path.
type Ask = (u64, std::path::PathBuf);

/// A reading of the folders in a folder under way: the column it fills, and the number of its ask.
#[derive(Debug, Clone, Copy)]
struct Reading {
    column: usize,
    number: u64,
}

/// The folders of the project a new document goes to, walked as a browser in columns: the name of
/// the project and where it lies; the folders of each column (the project's, then those of each
/// folder chosen, read from the disk off the loop when it is chosen, at any depth); the folder
/// chosen in each column, the walk down to where the document goes; what reads them, one at a time,
/// and the count of the folders asked; the reading waited for, the last column's, if its folders are
/// not read yet.
#[derive(Debug)]
struct Places {
    project: String,
    root: std::path::PathBuf,
    columns: Vec<Vec<String>>,
    walk: Vec<usize>,
    /// Where a document goes, written when the walk changes: drawn as it is.
    path: String,
    reader: Reader,
    /// The reading that answers, and the number of its ask.
    under_way: Option<(Receiver<Vec<String>>, u64)>,
    /// The last folder asked while another is read.
    next: Option<Ask>,
    asked: u64,
    reading: Option<Reading>,
}

impl Places {
    /// The folders of `project` that `reader` reads, the folder named `home` chosen if it has one.
    fn reading(project: &crate::panels::Project, home: &str, reader: Reader) -> Self {
        let mut places = Self {
            project: project.name.clone(),
            root: project.root.clone(),
            columns: vec![project.folders.clone()],
            walk: Vec::new(),
            path: String::new(),
            reader,
            under_way: None,
            next: None,
            asked: 0,
            reading: None,
        };
        places.go_home(home);
        places
    }

    /// Asks the folders in `path` for `column`. The reading under way before is forgotten: what it
    /// reads is never taken, and only the last folder asked meanwhile is read next.
    fn read(&mut self, column: usize, path: std::path::PathBuf) {
        self.asked += 1;
        let number = self.asked;
        self.reading = Some(Reading { column, number });
        if self.under_way.is_some() {
            self.next = Some((number, path));
        } else {
            self.start((number, path));
        }
    }

    /// Reads the folder of `ask` off the loop, which is woken once it is read.
    fn start(&mut self, (number, path): Ask) {
        let Reader { read, wake } = self.reader.clone();
        let wake = move || {
            if let Some(wake) = &wake {
                wake.send(Wake::FoldersRead);
            }
        };
        match crate::answering::start(FOLDER_READER, wake, move || read(&path)) {
            Ok(answered) => self.under_way = Some((answered, number)),
            Err(error) => {
                t3dd_base::say_error!("t3dd-editor: the folders of a folder: {error}");
                self.reading = None;
            }
        }
    }

    /// Takes the folders of the reading under way, if they are read: whether the columns changed.
    /// The folders of a reading forgotten since are dropped; one that ended on an error leaves its
    /// column empty. The last folder asked meanwhile is then read.
    fn take_read(&mut self) -> bool {
        let Some((read, number)) = crate::answering::taken(&mut self.under_way) else {
            return false;
        };
        let reading = self.reading.filter(|reading| reading.number == number);
        if let Some(reading) = reading {
            match (read, self.columns.get_mut(reading.column)) {
                (Ok(read), Some(column)) => *column = read,
                (Ok(_), None) => {}
                (Err(()), _) => {
                    t3dd_base::say_error!("t3dd-editor: the reader of the folders stopped");
                }
            }
            self.reading = None;
        }
        if let Some(next) = self.next.take() {
            self.start(next);
        }
        reading.is_some()
    }

    /// Chooses the folder named `home` of the first column, if it has one.
    fn go_home(&mut self, home: &str) {
        self.walk.clear();
        self.columns.truncate(1);
        self.reading = None;
        self.next = None;
        let home = self
            .columns
            .first()
            .and_then(|folders| folders.iter().position(|name| name == home));
        match home {
            Some(index) => self.choose(0, index),
            None => self.write_path(),
        }
    }

    /// Chooses the folder at `index` of `column`: every column past it is dropped, and the folder
    /// opens its own, empty while its folders are read off the loop, none chosen in it.
    fn choose(&mut self, column: usize, index: usize) {
        if self
            .columns
            .get(column)
            .is_none_or(|folders| index >= folders.len())
        {
            return;
        }
        self.walk.truncate(column);
        self.columns.truncate(column + 1);
        self.walk.push(index);
        let mut path = self.root.clone();
        for name in self.walked() {
            path.push(name);
        }
        self.columns.push(Vec::new());
        self.read(column + 1, path);
        self.write_path();
    }

    /// The names of the folders walked down, from the project's.
    fn walked(&self) -> impl Iterator<Item = &str> {
        self.walk
            .iter()
            .zip(&self.columns)
            .filter_map(|(index, folders)| folders.get(*index).map(String::as_str))
    }

    /// Writes where a document goes: the project, then each folder chosen, a slash between two.
    /// When the walk changes, never at a drawing.
    fn write_path(&mut self) {
        let mut path = std::mem::take(&mut self.path);
        path.clear();
        path.push_str(&self.project);
        for name in self.walked() {
            path.push_str(" / ");
            path.push_str(name);
        }
        self.path = path;
    }

    /// Where a document goes, as the walk last wrote it.
    fn path(&self) -> &str {
        &self.path
    }
}

impl FolderTree for Places {
    fn columns(&self) -> usize {
        self.columns.len()
    }

    fn count(&self, column: usize) -> usize {
        self.columns.get(column).map_or(0, Vec::len)
    }

    fn folder(&self, column: usize, index: usize) -> (Icon, Option<Pixel>, &str) {
        let name = self
            .columns
            .get(column)
            .and_then(|folders| folders.get(index))
            .map_or("", String::as_str);
        let (icon, tint) = crate::panels::folder_icon(name);
        (icon, Some(tint), name)
    }

    fn chosen(&self, column: usize) -> Option<usize> {
        self.walk.get(column).copied()
    }

    fn reading(&self, column: usize) -> bool {
        self.reading
            .as_ref()
            .is_some_and(|reading| reading.column == column)
    }
}

/// A part of a window the self-test presses.
#[cfg(feature = "self-test")]
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Part {
    /// The switch of the module of this place.
    Switch(usize),
    /// The kind of document of this place in the list of kinds.
    Kind(usize),
    /// The button that cancels.
    Cancel,
    /// The button that makes a project.
    Project,
    /// The folder of this place of this column of the place of a new document.
    Folder(usize, usize),
}

/// What a window asks of the editor.
#[derive(Debug, Clone, PartialEq)]
pub(crate) enum Asked {
    /// A command to play.
    Call(Action),
    /// A question to ask first, over the window: switching off the module of this place, with
    /// the modules on that need it.
    Question(Question, usize),
    /// What the window of the projects asks.
    Project(ProjectAsk),
}

/// The modules on in `modules` that need the module at `place`, through others or not.
pub(crate) fn dependents(place: usize, modules: &[bool]) -> [bool; MODULE_COUNT] {
    let mut along = [false; MODULE_COUNT];
    let mut grew = true;
    while grew {
        grew = false;
        for (one, module) in MODULES.iter().enumerate() {
            let on = modules.get(one).copied().unwrap_or_default();
            let needs = module
                .requires
                .iter()
                .any(|need| *need == place || along.get(*need).copied().unwrap_or_default());
            if on && needs && !along[one] {
                along[one] = true;
                grew = true;
            }
        }
    }
    along
}

/// The question before switching off the module at `place`, the modules `along` going with it.
fn off_question(place: usize, along: [bool; MODULE_COUNT], language: Language) -> Question {
    let name = MODULES
        .get(place)
        .map_or("", |module| module.name.text(language));
    let mut title = String::new();
    labels::fill(&mut title, Label::ModuleOffTitle.text(language), &[name]);
    let words = names(
        along
            .iter()
            .enumerate()
            .filter(|(_, on)| **on)
            .map(|(one, _)| one),
        language,
    );
    let mut message = String::new();
    labels::fill(
        &mut message,
        Label::ModuleOffMessage.text(language),
        &[&words],
    );
    Question {
        title,
        message,
        confirm: Label::ModuleOffConfirm.text(language),
        cancel: Label::SetCancel.text(language),
    }
}

/// The question of the scene a new sequence works with: its rounds, the answer chosen (0 linked
/// to the scene open, 1 none), and the words of the first answer, the scene named.
#[derive(Debug)]
struct SceneQuestion {
    list: RadioList,
    linked: usize,
    words: String,
}

impl SceneQuestion {
    /// The question in `language`, linked to the scene open, named `scene`. Off the images.
    fn new(language: Language, scene: &str) -> Self {
        Self {
            list: RadioList::default(),
            linked: 0,
            words: linked_words(language, scene),
        }
    }

    /// Its answers, in `language`.
    fn rounds(&self, language: Language) -> [Round<'_>; ROUNDS] {
        scene_rounds(&self.words, language)
    }
}

/// What a window holds, and the state of its controls.
#[derive(Debug)]
enum Content {
    Modules {
        search: TextField,
        /// The modules shown, by their places: those the search finds.
        shown: Vec<usize>,
        switches: Vec<Toggle>,
        /// What each module requires and what requires it, in words.
        captions: Vec<(String, String)>,
        /// How far its list is scrolled, and its bar.
        scroll: Scroller,
    },
    NewDocument {
        nav: NavList,
        /// The page shown: a kind by its place in [`NEW_KINDS`], or past them a project.
        kind: usize,
        name: FileNameField,
        templates: Tiles,
        /// The folders of the project in columns, and the folders chosen.
        folders: FolderColumns,
        /// Made with the window: kept off the other kinds of windows.
        places: Box<Places>,
        /// The scene a new sequence works with (made with the window: kept off the other kinds
        /// of windows).
        scene: Box<SceneQuestion>,
        /// The button that makes a project.
        project: ButtonState,
        /// What the page of a project holds beside its name and its templates (kept off the other
        /// kinds of windows).
        page: Box<NewProjectPage>,
    },
    Licences {
        table: Table,
        /// The rows in the order of the sort chosen.
        order: Vec<usize>,
    },
    About {
        /// The button to the licences.
        licences: ButtonState,
        /// The line of the version, in the language of the window.
        version: String,
    },
    /// The projects opened, those to make and to open (kept off the other kinds of windows).
    Projects(Box<ProjectsPage>),
}

/// What a pointer moved may change of what a window shows: the face of each of its controls (the
/// one under the pointer, a press or a selection dragged). Two equal faces draw the same.
#[derive(Debug, Clone, Copy, PartialEq)]
enum Face {
    Modules {
        search: FieldFace,
        switches: [Toggle; MODULE_COUNT],
        /// The scroll of the list: a thumb dragged moves it, the bar's face unchanged.
        scroll: Scroller,
    },
    NewDocument {
        nav: NavList,
        name: FieldFace,
        templates: Tiles,
        scene: RadioList,
        project: ButtonState,
        browse: ButtonState,
    },
    Licences(Table),
    About(ButtonState),
    Projects(projects::Face),
}

/// Whether a window that took `event` draws again, its face `before` it and `after`: a pointer
/// moved or time passing (a bar due to hide) only when the face of a control changed; anything
/// else (a press, a key, the wheel) always.
fn draws_again<F: PartialEq>(event: Event<'_>, before: F, after: F) -> bool {
    !matches!(event, Event::Move(..) | Event::Tick(_)) || before != after
}

impl Content {
    /// What the window `kind` holds at its opening, in `language`: a new document goes to a folder
    /// of `project`, its folders read off the loop by `reader`, and
    /// may work with the scene named `scene`. Off the images: it writes its captions.
    fn open(
        kind: WindowKind,
        language: Language,
        (project, scene, reader): (&crate::panels::Project, &str, Reader),
    ) -> Self {
        match kind {
            WindowKind::Modules => Content::Modules {
                search: TextField::new(FieldKind::Search, "", FIELD_BYTES),
                shown: (0..MODULES.len()).collect(),
                switches: waiting_switches(),
                captions: captions(language),
                scroll: Scroller::default(),
            },
            WindowKind::NewDocument => {
                // It lands on the first kind, its first template chosen.
                let kind = 0;
                let mut templates = Tiles::default();
                templates.chosen = Some(page_of(kind).first);
                let mut name = FileNameField::new(&offered_name(kind, language), FIELD_BYTES);
                name.field.start_selected();
                Content::NewDocument {
                    nav: NavList::default(),
                    kind,
                    name,
                    templates,
                    folders: FolderColumns::default(),
                    places: Box::new(Places::reading(project, page_of(kind).folder, reader)),
                    scene: Box::new(SceneQuestion::new(language, scene)),
                    project: ButtonState::default(),
                    page: Box::default(),
                }
            }
            WindowKind::Licences => Content::Licences {
                table: Table::default(),
                order: (0..LICENCES.len()).collect(),
            },
            WindowKind::About => Content::About {
                licences: ButtonState::default(),
                version: version_line(language),
            },
            WindowKind::Projects => {
                let page = ProjectsPage::open(program_line(language), reader.wake);
                Content::Projects(Box::new(page))
            }
        }
    }

    /// Its face now: what a pointer moved may change of what it shows. No allocation.
    fn face(&self) -> Face {
        match self {
            Self::Modules {
                search,
                switches,
                scroll,
                ..
            } => Face::Modules {
                search: search.face(),
                switches: std::array::from_fn(|place| {
                    switches.get(place).copied().unwrap_or_default()
                }),
                scroll: *scroll,
            },
            Self::NewDocument {
                nav,
                name,
                templates,
                scene,
                project,
                page,
                ..
            } => Face::NewDocument {
                nav: *nav,
                name: name.field.face(),
                templates: *templates,
                scene: scene.list,
                project: *project,
                browse: page.browse,
            },
            Self::Licences { table, .. } => Face::Licences(*table),
            Self::About { licences, .. } => Face::About(*licences),
            Self::Projects(page) => Face::Projects(page.face()),
        }
    }

    /// The answer of the question of a new document says the scene open named `scene`, in
    /// `language`: whether it holds that question.
    fn scene_named(&mut self, language: Language, scene: &str) -> bool {
        let Self::NewDocument {
            scene: question, ..
        } = self
        else {
            return false;
        };
        question.words = linked_words(language, scene);
        true
    }

    /// Its words in `language`: its captions, the answers of its question, its version, and the
    /// modules its search finds in the words of that language, their list back at its top. Off
    /// the images.
    fn set_language(&mut self, language: Language, scene: &str) {
        match self {
            Self::Modules {
                captions: kept,
                search,
                shown,
                scroll,
                ..
            } => {
                *kept = captions(language);
                // Other modules found: the list back at its top, as when the search is typed.
                find_modules(shown, search.text(), language);
                scroll.offset = 0;
            }
            Self::NewDocument { .. } => {
                self.scene_named(language, scene);
            }
            Self::About { version, .. } => *version = version_line(language),
            Self::Projects(page) => page.set_version(program_line(language)),
            Self::Licences { .. } => {}
        }
    }

    /// Its field that held the keys keeps them, all its text selected.
    fn focus_back(&mut self) {
        match self {
            Self::Modules { search, .. } => search.focus_back(),
            Self::NewDocument { name, .. } => name.field.focus_back(),
            Self::Projects(page) => page.search.focus_back(),
            Self::Licences { .. } | Self::About { .. } => {}
        }
    }
}

/// A window of the editor open: its window of the system, and what it shows there.
#[derive(Debug)]
pub(crate) struct EditorWindow {
    pub(crate) pane: Pane,
    view: View,
}

/// What a window of the editor shows, and what the pointer and the keys do in it, at whatever size
/// its window of the system has.
#[derive(Debug)]
struct View {
    kind: WindowKind,
    language: Language,
    /// The modules on as it last showed them.
    modules: [bool; MODULE_COUNT],
    content: Content,
    laid: Laid,
    /// Its frame: its head, its foot, the part the keys are on.
    frame: WindowFrame,
    /// The parts Tab walks, as last listed ([`View::list_stops`]), in their own storage.
    stops: Vec<WindowStop>,
}

/// Fixed (structure): the parts of these windows Tab walks: the button that makes a project and the
/// list of kinds in the column of a new document.
const PROJECT: StopId = StopId::new(0, 0);
/// Fixed (structure): see [`PROJECT`].
const KINDS: StopId = StopId::new(0, 1);
/// Fixed (structure): see [`PROJECT`]; the search of the modules, the name of a new document.
const FIELD: StopId = StopId::new(1, 0);
/// Fixed (structure): see [`PROJECT`]; the templates of a new document, its scene, its folders.
const TEMPLATES: StopId = StopId::new(2, 0);
/// Fixed (structure): see [`TEMPLATES`].
const SCENE: StopId = StopId::new(2, 1);
/// Fixed (structure): see [`TEMPLATES`].
const FOLDERS: StopId = StopId::new(2, 2);
/// Fixed (structure): see [`TEMPLATES`]; the button that chooses the folder of a new project.
const BROWSE: StopId = StopId::new(2, 3);
/// Fixed (structure): see [`PROJECT`]; the group of the switches of the modules, each by its place.
const SWITCHES: usize = 3;
/// Fixed (structure): see [`PROJECT`]; the table of the licences.
const TABLE: StopId = StopId::new(4, 0);
/// Fixed (structure): see [`PROJECT`]; the button of « About » to the licences.
const TO_LICENCES: StopId = StopId::new(5, 0);

/// The title of the window `kind`.
fn title(kind: WindowKind) -> Label {
    match kind {
        WindowKind::Modules => Label::ModulesTitle,
        WindowKind::NewDocument => Label::NewDocumentTitle,
        WindowKind::Licences => Label::Licences,
        WindowKind::About => Label::MenuAbout,
        WindowKind::Projects => Label::ProjectsTitle,
    }
}

/// The size the window `kind` opens at and the least it is resized to, in points, both at the
/// zoom `zoom` of the interface: what it holds grows with the zoom, and so does the room it needs.
fn sizes(kind: WindowKind, zoom: f64) -> ((f64, f64), (f64, f64)) {
    let (size, least) = match kind {
        WindowKind::Modules => theme::chart().modules_window,
        WindowKind::NewDocument => theme::chart().new_document_window,
        WindowKind::Licences => theme::chart().licences_window,
        WindowKind::About => theme::chart().about_window,
        WindowKind::Projects => theme::chart().projects_window,
    };
    let zoomed = |(width, height): (f64, f64)| (width * zoom, height * zoom);
    (zoomed(size), zoomed(least))
}

/// The size `size` of a window, in points, no smaller than the `needed` pixels its frame takes at
/// `look`, the zoom of the interface at `zoom`.
pub(crate) fn no_smaller(
    size: (f64, f64),
    needed: (i64, i64),
    (zoom, look): (f64, &Look),
) -> (f64, f64) {
    let points = |pixels: i64| pixels as f64 * zoom / look.scale;
    (size.0.max(points(needed.0)), size.1.max(points(needed.1)))
}

/// The line of the version of « About » in `language`. Off the images.
fn version_line(language: Language) -> String {
    let mut line = String::new();
    labels::fill(
        &mut line,
        Label::AboutVersion.text(language),
        &[env!("CARGO_PKG_VERSION")],
    );
    line
}

/// The program and its version in `language`, at the head of the window of the projects. Off the
/// images.
fn program_line(language: Language) -> String {
    format!("{} {}", labels::PROGRAM_NAME, version_line(language))
}

/// The words of « About » in `language`, its line of the version `version`.
fn about_words(language: Language, version: &str) -> AboutWords<'_> {
    AboutWords {
        name: labels::PROGRAM_NAME,
        version,
        rights: Label::AboutRights.text(language),
        licences: Label::Licences.text(language),
    }
}

/// The name a window gives the file of its snapshot, beside the main window's.
pub(crate) fn snapshot_name(kind: WindowKind) -> &'static str {
    match kind {
        WindowKind::Modules => "modules",
        WindowKind::NewDocument => "new_document",
        WindowKind::Licences => "licences",
        WindowKind::About => "about",
        WindowKind::Projects => "projects",
    }
}

/// The window named `name` on the command line: the name of its snapshot.
pub(crate) fn named(name: &str) -> Option<WindowKind> {
    WindowKind::ALL
        .into_iter()
        .find(|kind| snapshot_name(*kind) == name)
}

/// The names of the modules at `places`, joined by commas.
fn names(places: impl Iterator<Item = usize>, language: Language) -> String {
    let mut out = String::new();
    for place in places {
        if let Some(module) = MODULES.get(place) {
            if !out.is_empty() {
                out.push_str(", ");
            }
            out.push_str(module.name.text(language));
        }
    }
    out
}

/// What each module requires and what requires it, in words: empty for none.
fn captions(language: Language) -> Vec<(String, String)> {
    MODULES
        .iter()
        .enumerate()
        .map(|(place, module)| {
            let mut requires = String::new();
            if !module.requires.is_empty() {
                let words = names(module.requires.iter().copied(), language);
                labels::fill(
                    &mut requires,
                    Label::ModulesRequires.text(language),
                    &[&words],
                );
            }
            let by = MODULES
                .iter()
                .enumerate()
                .filter(|(_, other)| other.requires.contains(&place))
                .map(|(other, _)| other);
            let words = names(by, language);
            let mut required_by = String::new();
            if !words.is_empty() {
                labels::fill(
                    &mut required_by,
                    Label::ModulesRequiredBy.text(language),
                    &[&words],
                );
            }
            (requires, required_by)
        })
        .collect()
}

/// Where the table of the licences lies in the `content` of its window: its words at the one margin
/// of the window, that of its introduction above, its grounds (its head, a row chosen) reaching
/// past them into the margin by the space a cell keeps before its words, at each end.
fn licences_table(look: &Look, content: Rect) -> Rect {
    content.inset_x(-look.field_padding)
}

/// The table of the licences, in the order chosen.
struct Licences<'a>(&'a [usize]);

impl Cells for Licences<'_> {
    fn rows(&self) -> usize {
        self.0.len()
    }

    fn cell(&self, row: usize, column: usize) -> &str {
        self.0
            .get(row)
            .and_then(|place| LICENCES.get(*place))
            .and_then(|line| line.get(column))
            .copied()
            .unwrap_or_default()
    }
}

/// The places of what a window holds in the content of its page, in the pixels of the window.
#[derive(Debug, Clone, Copy, Default)]
struct PageParts {
    /// The search (the modules), the name of the file with its caption (a new document).
    field: Rect,
    /// The list (the modules, the licences, the tiles of the templates).
    list: Rect,
    /// The tops of the captions of the templates, of the scene and of the place (a new document).
    captions: [i64; NEW_CAPTIONS],
    /// The answers of the scene a new sequence works with; none on another page.
    scene: Rect,
    /// The path and the folders in columns under it (a new document that has a place).
    folders: Rect,
    /// The folder of a new project and its button.
    place: Rect,
    /// The button of « About » to the licences.
    licences: Rect,
    /// What the page of the projects holds.
    projects: projects::Parts,
}

/// Where everything of a window lies: the parts of its frame, what its page holds, the height of
/// the line of each module (none but in the modules').
type Lay = (WindowPlaces, PageParts, [i64; MODULE_COUNT]);

/// What the places of the parts of a window follow: its size, its language, its zoom, the height
/// of the system's bar its head takes, and its page.
#[derive(Debug, Clone, Copy, PartialEq)]
struct LaidFor {
    size: (i64, i64),
    language: Language,
    scale: f64,
    bar: i64,
    page: usize,
}

impl LaidFor {
    /// What a window of `size` in `language`, at `look`, holding `content`, is laid out for.
    fn of(size: (i64, i64), language: Language, look: &Look, content: &Content) -> Self {
        let page = match content {
            Content::NewDocument { kind, .. } => *kind,
            Content::Projects(page) => usize::from(page.offers_example()),
            _ => 0,
        };
        Self {
            size,
            language,
            scale: look.scale,
            bar: look.window_bar,
            page,
        }
    }
}

/// The places of the parts of a window and the heights of the lines of the modules, kept for
/// what they were laid out for.
#[derive(Debug, Default)]
struct Laid(std::cell::Cell<Option<(LaidFor, Lay)>>);

impl Laid {
    /// Those laid out for `key`: the ones kept, or those `lay` works out when they were laid out
    /// for something else.
    fn get(&self, key: LaidFor, lay: impl FnOnce() -> Lay) -> Lay {
        if let Some((kept, laid)) = self.0.get()
            && kept == key
        {
            return laid;
        }
        let laid = lay();
        self.0.set(Some((key, laid)));
        laid
    }
}

/// Fixed (structure): the captions of a new document: over the templates, over the scene, over
/// the place.
const NEW_CAPTIONS: usize = 3;

/// Fixed (structure): the answers of a question: the one that keeps, the one that acts.
const ROUNDS: usize = 2;

/// Fixed (structure): the columns of the window of the licences: the name, the licence, the words.
const LICENCE_COLUMNS: usize = 3;

/// The switches of the modules, all greyed: the engine has not the modules listed yet, and the
/// command that switches one refuses (`editor.module.set`).
fn waiting_switches() -> Vec<Toggle> {
    let mut switch = Toggle::default();
    switch.set_disabled(true);
    vec![switch; MODULES.len()]
}

/// The page of a new document at `kind`: one of its kinds, or past them the page of a project.
fn page_of(kind: usize) -> &'static NewKind {
    NEW_KINDS.get(kind).unwrap_or(&NEW_PROJECT)
}

/// The words of the answer of a new sequence linked to the scene open, named `scene`, in
/// `language`. Off the images.
fn linked_words(language: Language, scene: &str) -> String {
    let mut words = String::new();
    labels::fill(
        &mut words,
        Label::SequenceSceneLinked.text(language),
        &[scene],
    );
    words
}

/// The answers of the scene a new sequence works with, in `language`: linked to the scene open
/// (`linked`, its words), or none; each with what it does.
fn scene_rounds(linked: &str, language: Language) -> [Round<'_>; ROUNDS] {
    [
        (linked, Label::SequenceSceneLinkedHelp.text(language)),
        (
            Label::SequenceSceneNone.text(language),
            Label::SequenceSceneNoneHelp.text(language),
        ),
    ]
}

/// The tiles of the templates of the page `kind`, in its tint, then « See more » in the muted ink
/// `muted` when the library holds more, in `language`; and their count.
fn template_tiles(
    kind: usize,
    language: Language,
    muted: Pixel,
) -> ([TileSpec<'static>; NEW_TILES_MOST], usize) {
    let page = page_of(kind);
    let mut tiles = [TileSpec {
        kind: (Icon::More, muted),
        title: Label::DocMore.text(language),
        sentence: "",
    }; NEW_TILES_MOST];
    let shown = page.templates.len().min(NEW_TILES_MOST - 1);
    for (tile, label) in tiles.iter_mut().zip(&page.templates[..shown]) {
        *tile = TileSpec {
            kind: (page.icon, page.tint.pixel()),
            title: label.text(language),
            sentence: "",
        };
    }
    (tiles, shown + usize::from(page.more))
}

/// How many templates of the page `kind`, from the first, are chosen: of a project, those that make
/// something; of a document, all, none being made yet.
fn ready_templates(kind: usize) -> usize {
    if kind < NEW_KIND_COUNT {
        page_of(kind).templates.len()
    } else {
        new_project::READY
    }
}

/// The name a new document of `kind` is offered, in `language`: the name of its kind and the first
/// number free in its folder (the folder of example holds none of them yet).
fn offered_name(kind: usize, language: Language) -> String {
    if kind >= NEW_KIND_COUNT {
        return String::new();
    }
    format!("{} 1", page_of(kind).name.text(language))
}

impl EditorWindow {
    /// Opens the window `kind` centred over `over`, in `language`, at the zoom `zoom`. Off the
    /// images: it makes a window and its surface, and writes its captions.
    /// A new document goes to a folder of `project`, its folders read off the loop, which `wake`
    /// wakes once a folder is read. Its content goes under the bar of the system when `under`
    /// (what the editor read of the system). Never smaller than what its frame needs, measured
    /// with `setup`.
    pub(crate) fn open(
        (event_loop, gpu): (&LoopTurn<'_>, &mut Gpu),
        (over, main): (&SystemWindow, MainThreadMarker),
        (kind, language, zoom): (WindowKind, Language, f64),
        (project, scene, wake, under): (&crate::panels::Project, &str, &WakeSender, bool),
        setup: (&Text, &Look),
    ) -> Result<Self, String> {
        let reader = Reader::of_disk(wake);
        let content = Content::open(kind, language, (project, scene, reader));
        let view = View::open(kind, language, content);
        let (size, least) = view.sizes(zoom, setup);
        let pane_kind = PaneKind::Window {
            title: title(kind).text(language),
            least: Some(least),
            under,
            over: false,
        };
        let pane = Pane::open(
            (event_loop, gpu),
            pane_kind,
            Place::Centred(over),
            size,
            main,
        )?;
        Ok(Self { pane, view })
    }

    /// Which window it is.
    pub(crate) const fn kind(&self) -> WindowKind {
        self.view.kind
    }

    /// The bubble of what the pointer is over in it that waits for the engine ([`View::tip`]).
    pub(crate) fn tip(&self, setup: (&Text, &Look)) -> Option<(Rect, widgets::Tip<'static>)> {
        let (x, y) = self.pane.cursor?;
        self.view
            .tip(self.pane.bounds(), setup, (x as f32, y as f32))
    }

    /// It got the focus back, after an alert or from another application: the field that held
    /// the keys keeps them, all its text selected (`docs/specs/P3-rendu-3d-editeur-et-personnages/009-editeur/009-editeur-sommaire-et-validation.md`, 18.15).
    pub(crate) fn focus_back(&mut self) {
        self.view.content.focus_back();
        self.pane.stale = true;
    }

    /// Whether one of its bars still shows a moment after a scroll: the host then arms their
    /// hiding.
    pub(crate) fn bars_linger(&self) -> bool {
        match &self.view.content {
            Content::Modules { scroll, .. } => scroll.lingers(),
            Content::NewDocument { nav, .. } => nav.lingers(),
            Content::Licences { table, .. } => table.lingers(),
            Content::About { .. } => false,
            Content::Projects(page) => page.lingers(),
        }
    }

    /// Takes the folders read off the loop, if it reads some and they are read: drawn again then.
    pub(crate) fn take_read(&mut self) {
        let changed = match &mut self.view.content {
            Content::NewDocument { places, .. } => places.take_read(),
            Content::Projects(page) => page.take_look(),
            _ => false,
        };
        if changed {
            self.view.follow_foot();
            self.pane.stale = true;
        }
    }

    /// The projects are now `shown`: drawn again if it shows them and they changed.
    pub(crate) fn follow_projects(&mut self, shown: &ProjectsShown) {
        if let Content::Projects(page) = &mut self.view.content
            && page.follow(shown)
        {
            self.view.follow_foot();
            self.pane.stale = true;
        }
    }

    /// The folder of a new project is `folder` until another is chosen, when its page has none yet;
    /// asked at each turn, `folder` made only then.
    pub(crate) fn propose_folder(&mut self, folder: impl FnOnce() -> String) {
        if let Content::NewDocument { page, .. } = &mut self.view.content
            && page.folder.is_empty()
        {
            page.folder = folder();
            // None to propose (no folder of the person): asked again, nothing drawn for it.
            self.pane.stale |= !page.folder.is_empty();
        }
    }

    /// The folder of a new project is now `folder`, chosen in the box of the system.
    pub(crate) fn put_folder(&mut self, folder: String) {
        self.view.put_folder(folder);
        self.pane.stale = true;
    }

    /// Shows the page of a new project, its name typed; given the one that was not made (its name,
    /// its folder, and why, if it was refused), as it was asked.
    pub(crate) fn show_new_project(&mut self, again: Option<crate::app::Filled>) {
        self.view.show_new_project(again);
        self.pane.stale = true;
    }

    /// The folders of the projects it no longer finds, if it shows the projects.
    pub(crate) fn projects_gone(&self) -> Option<impl Iterator<Item = &str>> {
        match &self.view.content {
            Content::Projects(page) => Some(page.gone()),
            _ => None,
        }
    }

    /// The menu of a project open at a right click, and its lines, if one is.
    pub(crate) fn menu(&self) -> Option<(&widgets::Menu, MenuLines)> {
        match &self.view.content {
            Content::Projects(page) => page.menu(self.view.language),
            _ => None,
        }
    }

    /// Takes `event` in the pixels of the surface of that menu, `size` large: what its line asks.
    pub(crate) fn event_menu(
        &mut self,
        event: Event<'_>,
        surface: (&Look, (i64, i64)),
    ) -> Option<Asked> {
        self.pane.stale = true;
        match &mut self.view.content {
            Content::Projects(page) => page.play_menu(event, Some(surface), self.view.language),
            _ => None,
        }
    }

    /// The modules on are now `modules`: drawn again if it shows them and they changed.
    pub(crate) fn follow(&mut self, modules: &[bool]) {
        let view = &mut self.view;
        if view.kind == WindowKind::Modules && view.modules.as_slice() != modules {
            for (kept, on) in view.modules.iter_mut().zip(modules) {
                *kept = *on;
            }
            self.pane.stale = true;
        }
    }

    /// The scene open is now named `scene`: the answer of the question of a new document that
    /// links to it says so. Off the images.
    pub(crate) fn scene_named(&mut self, scene: &str) {
        if self.view.content.scene_named(self.view.language, scene) {
            self.pane.stale = true;
        }
    }

    /// The words of the window in `language`, the scene open named `scene`: its title and its
    /// captions. Off the images.
    pub(crate) fn set_language(&mut self, language: Language, scene: &str) {
        if language == self.view.language {
            return;
        }
        self.view.language = language;
        self.pane
            .window
            .set_title(title(self.view.kind).text(language));
        self.view.content.set_language(language, scene);
        self.pane.stale = true;
    }

    /// The least size of its window follows what its frame needs now, at the zoom `zoom`.
    pub(crate) fn follow_least_size(&self, zoom: f64, setup: (&Text, &Look)) {
        self.pane
            .window
            .set_least_size(self.view.sizes(zoom, setup).1);
    }

    /// Takes `event`, in the pixels of its window, the modules on as `modules` says: the action
    /// it asks, if any. It draws again only when what it shows may have changed.
    pub(crate) fn event(
        &mut self,
        event: Event<'_>,
        setup: (&Text, &Look),
        modules: &[bool],
    ) -> Option<Asked> {
        let before = self.view.face();
        let room = (self.pane.bounds(), setup);
        let places = self.view.laid(room).0;
        let pressed = self.view.frame.event_head(event, setup.1, &places);
        let asked = match pressed {
            Some(WindowButton::Close) => Some(self.view.closes()),
            Some(button) => {
                self.pane.window.press_button(button);
                None
            }
            None => self.view.take(event, room, modules),
        };
        if draws_again(event, before, self.view.face()) {
            self.pane.stale = true;
        }
        asked
    }

    /// Plays its part `part` as a command asks ([`View::play_part`]), and draws it again.
    pub(crate) fn play_part(
        &mut self,
        part: (StopId, Option<&str>),
        setup: (&Text, &Look),
        modules: &[bool],
    ) -> Option<Option<Asked>> {
        let asked = self
            .view
            .play_part(part, (self.pane.bounds(), setup), modules)?;
        self.pane.stale = true;
        Some(asked)
    }

    /// Writes in `said` what it shows, the modules on as `modules` says.
    pub(crate) fn say(&mut self, said: &mut WindowSaid, setup: (&Text, &Look), modules: &[bool]) {
        self.view.say(said, (self.pane.bounds(), setup), modules);
    }

    /// Scrolls the list so that `part` is in view, as the wheel would.
    #[cfg(feature = "self-test")]
    pub(crate) fn reveal(&mut self, setup: (&Text, &Look), part: Part) {
        if let Part::Switch(place) = part {
            let at = StopId::new(SWITCHES, place);
            self.view.reveal(at, (self.pane.bounds(), setup));
            self.pane.stale = true;
        }
    }

    /// The middle of `part`, in the pixels of its window: where the self-test presses it.
    #[cfg(feature = "self-test")]
    pub(crate) fn middle_of(&self, (text, look): (&Text, &Look), part: Part) -> Option<(f32, f32)> {
        let (places, parts, heights) = self.view.laid((self.pane.bounds(), (text, look)));
        let rect = match (part, &self.view.content) {
            (Part::Switch(place), Content::Modules { shown, scroll, .. }) => {
                let (_, row) = module_rows(parts.list, scroll.offset, shown, &heights)
                    .find(|(one, _)| *one == place)?;
                Toggle::at_end(look, row, look.scroll_room)
            }
            (Part::Kind(index), Content::NewDocument { nav, .. }) => {
                nav.line_rect(look, places.list, (NEW_KIND_COUNT, index))
            }
            (Part::Cancel, Content::NewDocument { .. }) => places.button(FootRole::Cancel),
            (Part::Project, Content::NewDocument { .. }) => places.top,
            (
                Part::Folder(column, index),
                Content::NewDocument {
                    folders,
                    places: tree,
                    ..
                },
            ) => folders.folder_rect((text, look), parts.folders, (&**tree, column, index)),
            _ => return None,
        };
        Some(rect.middle())
    }

    /// What the pointer looks like over `point`, in the pixels of its window ([`View::cursor_at`]).
    pub(crate) fn cursor_at(&self, setup: (&Text, &Look), point: (f32, f32)) -> Cursor {
        self.view.cursor_at((self.pane.bounds(), setup), point)
    }

    /// The kind of document chosen, if the window is a new document's.
    #[cfg(feature = "self-test")]
    pub(crate) fn kind_chosen(&self) -> Option<usize> {
        match &self.view.content {
            Content::NewDocument { kind, .. } => Some(*kind),
            _ => None,
        }
    }

    /// The folder chosen in the first column of the place, if the window is a new document's
    /// and one is.
    #[cfg(feature = "self-test")]
    pub(crate) fn folder_chosen(&self) -> Option<usize> {
        match &self.view.content {
            Content::NewDocument { places, .. } => places.walk.first().copied(),
            _ => None,
        }
    }

    /// Draws it into its window, the modules on as `modules` says, and presents it.
    pub(crate) fn draw(
        &mut self,
        gpu: &mut Gpu,
        setup: (&Text, &Look),
        modules: &[bool],
        main: MainThreadMarker,
    ) -> Result<(), String> {
        self.pane.begin(gpu, main)?;
        let room = self.pane.bounds();
        self.view
            .draw(&mut self.pane.canvas, (room, setup), modules);
        self.pane.present(gpu)
    }
}

/// The room of a window and what it is drawn with.
type Room<'a> = (Rect, (&'a Text, &'a Look));

impl View {
    /// The window `kind` holding `content`, in `language`, as it opens: its keys where it is typed
    /// in or walked first. The engine makes no document and no folder yet, so the new folder and
    /// create wait there; cancel plays, and create on the page of a project.
    fn open(kind: WindowKind, language: Language, content: Content) -> Self {
        let mut frame = WindowFrame::WINDOW;
        match kind {
            WindowKind::NewDocument => {
                frame.set_waiting(FootRole::Aside, true);
                frame.set_waiting(FootRole::Act, true);
                frame.begin_on(FIELD);
            }
            WindowKind::Licences => frame.begin_on(TABLE),
            WindowKind::Projects => frame.begin_on(projects::LIST),
            WindowKind::Modules | WindowKind::About => {}
        }
        let mut view = Self {
            kind,
            language,
            modules: MODULES.map(|module| module.on),
            content,
            laid: Laid::default(),
            frame,
            stops: Vec::new(),
        };
        view.follow_foot();
        view
    }

    /// The buttons of the foot of the projects follow the project chosen; the one that creates, what
    /// is typed.
    fn follow_foot(&mut self) {
        match &self.content {
            Content::Projects(page) => page.follow_foot(&mut self.frame),
            Content::NewDocument { .. } => {
                let waits = self.creates().is_none();
                self.frame.set_waiting(FootRole::Act, waits);
            }
            _ => {}
        }
    }

    /// The project its page asks to make, when it can be: on the page of a project, its name one a
    /// system takes.
    fn creates(&self) -> Option<Asked> {
        let Content::NewDocument {
            kind, name, page, ..
        } = &self.content
        else {
            return None;
        };
        let name = name.field.text();
        let ready = *kind >= NEW_KIND_COUNT && new_project::fault(name).is_none();
        ready.then(|| {
            Asked::Project(ProjectAsk::Create {
                name: name.to_owned(),
                folder: page.folder.clone(),
            })
        })
    }

    /// See [`EditorWindow::put_folder`].
    fn put_folder(&mut self, folder: String) {
        if let Content::NewDocument { page, .. } = &mut self.content {
            page.folder = folder;
            page.refused = None;
        }
    }

    /// See [`EditorWindow::show_new_project`].
    fn show_new_project(&mut self, again: Option<crate::app::Filled>) {
        if !matches!(self.content, Content::NewDocument { .. }) {
            return;
        }
        self.show_kind(NEW_KIND_COUNT);
        if let (Content::NewDocument { name, page, .. }, Some((asked, folder, why))) =
            (&mut self.content, again)
        {
            name.field.set(&asked);
            page.folder = folder;
            page.refused = why;
        }
        self.frame.begin_on(FIELD);
        if let Some(field) = self.field() {
            field.start_selected();
        }
        self.follow_foot();
    }

    /// What closing the window asks: the last window of an editor without a project quits it.
    fn closes(&self) -> Asked {
        let alone = matches!(&self.content, Content::Projects(page) if page.alone());
        Asked::Call(if alone {
            Action::Quit
        } else {
            Action::Window(self.kind, false)
        })
    }

    /// Its face now: that of what it holds and of its frame.
    fn face(&self) -> (Face, WindowFrame) {
        (self.content.face(), self.frame)
    }

    /// The size it opens at and the least it is resized to, in points, at the zoom `zoom`: those of
    /// the chart ([`sizes`]), or what its frame needs when it is more.
    fn sizes(&self, zoom: f64, setup: (&Text, &Look)) -> ((f64, f64), (f64, f64)) {
        let (size, least) = sizes(self.kind, zoom);
        let needed = self.framed(|spec| self.frame.least(setup, spec, (0, 0)));
        let at = (zoom, setup.1);
        (no_smaller(size, needed, at), no_smaller(least, needed, at))
    }

    /// What its frame holds, given to `play`: its title; the column, the title of the page and the
    /// buttons of a new document; the words that explain the modules and the licences.
    fn framed<T>(&self, play: impl FnOnce(&FrameSpec<'_>) -> T) -> T {
        let language = self.language;
        let kind = match &self.content {
            Content::NewDocument { kind, .. } => Some(*kind),
            _ => None,
        };
        let help = match &self.content {
            Content::Modules { .. } => {
                [Label::ModulesIntro, Label::ModulesKeeps].map(|label| label.text(language))
            }
            Content::Licences { .. } => [Label::LicencesIntro.text(language), ""],
            Content::NewDocument { .. } | Content::About { .. } | Content::Projects(_) => ["", ""],
        };
        let button = |role, label: Label, kind, glyph| FootButton {
            role,
            words: label.text(language),
            glyph,
            kind,
        };
        let (neutral, primary) = (ButtonKind::Neutral, ButtonKind::Primary);
        let buttons = [
            button(FootRole::Cancel, Label::SetCancel, neutral, None),
            button(FootRole::Act, Label::NewDocumentCreate, primary, None),
            button(
                FootRole::Aside,
                Label::DocNewFolder,
                primary,
                Some(NEW_GLYPH),
            ),
        ];
        let on_projects = matches!(self.content, Content::Projects(_));
        let projects = ProjectsPage::foot(language);
        let foot = match kind {
            // A project has no place in a project: no folder to make.
            Some(kind) => Some(&buttons[..buttons.len() - usize::from(kind >= NEW_KIND_COUNT)]),
            None => on_projects.then_some(&projects[..]),
        };
        play(&FrameSpec {
            title: title(self.kind).text(language),
            column: foot.map(|_| ColumnSpec::default()),
            page: Some(PageSpec {
                title: kind.map_or("", |kind| page_of(kind).title.text(language)),
                actions: &[],
                help: &help,
            }),
            foot: foot.map(|buttons| FootSpec { note: "", buttons }),
        })
    }

    /// The bubble of what the pointer at `point` is over that waits for the engine, and where that
    /// lies: a greyed button of the foot of a new document says the engine has it not yet, a
    /// greyed switch of a module that the engine has not the module.
    fn tip(
        &self,
        room: Rect,
        (text, look): (&Text, &Look),
        point: (f32, f32),
    ) -> Option<(Rect, widgets::Tip<'static>)> {
        let (places, parts, heights) = self.laid((room, (text, look)));
        let (rect, why) = if let Content::Projects(page) = &self.content {
            page.why_greyed(look, (&places, &parts.projects), point)?
        } else if let Some(role) = WindowFrame::foot_at(&places, point) {
            let waits = self.frame.button(role).disabled();
            let why = match &self.content {
                Content::NewDocument { kind, name, .. }
                    if role == FootRole::Act && *kind >= NEW_KIND_COUNT =>
                {
                    new_project::fault(name.field.text())
                }
                _ => None,
            };
            let why = why.unwrap_or(Label::NotYet);
            (waits.then(|| places.button(role))?, why)
        } else if let Content::NewDocument {
            kind, templates, ..
        } = &self.content
        {
            let side = theme::px(theme::chart().template_tile, look.scale);
            let count = template_tiles(*kind, self.language, look.muted).1;
            let lay = (TileLay::Cards(side), count);
            let rect = templates.greyed_at((text, look), parts.list, lay, point)?;
            (rect, Label::NotYet)
        } else if let Content::Modules { shown, scroll, .. } = &self.content
            && parts.list.contains(point)
        {
            let switch = module_rows(parts.list, scroll.offset, shown, &heights)
                .map(|(_, row)| Toggle::at_end(look, row, look.scroll_room))
                .find(|switch| switch.contains(point))?;
            (switch, Label::RefusedModuleAbsent)
        } else {
            return None;
        };
        let tip = widgets::Tip {
            name: why.text(self.language),
            shortcut: "",
            explains: "",
        };
        Some((rect, tip))
    }

    /// The places of everything of it: laid out again only when what they follow changed
    /// ([`LaidFor`]), never at an event or an image otherwise.
    fn laid(&self, (room, setup): Room<'_>) -> Lay {
        let (text, look) = setup;
        let key = LaidFor::of((room.w, room.h), self.language, look, &self.content);
        self.laid.get(key, || {
            let places = self.framed(|spec| self.frame.places(setup, room, spec));
            let parts = self.parts(setup, places.content);
            let width = parts.list.w;
            let heights = std::array::from_fn(|place| self.module_height(text, look, place, width));
            (places, parts, heights)
        })
    }

    /// The places of what its page holds in `content`, worked out.
    fn parts(&self, (text, look): (&Text, &Look), content: Rect) -> PageParts {
        let language = self.language;
        let mut parts = PageParts::default();
        match &self.content {
            Content::Modules { .. } => {
                let (field, under) = content.split_top(look.control);
                parts.field = field;
                parts.list = under.split_top(look.gap).1;
            }
            Content::NewDocument { kind, scene, .. } => {
                let (to_field, between) = theme::chart().new_document_gaps;
                let px = |points| theme::px(points, look.scale);
                let (to_field, between) = (px(to_field), px(between));
                let caption = text.line_height(look.form_style);
                let project = *kind >= NEW_KIND_COUNT;
                let height = if project {
                    new_project::name_height(text, look)
                } else {
                    FileNameField::height(text, look)
                };
                let (field, _) = content.split_top(height);
                parts.field = field.split_top(FileNameField::height(text, look)).0;
                let templates_top = field.bottom() + between;
                // One line of cards, the name inside each.
                let tiles = px(theme::chart().template_tile);
                let mut top = templates_top;
                if !page_of(*kind).templates.is_empty() {
                    let at = templates_top + caption + to_field;
                    parts.list = Rect::new(content.x, at, content.w, tiles);
                    top = parts.list.bottom() + between;
                }
                let scene_top = top;
                // A sequence asks the scene it works with, between its templates and its place.
                if *kind == NEW_SEQUENCE {
                    let rounds = scene.rounds(language);
                    let height = RadioList::height(text, look, content.w, &rounds);
                    let at = scene_top + caption + to_field;
                    parts.scene = Rect::new(content.x, at, content.w, height);
                    top = parts.scene.bottom() + between;
                }
                parts.captions = [templates_top, scene_top, top];
                // Down to the foot: the path and the folders; a project has no place in a project, it
                // goes in a folder of the disk.
                let at = top + caption + to_field;
                if project {
                    parts.place = Rect::new(content.x, at, content.w, look.control);
                } else {
                    parts.folders =
                        Rect::new(content.x, at, content.w, (content.bottom() - at).max(0));
                }
            }
            Content::Licences { .. } => parts.list = licences_table(look, content),
            Content::About { version, .. } => {
                let words = about_words(language, version);
                parts.licences = AboutCard::button((text, look), content, &words);
            }
            Content::Projects(page) => {
                parts.projects = page.parts((text, look), content, language);
            }
        }
        parts
    }

    /// The height of the line of the module at `place` in a list `width` wide.
    fn module_height(&self, text: &Text, look: &Look, place: usize, width: i64) -> i64 {
        let Content::Modules { captions, .. } = &self.content else {
            return 0;
        };
        module_words(place, self.language, captions).map_or(0, |words| {
            widgets::ModuleLine::height(text, look, width, &words)
        })
    }

    /// The columns of the table of the licences.
    fn columns(&self, look: &Look) -> [Column<'static>; LICENCE_COLUMNS] {
        let px = |points| theme::px(points, look.scale);
        let [version, licence] = theme::chart().licence_columns;
        [
            Column {
                title: Label::ColumnName.text(self.language),
                width: 0,
                drops: 0,
                numeric: false,
            },
            Column {
                title: Label::ColumnVersion.text(self.language),
                width: px(version),
                drops: 1,
                numeric: false,
            },
            Column {
                title: Label::ColumnLicence.text(self.language),
                width: px(licence),
                drops: 0,
                numeric: false,
            },
        ]
    }

    /// The answers of the list of kinds of a new document: their glyph and their name.
    fn kinds(&self) -> [widgets::Answer<'static>; NEW_KIND_COUNT] {
        std::array::from_fn(|index| {
            let kind = page_of(index);
            (Some(kind.icon), kind.name.text(self.language))
        })
    }

    /// Lists its parts that are played ([`Self::stops`]), in the order Tab walks them.
    fn list_stops(&mut self, room: Room<'_>) {
        let mut stops = std::mem::take(&mut self.stops);
        stops.clear();
        self.add_stops(room, &mut stops);
        self.stops = stops;
    }

    /// Adds those parts to `stops`.
    fn add_stops(&self, room: Room<'_>, stops: &mut Vec<WindowStop>) {
        let look = room.1.1;
        let (places, parts, heights) = self.laid(room);
        let mut add = |id: StopId, role: StopRole, rect: Rect| {
            if rect.w > 0 && rect.h > 0 {
                stops.push(WindowStop {
                    id,
                    role,
                    rect,
                    enabled: true,
                    scrolls: false,
                });
            }
        };
        match &self.content {
            Content::Modules {
                shown,
                switches,
                scroll,
                ..
            } => {
                add(FIELD, StopRole::Field, parts.field);
                for (place, row) in module_rows(parts.list, scroll.offset, shown, &heights) {
                    stops.push(WindowStop {
                        id: StopId::new(SWITCHES, place),
                        role: StopRole::Switch,
                        rect: Toggle::at_end(look, row, look.scroll_room),
                        enabled: switches.get(place).is_some_and(|switch| !switch.disabled()),
                        scrolls: true,
                    });
                }
            }
            Content::NewDocument { .. } => {
                add(PROJECT, StopRole::Button, places.top);
                add(KINDS, StopRole::List, places.list);
                add(FIELD, StopRole::Field, parts.field);
                add(TEMPLATES, StopRole::List, parts.list);
                add(SCENE, StopRole::List, parts.scene);
                add(FOLDERS, StopRole::List, parts.folders);
                let (_, browse) = new_project::folder_parts(room.1, parts.place, self.language);
                add(BROWSE, StopRole::Button, browse);
            }
            Content::Licences { .. } => add(TABLE, StopRole::List, parts.list),
            Content::About { .. } => add(TO_LICENCES, StopRole::Button, parts.licences),
            Content::Projects(page) => page.stops(&places, &parts.projects, |stop| {
                stops.push(stop);
            }),
        }
        self.frame.foot_stops(&places, stops);
    }

    /// Its field typed in, if it has one.
    fn field(&mut self) -> Option<&mut TextField> {
        match &mut self.content {
            Content::Modules { search, .. } => Some(search),
            Content::NewDocument { name, .. } => Some(&mut name.field),
            Content::Projects(page) => Some(&mut page.search),
            Content::Licences { .. } | Content::About { .. } => None,
        }
    }

    /// Takes `event` in its room, the modules on as `modules` says: what it asks, if anything.
    fn take(&mut self, event: Event<'_>, room: Room<'_>, modules: &[bool]) -> Option<Asked> {
        let asked = self.take_event(event, room, modules);
        self.follow_foot();
        asked
    }

    /// `event` taken by the keys or by the parts ([`Self::take`]).
    fn take_event(&mut self, event: Event<'_>, room: Room<'_>, modules: &[bool]) -> Option<Asked> {
        if let Content::Projects(page) = &mut self.content
            && page.menu(self.language).is_some()
        {
            let asked = page.play_menu(event, None, self.language);
            // It has the keys and the wheel. A press away closes it, and still acts where it falls; the
            // window lets go of what it holds as without it.
            if matches!(event, Event::Key(..) | Event::Text(_) | Event::Wheel(..)) {
                return asked;
            }
        }
        if matches!(event, Event::Key(..) | Event::Text(_)) {
            return self.take_key(event, room, modules);
        }
        if let Event::Down(point, _) = event {
            // Tab goes on from what the pointer pressed.
            let (places, ..) = self.laid(room);
            self.list_stops(room);
            self.frame.pointed(&self.stops, &places, point);
        }
        self.play(event, room, modules)
    }

    /// Takes the key or the text `event`: Escape closes the window, which keeps nothing typed;
    /// Tab walks its parts, a field left validated; Space and Enter press the one the keys are
    /// on; the rest goes to that part.
    fn take_key(&mut self, event: Event<'_>, room: Room<'_>, modules: &[bool]) -> Option<Asked> {
        if matches!(event, Event::Key(Key::Escape, _)) {
            // Escape empties the search first; it never quits an editor without a project.
            if let Content::Projects(page) = &mut self.content
                && (page.empties_search() || page.alone())
            {
                return None;
            }
            return Some(self.closes());
        }
        self.list_stops(room);
        let typing = self.field().is_some_and(|field| field.is_editing());
        // Enter in the name, or on the templates, makes the project; on a button, it presses it.
        let on_page = typing || matches!(self.frame.at(), Some(FIELD | TEMPLATES));
        if on_page
            && matches!(event, Event::Key(Key::Enter, _))
            && let Some(asked) = self.creates()
        {
            return Some(asked);
        }
        match self.frame.key(event, &self.stops, typing) {
            WindowKey::Walk(backward) => {
                let from = if typing { Some(FIELD) } else { self.frame.at() };
                if typing {
                    // Validated by the Tab it takes.
                    let _ = self.play_at(FIELD, event, room, modules);
                }
                if let Some(next) = WindowFrame::next(&self.stops, from, backward) {
                    self.land(next, room);
                }
                None
            }
            WindowKey::Press(id) => self.press(id, room, modules),
            WindowKey::Close => Some(self.closes()),
            WindowKey::Passed => {
                let at = if typing { Some(FIELD) } else { self.frame.at() };
                self.play_at(at?, event, room, modules)
            }
        }
    }

    /// The keys go to the part `id`, scrolled into view; the field begins to be typed in, all its
    /// text selected.
    fn land(&mut self, id: StopId, room: Room<'_>) {
        self.frame.go_to(id);
        self.reveal(id, room);
        if id == FIELD
            && let Some(field) = self.field()
        {
            field.start_selected();
        }
    }

    /// Scrolls the list of the modules the least for the switch `id` to show; nothing for another
    /// part.
    fn reveal(&mut self, id: StopId, room: Room<'_>) {
        if id.group != SWITCHES {
            return;
        }
        let (_, parts, heights) = self.laid(room);
        if let Content::Modules { shown, scroll, .. } = &mut self.content {
            let before = shown.iter().take_while(|one| **one != id.item);
            let top: i64 = before.map(|one| heights[*one]).sum();
            let height = heights.get(id.item).copied().unwrap_or_default();
            scroll.offset = widgets::revealed((top, height), scroll.offset, parts.list.h);
        }
        self.list_stops(room);
    }

    /// Presses the part `id` as the pointer would, in its middle; the keys stay on it.
    fn press(&mut self, id: StopId, room: Room<'_>, modules: &[bool]) -> Option<Asked> {
        self.reveal(id, room);
        let stop = self.stops.iter().find(|stop| stop.id == id && stop.enabled);
        let point = stop?.rect.middle();
        let mut asked = None;
        for event in [
            Event::Move(point, Mods::NONE),
            Event::Down(point, Mods::NONE),
            Event::Up(point, Mods::NONE),
            widgets::pointer_gone(Mods::NONE),
        ] {
            let now = self.play(event, room, modules);
            asked = asked.or(now);
        }
        // A page of another kind opens in its name.
        if id != PROJECT {
            self.frame.go_to(id);
        }
        asked
    }

    /// Plays the part `id` as a command asks: pressed, or given `words` (the field typed whole, a
    /// line of a list by its words). What it asks; none when it has no such part to play, or none
    /// that takes those words.
    fn play_part(
        &mut self,
        part: (StopId, Option<&str>),
        room: Room<'_>,
        modules: &[bool],
    ) -> Option<Option<Asked>> {
        if let Content::Projects(page) = &mut self.content {
            page.close_menu();
        }
        let asked = self.play_named(part, room, modules);
        self.follow_foot();
        asked
    }

    /// The part `id` played as [`Self::play_part`] says.
    fn play_named(
        &mut self,
        (id, words): (StopId, Option<&str>),
        room: Room<'_>,
        modules: &[bool],
    ) -> Option<Option<Asked>> {
        self.list_stops(room);
        let stop = self
            .stops
            .iter()
            .find(|stop| stop.id == id && stop.enabled)?;
        let role = stop.role;
        let Some(words) = words else {
            if role.pressed_by_keys() {
                return Some(self.press(id, room, modules));
            }
            self.land(id, room);
            return Some(None);
        };
        if role == StopRole::Field {
            self.land(id, room);
            for event in [Event::Text(words), Event::Key(Key::Enter, Mods::NONE)] {
                let _ = self.play_at(id, event, room, modules);
            }
            return Some(None);
        }
        self.choose(id, words, room.1.1).then_some(None)
    }

    /// Chooses in the list `id` the line that says `words`: whether it has one.
    fn choose(&mut self, id: StopId, words: &str, look: &Look) -> bool {
        let language = self.language;
        if let Content::Projects(page) = &mut self.content {
            return page.choose(id, words, language);
        }
        if id == KINDS {
            let kind = self.kinds().iter().position(|(_, name)| *name == words);
            if let Some(kind) = kind {
                self.show_kind(kind);
            }
            return kind.is_some();
        }
        match &mut self.content {
            Content::NewDocument {
                kind, templates, ..
            } if id == TEMPLATES => {
                let count = ready_templates(*kind);
                let (tiles, _) = template_tiles(*kind, language, look.muted);
                let mut named = tiles.iter().take(count);
                let found = named.position(|tile| tile.title == words);
                templates.chosen = found.or(templates.chosen);
                found.is_some()
            }
            Content::NewDocument { scene, .. } if id == SCENE => {
                let rounds = scene.rounds(language);
                let found = rounds.iter().position(|(answer, _)| *answer == words);
                scene.linked = found.unwrap_or(scene.linked);
                found.is_some()
            }
            Content::NewDocument { places, .. } if id == FOLDERS => {
                // The deepest folder of that name among those shown.
                let found = (0..places.columns()).rev().find_map(|column| {
                    let mut lines = 0..places.count(column);
                    let line = lines.find(|line| places.folder(column, *line).2 == words)?;
                    Some((column, line))
                });
                if let Some((column, line)) = found {
                    places.choose(column, line);
                }
                found.is_some()
            }
            Content::NewDocument { page, .. } if id == BROWSE => {
                words.clone_into(&mut page.folder);
                page.refused = None;
                true
            }
            Content::Licences { table, order } => {
                let rows = Licences(order);
                let found = (0..rows.rows()).find(|row| rows.cell(*row, 0) == words);
                table.chosen = found.or(table.chosen);
                found.is_some()
            }
            _ => false,
        }
    }

    /// Shows the page of a new document at `index`, on its own name, template and folder.
    fn show_kind(&mut self, index: usize) {
        let Content::NewDocument {
            kind,
            name,
            templates,
            folders,
            places,
            scene,
            page: project,
            ..
        } = &mut self.content
        else {
            return;
        };
        *kind = index;
        project.refused = None;
        templates.ready = (index >= NEW_KIND_COUNT).then_some(new_project::READY);
        let page = page_of(index);
        templates.chosen = (!page.templates.is_empty()).then_some(page.first);
        name.field.set(&offered_name(index, self.language));
        places.go_home(page.folder);
        *folders = FolderColumns::default();
        // A sequence opens linked to the scene open.
        scene.linked = 0;
    }

    /// `event`, not a key, played by every part it may touch.
    fn play(&mut self, event: Event<'_>, room: Room<'_>, modules: &[bool]) -> Option<Asked> {
        let page = |content: &Content| match content {
            Content::NewDocument { kind, .. } => *kind,
            _ => 0,
        };
        let before = page(&self.content);
        let parts: &[StopId] = match &self.content {
            Content::Modules { .. } => &[FIELD, StopId::new(SWITCHES, 0)],
            Content::NewDocument { .. } => {
                &[PROJECT, KINDS, SCENE, FIELD, FOLDERS, TEMPLATES, BROWSE]
            }
            Content::Licences { .. } => &[TABLE],
            Content::About { .. } => &[TO_LICENCES],
            Content::Projects(_) => ProjectsPage::PARTS,
        };
        for part in parts {
            if let Some(asked) = self.play_at(*part, event, room, modules) {
                return Some(asked);
            }
            // Another page shown by a press: its name is typed in, the press is no one else's.
            if page(&self.content) != before {
                self.frame.begin_on(FIELD);
                if let Some(field) = self.field() {
                    field.start_selected();
                }
                return None;
            }
        }
        let (places, ..) = self.laid(room);
        let pressed = self.frame.event_foot(event, &places);
        if let Content::Projects(page) = &self.content {
            return page.foot_asks(pressed?);
        }
        if pressed == Some(FootRole::Act) {
            return self.creates();
        }
        // The engine makes no document and no folder yet: the two others wait.
        (pressed == Some(FootRole::Cancel)).then_some(Asked::Call(Action::Window(self.kind, false)))
    }

    /// `event` played by the part `id` (any switch for the switches): what it asks, if anything.
    fn play_at(
        &mut self,
        id: StopId,
        event: Event<'_>,
        room: Room<'_>,
        modules: &[bool],
    ) -> Option<Asked> {
        let (_, (text, look)) = room;
        let (window, parts, heights) = self.laid(room);
        let language = self.language;
        let kinds = self.kinds();
        let columns = self.columns(look);
        let mut shown_kind = None;
        match &mut self.content {
            Content::Modules {
                search,
                shown,
                switches,
                scroll,
                ..
            } => {
                if id == FIELD {
                    if field_takes(event)
                        && search.event(event, parts.field, look, text) == Intent::Edited
                    {
                        find_modules(shown, search.text(), language);
                        scroll.offset = 0;
                    }
                    return None;
                }
                let content: i64 = shown.iter().map(|place| heights[*place]).sum();
                let view = parts.list;
                scroll.event(event, look, view, content);
                for (place, row) in module_rows(view, scroll.offset, shown, &heights) {
                    let rect = Toggle::at_end(look, row, look.scroll_room);
                    let on = modules.get(place).copied().unwrap_or_default();
                    let Some(switch) = switches.get_mut(place) else {
                        continue;
                    };
                    let inside = !event.is_pointer() || pointer_in(event, view);
                    if inside && switch.event(event, rect, on) != Intent::None {
                        // Off, the modules on that need it go with it: asked first.
                        let along = dependents(place, modules);
                        if on && along.iter().any(|one| *one) {
                            return Some(Asked::Question(
                                off_question(place, along, language),
                                place,
                            ));
                        }
                        return Some(Asked::Call(Action::Module(u32::try_from(place).ok()?, !on)));
                    }
                }
            }
            Content::NewDocument {
                nav,
                kind,
                name,
                templates,
                folders,
                places,
                scene,
                project,
                page,
            } => match id {
                PROJECT => {
                    if project.event(event, window.top) == Intent::Pressed {
                        shown_kind = Some(NEW_KIND_COUNT);
                    }
                }
                KINDS => {
                    if let Intent::Chosen(index) =
                        nav.event(event, look, window.list, (&kinds, *kind))
                    {
                        shown_kind = Some(index);
                    }
                }
                SCENE if *kind == NEW_SEQUENCE => {
                    let SceneQuestion {
                        list,
                        linked,
                        words,
                    } = &mut **scene;
                    let rounds = scene_rounds(words, language);
                    if let Intent::Chosen(index) =
                        list.event(event, (text, look), parts.scene, (&rounds, *linked))
                    {
                        *linked = index;
                    }
                }
                FIELD if field_takes(event) => {
                    let extension = page_of(*kind).extension;
                    let taken = name.event(event, (text, look), parts.field, extension);
                    if taken == Intent::Edited {
                        page.refused = None;
                    }
                }
                BROWSE => {
                    let (_, button) =
                        new_project::folder_parts((text, look), parts.place, language);
                    if button.w > 0 && page.browse.event(event, button) == Intent::Pressed {
                        return Some(Asked::Project(ProjectAsk::Place));
                    }
                }
                FOLDERS if *kind < NEW_KIND_COUNT => {
                    if let Intent::ChosenIn(column, index) =
                        folders.event(event, (text, look), parts.folders, &**places)
                    {
                        places.choose(column, index);
                    }
                }
                TEMPLATES => {
                    let side = theme::px(theme::chart().template_tile, look.scale);
                    let count = template_tiles(*kind, language, look.muted).1;
                    let lay = (TileLay::Cards(side), count);
                    if let TileIntent::Choose(index, _) | TileIntent::Open(index) =
                        templates.event(event, (text, look), (parts.list, 0), lay)
                        && index < ready_templates(*kind)
                    {
                        templates.chosen = Some(index);
                    }
                }
                _ => {}
            },
            Content::Licences { table, order } => {
                let rows = Licences(order);
                if let TableIntent::Sort(sort) =
                    table.event(event, look, parts.list, (&columns, &rows))
                {
                    table.head.sort = sort;
                    sort_licences(order, &mut table.chosen, sort);
                }
            }
            Content::About { licences, .. } => {
                return (licences.event(event, parts.licences) == Intent::Pressed)
                    .then_some(Asked::Call(Action::Window(WindowKind::Licences, true)));
            }
            Content::Projects(page) => {
                let places = (&window, &parts.projects);
                return page.play_at((id, event), (text, look), places, language);
            }
        }
        if let Some(index) = shown_kind {
            self.show_kind(index);
        }
        None
    }

    /// What the pointer looks like over `point`: what the control under it says, the arrow
    /// elsewhere.
    fn cursor_at(&self, room: Room<'_>, point: (f32, f32)) -> Cursor {
        let (text, look) = room.1;
        let (window, parts, heights) = self.laid(room);
        if let Some(cursor) = self.frame.cursor_at(look, &window, point) {
            return cursor;
        }
        match &self.content {
            Content::Modules {
                search,
                shown,
                switches,
                scroll,
                ..
            } => {
                if parts.field.contains(point) {
                    return search.cursor();
                }
                if !parts.list.contains(point) {
                    return Cursor::Default;
                }
                for (place, row) in module_rows(parts.list, scroll.offset, shown, &heights) {
                    if Toggle::at_end(look, row, look.scroll_room).contains(point) {
                        return switches.get(place).map_or(Cursor::Default, Toggle::cursor);
                    }
                }
                Cursor::Default
            }
            Content::NewDocument {
                nav,
                kind,
                name,
                templates,
                folders,
                places,
                project,
                scene,
                page: new,
            } => {
                let page = page_of(*kind);
                if window.top.contains(point) {
                    project.cursor()
                } else if window.list.contains(point) {
                    nav.cursor_at(look, window.list, NEW_KIND_COUNT, point)
                } else if parts.field.contains(point) {
                    name.cursor((text, look), parts.field, (page.extension, point))
                } else if parts.list.contains(point) {
                    let side = theme::px(theme::chart().template_tile, look.scale);
                    let count = template_tiles(*kind, self.language, look.muted).1;
                    let lay = (TileLay::Cards(side), count);
                    templates.cursor_at((text, look), (parts.list, 0), lay, point)
                } else if parts.scene.contains(point) {
                    let rounds = scene.rounds(self.language);
                    RadioList::cursor_at((text, look), parts.scene, &rounds, point)
                } else if parts.folders.contains(point) {
                    folders.cursor((text, look), parts.folders, (&**places, point))
                } else if new_project::folder_parts((text, look), parts.place, self.language)
                    .1
                    .contains(point)
                {
                    new.browse.cursor()
                } else {
                    Cursor::Default
                }
            }
            Content::Licences { table, .. } if parts.list.contains(point) => table.cursor(),
            Content::About { .. } if parts.licences.contains(point) => Cursor::hand(false),
            Content::Licences { .. } | Content::About { .. } => Cursor::Default,
            Content::Projects(page) => page.cursor_at(look, (&window, &parts.projects), point),
        }
    }

    /// Draws it into `canvas`, the modules on as `modules` says.
    fn draw(&mut self, canvas: &mut Canvas, room: Room<'_>, modules: &[bool]) {
        let (bounds, (text, look)) = room;
        let (places_of, parts, heights) = self.laid(room);
        let tile_side = theme::px(theme::chart().template_tile, look.scale);
        let language = self.language;
        let kinds = self.kinds();
        let columns = self.columns(look);
        self.framed(|spec| {
            self.frame
                .draw(canvas, (text, look), bounds, (&places_of, spec));
        });
        match &mut self.content {
            Content::Modules {
                search,
                shown,
                switches,
                captions,
                scroll,
            } => {
                search.draw(
                    canvas,
                    text,
                    look,
                    parts.field,
                    Label::ModulesSearch.text(language),
                );
                let view = parts.list;
                if shown.is_empty() {
                    EmptyState::draw(
                        canvas,
                        text,
                        look,
                        view,
                        (Icon::Search, Label::ModulesNone.text(language), None),
                    );
                }
                let before = canvas.clip_to((view.x, view.y, view.w, view.h));
                // The rows go down: those over the view are passed, the first under it ends.
                for (place, row) in module_rows(view, scroll.offset, shown, &heights) {
                    if row.y > view.bottom() {
                        break;
                    }
                    if row.bottom() < view.y {
                        continue;
                    }
                    let words = module_words(place, language, captions);
                    if let (Some(words), Some(switch)) = (words, switches.get(place)) {
                        let on = modules.get(place).copied().unwrap_or_default();
                        widgets::ModuleLine::draw(canvas, (text, look), row, &words, (switch, on));
                    }
                }
                canvas.restore(before);
                let content: i64 = shown.iter().map(|place| heights[*place]).sum();
                scroll.draw(canvas, look, view, content);
            }
            Content::NewDocument {
                nav,
                kind,
                name,
                templates,
                folders,
                places,
                scene,
                project,
                page: new,
            } => {
                Button::draw_with(
                    canvas,
                    (text, look),
                    places_of.top,
                    (
                        Label::DocCreateProject.text(language),
                        PROJECT_BUTTON,
                        Some(NEW_GLYPH),
                    ),
                    project,
                );
                let tints: [Pixel; NEW_KIND_COUNT] =
                    std::array::from_fn(|one| page_of(one).tint.pixel());
                nav.draw_tinted(
                    canvas,
                    (text, look),
                    places_of.list,
                    (&kinds, *kind),
                    (&tints, &[]),
                );
                let page = page_of(*kind);
                let page_rect = places_of.content;
                let [templates_top, scene_top, place_top] = parts.captions;
                let caption = |canvas: &mut Canvas, top: i64, words: Label| {
                    widgets::draw_field_name(
                        canvas,
                        (text, look),
                        ((page_rect.x, top), page_rect.w),
                        words.text(language),
                    );
                };
                name.draw(
                    canvas,
                    (text, look),
                    parts.field,
                    (Label::FieldName.text(language), page.extension),
                );
                if !page.templates.is_empty() {
                    caption(canvas, templates_top, Label::DocTemplateField);
                    let (specs, tile_count) = template_tiles(*kind, language, look.muted);
                    templates.draw(
                        canvas,
                        (text, look),
                        (parts.list, 0),
                        (TileLay::Cards(tile_side), &specs[..tile_count]),
                        None,
                    );
                }
                if *kind == NEW_SEQUENCE {
                    caption(canvas, scene_top, Label::SequenceScene);
                    let rounds = scene.rounds(language);
                    let at = parts.scene;
                    scene
                        .list
                        .draw(canvas, (text, look), at, (&rounds, scene.linked));
                }
                caption(canvas, place_top, Label::DocFolderField);
                // A project has no place in a project: it goes in a folder of the disk.
                if *kind >= NEW_KIND_COUNT {
                    new.draw(
                        canvas,
                        (text, look),
                        (parts.field, parts.place),
                        (name.field.text(), language),
                    );
                } else {
                    folders.draw(
                        canvas,
                        (text, look),
                        parts.folders,
                        (
                            &**places,
                            places.path(),
                            (
                                Label::DocFolderEmpty.text(language),
                                Label::DocFolderReading.text(language),
                            ),
                        ),
                    );
                }
            }
            Content::Licences { table, order } => {
                table.draw(canvas, text, look, parts.list, (&columns, &Licences(order)));
            }
            Content::About { licences, version } => {
                let words = about_words(language, version);
                AboutCard::draw(canvas, (text, look), places_of.content, &words, licences);
            }
            Content::Projects(page) => {
                let places = (&places_of, &parts.projects);
                page.draw(canvas, (text, look), places, language);
            }
        }
        if self.frame.shown_at().is_some() {
            self.list_stops(room);
            let typing = self.field().is_some_and(|field| field.is_editing());
            self.frame
                .draw_keys(canvas, look, (&places_of, &self.stops, typing));
        }
    }

    /// Writes in `said` what it shows, the modules on as `modules` says.
    fn say(&mut self, said: &mut WindowSaid, room: Room<'_>, modules: &[bool]) {
        self.list_stops(room);
        self.framed(|spec| {
            let page = spec.page.unwrap_or_default();
            said.begin(spec.title, page.title, page.help);
        });
        for stop in &self.stops {
            let here = self.frame.at() == Some(stop.id);
            let (name, value) = self.part_words(stop.id, room.1.1);
            if stop.id.group == SWITCHES {
                let on = modules.get(stop.id.item).copied().unwrap_or_default();
                said.part_on(stop, here, name, on);
            } else {
                said.part(stop, here, ("", name)).push_str(value);
            }
            self.say_choices(stop.id, room.1.1, said);
        }
    }

    /// Adds to the part `id` of `said` the lines of its list ([`Self::choose`]); not those of the
    /// licences, which its table alone counts by the hundred.
    fn say_choices(&self, id: StopId, look: &Look, said: &mut WindowSaid) {
        if let Content::Projects(page) = &self.content {
            page.choices(id, self.language, |words| said.choice(words));
        }
        let Content::NewDocument {
            kind,
            places,
            scene,
            ..
        } = &self.content
        else {
            return;
        };
        match id {
            KINDS => {
                for (_, name) in self.kinds() {
                    said.choice(name);
                }
            }
            TEMPLATES => {
                let count = ready_templates(*kind);
                let (tiles, _) = template_tiles(*kind, self.language, look.muted);
                for tile in tiles.iter().take(count) {
                    said.choice(tile.title);
                }
            }
            SCENE => {
                for (words, _) in scene.rounds(self.language) {
                    said.choice(words);
                }
            }
            FOLDERS => {
                for column in 0..places.columns() {
                    for line in 0..places.count(column) {
                        said.choice(places.folder(column, line).2);
                    }
                }
            }
            _ => {}
        }
    }

    /// The name of the part `id` and what it holds, in words.
    fn part_words(&self, id: StopId, look: &Look) -> (&str, &str) {
        let language = self.language;
        if id.group == StopId::FOOT && !matches!(self.content, Content::Projects(_)) {
            let label = match FootRole::ALL.get(id.item) {
                Some(FootRole::Aside) => Label::DocNewFolder,
                Some(FootRole::Cancel) => Label::SetCancel,
                _ => Label::NewDocumentCreate,
            };
            return (label.text(language), "");
        }
        match &self.content {
            Content::Modules { search, .. } if id == FIELD => {
                (Label::ModulesSearch.text(language), search.text())
            }
            Content::Modules { .. } => {
                let module = MODULES.get(id.item);
                (module.map_or("", |module| module.name.text(language)), "")
            }
            Content::NewDocument {
                kind,
                name,
                templates,
                places,
                scene,
                page,
                ..
            } => match id {
                BROWSE => (Label::DocFolderField.text(language), page.folder.as_str()),
                PROJECT => (Label::DocCreateProject.text(language), ""),
                KINDS => {
                    let shown = NEW_KINDS.get(*kind);
                    let name = shown.map_or("", |kind| kind.name.text(language));
                    (Label::NewDocumentTitle.text(language), name)
                }
                FIELD => (Label::FieldName.text(language), name.field.text()),
                TEMPLATES => {
                    let (tiles, _) = template_tiles(*kind, language, look.muted);
                    let chosen = templates.chosen.and_then(|index| tiles.get(index));
                    let chosen = chosen.map_or("", |tile| tile.title);
                    (Label::DocTemplateField.text(language), chosen)
                }
                SCENE => {
                    let rounds = scene.rounds(language);
                    let chosen = rounds.get(scene.linked).map_or("", |(words, _)| *words);
                    (Label::SequenceScene.text(language), chosen)
                }
                _ => (Label::DocFolderField.text(language), places.path()),
            },
            Content::Licences { table, order } => {
                let chosen = table.chosen.and_then(|row| order.get(row));
                let line = chosen.and_then(|place| LICENCES.get(*place));
                let name = line.and_then(|line| line.first()).copied();
                (Label::Licences.text(language), name.unwrap_or_default())
            }
            Content::About { .. } => (Label::Licences.text(language), ""),
            Content::Projects(page) => page.part_words(id, language),
        }
    }
}

/// Puts in `shown` the places of the modules whose name or words in `language` hold `searched`,
/// letters of any case alike.
fn find_modules(shown: &mut Vec<usize>, searched: &str, language: Language) {
    shown.clear();
    shown.extend(MODULES.iter().enumerate().filter_map(|(place, module)| {
        let found = t3dd_controls::widgets::holds(module.name.text(language), searched)
            || t3dd_controls::widgets::holds(module.about.text(language), searched);
        found.then_some(place)
    }));
}

/// Sorts the rows of the licences `order` by `sort` (a column and its way; none, their own order),
/// the line `chosen` (a rank in `order`) staying on the licence it was on.
fn sort_licences(order: &mut [usize], chosen: &mut Option<usize>, sort: Option<(usize, Order)>) {
    let licence = chosen.and_then(|rank| order.get(rank).copied());
    order.sort_by(|a, b| match sort {
        Some((column, way)) => {
            let read = |place: &usize| {
                LICENCES
                    .get(*place)
                    .and_then(|line| line.get(column))
                    .copied()
                    .unwrap_or_default()
            };
            let ordering = read(a).cmp(read(b));
            if way == Order::Down {
                ordering.reverse()
            } else {
                ordering
            }
        }
        None => a.cmp(b),
    });
    *chosen = licence.and_then(|licence| order.iter().position(|place| *place == licence));
}

/// Whether the field typed in of a window takes `event`: all but the loss of the focus of the
/// window, after which it keeps the keys; the window back, it holds them again, all its text
/// selected (`docs/specs/P3-rendu-3d-editeur-et-personnages/009-editeur/009-editeur-sommaire-et-validation.md` 18.15).
fn field_takes(event: Event<'_>) -> bool {
    event != Event::FocusLost
}

/// Whether `event`, from the pointer, is inside `rect`.
fn pointer_in(event: Event<'_>, rect: Rect) -> bool {
    match event {
        Event::Down(point, _)
        | Event::Move(point, _)
        | Event::Up(point, _)
        | Event::Secondary(point, _)
        | Event::Wheel(point, _) => rect.contains(point),
        _ => true,
    }
}

/// The rows of the list of the modules at `view`, scrolled by `offset`: each place `shown`, in its
/// order, with its row, one under the other at the height `heights` gives it.
fn module_rows<'a>(
    view: Rect,
    offset: i64,
    shown: &'a [usize],
    heights: &'a [i64; MODULE_COUNT],
) -> impl Iterator<Item = (usize, Rect)> + 'a {
    shown.iter().scan(view.y - offset, move |y, &place| {
        let row = Rect::new(view.x, *y, view.w, heights[place]);
        *y = row.bottom();
        Some((place, row))
    })
}

/// The words of the line of the module at `place` in `language`: its name, its sentence, what it
/// requires and what requires it (`captions`); `None` past the modules.
fn module_words(
    place: usize,
    language: Language,
    captions: &[(String, String)],
) -> Option<widgets::ModuleWords<'_>> {
    let module = MODULES.get(place)?;
    let needs = captions
        .get(place)
        .map_or(("", ""), |(a, b)| (a.as_str(), b.as_str()));
    Some(widgets::ModuleWords {
        name: module.name.text(language),
        about: module.about.text(language),
        needs,
    })
}

#[cfg(test)]
mod tests {
    use super::{Action, Asked, Content, Event, Key, Mods, Rect, View, WindowSaid};
    use super::{BROWSE, FIELD, FOLDERS, KINDS, PROJECT, SCENE, TEMPLATES, TO_LICENCES};
    use super::{
        FolderTree, Language, Places, ProjectAsk, WindowKind, captions, named, snapshot_name,
    };
    use super::{FootRole, StopId, WindowPlaces};
    use super::{Label, NEW_KINDS, NEW_SEQUENCE, linked_words, scene_rounds};
    use crate::test_kit::until;
    use std::sync::atomic::{AtomicBool, Ordering};

    /// The window of the modules, its `search` and the places it shows, scrolled by `offset`: one
    /// switch, no caption.
    fn modules_window(search: super::TextField, shown: Vec<usize>, offset: i64) -> super::Content {
        let mut scroll = super::Scroller::default();
        scroll.offset = offset;
        super::Content::Modules {
            search,
            shown,
            switches: vec![super::Toggle::default(); 1],
            captions: Vec::new(),
            scroll,
        }
    }

    #[test]
    fn the_wheel_over_the_list_of_the_modules_shows_its_bar() {
        use super::Scroller;
        let look = crate::test_kit::look(1.0);
        let view = Rect::new(0, 0, 300, 100);
        let mut scroll = Scroller::default();
        scroll.event(Event::Tick(0), &look, view, 1000);
        let wheel = Event::Wheel((50.0, 50.0), 30.0);
        scroll.event(wheel, &look, view, 1000);
        assert_eq!(scroll.offset, 30);
        assert!(scroll.lingers(), "its bar shows a moment after the wheel");
        let far = Event::Wheel((50.0, 50.0), 1_000_000.0);
        scroll.event(far, &look, view, 1000);
        assert_eq!(scroll.offset, 900, "kept within its content");
    }

    #[test]
    fn time_passing_draws_a_window_again_only_when_its_bar_hides() {
        use super::{Column, LICENCES, Licences, Table, draws_again};
        let mut look = crate::test_kit::look(1.0);
        look.scroll_shown = t3dd_controls::widgets::ScrollShown::WhileScrolling;
        let linger = look.scroll_linger;
        // The head and two rows of the licences: they scroll.
        let rect = Rect::new(0, 0, 300, 3 * look.control);
        let columns = [Column {
            title: "Nom",
            width: 0,
            drops: 0,
            numeric: false,
        }];
        let mut content = Content::Licences {
            table: Table::default(),
            order: (0..LICENCES.len()).collect(),
        };
        let over = (50.0, (2 * look.control) as f32);
        let mut drawn = 0;
        for event in [
            Event::Tick(0),
            Event::Wheel(over, 30.0),
            Event::Tick(linger / 4),
            Event::Tick(linger / 2),
            Event::Tick(linger + 1),
            Event::Tick(2 * linger),
        ] {
            let before = content.face();
            if let Content::Licences { table, order } = &mut content {
                table.event(event, &look, rect, (&columns, &Licences(order)));
            }
            if draws_again(event, before, content.face()) {
                drawn += 1;
            }
        }
        assert_eq!(drawn, 2, "the wheel, then the bar hiding; nothing else");
    }

    /// The window `kind` as it opens, over the project of example, without a surface.
    fn view(kind: WindowKind) -> View {
        let reader = super::Reader {
            read: inside,
            wake: None,
        };
        let opened = (&sample_project(), crate::panels::SCENE_NAME, reader);
        let content = Content::open(kind, Language::French, opened);
        View::open(kind, Language::French, content)
    }

    /// The least size of a window follows its words: its title and what its frame holds show whole in
    /// each language, and what a new document needs differs from one to another. Faults posed: the
    /// language of the opening kept → the same room for all; the room of the title not counted → a
    /// title cut at the least size.
    #[test]
    fn the_least_size_of_a_window_follows_its_language() {
        let (text, look) = (crate::test_kit::text(1.0), crate::test_kit::look(1.0));
        let setup = (&text, &look);
        for kind in [
            WindowKind::Modules,
            WindowKind::NewDocument,
            WindowKind::Licences,
            WindowKind::About,
            WindowKind::Projects,
        ] {
            let mut view = view(kind);
            let needs = [Language::French, Language::English, Language::German].map(|language| {
                view.language = language;
                let needed = view.framed(|spec| view.frame.least(setup, spec, (0, 0)));
                let title = super::title(kind).text(language);
                let shown = text.width(t3dd_controls::text::Style::Title, title);
                assert!(
                    needed.0 >= shown + look.window_title_room,
                    "{kind:?}: {title}"
                );
                let least = view.sizes(1.0, setup).1;
                assert!(least.0 * look.scale >= needed.0 as f64, "{kind:?}");
                needed.0
            });
            if kind == WindowKind::NewDocument {
                assert!(needs.iter().any(|need| *need != needs[0]), "{needs:?}");
            }
        }
    }

    /// The window of a panel taken out is no smaller than its frame needs, its title whole in every
    /// language, and no smaller than its chart says. Fault posed: the size of the chart alone → a long
    /// title cut.
    #[test]
    fn the_window_of_a_panel_taken_out_shows_its_title_whole() {
        let (text, look) = (crate::test_kit::text(1.0), crate::test_kit::look(1.0));
        let chart = crate::theme::chart().panel_window_least;
        for panel in crate::session::PanelId::ALL {
            for language in Language::ALL {
                let shown = (panel, language);
                let least = crate::app::panel_window::least((&text, &look), 1.0, shown);
                let title = crate::command::panel_title(panel).text(language);
                let needed = text.width(t3dd_controls::text::Style::Title, title);
                let needed = (needed + look.window_title_room) as f64;
                assert!(least.0 * look.scale >= needed, "{panel:?}: {title}");
                assert!(least.0 >= chart.0 && least.1 >= chart.1, "{panel:?}");
            }
        }
    }

    /// The room of the windows of the tests, in pixels, at `scale`.
    fn room_at(scale: f64) -> Rect {
        let side = |points: f64| (points * scale).round() as i64;
        Rect::new(0, 0, side(1100.0), side(800.0))
    }

    #[test]
    fn the_greyed_new_folder_and_create_of_a_new_document_say_why_in_their_bubble() {
        let (text, look) = (crate::test_kit::loaded(), crate::test_kit::look(1.0));
        let (view, room) = (view(WindowKind::NewDocument), room_at(1.0));
        let (places, ..) = view.laid((room, (&text, &look)));
        let said = |point| view.tip(room, (&text, &look), point).map(|(rect, _)| rect);
        for role in [FootRole::Aside, FootRole::Act] {
            let button = places.button(role);
            assert!(button.w > 0, "{role:?} is drawn");
            assert_eq!(said(button.middle()), Some(button), "{role:?}");
        }
        assert_eq!(said(places.button(FootRole::Cancel).middle()), None);
        assert_eq!(said(places.content.middle()), None);
    }

    /// Every window has the same head, the same column, the same margins and the same foot, at two
    /// scales: the settings, each window of the editor, a panel taken out, the picker of a colour. A new
    /// window of the editor is given its parts here before this compiles; one opened elsewhere fails
    /// `every_window_of_the_editor_uses_the_one_frame`. Faults caught: a window that places one of its
    /// parts itself; the picker with margins of its own.
    #[test]
    fn every_window_has_the_same_head_column_margins_and_foot() {
        let (_turn, _host, session, _link) = crate::test_kit::opened_on_host(0);
        for scale in [1.0, 2.0] {
            let (text, look) = (crate::test_kit::text(scale), crate::test_kit::look(scale));
            let (room, setup) = (room_at(scale), (&text, &look));
            let language = (Language::French, &look, &text);
            let page = Some(crate::sample_data::PageId::Project);
            let settings = crate::config::Config::open(&session, language, room, page);
            let settings = *settings.places();
            let last = settings.button(FootRole::Act);
            let margin = room.right() - last.right();
            for kind in WindowKind::ALL {
                let places = view(kind).laid((room, setup)).0;
                let at = format!("{kind:?} at {scale}");
                assert_eq!(places.head, settings.head, "the head of {at}");
                assert_eq!(room.right() - places.content.right(), margin, "{at}");
                let (column, foot) = match kind {
                    WindowKind::NewDocument | WindowKind::Projects => (true, true),
                    WindowKind::Modules | WindowKind::Licences | WindowKind::About => {
                        (false, false)
                    }
                };
                if column {
                    assert_eq!(places.column, settings.column, "the column of {at}");
                    assert_eq!(places.top, settings.top, "the first line of {at}");
                    if kind == WindowKind::Projects {
                        // Its search takes the place of a title.
                        assert_eq!(places.content.x, settings.title.x, "the start of {at}");
                    } else {
                        assert_eq!(places.title.x, settings.title.x, "the title of {at}");
                        assert_eq!(places.title.y, settings.title.y, "the title of {at}");
                    }
                } else {
                    assert_eq!(places.column, Rect::default(), "no column in {at}");
                    assert_eq!(places.content.x, margin, "the start of {at}");
                }
                if foot {
                    assert_eq!(places.foot, settings.foot, "the foot of {at}");
                    let act = places.button(FootRole::Act);
                    assert_eq!(act.right(), last.right(), "the last button of {at}");
                    for role in [FootRole::Cancel, FootRole::Act] {
                        let button = places.button(role);
                        assert_eq!((button.y, button.h), (last.y, last.h), "{role:?} of {at}");
                    }
                } else {
                    assert_eq!(places.foot, Rect::default(), "no foot in {at}");
                }
            }
            for panel in crate::session::PanelId::ALL {
                let shown = (panel, Language::French);
                let places = crate::app::panel_window::places(setup, room, shown);
                let at = format!("{panel:?} taken out, at {scale}");
                assert_eq!(places.head, settings.head, "the head of {at}");
                // Its panel fills the rest, as in the main window.
                let under = room.bottom() - settings.head.bottom();
                let rest = Rect::new(room.x, settings.head.bottom(), room.w, under);
                assert_eq!(places.content, rest, "the room of {at}");
                let (column, foot) = (places.column, places.foot);
                assert_eq!((column, foot), <(Rect, Rect)>::default(), "{at}");
            }
            let (size, picker, [cancel, act]) = crate::picker::laid(setup);
            assert_eq!(picker.head.h, settings.head.h, "the picker at {scale}");
            assert_eq!(size.0 - act.right(), margin, "the picker at {scale}");
            assert_eq!(size.1 - act.bottom(), room.bottom() - last.bottom());
            assert_eq!((act.h, cancel.y, cancel.h), (last.h, act.y, last.h));
            // The settings have a button between the two: the space is that of two neighbours.
            let between = last.x - settings.button(FootRole::Apply).right();
            assert_eq!(act.x - cancel.right(), between, "the picker at {scale}");
        }
    }

    #[test]
    fn the_words_of_the_table_of_the_licences_start_at_the_margin_of_its_introduction() {
        let look = crate::test_kit::look(2.0);
        let body = super::Rect::new(64, 80, 900, 600);
        let table = super::licences_table(&look, body);
        // A cell writes its words past the space it keeps: those of the first column at the
        // margin of the introduction, written at the body's start; the last end at its end.
        assert_eq!(table.x + look.field_padding, body.x);
        assert_eq!(table.right() - look.field_padding, body.right());
        assert_eq!((table.y, table.bottom()), (body.y, body.bottom()));
    }

    /// Tab walks every part of a new document that is played, from its name where it opens, and
    /// comes back to it, all its text selected; Shift and Tab goes back; Tab with Command or Option
    /// walks nowhere; the buttons that wait for the engine are passed.
    #[test]
    fn tab_walks_the_parts_of_a_new_document_and_comes_back_to_its_name() {
        let (text, look) = (crate::test_kit::loaded(), crate::test_kit::look(1.0));
        let room = (room_at(1.0), (&text, &look));
        let mut view = view(WindowKind::NewDocument);
        let on = [false; super::MODULE_COUNT];
        let cancel = StopId::foot(FootRole::Cancel);
        let mut walk = |held: Mods, order: &[StopId]| {
            for id in order {
                assert!(view.take(Event::Key(Key::Tab, held), room, &on).is_none());
                assert_eq!(view.frame.at(), Some(*id), "{held:?}");
                let typed = view.field().is_some_and(|field| field.is_editing());
                assert_eq!(typed, *id == FIELD, "{id}");
            }
        };
        walk(
            Mods::NONE,
            &[TEMPLATES, FOLDERS, cancel, PROJECT, KINDS, FIELD],
        );
        walk(Mods::NONE.with_shift(true), &[KINDS, PROJECT, cancel]);
        walk(Mods::NONE, &[PROJECT, KINDS, FIELD]);
        for held in [Mods::NONE.with_command(true), Mods::NONE.with_alt(true)] {
            walk(held, &[FIELD]);
        }
    }

    /// Enter presses the button the keys are on, Escape closes any window: neither needs the
    /// pointer.
    #[test]
    fn the_keys_press_a_button_and_close_a_window() {
        let (text, look) = (crate::test_kit::loaded(), crate::test_kit::look(1.0));
        let room = (room_at(1.0), (&text, &look));
        let on = [false; super::MODULE_COUNT];
        let mut about = view(WindowKind::About);
        let _ = about.take(Event::Key(Key::Tab, Mods::NONE), room, &on);
        assert_eq!(about.frame.at(), Some(TO_LICENCES));
        assert_eq!(
            about.take(Event::Key(Key::Enter, Mods::NONE), room, &on),
            Some(Asked::Call(Action::Window(WindowKind::Licences, true)))
        );
        for kind in WindowKind::ALL {
            assert_eq!(
                view(kind).take(Event::Key(Key::Escape, Mods::NONE), room, &on),
                Some(Asked::Call(Action::Window(kind, false))),
                "{kind:?}"
            );
        }
    }

    /// The menu of a project leaves its window what is not of the menu: a press on a button closes the
    /// menu and presses the button; the focus lost closes it too, and the search keeps the keys, as
    /// without a menu. Faults posed: every event kept by the menu → the first click is lost; the menu
    /// left open → it keeps the keys of a window that is back.
    #[test]
    fn a_press_under_the_menu_of_a_project_still_acts_and_the_focus_lost_closes_it() {
        let (text, look) = (crate::test_kit::loaded(), crate::test_kit::look(1.0));
        let room = (room_at(1.0), (&text, &look));
        let on = [false; super::MODULE_COUNT];
        let mut view = view(WindowKind::Projects);
        let open = |view: &View| match &view.content {
            Content::Projects(page) => page.menu(Language::French).is_some(),
            _ => false,
        };
        if let Content::Projects(page) = &mut view.content {
            assert!(page.follow(&super::ProjectsShown {
                folders: vec!["/games/castle".to_owned()],
                example: true,
                alone: true,
            }));
        }
        let parts = view.laid(room).1.projects;
        let row = parts.list.y + look.control + look.control / 2;
        let row = Event::Secondary((parts.list.middle().0, row as f32), Mods::NONE);
        let click = |view: &mut View, point| {
            let _ = view.take(Event::Down(point, Mods::NONE), room, &on);
            view.take(Event::Up(point, Mods::NONE), room, &on)
        };
        let _ = view.take(row, room, &on);
        assert!(open(&view));
        let new = parts.buttons[super::projects::NEW].middle();
        assert_eq!(
            click(&mut view, new),
            Some(Asked::Project(ProjectAsk::New)),
            "the first click acts"
        );
        assert!(!open(&view), "and closes the menu");

        let types = |view: &mut View| view.field().is_some_and(|field| field.is_editing());
        let _ = click(&mut view, parts.search.middle());
        let _ = view.take(row, room, &on);
        assert!(open(&view) && types(&mut view));
        let _ = view.take(Event::FocusLost, room, &on);
        assert!(!open(&view) && types(&mut view));
    }

    /// A command reads every part of each window with its name, and plays it as the pointer does:
    /// the name typed whole, a kind and a template by their words; a part that waits for the
    /// engine and words that are no choice are refused.
    #[test]
    fn a_command_reads_and_plays_the_parts_of_the_windows() {
        let (text, look) = (crate::test_kit::loaded(), crate::test_kit::look(1.0));
        let room = (room_at(1.0), (&text, &look));
        let on = [false; super::MODULE_COUNT];
        let mut said = WindowSaid::default();
        for kind in WindowKind::ALL {
            let mut view = view(kind);
            view.say(&mut said, room, &on);
            assert_eq!(said.title, super::title(kind).text(Language::French));
            assert!(!said.parts().is_empty(), "{kind:?} has parts");
            for part in said.parts() {
                assert!(!part.name.is_empty(), "{kind:?}: {} has no name", part.id);
            }
        }
        let mut view = view(WindowKind::NewDocument);
        let sequence = NEW_KINDS[NEW_SEQUENCE].name.text(Language::French);
        assert!(view.play_part((KINDS, Some(sequence)), room, &on).is_some());
        assert!(view.play_part((FIELD, Some("Orbit")), room, &on).is_some());
        view.say(&mut said, room, &on);
        let held = |id: StopId| {
            let part = said.parts().iter().find(|part| part.id == id);
            part.map(|part| part.value.as_str())
        };
        assert_eq!(held(KINDS), Some(sequence));
        assert_eq!(held(FIELD), Some("Orbit"));
        assert!(held(SCENE).is_some(), "a sequence asks its scene");
        assert!(view.play_part((KINDS, Some("?")), room, &on).is_none());
        let create = StopId::foot(FootRole::Act);
        assert!(
            view.play_part((create, None), room, &on).is_none(),
            "it waits"
        );
        let cancel = StopId::foot(FootRole::Cancel);
        assert_eq!(
            view.play_part((cancel, None), room, &on),
            Some(Some(Asked::Call(Action::Window(
                WindowKind::NewDocument,
                false
            ))))
        );
    }

    /// The page of a new project makes one with the keys alone: it opens on its name, says why a name
    /// is refused, by its line and the bubble of the greyed button, and Enter asks the project, in
    /// the folder shown. The templates that place nothing yet are not chosen. One that was not made
    /// comes back as it was filled, with its reason, until something changes; Escape closes. Faults
    /// posed: a name with a slash asked → a project somewhere else than shown; the page emptied after
    /// a refusal → the name typed again.
    #[test]
    fn a_new_project_is_named_placed_and_asked_with_the_keys_alone() {
        let (text, look) = (crate::test_kit::loaded(), crate::test_kit::look(1.0));
        let room = (room_at(1.0), (&text, &look));
        let on = [false; super::MODULE_COUNT];
        let mut view = view(WindowKind::NewDocument);
        view.show_new_project(None);
        view.put_folder("/work".to_owned());
        assert_eq!(view.frame.at(), Some(FIELD));
        let create = StopId::foot(FootRole::Act);
        let enter = Event::Key(Key::Enter, Mods::NONE);
        for (name, why) in [
            ("", Label::ProjectNameEmpty),
            ("a/b", Label::ProjectNameCharacter),
            ("a\u{202e}b", Label::ProjectNameHidden),
            ("CON", Label::ProjectNameReserved),
            (".hidden", Label::ProjectNamePoint),
        ] {
            assert!(view.play_part((FIELD, Some(name)), room, &on).is_some());
            assert!(
                view.play_part((create, None), room, &on).is_none(),
                "{name}"
            );
            assert_eq!(view.take(enter, room, &on), None, "{name}");
            let (places, ..) = view.laid(room);
            let point = places.button(FootRole::Act).middle();
            let tip = view.tip(room.0, room.1, point).map(|(_, tip)| tip.name);
            assert_eq!(tip, Some(why.text(Language::French)), "{name}");
        }
        assert!(view.play_part((FIELD, Some("Castle")), room, &on).is_some());
        let asked = |name: &str, folder: &str| {
            Some(Asked::Project(ProjectAsk::Create {
                name: name.to_owned(),
                folder: folder.to_owned(),
            }))
        };
        assert_eq!(view.take(enter, room, &on), asked("Castle", "/work"));
        assert_eq!(
            view.play_part((create, None), room, &on),
            Some(asked("Castle", "/work"))
        );
        let browse = view.play_part((BROWSE, None), room, &on);
        assert_eq!(browse, Some(Some(Asked::Project(ProjectAsk::Place))));
        let base = Label::TemplateBasic.text(Language::French);
        assert!(
            view.play_part((TEMPLATES, Some(base)), room, &on).is_none(),
            "it places nothing yet"
        );
        let why = Label::RefusedProjectTaken;
        let filled = |why| Some(("Castle".to_owned(), "/other".to_owned(), why));
        view.show_new_project(filled(None));
        assert_eq!(view.take(enter, room, &on), asked("Castle", "/other"));
        view.show_new_project(filled(Some(why)));
        let refused = |view: &View| match &view.content {
            Content::NewDocument { page, .. } => page.refused,
            _ => None,
        };
        assert_eq!(refused(&view), Some(why));
        assert_eq!(view.take(enter, room, &on), asked("Castle", "/other"));
        view.put_folder("/work".to_owned());
        assert_eq!(refused(&view), None, "it may be free there");
        assert_eq!(
            view.take(Event::Key(Key::Escape, Mods::NONE), room, &on),
            Some(Asked::Call(Action::Window(WindowKind::NewDocument, false)))
        );
    }

    /// The folders a project is made with are those a new document opens on: each has its place from
    /// the start. Fault posed: a kind of document given another folder → its first document asks for
    /// a folder that is not there.
    #[test]
    fn a_project_made_has_the_folder_of_each_kind_of_document() {
        for kind in &NEW_KINDS {
            assert!(
                t3dd_project_settings::FOLDERS.contains(&kind.folder),
                "{}",
                kind.folder
            );
        }
    }

    #[test]
    fn the_button_that_makes_a_project_is_of_its_own_kind() {
        assert_eq!(
            super::PROJECT_BUTTON,
            t3dd_controls::widgets::ButtonKind::Project
        );
    }

    #[test]
    fn a_new_sequence_asks_the_scene_it_works_with_linked_to_the_one_open_or_none() {
        // The page that asks it is the sequence's.
        assert_eq!(NEW_KINDS[NEW_SEQUENCE].name, Label::DocumentSequence);
        for rank in 0..15 {
            let Some(language) = Language::from_rank(rank) else {
                panic!("15 languages");
            };
            let linked = linked_words(language, crate::panels::SCENE_NAME);
            assert!(
                linked.contains(crate::panels::SCENE_NAME) && !linked.contains("{}"),
                "{linked}"
            );
            let [open, none] = scene_rounds(&linked, language);
            assert_eq!(open.0, linked);
            assert_eq!(open.1, Label::SequenceSceneLinkedHelp.text(language));
            assert_eq!(none.0, Label::SequenceSceneNone.text(language));
            assert_eq!(none.1, Label::SequenceSceneNoneHelp.text(language));
        }
        assert_eq!(
            linked_words(Language::French, crate::panels::SCENE_NAME),
            "Liée à Main"
        );
    }

    /// The folders of a project of example, by the path of their folder: read only on the thread
    /// of the reader, never on the loop's.
    fn inside(path: &std::path::Path) -> Vec<String> {
        if std::thread::current().name() != Some(super::FOLDER_READER) {
            return vec!["read on the loop".to_owned()];
        }
        let folders: &[&str] = match path.to_string_lossy().as_ref() {
            "/sample-project/Materials" => &["Metals", "Woods"],
            "/sample-project/Materials/Metals" => &["Copper", "Steel"],
            "/sample-project/Materials/Metals/Steel" => &["Brushed"],
            _ => &[],
        };
        folders.iter().map(|name| (*name).to_owned()).collect()
    }

    /// The project of example.
    fn sample_project() -> crate::panels::Project {
        crate::panels::Project {
            name: "sample-project".to_owned(),
            root: std::path::PathBuf::from("/sample-project"),
            folders: vec!["Audio".to_owned(), "Materials".to_owned()],
            scenes: Vec::new(),
            revision: 0,
        }
    }

    /// The folders of the project of example, read by `inside`, the folder named `home` chosen.
    fn sample_places(home: &str) -> Places {
        let project = sample_project();
        let reader = super::Reader {
            read: inside,
            wake: None,
        };
        Places::reading(&project, home, reader)
    }

    /// Waits for the reading under way of `places` to come, as the loop takes it when woken.
    fn settle(places: &mut Places) {
        assert!(until(|| places.take_read()), "the folders read never came");
    }

    #[test]
    fn a_folder_chosen_is_read_off_the_loop_and_its_column_says_so_until_it_comes() {
        let mut places = sample_places("Materials");
        // Chosen at the opening: its column waits for its folders, which nothing reads here.
        assert_eq!((places.columns(), places.count(1)), (2, 0));
        assert!(places.reading(1) && !places.reading(0));
        settle(&mut places);
        assert_eq!(places.count(1), 2);
        assert_eq!(places.folder(1, 0).2, "Metals", "read off the loop");
        assert!(!places.reading(1));
        assert!(!places.take_read(), "nothing more to take");
        // Another folder chosen while one is read: the first reading is never taken.
        places.choose(1, 0);
        places.choose(1, 1);
        assert!(places.reading(2) && places.count(2) == 0);
        settle(&mut places);
        assert_eq!(places.count(2), 0, "what Woods holds, not Metals");
        assert!(!places.reading(2));
        // Another page while a folder is read: its column is gone, and so is its reading.
        places.choose(1, 0);
        places.go_home("Scripts");
        assert!(!places.reading(2) && !places.take_read() && places.columns() == 1);
    }

    /// The folders `logged` read: by which thread, which folder, and whether its reading ended.
    static LOGGED: std::sync::Mutex<Vec<(std::thread::ThreadId, String, bool)>> =
        std::sync::Mutex::new(Vec::new());

    /// Reads no folder, slowly in a folder named `Slow`, each reading written in [`LOGGED`].
    fn logged(path: &std::path::Path) -> Vec<String> {
        let name = path.to_string_lossy().into_owned();
        let log = |ended| {
            if let Ok(mut reads) = LOGGED.lock() {
                reads.push((std::thread::current().id(), name.clone(), ended));
            }
        };
        log(false);
        if path.ends_with("Slow") {
            std::thread::sleep(std::time::Duration::from_millis(100));
        }
        log(true);
        Vec::new()
    }

    /// What [`LOGGED`] holds now.
    fn reads() -> Vec<(std::thread::ThreadId, String, bool)> {
        LOGGED.lock().map(|reads| reads.clone()).unwrap_or_default()
    }

    /// Waits until [`LOGGED`] holds `count` entries.
    fn logged_up_to(count: usize) {
        assert!(
            until(|| reads().len() >= count),
            "the folders read never came"
        );
    }

    /// The folders of a window are read one at a time, off the loop; while one is read, only the
    /// last folder chosen is read next; the window closed, the reading ends alone, and nothing more
    /// is read.
    #[test]
    fn a_window_reads_only_the_last_folder_chosen_and_its_reading_ends_alone_at_its_closing() {
        let project = crate::panels::Project {
            name: "logged-project".to_owned(),
            root: std::path::PathBuf::from("/logged-project"),
            folders: ["Slow", "B", "C", "D"].map(str::to_owned).to_vec(),
            scenes: Vec::new(),
            revision: 0,
        };
        let reader = super::Reader {
            read: logged,
            wake: None,
        };
        let mut places = Places::reading(&project, "Slow", reader);
        logged_up_to(1);
        // While the slow folder is read, three others chosen: only the last is read after it.
        for index in 1..4 {
            places.choose(0, index);
        }
        settle(&mut places);
        let walked: Vec<(String, bool)> = reads()
            .into_iter()
            .map(|(_, name, ended)| (name, ended))
            .collect();
        let read = |name: &str, ended| (format!("/logged-project/{name}"), ended);
        assert_eq!(
            walked,
            [
                read("Slow", false),
                read("Slow", true),
                read("D", false),
                read("D", true)
            ],
            "B and C skipped"
        );
        let this = std::thread::current().id();
        assert!(
            reads().iter().all(|(thread, ..)| *thread != this),
            "off the loop"
        );
        // Closed while it reads: the closing does not wait, the reading ends alone.
        places.choose(0, 0);
        logged_up_to(5);
        drop(places);
        logged_up_to(6);
        assert_eq!(
            reads()
                .last()
                .map(|(_, name, ended)| (name.clone(), *ended)),
            Some(read("Slow", true))
        );
    }

    /// Whether the held folder answers: not until the test says so.
    static HELD_ANSWERS: std::sync::Mutex<bool> = std::sync::Mutex::new(false);
    /// Wakes the reading of the held folder once [`HELD_ANSWERS`] says it answers.
    static HELD_WOKEN: std::sync::Condvar = std::sync::Condvar::new();
    /// Whether the reading of the held folder started.
    static HELD_STARTED: AtomicBool = AtomicBool::new(false);
    /// Whether the thread that read the held folder ended.
    static HELD_THREAD_ENDED: AtomicBool = AtomicBool::new(false);

    /// Says, as the thread that holds it ends, that the thread that read the held folder ended.
    struct EndOfHeldThread;

    impl Drop for EndOfHeldThread {
        fn drop(&mut self) {
            HELD_THREAD_ENDED.store(true, Ordering::SeqCst);
        }
    }

    std::thread_local! {
        static END_OF_HELD_THREAD: EndOfHeldThread = const { EndOfHeldThread };
    }

    /// Reads no folder, as a share that does not answer: not until [`HELD_ANSWERS`] says so.
    fn held(_: &std::path::Path) -> Vec<String> {
        END_OF_HELD_THREAD.with(|_| ());
        HELD_STARTED.store(true, Ordering::SeqCst);
        if let Ok(answers) = HELD_ANSWERS.lock() {
            let _answered = HELD_WOKEN.wait_while(answers, |answers| !*answers);
        }
        Vec::new()
    }

    /// Lets the held folder answer.
    fn let_held_answer() {
        if let Ok(mut answers) = HELD_ANSWERS.lock() {
            *answers = true;
        }
        HELD_WOKEN.notify_all();
    }

    /// Closing the window while one of its folders never answers gives the hand back at once,
    /// never waiting for the folder; the thread that reads it ends alone once it answers.
    #[test]
    fn closing_while_a_folder_never_answers_gives_the_hand_back_at_once() {
        let project = crate::panels::Project {
            name: "held-project".to_owned(),
            root: std::path::PathBuf::from("/held-project"),
            folders: vec!["Held".to_owned()],
            scenes: Vec::new(),
            revision: 0,
        };
        let reader = super::Reader {
            read: held,
            wake: None,
        };
        let places = Places::reading(&project, "Held", reader);
        assert!(
            until(|| HELD_STARTED.load(Ordering::SeqCst)),
            "the held reading never came"
        );
        let (closed, closing) = std::sync::mpsc::channel();
        let closer = std::thread::spawn(move || {
            drop(places);
            let _ = closed.send(());
        });
        let given_back = closing.recv_timeout(std::time::Duration::from_secs(2));
        // Answered however the closing went, so that a closing that waits ends too.
        let_held_answer();
        assert!(closer.join().is_ok());
        assert!(given_back.is_ok(), "the closing waited for the folder");
        assert!(
            until(|| HELD_THREAD_ENDED.load(Ordering::SeqCst)),
            "the end of the thread that read the held folder never came"
        );
    }

    #[test]
    fn a_new_document_opens_on_the_folder_of_its_kind_and_each_folder_chosen_opens_its_own() {
        let mut places = sample_places("Materials");
        settle(&mut places);
        assert_eq!(places.chosen(0), Some(1), "its kind's folder chosen");
        assert_eq!(places.columns(), 2, "the folder chosen opens its column");
        assert_eq!(places.count(1), 2);
        assert_eq!(places.path(), "sample-project / Materials");
        // Written when the walk changes: read at each drawing with no allocation.
        let counted = allocation_counter::measure(|| assert!(!places.path().is_empty()));
        assert_eq!(counted.count_total, 0, "{counted:?}");
        places.choose(1, 0);
        settle(&mut places);
        assert_eq!(places.columns(), 3);
        assert_eq!(places.path(), "sample-project / Materials / Metals");
        // Deeper than two: each folder chosen opens its column, at any depth.
        assert_eq!(
            places.count(2),
            2,
            "the third column holds what Metals holds"
        );
        places.choose(2, 1);
        settle(&mut places);
        assert_eq!((places.columns(), places.count(3)), (4, 1));
        assert_eq!(places.folder(3, 0).2, "Brushed");
        assert_eq!(places.path(), "sample-project / Materials / Metals / Steel");
        // A folder higher up chosen drops every column past it.
        places.choose(1, 1);
        settle(&mut places);
        assert_eq!((places.columns(), places.count(2)), (3, 0));
        assert_eq!(places.chosen(2), None);
        assert_eq!(places.path(), "sample-project / Materials / Woods");
        places.choose(0, 0);
        settle(&mut places);
        assert_eq!((places.columns(), places.count(1)), (2, 0));
        assert_eq!(places.path(), "sample-project / Audio");
        // A kind whose folder the project does not hold opens on the project alone.
        places.go_home("Scripts");
        assert_eq!((places.columns(), places.path()), (1, "sample-project"));
    }

    #[test]
    fn each_window_is_named_on_the_command_line_by_its_snapshot() {
        for kind in WindowKind::ALL {
            assert_eq!(named(snapshot_name(kind)), Some(kind));
        }
        assert_eq!(named("settings"), None);
    }

    #[test]
    fn a_module_says_what_it_requires_and_what_requires_it() {
        let words = captions(Language::English);
        assert_eq!(words[5].0, "Requires: Landscape");
        assert_eq!(words[4].1, "Required by: Foliage");
        assert!(words[0].0.is_empty() && words[0].1.is_empty());
    }

    #[test]
    fn the_search_of_the_modules_given_the_focus_back_is_typed_over_whole() {
        use super::{FieldKind, TextField};
        let text = crate::test_kit::loaded();
        let look = crate::test_kit::look(1.0);
        let rect = Rect::new(0, 0, 300, look.control);
        let inside = (40.0, 10.0);
        let mut search = TextField::new(FieldKind::Search, "", 64);
        for event in [
            Event::Down(inside, Mods::NONE),
            Event::Up(inside, Mods::NONE),
            Event::Text("land"),
            // The window loses the focus (another application, an alert over it): the field
            // keeps the keys.
            Event::FocusLost,
        ] {
            if super::field_takes(event) {
                let _ = search.event(event, rect, &look, &text);
            }
        }
        let mut content = modules_window(search, Vec::new(), 0);
        // The alert of a module switched off closed: the window has the focus back.
        content.focus_back();
        let Content::Modules { search, .. } = &mut content else {
            panic!("the modules")
        };
        let _ = search.event(Event::Text("fol"), rect, &look, &text);
        assert_eq!(search.text(), "fol", "all of the search was selected");
    }

    /// A pointer moved over a window draws it again only when it changes the face of a control:
    /// over nothing, or within the button it was already over, nothing is drawn.
    #[test]
    fn a_pointer_moved_over_nothing_draws_no_window_again() {
        use super::{ButtonState, draws_again};
        let button = Rect::new(100, 100, 80, 24);
        let mut content = Content::About {
            licences: ButtonState::default(),
            version: String::new(),
        };
        let moved = |content: &mut Content, at: (f32, f32)| {
            let event = Event::Move(at, Mods::NONE);
            let before = content.face();
            if let Content::About { licences, .. } = content {
                let _ = licences.event(event, button);
            }
            draws_again(event, before, content.face())
        };
        assert!(!moved(&mut content, (10.0, 10.0)), "over nothing");
        assert!(!moved(&mut content, (20.0, 30.0)), "over nothing still");
        assert!(moved(&mut content, (110.0, 110.0)), "onto the button");
        assert!(!moved(&mut content, (120.0, 112.0)), "within the button");
        assert!(moved(&mut content, (10.0, 10.0)), "off the button");
        let face = content.face();
        let pressed = Event::Down((10.0, 10.0), Mods::NONE);
        assert!(draws_again(pressed, face, face), "a press draws again");
    }

    /// The thumb of the bar of the modules dragged scrolls the list as it moves: each move that
    /// scrolls draws the window again, before the button is let go.
    #[test]
    fn the_list_of_the_modules_follows_the_thumb_of_its_bar_while_it_is_dragged() {
        use super::draws_again;
        let look = crate::test_kit::look(1.0);
        let view = Rect::new(0, 0, 300, 200);
        let content = 2_000;
        let mut window = modules_window(
            super::TextField::new(super::FieldKind::Search, "", 64),
            Vec::new(),
            0,
        );
        let (_, width, _) = look.scroll_thumb;
        let x = (view.right() - look.scroll_inset - width / 2) as f32;
        let top = (view.y + look.scroll_inset) as f32;
        let mut moved = |event: Event<'_>| {
            let before = window.face();
            let Content::Modules { scroll, .. } = &mut window else {
                panic!("the modules")
            };
            let from = scroll.offset;
            scroll.event(event, &look, view, content);
            let scrolled = scroll.offset != from;
            (scrolled, draws_again(event, before, window.face()))
        };
        let _ = moved(Event::Down((x, top + 2.0), Mods::NONE));
        let _ = moved(Event::Move((x, top + 10.0), Mods::NONE));
        for down in [20.0, 40.0, 60.0] {
            let (scrolled, drawn) = moved(Event::Move((x, top + down), Mods::NONE));
            assert!(scrolled, "the thumb dragged to {down} scrolls");
            assert!(drawn, "the list scrolled to {down} is drawn again");
        }
    }

    /// A window lays its parts out again only when what they follow changed: the same size,
    /// language, zoom, bar of the system and page give back what was laid out, without measuring
    /// a word.
    #[test]
    fn a_window_lays_out_again_only_when_what_it_follows_changed() {
        use super::{ButtonState, Laid, LaidFor, MODULE_COUNT, PageParts};
        let laid = Laid::default();
        let about = Content::About {
            licences: ButtonState::default(),
            version: String::new(),
        };
        let mut look = crate::test_kit::look(2.0);
        look.window_bar = 56;
        let key = LaidFor::of((800, 600), Language::French, &look, &about);
        // Another screen, its bar of the system higher at the same zoom: laid out again.
        look.window_bar = 112;
        let taller = LaidFor::of((800, 600), Language::French, &look, &about);
        assert_ne!(key, taller, "the head as high as the system's bar");
        let mut works = 0;
        let mut lay = |height| {
            works += 1;
            (
                WindowPlaces::default(),
                PageParts::default(),
                [height; MODULE_COUNT],
            )
        };
        assert_eq!(laid.get(key, || lay(10)).2[0], 10);
        assert_eq!(laid.get(key, || lay(20)).2[0], 10, "kept");
        let wider = LaidFor {
            size: (900, 600),
            ..key
        };
        let english = LaidFor {
            language: Language::English,
            ..wider
        };
        assert_eq!(laid.get(wider, || lay(30)).2[0], 30);
        assert_eq!(laid.get(english, || lay(40)).2[0], 40);
        assert_eq!(laid.get(english, || lay(50)).2[0], 40, "kept");
        assert_eq!(works, 3);
    }

    /// Sorting the licences keeps the line chosen on the licence it was on, wherever it goes.
    #[test]
    fn a_licence_chosen_stays_chosen_when_the_table_is_sorted() {
        use super::{LICENCES, Order, sort_licences};
        let mut order: Vec<usize> = (0..LICENCES.len()).collect();
        assert!(order.len() > 2);
        let mut chosen = Some(1);
        let licence = order[1];
        for sort in [Some((0, Order::Down)), Some((2, Order::Up)), None] {
            sort_licences(&mut order, &mut chosen, sort);
            assert_eq!(chosen.map(|rank| order[rank]), Some(licence), "{sort:?}");
        }
        let mut none = None;
        sort_licences(&mut order, &mut none, Some((0, Order::Up)));
        assert_eq!(none, None);
    }

    /// The modules found by a search are those of the language of the window: changed, the list
    /// follows at once, the search and the list saying the same thing, back at its top as when
    /// the search is typed.
    #[test]
    fn the_modules_found_follow_the_language_of_the_window() {
        use super::{FieldKind, TextField, find_modules};
        let mut shown = Vec::new();
        find_modules(&mut shown, "paysage", Language::French);
        assert!(!shown.is_empty(), "found in French");
        let mut search = TextField::new(FieldKind::Search, "", 64);
        search.set("paysage");
        let mut content = modules_window(search, shown, 120);
        content.set_language(Language::English, crate::panels::SCENE_NAME);
        let Content::Modules { shown, scroll, .. } = &content else {
            panic!("the modules")
        };
        let mut english = Vec::new();
        find_modules(&mut english, "paysage", Language::English);
        assert_eq!(*shown, english, "found in English");
        assert!(shown.is_empty());
        assert_eq!(scroll.offset, 0, "the list back at its top");
    }

    /// At every zoom, a window opens at a size no smaller than the least it is resized to, and
    /// that least grows with the zoom as what it holds does.
    #[test]
    fn a_window_of_the_editor_opens_no_smaller_than_its_least_at_every_zoom() {
        use super::sizes;
        for kind in WindowKind::ALL {
            let (_, plain) = sizes(kind, 1.0);
            for zoom in [0.8, 1.0, 1.25, 1.5] {
                let (size, least) = sizes(kind, zoom);
                assert!(size.0 >= least.0 && size.1 >= least.1, "{kind:?} at {zoom}");
                let grown = (plain.0 * zoom, plain.1 * zoom);
                assert_eq!(least, grown, "{kind:?} at {zoom}");
            }
        }
    }

    /// The switches of the modules take no press while the engine has not the modules: nothing seems
    /// done. Fault posed: the switches made playable → a click turns one.
    #[test]
    fn the_switches_of_the_modules_take_no_press_while_the_engine_has_none_of_them() {
        use super::waiting_switches;
        let at = Rect::new(10, 10, 30, 18);
        let mut switches = waiting_switches();
        assert_eq!(switches.len(), super::MODULE_COUNT);
        for switch in &mut switches {
            for event in t3dd_controls::widgets::test_kit::click(at.middle()) {
                assert_eq!(switch.event(event, at, true), super::Intent::None);
            }
            assert_eq!(switch.cursor(), super::Cursor::NotAllowed);
        }
    }

    #[test]
    fn switching_a_module_off_takes_the_modules_on_that_need_it() {
        let on = [true; super::MODULE_COUNT];
        let along = super::dependents(4, &on);
        assert_eq!(along.iter().filter(|one| **one).count(), 1);
        assert!(along[5]);
        let mut off = on;
        off[5] = false;
        assert!(!super::dependents(4, &off).iter().any(|one| *one));
        let question = super::off_question(4, along, Language::English);
        assert_eq!(question.title, "Switch Landscape off?");
        assert_eq!(
            question.message,
            "The modules that need it will be switched off with it: Foliage."
        );
    }
}
