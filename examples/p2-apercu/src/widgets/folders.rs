//! The folders in columns (where a new document goes): the path chosen above, cut at its start so
//! that its end stays; under it a frame on the panel at the small radius, its edge drawn, holding
//! side by side a column per level, a rule between two, each column the folders of the one chosen
//! in the column before it. A folder is a line of the height of a control, its glyph (tinted by
//! its role when it has one), its name, and a small chevron at its end; the folder chosen lies on
//! the soft accent. A column too long scrolls under the wheel; columns wider than the frame give
//! way at the start, the last always seen. A click chooses; the arrows walk a column and go into
//! the next or back to the one before, choosing as they go; Enter or Space choose the folder they
//! stand on. An empty column says so, muted, and so does one whose folders are still read.

use super::{Cursor, Event, Intent, Key, Look, Rect, paint};
use crate::canvas::{Canvas, Pixel};
use crate::icons::Icon;
use crate::text::{Cut, Text};

/// The folders, column by column, read one by one: no list is built for them.
pub(crate) trait FolderTree {
    /// The count of columns: the first level, then the content of each folder chosen.
    fn columns(&self) -> usize;
    /// The count of folders in `column`.
    fn count(&self, column: usize) -> usize;
    /// The folder at `index` of `column`: its glyph, the tint of its role if any, its name.
    fn folder(&self, column: usize, index: usize) -> (Icon, Option<Pixel>, &str);
    /// The folder chosen in `column`, if any.
    fn chosen(&self, column: usize) -> Option<usize>;
    /// Whether the folders of `column` are still being read: none of them is known yet.
    fn reading(&self, _column: usize) -> bool {
        false
    }
}

/// The state of the folders in columns, kept by the caller.
#[derive(Clone, Debug, Default)]
pub(crate) struct FolderColumns {
    /// The folder a press went down on, by its column and its index.
    press: Option<(usize, usize)>,
    /// How far each column is scrolled, in pixels; grown when a column is first scrolled.
    offsets: Vec<i64>,
}

impl FolderColumns {
    /// The path above and the frame of the columns at `rect`.
    fn split(text: &Text, look: &Look, rect: Rect) -> (Rect, Rect) {
        let line = text.line_height(look.form_style);
        let path = Rect::new(rect.x, rect.y, rect.w, line);
        let top = path.bottom() + look.gap;
        (
            path,
            Rect::new(rect.x, top, rect.w, (rect.bottom() - top).max(0)),
        )
    }

    /// The room inside the frame at `frame`, within its edge.
    fn inner(look: &Look, frame: Rect) -> Rect {
        Rect::new(
            frame.x + look.edge,
            frame.y + look.edge,
            (frame.w - 2 * look.edge).max(0),
            (frame.h - 2 * look.edge).max(0),
        )
    }

    /// The rectangle of `column` of `columns` in `inner`: they give way at the start so that the
    /// last is seen whole.
    fn column(look: &Look, inner: Rect, (column, columns): (usize, usize)) -> Rect {
        let width = look.folder_columns.0;
        let step = width + look.edge;
        let total = columns as i64 * step;
        let shift = (total - inner.w).max(0);
        Rect::new(
            inner.x + column as i64 * step - shift,
            inner.y,
            width,
            inner.h,
        )
    }

    /// The pitch of the lines of a column: a control and the space between two lines.
    fn pitch(look: &Look) -> i64 {
        look.control + 2 * look.row_clear
    }

    /// The line of the folder at `index` of the column at `rect`, scrolled by `offset`.
    fn line(look: &Look, rect: Rect, index: usize, offset: i64) -> Rect {
        let inset = look.row_padding;
        Rect::new(
            rect.x + inset,
            rect.y + inset + index as i64 * Self::pitch(look) - offset,
            (rect.w - inset - look.gap).max(0),
            look.control,
        )
    }

    /// How far `column` is scrolled.
    fn offset(&self, column: usize) -> i64 {
        self.offsets.get(column).copied().unwrap_or(0)
    }

