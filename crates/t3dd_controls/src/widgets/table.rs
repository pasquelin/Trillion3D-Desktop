//! A table with columns: a head that sorts (a click sorts up, a second down, a third back to the
//! order of the data when the table allows it), its rows the height of a control, the row chosen
//! on the soft accent and no ground under the pointer (a list does not take a hover); only the
//! rows in view are drawn. Its rows scroll under the head as every list does, by the one
//! [`Scroller`] and its bar, in the room kept at their end. A narrow table lets go of columns in
//! the order they give, the first column always kept.
//!
//! The head of the columns is its own component ([`ColumnHead`]): the titles, the order shown by
//! a chevron, the columns let go when narrow; it stays out of what scrolls, over a table or over a
//! tree with columns, and gives both one geometry ([`ColumnHead::spans`]).

use super::scroll::{Rows, Scroller};
use super::{Event, Key, Look, Rect, paint};
use crate::canvas::{Canvas, Pixel};
use crate::icons::Icon;
use crate::numbers::{HALVES, TWICE};
use crate::text::{Cut, Style, Text};

/// A column of a table.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Column<'a> {
    /// Its title.
    pub title: &'a str,
    /// Its width in pixels; the first column takes what the others leave.
    pub width: i64,
    /// When the table is narrow, the order it is let go in (1 first, 0 never).
    pub drops: u8,
    /// Whether its values are read as numbers (aligned to the end, digits of one width).
    pub numeric: bool,
}

/// The cells of a table, read one by one: no list is built for them.
pub trait Cells {
    /// The count of rows.
    fn rows(&self) -> usize;
    /// The text of the cell at `row`, `column`.
    fn cell(&self, row: usize, column: usize) -> &str;
    /// The glyph before the first cell of `row`: none, unless the data has one.
    fn glyph(&self, _row: usize) -> Option<Icon> {
        None
    }
    /// Whether `row` is greyed: shown and chosen as any other, but nothing opens it.
    fn greyed(&self, _row: usize) -> bool {
        false
    }
}

/// The order of a column.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Order {
    /// Up.
    Up,
    /// Down.
    Down,
}

/// What a table means.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum TableIntent {
    /// Nothing to do.
    None,
    /// Sort by the column at the index in the order, or in the order of the data.
    Sort(Option<(usize, Order)>),
    /// The row at the index is chosen.
    Choose(usize),
    /// The row at the index is to be opened (Enter, or a double click on it).
    Open(usize),
}

/// The head of columns: their titles, the order chosen by a press on one, kept by the caller.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct ColumnHead {
    /// The sort.
    pub sort: Option<(usize, Order)>,
    /// Whether a third click on a head goes back to the order of the data.
    pub back_to_data: bool,
    /// The title the main button went down on.
    down: Option<usize>,
}

/// The state of a table, kept by the caller with its rows.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Table {
    /// Its head.
    pub head: ColumnHead,
    /// The row chosen.
    pub chosen: Option<usize>,
    /// The place of its rows under the head, and their bar.
    scroll: Scroller,
}

