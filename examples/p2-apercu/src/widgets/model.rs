//! The choice of a model (to generate, to animate): a control that shows the model in use, its
//! picture and its name, and opens under it, without leaving the panel, a list that floats with
//! its search at its head and a line per model (its picture, its name, where it runs). A model
//! that cannot be chosen says why on its line, greyed. The list is the one floating list of the
//! widgets ([`super::menu`]), as a list of pictures with its bar: the arrows walk the models that
//! can be chosen, Enter takes the one lit, Escape or a press outside closes; only the lines in view
//! are drawn.

use std::cell::Ref;

use super::empty::Align;
use super::found::{Finds, holds};
use super::menu::{Lines, Menu, MenuEntry, MenuItem, Pictures};
use super::surface::{Closes, Side, Surface};
use super::tile::draw_picture_line;
use super::{ButtonState, Event, FieldKind, Intent, Key, Look, Rect, TextField, TileSpec, paint};
use crate::canvas::{Canvas, Pixel};
use crate::icons::Icon;
use crate::text::Text;

/// The models to choose from, read one by one: no list is built for them.
pub(crate) trait Models {
    /// The count of models.
    fn count(&self) -> usize;
    /// What the model at `index` shows: its picture, its name, where it runs.
    fn model(&self, index: usize) -> TileSpec<'_>;
    /// Why the model at `index` cannot be chosen, in the words of the caller; none when it can.
    fn refusal(&self, index: usize) -> Option<&str>;
}

/// What the choice of a model means.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum ModelIntent {
    /// Nothing to do.
    None,
    /// The list opened.
    Opened,
    /// The list closed with no choice.
    Closed,
    /// The model at the index is chosen.
    Chosen(usize),
}

/// The models found by the search, as the lines of the floating list: each its picture, its name
/// over where it runs, or greyed over why it cannot be chosen.
struct Listed<'a, M: Models + ?Sized> {
    /// Every model.
    models: &'a M,
    /// The indices among all of the models found; `None` without a search, every model found.
    kept: Option<Ref<'a, Vec<usize>>>,
}

impl<M: Models + ?Sized> Listed<'_, M> {
    /// The index among all of the model at `place` among those found.
    fn source(&self, place: usize) -> Option<usize> {
        match &self.kept {
            Some(kept) => kept.get(place).copied(),
            None => (place < self.models.count()).then_some(place),
        }
    }

    /// The line of the model at `index` among all, and its picture: its name over where it runs,
    /// or greyed over why it cannot be chosen; the model read once.
    fn line(&self, index: usize) -> (MenuItem<'_>, (Icon, Pixel)) {
        let model = self.models.model(index);
        let refusal = self.models.refusal(index);
        let item = MenuItem {
            disabled: refusal.is_some(),
            sentence: refusal.unwrap_or(model.sentence),
            ..MenuItem::new(model.title)
        };
        (item, model.kind)
    }
}

impl<M: Models + ?Sized> Lines for Listed<'_, M> {
    fn count(&self) -> usize {
        self.kept
            .as_ref()
            .map_or_else(|| self.models.count(), |kept| kept.len())
    }

    fn entry(&self, place: usize) -> MenuEntry<'_> {
        match self.source(place) {
            Some(index) => MenuEntry::Item(self.line(index).0),
            None => MenuEntry::Separator,
        }
    }

    fn pictured(&self) -> bool {
        true
    }
}

impl<M: Models + ?Sized> Pictures for Listed<'_, M> {
    fn picture_line(&self, place: usize) -> Option<(MenuItem<'_>, (Icon, Pixel))> {
        self.source(place).map(|index| self.line(index))
    }
}

/// Where the press under way on the open list went down: what it ends on is given to it.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Pressed {
    /// On the search.
    Search,
    /// On the list (its lines, its bar).
    List,
    /// In the margin of the frame: its release does nothing.
    Margin,
}

impl Pressed {
    /// Whether what the press went down on is the search, and whether it is the list.
    fn goes_to(self) -> (bool, bool) {
        (self == Self::Search, self == Self::List)
    }
}