    /// The folder under `point` in the columns at `inner`, by its column and its index.
    fn hit<F: FolderTree + ?Sized>(
        &self,
        look: &Look,
        inner: Rect,
        folders: &F,
        point: (f32, f32),
    ) -> Option<(usize, usize)> {
        if !inner.contains(point) {
            return None;
        }
        let columns = folders.columns();
        (0..columns).find_map(|column| {
            let rect = Self::column(look, inner, (column, columns));
            if !rect.contains(point) {
                return None;
            }
            let offset = self.offset(column);
            (0..folders.count(column))
                .find(|index| Self::line(look, rect, *index, offset).contains(point))
                .map(|index| (column, index))
        })
    }

    /// The deepest column that has a folder chosen, and that folder.
    fn standing<F: FolderTree + ?Sized>(folders: &F) -> Option<(usize, usize)> {
        (0..folders.columns())
            .rev()
            .find_map(|column| folders.chosen(column).map(|index| (column, index)))
    }

    /// Takes `event` for the folders of `folders` at `rect`: [`Intent::ChosenIn`] with the column
    /// and the index of the folder chosen (the caller then gives the columns after it).
    pub(crate) fn event<F: FolderTree + ?Sized>(
        &mut self,
        event: Event<'_>,
        (text, look): (&Text, &Look),
        rect: Rect,
        folders: &F,
    ) -> Intent {
        let (_, frame) = Self::split(text, look, rect);
        let inner = Self::inner(look, frame);
        match event {
            Event::Down(point, _) => {
                self.press = self.hit(look, inner, folders, point);
                Intent::None
            }
            Event::Up(point, _) => match self.press.take() {
                Some(pressed) if self.hit(look, inner, folders, point) == Some(pressed) => {
                    Intent::ChosenIn(pressed.0, pressed.1)
                }
                _ => Intent::None,
            },
            Event::Wheel(point, down) => {
                let columns = folders.columns();
                let Some(column) = (0..columns).find(|column| {
                    inner.contains(point)
                        && Self::column(look, inner, (*column, columns)).contains(point)
                }) else {
                    return Intent::None;
                };
                let content =
                    folders.count(column) as i64 * Self::pitch(look) + 2 * look.row_padding;
                let most = (content - inner.h).max(0);
                if self.offsets.len() < columns {
                    self.offsets.resize(columns, 0);
                }
                let offset = &mut self.offsets[column];
                *offset = (*offset + down.round() as i64).clamp(0, most);
                Intent::None
            }
            Event::Key(key, _) => Self::walk(folders, key),
            _ => Intent::None,
        }
    }

    /// Where `key` takes the choice from the folder chosen deepest: up and down its column, into
    /// the first folder of the column after it, back to the folder chosen in the column before;
    /// Enter and Space choose it again.
    fn walk<F: FolderTree + ?Sized>(folders: &F, key: Key) -> Intent {
        let Some((column, index)) = Self::standing(folders) else {
            return if folders.count(0) > 0 && matches!(key, Key::Down | Key::Right) {
                Intent::ChosenIn(0, 0)
            } else {
                Intent::None
            };
        };
        let next = match key {
            Key::Up => index.checked_sub(1).map(|up| (column, up)),
            Key::Down => Some(index + 1)
                .filter(|down| *down < folders.count(column))
                .map(|down| (column, down)),
            Key::Right => (column + 1 < folders.columns() && folders.count(column + 1) > 0)
                .then_some((column + 1, 0)),
            Key::Left => column
                .checked_sub(1)
                .and_then(|back| folders.chosen(back).map(|chosen| (back, chosen))),
            Key::Enter | Key::Space => Some((column, index)),
            _ => None,
        };
        next.map_or(Intent::None, |(column, index)| {
            Intent::ChosenIn(column, index)
        })
    }

    /// Where the folder at `index` of `column` of `folders` lies in the whole at `rect`.
    pub(crate) fn folder_rect<F: FolderTree + ?Sized>(
        &self,
        (text, look): (&Text, &Look),
        rect: Rect,
        (folders, column, index): (&F, usize, usize),
    ) -> Rect {
        let (_, frame) = Self::split(text, look, rect);
        let inner = Self::inner(look, frame);
        let place = Self::column(look, inner, (column, folders.columns()));
        Self::line(look, place, index, self.offset(column))
    }

