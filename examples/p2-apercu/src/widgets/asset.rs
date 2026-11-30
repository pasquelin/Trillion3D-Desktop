//! The field of a file of the project (a resource): its preview (the glyph of its kind, tinted),
//! its name as the browser writes it (« Aucun » or the word of the host when empty, « Nom
//! (introuvable) » when the file is gone, never replaced in silence), a chevron; then its three
//! buttons, always drawn and played only when they can be: take the file chosen in the browser,
//! show it in the browser, open it in a tab. The reset is the one of the line of property.
//!
//! A click on the field opens its list under it: a search at its head, which takes what is typed,
//! and the files whose name holds the words searched, in the one floating list of the widgets; the
//! arrows, Enter and Escape act on the list.

use super::combo::Found;
use super::menu::Menu;
use super::pointer::Pointer;
use super::surface::Surface;
use super::{
    ButtonState, Event, FieldKind, Intent, Key, Look, Rect, TextField, ToolButton, ToolHost, paint,
};
use crate::canvas::{Canvas, Pixel};
use crate::icons::Icon;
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
        let (field, _) = Self::parts(look, rect);
        let search = Self::search_rect(look, field);
        if self.list.is_open() {
            if Self::typed(event)
                || matches!(event, Event::Down(point, _) if search.contains(point))
            {
                self.search.event(event, search, look, text);
                return AssetIntent::None;
            }
            let found = Found {
                all: files,
                query: self.search.text(),
            };
            let intent = self.list.event(event, text, look, &found, bounds);
            return Self::meant(intent, &found);
        }
        self.closed_event(event, (text, look), (rect, spec))
    }

    /// What `intent` of the list of `found` means.
    fn meant(intent: Intent, found: &Found<'_>) -> AssetIntent {
        match intent {
            Intent::Chosen(index) => match found.source(index) {
                Some(file) => AssetIntent::Chosen(file),
                None => AssetIntent::Closed,
            },
            Intent::Closed => AssetIntent::Closed,
            _ => AssetIntent::None,
        }
    }

    /// Whether `event` is typed into the search (text, or a key that does not move in the list).
    fn typed(event: Event<'_>) -> bool {
        matches!(event, Event::Text(_))
            || matches!(event, Event::Key(key, _) if !matches!(key, Key::Up | Key::Down | Key::Enter | Key::Escape | Key::Tab))
    }

    /// Takes `event` of the window the field at `rect` (showing `spec`) is in, its list of
    /// `files` and its search in a surface of their own: closed, as [`Self::event`]; open, what is
    /// typed goes to the search, the arrows, Enter and Escape to the list, and a press, the wheel
    /// or the loss of the focus there close it.
    pub(crate) fn event_field(
        &mut self,
        event: Event<'_>,
        (text, look): (&Text, &Look),
        (rect, spec): (Rect, &AssetSpec<'_>),
        files: &[&str],
    ) -> AssetIntent {
        if self.disabled {
            self.list.close();
            return AssetIntent::None;
        }
        if !self.list.is_open() {
            return self.closed_event(event, (text, look), (rect, spec));
        }
        if Self::typed(event) {
            let search = Rect::new(0, 0, rect.w, look.control);
            self.search.event(event, search, look, text);
            return AssetIntent::None;
        }
        let found = Found {
            all: files,
            query: self.search.text(),
        };
        let intent = self.list.event_opener(event, &found);
        Self::meant(intent, &found)
    }

    /// What its open list of `files` and its search open over the content, under the field at
    /// `rect`, if open.
    pub(crate) fn surface(
        &self,
        (text, look): (&Text, &Look),
        rect: Rect,
        files: &[&str],
    ) -> Option<Surface> {
        let found = Found {
            all: files,
            query: self.search.text(),
        };
        let list = self.list.surface((text, look), &found)?;
        let (field, _) = Self::parts(look, rect);
        let head = look.control + look.menu_gap;
        Some(Surface {
            anchor: field,
            size: (list.size.0, list.size.1 + head),
            least: (list.least.0, list.least.1 + head),
            ..list
        })
    }

    /// The search and the list in its surface `size` large.
    fn surface_parts(look: &Look, size: (i64, i64)) -> (Rect, Rect) {
        let head = look.control + look.menu_gap;
        (
            Rect::new(0, 0, size.0, look.control),
            Rect::new(0, head, size.0, (size.1 - head).max(0)),
        )
    }

    /// Takes `event`, in the pixels of its surface (`size` large): its search, then its list.
    pub(crate) fn event_surface(
        &mut self,
        event: Event<'_>,
        (text, look): (&Text, &Look),
        files: &[&str],
        size: (i64, i64),
    ) -> AssetIntent {
        if !self.list.is_open() {
            return AssetIntent::None;
        }
        let (search, list) = Self::surface_parts(look, size);
        let on_search = matches!(event, Event::Down(point, _) if search.contains(point));
        if Self::typed(event) || on_search {
            self.search.event(event, search, look, text);
            return AssetIntent::None;
        }
        let found = Found {
            all: files,
            query: self.search.text(),
        };
        let intent = match event {
            Event::Key(..) | Event::FocusLost => self.list.event_opener(event, &found),
            _ => self.list.event_framed(event, look, &found, list),
        };
        Self::meant(intent, &found)
    }

    /// Draws its search and its list of `files` at (0, 0) of the canvas of its surface, `size`
    /// large.
    pub(crate) fn draw_surface(
        &mut self,
        canvas: &mut Canvas,
        (text, look): (&Text, &Look),
        files: &[&str],
        size: (i64, i64),
    ) {
        if !self.list.is_open() {
            return;
        }
        let (search, list) = Self::surface_parts(look, size);
        paint::surface_frame(canvas, look, Rect::new(0, 0, size.0, size.1));
        self.search.draw(canvas, text, look, search, "");
        let found = Found {
            all: files,
            query: self.search.text(),
        };
        self.list.draw_framed(canvas, (text, look), &found, list);
    }

    /// Takes `event` for the field at `rect` showing `spec`, its list closed.
    fn closed_event(
        &mut self,
        event: Event<'_>,
        (text, look): (&Text, &Look),
        (rect, spec): (Rect, &AssetSpec<'_>),
    ) -> AssetIntent {
        let (field, buttons) = Self::parts(look, rect);
        let search = Self::search_rect(look, field);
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
            self.search.replace("");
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
        text.icon(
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
        text.icon(
            canvas,
            Icon::ChevronDown,
            chevron_x,
            field.y + (field.h - chevron) / 2,
            chevron,
            look.faded(look.muted, disabled),
        );
        let room = (chevron_x - look.gap - x).max(0);
        let top = text.centred(look.field_style, field.y, field.h);
        let gone = spec.missing && spec.name.is_some();
        let (words, color) = match spec.name {
            Some(name) if gone => (name, look.danger),
            Some(name) => (name, look.text),
            None => (spec.empty, look.muted),
        };
        let end = text.draw_within(
            canvas,
            (x, top),
            look.field_style,
            look.faded(color, disabled),
            words,
            room,
            Cut::End,
        );
        if gone {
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
        for (index, button) in self.buttons.iter().enumerate() {
            let mut state = *button;
            state.disabled = disabled || !spec.playable[index];
            ToolButton::draw_kept(
                canvas,
                (text, look),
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
            all: files,
            query: self.search.text(),
        };
        self.list.draw(canvas, text, look, &found, bounds);
    }
}