/// The state of the choice of a model, kept by the caller.
#[derive(Clone, Debug)]
pub(crate) struct ModelChoice {
    /// The control.
    button: ButtonState,
    /// The list, when open, with its bar.
    list: Menu,
    /// The search at the head of the list.
    search: TextField,
    /// The models found by the search.
    finds: Finds,
    /// Where the press under way on the open list went down, if one is under way.
    pressed: Option<Pressed>,
}

impl ModelChoice {
    /// A choice whose search holds `capacity` bytes. Off the images.
    pub(crate) fn new(capacity: usize) -> Self {
        Self {
            button: ButtonState::default(),
            list: Menu::barred(),
            search: TextField::new(FieldKind::Search, "", capacity),
            finds: Finds::default(),
            pressed: None,
        }
    }

    /// Whether its list is open: the tests read it.
    #[cfg(test)]
    pub(crate) fn is_open(&self) -> bool {
        self.list.is_open()
    }

    /// Whether the bar of its open list still shows a moment after a scroll: the host then gives
    /// it the clock when the bars hide.
    pub(crate) fn lingers(&self) -> bool {
        self.list.lingers()
    }

    /// What the pointer looks like over its control: the hand, a click opening its list.
    pub(crate) fn cursor(&self) -> super::Cursor {
        self.button.cursor()
    }

