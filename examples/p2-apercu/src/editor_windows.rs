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

use t3dd_metal_bridge::MainThreadMarker;
use winit::event_loop::ActiveEventLoop;
use winit::window::Window;

use crate::asks::Question;
use crate::canvas::Canvas;
use crate::command::Action;
use crate::icons::Icon;
use crate::labels::{self, Label, Language};
use crate::panes::{Pane, PaneKind, Place};
use crate::presenter::Gpu;
use crate::sample_data::{
    self, DOCUMENT_KINDS, KIND_COUNT, LICENCES, MODULE_COUNT, MODULES, TEMPLATE_COUNT, TEMPLATES,
};
use crate::session::WindowKind;
use crate::text::{Cut, Style, Text};
use crate::theme;
use crate::widgets::WindowHead;
use crate::widgets::{
    self, Button, ButtonKind, ButtonState, Cells, Column, EmptyState, Event, FieldKind, Intent,
    Key, Look, NavList, Order, Rect, ScrollBar, SettingLine, Table, TableIntent, TextField,
    TileIntent, TileLay, TileSpec, Tiles, Toggle,
};

/// The room of the words of a search and of a name, in bytes.
const FIELD_BYTES: usize = 64;

/// A part of a window the self-test presses.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Part {
    /// The switch of the module of this place.
    Switch(usize),
    /// The kind of document of this place in the list of kinds.
    Kind(usize),
    /// The button that cancels.
    Cancel,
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
        kind: usize,
        name: TextField,
        templates: Tiles,
        buttons: [ButtonState; 2],
    },
    Licences {
        table: Table,
        /// The rows in the order of the sort chosen.
        order: Vec<usize>,
        offset: i64,
    },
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
}

/// The title of the window `kind`.
fn title(kind: WindowKind) -> Label {
    match kind {
        WindowKind::Modules => Label::ModulesTitle,
        WindowKind::NewDocument => Label::NewDocumentTitle,
        WindowKind::Licences => Label::Licences,
    }
}

/// The size the window `kind` opens at and the least it is resized to, in points.
fn sizes(kind: WindowKind) -> ((f64, f64), (f64, f64)) {
    match kind {
        WindowKind::Modules => theme::MODULES_WINDOW,
        WindowKind::NewDocument => theme::NEW_DOCUMENT_WINDOW,
        WindowKind::Licences => theme::LICENCES_WINDOW,
    }
}

/// The name a window gives the file of its snapshot, beside the main window's.
pub(crate) fn snapshot_name(kind: WindowKind) -> &'static str {
    match kind {
        WindowKind::Modules => "modules",
        WindowKind::NewDocument => "new-document",
        WindowKind::Licences => "licences",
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
    /// The search (the modules), the field of the name (a new document).
    field: Rect,
    /// The list (the modules, the licences, the tiles of the templates).
    list: Rect,
    /// The list of the kinds (a new document).
    nav: Rect,
    /// The buttons that create and that cancel (a new document).
    buttons: [Rect; 2],
}

impl EditorWindow {
    /// Opens the window `kind` centred over `over`, in `language`, at the zoom `zoom`. Off the
    /// images: it makes a window and its surface, and writes its captions.
    pub(crate) fn open(
        (event_loop, gpu): (&ActiveEventLoop, &mut Gpu),
        (over, main): (&Window, MainThreadMarker),
        (kind, language, zoom): (WindowKind, Language, f64),
    ) -> Result<Self, String> {
        let (size, least) = sizes(kind);
        let pane_kind = PaneKind::Window {
            title: title(kind).text(language),
            least: Some(least),
        };
        let pane = Pane::open(
            (event_loop, gpu),
            pane_kind,
            Place::Centred(over),
            (size.0 * zoom, size.1 * zoom),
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
                let mut templates = Tiles::default();
                templates.chosen = Some(0);
                // The engine makes no document yet: Create waits for it.
                let mut create = ButtonState::default();
                create.disabled = true;
                Content::NewDocument {
                    nav: NavList::default(),
                    kind: sample_data::DOCUMENT_KIND_FIRST,
                    name: TextField::new(FieldKind::Text, "", FIELD_BYTES),
                    templates,
                    buttons: [create, ButtonState::default()],
                }
            }
            WindowKind::Licences => Content::Licences {
                table: Table::default(),
                order: (0..LICENCES.len()).collect(),
                offset: 0,
            },
        };
        Ok(Self {
            pane,
            kind,
            language,
            modules: MODULES.map(|module| module.on),
            content,
        })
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

