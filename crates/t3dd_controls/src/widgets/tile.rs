//! What shows a thing by its picture: the line with a tile (a glyph on a tile of its kind's color,
//! a title, a sentence under it: the entities to place, the nodes of a palette, the kinds of a new
//! document) and the grid of tiles (the file browser in icons: a picture square, its name
//! under it, cut with an ellipsis, renamed in place by the one field of text). The line or tile
//! chosen is on the soft accent; the tile of a grid under the pointer is on the surface, a line
//! takes no hover; a double click on the one chosen, or Enter, opens it; the arrows move in the
//! grid.

use super::scroll::Rows;
use super::{Event, Key, Look, Rect, TextField, paint};
use crate::canvas::{Canvas, Pixel};
use crate::icons::Icon;
use crate::numbers::{HALVES, TWICE};
use crate::text::{Cut, Style, Text};

/// Fixed (structure): the rows of the card of a thing chosen besides its note: its title, its line,
/// its button.
const CARD_ROWS: i64 = 3;

/// What a line or a tile shows.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct TileSpec<'a> {
    /// Its glyph and the color of its kind.
    pub kind: (Icon, Pixel),
    /// Its title.
    pub title: &'a str,
    /// The sentence under it (a line), empty for none.
    pub sentence: &'a str,
}

/// What a grid or a list of tiles means.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum TileIntent {
    /// Nothing to do.
    None,
    /// The tile at the index is chosen: alone, or added to the choice.
    Choose(usize, bool),
    /// The tile at the index is to be opened (placed, for an entity).
    Open(usize),
}

/// Draws the tile of `kind` at `rect`: its glyph `side` square on a ground of its color, faint
/// and seen through (over the ground of a line chosen too); faded when it cannot be played.
fn draw_tile(
    canvas: &mut Canvas,
    (text, look): (&Text, &Look),
    (rect, side): (Rect, i64),
    (icon, color): (Icon, Pixel),
    disabled: bool,
) {
    let color = look.faded(color, disabled);
    let [first, second, third, _] = color;
    let ground = [first, second, third, look.tile_tint];
    paint::rounded(canvas, rect, look.radius_middle, Some(ground), None);
    text.icon(
        canvas,
        icon,
        rect.centred_x(side),
        rect.centred_y(side),
        side,
        color,
    );
}

/// Draws the ground of a tile of a grid at `place`: the soft accent if chosen, the surface if
/// under the pointer. A line of a list takes no ground under the pointer.
fn draw_ground(canvas: &mut Canvas, look: &Look, place: Rect, (chosen, hover): (bool, bool)) {
    if chosen {
        paint::chosen(canvas, look, place, look.radius_middle);
    } else if hover {
        paint::rounded(canvas, place, look.radius_middle, Some(look.surface), None);
    }
}

/// Draws a line with a tile at `line`, on the soft accent if it is `chosen` (none under the
/// pointer: a line of a list takes no hover): the one line of a thing to add, wherever it is
/// listed.
pub(super) fn draw_tile_line(
    canvas: &mut Canvas,
    (text, look): (&Text, &Look),
    line: Rect,
    spec: &TileSpec<'_>,
    chosen: bool,
) {
    draw_line(canvas, (text, look), line, spec, (chosen, false, false));
}

/// Draws a line with a picture at `line` (a model): the picture fills the box of the line, framed
/// at the small radius on the surface; with no picture to show, the glyph of its kind faint in
/// it. On the soft accent if `chosen`.
pub(super) fn draw_picture_line(
    canvas: &mut Canvas,
    (text, look): (&Text, &Look),
    line: Rect,
    spec: &TileSpec<'_>,
    chosen: bool,
) {
    draw_line(canvas, (text, look), line, spec, (chosen, false, true));
}

/// Draws a line with a tile at `line` that cannot be played (a thing that cannot be added yet):
/// faded, with no ground, whatever the pointer does.
pub(super) fn draw_greyed_line(
    canvas: &mut Canvas,
    (text, look): (&Text, &Look),
    line: Rect,
    spec: &TileSpec<'_>,
) {
    draw_line(canvas, (text, look), line, spec, (false, true, false));
}