    /// The models of `models` found by the search `query` in `finds`, as lines of the list:
    /// searched again only when the words or the models change, never at each image.
    fn listed<'a, M: Models + ?Sized>(
        finds: &'a Finds,
        query: &str,
        models: &'a M,
    ) -> Listed<'a, M> {
        let source = (
            std::ptr::from_ref(models).cast::<()>().addr(),
            models.count(),
        );
        let kept = finds.kept(source, query, |index| {
            holds(models.model(index).title, query)
        });
        Listed { models, kept }
    }

    /// What the pointer looks like at `point` of the surface of its open list of `models`, `size`
    /// large: the bar of text over its search, the hand over a model, not allowed over a model
    /// that cannot be chosen.
    pub(crate) fn surface_cursor<M: Models + ?Sized>(
        &self,
        look: &Look,
        models: &M,
        (size, point): ((i64, i64), (f32, f32)),
    ) -> super::Cursor {
        let (_, search, list) = Self::inside(look, Rect::new(0, 0, size.0, size.1));
        if search.contains(point) {
            return self.search.cursor();
        }
        let listed = Self::listed(&self.finds, self.search.text(), models);
        self.list.cursor_framed(look, &listed, (list, point))
    }

    /// Where the line `place` among the models found lies in the surface of its open list, `size`
    /// large, if it is seen there (the self-test points at it).
    pub(crate) fn line_rect<M: Models + ?Sized>(
        &self,
        look: &Look,
        models: &M,
        (size, place): ((i64, i64), usize),
    ) -> Option<Rect> {
        let (_, _, list) = Self::inside(look, Rect::new(0, 0, size.0, size.1));
        let listed = Self::listed(&self.finds, self.search.text(), models);
        self.list.framed_line_rect(look, &listed, (list, place))
    }

    /// The surface of a list of `found` lines under the control at `rect`: as tall as its search
    /// and its lines up to the height of the look, down to one line.
    fn surface_of(look: &Look, rect: Rect, found: usize) -> Surface {
        let pad = look.menu_padding;
        let found = i64::try_from(found).unwrap_or(i64::MAX);
        let lines = found.saturating_mul(look.tile_row).max(look.tile_row);
        let head = look.control + look.gap + 2 * pad;
        let height = (head + lines).min(look.flyout_height);
        let width = rect.w.max(look.menu_min_width);
        Surface {
            anchor: rect,
            side: Side::Below,
            align: Align::Start,
            gap: look.menu_gap,
            size: (width, height),
            least: (width, height.min(head + look.tile_row)),
            pointer_through: false,
            closes: Closes::ALL,
        }
    }

    /// The frame of the surface at `frame`, its search, and where the floating list lies under the
    /// search (its lines start a gap under the search, within the margin of the frame).
    fn inside(look: &Look, frame: Rect) -> (Rect, Rect, Rect) {
        let pad = look.menu_padding;
        let search = Rect::new(
            frame.x + pad,
            frame.y + pad,
            (frame.w - 2 * pad).max(0),
            look.control,
        );
        // The list lays its lines a margin within its frame: its frame starts a margin above them.
        let list_y = search.bottom() + look.gap - pad;
        let list = Rect::new(
            frame.x,
            list_y,
            (frame.w - pad).max(0),
            (frame.bottom() - list_y).max(0),
        );
        (frame, search, list)
    }

    /// Closes the list and clears its search.
    fn close(&mut self) {
        self.list.close();
        self.pressed = None;
        // Emptied even while it is edited: the next opening starts from every model.
        self.search.replace("");
    }

    /// Opens the list at Down or a click on the control at `rect`.
    fn open_at(
        &mut self,
        event: Event<'_>,
        (text, look): (&Text, &Look),
        rect: Rect,
    ) -> ModelIntent {
        let opens = matches!(event, Event::Key(Key::Down, _))
            || self.button.event(event, rect) == Intent::Pressed;
        if opens {
            self.list.open_under(rect, None);
            self.search.start(Rect::default(), look, text, 0.0);
            return ModelIntent::Opened;
        }
        ModelIntent::None
    }

    /// Takes `event` of the window the control at `rect` is in, its list in a surface of its own
    /// `size` large when open: closed, Down or a click opens it; open, what is typed searches,
    /// the arrows, Enter and Escape go to the list, and a press, the wheel or the loss of the
    /// focus there close it.
    pub(crate) fn event_field<M: Models + ?Sized>(
        &mut self,
        event: Event<'_>,
        (text, look): (&Text, &Look),
        (rect, models): (Rect, &M),
        size: (i64, i64),
    ) -> ModelIntent {
        if !self.list.is_open() {
            return self.open_at(event, (text, look), rect);
        }
        match event {
            Event::Down(..) | Event::Secondary(..) | Event::Wheel(..) | Event::FocusLost => {
                self.close();
                self.button.event(Event::FocusLost, rect);
                ModelIntent::Closed
            }
            Event::Key(..) | Event::Text(_) => {
                let parts = Self::inside(look, Rect::new(0, 0, size.0, size.1));
                self.play(event, (text, look), models, parts)
            }
            _ => ModelIntent::None,
        }
    }

    /// What its open list of `models` opens over the content, under the control at `rect`, if
    /// open.
    pub(crate) fn surface<M: Models + ?Sized>(
        &self,
        look: &Look,
        rect: Rect,
        models: &M,
    ) -> Option<Surface> {
        self.list.is_open().then(|| {
            let found = Self::listed(&self.finds, self.search.text(), models).count();
            Self::surface_of(look, rect, found)
        })
    }

    /// Takes `event`, in the pixels of the surface of its list (`size` large).
    pub(crate) fn event_surface<M: Models + ?Sized>(
        &mut self,
        event: Event<'_>,
        (text, look): (&Text, &Look),
        models: &M,
        size: (i64, i64),
    ) -> ModelIntent {
        if !self.list.is_open() {
            return ModelIntent::None;
        }
        let parts = Self::inside(look, Rect::new(0, 0, size.0, size.1));
        self.play(event, (text, look), models, parts)
    }

    /// What `intent` of the list of the models found means: a choice closes the list.
    fn meant<M: Models + ?Sized>(&mut self, intent: Intent, models: &M) -> ModelIntent {
        match intent {
            Intent::Chosen(place) => {
                let index = Self::listed(&self.finds, self.search.text(), models).source(place);
                self.close();
                index.map_or(ModelIntent::Closed, ModelIntent::Chosen)
            }
            Intent::Closed => {
                self.close();
                ModelIntent::Closed
            }
            _ => ModelIntent::None,
        }
    }

    /// Takes `event` for the open list whose frame, search and list are `parts`: the keys that
    /// walk and choose go to the list, the rest of the keys and the text to the search; a press
    /// goes to what it went down on, and so do its moves and its release; the wheel goes to the
    /// list only over it; a move with no press lights both (the button of the search, a line), and
    /// the pointer gone from the window puts both out.
    fn play<M: Models + ?Sized>(
        &mut self,
        event: Event<'_>,
        (text, look): (&Text, &Look),
        models: &M,
        (frame, search, list): (Rect, Rect, Rect),
    ) -> ModelIntent {
        let (to_search, to_list) = match event {
            Event::Key(Key::Escape, _) => {
                self.close();
                return ModelIntent::Closed;
            }
            // Tab would validate the search and leave the typing nowhere while the list stays
            // open: the search keeps the keys.
            Event::Key(Key::Tab, _) => return ModelIntent::None,
            Event::Key(Key::Up | Key::Down | Key::PageUp | Key::PageDown | Key::Enter, _) => {
                (false, true)
            }
            Event::Key(..) | Event::Text(_) => (true, false),
            // A press under way ends with the focus: its release will never come; the thumb of
            // the list it held is let go.
            Event::FocusLost => {
                self.pressed = None;
                (true, true)
            }
            Event::Down(point, _) if !frame.contains(point) => {
                self.close();
                return ModelIntent::Closed;
            }
            Event::Down(point, _) => {
                let pressed = if search.contains(point) {
                    Pressed::Search
                } else if list.contains(point) {
                    Pressed::List
                } else {
                    Pressed::Margin
                };
                self.pressed = Some(pressed);
                pressed.goes_to()
            }
            // The pointer gone from the window puts out what it lit in both, a press held or not.
            Event::Move(..) if event.is_pointer_gone() => (true, true),
            Event::Move(..) => self.pressed.map_or((true, true), Pressed::goes_to),
            Event::Up(..) => self.pressed.take().map_or((false, false), Pressed::goes_to),
            Event::Wheel(point, _) => (false, list.contains(point)),
            Event::Tick(_) => (false, true),
            _ => (false, false),
        };
        let mut meant = ModelIntent::None;
        if to_list {
            let listed = Self::listed(&self.finds, self.search.text(), models);
            let intent = if let Event::Key(..) = event {
                // The lines a page moves by, measured before a key that no pointer measured.
                self.list.fit_page(look, &listed, list);
                self.list.event_opener(event, &listed)
            } else {
                self.list.event_framed(event, look, &listed, list)
            };
            drop(listed);
            meant = self.meant(intent, models);
        }
        if to_search
            && self.list.is_open()
            && self.search.event(event, search, look, text) == Intent::Edited
        {
            self.list.back_to_top();
        }
        meant
    }

    /// The height of the control: its picture as high as a control, the space of a line of a list
    /// above and under it (the name over the sentence takes more than a control).
    pub(crate) fn height(look: &Look) -> i64 {
        look.control + 2 * look.row_padding
    }

    /// Draws the control at `rect` showing the model `chosen` of `models` (its picture, its name
    /// over where it runs), or `none` when no model serves yet. No chevron: the whole field is the
    /// button.
    pub(crate) fn draw<M: Models + ?Sized>(
        &self,
        canvas: &mut Canvas,
        (text, look): (&Text, &Look),
        rect: Rect,
        (models, chosen): (&M, Option<usize>),
        none: &str,
    ) {
        paint::field_frame(canvas, look, rect, self.button.disabled, None);
        let spec = chosen.filter(|index| *index < models.count()).map_or(
            TileSpec {
                kind: (Icon::Bot, look.muted),
                title: none,
                sentence: "",
            },
            |index| models.model(index),
        );
        draw_picture_line(canvas, (text, look), rect, &spec, false);
    }

    /// Draws its open list of `models` at (0, 0) of the canvas of its surface, `size` large,
    /// `placeholder` in its empty search.
    pub(crate) fn draw_surface<M: Models + ?Sized>(
        &mut self,
        canvas: &mut Canvas,
        (text, look): (&Text, &Look),
        models: &M,
        placeholder: &str,
        size: (i64, i64),
    ) {
        if !self.list.is_open() {
            return;
        }
        let (frame, search, list) = Self::inside(look, Rect::new(0, 0, size.0, size.1));
        paint::surface_frame(canvas, look, frame);
        self.search.draw(canvas, text, look, search, placeholder);
        let listed = Self::listed(&self.finds, self.search.text(), models);
        self.list.draw_pictures(canvas, (text, look), &listed, list);
    }
}
