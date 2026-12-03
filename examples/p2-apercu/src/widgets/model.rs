//! The choice of a model (to generate, to animate): a control that shows the model in use, its
//! picture and its name, and opens under it, without leaving the panel, a list that floats with
//! its search at its head and a line per model (its picture, its name, where it runs). A model
//! that cannot be chosen says why on its line, greyed. The arrows walk the models that can be
//! chosen, Enter takes the one lit, Escape or a press outside closes; only the lines in view are
//! drawn.

use std::cell::Ref;

use super::empty::Align;
use super::found::{Finds, holds};
use super::scroll::{Rows, Scroller};
use super::surface::{Closes, Side, Surface};
use super::tile::draw_picture_line;
use super::{ButtonState, Event, FieldKind, Intent, Key, Look, Rect, TextField, TileSpec, paint};
use crate::canvas::Canvas;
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

/// The state of the choice of a model, kept by the caller.
#[derive(Clone, Debug)]
pub(crate) struct ModelChoice {
    /// The control.
    button: ButtonState,
    /// Whether its list is open.
    open: bool,
    /// The search at the head of the list.
    search: TextField,
    /// The model lit, by its index among all.
    lit: Option<usize>,
    /// The place of the lines of the list and its bar.
    scroll: Scroller,
    /// The models found by the search.
    finds: Finds,
}

impl ModelChoice {
    /// A choice whose search holds `capacity` bytes. Off the images.
    pub(crate) fn new(capacity: usize) -> Self {
        Self {
            button: ButtonState::default(),
            open: false,
            search: TextField::new(FieldKind::Search, "", capacity),
            lit: None,
            scroll: Scroller::default(),
            finds: Finds::default(),
        }
    }

    /// Whether its list is open: the tests read it.
    #[cfg(test)]
    pub(crate) fn is_open(&self) -> bool {
        self.open
    }

    /// Whether the bar of its open list still shows a moment after a scroll: the host then gives
    /// it the clock when the bars hide.
    pub(crate) fn lingers(&self) -> bool {
        self.scroll.lingers()
    }

    /// What the pointer looks like over its control: the hand, a click opening its list.
    pub(crate) fn cursor(&self) -> super::Cursor {
        self.button.cursor()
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
        let (_, search, view) = Self::inside(look, Rect::new(0, 0, size.0, size.1));
        if search.contains(point) {
            return self.search.cursor();
        }
        let rows = self.rows(look, view, self.found_count(models));
        match rows
            .at(point)
            .and_then(|place| self.nth_found(models, place))
        {
            Some(index) => super::Cursor::hand(models.refusal(index).is_some()),
            None => super::Cursor::Default,
        }
    }

