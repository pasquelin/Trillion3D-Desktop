//! A table with columns: a head that sorts (a click sorts up, a second down, a third back to the
//! order of the data when the table allows it), its rows the height of a control, the row chosen
//! on the soft accent and no ground under the pointer (a list does not take a hover); only the
//! rows in view are drawn. A narrow table lets go of columns in the order they give, the first
//! column always kept.
//!
//! The head of the columns is its own component ([`ColumnHead`]): the titles, the order shown by
//! a chevron, the columns let go when narrow; it stays out of what scrolls, over a table or over a
//! tree with columns, and gives both one geometry ([`ColumnHead::spans`]).

use super::scroll::Rows;
use super::{Event, Key, Look, Rect, paint};
use crate::canvas::Canvas;
use crate::icons::{self, Icon};
use crate::text::{Cut, Style, Text};

/// A column of a table.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct Column<'a> {
    /// Its title.
    pub(crate) title: &'a str,
    /// Its width in pixels; the first column takes what the others leave.
    pub(crate) width: i64,
    /// When the table is narrow, the order it is let go in (1 first, 0 never).
    pub(crate) drops: u8,
    /// Whether its values are read as numbers (aligned to the end, digits of one width).
    pub(crate) numeric: bool,
}

/// The cells of a table, read one by one: no list is built for them.
pub(crate) trait Cells {
    /// The count of rows.
    fn rows(&self) -> usize;
    /// The text of the cell at `row`, `column`.
    fn cell(&self, row: usize, column: usize) -> &str;
}

/// The order of a column.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Order {
    /// Up.
    Up,
    /// Down.
    Down,
}

/// What a table means.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum TableIntent {
    /// Nothing to do.
    None,
    /// Sort by the column at the index in the order, or in the order of the data.
    Sort(Option<(usize, Order)>),
    /// The row at the index is chosen.
    Choose(usize),
    /// The row at the index is to be opened (Enter, or a second click).
    Open(usize),
}

/// The head of columns: their titles, the order chosen by a press on one, kept by the caller.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub(crate) struct ColumnHead {
    /// The sort.
    pub(crate) sort: Option<(usize, Order)>,
    /// Whether a third click on a head goes back to the order of the data.
    pub(crate) back_to_data: bool,
    /// The title the main button went down on.
    down: Option<usize>,
}

/// The state of a table, kept by the caller with its rows.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub(crate) struct Table {
    /// Its head.
    pub(crate) head: ColumnHead,
    /// The row chosen.
    pub(crate) chosen: Option<usize>,
}