/// Draws the frame of a picture at `rect` with no picture in it: the surface, its edge at the
/// small radius, the glyph `icon` faint at its middle.
fn draw_picture(canvas: &mut Canvas, (text, look): (&Text, &Look), rect: Rect, icon: Icon) {
    paint::rounded(
        canvas,
        rect,
        look.radius_small,
        Some(look.surface),
        Some((look.border, look.edge)),
    );
    let side = look.glyph_bar.min(rect.w);
    let ink = crate::canvas::mix(look.surface, look.muted, look.picture_glyph);
    text.icon(
        canvas,
        icon,
        rect.centred_x(side),
        rect.centred_y(side),
        side,
        ink,
    );
}

/// Draws a line with a tile (or a picture, if `picture`) at `line`, on the soft accent if
/// `chosen` (its sentence then in the ink of the text: the muted ink does not read on the
/// accent), faded if `disabled`.
fn draw_line(
    canvas: &mut Canvas,
    (text, look): (&Text, &Look),
    line: Rect,
    spec: &TileSpec<'_>,
    (chosen, disabled, picture): (bool, bool, bool),
) {
    if chosen {
        paint::chosen(canvas, look, line, look.radius_small);
    }
    // The box of the picture: the line less its padding above and under; the tile at its middle,
    // a picture filling it.
    let inset = look.row_padding;
    let (box_side, (tile, glyph)) = ((line.h - TWICE * inset).max(0), look.tile_mark);
    if picture {
        let frame = Rect::new(line.x + inset, line.y + inset, box_side, box_side);
        draw_picture(canvas, (text, look), frame, spec.kind.0);
    } else {
        let tile = tile.min(box_side);
        let at = (
            crate::numbers::centred_in(line.x + inset, box_side, tile),
            line.centred_y(tile),
        );
        draw_tile(
            canvas,
            (text, look),
            (Rect::new(at.0, at.1, tile, tile), glyph.min(tile)),
            spec.kind,
            disabled,
        );
    }
    let x = line.x + inset + box_side + look.gap;
    let room = (line.right() - inset - x).max(0);
    let title = text.line_height(Style::Row);
    let words = if spec.sentence.is_empty() {
        0
    } else {
        text.line_height(Style::Caption)
    };
    let top = line.centred_y(title + words);
    text.draw_within(
        canvas,
        (x, top),
        Style::Row,
        look.faded(look.text, disabled),
        spec.title,
        room,
        Cut::End,
    );
    if !spec.sentence.is_empty() {
        text.draw_within(
            canvas,
            (x, top + title),
            Style::Caption,
            look.faded(if chosen { look.text } else { look.muted }, disabled),
            spec.sentence,
            room,
            Cut::End,
        );
    }
}

/// The state of a list or a grid of tiles, kept by the caller with its choice.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Tiles {
    /// The tile under the pointer.
    hover: Option<usize>,
    /// The tile chosen.
    pub chosen: Option<usize>,
    /// How many of them, from the first, are played: the others are greyed, neither chosen nor
    /// lit; none, all are.
    pub ready: Option<usize>,
}

/// How tiles lie.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum TileLay {
    /// A grid of tiles of the side given, their name under them.
    Grid(i64),
    /// A row of square cards of the side given (the templates of a new document): each a field
    /// holding the glyph of its kind in its color and its name under the glyph.
    Cards(i64),
}

impl TileLay {
    /// The side of a tile across, and the space between two, of a lay in rows and columns.
    fn cell(self, look: &Look) -> (i64, i64) {
        match self {
            Self::Grid(side) => (side, look.gap),
            Self::Cards(side) => (side, look.card.1),
        }
    }
}

impl Tiles {
    /// The tile under the pointer, if any.
    pub fn hovered(&self) -> Option<usize> {
        self.hover
    }

    /// How many of `count` tiles are played, from the first.
    fn playable(&self, count: usize) -> usize {
        self.ready.map_or(count, |ready| ready.min(count))
    }

    /// The greyed tile under `point` of `count` tiles in `rect`, and where it lies.
    pub fn greyed_at(
        &self,
        (text, look): (&Text, &Look),
        rect: Rect,
        (lay, count): (TileLay, usize),
        point: (f32, f32),
    ) -> Option<Rect> {
        Self::at(text, look, (rect, 0), (lay, count), point)
            .filter(|index| *index >= self.playable(count))
            .map(|index| Self::place(text, look, (rect, 0), lay, index))
    }

    /// What the pointer looks like over it: the hand, every tile being chosen by a click.
    pub fn cursor(&self) -> super::Cursor {
        super::Cursor::hand(false)
    }