    /// The models of `models` found by the search, by their index among all, searched again only
    /// when the words or the models change, never at each image; `None` without a search, when
    /// every model is found and none is read to know it.
    fn kept<M: Models + ?Sized>(&self, models: &M) -> Option<Ref<'_, Vec<usize>>> {
        let query = self.search.text();
        let source = (
            std::ptr::from_ref(models).cast::<()>().addr(),
            models.count(),
        );
        self.finds.kept(source, query, |index| {
            holds(models.model(index).title, query)
        })
    }

    /// The count of models found.
    fn found_count<M: Models + ?Sized>(&self, models: &M) -> usize {
        self.kept(models)
            .map_or_else(|| models.count(), |kept| kept.len())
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

    /// The search and the view of the lines of the list at `frame`.
    fn inside(look: &Look, frame: Rect) -> (Rect, Rect, Rect) {
        let pad = look.menu_padding;
        let search = Rect::new(
            frame.x + pad,
            frame.y + pad,
            (frame.w - 2 * pad).max(0),
            look.control,
        );
        let view_y = search.bottom() + look.gap;
        let view = Rect::new(
            frame.x + pad,
            view_y,
            (frame.w - 2 * pad).max(0),
            (frame.bottom() - pad - view_y).max(0),
        );
        (frame, search, view)
    }

    /// The `found` lines in `view`.
    fn rows(&self, look: &Look, view: Rect, found: usize) -> Rows {
        let rows = Rows {
            view: Rect::new(view.x, view.y, (view.w - look.scroll_room).max(0), view.h),
            pitch: look.tile_row,
            count: found,
            offset: self.scroll.offset,
        };
        Rows {
            offset: rows.within(),
            ..rows
        }
    }

    /// The model at `place` among those found, by its index among all.
    fn nth_found<M: Models + ?Sized>(&self, models: &M, place: usize) -> Option<usize> {
        match self.kept(models) {
            Some(kept) => kept.get(place).copied(),
            None => (place < models.count()).then_some(place),
        }
    }

    /// The model that can be chosen after (`forward`) or before the one lit, among those found;
    /// the first or the last when none is lit. Gives it and its place among those found.
    fn step<M: Models + ?Sized>(&self, models: &M, forward: bool) -> Option<(usize, usize)> {
        let kept = self.kept(models);
        let count = kept
            .as_ref()
            .map_or_else(|| models.count(), |kept| kept.len());
        let index = |place: usize| kept.as_ref().map_or(place, |kept| kept[place]);
        let mut choosable = (0..count)
            .map(|place| (index(place), place))
            .filter(|(index, _)| models.refusal(*index).is_none());
        let lit = self.lit;
        if forward {
            match lit {
                None => choosable.next(),
                Some(lit) => choosable.find(|(index, _)| *index > lit),
            }
        } else {
            choosable
                .take_while(|(index, _)| lit.is_none_or(|lit| *index < lit))
                .last()
        }
    }

    /// Closes the list and clears its search.
    fn close(&mut self) {
        self.open = false;
        self.lit = None;
        self.scroll.offset = 0;
        // Emptied even while it is edited: the next opening starts from every model.
        self.search.replace("");
    }

    /// Opens the list at Enter, Space, Down or a click on the control at `rect`.
    fn open_at(
        &mut self,
        event: Event<'_>,
        (text, look): (&Text, &Look),
        rect: Rect,
    ) -> ModelIntent {
        let opens = matches!(event, Event::Key(Key::Down, _))
            || self.button.event(event, rect) == Intent::Pressed;
        if opens {
            self.open = true;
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
        if !self.open {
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
        self.open
            .then(|| Self::surface_of(look, rect, self.found_count(models)))
    }

    /// Takes `event`, in the pixels of the surface of its list (`size` large).
    pub(crate) fn event_surface<M: Models + ?Sized>(
        &mut self,
        event: Event<'_>,
        (text, look): (&Text, &Look),
        models: &M,
        size: (i64, i64),
    ) -> ModelIntent {
        if !self.open {
            return ModelIntent::None;
        }
        let parts = Self::inside(look, Rect::new(0, 0, size.0, size.1));
        self.play(event, (text, look), models, parts)
    }

    /// Takes `event` for the open list whose frame, search and view of lines are `parts`.
    fn play<M: Models + ?Sized>(
        &mut self,
        event: Event<'_>,
        (text, look): (&Text, &Look),
        models: &M,
        (frame, search, view): (Rect, Rect, Rect),
    ) -> ModelIntent {
        let found = self.found_count(models);
        // Already within the content: the bar below brings its place within it the same way.
        let rows = self.rows(look, view, found);
        if self.scroll.event(event, look, view, rows.content()) {
            return ModelIntent::None;
        }
        match event {
            Event::Key(Key::Escape, _) => {
                self.close();
                return ModelIntent::Closed;
            }
            Event::Key(key @ (Key::Up | Key::Down), _) => {
                if let Some((index, place)) = self.step(models, key == Key::Down) {
                    self.lit = Some(index);
                    self.scroll.offset = rows.reveal(place);
                }
                return ModelIntent::None;
            }
            Event::Key(Key::Enter, _) => {
                return match self.lit {
                    Some(index) => {
                        self.close();
                        ModelIntent::Chosen(index)
                    }
                    None => ModelIntent::None,
                };
            }
            Event::Down(point, _) if !frame.contains(point) => {
                self.close();
                return ModelIntent::Closed;
            }
            Event::Down(point, _) if view.contains(point) => {
                let index = rows
                    .at(point)
                    .and_then(|place| self.nth_found(models, place));
                return match index {
                    Some(index) if models.refusal(index).is_none() => {
                        self.close();
                        ModelIntent::Chosen(index)
                    }
                    _ => ModelIntent::None,
                };
            }
            Event::Move(point, _) if view.contains(point) => {
                self.lit = rows
                    .at(point)
                    .and_then(|place| self.nth_found(models, place))
                    .filter(|index| models.refusal(*index).is_none())
                    .or(self.lit);
            }
            // Tab, or a press in the margin of the frame, would validate the search and leave
            // the typing nowhere while the list stays open: the search keeps the keys.
            Event::Key(Key::Tab, _) => return ModelIntent::None,
            Event::Down(point, _) if !search.contains(point) => return ModelIntent::None,
            _ => {}
        }
        if self.search.event(event, search, look, text) == Intent::Edited {
            self.lit = None;
            self.scroll.offset = 0;
        }
        ModelIntent::None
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
        if !self.open {
            return;
        }
        let (frame, search, view) = Self::inside(look, Rect::new(0, 0, size.0, size.1));
        paint::surface_frame(canvas, look, frame);
        self.draw_inside(canvas, (text, look), models, (search, view), placeholder);
    }

    /// Draws the search at `search` and the lines in view at `view` of its open list.
    fn draw_inside<M: Models + ?Sized>(
        &mut self,
        canvas: &mut Canvas,
        (text, look): (&Text, &Look),
        models: &M,
        (search, view): (Rect, Rect),
        placeholder: &str,
    ) {
        self.search.draw(canvas, text, look, search, placeholder);
        let kept = self.kept(models);
        let found = kept
            .as_ref()
            .map_or_else(|| models.count(), |kept| kept.len());
        let rows = self.rows(look, view, found);
        let before = paint::clip(canvas, view);
        // Only the lines in view are read: the models found before them are stepped over.
        for place in rows.seen() {
            let index = kept.as_ref().map_or(place, |kept| kept[place]);
            let line = rows.place(place);
            let refusal = models.refusal(index);
            let spec = match refusal {
                Some(why) => TileSpec {
                    sentence: why,
                    ..models.model(index)
                },
                None => models.model(index),
            };
            draw_picture_line(canvas, (text, look), line, &spec, self.lit == Some(index));
            if refusal.is_some() {
                // Greyed over the ground of the list.
                paint::grey(canvas, look, line, look.surface);
            }
        }
        canvas.restore(before);
        self.scroll.draw(canvas, look, view, rows.content());
    }
}
