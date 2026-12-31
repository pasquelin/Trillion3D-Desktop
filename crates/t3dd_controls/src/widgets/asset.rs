//! The field of a file of the project (a resource): its preview (the glyph of its kind, tinted),
//! its name as the browser writes it (« Aucun » or the word of the host when empty, « Nom
//! (introuvable) » when the file is gone, never replaced in silence), a chevron; then its three
//! buttons, always drawn and played only when they can be: take the file chosen in the browser,
//! show it in the browser, open it in a tab. In a section too narrow for them, the three fold into
//! one « ⋯ » in the room of one, which opens them as the lines of a menu, each greyed when it could
//! not play. The reset is the one of the line of property.
//!
//! A click on the field opens its list under it, in a surface of its own: a search at its head,
//! which takes what is typed, and the files whose name holds the words searched, in the one
//! floating list of the widgets; the arrows, Enter and Escape act on the list. At its foot, when
//! the host gives its words, a line that asks the box of files of the system: the search never
//! hides it.

use super::button::PRESSING_KEYS;
use super::found::{Finds, Found};
use super::menu::{Entries, Lines, Menu, MenuEntry, MenuItem};
use super::surface::Surface;
use super::{
    ButtonState, ChooserColumns, Event, FieldKind, Intent, Key, Look, Rect, Select, TextField,
    ToolButton, paint,
};
use crate::canvas::{Canvas, Pixel};
use crate::icons::Icon;
use crate::numbers::HALVES;
use crate::text::{Cut, Text};

/// Fixed (format): the bytes a search holds.
const SEARCH_BYTES: usize = 128;

/// What the field shows.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct AssetSpec<'a> {
    /// The glyph of the kind of the file, and its tint.
    pub kind: (Icon, Pixel),
    /// The name of the file, if one is set.
    pub name: Option<&'a str>,
    /// Whether the file set is gone.
    pub missing: bool,
    /// The word shown when no file is set.
    pub empty: &'a str,
    /// The glyph of an empty that means something (the scene opened last): drawn in full ink in
    /// place of the quiet glyph of the kind.
    pub empty_glyph: Option<Icon>,
    /// The word added to the name of a file that is gone.
    pub missing_word: &'a str,
    /// Whether each button can play: take, show, open.
    pub playable: [bool; ASSET_TOOLS],
}

/// What the field of a file means.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum AssetIntent {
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
    /// The line at the foot of the list was chosen: the host asks the box of files of the system
    /// (the field opens nothing itself).
    Browse,
    /// The menu of the field is asked at the point pressed (in the pixels of the window): the
    /// caller asks the system for it there.
    Menu((i64, i64)),
}

/// The files found, and the line at their foot that asks the box of files of the system, if the
/// host gave its words: the search never hides it, the keys reach it as a line.
struct Footed<'a> {
    /// The files found.
    found: Found<'a>,
    /// The words of the line at the foot.
    foot: Option<&'a str>,
}

impl<'a> Footed<'a> {
    /// The files of `files` found by `finds` for the search `query`, and the line `foot`.
    fn of(
        finds: &'a Finds,
        (files, query): (&'a [&'a str], &'a str),
        foot: Option<&'a str>,
    ) -> Self {
        Self {
            found: finds.of(files, query),
            foot,
        }
    }
}

impl Lines for Footed<'_> {
    fn count(&self) -> usize {
        self.found.count() + usize::from(self.foot.is_some())
    }

    fn entry(&self, index: usize) -> MenuEntry<'_> {
        match self.foot {
            Some(foot) if index == self.found.count() => MenuEntry::Item(MenuItem::new(foot)),
            _ => self.found.entry(index),
        }
    }

    fn plain(&self) -> bool {
        self.found.plain()
    }
}