impl ColumnHead {
    /// The columns of `columns` shown in a table `width` wide: those let go when narrow are off.
    fn shown(columns: &[Column<'_>], width: i64) -> [bool; MAX_COLUMNS] {
        let mut shown = [false; MAX_COLUMNS];
        for (index, _) in columns.iter().enumerate().take(MAX_COLUMNS) {
            shown[index] = true;
        }
        let total = |shown: &[bool; MAX_COLUMNS]| -> i64 {
            columns
                .iter()
                .enumerate()
                .skip(1)
                .filter(|(index, _)| shown.get(*index).copied().unwrap_or(false))
                .map(|(_, column)| column.width)
                .sum()
        };
        let first_least = columns.first().map_or(0, |first| first.width);
        for rank in 1..=u8::MAX {
            if total(&shown) + first_least <= width {
                break;
            }
            for (index, column) in columns.iter().enumerate().take(MAX_COLUMNS) {
                if column.drops == rank {
                    shown[index] = false;
                }
            }
        }
        shown
    }

    /// The left and the width of each column shown across `rect`: the head and the rows it
    /// stands over share them.
    pub(crate) fn spans(columns: &[Column<'_>], rect: Rect) -> [Option<(i64, i64)>; MAX_COLUMNS] {
        let shown = Self::shown(columns, rect.w);
        let mut spans = [None; MAX_COLUMNS];
        let others: i64 = columns
            .iter()
            .enumerate()
            .skip(1)
            .filter(|(index, _)| shown[*index])
            .map(|(_, column)| column.width)
            .sum();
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
    fn column_at(spans: &[Option<(i64, i64)>; MAX_COLUMNS], x: f32) -> Option<usize> {
        spans.iter().position(|span| {
            span.is_some_and(|(left, width)| x >= left as f32 && x < (left + width) as f32)
        })
    }

    /// Takes `event` for the head at `rect` of `columns`: the new sort on a click released on the
    /// title it went down on (up, then down, then back to the order of the data if allowed).
    pub(crate) fn event(
        &mut self,
        event: Event<'_>,
        rect: Rect,
        columns: &[Column<'_>],
    ) -> Option<Option<(usize, Order)>> {
        let spans = Self::spans(columns, rect);
        match event {
            Event::Down(point, _) => {
                self.down = rect
                    .contains(point)
                    .then(|| Self::column_at(&spans, point.0))
                    .flatten();
                None
            }
            Event::Up(point, _) => {
                let down = self.down.take()?;
                if !rect.contains(point) || Self::column_at(&spans, point.0) != Some(down) {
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
    /// the title sorted.
    pub(crate) fn draw(
        &self,
        canvas: &mut Canvas,
        text: &Text,
        look: &Look,
        rect: Rect,
        columns: &[Column<'_>],
    ) {
        let spans = Self::spans(columns, rect);
        let head = rect;
        let style = look.menu_style;
        for (index, column) in columns.iter().enumerate().take(MAX_COLUMNS) {
            let Some((left, width)) = spans[index] else {
                continue;
            };
            let top = text.centred(style, head.y, head.h);
            let room = (width - 2 * look.field_padding - look.glyph_small).max(0);
            let end = text.draw_within(
                canvas,
                (left + look.field_padding, top),
                style,
                look.muted,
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
                icons::draw(
                    canvas,
                    icon,
                    end + look.gap / 2,
                    head.y + (head.h - side) / 2,
                    side,
                    look.muted,
                );
            }
        }
    }
}

impl Table {
    /// Takes `event` for the table at `rect` (its head the first line) of `columns` and `cells`,
    /// scrolled down by `offset` pixels.
    pub(crate) fn event<C: Cells + ?Sized>(
        &mut self,
        event: Event<'_>,
        look: &Look,
        (rect, offset): (Rect, i64),
        (columns, cells): (&[Column<'_>], &C),
    ) -> TableIntent {
        let head = Rect::new(rect.x, rect.y, rect.w, look.control);
        let body = Rect::new(rect.x, head.bottom(), rect.w, rect.h - head.h);
        if let Some(sort) = self.head.event(event, head, columns) {
            return TableIntent::Sort(sort);
        }
        let rows = Rows {
            view: body,
            pitch: look.control,
            count: cells.rows(),
            offset,
        };
        match event {
            Event::Down(point, _) if body.contains(point) => match rows.at(point) {
                Some(row) if self.chosen == Some(row) => TableIntent::Open(row),
                Some(row) => {
                    self.chosen = Some(row);
                    TableIntent::Choose(row)
                }
                None => TableIntent::None,
            },
            Event::Key(Key::Down, _) if cells.rows() > 0 => {
                let row = self.chosen.map_or(0, |row| (row + 1).min(cells.rows() - 1));
                self.chosen = Some(row);
                TableIntent::Choose(row)
            }
            Event::Key(Key::Up, _) if cells.rows() > 0 => {
                let row = self.chosen.map_or(0, |row| row.saturating_sub(1));
                self.chosen = Some(row);
                TableIntent::Choose(row)
            }
            Event::Key(Key::Enter, _) => self.chosen.map_or(TableIntent::None, TableIntent::Open),
            _ => TableIntent::None,
        }
    }

    /// Draws the table at `rect` of `columns` and `cells`, scrolled down by `offset` pixels: only
    /// the rows in view.
    pub(crate) fn draw<C: Cells + ?Sized>(
        &self,
        canvas: &mut Canvas,
        text: &Text,
        look: &Look,
        (rect, offset): (Rect, i64),
        (columns, cells): (&[Column<'_>], &C),
    ) {
        let spans = ColumnHead::spans(columns, rect);
        let head = Rect::new(rect.x, rect.y, rect.w, look.control);
        self.head.draw(canvas, text, look, head, columns);
        let body = Rect::new(rect.x, head.bottom(), rect.w, rect.h - head.h);
        let rows = Rows {
            view: body,
            pitch: look.control,
            count: cells.rows(),
            offset,
        };
        let before = paint::clip(canvas, body);
        for row in rows.seen() {
            let line = rows.place(row);
            if self.chosen == Some(row) {
                paint::rounded(
                    canvas,
                    line,
                    look.radius_small,
                    Some(look.accent_soft),
                    None,
                );
            }
            for (index, column) in columns.iter().enumerate().take(MAX_COLUMNS) {
                let Some((left, width)) = spans[index] else {
                    continue;
                };
                let value = cells.cell(row, index);
                let (cell_style, ink) = if index == 0 {
                    (Style::Row, look.text)
                } else if column.numeric {
                    (Style::Figures, look.muted)
                } else {
                    (look.menu_style, look.muted)
                };
                let room = (width - 2 * look.field_padding).max(0);
                let top = text.centred(cell_style, line.y, line.h);
                if column.numeric {
                    let fitted = text.fit_cut(cell_style, value, room, Cut::End);
                    let x = left + width - look.field_padding - fitted.width();
                    text.draw_fitted(canvas, (x, top), cell_style, ink, fitted);
                } else {
                    text.draw_within(
                        canvas,
                        (left + look.field_padding, top),
                        cell_style,
                        ink,
                        value,
                        room,
                        Cut::End,
                    );
                }
            }
        }
        canvas.restore(before);
    }
}

/// Fixed (format): the columns a table holds at most.
const MAX_COLUMNS: usize = 16;
