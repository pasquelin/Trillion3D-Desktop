//! The choice of a model (to generate, to animate): a control that shows the model in use, its
//! picture and its name, and opens under it, without leaving the panel, a list that floats with
//! its search at its head and a line per model (its picture, its name, where it runs). A model
//! that cannot be chosen says why on its line, greyed. The arrows walk the models that can be
//! chosen, Enter takes the one lit, Escape or a press outside closes; only the lines in view are
//! drawn.

use super::combo::{holds, searches};
use super::empty::Align;
use super::scroll::{Rows, Scroller};
use super::surface::{Closes, Side, Surface, SurfaceKeys};
use super::tile::draw_tile_line;
use super::{ButtonState, Event, FieldKind, Intent, Key, Look, Rect, TextField, TileSpec, paint};
use crate::canvas::Canvas;
use crate::icons::{self, Icon};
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
        }
    }

    /// Whether its list is open.
    pub(crate) fn is_open(&self) -> bool {
        self.open
    }

    /// Whether the model at `index` holds the search.
    fn found<M: Models + ?Sized>(&self, models: &M, index: usize) -> bool {
        !self.searching() || holds(models.model(index).title, self.search.text())
    }

    /// Whether a search is on: without one, every model is found and none is read to know it.
    fn searching(&self) -> bool {
        searches(self.search.text())
    }

    /// The count of models found.
    fn found_count<M: Models + ?Sized>(&self, models: &M) -> usize {
        if !self.searching() {
            return models.count();
        }
        (0..models.count())
            .filter(|index| self.found(models, *index))
            .count()
    }

    /// The list of `found` lines under the control at `rect` within `bounds`, its search, and the
    /// view of its lines: as tall as its lines up to the height of the look, over the control when
    /// the room below is short.
    fn list(look: &Look, (rect, bounds): (Rect, Rect), found: usize) -> (Rect, Rect, Rect) {
        Self::inside(look, Self::surface_of(look, rect, found).place(bounds))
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
            keys: SurfaceKeys::Shares,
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
        (0..models.count())
            .filter(|index| self.found(models, *index))
            .nth(place)
    }

    /// The model that can be chosen after (`forward`) or before the one lit, among those found;
    /// the first or the last when none is lit. Gives it and its place among those found.
    fn step<M: Models + ?Sized>(&self, models: &M, forward: bool) -> Option<(usize, usize)> {
        let mut choosable = (0..models.count())
            .filter(|index| self.found(models, *index))
            .enumerate()
            .map(|(place, index)| (index, place))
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

    /// Takes `event` for the control at `rect` of `models`, its list within `bounds`.
    pub(crate) fn event<M: Models + ?Sized>(
        &mut self,
        event: Event<'_>,
        (text, look): (&Text, &Look),
        rect: Rect,
        models: &M,
        bounds: Rect,
    ) -> ModelIntent {
        if !self.open {
            return self.open_at(event, (text, look), rect);
        }
        let found = self.found_count(models);
        let parts = Self::list(look, (rect, bounds), found);
        if let Event::Down(point, _) = event
            && !parts.0.contains(point)
        {
            self.close();
            // A press on the control closes the list; it does not open it again.
            self.button.event(Event::FocusLost, rect);
            return ModelIntent::Closed;
        }
        self.play(event, (text, look), models, parts)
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
            _ => {}
        }
        if self.search.event(event, search, look, text) == Intent::Edited {
            self.lit = None;
            self.scroll.offset = 0;
        }
        ModelIntent::None
    }

    /// Draws the control at `rect` showing the model `chosen` of `models`, or `none` when no model
    /// serves yet.
    pub(crate) fn draw<M: Models + ?Sized>(
        &self,
        canvas: &mut Canvas,
        (text, look): (&Text, &Look),
        rect: Rect,
        (models, chosen): (&M, Option<usize>),
        none: &str,
    ) {
        paint::field_frame(canvas, look, rect, self.button.disabled, None);
        let side = look.glyph_small;
        let chevron = rect.right() - look.button_padding - side;
        let room = Rect::new(
            rect.x,
            rect.y,
            (chevron - look.gap / 2 - rect.x).max(0),
            rect.h,
        );
        let spec = chosen.filter(|index| *index < models.count()).map_or(
            TileSpec {
                kind: (Icon::Bot, look.muted),
                title: none,
                sentence: "",
            },
            |index| TileSpec {
                sentence: "",
                ..models.model(index)
            },
        );
        draw_tile_line(canvas, (text, look), room, &spec, (false, false));
        icons::draw(
            canvas,
            Icon::ChevronDown,
            chevron,
            rect.y + (rect.h - side) / 2,
            side,
            look.muted,
        );
    }

    /// Draws its open list under the control at `rect` within `bounds`, after everything else,
    /// `placeholder` in its empty search.
    pub(crate) fn draw_list<M: Models + ?Sized>(
        &mut self,
        canvas: &mut Canvas,
        (text, look): (&Text, &Look),
        (rect, bounds): (Rect, Rect),
        models: &M,
        placeholder: &str,
    ) {
        if !self.open {
            return;
        }
        let found = self.found_count(models);
        let (frame, search, view) = Self::list(look, (rect, bounds), found);
        paint::floating(canvas, look, frame, look.radius_large);
        self.draw_inside(canvas, (text, look), models, (search, view), placeholder);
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
        let found = self.found_count(models);
        self.search.draw(canvas, text, look, search, placeholder);
        let rows = self.rows(look, view, found);
        let seen = rows.seen();
        let found = (0..models.count()).filter(|index| self.found(models, *index));
        let before = paint::clip(canvas, view);
        for (place, index) in found.enumerate().skip(seen.start).take(seen.len()) {
            let line = rows.place(place);
            let refusal = models.refusal(index);
            let spec = match refusal {
                Some(why) => TileSpec {
                    sentence: why,
                    ..models.model(index)
                },
                None => models.model(index),
            };
            draw_tile_line(
                canvas,
                (text, look),
                line,
                &spec,
                (self.lit == Some(index), false),
            );
            if refusal.is_some() {
                // Greyed over the ground of the list.
                paint::grey(canvas, look, line, look.surface);
            }
        }
        canvas.restore(before);
        self.scroll.draw(canvas, look, view, rows.content());
    }
}