/// The state of the field of a file, kept by the caller.
#[derive(Clone, Debug)]
pub struct AssetField {
    /// The field itself, as a control that is pressed: a click on it, or Enter or Space, opens
    /// its list. Never greyed: the field greyed as a whole takes no event.
    opener: ButtonState,
    /// The three buttons: take, show, open.
    buttons: [ButtonState; ASSET_TOOLS],
    /// The list, when open.
    list: Menu,
    /// The search at the head of the list.
    search: TextField,
    /// The files found for the search.
    finds: Finds,
    /// The words of the line at the foot of the list that asks the box of files of the system;
    /// none, no such line.
    browse: Option<&'static str>,
    /// Whether its section is too narrow for its three tools: they fold into one « ⋯ », the first
    /// button, which opens them in a menu.
    folded: bool,
    /// The words of the three tools as lines of that menu: take, show, open.
    tool_words: [&'static str; ASSET_TOOLS],
    /// Whether the list open is the menu of its tools (else its files).
    tools_open: bool,
    /// Whether each tool could play when its menu opened.
    playable: [bool; ASSET_TOOLS],
    /// Whether it cannot be played.
    pub disabled: bool,
}

/// Fixed (structure): the tools of a field of a file: take it from the browser, show it there,
/// open it.
pub const ASSET_TOOLS: usize = 3;

/// Fixed (format): the glyphs of the three buttons: take, show, open.
const BUTTONS: [Icon; ASSET_TOOLS] = [Icon::ArrowLeft, Icon::Search, Icon::ArrowDiagonal];

/// Fixed (structure): what each tool of the field means: take, show, open.
const TOOL_INTENTS: [AssetIntent; ASSET_TOOLS] =
    [AssetIntent::Take, AssetIntent::Show, AssetIntent::Open];

impl Default for AssetField {
    fn default() -> Self {
        Self::new()
    }
}

impl AssetField {
    /// A field. Off the images: it allocates the storage of its search.
    pub fn new() -> Self {
        Self {
            opener: ButtonState::AT_REST,
            buttons: [ButtonState::default(); ASSET_TOOLS],
            list: Menu::default(),
            search: TextField::new(FieldKind::Search, "", SEARCH_BYTES),
            finds: Finds::default(),
            browse: None,
            folded: false,
            tool_words: [""; ASSET_TOOLS],
            tools_open: false,
            playable: [false; ASSET_TOOLS],
            disabled: false,
        }
    }

    /// Gives the words of the line at the foot of its list that asks the box of files of the
    /// system (in the language of the window: given again when it changes); none takes the line
    /// away.
    pub fn set_browse(&mut self, words: Option<&'static str>) {
        self.browse = words;
    }