    /// The words of the window in `language`: its title and its captions. Off the images.
    pub(crate) fn set_language(&mut self, language: Language) {
        if language == self.language {
            return;
        }
        self.language = language;
        self.pane.window.set_title(title(self.kind).text(language));
        if let Content::Modules { captions: kept, .. } = &mut self.content {
            *kept = captions(language);
        }
        self.pane.stale = true;
    }

    /// The places of its parts in its window.
    fn layout(&self, text: &Text, look: &Look) -> Layout {
        let language = self.language;
        let bounds = self.pane.bounds();
        let head = Rect::new(0, 0, bounds.w, WindowHead::height(look));
        let pad = look.dialog_padding;
        let body = Rect::new(
            pad,
            head.bottom(),
            (bounds.w - 2 * pad).max(0),
            (bounds.h - head.h - pad).max(0),
        );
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
                layout.field = Rect::new(body.x, y, body.w, look.control);
                let top = layout.field.bottom() + look.gap;
                layout.list = Rect::new(body.x, top, body.w, (body.bottom() - top).max(0));
            }
            WindowKind::NewDocument => {
                let nav = Rect::new(0, head.bottom(), look.nav.0, bounds.h - head.h);
                layout.nav = nav;
                let x = nav.right() + pad;
                let page = Rect::new(x, head.bottom(), (bounds.w - x - pad).max(0), body.h);
                layout.body = page;
                let title = text.line_height(Style::Title) + look.gap;
                let line = SettingLine::height(text, look, false);
                layout.field = Rect::new(page.x, page.y + title, page.w, line);
                let caption = text.line_height(look.menu_style) + look.gap / 2;
                let buttons_y = page.bottom() - look.control;
                let top = layout.field.bottom() + look.gap + caption;
                layout.list = Rect::new(page.x, top, page.w, (buttons_y - look.gap - top).max(0));
                let create = Button::width(text, look, Label::NewDocumentCreate.text(language));
                let create = Rect::new(page.right() - create, buttons_y, create, look.control);
                let cancel = Button::width(text, look, Label::SetCancel.text(language));
                let cancel = Rect::new(
                    create.x - look.gap - cancel,
                    buttons_y,
                    cancel,
                    look.control,
                );
                layout.buttons = [create, cancel];
            }
            WindowKind::Licences => {
                let words = Label::LicencesIntro.text(language);
                let top = body.y + widgets::legend_height(text, look, body.w, words) + look.gap;
                layout.list = Rect::new(body.x, top, body.w, (body.bottom() - top).max(0));
            }
        }
        layout
    }

    /// The height of the line of the module at `place` in a list `width` wide.
    fn module_height(&self, text: &Text, look: &Look, place: usize, width: i64) -> i64 {
        let Content::Modules { captions, .. } = &self.content else {
            return 0;
        };
        let words = width - look.toggle.0 - 2 * look.gap - look.scroll_room;
        let about = MODULES
            .get(place)
            .map_or("", |module| module.about.text(self.language));
        let (requires, by) = captions
            .get(place)
            .map_or(("", ""), |(a, b)| (a.as_str(), b.as_str()));
        let help = text.line_height(look.menu_style);
        let lines = usize::from(!requires.is_empty()) + usize::from(!by.is_empty());
        2 * look.setting_padding
            + text.line_height(Style::Body)
            + widgets::legend_height(text, look, words, about)
            + help * lines as i64
    }

    /// The columns of the table of the licences.
    fn columns(&self, look: &Look) -> [Column<'static>; 3] {
        let px = |points| theme::px(points, look.scale);
        let [version, licence] = theme::LICENCE_COLUMNS;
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
    fn kinds(&self) -> [widgets::Answer<'static>; KIND_COUNT] {
        std::array::from_fn(|index| {
            DOCUMENT_KINDS
                .get(index)
                .map_or((None, ""), |(icon, _, label)| {
                    (Some(*icon), label.text(self.language))
                })
        })
    }

    /// The tiles of the templates of the kind chosen.
    fn templates(&self, kind: usize) -> [TileSpec<'static>; TEMPLATE_COUNT] {
        let (icon, color) = DOCUMENT_KINDS
            .get(kind)
            .map_or((Icon::File, theme::TINT_GROUP), |(icon, color, _)| {
                (*icon, *color)
            });
        std::array::from_fn(|index| TileSpec {
            kind: (icon, color),
            title: TEMPLATES
                .get(index)
                .map_or("", |label| label.text(self.language)),
            sentence: "",
        })
    }

    /// Takes `event`, in the pixels of its window, the modules on as `modules` says: the action
    /// it asks, if any.
    pub(crate) fn event(
        &mut self,
        event: Event<'_>,
        (text, look): (&Text, &Look),
        modules: &[bool],
    ) -> Option<Asked> {
        self.pane.stale = true;
        if matches!(event, Event::Key(Key::Escape, _)) {
            return Some(Asked::Call(Action::Window(self.kind, false)));
        }
        let layout = self.layout(text, look);
        let tile_side = theme::px(theme::TEMPLATE_TILE, look.scale);
        let heights: [i64; MODULE_COUNT] =
            std::array::from_fn(|place| self.module_height(text, look, place, layout.list.w));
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
                if search.event(event, layout.field, look, text) == Intent::Edited {
                    let query = search.text().to_lowercase();
                    shown.clear();
                    shown.extend(MODULES.iter().enumerate().filter_map(|(place, module)| {
                        let found = module.name.text(language).to_lowercase().contains(&query)
                            || module.about.text(language).to_lowercase().contains(&query);
                        found.then_some(place)
                    }));
                    *offset = 0;
                }
                let content: i64 = shown.iter().map(|place| heights[*place]).sum();
                let view = layout.list;
                match event {
                    Event::Wheel(point, down) if view.contains(point) => {
                        *offset = within(*offset + down as i64, content, view.h);
                    }
                    _ => {
                        if let Intent::Scrolled(place) =
                            bar.event(event, look, view, (content as f64, *offset as f64))
                        {
                            *offset = place as i64;
                        }
                    }
                }
                let mut y = view.y - *offset;
                for place in shown.iter().copied() {
                    let row = Rect::new(view.x, y, view.w, heights[place]);
                    y = row.bottom();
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
                buttons,
            } => {
                if let Intent::Chosen(index) = nav.event(event, look, layout.nav, (&kinds, *kind)) {
                    *kind = index;
                    templates.chosen = Some(0);
                }
                let line = SettingLine::at(text, look, layout.field);
                name.event(event, line.control, look, text);
                let lay = TileLay::Grid(tile_side);
                if let TileIntent::Choose(index, _) | TileIntent::Open(index) = templates.event(
                    event,
                    (text, look),
                    (layout.list, 0),
                    (lay, TEMPLATES.len()),
                ) {
                    templates.chosen = Some(index);
                }
                for (index, (state, rect)) in buttons.iter_mut().zip(layout.buttons).enumerate() {
                    if state.event(event, rect) == Intent::Pressed && index == 1 {
                        return Some(Asked::Call(Action::Window(WindowKind::NewDocument, false)));
                    }
                }
                None
            }
            Content::Licences {
                table,
                order,
                offset,
            } => {
                let view = layout.list;
                let rows = Licences(order);
                let intent = table.event(event, look, (view, *offset), (&columns, &rows));
                // A line chosen by an arrow is brought into view.
                if let (TableIntent::Choose(_), Event::Key(..)) = (intent, event) {
                    *offset = table.revealed(look, (view, *offset), LICENCES.len());
                }
                if let TableIntent::Sort(sort) = intent {
                    table.head.sort = sort;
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
                }
                if let Event::Wheel(point, down) = event
                    && view.contains(point)
                {
                    let content = look.control * (LICENCES.len() as i64 + 1);
                    *offset = within(*offset + down as i64, content, view.h);
                }
                None
            }
        }
    }

    /// Scrolls the list so that `part` is in view, as the wheel would.
    pub(crate) fn reveal(&mut self, (text, look): (&Text, &Look), part: Part) {
        let Part::Switch(place) = part else {
            return;
        };
        let view = self.layout(text, look).list;
        let heights: [i64; MODULE_COUNT] =
            std::array::from_fn(|one| self.module_height(text, look, one, view.w));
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
    pub(crate) fn middle_of(&self, (text, look): (&Text, &Look), part: Part) -> Option<(f32, f32)> {
        let layout = self.layout(text, look);
        let rect = match (part, &self.content) {
            (Part::Switch(place), Content::Modules { shown, offset, .. }) => {
                let mut y = layout.list.y - offset;
                let mut found = None;
                for one in shown.iter().copied() {
                    let height = self.module_height(text, look, one, layout.list.w);
                    let row = Rect::new(layout.list.x, y, layout.list.w, height);
                    if one == place {
                        found = Some(Toggle::at_end(look, row, look.scroll_room));
                    }
                    y += height;
                }
                found?
            }
            (Part::Kind(index), Content::NewDocument { .. }) => {
                let inset = look.nav.1;
                Rect::new(
                    layout.nav.x + inset,
                    layout.nav.y + inset + look.control * i64::try_from(index).ok()?,
                    layout.nav.w - 2 * inset,
                    look.control,
                )
            }
            (Part::Cancel, Content::NewDocument { .. }) => layout.buttons[1],
            _ => return None,
        };
        Some(((rect.x + rect.w / 2) as f32, (rect.y + rect.h / 2) as f32))
    }

    /// The kind of document chosen, if the window is a new document's.
    pub(crate) fn kind_chosen(&self) -> Option<usize> {
        match &self.content {
            Content::NewDocument { kind, .. } => Some(*kind),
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
        let layout = self.layout(text, look);
        let bounds = self.pane.bounds();
        let tile_side = theme::px(theme::TEMPLATE_TILE, look.scale);
        let heights: [i64; MODULE_COUNT] =
            std::array::from_fn(|place| self.module_height(text, look, place, layout.list.w));
        let language = self.language;
        let kinds = self.kinds();
        let columns = self.columns(look);
        let specs = match &self.content {
            Content::NewDocument { kind, .. } => self.templates(*kind),
            _ => self.templates(0),
        };
        let canvas = &mut self.pane.canvas;
        canvas.fill(bounds.x, bounds.y, bounds.w, bounds.h, look.chassis);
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
                let mut y = view.y - *offset;
                for place in shown.iter().copied() {
                    let row = Rect::new(view.x, y, view.w, heights[place]);
                    y = row.bottom();
                    if row.bottom() < view.y || row.y > view.bottom() {
                        continue;
                    }
                    draw_module(canvas, (text, look), row, (place, language), captions);
                    if let Some(switch) = switches.get(place) {
                        let on = modules.get(place).copied().unwrap_or_default();
                        switch.draw(
                            canvas,
                            look,
                            Toggle::at_end(look, row, look.scroll_room),
                            on,
                        );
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
                buttons,
            } => {
                nav.draw(canvas, text, look, layout.nav, (&kinds, *kind));
                let heading = kinds.get(*kind).map_or("", |(_, words)| words);
                text.draw_within(
                    canvas,
                    (layout.body.x, layout.body.y),
                    Style::Title,
                    look.text,
                    heading,
                    layout.body.w,
                    Cut::End,
                );
                let line = SettingLine::at(text, look, layout.field);
                line.draw(
                    canvas,
                    text,
                    look,
                    (Label::FieldName.text(language), ""),
                    false,
                );
                name.draw(canvas, text, look, line.control, heading);
                widgets::draw_help(
                    canvas,
                    text,
                    look,
                    (layout.list.x, layout.field.bottom() + look.gap),
                    layout.list.w,
                    Label::NewDocumentTemplate.text(language),
                );
                templates.draw(
                    canvas,
                    (text, look),
                    (layout.list, 0),
                    (TileLay::Grid(tile_side), &specs),
                    None,
                );
                let words = [
                    (Label::NewDocumentCreate.text(language), ButtonKind::Primary),
                    (Label::SetCancel.text(language), ButtonKind::Neutral),
                ];
                for ((rect, words), state) in
                    layout.buttons.into_iter().zip(words).zip(buttons.iter())
                {
                    Button::draw(canvas, text, look, rect, words, state);
                }
            }
            Content::Licences {
                table,
                order,
                offset,
            } => {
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
                    (layout.list, *offset),
                    (&columns, &Licences(order)),
                );
            }
        }
        self.pane.present(gpu)
    }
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

/// `offset` kept within a view `height` high of `content` pixels.
fn within(offset: i64, content: i64, height: i64) -> i64 {
    offset.min((content - height).max(0)).max(0)
}

/// Draws the line of the module at `place` at `row`: its name, its sentence wrapped, what it
/// requires and what requires it, the rule under it; its switch is drawn by the caller.
fn draw_module(
    canvas: &mut Canvas,
    (text, look): (&Text, &Look),
    row: Rect,
    (place, language): (usize, Language),
    captions: &[(String, String)],
) {
    let Some(module) = MODULES.get(place) else {
        return;
    };
    let words = row.w - look.toggle.0 - 2 * look.gap - look.scroll_room;
    let mut y = row.y + look.setting_padding;
    text.draw_within(
        canvas,
        (row.x, y),
        Style::Body,
        look.text,
        module.name.text(language),
        words,
        Cut::End,
    );
    y += text.line_height(Style::Body);
    let about = module.about.text(language);
    widgets::draw_legend(canvas, text, look, ((row.x, y), words), about);
    y += widgets::legend_height(text, look, words, about);
    if let Some((requires, by)) = captions.get(place) {
        for caption in [requires, by] {
            if caption.is_empty() {
                continue;
            }
            widgets::draw_help(canvas, text, look, (row.x, y), words, caption);
            y += text.line_height(look.menu_style);
        }
    }
    canvas.fill(
        row.x,
        row.bottom() - look.edge,
        row.w,
        look.edge,
        look.border,
    );
}

#[cfg(test)]
mod tests {
    use super::{Language, WindowKind, captions, named, snapshot_name};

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