impl ColumnHead {
    /// The columns of `columns` shown in a table `width` wide (those let go when narrow are off),
    /// and the width of those shown after the first.
    fn shown(columns: &[Column<'_>], width: i64) -> ([bool; MAX_COLUMNS], i64) {
        let columns = &columns[..columns.len().min(MAX_COLUMNS)];
        let mut shown = [false; MAX_COLUMNS];
        shown[..columns.len()].fill(true);
        let others = |shown: &[bool; MAX_COLUMNS]| -> i64 {
            columns
                .iter()
                .enumerate()
                .skip(1)
                .filter(|(index, _)| shown[*index])
                .map(|(_, column)| column.width)
                .sum()
        };
        let first_least = columns.first().map_or(0, |first| first.width);
        let last_rank = columns.iter().map(|column| column.drops).max().unwrap_or(0);
        for rank in 1..=last_rank {
            if others(&shown) + first_least <= width {
                break;
            }
            // The first column, that of the names, is never let go, whatever its rank.
            for (index, column) in columns.iter().enumerate().skip(1) {
                if column.drops == rank {
                    shown[index] = false;
                }
            }
        }
        (shown, others(&shown))
    }

    /// The left and the width of each column shown across `rect`: the head and the rows it
    /// stands over share them.
    pub fn spans(columns: &[Column<'_>], rect: Rect) -> Spans {
        let (shown, others) = Self::shown(columns, rect.w);
        let mut spans = [None; MAX_COLUMNS];
        let mut x = rect.x;
        for (index, column) in columns.iter().enumerate().take(MAX_COLUMNS) {
            if !shown[index] {
                continue;
            }
            let width = if index == 0 {
                (rect.w - others).max(0)
            } else {
                column.width
            };
            spans[index] = Some((x, width));
            x += width;
        }
        spans
    }

    /// The title under `x`, of the columns at `spans`.
    fn column_at(spans: &Spans, x: f32) -> Option<usize> {
        spans.iter().position(|span| {
            span.is_some_and(|(left, width)| x >= left as f32 && x < (left + width) as f32)
        })
    }

    /// Takes `event` for the head at `rect` of `columns`: the new sort on a click released on the
    /// title it went down on (up, then down, then back to the order of the data if allowed).
    pub fn event(
        &mut self,
        event: Event<'_>,
        rect: Rect,
        columns: &[Column<'_>],
    ) -> Option<Option<(usize, Order)>> {
        // The columns are laid out only for a press or a release, not for every move.
        let under = |point: (f32, f32)| {
            rect.contains(point)
                .then(|| Self::column_at(&Self::spans(columns, rect), point.0))
                .flatten()
        };
        match event {
            Event::Down(point, _) => {
                self.down = under(point);
                None
            }
            Event::Up(point, _) => {
                let down = self.down.take()?;
                if under(point) != Some(down) {
                    return None;
                }
                self.sort = match self.sort {
                    Some((sorted, Order::Up)) if sorted == down => Some((down, Order::Down)),
                    Some((sorted, Order::Down)) if sorted == down && self.back_to_data => None,
                    _ => Some((down, Order::Up)),
                };
                Some(self.sort)
            }
            Event::FocusLost => {
                self.down = None;
                None
            }
            _ => None,
        }
    }

    /// Draws the head at `rect` of `columns`: each title muted, the chevron of the order after
    /// the title sorted (a head over rows lays its columns once for both, with
    /// [`Self::draw_spans`]: read by the tests).
    #[cfg(test)]
    pub fn draw(
        &self,
        canvas: &mut Canvas,
        text: &Text,
        look: &Look,
        rect: Rect,
        columns: &[Column<'_>],
    ) {
        let spans = Self::spans(columns, rect);
        self.draw_spans(canvas, (text, look), rect, (columns, &spans));
    }

    /// Draws the head at `rect` of `columns` laid at `spans` ([`Self::spans`] of the same
    /// columns and rectangle, which the rows under it share): the columns laid out once for both.
    pub fn draw_spans(
        &self,
        canvas: &mut Canvas,
        (text, look): (&Text, &Look),
        rect: Rect,
        (columns, spans): (&[Column<'_>], &Spans),
    ) {
        // The titles cut at the head, as the lines are at the body: columns kept past its width
        // write nothing beyond it.
        let before = paint::clip(canvas, rect);
        for (index, column) in columns.iter().enumerate().take(MAX_COLUMNS) {
            // A column of no width writes nothing, never its title on its neighbour.
            let Some((left, width)) = spans[index].filter(|(_, width)| *width > 0) else {
                continue;
            };
            let sorted = self.sort.map(|(sorted, _)| sorted) == Some(index);
            let (style, ink) = title_look(look, sorted);
            let top = text.centred(style, rect.y, rect.h);
            let room = (width - TWICE * look.field_padding - look.glyph_small).max(0);
            let end = text.draw_within(
                canvas,
                (left + look.field_padding, top),
                style,
                ink,
                column.title,
                room,
                Cut::End,
            );
            if let Some((sorted, order)) = self.sort
                && sorted == index
            {
                let side = look.glyph_small;
                let icon = match order {
                    Order::Up => Icon::ChevronUp,
                    Order::Down => Icon::ChevronDown,
                };
                text.icon(
                    canvas,
                    icon,
                    end + look.gap / HALVES,
                    rect.centred_y(side),
                    side,
                    ink,
                );
            }
        }
        canvas.restore(before);
    }
}

/// The style and the ink of the title of a column: the column the list is ordered by in medium,
/// in the ink of the text, its arrow too; the others muted.
pub fn title_look(look: &Look, sorted: bool) -> (Style, Pixel) {
    if sorted {
        (Style::LabelStrong, look.text)
    } else {
        (look.menu_style, look.muted)
    }
}

impl Table {
    /// What the pointer looks like over it: the hand, its heads sorting and its rows chosen by a
    /// click.
    pub fn cursor(&self) -> super::Cursor {
        super::Cursor::hand(false)
    }

    /// The table at `rect` of `count` rows: its head, its first line; the view under it, where its
    /// rows scroll and its bar lies; and its rows, scrolled as they are, the room of the bar kept
    /// at their end, which the head shares.
    fn parts(&self, look: &Look, rect: Rect, count: usize) -> (Rect, Rect, Rows) {
        let width = (rect.w - look.scroll_room).max(0);
        let head = Rect::new(rect.x, rect.y, width, look.control);
        let body = Rect::new(rect.x, head.bottom(), rect.w, (rect.h - head.h).max(0));
        let rows = Rows {
            view: Rect { w: width, ..body },
            pitch: look.control,
            count,
            offset: self.scroll.offset,
        };
        let rows = Rows {
            offset: rows.within(),
            ..rows
        };
        (head, body, rows)
    }

    /// The row under `point` of the table at `rect` of `count` rows, if one is there: that of a right
    /// click, for its menu.
    pub fn row_at(
        &self,
        look: &Look,
        rect: Rect,
        count: usize,
        point: (f32, f32),
    ) -> Option<usize> {
        self.parts(look, rect, count).2.at(point)
    }

    /// Whether its bar still shows a moment after a scroll.
    pub fn lingers(&self) -> bool {
        self.scroll.lingers()
    }

    /// The pixels its rows are scrolled down (read by the tests).
    #[cfg(test)]
    pub fn offset(&self) -> i64 {
        self.scroll.offset
    }

    /// Takes `event` for the table at `rect` (its head the first line) of `columns` and `cells`:
    /// the wheel and the bar scroll its rows, a row chosen by a key is brought into view.
    pub fn event(
        &mut self,
        event: Event<'_>,
        look: &Look,
        rect: Rect,
        (columns, cells): (&[Column<'_>], &dyn Cells),
    ) -> TableIntent {
        let (head, body, rows) = self.parts(look, rect, cells.rows());
        // A source that shrank: no row past its end stays chosen.
        self.chosen = self.chosen.filter(|row| *row < rows.count);
        // The wheel over the head scrolls the rows under it, as a list with columns does.
        let scrolled = match event {
            Event::Wheel(point, down) if rect.contains(point) && !body.contains(point) => {
                Event::Wheel((point.0, body.y as f32), down)
            }
            other => other,
        };
        if self.scroll.event(scrolled, look, body, rows.content()) {
            return TableIntent::None;
        }
        if let Some(sort) = self.head.event(event, head, columns) {
            return TableIntent::Sort(sort);
        }
        let intent = self.play(event, rows);
        if let (TableIntent::Choose(row), Event::Key(..)) = (intent, event) {
            self.scroll.offset = rows.reveal(row);
        }
        intent
    }

    /// Takes `event`, not the head's nor the bar's, for the rows `rows`.
    fn play(&mut self, event: Event<'_>, rows: Rows) -> TableIntent {
        match event {
            Event::Down(point, mods) => match rows.at(point) {
                // The second press of a double click on the row chosen opens it.
                Some(row) if mods.double && self.chosen == Some(row) => TableIntent::Open(row),
                Some(row) => {
                    self.chosen = Some(row);
                    TableIntent::Choose(row)
                }
                None => TableIntent::None,
            },
            Event::Key(Key::Down, _) if rows.count > 0 => {
                let row = self.chosen.map_or(0, |row| (row + 1).min(rows.count - 1));
                self.chosen = Some(row);
                TableIntent::Choose(row)
            }
            Event::Key(Key::Up, _) if rows.count > 0 => {
                let row = self.chosen.map_or(0, |row| row.saturating_sub(1));
                self.chosen = Some(row);
                TableIntent::Choose(row)
            }
            Event::Key(Key::Enter, _) => self.chosen.map_or(TableIntent::None, TableIntent::Open),
            _ => TableIntent::None,
        }
    }

    /// Draws the table at `rect` of `columns` and `cells`: only the rows in view, then their bar.
    pub fn draw(
        &self,
        canvas: &mut Canvas,
        text: &Text,
        look: &Look,
        rect: Rect,
        (columns, cells): (&[Column<'_>], &dyn Cells),
    ) {
        let (head, body, rows) = self.parts(look, rect, cells.rows());
        // The head stands across the same width as the rows: one lay of the columns for both.
        let spans = ColumnHead::spans(columns, head);
        self.head
            .draw_spans(canvas, (text, look), head, (columns, &spans));
        let before = paint::clip(canvas, rows.view);
        for row in rows.seen() {
            let line = rows.place(row);
            let chosen = self.chosen == Some(row);
            if chosen {
                paint::chosen_line(canvas, look, line);
            }
            let greyed = cells.greyed(row);
            for (index, (column, span)) in columns.iter().zip(&spans).enumerate() {
                let Some(mut span) = *span else {
                    continue;
                };
                if index == 0
                    && let Some(glyph) = cells.glyph(row)
                {
                    let side = look.glyph_row;
                    let ink = if greyed { look.muted } else { look.text };
                    let x = span.0 + look.field_padding;
                    text.icon(canvas, glyph, x, line.centred_y(side), side, ink);
                    let taken = side + look.gap;
                    span = (span.0 + taken, (span.1 - taken).max(0));
                }
                draw_cell(
                    canvas,
                    (text, look),
                    (line, span),
                    cells.cell(row, index),
                    (index == 0, column.numeric, chosen && !greyed, greyed),
                );
            }
        }
        canvas.restore(before);
        self.scroll.draw(canvas, look, body, rows.content());
    }
}

/// Draws `value` in the cell at `span` (its left and its width) of the line at `line`, inside the
/// padding of a field, cut with an ellipsis: the first column in the style of a row and the color
/// of text, the others in that of a menu and quiet unless the row is `chosen`, every one quiet when it is
/// `greyed`, a number in figures of one width set at the end of its cell. One drawing for every cell of a table and of a tree
/// under columns.
pub(super) fn draw_cell(
    canvas: &mut Canvas,
    (text, look): (&Text, &Look),
    (line, (left, width)): (Rect, (i64, i64)),
    value: &str,
    (first, numeric, chosen, greyed): (bool, bool, bool, bool),
) {
    let ink = if (first || chosen) && !greyed {
        look.text
    } else {
        look.muted
    };
    let style = if first {
        Style::Row
    } else if numeric {
        Style::Figures
    } else {
        look.menu_style
    };
    let room = (width - TWICE * look.field_padding).max(0);
    let top = text.centred(style, line.y, line.h);
    if numeric {
        let fitted = text.fit_cut(style, value, room, Cut::End);
        let x = left + width - look.field_padding - fitted.width();
        text.draw_fitted(canvas, (x, top), style, ink, fitted);
    } else {
        text.draw_within(
            canvas,
            (left + look.field_padding, top),
            style,
            ink,
            value,
            room,
            Cut::End,
        );
    }
}

/// Fixed (format): the columns a table holds at most.
const MAX_COLUMNS: usize = 16;

/// The left and the width of each column shown, none for a column hidden.
pub type Spans = [Option<(i64, i64)>; MAX_COLUMNS];
