//! A line of the list of modules: its name, its sentence wrapped, what it requires and what
//! requires it (each a line of help, none when empty), its switch at its end and the rule under
//! it.

use super::marks::{Rule, Words};
use super::property::{draw_help, draw_legend, legend_height};
use super::{Look, Rect, Toggle};
use crate::canvas::Canvas;
use crate::text::{Style, Text};

/// The words of a line of a module.
#[derive(Clone, Copy, Debug)]
pub(crate) struct ModuleWords<'a> {
    /// Its name.
    pub(crate) name: &'a str,
    /// What it does, wrapped.
    pub(crate) about: &'a str,
    /// What it requires, and what requires it: each a line, none when empty.
    pub(crate) needs: (&'a str, &'a str),
}

/// The line of a module.
pub(crate) struct ModuleLine;

impl ModuleLine {
    /// The width its words have in a line `width` wide: the switch and the room of the scroll
    /// bar left aside.
    fn words_width(look: &Look, width: i64) -> i64 {
        width - look.toggle.0 - 2 * look.gap - look.scroll_room
    }

    /// Its height in a line `width` wide.
    pub(crate) fn height(text: &Text, look: &Look, width: i64, words: &ModuleWords<'_>) -> i64 {
        let room = Self::words_width(look, width);
        let help = text.line_height(look.menu_style);
        let (requires, by) = words.needs;
        let lines = usize::from(!requires.is_empty()) + usize::from(!by.is_empty());
        2 * look.setting_padding
            + text.line_height(NAME)
            + legend_height(text, look, room, words.about)
            + help * lines as i64
    }

    /// Draws it at `row`, its switch `on`.
    pub(crate) fn draw(
        canvas: &mut Canvas,
        (text, look): (&Text, &Look),
        row: Rect,
        words: &ModuleWords<'_>,
        (switch, on): (&Toggle, bool),
    ) {
        let room = Self::words_width(look, row.w);
        let mut y = row.y + look.setting_padding;
        Words::write_at(
            canvas,
            text,
            (row.x, y),
            (NAME, look.text),
            words.name,
            (room, crate::text::Cut::End),
        );
        y += text.line_height(NAME);
        draw_legend(canvas, text, look, ((row.x, y), room), words.about);
        y += legend_height(text, look, room, words.about);
        let (requires, by) = words.needs;
        for caption in [requires, by] {
            if caption.is_empty() {
                continue;
            }
            draw_help(canvas, text, look, (row.x, y), room, caption);
            y += text.line_height(look.menu_style);
        }
        Rule::across(canvas, look, (row.x, row.bottom() - look.edge), row.w);
        switch.draw(
            canvas,
            look,
            Toggle::at_end(look, row, look.scroll_room),
            on,
        );
    }
}

/// The words of the name of a module.
const NAME: Style = Style::Body;
