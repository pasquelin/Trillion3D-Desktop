//! The field of a file of the project (a resource): its preview (the glyph of its kind, tinted),
//! its name as the browser writes it (« Aucun » or the word of the host when empty, « Nom
//! (introuvable) » when the file is gone, never replaced in silence), a chevron; then its three
//! buttons, always drawn and played only when they can be: take the file chosen in the browser,
//! show it in the browser, open it in a tab. The reset is the one of the line of property.
//!
//! A click on the field opens its list under it: a search at its head, which takes what is typed,
//! and the files whose name holds the words searched, in the one floating list of the widgets; the
//! arrows, Enter and Escape act on the list.

use super::menu::{Lines, Menu, MenuEntry, MenuItem};
use super::pointer::Pointer;
use super::{
    ButtonState, Event, FieldKind, Intent, Key, Look, Rect, TextField, ToolButton, ToolHost, paint,
};
use crate::canvas::{Canvas, Pixel};
use crate::icons::{self, Icon};
use crate::text::{Cut, Text};

/// Fixed (format): the bytes a search holds.
const SEARCH_BYTES: usize = 128;

/// What the field shows.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) struct AssetSpec<'a> {
    /// The glyph of the kind of the file, and its tint.
    pub(crate) kind: (Icon, Pixel),
    /// The name of the file, if one is set.
    pub(crate) name: Option<&'a str>,
    /// Whether the file set is gone.
    pub(crate) missing: bool,
    /// The word shown when no file is set.
    pub(crate) empty: &'a str,
    /// The word added to the name of a file that is gone.
    pub(crate) missing_word: &'a str,
    /// Whether each button can play: take, show, open.
    pub(crate) playable: [bool; 3],
}

/// What the field of a file means.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum AssetIntent {
    /// Nothing to do.
    None,
    /// Its list opened.
    Opened,
    /// Its list closed.
    Closed,
    /// The file at the index of the files given is chosen.
    Chosen(usize),
    /// Take the file chosen in the browser.
    Take,
    /// Show the file in the browser.
    Show,
    /// Open the file in a tab.
    Open,
}

/// The files whose name holds the words searched, read one by one: no list is built.
struct Found<'a> {
    files: &'a [&'a str],
    query: &'a str,
}

impl Found<'_> {
    /// Whether `name` holds the query, letters of either case alike.
    fn holds(&self, name: &str) -> bool {
        let query = self.query.trim();
        query.is_empty()
            || name
                .char_indices()
                .any(|(at, _)| starts_alike(&name[at..], query))
    }

    /// The index among all the files of the line at `index`.
    fn source(&self, index: usize) -> Option<usize> {
        self.files
            .iter()
            .enumerate()
            .filter(|(_, name)| self.holds(name))
            .nth(index)
            .map(|(at, _)| at)
    }
}

impl Lines for Found<'_> {
    fn count(&self) -> usize {
        self.files.iter().filter(|name| self.holds(name)).count()
    }

    fn entry(&self, index: usize) -> MenuEntry<'_> {
        let name = self.source(index).map_or("", |at| self.files[at]);
        MenuEntry::Item(MenuItem::new(name))
    }
}

/// Whether `text` starts with `query`, letters of either case alike.
fn starts_alike(text: &str, query: &str) -> bool {
    let mut text = text.chars().flat_map(char::to_lowercase);
    query
        .chars()
        .flat_map(char::to_lowercase)
        .all(|wanted| text.next() == Some(wanted))
}

/// The state of the field of a file, kept by the caller.
#[derive(Clone, Debug)]
pub(crate) struct AssetField {
    /// The pointer over the field.
    pointer: Pointer,
    /// The three buttons: take, show, open.
    buttons: [ButtonState; 3],
    /// The list, when open.
    list: Menu,
    /// The search at the head of the list.
    search: TextField,
    /// Whether it cannot be played.
    pub(crate) disabled: bool,
}

/// The glyphs of the three buttons: take, show, open.
const BUTTONS: [Icon; 3] = [Icon::ArrowLeft, Icon::Search, Icon::ArrowDiagonal];

impl AssetField {
    /// A field. Off the images: it allocates the storage of its search.
    pub(crate) fn new() -> Self {
        Self {
            pointer: Pointer::AT_REST,
            buttons: [ButtonState::default(); 3],
            list: Menu::default(),
            search: TextField::new(FieldKind::Search, "", SEARCH_BYTES),
            disabled: false,
        }
    }

    /// Whether its list is open.
    pub(crate) fn is_open(&self) -> bool {
        self.list.is_open()
    }

    /// The field and its three buttons in `rect`.
    fn parts(look: &Look, rect: Rect) -> (Rect, [Rect; 3]) {
        let side = look.control_inline;
        let slot = |index: i64| {
            Rect::new(
                rect.right() - (3 - index) * (side + look.gap / 2) + look.gap / 2,
                rect.y + (rect.h - side) / 2,
                side,
                side,
            )
        };
        let buttons = [slot(0), slot(1), slot(2)];
        let field = Rect::new(
            rect.x,
            rect.y,
            (buttons[0].x - look.gap - rect.x).max(0),
            rect.h,
        );
        (field, buttons)
    }