    /// What the pointer looks like over `point` of `count` tiles in `rect` scrolled by `offset`:
    /// the hand over a tile, the arrow between them and after the last.
    pub fn cursor_at(
        &self,
        (text, look): (&Text, &Look),
        (rect, offset): (Rect, i64),
        (lay, count): (TileLay, usize),
        point: (f32, f32),
    ) -> super::Cursor {
        let under = Self::at(text, look, (rect, offset), (lay, count), point);
        if under.is_some_and(|index| index < self.playable(count)) {
            self.cursor()
        } else {
            super::Cursor::Default
        }
    }

    /// The columns of a lay in `rect`.
    fn columns(look: &Look, lay: TileLay, rect: Rect) -> usize {
        let (side, space) = lay.cell(look);
        usize::try_from((rect.w + space) / (side + space).max(1))
            .unwrap_or(1)
            .max(1)
    }

    /// The height of a line of tiles of a lay, and the pixels from its top to the top of the next.
    fn heights(text: &Text, look: &Look, lay: TileLay) -> (i64, i64) {
        match lay {
            TileLay::Grid(side) => {
                let height = side + look.gap / HALVES + text.line_height(Style::Row);
                (height, height + look.gap)
            }
            TileLay::Cards(side) => (side, side + look.card.1),
        }
    }

    /// The place of the tile `index` in `rect` scrolled by `offset`.
    pub fn place(
        text: &Text,
        look: &Look,
        (rect, offset): (Rect, i64),
        lay: TileLay,
        index: usize,
    ) -> Rect {
        let columns = Self::columns(look, lay, rect);
        let (column, row) = (index % columns, index / columns);
        let (column, row) = (
            i64::try_from(column).unwrap_or(0),
            i64::try_from(row).unwrap_or(0),
        );
        let (height, pitch) = Self::heights(text, look, lay);
        let y = rect.y + row * pitch - offset;
        let (side, space) = lay.cell(look);
        Rect::new(rect.x + column * (side + space), y, side, height)
    }

    /// The lines of `count` tiles in `rect` scrolled by `offset`, as many tiles to a line as fit.
    fn lines(
        text: &Text,
        look: &Look,
        (rect, offset): (Rect, i64),
        (lay, count): (TileLay, usize),
    ) -> Rows {
        Rows {
            view: rect,
            pitch: Self::heights(text, look, lay).1,
            count: count.div_ceil(Self::columns(look, lay, rect)),
            offset,
        }
    }

    /// The tile under `point`, of `count` in `rect` scrolled by `offset`: found from its line and
    /// its column, not by looking at every tile.
    fn at(
        text: &Text,
        look: &Look,
        (rect, offset): (Rect, i64),
        (lay, count): (TileLay, usize),
        point: (f32, f32),
    ) -> Option<usize> {
        let line = Self::lines(text, look, (rect, offset), (lay, count)).at(point)?;
        let (side, space) = lay.cell(look);
        let column = ((point.0 - rect.x as f32) / (side + space).max(1) as f32).floor();
        let columns = Self::columns(look, lay, rect);
        let column = (column >= 0.0 && column < columns as f32).then_some(column as usize)?;
        let index = line.saturating_mul(columns).saturating_add(column);
        (index < count && Self::place(text, look, (rect, offset), lay, index).contains(point))
            .then_some(index)
    }

