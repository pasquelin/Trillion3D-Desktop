//! The windows of the editor besides the main one and the settings (DEC-275): the modules of the
//! engine (Edit › Modules…), a new document (File › New…) and the licences (Help › Licences). Each
//! is a window of the system of its own ([`Pane::open`]), with the editor's head (`WindowHead`)
//! and the system's buttons of the window in it; it opens centred over the main window, asked
//! again it comes to the front, never a second one; its button of the system and Escape close it.
//! What it holds is made of the components alone: the legends, a search, the lines of a module
//! with their switch, a list of categories, a field, tiles, buttons, a table.
//!
//! A window draws only when what it shows changed; at rest it asks nothing. What it holds of
//! words (its captions) is written when it opens, never at an image.

use std::sync::mpsc::{Receiver, Sender, TryRecvError, channel};
use std::thread::JoinHandle;

use t3dd_metal_bridge::MainThreadMarker;
use winit::event_loop::{ActiveEventLoop, EventLoopProxy};
use winit::window::Window;

use crate::app::Wake;
use crate::asks::Question;
use crate::command::Action;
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
use t3dd_controls::canvas::{Canvas, Pixel};
use t3dd_controls::icons::Icon;
use t3dd_controls::text::Text;
use t3dd_controls::widgets::{
    self, AboutCard, AboutWords, Button, ButtonKind, ButtonState, Cells, Column, Cursor,
    EmptyState, Event, FieldFace, FieldKind, FileNameField, FolderColumns, FolderTree, Intent, Key,
    Look, NavList, Order, RadioList, Round, ScrollBar, Table, TableIntent, TextField, TileIntent,
    TileLay, TileSpec, Tiles, Toggle, WindowHead,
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

/// What reads the folders in a folder off the loop: on the thread of the window that reads
/// ([`ReaderThread`]), the disk may be slow or far; then it wakes the loop, which takes what it
/// read.
#[derive(Debug, Clone)]
struct Reader {
    /// What reads the folders in a folder: the disk's.
    read: fn(&std::path::Path) -> Vec<String>,
    /// What wakes the loop once a folder is read (none where no loop runs).
    wake: Option<EventLoopProxy<Wake>>,
}

/// The name of the thread that reads the folders in a folder.
const READER_THREAD: &str = "folder-reader";

/// A folder asked to the thread that reads: the number of the ask, and the folder's path.
type Ask = (u64, std::path::PathBuf);

/// The thread of a window that reads the folders in a folder, started at the first folder it
/// asks: where folders are asked, numbered, and where their folders come back with the number of
/// the ask. While it reads, only the last folder asked is read next, those before it skipped. It
/// ends once the window lets go of it, at the end of the folder it reads, without the window
/// waiting for it.
#[derive(Debug)]
struct ReaderThread {
    asks: Option<Sender<Ask>>,
    got: Receiver<(u64, Vec<String>)>,
    thread: Option<JoinHandle<()>>,
}

impl ReaderThread {
    /// Starts the thread that reads as `reader` says.
    fn start(reader: &Reader) -> std::io::Result<Self> {
        let (asks, asked) = channel::<Ask>();
        let (answers, got) = channel();
        let Reader { read, wake } = reader.clone();
        let thread = std::thread::Builder::new()
            .name(READER_THREAD.to_owned())
            .spawn(move || {
                // Until the window lets go of where folders are asked.
                while let Ok(mut ask) = asked.recv() {
                    // Only the last folder asked meanwhile: those before it were left already.
                    while let Ok(newer) = asked.try_recv() {
                        ask = newer;
                    }
                    let (number, path) = ask;
                    if answers.send((number, read(&path))).is_err() {
                        return;
                    }
                    if let Some(wake) = &wake {
                        let _ = wake.send_event(Wake::FoldersRead);
                    }
                }
            })?;
        Ok(Self {
            asks: Some(asks),
            got,
            thread: Some(thread),
        })
    }

    /// Asks it the folders of `ask`: whether it still reads.
    fn ask(&self, ask: Ask) -> bool {
        self.asks
            .as_ref()
            .is_some_and(|asks| asks.send(ask).is_ok())
    }
}

impl Drop for ReaderThread {
    /// Lets go of where folders are asked, and never waits for the thread: a folder on a slow or
    /// silent disk would hold the loop as long. The thread already ended is joined; the one still
    /// reading is let go, and ends alone at the end of its folder: where its folders come back is
    /// gone once this is, so it then reads no other folder asked and does not wake the loop; it
    /// holds nothing of the window.
    fn drop(&mut self) {
        self.asks = None;
        if let Some(thread) = self.thread.take()
            && thread.is_finished()
            && thread.join().is_err()
        {
            t3dd_base::say_error!("t3dd-editor: the reader of the folders stopped on an error");
        }
    }
}

/// A reading of the folders in a folder under way: the column it fills, and the number of its ask.
#[derive(Debug, Clone, Copy)]
struct Reading {
    column: usize,
    number: u64,
}

/// The folders of the project a new document goes to, walked as a browser in columns: the name of
/// the project and where it lies; the folders of each column (the project's, then those of each
/// folder chosen, read from the disk off the loop when it is chosen, at any depth); the folder
/// chosen in each column, the walk down to where the document goes; the thread that reads them,
/// one for the window, and the count of the folders asked to it; the reading under way, the last
/// column's, if its folders are not read yet.
#[derive(Debug)]
struct Places {
    project: String,
    root: std::path::PathBuf,
    columns: Vec<Vec<String>>,
    walk: Vec<usize>,
    /// Where a document goes, written when the walk changes: drawn as it is.
    path: String,
    reader: Reader,
    thread: Option<ReaderThread>,
    asked: u64,
    reading: Option<Reading>,
}

impl Places {
    /// The folders of `project`, read from the disk, the loop woken through `wake` once a folder
    /// is read; the folder named `home` chosen if it has one.
    fn new(project: &crate::panels::Project, home: &str, wake: &EventLoopProxy<Wake>) -> Self {
        let reader = Reader {
            read: crate::panels::folders_in,
            wake: Some(wake.clone()),
        };
        Self::reading(project, home, reader)
    }

    /// The folders of `project` that `reader` reads, the folder named `home` chosen if it has one.
    fn reading(project: &crate::panels::Project, home: &str, reader: Reader) -> Self {
        let mut places = Self {
            project: project.name.clone(),
            root: project.root.clone(),
            columns: vec![project.folders.clone()],
            walk: Vec::new(),
            path: String::new(),
            reader,
            thread: None,
            asked: 0,
            reading: None,
        };
        places.go_home(home);
        places
    }

    /// Asks the folders in `path` for `column` to the thread of the window that reads, started at
    /// the first folder asked. The reading under way before is forgotten: what it reads is never
    /// taken, and not even read if it was not started yet.
    fn read(&mut self, column: usize, path: std::path::PathBuf) {
        self.reading = None;
        if self.thread.is_none() {
            match ReaderThread::start(&self.reader) {
                Ok(thread) => self.thread = Some(thread),
                Err(error) => {
                    t3dd_base::say_error!("t3dd-editor: the folders of a folder: {error}");
                    return;
                }
            }
        }
        self.asked += 1;
        let number = self.asked;
        if self
            .thread
            .as_ref()
            .is_some_and(|thread| thread.ask((number, path)))
        {
            self.reading = Some(Reading { column, number });
        } else {
            // The thread stopped: let go, and started again at the next folder asked.
            self.thread = None;
        }
    }

    /// Takes the folders of the reading under way, if they are read: whether the columns changed.
    /// The folders of a reading forgotten since are dropped.
    fn take_read(&mut self) -> bool {
        let Some(thread) = &self.thread else {
            return false;
        };
        let mut taken = false;
        loop {
            match thread.got.try_recv() {
                Ok((number, read)) => {
                    if let Some(reading) = self.reading
                        && reading.number == number
                    {
                        if let Some(column) = self.columns.get_mut(reading.column) {
                            *column = read;
                        }
                        self.reading = None;
                        taken = true;
                    }
                }
                Err(TryRecvError::Empty) => return taken,
                // The thread stopped: the column under way says it is empty.
                Err(TryRecvError::Disconnected) => {
                    let stopped = self.reading.take().is_some();
                    self.thread = None;
                    return taken || stopped;
                }
            }
        }
    }

    /// Chooses the folder named `home` of the first column, if it has one.
    fn go_home(&mut self, home: &str) {
        self.walk.clear();
        self.columns.truncate(1);
        self.reading = None;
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
        offset: i64,
        bar: ScrollBar,
    },
    NewDocument {
        nav: NavList,
        /// The page shown: a kind by its place in [`NEW_KINDS`], or past them a project.
        kind: usize,
        name: FileNameField,
        templates: Tiles,
        /// The folders of the project in columns, the folders chosen, and whether the keys go to
        /// them (pressed last).
        folders: FolderColumns,
        /// Made with the window: kept off the other kinds of windows.
        places: Box<Places>,
        walking: bool,
        /// The scene a new sequence works with (made with the window: kept off the other kinds
        /// of windows).
        scene: Box<SceneQuestion>,
        /// The button that makes a project.
        project: ButtonState,
        /// The buttons of the foot: a new folder, cancel, create.
        buttons: [ButtonState; FOOT_BUTTONS],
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
}

/// What a pointer moved may change of what a window shows: the face of each of its controls (the
/// one under the pointer, a press or a selection dragged). Two equal faces draw the same.
#[derive(Debug, Clone, Copy, PartialEq)]
enum Face {
    Modules {
        search: FieldFace,
        switches: [Toggle; MODULE_COUNT],
        /// The scroll of the list: a thumb dragged moves it, the bar's face unchanged.
        offset: i64,
        bar: ScrollBar,
    },
    NewDocument {
        nav: NavList,
        name: FieldFace,
        templates: Tiles,
        scene: RadioList,
        project: ButtonState,
        buttons: [ButtonState; FOOT_BUTTONS],
    },
    Licences(Table),
    About(ButtonState),
}

/// Whether a window that took `event` draws again, its face `before` it and `after`: a pointer
/// moved or time passing (a bar due to hide) only when the face of a control changed; anything
/// else (a press, a key, the wheel) always.
fn draws_again(event: Event<'_>, before: Face, after: Face) -> bool {
    !matches!(event, Event::Move(..) | Event::Tick(_)) || before != after
}

impl Content {
    /// Its face now: what a pointer moved may change of what it shows. No allocation.
    fn face(&self) -> Face {
        match self {
            Self::Modules {
                search,
                switches,
                offset,
                bar,
                ..
            } => Face::Modules {
                search: search.face(),
                switches: std::array::from_fn(|place| {
                    switches.get(place).copied().unwrap_or_default()
                }),
                offset: *offset,
                bar: *bar,
            },
            Self::NewDocument {
                nav,
                name,
                templates,
                scene,
                project,
                buttons,
                ..
            } => Face::NewDocument {
                nav: *nav,
                name: name.field.face(),
                templates: *templates,
                scene: scene.list,
                project: *project,
                buttons: *buttons,
            },
            Self::Licences { table, .. } => Face::Licences(*table),
            Self::About { licences, .. } => Face::About(*licences),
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
                offset,
                ..
            } => {
                *kept = captions(language);
                // Other modules found: the list back at its top, as when the search is typed.
                find_modules(shown, search.text(), language);
                *offset = 0;
            }
            Self::NewDocument { .. } => {
                self.scene_named(language, scene);
            }
            Self::About { version, .. } => *version = version_line(language),
            Self::Licences { .. } => {}
        }
    }

    /// Its field that held the keys keeps them, all its text selected.
    fn focus_back(&mut self) {
        match self {
            Self::Modules { search, .. } => search.focus_back(),
            Self::NewDocument { name, .. } => name.field.focus_back(),
            Self::Licences { .. } | Self::About { .. } => {}
        }
    }
}

/// A window of the editor open.
#[derive(Debug)]
pub(crate) struct EditorWindow {
    pub(crate) pane: Pane,
    pub(crate) kind: WindowKind,
    language: Language,
    /// The modules on as it last showed them.
    modules: [bool; MODULE_COUNT],
    content: Content,
    laid: Laid,
}

/// The title of the window `kind`.
fn title(kind: WindowKind) -> Label {
    match kind {
        WindowKind::Modules => Label::ModulesTitle,
        WindowKind::NewDocument => Label::NewDocumentTitle,
        WindowKind::Licences => Label::Licences,
        WindowKind::About => Label::MenuAbout,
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
    };
    let zoomed = |(width, height): (f64, f64)| (width * zoom, height * zoom);
    (zoomed(size), zoomed(least))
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

/// Where the table of the licences lies in the `body` of its window, from `top` down: its words
/// at the one margin of the window, that of its introduction above, its grounds (its head, a row
/// chosen) reaching past them into the margin by the space a cell keeps before its words, at each
/// end.
fn licences_table(look: &Look, body: Rect, top: i64) -> Rect {
    let pad = look.field_padding;
    Rect::new(
        body.x - pad,
        top,
        body.w + crate::numbers::TWICE * pad,
        (body.bottom() - top).max(0),
    )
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

/// The places of the parts of a window, in the pixels of its content.
#[derive(Debug, Clone, Copy, Default)]
struct Layout {
    /// The head.
    head: Rect,
    /// The room under the head, inside its padding.
    body: Rect,
    /// The search (the modules), the name of the file with its caption (a new document).
    field: Rect,
    /// The list (the modules, the licences, the tiles of the templates).
    list: Rect,
    /// The list of the kinds (a new document).
    nav: Rect,
    /// The button that makes a project, over the list of the kinds (a new document).
    project: Rect,
    /// The tops of the captions of the templates, of the scene and of the place (a new document).
    captions: [i64; NEW_CAPTIONS],
    /// The answers of the scene a new sequence works with; none on another page.
    scene: Rect,
    /// The path and the folders in columns under it (a new document).
    folders: Rect,
    /// The buttons of the foot, by their places: a new folder, cancel, create (a new document).
    buttons: [Rect; FOOT_BUTTONS],
}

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
struct Laid(std::cell::Cell<Option<(LaidFor, Layout, [i64; MODULE_COUNT])>>);

impl Laid {
    /// Those laid out for `key`: the ones kept, or those `lay` works out when they were laid out
    /// for something else.
    fn get(
        &self,
        key: LaidFor,
        lay: impl FnOnce() -> (Layout, [i64; MODULE_COUNT]),
    ) -> (Layout, [i64; MODULE_COUNT]) {
        if let Some((kept, layout, heights)) = self.0.get()
            && kept == key
        {
            return (layout, heights);
        }
        let (layout, heights) = lay();
        self.0.set(Some((key, layout, heights)));
        (layout, heights)
    }
}

/// Fixed (structure): the place of the button « New folder » of the foot of a new document.
const NEW_FOLDER: usize = 0;
/// Fixed (structure): the place of the button « Cancel » of the foot of a new document.
const CANCEL: usize = 1;

/// Fixed (structure): the buttons of the foot of a window: a new folder, cancel, and the one that
/// acts.
const FOOT_BUTTONS: usize = 3;

/// Fixed (structure): the captions of a new document: over the templates, over the scene, over
/// the place.
const NEW_CAPTIONS: usize = 3;

/// Fixed (structure): the answers of a question: the one that keeps, the one that acts.
const ROUNDS: usize = 2;

/// Fixed (structure): the columns of the window of the licences: the name, the licence, the words.
const LICENCE_COLUMNS: usize = 3;

/// The states of the buttons of the foot of a new document at its opening: the engine makes no
/// document, no project and no folder yet, so the new folder and create wait; cancel plays.
fn foot_states() -> [ButtonState; FOOT_BUTTONS] {
    let waiting = || {
        let mut state = ButtonState::default();
        state.set_disabled(true);
        state
    };
    [waiting(), ButtonState::default(), waiting()]
}

/// The greyed button of the foot of a new document on the page `kind` at `point`, among those
/// at `rects` in `states`: the one whose bubble says why it waits. A project has no folder to
/// make: its button is not drawn then.
fn waiting_at(
    kind: usize,
    (rects, states): (&[Rect; FOOT_BUTTONS], &[ButtonState; FOOT_BUTTONS]),
    point: (f32, f32),
) -> Option<Rect> {
    (0..)
        .zip(rects.iter().zip(states))
        .find(|(index, (rect, state))| {
            let drawn = kind < NEW_KIND_COUNT || *index != NEW_FOLDER;
            drawn && state.disabled() && rect.contains(point)
        })
        .map(|(_, (rect, _))| *rect)
}

/// The page of a new document at `kind`: one of its kinds, or past them the page of a project.
fn page_of(kind: usize) -> &'static NewKind {
    NEW_KINDS.get(kind).unwrap_or(&NEW_PROJECT)
}

/// The page a window shows, if it is a new document's; a project's otherwise.
fn page_of_window(content: &Content) -> &'static NewKind {
    match content {
        Content::NewDocument { kind, .. } => page_of(*kind),
        _ => &NEW_PROJECT,
    }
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
    /// (what the editor read of the system).
    pub(crate) fn open(
        (event_loop, gpu): (&ActiveEventLoop, &mut Gpu),
        (over, main): (&Window, MainThreadMarker),
        (kind, language, zoom): (WindowKind, Language, f64),
        (project, scene, wake, under): (&crate::panels::Project, &str, &EventLoopProxy<Wake>, bool),
    ) -> Result<Self, String> {
        let (size, least) = sizes(kind, zoom);
        let pane_kind = PaneKind::Window {
            title: title(kind).text(language),
            least: Some(least),
            under,
        };
        let pane = Pane::open(
            (event_loop, gpu),
            pane_kind,
            Place::Centred(over),
            size,
            main,
        )?;
        let content = match kind {
            WindowKind::Modules => Content::Modules {
                search: TextField::new(FieldKind::Search, "", FIELD_BYTES),
                shown: (0..MODULES.len()).collect(),
                switches: vec![Toggle::default(); MODULES.len()],
                captions: captions(language),
                offset: 0,
                bar: ScrollBar::default(),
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
                    places: Box::new(Places::new(project, page_of(kind).folder, wake)),
                    walking: false,
                    scene: Box::new(SceneQuestion::new(language, scene)),
                    project: ButtonState::default(),
                    buttons: foot_states(),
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
        };
        Ok(Self {
            pane,
            kind,
            language,
            modules: MODULES.map(|module| module.on),
            content,
            laid: Laid::default(),
        })
    }

    /// The bubble of what the pointer is over in it that waits for the engine, and where that
    /// lies: a greyed button of the foot of a new document says the engine has it not yet.
    pub(crate) fn tip(
        &self,
        (text, look): (&Text, &Look),
    ) -> Option<(Rect, widgets::Tip<'static>)> {
        let Content::NewDocument { kind, buttons, .. } = &self.content else {
            return None;
        };
        let (x, y) = self.pane.cursor?;
        let point = (x as f32, y as f32);
        let (layout, _) = self.laid(text, look);
        let rect = waiting_at(*kind, (&layout.buttons, buttons), point)?;
        let tip = widgets::Tip {
            name: Label::NotYet.text(self.language),
            shortcut: "",
            explains: "",
        };
        Some((rect, tip))
    }

    /// It got the focus back, after an alert or from another application: the field that held
    /// the keys keeps them, all its text selected (`docs/specs/P3-rendu-3d-editeur-et-personnages/009-editeur/009-editeur-sommaire-et-validation.md`, 18.15).
    pub(crate) fn focus_back(&mut self) {
        self.content.focus_back();
        self.pane.stale = true;
    }

    /// Whether one of its bars still shows a moment after a scroll: the host then arms their
    /// hiding.
    pub(crate) fn bars_linger(&self) -> bool {
        match &self.content {
            Content::Modules { bar, .. } => bar.lingers(),
            Content::NewDocument { nav, .. } => nav.lingers(),
            Content::Licences { table, .. } => table.lingers(),
            Content::About { .. } => false,
        }
    }

    /// Takes the folders read off the loop, if it reads some and they are read: drawn again then.
    pub(crate) fn take_read(&mut self) {
        if let Content::NewDocument { places, .. } = &mut self.content
            && places.take_read()
        {
            self.pane.stale = true;
        }
    }

    /// The modules on are now `modules`: drawn again if it shows them and they changed.
    pub(crate) fn follow(&mut self, modules: &[bool]) {
        if self.kind == WindowKind::Modules && self.modules.as_slice() != modules {
            for (kept, on) in self.modules.iter_mut().zip(modules) {
                *kept = *on;
            }
            self.pane.stale = true;
        }
    }

    /// The scene open is now named `scene`: the answer of the question of a new document that
    /// links to it says so. Off the images.
    pub(crate) fn scene_named(&mut self, scene: &str) {
        if self.content.scene_named(self.language, scene) {
            self.pane.stale = true;
        }
    }

    /// The words of the window in `language`, the scene open named `scene`: its title and its
    /// captions. Off the images.
    pub(crate) fn set_language(&mut self, language: Language, scene: &str) {
        if language == self.language {
            return;
        }
        self.language = language;
        self.pane.window.set_title(title(self.kind).text(language));
        self.content.set_language(language, scene);
        self.pane.stale = true;
    }

    /// The places of its parts in its window, and the height of the line of each module (none
    /// but in the modules'): laid out again only when what they follow changed ([`LaidFor`]),
    /// never at an event or an image otherwise.
    fn laid(&self, text: &Text, look: &Look) -> (Layout, [i64; MODULE_COUNT]) {
        let bounds = self.pane.bounds();
        let key = LaidFor::of((bounds.w, bounds.h), self.language, look, &self.content);
        self.laid.get(key, || {
            let layout = self.layout(text, look);
            let width = layout.list.w;
            let heights = std::array::from_fn(|place| self.module_height(text, look, place, width));
            (layout, heights)
        })
    }

    /// The places of its parts in its window, worked out.
    fn layout(&self, text: &Text, look: &Look) -> Layout {
        let language = self.language;
        // The content of its window, from its top left corner.
        let bounds = self.pane.bounds();
        let (head, rest) = bounds.split_top(WindowHead::WINDOW.height(look));
        // The same margin on every side of what it holds, under the bar of its title.
        let pad = look.dialog_padding;
        let body = rest.inset(pad);
        let mut layout = Layout {
            head,
            body,
            ..Layout::default()
        };
        match self.kind {
            WindowKind::Modules => {
                let mut y = body.y;
                for words in [Label::ModulesIntro, Label::ModulesKeeps] {
                    y +=
                        widgets::legend_height(text, look, body.w, words.text(language)) + look.gap;
                }
                let (_, under) = body.split_top(y - body.y);
                let (field, under) = under.split_top(look.control);
                layout.field = field;
                layout.list = under.split_top(look.gap).1;
            }
            WindowKind::NewDocument => {
                let px = |points| theme::px(points, look.scale);
                let (above, under_button, under_title, to_field, between) =
                    theme::chart().new_document_gaps;
                let (above, under_button, under_title, to_field, between) = (
                    px(above),
                    px(under_button),
                    px(under_title),
                    px(to_field),
                    px(between),
                );
                // The column of the kinds: the button that makes a project, then the list.
                let (column, inset, _) = look.nav;
                layout.project = Rect::new(
                    crate::numbers::TWICE * inset,
                    head.bottom() + above,
                    (column - crate::numbers::QUADRUPLE * inset).max(0),
                    look.control,
                );
                let top = layout.project.bottom() + under_button - inset;
                layout.nav = Rect::new(inset, top, column - inset, (bounds.h - top).max(0));
                // The page: its title, the name, the templates, the place, then the foot.
                let x = column + pad + inset;
                let page = Rect::new(
                    x,
                    head.bottom() + above,
                    (bounds.w - x - pad - inset).max(0),
                    (bounds.h - head.h - above - pad).max(0),
                );
                layout.body = page;
                let caption = text.line_height(look.form_style);
                let name_top = page.y + widgets::page_title_height(text) + under_title;
                layout.field =
                    Rect::new(page.x, name_top, page.w, FileNameField::height(text, look));
                let templates_top = layout.field.bottom() + between;
                // One line of cards, the name inside each.
                let tiles = theme::px(theme::chart().template_tile, look.scale);
                layout.list = Rect::new(page.x, templates_top + caption + to_field, page.w, tiles);
                let scene_top = if page_of_window(&self.content).templates.is_empty() {
                    templates_top
                } else {
                    layout.list.bottom() + between
                };
                // A sequence asks the scene it works with, between its templates and its place.
                let place_top = match &self.content {
                    Content::NewDocument {
                        kind: NEW_SEQUENCE,
                        scene,
                        ..
                    } => {
                        let rounds = scene.rounds(language);
                        let top = scene_top + caption + to_field;
                        let height = RadioList::height(text, look, page.w, &rounds);
                        layout.scene = Rect::new(page.x, top, page.w, height);
                        layout.scene.bottom() + between
                    }
                    _ => scene_top,
                };
                let path_top = place_top + caption + to_field;
                layout.captions = [templates_top, scene_top, place_top];
                // Between the caption of the place and the foot: the path and the folders.
                let foot = page.bottom() - look.control;
                layout.folders = Rect::new(
                    page.x,
                    path_top,
                    page.w,
                    (foot - look.gap - path_top).max(0),
                );
                let width = |label: Label| Button::width(text, look, label.text(language));
                let create = width(Label::NewDocumentCreate);
                let create = Rect::new(page.right() - create, foot, create, look.control);
                let cancel = width(Label::SetCancel);
                let cancel = Rect::new(create.x - look.gap - cancel, foot, cancel, look.control);
                let folder = Button::width_with(
                    text,
                    look,
                    (Label::DocNewFolder.text(language), Some(NEW_GLYPH)),
                );
                let folder = Rect::new(page.x, foot, folder, look.control);
                layout.buttons = [folder, cancel, create];
            }
            WindowKind::Licences => {
                let words = Label::LicencesIntro.text(language);
                let top = body.y + widgets::legend_height(text, look, body.w, words) + look.gap;
                layout.list = licences_table(look, body, top);
            }
            WindowKind::About => {
                if let Content::About { version, .. } = &self.content {
                    let words = about_words(language, version);
                    layout.buttons[0] = AboutCard::button((text, look), body, &words);
                }
            }
        }
        layout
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

    /// Takes `event`, in the pixels of its window, the modules on as `modules` says: the action
    /// it asks, if any. It draws again only when what it shows may have changed.
    pub(crate) fn event(
        &mut self,
        event: Event<'_>,
        setup: (&Text, &Look),
        modules: &[bool],
    ) -> Option<Asked> {
        let before = self.content.face();
        let asked = self.take(event, setup, modules);
        if draws_again(event, before, self.content.face()) {
            self.pane.stale = true;
        }
        asked
    }

    /// Takes `event` as [`Self::event`] does, the drawing again left to it.
    fn take(
        &mut self,
        event: Event<'_>,
        (text, look): (&Text, &Look),
        modules: &[bool],
    ) -> Option<Asked> {
        if matches!(event, Event::Key(Key::Escape, _)) {
            return Some(Asked::Call(Action::Window(self.kind, false)));
        }
        let (layout, heights) = self.laid(text, look);
        let tile_side = theme::px(theme::chart().template_tile, look.scale);
        let language = self.language;
        let kinds = self.kinds();
        let columns = self.columns(look);
        match &mut self.content {
            Content::Modules {
                search,
                shown,
                switches,
                offset,
                bar,
                ..
            } => {
                if field_takes(event)
                    && search.event(event, layout.field, look, text) == Intent::Edited
                {
                    find_modules(shown, search.text(), language);
                    *offset = 0;
                }
                let content: i64 = shown.iter().map(|place| heights[*place]).sum();
                let view = layout.list;
                scroll_list(event, look, (view, content), (offset, bar));
                for (place, row) in module_rows(view, *offset, shown, &heights) {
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
                None
            }
            Content::NewDocument {
                nav,
                kind,
                name,
                templates,
                folders,
                places,
                walking,
                scene,
                project,
                buttons,
            } => {
                let mut shown = None;
                if project.event(event, layout.project) == Intent::Pressed {
                    shown = Some(NEW_KIND_COUNT);
                }
                if let Intent::Chosen(index) = nav.event(event, look, layout.nav, (&kinds, *kind)) {
                    shown = Some(index);
                }
                if let Some(index) = shown {
                    // Another page opens on its own name, template and folder.
                    *kind = index;
                    let page = page_of(index);
                    templates.chosen = (!page.templates.is_empty()).then_some(page.first);
                    name.field.set(&offered_name(index, language));
                    name.field.start_selected();
                    places.go_home(page.folder);
                    *folders = FolderColumns::default();
                    *walking = false;
                    // A sequence opens linked to the scene open.
                    scene.linked = 0;
                    return None;
                }
                // The scene of a sequence: a click on one of its answers chooses it.
                if *kind == NEW_SEQUENCE && event.is_pointer() {
                    let SceneQuestion {
                        list,
                        linked,
                        words,
                    } = &mut **scene;
                    let rounds = scene_rounds(words, language);
                    if let Intent::Chosen(index) =
                        list.event(event, (text, look), layout.scene, (&rounds, *linked))
                    {
                        *linked = index;
                    }
                }
                // The keys go to the folders once pressed there, to the name otherwise.
                let has_place = *kind < NEW_KIND_COUNT;
                if let Event::Down(point, _) = event {
                    *walking = has_place && layout.folders.contains(point);
                }
                let typed = matches!(event, Event::Key(..) | Event::Text(_));
                if !(*walking && typed) && field_takes(event) {
                    name.event(event, (text, look), layout.field, page_of(*kind).extension);
                }
                if tab_in_new_document(event, (walking, &mut name.field), has_place) {
                    return None;
                }
                if has_place
                    && (*walking || !typed)
                    && let Intent::ChosenIn(column, index) =
                        folders.event(event, (text, look), layout.folders, &**places)
                {
                    places.choose(column, index);
                }
                let lay = TileLay::Cards(tile_side);
                let count = template_tiles(*kind, language, look.muted).1;
                if let TileIntent::Choose(index, _) | TileIntent::Open(index) =
                    templates.event(event, (text, look), (layout.list, 0), (lay, count))
                    && index < page_of(*kind).templates.len()
                {
                    templates.chosen = Some(index);
                }
                for (index, (state, rect)) in buttons.iter_mut().zip(layout.buttons).enumerate() {
                    if state.event(event, rect) == Intent::Pressed && index == CANCEL {
                        return Some(Asked::Call(Action::Window(WindowKind::NewDocument, false)));
                    }
                }
                None
            }
            Content::Licences { table, order } => {
                let rows = Licences(order);
                if let TableIntent::Sort(sort) =
                    table.event(event, look, layout.list, (&columns, &rows))
                {
                    table.head.sort = sort;
                    sort_licences(order, &mut table.chosen, sort);
                }
                None
            }
            Content::About { licences, .. } => (licences.event(event, layout.buttons[0])
                == Intent::Pressed)
                .then_some(Asked::Call(Action::Window(WindowKind::Licences, true))),
        }
    }

    /// Scrolls the list so that `part` is in view, as the wheel would.
    #[cfg(feature = "self-test")]
    pub(crate) fn reveal(&mut self, (text, look): (&Text, &Look), part: Part) {
        let Part::Switch(place) = part else {
            return;
        };
        let (layout, heights) = self.laid(text, look);
        let view = layout.list;
        if let Content::Modules { shown, offset, .. } = &mut self.content {
            let mut top = 0;
            for one in shown.iter().copied() {
                if one == place {
                    let bottom = top + heights[one];
                    if top < *offset {
                        *offset = top;
                    } else if bottom > *offset + view.h {
                        *offset = bottom - view.h;
                    }
                    self.pane.stale = true;
                    return;
                }
                top += heights[one];
            }
        }
    }

    /// The middle of `part`, in the pixels of its window: where the self-test presses it.
    #[cfg(feature = "self-test")]
    pub(crate) fn middle_of(&self, (text, look): (&Text, &Look), part: Part) -> Option<(f32, f32)> {
        let (layout, heights) = self.laid(text, look);
        let rect = match (part, &self.content) {
            (Part::Switch(place), Content::Modules { shown, offset, .. }) => {
                let (_, row) = module_rows(layout.list, *offset, shown, &heights)
                    .find(|(one, _)| *one == place)?;
                Toggle::at_end(look, row, look.scroll_room)
            }
            (Part::Kind(index), Content::NewDocument { nav, .. }) => {
                nav.line_rect(look, layout.nav, (NEW_KIND_COUNT, index))
            }
            (Part::Cancel, Content::NewDocument { .. }) => layout.buttons[CANCEL],
            (Part::Project, Content::NewDocument { .. }) => layout.project,
            (
                Part::Folder(column, index),
                Content::NewDocument {
                    folders, places, ..
                },
            ) => folders.folder_rect((text, look), layout.folders, (&**places, column, index)),
            _ => return None,
        };
        Some(rect.middle())
    }

    /// What the pointer looks like over `point`, in the pixels of its window: what the control
    /// under it says, the arrow elsewhere.
    pub(crate) fn cursor_at(&self, (text, look): (&Text, &Look), point: (f32, f32)) -> Cursor {
        let (layout, heights) = self.laid(text, look);
        match &self.content {
            Content::Modules {
                search,
                shown,
                switches,
                offset,
                ..
            } => {
                if layout.field.contains(point) {
                    return search.cursor();
                }
                if !layout.list.contains(point) {
                    return Cursor::Default;
                }
                for (place, row) in module_rows(layout.list, *offset, shown, &heights) {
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
                buttons,
                scene,
                ..
            } => {
                let page = page_of(*kind);
                let has_place = *kind < NEW_KIND_COUNT;
                if *kind == NEW_SEQUENCE && layout.scene.contains(point) {
                    let rounds = scene.rounds(self.language);
                    return RadioList::cursor_at((text, look), layout.scene, &rounds, point);
                }
                if layout.project.contains(point) {
                    return project.cursor();
                }
                if layout.nav.contains(point) {
                    return nav.cursor_at(look, layout.nav, NEW_KIND_COUNT, point);
                }
                if layout.field.contains(point) {
                    return name.cursor((text, look), layout.field, (page.extension, point));
                }
                if !page.templates.is_empty() && layout.list.contains(point) {
                    let side = theme::px(theme::chart().template_tile, look.scale);
                    let count = template_tiles(*kind, self.language, look.muted).1;
                    let lay = (TileLay::Cards(side), count);
                    return templates.cursor_at((text, look), (layout.list, 0), lay, point);
                }
                if has_place && layout.folders.contains(point) {
                    return folders.cursor((text, look), layout.folders, (&**places, point));
                }
                buttons
                    .iter()
                    .zip(layout.buttons)
                    .enumerate()
                    .filter(|(index, _)| has_place || *index != NEW_FOLDER)
                    .find(|(_, (_, rect))| rect.contains(point))
                    .map_or(Cursor::Default, |(_, (state, _))| state.cursor())
            }
            Content::Licences { table, .. } => {
                if layout.list.contains(point) {
                    table.cursor()
                } else {
                    Cursor::Default
                }
            }
            Content::About { .. } => {
                if layout.buttons[0].contains(point) {
                    Cursor::hand(false)
                } else {
                    Cursor::Default
                }
            }
        }
    }

    /// The kind of document chosen, if the window is a new document's.
    #[cfg(feature = "self-test")]
    pub(crate) fn kind_chosen(&self) -> Option<usize> {
        match &self.content {
            Content::NewDocument { kind, .. } => Some(*kind),
            _ => None,
        }
    }

    /// The folder chosen in the first column of the place, if the window is a new document's
    /// and one is.
    #[cfg(feature = "self-test")]
    pub(crate) fn folder_chosen(&self) -> Option<usize> {
        match &self.content {
            Content::NewDocument { places, .. } => places.walk.first().copied(),
            _ => None,
        }
    }

    /// Draws it into its window, the modules on as `modules` says, and presents it.
    pub(crate) fn draw(
        &mut self,
        gpu: &mut Gpu,
        (text, look): (&Text, &Look),
        modules: &[bool],
        main: MainThreadMarker,
    ) -> Result<(), String> {
        self.pane.begin(gpu, main)?;
        let (layout, heights) = self.laid(text, look);
        let bounds = self.pane.bounds();
        let tile_side = theme::px(theme::chart().template_tile, look.scale);
        let language = self.language;
        let kinds = self.kinds();
        let columns = self.columns(look);
        let page = page_of_window(&self.content);
        let canvas = &mut self.pane.canvas;
        widgets::Ground::window(canvas, look, bounds);
        // The bar of its title is the system's, over the ground of its head.
        WindowHead::WINDOW.draw(
            canvas,
            (text, look),
            layout.head.w,
            title(self.kind).text(language),
        );
        match &mut self.content {
            Content::Modules {
                search,
                shown,
                switches,
                captions,
                offset,
                bar,
            } => {
                let mut y = layout.body.y;
                for words in [Label::ModulesIntro, Label::ModulesKeeps] {
                    let words = words.text(language);
                    widgets::draw_legend(
                        canvas,
                        text,
                        look,
                        ((layout.body.x, y), layout.body.w),
                        words,
                    );
                    y += widgets::legend_height(text, look, layout.body.w, words) + look.gap;
                }
                search.draw(
                    canvas,
                    text,
                    look,
                    layout.field,
                    Label::ModulesSearch.text(language),
                );
                let view = layout.list;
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
                for (place, row) in module_rows(view, *offset, shown, &heights) {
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
                bar.draw(canvas, look, view, (content as f64, *offset as f64));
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
                buttons,
                ..
            } => {
                Button::draw_with(
                    canvas,
                    (text, look),
                    layout.project,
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
                    layout.nav,
                    (&kinds, *kind),
                    (&tints, &[]),
                );
                let page_rect = layout.body;
                widgets::draw_page_title(
                    canvas,
                    (text, look),
                    ((page_rect.x, page_rect.y), page_rect.w),
                    page.title.text(language),
                );
                let [templates_top, scene_top, place_top] = layout.captions;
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
                    layout.field,
                    (Label::FieldName.text(language), page.extension),
                );
                if !page.templates.is_empty() {
                    caption(canvas, templates_top, Label::DocTemplateField);
                    let (specs, tile_count) = template_tiles(*kind, language, look.muted);
                    templates.draw(
                        canvas,
                        (text, look),
                        (layout.list, 0),
                        (TileLay::Cards(tile_side), &specs[..tile_count]),
                        None,
                    );
                }
                if *kind == NEW_SEQUENCE {
                    caption(canvas, scene_top, Label::SequenceScene);
                    let rounds = scene.rounds(language);
                    let at = layout.scene;
                    scene
                        .list
                        .draw(canvas, (text, look), at, (&rounds, scene.linked));
                }
                // A project has no place in a project.
                if *kind < NEW_KIND_COUNT {
                    caption(canvas, place_top, Label::DocFolderField);
                    folders.draw(
                        canvas,
                        (text, look),
                        layout.folders,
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
                let words = [
                    (
                        Label::DocNewFolder.text(language),
                        ButtonKind::Primary,
                        Some(NEW_GLYPH),
                    ),
                    (Label::SetCancel.text(language), ButtonKind::Neutral, None),
                    (
                        Label::NewDocumentCreate.text(language),
                        ButtonKind::Primary,
                        None,
                    ),
                ];
                for ((rect, words), state) in
                    layout.buttons.into_iter().zip(words).zip(buttons.iter())
                {
                    if *kind >= NEW_KIND_COUNT && rect == layout.buttons[NEW_FOLDER] {
                        continue;
                    }
                    Button::draw_with(canvas, (text, look), rect, words, state);
                }
            }
            Content::Licences { table, order } => {
                let words = Label::LicencesIntro.text(language);
                widgets::draw_legend(
                    canvas,
                    text,
                    look,
                    ((layout.body.x, layout.body.y), layout.body.w),
                    words,
                );
                table.draw(
                    canvas,
                    text,
                    look,
                    layout.list,
                    (&columns, &Licences(order)),
                );
            }
            Content::About { licences, version } => {
                let words = about_words(language, version);
                AboutCard::draw(canvas, (text, look), layout.body, &words, licences);
            }
        }
        self.pane.present(gpu)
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

/// Tab in the window of a new document, by the walk every window shares ([`widgets::tab_target`]):
/// the keys pass from the name to the folders, when its kind has some (`has_place`), or back to the
/// name, all its text selected; a project, with no folder, keeps them in its name, all its text
/// selected. The name left was validated by the Tab it took (`docs/specs/P3-rendu-3d-editeur-et-personnages/009-editeur/009-editeur-sommaire-et-validation.md`, 18.5).
///
/// Whether `event` was a Tab that walks ([`widgets::tab_way`]).
fn tab_in_new_document(
    event: Event<'_>,
    (walking, name): (&mut bool, &mut TextField),
    has_place: bool,
) -> bool {
    let Event::Key(key, mods) = event else {
        return false;
    };
    let Some(backward) = widgets::tab_way(key, mods) else {
        return false;
    };
    // The name first, then the folders, in one column: each known by whether the keys walk the
    // folders there.
    let places = [((0, 0), false), ((1, 0), true)];
    let mut places = places
        .into_iter()
        .filter(|(_, folders)| has_place || !folders)
        .map(|(place, folders)| (place, usize::from(folders)));
    let from = (i64::from(*walking), 0);
    *walking = widgets::tab_target(&mut places, Some(from), backward) == Some(usize::from(true));
    if !*walking {
        name.start_selected();
    }
    true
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

/// Takes `event` for a list at `view` of `content` pixels, scrolled by `offset` and its `bar`: the
/// wheel over it and the thumb of its bar, pressed or dragged, move `offset`.
fn scroll_list(
    event: Event<'_>,
    look: &Look,
    (view, content): (Rect, i64),
    (offset, bar): (&mut i64, &mut ScrollBar),
) {
    // The wheel too goes through the bar, which bounds the place and shows a moment after.
    if let Intent::Scrolled(place) = bar.event(event, look, view, (content as f64, *offset as f64))
    {
        *offset = place as i64;
    }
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
    use super::{FolderTree, Language, Places, WindowKind, captions, named, snapshot_name};
    use super::{Label, NEW_KINDS, NEW_SEQUENCE, linked_words, scene_rounds};
    use crate::test_kit::until;
    use std::sync::atomic::{AtomicBool, Ordering};

    /// The window of the modules, its `search` and the places it shows, scrolled by `offset`: one
    /// switch, no caption.
    fn modules_window(search: super::TextField, shown: Vec<usize>, offset: i64) -> super::Content {
        super::Content::Modules {
            search,
            shown,
            switches: vec![super::Toggle::default(); 1],
            captions: Vec::new(),
            offset,
            bar: super::ScrollBar::default(),
        }
    }

    #[test]
    fn the_wheel_over_the_list_of_the_modules_shows_its_bar() {
        use super::{Event, Rect, ScrollBar, scroll_list};
        let look = crate::test_kit::look(1.0);
        let view = Rect::new(0, 0, 300, 100);
        let (mut offset, mut bar) = (0, ScrollBar::default());
        scroll_list(Event::Tick(0), &look, (view, 1000), (&mut offset, &mut bar));
        let wheel = Event::Wheel((50.0, 50.0), 30.0);
        scroll_list(wheel, &look, (view, 1000), (&mut offset, &mut bar));
        assert_eq!(offset, 30);
        assert!(bar.lingers(), "its bar shows a moment after the wheel");
        let far = Event::Wheel((50.0, 50.0), 1_000_000.0);
        scroll_list(far, &look, (view, 1000), (&mut offset, &mut bar));
        assert_eq!(offset, 900, "kept within its content");
    }

    #[test]
    fn time_passing_draws_a_window_again_only_when_its_bar_hides() {
        use super::{Column, Content, Event, LICENCES, Licences, Rect, Table, draws_again};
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

    #[test]
    fn the_greyed_new_folder_and_create_of_a_new_document_say_why_in_their_bubble() {
        use super::{NEW_KIND_COUNT, Rect, foot_states, waiting_at};
        let states = foot_states();
        let rects = [
            Rect::new(10, 600, 120, 28),
            Rect::new(500, 600, 80, 28),
            Rect::new(600, 600, 80, 28),
        ];
        let inside = |rect: Rect| ((rect.x + 4) as f32, (rect.y + 4) as f32);
        assert_eq!(
            waiting_at(0, (&rects, &states), inside(rects[0])),
            Some(rects[0])
        );
        assert_eq!(
            waiting_at(0, (&rects, &states), inside(rects[2])),
            Some(rects[2])
        );
        assert_eq!(waiting_at(0, (&rects, &states), inside(rects[1])), None);
        assert_eq!(waiting_at(0, (&rects, &states), (300.0, 300.0)), None);
        // A project draws no button of a new folder: nothing to say there.
        assert_eq!(
            waiting_at(NEW_KIND_COUNT, (&rects, &states), inside(rects[0])),
            None
        );
    }

    #[test]
    fn the_words_of_the_table_of_the_licences_start_at_the_margin_of_its_introduction() {
        let look = crate::test_kit::look(2.0);
        let body = super::Rect::new(64, 80, 900, 600);
        let table = super::licences_table(&look, body, 200);
        // A cell writes its words past the space it keeps: those of the first column at the
        // margin of the introduction, written at the body's start; the last end at its end.
        assert_eq!(table.x + look.field_padding, body.x);
        assert_eq!(table.right() - look.field_padding, body.right());
        assert_eq!((table.y, table.bottom()), (200, body.bottom()));
    }

    /// Tab passes the keys from the name of a new document, validated, to its folders, then back
    /// to the name, all its text selected; a project, with no folder, keeps them in its name, all
    /// its text selected; Tab with Command or Option walks nowhere.
    #[test]
    fn tab_passes_the_keys_between_the_name_of_a_new_document_and_its_folders() {
        use super::{Event, FieldKind, Key, Rect, TextField, tab_in_new_document};
        use t3dd_controls::widgets::Mods;
        let look = crate::test_kit::look(1.0);
        let text = crate::test_kit::text(1.0);
        let rect = Rect::new(0, 0, 300, look.control);
        let mut name = TextField::new(FieldKind::Text, "Scène", 64);
        let mut walking = false;
        name.start_selected();
        let tab = Event::Key(Key::Tab, Mods::NONE);
        let back = Event::Key(Key::Tab, Mods::NONE.with_shift(true));
        let _ = name.event(tab, rect, &look, &text);
        assert!(tab_in_new_document(tab, (&mut walking, &mut name), true));
        assert!(walking && !name.is_editing(), "the keys to the folders");
        assert!(tab_in_new_document(back, (&mut walking, &mut name), true));
        assert!(!walking && name.is_editing(), "the keys back to the name");
        for held in [Mods::NONE.with_command(true), Mods::NONE.with_alt(true)] {
            let held = Event::Key(Key::Tab, held);
            let _ = name.event(held, rect, &look, &text);
            assert!(!tab_in_new_document(held, (&mut walking, &mut name), true));
            assert!(!walking && name.is_editing(), "the name keeps the keys");
        }
        // A project: its name alone keeps the keys, validated, all its text selected again.
        let _ = name.event(tab, rect, &look, &text);
        assert!(!name.is_editing(), "validated by the Tab it took");
        assert!(tab_in_new_document(tab, (&mut walking, &mut name), false));
        assert!(!walking && name.is_editing(), "the keys kept in the name");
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
        if std::thread::current().name() != Some(super::READER_THREAD) {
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

    /// The folders of the project of example, read by `inside`, the folder named `home` chosen.
    fn sample_places(home: &str) -> Places {
        let project = crate::panels::Project {
            name: "sample-project".to_owned(),
            root: std::path::PathBuf::from("/sample-project"),
            folders: vec!["Audio".to_owned(), "Materials".to_owned()],
            scenes: Vec::new(),
            revision: 0,
        };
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

    /// The folders of a window are read by one thread of its own, off the loop; while it reads,
    /// only the last folder chosen is read next; the window closed, the thread ends its reading
    /// alone, and reads nothing more.
    #[test]
    fn one_thread_of_the_window_reads_only_the_last_folder_chosen_and_ends_alone_at_its_closing() {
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
        let threads: Vec<_> = reads().into_iter().map(|(thread, ..)| thread).collect();
        assert!(
            threads.iter().all(|thread| *thread == threads[0]),
            "one thread"
        );
        assert_ne!(threads[0], std::thread::current().id(), "off the loop");
        // Closed while it reads: the closing does not wait, the thread ends its reading alone.
        places.choose(0, 0);
        logged_up_to(5);
        drop(places);
        logged_up_to(6);
        assert_eq!(
            reads().last(),
            Some(&(threads[0], read("Slow", true).0, true))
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
        use super::{Content, Event, FieldKind, Rect, TextField};
        use t3dd_controls::widgets::Mods;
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
        use super::{ButtonState, Content, Event, Rect, draws_again};
        use t3dd_controls::widgets::Mods;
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
        use super::{Content, Event, Rect, draws_again, scroll_list};
        use t3dd_controls::widgets::Mods;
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
            let Content::Modules { offset, bar, .. } = &mut window else {
                panic!("the modules")
            };
            let from = *offset;
            scroll_list(event, &look, (view, content), (offset, bar));
            let scrolled = *offset != from;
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
        use super::{ButtonState, Content, Laid, LaidFor, Layout, MODULE_COUNT};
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
            (Layout::default(), [height; MODULE_COUNT])
        };
        assert_eq!(laid.get(key, || lay(10)).1[0], 10);
        assert_eq!(laid.get(key, || lay(20)).1[0], 10, "kept");
        let wider = LaidFor {
            size: (900, 600),
            ..key
        };
        let english = LaidFor {
            language: Language::English,
            ..wider
        };
        assert_eq!(laid.get(wider, || lay(30)).1[0], 30);
        assert_eq!(laid.get(english, || lay(40)).1[0], 40);
        assert_eq!(laid.get(english, || lay(50)).1[0], 40, "kept");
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
        use super::{Content, FieldKind, TextField, find_modules};
        let mut shown = Vec::new();
        find_modules(&mut shown, "paysage", Language::French);
        assert!(!shown.is_empty(), "found in French");
        let mut search = TextField::new(FieldKind::Search, "", 64);
        search.set("paysage");
        let mut content = modules_window(search, shown, 120);
        content.set_language(Language::English, crate::panels::SCENE_NAME);
        let Content::Modules { shown, offset, .. } = &content else {
            panic!("the modules")
        };
        let mut english = Vec::new();
        find_modules(&mut english, "paysage", Language::English);
        assert_eq!(*shown, english, "found in English");
        assert!(shown.is_empty());
        assert_eq!(*offset, 0, "the list back at its top");
    }

    /// At every zoom, a window opens at a size no smaller than the least it is resized to, and
    /// that least grows with the zoom as what it holds does.
    #[test]
    fn a_window_of_the_editor_opens_no_smaller_than_its_least_at_every_zoom() {
        use super::{WindowKind, sizes};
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