    /// The search under the field at `field`.
    fn search_rect(look: &Look, field: Rect) -> Rect {
        Rect::new(
            field.x,
            field.bottom() + look.menu_gap,
            field.w,
            look.control,
        )
    }

    /// Takes `event` for the field at `rect` showing `spec`, its list of `files` within `bounds`.
    pub(crate) fn event(
        &mut self,
        event: Event<'_>,
        (text, look): (&Text, &Look),
        (rect, spec): (Rect, &AssetSpec<'_>),
        files: &[&str],
        bounds: Rect,
    ) -> AssetIntent {
        if self.disabled {
            self.list.close();
            return AssetIntent::None;
        }
        let (field, buttons) = Self::parts(look, rect);
        let search = Self::search_rect(look, field);
        if self.list.is_open() {
            let typed = matches!(event, Event::Text(_))
                || matches!(event, Event::Key(key, _) if !matches!(key, Key::Up | Key::Down | Key::Enter | Key::Escape | Key::Tab));
            if typed || matches!(event, Event::Down(point, _) if search.contains(point)) {
                self.search.event(event, search, look, text);
                return AssetIntent::None;
            }
            let found = Found {
                files,
                query: self.search.text(),
            };
            return match self.list.event(event, text, look, &found, bounds) {
                Intent::Chosen(index) => match found.source(index) {
                    Some(file) => AssetIntent::Chosen(file),
                    None => AssetIntent::Closed,
                },
                Intent::Closed => AssetIntent::Closed,
                _ => AssetIntent::None,
            };
        }
        if event.is_pointer() {
            let meant = [AssetIntent::Take, AssetIntent::Show, AssetIntent::Open];
            for (index, button) in self.buttons.iter_mut().enumerate() {
                button.disabled = !spec.playable[index];
                if button.event(event, buttons[index]) == Intent::Pressed {
                    return meant[index];
                }
            }
        }
        if self.pointer.click(event, field)
            || matches!(event, Event::Key(Key::Enter | Key::Space, _))
        {
            self.search.set("");
            self.search.start(search, look, text, search.x as f32);
            self.list.open_under(search, None);
            return AssetIntent::Opened;
        }
        AssetIntent::None
    }

    /// Draws the field at `rect` showing `spec`.
    pub(crate) fn draw(
        &self,
        canvas: &mut Canvas,
        text: &Text,
        look: &Look,
        rect: Rect,
        spec: &AssetSpec<'_>,
    ) {
        let disabled = self.disabled;
        let (field, buttons) = Self::parts(look, rect);
        paint::field_frame(canvas, look, field, disabled, None);
        let side = look.glyph_row;
        let mut x = field.x + look.field_padding;
        icons::draw(
            canvas,
            spec.kind.0,
            x,
            field.y + (field.h - side) / 2,
            side,
            look.faded(spec.kind.1, disabled),
        );
        x += side + look.gap;
        let chevron = look.glyph_small;
        let chevron_x = field.right() - look.field_padding - chevron;
        icons::draw(
            canvas,
            Icon::ChevronDown,
            chevron_x,
            field.y + (field.h - chevron) / 2,
            chevron,
            look.faded(look.muted, disabled),
        );
        let room = (chevron_x - look.gap - x).max(0);
        let top = text.centred(look.field_style, field.y, field.h);
        match spec.name {
            Some(name) if spec.missing => {
                let end = text.draw_within(
                    canvas,
                    (x, top),
                    look.field_style,
                    look.faded(look.danger, disabled),
                    name,
                    room,
                    Cut::End,
                );
                let left = (chevron_x - look.gap - end - look.gap / 2).max(0);
                text.draw_within(
                    canvas,
                    (end + look.gap / 2, top),
                    look.field_style,
                    look.faded(look.muted, disabled),
                    spec.missing_word,
                    left,
                    Cut::End,
                );
            }
            Some(name) => {
                text.draw_within(
                    canvas,
                    (x, top),
                    look.field_style,
                    look.faded(look.text, disabled),
                    name,
                    room,
                    Cut::End,
                );
            }
            None => {
                text.draw_within(
                    canvas,
                    (x, top),
                    look.field_style,
                    look.faded(look.muted, disabled),
                    spec.empty,
                    room,
                    Cut::End,
                );
            }
        }
        for (index, button) in self.buttons.iter().enumerate() {
            let mut state = *button;
            state.disabled = disabled || !spec.playable[index];
            ToolButton::draw(
                canvas,
                look,
                (ToolHost::Row, BUTTONS[index]),
                (buttons[index].x, buttons[index].y),
                &state,
                (false, false, None),
            );
        }
    }

    /// Draws the open list of `files` of the field at `rect`, within `bounds`: its search and its
    /// lines, after everything else.
    pub(crate) fn draw_list(
        &mut self,
        canvas: &mut Canvas,
        text: &Text,
        look: &Look,
        (rect, files): (Rect, &[&str]),
        bounds: Rect,
    ) {
        if !self.list.is_open() {
            return;
        }
        let (field, _) = Self::parts(look, rect);
        let search = Self::search_rect(look, field);
        self.search.draw(canvas, text, look, search, "");
        let found = Found {
            files,
            query: self.search.text(),
        };
        self.list.draw(canvas, text, look, &found, bounds);
    }
}
