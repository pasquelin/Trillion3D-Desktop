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
use crate::numbers::{HALVES, TWICE};
use crate::text::{Cut, Text};

/// The folders, column by column, read one by one: no list is built for them.
pub trait FolderTree {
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
pub struct FolderColumns {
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
            (frame.w - TWICE * look.edge).max(0),
            (frame.h - TWICE * look.edge).max(0),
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
        look.control + TWICE * look.row_clear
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

    /// The farthest a column of `count` folders scrolls in `inner`.
    fn most(look: &Look, inner: Rect, count: usize) -> i64 {
        let content = count as i64 * Self::pitch(look) + TWICE * look.row_padding;
        (content - inner.h).max(0)
    }

    /// How far `column`, of `count` folders, is scrolled in `inner`: never past its end, a column
    /// grown shorter since showing its last folders.
    fn offset(&self, look: &Look, inner: Rect, (column, count): (usize, usize)) -> i64 {
        let kept = self.offsets.get(column).copied().unwrap_or(0);
        kept.min(Self::most(look, inner, count))
    }

    /// Scrolls `column`, of `count` folders, to `offset` in `inner`, within its ends.
    fn scroll(&mut self, look: &Look, inner: Rect, (column, count): (usize, usize), offset: i64) {
        if self.offsets.len() <= column {
            self.offsets.resize(column + 1, 0);
        }
        self.offsets[column] = offset.clamp(0, Self::most(look, inner, count));
    }

    /// The folders of a column of `count` scrolled by `offset` whose lines show, wholly or in
    /// part, in `inner`: worked out from the pitch, so that only they are drawn and hit, however
    /// many folders the column holds.
    fn shown(look: &Look, inner: Rect, count: usize, offset: i64) -> std::ops::Range<usize> {
        let pitch = Self::pitch(look).max(1);
        let inset = look.row_padding;
        // A line shows from where its bottom reaches the top of the column to where its top
        // reaches the bottom.
        let first = (offset - inset - look.control + pitch - 1).div_euclid(pitch);
        let last = (inner.h + offset - inset).div_euclid(pitch);
        let index = |line: i64| usize::try_from(line).unwrap_or(0).min(count);
        index(first)..index(last + 1)
    }