    /// Takes `event` for `count` tiles in `rect` scrolled by `offset`.
    pub fn event(
        &mut self,
        event: Event<'_>,
        (text, look): (&Text, &Look),
        (rect, offset): (Rect, i64),
        (lay, count): (TileLay, usize),
    ) -> TileIntent {
        // A source that shrank: no tile past its end stays chosen or under the pointer.
        self.chosen = self.chosen.filter(|index| *index < count);
        self.hover = self.hover.filter(|index| *index < count);
        let lay_count = (lay, count);
        let count = self.playable(count);
        let under = |point| {
            Self::at(text, look, (rect, offset), lay_count, point).filter(|index| *index < count)
        };
        let columns = Self::columns(look, lay, rect);
        let last = count.saturating_sub(1);
        // A page: as many whole rows as the view shows, one at least.
        let lines = Self::lines(text, look, (rect, offset), (lay, count));
        let page = usize::try_from(lines.view.h / lines.pitch.max(1))
            .unwrap_or(0)
            .max(1)
            .saturating_mul(columns);
        // The first key with none chosen takes the first tile (the last going back); left and
        // right pass to the row next at its ends; up and down stay on the first row and on the
        // last, down over a shorter last row takes its last.
        let step = |forward: bool, by: usize| match self.chosen {
            None if forward => 0,
            None => last,
            Some(from) if forward => match from.checked_add(by) {
                Some(to) if to <= last => to,
                _ if from / columns < last / columns => last,
                _ => from,
            },
            Some(from) => from.checked_sub(by).unwrap_or(from),
        };
        let moved = match event {
            Event::Move(point, _) => {
                self.hover = under(point);
                return TileIntent::None;
            }
            Event::Down(point, mods) => {
                return match under(point) {
                    // The second press of a double click on the tile chosen opens it.
                    Some(index) if mods.double && self.chosen == Some(index) && !mods.command => {
                        TileIntent::Open(index)
                    }
                    Some(index) => {
                        self.chosen = Some(index);
                        TileIntent::Choose(index, mods.command)
                    }
                    None => TileIntent::None,
                };
            }
            Event::Key(Key::Enter, _) => {
                return self.chosen.map_or(TileIntent::None, TileIntent::Open);
            }
            // The pointer gone from the window, or the window no longer active: no tile stays lit.
            Event::FocusLost => {
                self.hover = None;
                return TileIntent::None;
            }
            _ if count == 0 => return TileIntent::None,
            Event::Key(Key::Right, _) => step(true, 1),
            Event::Key(Key::Left, _) => step(false, 1),
            Event::Key(Key::Down, _) => step(true, columns),
            Event::Key(Key::Up, _) => step(false, columns),
            Event::Key(Key::PageDown, _) => step(true, page),
            Event::Key(Key::PageUp, _) => step(false, page),
            Event::Key(Key::Home, _) => 0,
            Event::Key(Key::End, _) => last,
            _ => return TileIntent::None,
        };
        // A key that moves nothing does nothing.
        if self.chosen == Some(moved) {
            return TileIntent::None;
        }
        self.chosen = Some(moved);
        TileIntent::Choose(moved, false)
    }