    /// Says whether its section is too narrow for its three tools (`folded`: one « ⋯ » in the room
    /// of one, as every field of a file of the section), and the words of the tools as the lines
    /// of its menu, in the language of the window.
    pub fn set_tools(&mut self, folded: bool, words: [&'static str; ASSET_TOOLS]) {
        if folded != self.folded {
            // The buttons take other places: none stays under the pointer or pressed.
            self.buttons = [ButtonState::default(); ASSET_TOOLS];
        }
        self.folded = folded;
        self.tool_words = words;
    }

    /// The lines of the menu of its tools: the glyph and the words of each, greyed when it could
    /// not play.
    fn tool_lines(&self) -> [MenuEntry<'static>; ASSET_TOOLS] {
        std::array::from_fn(|index| {
            MenuEntry::Item(MenuItem {
                icon: Some((BUTTONS[index], None)),
                disabled: !self.playable[index],
                ..MenuItem::new(self.tool_words[index])
            })
        })
    }

    /// What `intent` of the menu of its tools means.
    fn meant_tool(intent: Intent) -> AssetIntent {
        match intent {
            Intent::Chosen(index) => TOOL_INTENTS
                .get(index)
                .copied()
                .unwrap_or(AssetIntent::Closed),
            Intent::Closed => AssetIntent::Closed,
            _ => AssetIntent::None,
        }
    }

    /// Whether its list is open: the tests read it.
    #[cfg(test)]
    pub fn is_open(&self) -> bool {
        self.list.is_open()
    }

    /// What the pointer looks like over it: the hand (the field opens its list, its buttons
    /// play), or not allowed when it cannot be played or over a button that cannot.
    pub fn cursor(&self) -> super::Cursor {
        match self.button_over() {
            // « ⋯ » plays while the field does: its lines say what cannot.
            Some(index) if !self.folded => {
                super::Cursor::hand(self.disabled || self.buttons[index].disabled())
            }
            _ => super::Cursor::hand(self.disabled),
        }
    }

    /// What the pointer looks like at `point` of the surface of its open list of `files`, `size`
    /// large: the bar of text over its search, the hand over a line.
    pub fn surface_cursor(
        &self,
        look: &Look,
        files: &[&str],
        (size, point): ((i64, i64), (f32, f32)),
    ) -> super::Cursor {
        if self.tools_open {
            let whole = Rect::new(0, 0, size.0, size.1);
            return self
                .list
                .cursor_framed(look, &Entries(&self.tool_lines()), (whole, point));
        }
        let (search, list) = Self::surface_parts(look, size);
        if search.contains(point) {
            return self.search.cursor();
        }
        let found = Footed::of(&self.finds, (files, self.search.text()), self.browse);
        self.list.cursor_framed(look, &found, (list, point))
    }

    /// The button under the pointer, played or not (0 take, 1 show, 2 open): the caller's tooltip
    /// names it, and says why when it cannot play.
    pub fn button_over(&self) -> Option<usize> {
        self.buttons.iter().position(ButtonState::over)
    }

    /// The columns of the field in `rect` (the box of its glyph, the field, the room of its tools:
    /// of one, « ⋯ », when they are folded) and its three buttons, each a box filling the slot of
    /// its tool; folded, the first is « ⋯ » and the others have no room.
    fn parts(&self, look: &Look, rect: Rect) -> (ChooserColumns, [Rect; ASSET_TOOLS]) {
        if self.folded {
            let columns = ChooserColumns::keeping(look, rect, 1);
            let none = Rect::new(columns.tools.right(), columns.tools.y, 0, 0);
            return (columns, [columns.tool(look, 0), none, none]);
        }
        let columns = ChooserColumns::of(look, rect);
        let button = |index: usize| columns.tool(look, index as i64);
        (columns, std::array::from_fn(button))
    }

    /// The field itself in `rect`, between the box of its glyph and the room of its tools.
    pub fn field_in(&self, look: &Look, rect: Rect) -> Rect {
        self.parts(look, rect).0.control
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

    /// What `intent` of the list of `lines` means.
    fn meant(intent: Intent, lines: &Footed<'_>) -> AssetIntent {
        match intent {
            Intent::Chosen(index) => match lines.found.source(index) {
                Some(file) => AssetIntent::Chosen(file),
                None if lines.foot.is_some() && index == lines.found.count() => AssetIntent::Browse,
                None => AssetIntent::Closed,
            },
            Intent::Closed => AssetIntent::Closed,
            _ => AssetIntent::None,
        }
    }

    /// Whether `event` is typed into the search (text, or a key that does not move in the list:
    /// the arrows up and down and the page keys walk the list, Home and End the text).
    fn typed(event: Event<'_>) -> bool {
        matches!(event, Event::Text(_))
            || matches!(event, Event::Key(key, _) if !matches!(
                key,
                Key::Up | Key::Down | Key::PageUp | Key::PageDown | Key::Enter | Key::Escape | Key::Tab
            ))
    }

    /// Takes `event` of the window the field at `rect` (showing `spec`) is in, its list of
    /// `files` and its search in a surface of their own: closed, a click on the field or Enter or
    /// Space opens it, and its buttons play; open, what is
    /// typed goes to the search, the arrows, Enter and Escape to the list, and a press, the wheel
    /// or the loss of the focus there close it.
    pub fn event_field(
        &mut self,
        event: Event<'_>,
        (text, look): (&Text, &Look),
        (rect, spec): (Rect, &AssetSpec<'_>),
        files: &[&str],
    ) -> AssetIntent {
        if self.disabled {
            // Made unplayable while its list is open: the list closes, and the caller is told.
            let open = self.list.is_open();
            self.list.close();
            return if open {
                AssetIntent::Closed
            } else {
                AssetIntent::None
            };
        }
        if !self.list.is_open() {
            return self.closed_event(event, (text, look), (rect, spec));
        }
        if self.tools_open {
            let intent = self.list.event_opener(event, &Entries(&self.tool_lines()));
            return Self::meant_tool(intent);
        }
        if Self::typed(event) {
            let search = Rect::new(0, 0, rect.w, look.control);
            self.search.event(event, search, look, text);
            return AssetIntent::None;
        }
        let found = Footed::of(&self.finds, (files, self.search.text()), self.browse);
        let intent = self.list.event_opener(event, &found);
        Self::meant(intent, &found)
    }

    /// What its open list of `files` and its search open over the content, under the field at
    /// `rect`, if open.
    pub fn surface(
        &self,
        (text, look): (&Text, &Look),
        rect: Rect,
        files: &[&str],
    ) -> Option<Surface> {
        if self.tools_open {
            let list = self
                .list
                .surface((text, look), &Entries(&self.tool_lines()))?;
            let more = self.parts(look, rect).1[0];
            return Some(Surface {
                anchor: more,
                ..list
            });
        }
        let found = Footed::of(&self.finds, (files, self.search.text()), self.browse);
        let list = self.list.surface((text, look), &found)?;
        let field = self.field_in(look, rect);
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
    pub fn event_surface(
        &mut self,
        event: Event<'_>,
        (text, look): (&Text, &Look),
        files: &[&str],
        size: (i64, i64),
    ) -> AssetIntent {
        if !self.list.is_open() {
            return AssetIntent::None;
        }
        if self.tools_open {
            let lines = self.tool_lines();
            let intent = match event {
                Event::Key(..) | Event::FocusLost => {
                    self.list.event_opener(event, &Entries(&lines))
                }
                _ => {
                    let whole = Rect::new(0, 0, size.0, size.1);
                    self.list.event_framed(event, look, &Entries(&lines), whole)
                }
            };
            return Self::meant_tool(intent);
        }
        let (search, list) = Self::surface_parts(look, size);
        let on_search = matches!(event, Event::Down(point, _) if search.contains(point));
        if Self::typed(event) || on_search {
            self.search.event(event, search, look, text);
            return AssetIntent::None;
        }
        let found = Footed::of(&self.finds, (files, self.search.text()), self.browse);
        let intent = match event {
            Event::Key(..) | Event::FocusLost => self.list.event_opener(event, &found),
            _ => self.list.event_framed(event, look, &found, list),
        };
        Self::meant(intent, &found)
    }

    /// Draws its search and its list of `files` at (0, 0) of the canvas of its surface, `size`
    /// large.
    pub fn draw_surface(
        &mut self,
        canvas: &mut Canvas,
        (text, look): (&Text, &Look),
        files: &[&str],
        size: (i64, i64),
    ) {
        if !self.list.is_open() {
            return;
        }
        let whole = Rect::new(0, 0, size.0, size.1);
        paint::surface_frame(canvas, look, whole);
        if self.tools_open {
            self.list
                .draw_framed(canvas, (text, look), &Entries(&self.tool_lines()), whole);
            return;
        }
        let (search, list) = Self::surface_parts(look, size);
        self.search.draw(canvas, text, look, search, "");
        let found = Footed::of(&self.finds, (files, self.search.text()), self.browse);
        self.list.draw_framed(canvas, (text, look), &found, list);
    }

    /// Takes `event` for the field at `rect` showing `spec`, its list closed.
    fn closed_event(
        &mut self,
        event: Event<'_>,
        (text, look): (&Text, &Look),
        (rect, spec): (Rect, &AssetSpec<'_>),
    ) -> AssetIntent {
        let (columns, buttons) = self.parts(look, rect);
        let field = columns.control;
        let search = Self::search_rect(look, field);
        if let Event::Secondary(point, _) = event
            && field.contains(point)
        {
            return AssetIntent::Menu((point.0 as i64, point.1 as i64));
        }
        if event.is_pointer() && self.folded {
            // « ⋯ » opens the menu of the three tools under it.
            let more = &mut self.buttons[0];
            more.set_disabled(false);
            if more.event(event, buttons[0]) == Intent::Pressed {
                self.playable = spec.playable;
                self.tools_open = true;
                self.list.open_under(buttons[0], None);
                return AssetIntent::Opened;
            }
        } else if event.is_pointer() {
            for (index, button) in self.buttons.iter_mut().enumerate() {
                button.set_disabled(!spec.playable[index]);
                if button.event(event, buttons[index]) == Intent::Pressed {
                    return TOOL_INTENTS[index];
                }
            }
        }
        if self.opener.played(event, field, PRESSING_KEYS) {
            self.tools_open = false;
            self.search.replace("");
            self.search.start(search, look, text, search.x as f32);
            self.list.open_under(search, None);
            return AssetIntent::Opened;
        }
        AssetIntent::None
    }

    /// Draws the field at `rect` showing `spec`.
    pub fn draw(
        &self,
        canvas: &mut Canvas,
        text: &Text,
        look: &Look,
        rect: Rect,
        spec: &AssetSpec<'_>,
    ) {
        let disabled = self.disabled;
        let (columns, buttons) = self.parts(look, rect);
        let field = columns.control;
        // The closed box of a list, as a select's.
        let (x, words_end) = Select::draw_closed(canvas, (text, look), field, disabled);
        // The glyph of its kind in its box, tinted while a file is set, quiet when none: never a
        // hole where the other choosers of the panel show a glyph.
        // An empty that means something wears its own glyph, in full ink.
        let (glyph, ink) = match (spec.name, spec.empty_glyph) {
            (Some(_), _) => spec.kind,
            (None, Some(glyph)) => (glyph, look.text),
            (None, None) => (spec.kind.0, look.muted),
        };
        columns.draw_glyph(canvas, (text, look), glyph, look.faded(ink, disabled));
        let room = (words_end - x).max(0);
        let top = text.centred(look.field_style, field.y, field.h);
        let gone = spec.missing && spec.name.is_some();
        let (words, color) = match spec.name {
            Some(name) if gone => (name, look.danger),
            Some(name) => (name, look.text),
            None => (spec.empty, look.muted),
        };
        // The word that says a file is gone is measured first: the name is cut in what it leaves,
        // never the word, so that a file gone is never shown as one set.
        let space = look.gap / HALVES;
        let word = if gone {
            text.width(look.field_style, spec.missing_word)
        } else {
            0
        };
        let name_room = if gone {
            (room - word - space).max(0)
        } else {
            room
        };
        let end = text.draw_within(
            canvas,
            (x, top),
            look.field_style,
            look.faded(color, disabled),
            words,
            name_room,
            Cut::End,
        );
        if gone {
            let left = (words_end - end - space).max(0);
            text.draw_within(
                canvas,
                (end + space, top),
                look.field_style,
                look.faded(look.muted, disabled),
                spec.missing_word,
                left,
                Cut::End,
            );
        }
        if self.folded {
            let mut state = self.buttons[0];
            state.set_disabled(disabled);
            ToolButton::draw_boxed(canvas, (text, look), (Icon::More, buttons[0]), &state);
            return;
        }
        for (index, button) in self.buttons.iter().enumerate() {
            let mut state = *button;
            state.set_disabled(disabled || !spec.playable[index]);
            ToolButton::draw_boxed(
                canvas,
                (text, look),
                (BUTTONS[index], buttons[index]),
                &state,
            );
        }
    }
}