    /// The folder under `point` in the columns at `inner`, by its column and its index.
    fn hit(
        &self,
        look: &Look,
        inner: Rect,
        folders: &dyn FolderTree,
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
            let count = folders.count(column);
            let offset = self.offset(look, inner, (column, count));
            Self::shown(look, inner, count, offset)
                .find(|index| Self::line(look, rect, *index, offset).contains(point))
                .map(|index| (column, index))
        })
    }

    /// The deepest column that has a folder chosen, and that folder.
    fn standing(folders: &dyn FolderTree) -> Option<(usize, usize)> {
        (0..folders.columns())
            .rev()
            .find_map(|column| folders.chosen(column).map(|index| (column, index)))
    }

    /// Takes `event` for the folders of `folders` at `rect`: [`Intent::ChosenIn`] with the column
    /// and the index of the folder chosen (the caller then gives the columns after it).
    pub fn event(
        &mut self,
        event: Event<'_>,
        (text, look): (&Text, &Look),
        rect: Rect,
        folders: &dyn FolderTree,
    ) -> Intent {
        let (_, frame) = Self::split(text, look, rect);
        let inner = Self::inner(look, frame);
        let intent = match event {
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
                let count = folders.count(column);
                let from = self.offset(look, inner, (column, count));
                self.scroll(look, inner, (column, count), from + down.round() as i64);
                Intent::None
            }
            Event::Key(key, _) => {
                let walked = Self::walk(folders, key);
                // The folder the keys reach is brought into view, the column scrolled the least.
                if let Intent::ChosenIn(column, index) = walked {
                    let count = folders.count(column);
                    let from = self.offset(look, inner, (column, count));
                    let top = index as i64 * Self::pitch(look);
                    let bottom = top + look.control + TWICE * look.row_padding;
                    self.scroll(
                        look,
                        inner,
                        (column, count),
                        from.max(bottom - inner.h).min(top),
                    );
                }
                walked
            }
            _ => Intent::None,
        };
        // A folder newly chosen gives the columns after it a content of their own: seen from its
        // top. The folder already chosen, chosen again, leaves them as they are.
        if let Intent::ChosenIn(column, index) = intent
            && folders.chosen(column) != Some(index)
        {
            self.offsets.truncate(column + 1);
        }
        intent
    }

    /// Where `key` takes the choice from the folder chosen deepest: up and down its column, into
    /// the first folder of the column after it, back to the folder chosen in the column before;
    /// Enter and Space choose it again.
    fn walk(folders: &dyn FolderTree, key: Key) -> Intent {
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
    pub fn folder_rect(
        &self,
        (text, look): (&Text, &Look),
        rect: Rect,
        (folders, column, index): (&dyn FolderTree, usize, usize),
    ) -> Rect {
        let (_, frame) = Self::split(text, look, rect);
        let inner = Self::inner(look, frame);
        let place = Self::column(look, inner, (column, folders.columns()));
        let offset = self.offset(look, inner, (column, folders.count(column)));
        Self::line(look, place, index, offset)
    }

    /// What the pointer looks like over `point`: the hand over a folder, the arrow elsewhere.
    pub fn cursor(
        &self,
        (text, look): (&Text, &Look),
        rect: Rect,
        (folders, point): (&dyn FolderTree, (f32, f32)),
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
    pub fn draw(
        &self,
        canvas: &mut Canvas,
        (text, look): (&Text, &Look),
        rect: Rect,
        (folders, path, (empty, reading)): (&dyn FolderTree, &str, (&str, &str)),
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
                    (rect.w - TWICE * look.gap).max(0),
                    Cut::End,
                );
                continue;
            }
            let offset = self.offset(look, inner, (column, count));
            let chosen = folders.chosen(column);
            for index in Self::shown(look, inner, count, offset) {
                Self::draw_folder(
                    canvas,
                    (text, look),
                    Self::line(look, rect, index, offset),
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
            line.y + (line.h - glyph) / HALVES,
            glyph,
            tint.unwrap_or(look.text),
        );
        let chevron = look.glyph_small;
        let chevron_x = line.right() - inset - chevron;
        text.icon(
            canvas,
            Icon::ChevronRight,
            chevron_x,
            line.y + (line.h - chevron) / HALVES,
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

#[cfg(test)]
mod tests {
    use super::super::test_kit;
    use super::*;

    /// Two columns: a first level of `first` folders, the one at `chosen` chosen; its content,
    /// `second` folders.
    struct Tall {
        /// The folders of the first level.
        first: usize,
        /// The folders of the content.
        second: usize,
        /// The folder chosen in the first level.
        chosen: usize,
    }

    impl FolderTree for Tall {
        fn columns(&self) -> usize {
            2
        }

        fn count(&self, column: usize) -> usize {
            if column == 0 { self.first } else { self.second }
        }

        fn folder(&self, _: usize, _: usize) -> (Icon, Option<Pixel>, &str) {
            (Icon::Folder, None, "Dossier")
        }

        fn chosen(&self, column: usize) -> Option<usize> {
            (column == 0).then_some(self.chosen)
        }
    }

    #[test]
    fn the_folder_the_arrows_reach_is_brought_into_view() {
        let (look, text) = (
            Look::chart(
                &crate::settings::LookValues::default(),
                &crate::widgets::SystemLook::default(),
                1.0,
            ),
            test_kit::text(1.0),
        );
        let rect = Rect::new(0, 0, 586, 288);
        let (_, frame) = FolderColumns::split(&text, &look, rect);
        let inner = FolderColumns::inner(&look, frame);
        let mut folders = FolderColumns::default();
        let seen = |folders: &FolderColumns, tree: &Tall, index| {
            let line = folders.folder_rect((&text, &look), rect, (tree, 0, index));
            line.y >= inner.y && line.bottom() <= inner.bottom()
        };
        // Down from the fourteenth of forty: the fifteenth, far under the frame, comes into view.
        let deep = Tall {
            first: 40,
            second: 0,
            chosen: 14,
        };
        let down = folders.event(
            Event::Key(Key::Down, test_kit::NONE),
            (&text, &look),
            rect,
            &deep,
        );
        assert_eq!(down, Intent::ChosenIn(0, 15));
        let reached = Tall { chosen: 15, ..deep };
        assert!(seen(&folders, &reached, 15), "brought into view");
        // Back up to the first: the column scrolls back to its top.
        let back = Tall { chosen: 1, ..deep };
        folders.event(
            Event::Key(Key::Up, test_kit::NONE),
            (&text, &look),
            rect,
            &back,
        );
        assert!(seen(&folders, &back, 0), "the first, in view again");
    }

    #[test]
    fn a_column_shows_its_top_once_a_folder_is_chosen_before_it_and_never_scrolls_past_its_end() {
        let (look, text) = (
            Look::chart(
                &crate::settings::LookValues::default(),
                &crate::widgets::SystemLook::default(),
                1.0,
            ),
            test_kit::text(1.0),
        );
        let rect = Rect::new(0, 0, 586, 288);
        let mut folders = FolderColumns::default();
        let long = Tall {
            first: 3,
            second: 40,
            chosen: 0,
        };
        let at = |folders: &FolderColumns, tree: &Tall, (column, index)| {
            folders.folder_rect((&text, &look), rect, (tree, column, index))
        };
        let top = at(&folders, &long, (1, 0)).y;
        let wheel = Rect::middle(at(&folders, &long, (1, 0)));
        folders.event(Event::Wheel(wheel, 200.0), (&text, &look), rect, &long);
        let scrolled = at(&folders, &long, (1, 0)).y;
        assert!(scrolled < top, "scrolled");
        let click = |folders: &mut FolderColumns, (column, index)| {
            let mut chosen = Intent::None;
            for event in test_kit::click(Rect::middle(at(folders, &long, (column, index)))) {
                let intent = folders.event(event, (&text, &look), rect, &long);
                if intent != Intent::None {
                    chosen = intent;
                }
            }
            chosen
        };
        // The folder already chosen, clicked again or chosen again by Enter: the content it
        // shows stays where it was scrolled.
        assert_eq!(click(&mut folders, (0, 0)), Intent::ChosenIn(0, 0));
        assert_eq!(at(&folders, &long, (1, 0)).y, scrolled, "clicked again");
        let again = folders.event(
            Event::Key(Key::Enter, test_kit::NONE),
            (&text, &look),
            rect,
            &long,
        );
        assert_eq!(again, Intent::ChosenIn(0, 0));
        assert_eq!(at(&folders, &long, (1, 0)).y, scrolled, "Enter");
        // Another folder chosen in the first column: its content is seen from its top.
        assert_eq!(click(&mut folders, (0, 1)), Intent::ChosenIn(0, 1));
        assert_eq!(
            at(&folders, &long, (1, 0)).y,
            top,
            "the new content from its top"
        );
        // Scrolled to its end, then grown shorter: never past its end.
        folders.event(Event::Wheel(wheel, 10_000.0), (&text, &look), rect, &long);
        let short = Tall {
            first: 3,
            second: 2,
            chosen: 0,
        };
        assert_eq!(at(&folders, &short, (1, 0)).y, top, "two folders fit");
    }

    #[test]
    fn a_column_walks_only_the_folders_it_shows_however_many_it_holds() {
        let (look, text) = (
            Look::chart(
                &crate::settings::LookValues::default(),
                &crate::widgets::SystemLook::default(),
                1.0,
            ),
            test_kit::text(1.0),
        );
        let rect = Rect::new(0, 0, 586, 288);
        let (_, frame) = FolderColumns::split(&text, &look, rect);
        let inner = FolderColumns::inner(&look, frame);
        let column = FolderColumns::column(&look, inner, (0, 1));
        let count = 10_000;
        let most = FolderColumns::most(&look, inner, count);
        let fit = usize::try_from(inner.h / FolderColumns::pitch(&look)).unwrap_or(0) + 2;
        for offset in [0, 1, look.row_padding, 37, 4_321, most - 1, most] {
            let shown = FolderColumns::shown(&look, inner, count, offset);
            assert!(shown.len() <= fit, "{offset}: {shown:?}");
            // The very lines whose rectangles reach the column, none missed.
            let near = shown.start.saturating_sub(3)..(shown.end + 3).min(count);
            for index in near {
                let line = FolderColumns::line(&look, column, index, offset);
                let seen = line.bottom() >= inner.y && line.y <= inner.bottom();
                assert_eq!(shown.contains(&index), seen, "{offset}: {index}");
            }
        }
    }
}