    /// Draws the tiles of `specs` in `rect` scrolled by `offset`, only those in view; the tile
    /// `renamed`, if any, shows the field of its name.
    pub fn draw(
        &self,
        canvas: &mut Canvas,
        (text, look): (&Text, &Look),
        (rect, offset): (Rect, i64),
        (lay, specs): (TileLay, &[TileSpec<'_>]),
        renamed: Option<(usize, &mut TextField)>,
    ) {
        let count = (lay, specs.len());
        let spec = |index: usize| specs[index];
        self.draw_each(canvas, (text, look), (rect, offset), count, &spec, renamed);
    }

    /// Draws `count` tiles as [`Self::draw`] does, each as `spec` says it by its index: asked for
    /// those in view alone, whatever their count.
    pub fn draw_each<'s>(
        &self,
        canvas: &mut Canvas,
        (text, look): (&Text, &Look),
        (rect, offset): (Rect, i64),
        (lay, count): (TileLay, usize),
        spec: &dyn Fn(usize) -> TileSpec<'s>,
        mut renamed: Option<(usize, &mut TextField)>,
    ) {
        let columns = Self::columns(look, lay, rect);
        let seen = Self::lines(text, look, (rect, offset), (lay, count)).seen();
        let first = seen.start.saturating_mul(columns).min(count);
        let end = seen.end.saturating_mul(columns).min(count);
        let before = paint::clip(canvas, rect);
        for index in first..end {
            let spec = &spec(index);
            let place = Self::place(text, look, (rect, offset), lay, index);
            let chosen = self.chosen == Some(index);
            let field = match renamed.as_mut() {
                Some((at, field)) if *at == index => Some(&mut **field),
                _ => None,
            };
            match lay {
                TileLay::Grid(side) => {
                    draw_ground(canvas, look, place, (chosen, self.hover == Some(index)));
                    Self::draw_cell(canvas, (text, look), (place, side), spec, field)
                }
                TileLay::Cards(_) => Self::draw_card(
                    canvas,
                    (text, look),
                    place,
                    spec,
                    (
                        chosen,
                        self.hover == Some(index),
                        index >= self.playable(count),
                    ),
                ),
            }
        }
        canvas.restore(before);
    }

    /// Draws a card at `card`: a field, on the soft accent if `chosen`, raised if under the
    /// pointer, faded if `disabled`; the glyph of its kind in its color and its name under it, the
    /// two at its middle.
    fn draw_card(
        canvas: &mut Canvas,
        (text, look): (&Text, &Look),
        card: Rect,
        spec: &TileSpec<'_>,
        (chosen, hover, disabled): (bool, bool, bool),
    ) {
        let ground = if chosen {
            look.accent_soft
        } else if hover {
            look.elevated
        } else {
            look.surface
        };
        // Its edge stays the same whatever its ground.
        paint::rounded(
            canvas,
            card,
            look.radius_small,
            Some(ground),
            Some((look.border, look.edge)),
        );
        let (glyph, space, padding) = look.card;
        let words = text.line_height(Style::Label);
        let top = card.centred_y(glyph + space + words);
        let (icon, color) = spec.kind;
        let color = look.faded(color, disabled);
        text.icon(canvas, icon, card.centred_x(glyph), top, glyph, color);
        let room = (card.w - TWICE * padding).max(0);
        let fitted = text.fit_cut(Style::Label, spec.title, room, Cut::End);
        let x = card.centred_x(fitted.width());
        text.draw_fitted(
            canvas,
            (x, top + glyph + space),
            Style::Label,
            look.faded(look.text, disabled),
            fitted,
        );
    }

    /// Draws a tile of a grid at `cell`, its picture `side` square, its name under it.
    fn draw_cell(
        canvas: &mut Canvas,
        (text, look): (&Text, &Look),
        (cell, side): (Rect, i64),
        spec: &TileSpec<'_>,
        rename: Option<&mut TextField>,
    ) {
        draw_tile(
            canvas,
            (text, look),
            (
                Rect::new(cell.x, cell.y, side, side),
                (side / HALVES).max(look.glyph_row),
            ),
            spec.kind,
            false,
        );
        let name = Rect::new(
            cell.x,
            cell.y + side + look.gap / HALVES,
            cell.w,
            text.line_height(Style::Row),
        );
        match rename {
            Some(field) => field.draw(canvas, text, look, name, ""),
            None => {
                let fitted = text.fit_cut(Style::Row, spec.title, name.w, Cut::End);
                let x = name.centred_x(fitted.width());
                text.draw_fitted(canvas, (x, name.y), Style::Row, look.text, fitted);
            }
        }
    }
}

/// The card of a thing chosen among tiles (a template of the library, a recent document), in the
/// column at the end of the tiles: its picture (the glyph of its kind, tinted, on a block) taking
/// what the rest leaves, its title, a line muted under it, a note under that if it has one (what
/// else its tile does), and its button at the foot, at the end.
pub struct TileCard;

impl TileCard {
    /// Draws the card of `spec` in `rect`, `line` under its title and `note` under it (empty for
    /// none), and its button of `words`, `kind` and `state` when it holds under them; where the
    /// button lies, if it is drawn.
    pub fn draw(
        canvas: &mut Canvas,
        (text, look): (&Text, &Look),
        rect: Rect,
        (spec, line, note): (&TileSpec<'_>, &str, &str),
        (words, kind, state): (&str, super::ButtonKind, &super::ButtonState),
    ) -> Option<Rect> {
        let row = look.control;
        let gap = look.field_padding;
        // The title and its line, the note if any, the button: a row each.
        let rows = CARD_ROWS + i64::from(!note.is_empty());
        let side = (rect.h - rows * row - TWICE * gap).clamp(0, rect.w.max(0));
        let picture = Rect::new(rect.centred_x(side), rect.y, side, side);
        super::draw_block(canvas, look, picture, false);
        let (icon, tint) = spec.kind;
        super::Glyph::put_in(canvas, text, icon, (picture, look.card_glyph), tint);
        let title = picture.bottom() + gap;
        super::Words::write(
            canvas,
            text,
            (rect.x, title, row),
            (Style::Title, look.text),
            spec.title,
            rect.w,
        );
        super::Words::write(
            canvas,
            text,
            (rect.x, title + row, row),
            (Style::Row, look.muted),
            line,
            rect.w,
        );
        if !note.is_empty() {
            super::Words::write(
                canvas,
                text,
                (rect.x, title + TWICE * row, row),
                (Style::Row, look.muted),
                note,
                rect.w,
            );
        }
        let width = super::Button::width(text, look, words).min(rect.w);
        let button = Rect::new(rect.right() - width, rect.bottom() - row, width, row);
        if button.y < title + (rows - 1) * row {
            return None;
        }
        super::Button::draw(canvas, text, look, button, (words, kind), state);
        Some(button)
    }
}