    /// What the pointer looks like over `point`: the hand over a folder, the arrow elsewhere.
    pub(crate) fn cursor<F: FolderTree + ?Sized>(
        &self,
        (text, look): (&Text, &Look),
        rect: Rect,
        (folders, point): (&F, (f32, f32)),
    ) -> Cursor {
        let (_, frame) = Self::split(text, look, rect);
        if self
            .hit(look, Self::inner(look, frame), folders, point)
            .is_some()
        {
            Cursor::Pointer
        } else {
            Cursor::Default
        }
    }

    /// Draws the folders of `folders` at `rect`, `path` above them, `empty` in a column with no
    /// folder, `reading` in one whose folders are still being read.
    pub(crate) fn draw<F: FolderTree + ?Sized>(
        &self,
        canvas: &mut Canvas,
        (text, look): (&Text, &Look),
        rect: Rect,
        (folders, path, (empty, reading)): (&F, &str, (&str, &str)),
    ) {
        let (path_rect, frame) = Self::split(text, look, rect);
        let style = look.form_style;
        text.draw_within(
            canvas,
            (path_rect.x, path_rect.y),
            style,
            look.text,
            path,
            path_rect.w,
            Cut::Start,
        );
        paint::rounded(
            canvas,
            frame,
            look.radius_small,
            Some(look.panel),
            Some((look.border, look.edge)),
        );
        let inner = Self::inner(look, frame);
        let before = paint::clip(canvas, inner);
        let columns = folders.columns();
        for column in 0..columns {
            let rect = Self::column(look, inner, (column, columns));
            canvas.fill(rect.right(), inner.y, look.edge, inner.h, look.border);
            let count = folders.count(column);
            if count == 0 {
                let inset = look.row_padding;
                text.draw_within(
                    canvas,
                    (
                        rect.x + look.gap,
                        rect.y + inset + text.centred(style, 0, look.control),
                    ),
                    style,
                    look.muted,
                    if folders.reading(column) {
                        reading
                    } else {
                        empty
                    },
                    (rect.w - 2 * look.gap).max(0),
                    Cut::End,
                );
                continue;
            }
            let offset = self.offset(column);
            let chosen = folders.chosen(column);
            for index in 0..count {
                let line = Self::line(look, rect, index, offset);
                if line.bottom() < inner.y || line.y > inner.bottom() {
                    continue;
                }
                Self::draw_folder(
                    canvas,
                    (text, look),
                    line,
                    folders.folder(column, index),
                    chosen == Some(index),
                );
            }
        }
        canvas.restore(before);
    }

    /// Draws a folder at `line`: on the soft accent if `chosen`, its glyph, its name, the chevron
    /// at its end.
    fn draw_folder(
        canvas: &mut Canvas,
        (text, look): (&Text, &Look),
        line: Rect,
        (icon, tint, name): (Icon, Option<Pixel>, &str),
        chosen: bool,
    ) {
        if chosen {
            paint::chosen(canvas, look, line, look.radius_small);
        }
        let inset = look.row_padding;
        let glyph = look.glyph_row;
        text.icon(
            canvas,
            icon,
            line.x + inset,
            line.y + (line.h - glyph) / 2,
            glyph,
            tint.unwrap_or(look.text),
        );
        let chevron = look.glyph_small;
        let chevron_x = line.right() - inset - chevron;
        text.icon(
            canvas,
            Icon::ChevronRight,
            chevron_x,
            line.y + (line.h - chevron) / 2,
            chevron,
            look.muted,
        );
        let x = line.x + inset + glyph + look.gap;
        let style = look.form_style;
        text.draw_within(
            canvas,
            (x, text.centred(style, line.y, line.h)),
            style,
            look.text,
            name,
            (chevron_x - look.gap - x).max(0),
            Cut::End,
        );
    }
}
